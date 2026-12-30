use super::*;
use crate::gpu::{self, Gpu, Pipeline, Target};
use bytemuck::{Pod, Zeroable};
use std::{collections::HashMap, ops::Range};
use wgpu as w;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Object {
    model: [[f32; 4]; 4],
    normals: [[f32; 4]; 4],
    color: [f32; 4],
    material: [f32; 4],
    params: [f32; 4],
}
struct GpuMesh {
    vertices: w::Buffer,
    indices: w::Buffer,
    count: u32,
    _geometry: Option<Arc<Mesh>>,
}
impl GpuMesh {
    fn upload(gpu: &Gpu, o: &SceneObject) -> Result<Self> {
        let generated;
        let m = if let Some(mesh) = &o.geometry {
            mesh.as_ref()
        } else {
            generated = Mesh::primitive(&o.mesh)?;
            &generated
        };
        m.validate()?;
        Ok(Self {
            vertices: gpu.try_buffer("mesh vertices", &m.vertices, w::BufferUsages::VERTEX)?,
            indices: gpu.try_buffer("mesh indices", &m.indices, w::BufferUsages::INDEX)?,
            count: m.indices.len() as u32,
            _geometry: o.geometry.clone(),
        })
    }
}
struct Resources {
    layout: w::BindGroupLayout,
    globals: w::Buffer,
    objects: w::Buffer,
    bind: w::BindGroup,
    depth: Target,
    meshes: HashMap<(String, usize), GpuMesh>,
    pipelines: HashMap<String, w::RenderPipeline>,
    device: w::Device,
}
impl Resources {
    fn new(gpu: &Gpu, size: [u32; 2], capacity: u64) -> Result<Self> {
        let layout = gpu.layout(&[gpu::UNIFORM, gpu::STORAGE]);
        let make = |size, usage| {
            gpu.device.create_buffer(&w::BufferDescriptor {
                label: Some("scene buffer"),
                size,
                usage: usage | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let needed = capacity.max(size_of::<Object>() as u64);
        gpu.check_buffer_size(512, w::BufferUsages::UNIFORM)?;
        gpu.check_buffer_size(needed, w::BufferUsages::STORAGE)?;
        let max = gpu
            .limits()
            .max_storage_buffer_binding_size
            .min(gpu.device.limits().max_storage_buffer_binding_size);
        let globals = make(512, w::BufferUsages::UNIFORM);
        let objects = make(
            needed.max(4096).next_power_of_two().min(max),
            w::BufferUsages::STORAGE,
        );
        let bind = gpu.bind(
            &layout,
            &[globals.as_entire_binding(), objects.as_entire_binding()],
        );
        let depth = gpu.target_format(size[0], size[1], w::TextureFormat::Depth32Float)?;
        Ok(Self {
            layout,
            globals,
            objects,
            bind,
            depth,
            meshes: HashMap::new(),
            pipelines: HashMap::new(),
            device: gpu.device.clone(),
        })
    }
    fn pipeline(&mut self, gpu: &Gpu, m: &Material) -> Result<w::RenderPipeline> {
        let custom = m.kind == "custom";
        let key = if custom { &m.fragment_wgsl } else { &m.kind };
        if let Some(p) = self.pipelines.get(key) {
            return Ok(p.clone());
        }
        let mut src = include_str!("../../shaders/scene3d.wgsl").to_owned();
        if custom {
            src.push('\n');
            src.push_str(&m.fragment_wgsl);
        }
        let fragment = match m.kind.as_str() {
            "unlit" => "fs_unlit_entry",
            "custom" => "fs_main",
            _ => "fs_lit_entry",
        };
        let pipeline = gpu.pipeline(&Pipeline {
            depth: true,
            fragment,
            layouts: &[&self.layout],
            buffers: &[Some(w::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: w::VertexStepMode::Vertex,
                attributes: &w::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2],
            })],
            ..Pipeline::new("scraps_ui scene 3D", &src)
        })?;
        self.pipelines.insert(key.clone(), pipeline.clone());
        Ok(pipeline)
    }
}
#[derive(Default)]
pub struct SceneRenderer {
    resources: Option<Resources>,
    pub instances: usize,
    pub draws: usize,
}
impl SceneRenderer {
    pub fn draw(&mut self, frame: &mut SurfaceFrame<'_>, scene: &Scene3D, time: f32) -> Result<()> {
        scene.validate()?;
        let gpu = frame.gpu;
        let [w, h] = frame.target.size();
        let mut globals = [[0f32; 4]; 32];
        globals[..4].copy_from_slice(
            &scene
                .camera
                .view_projection(w as f32 / h as f32)?
                .to_cols_array_2d(),
        );
        globals[4] = scene.camera.position.extend(1.).to_array();
        globals[5] = [w as f32, h as f32, time, frame.scale];
        globals[6] = scene.ambient.color.0;
        globals[6][3] = scene.ambient.intensity;
        globals[7][0] = scene.lights.len() as f32;
        for (i, l) in scene.lights.iter().enumerate() {
            let j = 8 + 3 * i;
            globals[j] = if l.kind == "point" {
                l.position.extend(1.)
            } else {
                l.direction.normalize().extend(0.)
            }
            .to_array();
            globals[j + 1] = l.color.0;
            globals[j + 1][3] = l.intensity;
            globals[j + 2][0] = l.range;
        }
        let count = scene
            .objects
            .iter()
            .map(|o| o.instances.len().max(1))
            .sum::<usize>();
        let bytes = (count * std::mem::size_of::<Object>()) as u64;
        if self
            .resources
            .as_ref()
            .is_none_or(|r| r.objects.size() < bytes || r.device != gpu.device)
        {
            self.resources = Some(Resources::new(gpu, [w, h], bytes)?);
        }
        let res = self.resources.as_mut().unwrap();
        if res.depth.size() != [w, h] {
            res.depth = gpu.target_format(w, h, w::TextureFormat::Depth32Float)?;
        }
        let mut objects = Vec::with_capacity(count);
        let mut draws: Vec<(_, w::RenderPipeline, Range<u32>)> = vec![];
        for obj in &scene.objects {
            let key = (
                obj.mesh.clone(),
                obj.geometry.as_ref().map_or(0, |m| Arc::as_ptr(m) as usize),
            );
            if !res.meshes.contains_key(&key) {
                res.meshes.insert(key.clone(), GpuMesh::upload(gpu, obj)?);
            }
            let material = &obj.material;
            let pipeline = res.pipeline(gpu, material)?;
            let start = objects.len() as u32;
            let base = obj.model_matrix(time);
            for i in 0..obj.instances.len().max(1) {
                let m = obj.instances.get(i).map_or(base, |t| base * t.matrix());
                ensure!(
                    m.determinant().abs() > 1e-12 && m.is_finite(),
                    "invalid instance transform"
                );
                objects.push(Object {
                    model: m.to_cols_array_2d(),
                    normals: m.inverse().transpose().to_cols_array_2d(),
                    color: material.color.0,
                    material: [
                        material.metallic,
                        material.roughness,
                        material.emissive,
                        (material.kind == "unlit") as u8 as f32,
                    ],
                    params: obj.params,
                });
            }
            if let Some((k, p, range)) = draws.last_mut()
                && k == &key
                && p == &pipeline
            {
                range.end = objects.len() as u32;
            } else {
                draws.push((key, pipeline, start..objects.len() as u32));
            }
        }
        self.instances = objects.len();
        self.draws = draws.len();
        gpu.queue
            .write_buffer(&res.globals, 0, bytemuck::cast_slice(&globals));
        if !objects.is_empty() {
            gpu.queue
                .write_buffer(&res.objects, 0, bytemuck::cast_slice(&objects));
        }
        let mut pass = frame.encoder.begin_render_pass(&w::RenderPassDescriptor {
            label: Some("Scene3D"),
            color_attachments: &[Some(gpu::attachment(
                &frame.target.view,
                Some(scene.background),
            ))],
            depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                view: &res.depth.view,
                depth_ops: Some(w::Operations {
                    load: w::LoadOp::Clear(1.),
                    store: w::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        for (key, pipeline, range) in draws {
            let mesh = &res.meshes[&key];
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &res.bind, &[]);
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), w::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.count, 0, range);
        }
        Ok(())
    }
}
