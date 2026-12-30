use scraps_ui::{Result, TextSystem, document::Action, prelude::*};
use serde_json::json;
fn setup() -> Result<Designer> {
    let root = ViewNode::new("col")
        .key("root")
        .style("padding", "14px")
        .style("gap", "10px")
        .child(
            ViewNode::new("row")
                .key("head")
                .style("gap", "8px")
                .style("height", "48px")
                .child(
                    ViewNode::new("text")
                        .key("label")
                        .prop("value", "Explore")
                        .prop("size", 18),
                )
                .child(ViewNode::new("button").key("go").prop("value", "Go").click(
                    Action::Increment {
                        key: "hits".into(),
                        by: 1.,
                    },
                )),
        )
        .child(ViewNode::new("text").key("status").bind("value", "name"))
        .child(
            ViewNode::new("col")
                .key("body")
                .style("min-height", "125px")
                .style("background", "$surface"),
        )
        .child(ViewNode::new("text").prop("value", "End"));
    Designer::new(
        "case",
        Document {
            root,
            state: [("name".into(), json!("Misty")), ("hits".into(), json!(0))].into(),
            ..Default::default()
        },
        Theme::light(),
    )
}
#[test]
fn project_editing_validates_before_commit_and_undoes() -> Result<()> {
    let d = setup()?;
    let original = d.snapshot();
    assert!(!d.can_undo());
    assert!(d.remove("root").is_err());
    assert!(d.move_node("head", "go", DesignPosition::Inside).is_err());
    assert!(
        d.move_node("body", "label", DesignPosition::Inside)
            .is_err()
    );
    assert!(
        d.insert(
            "head",
            DesignPosition::After,
            ViewNode::new("row").key("go")
        )
        .is_err()
    );
    assert!(
        d.set_style("head", "height", Some("banana".into()))
            .is_err()
    );
    assert!(d.set_property("label", "size", Some(json!(false))).is_err());
    assert!(d.set_color("bg", Color([0., f32::NAN, 1., 1.])).is_err());
    assert!(d.set_color("unrecognized", rgb(0)).is_err());
    assert!(d.rename("go", "$window").is_err());
    assert_eq!(d.snapshot(), original);
    assert!(!d.can_undo());
    let key = d.duplicate("head")?;
    let copy = d.node(&key).unwrap();
    assert_eq!(copy.children.len(), 2);
    assert_ne!(copy.children[0].key, "label");
    assert_eq!(copy.children[1].click, d.node("go").unwrap().click);
    d.move_node(&key, "body", DesignPosition::Inside)?;
    assert_eq!(
        d.node("body").unwrap().children.as_slice(),
        std::slice::from_ref(&copy)
    );
    d.set_property(&copy.children[0].key, "value", Some(json!("Reset")))?;
    assert_eq!(d.node("label").unwrap().props["value"], "Explore");
    d.remove(&key)?;
    assert!(d.node(&key).is_none());
    assert!(d.undo());
    assert!(d.node(&key).is_some());
    assert!(d.redo());
    assert_eq!(d.snapshot(), original);
    assert!(d.undo() && d.undo() && d.undo() && d.undo());
    assert_eq!(d.snapshot(), original);
    assert!(!d.undo());
    d.rename("go", "run")?;
    assert!(!d.can_redo());
    assert_eq!(d.selection(), "run");
    Ok(())
}
#[test]
fn export_documents_projects_and_themes() -> Result<()> {
    let d = setup()?;
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("thing.bui.json");
    let project = dir.path().join("thing.design.json");
    let skin = dir.path().join("thing.theme.json");
    d.set_color("primary", rgba(0x5c1b80, 175))?;
    let saved = d.snapshot();
    saved.save(&project)?;
    saved.export_document(&doc)?;
    saved.export_theme(&skin)?;
    let exported = Document::parse(&std::fs::read_to_string(&doc)?)?;
    exported.validate()?;
    assert_eq!(exported, saved.document);
    assert_eq!(Design::load(&project)?, saved);
    d.set_theme(Theme::dark())?;
    d.remove("head")?;
    d.open(&doc)?;
    assert_eq!(d.theme(), Theme::dark());
    d.open_theme(&skin)?;
    assert_eq!(d.snapshot(), saved);
    d.remove("go")?;
    d.open(&project)?;
    assert_eq!(d.snapshot(), saved);
    let broken = Design {
        document: Document {
            schema: 9,
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(broken.save(&project).is_err());
    assert_eq!(Design::load(&project)?, saved);
    Ok(())
}
fn runtime(d: &Designer) -> Runtime {
    let view = d.clone();
    Runtime::with_text(
        Theme::dark(),
        move |ui| view.element(ui),
        TextSystem::new(false),
    )
}
fn frame(rt: &mut Runtime, time: f64) -> Result<()> {
    rt.frame(vec2(880., 650.), 1., time)?;
    Ok(())
}
#[test]
fn mounted_designer_selects_reparents_edits_and_tests() -> Result<()> {
    let d = setup()?;
    let mut rt = runtime(&d);
    frame(&mut rt, 0.)?;
    assert!(rt.click_key(&d.preview_key("go")));
    assert_eq!(d.selection(), "go");
    assert!(rt.requests().is_empty());
    frame(&mut rt, 0.1)?;
    let from = rt.bounds(&d.outline_key("go")).unwrap().center();
    let dest = rt.bounds(&d.preview_key("body")).unwrap().center();
    rt.handle(Input::Pointer(from));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(dest));
    frame(&mut rt, 0.2)?;
    rt.handle(Input::Mouse(Button::Primary, false));
    assert_eq!(d.node("body").unwrap().children.len(), 1);
    frame(&mut rt, 0.3)?;
    assert!(rt.click_key("design/case/pane/Inspect"));
    frame(&mut rt, 0.4)?;
    assert!(rt.focus("design/case/property/value/go"));
    rt.handle(Input::shortcut(
        Key::Char("a".into()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    rt.handle(Input::Text("Launch".into()));
    rt.handle(Input::key(Key::Enter));
    frame(&mut rt, 0.5)?;
    assert_eq!(d.node("go").unwrap().props["value"], "Launch");
    rt.click_key("design/case/tool/undo");
    frame(&mut rt, 0.6)?;
    assert_eq!(d.node("go").unwrap().props["value"], "Go");
    assert!(rt.click_key("design/case/pane/Theme"));
    frame(&mut rt, 0.7)?;
    assert!(rt.click_key("design/case/preset/dark"));
    assert_eq!(d.theme(), Theme::dark());
    frame(&mut rt, 0.8)?;
    assert!(rt.click_key("design/case/swatch/success"));
    frame(&mut rt, 0.9)?;
    assert!(rt.focus("design/case/picker/success.hex"));
    rt.handle(Input::shortcut(
        Key::Char("a".into()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    rt.handle(Input::Text("6A74FE".into()));
    rt.handle(Input::key(Key::Enter));
    assert_eq!(d.theme().success, rgb(0x6a74fe));
    d.select("root")?;
    d.set_testing(true);
    frame(&mut rt, 1.)?;
    assert!(rt.click_key(&d.preview_key("go")));
    assert_eq!(d.selection(), "root");
    assert_eq!(d.document().state["hits"], 0);
    d.set_testing(false);
    frame(&mut rt, 1.1)?;
    assert!(rt.click_key(&d.preview_key("go")));
    assert_eq!(d.selection(), "go");
    Ok(())
}
#[test]
fn local_theme_reaches_motion_paint_and_events_without_escaping() -> Result<()> {
    let observed = Signal::new(vec![]);
    let (m, p, c, other) = (
        observed.clone(),
        observed.clone(),
        observed.clone(),
        observed.clone(),
    );
    let mut rt = Runtime::with_text(
        Theme::light(),
        move |_| {
            let (m, p, c, other) = (m.clone(), p.clone(), c.clone(), other.clone());
            col![
                col![
                    div()
                        .key("inside")
                        .h(80.)
                        .motion(move |_, ctx| m.update(|v| v.push((0, ctx.theme))))
                        .paint(move |ctx| p.update(|v| v.push((1, ctx.theme))))
                        .on_click(move |ctx| c.update(|v| v.push((2, ctx.theme))))
                ]
                .theme(Theme::dark()),
                div()
                    .h(80.)
                    .key("outside")
                    .on_click(move |ctx| other.update(|v| v.push((3, ctx.theme))))
            ]
        },
        TextSystem::new(false),
    );
    frame(&mut rt, 0.)?;
    assert!(rt.click_key("inside"));
    assert!(rt.click_key("outside"));
    for index in 0..4 {
        assert!(observed.get().contains(&(
            index,
            if index < 3 {
                Theme::dark()
            } else {
                Theme::light()
            }
        )));
    }
    Ok(())
}
