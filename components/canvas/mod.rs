use crate::prelude::*;
use anyhow::Result;
use anyhow::{Context, ensure};
use serde_json::Value;
use std::rc::Rc;

pub const PRESETS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/canvas.rs"));
#[derive(Clone)]
pub struct CanvasPreset {
    pub id: String,
    pub size: Vec2,
    pub radius: f32,
    pub commands: Canvas,
}
fn point(v: &Value) -> Vec2 {
    vec2(
        v[0].as_f64().unwrap_or(0.) as f32,
        v[1].as_f64().unwrap_or(0.) as f32,
    )
}
fn paint(v: &Value, r: Rect, t: Theme) -> Result<Brush> {
    if let Some(name) = v.as_str() {
        return Ok(t.color(name).context("unknown paint color")?.into());
    }
    if v.is_null() {
        return Ok(Color::TRANSPARENT.into());
    }
    let mut stops = vec![];
    for s in v["stops"]
        .as_array()
        .context("paint expects gradient stops")?
    {
        let c = t
            .color(s["color"].as_str().unwrap_or(""))
            .context("invalid stop color")?;
        stops.push((
            s["offset"].as_f64().context("missing gradient offset")? as f32,
            c,
        ));
    }
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    let scale = r.extent().max(Vec2::splat(1e-5));
    let rel = |p: Vec2| (p - r.origin()) / scale;
    Ok(match v["kind"].as_str() {
        Some("linear") => Brush::Linear {
            from: rel(point(&v["from"])),
            to: rel(point(&v["to"])),
            stops,
        },
        Some("radial") => Brush::Radial {
            center: rel(vec2(
                v["cx"].as_f64().unwrap_or(0.) as f32,
                v["cy"].as_f64().unwrap_or(0.) as f32,
            )),
            radius: Vec2::splat(v["radius"].as_f64().context("invalid radius")? as f32) / scale,
            stops,
        },
        _ => anyhow::bail!("unknown gradient"),
    })
}
impl CanvasPreset {
    pub fn named(id: &str, t: Theme) -> Result<Self> {
        Self::parse(
            PRESETS
                .iter()
                .find(|v| v.0 == id)
                .context("unknown canvas preset")?
                .1,
            t,
        )
    }
    pub fn parse(json: &str, t: Theme) -> Result<Self> {
        let v: Value = serde_json::from_str(json)?;
        ensure!(v["schema"] == 1, "unsupported canvas schema");
        let mut c = Canvas::new();
        let size = vec2(
            v["width"].as_f64().context("missing width")? as f32,
            v["height"].as_f64().context("missing height")? as f32,
        );
        ensure!(
            size.min_element() > 0. && size.is_finite(),
            "invalid canvas dimensions"
        );
        for op in v["commands"].as_array().context("missing commands")? {
            let n = |k: &str| op[k].as_f64().unwrap_or(0.) as f32;
            let name = op["op"].as_str().context("invalid op")?;
            let r = Rect::new(n("x"), n("y"), n("w"), n("h"));
            let width = op["line_width"].as_f64().unwrap_or(1.) as f32;
            let stroke = t
                .color(op["stroke"].as_str().unwrap_or(""))
                .unwrap_or(Color::TRANSPARENT);
            let radius = n("radius");
            let center = vec2(n("cx"), n("cy"));
            match name {
                "rect" | "fill_rect" | "stroke_rect" | "round_rect" | "fill_round_rect"
                | "stroke_round_rect" => {
                    c.box_style(
                        r,
                        [radius; 4],
                        paint(&op["fill"], r, t)?,
                        stroke,
                        if stroke.alpha() > 0. { width } else { 0. },
                    );
                }
                "ellipse" | "fill_ellipse" | "stroke_ellipse" | "circle" | "fill_circle"
                | "stroke_circle" => {
                    let h = if name.ends_with("circle") {
                        Vec2::splat(n("r"))
                    } else {
                        vec2(n("rx"), n("ry"))
                    };
                    let d = Rect::new(center.x - h.x, center.y - h.y, 2. * h.x, 2. * h.y);
                    c.shape(
                        d,
                        Shape::Ellipse,
                        paint(&op["fill"], d, t)?,
                        stroke,
                        if stroke.alpha() > 0. { width } else { 0. },
                    );
                }
                "line" => c.line(
                    vec2(n("x0"), n("y0")),
                    vec2(n("x1"), n("y1")),
                    width,
                    stroke,
                ),
                "polygon" | "polyline" | "fill_polygon" | "stroke_polygon" => {
                    let mut points = op["points"]
                        .as_array()
                        .context("missing points")?
                        .iter()
                        .map(point)
                        .collect::<Vec<_>>();
                    if name != "polyline" {
                        c.polygon(&points, paint(&op["fill"], Rect::size(size.x, size.y), t)?);
                        if !points.is_empty() {
                            points.push(points[0]);
                        }
                    }
                    if stroke.alpha() > 0. {
                        c.polyline(&points, width, stroke);
                    }
                }
                "text" => {
                    let a = super::shared::align(op["align"].as_str().unwrap_or(""));
                    let x = match a {
                        TextAlign::Center => r.x - size.x * 0.5,
                        TextAlign::Right => r.x - size.x,
                        _ => r.x,
                    };
                    let mut style = TextStyle {
                        size: n("size").max(1.),
                        wrap: false,
                        align: a,
                        ..Default::default()
                    };
                    if op["bold"] == true {
                        style.weight = 700;
                    }
                    let b = Rect::new(x, r.y - style.size, size.x, style.height());
                    c.text(
                        b,
                        Text::styled(op["text"].as_str().unwrap_or(""), style),
                        paint(&op["fill"], b, t)?,
                    );
                }
                "save" => c.save(),
                "restore" => c.restore(),
                "translate" => c.translate(r.x, r.y),
                "rotate" => c.rotate(n("angle")),
                "scale" => c.scale(r.x, r.y),
                "clip" => c.clip_rounded(r, [radius; 4]),
                "opacity" => c.opacity(n("value")),
                _ => anyhow::bail!("unsupported canvas operation {name}"),
            }
        }
        Ok(Self {
            id: v["id"].as_str().unwrap_or_default().into(),
            size,
            radius: v["radius"].as_f64().unwrap_or(0.) as f32,
            commands: c,
        })
    }
    pub fn element(self) -> Element {
        let size = self.size;
        div()
            .size(size.x, size.y)
            .tag("canvas")
            .rounded(self.radius)
            .clip()
            .paint(move |ctx| {
                ctx.canvas
                    .scale(ctx.bounds.w / size.x, ctx.bounds.h / size.y);
                ctx.canvas.append(&self.commands);
            })
    }
}
pub fn canvas(paint: impl Fn(&mut PaintCtx<'_>) + 'static) -> Element {
    div().tag("canvas").size(320., 180.).clip().paint(paint)
}
/// Redraw the recording only when the host publishes a fresh list.
pub fn retained(commands: Signal<Rc<Canvas>>) -> Element {
    canvas(move |ctx| commands.with(|list| ctx.canvas.append(list)))
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let preset = CanvasPreset::named(p.string("preset"), ui.theme)?;
    let size = preset.size;
    let radius = super::shared::num(p, "radius", preset.radius);
    Ok(preset
        .element()
        .size(p.positive("width", size.x), p.positive("height", size.y))
        .rounded(radius)
        .opacity(p.number("opacity")))
}
