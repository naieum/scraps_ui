//! Logical pixels, straight sRGB paints and theme tokens.
use glam::{Mat4, Vec2, vec2};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub const fn size(w: f32, h: f32) -> Self {
        Self::new(0., 0., w, h)
    }
    pub fn from_points(a: Vec2, b: Vec2) -> Self {
        let p = a.min(b);
        let s = (a - b).abs();
        Self::new(p.x, p.y, s.x, s.y)
    }
    pub fn origin(self) -> Vec2 {
        vec2(self.x, self.y)
    }
    pub fn extent(self) -> Vec2 {
        vec2(self.w, self.h)
    }
    pub fn center(self) -> Vec2 {
        self.origin() + self.extent() * 0.5
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn contains(self, p: Vec2) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }
    pub fn is_empty(self) -> bool {
        !(self.w > 0. && self.h > 0.)
    }
    pub fn inset(self, n: f32) -> Self {
        self.inset_xy(n, n)
    }
    pub fn inset_xy(self, x: f32, y: f32) -> Self {
        Self::new(
            self.x + x,
            self.y + y,
            (self.w - 2. * x).max(0.),
            (self.h - 2. * y).max(0.),
        )
    }
    pub fn offset(self, p: Vec2) -> Self {
        Self::new(self.x + p.x, self.y + p.y, self.w, self.h)
    }
    pub fn intersect(self, other: Rect) -> Rect {
        let p = self.origin().max(other.origin());
        let s = (vec2(self.right(), self.bottom()).min(vec2(other.right(), other.bottom())) - p)
            .max(Vec2::ZERO);
        Self::new(p.x, p.y, s.x, s.y)
    }
    pub fn bounds(self, m: Mat4) -> Rect {
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        for corner in [
            self.origin(),
            vec2(self.right(), self.y),
            vec2(self.x, self.bottom()),
            self.origin() + self.extent(),
        ] {
            let p = m.project_point3(corner.extend(0.)).truncate();
            lo = lo.min(p);
            hi = hi.max(p);
        }
        Rect::from_points(lo, hi)
    }
    pub(crate) fn array(self) -> [f32; 4] {
        [self.x, self.y, self.w, self.h]
    }
}
impl From<[f32; 4]> for Rect {
    fn from([x, y, w, h]: [f32; 4]) -> Self {
        Self::new(x, y, w, h)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Color(pub [f32; 4]);
pub const fn rgb(hex: u32) -> Color {
    rgba(hex, 255)
}
pub const fn rgba(hex: u32, a: u8) -> Color {
    Color([
        ((hex >> 16) & 255) as f32 / 255.,
        ((hex >> 8) & 255) as f32 / 255.,
        (hex & 255) as f32 / 255.,
        a as f32 / 255.,
    ])
}
/// A moving highlight along a rounded border. Angle is in radians and
/// speed is revolutions per second. The effect is a single batched instance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderBeam {
    pub from: Color,
    pub to: Color,
    pub width: f32,
    pub glow: f32,
    pub strength: f32,
    pub speed: f32,
    pub angle: f32,
    pub softness: f32,
    pub fraction: f32,
}
impl Default for BorderBeam {
    fn default() -> Self {
        Self {
            from: rgb(0x63dbaa),
            to: rgb(0x799cf9),
            width: 1.5,
            glow: 8.,
            strength: 0.45,
            speed: 0.25,
            angle: 0.,
            softness: 0.18,
            fraction: 0.28,
        }
    }
}
pub fn oklch(l: f32, c: f32, h: f32) -> Color {
    let (b, a) = h.to_radians().sin_cos();
    let x = (l + c * (0.39633778 * a + 0.21580376 * b)).powi(3);
    let y = (l - c * (0.105561346 * a + 0.06385417 * b)).powi(3);
    let z = (l - c * (0.08948418 * a + 1.2914855 * b)).powi(3);
    fn srgb(v: f32) -> f32 {
        if v <= 0.0031308 {
            v.max(0.) * 12.92
        } else {
            (1.055 * v.powf(1. / 2.4) - 0.055).min(1.)
        }
    }
    Color([
        srgb(4.0767417 * x - 3.3077116 * y + 0.23096994 * z),
        srgb(-1.268438 * x + 2.6097574 * y - 0.3413194 * z),
        srgb(-0.0041960863 * x - 0.7034186 * y + 1.7076147 * z),
        1.,
    ])
}
impl Color {
    pub const TRANSPARENT: Color = Color([0.; 4]);
    pub const BLACK: Color = rgb(0);
    pub const WHITE: Color = rgb(0xffffff);
    pub fn alpha(self) -> f32 {
        self.0[3]
    }
    pub fn with_alpha(mut self, v: f32) -> Self {
        self.0[3] = v.clamp(0., 1.);
        self
    }
    pub fn opacity(self, amount: f32) -> Self {
        self.with_alpha(self.alpha() * amount)
    }
    pub fn mix(self, b: Color, amount: f32) -> Self {
        let t = amount.clamp(0., 1.);
        Color(std::array::from_fn(|i| {
            self.0[i] + (b.0[i] - self.0[i]) * t
        }))
    }
    pub fn bytes(self) -> [u8; 4] {
        self.0.map(|v| (v.clamp(0., 1.) * 255.).round() as u8)
    }
    pub fn hex(self) -> String {
        let [r, g, b, _] = self.bytes();
        format!("#{r:02X}{g:02X}{b:02X}")
    }
    /// Hue in degrees. Saturation and value range from zero to one.
    pub fn hsv(h: f32, s: f32, v: f32) -> Self {
        let f = |k: f32| {
            let k = (k + h / 60.).rem_euclid(6.);
            v * (1. - s * k.min(4. - k).clamp(0., 1.))
        };
        Self([f(5.), f(3.), f(1.), 1.])
    }
    pub fn to_hsv(self) -> [f32; 3] {
        let [r, g, b, _] = self.0;
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        if d <= f32::EPSILON {
            return [0., 0., v];
        }
        let h = if r == v {
            (g - b) / d
        } else if g == v {
            2. + (b - r) / d
        } else {
            4. + (r - g) / d
        };
        [h.rem_euclid(6.) * 60., d / v, v]
    }
}
impl From<u32> for Color {
    fn from(v: u32) -> Self {
        rgb(v)
    }
}
impl FromStr for Color {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let lower = value.trim().to_ascii_lowercase();
        let s = lower.as_str();
        match s {
            "transparent" => return Ok(Self::TRANSPARENT),
            "white" => return Ok(Self::WHITE),
            "black" => return Ok(Self::BLACK),
            "red" => return Ok(rgb(0xff0000)),
            "green" => return Ok(rgb(0x008000)),
            "blue" => return Ok(rgb(0x0000ff)),
            _ => {}
        }
        if let Some((kind, body)) = s.strip_suffix(')').and_then(|s| s.split_once('(')) {
            let nums = body
                .split([',', ' ', '/'])
                .filter(|v| !v.is_empty())
                .enumerate()
                .map(|(i, v)| {
                    let n = v
                        .trim_end_matches('%')
                        .parse::<f32>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .ok_or("invalid number")?;
                    Ok(if v.ends_with('%') {
                        n / 100.
                    } else if kind.starts_with("rgb") && i < 3 {
                        n / 255.
                    } else {
                        n
                    })
                })
                .collect::<Result<Vec<_>, Self::Err>>()?;
            if !(3..=4).contains(&nums.len()) {
                return Err("invalid channels");
            }
            let a = nums.get(3).copied().unwrap_or(1.);
            return match kind {
                "rgb" | "rgba" => Ok(Self(
                    [nums[0], nums[1], nums[2], a].map(|v| v.clamp(0., 1.)),
                )),
                "oklch" => Ok(oklch(nums[0], nums[1], nums[2]).with_alpha(a)),
                _ => Err("unknown color space"),
            };
        }
        let s = s
            .strip_prefix('#')
            .or_else(|| s.strip_prefix("0x"))
            .unwrap_or(s);
        if !s.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("invalid color");
        }
        let hex = if s.len() == 3 || s.len() == 4 {
            s.chars().flat_map(|c| [c, c]).collect::<String>()
        } else {
            s.to_owned()
        };
        let n = u32::from_str_radix(&hex, 16).map_err(|_| "invalid hex color")?;
        match hex.len() {
            6 => Ok(rgb(n)),
            8 => Ok(rgba(n >> 8, n as u8)),
            _ => Err("invalid hex length"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub bg: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub fg: Color,
    pub fg_muted: Color,
    pub border: Color,
    pub primary: Color,
    pub primary_fg: Color,
    pub danger: Color,
    pub success: Color,
    pub shadow: Color,
}
impl Theme {
    pub fn dark() -> Self {
        Self {
            bg: oklch(0.18, 0., 0.),
            surface: oklch(0.235, 0., 0.),
            surface_alt: oklch(0.28, 0., 0.),
            fg: oklch(0.97, 0., 0.),
            fg_muted: oklch(0.7, 0., 0.),
            border: oklch(0.32, 0., 0.),
            primary: oklch(0.68, 0.17, 152.),
            primary_fg: oklch(0.16, 0.02, 152.),
            danger: oklch(0.65, 0.20, 25.),
            success: oklch(0.72, 0.16, 150.),
            shadow: rgba(0, 110),
        }
    }
    pub fn light() -> Self {
        Self {
            bg: oklch(0.985, 0., 0.),
            surface: Color::WHITE,
            surface_alt: oklch(0.96, 0., 0.),
            fg: oklch(0.22, 0., 0.),
            fg_muted: oklch(0.50, 0., 0.),
            border: oklch(0.88, 0., 0.),
            primary: oklch(0.55, 0.16, 152.),
            primary_fg: oklch(0.99, 0.002, 152.),
            danger: oklch(0.58, 0.20, 25.),
            success: oklch(0.60, 0.15, 150.),
            shadow: rgba(0, 45),
        }
    }
    pub fn color(&self, token: &str) -> Option<Color> {
        let token = token
            .trim()
            .trim_start_matches('$')
            .trim_start_matches("theme.");
        let (name, alpha) = token
            .split_once('/')
            .filter(|_| !token.contains('('))
            .map_or((token, 1.), |(name, v)| {
                let a = v.trim_end_matches('%').parse::<f32>().unwrap_or(1.);
                (
                    name,
                    if v.ends_with('%') || a > 1. {
                        a / 100.
                    } else {
                        a
                    },
                )
            });
        Some(
            match name {
                "bg" | "background" => self.bg,
                "surface" => self.surface,
                "surface_alt" => self.surface_alt,
                "fg" | "foreground" => self.fg,
                "muted" | "fg_muted" => self.fg_muted,
                "border" => self.border,
                "primary" => self.primary,
                "primary_fg" => self.primary_fg,
                "danger" => self.danger,
                "success" => self.success,
                "shadow" => self.shadow,
                _ => name.parse().ok()?,
            }
            .opacity(alpha),
        )
    }
}
impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub offset: Vec2,
    pub blur: f32,
    pub spread: f32,
    pub spread_xy: Vec2,
    pub color: Color,
}
impl Shadow {
    pub fn new(x: f32, y: f32, blur: f32, color: Color) -> Self {
        Self {
            offset: vec2(x, y),
            blur,
            spread: 0.,
            spread_xy: Vec2::ZERO,
            color,
        }
    }
    pub fn sm(theme: Theme) -> Self {
        Self::new(0., 2., 5., theme.shadow.opacity(0.55))
    }
    pub fn md(theme: Theme) -> Self {
        Self::new(0., 5., 14., theme.shadow.opacity(0.75))
    }
    pub fn lg(theme: Theme) -> Self {
        Self::new(0., 10., 32., theme.shadow)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Brush {
    Solid(Color),
    /// Endpoints in fractions of the bounding box.
    Linear {
        from: Vec2,
        to: Vec2,
        stops: Vec<(f32, Color)>,
    },
    /// Center and radii in fractions of the bounding box.
    Radial {
        center: Vec2,
        radius: Vec2,
        stops: Vec<(f32, Color)>,
    },
}
impl Default for Brush {
    fn default() -> Self {
        Self::Solid(Color::TRANSPARENT)
    }
}
impl From<Color> for Brush {
    fn from(c: Color) -> Self {
        Self::Solid(c)
    }
}
impl From<u32> for Brush {
    fn from(c: u32) -> Self {
        Self::Solid(rgb(c))
    }
}
impl Brush {
    pub fn linear(a: Color, b: Color, deg: f32) -> Self {
        let (y, x) = deg.to_radians().sin_cos();
        let d = vec2(x, y) * 0.5 * (x.abs() + y.abs());
        Self::Linear {
            from: Vec2::splat(0.5) - d,
            to: Vec2::splat(0.5) + d,
            stops: vec![(0., a), (1., b)],
        }
    }
    pub fn radial(a: Color, b: Color) -> Self {
        Self::Radial {
            center: Vec2::splat(0.5),
            radius: Vec2::splat(0.5),
            stops: vec![(0., a), (1., b)],
        }
    }
    pub fn first(&self) -> Color {
        match self {
            Self::Solid(c) => *c,
            Self::Linear { stops, .. } | Self::Radial { stops, .. } => {
                stops.first().map(|s| s.1).unwrap_or_default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_and_tokens() {
        assert_eq!(
            "#abc8".parse::<Color>().unwrap().bytes(),
            [170, 187, 204, 136]
        );
        assert_eq!(
            "rgba(255, 128, 0, 0.5)".parse::<Color>().unwrap().bytes(),
            [255, 128, 0, 128]
        );
        assert_eq!(Theme::dark().color("primary/40").unwrap().alpha(), 0.4);
        for c in [rgb(0xfc3206), rgb(0x10b53e), rgb(0x1704ef)] {
            let [h, s, v] = c.to_hsv();
            assert_eq!(Color::hsv(h, s, v).bytes(), c.bytes());
        }
    }
}

/// A clip in local, logical pixel coordinates, shared by rendering and picking.
#[derive(Clone, Debug, PartialEq)]
pub enum ClipPath {
    Inset(Rect, [f32; 4]),
    Ellipse(Rect),
    Polygon(std::sync::Arc<[Vec2]>),
}
impl ClipPath {
    pub fn bounds(&self) -> Rect {
        match self {
            Self::Inset(r, _) | Self::Ellipse(r) => *r,
            Self::Polygon(points) => {
                if points.len() < 3 {
                    return Rect::default();
                }
                let lo = points
                    .iter()
                    .fold(Vec2::splat(f32::INFINITY), |a, &b| a.min(b));
                let hi = points
                    .iter()
                    .fold(Vec2::splat(f32::NEG_INFINITY), |a, &b| a.max(b));
                Rect::from_points(lo, hi)
            }
        }
    }
    pub fn contains(&self, p: Vec2) -> bool {
        let r = self.bounds();
        if !r.contains(p) {
            return false;
        }
        match self {
            Self::Inset(_, radii) => {
                let q = p - r.center();
                let index = match (q.x > 0., q.y > 0.) {
                    (false, false) => 0,
                    (true, false) => 1,
                    (true, true) => 2,
                    (false, true) => 3,
                };
                let radius = radii[index].clamp(0., r.w.min(r.h) * 0.5);
                (q.abs() - r.extent() * 0.5 + Vec2::splat(radius))
                    .max(Vec2::ZERO)
                    .length_squared()
                    <= radius * radius
            }
            Self::Ellipse(_) => ((p - r.center()) * 2. / r.extent()).length_squared() <= 1.,
            Self::Polygon(points) => {
                let mut inside = false;
                let mut a = points[points.len() - 1];
                for &b in points.iter() {
                    if (a.y > p.y) != (b.y > p.y)
                        && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
                    {
                        inside = !inside;
                    }
                    a = b;
                }
                inside
            }
        }
    }
}
