//! C host ABI from include/bamboo/embedded_c.h. Each host belongs to the thread
//! that created it. C owns elements until added to a parent or returned by build.
#![deny(unsafe_op_in_unsafe_fn)]
use scraps_ui::anyhow::{Context, ensure};
use scraps_ui::prelude::*;
mod document;
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
    sync::Arc,
};

pub struct BambooEmbedded {
    app: Embedded,
    document: Option<Signal<Arc<Document>>>,
}
pub struct BambooUi;
pub struct BambooElement(Element);
pub type BambooBuildFn = unsafe extern "C" fn(*mut BambooUi, *mut c_void) -> *mut BambooElement;

fn guard<T: Default>(f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        document::error("panic in scrapsUI host");
        T::default()
    })
}

fn checked<T: Default>(f: impl FnOnce() -> scraps_ui::Result<T>) -> T {
    guard(|| {
        f().unwrap_or_else(|e| {
            document::error(&format!("{e:#}"));
            T::default()
        })
    })
}

/// # Safety
/// The callback must remain callable until destruction, return null or a fresh,
/// owned element, and never re-enter the same host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_create(
    build: Option<BambooBuildFn>,
    userdata: *mut c_void,
) -> *mut BambooEmbedded {
    checked(|| {
        let build = build.context("missing view builder")?;
        let mut app = Embedded::offscreen(Theme::dark(), move |ui| {
            // SAFETY: the caller guarantees callback lifetime and transfers the returned root.
            let root = unsafe { build(ptr::from_mut(ui).cast(), userdata) };
            if root.is_null() {
                div()
            } else {
                unsafe { Box::from_raw(root) }.0
            }
        })?;
        app.runtime.mode = scraps_ui::UpdateMode::Rebuild;
        Ok(Box::into_raw(Box::new(BambooEmbedded {
            app,
            document: None,
        })))
    })
}

/// # Safety
/// The host must be valid and exclusive. rgba must have space for 4*w*h bytes.
/// out_stride must be null or point to a distinct writable int.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_render(
    handle: *mut BambooEmbedded,
    w: c_int,
    h: c_int,
    rgba: *mut u8,
    out_stride: *mut c_int,
) -> c_int {
    checked(|| {
        ensure!(
            !rgba.is_null() && w > 0 && h > 0 && w <= c_int::MAX / 4,
            "invalid destination"
        );
        // SAFETY: caller guarantees valid exclusive access to a non-null handle.
        let host = unsafe { handle.as_mut() }.context("missing host")?;
        let pixels = host.app.render(w as u32, h as u32)?;
        // SAFETY: the GPU readback is tightly packed with the requested dimensions.
        unsafe {
            ptr::copy_nonoverlapping(pixels.as_ptr(), rgba, pixels.len());
            if !out_stride.is_null() {
                *out_stride = 4 * w;
            }
        }
        Ok(1)
    })
}

/// # Safety
/// handle must be null or a live exclusive host on its owner thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_pointer(handle: *mut BambooEmbedded, x: f32, y: f32) {
    guard(|| {
        if let Some(host) = unsafe { handle.as_mut() } {
            host.app.set_pointer(x, y);
        }
    });
}
/// # Safety
/// handle must be null or a live exclusive host on its owner thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_mouse(handle: *mut BambooEmbedded, down: c_int) {
    guard(|| {
        if let Some(host) = unsafe { handle.as_mut() } {
            host.app.set_mouse_down(down != 0);
        }
    });
}
/// # Safety
/// handle must be null or returned by create, and may be destroyed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_embedded_destroy(handle: *mut BambooEmbedded) {
    guard(|| {
        if !handle.is_null() {
            drop(unsafe { Box::from_raw(handle) });
        }
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn bamboo_element_new() -> *mut BambooElement {
    guard(|| Box::into_raw(Box::new(BambooElement(div()))))
}
/// # Safety
/// Pass an owned element, the current build callback UI and a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_element_set_text(
    element: *mut BambooElement,
    ui: *mut BambooUi,
    value: *const c_char,
    size: f32,
) {
    guard(|| {
        if element.is_null() || ui.is_null() || value.is_null() {
            return;
        }
        // SAFETY: both pointers are valid for this call per the C host contract.
        let value = unsafe { CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        unsafe {
            (*element).0 = text(value).text_size(size.clamp(1., 2048.));
        }
    });
}
/// # Safety
/// Both elements must be distinct live handles. This call consumes child.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bamboo_element_add_child(
    parent: *mut BambooElement,
    child: *mut BambooElement,
) {
    guard(|| {
        if parent.is_null() || child.is_null() || parent == child {
            return;
        }
        // SAFETY: parent is borrowed exclusively and ownership of child is transferred.
        unsafe {
            (*parent).0.children.push(Box::from_raw(child).0);
        }
    });
}
