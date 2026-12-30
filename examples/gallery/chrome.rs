use super::*;
pub const MINT: Color = rgb(0x88eac1);
pub fn palette(dark: bool) -> Theme {
    if dark {
        Theme {
            bg: rgb(0x101216),
            surface: rgb(0x191c21),
            surface_alt: rgb(0x24282f),
            border: rgb(0x30343b),
            fg: rgb(0xf2f5f6),
            fg_muted: rgb(0xa0a7b2),
            primary: MINT,
            primary_fg: rgb(0x122720),
            success: MINT,
            ..Theme::dark()
        }
    } else {
        Theme {
            bg: rgb(0xf2f4f6),
            surface: Color::WHITE,
            surface_alt: rgb(0xe7edf0),
            border: rgb(0xd8dfe4),
            fg: rgb(0x151c22),
            fg_muted: rgb(0x5b6875),
            primary: rgb(0x087352),
            success: rgb(0x087352),
            ..Theme::light()
        }
    }
}

pub fn label(s: impl Into<String>, size: f32, color: Color) -> Element {
    text(s.into())
        .text_wrap(false)
        .weight(500)
        .text_size(size)
        .text_color(color)
}
pub fn title(s: impl Into<String>, size: f32, color: Color) -> Element {
    label(s, size, color)
        .weight(650)
        .letter_spacing(-0.02 * size)
}
pub fn separator(t: Theme) -> Element {
    div().h(1.).bg(t.border).shrink(0.)
}
pub fn dot(c: Color) -> Element {
    div().size(7., 7.).rounded(4.).bg(c).shrink(0.)
}
pub fn card(t: Theme) -> Element {
    col().bg(t.surface).border(1., t.border).rounded(16.).clip()
}
pub fn action(t: Theme, name: &str, icon: &'static str) -> Element {
    row()
        .center()
        .gap(8.)
        .px(16.)
        .h(40.)
        .shrink(0.)
        .rounded(9.)
        .bg(t.primary)
        .hover_bg(t.primary.mix(t.fg, 0.1))
        .pressed_bg(t.primary.mix(t.bg, 0.12))
        .child(glyph(icon, 17., t.primary_fg))
        .child(label(name, 14., t.primary_fg).weight(620))
}
pub fn small_button(t: Theme, id: &'static str, help: &str) -> Element {
    div()
        .size(34., 34.)
        .center()
        .rounded(9.)
        .hover_bg(t.surface_alt)
        .tooltip(help, 0.4)
        .child(glyph(id, 19., t.fg_muted))
}

