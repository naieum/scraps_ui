use super::*;
use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mouse};
pub(super) type Pos = (u16, u16);
pub(super) type Selection = Option<(Pos, Pos)>;
pub fn encode_key(key: &Key, m: Modifiers, application: bool) -> Option<Vec<u8>> {
    let modifier =
        1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl) + 8 * u8::from(m.meta);
    let suffix = if modifier == 1 {
        String::new()
    } else {
        format!(";{modifier}")
    };
    let arrow = |ch| {
        if modifier != 1 {
            format!("\x1b[1{suffix}{ch}")
        } else if application {
            format!("\x1bO{ch}")
        } else {
            format!("\x1b[{ch}")
        }
    };
    Some(
        match key {
            Key::Char(s) if m.ctrl && s.len() == 1 && s.is_ascii() => {
                let k = s.as_bytes()[0].to_ascii_uppercase();
                return Some(vec![if k == b'?' {
                    127
                } else if k == b' ' {
                    0
                } else if (64..=95).contains(&k) {
                    k - 64
                } else {
                    return None;
                }]);
            }
            Key::Space if m.ctrl => return Some(vec![0]),
            Key::Enter => "\r".into(),
            Key::Escape => "\x1b".into(),
            Key::Backspace => "\x7f".into(),
            Key::Tab => if m.shift { "\x1b[Z" } else { "\t" }.into(),
            Key::Up => arrow('A'),
            Key::Down => arrow('B'),
            Key::Right => arrow('C'),
            Key::Left => arrow('D'),
            Key::Home => arrow('H'),
            Key::End => arrow('F'),
            Key::Insert | Key::Delete | Key::PageUp | Key::PageDown => {
                let n = match key {
                    Key::Insert => 2,
                    Key::Delete => 3,
                    Key::PageUp => 5,
                    _ => 6,
                };
                format!("\x1b[{n}{suffix}~")
            }
            Key::F(n @ 1..=4) => {
                let ch = char::from(b'P' + *n - 1);
                if modifier == 1 {
                    format!("\x1bO{ch}")
                } else {
                    format!("\x1b[1{suffix}{ch}")
                }
            }
            Key::F(n @ 5..=12) => {
                let k = [15, 17, 18, 19, 20, 21, 23, 24][(*n - 5) as usize];
                format!("\x1b[{k}{suffix}~")
            }
            _ => return None,
        }
        .into_bytes(),
    )
}
fn mouse(
    mode: Mouse,
    encoding: Encoding,
    m: Modifiers,
    event: &Event,
    pos: Pos,
    p: &Props,
) -> Option<Vec<u8>> {
    if m.shift || mode == Mouse::None || !p.boolean("mouse") {
        return None;
    }
    let (mut key, up) = match event {
        Event::Down(b) | Event::Up(b) if p.boolean("clicks") => {
            let up = matches!(event, Event::Up(_));
            if up && mode == Mouse::Press {
                return None;
            }
            let btn = match b {
                Button::Primary => 0,
                Button::Middle => 1,
                Button::Secondary => 2,
                _ => return None,
            };
            (btn, up)
        }
        Event::Wheel(d) if p.boolean("scroll") => (if d.y < 0. { 64 } else { 65 }, false),
        Event::Move if mode == Mouse::AnyMotion && p.boolean("motion") => (35, false),
        Event::Drag { .. }
            if matches!(mode, Mouse::ButtonMotion | Mouse::AnyMotion) && p.boolean("motion") =>
        {
            (32, false)
        }
        _ => return None,
    };
    if up && encoding != Encoding::Sgr {
        key = 3;
    }
    key |= u8::from(m.alt) * 8 + u8::from(m.ctrl) * 16;
    let (r, c) = (pos.0 + 1, pos.1 + 1);
    Some(match encoding {
        Encoding::Sgr => format!("\x1b[<{key};{c};{r}{}", if up { 'm' } else { 'M' }).into_bytes(),
        Encoding::Default => vec![
            27,
            91,
            77,
            key + 32,
            c.min(223) as u8 + 32,
            r.min(223) as u8 + 32,
        ],
        Encoding::Utf8 => format!(
            "\x1b[M{}{}{}",
            char::from(key + 32),
            char::from_u32((c + 32) as u32)?,
            char::from_u32((r + 32) as u32)?
        )
        .into_bytes(),
    })
}
fn selected(term: &Terminal, s: Selection) -> String {
    if let Some((a, b)) = s
        && a != b
    {
        let ((r1, c1), (r2, c2)) = (a.min(b), a.max(b));
        return term.screen(|v| v.contents_between(r1, c1, r2, c2 + 1));
    }
    String::new()
}
pub(super) fn handle(term: &Terminal, p: &Props, c: &mut EventCtx<'_>, e: &Event) {
    let m = c.modifiers;
    let selection = c.state.signal("term-selection", Selection::None);
    let preedit = c.state.signal("term-composition", String::new());
    if p.boolean("keyboard") {
        let shortcut = m.meta || m.ctrl && m.shift;
        match e {
            Event::KeyDown(Key::Char(s)) if shortcut && s.eq_ignore_ascii_case("v") => {
                c.request(Request::Paste);
                c.stop();
                return;
            }
            Event::KeyDown(Key::Char(s)) if shortcut && s.eq_ignore_ascii_case("c") => {
                let s = selected(term, selection.peek());
                if !s.is_empty() {
                    c.copy(s);
                }
                c.stop();
                return;
            }
            Event::KeyDown(k) => {
                if let Some(bytes) =
                    encode_key(k, m, term.screen(vt100::Screen::application_cursor))
                {
                    let _ = term.send(bytes);
                    selection.set(None);
                    c.stop();
                }
                return;
            }
            Event::Text(s) | Event::Commit(s) => {
                let _ = term.send(s);
                preedit.set(String::new());
                selection.set(None);
                c.stop();
                return;
            }
            Event::Preedit(s, _) if p.boolean("ime_enabled") => {
                preedit.set(s.clone());
                c.stop();
                return;
            }
            Event::Paste(s) => {
                let _ = term.paste(s);
                c.stop();
                return;
            }
            _ => (),
        }
    }
    if !p.boolean("pointer") {
        return;
    }
    let cell = c.state.signal("term-metrics", vec2(8., 16.)).peek();
    let local = (c.local - c.content.origin()) / cell;
    let (cols, rows) = term.size();
    let pos = (
        (local.y as u16).min(rows - 1),
        (local.x as u16).min(cols - 1),
    );
    let (mode, encoding) = term.screen(|s| (s.mouse_protocol_mode(), s.mouse_protocol_encoding()));
    if let Some(bytes) = mouse(mode, encoding, m, e, pos, p) {
        let _ = term.send(bytes);
        c.stop();
        return;
    }
    match e {
        Event::Wheel(d) if p.boolean("scroll") => {
            let lines = (d.y / cell.y).abs().ceil() as isize;
            let current = term.screen(vt100::Screen::scrollback);
            term.scroll_to(current.saturating_add_signed(if d.y < 0. { lines } else { -lines }));
            selection.set(None);
            c.stop();
        }
        Event::Down(Button::Primary) if p.boolean("selection") => selection.set(Some((pos, pos))),
        Event::Drag { .. } if p.boolean("selection") => {
            if let Some((start, _)) = selection.peek() {
                selection.set(Some((start, pos)));
            }
        }
        Event::DoubleClick if p.boolean("selection") => {
            selection.set(Some(((pos.0, 0), (pos.0, cols - 1))))
        }
        Event::Up(Button::Primary) if p.boolean("copy_on_select") => {
            let s = selected(term, selection.peek());
            if !s.is_empty() {
                c.copy(s);
            }
        }
        _ => (),
    }
}
