use super::shared;
use crate::prelude::*;
use anyhow::Result;
pub fn waves() -> Element {
    Ui::default().component("waves", Props::new())
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let t = ui.theme;
    let line = p
        .color("line_color", t, t.fg)
        .mix(Color::BLACK, p.number("light_mode"));
    let accent = p.color("accent_color", t, line);
    let p = p.clone();
    Ok(shared::field(&p)
        .bg(p.color("background_color", t, Color::TRANSPARENT))
        .paint(move |c| {
            let f = shared::field_frame(c, &p);
            let center = c.bounds.center();
            let angle = p.number("rotation").to_radians();
            let (s, cos) = angle.sin_cos();
            let size = c.bounds.extent();
            let step = p.positive("spacing", 10.).max(2.);
            let amp = p.number("amplitude") * f.intro;
            let width = p.positive("line_width", 1.);
            let scale = p.positive("scale", 1.);
            let twist = p.number("twist");
            let time = f.time * p.number("speed") + p.number("variation");
            let radius = p.positive("mouse_radius", 160.);
            let pull = if p.boolean("mouse_interaction") {
                p.number("mouse_strength") * f.force
            } else {
                0.
            };
            let pulse = p.boolean("click_ripple");
            let duration = p.positive("return_duration", 1.4);
            let bounce = p.number("bounce");
            let dashed = p.string("line_style") == "dashed";
            let fade = p.number("fade");
            let project = |x: f32, y: f32| center + vec2(cos * x - s * y, s * x + cos * y);
            let hw = (cos.abs() * size.x + s.abs() * size.y) * 0.5 + amp.abs();
            let hh = (s.abs() * size.x + cos.abs() * size.y) * 0.5 + amp.abs();
            let n = ((2. * hh / step).ceil() as usize).min(500);
            let samples = ((hw * 0.32).ceil() as usize).clamp(12, 500);
            for i in 0..n {
                let y = i as f32 * step - hh;
                let lane = i as f32 / n as f32;
                let color = line
                    .mix(accent, lane)
                    .opacity(f.intro * (1. - fade * (2. * lane - 1.).abs()));
                let mut last = None;
                for j in 0..=samples {
                    let x = (j as f32 * 2. / samples as f32 - 1.) * hw;
                    let phase = (x * 0.013 + y * 0.007 * twist) * scale;
                    let h = amp
                        * ((phase + time).sin() * 0.58
                            + (phase * 1.45 + y * 0.014 - time * 0.66).cos() * 0.31);
                    let point = project(x, y + h);
                    let d = point.distance(f.pointer) / radius;
                    let mut offset = pull * (-d * d * 3.).exp() * amp;
                    if pulse && f.age < duration * 2. {
                        let v = f.age / duration - point.distance(f.burst) / 450.;
                        if v > 0. {
                            offset += amp * bounce * (v * 19.).sin() * (-4. * v).exp();
                        }
                    }
                    let sample = project(x, y + h + offset);
                    if let Some(a) = last
                        && (!dashed || j % 3 != 0)
                    {
                        c.canvas.line(a, sample, width, color);
                    }
                    last = Some(sample);
                }
            }
        }))
}
