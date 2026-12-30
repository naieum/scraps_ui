use super::shared;
use crate::prelude::*;
use crate::taffy::prelude::{FlexDirection, Position};
use anyhow::Result;
use std::{cell::Cell, rc::Rc};

/// Retained relationship between a handle and its two neighboring flex panes.
#[derive(Clone)]
pub struct Splitter {
    pub axis: Axis,
    pub ratio: Signal<f32>,
    pub min_a: f32,
    pub min_b: f32,
    sizes: Rc<Cell<[f32; 2]>>,
    reverse: Rc<Cell<bool>>,
}

/// Two flex panes share the space left by a keyboard-accessible splitter.
pub fn split(axis: Axis, ratio: Signal<f32>, a: Element, b: Element) -> Element {
    let root = if axis == Axis::Vertical { col() } else { row() };
    root.tag("resize")
        .size_full()
        .child(a)
        .child(splitter(axis, ratio))
        .child(b)
}

/// Place this between two panes in a row (horizontal) or a column (vertical).
pub fn splitter(axis: Axis, ratio: Signal<f32>) -> Element {
    handle(axis, ratio, Props::new())
}

// Convert adjacent panes into bindings before they enter the layout tree.
// The observer records their actual combined extent, accounting for parent
// padding, siblings, gaps, min sizes, window changes and nested splitters.
pub(crate) fn arrange(children: &mut [Element], direction: FlexDirection, rtl: bool) {
    let vertical = matches!(
        direction,
        FlexDirection::Column | FlexDirection::ColumnReverse
    );
    let reverse = matches!(
        direction,
        FlexDirection::ColumnReverse | FlexDirection::RowReverse
    ) ^ (rtl && !vertical);
    let axis = usize::from(vertical);
    let flow = children
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            (c.style.position != Position::Absolute
                && c.style.display != crate::taffy::Display::None)
                .then_some(i)
        })
        .collect::<Vec<_>>();
    let mut first = 0;
    while first + 2 < flow.len() {
        if children[flow[first]].splitter.is_some() {
            first += 1;
            continue;
        }
        let mut group = vec![];
        let mut end = first;
        while end + 2 < flow.len() {
            let Some(s) = &children[flow[end + 1]].splitter else {
                break;
            };
            if (s.axis == Axis::Vertical) != vertical || children[flow[end + 2]].splitter.is_some()
            {
                break;
            }
            s.reverse.set(reverse);
            group.push(s.clone());
            end += 2;
        }
        if group.is_empty() {
            first += 1;
            continue;
        }
        let splits = Rc::new(group);
        for (index, &child) in flow[first..=end].iter().step_by(2).enumerate() {
            let splits = splits.clone();
            let left = index.checked_sub(1).map(|i| &splits[i]);
            let right = splits.get(index);
            let min = left
                .map_or(0., |s| s.min_b)
                .max(right.map_or(0., |s| s.min_a));
            let prev = left.map(|s| s.sizes.clone());
            let next = right.map(|s| s.sizes.clone());
            let pane = std::mem::take(&mut children[child]).flex_1();
            let pane = if vertical {
                pane.min_h(min)
            } else {
                pane.min_w(min)
            };
            children[child] = pane
                .on_layout(move |r| {
                    let extent = r.extent()[axis];
                    if let Some(v) = &prev {
                        v.set([v.get()[0], extent]);
                    }
                    if let Some(v) = &next {
                        v.set([extent, v.get()[1]]);
                    }
                })
                .bind(move |e| {
                    if splits.len() == 1 {
                        let r = splits[0].ratio.get().clamp(0., 1.);
                        // A remaining grow factor below one would leave unused space when
                        // a sibling hits its min size (CSS Flexbox §9.7).
                        e.style.flex_grow = (if index == 0 { r } else { 1. - r }) * 1024.;
                    } else {
                        // Adjacent ratios determine relative weights for a row of N panes.
                        let mut own = if index == 0 { 1. } else { 0. };
                        let mut weight = 1_f64;
                        let mut sum = weight;
                        for (k, s) in splits.iter().enumerate() {
                            let r = s.ratio.get().clamp(0.0001, 0.9999) as f64;
                            weight *= (1. - r) / r;
                            if k + 1 == index {
                                own = weight;
                            }
                            sum += weight;
                            if sum > 1e100 {
                                weight /= sum;
                                own /= sum;
                                sum = 1.;
                            }
                        }
                        e.style.flex_grow = (own / sum) as f32 * 1024.;
                    }
                });
        }
        first = end + 1;
    }
}
fn handle(axis: Axis, ratio: Signal<f32>, p: Props) -> Element {
    let vertical = axis == Axis::Vertical;
    let i = usize::from(vertical);
    let initial = p
        .get("ratio")
        .map_or(0.5, |_| p.number("ratio").clamp(0., 1.));
    let grip = p.string("handle");
    let hair = grip == "hairline";
    let thickness = p.positive("thickness", 12.).clamp(1., 64.);
    let stroke = p
        .positive(
            "line_thickness",
            match grip {
                "line" => 1.,
                "hairline" => thickness,
                _ => 2.,
            },
        )
        .clamp(1., 64.);
    let lane = if hair { stroke } else { thickness };
    let (min_a, min_b) = (shared::num(&p, "min_a", 40.), shared::num(&p, "min_b", 40.));
    let sizes = Rc::new(Cell::new([0., 0.]));
    let reverse = Rc::new(Cell::new(false));
    let mut e = if vertical {
        div().h(lane).full_width().cursor(Cursor::ResizeY)
    } else {
        div().w(lane).full_height().cursor(Cursor::ResizeX)
    };
    e.splitter = Some(Splitter {
        axis,
        ratio: ratio.clone(),
        min_a,
        min_b,
        sizes: sizes.clone(),
        reverse: reverse.clone(),
    });
    let semantic = ratio.clone();
    e.shrink(0.)
        .tag("resize_handle")
        .accessible(move |a| {
            a.node.set_numeric_value(f64::from(semantic.peek()) * 100.);
            a.node.set_min_numeric_value(0.);
            a.node.set_max_numeric_value(100.);
            a.node.set_numeric_value_step(2.5);
            a.node.set_orientation(if vertical {
                accesskit::Orientation::Horizontal
            } else {
                accesskit::Orientation::Vertical
            });
            for action in [
                accesskit::Action::Increment,
                accesskit::Action::Decrement,
                accesskit::Action::SetValue,
            ] {
                a.node.add_action(action)
            }
        })
        .focusable()
        .disabled(p.boolean("disabled"))
        .on_event(move |ctx, e| {
            let [a, b] = sizes.get();
            let size = if a + b > 0. {
                a + b
            } else {
                ctx.window[i].max(1.)
            };
            let now = if a + b > 0. { a / size } else { ratio.peek() };
            let sign = if reverse.get() { -1. } else { 1. };
            let origin = ctx.state.signal("split_origin", now);
            let next = match e {
                Event::Down(Button::Primary) => {
                    origin.set(now);
                    return;
                }
                Event::Drag { total, .. } => origin.peek() + sign * total[i] / size,
                Event::DoubleClick => initial,
                Event::Access(AccessAction::Increment) => ratio.peek() + 0.025,
                Event::Access(AccessAction::Decrement) => ratio.peek() - 0.025,
                Event::Access(AccessAction::SetNumber(n)) if n.is_finite() => *n as f32 / 100.,
                Event::KeyDown(Key::Right | Key::Down) => ratio.peek() + sign * 0.025,
                Event::KeyDown(Key::Left | Key::Up) => ratio.peek() - sign * 0.025,
                Event::KeyDown(Key::Home) => 0.,
                Event::KeyDown(Key::End) => 1.,
                _ => return,
            };
            let next = if min_a + min_b > size {
                min_a / (min_a + min_b)
            } else {
                next.clamp(min_a / size, (1. - min_b / size).max(min_a / size))
            };
            ratio.set(next);
            ctx.change(next);
            ctx.stop();
        })
        .paint(move |ctx| {
            let r = ctx.bounds;
            let center = r.center();
            let angle = shared::num(&p, "angle", if vertical { 0. } else { 90. }).to_radians();
            let active = if p.has("animated") && !p.boolean("animated") {
                f32::from(ctx.interaction.hovered)
            } else {
                ctx.interaction.hover
            };
            let color = p
                .color("line_color", ctx.theme, ctx.theme.border)
                .mix(ctx.theme.primary, active);
            let c = &mut ctx.canvas;
            c.save();
            c.translate(center.x, center.y);
            c.rotate(angle);
            if p.string("handle") == "dots" {
                let d = shared::num(&p, "radius", 1.5) * (1. + active * 0.3);
                for k in -1..=1 {
                    c.circle(vec2(k as f32 * (6. + active * 2.), 0.), d, color);
                }
            } else {
                let len = match p.string("handle") {
                    "capsule" | "short" | "" => 26.,
                    _ => r.extent()[1 - i],
                };
                c.rect(
                    Rect::new(-len * 0.5, -stroke * 0.5, len, stroke),
                    shared::num(&p, "radius", if hair { 0. } else { stroke * 0.5 }),
                    color,
                );
            }
            c.restore();
        })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let axis = if p.string("axis") == "vertical" {
        Axis::Vertical
    } else {
        Axis::Horizontal
    };
    Ok(handle(
        axis,
        p.signal(
            ui,
            ui.state_key("resize", p),
            "ratio",
            p.number("ratio").clamp(0., 1.),
        ),
        p.clone(),
    ))
}
