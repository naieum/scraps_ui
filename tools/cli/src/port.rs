//! Translate local HTML into a standalone native view. No JavaScript, network
//! access or executable components are enabled by this importer.
use crate::css::{self, Sheet, Style};
use anyhow::{Context, Result, ensure};
use scraper::{ElementRef, Html, Node, Selector};
use scraps_ui::{
    animation::{Timing, css::split},
    document::{Action, declaration},
    prelude::*,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

static TAGS: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../registry/tags.json")).unwrap());
static PROPERTIES: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../registry/properties.json")).unwrap());
pub fn property(key: &str) -> &'static Value {
    &PROPERTIES["properties"][key]
}
fn role(tag: &str, name: &str) -> bool {
    TAGS["tags"][tag]["roles"]
        .as_array()
        .is_some_and(|v| v.iter().any(|s| s == name))
}
#[derive(Debug, Serialize)]
pub struct Gap {
    selector: String,
    property: String,
    value: String,
    reason: String,
}
impl Gap {
    pub fn new(sel: &str, key: &str, value: &str, reason: &str) -> Self {
        Self {
            selector: sel.into(),
            property: key.into(),
            value: value.into(),
            reason: reason.into(),
        }
    }
}
#[derive(Debug)]
pub struct Output {
    pub document: Document,
    pub gaps: Vec<Gap>,
    pub inputs: Vec<PathBuf>,
}
fn words(s: &str) -> String {
    s.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}
