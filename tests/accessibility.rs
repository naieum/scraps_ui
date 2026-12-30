use accesskit::{
    Action as A, ActionData as Data, ActionRequest, Node, NodeId, TextPosition, TextSelection,
    TreeId, TreeUpdate,
};
use scraps_ui::{Result, TextSystem, prelude::*};

fn runtime(view: impl FnMut(&mut Ui) -> Element + 'static) -> Runtime {
    Runtime::with_text(Theme::dark(), view, TextSystem::new(false))
}
fn frame(rt: &mut Runtime, t: f64) -> Result<TreeUpdate> {
    rt.frame(vec2(620., 460.), 2., t)?;
    let update = rt.accessibility_tree("Test application");
    // Construct the same consumer tree used by the platform adapters. It
    // validates ownership, focus and the absence of dangling node references.
    let tree = accesskit_consumer::Tree::new(update.clone(), true);
    assert_eq!(tree.state().toolkit_name(), "scrapsUI");
    Ok(update)
}
fn find<'a>(tree: &'a TreeUpdate, key: &str) -> (NodeId, &'a Node) {
    tree.nodes
        .iter()
        .find(|(_, node)| node.author_id() == Some(key))
        .map(|(k, n)| (*k, n))
        .unwrap_or_else(|| panic!("no accessible {key}"))
}
fn act(rt: &mut Runtime, id: NodeId, action: A, data: Option<Data>) -> bool {
    rt.accessibility_action(&ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: id,
        data,
    })
}

#[test]
fn roles_action_input_and_updates() -> Result<()> {
    let value = Signal::new(false);
    let volume = Signal::new(24.);
    let (v, n) = (value.clone(), volume.clone());
    let mut rt = runtime(move |ui| {
        col![
            primary("Apply", ui.theme())
                .key("apply")
                .on_click(|c| c.copy("yes")),
            switch(v.clone()).label("Wi-Fi").key("on"),
            checkbox(v.clone()).label("Mirror").key("mirror"),
            slider(n.clone(), 0., 100., 2.).key("volume").label("Gain"),
            button("Disabled")
                .key("off")
                .disabled(true)
                .on_click(|_| panic!()),
            text("Do not read me").key("hidden").hidden()
        ]
        .gap(8.)
        .p(12.)
    });
    let tree = frame(&mut rt, 0.)?;
    assert!(
        tree.nodes
            .iter()
            .all(|(_, n)| n.author_id() != Some("hidden"))
    );
    let (apply, node) = find(&tree, "apply");
    assert_eq!(node.label(), Some("Apply"));
    assert_eq!(node.role(), Role::Button);
    assert_eq!(node.bounds().unwrap().x0, 24.);
    assert!(act(&mut rt, apply, A::Click, None));
    assert_eq!(rt.requests(), vec![Request::Copy("yes".to_owned())]);
    assert!(!act(&mut rt, find(&tree, "off").0, A::Click, None));
    let (on, node) = find(&tree, "on");
    assert_eq!(node.role(), Role::Switch);
    assert_eq!(node.toggled(), Some(accesskit::Toggled::False));
    assert!(act(&mut rt, on, A::Click, None));
    let tree = frame(&mut rt, 0.1)?;
    assert_eq!(tree.focus, on);
    assert_eq!(
        find(&tree, "mirror").1.toggled(),
        Some(accesskit::Toggled::True)
    );
    assert!(value.get());
    let (gain, node) = find(&tree, "volume");
    assert_eq!(node.numeric_value(), Some(24.));
    assert_eq!(node.numeric_value_step(), Some(2.));
    assert!(act(&mut rt, gain, A::Increment, None));
    assert_eq!(volume.get(), 26.);
    assert!(act(&mut rt, gain, A::Decrement, None));
    assert!(act(
        &mut rt,
        gain,
        A::SetValue,
        Some(Data::NumericValue(178.))
    ));
    assert_eq!(volume.get(), 100.);
    assert!(!act(
        &mut rt,
        gain,
        A::SetValue,
        Some(Data::NumericValue(f64::NAN))
    ));
    assert!(act(&mut rt, gain, A::Focus, None));
    assert_eq!(rt.focused(), Some("volume"));
    assert!(rt.interaction("volume").unwrap().focus_visible);
    Ok(())
}

