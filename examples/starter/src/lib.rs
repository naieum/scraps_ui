use scraps_ui::prelude::*;

#[derive(Clone, Default)]
pub struct Counter {
    pub value: Signal<i32>,
}

impl Component for Counter {
    fn render(self, ui: &Ui) -> Element {
        let t = ui.theme();
        let add = self.value.clone();
        let reset = self.value.clone();
        col![
            text("Counter").text_color(t.fg_muted),
            text("")
                .key("count")
                .bind_text(self.value)
                .text_size(44.)
                .bold(),
            row![
                primary("Add one", t)
                    .key("add")
                    .on_click(move |_| add.update(|n| *n += 1)),
                primary("Reset", t)
                    .key("reset")
                    .on_click(move |_| reset.set(0)),
            ]
            .gap(10.),
        ]
        .gap(12.)
        .items_center()
        .p(28.)
        .bg(t.surface)
        .rounded(18.)
        .border(1., t.border)
    }
}

pub fn view(ui: &mut Ui) -> Element {
    let counter = Counter {
        value: ui.signal("clicks", 0),
    };
    div().center().child(ui.render(counter))
}

#[test]
fn clicks_are_visible_to_the_app() -> scraps_ui::Result<()> {
    let mut app = Runtime::new(Theme::dark(), view);
    app.frame(vec2(480., 320.), 1., 0.)?;
    let clicks = app.ui.signal("clicks", 0);
    for (button, expected) in [("add", 1), ("add", 2), ("reset", 0)] {
        assert!(app.click_key(button));
        app.frame(vec2(480., 320.), 1., 0.1)?;
        assert_eq!(clicks.get(), expected);
        assert!(!app.stats.built);
    }
    Ok(())
}
