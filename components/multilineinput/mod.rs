use crate::editor::{Editor, Mode};
use crate::prelude::*;
use anyhow::Result;
pub fn multiline_input(value: Signal<String>, placeholder: impl Into<String>) -> Element {
    Editor::new(value, Mode::Multiline)
        .placeholder(placeholder)
        .element()
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(Editor::from_props(ui, p, Mode::Multiline).element())
}
