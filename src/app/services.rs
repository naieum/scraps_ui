//! Native dialogs, desktop notifications and tray menus. Enable the
//! `services` Cargo feature. Dialog and tray callbacks run on the UI thread.
//! Action IDs are scoped to a tray, even if several windows use the same ID.
use super::WindowHandle;
use crate::{Image, Result, Signal, state};
use anyhow::ensure;
pub use rfd::{
    AsyncFileDialog as FileDialog, AsyncMessageDialog as MessageDialog, MessageButtons,
    MessageDialogResult, MessageLevel,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    pin::Pin,
    sync::{Arc, LazyLock, Mutex, mpsc},
    task::{Context, Wake, Waker},
};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuEventHandler, MenuItem},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    Open,
    OpenMany,
    Folder,
    Folders,
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    pub id: String,
    pub title: String,
    pub enabled: bool,
}
impl TrayItem {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            enabled: true,
        }
    }
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

#[derive(Debug, Clone)]
pub struct TrayMenu {
    pub icon: Image,
    pub tooltip: String,
    pub items: Vec<TrayItem>,
}
impl TrayMenu {
    pub fn new(
        icon: Image,
        title: impl Into<String>,
        items: impl IntoIterator<Item = TrayItem>,
    ) -> Self {
        Self {
            icon,
            tooltip: title.into(),
            items: items.into_iter().collect(),
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.items.is_empty(),
            "a tray menu requires at least one item"
        );
        let mut seen = HashSet::new();
        ensure!(!self.tooltip.contains('\0'), "invalid tray tooltip");
        for item in &self.items {
            ensure!(
                !item.id.trim().is_empty() && seen.insert(&item.id),
                "missing or duplicate tray command"
            );
            ensure!(
                !item.title.trim().is_empty() && !item.title.contains('\0'),
                "invalid tray item label"
            );
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayStatus {
    Pending,
    Ready,
    Error(String),
    Removed,
}

/// Submit a notification to the local desktop notification service.
/// The OS controls delivery, permission prompts and quiet hours.
pub fn notify(app: &str, title: &str, body: &str) -> Result<()> {
    ensure!(!title.trim().is_empty(), "empty notification title");
    let mut message = notify_rust::Notification::new();
    message.appname(app).summary(title).body(body);
    #[cfg(windows)]
    message.app_id(app);
    message.show().map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}

impl WindowHandle {
    /// Display a nonblocking native chooser attached to this window. Cancel
    /// returns None. Saving chooses a path and never writes the file itself.
    pub fn file_dialog(
        &self,
        action: FileAction,
        dialog: FileDialog,
        done: impl FnOnce(Option<Vec<PathBuf>>) + 'static,
    ) {
        self.apply(move |host| {
            let window = host.view.window.clone();
            host.services.spawn(host.wake.clone(), async move {
                let dialog = dialog.set_parent(window.as_ref());
                let paths = match action {
                    FileAction::Open => dialog.pick_file().await.map(|f| vec![f]),
                    FileAction::OpenMany => dialog.pick_files().await,
                    FileAction::Folder => dialog.pick_folder().await.map(|f| vec![f]),
                    FileAction::Folders => dialog.pick_folders().await,
                    FileAction::Save => dialog.save_file().await.map(|f| vec![f]),
                };
                done(paths.map(|v| v.into_iter().map(|f| f.path().to_owned()).collect()));
            });
        });
    }

    pub fn message_dialog(
        &self,
        dialog: MessageDialog,
        done: impl FnOnce(MessageDialogResult) + 'static,
    ) {
        self.apply(move |host| {
            let window = host.view.window.clone();
            host.services.spawn(host.wake.clone(), async move {
                done(dialog.set_parent(window.as_ref()).show().await);
            });
        });
    }

    /// Install one tray menu for this window. Installation is queued until
    /// the event loop is running. Successful replacement or closing the
    /// window releases the old tray. No background process is kept alive.
    pub fn set_tray(
        &self,
        menu: TrayMenu,
        on_command: impl FnMut(&str) + 'static,
    ) -> Signal<TrayStatus> {
        let status = Signal::new(TrayStatus::Pending);
        let pending = Pending(status.clone());
        self.apply(move |host| {
            let state = pending.status();
            match Tray::create(menu, host.wake.clone(), state.clone(), Box::new(on_command)) {
                Ok(tray) => {
                    host.services.tray = Some(tray);
                    state.set(TrayStatus::Ready)
                }
                Err(err) => state.set(TrayStatus::Error(err.to_string())),
            }
        });
        status
    }
    pub fn clear_tray(&self) {
        self.apply(|host| host.services.tray = None)
    }
}

// If an application closes the target before the queued install runs,
// release the pending state without retaining a callback on the window.
struct Pending(Signal<TrayStatus>);
impl Pending {
    fn status(&self) -> &Signal<TrayStatus> {
        &self.0
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        if self.0.peek() == TrayStatus::Pending {
            self.0.set(TrayStatus::Removed)
        }
    }
}

// Futures are polled on the event thread, where native window handles and
// non-Send application state are valid. Sleeping tasks don't cause redraws.
struct Resume(state::Wake);
impl Wake for Resume {
    fn wake(self: Arc<Self>) {
        (self.0)()
    }
    fn wake_by_ref(self: &Arc<Self>) {
        (self.0)()
    }
}
#[derive(Default)]
pub(super) struct Services {
    tasks: Vec<Pin<Box<dyn Future<Output = ()>>>>,
    tray: Option<Tray>,
}

impl Services {
    fn spawn(&mut self, wake: state::Wake, future: impl Future<Output = ()> + 'static) {
        self.tasks.push(Box::pin(future));
        wake();
    }
    pub(super) fn poll(&mut self, wake: &state::Wake) {
        if let Some(tray) = &mut self.tray {
            for (index, id) in tray.commands.try_iter().take(128).enumerate() {
                (tray.handle)(&id);
                if index == 127 {
                    wake()
                }
            }
        }
        if !self.tasks.is_empty() {
            let waker = Waker::from(Arc::new(Resume(wake.clone())));
            let mut cx = Context::from_waker(&waker);
            self.tasks
                .retain_mut(|task| task.as_mut().poll(&mut cx).is_pending());
        }
    }
}

#[derive(Clone)]
struct Route {
    command: String,
    tx: mpsc::Sender<String>,
    wake: state::Wake,
}
#[derive(Default)]
struct Router {
    routes: HashMap<String, Route>,
    previous: Option<MenuEventHandler>,
    installed: Option<MenuEventHandler>,
}
static ROUTER: LazyLock<Mutex<Router>> = LazyLock::new(Default::default);

fn dispatch(event: MenuEvent) {
    let (route, other) = {
        let r = ROUTER.lock().unwrap();
        (r.routes.get(&event.id.0).cloned(), r.previous.clone())
    };
    if let Some(route) = route {
        if route.tx.send(route.command).is_ok() {
            (route.wake)();
        }
    } else if let Some(other) = other {
        other(event)
    }
}

struct Tray {
    _icon: TrayIcon,
    ids: Vec<String>,
    commands: mpsc::Receiver<String>,
    handle: Box<dyn FnMut(&str)>,
    status: Signal<TrayStatus>,
}
impl Tray {
    fn create(
        config: TrayMenu,
        wake: state::Wake,
        status: Signal<TrayStatus>,
        handle: Box<dyn FnMut(&str)>,
    ) -> Result<Self> {
        config.validate()?;
        let image = config.icon;
        let mut pixels = image.pixels().to_vec();
        crate::media::unpremultiply(&mut pixels);
        let icon = Icon::from_rgba(pixels, image.width(), image.height())?;
        let menu = Menu::new();
        let (tx, commands) = mpsc::channel();
        let mut routes = vec![];
        for item in config.items {
            let native = MenuItem::new(item.title, item.enabled, None);
            let id = native.id().0.clone();
            menu.append(&native)?;
            routes.push((
                id,
                Route {
                    command: item.id,
                    tx: tx.clone(),
                    wake: wake.clone(),
                },
            ))
        }
        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(config.tooltip)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(true)
            .build()?;
        let ids = routes.iter().map(|(id, _)| id.clone()).collect();
        let mut router = ROUTER.lock().unwrap();
        if router.routes.is_empty() {
            let callback: MenuEventHandler = Arc::new(dispatch);
            router.previous = MenuEvent::set_event_handler(Some(callback.clone()));
            router.installed = Some(callback);
        }
        router.routes.extend(routes);
        Ok(Self {
            _icon: icon,
            ids,
            commands,
            handle,
            status,
        })
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        let mut router = ROUTER.lock().unwrap();
        for id in &self.ids {
            router.routes.remove(id);
        }
        if router.routes.is_empty() {
            let callback = router.installed.take();
            let current = MenuEvent::set_event_handler(router.previous.take());
            // Respect a menu handler installed by another library after ours.
            if !matches!((&current,&callback),(Some(a),Some(b)) if Arc::ptr_eq(a,b)) {
                MenuEvent::set_event_handler(current);
            }
        }
        drop(router);
        self.status.set(TrayStatus::Removed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc, task::Poll};
    #[test]
    fn dialog_waker_and_window_lifetime() {
        let mut services = Services::default();
        let hits = Signal::new(0);
        let count = hits.clone();
        let wake: state::Wake = Arc::new(move || count.update(|n| *n += 1));
        let result = Rc::new(Cell::new(false));
        let read = result.clone();
        let mut first = true;
        services.spawn(
            wake.clone(),
            std::future::poll_fn(move |cx| {
                if first {
                    first = false;
                    cx.waker().wake_by_ref();
                    Poll::Pending
                } else {
                    read.set(true);
                    Poll::Ready(())
                }
            }),
        );
        services.poll(&wake);
        assert!(!result.get());
        assert_eq!(hits.get(), 2);
        services.poll(&wake);
        assert!(result.get() && services.tasks.is_empty());
        let state = Signal::new(TrayStatus::Pending);
        let pending = Pending(state.clone());
        services.spawn(wake, async move {
            std::future::pending::<()>().await;
            drop(pending)
        });
        drop(services);
        assert_eq!(state.peek(), TrayStatus::Removed);
    }
    #[test]
    fn tray_commands_isolate_windows_and_validate_before_install() -> Result<()> {
        let icon = Image::rgba(1, 1, vec![0; 4])?;
        let mut menu = TrayMenu::new(icon, "Gallery", [TrayItem::new("open", "Show")]);
        menu.validate()?;
        menu.items.push(TrayItem::new("open", "Show again"));
        assert!(menu.validate().is_err());
        let hits = Signal::new(0usize);
        let mut receivers = vec![];
        for id in ["test-1", "test-2"] {
            let count = hits.clone();
            let (tx, rx) = mpsc::channel();
            receivers.push(rx);
            ROUTER.lock().unwrap().routes.insert(
                id.into(),
                Route {
                    command: "open".into(),
                    tx,
                    wake: Arc::new(move || count.update(|n| *n += 1)),
                },
            );
        }
        dispatch(MenuEvent {
            id: "test-2".into(),
        });
        assert_eq!(hits.peek(), 1);
        assert!(receivers[0].try_recv().is_err());
        assert_eq!(receivers[1].try_recv()?, "open");
        for id in ["test-1", "test-2"] {
            ROUTER.lock().unwrap().routes.remove(id);
        }
        Ok(())
    }
}
