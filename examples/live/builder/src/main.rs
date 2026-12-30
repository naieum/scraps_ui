//! Run `scraps_ui dev examples/live/builder/Cargo.toml` from the main workspace.
//! Edit this file while the preview is open. The count belongs to the host.
use scraps_ui::{Document, Result, ViewNode, document::Action, serde_json::json};

fn document() -> Document {
    let button = |name: &str, delta: f64| {
        ViewNode::new("button")
            .prop("value", name)
            .click(Action::Increment {
                key: "count".to_owned(),
                by: delta,
            })
    };
    Document {
        title: "Rust live view".into(),
        state: [("count".into(), json!(0))].into(),
        root: ViewNode::new("col")
            .style("background", "bg")
            .style("align-items", "center")
            .style("justify-content", "center")
            .style("gap", "20px")
            .child(
                ViewNode::new("text")
                    .prop("value", "Live counter")
                    .prop("size", 20),
            )
            .child(
                ViewNode::new("text")
                    .key("value")
                    .prop("value", json!({"bind":"count", "format":"{}"}))
                    .prop("weight", "bold")
                    .prop("size", 50),
            )
            .child(
                ViewNode::new("row")
                    .style("gap", "10px")
                    .child(button("Subtract", -1.).key("minus"))
                    .child(button("Add one", 1.).key("plus")),
            ),
        ..Document::default()
    }
}

fn main() -> Result<()> {
    let view = document();
    view.validate()?;
    println!("{}", view.to_json()?);
    Ok(())
}
