//! Compose reusable Rust components from typed data. No manifest is needed.
use crate::prelude::*;
use std::rc::Rc;

/// An owned, reusable view description. Implement this on your own types,
/// then pass each value to [Ui::render] in the parent view.
///
/// A component can move its data into event and paint callbacks. To keep
/// values across rebuilds, pass in a [Signal] or obtain one from [Ui::signal].
///
///     use scraps_ui::prelude::*;
///
///     struct Counter(Signal<i32>);
///
///     impl Component for Counter {
///         fn render(self, ui: &Ui) -> Element {
///             let count = self.0;
///             row![
///                 text("").bind_text(count.clone()),
///                 primary("Add", ui.theme()).on_click(move |_| count.update(|n| *n += 1)),
///             ].gap(8.).items_center()
///         }
///     }
///
///     let ui = Ui::default();
///     let counter = ui.render(Counter(ui.signal("clicks", 0)));
pub trait Component {
    fn render(self, ui: &Ui) -> Element;
}

impl Ui {
    /// Build a typed component in this view's theme and state context.
    pub fn render(&self, component: impl Component) -> Element {
        component.render(self)
    }
}

impl<F: FnOnce(&Ui) -> Element> Component for F {
    fn render(self, ui: &Ui) -> Element {
        self(ui)
    }
}
impl Component for Slider {
    fn render(self, ui: &Ui) -> Element {
        self.themed(ui.theme())
    }
}
impl Component for ColorPicker {
    fn render(self, ui: &Ui) -> Element {
        self.element(ui.theme())
    }
}
impl Component for Markdown {
    fn render(self, ui: &Ui) -> Element {
        self.element(ui)
    }
}
impl Component for &Markdown {
    fn render(self, ui: &Ui) -> Element {
        self.element(ui)
    }
}
impl Component for Editor {
    fn render(self, _: &Ui) -> Element {
        self.element()
    }
}
impl Component for CountUp {
    fn render(self, _: &Ui) -> Element {
        self.element()
    }
}
impl Component for CanvasPreset {
    fn render(self, _: &Ui) -> Element {
        self.element()
    }
}
impl Component for Scene3D {
    fn render(self, _: &Ui) -> Element {
        scene3d(self)
    }
}
impl Component for Rc<ShaderSurface> {
    fn render(self, _: &Ui) -> Element {
        shader_surface(self)
    }
}
impl Component for &Terminal {
    fn render(self, _: &Ui) -> Element {
        self.element()
    }
}
impl Component for &NativeSurface {
    fn render(self, _: &Ui) -> Element {
        self.element()
    }
}
impl Component for Element {
    fn render(self, _: &Ui) -> Element {
        self
    }
}

/// A flex row that accepts any mixture of elements and text.
///
///     use scraps_ui::prelude::*;
///     let header = row!["Library", spacer(), button("Add")].items_center();
#[macro_export]
macro_rules! row {
    ($($child:expr),* $(,)?) => { $crate::row()$(.child($child))* };
}

/// A flex column. All [Element] builders can be chained on the result.
///
///     use scraps_ui::prelude::*;
///     let panel = col![text("Title").bold(), "Body"].gap(12.).p(20.);
#[macro_export]
macro_rules! col {
    ($($child:expr),* $(,)?) => { $crate::col()$(.child($child))* };
}

/// Launch a desktop application with a default window and theme. For a
/// customized native window, use [App::run] with [WindowOptions].
#[cfg(feature = "desktop")]
pub fn run(
    title: impl Into<String>,
    view: impl FnMut(&mut Ui) -> Element + 'static,
) -> crate::Result<()> {
    App::run(
        WindowOptions {
            title: title.into(),
            ..Default::default()
        },
        Theme::default(),
        view,
    )
}
