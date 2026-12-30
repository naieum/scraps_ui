#![cfg(feature = "desktop")]

use scraps_ui::{
    EventResponse, WindowInput,
    prelude::*,
    winit::{
        dpi::PhysicalPosition,
        event::{DeviceId, WindowEvent},
    },
};

#[test]
fn linux_display_selection_is_explicit() {
    #[cfg(target_os = "linux")]
    assert!(
        WindowOptions::default()
            .app_id
            .is_some_and(|s| !s.is_empty())
    );
    for id in ["", "  ", "example\0broken", "test\nwindow"] {
        assert!(WindowOptions::default().app_id(id).validate().is_err());
    }
    assert_eq!("auto".parse::<LinuxDisplay>().unwrap(), LinuxDisplay::Auto);
    assert_eq!(
        "Wayland".parse::<LinuxDisplay>().unwrap(),
        LinuxDisplay::Wayland
    );
    assert_eq!("X11".parse::<LinuxDisplay>().unwrap(), LinuxDisplay::X11);
    assert!("vulkan".parse::<LinuxDisplay>().is_err());
    let options = WindowOptions::new("Gallery", 640, 480)
        .app_id("io.github.naieum.scrapsUI.Gallery")
        .linux_display(LinuxDisplay::Wayland);
    assert_eq!(
        options.app_id.as_deref(),
        Some("io.github.naieum.scrapsUI.Gallery")
    );
    assert_eq!(options.linux_display, LinuxDisplay::Wayland);
}

#[test]
fn pointer_translation_after_fractional_scale_change() -> scraps_ui::Result<()> {
    let mut rt = Runtime::new(Theme::dark(), |_| {
        col()
            .p(20.)
            .child(div().key("hit").size(50., 20.).on_click(|_| {}))
    });
    let mut events = WindowInput::default();
    for (i, scale) in [1., 1.25, 1.5, 2.].into_iter().enumerate() {
        let time = i as f64;
        rt.frame(vec2(400., 240.), scale as f32, time)?;
        let motion = |x: f64| WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: PhysicalPosition::new(x * scale, 30. * scale),
        };
        let EventResponse { consumed, .. } = events.handle(&mut rt, &motion(53.), scale, time);
        assert!(consumed, "missed the scaled button at {scale}");
        assert_eq!(rt.hovered_element(), Some("hit"));
        assert!(!events.handle(&mut rt, &motion(72.), scale, time).consumed);
        let _ = events.handle(&mut rt, &WindowEvent::Focused(false), scale, time);
    }
    Ok(())
}

// Requires a disposable compositor session. Explicitly opt in even when
// invoking the entire ignored GPU and device test suite.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "sets the clipboard in an isolated Wayland session"]
fn wayland_clipboard_interoperates() -> scraps_ui::Result<()> {
    if std::env::var("SCRAPS_UI_TEST_CLIPBOARD").as_deref() != Ok("1") {
        eprintln!("skipping clipboard mutation without SCRAPS_UI_TEST_CLIPBOARD=1");
        return Ok(());
    }
    use std::process::Command;
    assert!(std::env::var_os("DISPLAY").is_none());
    assert!(std::env::var_os("WAYLAND_DISPLAY").is_some());
    let mut clipboard = arboard::Clipboard::new()?;
    let text = "scrapsUI · Wayland 🦀\nΑθήνα";
    clipboard.set_text(text)?;
    let output = Command::new("wl-paste").arg("--no-newline").output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout)?, text);
    let incoming = "Typed view → Rust";
    assert!(Command::new("wl-copy").arg(incoming).status()?.success());
    assert_eq!(clipboard.get_text()?, incoming);
    Ok(())
}

#[test]
fn two_runtimes_keep_input_local_and_wake_only_signal_readers() -> scraps_ui::Result<()> {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let title = Signal::new(String::from("First"));
    let runtime = |read: bool| {
        let shared = title.clone();
        let mut rt = Runtime::with_text(
            Theme::default(),
            move |ui| {
                let local = ui.signal("count", 0_u32);
                col![
                    text("").bind_text(local.clone()).key("local"),
                    button("Increment")
                        .key("button")
                        .on_click(move |_| local.update(|n| *n += 1))
                ]
                .child_if(read, || text("").bind_text(shared.clone()).key("shared"))
            },
            scraps_ui::TextSystem::new(false),
        );
        let woken = Arc::new(AtomicUsize::new(0));
        let count = woken.clone();
        rt.set_waker(Arc::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
        }));
        (rt, woken)
    };
    let (mut a, aw) = runtime(true);
    let (mut b, bw) = runtime(true);
    let (mut idle, idle_wakes) = runtime(false);
    for rt in [&mut a, &mut b, &mut idle] {
        rt.frame(vec2(320., 240.), 1., 0.)?;
        assert!(rt.ui.window_handle().is_none());
    }
    assert!(a.click_key("button"));
    a.frame(vec2(320., 240.), 1., 0.05)?;
    assert_eq!(a.ui.signal("count", 0u32).get(), 1);
    assert_eq!(b.ui.signal("count", 0u32).get(), 0);
    assert_eq!(bw.load(Ordering::Relaxed), 0);
    aw.store(0, Ordering::Relaxed);
    std::thread::spawn(move || title.set("Changed".into()))
        .join()
        .unwrap();
    assert!(aw.load(Ordering::Relaxed) > 0 && bw.load(Ordering::Relaxed) > 0);
    assert_eq!(idle_wakes.load(Ordering::Relaxed), 0);
    assert!(a.needs_frame(0.2) && b.needs_frame(0.2));
    for rt in [&mut a, &mut b] {
        rt.frame(vec2(320., 240.), 1., 0.2)?;
        assert_eq!(
            &*rt.element("shared").unwrap().text.as_ref().unwrap().value,
            "Changed"
        );
    }
    Ok(())
}

#[test]
fn window_shortcuts_work_while_editing_and_ignore_key_repeat() -> scraps_ui::Result<()> {
    let value = Signal::new(String::new());
    let draft = value.clone();
    let mut rt = Runtime::new(Theme::default(), move |_| {
        col![input(draft.clone(), "Draft").key("draft")]
    });
    rt.shortcut_once(|key, mods, editing, requests| {
        if matches!(key, Key::Char(s) if s == "n") && mods.command() {
            assert!(editing);
            requests.push(Request::Custom("new".into()));
            return true;
        }
        false
    });
    rt.shortcut(|key, _, editing, requests| {
        if matches!(key, Key::F(3)) && editing {
            requests.push(Request::Custom("find next".into()));
            return true;
        }
        false
    });
    rt.frame(vec2(350., 160.), 1., 0.)?;
    assert!(rt.focus("draft") && rt.editing());
    rt.handle(Input::Text("Keep this text".into()));
    for meta in [false, true] {
        for repeat in [false, true, true] {
            rt.handle(Input::Key {
                key: Key::Char("n".into()),
                down: true,
                repeat,
                modifiers: Modifiers {
                    ctrl: !meta,
                    meta,
                    ..Default::default()
                },
            });
            rt.handle(Input::Key {
                key: Key::F(3),
                down: true,
                repeat,
                modifiers: Modifiers::default(),
            });
        }
    }
    let commands: Vec<_> = rt
        .requests()
        .into_iter()
        .filter_map(|r| {
            if let Request::Custom(s) = r {
                Some(s)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        commands,
        [
            "new",
            "find next",
            "find next",
            "find next",
            "new",
            "find next",
            "find next",
            "find next"
        ]
    );
    assert_eq!(value.get(), "Keep this text");
    Ok(())
}
