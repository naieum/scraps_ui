use crate::prelude::*;
use anyhow::Result;
pub fn shiny_text(s: impl Into<String>) -> Element {
    Ui::default().component("shiny_text", Props::new().set("text", s.into()))
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let p = p.clone();
    let base = p.color("color", ui.theme, ui.theme.fg_muted);
    let shine = p.color("shine_color", ui.theme, ui.theme.fg);
    let (y, x) = (p.number("angle") - 90.).to_radians().sin_cos();
    let dir = vec2(x, y) * 0.5 * (x.abs() + y.abs());
    let mid = Vec2::splat(0.5);
    let e = text(p.string("text").to_owned())
        .text_size(p.number("size"))
        .weight(if p.boolean("bold") { 700 } else { 400 })
        .text_wrap(false);
    Ok(e.on_event(|_, _| {}).motion(move |e, c| {
        let hovered = c.interaction.hovered;
        let clock = c.state.signal("shimmer-clock", (0f32, false));
        let (last, was) = clock.peek();
        let hover_only = p.string("trigger") == "hover";
        let paused = p.boolean("disabled")
            || hover_only && !hovered
            || hovered && p.boolean("pause_on_hover");
        let t = if hover_only && !was {
            0.
        } else if paused {
            last
        } else {
            last + c.dt
        };
        clock.set((t, hovered));
        let cycle = (t - p.number("delay")) / p.positive("speed", 2.);
        if !paused && (p.string("trigger") != "view" || cycle <= 1.) {
            c.animate(p.number("paint_hz"));
        }
        if cycle < 0.
            || p.boolean("disabled")
            || hover_only && !hovered
            || p.string("trigger") == "view" && cycle > 1.
        {
            e.visual.text_brush = Some(base.into());
            return;
        }
        let mut x = cycle.fract();
        if p.boolean("yoyo") && cycle as i32 % 2 != 0 {
            x = 1. - x;
        }
        x = match p.string("easing") {
            "linear" => x,
            "snappy" => 1. - (1. - x).powi(3),
            _ => x * x * (3. - 2. * x),
        };
        if p.string("direction") == "left" {
            x = 1. - x;
        }
        let bands = p.number("bands").clamp(1., 3.) as usize;
        let width = (p.number("shine_width") * 0.005).clamp(0.01, 0.48) / bands as f32;
        let core = width * (1. - p.number("softness").clamp(0., 1.));
        let mut stops = vec![];
        for i in 0..bands {
            let at = if p.boolean("follow_pointer") && hovered {
                c.interaction.pointer.x / c.bounds.w.max(1.)
            } else {
                (i as f32 + x) / bands as f32 + width * (x * 2. - 1.)
            };
            stops.extend([
                (at - width, base),
                (at - core, shine),
                (at + core, shine),
                (at + width, base),
            ]);
        }
        e.visual.text_brush = Some(Brush::Linear {
            from: mid - dir,
            to: mid + dir,
            stops,
        });
    }))
}
