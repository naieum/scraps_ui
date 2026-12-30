//! VT terminal model. Feed bytes manually, install an input callback, or
//! explicitly attach a local PTY. Loading a component manifest starts no process.
use crate::prelude::*;
use anyhow::Result;
use std::{
    cell::RefCell,
    num::NonZeroU16,
    rc::Rc,
    sync::{Arc, Mutex},
};
mod input;
#[cfg(feature = "pty")]
mod pty;
mod view;
#[cfg(feature = "pty")]
pub use portable_pty::{CommandBuilder, ExitStatus};
pub use vt100;

#[derive(Default)]
struct Callbacks {
    title: String,
    bells: u64,
}
impl vt100::Callbacks for Callbacks {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.title = String::from_utf8_lossy(title).into_owned();
    }
    fn audible_bell(&mut self, _: &mut vt100::Screen) {
        self.bells += 1;
    }
}
fn dim(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.clamp(1, 2048)).unwrap()
}
struct Shared {
    parser: Mutex<vt100::Parser<Callbacks>>,
    dirty: Signal<u64>,
}
impl Shared {
    fn changed(&self) {
        self.dirty.update(|n| *n = n.wrapping_add(1));
    }
    fn push(&self, bytes: &[u8]) {
        self.parser.lock().unwrap().process(bytes);
        self.changed();
    }
}
type InputHandler = Rc<dyn Fn(&[u8])>;
#[derive(Clone)]
pub struct Terminal {
    shared: Arc<Shared>,
    input: Rc<RefCell<Option<InputHandler>>>,
    #[cfg(feature = "pty")]
    session: Rc<RefCell<Option<pty::Session>>>,
}
impl Default for Terminal {
    fn default() -> Self {
        Self::new(80, 24, 2000)
    }
}
impl Terminal {
    pub fn new(cols: u16, rows: u16, scrollback: usize) -> Self {
        let parser = vt100::Parser::new_with_callbacks(
            dim(rows),
            dim(cols),
            scrollback.min(100_000),
            Callbacks::default(),
        );
        Self {
            shared: Arc::new(Shared {
                parser: Mutex::new(parser),
                dirty: Signal::default(),
            }),
            input: Default::default(),
            #[cfg(feature = "pty")]
            session: Default::default(),
        }
    }
    pub fn feed(&self, bytes: impl AsRef<[u8]>) {
        self.shared.push(bytes.as_ref());
    }
    pub fn writer(&self) -> impl Fn(&[u8]) + Send + Sync + 'static {
        let shared = self.shared.clone();
        move |bytes| shared.push(bytes)
    }
    pub fn on_input(&self, f: impl Fn(&[u8]) + 'static) {
        self.input.replace(Some(Rc::new(f)));
    }
    pub fn send(&self, bytes: impl AsRef<[u8]>) -> Result<()> {
        let bytes = bytes.as_ref();
        if let Some(f) = self.input.borrow().clone() {
            f(bytes);
        }
        #[cfg(feature = "pty")]
        if let Some(session) = self.session.borrow().as_ref() {
            session.write(bytes)?;
        }
        self.scroll_to(0);
        Ok(())
    }
    pub fn paste(&self, text: &str) -> Result<()> {
        if self.screen(vt100::Screen::bracketed_paste) {
            self.send(format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")))
        } else {
            self.send(text)
        }
    }
    pub fn title(&self) -> String {
        self.shared.dirty.get();
        self.shared.parser.lock().unwrap().callbacks().title.clone()
    }
    pub fn bell_count(&self) -> u64 {
        self.shared.dirty.get();
        self.shared.parser.lock().unwrap().callbacks().bells
    }
    /// Read a consistent screen without copying scrollback. Do not call back into this terminal inside the closure.
    pub fn screen<T>(&self, read: impl FnOnce(&vt100::Screen) -> T) -> T {
        self.shared.dirty.get();
        let p = self.shared.parser.lock().unwrap();
        read(p.screen())
    }
    pub fn contents(&self) -> String {
        self.screen(vt100::Screen::contents)
    }
    pub fn size(&self) -> (u16, u16) {
        self.screen(|s| {
            let (r, c) = s.size();
            (c.get(), r.get())
        })
    }
    pub fn scroll_to(&self, history: usize) {
        let mut p = self.shared.parser.lock().unwrap();
        if p.screen().scrollback() == history {
            return;
        }
        p.screen_mut().set_scrollback(history);
        drop(p);
        self.shared.changed();
    }
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let (cols, rows) = (dim(cols), dim(rows));
        let mut p = self.shared.parser.lock().unwrap();
        if p.screen().size() == (rows, cols) {
            return Ok(());
        }
        #[cfg(feature = "pty")]
        if let Some(session) = self.session.borrow().as_ref() {
            session.resize(cols.get(), rows.get())?;
        }
        p.set_size(rows, cols);
        drop(p);
        self.shared.changed();
        Ok(())
    }
    pub fn element(&self) -> Element {
        self.with_props(Props::new())
            .expect("default terminal options")
    }
    pub fn with_props(&self, options: Props) -> Result<Element> {
        let p = Registry::builtins().resolve("terminal", options)?;
        Ok(view::view(self.clone(), p))
    }
}

pub use input::encode_key;
