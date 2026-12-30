use crate::Animation;
use crate::prelude::*;
use anyhow::Result;
use std::time::Duration;
pub fn gif(animation: Animation, fit: Fit) -> Element {
    let first = animation.frame(Duration::ZERO);
    div()
        .tag("gifviewer")
        .size(first.width() as f32, first.height() as f32)
        .clip()
        .paint(move |ctx| {
            let time = Duration::from_secs_f32(ctx.age);
            ctx.canvas.image(ctx.bounds, animation.frame(time), fit, 0.);
            ctx.repaint_after(animation.next_delay(time).as_secs_f64());
        })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let src = p.string("src");
    if src.is_empty() {
        return Ok(super::imagecontainer::frame(ui, p, None));
    }
    let key = format!("gif/{src}");
    let a = if let Some(s) = ui.state.get::<Animation>(&key) {
        s.peek()
    } else {
        ui.signal(key, Animation::gif(&std::fs::read(src)?)?).peek()
    };
    let fit = Fit::parse(p.string("fit"));
    Ok(
        super::imagecontainer::frame(ui, p, Some(a.frame(Duration::ZERO))).paint(move |ctx| {
            let time = Duration::from_secs_f32(ctx.age);
            ctx.canvas.image(ctx.bounds, a.frame(time), fit, 0.);
            ctx.repaint_after(a.next_delay(time).as_secs_f64());
        }),
    )
}
