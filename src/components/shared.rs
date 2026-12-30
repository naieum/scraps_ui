use crate::prelude::*;
use crate::{Align, Justify};

pub fn weight(name: &str) -> u16 {
    match name {
        "thin" => 100,
        "light" => 300,
        "regular" | "normal" => 400,
        "medium" => 500,
        "semibold" | "semi-bold" => 600,
        "bold" => 700,
        "black" => 900,
        _ => name.parse().unwrap_or(400),
    }
}
pub fn align(s: &str) -> TextAlign {
    match s {
        "left" => TextAlign::Left,
        "right" | "end" => TextAlign::Right,
        "center" => TextAlign::Center,
        "justify" => TextAlign::Justify,
        _ => TextAlign::Start,
    }
}
pub fn num(p: &Props, key: &str, fallback: f32) -> f32 {
    if p.get(key).is_some() && p.number(key) >= 0. {
        p.number(key)
    } else {
        fallback
    }
}
pub fn corners(p: &Props, default: f32) -> [f32; 4] {
    let r = num(p, "radius", default);
    ["tl", "tr", "br", "bl"].map(|s| num(p, &format!("radius_{s}"), r))
}
pub fn scroll(p: &Props, t: Theme) -> ScrollOptions {
    let axis = match p.string("scroll_axis") {
        "both" => Axis::Both,
        "horizontal" | "x" => Axis::Horizontal,
        _ if p.boolean("scroll_horizontal") => Axis::Both,
        _ => Axis::Vertical,
    };
    ScrollOptions {
        axis,
        smooth: !p.has("smooth") || p.boolean("smooth"),
        auto_bottom: p.boolean("scroll_auto_bottom"),
        show_bar: !matches!(p.string("scrollbar"), "none" | "hidden" | "never"),
        always: matches!(p.string("scrollbar"), "always" | "visible"),
        inset: num(p, "scrollbar_inset", 2.),
        width: num(p, "scrollbar_width", 4.),
        hover_width: num(p, "scrollbar_hover_width", 8.),
        min_thumb: num(p, "scrollbar_min_thumb", 20.),
        left: p.string("scrollbar_side") == "left",
        thumb: t
            .color(p.string("scrollbar_color"))
            .map(|c| c.opacity(num(p, "scrollbar_opacity", 1.))),
        track: t
            .color(p.string("scrollbar_track_color"))
            .map(|c| c.opacity(num(p, "scrollbar_track_opacity", 1.))),
        radius: Some(num(p, "scrollbar_radius", 100.)),
        mode_x: BarMode::parse(p.string("scrollbar_x")),
        hover_only: p.string("scrollbar") == "hover",
        reveal_hover: matches!(
            p.string("scrollbar_reveal"),
            "hover" | "container_hover" | "on_hover"
        ),
        reserve_space: p.boolean("scrollbar_reserve"),
        liquid_glass: p.boolean("scrollbar_liquid_glass"),
        appearance: p
            .values
            .keys()
            .any(|k| k.starts_with("scrollbar_"))
            .then(|| std::rc::Rc::new(ScrollStyle::from_props(p, t))),
    }
}
pub fn frame(p: &Props, t: Theme) -> Element {
    let mut e = if p.string("direction") == "row" {
        row()
    } else {
        col()
    };
    let a = match p.string("align") {
        "start" => Align::START,
        "center" => Align::CENTER,
        "end" => Align::END,
        "baseline" => Align::BASELINE,
        _ => Align::STRETCH,
    };
    let j = match p.string("justify") {
        "center" => Justify::CENTER,
        "end" => Justify::END,
        "between" | "space-between" => Justify::SPACE_BETWEEN,
        "around" => Justify::SPACE_AROUND,
        _ => Justify::START,
    };
    e = e
        .gap(p.number("gap"))
        .p(p.number("padding"))
        .items(a)
        .justify(j)
        .corners(corners(p, 0.))
        .bg(p.color("background", t, Color::TRANSPARENT));
    if p.number("width") > 0. {
        e = e.w(p.number("width"));
    }
    if p.number("height") > 0. {
        e = e.h(p.number("height"));
    }
    if p.boolean("border") {
        e = e.border(
            num(p, "border_width", 1.),
            p.color("border_color", t, t.border),
        );
    }
    if p.boolean("clip") {
        e = e.clip();
    }
    if p.boolean("scroll") {
        e = e.scroll(scroll(p, t));
    }
    e
}
pub fn string_list(p: &Props, k: &str) -> Vec<String> {
    match p.get(k) {
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect(),
        Some(serde_json::Value::String(s)) => s
            .split([',', '|', '\n'])
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => vec![],
    }
}
pub fn panel(p: &Props, t: Theme) -> Element {
    let mut e = col()
        .gap(7.)
        .p(p.number("padding"))
        .justify_center()
        .clip()
        .rounded(p.number("radius"))
        .bg(p.color("surface", t, t.surface))
        .border(1., p.color("border_color", t, t.border));
    for (key, default, bold) in [("title", t.fg, true), ("subtitle", t.fg_muted, false)] {
        if !p.string(key).is_empty() {
            e = e.child(
                text(p.string(key).to_owned())
                    .text_size(p.number(&format!("{key}_size")))
                    .text_color(p.color(&format!("{key}_color"), t, default))
                    .when(bold, Element::bold),
            );
        }
    }
    e
}
pub fn field(p: &Props) -> Element {
    div()
        .size(p.number("width"), p.number("height"))
        .clip()
        .rounded(p.number("radius"))
        .opacity(p.number("opacity"))
        .on_event(|c, event| {
            if matches!(event, Event::Click) {
                c.state.signal("burst", Vec2::ZERO).set(c.local);
                c.repaint();
            }
        })
}
pub struct Field {
    pub time: f32,
    pub burst: Vec2,
    pub age: f32,
    pub pointer: Vec2,
    pub force: f32,
    pub intro: f32,
}
pub fn field_frame(c: &mut PaintCtx<'_>, p: &Props) -> Field {
    let paused = p.boolean("paused");
    let time = if paused { 0. } else { c.age };
    if !paused {
        c.animate(p.number("paint_hz"));
    }
    Field {
        time,
        burst: c.state.signal("burst", Vec2::ZERO).peek(),
        age: c.interaction.click_age.unwrap_or(1000.),
        pointer: c.interaction.pointer,
        force: c.interaction.hover,
        intro: if paused || !p.boolean("intro") {
            1.
        } else {
            1. - (1. - time * 1.7).max(0.).powi(3)
        },
    }
}
pub fn random(index: u32) -> f32 {
    let mut hash = index.wrapping_mul(0x85eb_ca6b);
    hash = (hash ^ (hash >> 13)).wrapping_mul(0xc2b2_ae35);
    (hash ^ (hash >> 16)) as f32 / u32::MAX as f32
}
pub fn halo(c: &mut Canvas, pos: Vec2, r: f32, col: Color) {
    if col.alpha() > 0.001 {
        c.circle(pos, r, Brush::radial(col, col.opacity(0.)));
    }
}
