//! The winit host. Redraws are scheduled by input, signal writes and animation deadlines.
use crate::*;
#[cfg(windows)]
mod gdi;
mod input;
#[cfg(feature = "services")]
pub mod services;
mod windows;
pub use crate::WindowPlacement;
use anyhow::{Context, Result, ensure};
pub use input::{EventResponse, WindowInput};
use std::rc::Rc;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use wgpu as w;
pub use windows::{WindowHandle, WindowInfo, WindowManager};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key as WKey, NamedKey},
    window::{CursorIcon, Icon, Window, WindowId, WindowLevel},
};

/// Linux display protocol. Auto lets winit select the active session.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LinuxDisplay {
    #[default]
    Auto,
    Wayland,
    X11,
}
impl std::str::FromStr for LinuxDisplay {
    type Err = anyhow::Error;
    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "wayland" => Ok(Self::Wayland),
            "x11" | "xorg" => Ok(Self::X11),
            _ => anyhow::bail!("expected auto, wayland or x11, got {value:?}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct WindowOptions {
    pub linux_display: LinuxDisplay,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub min_size: Option<[u32; 2]>,
    pub max_size: Option<[u32; 2]>,
    pub resizable: bool,
    pub maximized: bool,
    pub decorations: bool,
    pub transparent: bool,
    pub always_on_top: bool,
    pub icon: Option<Image>,
    /// Defaults to the executable name on Linux. Set an explicit ID to match
    /// the basename of your desktop entry when shipping an application.
    pub app_id: Option<String>,
    pub wm_class: Option<String>,
    pub position: Option<[i32; 2]>,
    /// Useful for smoke tests and controlled screen captures.
    pub exit_after_frames: Option<u64>,
    pub screenshot: Option<PathBuf>,
    pub vsync: bool,
    pub allow_devtools: bool,
}
impl WindowOptions {
    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            title: title.into(),
            width,
            height,
            ..Self::default()
        }
    }
    /// Set the Wayland app ID, X11 class and Windows application ID.
    pub fn app_id(mut self, id: impl Into<String>) -> Self {
        self.app_id = Some(id.into());
        self
    }
    pub fn linux_display(mut self, backend: LinuxDisplay) -> Self {
        self.linux_display = backend;
        self
    }
    pub fn overlay(mut self) -> Self {
        self.decorations = false;
        self.always_on_top = true;
        self.transparent = true;
        self
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.width > 0 && self.height > 0,
            "window size must be positive"
        );
        for id in [&self.app_id, &self.wm_class].into_iter().flatten() {
            ensure!(
                !id.trim().is_empty() && !id.chars().any(char::is_control),
                "invalid window identity"
            );
        }
        let a = self.min_size.unwrap_or([1, 1]);
        let b = self.max_size.unwrap_or([u32::MAX; 2]);
        ensure!(
            a[0] > 0 && a[1] > 0 && b[0] >= a[0] && b[1] >= a[1],
            "invalid window size limits"
        );
        Ok(())
    }
}
impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            linux_display: LinuxDisplay::Auto,
            title: "scrapsUI".into(),
            width: 960,
            height: 640,
            min_size: None,
            max_size: None,
            resizable: true,
            maximized: false,
            decorations: true,
            transparent: false,
            always_on_top: false,
            icon: None,
            app_id: if cfg!(target_os = "linux") {
                std::env::current_exe().ok().and_then(|path| {
                    let name = path.file_name()?.to_string_lossy();
                    Some(name.replace(
                        |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')),
                        "_",
                    ))
                })
            } else {
                None
            },
            wm_class: None,
            position: None,
            exit_after_frames: None,
            screenshot: None,
            vsync: true,
            allow_devtools: true,
        }
    }
}
#[cfg(target_os = "macos")]
fn set_dock_icon(icon: &Image) -> Result<()> {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    let main = MainThreadMarker::new().context("app icon must be set on the main thread")?;
    let data = objc2_foundation::NSData::with_bytes(&icon.png()?);
    let image = NSImage::initWithData(NSImage::alloc(), &data).context("invalid app icon")?;
    // SAFETY: A live NSImage is passed on the main thread and retained by AppKit.
    unsafe {
        NSApplication::sharedApplication(main).setApplicationIconImage(Some(&image));
    }
    Ok(())
}
#[cfg(target_os = "windows")]
fn set_process_id(id: &str) -> Result<()> {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(name: *const u16) -> i32;
    }
    let name = id.encode_utf16().chain([0]).collect::<Vec<_>>();
    // SAFETY: name is a non-null, NUL-terminated UTF-16 string for this call.
    let result = unsafe { SetCurrentProcessExplicitAppUserModelID(name.as_ptr()) };
    ensure!(result >= 0, "AppUserModelID failed ({result:#x})");
    Ok(())
}
pub struct App;
impl App {
    pub fn run(
        options: WindowOptions,
        theme: Theme,
        view: impl FnMut(&mut Ui) -> Element + 'static,
    ) -> Result<()> {
        Self::run_runtime(options, Runtime::new(theme, view))
    }
    /// Start with a preconfigured runtime. It can open more windows through
    /// [Ui::window_handle] or [EventCtx::open_window].
    pub fn run_runtime(options: WindowOptions, runtime: Runtime) -> Result<()> {
        Self::run_windows(move |app| {
            app.open_runtime(options, runtime)?;
            Ok(())
        })
    }

