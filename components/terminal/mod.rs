use crate::prelude::*;
use crate::terminal::Terminal;
use anyhow::Result;
pub fn terminal(term: &Terminal) -> Element {
    term.element()
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let key = ui.state_key("terminal", p);
    let terminal = ui
        .state
        .get_or_init(key, || {
            Terminal::new(
                p.positive("cols", 80.) as u16,
                p.positive("rows", 24.) as u16,
                p.number("scrollback") as usize,
            )
        })
        .peek();
    terminal.with_props(p.clone())
}