fn inlines(e: ElementRef<'_>, out: &mut String, depth: usize) -> Result<()> {
    ensure!(depth < 100, "inline nesting too deep");
    let tag = e.value().name();
    if role(tag, "skip") {
        return Ok(());
    }
    if tag == "br" {
        out.push_str("  \n");
        return Ok(());
    }
    let marker = &TAGS["inline_markdown"][tag];
    out.push_str(marker["open"].as_str().unwrap_or_default());
    for child in e.children() {
        if let Some(el) = ElementRef::wrap(child) {
            inlines(el, out, depth + 1)?;
        } else if let Node::Text(t) = child.value() {
            let text = &**t;
            if text.starts_with(char::is_whitespace) && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            out.push_str(&words(text));
            if text.ends_with(char::is_whitespace) && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
        }
    }
    out.push_str(marker["close"].as_str().unwrap_or_default());
    if tag == "a" {
        let href = e.attr("href").unwrap_or_default();
        let _ = write!(
            out,
            "({}{})",
            if href.starts_with('#') { "bui:" } else { "" },
            href.replace(')', "%29")
        );
    }
    Ok(())
}
fn local(base: &Path, src: &str) -> Result<PathBuf> {
    let name = src.split(['?', '#']).next().unwrap_or_default();
    ensure!(
        !name.is_empty() && !name.contains(':') && !name.starts_with('/'),
        "expected relative file"
    );
    let file = base.join(name).canonicalize()?;
    ensure!(
        file.starts_with(base) && file.is_file(),
        "outside HTML folder or non-file"
    );
    Ok(file)
}
fn plain(s: &str) -> ViewNode {
    ViewNode::new("text")
        .prop("value", s)
        .prop("markdown", false)
        .prop("selectable", false)
}
fn text_style(key: &str) -> bool {
    matches!(
        key,
        "color"
            | "font-size"
            | "font-family"
            | "font-weight"
            | "font-style"
            | "letter-spacing"
            | "text-align"
            | "line-height"
            | "white-space"
            | "text-overflow"
    )
}
struct Importer<'a> {
    base: &'a Path,
    sheet: Sheet,
    inputs: Vec<PathBuf>,
    gaps: Vec<Gap>,
    ids: HashSet<String>,
}
impl Importer<'_> {
    fn apply(&mut self, sel: &str, node: &mut ViewNode, style: &Style) -> Result<()> {
        for (k, v) in style {
            if k.starts_with("--") || k == "list-style" && v == "none" {
                continue;
            }
            if k == "animation" {
                for timing in split(v, ',')? {
                    if timing == "none" {
                        continue;
                    }
                    let clip = (|| {
                        let name = Timing::shorthand(timing)?
                            .1
                            .context("missing animation name")?;
                        let rules = self
                            .sheet
                            .animations
                            .get(&name)
                            .context("missing @keyframes")?;
                        css::animation(&name, rules, timing)
                    })();
                    match clip {
                        Ok(data) => node.clips.push(data),
                        Err(err) => self.gaps.push(Gap::new(sel, k, v, &err.to_string())),
                    }
                }
                continue;
            }
            if let Err(err) = declaration(div(), k, v, Theme::light()) {
                self.gaps.push(Gap::new(sel, k, v, &err.to_string()));
            } else {
                node.style.insert(k.clone(), v.clone());
            }
        }
        Ok(())
    }
    fn node(
        &mut self,
        e: ElementRef<'_>,
        parent: &Style,
        depth: usize,
    ) -> Result<Option<ViewNode>> {
        ensure!(depth < 100, "HTML nesting too deep");
        let tag = e.value().name();
        if role(tag, "skip") || e.attr("hidden").is_some() {
            return Ok(None);
        }
        let spec = &TAGS["tags"][tag];
        let id = e.attr("id").unwrap_or_default();
        let sel = if id.is_empty() {
            tag.to_owned()
        } else {
            format!("{tag}#{id}")
        };
        if spec.is_null() {
            self.gaps
                .push(Gap::new(&sel, "", "", "unknown tag treated as container"));
        }
        let mut style = self.sheet.cascade(e, parent, &mut self.gaps)?;
        let explicit_size = e.attr("style").is_some_and(|s| s.contains("font-size"))
            || self.sheet.sets(e, "font-size");
        for (k, v) in e.value().attrs() {
            if k.starts_with("on") {
                self.gaps
                    .push(Gap::new(&sel, k, v, "JavaScript event omitted"));
            }
            if matches!(k, "width" | "height") && v.parse::<u32>().is_ok() {
                style
                    .entry(k.to_owned())
                    .or_insert_with(|| format!("{v}px"));
            }
        }
        if style.get("display").is_some_and(|v| v == "none") {
            return Ok(None);
        }
        let ty = e.attr("type").unwrap_or("text");
        let subtype = &spec["type_overrides"][ty];
        if tag == "input" && ty == "hidden" {
            return Ok(None);
        }
        let kind = match (tag, ty) {
            ("input", "checkbox") => "checkbox",
            ("input", "range") => "slider",
            ("input", "color") => "colorpicker",
            ("svg", _) => "svg",
            ("tr", _) => "row",
            ("br" | "wbr" | "hr", _) => "div",
            _ => subtype["component"]
                .as_str()
                .or(spec["component"].as_str())
                .unwrap_or("col"),
        };
        let mut node = ViewNode::new(kind);
        if !id.is_empty() {
            if id == "$window" || id.starts_with("$auto/") || !self.ids.insert(id.to_owned()) {
                self.gaps
                    .push(Gap::new(&sel, "id", id, "reserved or duplicate key"));
            } else {
                node.key = id.to_owned();
            }
        }
        if tag == "a"
            && let Some(href) = e.attr("href")
        {
            node.click = Some(if let Some(name) = href.strip_prefix('#') {
                Action::Reveal { key: name.into() }
            } else {
                Action::Link { href: href.into() }
            });
        }
        if tag == "body" {
            if !style.contains_key("background-color") {
                style.entry("background".into()).or_insert("#ffffff".into());
            }
            style.entry("color".into()).or_insert("#171717".into());
            style.entry("font-size".into()).or_insert("16px".into());
            style.entry("overflow-y".into()).or_insert("auto".into());
        }
        if matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
            if !explicit_size {
                let size = [32, 24, 20, 18, 16, 14][(tag.as_bytes()[1] - b'1') as usize];
                style.insert("font-size".into(), format!("{size}px"));
            }
            style.entry("font-weight".into()).or_insert("bold".into());
        }
        if tag == "pre" {
            style
                .entry("font-family".into())
                .or_insert("monospace".into());
            style.insert("white-space".into(), "pre".into());
        }
        for k in ["disabled", "readonly", "multiple"] {
            if e.attr(k).is_some() {
                if k == "disabled" {
                    node = node.prop(k, true);
                } else {
                    self.gaps
                        .push(Gap::new(&sel, k, "", "form attribute omitted"));
                }
            }
        }
        let content = || e.text().collect::<String>();
        match kind {
            "input" | "multilineinput" => {
                node = node.prop("placeholder", e.attr("placeholder").unwrap_or(""));
                node = node.prop(
                    "value",
                    if tag == "textarea" {
                        content()
                    } else {
                        e.attr("value").unwrap_or("").into()
                    },
                );
                if let Some(name) = e.attr("name") {
                    node = node.prop("name", name);
                }
                if !matches!(ty, "text" | "email" | "search" | "url" | "tel") {
                    self.gaps
                        .push(Gap::new(&sel, "type", ty, "rendered as plain text input"));
                }
            }
            "checkbox" => node = node.prop("checked", e.attr("checked").is_some()),
            "slider" => {
                for k in ["min", "max", "step", "value"] {
                    if let Some(v) = e.attr(k) {
                        if let Ok(n) = v.parse::<f64>()
                            && n.is_finite()
                        {
                            node = node.prop(k, n);
                        } else {
                            self.gaps.push(Gap::new(&sel, k, v, "invalid number"));
                        }
                    }
                }
            }
            "colorpicker" => node = node.prop("value", e.attr("value").unwrap_or("#000000")),
            "select" => {
                let mut options = vec![];
                let mut selected = None;
                for opt in e.select(&Selector::parse("option").unwrap()) {
                    let label = words(&opt.text().collect::<String>());
                    if opt.attr("selected").is_some() {
                        selected = Some(label.clone());
                    }
                    options.push(label);
                }
                node = node
                    .prop(
                        "value",
                        selected
                            .or_else(|| options.first().cloned())
                            .unwrap_or_default(),
                    )
                    .prop("options", json!(options));
            }
            "button" => {
                let label = if tag == "input" {
                    e.attr("value")
                        .or_else(|| subtype["fallback"].as_str())
                        .unwrap_or_default()
                        .into()
                } else {
                    words(&content())
                };
                node = node.prop("value", label).prop("border", false);
                if style.contains_key("padding") {
                    style.entry("height".into()).or_insert("auto".into());
                }
            }
            "imagecontainer" => {
                let src = e
                    .attr("src")
                    .or_else(|| e.attr("data-src"))
                    .unwrap_or_default();
                match local(self.base, src).and_then(|file| {
                    Image::load(&file)?;
                    Ok(file)
                }) {
                    Ok(file) => {
                        node = node.prop("src", file.to_string_lossy().into_owned());
                        self.inputs.push(file);
                    }
                    Err(err) => {
                        self.gaps.push(Gap::new(
                            &sel,
                            "src",
                            src,
                            &format!("image omitted ({err})"),
                        ));
                        node.kind = "text".into();
                        node = node
                            .prop("value", e.attr("alt").unwrap_or(""))
                            .prop("markdown", false);
                    }
                }
            }
            "svg" => {
                let data = e.html();
                if let Err(err) = Image::svg(data.as_bytes(), None) {
                    self.gaps.push(Gap::new(&sel, "svg", "", &err.to_string()));
                    node.kind = "div".into();
                } else {
                    node = node.prop("data", data);
                }
            }
            _ if tag == "hr" => {
                node = node.style("height", "1px").style("background", "#bbbbbb");
            }
            _ if matches!(tag, "br" | "wbr") => node = node.style("height", "16px"),
            _ => {
                let all_inline = e.child_elements().all(|c| {
                    let name = c.value().name();
                    (role(name, "inline") || role(name, "line_break"))
                        && !matches!(name, "img" | "svg" | "button")
                        && c.attr("id").is_none()
                        && c.attr("style").is_none()
                });
                if all_inline
                    && (role(tag, "text_block") || role(tag, "inline"))
                    && !style
                        .get("display")
                        .is_some_and(|v| v.contains("flex") || v.contains("grid"))
                {
                    let md = e.child_elements().next().is_some() && tag != "pre";
                    let mut value = if md {
                        let mut s = String::new();
                        inlines(e, &mut s, depth)?;
                        s.trim().into()
                    } else if tag == "pre" {
                        content()
                    } else {
                        words(&content())
                    };
                    if tag == "li" && !parent.get("list-style").is_some_and(|s| s == "none") {
                        let parent = e.parent().and_then(ElementRef::wrap);
                        let tag = parent.map(|e| e.value().name()).unwrap_or("ul");
                        let n = e
                            .prev_siblings()
                            .filter_map(ElementRef::wrap)
                            .filter(|e| e.value().name() == "li")
                            .count()
                            + 1;
                        let marker = TAGS["list_markers"][tag]
                            .as_str()
                            .unwrap_or("")
                            .replace("{n}", &n.to_string());
                        value.insert_str(0, &marker);
                    }
                    node.kind = "text".into();
                    node = node
                        .prop("value", value)
                        .prop("markdown", md)
                        .prop("selectable", md);
                } else {
                    for child in e.children() {
                        if let Some(el) = ElementRef::wrap(child) {
                            if let Some(n) = self.node(el, &style, depth + 1)? {
                                node.children.push(n);
                            }
                        } else if let Node::Text(t) = child.value() {
                            let value = words(t);
                            if !value.is_empty() {
                                let mut n = plain(&value);
                                self.apply(
                                    &sel,
                                    &mut n,
                                    &style
                                        .iter()
                                        .filter(|(k, _)| text_style(k))
                                        .map(|(k, v)| (k.clone(), v.clone()))
                                        .collect(),
                                )?;
                                node.children.push(n);
                            }
                        }
                    }
                }
            }
        }
        self.apply(&sel, &mut node, &style)?;
        Ok(Some(node))
    }
}
pub fn import(path: &Path, extra: &[PathBuf]) -> Result<Output> {
    let path = path
        .canonicalize()
        .with_context(|| format!("input file {}", path.display()))?;
    let base = path.parent().context("no input directory")?;
    let html = Html::parse_document(&fs::read_to_string(&path)?);
    let mut source = String::new();
    let mut gaps = vec![];
    let mut inputs = vec![path.clone()];
    let elements = |selector: &'static str| Selector::parse(selector).unwrap();
    for e in html.select(&elements("style,link[rel=stylesheet],script")) {
        match e.value().name() {
            "style" => source.push_str(&e.text().collect::<String>()),
            "link" => {
                let href = e.attr("href").unwrap_or_default();
                match local(base, href).and_then(|p| {
                    let s = fs::read_to_string(&p)?;
                    inputs.push(p);
                    Ok(s)
                }) {
                    Ok(css) => source.push_str(&css),
                    Err(e) => gaps.push(Gap::new(
                        "link",
                        "href",
                        href,
                        &format!("stylesheet omitted ({e})"),
                    )),
                }
            }
            "script" => gaps.push(Gap::new(
                "script",
                "src",
                e.attr("src").unwrap_or(""),
                "JavaScript omitted",
            )),
            _ => (),
        }
        source.push('\n');
    }
    for path in extra {
        source.push_str(&fs::read_to_string(path)?);
        source.push('\n');
        inputs.push(path.clone());
    }
    let sheet = Sheet::parse(&source, &mut gaps)?;
    let mut importer = Importer {
        base,
        sheet,
        gaps,
        inputs,
        ids: HashSet::new(),
    };
    let page = importer
        .sheet
        .cascade(html.root_element(), &Style::new(), &mut importer.gaps)?;
    let body = html
        .select(&elements("body"))
        .next()
        .context("missing body")?;
    let root = importer
        .node(body, &page, 0)?
        .unwrap_or_else(|| ViewNode::new("col"));
    let title = html
        .select(&elements("title"))
        .next()
        .map(|v| words(&v.text().collect::<String>()))
        .unwrap_or_else(|| "Imported view".into());
    let document = Document {
        title,
        root,
        ..Default::default()
    };
    document.validate()?;
    Ok(Output {
        document,
        gaps: importer.gaps,
        inputs: importer.inputs,
    })
}

