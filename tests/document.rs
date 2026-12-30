use scraps_ui::{
    TextSystem,
    document::Action,
    prelude::*,
    serde_json::{Value, json},
};

fn mount(doc: &Document) -> scraps_ui::Result<Runtime> {
    doc.validate()?;
    let doc = doc.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| doc.view(ui),
        TextSystem::new(false),
    );
    rt.frame(vec2(500., 600.), 1., 0.)?;
    Ok(rt)
}

#[test]
fn form_edits_and_external_resets_share_the_same_value() -> scraps_ui::Result<()> {
    let doc = Document {
        state: [("name".to_owned(), json!("Ada"))].into(),
        root: ViewNode::new("col")
            .child(
                ViewNode::new("input")
                    .key("field")
                    .bind("value", "name")
                    .change("name"),
            )
            .child(ViewNode::new("text").key("label").bind("value", "name"))
            .child(
                ViewNode::new("button")
                    .key("clear")
                    .prop("value", "Clear")
                    .click(Action::Set {
                        key: "name".into(),
                        value: json!(""),
                    }),
            ),
        ..Document::default()
    };
    let mut rt = mount(&doc)?;
    let model = doc.signal(&rt.ui, "name");
    let field = rt.ui.state.get::<String>("input/field").unwrap();
    assert_eq!(field.peek(), "Ada");
    assert!(rt.click_key("clear"));
    rt.frame(vec2(500., 600.), 1., 0.1)?;
    assert_eq!(field.peek(), "");
    assert!(rt.focus("field"));
    rt.handle(Input::Text("Zoë".into()));
    rt.frame(vec2(500., 600.), 1., 0.2)?;
    assert_eq!(model.peek(), "Zoë");
    assert_eq!(
        rt.element("label")
            .unwrap()
            .text
            .as_ref()
            .unwrap()
            .value
            .as_ref(),
        "Zoë"
    );
    model.set(json!("新しい名前"));
    rt.frame(vec2(500., 600.), 1., 0.3)?;
    assert_eq!(field.peek(), "新しい名前");
    Ok(())
}

#[test]
fn bound_controls_follow_the_model_and_unbound_controls_keep_local_edits() -> scraps_ui::Result<()>
{
    let doc = Document {
        state: [
            ("flag".into(), json!(true)),
            ("ends".into(), json!([15, 70])),
        ]
        .into(),
        root: ViewNode::new("col")
            .child(
                ViewNode::new("checkbox")
                    .key("a")
                    .bind("checked", "flag")
                    .change("flag"),
            )
            .child(
                ViewNode::new("switch")
                    .key("b")
                    .bind("checked", "flag")
                    .change("flag"),
            )
            .child(
                ViewNode::new("checkbox")
                    .key("local")
                    .prop("checked", false),
            )
            .child(
                ViewNode::new("slider")
                    .key("pair")
                    .prop("range", true)
                    .prop("value", json!({"bind":"ends","index":0}))
                    .prop("upper_value", json!({"bind":"ends","index":1}))
                    .change("ends"),
            ),
        ..Document::default()
    };
    let mut rt = mount(&doc)?;
    let a = rt.ui.state.get::<bool>("checkbox/a").unwrap();
    let b = rt.ui.state.get::<bool>("switch/b").unwrap();
    let local = rt.ui.state.get::<bool>("checkbox/local").unwrap();
    assert!(a.peek() && b.peek() && !local.peek());
    assert!(rt.click_key("local"));
    assert!(rt.click_key("a"));
    rt.frame(vec2(500., 600.), 1., 0.1)?;
    assert_eq!(doc.signal(&rt.ui, "flag").peek(), Value::Bool(false));
    assert!(!a.peek() && !b.peek() && local.peek());
    doc.signal(&rt.ui, "ends").set(json!([32, 95]));
    rt.frame(vec2(500., 600.), 1., 0.2)?;
    assert_eq!(rt.ui.state.get::<f32>("slider/pair").unwrap().peek(), 32.);
    assert_eq!(
        rt.ui.state.get::<f32>("slider/pair/upper").unwrap().peek(),
        95.
    );
    Ok(())
}
