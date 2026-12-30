use super::shared;
use crate::prelude::*;
use anyhow::Result;
pub fn checkbox(checked: Signal<bool>) -> Element {
    styled(checked, Props::new())
}
fn styled(value: Signal<bool>, p: Props) -> Element {
    let size = p.positive("size", 18.);
    let radius = shared::num(&p, "radius", 4.);
    let read = value.clone();
    let mark = super::icon::glyph(p.string("check"), p.positive("check_size", size)).ok();
    div()
        .tag("checkbox")
        .checked(value.clone())
        .size(size, size)
        .shrink(0.)
        .rounded(radius)
        .focusable()
        .disabled(p.boolean("disabled"))
        .on_click(move |ctx| {
            let next = !value.peek();
            value.set(next);
            ctx.change(next);
        })
        .paint(move |ctx| {
            let checked = read.get();
            let t = ctx.theme;
            let fill = if checked {
                t.primary
            } else {
                p.color("background", t, t.surface)
                    .mix(t.surface_alt, ctx.interaction.hover)
            };
            let stroke = if checked {
                t.primary
            } else {
                p.color("border_color", t, t.border)
                    .mix(t.primary, ctx.interaction.hover)
            };
            let r = ctx.bounds.inset(ctx.interaction.press * 0.8);
            ctx.canvas.box_style(
                r,
                [radius; 4],
                fill,
                stroke,
                shared::num(&p, "border_width", 1.),
            );
            if checked {
                let side = p.positive("check_size", r.w * p.positive("check_scale", 0.68));
                let center = r.center();
                let color = p.color("check_color", t, t.primary_fg);
                if let Some(img) = &mark {
                    return super::icon::glyph_at(ctx, img, center, side, color);
                }
                let pts = [vec2(-0.42, 0.), vec2(-0.12, 0.32), vec2(0.44, -0.32)]
                    .map(|q| center + q * side);
                ctx.canvas.polyline(&pts, (side * 0.16).max(1.), color);
            }
        })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(styled(
        p.signal(
            ui,
            ui.state_key("checkbox", p),
            "checked",
            p.boolean("checked"),
        ),
        p.clone(),
    ))
}
