//! Integration contract for the upstream Apache-2.0 test plugin.
use anyhow::Result;
use scraps_ui::{
    native::{Config, Mode, abi::*},
    prelude::*,
};
use std::rc::Rc;

#[test]
#[ignore = "requires a trusted upstream test plugin and a WebGPU adapter"]
fn upstream_plugin() -> Result<()> {
    let path = std::env::var("SCRAPS_UI_TEST_PLUGIN")?;
    for mode in [
        Mode::Pixels,
        Mode::Primitives,
        Mode::SharedTexture,
        Mode::GpuCommands,
    ] {
        // SAFETY: this explicit test accepts only the upstream test fixture.
        let native = unsafe {
            NativeSurface::load(
                &path,
                Config {
                    mode,
                    width: 128,
                    height: 96,
                    ..Default::default()
                },
            )
        }?;
        assert_eq!(native.metadata().id, "test_native_plugin");
        assert_eq!(native.mode(), mode);
        if mode == Mode::SharedTexture {
            // This fixture intentionally returns a fake EGLImage, never dereference it.
            native.set_importer(Rc::new(|d| {
                assert_eq!(d.kind, BAMBOO_NATIVE_TEXTURE_EGL_IMAGE);
                assert_eq!(d.native_handle as usize, 0x1234);
                Image::rgba(
                    d.width,
                    d.height,
                    [19, 61, 98, 255].repeat((d.width * d.height) as usize),
                )
            }));
        }
        let instance = native.clone();
        let mut host = Embedded::offscreen(Theme::dark(), move |ui| {
            ui.attach_surface("plugin", instance.clone());
            ui.component(
                "native_surface",
                Props::new()
                    .set("key", "plugin")
                    .set("width", 128)
                    .set("height", 96),
            )
        })?;
        let first = host.render_at(128, 96, 0.)?;
        let sample = |data: &[u8], x: usize, y: usize| -> [u8; 4] {
            let i = 4 * (y * 128 + x);
            data[i..i + 4].try_into().unwrap()
        };
        assert!(native.last_error().is_none(), "{:?}", native.last_error());
        match mode {
            Mode::Pixels => assert_eq!(sample(&first, 3, 2), [56, 48, 0, 255]),
            Mode::Primitives => assert!(sample(&first, 70, 12)[2] > 200),
            Mode::SharedTexture => assert_eq!(sample(&first, 30, 30), [19, 61, 98, 255]),
            Mode::GpuCommands => {
                let center = sample(&first, 64, 48);
                assert_eq!(center[0], 255);
                assert!(center[1].abs_diff(64) < 2 && center[2].abs_diff(128) < 2);
            }
            Mode::Auto => unreachable!(),
        }
        host.runtime.click(vec2(15., 15.));
        host.input(Input::key(Key::Left));
        host.input(Input::Text("x".into()));
        host.input(Input::Commit("好".into()));
        let next = host.render_at(128, 96, 0.1)?;
        if mode == Mode::Pixels {
            assert!(sample(&next, 3, 2)[2] >= 4);
        }
        native.set_paused(true)?;
        host.render_at(128, 96, 0.2)?;
        host.runtime.request_paint();
        host.render_at(128, 96, 0.7)?;
        if mode == Mode::GpuCommands {
            assert_eq!(host.renderer.stats.surface_renders, 0);
        }
        native.set_visible(false)?;
        native.set_visible(true)?;
        host.render_at(256, 192, 0.8)?;
        assert!(native.last_error().is_none());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires Metal and the IOSurface fixture"]
fn iosurface() -> Result<()> {
    let path = std::env::var("SCRAPS_UI_IOSURFACE_TEST_PLUGIN")?;
    // SAFETY: this fixture is built from ffi/tests/iosurface.c.
    let native = unsafe {
        NativeSurface::load(
            &path,
            Config {
                mode: Mode::SharedTexture,
                ..Default::default()
            },
        )
    }?;
    let mut host = Embedded::offscreen(Theme::dark(), move |_| native.element().size_full())?;
    for i in 0..3 {
        let data = host.render_at(142, 93, i as f64 / 30.)?;
        assert_eq!(data[800..804], [37, i + 1, 211, 255]);
    }
    Ok(())
}

#[test]
#[ignore = "requires a trusted upstream test plugin and a WebGPU adapter"]
fn shared_texture_fallback() -> Result<()> {
    let path = std::env::var("SCRAPS_UI_TEST_PLUGIN")?;
    for gpu in [true, false] {
        // SAFETY: only used with upstream's known plugin. Both paths explicitly
        // reject the fixture's dummy handle without ever dereferencing it.
        let surface = unsafe {
            NativeSurface::load(
                &path,
                Config {
                    mode: Mode::SharedTexture,
                    ..Default::default()
                },
            )
        }?;
        if gpu {
            surface.set_gpu_importer(Rc::new(|_, _| anyhow::bail!("unsupported EGL fixture")));
        } else {
            surface.set_importer(Rc::new(|_| anyhow::bail!("unsupported EGL fixture")));
        }
        let node = surface.clone();
        let mut app = Embedded::offscreen(Theme::dark(), move |_| node.element().size_full())?;
        let pixels = app.render_at(128, 96, 0.)?;
        let i = (128 * 2 + 3) * 4;
        assert_eq!(surface.mode(), Mode::Pixels);
        assert_eq!(pixels[i..i + 4], [64, 48, 0, 255]);
        app.runtime.request_paint();
        let next = app.render_at(128, 96, 0.1)?;
        assert_eq!(next[i + 1..i + 4], [48, 0, 255]);
    }
    Ok(())
}

#[test]
fn dma_buf_descriptor_rejects_short_rows_and_invalid_fences() {
    use scraps_ui::native::shared::*;
    let mut d = Descriptor {
        struct_size: size_of::<Descriptor>() as u32,
        api_version: BAMBOO_NATIVE_ABI_VERSION,
        kind: BAMBOO_NATIVE_TEXTURE_DMA_BUF,
        width: 200,
        height: 40,
        plane_count: 1,
        ..Default::default()
    };
    d.planes[0] = Plane {
        struct_size: size_of::<Plane>() as u32,
        fd: 1,
        stride: 799,
        ..Default::default()
    };
    assert!(validate(&d).is_err());
    d.planes[0].stride = 800;
    validate(&d).unwrap();
    d.pixel_format = BAMBOO_NATIVE_PIXEL_RGBA16_FLOAT;
    assert!(validate(&d).is_err());
    d.planes[0].stride = 1600;
    validate(&d).unwrap();
    d.fence.kind = BAMBOO_NATIVE_FENCE_SYNC_FD;
    assert!(validate(&d).is_err());
    d.fence.struct_size = size_of::<Fence>() as u32;
    d.fence.api_version = BAMBOO_NATIVE_ABI_VERSION;
    d.fence.fd = -1;
    assert!(validate(&d).is_err());
    d.fence.fd = 2;
    validate(&d).unwrap();
    d.planes[0].offset = u64::MAX;
    assert!(validate(&d).is_err());
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
#[test]
#[ignore = "requires /dev/udmabuf and a Vulkan adapter supporting DMA-BUF"]
fn vulkan_dma_buf() -> Result<()> {
    use scraps_ui::{Gpu, native::shared::*};
    use std::{
        fs::{File, OpenOptions},
        io::Write,
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
    };
    let gpu = Gpu::headless()?;
    assert!(supported(&gpu, BAMBOO_NATIVE_TEXTURE_DMA_BUF));
    let device = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/udmabuf")?;
    // The UDMABUF_CREATE ioctl exports a range of a sealed memfd. The first
    // page contains a 32 by 32 opaque texture with sixteen pixels of padding.
    let size = 65536;
    let fd = unsafe {
        libc::memfd_create(
            c"scraps_ui-test".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: memfd_create returned a unique descriptor.
    let mut file = unsafe { File::from_raw_fd(fd) };
    file.set_len(size)?;
    for y in 0..32u8 {
        file.write_all(&[31, y, 103, 255].repeat(32))?;
        file.write_all(&[0; 64])?;
    }
    let ok = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, libc::F_SEAL_SHRINK) };
    if ok < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    #[repr(C)]
    struct Create {
        memfd: u32,
        flags: u32,
        offset: u64,
        size: u64,
    }
    let create = Create {
        memfd: file.as_raw_fd() as u32,
        flags: 1,
        offset: 0,
        size,
    };
    // SAFETY: _IOW('u', 0x42, struct udmabuf_create) on aarch64 and x86_64.
    let fd = unsafe { libc::ioctl(device.as_raw_fd(), 0x40187542, &create) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let dma = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut d = Descriptor {
        struct_size: size_of::<Descriptor>() as u32,
        api_version: BAMBOO_NATIVE_ABI_VERSION,
        kind: BAMBOO_NATIVE_TEXTURE_DMA_BUF,
        width: 32,
        height: 32,
        plane_count: 1,
        drm_format: u32::from_le_bytes(*b"AB24"),
        premultiplied: 1,
        ..Default::default()
    };
    d.planes[0] = Plane {
        struct_size: size_of::<Plane>() as u32,
        fd: dma.as_raw_fd(),
        stride: 192,
        ..Default::default()
    };
    let target = gpu.target(32, 32)?;
    for _ in 0..2 {
        // SAFETY: this descriptor and the idle backing memory match the
        // exporter above. The producer retains its FD across both imports.
        unsafe { copy_to(&gpu, &d, &target) }?;
        let data = target.bytes(&gpu)?;
        for y in 0..32 {
            assert_eq!(
                data[y * 128..(y + 1) * 128],
                [31, y as u8, 103, 255].repeat(32),
                "row {y}"
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires an EGL device with GL_OES_EGL_image"]
fn egl_image_and_fence() -> Result<()> {
    use anyhow::Context;
    use glow::HasContext;
    use scraps_ui::{
        Gpu,
        native::shared::*,
        wgpu::{self as w, hal::api::Gles},
    };
    use std::ffi::c_void;
    type Ptr = *mut c_void;
    type ImageFn = unsafe extern "system" fn(Ptr, Ptr, u32, Ptr, *const i32) -> Ptr;
    type SyncFn = unsafe extern "system" fn(Ptr, u32, *const i32) -> Ptr;
    type Destroy = unsafe extern "system" fn(Ptr, Ptr) -> u32;
    let mut options = w::InstanceDescriptor::new_without_display_handle_from_env();
    options.backends = w::Backends::GL;
    let gpu = pollster::block_on(Gpu::request(w::Instance::new(options), None))?;
    let out = gpu.target(16, 16)?;
    let data = (0..16)
        .flat_map(|y| [30, 90, y * 12, 255].repeat(16))
        .collect::<Vec<_>>();
    // SAFETY: only the current EGL context owns this producer texture. Keep
    // the GL name, EGL image and fence alive until copy_to has completed.
    let (texture, image, sync) = unsafe {
        let device = gpu.device.as_hal::<Gles>().context("requires GLES")?;
        let egl = device.context();
        let display = egl.raw_display().context("display")?.as_ptr();
        let gl = egl.lock();
        let api = egl.egl_instance().context("no EGL")?;
        let create = std::mem::transmute::<extern "system" fn(), ImageFn>(
            api.get_proc_address("eglCreateImageKHR")
                .context("EGL_KHR_image_base")?,
        );
        let fence = std::mem::transmute::<extern "system" fn(), SyncFn>(
            api.get_proc_address("eglCreateSyncKHR")
                .context("EGL_KHR_fence_sync")?,
        );
        let texture = gl.create_texture().map_err(anyhow::Error::msg)?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            16,
            16,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&data)),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        assert_eq!(gl.get_error(), glow::NO_ERROR);
        let attrs = [0x30D2, 1, 0x3038]; // EGL_IMAGE_PRESERVED_KHR, TRUE, NONE
        let image = create(
            display,
            egl.raw_context(),
            0x30B1,
            texture.0.get() as usize as Ptr,
            attrs.as_ptr(),
        );
        assert!(!image.is_null());
        let sync = fence(display, 0x30F9, [0x3038].as_ptr());
        assert!(!sync.is_null());
        gl.flush();
        (texture, image, sync)
    };
    let d = Descriptor {
        struct_size: size_of::<Descriptor>() as u32,
        api_version: BAMBOO_NATIVE_ABI_VERSION,
        kind: BAMBOO_NATIVE_TEXTURE_EGL_IMAGE,
        width: 16,
        height: 16,
        native_handle: image,
        premultiplied: 1,
        fence: Fence {
            struct_size: size_of::<Fence>() as u32,
            api_version: BAMBOO_NATIVE_ABI_VERSION,
            kind: BAMBOO_NATIVE_FENCE_EGL_SYNC,
            handle: sync,
            ..Default::default()
        },
        ..Default::default()
    };
    let result = unsafe { copy_to(&gpu, &d, &out) };
    // SAFETY: release only this fixture's producer objects on the same device.
    unsafe {
        let device = gpu.device.as_hal::<Gles>().unwrap();
        let egl = device.context();
        let gl = egl.lock();
        let display = egl.raw_display().unwrap().as_ptr();
        for (method, obj) in [("eglDestroySyncKHR", sync), ("eglDestroyImageKHR", image)] {
            let destroy = std::mem::transmute::<extern "system" fn(), Destroy>(
                egl.egl_instance()
                    .unwrap()
                    .get_proc_address(method)
                    .unwrap(),
            );
            assert_eq!(destroy(display, obj), 1);
        }
        gl.delete_texture(texture);
    }
    result?;
    let pixels = out.bytes(&gpu)?;
    for y in 0..16 {
        assert_eq!(
            &pixels[y * 64..(y + 1) * 64],
            &data[y * 64..(y + 1) * 64],
            "row {y}"
        );
    }
    Ok(())
}

#[cfg(windows)]
#[test]
#[ignore = "requires D3D12, set WGPU_BACKEND=dx12"]
fn dxgi_texture_and_fence() -> Result<()> {
    use anyhow::Context;
    use scraps_ui::{
        Gpu,
        native::shared::*,
        wgpu::{self as w, hal::api::Dx12},
    };
    use std::{
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        time::Duration,
    };
    use windows::Win32::{
        Foundation::GENERIC_ALL,
        Graphics::{Direct3D12::*, Dxgi::Common::*},
    };

    let gpu = Gpu::headless()?;
    assert!(supported(&gpu, BAMBOO_NATIVE_TEXTURE_DXGI_SHARED_HANDLE));
    eprintln!("Testing DXGI sharing on {}", gpu.adapter.get_info().name);
    let size = w::Extent3d {
        width: 32,
        height: 32,
        depth_or_array_layers: 1,
    };
    let format = w::TextureFormat::Rgba8Unorm;
    let desc = w::TextureDescriptor {
        label: Some("DXGI producer"),
        size,
        format,
        dimension: w::TextureDimension::D2,
        mip_level_count: 1,
        sample_count: 1,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    };
    // SAFETY: the native object belongs to this device and matches desc. Both
    // NT handles are new references and are owned for the entire producer lease.
    let (raw, resource_handle, fence, fence_handle) = unsafe {
        let hal = gpu.device.as_hal::<Dx12>().context("expected D3D12")?;
        let device = hal.raw_device();
        let mut resource = None::<ID3D12Resource>;
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                CreationNodeMask: 1,
                VisibleNodeMask: 1,
                ..Default::default()
            },
            D3D12_HEAP_FLAG_SHARED,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                Width: u64::from(size.width),
                Height: size.height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut resource,
        )?;
        let resource = resource.context("no shared resource")?;
        let handle = device.CreateSharedHandle(&resource, None, GENERIC_ALL.0, None)?;
        let resource_handle = OwnedHandle::from_raw_handle(handle.0);
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_SHARED)?;
        let handle = device.CreateSharedHandle(&fence, None, GENERIC_ALL.0, None)?;
        let fence_handle = OwnedHandle::from_raw_handle(handle.0);
        let raw =
            w::hal::dx12::Device::texture_from_raw(resource, format, desc.dimension, size, 1, 1);
        (raw, resource_handle, fence, fence_handle)
    };
    // SAFETY: COMMON is the same D3D12 state as PRESENT. The producer writes
    // every pixel before use. No importer is active during writes.
    let producer = unsafe {
        gpu.device
            .create_texture_from_hal::<Dx12>(raw, &desc, w::TextureUses::PRESENT)
    };
    let target = gpu.target(size.width, size.height)?;
    for frame in 1..=2u8 {
        let bytes = [37, frame, 211, 255].repeat((size.width * size.height) as usize);
        gpu.queue.write_texture(
            producer.as_image_copy(),
            &bytes,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * size.width),
                rows_per_image: Some(size.height),
            },
            size,
        );
        let mut encoder = gpu.encoder();
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(w::TextureTransition {
                texture: &producer,
                selector: None,
                state: w::TextureUses::PRESENT,
            }),
        );
        let index = gpu.queue.submit([encoder.finish()]);
        gpu.device.poll(w::PollType::Wait {
            submission_index: Some(index),
            timeout: Some(Duration::from_secs(30)),
        })?;

        let mut d = Descriptor {
            struct_size: size_of::<Descriptor>() as u32,
            api_version: BAMBOO_NATIVE_ABI_VERSION,
            kind: BAMBOO_NATIVE_TEXTURE_DXGI_SHARED_HANDLE,
            pixel_format: BAMBOO_NATIVE_PIXEL_RGBA8_UNORM,
            width: size.width,
            height: size.height,
            native_handle: resource_handle.as_raw_handle(),
            premultiplied: 1,
            ..Default::default()
        };
        // Check an idle producer first, then reuse the same resource with
        // an explicit fence whose completion is signaled by another thread.
        let signal = if frame == 2 {
            d.fence = Fence {
                struct_size: size_of::<Fence>() as u32,
                api_version: BAMBOO_NATIVE_ABI_VERSION,
                kind: BAMBOO_NATIVE_FENCE_DXGI_SHARED_HANDLE,
                handle: fence_handle.as_raw_handle(),
                value: 1,
                ..Default::default()
            };
            let ready = fence.clone();
            Some(std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                // SAFETY: the prior queue submission has completed.
                unsafe { ready.Signal(1) }
            }))
        } else {
            None
        };
        // SAFETY: both handles and the producer outlive this synchronous copy.
        // The resource is in COMMON and stays idle until the copy completes.
        let result = unsafe { copy_to(&gpu, &d, &target) };
        if let Some(signal) = signal {
            signal.join().expect("fence worker")?;
        }
        result?;
        assert_eq!(target.bytes(&gpu)?, bytes);
    }
    Ok(())
}
