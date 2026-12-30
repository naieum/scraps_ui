use super::shared;
use crate::prelude::*;
use anyhow::Result;
pub fn dot_grid() -> Element {
    Ui::default().component("dot_grid", Props::new())
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let base = p.color("base_color", ui.theme, ui.theme.border);
    let active = p.color("active_color", ui.theme, ui.theme.primary);
    let p = p.clone();
    Ok(shared::field(&p).paint(move |c| {
        let f = shared::field_frame(c, &p);
        let size = c.bounds.extent();
        let radius = (p.number("dot_size") * 0.5).max(0.1);
        let pitch = (p.number("gap") + radius * 2.)
            .max(2.)
            .max((size.x * size.y / 20000.).sqrt());
        let cells = ((size - Vec2::splat(radius * 2.)) / pitch)
            .floor()
            .max(Vec2::ZERO);
        let origin = (size - cells * pitch) * 0.5;
        let pointer = if p.boolean("mouse_interaction") {
            f.force
        } else {
            0.
        };
        let proximity = p.positive("proximity", 120.);
        let reach = p.positive("shock_radius", 300.);
        let duration = p.positive("return_duration", 0.8).max(0.03);
        let shock = if p.boolean("click_shock") {
            p.number("shock_strength")
        } else {
            0.
        };
        let (pwr, fade, glow, swell, stretch) = (
            p.number("strength"),
            p.number("fade"),
            p.number("glow"),
            p.number("swell"),
            p.number("stretch"),
        );
        let (bounce, tension) = (p.number("bounce"), p.number("tension"));
        let square = p.string("shape") == "square";
        for row in 0..=cells.y as usize {
            for column in 0..=cells.x as usize {
                let at = origin + vec2(column as f32, row as f32) * pitch;
                let delta = at - f.pointer;
                let heat = pointer * (1. - delta.length() / proximity).clamp(0., 1.).powi(2);
                let ray = at - f.burst;
                let delay = (f.age - ray.length() / reach) / duration;
                let pulse = if (0.0..2.).contains(&delay) {
                    (1. - ray.length() / reach).max(0.)
                        * shock
                        * (delay * (12. + tension * 12.)).sin()
                        * (-delay * (7. - bounce * 3.)).exp()
                } else {
                    0.
                };
                let energy = (heat + pulse.abs() * 0.3).min(1.);
                let pos = at
                    + delta.normalize_or_zero() * (heat * pwr * pitch)
                    + ray.normalize_or_zero() * (pulse * pitch * 0.23);
                let edge = at.min(size - at).min_element() / pitch;
                let k = (1. - fade * (-0.5 * edge).exp()) * f.intro;
                let color = base.mix(active, energy).opacity(k);
                let r = radius * (1. + swell * energy) * f.intro;
                shared::halo(
                    c.canvas,
                    pos,
                    r * 3.4,
                    active.opacity(glow * energy * k * 0.8),
                );
                let half = vec2(r * (1. + energy * stretch), r);
                let rect = Rect::from_points(pos - half, pos + half);
                if square {
                    c.canvas.rect(rect, 0., color);
                } else {
                    c.canvas.ellipse(rect, color);
                }
            }
        }
    }))
}
