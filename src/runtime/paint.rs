use super::*;
use crate::element::Painter;

pub(super) fn thumb(n: &Node, vertical: bool) -> Option<(Rect, Rect)> {
    let opts = n.e.scroll.as_ref()?;
    opts.metrics(n.bounds(), n.mem.max, n.mem.scroll, n.mem.hover, vertical)
}
impl Runtime {
    pub(super) fn advance_scroll(&mut self, dt: f32) {
        let mut animating = false;
        for n in &mut self.tree.nodes {
            let m = &mut n.mem;
            if m.scroll != m.target {
                let smooth = n.e.scroll.as_ref().is_some_and(|o| o.smooth);
                if smooth && m.scroll.distance(m.target) > 0.2 {
                    m.scroll = m.scroll.lerp(m.target, 1. - (-18. * dt).exp());
                    animating = true;
                } else {
                    m.scroll = m.target;
                }
            }
        }
        if animating {
            self.schedule(1. / 120.);
        }
    }
    pub(super) fn position(&mut self) {
        let viewport = Rect::size(self.ui.size.x, self.ui.size.y);
        let mut order = std::mem::take(&mut self.tree.order);
        order.clear();
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            let (world, clip, visible) = match self.tree.nodes[i].parent {
                None => (Mat4::IDENTITY, viewport, true),
                Some(p) => {
                    let n = &self.tree.nodes[p];
                    let clip = if n.e.visual.clip {
                        n.clip.intersect(n.screen())
                    } else {
                        n.clip
                    };
                    (
                        n.world * Mat4::from_translation((-n.mem.scroll).extend(0.)),
                        clip,
                        n.visible,
                    )
                }
            };
            let n = &mut self.tree.nodes[i];
            let center = n.bounds().center().extend(0.);
            n.world = world
                * Mat4::from_translation(n.rect.origin().extend(0.) + center)
                * n.e.visual.transform
                * Mat4::from_translation(-center);
            let col = |v: glam::Vec4| glam::vec3(v.x, v.y, v.w);
            let plane = Mat3::from_cols(
                col(n.world.x_axis),
                col(n.world.y_axis),
                col(n.world.w_axis),
            );
            n.clip = clip;
            n.visible = visible
                && n.e.style.display != taffy::Display::None
                && plane.determinant().abs() > 1e-8;
            if n.visible {
                n.inverse = plane.inverse();
            }
            order.push(i);
            stack.extend(n.children.iter().rev());
        }
        self.tree.order = order;
    }
    pub(super) fn draw(&mut self, dt: f32) {
        let mut moving = false;
        let mut tooltip = None;
        let mut due = None;
        for (i, n) in self.tree.nodes.iter_mut().enumerate() {
            let m = &mut n.mem;
            if n.visible
                && n.e.visual.filters.iter().any(|e| {
                    matches!(e.id.as_str(), "border_beam" | "crt")
                        || e.id == "grain" && e.params[0][2] != 0.
                })
            {
                moving = true;
            }
            if n.visible && n.e.visual.beam.is_some_and(|b| b.speed != 0.) {
                moving = true;
            }
            let hot = self.input.hover.contains(&i) && !n.disabled;
            let down = self.input.pressed.as_deref() == Some(n.key.as_str());
            let focus = self.input.focus.as_deref() == Some(n.key.as_str());
            for (v, active, speed) in [
                (&mut m.hover, hot, 22.),
                (&mut m.press, down, 36.),
                (&mut m.focus, focus, 22.),
            ] {
                let target = if active { 1. } else { 0. };
                if *v != target {
                    *v += (target - *v) * (1. - (-speed * dt).exp());
                    if (*v - target).abs() < 0.005 {
                        *v = target;
                    } else {
                        moving = true;
                    }
                }
            }
            if hot
                && !down
                && let Some((label, delay)) = &n.e.tooltip
            {
                let at = m.hover_since + *delay as f64;
                if self.now >= at {
                    tooltip = Some((label.clone(), n.e.tooltip_props.clone()));
                } else {
                    due = Some(at);
                }
            }
        }
        if moving {
            self.schedule(1. / 100.);
        }
        if let Some(at) = due {
            self.schedule(at - self.now);
        }
        self.canvas.clear();
        self.ime_rect = None;
        self.ime.surrounding = None;
        let mut painter = PainterFrame {
            ime: &mut self.ime_rect,
            service: &mut self.ime,
            tree: &self.tree,
            input: &self.input,
            ui: &self.ui,
            now: self.now,
            dt,
            next: &mut self.next,
            text: &mut self.text,
        };
        painter.node(0, &mut self.canvas);
        let c = &mut self.canvas;
        let theme = self.ui.theme;
        if let Some((label, props)) = tooltip {
            crate::components::tooltip::paint(
                c,
                &mut self.text,
                label,
                props.as_deref(),
                theme,
                self.input.pointer,
                self.ui.size,
            );
        }
        if let Some(caret) = self.ime_rect {
            self.ime
                .candidates
                .paint(c, &mut self.text, theme, caret, self.ui.size);
        }
        if self.show_bounds {
            for n in &self.tree.nodes {
                if !n.visible {
                    continue;
                }
                let r = n.screen().intersect(n.clip);
                if r.is_empty() {
                    continue;
                }
                let excess = self.tree.overflow(n);
                c.stroke_rect(
                    r,
                    0.,
                    1.,
                    if excess > 0. {
                        theme.danger
                    } else {
                        rgba(0x34abff, 100)
                    },
                );
                if excess > 0. {
                    let label = format!("+{excess:.0}px");
                    let w = label.len() as f32 * 7. + 8.;
                    let p = vec2((r.right() - w).max(0.), r.y);
                    c.rect(Rect::new(p.x, p.y, w, 17.), 3., theme.danger);
                    c.label(p + vec2(4., 1.), label, 10., Color::WHITE);
                }
            }
        }
        let highlight = if self.inspect && self.input.inside {
            self.tree.hit(self.input.pointer, false)
        } else {
            self.inspector
                .selected
                .as_ref()
                .and_then(|k| self.tree.resolve(k))
        };
        if let Some(i) = highlight {
            let n = &self.tree.nodes[i];
            let r = n.screen();
            c.box_style(r, [0.; 4], rgba(0x3caaff, 38), rgb(0x3caaff), 1.5);
            let label = format!(
                "{}  {}   {:.0} × {:.0}",
                n.e.tag,
                if n.key.starts_with("$auto/") {
                    ""
                } else {
                    &n.key
                },
                r.w,
                r.h
            );
            let bar = Rect::new(
                r.x.max(0.),
                (r.y - 28.).max(0.),
                (label.len() as f32 * 7.5 + 16.).min(self.ui.size.x),
                26.,
            );
            c.rect(bar, 4., 0x125385);
            c.label(bar.origin() + vec2(8., 4.), label, 12., Color::WHITE);
        }
    }
}

