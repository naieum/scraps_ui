//! Exercise the actual CLI boundary, including separate data and diagnostics.
use serde_json::{Value, json};
use std::process::{Command, Output};

const CLI: &str = env!("CARGO_BIN_EXE_scraps_ui");
const CARD: &str = "tests/fixtures/card.html";

fn invoke(args: &[&str]) -> Output {
    Command::new(CLI)
        .args(args)
        .output()
        .expect("start scraps_ui")
}

fn success(args: &[&str]) -> String {
    let result = invoke(args);
    assert!(
        result.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn catalog_outputs_machine_readable_clips() {
    let list = success(&["catalog"]);
    assert_eq!(
        list.lines().count(),
        scraps_ui::Registry::builtins().manifests().count()
    );
    assert!(list.lines().any(|line| line.starts_with("slider ")));
    let ids = success(&["catalog", "--animations"]);
    assert_eq!(ids.lines().count(), scraps_ui::animation::PRESETS.len());
    let id = ids.lines().next().unwrap();
    let source = success(&["catalog", "--animations", id]);
    let clip: Value = serde_json::from_str(&source).unwrap();
    assert_eq!(clip["id"], id);
    assert!(!invoke(&["catalog", "missing-component"]).status.success());
}

#[cfg(unix)]
#[test]
fn closed_stdout_is_a_normal_exit() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = Command::new(CLI)
        .args(["catalog", "--animations"])
        .stdout(writer)
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(output.stderr.is_empty());
}

#[test]
fn port_all_formats_and_refuse_lossy_conversions_in_strict_mode() {
    let json = success(&["port", CARD, "--format", "json", "--strict"]);
    let doc = scraps_ui::Document::parse(&json).unwrap();
    doc.validate().unwrap();
    assert_eq!(doc.title, "scrapsUI & Rust");
    let standalone = success(&["port", CARD]);
    assert!(standalone.contains("App::run("));
    let builder = success(&["port", CARD, "--format", "builder"]);
    assert!(builder.contains("doc.to_json()"));
    assert!(!builder.contains("App::run("));
    let failed = invoke(&["port", "tests/fixtures/unsupported.html", "--strict"]);
    assert!(!failed.status.success());
    assert!(failed.stdout.is_empty());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("JavaScript omitted"));
}

#[test]
fn inspect_uses_logical_dimensions_and_rejects_invalid_viewports() {
    let snapshot = success(&[
        "inspect", CARD, "--width", "600", "--height", "400", "--scale", "1.5", "--time", "0.5",
        "--json",
    ]);
    let snapshot: Value = serde_json::from_str(&snapshot).unwrap();
    assert_eq!(snapshot["size"], json!([600., 400.]));
    assert_eq!(snapshot["scale"], 1.5);
    assert!(
        snapshot["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["key"] == "go")
    );
    for args in [["--width", "0"], ["--scale", "NaN"], ["--time", "inf"]] {
        let output = invoke(&["inspect", CARD, args[0], args[1]]);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn anim_writes_a_runtime_clip() {
    let source = success(&[
        "anim",
        "tests/fixtures/card.css",
        "--name",
        "enter",
        "--timing",
        "360ms ease both",
    ]);
    scraps_ui::Clip::parse(&source).unwrap();
}
