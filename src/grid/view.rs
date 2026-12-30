use super::*;
use crate::prelude::*;
use accesskit::{Action, SortDirection};

const HEIGHT: f32 = 36.;
const HEADER: f32 = 38.;

impl DataGrid {
    pub fn cell_key(&self, row: &str, column: usize) -> String {
        format!("{}/cell/{column}/{row}", self.key())
    }
    pub fn body_key(&self) -> String {
        format!("{}/rows", self.key())
    }
    pub fn editor_key(&self) -> String {
        format!("{}/edit", self.key())
    }
    pub fn header_key(&self, column: usize) -> String {
        format!("{}/column/{column}", self.key())
    }

    /// Build a scrollable grid with fixed headers. Only visible rows and a
    /// small prefetch margin create elements and accessibility nodes.
    pub fn element(&self, ui: &Ui) -> Element {
        let theme = ui.theme();
        self.read(|model| {
            let width = model.columns.iter().map(|c| c.width).sum::<f32>();
            let n = model.visible.len();
            let count = model.columns.len();
            let tree = model.tree;
            let header = row()
                .h(HEADER)
                .shrink(0.)
                .bg(theme.surface_alt)
                .role(Role::Row)
                .children((0..count).map(|column| self.header(model, column, theme)));
            let grid = self.clone();
            let prefix = format!("{}/row/", self.key());
            let locator = self.clone();
            let body = VirtualColumn::new(self.body_key(), n, HEIGHT)
                .overscan(HEIGHT * 3.)
                .locate(move |key| {
                    let id = key.strip_prefix(&prefix)?;
                    locator.read(|m| m.position[*m.ids.get(id)?])
                })
                .element(ui, |pos| self.row(model, pos, theme))
                .focusable()
                .focus_ring(false)
                .flex_1()
                .on_event(move |ctx, e| grid.body_event(ctx, e));
            let active = model.cursor.and_then(|(i, col)| {
                let row = &model.rows[i].id;
                let key = format!("{}/row/{row}", self.key());
                body.children
                    .iter()
                    .any(|e| e.key.as_ref() == Some(&key))
                    .then(|| crate::runtime::access_id(&self.cell_key(row, col)))
            });
            let body = body.accessible(move |a| {
                if let Some(id) = active {
                    a.node.set_active_descendant(id)
                }
            });
            let grid = self.clone();
            let scroll = col()
                .key(format!("{}/scroll", self.key()))
                .flex_1()
                .scroll_x()
                .child(
                    col![header, body]
                        .w(width)
                        .min_w(pct(100.))
                        .full_height()
                        .shrink(0.),
                )
                .on_event(move |ctx, e| {
                    if let Event::Change(Change::Index(col)) = e {
                        grid.read(|m| {
                            if *col >= m.columns.len() {
                                return;
                            }
                            let pinned = m.pin_width();
                            let frozen = if pinned + 64. < ctx.content.w {
                                pinned
                            } else {
                                0.
                            };
                            let x = m.columns.iter().take(*col).map(|c| c.width).sum::<f32>();
                            if x < frozen {
                                return;
                            }
                            let end = x + m.columns[*col].width;
                            let now = ctx.interaction.scroll.x;
                            let next = if x - frozen < now {
                                x - frozen
                            } else if end > now + ctx.content.w {
                                (end - ctx.content.w).min(x - frozen)
                            } else {
                                now
                            };
                            ctx.scroll_to(vec2(next, 0.));
                        });
                        ctx.stop();
                    }
                });
            let mut root = col()
                .key(self.key())
                .tag("data_grid")
                .size_full()
                .bg(theme.surface)
                .clip()
                .role(if tree { Role::TreeGrid } else { Role::Grid })
                .accessible(move |a| {
                    a.node.set_row_count(n + 1);
                    a.node.set_column_count(count);
                    a.node.set_multiselectable();
                })
                .child(scroll);
            if n == 0 {
                root = root.child(
                    div()
                        .absolute()
                        .inset(0.)
                        .center()
                        .pointer_events(false)
                        .child(text("No rows").text_size(13.).text_color(theme.fg_muted)),
                )
            }
            if let Some(error) = model.edit.as_ref().and_then(|e| e.error.as_ref()) {
                root = root.child(
                    text(error.clone())
                        .key(format!("{}/error", self.key()))
                        .label(error)
                        .accessible(|a| a.node.set_live(accesskit::Live::Assertive))
                        .text_color(theme.danger)
                        .text_size(13.)
                        .py(5.)
                        .px(9.)
                        .role(Role::Alert),
                )
            }
            root
        })
    }

