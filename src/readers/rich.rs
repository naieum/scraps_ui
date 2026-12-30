use crate::{Result, Selection, prelude::*};
use anyhow::ensure;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Selectable styled text with Unicode-aware navigation. Styles can overlap
/// when applied, but the underlying [Text] always has disjoint runs.
#[derive(Clone, Default)]
pub struct RichText {
    content: Text,
    selection: Signal<Selection>,
}

impl RichText {
    pub fn new(value: impl Into<Text>) -> Self {
        Self {
            content: value.into(),
            ..Self::default()
        }
    }
    pub fn as_text(&self) -> &Text {
        &self.content
    }
    pub fn into_text(self) -> Text {
        self.content
    }
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.content.style = style;
        self
    }
    pub fn append(mut self, value: &str, style: impl FnOnce(&mut Span)) -> Self {
        let mut text = self.content.value.to_string();
        let start = text.len();
        text.push_str(value);
        if start < text.len() {
            let mut span = Span::default();
            style(&mut span);
            span.range = start..text.len();
            self.content.spans.push(span);
            self.content.value = text.into();
        }
        self
    }
    pub fn plain(self, value: &str) -> Self {
        self.append(value, |_| {})
    }
    pub fn bold(self, value: &str) -> Self {
        self.append(value, |s| s.weight = Some(700))
    }
    pub fn italic(self, value: &str) -> Self {
        self.append(value, |s| s.italic = true)
    }
    pub fn link(self, value: &str, url: &str, color: Color) -> Self {
        self.append(value, |s| {
            s.underline = true;
            s.link = Some(url.into());
            s.color = Some(color)
        })
    }

    /// Layer styling over a UTF-8 byte range. Reject invalid boundaries
    /// before changing the document.
    pub fn apply(&mut self, range: Range<usize>, style: impl Fn(&mut Span)) -> Result<()> {
        ensure!(
            self.content.value.get(range.clone()).is_some(),
            "invalid UTF-8 style range"
        );
        if range.is_empty() {
            return Ok(());
        }
        let mut edges = vec![0, range.start, range.end, self.content.value.len()];
        let mut end = 0;
        for span in &self.content.spans {
            ensure!(
                span.range.start >= end && self.content.value.get(span.range.clone()).is_some(),
                "invalid existing span"
            );
            edges.extend([span.range.start, span.range.end]);
            end = span.range.end;
        }
        edges.sort_unstable();
        edges.dedup();
        let mut next = vec![];
        let mut old = self.content.spans.iter().peekable();
        for pair in edges.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            while old.peek().is_some_and(|s| s.range.end <= a) {
                old.next();
            }
            let current = old.peek().filter(|s| s.range.contains(&a));
            if current.is_none() && !range.contains(&a) {
                continue;
            }
            let mut run = current.map(|s| (*s).clone()).unwrap_or_default();
            run.range = a..b;
            if range.contains(&a) {
                style(&mut run);
                run.range = a..b
            }
            next.push(run);
        }
        self.content.spans = next;
        Ok(())
    }

    pub fn selection(&self) -> Selection {
        self.selection.get()
    }
    pub fn select(&self, range: Selection) -> Result<()> {
        ensure!(
            self.content.value.get(range.range()).is_some(),
            "invalid text selection"
        );
        self.selection.set(range);
        Ok(())
    }
    pub fn selected_text(&self) -> &str {
        self.content
            .value
            .get(self.selection().range())
            .unwrap_or("")
    }
    pub fn element(&self) -> Element {
        viewer(self.content.clone(), Some(self.selection.clone()))
    }
}

type LayoutCache = Option<(std::rc::Weak<crate::text::ShapedText>, Vec2)>;
fn geometry(state: &State) -> Signal<LayoutCache> {
    state.signal("text/geometry", None)
}
fn directional(content: &Text, direction: Direction) -> Text {
    let mut run = content.clone();
    if direction == Direction::Rtl && run.style.align == TextAlign::Start {
        run.style.align = TextAlign::Right
    }
    run
}

