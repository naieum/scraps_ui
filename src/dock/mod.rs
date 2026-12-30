//! Tab groups, resizable splits, floating panels and versioned layout files.
//!
//! Create a [DockArea] once per workspace. Keep durable document state in
//! signals outside the view. The panel factory runs only for visible panels.
//!
//! ```
//! use scraps_ui::prelude::*;
//! let dock = DockArea::new("project", [("edit","Editor"), ("log","Log")])?;
//! dock.place("log", "edit", DockPosition::Bottom, 0.3)?;
//! let ui = Ui::default();
//! let workspace = dock.element(&ui, |_, id| text(format!("Panel {id}")));
//! # Ok::<(),scraps_ui::Error>(())
//! ```
mod layout;
mod view;
#[cfg(feature = "desktop")]
mod windows;
use crate::{Element, Result, Signal, Ui};
use anyhow::{Context, ensure};
pub use layout::{DockLayout, DockNode, DockPosition, DockSplit, FloatingPanel};
use std::{path::Path, rc::Rc};

type Factory = Rc<dyn Fn(&Ui, &str) -> Element>;

struct Inner {
    key: String,
    panels: Vec<(String, String)>,
    layout: Signal<DockLayout>,
    #[cfg(feature = "desktop")]
    native: windows::Hosts,
}

/// A shared, UI-thread workspace controller. Clones address the same layout.
#[derive(Clone)]
pub struct DockArea(Rc<Inner>);

