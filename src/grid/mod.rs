//! Editable flat tables and tree grids with stable row IDs.
//!
//! ```
//! use scraps_ui::prelude::*;
//! let grid = DataGrid::new("items",
//!     [GridColumn::new("Item", 220.), GridColumn::new("Units", 100.).numeric().editable()],
//!     [GridRow::new("part", ["Washer","12"]), GridRow::new("nut", ["Nut","4"])])?;
//! grid.sort_by(1, GridSort::Ascending)?;
//! assert_eq!(grid.row_at(0).as_deref(), Some("nut"));
//! # Ok::<(),scraps_ui::Error>(())
//! ```
mod model;
mod view;
use crate::{Result, Signal};
use anyhow::{Context, ensure};
use model::{Editing, Model};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
pub struct GridColumn {
    pub title: String,
    pub width: f32,
    pub editable: bool,
    /// Numeric columns sort by value and accept finite numbers on edit.
    pub numeric: bool,
}
impl GridColumn {
    pub fn new(title: impl Into<String>, width: f32) -> Self {
        Self {
            title: title.into(),
            width: width.clamp(64., 4096.),
            editable: false,
            numeric: false,
        }
    }
    pub fn numeric(mut self) -> Self {
        self.numeric = true;
        self
    }
    pub fn editable(mut self) -> Self {
        self.editable = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridRow {
    pub id: String,
    pub values: Vec<String>,
    pub children: Vec<GridRow>,
    pub read_only: bool,
}
impl GridRow {
    pub fn new(id: impl Into<String>, values: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            id: id.into(),
            values: values.into_iter().map(Into::into).collect(),
            children: vec![],
            read_only: false,
        }
    }
    /// Prevent edits to this row, even in editable columns. Child rows
    /// keep their own edit policy so a group label can stay read-only.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
    pub fn children(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        self.children.extend(children);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridSort {
    Ascending,
    Descending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridCell {
    pub row: String,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridEdit {
    pub cell: GridCell,
    pub old: String,
    pub new: String,
}

type OnEdit = Rc<dyn Fn(&GridEdit)>;
type ValidateEdit = Rc<dyn Fn(&GridEdit) -> Result<()>>;
struct Inner {
    key: String,
    model: RefCell<Model>,
    version: Signal<u64>,
    on_edit: RefCell<Option<OnEdit>>,
    validate: RefCell<Option<ValidateEdit>>,
}
/// Shared UI-thread controller. The backing data stays in the model as rows
/// enter or leave the viewport. Reading the selection, view or data is reactive.
#[derive(Clone)]
pub struct DataGrid(Rc<Inner>);

impl DataGrid {
    pub fn new(
        key: impl Into<String>,
        columns: impl IntoIterator<Item = GridColumn>,
        rows: impl IntoIterator<Item = GridRow>,
    ) -> Result<Self> {
        let key = key.into();
        ensure!(!key.trim().is_empty(), "empty grid key");
        let model = Model::new(columns.into_iter().collect(), rows)?;
        Ok(Self(Rc::new(Inner {
            key,
            model: RefCell::new(model),
            version: Signal::default(),
            on_edit: RefCell::default(),
            validate: RefCell::default(),
        })))
    }
    fn read<T>(&self, f: impl FnOnce(&Model) -> T) -> T {
        self.0.version.get();
        f(&self.0.model.borrow())
    }
    fn modify<T>(&self, f: impl FnOnce(&mut Model) -> T) -> T {
        let result = f(&mut self.0.model.borrow_mut());
        self.0.version.update(|v| *v = v.wrapping_add(1));
        result
    }
    pub fn key(&self) -> &str {
        &self.0.key
    }
    pub fn column(&self, index: usize) -> Option<GridColumn> {
        self.read(|m| m.columns.get(index).cloned())
    }
    pub fn visible_len(&self) -> usize {
        self.read(|m| m.visible.len())
    }
    pub fn row_at(&self, index: usize) -> Option<String> {
        self.read(|m| m.visible.get(index).map(|i| m.rows[*i].id.clone()))
    }
    pub fn selected(&self) -> Option<GridCell> {
        self.read(|m| m.cursor.map(|(i, col)| m.address(i, col)))
    }
    pub fn selected_rows(&self) -> Vec<String> {
        self.read(|m| {
            m.visible
                .iter()
                .filter(|i| m.selected.contains(*i))
                .map(|i| m.rows[*i].id.clone())
                .collect()
        })
    }
    pub fn cell(&self, row: &str, column: usize) -> Option<String> {
        self.read(|m| m.rows[*m.ids.get(row)?].values.get(column).cloned())
    }
    pub fn sorting(&self) -> Option<(usize, GridSort)> {
        self.read(|m| m.sort)
    }
    pub fn filter(&self) -> String {
        self.read(|m| m.filter.clone())
    }
    pub fn set_filter(&self, query: impl Into<String>) {
        let query = query.into();
        if self.0.model.borrow().filter == query {
            return;
        }
        self.modify(|m| {
            m.filter = query;
            m.refresh()
        });
    }
    /// Sort each sibling group independently. A parent always precedes its children.
    pub fn sort_by(&self, column: usize, order: GridSort) -> Result<()> {
        ensure!(
            column < self.0.model.borrow().columns.len(),
            "unknown column"
        );
        self.modify(|m| {
            m.sort = Some((column, order));
            m.refresh()
        });
        Ok(())
    }
    pub fn clear_sort(&self) {
        self.modify(|m| {
            m.sort = None;
            m.refresh()
        })
    }
    pub fn resize_column(&self, index: usize, width: f32) -> Result<()> {
        ensure!(width.is_finite(), "non-finite column width");
        self.modify(|m| {
            m.columns.get_mut(index).context("unknown column")?.width = width.clamp(64., 4096.);
            Ok(())
        })
    }
    /// Keep the first columns visible while scrolling horizontally. Pins
    /// release if the viewport would leave no room for a scrolling column.
    pub fn freeze_columns(&self, count: usize) {
        self.modify(|m| m.frozen = count.min(m.columns.len().saturating_sub(1)))
    }
    pub fn set_expanded(&self, row: &str, expanded: bool) -> Result<()> {
        self.modify(|m| {
            let i = *m.ids.get(row).context("unknown row")?;
            m.expand(i, expanded);
            Ok(())
        })
    }
    pub fn is_expanded(&self, row: &str) -> bool {
        self.read(|m| m.ids.get(row).is_some_and(|i| m.is_open(*i)))
    }
    /// Select a visible row, clearing the rest of the selection.
    pub fn select(&self, row: &str, column: usize) -> Result<()> {
        self.modify(|m| {
            let i = m.locate(row, column)?;
            ensure!(m.position[i].is_some(), "row isn't visible");
            m.select(i, column, false, false);
            Ok(())
        })
    }
    pub fn selected_tsv(&self) -> String {
        self.read(|m| {
            m.visible
                .iter()
                .filter(|i| m.selected.contains(*i))
                .map(|i| {
                    m.rows[*i]
                        .values
                        .iter()
                        .map(|v| v.replace(['\t', '\r', '\n'], " "))
                        .collect::<Vec<_>>()
                        .join("\t")
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
    }
    /// Replace rows in one operation. Preserve the selected row, expansion
    /// and edited column when their stable keys still exist. Any draft closes.
    pub fn replace_rows(&self, rows: impl IntoIterator<Item = GridRow>) -> Result<()> {
        let mut next = Model::new(self.0.model.borrow().columns.clone(), rows)?;
        self.modify(|m| {
            next.filter = m.filter.clone();
            next.sort = m.sort;
            next.frozen = m.frozen;
            next.cursor = m
                .cursor
                .and_then(|(i, col)| next.ids.get(&m.rows[i].id).map(|k| (*k, col)));
            next.selected = m
                .selected
                .iter()
                .filter_map(|&i| next.ids.get(&m.rows[i].id).copied())
                .collect();
            next.expanded = m
                .expanded
                .iter()
                .filter_map(|&i| next.ids.get(&m.rows[i].id).copied())
                .collect();
            next.anchor = next.cursor.map(|p| p.0);
            next.refresh();
            *m = next;
        });
        Ok(())
    }
    /// Run after a successful value change, outside the model borrow.
    pub fn on_edit(&self, f: impl Fn(&GridEdit) + 'static) {
        *self.0.on_edit.borrow_mut() = Some(Rc::new(f))
    }
    /// Validate a change before committing it. The callback may read the
    /// grid but must not modify it. Errors keep the editor and draft open.
    /// Applies to interactive, assistive and programmatic edits alike.
    pub fn validate_edit(&self, f: impl Fn(&GridEdit) -> Result<()> + 'static) {
        *self.0.validate.borrow_mut() = Some(Rc::new(f))
    }
    pub fn set_cell(&self, row: &str, column: usize, value: impl Into<String>) -> Result<()> {
        let value = value.into();
        let edit = {
            let m = self.0.model.borrow();
            let i = m.locate(row, column)?;
            let col = &m.columns[column];
            ensure!(col.editable, "column is read-only");
            ensure!(!m.rows[i].read_only, "row is read-only");
            ensure!(
                !col.numeric || value.trim().parse::<f64>().is_ok_and(f64::is_finite),
                "Enter a finite number"
            );
            GridEdit {
                cell: m.address(i, column),
                old: m.rows[i].values[column].clone(),
                new: value,
            }
        };
        let changed = edit.new != edit.old;
        let validate = self.0.validate.borrow().clone();
        if changed && let Some(check) = validate {
            let revision = self.0.version.peek();
            check(&edit)?;
            ensure!(
                revision == self.0.version.peek(),
                "grid changed during validation"
            );
        }
        self.modify(|m| {
            let i = m.ids[row];
            if m.edit
                .as_ref()
                .is_some_and(|e| e.index == i && e.column == column)
            {
                m.edit = None;
            }
            if !changed {
                return;
            }
            m.rows[i].values[column].clone_from(&edit.new);
            if m.sort.is_some_and(|(c, _)| c == column) || !m.filter.is_empty() {
                m.refresh()
            }
        });
        let callback = self.0.on_edit.borrow().clone();
        if changed && let Some(f) = callback {
            f(&edit)
        }
        Ok(())
    }
    pub fn start_edit(&self, row: &str, column: usize) -> Result<Signal<String>> {
        self.modify(|m| {
            let index = m.locate(row, column)?;
            ensure!(m.columns[column].editable, "column is read-only");
            ensure!(!m.rows[index].read_only, "row is read-only");
            ensure!(m.position[index].is_some(), "row isn't visible");
            let draft = Signal::new(m.rows[index].values[column].clone());
            m.select(index, column, false, false);
            m.edit = Some(Editing {
                index,
                column,
                draft: draft.clone(),
                error: None,
            });
            Ok(draft)
        })
    }
    pub fn cancel_edit(&self) {
        self.modify(|m| m.edit = None)
    }
    pub fn editing(&self) -> Option<GridCell> {
        self.read(|m| m.edit.as_ref().map(|e| m.address(e.index, e.column)))
    }
    pub fn edit_error(&self) -> Option<String> {
        self.read(|m| m.edit.as_ref().and_then(|e| e.error.clone()))
    }
    pub fn commit_edit(&self) -> Result<()> {
        let Some((cell, draft)) = self.read(|m| {
            m.edit
                .as_ref()
                .map(|e| (m.address(e.index, e.column), e.draft.peek()))
        }) else {
            return Ok(());
        };
        self.set_cell(&cell.row, cell.column, draft)
            .inspect_err(|err| {
                self.modify(|m| {
                    if let Some(edit) = &mut m.edit {
                        edit.error = Some(err.to_string())
                    }
                });
            })
    }
}
