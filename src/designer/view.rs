use super::{DesignPosition, Designer, TOKENS, tree};
use crate::{Result, components::contextmenu::popup, editor::Mode, prelude::*};
use anyhow::Context;
use serde_json::Value;
use std::collections::BTreeSet;

const PALETTE: [(&str, &str); 12] = [
    ("text", "Text"),
    ("button", "Button"),
    ("input", "Text input"),
    ("switch", "Switch"),
    ("checkbox", "Checkbox"),
    ("slider", "Slider"),
    ("row", "Row"),
    ("col", "Column"),
    ("div", "Container"),
    ("grid", "Grid"),
    ("spacer", "Spacer"),
    ("markdown", "Markdown"),
];
fn example(kind: &str) -> ViewNode {
    let node = ViewNode::new(kind);
    match kind {
        "text" => node.prop("value", "New text"),
        "button" => node.prop("value", "Continue"),
        "input" => node.prop("placeholder", "Type here"),
        "slider" => node.prop("value", 50),
        "markdown" => node.prop("source", "**New paragraph**"),
        "row" | "col" | "div" | "grid" => node
            .style("min-height", "56px")
            .style("padding", "12px")
            .style("gap", "8px")
            .style("background", "$surface_alt")
            .style("border-radius", "8px"),
        _ => node,
    }
}

