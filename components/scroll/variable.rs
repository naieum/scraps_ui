use crate::prelude::*;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ops::Range,
    rc::Rc,
};

/// Scroll a column of variable-height Rust views. The row function only runs
/// for the viewport plus the prefetch margin. Supply a stable key per list.
///
///     use scraps_ui::prelude::*;
///     fn list(ui:&Ui)->Element{
///         VirtualColumn::new("files",10_000,32.).overscan(160.)
///             .element(ui,|i|text(format!("File {i}")).py(6.))
///     }
pub struct VirtualColumn {
    key: String,
    count: usize,
    estimate: f32,
    overscan: f32,
    revision: u64,
    anchor: Option<Locator>,
}
type Locator = Rc<dyn Fn(&str) -> Option<usize>>;

impl VirtualColumn {
    pub fn new(key: impl Into<String>, count: usize, estimate: f32) -> Self {
        Self {
            key: key.into(),
            count,
            estimate: estimate.max(1.),
            overscan: 320.,
            revision: 0,
            anchor: None,
        }
    }
    pub fn overscan(mut self, px: f32) -> Self {
        self.overscan = px.max(0.);
        self
    }
    /// Change this when fonts or otherwise unmounted content change size.
    pub fn revision(mut self, version: u64) -> Self {
        self.revision = version;
        self
    }
    /// Resolve a key for [Runtime::reveal] even while its row is unmounted.
    pub fn locate(mut self, f: impl Fn(&str) -> Option<usize> + 'static) -> Self {
        self.anchor = Some(Rc::new(f));
        self
    }
    pub fn element(self, ui: &Ui, mut view: impl FnMut(usize) -> Element) -> Element {
        let cache = ui
            .state
            .get_or_init(format!("virtual:{}", self.key), || {
                Rc::new(RefCell::new(Window::default()))
            })
            .peek();
        let (range, before, after) = {
            let mut v = cache.borrow_mut();
            if v.index.estimate != self.estimate
                || v.revision != self.revision
                || v.index.count != self.count
            {
                v.index = Heights::new(self.count, self.estimate);
                v.revision = self.revision;
            }
            v.margin = self.overscan;
            if v.height <= 0. {
                v.height = ui.size.y.max(240.);
            }
            v.anchor = v.index.row(v.top);
            v.range = v.index.row(v.top - v.margin)
                ..(v.index.row(v.top + v.height + v.margin) + 1).min(self.count);
            (
                v.range.clone(),
                v.index.offset(v.range.start),
                v.index.offset(self.count) - v.index.offset(v.range.end),
            )
        };
        let mut list = col()
            .tag("virtual_column")
            .key(&self.key)
            .scroll_y()
            .child(div().tag("virtual_spacer").h(before).shrink(0.));
        for i in range {
            let cache = cache.clone();
            let mut item = view(i);
            if item.key.is_none() {
                item = item.key(format!("{}/$row-{i}", self.key));
            }
            list = list.child(item.shrink(0.).on_layout(move |r| {
                let mut v = cache.borrow_mut();
                let anchor = v.anchor;
                let delta = v.index.measure(i, r.h.max(1.), anchor);
                v.adjust += delta;
            }));
        }
        list = list.child(div().tag("virtual_spacer").h(after.max(0.)).shrink(0.));
        list.virtual_scroll = Some(VirtualScroll {
            cache,
            anchor: self.anchor,
        });
        list
    }
}
#[derive(Clone)]
pub struct VirtualScroll {
    cache: Rc<RefCell<Window>>,
    anchor: Option<Locator>,
}
impl VirtualScroll {
    pub(crate) fn locate(&self, key: &str) -> Option<f32> {
        let i = self.anchor.as_ref()?(key)?;
        let v = self.cache.borrow();
        (i < v.index.count).then(|| v.index.offset(i))
    }
    pub(crate) fn adjustment(&self) -> f32 {
        std::mem::take(&mut self.cache.borrow_mut().adjust)
    }
    pub(crate) fn update(&self, top: f32, size: Vec2) -> bool {
        let mut v = self.cache.borrow_mut();
        let reflow = v.width > 0. && (size.x - v.width).abs() > 0.5;
        if reflow {
            v.index = Heights::new(v.index.count, v.index.estimate);
        }
        v.top = top;
        v.height = size.y;
        v.width = size.x;
        v.anchor = v.index.row(v.top);
        let before = v.index.offset(v.range.start);
        let end = v.index.offset(v.range.end);
        let extra = v.margin * 0.35;
        reflow
            || v.range.start > 0 && top - extra < before - 0.25
            || v.range.end < v.index.count && top + size.y + extra > end + 0.25
            || v.range.end - v.range.start > 32
                && end - before > (size.y + v.margin * 2.).max(64.) * 3.
    }
}
#[derive(Default)]
struct Window {
    index: Heights,
    range: Range<usize>,
    margin: f32,
    top: f32,
    width: f32,
    height: f32,
    anchor: usize,
    adjust: f32,
    revision: u64,
}

