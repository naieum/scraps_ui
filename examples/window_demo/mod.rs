//! The poster and its tools are ordinary, independent top-level windows.
use scraps_ui::prelude::*;
use std::{cell::RefCell, rc::Rc};

const INK: Color = rgb(0x151a21);
const PAPER: Color = rgb(0xf7f0db);
const GREEN: Color = rgb(0x99eacb);

#[derive(Clone)]
pub struct Poster {
    pub title: Signal<String>,
    pub sun: Signal<f32>,
    pub night: Signal<bool>,
    positions: Rc<RefCell<[Option<WindowPlacement>; 2]>>,
}

#[derive(Clone, Copy)]
pub enum Panel {
    Settings,
    Preview,
}

impl Default for Poster {
    fn default() -> Self {
        Self {
            title: Signal::new("Sierra Nevada".into()),
            sun: Signal::new(68.),
            night: Signal::new(false),
            positions: Rc::default(),
        }
    }
}

pub fn start(app: WindowManager) -> scraps_ui::Result<()> {
    let poster = Poster::default();
    poster.show(&app, Panel::Settings)?;
    poster.show(&app, Panel::Preview)?;
    Ok(())
}

// Install this on the demo's utility windows too, so a keyboard user can
// close the focused panel without bringing the main window back first.
pub fn close_shortcut(rt: &mut Runtime) {
    rt.shortcut_once(|key, mods, _editing, requests| {
        if mods.command() && !mods.alt && !mods.shift && matches!(key, Key::Char(s) if s == "w") {
            requests.push(Request::Close);
            return true;
        }
        false
    });
}

impl Poster {
    pub fn show(&self, app: &WindowManager, panel: Panel) -> scraps_ui::Result<WindowHandle> {
        let (key, title, size, origin) = match panel {
            Panel::Settings => ("settings", "Poster settings", [352, 478], [75, 110]),
            Panel::Preview => ("preview", "Live preview", [608, 580], [456, 110]),
        };
        let mut opts =
            WindowOptions::new(title, size[0], size[1]).app_id("io.github.naieum.scrapsUI.Gallery");
        opts.position = Some(origin);
        opts.min_size = Some([216, 230]);
        if let Some(placement) = &self.positions.borrow()[panel as usize] {
            opts = opts.with_placement(placement);
        }
        if let Some(existing) = app.get(key) {
            existing.focus();
            return Ok(existing);
        }
        let model = self.clone();
        let window = app.open_or_focus(key, opts, move |ui| match panel {
            Panel::Settings => model.settings(ui),
            Panel::Preview => model.preview(ui),
        })?;
        window.update(close_shortcut);
        let positions = self.positions.clone();
        window.on_closed(move |info| {
            positions.borrow_mut()[panel as usize] = Some(info.placement);
        });
        Ok(window)
    }

