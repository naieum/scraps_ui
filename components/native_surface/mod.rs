use crate::NativeSurface;
use crate::prelude::*;
use anyhow::Result;
pub fn native_surface(surface: &NativeSurface) -> Element {
    surface.element()
}
impl Ui {
    /// Associate a trusted surface with a component key in this host.
    pub fn attach_surface(&self, key: &str, surface: NativeSurface) {
        let slot = format!("native_surface/{key}");
        if let Some(current) = self.state.get::<NativeSurface>(&slot) {
            current.replace(surface);
        } else {
            self.signal(slot, surface);
        }
    }
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let key = p.key().unwrap_or("default");
    let e = if let Some(model) = ui
        .state
        .get::<NativeSurface>(&format!("native_surface/{key}"))
    {
        let model = model.get();
        if p.has("paint_hz") {
            model.set_paint_hz(p.number("paint_hz") as f64);
        }
        if p.has("paused") {
            model.set_paused(p.boolean("paused"))?;
        }
        model.element()
    } else {
        div().tag("native_surface").clip()
    };
    Ok(e.size(p.number("width"), p.number("height"))
        .rounded(p.number("radius"))
        .opacity(p.number("opacity")))
}