    fn header(&self, m: &Model, col: usize, t: Theme) -> Element {
        let spec = &m.columns[col];
        let sort = m.sort.filter(|(k, _)| *k == col).map(|(_, s)| s);
        let grid = self.clone();
        let label = row()
            .key(self.header_key(col))
            .flex_1()
            .full_height()
            .items_center()
            .pl(10.)
            .gap(6.)
            .label(&spec.title)
            .role(Role::ColumnHeader)
            .accessible(move |a| {
                a.node.set_column_index(col);
                if let Some(s) = sort {
                    a.node.set_sort_direction(if s == GridSort::Ascending {
                        SortDirection::Ascending
                    } else {
                        SortDirection::Descending
                    });
                }
            })
            .child(
                text(spec.title.clone())
                    .text_color(t.fg_muted)
                    .weight(600)
                    .text_size(12.)
                    .ellipsis()
                    .flex_1(),
            )
            .child_if(sort.is_some(), || {
                text(if sort == Some(GridSort::Ascending) {
                    "↑"
                } else {
                    "↓"
                })
                .text_color(t.primary)
                .text_size(14.)
            })
            .hover_bg(t.border)
            .on_click(move |_| match sort {
                None => {
                    let _ = grid.sort_by(col, GridSort::Ascending);
                }
                Some(GridSort::Ascending) => {
                    let _ = grid.sort_by(col, GridSort::Descending);
                }
                Some(GridSort::Descending) => grid.clear_sort(),
            });
        let width = spec.width;
        let grid = self.clone();
        let handle = div()
            .w(9.)
            .full_height()
            .shrink(0.)
            .cursor(Cursor::ResizeX)
            .focusable()
            .key(format!("{}/width/{col}", self.key()))
            .label(format!("Resize {}", spec.title))
            .role(Role::Splitter)
            .accessible(move |a| {
                a.node.set_numeric_value(width.into());
                a.node.set_min_numeric_value(64.);
                a.node.set_max_numeric_value(4096.);
                for act in [Action::Increment, Action::Decrement, Action::SetValue] {
                    a.node.add_action(act)
                }
            })
            .on_event(move |ctx, e| {
                let origin = ctx.state.signal("column/width", width);
                let next = match e {
                    Event::Down(Button::Primary) => {
                        origin.set(width);
                        return;
                    }
                    Event::Drag { total, .. } => origin.peek() + total.x,
                    Event::KeyDown(Key::Left) | Event::Access(AccessAction::Decrement) => {
                        width - 8.
                    }
                    Event::KeyDown(Key::Right) | Event::Access(AccessAction::Increment) => {
                        width + 8.
                    }
                    Event::Access(AccessAction::SetNumber(v)) => *v as f32,
                    _ => return,
                };
                let _ = grid.resize_column(col, next);
                ctx.stop();
            })
            .paint(|p| {
                let active = p.interaction.hovered || p.interaction.dragging;
                p.canvas.rect(
                    Rect::new(4., 8., if active { 2. } else { 1. }, p.bounds.h - 16.),
                    1.,
                    if active {
                        p.theme.primary
                    } else {
                        p.theme.fg_muted.opacity(0.32)
                    },
                );
            });
        m.pin(
            row![label, handle].shrink(0.).w(width).bg(t.surface_alt),
            col,
        )
    }

    fn row(&self, m: &Model, pos: usize, t: Theme) -> Element {
        let i = m.visible[pos];
        let line = &m.rows[i];
        let selected = m.selected.contains(&i);
        let even = pos.is_multiple_of(2);
        let bg = if selected {
            t.surface.mix(t.primary, 0.14)
        } else if even {
            t.surface
        } else {
            t.surface.mix(t.surface_alt, 0.38)
        };
        let level = line.depth;
        let tree = m.tree;
        let open = (!line.children.is_empty()).then(|| m.is_open(i));
        row()
            .key(format!("{}/row/{}", self.key(), line.id))
            .h(HEIGHT)
            .full_width()
            .bg(bg)
            .role(Role::Row)
            .accessible(move |a| {
                a.node.set_row_index(pos + 1);
                a.node.set_selected(selected);
                if tree {
                    a.node.set_level(level + 1);
                }
                if let Some(expanded) = open {
                    a.node.set_expanded(expanded)
                }
            })
            .children((0..m.columns.len()).map(|col| self.cell_view(m, i, col, bg, t)))
    }

