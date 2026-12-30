//! Preview, inspect and package scrapsUI applications.
mod css;
mod port;
use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use scraps_ui::prelude::*;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

// A consumer such as head(1) may close a pipe as soon as it has an answer.
// Limit this exception to stdout. Failures when writing files still propagate.
macro_rules! outputln {
    ($($args:tt)*) => {
        match writeln!(io::stdout().lock(), $($args)*) {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => (),
            result => result.context("writing standard output")?,
        }
    };
}

#[derive(Parser)]
#[command(name = "scraps_ui", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Convert local HTML, inline styles and linked CSS into Rust or JSON.
    Port {
        input: PathBuf,
        #[arg(long)]
        css: Vec<PathBuf>,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "rust")]
        format: Format,
        /// Save a machine-readable list of unmapped constructs.
        #[arg(long)]
        gaps: Option<PathBuf>,
        /// Fail the conversion if any construct could not be translated.
        #[arg(long)]
        strict: bool,
    },
    /// Extract a CSS keyframe animation as a BamboUI v2 clip.
    Anim {
        input: PathBuf,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value = "1s ease both")]
        timing: String,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Preview changes to JSON, HTML, or a trusted Cargo.toml view builder.
    Dev {
        input: PathBuf,
        #[command(flatten)]
        view: WindowSize,
        #[arg(long)]
        bounds: bool,
        #[arg(long)]
        screenshot: Option<PathBuf>,
    },
    /// Render an HTML or JSON document to a PNG on the native GPU.
    Render {
        input: PathBuf,
        #[command(flatten)]
        view: Viewport,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Inspect the retained tree of an HTML or JSON document.
    Inspect {
        input: PathBuf,
        #[command(flatten)]
        view: Viewport,
        #[arg(long)]
        json: bool,
    },
    /// Open the inspector for a saved snapshot or a live host pipe.
    Inspector {
        #[arg(long, conflicts_with = "pipe")]
        input: Option<PathBuf>,
        #[arg(long)]
        pipe: bool,
        #[arg(long)]
        screenshot: Option<PathBuf>,
    },
    /// Validate or stage an application manifest and platform icons.
    Iconpack {
        #[command(subcommand)]
        action: IconAction,
    },
    /// List native components or animations. Pass an ID for details.
    Catalog {
        id: Option<String>,
        #[arg(long)]
        animations: bool,
    },
}
#[derive(Subcommand)]
enum IconAction {
    Validate {
        #[arg(long)]
        manifest: PathBuf,
    },
    Generate {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Stage an unsigned macOS .app without installing it.
    MacBundle {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        binary: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Stage a Linux AppDir without installing it.
    AppDir {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        binary: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Explicitly install managed files under the supplied or XDG data home.
    InstallUser {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        data_home: Option<PathBuf>,
    },
    /// Remove this app's unchanged, managed files.
    RemoveUser {
        #[arg(long)]
        app_id: String,
        #[arg(long)]
        data_home: Option<PathBuf>,
    },
}
impl IconAction {
    fn run(self) -> Result<()> {
        let root = |opt: Option<PathBuf>| opt.map_or_else(scraps_ui::identity::data_home, Ok);
        match self {
            Self::Validate { manifest } => {
                let app = AppIdentity::load(manifest)?;
                outputln!(
                    "{} · {} px · {} sizes",
                    app.manifest.id,
                    app.icon.width(),
                    app.manifest.icon.sizes.len()
                );
            }
            Self::Generate { manifest, output } => {
                for f in AppIdentity::load(manifest)?.generate(output)? {
                    outputln!("{}", f.display());
                }
            }
            Self::MacBundle {
                manifest,
                output,
                binary,
            } => AppIdentity::load(manifest)?.mac_bundle(&output, &binary)?,
            Self::AppDir {
                manifest,
                output,
                binary,
            } => AppIdentity::load(manifest)?.app_dir(&output, &binary)?,
            Self::InstallUser {
                manifest,
                data_home,
            } => outputln!(
                "{:?}",
                AppIdentity::load(manifest)?.install_user(&root(data_home)?)?
            ),
            Self::RemoveUser { app_id, data_home } => outputln!(
                "{:?}",
                scraps_ui::identity::remove_user(&root(data_home)?, &app_id)?
            ),
        }
        Ok(())
    }
}
#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Rust,
    Json,
    Builder,
}
#[derive(Args)]
struct WindowSize {
    #[arg(long, default_value_t = 960)]
    width: u32,
    #[arg(long, default_value_t = 640)]
    height: u32,
    #[arg(long)]
    light: bool,
}
impl WindowSize {
    fn theme(&self) -> Theme {
        if self.light {
            Theme::light()
        } else {
            Theme::dark()
        }
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            (1..=16384).contains(&self.width) && (1..=16384).contains(&self.height),
            "invalid window size"
        );
        Ok(())
    }
}
#[derive(Args)]
struct Viewport {
    #[command(flatten)]
    window: WindowSize,
    /// Pixels per logical unit.
    #[arg(long, default_value_t = 1.0)]
    scale: f32,
    /// Animation time in seconds.
    #[arg(long, default_value_t = 0.0)]
    time: f64,
}
impl Viewport {
    fn dimensions(&self) -> Result<[u32; 2]> {
        let size =
            [self.window.width, self.window.height].map(|v| (v as f32 * self.scale).round() as u32);
        ensure!(
            size.iter().all(|n| (1..=16384).contains(n))
                && self.time >= 0.
                && self.time.is_finite(),
            "invalid viewport or time"
        );
        Ok(size)
    }
    fn runtime(&self, source: &Path) -> Result<Runtime> {
        self.dimensions()?;
        let doc = read(source)?;
        doc.validate()?;
        let mut rt = Runtime::new(self.window.theme(), move |ui| doc.view(ui));
        let size = vec2(self.window.width as f32, self.window.height as f32);
        rt.frame(size, self.scale, 0.)?;
        if self.time > 0. {
            rt.frame(size, self.scale, self.time)?;
        }
        Ok(rt)
    }
}
fn html(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("html" | "htm")
    )
}
fn write(path: Option<&Path>, s: &str) -> Result<()> {
    if let Some(path) = path {
        fs::write(path, s).with_context(|| format!("writing {}", path.display()))?;
    } else {
        outputln!("{s}");
    }
    Ok(())
}
fn read(path: &Path) -> Result<Document> {
    if html(path) {
        let out = port::import(path, &[])?;
        if !out.gaps.is_empty() {
            eprintln!(
                "{} import gaps. Use 'scraps_ui port --gaps report.json' for details.",
                out.gaps.len()
            );
        }
        Ok(out.document)
    } else {
        Document::parse(&fs::read_to_string(path)?)
    }
}
fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Port {
            input,
            css,
            output,
            format,
            gaps,
            strict,
        } => {
            let result = port::import(&input, &css)?;
            if let Some(path) = &gaps {
                write(Some(path), &serde_json::to_string_pretty(&result.gaps)?)?;
            }
            if !result.gaps.is_empty() {
                eprintln!("{} import gaps", result.gaps.len());
                if gaps.is_none() {
                    eprintln!("{}", serde_json::to_string_pretty(&result.gaps)?);
                }
                ensure!(!strict, "incomplete conversion");
            }
            let source = match format {
                Format::Json => result.document.to_json()?,
                _ => port::rust(&result.document, matches!(format, Format::Builder)),
            };
            write(output.as_deref(), &source)?;
        }
        Command::Anim {
            input,
            name,
            output,
            timing,
        } => {
            let json = css::convert(&fs::read_to_string(input)?, name.as_deref(), &timing)?;
            write(output.as_deref(), &serde_json::to_string_pretty(&json)?)?;
        }
        Command::Render {
            input,
            output,
            view,
        } => {
            let runtime = view.runtime(&input)?;
            let mut preview = Embedded::new(runtime, scraps_ui::Renderer::headless()?)?;
            preview.scale = view.scale;
            let [w, h] = view.dimensions()?;
            preview.save(w, h, view.time, output)?;
        }
        Command::Inspect { input, json, view } => {
            let rt = view.runtime(&input)?;
            if json {
                outputln!(
                    "{}",
                    serde_json::to_string(&rt.snapshot(input.display().to_string()))?
                );
            } else {
                let mut depths = std::collections::HashMap::new();
                for n in rt.inspect_tree() {
                    let d = n
                        .parent
                        .and_then(|p| depths.get(&p).copied())
                        .map_or(0, |v: usize| v + 1);
                    let r = n.rect;
                    outputln!(
                        "{}{}  {}  ({:.1}, {:.1}) {:.1} × {:.1}{}",
                        "  ".repeat(d),
                        n.tag,
                        n.key,
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        if !n.visible {
                            " hidden".to_string()
                        } else if n.overflow_px > 0. {
                            format!(" overflow=+{:.1}", n.overflow_px)
                        } else {
                            String::new()
                        }
                    );
                    depths.insert(n.key, d);
                }
            }
        }
        Command::Dev {
            input,
            view,
            bounds,
            screenshot,
        } => {
            view.validate()?;
            let mut options = WindowOptions::new(
                format!("scrapsUI • {}", input.display()),
                view.width,
                view.height,
            )
            .app_id("io.github.naieum.scrapsUI.Preview");
            let cargo = input.file_name().is_some_and(|s| s == "Cargo.toml");
            let live = if screenshot.is_some() {
                options.exit_after_frames = Some(3);
                options.screenshot = screenshot;
                let document = if cargo {
                    LiveView::build_cargo(&input)?
                } else {
                    read(&input)?
                };
                LiveView::new(document)?
            } else if cargo {
                LiveView::watch_cargo(input)?
            } else if html(&input) {
                LiveView::watch_inputs(vec![input.clone()], move |paths| {
                    let converted = port::import(&input, &[])?;
                    *paths = converted.inputs;
                    if !converted.gaps.is_empty() {
                        eprintln!(
                            "{} import gaps. Use 'scraps_ui port --gaps report.json' for details.",
                            converted.gaps.len()
                        );
                    }
                    Ok(converted.document)
                })?
            } else {
                LiveView::watch_json(input)?
            };
            let mut rt = Runtime::new(view.theme(), move |ui| live.element(ui));
            rt.show_bounds = bounds;
            App::run_runtime(options, rt)?;
        }
        Command::Inspector {
            input,
            pipe,
            screenshot,
        } => {
            ensure!(
                input.is_some() || pipe,
                "provide --input snapshot.json or --pipe"
            );
            let mut opts = WindowOptions::new("scrapsUI Inspector", 810, 690)
                .app_id("io.github.naieum.scrapsUI.Inspector");
            opts.screenshot = screenshot;
            opts.min_size = Some([220, 240]);
            let first = input
                .map(|p| -> Result<_> { Ok(serde_json::from_slice(&fs::read(p)?)?) })
                .transpose()?;
            scraps_ui::devtools::inspector::run(opts, first, pipe)?;
        }
        Command::Iconpack { action } => action.run()?,
        Command::Catalog { id, animations } => {
            if animations {
                if let Some(id) = id {
                    let (name, source) = scraps_ui::animation::PRESETS
                        .iter()
                        .find(|(s, _)| s == &id)
                        .context("unknown animation")?;
                    eprintln!("{name}");
                    outputln!("{source}");
                } else {
                    for (id, _) in scraps_ui::animation::PRESETS {
                        outputln!("{id}");
                    }
                }
            } else {
                let reg = Registry::builtins();
                if let Some(id) = id {
                    let manifest = reg.manifest(&id).context("unknown component")?;
                    outputln!(
                        "{} · {}\n{}",
                        manifest.id,
                        manifest.version,
                        manifest.description
                    );
                    for (k, v) in &manifest.props {
                        outputln!("{k:32} {:8} {}", v.kind, v.default);
                    }
                } else {
                    for m in reg.manifests() {
                        outputln!("{:20} {}", m.id, m.name);
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_form_keyframes_and_cascade() -> Result<()> {
        let o = port::import(Path::new("tests/fixtures/card.html"), &[])?;
        assert!(o.gaps.is_empty(), "{:?}", o.gaps);
        assert_eq!(o.inputs.len(), 2);
        assert_eq!(o.document.title, "scrapsUI & Rust");
        let n = &o.document.root.children[0];
        assert_eq!(n.key, "card");
        assert_eq!(n.children[0].props["value"], "Project **Oak**");
        assert_eq!(n.children[3].kind, "slider");
        assert_eq!(n.children[3].props["value"], 5.0);
        assert_eq!(n.children[4].props["value"], "B");
        let b = &n.children[5];
        assert_eq!(b.style["background"], "#49cdb1");
        assert_eq!(b.style["hover-background"], "#61dcb3");
        assert_eq!(b.clips[0]["id"], "custom/css/enter");
        let d = Document::parse(&o.document.to_json()?)?;
        let mut rt = Runtime::new(Theme::dark(), move |ui| d.view(ui));
        rt.frame(vec2(600., 600.), 1., 0.)?;
        assert_eq!(rt.element("go").unwrap().visual.opacity, Some(0.));
        rt.frame(vec2(600., 600.), 1., 1.)?;
        assert_eq!(rt.element("go").unwrap().visual.opacity, Some(1.));
        Ok(())
    }
    #[test]
    fn gaps_are_reported_without_running_scripts() -> Result<()> {
        let o = port::import(Path::new("tests/fixtures/unsupported.html"), &[])?;
        assert_eq!(o.inputs.len(), 1);
        let report = serde_json::to_string(&o.gaps)?;
        for name in [
            "stylesheet omitted",
            "JavaScript omitted",
            "JavaScript event omitted",
            "content",
            "outside HTML folder",
            "@media",
        ] {
            assert!(report.contains(name), "{report}");
        }
        Ok(())
    }
    #[test]
    fn malformed_animation_rejected() {
        for s in [
            "@keyframes a{",
            "@keyframes a {x{opacity:0;}}",
            "@keyframes a {to{unknown:0;}}",
        ] {
            assert!(css::convert(s, None, "1s").is_err());
        }
    }
}
