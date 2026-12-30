use super::*;
const GPU_ERROR: u32 = BAMBOO_NATIVE_ERROR_GPU;
pub(super) unsafe extern "C" fn create_buffer(p: Host, size: u64, usage: u32, label: Label) -> u64 {
    call(p, 0, |b| {
        ensure!(
            size > 0 && size <= b.gpu.device.limits().max_buffer_size && usage < 64 && usage != 0,
            "invalid GPU buffer"
        );
        use w::BufferUsages as U;
        let mut flags = U::empty();
        for (i, flag) in [
            U::VERTEX,
            U::INDEX,
            U::UNIFORM,
            U::STORAGE,
            U::COPY_SRC,
            U::COPY_DST,
        ]
        .into_iter()
        .enumerate()
        {
            if usage & (1 << i) != 0 {
                flags |= flag;
            }
        }
        b.gpu.check_buffer_size(size, flags)?;
        let label = unsafe { string(label) };
        let buffer = b.gpu.validated(&label, || {
            b.gpu.device.create_buffer(&w::BufferDescriptor {
                label: Some(&label),
                size,
                usage: flags,
                mapped_at_creation: false,
            })
        })?;
        b.insert(Resource::Buffer(buffer))
    })
}
pub(super) unsafe extern "C" fn write_buffer(
    p: Host,
    id: u64,
    offset: u64,
    bytes: *const c_void,
    len: u64,
) -> u32 {
    call(p, GPU_ERROR, |b| {
        let buffer = b.buffer(id)?;
        ensure!(
            buffer.usage().contains(w::BufferUsages::COPY_DST)
                && offset.is_multiple_of(4)
                && len.is_multiple_of(4)
                && offset <= buffer.size()
                && len <= buffer.size() - offset,
            "invalid buffer write"
        );
        let data = unsafe { array(bytes.cast::<u8>(), len, buffer.size()) }?;
        if !data.is_empty() {
            b.gpu.queue.write_buffer(buffer, offset, data);
        }
        Ok(BAMBOO_NATIVE_OK)
    })
}
pub(super) unsafe extern "C" fn create_texture(
    p: Host,
    width: u32,
    height: u32,
    fmt: u32,
    usage: u32,
    label: Label,
) -> u64 {
    call(p, 0, |b| {
        let max = b
            .gpu
            .device
            .limits()
            .max_texture_dimension_2d
            .min(BAMBOO_NATIVE_MAX_SURFACE_DIMENSION)
            .min(b.gpu.limits().max_texture_dimension);
        ensure!(
            width > 0 && height > 0 && width.max(height) <= max && usage != 0 && usage < 32,
            "invalid GPU texture"
        );
        use w::TextureUsages as U;
        let mut flags = U::empty();
        for (i, flag) in [
            U::RENDER_ATTACHMENT,
            U::TEXTURE_BINDING,
            U::COPY_SRC,
            U::COPY_DST,
            U::STORAGE_BINDING,
        ]
        .into_iter()
        .enumerate()
        {
            if usage & (1 << i) != 0 {
                flags |= flag;
            }
        }
        let label = unsafe { string(label) };
        let format = format(fmt)?;
        let tex = b.gpu.validated(&label, || {
            b.gpu.device.create_texture(&w::TextureDescriptor {
                label: Some(&label),
                size: w::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format,
                usage: flags,
                view_formats: &[],
            })
        })?;
        b.insert(Resource::Texture(tex))
    })
}
pub(super) unsafe extern "C" fn write_texture(
    p: Host,
    id: u64,
    data: *const c_void,
    bytes: u64,
    pitch: u32,
    width: u32,
    height: u32,
) -> u32 {
    call(p, GPU_ERROR, |b| {
        let tex = b.texture(id)?;
        ensure!(
            !tex.format().is_depth_stencil_format()
                && tex.usage().contains(w::TextureUsages::COPY_DST),
            "texture does not accept writes"
        );
        ensure!(
            width > 0 && height > 0 && width <= tex.width() && height <= tex.height(),
            "bad texture write dimensions"
        );
        let stride = tex
            .format()
            .block_copy_size(None)
            .context("unsupported texture format")?;
        let need = u64::from(pitch) * u64::from(height - 1) + u64::from(width * stride);
        ensure!(
            pitch >= stride * width && bytes >= need,
            "short texture upload"
        );
        let pixels = unsafe { array(data.cast::<u8>(), need, 1 << 30) }?;
        b.gpu.validated("native texture upload", || {
            b.gpu.queue.write_texture(
                tex.as_image_copy(),
                pixels,
                w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: Some(height),
                },
                w::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            )
        })?;
        Ok(BAMBOO_NATIVE_OK)
    })
}
pub(super) unsafe extern "C" fn create_view(p: Host, id: u64) -> u64 {
    call(p, 0, |b| {
        let view = b.texture(id)?.create_view(&Default::default());
        b.insert(Resource::View(view))
    })
}
pub(super) unsafe extern "C" fn create_sampler(p: Host, min: u32, mag: u32, u: u32, v: u32) -> u64 {
    call(p, 0, |b| {
        let filter = |n| match n {
            0 => Ok(w::FilterMode::Nearest),
            1 => Ok(w::FilterMode::Linear),
            _ => bail!("invalid filter"),
        };
        let address = |n| match n {
            0 => Ok(w::AddressMode::ClampToEdge),
            1 => Ok(w::AddressMode::Repeat),
            2 => Ok(w::AddressMode::MirrorRepeat),
            _ => bail!("invalid wrap mode"),
        };
        let sampler = b.gpu.device.create_sampler(&w::SamplerDescriptor {
            min_filter: filter(min)?,
            mag_filter: filter(mag)?,
            address_mode_u: address(u)?,
            address_mode_v: address(v)?,
            ..Default::default()
        });
        b.insert(Resource::Sampler(sampler))
    })
}
pub(super) unsafe extern "C" fn compile_shader(
    p: Host,
    source: Label,
    label: Label,
    out: *mut c_char,
    n: usize,
) -> u64 {
    let id = call(p, 0, |b| {
        let label = unsafe { string(label) };
        let source = unsafe { string(source) };
        ensure!(!source.is_empty(), "missing WGSL source");
        let shader = b.gpu.shader(&label, &source)?;
        b.insert(Resource::Shader(shader))
    });
    unsafe { diagnostics(p, out, n, id != 0) };
    id
}
pub(super) unsafe extern "C" fn create_layout(
    p: Host,
    entries: *const LayoutEntry,
    count: u32,
    label: Label,
) -> u64 {
    call(p, 0, |b| {
        let label = unsafe { string(label) };
        let entries = unsafe { array(entries, count.into(), 1024) }?;
        let mut dynamic = 0;
        let entries = entries
            .iter()
            .map(|e| {
                ensure!(e.struct_size >= size::<LayoutEntry>(), "short layout entry");
                let visibility =
                    w::ShaderStages::from_bits(e.visibility).context("invalid stage mask")?;
                let ty = match e.kind {
                    0 | 1 => {
                        let ty = if e.kind == 0 {
                            w::BufferBindingType::Uniform
                        } else {
                            w::BufferBindingType::Storage {
                                read_only: e.storage_read_only != 0,
                            }
                        };
                        if e.dynamic_offset != 0 {
                            dynamic += 1;
                        }
                        w::BindingType::Buffer {
                            ty,
                            has_dynamic_offset: e.dynamic_offset != 0,
                            min_binding_size: w::BufferSize::new(e.min_binding_size),
                        }
                    }
                    2 => crate::gpu::TEXTURE,
                    3 => crate::gpu::SAMPLER,
                    _ => bail!("unsupported binding kind"),
                };
                Ok(w::BindGroupLayoutEntry {
                    binding: e.binding,
                    visibility,
                    ty,
                    count: None,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let layout = b.gpu.validated(&label, || {
            b.gpu
                .device
                .create_bind_group_layout(&w::BindGroupLayoutDescriptor {
                    label: Some(&label),
                    entries: &entries,
                })
        })?;
        b.insert(Resource::Layout(layout, dynamic))
    })
}
pub(super) unsafe extern "C" fn create_group(
    p: Host,
    id: u64,
    entries: *const GroupEntry,
    count: u32,
    label: Label,
) -> u64 {
    call(p, 0, |b| {
        let label = unsafe { string(label) };
        let Resource::Layout(layout, dynamic) = b.get(id)? else {
            bail!("expected layout")
        };
        let entries = unsafe { array(entries, count.into(), 1024) }?;
        let entries = entries
            .iter()
            .map(|e| {
                ensure!(e.struct_size >= size::<GroupEntry>(), "short group entry");
                use w::BindingResource as R;
                let resource = match (e.kind, b.get(e.resource)?) {
                    (0 | 1, Resource::Buffer(buffer)) => R::Buffer(w::BufferBinding {
                        buffer,
                        offset: e.offset,
                        size: w::BufferSize::new(e.size),
                    }),
                    (2, Resource::View(view)) => R::TextureView(view),
                    (3, Resource::Sampler(sampler)) => R::Sampler(sampler),
                    _ => bail!("binding type mismatch"),
                };
                Ok(w::BindGroupEntry {
                    binding: e.binding,
                    resource,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let group = b.gpu.validated(&label, || {
            b.gpu.device.create_bind_group(&w::BindGroupDescriptor {
                label: Some(&label),
                layout,
                entries: &entries,
            })
        })?;
        b.insert(Resource::Group(group, *dynamic))
    })
}

pub(super) unsafe extern "C" fn create_pipeline(
    p: Host,
    desc: *const PipelineDesc,
    out: *mut c_char,
    n: usize,
) -> u64 {
    let id = call(p, 0, |b| {
        ensure!(
            !desc.is_null() && unsafe { ptr::read(desc.cast::<u32>()) } >= size::<PipelineDesc>(),
            "short GPU pipeline descriptor"
        );
        let d = unsafe { &*desc };
        ensure!(
            d.api_version == VERSION
                && d.layout_count as usize <= d.layouts.len()
                && d.layout_count <= b.gpu.limits().max_bind_groups,
            "invalid GPU pipeline descriptor"
        );
        let Resource::Shader(module) = b.get(d.shader)? else {
            bail!("expected shader")
        };
        let label = unsafe { string(d.label) };
        let vs = unsafe { string(d.vertex_entry) };
        let fs = unsafe { string(d.fragment_entry) };
        let layouts = d.layouts[..d.layout_count as usize]
            .iter()
            .map(|&handle| {
                if let Resource::Layout(layout, _) = b.get(handle)? {
                    Ok(Some(layout))
                } else {
                    bail!("invalid pipeline layout")
                }
            })
            .collect::<Result<Vec<_>>>()?;
        let attributes =
            unsafe { array(d.vertex_attributes, d.vertex_attribute_count.into(), 256) }?;
        let attributes = attributes
            .iter()
            .map(|v| {
                ensure!(
                    v.struct_size >= size::<bamboo_native_gpu_vertex_attribute>(),
                    "short vertex attribute"
                );
                use w::VertexFormat::*;
                let format = match v.format {
                    0 => Float32,
                    1 => Float32x2,
                    2 => Float32x3,
                    3 => Float32x4,
                    4 => Uint32,
                    _ => bail!("invalid vertex format"),
                };
                Ok(w::VertexAttribute {
                    format,
                    offset: v.offset,
                    shader_location: v.shader_location,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let buffers = if attributes.is_empty() {
            vec![]
        } else {
            vec![Some(w::VertexBufferLayout {
                array_stride: d.vertex_stride,
                attributes: &attributes,
                step_mode: w::VertexStepMode::Vertex,
            })]
        };
        let topology = match d.topology {
            0 => w::PrimitiveTopology::TriangleList,
            1 => w::PrimitiveTopology::LineList,
            2 => w::PrimitiveTopology::PointList,
            _ => bail!("invalid topology"),
        };
        let cull_mode = match d.cull_mode {
            0 => None,
            1 => Some(w::Face::Front),
            2 => Some(w::Face::Back),
            _ => bail!("invalid cull mode"),
        };
        let blend = match d.blend {
            0 => None,
            1 => Some(w::BlendState::ALPHA_BLENDING),
            2 => Some(w::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            3 => {
                let add = w::BlendComponent {
                    src_factor: w::BlendFactor::One,
                    dst_factor: w::BlendFactor::One,
                    operation: w::BlendOperation::Add,
                };
                Some(w::BlendState {
                    color: add,
                    alpha: add,
                })
            }
            _ => bail!("invalid blend mode"),
        };
        let color = format(d.color_format)?;
        let depth_stencil = if d.depth_enabled != 0 {
            use w::CompareFunction::*;
            let depth_compare = *[Never, Less, Equal, LessEqual, Greater, GreaterEqual, Always]
                .get(d.depth_compare as usize)
                .context("invalid depth comparison")?;
            let depth = format(d.depth_format)?;
            ensure!(depth.is_depth_stencil_format(), "expected depth texture");
            Some(w::DepthStencilState {
                format: depth,
                depth_compare: Some(depth_compare),
                depth_write_enabled: Some(d.depth_write != 0),
                stencil: Default::default(),
                bias: Default::default(),
            })
        } else {
            None
        };
        let depth_format = depth_stencil.as_ref().map(|v| v.format);
        let pipeline = b.gpu.validated(&label, || {
            let layout = b
                .gpu
                .device
                .create_pipeline_layout(&w::PipelineLayoutDescriptor {
                    label: Some(&label),
                    bind_group_layouts: &layouts,
                    immediate_size: 0,
                });
            b.gpu
                .device
                .create_render_pipeline(&w::RenderPipelineDescriptor {
                    label: Some(&label),
                    layout: Some(&layout),
                    vertex: w::VertexState {
                        module,
                        entry_point: Some(if vs.is_empty() { "vs_main" } else { &vs }),
                        compilation_options: Default::default(),
                        buffers: &buffers,
                    },
                    fragment: Some(w::FragmentState {
                        module,
                        entry_point: Some(if fs.is_empty() { "fs_main" } else { &fs }),
                        compilation_options: Default::default(),
                        targets: &[Some(w::ColorTargetState {
                            format: color,
                            blend,
                            write_mask: w::ColorWrites::ALL,
                        })],
                    }),
                    primitive: w::PrimitiveState {
                        topology,
                        cull_mode,
                        ..Default::default()
                    },
                    depth_stencil,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
        })?;
        b.insert(Resource::Pipeline(pipeline, depth_format))
    });
    unsafe { diagnostics(p, out, n, id != 0) };
    id
}