    fn cell_view(&self, m: &Model, i: usize, col: usize, bg: Color, t: Theme) -> Element {
        let line = &m.rows[i];
        let spec = &m.columns[col];
        let active = m.cursor == Some((i, col));
        let label = &line.values[col];
        let open = (col == 0 && !line.children.is_empty()).then(|| m.is_open(i));
        let name = line.id.clone();
        let grid = self.clone();
        let editing = m.edit.as_ref().filter(|e| e.index == i && e.column == col);
        let is_edit = editing.is_some();
        let editable = spec.editable && !line.read_only;
        let mut cell = row()
            .key(self.cell_key(&line.id, col))
            .shrink(0.)
            .w(spec.width)
            .items_center()
            .bg(bg)
            .clip()
            .label(format!("{} {}", spec.title, label))
            .role(Role::GridCell)
            .accessible(move |a| {
                a.node.set_column_index(col);
                a.node.set_selected(active);
                a.node.add_action(Action::Click);
                if editable {
                    a.node.add_action(Action::SetValue)
                } else {
                    a.node.set_read_only()
                }
                if let Some(expanded) = open {
                    a.node.set_expanded(expanded);
                    a.node.add_action(if expanded {
                        Action::Collapse
                    } else {
                        Action::Expand
                    });
                }
            })
            .when(active, |e| e.border(1., t.primary))
            .hover_bg(bg.mix(t.fg, 0.05))
            .cursor(Cursor::Pointer)
            .on_event(move |ctx, event| {
                if is_edit && !matches!(event, Event::Access(_)) {
                    return;
                }
                match event {
                    Event::Click | Event::DoubleClick => {
                        grid.modify(|m| {
                            if let Some(&idx) = m.ids.get(&name) {
                                m.select(idx, col, ctx.modifiers.shift, ctx.modifiers.command())
                            }
                        });
                        if *event == Event::DoubleClick && editable {
                            if grid.start_edit(&name, col).is_ok() {
                                ctx.blur()
                            }
                        } else {
                            ctx.focus(grid.body_key());
                        }
                    }
                    Event::Access(AccessAction::SetValue(value)) if editable => {
                        if grid.set_cell(&name, col, value).is_err() {
                            return;
                        }
                    }
                    Event::Access(AccessAction::Expand(state)) if open.is_some() => {
                        let _ = grid.set_expanded(&name, *state);
                    }
                    _ => return,
                }
                ctx.stop();
            });
        if let Some(edit) = editing {
            cell = cell.child(self.edit_field(edit, &spec.title, t));
        } else {
            if col == 0 && m.tree {
                cell = cell.pl((line.depth as f32 * 18. + 4.).min((spec.width - 50.).max(0.)));
                if let Some(expanded) = open {
                    let name = line.id.clone();
                    let grid = self.clone();
                    cell = cell.child(
                        div()
                            .size(22., 30.)
                            .shrink(0.)
                            .center()
                            .cursor(Cursor::Pointer)
                            .key(format!("{}/toggle/{}", self.key(), line.id))
                            .on_event(move |ctx, event| {
                                if matches!(event, Event::Click | Event::DoubleClick) {
                                    if *event == Event::Click {
                                        let _ = grid.set_expanded(&name, !expanded);
                                    }
                                    ctx.stop();
                                }
                            })
                            .child(
                                text(if expanded { "▾" } else { "▸" })
                                    .text_color(t.fg_muted)
                                    .text_size(14.),
                            ),
                    );
                } else {
                    cell = cell.pl((line.depth as f32 * 18. + 26.).min((spec.width - 28.).max(0.)));
                }
            } else {
                cell = cell.pl(10.)
            }
            cell = cell.pr(10.).child(
                text(label.clone())
                    .text_size(13.)
                    .text_color(t.fg)
                    .ellipsis()
                    .flex_1()
                    .when(spec.numeric, |v| v.mono().text_align(TextAlign::Right)),
            );
        }
        m.pin(cell, col)
    }

