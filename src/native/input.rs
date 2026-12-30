use super::*;
fn key_id(key: &Key) -> i32 {
    match key {
        Key::Char(s) => s
            .chars()
            .next()
            .map_or(-1, |c| c.to_ascii_uppercase() as i32),
        Key::Space => 32,
        Key::Escape => 256,
        Key::Enter => 257,
        Key::Tab => 258,
        Key::Backspace => 259,
        Key::Insert => 260,
        Key::Delete => 261,
        Key::Right => 262,
        Key::Left => 263,
        Key::Down => 264,
        Key::Up => 265,
        Key::PageUp => 266,
        Key::PageDown => 267,
        Key::Home => 268,
        Key::End => 269,
        Key::F(n) => 289 + i32::from(*n),
        _ => -1,
    }
}
impl Instance {
    pub(super) fn event(&self, c: &mut EventCtx<'_>, event: &Event) -> Result<()> {
        let m = c.modifiers;
        let modifiers = u32::from(m.shift)
            | u32::from(m.ctrl) << 1
            | u32::from(m.alt) << 2
            | u32::from(m.meta) << 3;
        let api = &self.api;
        macro_rules! send {
            ($callback:expr,$data:expr) => {
                if let Some(f) = $callback {
                    let mut data = $data;
                    data.struct_size = std::mem::size_of_val(&data) as u32;
                    data.api_version = VERSION;
                    // SAFETY: all event buffers live until the serial callback returns.
                    check(unsafe { f(self.raw, &data) }, &[])?;
                } else {
                    return Ok(());
                }
            };
        }
        match event {
            Event::Move | Event::Enter | Event::Drag { .. } | Event::Down(_) | Event::Up(_) => {
                let mut data = bamboo_native_pointer_event {
                    x: c.local.x,
                    y: c.local.y,
                    modifiers,
                    buttons: self.buttons.get(),
                    ..Default::default()
                };
                if let Event::Down(b) | Event::Up(b) = event {
                    data.button = match b {
                        Button::Primary => 0,
                        Button::Secondary => 1,
                        Button::Middle => 2,
                        Button::Other(id) => u32::from(*id).min(31),
                    };
                    data.action = u32::from(matches!(event, Event::Down(_)));
                    if data.action == 1 {
                        data.buttons |= 1 << data.button;
                    } else {
                        data.buttons &= !(1 << data.button);
                    }
                    self.buttons.set(data.buttons);
                    send!(api.pointer_button, data);
                } else {
                    send!(api.pointer_move, data);
                }
            }
            Event::Wheel(v) => {
                send!(
                    api.wheel,
                    bamboo_native_wheel_event {
                        dx: v.x,
                        dy: v.y,
                        modifiers,
                        ..Default::default()
                    }
                );
                c.stop();
            }
            Event::KeyUp(key) | Event::KeyDown(key) => {
                let action = if matches!(event, Event::KeyUp(_)) {
                    0
                } else if c.repeat {
                    2
                } else {
                    1
                };
                send!(
                    api.key,
                    bamboo_native_key_event {
                        key: key_id(key),
                        action,
                        modifiers: modifiers as i32,
                        ..Default::default()
                    }
                );
                if *key != Key::Tab {
                    c.stop();
                }
            }
            Event::Preedit(s, _) | Event::Commit(s) | Event::Paste(s) => {
                let cursor = if let Event::Preedit(_, Some((i, _))) = event {
                    *i as u32
                } else {
                    0
                };
                let callback = if matches!(event, Event::Preedit(..)) {
                    api.ime_preedit
                } else {
                    api.ime_commit
                };
                send!(
                    callback,
                    bamboo_native_ime_event {
                        text: s.as_ptr().cast(),
                        text_length: s.len().try_into()?,
                        cursor,
                        ..Default::default()
                    }
                );
            }
            Event::Text(s) => {
                for ch in s.chars() {
                    send!(
                        api.char_input,
                        bamboo_native_char_event {
                            codepoint: ch as u32,
                            ..Default::default()
                        }
                    );
                }
            }
            Event::Focus | Event::Blur => {
                if *event == Event::Blur {
                    self.buttons.set(0);
                }
                send!(
                    api.focus_changed,
                    bamboo_native_focus_event {
                        focused: u32::from(*event == Event::Focus),
                        ..Default::default()
                    }
                );
            }
            Event::Cancel => self.buttons.set(0),
            _ => return Ok(()),
        }
        self.notice.notify(true);
        Ok(())
    }
}
