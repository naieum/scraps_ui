//! A portable component tree for live reload, HTML import and data-driven views.
mod style;
use crate::prelude::*;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
pub use style::declaration;

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ViewNode {
    #[serde(rename = "type", alias = "component")]
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub style: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub animations: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ViewNode>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "action", deny_unknown_fields)]
pub enum Action {
    Increment { key: String, by: f64 },
    Set { key: String, value: Value },
    Toggle { key: String },
    Copy { value: String },
    Message { value: String },
    Link { href: String },
    Theme { light: bool },
    Reveal { key: String },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema: u32,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub state: BTreeMap<String, Value>,
    pub root: ViewNode,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            schema: 1,
            title: String::new(),
            state: BTreeMap::new(),
            root: ViewNode::new("col"),
        }
    }
}
impl Document {
    pub fn parse(s: &str) -> Result<Self> {
        let doc: Self = serde_json::from_str(s)?;
        ensure!(doc.schema == 1, "unknown view schema");
        Ok(doc)
    }
    pub fn validate(&self) -> Result<()> {
        let ui = Ui::default();
        let _ = self.element(&ui)?;
        Ok(())
    }
    /// Read or edit the same named state as document bindings and actions.
    pub fn signal(&self, ui: &Ui, key: &str) -> Signal<Value> {
        state(ui, &self.state, key)
    }
    pub fn element(&self, ui: &Ui) -> Result<Element> {
        ensure!(self.schema == 1, "unknown view schema");
        self.root.element(ui, &self.state, &mut HashSet::new(), 0)
    }
    pub fn view(&self, ui: &Ui) -> Element {
        self.element(ui)
            .unwrap_or_else(|e| text(format!("{e:#}")).text_color(ui.theme.danger).p(12.))
    }
}
fn state(ui: &Ui, defaults: &BTreeMap<String, Value>, key: &str) -> Signal<Value> {
    ui.signal(
        format!("document/{key}"),
        defaults.get(key).cloned().unwrap_or_default(),
    )
}
fn bound(v: &Value, ui: &Ui, defaults: &BTreeMap<String, Value>) -> Value {
    if let Some(key) = v.get("bind").and_then(Value::as_str) {
        let mut value = state(ui, defaults, key).get();
        if let Some(index) = v.get("index").and_then(Value::as_u64) {
            value = usize::try_from(index)
                .ok()
                .and_then(|i| value.get_mut(i))
                .map(Value::take)
                .unwrap_or_default();
        }
        if let Some(pattern) = v.get("format").and_then(Value::as_str) {
            let label = value
                .as_str()
                .map_or_else(|| value.to_string(), String::from);
            return Value::String(pattern.replace("{}", &label));
        }
        value
    } else {
        v.clone()
    }
}
impl Action {
    pub fn attach(&self, e: Element, ui: &Ui, defaults: &BTreeMap<String, Value>) -> Element {
        match self {
            Self::Increment { key, by } => {
                let signal = state(ui, defaults, key);
                let by = *by;
                e.on_click(move |_| {
                    signal.update(|v| {
                        let n = v.as_f64().unwrap_or(0.) + by;
                        *v = if n.fract() == 0. && n.abs() < i64::MAX as f64 {
                            json!(n as i64)
                        } else {
                            json!(n)
                        };
                    })
                })
            }
            Self::Set { key, value } => {
                let slot = state(ui, defaults, key);
                let v = value.clone();
                e.on_click(move |_| slot.set(v.clone()))
            }
            Self::Toggle { key } => {
                let slot = state(ui, defaults, key);
                e.on_click(move |_| slot.update(|v| *v = json!(!v.as_bool().unwrap_or(false))))
            }
            Self::Copy { value } => {
                let v = value.clone();
                e.on_click(move |c| c.copy(v.clone()))
            }
            Self::Message { value } => {
                let v = value.clone();
                e.on_click(move |c| c.request(Request::Custom(v.clone())))
            }
            Self::Link { href } => {
                let link = href.clone();
                e.on_click(move |c| c.request(Request::OpenLink(link.clone())))
            }
            Self::Theme { light } => {
                let theme = if *light {
                    Theme::light()
                } else {
                    Theme::dark()
                };
                e.on_click(move |c| c.set_theme(theme))
            }
            Self::Reveal { key } => {
                let target = key.clone();
                e.on_click(move |c| c.reveal(target.clone()))
            }
        }
    }
}
fn change(value: &Change) -> Value {
    match value {
        Change::Text(s) => json!(s),
        Change::Bool(b) => json!(b),
        Change::Number(n) => json!(n),
        Change::Color(c) => {
            let alpha = c.bytes()[3];
            if alpha == 255 {
                json!(c.hex())
            } else {
                json!(format!("{}{alpha:02X}", c.hex()))
            }
        }
        Change::Index(i) => json!(i),
        Change::Range(a, b) => json!([a, b]),
        Change::Point(p) => json!([p.x, p.y]),
    }
}
impl ViewNode {
    pub fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            ..Self::default()
        }
    }
    pub fn prop(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.props.insert(key.into(), value.into());
        self
    }
    /// Source a component property from a document state entry.
    pub fn bind(self, prop: impl Into<String>, key: impl Into<String>) -> Self {
        self.prop(prop, json!({"bind": key.into()}))
    }
    /// Store edits emitted by this node in a document state entry.
    pub fn change(mut self, key: impl Into<String>) -> Self {
        self.change = Some(key.into());
        self
    }
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }
    pub fn clip(mut self, data: Value) -> Self {
        self.clips.push(data);
        self
    }
    pub fn click(mut self, action: Action) -> Self {
        self.click = Some(action);
        self
    }
    pub fn child(mut self, node: Self) -> Self {
        self.children.push(node);
        self
    }
    pub fn style(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.style.insert(key.into(), value.into());
        self
    }
    fn element(
        &self,
        ui: &Ui,
        defaults: &BTreeMap<String, Value>,
        keys: &mut HashSet<String>,
        depth: usize,
    ) -> Result<Element> {
        ensure!(depth < 128, "view depth limit reached");
        ensure!(
            self.key.is_empty()
                || !self.key.starts_with("$auto/")
                    && self.key != "$window"
                    && keys.insert(self.key.clone()),
            "duplicate or reserved key {}",
            self.key
        );
        let mut props = Props::new();
        for (k, v) in &self.props {
            props = if let Some(message) = v.get("tr").and_then(Value::as_str) {
                props.set(k, ui.tr(message))
            } else if v.get("bind").is_some_and(Value::is_string) {
                props.controlled(k, bound(v, ui, defaults))
            } else {
                props.set(k, v.clone())
            };
        }
        if !self.key.is_empty() {
            props = props.set("key", self.key.clone());
        }
        let mut e = match self.kind.as_str() {
            "column" | "col" => col(),
            "row" => row(),
            "div" => div(),
            "grid" => div().grid(),
            "spacer" => spacer(),
            "svg" => {
                let data = props.string("data").as_bytes();
                image(Image::svg(data, None)?, Fit::Contain)
            }
            kind => ui.create(kind, props)?,
        };
        if !self.key.is_empty() {
            e = e.key(self.key.clone());
        }
        for (key, value) in &self.style {
            e = declaration(e, key, value, ui.theme)
                .with_context(|| format!("{}.{} {key}: {value}", self.kind, self.key))?;
        }
        for clip in &self.animations {
            e = e.animate(clip)?;
        }
        for data in &self.clips {
            let clip = Clip::parse(&data.to_string())?;
            e = e.play(Playback::new(std::sync::Arc::new(clip)));
        }
        if let Some(action) = &self.click {
            e = action.attach(e, ui, defaults);
        }
        if let Some(key) = &self.change {
            let store = state(ui, defaults, key);
            e = e.on_change(move |_, ev| store.set(change(ev)));
        }
        for child in &self.children {
            e = e.child(child.element(ui, defaults, keys, depth + 1)?);
        }
        Ok(e)
    }
}

impl Document {
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}
