//! DXGI shared NT handles on the active D3D12 adapter.
use super::*;
use crate::Gpu;
use ::windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
    Graphics::{Direct3D12::*, Dxgi::Common::*},
    System::Threading::{CreateEventW, WaitForSingleObject},
};
use wgpu::{
    self as w,
    hal::{self, api::Dx12},
};

pub(super) unsafe fn import(gpu: &Gpu, d: &shared::Descriptor) -> Result<w::Texture> {
    ensure!(
        d.kind == BAMBOO_NATIVE_TEXTURE_DXGI_SHARED_HANDLE,
        "expected a shared DXGI NT handle"
    );
    ensure!(
        d.use_keyed_mutex == 0,
        "D3D11 keyed mutexes need a custom importer"
    );
    let desc = shared::descriptor(d);
    let raw = {
        // SAFETY: the plugin retains both NT handles until release_frame.
        // OpenSharedHandle returns COM references owned by this function.
        let device = unsafe { gpu.device.as_hal::<Dx12>() }.context("not running on D3D12")?;
        let device = device.raw_device();
        if d.fence.kind != BAMBOO_NATIVE_FENCE_NONE {
            ensure!(
                d.fence.kind == BAMBOO_NATIVE_FENCE_DXGI_SHARED_HANDLE,
                "expected DXGI fence"
            );
            let mut fence = None::<ID3D12Fence>;
            unsafe { device.OpenSharedHandle(HANDLE(d.fence.handle), &mut fence) }?;
            let fence = fence.context("failed to open DXGI fence")?;
            let value = unsafe { fence.GetCompletedValue() };
            ensure!(value != u64::MAX, "D3D12 device was removed");
            if value < d.fence.value {
                // SAFETY: the event is private and closed on both success and error.
                let event = unsafe { CreateEventW(None, false, false, None) }?;
                let wait = unsafe { fence.SetEventOnCompletion(d.fence.value, event) }
                    .map(|()| unsafe { WaitForSingleObject(event, 1000) });
                unsafe { CloseHandle(event) }?;
                ensure!(wait? == WAIT_OBJECT_0, "DXGI fence timed out");
            }
        }
        let mut texture = None::<ID3D12Resource>;
        unsafe { device.OpenSharedHandle(HANDLE(d.native_handle), &mut texture) }?;
        let texture = texture.context("failed to open DXGI texture")?;
        let actual = unsafe { texture.GetDesc() };
        let expected = match d.pixel_format {
            BAMBOO_NATIVE_PIXEL_RGBA16_FLOAT => DXGI_FORMAT_R16G16B16A16_FLOAT,
            BAMBOO_NATIVE_PIXEL_BGRA8_UNORM => DXGI_FORMAT_B8G8R8A8_UNORM,
            _ => DXGI_FORMAT_R8G8B8A8_UNORM,
        };
        ensure!(
            actual.Width == u64::from(d.width)
                && actual.Height == d.height
                && actual.Format == expected
                && actual.DepthOrArraySize == 1
                && actual.MipLevels == 1
                && actual.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
                && actual.SampleDesc.Count == 1
                && !actual
                    .Flags
                    .contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE),
            "incompatible DXGI texture"
        );
        // SAFETY: validated the resource format, dimensions and sampling flags.
        unsafe {
            hal::dx12::Device::texture_from_raw(
                texture,
                desc.format,
                desc.dimension,
                desc.size,
                1,
                1,
            )
        }
    };
    // PRESENT and COMMON are the same D3D12 resource state. The producer
    // contract requires COMMON before access and sample() restores it.
    Ok(unsafe {
        gpu.device
            .create_texture_from_hal::<Dx12>(raw, &desc, w::TextureUses::PRESENT)
    })
}