struct PainterFrame<'a> {
    service: &'a mut crate::ime::ImeService,
    ime: &'a mut Option<Rect>,
    tree: &'a Tree,
    input: &'a InputState,
    ui: &'a Ui,
    now: f64,
    dt: f32,
    next: &'a mut Option<f64>,
    text: &'a mut TextSystem,
}
impl PainterFrame<'_> {
    fn custom(&mut self, i: usize, c: &mut Canvas, f: &Painter) {
        let n = &self.tree.nodes[i];
        c.save();
        f(&mut PaintCtx {
            direction: n.e.style.direction,
            state: &n.mem.state,
            ime: self.ime,
            ime_service: self.service,
            canvas: c,
            text: self.text,
            bounds: n.bounds(),
            content: n.content,
            window: self.ui.size,
            theme: n.e.resolved_theme(self.ui.theme),
            interaction: self.input.interaction(n, i, self.now),
            key: &n.key,
            time: self.now,
            age: (self.now - n.mem.born).max(0.) as f32,
            dt: self.dt,
            scale: self.ui.scale,
            next: self.next,
        });
        c.restore();
    }
    fn node(&mut self, i: usize, c: &mut Canvas) {
        let n = &self.tree.nodes[i];
        let v = &n.e.visual;
        if !n.visible || n.clip.is_empty() {
            return;
        }
        if n.screen().intersect(n.clip).is_empty()
            && (v.clip || n.children.is_empty())
            && v.shadows.is_empty()
        {
            return;
        }
        c.save();
        c.translate(n.rect.x, n.rect.y);
        c.around(n.bounds().center(), v.transform);
        c.opacity(
            v.opacity.unwrap_or(1.)
                * if n.e.disabled {
                    v.disabled_opacity.unwrap_or(0.5)
                } else {
                    1.
                },
        );
        if let Some(clip) = &v.clip_path {
            c.clip_path(clip.clone());
        }
        if !v.backdrop.is_empty() {
            let mut effects = v.backdrop.clone();
            for effect in &mut effects {
                effect.glass_pointer(n.bounds(), n.local(self.input.pointer), self.input.inside);
            }
            c.backdrop(n.bounds(), effects, v.radii);
        }
        if v.filters.is_empty() {
            self.body(i, c);
        } else {
            let mut nested = Canvas::new();
            self.body(i, &mut nested);
            c.layer(n.bounds(), v.filters.clone(), nested, v.radii);
        }
        if !n.e.hide_focus_ring
            && self.input.keyboard
            && self.input.focus.as_deref() == Some(&n.key)
        {
            c.box_style(
                n.bounds().inset(-3.),
                v.radii.map(|x| x + 3.),
                Color::TRANSPARENT,
                n.e.resolved_theme(self.ui.theme).primary,
                1.5,
            );
        }
        c.restore();
    }
    fn body(&mut self, i: usize, c: &mut Canvas) {
        let n = &self.tree.nodes[i];
        let e = &n.e;
        let v = &e.visual;
        let r = n.bounds();
        for s in &v.shadows {
            c.shadow(r, v.radii, *s);
        }
        let mut fill = v.fill.clone();
        for (color, amount) in [(v.hover, n.mem.hover), (v.pressed, n.mem.press)] {
            if let Some(color) = color
                && amount > 0.
            {
                fill = fill.first().mix(color, amount).into();
            }
        }
        if !matches!(fill,Brush::Solid(color) if color.alpha()==0.) || v.width > 0. {
            if let Some(stroke) = &v.stroke_brush {
                c.box_brush(r, v.radii, fill, stroke.clone(), v.width);
            } else {
                let border = v
                    .hover_border
                    .map_or(v.border, |color| v.border.mix(color, n.mem.hover));
                c.box_style(r, v.radii, fill, border, v.width);
            }
        }
        if v.clip {
            c.clip_rounded(r, v.radii);
        }
        if let Some(f) = &e.painter {
            self.custom(i, c, f);
        }
        if let Some(t) = &e.text {
            let mut t = t.clone();
            if e.style.direction == Direction::Rtl && t.style.align == TextAlign::Start {
                t.style.align = TextAlign::Right
            }
            let hover = v.hover_text.map(|color| (color, n.mem.hover)).or_else(|| {
                let parent = &self.tree.nodes[n.parent?];
                parent
                    .e
                    .visual
                    .hover_text
                    .map(|color| (color, parent.mem.hover))
            });
            if let Some((color, amount)) = hover
                && amount > 0.
            {
                t.style.color = Some(
                    t.style
                        .color
                        .unwrap_or(n.e.resolved_theme(self.ui.theme).fg)
                        .mix(color, amount),
                );
            }
            let b = v.text_brush.clone().unwrap_or_else(|| {
                t.style
                    .color
                    .unwrap_or(n.e.resolved_theme(self.ui.theme).fg)
                    .into()
            });
            c.text(n.content, t, b);
        }
        if !n.children.is_empty() {
            c.save();
            c.translate(-n.mem.scroll.x, -n.mem.scroll.y);
            for child in &n.children {
                self.node(*child, c);
            }
            c.restore();
        }
        if let Some(beam) = v.beam {
            c.border_beam(r, v.radii, beam, self.now);
        }
        if let Some(f) = &e.foreground {
            self.custom(i, c, f);
        }
        if let Some(o) = &e.scroll {
            o.paint(
                c,
                ScrollFrame {
                    rect: n.bounds(),
                    maximum: n.mem.max,
                    offset: n.mem.scroll,
                    hover: n.mem.hover,
                    pointer: self.input.inside.then(|| n.local(self.input.pointer)),
                    theme: n.e.resolved_theme(self.ui.theme),
                },
            );
        }
    }
}
