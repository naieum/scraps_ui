use crate::editor::{Editor, Mode};
use crate::prelude::*;
use anyhow::Result;
pub fn code_editor(value: Signal<String>, language: impl Into<String>) -> Element {
    Editor::code(value, language).element()
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(Editor::from_props(ui, p, Mode::Code).element())
}
