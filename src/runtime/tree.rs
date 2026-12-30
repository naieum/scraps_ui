use super::*;
use crate::state::{Deps, Wake};
use std::collections::HashMap;
use taffy::prelude as t;

#[derive(Clone, Default)]
pub(super) struct Memory {
    pub state: std::rc::Rc<State>,
    pub born: f64,
    pub hover_since: f64,
    pub press_since: f64,
    pub last_click: Option<f64>,
    pub hover: f32,
    pub press: f32,
    pub focus: f32,
    pub scroll: Vec2,
    pub target: Vec2,
    pub max: Vec2,
    pub gutter: Vec2,
    pub revealed: Option<Box<(Rect, Vec2)>>,
}
pub(super) struct Node {
    pub intrinsic: Vec2,
    pub baseline: Option<Box<Element>>,
    pub e: Element,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub id: t::NodeId,
    pub key: String,
    pub binding_deps: Deps,
    pub mem: Memory,
    pub rect: Rect,
    pub content: Rect,
    pub world: glam::Mat4,
    pub inverse: glam::Mat3,
    pub clip: Rect,
    pub visible: bool,
    pub disabled: bool,
    pub inert: bool,
}
impl Node {
    fn layout_style(&self) -> std::borrow::Cow<'_, Style> {
        use taffy::util::ResolveOrZero;
        let gutter = self.mem.gutter;
        let Some(options) = &self.e.scroll else {
            return std::borrow::Cow::Borrowed(&self.e.style);
        };
        if gutter == Vec2::ZERO {
            return std::borrow::Cow::Borrowed(&self.e.style);
        }
        let mut style = self.e.style.clone();
        let edge = if options.left {
            &mut style.border.left
        } else {
            &mut style.border.right
        };
        if gutter.x > 0. {
            *edge = t::length(edge.resolve_or_zero(Some(self.rect.w), |_, _| 0.) + gutter.x);
        }
        if gutter.y > 0. {
            style.border.bottom = t::length(
                style
                    .border
                    .bottom
                    .resolve_or_zero(Some(self.rect.h), |_, _| 0.)
                    + gutter.y,
            );
        }
        std::borrow::Cow::Owned(style)
    }
    pub fn bounds(&self) -> Rect {
        Rect::size(self.rect.w, self.rect.h)
    }
    pub fn screen(&self) -> Rect {
        self.bounds().bounds(self.world)
    }
    pub fn local(&self, p: Vec2) -> Vec2 {
        let v = self.inverse * p.extend(1.);
        v.truncate() / v.z
    }
    pub fn contains(&self, p: Vec2) -> bool {
        if !self.visible || !self.clip.contains(p) {
            return false;
        }
        let pos = self.local(p);
        let r = self.bounds();
        if !r.contains(pos)
            || self
                .e
                .visual
                .clip_path
                .as_ref()
                .is_some_and(|path| !path.contains(pos))
        {
            return false;
        }
        let q = pos - r.center();
        let corner = match (q.x > 0., q.y > 0.) {
            (false, false) => 0,
            (true, false) => 1,
            (true, true) => 2,
            (false, true) => 3,
        };
        let radius = self.e.visual.radii[corner].clamp(0., r.w.min(r.h) * 0.5);
        (q.abs() - r.center() + Vec2::splat(radius))
            .max(Vec2::ZERO)
            .length_squared()
            <= radius * radius
    }
    fn apply(&mut self, wake: &Option<Wake>) -> Result<()> {
        if self.e.bindings.is_empty() {
            return Ok(());
        }
        let bindings = std::mem::take(&mut self.e.bindings);
        let (_, deps) = Deps::track(wake, || {
            for f in &bindings {
                f(&mut self.e);
            }
        });
        self.binding_deps = deps;
        self.e.bindings = bindings;
        ensure!(
            self.e.children.is_empty(),
            "binding on {} changed the tree, use a view instead",
            self.key
        );
        Ok(())
    }
    fn text_key(&self) -> Option<u64> {
        if !self.e.style.size.width.is_auto()
            && !self.e.style.size.height.is_auto()
            && !self.e.style.size.width.is_sizing_keyword()
            && !self.e.style.size.height.is_sizing_keyword()
        {
            return None;
        }
        self.e.text.as_ref().map(|t| t.geometry_key(None))
    }
    pub fn interactive(&self) -> bool {
        let e = &self.e;
        e.focusable
            || !e.handlers.is_empty()
            || e.cursor != Cursor::Default
            || e.drag.accepts.is_some()
            || e.drag.key.is_some()
            || e.tooltip.is_some()
            || e.scroll.is_some()
            || e.modal
            || e.visual.hover.is_some()
            || e.visual.pressed.is_some()
            || e.visual.hover_border.is_some()
            || e.visual.hover_text.is_some()
    }
}
pub(super) struct Tree {
    pub motion_count: usize,
    pub nodes: Vec<Node>,
    pub index: HashMap<String, usize>,
    pub taffy: t::TaffyTree<usize>,
    pub order: Vec<usize>,
    pub modal: Option<usize>,
}
impl Default for Tree {
    fn default() -> Self {
        let mut taffy = t::TaffyTree::new();
        taffy.disable_rounding();
        Self {
            motion_count: 0,
            nodes: vec![],
            index: HashMap::new(),
            taffy,
            order: vec![],
            modal: None,
        }
    }
}
impl Tree {
    pub fn overflow(&self, n: &Node) -> f32 {
        let Some(p) = n.parent.map(|i| &self.nodes[i]) else {
            return 0.;
        };
        if !n.visible || p.e.scroll.is_some() {
            return 0.;
        }
        let r = n.rect;
        let excess = (-r.x)
            .max(-r.y)
            .max(r.right() - p.rect.w)
            .max(r.bottom() - p.rect.h);
        if excess > 0.5 { excess } else { 0. }
    }
    pub fn resolve(&self, key: &str) -> Option<usize> {
        self.index.get(key).copied()
    }
    pub fn path(&self, mut i: usize) -> Vec<usize> {
        let mut path = vec![i];
        while let Some(p) = self.nodes[i].parent {
            path.push(p);
            i = p;
        }
        path
    }
    pub fn active(&self, i: usize) -> bool {
        let n = &self.nodes[i];
        n.visible && !n.inert && !n.disabled && self.modal.is_none_or(|m| self.path(i).contains(&m))
    }
    pub fn hit(&self, p: Vec2, interactive: bool) -> Option<usize> {
        self.order.iter().rev().copied().find(|&i| {
            let n = &self.nodes[i];
            if !n.contains(p) || interactive && (!n.interactive() || n.inert) {
                return false;
            }
            let mut parent = n.parent;
            while let Some(j) = parent {
                let a = &self.nodes[j];
                if (a.e.visual.clip || a.e.visual.clip_path.is_some()) && !a.contains(p) {
                    return false;
                }
                parent = a.parent;
            }
            !interactive || self.modal.is_none_or(|m| self.path(i).contains(&m))
        })
    }
    pub fn mount(
        &mut self,
        mut root: Element,
        direction: Direction,
        overlays: &[(Element, bool)],
        now: f64,
        wake: &Option<Wake>,
        stats: &mut FrameStats,
    ) -> Result<()> {
        if root.style.size.width.is_auto() {
            root.style.size.width = t::percent(1.);
        }
        if root.style.size.height.is_auto() {
            root.style.size.height = t::percent(1.);
        }
        let mut layers = vec![];
        fn extract(e: &mut Element, list: &mut Vec<Element>) {
            let mut children = vec![];
            for mut c in std::mem::take(&mut e.children) {
                if c.overlay {
                    list.push(c);
                } else {
                    extract(&mut c, list);
                    children.push(c);
                }
            }
            e.children = children;
        }
        extract(&mut root, &mut layers);
        layers.sort_by_key(|layer| layer.z);
        layers.extend(overlays.iter().map(|(e, m)| e.clone().layer(*m)));
        let mut host = div()
            .direction(direction)
            .size_full()
            .tag("window")
            .key("$window")
            .child(root);
        for (i, mut layer) in layers.into_iter().enumerate() {
            layer.z = 1_000_000 + i as i32;
            host.children.push(layer);
        }
        // Validate explicit keys before changing the retained tree.
        fn validate(
            e: &Element,
            keys: &mut std::collections::HashSet<String>,
            depth: usize,
        ) -> Result<()> {
            ensure!(depth < 512, "element tree exceeds depth limit");
            if let Some(k) = &e.key {
                ensure!(
                    !k.starts_with("$auto/") && keys.insert(k.clone()),
                    "duplicate or reserved element key '{k}'"
                );
            }
            for c in &e.children {
                validate(c, keys, depth + 1)?;
            }
            Ok(())
        }
        validate(&host, &mut Default::default(), 0)?;
        let mut old = std::mem::take(&mut self.nodes)
            .into_iter()
            .map(|n| (n.key.clone(), n))
            .collect::<HashMap<_, _>>();
        self.motion_count = 0;
        self.index.clear();
        self.order.clear();
        self.modal = None;
        let mut queue = vec![(host, None::<usize>, String::new())];
        while let Some((mut e, parent, path)) = queue.pop() {
            let index = self.nodes.len();
            if let Some(i) = parent
                && e.theme_override.is_none()
            {
                e.theme_override = self.nodes[i].e.theme_override.clone();
            }
            if let Some(direction) = e.direction_override {
                e.style.direction = direction;
            } else if let Some(i) = parent
                && e.style.direction != Direction::Rtl
            {
                e.style.direction = self.nodes[i].e.style.direction;
            }
            let key = e.key.clone().unwrap_or_else(|| format!("$auto/{path}"));
            self.index.insert(key.clone(), index);
            let mut children = std::mem::take(&mut e.children);
            children.sort_by_key(|c| c.order);
            if children.iter().any(|e| e.splitter.is_some()) {
                crate::components::resize::arrange(
                    &mut children,
                    e.style.flex_direction,
                    e.style.direction == Direction::Rtl,
                );
            }
            for (j, c) in children.into_iter().enumerate().rev() {
                let base = e
                    .key
                    .as_ref()
                    .map(|s| format!("{}:{s}", s.len()))
                    .unwrap_or_else(|| path.clone());
                queue.push((c, Some(index), format!("{base}/{j}")));
            }
            let previous = old.remove(&key);
            let prev_text = previous.as_ref().and_then(Node::text_key);
            let (id, mem) = if let Some(p) = previous {
                *self.taffy.get_node_context_mut(p.id).unwrap() = index;
                (
                    p.id,
                    if p.e.tag == e.tag {
                        p.mem
                    } else {
                        Memory {
                            born: now,
                            ..Default::default()
                        }
                    },
                )
            } else {
                stats.structural += 1;
                (
                    self.taffy.new_leaf_with_context(e.style.clone(), index)?,
                    Memory {
                        born: now,
                        ..Default::default()
                    },
                )
            };
            let mut n = Node {
                intrinsic: Vec2::ZERO,
                baseline: None,
                e,
                parent,
                children: vec![],
                id,
                key,
                mem,
                binding_deps: Deps::default(),
                rect: Rect::default(),
                content: Rect::default(),
                world: glam::Mat4::IDENTITY,
                inverse: glam::Mat3::IDENTITY,
                clip: Rect::default(),
                visible: false,
                disabled: false,
                inert: false,
            };
            n.apply(wake)?;
            if !n.e.motions.is_empty() {
                self.motion_count += 1;
                n.baseline = Some(Box::new(n.e.clone()));
            }
            if self.taffy.style(id)? != n.layout_style().as_ref() {
                self.taffy.set_style(id, n.layout_style().into_owned())?;
                stats.style_changes += 1;
            }
            if prev_text != n.text_key() || n.e.measure.is_some() {
                self.taffy.mark_dirty(id)?;
            }
            if let Some(p) = parent {
                self.nodes[p].children.push(index);
            }
            if n.e.modal && n.e.style.display != t::Display::None {
                self.modal = Some(index);
            }
            self.nodes.push(n);
        }
        for (_, n) in old {
            self.taffy.set_node_context(n.id, None)?;
            self.taffy.remove(n.id)?;
            stats.structural += 1;
        }
        // Detach changed edges before reparenting. This also handles reversed ancestry.
        let mut changed = vec![];
        for n in &self.nodes {
            let ids = n
                .children
                .iter()
                .map(|i| self.nodes[*i].id)
                .collect::<Vec<_>>();
            if self.taffy.children(n.id)? != ids {
                self.taffy.set_children(n.id, &[])?;
                changed.push((n.id, ids));
            }
        }
        for (id, children) in changed {
            self.taffy.set_children(id, &children)?;
            stats.structural += 1;
        }
        self.sort_depth();
        Ok(())
    }
    fn sort_depth(&mut self) {
        let z = self.nodes.iter().map(|n| n.e.z).collect::<Vec<_>>();
        for n in &mut self.nodes {
            n.children.sort_by_key(|i| (z[*i], *i));
        }
    }
    pub fn bindings(
        &mut self,
        wake: &Option<Wake>,
        stats: &mut FrameStats,
        force: bool,
    ) -> Result<()> {
        let mut sort = false;
        for n in &mut self.nodes {
            if n.e.bindings.is_empty() || !force && !n.binding_deps.dirty() {
                continue;
            }
            let before = n.text_key();
            let z = n.e.z;
            if let Some(base) = &n.baseline {
                n.e = (**base).clone();
            }
            n.apply(wake)?;
            if let Some(base) = &mut n.baseline {
                **base = n.e.clone();
            }
            stats.bindings += 1;
            sort |= z != n.e.z;
            if self.taffy.style(n.id)? != n.layout_style().as_ref() {
                self.taffy.set_style(n.id, n.layout_style().into_owned())?;
                stats.style_changes += 1;
            }
            if before != n.text_key() || n.e.measure.is_some() {
                self.taffy.mark_dirty(n.id)?;
            }
        }
        if sort {
            self.sort_depth();
        }
        Ok(())
    }
    pub fn motion(
        &mut self,
        input: &InputState,
        ui: &Ui,
        now: f64,
        dt: f32,
        next: &mut Option<f64>,
        stats: &mut FrameStats,
    ) -> Result<()> {
        let mut sort = false;
        for i in 0..self.nodes.len() {
            if self.nodes[i].baseline.is_none() {
                continue;
            }
            let parent_size = self.nodes[i]
                .parent
                .map_or(ui.size, |p| self.nodes[p].content.extent());
            let mut parent = self.nodes[i].parent;
            let mut pos = self.nodes[i].rect.origin();
            let mut viewport = ui.size;
            let mut scroll_offset = Vec2::ZERO;
            let mut scroll_viewport = ui.size;
            let mut found = [false; 2];
            let mut progress = Vec2::ZERO;
            while let Some(p) = parent {
                let node = &self.nodes[p];
                if let Some(options) = &node.e.scroll {
                    let m = &node.mem;
                    if found == [false; 2] {
                        pos -= m.scroll;
                        viewport = node.bounds().extent();
                        progress = m.scroll / m.max.max(Vec2::splat(0.001));
                    }
                    for k in 0..2 {
                        if !found[k]
                            && (options.axis == Axis::Both
                                || k == usize::from(options.axis == Axis::Vertical))
                        {
                            scroll_offset[k] = m.scroll[k];
                            scroll_viewport[k] = node.content.extent()[k];
                            found[k] = true;
                        }
                    }
                    if found == [true; 2] {
                        break;
                    }
                }
                if found == [false; 2] {
                    pos += node.rect.origin();
                }
                parent = node.parent;
            }
            let n = &mut self.nodes[i];
            let base = n.baseline.as_ref().unwrap();
            if stats.built {
                n.intrinsic = n.rect.extent();
            }
            let view = ((viewport - pos) / (viewport + n.rect.extent()).max(Vec2::ONE))
                .clamp(Vec2::ZERO, Vec2::ONE);
            let before = n.text_key();
            let mut e = (**base).clone();
            let mut ctx = crate::element::MotionCtx {
                state: &n.mem.state,
                bounds: n.bounds(),
                theme: e.resolved_theme(ui.theme),
                window: ui.size,
                intrinsic: n.intrinsic,
                parent_size,
                scroll_progress: progress,
                scroll_offset,
                scroll_viewport,
                view_progress: view,
                interaction: input.interaction(n, i, now),
                key: &n.key,
                time: now,
                age: (now - n.mem.born).max(0.) as f32,
                dt,
                index: 0,
                next,
            };
            for (index, f) in base.motions.iter().enumerate() {
                ctx.index = index;
                f(&mut e, &mut ctx);
            }
            ensure!(
                e.children.is_empty(),
                "motion on {} changed the tree",
                n.key
            );
            sort |= e.z != n.e.z;
            n.e = e;
            if self.taffy.style(n.id)? != n.layout_style().as_ref() {
                self.taffy.set_style(n.id, n.layout_style().into_owned())?;
                stats.style_changes += 1;
            }
            if before != n.text_key() {
                self.taffy.mark_dirty(n.id)?;
            }
        }
        if sort {
            self.sort_depth();
        }
        Ok(())
    }
    pub fn layout(
        &mut self,
        size: Vec2,
        text: &mut TextSystem,
        stats: &mut FrameStats,
        force: bool,
    ) -> Result<()> {
        let root = self.nodes[0].id;
        if force {
            self.taffy.mark_dirty(root)?;
        }
        if force || self.taffy.dirty(root)? {
            stats.layout = true;
            let space = t::Size {
                width: t::AvailableSpace::Definite(size.x),
                height: t::AvailableSpace::Definite(size.y),
            };
            // First test without gutters. A newly necessary gutter can cause
            // the other axis to overflow, so resolve both before committing.
            for n in &mut self.nodes {
                if n.mem.gutter != Vec2::ZERO {
                    n.mem.gutter = Vec2::ZERO;
                    self.taffy.set_style(n.id, n.e.style.clone())?;
                }
            }
            for pass in 0..=2 {
                self.taffy
                    .compute_layout_with_measure(root, space, |input, _, index, style| {
                        let e = &self.nodes[*index.expect("all nodes have context")].e;
                        taffy::compute_leaf_layout(
                            input,
                            style,
                            |_, _| 0.,
                            |known, available| {
                                stats.measures += 1;
                                let avail = |x| match x {
                                    t::AvailableSpace::Definite(v) => Some(v),
                                    t::AvailableSpace::MinContent => Some(0.),
                                    _ => None,
                                };
                                let width = known.width.or_else(|| avail(available.width));
                                let height = known.height.or_else(|| avail(available.height));
                                let measured = if let Some(measure) = &e.measure {
                                    measure(width, height, text)
                                } else if let Some(t) = &e.text {
                                    text.layout(t, width).size.ceil()
                                } else {
                                    Vec2::ZERO
                                };
                                t::Size {
                                    width: known.width.unwrap_or(measured.x),
                                    height: known.height.unwrap_or(measured.y),
                                }
                            },
                        )
                    })?;
                if pass == 2 {
                    break;
                }
                let mut retry = false;
                for n in &mut self.nodes {
                    let Some(o) = &n.e.scroll else {
                        continue;
                    };
                    if !o.reserve_space {
                        continue;
                    }
                    let l = self.taffy.layout(n.id)?;
                    let max = vec2(l.scroll_width(), l.scroll_height());
                    let gutter = o.gutter(max).max(n.mem.gutter);
                    if gutter != n.mem.gutter {
                        n.mem.gutter = gutter;
                        self.taffy.set_style(n.id, n.layout_style().into_owned())?;
                        retry = true;
                    }
                }
                if !retry {
                    break;
                }
            }
        }
        for i in 0..self.nodes.len() {
            let (inert, disabled) = self.nodes[i].parent.map_or((false, false), |p| {
                (self.nodes[p].inert, self.nodes[p].disabled)
            });
            let n = &mut self.nodes[i];
            n.disabled = disabled || n.e.disabled;
            n.inert = inert || n.e.ignore_pointer;
            let layout = self.taffy.layout(n.id)?;
            n.rect = Rect::new(
                layout.location.x,
                layout.location.y,
                layout.size.width,
                layout.size.height,
            );
            n.content = Rect::new(
                layout.border.left + layout.padding.left,
                layout.border.top + layout.padding.top,
                layout.content_box_width().max(0.),
                layout.content_box_height().max(0.),
            );
            if let Some(options) = &n.e.scroll {
                let mut max = vec2(layout.scroll_width(), layout.scroll_height());
                match options.axis {
                    Axis::Vertical => max.x = 0.,
                    Axis::Horizontal => max.y = 0.,
                    Axis::Both => (),
                }
                if options.auto_bottom
                    && n.mem.target.y >= n.mem.max.y - 0.5
                    && n.mem.max.y != max.y
                {
                    n.mem.target.y = max.y;
                    n.mem.scroll.y = max.y;
                }
                n.mem.max = max;
                n.mem.target = n.mem.target.clamp(Vec2::ZERO, max);
                n.mem.scroll = n.mem.scroll.clamp(Vec2::ZERO, max);
            } else {
                n.mem.max = Vec2::ZERO;
                n.mem.target = Vec2::ZERO;
                n.mem.scroll = Vec2::ZERO;
            }
            if !n.e.reveal_in_parent {
                n.mem.revealed = None;
            } else if let Some(parent) = n.parent {
                // Parents precede their children in this traversal, so the
                // parent's scroll range is current even on the first frame.
                let (parents, children) = self.nodes.split_at_mut(i);
                let p = &mut parents[parent];
                let child = &mut children[0];
                let rect = child.rect;
                let view = p.content.extent();
                if p.e.scroll.is_some() && child.mem.revealed.as_deref() != Some(&(rect, view)) {
                    child.mem.revealed = Some(Box::new((rect, view)));
                    let start = rect.origin() - p.content.origin();
                    let min = start + rect.extent().min(view) - view;
                    let scroll = p
                        .mem
                        .scroll
                        .clamp(min.min(start), start)
                        .clamp(Vec2::ZERO, p.mem.max);
                    p.mem.scroll = scroll;
                    p.mem.target = scroll;
                }
            }
        }
        Ok(())
    }
}
