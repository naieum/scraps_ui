// Copyright 2026 BamboUI Contributors
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
//
// SPDX-License-Identifier: Apache-2.0

#ifndef BAMBOO_NATIVE_SURFACE_C_H
#define BAMBOO_NATIVE_SURFACE_C_H

/*
 * BamboUI Native Surface C ABI (version 1).
 *
 * A native plugin is an ordinary shared library exporting one C symbol:
 *
 *   BAMBOO_NATIVE_PLUGIN_EXPORT bamboo_native_result
 *   bamboo_native_plugin_query(uint32_t host_abi_version,
 *                              bamboo_native_plugin_metadata* out);
 *
 * out->api then points to a static, plugin-owned bamboo_native_plugin_api
 * table. No C++ classes, vtables, std::function or STL types cross this
 * boundary. Everything exchanged is POD with struct_size/api_version fields.
 *
 * Error buffer convention: every host call that can fail passes char* error,
 * size_t error_capacity (usually BAMBOO_NATIVE_ERROR_CAPACITY). The callee
 * writes a NUL-terminated UTF-8 message (empty on success) and never writes
 * past error_capacity. The host zeroes the buffer before every call and
 * treats a missing NUL as truncated.
 *
 * Threading: create/destroy/paint/resize/set_* and input callbacks and
 * render_gpu are called serially on the UI/render thread of one surface
 * instance. host->wake()/invalidate() may be called from any plugin thread;
 * the host invokes the repaint callback set by NativeSurface synchronously on
 * the calling thread, so an app that drives the plugin from worker threads
 * must provide a thread-safe callback (post to its UI loop or use paint_hz).
 * The plugin must not block the UI thread for long inside paint()/render_gpu().
 *
 * Ownership: buffers pointed to by a returned frame (pixels, primitives,
 * strings, points) remain valid until the host calls api->release_frame with
 * that frame's frame_id. The host copies PIXELS and converts PRIMITIVES during
 * prepare so retained-cache reuploads never rely on released plugin memory;
 * release_frame is still the lifetime boundary and runs from frame_complete.
 * Native plugins are trusted native code loaded into the host process; the
 * host still validates all dimensions, counts, strides and descriptors to
 * turn plugin mistakes into errors instead of out-of-bounds reads.
 */

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32)
#  define BAMBOO_NATIVE_PLUGIN_EXPORT __declspec(dllexport)
#else
#  if defined(__GNUC__) || defined(__clang__)
#    define BAMBOO_NATIVE_PLUGIN_EXPORT __attribute__((visibility("default")))
#  else
#    define BAMBOO_NATIVE_PLUGIN_EXPORT
#  endif
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define BAMBOO_NATIVE_ABI_VERSION 1u
#define BAMBOO_NATIVE_ERROR_CAPACITY 512u
#define BAMBOO_NATIVE_MAX_DMABUF_PLANES 4u
#define BAMBOO_NATIVE_MAX_BIND_GROUP_LAYOUTS 8u
#define BAMBOO_NATIVE_PLUGIN_QUERY_SYMBOL "bamboo_native_plugin_query"
#define BAMBOO_NATIVE_MAX_PRIMITIVES 65536u
#define BAMBOO_NATIVE_MAX_POINTS_PER_PRIMITIVE 65536u
#define BAMBOO_NATIVE_MAX_TEXT_BYTES (1024u * 1024u)
#define BAMBOO_NATIVE_MAX_SURFACE_DIMENSION 16384u

typedef enum bamboo_native_result {
    BAMBOO_NATIVE_OK = 0,
    BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT = 1,
    BAMBOO_NATIVE_ERROR_UNSUPPORTED = 2,
    BAMBOO_NATIVE_ERROR_ABI_MISMATCH = 3,
    BAMBOO_NATIVE_ERROR_PLUGIN = 4,
    BAMBOO_NATIVE_ERROR_GPU = 5,
    BAMBOO_NATIVE_ERROR_BUSY = 6,
    BAMBOO_NATIVE_ERROR_INVALID_STATE = 7,
    BAMBOO_NATIVE_ERROR_INTERNAL = 8
} bamboo_native_result;

/* Mode bits used in metadata.supported_modes and requested_mode. A frame
 * returns exactly one of these bits as its kind. */
