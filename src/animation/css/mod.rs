//! CSS values for the native style engine. All lengths are logical pixels,
//! relative to a node or its parent, or intrinsic when sizing keywords are allowed.
use super::{
    Composition,
    easing::{num, percentage},
};
use crate::prelude::*;
use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Vec3, vec3};
mod layout;
mod transform;
mod visual;
pub use transform::{Operation, Transform};
pub use visual::{Filter, Gradient, Mask};
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Length {
    pub px: f32,
    pub relative: f32,
    pub intrinsic: f32,
}
impl Length {
    pub fn parse(s: &str) -> Result<Self> {
        let s = s.trim();
        Ok(if s.ends_with('%') {
            Self {
                relative: percentage(s)?,
                ..Default::default()
            }
        } else if matches!(s, "auto" | "min-content" | "max-content" | "fit-content") {
            Self {
                intrinsic: 1.,
                ..Default::default()
            }
        } else {
            Self {
                px: num(s.strip_suffix("px").unwrap_or(s))?,
                ..Default::default()
            }
        })
    }
    pub fn resolve(self, base: f32, intrinsic: f32) -> f32 {
        self.px + self.relative * base + self.intrinsic * intrinsic
    }
    fn mix(self, b: Self, t: f32) -> Self {
        Self {
            px: mix(self.px, b.px, t),
            relative: mix(self.relative, b.relative, t),
            intrinsic: mix(self.intrinsic, b.intrinsic, t),
        }
    }
}
fn angle(s: &str) -> Result<f32> {
    if let Some(n) = s.strip_suffix("rad") {
        Ok(num(n)?)
    } else if let Some(n) = s.strip_suffix("turn") {
        Ok(num(n)? * std::f32::consts::TAU)
    } else {
        Ok(num(s.strip_suffix("deg").unwrap_or(s))?.to_radians())
    }
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Split at the top level, preserving nested functions and quoted strings.
pub fn split(s: &str, sep: char) -> Result<Vec<&str>> {
    let mut out = vec![];
    let mut start = 0;
    let mut depth = 0usize;
    let mut quote = None;
    let mut escape = false;
    for (i, ch) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' {
            escape = true;
            continue;
        }
        if quote == Some(ch) {
            quote = None;
            continue;
        }
        if quote.is_some() {
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            continue;
        }
        if ch == '(' || ch == '[' {
            depth += 1;
        }
        if ch == ')' || ch == ']' {
            depth = depth.checked_sub(1).context("unbalanced CSS")?;
        }
        if depth == 0 && (ch == sep || sep == ' ' && ch.is_whitespace()) {
            let part = s[start..i].trim();
            if !part.is_empty() {
                out.push(part);
            }
            start = i + ch.len_utf8();
        }
    }
    ensure!(depth == 0 && quote.is_none(), "unclosed CSS value");
    let tail = s[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    Ok(out)
}
fn function(s: &str) -> Result<(&str, &str)> {
    s.trim()
        .strip_suffix(')')
        .and_then(|v| v.split_once('('))
        .context("expected function")
}
fn quad(values: &[Length]) -> Result<[Length; 4]> {
    Ok(match values {
        [v] => [*v; 4],
        [a, b] => [*a, *b, *a, *b],
        [a, b, c] => [*a, *b, *c, *b],
        [a, b, c, d] => [*a, *b, *c, *d],
        _ => bail!("expected one to four lengths"),
    })
}
fn edges(s: &str) -> Result<[Length; 4]> {
    quad(
        &split(s, ' ')?
            .into_iter()
            .map(Length::parse)
            .collect::<Result<Vec<_>>>()?,
    )
}
fn parse_color(s: &str) -> Result<Color> {
    s.parse()
        .map_err(|e| anyhow::anyhow!("invalid color {s}: {e}"))
}
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f32),
    Color(Color),
    Length(Length),
    Edges([Length; 4]),
    Transform(Transform),
    Shadows(Vec<Shadow>),
    Gradient(Gradient),
    Clip(Mask),
    Filters(Vec<Filter>),
    Discrete(String),
}
impl Value {
    pub fn parse(property: &str, s: &str) -> Result<Self> {
        let s = s.trim();
        Ok(match property {
            "opacity" | "flex-shrink" | "flex-grow" | "font-weight" | "z-index" => {
                Self::Number(if s.ends_with('%') {
                    percentage(s)?
                } else {
                    num(s)?
                })
            }
            "color" | "background-color" | "border-color" => Self::Color(parse_color(s)?),
            "transform" => Self::Transform(Transform::parse(s)?),
            "border-radius" | "padding" | "margin" | "inset" | "gap" => Self::Edges(edges(s)?),
            "box-shadow" => Self::Shadows(visual::shadows(s)?),
            "background-image" => Self::Gradient(Gradient::parse(s)?),
            "clip-path" => Self::Clip(Mask::parse(s)?),
            "filter" | "backdrop-filter" => Self::Filters(visual::filters(s)?),
            "visibility" | "display" => Self::Discrete(s.into()),
            "width" | "height" | "min-width" | "min-height" | "max-width" | "max-height"
            | "left" | "right" | "top" | "bottom" | "padding-top" | "padding-left"
            | "padding-right" | "padding-bottom" | "margin-top" | "margin-left"
            | "margin-right" | "margin-bottom" | "row-gap" | "column-gap" | "flex-basis"
            | "font-size" | "letter-spacing" | "line-height" | "border-width" => {
                Self::Length(Length::parse(s)?)
            }
            _ => bail!("unsupported animated property {property}"),
        })
    }
    pub fn interpolate(&self, b: &Self, t: f32) -> Self {
        use Value::*;
        match (self, b) {
            (Number(a), Number(b)) => Number(mix(*a, *b, t)),
            (Color(a), Color(b)) => Color(a.mix(*b, t)),
            (Length(a), Length(b)) => Length(a.mix(*b, t)),
            (Edges(a), Edges(b)) => Edges(std::array::from_fn(|i| a[i].mix(b[i], t))),
            (Transform(a), Transform(b)) => Transform(a.mix(b, t)),
            (Shadows(a), Shadows(b)) => Shadows(visual::mix_shadows(a, b, t)),
            (Gradient(a), Gradient(b))
                if a.stops.len() == b.stops.len() && a.radial == b.radial =>
            {
                Gradient(a.mix(b, t))
            }
            (Clip(a), Clip(b)) => Clip(a.mix(b, t)),
            (Filters(a), Filters(b)) if a.len() == b.len() => {
                Filters(a.iter().zip(b).map(|(a, b)| a.mix(b, t)).collect())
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
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Geometry {
    pub bounds: Vec2,
    pub parent: Vec2,
    pub intrinsic: Vec2,
}
impl Geometry {
    pub fn new(size: Vec2) -> Self {
        Self {
            bounds: size,
            parent: size,
            intrinsic: size,
        }
    }
}
impl From<&MotionCtx<'_>> for Geometry {
    fn from(c: &MotionCtx<'_>) -> Self {
        Self {
            bounds: c.bounds.extent(),
            parent: c.parent_size,
            intrinsic: c.intrinsic,
        }
    }
}
