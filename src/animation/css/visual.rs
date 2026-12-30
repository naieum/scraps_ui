use super::*;
pub(super) fn shadows(s: &str) -> Result<Vec<Shadow>> {
    if s == "none" {
        return Ok(vec![]);
    }
    split(s, ',')?
        .into_iter()
        .map(|item| {
            let mut lengths = vec![];
            let mut color = Color::BLACK;
            for arg in split(item, ' ')? {
                if let Ok(v) = Length::parse(arg) {
                    lengths.push(v.px);
                } else {
                    color = parse_color(arg)?;
                }
            }
            ensure!((2..=4).contains(&lengths.len()), "bad shadow");
            lengths.resize(4, 0.);
            Ok(Shadow {
                offset: vec2(lengths[0], lengths[1]),
                blur: lengths[2].max(0.),
                spread: lengths[3],
                spread_xy: Vec2::ZERO,
                color,
            })
        })
        .collect()
}
fn mix_shadow(a: Shadow, b: Shadow, t: f32) -> Shadow {
    Shadow {
        offset: a.offset.lerp(b.offset, t),
        blur: mix(a.blur, b.blur, t),
        spread: mix(a.spread, b.spread, t),
        spread_xy: a.spread_xy.lerp(b.spread_xy, t),
        color: a.color.mix(b.color, t),
    }
}
pub(super) fn mix_shadows(a: &[Shadow], b: &[Shadow], t: f32) -> Vec<Shadow> {
    let empty = Shadow::new(0., 0., 0., Color::TRANSPARENT);
    (0..a.len().max(b.len()))
        .map(|i| mix_shadow(*a.get(i).unwrap_or(&empty), *b.get(i).unwrap_or(&empty), t))
        .collect()
}
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    Scalar(String, f32),
    Shadow(Shadow),
}
impl Filter {
    pub(super) fn mix(&self, b: &Self, t: f32) -> Self {
        match (self, b) {
            (Self::Scalar(name, a), Self::Scalar(other, b)) if name == other => {
                Self::Scalar(name.clone(), mix(*a, *b, t))
            }
            (Self::Shadow(a), Self::Shadow(b)) => Self::Shadow(mix_shadow(*a, *b, t)),
            _ => {
                if t < 0.5 {
                    self.clone()
                } else {
                    b.clone()
                }
            }
        }
    }
    pub(super) fn apply(&self, e: &mut Element, backdrop: bool) {
        let effect = match self {
            Self::Shadow(s) => {
                e.visual.shadows.push(*s);
                return;
            }
            Self::Scalar(k, x) => {
                let mut fx = Effect::color(1., 1., 1., 0., Color::TRANSPARENT);
                match k.as_str() {
                    "blur" => fx = Effect::blur(x.max(0.)),
                    "brightness" => fx.params[0][0] = *x,
                    "contrast" => fx.params[0][1] = *x,
                    "saturate" => fx.params[0][2] = *x,
                    "grayscale" => fx.params[0][2] = 1. - x,
                    "hue-rotate" => fx.params[0][3] = *x,
                    "invert" => fx.params[2][0] = *x,
                    "sepia" => fx.params[2][1] = *x,
                    "opacity" => fx.params[2][2] = *x,
                    _ => return,
                }
                fx
            }
        };
        if backdrop {
            e.visual.backdrop.push(effect);
        } else {
            e.visual.filters.push(effect);
        }
    }
}
pub(super) fn filters(s: &str) -> Result<Vec<Filter>> {
    if s == "none" {
        return Ok(vec![]);
    }
    split(s, ' ')?
        .into_iter()
        .map(|part| {
            let (k, v) = function(part)?;
            let amount = match k {
                "blur" => Length::parse(v)?.px,
                "hue-rotate" => angle(v)?,
                "drop-shadow" => {
                    return Ok(Filter::Shadow(
                        shadows(v)?.first().copied().context("empty drop shadow")?,
                    ));
                }
                "brightness" | "contrast" | "saturate" | "grayscale" | "invert" | "sepia"
                | "opacity" => {
                    if v.ends_with('%') {
                        percentage(v)?
                    } else {
                        num(v)?
                    }
                }
                _ => bail!("unsupported filter {k}"),
            };
            Ok(Filter::Scalar(k.into(), amount))
        })
        .collect()
}
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub radial: bool,
    pub center: Vec2,
    pub angle: f32,
    pub stops: Vec<(f32, Color)>,
}
impl Gradient {
    pub fn parse(s: &str) -> Result<Self> {
        let (f, body) = function(s)?;
        let mut stops = split(body, ',')?;
        ensure!(
            matches!(f, "linear-gradient" | "radial-gradient") && stops.len() >= 2,
            "invalid gradient"
        );
        let radial = f == "radial-gradient";
        let mut center = Vec2::splat(0.5);
        let mut degrees = 90.;
        if radial
            && ["circle", "ellipse", "at "]
                .iter()
                .any(|k| stops[0].starts_with(k))
        {
            let spec = stops.remove(0);
            if let Some((_, xy)) = spec.split_once("at ") {
                let pair = split(xy, ' ')?;
                ensure!(pair.len() == 2, "radial center");
                center = vec2(percentage(pair[0])?, percentage(pair[1])?);
            }
        } else if !radial {
            if let Ok(a) = angle(stops[0]) {
                degrees = a.to_degrees() - 90.;
                stops.remove(0);
            } else if let Some(side) = stops[0].strip_prefix("to ") {
                degrees = match side {
                    "top" => -90.,
                    "bottom" => 90.,
                    "left" => 180.,
                    "right" => 0.,
                    "top right" => -45.,
                    "bottom right" => 45.,
                    "bottom left" => 135.,
                    "top left" => -135.,
                    _ => bail!("invalid gradient direction"),
                };
                stops.remove(0);
            }
        }
        let n = stops.len();
        ensure!(n >= 2, "need two gradient stops");
        let stops = stops
            .into_iter()
            .enumerate()
            .map(|(i, s)| {
                let args = split(s, ' ')?;
                ensure!((1..=2).contains(&args.len()), "bad gradient stop");
                let offset = if let Some(v) = args.get(1) {
                    percentage(v)?
                } else {
                    i as f32 / (n - 1) as f32
                };
                Ok((offset, parse_color(args[0])?))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            radial,
            center,
            angle: degrees,
            stops,
        })
    }
    pub(super) fn mix(&self, b: &Self, t: f32) -> Self {
        Self {
            radial: self.radial,
            center: self.center.lerp(b.center, t),
            angle: mix(self.angle, b.angle, t),
            stops: self
                .stops
                .iter()
                .zip(&b.stops)
                .map(|((x, c), (y, d))| (mix(*x, *y, t), c.mix(*d, t)))
                .collect(),
        }
    }
    pub fn brush(&self) -> Brush {
        let stops = self.stops.clone();
        if self.radial {
            Brush::Radial {
                center: self.center,
                radius: self.center.max(Vec2::ONE - self.center) * std::f32::consts::SQRT_2,
                stops,
            }
        } else {
            let (y, x) = self.angle.to_radians().sin_cos();
            let axis = vec2(x, y) * 0.5 * (x.abs() + y.abs());
            Brush::Linear {
                from: self.center - axis,
                to: self.center + axis,
                stops,
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mask {
    Inset([Length; 4], [Length; 4]),
    Ellipse([Length; 2], [Length; 2], bool),
    Polygon(Vec<[Length; 2]>),
}
fn point(s: &str) -> Result<[Length; 2]> {
    let parts = split(s, ' ')?;
    ensure!(parts.len() == 2, "expected coordinates");
    Ok([Length::parse(parts[0])?, Length::parse(parts[1])?])
}
impl Mask {
    pub fn parse(s: &str) -> Result<Self> {
        if s == "none" {
            return Ok(Self::Inset([Length::default(); 4], [Length::default(); 4]));
        }
        let (k, v) = function(s)?;
        match k {
            "polygon" => {
                let pts = split(v, ',')?
                    .into_iter()
                    .map(point)
                    .collect::<Result<Vec<_>>>()?;
                ensure!((3..=4096).contains(&pts.len()), "invalid polygon");
                Ok(Self::Polygon(pts))
            }
            "inset" => {
                let (bounds, radius) = v.split_once(" round ").unwrap_or((v, "0"));
                Ok(Self::Inset(edges(bounds)?, edges(radius)?))
            }
            "circle" | "ellipse" => {
                let (r, p) = v.split_once(" at ").unwrap_or((v, "50% 50%"));
                let radius = if k == "circle" {
                    [Length::parse(if r.is_empty() { "50%" } else { r })?; 2]
                } else {
                    point(r)?
                };
                Ok(Self::Ellipse(point(p)?, radius, k == "circle"))
            }
            _ => bail!("unknown clip path {k}"),
        }
    }
    pub(super) fn mix(&self, b: &Self, t: f32) -> Self {
        let blend = |a: &[Length; 2], b: &[Length; 2]| std::array::from_fn(|i| a[i].mix(b[i], t));
        match (self, b) {
            (Self::Inset(a, r), Self::Inset(b, s)) => Self::Inset(
                std::array::from_fn(|i| a[i].mix(b[i], t)),
                std::array::from_fn(|i| r[i].mix(s[i], t)),
            ),
            (Self::Ellipse(a, r, u), Self::Ellipse(b, s, v)) if u == v => {
                Self::Ellipse(blend(a, b), blend(r, s), *u)
            }
            (Self::Polygon(a), Self::Polygon(b)) if a.len() == b.len() => {
                Self::Polygon(a.iter().zip(b).map(|(a, b)| blend(a, b)).collect())
            }
            _ => {
                if t < 0.5 {
                    self.clone()
                } else {
                    b.clone()
                }
            }
        }
    }
    pub fn resolve(&self, size: Vec2) -> ClipPath {
        let project = |v: &[Length; 2]| vec2(v[0].resolve(size.x, 0.), v[1].resolve(size.y, 0.));
        match self {
            Self::Inset(a, r) => {
                let [t, right, b, l] = std::array::from_fn(|i| a[i].resolve(size[(i + 1) % 2], 0.));
                ClipPath::Inset(
                    Rect::new(l, t, (size.x - l - right).max(0.), (size.y - t - b).max(0.)),
                    r.map(|v| v.resolve(size.min_element(), 0.)),
                )
            }
            Self::Ellipse(p, r, uniform) => {
                let center = project(p);
                let half = if *uniform {
                    Vec2::splat(r[0].resolve(size.length() * std::f32::consts::FRAC_1_SQRT_2, 0.))
                } else {
                    project(r)
                };
                ClipPath::Ellipse(Rect::from_points(center - half, center + half))
            }
            Self::Polygon(points) => {
                ClipPath::Polygon(points.iter().map(project).collect::<Vec<_>>().into())
            }
        }
    }
}