fn expr(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return format!("{s:?}");
    }
    if v.is_boolean() {
        return v.to_string();
    }
    format!(
        "scraps_ui::serde_json::from_str::<scraps_ui::serde_json::Value>({:?})?",
        v.to_string()
    )
}
fn emit(out: &mut String, node: &ViewNode, depth: usize) {
    let indent = "    ".repeat(depth + 1);
    let _ = write!(out, "ViewNode::new({:?})", node.kind);
    if !node.key.is_empty() {
        let _ = write!(out, ".key({:?})", node.key);
    }
    for (k, v) in &node.props {
        let _ = write!(out, "\n{indent}.prop({k:?}, {})", expr(v));
    }
    for (k, v) in &node.style {
        let _ = write!(out, "\n{indent}.style({k:?}, {v:?})");
    }
    for clip in &node.clips {
        let _ = write!(out, "\n{indent}.clip({})", expr(clip));
    }
    if let Some(action) = &node.click {
        let _ = write!(
            out,
            "\n{indent}.click(scraps_ui::serde_json::from_str({:?})?)",
            serde_json::to_string(action).unwrap()
        );
    }
    for child in &node.children {
        let _ = write!(out, "\n{indent}.child(\n{indent}    ");
        emit(out, child, depth + 2);
        let _ = write!(out, "\n{indent})");
    }
}
pub fn rust(d: &Document, builder: bool) -> String {
    let mut out = String::from(
        "// Generated by scraps_ui port. Dependency: scraps_ui with its default features.\nuse scraps_ui::prelude::*;\n\npub fn document() -> scraps_ui::anyhow::Result<Document> {\n    let root = ",
    );
    emit(&mut out, &d.root, 1);
    let _ = write!(
        out,
        ";\n    Ok(Document {{ title: {:?}.into(), root, ..Document::default() }})\n}}\n\nfn main() -> scraps_ui::anyhow::Result<()> {{\n    let doc = document()?;\n",
        d.title
    );
    if builder {
        out.push_str("    println!(\"{}\", doc.to_json()?);\n    Ok(())\n}\n");
    } else {
        let dim = |k: &str, default: u32| {
            d.root
                .style
                .get(k)
                .and_then(|s| s.trim_end_matches("px").parse::<u32>().ok())
                .filter(|&n| n > 0 && n <= 16384)
                .unwrap_or(default)
        };
        let _ = writeln!(
            out,
            "    let opts = WindowOptions::new(&doc.title, {}, {});",
            dim("width", 960),
            dim("height", 640)
        );
        out.push_str("    App::run(opts, Theme::light(), move |ui| doc.view(ui))\n}\n");
    }
    out
}
