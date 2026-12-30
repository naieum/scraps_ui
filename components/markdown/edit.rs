use super::*;
use std::cell::{Cell, RefCell};

/// A reversible, UTF-8 checked edit. An edit refuses to overwrite content
/// which no longer matches the source from which it was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub start: usize,
    pub before: String,
    pub after: String,
}
impl Edit {
    pub fn apply(&self, source: &mut String) -> Result<()> {
        let range = self.start..self.start.saturating_add(self.before.len());
        ensure!(
            source.get(range.clone()) == Some(self.before.as_str()),
            "stale or invalid Markdown edit"
        );
        source.replace_range(range, &self.after);
        Ok(())
    }
    pub fn inverse(&self) -> Self {
        Self {
            start: self.start,
            before: self.after.clone(),
            after: self.before.clone(),
        }
    }
}
impl Markdown {
    pub fn edit(&self, range: Range<usize>, value: impl Into<String>) -> Result<Edit> {
        let Some(before) = self.source.get(range.clone()) else {
            anyhow::bail!("Markdown edit is not on UTF-8 boundaries");
        };
        Ok(Edit {
            start: range.start,
            before: before.to_owned(),
            after: value.into(),
        })
    }
    pub fn replace_block(&self, index: usize, value: impl Into<String>) -> Result<Edit> {
        let Some(block) = self.blocks.get(index) else {
            anyhow::bail!("unknown block {index}");
        };
        self.edit(block.range.clone(), value)
    }
    pub fn split_at(&self, offset: usize) -> Result<Edit> {
        self.edit(offset..offset, "\n\n")
    }
    pub fn insert_after(&self, index: usize, value: &str) -> Result<Edit> {
        let Some(block) = self.blocks.get(index) else {
            anyhow::bail!("unknown block {index}");
        };
        let end = block.range.end;
        self.edit(end..end, format!("\n{value}\n"))
    }
}

struct Draft {
    index: usize,
    original: Rc<Markdown>,
    range: Range<usize>,
    text: Signal<String>,
    revision: Cell<u64>,
}

#[derive(Clone)]
pub(super) struct Session {
    doc: Rc<Markdown>,
    host: Signal<String>,
    active: Signal<Option<Rc<Draft>>>,
    pub(super) root: String,
}
impl Session {
    pub fn active(&self) -> bool {
        self.active.get().is_some()
    }
    pub fn property(&self, prop: Property, prefix: &str) -> Element {
        let field = Signal::new(self.doc.source[prop.range.clone()].to_owned());
        let value = field.clone();
        let this = self.clone();
        let id = format!("{prefix}/property-{}", prop.range.start);
        input(field, "")
            .key(id)
            .h(32.)
            .flex_1()
            .on_event(move |c, e| {
                if !matches!(e, Event::Submit(_) | Event::Blur) {
                    return;
                }
                if let Ok(edit) = this.doc.edit(prop.range.clone(), value.peek())
                    && edit.before != edit.after
                {
                    let mut source = this.host.peek();
                    if edit.apply(&mut source).is_ok() {
                        this.host.set(source.clone());
                        c.send(&this.root, Event::Change(Change::Text(source)));
                    }
                }
            })
    }
    pub fn wrap(&self, index: usize, row: Element, theme: Theme) -> Element {
        let block = &self.doc.blocks[index];
        if matches!(block.event, Md::Start(Tag::MetadataBlock(_)))
            && self.doc.props.boolean("properties_editable")
        {
            return row;
        }
        let this = self.clone();
        if let Some(d) = self.active.peek().filter(|v| v.index == index) {
            let height = (d.text.get().lines().count() as f32 * 23. + 48.).clamp(90., 440.);
            return Editor::code(d.text.clone(), "md")
                .minimap(false)
                .element()
                .h(height)
                .key(format!("{}/active", self.root))
                .autofocus()
                .on_event(move |c, event| match event {
                    Event::Change(Change::Text(s)) => {
                        if d.revision.get() != this.host.revision() {
                            this.active.replace(None);
                            c.stop();
                            return;
                        }
                        let mut source = d.original.source.clone();
                        source.replace_range(d.range.clone(), s);
                        this.host.set(source.clone());
                        d.revision.set(this.host.revision());
                        c.send(&this.root, Event::Change(Change::Text(source)));
                        c.stop();
                    }
                    Event::KeyDown(Key::Escape) | Event::Blur
                        if this.active.peek().is_some_and(|now| Rc::ptr_eq(&now, &d)) =>
                    {
                        this.active.replace(None);
                    }
                    _ => (),
                });
        }
        let mut range = block.range.clone();
        // Keep the paragraph break outside the edit surface. This prevents
        // typing at the end of a block from merging with the following one.
        range.end = range.start
            + self.doc.source[range.clone()]
                .trim_end_matches(['\r', '\n'])
                .len();
        col()
            .tag("editable_block")
            .hover_bg(theme.primary.opacity(0.035))
            .cursor(Cursor::Text)
            .child(row)
            .on_event(move |ctx, e| {
                if !matches!(e, Event::Click) {
                    return;
                }
                let text = Signal::new(this.doc.source[range.clone()].to_owned());
                this.active.replace(Some(Rc::new(Draft {
                    index,
                    range: range.clone(),
                    original: this.doc.clone(),
                    text,
                    revision: Cell::new(this.host.revision()),
                })));
                ctx.blur();
                ctx.stop();
            })
    }
}

/// Click one rich block to edit its Markdown. Each keystroke updates `source`.
/// Press Escape to return to the reading view. Key the props when rendering
/// multiple editors whose order may change.
pub fn block_editor(ui: &Ui, source: Signal<String>, props: Props) -> Result<Element> {
    let props = ui
        .components
        .resolve("markdown", props.set("editing", true))?;
    let key = ui.state_key("markdown", &props);
    editor(ui, source, props, key, None)
}
pub(super) fn editor(
    ui: &Ui,
    source: Signal<String>,
    props: Props,
    key: String,
    resolver: Option<ImageResolver>,
) -> Result<Element> {
    let active = ui.signal::<Option<Rc<Draft>>>(format!("{key}/draft"), None);
    let draft = active.get();
    if draft
        .as_ref()
        .is_some_and(|d| d.revision.get() != source.revision())
    {
        active.replace(None);
    }
    let mut doc = if let Some(d) = active.peek() {
        source.with(|_| ());
        d.original.clone()
    } else {
        cached(ui, &key, source.get(), props)?
    };
    if resolver.is_some() {
        Rc::make_mut(&mut doc).resolver = resolver;
    }
    let root = doc.props.key().unwrap_or(&key).to_owned();
    let editor = Session {
        doc: doc.clone(),
        active,
        host: source,
        root: root.clone(),
    };
    let render = render::Render::new(ui, &doc, key, Some(editor));
    Ok(render.document().key(root))
}

pub(super) fn cached(ui: &Ui, key: &str, source: String, props: Props) -> Result<Rc<Markdown>> {
    let storage = ui
        .state
        .get_or_init(format!("{key}/document"), || {
            Rc::new(RefCell::new(None::<Rc<Markdown>>))
        })
        .peek();
    if let Some(old) = storage.borrow().as_ref()
        && old.source == source
        && old.props.values == props.values
    {
        return Ok(old.clone());
    }
    let result = Rc::new(Markdown::with_props(source, props)?);
    storage.replace(Some(result.clone()));
    Ok(result)
}
