use crate::prelude::*;
use anyhow::Result;
use anyhow::ensure;
use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event as Md, Options, Parser, Tag};
use std::{collections::HashMap, ops::Range, rc::Rc};
mod extensions;
mod math;
mod render;
pub use extensions::{Extension, Property};
mod edit;
pub use edit::{Edit, block_editor};
type ImageResolver = Rc<dyn Fn(&str) -> Option<Image>>;
#[derive(Clone, Debug)]
pub struct Heading {
    pub text: String,
    pub id: String,
    pub level: usize,
    pub range: Range<usize>,
}
#[derive(Clone, Debug)]
pub struct Block {
    pub extension: Option<Extension>,
    pub event: Md<'static>,
    pub range: Range<usize>,
    pub children: Vec<Block>,
    pub id: Option<String>,
}
impl Block {
    pub fn plain(&self) -> String {
        match &self.event {
            Md::Text(s)
            | Md::Code(s)
            | Md::DisplayMath(s)
            | Md::InlineMath(s)
            | Md::Html(s)
            | Md::InlineHtml(s) => s.to_string(),
            Md::SoftBreak | Md::HardBreak => "\n".into(),
            _ => self.children.iter().map(Block::plain).collect(),
        }
    }
}
#[derive(Clone)]
pub struct Markdown {
    pub source: String,
    pub blocks: Vec<Block>,
    pub headings: Vec<Heading>,
    pub props: Props,
    resolver: Option<ImageResolver>,
    search: Option<regex::Regex>,
}
// Reserve each emitted identifier as well as the original stem. For example,
// the headings "A", "A-1", "A" need three distinct retained keys.
fn unique_id(ids: &mut HashMap<String, usize>, mut stem: String) -> String {
    if stem.is_empty() {
        stem.push_str("section");
    }
    if stem.starts_with('$') {
        stem.insert(0, '_');
    }
    let Some(mut suffix) = ids.get(&stem).copied() else {
        ids.insert(stem.clone(), 1);
        return stem;
    };
    loop {
        let candidate = format!("{stem}-{suffix}");
        suffix += 1;
        if !ids.contains_key(&candidate) {
            ids.insert(stem, suffix);
            ids.insert(candidate.clone(), 1);
            return candidate;
        }
    }
}
fn options(p: &Props) -> Options {
    let mut o = Options::empty();
    for (key, opt) in [
        (
            "gfm",
            Options::ENABLE_TABLES
                | Options::ENABLE_GFM
                | Options::ENABLE_TASKLISTS
                | Options::ENABLE_STRIKETHROUGH
                | Options::ENABLE_FOOTNOTES,
        ),
        ("smart_punctuation", Options::ENABLE_SMART_PUNCTUATION),
        ("heading_attributes", Options::ENABLE_HEADING_ATTRIBUTES),
        (
            "frontmatter",
            Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
                | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS,
        ),
        ("math", Options::ENABLE_MATH),
        ("definitions", Options::ENABLE_DEFINITION_LIST),
        (
            "super_script",
            Options::ENABLE_SUPERSCRIPT | Options::ENABLE_SUBSCRIPT,
        ),
        ("obsidian", Options::ENABLE_WIKILINKS),
    ] {
        if p.boolean(key) {
            o |= opt;
        }
    }
    o
}
impl Markdown {
    pub fn parse(source: impl Into<String>) -> Result<Self> {
        Self::with_props(source, Props::new())
    }
    pub fn with_props(source: impl Into<String>, props: Props) -> Result<Self> {
        let props = Registry::builtins().resolve("markdown", props)?;
        let max_depth = (props.positive("max_depth", 32.) as usize).clamp(1, 128);
        let max_columns = (props.positive("max_columns", 64.) as usize).clamp(1, 256);
        let source = source.into();
        let mut stack: Vec<Block> = Vec::new();
        let mut headings = vec![];
        let mut ids = HashMap::new();
        let mut blocks = Vec::new();
        // Ignore a UTF-8 byte order mark while keeping all edit offsets in
        // coordinates of the original source, including its three-byte prefix.
        let doc = source.strip_prefix('\u{feff}').unwrap_or(&source);
        let base = source.len() - doc.len();
        let (input, directives) = extensions::directives(doc, &props);
        let directives = directives
            .into_iter()
            .map(|(i, (name, j))| (base + i, (name, base + j)))
            .collect();
        for (event, range) in Parser::new_ext(&input, options(&props)).into_offset_iter() {
            let range = (range.start + base)..(range.end + base);
            let item = match event.into_static() {
                Md::End(_) => {
                    let mut block = stack.pop().expect("balanced CommonMark events");
                    block.range.end = range.end;
                    if let Md::Start(Tag::Heading { level, id, .. }) = &block.event {
                        let text = block.plain();
                        let slug = id.as_ref().map(ToString::to_string).unwrap_or_else(|| {
                            text.to_lowercase()
                                .split_whitespace()
                                .map(|s| {
                                    s.chars()
                                        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
                                        .collect::<String>()
                                })
                                .collect::<Vec<_>>()
                                .join("-")
                        });
                        let id = unique_id(&mut ids, slug);
                        block.id = Some(id.clone());
                        headings.push(Heading {
                            text,
                            id,
                            level: *level as usize,
                            range: block.range.clone(),
                        });
                    }
                    block
                }
                event @ Md::Start(_) => {
                    ensure!(
                        stack.len() < max_depth,
                        "Markdown nesting exceeds {max_depth}"
                    );
                    if let Md::Start(Tag::Table(cols)) = &event {
                        ensure!(
                            cols.len() <= max_columns,
                            "table has more than {max_columns} columns"
                        );
                    }
                    stack.push(Block {
                        extension: None,
                        event,
                        range,
                        children: vec![],
                        id: None,
                    });
                    continue;
                }
                event => Block {
                    extension: None,
                    event,
                    range,
                    children: vec![],
                    id: None,
                },
            };
            if let Some(parent) = stack.last_mut() {
                parent.children.push(item);
            } else {
                blocks.push(item);
            }
        }
        extensions::finish(
            &source,
            &props,
            &mut blocks,
            directives,
            &mut ids,
            max_depth,
        )?;
        let query = props.string("search_query");
        let search = if query.is_empty() {
            None
        } else {
            Some(
                regex::RegexBuilder::new(&regex::escape(query))
                    .case_insensitive(!props.boolean("search_case_sensitive"))
                    .build()?,
            )
        };
        Ok(Self {
            source,
            blocks,
            headings,
            props,
            resolver: None,
            search,
        })
    }
    /// Applications decide which external images, if any, to resolve.
    pub fn images(mut self, resolver: impl Fn(&str) -> Option<Image> + 'static) -> Self {
        self.resolver = Some(Rc::new(resolver));
        self
    }
    pub fn matches(&self) -> Vec<Range<usize>> {
        self.search
            .iter()
            .flat_map(|r| r.find_iter(&self.source).map(|m| m.range()))
            .collect()
    }
    /// Mount the document. Editable documents retain a source signal under
    /// `markdown/<key>/source`. For an externally controlled signal, use
    /// [block_editor] or [Self::editor] instead.
    pub fn element(&self, ui: &Ui) -> Element {
        let prefix = ui.state_key("markdown", &self.props);
        if editable(&self.props) {
            let value = ui
                .state
                .get_or_init(format!("{prefix}/source"), || self.source.clone());
            return edit::editor(ui, value, self.props.clone(), prefix, self.resolver.clone())
                .unwrap_or_else(|e| text(e.to_string()).text_color(ui.theme.danger));
        }
        render::Render::new(ui, self, prefix, None).document()
    }

