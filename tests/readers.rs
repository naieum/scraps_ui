use scraps_ui::{Result, Selection, TextSystem, prelude::*};

#[test]
fn styled_runs_and_grapheme_navigation_survive_a_rebuild() -> Result<()> {
    let mut text = RichText::new("a").bold("👩‍💻").italic("β").link(
        " guide",
        "https://example.org",
        rgb(0x2288aa),
    );
    text.apply(1..14, |s| s.underline = true)?;
    let spans = &text.as_text().spans;
    assert!(spans.windows(2).all(|v| v[0].range.end <= v[1].range.start));
    assert_eq!(spans[0].weight, Some(700));
    assert!(spans[0].underline && spans[1].italic && spans[1].underline);
    assert!(text.apply(3..12, |s| s.italic = true).is_err());
    let display = text.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| display.element().key("title"),
        TextSystem::new(false),
    );
    rt.frame(vec2(400., 80.), 1., 0.)?;
    assert!(rt.focus("title"));
    rt.handle(Input::key(Key::Right));
    rt.handle(Input::shortcut(
        Key::Right,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    ));
    rt.request_build();
    rt.frame(vec2(400., 80.), 1., 0.25)?;
    rt.handle(Input::shortcut(
        Key::Char("c".into()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    assert_eq!(rt.requests(), [Request::Copy("👩‍💻".into())]);
    assert_eq!(text.selected_text(), "👩‍💻");
    text.select(Selection {
        anchor: 15,
        caret: 15,
    })?;
    rt.handle(Input::key(Key::Enter));
    assert_eq!(
        rt.requests(),
        [Request::OpenLink("https://example.org".into())]
    );
    Ok(())
}

#[test]
fn line_numbers_inline_changes_and_jump_to_offscreen_hunk() -> Result<()> {
    let before = format!(
        "start\nchanged only one word\n{}end\n",
        "same\n".repeat(300)
    );
    let after = format!(
        "start\nchanged only two word\n{}new end",
        "same\n".repeat(300)
    );
    let diff = DiffView::new("review", &before, &after);
    assert_eq!(
        (diff.additions(), diff.deletions(), diff.change_count()),
        (2, 2, 2)
    );
    assert_eq!((diff.lines()[1].old, diff.lines()[1].new), (Some(2), None));
    assert_eq!(diff.lines()[2].kind, DiffKind::Inserted);
    assert!(
        diff.lines()[2]
            .changed
            .iter()
            .any(|r| diff.lines()[2].text[r.clone()].contains("two"))
    );
    assert!(diff.lines().last().unwrap().missing_newline);
    let d = diff.clone();
    let mut rt = Runtime::with_text(
        Theme::light(),
        move |ui| d.element(ui),
        TextSystem::new(false),
    );
    rt.frame(vec2(740., 410.), 1., 0.)?;
    assert!(rt.click_key("review/mode/Split"));
    rt.frame(vec2(740., 410.), 1., 0.25)?;
    assert_eq!(diff.mode(), DiffMode::Split);
    assert!(rt.focus("review/body"));
    rt.handle(Input::key(Key::F(7)));
    rt.handle(Input::key(Key::F(7)));
    rt.frame(vec2(740., 410.), 1., 0.5)?;
    assert_eq!(diff.active_change(), Some(1));
    assert!(rt.bounds("review/line/302").is_some());
    assert!(rt.stats.nodes < 650);
    Ok(())
}

#[cfg(feature = "pdf")]
#[test]
fn real_pdf_pixels_zoom_and_coalesced_page_turns() -> Result<()> {
    let doc = PdfDocument::from_bytes(
        include_bytes!("../examples/desk/assets/field-notes.pdf").to_vec(),
    )?;
    assert_eq!(doc.page_count(), 2);
    assert!(PdfDocument::from_bytes(b"not a document".to_vec()).is_err());
    assert!(doc.render(1, f32::INFINITY).is_err());
    assert!(doc.render(2, 1.).is_err());
    let first = doc.render(0, 0.5)?;
    let second = doc.render(1, 0.5)?;
    assert_eq!((first.width(), first.height()), (240, 320));
    assert_ne!(first.pixels(), second.pixels());
    assert!(
        first
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 255)
    );
    assert!(
        first
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[0])
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 50
    );
    let reader = PdfViewer::new("book", doc);
    let display = reader.clone();
    let mut rt = Runtime::with_text(
        Theme::light(),
        move |ui| display.element(ui),
        TextSystem::new(false),
    );
    let size = vec2(516., 480.);
    rt.frame(size, 1., 0.)?;
    rt.frame(size, 1., 0.01)?;
    assert!(rt.focus("book"));
    rt.handle(Input::key(Key::PageDown));
    assert_eq!(reader.page(), 1);
    assert!(reader.go_to(5).is_err());
    for i in 0..6 {
        reader.go_to(i % 2)?;
        reader.set_zoom(1. - 0.1 * i as f32);
        rt.frame(size, 1., 0.1 + i as f64 * 0.01)?;
    }
    let start = std::time::Instant::now();
    loop {
        rt.frame(size, 1., 0.2 + start.elapsed().as_secs_f64())?;
        if reader
            .image()
            .as_ref()
            .is_some_and(|img| img.width() == 240)
        {
            break;
        }
        assert!(start.elapsed().as_secs() < 20, "PDF render timed out");
        std::thread::yield_now();
    }
    assert_eq!(reader.image().unwrap().pixels(), second.pixels());
    Ok(())
}

#[test]
fn diff_scroll_extent_covers_long_lines_even_when_they_leave_the_view() -> Result<()> {
    let original = format!(
        "{}\t東京\n{}end\n",
        "wide line ".repeat(50),
        "normal\n".repeat(300)
    );
    let diff = DiffView::new("code", &original, &format!("{original}last"));
    let d = diff.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| d.element(ui),
        TextSystem::new(false),
    );
    let size = vec2(225., 220.);
    rt.frame(size, 1., 0.)?;
    let unified = rt.bounds("code/line/0").unwrap().w;
    assert!(unified > 4000.);
    assert!(rt.bounds("code/next").unwrap().right() <= size.x);
    assert!(rt.scroll_to("code/body", vec2(1800., 2100.)));
    for i in 1..=3 {
        rt.frame(size, 1., i as f64)?;
    }
    assert!(rt.bounds("code/line/0").is_none());
    let line = rt.bounds("code/line/81").unwrap();
    assert_eq!(line.w, unified);
    assert_eq!(line.x, -1800.);
    diff.set_mode(DiffMode::Split);
    rt.frame(size, 1., 4.)?;
    assert!(rt.bounds("code/line/81").unwrap().w > unified * 1.8);
    Ok(())
}
