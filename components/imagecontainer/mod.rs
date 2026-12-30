use crate::prelude::*;
use anyhow::Result;
pub fn image(img: Image, fit: Fit) -> Element {
    div()
        .tag("imagecontainer")
        .size(img.width() as f32, img.height() as f32)
        .clip()
        .paint(move |ctx| ctx.canvas.image(ctx.bounds, &img, fit, 0.))
}
pub(super) fn frame(ui: &Ui, p: &Props, img: Option<&Image>) -> Element {
    let mut e = super::shared::frame(p, ui.theme)
        .opacity(p.number("opacity"))
        .clip();
    if let Some(img) = img {
        if p.number("width") <= 0. && p.number("height") <= 0. {
            e = e.size(img.width() as f32, img.height() as f32);
        } else if p.number("width") <= 0. || p.number("height") <= 0. {
            e = e.aspect_ratio(img.width() as f32 / img.height() as f32);
        }
    }
    e
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let src = p.string("src");
    if src.is_empty() {
        return Ok(frame(ui, p, None));
    }
    let key = format!("image/{src}");
    let img = if let Some(img) = ui.state.get::<Image>(&key) {
        img.peek()
    } else {
        ui.signal(key, Image::source(src)?).peek()
    };
    let fit = Fit::parse(p.string("fit"));
    Ok(frame(ui, p, Some(&img)).paint(move |ctx| ctx.canvas.image(ctx.bounds, &img, fit, 0.)))
}