    fn edit_field(&self, edit: &Editing, title: &str, t: Theme) -> Element {
        let grid = self.clone();
        let draft = edit.draft.clone();
        input(draft.clone(), "")
            .label(title)
            .key(self.editor_key())
            .h(HEIGHT - 2.)
            .flex_1()
            .autofocus()
            .when(edit.error.is_some(), |e| {
                let error = crate::runtime::access_id(&format!("{}/error", self.key()));
                e.border(1., t.danger).accessible(move |a| {
                    a.node.set_invalid(accesskit::Invalid::True);
                    a.node.set_error_message(error);
                })
            })
            .on_event(move |ctx, e| match e {
                Event::Focus => ctx.send(
                    ctx.key,
                    Event::Access(AccessAction::Select(crate::Selection {
                        anchor: 0,
                        caret: draft.peek().len(),
                    })),
                ),
                Event::KeyDown(Key::Escape) => {
                    grid.cancel_edit();
                    ctx.focus(grid.body_key());
                    ctx.stop();
                }
                Event::Submit(_) | Event::KeyDown(Key::Tab) => {
                    if grid.commit_edit().is_ok() {
                        ctx.focus(grid.body_key())
                    }
                    ctx.stop();
                }
                Event::Blur => {
                    let _ = grid.commit_edit();
                }
                _ => (),
            })
    }

    fn body_event(&self, ctx: &mut EventCtx<'_>, event: &Event) {
        let Event::KeyDown(key) = event else { return };
        if self.editing().is_some() {
            return;
        }
        match key {
            Key::Char(s) if ctx.modifiers.command() && s.eq_ignore_ascii_case("c") => {
                ctx.copy(self.selected_tsv());
            }
            Key::Char(s) if ctx.modifiers.command() && s.eq_ignore_ascii_case("a") => {
                self.modify(|m| {
                    m.selected.extend(&m.visible);
                    if let Some(&i) = m.visible.first() {
                        m.cursor = Some((i, 0));
                        m.anchor = Some(i)
                    }
                });
            }
            Key::Enter | Key::F(2) => {
                if let Some(cell) = self.selected()
                    && self.start_edit(&cell.row, cell.column).is_ok()
                {
                    ctx.blur()
                }
            }
            Key::Left
            | Key::Right
            | Key::Up
            | Key::Down
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown => {
                let page = (ctx.content.h / HEIGHT).floor().max(1.) as usize;
                let Some((pos, col)) = self.modify(|m| m.navigate(key, ctx.modifiers, page)) else {
                    return;
                };
                let y = pos as f32 * HEIGHT;
                let scroll = ctx.interaction.scroll.y;
                if y < scroll || y + HEIGHT > scroll + ctx.content.h {
                    ctx.scroll_to(vec2(
                        0.,
                        if y < scroll {
                            y
                        } else {
                            y + HEIGHT - ctx.content.h
                        },
                    ));
                }
                ctx.send(
                    format!("{}/scroll", self.key()),
                    Event::Change(Change::Index(col)),
                );
            }
            _ => return,
        }
        ctx.stop();
    }
}

impl Model {
    fn pin_width(&self) -> f32 {
        self.columns.iter().take(self.frozen).map(|c| c.width).sum()
    }
    fn pin(&self, element: Element, col: usize) -> Element {
        if col >= self.frozen {
            return element;
        }
        let width = self.pin_width();
        element.z_index(1).motion(move |e, ctx| {
            if ctx.scroll_viewport.x > width + 64. {
                e.visual.transform =
                    glam::Mat4::from_translation(glam::vec3(ctx.scroll_offset.x, 0., 0.));
            }
        })
    }
    fn navigate(&mut self, key: &Key, mods: Modifiers, page: usize) -> Option<(usize, usize)> {
        let last = self.visible.len().checked_sub(1)?;
        let max_col = self.columns.len() - 1;
        let (i, mut col) = self.cursor.unwrap_or((self.visible[0], 0));
        let mut pos = self.position[i]?;
        if self.cursor.is_some() || matches!(key, Key::Home | Key::End) {
            match key {
                Key::Left if col == 0 && self.is_open(i) && self.filter.trim().is_empty() => {
                    self.expand(i, false)
                }
                Key::Left if col == 0 && self.rows[i].parent.is_some() => {
                    pos = self.position[self.rows[i].parent?]?
                }
                Key::Left => col = col.saturating_sub(1),
                Key::Right if col == 0 && !self.rows[i].children.is_empty() && !self.is_open(i) => {
                    self.expand(i, true)
                }
                Key::Right => col = (col + 1).min(max_col),
                Key::Up => pos = pos.saturating_sub(1),
                Key::Down => pos = (pos + 1).min(last),
                Key::PageUp => pos = pos.saturating_sub(page),
                Key::PageDown => pos = (pos + page).min(last),
                Key::Home => {
                    col = 0;
                    if mods.command() {
                        pos = 0;
                    }
                }
                Key::End => {
                    col = max_col;
                    if mods.command() {
                        pos = last;
                    }
                }
                _ => return None,
            }
        }
        self.select(self.visible[pos], col, mods.shift, false);
        Some((pos, col))
    }
}
