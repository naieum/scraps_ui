use crate::components::shared;
use crate::prelude::*;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapGeometry {
    pub bounds: Rect,
    pub origin: Vec2,
    pub viewport: Rect,
    pub travel: f32,
    pub start: f32,
    pub line_height: f32,
    pub char_width: f32,
    pub maximum: f32,
}
impl MapGeometry {
    pub fn width(p: &Props, window: f32, available: f32) -> f32 {
        let cell = p.positive("minimap_column_width", 1.2);
        let min = p.positive("minimap_min_width_columns", 20.);
        let max = p.positive("minimap_max_width_columns", 80.).max(min);
        p.positive(
            "minimap_width",
            window * p.positive("minimap_width_fraction", 0.15),
        )
        .clamp(min * cell, max * cell)
        .min(available * 0.45)
    }
    pub fn new(p: &Props, r: Rect, area_height: f32, line_px: f32, scroll: f32, max: f32) -> Self {
        let line_height = p.positive("minimap_line_height", 2.5).max(0.1);
        let char_width = p.positive("minimap_column_width", 1.2).max(0.1);
        let pad = shared::num(p, "minimap_padding", 4.).min(r.h * 0.4);
        let extent = (r.h - pad * 2.).max(1.);
        let ratio = line_height / line_px.max(1.);
        let height = (area_height * ratio)
            .max(p.positive("minimap_viewport_min_height", 12.))
            .min(extent);
        let travel = (max * ratio).min((extent - height).max(0.));
        let fraction = if max > 0. {
            (scroll / max).clamp(0., 1.)
        } else {
            0.
        };
        let y = r.y + pad + travel * fraction;
        Self {
            bounds: r,
            origin: vec2(r.x + pad, y - scroll * ratio),
            viewport: Rect::new(r.x, y, r.w, height),
            travel,
            start: r.y + pad,
            line_height,
            char_width,
            maximum: max,
        }
    }
    pub fn scroll_for(&self, y: f32, anchor: f32) -> f32 {
        if self.travel <= 0. {
            return 0.;
        }
        let ratio = self.maximum / self.travel;
        ((y - anchor - self.start) * ratio).clamp(0., self.maximum)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct MapSegment {
    pub column: usize,
    pub end: usize,
    pub color: Color,
}
fn syntax_color(p: &Props, t: Theme, part: &str, fallback: Color) -> Color {
    let s = part.trim_start();
    let k = if s.starts_with("//") || s.starts_with("/*") || s.starts_with('#') {
        "minimap_comment_color"
    } else if s.starts_with(['"', '\'', '\x60']) {
        "minimap_string_color"
    } else if s.starts_with(|c: char| c.is_ascii_digit()) {
        "minimap_number_color"
    } else if s.starts_with(char::is_uppercase) {
        "minimap_type_color"
    } else if s.starts_with(|c: char| c.is_ascii_punctuation()) {
        "minimap_punctuation_color"
    } else if matches!(
        s.split_whitespace().next().unwrap_or_default(),
        "let"
            | "fn"
            | "const"
            | "if"
            | "else"
            | "use"
            | "pub"
            | "while"
            | "do"
            | "false"
            | "true"
            | "impl"
            | "self"
            | "for"
            | "in"
            | "struct"
            | "enum"
            | "class"
            | "return"
            | "def"
            | "var"
            | "function"
            | "async"
            | "await"
            | "match"
            | "import"
            | "static"
            | "mod"
            | "int"
            | "void"
    ) {
        "minimap_keyword_color"
    } else {
        "minimap_text_color"
    };
    p.color(k, t, fallback)
}
/// Emit contiguous same-color spans after expanding tabs. A per-line budget
/// keeps a single large line from monopolizing the minimap.
pub fn segments(
    p: &Props,
    t: Theme,
    text: &Text,
    start: usize,
    line: &str,
    columns: usize,
) -> Vec<MapSegment> {
    let mut out = Vec::<MapSegment>::new();
    let tabs = p.positive("minimap_tab_columns", 4.).clamp(1., 64.) as usize;
    let merge = shared::num(p, "minimap_merge_gap_columns", 1.) as usize;
    let max = p
        .positive("minimap_max_segments_per_line", 64.)
        .clamp(1., 2048.) as usize;
    let mut span = text.spans.partition_point(|s| s.range.end <= start);
    let mut previous = usize::MAX;
    let mut column = 0;
    let default = p.color("minimap_text_color", t, t.fg_muted);
    let mut color = default;
    for (at, g) in line.grapheme_indices(true) {
        if column >= columns {
            break;
        }
        if g == "\t" {
            column += tabs - column % tabs;
            continue;
        }
        if g.starts_with(char::is_whitespace) {
            column += 1;
            continue;
        }
        let offset = start + at;
        while text.spans.get(span).is_some_and(|v| v.range.end <= offset) {
            span += 1;
        }
        let current = text.spans.get(span).filter(|v| v.range.contains(&offset));
        if current.is_none() {
            color = default;
            previous = usize::MAX;
        } else if let Some(a) = current
            && span != previous
        {
            color = syntax_color(
                p,
                t,
                text.value.get(a.range.clone()).unwrap_or_default(),
                a.color.unwrap_or(default),
            );
            previous = span;
        }
        if let Some(last) = out.last_mut()
            && last.color == color
            && column.saturating_sub(last.end) <= merge
        {
            last.end = column + 1;
        } else {
            if out.len() >= max {
                break;
            }
            out.push(MapSegment {
                column,
                end: column + 1,
                color,
            });
        }
        column += 1;
    }
    out
}
pub(super) fn draw(
    ctx: &mut PaintCtx<'_>,
    p: &Props,
    geom: MapGeometry,
    text: &Text,
    active: bool,
) {
    let t = ctx.theme;
    let r = geom.bounds;
    let columns = ((r.right() - geom.origin.x) / geom.char_width)
        .ceil()
        .clamp(1., 4096.) as usize;
    let min_width = p.positive("minimap_min_segment_width", 1.);
    let height = (geom.line_height * p.positive("minimap_line_fill", 0.58))
        .max(p.positive("minimap_min_line_thickness", 1.));
    let hover = ctx.interaction.inside && geom.viewport.contains(ctx.interaction.pointer);
    ctx.canvas.scope(|c| {
        c.clip(r);
        c.opacity(shared::num(p, "minimap_opacity", 1.));
        c.rect(r, 0., p.color("minimap_background", t, t.bg.opacity(0.55)));
        let mut start = 0;
        for (i, line) in text.value.split_inclusive('\n').enumerate() {
            let y = geom.origin.y + i as f32 * geom.line_height;
            if y >= r.bottom() {
                break;
            }
            if y + height >= r.y {
                for s in segments(p, t, text, start, line, columns) {
                    let left = geom.origin.x + s.column as f32 * geom.char_width;
                    let w = ((s.end - s.column) as f32 * geom.char_width).max(min_width);
                    c.rect(Rect::new(left, y, w, height), 0., s.color.opacity(0.78));
                }
            }
            start += line.len();
        }
        if p.get("minimap_show_viewport").is_none() || p.boolean("minimap_show_viewport") {
            let bg = p.color("minimap_viewport", t, t.fg.opacity(0.12));
            let bg = if active {
                p.color("minimap_viewport_active", t, t.primary.opacity(0.25))
            } else if hover {
                p.color("minimap_viewport_hover", t, t.fg.opacity(0.21))
            } else {
                bg
            };
            c.box_style(
                geom.viewport,
                [2.; 4],
                bg,
                p.color("minimap_viewport_border", t, t.border),
                shared::num(p, "minimap_viewport_border_width", 1.),
            );
        }
    });
}
