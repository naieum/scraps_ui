use crate::prelude::*;
use anyhow::Result;
pub fn shape(kind: Shape, fill: impl Into<Brush>, stroke: Color, width: f32) -> Element {
    let brush = fill.into();
    div().tag("shapes").size(96., 96.).paint(move |ctx| {
        ctx.canvas
            .shape(ctx.bounds, kind.clone(), brush.clone(), stroke, width)
    })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let (w, h) = (p.number("width"), p.number("height"));
    let fill = p.color("fill", ui.theme, ui.theme.primary);
    let stroke = p.color("stroke", ui.theme, ui.theme.fg);
    let thickness = p.number("thickness");
    let angle = p.number("angle").to_radians();
    let radius = p.number("radius");
    let sides = if p.string("shape") == "triangle" {
        3
    } else {
        p.number("sides").clamp(3., 1024.) as usize
    };
    let kind = p.string("shape").to_owned();
    Ok(div().size(w, h).paint(move |ctx| {
        let r = ctx.bounds;
        let shape = match kind.as_str() {
            "circle" | "ellipse" | "oval" => Shape::Ellipse,
            "triangle" | "polygon" => Shape::Polygon(
                (0..sides)
                    .map(|i| {
                        r.center()
                            + r.center()
                                * Vec2::from_angle(
                                    angle - std::f32::consts::FRAC_PI_2
                                        + std::f32::consts::TAU * i as f32 / sides as f32,
                                )
                    })
                    .collect(),
            ),
            "line" => {
                let d = Vec2::from_angle(angle) * r.center();
                Shape::Line(r.center() - d, r.center() + d, thickness.max(1.))
            }
            _ => Shape::Rect([radius; 4]),
        };
        ctx.canvas.shape(r, shape, fill, stroke, thickness);
    }))
}
