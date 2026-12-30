use anyhow::Result;
use scraps_ui::{TextSystem, prelude::*};
const SOURCE: &str = include_str!("../examples/live/counter.bui.json");
fn label(rt: &Runtime) -> &str {
    &rt.element("value").unwrap().text.as_ref().unwrap().value
}
#[test]
fn swaps_without_losing_host_state() -> Result<()> {
    let view = LiveView::new(Document::parse(SOURCE)?)?;
    let clone = view.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| clone.element(ui),
        TextSystem::new(false),
    );
    let size = vec2(460., 320.);
    rt.frame(size, 1., 0.)?;
    assert_eq!(label(&rt), "Count  0");
    rt.click(rt.bounds("plus").unwrap().center());
    rt.frame(size, 1., 0.02)?;
    assert_eq!(label(&rt), "Count  1");
    assert!(view.update_json("{").is_err());
    assert!(
        view.update_json(&SOURCE.replace("button", "bad_component"))
            .is_err()
    );
    assert!(
        view.update_json(&SOURCE.replace("\"plus\"", "\"value\""))
            .is_err()
    );
    assert_eq!(view.snapshot().generation, 1);
    rt.frame(size, 1., 0.05)?;
    assert_eq!(label(&rt), "Count  1");
    assert_eq!(
        view.update_json(&SOURCE.replace("Count  {}", "Items {}"))?,
        2
    );
    rt.frame(size, 1., 0.08)?;
    assert_eq!(label(&rt), "Items 1");
    assert!(view.snapshot().error.is_none());
    Ok(())
}
#[test]
fn watcher_rebuilds_changed_source() -> Result<()> {
    let path = std::env::temp_dir().join(format!("scraps_ui-reload-{}.json", std::process::id()));
    std::fs::write(&path, SOURCE)?;
    let live = LiveView::watch_json(&path)?;
    let until = |generation| {
        let start = std::time::Instant::now();
        while live.snapshot().generation < generation {
            assert!(
                start.elapsed().as_secs() < 3,
                "reload timeout: {:?}",
                live.snapshot().error
            );
            std::thread::park_timeout(std::time::Duration::from_millis(10));
        }
    };
    until(1);
    std::fs::write(&path, SOURCE.replace("Add one", "Plus"))?;
    until(2);
    drop(live);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn watcher_discovers_new_inputs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("input");
    let a = dir.path().join("a");
    let b = dir.path().join("second");
    std::fs::write(&root, "a")?;
    std::fs::write(&a, SOURCE)?;
    std::fs::write(&b, SOURCE.replace("Count", "Initial"))?;
    let file = root.clone();
    let live = LiveView::watch_inputs(vec![file.clone()], move |watched| {
        let selected = file.with_file_name(std::fs::read_to_string(&file)?);
        *watched = vec![file.clone(), selected.clone()];
        Document::parse(&std::fs::read_to_string(selected)?)
    })?;
    let until = |query: &str| -> Result<()> {
        let start = std::time::Instant::now();
        loop {
            let state = live.snapshot();
            if let Some(doc) = state.document
                && doc.to_json()?.contains(query)
            {
                return Ok(());
            }
            anyhow::ensure!(
                start.elapsed().as_secs() < 10,
                "reload timed out looking for {query}: {:?}",
                state.error
            );
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    };
    until("Count")?;
    std::fs::write(&root, "second")?;
    until("Initial")?;
    std::fs::write(&b, SOURCE.replace("Count", "Changed"))?;
    until("Changed")?;
    Ok(())
}

#[test]
#[ignore = "compiles and runs a local Rust fixture with Cargo"]
fn rust_preview_recovers_from_build_errors() -> Result<()> {
    use std::{
        fs,
        time::{Duration, Instant},
    };
    let dir = tempfile::tempdir()?;
    let manifest = dir.path().join("Cargo.toml");
    let main = dir.path().join("src/main.rs");
    fs::create_dir_all(main.parent().unwrap())?;
    fs::write(
        &manifest,
        "[package]\nname='live-fixture'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )?;
    let make = |json: &str| format!("fn main(){{println!(\"{{}}\",{json:?});}}");
    fs::write(&main, make(SOURCE))?;
    let live = LiveView::watch_cargo(manifest)?;
    let wait = |generation: u64, error: bool| -> Result<()> {
        let start = Instant::now();
        loop {
            let current = live.snapshot();
            if current.generation == generation && current.error.is_some() == error {
                return Ok(());
            }
            anyhow::ensure!(
                start.elapsed() < Duration::from_secs(40),
                "reload timed out: {:?}",
                current.error
            );
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    wait(1, false)?;
    let size = vec2(460., 320.);
    let preview = live.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| preview.element(ui),
        TextSystem::new(false),
    );
    rt.frame(size, 1., 0.)?;
    assert!(rt.click_key("plus"));
    rt.frame(size, 1., 0.1)?;
    assert_eq!(label(&rt), "Count  1");
    fs::write(&main, "compile_error!(\"deliberate failure\");")?;
    wait(1, true)?;
    rt.frame(size, 1., 0.2)?;
    assert_eq!(label(&rt), "Count  1");
    fs::write(&main, make(&SOURCE.replace("Count  {}", "New count: {}")))?;
    wait(2, false)?;
    rt.frame(size, 1., 0.3)?;
    assert_eq!(label(&rt), "New count: 1");
    Ok(())
}
