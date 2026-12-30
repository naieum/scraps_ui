use super::shared;
use crate::prelude::*;
use anyhow::Result;
use std::rc::Rc;

#[derive(Debug, Copy, Clone)]
pub struct Scale {
    pub min: f32,
    pub max: f32,
    pub step: f32,
}
impl Scale {
    pub fn new(a: f32, b: f32, step: f32) -> Self {
        let a = if a.is_finite() { a } else { 0. };
        let b = if b.is_finite() { b } else { 100. };
        Self {
            min: a.min(b),
            max: if a == b { a + 1. } else { a.max(b) },
            step: if step.is_finite() { step.max(0.) } else { 0. },
        }
    }
    pub fn clamp(self, x: f32) -> f32 {
        if x.is_finite() {
            x.clamp(self.min, self.max)
        } else {
            self.min
        }
    }
    pub fn snap(self, value: f32) -> f32 {
        let v = self.clamp(value);
        if self.step <= 0. || v == self.min || v == self.max {
            return v;
        }
        let low = self.min as f64;
        let step = self.step as f64;
        self.clamp((low + ((v as f64 - low) / step).round() * step) as f32)
    }
    pub fn fraction(self, x: f32) -> f32 {
        if self.max == self.min {
            0.
        } else {
            (self.clamp(x) - self.min) / (self.max - self.min)
        }
    }
    pub fn normalize(self, values: [f32; 2], sep: f32) -> [f32; 2] {
        let [a, b] = values.map(|x| self.clamp(x));
        let sep = sep.clamp(0., self.max - self.min);
        let a0 = a.min(b).min(self.max - sep);
        [a0, a.max(b).max(a0 + sep).min(self.max)]
    }
    pub fn set(self, current: [f32; 2], index: usize, requested: f32, sep: f32) -> [f32; 2] {
        let sep = sep.clamp(0., self.max - self.min);
        let [a, b] = self.normalize(current, sep);
        let mut v = self.snap(requested);
        if index == 0 {
            let limit = b - sep;
            if self.step > 0. && v > limit {
                v = self.min + ((limit - self.min) / self.step + 1e-6).floor() * self.step;
            }
            [self.clamp(v.min(limit)), b]
        } else {
            let limit = a + sep;
            if self.step > 0. && v < limit {
                v = self.min + ((limit - self.min) / self.step - 1e-6).ceil() * self.step;
            }
            [a, self.clamp(v.max(limit))]
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    pub value: f32,
    pub label: String,
}
impl Tick {
    pub fn parse_csv(source: &str) -> Vec<Self> {
        source
            .split([',', '|', '\n'])
            .filter_map(|entry| {
                let (v, label) = entry.split_once([':', '=']).unwrap_or((entry, ""));
                let value = v.trim().parse::<f32>().ok()?;
                value.is_finite().then(|| Self {
                    value,
                    label: label.trim().to_string(),
                })
            })
            .take(512)
            .collect()
    }
}
#[derive(Clone)]
pub struct Slider {
    pub formatter: Option<Rc<dyn Fn(f32) -> String>>,
    pub value: Signal<f32>,
    pub upper: Option<Signal<f32>>,
    pub scale: Scale,
    pub min_separation: f32,
    pub vertical: bool,
    pub inverted: bool,
    pub rtl: bool,
    pub props: Props,
}
pub fn slider(value: Signal<f32>, min: f32, max: f32, step: f32) -> Element {
    Slider::new(value, min, max, step).element()
}
pub fn range_slider(
    lower: Signal<f32>,
    upper: Signal<f32>,
    min: f32,
    max: f32,
    step: f32,
) -> Element {
    Slider::new(lower, min, max, step)
        .range(upper, 0.)
        .element()
}
impl Slider {
    pub fn new(value: Signal<f32>, min: f32, max: f32, step: f32) -> Self {
        Self {
            formatter: None,
            value,
            upper: None,
            scale: Scale::new(min, max, step),
            min_separation: 0.,
            vertical: false,
            inverted: false,
            rtl: false,
            props: Props::new(),
        }
    }
    pub fn range(mut self, upper: Signal<f32>, separation: f32) -> Self {
        self.upper = Some(upper);
        self.min_separation = separation;
        self
    }
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }
    pub fn ticks(mut self, count: usize) -> Self {
        self.props = self.props.set("show_ticks", true).set("tick_count", count);
        self
    }
    pub fn values(&self) -> [f32; 2] {
        if let Some(u) = &self.upper {
            self.scale
                .normalize([self.value.get(), u.get()], self.min_separation)
        } else {
            [self.scale.clamp(self.value.get()), self.scale.max]
        }
    }
    pub fn format_with(mut self, f: impl Fn(f32) -> String + 'static) -> Self {
        self.formatter = Some(Rc::new(f));
        self
    }
    pub fn marks(&self) -> Vec<Tick> {
        let p = &self.props;
        let explicit = Tick::parse_csv(p.string("ticks"));
        if !explicit.is_empty() {
            return explicit;
        }
        if !p.boolean("show_ticks") && !p.boolean("show_tick_labels") {
            return vec![];
        }
        let count = p.positive("tick_count", 5.).clamp(2., 512.) as usize;
        (0..count)
            .map(|i| Tick {
                value: self.scale.min
                    + (self.scale.max - self.scale.min) * i as f32 / (count - 1) as f32,
                label: String::new(),
            })
            .collect()
    }
    pub fn format(&self, value: f32) -> String {
        if let Some(f) = &self.formatter {
            return f(value);
        }
        let p = &self.props;
        let digits = if p.get("decimals").is_some() && p.number("decimals") >= 0. {
            p.number("decimals").min(8.) as usize
        } else if self.scale.step == 0. {
            2
        } else {
            self.scale
                .step
                .to_string()
                .split_once('.')
                .map_or(0, |(_, s)| s.len().min(7))
        };
        let mut v = format!("{value:.digits$}");
        if digits > 0 && (!p.has("decimals") || p.number("decimals") < 0.) {
            v = v.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        let format = p.string("value_format");
        let inner = if format.is_empty() {
            v
        } else if format.contains('%') {
            static TOKEN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                regex::Regex::new(r"%%|%(?:\.(\d{1,2}))?([fgde])").unwrap()
            });
            TOKEN
                .replace_all(format, |c: &regex::Captures<'_>| {
                    if &c[0] == "%%" {
                        return "%".into();
                    }
                    let digits = c
                        .get(1)
                        .and_then(|m| m.as_str().parse::<usize>().ok())
                        .unwrap_or(digits)
                        .min(8);
                    match &c[2] {
                        "d" => format!("{value:.0}"),
                        "e" => format!("{value:.digits$e}"),
                        "g" => v.clone(),
                        _ => format!("{value:.digits$}"),
                    }
                })
                .into_owned()
                .replace("{value}", &v)
                .replace("{}", &v)
        } else {
            format.replace("{value}", &v).replace("{}", &v)
        };
        format!("{}{}{}", p.string("prefix"), inner, p.string("suffix"))
    }
    fn flip(&self) -> bool {
        if self.vertical {
            !self.inverted
        } else {
            self.inverted != self.rtl
        }
    }
    fn compact_size(&self, key: &str, normal: f32, compact: f32) -> f32 {
        if !self.props.has(key) && self.props.boolean("compact") {
            compact
        } else {
            self.props.positive(key, normal)
        }
    }
    fn thumb(&self) -> f32 {
        self.compact_size("thumb_size", 16., 12.)
    }
    fn axis(&self, r: Rect) -> (Vec2, Vec2) {
        let inset = self.thumb() * 0.5;
        let mut a = r.center();
        let mut b = a;
        let i = usize::from(self.vertical);
        a[i] = inset.min(a[i]);
        b[i] = r.extent()[i] - a[i];
        if self.flip() { (b, a) } else { (a, b) }
    }
    pub fn at(&self, r: Rect, p: Vec2) -> f32 {
        let (a, b) = self.axis(r);
        let d = b - a;
        let f = ((p - a).dot(d) / d.length_squared().max(1e-6)).clamp(0., 1.);
        self.scale
            .snap(self.scale.min + f * (self.scale.max - self.scale.min))
    }
    fn update(&self, ctx: &mut EventCtx<'_>, i: usize, value: f32) {
        if self.upper.is_none() {
            let v = self.scale.snap(value);
            if v != self.value.peek() {
                self.value.set(v);
                ctx.change(v);
            }
        } else if let Some(u) = &self.upper {
            let current = self.values();
            let next = self.scale.set(current, i, value, self.min_separation);
            if current != next {
                self.value.set(next[0]);
                u.set(next[1]);
                ctx.change(Change::Range(next[0], next[1]));
            }
        }
        ctx.stop();
    }
    fn event(&self, ctx: &mut EventCtx<'_>, e: &Event) {
        let active = ctx.state.signal("active-thumb", 0usize);
        let s = self.scale;
        let p = &self.props;
        let step = if s.step > 0. {
            s.step
        } else {
            (s.max - s.min) / 100.
        };
        let page = p.positive("page_step", step * 10.);
        let values = self.values();
        let i = if self.upper.is_some() {
            active.get().min(1)
        } else {
            0
        };
        let cur = values[i];
        match e {
            Event::Access(AccessAction::Increment) => self.update(ctx, i, cur + step),
            Event::Access(AccessAction::Decrement) => self.update(ctx, i, cur - step),
            Event::Access(AccessAction::SetNumber(v)) if v.is_finite() => {
                self.update(ctx, i, *v as f32)
            }
            Event::Down(Button::Primary) | Event::Drag { .. } | Event::Move
                if !matches!(e, Event::Move) || ctx.interaction.pressed =>
            {
                let v = self.at(ctx.rect, ctx.local);
                if matches!(e, Event::Down(_)) && self.upper.is_some() {
                    active.set(usize::from((values[1] - v).abs() < (values[0] - v).abs()));
                }
                self.update(
                    ctx,
                    if self.upper.is_some() {
                        active.get()
                    } else {
                        0
                    },
                    v,
                );
            }
            Event::KeyDown(k) => {
                let d = if ctx.modifiers.shift { page } else { step };
                let horizontal = if self.inverted != self.rtl { -d } else { d };
                let vertical = if self.inverted { -d } else { d };
                let next = match k {
                    Key::Home => s.min,
                    Key::End => s.max,
                    Key::PageUp => cur + page,
                    Key::PageDown => cur - page,
                    Key::Left => cur - horizontal,
                    Key::Right => cur + horizontal,
                    Key::Down => cur - vertical,
                    Key::Up => cur + vertical,
                    Key::Tab if self.upper.is_some() && ctx.modifiers.shift == (i == 1) => {
                        active.set(1 - i);
                        ctx.stop();
                        return;
                    }
                    _ => return,
                };
                self.update(ctx, i, next);
            }
            Event::Wheel(d) if !p.has("wheel_enabled") || p.boolean("wheel_enabled") => {
                let direction = if d.y != 0. {
                    -d.y.signum()
                } else {
                    d.x.signum()
                };
                self.update(ctx, i, cur + direction * p.positive("wheel_step", step));
            }
            Event::DoubleClick
                if !p.has("reset_on_double_click") || p.boolean("reset_on_double_click") =>
            {
                if let Some(upper) = &self.upper {
                    let [lo, hi] = s.normalize(
                        [
                            p.string("reset_value").parse().unwrap_or(s.min),
                            p.string("reset_upper_value").parse().unwrap_or(s.max),
                        ],
                        self.min_separation,
                    );
                    self.value.set(lo);
                    upper.set(hi);
                    ctx.change(Change::Range(lo, hi));
                    ctx.stop();
                } else {
                    self.update(
                        ctx,
                        i,
                        p.string("reset_value")
                            .parse()
                            .unwrap_or((s.min + s.max) * 0.5),
                    );
                }
            }
            _ => (),
        }
    }
    fn draw(&self, ctx: &mut PaintCtx<'_>, ticks: &[Tick]) {
        let count = if self.upper.is_some() { 2 } else { 1 };
        let active = ctx
            .state
            .signal("active-thumb", 0usize)
            .get()
            .min(count - 1);
        let t = ctx.theme;
        let p = &self.props;
        let s = self.scale;
        let compact = p.boolean("compact");
        let (a, b) = self.axis(ctx.bounds);
        let values = self.values();
        let [lo, hi] = values.map(|v| a.lerp(b, s.fraction(v)));
        let thick = self.compact_size("track_height", 4., 3.);
        let color = |key: &str, c| p.color(key, t, c);
        let num = |k: &str, v| shared::num(p, k, v);
        let mut moving = false;
        let time = ctx.time;
        let mut draw = |c: &mut Canvas, r: Rect, style: &PartStyle| {
            moving |= style.animated();
            style.draw(c, r, time);
        };
        let track = |a, b| Rect::from_points(a, b).inset(-thick * 0.5);
        let radius = if matches!(p.string("shape"), "square" | "cube" | "rect") {
            num("radius", 3.)
        } else {
            thick * 0.5
        };
        let base = PartStyle::new(t.surface_alt, radius)
            .border(0., t.border)
            .resolve(p, t, "track");
        draw(ctx.canvas, track(a, b), &base);
        let (start, end) = if self.upper.is_some() {
            (lo, hi)
        } else {
            (a, lo)
        };
        if start != end {
            let style = PartStyle::new(t.primary, radius)
                .border(0., t.border)
                .resolve(p, t, "fill");
            draw(ctx.canvas, track(start, end), &style);
        }
        if !ticks.is_empty() {
            let length = num("tick_length", if compact { 4. } else { 6. });
            let thickness = num("tick_thickness", 1.);
            let tick = PartStyle::new(color("tick_color", t.fg_muted), thickness * 0.5)
                .resolve(p, t, "ticks");
            let label = PartStyle::default().resolve(p, t, "tick_labels");
            let foreground =
                color("tick_label_color", t.fg_muted).opacity(label.opacity.unwrap_or(1.));
            let font = num("tick_label_font_size", if compact { 9. } else { 11. });
            let cross = if self.vertical { Vec2::X } else { Vec2::Y };
            for tick_value in ticks {
                let q = a.lerp(b, s.fraction(tick_value.value));
                let pos = q + cross * (thick * 0.5 + num("tick_gap", 3.));
                let r = if self.vertical {
                    Rect::new(pos.x, pos.y - thickness * 0.5, length, thickness)
                } else {
                    Rect::new(pos.x - thickness * 0.5, pos.y, thickness, length)
                };
                draw(ctx.canvas, r, &tick);
                if p.boolean("show_tick_labels") {
                    let value = if tick_value.label.is_empty() {
                        self.format(tick_value.value)
                    } else {
                        tick_value.label.clone()
                    };
                    let text = Text::styled(value, TextStyle::new(font, foreground).single_line());
                    let size = ctx.text.layout(&text, None).size.ceil();
                    let offset = pos + cross * (length + num("tick_label_gap", 3.))
                        - (Vec2::ONE - cross) * size * 0.5;
                    let r = Rect::new(offset.x, offset.y, size.x + 1., size.y);
                    draw(ctx.canvas, r, &label);
                    ctx.canvas.text(r, text, foreground);
                }
            }
        }
        let state = ctx.interaction;
        let hot = if count == 2 && state.pointer.distance(hi) < state.pointer.distance(lo) {
            1
        } else {
            0
        };
        let positions = [lo, hi];
        for &i in if count == 2 && active == 0 {
            &[1usize, 0][..]
        } else {
            &[0, 1][..count]
        } {
            let pos = positions[i];
            let hover = if i == hot { state.hover } else { 0. };
            let press = if i == active { state.press } else { 0. };
            let side = self.thumb() * (1. + 0.06 * hover + 0.06 * press);
            let r = Rect::new(pos.x - side * 0.5, pos.y - side * 0.5, side, side);
            let radius = if matches!(p.string("shape"), "square" | "cube" | "rect") {
                num("radius", 3.)
            } else {
                side * 0.5
            };
            if i == active && (state.focus_visible || state.pressed) {
                let inset = num("focus_ring_offset", 3.);
                let ring = PartStyle::new(Color::TRANSPARENT, radius + inset)
                    .border(num("focus_ring_width", 2.), t.primary)
                    .resolve(p, t, "focus_ring");
                draw(ctx.canvas, r.inset(-inset), &ring);
            }
            let mut thumb = PartStyle::new(t.fg, radius)
                .border(1., t.border)
                .shadow(Shadow::sm(t))
                .resolve(p, t, "thumb");
            if i == 1 {
                thumb = thumb.resolve(p, t, "thumb_upper");
            }
            let fg = thumb.fill.first();
            if (hover > 0. && p.has("thumb_hover_background")) || press > 0. {
                thumb.fill = fg
                    .mix(color("thumb_hover_background", fg), hover)
                    .mix(color("thumb_press_background", t.primary), press)
                    .into();
            }
            if hover + press > 0. {
                thumb.stroke = thumb
                    .stroke
                    .first()
                    .mix(color("thumb_hover_border_color", t.primary), hover)
                    .mix(color("thumb_press_border_color", t.primary), press)
                    .into();
            }
            draw(ctx.canvas, r, &thumb);
            if p.boolean("show_value_bubble")
                && ((i == active && (state.pressed || state.focus_visible))
                    || i == hot && state.hovered && !state.pressed)
            {
                let bubble = PartStyle::new(t.surface, 6.)
                    .border(1., t.border)
                    .resolve(p, t, "bubble");
                let fg = color("bubble_text_color", t.fg).opacity(bubble.opacity.unwrap_or(1.));
                let value = Text::styled(
                    self.format(values[i]),
                    TextStyle::new(num("bubble_font_size", if compact { 10. } else { 12. }), fg)
                        .single_line(),
                );
                let pad = vec2(
                    num("bubble_padding_x", if compact { 6. } else { 8. }),
                    num("bubble_padding_y", if compact { 3. } else { 5. }),
                );
                let size = ctx.text.layout(&value, None).size.ceil() + pad * 2. + Vec2::X;
                let offset = side * 0.5 + num("bubble_gap", 6.);
                let origin = pos
                    - if self.vertical {
                        vec2(size.x + offset, size.y * 0.5)
                    } else {
                        vec2(size.x * 0.5, size.y + offset)
                    };
                let r = Rect::new(origin.x, origin.y, size.x, size.y);
                draw(ctx.canvas, r, &bubble);
                ctx.canvas.text(r.inset_xy(pad.x, pad.y), value, fg);
            }
        }
        if moving {
            ctx.animate(60.);
        }
    }
    pub fn element(self) -> Element {
        self.themed(Theme::default())
    }
    pub fn themed(self, t: Theme) -> Element {
        let p = self.props.clone();
        let cfg = self.clone();
        let semantic = self.clone();
        let compact = p.boolean("compact");
        let (width, height) = if compact { (180., 22.) } else { (240., 28.) };
        let (w, h) = if self.vertical {
            (height, width)
        } else {
            (width, height)
        };
        let w = if p.has("width") {
            p.positive("width", w)
        } else {
            w
        };
        let h = if p.has("height") {
            p.positive("height", h)
        } else {
            h
        };
        let ticks = self.marks();
        let mut e = div()
            .tag("slider")
            .accessible(move |a| {
                let s = semantic.scale;
                let active = if semantic.upper.is_some() {
                    a.state.signal("active-thumb", 0usize).peek().min(1)
                } else {
                    0
                };
                let value = semantic.values()[active];
                let node = &mut a.node;
                node.set_min_numeric_value(s.min.into());
                node.set_max_numeric_value(s.max.into());
                node.set_numeric_value(value.into());
                node.set_numeric_value_step(if s.step > 0. {
                    s.step.into()
                } else {
                    f64::from(s.max - s.min) / 100.
                });
                node.set_value(semantic.format(value));
                node.set_orientation(if semantic.vertical {
                    accesskit::Orientation::Vertical
                } else {
                    accesskit::Orientation::Horizontal
                });
                for action in [
                    accesskit::Action::Increment,
                    accesskit::Action::Decrement,
                    accesskit::Action::SetValue,
                ] {
                    node.add_action(action)
                }
            })
            .size(w, h)
            .focus_ring(false)
            .cursor(Cursor::Pointer)
            .label(if p.string("aria_label").is_empty() {
                p.string("label")
            } else {
                p.string("aria_label")
            })
            .on_event(move |ctx, e| {
                if ctx.direction == Direction::Rtl && !cfg.rtl {
                    let mut oriented = cfg.clone();
                    oriented.rtl = true;
                    oriented.event(ctx, e);
                } else {
                    cfg.event(ctx, e)
                }
            });
        e.focusable = !p.has("focusable") || p.boolean("focusable");
        let read = self.clone();
        e = e.paint(move |ctx| {
            if ctx.direction == Direction::Rtl && !self.rtl {
                let mut oriented = self.clone();
                oriented.rtl = true;
                oriented.draw(ctx, &ticks);
            } else {
                self.draw(ctx, &ticks)
            }
        });
        let num = |k: &str, v| shared::num(&p, k, v);
        let caption = |el: Element, part: &str, size: f32, color: Color| {
            let fg = p.color(&format!("{part}_color"), t, color);
            let size = num(&format!("{part}_font_size"), size);
            PartStyle::decorate(el.text_size(size).text_color(fg), &p, t, part)
        };
        if !p.string("label").is_empty()
            || p.boolean("show_value")
            || !p.string("description").is_empty()
        {
            let mut body = col().w(w).gap(0.);
            if !p.string("label").is_empty() || p.boolean("show_value") {
                let size = if compact { 11. } else { 13. };
                let mut heading = row()
                    .justify_between()
                    .items_center()
                    .gap(num("value_gap", 6.))
                    .child(caption(
                        text(p.string("label")).weight(550).ellipsis(),
                        "label",
                        size,
                        t.fg,
                    ));
                if p.boolean("show_value") {
                    heading = heading.child(caption(
                        text("").mono().bind(move |e| {
                            let [a, b] = read.values();
                            let mut s = read.format(a);
                            if read.upper.is_some() {
                                s.push_str(" – ");
                                s.push_str(&read.format(b));
                            }
                            e.text.as_mut().unwrap().value = s.into();
                        }),
                        "value",
                        size,
                        t.fg,
                    ));
                }
                body = body.child(heading.mb(num("label_gap", 5.)));
            }
            body = body.child(e);
            if !p.string("description").is_empty() {
                let description = caption(
                    text(p.string("description")),
                    "description",
                    if compact { 10. } else { 12. },
                    t.fg_muted,
                );
                body = body.child(description.mt(num("description_gap", 5.)));
            }
            e = body;
        }
        PartStyle::decorate(e, &p, t, "root")
            .disabled(p.boolean("disabled"))
            .disabled_opacity(num("disabled_opacity", 0.55))
    }
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let key = ui.state_key("slider", p);
    let mut s = Slider::new(
        p.signal(ui, &key, "value", p.number("value")),
        p.number("min"),
        p.number("max"),
        p.number("step"),
    );
    if p.boolean("range") {
        s = s.range(
            p.signal(
                ui,
                format!("{key}/upper"),
                "upper_value",
                p.number("upper_value"),
            ),
            p.number("min_separation"),
        );
    }
    s.vertical = p.string("orientation") == "vertical";
    s.rtl = p.boolean("rtl");
    s.inverted = p.boolean("inverted");
    s.props = p.clone();
    Ok(s.themed(ui.theme))
}
