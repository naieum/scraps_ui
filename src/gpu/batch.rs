use super::*;
use crate::{
    Brush, Color, Rect, Shape,
    canvas::{Draw, Mask, State},
};
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec2};
use std::{collections::HashMap, ops::Range, rc::Rc};
use wgpu as w;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct Instance {
    pub model: [[f32; 4]; 4],
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub radii: [f32; 4],
    pub color: [f32; 4],
    pub border: [f32; 4],
    pub props: [f32; 4],
    pub details: [f32; 4],
    pub uv: [f32; 4],
    pub indices: [f32; 4],
    pub viewport: [f32; 4],
}
impl Instance {
    pub fn new(s: &State, r: Rect, viewport: Rect, mask: f32) -> Self {
        Self {
            model: s.transform.to_cols_array_2d(),
            rect: r.array(),
            clip: s.clip.intersect(viewport).array(),
            radii: [0.; 4],
            color: Color::WHITE.0,
            border: [0.; 4],
            props: [0., s.alpha, 0., 0.],
            details: [0.; 4],
            uv: [0., 0., 1., 1.],
            indices: [-1., mask, 0., -1.],
            viewport: viewport.array(),
        }
    }
}

pub(super) struct Batch {
    pub texture: w::TextureView,
    pub range: Range<u32>,
}
pub(super) struct Layer {
    pub target: Target,
    pub viewport: Rect,
    pub clear: Option<Color>,
    pub batches: Vec<Batch>,
}
impl Layer {
    pub fn new(target: &Target, viewport: Rect, color: Color) -> Self {
        Self {
            target: target.clone(),
            viewport,
            clear: Some(color),
            batches: vec![],
        }
    }
    pub fn scale(&self) -> f32 {
        self.target.width as f32 / self.viewport.w
    }
    pub fn flush(&mut self, data: &mut Data) {
        if self.clear.is_some() || !self.batches.is_empty() {
            data.ops.push(Op::Draw(
                self.target.clone(),
                self.clear.take(),
                std::mem::take(&mut self.batches),
            ));
        }
    }
}
pub(super) enum Op {
    Draw(Target, Option<Color>, Vec<Batch>),
    Copy(Target, Target, [u32; 2]),
    Filter(Target, w::RenderPipeline, w::BindGroup),
}

