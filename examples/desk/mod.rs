//! Shared by the standalone example and the bundled gallery.
use anyhow::{Context, Result, ensure};
use scraps_ui::{components::contextmenu::popup, prelude::*};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};
mod check;
mod data;
mod panels;
#[cfg(feature = "services")]
mod services;
use data::PANELS;

struct Desk {
    dock: DockArea,
    initial: Cell<bool>,
    solo: Signal<Option<String>>,
    layout_file: Signal<Option<PathBuf>>,
    status: Signal<String>,
    grid: DataGrid,
    chart: Chart,
    updates: Signal<String>,
    filter: Signal<String>,
    graph: NodeGraph,
    graph_size: Signal<Vec2>,
    graph_count: Signal<usize>,
    timeline: Timeline,
    design: Designer,
    language: Locale,
    journal: Signal<String>,
    diff: DiffView,
    #[cfg(feature = "pdf")]
    pdf: Signal<PdfViewer>,
    #[cfg(feature = "services")]
    tray: Signal<Option<Signal<TrayStatus>>>,
}

impl Desk {
    fn new(t: Theme, layout_file: Option<PathBuf>) -> Result<Rc<Self>> {
        let dock = DockArea::new("field", PANELS)?;
        let mut restored = false;
        if let Some(path) = &layout_file
            && path.try_exists()?
        {
            dock.restore(path).with_context(|| {
                format!(
                    "cannot restore {}. The file has not been changed",
                    path.display()
                )
            })?;
            restored = true;
        }
        let (chart, grid, updates) = data::observations(t)?;
        let design = Designer::new(
            "field",
            Document::parse(include_str!("assets/panel.bui.json"))?,
            t,
        )?;
        Ok(Rc::new(Self {
            dock,
            initial: Cell::new(!restored),
            solo: Signal::default(),
            layout_file: Signal::new(layout_file),
            status: Signal::new("Drag a tab to split the view  ·  Double-click to detach".into()),
            grid,
            chart,
            updates,
            filter: Signal::default(),
            graph: data::graph()?,
            graph_size: Signal::default(),
            graph_count: Signal::new(0),
            timeline: data::timeline()?,
            design,
            language: data::language()?,
            journal: Signal::default(),
            diff: DiffView::new(
                "changes",
                include_str!("assets/previous.toml"),
                include_str!("assets/current.toml"),
            ),
            #[cfg(feature = "pdf")]
            pdf: Signal::new(PdfViewer::new(
                "journal-pdf",
                PdfDocument::from_bytes(include_bytes!("assets/field-notes.pdf").to_vec())?,
            )),
            #[cfg(feature = "services")]
            tray: Signal::default(),
        }))
    }
    fn reset(&self, compact: bool) {
        self.solo.set(None);
        self.report(
            data::layout(compact).and_then(|l| self.dock.apply(l)),
            "Layout reset",
        );
    }
    fn report<T>(&self, result: Result<T>, ok: &str) {
        self.status.set(match result {
            Ok(_) => ok.to_owned(),
            Err(e) => format!("{e:#}"),
        })
    }
    fn show(&self, id: &str) {
        if self.solo.peek().is_some() && !self.dock.layout().is_floating(id) {
            self.solo.set(Some(id.to_owned()));
        }
        if let Err(e) = self.dock.show(id) {
            self.status.set(e.to_string());
        }
    }
    fn runtime(self: &Rc<Self>, t: Theme) -> Runtime {
        let desk = self.clone();
        let mut runtime = Runtime::new(t, move |ui| desk.view(ui));
        let desk = self.clone();
        runtime.shortcut_once(move |k, mods, editing, requests| {
            if k == &Key::Escape && desk.solo.peek().is_some() && !editing {
                desk.solo.set(None);
                return true;
            }
            let Key::Char(s) = k else { return false };
            if !mods.command() || mods.alt {
                return false;
            }
            if s.eq_ignore_ascii_case("w") {
                requests.push(Request::Close);
                return true;
            }
            if let Ok(n) = s.parse::<usize>()
                && (1..=PANELS.len()).contains(&n)
            {
                desk.show(PANELS[n - 1].0);
                return true;
            }
            if s.eq_ignore_ascii_case("s")
                && !editing
                && let Some(path) = &desk.layout_file.peek()
            {
                desk.report(desk.dock.save(path), "Layout saved");
                return true;
            }
            false
        });
        runtime
    }
    fn view(self: &Rc<Self>, ui: &Ui) -> Element {
        let t = ui.theme();
        let small = ui.size.x < 820. || ui.size.y < 510.;
        if self.initial.replace(false) {
            self.dock
                .apply(data::layout(small).expect("preset layout"))
                .expect("known panels");
        }
        let desk = self.clone();
        let expanded = self.solo.get().and_then(|id| {
            let desk = self.clone();
            self.dock
                .focused_element(ui, &id, move |ui, id| desk.panel(ui, id))
        });
        let view = if let Some(panel) = expanded {
            div()
                .size_full()
                .clip()
                .rounded(10.)
                .bg(t.surface)
                .border(1., t.border)
                .child(panel)
        } else {
            self.dock.element(ui, move |ui, id| desk.panel(ui, id))
        };
        let theme = t.bg.0[0] > 0.5;
        let tiny = ui.size.x < 365.;
        let toggle = self.clone();
        let panels = self.clone();
        let workspace = self.clone();
        let focused = self.solo.get();
        let mut header = row()
            .h(if small { 44. } else { 56. })
            .shrink(0.)
            .items_center()
            .gap(if tiny { 4. } else { 7. })
            .scroll_x();
        if ui.size.x > 440. {
            header = header.child(
                row![
                    mark(t.primary),
                    text("Workbench")
                        .weight(700)
                        .text_size(16.)
                        .text_color(t.fg)
                ]
                .items_center()
                .gap(10.)
                .shrink(0.),
            );
        }
        if ui.size.x > 745. {
            header = header
                .child(text(" / ").text_size(16.).text_color(t.fg_muted))
                .child(
                    text(
                        focused
                            .as_deref()
                            .and_then(|id| self.dock.title(id))
                            .unwrap_or("Silver Creek")
                            .to_owned(),
                    )
                    .text_size(14.)
                    .weight(500)
                    .text_color(t.fg_muted)
                    .shrink(0.),
                );
        }
        header = header.child(spacer());
        if focused.is_some() {
            let back = self.clone();
            header = header.child(
                tool(if tiny { "Back" } else { "All panels" }, t, true)
                    .when(tiny, |e| e.px(6.))
                    .key("desk/back")
                    .on_click(move |_| back.solo.set(None)),
            );
        }
        #[cfg(feature = "services")]
        {
            let file = self.clone();
            header = header.child(
                tool("File", t, false)
                    .when(tiny, |e| e.px(6.))
                    .key("desk/file")
                    .on_click(move |ctx| file.file_menu(ctx)),
            );
        }
        header = header
            .child(
                tool("Panels", t, false)
                    .when(tiny, |e| e.px(6.))
                    .key("desk/panels")
                    .on_click(move |ctx| panels.panel_menu(ctx)),
            )
            .child(
                tool("Layout", t, false)
                    .when(tiny, |e| e.px(6.))
                    .key("desk/workspace")
                    .on_click(move |ctx| workspace.workspace_menu(ctx, small)),
            )
            .child_if(!tiny, || {
                tool(if theme { "Dark" } else { "Light" }, t, false)
                    .key("desk/theme")
                    .on_click(move |ctx| {
                        toggle.toggle_theme(ctx);
                    })
            });
        col![header, div().flex_1().clip().child(view)]
            .size_full()
            .bg(t.bg)
            .px(if small { 6. } else { 16. })
            .pb(if small { 6. } else { 0. })
            .child_if(!small, || {
                row![
                    div().size(6., 6.).rounded(4.).bg(t.primary),
                    text(self.status.get())
                        .text_size(12.)
                        .text_color(t.fg_muted)
                        .flex_1()
                        .ellipsis(),
                    text("scrapsUI  /  Rust")
                        .text_size(12.)
                        .weight(550)
                        .text_color(t.fg_muted)
                ]
                .h(36.)
                .gap(8.)
                .items_center()
                .shrink(0.)
            })
    }
    fn panel_menu(self: &Rc<Self>, ctx: &mut EventCtx<'_>) {
        let desk = self.clone();
        let items = PANELS
            .iter()
            .enumerate()
            .map(|(i, (id, title))| {
                let floating = self.dock.layout().is_floating(id);
                let mut item = MenuItem::new(if floating {
                    format!("{title}  ↗")
                } else {
                    title.to_string()
                });
                item.shortcut = format!(
                    "{} {}",
                    if cfg!(target_os = "macos") {
                        "⌘"
                    } else {
                        "Ctrl"
                    },
                    i + 1
                );
                item
            })
            .collect();
        popup(
            ctx,
            vec2(ctx.bounds.x, ctx.bounds.bottom() + 3.),
            210.,
            items,
            move |_, i| desk.show(PANELS[i].0),
        )
    }
    fn toggle_theme(&self, ctx: &mut EventCtx<'_>) {
        let next = data::theme(ctx.theme.bg.0[0] < 0.5);
        ctx.set_theme(next);
        for (index, color) in data::series_colors(next).into_iter().enumerate() {
            let _ = self.chart.set_color(index, color);
        }
        for &(id, _) in &PANELS {
            if let Some(w) = self.dock.window(id) {
                w.set_theme(next);
            }
        }
    }
    fn workspace_menu(self: &Rc<Self>, ctx: &mut EventCtx<'_>, small: bool) {
        let desk = self.clone();
        let items = vec![
            MenuItem::new("Reset layout"),
            MenuItem::new("One tab group"),
            MenuItem::new("Dock all windows"),
            MenuItem::new("Save layout").disabled(self.layout_file.get().is_none()),
            MenuItem::new("Restore layout")
                .disabled(self.layout_file.get().as_ref().is_none_or(|p| !p.is_file())),
            MenuItem::new("Switch theme"),
        ];
        popup(
            ctx,
            vec2(ctx.bounds.x, ctx.bounds.bottom() + 3.),
            200.,
            items,
            move |ctx, i| match i {
                0 => desk.reset(small),
                1 => desk.reset(true),
                2 => {
                    desk.solo.set(None);
                    desk.dock.dock_all()
                }
                3 => {
                    if let Some(path) = &desk.layout_file.peek() {
                        desk.report(desk.dock.save(path), "Layout saved");
                    }
                }
                4 => {
                    if let Some(path) = &desk.layout_file.peek() {
                        desk.solo.set(None);
                        desk.report(desk.dock.restore(path), "Layout restored");
                    }
                }
                5 => desk.toggle_theme(ctx),
                _ => {}
            },
        )
    }
}