#[test]
fn editor_graphemes_selections_undo_and_read_only() -> Result<()> {
    let before = "a👩‍💻e\u{301}\nλ end\n";
    let value = Signal::new(before.to_owned());
    let data = value.clone();
    let mut rt = runtime(move |_| {
        col![
            multiline_input(data.clone(), "Message").key("body"),
            Editor::code(data.clone(), "rust")
                .read_only(true)
                .element()
                .label("Preview")
                .key("preview"),
        ]
    });
    let tree = frame(&mut rt, 0.)?;
    let (body, node) = find(&tree, "body");
    assert_eq!(node.label(), Some("Message"));
    assert_eq!(node.role(), Role::MultilineTextInput);
    assert_eq!(node.children().len(), 3);
    let run = node.children()[0];
    let line = &tree.nodes.iter().find(|(id, _)| *id == run).unwrap().1;
    assert_eq!(line.character_lengths(), [1, 11, 3, 1]);
    let (preview, other) = find(&tree, "preview");
    assert!(other.is_read_only());
    assert!(!act(
        &mut rt,
        preview,
        A::SetValue,
        Some(Data::Value("bad".into()))
    ));
    let pos = |node, character_index| TextPosition {
        node,
        character_index,
    };
    let select = |id, end| {
        Some(Data::SetTextSelection(TextSelection {
            anchor: pos(run, 1),
            focus: pos(id, end),
        }))
    };
    assert!(!act(
        &mut rt,
        body,
        A::SetTextSelection,
        select(other.children()[0], 1)
    ));
    assert!(!act(&mut rt, body, A::SetTextSelection, select(run, 200)));
    assert!(act(
        &mut rt,
        body,
        A::SetTextSelection,
        select(node.children()[1], 1)
    ));
    let tree = frame(&mut rt, 0.1)?;
    assert_eq!(tree.focus, body);
    let consumer = accesskit_consumer::Tree::new(tree, true);
    let focus = consumer.state().focus().unwrap();
    assert_eq!(focus.document_range().text(), before);
    assert_eq!(focus.text_selection().unwrap().text(), "👩‍💻e\u{301}\nλ");
    assert!(act(
        &mut rt,
        body,
        A::ReplaceSelectedText,
        Some(Data::Value("bc".into()))
    ));
    assert_eq!(value.get(), "abc end\n");
    rt.handle(Input::shortcut(
        Key::Char("z".into()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    assert_eq!(value.get(), before);
    assert!(act(
        &mut rt,
        body,
        A::SetValue,
        Some(Data::Value("Hello".into()))
    ));
    assert_eq!(value.get(), "Hello");
    Ok(())
}

#[test]
fn long_runs_clipping_modals_and_stale_targets() -> Result<()> {
    let text = "hello ".repeat(170);
    let value = Signal::new(text.clone());
    let mut rt = runtime(move |_| {
        col![
            input(value.clone(), "Title").key("title"),
            col()
                .key("list")
                .scroll_y()
                .h(110.)
                .children((0..16).map(|i| {
                    button(format!("Item {i}"))
                        .key(format!("b{i}"))
                        .on_click(|_| {})
                })),
        ]
    });
    let tree = frame(&mut rt, 0.)?;
    let (input, node) = find(&tree, "title");
    assert!(node.children().len() >= 4);
    assert!(act(&mut rt, input, A::Focus, None));
    let consumer = accesskit_consumer::Tree::new(frame(&mut rt, 0.1)?, true);
    assert_eq!(
        consumer.state().focus().unwrap().document_range().text(),
        text
    );
    let list = find(&tree, "list").0;
    let last = find(&tree, "b15").0;
    assert!(act(
        &mut rt,
        list,
        A::SetScrollOffset,
        Some(Data::SetScrollOffset(accesskit::Point::new(0., 100.)))
    ));
    assert_eq!(rt.scroll_offset("list").unwrap().y, 50.);
    assert!(act(&mut rt, last, A::Focus, None));
    rt.show_overlay(
        button("Dismiss").key("dialog").on_click(|c| c.dismiss()),
        true,
    );
    let modal = frame(&mut rt, 0.2)?;
    assert!(!modal.nodes.iter().any(|(id, _)| *id == last));
    assert!(!act(&mut rt, last, A::Click, None));
    let dialog = find(&modal, "dialog").0;
    assert!(act(&mut rt, dialog, A::Click, None));
    frame(&mut rt, 0.3)?;
    assert!(!act(&mut rt, dialog, A::Click, None));
    assert_eq!(rt.focused(), Some("b15"));
    Ok(())
}

#[test]
fn wrapped_editors_and_readers_report_each_visual_row() -> Result<()> {
    let source =
        "Hello e\u{301} world, a sentence with several words that wraps across many lines.";
    let mut rt = runtime(move |_| {
        col![
            multiline_input(Signal::new(source.to_owned()), "Note")
                .key("edit")
                .w(154.)
                .h(200.),
            RichText::new(source).element().key("read").w(142.).h(210.)
        ]
    });
    let tree = frame(&mut rt, 0.)?;
    for key in ["edit", "read"] {
        let (id, parent) = find(&tree, key);
        let parts = parent
            .children()
            .iter()
            .map(|child| {
                tree.nodes
                    .iter()
                    .find(|n| n.0 == *child)
                    .map(|n| &n.1)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert!(parts.len() > 2, "{key} has {} visual rows", parts.len());
        let joined = parts.iter().map(|n| n.value().unwrap()).collect::<String>();
        assert_eq!(joined, source);
        assert!(
            parts
                .windows(2)
                .all(|w| w[0].bounds().unwrap().y0 < w[1].bounds().unwrap().y0)
        );
        for row in &parts {
            let characters = row.character_lengths().len();
            assert_eq!(row.character_positions().unwrap().len(), characters);
            assert_eq!(row.character_widths().unwrap().len(), characters);
        }
        let at = TextPosition {
            node: parent.children()[1],
            character_index: 1,
        };
        assert!(act(
            &mut rt,
            id,
            A::SetTextSelection,
            Some(Data::SetTextSelection(TextSelection {
                anchor: at,
                focus: at
            }))
        ));
        let after = frame(&mut rt, 0.1)?;
        assert_eq!(find(&after, key).1.text_selection().unwrap().focus, at);
    }
    Ok(())
}

#[test]
fn very_long_unwrapped_lines_stay_linked() -> Result<()> {
    let long = "z".repeat(610);
    let mut rt = runtime(move |_| input(Signal::new(long.clone()), "").key("long"));
    let tree = frame(&mut rt, 0.)?;
    let (_, parent) = find(&tree, "long");
    assert_eq!(parent.children().len(), 3);
    let middle = &tree
        .nodes
        .iter()
        .find(|n| n.0 == parent.children()[1])
        .unwrap()
        .1;
    assert_eq!(middle.previous_on_line(), Some(parent.children()[0]));
    assert_eq!(middle.next_on_line(), Some(parent.children()[2]));
    Ok(())
}

#[test]
fn checked_state_schedules_an_update_even_without_a_visible_check_mark() -> Result<()> {
    let on = Signal::new(false);
    let value = on.clone();
    let mut rt = runtime(move |_| {
        div()
            .key("meter")
            .role(Role::Switch)
            .label("Meter")
            .checked(value.clone())
            .size(90., 50.)
            .on_click(|_| {})
    });
    let first = frame(&mut rt, 0.)?;
    let (id, switch) = find(&first, "meter");
    assert_ne!(id, first.tree.as_ref().unwrap().root);
    assert_eq!(switch.toggled(), Some(accesskit::Toggled::False));
    frame(&mut rt, 0.2)?;
    on.set(true);
    assert!(rt.needs_frame(0.3));
    let next = frame(&mut rt, 0.3)?;
    assert!(!rt.stats.built && !rt.stats.layout);
    assert_eq!(rt.stats.bindings, 1);
    assert!(!rt.needs_frame(0.4));
    let (same, switch) = find(&next, "meter");
    assert_eq!(id, same);
    assert_eq!(switch.toggled(), Some(accesskit::Toggled::True));
    Ok(())
}
