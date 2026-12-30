use scraps_ui::{Result, TextSystem, prelude::*};

fn columns() -> [GridColumn; 3] {
    [
        GridColumn::new("Name", 168.).editable(),
        GridColumn::new("Count", 130.).numeric().editable(),
        GridColumn::new("Note", 430.),
    ]
}
fn make() -> Result<DataGrid> {
    DataGrid::new(
        "files",
        columns(),
        [
            GridRow::new("dir", ["Folder", "12", "directory"]).children([
                GridRow::new("file1", ["Dog", "10", "photo"]),
                GridRow::new("file2", ["Cat", "2", "photo"]),
            ]),
            GridRow::new("root", ["Bravo", "60", "script"]),
            GridRow::new("root2", ["Echo", "3", "other"]),
        ],
    )
}
fn runtime(grid: &DataGrid) -> Runtime {
    let g = grid.clone();
    Runtime::with_text(
        Theme::dark(),
        move |ui| g.element(ui),
        TextSystem::new(false),
    )
}
fn frame(rt: &mut Runtime, t: f64) -> Result<()> {
    rt.frame(vec2(465., 350.), 1., t)?;
    Ok(())
}

#[test]
fn stable_sort_filter_hierarchy_and_replacement() -> Result<()> {
    let grid = make()?;
    assert_eq!(grid.visible_len(), 3);
    assert!(grid.select("file2", 0).is_err());
    grid.set_expanded("dir", true)?;
    grid.select("file1", 1)?;
    grid.sort_by(1, GridSort::Ascending)?;
    assert_eq!(grid.row_at(0).as_deref(), Some("root2"));
    assert_eq!(grid.row_at(2).as_deref(), Some("file2"));
    assert_eq!(grid.selected().unwrap().row, "file1");
    grid.set_filter("DOG");
    assert_eq!(grid.visible_len(), 2);
    assert_eq!(grid.row_at(0).as_deref(), Some("dir"));
    grid.set_filter("");
    grid.set_expanded("dir", false)?;
    assert_eq!(grid.selected().unwrap().row, "dir");
    grid.set_filter("cat");
    assert_eq!(grid.visible_len(), 2);
    grid.set_filter("");
    assert_eq!(grid.visible_len(), 3);
    assert!(!grid.is_expanded("dir"));
    assert!(grid.set_cell("root", 2, "error").is_err());
    assert!(grid.set_cell("root", 1, "inf").is_err());
    assert!(
        grid.replace_rows([GridRow::new("missing", ["Test"])])
            .is_err()
    );
    assert_eq!(grid.visible_len(), 3);
    grid.replace_rows([GridRow::new("dir", ["Only", "1", "left"])])?;
    assert_eq!(grid.selected().unwrap().row, "dir");
    assert_eq!(grid.visible_len(), 1);
    assert_eq!(grid.selected_tsv(), "Only\t1\tleft");
    Ok(())
}