fn mark(accent: Color) -> Element {
    div().size(26., 26.).shrink(0.).paint(move |p| {
        let c = &mut p.canvas;
        for i in 0..3 {
            c.rect(
                Rect::new(2. + i as f32 * 8., [8., 2., 5.][i], 6., [16., 22., 13.][i]),
                3.,
                accent.opacity(1. - i as f32 * 0.14),
            );
        }
    })
}
fn tool(label: &str, t: Theme, accent: bool) -> Element {
    row![
        text(label.to_owned())
            .weight(580)
            .text_size(12.5)
            .text_color(if accent { t.primary_fg } else { t.fg })
            .ellipsis()
    ]
    .tag("button")
    .h(30.)
    .fit_width()
    .shrink(0.)
    .rounded(7.)
    .center()
    .px(11.)
    .label(label)
    .bg(if accent { t.primary } else { t.surface_alt })
    .hover_bg(if accent {
        t.primary.mix(t.fg, 0.12)
    } else {
        t.border
    })
}
pub fn options() -> Result<WindowOptions> {
    let mut o = WindowOptions::new("scrapsUI Workbench", 1240, 804);
    o.app_id = Some("io.github.naieum.scrapsUI.Gallery".into());
    o.wm_class = o.app_id.clone();
    o.min_size = Some([220, 240]);
    o.icon = Some(Image::decode(include_bytes!("../gallery/assets/icon.png"))?);
    Ok(o)
}
pub fn open(
    app: WindowManager,
    opts: WindowOptions,
    theme: Theme,
    layout: Option<PathBuf>,
    panel: Option<String>,
    language: &str,
) -> Result<WindowHandle> {
    let desk = Desk::new(theme, layout)?;
    desk.language.set_language(language)?;
    if let Some(id) = panel {
        desk.dock.dock(&id)?;
        desk.solo.set(Some(id));
    }
    mount(app, opts, theme, desk)
}
fn mount(
    app: WindowManager,
    opts: WindowOptions,
    theme: Theme,
    desk: Rc<Desk>,
) -> Result<WindowHandle> {
    let w = app.open_runtime(desk.dock.window_options(opts), desk.runtime(theme))?;
    w.on_closed(move |_| {
        if let Some(path) = &desk.layout_file.peek()
            && let Err(e) = desk.dock.save(path)
        {
            eprintln!("Could not save layout at {}: {e:#}", path.display());
        }
        desk.dock.dock_all();
    });
    Ok(w)
}

