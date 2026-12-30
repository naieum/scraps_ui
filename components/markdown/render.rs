use super::*;
use base64::Engine;
pub(super) struct Render<'a> {
    ui: &'a Ui,
    edit: Option<edit::Session>,
    links: HashMap<String, Vec<usize>>,
    pub doc: &'a Markdown,
    pub p: &'a Props,
    pub theme: Theme,
    pub prefix: String,
    pub size: f32,
}
fn emoji(s: &str) -> String {
    let mut tail = s;
    let mut out = String::new();
    while let Some((before, after)) = tail.split_once(':') {
        out.push_str(before);
        if let Some((short, rest)) = after.split_once(':')
            && let Some(e) = emojis::get_by_shortcode(short)
        {
            out.push_str(e.as_str());
            tail = rest;
        } else {
            out.push(':');
            tail = after;
        }
    }
    out.push_str(tail);
    out
}
impl<'a> Render<'a> {
    pub(super) fn new(
        ui: &'a Ui,
        doc: &'a Markdown,
        prefix: String,
        edit: Option<edit::Session>,
    ) -> Self {
        let mut links = HashMap::new();
        fn refs(items: &[Block], row: usize, links: &mut HashMap<String, Vec<usize>>) {
            for n in items {
                if let Md::FootnoteReference(id) = &n.event {
                    let rows = links.entry(id.to_string()).or_default();
                    if rows.last() != Some(&row) {
                        rows.push(row);
                    }
                }
                refs(&n.children, row, links);
            }
        }
        for (row, n) in doc.blocks.iter().enumerate() {
            refs(std::slice::from_ref(n), row, &mut links);
        }
        Self {
            ui,
            doc,
            p: &doc.props,
            theme: ui.theme,
            prefix,
            size: doc.props.positive("size", 15.),
            edit,
            links,
        }
    }
    fn id(&self, name: &str) -> String {
        format!("{}/{}", self.prefix, name)
    }
    fn label(&self, s: &str, span: &Span, out: &mut String, spans: &mut Vec<Span>) {
        if s.is_empty() {
            return;
        }
        let start = out.len();
        out.push_str(s);
        let mut add = |range: Range<usize>, matched: bool| {
            if range.is_empty() {
                return;
            }
            let mut v = span.clone();
            if matched {
                v.background = Some(self.theme.primary.opacity(0.38));
            }
            if v != Span::default() {
                v.range = (start + range.start)..(start + range.end);
                spans.push(v);
            }
        };
        let mut at = 0;
        if self.p.boolean("search_highlight")
            && let Some(re) = &self.doc.search
        {
            for m in re.find_iter(s) {
                add(at..m.start(), false);
                add(m.range(), true);
                at = m.end();
            }
        }
        add(at..s.len(), false);
    }
    fn flatten(&self, nodes: &[Block], base: &Span, out: &mut String, spans: &mut Vec<Span>) {
        for node in nodes {
            let mut style = base.clone();
            let t = self.theme;
            match &node.extension {
                Some(Extension::Highlight) => style.background = Some(t.primary.opacity(0.25)),
                Some(Extension::Tag(_)) => {
                    style.color = Some(t.primary);
                    style.weight = Some(600);
                }
                _ => (),
            }
            let s = match &node.event {
                Md::Start(Tag::Strong) => {
                    style.weight = Some(700);
                    None
                }
                Md::Start(Tag::Emphasis) => {
                    style.italic = true;
                    None
                }
                Md::Start(Tag::Strikethrough) => {
                    style.strike = true;
                    None
                }
                Md::Start(Tag::Superscript) => Some(math::script(&node.plain(), true)),
                Md::Start(Tag::Subscript) => Some(math::script(&node.plain(), false)),
                Md::Start(Tag::Link {
                    dest_url,
                    link_type,
                    ..
                }) => {
                    let email = matches!(link_type, pulldown_cmark::LinkType::Email);
                    if !email || self.p.boolean("email_autolinks") {
                        style.underline = true;
                        style.color = Some(t.primary);
                        let link = if email {
                            format!("mailto:{dest_url}")
                        } else if let Some(k) = dest_url.strip_prefix('#') {
                            format!("bui:#{}", self.id(k.trim_start_matches('^')))
                        } else {
                            dest_url.to_string()
                        };
                        style.link = Some(link.into());
                    }
                    None
                }
                Md::Text(s) => Some(if self.p.boolean("emoji") && s.contains(':') {
                    emoji(s)
                } else {
                    s.to_string()
                }),
                Md::Code(s) => {
                    style.mono = true;
                    style.color = Some(t.primary);
                    style.background = Some(t.primary.opacity(0.09));
                    Some(s.to_string())
                }
                Md::InlineMath(s) | Md::DisplayMath(s) => {
                    style.italic = true;
                    Some(if self.p.boolean("math_typeset") {
                        math::inline(s)
                    } else {
                        s.to_string()
                    })
                }
                Md::HardBreak => Some("\n".into()),
                Md::SoftBreak => Some(" ".into()),
                Md::InlineHtml(s) | Md::Html(s) if self.p.boolean("html") => {
                    if s.trim().starts_with("<br") {
                        Some("\n".into())
                    } else {
                        Some(strip_tags(s))
                    }
                }
                Md::TaskListMarker(checked) => {
                    style.color = Some(t.primary);
                    Some(if *checked { "☑  " } else { "☐  " }.into())
                }
                Md::FootnoteReference(ref_id) => {
                    style.link = Some(format!("bui:#{}", self.id(&format!("$fn-{ref_id}"))).into());
                    style.color = Some(t.primary);
                    Some(format!("[{ref_id}]"))
                }
                _ => None,
            };
            if let Some(s) = s {
                self.label(&s, &style, out, spans);
            } else {
                self.flatten(&node.children, &style, out, spans);
            }
        }
    }
    fn rich(&self, nodes: &[Block], size: f32, weight: u16, align: TextAlign) -> Element {
        let mut s = String::new();
        let mut spans = vec![];
        self.flatten(nodes, &Span::default(), &mut s, &mut spans);
        let mut style = TextStyle::new(size, self.theme.fg).align(align);
        style.weight = weight;
        let line = self.p.positive("line_height", 1.6);
        style.line_height = if line <= 4. { line * size } else { line };
        if weight >= 650 {
            style.line_height = style.line_height.min(size * 1.32);
        }
        let rich = Text {
            value: s.into(),
            style,
            spans,
        };
        if self.p.boolean("selectable") || rich.spans.iter().any(|s| s.link.is_some()) {
            selectable(rich)
        } else {
            text(rich)
        }
    }
    fn picture(&self, n: &Block, src: &str) -> Element {
        let pic = if let Some(rest) = src.strip_prefix("data:image/") {
            rest.split_once(";base64,")
                .filter(|(kind, data)| {
                    self.p.boolean("image_allow_data")
                        && data.len() <= 16_777_216
                        && (*kind != "svg+xml" || self.p.boolean("image_allow_svg"))
                })
                .and_then(|(_, data)| base64::engine::general_purpose::STANDARD.decode(data).ok())
                .and_then(|bytes| Image::decode(&bytes).ok())
        } else if self.p.boolean("image_allow_remote") || !src.contains("://") {
            self.doc.resolver.as_ref().and_then(|r| r(src))
        } else {
            None
        };
        if let Some(im) = pic {
            let ratio = im.width() as f32 / im.height() as f32;
            image(im, Fit::Contain)
                .max_w(pct(100.))
                .h(crate::AUTO)
                .aspect_ratio(ratio)
                .rounded(6.)
        } else {
            text(format!("▧  {}", n.plain()))
                .text_color(self.theme.fg_muted)
                .tooltip(src, 0.3)
        }
    }
    fn paragraph(&self, nodes: &[Block]) -> Element {
        let mut chunks = vec![];
        let mut start = 0;
        let line = |items: &[Block]| self.rich(items, self.size, 400, TextAlign::Start);
        for (i, node) in nodes.iter().enumerate() {
            let piece = match &node.event {
                Md::Start(Tag::Image { dest_url, .. }) => self.picture(node, dest_url),
                Md::DisplayMath(s) if self.p.boolean("math_typeset") => {
                    math::display(s, self.size * 1.15, self.theme)
                }
                _ => continue,
            };
            if start < i {
                chunks.push(line(&nodes[start..i]));
            }
            chunks.push(piece);
            start = i + 1;
        }
        if chunks.is_empty() {
            return line(nodes);
        }
        if start < nodes.len() {
            chunks.push(line(&nodes[start..]));
        }
        col().gap(6.).children(chunks)
    }
    fn code(&self, n: &Block, language: &str) -> Element {
        let t = self.theme;
        let source = n.plain().trim_end_matches('\n').to_owned();
        let size = self.size * self.p.positive("code_scale", 0.9);
        let mut title = row()
            .items_center()
            .px(12.)
            .h(32.)
            .bg(t.surface_alt)
            .child(
                text(if language.is_empty() {
                    "Code"
                } else {
                    language
                })
                .text_size(12.)
                .text_color(t.fg_muted)
                .mono(),
            )
            .child(spacer());
        if self.p.boolean("copy_button") {
            let value = source.clone();
            title = title.child(
                text("Copy")
                    .text_size(12.)
                    .weight(600)
                    .text_color(t.primary)
                    .focusable()
                    .cursor(Cursor::Pointer)
                    .on_click(move |c| {
                        c.copy(value.clone());
                        c.stop();
                    }),
            );
        }
        let mut content = Text::styled(source.as_str(), TextStyle::new(size, t.fg).mono());
        if self.p.string("code_family") != "monospace" {
            content.style.family = self.p.string("code_family").into();
        }
        content.style.wrap = self.p.boolean("code_wrap");
        if self.p.boolean("highlight") {
            content.spans = crate::editor::highlight(&source, language, t);
        }
        let mut body = row().p(12.).items_start().gap(14.);
        if self.p.boolean("line_numbers") {
            let lines = (1..=source.lines().count())
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            body = body.child(
                text(lines)
                    .shrink(0.)
                    .mono()
                    .text_size(size)
                    .text_color(t.fg_muted)
                    .text_align(TextAlign::Right),
            );
        }
        let wrap = content.style.wrap;
        let content = if self.p.boolean("selectable") {
            selectable(content)
        } else {
            text(content)
        };
        body = body.child(if wrap {
            content.flex_1()
        } else {
            content.shrink(0.)
        });
        let max = self.p.number("code_max_height");
        if max > 0. {
            body = body.max_h(max).scroll(ScrollOptions {
                axis: if wrap { Axis::Vertical } else { Axis::Both },
                ..Default::default()
            });
        } else if !wrap {
            body = body.scroll_x();
        }
        col()
            .tag("code_block")
            .clip()
            .rounded(9.)
            .border(1., t.border)
            .bg(t.surface)
            .child(title)
            .child(body)
    }