fn caption(title: &str, t: Theme) -> Element {
    text(title.to_owned())
        .weight(650)
        .text_size(12.)
        .text_color(t.fg_muted)
        .ellipsis()
        .shrink(0.)
}
fn tool(label: &str, t: Theme, selected: bool) -> Element {
    row![
        text(label.to_owned())
            .text_size(12.)
            .weight(600)
            .text_color(if selected { t.primary_fg } else { t.fg })
            .ellipsis()
    ]
    .tag("button")
    .label(label)
    .fit_width()
    .h(30.)
    .shrink(0.)
    .px(10.)
    .rounded(7.)
    .center()
    .bg(if selected { t.primary } else { t.surface_alt })
    .hover_bg(if selected {
        t.primary.mix(t.fg, 0.1)
    } else {
        t.border
    })
}
fn line_editor(value: Signal<String>, placeholder: &str) -> Element {
    let mut editor = Editor::new(value, Mode::SingleLine).placeholder(placeholder);
    editor.props = Props::new()
        .set("size", 12.5)
        .set("padding_x", 8.)
        .set("height", 32.)
        .set("radius", 6.);
    editor.element()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Layers,
    Properties,
    Theme,
    Source,
    Canvas,
}
impl Designer {
    pub(super) fn key(&self, part: &str, id: &str) -> String {
        format!("design/{}/{part}/{id}", self.0.key)
    }
    /// The combined editor collapses to a single pane on narrow displays.
    pub fn element(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let mode = ui.signal(self.key("ui", "pane"), Pane::Layers);
        let small = ui.signal(self.key("ui", "narrow"), ui.size.x < 560.);
        let narrow = small.get();
        let selected = mode.get();
        let mut toolbar = row()
            .gap(5.)
            .px(10.)
            .h(46.)
            .items_center()
            .scroll_x()
            .shrink(0.);
        let panes = [
            (Pane::Canvas, "Canvas"),
            (Pane::Layers, "Layers"),
            (Pane::Properties, "Inspect"),
            (Pane::Theme, "Theme"),
            (Pane::Source, "JSON"),
        ];
        if narrow {
            let pick = mode.clone();
            let label = panes.iter().find(|p| p.0 == selected).unwrap().1;
            toolbar = toolbar.px(5.).gap(3.).child(
                tool(&format!("{label} ▾"), t, true)
                    .px(6.)
                    .key(self.key("pane", "choose"))
                    .on_click(move |ctx| {
                        let pick = pick.clone();
                        let items = panes.map(|(_, name)| MenuItem::new(name)).into();
                        popup(
                            ctx,
                            vec2(ctx.bounds.x, ctx.bounds.bottom()),
                            156.,
                            items,
                            move |_, i| pick.set(panes[i].0),
                        );
                    }),
            );
        } else {
            for (pane, title) in panes.into_iter().skip(1) {
                let pick = mode.clone();
                toolbar = toolbar.child(
                    tool(
                        title,
                        t,
                        selected == pane || pane == Pane::Layers && selected == Pane::Canvas,
                    )
                    .key(self.key("pane", title))
                    .on_click(move |_| pick.set(pane)),
                );
            }
        }
        let test = self.clone();
        let test_mode = mode.clone();
        let undo = self.clone();
        let redo = self.clone();
        let active = self.is_testing();
        toolbar = toolbar
            .child(spacer())
            .child(
                tool("Undo", t, false)
                    .disabled(!self.can_undo())
                    .key(self.key("tool", "undo"))
                    .on_click(move |_| {
                        undo.undo();
                    }),
            )
            .child(
                tool("Redo", t, false)
                    .disabled(!self.can_redo())
                    .key(self.key("tool", "redo"))
                    .on_click(move |_| {
                        redo.redo();
                    }),
            )
            .child(
                tool(if active { "Stop" } else { "Test" }, t, active)
                    .key(self.key("tool", "test"))
                    .on_click(move |_| {
                        if !active && (narrow || selected == Pane::Source) {
                            test_mode.set(Pane::Canvas);
                        }
                        test.set_testing(!active);
                    }),
            );
        if narrow {
            for button in &mut toolbar.children {
                if button.label.is_some() {
                    *button = std::mem::take(button).px(6.);
                }
            }
        }
        let side = match selected {
            Pane::Layers => self.outline(ui),
            Pane::Properties => self.inspector(ui),
            Pane::Theme => self.theme_editor(ui),
            Pane::Source => self.source(ui),
            Pane::Canvas if !narrow => self.outline(ui),
            Pane::Canvas => self.preview(ui),
        };
        let body = if narrow || selected == Pane::Source {
            div().flex_1().clip().child(side)
        } else {
            row![
                div().w(265.).shrink(0.).clip().bg(t.surface).child(side),
                div().w(1.).bg(t.border),
                div().flex_1().p(14.).clip().bg(t.surface_alt).child(
                    div()
                        .size_full()
                        .rounded(9.)
                        .clip()
                        .border(1., t.border)
                        .child(self.preview(ui))
                )
            ]
            .flex_1()
            .clip()
        };
        let mut root = col![toolbar, div().h(1.).bg(t.border).shrink(0.), body]
            .size_full()
            .clip()
            .bg(t.surface)
            .key(self.key("ui", "designer"))
            .on_layout(move |r| small.set(r.w < 560.));
        if let Some(error) = self.error() {
            root = root.child(
                text(error)
                    .p(8.)
                    .text_size(12.)
                    .text_color(t.danger)
                    .shrink(0.)
                    .ellipsis(),
            )
        }
        root
    }