pub fn run(mut args: impl Iterator<Item = String>) -> Result<()> {
    let mut opts = options()?;
    let mut capture = None;
    let mut panel = None;
    let mut layout = None;
    let mut verify = None;
    let mut light = false;
    let mut language = "en".to_owned();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--layout" => {
                layout = Some(PathBuf::from(args.next().context("expected layout file")?))
            }
            "--capture" => {
                capture = Some(PathBuf::from(
                    args.next().context("expected capture directory")?,
                ))
            }
            "--panel" => {
                let name = args.next().context("expected panel ID")?;
                ensure!(PANELS.iter().any(|p| p.0 == name), "unknown panel {name}");
                panel = Some(name);
            }
            "--language" => {
                language = args.next().context("expected en, es or ar")?;
                ensure!(
                    matches!(language.as_str(), "en" | "es" | "ar"),
                    "unknown language {language}"
                );
            }
            "--light" => light = true,
            "--size" => {
                let size = args.next().context("expected WIDTHxHEIGHT")?;
                let (width, height) = size.split_once('x').context("expected WIDTHxHEIGHT")?;
                opts.width = width.parse()?;
                opts.height = height.parse()?;
                ensure!(
                    (1..=8192).contains(&opts.width) && (1..=8192).contains(&opts.height),
                    "invalid size"
                );
            }
            "--verify" => {
                verify = Some((
                    args.next().context("expected save or restore")?,
                    PathBuf::from(args.next().context("expected test directory")?),
                ))
            }
            "--help" => {
                println!(
                    "workbench [--layout FILE] [--panel ID] [--language en|es|ar] [--size WIDTHxHEIGHT] [--light] [--capture DIR | --verify save|restore DIR]"
                );
                println!("Panels · {}", PANELS.map(|p| p.0).join(", "));
                return Ok(());
            }
            _ if arg.starts_with("-psn_") => {}
            _ => anyhow::bail!("unknown option {arg}"),
        }
    }
    let t = data::theme(light);
    if let Some((stage, path)) = verify {
        return check::run(&stage, path, opts, t);
    }
    if let Some(path) = capture {
        let desk = Desk::new(t, layout)?;
        desk.language.set_language(&language)?;
        return render(&desk, &path, opts, t, panel.as_deref());
    }
    App::run_windows(move |app| {
        open(app, opts, t, layout, panel, &language)?;
        Ok(())
    })
}

fn render(
    desk: &Rc<Desk>,
    dir: &Path,
    opts: WindowOptions,
    t: Theme,
    only: Option<&str>,
) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut host = Embedded::new(desk.runtime(t), scraps_ui::Renderer::headless()?)?;
    let (w, h) = (opts.width, opts.height);
    let mut time = 0.;
    for id in std::iter::once("workspace").chain(PANELS.iter().map(|p| p.0)) {
        if only.is_some_and(|name| name != id) {
            continue;
        }
        desk.solo.set((id != "workspace").then(|| id.to_owned()));
        for _ in 0..4 {
            time += 0.1;
            host.runtime.frame(vec2(w as f32, h as f32), 1., time)?;
        }
        #[cfg(feature = "pdf")]
        if id == "pdf" {
            let start = std::time::Instant::now();
            while desk.pdf.peek().image().is_none() {
                ensure!(start.elapsed().as_secs() < 45, "PDF worker timed out");
                time += 0.01;
                host.runtime.frame(vec2(w as f32, h as f32), 1., time)?;
                std::thread::yield_now();
            }
        }
        time += 0.1;
        host.save(w, h, time, dir.join(format!("{id}.png")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
