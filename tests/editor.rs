use anyhow::Result;
use scraps_ui::{
    TextSystem,
    editor::minimap::{MapGeometry, segments},
    prelude::*,
};

#[test]
fn map_geometry_round_trips_long_and_short_documents() {
    let r = Rect::new(200., 0., 60., 230.);
    for max in [0., 50., 360., 2000., 1000000.] {
        for fraction in [0., 0.06, 0.5, 0.86, 1.] {
            let m = MapGeometry::new(&Props::new(), r, 210., 18., max * fraction, max);
            let anchor = m.viewport.h * 0.8;
            let err = (m.scroll_for(m.viewport.y + anchor, anchor) - max * fraction).abs();
            assert!(err < 0.001 + max * 1e-6, "{err} for {m:?}");
            assert!(m.viewport.y >= r.y && m.viewport.bottom() <= r.bottom());
            assert!(
                (m.viewport.y - m.origin.y - max * fraction * m.line_height / 18.).abs() < 0.02
            );
            assert_eq!(m.scroll_for(-100., anchor), 0.);
            assert_eq!(m.scroll_for(540., anchor), max);
        }
    }
}

#[test]
fn map_spans_respect_utf8_offsets_tab_stops_and_budget() {
    let line = "let\t界 = 1; // a";
    let mut text = Text::new(format!("🙂\n{line}"));
    let offset = text.value.find("let").unwrap();
    for (part, color) in [
        ("let", 0x459ffe),
        ("界", 0xdeaaff),
        ("1", 0x4ddf99),
        ("// a", 0x858585),
    ] {
        let i = text.value.find(part).unwrap();
        text.spans
            .push(Span::new(i..i + part.len()).color(rgb(color)));
    }
    let p = Props::new()
        .set("minimap_keyword_color", "#bb55ff")
        .set("minimap_tab_columns", 8);
    let spans = segments(&p, Theme::dark(), &text, offset, line, 80);
    assert_eq!(
        (spans[0].column, spans[0].end, spans[0].color),
        (0, 3, rgb(0xbb55ff))
    );
    assert_eq!(
        (spans[1].column, spans[1].end, spans[1].color),
        (8, 9, rgb(0xdeaaff))
    );
    assert_eq!(spans.last().unwrap().color, rgb(0x858585));
    assert_eq!(segments(&p, Theme::dark(), &text, offset, line, 8).len(), 1);
    let p = p.set("minimap_max_segments_per_line", 2);
    assert_eq!(
        segments(&p, Theme::dark(), &text, offset, line, 80).len(),
        2
    );
}

#[test]
fn dragging_map_and_scrolling_leave_caret_alone() -> Result<()> {
    let source = (0..180)
        .map(|i| format!("let n{i} = {i};\n"))
        .collect::<String>();
    let editor = Editor::code(Signal::new(source), "rust");
    let view = editor.viewport.clone();
    let cursor = editor.cursor.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| col().child(editor.clone().element().key("code")),
        TextSystem::new(false),
    );
    let size = vec2(610., 260.);
    rt.frame(size, 1., 0.)?;
    let map = view.get().minimap.unwrap();
    assert!(map.maximum > 3000.);
    let at = map.viewport.center();
    rt.handle(Input::Pointer(at));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(at + vec2(0., map.travel * 0.8)));
    rt.handle(Input::Mouse(Button::Primary, false));
    rt.frame(size, 1., 0.2)?;
    let moved = view.get().offset.y;
    assert!((moved - map.maximum * 0.8).abs() < 1.);
    rt.handle(Input::Wheel(vec2(0., -1.)));
    rt.frame(size, 1., 0.25)?;
    assert!((moved - view.get().offset.y - 63.).abs() < 1.);
    rt.handle(Input::Wheel(vec2(8., 0.)));
    rt.frame(size, 1., 0.28)?;
    assert!((moved - view.get().offset.y - 63.).abs() < 1.);
    assert_eq!(cursor.get().offset, 0);
    rt.handle(Input::key(Key::Right));
    rt.frame(size, 1., 0.3)?;
    assert_eq!(view.get().offset.y, 0.);
    assert_eq!(cursor.get().offset, 1);
    rt.frame(vec2(220., 260.), 1., 0.4)?;
    assert!(view.get().minimap.is_none());
    Ok(())
}

#[test]
fn moving_an_editor_preserves_document_history_but_not_live_composition() -> Result<()> {
    use scraps_ui::editor::Mode;
    let session = EditorSession::default();
    let draft = Signal::new("Original".to_owned());
    let mount = || -> Result<_> {
        let editor = Editor::new(draft.clone(), Mode::Multiline);
        let cursor = editor.cursor.clone();
        let viewport = editor.viewport.clone();
        let saved = session.clone();
        let mut runtime = Runtime::with_text(
            Theme::default(),
            move |_| {
                editor
                    .clone()
                    .element_with_session(saved.clone())
                    .key("doc")
                    .size(320., 140.)
            },
            TextSystem::new(false),
        );
        runtime.frame(vec2(320., 140.), 1., 0.)?;
        Ok((runtime, cursor, viewport))
    };
    let command = |s: &str| {
        Input::shortcut(
            Key::Char(s.into()),
            Modifiers {
                ctrl: true,
                ..Default::default()
            },
        )
    };
    let (mut first, cursor, viewport) = mount()?;
    assert!(first.focus("doc"));
    first.handle(command("a"));
    let text = "An edited line\n".repeat(25) + "last🦀";
    first.handle(Input::Text(text.clone()));
    first.handle(Input::shortcut(
        Key::Left,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    ));
    first.handle(Input::Preedit("未".into(), None));
    first.frame(vec2(320., 140.), 1., 0.1)?;
    let selection = cursor.get().selection;
    assert_eq!(&text[selection.range()], "🦀");
    let offset = viewport.get().offset.y;
    assert!(offset > 0.);
    drop(first);

    let (mut second, here, moved) = mount()?;
    assert_eq!(second.focused(), None);
    assert_eq!(here.get().selection, selection);
    assert_eq!(moved.get().offset.y, offset);
    assert!(second.focus("doc"));
    // If preedit were carried between windows this key would be suppressed.
    second.handle(Input::Text("!".into()));
    assert_eq!(draft.get(), text.replace('🦀', "!"));
    second.handle(command("z"));
    assert_eq!(draft.get(), text);
    second.handle(command("z"));
    assert_eq!(draft.get(), "Original");
    second.handle(command("y"));
    assert_eq!(draft.get(), text);
    Ok(())
}
