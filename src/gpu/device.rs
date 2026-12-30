use super::{GpuLimits, GpuOptions, PipelineStats, cache::PipelineCache};
use crate::{Color, Image};
use anyhow::{Context, Result, ensure};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};
use wgpu::{self as w, util::DeviceExt};

pub const FORMAT: w::TextureFormat = w::TextureFormat::Rgba8Unorm;

#[derive(Clone, Debug)]
pub struct Target {
    pub texture: w::Texture,
    pub view: w::TextureView,
    pub width: u32,
    pub height: u32,
}
impl Target {
    pub fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }
    pub fn format(&self) -> w::TextureFormat {
        self.texture.format()
    }
    pub fn extent(&self) -> w::Extent3d {
        self.texture.size()
    }
    pub fn bytes(&self, gpu: &Gpu) -> Result<Vec<u8>> {
        ensure!(self.format() == FORMAT, "readback requires an RGBA8 target");
        let row = self.width * 4;
        let pitch = row.next_multiple_of(w::COPY_BYTES_PER_ROW_ALIGNMENT);
        let bytes = u64::from(pitch) * u64::from(self.height);
        ensure!(
            bytes <= gpu.device.limits().max_buffer_size,
            "readback exceeds buffer limit"
        );
        let buf = gpu.device.create_buffer(&w::BufferDescriptor {
            label: Some("scraps_ui readback"),
            size: bytes,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.encoder();
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &buf,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: Some(self.height),
                },
            },
            self.extent(),
        );
        let index = gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        buf.slice(..).map_async(w::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        gpu.device.poll(w::PollType::Wait {
            submission_index: Some(index),
            timeout: Some(std::time::Duration::from_secs(30)),
        })?;
        rx.recv()??;
        let mut out = Vec::with_capacity((row * self.height) as usize);
        {
            let data = buf.slice(..).get_mapped_range()?;
            for line in data.chunks_exact(pitch as usize) {
                out.extend_from_slice(&line[..row as usize]);
            }
        }
        buf.unmap();
        Ok(out)
    }
    pub fn save(&self, gpu: &Gpu, path: impl AsRef<std::path::Path>) -> Result<()> {
        let mut data = self.bytes(gpu)?;
        crate::media::unpremultiply(&mut data);
        image::save_buffer(
            path,
            &data,
            self.width,
            self.height,
            image::ColorType::Rgba8,
        )?;
        Ok(())
    }
}