// A sparse Fenwick tree stores deltas from the estimated height. Both
// seeking and measuring use logarithmic time, independent of scroll offset.
#[derive(Default)]
struct Heights {
    count: usize,
    estimate: f32,
    tree: HashMap<usize, f64>,
    values: HashMap<usize, f32>,
    order: VecDeque<usize>,
}
impl Heights {
    fn new(count: usize, estimate: f32) -> Self {
        Self {
            count,
            estimate,
            ..Self::default()
        }
    }
    fn add(&mut self, i: usize, delta: f32) {
        let mut slot = i + 1;
        while slot <= self.count {
            let cell = self.tree.entry(slot).or_default();
            *cell += f64::from(delta);
            if cell.abs() < 0.00001 {
                self.tree.remove(&slot);
            }
            let Some(next) = slot.checked_add(slot & slot.wrapping_neg()) else {
                break;
            };
            slot = next;
        }
    }
    fn offset(&self, index: usize) -> f32 {
        let mut n = index.min(self.count);
        let mut h = n as f64 * self.estimate as f64;
        while n != 0 {
            h += self.tree.get(&n).copied().unwrap_or_default();
            n &= n - 1;
        }
        h as f32
    }
    fn row(&self, y: f32) -> usize {
        if self.count == 0 || y <= 0. {
            return 0;
        }
        let mut jump = 1usize << (usize::BITS - 1 - self.count.leading_zeros());
        let (mut n, mut h) = (0, 0.);
        while jump > 0 {
            let next = n + jump;
            if next <= self.count {
                let top = h
                    + jump as f64 * self.estimate as f64
                    + self.tree.get(&next).copied().unwrap_or_default();
                if top <= f64::from(y) {
                    h = top;
                    n = next;
                }
            }
            jump >>= 1;
        }
        n.min(self.count - 1)
    }
    fn measure(&mut self, i: usize, height: f32, anchor: usize) -> f32 {
        let prev = self.values.insert(i, height);
        if prev == Some(height) {
            return 0.;
        }
        let diff = height - prev.unwrap_or(self.estimate);
        self.add(i, diff);
        let mut adjustment = if i < anchor { diff } else { 0. };
        if prev.is_none() {
            self.order.push_back(i);
            if self.order.len() > 8192
                && let Some(old) = self.order.pop_front()
                && let Some(h) = self.values.remove(&old)
            {
                self.add(old, self.estimate - h);
                if old < anchor {
                    adjustment += self.estimate - h;
                }
            }
        }
        adjustment
    }
}
#[test]
fn measured_height_search() {
    let mut h = Heights::new(50_000, 27.);
    for i in (1..50_000).step_by(3) {
        h.measure(i, 15. + (i % 81) as f32, 0);
    }
    for i in 0..h.count {
        let y = h.offset(i);
        assert_eq!(h.row(y), i);
        assert_eq!(h.row(h.offset(i + 1) - 0.5), i);
    }
    assert!(h.values.len() <= 8192);
}
