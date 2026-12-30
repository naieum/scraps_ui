use anyhow::Result;
use scraps_ui::{AppIdentity, AppManifest, Image, identity::*};
use std::{fs, path::PathBuf};
const VALID: &str = r#"{
    "id":"dev.example.Sampler","name":"Sampler & Tools","comment":"A <small> app","exec":"Sample App",
    "homepage":"https://example.invalid/?x=1&y=2", "categories":["Utility"],"keywords":["sample","test"],
    "mime_types":["image/png"],"exec_args":["--title","5% off","%F"],
    "actions":[{"id":"show","name":"Show","args":["--show"]}],
    "icon":{"master":"icon.png","sizes":[16,24,32],"symbolic":"symbol.svg"}
}"#;
fn app() -> Result<AppIdentity> {
    let png = Image::rgba(32, 32, [20, 40, 250, 128].repeat(32 * 32))?.png()?;
    AppIdentity::from_assets(VALID, |p| {
        Ok(if p.ends_with("symbol.svg") {
            br#"<svg width="10" height="10" xmlns="http://www.w3.org/2000/svg"><circle cx="5" cy="5" r="5"/></svg>"#.to_vec()
        } else {
            png.clone()
        })
    })
}
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "scraps_ui-identity-{}-{label}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn validation_and_escaping() -> Result<()> {
    let a = app()?;
    let m = &a.manifest;
    assert_eq!(m.wm_class(), "Sampler");
    let entry = m.desktop_entry();
    assert!(entry.contains("Exec=\"Sample App\" --title \"5%% off\" %F\n"));
    assert!(entry.contains("[Desktop Action show]\nName=Show\nExec=\"Sample App\" --show"));
    assert!(m.metainfo().contains("A &lt;small&gt; app"));
    assert!(m.plist().contains("Sampler &amp; Tools"));
    assert_eq!(exec_argument("foo$bar"), r#""foo\\$bar""#);
    assert_eq!(exec_argument("%U"), "%U");
    for (k, v) in [
        ("dev.example.Sampler", "x"),
        ("dev.example.Sampler", "dev.3x.Bad"),
        ("Sampler & Tools", ""),
        ("icon.png", "../icon.png"),
        ("16,24", "16,16"),
        ("image/png", "image png"),
        ("https:", "javascript:"),
        ("keywords", "unknown"),
    ] {
        assert!(AppManifest::parse(&VALID.replace(k, v)).is_err(), "{v}");
    }
    let image = Image::rgba(32, 16, vec![255; 32 * 16 * 4])?.png()?;
    assert!(AppIdentity::from_assets(VALID, |_| Ok(image.clone())).is_err());
    Ok(())
}
#[test]
fn pack_roundtrips_png_ico_and_icns() -> Result<()> {
    let a = app()?;
    let temp = Temp::new("pack");
    let paths = a.generate(&temp.0)?;
    assert!(paths.len() >= 17);
    assert_eq!(Image::load(temp.0.join("icon.ico"))?.width(), 32);
    let icns = fs::read(temp.0.join("icon.icns"))?;
    assert_eq!(&icns[..4], b"icns");
    assert_eq!(
        u32::from_be_bytes(icns[4..8].try_into()?) as usize,
        icns.len()
    );
    let mut cursor = 8;
    for size in [16, 32] {
        let end = cursor + u32::from_be_bytes(icns[cursor + 4..cursor + 8].try_into()?) as usize;
        let icon = Image::decode(&icns[cursor + 8..end])?;
        assert_eq!(icon.width(), size);
        assert_eq!(&icon.pixels()[..4], &[10, 20, 125, 128]);
        cursor = end;
    }
    assert_eq!(cursor, icns.len());
    assert!(
        temp.0
            .join("share/icons/hicolor/scalable/apps/dev.example.Sampler.svg")
            .exists()
    );
    Ok(())
}
#[test]
fn installation_preserves_user_changes_and_foreign_files() -> Result<()> {
    let a = app()?;
    let id = &a.manifest.id;
    let temp = Temp::new("install");
    let dir = &temp.0;
    let desktop = dir.join("applications/dev.example.Sampler.desktop");
    fs::create_dir_all(desktop.parent().unwrap())?;
    fs::write(&desktop, "other")?;
    assert!(a.install_user(dir).is_err());
    assert_eq!(fs::read_to_string(&desktop)?, "other");
    fs::remove_file(&desktop)?;
    let count = a.install_user(dir)?.written;
    assert_eq!(count, 7);
    assert_eq!(a.install_user(dir)?.unchanged, count);
    fs::write(&desktop, "custom")?;
    assert!(remove_user(dir, id).is_err());
    assert_eq!(fs::read_to_string(&desktop)?, "custom");
    fs::write(&desktop, a.manifest.desktop_entry())?;
    assert_eq!(remove_user(dir, id)?.removed, count);
    assert_eq!(remove_user(dir, id)?.removed, 0);
    assert!(!desktop.exists());
    Ok(())
}
