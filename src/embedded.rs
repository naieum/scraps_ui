//! Embedding uses the same runtime, layout and WebGPU compositor as a native window.
use crate::{gpu::Target, *};
use anyhow::{Result, ensure};
use std::{path::Path, time::Instant};

pub struct Embedded {
    pub runtime: Runtime,
    pub renderer: Renderer,
    pub clear: Option<Color>,
    pub scale: f32,
    target: Option<Target>,
    start: Instant,
}
impl Embedded {
    pub fn offscreen(theme: Theme, view: impl FnMut(&mut Ui) -> Element + 'static) -> Result<Self> {
        Self::new(Runtime::new(theme, view), Renderer::headless()?)
    }
    pub fn new(runtime: Runtime, renderer: Renderer) -> Result<Self> {
        Ok(Self {
            runtime,
            renderer,
            clear: None,
            scale: 1.,
            target: None,
            start: Instant::now(),
        })
    }
    pub fn input(&mut self, input: Input) {
        self.runtime
            .handle_at(input, self.start.elapsed().as_secs_f64());
    }
    pub fn set_pointer(&mut self, x: f32, y: f32) {
        self.input(Input::Pointer(vec2(x, y)));
    }
    pub fn set_mouse_down(&mut self, down: bool) {
        self.input(Input::Mouse(Button::Primary, down));
    }
    pub fn set_wheel(&mut self, x: f32, y: f32) {
        self.input(Input::Wheel(vec2(x, y)));
    }
    fn prepare(&mut self, w: u32, h: u32, time: f64) -> Result<()> {
        ensure!(
            self.scale > 0. && self.scale.is_finite(),
            "invalid pixel scale"
        );
        if self.target.as_ref().is_none_or(|t| t.size() != [w, h]) {
            self.target = Some(self.renderer.gpu.target(w, h)?);
        }
        self.runtime
            .frame(vec2(w as f32, h as f32) / self.scale, self.scale, time)?;
        Ok(())
    }
    /// Record UI rendering into the host's command encoder. The returned handle
    /// shares storage with this host's next frame of the same dimensions.
    /// Submit the encoder before starting another frame on this renderer.
    pub fn encode_at(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        w: u32,
        h: u32,
        time: f64,
    ) -> Result<Target> {
        self.prepare(w, h, time)?;
        let target = self.target.as_ref().unwrap();
        let rt = &mut self.runtime;
        self.renderer.encode(
            encoder,
            &rt.canvas,
            &mut rt.text,
            target,
            self.scale,
            time,
            self.clear.unwrap_or(rt.ui.theme.bg),
        )?;
        Ok(target.clone())
    }
    /// Composite this UI over an existing single-sample color view without a
    /// readback or submission. The host retains ownership of the encoder.
    ///
    /// The view should cover the base mip of the texture. Use a transparent
    /// root where the scene should remain visible. Time is in seconds, logical
    /// positions are in points, and [Self::scale] maps points to pixels.
    pub fn encode_overlay(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        destination: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        time: f64,
    ) -> Result<gpu::RenderStats> {
        let size = destination.texture().size();
        self.prepare(size.width, size.height, time)?;
        let target = self.target.as_ref().unwrap();
        let rt = &mut self.runtime;
        self.renderer.encode(
            encoder,
            &rt.canvas,
            &mut rt.text,
            target,
            self.scale,
            time,
            Color::TRANSPARENT,
        )?;
        self.renderer
            .composite(encoder, target, destination, format)?;
        let mut stats = self.renderer.stats;
        stats.passes += 1;
        stats.draws += 1;
        Ok(stats)
    }
    /// Dimensions are physical pixels. Input and layout use logical pixels.
    pub fn texture_at(&mut self, w: u32, h: u32, time: f64) -> Result<&Target> {
        self.prepare(w, h, time)?;
        let target = self.target.as_ref().unwrap();
        let rt = &mut self.runtime;
        self.renderer.render(
            &rt.canvas,
            &mut rt.text,
            target,
            self.scale,
            time,
            self.clear.unwrap_or(rt.ui.theme.bg),
        )?;
        Ok(target)
    }
    pub fn render_at(&mut self, w: u32, h: u32, time: f64) -> Result<Vec<u8>> {
        let target = self.texture_at(w, h, time)?.clone();
        target.bytes(&self.renderer.gpu)
    }
    /// Top-down premultiplied RGBA8, tightly packed.
    pub fn render(&mut self, w: u32, h: u32) -> Result<Vec<u8>> {
        self.render_at(w, h, self.start.elapsed().as_secs_f64())
    }
    pub fn save(&mut self, w: u32, h: u32, time: f64, path: impl AsRef<Path>) -> Result<()> {
        let target = self.texture_at(w, h, time)?.clone();
        target.save(&self.renderer.gpu, path)
    }
}
