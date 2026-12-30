//! Minimal, statically linked producer for the versioned native plugin ABI.
//! The output is an animated primitive list. No extra dylib is needed.
use scraps_ui::{
    NativeSurface,
    native::{Config, abi::*},
};
use std::{
    ffi::{c_char, c_void},
    sync::LazyLock,
};
type Bars = Vec<bamboo_native_primitive>;

unsafe extern "C" fn create(
    _: *const bamboo_native_host_api,
    _: *const bamboo_native_surface_config,
    out: *mut *mut c_void,
    _: *mut c_char,
    _: usize,
) -> u32 {
    // SAFETY: the host provides one writable handle slot.
    unsafe {
        *out = Box::into_raw(Box::new(Bars::with_capacity(42))).cast();
    }
    BAMBOO_NATIVE_OK
}
unsafe extern "C" fn destroy(p: *mut c_void) {
    // SAFETY: this pointer came from create. destroy is called once.
    unsafe {
        drop(Box::from_raw(p.cast::<Bars>()));
    }
}
unsafe extern "C" fn paint(
    p: *mut c_void,
    request: *const bamboo_native_frame_request,
    out: *mut bamboo_native_frame,
    _: *mut c_char,
    _: usize,
) -> u32 {
    // SAFETY: the ABI provides exclusive access for the duration of paint.
    let (r, bars, frame) = unsafe { (&*request, &mut *p.cast::<Bars>(), &mut *out) };
    let w = r.width as f32 / 42.;
    let h = r.height as f32;
    bars.clear();
    for i in 0..42 {
        let u = i as f32 / 42.;
        let t = r.time_seconds as f32;
        let a = 0.5 + 0.5 * (u * 8. + t).cos() * (t * 3.3 - u * 22.).sin();
        let b = (0.1 + 0.86 * a) * h;
        bars.push(bamboo_native_primitive {
            struct_size: size_of::<bamboo_native_primitive>() as u32,
            kind: BAMBOO_NATIVE_PRIMITIVE_ROUND_RECT,
            x: i as f32 * w,
            y: (h - b) * 0.5,
            w: 0.72 * w,
            h: b,
            radius: 0.36 * w,
            has_fill: 1,
            opacity: 1.,
            fill: bamboo_native_color {
                r: 0.35 + 0.29 * u,
                g: 1. - u * 0.58,
                b: 0.68 + u * 0.31,
                a: 1.,
            },
            ..Default::default()
        });
    }
    frame.kind = BAMBOO_NATIVE_MODE_PRIMITIVES;
    frame.primitives = bars.as_ptr();
    frame.primitive_count = bars.len() as u32;
    frame.frame_id = r.frame_sequence;
    BAMBOO_NATIVE_OK
}
// The vector is kept on the instance. It is reused only after the frame lease ends.
unsafe extern "C" fn release(_: *mut c_void, _: u64) {}
static API: LazyLock<bamboo_native_plugin_api> = LazyLock::new(|| bamboo_native_plugin_api {
    struct_size: size_of::<bamboo_native_plugin_api>() as u32,
    api_version: BAMBOO_NATIVE_ABI_VERSION,
    create: Some(create),
    destroy: Some(destroy),
    paint: Some(paint),
    release_frame: Some(release),
    ..Default::default()
});
unsafe extern "C" fn query(_: u32, metadata: *mut bamboo_native_plugin_metadata) -> u32 {
    // SAFETY: the metadata slot and all static strings outlive this callback.
    let m = unsafe { &mut *metadata };
    m.api = &*API;
    m.id = c"io.github.naieum.scrapsUI.equalizer".as_ptr();
    m.name = c"Equalizer".as_ptr();
    m.supported_modes = BAMBOO_NATIVE_MODE_PRIMITIVES;
    m.flags = BAMBOO_NATIVE_PLUGIN_FLAG_ANIMATED;
    BAMBOO_NATIVE_OK
}
pub fn surface() -> NativeSurface {
    // SAFETY: all callbacks are linked into this executable and obey the
    // native host's synchronous primitive-frame contract.
    unsafe { NativeSurface::linked(query, Config::default()) }.expect("built-in equalizer")
}
