use super::*;
use winit::event::{Ime, MouseButton, MouseScrollDelta, TouchPhase};

/// Per-window input state for apps using their own winit event loop.
#[derive(Default)]
pub struct WindowInput {
    modifiers: Modifiers,
    touch: Option<u64>,
}
/// Result of forwarding one native window event.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventResponse {
    /// Reserve this input for the UI instead of also acting on it in the scene.
    pub consumed: bool,
    /// The UI may need a frame. Also respect [Runtime::next_frame] for animations.
    pub repaint: bool,
}
impl WindowInput {
    /// Forward a borrowed window event. Supply the window's current scale and
    /// the same monotonically increasing clock in seconds used for rendering.
    /// Window management, clipboard requests and redraws remain with the host.
    pub fn handle(
        &mut self,
        rt: &mut Runtime,
        event: &WindowEvent,
        scale: f64,
        time: f64,
    ) -> EventResponse {
        let scale = if scale.is_finite() && scale > 0. {
            scale
        } else {
            1.
        };
        let pointer = rt.wants_pointer_input() || rt.inspect;
        let keys = rt.wants_keyboard_input() || rt.inspect;
        let consumed = match event {
            WindowEvent::Focused(b) => {
                if !b {
                    *self = Self::default();
                }
                rt.handle_at(Input::Focused(*b), time);
                false
            }
            WindowEvent::CursorLeft { .. } => {
                rt.handle_at(Input::Leave, time);
                pointer
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(scale);
                rt.handle_at(Input::Pointer(vec2(p.x, p.y)), time);
                rt.wants_pointer_input() || rt.inspect
            }
            WindowEvent::MouseInput { button, state, .. } => {
                let b = match button {
                    MouseButton::Left => Button::Primary,
                    MouseButton::Right => Button::Secondary,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Back => Button::Other(4),
                    MouseButton::Forward => Button::Other(5),
                    MouseButton::Other(v) => Button::Other(*v),
                };
                rt.handle_at(Input::Mouse(b, *state == ElementState::Pressed), time);
                pointer || rt.wants_pointer_input()
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let d = match delta {
                    MouseScrollDelta::LineDelta(x, y) => vec2(*x, *y) * 36.,
                    MouseScrollDelta::PixelDelta(p) => {
                        let l = p.to_logical::<f32>(scale);
                        vec2(l.x, l.y)
                    }
                };
                rt.handle_at(Input::Wheel(-d), time);
                pointer
            }
            WindowEvent::Touch(t) => {
                if t.phase == TouchPhase::Started && self.touch.is_none() {
                    self.touch = Some(t.id);
                }
                if self.touch != Some(t.id) {
                    return EventResponse::default();
                }
                let p = t.location.to_logical::<f32>(scale);
                if t.phase != TouchPhase::Cancelled {
                    rt.handle_at(Input::Pointer(vec2(p.x, p.y)), time);
                }
                let reserve = pointer || rt.wants_pointer_input();
                match t.phase {
                    TouchPhase::Started => rt.handle_at(Input::Mouse(Button::Primary, true), time),
                    TouchPhase::Ended => {
                        rt.handle_at(Input::Mouse(Button::Primary, false), time);
                        rt.handle_at(Input::Leave, time);
                        self.touch = None;
                    }
                    TouchPhase::Cancelled => {
                        rt.cancel_pointer();
                        self.touch = None;
                    }
                    TouchPhase::Moved => (),
                }
                reserve
            }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.modifiers = Modifiers {
                    shift: s.shift_key(),
                    ctrl: s.control_key(),
                    alt: s.alt_key(),
                    meta: s.super_key(),
                };
                rt.handle_at(Input::Modifiers(self.modifiers), time);
                false
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let down = event.state == ElementState::Pressed;
                let key = translate_key(&event.logical_key);
                rt.handle_at(
                    Input::Key {
                        key,
                        down,
                        repeat: event.repeat,
                        modifiers: self.modifiers,
                    },
                    time,
                );
                let handled = rt.key_handled();
                if down
                    && !handled
                    && !self.modifiers.meta
                    && (!self.modifiers.ctrl || self.modifiers.alt)
                    && let Some(s) = &event.text
                    && !s.is_empty()
                    && !s.chars().any(char::is_control)
                {
                    rt.handle_at(Input::Text(s.to_string()), time);
                }
                keys || handled || rt.wants_keyboard_input()
            }
            WindowEvent::Ime(Ime::Preedit(s, r)) => {
                rt.handle_at(Input::Preedit(s.clone(), *r), time);
                keys
            }
            WindowEvent::Ime(Ime::Commit(s)) => {
                rt.handle_at(Input::Commit(s.clone()), time);
                keys
            }
            WindowEvent::Ime(Ime::Disabled) => {
                rt.handle_at(Input::Preedit(String::new(), None), time);
                keys
            }
            WindowEvent::DroppedFile(f) => {
                rt.handle_at(Input::Files(vec![f.clone()]), time);
                pointer
            }
            _ => return EventResponse::default(),
        };
        EventResponse {
            consumed,
            repaint: rt.needs_frame(time),
        }
    }
}
