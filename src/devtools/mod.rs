//! Native layout diagnostics, with a separate optional inspector process.
//! Commands and snapshots are newline-delimited JSON messages over child pipes.
use crate::{FrameStats, NodeInfo, Runtime, Vec2, gpu::RenderStats};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
#[cfg(feature = "desktop")]
pub mod inspector;
#[cfg(feature = "desktop")]
mod process;
#[cfg(feature = "desktop")]
pub use process::Inspector;

#[derive(Default)]
pub(crate) struct Session {
    pub selected: Option<String>,
    pub sequence: u64,
    pub consume_release: bool,
    pub logs: VecDeque<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "command",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Command {
    Pick(bool),
    Select(Option<String>),
    Overlay(bool),
    Reveal(String),
    ClearConsole,
    Close,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub sequence: u64,
    pub title: String,
    pub size: Vec2,
    pub scale: f32,
    pub picking: bool,
    pub selected: Option<String>,
    pub hovered: Option<String>,
    pub overlay: bool,
    pub update: String,
    pub stats: FrameStats,
    pub renderer: Option<RenderStats>,
    pub nodes: Vec<NodeInfo>,
    pub console: Vec<String>,
}
impl FrameStats {
    pub fn update_kind(self) -> &'static str {
        if self.structural > 0 {
            "structural"
        } else if self.layout {
            "layout"
        } else if self.bindings > 0 {
            "bindings"
        } else if self.built {
            "rebuild"
        } else if self.painted {
            "paint"
        } else {
            "idle"
        }
    }
}
impl Runtime {
    pub fn inspect_log(&mut self, message: impl Into<String>) {
        let lines = &mut self.inspector.logs;
        if lines.len() == 256 {
            lines.pop_front();
        }
        lines.push_back(message.into().chars().take(4096).collect());
        self.request_paint();
    }
    pub fn selection_key(&self) -> Option<&str> {
        self.inspector
            .selected
            .as_deref()
            .filter(|k| self.element(k).is_some())
    }
    /// Returns false if a requested key is no longer present.
    pub fn inspect_command(&mut self, command: Command) -> bool {
        self.request_paint();
        match command {
            Command::Pick(on) => self.inspect = on,
            Command::Select(key) => {
                if key.as_ref().is_some_and(|k| self.element(k).is_none()) {
                    return false;
                }
                self.inspector.selected = key;
                self.inspect = false;
            }
            Command::Overlay(on) => self.show_bounds = on,
            Command::Reveal(key) => return self.reveal(&key),
            Command::ClearConsole => self.inspector.logs.clear(),
            Command::Close => {
                self.inspect = false;
                self.show_bounds = false;
                self.inspector.selected = None;
            }
        }
        true
    }
    pub fn snapshot(&self, title: impl Into<String>) -> Snapshot {
        Snapshot {
            sequence: self.inspector.sequence,
            title: title.into(),
            size: self.ui.size,
            scale: self.ui.scale,
            picking: self.inspect,
            selected: self.selection_key().map(String::from),
            hovered: self.hovered_element().map(String::from),
            overlay: self.show_bounds,
            update: self.stats.update_kind().into(),
            stats: self.stats,
            renderer: None,
            nodes: self.inspect_tree(),
            console: self.inspector.logs.iter().cloned().collect(),
        }
    }
}
