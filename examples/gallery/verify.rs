//! Native regression for the interactive gallery. Each step runs after a
//! real presentation, without timing the test against the OS event queue.
use super::*;
use anyhow::ensure;
use scraps_ui::WindowRenderer;
use std::cell::RefCell;

struct Flow {
    workspace: WindowHandle,
    app: WindowManager,
    path: PathBuf,
    outcome: Rc<RefCell<Option<Result<()>>>>,
}

fn shortcut(rt: &mut Runtime, key: &str) {
    rt.handle(Input::shortcut(
        Key::Char(key.to_owned()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
}

fn detach(rt: &mut Runtime) {
    rt.handle(Input::shortcut(
        Key::Char("d".into()),
        Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        },
    ));
}

impl Flow {
    fn step(
        self: &Rc<Self>,
        target: &WindowHandle,
        run: fn(&Rc<Self>, &WindowRenderer, &mut Runtime) -> Result<()>,
    ) {
        let test = self.clone();
        target.after_frame(move |renderer, rt| {
            if let Err(e) = run(&test, renderer, rt) {
                *test.outcome.borrow_mut() = Some(Err(e));
                test.app.close_all();
            }
        });
    }

    fn other(&self) -> Result<WindowHandle> {
        let windows = self.app.windows();
        ensure!(
            windows.len() == 2,
            "expected two windows, found {windows:?}"
        );
        windows
            .into_iter()
            .find(|h| h != &self.workspace)
            .context("sibling window")
    }

    fn drag(self: &Rc<Self>, view: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        view.capture(self.path.join("editor.png"))?;
        let r = rt
            .bounds("file/0")
            .context("dragging tabs requires a window at least 320 units wide")?;
        rt.handle(Input::Pointer(r.center()));
        rt.handle(Input::Mouse(Button::Primary, true));
        rt.handle(Input::Pointer(r.center() + vec2(20., 74.)));
        rt.handle(Input::Mouse(Button::Primary, false));
        self.step(&self.workspace, Self::split);
        Ok(())
    }
    fn split(self: &Rc<Self>, view: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        let panel = self.other()?;
        ensure!(
            rt.bounds("file/0").is_none() && rt.bounds("source/0").is_none(),
            "detached guide still present in parent"
        );
        ensure!(
            rt.bounds("source/1").is_some(),
            "another document should remain"
        );
        view.capture(self.path.join("remaining.png"))?;
        self.step(&panel, Self::edit);
        Ok(())
    }
    fn edit(self: &Rc<Self>, _: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(rt.click_key("source/0"));
        shortcut(rt, "a");
        rt.handle(Input::Text("# Detached editing\n\nThe same buffer.".into()));
        self.step(&self.other()?, Self::dock);
        Ok(())
    }
    fn dock(self: &Rc<Self>, view: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        view.capture(self.path.join("detached.png"))?;
        ensure!(rt.click_key("dock"), "missing Dock button");
        self.step(&self.workspace, Self::returned);
        Ok(())
    }
    fn returned(self: &Rc<Self>, view: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(self.app.windows().len() == 1 && rt.bounds("source/0").is_some());
        let source = rt.ui.signal("buffer/0", String::new()).peek();
        ensure!(
            source == "# Detached editing\n\nThe same buffer.",
            "detached edit was not retained"
        );
        view.capture(self.path.join("docked.png"))?;
        let cursor = rt.ui.signal("cursor/0", CursorPosition::default()).peek();
        ensure!(
            cursor.offset == source.len(),
            "caret was lost during docking"
        );
        ensure!(rt.focus("source/0") && rt.editing());
        shortcut(rt, "z");
        ensure!(
            rt.ui.signal("buffer/0", String::new()).peek() == pages::files::GUIDE,
            "detached edit could not be undone"
        );
        shortcut(rt, "y");
        ensure!(
            rt.ui.signal("buffer/0", String::new()).peek() == source,
            "detached edit could not be redone"
        );
        shortcut(rt, "n");
        rt.handle(Input::Key {
            key: Key::Char("n".into()),
            modifiers: Modifiers {
                ctrl: true,
                ..Default::default()
            },
            down: true,
            repeat: true,
        });
        self.step(&self.workspace, Self::new_project);
        Ok(())
    }
    fn new_project(self: &Rc<Self>, _: &WindowRenderer, _: &mut Runtime) -> Result<()> {
        self.step(&self.other()?, Self::independent);
        Ok(())
    }
    fn independent(self: &Rc<Self>, _: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        let original = rt.ui.signal("buffer/0", String::new()).get();
        ensure!(
            original == pages::files::GUIDE,
            "separate galleries shared a document"
        );
        ensure!(rt.click_key("source/0") && rt.editing());
        shortcut(rt, "w");
        self.step(&self.workspace, Self::detach_again);
        Ok(())
    }
    fn detach_again(self: &Rc<Self>, _: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(
            self.app.windows().len() == 1,
            "Ctrl+W did not close the sibling"
        );
        // Multiple requests in one turn must take pending windows into
        // account, including when there is no document left to detach.
        for _ in 0..4 {
            detach(rt);
        }
        self.step(&self.workspace, Self::all_detached);
        Ok(())
    }
    fn all_detached(self: &Rc<Self>, view: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(self.app.windows().len() == 4, "expected 3 detached tabs");
        for i in 0..3 {
            ensure!(
                self.app
                    .get(&pages::files::panel_key(&self.workspace, i))
                    .is_some()
            );
        }
        view.capture(self.path.join("all-detached.png"))?;
        ensure!(rt.click_key("dock-all"), "all tabs should be recoverable");
        self.step(&self.workspace, Self::all_returned);
        Ok(())
    }
    fn all_returned(self: &Rc<Self>, _: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(self.app.windows().as_slice() == std::slice::from_ref(&self.workspace));
        ensure!(rt.bounds("dock-all").is_none());
        ensure!(
            rt.ui.signal("buffer/0", String::new()).peek()
                == "# Detached editing\n\nThe same buffer."
        );
        rt.ui.signal("file", 0usize).set(0);
        detach(rt);
        self.step(&self.workspace, Self::close_original);
        Ok(())
    }
    fn close_original(self: &Rc<Self>, _: &WindowRenderer, _: &mut Runtime) -> Result<()> {
        let panel = self.other()?;
        self.workspace.close();
        self.step(&panel, Self::orphan);
        Ok(())
    }
    fn orphan(self: &Rc<Self>, view: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(self.app.windows().len() == 1 && !self.workspace.is_open());
        ensure!(rt.bounds("dock").is_none() && rt.bounds("source/0").is_some());
        view.capture(self.path.join("independent.png"))?;
        ensure!(rt.click_key("source/0") && rt.editing());
        let outcome = self.outcome.clone();
        let app = self.app.clone();
        let last = rt.ui.window_handle().context("missing panel")?;
        last.on_closed(move |_| {
            if app.windows().is_empty() {
                *outcome.borrow_mut() = Some(Ok(()));
            }
        });
        shortcut(rt, "w");
        Ok(())
    }
}

pub fn run(path: PathBuf, options: WindowOptions) -> Result<()> {
    std::fs::create_dir_all(&path)?;
    let outcome = Rc::new(RefCell::new(None));
    let result = outcome.clone();
    App::run_windows(move |app| {
        let workspace = app.open_runtime(options, runtime(4, true))?;
        let test = Rc::new(Flow {
            workspace,
            app,
            path,
            outcome,
        });
        test.step(&test.workspace, Flow::drag);
        Ok(())
    })?;
    result
        .borrow_mut()
        .take()
        .context("window sequence did not finish")??;
    println!(
        "Native tab drag, edit, dock, undo/redo, new project, all three tabs detached, Dock all and independent document passed."
    );
    Ok(())
}
