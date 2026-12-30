use crate::prelude::*;
use anyhow::Result;
use glam::{Mat4, vec3};
pub fn tilted_card(content: Element) -> Element {
    Ui::default()
        .component("tilted_card", Props::new().set("title", ""))
        .child(content)
}
/// Image-backed card with a separate, clipped parallax layer.
pub fn tilted_image(ui: &Ui, image: Image, content: Element, props: Props) -> Result<Element> {
    let p = ui.components.resolve("tilted_card", props)?;
    Ok(panel(ui, &p, Some(image))?.child(content))
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let path = p.string("src");
    let image = if path.is_empty() {
        None
    } else {
        Some(Image::source(path)?)
    };
    panel(ui, p, image)
}
fn panel(ui: &Ui, p: &Props, image: Option<Image>) -> Result<Element> {
    let angle = p
        .positive("max_tilt", p.number("rotate_amplitude"))
        .to_radians();
    let hover = p
        .positive("scale_hover", p.number("scale_on_hover"))
        .max(0.1);
    let t = ui.theme;
    let mut e = super::shared::panel(p, t)
        .size(
            p.positive("width", p.number("container_width")),
            p.positive("height", p.number("container_height")),
        )
        .on_event(|_, _| {})
        .shadow(Shadow::new(
            0.,
            12.,
            24.,
            Color::BLACK.opacity(p.number("shadow") * 0.5),
        ));
    if p.boolean("show_tooltip") && !p.string("caption_text").is_empty() {
        e = e.tooltip(p.string("caption_text"), 0.25);
    }
    if let Some(image) = image {
        let image_size = vec2(p.number("image_width"), p.number("image_height"));
        let parallax = p.number("parallax");
        e = e.paint(move |c| {
            let delta = c.state.signal("angle", glam::Vec3::ZERO).peek().truncate();
            let size = image_size.max(c.bounds.extent()) + Vec2::splat(20. * parallax.abs());
            let at = (c.bounds.extent() - size) * 0.5 - delta * parallax * 10.;
            c.canvas.image(
                Rect::new(at.x, at.y, size.x, size.y),
                &image,
                Fit::Cover,
                0.,
            );
        });
    }
    let p = p.clone();
    let glare = p
        .color("glare_color", t, Color::WHITE)
        .opacity(p.number("glare") * 0.48);
    Ok(e.motion(move |e, c| {
        if p.boolean("paused") {
            return;
        }
        let v = c.interaction;
        let size = c.bounds.extent().max(Vec2::ONE);
        let aim = if v.hovered {
            (v.pointer * 2. / size - Vec2::ONE).clamp(-Vec2::ONE, Vec2::ONE)
        } else {
            Vec2::ZERO
        };
        let target = aim.extend(if v.hovered { 1. } else { 0. });
        let memory = c.state.signal("angle", glam::Vec3::ZERO);
        let new = memory.peek().lerp(
            target,
            1. - (-(32. - p.number("smoothness").clamp(0., 1.) * 26.) * c.dt).exp(),
        );
        memory.set(new);
        let entry = if p.boolean("intro") {
            (1. - c.age * 2.).max(0.).powi(3)
        } else {
            0.
        };
        if p.boolean("floating") || entry > 0. || new.distance(target) > 0.001 {
            c.animate(p.number("paint_hz"));
        }
        let a = angle * if p.boolean("reverse") { -1. } else { 1. };
        let rx = if p.string("axis") == "y" {
            0.
        } else {
            -new.y * a
        };
        let ry = if p.string("axis") == "x" {
            0.
        } else {
            new.x * a
        };
        let d = 1. + (hover - 1.) * new.z;
        let y = 15. * entry
            + if p.boolean("floating") {
                (c.age * 1.7).sin() * 5.
            } else {
                0.
            };
        let mut project = Mat4::IDENTITY;
        project.z_axis.w = -1. / p.number("perspective").max(size.max_element() * 0.81);
        e.visual.transform *= Mat4::from_translation(vec3(0., y, 0.))
            * project
            * Mat4::from_rotation_y(ry)
            * Mat4::from_rotation_x(rx + entry * 0.22)
            * Mat4::from_scale(vec3(d, d, 1.));
        e.visual.opacity = Some(e.visual.opacity.unwrap_or(1.) * (1. - entry));
    })
    .paint_above(move |c| {
        let v = c.interaction;
        if v.hover < 0.001 || glare.alpha() == 0. {
            return;
        }
        let pos = v.pointer / c.bounds.extent().max(Vec2::ONE);
        c.canvas.rect(
            c.bounds,
            0.,
            Brush::Radial {
                center: pos,
                radius: Vec2::splat(0.85),
                stops: vec![(0., glare.opacity(v.hover)), (1., glare.opacity(0.))],
            },
        );
    }))
}
