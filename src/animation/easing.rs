use anyhow::{Context, Result, bail, ensure};
use std::{f32::consts::PI, str::FromStr};

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Easing {
    #[default]
    Linear,
    Bezier([f32; 4]),
    Steps(u32, Jump),
    Stops(Vec<(f32, f32)>),
    Family(Curve, Side),
    Spring {
        frequency: f32,
        damping: f32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jump {
    Start,
    End,
    Both,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    In,
    Out,
    InOut,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Quad,
    Cubic,
    Quart,
    Quint,
    Sine,
    Expo,
    Circ,
    Back,
    Elastic,
    Bounce,
}
impl Curve {
    fn sample(self, x: f32) -> f32 {
        match self {
            Self::Quad => x * x,
            Self::Cubic => x.powi(3),
            Self::Quart => x.powi(4),
            Self::Quint => x.powi(5),
            Self::Sine => 1. - (x * PI * 0.5).cos(),
            Self::Expo => 2f32.powf(10. * (x - 1.)),
            Self::Circ => 1. - (1. - x * x).max(0.).sqrt(),
            Self::Back => x * x * (2.70158 * x - 1.70158),
            Self::Elastic => -2f32.powf(10. * x - 10.) * ((10. * x - 10.75) * (2. * PI / 3.)).sin(),
            Self::Bounce => {
                let y = 1. - x;
                let (shift, add) = if y < 1. / 2.75 {
                    (0., 0.)
                } else if y < 2. / 2.75 {
                    (1.5, 0.75)
                } else if y < 2.5 / 2.75 {
                    (2.25, 0.9375)
                } else {
                    (2.625, 0.984375)
                };
                1. - 7.5625 * (y - shift / 2.75).powi(2) - add
            }
        }
    }
}
pub(super) fn num(s: &str) -> Result<f32> {
    let n = s.trim().parse::<f32>()?;
    ensure!(n.is_finite(), "expected finite number");
    Ok(n)
}
pub(super) fn percentage(s: &str) -> Result<f32> {
    Ok(num(s.trim().strip_suffix('%').context("expected percentage")?)? * 0.01)
}
fn linear_stops(body: &str) -> Result<Easing> {
    let mut v = vec![];
    for pair in body.split(',') {
        let mut tokens = pair.split_whitespace();
        let value = num(tokens.next().context("empty stop")?)?;
        let positions = tokens.map(percentage).collect::<Result<Vec<_>>>()?;
        ensure!(positions.len() <= 2, "too many positions");
        if positions.is_empty() {
            v.push((None, value));
        } else {
            for x in positions {
                v.push((Some(x), value));
            }
        }
    }
    ensure!(v.len() >= 2, "expected at least two stops");
    v[0].0.get_or_insert(0.);
    v.last_mut().unwrap().0.get_or_insert(1.);
    let mut prev = 0;
    for i in 1..v.len() {
        let Some(x) = v[i].0 else {
            continue;
        };
        let from = v[prev].0.unwrap();
        let end = x.max(from);
        for (j, item) in v[(prev + 1)..=i].iter_mut().enumerate() {
            item.0 = Some(from + (end - from) * ((j + 1) as f32 / (i - prev) as f32));
        }
        prev = i;
    }
    Ok(Easing::Stops(
        v.into_iter().map(|(x, y)| (x.unwrap(), y)).collect(),
    ))
}
impl FromStr for Easing {
    type Err = anyhow::Error;
    fn from_str(input: &str) -> Result<Self> {
        use Easing::*;
        let name = input.trim();
        Ok(match name {
            "linear" => Linear,
            "ease" => Bezier([0.25, 0.1, 0.25, 1.]),
            "ease-in" => Bezier([0.42, 0., 1., 1.]),
            "ease-out" => Bezier([0., 0., 0.58, 1.]),
            "ease-in-out" => Bezier([0.42, 0., 0.58, 1.]),
            "step-start" => Steps(1, Jump::Start),
            "step-end" => Steps(1, Jump::End),
            "spring_soft" => Spring {
                frequency: 8.2,
                damping: 5.5,
            },
            "spring_snappy" => Spring {
                frequency: 13.5,
                damping: 7.8,
            },
            _ if name.ends_with(')') => {
                let (fun, body) = name[..name.len() - 1]
                    .split_once('(')
                    .context("missing '('")?;
                match fun {
                    "cubic-bezier" => {
                        let coords = body.split(',').map(num).collect::<Result<Vec<_>>>()?;
                        ensure!(
                            coords.len() == 4
                                && (0.0..=1.).contains(&coords[0])
                                && (0.0..=1.).contains(&coords[2]),
                            "invalid cubic bezier"
                        );
                        Bezier([coords[0], coords[1], coords[2], coords[3]])
                    }
                    "steps" => {
                        let (count, mode) = body.split_once(',').unwrap_or((body, "end"));
                        let n = count.trim().parse::<u32>()?;
                        let jump = match mode.trim() {
                            "start" | "jump-start" => Jump::Start,
                            "end" | "jump-end" => Jump::End,
                            "jump-both" => Jump::Both,
                            "jump-none" => Jump::None,
                            _ => bail!("invalid jump type"),
                        };
                        ensure!(
                            (1..=1_000_000).contains(&n) && (jump != Jump::None || n >= 2),
                            "invalid step count"
                        );
                        Steps(n, jump)
                    }
                    "linear" => linear_stops(body)?,
                    _ => bail!("unknown timing function {name}"),
                }
            }
            _ => {
                let (side, curve) = if let Some(s) = name.strip_prefix("in_out_") {
                    (Side::InOut, s)
                } else if let Some(s) = name.strip_prefix("in_") {
                    (Side::In, s)
                } else if let Some(s) = name.strip_prefix("out_") {
                    (Side::Out, s)
                } else {
                    bail!("unknown easing {name}")
                };
                let curve = match curve {
                    "quad" => Curve::Quad,
                    "cubic" => Curve::Cubic,
                    "quart" => Curve::Quart,
                    "quint" => Curve::Quint,
                    "sine" => Curve::Sine,
                    "expo" => Curve::Expo,
                    "circ" => Curve::Circ,
                    "back" => Curve::Back,
                    "elastic" => Curve::Elastic,
                    "bounce" => Curve::Bounce,
                    _ => bail!("unknown easing {name}"),
                };
                Family(curve, side)
            }
        })
    }
}
impl Easing {
    pub fn sample(&self, progress: f32) -> f32 {
        let x = progress.clamp(0., 1.);
        match self {
            Self::Steps(n, jump) => {
                let n = *n as f32;
                let extra = match jump {
                    Jump::Both => 1.,
                    Jump::None => -1.,
                    _ => 0.,
                };
                let k = if matches!(jump, Jump::Both | Jump::Start) {
                    1.
                } else {
                    0.
                };
                (((x * n).floor() + k) / (n + extra).max(1.)).clamp(0., 1.)
            }
            Self::Stops(points) => {
                let i = points.partition_point(|&(t, _)| t <= x);
                if points.is_empty() {
                    return x;
                }
                if i == 0 {
                    return points[0].1;
                }
                let (a, v) = points[i - 1];
                if i == points.len() {
                    return v;
                }
                let (b, w) = points[i];
                v + (w - v) * (x - a) / (b - a).max(1e-8)
            }
            _ if x == 0. || x == 1. => x,
            Self::Linear => x,
            Self::Bezier([x1, y1, x2, y2]) => {
                let f = |a: f32, b: f32, t: f32| {
                    3. * a * t * (1. - t).powi(2) + 3. * b * t * t * (1. - t) + t.powi(3)
                };
                let mut lo = 0.;
                let mut hi = 1.;
                let mut t = x;
                for _ in 0..20 {
                    let d = f(*x1, *x2, t) - x;
                    if d.abs() < 1e-7 {
                        break;
                    }
                    if d > 0. {
                        hi = t;
                    } else {
                        lo = t;
                    }
                    let slope = 3. * (1. - t).powi(2) * x1
                        + 6. * (1. - t) * t * (x2 - x1)
                        + 3. * t * t * (1. - x2);
                    let guess = t - d / slope;
                    t = if guess > lo && guess < hi {
                        guess
                    } else {
                        (lo + hi) * 0.5
                    };
                }
                f(*y1, *y2, t)
            }
            Self::Family(curve, side) => match side {
                Side::In => curve.sample(x),
                Side::Out => 1. - curve.sample(1. - x),
                Side::InOut if x <= 0.5 => curve.sample(2. * x) * 0.5,
                Side::InOut => 1. - curve.sample(2. * (1. - x)) * 0.5,
            },
            Self::Spring { frequency, damping } => {
                let w = frequency.max(0.001);
                let d = damping.max(0.);
                let response =
                    |t: f32| 1. - (-d * t).exp() * ((w * t).cos() + d / w * (w * t).sin());
                response(x) / response(1.).max(0.00001)
            }
        }
    }
}
