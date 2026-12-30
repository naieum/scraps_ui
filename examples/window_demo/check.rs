//! Runs on the native main thread for platforms such as macOS. Exercises real
//! windows, the component input path, presentation and device readback.
use super::{
    demo::{Panel, Poster},
    *,
};
use scraps_ui::{
    Result, WindowRenderer,
    anyhow::{Context, ensure},
    wgpu,
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

struct Check {
    directory: PathBuf,
    app: WindowManager,
    model: Poster,
    first: WindowHandle,
    second: WindowHandle,
    device: RefCell<Option<wgpu::Device>>,
    outcome: Rc<RefCell<Option<Result<()>>>>,
}

impl Check {
    fn step(
        self: &Rc<Self>,
        window: &WindowHandle,
        f: fn(&Rc<Self>, &WindowRenderer, &mut Runtime) -> Result<()>,
    ) {
        let this = self.clone();
        window.after_frame(move |renderer, rt| {
            if let Err(e) = f(&this, renderer, rt) {
                *this.outcome.borrow_mut() = Some(Err(e));
                this.app.close_all();
            }
        });
    }

    fn settings(self: &Rc<Self>, renderer: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(self.app.windows().len() == 2);
        ensure!(rt.ui.window_handle().as_ref() == Some(&self.first));
        *self.device.borrow_mut() = Some(renderer.renderer.gpu.device.clone());
        renderer.capture(self.directory.join("settings.png"))?;
        rt.ui.signal("local", 0u32).set(27);
        let same = self
            .app
            .open_or_focus("preview", "Unexpected", |_| text("Duplicate"))?;
        ensure!(same == self.second && self.app.windows().len() == 2);
        self.step(&self.second, Self::day);
        Ok(())
    }
    fn day(self: &Rc<Self>, renderer: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(
            self.device.borrow().as_ref() == Some(&renderer.renderer.gpu.device),
            "GPU was not shared"
        );
        ensure!(
            rt.ui.signal("local", 0u32).get() == 0,
            "window-local state leaked"
        );
        ensure!(rt.ui.window_handle().as_ref() == Some(&self.second));
        renderer.capture(self.directory.join("day.png"))?;
        // Only the reactive rebuild may advance to typed(). Calling
        // after_frame on the preview from the input callback would mask a
        // missing cross-window wakeup by forcing a presentation.
        let model = self.model.clone();
        let mut armed = Some(self.clone());
        rt.set_view(move |ui| {
            let content = model.preview(ui);
            if model.title.peek() == "Cold Mountain"
                && let Some(test) = armed.take()
            {
                test.step(&test.second, Self::typed);
            }
            content
        });
        self.step(&self.second, Self::ready);
        Ok(())
    }
    fn ready(self: &Rc<Self>, _: &WindowRenderer, _: &mut Runtime) -> Result<()> {
        self.step(&self.first, Self::type_title);
        Ok(())
    }
    fn type_title(self: &Rc<Self>, _: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(
            rt.click_key("title") && rt.editing(),
            "title field did not gain focus"
        );
        rt.handle(Input::shortcut(
            Key::Char("a".into()),
            Modifiers {
                ctrl: true,
                ..Default::default()
            },
        ));
        rt.handle(Input::Text("Cold Mountain".into()));
        ensure!(
            self.model.title.peek() == "Cold Mountain",
            "typing did not update the shared model"
        );
        Ok(())
    }
    fn typed(self: &Rc<Self>, renderer: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(
            rt.element("caption")
                .and_then(|e| e.text.as_ref())
                .map(|t| t.value.as_ref())
                == Some("Cold Mountain")
        );
        renderer.capture(self.directory.join("typed.png"))?;
        self.step(&self.first, Self::change);
        Ok(())
    }
    fn change(self: &Rc<Self>, _: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(rt.ui.signal("local", 0u32).get() == 27);
        ensure!(
            rt.click_key("night") && self.model.night.get(),
            "night switch did not toggle"
        );
        let mut veto = true;
        rt.on_request(move |_, request| {
            matches!(request, Request::Close) && std::mem::take(&mut veto)
        });
        self.first.close();
        self.second.set_title("Night preview");
        self.step(&self.second, Self::night);
        Ok(())
    }
    fn night(self: &Rc<Self>, renderer: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(self.first.is_open(), "close veto was ignored");
        ensure!(self.second.info().title == "Night preview");
        ensure!(
            rt.element("caption")
                .and_then(|e| e.text.as_ref())
                .map(|s| s.value.as_ref())
                == Some(self.model.title.peek().as_str()),
            "the other window did not observe the new title"
        );
        renderer.capture(self.directory.join("night.png"))?;
        ensure!(
            std::fs::read(self.directory.join("day.png"))?
                != std::fs::read(self.directory.join("night.png"))?
        );
        self.first.close();
        self.step(&self.second, Self::reopen);
        Ok(())
    }
    fn reopen(self: &Rc<Self>, _: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(!self.first.is_open() && self.app.windows() == [self.second.clone()]);
        ensure!(rt.click_key("open-settings"));
        let replacement = self
            .app
            .get("settings")
            .context("button did not reopen settings")?;
        ensure!(replacement.id() != self.first.id());
        self.first.close(); // A stale handle must not close the replacement.
        self.second.close();
        self.step(&replacement, Self::finish);
        Ok(())
    }
    fn finish(self: &Rc<Self>, renderer: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(self.app.windows().len() == 1 && !self.second.is_open());
        ensure!(self.model.night.get() && self.model.title.get() == "Cold Mountain");
        ensure!(rt.ui.signal("local", 0u32).get() == 0);
        renderer.capture(self.directory.join("reopened.png"))?;
        let last = rt.ui.window_handle().context("missing desktop handle")?;
        let outcome = self.outcome.clone();
        let app = self.app.clone();
        last.on_closed(move |_| {
            if app.windows().is_empty() {
                *outcome.borrow_mut() = Some(Ok(()));
            }
        });
        last.close();
        Ok(())
    }
}

pub fn run(directory: PathBuf) -> Result<()> {
    std::fs::create_dir_all(&directory)?;
    let outcome = Rc::new(RefCell::new(None));
    let result = outcome.clone();
    App::run_windows(move |app| {
        let model = Poster::default();
        let first = model.show(&app, Panel::Settings)?;
        let second = model.show(&app, Panel::Preview)?;
        let check = Rc::new(Check {
            directory,
            app,
            model,
            first,
            second,
            device: RefCell::new(None),
            outcome,
        });
        check.step(&check.first, Check::settings);
        Ok(())
    })?;
    result
        .borrow_mut()
        .take()
        .context("window test ended too early")??;
    println!(
        "Two windows, shared GPU, live typing without a forced redraw, veto, reopen and final exit passed."
    );
    Ok(())
}
