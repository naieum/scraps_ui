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

fn bayer4(p: vec2<u32>) -> f32 {
    var m: array<f32, 16> = array<f32, 16>(
        0.0, 8.0, 2.0, 10.0,
        12.0, 4.0, 14.0, 6.0,
        3.0, 11.0, 1.0, 9.0,
        15.0, 7.0, 13.0, 5.0);
    return m[(p.y % 4u) * 4u + (p.x % 4u)] / 16.0;
}

@fragment
fn fs_main(in: VSOut) -> @location(0) vec4<f32> {
    let levels = max(u.params[0].x, 2.0);
    let dither_amount = clamp(u.params[0].y, 0.0, 1.0);
    let pixel_size = max(u.params[0].z, 1.0);
    let contrast = u.params[0].w;
    let ca = u.params[1].rgb;
    let cb = u.params[2].rgb;
    let tint = clamp(u.params[3].x, 0.0, 1.0);

    let px = floor(in.pos.xy / (pixel_size * u.scale)) * (pixel_size * u.scale);
    let uv = (px + vec2<f32>(0.5)) * u.texel_size;
    let src = textureSample(input_tex, src_sampler, uv);
    var rgb = src.rgb;
    rgb = (rgb - 0.5) * contrast + 0.5;
    let luma = dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
    let b = bayer4(vec2<u32>(px)) - 0.5;
    let q = floor(clamp(luma, 0.0, 1.0) * (levels - 1.0) + b * dither_amount + 0.5) / (levels - 1.0);
    let duo = mix(ca, cb, q);
    let graded = mix(mix(vec3<f32>(q), rgb, 0.35), duo, tint);
    return vec4<f32>(clamp(graded, vec3<f32>(0.0), vec3<f32>(1.0)), src.a);
}
