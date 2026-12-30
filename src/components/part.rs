use super::shared::num;
use crate::prelude::*;

/// The same decoration model is used for complete elements and for parts of a
/// control drawn directly into a Canvas (thumbs, bubbles, tick marks, etc.).
#[derive(Clone, Debug, Default)]
pub struct PartStyle {
    pub fill: Brush,
    pub stroke: Brush,
    pub width: f32,
    pub corners: [f32; 4],
    pub opacity: Option<f32>,
    pub shadow: Option<Shadow>,
    pub beam: Option<BorderBeam>,
}
pub fn gradient(p: &Props, t: Theme, name: &str) -> Option<Brush> {
    let a = t.color(p.string(&format!("{name}from")))?;
    let b = t.color(p.string(&format!("{name}to")))?;
    let mut brush = Brush::linear(a, b, p.number(&format!("{name}angle")));
    if let Some(mid) = t.color(p.string(&format!("{name}mid")))
        && let Brush::Linear { stops, .. } = &mut brush
    {
        stops.insert(1, (0.5, mid));
    }
    Some(brush)
}
pub fn shadow(p: &Props, t: Theme, prefix: &str, base: Option<Shadow>) -> Option<Shadow> {
    let toggle = format!("{prefix}shadow");
    let key = |s: &str| format!("{prefix}shadow_{s}");
    let enabled = p.boolean(&toggle);
    let preset = p.string(&key("preset"));
    let custom = [
        "dx",
        "dy",
        "blur",
        "spread",
        "spread_x",
        "spread_y",
        "color",
        "intensity",
        "opacity",
    ]
    .iter()
    .any(|k| p.has(&key(k)));
    let mut value = match preset {
        "sm" | "small" => Shadow::sm(t),
        "md" | "medium" => Shadow::md(t),
        "lg" | "large" => Shadow::lg(t),
        "off" => return None,
        _ if enabled => Shadow::md(t),
        _ if p.has(&toggle) || p.has(&key("preset")) && preset == "none" => return None,
        _ if !custom && preset != "custom" => return base,
        _ => base.unwrap_or_else(|| Shadow::md(t)),
    };
    let number = |s: &str, fallback: f32| {
        if p.has(&key(s)) {
            p.number(&key(s))
        } else {
            fallback
        }
    };
    let size = |s: &str, fallback| match number(s, -1.) {
        -1. => fallback,
        v => v,
    };
    value.offset = vec2(size("dx", value.offset.x), size("dy", value.offset.y));
    value.spread = number("spread", value.spread);
    value.spread_xy = vec2(
        number("spread_x", value.spread_xy.x),
        number("spread_y", value.spread_xy.y),
    );
    value.blur = size("blur", value.blur).max(0.);
    value.color = p
        .color(&key("color"), t, value.color)
        .opacity(number("opacity", 1.).clamp(0., 1.) * number("intensity", 1.).max(0.));
    Some(value)
}
pub(crate) fn decorate_shadow(e: Element, p: &Props, t: Theme, base: Option<Shadow>) -> Element {
    if let Some(shadow) = shadow(p, t, "", base) {
        e.shadow(shadow)
    } else {
        e
    }
}
impl PartStyle {
    pub fn new(fill: impl Into<Brush>, radius: f32) -> Self {
        Self {
            fill: fill.into(),
            corners: [radius; 4],
            ..Default::default()
        }
    }
    pub fn border(mut self, width: f32, color: impl Into<Brush>) -> Self {
        self.width = width;
        self.stroke = color.into();
        self
    }
    pub fn shadow(mut self, value: Shadow) -> Self {
        self.shadow = Some(value);
        self
    }
    pub fn animated(&self) -> bool {
        self.beam.is_some_and(|b| b.speed != 0.)
    }
    /// Resolve a named part. Sentinel values inherit from the provided base.
    pub fn resolve(mut self, p: &Props, t: Theme, part: &str) -> Self {
        let prefix = if part.is_empty() {
            String::new()
        } else {
            format!("{part}_")
        };
        if !p.values.keys().any(|k| k.starts_with(&prefix)) {
            return self;
        }
        let key = |suffix: &str| format!("{prefix}{suffix}");
        let number = |suffix: &str, v: f32| num(p, &key(suffix), v);
        let color = |suffix: &str| t.color(p.string(&key(suffix)));
        if let Some(bg) = gradient(p, t, &key("bg_gradient_"))
            .or_else(|| gradient(p, t, &key("gradient_")))
            .or_else(|| color("background").map(Brush::Solid))
        {
            self.fill = bg;
        }
        if let Some(stroke) = gradient(p, t, &key("border_gradient_")) {
            self.stroke = stroke;
            if self.width == 0. {
                self.width = 1.;
            }
        } else if let Some(c) = color("border_color") {
            self.stroke = c.into();
        }
        self.width = number("border_width", self.width);
        let radius = number("radius", -1.);
        for (r, side) in self.corners.iter_mut().zip(["tl", "tr", "br", "bl"]) {
            *r = number(
                &format!("radius_{side}"),
                if radius >= 0. { radius } else { *r },
            );
        }
        self.shadow = shadow(p, t, &prefix, self.shadow);
        let opacity = number("opacity", -1.);
        if opacity >= 0. {
            self.opacity = Some(opacity.clamp(0., 1.));
        }
        if p.boolean(&key("border_beam")) {
            let b = self.beam.unwrap_or_default();
            self.beam = Some(BorderBeam {
                width: number("border_beam_width", b.width),
                glow: number("border_beam_glow", b.glow),
                strength: number("border_beam_glow_strength", b.strength),
                speed: number("border_beam_speed", b.speed),
                angle: p.number(&key("border_beam_angle")).to_radians(),
                softness: number("border_beam_softness", b.softness),
                fraction: number("border_beam_beam", b.fraction),
                from: color("border_beam_from").unwrap_or(t.primary),
                to: color("border_beam_to").unwrap_or(b.to),
            });
        } else if p.has(&key("border_beam")) {
            self.beam = None;
        }
        self
    }
    pub fn draw(&self, c: &mut Canvas, r: Rect, time: f64) {
        c.scope(|c| {
            if let Some(alpha) = self.opacity {
                c.opacity(alpha);
            }
            if let Some(shadow) = self.shadow {
                c.shadow(r, self.corners, shadow);
            }
            if self.width > 0. || !matches!(self.fill,Brush::Solid(v) if v.alpha()==0.) {
                c.box_brush(
                    r,
                    self.corners,
                    self.fill.clone(),
                    self.stroke.clone(),
                    self.width,
                );
            }
            if let Some(beam) = self.beam {
                c.border_beam(r, self.corners, beam, time);
            }
        });
    }
    pub fn apply(&self, mut e: Element) -> Element {
        let v = &mut e.visual;
        v.fill = self.fill.clone();
        v.border = self.stroke.first();
        v.stroke_brush = if matches!(self.stroke, Brush::Solid(_)) {
            None
        } else {
            Some(self.stroke.clone())
        };
        v.width = self.width;
        v.radii = self.corners;
        v.beam = self.beam;
        v.opacity = self.opacity;
        if let Some(shadow) = self.shadow {
            v.shadows.push(shadow);
        }
        e
    }
    pub fn decorate(e: Element, p: &Props, t: Theme, part: &str) -> Element {
        let v = &e.visual;
        let skin = Self {
            fill: v.fill.clone(),
            stroke: v.stroke_brush.clone().unwrap_or_else(|| v.border.into()),
            width: v.width,
            corners: v.radii,
            opacity: v.opacity,
            beam: v.beam,
            shadow: None,
        };
        skin.resolve(p, t, part).apply(e)
    }
}
