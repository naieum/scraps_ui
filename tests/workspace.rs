use scraps_ui::{Result, TextSystem, prelude::*};

fn make() -> Result<DockArea> {
    DockArea::new(
        "project",
        [
            ("doc", "Document"),
            ("log", "Terminal"),
            ("data", "Variables"),
            ("file", "Files"),
        ],
    )
}

#[test]
fn saved_workspace_survives_panel_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("layout.json");
    let dock = make()?;
    dock.place("log", "doc", DockPosition::Bottom, 0.35)?;
    dock.place("file", "doc", DockPosition::Left, 0.25)?;
    dock.place("data", "log", DockPosition::Before, 0.5)?;
    dock.show("log")?;
    assert_eq!(dock.layout().group("data").unwrap().0, ["data", "log"]);
    let mut saved = dock.snapshot();
    saved.placement = Some(WindowPlacement {
        width: 1024,
        height: 768,
        position: Some([-220, 70]),
        maximized: true,
    });
    saved.save(&path)?;
    let restored = make()?;
    restored.restore(&path)?;
    assert_eq!(restored.layout(), saved);
    let changed = DockArea::new(
        "new",
        [("log", "Log"), ("doc", "Document"), ("outline", "Outline")],
    )?;
    changed.restore(&path)?;
    let layout = changed.layout();
    assert_eq!(layout.group("doc").unwrap().0, ["doc", "outline"]);
    assert_eq!(layout.group("log").unwrap().0, ["log"]);
    assert!(
        matches!(layout.root, Some(DockNode::Split{axis:DockSplit::Vertical,ratio,..}) if (ratio-0.65).abs()<0.001)
    );
    changed.hide("log")?;
    changed.detach("outline")?;
    changed.save(&path)?;
    let mut modified = DockLayout::load(&path)?;
    assert_eq!(modified.hidden, ["log"]);
    assert!(modified.is_floating("outline"));
    modified.floating[0].placement = modified.placement.clone();
    modified.save(&path)?;
    changed.restore(&path)?;
    assert_eq!(changed.layout(), modified);
    Ok(())
}

#[test]
fn invalid_operations_are_transactional() -> Result<()> {
    assert!(DockArea::new("dup", [("a", "A"), ("a", "B")]).is_err());
    let dock = make()?;
    let before = dock.layout();
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("project");
    dock.save(&file)?;
    for bad in [f32::NAN, 0., -1., 1., 1.01] {
        assert!(dock.place("doc", "file", DockPosition::Right, bad).is_err());
    }
    assert!(dock.place("doc", "doc", DockPosition::Right, 0.5).is_err());
    assert!(
        dock.place("doc", "unknown", DockPosition::After, 0.5)
            .is_err()
    );
    assert!(dock.hide("unknown").is_err());
    let mut invalid = before.clone();
    invalid.hidden.push("doc".to_owned());
    assert!(invalid.save(&file).is_err());
    assert!(dock.apply(invalid).is_err());
    assert_eq!(before, DockLayout::load(&file)?);
    let mut invalid = before.clone();
    invalid.version = 99;
    assert!(dock.apply(invalid).is_err());
    std::fs::write(&file, b"{")?;
    assert!(dock.restore(&file).is_err());
    std::fs::write(&file, vec![b' '; 2 * 1024 * 1024 + 1])?;
    assert!(dock.restore(&file).is_err());
    assert_eq!(dock.layout(), before);
    Ok(())
}

fn runtime(dock: &DockArea) -> Runtime {
    let d = dock.clone();
    Runtime::with_text(
        Theme::light(),
        move |ui| d.element(ui, |_, id| text(id.to_owned()).key(format!("value/{id}"))),
        TextSystem::new(false),
    )
}
fn frame(rt: &mut Runtime, t: f64) -> Result<()> {
    rt.frame(vec2(920., 580.), 1., t)?;
    Ok(())
}
fn start(rt: &mut Runtime, key: &str, end: Vec2) {
    rt.handle(Input::Pointer(rt.bounds(key).unwrap().center()));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(end));
}
fn release(rt: &mut Runtime) {
    rt.handle(Input::Mouse(Button::Primary, false));
}

