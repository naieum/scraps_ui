//! Visual document and theme editing. Keep one [Designer] per open view.
//! Use the combined editor or put its preview, outline, inspector and theme
//! controls in separate panels. A project preserves the theme alongside
//! the view. Exporting the view writes an ordinary [Document].
mod preview;
mod tree;
mod view;
use crate::{Result, prelude::*};
use anyhow::{Context, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::Path,
    rc::Rc,
};

const LIMIT: u64 = 16 * 1024 * 1024;
const HISTORY: usize = 64;
/// Public token names accepted by [Designer::set_color].
pub const TOKENS: [&str; 11] = [
    "primary",
    "primary_fg",
    "bg",
    "surface",
    "surface_alt",
    "fg",
    "fg_muted",
    "border",
    "success",
    "danger",
    "shadow",
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub document: Document,
    pub theme: Theme,
}
impl Design {
    pub fn validate(&self) -> Result<()> {
        check_theme(self.theme)?;
        self.document.element(&Ui::new(self.theme))?;
        Ok(())
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let design: Self = serde_json::from_slice(&crate::json_file::read(path.as_ref(), LIMIT)?)?;
        design.validate()?;
        Ok(design)
    }
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        self.validate()?;
        crate::json_file::write(path.as_ref(), self, LIMIT)
    }
    pub fn export_document(&self, path: impl AsRef<Path>) -> Result<()> {
        self.document.validate()?;
        crate::json_file::write(path.as_ref(), &self.document, LIMIT)
    }
    pub fn export_theme(&self, path: impl AsRef<Path>) -> Result<()> {
        check_theme(self.theme)?;
        crate::json_file::write(path.as_ref(), &self.theme, LIMIT)
    }
}
fn check_theme(mut t: Theme) -> Result<()> {
    for name in TOKENS {
        let c = token(&mut t, name).copied().unwrap();
        ensure!(
            c.0.iter().all(|v| (0.0..=1.0).contains(v)),
            "invalid color for {name}"
        );
    }
    Ok(())
}
fn token<'t>(theme: &'t mut Theme, name: &str) -> Option<&'t mut Color> {
    Some(match name {
        "primary" => &mut theme.primary,
        "primary_fg" => &mut theme.primary_fg,
        "bg" => &mut theme.bg,
        "surface" => &mut theme.surface,
        "surface_alt" => &mut theme.surface_alt,
        "fg" => &mut theme.fg,
        "fg_muted" => &mut theme.fg_muted,
        "border" => &mut theme.border,
        "success" => &mut theme.success,
        "danger" => &mut theme.danger,
        "shadow" => &mut theme.shadow,
        _ => return None,
    })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesignPosition {
    Inside,
    Before,
    After,
}