impl DockArea {
    /// The key namespaces this dock's controls. Panel keys must be unique and
    /// stable across sessions. Display names may be translated independently.
    pub fn new<K: Into<String>, T: Into<String>>(
        key: impl Into<String>,
        panels: impl IntoIterator<Item = (K, T)>,
    ) -> Result<Self> {
        let key = key.into();
        layout::validate_id(&key)?;
        let panels: Vec<_> = panels
            .into_iter()
            .map(|(k, t)| (k.into(), t.into()))
            .collect();
        ensure!(!panels.is_empty(), "at least one panel is required");
        let layout = DockLayout::new(panels.iter().map(|p| p.0.clone()));
        layout.validate()?;
        Ok(Self(Rc::new(Inner {
            key,
            panels,
            layout: Signal::new(layout),
            #[cfg(feature = "desktop")]
            native: Default::default(),
        })))
    }
    pub fn panels(&self) -> &[(String, String)] {
        &self.0.panels
    }
    pub fn title(&self, id: &str) -> Option<&str> {
        self.panels()
            .iter()
            .find(|(key, _)| key == id)
            .map(|p| p.1.as_str())
    }
    pub fn key(&self) -> &str {
        &self.0.key
    }
    /// Reactive layout read. For saving, [Self::snapshot] also collects the
    /// most recent native window placements.
    pub fn layout(&self) -> DockLayout {
        self.0.layout.get()
    }
    pub fn snapshot(&self) -> DockLayout {
        let saved = self.0.layout.peek();
        #[cfg(feature = "desktop")]
        let saved = self.0.native.capture(saved);
        saved
    }
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        self.snapshot().save(path)
    }
    pub fn restore(&self, path: impl AsRef<Path>) -> Result<()> {
        self.apply(DockLayout::load(path)?)
    }

    /// Remove obsolete panel IDs and add previously unknown panels to the first
    /// group. Invalid layouts never replace the live layout.
    pub fn apply(&self, mut saved: DockLayout) -> Result<()> {
        saved.reconcile(self.panels())?;
        self.commit(saved);
        Ok(())
    }
    fn commit(&self, layout: DockLayout) {
        #[cfg(feature = "desktop")]
        self.0.native.close_unused(&layout);
        self.0.layout.set(layout);
    }
    fn edit(&self, id: &str, run: impl FnOnce(&mut DockLayout) -> Result<()>) -> Result<()> {
        self.title(id).context("unknown panel")?;
        let mut next = self.0.layout.peek();
        run(&mut next)?;
        next.validate()?;
        self.commit(next);
        Ok(())
    }

    /// Move into a tab group or split off the given fraction of the target
    /// group's space. Moving a floating or hidden panel makes it visible.
    pub fn place(&self, id: &str, target: &str, pos: DockPosition, fraction: f32) -> Result<()> {
        self.edit(id, |s| s.place(id, target, pos, fraction))
    }

    /// Select, unhide or reattach a panel. A floating panel returns to its
    /// previous group when possible, falling back to the first group.
    pub fn dock(&self, id: &str) -> Result<()> {
        self.edit(id, |s| {
            if let Some(DockNode::Tabs { active, .. }) =
                s.root.as_mut().and_then(|n| n.group_mut(id))
            {
                *active = id.to_owned();
            } else {
                let (neighbor, before) = s
                    .floating
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| (p.neighbor.clone(), p.before_neighbor))
                    .unwrap_or_default();
                s.remove(id);
                s.append(id, neighbor.as_deref(), before, true);
            }
            Ok(())
        })
    }
    /// Select the tab, or focus the floating window if already detached.
    pub fn show(&self, id: &str) -> Result<()> {
        if self.0.layout.peek().is_floating(id) {
            #[cfg(feature = "desktop")]
            if let Some(handle) = self.window(id) {
                handle.focus();
            }
            return Ok(());
        }
        self.dock(id)
    }
    pub fn hide(&self, id: &str) -> Result<()> {
        self.edit(id, |s| {
            s.remove(id);
            s.hidden.push(id.to_owned());
            Ok(())
        })
    }
    /// Move a panel into its own window. A desktop [Self::element] opens it
    /// on the next build. Embedders can instead host [Self::floating_element].
    pub fn detach(&self, id: &str) -> Result<()> {
        self.edit(id, |s| {
            if s.is_floating(id) {
                return Ok(());
            }
            let (neighbor, before_neighbor) = s
                .group(id)
                .and_then(|(tabs, _)| {
                    let index = tabs.iter().position(|k| k == id)?;
                    Some((
                        tabs.get(index.checked_sub(1).unwrap_or(1)).cloned(),
                        index == 0,
                    ))
                })
                .unwrap_or_default();
            s.remove(id);
            s.floating.push(FloatingPanel {
                id: id.to_owned(),
                neighbor,
                before_neighbor,
                placement: None,
            });
            Ok(())
        })
    }
    pub fn dock_all(&self) {
        let mut s = self.0.layout.peek();
        for p in std::mem::take(&mut s.floating).into_iter().rev() {
            s.append(&p.id, p.neighbor.as_deref(), p.before_neighbor, true)
        }
        self.commit(s);
    }
    /// Stable element key for focusing or testing a panel's tab.
    pub fn tab_key(&self, id: &str) -> String {
        format!("dock/{}/tab/{id}", self.key())
    }
    /// Build the dock tree. Desktop hosts create and close secondary windows
    /// to match the floating panels in the layout.
    pub fn element(&self, ui: &Ui, render: impl Fn(&Ui, &str) -> Element + 'static) -> Element {
        let render: Factory = Rc::new(render);
        let layout = self.layout();
        #[cfg(feature = "desktop")]
        self.sync_windows(ui, &layout, &render);
        self.view(ui, &layout, &render)
    }

    /// Temporarily expand a docked panel without changing split ratios or
    /// the tab order. Floating windows remain live. Switch back by building
    /// [Self::element] in its place.
    pub fn focused_element(
        &self,
        ui: &Ui,
        id: &str,
        render: impl Fn(&Ui, &str) -> Element + 'static,
    ) -> Option<Element> {
        let layout = self.layout();
        let render: Factory = Rc::new(render);
        #[cfg(feature = "desktop")]
        self.sync_windows(ui, &layout, &render);
        layout.group(id)?;
        Some(render(ui, id))
    }

    /// Build the contents of one detached panel in a custom host.
    pub fn floating_element(
        &self,
        ui: &Ui,
        id: &str,
        render: impl Fn(&Ui, &str) -> Element,
    ) -> Option<Element> {
        (self.layout().is_floating(id)).then(|| self.floating_view(ui, id, render(ui, id)))
    }
}
