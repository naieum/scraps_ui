//! Retained 2D display lists. Coordinates are in logical pixels.
use crate::{Brush, Color, Effect, Image, Rect, Shadow, Text, TextStyle, gpu::GpuSurface};
use glam::{Mat4, Vec2};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    Contain,
    Cover,
    Stretch,
    None,
}
impl Fit {
    pub fn parse(s: &str) -> Self {
        match s {
            "cover" => Self::Cover,
            "stretch" | "fill" => Self::Stretch,
            "none" | "original" => Self::None,
            _ => Self::Contain,
        }
    }
    pub fn placement(self, dst: Rect, size: Vec2) -> (Rect, Rect) {
        let k = dst.extent() / size.max(Vec2::splat(1.));
        let extent = match self {
            Fit::Stretch => dst.extent(),
            Fit::Contain => size * k.min_element(),
            Fit::Cover => size * k.max_element(),
            Fit::None => size,
        };
        let crop = extent.min(dst.extent());
        let top = dst.center() - crop * 0.5;
        let uv = crop / extent.max(Vec2::splat(0.0001));
        (
            Rect::new(top.x, top.y, crop.x, crop.y),
            Rect::new((1. - uv.x) * 0.5, (1. - uv.y) * 0.5, uv.x, uv.y),
        )
    }
}
#[derive(Clone, Debug)]
pub enum Shape {
    Rect([f32; 4]),
    Ellipse,
    Line(Vec2, Vec2, f32),
    Polygon(Rc<[Vec2]>),
    Arc { start: f32, sweep: f32, width: f32 },
    Shadow([f32; 4], f32),
    Beam([f32; 4], crate::BorderBeam, f32),
}

#[derive(Clone)]
pub(crate) enum Primitive {
    Shape(Shape, Brush, Brush, f32),
    Image(Image, Fit, [f32; 4], Option<Color>),
    Text(Text, Brush),
    Surface(u64, Rc<dyn GpuSurface>, [f32; 4]),
    Layer(Vec<Effect>, Option<Rc<Canvas>>, [f32; 4]),
}
#[derive(Clone, Debug)]
pub(crate) struct Mask {
    pub rect: Rect,
    pub radii: [f32; 4],
    pub path: Option<crate::ClipPath>,
    pub transform: Mat4,
    pub parent: Option<Rc<Mask>>,
}
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub transform: Mat4,
    pub clip: Rect,
    pub mask: Option<Rc<Mask>>,
    pub alpha: f32,
}
impl Default for State {
    fn default() -> Self {
        Self {
            transform: Mat4::IDENTITY,
            clip: Rect::new(-1e7, -1e7, 2e7, 2e7),
            mask: None,
            alpha: 1.,
        }
    }
}
#[derive(Clone)]
pub(crate) struct Draw {
    pub state: State,
    pub rect: Rect,
    pub op: Primitive,
}

