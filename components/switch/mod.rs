use super::shared;
use crate::prelude::*;
use anyhow::Result;
pub fn switch(value: Signal<bool>) -> Element {
    styled(value, Props::new())
}
fn styled(value: Signal<bool>, p: Props) -> Element {
    let (w, h) = (p.positive("width", 40.), p.positive("height", 22.));
    let radius = shared::num(&p, "radius", h * 0.5);
    let read = value.clone();
    let mark = super::icon::glyph(p.string("thumb"), p.positive("thumb_content_size", h)).ok();
    let amount = std::cell::Cell::new(if value.peek() { 1. } else { 0. });
    div()
        .tag("switch")
        .checked(value.clone())
        .size(w, h)
        .shrink(0.)
        .rounded(radius)
        .disabled(p.boolean("disabled"))
        .on_click(move |ctx| {
            let v = !value.peek();
            value.set(v);
            ctx.change(v);
        })
        .paint(move |ctx| {
            let target = if read.get() { 1. } else { 0. };
            let mut k = amount.get() + (target - amount.get()) * (1. - (-26. * ctx.dt).exp());
            if (target - k).abs() > 0.002 {
                ctx.animate(100.);
            } else {
                k = target;
            }
            amount.set(k);
            let r = ctx.bounds;
            let t = ctx.theme;
            let pad = shared::num(&p, "inset", 2.).min(r.h * 0.5);
            let side = p.positive("thumb_size", r.h - 2. * pad);
            let position = if ctx.direction == Direction::Rtl {
                1. - k
            } else {
                k
            };
            let x = pad + position * (r.w - 2. * pad - side);
            let track = p
                .color("track_color", t, t.border)
                .mix(p.color("track_on_color", t, t.primary), k);
            let thumb = p
                .color("thumb_color", t, Color::WHITE)
                .mix(p.color("thumb_on_color", t, Color::WHITE), k);
            ctx.canvas.box_style(
                r,
                [radius; 4],
                track.mix(t.fg, ctx.interaction.hover * 0.08),
                p.color("border_color", t, t.border),
                p.number("border_width"),
            );
            let knob = Rect::new(x, (r.h - side) * 0.5, side, side);
            let kr = shared::num(&p, "thumb_radius", side * 0.5);
            ctx.canvas
                .shadow(knob, [kr; 4], Shadow::new(0., 1., 3., rgba(0, 50)));
            ctx.canvas.rect(knob, kr, thumb);
            if let Some(img) = &mark {
                super::icon::glyph_at(
                    ctx,
                    img,
                    knob.center(),
                    p.positive("thumb_content_size", side * 0.6),
                    p.color("thumb_content_color", t, track),
                );
            }
        })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(styled(
        p.signal(
            ui,
            ui.state_key("switch", p),
            "checked",
            p.boolean("checked"),
        ),
        p.clone(),
    ))
}
