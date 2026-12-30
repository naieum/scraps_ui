use crate::{Result, WindowPlacement};
use anyhow::{Context, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

const SCHEMA: u32 = 1;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_DEPTH: usize = 32;
const MAX_PANELS: usize = 1024;

/// The insertion point relative to an existing panel. Center appends a tab.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum DockPosition {
    Left,
    Right,
    Top,
    Bottom,
    Center,
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockSplit {
    Horizontal,
    Vertical,
}

/// A branch divides space between two subtrees. A leaf contains at least one tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DockNode {
    Tabs {
        tabs: Vec<String>,
        active: String,
    },
    Split {
        axis: DockSplit,
        ratio: f32,
        first: Box<DockNode>,
        second: Box<DockNode>,
    },
}

/// A separately hosted panel with its last tab-group neighbor, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloatingPanel {
    pub id: String,
    pub neighbor: Option<String>,
    pub before_neighbor: bool,
    pub placement: Option<WindowPlacement>,
}

/// An application-independent snapshot. Only stable panel keys and geometry
/// are persisted. Store document data separately in the application.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockLayout {
    pub version: u32,
    pub root: Option<DockNode>,
    pub floating: Vec<FloatingPanel>,
    pub hidden: Vec<String>,
    pub placement: Option<WindowPlacement>,
}

pub(super) fn validate_id(id: &str) -> Result<()> {
    ensure!(
        !id.trim().is_empty() && id.len() <= 256 && !id.chars().any(char::is_control),
        "invalid panel key {id:?}"
    );
    Ok(())
}

impl DockNode {
    fn single(id: &str) -> Self {
        Self::Tabs {
            tabs: vec![id.to_owned()],
            active: id.to_owned(),
        }
    }

    pub fn contains(&self, id: &str) -> bool {
        self.group(id).is_some()
    }

    /// Return the ordered tab group and its current selection.
    pub fn group(&self, id: &str) -> Option<(&[String], &str)> {
        match self {
            Self::Tabs { tabs, active } => tabs.iter().any(|s| s == id).then_some((tabs, active)),
            Self::Split { first, second, .. } => first.group(id).or_else(|| second.group(id)),
        }
    }

    pub(super) fn group_mut(&mut self, id: &str) -> Option<&mut Self> {
        match self {
            Self::Tabs { tabs, .. } if !tabs.iter().any(|s| s == id) => None,
            Self::Tabs { .. } => Some(self),
            Self::Split { first, second, .. } => {
                first.group_mut(id).or_else(|| second.group_mut(id))
            }
        }
    }

    pub(super) fn first_group(&mut self) -> &mut Self {
        match self {
            Self::Split { first, .. } => first.first_group(),
            _ => self,
        }
    }

    pub(super) fn at_path(&mut self, path: &str) -> Option<&mut Self> {
        let mut node = self;
        for digit in path.bytes() {
            let Self::Split { first, second, .. } = node else {
                return None;
            };
            node = match digit {
                b'0' => first,
                b'1' => second,
                _ => return None,
            };
        }
        Some(node)
    }

    // Consume the branch so that disappearing leaves collapse into their
    // sibling. Parent proportions and the order of surviving tabs stay intact.
    fn retain(self, keep: &impl Fn(&str) -> bool) -> Option<Self> {
        match self {
            Self::Tabs {
                mut tabs,
                mut active,
            } => {
                let pos = tabs.iter().position(|x| x == &active).unwrap_or_default();
                let before = tabs[..pos].iter().filter(|s| keep(s)).count();
                tabs.retain(|s| keep(s));
                if tabs.is_empty() {
                    return None;
                }
                if !tabs.contains(&active) {
                    active = tabs[before.min(tabs.len() - 1)].clone()
                }
                Some(Self::Tabs { tabs, active })
            }
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => match (first.retain(keep), second.retain(keep)) {
                (Some(a), Some(b)) => Some(Self::Split {
                    axis,
                    ratio,
                    first: Box::new(a),
                    second: Box::new(b),
                }),
                (left, right) => left.or(right),
            },
        }
    }

    fn validate(&self, depth: usize, insert: &mut impl FnMut(&str) -> Result<()>) -> Result<()> {
        ensure!(depth <= MAX_DEPTH, "too many nested panel splits");
        match self {
            Self::Tabs { tabs, active } => {
                ensure!(tabs.contains(active), "tab group has no valid selection");
                for tab in tabs {
                    insert(tab)?
                }
            }
            Self::Split {
                first,
                second,
                ratio,
                ..
            } => {
                ensure!(
                    ratio.is_finite() && *ratio > 0. && *ratio < 1.,
                    "invalid split ratio"
                );
                first.validate(depth + 1, insert)?;
                second.validate(depth + 1, insert)?;
            }
        }
        Ok(())
    }
}

impl DockLayout {
    pub(super) fn new(keys: impl Iterator<Item = String>) -> Self {
        let tabs: Vec<_> = keys.collect();
        let root = tabs
            .first()
            .cloned()
            .map(|active| DockNode::Tabs { tabs, active });
        Self {
            version: SCHEMA,
            root,
            floating: vec![],
            hidden: vec![],
            placement: None,
        }
    }

