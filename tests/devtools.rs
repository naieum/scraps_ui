use anyhow::Result;
use scraps_ui::{
    TextSystem,
    devtools::{Command, Snapshot},
    prelude::*,
};
fn frame(rt: &mut Runtime, t: f64) -> Result<()> {
    rt.frame(vec2(400., 300.), 1., t)?;
    Ok(())
}
#[test]
fn picking_is_non_destructive_and_keyed() -> Result<()> {
    let clicks = Signal::new(0);
    let n = clicks.clone();
    let alt = Signal::new(false);
    let style = alt.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| {
            let clicks = n.clone();
            col().p(12.).child(
                div()
                    .key("pick")
                    .size(if style.get() { 180. } else { 90. }, 60.)
                    .bg(rgb(0xffbb66))
                    .on_click(move |_| clicks.update(|v| *v += 1)),
            )
        },
        TextSystem::new(false),
    );
    frame(&mut rt, 0.)?;
    let count = rt.inspect_tree().len();
    rt.inspect_command(Command::Pick(true));
    rt.click_key("pick");
    assert_eq!(clicks.peek(), 0);
    assert_eq!(rt.selection_key(), Some("pick"));
    assert!(!rt.inspect);
    alt.set(true);
    frame(&mut rt, 0.1)?;
    assert_eq!(rt.bounds("pick").unwrap().w, 180.);
    assert_eq!(rt.selection_key(), Some("pick"));
    assert_eq!(rt.inspect_tree().len(), count);
    rt.click_key("pick");
    assert_eq!(clicks.peek(), 1);
    rt.inspect_command(Command::Pick(true));
    rt.handle(Input::key(Key::Escape));
    assert!(!rt.inspect);
    assert!(!rt.inspect_command(Command::Select(Some("nope".into()))));
    rt.inspect_command(Command::Close);
    assert!(rt.selection_key().is_none());
    Ok(())
}
#[test]
fn overflow_and_snapshot_roundtrip() -> Result<()> {
    let mut rt = Runtime::with_text(
        Theme::dark(),
        |_| {
            col().child(
                row()
                    .size(80., 80.)
                    .gap(7.)
                    .p(3.)
                    .key("parent")
                    .child(div().key("child").size(120., 50.).shrink(0.)),
            )
        },
        TextSystem::new(false),
    );
    for i in 0..320 {
        rt.inspect_log(format!("line {i}"));
    }
    rt.inspect_command(Command::Overlay(true));
    frame(&mut rt, 0.)?;
    let s: Snapshot = serde_json::from_slice(&serde_json::to_vec(&rt.snapshot("unit"))?)?;
    assert_eq!(s.console.len(), 256);
    assert!(s.overlay);
    let p = s.nodes.iter().find(|n| n.key == "parent").unwrap();
    assert_eq!(p.padding, [3.; 4]);
    assert_eq!(p.direction, "Row");
    assert_eq!(p.gap, vec2(7., 7.));
    let child = s.nodes.iter().find(|n| n.key == "child").unwrap();
    assert_eq!(child.overflow_px, 43.);
    assert_eq!(child.depth, 3);
    assert_eq!(s.sequence, 1);
    assert_eq!(s.update, "structural");
    assert!(
        serde_json::from_str::<Command>(r#"{"command":"evaluate","value":"ignored"}"#).is_err()
    );
    Ok(())
}
#[test]
fn host_intercepts_only_the_requests_it_handles() -> Result<()> {
    let mut rt = Runtime::with_text(
        Theme::dark(),
        |ui| {
            ui.request(Request::Custom("ready".into()));
            ui.request(Request::SetTitle("Draft".into()));
            col()
        },
        TextSystem::new(false),
    );
    let status = rt.ui.signal("ready", false);
    rt.on_request(|ui, request| {
        if let Request::Custom(s) = request {
            ui.signal("ready", false).set(s == "ready");
            true
        } else {
            false
        }
    });
    frame(&mut rt, 0.)?;
    assert_eq!(rt.requests(), vec![Request::SetTitle("Draft".into())]);
    assert!(status.peek());
    assert!(rt.requests().is_empty());
    Ok(())
}

#[cfg(feature = "desktop")]
#[test]
fn separate_panel_sends_real_selection_and_picker_commands() -> Result<()> {
    use scraps_ui::devtools::inspector::panel;
    use std::{cell::RefCell, rc::Rc, sync::Arc};
    let mut host = Runtime::with_text(
        Theme::dark(),
        |_| col().key("root").child(text("Hi").key("leaf")),
        TextSystem::new(false),
    );
    frame(&mut host, 0.)?;
    let s = Arc::new(host.snapshot("Panel host"));
    let commands = Rc::new(RefCell::new(vec![]));
    let inbox = commands.clone();
    let mut inspector = Runtime::with_text(
        Theme::dark(),
        move |ui| {
            let sink = inbox.clone();
            panel(
                ui,
                s.clone(),
                Rc::new(move |cmd| sink.borrow_mut().push(cmd)),
            )
        },
        TextSystem::new(false),
    );
    inspector.frame(vec2(810., 690.), 1., 0.)?;
    let tree = inspector.bounds("inspector-tree").unwrap();
    inspector.click(tree.origin() + vec2(60., 65.));
    let nodes = inspector.inspect_tree();
    let pick = nodes
        .iter()
        .find(|n| n.label.as_deref() == Some("Pick"))
        .unwrap();
    inspector.click(pick.rect.center());
    let cmds = commands.take();
    assert!(
        matches!(&cmds[0],Command::Select(Some(k))if k=="leaf"),
        "{cmds:?}"
    );
    assert!(matches!(cmds[1], Command::Pick(true)));
    for cmd in cmds {
        host.inspect_command(cmd);
    }
    assert!(host.inspect);
    assert_eq!(host.selection_key(), Some("leaf"));
    Ok(())
}

#[cfg(feature = "desktop")]
#[test]
fn inspector_works_in_a_narrow_hyprland_tile() -> Result<()> {
    use scraps_ui::devtools::inspector::panel;
    use std::{rc::Rc, sync::Arc};
    let mut host = Runtime::with_text(
        Theme::dark(),
        |_| col().key("root").child(text("Hi").key("leaf")),
        TextSystem::new(false),
    );
    frame(&mut host, 0.)?;
    let snapshot = Arc::new(host.snapshot("This is a long example application title"));
    let mut inspector = Runtime::with_text(
        Theme::dark(),
        move |ui| panel(ui, snapshot.clone(), Rc::new(|_| {})),
        TextSystem::new(false),
    );
    let size = vec2(232., 360.);
    inspector.frame(size, 2., 0.)?;
    for n in inspector.inspect_tree().iter().filter(|v| v.focusable) {
        assert!(
            n.rect.x >= 0. && n.rect.right() <= size.x + 0.1,
            "{} {:?}",
            n.key,
            n.rect
        );
    }
    let list = inspector.bounds("inspector-tree").unwrap();
    assert!(list.w > 180. && list.h > 70.);
    inspector.click(list.origin() + vec2(60., 65.));
    inspector.frame(size, 2., 0.1)?;
    assert!(inspector.bounds("devtools-wireframe").unwrap().h >= 55.);
    assert!(inspector.click_key("inspector-tab/2"));
    inspector.frame(size, 2., 0.2)?;
    assert!(
        inspector
            .inspect_tree()
            .iter()
            .any(|n| n.label.as_deref() == Some("Clear log"))
    );
    assert!(inspector.click_key("inspector-tab/0"));
    inspector.frame(size, 2., 0.3)?;
    assert!(inspector.bounds("inspector-tree").is_some());
    Ok(())
}