    /// Initialize one native event loop with one or more independent windows.
    /// Call this once on the main thread. It returns when the last window closes.
    ///
    /// ```no_run
    /// use scraps_ui::prelude::*;
    /// # fn main() -> scraps_ui::Result<()> {
    /// App::run_windows(|app| {
    ///     let name = Signal::new(String::from("Hello"));
    ///     let preview = name.clone();
    ///     app.open_window("Settings", move |_| {
    ///         col![input(name.clone(), "Message")].p(24.)
    ///     })?;
    ///     app.open_window("Preview", move |_| {
    ///         col![text("").bind_text(preview.clone()).text_size(36.)].center()
    ///     })?;
    ///     Ok(())
    /// })
    /// # }
    /// ```
    pub fn run_windows(init: impl FnOnce(WindowManager) -> Result<()>) -> Result<()> {
        let hub = Rc::new(windows::Hub::default());
        init(hub.manager())?;
        ensure!(
            hub.has_commands(),
            "open at least one window in App::run_windows"
        );
        let mut builder = EventLoop::<DesktopEvent>::with_user_event();
        #[cfg(target_os = "linux")]
        {
            use winit::platform::{
                wayland::EventLoopBuilderExtWayland, x11::EventLoopBuilderExtX11,
            };
            let display = match hub.display.get() {
                LinuxDisplay::Auto => std::env::var("SCRAPS_UI_WINDOW_BACKEND")
                    .unwrap_or_default()
                    .parse()?,
                forced => forced,
            };
            match display {
                LinuxDisplay::Wayland => {
                    builder.with_wayland();
                }
                LinuxDisplay::X11 => {
                    builder.with_x11();
                }
                LinuxDisplay::Auto => (),
            }
        }
        let event_loop = builder.build()?;
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::EventLoopExtWayland;
            hub.display.set(if event_loop.is_wayland() {
                LinuxDisplay::Wayland
            } else {
                LinuxDisplay::X11
            });
        }
        let proxy = event_loop.create_proxy();
        let pending = Arc::new(AtomicBool::new(false));
        let queued = pending.clone();
        hub.wake.get_or_init(|| {
            Arc::new(move || {
                if !queued.swap(true, Ordering::AcqRel) {
                    let _ = proxy.send_event(DesktopEvent::Wake);
                }
            })
        });
        let mut desktop = Desktop {
            proxy: event_loop.create_proxy(),
            hub,
            pending,
            active: false,
            by_window: Default::default(),
            hosts: Default::default(),
            gpu: None,
            clipboard: None,
            error: None,
        };
        event_loop.run_app(&mut desktop)?;
        desktop.error.map_or(Ok(()), Err)
    }
}

pub struct WindowRenderer {
    pub window: Arc<Window>,
    pub renderer: Renderer,
    pub surface: w::Surface<'static>,
    pub config: w::SurfaceConfiguration,
    target: gpu::Target,
    direct: bool,
    transparent: bool,
    errors: Vec<String>,
}
impl WindowRenderer {
    /// Whether frames are presented directly through the WebGPU surface.
    /// If false, this opaque Win32 window receives a readback of the same
    /// GPU target through GDI. Its public surface is then unconfigured.
    pub fn uses_surface(&self) -> bool {
        self.direct
    }

