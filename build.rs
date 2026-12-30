//! Discover data folders in a deterministic order. No native build tools are required.
use serde_json::Value;
use std::{
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};
fn paths(root: &Path) -> Vec<PathBuf> {
    let mut list = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    list.sort();
    list
}
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for p in paths(dir) {
        if p.is_dir() {
            collect(&p, out)
        } else if p.extension().is_some_and(|s| s == "json") {
            out.push(p);
        }
    }
}
// The target directory can outlive a checkout. Resolve asset paths when
// rustc expands the generated code, even when Cargo reuses the build output.
fn include_asset(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap();
    format!(r#"include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", {relative:?}))"#)
}

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    #[cfg(feature = "baked-spirv")]
    bake_shaders(&root, &out);
    // Expand module declarations in src/components.rs so #[path] is relative
    // to that file. Rustdoc can then link to the original component sources.
    let mut modules = String::from("macro_rules! declare_components { () => {\n");
    let mut factories = String::from("pub(crate) fn register(registry:&mut crate::Registry) {\n");
    println!("cargo:rerun-if-changed=components");
    for dir in paths(&root.join("components"))
        .into_iter()
        .filter(|p| p.is_dir())
    {
        let entry = dir.join("mod.rs");
        assert!(
            entry.is_file(),
            "missing component source at {}",
            entry.display()
        );
        let manifest = dir.join("data/component.json");
        let v: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        let id = v["id"].as_str().unwrap();
        assert!(
            id.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        );
        assert_eq!(dir.file_name().unwrap(), id);
        assert_eq!(v["entry"], id);
        writeln!(
            modules,
            r#"#[path="../components/{id}/mod.rs"] pub mod {id};"#
        )
        .unwrap();
        let manifest = include_asset(&root, &manifest);
        writeln!(
            factories,
            "registry.register({manifest},{id}::build).expect({id:?});"
        )
        .unwrap();
    }
    modules.push_str("}; }\n");
    fs::write(out.join("components.rs"), format!("{modules}{factories}}}")).unwrap();
    for folder in ["animations", "canvas", "scenes", "shaders/surfaces"] {
        println!("cargo:rerun-if-changed={folder}");
        let mut paths = vec![];
        collect(&root.join(folder), &mut paths);
        let mut rows = String::from("&[\n");
        let mut ids = std::collections::HashSet::new();
        for path in paths {
            let data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let id = data["id"].as_str().unwrap();
            assert!(ids.insert(id.to_string()), "duplicate id {id}");
            let asset = include_asset(&root, &path);
            if folder.ends_with("surfaces") {
                let wgsl = include_asset(&root, &path.with_extension("wgsl"));
                writeln!(rows, "({id:?},{asset},{wgsl}),").unwrap();
            } else {
                writeln!(rows, "({id:?},{asset}),").unwrap();
            }
        }
        rows.push(']');
        fs::write(
            out.join(format!("{}.rs", folder.rsplit('/').next().unwrap())),
            rows,
        )
        .unwrap();
    }
}

/// Optional pure Rust shader build. The application's dynamic WGSL entry
/// points continue to use the normal validated source path.
#[cfg(feature = "baked-spirv")]
fn bake_shaders(root: &Path, out: &Path) {
    use naga::{
        back::spv,
        valid::{Capabilities, ValidationFlags, Validator},
    };
    let mut options = spv::Options::default();
    // wgpu's SPIR-V reader accepts the same Y-up NDC as the source WGSL.
    options
        .flags
        .remove(spv::WriterFlags::ADJUST_COORDINATE_SPACE | spv::WriterFlags::DEBUG);
    for id in ["ui", "present", "filters"] {
        let path = root.join(format!("shaders/{id}.wgsl"));
        println!("cargo:rerun-if-changed=shaders/{id}.wgsl");
        let source = fs::read_to_string(path).unwrap();
        let shader = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&shader)
            .unwrap();
        let words = spv::write_vec(&shader, &info, &options, None).unwrap();
        let bytes = words
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        fs::write(out.join(format!("{id}.spv")), bytes).unwrap();
    }
}
