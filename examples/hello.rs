use scraps_ui::prelude::*;
fn view(ui: &mut Ui) -> Element {
    let t = ui.theme();
    let count = ui.signal("presses", 0);
    col()
        .bg(t.bg)
        .center()
        .gap(18.)
        .child(text("Hello, scrapsUI").text_size(30.).bold())
        .child(
            row()
                .items_center()
                .gap(12.)
                .child(text("Clicks").text_color(t.fg_muted))
                .child(text("").key("count").bind_text(count.clone()).weight(650)),
        )
        .child(
            div()
                .bg(t.primary)
                .hover_bg(t.success)
                .rounded(10.)
                .px(24.)
                .py(12.)
                .child(text("Add one").weight(650).text_color(t.primary_fg))
                .key("add")
                .on_click(move |_| count.update(|n| *n += 1)),
        )
}
fn main() -> anyhow::Result<()> {
    let mut options =
        WindowOptions::new("scrapsUI • Rust", 540, 360).app_id("io.github.naieum.scrapsUI.Hello");
    if let Some(path) = std::env::args_os().nth(1) {
        options.exit_after_frames = Some(3);
        options.screenshot = Some(path.into());
    }
    App::run(options, Theme::dark(), view)
}
