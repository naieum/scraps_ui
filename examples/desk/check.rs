//! Two independent processes exercise save-on-close and launch-time restoration.
use super::*;
use scraps_ui::WindowRenderer;
use std::cell::RefCell;

struct Check {
    desk: Rc<Desk>,
    main: WindowHandle,
    dir: PathBuf,
    restore: bool,
    gpu: RefCell<Option<scraps_ui::wgpu::Device>>,
    result: Rc<RefCell<Option<Result<()>>>>,
}
impl Check {
    fn step(
        self: &Rc<Self>,
        window: &WindowHandle,
        f: fn(&Rc<Self>, &WindowRenderer, &mut Runtime) -> Result<()>,
    ) {
        let this = self.clone();
        window.after_frame(move |renderer, rt| {
            if let Err(err) = f(&this, renderer, rt) {
                *this.result.borrow_mut() = Some(Err(err));
                this.desk.layout_file.set(None);
                this.main.manager().close_all();
            }
        })
    }
    fn start(self: &Rc<Self>, r: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        self.gpu.replace(Some(r.renderer.gpu.device.clone()));
        if self.restore {
            ensure!(
                self.desk.dock.layout().is_floating("grid"),
                "missing saved panel"
            );
            self.hosted(r, rt)
        } else {
            r.capture(self.dir.join("desk.png"))?;
            let key = self.desk.dock.tab_key("grid");
            let origin = rt.bounds(&key).context("missing grid tab")?.center();
            rt.handle(Input::Pointer(origin));
            rt.handle(Input::Mouse(Button::Primary, true));
            rt.handle(Input::Pointer(vec2(-64., origin.y)));
            rt.handle(Input::Mouse(Button::Primary, false));
            ensure!(
                self.desk.dock.layout().is_floating("grid"),
                "drag did not detach grid at {origin:?}"
            );
            self.step(&self.main, Self::hosted);
            Ok(())
        }
    }
    fn hosted(self: &Rc<Self>, r: &WindowRenderer, _: &mut Runtime) -> Result<()> {
        let grid = self.desk.dock.window("grid").context("no floating host")?;
        ensure!(self.main.manager().windows().len() == 2);
        if self.restore {
            r.capture(self.dir.join("restored.png"))?;
        }
        self.step(&grid, Self::edit);
        Ok(())
    }
    fn edit(self: &Rc<Self>, r: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(
            self.gpu.borrow().as_ref() == Some(&r.renderer.gpu.device),
            "host does not share GPU"
        );
        let window = rt.ui.window_handle().context("missing native window")?;
        if self.restore {
            r.capture(self.dir.join("restored-grid.png"))?;
            ensure!(rt.click_key("dock/field/return/grid"));
            ensure!(
                !self.desk.dock.layout().is_floating("grid"),
                "panel did not redock"
            );
            let this = self.clone();
            window.on_closed(move |_| this.step(&this.main, Self::finish));
        } else {
            window.set_size(712, 495)?;
            self.desk.grid.select("m0", 1)?;
            ensure!(rt.focus(&self.desk.grid.body_key()));
            rt.handle(Input::key(Key::F(2)));
            ensure!(
                self.desk.grid.editing().is_some(),
                "F2 did not enter edit mode"
            );
            self.step(&window, Self::input);
        }
        Ok(())
    }
    fn input(self: &Rc<Self>, _: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        ensure!(
            rt.editing(),
            "editor is not focused, current focus {:?}",
            rt.focused()
        );
        rt.handle(Input::shortcut(
            Key::Char("a".into()),
            Modifiers {
                ctrl: true,
                ..Default::default()
            },
        ));
        rt.handle(Input::Text("81".into()));
        rt.handle(Input::key(Key::Enter));
        ensure!(self.desk.grid.cell("m0", 1).as_deref() == Some("81"));
        self.step(&rt.ui.window_handle().unwrap(), Self::updated);
        Ok(())
    }
    fn updated(self: &Rc<Self>, r: &WindowRenderer, _: &mut Runtime) -> Result<()> {
        r.capture(self.dir.join("edited-grid.png"))?;
        self.step(&self.main, Self::finish);
        Ok(())
    }
    fn finish(self: &Rc<Self>, r: &WindowRenderer, rt: &mut Runtime) -> Result<()> {
        if self.restore {
            ensure!(self.main.manager().windows().len() == 1);
            ensure!(rt.bounds(&self.desk.dock.tab_key("grid")).is_some());
            r.capture(self.dir.join("docked.png"))?;
        } else {
            ensure!(self.desk.chart.selected() == Some(0));
            ensure!(self.desk.chart.describe(0).unwrap().contains("2026 81"));
            r.capture(self.dir.join("updated-chart.png"))?;
        }
        *self.result.borrow_mut() = Some(Ok(()));
        self.main.close();
        Ok(())
    }
}
pub(super) fn run(stage: &str, dir: PathBuf, opts: WindowOptions, t: Theme) -> Result<()> {
    let restore = stage == "restore";
    ensure!(restore || stage == "save", "expected save or restore");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("layout.json");
    let outcome = Rc::new(RefCell::new(None));
    let saved = outcome.clone();
    let path = file.clone();
    App::run_windows(move |app| {
        let desk = Desk::new(t, restore.then_some(path.clone()))?;
        if !restore {
            desk.initial.set(false);
            desk.dock.apply(data::layout(false)?)?;
            desk.layout_file.set(Some(path));
        }
        let main = mount(app, opts, t, desk.clone())?;
        let check = Rc::new(Check {
            desk,
            main,
            dir,
            restore,
            gpu: RefCell::new(None),
            result: saved,
        });
        check.step(&check.main, Check::start);
        Ok(())
    })?;
    outcome
        .borrow_mut()
        .take()
        .context("native check ended early")??;
    let saved = DockLayout::load(file)?;
    ensure!(saved.placement.is_some());
    ensure!(saved.is_floating("grid") != restore);
    if !restore {
        ensure!(saved.floating[0].placement.is_some());
    }
    println!("Workbench {stage} passed with two native windows.");
    Ok(())
}
