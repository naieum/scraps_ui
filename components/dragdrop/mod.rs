use crate::prelude::*;
use anyhow::Result;
pub fn draggable(e: Element, key: impl Into<String>, group: impl Into<String>) -> Element {
    e.draggable(key, group)
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let mut e = super::shared::frame(p, ui.theme);
    if p.boolean("enabled") {
        if !matches!(p.string("mode"), "target" | "drop") {
            e = e.draggable(
                if p.string("key").is_empty() {
                    ui.state_key("dragdrop", p)
                } else {
                    p.string("key").into()
                },
                p.string("group"),
            );
        }
        if !matches!(p.string("mode"), "source" | "drag") {
            e = e.drop_target(p.string("accepts"));
        }
        e = e.paint_above(|ctx| {
            if ctx.interaction.drop_target {
                ctx.canvas
                    .stroke_rect(ctx.bounds, 6., 2., ctx.theme.primary);
            }
        });
    }
    Ok(e)
}
