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

// BamboUI · Scene3D standard prelude.
// Custom fragment shaders append their own `fn fs_main(in: VSOut) -> vec4<f32>`
// to this file; built-in materials use fs_lit / fs_unlit directly.

struct Light {
    position_or_dir: vec4<f32>, // xyz; w = 0 directional, 1 point
    color_intensity: vec4<f32>, // rgb, w = intensity
    params: vec4<f32>,          // x = range, yzw reserved
};

struct SceneGlobals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    viewport: vec4<f32>, // width, height, time, resolution scale
    ambient: vec4<f32>,  // rgb, w = intensity
    light_count: vec4<f32>,
    lights: array<Light, 8>,
};

struct ObjectData {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    color: vec4<f32>,
    params: vec4<f32>,  // metallic, roughness, emissive, unlit flag
    params2: vec4<f32>, // user params (p0..p3)
};

@group(0) @binding(0) var<uniform> scene: SceneGlobals;
@group(0) @binding(1) var<storage, read> objects: array<ObjectData>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VSOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) object_index: u32,
};

@vertex
fn vs_main(in: VertexIn, @builtin(instance_index) instance_index: u32) -> VSOut {
    let obj = objects[instance_index];
    let world = obj.model * vec4<f32>(in.position, 1.0);
    var out: VSOut;
    out.position = scene.view_proj * world;
    out.world_pos = world.xyz;
    out.world_normal = normalize((obj.normal_matrix * vec4<f32>(in.normal, 0.0)).xyz);
    out.uv = in.uv;
    out.object_index = instance_index;
    return out;
}

fn fs_unlit(in: VSOut) -> vec4<f32> {
    let obj = objects[in.object_index];
    return vec4<f32>(obj.color.rgb, 1.0);
}

fn fs_lit(in: VSOut) -> vec4<f32> {
    let obj = objects[in.object_index];
    let base = obj.color.rgb;
    let metallic = clamp(obj.params.x, 0.0, 1.0);
    let roughness = clamp(obj.params.y, 0.04, 1.0);
    let emissive = max(obj.params.z, 0.0);
    if (obj.params.w > 0.5) {
        return vec4<f32>(base, 1.0);
    }
    let n = normalize(in.world_normal);
    let view_dir = normalize(scene.camera_pos.xyz - in.world_pos);
    let shininess = mix(128.0, 4.0, roughness);
    let spec_color = mix(vec3<f32>(1.0), base, metallic);
    let diffuse_color = base * (1.0 - metallic);

    var lit = scene.ambient.rgb * scene.ambient.w * base;
    let count = i32(scene.light_count.x);
    for (var i = 0; i < 8; i = i + 1) {
        if (i >= count) { break; }
        let light = scene.lights[i];
        let is_point = light.position_or_dir.w > 0.5;
        var l = normalize(-light.position_or_dir.xyz);
        var attenuation = 1.0;
        if (is_point) {
            let delta = light.position_or_dir.xyz - in.world_pos;
            let dist = length(delta);
            l = delta / max(dist, 0.0001);
            let range = max(light.params.x, 0.001);
            attenuation = 1.0 / (1.0 + (dist * dist) / (range * range));
            attenuation *= smoothstep(range * 1.6, range * 0.6, dist);
        }
        let ndl = max(dot(n, l), 0.0);
        let radiance = light.color_intensity.rgb * light.color_intensity.w * attenuation;
        lit += diffuse_color * radiance * ndl;
        let h = normalize(l + view_dir);
        let spec = pow(max(dot(n, h), 0.0), shininess) * (0.35 + 0.65 * metallic);
        lit += spec_color * radiance * spec * ndl;
    }
    let fresnel = pow(1.0 - clamp(dot(n, view_dir), 0.0, 1.0), 4.0);
    lit += base * fresnel * 0.08 * (1.0 - metallic);
    lit += base * emissive;
    return vec4<f32>(clamp(lit, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

@fragment
fn fs_unlit_entry(in: VSOut) -> @location(0) vec4<f32> {
    return fs_unlit(in);
}

@fragment
fn fs_lit_entry(in: VSOut) -> @location(0) vec4<f32> {
    return fs_lit(in);
}
