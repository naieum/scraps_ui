//! Bounds reads before parsing. New files are written alongside the
//! destination so the final rename is atomic on the same filesystem.
use crate::Result;
use anyhow::ensure;
use std::{
    io::{Read, Write},
    path::Path,
};

pub(crate) fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= limit,
        "{} exceeds the {} byte limit",
        path.display(),
        limit
    );
    Ok(bytes)
}

pub(crate) fn write(path: &Path, object: &impl serde::Serialize, limit: u64) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(object)?;
    bytes.push(b'\n');
    ensure!(
        bytes.len() as u64 <= limit,
        "{} exceeds the {} byte limit",
        path.display(),
        limit
    );
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(&bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
