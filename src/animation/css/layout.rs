use super::*;
use crate::taffy::prelude::length;
impl Value {
    pub fn apply(&self, name: &str, e: &mut Element, g: Geometry, composition: Composition) {
        let replace = composition == Composition::Replace;
        match self {
            Self::Number(n) => match name {
                "opacity" => {
                    let base = if replace {
                        0.
                    } else {
                        e.visual.opacity.unwrap_or(1.)
                    };
                    e.visual.opacity = Some((base + n).clamp(0., 1.));
                }
                "font-weight" => {
                    e.text.get_or_insert_default().style.weight = n.clamp(1., 1000.) as u16
                }
                "flex-grow" => e.style.flex_grow = n.max(0.),
                "flex-shrink" => e.style.flex_shrink = n.max(0.),
                "z-index" => e.z = *n as i32,
                _ => (),
            },
            Self::Color(col) => {
                let color = |base: Color| {
                    if replace {
                        *col
                    } else {
                        Color(std::array::from_fn(|i| {
                            (base.0[i] + col.0[i]).clamp(0., 1.)
                        }))
                    }
                };
                match name {
                    "background-color" => e.visual.fill = color(e.visual.fill.first()).into(),
                    "border-color" => e.visual.border = color(e.visual.border),
                    "color" => {
                        let style = &mut e.text.get_or_insert_default().style;
                        style.color = Some(color(style.color.unwrap_or_default()));
                    }
                    _ => (),
                }
            }
            Self::Gradient(gradient) => e.visual.fill = gradient.brush(),
            Self::Clip(mask) => e.visual.clip_path = Some(mask.resolve(g.bounds)),
            Self::Shadows(shadows) => {
                if replace {
                    e.visual.shadows.clear();
                }
                e.visual.shadows.extend_from_slice(shadows);
            }
            Self::Filters(filters) => {
                let backdrop = name == "backdrop-filter";
                if replace {
                    if backdrop {
                        e.visual.backdrop.clear();
                    } else {
                        e.visual.filters.clear();
                    }
                }
                for f in filters {
                    f.apply(e, backdrop);
                }
            }
            Self::Transform(transform) => {
                let matrix = transform.matrix(g.bounds);
                e.visual.transform = match composition {
                    Composition::Replace => matrix,
                    Composition::Add => e.visual.transform * matrix,
                    Composition::Accumulate => {
                        let (a, ra, ta) = e.visual.transform.to_scale_rotation_translation();
                        let (b, rb, tb) = matrix.to_scale_rotation_translation();
                        let result = Mat4::from_scale_rotation_translation(
                            a + b - Vec3::ONE,
                            ra * rb,
                            ta + tb,
                        );
                        if result.is_finite() {
                            result
                        } else {
                            e.visual.transform * matrix
                        }
                    }
                };
            }
            Self::Length(l) => {
                let y = usize::from(matches!(
                    name,
                    "height"
                        | "min-height"
                        | "max-height"
                        | "bottom"
                        | "top"
                        | "row-gap"
                        | "line-height"
                ));
                let n = l.resolve(g.parent[y], g.intrinsic[y]);
                let v = n.max(0.);
                let dim: crate::Length = if l.intrinsic == 1. {
                    crate::AUTO
                } else {
                    v.into()
                };
                let s = &mut e.style;
                match name {
                    "width" => s.size.width = dim.into(),
                    "height" => s.size.height = dim.into(),
                    "min-width" => s.min_size.width = dim.into(),
                    "min-height" => s.min_size.height = dim.into(),
                    "max-width" => s.max_size.width = dim.into(),
                    "max-height" => s.max_size.height = dim.into(),
                    "left" => s.inset.left = length(n),
                    "right" => s.inset.right = length(n),
                    "top" => s.inset.top = length(n),
                    "bottom" => s.inset.bottom = length(n),
                    "padding-left" => s.padding.left = length(v),
                    "padding-right" => s.padding.right = length(v),
                    "padding-top" => s.padding.top = length(v),
                    "padding-bottom" => s.padding.bottom = length(v),
                    "margin-left" => s.margin.left = length(n),
                    "margin-right" => s.margin.right = length(n),
                    "margin-top" => s.margin.top = length(n),
                    "margin-bottom" => s.margin.bottom = length(n),
                    "row-gap" => s.gap.height = length(v),
                    "column-gap" => s.gap.width = length(v),
                    "flex-basis" => s.flex_basis = dim.into(),
                    "font-size" => e.text.get_or_insert_default().style.size = v.max(1.),
                    "line-height" => e.text.get_or_insert_default().style.line_height = v,
                    "letter-spacing" => e.text.get_or_insert_default().style.letter_spacing = n,
                    "border-width" => e.visual.width = v,
                    _ => (),
                }
            }
            Self::Edges(values) => {
                let [t, r, b, l] = std::array::from_fn(|i| {
                    values[i].resolve(g.parent[if name == "inset" { (i + 1) % 2 } else { 0 }], 0.)
                });
                let style = &mut e.style;
                macro_rules! write_edges {
                    ($field:ident) => {
                        style.$field.top = length(t);
                        style.$field.right = length(r);
                        style.$field.bottom = length(b);
                        style.$field.left = length(l);
                    };
                }
                match name {
                    "inset" => {
                        write_edges!(inset);
                    }
                    "margin" => {
                        write_edges!(margin);
                    }
                    "padding" => {
                        write_edges!(padding);
                    }
                    "gap" => {
                        style.gap.height = length(t.max(0.));
                        style.gap.width = length(r.max(0.));
                    }
                    "border-radius" => {
                        e.visual.radii =
                            values.map(|v| v.resolve(g.bounds.min_element(), 0.).max(0.))
                    }
                    _ => (),
                }
            }
            Self::Discrete(s) => {
                if name == "display" && s == "none" {
                    e.style.display = crate::taffy::Display::None;
                }
                if name == "visibility" && s == "hidden" {
                    e.visual.opacity = Some(0.);
                    e.ignore_pointer = true;
                }
            }
        }
    }
}
