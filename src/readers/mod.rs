//! Selectable rich text, line differences and optional PDF pages.
mod rich;
pub use rich::RichText;
pub(crate) use rich::viewer;
mod diff;
pub use diff::{DiffKind, DiffLine, DiffMode, DiffView};
#[cfg(feature = "pdf")]
mod pdf;
#[cfg(feature = "pdf")]
pub use pdf::{PdfDocument, PdfViewer};

fn control(title: &str, theme: crate::Theme) -> crate::Element {
    use crate::prelude::*;
    row![
        text(title.to_owned())
            .text_size(12.5)
            .weight(600)
            .text_color(theme.fg)
            .ellipsis()
    ]
    .tag("button")
    .label(title)
    .fit_width()
    .h(28.)
    .px(8.)
    .min_w(26.)
    .shrink(0.)
    .rounded(6.)
    .center()
    .bg(theme.surface_alt)
    .hover_bg(theme.border)
}