typedef enum bamboo_native_mode {
    BAMBOO_NATIVE_MODE_NONE = 0u,
    BAMBOO_NATIVE_MODE_PIXELS = 1u << 0,
    BAMBOO_NATIVE_MODE_SHARED_TEXTURE = 1u << 1,
    BAMBOO_NATIVE_MODE_PRIMITIVES = 1u << 2,
    BAMBOO_NATIVE_MODE_GPU_COMMANDS = 1u << 3
} bamboo_native_mode;

typedef enum bamboo_native_pixel_format {
    BAMBOO_NATIVE_PIXEL_RGBA8_UNORM = 0,
    BAMBOO_NATIVE_PIXEL_BGRA8_UNORM = 1,
    BAMBOO_NATIVE_PIXEL_RGBA16_FLOAT = 2
} bamboo_native_pixel_format;

typedef enum bamboo_native_texture_kind {
    BAMBOO_NATIVE_TEXTURE_NONE = 0,
    BAMBOO_NATIVE_TEXTURE_DMA_BUF = 1,
    BAMBOO_NATIVE_TEXTURE_EGL_IMAGE = 2,
    BAMBOO_NATIVE_TEXTURE_DXGI_SHARED_HANDLE = 3,
    BAMBOO_NATIVE_TEXTURE_D3D11_TEXTURE2D = 4,
    BAMBOO_NATIVE_TEXTURE_IOSURFACE = 5
} bamboo_native_texture_kind;

typedef enum bamboo_native_fence_kind {
    BAMBOO_NATIVE_FENCE_NONE = 0,
    BAMBOO_NATIVE_FENCE_SYNC_FD = 1,
    BAMBOO_NATIVE_FENCE_DXGI_SHARED_HANDLE = 2,
    BAMBOO_NATIVE_FENCE_MTL_SHARED_EVENT = 3,
    BAMBOO_NATIVE_FENCE_EGL_SYNC = 4
} bamboo_native_fence_kind;

/* Capability bit helper: (1u << kind) for texture/fence kinds. */
#define BAMBOO_NATIVE_TEXTURE_KIND_BIT(kind) (1u << (uint32_t)(kind))
#define BAMBOO_NATIVE_FENCE_KIND_BIT(kind) (1u << (uint32_t)(kind))

typedef enum bamboo_native_log_level {
    BAMBOO_NATIVE_LOG_DEBUG = 0,
    BAMBOO_NATIVE_LOG_INFO = 1,
    BAMBOO_NATIVE_LOG_WARN = 2,
    BAMBOO_NATIVE_LOG_ERROR = 3
} bamboo_native_log_level;

/* Plugin capability flags. */
typedef enum bamboo_native_plugin_flags {
    BAMBOO_NATIVE_PLUGIN_FLAG_NONE = 0u,
    BAMBOO_NATIVE_PLUGIN_FLAG_PREMULTIPLIED = 1u << 0,
    BAMBOO_NATIVE_PLUGIN_FLAG_ANIMATED = 1u << 1
} bamboo_native_plugin_flags;

/* ── Shared texture descriptors (POD) ─────────────────────────────────────── */

typedef struct bamboo_native_dmabuf_plane {
    uint32_t struct_size;
    int32_t fd;
    uint64_t offset;
    uint32_t stride;
    uint32_t reserved;
} bamboo_native_dmabuf_plane;

typedef struct bamboo_native_shared_fence {
    uint32_t struct_size;
    uint32_t api_version;
    uint32_t kind; /* bamboo_native_fence_kind */
    int32_t fd;    /* SyncFD; ownership transfers to Dawn when imported */
    void* handle;  /* DXGI handle / MTLSharedEvent / EGLSync */
    uint64_t value; /* MTLSharedEvent signaled value */
} bamboo_native_shared_fence;

typedef struct bamboo_native_shared_texture_desc {
    uint32_t struct_size;
    uint32_t api_version;
    uint32_t kind;         /* bamboo_native_texture_kind */
    uint32_t pixel_format; /* bamboo_native_pixel_format */
    uint32_t width;
    uint32_t height;
    uint32_t premultiplied;
    uint32_t drm_format;   /* DRM fourcc for DMA-BUF (e.g. 0x34324241 RGBA8) */
    uint64_t drm_modifier; /* DRM modifier; 0 = LINEAR */
    uint32_t plane_count;
    uint32_t reserved;
    bamboo_native_dmabuf_plane planes[BAMBOO_NATIVE_MAX_DMABUF_PLANES];
    void* native_handle; /* EGLImage / DXGI shared handle / ID3D11Texture2D* / IOSurfaceRef */
    uint32_t use_keyed_mutex;
    uint32_t fence_handle_reserved;
    bamboo_native_shared_fence fence;
} bamboo_native_shared_texture_desc;

