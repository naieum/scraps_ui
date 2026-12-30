use crate::{Result, prelude::*};
use anyhow::{Context, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

const WIDTH: f32 = 182.;
const HEAD: f32 = 38.;
const ROW: f32 = 26.;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub position: Vec2,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub color: Color,
}
impl GraphNode {
    pub fn new(id: impl Into<String>, title: impl Into<String>, position: Vec2) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            position,
            inputs: vec![],
            outputs: vec![],
            color: rgb(0x3bb899),
        }
    }
    pub fn inputs(mut self, labels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.inputs = labels.into_iter().map(Into::into).collect();
        self
    }
    pub fn outputs(mut self, labels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.outputs = labels.into_iter().map(Into::into).collect();
        self
    }
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
    pub fn size(&self) -> Vec2 {
        vec2(
            WIDTH,
            HEAD + ROW * self.inputs.len().max(self.outputs.len()) as f32 + 10.,
        )
    }
    fn socket(&self, output: bool, index: usize) -> Vec2 {
        self.position
            + vec2(
                if output { WIDTH - 10. } else { 10. },
                HEAD + ROW * (index as f32 + 0.5),
            )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from: String,
    pub output: usize,
    pub to: String,
    pub input: usize,
}
impl GraphEdge {
    pub fn new(
        from: impl Into<String>,
        output: usize,
        to: impl Into<String>,
        input: usize,
    ) -> Self {
        Self {
            from: from.into(),
            output,
            to: to.into(),
            input,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GraphScene {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub pan: Vec2,
    pub scale: f32,
}
impl Default for GraphScene {
    fn default() -> Self {
        Self {
            nodes: vec![],
            edges: vec![],
            pan: Vec2::ZERO,
            scale: 1.,
        }
    }
}
impl GraphScene {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.pan.is_finite() && (0.15..=3.).contains(&self.scale),
            "invalid graph viewport"
        );
        let mut ids = HashMap::new();
        for node in &self.nodes {
            ensure!(
                node.position.is_finite() && node.position.abs().max_element() <= 1e8,
                "invalid node position"
            );
            ensure!(
                !node.id.trim().is_empty() && ids.insert(node.id.as_str(), node).is_none(),
                "empty or duplicate node key"
            );
        }
        let mut inputs = HashSet::new();
        for edge in &self.edges {
            ensure!(edge.from != edge.to, "cannot connect a node to itself");
            let from = ids.get(edge.from.as_str()).context("unknown source")?;
            let to = ids.get(edge.to.as_str()).context("unknown destination")?;
            ensure!(
                edge.output < from.outputs.len() && edge.input < to.inputs.len(),
                "unknown port"
            );
            ensure!(
                inputs.insert((&edge.to, edge.input)),
                "multiple edges into one input"
            );
        }
        Ok(())
    }
    fn screen(&self, world: Vec2) -> Vec2 {
        self.pan + world * self.scale
    }
    pub fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

type Output = Option<(String, usize)>;
struct Graph {
    key: String,
    scene: Signal<GraphScene>,
    selected: Signal<Option<String>>,
    output: Signal<Output>,
    drag: Signal<Option<(Vec2, Vec2)>>,
}
/// A visual graph editor. Each input accepts one edge. Outputs can fan out.
/// The application defines node behavior and decides how to evaluate cycles.
#[derive(Clone)]
pub struct NodeGraph(Rc<Graph>);
impl NodeGraph {
    pub fn new(key: impl Into<String>, nodes: impl IntoIterator<Item = GraphNode>) -> Result<Self> {
        let scene = GraphScene {
            nodes: nodes.into_iter().collect(),
            ..Default::default()
        };
        scene.validate()?;
        Ok(Self(Rc::new(Graph {
            key: key.into(),
            scene: Signal::new(scene),
            selected: Signal::default(),
            output: Signal::default(),
            drag: Signal::default(),
        })))
    }
    pub fn scene(&self) -> GraphScene {
        self.0.scene.get()
    }
    pub fn selected(&self) -> Option<String> {
        self.0.selected.get()
    }
    pub fn apply(&self, scene: GraphScene) -> Result<()> {
        scene.validate()?;
        if self
            .0
            .selected
            .peek()
            .as_ref()
            .is_some_and(|s| scene.node(s).is_none())
        {
            self.0.selected.set(None)
        }
        self.0.output.set(None);
        self.0.drag.set(None);
        self.0.scene.set(scene);
        Ok(())
    }
    pub fn add(&self, node: GraphNode) -> Result<()> {
        let mut scene = self.0.scene.peek();
        scene.nodes.push(node);
        self.apply(scene)
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        let mut scene = self.0.scene.peek();
        ensure!(scene.node(id).is_some(), "unknown node");
        scene.nodes.retain(|n| n.id != id);
        scene.edges.retain(|edge| edge.from != id && edge.to != id);
        self.apply(scene)
    }
    pub fn move_node(&self, id: &str, position: Vec2) -> Result<()> {
        ensure!(
            position.is_finite() && position.abs().max_element() <= 1e8,
            "invalid position"
        );
        self.0.scene.update(|s| {
            s.nodes
                .iter_mut()
                .find(|n| n.id == id)
                .context("unknown node")?
                .position = position;
            Ok(())
        })
    }
    /// Connect two ports, replacing the prior connection at the destination.
    pub fn connect(&self, edge: GraphEdge) -> Result<()> {
        let mut scene = self.0.scene.peek();
        scene
            .edges
            .retain(|e| e.to != edge.to || e.input != edge.input);
        scene.edges.push(edge);
        self.apply(scene)
    }
    pub fn disconnect(&self, to: &str, input: usize) -> bool {
        self.0.scene.update(|s| {
            let count = s.edges.len();
            s.edges.retain(|e| e.to != to || e.input != input);
            count != s.edges.len()
        })
    }
    pub fn zoom_at(&self, anchor: Vec2, factor: f32) {
        if !anchor.is_finite() || !factor.is_finite() || factor <= 0. {
            return;
        }
        self.0.scene.update(|s| {
            let ratio = (s.scale * factor).clamp(0.15, 3.) / s.scale;
            s.pan = anchor + (s.pan - anchor) * ratio;
            s.scale = (s.scale * ratio).clamp(0.15, 3.);
        });
    }
    pub fn fit(&self, size: Vec2) {
        if !size.is_finite() || size.min_element() < 1. {
            return;
        }
        self.0.scene.update(|s| {
            if s.nodes.is_empty() {
                s.pan = Vec2::ZERO;
                s.scale = 1.;
                return;
            }
            let mut lo = Vec2::splat(f32::INFINITY);
            let mut hi = Vec2::splat(f32::NEG_INFINITY);
            for n in &s.nodes {
                lo = lo.min(n.position);
                hi = hi.max(n.position + n.size())
            }
            s.scale = ((size - Vec2::splat(50.)) / (hi - lo))
                .min_element()
                .clamp(0.15, 1.35);
            s.pan = (size - (lo + hi) * s.scale) * 0.5;
        })
    }

    pub fn node_key(&self, id: &str) -> String {
        format!("{}/node/{id}", self.0.key)
    }
    pub fn port_key(&self, id: &str, output: bool, index: usize) -> String {
        format!(
            "{}/{}/{index}/{id}",
            self.0.key,
            if output { "out" } else { "in" }
        )
    }

    pub fn element(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let graph = self.clone();
        let background = self.clone();
        let wire = self.0.drag.clone();
        let root = div()
            .key(&self.0.key)
            .tag("node_graph")
            .role(Role::Group)
            .label("Node graph")
            .size_full()
            .clip()
            .bg(t.bg)
            .direction(Direction::Ltr)
            .focusable()
            .focus_ring(false)
            .cursor(Cursor::Grab)
            .paint(move |p| background.0.scene.with(|s| draw_background(s, p)))
            .paint_above(move |p| {
                if let Some((a, b)) = wire.get() {
                    cable(p.canvas, a, b, p.theme.primary)
                }
            })
            .on_event(move |ctx, e| {
                let origin = ctx.state.signal("pan", Vec2::ZERO);
                match e {
                    Event::Down(Button::Primary) => {
                        origin.set(graph.0.scene.with(|s| s.pan));
                        graph.0.selected.set(None);
                        graph.0.output.set(None);
                    }
                    Event::Drag { total, .. } => {
                        graph.0.scene.update(|s| s.pan = origin.peek() + *total)
                    }
                    Event::Cancel => graph.0.scene.update(|s| s.pan = origin.peek()),
                    Event::Wheel(d) => graph.zoom_at(ctx.local, (-d.y * 0.002).exp()),
                    Event::DoubleClick | Event::KeyDown(Key::Home) => graph.fit(ctx.rect.extent()),
                    Event::KeyDown(Key::Escape) => {
                        graph.0.output.set(None);
                        graph.0.selected.set(None);
                    }
                    Event::KeyDown(Key::Char(c)) if c == "+" || c == "=" => {
                        graph.zoom_at(ctx.rect.center(), 1.2)
                    }
                    Event::KeyDown(Key::Char(c)) if c == "-" => {
                        graph.zoom_at(ctx.rect.center(), 1. / 1.2)
                    }
                    _ => return,
                }
                ctx.stop();
            });
        self.0
            .scene
            .with(|scene| root.children(scene.nodes.iter().map(|node| self.card(node, scene, t))))
    }

    fn card(&self, n: &GraphNode, s: &GraphScene, t: Theme) -> Element {
        let active = self.selected().as_deref() == Some(&n.id);
        let id = n.id.clone();
        let graph = self.clone();
        let size = n.size();
        let at = s.screen(n.position);
        let scale = s.scale;
        let pos = n.position;
        let title = row![
            div().size(9., 9.).rounded(3.).bg(n.color),
            text(n.title.clone())
                .text_size(13.)
                .weight(650)
                .ellipsis()
                .flex_1()
        ]
        .items_center()
        .h(HEAD)
        .px(13.)
        .gap(8.)
        .bg(t.surface.mix(n.color, 0.13))
        .corners([10., 10., 0., 0.]);
        let offset = at + size * (scale - 1.) * 0.5;
        let mut card = col()
            .key(self.node_key(&id))
            .tag("graph_node")
            .at(offset.x, offset.y)
            .size(size.x, size.y)
            .z_index(i32::from(active))
            .scale(scale)
            .rounded(10.)
            .shadow(Shadow::sm(t))
            .bg(t.surface)
            .border(1.5, if active { t.primary } else { t.border })
            .cursor(Cursor::Grab)
            .label(&n.title)
            .role(Role::Group)
            .focusable()
            .child(title)
            .on_event(move |ctx, e| {
                let origin = ctx.state.signal("origin", pos);
                match e {
                    Event::Down(Button::Primary) | Event::Focus => {
                        origin.set(pos);
                        graph.0.selected.set(Some(id.clone()))
                    }
                    Event::Drag { total, .. } => {
                        let _ = graph.move_node(&id, origin.peek() + *total / scale);
                    }
                    Event::Cancel => {
                        let _ = graph.move_node(&id, origin.peek());
                    }
                    Event::KeyDown(Key::Backspace | Key::Delete) => {
                        let _ = graph.remove(&id);
                    }
                    Event::KeyDown(k @ (Key::Up | Key::Down | Key::Left | Key::Right)) => {
                        let delta = match k {
                            Key::Up => Vec2::NEG_Y,
                            Key::Down => Vec2::Y,
                            Key::Left => Vec2::NEG_X,
                            _ => Vec2::X,
                        };
                        let current = graph.0.scene.with(|s| s.node(&id).map(|n| n.position));
                        if let Some(at) = current {
                            let _ = graph.move_node(
                                &id,
                                at + delta * if ctx.modifiers.shift { 32. } else { 8. },
                            );
                        }
                    }
                    _ => return,
                }
                ctx.stop()
            });
        for (out, ports) in [(false, &n.inputs), (true, &n.outputs)] {
            for (i, name) in ports.iter().enumerate() {
                let y = HEAD + ROW * i as f32;
                let label = text(name.clone())
                    .text_size(11.5)
                    .text_color(t.fg_muted)
                    .ellipsis()
                    .w(WIDTH / 2. - 24.)
                    .h(17.)
                    .text_align(if out {
                        TextAlign::Right
                    } else {
                        TextAlign::Left
                    })
                    .at(if out { WIDTH / 2. } else { 23. }, y + 5.);
                card = card.child(label).child(self.port(n, out, i, name, s));
            }
        }
        card
    }

    fn port(&self, n: &GraphNode, output: bool, i: usize, name: &str, s: &GraphScene) -> Element {
        let armed = output
            && self.0.output.with(|v| {
                v.as_ref()
                    .is_some_and(|(id, index)| id == &n.id && *index == i)
            });
        let connected = s.edges.iter().any(|e| {
            if output {
                e.from == n.id && e.output == i
            } else {
                e.to == n.id && e.input == i
            }
        });
        let accent = n.color;
        let start = s.screen(n.socket(output, i));
        let id = n.id.clone();
        let clicked = id.clone();
        let graph = self.clone();
        let action = self.clone();
        div()
            .key(self.port_key(&id, output, i))
            .at(
                if output { WIDTH - 20. } else { 0. },
                HEAD + ROW * i as f32 + 3.,
            )
            .size(20., 20.)
            .role(Role::Button)
            .label(format!(
                "{} {} {name}",
                n.title,
                if output { "output" } else { "input" }
            ))
            .on_click(move |_| {
                if output {
                    action.0.output.set(if armed {
                        None
                    } else {
                        Some((clicked.clone(), i))
                    });
                } else if let Some((from, k)) = action.0.output.peek() {
                    let _ = action.connect(GraphEdge::new(from, k, &clicked, i));
                }
            })
            .on_event(move |ctx, e| {
                match e {
                    Event::Down(Button::Primary) | Event::DragStart => {}
                    Event::Drag { total, .. } => {
                        if output {
                            graph.0.drag.set(Some((start, start + *total)));
                        }
                    }
                    Event::DragEnd => {
                        if output && let Some((_, end)) = graph.0.drag.replace(None) {
                            let target = graph.0.scene.with(|s| {
                                s.nodes.iter().rev().find_map(|dest| {
                                    if dest.id == id {
                                        return None;
                                    }
                                    (0..dest.inputs.len())
                                        .find(|&k| {
                                            s.screen(dest.socket(false, k)).distance(end)
                                                <= 16. * s.scale
                                        })
                                        .map(|k| GraphEdge::new(&id, i, &dest.id, k))
                                })
                            });
                            if let Some(edge) = target {
                                let _ = graph.connect(edge);
                            }
                        }
                    }
                    Event::Cancel | Event::KeyDown(Key::Escape) => {
                        graph.0.drag.set(None);
                        graph.0.output.set(None);
                    }
                    Event::ContextMenu | Event::KeyDown(Key::Delete | Key::Backspace) => {
                        if !output {
                            graph.disconnect(&id, i);
                        } else {
                            graph.0.output.set(None);
                        }
                    }
                    _ => return,
                }
                ctx.stop();
            })
            .paint(move |p| {
                let center = p.bounds.center();
                if p.interaction.hovered || armed {
                    p.canvas.circle(center, 9., accent.opacity(0.3));
                }
                p.canvas.circle(
                    center,
                    5.,
                    if connected || armed {
                        accent
                    } else {
                        p.theme.surface
                    },
                );
                p.canvas.ring(center, 5., 1.8, accent);
            })
    }
}

fn draw_background(s: &GraphScene, p: &mut PaintCtx<'_>) {
    let spacing = (24. * s.scale).max(14.);
    let mut y = s.pan.y.rem_euclid(spacing);
    while y < p.bounds.h {
        let mut x = s.pan.x.rem_euclid(spacing);
        while x < p.bounds.w {
            p.canvas
                .circle(vec2(x, y), 1., p.theme.fg_muted.opacity(0.27));
            x += spacing;
        }
        y += spacing;
    }
    let lookup: HashMap<_, _> = s.nodes.iter().map(|n| (&n.id, n)).collect();
    for edge in &s.edges {
        let a = lookup[&edge.from];
        let b = lookup[&edge.to];
        cable(
            p.canvas,
            s.screen(a.socket(true, edge.output)),
            s.screen(b.socket(false, edge.input)),
            a.color,
        );
    }
}

fn cable(canvas: &mut Canvas, a: Vec2, b: Vec2, color: Color) {
    let handle = vec2(((a.x - b.x).abs() * 0.5).max(32.), 0.);
    canvas.cubic([a, a + handle, b - handle, b], 2.5, color);
}
