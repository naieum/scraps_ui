use anyhow::Result;
use scraps_ui::{TextSystem, prelude::*};

const TEXT: &str = r#"---
team: Rust
---

# Quick start

A **Bold _Å_** and [link](https://example.org) with :sparkles:.

> [!TIP]
> Callout

- [x] test
- [ ] improve

| flag | type |
| --- | ---: |
| debug | bool |

```rs
let x = 3;
```

## Math

$$\frac{1}{2} + \pi^2$$

## Math
More [^1].

[^1]: data"#;
#[test]
fn parses_renders_and_scrolls() -> Result<()> {
    let doc = Markdown::with_props(
        TEXT,
        Props::new()
            .set("toc", true)
            .set("key", "sample")
            .set("scroll", true)
            .set("search_query", "bold"),
    )?;
    assert_eq!(
        doc.headings.iter().map(|h| &*h.id).collect::<Vec<_>>(),
        ["quick-start", "math", "math-1"]
    );
    assert_eq!(&doc.source[doc.matches()[0].clone()], "Bold");
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| doc.element(ui),
        TextSystem::new(false),
    );
    rt.frame(vec2(530., 300.), 1., 0.)?;
    let tree = rt.inspect_tree();
    for tag in [
        "code_block",
        "table",
        "blockquote",
        "list",
        "footnote",
        "properties",
        "math",
        "outline",
    ] {
        assert!(
            tree.iter().any(|n| n.tag == tag && n.rect.h > 0.),
            "missing {tag}"
        );
    }
    let last = "markdown/sample/math-1";
    let start = rt.bounds(last).unwrap();
    assert!(rt.reveal(last));
    rt.frame(vec2(530., 300.), 1., 0.25)?;
    assert!(rt.bounds(last).unwrap().y < start.y);
    Ok(())
}
#[test]
fn enforces_limits_and_declines_implicit_external_images() -> Result<()> {
    assert!(Markdown::with_props("> > > hello", Props::new().set("max_depth", 2)).is_err());
    let doc = Markdown::parse("![test](https://example.org/test.png)")?
        .images(|_| panic!("unexpected request"));
    let _ = doc.element(&Ui::default());
    Ok(())
}