#[derive(Default)]
pub(super) struct Data {
    pub instances: Vec<Instance>,
    pub extra: Vec<[f32; 4]>,
    pub ops: Vec<Op>,
    masks: HashMap<*const Mask, f32>,
}
impl Data {
    pub fn clear(&mut self) {
        self.instances.clear();
        self.extra.clear();
        self.extra.push([0.; 4]);
        self.ops.clear();
        self.masks.clear();
    }
    pub fn mask(&mut self, mask: &Option<Rc<Mask>>) -> f32 {
        let Some(m) = mask else {
            return -1.;
        };
        let key = Rc::as_ptr(m);
        if let Some(&index) = self.masks.get(&key) {
            return index;
        }
        let parent = self.mask(&m.parent);
        let mat = m.transform;
        let plane = |v: glam::Vec4| glam::vec3(v.x, v.y, v.w);
        let inverse =
            Mat3::from_cols(plane(mat.x_axis), plane(mat.y_axis), plane(mat.w_axis)).inverse();
        let idx = self.extra.len() as f32;
        let kind = match &m.path {
            Some(crate::ClipPath::Polygon(p)) => p.len() as f32,
            Some(crate::ClipPath::Ellipse(_)) => -1.,
            _ => 0.,
        };
        self.extra.extend([
            m.rect.array(),
            m.radii,
            inverse.x_axis.extend(parent).to_array(),
            inverse.y_axis.extend(kind).to_array(),
            inverse.z_axis.extend(0.).to_array(),
        ]);
        if let Some(crate::ClipPath::Polygon(p)) = &m.path {
            self.extra.extend(p.iter().map(|v| [v.x, v.y, 0., 0.]));
        }
        self.masks.insert(key, idx);
        idx
    }
    pub fn gradient(&mut self, r: Rect, b: &Brush) -> f32 {
        let size = r.extent();
        let (radial, p, v, stops) = match b {
            Brush::Solid(_) => return -1.,
            Brush::Linear { from, to, stops } => {
                let d = (*to - *from) * size;
                (
                    0.,
                    r.origin() + *from * size,
                    d / d.length_squared().max(1e-8),
                    stops,
                )
            }
            Brush::Radial {
                center,
                radius,
                stops,
            } => (
                1.,
                r.origin() + *center * size,
                (*radius * size).abs().max(Vec2::splat(1e-5)).recip(),
                stops,
            ),
        };
        if stops.is_empty() {
            return -1.;
        }
        let idx = self.extra.len() as f32;
        self.extra.push([stops.len() as f32, radial, 0., 0.]);
        self.extra.push([p.x, p.y, v.x, v.y]);
        for (t, c) in stops {
            self.extra.extend([[*t, 0., 0., 0.], c.0]);
        }
        idx
    }
    pub fn emit(&mut self, layer: &mut Layer, item: Instance, view: &w::TextureView) {
        let n = self.instances.len() as u32;
        self.instances.push(item);
        if let Some(last) = layer.batches.last_mut()
            && &last.texture == view
            && last.range.end == n
        {
            last.range.end += 1;
        } else {
            layer.batches.push(Batch {
                texture: view.clone(),
                range: n..n + 1,
            });
        }
    }
    pub fn shape(
        &mut self,
        layer: &mut Layer,
        cmd: &Draw,
        s: &Shape,
        fill: &Brush,
        stroke: (&Brush, f32),
        tex: &w::TextureView,
    ) {
        let mut i = Instance::new(
            &cmd.state,
            cmd.rect,
            layer.viewport,
            self.mask(&cmd.state.mask),
        );
        i.color = fill.first().0;
        i.indices[0] = self.gradient(cmd.rect, fill);
        i.border = stroke.0.first().0;
        i.indices[3] = self.gradient(cmd.rect, stroke.0);
        i.props[2] = stroke.1;
        i.props[3] = 1.25 / layer.scale();
        match s {
            Shape::Rect(c) => i.radii = *c,
            Shape::Ellipse => i.props[0] = 1.,
            Shape::Line(a, b, w) => {
                i.props[0] = 2.;
                i.details = [a.x, a.y, b.x, b.y];
                i.props[2] = *w;
            }
            Shape::Polygon(pts) => {
                if pts.len() < 3 {
                    return;
                }
                i.props[0] = 3.;
                i.details = [self.extra.len() as f32, pts.len() as f32, 0., 0.];
                self.extra.extend(pts.iter().map(|p| [p.x, p.y, 0., 0.]));
            }
            Shape::Arc {
                start,
                sweep,
                width,
            } => {
                i.props[0] = 4.;
                i.details = [*start, *sweep, *width, 0.];
            }
            Shape::Beam(c, b, angle) => {
                i.props[0] = 11.;
                i.radii = *c;
                i.details = [
                    *angle,
                    b.glow.max(0.),
                    b.strength.max(0.),
                    b.softness.clamp(0.001, 1.),
                ];
                i.uv[0] = b.fraction.clamp(0.001, 1.);
                i.props[3] += b.glow.max(0.) * 2.;
            }
            Shape::Shadow(c, b) => {
                i.props[0] = 7.;
                i.details[0] = *b;
                i.props[3] += b * 2.;
                i.radii = *c;
            }
        }
        self.emit(layer, i, tex);
    }
}

pub(super) struct Buffers {
    instances: w::Buffer,
    extra: w::Buffer,
    bind: w::BindGroup,
}
impl Buffers {
    pub fn bind(&self) -> &w::BindGroup {
        &self.bind
    }
    pub fn upload(
        gpu: &Gpu,
        layout: &w::BindGroupLayout,
        buf: &mut Option<Self>,
        data: &Data,
    ) -> anyhow::Result<()> {
        let a: &[u8] = bytemuck::cast_slice(&data.instances);
        let b: &[u8] = bytemuck::cast_slice(&data.extra);
        let max = gpu
            .device
            .limits()
            .max_storage_buffer_binding_size
            .min(gpu.limits().max_storage_buffer_binding_size);
        anyhow::ensure!(
            a.len() as u64 <= max && b.len() as u64 <= max && data.extra.len() < 1 << 24,
            "frame exceeds instance storage limits"
        );
        if buf
            .as_ref()
            .is_none_or(|p| p.instances.size() < a.len() as u64 || p.extra.size() < b.len() as u64)
        {
            let make = |len: usize| {
                gpu.device.create_buffer(&w::BufferDescriptor {
                    label: Some("scraps_ui instances"),
                    size: (len as u64).max(4096).next_power_of_two().min(max),
                    usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            let instances = make(a.len());
            let extra = make(b.len());
            let bind = gpu.bind(
                layout,
                &[instances.as_entire_binding(), extra.as_entire_binding()],
            );
            *buf = Some(Self {
                instances,
                extra,
                bind,
            });
        }
        let p = buf.as_ref().unwrap();
        if !a.is_empty() {
            gpu.queue.write_buffer(&p.instances, 0, a);
        }
        gpu.queue.write_buffer(&p.extra, 0, b);
        Ok(())
    }
}
