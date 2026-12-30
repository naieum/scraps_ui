//! Live developer previews with transactional updates. Compile and validate
//! outside the UI thread. The UI holds the last successful generation.
use crate::prelude::*;
use anyhow::{Context, Result, ensure};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct Revision {
    pub generation: u64,
    pub document: Option<Arc<Document>>,
    pub error: Option<String>,
}
struct Watch {
    stop: Sender<()>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}
#[derive(Clone, Default)]
pub struct LiveView {
    current: Signal<Revision>,
    watch: Option<Arc<Watch>>,
}
impl LiveView {
    pub fn new(first: Document) -> Result<Self> {
        let view = Self::default();
        view.install(Ok(first))?;
        Ok(view)
    }
    pub fn snapshot(&self) -> Revision {
        self.current.get()
    }
    pub fn install(&self, revision: Result<Document>) -> Result<u64> {
        match revision.and_then(|d| {
            d.validate()?;
            Ok(d)
        }) {
            Ok(document) => Ok(self.current.update(|v| {
                v.generation += 1;
                v.document = Some(Arc::new(document));
                v.error = None;
                v.generation
            })),
            Err(e) => {
                let msg = format!("{e:#}");
                self.current.update(|v| v.error = Some(msg));
                Err(e)
            }
        }
    }
    pub fn update_json(&self, source: &str) -> Result<u64> {
        self.install(Document::parse(source))
    }
    pub fn element(&self, ui: &Ui) -> Element {
        let snapshot = self.snapshot();
        let content = snapshot.document.map_or_else(
            || {
                col()
                    .center()
                    .child(text("Building preview…").text_color(ui.theme.fg_muted))
            },
            |d| d.view(ui),
        );
        if let Some(error) = snapshot.error {
            col()
                .size_full()
                .bg(ui.theme.bg)
                .child(content.flex_1())
                .child(
                    col()
                        .max_h(180.)
                        .scroll_y()
                        .bg(ui.theme.danger.opacity(0.14))
                        .p(12.)
                        .child(
                            text(format!(
                                "Build error · last good revision {}\n{error}",
                                snapshot.generation
                            ))
                            .mono()
                            .text_size(12.)
                            .text_color(ui.theme.danger)
                            .shrink(0.),
                        ),
                )
        } else {
            content
        }
    }
    /// Watch explicit files or source directories. The optional external build
    /// runs on a worker, and the event-loop waker is notified only on completion.
    pub fn watch(
        paths: Vec<PathBuf>,
        mut build: impl FnMut() -> Result<Document> + Send + 'static,
    ) -> Result<Self> {
        Self::watch_inputs(paths, move |_| build())
    }

    /// A file importer can replace the watched set after resolving its
    /// current linked stylesheets or assets. On failure the previous input
    /// list and last successfully rendered document are retained.
    pub fn watch_inputs(
        mut paths: Vec<PathBuf>,
        mut build: impl FnMut(&mut Vec<PathBuf>) -> Result<Document> + Send + 'static,
    ) -> Result<Self> {
        ensure!(!paths.is_empty(), "no files to watch");
        let (stop, receive) = channel();
        let mut view = Self::default();
        let worker = view.clone();
        let mut last = stamp(&paths);
        thread::Builder::new()
            .name("scraps_ui-view-reload".into())
            .spawn(move || {
                let mut first = true;
                loop {
                    let next = stamp(&paths);
                    if first || next != last {
                        first = false;
                        last = next;
                        let mut discovered = paths.clone();
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            let document = build(&mut discovered)?;
                            ensure!(!discovered.is_empty(), "no files to watch");
                            Ok(document)
                        }))
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("view builder panicked")));
                        if worker.install(result).is_ok() && discovered != paths {
                            // Keep the old stamps of already watched files
                            // to catch changes made during a long build.
                            let mut updated = stamp(&discovered);
                            for entry in &mut updated {
                                if let Ok(i) = last.binary_search_by(|prior| prior.0.cmp(&entry.0))
                                {
                                    *entry = last[i].clone();
                                }
                            }
                            paths = discovered;
                            last = updated;
                        }
                    }
                    if receive.recv_timeout(Duration::from_millis(125))
                        != Err(RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                }
            })?;
        view.watch = Some(Arc::new(Watch { stop }));
        Ok(view)
    }
    pub fn watch_json(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_owned();
        Self::watch(vec![path.clone()], move || {
            Document::parse(&std::fs::read_to_string(&path)?)
        })
    }
    /// Run a trusted Cargo binary that writes a Document to stdout. A process
    /// boundary keeps stale Rust function pointers out of retained UI state.
    pub fn watch_cargo(manifest: impl AsRef<Path>) -> Result<Self> {
        let manifest = manifest.as_ref().canonicalize()?;
        let src = manifest
            .parent()
            .context("expected a manifest directory")?
            .join("src");
        Self::watch(vec![manifest.clone(), src], move || {
            Self::build_cargo(&manifest)
        })
    }

    /// Build and run a trusted document generator once. Its stdout must be
    /// one UTF-8 JSON document. This executes code from the project.
    pub fn build_cargo(manifest: impl AsRef<Path>) -> Result<Document> {
        let manifest = manifest.as_ref().canonicalize()?;
        let result = Command::new("cargo")
            .args(["run", "--quiet", "--manifest-path"])
            .arg(&manifest)
            .current_dir(manifest.parent().unwrap())
            .output()
            .context("starting Cargo view builder")?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Document::parse(std::str::from_utf8(&result.stdout)?)
    }
}
fn stamp(paths: &[PathBuf]) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    fn visit(path: &Path, out: &mut Vec<(PathBuf, u64, Option<std::time::SystemTime>)>) {
        let Ok(meta) = path.symlink_metadata() else {
            return;
        };
        if meta.is_dir() {
            if let Ok(files) = path.read_dir() {
                for file in files.flatten() {
                    visit(&file.path(), out);
                }
            }
        } else {
            out.push((path.to_owned(), meta.len(), meta.modified().ok()));
        }
    }
    let mut out = vec![];
    for p in paths {
        visit(p, &mut out);
    }
    out.sort_unstable();
    out
}
