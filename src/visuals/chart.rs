use crate::{Result, prelude::*};
use anyhow::{Context, ensure};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartKind {
    #[default]
    Line,
    Area,
    Bar,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChartSeries {
    pub label: String,
    pub color: Color,
    pub values: Vec<f64>,
}
impl ChartSeries {
    pub fn new(
        label: impl Into<String>,
        color: Color,
        values: impl IntoIterator<Item = f64>,
    ) -> Self {
        Self {
            label: label.into(),
            color,
            values: values.into_iter().collect(),
        }
    }
}

struct Series {
    name: String,
    color: Signal<Color>,
    values: Signal<Vec<f64>>,
    visible: Signal<bool>,
}
struct Data {
    key: String,
    labels: Vec<String>,
    series: Vec<Series>,
    selected: Signal<Option<usize>>,
    kind: Signal<ChartKind>,
}

/// An interactive categorical plot with one shared numeric axis. Toggle
/// series in the legend. Click or use arrow keys to inspect a sample.
#[derive(Clone)]
pub struct Chart(Rc<Data>);
impl Chart {
    pub fn new(
        key: impl Into<String>,
        kind: ChartKind,
        labels: impl IntoIterator<Item = impl Into<String>>,
        series: impl IntoIterator<Item = ChartSeries>,
    ) -> Result<Self> {
        let labels: Vec<_> = labels.into_iter().map(Into::into).collect();
        ensure!(!labels.is_empty(), "chart needs sample labels");
        let mut list = Vec::new();
        for s in series {
            valid(&s.values, labels.len())?;
            list.push(Series {
                name: s.label,
                color: Signal::new(s.color),
                values: Signal::new(s.values),
                visible: Signal::new(true),
            });
        }
        ensure!(!list.is_empty(), "chart needs a data series");
        Ok(Self(Rc::new(Data {
            key: key.into(),
            labels,
            series: list,
            selected: Signal::default(),
            kind: Signal::new(kind),
        })))
    }
    pub fn update(&self, series: usize, values: Vec<f64>) -> Result<()> {
        let data = self.0.series.get(series).context("unknown series")?;
        valid(&values, self.0.labels.len())?;
        data.values.set(values);
        Ok(())
    }
    pub fn kind(&self) -> ChartKind {
        self.0.kind.get()
    }
    pub fn set_kind(&self, kind: ChartKind) {
        self.0.kind.set(kind)
    }
    pub fn selected(&self) -> Option<usize> {
        self.0.selected.get()
    }
    pub fn select(&self, index: Option<usize>) -> Result<()> {
        ensure!(
            index.is_none_or(|i| i < self.0.labels.len()),
            "sample out of range"
        );
        self.0.selected.set(index);
        Ok(())
    }
    /// Recolor a series without changing its data, visibility or selection.
    pub fn set_color(&self, series: usize, color: Color) -> Result<()> {
        self.0
            .series
            .get(series)
            .context("unknown series")?
            .color
            .set(color);
        Ok(())
    }
    pub fn set_visible(&self, series: usize, visible: bool) -> Result<()> {
        self.0
            .series
            .get(series)
            .context("unknown series")?
            .visible
            .set(visible);
        Ok(())
    }
    pub fn describe(&self, index: usize) -> Option<String> {
        let mut value = self.0.labels.get(index)?.clone();
        for s in &self.0.series {
            if s.visible.get() {
                value += &format!(", {} {}", s.name, s.values.with(|v| v[index]))
            }
        }
        Some(value)
    }
    fn change(&self, delta: isize) {
        let last = self.0.labels.len() - 1;
        let i = self
            .selected()
            .map_or(if delta > 0 { 0 } else { last }, |i| {
                i.saturating_add_signed(delta).min(last)
            });
        self.0.selected.set(Some(i));
    }
    pub fn element(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let data = &self.0;
        let legend = row()
            .h(36.)
            .scroll_x()
            .gap(6.)
            .shrink(0.)
            .items_center()
            .children(data.series.iter().enumerate().map(|(i, s)| {
                let flag = s.visible.clone();
                let visible = flag.get();
                row![
                    div().size(9., 9.).rounded(5.).bg(if visible {
                        s.color.get()
                    } else {
                        t.fg_muted
                    }),
                    text(s.name.clone())
                        .weight(550)
                        .text_size(12.)
                        .text_color(if visible { t.fg } else { t.fg_muted })
                ]
                .key(format!("{}/series/{i}", data.key))
                .shrink(0.)
                .h(30.)
                .px(8.)
                .gap(7.)
                .items_center()
                .rounded(6.)
                .hover_bg(t.surface_alt)
                .role(Role::CheckBox)
                .label(&s.name)
                .checked(s.visible.clone())
                .on_click(move |_| flag.set(!flag.peek()))
            }));
        let interactive = self.clone();
        let paint = self.clone();
        let info = self.clone();
        let plot = div()
            .key(&data.key)
            .tag("chart")
            .flex_1()
            .clip()
            .focusable()
            .cursor(Cursor::Crosshair)
            .role(Role::Figure)
            .label("Chart")
            .accessible(move |a| {
                if let Some(desc) = info.selected().and_then(|i| info.describe(i)) {
                    a.node.set_value(desc)
                }
                a.node.add_action(accesskit::Action::Increment);
                a.node.add_action(accesskit::Action::Decrement);
            })
            .on_event(move |ctx, e| {
                match e {
                    Event::Down(Button::Primary) | Event::Drag { .. } => {
                        let Some(i) = interactive.hit(ctx.rect, ctx.local) else {
                            return;
                        };
                        interactive.0.selected.set(Some(i))
                    }
                    Event::KeyDown(Key::Left) | Event::Access(AccessAction::Decrement) => {
                        interactive.change(-1)
                    }
                    Event::KeyDown(Key::Right) | Event::Access(AccessAction::Increment) => {
                        interactive.change(1)
                    }
                    Event::KeyDown(Key::Home) => interactive.0.selected.set(Some(0)),
                    Event::KeyDown(Key::End) => interactive
                        .0
                        .selected
                        .set(Some(interactive.0.labels.len() - 1)),
                    Event::KeyDown(Key::Escape) => interactive.0.selected.set(None),
                    _ => return,
                }
                if let Some(index) = interactive.selected() {
                    ctx.change(Change::Index(index))
                }
                ctx.stop()
            })
            .paint(move |p| paint.draw(p));
        col![legend, plot].size_full().gap(4.)
    }
    fn plot(rect: Rect) -> Rect {
        let narrow = rect.w < 360.;
        let left = if narrow { 34. } else { 52. };
        let top = if narrow { 32. } else { 12. };
        Rect::new(
            left,
            top,
            (rect.w - left - 18.).max(1.),
            (rect.h - top - 32.).max(1.),
        )
    }
    fn hit(&self, rect: Rect, p: Vec2) -> Option<usize> {
        let area = Self::plot(rect);
        if !area.inset(-5.).contains(p) {
            return None;
        }
        let n = self.0.labels.len();
        let f = ((p.x - area.x) / area.w).clamp(0., 1.);
        Some(if self.kind() == ChartKind::Bar {
            ((f * n as f32) as usize).min(n - 1)
        } else {
            (f * (n - 1) as f32).round() as usize
        })
    }

    fn draw(&self, p: &mut PaintCtx<'_>) {
        let t = p.theme;
        let area = Self::plot(p.bounds);
        let c = &mut p.canvas;
        let visible = self
            .0
            .series
            .iter()
            .filter(|s| s.visible.get())
            .collect::<Vec<_>>();
        if visible.is_empty() {
            c.label(vec2(12., 12.), "Select a series", 13., t.fg_muted);
            return;
        }
        let mut lower = f64::INFINITY;
        let mut upper = f64::NEG_INFINITY;
        for s in &visible {
            s.values.with(|v| {
                for &x in v {
                    lower = lower.min(x);
                    upper = upper.max(x)
                }
            })
        }
        let kind = self.kind();
        if kind != ChartKind::Line {
            lower = lower.min(0.);
            upper = upper.max(0.)
        }
        if lower == upper {
            let pad = (upper.abs() * 0.1).max(1.);
            lower -= pad;
            upper += pad
        }
        let ticks = (area.h / 44.).round().clamp(2., 7.) as usize;
        let step = nice((upper - lower) / ticks as f64);
        lower = (lower / step).floor() * step;
        upper = (upper / step).ceil() * step;
        let count = ((upper - lower) / step).round().clamp(1., 16.) as usize;
        let y = |value: f64| area.bottom() - ((value - lower) / (upper - lower)) as f32 * area.h;
        let n = self.0.labels.len();
        let bar = kind == ChartKind::Bar;
        let x = |i: usize| {
            if bar || n == 1 {
                area.x + (i as f32 + 0.5) * area.w / n as f32
            } else {
                area.x + i as f32 * area.w / (n - 1) as f32
            }
        };
        for k in 0..=count {
            let v = lower + step * k as f64;
            let y = y(v);
            c.line(
                vec2(area.x, y),
                vec2(area.right(), y),
                1.,
                if v.abs() < step * 0.001 {
                    t.fg_muted.opacity(0.46)
                } else {
                    t.border
                },
            );
            label(
                c,
                Rect::new(0., y - 7., area.x - 9., 16.),
                &number(v),
                t.fg_muted,
                TextAlign::Right,
            );
        }
        let stride = (n as f32 * 58. / area.w).ceil().max(1.) as usize;
        for i in (0..n).step_by(stride) {
            let left = (x(i) - 31.).clamp(0., (p.bounds.w - 62.).max(0.));
            label(
                c,
                Rect::new(left, area.bottom() + 9., 62., 17.),
                &self.0.labels[i],
                t.fg_muted,
                TextAlign::Center,
            );
        }
        let zero = y(0.);
        for (j, s) in visible.iter().enumerate() {
            let color = s.color.get();
            s.values.with(|vals| {
                if bar {
                    let width = area.w / n as f32 * 0.74;
                    let band = width / visible.len() as f32;
                    for (i, &value) in vals.iter().enumerate() {
                        let top = y(value);
                        let rect = Rect::new(
                            x(i) - width / 2. + j as f32 * band + 1.,
                            top.min(zero),
                            (band - 2.).max(1.),
                            (zero - top).abs(),
                        );
                        c.rect(rect, 3_f32.min(rect.w * 0.25), color)
                    }
                } else {
                    let points = vals
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| vec2(x(i), y(v)))
                        .collect::<Vec<_>>();
                    if kind == ChartKind::Area {
                        for pair in points.windows(2) {
                            c.polygon(
                                &[
                                    pair[0],
                                    pair[1],
                                    vec2(pair[1].x, zero),
                                    vec2(pair[0].x, zero),
                                ],
                                color.opacity(0.16),
                            );
                        }
                    }
                    c.polyline(&points, 2.4, color);
                    if n <= 24 {
                        for point in points {
                            c.circle(point, 3.4, color);
                            c.circle(point, 1.6, t.surface)
                        }
                    }
                }
            })
        }
        let hover = p
            .interaction
            .hovered
            .then(|| self.hit(p.bounds, p.interaction.pointer))
            .flatten();
        if let Some(i) = hover.or(self.selected()) {
            let pos = x(i);
            c.line(vec2(pos, area.y), vec2(pos, area.bottom()), 1., t.fg_muted);
            for s in &visible {
                if !bar {
                    c.circle(vec2(pos, y(s.values.with(|v| v[i]))), 4., s.color.get())
                }
            }
            if p.bounds.w < 360. || p.bounds.h < 105. {
                if let Some(description) = self.describe(i) {
                    let r = Rect::new(0., 0., p.bounds.w, 19.);
                    c.rect(r, 3., t.surface);
                    label(c, r, &description, t.fg, TextAlign::Center);
                }
                return;
            }
            let w = 178_f32.min(p.bounds.w - 4.).max(1.);
            let left = if pos + w + 11. < p.bounds.w {
                pos + 10.
            } else {
                (pos - w - 10.).max(2.)
            };
            let top = area.y + 3.;
            let card = Rect::new(left, top, w, 37. + visible.len() as f32 * 21.);
            c.shadow(card, [8.; 4], Shadow::sm(t));
            c.box_style(card, [8.; 4], t.surface, t.border, 1.);
            c.save();
            c.clip(card);
            c.label(
                vec2(left + 11., top + 8.),
                self.0.labels[i].clone(),
                12.,
                t.fg,
            );
            for (j, s) in visible.iter().enumerate() {
                let y = top + 29. + j as f32 * 21.;
                c.circle(vec2(left + 15., y + 7.), 3.5, s.color.get());
                label(
                    c,
                    Rect::new(left + 26., y, (w - 92.).max(1.), 16.),
                    &s.name,
                    t.fg_muted,
                    TextAlign::Left,
                );
                label(
                    c,
                    Rect::new(left + w - 66., y, 56., 16.),
                    &number(s.values.with(|v| v[i])),
                    t.fg,
                    TextAlign::Right,
                );
            }
            c.restore();
        }
    }
}
fn valid(v: &[f64], n: usize) -> Result<()> {
    ensure!(
        v.len() == n && v.iter().all(|x| x.is_finite() && x.abs() <= 1e100),
        "invalid chart data"
    );
    Ok(())
}
fn label(c: &mut Canvas, r: Rect, s: &str, color: Color, align: TextAlign) {
    let mut style = TextStyle::new(11.5, color).single_line().align(align);
    style.line_clamp = Some(1);
    c.text(r, Text::styled(s, style), color);
}
pub(super) fn nice(interval: f64) -> f64 {
    let base = 10.0f64.powf(interval.max(1e-100).log10().floor());
    [1., 2., 2.5, 5., 10.]
        .iter()
        .map(|v| base * v)
        .find(|v| *v >= interval)
        .unwrap_or(base * 10.)
}
pub(super) fn number(value: f64) -> String {
    if value.abs() >= 1e6 || (value != 0. && value.abs() < 0.001) {
        format!("{value:.1e}")
    } else {
        format!("{value:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .into()
    }
}