pub fn glyph(name: &'static str, size: f32, color: Color) -> Element {
    div()
        .size(size, size)
        .shrink(0.)
        .pointer_events(false)
        .paint(move |c| {
            let p = &mut *c.canvas;
            p.scale(size / 24., size / 24.);
            let line = |p: &mut Canvas, xy: &[(f32, f32)]| {
                p.polyline(
                    &xy.iter().map(|&(x, y)| vec2(x, y)).collect::<Vec<_>>(),
                    1.85,
                    color,
                )
            };
            let center = vec2(12., 12.);
            match name {
                "logo" => {
                    p.polygon(
                        &[
                            vec2(1., 19.),
                            vec2(1., 9.),
                            vec2(3., 5.),
                            vec2(8., 2.),
                            vec2(8., 10.),
                        ],
                        color,
                    );
                    p.polygon(
                        &[
                            vec2(1., 22.),
                            vec2(7., 13.),
                            vec2(14., 8.),
                            vec2(21., 7.),
                            vec2(18., 14.),
                            vec2(11., 18.),
                        ],
                        color,
                    );
                    p.polygon(
                        &[
                            vec2(5., 23.),
                            vec2(19., 17.),
                            vec2(23., 16.),
                            vec2(20., 21.),
                            vec2(15., 23.),
                        ],
                        color,
                    );
                }
                "sun" => {
                    p.ring(center, 4.2, 1.8, color);
                    for i in 0..8 {
                        let v = Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_4);
                        p.line(center + v * 7.5, center + v * 10., 1.8, color);
                    }
                }
                "moon" => {
                    p.arc(center, 9., -1.79, -4.16, 1.8, color);
                    p.arc(vec2(18., 7.), 8.8, 1.29, 2.24, 1.8, color);
                }
                "sliders" => {
                    for (x, y) in [(8., 5.), (16., 12.), (10., 19.)] {
                        p.line(vec2(2., y), vec2(x - 2.5, y), 1.7, color);
                        p.line(vec2(x + 2.5, y), vec2(22., y), 1.7, color);
                        p.ring(vec2(x, y), 2.35, 1.7, color);
                    }
                }
                "detach" => {
                    line(p, &[(11., 4.), (4., 4.), (4., 20.), (20., 20.), (20., 13.)]);
                    line(p, &[(10., 14.), (21., 3.)]);
                    line(p, &[(14., 3.), (21., 3.), (21., 10.)]);
                }
                "dock" => {
                    line(p, &[(11., 4.), (4., 4.), (4., 20.), (20., 20.), (20., 13.)]);
                    line(p, &[(10., 14.), (21., 3.)]);
                    line(p, &[(10., 7.), (10., 14.), (17., 14.)]);
                }
                "copy" => {
                    p.stroke_rect(Rect::new(8., 8., 12., 13.), 2., 1.8, color);
                    line(p, &[(5., 16.), (3., 16.), (3., 3.), (15., 3.), (15., 5.)]);
                }
                "check" => line(p, &[(4., 12.), (10., 18.), (20., 6.)]),
                "play" => p.polygon(&[vec2(6., 3.), vec2(21., 12.), vec2(6., 21.)], color),
                "pause" => {
                    for x in [5., 14.] {
                        p.rect(Rect::new(x, 4., 5., 16.), 1.3, color);
                    }
                }
                "reset" => {
                    p.arc(center, 8.6, 3.59, 5.39, 1.9, color);
                    line(p, &[(3., 3.), (3., 9.), (9., 9.)]);
                }
                "expand" | "contract" => {
                    for _ in 0..4 {
                        if name == "expand" {
                            line(p, &[(3., 9.), (3., 3.), (9., 3.)]);
                        } else {
                            line(p, &[(3., 9.), (9., 9.), (9., 3.)]);
                        }
                        p.translate(24., 0.);
                        p.rotate(std::f32::consts::FRAC_PI_2);
                    }
                }
                "prev" => line(p, &[(15., 5.), (8., 12.), (15., 19.)]),
                "next" => line(p, &[(9., 5.), (16., 12.), (9., 19.)]),
                "code" => {
                    line(p, &[(7., 6.), (1., 12.), (7., 18.)]);
                    line(p, &[(17., 6.), (23., 12.), (17., 18.)]);
                    line(p, &[(14., 3.), (10., 21.)]);
                }
                "monitor" => {
                    p.stroke_rect(Rect::new(2., 3.5, 20., 14.), 2., 1.7, color);
                    line(p, &[(12., 18.), (12., 21.)]);
                    line(p, &[(7., 21.), (17., 21.)]);
                }
                "arrow" => {
                    line(p, &[(3., 12.), (21., 12.)]);
                    line(p, &[(15., 6.), (21., 12.), (15., 18.)]);
                }
                "search" => {
                    p.ring(vec2(10., 10.), 7., 1.8, color);
                    line(p, &[(15., 15.), (21., 21.)]);
                }
                _ => {}
            }
        })
}
pub fn header(ui: &Ui, page: Signal<usize>, active: usize) -> Element {
    let t = ui.theme();
    let dark = t.bg.0[0] < 0.5;
    let narrow = ui.size.x < 1000.;
    let small = compact(ui);
    let short = ui.size.x < 585.;
    let mini = ui.size.x < 445.;
    let brand = row()
        .key("brand-workbench")
        .label("Open Workbench")
        .cursor(Cursor::Pointer)
        .tooltip("Open Workbench   ·   Ctrl / Cmd + 7", 0.45)
        .on_click(|c| c.request(Request::Custom("workbench".into())))
        .items_center()
        .gap(10.)
        .child(glyph("logo", if small { 23. } else { 29. }, t.primary))
        .child_if(!small, || {
            title("scrapsUI", 21., t.fg)
                .weight(710)
                .letter_spacing(-0.95)
        })
        .child_if(!narrow, || {
            div()
                .px(7.)
                .py(3.)
                .bg(t.surface_alt)
                .rounded(5.)
                .child(label("Rust", 11., t.fg_muted).weight(650))
        });
    let nav = if mini {
        let current = Signal::new(PAGES[active].1.to_string());
        select(current, PAGES.map(|p| p.1))
            .w((ui.size.x - 98.).clamp(102., 164.))
            .h(34.)
            .key("page-menu")
            .on_change(move |_, value| {
                if let Change::Text(name) = value
                    && let Some(i) = PAGES.iter().position(|p| p.1 == name)
                {
                    page.set(i);
                }
            })
    } else {
        row()
            .full_height()
            .gap(if narrow { 2. } else { 12. })
            .children(PAGES.iter().enumerate().map(|(i, &(id, name))| {
                let selected = i == active;
                let caption = if short {
                    ["Studio", "Surfaces", "3D", "Motion", "Editor", "Catalog"][i]
                } else {
                    name
                };
                let v = page.clone();
                div()
                    .key(format!("nav/{id}"))
                    .center()
                    .px(if short {
                        6.
                    } else if narrow {
                        9.
                    } else {
                        13.
                    })
                    .focus_ring(false)
                    .child(
                        label(
                            caption,
                            if short {
                                12.
                            } else if small {
                                13.
                            } else {
                                14.
                            },
                            if selected { t.primary } else { t.fg_muted },
                        )
                        .weight(if selected { 650 } else { 540 }),
                    )
                    .paint(move |c| {
                        if selected || c.interaction.hover > 0. {
                            let r = c.bounds;
                            c.canvas.rect(
                                Rect::new(7., r.h - 2., r.w - 14., 2.),
                                1.,
                                if selected {
                                    t.primary
                                } else {
                                    t.fg_muted.opacity(c.interaction.hover)
                                },
                            );
                        }
                    })
                    .on_click(move |_| v.set(i))
                    .tooltip(format!("{}   ·   Ctrl / Cmd + {}", name, i + 1), 0.85)
            }))
    };
    col()
        .shrink(0.)
        .child(
            row()
                .h(if small || ui.size.y < 540. { 48. } else { 69. })
                .px(if small {
                    12.
                } else if narrow {
                    18.
                } else {
                    32.
                })
                .items_center()
                .child(brand)
                .child(spacer())
                .child(nav)
                .child(spacer())
                .child(
                    small_button(t, if dark { "sun" } else { "moon" }, "Switch theme")
                        .key("theme")
                        .on_click(move |c| c.set_theme(palette(!dark))),
                ),
        )
        .child(separator(t))
}
pub fn footer(ui: &Ui) -> Element {
    let t = ui.theme();
    let muted = t.fg_muted.mix(t.bg, 0.16);
    let hint = |key: &str, action: &str| {
        row()
            .items_center()
            .gap(7.)
            .child(
                div()
                    .px(5.)
                    .rounded(4.)
                    .border(1., t.border)
                    .child(label(key, 11., muted).mono()),
            )
            .child(label(action, 12., muted))
    };
    row()
        .px(if ui.size.x < 1000. { 20. } else { 32. })
        .h(50.)
        .shrink(0.)
        .items_center()
        .gap(12.)
        .child(glyph("monitor", 16., muted))
        .child(label("WebGPU", 12., muted))
        .child(label("·", 14., muted))
        .child(label(format!("{} × {}", ui.size.x, ui.size.y), 12., muted))
        .child(label(format!("{}×", ui.scale), 12., muted))
        .child(spacer())
        .child_if(ui.size.x > 965. && ui.window_handle().is_some(), || {
            label("Workbench ↗", 13., t.primary)
                .key("open-workbench")
                .cursor(Cursor::Pointer)
                .tooltip("Ctrl / Cmd + 7", 0.45)
                .weight(600)
                .py(8.)
                .on_click(|c| c.request(Request::Custom("workbench".into())))
        })
        .child_if(ui.size.x > 795. && ui.window_handle().is_some(), || {
            hint(
                if cfg!(target_os = "macos") {
                    "Cmd N"
                } else {
                    "Ctrl N"
                },
                "New window",
            )
            .key("new-window")
            .py(8.)
            .cursor(Cursor::Pointer)
            .on_click(|c| c.request(Request::Custom("new-window".into())))
        })
        .child(hint("F11", "Layout"))
        .child(hint("F12", "Inspector"))
}
