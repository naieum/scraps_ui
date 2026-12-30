use super::*;

pub const GUIDE: &str = include_str!("../assets/guide.md");
const RUST: &str = include_str!("../../hello.rs");
pub fn echo(ui: &Ui) -> Terminal {
    ui.state
        .get_or_init("echo", || {
            let terminal = Terminal::new(80, 20, 2048);
            terminal.feed("\x1b[1;36mscrapsUI\x1b[0m  \x1b[90m/ VT100\x1b[0m\r\n\r\n");
            terminal
                .feed("\x1b[32mLocal echo\x1b[0m  Type to test input. No shell is running.\r\n");
            terminal.feed("Enter starts a line. Ctrl+L clears the screen.\r\n\r\n");
            for k in 0..16 {
                terminal.feed(format!("\x1b[48;5;{k}m   "));
            }
            terminal.feed("\x1b[0m\r\n\r\n\x1b[32m› \x1b[0m");
            let write = terminal.writer();
            terminal.on_input(move |bytes| match bytes {
                b"\r" | b"\n" => write("\r\n\x1b[32m› \x1b[0m".as_bytes()),
                b"\x0c" => write("\x1b[2J\x1b[H\x1b[32m› \x1b[0m".as_bytes()),
                b"\x7f" | b"\x08" => write(b"\x08 \x08"),
                _ => write(bytes),
            });
            terminal
        })
        .peek()
}

const FILES: [&str; 3] = ["guide.md", "main.rs", "Terminal"];

#[derive(Clone)]
enum Document {
    Source(Signal<String>, EditorSession),
    Console(Terminal),
}

fn document(ui: &Ui, page: usize) -> Document {
    if page == 2 {
        return Document::Console(echo(ui));
    }
    let session = ui
        .state
        .get_or_init(format!("editor/{page}"), EditorSession::default)
        .peek();
    Document::Source(
        ui.state.get_or_init(format!("buffer/{page}"), || {
            if page == 0 {
                GUIDE.to_owned()
            } else {
                RUST.to_owned()
            }
        }),
        session,
    )
}

pub(crate) fn panel_key(owner: &WindowHandle, page: usize) -> String {
    // The same file name in a second editor window is a different document.
    format!("gallery/{}/file/{page}", owner.id())
}

fn available(ui: &Ui) -> Vec<usize> {
    let owner = ui.window_handle();
    (0..FILES.len())
        .filter(|&i| {
            owner
                .as_ref()
                .is_none_or(|w| w.manager().get(&panel_key(w, i)).is_none())
        })
        .collect()
}

fn current(ui: &Ui, visible: &[usize]) -> Option<usize> {
    let selected = ui.signal("file", 0usize).get();
    visible
        .iter()
        .find(|&&i| i == selected)
        .or_else(|| visible.first())
        .copied()
}

pub fn detach_current(ui: &Ui) -> Result<()> {
    let Some(page) = current(ui, &available(ui)) else {
        return Ok(());
    };
    detach(ui, page)
}

pub fn detach(ui: &Ui, page: usize) -> Result<()> {
    let Some(owner) = ui.window_handle() else {
        return Ok(());
    };
    let app = owner.manager();
    let key = panel_key(&owner, page);
    if let Some(window) = app.get(&key) {
        window.focus();
        return Ok(());
    }
    let doc = document(ui, page);
    let placement = ui.signal(format!("file-placement/{page}"), None::<WindowPlacement>);
    let selected = ui.signal("file", 0usize);
    let mut options = window_options()?;
    options.title = format!("{} · scrapsUI", FILES[page]);
    options.width = if page == 0 { 940 } else { 700 };
    options.height = 510;
    if let Some(saved) = placement.peek() {
        options = options.with_placement(&saved);
    }
    let window = app.open_or_focus(key, options, move |ui| {
        let t = ui.theme();
        let narrow = ui.size.x < 400.;
        let mut head = row().items_center().gap(8.);
        if owner.is_open() {
            head = head.child(
                row()
                    .key("dock")
                    .label("Return to editor")
                    .gap(6.)
                    .items_center()
                    .rounded(8.)
                    .px(8.)
                    .h(32.)
                    .bg(t.surface_alt)
                    .hover_bg(t.border)
                    .child(glyph("dock", 17., t.primary))
                    .child_if(!narrow, || label("Dock", 13., t.primary).weight(600))
                    .tooltip("Return to the original editor", 0.4)
                    .on_click(|c| c.request(Request::Close)),
            );
        }
        head = head.child_if(!narrow || page == 2, || {
            label(FILES[page], 14., t.fg).weight(600)
        });
        content(ui, page, &doc, head, false)
            .p(if narrow { 9. } else { 18. })
            .bg(t.bg)
    })?;
    window.set_theme(ui.theme());
    window.update(crate::demo::close_shortcut);
    window.on_closed(move |info| {
        placement.set(Some(info.placement));
        selected.set(page);
    });
    Ok(())
}

fn should_detach(bounds: Rect, pointer: Vec2, window: Vec2) -> bool {
    pointer.y < bounds.y - 12.
        || pointer.y > bounds.bottom() + 12.
        || pointer.x < 0.
        || pointer.x > window.x
}