#[derive(Clone, Default)]
pub struct Canvas {
    pub(crate) commands: Vec<Draw>,
    pub(crate) state: State,
    stack: Vec<State>,
    revision: u64,
}
pub type Canvas2D = Canvas;
impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn clear(&mut self) {
        self.commands.clear();
        self.stack.clear();
        self.state = State::default();
        self.revision += 1;
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn len(&self) -> usize {
        self.commands.len()
    }
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
    pub fn save(&mut self) {
        self.stack.push(self.state.clone());
    }
    pub fn restore(&mut self) {
        if let Some(s) = self.stack.pop() {
            self.state = s;
        }
    }
    pub fn scope(&mut self, f: impl FnOnce(&mut Canvas)) {
        self.save();
        f(self);
        self.restore();
    }
    pub fn transform(&mut self, m: Mat4) {
        self.state.transform *= m;
    }
    pub fn translate(&mut self, x: f32, y: f32) {
        self.transform(Mat4::from_translation(glam::vec3(x, y, 0.)));
    }
    pub fn scale(&mut self, x: f32, y: f32) {
        self.transform(Mat4::from_scale(glam::vec3(x, y, 1.)));
    }
    pub fn rotate(&mut self, radians: f32) {
        self.transform(Mat4::from_rotation_z(radians));
    }
    pub fn around(&mut self, p: Vec2, m: Mat4) {
        self.translate(p.x, p.y);
        self.transform(m);
        self.translate(-p.x, -p.y);
    }
    pub fn opacity(&mut self, v: f32) {
        self.state.alpha *= v.clamp(0., 1.);
    }
    pub fn clip(&mut self, r: Rect) {
        self.clip_rounded(r, [0.; 4]);
    }
    pub fn clip_rounded(&mut self, r: Rect, radii: [f32; 4]) {
        let m = self.state.transform;
        self.state.clip = self.state.clip.intersect(r.bounds(m));
        if radii.iter().any(|x| *x > 0.)
            || m.x_axis.y != 0.
            || m.y_axis.x != 0.
            || m.x_axis.w != 0.
            || m.y_axis.w != 0.
        {
            self.state.mask = Some(Rc::new(Mask {
                rect: r,
                radii,
                path: None,
                transform: m,
                parent: self.state.mask.clone(),
            }));
        }
    }
    pub fn clip_path(&mut self, path: crate::ClipPath) {
        if let crate::ClipPath::Inset(rect, radii) = path {
            self.clip_rounded(rect, radii);
            return;
        }
        let transform = self.state.transform;
        let rect = path.bounds();
        self.state.clip = self.state.clip.intersect(rect.bounds(transform));
        self.state.mask = Some(Rc::new(Mask {
            rect,
            radii: [0.; 4],
            path: Some(path),
            transform,
            parent: self.state.mask.clone(),
        }));
    }
    fn push(&mut self, r: Rect, op: Primitive) {
        if self.state.alpha <= 0. || self.state.clip.is_empty() || r.is_empty() {
            return;
        }
        self.commands.push(Draw {
            state: self.state.clone(),
            rect: r,
            op,
        });
        self.revision += 1;
    }
    /// Replay a static display list in the current coordinate system.
    pub fn append(&mut self, other: &Canvas) {
        fn masks(m: &Option<Rc<Mask>>, state: &State) -> Option<Rc<Mask>> {
            match m {
                None => state.mask.clone(),
                Some(m) => Some(Rc::new(Mask {
                    rect: m.rect,
                    radii: m.radii,
                    path: m.path.clone(),
                    transform: state.transform * m.transform,
                    parent: masks(&m.parent, state),
                })),
            }
        }
        for cmd in &other.commands {
            let mut s = cmd.state.clone();
            s.transform = self.state.transform * s.transform;
            s.alpha *= self.state.alpha;
            s.clip = self
                .state
                .clip
                .intersect(s.clip.bounds(self.state.transform));
            s.mask = masks(&s.mask, &self.state);
            self.commands.push(Draw {
                state: s,
                rect: cmd.rect,
                op: cmd.op.clone(),
            });
        }
        self.revision += 1;
    }
    pub fn shape(&mut self, r: Rect, s: Shape, fill: impl Into<Brush>, stroke: Color, width: f32) {
        self.push(
            r,
            Primitive::Shape(s, fill.into(), stroke.into(), width.max(0.)),
        );
    }
    pub fn rect(&mut self, r: Rect, radius: f32, fill: impl Into<Brush>) {
        self.shape(r, Shape::Rect([radius; 4]), fill, Color::TRANSPARENT, 0.);
    }
    pub fn box_style(
        &mut self,
        r: Rect,
        corners: [f32; 4],
        fill: impl Into<Brush>,
        stroke: Color,
        width: f32,
    ) {
        self.shape(r, Shape::Rect(corners), fill, stroke, width);
    }
    pub fn box_brush(
        &mut self,
        r: Rect,
        corners: [f32; 4],
        fill: impl Into<Brush>,
        stroke: impl Into<Brush>,
        width: f32,
    ) {
        self.push(
            r,
            Primitive::Shape(
                Shape::Rect(corners),
                fill.into(),
                stroke.into(),
                width.max(0.),
            ),
        );
    }
    pub fn border_beam(&mut self, r: Rect, corners: [f32; 4], beam: crate::BorderBeam, time: f64) {
        let angle = beam.angle
            + (time * f64::from(beam.speed)).rem_euclid(1.) as f32 * std::f32::consts::TAU;
        self.shape(
            r,
            Shape::Beam(corners, beam, angle),
            beam.from,
            beam.to,
            beam.width,
        );
    }
    pub fn stroke_rect(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        self.box_style(r, [radius; 4], Color::TRANSPARENT, c, width);
    }
    pub fn shadow(&mut self, r: Rect, corners: [f32; 4], shadow: Shadow) {
        self.shape(
            r.offset(shadow.offset).inset_xy(
                -shadow.spread - shadow.spread_xy.x,
                -shadow.spread - shadow.spread_xy.y,
            ),
            Shape::Shadow(corners, shadow.blur.max(0.)),
            shadow.color,
            Color::TRANSPARENT,
            0.,
        );
    }
    pub fn ellipse(&mut self, r: Rect, fill: impl Into<Brush>) {
        self.shape(r, Shape::Ellipse, fill, Color::TRANSPARENT, 0.);
    }
    pub fn circle(&mut self, p: Vec2, r: f32, fill: impl Into<Brush>) {
        self.ellipse(Rect::new(p.x - r, p.y - r, 2. * r, 2. * r), fill);
    }
    pub fn ring(&mut self, p: Vec2, r: f32, width: f32, c: Color) {
        self.shape(
            Rect::new(p.x - r, p.y - r, 2. * r, 2. * r),
            Shape::Ellipse,
            Color::TRANSPARENT,
            c,
            width,
        );
    }
    /// Angles in radians, increasing clockwise.
    pub fn arc(
        &mut self,
        p: Vec2,
        r: f32,
        start: f32,
        sweep: f32,
        width: f32,
        fill: impl Into<Brush>,
    ) {
        let h = r + width * 0.5;
        self.shape(
            Rect::new(p.x - h, p.y - h, 2. * h, 2. * h),
            Shape::Arc {
                start,
                sweep,
                width,
            },
            fill,
            Color::TRANSPARENT,
            0.,
        );
    }
    pub fn line(&mut self, a: Vec2, b: Vec2, width: f32, fill: impl Into<Brush>) {
        if width > 0. {
            self.shape(
                Rect::from_points(a, b).inset(-width * 0.5),
                Shape::Line(a, b, width),
                fill,
                Color::TRANSPARENT,
                0.,
            );
        }
    }
    pub fn polyline(&mut self, points: &[Vec2], width: f32, color: Color) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, color);
        }
    }
    pub fn polygon(&mut self, points: &[Vec2], fill: impl Into<Brush>) {
        if points.len() < 3 {
            return;
        }
        let (a, b) = points
            .iter()
            .fold((points[0], points[0]), |(a, b), &v| (a.min(v), b.max(v)));
        self.shape(
            Rect::from_points(a, b),
            Shape::Polygon(points.into()),
            fill,
            Color::TRANSPARENT,
            0.,
        );
    }
    pub fn regular_polygon(
        &mut self,
        p: Vec2,
        r: f32,
        sides: usize,
        angle: f32,
        fill: impl Into<Brush>,
    ) {
        let n = sides.clamp(3, 4096);
        let pts = (0..n)
            .map(|i| p + Vec2::from_angle(angle + i as f32 * std::f32::consts::TAU / n as f32) * r)
            .collect::<Vec<_>>();
        self.polygon(&pts, fill);
    }
    pub fn cubic(&mut self, points: [Vec2; 4], width: f32, c: Color) {
        let [a, b, d, e] = points;
        let mut prev = a;
        let steps = ((a.distance(b) + b.distance(d) + d.distance(e)).sqrt() * 2.)
            .ceil()
            .clamp(4., 256.) as usize;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let s = 1. - t;
            let p = a * s.powi(3) + b * (3. * s * s * t) + d * (3. * s * t * t) + e * t.powi(3);
            self.line(prev, p, width, c);
            prev = p;
        }
    }
    pub fn text(&mut self, r: Rect, t: impl Into<Text>, paint: impl Into<Brush>) {
        self.push(r, Primitive::Text(t.into(), paint.into()));
    }
    pub fn label(
        &mut self,
        p: Vec2,
        value: impl Into<std::sync::Arc<str>>,
        size: f32,
        color: Color,
    ) {
        let style = TextStyle {
            wrap: false,
            ..TextStyle::new(size, color)
        };
        self.text(
            Rect::new(p.x, p.y, 1e6, style.height()),
            Text::styled(value, style),
            color,
        );
    }
    pub fn image(&mut self, r: Rect, img: &Image, fit: Fit, radius: f32) {
        self.image_tinted(r, img, fit, [radius; 4], None);
    }
    pub fn image_tinted(
        &mut self,
        r: Rect,
        img: &Image,
        fit: Fit,
        radii: [f32; 4],
        tint: Option<Color>,
    ) {
        self.push(r, Primitive::Image(img.clone(), fit, radii, tint));
    }
    pub fn surface(&mut self, key: u64, r: Rect, source: Rc<dyn GpuSurface>, radii: [f32; 4]) {
        self.push(r, Primitive::Surface(key, source, radii));
    }
    pub fn layer(&mut self, r: Rect, effects: Vec<Effect>, content: Canvas, radii: [f32; 4]) {
        self.push(r, Primitive::Layer(effects, Some(Rc::new(content)), radii));
    }
    pub fn backdrop(&mut self, r: Rect, effects: Vec<Effect>, radii: [f32; 4]) {
        self.push(r, Primitive::Layer(effects, None, radii));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_and_state() {
        let dst = Rect::size(100., 80.);
        let (rect, uv) = Fit::Cover.placement(dst, glam::vec2(200., 80.));
        assert_eq!(rect, dst);
        assert_eq!(uv, Rect::new(0.25, 0., 0.5, 1.));
        let mut list = Canvas::new();
        list.scope(|c| {
            c.clip(dst);
            c.translate(10., 0.);
            c.opacity(0.5);
            c.circle(Vec2::ZERO, 10., 0xff0000);
        });
        assert_eq!(list.commands[0].state.alpha, 0.5);
        assert_eq!(list.state.alpha, 1.);
        assert_eq!(list.state.transform, Mat4::IDENTITY);
    }
}