/* ── Vector primitives (POD) ──────────────────────────────────────────────── */

typedef struct bamboo_native_color {
    float r;
    float g;
    float b;
    float a;
} bamboo_native_color;

typedef struct bamboo_native_point {
    float x;
    float y;
} bamboo_native_point;

typedef enum bamboo_native_primitive_kind {
    BAMBOO_NATIVE_PRIMITIVE_RECT = 0,
    BAMBOO_NATIVE_PRIMITIVE_ROUND_RECT = 1,
    BAMBOO_NATIVE_PRIMITIVE_ELLIPSE = 2,
    BAMBOO_NATIVE_PRIMITIVE_LINE = 3,
    BAMBOO_NATIVE_PRIMITIVE_POLYGON = 4,
    BAMBOO_NATIVE_PRIMITIVE_POLYLINE = 5,
    BAMBOO_NATIVE_PRIMITIVE_TEXT = 6
} bamboo_native_primitive_kind;

typedef enum bamboo_native_text_align {
    BAMBOO_NATIVE_TEXT_ALIGN_LEFT = 0,
    BAMBOO_NATIVE_TEXT_ALIGN_CENTER = 1,
    BAMBOO_NATIVE_TEXT_ALIGN_RIGHT = 2
} bamboo_native_text_align;

/* Coordinates are node-local logical pixels. Colors are straight RGBA in
 * 0..1. Rect/round_rect use x,y,w,h (+radius). Ellipse uses cx,cy,rx,ry.
 * Line uses x0,y0,x1,y1. Polygon/polyline use points[point_count] (closed is
 * honored for polyline; polygon is always closed). Text uses text[text_length]
 * UTF-8, x,y is the baseline, font_size, bold and text_align. Every primitive
 * may carry a fill and/or stroke paint, opacity, and an optional clip rect. */
typedef struct bamboo_native_primitive {
    uint32_t struct_size;
    uint32_t kind; /* bamboo_native_primitive_kind */
    bamboo_native_color fill;
    bamboo_native_color stroke;
    uint32_t has_fill;
    uint32_t has_stroke;
    float stroke_width;
    float opacity;
    uint32_t has_clip;
    float clip_x;
    float clip_y;
    float clip_w;
    float clip_h;
    float x;
    float y;
    float w;
    float h;
    float radius;
    float cx;
    float cy;
    float rx;
    float ry;
    float x0;
    float y0;
    float x1;
    float y1;
    const bamboo_native_point* points;
    uint32_t point_count;
    uint32_t closed;
    const char* text;
    uint32_t text_length;
    uint32_t text_align; /* bamboo_native_text_align */
    float font_size;
    uint32_t bold;
    uint32_t reserved;
} bamboo_native_primitive;

/* ── Frame request / result ───────────────────────────────────────────────── */

typedef struct bamboo_native_frame_request {
    uint32_t struct_size;
    uint32_t api_version;
    uint32_t width;         /* logical width in px */
    uint32_t height;        /* logical height in px */
    uint32_t pixel_width;   /* suggested pixel width = round(width * scale) */
    uint32_t pixel_height;  /* suggested pixel height = round(height * scale) */
    float scale;
    uint32_t visible;
    uint32_t focused;
    uint32_t paused;
    uint32_t requested_mode; /* one bamboo_native_mode bit (host preference) */
    uint64_t invalidation_generation;
    uint64_t frame_sequence;
    double time_seconds;
} bamboo_native_frame_request;

typedef struct bamboo_native_frame {
    uint32_t struct_size;
    uint32_t api_version;
    uint32_t kind;  /* bamboo_native_mode bit, or NONE to keep prior frame */
    uint32_t flags;
    uint64_t frame_id; /* passed back to release_frame; 0 is allowed */
    uint32_t premultiplied;
    uint32_t pixel_format; /* bamboo_native_pixel_format */
    uint32_t pixel_width;
    uint32_t pixel_height;
    uint32_t bytes_per_row;
    uint32_t reserved;
    const uint8_t* pixels; /* PIXELS */
    bamboo_native_shared_texture_desc shared_texture; /* SHARED_TEXTURE */
    const bamboo_native_primitive* primitives; /* PRIMITIVES */
    uint32_t primitive_count;
    uint32_t primitives_reserved;
} bamboo_native_frame;

