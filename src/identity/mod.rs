//! Application metadata, per-window identity and cross-platform icon packs.
//! Loading a manifest never installs files or executes a command.
use crate::Image;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};
mod entries;
mod install;
mod pack;
pub use entries::{exec_argument, xml_escape};
pub use install::{InstallReport, data_home, remove_user};
pub use pack::{icns, ico};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopAction {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub args: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IconSpec {
    pub master: PathBuf,
    #[serde(default)]
    pub svg: Option<PathBuf>,
    #[serde(default)]
    pub symbolic: Option<PathBuf>,
    #[serde(default = "sizes")]
    pub sizes: Vec<u32>,
    #[serde(default)]
    pub name: Option<String>,
}
fn sizes() -> Vec<u32> {
    vec![16, 24, 32, 48, 64, 128, 256]
}
fn version() -> String {
    "0.0.0".into()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppManifest {
    #[serde(rename = "$schema", default)]
    pub schema: Option<String>,
    pub id: String,
    pub name: String,
    pub comment: String,
    pub icon: IconSpec,
    #[serde(default)]
    pub generic_name: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub mime_types: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub exec: Option<String>,
    #[serde(default)]
    pub exec_args: Vec<String>,
    #[serde(default)]
    pub actions: Vec<DesktopAction>,
    #[serde(default)]
    pub startup_notify: bool,
    #[serde(default)]
    pub terminal: bool,
    #[serde(default = "version")]
    pub version: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub developer_name: Option<String>,
    #[serde(default)]
    pub wm_class: Option<String>,
    #[serde(default)]
    pub install_user_desktop: bool,
}
#[derive(Clone, Debug)]
pub struct AppIdentity {
    pub manifest: AppManifest,
    pub icon: Image,
    svg: Option<Vec<u8>>,
    symbolic: Option<Vec<u8>>,
}
pub fn valid_app_id(id: &str) -> bool {
    id.len() <= 255
        && id.contains('.')
        && !id.ends_with(".desktop")
        && id.split('.').all(|s| {
            s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        })
}
fn text(s: &str) -> bool {
    !s.trim().is_empty() && !s.chars().any(char::is_control)
}
fn slug(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn unique<T: Ord>(items: &[T]) -> bool {
    items.iter().collect::<BTreeSet<_>>().len() == items.len()
}
fn token(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
pub(super) fn relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && !path.to_string_lossy().contains(['\\', ':'])
        && path.components().all(|c| matches!(c, Component::Normal(_)))
}
impl AppManifest {
    pub fn parse(source: &str) -> Result<Self> {
        let meta: Self = serde_json::from_str(source)?;
        meta.validate()?;
        Ok(meta)
    }
    pub fn exec(&self) -> &str {
        self.exec.as_deref().unwrap_or(&self.name)
    }
    pub fn wm_class(&self) -> &str {
        self.wm_class
            .as_deref()
            .unwrap_or_else(|| self.id.rsplit('.').next().unwrap())
    }
    pub fn icon_name(&self) -> &str {
        self.icon.name.as_deref().unwrap_or(&self.id)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(valid_app_id(&self.id), "invalid reverse-DNS app id");
        ensure!(
            text(&self.name) && text(&self.comment),
            "name and comment must be nonempty and contain no control characters"
        );
        ensure!(
            token(self.icon_name()) && token(self.wm_class()),
            "invalid icon name or WM_CLASS"
        );
        ensure!(
            text(self.exec()) && !self.exec().contains('='),
            "invalid exec"
        );
        for s in [
            &self.generic_name,
            &self.developer_name,
            &self.license,
            &self.homepage,
        ]
        .into_iter()
        .flatten()
        {
            ensure!(text(s), "invalid optional manifest string");
        }
        ensure!(text(&self.version), "invalid version");
        if let Some(url) = &self.homepage {
            ensure!(
                ["https://", "http://"].iter().any(|p| url
                    .strip_prefix(p)
                    .is_some_and(|s| !s.is_empty() && !s.contains(char::is_whitespace))),
                "homepage requires HTTP(S)"
            );
        }
        ensure!(
            unique(&self.categories) && self.categories.iter().all(|c| slug(c)),
            "invalid or duplicate category"
        );
        ensure!(
            unique(&self.keywords) && self.keywords.iter().all(|k| text(k) && !k.contains(';')),
            "invalid or duplicate keyword"
        );
        let mime_token = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&b))
        };
        ensure!(
            unique(&self.mime_types)
                && self.mime_types.iter().all(|m| m
                    .split_once('/')
                    .is_some_and(|(l, r)| mime_token(l) && mime_token(r))),
            "invalid or duplicate MIME type"
        );
        let mut ids = BTreeSet::new();
        for action in &self.actions {
            ensure!(
                slug(&action.id) && ids.insert(&action.id) && text(&action.name),
                "invalid or duplicate desktop action"
            );
        }
        for args in std::iter::once(&self.exec_args).chain(self.actions.iter().map(|a| &a.args)) {
            ensure!(
                args.iter().all(|a| !a.chars().any(char::is_control)),
                "control character in an argument"
            );
        }
        let icon = &self.icon;
        ensure!(
            !icon.sizes.is_empty()
                && unique(&icon.sizes)
                && icon.sizes.iter().all(|v| (8..=4096).contains(v)),
            "invalid or repeated icon size"
        );
        ensure!(
            icon.sizes.iter().map(|s| u64::from(*s).pow(2)).sum::<u64>() <= 64 * 1024 * 1024,
            "too many icon pixels"
        );
        ensure!(
            relative(&icon.master)
                && icon
                    .master
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("png")),
            "icon.master must be a relative PNG path"
        );
        for p in icon.svg.iter().chain(icon.symbolic.iter()) {
            ensure!(
                relative(p) && p.extension().is_some_and(|v| v.eq_ignore_ascii_case("svg")),
                "expected a relative SVG path"
            );
        }
        Ok(())
    }
}
impl AppIdentity {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let root = path
            .canonicalize()?
            .parent()
            .context("invalid manifest path")?
            .to_owned();
        Self::from_assets(&fs::read_to_string(path)?, |p| {
            let file = root.join(p).canonicalize()?;
            ensure!(
                file.starts_with(&root) && file.is_file(),
                "asset outside manifest directory"
            );
            ensure!(
                file.metadata()?.len() <= 96 * 1024 * 1024,
                "asset too large"
            );
            Ok(fs::read(file)?)
        })
        .with_context(|| format!("app manifest {}", path.display()))
    }
    /// An application can supply bundled bytes (for example with include_bytes!).
    pub fn from_assets(
        source: &str,
        mut read: impl FnMut(&Path) -> Result<Vec<u8>>,
    ) -> Result<Self> {
        let manifest = AppManifest::parse(source)?;
        let bytes = read(&manifest.icon.master)?;
        ensure!(
            bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "invalid PNG signature"
        );
        let icon = Image::decode(&bytes)?;
        let size = icon.width();
        ensure!(
            size == icon.height() && size.is_power_of_two() && (16..=4096).contains(&size),
            "icon master must be a square power-of-two PNG from 16 to 4096"
        );
        ensure!(
            manifest.icon.sizes.iter().all(|s| *s <= size),
            "icon.sizes exceeds master size"
        );
        let mut svg = |p: &PathBuf| -> Result<Vec<u8>> {
            let data = read(p)?;
            Image::svg(&data, Some((16, 16)))
                .with_context(|| format!("bad SVG {}", p.display()))?;
            Ok(data)
        };
        let scalable = manifest.icon.svg.as_ref().map(&mut svg).transpose()?;
        let symbolic = manifest.icon.symbolic.as_ref().map(&mut svg).transpose()?;
        Ok(Self {
            manifest,
            icon,
            svg: scalable,
            symbolic,
        })
    }
    #[cfg(feature = "desktop")]
    pub fn apply(&self, mut options: crate::WindowOptions) -> crate::WindowOptions {
        options.app_id = Some(self.manifest.id.clone());
        options.wm_class = Some(self.manifest.wm_class().to_owned());
        options.icon = Some(self.icon.clone());
        options
    }
}
