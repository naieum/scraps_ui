use crate::prelude::*;
use anyhow::Result;
pub fn scroll(options: ScrollOptions) -> Element {
    col().tag("scroll").scroll(options)
}
/// Only visible rows are painted. The renderer gets one spacer for the full extent.
pub fn virtual_list(
    count: usize,
    row_height: f32,
    paint: impl Fn(usize, &mut PaintCtx<'_>) + 'static,
) -> Element {
    let height = row_height.max(1.);
    scroll(ScrollOptions::default())
        .child(div().h(height * count as f32).shrink(0.))
        .paint(move |ctx| {
            let top = ctx.interaction.scroll.y;
            let start = (top / height).floor() as usize;
            let end = ((top + ctx.bounds.h) / height).ceil() as usize;
            for i in start..end.min(count) {
                let y = i as f32 * height - top;
                let mut row = PaintCtx {
                    direction: ctx.direction,
                    state: ctx.state,
                    ime: ctx.ime,
                    ime_service: ctx.ime_service,
                    bounds: Rect::new(0., y, ctx.bounds.w, height),
                    content: Rect::new(0., y, ctx.bounds.w, height),
                    canvas: ctx.canvas,
                    text: ctx.text,
                    theme: ctx.theme,
                    key: ctx.key,
                    interaction: ctx.interaction,
                    window: ctx.window,
                    time: ctx.time,
                    dt: ctx.dt,
                    age: ctx.age,
                    scale: ctx.scale,
                    next: ctx.next,
                };
                row.canvas.save();
                paint(i, &mut row);
                row.canvas.restore();
            }
        })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(super::shared::frame(p, ui.theme))
}
mod variable;
pub use variable::{VirtualColumn, VirtualScroll};
