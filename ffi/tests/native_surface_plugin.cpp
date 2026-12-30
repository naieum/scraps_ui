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

// Test native plugin: implements all four NativeSurface modes through the
// public C ABI only (no BambooUI C++ library linkage). Frames encode visible
// counters so the host tests can verify frame acquisition, release and input
// forwarding by inspecting pixels, Canvas2D primitives and GPU readback.

#include <bamboo/native/native_surface_c.h>

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

namespace {

const char* kQuadWGSL = R"(
struct VSOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};
@vertex fn vs_main(@builtin(vertex_index) vid: u32) -> VSOut {
    var p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var o: VSOut;
    o.pos = vec4<f32>(p[vid], 0.0, 1.0);
    o.color = vec4<f32>(1.0, 0.25, 0.5, 1.0);
    return o;
}
@fragment fn fs_main(in: VSOut) -> @location(0) vec4<f32> {
    return in.color;
}
)";

void set_err(char* error, size_t capacity, const char* message) {
    if (!error || capacity == 0) return;
    if (!message) {
        error[0] = '\0';
        return;
    }
    const size_t n = std::min(std::strlen(message), capacity - 1);
    std::memcpy(error, message, n);
    error[n] = '\0';
}

struct PluginState {
    const bamboo_native_host_api* host = nullptr;
    uint32_t width = 320;
    uint32_t height = 180;
    float scale = 1.0f;
    int visible = 1;
    int focused = 0;
    int paused = 0;
    uint64_t frame_serial = 0;
    uint64_t frames_released = 0;
    uint32_t pointer_moves = 0;
    uint32_t pointer_buttons = 0;
    uint32_t wheels = 0;
    uint32_t keys = 0;
    uint32_t chars = 0;
    uint32_t ime_commits = 0;
    uint32_t ime_preedits = 0;
    uint32_t focus_events = 0;
    float last_pointer_x = 0.0f;
    float last_pointer_y = 0.0f;
    uint32_t last_pointer_action = 0;
    uint32_t last_button = 0;
    int32_t last_key = 0;
    int32_t last_key_action = 0;
    uint32_t last_char = 0;
    std::string last_ime{};
    std::string last_options{};

    std::vector<uint8_t> pixels{};
    std::vector<bamboo_native_primitive> primitives{};
    std::vector<bamboo_native_point> polygon_points{};
    std::vector<bamboo_native_point> polyline_points{};
    std::string text{};

    uint64_t gpu_generation = 0;
    bamboo_native_gpu_shader gpu_shader = 0;
    bamboo_native_gpu_pipeline gpu_pipeline = 0;
};

uint32_t total_inputs(const PluginState& s) {
    return s.pointer_moves + s.pointer_buttons + s.wheels + s.keys + s.chars +
           s.ime_commits + s.ime_preedits + s.focus_events;
}

bamboo_native_result api_create(const bamboo_native_host_api* host,
                                const bamboo_native_surface_config* config,
                                void** out_instance, char* error,
                                size_t error_capacity) {
    if (!host || !config || !out_instance) {
        set_err(error, error_capacity, "test plugin: invalid create arguments");
        return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    }
    if (host->struct_size < sizeof(bamboo_native_host_api) ||
        host->api_version != BAMBOO_NATIVE_ABI_VERSION) {
        set_err(error, error_capacity, "test plugin: host ABI mismatch");
        return BAMBOO_NATIVE_ERROR_ABI_MISMATCH;
    }
    if (config->struct_size < sizeof(bamboo_native_surface_config)) {
        set_err(error, error_capacity, "test plugin: config struct_size too small");
        return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    }
    auto* state = new PluginState();
    state->host = host;
    state->width = config->width;
    state->height = config->height;
    state->scale = config->scale;
    state->visible = config->visible;
    state->focused = config->focused;
    state->paused = config->paused;
    if (config->options_json) state->last_options = config->options_json;
    *out_instance = state;
    return BAMBOO_NATIVE_OK;
}

void api_destroy(void* instance) { delete static_cast<PluginState*>(instance); }