    /// Attach to an existing winit window and drive it from your own event loop.
    pub fn attach(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        transparent: bool,
        vsync: bool,
    ) -> Result<Self> {
        Self::attach_inner(window, event_loop, None, transparent, vsync)
    }
    /// Attach another surface to an existing UI device and its pipeline
    /// cache. Each surface gets separate attachments, glyphs and frame data.
    pub fn attach_with_gpu(
        window: Arc<Window>,
        gpu: &Gpu,
        transparent: bool,
        vsync: bool,
    ) -> Result<Self> {
        let surface = gpu.instance.create_surface(window.clone())?;
        ensure!(
            gpu.adapter.is_surface_supported(&surface),
            "surface is incompatible with this GPU"
        );
        Self::configure(window, surface, gpu.clone(), transparent, vsync)
    }
    fn attach_inner(
        window: Arc<Window>,
        event_loop: &ActiveEventLoop,
        shared: Option<&Gpu>,
        transparent: bool,
        vsync: bool,
    ) -> Result<Self> {
        let instance = shared.map(|g| g.instance.clone()).unwrap_or_else(|| {
            Gpu::instance(w::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(event_loop.owned_display_handle()),
            ))
        });
        let surface = instance.create_surface(window.clone())?;
        let gpu = match shared {
            Some(g) if g.adapter.is_surface_supported(&surface) => g.clone(),
            _ => pollster::block_on(Gpu::request(instance, Some(&surface)))?,
        };
        Self::configure(window, surface, gpu, transparent, vsync)
    }
    fn configure(
        window: Arc<Window>,
        surface: w::Surface<'static>,
        gpu: Gpu,
        transparent: bool,
        vsync: bool,
    ) -> Result<Self> {
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .context("window is incompatible with the GPU adapter")?;
        let caps = surface.get_capabilities(&gpu.adapter);
        if let Some(fmt) = caps.formats.iter().find(|f| {
            matches!(
                f,
                w::TextureFormat::Bgra8Unorm | w::TextureFormat::Rgba8Unorm
            )
        }) {
            config.format = *fmt;
        }
        if transparent
            && caps
                .alpha_modes
                .contains(&w::CompositeAlphaMode::PreMultiplied)
        {
            config.alpha_mode = w::CompositeAlphaMode::PreMultiplied;
        }
        config.present_mode = if vsync {
            w::PresentMode::AutoVsync
        } else {
            w::PresentMode::AutoNoVsync
        };
        let target = gpu.target(config.width, config.height)?;
        let direct = Self::configure_surface(&gpu, &surface, &config, transparent)?;
        let renderer = Renderer::with_options(
            gpu,
            gpu::RendererOptions {
                fallback: Some(crate::rgb(0x6d2949)),
                ..Default::default()
            },
        )?;
        Ok(Self {
            renderer,
            window,
            surface,
            config,
            target,
            direct,
            transparent,
            errors: vec![],
        })
    }
    fn configure_surface(
        gpu: &Gpu,
        surface: &w::Surface<'_>,
        config: &w::SurfaceConfiguration,
        transparent: bool,
    ) -> Result<bool> {
        // Surface::configure reports a rejected swap chain through the
        // device's error sink. Capture it before wgpu's default panic handler.
        let result = gpu.validated("window presentation", || {
            surface.configure(&gpu.device, config)
        });
        #[cfg(windows)]
        if !transparent
            && gpu.adapter.get_info().backend == w::Backend::Dx12
            && let Err(error) = &result
        {
            if enabled("SCRAPS_UI_BENCH") {
                eprintln!("[scraps_ui] using GDI for final presentation ({error})");
            }
            return Ok(false);
        }
        #[cfg(not(windows))]
        let _ = transparent;
        result?;
        Ok(true)
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        let target = self.renderer.gpu.target(width, height)?;
        let config = w::SurfaceConfiguration {
            width,
            height,
            ..self.config.clone()
        };
        if self.direct {
            self.direct = Self::configure_surface(
                &self.renderer.gpu,
                &self.surface,
                &config,
                self.transparent,
            )?;
        }
        self.target = target;
        self.config = config;
        Ok(())
    }
    pub fn draw(&mut self, runtime: &mut Runtime, time: f64) -> Result<bool> {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(false);
        }
        if self.target.size() != [size.width, size.height] {
            self.resize(size.width, size.height)?;
        }
        use w::CurrentSurfaceTexture as Status;
        let frame = if !self.direct {
            None
        } else {
            Some(match self.surface.get_current_texture() {
                Status::Success(f) | Status::Suboptimal(f) => f,
                Status::Lost | Status::Outdated => {
                    self.surface = self
                        .renderer
                        .gpu
                        .instance
                        .create_surface(self.window.clone())?;
                    self.resize(size.width, size.height)?;
                    self.window.request_redraw();
                    return Ok(false);
                }
                Status::Timeout => {
                    self.window.request_redraw();
                    return Ok(false);
                }
                Status::Occluded => return Ok(false),
                Status::Validation => anyhow::bail!("surface validation failed"),
            })
        };
        let scale = self.window.scale_factor() as f32;
        if runtime.ime.custom()
            && let Ok(pos) = self.window.inner_position()
        {
            runtime
                .ime
                .set_window(vec2(pos.x as f32, pos.y as f32), scale);
        }
        runtime.frame(
            vec2(size.width as f32, size.height as f32) / scale,
            scale,
            time,
        )?;
        let mut encoder = self.renderer.gpu.encoder();
        self.renderer.encode(
            &mut encoder,
            &runtime.canvas,
            &mut runtime.text,
            &self.target,
            scale,
            time,
            if self.transparent {
                Color::TRANSPARENT
            } else {
                runtime.ui.theme.bg
            },
        )?;
        if self.errors != self.renderer.diagnostics() {
            self.errors = self.renderer.diagnostics().to_owned();
            for message in &self.errors {
                runtime.inspect_log(message);
            }
        }
        if let Some(frame) = frame {
            let view = frame.texture.create_view(&Default::default());
            self.renderer
                .present(&mut encoder, &self.target, &view, self.config.format)?;
            self.window.pre_present_notify();
            self.renderer.gpu.queue.submit([encoder.finish()]);
            self.renderer.gpu.queue.present(frame);
        } else {
            #[cfg(windows)]
            {
                self.renderer.gpu.queue.submit([encoder.finish()]);
                gdi::present(&self.window, &self.renderer.gpu, &self.target)?;
            }
            #[cfg(not(windows))]
            unreachable!("readback presentation is only used on Windows");
        }
        Ok(true)
    }
    pub fn capture(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        self.target.save(&self.renderer.gpu, path)
    }
}

