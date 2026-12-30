use scraps_ui::{
    Canvas, Color, Gpu, Rect, Renderer, Result, TextSystem,
    gpu::{GpuLimits, GpuOptions, Pipeline},
    wgpu,
};
const STANDARD: &str = r#"
@vertex fn vs_main(@builtin(vertex_index) i:u32)->@builtin(position) vec4f {
    let triangle=array<vec2f,3>(vec2f(-1.,-1.),vec2f(3.,-1.),vec2f(-1.,3.));
    return vec4f(triangle[i],0.,1.);
}
@fragment fn fs_main()->@location(0) vec4f{return vec4f(1.,0.,0.,1.);}
"#;

#[test]
#[ignore = "requires WebGPU"]
fn pipeline_diagnostics_fifo_and_driver_cache() -> Result<()> {
    let limits = GpuLimits::parse(r#"{"pipeline_cache_entries":2,"max_shader_diagnostics":1}"#)?;
    let gpu = Gpu::headless_with(GpuOptions {
        limits,
        ..Default::default()
    })?;
    let invalid = "@fragment fn broken() -> @location(0) vec4f {return !!?;}";
    let diagnostics = gpu.shader_diagnostics("bad", invalid);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].message_type,
        wgpu::CompilationMessageType::Error
    );
    assert!(gpu.shader_diagnostics("ok", STANDARD).is_empty());
    let p = Pipeline::new("invalid", invalid);
    for _ in 0..3 {
        let err = gpu.pipeline(&p).unwrap_err();
        assert!(err.to_string().contains("invalid"));
    }
    let stats = gpu.pipeline_stats();
    assert_eq!(
        (stats.entries, stats.hits, stats.misses, stats.failures),
        (1, 2, 1, 1)
    );
    let mut p = Pipeline::new("demo", STANDARD);
    let first = gpu.pipeline(&p)?;
    assert_eq!(first, gpu.pipeline(&p)?);
    p.blend = Some(wgpu::BlendState::ALPHA_BLENDING);
    let second = gpu.pipeline(&p)?;
    assert_ne!(first, second);
    assert_eq!(gpu.pipeline_stats().evictions, 1);
    assert_eq!(gpu.pipeline_count(), 2);
    p.blend = None;
    assert_eq!(gpu.pipeline(&p)?, first);
    gpu.clear_pipelines();
    assert_eq!(gpu.pipeline_stats(), Default::default());
    let dir = tempfile::tempdir()?;
    // SAFETY: the private directory starts empty and is populated only by this test.
    assert!(!unsafe { gpu.restore_driver_cache(dir.path()) }?);
    let wrote = gpu.save_driver_cache(dir.path())?;
    assert_eq!(wrote, gpu.driver_cache_key().is_some());
    assert_eq!(wrote, unsafe { gpu.restore_driver_cache(dir.path()) }?);
    Ok(())
}

#[test]
#[ignore = "requires WebGPU"]
fn gpu_resource_budgets_are_enforced() -> Result<()> {
    let limits = GpuLimits {
        max_offscreen_dimension: 1100,
        max_storage_buffer_binding_size: 4096,
        ..Default::default()
    };
    let gpu = Gpu::headless_with(GpuOptions {
        limits,
        ..Default::default()
    })?;
    assert!(gpu.target(1101, 10).is_err());
    let target = gpu.target(13, 25)?;
    let mut r = Renderer::new(gpu)?;
    let mut list = Canvas::new();
    let mut text = TextSystem::new(false);
    for _ in 0..100 {
        list.rect(Rect::size(10., 10.), 0., Color::WHITE);
    }
    assert!(
        r.render(&list, &mut text, &target, 1., 0., Color::BLACK)
            .is_err()
    );
    list.clear();
    list.rect(Rect::size(8., 8.), 0., Color::WHITE);
    assert_eq!(
        r.render(&list, &mut text, &target, 1., 1., Color::BLACK)?
            .instances,
        1
    );
    Ok(())
}

#[test]
#[ignore = "requires WebGPU"]
fn adapter_name_can_be_selected_without_panics() -> Result<()> {
    let host = Gpu::headless()?;
    let name = host.adapter.get_info().name;
    let actual = Gpu::headless_with(GpuOptions {
        adapter_name: Some(name.to_uppercase()),
        ..Default::default()
    })?;
    assert_eq!(actual.adapter.get_info().name, name);
    assert!(
        Gpu::headless_with(GpuOptions {
            adapter_name: Some("no_such_adapter_1032".into()),
            ..Default::default()
        })
        .is_err()
    );
    Ok(())
}
