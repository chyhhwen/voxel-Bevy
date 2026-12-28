// 村子的擺設(燈籠串、旗子、攤位、鎮村之寶)和結界薄膜。天光、太陽、霧、手上的燈跟方塊共用同一份(voxel.wesl 的 Voxel)。
// 擺設:頂點顏色是本來的顏色,a = 0 的地方自己發光。薄膜:走近才看得清楚的龜甲紋,遠遠看只有淡淡一層。

import bevy_pbr::render::mesh_view_bindings as view_bindings;
import bevy_pbr::render::mesh_view_types;
import bevy_pbr::render::shadows;

const LAMPS: u32 = 8u; // main.rs 的 LAMPS

struct Voxel {
    sun: vec4<f32>,
    zen: vec4<f32>,
    hor: vec4<f32>,
    fog: vec4<f32>,
    grass: vec4<f32>,
    leaf: vec4<f32>,
    leaf2: vec4<f32>,
    eye: vec4<f32>,
    cloud: vec4<f32>,
    wx: vec4<f32>,
    mine: vec4<f32>,
    wind: vec4<f32>,
    show: vec4<f32>,
    show_at: vec4<f32>,
    lamps: array<vec4<f32>, LAMPS>,
};

struct Village {
    tint: vec4<f32>, // 薄膜的顏色;擺設的 x 是還剩幾成(煙火慢慢散掉);w 擺設那格火把加的亮度
    dome: vec4<f32>, // 薄膜:xyz 村子中間的地面,w 半徑(0 = 這是擺設,z 是 1 的話半透明)
};

@group(3) @binding(0) var<storage, read> u: Voxel;
@group(3) @binding(1) var<uniform> v: Village;

struct In {
    @builtin(position) frag: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(5) color: vec4<f32>,
};

/// 太陽的影子:1 照得到、0 被擋住
fn sun_shadow(wp: vec4<f32>, n: vec3<f32>, frag: vec2<f32>) -> f32 {
    if (view_bindings::lights.n_directional_lights == 0u) {
        return 1.0;
    }
    if ((view_bindings::lights.directional_lights[0].flags & mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u) {
        return 1.0;
    }
    let m = view_bindings::view.view_from_world;
    let view_z = dot(vec4<f32>(m[0].z, m[1].z, m[2].z, m[3].z), wp);
    return shadows::fetch_directional_shadow(0u, wp, n, view_z, frag);
}

fn horizon(rd: vec3<f32>) -> vec3<f32> {
    return mix(u.hor.rgb, u.zen.rgb, clamp(rd.y * 1.6 + 0.25, 0.0, 1.0));
}

/// 離最近的六角形邊多遠(0 在邊上,0.5 在正中間)
fn hexagon(p: vec2<f32>) -> f32 {
    let s = vec2<f32>(1.0, 1.7320508);
    let a = p - s * floor(p / s + 0.5);
    let q = p - s * 0.5;
    let b = q - s * floor(q / s + 0.5);
    let c = abs(select(b, a, dot(a, a) < dot(b, b)));
    return 0.5 - max(dot(c, vec2<f32>(0.5, 0.8660254)), c.x);
}

fn membrane(wp: vec3<f32>, wn: vec3<f32>) -> vec4<f32> {
    let rel = wp - v.dome.xyz;
    let to = u.eye.xyz - wp;
    let dist = length(to);
    let t = u.leaf2.w;
    // 一圈 150 個龜甲,每個大約 3 格寬
    let p = vec2<f32>(atan2(rel.z, rel.x) / 6.2831853 * 150.0, rel.y / 3.0159);
    let e = hexagon(p);
    let line = 1.0 - smoothstep(0.015, 0.05, e);
    let halo = 1.0 - smoothstep(0.0, 0.3, e);
    // 一道一道光慢慢往上流
    let flow = 0.5 + 0.5 * sin(rel.y * 0.55 - t * 1.1 + sin(p.x * 0.7 + t * 0.3) * 0.8);
    let near = 1.0 - smoothstep(4.0, 26.0, dist);
    // 斜斜看過去的地方濃一點:遠遠看得出是一個罩子
    let rim = pow(1.0 - abs(dot(normalize(wn), to / max(dist, 0.001))), 3.0);
    let day = u.hor.w;
    var a = 0.035 + 0.03 * flow + 0.3 * rim;
    a = a + near * (0.07 + 0.42 * line * (0.55 + 0.45 * flow) + 0.12 * halo * flow);
    // 遠的地方融進霧裡,留一點看得出輪廓
    a = a * (1.0 - 0.7 * clamp((dist - u.fog.x) * u.fog.y, 0.0, 1.0) * u.fog.z);
    // 無臉來了(show.w,燈籠熄了多少):跟著燈一起閃,燈全熄的時候整片破掉
    a = a * (1.0 - smoothstep(0.55, 0.95, u.show.w));
    let c = mix(v.tint.rgb, vec3<f32>(1.0), 0.25 + 0.35 * line * near) * (0.62 + 0.38 * day);
    return vec4<f32>(pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2)), a);
}

@fragment
fn fragment(in: In) -> @location(0) vec4<f32> {
    let wp = in.world_position.xyz;
    if (v.dome.w > 0.0) {
        return membrane(wp, in.world_normal);
    }
    // 煙火快散了:一點一點不見
    if (v.tint.x < 1.0 && v.dome.z == 0.0 && fract(sin(dot(floor(in.frag.xy), vec2<f32>(12.9898, 78.233))) * 43758.5453) > v.tint.x) {
        discard;
    }
    let n = normalize(in.world_normal);
    let day = u.hor.w;
    var diff = max(dot(n, u.sun.xyz), 0.0) * (1.0 - u.wx.x) * day * clamp(u.sun.w * 4.0, 0.0, 1.0);
    if (diff > 0.0) {
        diff = diff * sun_shadow(in.world_position, n, in.frag.xy);
    }
    // 燈籠熄了多少:Boss 出場,或在鳥居裡的村子(wx.w)
    let out = max(u.show.w, u.wx.w);
    var lamp = 0.0;
    for (var i = 0u; i < LAMPS; i = i + 1u) {
        let l = u.lamps[i];
        if (l.w <= 0.0) {
            break;
        }
        lamp = max(lamp, 0.9 * clamp(1.0 - distance(l.xyz, wp) / l.w, 0.0, 1.0));
    }
    let br = min(u.zen.w * 0.7 + day * 0.4 + max(v.tint.w * (1.0 - u.show.w), lamp * lamp * 0.9), 1.0);
    var k = br * (0.72 + 0.5 * diff);
    if (in.color.a < 0.5) {
        k = max(k, 1.02 - 0.85 * out); // 自己會亮;Boss 出場時熄掉
    }
    var c = pow(clamp(in.color.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)) * k;
    let dist = distance(u.eye.xyz, wp);
    c = mix(c, horizon((wp - u.eye.xyz) / max(dist, 0.001)), clamp((dist - u.fog.x) * u.fog.y, 0.0, 1.0) * u.fog.z);
    return vec4<f32>(pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2)), select(1.0, v.tint.x, v.dome.z > 0.0));
}