#[test]
fn extended_markdown_and_utf8_transactions() -> Result<()> {
    let src = "---\nowner: Zoë\nstars: 18\nopen: true\n---\n\n::: note Résumé\nInside ==this== #notes/rust %%omit%%\n:::\n\nRésumé ^card\n\nText ^[extra info] me@example.org\n";
    let doc = Markdown::parse(src)?;
    let p = doc.properties();
    assert_eq!(p.len(), 3, "{p:?}");
    assert_eq!(p[0].value, "Zoë");
    assert_eq!(p[1].value, 18);
    assert_eq!(p[2].value, true);
    assert_eq!(doc.tags(), vec!["notes/rust"]);
    let mut value = src.to_owned();
    let edit = doc.edit(p[0].range.clone(), "Rust")?;
    edit.apply(&mut value)?;
    assert!(value.contains("owner: Rust\n"));
    assert!(edit.apply(&mut value).is_err());
    edit.inverse().apply(&mut value)?;
    assert_eq!(value, src);
    assert!(doc.split_at(src.find('ë').unwrap() + 1).is_err());
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| doc.element(ui),
        TextSystem::new(false),
    );
    rt.frame(vec2(640., 640.), 1., 0.)?;
    let tree = rt.inspect_tree();
    for tag in ["container", "backref", "footnote", "footnotes"] {
        assert!(tree.iter().any(|n| n.tag == tag), "missing {tag}");
    }
    assert!(tree.iter().any(|n| n.key.ends_with("/card")));
    assert!(
        !tree
            .iter()
            .any(|n| n.text.as_ref().is_some_and(|s| s.contains("omit")))
    );
    assert!(tree.iter().any(|n| {
        rt.element(&n.key)
            .and_then(|e| e.text.as_ref())
            .is_some_and(|t| {
                t.spans
                    .iter()
                    .any(|s| s.link.as_deref() == Some("mailto:me@example.org"))
            })
    }));
    Ok(())
}
#[test]
fn edits_only_active_block_and_escapes() -> Result<()> {
    let source = Signal::new("# Heading\n\nmiddle\n\nLast line.".to_owned());
    let host = source.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| block_editor(ui, host.clone(), Props::new().set("key", "story")).unwrap(),
        TextSystem::new(false),
    );
    let frame = |r: &mut Runtime, t| r.frame(vec2(640., 480.), 1., t);
    frame(&mut rt, 0.)?;
    assert!(rt.click_key("markdown/story/$block-1"));
    frame(&mut rt, 0.1)?;
    assert_eq!(rt.focused(), Some("story/active"));
    rt.handle(Input::shortcut(
        Key::Char("a".into()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    rt.handle(Input::Text("意".into()));
    frame(&mut rt, 0.2)?;
    rt.handle(Input::Text("味".into()));
    frame(&mut rt, 0.3)?;
    assert_eq!(source.peek(), "# Heading\n\n意味\n\nLast line.");
    rt.handle(Input::key(Key::Escape));
    frame(&mut rt, 0.4)?;
    assert!(rt.bounds("story/active").is_none());
    assert!(
        rt.inspect_tree()
            .iter()
            .any(|n| n.text.as_deref() == Some("意味"))
    );
    assert!(rt.bounds("markdown/story/heading").is_some());
    Ok(())
}
#[test]
fn long_markdown_virtualizes_and_reveals() -> Result<()> {
    let source = (0..1200)
        .map(|i| format!("# Item {i}\n\nparagraph **{i}**\n\n"))
        .collect::<String>();
    let doc = Markdown::with_props(
        source,
        Props::new()
            .set("key", "doc")
            .set("virtualize", true)
            .set("virtual_overscan", 120),
    )?;
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| doc.element(ui),
        TextSystem::new(false),
    );
    rt.frame(vec2(480., 320.), 1., 0.)?;
    assert!(rt.stats.nodes < 160);
    assert!(rt.reveal("markdown/doc/item-978"));
    for i in 1..=5 {
        rt.frame(vec2(480., 320.), 1., i as f64 / 20.)?;
    }
    let r = rt.bounds("markdown/doc/item-978").unwrap();
    assert!(r.y.abs() < 0.5, "{r:?}");
    assert!(rt.stats.nodes < 160);
    assert!(!rt.needs_frame(0.4));
    Ok(())
}

#[test]
fn duplicates_and_bom_preserve_anchor_and_edit_ranges() -> Result<()> {
    let src =
        "\u{feff}---\r\nname: Résumé\r\n---\r\n\r\n# A\r\n# A-1\r\n# A\r\n\r\n# !\r\n\r\nbody ^a";
    let document = Markdown::with_props(
        src,
        Props::new()
            .set("frontmatter", true)
            .set("block_ids", true)
            .set("key", "bom"),
    )?;
    let props = document.properties();
    assert_eq!(props.len(), 1);
    assert_eq!(&src[props[0].range.clone()], "Résumé");
    assert_eq!(
        document.headings.iter().map(|h| &*h.id).collect::<Vec<_>>(),
        ["a", "a-1", "a-2", "section"]
    );
    assert!(
        document
            .headings
            .iter()
            .all(|h| src[h.range.clone()].starts_with('#'))
    );
    assert_eq!(document.blocks.last().unwrap().id.as_deref(), Some("a-3"));
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| document.element(ui),
        TextSystem::new(false),
    );
    rt.frame(vec2(420., 480.), 1., 0.)?;
    for name in ["a", "a-1", "a-2", "a-3", "section"] {
        assert!(
            rt.bounds(&format!("markdown/bom/{name}")).is_some(),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn typed_markdown_editing_uses_retained_source() -> Result<()> {
    let md = Markdown::with_props("old", Props::new().set("key", "typed").set("editing", true))?;
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| md.element(ui),
        TextSystem::new(false),
    );
    let frame = |r: &mut Runtime, t| r.frame(vec2(360., 220.), 1., t);
    frame(&mut rt, 0.)?;
    assert!(rt.click_key("markdown/typed/$block-0"));
    frame(&mut rt, 0.1)?;
    assert_eq!(rt.focused(), Some("typed/active"));
    rt.handle(Input::shortcut(
        Key::Char("a".into()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    rt.handle(Input::Text("new 🦀".into()));
    frame(&mut rt, 0.2)?;
    let stored = rt.ui.state.get::<String>("markdown/typed/source").unwrap();
    assert_eq!(stored.peek(), "new 🦀");
    stored.set("changed outside".into());
    frame(&mut rt, 0.3)?;
    assert!(rt.bounds("typed/active").is_none());
    assert!(
        rt.inspect_tree()
            .iter()
            .any(|n| n.text.as_deref() == Some("changed outside"))
    );
    Ok(())
}
