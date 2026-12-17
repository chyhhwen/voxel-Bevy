// 方塊的打光,照網頁版 GL_FS 的 light() / skyColor() 公式。
// 顏色在「網頁的色彩空間」算(材質原始值),最後轉成線性給 Bevy。

import bevy_pbr::render::mesh_view_bindings as view_bindings;
import bevy_pbr::render::mesh_view_types;
import bevy_pbr::render::shadows;

/// 太陽的影子:1 照得到、0 被擋住(房子、樹、怪物投下來的)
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

struct Voxel {
    sun: vec4<f32>,   // xyz 往太陽的單位向量,w 太陽高度 -1..1
    zen: vec4<f32>,   // 天頂顏色,w 環境光(light)
    hor: vec4<f32>,   // 地平線顏色,w 白天比例(dayf)
    fog: vec4<f32>,   // 霧開始、1/(遠 - 開始)、強度、火把閃爍
    grass: vec4<f32>, // 草的季節色,w 積雪 0..1
    leaf: vec4<f32>,  // 樹葉的季節色,w 有幾成的樹換第二種顏色
    leaf2: vec4<f32>, // 第二種樹葉顏色(春天開花、秋天紅葉),w 時間(秒)
    eye: vec4<f32>,   // 眼睛位置,w 1 = 眼睛在水裡
    cloud: vec4<f32>, // 雲的飄移、門檻、亮度、一天的時間 0..1
    mine: vec4<f32>,  // 正在挖的格子 xyz,w 裂痕那一層(沒在挖是 -1)
};

@group(3) @binding(0) var<uniform> u: Voxel;
@group(3) @binding(1) var tex: texture_2d_array<f32>;
@group(3) @binding(2) var samp: sampler;

struct In {
    @builtin(position) frag: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) uv_b: vec2<f32>,
    @location(5) color: vec4<f32>,
};

const F_GRASS: u32 = 1u;
const F_LEAF: u32 = 2u;
const F_GLOW: u32 = 4u;
const F_SNOW: u32 = 8u;
const F_LAVA: u32 = 16u;
const F_GLOW_A: u32 = 32u;
const F_PLANT: u32 = 64u;
const F_WATER: u32 = 128u;
const F_SKY: u32 = 256u;
const F_GLASS: u32 = 512u;

fn horizon(rd: vec3<f32>) -> vec3<f32> {
    return mix(u.hor.rgb, u.zen.rgb, clamp(rd.y * 1.6 + 0.25, 0.0, 1.0));
}

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}
fn hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
}

fn sky_color(rd: vec3<f32>) -> vec3<f32> {
    var c = horizon(rd);
    let sun = u.sun.xyz;
    let sun_el = u.sun.w;
    let dts = dot(rd, sun);
    let sr = normalize(cross(sun, vec3<f32>(0.0, 0.0, 1.0)));
    let su = cross(sr, sun);
    if (sun_el > -0.06 && dts > 0.0) {
        // 方形的太陽和光暈
        let q = vec2<f32>(dot(rd, sr), dot(rd, su)) / dts;
        if (max(abs(q.x), abs(q.y)) < 0.075) {
            c = vec3<f32>(1.0, 0.98, 0.86);
        } else if (dts > 0.9) {
            var g = (dts - 0.9) / 0.1;
            g = g * g;
            c = c + (vec3<f32>(1.0, 0.933, 0.706) - c) * g * vec3<f32>(0.5, 0.5, 0.4);
        }
    }
    if (sun_el < 0.12 && dts < 0.0) {
        // 方形的月亮,有幾塊暗斑
        let q = vec2<f32>(dot(rd, sr), dot(rd, su)) / -dts;
        if (max(abs(q.x), abs(q.y)) < 0.06) {
            let mq = floor((q / 0.12 + 0.5) * 8.0);
            c = vec3<f32>(0.92, 0.94, 0.98) * select(1.0, 0.78, hash2(mq) < 0.2);
        }
    }
    if (sun_el < 0.06 && rd.y > 0.03) {
        // 星星
        let q = vec3<i32>(rd * 300.0);
        let h = ((q.x * 1836311903) ^ (q.y * 2109839) ^ (q.z * 971)) & 65535;
        if (h < 9) {
            c = c + 0.82 * clamp(-sun_el * 4.0, 0.0, 1.0) * (0.6 + 0.4 * sin(f32(h) * 3.0 + u.cloud.w * 60.0));
        }
    }
    if (rd.y > 0.05) {
        // 雲:天上一個平面
        let cf = u.eye.xz + rd.xz / rd.y * 20.0;
        let nv = sin(cf.x * 0.15 + u.cloud.x) * cos(cf.y * 0.13 - u.cloud.x * 0.5);
        let cb = u.cloud.z;
        c = mix(c, vec3<f32>(cb, cb, cb + 0.024), clamp((nv - u.cloud.y) * 2.0, 0.0, 1.0) * clamp((rd.y - 0.05) * 5.0, 0.0, 1.0));
    }
    return c;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}

