use crate::prelude::*;
use similar::{ChangeTag, TextDiff};
use std::{
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiffMode {
    #[default]
    Unified,
    Split,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Context,
    Deleted,
    Inserted,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    /// One-based line numbers. Insertions have no old number.
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub text: String,
    pub changed: Vec<Range<usize>>,
    pub missing_newline: bool,
}
type Pair = (Option<usize>, Option<usize>);
struct Comparison {
    lines: Vec<DiffLine>,
    pairs: Vec<Pair>,
    hunks: Vec<(usize, usize)>,
    inserted: usize,
    deleted: usize,
    longest: f32,
}
impl Comparison {
    fn new(before: &str, after: &str) -> Self {
        let deadline = Instant::now() + Duration::from_secs(1);
        let diff = TextDiff::configure()
            .deadline(deadline)
            .diff_lines(before, after);
        let mut lines = vec![];
        let (mut inserted, mut deleted) = (0, 0);
        for change in diff.iter_all_inline_changes_deadline(Some(deadline)) {
            let kind = match change.tag() {
                ChangeTag::Equal => DiffKind::Context,
                ChangeTag::Delete => {
                    deleted += 1;
                    DiffKind::Deleted
                }
                ChangeTag::Insert => {
                    inserted += 1;
                    DiffKind::Inserted
                }
            };
            let mut text = String::new();
            let mut changed = vec![];
            for &(highlight, part) in change.values() {
                let start = text.len();
                text.push_str(part);
                if highlight {
                    changed.push(start..text.len())
                }
            }
            let length = text.trim_end_matches(['\r', '\n']).len();
            text.truncate(length);
            changed.retain_mut(|r| {
                r.end = r.end.min(length);
                r.start < r.end
            });
            lines.push(DiffLine {
                kind,
                text,
                changed,
                missing_newline: change.missing_newline(),
                old: change.old_index().map(|n| n + 1),
                new: change.new_index().map(|n| n + 1),
            });
        }
        // The body scrolls both axes. Give every virtualized row the
        // same width so the horizontal range survives vertical scrolling.
        // Estimate monospaced glyph advances only once per comparison.
        let longest = lines
            .iter()
            .map(|line| {
                let mut cells = 0;
                for (i, segment) in line.text.split('\t').enumerate() {
                    if i > 0 {
                        cells += 4 - cells % 4;
                    }
                    cells += segment.width();
                }
                cells
            })
            .max()
            .unwrap_or(0) as f32
            * 8.5;
        let mut pairs = vec![];
        let mut hunks = vec![];
        let mut i = 0;
        while i < lines.len() {
            if lines[i].kind == DiffKind::Context {
                pairs.push((Some(i), Some(i)));
                i += 1;
                continue;
            }
            hunks.push((i, pairs.len()));
            let mut left = vec![];
            let mut right = vec![];
            while i < lines.len() && lines[i].kind != DiffKind::Context {
                if lines[i].kind == DiffKind::Deleted {
                    left.push(i)
                } else {
                    right.push(i)
                }
                i += 1;
            }
            for k in 0..left.len().max(right.len()) {
                pairs.push((left.get(k).copied(), right.get(k).copied()))
            }
        }
        Self {
            lines,
            pairs,
            hunks,
            inserted,
            deleted,
            longest,
        }
    }
}

/// A virtualized line comparison. Toggle unified and side-by-side views
/// without recomputing the edit script. F7 and Shift+F7 jump between changes.
#[derive(Clone)]
pub struct DiffView {
    key: String,
    data: Rc<Comparison>,
    mode: Signal<DiffMode>,
    selected: Signal<Option<usize>>,
}
impl DiffView {
    pub fn new(key: impl Into<String>, before: &str, after: &str) -> Self {
        Self {
            key: key.into(),
            data: Rc::new(Comparison::new(before, after)),
            mode: Signal::default(),
            selected: Signal::default(),
        }
    }
    pub fn mode(&self) -> DiffMode {
        self.mode.get()
    }
    pub fn set_mode(&self, mode: DiffMode) {
        self.mode.set(mode)
    }
    pub fn lines(&self) -> &[DiffLine] {
        &self.data.lines
    }
    pub fn change_count(&self) -> usize {
        self.data.hunks.len()
    }
    pub fn additions(&self) -> usize {
        self.data.inserted
    }
    pub fn deletions(&self) -> usize {
        self.data.deleted
    }
    pub fn active_change(&self) -> Option<usize> {
        self.selected.get()
    }
    fn move_to(&self, ctx: &mut EventCtx<'_>, next: bool) {
        let n = self.change_count();
        if n == 0 {
            return;
        }
        let current = self.selected.peek();
        let target = match current {
            None if next => 0,
            None => n - 1,
            Some(i) if next => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
        };
        self.selected.set(Some(target));
        let (unified, split) = self.data.hunks[target];
        ctx.reveal(format!(
            "{}/line/{}",
            self.key,
            if self.mode() == DiffMode::Split {
                split
            } else {
                unified
            }
        ));
    }

    pub fn element(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let n = self.change_count();
        let mode = self.mode();
        let split = mode == DiffMode::Split;
        let selected = self.selected.get();
        let active = selected
            .map(|i| self.data.hunks[i])
            .map(|(a, b)| if split { b } else { a });
        let compact = ui.signal(format!("{}/compact", self.key), ui.size.x < 370.);
        let narrow = compact.get();
        let control = |title: &str| super::control(title, t).when(narrow, |c| c.px(5.));
        let mut tools = row()
            .h(44.)
            .items_center()
            .on_layout(move |r| compact.set(r.w < 370.))
            .px(if narrow { 5. } else { 10. })
            .gap(if narrow { 4. } else { 6. })
            .shrink(0.)
            .scroll_x()
            .child_if(!narrow, || {
                text(format!("+{}", self.additions()))
                    .weight(600)
                    .text_size(13.)
                    .text_color(t.success)
                    .shrink(0.)
            })
            .child_if(!narrow, || {
                text(format!("−{}", self.deletions()))
                    .weight(600)
                    .text_size(13.)
                    .text_color(t.danger)
                    .shrink(0.)
            })
            .child(spacer());
        for (label, value) in [("Unified", DiffMode::Unified), ("Split", DiffMode::Split)] {
            let view = self.clone();
            tools = tools.child(
                control(label)
                    .key(format!("{}/mode/{label}", self.key))
                    .when(mode == value, |e| e.bg(t.surface.mix(t.primary, 0.2)))
                    .accessible(move |a| a.node.set_selected(mode == value))
                    .on_click(move |_| view.set_mode(value)),
            )
        }
        let progress =
            selected.map_or_else(|| format!("{n} changes"), |i| format!("{} / {n}", i + 1));
        tools = tools.child_if(!narrow, || {
            text(progress)
                .shrink(0.)
                .text_size(12.)
                .text_color(t.fg_muted)
                .mx(4.)
        });
        for (label, key, next) in [("↑", "previous", false), ("↓", "next", true)] {
            let view = self.clone();
            tools = tools.child(
                control(label)
                    .label(format!("{key} change"))
                    .key(format!("{}/{key}", self.key))
                    .disabled(n == 0)
                    .on_click(move |ctx| view.move_to(ctx, next)),
            );
        }
        let count = if split {
            self.data.pairs.len()
        } else {
            self.data.lines.len()
        };
        let width = if split {
            2. * (self.data.longest + 99.) + 1.
        } else {
            self.data.longest + 148.
        };
        let prefix = format!("{}/line/", self.key);
        let list = VirtualColumn::new(format!("{}/body", self.key), count, 26.)
            .locate(move |key| key.strip_prefix(&prefix)?.parse::<usize>().ok())
            .element(ui, |i| {
                let mut item = row()
                    .h(26.)
                    .full_width()
                    .min_w(width)
                    .key(format!("{}/line/{i}", self.key))
                    .clip();
                if split {
                    let (left, right) = self.data.pairs[i];
                    item = item
                        .child(self.line(left, Some(false), t))
                        .child(div().w(1.).bg(t.border))
                        .child(self.line(right, Some(true), t))
                } else {
                    item = item.child(self.line(Some(i), None, t))
                }
                if active == Some(i) {
                    item = item.border(1., t.primary)
                }
                item
            })
            .scroll(ScrollOptions {
                axis: Axis::Both,
                ..Default::default()
            })
            .flex_1()
            .focusable();
        let view = self.clone();
        col![tools, div().h(1.).bg(t.border), list]
            .key(&self.key)
            .tag("diff")
            .size_full()
            .bg(t.surface)
            .direction(Direction::Ltr)
            .on_event(move |ctx, e| {
                if *e == Event::KeyDown(Key::F(7)) {
                    view.move_to(ctx, !ctx.modifiers.shift);
                    ctx.stop()
                }
            })
    }
    fn line(&self, index: Option<usize>, side: Option<bool>, theme: Theme) -> Element {
        let Some(i) = index else {
            return div().flex_1().bg(theme.bg);
        };
        let line = &self.lines()[i];
        let (sign, ink) = match line.kind {
            DiffKind::Deleted => ("−", theme.danger),
            DiffKind::Inserted => ("+", theme.success),
            DiffKind::Context => (" ", theme.fg_muted),
        };
        let mut code = Text::styled(
            line.text.clone(),
            TextStyle::new(13., theme.fg).mono().single_line(),
        );
        for range in &line.changed {
            let mut span = Span::new(range.clone());
            span.background = Some(ink.opacity(0.25));
            code.spans.push(span);
        }
        let gutter = |n: Option<usize>| {
            text(n.map(|x| x.to_string()).unwrap_or_default())
                .mono()
                .text_size(11.)
                .w(42.)
                .shrink(0.)
                .text_color(theme.fg_muted)
                .text_align(TextAlign::Right)
        };
        row()
            .flex_1()
            .clip()
            .items_center()
            .gap(7.)
            .pr(5.)
            .when(line.kind != DiffKind::Context, |e| e.bg(ink.opacity(0.11)))
            .child_if(side != Some(true), || gutter(line.old))
            .child_if(side != Some(false), || gutter(line.new))
            .child(
                text(sign)
                    .mono()
                    .weight(600)
                    .text_size(13.)
                    .text_color(ink)
                    .shrink(0.),
            )
            .child(
                selectable(code)
                    .flex_1()
                    .h(19.)
                    .clip()
                    .tooltip(&line.text, 0.75),
            )
            .child_if(line.missing_newline, || {
                text("∅")
                    .text_color(theme.fg_muted)
                    .tooltip("No final newline", 0.3)
            })
    }
}
