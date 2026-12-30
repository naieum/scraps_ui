//! Trusted native plugins via the versioned C ABI. Each instance and all GPU
//! objects live on the UI thread. Only wake and invalidate cross threads.
pub mod abi;
mod frame;
mod gpu;
mod input;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
pub mod shared;
#[cfg(windows)]
mod windows;
use crate::{
    gpu::{GpuSurface, SurfaceFrame},
    prelude::*,
};
use abi::*;
use anyhow::{Context, Result, bail, ensure};
use libloading::Library;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
    ptr,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};
const VERSION: u32 = BAMBOO_NATIVE_ABI_VERSION;
type ErrorBuf = [c_char; BAMBOO_NATIVE_ERROR_CAPACITY as usize];
fn size<T>() -> u32 {
    size_of::<T>() as u32
}
fn check(result: u32, error: &[c_char]) -> Result<()> {
    if result == BAMBOO_NATIVE_OK {
        return Ok(());
    }
    let detail = error
        .iter()
        .take_while(|&&c| c != 0)
        .map(|c| *c as u8)
        .collect::<Vec<_>>();
    bail!(
        "native plugin returned {result}: {}",
        String::from_utf8_lossy(&detail)
    )
}
unsafe fn string(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}
/// A shared producer can switch to pixels on an unsupported device. No plugin binary is loaded by a JSON manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Mode {
    Auto = 0,
    Pixels = 1,
    SharedTexture = 2,
    Primitives = 4,
    GpuCommands = 8,
}
#[derive(Clone, Debug)]
pub struct Config {
    pub mode: Mode,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub hz: f64,
    pub paused: bool,
    pub options: serde_json::Value,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            width: 320,
            height: 180,
            scale: 1.,
            hz: 0.,
            paused: false,
            options: serde_json::json!({}),
        }
    }
}
#[derive(Debug, Clone)]
pub struct Metadata {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub flags: u32,
    pub modes: u32,
    pub texture_kinds: u32,
    pub fence_kinds: u32,
}
pub type GpuImporter =
    Rc<dyn Fn(&crate::Gpu, &bamboo_native_shared_texture_desc) -> Result<wgpu::Texture>>;
pub type SharedImporter = Rc<dyn Fn(&bamboo_native_shared_texture_desc) -> Result<Image>>;
struct Notifications {
    wake: Signal<u64>,
    generation: AtomicU64,
}
impl Notifications {
    fn notify(&self, dirty: bool) {
        if dirty {
            self.generation.fetch_add(1, Ordering::Release);
        }
        self.wake.update(|n| *n = n.wrapping_add(1));
    }
}
unsafe extern "C" fn wake(p: *mut c_void) {
    if let Some(n) = unsafe { p.cast::<Notifications>().as_ref() } {
        n.notify(false);
    }
}
unsafe extern "C" fn invalidate(p: *mut c_void) {
    if let Some(n) = unsafe { p.cast::<Notifications>().as_ref() } {
        n.notify(true);
    }
}
unsafe extern "C" fn log(_p: *mut c_void, level: u32, message: *const c_char) {
    eprintln!("native[{level}] {}", unsafe { string(message) });
}

