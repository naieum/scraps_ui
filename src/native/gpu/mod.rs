//! The C callbacks record owned commands. A plugin never receives a Rust
//! encoder reference, and dropping a handle cannot invalidate a recorded draw.
use super::*;
use crate::gpu::Gpu;
use std::{
    collections::HashMap,
    ops::Range,
    panic::{AssertUnwindSafe, catch_unwind},
};
use wgpu as w;
mod passes;
mod resources;
use passes::*;
use resources::*;

pub(super) static API: bamboo_native_gpu_api = bamboo_native_gpu_api {
    struct_size: size_of::<bamboo_native_gpu_api>() as u32,
    api_version: VERSION,
    create_buffer: Some(create_buffer),
    destroy_buffer: Some(destroy),
    write_buffer: Some(write_buffer),
    create_texture: Some(create_texture),
    destroy_texture: Some(destroy),
    write_texture: Some(write_texture),
    create_texture_view: Some(create_view),
    destroy_texture_view: Some(destroy),
    create_sampler: Some(create_sampler),
    destroy_sampler: Some(destroy),
    compile_shader: Some(compile_shader),
    destroy_shader: Some(destroy),
    create_bind_group_layout: Some(create_layout),
    destroy_bind_group_layout: Some(destroy),
    create_bind_group: Some(create_group),
    destroy_bind_group: Some(destroy),
    create_pipeline: Some(create_pipeline),
    destroy_pipeline: Some(destroy),
    begin_render_pass: Some(begin),
    end_render_pass: Some(end),
    render_pass_set_pipeline: Some(set_pipeline),
    render_pass_set_bind_group: Some(set_group),
    render_pass_set_vertex_buffer: Some(vertex_buffer),
    render_pass_set_index_buffer: Some(index_buffer),
    render_pass_set_viewport: Some(viewport),
    render_pass_set_scissor: Some(scissor),
    render_pass_draw: Some(draw),
    render_pass_draw_indexed: Some(draw_indexed),
    last_error: Some(last_error),
};
type Host = *mut c_void;
type Label = *const c_char;
type PipelineDesc = bamboo_native_gpu_pipeline_desc;
type PassDesc = bamboo_native_gpu_render_pass_desc;
type LayoutEntry = bamboo_native_gpu_bind_group_layout_entry;
type GroupEntry = bamboo_native_gpu_bind_group_entry;

