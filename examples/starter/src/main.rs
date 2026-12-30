use scraps_ui::{App, Result, Theme, WindowOptions};

fn main() -> Result<()> {
    let mut window =
        WindowOptions::new("Counter", 480, 320).app_id("io.github.naieum.scrapsUI.Counter");
    // An optional filename captures a real native window and exits.
    if let Some(path) = std::env::args_os().nth(1) {
        window.exit_after_frames = Some(3);
        window.screenshot = Some(path.into());
    }
    App::run(window, Theme::dark(), scraps_ui_starter::view)
}
