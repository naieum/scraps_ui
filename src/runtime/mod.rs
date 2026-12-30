//! A retained host independent of the OS event loop and GPU.
use crate::{
    event::{Action, Shortcut},
    state::{Deps, Wake},
    *,
};
use anyhow::{Result, ensure};
use glam::{Mat3, Mat4};
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
mod access;
pub(crate) use access::id as access_id;
mod input;
mod paint;
mod tree;
use input::InputState;
use tree::{Node, Tree};

#[derive(Default, Copy, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct FrameStats {
    pub built: bool,
    pub structural: usize,
    pub style_changes: usize,
    pub bindings: usize,
    pub layout: bool,
    pub measures: usize,
    pub painted: bool,
    pub nodes: usize,
    pub commands: usize,
}
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateMode {
    #[default]
    Automatic,
    Rebuild,
    PaintOnly,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct NodeInfo {
    pub key: String,
    pub tag: String,
    pub parent: Option<String>,
    pub label: Option<String>,
    pub depth: usize,
    pub direction: String,
    pub gap: Vec2,
    pub padding: [f32; 4],
    pub overflow_px: f32,
    pub text: Option<String>,
    pub fill: Color,
    pub radius: [f32; 4],
    pub disabled: bool,
    pub focused: bool,
    pub rect: Rect,
    pub clip: Rect,
    pub visible: bool,
    pub focusable: bool,
    pub scroll: Vec2,
    pub max_scroll: Vec2,
}

// A runtime can own thousands of bindings and still spend almost all of
// its time idle. One subscriber per runtime gates the per-node version
// checks. An obsolete dependency can signal this flag, so always confirm
// membership and version before requesting a redraw.
struct BindingUpdates {
    pending: Arc<AtomicBool>,
    wake: Option<Wake>,
}
impl BindingUpdates {
    fn new(host: Option<Wake>) -> Self {
        let pending = Arc::new(AtomicBool::new(false));
        let flag = pending.clone();
        let wake = Arc::new(move || {
            if !flag.swap(true, Ordering::AcqRel)
                && let Some(f) = &host
            {
                f();
            }
        });
        Self {
            pending,
            wake: Some(wake),
        }
    }
    fn take(&self) -> bool {
        self.pending.swap(false, Ordering::AcqRel)
    }
    fn dirty(&self, tree: &Tree) -> bool {
        // Clear before scanning. A concurrent write during the scan must
        // leave the flag set even if its node was already visited.
        if !self.pending.load(Ordering::Acquire) || !self.take() {
            return false;
        }
        let dirty = tree.nodes.iter().any(|n| n.binding_deps.dirty());
        if dirty {
            self.pending.store(true, Ordering::Release);
        }
        dirty
    }
}

struct RegisteredShortcut {
    handler: Shortcut,
    allow_repeat: bool,
}

type RequestHandler = Box<dyn FnMut(&mut Ui, &Request) -> bool>;
pub struct Runtime {
    pub ui: Ui,
    pub text: TextSystem,
    pub canvas: Canvas,
    pub stats: FrameStats,
    pub mode: UpdateMode,
    view: Box<dyn FnMut(&mut Ui) -> Element>,
    tree: Tree,
    input: InputState,
    view_deps: Deps,
    motion_deps: Deps,
    paint_deps: Deps,
    wake: Option<Wake>,
    bindings: BindingUpdates,
    overlays: Vec<(Element, bool)>,
    requests: Vec<Request>,
    shortcuts: Vec<RegisteredShortcut>,
    now: f64,
    last_frame: Option<f64>,
    next: Option<f64>,
    paint: bool,
    build: bool,
    layout: bool,
    refresh: bool,
    request_handler: Option<RequestHandler>,
    pub(crate) inspector: crate::devtools::Session,
    pub ime: crate::ime::ImeService,
    pub ime_rect: Option<Rect>,
    pub inspect: bool,
    pub show_bounds: bool,
}
impl Runtime {
    pub fn new(theme: Theme, view: impl FnMut(&mut Ui) -> Element + 'static) -> Self {
        Self::with_text(theme, view, TextSystem::default())
    }
    pub fn with_text(
        theme: Theme,
        view: impl FnMut(&mut Ui) -> Element + 'static,
        text: TextSystem,
    ) -> Self {
        Self {
            ui: Ui::new(theme),
            text,
            canvas: Canvas::new(),
            stats: FrameStats::default(),
            mode: UpdateMode::default(),
            view: Box::new(view),
            tree: Tree::default(),
            input: InputState::default(),
            view_deps: Deps::default(),
            paint_deps: Deps::default(),
            motion_deps: Deps::default(),
            wake: None,
            bindings: BindingUpdates::new(None),
            overlays: vec![],
            requests: vec![],
            shortcuts: vec![],
            now: 0.,
            last_frame: None,
            next: None,
            paint: true,
            build: true,
            layout: true,
            refresh: false,
            request_handler: None,
            inspector: Default::default(),
            ime: Default::default(),
            ime_rect: None,
            inspect: false,
            show_bounds: false,
        }
    }
    pub fn set_waker(&mut self, wake: Wake) {
        self.ime.wake(wake.clone());
        self.wake = Some(wake);
        self.request_build();
    }
    pub fn set_view(&mut self, view: impl FnMut(&mut Ui) -> Element + 'static) {
        self.view = Box::new(view);
        self.request_build();
    }
    pub fn set_theme(&mut self, theme: Theme) {
        self.ui.theme = theme;
        self.request_build();
    }
    pub fn request_build(&mut self) {
        self.build = true;
    }
    pub fn request_layout(&mut self) {
        self.layout = true;
    }
    pub fn request_paint(&mut self) {
        self.paint = true;
    }
    pub fn refresh_bindings(&mut self) {
        self.refresh = true;
    }
    pub fn show_overlay(&mut self, e: Element, modal: bool) {
        self.input.history.push(self.input.focus.clone());
        self.overlays.push((e, modal));
        self.request_build();
    }
    pub fn dismiss_overlay(&mut self) {
        if self.overlays.pop().is_some() {
            self.input.restore = self.input.history.pop();
            self.request_build();
        }
    }
    /// Handle a key press before the focused widget. The third argument is
    /// true when a text editor has focus. Return true to consume the key.
    /// This handler also receives OS key repeats. For a command such as
    /// opening a new window, use [Self::shortcut_once].
    pub fn shortcut(
        &mut self,
        handler: impl Fn(&Key, Modifiers, bool, &mut Vec<Request>) -> bool + 'static,
    ) {
        self.shortcuts.push(RegisteredShortcut {
            handler: Rc::new(handler),
            allow_repeat: true,
        });
    }
    /// Like [Self::shortcut], but only on the initial key press. Auto-repeat
    /// still works for editing, navigation and other repeatable shortcuts.
    pub fn shortcut_once(
        &mut self,
        handler: impl Fn(&Key, Modifiers, bool, &mut Vec<Request>) -> bool + 'static,
    ) {
        self.shortcuts.push(RegisteredShortcut {
            handler: Rc::new(handler),
            allow_repeat: false,
        });
    }
    /// Handle application messages and links, or intercept window requests.
    /// Return true to consume the request before it reaches the host.
    pub fn on_request(&mut self, handler: impl FnMut(&mut Ui, &Request) -> bool + 'static) {
        self.request_handler = Some(Box::new(handler));
    }
    pub fn requests(&mut self) -> Vec<Request> {
        self.requests.extend(self.ui.drain_requests());
        let mut all = std::mem::take(&mut self.requests);
        if let Some(f) = &mut self.request_handler {
            all.retain(|r| !f(&mut self.ui, r));
        }
        all
    }
    pub fn next_frame(&self) -> Option<f64> {
        self.next
    }
    pub fn needs_frame(&self, time: f64) -> bool {
        self.build
            || self.paint
            || self.layout
            || self.refresh
            || (self.mode != UpdateMode::PaintOnly && self.view_deps.dirty())
            || self.motion_deps.dirty()
            || self.paint_deps.dirty()
            || self.next.is_some_and(|t| t <= time)
            || self.bindings.dirty(&self.tree)
    }
    /// Advance to an absolute monotonic timestamp, in seconds. Returns whether the display list changed.
    pub fn frame(&mut self, size: Vec2, scale: f32, time: f64) -> Result<bool> {
        ensure!(
            size.is_finite()
                && size.min_element() > 0.
                && scale.is_finite()
                && scale > 0.
                && time.is_finite(),
            "invalid frame geometry or timestamp"
        );
        let resize = self.ui.size != size || self.ui.scale != scale;
        self.now = time;
        self.poll_ime();
        self.stats = FrameStats {
            nodes: self.tree.nodes.len(),
            commands: self.canvas.len(),
            ..Default::default()
        };
        if !resize && !self.needs_frame(time) && self.mode == UpdateMode::Automatic {
            return Ok(false);
        }
        let dt = self
            .last_frame
            .map_or(0., |last| (time - last).clamp(0., 0.25) as f32);
        self.ui.size = size;
        self.ui.scale = scale;
        self.next = None;
        self.advance_scroll(dt);
        for n in &self.tree.nodes {
            if let Some(v) = &n.e.virtual_scroll
                && v.update(n.mem.scroll.y, n.content.extent())
            {
                self.build = true;
            }
        }
        if self.build
            || resize
            || self.mode == UpdateMode::Rebuild
            || self.view_deps.dirty() && self.mode != UpdateMode::PaintOnly
        {
            self.ui.begin();
            let ((root, direction), deps) = Deps::track(&self.wake, || {
                let root = (self.view)(&mut self.ui);
                (root, self.ui.direction())
            });
            let hover = self
                .input
                .hover
                .iter()
                .map(|i| self.tree.nodes[*i].key.clone())
                .collect::<Vec<_>>();
            // Drop subscriptions belonging to the old tree when it unmounts.
            self.bindings = BindingUpdates::new(self.wake.clone());
            self.tree.mount(
                root,
                direction,
                &self.overlays,
                time,
                &self.bindings.wake,
                &mut self.stats,
            )?;
            self.input.hover = hover.iter().filter_map(|k| self.tree.resolve(k)).collect();
            self.stats.built = true;
            self.view_deps = deps;
        } else if self.bindings.take() || self.refresh {
            self.tree
                .bindings(&self.bindings.wake, &mut self.stats, self.refresh)?;
        }
        let mut force = resize || self.layout;
        if self.tree.motion_count > 0 {
            if self.stats.built {
                self.tree
                    .layout(size, &mut self.text, &mut self.stats, force)?;
                force = false;
            }
            let (result, deps) = Deps::track(&self.wake, || {
                self.tree.motion(
                    &self.input,
                    &self.ui,
                    self.now,
                    dt,
                    &mut self.next,
                    &mut self.stats,
                )
            });
            result?;
            self.motion_deps = deps;
        } else {
            self.motion_deps = Deps::default();
        }
        self.tree
            .layout(size, &mut self.text, &mut self.stats, force)?;
        self.build = false;
        self.paint = false;
        self.layout = false;
        self.refresh = false;
        if self.stats.layout || self.stats.built {
            for n in &self.tree.nodes {
                if let Some(f) = &n.e.layout_observer {
                    f(n.rect);
                }
            }
            for n in &mut self.tree.nodes {
                if let Some(v) = &n.e.virtual_scroll {
                    let shift = v.adjustment();
                    let m = &mut n.mem;
                    m.scroll.y = (m.scroll.y + shift).clamp(0., m.max.y);
                    m.target.y = (m.target.y + shift).clamp(0., m.max.y);
                    if v.update(m.scroll.y, n.content.extent()) {
                        self.build = true;
                        self.next = Some(time);
                    }
                }
            }
        }
        self.position();
        self.reconcile_input();
        let wake = self.wake.clone();
        let (_, deps) = Deps::track(&wake, || self.draw(dt));
        self.paint_deps = deps;
        self.ime.finish(self.ime_rect);
        self.last_frame = Some(time);
        self.inspector.sequence = self.inspector.sequence.wrapping_add(1);
        self.stats.nodes = self.tree.nodes.len();
        self.stats.commands = self.canvas.len();
        self.stats.painted = true;
        Ok(true)
    }
    pub fn render(
        &mut self,
        renderer: &mut Renderer,
        target: &gpu::Target,
        scale: f32,
        time: f64,
    ) -> Result<gpu::RenderStats> {
        self.frame(
            vec2(target.width as f32, target.height as f32) / scale,
            scale,
            time,
        )?;
        renderer.render(
            &self.canvas,
            &mut self.text,
            target,
            scale,
            time,
            self.ui.theme.bg,
        )
    }
    pub fn bounds(&self, key: &str) -> Option<Rect> {
        self.tree.resolve(key).map(|i| self.tree.nodes[i].screen())
    }
    pub fn element(&self, key: &str) -> Option<&Element> {
        self.tree.resolve(key).map(|i| &self.tree.nodes[i].e)
    }
    pub fn hovered_element(&self) -> Option<&str> {
        if self.input.inside {
            self.pick(self.input.pointer)
        } else {
            None
        }
    }
    pub fn pick(&self, p: Vec2) -> Option<&str> {
        self.tree
            .hit(p, false)
            .map(|i| self.tree.nodes[i].key.as_str())
    }
    pub fn inspect_tree(&self) -> Vec<NodeInfo> {
        use crate::taffy::util::ResolveOrZero;
        let mut depths = vec![0; self.tree.nodes.len()];
        self.tree
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let gap = n.e.style.gap;
                let gx = gap.width.resolve_or_zero(Some(n.content.w), |_, _| 0.);
                let gy = gap.height.resolve_or_zero(Some(n.content.h), |_, _| 0.);
                let p = self
                    .tree
                    .taffy
                    .layout(n.id)
                    .map(|l| l.padding)
                    .unwrap_or_default();
                let depth = n.parent.map_or(0, |p| depths[p] + 1);
                depths[i] = depth;
                let direction = match n.e.style.display {
                    taffy::Display::Flex => format!("{:?}", n.e.style.flex_direction),
                    d => format!("{d:?}"),
                };
                NodeInfo {
                    depth,
                    direction,
                    gap: vec2(gx, gy),
                    padding: [p.top, p.right, p.bottom, p.left],
                    overflow_px: self.tree.overflow(n),
                    fill: n.e.visual.fill.first(),
                    radius: n.e.visual.radii,
                    disabled: n.disabled,
                    focused: self.focused() == Some(&n.key),
                    text: n
                        .e
                        .text
                        .as_ref()
                        .filter(|_| !n.e.editable)
                        .map(|t| t.value.chars().take(240).collect()),
                    key: n.key.clone(),
                    tag: n.e.tag.clone(),
                    parent: n.parent.map(|p| self.tree.nodes[p].key.clone()),
                    label: n.e.label.clone(),
                    rect: n.screen(),
                    clip: n.clip,
                    visible: n.visible,
                    focusable: n.e.focusable,
                    scroll: n.mem.scroll,
                    max_scroll: n.mem.max,
                }
            })
            .collect()
    }
    pub fn scroll_to(&mut self, key: &str, value: Vec2) -> bool {
        let Some(i) = self.tree.resolve(key) else {
            return false;
        };
        let mem = &mut self.tree.nodes[i].mem;
        mem.target = value.clamp(Vec2::ZERO, mem.max);
        mem.scroll = mem.target;
        self.paint = true;
        true
    }
    pub fn scroll_offset(&self, key: &str) -> Option<Vec2> {
        self.tree
            .resolve(key)
            .map(|i| self.tree.nodes[i].mem.scroll)
    }
    fn schedule(&mut self, after: f64) {
        self.next = Some(
            self.next
                .map_or(self.now + after, |v| v.min(self.now + after)),
        );
    }
}
