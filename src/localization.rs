//! Reactive Fluent catalogs and inherited writing direction.
//!
//! ```
//! use scraps_ui::prelude::*;
//! let locale = Locale::new("en", "save = Save")?;
//! locale.add("ar", "save = حفظ")?;
//! locale.set_language("ar-EG")?;
//! assert_eq!(locale.tr("save"), "حفظ");
//! assert_eq!(locale.direction(), Direction::Rtl);
//! # Ok::<(),scraps_ui::Error>(())
//! ```
use crate::{Element, Result, Runtime, Signal, Ui};
use anyhow::{Context, bail};
pub use fluent_bundle::{FluentArgs, FluentValue};
use fluent_bundle::{FluentBundle, FluentResource};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
pub use taffy::Direction;
use unic_langid::{CharacterDirection, LanguageIdentifier};

struct Catalogs {
    fallback: String,
    active: Signal<LanguageIdentifier>,
    resources: RefCell<BTreeMap<String, FluentBundle<FluentResource>>>,
    revision: Signal<u64>,
}

/// Clones share the current language and catalogs. Use a separate instance
/// for a window with an independent language preference.
#[derive(Clone)]
pub struct Locale(Rc<Catalogs>);

fn parse(tag: &str) -> Result<LanguageIdentifier> {
    tag.parse()
        .map_err(|_| anyhow::anyhow!("invalid locale {tag:?}"))
}

impl Locale {
    pub fn new(fallback: &str, ftl: impl Into<String>) -> Result<Self> {
        let lang = parse(fallback)?;
        let locale = Self(Rc::new(Catalogs {
            fallback: lang.to_string(),
            active: Signal::new(lang),
            resources: RefCell::default(),
            revision: Signal::default(),
        }));
        locale.add(fallback, ftl)?;
        Ok(locale)
    }

    /// Add or replace a complete language catalog. A parse or duplicate-ID
    /// error leaves the existing catalog intact.
    pub fn add(&self, language: &str, ftl: impl Into<String>) -> Result<()> {
        let lang = parse(language)?;
        let id = lang.to_string();
        let resource = FluentResource::try_new(ftl.into())
            .map_err(|(_, errors)| anyhow::anyhow!("{id} catalog syntax error {errors:?}"))?;
        let mut bundle = FluentBundle::new(vec![lang]);
        bundle
            .add_resource(resource)
            .map_err(|e| anyhow::anyhow!("invalid {id} catalog {e:?}"))?;
        self.0.resources.borrow_mut().insert(id, bundle);
        self.0.revision.update(|v| *v = v.wrapping_add(1));
        Ok(())
    }

    pub fn language(&self) -> String {
        self.0.active.with(ToString::to_string)
    }
    pub fn set_language(&self, tag: &str) -> Result<()> {
        self.0.active.set(parse(tag)?);
        Ok(())
    }
    pub fn direction(&self) -> Direction {
        if self.0.active.with(LanguageIdentifier::character_direction) == CharacterDirection::RTL {
            Direction::Rtl
        } else {
            Direction::Ltr
        }
    }
    pub fn tr(&self, key: &str) -> String {
        self.format(key, &FluentArgs::new())
            .unwrap_or_else(|_| key.to_owned())
    }
    /// Format a message or `message.attribute` using the selected locale,
    /// its parents and finally the fallback catalog. Fluent's bidirectional
    /// isolation marks are preserved for interpolated values.
    pub fn format(&self, key: &str, args: &FluentArgs<'_>) -> Result<String> {
        self.0.revision.get();
        let current = self.language();
        let mut tag = current.as_str();
        let resources = self.0.resources.borrow();
        let (id, attribute) = key
            .split_once('.')
            .map_or((key, None), |(id, a)| (id, Some(a)));
        for locale in std::iter::from_fn(|| {
            if tag.is_empty() {
                return None;
            }
            let next = tag;
            tag = tag.rsplit_once('-').map_or("", |p| p.0);
            Some(next)
        })
        .chain(std::iter::once(self.0.fallback.as_str()))
        {
            let Some(bundle) = resources.get(locale) else {
                continue;
            };
            let Some(msg) = bundle.get_message(id) else {
                continue;
            };
            let pattern = match attribute {
                Some(attr) => msg.get_attribute(attr).map(|a| a.value()),
                None => msg.value(),
            };
            let Some(pattern) = pattern else { continue };
            let mut errors = vec![];
            let out = bundle.format_pattern(pattern, Some(args), &mut errors);
            if !errors.is_empty() {
                bail!("formatting {locale} message {key:?} failed {errors:?}")
            }
            return Ok(out.into_owned());
        }
        bail!("missing message {key:?} for {current}")
    }
}

impl Ui {
    /// A short translation lookup. Missing messages show their key.
    pub fn tr(&self, key: &str) -> String {
        self.locale
            .as_ref()
            .map_or_else(|| key.to_owned(), |locale| locale.tr(key))
    }
    pub fn format_message(&self, key: &str, args: &FluentArgs<'_>) -> Result<String> {
        self.locale
            .as_ref()
            .context("no locale configured")?
            .format(key, args)
    }
    pub fn direction(&self) -> Direction {
        self.locale
            .as_ref()
            .map_or(Direction::Ltr, Locale::direction)
    }
}
impl Runtime {
    pub fn set_locale(&mut self, locale: Locale) {
        self.ui.locale = Some(locale);
        self.request_build()
    }
}
impl Element {
    /// Set the layout direction of this subtree, including nested rows and
    /// grid tracks. Explicit child overrides remain in force.
    pub fn direction(mut self, direction: Direction) -> Self {
        self.direction_override = Some(direction);
        self.style.direction = direction;
        self
    }
}
