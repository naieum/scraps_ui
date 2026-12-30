use crate::port::{Gap, property};
use anyhow::{Context, Result, ensure};
use scraper::{ElementRef, Selector};
use scraps_ui::animation::{
    Clip,
    css::{Value, split},
};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
pub type Style = BTreeMap<String, String>;

pub fn uncomment(source: &str) -> String {
    static COMMENTS: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)/\*.*?\*/").unwrap());
    COMMENTS.replace_all(source, " ").into_owned()
}
pub fn rules(css: &str) -> Result<Vec<(&str, &str)>> {
    let mut out = vec![];
    let mut level = 0u32;
    let mut start = 0;
    let mut body = 0;
    let mut quoted = None;
    let mut escaped = false;
    for (i, ch) in css.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if quoted == Some(ch) {
            quoted = None;
            continue;
        }
        if quoted.is_some() {
            continue;
        }
        match ch {
            '\'' | '"' => quoted = Some(ch),
            '{' => {
                if level == 0 {
                    body = i + 1;
                }
                level += 1;
            }
            '}' => {
                level = level.checked_sub(1).context("unmatched } in stylesheet")?;
                if level == 0 {
                    out.push((css[start..body - 1].trim(), css[body..i].trim()));
                    start = i + 1;
                }
            }
            ';' if level == 0 => {
                out.push((css[start..i].trim(), ""));
                start = i + 1;
            }
            _ => (),
        }
    }
    ensure!(
        level == 0 && quoted.is_none() && css[start..].trim().is_empty(),
        "incomplete CSS rule"
    );
    Ok(out)
}
fn declarations(body: &str) -> Result<Vec<(String, String, bool)>> {
    let mut out = Vec::new();
    for s in split(body, ';')? {
        let (k, v) = s
            .split_once(':')
            .with_context(|| format!("missing colon in {s}"))?;
        let v = v.trim();
        let key = k.trim();
        let important = v.ends_with("!important");
        let value = v.trim_end_matches("!important").trim();
        let key = if key.starts_with("--") {
            key.into()
        } else {
            key.to_lowercase()
        };
        if key == "font" {
            let tokens = split(value, ' ')?;
            if let Some(i) = tokens.iter().position(|x| {
                x.split('/')
                    .next()
                    .is_some_and(|n| n.ends_with("px") || n.ends_with('%') || n.ends_with("em"))
            }) && i + 1 < tokens.len()
            {
                for token in &tokens[..i] {
                    let k = if matches!(*token, "italic" | "oblique") {
                        "font-style"
                    } else {
                        "font-weight"
                    };
                    out.push((k.to_string(), token.to_string(), important));
                }
                let (size, height) = tokens[i].split_once('/').unwrap_or((tokens[i], ""));
                out.push(("font-size".into(), size.into(), important));
                if !height.is_empty() {
                    out.push(("line-height".into(), height.into(), important));
                }
                out.push(("font-family".into(), tokens[i + 1..].join(" "), important));
                continue;
            }
        }
        out.push((key, value.into(), important));
    }
    Ok(out)
}
pub fn animation(name: &str, body: &str, timing: &str) -> Result<Json> {
    let mut frames = BTreeMap::<String, BTreeMap<String, String>>::new();
    for (selector, props) in rules(body)? {
        for (k, v, _) in declarations(props)? {
            if k != "animation-timing-function" {
                Value::parse(&k, &v)?;
            }
            frames.entry(selector.to_owned()).or_default().insert(k, v);
        }
    }
    let id = format!("custom/css/{name}");
    let json = json!({"id":id,"scope":"custom","target":"*","role":"css","schema":2,"trigger":"enter",
        "keyframes":frames,"animation":timing,"description":name});
    Clip::parse(&json.to_string())?;
    Ok(json)
}
pub fn convert(source: &str, name: Option<&str>, timing: &str) -> Result<Json> {
    let css = uncomment(source);
    for (selector, body) in rules(&css)? {
        if let Some(id) = selector.strip_prefix("@keyframes ").map(str::trim)
            && name.is_none_or(|expected| expected == id)
        {
            return animation(id, body, timing);
        }
    }
    anyhow::bail!("no matching @keyframes block")
}
#[derive(Clone)]
struct Rule {
    selector: Selector,
    priority: u32,
    state: &'static str,
    declarations: Vec<(String, String, bool)>,
}
#[derive(Default)]
pub struct Sheet {
    rules: Vec<Rule>,
    pub animations: BTreeMap<String, String>,
}
fn specificity(s: &str) -> u32 {
    let ids = s.matches('#').count();
    let classes = s.matches(['.', '[', ':']).count();
    let tags = s
        .split([' ', '>', '+', '~'])
        .filter(|s| s.starts_with(|c: char| c.is_alphabetic()))
        .count();
    ((ids.min(255) << 16) + (classes.min(255) << 8) + tags.min(255)) as u32
}
impl Sheet {
    pub fn parse(source: &str, gaps: &mut Vec<Gap>) -> Result<Self> {
        let mut sheet = Self::default();
        for (keys, body) in rules(&uncomment(source))? {
            if let Some(id) = keys.strip_prefix("@keyframes ") {
                sheet.animations.insert(id.trim().into(), body.into());
                continue;
            }
            if keys.starts_with('@') {
                gaps.push(Gap::new(keys, "", "", "unsupported at-rule"));
                continue;
            }
            let decl = declarations(body)?;
            for raw in split(keys, ',')? {
                let (key, state) = if let Some(key) = raw.strip_suffix(":hover") {
                    (key, "hover-")
                } else if let Some(key) = raw.strip_suffix(":active") {
                    (key, "pressed-")
                } else {
                    (raw, "")
                };
                match Selector::parse(key) {
                    Ok(selector) => sheet.rules.push(Rule {
                        selector,
                        priority: specificity(raw),
                        state,
                        declarations: decl.clone(),
                    }),
                    Err(_) => gaps.push(Gap::new(raw, "", "", "unsupported selector")),
                }
            }
        }
        sheet.rules.sort_by_key(|r| r.priority);
        Ok(sheet)
    }
    pub fn sets(&self, e: ElementRef<'_>, key: &str) -> bool {
        self.rules.iter().any(|r| {
            r.state.is_empty()
                && r.selector.matches(&e)
                && r.declarations.iter().any(|(k, _, _)| k == key)
        })
    }
    pub fn cascade(
        &self,
        element: ElementRef<'_>,
        parent: &Style,
        gaps: &mut Vec<Gap>,
    ) -> Result<Style> {
        let mut style: Style = parent
            .iter()
            .filter(|(k, _)| {
                k.starts_with("--")
                    || property(k)["inherit"].as_bool() == Some(true)
                    || matches!(
                        k.as_str(),
                        "color"
                            | "font-family"
                            | "font-size"
                            | "font-weight"
                            | "line-height"
                            | "text-align"
                    )
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mut important = Style::new();
        for rule in &self.rules {
            if !rule.selector.matches(&element) {
                continue;
            }
            for (key, v, strong) in &rule.declarations {
                let key = if rule.state.is_empty() {
                    key.clone()
                } else {
                    let property = match key.as_str() {
                        "background-color" | "background" => "background",
                        _ => key,
                    };
                    format!("{}{property}", rule.state)
                };
                let dst = if *strong { &mut important } else { &mut style };
                dst.insert(key, v.clone());
            }
        }
        if let Some(s) = element.attr("style") {
            for (key, v, strong) in declarations(s)? {
                let dst = if strong { &mut important } else { &mut style };
                dst.insert(key, v);
            }
        }
        style.extend(important);
        let variables: Style = style
            .iter()
            .filter(|(k, _)| k.starts_with("--"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        style.retain(|k, v| {
            if v == "inherit" {
                if let Some(p) = parent.get(k) {
                    *v = p.clone();
                } else {
                    return false;
                }
            }
            true
        });
        let old_size = parent
            .get("font-size")
            .and_then(|v| v.trim_end_matches("px").parse().ok())
            .unwrap_or(16f32);
        let size = style
            .get("font-size")
            .and_then(|v| {
                if let Some(p) = v.strip_suffix('%') {
                    return p.parse::<f32>().ok().map(|x| x * old_size * 0.01);
                }
                for (unit, scale) in [("px", 1.), ("rem", 16.), ("em", old_size)] {
                    if let Some(p) = v.strip_suffix(unit) {
                        return p.parse::<f32>().ok().map(|x| x * scale);
                    }
                }
                None
            })
            .filter(|n| n.is_finite() && *n > 0.);
        if let Some(n) = size {
            style.insert("font-size".into(), format!("{n}px"));
        }
        for (k, v) in &mut style {
            if k.starts_with("--") {
                continue;
            }
            for _ in 0..12 {
                let Some(start) = v.find("var(") else {
                    break;
                };
                let Some(end) = v[start..].find(')').map(|n| n + start) else {
                    break;
                };
                let args = &v[start + 4..end];
                let (name, fallback) = args.split_once(',').unwrap_or((args, ""));
                let value = variables
                    .get(name.trim())
                    .map(String::as_str)
                    .unwrap_or(fallback)
                    .trim();
                if value.is_empty() || value.len() + v.len() > 65536 {
                    break;
                }
                let value = value.to_owned();
                v.replace_range(start..=end, &value);
            }
            if v.contains("var(") {
                gaps.push(Gap::new(
                    element.value().name(),
                    k,
                    v,
                    "unresolved CSS variable",
                ));
            }
            static EM: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                regex::Regex::new(r"(-?(?:\d+\.?\d*|\.\d+))(r?em)\b").unwrap()
            });
            *v = EM
                .replace_all(v, |c: &regex::Captures<'_>| {
                    format!(
                        "{}px",
                        c[1].parse::<f32>().unwrap_or(0.)
                            * if &c[2] == "rem" {
                                16.
                            } else if k == "font-size" {
                                old_size
                            } else {
                                size.unwrap_or(old_size)
                            }
                    )
                })
                .into_owned();
        }
        Ok(style)
    }
}
