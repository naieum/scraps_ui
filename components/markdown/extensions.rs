use super::*;
use pulldown_cmark::LinkType;
use regex::Regex;
use serde_json::Value;
use std::{borrow::Cow, sync::LazyLock};

/// Source-preserving extensions to the CommonMark event tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Extension {
    Highlight,
    Tag(String),
    Container { kind: String, label: String },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub name: String,
    pub value: Value,
    pub range: Range<usize>,
}

type Markers = HashMap<usize, (String, usize)>;
/// Replacing matched marker lines with horizontal rules keeps all byte
/// offsets intact. Fenced code, metadata and HTML are left untouched.
pub(super) fn directives<'a>(source: &'a str, p: &Props) -> (Cow<'a, str>, Markers) {
    let mut input = Cow::Borrowed(source);
    let mut pairs = Markers::new();
    if !p.boolean("containers") || !source.contains(":::") {
        return (input, pairs);
    }
    let excluded = Parser::new_ext(source, options(p))
        .into_offset_iter()
        .filter_map(|(e, r)| {
            matches!(
                e,
                Md::Start(
                    Tag::CodeBlock(_)
                        | Tag::HtmlBlock
                        | Tag::MetadataBlock(_)
                        | Tag::BlockQuote(_)
                        | Tag::List(_)
                )
            )
            .then_some(r)
        })
        .collect::<Vec<_>>();
    let mut stack = vec![];
    let mut offset = 0;
    let mut skip = excluded.into_iter().peekable();
    for line in source.split_inclusive('\n') {
        let pos = offset;
        offset += line.len();
        let Some(s) = line.strip_prefix(":::") else {
            continue;
        };
        while skip.peek().is_some_and(|r| r.end <= pos) {
            skip.next();
        }
        if skip.peek().is_some_and(|r| r.contains(&pos)) {
            continue;
        }
        let end = pos + line.trim_end_matches(['\r', '\n']).len();
        let suffix = s.trim();
        if suffix.is_empty() {
            if let Some((open, last, info)) = stack.pop() {
                for (i, j) in [(open, last), (pos, end)] {
                    input
                        .to_mut()
                        .replace_range(i..j, &format!("***{}", " ".repeat(j - i - 3)));
                }
                pairs.insert(open, (info, pos));
            }
        } else if suffix.starts_with(char::is_alphabetic) {
            stack.push((pos, end, suffix.to_owned()));
        }
    }
    (input, pairs)
}

fn group(items: &mut Vec<Block>, pairs: Markers, max: usize) -> Result<()> {
    if pairs.is_empty() {
        return Ok(());
    }
    let mut stack: Vec<(Block, usize)> = vec![];
    for mut n in std::mem::take(items) {
        if matches!(n.event, Md::Rule) {
            if let Some((name, end)) = pairs.get(&n.range.start) {
                ensure!(stack.len() < max, "container nesting exceeds {max}");
                let (kind, label) = name
                    .split_once(char::is_whitespace)
                    .unwrap_or((name.as_str(), ""));
                n.event = Md::Start(Tag::BlockQuote(None));
                n.extension = Some(Extension::Container {
                    kind: kind.to_owned(),
                    label: label.trim().to_owned(),
                });
                stack.push((n, *end));
                continue;
            } else if stack.last().is_some_and(|(_, end)| *end == n.range.start) {
                let (mut open, _) = stack.pop().unwrap();
                open.range.end = n.range.end;
                n = open;
            }
        }
        if let Some((parent, _)) = stack.last_mut() {
            parent.children.push(n);
        } else {
            items.push(n);
        }
    }
    ensure!(stack.is_empty(), "unbalanced Markdown container");
    Ok(())
}

fn literal(value: &str, start: usize) -> Block {
    Block {
        extension: None,
        event: Md::Text(value.to_owned().into()),
        range: start..start + value.len(),
        children: vec![],
        id: None,
    }
}
static INLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"==([^=\n][^\n]*?)==|%%[^\n]*?%%|\^\[([^\]\n]+)\]|#[\p{L}\p{N}_/-]+|[\p{L}\p{N}._%+-]+@[\p{L}\p{N}.-]+\.[A-Za-z]{2,}|https?://[^\s<>()]+"
).unwrap()
});
static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)\^([a-zA-Z0-9_-]+)\s*$").unwrap());

