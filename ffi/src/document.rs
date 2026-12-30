//! Optional extensions for C and C++ applications. The eight upstream
//! entry points remain available under their original names.
use super::*;
use scraps_ui::serde_json::{self, Value, json};
use std::{cell::RefCell, ffi::CString};

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::default();
    static RESPONSE: RefCell<CString> = RefCell::default();
}
pub(super) fn error(message: &str) {
    LAST_ERROR
        .with(|s| *s.borrow_mut() = CString::new(message.replace('\0', "\\0")).unwrap_or_default());
}

#[unsafe(no_mangle)]
pub extern "C" fn bamboo_last_error() -> *const c_char {
    guard(|| LAST_ERROR.with(|e| e.borrow().as_ptr()))
}

fn response(json: &Value) -> scraps_ui::Result<*const c_char> {
    let text = CString::new(serde_json::to_vec(json)?)?;
    Ok(RESPONSE.with(|slot| {
        let mut s = slot.borrow_mut();
        *s = text;
        s.as_ptr()
    }))
}
unsafe fn string<'a>(s: *const c_char) -> scraps_ui::Result<&'a str> {
    ensure!(!s.is_null(), "missing string");
    // SAFETY: caller guarantees a valid string through this call.
    Ok(unsafe { CStr::from_ptr(s) }.to_str()?)
}
unsafe fn host<'a>(h: *mut BambooEmbedded) -> scraps_ui::Result<&'a mut BambooEmbedded> {
    // SAFETY: callers have exclusive access for the duration of the call.
    unsafe { h.as_mut() }.context("missing host")
}

impl BambooEmbedded {
    fn view(&self) -> scraps_ui::Result<&Signal<Arc<Document>>> {
        self.document.as_ref().context("requires a document host")
    }
    fn state(&self, key: &str) -> scraps_ui::Result<Signal<Value>> {
        let doc = self.view()?.peek();
        ensure!(doc.state.contains_key(key), "undeclared state {key:?}");
        Ok(doc.signal(&self.app.runtime.ui, key))
    }
    // Validate in a fresh UI against current values, without mutating the
    // visible host on a failed replacement.
    fn validate(&self, doc: &Document, change: Option<(&str, Value)>) -> scraps_ui::Result<()> {
        let ui = Ui::new(self.app.runtime.ui.theme);
        for key in doc.state.keys() {
            if let Some(previous) = self
                .app
                .runtime
                .ui
                .state
                .get::<Value>(&format!("document/{key}"))
            {
                doc.signal(&ui, key).set(previous.peek());
            }
        }
        if let Some((key, value)) = change {
            doc.signal(&ui, key).set(value);
        }
        doc.element(&ui)?;
        Ok(())
    }
}

/// # Safety
/// Pass a NUL-terminated JSON string. Destroy the result on the owner thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_create_document(s: *const c_char) -> *mut BambooEmbedded {
    checked(|| {
        let doc = Document::parse(unsafe { string(s)? })?;
        doc.validate()?;
        let model = Signal::new(Arc::new(doc));
        let reader = model.clone();
        let app = Embedded::offscreen(Theme::dark(), move |ui| reader.get().view(ui))?;
        Ok(Box::into_raw(Box::new(BambooEmbedded {
            app,
            document: Some(model),
        })))
    })
}

/// # Safety
/// Pass a valid exclusive host and a NUL-terminated JSON string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_set_document(
    h: *mut BambooEmbedded,
    s: *const c_char,
) -> c_int {
    checked(|| {
        let host = unsafe { host(h)? };
        let doc = Document::parse(unsafe { string(s)? })?;
        doc.validate()?;
        host.validate(&doc, None)?;
        host.view()?.replace(Arc::new(doc));
        Ok(1)
    })
}

/// # Safety
/// The returned pointer is borrowed. See the header for lifetime requirements.
/// Pass an exclusive host and a valid NUL-terminated key.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_get_state(
    h: *mut BambooEmbedded,
    name: *const c_char,
) -> *const c_char {
    checked(|| {
        let host = unsafe { host(h)? };
        response(&host.state(unsafe { string(name)? })?.peek())
    })
}

/// # Safety
/// Pass an exclusive host and valid NUL-terminated key and JSON strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_set_state(
    h: *mut BambooEmbedded,
    name: *const c_char,
    json: *const c_char,
) -> c_int {
    checked(|| {
        let host = unsafe { host(h)? };
        let key = unsafe { string(name)? };
        let signal = host.state(key)?;
        let value: Value = serde_json::from_str(unsafe { string(json)? })?;
        host.validate(&host.view()?.peek(), Some((key, value.clone())))?;
        signal.set(value);
        Ok(1)
    })
}

