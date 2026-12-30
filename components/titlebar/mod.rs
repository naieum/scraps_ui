use crate::prelude::*;
use anyhow::Result;
pub fn titlebar(title: impl Into<String>, t: Theme) -> Element {
    bar(title.into(), t, &Props::new())
}
fn bar(title: String, t: Theme, p: &Props) -> Element {
    let h = p.positive("height", 36.);
    let mut root = row()
        .tag("titlebar")
        .bg(t.surface)
        .h(h)
        .shrink(0.)
        .items_center();
    let area = row()
        .full_height()
        .items_center()
        .pl(14.)
        .flex_1()
        .child(text(title).weight(600).text_size(13.).ellipsis())
        .on_event(|ctx, e| match e {
            Event::Down(Button::Primary) => ctx.request(Request::DragWindow),
            Event::DoubleClick => ctx.request(Request::ToggleMaximize),
            _ => (),
        });
    root = root.child(area);
    for (i, (name, request)) in [
        ("minimize", Request::Minimize),
        ("maximize", Request::ToggleMaximize),
        ("close", Request::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let key = format!("show_{name}");
        if p.has(&key) && !p.boolean(&key) {
            continue;
        }
        let control = div()
            .label(name)
            .size(44., h)
            .hover_bg(if i == 2 { t.danger } else { t.surface_alt })
            .on_click(move |ctx| ctx.request(request.clone()))
            .paint(move |ctx| {
                let c = ctx.bounds.center();
                match i {
                    0 => ctx
                        .canvas
                        .line(c - Vec2::X * 5., c + Vec2::X * 5., 1.25, t.fg),
                    1 => ctx.canvas.stroke_rect(
                        Rect::new(c.x - 5., c.y - 5., 10., 10.),
                        1.,
                        1.,
                        t.fg,
                    ),
                    _ => {
                        for dy in [-5., 5.] {
                            let d = vec2(5., dy);
                            ctx.canvas.line(c - d, c + d, 1.25, t.fg);
                        }
                    }
                }
            });
        root = root.child(control);
    }
    root
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(bar(p.string("title").into(), ui.theme, p))
}
