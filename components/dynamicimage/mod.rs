use crate::prelude::*;
use anyhow::Result;
pub type DynamicTexture = Signal<Option<Image>>;
/// Publish an immutable premultiplied frame from any thread using `texture.replace(Some(image))`.
pub fn dynamic_image(texture: DynamicTexture, fit: Fit) -> Element {
    div().tag("dynamicimage").clip().paint(move |ctx| {
        texture.with(|img| {
            if let Some(img) = img {
                ctx.canvas.image(ctx.bounds, img, fit, 0.);
            }
        })
    })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let key = ui.state_key("dynamicimage", p);
    let texture = ui.signal(key, None::<Image>);
    let fit = Fit::parse(p.string("fit"));
    Ok(super::imagecontainer::frame(ui, p, None).paint(move |ctx| {
        texture.with(|img| {
            if let Some(img) = img {
                ctx.canvas.image(ctx.bounds, img, fit, 0.);
            }
        })
    }))
}