/// # Safety
/// Host is exclusive. Output points to at least capacity writable bytes,
/// disjoint from the host. Dimensions are physical pixels.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_render_at(
    h: *mut BambooEmbedded,
    width: u32,
    height: u32,
    scale: f32,
    time: f64,
    output: *mut u8,
    capacity: usize,
) -> c_int {
    checked(|| {
        let host = unsafe { host(h)? };
        let bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(4))
            .context("image size overflow")?;
        ensure!(
            !output.is_null() && bytes > 0 && capacity >= bytes,
            "invalid or undersized output buffer"
        );
        ensure!(
            time.is_finite() && time >= 0. && scale.is_finite() && scale > 0.,
            "invalid time or scale"
        );
        host.app.scale = scale;
        let pixels = host.app.render_at(width, height, time)?;
        ensure!(pixels.len() == bytes, "unexpected readback size");
        // SAFETY: required byte count was checked against the caller's capacity.
        unsafe { ptr::copy_nonoverlapping(pixels.as_ptr(), output, bytes) };
        Ok(1)
    })
}

/// # Safety
/// Pass an exclusive host and a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_text(h: *mut BambooEmbedded, s: *const c_char) -> c_int {
    checked(|| {
        let host = unsafe { host(h)? };
        host.app
            .input(Input::Text(unsafe { string(s)? }.to_owned()));
        Ok(1)
    })
}
/// # Safety
/// Pass an exclusive host and a NUL-terminated key name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_key(
    h: *mut BambooEmbedded,
    name: *const c_char,
    down: c_int,
    repeat: c_int,
    modifiers: u32,
) -> c_int {
    checked(|| {
        let host = unsafe { host(h)? };
        let key = match unsafe { string(name)? } {
            "Space" | " " => Key::Space,
            "Enter" => Key::Enter,
            "Escape" => Key::Escape,
            "Tab" => Key::Tab,
            "Backspace" => Key::Backspace,
            "Delete" => Key::Delete,
            "Insert" => Key::Insert,
            "Home" => Key::Home,
            "End" => Key::End,
            "PageUp" => Key::PageUp,
            "PageDown" => Key::PageDown,
            "Left" => Key::Left,
            "Right" => Key::Right,
            "Up" => Key::Up,
            "Down" => Key::Down,
            s if s.chars().count() == 1 => Key::Char(s.to_owned()),
            s if s.starts_with('F') && s[1..].parse::<u8>().is_ok() => Key::F(s[1..].parse()?),
            s => Key::Other(s.to_owned()),
        };
        let modifiers = Modifiers {
            shift: modifiers & 1 != 0,
            ctrl: modifiers & 2 != 0,
            alt: modifiers & 4 != 0,
            meta: modifiers & 8 != 0,
        };
        host.app.input(Input::Key {
            key,
            down: down != 0,
            repeat: repeat != 0,
            modifiers,
        });
        Ok(1)
    })
}
/// # Safety
/// Pass an exclusive host. Distances are logical pixels.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_wheel(h: *mut BambooEmbedded, x: f32, y: f32) -> c_int {
    checked(|| {
        ensure!(x.is_finite() && y.is_finite(), "invalid scroll distance");
        unsafe { host(h)? }.app.set_wheel(x, y);
        Ok(1)
    })
}

/// # Safety
/// Pass an exclusive host. The returned pointer is borrowed, as for get_state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_requests(h: *mut BambooEmbedded) -> *const c_char {
    checked(|| {
        let requests = unsafe { host(h)? }
            .app
            .runtime
            .requests()
            .into_iter()
            .map(|request| match request {
                Request::Custom(v) => json!({"type":"message","value":v}),
                Request::Copy(v) => json!({"type":"copy","value":v}),
                Request::Paste => json!({"type":"paste"}),
                Request::OpenLink(v) => json!({"type":"link","value":v}),
                Request::Close => json!({"type":"close"}),
                Request::Minimize => json!({"type":"minimize"}),
                Request::ToggleMaximize => json!({"type":"toggle_maximize"}),
                Request::DragWindow => json!({"type":"drag_window"}),
                Request::SetTitle(v) => json!({"type":"title","value":v}),
                Request::SetIcon(v) => json!({"type":"icon","width":v.width(),"height":v.height()}),
                Request::ImeRect(r) => json!({"type":"ime_rect","value":[r.x,r.y,r.w,r.h]}),
            })
            .collect();
        response(&Value::Array(requests))
    })
}
/// # Safety
/// Pass null or a live, owned element which has not been consumed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_element_destroy(element: *mut BambooElement) {
    guard(|| {
        if !element.is_null() {
            drop(unsafe { Box::from_raw(element) });
        }
    });
}
