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

struct EffectUniforms {
    resolution: vec2<f32>,
    texel_size: vec2<f32>,
    time: f32,
    scale: f32,
    _pad0: f32,
    _pad1: f32,
    params: array<vec4<f32>, 8>,
};
@group(0) @binding(0) var<uniform> u: EffectUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_sampler: sampler;
@group(0) @binding(3) var input_tex: texture_2d<f32>;

struct VSOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VSOut {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    let q = p[vid];
    var out: VSOut;
    out.pos = vec4<f32>(q, 0.0, 1.0);
    out.uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
    return out;
}

@fragment
fn fs_main(in: VSOut) -> @location(0) vec4<f32> {
    let scanline_intensity = u.params[0].x;
    let scanline_count = max(u.params[0].y, 1.0);
    let curvature = u.params[0].z;
    let aberration = u.params[0].w;
    let vignette = u.params[1].x;
    let flicker = u.params[1].y;
    let saturation = u.params[1].z;

    var uv = in.uv * 2.0 - 1.0;
    let offset = uv.yx * curvature * 0.12;
    uv += uv * (uv.yx * uv.yx) * curvature * 0.35;
    let behind = uv.x < -1.0 || uv.x > 1.0 || uv.y < -1.0 || uv.y > 1.0;
    uv = uv * 0.5 + 0.5;

    if (behind) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let shift = aberration * (0.35 + length(in.uv - vec2<f32>(0.5)));
    let r = textureSampleLevel(input_tex, src_sampler, uv + vec2<f32>(shift, 0.0), 0.0).r;
    let g = textureSampleLevel(input_tex, src_sampler, uv, 0.0).g;
    let b = textureSampleLevel(input_tex, src_sampler, uv - vec2<f32>(shift, 0.0), 0.0).b;
    let a = textureSampleLevel(input_tex, src_sampler, uv, 0.0).a;
    var col = vec3<f32>(r, g, b);

    let luma = dot(col, vec3<f32>(0.299, 0.587, 0.114));
    col = mix(vec3<f32>(luma), col, saturation);

    let scan = 0.5 + 0.5 * sin(uv.y * scanline_count * 6.2831853);
    col *= 1.0 - scanline_intensity * (1.0 - scan * 0.85);
    let tick = floor(u.time * 24.0);
    let flick = 1.0 + flicker * (fract(sin(tick * 12.9898) * 43758.5453) - 0.5);
    col *= flick;

    let d = length(in.uv - vec2<f32>(0.5)) * 1.25;
    col *= 1.0 - vignette * smoothstep(0.35, 1.05, d);
    col += vec3<f32>(0.015, 0.025, 0.02) * scanline_intensity;
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), a);
}
