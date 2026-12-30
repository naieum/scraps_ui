use crate::prelude::*;
use anyhow::Result;
pub fn container() -> Element {
    col().tag("containers")
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(super::shared::frame(p, ui.theme))
}
