use super::{Entry, Preset, UniformBlock};
use crate::{
    Color, Image,
    gpu::{self, Pipeline, SurfaceFrame, Target},
};
use anyhow::{Context, Result};
use wgpu as w;

struct Pass {
    index: usize,
    clear: bool,
    pipeline: w::RenderPipeline,
}

/// Each bit of the parity index chooses which twin is readable for that state.
/// Writing flips one bit. All possible bind groups are built once at setup.
pub(super) struct Plan {
    pub(super) device: w::Device,
    pub(super) size: [u32; 2],
    uniform: w::Buffer,
    states: Vec<[Target; 2]>,
    groups: Vec<w::BindGroup>,
    parity: usize,
    passes: Vec<Pass>,
    display: w::RenderPipeline,
}
impl Plan {
    pub(super) fn new(
        frame: &mut SurfaceFrame<'_>,
        preset: &Preset,
        input: Option<&Image>,
    ) -> Result<Self> {
        let gpu = frame.gpu;
        let m = &preset.manifest;
        let size = frame.target.size();
        let mut kinds = vec![gpu::UNIFORM, gpu::TEXTURE, gpu::SAMPLER];
        kinds.extend(std::iter::repeat_n(gpu::TEXTURE, m.state.textures.len()));
        let layout = gpu.layout(&kinds);
        let pipeline = |e: &Entry, format, blend| {
            gpu.pipeline(&Pipeline {
                vertex: &e.vertex,
                fragment: &e.fragment,
                format,
                blend,
                layouts: &[&layout],
                ..Pipeline::new(&m.id, &preset.wgsl)
            })
        };
        let display = pipeline(&m.entry, frame.target.format(), None)?;
        let mut passes = Vec::new();
        for stage in &m.passes {
            let index = m
                .state
                .textures
                .iter()
                .position(|t| t.name == stage.target)
                .context("unknown pass target")?;
            let blend = match stage.blend.as_str() {
                "alpha" => Some(w::BlendState::ALPHA_BLENDING),
                "premultiplied" => Some(w::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                "additive" => {
                    let add = w::BlendComponent {
                        src_factor: w::BlendFactor::One,
                        dst_factor: w::BlendFactor::One,
                        operation: w::BlendOperation::Add,
                    };
                    Some(w::BlendState {
                        color: add,
                        alpha: add,
                    })
                }
                _ => None,
            };
            passes.push(Pass {
                index,
                clear: stage.clear.unwrap_or(true),
                pipeline: pipeline(&stage.entry, m.state.textures[index].format(), blend)?,
            });
        }
        let uniform = gpu.try_buffer(
            "shader parameters",
            &[0f32; 112],
            w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
        )?;
        let color = if let Some(img) = input {
            gpu.upload(img)?
        } else {
            let t = gpu.target(1, 1)?;
            gpu.write_rgba(&t, 0, 0, 1, 1, &[255; 4])?;
            t
        };
        let mut states = Vec::new();
        for desc in &m.state.textures {
            let [width, height] = desc.size(size);
            let make = || gpu.target_format(width, height, desc.format());
            let pair = [make()?, make()?];
            let init = if desc.init == "one" {
                Color::WHITE
            } else {
                Color::TRANSPARENT
            };
            for t in &pair {
                drop(frame.encoder.begin_render_pass(&w::RenderPassDescriptor {
                    label: Some("initialize shader state"),
                    color_attachments: &[Some(gpu::attachment(&t.view, Some(init)))],
                    ..Default::default()
                }));
            }
            states.push(pair);
        }
        // The surface ABI has one shared sampler at binding 2.
        let first = m.state.textures.first();
        let address = match first.map(|t| t.wrap.as_str()) {
            Some("repeat") => w::AddressMode::Repeat,
            Some("mirror") => w::AddressMode::MirrorRepeat,
            _ => w::AddressMode::ClampToEdge,
        };
        let filter = if first.is_some_and(|t| t.filter == "nearest") {
            w::FilterMode::Nearest
        } else {
            w::FilterMode::Linear
        };
        let sampler = gpu.device.create_sampler(&w::SamplerDescriptor {
            address_mode_u: address,
            address_mode_v: address,
            mag_filter: filter,
            min_filter: filter,
            ..Default::default()
        });
        let groups = (0..(1 << states.len()))
            .map(|mask: usize| {
                let mut resources = vec![
                    uniform.as_entire_binding(),
                    w::BindingResource::TextureView(&color.view),
                    w::BindingResource::Sampler(&sampler),
                ];
                for (i, pair) in states.iter().enumerate() {
                    resources.push(w::BindingResource::TextureView(&pair[(mask >> i) & 1].view));
                }
                gpu.bind(&layout, &resources)
            })
            .collect();
        Ok(Self {
            device: gpu.device.clone(),
            size,
            uniform,
            states,
            groups,
            parity: 0,
            passes,
            display,
        })
    }
    pub(super) fn render(&mut self, frame: &mut SurfaceFrame<'_>, u: &UniformBlock) {
        frame
            .gpu
            .queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(u));
        for stage in &self.passes {
            let pair = &self.states[stage.index];
            let read = (self.parity >> stage.index) & 1;
            let dst = &pair[1 - read];
            if !stage.clear {
                frame.encoder.copy_texture_to_texture(
                    pair[read].texture.as_image_copy(),
                    dst.texture.as_image_copy(),
                    dst.extent(),
                );
            }
            let mut pass = frame.encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("shader state"),
                color_attachments: &[Some(gpu::attachment(
                    &dst.view,
                    stage.clear.then_some(Color::TRANSPARENT),
                ))],
                ..Default::default()
            });
            pass.set_pipeline(&stage.pipeline);
            pass.set_bind_group(0, &self.groups[self.parity], &[]);
            pass.draw(0..3, 0..1);
            self.parity ^= 1 << stage.index;
        }
        gpu::fullscreen(
            frame.encoder,
            &frame.target.view,
            &self.display,
            &self.groups[self.parity],
        );
    }
}
