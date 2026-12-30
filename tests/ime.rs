use anyhow::Result;
use scraps_ui::{
    EditBuffer, ImeConfig, Selection, TextSystem,
    ime::{FakeIme, Surrounding},
    prelude::*,
};
use std::{cell::RefCell, rc::Rc};
#[test]
fn config_is_strict_and_overrides_are_transactional() -> Result<()> {
    let mut c = ImeConfig::parse(
        r#"{"ime":{"backend":"fake","preedit":{"visible":false},"ibus":{"client_name":"Draft"}}}"#,
    )?;
    assert_eq!(c.ibus.client_name, "Draft");
    assert!(!c.preedit.visible);
    assert!(c.preedit.underline);
    c.apply_overrides(|k| match k {
        "SCRAPS_UI_IME_PREEDIT_VISIBLE" => Some("on".into()),
        "SCRAPS_UI_IME_MAX_SURROUNDING_CHARS" => Some("22".into()),
        _ => None,
    })?;
    assert_eq!(c.max_surrounding_chars, 22);
    assert!(c.preedit.visible);
    let old = c.clone();
    assert!(
        c.apply_overrides(|k| (k == "SCRAPS_UI_IME_IBUS_CALL_TIMEOUT_MS").then(|| "0".into()))
            .is_err()
    );
    assert_eq!(c, old);
    for bad in [
        r#"{"preedit":{"visible":1}}"#,
        r#"{"backend":"3 bad"}"#,
        r#"{"auto_order":["auto"]}"#,
        r#"{"ibus":{"object_path":"bad"}}"#,
        r#"{"extra":0}"#,
        r#"{"enabled":null}"#,
    ] {
        assert!(ImeConfig::parse(bad).is_err(), "{bad}");
    }
    Ok(())
}
#[test]
fn unicode_context_never_splits_a_scalar() {
    let text = "a🌱bc中여Hello";
    for limit in 1..12 {
        for caret in 0..text.len() + 2 {
            let v = Surrounding::new(
                text,
                Selection {
                    anchor: text.len(),
                    caret,
                },
                limit,
            );
            assert!(v.text.chars().count() <= limit);
            assert!(
                v.text.is_char_boundary(v.selection.caret)
                    && v.text.is_char_boundary(v.selection.anchor)
            );
            assert_eq!(
                v.start_byte + v.selection.caret,
                text.floor_char_boundary(caret.min(text.len()))
            );
        }
    }
}
#[test]
fn backend_tracks_focus_and_commits_a_composition_once() -> Result<()> {
    let value = Signal::new("a🌳é".to_string());
    let s = value.clone();
    let fake = Rc::new(RefCell::new(FakeIme::default()));
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| {
            col()
                .child(input(s.clone(), "").autofocus().key("field"))
                .child(
                    input(Signal::default(), "")
                        .ime_enabled(false)
                        .key("no-ime"),
                )
                .child(button("Go").key("button"))
        },
        TextSystem::new(false),
    );
    rt.ime.attach(fake.clone());
    let frame = |rt: &mut Runtime, t| rt.frame(vec2(500., 320.), 1., t);
    frame(&mut rt, 0.)?;
    assert!(fake.borrow().focused);
    assert!(!rt.ime.native_enabled());
    rt.handle(Input::key(Key::End));
    fake.borrow_mut()
        .events
        .push_back(Input::Preedit("日本".into(), Some((0, 3))));
    frame(&mut rt, 0.1)?;
    assert_eq!(value.peek(), "a🌳é");
    assert_eq!(fake.borrow().surrounding, "a🌳é");
    assert_eq!(fake.borrow().selection.caret, 7);
    assert!(fake.borrow().cursor.h > 0.);
    rt.handle(Input::key(Key::Escape));
    frame(&mut rt, 0.2)?;
    assert_eq!(value.peek(), "a🌳é");
    fake.borrow_mut().events.extend([
        Input::Preedit("日本".into(), None),
        Input::Commit("日本".into()),
    ]);
    frame(&mut rt, 0.3)?;
    assert_eq!(value.peek(), "a🌳é日本");
    fake.borrow_mut()
        .events
        .push_back(Input::DeleteSurrounding(-3, 2));
    frame(&mut rt, 0.4)?;
    assert_eq!(value.peek(), "a🌳本");
    for expected in ["a🌳é日本", "a🌳é"] {
        rt.handle(Input::shortcut(
            Key::Char("z".into()),
            Modifiers {
                ctrl: true,
                ..Default::default()
            },
        ));
        assert_eq!(value.peek(), expected);
    }
    rt.focus("no-ime");
    assert!(!fake.borrow().focused);
    rt.focus("field");
    assert!(fake.borrow().focused);
    rt.focus("button");
    assert!(!fake.borrow().focused);
    Ok(())
}
#[test]
fn block_indentation_restores_reversed_selection() {
    let mut b = EditBuffer::new("é\none\n文\nend");
    b.select(11, 3);
    let before = b.selection();
    b.indent(false, 2);
    assert_eq!(b.text(), "é\n  one\n  文\nend");
    let indented = b.selection();
    assert!(indented.anchor > indented.caret);
    assert!(b.undo());
    assert_eq!(b.selection(), before);
    assert!(b.redo());
    assert_eq!(b.selection(), indented);
    b.indent(true, 2);
    assert_eq!(b.text(), "é\none\n文\nend");
}
