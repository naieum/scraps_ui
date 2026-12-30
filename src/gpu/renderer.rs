use super::{
    atlas::Atlas,
    batch::{Buffers, Data, Instance, Layer, Op},
    *,
};
use crate::{
    Brush, Canvas, Color, Rect, Shape, Text, TextSystem,
    canvas::{Draw, Primitive, State},
};
use anyhow::{Result, ensure};
use glam::vec2;
use std::{
    collections::HashMap,
    rc::{Rc, Weak},
};
use wgpu as w;

#[derive(Debug, Default, Copy, Clone, serde::Serialize, serde::Deserialize)]
pub struct RenderStats {
    pub instances: usize,
    pub draws: usize,
    pub passes: usize,
    pub glyph_uploads: u32,
    #[serde(default)]
    pub baked_glyph_hits: u32,
    pub image_uploads: u32,
    pub surface_renders: u32,
    pub atlas_pages: usize,
    #[serde(default)]
    pub recoveries: u32,
}
/// Limits for the glyph cache. Limits are applied between frames so that a
/// large individual frame never evicts a texture while it is still in use.
#[derive(Clone, Copy, Debug)]
pub struct RendererOptions {
    /// Use the bundled Inter atlas if compiled with the baked-atlas feature.
    pub baked_atlas: bool,
    pub max_atlas_pages: usize,
    pub max_cached_glyphs: usize,
    /// If set, draw a placeholder for a failed custom surface or image and
    /// skip effects with invalid shaders. The default propagates the error.
    pub fallback: Option<Color>,
}
impl Default for RendererOptions {
    fn default() -> Self {
        Self {
            baked_atlas: cfg!(feature = "baked-atlas"),
            max_atlas_pages: 4,
            max_cached_glyphs: 65536,
            fallback: None,
        }
    }
}
struct CachedSurface {
    target: Target,
    source: Weak<dyn GpuSurface>,
    revision: Option<u64>,
    last: u64,
}
pub struct Renderer {
    pub gpu: Gpu,
    pipeline: w::RenderPipeline,
    storage: w::BindGroupLayout,
    textures: w::BindGroupLayout,
    post: w::BindGroupLayout,
    atlas: Atlas,
    images: HashMap<u64, (Target, u64)>,
    surfaces: HashMap<u64, CachedSurface>,
    binds: HashMap<w::TextureView, (w::BindGroup, u64)>,
    buffers: Option<Buffers>,
    data: Data,
    pool: Vec<Target>,
    used: usize,
    frame: u64,
    time: f64,
    pub stats: RenderStats,
    pub fallback: Option<Color>,
    diagnostics: Vec<String>,
}
impl Renderer {
    pub fn headless() -> Result<Self> {
        Self::new(Gpu::headless()?)
    }
    pub fn new(gpu: Gpu) -> Result<Self> {
        Self::with_options(gpu, RendererOptions::default())
    }
    pub fn with_options(gpu: Gpu, options: RendererOptions) -> Result<Self> {
        ensure!(
            options.max_atlas_pages > 0 && options.max_cached_glyphs > 0,
            "glyph cache limits must be positive"
        );
        let storage = gpu.layout(&[STORAGE, STORAGE]);
        let textures = gpu.layout(&[TEXTURE, SAMPLER]);
        let post = gpu.layout(&[UNIFORM, TEXTURE, SAMPLER, TEXTURE]);
        let pipeline = gpu.pipeline(&Pipeline {
            layouts: &[&storage, &textures],
            blend: Some(w::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            ..Pipeline::new(
                "scraps_ui instanced UI",
                include_str!("../../shaders/ui.wgsl"),
            )
        })?;
        let atlas = Atlas::new(&gpu, options)?;
        Ok(Self {
            gpu,
            pipeline,
            storage,
            textures,
            post,
            atlas,
            images: HashMap::new(),
            surfaces: HashMap::new(),
            binds: HashMap::new(),
            buffers: None,
            data: Data::default(),
            pool: vec![],
            used: 0,
            frame: 0,
            time: 0.,
            stats: RenderStats::default(),
            fallback: options.fallback,
            diagnostics: vec![],
        })
    }
    /// Resource failures recovered during the most recent encode.
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }
    fn recover(&mut self, label: &str, error: anyhow::Error) -> Result<Color> {
        let Some(color) = self.fallback else {
            return Err(error.context(label.to_owned()));
        };
        self.stats.recoveries += 1;
        if self.diagnostics.len() < self.gpu.limits().max_shader_diagnostics {
            self.diagnostics
                .push(format!("{label}: {error:#}").chars().take(4096).collect());
        }
        Ok(color)
    }
    fn placeholder(&mut self, layer: &mut Layer, cmd: &Draw, radii: [f32; 4], color: Color) {
        self.data.shape(
            layer,
            cmd,
            &Shape::Rect(radii),
            &color.into(),
            (&Color::TRANSPARENT.into(), 0.),
            &self.atlas.pages[0].view,
        );
    }
    pub fn render(
        &mut self,
        canvas: &Canvas,
        text: &mut TextSystem,
        target: &Target,
        scale: f32,
        time: f64,
        clear: Color,
    ) -> Result<RenderStats> {
        let mut encoder = self.gpu.encoder();
        self.encode(&mut encoder, canvas, text, target, scale, time, clear)?;
        self.gpu.queue.submit([encoder.finish()]);
        Ok(self.stats)
    }
    /// Encode a frame into a caller-owned command encoder. Submit it before encoding the next frame.
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &mut self,
        encoder: &mut w::CommandEncoder,
        canvas: &Canvas,
        text: &mut TextSystem,
        target: &Target,
        scale: f32,
        time: f64,
        clear: Color,
    ) -> Result<()> {
        ensure!(
            scale.is_finite() && scale > 0. && time.is_finite() && target.format() == FORMAT,
            "invalid render parameters"
        );
        self.frame += 1;
        self.time = time;
        self.data.clear();
        self.used = 0;
        self.stats = RenderStats::default();
        self.diagnostics.clear();
        self.atlas.begin(&self.gpu)?;
        let mut layer = Layer::new(
            target,
            Rect::size(target.width as f32 / scale, target.height as f32 / scale),
            clear,
        );
        if let Err(error) = self
            .record(&mut layer, canvas, text, encoder, 0)
            .and_then(|_| {
                layer.flush(&mut self.data);
                Buffers::upload(&self.gpu, &self.storage, &mut self.buffers, &self.data)
            })
        {
            // Targets rendered into a discarded encoder do not hold a valid
            // revision. Replay them when the caller recovers and tries again.
            self.surfaces.retain(|_, s| s.last != self.frame);
            return Err(error);
        }
        self.stats.instances = self.data.instances.len();
        self.stats.glyph_uploads = self.atlas.misses;
        self.stats.baked_glyph_hits = self.atlas.baked_hits;
        self.stats.atlas_pages = self.atlas.pages.len();
        self.execute(encoder);
        self.pool.truncate(self.used);
        self.images.retain(|_, (_, f)| self.frame - *f <= 2);
        self.binds.retain(|_, (_, f)| self.frame - *f <= 2);
        self.surfaces.retain(|_, s| self.frame - s.last <= 2);
        Ok(())
    }
    /// Replace the destination with the UI, converting to the destination color space.
    pub fn present(
        &self,
        encoder: &mut w::CommandEncoder,
        source: &Target,
        view: &w::TextureView,
        format: w::TextureFormat,
    ) -> Result<()> {
        self.blit(encoder, source, view, format, false)
    }
    /// Draw a premultiplied UI texture over an existing scene on the same device.
    /// Pass the format of the destination view, including its sRGB suffix if any.
    pub fn composite(
        &self,
        encoder: &mut w::CommandEncoder,
        source: &Target,
        view: &w::TextureView,
        format: w::TextureFormat,
    ) -> Result<()> {
        self.blit(encoder, source, view, format, true)
    }
    fn blit(
        &self,
        encoder: &mut w::CommandEncoder,
        source: &Target,
        view: &w::TextureView,
        format: w::TextureFormat,
        overlay: bool,
    ) -> Result<()> {
        let dst = view.texture();
        ensure!(dst != &source.texture, "compositing a texture into itself");
        ensure!(
            dst.sample_count() == 1
                && dst.usage().contains(w::TextureUsages::RENDER_ATTACHMENT)
                && !format.is_depth_stencil_format(),
            "expected a single-sample color attachment"
        );
        let fragment = match (format.is_srgb(), overlay) {
            (true, true) => "fs_overlay_srgb",
            (true, false) => "fs_srgb",
            _ => "fs_main",
        };
        let p = self.gpu.pipeline(&Pipeline {
            layouts: &[&self.textures],
            format,
            fragment,
            blend: overlay.then_some(w::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            ..Pipeline::new(
                "scraps_ui present",
                include_str!("../../shaders/present.wgsl"),
            )
        })?;
        let group = self.gpu.bind(
            &self.textures,
            &[
                w::BindingResource::TextureView(&source.view),
                w::BindingResource::Sampler(&self.gpu.sampler),
            ],
        );
        device::fullscreen_load(
            encoder,
            view,
            &p,
            &group,
            (!overlay).then_some(Color::TRANSPARENT),
        );
        Ok(())
    }
    fn execute(&mut self, encoder: &mut w::CommandEncoder) {
        for op in self.data.ops.drain(..) {
            match op {
                Op::Draw(t, clear, batches) => {
                    self.stats.passes += 1;
                    let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                        label: Some("scraps_ui UI"),
                        color_attachments: &[Some(attachment(&t.view, clear))],
                        ..Default::default()
                    });
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(0, self.buffers.as_ref().unwrap().bind(), &[]);
                    for batch in batches {
                        let (bind, last) =
                            self.binds.entry(batch.texture).or_insert_with_key(|view| {
                                (
                                    self.gpu.bind(
                                        &self.textures,
                                        &[
                                            w::BindingResource::TextureView(view),
                                            w::BindingResource::Sampler(&self.gpu.sampler),
                                        ],
                                    ),
                                    self.frame,
                                )
                            });
                        *last = self.frame;
                        pass.set_bind_group(1, &*bind, &[]);
                        pass.draw(0..6, batch.range);
                        self.stats.draws += 1;
                    }
                }
                Op::Copy(src, dst, [x, y]) => encoder.copy_texture_to_texture(
                    w::TexelCopyTextureInfo {
                        origin: w::Origin3d { x, y, z: 0 },
                        ..src.texture.as_image_copy()
                    },
                    dst.texture.as_image_copy(),
                    dst.extent(),
                ),
                Op::Filter(dst, p, group) => {
                    self.stats.draws += 1;
                    self.stats.passes += 1;
                    fullscreen(encoder, &dst.view, &p, &group);
                }
            }
        }
    }
    fn temp(&mut self, w: u32, h: u32) -> Result<Target> {
        let n = self.used;
        if n == self.pool.len() {
            self.pool.push(self.gpu.target(w, h)?);
        } else if self.pool[n].size() != [w, h] {
            self.pool[n] = self.gpu.target(w, h)?;
        }
        self.used += 1;
        Ok(self.pool[n].clone())
    }
    fn record(
        &mut self,
        layer: &mut Layer,
        canvas: &Canvas,
        text: &mut TextSystem,
        encoder: &mut w::CommandEncoder,
        depth: u32,
    ) -> Result<()> {
        ensure!(depth < 32, "excessive layer nesting");
        for cmd in &canvas.commands {
            let Draw {
                state: s,
                rect: r,
                op,
            } = cmd;
            let viewport = layer.viewport;
            let extent = match op {
                Primitive::Shape(Shape::Shadow(_, b), ..) => r.inset(-b * 2.),
                Primitive::Shape(Shape::Beam(_, b, _), ..) => r.inset(-b.glow * 2.),
                _ => *r,
            };
            if extent
                .bounds(s.transform)
                .intersect(s.clip)
                .intersect(viewport)
                .is_empty()
                || !s.transform.is_finite()
            {
                continue;
            }
            match op {
                Primitive::Shape(shape, fill, color, width) => self.data.shape(
                    layer,
                    cmd,
                    shape,
                    fill,
                    (color, *width),
                    &self.atlas.pages[0].view,
                ),
                Primitive::Text(t, fill) => self.text(layer, cmd, t, fill, text)?,
                Primitive::Image(img, fit, radii, tint) => {
                    let (dst, uv) =
                        fit.placement(*r, vec2(img.width() as f32, img.height() as f32));
                    let mut i = Instance::new(s, dst, viewport, self.data.mask(&s.mask));
                    i.uv = uv.array();
                    i.radii = *radii;
                    i.props[0] = if let Some(c) = tint {
                        i.color = c.0;
                        10.
                    } else {
                        5.
                    };
                    let (t, last) = match self.images.entry(img.id()) {
                        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                        std::collections::hash_map::Entry::Vacant(e) => {
                            match self.gpu.upload(img) {
                                Ok(target) => {
                                    self.stats.image_uploads += 1;
                                    e.insert((target, self.frame))
                                }
                                Err(error) => {
                                    let color = self.recover("uploading image", error)?;
                                    self.placeholder(layer, cmd, *radii, color);
                                    continue;
                                }
                            }
                        }
                    };
                    *last = self.frame;
                    self.data.emit(layer, i, &t.view);
                }
                Primitive::Surface(key, source, radii) => {
                    let scale = layer.scale() * source.resolution_scale().clamp(0.125, 4.);
                    let dim = (r.extent() * scale).round().max(glam::Vec2::ONE).as_uvec2();
                    let revision = source.revision();
                    let prev = self
                        .surfaces
                        .get(key)
                        .filter(|c| c.target.size() == dim.to_array());
                    let skip = prev.is_some_and(|c| {
                        revision.is_some()
                            && c.revision == revision
                            && c.source.ptr_eq(&Rc::downgrade(source))
                    });
                    // Earlier batches in the same frame still sample their
                    // target. A repeated key must not overwrite those pixels.
                    let target = match prev {
                        Some(c) if skip || c.last != self.frame => Ok(c.target.clone()),
                        _ => self.gpu.target(dim.x, dim.y),
                    }
                    .and_then(|target| {
                        if !skip {
                            source.render(&mut SurfaceFrame {
                                gpu: &self.gpu,
                                encoder,
                                target: &target,
                                time: self.time,
                                scale,
                            })?;
                            self.stats.surface_renders += 1;
                        }
                        Ok(target)
                    });
                    let target = match target {
                        Ok(target) => target,
                        Err(error) => {
                            self.surfaces.remove(key);
                            let color = self.recover(&format!("GPU surface {key}"), error)?;
                            self.placeholder(layer, cmd, *radii, color);
                            continue;
                        }
                    };
                    let mut i = Instance::new(s, *r, viewport, self.data.mask(&s.mask));
                    i.radii = *radii;
                    i.props[0] = if source.premultiplied() { 5. } else { 9. };
                    self.data.emit(layer, i, &target.view);
                    self.surfaces.insert(
                        *key,
                        CachedSurface {
                            target,
                            source: Rc::downgrade(source),
                            revision,
                            last: self.frame,
                        },
                    );
                }
                Primitive::Layer(effects, content, radii) => {
                    let scale = layer.scale();
                    let (input, rect, state) = if let Some(content) = content {
                        let wh = (r.extent() * scale).round().max(glam::Vec2::ONE).as_uvec2();
                        let input = self.temp(wh.x, wh.y)?;
                        let mut inner =
                            Layer::new(&input, Rect::size(r.w, r.h), Color::TRANSPARENT);
                        self.record(&mut inner, content, text, encoder, depth + 1)?;
                        inner.flush(&mut self.data);
                        (input, *r, s.clone())
                    } else {
                        layer.flush(&mut self.data);
                        let rect = r.bounds(s.transform).intersect(viewport);
                        let pos = ((rect.origin() - viewport.origin()) * scale)
                            .floor()
                            .as_uvec2();
                        let max = glam::uvec2(layer.target.width, layer.target.height);
                        let end = (((rect.origin() + rect.extent() - viewport.origin()) * scale)
                            .ceil()
                            .as_uvec2())
                        .min(max);
                        if pos.x >= end.x || pos.y >= end.y {
                            continue;
                        }
                        let wh = end - pos;
                        let input = self.temp(wh.x, wh.y)?;
                        self.data.ops.push(Op::Copy(
                            layer.target.clone(),
                            input.clone(),
                            pos.to_array(),
                        ));
                        (
                            input,
                            rect,
                            State {
                                transform: glam::Mat4::IDENTITY,
                                ..s.clone()
                            },
                        )
                    };
                    let mut source = input;
                    'effects: for effect in effects {
                        let original = source.clone();
                        let checkpoint = (self.data.ops.len(), self.used);
                        let w = ((source.width as f32 * effect.scale).round() as u32).max(1);
                        let h = ((source.height as f32 * effect.scale).round() as u32).max(1);
                        for pass in &effect.passes {
                            let result = self
                                .gpu
                                .pipeline(&Pipeline {
                                    layouts: &[&self.post],
                                    vertex: &pass.vertex,
                                    fragment: &pass.fragment,
                                    ..Pipeline::new(&effect.id, &pass.wgsl)
                                })
                                .and_then(|pipeline| {
                                    self.temp(w, h).map(|target| (pipeline, target))
                                });
                            let (pipeline, target) = match result {
                                Ok(value) => value,
                                Err(error) => {
                                    self.recover(&format!("post-effect {}", effect.id), error)?;
                                    self.data.ops.truncate(checkpoint.0);
                                    self.used = checkpoint.1;
                                    source = original;
                                    continue 'effects;
                                }
                            };
                            let mut u = [[0.; 4]; 10];
                            u[0] = [w as f32, h as f32, 1. / w as f32, 1. / h as f32];
                            u[1] = [self.time as f32, scale, 0., 0.];
                            u[2..].copy_from_slice(&effect.params);
                            self.gpu.check_buffer_size(
                                size_of_val(&u) as u64,
                                w::BufferUsages::UNIFORM,
                            )?;
                            let buffer =
                                self.gpu
                                    .buffer("effect uniforms", &u, w::BufferUsages::UNIFORM);
                            let group = self.gpu.bind(
                                &self.post,
                                &[
                                    buffer.as_entire_binding(),
                                    w::BindingResource::TextureView(&source.view),
                                    w::BindingResource::Sampler(&self.gpu.sampler),
                                    w::BindingResource::TextureView(&original.view),
                                ],
                            );
                            self.data
                                .ops
                                .push(Op::Filter(target.clone(), pipeline, group));
                            source = target;
                        }
                    }
                    let mut i = Instance::new(&state, rect, viewport, self.data.mask(&state.mask));
                    i.radii = *radii;
                    i.props[0] = 5.;
                    self.data.emit(layer, i, &source.view);
                }
            }
        }
        Ok(())
    }
    fn text(
        &mut self,
        layer: &mut Layer,
        cmd: &Draw,
        t: &Text,
        brush: &Brush,
        sys: &mut TextSystem,
    ) -> Result<()> {
        let r = cmd.rect;
        let s = &cmd.state;
        let scale = layer.scale();
        let shaped = sys.layout(t, Some(r.w));
        let mask = self.data.mask(&s.mask);
        let grad = self.data.gradient(r, brush);
        let color = t.style.color.unwrap_or_else(|| brush.first());
        let offset = (r.origin() * scale).round();
        for span in &t.spans {
            if let Some(bg) = span.background {
                for rect in shaped.selection(span.range.clone()) {
                    let mut i = Instance::new(s, rect.offset(r.origin()), layer.viewport, mask);
                    i.color = bg.0;
                    self.data.emit(layer, i, &self.atlas.pages[0].view);
                }
            }
        }
        for line in shaped.buffer.layout_runs() {
            if line.line_top >= r.h {
                break;
            }
            let top = Rect::new(r.x, r.y + line.line_top, r.w, line.line_height);
            if top
                .bounds(s.transform)
                .intersect(s.clip)
                .intersect(layer.viewport)
                .is_empty()
            {
                continue;
            }
            for glyph in line.glyphs {
                let span = glyph.metadata.checked_sub(1).and_then(|i| t.spans.get(i));
                let tint = span.and_then(|s| s.color);
                let c = tint.unwrap_or(color);
                if let Some(span) = span {
                    for (draw, y) in [(span.underline, 2.), (span.strike, -glyph.font_size * 0.32)]
                    {
                        if !draw {
                            continue;
                        }
                        let b = Rect::new(r.x + glyph.x, r.y + line.line_y + y, glyph.w, 1.);
                        let mut i = Instance::new(s, b, layer.viewport, mask);
                        i.color = c.0;
                        self.data.emit(layer, i, &self.atlas.pages[0].view);
                    }
                }
                let pos =
                    glyph.physical((offset.x, offset.y + (line.line_y * scale).round()), scale);
                let Some(g) = self.atlas.get(&self.gpu, sys, pos.cache_key)? else {
                    continue;
                };
                let dst = Rect::new(
                    (pos.x + g.left) as f32 / scale,
                    (pos.y - g.top) as f32 / scale,
                    g.rect.w / scale,
                    g.rect.h / scale,
                );
                let mut i = Instance::new(s, dst, layer.viewport, mask);
                let page = &self.atlas.pages[g.page];
                i.uv = g.rect.array().map(|x| x / page.width as f32);
                i.props[0] = if g.color { 8. } else { 6. };
                i.color = c.0;
                if tint.is_none() {
                    i.indices[0] = grad;
                }
                self.data.emit(layer, i, &page.view);
            }
        }
        Ok(())
    }
}
