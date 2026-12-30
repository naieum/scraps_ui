use crate::prelude::*;
use anyhow::Result;
/// Accept a bundled icon, inline SVG, or an explicit local SVG file.
pub fn glyph(name: &str, size: f32) -> Result<Image> {
    let pixels = (size * 2.).ceil().clamp(1., 4096.) as u32;
    let name = name.trim();
    if name.starts_with('<') {
        Image::svg(name.as_bytes(), Some((pixels, pixels)))
    } else if name.ends_with(".svg") {
        Image::svg(&std::fs::read(name)?, Some((pixels, pixels)))
    } else {
        Image::icon(name, pixels)
    }
}
pub(super) fn glyph_at(ctx: &mut PaintCtx<'_>, img: &Image, center: Vec2, side: f32, color: Color) {
    let origin = center - Vec2::splat(side * 0.5);
    ctx.canvas.image_tinted(
        Rect::new(origin.x, origin.y, side, side),
        img,
        Fit::Contain,
        [0.; 4],
        Some(color),
    );
}
pub fn icon(name: &str, size: f32, color: Color) -> Result<Element> {
    let img = glyph(name, size)?;
    Ok(div()
        .tag("icon")
        .size(size, size)
        .shrink(0.)
        .paint(move |ctx| {
            ctx.canvas
                .image_tinted(ctx.bounds, &img, Fit::Contain, [0.; 4], Some(color))
        }))
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    icon(
        p.string("name"),
        p.positive("size", 20.),
        p.color("color", ui.theme, ui.theme.fg),
    )
}