#[test]
fn keyboard_edit_errors_undo_and_cancel() -> Result<()> {
    let grid = make()?;
    let edits = Signal::new(vec![]);
    let log = edits.clone();
    grid.on_edit(move |change| log.update(|v| v.push(change.clone())));
    let mut rt = runtime(&grid);
    frame(&mut rt, 0.)?;
    assert!(rt.click_key(&grid.cell_key("root", 1)));
    assert_eq!(grid.selected().unwrap().row, "root");
    rt.handle(Input::key(Key::F(2)));
    frame(&mut rt, 0.1)?;
    assert_eq!(rt.focused(), Some("files/edit"));
    rt.handle(Input::Text("abc".into()));
    rt.handle(Input::key(Key::Enter));
    frame(&mut rt, 0.2)?;
    assert!(grid.edit_error().is_some());
    let tree = rt.accessibility_tree("Grid");
    let editor = tree
        .nodes
        .iter()
        .find(|(_, node)| node.author_id() == Some("files/edit"))
        .unwrap();
    assert_eq!(editor.1.invalid(), Some(accesskit::Invalid::True));
    let error = editor.1.error_message().unwrap();
    let message = tree.nodes.iter().find(|(k, _)| *k == error).unwrap();
    assert_eq!(message.1.role(), Role::Alert);
    assert_eq!(message.1.live(), Some(accesskit::Live::Assertive));
    assert_eq!(message.1.label(), grid.edit_error().as_deref());
    accesskit_consumer::Tree::new(tree, true);
    assert_eq!(grid.cell("root", 1).unwrap(), "60");
    assert!(rt.editing());
    rt.handle(Input::shortcut(
        Key::Char("z".to_string()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    rt.handle(Input::shortcut(
        Key::Char("a".to_string()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    rt.handle(Input::Text("17".into()));
    rt.handle(Input::key(Key::Enter));
    frame(&mut rt, 0.3)?;
    assert_eq!(rt.focused(), Some("files/rows"));
    assert_eq!(grid.cell("root", 1).unwrap(), "17");
    assert_eq!(edits.get().len(), 1);
    assert_eq!(edits.get()[0].old, "60");
    rt.handle(Input::key(Key::Enter));
    frame(&mut rt, 0.4)?;
    rt.handle(Input::Text("777".into()));
    rt.handle(Input::key(Key::Escape));
    frame(&mut rt, 0.5)?;
    assert_eq!(grid.cell("root", 1).unwrap(), "17");
    assert!(grid.editing().is_none());
    assert_eq!(edits.get().len(), 1);
    rt.handle(Input::shortcut(
        Key::Down,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    ));
    assert_eq!(grid.selected_rows(), ["root", "root2"]);
    rt.handle(Input::shortcut(
        Key::Char("c".to_string()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    assert!(
        rt.requests()
            .contains(&Request::Copy("Bravo\t17\tscript\nEcho\t3\tother".into()))
    );
    Ok(())
}

#[test]
fn pointer_resize_pin_expand_sort_and_edit() -> Result<()> {
    let grid = make()?;
    grid.freeze_columns(1);
    let mut rt = runtime(&grid);
    frame(&mut rt, 0.)?;
    assert!(rt.click_key("files/toggle/dir"));
    frame(&mut rt, 0.1)?;
    assert!(grid.is_expanded("dir"));
    assert!(rt.click_key("files/column/1"));
    frame(&mut rt, 0.2)?;
    assert_eq!(grid.row_at(0).unwrap(), "root2");
    let handle = rt.bounds("files/width/0").unwrap().center();
    rt.handle(Input::Pointer(handle));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(handle + vec2(32., 0.)));
    frame(&mut rt, 0.3)?;
    rt.handle(Input::Mouse(Button::Primary, false));
    assert_eq!(grid.column(0).unwrap().width, 200.);
    let label = grid.cell_key("file2", 0);
    let next = grid.cell_key("file2", 1);
    let x = rt.bounds(&label).unwrap().x;
    let y = rt.bounds(&next).unwrap().x;
    assert!(rt.scroll_to("files/scroll", vec2(120., 0.)));
    frame(&mut rt, 0.4)?;
    assert_eq!(rt.bounds(&label).unwrap().x, x);
    assert_eq!(rt.bounds(&next).unwrap().x, y - 120.);
    assert!(rt.click_key(&label));
    rt.handle_at(Input::Mouse(Button::Primary, true), 0.45);
    rt.handle_at(Input::Mouse(Button::Primary, false), 0.5);
    frame(&mut rt, 0.6)?;
    assert!(rt.editing());
    rt.handle(Input::Text("Orange".into()));
    rt.handle(Input::key(Key::Enter));
    frame(&mut rt, 0.7)?;
    assert_eq!(grid.cell("file2", 0).unwrap(), "Orange");
    let tree = rt.accessibility_tree("Tree");
    let node = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::TreeGrid)
        .unwrap();
    assert_eq!(node.1.row_count(), Some(6));
    assert_eq!(node.1.column_count(), Some(3));
    accesskit_consumer::Tree::new(tree, true);
    Ok(())
}

#[test]
fn one_hundred_thousand_rows_and_keyboard_jump() -> Result<()> {
    let grid = DataGrid::new(
        "files",
        columns(),
        (0..100_000).map(|i| {
            GridRow::new(
                i.to_string(),
                [format!("Item {i}"), i.to_string(), String::new()],
            )
        }),
    )?;
    let mut rt = runtime(&grid);
    frame(&mut rt, 0.)?;
    assert!(rt.stats.nodes < 200);
    assert!(rt.focus("files/rows"));
    rt.handle(Input::shortcut(
        Key::End,
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    for n in 1..=8 {
        frame(&mut rt, n as f64 / 8.)?;
    }
    assert_eq!(
        grid.selected(),
        Some(GridCell {
            row: "99999".to_owned(),
            column: 2
        })
    );
    let target = rt.bounds(&grid.cell_key("99999", 2)).unwrap();
    assert!(
        target.bottom() <= 351. && target.y > 35. && target.right() <= 466.,
        "{target:?}"
    );
    assert!(rt.stats.nodes < 200, "{}", rt.stats.nodes);
    println!("100,000 rows, {} mounted nodes at last row", rt.stats.nodes);
    assert!(rt.reveal("files/row/45000"));
    frame(&mut rt, 1.1)?;
    assert!(rt.bounds(&grid.cell_key("45000", 0)).is_some());
    Ok(())
}

#[test]
fn read_only_group_and_edit_validator_apply_to_all_mutations() -> Result<()> {
    let grid = DataGrid::new(
        "checked",
        columns(),
        [GridRow::new("directory", ["Folder", "40", "directory"])
            .read_only()
            .children([GridRow::new("part", ["Cable", "40", "item"])])],
    )?;
    grid.set_expanded("directory", true)?;
    grid.validate_edit(|change| {
        if change.cell.column == 1 {
            anyhow::ensure!(change.new.trim().parse::<u32>()? < 100, "out of stock");
        }
        Ok(())
    });
    let called = Signal::new(0);
    let changes = called.clone();
    grid.on_edit(move |_| changes.update(|n| *n += 1));
    assert!(grid.set_cell("directory", 0, "renamed").is_err());
    assert!(grid.start_edit("directory", 1).is_err());
    assert!(grid.set_cell("part", 1, "101").is_err());
    let draft = grid.start_edit("part", 1)?;
    draft.set("120".to_owned());
    assert!(grid.commit_edit().is_err());
    assert_eq!(grid.cell("part", 1).as_deref(), Some("40"));
    assert_eq!(grid.edit_error().as_deref(), Some("out of stock"));
    assert_eq!(called.get(), 0);
    draft.set("42".to_owned());
    grid.commit_edit()?;
    assert_eq!(called.get(), 1);
    let mut rt = runtime(&grid);
    frame(&mut rt, 0.)?;
    let tree = rt.accessibility_tree("Inventory");
    for (name, allowed) in [("Count 40", false), ("Count 42", true)] {
        let node = tree
            .nodes
            .iter()
            .map(|(_, n)| n)
            .find(|n| n.role() == Role::GridCell && n.label() == Some(name))
            .unwrap();
        assert_eq!(node.supports_action(accesskit::Action::SetValue), allowed);
        assert_eq!(node.is_read_only(), !allowed);
    }
    Ok(())
}
