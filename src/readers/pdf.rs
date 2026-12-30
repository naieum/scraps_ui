//! Native PDF page rendering. Enable with the `pdf` Cargo feature.
use crate::{Result, prelude::*};
use anyhow::{Context, ensure};
use hayro::{
    PixmapSettings, RenderCache, hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE,
};
use std::{
    io::Read,
    path::Path,
    rc::Rc,
    sync::{Arc, Mutex},
};

const MAX_FILE: usize = 128 * 1024 * 1024;
const MAX_SIDE: f32 = 4096.;
const MAX_PIXELS: f32 = 8_000_000.;

/// A parsed PDF shared by page viewers and thumbnail renders. API page
/// indices are zero-based. Rendering does not launch an external application.
#[derive(Clone)]
pub struct PdfDocument(Arc<Pdf>);

impl PdfDocument {
    pub fn from_bytes(data: Vec<u8>) -> Result<Self> {
        ensure!(data.len() <= MAX_FILE, "PDF exceeds 128 MiB");
        let document = Pdf::new(data).context("opening PDF")?;
        ensure!(!document.pages().is_empty(), "PDF has no pages");
        let doc = Self(Arc::new(document));
        for i in 0..doc.page_count() {
            doc.page_size(i)?;
        }
        Ok(doc)
    }
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut bytes = vec![];
        std::fs::File::open(path)?
            .take(MAX_FILE as u64 + 1)
            .read_to_end(&mut bytes)?;
        Self::from_bytes(bytes)
    }
    pub fn page_count(&self) -> usize {
        self.0.pages().len()
    }
    pub fn page_size(&self, index: usize) -> Result<Vec2> {
        let page = self.0.pages().get(index).context("page out of range")?;
        let (w, h) = page.render_dimensions();
        let size = vec2(w, h);
        ensure!(
            size.is_finite()
                && size.min_element() > 0.
                && size.max_element() <= 1_000_000.
                && size.max_element() / size.min_element() < 1000.,
            "invalid PDF dimensions"
        );
        Ok(size)
    }
    /// Rasterize one page at a requested number of pixels per PDF point.
    /// The result is bounded to 8 megapixels and 4096 pixels per side.
    pub fn render(&self, index: usize, scale: f32) -> Result<Image> {
        let size = self.page_size(index)?;
        ensure!(scale.is_finite() && scale > 0., "invalid PDF scale");
        let scale = scale
            .max(1. / size.min_element())
            .min(MAX_SIDE / size.max_element())
            .min((MAX_PIXELS / (size.x * size.y)).sqrt());
        let page = &self.0.pages()[index];
        let pixmap = hayro::render(
            page,
            &RenderCache::new(),
            &Default::default(),
            &Default::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        Image::premultiplied(
            pixmap.width() as u32,
            pixmap.height() as u32,
            pixmap.data_as_u8_slice().to_vec(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    page: usize,
    width: u32,
}
#[derive(Default)]
struct Queue {
    requested: Option<Request>,
    running: bool,
}
type Rendered = Option<(Request, std::result::Result<Image, String>)>;
struct Viewer {
    key: String,
    document: PdfDocument,
    page: Signal<usize>,
    zoom: Signal<f32>,
    viewport: Signal<f32>,
    queue: Arc<Mutex<Queue>>,
    output: Signal<Rendered>,
}

/// A single-page reader with fit-to-width zoom and scrollbars. Clones
/// share navigation, the cached page and one coalescing raster worker.
#[derive(Clone)]
pub struct PdfViewer(Rc<Viewer>);
impl PdfViewer {
    pub fn new(key: impl Into<String>, document: PdfDocument) -> Self {
        Self(Rc::new(Viewer {
            key: key.into(),
            document,
            page: Signal::new(0),
            zoom: Signal::new(1.),
            viewport: Signal::new(0.),
            queue: Default::default(),
            output: Signal::default(),
        }))
    }
    pub fn document(&self) -> &PdfDocument {
        &self.0.document
    }
    pub fn page(&self) -> usize {
        self.0.page.get()
    }
    pub fn go_to(&self, index: usize) -> Result<()> {
        self.document().page_size(index)?;
        self.0.page.set(index);
        Ok(())
    }
    pub fn zoom(&self) -> f32 {
        self.0.zoom.get()
    }
    pub fn set_zoom(&self, scale: f32) {
        if scale.is_finite() {
            self.0.zoom.set(scale.clamp(0.25, 4.))
        }
    }
    fn step(&self, forward: bool) {
        let page = self.0.page.peek();
        let _ = self.go_to(if forward {
            page + 1
        } else {
            page.saturating_sub(1)
        });
    }

    fn request(&self, target: Request) {
        let state = &self.0;
        let mut q = state.queue.lock().unwrap();
        if q.requested == Some(target) {
            return;
        }
        q.requested = Some(target);
        if q.running {
            return;
        }
        if state
            .output
            .peek()
            .as_ref()
            .is_some_and(|(r, _)| *r == target)
        {
            return;
        }
        q.running = true;
        let queue = state.queue.clone();
        let doc = state.document.clone();
        let result = state.output.clone();
        let thread = std::thread::Builder::new()
            .name("scraps_ui-pdf".into())
            .spawn(move || {
                loop {
                    let request = queue.lock().unwrap().requested.expect("queued page");
                    let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let size = doc.page_size(request.page)?;
                        doc.render(request.page, request.width as f32 / size.x)
                    }))
                    .map_err(|_| "PDF renderer failed".to_owned())
                    .and_then(|v| v.map_err(|e| e.to_string()));
                    if queue.lock().unwrap().requested == Some(request) {
                        result.set(Some((request, image)));
                        // A new page can be requested by a wake handler. Finish
                        // publishing before letting a new worker take over.
                        let mut q = queue.lock().unwrap();
                        if q.requested == Some(request) {
                            q.running = false;
                            return;
                        }
                    }
                }
            });
        if let Err(error) = thread {
            q.running = false;
            drop(q);
            state.output.set(Some((target, Err(error.to_string()))));
        }
    }

    /// The current raster, or None while the first page is loading.
    pub fn image(&self) -> Option<Image> {
        let page = self.page();
        self.0.output.with(|v| {
            v.as_ref()
                .filter(|(r, _)| r.page == page)?
                .1
                .as_ref()
                .ok()
                .cloned()
        })
    }

    pub fn element(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let key = &self.0.key;
        let page = self.page();
        let total = self.document().page_count();
        let size = self
            .document()
            .page_size(page)
            .expect("validated page size");
        let zoom = self.zoom();
        let viewport = self.0.viewport.get();
        let width = (viewport - 36.).max(1.) * zoom;
        let height = width * size.y / size.x;
        let target = Request {
            page,
            width: (width * ui.scale).ceil().clamp(1., MAX_SIDE) as u32,
        };
        if viewport > 0. {
            self.request(target)
        }
        let step = |title: &str, id: &str, disabled: bool| {
            let view = self.clone();
            let action = id.to_owned();
            super::control(title, t)
                .key(format!("{key}/{id}"))
                .label(id)
                .disabled(disabled)
                .on_click(move |_| match action.as_str() {
                    "Previous page" => view.step(false),
                    "Next page" => view.step(true),
                    "Zoom in" => view.set_zoom(zoom * 1.25),
                    "Zoom out" => view.set_zoom(zoom / 1.25),
                    _ => view.set_zoom(1.),
                })
        };
        let tools = row![
            step("‹", "Previous page", page == 0),
            text(format!("{} / {total}", page + 1))
                .text_size(13.)
                .weight(600)
                .shrink(0.),
            step("›", "Next page", page + 1 == total),
            spacer(),
            step("−", "Zoom out", zoom <= 0.25),
            step(&format!("{:.0}%", zoom * 100.), "Fit width", false),
            step("+", "Zoom in", zoom >= 4.),
        ]
        .h(44.)
        .px(6.)
        .gap(4.)
        .items_center()
        .shrink(0.)
        .scroll_x()
        .bg(t.surface);
        let output = self.0.output.get();
        let page_view = match output {
            Some((req, Ok(frame))) if req.page == page => image(frame, Fit::Stretch)
                .size(width, height)
                .shrink(0.)
                .label(format!("PDF page {} of {total}", page + 1))
                .shadow(Shadow::md(t)),
            Some((req, Err(error))) if req == target => {
                text(error).text_color(t.danger).role(Role::Alert)
            }
            _ => text("Rendering page…")
                .text_size(13.)
                .text_color(t.fg_muted)
                .role(Role::Status),
        };
        let measure = self.0.viewport.clone();
        let scroll = col()
            .key(format!("{key}/page/{page}"))
            .flex_1()
            .scroll(ScrollOptions {
                axis: Axis::Both,
                ..Default::default()
            })
            .on_layout(move |r| measure.set(r.w))
            .p(18.)
            .child(page_view.when(zoom < 1., |e| e.margin_auto_x()));
        let viewer = self.clone();
        col![tools, scroll]
            .key(key)
            .tag("pdf_viewer")
            .role(Role::PdfRoot)
            .direction(Direction::Ltr)
            .size_full()
            .bg(t.bg)
            .focusable()
            .on_event(move |ctx, e| {
                match e {
                    Event::KeyDown(Key::PageDown | Key::Right) => viewer.step(true),
                    Event::KeyDown(Key::PageUp | Key::Left) => viewer.step(false),
                    Event::KeyDown(Key::Home) => {
                        let _ = viewer.go_to(0);
                    }
                    Event::KeyDown(Key::End) => {
                        let _ = viewer.go_to(total - 1);
                    }
                    Event::KeyDown(Key::Char(s)) if s == "+" || s == "=" => {
                        viewer.set_zoom(zoom * 1.25)
                    }
                    Event::KeyDown(Key::Char(s)) if s == "-" => viewer.set_zoom(zoom / 1.25),
                    Event::KeyDown(Key::Char(s)) if s == "0" => viewer.set_zoom(1.),
                    Event::Wheel(d) if ctx.modifiers.command() => {
                        viewer.set_zoom(zoom * (-d.y * 0.005).exp())
                    }
                    _ => return,
                }
                ctx.stop();
            })
    }
}