type AfterFrame = Box<dyn FnOnce(&WindowRenderer, &mut Runtime)>;
struct Host {
    #[cfg(windows)]
    frame_proxy: EventLoopProxy<DesktopEvent>,
    #[cfg(windows)]
    frame_pending: std::cell::Cell<bool>,
    #[cfg(feature = "services")]
    services: services::Services,
    // Unregister before the native window is released.
    access: accesskit_winit::Adapter,
    after_frame: Vec<AfterFrame>,
    handle: WindowHandle,
    view: WindowRenderer,
    inspector: Option<devtools::Inspector>,
    wake: state::Wake,
    runtime: Runtime,
    options: WindowOptions,
    start: Instant,
    events: WindowInput,
    frames: u64,
    closing: bool,
    occluded: bool,
    ime: bool,
}
fn enabled(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v != "0" && v != "false" && !v.is_empty())
}
impl Host {
    fn request_redraw(&self) {
        // Win32 does not deliver normal WM_PAINT invalidations to hidden
        // windows, including non-interactive Session 0. A GDI target still
        // needs frames for captures, accessibility and after_frame callbacks.
        #[cfg(windows)]
        if !self.view.uses_surface() && self.view.window.is_visible() == Some(false) {
            if !self.frame_pending.replace(true) {
                let _ = self
                    .frame_proxy
                    .send_event(DesktopEvent::Frame(self.handle.id()));
            }
            return;
        }
        self.view.window.request_redraw();
    }

