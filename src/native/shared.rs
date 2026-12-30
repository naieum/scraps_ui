//! Import native producer frames into a retained WebGPU target. All handles
//! are borrowed for the duration of the call, including synchronization fences.
pub use super::abi::{
    bamboo_native_dmabuf_plane as Plane, bamboo_native_shared_fence as Fence,
    bamboo_native_shared_texture_desc as Descriptor,
};
use super::*;
use crate::{Gpu, gpu::Target};
use wgpu as w;

/// Test the usual built-in import route without touching the external handle.
/// A producer's format, plane layout or fence may impose additional limits.
pub fn supported(gpu: &Gpu, kind: u32) -> bool {
    match (kind, gpu.adapter.get_info().backend) {
        #[cfg(target_os = "macos")]
        (BAMBOO_NATIVE_TEXTURE_IOSURFACE, w::Backend::Metal) => true,
        #[cfg(target_os = "linux")]
        (BAMBOO_NATIVE_TEXTURE_DMA_BUF, w::Backend::Vulkan) => gpu
            .device
            .features()
            .contains(w::Features::VULKAN_EXTERNAL_MEMORY_DMA_BUF),
        #[cfg(target_os = "linux")]
        (BAMBOO_NATIVE_TEXTURE_EGL_IMAGE, w::Backend::Gl) => true,
        #[cfg(windows)]
        (BAMBOO_NATIVE_TEXTURE_DXGI_SHARED_HANDLE, w::Backend::Dx12) => true,
        _ => false,
    }
}
pub fn validate(d: &Descriptor) -> Result<()> {
    ensure!(
        d.struct_size >= size::<Descriptor>() && d.api_version == VERSION,
        "bad shared texture ABI"
    );
    ensure!(
        d.width > 0
            && d.height > 0
            && d.width.max(d.height) <= BAMBOO_NATIVE_MAX_SURFACE_DIMENSION
            && d.pixel_format <= 2,
        "invalid shared dimensions or format"
    );
    ensure!((1..=5).contains(&d.kind), "unknown shared texture kind");
    if d.kind == BAMBOO_NATIVE_TEXTURE_DMA_BUF {
        ensure!((1..=4).contains(&d.plane_count), "bad plane count");
        let row = d.width
            * if d.pixel_format == BAMBOO_NATIVE_PIXEL_RGBA16_FLOAT {
                8
            } else {
                4
            };
        for (i, plane) in d.planes[..d.plane_count as usize].iter().enumerate() {
            ensure!(
                plane.struct_size >= size::<Plane>() && plane.fd >= 0 && plane.stride > 0,
                "invalid DMA-BUF plane"
            );
            ensure!(
                i > 0 || plane.stride >= row,
                "DMA-BUF stride is smaller than one row"
            );
            ensure!(
                plane
                    .offset
                    .checked_add(u64::from(plane.stride) * u64::from(d.height))
                    .is_some(),
                "invalid DMA-BUF offset"
            );
        }
    } else {
        ensure!(!d.native_handle.is_null(), "null shared texture handle");
    }
    let f = &d.fence;
    if f.kind != 0 {
        ensure!(
            f.api_version == VERSION
                && f.struct_size >= size::<Fence>()
                && (1..=4).contains(&f.kind),
            "invalid synchronization fence"
        );
        ensure!(
            if f.kind == BAMBOO_NATIVE_FENCE_SYNC_FD {
                f.fd >= 0
            } else {
                !f.handle.is_null()
            },
            "invalid fence handle"
        );
    }
    Ok(())
}

