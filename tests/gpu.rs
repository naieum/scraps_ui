use anyhow::Result;
use scraps_ui::*;

fn pixel(out: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    let i = (y * width + x) * 4;
    out[i..i + 4].try_into().unwrap()
}

#[test]
#[ignore = "requires WebGPU"]
fn compositor() -> Result<()> {
    let mut renderer = Renderer::headless()?;
    let mut sys = TextSystem::new(false);
    let target = renderer.gpu.target(321, 160)?;
    let mut c = Canvas::new();
    c.rect(Rect::new(0., 0., 100., 100.), 14., rgb(0xff0000));
    c.circle(vec2(85., 50.), 40., rgba(0x0000ff, 128));
    c.polygon(
        &[vec2(140., 10.), vec2(160., 90.), vec2(120., 90.)],
        0x00aa33,
    );
    c.line(vec2(180., 15.), vec2(270., 95.), 6., 0x00ff00);
    c.rect(
        Rect::new(280., 0., 40., 100.),
        0.,
        Brush::linear(Color::BLACK, Color::WHITE, 90.),
    );
    c.label(
        vec2(12., 110.),
        "scrapsUI   •   Ångström",
        19.,
        Color::WHITE,
    );
    c.scope(|c| {
        c.clip_rounded(Rect::new(260., 110., 50., 40.), [12.; 4]);
        c.rect(Rect::new(240., 100., 100., 60.), 0., 0x345678);
    });
    let stats = renderer.render(&c, &mut sys, &target, 1., 0., Color::TRANSPARENT)?;
    assert_eq!(stats.draws, 1);
    assert!(stats.glyph_uploads > 0);
    let data = target.bytes(&renderer.gpu)?;
    let p = |x, y| pixel(&data, 321, x, y);
    assert_eq!(p(0, 0), [0; 4]);
    assert_eq!(p(35, 35), [255, 0, 0, 255]);
    assert_eq!(p(85, 50), [127, 0, 128, 255]);
    assert_eq!(p(140, 70), [0, 170, 51, 255]);
    assert!(p(300, 98)[0] > 245);
    assert!(p(300, 2)[0] < 10);
    assert_eq!(p(260, 110), [0; 4]);
    assert_eq!(p(280, 120), [52, 86, 120, 255]);
    assert!((110..150).any(|y| (12..230).any(|x| p(x, y)[3] > 128)));
    let stats = renderer.render(&c, &mut sys, &target, 1., 0., Color::TRANSPARENT)?;
    assert_eq!(stats.glyph_uploads, 0);
    assert_eq!(data, target.bytes(&renderer.gpu)?);
    Ok(())
}
#[test]
#[ignore = "requires WebGPU"]
fn post_processing_and_preset() -> Result<()> {
    let mut renderer = Renderer::headless()?;
    let mut text = TextSystem::new(false);
    let target = renderer.gpu.target(320, 180)?;
    let rings = components::CanvasPreset::named("rings", Theme::dark())?;
    let r = Rect::size(320., 180.);
    let mut outputs = vec![];
    for effect in [
        Effect::blur(8.),
        Effect::color(1., 1., 0., 0., Color::TRANSPARENT),
        Effect::glass(0.9, 0.2, 0.1, rgb(0x726985).opacity(0.1)),
        Effect::grain(0.08, 1., 0.1, 0.),
        Effect::beam(Color::WHITE, rgb(0x229977), 8.),
        Effect::named("bloom")?,
        Effect::named("dither")?,
        Effect::named("crt")?,
    ] {
        let mut c = Canvas::new();
        c.layer(r, vec![effect.clone()], rings.commands.clone(), [8.; 4]);
        let stats = renderer.render(&c, &mut text, &target, 1., 1., Color::TRANSPARENT)?;
        assert_eq!(stats.passes, 2 + effect.passes.len());
        let bytes = target.bytes(&renderer.gpu)?;
        assert!(
            bytes.as_chunks::<4>().0.iter().any(|p| p[2] > 60),
            "{}",
            effect.id
        );
        assert!(outputs.iter().all(|data| *data != bytes), "{}", effect.id);
        outputs.push(bytes);
    }
    let mut canvas = Canvas::new();
    canvas.rect(Rect::size(160., 180.), 0., Color::WHITE);
    canvas.rect(Rect::new(160., 0., 160., 180.), 0., Color::BLACK);
    canvas.backdrop(
        Rect::new(50., 20., 220., 140.),
        vec![Effect::blur(10.)],
        [8.; 4],
    );
    renderer.render(&canvas, &mut text, &target, 1., 0., Color::TRANSPARENT)?;
    let data = target.bytes(&renderer.gpu)?;
    assert!(pixel(&data, 320, 161, 50)[0] > 50);
    assert_eq!(pixel(&data, 320, 161, 5)[0], 0);
    Ok(())
}
#[test]
#[ignore = "requires WebGPU"]
fn scene_depth_custom_material_and_instancing() -> Result<()> {
    use glam::Vec3;
    use scraps_ui::scene3d::*;
    use std::rc::Rc;
    let mut renderer = Renderer::headless()?;
    let target = renderer.gpu.target(240, 160)?;
    let mut text = TextSystem::new(false);
    for id in ["demo_cube", "demo_custom"] {
        let mut scene = Scene3D::named(id)?;
        scene.objects[0].instances = vec![
            Transform::default(),
            Transform {
                position: Vec3::X * 1.8,
                ..Default::default()
            },
        ];
        let expected = scene.objects.len() + 1;
        let surface = Rc::new(SceneSurface::new(scene));
        let mut canvas = Canvas::new();
        canvas.surface(7, Rect::size(240., 160.), surface.clone(), [0.; 4]);
        renderer.render(&canvas, &mut text, &target, 1., 0., Color::TRANSPARENT)?;
        assert_eq!(surface.renderer.borrow().instances, expected);
        let pixels = target.bytes(&renderer.gpu)?;
        assert_ne!(pixel(&pixels, 240, 120, 80), pixel(&pixels, 240, 2, 2));
        let stats = renderer.render(&canvas, &mut text, &target, 1., 0., Color::TRANSPARENT)?;
        assert_eq!(stats.surface_renders, 0);
    }
    Ok(())
}