fn annotate(n: Block, p: &Props, blocks: &mut Vec<Block>, defs: &mut Vec<Block>) {
    let Md::Text(value) = &n.event else {
        blocks.push(n);
        return;
    };
    if n.range.len() != value.len() {
        blocks.push(n);
        return;
    }
    let mut at = 0;
    let base = n.range.start;
    for m in INLINE.captures_iter(value) {
        let span = m.get(0).unwrap();
        let text = span.as_str();
        let pos = base + span.start();
        let mut item = literal(text, pos);
        let mut emit = true;
        if let Some(hit) = m.get(1) {
            if !p.boolean("obsidian") {
                continue;
            }
            item.extension = Some(Extension::Highlight);
            item.event = Md::Text(hit.as_str().to_owned().into());
        } else if text.starts_with("%%") {
            if !p.boolean("obsidian") {
                continue;
            }
            emit = false;
        } else if let Some(note) = m.get(2) {
            if !p.boolean("inline_footnotes") {
                continue;
            }
            let id = format!("inline-{}", defs.len() + 1);
            let mut def = literal(text, pos);
            def.event = Md::Start(Tag::FootnoteDefinition(id.clone().into()));
            def.children
                .push(literal(note.as_str(), base + note.start()));
            defs.push(def);
            item.event = Md::FootnoteReference(id.into());
        } else if let Some(tag) = text.strip_prefix('#') {
            if !p.boolean("obsidian")
                || value[..span.start()]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric())
            {
                continue;
            }
            item.extension = Some(Extension::Tag(tag.to_owned()));
        } else {
            let web = text.starts_with("http://") || text.starts_with("https://");
            if !p.boolean(if web { "gfm" } else { "email_autolinks" }) {
                continue;
            }
            let text = if web {
                text.trim_end_matches(['.', ',', ':', ';', '!', '?'])
            } else {
                text
            };
            let url = if web {
                text.to_owned()
            } else {
                format!("mailto:{text}")
            };
            item.event = Md::Start(Tag::Link {
                link_type: LinkType::Autolink,
                dest_url: url.into(),
                title: "".into(),
                id: "".into(),
            });
            item.children = vec![literal(text, pos)];
            item.range.end = pos + text.len();
        }
        if at < span.start() {
            blocks.push(literal(&value[at..span.start()], base + at));
        }
        at = item.range.end - base;
        if emit {
            blocks.push(item);
        }
    }
    if at == 0 {
        blocks.push(n);
    } else if at < value.len() {
        blocks.push(literal(&value[at..], base + at));
    }
}