    fn add_menu(&self, ctx: &mut EventCtx<'_>) {
        let design = self.clone();
        let current = self.0.current.get();
        let key = current.selection;
        let container =
            tree::find(&current.project.document.root, &key).is_some_and(tree::is_container);
        let position = if container {
            DesignPosition::Inside
        } else {
            DesignPosition::After
        };
        let at = vec2(ctx.bounds.x, ctx.bounds.bottom() + 3.);
        popup(
            ctx,
            at,
            190.,
            PALETTE
                .iter()
                .map(|(_, label)| MenuItem::new(*label))
                .collect(),
            move |_, i| {
                if let Some((kind, _)) = PALETTE.get(i) {
                    design.report(design.insert(&key, position, example(kind)));
                }
            },
        )
    }
    pub fn outline(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let snapshot = self.0.current.get();
        let can_remove = snapshot.project.document.root.key != snapshot.selection;
        let add = self.clone();
        let duplicate = self.clone();
        let remove = self.clone();
        let tools = row![
            tool("+ Add", t, true)
                .key(self.key("tool", "add"))
                .on_click(move |ctx| add.add_menu(ctx)),
            tool("Duplicate", t, false)
                .key(self.key("tool", "duplicate"))
                .disabled(!can_remove)
                .on_click(move |_| duplicate.report(duplicate.duplicate(&duplicate.selection()))),
            tool("Delete", t, false)
                .key(self.key("tool", "remove"))
                .disabled(!can_remove)
                .on_click(move |_| remove.report(remove.remove(&remove.selection())))
        ]
        .h(42.)
        .shrink(0.)
        .gap(5.)
        .items_center()
        .scroll_x();
        let mut rows = Vec::new();
        self.layer(&mut rows, &snapshot.project.document.root, 0, t);
        col![
            tools,
            col().gap(3.).flex_1().scroll_y().children(rows),
            text("Drag to reorder or drop on a container to nest.")
                .text_size(11.5)
                .text_color(t.fg_muted)
                .shrink(0.)
        ]
        .size_full()
        .p(10.)
        .gap(7.)
    }
    fn layer(&self, rows: &mut Vec<Element>, node: &ViewNode, depth: usize, t: Theme) {
        let active = self.selection() == node.key;
        let bg = if active {
            t.surface.mix(t.primary, 0.18)
        } else {
            t.surface
        };
        let row = row![
            div()
                .size(7., 7.)
                .rounded(if tree::is_container(node) { 1. } else { 4. })
                .bg(if active { t.primary } else { t.fg_muted }),
            text(node.key.clone())
                .weight(if active { 650 } else { 500 })
                .text_size(12.5)
                .ellipsis()
                .flex_1(),
            text(node.kind.clone())
                .text_size(11.)
                .text_color(t.fg_muted)
                .ellipsis()
                .max_w(84.)
        ]
        .key(self.outline_key(&node.key))
        .items_center()
        .shrink(0.)
        .h(32.)
        .gap(7.)
        .pl(9. + depth.min(7) as f32 * 11.)
        .pr(8.)
        .rounded(6.)
        .bg(bg)
        .hover_bg(bg.mix(t.fg, 0.08))
        .paint_above(move |p| {
            if p.interaction.drop_target {
                p.canvas
                    .box_style(p.bounds, [6.; 4], t.primary.opacity(0.13), t.primary, 1.5);
            }
        });
        rows.push(self.selectable(row, node, depth == 0));
        for c in &node.children {
            self.layer(rows, c, depth + 1, t)
        }
    }

    /// All eleven tokens are editable, including alpha. Changes affect only
    /// the document preview unless the app adopts the exported theme.
    pub fn theme_editor(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let theme = self.theme();
        let token = self.0.theme_token.get();
        let color = theme.color(token).unwrap();
        let state_key = self.key("picker", token);
        let picker = ui
            .state
            .get_or_init(&state_key, || {
                ColorPicker::new(Signal::new(color))
                    .with_alpha()
                    .compact()
                    .named(&state_key)
            })
            .peek();
        picker.value.set(color);
        let edit = self.clone();
        let dark = self.clone();
        let light = self.clone();
        let root = col![
            row![
                caption("Theme", t).flex_1(),
                tool("Dark", t, false)
                    .key(self.key("preset", "dark"))
                    .on_click(move |_| dark.report(dark.set_theme(Theme::dark()))),
                tool("Light", t, false)
                    .key(self.key("preset", "light"))
                    .on_click(move |_| light.report(light.set_theme(Theme::light())))
            ]
            .gap(6.)
            .shrink(0.)
            .items_center(),
            row().gap(6.).wrap().shrink(0.).children(TOKENS.map(|name| {
                let choose = self.0.theme_token.clone();
                let fill = theme.color(name).unwrap();
                div()
                    .size(30., 30.)
                    .shrink(0.)
                    .p(3.)
                    .rounded(8.)
                    .key(self.key("swatch", name))
                    .label(name)
                    .tooltip(name, 0.25)
                    .border(
                        if name == token { 2. } else { 1. },
                        if name == token { t.primary } else { t.border },
                    )
                    .child(div().size_full().bg(fill).rounded(4.))
                    .role(Role::Button)
                    .on_click(move |_| choose.set(name))
            })),
            row![
                caption(token, t).flex_1(),
                text(format!("{}  {:.0}%", color.hex(), 100. * color.alpha())).text_size(12.)
            ]
            .items_center()
            .shrink(0.),
            picker
                .element(t)
                .full_width()
                .shrink(0.)
                .on_change(move |ctx, c| {
                    if let Change::Color(value) = c {
                        edit.report(edit.update_color(token, *value, Some(ctx.time)));
                    }
                })
        ];
        root.size_full().p(12.).scroll_y().gap(12.)
    }