    fn check(&self) -> Result<HashSet<String>> {
        ensure!(
            self.version == SCHEMA,
            "unsupported workspace version {}",
            self.version
        );
        let mut seen = HashSet::new();
        let mut insert = |id: &str| {
            validate_id(id)?;
            ensure!(seen.insert(id.to_owned()), "duplicate panel {id:?}");
            ensure!(seen.len() <= MAX_PANELS, "too many panels");
            Ok(())
        };
        if let Some(node) = &self.root {
            node.validate(0, &mut insert)?;
        }
        for panel in &self.floating {
            insert(&panel.id)?;
            if let Some(id) = &panel.neighbor {
                validate_id(id)?;
            }
        }
        for id in &self.hidden {
            insert(id)?
        }
        for p in self
            .placement
            .iter()
            .chain(self.floating.iter().filter_map(|f| f.placement.as_ref()))
        {
            ensure!(
                (1..=32768).contains(&p.width) && (1..=32768).contains(&p.height),
                "invalid saved window size"
            );
        }
        Ok(seen)
    }

    pub fn validate(&self) -> Result<()> {
        self.check().map(|_| ())
    }

    pub fn group(&self, id: &str) -> Option<(&[String], &str)> {
        self.root.as_ref()?.group(id)
    }

    pub fn is_floating(&self, id: &str) -> bool {
        self.floating.iter().any(|p| p.id == id)
    }

    /// Read a versioned JSON layout with bounded file size and nesting depth.
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let bytes = crate::json_file::read(path.as_ref(), MAX_BYTES)?;
        let layout: Self = serde_json::from_slice(&bytes).context("decoding workspace")?;
        layout.validate()?;
        Ok(layout)
    }

    /// Atomically replace a layout in an existing directory, leaving any
    /// previous file intact on encoding or validation errors.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        self.validate()?;
        crate::json_file::write(path.as_ref(), self, MAX_BYTES)
    }

    pub(super) fn reconcile(&mut self, panels: &[(String, String)]) -> Result<()> {
        let saved = self.check()?;
        let known: HashSet<&str> = panels.iter().map(|(key, _)| key.as_str()).collect();
        self.root = self
            .root
            .take()
            .and_then(|n| n.retain(&|k| known.contains(k)));
        self.hidden.retain(|k| known.contains(k.as_str()));
        self.floating.retain(|f| known.contains(f.id.as_str()));
        for f in &mut self.floating {
            if f.neighbor.as_deref().is_some_and(|n| !known.contains(n)) {
                f.neighbor = None
            }
        }
        for (key, _) in panels {
            if !saved.contains(key) {
                self.append(key, None, false, false)
            }
        }
        self.validate()
    }

    pub(super) fn remove(&mut self, id: &str) {
        self.root = self
            .root
            .take()
            .and_then(|node| node.retain(&|tab| tab != id));
        self.floating.retain(|f| f.id != id);
        self.hidden.retain(|item| item != id);
    }

    pub(super) fn append(&mut self, id: &str, neighbor: Option<&str>, before: bool, select: bool) {
        let Some(root) = &mut self.root else {
            self.root = Some(DockNode::single(id));
            return;
        };
        let group = if let Some(target) = neighbor.and_then(|k| root.group_mut(k)) {
            target
        } else {
            root.first_group()
        };
        if let DockNode::Tabs { tabs, active } = group {
            if let Some(pos) = neighbor.and_then(|key| tabs.iter().position(|t| t == key)) {
                tabs.insert(pos + usize::from(!before), id.to_owned())
            } else {
                tabs.push(id.to_owned())
            }
            if select {
                *active = id.to_owned()
            }
        }
    }

    pub(super) fn place(
        &mut self,
        id: &str,
        target: &str,
        pos: DockPosition,
        fraction: f32,
    ) -> Result<()> {
        use DockPosition::*;
        ensure!(id != target, "a panel cannot be its own target");
        ensure!(
            fraction.is_finite() && fraction > 0. && fraction < 1.,
            "invalid panel fraction"
        );
        self.remove(id);
        let node = self
            .root
            .as_mut()
            .and_then(|r| r.group_mut(target))
            .context("target is not docked")?;
        let DockNode::Tabs { tabs, active } = node else {
            unreachable!()
        };
        match pos {
            Before | After | Center => {
                let index = if pos == Center {
                    tabs.len()
                } else {
                    tabs.iter().position(|t| t == target).unwrap() + usize::from(pos == After)
                };
                tabs.insert(index, id.to_owned());
                *active = id.to_owned();
            }
            Left | Right | Top | Bottom => {
                let axis = if matches!(pos, Left | Right) {
                    DockSplit::Horizontal
                } else {
                    DockSplit::Vertical
                };
                let old = std::mem::replace(node, DockNode::single(id));
                let new = DockNode::single(id);
                let (first, second, ratio) = if matches!(pos, Left | Top) {
                    (new, old, fraction)
                } else {
                    (old, new, 1. - fraction)
                };
                *node = DockNode::Split {
                    axis,
                    ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                };
            }
        }
        Ok(())
    }
}