bamboo_native_result api_resize(void* instance, uint32_t width, uint32_t height, float scale) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || width == 0 || height == 0) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->width = width;
    s->height = height;
    if (scale > 0.0f) s->scale = scale;
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_set_visible(void* instance, int visible) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->visible = visible;
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_set_paused(void* instance, int paused) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->paused = paused;
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_paint(void* instance, const bamboo_native_frame_request* request,
                               bamboo_native_frame* out, char* error,
                               size_t error_capacity) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !request || !out) {
        set_err(error, error_capacity, "test plugin: invalid paint arguments");
        return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    }
    s->frame_serial++;
    s->width = request->width;
    s->height = request->height;
    if (request->scale > 0.0f) s->scale = request->scale;
    out->struct_size = sizeof(bamboo_native_frame);
    out->api_version = BAMBOO_NATIVE_ABI_VERSION;
    out->frame_id = s->frame_serial;
    out->premultiplied = 1;
    const uint32_t mode = request->requested_mode;

    if (mode == BAMBOO_NATIVE_MODE_PIXELS) {
        const uint32_t w = std::clamp(request->pixel_width, 1u, 128u);
        const uint32_t h = std::clamp(request->pixel_height, 1u, 128u);
        s->pixels.assign(size_t(w) * size_t(h) * 4u, 0);
        for (uint32_t y = 0; y < h; ++y) {
            for (uint32_t x = 0; x < w; ++x) {
                uint8_t* p = s->pixels.data() + (size_t(y) * w + x) * 4u;
                p[0] = uint8_t((x * 16u + s->frame_serial * 8u) & 0xFFu);
                p[1] = uint8_t(y * 24u);
                p[2] = uint8_t(total_inputs(*s));
                p[3] = 255;
            }
        }
        out->kind = BAMBOO_NATIVE_MODE_PIXELS;
        out->premultiplied = 1;
        out->pixel_format = BAMBOO_NATIVE_PIXEL_RGBA8_UNORM;
        out->pixel_width = w;
        out->pixel_height = h;
        out->bytes_per_row = w * 4u;
        out->pixels = s->pixels.data();
        return BAMBOO_NATIVE_OK;
    }

    if (mode == BAMBOO_NATIVE_MODE_SHARED_TEXTURE) {
        out->kind = BAMBOO_NATIVE_MODE_SHARED_TEXTURE;
        out->premultiplied = 1;
        bamboo_native_shared_texture_desc& desc = out->shared_texture;
        std::memset(&desc, 0, sizeof(desc));
        desc.struct_size = sizeof(desc);
        desc.api_version = BAMBOO_NATIVE_ABI_VERSION;
        desc.kind = BAMBOO_NATIVE_TEXTURE_EGL_IMAGE;
        desc.pixel_format = BAMBOO_NATIVE_PIXEL_RGBA8_UNORM;
        desc.width = 16;
        desc.height = 8;
        desc.premultiplied = 1;
        desc.native_handle = reinterpret_cast<void*>(uintptr_t(0x1234));
        desc.fence.struct_size = sizeof(desc.fence);
        desc.fence.api_version = BAMBOO_NATIVE_ABI_VERSION;
        desc.fence.kind = BAMBOO_NATIVE_FENCE_NONE;
        return BAMBOO_NATIVE_OK;
    }

    if (mode == BAMBOO_NATIVE_MODE_PRIMITIVES) {
        out->kind = BAMBOO_NATIVE_MODE_PRIMITIVES;
        s->polygon_points = {{32.0f, 8.0f}, {56.0f, 40.0f}, {8.0f, 40.0f}};
        s->polyline_points = {{4.0f, 60.0f}, {20.0f, 44.0f}, {36.0f, 60.0f}};
        s->text = "native hits=" + std::to_string(total_inputs(*s)) +
                  " released=" + std::to_string(s->frames_released) +
                  " focus=" + std::to_string(s->focused);
        s->primitives.clear();
        auto base = [&]() {
            bamboo_native_primitive p{};
            p.struct_size = sizeof(p);
            p.opacity = 1.0f;
            p.stroke_width = 1.0f;
            p.fill = {1.0f, 0.0f, 0.0f, 1.0f};
            p.stroke = {1.0f, 1.0f, 1.0f, 1.0f};
            return p;
        };
        {
            auto p = base();
            p.kind = BAMBOO_NATIVE_PRIMITIVE_RECT;
            p.has_fill = 1;
            p.opacity = 0.5f;
            p.x = 4; p.y = 4; p.w = 56; p.h = 48;
            p.has_clip = 1; p.clip_x = 8; p.clip_y = 8; p.clip_w = 48; p.clip_h = 40;
            s->primitives.push_back(p);
        }
        {
            auto p = base();
            p.kind = BAMBOO_NATIVE_PRIMITIVE_ROUND_RECT;
            p.has_fill = 1; p.has_stroke = 1;
            p.fill = {0.0f, 0.0f, 1.0f, 1.0f};
            p.x = 60; p.y = 4; p.w = 30; p.h = 20; p.radius = 5;
            s->primitives.push_back(p);
        }
        {
            auto p = base();
            p.kind = BAMBOO_NATIVE_PRIMITIVE_ELLIPSE;
            p.has_fill = 1;
            p.fill = {0.0f, 1.0f, 0.0f, 1.0f};
            p.cx = 32; p.cy = 24; p.rx = 10; p.ry = 5;
            s->primitives.push_back(p);
        }
        {
            auto p = base();
            p.kind = BAMBOO_NATIVE_PRIMITIVE_LINE;
            p.has_stroke = 1;
            p.stroke = {1.0f, 1.0f, 0.0f, 1.0f};
            p.stroke_width = 2.0f;
            p.x0 = 2; p.y0 = 2; p.x1 = 40; p.y1 = 30;
            s->primitives.push_back(p);
        }
        {
            auto p = base();
            p.kind = BAMBOO_NATIVE_PRIMITIVE_POLYGON;
            p.has_fill = 1;
            p.fill = {0.5f, 0.0f, 0.5f, 1.0f};
            p.points = s->polygon_points.data();
            p.point_count = uint32_t(s->polygon_points.size());
            p.closed = 1;
            s->primitives.push_back(p);
        }
        {
            auto p = base();
            p.kind = BAMBOO_NATIVE_PRIMITIVE_POLYLINE;
            p.has_stroke = 1;
            p.stroke = {0.0f, 1.0f, 1.0f, 1.0f};
            p.points = s->polyline_points.data();
            p.point_count = uint32_t(s->polyline_points.size());
            p.closed = 0;
            s->primitives.push_back(p);
        }
        {
            auto p = base();
            p.kind = BAMBOO_NATIVE_PRIMITIVE_TEXT;
            p.has_fill = 1;
            p.fill = {1.0f, 1.0f, 1.0f, 1.0f};
            p.text = s->text.c_str();
            p.text_length = uint32_t(s->text.size());
            p.x = 80; p.y = 60;
            p.font_size = 14.0f;
            p.bold = 1;
            p.text_align = BAMBOO_NATIVE_TEXT_ALIGN_CENTER;
            s->primitives.push_back(p);
        }
        out->primitives = s->primitives.data();
        out->primitive_count = uint32_t(s->primitives.size());
        out->premultiplied = 1;
        return BAMBOO_NATIVE_OK;
    }

    if (mode == BAMBOO_NATIVE_MODE_GPU_COMMANDS) {
        out->kind = BAMBOO_NATIVE_MODE_GPU_COMMANDS;
        out->premultiplied = 1;
        return BAMBOO_NATIVE_OK;
    }

    set_err(error, error_capacity, "test plugin: requested mode is not supported");
    return BAMBOO_NATIVE_ERROR_UNSUPPORTED;
}

