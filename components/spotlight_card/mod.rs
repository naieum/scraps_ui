use crate::prelude::*;
use anyhow::Result;
pub fn spotlight_card(content: Element) -> Element {
    Ui::default()
        .component("spotlight_card", Props::new().set("title", ""))
        .child(content)
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let t = if p.has("theme") {
        if p.string("theme") == "light" {
            Theme::light()
        } else {
            Theme::dark()
        }
    } else {
        ui.theme
    };
    let color = p.color("spotlight_color", t, t.fg);
    let p = p.clone();
    Ok(super::shared::panel(&p, t)
        .size(p.number("width"), p.number("height"))
        .on_event(|_, _| {})
        .paint(move |c| {
            let v = c.interaction;
            let r = c.bounds;
            let size = r.extent().max(Vec2::ONE);
            let dist = (v.pointer - v.pointer.clamp(Vec2::ZERO, size)).length();
            let proximity = p.number("proximity").max(1.);
            let level = if v.inside && !p.boolean("paused") {
                (1. - dist / proximity).max(0.)
            } else {
                0.
            };
            let memory = c.state.signal("light", (r.center(), 0f32));
            let (last, amount) = memory.peek();
            let easing = 1. - (-(36. - p.number("smoothing").clamp(0., 1.) * 32.) * c.dt).exp();
            let pos = last.lerp(v.pointer, easing);
            let intensity = amount + (level - amount) * easing;
            memory.set((pos, intensity));
            if (level - amount).abs() > 0.003 || level > 0. && pos.distance(v.pointer) > 0.35 {
                c.animate(p.number("paint_hz"));
            }
            let alpha =
                p.number("intensity") * (intensity + if p.boolean("ambient") { 0.19 } else { 0. });
            if alpha < 0.001 {
                return;
            }
            let mut radius = Vec2::splat(p.number("spotlight_size").max(1.));
            if p.string("shape") == "beam" {
                radius *= vec2(0.32, 1.45);
            }
            let brush = Brush::Radial {
                center: pos / size,
                radius: radius / size,
                stops: vec![
                    (0., color.opacity(alpha)),
                    (
                        (1. - p.number("softness")).clamp(0.01, 0.98),
                        color.opacity(alpha * 0.62),
                    ),
                    (1., color.opacity(0.)),
                ],
            };
            let rad = p.number("radius");
            c.canvas.rect(r, rad, brush);
            if p.boolean("flare") {
                c.canvas.circle(
                    pos,
                    32.,
                    Brush::radial(color.opacity(alpha * 0.55), color.opacity(0.)),
                );
            }
            c.canvas.stroke_rect(
                r,
                rad,
                1.,
                color.opacity(intensity * p.number("border_glow") * 0.48),
            );
        }))
}
