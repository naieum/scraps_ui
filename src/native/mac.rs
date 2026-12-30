//! Metal IOSurface interop. The IOSurface is retained by the Metal texture
//! until the GPU has sampled it into the host's retained surface.
use super::*;
use crate::Gpu;
use objc2::runtime::ProtocolObject;
use objc2_io_surface::IOSurfaceRef;
use objc2_metal::{
    MTLDevice, MTLPixelFormat, MTLSharedEvent, MTLStorageMode, MTLTextureDescriptor,
    MTLTextureType, MTLTextureUsage,
};
use wgpu::{
    self as w,
    hal::{self, api::Metal},
};
pub(super) unsafe fn import(
    gpu: &Gpu,
    d: &bamboo_native_shared_texture_desc,
) -> Result<w::Texture> {
    ensure!(
        d.kind == BAMBOO_NATIVE_TEXTURE_IOSURFACE,
        "the default Metal importer requires an IOSurface"
    );
    if d.fence.kind != BAMBOO_NATIVE_FENCE_NONE {
        ensure!(
            d.fence.kind == BAMBOO_NATIVE_FENCE_MTL_SHARED_EVENT,
            "expected a Metal shared event"
        );
        // SAFETY: the producer owns this event until release_frame.
        let event = unsafe { &*d.fence.handle.cast::<ProtocolObject<dyn MTLSharedEvent>>() };
        ensure!(
            event.signaledValue() >= d.fence.value
                || event.waitUntilSignaledValue_timeoutMS(d.fence.value, 1000),
            "timeout waiting for Metal producer"
        );
    }
    // SAFETY: the validated descriptor is borrowed for the plugin frame lease.
    let io = unsafe { &*d.native_handle.cast::<IOSurfaceRef>() };
    let (width, height) = (d.width, d.height);
    ensure!(
        io.plane_count() <= 1 && io.width() == width as usize && io.height() == height as usize,
        "IOSurface geometry mismatch"
    );
    let (pixel, format, stride) = match d.pixel_format {
        0 => (MTLPixelFormat::RGBA8Unorm, w::TextureFormat::Rgba8Unorm, 4),
        1 => (MTLPixelFormat::BGRA8Unorm, w::TextureFormat::Bgra8Unorm, 4),
        2 => (
            MTLPixelFormat::RGBA16Float,
            w::TextureFormat::Rgba16Float,
            8,
        ),
        _ => bail!("unsupported IOSurface format"),
    };
    ensure!(
        io.bytes_per_element() == stride && io.bytes_per_row() >= width as usize * stride,
        "IOSurface stride mismatch"
    );
    let desc = MTLTextureDescriptor::new();
    desc.setPixelFormat(pixel);
    // SAFETY: dimensions were checked against the backing IOSurface above.
    unsafe {
        desc.setWidth(width as usize);
        desc.setHeight(height as usize);
    }
    desc.setStorageMode(MTLStorageMode::Shared);
    desc.setUsage(MTLTextureUsage::ShaderRead);
    let raw = {
        // SAFETY: borrow the same Metal device, without destroying or replacing it.
        let device = unsafe { gpu.device.as_hal::<Metal>() }.context("not running on Metal")?;
        device
            .raw_device()
            .newTextureWithDescriptor_iosurface_plane(&desc, io, 0)
            .context("Metal rejected IOSurface texture")?
    };
    let extent = hal::CopyExtent {
        width,
        height,
        depth: 1,
    };
    // SAFETY: the initialized texture matches these descriptors and comes
    // from this device. Metal handles layout transitions implicitly.
    let texture = unsafe {
        let hal = hal::metal::Device::texture_from_raw(
            raw,
            format,
            MTLTextureType::Type2D,
            1,
            1,
            extent,
            None,
        );
        gpu.device.create_texture_from_hal::<Metal>(
            hal,
            &w::TextureDescriptor {
                label: Some("plugin IOSurface"),
                format,
                dimension: w::TextureDimension::D2,
                size: w::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                view_formats: &[],
                usage: w::TextureUsages::TEXTURE_BINDING,
                mip_level_count: 1,
                sample_count: 1,
            },
            w::TextureUses::RESOURCE,
        )
    };
    Ok(texture)
}
