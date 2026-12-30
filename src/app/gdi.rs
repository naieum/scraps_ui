//! Presentation for opaque Win32 windows when DXGI cannot create a swap chain.
//! WebGPU still renders the entire frame. Only its final copy uses GDI.
use crate::{Gpu, gpu::Target};
use ::windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, ReleaseDC, SRCCOPY,
        StretchDIBits,
    },
};
use anyhow::{Result, ensure};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub(super) fn present(window: &Window, gpu: &Gpu, target: &Target) -> Result<()> {
    let handle = window.window_handle()?;
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        anyhow::bail!("GDI presentation needs a Win32 window");
    };
    let hwnd = HWND(win32.hwnd.get() as *mut _);
    let width = i32::try_from(target.width)?;
    let height = i32::try_from(target.height)?;
    let mut pixels = target.bytes(gpu)?;
    // BI_RGB expects little-endian BGRX and a DWORD-aligned row. A negative
    // height gives the top-down orientation of our unpadded RGBA8 readback.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let bitmap = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    window.pre_present_notify();
    // SAFETY: the winit window owns this live HWND on the calling thread.
    // The pixel buffer covers the entire bitmap and the client DC is released
    // on this thread immediately after the synchronous blit, including errors.
    let rows = unsafe {
        let dc = GetDC(Some(hwnd));
        ensure!(
            !dc.is_invalid(),
            "unable to acquire the window's GDI context"
        );
        let rows = StretchDIBits(
            dc,
            0,
            0,
            width,
            height,
            0,
            0,
            width,
            height,
            Some(pixels.as_ptr().cast()),
            &bitmap,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        let _ = ReleaseDC(Some(hwnd), dc);
        rows
    };
    ensure!(rows > 0, "could not present the GPU frame with GDI");
    Ok(())
}
