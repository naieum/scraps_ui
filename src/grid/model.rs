use super::*;
use std::collections::{HashMap, HashSet};

pub(super) struct Row {
    pub id: String,
    pub values: Vec<String>,
    pub read_only: bool,
    pub depth: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

pub(super) struct Editing {
    pub index: usize,
    pub column: usize,
    pub draft: Signal<String>,
    pub error: Option<String>,
}

#[derive(Default)]
pub(super) struct Model {
    pub columns: Vec<GridColumn>,
    pub rows: Vec<Row>,
    pub ids: HashMap<String, usize>,
    roots: Vec<usize>,
    pub visible: Vec<usize>,
    pub position: Vec<Option<usize>>,
    pub expanded: HashSet<usize>,
    pub selected: HashSet<usize>,
    pub anchor: Option<usize>,
    pub cursor: Option<(usize, usize)>,
    pub edit: Option<Editing>,
    pub sort: Option<(usize, GridSort)>,
    pub filter: String,
    pub frozen: usize,
    pub tree: bool,
}

impl Model {
    pub fn new(columns: Vec<GridColumn>, rows: impl IntoIterator<Item = GridRow>) -> Result<Self> {
        ensure!(
            !columns.is_empty()
                && columns
                    .iter()
                    .all(|c| c.width.is_finite() && (64.0..=4096.).contains(&c.width)),
            "invalid grid columns"
        );
        let mut m = Self {
            columns,
            ..Default::default()
        };
        // A preorder arena keeps lookups stable through sorting and filtering.
        let mut stack = rows.into_iter().map(|r| (r, None, 0)).collect::<Vec<_>>();
        stack.reverse();
        while let Some((row, parent, depth)) = stack.pop() {
            ensure!(
                !row.id.trim().is_empty() && !row.id.chars().any(char::is_control),
                "row key is empty or invalid"
            );
            ensure!(
                row.values.len() == m.columns.len(),
                "row {} has {} cells, expected {}",
                row.id,
                row.values.len(),
                m.columns.len()
            );
            let i = m.rows.len();
            ensure!(
                m.ids.insert(row.id.clone(), i).is_none(),
                "duplicate row {}",
                row.id
            );
            let parent: Option<usize> = parent;
            if let Some(p) = parent {
                m.tree = true;
                m.rows[p].children.push(i);
            } else {
                m.roots.push(i);
            }
            stack.extend(
                row.children
                    .into_iter()
                    .rev()
                    .map(|child| (child, Some(i), depth + 1)),
            );
            m.rows.push(Row {
                id: row.id,
                values: row.values,
                read_only: row.read_only,
                depth,
                parent,
                children: vec![],
            });
        }
        m.refresh();
        Ok(m)
    }
    pub fn locate(&self, id: &str, col: usize) -> Result<usize> {
        ensure!(col < self.columns.len(), "unknown column {col}");
        self.ids.get(id).copied().context("unknown grid row")
    }
    pub fn address(&self, i: usize, col: usize) -> GridCell {
        GridCell {
            row: self.rows[i].id.clone(),
            column: col,
        }
    }
    pub fn is_open(&self, i: usize) -> bool {
        !self.rows[i].children.is_empty()
            && (!self.filter.trim().is_empty() || self.expanded.contains(&i))
    }
    pub fn expand(&mut self, i: usize, open: bool) {
        if self.rows[i].children.is_empty() {
            return;
        }
        if open {
            self.expanded.insert(i);
        } else {
            self.expanded.remove(&i);
        }
        let cursor = self.cursor;
        self.refresh();
        if cursor.is_some() && self.cursor.is_none() && self.position[i].is_some() {
            self.select(i, 0, false, false)
        }
    }
    pub fn select(&mut self, i: usize, col: usize, extend: bool, multi: bool) {
        if !multi {
            self.selected.clear()
        }
        if extend
            && let Some(start) = self.anchor.and_then(|a| self.position[a])
            && let Some(end) = self.position[i]
        {
            self.selected
                .extend(&self.visible[start.min(end)..=start.max(end)]);
        } else {
            self.anchor = Some(i);
            if multi && self.selected.contains(&i) {
                self.selected.remove(&i);
            } else {
                self.selected.insert(i);
            }
        }
        self.cursor = Some((i, col));
    }
    pub fn refresh(&mut self) {
        let query = self.filter.trim().to_lowercase();
        let filtering = !query.is_empty();
        let mut keep = vec![!filtering; self.rows.len()];
        if filtering {
            // Visit descendants first so every matching path stays reachable
            // without changing the expansion state restored after search.
            for (i, row) in self.rows.iter().enumerate().rev() {
                keep[i] |= row.values.iter().any(|s| s.to_lowercase().contains(&query));
                if keep[i]
                    && let Some(p) = row.parent
                {
                    keep[p] = true
                }
            }
        }
        let order = |group: &[usize]| {
            let mut v = group
                .iter()
                .copied()
                .filter(|i| keep[*i])
                .collect::<Vec<_>>();
            if let Some((col, direction)) = self.sort {
                if self.columns[col].numeric {
                    v.sort_by(|&a, &b| {
                        let lhs = &self.rows[a].values[col];
                        let rhs = &self.rows[b].values[col];
                        let n = |s: &str| s.trim().parse::<f64>().ok().filter(|n| n.is_finite());
                        let cmp = match (n(lhs), n(rhs)) {
                            (Some(a), Some(b)) => a.total_cmp(&b),
                            (None, Some(_)) => std::cmp::Ordering::Greater,
                            (Some(_), None) => std::cmp::Ordering::Less,
                            _ => lhs.cmp(rhs),
                        };
                        if direction == GridSort::Descending {
                            cmp.reverse()
                        } else {
                            cmp
                        }
                    })
                } else {
                    if direction == GridSort::Ascending {
                        v.sort_by_cached_key(|&i| self.rows[i].values[col].to_lowercase());
                    } else {
                        // Keep the original order for ties.
                        v.sort_by_cached_key(|&i| {
                            std::cmp::Reverse(self.rows[i].values[col].to_lowercase())
                        });
                    }
                }
            }
            v.reverse();
            v
        };
        self.visible.clear();
        self.position.clear();
        self.position.resize(self.rows.len(), None);
        let mut stack = order(&self.roots);
        while let Some(i) = stack.pop() {
            self.position[i] = Some(self.visible.len());
            self.visible.push(i);
            if !self.rows[i].children.is_empty() && (filtering || self.expanded.contains(&i)) {
                stack.extend(order(&self.rows[i].children))
            }
        }
        let visible = |i: &usize| self.position[*i].is_some();
        self.selected.retain(visible);
        self.cursor = self.cursor.filter(|(i, _)| visible(i));
        self.anchor = self.anchor.filter(visible);
        if self.edit.as_ref().is_some_and(|e| !visible(&e.index)) {
            self.edit = None
        }
    }
}