    /// Use the registry for component property types and defaults. Existing
    /// bindings and complex properties can also be edited as JSON.
    pub fn inspector(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let current = self.0.current.get();
        let node = tree::find(&current.project.document.root, &current.selection).unwrap();
        let id = node.key.clone();
        let mut panel = col()
            .size_full()
            .p(12.)
            .gap(8.)
            .scroll_y()
            .child(caption(&format!("{}  /  {}", node.kind, id), t))
            .child(self.field(ui, &id, Field::Key, node.key.clone()));
        let mut props: Vec<_> = node.props.keys().cloned().collect();
        let manifest = ui.components.manifest(&node.kind);
        if let Some(m) = manifest {
            for name in [
                "value",
                "checked",
                "placeholder",
                "size",
                "min",
                "max",
                "step",
                "disabled",
            ] {
                if m.props.contains_key(name) && !node.props.contains_key(name) {
                    props.push(name.to_owned())
                }
            }
            let options = m
                .props
                .iter()
                .filter(|(name, _)| !props.contains(name) && name.as_str() != "key")
                .map(|(k, v)| (k.clone(), v.default.clone()))
                .collect::<Vec<_>>();
            let design = self.clone();
            let target = id.clone();
            let head = row![
                caption("Properties", t).flex_1(),
                tool("+ Property", t, false)
                    .disabled(options.is_empty())
                    .on_click(move |ctx| {
                        let design = design.clone();
                        let target = target.clone();
                        let options = options.clone();
                        popup(
                            ctx,
                            vec2(ctx.bounds.x, ctx.bounds.bottom()),
                            210.,
                            options.iter().map(|(k, _)| MenuItem::new(k)).collect(),
                            move |_, i| {
                                if let Some((k, v)) = options.get(i) {
                                    design.report(design.set_property(&target, k, Some(v.clone())));
                                }
                            },
                        );
                    })
            ]
            .items_center()
            .shrink(0.);
            panel = panel.child(head);
        }
        for name in props {
            let Some(value) = node
                .props
                .get(&name)
                .or_else(|| manifest?.props.get(&name).map(|p| &p.default))
            else {
                continue;
            };
            if let Some(flag) = value.as_bool() {
                let target = id.clone();
                let design = self.clone();
                panel = panel.child(
                    row![
                        caption(&name, t).flex_1(),
                        switch(Signal::new(flag))
                            .key(self.key("property", &format!("{name}/{id}")))
                            .label(&name)
                            .on_change(move |_, v| if let Change::Bool(flag) = v {
                                design.report(design.set_property(
                                    &target,
                                    &name,
                                    Some(Value::Bool(*flag)),
                                ))
                            })
                    ]
                    .items_center()
                    .h(32.)
                    .shrink(0.),
                );
            } else {
                let source = value
                    .as_str()
                    .map_or_else(|| value.to_string(), String::from);
                panel = panel.child(self.field(
                    ui,
                    &id,
                    Field::Property(name, value.is_string()),
                    source,
                ));
            }
        }
        panel = panel.child(caption("Layout and appearance", t));
        let mut names = BTreeSet::from([
            "width",
            "height",
            "padding",
            "gap",
            "background",
            "border-radius",
            "color",
        ]);
        names.extend(node.style.keys().map(String::as_str));
        for name in names {
            let source = node.style.get(name).cloned().unwrap_or_default();
            panel = panel.child(self.field(ui, &id, Field::Style(name.into()), source));
        }
        panel.child(
            text("Press Enter or leave a field to apply. Clear a style to remove it.")
                .text_size(11.5)
                .text_color(t.fg_muted)
                .shrink(0.),
        )
    }
    fn field(&self, ui: &Ui, id: &str, field: Field, source: String) -> Element {
        let (name, section) = match &field {
            Field::Key => ("key", "node"),
            Field::Property(key, ..) => (key.as_str(), "property"),
            Field::Style(key) => (key.as_str(), "style"),
        };
        let key = self.key(section, &format!("{name}/{id}"));
        let value = draft(ui, &key, &source);
        let label = caption(name, ui.theme()).w(86.).tooltip(name, 0.4);
        let designer = self.clone();
        let target = id.to_owned();
        let input = line_editor(value.clone(), "Auto")
            .key(key)
            .label(name)
            .min_w(0.)
            .flex_1()
            .on_event(move |ctx, event| {
                if matches!(event, Event::KeyDown(Key::Escape)) {
                    value.set(source.clone());
                    designer.0.error.set(None);
                    ctx.blur();
                    ctx.stop();
                } else if matches!(event, Event::Blur | Event::Submit(_)) && value.peek() != source
                {
                    let result = field.apply(&designer, &target, &value.peek());
                    if result.is_err() && matches!(event, Event::Blur) {
                        value.set(source.clone())
                    }
                    designer.report(result);
                    ctx.stop();
                }
            });
        row![label, input].h(34.).shrink(0.).items_center().gap(7.)
    }
    /// A source view for actions, state, binding expressions, and styles that
    /// have no dedicated field. Applying malformed JSON leaves the view intact.
    pub fn source(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let key = self.key("ui", "source");
        let source = self.document().to_json().unwrap_or_default();
        let value = draft(ui, &key, &source);
        let save = value.clone();
        let reset = value.clone();
        let design = self.clone();
        let actions = row![
            caption("View source", t).flex_1(),
            tool("Revert", t, false)
                .key(self.key("tool", "revert"))
                .on_click(move |_| reset.set(source.clone())),
            tool("Apply", t, true)
                .key(self.key("tool", "apply"))
                .on_click(move |_| {
                    design.report(Document::parse(&save.peek()).and_then(|document| {
                        design.apply(super::Design {
                            document,
                            theme: design.theme(),
                        })
                    }));
                })
        ]
        .items_center()
        .shrink(0.)
        .gap(6.);
        col![
            actions,
            code_editor(value, "json")
                .key(key)
                .label("View source")
                .flex_1()
        ]
        .size_full()
        .gap(8.)
        .p(10.)
    }
}

enum Field {
    Key,
    Property(String, bool),
    Style(String),
}
impl Field {
    fn apply(&self, d: &Designer, id: &str, s: &str) -> Result<()> {
        match self {
            Self::Key => d.rename(id, s),
            Self::Style(name) => d.set_style(
                id,
                name,
                (!s.trim().is_empty()).then(|| s.trim().to_owned()),
            ),
            Self::Property(name, is_text) => {
                let value = if *is_text {
                    Some(Value::String(s.into()))
                } else if s.is_empty() {
                    None
                } else {
                    Some(serde_json::from_str(s).with_context(|| format!("invalid {name} value"))?)
                };
                d.set_property(id, name, value)
            }
        }
    }
}
fn draft(ui: &Ui, key: &str, source: &str) -> Signal<String> {
    let state = ui
        .state
        .get_or_init(key, || (source.to_owned(), Signal::new(source.to_owned())));
    let (last, value) = state.peek();
    if last != source {
        value.set(source.to_owned());
        state.replace((source.to_owned(), value.clone()));
    }
    value
}
