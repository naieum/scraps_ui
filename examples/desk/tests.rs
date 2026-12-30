use super::*;

fn advance(rt: &mut Runtime, size: Vec2) -> Result<()> {
    for _ in 0..3 {
        let time = rt.ui.signal("clock", 0_f64).update(|t| {
            *t += 0.08;
            *t
        });
        rt.frame(size, 1., time)?;
    }
    Ok(())
}

fn visible(rt: &Runtime, key: &str) {
    let r = rt.bounds(key).unwrap_or_else(|| panic!("missing {key}"));
    let size = rt.ui.size;
    assert!(
        r.w > 0.
            && r.h > 0.
            && r.x >= -0.1
            && r.y >= -0.1
            && r.right() <= size.x + 0.1
            && r.bottom() <= size.y + 0.1,
        "{key} at {r:?} outside {size:?}"
    );
}

#[test]
fn desktop_edits_drive_plot_and_language_is_local() -> Result<()> {
    let t = data::theme(false);
    let desk = Desk::new(t, None)?;
    let mut rt = desk.runtime(t);
    let size = vec2(1240., 804.);
    advance(&mut rt, size)?;
    assert!(rt.click_key("desk/plot/Bars"));
    assert_eq!(desk.chart.kind(), ChartKind::Bar);
    assert!(rt.click_key("desk/language/ar"));
    advance(&mut rt, size)?;
    assert_eq!(desk.language.direction(), Direction::Rtl);
    assert_eq!(rt.ui.direction(), Direction::Ltr);
    let tree = rt.accessibility_tree("Rainfall");
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.label() == Some("ملاحظات المحطة"))
    );
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.author_id() == Some("desk/field-notes") && n.language() == Some("ar"))
    );
    accesskit_consumer::Tree::new(tree, true);

    assert!(desk.grid.start_edit("q0", 1).is_err());
    assert!(desk.grid.set_cell("m0", 1, "-5").is_err());
    assert!(desk.grid.set_cell("m0", 1, "1e150").is_err());
    assert_eq!(desk.chart.selected(), Some(4));
    desk.grid.set_cell("m0", 1, " 74.25 ")?;
    assert_eq!(desk.chart.selected(), Some(0));
    assert_eq!(desk.chart.describe(0).unwrap(), "Jan, 2026 74.25, 2025 38");
    advance(&mut rt, size)?;
    assert!(rt.click_key("desk/filter"));
    rt.handle(Input::Text("clear".into()));
    advance(&mut rt, size)?;
    assert_eq!(desk.grid.visible_len(), 2);
    assert_eq!(desk.grid.row_at(1).as_deref(), Some("m6"));
    assert!(rt.click_key("desk/language/en"));
    advance(&mut rt, size)?;
    assert_eq!(desk.language.direction(), Direction::Ltr);
    Ok(())
}

#[test]
fn panel_actions_identify_their_panel_and_track_docking() -> Result<()> {
    use accesskit::{Action, ActionRequest, TreeId};
    let t = data::theme(false);
    let desk = Desk::new(t, None)?;
    let mut rt = desk.runtime(t);
    let size = vec2(1010., 870.);
    advance(&mut rt, size)?;
    desk.show("tools");
    desk.solo.set(Some("tools".to_owned()));
    advance(&mut rt, size)?;
    let tree = rt.accessibility_tree("Tools");
    for (_, title) in PANELS {
        for verb in ["Focus", "Detach"] {
            let label = format!("{verb} {title}");
            let matches = tree.nodes.iter().filter(|(_, node)| {
                node.label() == Some(&label) && node.supports_action(Action::Click)
            });
            assert_eq!(matches.count(), 1, "{label}");
        }
    }
    let id = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Detach Records"))
        .unwrap()
        .0;
    assert!(rt.accessibility_action(&ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: id,
        data: None,
    }));
    advance(&mut rt, size)?;
    assert!(desk.dock.layout().is_floating("grid"));
    assert!(!desk.dock.layout().is_floating("chart"));
    desk.solo.set(Some("tools".to_owned()));
    advance(&mut rt, size)?;
    assert!(
        rt.accessibility_tree("Tools")
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Dock Records"))
    );
    Ok(())
}

#[test]
fn compact_panels_respond_to_shortcuts_focus_and_resize() -> Result<()> {
    let t = data::theme(true);
    let desk = Desk::new(t, None)?;
    let mut rt = desk.runtime(t);
    let tiny = vec2(237., 360.);
    advance(&mut rt, tiny)?;
    assert_eq!(
        desk.dock.layout().group("chart").unwrap().0.len(),
        PANELS.len()
    );
    for (i, &(id, _)) in PANELS.iter().enumerate() {
        rt.handle(Input::shortcut(
            Key::Char((i + 1).to_string()),
            Modifiers {
                ctrl: true,
                ..Default::default()
            },
        ));
        advance(&mut rt, tiny)?;
        let layout = desk.dock.layout();
        assert_eq!(layout.group(id).unwrap().1, id);
        visible(&rt, &desk.dock.tab_key(id));
        visible(&rt, "desk/panels");
        visible(&rt, "desk/workspace");
        match id {
            "chart" => visible(&rt, "desk/plot/Bars"),
            "graph" => visible(&rt, "desk/fit"),
            "grid" => {
                visible(&rt, "desk/copy");
                visible(&rt, &desk.grid.cell_key("m0", 0));
                visible(&rt, &desk.grid.cell_key("m0", 1));
            }
            "diff" => visible(&rt, "changes/next"),
            "design" => visible(&rt, "design/field/pane/choose"),
            _ => (),
        }
        accesskit_consumer::Tree::new(rt.accessibility_tree("Tile"), true);
    }
    assert!(rt.click_key("desk/focus/chart"));
    advance(&mut rt, tiny)?;
    visible(&rt, "desk/back");
    assert_eq!(desk.solo.get().as_deref(), Some("chart"));
    assert!(rt.focus("rain"));
    rt.handle(Input::key(Key::Escape));
    advance(&mut rt, tiny)?;
    assert!(desk.solo.get().is_none());
    desk.show("design");
    advance(&mut rt, vec2(1100., 750.))?;
    visible(&rt, "design/field/pane/Theme");
    Ok(())
}

#[test]
fn saved_layout_beats_first_run_presets_and_corrupt_files_survive() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("workspace.json");
    let t = data::theme(false);
    let desk = Desk::new(t, None)?;
    desk.reset(false);
    desk.dock.hide("graph")?;
    desk.dock
        .place("notes", "grid", DockPosition::Before, 0.5)?;
    desk.dock.detach("design")?;
    desk.dock.save(&path)?;
    let saved = Desk::new(t, Some(path.clone()))?;
    let mut rt = saved.runtime(t);
    advance(&mut rt, vec2(488., 360.))?;
    assert_eq!(saved.dock.layout(), desk.dock.layout());
    std::fs::write(&path, "bad data")?;
    assert!(Desk::new(t, Some(path.clone())).is_err());
    assert_eq!(std::fs::read_to_string(&path)?, "bad data");
    Ok(())
}
