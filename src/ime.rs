//! A composition is provisional. Only a commit mutates the editor's undo history.
use crate::{Input, Rect, editor::Selection};
use std::{collections::VecDeque, ops::Range};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composition {
    pub text: String,
    pub cursor: Option<Range<usize>>,
}
impl Composition {
    pub fn set(&mut self, s: String, range: Option<(usize, usize)>) {
        let clamp = |n: usize| s.floor_char_boundary(n.min(s.len()));
        self.cursor = range.map(|(a, b)| clamp(a.min(b))..clamp(a.max(b)));
        self.text = s;
    }
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = None;
    }
    pub fn active(&self) -> bool {
        !self.text.is_empty()
    }
    pub fn overlay(&self, source: &str, selection: Selection) -> (String, usize) {
        if !self.active() {
            return (source.to_owned(), selection.caret);
        }
        let mut rendered = source.to_owned();
        let range = selection.range();
        let r = source.floor_char_boundary(range.start.min(source.len()))
            ..source.floor_char_boundary(range.end.min(source.len()));
        rendered.replace_range(r.clone(), &self.text);
        let caret = r.start + self.cursor.as_ref().map_or(self.text.len(), |s| s.end);
        (rendered, caret)
    }
}
#[cfg(all(feature = "ibus", unix))]
pub mod ibus;
#[cfg(all(feature = "ibus", unix))]
pub use ibus::IBus;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Candidate {
    pub text: String,
    pub label: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CandidateList {
    pub visible: bool,
    pub page_size: usize,
    pub cursor: usize,
    pub entries: Vec<Candidate>,
}
impl CandidateList {
    pub fn page(&self) -> Range<usize> {
        if self.entries.is_empty() || !self.visible {
            return 0..0;
        }
        let length = self.page_size.clamp(1, 16);
        let start = self.cursor.min(self.entries.len() - 1) / length * length;
        start..(start + length).min(self.entries.len())
    }
}
pub trait ImeBackend {
    fn focus(&mut self, focused: bool);
    fn set_window(&mut self, _origin: crate::Vec2, _scale: f32) {}
    fn update(&mut self, rect: Rect, text: &str, selection: Selection);
    fn poll(&mut self) -> Option<Input>;
    fn process_key(&mut self, _key: &Key, _down: bool, _m: Modifiers, _repeat: bool) -> bool {
        false
    }
    fn set_waker(&mut self, _wake: crate::state::Wake) {}
}
#[derive(Default)]
pub struct FakeIme {
    pub focused: bool,
    pub cursor: Rect,
    pub surrounding: String,
    pub selection: Selection,
    pub events: VecDeque<Input>,
}
impl ImeBackend for FakeIme {
    fn focus(&mut self, b: bool) {
        self.focused = b;
        if !b {
            self.events.clear();
        }
    }
    fn update(&mut self, r: Rect, text: &str, s: Selection) {
        self.cursor = r;
        self.surrounding = text.into();
        self.selection = s;
    }
    fn poll(&mut self) -> Option<Input> {
        if self.focused {
            self.events.pop_front()
        } else {
            None
        }
    }
}

use crate::{Key, Modifiers};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, env, fs, path::Path, rc::Rc};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IbusConfig {
    pub address: String,
    pub service_name: String,
    pub object_path: String,
    pub client_name: String,
    pub connect_timeout_ms: u32,
    pub call_timeout_ms: u32,
}
impl Default for IbusConfig {
    fn default() -> Self {
        Self {
            address: String::new(),
            service_name: "org.freedesktop.IBus".into(),
            object_path: "/org/freedesktop/IBus".into(),
            client_name: "scrapsUI".into(),
            connect_timeout_ms: 500,
            call_timeout_ms: 100,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PreeditConfig {
    pub visible: bool,
    pub underline: bool,
}
impl Default for PreeditConfig {
    fn default() -> Self {
        Self {
            visible: true,
            underline: true,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ImeConfig {
    pub enabled: bool,
    pub backend: String,
    pub auto_order: Vec<String>,
    pub max_surrounding_chars: usize,
    pub ibus: IbusConfig,
    pub preedit: PreeditConfig,
}
impl Default for ImeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            backend: "auto".into(),
            auto_order: ["ibus", "xim", "windows", "macos", "none"]
                .map(String::from)
                .to_vec(),
            max_surrounding_chars: 4000,
            ibus: Default::default(),
            preedit: Default::default(),
        }
    }
}
impl ImeConfig {
    pub fn parse(s: &str) -> Result<Self> {
        let v: serde_json::Value = serde_json::from_str(s)?;
        let inner = if let Some(sub) = v.get("ime") {
            ensure!(
                v.as_object().is_some_and(|v| v.len() == 1),
                "unexpected field beside ime"
            );
            sub.clone()
        } else {
            v
        };
        let config: Self = serde_json::from_value(inner)?;
        config.validate()?;
        Ok(config)
    }
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        Self::parse(&fs::read_to_string(path)?)
    }
    pub fn validate(&self) -> Result<()> {
        let valid = |s: &str| {
            s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        };
        ensure!(valid(&self.backend), "invalid IME backend name");
        ensure!(
            !self.auto_order.is_empty() && self.auto_order.iter().all(|s| s != "auto" && valid(s)),
            "invalid IME auto_order"
        );
        let b = &self.ibus;
        ensure!(
            b.object_path.starts_with('/')
                && !b.service_name.is_empty()
                && !b.client_name.is_empty(),
            "invalid IBus endpoint"
        );
        ensure!(
            (1..=10000).contains(&b.connect_timeout_ms) && (1..=10000).contains(&b.call_timeout_ms),
            "invalid IBus timeout"
        );
        Ok(())
    }
    pub fn from_env() -> Result<Self> {
        let mut config = match env::var_os("SCRAPS_UI_IME_CONFIG") {
            Some(path) => Self::from_file(path).context("SCRAPS_UI_IME_CONFIG")?,
            None => Self::default(),
        };
        config.apply_overrides(|k| env::var(k).ok())?;
        Ok(config)
    }
    pub fn apply_overrides(&mut self, read: impl Fn(&str) -> Option<String>) -> Result<()> {
        let boolean = |v: &str| -> Result<bool> {
            Ok(match v.to_lowercase().as_str() {
                "1" | "yes" | "true" | "on" => true,
                "0" | "no" | "false" | "off" => false,
                _ => anyhow::bail!("invalid boolean {v}"),
            })
        };
        let mut next = self.clone();
        if let Some(v) = read("SCRAPS_UI_IME") {
            next.enabled = boolean(&v)?;
        }
        if let Some(v) = read("SCRAPS_UI_IME_BACKEND") {
            next.backend = v;
        }
        if let Some(v) = read("SCRAPS_UI_IME_AUTO_ORDER") {
            next.auto_order = v.split(',').map(|s| s.trim().to_string()).collect();
        }
        if let Some(v) = read("SCRAPS_UI_IME_MAX_SURROUNDING_CHARS") {
            next.max_surrounding_chars = v.parse()?;
        }
        if let Some(v) = read("SCRAPS_UI_IME_PREEDIT_VISIBLE") {
            next.preedit.visible = boolean(&v)?;
        }
        if let Some(v) = read("SCRAPS_UI_IME_PREEDIT_UNDERLINE") {
            next.preedit.underline = boolean(&v)?;
        }
        if let Some(v) = read("SCRAPS_UI_IME_IBUS_ADDRESS") {
            next.ibus.address = v;
        }
        if let Some(v) = read("SCRAPS_UI_IME_IBUS_SERVICE_NAME") {
            next.ibus.service_name = v;
        }
        if let Some(v) = read("SCRAPS_UI_IME_IBUS_OBJECT_PATH") {
            next.ibus.object_path = v;
        }
        if let Some(v) = read("SCRAPS_UI_IME_IBUS_CLIENT_NAME") {
            next.ibus.client_name = v;
        }
        if let Some(v) = read("SCRAPS_UI_IME_IBUS_CONNECT_TIMEOUT_MS") {
            next.ibus.connect_timeout_ms = v.parse()?;
        }
        if let Some(v) = read("SCRAPS_UI_IME_IBUS_CALL_TIMEOUT_MS") {
            next.ibus.call_timeout_ms = v.parse()?;
        }
        next.validate()?;
        *self = next;
        Ok(())
    }
    pub fn active(&self) -> bool {
        self.enabled && self.backend != "none"
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surrounding {
    pub text: String,
    pub selection: Selection,
    pub start_byte: usize,
}
impl Surrounding {
    /// Truncate on scalar boundaries and return byte offsets relative to the excerpt.
    pub fn new(s: &str, selection: Selection, limit: usize) -> Self {
        let caret = s.floor_char_boundary(selection.caret.min(s.len()));
        let anchor = s.floor_char_boundary(selection.anchor.min(s.len()));
        let (start, end) = if limit == 0 || s.len() <= limit {
            (0, s.len())
        } else {
            let after = s[caret..].chars().take(limit.div_ceil(2)).count();
            let before = s[..caret]
                .chars()
                .rev()
                .take(limit - after)
                .map(char::len_utf8)
                .sum::<usize>();
            let start = caret - before;
            let end = start
                + s[start..]
                    .char_indices()
                    .nth(limit)
                    .map_or(s.len() - start, |(i, _)| i);
            (start, end)
        };
        Self {
            text: s[start..end].to_owned(),
            start_byte: start,
            selection: Selection {
                anchor: anchor.clamp(start, end) - start,
                caret: caret - start,
            },
        }
    }
}
impl<T: ImeBackend> ImeBackend for Rc<RefCell<T>> {
    fn focus(&mut self, b: bool) {
        self.borrow_mut().focus(b);
    }
    fn set_window(&mut self, origin: crate::Vec2, scale: f32) {
        self.borrow_mut().set_window(origin, scale);
    }
    fn update(&mut self, r: Rect, s: &str, sel: Selection) {
        self.borrow_mut().update(r, s, sel);
    }
    fn poll(&mut self) -> Option<Input> {
        self.borrow_mut().poll()
    }
    fn process_key(&mut self, key: &Key, down: bool, m: Modifiers, repeat: bool) -> bool {
        self.borrow_mut().process_key(key, down, m, repeat)
    }
    fn set_waker(&mut self, wake: crate::state::Wake) {
        self.borrow_mut().set_waker(wake);
    }
}
#[derive(Default)]
pub struct ImeService {
    pub config: ImeConfig,
    pub candidates: CandidateList,
    backend: Option<Box<dyn ImeBackend>>,
    field: Option<String>,
    wake: Option<crate::state::Wake>,
    pub surrounding: Option<Surrounding>,
    pub(crate) consumed: bool,
}
impl ImeService {
    /// Select the configured input method. An explicitly attached backend
    /// takes priority. The platform window system handles native composition.
    pub fn configure(&mut self) -> Result<()> {
        self.config.validate()?;
        if self.custom() || !self.config.enabled {
            return Ok(());
        }
        let automatic = self.config.backend == "auto";
        let names = if automatic {
            self.config.auto_order.clone()
        } else {
            vec![self.config.backend.clone()]
        };
        for name in names {
            match name.as_str() {
                "none" => {
                    self.config.backend = name;
                    break;
                }
                "fake" => {
                    self.attach(FakeIme::default());
                    break;
                }
                "native" => break,
                "xim" if cfg!(target_os = "linux") => break,
                "windows" if cfg!(windows) => break,
                "macos" if cfg!(target_os = "macos") => break,
                #[cfg(all(feature = "ibus", unix))]
                "ibus" if !automatic || cfg!(target_os = "linux") => {
                    let conf = &self.config.ibus;
                    if automatic && IBus::address(conf).is_none() {
                        continue;
                    }
                    match IBus::connect(conf) {
                        Ok(backend) => {
                            self.attach(backend);
                            break;
                        }
                        Err(e) if !automatic => return Err(e),
                        _ => continue,
                    }
                }
                _ if !automatic => anyhow::bail!(
                    "unavailable IME backend '{name}' for this platform and feature set"
                ),
                _ => (),
            }
        }
        Ok(())
    }
    pub fn set_window(&mut self, origin: crate::Vec2, scale: f32) {
        if let Some(b) = &mut self.backend {
            b.set_window(origin, scale);
        }
    }
    pub fn attach(&mut self, mut backend: impl ImeBackend + 'static) {
        if let Some(old) = &mut self.backend {
            old.focus(false);
        }
        if let Some(wake) = &self.wake {
            backend.set_waker(wake.clone());
        }
        backend.focus(self.field.is_some() && self.config.active());
        self.backend = Some(Box::new(backend));
    }
    pub fn detach(&mut self) {
        self.candidates = CandidateList::default();
        if let Some(mut b) = self.backend.take() {
            b.focus(false);
        }
    }
    pub fn custom(&self) -> bool {
        self.backend.is_some()
    }
    pub fn focused(&self) -> Option<&str> {
        self.field.as_deref()
    }
    pub fn native_enabled(&self) -> bool {
        self.config.active()
            && self.field.is_some()
            && !self.custom()
            && self.config.backend != "fake"
    }
    pub fn consumed_key(&self) -> bool {
        self.consumed
    }
    pub fn poll(&mut self) -> Option<Input> {
        if self.config.active() && self.field.is_some() {
            self.backend.as_mut()?.poll()
        } else {
            None
        }
    }
    pub(crate) fn wake(&mut self, wake: crate::state::Wake) {
        if let Some(b) = &mut self.backend {
            b.set_waker(wake.clone());
        }
        self.wake = Some(wake);
    }
    pub(crate) fn focus(&mut self, field: Option<&str>) {
        let next = field.filter(|_| self.config.active());
        if self.field.as_deref() == next {
            return;
        }
        if let Some(b) = &mut self.backend {
            if self.field.is_some() {
                b.focus(false);
            }
            if next.is_some() {
                b.focus(true);
            }
        }
        self.candidates = CandidateList::default();
        self.surrounding = None;
        self.field = next.map(String::from);
    }
    pub(crate) fn key(&mut self, key: &Key, down: bool, mods: Modifiers, repeat: bool) -> bool {
        self.consumed = self.field.is_some()
            && self.config.active()
            && self
                .backend
                .as_mut()
                .is_some_and(|b| b.process_key(key, down, mods, repeat));
        self.consumed
    }
    pub(crate) fn finish(&mut self, rect: Option<Rect>) {
        if self.field.is_some()
            && let (Some(b), Some(rect)) = (&mut self.backend, rect)
        {
            if let Some(s) = &self.surrounding {
                b.update(rect, &s.text, s.selection);
            } else {
                b.update(rect, "", Selection::default());
            }
        }
    }
}

impl CandidateList {
    pub(crate) fn paint(
        &self,
        canvas: &mut crate::Canvas,
        text: &mut crate::TextSystem,
        theme: crate::Theme,
        caret: Rect,
        window: crate::Vec2,
    ) {
        use crate::{Shadow, Text, TextStyle};
        let page = self.page();
        if page.is_empty() {
            return;
        }
        let mut width = 80_f32;
        let mut rows = vec![];
        for (j, i) in page.enumerate() {
            let entry = &self.entries[i];
            let label = if entry.label.is_empty() {
                (j + 1).to_string()
            } else {
                entry.label.clone()
            };
            let line = Text::styled(
                format!("{label}  {}", entry.text),
                TextStyle::new(14., theme.fg).single_line(),
            );
            width = width.max(text.layout(&line, None).size.x + 26.);
            rows.push((line, i == self.cursor));
        }
        width = width.min((window.x - 8.).max(1.));
        let height = (rows.len() as f32 * 26. + 8.).min((window.y - 8.).max(1.));
        let x = caret.x.min(window.x - width - 4.).max(0.);
        let y = if caret.bottom() + height + 8. <= window.y {
            caret.bottom() + 4.
        } else {
            (caret.y - height - 4.).max(0.)
        };
        let bounds = Rect::new(x, y, width, height);
        canvas.shadow(bounds, [9.; 4], Shadow::md(theme));
        canvas.box_style(bounds, [9.; 4], theme.surface, theme.border, 1.);
        canvas.scope(|c| {
            c.clip(bounds.inset(2.));
            let fit = (((height - 8.) / 26.).floor() as usize).max(1);
            let at = rows.iter().position(|r| r.1).unwrap_or(0);
            for (i, (line, selected)) in rows
                .into_iter()
                .skip((at + 1).saturating_sub(fit))
                .enumerate()
            {
                let area = Rect::new(x + 4., y + 4. + i as f32 * 26., width - 8., 26.);
                if selected {
                    c.rect(area, 6., theme.primary.opacity(0.18));
                }
                c.text(
                    area.inset_xy(7., (26. - line.style.height()) * 0.5),
                    line,
                    theme.fg,
                );
            }
        });
    }
}