#[derive(Clone, PartialEq)]
struct Snapshot {
    project: Rc<Design>,
    selection: String,
}
#[derive(Default)]
struct History {
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    group: Option<(String, f64)>,
}
struct Controller {
    key: String,
    current: Signal<Snapshot>,
    history: RefCell<History>,
    preview: RefCell<Ui>,
    testing: Signal<bool>,
    error: Signal<Option<String>>,
    theme_token: Signal<&'static str>,
}
/// Clones of the designer share selection, history, draft and preview state.
/// All edits validate a private copy before replacing the current project.
#[derive(Clone)]
pub struct Designer(Rc<Controller>);
impl Designer {
    pub fn new(key: impl Into<String>, mut document: Document, theme: Theme) -> Result<Self> {
        let key = key.into();
        ensure!(!key.trim().is_empty(), "the designer needs a key");
        tree::assign(&mut document.root, None, false)?;
        let selection = document.root.key.clone();
        let design = Design { document, theme };
        design.validate()?;
        Ok(Self(Rc::new(Controller {
            key,
            current: Signal::new(Snapshot {
                project: Rc::new(design),
                selection,
            }),
            history: RefCell::default(),
            preview: RefCell::new(Ui::new(theme)),
            testing: Signal::default(),
            error: Signal::default(),
            theme_token: Signal::new("primary"),
        })))
    }
    pub fn snapshot(&self) -> Design {
        self.0.current.with(|v| v.project.as_ref().clone())
    }
    pub fn theme(&self) -> Theme {
        self.0.current.with(|v| v.project.theme)
    }
    pub fn document(&self) -> Document {
        self.0.current.with(|v| v.project.document.clone())
    }
    pub fn selection(&self) -> String {
        self.0.current.with(|v| v.selection.clone())
    }
    pub fn node(&self, key: &str) -> Option<ViewNode> {
        self.0
            .current
            .with(|v| tree::find(&v.project.document.root, key).cloned())
    }
    pub fn select(&self, key: &str) -> Result<()> {
        let mut snap = self.0.current.peek();
        ensure!(
            tree::find(&snap.project.document.root, key).is_some(),
            "unknown element {key}"
        );
        snap.selection = key.to_owned();
        self.0.current.set(snap);
        self.0.history.borrow_mut().group = None;
        Ok(())
    }
    pub fn is_testing(&self) -> bool {
        self.0.testing.get()
    }
    /// In test mode events go to the document instead of the selection
    /// handles. Leaving test mode discards temporary values.
    pub fn set_testing(&self, testing: bool) {
        self.0.testing.set(testing);
        if !testing {
            self.0.preview.replace(Ui::new(self.theme()));
        }
    }
    pub fn error(&self) -> Option<String> {
        self.0.error.get()
    }
    fn report<T>(&self, result: Result<T>) {
        self.0.error.set(result.err().map(|e| format!("{e:#}")));
    }
    fn commit(
        &self,
        mut project: Design,
        selection: String,
        group: Option<(String, f64)>,
    ) -> Result<()> {
        tree::assign(&mut project.document.root, None, false)?;
        project.validate()?;
        ensure!(
            tree::find(&project.document.root, &selection).is_some(),
            "unknown element {selection}"
        );
        let old = self.0.current.peek();
        let changed = *old.project != project;
        if changed {
            let mut history = self.0.history.borrow_mut();
            let merge =
                group
                    .as_ref()
                    .zip(history.group.as_ref())
                    .is_some_and(|((k, t), (old, time))| {
                        old == k && (0.0..=0.75).contains(&(t - time))
                    });
            if !merge {
                if history.undo.len() >= HISTORY {
                    history.undo.pop_front();
                }
                history.undo.push_back(old);
            }
            history.group = group;
            history.redo.clear();
            self.0.preview.replace(Ui::new(project.theme));
            self.0.testing.set(false);
        }
        self.0.current.set(Snapshot {
            project: Rc::new(project),
            selection,
        });
        self.0.error.set(None);
        Ok(())
    }
    pub fn apply(&self, mut project: Design) -> Result<()> {
        tree::assign(&mut project.document.root, None, false)?;
        let key = project.document.root.key.clone();
        self.commit(project, key, None)
    }
    /// Load a project or a .bui.json view. A plain view keeps the current theme.
    pub fn open(&self, path: impl AsRef<Path>) -> Result<()> {
        let bytes = crate::json_file::read(path.as_ref(), LIMIT)?;
        let value: Value = serde_json::from_slice(&bytes)?;
        let project = if value.get("document").is_some() {
            serde_json::from_value(value)?
        } else {
            Design {
                theme: self.theme(),
                document: serde_json::from_value(value)?,
            }
        };
        self.apply(project)
    }
    pub fn open_theme(&self, path: impl AsRef<Path>) -> Result<()> {
        self.set_theme(serde_json::from_slice(&crate::json_file::read(
            path.as_ref(),
            LIMIT,
        )?)?)
    }
    pub fn can_undo(&self) -> bool {
        self.0
            .current
            .with(|_| !self.0.history.borrow().undo.is_empty())
    }
    pub fn can_redo(&self) -> bool {
        self.0
            .current
            .with(|_| !self.0.history.borrow().redo.is_empty())
    }
    pub fn undo(&self) -> bool {
        self.restore(false)
    }
    pub fn redo(&self) -> bool {
        self.restore(true)
    }
    fn restore(&self, redo: bool) -> bool {
        let mut history = self.0.history.borrow_mut();
        let previous = if redo {
            history.redo.pop()
        } else {
            history.undo.pop_back()
        };
        let Some(previous) = previous else {
            return false;
        };
        let current = self.0.current.replace(previous);
        if redo {
            history.undo.push_back(current)
        } else {
            history.redo.push(current)
        }
        history.group = None;
        self.0.error.set(None);
        self.set_testing(false);
        true
    }
    pub fn set_theme(&self, theme: Theme) -> Result<()> {
        let mut project = self.snapshot();
        project.theme = theme;
        self.commit(project, self.selection(), None)
    }
    pub fn set_color(&self, name: &str, color: Color) -> Result<()> {
        self.update_color(name, color, None)
    }
    fn update_color(&self, name: &str, color: Color, time: Option<f64>) -> Result<()> {
        let mut project = self.snapshot();
        *token(&mut project.theme, name).context("unknown theme token")? = color;
        self.commit(
            project,
            self.selection(),
            time.map(|v| (format!("color/{name}"), v)),
        )
    }
    pub fn insert(
        &self,
        target: &str,
        position: DesignPosition,
        mut node: ViewNode,
    ) -> Result<String> {
        let mut project = self.snapshot();
        let root = &mut project.document.root;
        tree::assign(&mut node, Some(root), false)?;
        let key = node.key.clone();
        tree::paste(root, target, position, node)?;
        self.commit(project, key.clone(), None)?;
        Ok(key)
    }
    pub fn move_node(&self, key: &str, target: &str, position: DesignPosition) -> Result<()> {
        let mut project = self.snapshot();
        let root = &mut project.document.root;
        let node = tree::take(root, key)?;
        tree::paste(root, target, position, node)?;
        self.commit(project, key.to_owned(), None)
    }
    pub fn duplicate(&self, key: &str) -> Result<String> {
        let mut node = self.node(key).context("unknown element")?;
        self.0
            .current
            .with(|v| tree::assign(&mut node, Some(&v.project.document.root), true))?;
        self.insert(key, DesignPosition::After, node)
    }
    pub fn remove(&self, key: &str) -> Result<()> {
        let mut project = self.snapshot();
        let root = &mut project.document.root;
        let next = tree::parent(root, key)
            .context("cannot remove the root or an unknown element")?
            .0
            .key
            .clone();
        tree::take(root, key)?;
        self.commit(project, next, None)
    }
    pub fn rename(&self, key: &str, new_key: &str) -> Result<()> {
        ensure!(!new_key.trim().is_empty(), "empty element key");
        let mut project = self.snapshot();
        let root = &mut project.document.root;
        tree::find_mut(root, key).context("unknown element")?.key = new_key.to_owned();
        tree::relink(root, &HashMap::from([(key.to_owned(), new_key.to_owned())]));
        self.commit(project, new_key.to_owned(), None)
    }
    /// Optional values remove a property when absent. Bindings and literal
    /// values are represented with the same JSON as [Document].
    pub fn set_property(&self, key: &str, name: &str, value: Option<Value>) -> Result<()> {
        self.edit(key, None, |node| assign(&mut node.props, name, value))
    }
    pub fn set_style(&self, key: &str, name: &str, value: Option<String>) -> Result<()> {
        self.edit(key, None, |node| assign(&mut node.style, name, value))
    }
    pub fn edit_node(&self, key: &str, change: impl FnOnce(&mut ViewNode)) -> Result<()> {
        self.edit(key, None, change)
    }
    fn edit(
        &self,
        key: &str,
        group: Option<(String, f64)>,
        change: impl FnOnce(&mut ViewNode),
    ) -> Result<()> {
        let mut project = self.snapshot();
        let node = tree::find_mut(&mut project.document.root, key).context("unknown element")?;
        change(node);
        ensure!(node.key == key, "use rename to change the element key");
        self.commit(project, key.into(), group)
    }
}
fn assign<T>(map: &mut std::collections::BTreeMap<String, T>, key: &str, value: Option<T>) {
    if let Some(v) = value {
        map.insert(key.to_owned(), v);
    } else {
        map.remove(key);
    }
}
