//! Shared thumb geometry and painting for independent axes, lists and editors.
use crate::{components::part::gradient, prelude::*};
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum BarMode {
    #[default]
    Inherit,
    Auto,
    Always,
    Hover,
    Hidden,
}
impl BarMode {
    pub fn parse(s: &str) -> Self {
        match s {
            "auto" => Self::Auto,
            "always" | "visible" => Self::Always,
            "hover" | "on_hover" => Self::Hover,
            "none" | "hidden" | "never" => Self::Hidden,
            _ => Self::Inherit,
        }
    }
}
#[derive(Clone, Debug)]
pub struct ScrollStyle {
    pub thumb: Option<Brush>,
    pub hover: Option<Brush>,
    pub track: Option<Brush>,
    pub opacity: f32,
    pub hover_opacity: f32,
    pub track_opacity: f32,
    pub glass: Vec<Effect>,
    pub hover_glass: Option<bool>,
    pub track_glass: Vec<Effect>,
}
impl Default for ScrollStyle {
    fn default() -> Self {
        Self {
            thumb: None,
            hover: None,
            track: None,
            opacity: 1.,
            hover_opacity: 1.,
            track_opacity: 1.,
            glass: vec![],
            hover_glass: None,
            track_glass: vec![],
        }
    }
}
fn filters(p: &Props, t: Theme, prefix: &str) -> Vec<Effect> {
    let mut effects = vec![];
    let blur = p.number(&format!("{prefix}blur"));
    if blur > 0. {
        effects.push(Effect::blur(blur));
    }
    effects.push(Effect::glass_style(p, t, prefix));
    effects
}
impl ScrollStyle {
    pub fn from_props(p: &Props, t: Theme) -> Self {
        let brush = |prefix: &str| {
            gradient(p, t, &format!("scrollbar_{prefix}gradient_")).or_else(|| {
                t.color(p.string(&format!("scrollbar_{prefix}color")))
                    .map(Into::into)
            })
        };
        let glass = p.boolean("scrollbar_liquid_glass");
        let hover_glass = p
            .has("scrollbar_hover_liquid_glass")
            .then(|| p.boolean("scrollbar_hover_liquid_glass"));
        let opacity =
            |key: &str, fallback| crate::components::shared::num(p, key, fallback).clamp(0., 1.);
        let normal = opacity("scrollbar_opacity", 1.);
        Self {
            thumb: brush(""),
            hover: brush("hover_"),
            track: brush("track_"),
            opacity: normal,
            hover_opacity: opacity("scrollbar_hover_opacity", normal),
            track_opacity: opacity("scrollbar_track_opacity", 1.),
            glass: if glass || hover_glass == Some(true) {
                filters(p, t, "scrollbar_glass_")
            } else {
                vec![]
            },
            hover_glass,
            track_glass: if p.boolean("scrollbar_track_liquid_glass") {
                filters(p, t, "scrollbar_track_glass_")
            } else {
                vec![]
            },
        }
    }
}
#[derive(Clone, Copy)]
pub struct ScrollFrame {
    pub rect: Rect,
    pub offset: Vec2,
    pub maximum: Vec2,
    pub hover: f32,
    pub pointer: Option<Vec2>,
    pub theme: Theme,
}
impl ScrollOptions {
    pub fn mode(&self, vertical: bool) -> BarMode {
        if !vertical && self.mode_x != BarMode::Inherit {
            self.mode_x
        } else if !self.show_bar {
            BarMode::Hidden
        } else if self.always {
            BarMode::Always
        } else if self.hover_only {
            BarMode::Hover
        } else {
            BarMode::Auto
        }
    }
    pub fn gutter(&self, max: Vec2) -> Vec2 {
        if !self.reserve_space {
            return Vec2::ZERO;
        }
        let size = self.hover_width.max(self.width) + self.inset * 2.;
        let at = |vertical| {
            if !(vertical && self.axis == Axis::Horizontal
                || !vertical && self.axis == Axis::Vertical)
                && self.mode(vertical) != BarMode::Hidden
                && (max[usize::from(vertical)] > 0.01 || self.mode(vertical) == BarMode::Always)
            {
                size
            } else {
                0.
            }
        };
        vec2(at(true), at(false))
    }
    pub fn metrics(
        &self,
        r: Rect,
        maximum: Vec2,
        offset: Vec2,
        hover: f32,
        vertical: bool,
    ) -> Option<(Rect, Rect)> {
        let mode = self.mode(vertical);
        if vertical && self.axis == Axis::Horizontal
            || !vertical && self.axis == Axis::Vertical
            || mode == BarMode::Hidden
        {
            return None;
        }
        let axis = usize::from(vertical);
        let max = maximum[axis];
        if max <= 0.01 && mode != BarMode::Always {
            return None;
        }
        let width = self.width + (self.hover_width - self.width) * hover.clamp(0., 1.);
        let size = r.extent();
        let other = if maximum[1 - axis] > 0.01 && self.mode(!vertical) != BarMode::Hidden {
            self.inset + width
        } else {
            0.
        };
        let track = (size[axis] - 2. * self.inset - other).max(0.);
        if width <= 0. || track <= 0. {
            return None;
        }
        let length = (track * size[axis] / (size[axis] + max))
            .max(self.min_thumb)
            .min(track);
        let start = self.inset + if !vertical && self.left { other } else { 0. };
        let at = start + (track - length) * (offset[axis] / max.max(0.001)).clamp(0., 1.);
        let side = if vertical && self.left {
            self.inset
        } else {
            size[1 - axis] - self.inset - width
        };
        let rect = |a, b| {
            if vertical {
                Rect::new(r.x + side, r.y + a, width, b)
            } else {
                Rect::new(r.x + a, r.y + side, b, width)
            }
        };
        Some((rect(start, track), rect(at, length)))
    }
    pub fn paint(&self, c: &mut Canvas, f: ScrollFrame) {
        let hover = f.hover.clamp(0., 1.);
        let radius = self.radius.unwrap_or(100.);
        let glass = |c: &mut Canvas, r: Rect, effects: &[Effect]| {
            if effects.is_empty() {
                return;
            }
            let mut effects = effects.to_vec();
            for effect in &mut effects {
                effect.glass_pointer(r, f.pointer.unwrap_or_default(), f.pointer.is_some());
            }
            c.backdrop(r, effects, [radius; 4]);
        };
        for vertical in [true, false] {
            let Some((track, bar)) = self.metrics(f.rect, f.maximum, f.offset, hover, vertical)
            else {
                continue;
            };
            let mode = self.mode(vertical);
            let alpha = if mode == BarMode::Hover || self.reveal_hover {
                hover
            } else if mode == BarMode::Always {
                1.
            } else {
                0.50 + 0.50 * hover
            };
            if alpha <= 0. {
                continue;
            }
            c.save();
            c.opacity(alpha);
            let default = self.thumb.unwrap_or(f.theme.fg_muted);
            if let Some(style) = &self.appearance {
                c.scope(|c| {
                    c.opacity(style.track_opacity);
                    glass(c, track, &style.track_glass);
                    if let Some(brush) = &style.track {
                        c.rect(track, radius, brush.clone());
                    } else if let Some(bg) = self.track {
                        c.rect(track, radius, bg);
                    }
                });
                let use_glass = !style.glass.is_empty()
                    && if hover >= 0.5 {
                        style.hover_glass.unwrap_or(true)
                    } else {
                        self.liquid_glass
                    };
                c.opacity(style.opacity + (style.hover_opacity - style.opacity) * hover);
                if use_glass {
                    glass(c, bar, &style.glass);
                }
                let paint = if hover >= 0.5 {
                    style.hover.as_ref().or(style.thumb.as_ref())
                } else {
                    style.thumb.as_ref()
                };
                if let Some(brush) = paint {
                    if use_glass {
                        c.opacity(0.25);
                    }
                    c.rect(bar, radius, brush.clone());
                } else if !use_glass {
                    c.rect(bar, radius, default);
                }
            } else {
                if let Some(bg) = self.track {
                    c.rect(track, radius, bg);
                }
                c.rect(bar, radius, default);
            }
            c.restore();
        }
    }
}
