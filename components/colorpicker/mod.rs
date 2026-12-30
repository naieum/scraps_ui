use super::shared;
use crate::prelude::*;
use anyhow::Result;
use std::{cell::Cell, rc::Rc};

/// HSV controls share one straight-alpha color signal. The last hue and
/// saturation are retained while the current value is on the gray axis.
#[derive(Clone)]
pub struct ColorPicker {
    pub value: Signal<Color>,
    pub props: Props,
    memory: Rc<Cell<[f32; 3]>>,
    draft: Signal<String>,
    synced: Rc<Cell<Color>>,
}
fn digits(color: Color) -> String {
    color.hex()[1..].to_string()
}
impl ColorPicker {
    pub fn new(value: Signal<Color>) -> Self {
        let color = value.peek();
        Self {
            memory: Rc::new(Cell::new(color.to_hsv())),
            draft: Signal::new(digits(color)),
            synced: Rc::new(Cell::new(color)),
            value,
            props: Props::new(),
        }
    }
    pub fn with_alpha(mut self) -> Self {
        self.props = self.props.set("show_alpha", true);
        self
    }
    pub fn compact(mut self) -> Self {
        self.props = self.props.set("compact", true);
        self
    }
    pub fn named(mut self, name: &str) -> Self {
        self.props = self.props.set("key", name);
        self
    }
    fn part(&self, e: Element, part: &str) -> Element {
        if let Some(key) = self.props.key() {
            e.key(format!("{key}.{part}"))
        } else {
            e
        }
    }
    fn enabled(&self, key: &str) -> bool {
        self.props.get(key).is_none() || self.props.boolean(key)
    }
    fn size(&self, key: &str, normal: f32, compact: f32) -> f32 {
        shared::num(
            &self.props,
            key,
            if self.props.boolean("compact") {
                compact
            } else {
                normal
            },
        )
    }
    fn hsv(&self) -> [f32; 3] {
        let [mut h, mut s, v] = self.value.get().to_hsv();
        let old = self.memory.get();
        if s < 1e-5 {
            h = old[0];
        }
        if v < 1e-5 {
            s = old[1];
        }
        [h, s, v]
    }
    fn update(&self, ctx: &mut EventCtx<'_>, value: Color) {
        if value != self.value.peek() {
            self.value.set(value);
            ctx.change(value);
        }
        ctx.stop();
    }
    fn set(&self, ctx: &mut EventCtx<'_>, hsv: [f32; 3], alpha: f32) {
        self.memory.set(hsv);
        let [h, s, v] = hsv;
        self.update(ctx, Color::hsv(h, s, v).with_alpha(alpha));
    }
    fn control(&self, t: Theme, channel: usize) -> Element {
        let input = self.clone();
        let render = self.clone();
        let p = &self.props;
        let name = ["gradient", "hue", "alpha"][channel];
        let n = |suffix: &str, normal: f32, compact: f32| {
            self.size(&format!("{name}_{suffix}"), normal, compact)
        };
        let fg = |suffix: &str, fallback| p.color(&format!("{name}_{suffix}"), t, fallback);
        let field = channel == 0;
        let height = if field {
            n("height", 150., 64.)
        } else {
            n("height", 20., 14.)
        };
        let track_height = if field {
            height
        } else {
            n("track_height", 14., 10.)
        };
        let thumb_w = if field {
            n("thumb_size", 13., 11.)
        } else {
            n("thumb_width", 8., 6.)
        };
        let thumb_h = if field {
            thumb_w
        } else {
            n("thumb_height", 20., 14.)
        };
        let thumb_size = vec2(thumb_w, thumb_h);
        let base = if field {
            PartStyle::new(Color::TRANSPARENT, n("radius", 10., 7.)).border(0., t.border)
        } else {
            PartStyle::new(t.surface_alt, track_height * 0.5).border(1., t.border)
        };
        let track = base.resolve(p, t, ["gradient", "hue_track", "alpha_track"][channel]);
        let mut thumb = PartStyle::new(fg("thumb_color", t.fg), thumb_w.min(thumb_h) * 0.5)
            .border(if field { 2. } else { 1. }, t.surface);
        if self.enabled(&format!("{name}_thumb_shadow")) {
            thumb.shadow = Some(Shadow::sm(t));
        }
        let thumb = thumb.resolve(p, t, &format!("{name}_thumb"));
        let a = fg("checker_color_a", t.surface);
        let b = fg("checker_color_b", t.surface_alt);
        let e = div()
            .h(height)
            .label(["Saturation and value", "Hue", "Alpha"][channel])
            .corners(track.corners)
            .focusable()
            .cursor(Cursor::Crosshair)
            .shrink(0.)
            .on_event(move |ctx, event| {
                let mut hsv = input.hsv();
                let mut alpha = input.value.peek().alpha();
                let delta = if ctx.modifiers.shift { 0.1 } else { 0.01 };
                match event {
                    Event::Down(Button::Primary) | Event::Drag { .. } | Event::Move
                        if !matches!(event, Event::Move) || ctx.interaction.pressed =>
                    {
                        let f = (ctx.local / ctx.rect.extent().max(Vec2::ONE))
                            .clamp(Vec2::ZERO, Vec2::ONE);
                        match channel {
                            0 => {
                                hsv[1] = f.x;
                                hsv[2] = 1. - f.y;
                            }
                            1 => hsv[0] = f.x * 359.999,
                            _ => alpha = f.x,
                        }
                    }
                    Event::KeyDown(k) => {
                        let change = match k {
                            Key::Up | Key::Right => delta,
                            Key::Down | Key::Left => -delta,
                            Key::Home => -1.,
                            Key::End => 1.,
                            _ => return,
                        };
                        match channel {
                            0 => {
                                let idx = if matches!(k, Key::Up | Key::Down) {
                                    2
                                } else {
                                    1
                                };
                                hsv[idx] = (hsv[idx] + change).clamp(0., 1.);
                            }
                            1 => hsv[0] = (hsv[0] + change * 360.).clamp(0., 359.999),
                            _ => alpha = (alpha + change).clamp(0., 1.),
                        }
                    }
                    _ => return,
                }
                input.set(ctx, hsv, alpha);
            });
        self.part(e, ["field", "hue", "alpha"][channel])
            .paint(move |ctx| {
                if track.animated() || thumb.animated() {
                    ctx.animate(60.);
                }
                let [h, s, v] = render.hsv();
                let value = render.value.get();
                let c = &mut ctx.canvas;
                let h_track = track_height.min(ctx.bounds.h);
                let r = Rect::new(0., (ctx.bounds.h - h_track) * 0.5, ctx.bounds.w, h_track);
                if let Some(shadow) = track.shadow {
                    c.shadow(r, track.corners, shadow);
                }
                c.save();
                c.opacity(track.opacity.unwrap_or(1.));
                c.clip_rounded(r, track.corners);
                let pos = match channel {
                    0 => {
                        c.rect(
                            r,
                            0.,
                            Brush::linear(Color::WHITE, Color::hsv(h, 1., 1.), 0.),
                        );
                        c.rect(r, 0., Brush::linear(Color::TRANSPARENT, Color::BLACK, 90.));
                        vec2(r.w * s, r.h * (1. - v))
                    }
                    1 => {
                        let stops = (0..=6)
                            .map(|i| (i as f32 / 6., Color::hsv(60. * i as f32, 1., 1.)))
                            .collect();
                        c.rect(
                            r,
                            0.,
                            Brush::Linear {
                                from: Vec2::ZERO,
                                to: Vec2::X,
                                stops,
                            },
                        );
                        vec2(h / 360. * r.w, r.center().y)
                    }
                    _ => {
                        let cell = (r.h * 0.5).max(3.);
                        for y in 0..2 {
                            for x in 0..((r.w / cell).ceil() as usize).min(4096) {
                                c.rect(
                                    Rect::new(x as f32 * cell, r.y + y as f32 * cell, cell, cell),
                                    0.,
                                    if (x + y) % 2 == 0 { a } else { b },
                                );
                            }
                        }
                        c.rect(
                            r,
                            0.,
                            Brush::linear(value.with_alpha(0.), value.with_alpha(1.), 0.),
                        );
                        vec2(value.alpha() * r.w, r.center().y)
                    }
                };
                if !matches!(track.fill,Brush::Solid(v) if v.alpha()==0.) {
                    c.scope(|c| {
                        c.opacity(0.16);
                        c.rect(r, 0., track.fill.clone());
                    });
                }
                c.restore();
                if track.width > 0. {
                    c.scope(|c| {
                        c.opacity(track.opacity.unwrap_or(1.));
                        c.box_brush(
                            r,
                            track.corners,
                            Color::TRANSPARENT,
                            track.stroke.clone(),
                            track.width,
                        );
                    });
                }
                if let Some(beam) = track.beam {
                    c.border_beam(r, track.corners, beam, ctx.time);
                }
                let pos = pos - thumb_size * 0.5;
                thumb.draw(c, Rect::new(pos.x, pos.y, thumb_w, thumb_h), ctx.time);
            })
    }
    fn preview(&self, t: Theme) -> Element {
        let value = self.value.clone();
        let skin = PartStyle::new(Color::TRANSPARENT, self.size("preview_radius", 9., 6.))
            .border(1., t.border)
            .resolve(&self.props, t, "preview");
        self.part(
            skin.apply(div().shrink(0.).h(self.size("preview_height", 36., 24.)))
                .bind(move |e| {
                    if matches!(skin.fill, Brush::Solid(_)) {
                        e.visual.fill = value.get().into();
                    }
                }),
            "preview",
        )
    }
    fn copy(&self, t: Theme) -> Element {
        let p = &self.props;
        let size = self.size("copy_button_size", 28., 24.);
        let icon = self.size("copy_icon_size", 18., 14.);
        let fg = p.color("copy_icon_color", t, t.fg_muted);
        let value = self.value.clone();
        let e = div()
            .size(size, size)
            .shrink(0.)
            .rounded(self.size("copy_radius", 5., 4.))
            .label("Copy hex")
            .tooltip("Copy hex color", 0.35)
            .hover_bg(p.color("copy_hover_background", t, t.surface_alt))
            .paint(move |c| {
                let r = Rect::new(
                    (c.bounds.w - icon) * 0.5,
                    (c.bounds.h - icon) * 0.5,
                    icon * 0.66,
                    icon * 0.72,
                );
                let pos = r.origin() + vec2(icon * 0.25, 0.);
                let x = r.right() + icon * 0.25;
                c.canvas.polyline(
                    &[
                        vec2(pos.x, r.y + icon * 0.12),
                        pos,
                        vec2(x, r.y),
                        vec2(x, r.bottom()),
                        vec2(r.right() + icon * 0.15, r.bottom()),
                    ],
                    1.35,
                    fg,
                );
                c.canvas
                    .stroke_rect(r.offset(vec2(0., icon * 0.22)), 2., 1.35, fg);
            })
            .on_click(move |ctx| ctx.copy(value.peek().hex()));
        self.part(PartStyle::decorate(e, p, t, "copy"), "copy")
    }
    fn hex(&self, t: Theme) -> Element {
        let p = &self.props;
        let size = self.size("input_font_size", 13., 11.);
        let h = self.size("input_height", 40., 26.);
        let mut ed = Editor::new(self.draft.clone(), crate::editor::Mode::SingleLine);
        ed.props = Props::new()
            .set("size", size)
            .set("text_color", p.color("input_text_color", t, t.fg).hex())
            .set("padding_x", 1.)
            .set("border_width", 0.)
            .set("background", "transparent");
        let render = self.clone();
        let edit = self.clone();
        let e = ed
            .element()
            .h(h)
            .flex_1()
            .bind(move |_| {
                let color = render.value.get();
                if render.synced.replace(color) != color {
                    render.draft.set(digits(color));
                }
            })
            .on_event(move |ctx, event| match event {
                Event::Change(Change::Text(s)) | Event::Submit(s) => {
                    let v = s.trim().trim_start_matches('#');
                    if (v.len() == 6 || v.len() == 3 && matches!(event, Event::Submit(_)))
                        && let Ok(color) = v.parse::<Color>()
                    {
                        let color = color.with_alpha(edit.value.peek().alpha());
                        edit.memory.set(color.to_hsv());
                        edit.synced.set(color);
                        edit.update(ctx, color);
                    }
                    if matches!(event, Event::Submit(_)) {
                        edit.draft.set(digits(edit.value.peek()));
                    }
                    ctx.stop();
                }
                Event::Blur | Event::KeyDown(Key::Escape) => {
                    edit.draft.set(digits(edit.value.peek()))
                }
                _ => (),
            });
        let mut line = row()
            .items_center()
            .shrink(0.)
            .h(h)
            .px(self.size("input_padding_x", 10., 6.))
            .gap(self.size("input_gap", 8., 5.))
            .child(text("#").text_size(size).text_color(p.color(
                "input_prefix_color",
                t,
                t.fg_muted,
            )))
            .child(self.part(e, "hex"));
        if self.enabled("show_copy") {
            line = line.child(self.copy(t));
        }
        let style = PartStyle::new(t.surface_alt, self.size("input_radius", 9., 6.))
            .border(self.size("input_border_width", 1.5, 1.), t.border)
            .resolve(p, t, "input");
        self.part(style.apply(line), "hex_row")
    }
    fn presets(&self, t: Theme) -> Element {
        let p = &self.props;
        let mut colors = shared::string_list(p, "presets")
            .iter()
            .filter_map(|v| t.color(v))
            .collect::<Vec<_>>();
        if colors.is_empty() {
            colors = [
                0x101114, 0x59606d, 0x9da5ae, 0xeeeeef, 0xffffff, 0xc26453, 0xea975c, 0xe8c665,
                0x86bb86, 0x4eaba1, 0xad8cce, 0xd27294,
            ]
            .map(rgb)
            .to_vec();
        }
        let gap = self.size("preset_gap", 8., 5.);
        let size = self.size("preset_swatch_size", 26., 20.);
        let columns = p.number("preset_columns").clamp(0., 128.) as u16;
        let mut list = row().gap(gap).wrap().shrink(0.);
        if columns > 0 {
            list = list.grid_cols(columns);
        }
        for (i, c) in colors.into_iter().take(512).enumerate() {
            let v = self.value.clone();
            let picker = self.clone();
            let base = PartStyle::new(c, self.size("preset_swatch_radius", 8., 5.))
                .border(1., t.border)
                .resolve(p, t, "preset_swatch")
                .resolve(p, t, "preset");
            let mut hover = base.clone();
            hover.stroke = t.fg_muted.into();
            hover = hover.resolve(p, t, "preset_hover");
            let mut selected = base.clone();
            selected.stroke = t.primary.into();
            selected.width = 2.;
            selected = selected.resolve(p, t, "preset_active");
            let swatch = div()
                .size(size, size)
                .shrink(0.)
                .corners(base.corners)
                .label(c.hex())
                .tooltip(c.hex(), 0.3)
                .paint(move |ctx| {
                    let active = v.get().bytes()[..3] == c.bytes()[..3];
                    let skin = if active {
                        &selected
                    } else if ctx.interaction.hovered {
                        &hover
                    } else {
                        &base
                    };
                    if skin.animated() {
                        ctx.animate(60.);
                    }
                    skin.draw(ctx.canvas, ctx.bounds, ctx.time);
                })
                .on_click(move |ctx| {
                    let color = c.with_alpha(picker.value.peek().alpha());
                    picker.memory.set(color.to_hsv());
                    picker.update(ctx, color);
                });
            list = list.child(self.part(swatch, &format!("preset.{i}")));
        }
        self.part(list, "presets")
    }
    pub fn element(self, t: Theme) -> Element {
        let p = &self.props;
        let mut panel = col()
            .tag("colorpicker")
            .w(p.positive("width", 280.))
            .p(self.size("panel_padding", 14., 8.))
            .gap(self.size("panel_gap", 11., 5.))
            .disabled(p.boolean("disabled"));
        let mut skin =
            PartStyle::new(t.surface, self.size("panel_radius", 12., 7.)).border(1., t.border);
        if self.enabled("panel_shadow") {
            skin.shadow = Some(Shadow::md(t));
        }
        panel = skin.resolve(p, t, "panel").apply(panel);
        if p.boolean("show_preview") {
            panel = panel.child(self.preview(t));
        }
        if self.enabled("show_gradient") {
            panel = panel.child(self.control(t, 0));
        }
        if self.enabled("show_hue_slider") {
            panel = panel.child(self.control(t, 1));
        }
        if p.boolean("show_alpha") {
            panel = panel.child(self.control(t, 2));
        }
        if self.enabled("show_hex") {
            panel = panel.child(self.hex(t));
        } else if self.enabled("show_copy") {
            panel = panel.child(self.copy(t));
        }
        if self.enabled("show_presets") {
            panel = panel.child(self.presets(t));
        }
        if let Some(key) = p.key() {
            panel = panel.key(key);
        }
        panel
    }
}
pub fn color_picker(value: Signal<Color>, theme: Theme) -> Element {
    ColorPicker::new(value).element(theme)
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let key = ui.state_key("colorpicker", p);
    let mut color = p.color("value", ui.theme, ui.theme.primary);
    if p.has("alpha") {
        color = color.with_alpha(p.number("alpha"));
    }
    let value = p.signal(ui, &key, "value", color);
    if p.is_controlled("alpha") {
        value.set(value.peek().with_alpha(p.number("alpha")));
    }
    let mut picker = ui
        .state
        .get_or_init(format!("{key}/picker"), || ColorPicker::new(value))
        .peek();
    picker.props = p.clone();
    Ok(picker.element(ui.theme))
}