/* ── GPU command C ABI (GPU_COMMANDS) ─────────────────────────────────────── */

typedef uint64_t bamboo_native_gpu_buffer;
typedef uint64_t bamboo_native_gpu_texture;
typedef uint64_t bamboo_native_gpu_texture_view;
typedef uint64_t bamboo_native_gpu_sampler;
typedef uint64_t bamboo_native_gpu_shader;
typedef uint64_t bamboo_native_gpu_bind_group_layout;
typedef uint64_t bamboo_native_gpu_bind_group;
typedef uint64_t bamboo_native_gpu_pipeline;
typedef uint64_t bamboo_native_gpu_render_pass;

typedef enum bamboo_native_gpu_format {
    BAMBOO_NATIVE_GPU_FORMAT_RGBA8_UNORM = 0,
    BAMBOO_NATIVE_GPU_FORMAT_BGRA8_UNORM = 1,
    BAMBOO_NATIVE_GPU_FORMAT_RGBA16_FLOAT = 2,
    BAMBOO_NATIVE_GPU_FORMAT_DEPTH24_PLUS = 3,
    BAMBOO_NATIVE_GPU_FORMAT_DEPTH32_FLOAT = 4
} bamboo_native_gpu_format;

typedef enum bamboo_native_gpu_buffer_usage {
    BAMBOO_NATIVE_GPU_BUFFER_NONE = 0u,
    BAMBOO_NATIVE_GPU_BUFFER_VERTEX = 1u << 0,
    BAMBOO_NATIVE_GPU_BUFFER_INDEX = 1u << 1,
    BAMBOO_NATIVE_GPU_BUFFER_UNIFORM = 1u << 2,
    BAMBOO_NATIVE_GPU_BUFFER_STORAGE = 1u << 3,
    BAMBOO_NATIVE_GPU_BUFFER_COPY_SRC = 1u << 4,
    BAMBOO_NATIVE_GPU_BUFFER_COPY_DST = 1u << 5
} bamboo_native_gpu_buffer_usage;

typedef enum bamboo_native_gpu_texture_usage {
    BAMBOO_NATIVE_GPU_TEXTURE_NONE = 0u,
    BAMBOO_NATIVE_GPU_TEXTURE_RENDER_ATTACHMENT = 1u << 0,
    BAMBOO_NATIVE_GPU_TEXTURE_TEXTURE_BINDING = 1u << 1,
    BAMBOO_NATIVE_GPU_TEXTURE_COPY_SRC = 1u << 2,
    BAMBOO_NATIVE_GPU_TEXTURE_COPY_DST = 1u << 3,
    BAMBOO_NATIVE_GPU_TEXTURE_STORAGE_BINDING = 1u << 4
} bamboo_native_gpu_texture_usage;

typedef enum bamboo_native_gpu_shader_stage {
    BAMBOO_NATIVE_GPU_STAGE_NONE = 0u,
    BAMBOO_NATIVE_GPU_STAGE_VERTEX = 1u << 0,
    BAMBOO_NATIVE_GPU_STAGE_FRAGMENT = 1u << 1,
    BAMBOO_NATIVE_GPU_STAGE_COMPUTE = 1u << 2
} bamboo_native_gpu_shader_stage;

typedef enum bamboo_native_gpu_binding_kind {
    BAMBOO_NATIVE_GPU_BINDING_UNIFORM_BUFFER = 0,
    BAMBOO_NATIVE_GPU_BINDING_STORAGE_BUFFER = 1,
    BAMBOO_NATIVE_GPU_BINDING_TEXTURE = 2,
    BAMBOO_NATIVE_GPU_BINDING_SAMPLER = 3
} bamboo_native_gpu_binding_kind;

typedef enum bamboo_native_gpu_filter {
    BAMBOO_NATIVE_GPU_FILTER_NEAREST = 0,
    BAMBOO_NATIVE_GPU_FILTER_LINEAR = 1
} bamboo_native_gpu_filter;