enum Resource {
    Buffer(w::Buffer),
    Texture(w::Texture),
    View(w::TextureView),
    Sampler(w::Sampler),
    Shader(w::ShaderModule),
    Layout(w::BindGroupLayout, usize),
    Group(w::BindGroup, usize),
    Pipeline(w::RenderPipeline, Option<w::TextureFormat>),
}
struct Pass {
    id: u64,
    desc: PassDesc,
    commands: Vec<Command>,
}
enum Command {
    Pipeline(w::RenderPipeline, Option<w::TextureFormat>),
    Group(u32, w::BindGroup, usize),
    Vertex(u32, w::Buffer, u64),
    Index(w::Buffer, u64),
    Viewport([f32; 6]),
    Scissor([u32; 4]),
    Draw(Range<u32>, Range<u32>),
    Indexed(Range<u32>, i32, Range<u32>),
}
pub(super) struct Bridge {
    device_generation: u64,
    gpu: Gpu,
    resources: HashMap<u64, Resource>,
    serial: u64,
    error: CString,
    dim: [u32; 2],
    encoder: u64,
    target: u64,
    passes: Vec<Pass>,
    open: Option<u64>,
    depth: Option<crate::gpu::Target>,
}
impl Bridge {
    pub(super) fn new(gpu: &Gpu) -> Self {
        static GENERATION: AtomicU64 = AtomicU64::new(1);
        Self {
            device_generation: GENERATION.fetch_add(1, Ordering::Relaxed),
            gpu: gpu.clone(),
            resources: Default::default(),
            serial: 0,
            error: CString::default(),
            dim: [0, 0],
            encoder: 0,
            target: 0,
            passes: vec![],
            open: None,
            depth: None,
        }
    }
    pub(super) fn same_device(&self, gpu: &Gpu) -> bool {
        gpu.device == self.gpu.device
    }
    pub(super) fn start(
        &mut self,
        frame: &SurfaceFrame<'_>,
        id: u64,
        generation: u64,
    ) -> bamboo_native_gpu_frame {
        self.dim = frame.target.size();
        self.encoder = self.next();
        self.target = self.next();
        self.passes.clear();
        self.open = None;
        self.error = CString::default();
        bamboo_native_gpu_frame {
            struct_size: size::<bamboo_native_gpu_frame>(),
            api_version: VERSION,
            frame_id: id,
            device_generation: self.device_generation,
            target_width: self.dim[0],
            target_height: self.dim[1],
            target_format: BAMBOO_NATIVE_GPU_FORMAT_RGBA8_UNORM,
            reserved: 0,
            time_seconds: frame.time,
            invalidation_generation: generation,
            encoder: self.encoder,
            target: self.target,
            host: ptr::from_mut(self).cast(),
        }
    }
    fn next(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }
    fn insert(&mut self, r: Resource) -> Result<u64> {
        ensure!(self.resources.len() < 65536, "too many live GPU handles");
        let id = self.next();
        self.resources.insert(id, r);
        Ok(id)
    }
    fn get(&self, id: u64) -> Result<&Resource> {
        self.resources
            .get(&id)
            .with_context(|| format!("invalid GPU handle {id}"))
    }
    fn buffer(&self, id: u64) -> Result<&w::Buffer> {
        if let Resource::Buffer(b) = self.get(id)? {
            Ok(b)
        } else {
            bail!("expected a buffer")
        }
    }
    fn texture(&self, id: u64) -> Result<&w::Texture> {
        if let Resource::Texture(t) = self.get(id)? {
            Ok(t)
        } else {
            bail!("expected a texture")
        }
    }
    fn push(&mut self, id: u64, cmd: Command) -> Result<()> {
        ensure!(self.open == Some(id), "invalid render pass");
        let pass = self.passes.last_mut().context("no render pass")?;
        ensure!(
            pass.id == id && pass.commands.len() < 1_000_000,
            "invalid or excessive draw commands"
        );
        pass.commands.push(cmd);
        Ok(())
    }
}
/// The only caller is a callback on the serial UI thread with the exact host
/// pointer from Bridge::start. No reference is kept after the callback returns.
fn call<T>(p: Host, default: T, f: impl FnOnce(&mut Bridge) -> Result<T>) -> T {
    if p.is_null() {
        return default;
    }
    // SAFETY: render_gpu owns the host exclusively until its synchronous return.
    let bridge = unsafe { &mut *p.cast::<Bridge>() };
    let result = catch_unwind(AssertUnwindSafe(|| f(bridge)));
    let message = match result {
        Ok(Ok(v)) => return v,
        Ok(Err(e)) => format!("{e:#}"),
        Err(_) => "panic inside native GPU callback".to_owned(),
    };
    bridge.error = CString::new(message.replace('\0', "?")).unwrap_or_default();
    default
}
unsafe extern "C" fn destroy(p: Host, id: u64) {
    call(p, (), |b| {
        b.resources.remove(&id);
        Ok(())
    });
}
unsafe extern "C" fn last_error(p: Host) -> Label {
    call(p, ptr::null(), |b| Ok(b.error.as_ptr()))
}
unsafe fn diagnostics(p: Host, out: *mut c_char, n: usize, ok: bool) {
    if out.is_null() || n == 0 {
        return;
    }
    // SAFETY: the ABI promises n writable bytes. Always end with a NUL.
    unsafe {
        *out = 0;
        if ok || p.is_null() {
            return;
        }
        let message = CStr::from_ptr(last_error(p));
        let len = message.to_bytes().len().min(n - 1);
        ptr::copy_nonoverlapping(message.as_ptr(), out, len);
        *out.add(len) = 0;
    }
}
fn format(code: u32) -> Result<w::TextureFormat> {
    use w::TextureFormat::*;
    Ok(match code {
        0 => Rgba8Unorm,
        1 => Bgra8Unorm,
        2 => Rgba16Float,
        3 => Depth24Plus,
        4 => Depth32Float,
        _ => bail!("unknown GPU format {code}"),
    })
}
unsafe fn array<'a, T>(p: *const T, n: u64, max: u64) -> Result<&'a [T]> {
    if n == 0 {
        return Ok(&[]);
    }
    ensure!(
        !p.is_null()
            && p.is_aligned()
            && n <= max
            && n <= (isize::MAX as u64) / (size_of::<T>() as u64),
        "invalid GPU data span"
    );
    // SAFETY: plugin owns at least n aligned, initialized T values until callback return.
    Ok(unsafe { std::slice::from_raw_parts(p, n as usize) })
}
