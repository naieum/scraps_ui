use scraps_ui::{Result, TextSystem, prelude::*};

#[test]
fn fallback_plural_attributes_and_invalid_catalogs() -> Result<()> {
    let locale = Locale::new(
        "en-US",
        r#"save = Save
    .title = Save this document
files = { $count ->
    [one] One file
   *[other] { $count } files
    }"#,
    )?;
    locale.add("fr", "save = Enregistrer")?;
    locale.set_language("fr-CA")?;
    assert_eq!(locale.tr("save"), "Enregistrer");
    assert_eq!(locale.tr("save.title"), "Save this document");
    assert_eq!(locale.tr("unknown"), "unknown");
    assert!(locale.format("files", &FluentArgs::new()).is_err());
    let mut args = FluentArgs::new();
    args.set("count", 1);
    assert_eq!(locale.format("files", &args)?, "One file");
    args.set("count", 17);
    let result = locale.format("files", &args)?;
    assert!(result.contains("17") && result.ends_with("files"));
    assert!(locale.add("fr", "save =").is_err());
    assert!(locale.add("fr", "save = a\nsave = b").is_err());
    assert_eq!(locale.tr("save"), "Enregistrer");
    assert!(locale.set_language("invalid!").is_err());
    assert_eq!(locale.language(), "fr-CA");
    Ok(())
}

#[test]
fn reactive_language_updates_and_nested_layout_overrides() -> Result<()> {
    let locale = Locale::new("en", "save = Save")?;
    locale.add("ar", "save = حفظ")?;
    let doc = Document {
        root: ViewNode::new("text")
            .key("translation")
            .prop("value", scraps_ui::serde_json::json!({"tr":"save"})),
        ..Default::default()
    };
    let mut rt = Runtime::with_text(
        Theme::light(),
        move |ui| {
            col![
                row![div().key("a").size(40., 30.), div().key("b").size(40., 30.)].full_width(),
                row![
                    div().key("left").size(40., 30.),
                    div().key("right").size(40., 30.)
                ]
                .full_width()
                .direction(Direction::Ltr),
                doc.view(ui),
                button(ui.tr("save")).key("save")
            ]
        },
        TextSystem::new(false),
    );
    rt.set_locale(locale.clone());
    rt.frame(vec2(400., 360.), 1., 0.)?;
    assert!(rt.bounds("a").unwrap().x < rt.bounds("b").unwrap().x);
    locale.set_language("ar-EG")?;
    assert!(rt.needs_frame(0.1));
    rt.frame(vec2(400., 360.), 1., 0.1)?;
    assert!(rt.bounds("a").unwrap().x > rt.bounds("b").unwrap().x);
    assert!(rt.bounds("left").unwrap().x < rt.bounds("right").unwrap().x);
    assert_eq!(rt.element("save").unwrap().label.as_deref(), Some("حفظ"));
    assert_eq!(
        rt.element("translation")
            .unwrap()
            .text
            .as_ref()
            .unwrap()
            .value
            .as_ref(),
        "حفظ"
    );
    let tree = rt.accessibility_tree("Window");
    assert_eq!(tree.nodes[0].1.language(), Some("ar-EG"));
    locale.add("ar", "save = جديد")?;
    rt.frame(vec2(400., 360.), 1., 0.2)?;
    assert_eq!(rt.element("save").unwrap().label.as_deref(), Some("جديد"));
    Ok(())
}

#[test]
fn rtl_splitter_and_slider_match_their_visual_direction() -> Result<()> {
    let value = Signal::new(40.);
    let ratio = Signal::new(0.5);
    let read = value.clone();
    let split_ratio = ratio.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| {
            col![
                slider(read.clone(), 0., 100., 5.).key("level"),
                row![
                    div().key("first"),
                    splitter(Axis::Horizontal, split_ratio.clone()).key("divider"),
                    div().key("second")
                ]
                .full_width()
                .h(100.)
            ]
            .direction(Direction::Rtl)
        },
        TextSystem::new(false),
    );
    rt.frame(vec2(640., 360.), 1., 0.)?;
    let r = rt.bounds("level").unwrap();
    rt.click(vec2(r.x + 3., r.center().y));
    assert_eq!(value.get(), 100.);
    rt.handle(Input::key(Key::Right));
    assert_eq!(value.get(), 95.);
    let a = rt.bounds("first").unwrap();
    assert!(a.x > rt.bounds("second").unwrap().x);
    assert!(rt.focus("divider"));
    rt.handle(Input::key(Key::Right));
    rt.frame(vec2(640., 360.), 1., 0.1)?;
    assert!(ratio.get() < 0.5 && rt.bounds("first").unwrap().w < a.w);
    Ok(())
}