    fn toggle_inspector(&mut self) {
        if !self.options.allow_devtools {
            return;
        }
        if self.inspector.take().is_some() || self.runtime.inspect {
            self.runtime.inspect_command(devtools::Command::Close);
            return;
        }
        match devtools::Inspector::executable()
            .and_then(|p| devtools::Inspector::launch(p, self.wake.clone()))
        {
            Ok(process) => {
                self.inspector = Some(process);
                self.runtime.inspect_log("Inspector attached");
            }
            Err(e) => {
                eprintln!("scrapsUI inspector: {e:#}. Using the local picker.");
                self.runtime.inspect_command(devtools::Command::Pick(true));
            }
        }
    }
    fn create(
        el: &ActiveEventLoop,
        opening: windows::Opening,
        shared: Option<&Gpu>,
        wake: state::Wake,
        proxy: EventLoopProxy<DesktopEvent>,
    ) -> Result<Self> {
        let windows::Opening {
            handle,
            options,
            make,
        } = opening;
        let start = Instant::now();
        let mut runtime = make();
        runtime.ui.desktop_window = Some(handle.clone());
        if std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("SCRAPS_UI_IME")) {
            runtime.ime.config = crate::ime::ImeConfig::from_env()?;
        }
        runtime.ime.configure()?;
        runtime.set_waker(wake.clone());
        let o = &options;
        let mut a = Window::default_attributes()
            .with_visible(false)
            .with_title(&o.title)
            .with_inner_size(LogicalSize::new(o.width, o.height))
            .with_resizable(o.resizable)
            .with_maximized(o.maximized)
            .with_decorations(o.decorations)
            .with_transparent(o.transparent);
        if o.always_on_top {
            a = a.with_window_level(WindowLevel::AlwaysOnTop);
        }
        if let Some([x, y]) = o.position {
            let screens = el.available_monitors().map(|monitor| {
                let scale = monitor.scale_factor();
                let origin = monitor.position().to_logical::<f32>(scale);
                let size = monitor.size().to_logical::<f32>(scale);
                Rect::new(origin.x, origin.y, size.width, size.height)
            });
            if windows::reachable([x, y], o.width, screens) {
                a = a.with_position(LogicalPosition::new(x, y));
            }
        }
        if let Some([w, h]) = o.min_size {
            a = a.with_min_inner_size(LogicalSize::new(w, h));
        }
        if let Some([w, h]) = o.max_size {
            a = a.with_max_inner_size(LogicalSize::new(w, h));
        }
        if let Some(img) = &o.icon {
            let mut bytes = img.pixels().to_vec();
            media::unpremultiply(&mut bytes);
            a = a.with_window_icon(Some(Icon::from_rgba(bytes, img.width(), img.height())?));
        }
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::ActiveEventLoopExtWayland;
            let wayland = el.is_wayland();
            if let Some(id) = &o.app_id {
                a = if wayland {
                    winit::platform::wayland::WindowAttributesExtWayland::with_name(a, id, id)
                } else {
                    winit::platform::x11::WindowAttributesExtX11::with_name(
                        a,
                        o.wm_class.as_ref().unwrap_or(id),
                        id,
                    )
                };
            }
            if enabled("SCRAPS_UI_BENCH") {
                eprintln!(
                    "[scraps_ui] display={}",
                    if wayland { "wayland" } else { "x11" }
                );
            }
        }
        #[cfg(target_os = "windows")]
        if let Some(id) = &o.app_id {
            a = winit::platform::windows::WindowAttributesExtWindows::with_class_name(a, id);
        }
        #[cfg(target_os = "windows")]
        if shared.is_none()
            && let Some(id) = &o.app_id
        {
            set_process_id(id)?;
        }
        let window = Arc::new(el.create_window(a)?);
        #[cfg(windows)]
        let frame_proxy = proxy.clone();
        let access = accesskit_winit::Adapter::with_event_loop_proxy(el, &window, proxy);
        window.set_visible(true);
        #[cfg(target_os = "macos")]
        if shared.is_none()
            && let Some(image) = &o.icon
        {
            set_dock_icon(image)?;
        }
        let view =
            WindowRenderer::attach_inner(window.clone(), el, shared, o.transparent, o.vsync)?;
        let mut host = Self {
            #[cfg(windows)]
            frame_proxy,
            #[cfg(windows)]
            frame_pending: std::cell::Cell::new(false),
            #[cfg(feature = "services")]
            services: Default::default(),
            access,
            handle,
            view,
            options,
            runtime,
            start,
            wake,
            events: WindowInput::default(),
            inspector: None,
            frames: 0,
            after_frame: Vec::new(),
            occluded: false,
            closing: false,
            ime: false,
        };
        if host.options.allow_devtools && enabled("SCRAPS_UI_DEVTOOLS") {
            host.toggle_inspector();
        }
        if host.options.allow_devtools && enabled("SCRAPS_UI_DEVTOOLS_LAYOUT_OVERLAY") {
            host.runtime.show_bounds = true;
        }
        host.publish_info();
        host.request_redraw();
        Ok(host)
    }
    fn publish_info(&self) {
        let window = &self.view.window;
        let scale = window.scale_factor();
        let size = window.inner_size().to_logical::<u32>(scale);
        let mut info = self.handle.snapshot();
        info.title.clone_from(&self.options.title);
        info.scale_factor = scale;
        info.size = [size.width, size.height];
        info.focused = window.has_focus();
        info.minimized = window.is_minimized().unwrap_or(false);
        info.fullscreen = window.fullscreen().is_some();
        if !info.minimized && !info.fullscreen {
            info.placement.maximized = window.is_maximized();
            if !info.placement.maximized && size.width > 0 && size.height > 0 {
                info.placement.width = size.width;
                info.placement.height = size.height;
                // The compositor owns placement on Wayland.
                info.placement.position = window.outer_position().ok().map(|pos| {
                    let p = pos.to_logical::<i32>(scale);
                    [p.x, p.y]
                });
            }
        }
        self.handle.publish(info);
    }
    fn input(&mut self, event: Input) {
        self.runtime
            .handle_at(event, self.start.elapsed().as_secs_f64());
    }
    fn requests(&mut self, storage: &mut Option<arboard::Clipboard>) {
        let window = self.view.window.clone();
        for request in self.runtime.requests() {
            match request {
                Request::Close => self.closing = true,
                Request::Minimize => window.set_minimized(true),
                Request::ToggleMaximize => window.set_maximized(!window.is_maximized()),
                Request::DragWindow => {
                    let _ = window.drag_window();
                }
                Request::SetTitle(s) => {
                    window.set_title(&s);
                    self.options.title = s;
                    self.publish_info();
                }
                Request::SetIcon(img) => {
                    #[cfg(target_os = "macos")]
                    if let Err(e) = set_dock_icon(&img) {
                        eprintln!("scrapsUI window icon: {e:#}");
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let mut bytes = img.pixels().to_vec();
                        media::unpremultiply(&mut bytes);
                        if let Ok(icon) = Icon::from_rgba(bytes, img.width(), img.height()) {
                            window.set_window_icon(Some(icon));
                        }
                    }
                    self.options.icon = Some(img);
                }
                Request::Copy(s) => {
                    if let Some(cb) = clipboard(storage) {
                        if let Err(e) = cb.set_text(s) {
                            self.runtime
                                .inspect_log(format!("Clipboard write failed: {e}"));
                        }
                    } else {
                        self.runtime
                            .inspect_log("Clipboard unavailable on this display");
                    }
                }
                Request::Paste => {
                    if let Some(s) = clipboard(storage).and_then(|cb| cb.get_text().ok()) {
                        self.input(Input::Paste(s));
                    }
                }
                Request::ImeRect(r) => window.set_ime_cursor_area(
                    LogicalPosition::new(r.x, r.y),
                    LogicalSize::new(r.w, r.h),
                ),
                Request::OpenLink(_) | Request::Custom(_) => (),
            }
        }
        let ime = self.runtime.ime.native_enabled();
        if self.ime != ime {
            window.set_ime_allowed(ime);
            self.ime = ime;
        }
        if ime && let Some(r) = self.runtime.ime_rect {
            window.set_ime_cursor_area(LogicalPosition::new(r.x, r.y), LogicalSize::new(r.w, r.h));
        }
        let cursor = self.runtime.cursor();
        window.set_cursor_visible(cursor != Cursor::Hidden);
        window.set_cursor(match cursor {
            Cursor::Default | Cursor::Hidden => CursorIcon::Default,
            Cursor::Pointer => CursorIcon::Pointer,
            Cursor::Text => CursorIcon::Text,
            Cursor::Grab => CursorIcon::Grab,
            Cursor::Grabbing => CursorIcon::Grabbing,
            Cursor::Move => CursorIcon::Move,
            Cursor::Crosshair => CursorIcon::Crosshair,
            Cursor::ResizeX => CursorIcon::EwResize,
            Cursor::ResizeY => CursorIcon::NsResize,
            Cursor::Wait => CursorIcon::Wait,
            Cursor::NotAllowed => CursorIcon::NotAllowed,
        });
    }
    fn event(
        &mut self,
        storage: &mut Option<arboard::Clipboard>,
        event: WindowEvent,
    ) -> Result<()> {
        let window = self.view.window.clone();
        self.access.process_event(&window, &event);
        let refresh_info = matches!(
            event,
            WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Moved(_)
                | WindowEvent::Focused(_)
                | WindowEvent::Occluded(_)
        );
        let scale = window.scale_factor();
        match event {
            WindowEvent::CloseRequested => self.runtime.ui.request(Request::Close),
            WindowEvent::Occluded(b) => {
                self.occluded = b;
                if !b {
                    self.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_) => {
                self.request_redraw()
            }
            WindowEvent::KeyboardInput {
                ref event,
                is_synthetic: false,
                ..
            } if self.options.allow_devtools && translate_key(&event.logical_key) == Key::F(12) => {
                if event.state == ElementState::Pressed && !event.repeat {
                    self.toggle_inspector();
                }
            }
            WindowEvent::RedrawRequested => {
                #[cfg(windows)]
                self.frame_pending.set(false);
                let view = &mut self.view;
                if view.draw(&mut self.runtime, self.start.elapsed().as_secs_f64())? {
                    self.access
                        .update_if_active(|| self.runtime.accessibility_tree(&self.options.title));
                    self.frames += 1;
                    for f in std::mem::take(&mut self.after_frame) {
                        f(view, &mut self.runtime);
                    }
                    if self.frames == 1 && self.options.allow_devtools {
                        let info = view.renderer.gpu.adapter.get_info();
                        self.runtime.inspect_log(format!(
                            "{} · {:?} · first frame {:.1} ms",
                            info.name,
                            info.backend,
                            self.start.elapsed().as_secs_f64() * 1000.
                        ));
                        if enabled("SCRAPS_UI_INSPECT") {
                            eprintln!(
                                "{}",
                                serde_json::to_string_pretty(&self.runtime.inspect_tree())?
                            );
                        }
                    }
                    if let Some(inspector) = &self.inspector {
                        let mut snapshot = self.runtime.snapshot(self.options.title.clone());
                        snapshot.renderer = Some(view.renderer.stats);
                        inspector.publish(snapshot);
                    }
                    if self.frames == 1 && enabled("SCRAPS_UI_BENCH") {
                        eprintln!(
                            "[scraps_ui] first_present_ms={:.2} gpu={:?} {:?} {:?}",
                            self.start.elapsed().as_secs_f64() * 1000.,
                            view.renderer.gpu.adapter.get_info().backend,
                            self.runtime.stats,
                            view.renderer.stats
                        );
                    }
                    if self
                        .options
                        .exit_after_frames
                        .is_some_and(|n| n <= self.frames)
                    {
                        if let Some(p) = &self.options.screenshot {
                            view.capture(p)?;
                        }
                        self.closing = true;
                    } else if self.options.exit_after_frames.is_some() {
                        self.request_redraw();
                    }
                }
            }
            _ => {
                self.events.handle(
                    &mut self.runtime,
                    &event,
                    scale,
                    self.start.elapsed().as_secs_f64(),
                );
            }
        }
        if refresh_info {
            self.publish_info();
        }
        self.requests(storage);
        Ok(())
    }
}
fn clipboard(storage: &mut Option<arboard::Clipboard>) -> Option<&mut arboard::Clipboard> {
    if storage.is_none() {
        *storage = arboard::Clipboard::new().ok();
    }
    storage.as_mut()
}