typedef enum bamboo_native_gpu_address_mode {
    BAMBOO_NATIVE_GPU_ADDRESS_CLAMP_TO_EDGE = 0,
    BAMBOO_NATIVE_GPU_ADDRESS_REPEAT = 1,
    BAMBOO_NATIVE_GPU_ADDRESS_MIRRORED_REPEAT = 2
} bamboo_native_gpu_address_mode;

typedef enum bamboo_native_gpu_blend_mode {
    BAMBOO_NATIVE_GPU_BLEND_NONE = 0,
    BAMBOO_NATIVE_GPU_BLEND_ALPHA = 1,
    BAMBOO_NATIVE_GPU_BLEND_PREMULTIPLIED = 2,
    BAMBOO_NATIVE_GPU_BLEND_ADDITIVE = 3
} bamboo_native_gpu_blend_mode;

typedef enum bamboo_native_gpu_topology {
    BAMBOO_NATIVE_GPU_TOPOLOGY_TRIANGLE_LIST = 0,
    BAMBOO_NATIVE_GPU_TOPOLOGY_LINE_LIST = 1,
    BAMBOO_NATIVE_GPU_TOPOLOGY_POINT_LIST = 2
} bamboo_native_gpu_topology;

typedef enum bamboo_native_gpu_vertex_format {
    BAMBOO_NATIVE_GPU_VERTEX_FLOAT32 = 0,
    BAMBOO_NATIVE_GPU_VERTEX_FLOAT32X2 = 1,
    BAMBOO_NATIVE_GPU_VERTEX_FLOAT32X3 = 2,
    BAMBOO_NATIVE_GPU_VERTEX_FLOAT32X4 = 3,
    BAMBOO_NATIVE_GPU_VERTEX_UINT32 = 4
} bamboo_native_gpu_vertex_format;

typedef enum bamboo_native_gpu_cull_mode {
    BAMBOO_NATIVE_GPU_CULL_NONE = 0,
    BAMBOO_NATIVE_GPU_CULL_FRONT = 1,
    BAMBOO_NATIVE_GPU_CULL_BACK = 2
} bamboo_native_gpu_cull_mode;

typedef enum bamboo_native_gpu_load_op {
    BAMBOO_NATIVE_GPU_LOAD_LOAD = 0,
    BAMBOO_NATIVE_GPU_LOAD_CLEAR = 1,
    BAMBOO_NATIVE_GPU_LOAD_UNDEFINED = 2
} bamboo_native_gpu_load_op;

typedef enum bamboo_native_gpu_depth_compare {
    BAMBOO_NATIVE_GPU_COMPARE_NEVER = 0,
    BAMBOO_NATIVE_GPU_COMPARE_LESS = 1,
    BAMBOO_NATIVE_GPU_COMPARE_EQUAL = 2,
    BAMBOO_NATIVE_GPU_COMPARE_LESS_EQUAL = 3,
    BAMBOO_NATIVE_GPU_COMPARE_GREATER = 4,
    BAMBOO_NATIVE_GPU_COMPARE_GREATER_EQUAL = 5,
    BAMBOO_NATIVE_GPU_COMPARE_ALWAYS = 6
} bamboo_native_gpu_depth_compare;

typedef struct bamboo_native_gpu_bind_group_layout_entry {
    uint32_t struct_size;
    uint32_t binding;
    uint32_t visibility; /* bamboo_native_gpu_shader_stage bits */
    uint32_t kind;       /* bamboo_native_gpu_binding_kind */
    uint64_t min_binding_size;
    uint32_t dynamic_offset;
    uint32_t storage_read_only;
} bamboo_native_gpu_bind_group_layout_entry;

typedef struct bamboo_native_gpu_bind_group_entry {
    uint32_t struct_size;
    uint32_t binding;
    uint32_t kind; /* bamboo_native_gpu_binding_kind */
    uint32_t reserved;
    uint64_t resource; /* buffer / texture_view / sampler handle */
    uint64_t offset;
    uint64_t size;
} bamboo_native_gpu_bind_group_entry;

typedef struct bamboo_native_gpu_vertex_attribute {
    uint32_t struct_size;
    uint32_t shader_location;
    uint32_t format; /* bamboo_native_gpu_vertex_format */
    uint32_t reserved;
    uint64_t offset;
} bamboo_native_gpu_vertex_attribute;

