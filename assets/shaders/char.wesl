// 角色(怪物、動物、村民、其他玩家)的打光:頂點顏色是本來的顏色(已經畫好每面的明暗),
// 再加上太陽照到的那一面變亮、被擋住(影子)的地方不加。周圍的亮度 = min(天光 + 這格火把, 1)(跟方塊一樣算),再乘上 tint.rgb。

import bevy_pbr::render::mesh_view_bindings as view_bindings;
import bevy_pbr::render::mesh_view_types;
import bevy_pbr::render::shadows;

struct Char {
    tint: vec4<f32>, // rgb 乘上亮度的顏色(發怒的 Boss 綠藍變少 = 變紅),w 這格火把加的亮度
};

// 所有角色共用,每幀寫:太陽、天光
const LAMPS: u32 = 8u; // main.rs 的 LAMPS

struct Sky {
    sun: vec4<f32>,  // xyz 往太陽的方向,w 太陽的強度(白天 × 晴天)
    sky: vec4<f32>,  // x 天光
    lamps: array<vec4<f32>, LAMPS>, // 手上的燈:xyz 位置,w 照多遠(0 = 沒有)
    show: vec4<f32>,  // Boss 出場:光的顏色,w 燈籠熄了多少
    show_at: vec4<f32>, // Boss 出場:光在哪,w 照多遠(0 = 沒有)
};

@group(3) @binding(0) var<uniform> u: Char;
@group(3) @binding(1) var<storage, read> s: Sky;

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

@fragment
fn fragment(in: In) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    var diff = max(dot(n, s.sun.xyz), 0.0) * s.sun.w;
    if (diff > 0.0) {
        diff = diff * sun_shadow(in.world_position, n, in.frag.xy);
    }
    // 背光的一面暗一點、照到的一面亮一點(在網頁的色彩空間算,再轉回線性)
    // 手上的燈:跟腳下那格的火把比,用亮的那個
    var lamp = 0.0;
    for (var i = 0u; i < LAMPS; i = i + 1u) {
        let l = s.lamps[i];
        if (l.w <= 0.0) {
            break;
        }
        lamp = max(lamp, 0.9 * clamp(1.0 - distance(l.xyz, in.world_position.xyz) / l.w, 0.0, 1.0));
    }
    let br = min(s.sky.x + max(u.tint.w, lamp * lamp * 0.9), 1.0);
    // Boss 出場的光:照到誰都染上那個顏色
    let sh = clamp(1.0 - distance(s.show_at.xyz, in.world_position.xyz) / max(s.show_at.w, 1e-3), 0.0, 1.0);
    let k = u.tint.rgb * (br * (0.72 + 0.5 * diff) + s.show.rgb * sh * 0.75);
    let c = pow(clamp(in.color.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)) * k;
    return vec4<f32>(pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2)), in.color.a);
}