pub(super) fn finish(
    source: &str,
    p: &Props,
    blocks: &mut Vec<Block>,
    markers: Markers,
    ids: &mut HashMap<String, usize>,
    max: usize,
) -> Result<()> {
    group(blocks, markers, max)?;
    fn walk(
        items: &mut Vec<Block>,
        p: &Props,
        defs: &mut Vec<Block>,
        ids: &mut HashMap<String, usize>,
        depth: usize,
    ) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        ensure!(depth > 0, "Markdown nesting limit reached");
        let mut merged: Vec<Block> = vec![];
        for mut n in std::mem::take(items) {
            match &n.event {
                Md::Text(text) => {
                    if let Some(prev) = merged.last_mut()
                        && prev.range.end == n.range.start
                        && let Md::Text(old) = &mut prev.event
                    {
                        let mut s = std::mem::replace(old, "".into()).into_string();
                        s.push_str(text);
                        *old = s.into();
                        prev.range.end = n.range.end;
                        continue;
                    }
                }
                Md::Start(
                    Tag::CodeBlock(_)
                    | Tag::HtmlBlock
                    | Tag::MetadataBlock(_)
                    | Tag::Link { .. }
                    | Tag::Image { .. },
                ) => {}
                _ => walk(&mut n.children, p, defs, ids, depth - 1)?,
            }
            if matches!(n.event, Md::Start(Tag::Paragraph))
                && p.boolean("block_ids")
                && let Some(last) = n.children.last_mut()
                && let Md::Text(text) = &last.event
                && let Some(cap) = ID.captures(text)
            {
                let id = cap[1].to_owned();
                n.id = Some(unique_id(ids, id));
                let start = cap.get(0).unwrap().start();
                last.range.end = last.range.start + start;
                last.event = Md::Text(text[..start].to_owned().into());
            }
            merged.push(n);
        }
        for n in merged {
            annotate(n, p, items, defs);
        }
        Ok(())
    }
    let mut defs = vec![];
    walk(blocks, p, &mut defs, ids, max + 1)?;
    blocks.extend(defs);
    // Keep the first definition of a label and preserve the definition's
    // original source range when moving it to the notes section.
    let mut known = std::collections::HashSet::new();
    let mut notes = vec![];
    let section = p.boolean("footnotes_section");
    let mut order = HashMap::new();
    fn references(nodes: &[Block], order: &mut HashMap<String, usize>) {
        for n in nodes {
            if let Md::FootnoteReference(id) = &n.event {
                let i = order.len();
                order.entry(id.to_string()).or_insert(i);
            }
            references(&n.children, order);
        }
    }
    references(blocks, &mut order);
    for n in std::mem::take(blocks) {
        if let Md::Start(Tag::FootnoteDefinition(id)) = &n.event {
            if !known.insert(id.to_string()) {
                continue;
            }
            if section {
                notes.push(n);
                continue;
            }
        }
        blocks.push(n);
    }
    notes.sort_by_key(|n| match &n.event {
        Md::Start(Tag::FootnoteDefinition(id)) => {
            order.get(id.as_ref()).copied().unwrap_or(usize::MAX)
        }
        _ => usize::MAX,
    });
    blocks.extend(notes);
    if let Some(n) = blocks.first_mut()
        && matches!(n.event, Md::Start(Tag::MetadataBlock(_)))
        && source.starts_with('\u{feff}')
    {
        n.range.start = 3;
    }
    Ok(())
}

impl Markdown {
    /// Source-order tags, without the leading hash. Excludes fenced code.
    pub fn tags(&self) -> Vec<&str> {
        fn collect<'a>(items: &'a [Block], out: &mut Vec<&'a str>) {
            for n in items {
                if let Some(Extension::Tag(tag)) = &n.extension {
                    out.push(tag);
                }
                collect(&n.children, out);
            }
        }
        let mut tags = vec![];
        collect(&self.blocks, &mut tags);
        tags
    }
    /// Frontmatter scalars and JSON-compatible inline arrays and objects.
    /// Ranges address values in the source and can be edited independently.
    pub fn properties(&self) -> Vec<Property> {
        let mut props = vec![];
        let Some(n) = self
            .blocks
            .first()
            .filter(|n| matches!(n.event, Md::Start(Tag::MetadataBlock(_))))
        else {
            return props;
        };
        let mut offset = n.range.start;
        for line in self.source[n.range.clone()].split_inclusive('\n') {
            let base = offset;
            offset += line.len();
            if line.trim().starts_with('#') {
                continue;
            }
            let Some((name, raw)) = line.trim_end_matches(['\r', '\n']).split_once([':', '='])
            else {
                continue;
            };
            let name = name.trim_end().to_owned();
            if name.is_empty() || name.starts_with(char::is_whitespace) {
                continue;
            }
            let start =
                base + line.find([':', '=']).unwrap() + 1 + raw.len() - raw.trim_start().len();
            let raw = raw.trim();
            let value = if raw.is_empty() || raw == "~" {
                Value::Null
            } else {
                serde_json::from_str(raw)
                    .unwrap_or_else(|_| Value::String(raw.trim_matches('\'').to_owned()))
            };
            props.push(Property {
                name,
                value,
                range: start..start + raw.len(),
            });
        }
        props
    }
}