    fn bring(&self, ui: &Ui, panel: Panel) -> Element {
        let app = ui.window_handle().map(|w| w.manager());
        let (key, title) = match panel {
            Panel::Settings => ("settings", "Settings"),
            Panel::Preview => ("preview", "Preview"),
        };
        let active = app.as_ref().and_then(|m| m.get(key)).is_some();
        let poster = self.clone();
        let caption = if ui.size.x < 298. {
            title.to_owned()
        } else if active {
            format!("Focus {}", title.to_lowercase())
        } else {
            format!("Open {}", title.to_lowercase())
        };
        row()
            .key(format!("open-{key}"))
            .center()
            .gap(10.)
            .h(36.)
            .px(14.)
            .shrink(0.)
            .rounded(9.)
            .focusable()
            .cursor(Cursor::Pointer)
            .bg(GREEN)
            .hover_bg(rgb(0xbdffdf))
            .pressed_bg(rgb(0x61cca1))
            .child(text(caption).text_size(13.).weight(650).text_color(INK))
            .on_click(move |ctx| {
                if let Some(app) = &app
                    && let Err(e) = poster.show(app, panel)
                {
                    eprintln!("Opening {title} failed: {e}");
                }
                ctx.stop();
            })
    }
    fn settings(&self, ui: &Ui) -> Element {
        let tiny = ui.size.x < 300.;
        let pad = if tiny { 14. } else { 26. };
        let label = |s: &str| {
            text(s.to_owned())
                .text_size(14.)
                .text_color(rgb(0xe4e9ee))
                .weight(550)
        };
        let reset = self.clone();
        let small = ui.size.y < 414.;
        col()
            .bg(INK)
            .child(
                col().scroll_y().flex_1().child(
                    col()
                        .p(pad)
                        .gap(if small { 15. } else { 22. })
                        .shrink(0.)
                        .child(
                            col![
                                text("PRINT STUDIO")
                                    .letter_spacing(1.7)
                                    .text_size(11.)
                                    .weight(650)
                                    .text_color(GREEN),
                                text("Poster settings")
                                    .text_color(Color::WHITE)
                                    .weight(675)
                                    .text_size(if tiny { 21. } else { 26. })
                                    .letter_spacing(-0.6)
                            ]
                            .gap(6.),
                        )
                        .child(
                            col![
                                label("Title"),
                                input(self.title.clone(), "Enter a title")
                                    .key("title")
                                    .h(43.)
                                    .full_width()
                            ]
                            .gap(9.),
                        )
                        .child(
                            col![
                                row![
                                    label("Sun position"),
                                    spacer(),
                                    text(format!("{:.0}%", self.sun.get()))
                                        .mono()
                                        .text_size(13.)
                                        .text_color(GREEN)
                                ]
                                .items_center(),
                                slider(self.sun.clone(), 12., 88., 1.)
                                    .key("sun")
                                    .full_width()
                            ]
                            .gap(6.),
                        )
                        .child(
                            row![
                                label("Night sky"),
                                spacer(),
                                switch(self.night.clone()).key("night")
                            ]
                            .items_center(),
                        )
                        .child_if(!small && !tiny, || {
                            text("Changes appear in the preview window as you edit.")
                                .text_size(13.)
                                .text_color(rgb(0xaeb9c4))
                                .line_height(19.)
                        }),
                ),
            )
            .child(div().h(1.).bg(rgb(0x303843)).shrink(0.))
            .child(
                row![
                    text("Reset")
                        .key("reset")
                        .text_size(13.)
                        .text_color(rgb(0xe5eaf0))
                        .weight(600)
                        .focusable()
                        .cursor(Cursor::Pointer)
                        .py(9.)
                        .on_click(move |_| {
                            reset.title.set("Sierra Nevada".into());
                            reset.sun.set(68.);
                            reset.night.set(false);
                        }),
                    spacer(),
                    self.bring(ui, Panel::Preview)
                ]
                .px(pad)
                .h(if small { 58. } else { 76. })
                .shrink(0.)
                .items_center(),
            )
    }

    pub(super) fn preview(&self, ui: &Ui) -> Element {
        let sun = self.sun.clone();
        let night = self.night.clone();
        let compact = ui.size.y < 370. || ui.size.x < 360.;
        let margin = if compact { 11. } else { 20. };
        let heading = self.title.get();
        let caption = if heading.trim().is_empty() {
            "Untitled"
        } else {
            heading.trim()
        };
        let type_size =
            ((ui.size.x - margin * 2.) / (caption.chars().count() as f32 * 0.59).max(5.)).clamp(
                if compact { 16. } else { 23. },
                if compact { 32. } else { 58. },
            );
        col()
            .bg(INK)
            .child(
                col()
                    .key("poster")
                    .flex_1()
                    .bg(PAPER)
                    .p(margin)
                    .gap(margin)
                    .child(div().flex_1().clip().paint(move |c| {
                        landscape(c, sun.get() / 100., night.get());
                    }))
                    .child(
                        col()
                            .shrink(0.)
                            .gap(4.)
                            .child(
                                text(caption.to_owned())
                                    .key("caption")
                                    .weight(730)
                                    .letter_spacing(-type_size * 0.044)
                                    .text_size(type_size)
                                    .text_color(rgb(0x17353a))
                                    .ellipsis(),
                            )
                            .child_if(!compact, || {
                                row![
                                    text("CALIFORNIA")
                                        .text_size(11.)
                                        .letter_spacing(2.1)
                                        .weight(690)
                                        .text_color(rgb(0x1e5155)),
                                    spacer(),
                                    text("37°44′ N   119°35′ W")
                                        .text_size(11.)
                                        .mono()
                                        .text_color(rgb(0x4a6660))
                                ]
                            }),
                    ),
            )
            .child(
                row![
                    row![
                        div().size(7., 7.).rounded(4.).bg(GREEN),
                        text("Live").text_size(13.).text_color(GREEN).weight(600)
                    ]
                    .items_center()
                    .gap(7.),
                    spacer(),
                    self.bring(ui, Panel::Settings)
                ]
                .items_center()
                .h(if compact { 52. } else { 64. })
                .shrink(0.)
                .px(margin),
            )
    }
}

