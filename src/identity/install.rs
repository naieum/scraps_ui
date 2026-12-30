use super::*;
use std::io::{ErrorKind, Write};
use std::sync::atomic::{AtomicU64, Ordering};
pub fn data_home() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(dir);
    }
    Ok(
        PathBuf::from(std::env::var_os("HOME").context("missing XDG_DATA_HOME and HOME")?)
            .join(".local/share"),
    )
}
#[derive(Default, Debug, Clone, Serialize)]
pub struct InstallReport {
    pub written: usize,
    pub unchanged: usize,
    pub removed: usize,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    schema: u32,
    id: String,
    files: BTreeMap<PathBuf, u32>,
}
impl Marker {
    fn path(root: &Path, id: &str) -> PathBuf {
        root.join("scraps_ui/installed").join(format!("{id}.json"))
    }
    fn read(root: &Path, id: &str) -> Result<Option<Self>> {
        ensure!(valid_app_id(id), "invalid app id");
        let path = Self::path(root, id);
        let Some(bytes) = read_file(root, &path)? else {
            return Ok(None);
        };
        let marker: Self = serde_json::from_slice(&bytes)?;
        ensure!(
            marker.schema == 1 && id == marker.id,
            "unrecognized installation marker"
        );
        for p in marker.files.keys() {
            ensure!(
                relative(p)
                    && (p == Path::new(&format!("applications/{id}.desktop"))
                        || p == Path::new(&format!("metainfo/{id}.metainfo.xml"))
                        || (p.starts_with("icons/hicolor")
                            && p.parent()
                                .and_then(|x| x.file_name())
                                .is_some_and(|n| n == "apps")
                            && p.extension().is_some_and(|n| n == "png" || n == "svg"))),
                "invalid installed path"
            );
        }
        Ok(Some(marker))
    }
    fn check(&self, root: &Path) -> Result<()> {
        for (p, hash) in &self.files {
            let path = root.join(p);
            if let Some(old) = read_file(root, &path)? {
                ensure!(
                    crc32fast::hash(&old) == *hash,
                    "preserving modified file {}",
                    path.display()
                );
            }
        }
        Ok(())
    }
}
fn read_file(root: &Path, path: &Path) -> Result<Option<Vec<u8>>> {
    let mut dir = root.to_owned();
    for part in path.strip_prefix(root)?.components() {
        dir.push(part);
        match dir.symlink_metadata() {
            Ok(m) => ensure!(!m.is_symlink(), "refusing symlink {}", dir.display()),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        }
    }
    ensure!(
        dir.is_file() && dir.metadata()?.len() <= 128 * 1024 * 1024,
        "expected a regular file"
    );
    Ok(Some(fs::read(dir)?))
}
pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().context("expected output directory")?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".bui-{}-{}.tmp",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.with_context(|| format!("writing {}", path.display()))
}
fn delete(path: &Path, report: &mut InstallReport) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => report.removed += 1,
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
impl AppIdentity {
    /// Explicit opt-in. A checksum ledger detects foreign files and local edits.
    pub fn install_user(&self, root: &Path) -> Result<InstallReport> {
        let id = &self.manifest.id;
        let files = self.integration()?;
        let previous = Marker::read(root, id)?.unwrap_or_else(|| Marker {
            schema: 1,
            id: id.clone(),
            files: Default::default(),
        });
        previous.check(root)?;
        let mut result = InstallReport::default();
        let mut changes = vec![];
        for (p, bytes) in &files {
            let path = root.join(p);
            if let Some(old) = read_file(root, &path)? {
                ensure!(
                    previous.files.contains_key(p),
                    "refusing to overwrite unmanaged file {}",
                    path.display()
                );
                if old == *bytes {
                    result.unchanged += 1;
                    continue;
                }
            }
            changes.push((path, bytes));
        }
        let marker = Marker {
            schema: 1,
            id: id.clone(),
            files: files
                .iter()
                .map(|(p, b)| (p.clone(), crc32fast::hash(b)))
                .collect(),
        };
        for (path, bytes) in changes {
            write_file(&path, bytes)?;
            result.written += 1;
        }
        for p in previous.files.keys().filter(|p| !files.contains_key(*p)) {
            delete(&root.join(p), &mut result)?;
        }
        if marker.files != previous.files || result.written > 0 {
            write_file(
                &Marker::path(root, id),
                &serde_json::to_vec_pretty(&marker)?,
            )?;
        }
        Ok(result)
    }
}
pub fn remove_user(root: &Path, id: &str) -> Result<InstallReport> {
    let mut result = InstallReport::default();
    if let Some(marker) = Marker::read(root, id)? {
        marker.check(root)?;
        for p in marker.files.keys() {
            delete(&root.join(p), &mut result)?;
        }
        fs::remove_file(Marker::path(root, id))?;
    }
    Ok(result)
}