/// Resources shared between the UI compositor, custom passes and the 3D renderer.
#[derive(Clone)]
pub struct Gpu {
    pub instance: w::Instance,
    pub adapter: w::Adapter,
    pub device: w::Device,
    pub queue: w::Queue,
    pub sampler: w::Sampler,
    layouts: Rc<RefCell<HashMap<Vec<w::BindingType>, w::BindGroupLayout>>>,
    pipelines: Rc<RefCell<PipelineCache>>,
    pub(super) driver: Rc<RefCell<Option<w::PipelineCache>>>,
    limits: GpuLimits,
}
impl Gpu {
    // Prefer the native Direct3D backend on Windows. Creating a Vulkan
    // instance eagerly also loads third-party display drivers in processes
    // that never use them, including headless hosts and service sessions.
    pub(crate) fn instance(descriptor: w::InstanceDescriptor) -> w::Instance {
        #[cfg(windows)]
        let descriptor = if std::env::var_os("WGPU_BACKEND").is_none() {
            w::InstanceDescriptor {
                backends: w::Backends::DX12,
                ..descriptor
            }
        } else {
            descriptor
        };
        w::Instance::new(descriptor)
    }
    pub fn headless() -> Result<Self> {
        Self::headless_with(GpuOptions::from_env()?)
    }
    pub fn headless_with(options: GpuOptions) -> Result<Self> {
        let instance = Self::instance(w::InstanceDescriptor::new_without_display_handle_from_env());
        pollster::block_on(Self::request_with(instance, None, options))
    }
    pub async fn request(instance: w::Instance, surface: Option<&w::Surface<'_>>) -> Result<Self> {
        Self::request_with(instance, surface, GpuOptions::from_env()?).await
    }
    pub async fn request_with(
        instance: w::Instance,
        surface: Option<&w::Surface<'_>>,
        options: GpuOptions,
    ) -> Result<Self> {
        options.limits.validate()?;
        let adapter = if let Some(name) = options.adapter_name {
            let name = name.to_lowercase();
            ensure!(
                !options.force_fallback_adapter,
                "cannot combine a named adapter with force_fallback_adapter"
            );
            instance
                .enumerate_adapters(w::Backends::all())
                .await
                .into_iter()
                .find(|adapter| {
                    surface.is_none_or(|s| adapter.is_surface_supported(s))
                        && adapter.get_info().name.to_lowercase().contains(&name)
                })
                .with_context(|| format!("no compatible WebGPU adapter matching {name:?}"))?
        } else {
            instance
                .request_adapter(&w::RequestAdapterOptions {
                    compatible_surface: surface,
                    power_preference: options.power_preference,
                    force_fallback_adapter: options.force_fallback_adapter,
                    ..Default::default()
                })
                .await
                .context("finding a WebGPU adapter")?
        };
        let required_features = if options.driver_cache {
            adapter.features() & w::Features::PIPELINE_CACHE
        } else {
            w::Features::empty()
        };
        #[cfg(target_os = "linux")]
        let required_features =
            required_features | (adapter.features() & w::Features::VULKAN_EXTERNAL_MEMORY_DMA_BUF);
        let (device, queue) = adapter
            .request_device(&w::DeviceDescriptor {
                label: Some("scrapsUI"),
                required_features,
                memory_hints: w::MemoryHints::MemoryUsage,
                required_limits: w::Limits::default().using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .context("opening a WebGPU device")?;
        Self::from_device_with_limits(instance, adapter, device, queue, options.limits)
    }
    pub fn from_device(
        instance: w::Instance,
        adapter: w::Adapter,
        device: w::Device,
        queue: w::Queue,
    ) -> Self {
        Self::from_device_with_limits(instance, adapter, device, queue, GpuLimits::default())
            .expect("valid default limits")
    }
    pub fn from_device_with_limits(
        instance: w::Instance,
        adapter: w::Adapter,
        device: w::Device,
        queue: w::Queue,
        limits: GpuLimits,
    ) -> Result<Self> {
        limits.validate()?;
        let driver = device
            .features()
            .contains(w::Features::PIPELINE_CACHE)
            .then(|| {
                // SAFETY: an empty native cache never consumes external driver bytes.
                unsafe {
                    device.create_pipeline_cache(&w::PipelineCacheDescriptor {
                        label: Some("scrapsUI"),
                        data: None,
                        fallback: true,
                    })
                }
            });
        let sampler = device.create_sampler(&w::SamplerDescriptor {
            label: Some("scraps_ui linear"),
            min_filter: w::FilterMode::Linear,
            mag_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            sampler,
            limits,
            driver: Rc::new(RefCell::new(driver)),
            layouts: Default::default(),
            pipelines: Default::default(),
        })
    }
    pub fn limits(&self) -> &GpuLimits {
        &self.limits
    }
    pub fn encoder(&self) -> w::CommandEncoder {
        self.device
            .create_command_encoder(&w::CommandEncoderDescriptor {
                label: Some("scraps_ui"),
            })
    }
    pub fn target(&self, w: u32, h: u32) -> Result<Target> {
        self.target_format(w, h, FORMAT)
    }
    pub fn target_format(
        &self,
        width: u32,
        height: u32,
        format: w::TextureFormat,
    ) -> Result<Target> {
        let max = self
            .device
            .limits()
            .max_texture_dimension_2d
            .min(self.limits.max_texture_dimension)
            .min(self.limits.max_offscreen_dimension);
        ensure!(
            width > 0 && height > 0 && width <= max && height <= max,
            "target size {width} × {height} outside [1,{max}]"
        );
        let usage = if format.is_depth_stencil_format() {
            w::TextureUsages::RENDER_ATTACHMENT
        } else {
            w::TextureUsages::RENDER_ATTACHMENT
                | w::TextureUsages::TEXTURE_BINDING
                | w::TextureUsages::COPY_SRC
                | w::TextureUsages::COPY_DST
        };
        let texture = self.device.create_texture(&w::TextureDescriptor {
            label: Some("scraps_ui target"),
            size: w::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Ok(Target {
            width,
            height,
            texture,
            view,
        })
    }
    pub fn upload(&self, image: &Image) -> Result<Target> {
        let t = self.target(image.width(), image.height())?;
        self.write_rgba(&t, 0, 0, t.width, t.height, image.pixels())?;
        Ok(t)
    }
    pub fn write_rgba(
        &self,
        t: &Target,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<()> {
        ensure!(
            t.format() == FORMAT
                && width > 0
                && height > 0
                && x <= t.width
                && y <= t.height
                && width <= t.width - x
                && height <= t.height - y
                && pixels.len() == width as usize * height as usize * 4,
            "invalid texture upload"
        );
        self.queue.write_texture(
            w::TexelCopyTextureInfo {
                origin: w::Origin3d { x, y, z: 0 },
                ..t.texture.as_image_copy()
            },
            pixels,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            w::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Ok(())
    }
    pub(crate) fn check_buffer_size(&self, len: u64, usage: w::BufferUsages) -> Result<()> {
        let hardware = self.device.limits();
        ensure!(
            len > 0 && len <= hardware.max_buffer_size,
            "invalid GPU buffer size"
        );
        if usage.contains(w::BufferUsages::UNIFORM) {
            ensure!(
                len <= self
                    .limits
                    .max_uniform_buffer_binding_size
                    .min(hardware.max_uniform_buffer_binding_size),
                "uniform exceeds GPU budget"
            );
        }
        if usage.contains(w::BufferUsages::STORAGE) {
            ensure!(
                len <= self
                    .limits
                    .max_storage_buffer_binding_size
                    .min(hardware.max_storage_buffer_binding_size),
                "storage exceeds GPU budget"
            );
        }
        Ok(())
    }
    /// Upload a typed slice with validation against the configured resource budget.
    pub fn try_buffer<T: bytemuck::Pod>(
        &self,
        label: &str,
        data: &[T],
        usage: w::BufferUsages,
    ) -> Result<w::Buffer> {
        self.check_buffer_size(std::mem::size_of_val(data) as u64, usage)?;
        self.validated(label, || self.buffer(label, data, usage))
    }
    /// Direct wgpu upload for callers who already validated the descriptor.
    pub fn buffer<T: bytemuck::Pod>(
        &self,
        label: &str,
        data: &[T],
        usage: w::BufferUsages,
    ) -> w::Buffer {
        self.device
            .create_buffer_init(&w::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(data),
                usage,
            })
    }
    /// Collect WGSL, layout or pipeline validation errors with their source context.
    pub fn validated<T>(&self, label: &str, build: impl FnOnce() -> T) -> Result<T> {
        let scope = self.device.push_error_scope(w::ErrorFilter::Validation);
        let value = build();
        if let Some(error) = pollster::block_on(scope.pop()) {
            anyhow::bail!("{label}: {error}");
        }
        Ok(value)
    }
    pub fn shader(&self, label: &str, wgsl: &str) -> Result<w::ShaderModule> {
        self.validated(label, || {
            self.device.create_shader_module(w::ShaderModuleDescriptor {
                label: Some(label),
                source: w::ShaderSource::Wgsl(wgsl.into()),
            })
        })
    }
    /// Return structured source locations for both validation errors and warnings.
    pub fn shader_diagnostics(&self, label: &str, wgsl: &str) -> Vec<w::CompilationMessage> {
        let scope = self.device.push_error_scope(w::ErrorFilter::Validation);
        let module = self.device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some(label),
            source: w::ShaderSource::Wgsl(wgsl.into()),
        });
        let mut messages = pollster::block_on(module.get_compilation_info()).messages;
        if let Some(error) = pollster::block_on(scope.pop())
            && messages.is_empty()
        {
            messages.push(w::CompilationMessage {
                message: error.to_string(),
                message_type: w::CompilationMessageType::Error,
                location: None,
            });
        }
        messages.truncate(self.limits.max_shader_diagnostics);
        messages
    }
    /// Use wgpu's validated SPIR-V input path. No unchecked driver passthrough.
    #[cfg(feature = "spirv")]
    pub fn shader_spirv(&self, label: &str, words: &[u32]) -> Result<w::ShaderModule> {
        ensure!(
            words.len() >= 5 && words[0] == 0x07230203,
            "invalid SPIR-V header"
        );
        self.validated(label, || {
            self.device.create_shader_module(w::ShaderModuleDescriptor {
                label: Some(label),
                source: w::ShaderSource::SpirV(words.into()),
            })
        })
    }
    pub fn pipeline_count(&self) -> usize {
        self.pipeline_stats().entries
    }
    pub fn pipeline_stats(&self) -> PipelineStats {
        self.pipelines.borrow().stats()
    }
    pub fn clear_pipelines(&self) {
        *self.pipelines.borrow_mut() = PipelineCache::default();
    }
    /// The cache key includes WGSL, target format, entry points, blending and the layout.
    pub fn pipeline(&self, p: &Pipeline<'_>) -> Result<w::RenderPipeline> {
        #[cfg(feature = "baked-spirv")]
        if let Some(words) = super::baked_spirv(p.wgsl) {
            return self.pipeline_spirv(p, words);
        }
        self.cached(p, p.wgsl, || self.shader(p.label, p.wgsl))
    }
    /// Use SPIR-V words as the module and the supplied pipeline's layout, entry
    /// points and formats. The WGSL field is ignored for this call.
    #[cfg(feature = "spirv")]
    pub fn pipeline_spirv(&self, p: &Pipeline<'_>, words: &[u32]) -> Result<w::RenderPipeline> {
        self.cached(p, words, || self.shader_spirv(p.label, words))
    }
    fn cached<S: Hash + ?Sized>(
        &self,
        p: &Pipeline<'_>,
        source: &S,
        build: impl FnOnce() -> Result<w::ShaderModule>,
    ) -> Result<w::RenderPipeline> {
        ensure!(
            p.layouts.len() <= self.limits.max_bind_groups as usize,
            "pipeline exceeds bind group budget"
        );
        let mut hash = DefaultHasher::new();
        (
            std::any::type_name::<S>(),
            source,
            p.format,
            p.vertex,
            p.fragment,
            p.blend,
            p.layouts,
            p.buffers,
            p.depth,
        )
            .hash(&mut hash);
        let key = hash.finish();
        if let Some(hit) = self.pipelines.borrow_mut().get(key) {
            return hit.map_err(anyhow::Error::msg);
        }
        let result = build().and_then(|module| self.compile_pipeline(p, module));
        self.pipelines.borrow_mut().insert(
            key,
            result.as_ref().cloned().map_err(|e| format!("{e:#}")),
            self.limits.pipeline_cache_entries,
        );
        result
    }
    fn compile_pipeline(
        &self,
        p: &Pipeline<'_>,
        module: w::ShaderModule,
    ) -> Result<w::RenderPipeline> {
        self.validated(p.label, || {
            let layouts = p.layouts.iter().map(|l| Some(*l)).collect::<Vec<_>>();
            let layout = (!layouts.is_empty()).then(|| {
                self.device
                    .create_pipeline_layout(&w::PipelineLayoutDescriptor {
                        label: Some(p.label),
                        bind_group_layouts: &layouts,
                        immediate_size: 0,
                    })
            });
            self.device
                .create_render_pipeline(&w::RenderPipelineDescriptor {
                    label: Some(p.label),
                    layout: layout.as_ref(),
                    vertex: w::VertexState {
                        module: &module,
                        entry_point: Some(p.vertex),
                        compilation_options: Default::default(),
                        buffers: p.buffers,
                    },
                    primitive: Default::default(),
                    depth_stencil: p.depth.then_some(w::DepthStencilState {
                        format: w::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(w::CompareFunction::Less),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(w::FragmentState {
                        module: &module,
                        entry_point: Some(p.fragment),
                        compilation_options: Default::default(),
                        targets: &[Some(w::ColorTargetState {
                            format: p.format,
                            blend: p.blend,
                            write_mask: w::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: self.driver.borrow().as_ref(),
                })
        })
    }
    pub fn bind(
        &self,
        layout: &w::BindGroupLayout,
        resources: &[w::BindingResource<'_>],
    ) -> w::BindGroup {
        let entries = resources
            .iter()
            .enumerate()
            .map(|(i, v)| w::BindGroupEntry {
                binding: i as u32,
                resource: v.clone(),
            })
            .collect::<Vec<_>>();
        self.device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("scraps_ui resources"),
            layout,
            entries: &entries,
        })
    }
    pub fn layout(&self, kinds: &[w::BindingType]) -> w::BindGroupLayout {
        if let Some(hit) = self.layouts.borrow().get(kinds) {
            return hit.clone();
        }
        let entries = kinds
            .iter()
            .copied()
            .enumerate()
            .map(|(i, ty)| w::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: w::ShaderStages::VERTEX_FRAGMENT,
                ty,
                count: None,
            })
            .collect::<Vec<_>>();
        let layout = self
            .device
            .create_bind_group_layout(&w::BindGroupLayoutDescriptor {
                label: Some("scraps_ui layout"),
                entries: &entries,
            });
        self.layouts
            .borrow_mut()
            .insert(kinds.to_vec(), layout.clone());
        layout
    }
}

pub struct Pipeline<'a> {
    pub label: &'a str,
    pub wgsl: &'a str,
    pub format: w::TextureFormat,
    pub vertex: &'a str,
    pub fragment: &'a str,
    pub blend: Option<w::BlendState>,
    pub layouts: &'a [&'a w::BindGroupLayout],
    pub buffers: &'a [Option<w::VertexBufferLayout<'a>>],
    pub depth: bool,
}
impl<'a> Pipeline<'a> {
    pub fn new(label: &'a str, wgsl: &'a str) -> Self {
        Self {
            label,
            wgsl,
            format: FORMAT,
            vertex: "vs_main",
            fragment: "fs_main",
            blend: None,
            layouts: &[],
            buffers: &[],
            depth: false,
        }
    }
}
pub const UNIFORM: w::BindingType = w::BindingType::Buffer {
    ty: w::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};
pub const STORAGE: w::BindingType = w::BindingType::Buffer {
    ty: w::BufferBindingType::Storage { read_only: true },
    has_dynamic_offset: false,
    min_binding_size: None,
};
pub const TEXTURE: w::BindingType = w::BindingType::Texture {
    sample_type: w::TextureSampleType::Float { filterable: true },
    view_dimension: w::TextureViewDimension::D2,
    multisampled: false,
};
pub const SAMPLER: w::BindingType = w::BindingType::Sampler(w::SamplerBindingType::Filtering);
pub fn clear(c: Color) -> w::Color {
    let [r, g, b, a] = c.0.map(f64::from);
    w::Color {
        r: r * a,
        g: g * a,
        b: b * a,
        a,
    }
}
pub fn attachment(view: &w::TextureView, color: Option<Color>) -> w::RenderPassColorAttachment<'_> {
    w::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: w::Operations {
            load: color.map_or(w::LoadOp::Load, |c| w::LoadOp::Clear(clear(c))),
            store: w::StoreOp::Store,
        },
    }
}
pub fn fullscreen(
    encoder: &mut w::CommandEncoder,
    view: &w::TextureView,
    pipeline: &w::RenderPipeline,
    bind: &w::BindGroup,
) {
    fullscreen_load(encoder, view, pipeline, bind, Some(Color::TRANSPARENT));
}
pub(super) fn fullscreen_load(
    encoder: &mut w::CommandEncoder,
    view: &w::TextureView,
    pipeline: &w::RenderPipeline,
    bind: &w::BindGroup,
    clear: Option<Color>,
) {
    let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
        label: Some("scraps_ui fullscreen"),
        color_attachments: &[Some(attachment(view, clear))],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind, &[]);
    pass.draw(0..3, 0..1);
}

/// Custom WebGPU passes can render to a retained target without a CPU readback.
pub struct SurfaceFrame<'a> {
    pub gpu: &'a Gpu,
    pub encoder: &'a mut w::CommandEncoder,
    pub target: &'a Target,
    pub time: f64,
    pub scale: f32,
}
pub trait GpuSurface {
    fn render(&self, frame: &mut SurfaceFrame<'_>) -> Result<()>;
    /// Set to a stable revision to skip identical frames.
    fn revision(&self) -> Option<u64> {
        None
    }
    fn resolution_scale(&self) -> f32 {
        1.
    }
    fn premultiplied(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a WebGPU adapter"]
    fn device_and_readback() -> Result<()> {
        let gpu = Gpu::headless()?;
        eprintln!("GPU {:?}", gpu.adapter.get_info());
        let t = gpu.target(7, 3)?;
        let mut encoder = gpu.encoder();
        drop(encoder.begin_render_pass(&w::RenderPassDescriptor {
            color_attachments: &[Some(attachment(&t.view, Some(crate::rgba(0xff0000, 128))))],
            ..Default::default()
        }));
        gpu.queue.submit([encoder.finish()]);
        let out = t.bytes(&gpu)?;
        assert_eq!(out, [128, 0, 0, 128].repeat(21));
        assert!(gpu.shader("bad", "fn broken(").is_err());
        assert!(gpu.target(0, 1).is_err());
        Ok(())
    }
}
