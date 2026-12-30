//! Owned descriptions of visual elements, layout, input and reactive bindings.
use crate::{
    Brush, Canvas, Change, Color, Cursor, Effect, Event, EventCtx, Interaction, Rect, Shadow,
    Signal, Text, TextAlign, TextStyle, TextSystem, Theme, event::Handler,
};
use glam::{Mat4, Vec2};
use std::{rc::Rc, sync::Arc};
pub use t::{AlignItems as Align, JustifyContent as Justify, Style};
use t::{auto, length, percent};
pub use taffy;
use taffy::{prelude as t, style::Overflow};
#[derive(Debug, Clone, Copy)]
pub struct Length(t::Dimension);
impl From<f32> for Length {
    fn from(v: f32) -> Self {
        Self(length(v))
    }
}
impl From<t::Dimension> for Length {
    fn from(v: t::Dimension) -> Self {
        Self(v)
    }
}
impl From<Length> for t::Dimension {
    fn from(v: Length) -> Self {
        v.0
    }
}
impl From<Length> for t::LengthPercentageAuto {
    fn from(v: Length) -> Self {
        use taffy::style::ExpandedDimension;
        match v.0.expand() {
            ExpandedDimension::Length(x) => length(x),
            ExpandedDimension::Percent(x) => percent(x),
            _ => auto(),
        }
    }
}
pub fn pct(value: f32) -> Length {
    Length(percent(value / 100.))
}
pub const AUTO: Length = Length(t::Dimension::auto());

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    #[default]
    Vertical,
    Both,
}
#[derive(Clone, Debug)]
pub struct ScrollOptions {
    pub axis: Axis,
    pub smooth: bool,
    pub auto_bottom: bool,
    pub show_bar: bool,
    pub always: bool,
    pub inset: f32,
    pub width: f32,
    pub hover_width: f32,
    pub min_thumb: f32,
    pub left: bool,
    pub thumb: Option<Color>,
    pub track: Option<Color>,
    pub radius: Option<f32>,
    pub mode_x: crate::BarMode,
    pub hover_only: bool,
    pub reveal_hover: bool,
    pub reserve_space: bool,
    pub liquid_glass: bool,
    pub appearance: Option<Rc<crate::ScrollStyle>>,
}
impl Default for ScrollOptions {
    fn default() -> Self {
        Self {
            axis: Axis::Vertical,
            smooth: true,
            auto_bottom: false,
            show_bar: true,
            always: false,
            inset: 2.,
            width: 4.,
            hover_width: 8.,
            min_thumb: 20.,
            left: false,
            thumb: None,
            track: None,
            radius: None,
            mode_x: Default::default(),
            hover_only: false,
            reveal_hover: false,
            reserve_space: false,
            liquid_glass: false,
            appearance: None,
        }
    }
}
#[derive(Clone, Default)]
pub struct Visual {
    pub stroke_brush: Option<Brush>,
    pub beam: Option<crate::BorderBeam>,
    pub disabled_opacity: Option<f32>,
    pub fill: Brush,
    pub border: Color,
    pub width: f32,
    pub radii: [f32; 4],
    pub shadows: Vec<Shadow>,
    pub transform: Mat4,
    pub opacity: Option<f32>,
    pub clip: bool,
    pub clip_path: Option<crate::ClipPath>,
    pub filters: Vec<Effect>,
    pub backdrop: Vec<Effect>,
    pub hover_border: Option<Color>,
    pub hover_text: Option<Color>,
    pub hover: Option<Color>,
    pub pressed: Option<Color>,
    pub text_brush: Option<Brush>,
}
#[derive(Clone, Debug, Default)]
pub struct DragOptions {
    pub key: Option<String>,
    pub group: String,
    pub accepts: Option<String>,
}
pub struct PaintCtx<'a> {
    pub direction: crate::Direction,
    pub state: &'a crate::State,
    pub canvas: &'a mut Canvas,
    pub text: &'a mut TextSystem,
    pub bounds: Rect,
    pub content: Rect,
    pub window: Vec2,
    pub theme: Theme,
    pub interaction: Interaction,
    pub key: &'a str,
    pub time: f64,
    pub age: f32,
    pub dt: f32,
    pub scale: f32,
    pub(crate) next: &'a mut Option<f64>,
    pub(crate) ime: &'a mut Option<Rect>,
    pub ime_service: &'a mut crate::ime::ImeService,
}
impl PaintCtx<'_> {
    pub fn surrounding_text(&mut self, value: &str, selection: crate::Selection) {
        if self.interaction.focused && self.ime_service.focused() == Some(self.key) {
            self.ime_service.surrounding = Some(crate::ime::Surrounding::new(
                value,
                selection,
                self.ime_service.config.max_surrounding_chars,
            ));
        }
    }
    pub fn ime_rect(&mut self, local: Rect) {
        if self.interaction.focused {
            *self.ime = Some(local.bounds(self.canvas.state.transform));
        }
    }
    pub fn repaint_after(&mut self, seconds: f64) {
        let at = self.time + seconds.max(0.);
        *self.next = Some(self.next.map_or(at, |n| n.min(at)));
    }
    pub fn animate(&mut self, hz: f32) {
        if hz > 0. {
            self.repaint_after(1. / hz as f64);
        }
    }
    pub fn id(&self) -> u64 {
        id(self.key)
    }
}
pub(crate) fn id(key: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    h.finish()
}
/// Mutable timeline for a single element. Frame callbacks receive a fresh copy
/// of the bound element, so transforms, filters and opacity never accumulate.
pub struct MotionCtx<'a> {
    pub state: &'a crate::State,
    pub bounds: Rect,
    pub theme: Theme,
    pub window: Vec2,
    pub intrinsic: Vec2,
    pub parent_size: Vec2,
    /// Offset and viewport of the closest scroller on each axis.
    pub scroll_offset: Vec2,
    pub scroll_viewport: Vec2,
    pub scroll_progress: Vec2,
    pub view_progress: Vec2,
    pub interaction: Interaction,
    pub key: &'a str,
    pub time: f64,
    pub age: f32,
    pub dt: f32,
    pub index: usize,
    pub(crate) next: &'a mut Option<f64>,
}
impl MotionCtx<'_> {
    pub fn repaint_after(&mut self, seconds: f64) {
        let at = self.time + seconds.max(0.);
        *self.next = Some(self.next.map_or(at, |v| v.min(at)));
    }
    pub fn animate(&mut self, hz: f32) {
        if hz > 0. {
            self.repaint_after(1. / hz as f64);
        }
    }
}
pub type Motion = Rc<dyn Fn(&mut Element, &mut MotionCtx<'_>)>;
pub type Painter = Rc<dyn Fn(&mut PaintCtx<'_>)>;
pub type Binding = Rc<dyn Fn(&mut Element)>;
pub type Measure = Rc<dyn Fn(Option<f32>, Option<f32>, &mut TextSystem) -> Vec2>;

#[derive(Clone, Default)]
pub struct Element {
    pub key: Option<String>,
    pub tag: String,
    pub style: Style,
    pub direction_override: Option<crate::Direction>,
    pub theme_override: Option<Rc<Theme>>,
    pub visual: Visual,
    pub children: Vec<Element>,
    pub text: Option<Text>,
    pub painter: Option<Painter>,
    pub foreground: Option<Painter>,
    pub motions: Vec<Motion>,
    pub handlers: Vec<Handler>,
    pub bindings: Vec<Binding>,
    pub measure: Option<Measure>,
    pub cursor: Cursor,
    pub focusable: bool,
    pub editable: bool,
    pub ime_disabled: bool,
    pub autofocus: bool,
    pub disabled: bool,
    pub ignore_pointer: bool,
    pub z: i32,
    pub order: i32,
    pub scroll: Option<ScrollOptions>,
    pub reveal_in_parent: bool,
    pub drag: DragOptions,
    pub virtual_scroll: Option<crate::components::scroll::VirtualScroll>,
    pub layout_observer: Option<Rc<dyn Fn(Rect)>>,
    pub splitter: Option<crate::components::resize::Splitter>,
    pub tooltip_props: Option<Rc<crate::Props>>,
    pub tooltip: Option<(String, f32)>,
    pub overlay: bool,
    pub modal: bool,
    pub label: Option<String>,
    pub semantics: Option<crate::accessibility::Semantics>,
    pub clickable: bool,
    pub hide_focus_ring: bool,
}
pub fn div() -> Element {
    Element::new()
}
pub fn col() -> Element {
    div().tag("col")
}
pub fn row() -> Element {
    div().tag("row").flex_row()
}
pub fn text(value: impl Into<Text>) -> Element {
    Element {
        text: Some(value.into()),
        ..div().tag("text")
    }
}
pub fn spacer() -> Element {
    div().flex_1()
}
impl From<String> for Element {
    fn from(s: String) -> Self {
        text(s)
    }
}
impl From<&str> for Element {
    fn from(s: &str) -> Self {
        text(s)
    }
}

macro_rules! dimension {
    ($name:ident,$field:ident,$dir:ident) => {
        pub fn $name(mut self, value: impl Into<Length>) -> Self {
            self.style.$field.$dir = value.into().into();
            self
        }
    };
}
macro_rules! edge {
    ($name:ident,$field:ident,$($dir:ident),+) => {
        pub fn $name(mut self,v:f32)->Self{$(self.style.$field.$dir=length(v);)+self}
    };
}
macro_rules! shorthand {
    ($($name:ident=$call:ident($value:expr)),* $(,)?)=>{$(
        pub fn $name(self)->Self{self.$call($value)}
    )*};
}
impl Element {
    pub fn new() -> Self {
        Self::default().tag("div").flex_col()
    }
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tag = tag.into();
        self
    }
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
    pub fn label(mut self, s: impl Into<String>) -> Self {
        self.label = Some(s.into());
        self
    }
    pub fn child(mut self, e: impl Into<Element>) -> Self {
        self.children.push(e.into());
        self
    }
    pub fn children(mut self, items: impl IntoIterator<Item = Element>) -> Self {
        self.children.extend(items);
        self
    }
    pub fn child_if(self, condition: bool, child: impl FnOnce() -> Element) -> Self {
        if condition { self.child(child()) } else { self }
    }
    pub fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
    pub fn style(mut self, set: impl FnOnce(&mut Style)) -> Self {
        set(&mut self.style);
        self
    }
    pub fn flex(self) -> Self {
        self.flex_row()
    }
    pub fn flex_row(self) -> Self {
        self.style(|s| {
            s.display = t::Display::Flex;
            s.flex_direction = t::FlexDirection::Row;
        })
    }
    pub fn flex_col(self) -> Self {
        self.style(|s| {
            s.display = t::Display::Flex;
            s.flex_direction = t::FlexDirection::Column;
        })
    }
    pub fn grow(self, v: f32) -> Self {
        self.style(|s| s.flex_grow = v.max(0.))
    }
    pub fn shrink(self, v: f32) -> Self {
        self.style(|s| s.flex_shrink = v.max(0.))
    }
    pub fn basis(self, v: impl Into<Length>) -> Self {
        self.style(|s| s.flex_basis = v.into().0)
    }
    pub fn flex_1(self) -> Self {
        self.grow(1.).basis(0.).min_w(0.).min_h(0.)
    }
    pub fn wrap(self) -> Self {
        self.style(|s| s.flex_wrap = t::FlexWrap::Wrap)
    }
    pub fn nowrap(self) -> Self {
        self.style(|s| s.flex_wrap = t::FlexWrap::NoWrap)
    }
    pub fn items(self, v: Align) -> Self {
        self.style(|s| s.align_items = Some(v))
    }
    pub fn align_self(self, v: Align) -> Self {
        self.style(|s| s.align_self = Some(v))
    }
    pub fn justify(self, v: Justify) -> Self {
        self.style(|s| s.justify_content = Some(v))
    }
    shorthand!(
        items_start = items(Align::START),
        items_center = items(Align::CENTER),
        items_end = items(Align::END),
        items_stretch = items(Align::STRETCH),
        items_baseline = items(Align::BASELINE),
        justify_start = justify(Justify::START),
        justify_end = justify(Justify::END),
        justify_center = justify(Justify::CENTER),
        justify_between = justify(Justify::SPACE_BETWEEN)
    );
    pub fn center(self) -> Self {
        self.items_center().justify_center()
    }
    pub fn block(self) -> Self {
        self.style(|s| s.display = t::Display::Block)
    }
    pub fn hidden(self) -> Self {
        self.style(|s| s.display = t::Display::None)
    }
    pub fn grid(self) -> Self {
        self.style(|s| s.display = t::Display::Grid)
    }
    pub fn grid_cols(self, n: u16) -> Self {
        self.grid()
            .style(|s| s.grid_template_columns = t::evenly_sized_tracks(n.max(1)))
    }
    pub fn grid_rows(self, n: u16) -> Self {
        self.grid()
            .style(|s| s.grid_template_rows = t::evenly_sized_tracks(n.max(1)))
    }
    pub fn grid_auto_fill(self, min: f32) -> Self {
        self.grid().style(|s| {
            s.grid_template_columns = vec![t::repeat(
                t::RepetitionCount::AutoFill,
                vec![t::minmax(length(min.max(1.)), t::fr(1.))],
            )]
        })
    }
    pub fn grid_col(self, col: i16) -> Self {
        self.style(|s| s.grid_column.start = t::line(col))
    }
    pub fn grid_row(self, row: i16) -> Self {
        self.style(|s| s.grid_row.start = t::line(row))
    }
    pub fn grid_span(self, cols: u16, rows: u16) -> Self {
        self.style(|s| {
            s.grid_column.end = t::span(cols.max(1));
            s.grid_row.end = t::span(rows.max(1));
        })
    }
    pub fn order(mut self, v: i32) -> Self {
        self.order = v;
        self
    }
    pub fn gap(self, v: f32) -> Self {
        self.gap_xy(v, v)
    }
    pub fn gap_xy(self, x: f32, y: f32) -> Self {
        self.style(|s| {
            s.gap = t::Size {
                width: length(x),
                height: length(y),
            }
        })
    }
    dimension!(w, size, width);
    dimension!(h, size, height);
    dimension!(min_w, min_size, width);
    dimension!(min_h, min_size, height);
    dimension!(max_w, max_size, width);
    dimension!(max_h, max_size, height);
    pub fn size(self, w: impl Into<Length>, h: impl Into<Length>) -> Self {
        self.w(w).h(h)
    }
    pub fn size_full(self) -> Self {
        self.size(pct(100.), pct(100.))
    }
    pub fn full_width(self) -> Self {
        self.w(pct(100.))
    }
    pub fn full_height(self) -> Self {
        self.h(pct(100.))
    }
    pub fn aspect_ratio(self, v: f32) -> Self {
        self.style(|s| s.aspect_ratio = Some(v))
    }
    pub fn fit_content(self) -> Self {
        self.fit_width().fit_height()
    }
    pub fn fit_width(self) -> Self {
        self.w(t::Dimension::fit_content())
    }
    pub fn fit_height(self) -> Self {
        self.h(t::Dimension::fit_content())
    }
    edge!(p, padding, top, right, bottom, left);
    edge!(px, padding, left, right);
    edge!(py, padding, top, bottom);
    edge!(pt, padding, top);
    edge!(pr, padding, right);
    edge!(pb, padding, bottom);
    edge!(pl, padding, left);
    edge!(m, margin, top, right, bottom, left);
    edge!(mx, margin, left, right);
    edge!(my, margin, top, bottom);
    edge!(mt, margin, top);
    edge!(mr, margin, right);
    edge!(mb, margin, bottom);
    edge!(ml, margin, left);
    pub fn margin_auto_x(self) -> Self {
        self.style(|s| {
            s.margin.left = auto();
            s.margin.right = auto();
        })
    }
    pub fn margin_auto_y(self) -> Self {
        self.style(|s| {
            s.margin.top = auto();
            s.margin.bottom = auto();
        })
    }
    pub fn absolute(self) -> Self {
        self.style(|s| s.position = t::Position::Absolute)
    }
    pub fn relative(self) -> Self {
        self.style(|s| s.position = t::Position::Relative)
    }
    dimension!(top, inset, top);
    dimension!(bottom, inset, bottom);
    dimension!(left, inset, left);
    dimension!(right, inset, right);
    edge!(inset, inset, top, right, bottom, left);
    pub fn at(self, x: f32, y: f32) -> Self {
        self.absolute().left(x).top(y)
    }
    pub fn z_index(mut self, z: i32) -> Self {
        self.z = z;
        self
    }
    shorthand!(
        p_1 = p(4.),
        p_2 = p(8.),
        p_3 = p(12.),
        p_4 = p(16.),
        p_5 = p(20.),
        p_6 = p(24.),
        p_8 = p(32.),
        gap_1 = gap(4.),
        gap_2 = gap(8.),
        gap_3 = gap(12.),
        gap_4 = gap(16.),
        gap_5 = gap(20.),
        gap_6 = gap(24.)
    );
    /// Use a local theme for this subtree's text, focus, custom drawing,
    /// motion and input. Explicit colors set when building elements are kept.
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme_override = Some(Rc::new(theme));
        self
    }
    pub(crate) fn resolved_theme(&self, fallback: Theme) -> Theme {
        self.theme_override.as_deref().copied().unwrap_or(fallback)
    }
    pub fn bg(mut self, paint: impl Into<Brush>) -> Self {
        self.visual.fill = paint.into();
        self
    }
    /// Animate the border to this color while hovered.
    pub fn hover_border_color(mut self, c: Color) -> Self {
        self.visual.hover_border = Some(c);
        self
    }
    /// Animate this element's text and direct child labels while hovered.
    pub fn hover_text_color(mut self, c: Color) -> Self {
        self.visual.hover_text = Some(c);
        self
    }
    pub fn hover_bg(mut self, c: Color) -> Self {
        self.visual.hover = Some(c);
        self
    }
    pub fn pressed_bg(mut self, c: Color) -> Self {
        self.visual.pressed = Some(c);
        self
    }
    pub fn border(mut self, width: f32, color: Color) -> Self {
        self.visual.width = width;
        self.visual.border = color;
        self.visual.stroke_brush = None;
        self
    }
    pub fn border_brush(mut self, width: f32, brush: impl Into<Brush>) -> Self {
        self.visual.width = width;
        self.visual.stroke_brush = Some(brush.into());
        self
    }
    pub fn border_beam(mut self, beam: crate::BorderBeam) -> Self {
        self.visual.beam = Some(beam);
        self
    }
    pub fn disabled_opacity(mut self, value: f32) -> Self {
        self.visual.disabled_opacity = Some(value.clamp(0., 1.));
        self
    }
    pub fn rounded(self, r: f32) -> Self {
        self.corners([r; 4])
    }
    pub fn corners(mut self, c: [f32; 4]) -> Self {
        self.visual.radii = c;
        self
    }
    pub fn opacity(mut self, v: f32) -> Self {
        self.visual.opacity = Some(v);
        self
    }
    pub fn shadow(mut self, v: Shadow) -> Self {
        self.visual.shadows.push(v);
        self
    }
    pub fn transform(mut self, v: Mat4) -> Self {
        self.visual.transform *= v;
        self
    }
    pub fn translate(self, x: f32, y: f32) -> Self {
        self.transform(Mat4::from_translation(glam::vec3(x, y, 0.)))
    }
    pub fn rotate(self, radians: f32) -> Self {
        self.transform(Mat4::from_rotation_z(radians))
    }
    pub fn scale(self, v: f32) -> Self {
        self.transform(Mat4::from_scale(glam::vec3(v, v, 1.)))
    }
    pub fn clip_path(mut self, path: crate::ClipPath) -> Self {
        self.visual.clip_path = Some(path);
        self
    }
    pub fn clip(mut self) -> Self {
        self.visual.clip = true;
        self
    }
    pub fn effect(mut self, e: Effect) -> Self {
        self.visual.filters.push(e);
        self
    }
    pub fn backdrop(mut self, e: Effect) -> Self {
        self.visual.backdrop.push(e);
        self
    }
    pub fn scroll(mut self, v: ScrollOptions) -> Self {
        self.visual.clip = true;
        if v.axis != Axis::Vertical {
            self.style.overflow.x = Overflow::Scroll;
        }
        if v.axis != Axis::Horizontal {
            self.style.overflow.y = Overflow::Scroll;
        }
        self.scroll = Some(v);
        self
    }
    /// Reveal this child when selected or when its geometry changes.
    /// The direct parent must scroll. Manual scrolling stays in effect
    /// between changes, so users can still browse adjacent items.
    pub fn reveal_in_parent(mut self, selected: bool) -> Self {
        self.reveal_in_parent = selected;
        self
    }
    pub fn scroll_y(self) -> Self {
        self.scroll(ScrollOptions::default())
    }
    pub fn scroll_x(self) -> Self {
        self.scroll(ScrollOptions {
            axis: Axis::Horizontal,
            ..Default::default()
        })
    }
    pub fn layer(mut self, modal: bool) -> Self {
        self.overlay = true;
        self.modal = modal;
        self.absolute()
    }
    pub fn text_style(mut self, set: impl FnOnce(&mut TextStyle)) -> Self {
        set(&mut self.text.get_or_insert_with(Text::default).style);
        self
    }
    pub fn text_color(self, c: Color) -> Self {
        self.text_style(|s| s.color = Some(c))
    }
    pub fn text_brush(mut self, b: impl Into<Brush>) -> Self {
        self.visual.text_brush = Some(b.into());
        self
    }
    pub fn text_size(self, v: f32) -> Self {
        self.text_style(|s| s.size = v)
    }
    pub fn weight(self, v: u16) -> Self {
        self.text_style(|s| s.weight = v)
    }
    pub fn bold(self) -> Self {
        self.weight(700)
    }
    pub fn mono(self) -> Self {
        self.font("Lilex")
    }
    pub fn font(self, v: impl Into<Arc<str>>) -> Self {
        self.text_style(|s| s.family = v.into())
    }
    pub fn line_height(self, v: f32) -> Self {
        self.text_style(|s| s.line_height = v)
    }
    pub fn letter_spacing(self, v: f32) -> Self {
        self.text_style(|s| s.letter_spacing = v)
    }
    pub fn text_align(self, a: TextAlign) -> Self {
        self.text_style(|s| s.align = a)
    }
    pub fn text_wrap(self, b: bool) -> Self {
        self.text_style(|s| s.wrap = b)
    }
    pub fn line_clamp(self, n: usize) -> Self {
        self.text_style(|s| s.line_clamp = Some(n.max(1)))
    }
    pub fn ellipsis(self) -> Self {
        self.text_wrap(false).line_clamp(1)
    }
    pub fn measure(
        mut self,
        f: impl Fn(Option<f32>, Option<f32>, &mut TextSystem) -> Vec2 + 'static,
    ) -> Self {
        self.measure = Some(Rc::new(f));
        self
    }
    /// Change layout or appearance as a function of local time and input.
    pub fn motion(mut self, f: impl Fn(&mut Element, &mut MotionCtx<'_>) + 'static) -> Self {
        self.motions.push(Rc::new(f));
        self
    }
    /// Observe the resolved box in parent coordinates whenever layout runs.
    /// Setting a signal from this callback will schedule a subsequent frame.
    pub fn on_layout(mut self, f: impl Fn(Rect) + 'static) -> Self {
        self.layout_observer = Some(match self.layout_observer.take() {
            Some(old) => Rc::new(move |r| {
                old(r);
                f(r)
            }),
            None => Rc::new(f),
        });
        self
    }
    pub fn paint(mut self, f: impl Fn(&mut PaintCtx<'_>) + 'static) -> Self {
        self.painter = Some(Rc::new(f));
        self
    }
    pub fn paint_above(mut self, f: impl Fn(&mut PaintCtx<'_>) + 'static) -> Self {
        self.foreground = Some(Rc::new(f));
        self
    }
    pub fn on_event(mut self, f: impl Fn(&mut EventCtx<'_>, &Event) + 'static) -> Self {
        self.handlers.push(Rc::new(f));
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut EventCtx<'_>) + 'static) -> Self {
        self.clickable = true;
        self.cursor(Cursor::Pointer)
            .focusable()
            .on_event(move |ctx, e| {
                if *e == Event::Click {
                    f(ctx);
                    ctx.stop();
                }
            })
    }
    pub fn on_change(self, f: impl Fn(&mut EventCtx<'_>, &Change) + 'static) -> Self {
        self.on_event(move |ctx, e| {
            if let Event::Change(v) = e {
                f(ctx, v);
                ctx.stop();
            }
        })
    }
    pub fn on_submit(self, f: impl Fn(&mut EventCtx<'_>, &str) + 'static) -> Self {
        self.on_event(move |ctx, e| {
            if let Event::Submit(v) = e {
                f(ctx, v);
                ctx.stop();
            }
        })
    }
    pub fn cursor(mut self, c: Cursor) -> Self {
        self.cursor = c;
        self
    }
    pub fn focusable(mut self) -> Self {
        self.focusable = true;
        self
    }
    pub fn ime_enabled(mut self, on: bool) -> Self {
        self.ime_disabled = !on;
        self
    }
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self.focusable()
    }
    pub fn editable(mut self) -> Self {
        self.editable = true;
        self.focusable()
    }
    pub fn disabled(mut self, b: bool) -> Self {
        self.disabled = b;
        self
    }
    pub fn focus_ring(mut self, b: bool) -> Self {
        self.hide_focus_ring = !b;
        self
    }
    pub fn pointer_events(mut self, b: bool) -> Self {
        self.ignore_pointer = !b;
        self
    }
    /// Attach a delayed floating tooltip styled by the tooltip manifest.
    pub fn styled_tooltip(mut self, props: crate::Props) -> anyhow::Result<Self> {
        let props = crate::Registry::builtins().resolve("tooltip", props)?;
        self.tooltip = Some((
            props.string("value").to_owned(),
            props.number("delay").max(0.),
        ));
        self.tooltip_props = Some(Rc::new(props));
        Ok(self)
    }
    pub fn tooltip(mut self, s: impl Into<String>, delay: f32) -> Self {
        self.tooltip = Some((s.into(), delay));
        self
    }
    pub fn draggable(mut self, key: impl Into<String>, group: impl Into<String>) -> Self {
        self.drag.key = Some(key.into());
        self.drag.group = group.into();
        self.cursor(Cursor::Grab)
    }
    pub fn drop_target(mut self, group: impl Into<String>) -> Self {
        self.drag.accepts = Some(group.into());
        self
    }
    /// Bind style or text. Use the view function for changes to children or identity.
    pub fn bind(mut self, b: impl Fn(&mut Element) + 'static) -> Self {
        self.bindings.push(Rc::new(b));
        self
    }
    pub fn bind_text<T: ToString + 'static>(self, s: Signal<T>) -> Self {
        self.bind(move |e| e.text.get_or_insert_default().value = s.with(|v| v.to_string()).into())
    }
    pub fn bind_bg(self, s: Signal<Color>) -> Self {
        self.bind(move |e| e.visual.fill = s.get().into())
    }
    pub fn bind_opacity(self, s: Signal<f32>) -> Self {
        self.bind(move |e| e.visual.opacity = Some(s.get()))
    }
    pub fn bind_width(self, s: Signal<f32>) -> Self {
        self.bind(move |e| e.style.size.width = length(s.get()))
    }
    pub fn bind_height(self, s: Signal<f32>) -> Self {
        self.bind(move |e| e.style.size.height = length(s.get()))
    }
    pub fn bind_text_color(self, s: Signal<Color>) -> Self {
        self.bind(move |e| e.text.get_or_insert_default().style.color = Some(s.get()))
    }
}