enum DesktopEvent {
    Wake,
    #[cfg(windows)]
    Frame(u64),
    Access(accesskit_winit::Event),
}
impl From<accesskit_winit::Event> for DesktopEvent {
    fn from(e: accesskit_winit::Event) -> Self {
        Self::Access(e)
    }
}

struct Desktop {
    proxy: EventLoopProxy<DesktopEvent>,
    hub: Rc<windows::Hub>,
    pending: Arc<AtomicBool>,
    // The operating system may reuse native IDs. Pending commands address
    // the per-run handle instead, including when a named window reopens.
    by_window: std::collections::HashMap<WindowId, u64>,
    hosts: std::collections::BTreeMap<u64, Host>,
    gpu: Option<Gpu>,
    clipboard: Option<arboard::Clipboard>,
    active: bool,
    error: Option<anyhow::Error>,
}
impl Desktop {
    fn fail(&mut self, error: anyhow::Error) {
        eprintln!("scrapsUI: {error:#}");
        self.error.get_or_insert(error);
    }
    fn remove(&mut self, id: u64) {
        if let Some(host) = self.hosts.remove(&id) {
            self.by_window.remove(&host.view.window.id());
            let handle = host.handle.clone();
            // Drop the runtime, surface and native owner before on_closed can
            // queue a replacement. Never retain a window through its handle.
            drop(host);
            self.hub.finish(&handle);
        }
    }
    fn open(&mut self, el: &ActiveEventLoop, opening: windows::Opening) {
        let handle = opening.handle.clone();
        let wake = self.hub.wake.get().expect("event loop initialized").clone();
        match Host::create(el, opening, self.gpu.as_ref(), wake, self.proxy.clone()) {
            Ok(mut host) => {
                let id = handle.id();
                self.gpu
                    .get_or_insert_with(|| host.view.renderer.gpu.clone());
                self.by_window.insert(host.view.window.id(), id);
                host.requests(&mut self.clipboard);
                let closing = host.closing;
                self.hosts.insert(id, host);
                if closing {
                    self.remove(id);
                }
            }
            Err(e) => {
                self.fail(e.context(format!("opening window {:?}", handle.snapshot().title)));
                self.hub.finish(&handle);
            }
        }
    }
    fn dispatch(&mut self, el: &ActiveEventLoop) {
        if !self.active {
            return;
        }
        // Handlers can enqueue more operations, including from on_closed.
        // Limit work per turn so input and presentation cannot be starved.
        for _ in 0..128 {
            let Some(command) = self.hub.pop() else {
                break;
            };
            match command {
                windows::Command::Open(opening) => self.open(el, *opening),
                windows::Command::Apply(id, op) => {
                    let Some(host) = self.hosts.get_mut(&id) else {
                        continue;
                    };
                    op(host);
                    host.requests(&mut self.clipboard);
                    host.publish_info();
                    if host.closing {
                        self.remove(id);
                    }
                }
            }
        }
        if self.hub.has_commands() {
            if let Some(wake) = self.hub.wake.get() {
                wake();
            }
        } else if self.hosts.is_empty() {
            el.exit();
        }
    }
}

