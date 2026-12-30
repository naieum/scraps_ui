use crate::prelude::*;
use anyhow::Result;
pub fn base(t: Theme) -> Element {
    col()
        .size_full()
        .bg(t.bg)
        .p(32.)
        .gap(12.)
        .scroll_y()
        .tag("base")
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(super::shared::frame(p, ui.theme)
        .size_full()
        .bg(ui.theme.bg))
}