struct Instance {
    api: bamboo_native_plugin_api,
    raw: *mut c_void,
    info: Metadata,
    mode: Cell<Mode>,
    dimensions: Cell<(u32, u32, f32)>,
    paused: Cell<bool>,
    visible: Cell<bool>,
    hz: Cell<f64>,
    buttons: Cell<u32>,
    notice: Box<Notifications>,
    request: Cell<bamboo_native_frame_request>,
    cache: RefCell<Option<Canvas>>,
    import: RefCell<Option<SharedImporter>>,
    gpu_import: RefCell<Option<GpuImporter>>,
    failure: RefCell<Option<String>>,
    bridge: RefCell<Option<gpu::Bridge>>,
    premul: Cell<bool>,
    _options: CString,
    _host: Box<bamboo_native_host_api>,
    _lib: Option<Library>,
}
impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: create succeeded, all callback storage and the library still live.
        if let Some(destroy) = self.api.destroy {
            unsafe { destroy(self.raw) };
        }
    }
}
#[derive(Clone)]
pub struct NativeSurface(Rc<Instance>);
/// The same entry point for statically and dynamically linked plugins.
pub type PluginQuery = unsafe extern "C" fn(u32, *mut bamboo_native_plugin_metadata) -> u32;
impl Config {
    fn validate(&self) -> Result<()> {
        let limit = BAMBOO_NATIVE_MAX_SURFACE_DIMENSION;
        ensure!(
            self.scale.is_finite()
                && self.scale > 0.
                && (1..=limit).contains(&self.width)
                && (1..=limit).contains(&self.height)
                && self.hz >= 0.
                && self.hz.is_finite(),
            "invalid native surface configuration"
        );
        Ok(())
    }
}
impl NativeSurface {
    /// Load and instantiate one trusted native plugin.
    ///
    /// # Safety
    /// Loading a dynamic library runs arbitrary native code. The plugin must
    /// implement native_surface_c.h, supply valid buffers and function pointers,
    /// use GPU callbacks only within render_gpu, and join all workers in destroy.
    pub unsafe fn load(path: impl AsRef<Path>, config: Config) -> Result<Self> {
        config.validate()?;
        // SAFETY: loading the library and calling its query is authorized by the caller.
        let library = unsafe { Library::new(path.as_ref()) }?;
        let query = unsafe { *library.get::<PluginQuery>(BAMBOO_NATIVE_PLUGIN_QUERY_SYMBOL)? };
        // SAFETY: the instance owns the library until destroy has completed.
        unsafe { Self::instantiate(query, config, Some(library)) }
    }
    /// Instantiate a trusted plugin already linked into the host process.
    ///
    /// # Safety
    /// The plugin must meet the contract of [Self::load]. Its query function,
    /// strings and callbacks must remain valid for the lifetime of the surface.
    pub unsafe fn linked(query: PluginQuery, config: Config) -> Result<Self> {
        config.validate()?;
        // SAFETY: the caller guarantees the linked implementation's lifetime.
        unsafe { Self::instantiate(query, config, None) }
    }
    unsafe fn instantiate(
        query: PluginQuery,
        config: Config,
        library: Option<Library>,
    ) -> Result<Self> {
        let mut m = bamboo_native_plugin_metadata {
            struct_size: size::<bamboo_native_plugin_metadata>(),
            api_version: VERSION,
            ..Default::default()
        };
        check(unsafe { query(VERSION, &mut m) }, &[])?;
        ensure!(
            m.api_version == VERSION
                && m.struct_size >= size::<bamboo_native_plugin_metadata>()
                && !m.api.is_null(),
            "native plugin ABI mismatch"
        );
        // Read the size prefix before dereferencing a possibly older API table.
        ensure!(
            unsafe { m.api.cast::<u32>().read() } >= size::<bamboo_native_plugin_api>(),
            "short plugin API table"
        );
        let api = unsafe { m.api.read() };
        ensure!(
            api.api_version == VERSION
                && api.destroy.is_some()
                && api.paint.is_some()
                && api.release_frame.is_some(),
            "missing native plugin lifecycle callbacks"
        );
        let create = api.create.context("plugin has no constructor")?;
        let mode = if config.mode == Mode::Auto {
            [
                Mode::GpuCommands,
                Mode::Primitives,
                Mode::Pixels,
                Mode::SharedTexture,
            ]
            .into_iter()
            .find(|mode| {
                m.supported_modes & *mode as u32 != 0
                    && (*mode != Mode::GpuCommands || api.render_gpu.is_some())
            })
            .context("no automatic mode, select a shared texture importer")?
        } else {
            config.mode
        };
        ensure!(
            m.supported_modes & mode as u32 != 0
                && (mode != Mode::GpuCommands || api.render_gpu.is_some()),
            "unsupported plugin mode {mode:?}"
        );
        let info = unsafe {
            Metadata {
                id: string(m.id),
                name: string(m.name),
                version: string(m.version),
                description: string(m.description),
                modes: m.supported_modes,
                texture_kinds: m.supported_texture_kinds,
                fence_kinds: m.supported_fence_kinds,
                flags: m.flags,
            }
        };
        let mut notice = Box::new(Notifications {
            wake: Signal::new(0),
            generation: AtomicU64::new(1),
        });
        let host = Box::new(bamboo_native_host_api {
            struct_size: size::<bamboo_native_host_api>(),
            api_version: VERSION,
            host: ptr::from_mut(notice.as_mut()).cast(),
            wake: Some(wake),
            invalidate: Some(invalidate),
            log: Some(log),
            gpu: &gpu::API,
        });
        let options = CString::new(config.options.to_string())?;
        let params = bamboo_native_surface_config {
            struct_size: size::<bamboo_native_surface_config>(),
            api_version: VERSION,
            width: config.width,
            height: config.height,
            scale: config.scale,
            requested_mode: mode as u32,
            visible: 1,
            paused: config.paused as u32,
            paint_hz: config.hz,
            options_json: options.as_ptr(),
            ..Default::default()
        };
        let mut instance = ptr::null_mut();
        let mut error: ErrorBuf = [0; 512];
        check(
            unsafe {
                create(
                    &*host,
                    &params,
                    &mut instance,
                    error.as_mut_ptr(),
                    error.len(),
                )
            },
            &error,
        )?;
        ensure!(!instance.is_null(), "native plugin returned null");
        Ok(Self(Rc::new(Instance {
            api,
            raw: instance,
            info,
            mode: Cell::new(mode),
            dimensions: Cell::new((config.width, config.height, config.scale)),
            paused: Cell::new(config.paused),
            visible: Cell::new(true),
            hz: Cell::new(config.hz),
            buttons: Cell::default(),
            notice,
            request: Cell::default(),
            cache: RefCell::default(),
            import: RefCell::default(),
            gpu_import: RefCell::default(),
            failure: RefCell::default(),
            bridge: RefCell::default(),
            premul: Cell::new(m.flags & BAMBOO_NATIVE_PLUGIN_FLAG_PREMULTIPLIED != 0),
            _options: options,
            _host: host,
            _lib: library,
        })))
    }
    pub fn metadata(&self) -> &Metadata {
        &self.0.info
    }
    pub fn mode(&self) -> Mode {
        self.0.mode.get()
    }
    /// Switch future frame requests to pixels when the producer offers both modes.
    pub fn fallback_to_pixels(&self) -> bool {
        self.0.fallback_to_pixels()
    }
    pub fn last_error(&self) -> Option<String> {
        self.0.failure.borrow().clone()
    }
    pub fn set_importer(&self, importer: SharedImporter) {
        self.0.import.replace(Some(importer));
        self.invalidate();
    }
    /// Wrap the producer's backing storage on this same wgpu device. The
    /// importer must honor its producer fence before returning a sampleable texture.
    pub fn set_gpu_importer(&self, importer: GpuImporter) {
        self.0.import.take();
        self.0.gpu_import.replace(Some(importer));
        self.invalidate();
    }
    pub fn invalidate(&self) {
        self.0.notice.notify(true);
    }
    pub fn set_paused(&self, paused: bool) -> Result<()> {
        if paused != self.0.paused.get() {
            if let Some(f) = self.0.api.set_paused {
                check(unsafe { f(self.0.raw, i32::from(paused)) }, &[])?;
            }
            self.0.paused.set(paused);
            self.invalidate();
        }
        Ok(())
    }
    pub fn set_visible(&self, visible: bool) -> Result<()> {
        if visible != self.0.visible.get() {
            if let Some(f) = self.0.api.set_visible {
                check(unsafe { f(self.0.raw, i32::from(visible)) }, &[])?;
            }
            self.0.visible.set(visible);
            self.invalidate();
        }
        Ok(())
    }
    pub fn set_paint_hz(&self, hz: f64) {
        self.0.hz.set(hz.clamp(0., 1000.));
        self.invalidate();
    }
    pub fn element(&self) -> Element {
        let events = self.0.clone();
        let surface = self.0.clone();
        let (width, height, _) = surface.dimensions.get();
        div()
            .tag("native_surface")
            .size(width as f32, height as f32)
            .editable()
            .clip()
            .on_event(move |ctx, e| {
                if let Err(err) = events.event(ctx, e) {
                    events.failure.replace(Some(err.to_string()));
                }
            })
            .paint(move |c| {
                if let Err(err) = surface.draw(c) {
                    let err = err.to_string();
                    surface.failure.replace(Some(err.clone()));
                    c.canvas
                        .text(c.bounds, text_label(err, c.theme), c.theme.danger);
                }
            })
    }
}
fn text_label(err: String, t: Theme) -> Text {
    Text::styled(err, TextStyle::new(13., t.danger))
}
