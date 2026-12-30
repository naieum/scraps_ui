//! CSS declarations shared by the live preview and Porter.
use crate::{
    animation::{
        Composition,
        css::{self, Value},
    },
    prelude::*,
    taffy::{
        self,
        prelude::{auto, length, percent},
    },
};
use anyhow::{Context, Result, bail, ensure};

fn length_value(s: &str) -> Result<f32> {
    Ok(css::Length::parse(s)?.px)
}
fn dimension(s: &str) -> Result<crate::Length> {
    Ok(match s {
        "auto" => crate::AUTO,
        "fit-content" => taffy::Dimension::fit_content().into(),
        "min-content" => taffy::Dimension::min_content().into(),
        "max-content" => taffy::Dimension::max_content().into(),
        _ if s.ends_with('%') => pct(s[..s.len() - 1].parse()?),
        _ => length_value(s)?.into(),
    })
}
fn color(t: Theme, s: &str) -> Result<Color> {
    t.color(s).with_context(|| format!("unknown color {s}"))
}
fn alignment(s: &str) -> Result<crate::Align> {
    use crate::Align as A;
    Ok(match s {
        "flex-start" | "start" => A::START,
        "center" => A::CENTER,
        "end" | "flex-end" => A::END,
        "stretch" => A::STRETCH,
        "baseline" => A::BASELINE,
        _ => bail!("unsupported alignment {s}"),
    })
}
fn justify(s: &str) -> Result<crate::Justify> {
    use crate::Justify as J;
    Ok(match s {
        "flex-start" | "start" | "left" => J::START,
        "end" | "flex-end" | "right" => J::END,
        "center" => J::CENTER,
        "space-between" => J::SPACE_BETWEEN,
        "space-around" => J::SPACE_AROUND,
        "space-evenly" => J::SPACE_EVENLY,
        _ => bail!("unsupported justification {s}"),
    })
}
fn tracks(s: &str) -> Result<u16> {
    if let Some(body) = s.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
        let (count, unit) = body.split_once(',').context("invalid grid repeat")?;
        ensure!(
            matches!(unit.trim(), "1fr" | "minmax(0, 1fr)" | "minmax(0,1fr)"),
            "only equal grid tracks supported"
        );
        return Ok(count.trim().parse()?);
    }
    let values = css::split(s, ' ')?;
    ensure!(
        values.iter().all(|s| *s == "1fr"),
        "only equal grid tracks supported"
    );
    Ok(values.len().try_into()?)
}
fn apply_text(e: &mut Element, f: &impl Fn(&mut TextStyle)) {
    if let Some(text) = &mut e.text {
        f(&mut text.style);
    }
    for child in &mut e.children {
        apply_text(child, f);
    }
}
/// Apply one validated native style, returning an error for an unmapped declaration.
pub fn declaration(mut e: Element, key: &str, value: &str, t: Theme) -> Result<Element> {
    let s = value.trim();
    match key {
        "display" => {
            e = match s {
                "none" => e.hidden(),
                "flex" | "inline-flex" => e.flex_row(),
                "grid" | "inline-grid" => e.grid(),
                "block" | "inline-block" | "inline" => e.flex_col(),
                _ => bail!("unsupported display {s}"),
            }
        }
        "position" => {
            e = match s {
                "absolute" | "fixed" => e.absolute(),
                "relative" | "static" => e.relative(),
                _ => bail!("unsupported positioning {s}"),
            }
        }
        "width" => e = e.w(dimension(s)?),
        "height" => e = e.h(dimension(s)?),
        "min-width" => e = e.min_w(dimension(s)?),
        "min-height" => e = e.min_h(dimension(s)?),
        "max-width" => e = e.max_w(dimension(s)?),
        "max-height" => e = e.max_h(dimension(s)?),
        "top" => e = e.top(dimension(s)?),
        "right" => e = e.right(dimension(s)?),
        "bottom" => e = e.bottom(dimension(s)?),
        "left" => e = e.left(dimension(s)?),
        "aspect-ratio" => {
            let (a, b) = s.split_once('/').unwrap_or((s, "1"));
            let v = a.trim().parse::<f32>()? / b.trim().parse::<f32>()?;
            ensure!(v.is_finite() && v > 0., "bad aspect ratio");
            e = e.aspect_ratio(v);
        }
        "direction" => {
            e = e.direction(match s {
                "rtl" => crate::Direction::Rtl,
                "ltr" => crate::Direction::Ltr,
                _ => bail!("unknown writing direction"),
            })
        }
        "flex-direction" => {
            e.style.flex_direction = match s {
                "row" => taffy::FlexDirection::Row,
                "column" => taffy::FlexDirection::Column,
                "row-reverse" => taffy::FlexDirection::RowReverse,
                "column-reverse" => taffy::FlexDirection::ColumnReverse,
                _ => bail!("unknown flex direction"),
            }
        }
        "flex-wrap" => {
            e.style.flex_wrap = match s {
                "nowrap" => taffy::FlexWrap::NoWrap,
                "wrap" => taffy::FlexWrap::Wrap,
                "wrap-reverse" => taffy::FlexWrap::WrapReverse,
                _ => bail!("bad wrap mode"),
            }
        }
        "align-items" => e = e.items(alignment(s)?),
        "align-self" => e = e.align_self(alignment(s)?),
        "justify-content" => e = e.justify(justify(s)?),
        "grid-template-columns" => e = e.grid_cols(tracks(s)?),
        "grid-template-rows" => e = e.grid_rows(tracks(s)?),
        "grid-column" => e = e.grid_col(s.parse()?),
        "grid-row" => e = e.grid_row(s.parse()?),
        "flex-basis" => e = e.basis(dimension(s)?),
        "order" => e = e.order(s.parse()?),
        "flex" => {
            e = match s {
                "none" => e.grow(0.).shrink(0.).basis(crate::AUTO),
                "auto" => e.grow(1.).shrink(1.).basis(crate::AUTO),
                _ => {
                    let values = css::split(s, ' ')?;
                    ensure!((1..=3).contains(&values.len()), "invalid flex shorthand");
                    let grow = values[0].parse()?;
                    let shrink = values.get(1).unwrap_or(&"1").parse()?;
                    let basis = dimension(values.get(2).unwrap_or(&"0%"))?;
                    e.grow(grow).shrink(shrink).basis(basis)
                }
            }
        }
        "overflow" | "overflow-y" | "overflow-x" => {
            e = match s {
                "clip" | "hidden" => e.clip(),
                "visible" => e,
                "scroll" | "auto" => {
                    if key == "overflow-x" {
                        e.scroll_x()
                    } else if key == "overflow-y" {
                        e.scroll_y()
                    } else {
                        e.scroll(ScrollOptions {
                            axis: Axis::Both,
                            ..Default::default()
                        })
                    }
                }
                _ => bail!("unsupported overflow {s}"),
            }
        }
        "margin" | "padding" | "inset" => {
            let a = css::split(s, ' ')?;
            let [top, right, bottom, left] = match &*a {
                [v] => [*v; 4],
                [v, h] => [*v, *h, *v, *h],
                [v, h, b] => [*v, *h, *b, *h],
                [t, r, b, l] => [*t, *r, *b, *l],
                _ => bail!("expected one to four edges"),
            };
            if key == "padding" {
                let pad = |s: &str| -> Result<taffy::LengthPercentage> {
                    let l = css::Length::parse(s)?;
                    ensure!(l.intrinsic == 0., "invalid padding");
                    Ok(if s.ends_with('%') {
                        percent(l.relative)
                    } else {
                        length(l.px.max(0.))
                    })
                };
                e.style.padding = taffy::Rect {
                    top: pad(top)?,
                    right: pad(right)?,
                    bottom: pad(bottom)?,
                    left: pad(left)?,
                };
            } else {
                let values = taffy::Rect {
                    top: dimension(top)?.into(),
                    right: dimension(right)?.into(),
                    bottom: dimension(bottom)?.into(),
                    left: dimension(left)?.into(),
                };
                if key == "margin" {
                    e.style.margin = values;
                } else {
                    e.style.inset = values;
                }
            }
        }
        "margin-left" | "margin-right" | "margin-top" | "margin-bottom" if s == "auto" => {
            let m = &mut e.style.margin;
            match key {
                "margin-left" => m.left = auto(),
                "margin-right" => m.right = auto(),
                "margin-top" => m.top = auto(),
                _ => m.bottom = auto(),
            }
        }
        "background" | "background-image" if s.contains("gradient(") => {
            e = e.bg(css::Gradient::parse(s)?.brush())
        }
        "background" | "background-color" => e = e.bg(color(t, s)?),
        "color" => {
            let col = color(t, s)?;
            apply_text(&mut e, &|style| style.color = Some(col));
        }
        "border-color" => e.visual.border = color(t, s)?,
        "border" => {
            if s == "none" || s == "0" {
                e.visual.width = 0.;
            } else {
                let mut width = 1.;
                let mut col = t.border;
                for part in css::split(s, ' ')? {
                    if part == "solid" {
                        continue;
                    }
                    if let Ok(n) = length_value(part) {
                        width = n;
                    } else {
                        col = color(t, part)?;
                    }
                }
                e = e.border(width, col);
            }
        }
        "border-style" if s == "solid" => (),
        "border-radius" if s.ends_with('%') && !s.contains(' ') => {
            let n = css::Length::parse(s)?.relative;
            e = e.motion(move |e, c| e.visual.radii = [n * c.bounds.extent().min_element(); 4]);
        }
        "font-size" | "letter-spacing" | "line-height" => {
            let v = length_value(s)?;
            apply_text(&mut e, &|style| match key {
                "font-size" => {
                    if style.line_height > 0. {
                        style.line_height *= v.max(1.) / style.size.max(1.);
                    }
                    style.size = v.max(1.);
                }
                "letter-spacing" => style.letter_spacing = v,
                _ => {
                    style.line_height = if !s.ends_with("px") && v <= 5. {
                        style.size * v
                    } else {
                        v
                    }
                }
            });
        }
        "font-weight" => {
            let weight = crate::components::shared::weight(s);
            apply_text(&mut e, &|style| style.weight = weight);
        }
        "font-style" => apply_text(&mut e, &|style| style.italic = s == "italic"),
        "font-family" => {
            let family = s
                .split(',')
                .next()
                .unwrap()
                .trim()
                .trim_matches(['\'', '"']);
            let name = match family {
                "monospace" => "Lilex",
                "sans-serif" | "system-ui" => "Inter",
                s => s,
            };
            apply_text(&mut e, &|style| style.family = name.into());
        }
        "white-space" => apply_text(&mut e, &|style| style.wrap = !matches!(s, "nowrap" | "pre")),
        "text-align" => {
            let align = crate::components::shared::align(s);
            apply_text(&mut e, &|style| style.align = align);
        }
        "text-overflow" if s == "ellipsis" => apply_text(&mut e, &|style| {
            style.wrap = false;
            style.line_clamp = Some(1);
        }),
        "cursor" => {
            e = e.cursor(match s {
                "pointer" => Cursor::Pointer,
                "text" => Cursor::Text,
                "move" => Cursor::Move,
                "crosshair" => Cursor::Crosshair,
                "grab" => Cursor::Grab,
                "grabbing" => Cursor::Grabbing,
                "wait" => Cursor::Wait,
                "not-allowed" => Cursor::NotAllowed,
                "default" | "auto" => Cursor::Default,
                "none" => Cursor::Hidden,
                _ => bail!("unknown cursor"),
            })
        }
        "pointer-events" => e = e.pointer_events(s != "none"),
        "box-sizing" if s == "border-box" => (),
        "box-sizing" if s == "content-box" => e.style.box_sizing = taffy::BoxSizing::ContentBox,
        key if key.starts_with("hover-") || key.starts_with("pressed-") => {
            let (state, key) = key.split_once('-').unwrap();
            let hovered = state == "hover";
            if key == "background" {
                let c = color(t, s)?;
                e = if hovered {
                    e.hover_bg(c)
                } else {
                    e.pressed_bg(c)
                };
            } else {
                let v = Value::parse(key, s)?;
                let key = key.to_owned();
                e = e.motion(move |e, c| {
                    if if hovered {
                        c.interaction.hovered
                    } else {
                        c.interaction.pressed
                    } {
                        v.apply(&key, e, css::Geometry::from(&*c), Composition::Replace);
                    }
                });
            }
        }

        "clip-path" | "transform" => {
            let v = Value::parse(key, s)?;
            let key = key.to_owned();
            e = e.motion(move |e, c| {
                v.apply(&key, e, css::Geometry::from(&*c), Composition::Replace)
            });
        }
        "z-index" => e = e.z_index(s.parse()?),
        _ => {
            Value::parse(key, s)?.apply(key, &mut e, css::Geometry::default(), Composition::Replace)
        }
    }
    Ok(e)
}
impl Element {
    pub fn css(self, theme: Theme, style: &str) -> Result<Self> {
        let mut e = self;
        for part in css::split(style, ';')? {
            let (k, v) = part
                .split_once(':')
                .context("expected property and value")?;
            e = declaration(e, k.trim(), v, theme)?;
        }
        Ok(e)
    }
}