#[cfg(any(target_os = "linux", windows))]
pub(super) fn descriptor(d: &Descriptor) -> w::TextureDescriptor<'static> {
    let format = match d.pixel_format {
        BAMBOO_NATIVE_PIXEL_RGBA16_FLOAT => w::TextureFormat::Rgba16Float,
        BAMBOO_NATIVE_PIXEL_BGRA8_UNORM => w::TextureFormat::Bgra8Unorm,
        _ => w::TextureFormat::Rgba8Unorm,
    };
    w::TextureDescriptor {
        label: Some("shared native texture"),
        size: w::Extent3d {
            width: d.width,
            height: d.height,
            depth_or_array_layers: 1,
        },
        format,
        dimension: w::TextureDimension::D2,
        mip_level_count: 1,
        sample_count: 1,
        usage: w::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }
}
/// Acquire a native texture, sample it into a host-owned target, restore the
/// producer state and wait for the submission before returning. Pixel alpha
/// remains in the representation specified by `premultiplied`.
///
/// # Safety
/// All frame and fence handles must be valid on this GPU and remain live and
/// immutable for this call. Supply accurate dimensions, format, offsets and
/// synchronization. Vulkan producers hand off in GENERAL layout and DX12
/// producers in COMMON state. EGL images must belong to this EGLDisplay.
pub unsafe fn copy_to(gpu: &Gpu, d: &Descriptor, target: &Target) -> Result<()> {
    validate(d)?;
    ensure!(
        supported(gpu, d.kind),
        "shared texture kind {} is unavailable on this adapter",
        d.kind
    );
    ensure!(
        d.width.max(d.height)
            <= gpu
                .device
                .limits()
                .max_texture_dimension_2d
                .min(gpu.limits().max_texture_dimension),
        "shared image exceeds GPU budget"
    );
    let (texture, restore) = unsafe { platform_import(gpu, d) }?;
    sample(gpu, d, target, texture, restore)
}

unsafe fn platform_import(
    gpu: &Gpu,
    d: &Descriptor,
) -> Result<(w::Texture, Option<w::TextureUses>)> {
    // SAFETY: copy_to checks the descriptor and requires a valid producer lease.
    #[cfg(target_os = "macos")]
    {
        Ok((unsafe { super::mac::import(gpu, d) }?, None))
    }
    #[cfg(target_os = "linux")]
    {
        unsafe { super::linux::import(gpu, d) }
    }
    #[cfg(windows)]
    {
        Ok((
            unsafe { super::windows::import(gpu, d) }?,
            Some(w::TextureUses::PRESENT),
        ))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = (gpu, d);
        bail!("provide a custom importer for this platform")
    }
}

pub(super) fn sample(
    gpu: &Gpu,
    desc: &Descriptor,
    target: &Target,
    texture: w::Texture,
    restore: Option<w::TextureUses>,
) -> Result<()> {
    use crate::gpu::{Pipeline, SAMPLER, TEXTURE, fullscreen};
    ensure!(
        texture.width() == desc.width
            && texture.height() == desc.height
            && texture.usage().contains(w::TextureUsages::TEXTURE_BINDING)
            && texture.sample_count() == 1
            && texture.depth_or_array_layers() == 1,
        "shared texture mismatch"
    );
    ensure!(
        texture != target.texture && target.format() == crate::gpu::FORMAT,
        "invalid shared texture destination"
    );
    let layout = gpu.layout(&[TEXTURE, SAMPLER]);
    let pipe = gpu.pipeline(&Pipeline {
        layouts: &[&layout],
        ..Pipeline::new(
            "native shared texture",
            include_str!("../../shaders/present.wgsl"),
        )
    })?;
    let view = texture.create_view(&Default::default());
    let group = gpu.validated("native shared texture", || {
        gpu.bind(
            &layout,
            &[
                w::BindingResource::TextureView(&view),
                w::BindingResource::Sampler(&gpu.sampler),
            ],
        )
    })?;
    let mut encoder = gpu.encoder();
    fullscreen(&mut encoder, &target.view, &pipe, &group);
    if let Some(state) = restore {
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(w::TextureTransition {
                texture: &texture,
                selector: None,
                state,
            }),
        );
    }
    let submission_index = gpu.queue.submit([encoder.finish()]);
    gpu.device.poll(w::PollType::Wait {
        submission_index: Some(submission_index),
        timeout: None,
    })?;
    Ok(())
}