    /// Render editable blocks from a host-owned source with this document's
    /// style, extension settings and image resolver.
    pub fn editor(&self, ui: &Ui, source: Signal<String>) -> Result<Element> {
        let prefix = ui.state_key("markdown", &self.props);
        edit::editor(
            ui,
            source,
            self.props.clone().set("editing", true),
            prefix,
            self.resolver.clone(),
        )
    }
}
pub fn markdown(ui: &Ui, source: impl Into<String>) -> Element {
    Markdown::parse(source)
        .map(|m| m.element(ui))
        .unwrap_or_else(|e| text(e.to_string()).text_color(ui.theme.danger))
}
/// A signal-backed Markdown editor and preview. Source, selections and undo state live in the host.
pub fn markdown_editor(ui: &Ui, source: Signal<String>, live: bool) -> Element {
    let e = code_editor(source.clone(), "md").flex_1();
    if live {
        row().gap(12.).child(e).child(
            col()
                .flex_1()
                .scroll_y()
                .child(markdown(ui, source.get()).shrink(0.)),
        )
    } else {
        e
    }
}
fn editable(p: &Props) -> bool {
    p.boolean("editing") || p.boolean("live_preview") || p.boolean("properties_editable")
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let key = ui.state_key("markdown", p);
    let mut props = p.clone();
    props.values.remove("source");
    let source = p.string("source").to_owned();
    if editable(p) {
        let value = p.signal(ui, format!("{key}/source"), "source", source);
        return edit::editor(ui, value, props, key, None);
    }
    let doc = edit::cached(ui, &key, source, props)?;
    Ok(render::Render::new(ui, &doc, key, None).document())
}