typedef struct bamboo_native_gpu_pipeline_desc {
    uint32_t struct_size;
    uint32_t api_version;
    uint64_t shader; /* bamboo_native_gpu_shader */
    const char* vertex_entry;
    const char* fragment_entry; /* NULL or "" = vertex-only */
    uint64_t layouts[BAMBOO_NATIVE_MAX_BIND_GROUP_LAYOUTS];
    uint32_t layout_count;
    uint32_t color_format; /* bamboo_native_gpu_format */
    uint32_t blend;        /* bamboo_native_gpu_blend_mode */
    uint32_t topology;     /* bamboo_native_gpu_topology */
    uint32_t cull_mode;    /* bamboo_native_gpu_cull_mode */
    uint32_t reserved;
    uint64_t vertex_stride;
    const bamboo_native_gpu_vertex_attribute* vertex_attributes;
    uint32_t vertex_attribute_count;
    uint32_t depth_enabled;
    uint32_t depth_write;
    uint32_t depth_compare; /* bamboo_native_gpu_depth_compare */
    uint32_t depth_format;  /* bamboo_native_gpu_format */
    const char* label;
} bamboo_native_gpu_pipeline_desc;

typedef struct bamboo_native_gpu_render_pass_desc {
    uint32_t struct_size;
    uint32_t api_version;
    uint32_t color_load; /* bamboo_native_gpu_load_op */
    float clear_r;
    float clear_g;
    float clear_b;
    float clear_a;
    uint32_t depth_load;
    float depth_clear;
    uint32_t has_depth;
} bamboo_native_gpu_render_pass_desc;

typedef struct bamboo_native_gpu_frame {
    uint32_t struct_size;
    uint32_t api_version;
    uint64_t frame_id;
    uint64_t device_generation; /* changes when host GPU device/session resets */
    uint32_t target_width;
    uint32_t target_height;
    uint32_t target_format; /* currently RGBA8_UNORM */
    uint32_t reserved;
    double time_seconds;
    uint64_t invalidation_generation;
    void* host; /* opaque in gpu_api calls */
    uint64_t encoder;
    uint64_t target;
} bamboo_native_gpu_frame;

/* GPU command API. Handles are opaque uint64_t values (0 = invalid), scoped
 * to the host GPU session for one device_generation. Descriptors are POD and
 * copied synchronously; strings/data pointers only need to live for the call.
 * begin_render_pass uses the target in bamboo_native_gpu_frame; pass handles
 * are invalid after render_pass_end. */
