use scraps_ui::{Gpu, Renderer, Result, TextSystem, gpu, prelude::*, wgpu};

fn panel(_: &mut Ui) -> Element {
    col![
        div()
            .size(24., 20.)
            .bg(rgba(0xff0000, 128))
            .key("red")
            .on_click(|_| {}),
        div().size(24., 20.).bg(rgb(0x0066ff)),
    ]
}

#[test]
fn pointer_and_focus_route_only_to_controls() -> Result<()> {
    let mut rt = Runtime::with_text(Theme::dark(), panel, TextSystem::new(false));
    rt.frame(vec2(100., 80.), 1., 0.)?;
    rt.handle(Input::Pointer(vec2(6., 28.)));
    assert!(!rt.wants_pointer_input());
    rt.handle(Input::Pointer(vec2(6., 8.)));
    assert!(rt.wants_pointer_input());
    assert!(!rt.wants_keyboard_input());
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(vec2(94., 77.)));
    assert!(rt.wants_pointer_input());
    assert!(rt.wants_keyboard_input());
    rt.handle(Input::Mouse(Button::Primary, false));
    assert!(!rt.wants_pointer_input());
    rt.click(vec2(94., 77.));
    assert!(!rt.wants_keyboard_input());
    Ok(())
}

#[test]
#[ignore = "requires WebGPU"]
fn embed_in_a_host_owned_encoder() -> Result<()> {
    let host = Gpu::headless()?;
    let shared = Gpu::from_device(
        host.instance.clone(),
        host.adapter.clone(),
        host.device.clone(),
        host.queue.clone(),
    );
    let mut ui = Embedded::new(
        Runtime::with_text(Theme::dark(), panel, TextSystem::new(false)),
        Renderer::new(shared)?,
    )?;
    for (i, format) in [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ]
    .into_iter()
    .enumerate()
    {
        ui.scale = (i + 1) as f32;
        let target = host.target_format(201, 101, format)?;
        let readback = host.target(201, 101)?;
        let mut commands = host.encoder();
        // The host's own scene is encoded first in the same command buffer.
        {
            let _pass = commands.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(gpu::attachment(&target.view, Some(rgb(0x0000ff))))],
                ..Default::default()
            });
        }
        let stats = ui.encode_overlay(&mut commands, &target.view, format, i as f64)?;
        assert_eq!(stats.passes, 2);
        assert_eq!(stats.draws, 2);
        assert_eq!(ui.runtime.ui.size, vec2(201., 101.) / ui.scale);
        commands.copy_texture_to_texture(
            target.texture.as_image_copy(),
            readback.texture.as_image_copy(),
            target.extent(),
        );
        host.queue.submit([commands.finish()]);
        let bytes = readback.bytes(&host)?;
        let pixel = |x: usize, y: usize| {
            let at = (x + y * 201) * 4;
            &bytes[at..at + 4]
        };
        assert_eq!(pixel(190, 95), &[0, 0, 255, 255]);
        let red = pixel(5, 5);
        let mid = if format.is_srgb() { 188 } else { 128 };
        assert!(
            red[0].abs_diff(mid) <= 1 && red[2].abs_diff(mid) <= 1 && red[1] == 0 && red[3] == 255,
            "{red:?}"
        );
        assert_eq!(pixel(5, 28 * (i + 1)), &[0, 102, 255, 255]);
    }
    Ok(())
}

#[test]
fn text_and_ime_have_independent_routes() -> Result<()> {
    let value = Signal::new(String::new());
    let v = value.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| col![input(v.clone(), "Type").key("name").ime_enabled(false)],
        TextSystem::new(false),
    );
    rt.frame(vec2(300., 80.), 1., 0.)?;
    assert!(rt.focus("name"));
    assert!(!rt.ime.native_enabled());
    rt.handle(Input::Commit("not active".into()));
    rt.handle(Input::Text("键".into()));
    assert_eq!(value.get(), "键");
    rt.shortcut(|key, _, _, _| matches!(key,Key::Char(s) if s=="q"));
    rt.handle(Input::key(Key::Char("q".into())));
    assert!(rt.key_handled());
    rt.handle(Input::key(Key::Char("z".into())));
    assert!(!rt.key_handled());
    Ok(())
}

#[cfg(feature = "desktop")]
#[test]
fn winit_input_scales_positions_and_cancels_lost_touches() -> Result<()> {
    use scraps_ui::{
        WindowInput,
        winit::{
            dpi::PhysicalPosition,
            event::{DeviceId, Touch, TouchPhase, WindowEvent},
        },
    };
    let n = Signal::new(0);
    let v = n.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| {
            let v = v.clone();
            col![
                div()
                    .size(20., 20.)
                    .on_click(move |_| v.update(|n| *n += 1))
            ]
        },
        TextSystem::new(false),
    );
    rt.frame(vec2(100., 80.), 2., 0.)?;
    let mut input = WindowInput::default();
    let device_id = DeviceId::dummy();
    let location = PhysicalPosition::new(26., 26.);
    let touch = |id, phase| {
        WindowEvent::Touch(Touch {
            device_id,
            id,
            phase,
            location,
            force: None,
        })
    };
    let start = touch(3, TouchPhase::Started);
    assert!(input.handle(&mut rt, &start, 2., 0.5).consumed);
    assert_eq!(rt.pointer(), vec2(13., 13.));
    assert!(
        !input
            .handle(&mut rt, &touch(5, TouchPhase::Started), 2., 0.55)
            .consumed
    );
    input.handle(&mut rt, &touch(3, TouchPhase::Cancelled), 2., 0.6);
    assert_eq!(n.get(), 0);
    assert!(!rt.wants_pointer_input());
    input.handle(&mut rt, &start, 2., 1.);
    input.handle(&mut rt, &touch(3, TouchPhase::Ended), 2., 1.1);
    assert_eq!(n.get(), 1);
    assert!(
        !input
            .handle(
                &mut rt,
                &WindowEvent::CursorMoved {
                    device_id,
                    position: PhysicalPosition::new(80., 80.)
                },
                2.,
                2.
            )
            .consumed
    );
    Ok(())
}
