use anyhow::Result;
use scraps_ui::{
    TextSystem,
    prelude::*,
    terminal::{self, vt100},
};

#[test]
fn vt_modes_utf8_and_input() -> Result<()> {
    let term = Terminal::new(40, 5, 200);
    term.feed("\x1b]2;Workbench\x07\x1b[38;2;2;17;49mHi\x1b[0m 🌿\x1b[?2004h");
    assert_eq!(term.title(), "Workbench");
    assert_eq!(term.contents(), "Hi 🌿");
    assert!(term.screen(|s| s.cell(0, 0).unwrap().fgcolor() == vt100::Color::Rgb(2, 17, 49)));
    let sent = Signal::new(Vec::<u8>::new());
    let output = sent.clone();
    term.on_input(move |b| output.update(|v| v.extend(b)));
    term.paste("hello\nworld")?;
    assert_eq!(sent.get(), b"\x1b[200~hello\nworld\x1b[201~");
    assert_eq!(
        terminal::encode_key(&Key::Up, Modifiers::default(), true).unwrap(),
        b"\x1bOA"
    );
    assert_eq!(
        terminal::encode_key(
            &Key::Char("c".into()),
            Modifiers {
                ctrl: true,
                ..Default::default()
            },
            false
        )
        .unwrap(),
        [3]
    );
    let model = term.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| model.element().size_full().key("term"),
        TextSystem::new(false),
    );
    rt.frame(vec2(720., 340.), 1., 0.)?;
    assert!(rt.focus("term"));
    rt.handle(Input::Text("ls".into()));
    rt.handle(Input::key(Key::Enter));
    assert!(sent.get().ends_with(b"ls\r"));
    rt.frame(vec2(720., 340.), 1., 0.1)?;
    let push = term.writer();
    std::thread::spawn(move || push(b"\r\nbackground"))
        .join()
        .unwrap();
    assert!(rt.needs_frame(0.11));
    rt.frame(vec2(720., 340.), 1., 0.11)?;
    assert!(!rt.stats.built);
    assert!(term.contents().contains("background"));
    Ok(())
}
#[test]
fn scrollback_and_resize() -> Result<()> {
    let t = Terminal::new(40, 2, 100);
    t.feed("top\r\nmiddle\r\nbottom");
    t.scroll_to(1);
    assert!(t.contents().contains("top"));
    t.resize(64, 10)?;
    assert_eq!(t.size(), (64, 10));
    Ok(())
}
#[cfg(all(feature = "pty", unix))]
#[test]
fn child_io_and_reaping() -> Result<()> {
    use terminal::CommandBuilder;
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", "read value; printf 'done-%s' \"$value\""]);
    let t = Terminal::spawn(command, 60, 12, 200)?;
    t.resize(64, 11)?;
    t.send(b"abc\r")?;
    let start = std::time::Instant::now();
    while !t.contents().contains("done-abc") || t.try_wait()?.is_none() {
        assert!(start.elapsed().as_secs() < 5, "output: {:?}", t.contents());
        std::thread::yield_now();
    }
    t.detach();
    Ok(())
}

#[cfg(all(feature = "pty", unix))]
#[test]
fn explicit_shell_options_and_working_directory() -> Result<()> {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("fixture"), "rust-terminal-ok")?;
    let props = Props::new()
        .set("cols", 42)
        .set("rows", 5)
        .set("shell", "/bin/sh")
        .set("cwd", dir.path().to_string_lossy().as_ref())
        .set("command", "cat fixture");
    let term = Terminal::spawn_from_props(&props)?;
    assert_eq!(term.size(), (42, 5));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !term.contents().contains("rust-terminal-ok") || term.try_wait()?.is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "{:?}",
            term.contents()
        );
        std::thread::yield_now();
    }
    Ok(())
}
