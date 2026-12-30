//! Window-agnostic input events and requests back to the host.
use crate::{Color, Element, Rect, TextSystem, Theme};
use glam::Vec2;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
    Move,
    Crosshair,
    ResizeX,
    ResizeY,
    Wait,
    NotAllowed,
    Hidden,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Button {
    #[default]
    Primary,
    Secondary,
    Middle,
    Other(u16),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}
impl Modifiers {
    pub fn command(self) -> bool {
        self.ctrl || self.meta
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Char(String),
    Space,
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Left,
    Right,
    Up,
    Down,
    F(u8),
    Other(String),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Candidates(crate::ime::CandidateList),
    Pointer(Vec2),
    Leave,
    Mouse(Button, bool),
    Wheel(Vec2),
    Key {
        key: Key,
        down: bool,
        repeat: bool,
        modifiers: Modifiers,
    },
    Modifiers(Modifiers),
    Text(String),
    Preedit(String, Option<(usize, usize)>),
    Commit(String),
    DeleteSurrounding(i32, u32),
    Paste(String),
    Focused(bool),
    Files(Vec<std::path::PathBuf>),
}
impl Input {
    pub fn key(key: Key) -> Self {
        Self::Key {
            key,
            down: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }
    }
    pub fn shortcut(key: Key, modifiers: Modifiers) -> Self {
        Self::Key {
            key,
            down: true,
            repeat: false,
            modifiers,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Bool(bool),
    Number(f32),
    Range(f32, f32),
    Text(String),
    Color(Color),
    Index(usize),
    Point(Vec2),
}
impl From<bool> for Change {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
impl From<f32> for Change {
    fn from(v: f32) -> Self {
        Self::Number(v)
    }
}
impl From<String> for Change {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}
impl From<Color> for Change {
    fn from(v: Color) -> Self {
        Self::Color(v)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DropEvent {
    pub key: String,
    pub group: String,
    pub after: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Access(crate::AccessAction),
    Enter,
    Leave,
    Move,
    Down(Button),
    Up(Button),
    Click,
    DoubleClick,
    ContextMenu,
    Drag { delta: Vec2, total: Vec2 },
    DragStart,
    DragEnd,
    Drop(DropEvent),
    Wheel(Vec2),
    Focus,
    Blur,
    Cancel,
    KeyDown(Key),
    KeyUp(Key),
    Text(String),
    Preedit(String, Option<(usize, usize)>),
    Commit(String),
    DeleteSurrounding(i32, u32),
    Paste(String),
    Files(Vec<std::path::PathBuf>),
    Change(Change),
    Submit(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Close,
    Minimize,
    ToggleMaximize,
    DragWindow,
    SetTitle(String),
    SetIcon(crate::Image),
    Copy(String),
    Paste,
    ImeRect(Rect),
    OpenLink(String),
    Custom(String),
}
pub(crate) enum Action {
    Emit(Event),
    Send(String, Event),
    Host(Request),
    Focus(Option<String>),
    Paint,
    Layout,
    Build,
    Overlay(Box<Element>, bool),
    Dismiss,
    Scroll(Vec2),
    Reveal(String),
    Theme(Theme),
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Interaction {
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    pub focus_visible: bool,
    pub dragging: bool,
    pub drop_target: bool,
    pub disabled: bool,
    pub hover: f32,
    pub press: f32,
    pub focus: f32,
    pub hover_age: f32,
    pub press_age: f32,
    pub click_age: Option<f32>,
    pub inside: bool,
    pub pointer: Vec2,
    pub scroll: Vec2,
    pub max_scroll: Vec2,
}
pub struct EventCtx<'a> {
    pub direction: crate::Direction,
    pub state: &'a crate::State,
    pub key: &'a str,
    pub time: f64,
    pub bounds: Rect,
    pub rect: Rect,
    pub content: Rect,
    pub window: Vec2,
    pub local: Vec2,
    pub pointer: Vec2,
    pub modifiers: Modifiers,
    pub repeat: bool,
    pub interaction: Interaction,
    pub theme: Theme,
    pub text: &'a mut TextSystem,
    #[cfg(feature = "desktop")]
    pub(crate) desktop_window: Option<&'a crate::WindowHandle>,
    pub(crate) actions: &'a mut Vec<Action>,
    pub(crate) stopped: bool,
}
impl EventCtx<'_> {
    /// Native window that received the event, when using the desktop host.
    #[cfg(feature = "desktop")]
    pub fn window_handle(&self) -> Option<crate::WindowHandle> {
        self.desktop_window.cloned()
    }
    /// Open a sibling window from an input handler on the current desktop.
    #[cfg(feature = "desktop")]
    pub fn open_window(
        &self,
        options: impl Into<crate::WindowOptions>,
        view: impl FnMut(&mut crate::Ui) -> Element + 'static,
    ) -> crate::Result<crate::WindowHandle> {
        self.desktop_window
            .ok_or_else(|| anyhow::anyhow!("opening a window needs a desktop host"))?
            .manager()
            .open_window(options, view)
    }
    pub fn stop(&mut self) {
        self.stopped = true;
    }
    pub fn stopped(&self) -> bool {
        self.stopped
    }
    pub fn repaint(&mut self) {
        self.actions.push(Action::Paint);
    }
    pub fn relayout(&mut self) {
        self.actions.push(Action::Layout);
    }
    pub fn rebuild(&mut self) {
        self.actions.push(Action::Build);
    }
    pub fn focus(&mut self, key: impl Into<String>) {
        self.actions.push(Action::Focus(Some(key.into())));
    }
    pub fn blur(&mut self) {
        self.actions.push(Action::Focus(None));
    }
    pub fn request(&mut self, r: Request) {
        self.actions.push(Action::Host(r));
    }
    pub fn set_window_icon(&mut self, image: crate::Image) {
        self.request(Request::SetIcon(image));
    }
    pub fn copy(&mut self, s: impl Into<String>) {
        self.request(Request::Copy(s.into()));
    }
    pub fn send(&mut self, key: impl Into<String>, event: Event) {
        self.actions.push(Action::Send(key.into(), event));
    }
    pub fn change(&mut self, v: impl Into<Change>) {
        self.actions.push(Action::Emit(Event::Change(v.into())));
    }
    pub fn submit(&mut self, v: impl Into<String>) {
        self.actions.push(Action::Emit(Event::Submit(v.into())));
    }
    pub fn show_overlay(&mut self, e: Element, modal: bool) {
        self.actions.push(Action::Overlay(Box::new(e), modal));
    }
    pub fn dismiss(&mut self) {
        self.actions.push(Action::Dismiss);
    }
    pub fn reveal(&mut self, key: impl Into<String>) {
        self.actions.push(Action::Reveal(key.into()));
    }
    pub fn scroll_to(&mut self, v: Vec2) {
        self.actions.push(Action::Scroll(v));
    }
    pub fn set_theme(&mut self, t: Theme) {
        self.actions.push(Action::Theme(t));
    }
}
pub type Handler = Rc<dyn Fn(&mut EventCtx<'_>, &Event)>;
pub type Shortcut = Rc<dyn Fn(&Key, Modifiers, bool, &mut Vec<Request>) -> bool>;