impl ApplicationHandler<DesktopEvent> for Desktop {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.active = true;
        self.dispatch(el);
        for host in self.hosts.values() {
            host.request_redraw();
        }
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.active = false;
    }
    fn user_event(&mut self, el: &ActiveEventLoop, event: DesktopEvent) {
        #[cfg(windows)]
        if let DesktopEvent::Frame(id) = event {
            // Address the logical handle, since Windows can recycle HWNDs.
            if let Some(host) = self.hosts.get(&id)
                && host.frame_pending.replace(false)
                && self.active
                && !host.occluded
            {
                self.window_event(el, host.view.window.id(), WindowEvent::RedrawRequested);
            }
            return;
        }
        if let DesktopEvent::Access(event) = event {
            use accesskit_winit::WindowEvent as AccessEvent;
            let Some(&id) = self.by_window.get(&event.window_id) else {
                return;
            };
            let Some(host) = self.hosts.get_mut(&id) else {
                return;
            };
            match event.window_event {
                AccessEvent::InitialTreeRequested => {
                    host.access
                        .update_if_active(|| host.runtime.accessibility_tree(&host.options.title));
                    host.request_redraw();
                }
                AccessEvent::ActionRequested(action) => {
                    if host.runtime.accessibility_action(&action) {
                        host.requests(&mut self.clipboard);
                        host.request_redraw();
                    }
                }
                AccessEvent::AccessibilityDeactivated => (),
            }
            if host.closing {
                self.remove(id)
            }
            self.dispatch(el);
            return;
        }
        // All UI, inspector and IME notifications before this point coalesce.
        // Clear first so concurrent writes schedule a subsequent wake.
        self.pending.store(false, Ordering::Release);
        for host in self.hosts.values_mut() {
            host.runtime.poll_ime();
            #[cfg(feature = "services")]
            host.services.poll(&host.wake);
            if host
                .inspector
                .as_ref()
                .is_some_and(|i| !i.poll(&mut host.runtime))
            {
                host.inspector = None;
            }
        }
        self.dispatch(el);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, native: WindowId, event: WindowEvent) {
        let Some(&id) = self.by_window.get(&native) else {
            return;
        };
        let Some(host) = self.hosts.get_mut(&id) else {
            return;
        };
        if matches!(event, WindowEvent::Destroyed) {
            self.remove(id);
        } else if let Err(e) = host.event(&mut self.clipboard, event) {
            let title = host.options.title.clone();
            self.fail(e.context(format!("rendering window {title:?}")));
            self.remove(id);
        } else if host.closing {
            self.remove(id);
        }
        self.dispatch(el);
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.dispatch(el);
        let now = Instant::now();
        let mut deadline = None;
        if self.active {
            for host in self.hosts.values() {
                let window = &host.view.window;
                if host.occluded {
                    continue;
                }
                let size = window.inner_size();
                if size.width == 0 || size.height == 0 {
                    continue;
                }
                if host
                    .runtime
                    .needs_frame(now.duration_since(host.start).as_secs_f64())
                {
                    host.request_redraw();
                } else if let Some(at) = next_deadline(host.start, host.runtime.next_frame()) {
                    deadline = Some(deadline.map_or(at, |old: Instant| old.min(at)));
                }
            }
        }
        el.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

fn next_deadline(start: Instant, seconds: Option<f64>) -> Option<Instant> {
    start.checked_add(Duration::try_from_secs_f64(seconds?).ok()?)
}

pub fn translate_key(key: &WKey) -> Key {
    match key {
        WKey::Character(s) => Key::Char(s.to_lowercase()),
        WKey::Named(k) => match k {
            NamedKey::Space => Key::Space,
            NamedKey::Enter => Key::Enter,
            NamedKey::Escape => Key::Escape,
            NamedKey::Tab => Key::Tab,
            NamedKey::Backspace => Key::Backspace,
            NamedKey::Delete => Key::Delete,
            NamedKey::Insert => Key::Insert,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::PageUp => Key::PageUp,
            NamedKey::PageDown => Key::PageDown,
            NamedKey::ArrowLeft => Key::Left,
            NamedKey::ArrowRight => Key::Right,
            NamedKey::ArrowUp => Key::Up,
            NamedKey::ArrowDown => Key::Down,
            _ => {
                let s = format!("{k:?}");
                if let Some(n) = s.strip_prefix('F').and_then(|v| v.parse().ok()) {
                    Key::F(n)
                } else {
                    Key::Other(s)
                }
            }
        },
        _ => Key::Other(format!("{key:?}")),
    }
}
