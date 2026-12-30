use super::minimap::MapGeometry;
use super::*;
use crate::{TextSystem, components::shared, ime::Composition, prelude::*, text::ShapedText};
use std::{cell::RefCell, rc::Rc, sync::LazyLock};
use syntect::{
    easy::HighlightLines,
    highlighting::{FontStyle, ThemeSet},
    parsing::SyntaxSet,
    util::LinesWithEndings,
};

static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEMES: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);

pub fn highlight(source: &str, language: &str, t: Theme) -> Vec<Span> {
    if language.is_empty() || language == "none" {
        return vec![];
    }
    let Some(syntax) = SYNTAX
        .find_syntax_by_token(language)
        .or_else(|| SYNTAX.find_syntax_by_extension(language))
    else {
        return vec![];
    };
    let theme = if t.bg.0[0] > 0.6 {
        "base16-ocean.light"
    } else {
        "base16-ocean.dark"
    };
    let mut high = HighlightLines::new(syntax, &THEMES.themes[theme]);
    let mut out = vec![];
    let mut start = 0;
    for line in LinesWithEndings::from(source) {
        if let Ok(ranges) = high.highlight_line(line, &SYNTAX) {
            for (style, part) in ranges {
                let c = style.foreground;
                let mut span = Span::new(start..start + part.len()).color(Color([
                    c.r as f32 / 255.,
                    c.g as f32 / 255.,
                    c.b as f32 / 255.,
                    c.a as f32 / 255.,
                ]));
                span.italic = style.font_style.contains(FontStyle::ITALIC);
                if style.font_style.contains(FontStyle::BOLD) {
                    span.weight = Some(700);
                }
                out.push(span);
                start += part.len();
            }
        } else {
            start += line.len();
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    SingleLine,
    Multiline,
    Code,
}
#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub range: Range<usize>,
    pub color: Color,
    pub message: String,
}
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EditorViewport {
    pub offset: Vec2,
    pub maximum: Vec2,
    pub area: Rect,
    pub minimap: Option<MapGeometry>,
}
#[derive(Clone)]
pub struct Editor {
    pub viewport: Signal<EditorViewport>,
    pub value: Signal<String>,
    pub cursor: Signal<CursorPosition>,
    pub mode: Mode,
    pub props: Props,
    pub placeholder: String,
    pub language: String,
    pub read_only: bool,
    pub minimap: bool,
    pub auto_pair: bool,
    pub diagnostics: Vec<Diagnostic>,
}
/// A document's undo/redo history, selection and scroll position. Clone the
/// session with the same text signal when moving an editor between views.
/// Keep one session per document. For independent cursors on a shared signal,
/// give each simultaneous editor its own session.
#[derive(Clone, Default)]
pub struct EditorSession(Rc<RefCell<Session>>);

#[derive(Default)]
struct Session {
    buf: EditBuffer,
    scroll: Vec2,
    follow: bool,
    cache: Option<(u64, String, Color, Vec<Span>)>,
    preferred_x: Option<f32>,
    last_maximum: Vec2,
}

// Pointer gestures, animation and uncommitted IME input stay with the view.
#[derive(Default)]
struct Local {
    composition: Composition,
    blink: f64,
    minimap_drag: Option<f32>,
    bar_drag: Option<(bool, f32)>,
    hide_preedit: bool,
    caret: Option<Vec2>,
    line_y: Option<f32>,
    geometry: Option<(std::rc::Weak<ShapedText>, Vec2)>,
}
fn sessions(
    state: &State,
    document: Option<&EditorSession>,
) -> (EditorSession, Rc<RefCell<Local>>) {
    let session = document
        .cloned()
        .unwrap_or_else(|| state.get_or_init("edit", EditorSession::default).peek());
    let local = state
        .get_or_init("edit/local", || Rc::new(RefCell::new(Local::default())))
        .peek();
    (session, local)
}

struct Layout {
    text: Text,
    shaped: Rc<ShapedText>,
    area: Rect,
    caret: usize,
    maximum: Vec2,
    map: Option<MapGeometry>,
    bars: ScrollOptions,
    bar_area: Rect,
}
impl Editor {
    pub fn new(value: Signal<String>, mode: Mode) -> Self {
        Self {
            value,
            cursor: Signal::default(),
            viewport: Signal::default(),
            mode,
            props: Props::new(),
            placeholder: String::new(),
            language: String::new(),
            read_only: false,
            minimap: mode == Mode::Code,
            auto_pair: mode == Mode::Code,
            diagnostics: vec![],
        }
    }
    pub fn code(value: Signal<String>, language: impl Into<String>) -> Self {
        Self {
            language: language.into(),
            ..Self::new(value, Mode::Code)
        }
    }
    pub fn placeholder(mut self, s: impl Into<String>) -> Self {
        self.placeholder = s.into();
        self
    }
    pub fn read_only(mut self, v: bool) -> Self {
        self.read_only = v;
        self
    }
    pub fn minimap(mut self, v: bool) -> Self {
        self.minimap = v;
        self
    }
    fn enabled(&self, name: &str) -> bool {
        self.props.get(name).is_none() || self.props.boolean(name)
    }
    fn single(&self) -> bool {
        self.mode == Mode::SingleLine
    }
    fn source(&self) -> bool {
        self.mode == Mode::Code
    }
    fn sync(&self, s: &mut Session, local: &mut Local) {
        self.value.with(|v| {
            if v != s.buf.text() {
                s.buf.set_text(v);
                s.follow = true;
                local.composition.clear();
            }
        });
    }
    fn layout(
        &self,
        s: &mut Session,
        local: &Local,
        t: Theme,
        rect: Rect,
        sys: &mut TextSystem,
    ) -> Layout {
        let p = &self.props;
        let size = p.positive("size", if self.source() { 14. } else { 15. });
        let mut style = TextStyle::new(size, p.color("text_color", t, t.fg));
        style.wrap = self.mode == Mode::Multiline;
        style.weight = shared::weight(p.string("weight"));
        let pad = p.positive("padding_x", 12.);
        if self.source() {
            style.family = match p.string("font_family") {
                "" | "monospace" => "Lilex",
                s => s,
            }
            .into();
            style.line_height = (size * 1.5).ceil();
        }
        let mut area = if self.single() {
            Rect::new(
                pad,
                (rect.h - style.height()) * 0.5,
                (rect.w - 2. * pad).max(1.),
                style.height(),
            )
        } else {
            rect.inset_xy(pad, 10.)
        };
        let mut map = None;
        if self.source() {
            let gutter = 34. + (s.buf.text().lines().count().max(1).ilog10() as f32 * 8.);
            area.x += gutter;
            area.w = (area.w - gutter).max(1.);
            if self.minimap && rect.w >= 280. {
                let width = MapGeometry::width(p, rect.w, area.w);
                area.w -= width;
                map = Some(Rect::new(rect.w - width, 0., width, rect.h));
            }
        }
        let (display, caret) = if local.hide_preedit {
            (s.buf.text().to_string(), s.buf.selection().caret)
        } else {
            local.composition.overlay(s.buf.text(), s.buf.selection())
        };
        let mut text = Text::styled(display, style);
        if self.source() && !local.composition.active() {
            if s.cache.as_ref().is_none_or(|(rev, lang, c, _)| {
                *rev != s.buf.revision() || lang != &self.language || *c != t.bg
            }) {
                s.cache = Some((
                    s.buf.revision(),
                    self.language.clone(),
                    t.bg,
                    highlight(s.buf.text(), &self.language, t),
                ));
            }
            text.spans.clone_from(&s.cache.as_ref().unwrap().3);
        }
        let mut shaped = sys.layout(&text, if text.style.wrap { Some(area.w) } else { None });
        let mut bars = shared::scroll(p, t);
        if self.single() && !p.has("scrollbar_x") {
            bars.mode_x = BarMode::Hidden;
        }
        if !p.has("scroll_axis") {
            bars.axis = if self.single() {
                Axis::Horizontal
            } else if self.source() {
                Axis::Both
            } else {
                Axis::Vertical
            };
        }
        if !self.enabled("scroll") {
            bars.show_bar = false;
            bars.mode_x = BarMode::Hidden;
        }
        let bar_area = Rect::size(map.map_or(rect.w, |r| r.x), rect.h);
        let gutter = bars.gutter((shaped.size - area.extent()).max(Vec2::ZERO));
        if gutter != Vec2::ZERO {
            if bars.left {
                area.x += gutter.x;
            }
            area.w = (area.w - gutter.x).max(1.);
            area.h = (area.h - gutter.y).max(1.);
            if text.style.wrap {
                shaped = sys.layout(&text, Some(area.w));
            }
        }
        let mut maximum = (shaped.size - area.extent() + vec2(2., 0.)).max(Vec2::ZERO);
        if text.style.wrap {
            maximum.x = 0.;
        }
        if self.single() {
            maximum.y = 0.;
        }
        if bars.auto_bottom && s.scroll.y >= s.last_maximum.y - 0.5 && s.last_maximum.y != maximum.y
        {
            s.scroll.y = maximum.y;
            s.follow = false;
        }
        s.last_maximum = maximum;
        if s.follow {
            let c = shaped.caret(caret);
            let overflow = (c.origin() + c.extent() - area.extent()).max(Vec2::ZERO);
            s.scroll = s.scroll.max(overflow).min(c.origin().max(Vec2::ZERO));
            s.follow = false;
        }
        s.scroll = s.scroll.clamp(Vec2::ZERO, maximum);
        let map =
            map.map(|r| MapGeometry::new(p, r, area.h, text.style.height(), s.scroll.y, maximum.y));
        Layout {
            text,
            shaped,
            area,
            maximum,
            caret,
            map,
            bars,
            bar_area,
        }
    }
    fn draw(&self, ctx: &mut PaintCtx<'_>, document: Option<&EditorSession>) {
        let (state, local) = sessions(ctx.state, document);
        let s = &mut *state.0.borrow_mut();
        let local = &mut *local.borrow_mut();
        self.sync(s, local);
        let t = ctx.theme;
        let r = ctx.bounds;
        let p = &self.props;
        let focused = ctx.interaction.focused;
        local.hide_preedit = !ctx.ime_service.config.preedit.visible;
        let underline = ctx.ime_service.config.preedit.underline;
        let Layout {
            text,
            area,
            shaped,
            caret,
            maximum,
            map,
            bars,
            bar_area,
        } = self.layout(s, local, t, r, ctx.text);
        self.viewport.set(EditorViewport {
            offset: s.scroll,
            maximum,
            area,
            minimap: map,
        });
        let origin = area.origin() - s.scroll;
        local.geometry = (!local.composition.active()).then(|| (Rc::downgrade(&shaped), origin));
        let h = text.style.height();
        let mut caret_rect = shaped.caret(caret).offset(origin);
        let target = caret_rect.origin();
        let ease = 1. - (-32. * ctx.dt).exp();
        let previous = local.caret.unwrap_or(target);
        let old_y = local.line_y.unwrap_or(target.y);
        let animate = |k: &str| p.number(k) == 1. || p.string(k) == "slide";
        let line_y =
            if focused && animate("caret_line_animation") && (old_y - target.y).abs() > 0.15 {
                ctx.animate(90.);
                old_y + (target.y - old_y) * ease
            } else {
                target.y
            };
        if focused && animate("caret_animation") && previous.distance(target) > 0.15 {
            ctx.animate(90.);
            let pos = previous.lerp(target, ease);
            caret_rect.x = pos.x;
            caret_rect.y = pos.y;
        }
        local.caret = Some(caret_rect.origin());
        local.line_y = Some(line_y);
        let corners = shared::corners(p, 9.);
        let stroke = p
            .color("border_color", t, t.border)
            .mix(t.primary, ctx.interaction.focus);
        let bw = shared::num(p, "border_width", shared::num(p, "border", 1.));
        let fg = text.style.color.unwrap_or(t.fg);
        if (p.boolean("shadow") || p.has("shadow_preset"))
            && let Some(shadow) = crate::components::part::shadow(p, t, "", Some(Shadow::sm(t)))
        {
            ctx.canvas.shadow(r, corners, shadow);
        }
        ctx.canvas
            .box_style(r, corners, p.color("background", t, t.surface), stroke, bw);
        ctx.canvas.clip_rounded(r.inset(1.), corners);
        if self.source() {
            let current = s.buf.cursor().line_index;
            if focused {
                ctx.canvas.rect(
                    Rect::new(0., line_y, r.w, caret_rect.h),
                    0.,
                    t.fg.opacity(0.042),
                );
            }
            let start = (s.scroll.y / h).floor() as usize;
            let end = ((s.scroll.y + area.h) / h).ceil() as usize;
            for line in start..end.min(shaped.lines) {
                let color = if line == current && focused {
                    t.primary
                } else {
                    t.fg_muted
                };
                let mut style = TextStyle::new(text.style.size * 0.85, color)
                    .mono()
                    .align(TextAlign::Right);
                style.line_height = h;
                ctx.canvas.text(
                    Rect::new(
                        0.,
                        origin.y + line as f32 * h,
                        origin.x + s.scroll.x - 14.,
                        h,
                    ),
                    Text::styled((line + 1).to_string(), style),
                    color,
                );
            }
            if let Some(map) = map {
                minimap::draw(ctx, p, map, &text, local.minimap_drag.is_some());
            }
        }
        let selection = s.buf.selection();
        let color = p.color("placeholder_color", t, t.fg_muted);
        ctx.canvas.scope(|c| {
            c.clip(area.inset_xy(-1., -1.));
            if !selection.is_empty() && !local.composition.active() {
                let curve = if self.enabled("selection_bezier") {
                    3.
                } else {
                    0.
                };
                for box_ in shaped.selection(selection.range()) {
                    c.rect(
                        box_.offset(origin),
                        curve,
                        t.primary.opacity(if focused { 0.32 } else { 0.16 }),
                    );
                }
            }
            if text.value.is_empty() {
                let placeholder = Text::styled(
                    self.placeholder.as_str(),
                    TextStyle {
                        color: Some(color),
                        ..text.style.clone()
                    },
                );
                c.text(area, placeholder, color);
            } else {
                let width = if text.style.wrap {
                    area.w
                } else {
                    shaped.size.x.ceil().max(area.w) + 3.
                };
                let body = Rect::new(origin.x, origin.y, width, shaped.size.y.max(area.h) + 1.);
                c.text(body, text.clone(), fg);
            }
            if self.source()
                && p.string("whitespace") != "none"
                && (p.string("whitespace") == "all" || !selection.is_empty())
            {
                let range = selection.range();
                let ink = t.fg_muted.opacity(0.6);
                for run in shaped.buffer.layout_runs() {
                    let y = origin.y + run.line_top + run.line_height * 0.5;
                    if y < area.y {
                        continue;
                    }
                    if y >= area.bottom() {
                        break;
                    }
                    let base = shaped.line_offset(run.line_i);
                    for glyph in run.glyphs {
                        if p.string("whitespace") != "all" && !range.contains(&(base + glyph.start))
                        {
                            continue;
                        }
                        let x = origin.x + glyph.x;
                        if x > area.right() || x + glyph.w < area.x {
                            continue;
                        }
                        match run.text.as_bytes().get(glyph.start) {
                            Some(b' ') => c.circle(vec2(x + glyph.w * 0.5, y), 1., ink),
                            Some(b'\t') => {
                                let tip = vec2(x + glyph.w - 1., y);
                                c.line(vec2(x + 1., y), tip, 1., ink);
                                c.polyline(
                                    &[tip - vec2(3., 3.), tip, tip - vec2(3., -3.)],
                                    1.,
                                    ink,
                                );
                            }
                            _ => (),
                        }
                    }
                }
            }
            if local.composition.active() && !local.hide_preedit {
                let start = selection.range().start;
                for box_ in shaped.selection(start..start + local.composition.text.len()) {
                    let r = box_.offset(origin);
                    c.rect(r, 0., t.primary.opacity(0.10));
                    if underline {
                        c.rect(Rect::new(r.x, r.bottom() - 1.5, r.w, 1.5), 0., t.primary);
                    }
                }
                if let Some(range) = &local.composition.cursor {
                    for b in shaped.selection(start + range.start..start + range.end) {
                        c.rect(b.offset(origin), 0., t.primary.opacity(0.25));
                    }
                }
            }
            for d in &self.diagnostics {
                for box_ in shaped.selection(d.range.clone()) {
                    let b = box_.offset(origin).intersect(area);
                    if b.is_empty() {
                        continue;
                    }
                    let points = (0..=(b.w / 2.).ceil() as usize)
                        .map(|i| vec2(b.x + i as f32 * 2., b.bottom() - 1. - (i % 2) as f32 * 1.7))
                        .collect::<Vec<_>>();
                    c.polyline(&points, 1., d.color);
                }
            }
            if focused
                && !self.read_only
                && ((ctx.time - local.blink).rem_euclid(1.1) < 0.6 || local.composition.active())
            {
                c.rect(caret_rect.inset_xy(0., 1.), 0.5, t.primary);
            }
        });
        if focused {
            ctx.ime_rect(caret_rect);
            ctx.surrounding_text(s.buf.text(), s.buf.selection());
            let phase = (ctx.time - local.blink).rem_euclid(1.1);
            if !self.read_only {
                ctx.repaint_after(if phase < 0.6 {
                    0.601 - phase
                } else {
                    1.101 - phase
                });
            }
        }
        bars.paint(
            ctx.canvas,
            ScrollFrame {
                rect: bar_area,
                offset: s.scroll,
                maximum,
                hover: ctx.interaction.hover,
                pointer: ctx.interaction.inside.then_some(ctx.interaction.pointer),
                theme: t,
            },
        );
        self.cursor.set(s.buf.cursor());
    }
    fn input(&self, ctx: &mut EventCtx<'_>, ev: &Event, document: Option<&EditorSession>) {
        let (state, local) = sessions(ctx.state, document);
        let s = &mut *state.0.borrow_mut();
        let local = &mut *local.borrow_mut();
        self.sync(s, local);
        let prev = s.buf.revision();
        let mut mods = ctx.modifiers;
        if !self.enabled("selectable")
            && matches!(
                ev,
                Event::KeyDown(
                    Key::Left
                        | Key::Right
                        | Key::Up
                        | Key::Down
                        | Key::Home
                        | Key::End
                        | Key::PageUp
                        | Key::PageDown
                )
            )
        {
            mods.shift = false;
        }
        let edit = !self.read_only;
        let clean = |v: &str| {
            let s = v.replace("\r\n", "\n").replace('\r', "\n");
            if self.single() {
                s.replace(['\n', '\t'], " ")
            } else {
                s
            }
        };
        match ev {
            Event::Access(AccessAction::SetValue(v)) if edit => {
                local.composition.clear();
                s.buf.select_all();
                s.buf.replace(&clean(v));
            }
            Event::Access(AccessAction::ReplaceSelection(v)) if edit => {
                local.composition.clear();
                s.buf.replace(&clean(v));
            }
            Event::Access(AccessAction::Select(selection)) => {
                local.composition.clear();
                s.buf.select(selection.anchor, selection.caret);
            }
            Event::Focus => {
                s.follow = true;
            }
            Event::Blur | Event::Cancel => {
                local.composition.clear();
                local.minimap_drag = None;
                local.bar_drag = None;
            }
            Event::Preedit(value, cursor) if edit && self.enabled("ime_enabled") => {
                local.composition.set(clean(value), *cursor);
            }
            Event::Commit(v) if edit && self.enabled("ime_enabled") => {
                local.composition.clear();
                s.buf.replace(&clean(v));
            }
            Event::DeleteSurrounding(offset, count) if edit && self.enabled("ime_enabled") => {
                s.buf.delete_surrounding(*offset, *count);
            }
            Event::Text(v) if edit && !local.composition.active() => {
                s.buf.insert(&clean(v), self.auto_pair);
            }
            Event::Paste(v) if edit && self.enabled("enable_paste") => {
                local.composition.clear();
                s.buf.replace(&clean(v));
            }
            Event::Down(Button::Primary) | Event::Drag { .. } | Event::DoubleClick => {
                let layout = self.layout(s, local, ctx.theme, ctx.rect, ctx.text);
                if matches!(ev, Event::Down(_)) {
                    local.bar_drag = None;
                    local.minimap_drag = None;
                    if let Some(map) = layout.map
                        && map.bounds.contains(ctx.local)
                        && self.enabled("minimap_interactive")
                    {
                        local.minimap_drag = Some(if map.viewport.contains(ctx.local) {
                            ctx.local.y - map.viewport.y
                        } else {
                            map.viewport.h * 0.5
                        });
                    } else {
                        for vertical in [true, false] {
                            let axis = usize::from(vertical);
                            if let Some((track, bar)) = layout.bars.metrics(
                                layout.bar_area,
                                layout.maximum,
                                s.scroll,
                                ctx.interaction.hover,
                                vertical,
                            ) && track.inset(-2.).contains(ctx.local)
                            {
                                local.bar_drag = Some((
                                    vertical,
                                    if bar.contains(ctx.local) {
                                        ctx.local[axis] - bar.origin()[axis]
                                    } else {
                                        bar.extent()[axis] * 0.5
                                    },
                                ));
                                break;
                            }
                        }
                    }
                }
                if let (Some(map), Some(anchor)) = (layout.map, local.minimap_drag) {
                    s.scroll.y = map.scroll_for(ctx.local.y, anchor);
                    s.follow = false;
                    ctx.stop();
                    return;
                }
                if let Some((vertical, anchor)) = local.bar_drag
                    && let Some((track, bar)) = layout.bars.metrics(
                        layout.bar_area,
                        layout.maximum,
                        s.scroll,
                        ctx.interaction.hover,
                        vertical,
                    )
                {
                    let axis = usize::from(vertical);
                    let distance = (track.extent()[axis] - bar.extent()[axis]).max(1.);
                    s.scroll[axis] = ((ctx.local[axis] - anchor - track.origin()[axis]) / distance)
                        .clamp(0., 1.)
                        * layout.maximum[axis];
                    s.follow = false;
                    ctx.stop();
                    return;
                }
                if layout.map.is_some_and(|m| m.bounds.contains(ctx.local)) {
                    return;
                }
                if !self.enabled("selectable")
                    && matches!(ev, Event::DoubleClick | Event::Drag { .. })
                {
                    return;
                }
                let at = layout
                    .shaped
                    .hit(ctx.local - layout.area.origin() + s.scroll);
                if *ev == Event::DoubleClick {
                    s.buf.select_word(at);
                } else {
                    s.buf.move_to(
                        at,
                        matches!(ev, Event::Drag { .. })
                            || mods.shift && self.enabled("selectable"),
                    );
                }
                s.preferred_x = None;
            }
            Event::Up(_) => {
                local.minimap_drag = None;
                local.bar_drag = None;
                return;
            }
            Event::Wheel(d) => {
                let layout = self.layout(s, local, ctx.theme, ctx.rect, ctx.text);
                if !self.enabled("scroll") {
                    return;
                }
                let mut delta = *d;
                if d.y != 0. && layout.map.is_some_and(|m| m.bounds.contains(ctx.local)) {
                    delta.y = d.y.signum()
                        * layout.text.style.height()
                        * self.props.positive("minimap_wheel_lines", 3.);
                } else if (mods.shift || self.single()) && d.x == 0. {
                    delta = vec2(d.y, 0.);
                }
                let next = (s.scroll + delta).clamp(Vec2::ZERO, layout.maximum);
                if next != s.scroll {
                    s.scroll = next;
                    s.follow = false;
                    ctx.stop();
                }
                return;
            }
            Event::KeyDown(key) => {
                if local.composition.active() {
                    if *key == Key::Escape {
                        local.composition.clear();
                    }
                    ctx.stop();
                    return;
                }
                let sel = s.buf.selection();
                match key {
                    Key::Char(k) if mods.command() => match k.as_str() {
                        "a" if self.enabled("enable_select_all") && self.enabled("selectable") => {
                            s.buf.select_all()
                        }
                        "c" if self.enabled("enable_copy") => {
                            if !sel.is_empty() {
                                ctx.copy(s.buf.selected());
                            }
                        }
                        "x" if edit && self.enabled("enable_cut") => {
                            if !sel.is_empty() {
                                ctx.copy(s.buf.selected());
                                s.buf.replace("");
                            }
                        }
                        "v" if edit && self.enabled("enable_paste") => ctx.request(Request::Paste),
                        "z" if edit => {
                            if mods.shift {
                                s.buf.redo();
                            } else {
                                s.buf.undo();
                            }
                        }
                        "y" if edit => {
                            s.buf.redo();
                        }
                        _ => return,
                    },
                    Key::Left | Key::Right => {
                        let right = *key == Key::Right;
                        let to = if !mods.shift && !sel.is_empty() {
                            if right {
                                sel.range().end
                            } else {
                                sel.range().start
                            }
                        } else if mods.meta {
                            if right {
                                s.buf.line().end
                            } else {
                                s.buf.line().start
                            }
                        } else {
                            s.buf.adjacent(right, mods.ctrl || mods.alt)
                        };
                        s.buf.move_to(to, mods.shift);
                        s.preferred_x = None;
                    }
                    Key::Up | Key::Down | Key::PageUp | Key::PageDown if !self.single() => {
                        let l = self.layout(s, local, ctx.theme, ctx.rect, ctx.text);
                        let rect = l.shaped.caret(sel.caret);
                        let x = *s.preferred_x.get_or_insert(rect.x);
                        let distance = if matches!(key, Key::PageUp | Key::PageDown) {
                            l.area.h.max(rect.h)
                        } else {
                            rect.h
                        };
                        let dy = if matches!(key, Key::Up | Key::PageUp) {
                            -distance
                        } else {
                            distance
                        };
                        let to = l.shaped.hit(vec2(x, rect.center().y + dy));
                        s.buf.move_to(to, mods.shift);
                    }
                    Key::Home | Key::End => {
                        let r = if mods.command() {
                            0..s.buf.text().len()
                        } else {
                            s.buf.line()
                        };
                        s.buf
                            .move_to(if *key == Key::Home { r.start } else { r.end }, mods.shift);
                    }
                    Key::Backspace | Key::Delete if edit => {
                        s.buf
                            .delete(*key == Key::Delete, mods.ctrl || mods.alt, self.auto_pair)
                    }
                    Key::Enter if self.single() || mods.command() => ctx.submit(s.buf.text()),
                    Key::Enter if edit => s.buf.newline(self.source()),
                    Key::Tab if edit && self.source() => s.buf.indent(mods.shift, 4),
                    Key::Escape => ctx.blur(),
                    _ => return,
                }
            }
            _ => return,
        }
        s.follow = true;
        local.blink = ctx.time;
        if s.buf.revision() != prev {
            s.preferred_x = None;
            self.value.set(s.buf.text().to_owned());
            ctx.change(s.buf.text().to_owned());
        }
        self.cursor.set(s.buf.cursor());
        ctx.stop();
    }
    pub fn element(self) -> Element {
        self.build_field(None)
    }
    /// Retain the edit history and cursor when the element is unmounted.
    /// Focus, pointer capture and in-progress IME composition stay local.
    pub fn element_with_session(self, session: EditorSession) -> Element {
        self.build_field(Some(session))
    }
    fn build_field(self, document: Option<EditorSession>) -> Element {
        let h = if self.single() {
            42.
        } else if self.source() {
            260.
        } else {
            120.
        };
        let mut e = div()
            .tag(match self.mode {
                Mode::SingleLine => "input",
                Mode::Multiline => "multilineinput",
                Mode::Code => "code_editor",
            })
            .editable()
            .when(self.props.boolean("focused"), Element::autofocus)
            .ime_enabled(!self.read_only && self.enabled("ime_enabled"))
            .focus_ring(false)
            .cursor(Cursor::Text)
            .disabled(self.props.boolean("disabled"))
            .h(self.props.positive("height", h))
            .corners(shared::corners(&self.props, 9.));
        for (k, apply) in [("width", 0), ("min_width", 1), ("min_height", 2)] {
            let v = self.props.number(k);
            if v > 0. {
                e = match apply {
                    0 => e.w(v),
                    1 => e.min_w(v),
                    _ => e.min_h(v),
                };
            }
        }
        let this = Rc::new(self);
        let read = this.clone();
        let display = document.clone();
        let semantic = this.clone();
        let attached = document.clone();
        e.accessible(move |a| {
            let (state, local) = sessions(a.state, attached.as_ref());
            let session = state.0.borrow();
            if !semantic.placeholder.is_empty() {
                a.node.set_placeholder(semantic.placeholder.as_str());
                if a.node.label().is_none() {
                    a.node.set_label(semantic.placeholder.as_str())
                }
            }
            semantic.value.with(|value| {
                a.text_input(value, session.buf.selection(), semantic.read_only);
                if session.buf.text() == value {
                    a.geometry = local
                        .borrow()
                        .geometry
                        .as_ref()
                        .and_then(|(shape, offset)| Some((shape.upgrade()?, *offset)));
                }
            });
        })
        .paint(move |ctx| read.draw(ctx, display.as_ref()))
        .on_event(move |ctx, ev| this.input(ctx, ev, document.as_ref()))
    }
    pub fn from_props(ui: &Ui, p: &Props, mode: Mode) -> Self {
        let name = match mode {
            Mode::SingleLine => "input",
            Mode::Multiline => "multilineinput",
            Mode::Code => "code_editor",
        };
        let key = ui.state_key(name, p);
        let mut editor = Self::new(
            p.signal(ui, &key, "value", p.string("value").to_owned()),
            mode,
        );
        editor.viewport = ui.signal(format!("{key}/viewport"), EditorViewport::default());
        editor.cursor = ui.signal(format!("{key}/cursor"), CursorPosition::default());
        editor.language = p.string("syntax").to_owned();
        editor.placeholder = p.string("placeholder").to_owned();
        editor.read_only = p.boolean("read_only");
        editor.minimap = p.boolean("minimap");
        editor.auto_pair = p.boolean("auto_pair");
        editor.props = p.clone();
        editor
    }
}