void api_release_frame(void* instance, uint64_t /*frame_id*/) {
    auto* s = static_cast<PluginState*>(instance);
    if (s) s->frames_released++;
}

bamboo_native_result api_render_gpu(void* instance, const bamboo_native_gpu_frame* frame,
                                    char* error, size_t error_capacity) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !frame || !s->host || !s->host->gpu || !frame->host) {
        set_err(error, error_capacity, "test plugin: invalid GPU frame");
        return BAMBOO_NATIVE_ERROR_GPU;
    }
    const bamboo_native_gpu_api* gpu = s->host->gpu;
    if (s->gpu_generation != frame->device_generation) {
        s->gpu_generation = frame->device_generation;
        s->gpu_shader = 0;
        s->gpu_pipeline = 0;
    }
    if (!s->gpu_pipeline) {
        char diagnostics[512] = {0};
        s->gpu_shader = gpu->compile_shader(frame->host, kQuadWGSL, "test plugin quad",
                                            diagnostics, sizeof(diagnostics));
        if (!s->gpu_shader) {
            set_err(error, error_capacity, diagnostics);
            return BAMBOO_NATIVE_ERROR_GPU;
        }
        bamboo_native_gpu_pipeline_desc desc{};
        desc.struct_size = sizeof(desc);
        desc.api_version = BAMBOO_NATIVE_ABI_VERSION;
        desc.shader = s->gpu_shader;
        desc.vertex_entry = "vs_main";
        desc.fragment_entry = "fs_main";
        desc.layout_count = 0;
        desc.color_format = BAMBOO_NATIVE_GPU_FORMAT_RGBA8_UNORM;
        desc.blend = BAMBOO_NATIVE_GPU_BLEND_NONE;
        desc.topology = BAMBOO_NATIVE_GPU_TOPOLOGY_TRIANGLE_LIST;
        desc.cull_mode = BAMBOO_NATIVE_GPU_CULL_NONE;
        desc.vertex_stride = 0;
        desc.depth_enabled = 0;
        desc.label = "test plugin pipeline";
        s->gpu_pipeline = gpu->create_pipeline(frame->host, &desc, diagnostics,
                                               sizeof(diagnostics));
        if (!s->gpu_pipeline) {
            set_err(error, error_capacity, diagnostics);
            return BAMBOO_NATIVE_ERROR_GPU;
        }
    }
    bamboo_native_gpu_render_pass_desc rp{};
    rp.struct_size = sizeof(rp);
    rp.api_version = BAMBOO_NATIVE_ABI_VERSION;
    rp.color_load = BAMBOO_NATIVE_GPU_LOAD_CLEAR;
    rp.clear_r = 0.0f; rp.clear_g = 0.0f; rp.clear_b = 0.0f; rp.clear_a = 1.0f;
    bamboo_native_gpu_render_pass pass =
        gpu->begin_render_pass(frame->host, frame->encoder, frame->target, &rp);
    if (!pass) {
        set_err(error, error_capacity, gpu->last_error ? gpu->last_error(frame->host) : "begin pass failed");
        return BAMBOO_NATIVE_ERROR_GPU;
    }
    gpu->render_pass_set_pipeline(frame->host, pass, s->gpu_pipeline);
    gpu->render_pass_set_viewport(frame->host, pass, 0.0f, 0.0f, float(frame->target_width),
                                  float(frame->target_height), 0.0f, 1.0f);
    gpu->render_pass_set_scissor(frame->host, pass, 0, 0, frame->target_width,
                                 frame->target_height);
    gpu->render_pass_draw(frame->host, pass, 3, 1, 0, 0);
    gpu->end_render_pass(frame->host, pass);
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_pointer_move(void* instance, const bamboo_native_pointer_event* e) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !e) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->pointer_moves++;
    s->last_pointer_x = e->x;
    s->last_pointer_y = e->y;
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_pointer_button(void* instance, const bamboo_native_pointer_event* e) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !e) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->pointer_buttons++;
    s->last_pointer_x = e->x;
    s->last_pointer_y = e->y;
    s->last_button = e->button;
    s->last_pointer_action = e->action;
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_wheel(void* instance, const bamboo_native_wheel_event* e) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !e) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->wheels++;
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_key(void* instance, const bamboo_native_key_event* e) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !e) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->keys++;
    s->last_key = e->key;
    s->last_key_action = e->action;
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_char(void* instance, const bamboo_native_char_event* e) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !e) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->chars++;
    s->last_char = e->codepoint;
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_focus(void* instance, const bamboo_native_focus_event* e) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !e) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->focus_events++;
    s->focused = int(e->focused);
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_ime_commit(void* instance, const bamboo_native_ime_event* e) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !e) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->ime_commits++;
    if (e->text) s->last_ime.assign(e->text, e->text_length);
    return BAMBOO_NATIVE_OK;
}

