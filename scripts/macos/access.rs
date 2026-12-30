//! AppKit accessibility integration fixture. Run via scripts/test-macos-access.sh.
use scraps_ui::{
    Result,
    app::WindowRenderer,
    prelude::*,
    winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
};
use std::{
    cell::Cell,
    ffi::{CStr, c_char, c_void},
    rc::Rc,
};

unsafe extern "C" {
    fn scraps_ui_test_button(view: *mut c_void, title: *const c_char, press: i32) -> i32;
}

fn check(renderer: &WindowRenderer, title: &CStr, press: bool) -> Result<bool> {
    let RawWindowHandle::AppKit(handle) = renderer.window.window_handle()?.as_raw() else {
        scraps_ui::anyhow::bail!("expected an AppKit view")
    };
    // SAFETY: after_frame runs on the UI thread. The renderer keeps this view
    // alive and the C helper only borrows it and the terminated string.
    let result =
        unsafe { scraps_ui_test_button(handle.ns_view.as_ptr(), title.as_ptr(), press.into()) };
    scraps_ui::anyhow::ensure!(result >= 0, "AppKit refused to press {title:?}");
    Ok(result != 0)
}

struct Test {
    main: WindowHandle,
    dock: DockArea,
    passed: Rc<Cell<bool>>,
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Detach,
    Dock,
    ReadBack,
}

impl Test {
    // AppKit may initially return a placeholder while AccessKit activates.
    // Wait for an actual frame between queries so actions reach the event loop.
    fn poll(self, step: Step, remaining: usize) {
        if remaining == 0 {
            eprintln!("No accessible control at step {step:?}");
            self.main.manager().close_all();
            return;
        }
        let child = self.dock.window("records");
        let ready = match step {
            Step::Detach => true,
            Step::Dock => child.is_some(),
            Step::ReadBack => child.is_none() && self.main.manager().windows().len() == 1,
        };
        let target = match step {
            Step::Dock => child.unwrap_or_else(|| self.main.clone()),
            _ => self.main.clone(),
        };
        target.after_frame(move |r, _| {
            let (label, next) = match step {
                Step::Detach => (c"Detach Records", Some(Step::Dock)),
                Step::Dock => (c"Dock", Some(Step::ReadBack)),
                Step::ReadBack => (c"Readings", None),
            };
            if !ready {
                self.poll(step, remaining - 1);
                return;
            }
            match check(r, label, next.is_some()) {
                Ok(false) => self.poll(step, remaining - 1),
                Ok(true) => {
                    println!("AppKit verified {label:?}");
                    if let Some(next) = next {
                        self.poll(next, 180);
                    } else {
                        self.passed.set(true);
                        self.main.manager().close_all();
                    }
                }
                Err(error) => {
                    eprintln!("{error}");
                    self.main.manager().close_all();
                }
            }
        });
    }
}

fn main() -> Result<()> {
    let success = Rc::new(Cell::new(false));
    let passed = success.clone();
    App::run_windows(move |app| {
        let dock = DockArea::new("test", [("tools", "Tools"), ("records", "Records")])?;
        let view = dock.clone();
        let main = app.open_window(WindowOptions::new("AppKit test", 490, 310), move |ui| {
            let panel = view.clone();
            view.element(ui, move |ui, id| {
                if id == "tools" {
                    let panel = panel.clone();
                    primary("Detach Records", ui.theme()).on_click(move |_| {
                        panel.detach("records").expect("available docked panel");
                    })
                } else {
                    primary("Readings", ui.theme()).on_click(|_| ())
                }
            })
        })?;
        Test { main, dock, passed }.poll(Step::Detach, 180);
        Ok(())
    })?;
    scraps_ui::anyhow::ensure!(success.get(), "AppKit multi-window check failed");
    Ok(())
}