typedef struct bamboo_native_gpu_api {
    uint32_t struct_size;
    uint32_t api_version;
    bamboo_native_gpu_buffer (*create_buffer)(void* host, uint64_t size,
                                              uint32_t usage, const char* label);
    void (*destroy_buffer)(void* host, bamboo_native_gpu_buffer buffer);
    bamboo_native_result (*write_buffer)(void* host, bamboo_native_gpu_buffer buffer,
                                         uint64_t offset, const void* data, uint64_t size);
    bamboo_native_gpu_texture (*create_texture)(void* host, uint32_t width,
                                                uint32_t height, uint32_t format,
                                                uint32_t usage, const char* label);
    void (*destroy_texture)(void* host, bamboo_native_gpu_texture texture);
    bamboo_native_result (*write_texture)(void* host, bamboo_native_gpu_texture texture,
                                          const void* data, uint64_t data_size,
                                          uint32_t bytes_per_row, uint32_t width,
                                          uint32_t height);
    bamboo_native_gpu_texture_view (*create_texture_view)(void* host,
                                                          bamboo_native_gpu_texture texture);
    void (*destroy_texture_view)(void* host, bamboo_native_gpu_texture_view view);
    bamboo_native_gpu_sampler (*create_sampler)(void* host, uint32_t min_filter,
                                                uint32_t mag_filter, uint32_t address_u,
                                                uint32_t address_v);
    void (*destroy_sampler)(void* host, bamboo_native_gpu_sampler sampler);
    bamboo_native_gpu_shader (*compile_shader)(void* host, const char* wgsl,
                                               const char* label, char* diagnostics,
                                               size_t diagnostics_capacity);
    void (*destroy_shader)(void* host, bamboo_native_gpu_shader shader);
    bamboo_native_gpu_bind_group_layout (*create_bind_group_layout)(
        void* host, const bamboo_native_gpu_bind_group_layout_entry* entries,
        uint32_t count, const char* label);
    void (*destroy_bind_group_layout)(void* host, bamboo_native_gpu_bind_group_layout layout);
    bamboo_native_gpu_bind_group (*create_bind_group)(
        void* host, bamboo_native_gpu_bind_group_layout layout,
        const bamboo_native_gpu_bind_group_entry* entries, uint32_t count,
        const char* label);
    void (*destroy_bind_group)(void* host, bamboo_native_gpu_bind_group group);
    bamboo_native_gpu_pipeline (*create_pipeline)(void* host,
                                                  const bamboo_native_gpu_pipeline_desc* desc,
                                                  char* diagnostics,
                                                  size_t diagnostics_capacity);
    void (*destroy_pipeline)(void* host, bamboo_native_gpu_pipeline pipeline);
    bamboo_native_gpu_render_pass (*begin_render_pass)(
        void* host, uint64_t encoder, uint64_t target,
        const bamboo_native_gpu_render_pass_desc* desc);
    void (*end_render_pass)(void* host, bamboo_native_gpu_render_pass pass);
    void (*render_pass_set_pipeline)(void* host, bamboo_native_gpu_render_pass pass,
                                     bamboo_native_gpu_pipeline pipeline);
    void (*render_pass_set_bind_group)(void* host, bamboo_native_gpu_render_pass pass,
                                       uint32_t group,
                                       bamboo_native_gpu_bind_group bind_group);
    void (*render_pass_set_vertex_buffer)(void* host, bamboo_native_gpu_render_pass pass,
                                          uint32_t slot, bamboo_native_gpu_buffer buffer,
                                          uint64_t offset);
    void (*render_pass_set_index_buffer)(void* host, bamboo_native_gpu_render_pass pass,
                                         bamboo_native_gpu_buffer buffer, uint64_t offset);
    void (*render_pass_set_viewport)(void* host, bamboo_native_gpu_render_pass pass,
                                     float x, float y, float width, float height,
                                     float min_depth, float max_depth);
    void (*render_pass_set_scissor)(void* host, bamboo_native_gpu_render_pass pass,
                                    uint32_t x, uint32_t y, uint32_t width,
                                    uint32_t height);
    void (*render_pass_draw)(void* host, bamboo_native_gpu_render_pass pass,
                             uint32_t vertex_count, uint32_t instance_count,
                             uint32_t first_vertex, uint32_t first_instance);
    void (*render_pass_draw_indexed)(void* host, bamboo_native_gpu_render_pass pass,
                                     uint32_t index_count, uint32_t instance_count,
                                     uint32_t first_index, int32_t base_vertex,
                                     uint32_t first_instance);
    const char* (*last_error)(void* host);
} bamboo_native_gpu_api;

/* ── Host API passed to the plugin at create() ────────────────────────────── */

typedef struct bamboo_native_host_api {
    uint32_t struct_size;
    uint32_t api_version;
    void* host; /* opaque pointer passed as first argument to callbacks below */
    void (*log)(void* host, uint32_t level, const char* message);
    void (*wake)(void* host);       /* schedule repaint without invalidation */
    void (*invalidate)(void* host); /* bump generation + schedule repaint */
    const bamboo_native_gpu_api* gpu; /* NULL when GPU commands unavailable */
} bamboo_native_host_api;

/* ── Metadata and plugin API table ────────────────────────────────────────── */

typedef struct bamboo_native_plugin_metadata {
    uint32_t struct_size;
    uint32_t api_version;
    const char* id;
    const char* name;
    const char* version;
    const char* description;
    uint32_t supported_modes;              /* bamboo_native_mode bitmask */
    uint32_t supported_texture_kinds;      /* BAMBOO_NATIVE_TEXTURE_KIND_BIT(kind) mask */
    uint32_t supported_fence_kinds;        /* BAMBOO_NATIVE_FENCE_KIND_BIT(kind) mask */
    uint32_t flags;                        /* bamboo_native_plugin_flags */
    const struct bamboo_native_plugin_api* api;
} bamboo_native_plugin_metadata;

typedef bamboo_native_result (*bamboo_native_plugin_query_fn)(
    uint32_t host_abi_version, bamboo_native_plugin_metadata* out_metadata);