@fragment
fn fragment(in: In) -> @location(0) vec4<f32> {
    // 先取材質(要在每個像素都走得到的地方取,之後才能分支)
    let lay = i32(in.uv_b.x + 0.5);
    let s = textureSample(tex, samp, in.uv, lay);
    let flags = u32(in.color.w * 255.0 + 0.5);
    let wp = in.world_position.xyz;
    let rv = wp - u.eye.xyz;
    let dist = max(length(rv), 1e-4);
    let rd = rv / dist;
    if ((flags & F_SKY) != 0u) {
        return vec4<f32>(to_linear(sky_color(rd)), 1.0);
    }
    var n = normalize(in.world_normal);
    let amb = u.zen.w;
    let dayf = u.hor.w;
    let flk = u.fog.w;
    let t = u.leaf2.w;

    var base = s.rgb;
    var alpha = 1.0;
    var glow = (flags & F_GLOW) != 0u;
    let water = (flags & F_WATER) != 0u;
    let glass = (flags & F_GLASS) != 0u;
    if (!water && !glass && s.a < 0.5) {
        discard; // 樹葉、雜草、模型的空隙
    }
    if ((flags & F_LAVA) != 0u) {
        // 岩漿:慢慢流動的紅、橘、黃色帶,一格一格的像素
        let q = floor(in.uv * 16.0);
        let cell = floor(wp - n * 0.01);
        let w = sin(q.x * 0.55 + q.y * 0.35 + (cell.x + cell.z) * 1.7 + t * 1.3)
              + sin(q.y * 0.8 - q.x * 0.25 + cell.z * 0.9 - t * 0.9);
        base = mix(mix(vec3<f32>(0.62, 0.12, 0.03), vec3<f32>(1.0, 0.42, 0.06), step(-0.6, w)), vec3<f32>(1.0, 0.8, 0.3), step(1.1, w));
        glow = true;
    }
    let plant = (flags & F_PLANT) != 0u;
    let grassy = (flags & F_GRASS) != 0u && (n.y > 0.5 || s.g > s.r * 1.15 || plant);
    if (grassy) {
        base = base * u.grass.rgb;
    } else if ((flags & F_LEAF) != 0u) {
        base = base * select(u.leaf.rgb, u.leaf2.rgb, in.uv_b.y < u.leaf.w);
    }
    if (u.grass.w > 0.0 && (flags & F_SNOW) != 0u) {
        // 冬天:每一欄最上面的方塊積雪(屋頂也是)
        let snow = vec3<f32>(0.9, 0.93, 0.97) * (0.95 + 0.08 * hash3(vec3<f32>(floor(in.uv * 16.0), f32(lay))));
        if (n.y > 0.5 || grassy) {
            base = mix(base, snow, u.grass.w);
        } else if ((flags & F_LEAF) != 0u) {
            base = mix(base, snow, u.grass.w * 0.3);
        }
    }
    if ((flags & F_GLOW_A) != 0u && s.a < 0.97) {
        glow = true; // 燈籠的光、龍蛋的花紋
    }

    // ---- 打光:天空 + 太陽(天光擋住的地方沒有太陽)+ 火把 ----
    let torch = in.color.x;
    let skyv = clamp(in.color.y, 0.0, 1.0);
    let ao = in.color.z;
    let an = abs(n);
    let sh = dot(an, vec3<f32>(0.86, 1.0, 0.74)) / (an.x + an.y + an.z);
    var diff = max(dot(n, u.sun.xyz), 0.0);
    if (plant) {
        diff = select(0.0, 0.35 + 0.65 * max(u.sun.y, 0.0), u.sun.w > 0.0);
    }
    diff = diff * smoothstep(0.15, 0.85, skyv);
    if (diff > 0.0) {
        diff = diff * sun_shadow(in.world_position, n, in.frag.xy);
    }
    var c: vec3<f32>;
    if (plant) {
        c = base * (amb * 0.8 * ao + diff * dayf * 0.5 * (0.6 + 0.4 * ao));
    } else {
        c = base * (amb * (0.64 + 0.1 * max(n.y, 0.0)) * sh * ao + diff * dayf * 0.46 * (0.55 + 0.45 * ao));
    }
    let tl = torch * torch * flk;
    c = c + base * tl * vec3<f32>(1.3, 0.82, 0.42) * select(0.5 + 0.5 * ao, 0.85, plant);
    if (glow) {
        c = max(c, base * (1.05 + 0.15 * flk));
    }

    if (glass) {
        alpha = s.a; // 玻璃、紙拉門:材質本身的透明度
    }
    if (water) {
        // 水面:深水色加上波紋反射的天空(越斜看越亮)
        let rn = normalize(vec3<f32>(0.045 * sin(wp.x * 5.1 + t * 1.6) + 0.03 * sin(wp.z * 7.3 - t * 2.2), 1.0,
                                     0.045 * cos(wp.z * 5.7 + t * 1.3) + 0.03 * cos(wp.x * 6.7 + t * 1.9)));
        let wn = select(n, rn, n.y > 0.5);
        let deep = vec3<f32>(0.06, 0.2, 0.32) * (amb * 0.9 + 0.1);
        let f = 0.04 + 0.96 * pow(1.0 - max(dot(-rd, wn), 0.0), 5.0);
        let refl = sky_color(reflect(rd, wn));
        c = mix(mix(deep, c * 0.5 + deep * 0.5, 0.35), refl, f * 0.8);
        let spec = pow(max(dot(reflect(rd, wn), u.sun.xyz), 0.0), 120.0) * dayf;
        c = c + vec3<f32>(spec);
        alpha = mix(0.72, 1.0, f);
    }

    if (u.mine.w >= 0.0 && all(floor(wp - n * 0.001) == u.mine.xyz)) {
        // 正在挖的方塊:裂痕慢慢長出來(網頁版 mark *= 1 - .7 × 裂痕)
        let cr = textureSampleLevel(tex, samp, fract(in.uv), i32(u.mine.w), 0.0).a;
        c = c * (1.0 - 0.7 * cr);
    }
    // 霧:遠的地方變成地平線的顏色
    c = mix(c, horizon(rd), clamp((dist - u.fog.x) * u.fog.y, 0.0, 1.0) * u.fog.z);
    if (u.eye.w > 0.5) {
        // 眼睛在水裡:水把後面的東西吞掉
        c = mix(vec3<f32>(0.06, 0.2, 0.32) * (amb * 0.9 + 0.1), c, exp(-dist * 0.12));
    }
    return vec4<f32>(to_linear(c), alpha);
}
