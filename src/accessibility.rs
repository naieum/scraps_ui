//! Screen reader semantics for native windows and embedded runtimes.
//!
//! Controls expose roles, actions and live state through AccessKit. Use
//! [Element::label] to give a control a human-readable name, [Element::role]
//! to override role inference, and [Element::accessible] for custom states.
//! The desktop host publishes a tree only when a platform adapter requests it.
use crate::{Element, Selection, State, Vec2, text::ShapedText};
use accesskit::{Action, Node, Role};
use std::rc::Rc;

/// An assistive action delivered to the same handler that processes pointer
/// and keyboard input. Text selection offsets are UTF-8 byte offsets.
#[derive(Clone, Debug, PartialEq)]
pub enum AccessAction {
    Increment,
    Decrement,
    SetNumber(f64),
    SetValue(String),
    ReplaceSelection(String),
    Select(Selection),
    Expand(bool),
}

/// Context for adding information to an accessibility node. Use the state
/// belonging to this mount when describing a custom editor or selection.
pub struct AccessCtx<'a> {
    pub state: &'a State,
    pub key: &'a str,
    pub node: &'a mut Node,
    pub(crate) selection: Option<Selection>,
    pub(crate) geometry: Option<(Rc<ShapedText>, Vec2)>,
}
impl AccessCtx<'_> {
    /// Describe a selectable text input. The runtime maps UTF-8 offsets to
    /// text runs and grapheme indices when talking to a screen reader.
    pub fn text_input(&mut self, value: &str, selection: Selection, read_only: bool) {
        self.node.set_value(value);
        self.selection = Some(selection);
        self.node.add_action(Action::SetTextSelection);
        if read_only {
            self.node.set_read_only();
        } else {
            self.node.add_action(Action::SetValue);
            self.node.add_action(Action::ReplaceSelectedText);
        }
    }
}

pub type Semantics = Rc<dyn Fn(&mut AccessCtx<'_>)>;

impl Element {
    /// Override an element's inferred accessibility role.
    pub fn role(self, role: Role) -> Self {
        self.accessible(move |a| a.node.set_role(role))
    }
    /// Extend this element's semantics without replacing existing bindings.
    /// Do not change children or identity in the callback.
    pub fn accessible(mut self, describe: impl Fn(&mut AccessCtx<'_>) + 'static) -> Self {
        self.semantics = Some(match self.semantics.take() {
            Some(previous) => Rc::new(move |ctx| {
                previous(ctx);
                describe(ctx)
            }),
            None => Rc::new(describe),
        });
        self
    }
    /// Label a toggle whose state is held by a signal.
    pub fn checked(self, checked: crate::Signal<bool>) -> Self {
        // Subscribe at the element level. A semantic change needs a frame,
        // even when there is no visible check mark, but no view rebuild.
        let watch = checked.clone();
        self.bind(move |_| {
            watch.get();
        })
        .accessible(move |a| a.node.set_toggled(checked.peek().into()))
    }
}
