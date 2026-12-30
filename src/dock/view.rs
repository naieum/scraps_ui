use super::*;
use crate::components::contextmenu::popup;
use crate::prelude::*;

fn drop_zone(rect: Rect, point: Vec2) -> (DockPosition, Rect) {
    use DockPosition::*;
    let x = point.x / rect.w.max(1.);
    let y = point.y / rect.h.max(1.);
    let (d, side) = [(x, Left), (1. - x, Right), (y, Top), (1. - y, Bottom)]
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    if d >= 0.24 {
        return (Center, rect);
    }
    let r = match side {
        Left => Rect::size(rect.w / 2., rect.h),
        Right => Rect::new(rect.w / 2., 0., rect.w / 2., rect.h),
        Top => Rect::size(rect.w, rect.h / 2.),
        Bottom => Rect::new(0., rect.h / 2., rect.w, rect.h / 2.),
        _ => rect,
    };
    (side, r)
}

fn action(title: &str, label: &str, theme: Theme) -> Element {
    div()
        .size(30., 28.)
        .shrink(0.)
        .rounded(6.)
        .hover_bg(theme.border)
        .label(label)
        .tooltip(label, 0.5)
        .center()
        .child(
            text(title.to_owned())
                .weight(600)
                .text_size(15.)
                .text_color(theme.fg_muted),
        )
}

impl DockArea {
    fn group_key(&self) -> String {
        format!("dock/{}", self.key())
    }

    pub(super) fn view(&self, ui: &Ui, layout: &DockLayout, render: &Factory) -> Element {
        let body = if let Some(root) = &layout.root {
            self.branch(ui, root, "", render)
        } else {
            let t = ui.theme();
            let dock = self.clone();
            let id = self.panels()[0].0.clone();
            let floating = !layout.floating.is_empty();
            col![
                text(if floating {
                    "Panels are in separate windows"
                } else {
                    "All panels are hidden"
                })
                .text_color(t.fg_muted)
                .text_align(TextAlign::Center),
                primary(
                    if floating {
                        "Dock all"
                    } else {
                        "Show first panel"
                    },
                    t
                )
                .on_click(move |_| if floating {
                    dock.dock_all()
                } else {
                    let _ = dock.show(&id);
                })
            ]
            .p(10.)
            .gap(16.)
            .center()
            .size_full()
            .bg(t.bg)
        };
        div()
            .size_full()
            .key(self.group_key())
            .tag("dock")
            .clip()
            .child(body)
    }

