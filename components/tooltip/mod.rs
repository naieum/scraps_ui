use crate::prelude::*;
use anyhow::Result;
pub fn tooltip(e: Element, label: impl Into<String>) -> Element {
    e.tooltip(label, 0.4)
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let t = ui.theme;
    let mut e = super::shared::frame(p, t)
        .bg(p.color("background", t, t.surface_alt))
        .px(p.number("padding_x"))
        .py(p.number("padding_y"));
    e = super::part::decorate_shadow(e, p, t, Some(Shadow::sm(t)));
    if p.boolean("compact") || p.number("width") == 0. {
        e = e.fit_width();
    }
    Ok(e.child(
        text(p.string("value"))
            .text_size(p.number("size"))
            .weight(super::shared::weight(p.string("weight")))
            .text_color(p.color("text_color", t, t.fg)),
    ))
}
pub(crate) fn paint(
    c: &mut Canvas,
    fonts: &mut crate::TextSystem,
    label: String,
    props: Option<&Props>,
    t: Theme,
    mouse: Vec2,
    window: Vec2,
) {
    use super::shared;
    let p = props.cloned().unwrap_or_default();
    let fg = p.color("text_color", t, t.fg);
    let mut style = TextStyle::new(p.positive("size", 12.), fg);
    style.weight = shared::weight(p.string("weight"));
    let text = Text::styled(label, style);
    let pad = vec2(
        shared::num(&p, "padding_x", 10.),
        shared::num(&p, "padding_y", 6.),
    );
    let available = (window - Vec2::splat(12.)).max(Vec2::ONE);
    let fixed = !p.boolean("compact") && p.number("width") > 0.;
    let w = if fixed { p.number("width") } else { 320. }.min(available.x);
    let measured = fonts.layout(&text, Some((w - 2. * pad.x).max(1.))).size + 2. * pad;
    let size = vec2(
        if fixed { w } else { measured.x },
        p.positive("height", measured.y),
    )
    .min(available);
    let mut pos = mouse + vec2(12., 18.);
    if pos.y + size.y > window.y - 6. {
        pos.y = mouse.y - 10. - size.y;
    }
    pos = pos
        .min(window - size - Vec2::splat(6.))
        .max(Vec2::splat(4.));
    let r = Rect::new(pos.x, pos.y, size.x, size.y);
    let radii = shared::corners(&p, 7.);
    if let Some(shadow) = super::part::shadow(&p, t, "", Some(Shadow::md(t))) {
        c.shadow(r, radii, shadow);
    }
    let border = if p.has("border") && !p.boolean("border") {
        0.
    } else {
        shared::num(&p, "border_width", 1.)
    };
    c.box_style(
        r,
        radii,
        p.color("background", t, t.surface_alt),
        p.color("border_color", t, t.border),
        border,
    );
    let content = r.inset_xy(pad.x, pad.y);
    if !content.is_empty() {
        c.save();
        c.clip_rounded(r, radii);
        c.text(content, text, fg);
        c.restore();
    }
}