bamboo_native_result api_ime_preedit(void* instance, const bamboo_native_ime_event* e) {
    auto* s = static_cast<PluginState*>(instance);
    if (!s || !e) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    s->ime_preedits++;
    if (e->text) s->last_ime.assign(e->text, e->text_length);
    return BAMBOO_NATIVE_OK;
}

const bamboo_native_plugin_api kPluginApi = {
    sizeof(bamboo_native_plugin_api),
    BAMBOO_NATIVE_ABI_VERSION,
    &api_create,
    &api_destroy,
    &api_resize,
    &api_set_visible,
    &api_set_paused,
    &api_paint,
    &api_release_frame,
    &api_render_gpu,
    &api_pointer_move,
    &api_pointer_button,
    &api_wheel,
    &api_key,
    &api_char,
    &api_focus,
    &api_ime_commit,
    &api_ime_preedit,
};

} // namespace

extern "C" BAMBOO_NATIVE_PLUGIN_EXPORT bamboo_native_result
bamboo_native_plugin_query(uint32_t host_abi_version,
                           bamboo_native_plugin_metadata* out) {
    if (!out) return BAMBOO_NATIVE_ERROR_INVALID_ARGUMENT;
    if (host_abi_version != BAMBOO_NATIVE_ABI_VERSION) {
        return BAMBOO_NATIVE_ERROR_ABI_MISMATCH;
    }
    out->struct_size = sizeof(bamboo_native_plugin_metadata);
    out->api_version = BAMBOO_NATIVE_ABI_VERSION;
    out->id = "test_native_plugin";
    out->name = "Native Surface Test Plugin";
    out->version = "1.2.3";
    out->description = "Covers pixels, shared texture, primitives and GPU commands";
    out->supported_modes = BAMBOO_NATIVE_MODE_PIXELS | BAMBOO_NATIVE_MODE_SHARED_TEXTURE |
                           BAMBOO_NATIVE_MODE_PRIMITIVES |
                           BAMBOO_NATIVE_MODE_GPU_COMMANDS;
    out->supported_texture_kinds =
        BAMBOO_NATIVE_TEXTURE_KIND_BIT(BAMBOO_NATIVE_TEXTURE_EGL_IMAGE) |
        BAMBOO_NATIVE_TEXTURE_KIND_BIT(BAMBOO_NATIVE_TEXTURE_DMA_BUF) |
        BAMBOO_NATIVE_TEXTURE_KIND_BIT(BAMBOO_NATIVE_TEXTURE_DXGI_SHARED_HANDLE) |
        BAMBOO_NATIVE_TEXTURE_KIND_BIT(BAMBOO_NATIVE_TEXTURE_IOSURFACE);
    out->supported_fence_kinds =
        BAMBOO_NATIVE_FENCE_KIND_BIT(BAMBOO_NATIVE_FENCE_NONE) |
        BAMBOO_NATIVE_FENCE_KIND_BIT(BAMBOO_NATIVE_FENCE_SYNC_FD) |
        BAMBOO_NATIVE_FENCE_KIND_BIT(BAMBOO_NATIVE_FENCE_DXGI_SHARED_HANDLE) |
        BAMBOO_NATIVE_FENCE_KIND_BIT(BAMBOO_NATIVE_FENCE_MTL_SHARED_EVENT);
    out->flags = BAMBOO_NATIVE_PLUGIN_FLAG_PREMULTIPLIED |
                 BAMBOO_NATIVE_PLUGIN_FLAG_ANIMATED;
    out->api = &kPluginApi;
    return BAMBOO_NATIVE_OK;
}