    fn table(&self, n: &Block, align: &[Alignment]) -> Element {
        let t = self.theme;
        let mut grid = div()
            .tag("table")
            .grid_cols(align.len() as u16)
            .gap(1.)
            .bg(t.border)
            .p(1.)
            .rounded(6.)
            .clip();
        for row in &n.children {
            let head = matches!(row.event, Md::Start(Tag::TableHead));
            for (cell, align) in row.children.iter().zip(align) {
                let alignment = match align {
                    Alignment::Right => TextAlign::Right,
                    Alignment::Center => TextAlign::Center,
                    _ => TextAlign::Left,
                };
                let label = self.rich(
                    &cell.children,
                    self.size * 0.94,
                    if head { 650 } else { 400 },
                    alignment,
                );
                grid = grid.child(
                    col()
                        .bg(if head { t.surface_alt } else { t.surface })
                        .min_w(0.)
                        .px(10.)
                        .py(6.)
                        .justify_center()
                        .child(label),
                );
            }
        }
        grid
    }
    fn blocks(&self, nodes: &[Block]) -> Element {
        let mut body = col().gap(self.size * 0.57).min_w(0.);
        let mut inline = 0;
        for (i, n) in nodes.iter().enumerate() {
            let block = match &n.event {
                Md::Start(Tag::Paragraph) => self.paragraph(&n.children),
                Md::Start(Tag::Heading { level, .. }) => {
                    let size = self.size * [1.88, 1.52, 1.28, 1.16, 1.07, 1.][*level as usize - 1];
                    let id = n.id.as_deref().unwrap_or_default();
                    let label = self
                        .rich(&n.children, size, 700, TextAlign::Start)
                        .min_w(0.);
                    let mut title = row()
                        .tag("heading")
                        .items_center()
                        .gap(8.)
                        .key(self.id(id))
                        .child(label);
                    if self.p.boolean("heading_permalinks") {
                        let link = format!("#{id}");
                        title = title.child(
                            text("#")
                                .text_size(size)
                                .text_color(self.theme.fg_muted)
                                .cursor(Cursor::Pointer)
                                .on_click(move |c| c.copy(link.clone())),
                        );
                    }
                    title
                }
                Md::Start(Tag::BlockQuote(kind)) => {
                    let color = match kind {
                        Some(BlockQuoteKind::Warning | BlockQuoteKind::Caution) => {
                            self.theme.danger
                        }
                        Some(BlockQuoteKind::Tip) => self.theme.success,
                        _ => self.theme.primary,
                    };
                    let mut panel = col().gap(5.).p(12.).flex_1();
                    let container = matches!(&n.extension, Some(Extension::Container { .. }));
                    if let Some(Extension::Container { kind, label }) = &n.extension {
                        panel = panel.child(
                            text(if label.is_empty() {
                                kind.clone()
                            } else {
                                label.clone()
                            })
                            .text_color(color)
                            .bold(),
                        );
                    } else if let Some(k) = kind {
                        let icon = if self.p.boolean("callout_icons") {
                            "◆  "
                        } else {
                            ""
                        };
                        panel = panel.child(text(format!("{icon}{k:?}")).text_color(color).bold());
                    }
                    row()
                        .tag(if container { "container" } else { "blockquote" })
                        .rounded(6.)
                        .clip()
                        .bg(color.opacity(0.085))
                        .child(div().w(3.).bg(color))
                        .child(panel.child(self.blocks(&n.children)))
                }
                Md::Start(Tag::List(first)) => {
                    col()
                        .tag("list")
                        .gap(5.)
                        .children(n.children.iter().enumerate().map(|(index, item)| {
                            let marker = match first {
                                Some(start) => format!("{}.", start.saturating_add(index as u64)),
                                None if item
                                    .children
                                    .first()
                                    .is_some_and(|c| matches!(c.event, Md::TaskListMarker(_))) =>
                                {
                                    String::new()
                                }
                                None => "•".to_owned(),
                            };
                            row()
                                .items_start()
                                .gap(8.)
                                .child(
                                    text(marker)
                                        .text_size(self.size)
                                        .text_color(self.theme.fg_muted)
                                        .w(if first.is_some() { 30. } else { 12. })
                                        .text_align(TextAlign::Right),
                                )
                                .child(self.blocks(&item.children).flex_1())
                        }))
                }
                Md::Start(Tag::CodeBlock(kind)) => self.code(
                    n,
                    match kind {
                        CodeBlockKind::Indented => "",
                        CodeBlockKind::Fenced(s) => s.split_whitespace().next().unwrap_or(""),
                    },
                ),
                Md::Start(Tag::Table(align)) => self.table(n, align),
                Md::Start(Tag::HtmlBlock) => {
                    if self.p.boolean("html") {
                        text(strip_tags(&n.plain())).text_size(self.size)
                    } else {
                        div()
                    }
                }
                Md::Start(Tag::MetadataBlock(_)) => {
                    if self.p.boolean("show_properties") {
                        col()
                            .tag("properties")
                            .p(10.)
                            .rounded(7.)
                            .bg(self.theme.surface)
                            .gap(5.)
                            .children(self.doc.properties().into_iter().map(|prop| {
                                let name = prop.name.clone();
                                let field = if self.p.boolean("properties_editable")
                                    && let Some(edit) = &self.edit
                                {
                                    edit.property(prop, &self.prefix)
                                } else {
                                    text(&self.doc.source[prop.range]).flex_1()
                                };
                                row()
                                    .gap(10.)
                                    .items_center()
                                    .child(text(name).text_color(self.theme.fg_muted).w(104.))
                                    .child(field)
                            }))
                    } else {
                        div()
                    }
                }
                Md::Start(Tag::DefinitionList) => self.blocks(&n.children),
                Md::Start(Tag::DefinitionListTitle) => {
                    self.rich(&n.children, self.size, 650, TextAlign::Left)
                }
                Md::Start(Tag::DefinitionListDefinition) => self.blocks(&n.children).pl(18.),
                Md::Start(Tag::FootnoteDefinition(id)) => {
                    let key = self.id(&format!("$fn-{id}"));
                    let mut item = row()
                        .key(key)
                        .tag("footnote")
                        .gap(10.)
                        .child(text(format!("[{id}]")).text_color(self.theme.primary))
                        .child(self.blocks(&n.children).flex_1());
                    if self.p.boolean("show_footnote_backrefs")
                        && let Some(indices) = self.links.get(id.as_ref())
                    {
                        for (j, i) in indices.iter().enumerate() {
                            let target = self.row_key(*i);
                            let back = if j == 0 {
                                "↩".to_owned()
                            } else {
                                format!("↩{}", j + 1)
                            };
                            item = item.child(
                                text(back)
                                    .tag("backref")
                                    .text_color(self.theme.primary)
                                    .on_click(move |c| c.reveal(target.clone())),
                            );
                        }
                    }
                    item
                }
                Md::Rule => div().h(1.).bg(self.theme.border).my(6.),
                _ => continue,
            };
            if i > inline {
                body = body.child(self.paragraph(&nodes[inline..i]).shrink(0.));
            }
            let block = if let Some(id) = &n.id
                && block.key.is_none()
            {
                block.key(self.id(id))
            } else {
                block
            };
            body = body.child(block.shrink(0.));
            inline = i + 1;
        }
        if inline < nodes.len() {
            body = body.child(self.paragraph(&nodes[inline..]).shrink(0.));
        }
        body
    }
    fn row_key(&self, index: usize) -> String {
        self.id(&format!("$block-{index}"))
    }
    fn row(&self, i: usize) -> Element {
        let block = &self.doc.blocks[i];
        let mut item = self.blocks(std::slice::from_ref(block));
        if let Some(editor) = &self.edit
            && (self.p.boolean("editing") || self.p.boolean("live_preview"))
        {
            item = editor.wrap(i, item, self.theme);
        }
        let mut row = col().min_w(0.).key(self.row_key(i)).shrink(0.);
        if self.p.boolean("footnotes_section")
            && matches!(block.event, Md::Start(Tag::FootnoteDefinition(_)))
            && (i == 0
                || !matches!(
                    self.doc.blocks[i - 1].event,
                    Md::Start(Tag::FootnoteDefinition(_))
                ))
        {
            row = row
                .gap(8.)
                .child(div().tag("footnotes").h(1.).bg(self.theme.border));
        }
        row.child(item)
    }
    fn header(&self) -> Option<Element> {
        let mut header = col().gap(8.).shrink(0.);
        if let Some(edit) = &self.edit
            && (self.p.boolean("editing") || self.p.boolean("live_preview"))
        {
            let hint = self.p.string(if edit.active() {
                "edit_hint_active"
            } else {
                "edit_hint"
            });
            if !hint.is_empty() {
                header = header.child(
                    text(hint)
                        .tag("edit_hint")
                        .text_size(self.size * 0.86)
                        .text_color(self.theme.fg_muted),
                );
            }
        }
        if self.p.boolean("toc") {
            let active = self.ui.signal(self.id("$active"), String::new());
            let highlight = self.p.boolean("show_outline_active");
            header = header.child(col().tag("outline").gap(4.).shrink(0.).children(
                self.doc.headings.iter().map(|h| {
                    let id = self.id(&h.id);
                    let check = id.clone();
                    let set = active.clone();
                    let selected = active.clone();
                    let t = self.theme;
                    text(&*h.text)
                        .text_color(t.primary)
                        .pl((h.level - 1) as f32 * 12.)
                        .rounded(3.)
                        .cursor(Cursor::Pointer)
                        .bind(move |e| {
                            if highlight {
                                e.visual.fill = if selected.get() == check {
                                    t.primary.opacity(0.13)
                                } else {
                                    Color::TRANSPARENT
                                }
                                .into();
                            }
                        })
                        .on_click(move |c| {
                            set.set(id.clone());
                            c.reveal(id.clone());
                        })
                }),
            ));
        }
        (!header.children.is_empty()).then_some(header)
    }
    pub(super) fn document(&self) -> Element {
        let gap = self.size * 0.57;
        let header = self.header();
        let virtualized = self.p.boolean("virtualize");
        let mut layout = if virtualized {
            let offset = usize::from(header.is_some());
            let mut keys = HashMap::new();
            for (i, block) in self.doc.blocks.iter().enumerate() {
                if let Some(id) = &block.id {
                    keys.insert(self.id(id), i + offset);
                }
                if let Md::Start(Tag::FootnoteDefinition(id)) = &block.event {
                    keys.insert(self.id(&format!("$fn-{id}")), i + offset);
                }
            }
            let start = self.id("$block-");
            let revision = crate::element::id(&self.doc.source)
                ^ self.p.number("style_version").to_bits() as u64
                ^ (u64::from(self.size.to_bits()) << 32);
            let mut header = header;
            VirtualColumn::new(
                self.id("$scroll"),
                self.doc.blocks.len() + offset,
                self.size * 2.5,
            )
            .overscan(super::super::shared::num(self.p, "virtual_overscan", 400.))
            .revision(revision)
            .locate(move |key| {
                keys.get(key).copied().or_else(|| {
                    key.strip_prefix(&start)?
                        .parse::<usize>()
                        .ok()?
                        .checked_add(offset)
                })
            })
            .element(self.ui, |i| {
                if i < offset {
                    return header.take().unwrap().pb(gap);
                }
                self.row(i - offset).pb(gap)
            })
            .tag("markdown")
        } else {
            let mut layout = col().tag("markdown").gap(gap);
            if let Some(header) = header {
                layout = layout.child(header);
            }
            layout.children((0..self.doc.blocks.len()).map(|i| self.row(i)))
        };
        if self.p.boolean("streaming") {
            let color = self
                .p
                .color("streaming_color", self.theme, self.theme.primary);
            let caret = match self.p.string("streaming_caret") {
                "line" => "│",
                "dots" => "…",
                "none" => "",
                _ => "▍",
            };
            let mut tail = text(caret).text_size(self.size).text_color(color);
            if !self.p.string("streaming_svg").is_empty()
                && let Ok(im) = Image::svg(self.p.string("streaming_svg").as_bytes(), None)
            {
                tail = image(im, Fit::Contain).size(
                    self.p.positive("streaming_svg_width", self.size),
                    self.p.positive("streaming_svg_height", self.size),
                );
            }
            layout = layout.child(tail.motion(|e, c| {
                e.visual.opacity = Some(0.6 + 0.4 * (c.age * 6.).sin());
                c.animate(24.);
            }));
        }
        if self.p.number("max_width") > 0. {
            layout = layout.max_w(self.p.number("max_width"));
        }
        if self.p.boolean("scroll") || self.p.boolean("virtualize") {
            layout = layout.scroll(ScrollOptions {
                auto_bottom: self.p.boolean("streaming"),
                ..Default::default()
            });
            if self.p.number("virtual_height") > 0. {
                layout = layout.h(self.p.number("virtual_height"));
            }
            if self.p.number("virtual_width") > 0. {
                layout = layout.w(self.p.number("virtual_width"));
            }
        }
        layout
    }
}
fn strip_tags(s: &str) -> String {
    let mut in_tag = false;
    s.chars()
        .filter(|c| match c {
            '<' => {
                in_tag = true;
                false
            }
            '>' => {
                in_tag = false;
                false
            }
            _ => !in_tag,
        })
        .collect::<String>()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
