use super::shared;
use crate::prelude::*;
use anyhow::Result;
pub fn button(label: impl Into<String>) -> Element {
    let title = label.into();
    row()
        .tag("button")
        .label(title.clone())
        .fit_width()
        .h(40.)
        .px(16.)
        .center()
        .gap(7.)
        .rounded(9.)
        .focusable()
        .cursor(Cursor::Pointer)
        .shrink(0.)
        .motion(|e, c| {
            let t = c.theme;
            if matches!(e.visual.fill, Brush::Solid(Color::TRANSPARENT)) {
                e.visual.fill = t.primary.into();
            }
            let base = e.visual.fill.first();
            e.visual.hover.get_or_insert(base.mix(t.fg, 0.10));
            e.visual.pressed.get_or_insert(base.mix(t.bg, 0.16));
        })
        .child(text(title).weight(600).ellipsis().motion(|e, c| {
            if let Some(text) = &mut e.text {
                text.style.color.get_or_insert(c.theme.primary_fg);
            }
        }))
}
pub fn primary(label: impl Into<String>, t: Theme) -> Element {
    let label = label.into();
    row()
        .tag("button")
        .fit_width()
        .h(40.)
        .center()
        .gap(7.)
        .px(16.)
        .rounded(9.)
        .focusable()
        .cursor(Cursor::Pointer)
        .shrink(0.)
        .bg(t.primary)
        .hover_bg(t.primary.mix(t.fg, 0.10))
        .pressed_bg(t.primary.mix(t.bg, 0.16))
        .label(&label)
        .child(text(label).text_color(t.primary_fg).weight(600).ellipsis())
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let t = ui.theme;
    let label = p.string("value");
    let bg = p.color("background", t, t.primary);
    let pad = p.number("padding_x");
    let mut e = row()
        .label(label)
        .items_center()
        .h(p.positive("height", 40.))
        .shrink(0.)
        .cursor(Cursor::Pointer)
        .focusable()
        .bg(bg)
        .corners(shared::corners(p, 9.))
        .pl(shared::num(p, "padding_left", pad))
        .pr(shared::num(p, "padding_right", pad))
        .disabled(p.boolean("disabled"));
    e = match p.string("align") {
        "left" | "start" => e.justify_start(),
        "right" | "end" => e.justify_end(),
        _ => e.justify_center(),
    };
    if p.boolean("hover") {
        e = e
            .hover_bg(p.color("hover_background", t, bg.mix(t.fg, 0.10)))
            .pressed_bg(bg.mix(t.bg, 0.14));
        if let Some(color) = t.color(p.string("hover_border_color")) {
            e = e.hover_border_color(color);
        }
        if let Some(color) = t.color(p.string("hover_text_color")) {
            e = e.hover_text_color(color);
        }
    }
    e = super::part::decorate_shadow(e, p, t, None);
    if p.boolean("border") {
        e = e.border(
            p.number("border_width"),
            p.color("border_color", t, bg.mix(t.fg, 0.09)),
        );
    }
    if p.number("width") > 0. {
        e = e.w(p.number("width"));
    } else if p.boolean("fit_content") || p.boolean("compact") {
        e = e.fit_width();
    }
    let size = p.positive("size", 15.);
    Ok(e.child(
        text(label)
            .weight(shared::weight(p.string("weight")))
            .text_size(size)
            .line_height(size * p.positive("leading", 1.2))
            .text_color(p.color("text_color", t, t.primary_fg))
            .translate(p.number("text_x"), p.number("text_y"))
            .ellipsis(),
    ))
}
