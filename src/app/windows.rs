//! Public window handles and the UI-thread command queue.
use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    fmt,
    rc::{Rc, Weak},
};

/// Keep enough of the title bar accessible to move the window. With
/// no monitor geometry available the window system decides placement.
pub(super) fn reachable(
    [x, y]: [i32; 2],
    width: u32,
    monitors: impl Iterator<Item = Rect>,
) -> bool {
    let bar = Rect::new(x as f32, y as f32, width as f32, 28.);
    monitors.filter(|m| !m.is_empty()).any(|m| {
        let visible = m.intersect(bar);
        visible.w >= bar.w.min(64.) && visible.h >= 14.
    })
}

impl WindowOptions {
    /// Restore an application's saved normal size and optional placement.
    pub fn with_placement(mut self, placement: &WindowPlacement) -> Self {
        self.width = placement.width;
        self.height = placement.height;
        self.position = placement.position;
        self.maximized = placement.maximized;
        self
    }
}
impl From<&str> for WindowOptions {
    fn from(title: &str) -> Self {
        Self::from(title.to_owned())
    }
}
impl From<String> for WindowOptions {
    fn from(title: String) -> Self {
        Self {
            title,
            ..Self::default()
        }
    }
}

/// Last known state. Reading [WindowHandle::info] in a view subscribes that
/// view to changes. The OS may decline a focus, placement or sizing request.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    pub title: String,
    /// Current logical content area, including when maximized.
    pub size: [u32; 2],
    pub scale_factor: f64,
    pub focused: bool,
    pub minimized: bool,
    pub fullscreen: bool,
    /// Restorable windowed bounds, independent of the fullscreen size.
    pub placement: WindowPlacement,
}

struct Entry {
    id: u64,
    key: Option<String>,
    manager: WindowManager,
    open: Signal<bool>,
    info: Signal<WindowInfo>,
    app_id: Option<String>,
    wm_class: Option<String>,
    icon: Option<Image>,
    linux_display: LinuxDisplay,
    vsync: bool,
    allow_devtools: bool,
}

/// A cloneable, UI-thread reference to a single window. Dropping this
/// reference leaves the window open. After closing, commands are harmless
/// and the last known [WindowInfo] is still available.
#[derive(Clone)]
pub struct WindowHandle(Rc<Entry>);
impl PartialEq for WindowHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for WindowHandle {}
impl fmt::Debug for WindowHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WindowHandle")
            .field("id", &self.id())
            .field("key", &self.key())
            .field("open", &self.0.open.peek())
            .finish()
    }
}
impl WindowHandle {
    /// A unique number for this application run, never reused on reopen.
    pub fn id(&self) -> u64 {
        self.0.id
    }
    /// Optional singleton key from [WindowManager::open_or_focus].
    pub fn key(&self) -> Option<&str> {
        self.0.key.as_deref()
    }
    /// Start a new top-level window with the same application identity,
    /// initial icon, display backend, vsync and developer tool policy.
    /// Placement, size restrictions and capture options are independent.
    pub fn new_window_options(
        &self,
        title: impl Into<String>,
        width: u32,
        height: u32,
    ) -> WindowOptions {
        WindowOptions {
            app_id: self.0.app_id.clone(),
            wm_class: self.0.wm_class.clone(),
            icon: self.0.icon.clone(),
            linux_display: self.0.linux_display,
            vsync: self.0.vsync,
            allow_devtools: self.0.allow_devtools,
            ..WindowOptions::new(title, width, height)
        }
    }
    pub fn manager(&self) -> WindowManager {
        self.0.manager.clone()
    }
    /// True from acceptance of the open request through native window teardown.
    /// A reactive read, suitable for toggling a docked view.
    pub fn is_open(&self) -> bool {
        self.0.open.get() && self.0.manager.0.strong_count() != 0
    }
    pub fn info(&self) -> WindowInfo {
        self.0.info.get()
    }
    pub(super) fn snapshot(&self) -> WindowInfo {
        self.0.info.peek()
    }
    pub(super) fn publish(&self, info: WindowInfo) {
        self.0.info.set(info);
    }

