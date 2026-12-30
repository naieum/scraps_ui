//! The inspector uses the public framework API. It can also be embedded as a pane.
use super::{Command, Snapshot};
use crate::{NodeInfo, prelude::*};
use anyhow::{Context, Result};
use std::{
    io::{BufRead, Write},
    rc::Rc,
    sync::Arc,
};
pub type SendCommand = Rc<dyn Fn(Command)>;
const INK: u32 = 0xe7e9ef;
const DIM: u32 = 0x949cae;
const BORDER: u32 = 0x2c2e38;
const PANEL: u32 = 0x17191f;
const BG: u32 = 0x111218;
const ACCENT: u32 = 0x63e0bc;
const BAD: u32 = 0xff8875;
fn label(value: impl Into<Text>) -> Element {
    text(value).text_size(12.).text_color(rgb(DIM))
}
fn action(s: &str, active: bool, command: Command, send: &SendCommand) -> Element {
    let send = send.clone();
    chip(s, active).on_click(move |_| send(command.clone()))
}
fn chip(s: &str, active: bool) -> Element {
    row()
        .px(12.)
        .h(30.)
        .center()
        .rounded(6.)
        .bg(rgb(if active { ACCENT } else { BORDER }))
        .hover_bg(rgb(if active { 0x84ebca } else { 0x383c47 }))
        .focusable()
        .cursor(Cursor::Pointer)
        .label(s)
        .child(
            text(s)
                .weight(580)
                .text_size(12.)
                .text_color(rgb(if active { BG } else { INK })),
        )
}
fn heading(s: &str) -> Element {
    label(s).text_size(11.).weight(650).letter_spacing(1.)
}
fn name(n: &NodeInfo) -> String {
    if n.key.starts_with("$auto/") {
        n.text
            .as_deref()
            .unwrap_or_else(|| n.label.as_deref().unwrap_or_default())
            .replace('\n', " ")
    } else {
        n.key.clone()
    }
}
fn row_item(n: &NodeInfo, selected: bool, c: &mut PaintCtx) {
    let r = c.bounds;
    if selected {
        c.canvas.rect(r, 5., 0x233d38);
    } else if c.interaction.hovered && r.contains(c.interaction.pointer) {
        c.canvas.rect(r, 5., 0x252833);
    }
    let x = 10. + (n.depth as f32 * 13.).min(r.w * 0.5);
    let fg = rgb(if n.overflow_px > 0. {
        BAD
    } else if selected {
        ACCENT
    } else if !n.visible {
        DIM
    } else {
        INK
    });
    let y = r.y + 5.;
    for depth in 0..n.depth.min(16) {
        let a = vec2(14. + depth as f32 * 13., r.y);
        if a.x < x {
            c.canvas.line(a, a + vec2(0., r.h), 1., rgb(BORDER));
        }
    }
    if n.overflow_px > 0. {
        c.canvas.label(vec2(x, y), "!", 12., fg);
    } else {
        c.canvas.circle(
            vec2(x + 4., y + 8.),
            3.,
            if selected { fg } else { fg.opacity(0.55) },
        );
    }
    let t = Text::styled(n.tag.clone(), TextStyle::new(12., fg).mono().single_line());
    let w = c.text.layout(&t, None).size.x.min(r.w - x - 14.);
    c.canvas.text(Rect::new(x + 13., y, w + 2., 20.), t, fg);
    let left = x + w + 35.;
    if left < r.w - 10. {
        c.canvas.text(
            Rect::new(left, y, r.w - left - 8., 20.),
            Text::styled(name(n), TextStyle::new(12., rgb(DIM)).single_line()),
            rgb(DIM),
        );
    }
}
fn tree(ui: &Ui, s: &Arc<Snapshot>, send: &SendCommand) -> Element {
    let query = ui.signal("filter", String::new());
    let q = query.get().trim().to_lowercase();
    let rows = s
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| {
            q.is_empty() || n.tag.to_lowercase().contains(&q) || name(n).to_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let count = rows.len();
    let a = s.clone();
    let b = s.clone();
    let visible = rows.clone();
    let send = send.clone();
    let view = virtual_list(count, 27., move |i, c| {
        let n = &a.nodes[visible[i]];
        row_item(n, a.selected.as_ref() == Some(&n.key), c);
    })
    .cursor(Cursor::Pointer)
    .key("inspector-tree")
    .flex_1()
    .on_click(move |ctx| {
        if let Some(&i) =
            rows.get(((ctx.local.y + ctx.interaction.scroll.y) / 27.).floor() as usize)
        {
            send(Command::Select(Some(b.nodes[i].key.clone())));
        }
    });
    col()
        .w(pct(42.))
        .min_w(270.)
        .when(ui.size.x < 650., |e| e.min_w(0.).full_width())
        .bg(rgb(PANEL))
        .p(12.)
        .gap(10.)
        .child(
            row()
                .items_center()
                .child(heading("ELEMENTS"))
                .child(spacer())
                .child(label(count.to_string()).mono()),
        )
        .child(
            input(query, "Filter by tag, key or text")
                .h(34.)
                .key("devtools-filter"),
        )
        .child(view)
}
fn prop(key: &str, v: impl Into<Text>) -> Element {
    row()
        .items_center()
        .h(23.)
        .shrink(0.)
        .child(label(key).w(90.))
        .child(
            text(v)
                .text_size(12.)
                .mono()
                .text_color(rgb(INK))
                .ellipsis()
                .flex_1(),
        )
}
fn details(n: &NodeInfo, send: &SendCommand) -> Element {
    let [t, r, b, l] = n.padding;
    let q = n.rect;
    col()
        .gap(3.)
        .scroll_y()
        .flex_1()
        .child(
            row()
                .items_center()
                .gap(6.)
                .shrink(0.)
                .child(
                    text(&*n.tag)
                        .weight(630)
                        .text_size(15.)
                        .text_color(rgb(INK)),
                )
                .child(label(name(n)).ellipsis().flex_1())
                .child(action(
                    "Reveal",
                    false,
                    Command::Reveal(n.key.clone()),
                    send,
                )),
        )
        .child(prop(
            "Bounds",
            format!("{:.1}, {:.1}     {:.1} × {:.1}", q.x, q.y, q.w, q.h),
        ))
        .child(prop(
            "Layout",
            format!("{}     gap {:.0} {:.0}", n.direction, n.gap.x, n.gap.y),
        ))
        .child(prop("Padding", format!("{t:.0}  {r:.0}  {b:.0}  {l:.0}")))
        .child(prop(
            "Fill",
            format!("{}   {:.0}%", n.fill.hex(), n.fill.alpha() * 100.),
        ))
        .child(prop(
            "Radius",
            n.radius.map(|v| format!("{v:.0}")).join("  "),
        ))
        .child(prop(
            "Scroll",
            format!(
                "{:.0}, {:.0}   /   {:.0}, {:.0}",
                n.scroll.x, n.scroll.y, n.max_scroll.x, n.max_scroll.y
            ),
        ))
        .child(prop(
            "Input",
            if n.disabled {
                "disabled"
            } else if n.focused {
                "focused"
            } else if n.focusable {
                "focusable"
            } else {
                "passive"
            },
        ))
        .child_if(n.overflow_px > 0., || {
            prop("Overflow", format!("+{:.1} px", n.overflow_px))
        })
}
fn wireframe(s: &Arc<Snapshot>, send: &SendCommand) -> Element {
    fn fit(r: Rect, size: Vec2) -> (Vec2, f32) {
        let k = (r.inset(15.).extent() / size.max(Vec2::ONE))
            .min_element()
            .max(0.001);
        (r.center() - size * k * 0.5, k)
    }
    let a = s.clone();
    let b = s.clone();
    let send = send.clone();
    div()
        .h(pct(43.))
        .min_h(125.)
        .rounded(7.)
        .bg(rgb(BG))
        .clip()
        .cursor(Cursor::Crosshair)
        .paint(move |ctx| {
            let (offset, k) = fit(ctx.bounds, a.size);
            let mut selected = None;
            for n in &a.nodes {
                let rect = n.rect.intersect(n.clip);
                if !n.visible || rect.is_empty() {
                    continue;
                }
                let p = offset + rect.origin() * k;
                let r = Rect::new(p.x, p.y, rect.w * k, rect.h * k);
                if a.selected.as_ref() == Some(&n.key) {
                    selected = Some(r);
                }
                ctx.canvas.box_style(
                    r,
                    [2.; 4],
                    n.fill.opacity(0.5),
                    if n.overflow_px > 0. {
                        rgb(BAD)
                    } else {
                        rgba(0x909dbc, 105)
                    },
                    1.,
                );
            }
            if let Some(r) = selected {
                ctx.canvas
                    .box_style(r, [2.; 4], rgba(ACCENT, 40), rgb(ACCENT), 1.5);
            }
        })
        .on_click(move |ctx| {
            let (offset, k) = fit(ctx.bounds, b.size);
            let point = (ctx.local - offset) / k;
            let key = b
                .nodes
                .iter()
                .rev()
                .find(|n| n.visible && n.rect.intersect(n.clip).contains(point))
                .map(|n| n.key.clone());
            send(Command::Select(key));
        })
}
/// A virtualized tree, layout preview, properties pane and bounded console.
fn console_panel(s: &Snapshot, send: &SendCommand) -> Element {
    col()
        .p(14.)
        .flex_1()
        .gap(10.)
        .child(
            row()
                .items_center()
                .child(heading("CONSOLE"))
                .child(spacer())
                .child(action("Clear log", false, Command::ClearConsole, send)),
        )
        .child(
            col()
                .scroll(ScrollOptions {
                    auto_bottom: true,
                    ..Default::default()
                })
                .flex_1()
                .gap(5.)
                .children(s.console.iter().map(|v| {
                    text(&**v)
                        .mono()
                        .text_size(12.)
                        .text_color(rgb(INK))
                        .shrink(0.)
                })),
        )
}

fn layout_panel(s: &Arc<Snapshot>, send: &SendCommand, details: Element, short: bool) -> Element {
    col()
        .flex_1()
        .p(if short { 8. } else { 14. })
        .gap(if short { 6. } else { 12. })
        .bg(rgb(PANEL))
        .child_if(!short, || {
            row()
                .items_center()
                .child(heading("LAYOUT"))
                .child(spacer())
                .child(
                    label(format!(
                        "{:.0} × {:.0}  @ {:.2}x",
                        s.size.x, s.size.y, s.scale
                    ))
                    .mono(),
                )
        })
        .child(
            wireframe(s, send)
                .key("devtools-wireframe")
                .when(short, |e| e.min_h(55.).h(pct(38.))),
        )
        .child(details)
}

// A tiled inspector can be much narrower than the window it describes.
// Each tool remains accessible without a minimum width for two sidebars.
fn compact_panel(ui: &Ui, s: Arc<Snapshot>, send: SendCommand, details: Element) -> Element {
    let tab = ui.signal("inspector-tab", 0usize);
    let page = tab.get();
    let controls = row().gap(5.).children(
        [
            action(
                if s.picking { "Stop" } else { "Pick" },
                s.picking,
                Command::Pick(!s.picking),
                &send,
            ),
            action("Bounds", s.overlay, Command::Overlay(!s.overlay), &send),
            action("Clear", false, Command::Select(None), &send),
        ]
        .map(|v| v.flex_1().px(3.)),
    );
    let tabs = row()
        .gap(5.)
        .children(
            ["Tree", "Layout", "Console"]
                .into_iter()
                .enumerate()
                .map(|(i, name)| {
                    let switch = tab.clone();
                    chip(name, page == i)
                        .flex_1()
                        .px(3.)
                        .key(format!("inspector-tab/{i}"))
                        .on_click(move |_| switch.set(i))
                }),
        );
    let content = match page {
        1 => layout_panel(&s, &send, details, ui.size.y < 490.),
        2 => console_panel(&s, &send),
        _ => {
            let select: SendCommand = Rc::new(move |cmd| {
                if matches!(cmd, Command::Select(Some(_))) {
                    tab.set(1);
                }
                send(cmd);
            });
            tree(ui, &s, &select).flex_1()
        }
    };
    col()
        .gap(1.)
        .bg(rgb(BG))
        .child(
            col()
                .bg(rgb(PANEL))
                .shrink(0.)
                .gap(5.)
                .p(7.)
                .child(controls)
                .child(tabs),
        )
        .child(content)
        .child_if(ui.size.y >= 340., || {
            row()
                .h(25.)
                .px(10.)
                .items_center()
                .gap(10.)
                .child(label(format!("{} nodes", s.stats.nodes)))
                .child(spacer())
                .child(label(format!("{} ops", s.stats.commands)).mono())
        })
}
pub fn panel(ui: &Ui, s: Arc<Snapshot>, send: SendCommand) -> Element {
    let console = ui.signal("devtools-console", false);
    let active = console.get();
    let show = console.clone();
    let overflow = s.nodes.iter().filter(|n| n.overflow_px > 0.).count();
    let head = row()
        .h(58.)
        .shrink(0.)
        .items_center()
        .gap(8.)
        .px(16.)
        .bg(rgb(PANEL))
        .child(
            text("Inspector")
                .weight(650)
                .text_size(16.)
                .text_color(rgb(INK)),
        )
        .child(label(&*s.title).ellipsis().flex_1())
        .child(action(
            if s.picking { "Picking…" } else { "Pick" },
            s.picking,
            Command::Pick(!s.picking),
            &send,
        ))
        .child(action(
            "Bounds",
            s.overlay,
            Command::Overlay(!s.overlay),
            &send,
        ))
        .child(action("Clear", false, Command::Select(None), &send))
        .child(
            row()
                .h(30.)
                .px(10.)
                .center()
                .rounded(6.)
                .bg(rgb(if active { 0x233d38 } else { BORDER }))
                .hover_bg(rgb(0x363a45))
                .cursor(Cursor::Pointer)
                .child(
                    label(format!("Console  {}", s.console.len())).text_color(rgb(if active {
                        ACCENT
                    } else {
                        INK
                    })),
                )
                .on_click(move |_| show.set(!active)),
        );
    let selected = s
        .selected
        .as_ref()
        .or(s.hovered.as_ref())
        .and_then(|key| s.nodes.iter().find(|n| &n.key == key))
        .or_else(|| s.nodes.first());
    let details = selected.map_or_else(|| label("Waiting for the host…"), |n| details(n, &send));
    if ui.size.x < 650. {
        return compact_panel(ui, s, send, details);
    }
    let body = if active {
        console_panel(&s, &send)
    } else {
        row()
            .flex_1()
            .gap(1.)
            .bg(rgb(BORDER))
            .child(tree(ui, &s, &send))
            .child(layout_panel(&s, &send, details, ui.size.y < 440.))
    };
    let footer = row()
        .items_center()
        .px(14.)
        .gap(18.)
        .h(32.)
        .shrink(0.)
        .child(
            label(format!("#{}   {}", s.sequence, s.update))
                .mono()
                .text_color(rgb(ACCENT)),
        )
        .child(label(format!("{} nodes", s.stats.nodes)))
        .child(label(format!("{} operations", s.stats.commands)))
        .child_if(s.renderer.is_some(), || {
            let r = s.renderer.unwrap();
            label(format!("{} draws   ·   {} passes", r.draws, r.passes))
        })
        .child(spacer())
        .child(
            label(format!("{overflow} overflow")).text_color(rgb(if overflow == 0 {
                DIM
            } else {
                BAD
            })),
        );
    col()
        .bg(rgb(BG))
        .gap(1.)
        .child(head)
        .child(body)
        .child(footer)
}
pub fn run(mut options: WindowOptions, first: Option<Snapshot>, pipe: bool) -> Result<()> {
    let live = Signal::new(Arc::new(first.unwrap_or_default()));
    let closed = Signal::new(false);
    let capture = options.screenshot.is_some();
    if capture {
        options.exit_after_frames = Some(3);
    }
    if pipe {
        let incoming = live.clone();
        let ended = closed.clone();
        let read = |line: &str| serde_json::from_str::<Snapshot>(line);
        if capture {
            let input = std::io::stdin()
                .lock()
                .lines()
                .next()
                .context("missing snapshot")??;
            incoming.replace(Arc::new(read(&input)?));
        } else {
            std::thread::Builder::new()
                .name("scraps_ui-inspector-input".into())
                .spawn(move || {
                    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                        match read(&line) {
                            Ok(s) => {
                                incoming.replace(Arc::new(s));
                            }
                            Err(e) => eprintln!("inspector input: {e}"),
                        }
                    }
                    ended.set(true);
                })?;
        }
    }
    let local = live.clone();
    let send: SendCommand = Rc::new(move |cmd| {
        if pipe {
            let mut output = std::io::stdout().lock();
            if let Ok(msg) = serde_json::to_string(&cmd) {
                let _ = writeln!(output, "{msg}");
                let _ = output.flush();
            }
        } else {
            local.update(|frame| {
                let frame = Arc::make_mut(frame);
                match cmd {
                    Command::Select(key) => frame.selected = key,
                    Command::Reveal(key) => frame.selected = Some(key),
                    Command::Pick(on) => frame.picking = on,
                    Command::Overlay(on) => frame.overlay = on,
                    Command::ClearConsole => frame.console.clear(),
                    Command::Close => (),
                }
            });
        }
    });
    options.allow_devtools = false;
    App::run(options, Theme::dark(), move |ui| {
        if closed.get() {
            ui.request(Request::Close);
        }
        panel(ui, live.get(), send.clone())
    })
}
