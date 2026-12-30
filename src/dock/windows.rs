use super::*;
use crate::{Key, Request, Runtime, WindowHandle, WindowOptions, untracked};
use std::{cell::RefCell, collections::HashMap};

#[derive(Default)]
pub(super) struct Hosts {
    pub(super) owner: RefCell<Option<WindowHandle>>,
    children: RefCell<HashMap<String, WindowHandle>>,
}

impl Hosts {
    pub(super) fn capture(&self, mut layout: DockLayout) -> DockLayout {
        untracked(|| {
            if let Some(owner) = self.owner.borrow().as_ref() {
                layout.placement = Some(owner.info().placement);
            }
            for panel in &mut layout.floating {
                if let Some(handle) = self.children.borrow().get(&panel.id) {
                    panel.placement = Some(handle.info().placement);
                }
            }
            layout
        })
    }

    pub(super) fn close_unused(&self, layout: &DockLayout) {
        self.children.borrow_mut().retain(|key, window| {
            if layout.is_floating(key) {
                return true;
            }
            window.close();
            false
        });
    }
}

impl DockArea {
    /// The main host of a mounted workspace, if it is still open.
    pub fn owner_window(&self) -> Option<WindowHandle> {
        self.0
            .native
            .owner
            .borrow()
            .clone()
            .filter(WindowHandle::is_open)
    }
    /// An open or pending native host for this floating panel, if any.
    pub fn window(&self, id: &str) -> Option<WindowHandle> {
        self.0
            .native
            .children
            .borrow()
            .get(id)
            .cloned()
            .filter(WindowHandle::is_open)
    }

    /// Apply saved bounds before creating the main window.
    pub fn window_options(&self, options: WindowOptions) -> WindowOptions {
        match self.0.layout.peek().placement {
            Some(placement) => options.with_placement(&placement),
            None => options,
        }
    }

    pub(super) fn sync_windows(&self, ui: &Ui, layout: &DockLayout, render: &Factory) {
        let Some(owner) = ui.window_handle() else {
            return;
        };
        let native = &self.0.native;
        *native.owner.borrow_mut() = Some(owner.clone());
        for panel in &layout.floating {
            if native.children.borrow().contains_key(&panel.id) {
                continue;
            }
            let mut options =
                owner.new_window_options(self.title(&panel.id).unwrap_or(&panel.id), 740, 520);
            if let Some(p) = &panel.placement {
                options = options.with_placement(p);
            }
            let view = self.clone();
            let id = panel.id.clone();
            let render = render.clone();
            let mut runtime = Runtime::new(ui.theme(), move |ui| {
                view.floating_element(ui, &id, |u, key| render(u, key))
                    .unwrap_or_default()
            });
            runtime.ui.locale = ui.locale.clone();
            runtime.shortcut_once(|key, mods, _, requests| {
                if matches!(key,Key::Char(c) if c.eq_ignore_ascii_case("w"))
                    && mods.command()
                    && !mods.alt
                    && !mods.shift
                {
                    requests.push(Request::Close);
                    return true;
                }
                false
            });
            let Ok(handle) = owner.manager().open_runtime(options, runtime) else {
                // A stopped host must never strand a panel in an invisible window.
                let _ = self.dock(&panel.id);
                continue;
            };
            let id = panel.id.clone();
            let window_id = handle.id();
            native
                .children
                .borrow_mut()
                .insert(id.clone(), handle.clone());
            let weak = Rc::downgrade(&self.0);
            handle.on_closed(move |_| {
                let Some(inner) = weak.upgrade() else { return };
                let mut windows = inner.native.children.borrow_mut();
                // A programmatic dock may already have closed this host and
                // opened another for the same key. Ignore the old callback.
                if windows.get(&id).is_none_or(|h| h.id() != window_id) {
                    return;
                }
                windows.remove(&id);
                drop(windows);
                let _ = DockArea(inner).dock(&id);
            });
        }
    }
}
