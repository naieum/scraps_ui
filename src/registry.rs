//! Runtime factories use the same manifests as the typed APIs.
use crate::{Color, Element, Signal, State, Theme};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::Arc,
};
#[derive(Clone, Debug, Deserialize)]
pub struct Property {
    #[serde(rename = "type")]
    pub kind: String,
    pub default: Value,
}
impl Property {
    fn accepts(&self, value: &Value) -> bool {
        match self.kind.as_str() {
            "string" => value.is_string(),
            "number" => value.is_number(),
            "boolean" => value.is_boolean(),
            "object" => value.is_object(),
            "array" => value.is_array(),
            _ => false,
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub entry: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub props: BTreeMap<String, Property>,
    #[serde(default)]
    pub animations: BTreeMap<String, String>,
}
#[derive(Debug, Clone, Default)]
pub struct Props {
    pub values: BTreeMap<String, Value>,
    manifest: Option<Arc<Manifest>>,
    controlled: BTreeSet<String>,
}
impl Props {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set(mut self, key: impl Into<String>, v: impl Into<Value>) -> Self {
        let key = key.into();
        self.controlled.remove(&key);
        self.values.insert(key, v.into());
        self
    }
    /// Update a retained control from its parent on every rebuild.
    /// Ordinary `set` supplies an initial value for stateful controls.
    pub fn controlled(mut self, key: impl Into<String>, v: impl Into<Value>) -> Self {
        let key = key.into();
        self.controlled.insert(key.clone());
        self.values.insert(key, v.into());
        self
    }
    pub fn is_controlled(&self, key: &str) -> bool {
        self.controlled.contains(key)
    }
    /// A component factory can opt into two-way data binding with this
    /// helper. Feed edits back to the parent with `EventCtx::change`.
    pub fn signal<T: 'static + PartialEq>(
        &self,
        ui: &Ui,
        slot: impl Into<String>,
        prop: &str,
        value: T,
    ) -> Signal<T> {
        let slot = slot.into();
        if self.is_controlled(prop)
            && let Some(existing) = ui.state.get(&slot)
        {
            existing.set(value);
            return existing;
        }
        ui.signal(slot, value)
    }
    pub fn has(&self, k: &str) -> bool {
        self.values.contains_key(k)
    }
    pub fn get(&self, k: &str) -> Option<&Value> {
        self.values
            .get(k)
            .or_else(|| Some(&self.manifest.as_ref()?.props.get(k)?.default))
    }
    pub fn string(&self, k: &str) -> &str {
        self.get(k).and_then(Value::as_str).unwrap_or_default()
    }
    pub fn number(&self, k: &str) -> f32 {
        self.get(k).and_then(Value::as_f64).unwrap_or_default() as f32
    }
    pub fn boolean(&self, k: &str) -> bool {
        self.get(k).and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn color(&self, k: &str, theme: Theme, fallback: Color) -> Color {
        theme.color(self.string(k)).unwrap_or(fallback)
    }
    pub fn positive(&self, k: &str, fallback: f32) -> f32 {
        let n = self.number(k);
        if n > 0. { n } else { fallback }
    }
    pub fn key(&self) -> Option<&str> {
        ["key", "state_key", "name", "scroll_key"]
            .into_iter()
            .filter(|k| self.has(k))
            .map(|k| self.string(k))
            .find(|s| !s.is_empty())
    }
}
impl TryFrom<Value> for Props {
    type Error = anyhow::Error;
    fn try_from(v: Value) -> Result<Self> {
        Ok(Self {
            values: serde_json::from_value(v)?,
            ..Self::default()
        })
    }
}
pub type Factory = Rc<dyn Fn(&Ui, &Props) -> Result<Element>>;
#[derive(Clone, Default)]
pub struct Registry {
    entries: BTreeMap<String, (Arc<Manifest>, Factory)>,
}
impl Registry {
    pub fn builtins() -> Self {
        thread_local! {static BUILTINS:Registry={let mut r=Registry::default();crate::components::register(&mut r);r};}
        BUILTINS.with(Clone::clone)
    }
    pub fn register(
        &mut self,
        json: &str,
        f: impl Fn(&Ui, &Props) -> Result<Element> + 'static,
    ) -> Result<()> {
        let m: Manifest = serde_json::from_str(json)?;
        ensure!(
            !m.id.is_empty()
                && m.id == m.entry
                && m.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "invalid component identifier"
        );
        ensure!(
            !self.entries.contains_key(&m.id),
            "duplicate component {}",
            m.id
        );
        for (k, p) in &m.props {
            ensure!(
                p.accepts(&p.default),
                "{}.{} has an invalid default",
                m.id,
                k
            );
        }
        self.entries.insert(m.id.clone(), (Arc::new(m), Rc::new(f)));
        Ok(())
    }
    pub fn manifests(&self) -> impl ExactSizeIterator<Item = &Manifest> {
        self.entries.values().map(|(m, _)| m.as_ref())
    }
    pub fn manifest(&self, id: &str) -> Option<&Manifest> {
        self.entries.get(id).map(|v| v.0.as_ref())
    }
    pub fn resolve(&self, id: &str, mut p: Props) -> Result<Props> {
        let (manifest, _) = self
            .entries
            .get(id)
            .with_context(|| format!("unknown component {id}"))?;
        for (key, v) in &p.values {
            if let Some(property) = manifest.props.get(key) {
                ensure!(property.accepts(v), "{id}.{key} must be {}", property.kind);
            }
        }
        p.manifest = Some(manifest.clone());
        Ok(p)
    }
    pub fn create(&self, id: &str, ui: &Ui, props: Props) -> Result<Element> {
        let props = self.resolve(id, props)?;
        let mut e = (self.entries[id].1)(ui, &props)
            .with_context(|| format!("building {id}"))?
            .tag(id);
        if e.key.is_none()
            && let Some(key) = props
                .values
                .get("key")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        {
            e = e.key(key);
        }
        Ok(e)
    }
}
pub struct Ui {
    pub locale: Option<crate::Locale>,
    #[cfg(feature = "desktop")]
    pub(crate) desktop_window: Option<crate::WindowHandle>,
    pub theme: Theme,
    pub state: State,
    pub components: Registry,
    pub size: glam::Vec2,
    pub scale: f32,
    sequence: Cell<usize>,
    requests: std::cell::RefCell<Vec<crate::Request>>,
}
impl Ui {
    pub fn new(theme: Theme) -> Self {
        Self {
            #[cfg(feature = "desktop")]
            desktop_window: None,
            theme,
            locale: None,
            state: State::default(),
            components: Registry::builtins(),
            size: glam::Vec2::ZERO,
            scale: 1.,
            sequence: Cell::new(0),
            requests: Default::default(),
        }
    }
    /// The native window hosting this view. Absent in standalone runtimes
    /// and embedded rendering.
    #[cfg(feature = "desktop")]
    pub fn window_handle(&self) -> Option<crate::WindowHandle> {
        self.desktop_window.clone()
    }
    pub fn state(&self) -> &State {
        &self.state
    }
    pub fn theme(&self) -> Theme {
        self.theme
    }
    pub fn components(&self) -> &Registry {
        &self.components
    }
    pub fn signal<T: 'static>(&self, key: impl Into<String>, v: T) -> Signal<T> {
        self.state.signal(key, v)
    }
    pub fn create(&self, id: &str, p: Props) -> Result<Element> {
        self.components.create(id, self, p)
    }
    pub fn component(&self, id: &str, p: Props) -> Element {
        self.create(id, p).unwrap_or_else(|err| {
            crate::text(format!("{err:#}"))
                .tag("component_error")
                .text_color(self.theme.danger)
        })
    }
    pub fn state_key(&self, id: &str, p: &Props) -> String {
        if let Some(name) = p.key() {
            return format!("{id}/{name}");
        }
        let n = self.sequence.get();
        self.sequence.set(n + 1);
        format!("{id}/#{n}")
    }
    pub fn request(&self, request: crate::Request) {
        self.requests.borrow_mut().push(request);
    }
    pub(crate) fn drain_requests(&self) -> Vec<crate::Request> {
        self.requests.take()
    }
    pub(crate) fn begin(&self) {
        self.sequence.set(0);
    }
}
impl Default for Ui {
    fn default() -> Self {
        Self::new(Theme::default())
    }
}
