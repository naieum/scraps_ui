use super::shared;
use crate::prelude::*;
use anyhow::Result;
use pulldown_cmark::{Event as Md, Options, Parser, Tag, TagEnd};
use std::sync::Arc;
/// Inline emphasis, code, links and strike-through from CommonMark.
pub fn inline(source: &str, theme: Theme) -> Text {
    let mut output = String::new();
    let mut spans = vec![];
    let mut current = Span::default();
    let mut stack = vec![];
    for item in Parser::new_ext(source, Options::ENABLE_STRIKETHROUGH) {
        let mut span = current.clone();
        let start = output.len();
        match item {
            Md::Start(tag) => {
                stack.push(current.clone());
                match tag {
                    Tag::Strong => current.weight = Some(700),
                    Tag::Emphasis => current.italic = true,
                    Tag::Strikethrough => current.strike = true,
                    Tag::Link { dest_url, .. } => {
                        current.color = Some(theme.primary);
                        current.underline = true;
                        current.link = Some(Arc::from(dest_url.as_ref()));
                    }
                    _ => (),
                }
            }
            Md::End(tag) => {
                current = stack.pop().unwrap_or_default();
                if matches!(tag, TagEnd::Paragraph) {
                    output.push('\n');
                    continue;
                }
            }
            Md::Text(s) | Md::InlineHtml(s) | Md::Html(s) => output.push_str(&s),
            Md::SoftBreak | Md::HardBreak => output.push('\n'),
            Md::Code(s) => {
                span.mono = true;
                span.color = Some(theme.primary);
                output.push_str(&s);
            }
            _ => (),
        }
        if output.len() > start && span != Span::default() {
            span.range = start..output.len();
            spans.push(span);
        }
    }
    if output.ends_with('\n') {
        output.pop();
    }
    Text {
        value: output.into(),
        spans,
        ..Default::default()
    }
}
pub fn selectable(t: Text) -> Element {
    crate::readers::viewer(t, None)
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let mut t = if p.boolean("markdown") {
        inline(p.string("value"), ui.theme)
    } else {
        Text::new(p.string("value"))
    };
    let size = p.positive("size", 15.);
    let h = p.number("line_height");
    t.style = TextStyle {
        size,
        weight: shared::weight(p.string("weight")),
        letter_spacing: p.number("letter_spacing"),
        line_height: if h <= 4. { h * size } else { h },
        align: shared::align(p.string("align")),
        wrap: !matches!(p.string("wrap"), "none" | "nowrap" | "ellipsis"),
        line_clamp: if p.number("line_clamp") > 0. {
            Some(p.number("line_clamp") as usize)
        } else if p.string("wrap") == "ellipsis" {
            Some(1)
        } else {
            None
        },
        color: ui.theme.color(p.string("color")),
        ..Default::default()
    };
    Ok(if p.boolean("selectable") {
        selectable(t)
    } else {
        text(t)
    })
}