typedef struct bamboo_native_surface_config {
    uint32_t struct_size;
    uint32_t api_version;
    uint32_t width;
    uint32_t height;
    float scale;
    uint32_t requested_mode; /* one bamboo_native_mode bit */
    uint32_t flags;
    uint32_t visible;
    uint32_t focused;
    uint32_t paused;
    double paint_hz;
    const char* options_json; /* optional NUL-terminated free-form plugin options */
} bamboo_native_surface_config;

typedef struct bamboo_native_pointer_event {
    uint32_t struct_size;
    uint32_t api_version;
    float x;
    float y;
    uint32_t button; /* 0 left, 1 right, 2 middle (GLFW-compatible) */
    uint32_t action; /* 0 release, 1 press */
    uint32_t modifiers; /* bit 0 shift, 1 ctrl, 2 alt, 3 super (GLFW-compatible) */
    uint32_t buttons;   /* bitmask of held buttons (for move) */
} bamboo_native_pointer_event;

typedef struct bamboo_native_wheel_event {
    uint32_t struct_size;
    uint32_t api_version;
    float dx;
    float dy;
    uint32_t modifiers;
    uint32_t reserved;
} bamboo_native_wheel_event;

typedef struct bamboo_native_key_event {
    uint32_t struct_size;
    uint32_t api_version;
    int32_t key;     /* GLFW key code / key id */
    int32_t action;  /* 0 release, 1 press, 2 repeat (GLFW-compatible) */
    int32_t modifiers;
    int32_t reserved;
} bamboo_native_key_event;

typedef struct bamboo_native_char_event {
    uint32_t struct_size;
    uint32_t api_version;
    uint32_t codepoint; /* Unicode scalar value */
    uint32_t reserved;
} bamboo_native_char_event;

typedef struct bamboo_native_focus_event {
    uint32_t struct_size;
    uint32_t api_version;
    uint32_t focused;
    uint32_t reserved;
} bamboo_native_focus_event;

typedef struct bamboo_native_ime_event {
    uint32_t struct_size;
    uint32_t api_version;
    const char* text;   /* UTF-8, valid for the call */
    uint32_t text_length;
    uint32_t cursor;    /* preedit cursor byte offset; 0 for commit */
    uint32_t flags;     /* reserved, 0 */
} bamboo_native_ime_event;

typedef struct bamboo_native_plugin_api {
    uint32_t struct_size;
    uint32_t api_version;
    bamboo_native_result (*create)(const bamboo_native_host_api* host,
                                   const bamboo_native_surface_config* config,
                                   void** out_instance, char* error,
                                   size_t error_capacity);
    void (*destroy)(void* instance);
    bamboo_native_result (*resize)(void* instance, uint32_t width, uint32_t height,
                                   float scale);
    bamboo_native_result (*set_visible)(void* instance, int visible);
    bamboo_native_result (*set_paused)(void* instance, int paused);
    bamboo_native_result (*paint)(void* instance,
                                  const bamboo_native_frame_request* request,
                                  bamboo_native_frame* out_frame, char* error,
                                  size_t error_capacity);
    void (*release_frame)(void* instance, uint64_t frame_id);
    bamboo_native_result (*render_gpu)(void* instance,
                                       const bamboo_native_gpu_frame* frame,
                                       char* error, size_t error_capacity);
    bamboo_native_result (*pointer_move)(void* instance,
                                         const bamboo_native_pointer_event* event);
    bamboo_native_result (*pointer_button)(void* instance,
                                           const bamboo_native_pointer_event* event);
    bamboo_native_result (*wheel)(void* instance, const bamboo_native_wheel_event* event);
    bamboo_native_result (*key)(void* instance, const bamboo_native_key_event* event);
    bamboo_native_result (*char_input)(void* instance,
                                       const bamboo_native_char_event* event);
    bamboo_native_result (*focus_changed)(void* instance,
                                          const bamboo_native_focus_event* event);
    bamboo_native_result (*ime_commit)(void* instance, const bamboo_native_ime_event* event);
    bamboo_native_result (*ime_preedit)(void* instance, const bamboo_native_ime_event* event);
} bamboo_native_plugin_api;

typedef enum bamboo_native_surface_flags {
    BAMBOO_NATIVE_SURFACE_FLAG_NONE = 0u,
    BAMBOO_NATIVE_SURFACE_FLAG_PREMULTIPLIED = 1u << 0
} bamboo_native_surface_flags;

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /* BAMBOO_NATIVE_SURFACE_C_H */