    pub(super) fn apply(&self, op: impl FnOnce(&mut Host) + 'static) {
        if self.0.open.peek()
            && let Some(hub) = self.0.manager.0.upgrade()
        {
            hub.push(Command::Apply(self.id(), Box::new(op)));
        }
    }
    /// Ask the target to close. Its [Runtime::on_request] handler can veto
    /// [Request::Close], including a close from the OS title bar.
    pub fn close(&self) {
        self.update(|rt| rt.ui.request(Request::Close));
    }
    /// Run once after the window has been removed from the live list. The
    /// callback can open a replacement, even for the last window in the app.
    pub fn on_closed(&self, f: impl FnOnce(WindowInfo) + 'static) {
        if self.0.open.peek()
            && let Some(hub) = self.0.manager.0.upgrade()
        {
            hub.on_closed
                .borrow_mut()
                .entry(self.id())
                .or_default()
                .push(Box::new(f));
        } else {
            f(self.snapshot());
        }
    }
    /// Queue work on this window's runtime after the current callback returns.
    pub fn update(&self, f: impl FnOnce(&mut Runtime) + 'static) {
        self.apply(move |host| f(&mut host.runtime));
    }
    /// Access the native window on the event-loop thread for a platform-specific
    /// operation. The callback is skipped if this window closes before dispatch.
    pub fn with_window(&self, f: impl FnOnce(&Window) + 'static) {
        self.apply(move |host| f(&host.view.window));
    }
    pub fn set_title(&self, title: impl Into<String>) {
        let title = title.into();
        self.update(move |rt| rt.ui.request(Request::SetTitle(title)));
    }
    pub fn set_theme(&self, theme: Theme) {
        self.update(move |rt| rt.set_theme(theme));
    }
    pub fn set_size(&self, width: u32, height: u32) -> Result<()> {
        ensure!(width > 0 && height > 0, "window size must be positive");
        self.with_window(move |w| {
            let _ = w.request_inner_size(LogicalSize::new(width, height));
        });
        Ok(())
    }
    /// Position is compositor-controlled on Wayland.
    pub fn set_position(&self, x: i32, y: i32) {
        self.with_window(move |w| w.set_outer_position(LogicalPosition::new(x, y)));
    }
    /// Ask the window system to bring this window forward.
    pub fn focus(&self) {
        self.with_window(|w| {
            w.set_minimized(false);
            #[cfg(target_os = "linux")]
            {
                use winit::platform::wayland::WindowExtWayland;
                if w.xdg_toplevel().is_some() {
                    // Wayland has no force-focus operation. Let the compositor
                    // mediate activation through winit's xdg-activation path.
                    if !w.has_focus() {
                        w.request_user_attention(Some(
                            winit::window::UserAttentionType::Informational,
                        ));
                    }
                    return;
                }
            }
            w.focus_window();
        });
    }
    pub fn minimize(&self) {
        self.with_window(|w| w.set_minimized(true));
    }
    pub fn maximize(&self) {
        self.with_window(|w| w.set_maximized(true));
    }
    pub fn restore(&self) {
        self.with_window(|w| {
            w.set_minimized(false);
            w.set_fullscreen(None);
            w.set_maximized(false);
        });
    }
    pub fn set_fullscreen(&self, enabled: bool) {
        self.with_window(move |w| {
            w.set_fullscreen(enabled.then_some(winit::window::Fullscreen::Borderless(None)))
        });
    }
    pub fn set_always_on_top(&self, enabled: bool) {
        self.with_window(move |w| {
            w.set_window_level(if enabled {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
        });
    }
    /// Request a frame and run once after a successful presentation. Useful
    /// for a screenshot or an operation that needs the newly laid out view.
    /// The callback is discarded if the window closes before presentation.
    pub fn after_frame(&self, f: impl FnOnce(&WindowRenderer, &mut Runtime) + 'static) {
        self.apply(move |host| {
            host.after_frame.push(Box::new(f));
            host.request_redraw();
        });
    }
    pub fn request_redraw(&self) {
        self.apply(|host| host.request_redraw());
    }
}

/// A UI-thread controller obtained from [App::run_windows] or
/// [WindowHandle::manager]. Clone it into event handlers. Window creation
/// and operations are queued in order and never re-enter a running view.
#[derive(Clone)]
pub struct WindowManager(Weak<Hub>);

impl WindowManager {
    /// All open and pending windows in creation order. Reactive in views.
    pub fn windows(&self) -> Vec<WindowHandle> {
        self.0
            .upgrade()
            .map(|hub| hub.live.get())
            .unwrap_or_default()
    }
    /// Look up a named window. Reactive in views.
    pub fn get(&self, key: &str) -> Option<WindowHandle> {
        self.0
            .upgrade()?
            .live
            .with(|list| list.iter().find(|w| w.key() == Some(key)).cloned())
    }
    /// Open an independent window with the default theme. Pass a title or
    /// [WindowOptions]. The returned handle is usable before first presentation.
    pub fn open_window(
        &self,
        options: impl Into<WindowOptions>,
        view: impl FnMut(&mut Ui) -> Element + 'static,
    ) -> Result<WindowHandle> {
        self.enqueue(None, options.into(), move || {
            Runtime::new(Theme::default(), view)
        })
    }
    /// Open at most one window with this key. A second request, including
    /// one in the same event, focuses the original without replacing its view.
    pub fn open_or_focus(
        &self,
        key: impl Into<String>,
        options: impl Into<WindowOptions>,
        view: impl FnMut(&mut Ui) -> Element + 'static,
    ) -> Result<WindowHandle> {
        let key = key.into();
        ensure!(!key.trim().is_empty(), "window key must not be empty");
        if let Some(existing) = untracked(|| self.get(&key)) {
            existing.focus();
            return Ok(existing);
        }
        self.enqueue(Some(key), options.into(), move || {
            Runtime::new(Theme::default(), view)
        })
    }
    /// Attach a preconfigured runtime with its own theme, shortcuts, registry
    /// or close-request handler.
    pub fn open_runtime(
        &self,
        options: impl Into<WindowOptions>,
        runtime: Runtime,
    ) -> Result<WindowHandle> {
        self.enqueue(None, options.into(), move || runtime)
    }
    fn enqueue(
        &self,
        key: Option<String>,
        options: WindowOptions,
        make: impl FnOnce() -> Runtime + 'static,
    ) -> Result<WindowHandle> {
        options.validate()?;
        let hub = self.0.upgrade().context("window manager has stopped")?;
        #[cfg(target_os = "linux")]
        hub.select_display(options.linux_display)?;
        let id = hub
            .next
            .get()
            .checked_add(1)
            .context("exhausted window ids")?;
        hub.next.set(id);
        let info = WindowInfo {
            title: options.title.clone(),
            size: [options.width, options.height],
            scale_factor: 1.,
            focused: false,
            minimized: false,
            fullscreen: false,
            placement: WindowPlacement {
                width: options.width,
                height: options.height,
                position: options.position,
                maximized: options.maximized,
            },
        };
        let handle = WindowHandle(Rc::new(Entry {
            id,
            key,
            manager: self.clone(),
            open: Signal::new(true),
            info: Signal::new(info),
            app_id: options.app_id.clone(),
            wm_class: options.wm_class.clone(),
            icon: options.icon.clone(),
            linux_display: options.linux_display,
            vsync: options.vsync,
            allow_devtools: options.allow_devtools,
        }));
        hub.live.update(|v| v.push(handle.clone()));
        hub.push(Command::Open(Box::new(Opening {
            handle: handle.clone(),
            options,
            make: Box::new(make),
        })));
        Ok(handle)
    }
    /// Request a close from each current window, respecting each veto.
    pub fn close_all(&self) {
        for window in untracked(|| self.windows()) {
            window.close();
        }
    }
}

pub(super) struct Opening {
    pub handle: WindowHandle,
    pub options: WindowOptions,
    pub make: Box<dyn FnOnce() -> Runtime>,
}

pub(super) enum Command {
    Open(Box<Opening>),
    Apply(u64, Box<dyn FnOnce(&mut Host)>),
}

type ClosedHandlers = BTreeMap<u64, Vec<Box<dyn FnOnce(WindowInfo)>>>;
/// No strong link from handles back to this object. Queued views and close
/// callbacks may retain handles without keeping an event loop alive.
#[derive(Default)]
pub(super) struct Hub {
    next: Cell<u64>,
    live: Signal<Vec<WindowHandle>>,
    commands: RefCell<VecDeque<Command>>,
    on_closed: RefCell<ClosedHandlers>,
    pub wake: std::cell::OnceCell<state::Wake>,
    #[cfg(target_os = "linux")]
    pub display: Cell<LinuxDisplay>,
}
impl Hub {
    pub fn manager(self: &Rc<Self>) -> WindowManager {
        WindowManager(Rc::downgrade(self))
    }
    #[cfg(target_os = "linux")]
    fn select_display(&self, display: LinuxDisplay) -> Result<()> {
        if display != LinuxDisplay::Auto {
            let current = self.display.get();
            ensure!(
                current == LinuxDisplay::Auto || current == display,
                "all windows must use the same Linux display protocol"
            );
            self.display.set(display);
        }
        Ok(())
    }
    fn push(&self, command: Command) {
        self.commands.borrow_mut().push_back(command);
        if let Some(wake) = self.wake.get() {
            wake();
        }
    }
    pub fn pop(&self) -> Option<Command> {
        self.commands.borrow_mut().pop_front()
    }
    pub fn has_commands(&self) -> bool {
        !self.commands.borrow().is_empty()
    }
    pub fn finish(&self, handle: &WindowHandle) {
        if !handle.0.open.replace(false) {
            return;
        }
        self.live.update(|v| v.retain(|w| w != handle));
        let handlers = self.on_closed.borrow_mut().remove(&handle.id());
        if let Some(handlers) = handlers {
            for f in handlers {
                f(handle.snapshot());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_position_requires_a_reachable_title_bar() {
        let monitors = [
            Rect::new(-1440., 0., 1440., 960.),
            Rect::new(0., 0., 1920., 1080.),
        ];
        assert!(reachable([-1420, 10], 720, monitors.into_iter()));
        assert!(reachable([-300, 30], 720, monitors.into_iter().skip(1)));
        assert!(!reachable([-1420, 10], 720, monitors.into_iter().skip(1)));
        assert!(!reachable([0, -64], 1024, monitors.into_iter()));
        assert!(!reachable([1919, 100], 1024, monitors.into_iter()));
        assert!(!reachable([0, 0], 720, std::iter::empty()));
    }
    fn label_view(_: &mut Ui) -> Element {
        text("test")
    }

    #[test]
    fn tool_windows_share_the_app_identity_without_sharing_capture_or_geometry() -> Result<()> {
        let hub = Rc::new(Hub::default());
        let mut opts = WindowOptions::new("Main", 900, 600).app_id("org.example.Notes");
        opts.wm_class = Some("Notes".to_owned());
        opts.maximized = true;
        opts.position = Some([13, 17]);
        opts.allow_devtools = false;
        opts.vsync = false;
        opts.screenshot = Some("main.png".into());
        opts.exit_after_frames = Some(3);
        let main = hub.manager().open_window(opts, label_view)?;
        let other = main.new_window_options("Preview", 400, 280);
        assert_eq!(other.app_id.as_deref(), Some("org.example.Notes"));
        assert_eq!(other.wm_class.as_deref(), Some("Notes"));
        assert!(!other.allow_devtools && !other.vsync);
        assert_eq!((other.width, other.height), (400, 280));
        assert!(other.exit_after_frames.is_none() && other.screenshot.is_none());
        assert!(other.position.is_none() && !other.maximized);
        Ok(())
    }

    #[test]
    fn singleton_and_anonymous_windows_have_distinct_lifetimes() -> Result<()> {
        let hub = Rc::new(Hub::default());
        let app = hub.manager();
        let settings = app.open_or_focus("settings", "Settings", label_view)?;
        let same = app.open_or_focus("settings", "Unwanted", label_view)?;
        assert_eq!(settings, same);
        assert_eq!(settings.info().title, "Settings");
        assert_eq!(app.get("settings"), Some(settings.clone()));
        let one = app.open_window("Untitled", label_view)?;
        let two = app.open_window("Untitled", label_view)?;
        assert_ne!(one, two);
        assert_eq!(app.windows(), [settings.clone(), one.clone(), two.clone()]);
        assert!(matches!(hub.pop(), Some(Command::Open(_))));
        assert!(matches!(hub.pop(), Some(Command::Apply(id,_)) if id == settings.id()));
        assert!(matches!(hub.pop(), Some(Command::Open(_))));
        assert!(matches!(hub.pop(), Some(Command::Open(_))));
        assert!(!hub.has_commands());
        hub.finish(&settings);
        assert!(!settings.is_open());
        assert!(app.get("settings").is_none());
        let new = app.open_or_focus("settings", "Settings", label_view)?;
        assert_ne!(settings.id(), new.id());
        assert!(new.is_open());
        hub.pop();
        settings.close();
        settings.request_redraw();
        settings.set_title("Stale");
        assert!(!hub.has_commands());
        assert_eq!(app.windows(), [one, two, new]);
        Ok(())
    }

    #[test]
    fn closing_the_last_window_can_create_a_replacement_once() -> Result<()> {
        let hub = Rc::new(Hub::default());
        let app = hub.manager();
        let first = app.open_or_focus("doc", "Old", label_view)?;
        let saved = Rc::new(RefCell::new(Vec::new()));
        let sink = saved.clone();
        let reopen = app.clone();
        first.on_closed(move |info| {
            assert!(reopen.windows().is_empty());
            sink.borrow_mut().push(info.title);
            reopen.open_or_focus("doc", "Reopened", label_view).unwrap();
        });
        hub.finish(&first);
        hub.finish(&first);
        assert_eq!(*saved.borrow(), ["Old"]);
        assert_eq!(app.windows().len(), 1);
        assert_eq!(app.get("doc").unwrap().info().title, "Reopened");
        drop(hub);
        assert!(app.open_window("Late", label_view).is_err());
        Ok(())
    }

    #[test]
    fn handles_and_callbacks_do_not_keep_the_loop_alive() -> Result<()> {
        let hub = Rc::new(Hub::default());
        let app = hub.manager();
        let loop_ref = app.clone();
        let handle = app.open_window("One", move |_| text(loop_ref.windows().len().to_string()))?;
        let retained = handle.clone();
        handle.on_closed(move |_| {
            retained.close();
        });
        drop(hub);
        assert!(!handle.is_open());
        assert!(app.windows().is_empty());
        assert!(app.0.upgrade().is_none());
        Ok(())
    }

    #[test]
    fn membership_and_geometry_reads_are_reactive_but_independent() -> Result<()> {
        use crate::state::Deps;
        let hub = Rc::new(Hub::default());
        let app = hub.manager();
        let a = app.open_window("First", label_view)?;
        let (_, membership) = Deps::track(&None, || app.windows());
        let (_, info) = Deps::track(&None, || a.info());
        let (_, alive) = Deps::track(&None, || a.is_open());
        let mut state = a.snapshot();
        state.focused = true;
        a.publish(state);
        assert!(info.dirty() && !membership.dirty() && !alive.dirty());
        let b = app.open_window("Second", label_view)?;
        assert!(membership.dirty());
        hub.finish(&b);
        assert!(!alive.dirty());
        hub.finish(&a);
        assert!(alive.dirty());
        Ok(())
    }

    #[test]
    fn invalid_opens_have_no_side_effects_and_placement_roundtrips() -> Result<()> {
        let hub = Rc::new(Hub::default());
        let app = hub.manager();
        assert!(app.open_or_focus(" ", "None", label_view).is_err());
        assert!(
            app.open_window(WindowOptions::new("Zero", 0, 2), label_view)
                .is_err()
        );
        assert!(app.windows().is_empty() && !hub.has_commands());
        let saved = WindowPlacement {
            width: 700,
            height: 510,
            position: Some([-400, 18]),
            maximized: true,
        };
        let json = serde_json::to_vec(&saved)?;
        let win = app.open_window(
            WindowOptions::from("Restored").with_placement(&serde_json::from_slice(&json)?),
            label_view,
        )?;
        assert_eq!(win.info().placement, saved);
        assert!(win.set_size(0, 40).is_err());
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn conflicting_displays_are_rejected_before_an_open_is_queued() -> Result<()> {
        let hub = Rc::new(Hub::default());
        let app = hub.manager();
        app.open_window(
            WindowOptions::from("A").linux_display(LinuxDisplay::Wayland),
            label_view,
        )?;
        app.open_window("B", label_view)?;
        assert!(
            app.open_window(
                WindowOptions::from("C").linux_display(LinuxDisplay::X11),
                label_view
            )
            .is_err()
        );
        assert_eq!(app.windows().len(), 2);
        Ok(())
    }
}