pub fn editor(ui: &Ui) -> Element {
    let t = ui.theme();
    let selected = ui.signal("file", 0usize);
    let visible = available(ui);
    let Some(page) = current(ui, &visible) else {
        let owner = ui
            .window_handle()
            .expect("only native windows can detach tabs");
        return card(t)
            .center()
            .gap(16.)
            .child(title(
                "All tabs are in windows",
                if ui.size.x < 300. { 15. } else { 20. },
                t.fg,
            ))
            .child(primary("Dock all", t).key("dock-all").on_click(move |_| {
                for i in 0..FILES.len() {
                    if let Some(w) = owner.manager().get(&panel_key(&owner, i)) {
                        w.close();
                    }
                }
            }));
    };
    let small = compact(ui);
    let tiny = ui.size.x < 410.;
    let native = ui.window_handle().is_some();
    let tabs = if ui.size.x < 320. {
        select(
            Signal::new(FILES[page].to_owned()),
            visible.into_iter().map(|i| FILES[i]),
        )
        .key("file-menu")
        .w((ui.size.x - 100.).clamp(106., 162.))
        .h(32.)
        .on_change(move |_, v| {
            if let Change::Text(name) = v
                && let Some(i) = FILES.iter().position(|f| *f == name)
            {
                selected.set(i)
            }
        })
    } else {
        row()
            .gap(5.)
            .p(4.)
            .rounded(10.)
            .bg(t.surface)
            .children(visible.into_iter().map(|i| {
                let v = selected.clone();
                let active = i == page;
                row()
                    .key(format!("file/{i}"))
                    .items_center()
                    .gap(8.)
                    .px(if tiny {
                        6.
                    } else if small {
                        10.
                    } else {
                        16.
                    })
                    .py(if small { 6. } else { 8. })
                    .rounded(8.)
                    .hover_bg(t.surface_alt)
                    .when(active, |e| e.bg(t.surface_alt))
                    .child_if(active && !tiny, || dot(t.primary))
                    .child(label(
                        FILES[i],
                        if tiny { 12. } else { 14. },
                        if active { t.fg } else { t.fg_muted },
                    ))
                    .on_click(move |_| v.set(i))
                    .when(native, |e| {
                        e.tooltip("Drag out or double-click to detach", 0.6)
                            .on_event(move |ctx, event| {
                                if *event == Event::DoubleClick
                                    || (*event == Event::DragEnd
                                        && should_detach(ctx.bounds, ctx.pointer, ctx.window))
                                {
                                    ctx.request(Request::Custom(format!("detach/{i}")));
                                }
                            })
                    })
            }))
    };
    content(ui, page, &document(ui, page), tabs, native)
}

fn content(ui: &Ui, page: usize, doc: &Document, tabs: Element, can_detach: bool) -> Element {
    let t = ui.theme();
    let small = compact(ui);
    let tiny = ui.size.x < 410.;
    let preview = ui.signal("read-guide", false);
    let is_doc = page == 0;
    let mut tools = row().items_center().gap(if small { 4. } else { 12. });
    let body = if let Document::Console(term) = doc {
        let term = term.clone();
        tools = tools.child_if(!small, || caption(t, "Local echo")).child(
            small_button(t, "reset", "Clear screen").on_click({
                let t = term.clone();
                move |_| {
                    let _ = t.send(b"\x0c");
                }
            }),
        );
        term.with_props(
            Props::new()
                .set("font_size", 15.)
                .set("padding", if small { 10 } else { 22 })
                .set("cols", 0)
                .set("rows", 0),
        )
        .unwrap()
        .key("terminal")
        .rounded(14.)
        .border(1., t.border)
    } else {
        let Document::Source(source, session) = doc else {
            unreachable!()
        };
        let mut field = Editor::code(source.clone(), if is_doc { "md" } else { "rust" });
        let map = ui.signal("show-minimap", true);
        field.minimap = !is_doc && map.get();
        field.cursor = ui.signal(format!("cursor/{page}"), CursorPosition::default());
        field.props = Props::new()
            .set("border_width", 0)
            .set("size", 14)
            .set("caret_line_animation", "slide");
        let cursor = field.cursor.clone();
        if !is_doc {
            tools = tools
                .child_if(!small, || label("Minimap", 14., t.fg_muted))
                .child(switch(map).key("map-switch").tooltip("Minimap", 0.4))
                .child(div().w(1.).h(24.).bg(t.border));
        }
        tools = tools
            .child_if(!small, || {
                label("", 13., t.fg_muted).mono().bind_text(cursor)
            })
            .child_if(small && is_doc, || {
                let reading = preview.get();
                let flip = preview.clone();
                row()
                    .gap(5.)
                    .px(8.)
                    .h(32.)
                    .items_center()
                    .bg(t.surface_alt)
                    .rounded(8.)
                    .key("file/preview")
                    .child(label(
                        if reading { "Edit" } else { "Preview" },
                        if tiny { 12. } else { 13. },
                        t.primary,
                    ))
                    .on_click(move |_| flip.set(!reading))
            })
            .child_if(!tiny, || {
                small_button(t, "copy", "Copy source")
                    .key("copy-source")
                    .on_click({
                        let code = source.clone();
                        move |c| c.copy(code.peek())
                    })
            });
        let code = card(t).child(
            field
                .element_with_session(session.clone())
                .flex_1()
                .key(format!("source/{page}")),
        );
        if is_doc {
            let rendered = card(t).child(
                col()
                    .scroll_y()
                    .flex_1()
                    .key("markdown-preview")
                    .child(markdown(ui, source.get()).shrink(0.).p(25.)),
            );
            if small {
                if preview.get() { rendered } else { code }
            } else {
                split(
                    Axis::Horizontal,
                    ui.signal("split-text", 0.475),
                    code,
                    rendered,
                )
            }
        } else {
            code
        }
    };
    if can_detach && ui.size.x >= 490. {
        tools = tools.child(
            small_button(t, "detach", "Detach tab  ·  Ctrl / Cmd + Shift + D")
                .key("detach-tab")
                .on_click(move |c| c.request(Request::Custom(format!("detach/{page}")))),
        );
    }
    col()
        .gap(if small { 10. } else { 17. })
        .child(
            row()
                .items_center()
                .child(tabs)
                .child(spacer())
                .child(tools),
        )
        .child(body.flex_1())
}
