use super::install::write_file;
use super::*;
use std::io::Write;
pub(super) type Files = BTreeMap<PathBuf, Vec<u8>>;

fn validate_png(size: u32, png: &[u8]) -> Result<()> {
    ensure!(
        png.len() >= 24
            && png.starts_with(b"\x89PNG\r\n\x1a\n")
            && png[16..20] == size.to_be_bytes()
            && png[20..24] == size.to_be_bytes(),
        "wrong PNG icon dimensions"
    );
    Ok(())
}
/// Create an ICONDIR with embedded PNG payloads. Width 256 uses a zero byte.
pub fn ico(images: &BTreeMap<u32, Vec<u8>>) -> Result<Vec<u8>> {
    let images = images
        .iter()
        .filter(|(size, _)| **size <= 256)
        .collect::<Vec<_>>();
    ensure!(!images.is_empty(), "no image for ICO");
    let mut out = vec![0, 0, 1, 0];
    out.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for &(n, png) in &images {
        ensure!(*n > 0, "empty ICO size");
        validate_png(*n, png)?;
        let b = *n as u8;
        out.extend([b, b, 0, 0, 1, 0, 32, 0]);
        out.extend(u32::try_from(png.len())?.to_le_bytes());
        out.extend(u32::try_from(offset)?.to_le_bytes());
        offset += png.len();
    }
    for (_, png) in images {
        out.extend(png);
    }
    Ok(out)
}
const TYPES: [(u32, &[u8; 4]); 7] = [
    (16, b"icp4"),
    (32, b"icp5"),
    (64, b"icp6"),
    (128, b"ic07"),
    (256, b"ic08"),
    (512, b"ic09"),
    (1024, b"ic10"),
];
pub fn icns(images: &BTreeMap<u32, Vec<u8>>) -> Result<Vec<u8>> {
    let mut out = b"icns\0\0\0\0".to_vec();
    for (size, kind) in TYPES {
        if let Some(png) = images.get(&size) {
            validate_png(size, png)?;
            out.extend(kind);
            out.extend(u32::try_from(8 + png.len())?.to_be_bytes());
            out.extend(png);
        }
    }
    ensure!(out.len() > 8, "no usable ICNS sizes");
    let len = u32::try_from(out.len())?;
    out[4..8].copy_from_slice(&len.to_be_bytes());
    Ok(out)
}
impl AppIdentity {
    fn encoded(&self, all: bool) -> Result<BTreeMap<u32, Vec<u8>>> {
        self.manifest.validate()?;
        let mut sizes: BTreeSet<_> = self.manifest.icon.sizes.iter().copied().collect();
        if all {
            sizes.extend(
                TYPES
                    .iter()
                    .map(|(n, _)| *n)
                    .filter(|n| *n <= self.icon.width()),
            );
        }
        sizes
            .into_iter()
            .map(|n| Ok((n, self.icon.resized(n, n)?.png()?)))
            .collect()
    }
    fn desktop_files(&self, bitmaps: &BTreeMap<u32, Vec<u8>>) -> Files {
        let m = &self.manifest;
        let id = &m.id;
        let name = m.icon_name();
        let mut files = Files::new();
        files.insert(
            format!("applications/{id}.desktop").into(),
            m.desktop_entry().into_bytes(),
        );
        files.insert(
            format!("metainfo/{id}.metainfo.xml").into(),
            m.metainfo().into_bytes(),
        );
        for size in &m.icon.sizes {
            files.insert(
                format!("icons/hicolor/{size}x{size}/apps/{name}.png").into(),
                bitmaps[size].clone(),
            );
        }
        if let Some(svg) = self.svg.as_ref().or(self.symbolic.as_ref()) {
            files.insert(
                format!("icons/hicolor/scalable/apps/{name}.svg").into(),
                svg.clone(),
            );
        }
        if let Some(svg) = &self.symbolic {
            files.insert(
                format!("icons/hicolor/symbolic/apps/{name}-symbolic.svg").into(),
                svg.clone(),
            );
        }
        files
    }
    pub(super) fn integration(&self) -> Result<Files> {
        Ok(self.desktop_files(&self.encoded(false)?))
    }
    /// Generate the staging tree, including native metadata and a Rust asset module.
    pub fn generate(&self, root: impl AsRef<Path>) -> Result<Vec<PathBuf>> {
        let root = root.as_ref();
        let m = &self.manifest;
        let id = &m.id;
        let name = m.icon_name();
        let bitmaps = self.encoded(true)?;
        let mut paths = vec![];
        let mut write = |relative: &str, bytes: &[u8]| -> Result<()> {
            let path = root.join(relative);
            write_file(&path, bytes)?;
            paths.push(path);
            Ok(())
        };
        for (k, v) in self.desktop_files(&bitmaps) {
            write(&format!("share/{}", k.display()), &v)?;
        }
        let ico = ico(&bitmaps)?;
        write("icon.ico", &ico)?;
        write("icon.icns", &icns(&bitmaps)?)?;
        write("win32/icon.ico", &ico)?;
        write("win32/app.rc", m.windows_rc().as_bytes())?;
        write("Info.plist", m.plist().as_bytes())?;
        write(
            &format!("packaging/flatpak/{id}.yml"),
            m.flatpak().as_bytes(),
        )?;
        write("packaging/snap/snapcraft.yaml", m.snapcraft().as_bytes())?;
        write(
            &format!("packaging/snap/gui/{id}.desktop"),
            m.desktop_entry().as_bytes(),
        )?;
        write(&format!("packaging/snap/gui/{name}.png"), &self.icon.png()?)?;
        let mut code=b"// Generated by scraps_ui iconpack. Include this file as a module.\npub fn identity() -> scraps_ui::anyhow::Result<scraps_ui::AppIdentity> {\n    scraps_ui::AppIdentity::from_assets(include_str!(\"app.scraps_ui.json\"), |p| match p.to_str() {\n".to_vec();
        write(
            "generated/app.scraps_ui.json",
            &serde_json::to_vec_pretty(m)?,
        )?;
        let png = self.icon.png()?;
        let mut assets = vec![(&m.icon.master, png.as_slice())];
        if let (Some(path), Some(bytes)) = (&m.icon.svg, &self.svg) {
            assets.push((path, bytes));
        }
        if let (Some(path), Some(bytes)) = (&m.icon.symbolic, &self.symbolic) {
            assets.push((path, bytes));
        }
        assets.sort_by_key(|(p, _)| *p);
        assets.dedup_by_key(|(p, _)| *p);
        for (n, (p, bytes)) in assets.into_iter().enumerate() {
            let asset = format!("icon-{n}.{}", p.extension().unwrap().to_string_lossy());
            write(&format!("generated/{asset}"), bytes)?;
            writeln!(
                code,
                "        Some({:?}) => Ok(include_bytes!({asset:?}).to_vec()),",
                p.to_string_lossy()
            )?;
        }
        code.extend(
            b"        _ => scraps_ui::anyhow::bail!(\"unknown identity asset\"),\n    })\n}\n",
        );
        write("generated/app_identity.rs", &code)?;
        Ok(paths)
    }
    /// Stage an unsigned local .app from an existing executable.
    pub fn mac_bundle(&self, root: &Path, binary: &Path) -> Result<()> {
        let m = &self.manifest;
        let all = self.encoded(true)?;
        ensure!(
            binary.is_file() && relative(Path::new(m.binary_name())),
            "expected executable and safe bundle name"
        );
        let dir = root.join("Contents");
        write_file(&dir.join("Info.plist"), m.plist().as_bytes())?;
        write_file(&dir.join("Resources/icon.icns"), &icns(&all)?)?;
        executable(&dir.join("MacOS").join(m.binary_name()), &fs::read(binary)?)
    }
    /// Build an AppDir without invoking any packaging utilities.
    pub fn app_dir(&self, root: &Path, binary: &Path) -> Result<()> {
        let m = &self.manifest;
        let name = m.binary_name();
        ensure!(
            token(name) && binary.is_file(),
            "AppDir requires a simple executable name"
        );
        let bytes = fs::read(binary)?;
        for (k, v) in self.integration()? {
            write_file(&root.join("usr/share").join(k), &v)?;
        }
        let png = self.icon.png()?;
        write_file(
            &root.join(format!("{}.desktop", m.id)),
            m.desktop_entry().as_bytes(),
        )?;
        write_file(&root.join(format!("{}.png", m.icon_name())), &png)?;
        write_file(&root.join(".DirIcon"), &png)?;
        executable(&root.join("usr/bin").join(name), &bytes)?;
        executable(&root.join("AppRun"),format!("#!/bin/sh\nhere=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd) || exit 1\nexec \"$here/usr/bin/{name}\" \"$@\"\n").as_bytes())
    }
}
fn executable(path: &Path, bytes: &[u8]) -> Result<()> {
    write_file(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}