#[test]
fn drag_preview_across_rebuild_split_resize_and_redock() -> Result<()> {
    let dock = make()?;
    let mut rt = runtime(&dock);
    frame(&mut rt, 0.)?;
    assert!(rt.bounds("value/doc").is_some());
    let rect = rt.bounds("dock/project/body/").unwrap();
    start(
        &mut rt,
        &dock.tab_key("log"),
        vec2(rect.right() - 12., rect.center().y),
    );
    rt.request_build();
    frame(&mut rt, 0.1)?;
    assert!(rt.interaction("dock/project/body/").unwrap().drop_target);
    release(&mut rt);
    frame(&mut rt, 0.2)?;
    let a = rt.bounds("dock/project/body/0").unwrap();
    let b = rt.bounds("dock/project/body/1").unwrap();
    assert!(a.right() < b.x && (a.w - b.w).abs() < 1.);
    let grip = "dock/project/split/";
    let dst = rt.bounds(grip).unwrap().center() + vec2(125., 0.);
    start(&mut rt, grip, dst);
    frame(&mut rt, 0.3)?;
    rt.handle(Input::Pointer(dst + vec2(20., 0.)));
    release(&mut rt);
    frame(&mut rt, 0.4)?;
    let a = rt.bounds("dock/project/body/0").unwrap();
    assert!((a.w - 599.).abs() < 1.5, "{a:?}");
    let ratio = match dock.layout().root.unwrap() {
        DockNode::Split { ratio, .. } => ratio,
        _ => panic!(),
    };
    assert!((ratio - a.w / 908.).abs() < 0.01);
    start(&mut rt, &dock.tab_key("log"), a.center());
    release(&mut rt);
    frame(&mut rt, 0.5)?;
    assert!(rt.bounds(grip).is_none());
    let layout = dock.layout();
    let (tabs, active) = layout.group("doc").unwrap();
    assert_eq!(tabs, ["doc", "data", "file", "log"]);
    assert_eq!(active, "log");
    start(&mut rt, &dock.tab_key("log"), vec2(2., 100.));
    rt.handle(Input::key(Key::Escape));
    release(&mut rt);
    assert_eq!(dock.layout(), layout);
    Ok(())
}

#[test]
fn tab_keyboard_reordering_and_floating_hosts() -> Result<()> {
    let dock = make()?;
    let mut rt = runtime(&dock);
    frame(&mut rt, 0.)?;
    assert!(rt.focus(&dock.tab_key("doc")));
    rt.handle(Input::key(Key::Right));
    frame(&mut rt, 0.1)?;
    assert_eq!(rt.focused(), Some(dock.tab_key("log").as_str()));
    assert!(rt.bounds("value/log").is_some());
    rt.handle(Input::shortcut(
        Key::Left,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    ));
    frame(&mut rt, 0.2)?;
    assert_eq!(
        dock.layout().group("log").unwrap().0,
        ["log", "doc", "data", "file"]
    );
    let pos = rt.bounds(&dock.tab_key("data")).unwrap();
    start(&mut rt, &dock.tab_key("log"), pos.center() + vec2(8., 0.));
    release(&mut rt);
    frame(&mut rt, 0.3)?;
    assert_eq!(
        dock.layout().group("log").unwrap().0,
        ["doc", "data", "log", "file"]
    );
    start(&mut rt, &dock.tab_key("doc"), vec2(-16., 248.));
    release(&mut rt);
    frame(&mut rt, 0.4)?;
    assert!(dock.layout().is_floating("doc"));
    let view = dock.clone();
    let mut embedded = Runtime::with_text(
        Theme::light(),
        move |ui| {
            view.floating_element(ui, "doc", |_, key| text(key.to_owned()))
                .unwrap_or_else(div)
        },
        TextSystem::new(false),
    );
    frame(&mut embedded, 0.5)?;
    assert!(embedded.click_key("dock/project/return/doc"));
    assert_eq!(
        dock.layout().group("doc").unwrap().0,
        ["doc", "data", "log", "file"]
    );
    let before = dock.layout();
    for key in ["doc", "log", "data", "file"] {
        dock.detach(key)?
    }
    assert!(dock.layout().root.is_none());
    frame(&mut rt, 0.6)?;
    dock.dock_all();
    assert_eq!(dock.layout(), before);
    Ok(())
}

#[test]
fn selected_tab_is_visible_after_programmatic_switch() -> Result<()> {
    let dock = DockArea::new(
        "tabs",
        (0..16).map(|i| (i.to_string(), format!("Tab number {i}"))),
    )?;
    let mut rt = runtime(&dock);
    rt.frame(vec2(320., 260.), 1., 0.)?;
    for (time, id) in [(0.1, "15"), (0.2, "7"), (0.3, "0")] {
        dock.show(id)?;
        rt.frame(vec2(320., 260.), 1., time)?;
        let tab = rt.bounds(&dock.tab_key(id)).unwrap();
        assert!(tab.x >= -0.1 && tab.right() < 300., "tab {id} at {tab:?}");
    }
    Ok(())
}
