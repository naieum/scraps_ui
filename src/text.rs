//! Unicode layout shared by measurement, painting, selection and hit testing.
use crate::{Color, Rect};
use cosmic_text::{
    self as ct, Attrs, Buffer, Cursor, Family, FontSystem, Metrics, Shaping, SwashCache,
};
use glam::{Vec2, vec2};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    rc::Rc,
    sync::Arc,
};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub enum TextAlign {
    #[default]
    Start,
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub line_height: f32,
    pub family: Arc<str>,
    pub weight: u16,
    pub italic: bool,
    /// Extra advance in logical pixels, independent of font size.
    pub letter_spacing: f32,
    pub color: Option<Color>,
    pub align: TextAlign,
    pub wrap: bool,
    pub line_clamp: Option<usize>,
    pub tab_width: u16,
}
impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 14.,
            line_height: 0.,
            family: "Inter".into(),
            weight: 400,
            italic: false,
            letter_spacing: 0.,
            color: None,
            align: TextAlign::Start,
            wrap: true,
            line_clamp: None,
            tab_width: 4,
        }
    }
}
impl TextStyle {
    pub fn new(size: f32, color: Color) -> Self {
        Self {
            size,
            color: Some(color),
            ..Self::default()
        }
    }
    pub fn bold(mut self) -> Self {
        self.weight = 700;
        self
    }
    pub fn mono(mut self) -> Self {
        self.family = "Lilex".into();
        self
    }
    pub fn single_line(mut self) -> Self {
        self.wrap = false;
        self.line_clamp = Some(1);
        self
    }
    pub fn align(mut self, a: TextAlign) -> Self {
        self.align = a;
        self
    }
    pub fn height(&self) -> f32 {
        if self.line_height > 0. {
            self.line_height
        } else {
            (self.size * 1.4).ceil().max(1.)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub weight: Option<u16>,
    pub background: Option<Color>,
    pub color: Option<Color>,
    pub italic: bool,
    pub mono: bool,
    pub underline: bool,
    pub strike: bool,
    pub link: Option<Arc<str>>,
}
impl Span {
    pub fn new(range: Range<usize>) -> Self {
        Self {
            range,
            ..Default::default()
        }
    }
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }
    pub fn bold(mut self) -> Self {
        self.weight = Some(700);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Text {
    pub value: Arc<str>,
    pub style: TextStyle,
    /// Byte ranges, ordered and non-overlapping.
    pub spans: Vec<Span>,
}
impl Text {
    pub fn new(value: impl Into<Arc<str>>) -> Self {
        Self {
            value: value.into(),
            ..Self::default()
        }
    }
    pub fn styled(value: impl Into<Arc<str>>, style: TextStyle) -> Self {
        Self {
            style,
            ..Self::new(value)
        }
    }
    pub fn span(mut self, span: Span) -> Self {
        self.spans.push(span);
        self
    }
    pub fn geometry_key(&self, width: Option<f32>) -> u64 {
        let mut h = DefaultHasher::new();
        self.value.hash(&mut h);
        let s = &self.style;
        (
            s.size.to_bits(),
            s.line_height.to_bits(),
            s.weight,
            s.italic,
            &s.family,
            s.letter_spacing.to_bits(),
            s.align,
            s.wrap,
            s.line_clamp,
            s.tab_width,
            width.map(f32::to_bits),
        )
            .hash(&mut h);
        for span in &self.spans {
            (&span.range, span.weight, span.italic, span.mono).hash(&mut h);
        }
        h.finish()
    }
}
impl From<&str> for Text {
    fn from(s: &str) -> Self {
        Self::new(s)
    }
}
impl From<String> for Text {
    fn from(s: String) -> Self {
        Self::new(s)
    }
}
impl From<Arc<str>> for Text {
    fn from(s: Arc<str>) -> Self {
        Self::new(s)
    }
}

#[derive(Debug)]
pub struct ShapedText {
    pub buffer: Buffer,
    pub size: Vec2,
    pub lines: usize,
    offsets: Vec<usize>,
}
impl ShapedText {
    pub fn line_offset(&self, line: usize) -> usize {
        self.offsets.get(line).copied().unwrap_or_default()
    }
    pub fn hit(&self, p: Vec2) -> usize {
        self.buffer
            .hit(p.x, p.y)
            .and_then(|c| self.offsets.get(c.line).map(|n| n + c.index))
            .unwrap_or(0)
    }
    fn cursor(&self, index: usize) -> Cursor {
        let line = self
            .offsets
            .partition_point(|n| *n <= index)
            .saturating_sub(1);
        Cursor::new(line, index.saturating_sub(self.offsets[line]))
    }
    pub fn caret(&self, index: usize) -> Rect {
        let cursor = self.cursor(index);
        for r in self
            .buffer
            .layout_runs()
            .filter(|r| r.line_i == cursor.line)
        {
            if let Some(x) = r.cursor_position(&cursor) {
                return Rect::new(x, r.line_top, 1.4, r.line_height);
            }
        }
        Rect::new(0., 0., 1.4, self.buffer.metrics().line_height)
    }
    pub fn selection(&self, range: Range<usize>) -> Vec<Rect> {
        let (a, b) = (self.cursor(range.start), self.cursor(range.end));
        let mut rects = vec![];
        for r in self
            .buffer
            .layout_runs()
            .filter(|r| r.line_i >= a.line && r.line_i <= b.line)
        {
            for (x, w) in r.highlight(a, b) {
                rects.push(Rect::new(x, r.line_top, w, r.line_height));
            }
        }
        rects
    }
}

/// One font database per runtime. Rasterization is deferred until a glyph misses the GPU atlas.
pub struct TextSystem {
    fonts: FontSystem,
    pub(crate) font_set: u64,
    #[cfg(feature = "baked-atlas")]
    pub(crate) inter: ct::fontdb::ID,
    raster: SwashCache,
    cache: HashMap<u64, (u64, Rc<ShapedText>)>,
    stamp: u64,
    pub shape_count: u64,
}
impl Default for TextSystem {
    fn default() -> Self {
        Self::new(true)
    }
}
impl TextSystem {
    /// Pass false to use only the bundled Inter and Lilex faces, e.g. in pixel tests.
    pub fn new(system: bool) -> Self {
        let mut db = ct::fontdb::Database::new();
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let font_set = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _inter = db.load_font_source(ct::fontdb::Source::Binary(Arc::new(
            include_bytes!("../assets/fonts/Inter.ttf").as_slice(),
        )))[0];
        for bytes in [
            include_bytes!("../assets/fonts/Lilex-Regular.ttf").as_slice(),
            include_bytes!("../assets/fonts/Lilex-Bold.ttf").as_slice(),
        ] {
            db.load_font_source(ct::fontdb::Source::Binary(Arc::new(bytes)));
        }
        if system {
            db.load_system_fonts();
        }
        db.set_sans_serif_family("Inter");
        db.set_monospace_family("Lilex");
        Self {
            font_set,
            #[cfg(feature = "baked-atlas")]
            inter: _inter,
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            raster: SwashCache::new(),
            cache: HashMap::new(),
            stamp: 0,
            shape_count: 0,
        }
    }
    pub fn add_font(&mut self, data: Vec<u8>) {
        self.fonts.db_mut().load_font_data(data);
        self.cache.clear();
    }
    pub fn rasterize(&mut self, key: ct::CacheKey) -> Option<ct::SwashImage> {
        self.raster.get_image_uncached(&mut self.fonts, key)
    }
    pub fn layout(&mut self, text: &Text, width: Option<f32>) -> Rc<ShapedText> {
        let width = width.filter(|w| w.is_finite()).map(|w| w.max(0.));
        let key = text.geometry_key(width);
        self.stamp += 1;
        if let Some((stamp, run)) = self.cache.get_mut(&key) {
            *stamp = self.stamp;
            return run.clone();
        }
        self.shape_count += 1;
        let s = &text.style;
        let mut buffer =
            Buffer::new_empty(Metrics::new(s.size.clamp(1., 2048.), s.height().max(1.)));
        buffer.set_size(width, s.line_clamp.map(|n| n.max(1) as f32 * s.height()));
        buffer.set_tab_width(s.tab_width);
        buffer.set_wrap(if s.wrap {
            ct::Wrap::WordOrGlyph
        } else {
            ct::Wrap::None
        });
        if let Some(n) = s.line_clamp {
            buffer.set_ellipsize(ct::Ellipsize::End(ct::EllipsizeHeightLimit::Lines(
                n.max(1),
            )));
        }
        let align = match s.align {
            TextAlign::Start => None,
            TextAlign::Left => Some(ct::Align::Left),
            TextAlign::Right => Some(ct::Align::Right),
            TextAlign::Center => Some(ct::Align::Center),
            TextAlign::Justify => Some(ct::Align::Justified),
        };
        let attrs = Attrs::new()
            .family(Family::Name(&s.family))
            .weight(ct::Weight(s.weight))
            .letter_spacing(s.letter_spacing / s.size.clamp(1., 2048.))
            .style(if s.italic {
                ct::Style::Italic
            } else {
                ct::Style::Normal
            });
        if text.spans.is_empty() {
            buffer.set_text(&text.value, &attrs, Shaping::Advanced, align);
        } else {
            let mut pieces = vec![];
            let mut end = 0;
            for (i, span) in text.spans.iter().enumerate() {
                let Some(slice) = text.value.get(span.range.clone()) else {
                    continue;
                };
                if span.range.start < end || slice.is_empty() {
                    continue;
                }
                if span.range.start > end {
                    pieces.push((&text.value[end..span.range.start], attrs.clone()));
                }
                let mut a = attrs.clone().metadata(i + 1);
                if span.mono {
                    a = a.family(Family::Name("Lilex"));
                }
                if span.italic {
                    a = a.style(ct::Style::Italic);
                }
                if let Some(w) = span.weight {
                    a = a.weight(ct::Weight(w));
                }
                pieces.push((slice, a));
                end = span.range.end;
            }
            if end < text.value.len() {
                pieces.push((&text.value[end..], attrs.clone()));
            }
            buffer.set_rich_text(pieces, &attrs, Shaping::Advanced, align);
        }
        buffer.shape_until_scroll(&mut self.fonts, false);
        let mut size = vec2(0., s.height());
        let mut lines = 0;
        for r in buffer.layout_runs() {
            size.x = size.x.max(r.line_w);
            size.y = size.y.max(r.line_top + r.line_height);
            lines += 1;
        }
        let offsets = std::iter::once(0)
            .chain(text.value.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let run = Rc::new(ShapedText {
            buffer,
            size,
            lines,
            offsets,
        });
        if self.cache.len() >= 1024 {
            let oldest = self.stamp.saturating_sub(768);
            self.cache.retain(|_, (stamp, _)| *stamp > oldest);
        }
        if text.value.len() <= 65536 {
            self.cache.insert(key, (self.stamp, run.clone()));
        }
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spacing_is_in_logical_pixels() {
        let mut sys = TextSystem::new(false);
        let mut t = Text::new("TEST");
        for size in [12., 38.] {
            t.style.size = size;
            t.style.letter_spacing = 0.;
            let width = sys.layout(&t, None).size.x;
            t.style.letter_spacing = 1.;
            let delta = sys.layout(&t, None).size.x - width;
            assert!(
                (delta - 4.).abs() < 0.1,
                "size {size} actual spacing {delta}"
            );
        }
    }
    #[test]
    fn visual_lines_and_byte_selections() {
        let mut sys = TextSystem::new(false);
        let mut t = Text::new("café and water\nnext");
        let r = sys.layout(&t, Some(75.));
        assert!(r.lines >= 3);
        assert!(r.caret(16).y >= 2. * t.style.height());
        assert_eq!(r.selection(0..5).len(), 1);
        t.style.color = Some(Color::WHITE);
        assert!(Rc::ptr_eq(&r, &sys.layout(&t, Some(75.))));
        t.style.line_clamp = Some(1);
        assert_eq!(sys.layout(&t, Some(50.)).lines, 1);
    }
}
