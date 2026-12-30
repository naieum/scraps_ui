use super::shared::{self, random};
use crate::prelude::*;
use anyhow::Result;
use glam::{Vec3, vec3};
use std::collections::HashMap;
#[derive(Clone, Copy)]
struct Particle {
    unit: Vec3,
    color: Color,
    r: f32,
    phase: f32,
}
pub fn particles() -> Element {
    Ui::default().component("particles", Props::new())
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let mut colors = shared::string_list(p, "particle_colors")
        .iter()
        .filter_map(|s| ui.theme.color(s))
        .collect::<Vec<_>>();
    if colors.is_empty() {
        colors.push(ui.theme.fg);
    }
    let light = p.number("light_mode");
    let variation = p.number("variation").to_bits();
    let points = (0..p.number("particle_count").clamp(1., 20000.) as u32)
        .map(|i| {
            let n = 5 * i + 1;
            let rand = |k| random((n + k) ^ variation);
            Particle {
                unit: vec3(rand(0), rand(1), rand(2)) * 2. - 1.,
                color: colors[i as usize % colors.len()].mix(Color::BLACK, light),
                r: (1. + (rand(3) - 0.5) * p.number("size_randomness") * 1.7).max(0.1),
                phase: rand(4) * std::f32::consts::TAU,
            }
        })
        .collect::<Vec<_>>();
    let p = p.clone();
    Ok(shared::field(&p).paint(move |c| {
        let f = shared::field_frame(c, &p);
        let t = f.time * p.number("speed");
        let center = c.bounds.center();
        let cam = p.positive("camera_distance", 20.).max(1.);
        let spread = p.positive("particle_spread", 10.);
        let (s, co) = if p.boolean("disable_rotation") {
            (0., 1.)
        } else {
            t.sin_cos()
        };
        let force = if p.boolean("move_particles_on_hover") {
            f.force * p.number("particle_hover_factor")
        } else {
            0.
        };
        let range = p.positive("hover_radius", 140.);
        let hover = p.string("hover_effect");
        let drift = p.string("drift");
        let rate = p.number("drift_speed");
        let size = p.positive("particle_base_size", 100.) / 75.;
        let twinkle = p.number("twinkle").clamp(0., 1.);
        let glow = p.number("glow");
        let defocus = p.number("depth_of_field");
        let burst = p.boolean("click_burst") && f.age < 1.5;
        let shape = p.string("shape");
        let alpha = p.boolean("alpha_particles");
        let network = p.boolean("connections");
        let distance = p.positive("connection_distance", 110.).max(1.);
        let mut cells: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();
        for pt in &points {
            let mut q = pt.unit;
            let wrap = |x: f32| (x + 1.).rem_euclid(2.) - 1.;
            match drift {
                "up" => q.y = wrap(q.y - t * rate),
                "down" => q.y = wrap(q.y + t * rate),
                "forward" => q.z = wrap(q.z + t * rate),
                _ => {}
            }
            let z = (co * q.z - s * q.x) * spread;
            if z >= cam - 0.05 {
                continue;
            }
            let magnify = spread / (cam - z);
            let mut pos = center + vec2(co * q.x + s * q.z, q.y) * magnify * c.bounds.extent();
            let delta = pos - f.pointer;
            let attraction = match hover {
                "attract" => -1.,
                "repel" => 1.,
                _ => 0.,
            };
            if attraction == 0. {
                pos += (f.pointer - center) * force * 0.15 * magnify;
            } else {
                pos += delta.normalize_or_zero()
                    * force
                    * attraction
                    * range
                    * 0.5
                    * (1. - delta.length() / range).max(0.).powi(2);
            }
            if burst {
                let d = pos - f.burst;
                pos += d.normalize_or_zero()
                    * 45.
                    * (-((d.length() - f.age * 340.) / 70.).powi(2) - 2. * f.age).exp();
            }
            if !c.bounds.inset(-16.).contains(pos) {
                continue;
            }
            let blur = defocus * z.abs() / cam;
            let intensity = f.intro * (1. - twinkle * 0.5 * (1. + (pt.phase + f.time * 3.).sin()))
                / (1. + blur);
            let col = pt.color.opacity(intensity);
            let radius = (size * pt.r * cam / (cam - z) * (1. + blur)).clamp(0.25, 60.);
            if network {
                let x = (pos.x / distance).floor() as i32;
                let y = (pos.y / distance).floor() as i32;
                for row in y - 1..=y + 1 {
                    for column in x - 1..=x + 1 {
                        if let Some(neighbors) = cells.get(&(column, row)) {
                            for other in neighbors {
                                let d = pos.distance(*other);
                                if d < distance {
                                    c.canvas.line(
                                        pos,
                                        *other,
                                        0.75,
                                        col.opacity(0.32 * (1. - d / distance)),
                                    );
                                }
                            }
                        }
                    }
                }
                // Cap the number of segments per cell in dense clouds.
                let bucket = cells.entry((x, y)).or_default();
                if bucket.len() < 5 {
                    bucket.push(pos);
                }
            }
            shared::halo(c.canvas, pos, radius * 3.5, col.opacity(glow * 0.56));
            match shape {
                "square" => c.canvas.rect(
                    Rect::from_points(pos - Vec2::splat(radius), pos + Vec2::splat(radius)),
                    0.,
                    col,
                ),
                "ring" => c.canvas.ring(pos, radius, radius * 0.4, col),
                "sparkle" => {
                    for axis in [Vec2::X, Vec2::Y] {
                        c.canvas.line(
                            pos - axis * radius * 1.7,
                            pos + axis * radius * 1.7,
                            radius * 0.55,
                            col,
                        );
                    }
                }
                _ if alpha => shared::halo(c.canvas, pos, radius * 1.4, col),
                _ => c.canvas.circle(pos, radius, col),
            }
        }
    }))
}
