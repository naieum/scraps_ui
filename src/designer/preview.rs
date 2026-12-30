use super::{DesignPosition, Designer, tree};
use crate::{document::Action, prelude::*};
use std::collections::HashMap;

impl Designer {
    /// Key of the selectable element in the current preview.
    pub fn preview_key(&self, key: &str) -> String {
        self.key(if self.is_testing() { "test" } else { "preview" }, key)
    }
    pub fn outline_key(&self, key: &str) -> String {
        self.key("outline", key)
    }
    pub fn preview(&self, ui: &Ui) -> Element {
        let current = self.0.current.get();
        let project = &current.project;
        let testing = self.is_testing();
        let mut document = project.document.clone();
        let mut remap = HashMap::new();
        // Namespace at the document level, before factories derive their child
        // keys. Isolate preview actions from the surrounding application.
        fn scope(design: &Designer, node: &mut ViewNode, remap: &mut HashMap<String, String>) {
            let id = design.preview_key(&node.key);
            remap.insert(node.key.clone(), id.clone());
            node.key = id;
            if matches!(
                node.click,
                Some(
                    Action::Copy { .. }
                        | Action::Message { .. }
                        | Action::Link { .. }
                        | Action::Theme { .. }
                )
            ) {
                node.click = None;
            }
            for c in &mut node.children {
                scope(design, c, remap);
            }
        }
        scope(self, &mut document.root, &mut remap);
        tree::relink(&mut document.root, &remap);
        let mut sandbox = self.0.preview.borrow_mut();
        sandbox.theme = project.theme;
        sandbox.size = ui.size;
        sandbox.scale = ui.scale;
        sandbox.locale = ui.locale.clone();
        let mut content = match document.element(&sandbox) {
            Ok(e) => e,
            Err(err) => {
                return text(format!("{err:#}"))
                    .p(14.)
                    .text_color(ui.theme().danger);
            }
        };
        contain(&mut content, testing);
        if !testing {
            self.decorate(&mut content, &project.document.root, true);
        }
        // Mirror Runtime's default full-size root inside a clipped artboard.
        if content.style.size.width.is_auto() {
            content = content.full_width()
        }
        if content.style.size.height.is_auto() {
            content = content.full_height()
        }
        div()
            .tag("design_preview")
            .key(self.key("canvas", "root"))
            .size_full()
            .bg(project.theme.bg)
            .clip()
            .theme(project.theme)
            .child(content)
    }
    fn decorate(&self, e: &mut Element, node: &ViewNode, is_root: bool) {
        // Document::element appends explicit children after component internals.
        let start = e.children.len().saturating_sub(node.children.len());
        for (child, n) in e.children[start..].iter_mut().zip(&node.children) {
            self.decorate(child, n, false);
        }
        let selected = self.selection() == node.key;
        let old = e.foreground.take();
        let element = std::mem::take(e)
            .pointer_events(true)
            .label(format!("{} {}", node.kind, node.key))
            .paint_above(move |p| {
                if let Some(paint) = &old {
                    paint(p);
                }
                let h = p.interaction;
                if selected || h.hovered || h.drop_target {
                    let color = if h.drop_target {
                        p.theme.success
                    } else {
                        p.theme.primary
                    };
                    let width = if selected || h.drop_target { 2. } else { 1. };
                    p.canvas.box_style(
                        p.bounds.inset(0.5),
                        [3.; 4],
                        color.opacity(if h.drop_target { 0.18 } else { 0.03 }),
                        color,
                        width,
                    );
                }
            });
        *e = self.selectable(element, node, is_root);
    }

    pub(super) fn selectable(&self, element: Element, node: &ViewNode, is_root: bool) -> Element {
        let group = self.key("transfer", "nodes");
        let mut e = element.drop_target(&group);
        if !is_root {
            e = e.draggable(&node.key, &group);
        }
        let design = self.clone();
        let key = node.key.clone();
        let container = tree::is_container(node);
        let click = self.clone();
        let id = key.clone();
        e.on_click(move |_| {
            click.report(click.select(&id));
        })
        .role(Role::Button)
        .on_event(move |ctx, event| {
            match event {
                Event::Drop(d) if d.group == group => {
                    // Drop in the middle to nest. The outer quarters place a
                    // sibling. Leaf nodes always accept a sibling drop.
                    let fraction = ctx.local.y / ctx.rect.h.max(1.);
                    let position = if is_root || container && (0.25..=0.75).contains(&fraction) {
                        DesignPosition::Inside
                    } else if d.after {
                        DesignPosition::After
                    } else {
                        DesignPosition::Before
                    };
                    design.report(design.move_node(&d.key, &key, position));
                }
                Event::KeyDown(Key::Delete | Key::Backspace) if !is_root => {
                    design.report(design.remove(&key))
                }
                Event::KeyDown(Key::Char(c))
                    if ctx.modifiers.command() && c.eq_ignore_ascii_case("d") && !is_root =>
                {
                    design.report(design.duplicate(&key))
                }
                Event::KeyDown(Key::Up | Key::Down) if ctx.modifiers.alt && !is_root => {
                    design.reorder(&key, matches!(event, Event::KeyDown(Key::Down)))
                }
                _ => return,
            }
            ctx.stop()
        })
    }
    fn reorder(&self, key: &str, down: bool) {
        let project = self.0.current.get().project;
        let Some((parent, i)) = tree::parent(&project.document.root, key) else {
            return;
        };
        let Some(sibling) = parent
            .children
            .get(if down { i + 1 } else { i.wrapping_sub(1) })
        else {
            return;
        };
        self.report(self.move_node(
            key,
            &sibling.key,
            if down {
                DesignPosition::After
            } else {
                DesignPosition::Before
            },
        ));
    }
}

fn contain(e: &mut Element, testing: bool) {
    e.overlay = false;
    e.modal = false;
    e.autofocus = false;
    if !testing {
        e.handlers.clear();
        e.clickable = false;
        e.semantics = None;
        e.tooltip = None;
        e.ignore_pointer = true;
        e.disabled = false;
        e.editable = false;
        e.focusable = false;
        e.drag = Default::default();
    }
    for child in &mut e.children {
        contain(child, testing);
    }
}
