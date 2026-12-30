//! Import a leased DMA-BUF on Vulkan or an EGLImage on GLES.
use super::*;
use crate::Gpu;
use std::os::fd::BorrowedFd;
use wgpu::{
    self as w,
    hal::{
        self,
        api::{Gles, Vulkan},
    },
};

fn wait_fd(fd: i32) -> Result<()> {
    let mut item = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: item holds one pollfd. poll does not take ownership of the FD.
    let ready = unsafe { libc::poll(&mut item, 1, 1000) };
    if ready < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    ensure!(
        ready == 1
            && item.revents & (libc::POLLIN | libc::POLLERR | libc::POLLNVAL) == libc::POLLIN,
        "DMA-BUF producer fence timed out or failed"
    );
    Ok(())
}

fn hal_desc(desc: &w::TextureDescriptor<'_>) -> hal::TextureDescriptor<'static> {
    hal::TextureDescriptor {
        label: Some("shared texture"),
        size: desc.size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: desc.dimension,
        format: desc.format,
        usage: w::TextureUses::RESOURCE,
        memory_flags: hal::MemoryFlags::empty(),
        view_formats: vec![],
    }
}
pub(super) unsafe fn import(
    gpu: &Gpu,
    d: &shared::Descriptor,
) -> Result<(w::Texture, Option<w::TextureUses>)> {
    if d.fence.kind == BAMBOO_NATIVE_FENCE_SYNC_FD {
        wait_fd(d.fence.fd)?;
    }
    match d.kind {
        BAMBOO_NATIVE_TEXTURE_DMA_BUF => {
            ensure!(
                d.fence.kind <= BAMBOO_NATIVE_FENCE_SYNC_FD,
                "unsupported DMA-BUF fence"
            );
            ensure!(d.plane_count == 1, "RGB DMA-BUF import requires one plane");
            let fourcc = match d.pixel_format {
                BAMBOO_NATIVE_PIXEL_RGBA8_UNORM => *b"AB24",
                BAMBOO_NATIVE_PIXEL_BGRA8_UNORM => *b"AR24",
                BAMBOO_NATIVE_PIXEL_RGBA16_FLOAT => *b"AB4H",
                _ => bail!("unsupported DMA-BUF format"),
            };
            ensure!(
                d.drm_format == u32::from_le_bytes(fourcc),
                "DRM format does not match plugin format"
            );
            let plane = &d.planes[0];
            let desc = shared::descriptor(d);
            // SAFETY: the producer owns the original through release_frame.
            // Vulkan takes ownership of a separate descriptor, even on error.
            let fd = unsafe { BorrowedFd::borrow_raw(plane.fd) }.try_clone_to_owned()?;
            let texture = {
                // SAFETY: no wgpu-owned handles are destroyed. The lease
                // guarantees the backing memory, modifier and plane geometry.
                let device = unsafe { gpu.device.as_hal::<Vulkan>() }
                    .context("a Vulkan device is required")?;
                unsafe {
                    device.texture_from_dmabuf_fd(
                        fd,
                        &hal_desc(&desc),
                        d.drm_modifier,
                        u64::from(plane.stride),
                        plane.offset,
                    )
                }?
            };
            // STORAGE_READ_ONLY maps to GENERAL on Vulkan. The initial barrier
            // acquires for sampling and sample() returns to the producer layout.
            let general = w::TextureUses::STORAGE_READ_ONLY;
            // SAFETY: the descriptor mirrors the HAL descriptor on this device.
            Ok((
                unsafe {
                    gpu.device
                        .create_texture_from_hal::<Vulkan>(texture, &desc, general)
                },
                Some(general),
            ))
        }
        BAMBOO_NATIVE_TEXTURE_EGL_IMAGE => Ok((unsafe { egl(gpu, d) }?, None)),
        _ => bail!("expected a DMA-BUF or EGLImage"),
    }
}

unsafe fn egl(gpu: &Gpu, d: &shared::Descriptor) -> Result<w::Texture> {
    use glow::HasContext;
    type Wait = unsafe extern "system" fn(*mut c_void, *mut c_void, i32, u64) -> u32;
    type Bind = unsafe extern "system" fn(u32, *mut c_void);
    let mut desc = shared::descriptor(d);
    // EGL performs any necessary channel mapping as part of GL sampling.
    if desc.format == w::TextureFormat::Bgra8Unorm {
        desc.format = w::TextureFormat::Rgba8Unorm;
    }
    let texture = {
        // SAFETY: the GL lock makes the same wgpu device context current.
        let device = unsafe { gpu.device.as_hal::<Gles>() }
            .context("an EGL-backed GLES device is required")?;
        let context = device.context();
        let api = context.egl_instance().context("no EGL instance")?;
        let gl = context.lock();
        ensure!(
            gl.supported_extensions().contains("GL_OES_EGL_image"),
            "GL_OES_EGL_image not available"
        );
        if d.fence.kind == BAMBOO_NATIVE_FENCE_EGL_SYNC {
            let display = context.raw_display().context("no EGL display")?;
            let proc = api
                .get_proc_address("eglClientWaitSyncKHR")
                .context("missing EGL_KHR_fence_sync")?;
            // SAFETY: the handle is a producer EGLSyncKHR on this display.
            let wait = unsafe { std::mem::transmute::<extern "system" fn(), Wait>(proc) };
            ensure!(
                unsafe { wait(display.as_ptr(), d.fence.handle, 0, 1_000_000_000) } == 0x30F6,
                "EGL fence failed or timed out"
            );
        } else {
            ensure!(
                d.fence.kind <= BAMBOO_NATIVE_FENCE_SYNC_FD,
                "unsupported EGL fence"
            );
        }
        let proc = api
            .get_proc_address("glEGLImageTargetTexture2DOES")
            .context("missing GL_OES_EGL_image")?;
        // SAFETY: function signature specified by GL_OES_EGL_image. The
        // texture belongs to this GL context and the producer holds the image.
        unsafe {
            let bind = std::mem::transmute::<extern "system" fn(), Bind>(proc);
            let old = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
            let texture = gl.create_texture().map_err(anyhow::Error::msg)?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            bind(glow::TEXTURE_2D, d.native_handle);
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.bind_texture(glow::TEXTURE_2D, old);
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                gl.delete_texture(texture);
                bail!("GL rejected EGLImage ({error:#x})");
            }
            device.texture_from_raw(texture.0, &hal_desc(&desc), None)
        }
    };
    // SAFETY: the GL texture is now owned by wgpu. Its storage is initialized.
    Ok(unsafe {
        gpu.device
            .create_texture_from_hal::<Gles>(texture, &desc, w::TextureUses::RESOURCE)
    })
}