fn landscape(c: &mut PaintCtx<'_>, sun: f32, night: bool) {
    let (w, h) = (c.bounds.w, c.bounds.h);
    if w <= 0. || h <= 0. {
        return;
    }
    let canvas = &mut c.canvas;
    let sky = if night {
        (0x122841, 0x667e9c)
    } else {
        (0xe88b5d, 0xffdc94)
    };
    canvas.rect(
        Rect::new(0., 0., w, h),
        0.,
        Brush::linear(rgb(sky.0), rgb(sky.1), 90.),
    );
    if night {
        for i in 0..70 {
            let x = ((i * 139 + 17) % 503) as f32 / 503.;
            let y = ((i * 281 + i * i * 13) % 491) as f32 / 491.;
            canvas.circle(
                vec2(x * w, y * h * 0.64),
                if i % 7 == 0 { 1.2 } else { 0.7 },
                PAPER.opacity(0.75),
            );
        }
    }
    let center = vec2(w * sun, h * 0.315);
    let r = w.min(h) * 0.167;
    canvas.circle(center, r, if night { rgb(0xd9e8eb) } else { rgb(0xffefb8) });
    if night {
        canvas.circle(center + vec2(r * 0.34, -r * 0.19), r * 0.85, rgb(0x2f4762));
    }
    let hills = if night {
        [0x4c617c, 0x384c67, 0x263d52, 0x162d40, 0x0b202e]
    } else {
        [0xd46d4f, 0xaf5041, 0x77413a, 0x285052, 0x14373d]
    };
    // Each ridge has a separate silhouette and a subtle, deterministic edge.
    let ridges: [&[f32]; 5] = [
        &[
            0.36, 0.30, 0.42, 0.20, 0.32, 0.41, 0.37, 0.44, 0.35, 0.21, 0.32,
        ],
        &[
            0.23, 0.39, 0.43, 0.52, 0.41, 0.56, 0.60, 0.43, 0.47, 0.34, 0.31,
        ],
        &[
            0.48, 0.51, 0.47, 0.53, 0.61, 0.65, 0.59, 0.52, 0.49, 0.54, 0.48,
        ],
        &[
            0.43, 0.56, 0.60, 0.67, 0.72, 0.74, 0.71, 0.68, 0.60, 0.62, 0.57,
        ],
        &[
            0.68, 0.74, 0.77, 0.81, 0.85, 0.87, 0.82, 0.81, 0.75, 0.68, 0.65,
        ],
    ];
    for (layer, heights) in ridges.iter().enumerate() {
        let mut points = vec![vec2(0., h)];
        for i in 0..=60 {
            let k = (i / 6).min(9);
            let t = (i - k * 6) as f32 / 6.;
            let y = heights[k] * (1. - t)
                + heights[k + 1] * t
                + 0.007 * ((layer * 11 + i * 5) as f32).sin();
            points.push(vec2(w * i as f32 / 60., y * h));
        }
        points.push(vec2(w, h));
        canvas.polygon(&points, rgb(hills[layer]));
    }
    for (from, to, base) in [(0., 0.43, 0.686), (0.62, 1., 0.66)] {
        for i in 0..34 {
            let f = i as f32 / 33.;
            let x = (from + (to - from) * f) * w;
            let slope = if from == 0. { f } else { 1. - f };
            let y = h * (base + 0.205 * slope);
            let height =
                h * (0.07 + 0.092 * (1. - slope)) * (0.52 + 0.45 * (i as f32 * 3.86).sin().abs());
            let color = rgb(hills[4]);
            canvas.line(vec2(x, y + 0.03 * h), vec2(x, y - height), 1.5, color);
            for layer in 0..3 {
                let d = layer as f32;
                let half = height * (0.09 + 0.026 * d);
                let top = y - height * (1. - 0.21 * d);
                canvas.polygon(
                    &[
                        vec2(x, top),
                        vec2(x - half, top + height * 0.45),
                        vec2(x + half, top + height * 0.45),
                    ],
                    color,
                );
            }
        }
    }
}