#[test]
#[ignore = "requires WebGPU"]
fn masks_agree_with_picking() -> Result<()> {
    let mut renderer = Renderer::headless()?;
    let target = renderer.gpu.target(100, 100)?;
    for path in [
        ClipPath::Ellipse(Rect::new(10., 10., 80., 65.)),
        ClipPath::Polygon(vec![vec2(10., 10.), vec2(90., 50.), vec2(10., 90.)].into()),
        ClipPath::Inset(Rect::new(12., 20., 64., 68.), [10., 20., 24., 8.]),
    ] {
        let mut host = Runtime::with_text(
            Theme::dark(),
            move |_| div().key("masked").bg(Color::WHITE).clip_path(path.clone()),
            TextSystem::new(false),
        );
        host.render(&mut renderer, &target, 1., 0.)?;
        let bytes = target.bytes(&renderer.gpu)?;
        for y in 0..100 {
            for x in 0..100 {
                let luma = pixel(&bytes, 100, x, y)[0];
                if (70..200).contains(&luma) {
                    continue;
                }
                let hit = host.pick(vec2(x as f32 + 0.5, y as f32 + 0.5)) == Some("masked");
                assert_eq!(hit, luma >= 200, "pixel {x}, {y}");
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires WebGPU"]
fn gradient_borders_and_moving_beams_stay_in_one_draw() -> Result<()> {
    let mut renderer = Renderer::headless()?;
    let target = renderer.gpu.target(240, 100)?;
    let mut sys = TextSystem::new(false);
    let mut images = vec![];
    for time in [0., 0.5] {
        let mut c = Canvas::new();
        c.box_brush(
            Rect::new(10., 10., 90., 80.),
            [8.; 4],
            Color::TRANSPARENT,
            Brush::linear(rgb(0xff0000), rgb(0x0000ff), 0.),
            5.,
        );
        c.border_beam(
            Rect::new(120., 10., 100., 80.),
            [12.; 4],
            BorderBeam {
                width: 4.,
                speed: 1.,
                ..Default::default()
            },
            time,
        );
        let stats = renderer.render(&c, &mut sys, &target, 1., time, Color::TRANSPARENT)?;
        assert_eq!((stats.instances, stats.draws, stats.passes), (2, 1, 1));
        let out = target.bytes(&renderer.gpu)?;
        assert!(pixel(&out, 240, 12, 50)[0] > 230 && pixel(&out, 240, 96, 50)[2] > 230);
        assert_eq!(pixel(&out, 240, 45, 55), [0; 4]);
        images.push(out);
    }
    assert!(pixel(&images[0], 240, 218, 50)[3] > 200);
    assert!(pixel(&images[1], 240, 218, 50)[3] < 10);
    assert!(pixel(&images[1], 240, 122, 50)[3] > 200);
    Ok(())
}

#[cfg(feature = "baked-atlas")]
#[test]
#[ignore = "requires WebGPU"]
fn baked_atlas_matches_runtime_rasterization() -> Result<()> {
    let gpu = Gpu::headless()?;
    let mut baked = Renderer::new(gpu.clone())?;
    let mut cold = Renderer::with_options(
        gpu.clone(),
        gpu::RendererOptions {
            baked_atlas: false,
            ..Default::default()
        },
    )?;
    let mut sys = TextSystem::new(false);
    let mut c = Canvas::new();
    let mut count = 0;
    for size in [12, 13, 14, 15, 16, 18, 20, 24, 26, 28, 30, 32] {
        let weights: &[u16] = if size <= 16 {
            &[400, 500, 600, 700]
        } else {
            &[400, 600]
        };
        for &weight in weights {
            let mut style = TextStyle::new(size as f32, Color::WHITE);
            style.weight = weight;
            for ch in 32..=126u8 {
                let x = (count % 64) as f32 * 38.;
                let y = (count / 64) as f32 * 46.;
                c.text(
                    Rect::new(x, y, 38., 46.),
                    Text::styled(char::from(ch).to_string(), style.clone()),
                    Color::WHITE,
                );
                count += 1;
            }
        }
    }
    let target = gpu.target(64 * 38, 51 * 46)?;
    let stats = baked.render(&c, &mut sys, &target, 1., 0., Color::BLACK)?;
    assert_eq!(stats.baked_glyph_hits, 3230);
    assert_eq!(stats.glyph_uploads, 0);
    let first = target.bytes(&gpu)?;
    let stats = cold.render(&c, &mut sys, &target, 1., 0., Color::BLACK)?;
    assert_eq!(stats.baked_glyph_hits, 0);
    assert_eq!(stats.glyph_uploads, 3230);
    let other = target.bytes(&gpu)?;
    let mismatch = first.iter().zip(&other).filter(|(a, b)| a != b).count();
    assert_eq!(mismatch, 0);
    Ok(())
}

struct Swatch(Color);
impl gpu::GpuSurface for Swatch {
    fn revision(&self) -> Option<u64> {
        Some(1)
    }
    fn render(&self, frame: &mut gpu::SurfaceFrame<'_>) -> Result<()> {
        drop(
            frame
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(gpu::attachment(&frame.target.view, Some(self.0)))],
                    ..Default::default()
                }),
        );
        Ok(())
    }
}
struct Broken;
impl gpu::GpuSurface for Broken {
    fn render(&self, _: &mut gpu::SurfaceFrame<'_>) -> Result<()> {
        anyhow::bail!("generated failure")
    }
}

#[test]
#[ignore = "requires WebGPU"]
fn repeated_keys_recovery_and_failed_encoder_replay() -> Result<()> {
    use std::rc::Rc;
    let mut r = Renderer::headless()?;
    let mut text = TextSystem::new(false);
    let target = r.gpu.target(100, 24)?;
    let mut list = Canvas::new();
    let rect = |i| Rect::new(i as f32 * 25., 0., 25., 24.);
    let red = Rc::new(Swatch(rgb(0xff0000)));
    let green = Rc::new(Swatch(rgb(0x00ff00)));
    list.surface(3, rect(0), red.clone(), [0.; 4]);
    list.surface(3, rect(1), green.clone(), [0.; 4]);
    list.surface(4, rect(2), Rc::new(Broken), [0.; 4]);
    // Failure after recording a static surface must not mark it rendered.
    assert!(
        r.render(&list, &mut text, &target, 1., 0., Color::BLACK)
            .is_err()
    );
    let mut replay = Canvas::new();
    replay.surface(3, rect(1), green.clone(), [0.; 4]);
    let stats = r.render(&replay, &mut text, &target, 1., 1., Color::BLACK)?;
    assert_eq!(stats.surface_renders, 1);
    assert_eq!(pixel(&target.bytes(&r.gpu)?, 100, 32, 12), [0, 255, 0, 255]);
    assert_eq!(
        r.render(&replay, &mut text, &target, 1., 2., Color::BLACK)?
            .surface_renders,
        0
    );
    let mut blur = Effect::blur(12.);
    blur.passes[1].wgsl = "@fragment fn invalid".into();
    let mut inner = Canvas::new();
    inner.rect(Rect::size(25., 24.), 0., Color::WHITE);
    inner.rect(Rect::new(10., 0., 15., 24.), 0., Color::BLACK);
    list.layer(rect(3), vec![blur], inner, [0.; 4]);
    r.fallback = Some(rgb(0x0000ff));
    let stats = r.render(&list, &mut text, &target, 1., 3., Color::BLACK)?;
    assert_eq!(stats.recoveries, 2);
    assert_eq!(r.diagnostics().len(), 2);
    assert!(r.diagnostics()[0].contains("generated failure"));
    assert!(r.diagnostics()[1].contains("blur"));
    let out = target.bytes(&r.gpu)?;
    for (x, p) in [
        (12, [255, 0, 0, 255]),
        (37, [0, 255, 0, 255]),
        (62, [0, 0, 255, 255]),
        (84, [255; 4]),
        (85, [0, 0, 0, 255]),
    ] {
        assert_eq!(pixel(&out, 100, x, 12), p, "at x={x}");
    }
    r.render(&replay, &mut text, &target, 1., 4., Color::BLACK)?;
    assert!(r.diagnostics().is_empty());
    Ok(())
}
