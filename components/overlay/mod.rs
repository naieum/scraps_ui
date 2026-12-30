use crate::prelude::*;
use anyhow::Result;
pub fn overlay(content: Element) -> Element {
    div()
        .tag("overlay")
        .size_full()
        .inset(0.)
        .layer(true)
        .bg(rgba(0, 122))
        .center()
        .child(content)
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    if !p.boolean("visible") {
        return Ok(div().hidden());
    }
    let opacity = p.number("opacity");
    let color = p
        .color("background", ui.theme, Color::BLACK)
        .opacity(opacity);
    let bg = ui.theme.color(p.string("gradient_to")).map_or_else(
        || Brush::Solid(color),
        |to| Brush::linear(color, to.opacity(opacity), p.number("gradient_angle")),
    );
    let mut e = super::shared::frame(p, ui.theme)
        .layer(true)
        .z_index(p.number("index") as i32)
        .inset(p.number("inset"))
        .bg(bg)
        .translate(p.number("offset_x"), p.number("offset_y"));
    if p.number("width") == 0. {
        e = e.full_width();
    }
    if p.number("height") == 0. {
        e = e.full_height();
    }
    Ok(super::part::decorate_shadow(e, p, ui.theme, None))
}