pub(crate) fn viewer(content: Text, persistent: Option<Signal<Selection>>) -> Element {
    let selection = move |state: &State| {
        persistent
            .clone()
            .unwrap_or_else(|| state.signal("text/selection", Selection::default()))
    };
    let draw = content.clone();
    let info = content.value.clone();
    let visible = selection.clone();
    let semantic = selection.clone();
    text(content.clone())
        .focusable()
        .focus_ring(false)
        .role(Role::Document)
        .cursor(Cursor::Text)
        .accessible(move |a| {
            a.text_input(&info, semantic(a.state).peek(), true);
            a.geometry = geometry(a.state)
                .peek()
                .and_then(|(shape, offset)| Some((shape.upgrade()?, offset)));
        })
        .paint(move |p| {
            let layout = p
                .text
                .layout(&directional(&draw, p.direction), Some(p.content.w));
            geometry(p.state).replace(Some((std::rc::Rc::downgrade(&layout), p.content.origin())));
            if !p.interaction.focused {
                return;
            }
            let range = visible(p.state).get().range();
            if !range.is_empty() && draw.value.get(range.clone()).is_some() {
                for rect in layout.selection(range) {
                    p.canvas.rect(
                        rect.offset(p.content.origin()),
                        2.,
                        p.theme.primary.opacity(0.3),
                    );
                }
            }
        })
        .on_event(move |ctx, event| {
            let s = selection(ctx.state);
            let old = s.peek();
            let text = content.value.as_ref();
            let caret = text.floor_char_boundary(old.caret.min(text.len()));
            let anchor = text.floor_char_boundary(old.anchor.min(text.len()));
            let extend = |offset: usize| {
                s.set(Selection {
                    anchor: if ctx.modifiers.shift { anchor } else { offset },
                    caret: offset,
                })
            };
            let link = |index: usize| {
                content
                    .spans
                    .iter()
                    .find(|v| v.range.contains(&index))
                    .and_then(|v| v.link.as_deref())
            };
            match event {
                Event::Down(Button::Primary) | Event::Drag { .. } | Event::DoubleClick => {
                    let shaped = ctx
                        .text
                        .layout(&directional(&content, ctx.direction), Some(ctx.content.w));
                    let i = text.floor_char_boundary(
                        shaped.hit(ctx.local - ctx.content.origin()).min(text.len()),
                    );
                    if *event == Event::DoubleClick {
                        if let Some((at, word)) = text
                            .split_word_bound_indices()
                            .find(|(at, w)| (*at..*at + w.len()).contains(&i))
                        {
                            s.set(Selection {
                                anchor: at,
                                caret: at + word.len(),
                            });
                        }
                    } else if matches!(event, Event::Drag { .. }) {
                        s.set(Selection { anchor, caret: i })
                    } else {
                        extend(i)
                    }
                }
                Event::Click | Event::KeyDown(Key::Enter) => {
                    let at = if *event == Event::Click {
                        ctx.text
                            .layout(&directional(&content, ctx.direction), Some(ctx.content.w))
                            .hit(ctx.local - ctx.content.origin())
                    } else {
                        caret
                    };
                    let Some(url) = link(at) else { return };
                    if let Some(key) = url.strip_prefix("bui:#") {
                        ctx.reveal(key)
                    } else {
                        ctx.request(Request::OpenLink(url.into()))
                    }
                }
                Event::Access(AccessAction::Select(sel)) if text.get(sel.range()).is_some() => {
                    s.set(*sel)
                }
                Event::KeyDown(Key::Char(k))
                    if ctx.modifiers.command() && k.eq_ignore_ascii_case("a") =>
                {
                    s.set(Selection {
                        anchor: 0,
                        caret: text.len(),
                    })
                }
                Event::KeyDown(Key::Char(k))
                    if ctx.modifiers.command() && k.eq_ignore_ascii_case("c") =>
                {
                    if let Some(v) = text.get(old.range())
                        && !v.is_empty()
                    {
                        ctx.copy(v)
                    }
                }
                Event::KeyDown(Key::Home) => extend(0),
                Event::KeyDown(Key::End) => extend(text.len()),
                Event::KeyDown(Key::Left) => extend(if !ctx.modifiers.shift && anchor != caret {
                    anchor.min(caret)
                } else {
                    text[..caret]
                        .grapheme_indices(true)
                        .next_back()
                        .map_or(0, |v| v.0)
                }),
                Event::KeyDown(Key::Right) => extend(if !ctx.modifiers.shift && anchor != caret {
                    anchor.max(caret)
                } else {
                    caret + text[caret..].graphemes(true).next().map_or(0, str::len)
                }),
                Event::KeyDown(Key::Up | Key::Down) => {
                    let shaped = ctx
                        .text
                        .layout(&directional(&content, ctx.direction), Some(ctx.content.w));
                    let r = shaped.caret(caret);
                    let down = matches!(event, Event::KeyDown(Key::Down));
                    let y = r.center().y + if down { r.h } else { -r.h };
                    extend(if y < 0. {
                        0
                    } else if y >= shaped.size.y {
                        text.len()
                    } else {
                        shaped.hit(vec2(r.x, y))
                    })
                }
                _ => return,
            }
            ctx.stop()
        })
}