    fn branch(&self, ui: &Ui, node: &DockNode, path: &str, render: &Factory) -> Element {
        match node {
            DockNode::Tabs { tabs, active } => self.group_view(ui, path, tabs, active, render),
            DockNode::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (axis, root) = match axis {
                    DockSplit::Vertical => (Axis::Vertical, col()),
                    DockSplit::Horizontal => (Axis::Horizontal, row()),
                };
                let a = self.branch(ui, first, &format!("{path}0"), render);
                let b = self.branch(ui, second, &format!("{path}1"), render);
                let dock = self.clone();
                let index = path.to_owned();
                let handle = splitter(axis, Signal::new(*ratio))
                    .key(format!("{}/split/{path}", self.group_key()))
                    .label("Resize panels")
                    .on_change(move |_, change| {
                        if let Change::Number(v) = change
                            && *v > 0.
                            && *v < 1.
                        {
                            let mut layout = dock.0.layout.peek();
                            if let Some(DockNode::Split { ratio, .. }) =
                                layout.root.as_mut().and_then(|r| r.at_path(&index))
                            {
                                *ratio = *v;
                                dock.0.layout.set(layout);
                            }
                        }
                    });
                root.size_full().clip().child(a).child(handle).child(b)
            }
        }
    }

    fn group_view(
        &self,
        ui: &Ui,
        path: &str,
        tabs: &[String],
        active: &str,
        render: &Factory,
    ) -> Element {
        let t = ui.theme();
        let dock = self.clone();
        let id = active.to_owned();
        let options = action("⋯", "Panel options", t)
            .key(format!("{}/options/{path}", self.group_key()))
            .on_click(move |ctx| dock.options(ctx, &id, vec2(ctx.bounds.x, ctx.bounds.bottom())));
        let bar = row()
            .items_center()
            .h(38.)
            .shrink(0.)
            .pr(4.)
            .gap(4.)
            .bg(t.surface_alt)
            .child(
                row()
                    .tag("tab_list")
                    .items_center()
                    .flex_1()
                    .full_height()
                    .scroll_x()
                    .children(tabs.iter().map(|key| self.tab(t, key, key == active))),
            )
            .child(options);
        let dock = self.clone();
        let id = active.to_owned();
        let body = div()
            .tag("tab_panel")
            .label(self.title(active).unwrap_or(active))
            .key(format!("{}/body/{path}", self.group_key()))
            .flex_1()
            .clip()
            .drop_target(self.group_key())
            .on_event(move |ctx, event| {
                if let Event::Drop(drop) = event
                    && drop.group == dock.group_key()
                {
                    let (pos, _) = drop_zone(ctx.rect, ctx.local);
                    let target = dock.target(&drop.key, &id);
                    if let Some(target) = target {
                        let _ = dock.place(&drop.key, &target, pos, 0.5);
                    }
                    ctx.stop();
                }
            })
            .paint_above(|p| {
                if p.interaction.drop_target {
                    let (_, r) = drop_zone(p.bounds, p.interaction.pointer);
                    p.canvas
                        .rect(r.inset(3.), 6., p.theme.primary.opacity(0.18));
                    p.canvas.stroke_rect(r.inset(3.), 6., 2., p.theme.primary);
                }
            })
            .child(
                div()
                    .key(format!("{}/panel/{active}", self.group_key()))
                    .size_full()
                    .clip()
                    .child(render(ui, active)),
            );
        col![bar, body]
            .size_full()
            .bg(t.surface)
            .rounded(9.)
            .clip()
            .border(1., t.border)
    }

    // Dropping the active tab on an edge of its own multi-tab group splits
    // it away from the remaining tabs, even though the target tab is moving.
    fn target(&self, source: &str, active: &str) -> Option<String> {
        if source != active {
            return Some(active.to_owned());
        }
        let layout = self.0.layout.peek();
        layout
            .group(active)?
            .0
            .iter()
            .find(|k| *k != source)
            .cloned()
    }

    fn tab(&self, t: Theme, id: &str, active: bool) -> Element {
        let label = self.title(id).unwrap_or(id);
        let dock = self.clone();
        let key = id.to_owned();
        row()
            .key(self.tab_key(id))
            .tag("tab")
            .reveal_in_parent(active)
            .accessible(move |a| a.node.set_selected(active))
            .focusable()
            .shrink(0.)
            .h(38.)
            .px(14.)
            .items_center()
            .max_w(220.)
            .label(label)
            .bg(if active { t.surface } else { t.surface_alt })
            .hover_bg(t.surface)
            .draggable(id, self.group_key())
            .drop_target(self.group_key())
            .child(
                text(label.to_owned())
                    .ellipsis()
                    .text_size(13.)
                    .weight(if active { 600 } else { 500 })
                    .text_color(if active { t.fg } else { t.fg_muted }),
            )
            .paint_above(move |p| {
                let r = p.bounds;
                if active {
                    p.canvas
                        .rect(Rect::new(0., 0., r.w, 2.), 0., p.theme.primary)
                }
                if p.interaction.drop_target {
                    let x = if p.interaction.pointer.x > r.w * 0.5 {
                        r.w - 3.
                    } else {
                        0.
                    };
                    p.canvas
                        .rect(Rect::new(x, 0., 3., r.h), 1., p.theme.primary);
                }
            })
            .on_event(move |ctx, e| {
                match e {
                    Event::Click => {
                        let _ = dock.show(&key);
                    }
                    Event::DoubleClick => {
                        let _ = dock.detach(&key);
                    }
                    Event::Down(Button::Middle) => {
                        let _ = dock.hide(&key);
                    }
                    Event::ContextMenu => dock.options(ctx, &key, ctx.pointer),
                    Event::DragEnd
                        if !ctx.interaction.inside
                            || !Rect::size(ctx.window.x, ctx.window.y).contains(ctx.pointer) =>
                    {
                        let _ = dock.detach(&key);
                    }
                    Event::Drop(drop) if drop.group == dock.group_key() => {
                        let pos = if ctx.local.x < ctx.rect.w * 0.5 {
                            DockPosition::Before
                        } else {
                            DockPosition::After
                        };
                        let _ = dock.place(&drop.key, &key, pos, 0.5);
                    }
                    Event::KeyDown(Key::Left | Key::Right | Key::Home | Key::End) => {
                        let state = dock.0.layout.peek();
                        let Some((tabs, _)) = state.group(&key) else {
                            return;
                        };
                        let i = tabs.iter().position(|id| id == &key).unwrap();
                        let j = match e {
                            Event::KeyDown(Key::Home) => 0,
                            Event::KeyDown(Key::End) => tabs.len() - 1,
                            Event::KeyDown(Key::Left) => (i + tabs.len() - 1) % tabs.len(),
                            _ => (i + 1) % tabs.len(),
                        };
                        let next = &tabs[j];
                        if ctx.modifiers.shift && i != j {
                            let pos = if j < i {
                                DockPosition::Before
                            } else {
                                DockPosition::After
                            };
                            let _ = dock.place(&key, next, pos, 0.5);
                            ctx.reveal(dock.tab_key(&key));
                        } else {
                            let _ = dock.show(next);
                            ctx.focus(dock.tab_key(next));
                            ctx.reveal(dock.tab_key(next));
                        }
                    }
                    Event::KeyDown(Key::Down | Key::F(10)) => {
                        dock.options(ctx, &key, vec2(ctx.bounds.x, ctx.bounds.bottom()))
                    }
                    _ => return,
                }
                ctx.stop();
            })
    }

    fn options(&self, ctx: &mut EventCtx<'_>, id: &str, at: Vec2) {
        let dock = self.clone();
        let source = id.to_owned();
        let state = self.0.layout.peek();
        let target = self.target(id, id);
        let disabled = target.is_none();
        let mut items = vec![
            MenuItem::new("Split right").disabled(disabled),
            MenuItem::new("Split below").disabled(disabled),
            MenuItem::new("Detach window"),
            MenuItem::new("Hide panel"),
            MenuItem::new("Dock all").disabled(state.floating.is_empty()),
            MenuItem::separator(),
        ];
        let attach = self
            .panels()
            .iter()
            .filter(|(k, _)| {
                state.group(k).is_some()
                    && state.group(id).is_none_or(|(tabs, _)| !tabs.contains(k))
            })
            .map(|p| p.0.clone())
            .collect::<Vec<_>>();
        items.extend(
            attach
                .iter()
                .map(|k| MenuItem::new(format!("Move next to {}", self.title(k).unwrap_or(k)))),
        );
        let first = items.len();
        items.extend(self.panels().iter().map(|(k, title)| {
            let mut item = MenuItem::new(title);
            item.selected = k == id;
            item
        }));
        popup(ctx, at, 230., items, move |_, index| {
            let _ = match index {
                0 | 1 => {
                    if let Some(key) = &target {
                        dock.place(
                            &source,
                            key,
                            if index == 0 {
                                DockPosition::Right
                            } else {
                                DockPosition::Bottom
                            },
                            0.5,
                        )
                    } else {
                        Ok(())
                    }
                }
                2 => dock.detach(&source),
                3 => dock.hide(&source),
                4 => {
                    dock.dock_all();
                    Ok(())
                }
                5 => Ok(()),
                i if i < first => dock.place(&source, &attach[i - 6], DockPosition::After, 0.5),
                i => dock.show(&dock.panels()[i - first].0),
            };
        });
    }

    pub(super) fn floating_view(&self, ui: &Ui, id: &str, child: Element) -> Element {
        let dock = self.clone();
        let t = ui.theme();
        let title = self.title(id).unwrap_or(id).to_owned();
        let id = id.to_owned();
        let tool = primary("Dock", t)
            .key(format!("{}/return/{id}", self.group_key()))
            .on_click(move |_| {
                let _ = dock.dock(&id);
            });
        #[cfg(feature = "desktop")]
        let can_dock = self
            .0
            .native
            .owner
            .borrow()
            .as_ref()
            .is_none_or(crate::WindowHandle::is_open);
        #[cfg(not(feature = "desktop"))]
        let can_dock = true;
        col![
            row![
                text(title).weight(600).text_size(13.).ellipsis().flex_1(),
                tool.disabled(!can_dock)
            ]
            .gap(10.)
            .px(14.)
            .items_center()
            .h(48.)
            .shrink(0.)
            .bg(t.surface_alt),
            div().flex_1().clip().child(child)
        ]
        .size_full()
        .bg(t.surface)
    }
}
