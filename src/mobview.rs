//! 怪物、召喚的動物、寵物和野生動物、箭和火球、怪物血條畫在畫面上。
//! 每隻都是實體:sync 把規則那邊新生的生成實體(掛上方塊)、打倒或走掉的拿掉,place 每幀擺。
//! 怪物的樣子照網頁版:一個個方塊,顏色加上花紋、雜訊、臉上的眼睛,先烤進頂點顏色(網頁版在著色器裡每個像素算)。
//! 會動的部分分成小物件:腿和手臂各自一個,繞著接在身上的那一端轉(走路擺動);尾巴、翅膀左右擺;會飄的上下浮。
//! 整隻還會:出手時往前撲、被打時往後仰縮一下、呼吸;Boss 砸地前蹲下、發怒後一閃一閃變紅;打倒了倒下、沉下去才消失。

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

use crate::mobs::{self, ALLY_KINDS, KINDS, Kind};

/// 旗標裡跟動畫有關的位元
const ANIM: u8 = 1 | 4 | 8 | 32;
/// 旗標 64:半透明(霧影腳下的霧)
const CLEAR: u8 = 64;
/// 旗標 128:黏在前一個會擺的方塊上一起動(手上垂下來的繃帶、腳邊的樹根、拳頭)
const STICK: u8 = 128;

/// 角色的材質:頂點顏色當本來的顏色,著色器(assets/shaders/char.wesl)加上太陽和影子
#[derive(ShaderType, Clone, Copy, Default, Debug)]
pub struct CharUniform {
    /// 周圍的亮度(天光 + 火把);發怒的 Boss 綠藍少一點
    pub tint: Vec4,
    /// 往太陽的方向,w 太陽多強(白天 × 晴天)
    pub sun: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct CharMaterial {
    #[uniform(0)]
    pub u: CharUniform,
    /// 半透明的那一份(霧影腳下的霧)
    pub blend: bool,
}

impl CharMaterial {
    pub fn new(blend: bool) -> Self {
        CharMaterial { u: CharUniform { tint: Vec4::ONE, sun: Vec4::ZERO }, blend }
    }
}

impl Material for CharMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/char.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        if self.blend { AlphaMode::Blend } else { AlphaMode::Opaque }
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        true
    }
}

/// 太陽(投影子用的燈;方塊和角色的著色器自己算亮度,只拿它的影子)
#[derive(Component)]
pub struct SunLight;

/// 這時候的太陽:方向、強度(角色的材質用)。陰天、晚上沒有影子
pub fn sun_vec(clock: &crate::Clock) -> Vec4 {
    let (sun_el, dayf, sun) = crate::sun_now(clock.tod);
    let k = (1.0 - clock.look.ov) * dayf * (sun_el * 4.0).clamp(0.0, 1.0);
    Vec3::from_array(sun).extend(k)
}

/// 每幀把太陽擺到現在的方向;太陽在地平線下或陰天就不投影子
pub fn sun_light(clock: Res<crate::Clock>, sun: Single<(&mut Transform, &mut DirectionalLight), With<SunLight>>) {
    let (mut tf, mut dl) = sun.into_inner();
    let s = sun_vec(&clock);
    let on = s.w > 0.02;
    if dl.shadow_maps_enabled != on {
        dl.shadow_maps_enabled = on;
    }
    if on {
        *tf = Transform::default().looking_to(-s.truncate(), Vec3::Y);
    }
}

#[derive(Default)]
struct Buf {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Buf {
    fn quad(&mut self, c: [Vec3; 4], n: Vec3, col: [f32; 3]) {
        self.quad_a(c, n, col, 1.0);
    }
    fn quad_a(&mut self, c: [Vec3; 4], n: Vec3, col: [f32; 3], al: f32) {
        let b = self.pos.len() as u32;
        let lin = Color::srgb(col[0].min(1.0), col[1].min(1.0), col[2].min(1.0)).to_linear();
        for p in c {
            self.pos.push(p.to_array());
            self.nrm.push(n.to_array());
            self.col.push([lin.red, lin.green, lin.blue, al]);
        }
        self.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    /// 剛被打的樣子:顏色往淺紅混 60%(網頁版 mix(base, (1, .5, .5), .6))
    fn hurt(&self) -> Buf {
        let red = Color::srgb(1.0, 0.5, 0.5).to_linear();
        let col = self
            .col
            .iter()
            .map(|c| [c[0] * 0.4 + red.red * 0.6, c[1] * 0.4 + red.green * 0.6, c[2] * 0.4 + red.blue * 0.6, c[3]])
            .collect();
        Buf { pos: self.pos.clone(), nrm: self.nrm.clone(), col, idx: self.idx.clone() }
    }
    fn mesh(self) -> Option<Mesh> {
        if self.idx.is_empty() {
            return None;
        }
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.col);
        m.insert_indices(Indices::U32(self.idx));
        Some(m)
    }
}

/// 平面上的裂縫網:回傳(到最近兩個點的距離差、最近那格的編號 0..1)。差越小越靠近裂縫
fn cracks(s: f32, t: f32, cell: f32, seed: f32) -> (f32, f32) {
    let (gs, gt) = ((s / cell).floor(), (t / cell).floor());
    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0.0);
    for i in -1..=1 {
        for j in -1..=1 {
            let (cs, ct) = (gs + i as f32, gt + j as f32);
            let h1 = hash3(Vec3::new(cs, ct, seed));
            let h2 = hash3(Vec3::new(ct, cs, seed + 7.0));
            let (ps, pt) = ((cs + 0.15 + 0.7 * h1) * cell, (ct + 0.15 + 0.7 * h2) * cell);
            let d = ((ps - s).powi(2) + (pt - t).powi(2)).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = hash3(Vec3::new(cs, ct, seed + 3.0));
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d2 - d1, id)
}

fn hash3(p: Vec3) -> f32 {
    let h = (p.x * 127.1 + p.y * 311.7 + p.z * 74.7).sin() * 43_758.547;
    h - h.floor()
}
fn fract(v: f32) -> f32 {
    v - v.floor()
}

/// 一個方塊的一面:軸 d(0 x、1 y、2 z),s 正面或背面;回傳四個角(逆時針朝外)
fn face_corners(a: Vec3, b: Vec3, d: usize, s: bool) -> ([Vec3; 4], Vec3) {
    let (u, v) = ((d + 1) % 3, (d + 2) % 3);
    let mut n = Vec3::ZERO;
    n[d] = if s { 1.0 } else { -1.0 };
    let w = if s { b[d] } else { a[d] };
    let mk = |pu: f32, pv: f32| {
        let mut p = Vec3::ZERO;
        p[d] = w;
        p[u] = pu;
        p[v] = pv;
        p
    };
    let c = [mk(a[u], a[v]), mk(b[u], a[v]), mk(b[u], b[v]), mk(a[u], b[v])];
    // (u, v, d) 是右手系;背面要反過來
    if s { (c, n) } else { ([c[0], c[3], c[2], c[1]], n) }
}

/// 一面的明暗:頂面最亮、左右兩面最暗,轉角才看得出來
fn shade(n: Vec3) -> f32 {
    if n.x.abs() > 0.5 {
        0.72
    } else if n.y > 0.5 {
        1.0
    } else if n.y < -0.5 {
        0.55
    } else {
        0.88
    }
}

/// 一格的細節(乘在顏色上):幾格一塊的四階色斑、零星的深淺點、每面四周的深色邊、
/// 上亮下暗、貼地的地方更暗。lp:這格中心(模型座標);edge:在這一面的邊上;top:模型的高度
fn detail(lp: Vec3, n: Vec3, edge: bool, top: f32, blobs: bool) -> f32 {
    const TONES: [f32; 4] = [0.84, 0.93, 1.0, 1.07];
    let blob = if blobs { TONES[((hash3((lp * 10.0).floor() + n * 3.0) * 4.0) as usize).min(3)] } else { 1.0 };
    let fine = hash3((lp * 32.0).floor() + n * 7.0);
    let speck = if !blobs {
        1.0
    } else if fine < 0.1 {
        0.86
    } else if fine > 0.95 {
        1.1
    } else {
        1.0
    };
    let rim = if edge { 0.76 } else { 1.0 };
    let grad = if n.y.abs() > 0.5 { 1.0 } else { 0.84 + 0.2 * (lp.y / top.max(0.01)).clamp(0.0, 1.0) };
    let ground = if lp.y < 0.12 && n.y < 0.5 { 0.72 + 2.3 * lp.y } else { 1.0 };
    blob * speck * rim * grad * ground
}

/// 水滴的高度比例(凝膠、凝膠王的模型大約到 1.1 高)
fn top_y(lp: Vec3) -> f32 {
    (lp.y / 1.1).clamp(0.0, 1.0)
}

/// 凝膠的表面:上亮下深、底下一圈深色,左前上一道亮光,零星小泡泡
fn jelly(base: [f32; 3], lp: Vec3, n: Vec3, rel: Vec3, size: Vec3, ty: f32, pf: f32) -> ([f32; 3], bool) {
    let mut c = mul(base, 0.78 + 0.32 * ty);
    if n.y > 0.5 {
        c = mul(c, 1.08);
    } else if n.y < -0.5 {
        c = mul(c, 0.6);
    }
    if lp.y < 0.06 && n.y < 0.5 {
        c = mul(c, 0.8);
    }
    // 左前上:一道斜的亮光
    if n.z > 0.5 && lp.x < 0.0 {
        let (fx, fy) = (rel.x / size.x, rel.y / size.y);
        if size.x > 0.7 && (0.1..0.16).contains(&fx) && fy > 0.5 {
            c = mix(c, [1.0, 1.0, 1.0], 0.4);
        }
    }
    if n.y > 0.5 && lp.x < 0.0 && lp.z > 0.0 && hash3((lp * 10.0).floor()) < 0.4 {
        c = mix(c, [1.0, 1.0, 1.0], 0.25);
    }
    // 小泡泡
    if hash3((lp * 44.0).floor() + n * 3.0 + Vec3::splat(pf)) < 0.018 {
        c = mix(c, [0.95, 1.0, 0.96], 0.55);
    }
    (c, false)
}

fn mul(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| v * k)
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// 寵物、召喚獸(25..=40)的毛、羽毛、鱗片。base 是這塊的調色盤顏色(欄 4 沒有,給白色)。
/// 回傳跟 skin 一樣(顏色、發光、不透明度、細節)
#[allow(clippy::too_many_arguments)]
fn pet_skin(pat: u8, slot: usize, base: [f32; 3], lp: Vec3, n: Vec3, a: Vec3, b: Vec3, along: f32, pf: f32) -> ([f32; 3], bool, f32, u8) {
    let size = b - a;
    let rel = lp - a;
    let (fx, fy, fz) = (rel.x / size.x.max(1e-4), rel.y / size.y.max(1e-4), rel.z / size.z.max(1e-4));
    let side = n.x.abs() > 0.5;
    let front = n.z > 0.5;
    let under = n.y < -0.5;
    // 毛:一小撮一小撮深淺不同,再加幾道細的毛流
    let fur = |c: [f32; 3]| {
        let mut c = mul(c, 0.92 + 0.14 * hash3((lp * 40.0).floor() + n * 3.0));
        if hash3(Vec3::new((along * 60.0).floor(), (lp.y * 22.0).floor(), pf)) < 0.12 {
            c = mul(c, 0.88);
        }
        c
    };
    // 肚子、下巴底下淡一點
    let belly = |c: [f32; 3], k: [f32; 3]| if under { mix(c, k, 0.6) } else { c };
    // 鼻頭:鼻子那塊(小小的、朝前)前面上半中間
    let nose = |c: [f32; 3], dark: [f32; 3]| {
        if front && size.y < 0.17 && size.z > 0.05 && fy > 0.62 && (fx - 0.5).abs() < 0.15 { dark } else { c }
    };
    let crystal = |hi: [f32; 3], lo: [f32; 3]| {
        let k = fract((fx + fy + fz) * 2.0);
        let c = if k < 0.22 { mix(hi, [1.0, 1.0, 1.0], 0.5) } else { mix(lo, hi, (fy).clamp(0.0, 1.0)) };
        (c, true, 1.0, 2)
    };
    match pat {
        // 召喚狗:咖啡色毛、淡色下巴胸口、發紫光的符文項圈,身體兩側有發光的符文
        25 => match slot {
            4 => {
                let cell = fract(along / 0.06);
                let edge = cell < 0.16 || cell > 0.84 || !(0.18..0.82).contains(&fy);
                let mark = (0.35..0.65).contains(&cell) && (0.35..0.65).contains(&fy);
                let c = if edge { [0.36, 0.22, 0.62] } else if mark { [0.95, 0.85, 1.0] } else { [0.66, 0.48, 0.98] };
                (c, true, 1.0, 2)
            }
            0 => {
                if side && size.z > 0.4 {
                    // 符文:一個 5x5 的小字
                    const G: [u32; 2] = [0b01110_00010_00110_00100_01110, 0b10000_10110_10010_11010_00010];
                    let (gu, gv) = ((fz - 0.3) / 0.36, (fy - 0.22) / 0.56);
                    if (0.0..1.0).contains(&gu) && (0.0..1.0).contains(&gv) {
                        let (cx, cy) = ((gu * 5.0) as u32, 4 - (gv * 5.0) as u32);
                        let g = G[if n.x > 0.0 { 0 } else { 1 }];
                        if g >> (24 - (cy * 5 + cx)) & 1 == 1 {
                            return ([0.78, 0.6, 1.0], true, 1.0, 2);
                        }
                    }
                }
                (fur(belly(base, [0.9, 0.8, 0.66])), false, 1.0, 1)
            }
            1 => (nose(fur(base), [0.14, 0.1, 0.09]), false, 1.0, 1),
            _ => (fur(base), false, 1.0, 1),
        },
        // 狐狸(召喚的耳尖、尾巴尖是發光的水晶)
        26 | 37 => match slot {
            4 => crystal([0.72, 0.9, 1.0], [0.36, 0.58, 0.95]),
            0 => {
                let mut c = base;
                if under || (front && size.z > 0.4 && fy < 0.7) {
                    c = [0.96, 0.93, 0.88];
                }
                (fur(c), false, 1.0, 1)
            }
            1 => (nose(fur(base), [0.12, 0.09, 0.08]), false, 1.0, 1),
            _ => (fur(base), false, 1.0, 1),
        },
        // 龍:一片片鱗、淡色肚子、半透明的翅膀
        27 | 40 => match slot {
            3 => {
                let vein = fract(fz * 4.0) < 0.1 || fract((fx + fz) * 3.0) < 0.06;
                let c = if vein { [0.98, 0.78, 1.0] } else { [0.86, 0.52, 0.96] };
                (c, false, if vein { 0.8 } else { 0.55 }, 2)
            }
            2 => (mul(base, 0.95 + 0.1 * fy), false, 1.0, 1),
            1 => {
                let t = if n.y.abs() > 0.5 { lp.z } else { lp.y };
                (mul(base, if fract(t / 0.04) < 0.18 { 0.86 } else { 1.0 }), false, 1.0, 1)
            }
            _ => {
                if under {
                    return (mul(base, 1.25), false, 1.0, 1);
                }
                let (s, t) = if n.y.abs() > 0.5 { (lp.x, lp.z) } else { (along, lp.y) };
                let row = (t / 0.035).floor();
                let off = if (row as i32).rem_euclid(2) == 0 { 0.0 } else { 0.5 };
                let (fu, fv) = (fract(s / 0.035 + off), fract(t / 0.035));
                let id = hash3(Vec3::new(row, (s / 0.035 + off).floor(), pf));
                let mut c = mul(base, 0.9 + 0.2 * id);
                if fv < 0.16 || (fu - 0.5).abs() > 0.45 {
                    c = mul(base, 0.84);
                } else if fv > 0.75 {
                    c = mul(c, 1.08);
                }
                (c, false, 1.0, 1)
            }
        },
        // 狗:蓬蓬的咖啡色毛、藍項圈、金鈴鐺、粉紅舌頭
        28 => match slot {
            4 => ([0.96, 0.5, 0.56], false, 1.0, 1),
            2 => (mul([0.98, 0.78, 0.26], if fy > 0.5 { 1.08 } else { 0.86 }), false, 1.0, 2),
            3 => (base, false, 1.0, 1),
            1 => (nose(fur(base), [0.12, 0.09, 0.08]), false, 1.0, 1),
            _ => {
                let mut c = fur(belly(base, [0.88, 0.74, 0.54]));
                if hash3((lp * 18.0).floor() + n) < 0.2 {
                    c = mul(c, 1.1);
                }
                (c, false, 1.0, 1)
            }
        },
        // 貓:橘色虎斑、白胸口、紅圍巾
        29 => match slot {
            0 => {
                let t = if size.z >= size.y { lp.z } else { lp.y };
                let s = fract(t * 10.0 + 0.2 * (along * 14.0).sin());
                let c = if s < 0.26 && !under { [0.7, 0.36, 0.13] } else { belly(base, [0.96, 0.9, 0.82]) };
                (fur(c), false, 1.0, 1)
            }
            4 => (mul([0.86, 0.14, 0.14], if fract(along * 30.0) < 0.3 { 0.86 } else { 1.0 }), false, 1.0, 1),
            _ => (fur(base), false, 1.0, 1),
        },
        // 雞:白羽毛一排排、紅雞冠、黃嘴黃腳
        30 => match slot {
            0 => {
                let s = fract(lp.y * 22.0 + 0.5 * (fract(along * 12.0) - 0.5).abs());
                (mul(base, if s < 0.16 { 0.84 } else { 1.0 }), false, 1.0, 1)
            }
            _ => (base, false, 1.0, 1),
        },
        // 牛:白底黑斑、粉紅鼻子、金鈴鐺
        31 => match slot {
            0 => {
                let j = Vec3::splat(hash3((lp * 24.0).floor()) * 0.35);
                let spot = hash3((lp * 6.0 + j).floor() + Vec3::new(0.0, 0.0, 3.0)) < 0.34;
                (fur(if spot && !under { [0.17, 0.16, 0.16] } else { base }), false, 1.0, 1)
            }
            2 => {
                let hole = front && fy > 0.35 && fy < 0.7 && ((fx - 0.3).abs() < 0.08 || (fx - 0.7).abs() < 0.08);
                (if hole { [0.42, 0.22, 0.24] } else { base }, false, 1.0, 1)
            }
            4 => (mul([0.98, 0.78, 0.26], if fy > 0.5 { 1.08 } else { 0.84 }), false, 1.0, 2),
            _ => (base, false, 1.0, 1),
        },
        // 兔子:咖啡色毛、白肚子白尾巴、耳朵裡面粉紅
        32 => match slot {
            0 => {
                if front && size.y > 0.2 && size.x < 0.06 && (fx - 0.5).abs() < 0.3 && (0.1..0.9).contains(&fy) {
                    return ([0.94, 0.66, 0.7], false, 1.0, 1);
                }
                (fur(belly(base, [0.94, 0.9, 0.84])), false, 1.0, 1)
            }
            1 => (nose(fur(base), [0.92, 0.56, 0.62]), false, 1.0, 1),
            _ => (fur(base), false, 1.0, 1),
        },
        // 豬:粉紅皮、鼻孔、臉頰紅紅的
        33 => match slot {
            2 => {
                let hole = front && (0.3..0.7).contains(&fy) && ((fx - 0.3).abs() < 0.09 || (fx - 0.7).abs() < 0.09);
                (if hole { [0.48, 0.24, 0.28] } else { base }, false, 1.0, 1)
            }
            _ => {
                let mut c = mul(base, 0.96 + 0.06 * hash3((lp * 30.0).floor() + n));
                if hash3((lp * 16.0).floor() + n * 2.0) < 0.04 {
                    c = mul(c, 0.9);
                }
                (c, false, 1.0, 1)
            }
        },
        // 鴨子:綠頭、白頸圈、咖啡色胸口、灰身體、翅膀上一塊藍
        34 => match slot {
            1 => (mix(base, [0.18, 0.62, 0.42], (fy * 0.6).min(1.0) * if n.y > 0.5 { 1.0 } else { 0.5 }), false, 1.0, 1),
            4 => ([0.97, 0.97, 0.95], false, 1.0, 1),
            0 => {
                if side && size.x < 0.04 {
                    // 翅膀:後面一塊藍色(上下一條白邊)
                    if fz < 0.34 && (0.3..0.7).contains(&fy) {
                        let c = if (0.3..0.38).contains(&fy) || (0.62..0.7).contains(&fy) { [0.96, 0.96, 0.96] } else { [0.2, 0.34, 0.86] };
                        return (c, false, 1.0, 1);
                    }
                    return (fur([0.5, 0.42, 0.34]), false, 1.0, 1);
                }
                let w = fract(lp.y * 40.0 + (along * 30.0).sin() * 0.2);
                (mul(base, if w < 0.2 { 0.88 } else { 1.0 }), false, 1.0, 1)
            }
            _ => (fur(base), false, 1.0, 1),
        },
        // 蜜蜂:毛毛的黃色、黑條紋、半透明翅膀
        35 => match slot {
            2 => {
                let vein = fract(fx * 5.0) < 0.12 || fract(fz * 4.0) < 0.12;
                ([0.88, 0.96, 1.0], false, if vein { 0.75 } else { 0.42 }, 2)
            }
            0 => {
                let stripe = size.z > 0.2 && fract((lp.z - a.z) / 0.09) > 0.5 && !under;
                (fur(if stripe { [0.16, 0.13, 0.11] } else { base }), false, 1.0, 1)
            }
            _ => (base, false, 1.0, 1),
        },
        // 烏龜:龜殼一塊塊、中間淡外圈深、幾點青苔;皮膚淡綠有斑點
        36 => match slot {
            0 => {
                let (s, t) = if n.y.abs() > 0.5 { (lp.x, lp.z) } else { (along, lp.y) };
                let (gap, id) = cracks(s, t, 0.13, pf + n.x * 3.0 + n.z * 5.0);
                let mut c = mul(base, 0.92 + 0.16 * id);
                if gap < 0.012 {
                    c = [0.2, 0.32, 0.17];
                } else if gap > 0.05 {
                    c = mul(c, 1.1);
                }
                if hash3((lp * 30.0).floor() + n) < 0.03 {
                    c = [0.48, 0.62, 0.24];
                }
                (c, false, 1.0, 1)
            }
            2 => (if hash3((lp * 28.0).floor() + n) < 0.18 { mul(base, 0.8) } else { base }, false, 1.0, 1),
            _ => (base, false, 1.0, 1),
        },
        // 貓頭鷹:咖啡色羽毛有淡色斑點、胸口一個個 V 字、臉盤外圈深
        38 => match slot {
            1 => {
                if size.z < 0.04 && size.y > 0.15 && size.x > 0.2 && !side && front && (fx < 0.08 || fx > 0.92 || fy < 0.06) {
                    return ([0.6, 0.44, 0.3], false, 1.0, 1);
                }
                let (cu, cv) = (fract(along / 0.075 + (lp.y / 0.08).floor() * 0.5), fract(lp.y / 0.08));
                let v = (cv - (1.0 - (cu - 0.5).abs() * 1.6)).abs() < 0.16 && cv > 0.35;
                (if v && size.y > 0.25 { [0.5, 0.36, 0.24] } else { base }, false, 1.0, 1)
            }
            0 => {
                let mut c = fur(base);
                if fract(lp.y * 18.0) < 0.16 {
                    c = mul(c, 0.82);
                } else if hash3((lp * 30.0).floor() + n) < 0.1 {
                    c = [0.86, 0.76, 0.6];
                }
                (c, false, 1.0, 1)
            }
            _ => (base, false, 1.0, 1),
        },
        // 鸚鵡:紅身體,翅膀一段紅一段黃一段藍,長尾巴尖端藍色,嘴上半淡
        39 => match slot {
            0 => {
                if side && size.x < 0.04 {
                    let c = if fy > 0.62 { base } else if fy > 0.42 { [0.98, 0.82, 0.2] } else { [0.16, 0.36, 0.86] };
                    return (fur(c), false, 1.0, 1);
                }
                if size.z > 0.2 && size.y < 0.16 {
                    return (fur(if fz < 0.4 { [0.16, 0.36, 0.86] } else { base }), false, 1.0, 1);
                }
                (fur(base), false, 1.0, 1)
            }
            3 => (if fy > 0.5 { [0.88, 0.86, 0.82] } else { [0.22, 0.22, 0.24] }, false, 1.0, 1),
            _ => (base, false, 1.0, 1),
        },
        _ => (base, false, 1.0, 1),
    }
}

/// 照參考圖畫的四種:11 木乃伊的繃帶、12 樹精的樹皮和葉子、13 水滴形的凝膠、14 石燈籠守衛。
/// 顏色欄 4 是這幾種多的一色(藤蔓、氣泡、紫水晶)。
/// lp:這格中心;n:朝外;d:法線的軸;a、b:這塊的兩角;pi:第幾塊;face:臉的那一面;face_part:有臉的那塊(頭)。
/// 回傳(顏色、發光、不透明度、細節:1 不要色斑、2 什麼都不加)
#[allow(clippy::too_many_arguments)]
fn skin(pat: u8, slot: usize, pi: usize, lp: Vec3, n: Vec3, d: usize, a: Vec3, b: Vec3, face: bool, face_part: bool, eyes: bool) -> ([f32; 3], bool, f32, u8) {
    let (u, v) = ((d + 1) % 3, (d + 2) % 3);
    let size = b - a;
    let rel = lp - a;
    let pf = pi as f32;
    // 繞著身體的方向(前面往右、右邊往後……),斜的花紋才接得起來
    let along = if n.z.abs() > 0.5 {
        lp.x * n.z.signum()
    } else if n.x.abs() > 0.5 {
        -lp.z * n.x.signum()
    } else {
        lp.x
    };
    // 臉上兩隻眼睛的位置(跟畫眼睛的地方一樣)
    let (w, hh) = (size.x, size.y);
    let er = w.min(hh) * 0.12;
    let (ex, ey) = ((lp.x - (a.x + b.x) * 0.5).abs() - w * 0.27, lp.y - (a.y + hh * 0.62));
    match pat {
        11 => {
            if slot == 2 {
                return ([0.33, 0.25, 0.18], false, 1.0, 1);
            }
            if face {
                // 眼睛那一排繃帶之間的縫,縫裡兩顆淡金色的眼睛;下面一張暗的嘴
                let ry = rel.y / hh;
                let fx = (lp.x - (a.x + b.x) * 0.5) / w;
                let jag = hash3(Vec3::new((lp.x * 40.0).floor(), pf, 1.0)) * 0.06;
                if ry > 0.5 + jag && ry < 0.76 - jag {
                    if eyes && (0.1..0.3).contains(&fx.abs()) && (0.56..0.7).contains(&ry) {
                        let core = (fx.abs() - 0.2).abs() < 0.05 && (ry - 0.63).abs() < 0.035;
                        return (if core { [1.0, 0.95, 0.62] } else { [1.0, 0.76, 0.26] }, true, 1.0, 2);
                    }
                    return ([0.3, 0.22, 0.15], false, 1.0, 1);
                }
                if eyes && fx.abs() < 0.13 && (0.26..0.34).contains(&ry) {
                    return ([0.24, 0.17, 0.11], false, 1.0, 1);
                }
            }
            let dir = if pi % 2 == 0 { 1.0 } else { -1.0 };
            let wv = if n.y.abs() > 0.5 { (lp.x + lp.z * dir) * 6.0 } else { lp.y * 6.5 + along * 1.8 * dir };
            let band = wv.floor();
            let f = wv - band;
            let tone = [0.94, 0.98, 1.0, 1.03][(hash3(Vec3::new(band, pf, 3.0)) * 4.0) as usize % 4];
            let mut c = mul([0.89, 0.82, 0.67], tone);
            if f < 0.09 {
                c = [0.5, 0.41, 0.3];
            } else if f < 0.2 {
                c = mul(c, 0.85);
            } else if f > 0.88 {
                c = mul(c, 1.06);
            }
            if hash3((lp * 6.0).floor() + n * 5.0 + Vec3::splat(pf)) < 0.06 {
                c = mix(c, [0.66, 0.56, 0.4], 0.45);
            }
            (c, false, 1.0, 1)
        }
        12 => {
            if slot == 4 {
                // 垂下來的金色藤蔓:微微發光,一節一節
                let knot = fract(lp.y * 18.0 + pf * 0.37) < 0.28;
                return (if knot { [0.92, 0.62, 0.18] } else { [1.0, 0.84, 0.34] }, true, 1.0, 2);
            }
            if slot == 1 {
                // 葉子:一小片一小片,深的是縫、亮的是向光的葉子
                let base = [0.42, 0.66, 0.24];
                let big = hash3((lp * 5.0).floor() + n * 2.0);
                let mut c = if big < 0.3 {
                    mix(base, [0.58, 0.74, 0.26], 0.5)
                } else if big > 0.8 {
                    mul(base, 0.82)
                } else {
                    base
                };
                let q = hash3((lp * 12.0).floor() + n * 7.0);
                c = if q < 0.07 {
                    mul(c, 0.6)
                } else if q < 0.3 {
                    mul(c, 0.78)
                } else if q > 0.9 {
                    mix(c, [0.78, 0.9, 0.4], 0.4)
                } else {
                    c
                };
                if n.y < -0.5 {
                    c = mul(c, 0.7);
                }
                return (c, false, 1.0, 1);
            }
            let base = if slot == 2 { [0.38, 0.24, 0.13] } else { [0.5, 0.33, 0.18] };
            if face && eyes {
                // 刻出來的臉:深眼窩裡發光的眼睛、往下彎的嘴
                let (fx, ry) = ((lp.x - (a.x + b.x) * 0.5) / w, rel.y / hh);
                let ax = fx.abs();
                if (0.1..0.32).contains(&ax) && (0.62..0.73).contains(&ry) {
                    if (0.15..0.25).contains(&ax) && (0.645..0.7).contains(&ry) {
                        return ([1.0, 0.86, 0.36], true, 1.0, 2);
                    }
                    return ([0.16, 0.09, 0.05], false, 1.0, 1);
                }
                let mouth = (ax < 0.22 && (0.4..0.46).contains(&ry)) || ((0.16..0.24).contains(&ax) && (0.35..0.42).contains(&ry));
                if mouth {
                    return ([0.18, 0.1, 0.05], false, 1.0, 1);
                }
            } else if face && ex.abs() < er * 1.05 && ey.abs() < er * 1.6 {
                // 眼窩(古樹王:眼睛另外畫)
                return ([0.2, 0.12, 0.06], false, 1.0, 1);
            }
            let moss = |k: f32| mix([0.36, 0.5, 0.18], [0.5, 0.62, 0.24], k);
            let m = hash3((lp * 14.0).floor() + n * 4.0);
            if n.y > 0.5 {
                if m < 0.5 {
                    return (moss(hash3((lp * 24.0).floor())), false, 1.0, 1);
                }
                // 頂面:年輪
                let r = Vec2::new(lp.x - (a.x + b.x) * 0.5, lp.z - (a.z + b.z) * 0.5).length();
                return (if fract(r * 14.0) < 0.3 { [0.55, 0.38, 0.22] } else { [0.68, 0.5, 0.3] }, false, 1.0, 1);
            }
            // 直的樹皮溝,稍微彎;偶爾一道橫的裂
            let g = fract(along * 8.0 + 0.3 * (lp.y * 5.0 + (along * 8.0).floor()).sin());
            let mut c = if g < 0.2 {
                mul(base, 0.6)
            } else if g > 0.82 {
                mul(base, 1.15)
            } else {
                base
            };
            if hash3(Vec3::new((along * 8.0).floor(), (lp.y * 12.0).floor(), pf)) < 0.04 {
                c = mul(base, 0.62);
            }
            if m < 0.03 {
                c = moss(hash3((lp * 24.0).floor()));
            }
            (c, false, 1.0, 1)
        }
        13 => match slot {
            // 凝膠:半透明的一層層果凍,上面亮下面深,左上一道亮光、幾顆小泡泡;頭上兩片嫩芽
            2 => {
                let mut c = [0.36, 0.62, 0.22];
                if size.y < 0.06 && (rel.z / size.z - 0.5).abs() < 0.14 {
                    c = [0.5, 0.74, 0.3];
                }
                (c, false, 1.0, 1)
            }
            _ => {
                let (c, _) = jelly([0.46, 0.84, 0.5], lp, n, rel, size, top_y(lp), pf);
                (c, false, 0.8, 2)
            }
        },
        14 => {
            // 石燈籠守衛:花崗岩鑿出來的燈籠;火袋是 4×3 格的紙窗(發光、木格子);台座和腰上刻捲草紋;頂面、邊上長青苔
            let moss = |p: Vec3| mix([0.36, 0.5, 0.2], [0.52, 0.64, 0.28], hash3((p * 24.0).floor() + n));
            match slot {
                4 => {
                    let (fu, fv) = (rel[u] / size[u], rel[v] / size[v]);
                    let (gu, gv) = if size[u] > size[v] { (4.0, 3.0) } else { (3.0, 4.0) };
                    let frame = !(0.06..0.94).contains(&fu) || !(0.06..0.94).contains(&fv);
                    let grid = fract(fu * gu) < 0.1 || fract(fv * gv) < 0.1;
                    if frame || grid {
                        return ([0.34, 0.22, 0.12], false, 1.0, 2);
                    }
                    let cx = ((fu - 0.5).powi(2) + (fv - 0.5).powi(2)).sqrt();
                    (mix([1.0, 0.86, 0.5], [1.0, 0.66, 0.26], cx * 1.6), true, 1.0, 2)
                }
                2 => (moss(lp), false, 1.0, 1),
                _ => {
                    let mossy = if a.y > 1.3 { 0.55 } else { 0.25 };
                    if n.y > 0.5 && hash3((lp * 14.0).floor()) < mossy {
                        return (moss(lp), false, 1.0, 1);
                    }
                    if n.y.abs() < 0.5 && size.y - rel.y < 0.02 + 0.05 * hash3(Vec3::new((along * 16.0).floor(), pf, 2.0)).powi(3) && hash3(Vec3::new((along * 8.0).floor(), pf, 6.0)) < 0.45 {
                        return (moss(lp), false, 1.0, 1);
                    }
                    let base = if slot == 1 { [0.5, 0.5, 0.47] } else { [0.66, 0.65, 0.6] };
                    let f = hash3((lp * 40.0).floor() + n * 3.0);
                    let mut c = mul(base, 0.94 + 0.1 * hash3((lp * 8.0).floor() + n));
                    if f < 0.07 {
                        c = mul(c, 0.8);
                    } else if f > 0.96 {
                        c = mix(c, [0.95, 0.93, 0.9], 0.3);
                    }
                    if n.y.abs() < 0.5 && size.y - rel.y < 0.02 {
                        c = mul(c, 1.1);
                    }
                    // 台座、腰上的刻紋:四周一圈凹槽,中間一條捲草
                    if slot == 0 && n.z > 0.5 && (0.5..0.8).contains(&a.y) && size.y < 0.3 {
                        let halves = if size.x > 0.8 { 2.0 } else { 1.0 };
                        let (fu, fv) = (fract(rel.x / size.x * halves), rel.y / size.y);
                        let groove = (0.08..0.13).contains(&fu) || (0.87..0.92).contains(&fu) || (0.14..0.22).contains(&fv) || (0.78..0.86).contains(&fv);
                        let inside = (0.13..0.87).contains(&fu) && (0.22..0.78).contains(&fv);
                        let wave = (fv - 0.5 - 0.17 * (fu * std::f32::consts::TAU * 1.5).sin()).abs() < 0.07;
                        let curl = inside && (((fu - 0.3).powi(2) + (fv - 0.5).powi(2)).sqrt() - 0.12).abs() < 0.035;
                        if groove || (inside && (wave || curl)) {
                            c = mul(base, 0.68);
                        }
                    }
                    (c, false, 1.0, 1)
                }
            }
        }
        15 => {
            // 怪物:淡紫色的皮、深紫的角和護腕、金色背心(V 領)、深灰色的皮甲裙;臉上深眼窩發黃光、眉毛、笑的嘴
            let (fx, ry) = ((lp.x - (a.x + b.x) * 0.5) / size.x, rel.y / size.y);
            match slot {
                1 => {
                    let mut c = mul([0.42, 0.25, 0.55], 0.94 + 0.1 * hash3((lp * 16.0).floor() + n));
                    if n.y.abs() < 0.5 && size.y < 0.12 && (ry < 0.18 || ry > 0.82) {
                        c = mul(c, 0.72);
                    }
                    (c, false, 1.0, 1)
                }
                2 => {
                    // 一片片皮甲:邊亮、中間暗,直的摺痕,鉚釘
                    let (eu, ev) = (rel[u].min(size[u] - rel[u]), rel[v].min(size[v] - rel[v]));
                    let mut c = mul([0.29, 0.29, 0.33], 0.92 + 0.12 * hash3((lp * 18.0).floor() + n));
                    if fract(along * 22.0) < 0.18 {
                        c = mul(c, 0.8);
                    }
                    if eu.min(ev) < 0.018 {
                        c = [0.47, 0.47, 0.52];
                    }
                    if n.z > 0.5 && size.y > 0.1 && ry > 0.8 && fract(along * 10.0) < 0.2 && fract(along * 10.0) > 0.08 {
                        c = [0.62, 0.6, 0.56];
                    }
                    (c, false, 1.0, 1)
                }
                4 => {
                    // 背心:金色、斜的針腳、下襬深一點;前面 V 領露出皮膚
                    if n.z > 0.5 && lp.y > 1.0 && lp.x.abs() < (lp.y - 1.0) * 0.55 {
                        return (mul([0.76, 0.52, 0.8], 0.96), false, 1.0, 1);
                    }
                    let mut c = mul([0.93, 0.72, 0.32], 0.94 + 0.1 * hash3((lp * 14.0).floor() + n));
                    if fract((along + lp.y) * 26.0) < 0.1 {
                        c = mul(c, 0.88);
                    }
                    if n.y.abs() < 0.5 && ry < 0.08 {
                        c = mul(c, 0.78);
                    }
                    if n.z > 0.5 && lp.y > 1.0 && (lp.x.abs() - (lp.y - 1.0) * 0.55).abs() < 0.02 {
                        c = mul(c, 0.7);
                    }
                    (c, false, 1.0, 1)
                }
                _ => {
                    let mut c = mul([0.76, 0.52, 0.8], 0.95 + 0.08 * hash3((lp * 6.0).floor() + n * 3.0));
                    if face && eyes {
                        let ax = fx.abs();
                        let brow = 0.69 + (ax - 0.12) * 0.28;
                        if (0.1..0.36).contains(&ax) && (ry - brow).abs() < 0.028 {
                            return ([0.32, 0.18, 0.38], false, 1.0, 1);
                        }
                        if (0.12..0.34).contains(&ax) && (0.52..0.65).contains(&ry) {
                            if (0.19..0.27).contains(&ax) && (0.55..0.62).contains(&ry) {
                                return ([1.0, 0.92, 0.45], true, 1.0, 2);
                            }
                            return ([0.16, 0.1, 0.2], false, 1.0, 1);
                        }
                        if ax < 0.2 && (ry - (0.3 + 1.3 * fx * fx)).abs() < 0.025 {
                            return ([0.3, 0.16, 0.34], false, 1.0, 1);
                        }
                    }
                    // 腳趾:腳尖前面幾條縫
                    if size.y < 0.08 && n.z > 0.5 && fract(fx * 4.0 + 0.5) < 0.12 {
                        c = mul(c, 0.7);
                    }
                    // 耳朵裡面深一點
                    if size.x < 0.1 && size.y < 0.16 && b.y > 1.3 && n.z > 0.5 && (0.2..0.8).contains(&ry) {
                        c = mul(c, 0.78);
                    }
                    (c, false, 1.0, 1)
                }
            }
        }
        16 => {
            // 稻草弓手:稻草紮的手腳和頭(膝蓋、腳踝、手腕綁麻繩)、縫線的臉、藍染刺子繡短褂(白點、淡色衣領)、
            // 金黃草繩腰帶、竹編斗笠、木弓、木箭筒
            let (fx, ry) = ((lp.x - (a.x + b.x) * 0.5) / size.x, rel.y / size.y);
            match slot {
                1 => {
                    let mut c = mul([0.21, 0.28, 0.48], 0.95 + 0.08 * hash3((lp * 9.0).floor() + n));
                    let (s2, t2) = if n.y.abs() > 0.5 { (lp.x, lp.z) } else { (along, lp.y) };
                    let (fu, fv) = (fract(s2 * 14.0 + (t2 * 14.0).floor() * 0.5), fract(t2 * 14.0));
                    if fu < 0.24 && fv < 0.24 {
                        c = [0.82, 0.84, 0.86];
                    }
                    if n.z > 0.5 && size.x > 0.3 && lp.y > 0.86 && (lp.x.abs() - (lp.y - 0.86) * 0.55).abs() < 0.03 {
                        c = [0.5, 0.6, 0.78];
                    }
                    if n.y.abs() < 0.5 && ry < 0.05 {
                        c = mul(c, 0.75);
                    }
                    (c, false, 1.0, 1)
                }
                2 => {
                    if size.x < 0.06 {
                        // 木弓:紅棕色,中間握把纏布
                        let mut c = mul([0.52, 0.28, 0.16], 0.92 + 0.12 * hash3((lp * 20.0).floor() + n));
                        if (0.86..1.0).contains(&lp.y) {
                            c = if fract(lp.y * 60.0) < 0.5 { [0.3, 0.22, 0.16] } else { [0.42, 0.32, 0.22] };
                        }
                        return (c, false, 1.0, 1);
                    }
                    // 箭筒:木頭,一節一節,上緣深
                    let mut c = mul([0.55, 0.36, 0.2], 0.92 + 0.12 * hash3((lp * 14.0).floor() + n));
                    if fract(lp.y * 9.0) < 0.12 || size.y - rel.y < 0.03 {
                        c = mul(c, 0.7);
                    }
                    (c, false, 1.0, 1)
                }
                4 => {
                    // 細的是弓弦,箭筒上面的是箭(箭羽白),其他是金黃草繩
                    if size.x < 0.016 {
                        return ([0.92, 0.9, 0.82], false, 1.0, 2);
                    }
                    if lp.z < -0.14 && a.y > 1.2 {
                        return (if lp.y > 1.38 { [0.92, 0.92, 0.9] } else { [0.55, 0.4, 0.22] }, false, 1.0, 2);
                    }
                    let tw = fract(along * 30.0 + lp.y * 30.0) < 0.4;
                    (if tw { [0.72, 0.54, 0.22] } else { [0.9, 0.74, 0.36] }, false, 1.0, 1)
                }
                _ => {
                    if lp.y > 1.42 {
                        // 竹編斗笠:頂面斜的編織,側面一圈圈,底下深
                        let k = ((lp.x + lp.z) * 34.0).floor() + ((lp.x - lp.z) * 34.0).floor();
                        let mut c = if (k as i32).rem_euclid(2) == 0 { [0.86, 0.7, 0.42] } else { [0.74, 0.58, 0.32] };
                        if n.y.abs() < 0.5 {
                            c = if fract(along * 30.0) < 0.35 { [0.7, 0.55, 0.3] } else { [0.84, 0.68, 0.4] };
                        }
                        if n.y < -0.5 {
                            c = mul(c, 0.6);
                        }
                        return (c, false, 1.0, 1);
                    }
                    let k = hash3(Vec3::new((along * 34.0).floor(), pf, if n.y.abs() > 0.5 { 9.0 } else { 3.0 }));
                    let mut c = mul([0.86, 0.7, 0.4], 0.84 + 0.28 * k);
                    if n.y.abs() > 0.5 {
                        c = mul([0.8, 0.64, 0.36], 0.85 + 0.3 * hash3((lp * 30.0).floor()));
                    }
                    // 手腳綁麻繩:腳的膝蓋、腳踝,手的手腕
                    if size.x < 0.16 && size.y > 0.3 {
                        let ties: &[f32] = if a.y < 0.05 { &[0.09, 0.28] } else { &[a.y + 0.07] };
                        if ties.iter().any(|t| (lp.y - t).abs() < 0.022) {
                            c = [0.5, 0.36, 0.2];
                        }
                    }
                    if face_part {
                        // 臉:麻布似的平,黑扣子眼睛、縫起來的笑嘴、右臉一道縫線
                        c = mul([0.82, 0.66, 0.4], 0.9 + 0.12 * hash3(Vec3::new((lp.x * 50.0).floor(), (lp.y * 8.0).floor(), pf)));
                        if face && eyes {
                            let ax = fx.abs();
                            if (0.16..0.3).contains(&ax) && (0.5..0.62).contains(&ry) {
                                return ([0.12, 0.09, 0.07], false, 1.0, 1);
                            }
                            let curve = 0.28 + 1.4 * fx * fx;
                            if ax < 0.22 && (ry - curve).abs() < 0.026 {
                                return ([0.28, 0.18, 0.1], false, 1.0, 1);
                            }
                            if ax < 0.22 && fract(fx * 12.0) < 0.22 && (ry - curve).abs() < 0.06 {
                                return ([0.36, 0.24, 0.14], false, 1.0, 1);
                            }
                            if (0.26..0.42).contains(&fx) && ((ry - 0.36).abs() < 0.018 || (fract(fx * 18.0) < 0.3 && (ry - 0.36).abs() < 0.045)) {
                                return ([0.36, 0.24, 0.14], false, 1.0, 1);
                            }
                        }
                    }
                    (c, false, 1.0, 1)
                }
            }
        }
        17 => {
            // 霧影:暗石藍的破舊披風,一層層、邊上淡一點,越下面越暗;帽兜裡一片黑,中間一隻亮黃的眼睛;底下飄著霧
            match slot {
                3 => {
                    let (fu, fv) = (rel.x / size.x - 0.5, rel.y / size.y - 0.5);
                    let dd = (fu * fu + fv * fv).sqrt();
                    (mix([1.0, 0.96, 0.7], [1.0, 0.74, 0.22], (dd * 2.2).min(1.0)), true, 1.0, 2)
                }
                2 => ([0.04, 0.045, 0.07], false, 1.0, 2),
                1 => {
                    let k = hash3((lp * 20.0).floor() + n);
                    ([0.66 + 0.1 * k, 0.74 + 0.08 * k, 0.9], false, 0.5, 2)
                }
                _ => {
                    let fold = fract(along * 9.0 + 0.2 * (lp.y * 4.0).sin());
                    let mut c = mul([0.3, 0.32, 0.4], if fold < 0.25 { 0.76 } else { 0.95 + 0.1 * hash3((lp * 16.0).floor() + n) });
                    if n.y.abs() < 0.5 && (rel.y < 0.022 || size.y - rel.y < 0.022) {
                        c = [0.5, 0.54, 0.64];
                    }
                    if lp.y < 0.7 {
                        c = mul(c, 0.66 + 0.34 * (lp.y / 0.7).clamp(0.0, 1.0));
                    }
                    if n.y > 0.5 {
                        c = mul(c, 1.12);
                    }
                    (c, false, 1.0, 1)
                }
            }
        }
        18 => {
            // 熔岩怪:深色火山岩一塊一塊,中間是發光的岩漿裂縫;眼睛、嘴巴、拳頭底下的指節發光
            let (fx, ry) = ((lp.x - (a.x + b.x) * 0.5) / size.x, rel.y / size.y);
            if face && eyes {
                let ax = fx.abs();
                if (0.12..0.33).contains(&ax) && (0.55..0.67).contains(&ry) {
                    return (if (0.62..0.67).contains(&ry) { [1.0, 0.6, 0.15] } else { [1.0, 0.86, 0.36] }, true, 1.0, 2);
                }
                if ax < 0.28 && (0.2..0.33).contains(&ry) {
                    let tooth = fract(fx * 7.0) < 0.35 && (ry > 0.29 || ry < 0.235);
                    return (if tooth { [0.2, 0.16, 0.16] } else { [1.0, 0.56, 0.12] }, !tooth, 1.0, 2);
                }
            }
            if slot == 1 && b.y < 0.75 && a.y > 0.1 && n.y.abs() < 0.5 && ry < 0.13 {
                let gap = fract(along * 11.0) < 0.22;
                return (if gap { [0.2, 0.16, 0.16] } else { [1.0, 0.66, 0.2] }, !gap, 1.0, 2);
            }
            let (s2, t2) = if n.y.abs() > 0.5 { (lp.x, lp.z) } else { (along, lp.y) };
            let (gap, id) = cracks(s2, t2, 0.3, pf * 0.37 + n.x * 3.0 + n.z * 5.0 + n.y * 7.0);
            if gap < 0.02 {
                let hot = (1.0 - gap / 0.02).clamp(0.0, 1.0);
                return (mix([0.95, 0.3, 0.05], [1.0, 0.7, 0.2], hot), true, 1.0, 2);
            }
            let base = if slot == 1 { [0.22, 0.19, 0.19] } else { [0.3, 0.26, 0.25] };
            let mut c = mul(base, 0.86 + 0.26 * id);
            if gap < 0.036 {
                c = mix(c, [0.5, 0.16, 0.08], 0.5);
            }
            (c, false, 1.0, 1)
        }
        19 => {
            // 雪怪:白毛一層層往下垂;臉、爪子、腳趾是岩藍色的皮;頭上、肩上長冰晶(微亮);象牙色的獠牙
            let (fx, ry) = ((lp.x - (a.x + b.x) * 0.5) / size.x, rel.y / size.y);
            match slot {
                2 => {
                    let facet = fract((rel[u] + rel[v]) * 18.0) < 0.35;
                    return (if facet { [0.82, 0.95, 1.0] } else { [0.56, 0.82, 0.98] }, true, 1.0, 2);
                }
                4 => return ([0.96, 0.92, 0.78], false, 1.0, 2),
                1 => {
                    if face && eyes {
                        let ax = fx.abs();
                        if (0.16..0.34).contains(&ax) && (0.6..0.74).contains(&ry) {
                            return ([1.0, 0.86, 0.3], true, 1.0, 2);
                        }
                        if (0.04..0.12).contains(&ax) && (0.44..0.5).contains(&ry) {
                            return ([0.16, 0.18, 0.22], false, 1.0, 1);
                        }
                        if ax < 0.32 && (0.22..0.3).contains(&ry) {
                            return ([0.14, 0.15, 0.2], false, 1.0, 1);
                        }
                    }
                    let mut c = mul([0.42, 0.5, 0.6], 0.94 + 0.1 * hash3((lp * 14.0).floor() + n));
                    if b.y < 0.6 && size.y < 0.12 && n.y.abs() < 0.5 {
                        // 爪尖亮一點
                        c = mul(c, if ry < 0.4 { 1.2 } else { 0.9 });
                    }
                    (c, false, 1.0, 1)
                }
                _ => {
                    let mut c = [0.95, 0.96, 0.98];
                    if n.y > 0.5 && b.y > 1.2 && hash3((lp * 12.0).floor()) < 0.3 {
                        return ([0.72, 0.88, 1.0], false, 1.0, 1);
                    }
                    if n.y.abs() < 0.5 {
                        let dy = b.y - lp.y;
                        let col = (along * 14.0).floor();
                        let mut shade = 0;
                        for (tier, start) in [(0.0, 0.0), (1.0, 0.42)] {
                            if tier > 0.0 && size.y < 0.6 {
                                continue;
                            }
                            let len = 0.1 + 0.22 * hash3(Vec3::new(col, tier, pf));
                            let dd = dy - start;
                            if dd >= len && dd < len + 0.035 {
                                shade = 2;
                            } else if dd >= len + 0.035 && shade == 0 {
                                shade = 1;
                            } else if dd >= 0.0 && dd < len {
                                shade = 0;
                            }
                        }
                        if shade == 2 {
                            c = [0.68, 0.76, 0.86];
                        } else if shade == 1 {
                            c = [0.87, 0.9, 0.95];
                        }
                    }
                    if hash3((lp * 14.0).floor() + n * 2.0) < 0.12 {
                        c = mul(c, 0.96);
                    }
                    (c, false, 1.0, 1)
                }
            }
        }
        20 => match slot {
            // 凝膠王:大一號的水滴,深綠一點,頭上金皇冠鑲紅藍寶石
            0 => {
                let (c, _) = jelly([0.42, 0.78, 0.4], lp, n, rel, size, top_y(lp), pf);
                (c, false, 1.0, 2)
            }
            1 => ([0.3, 0.6, 0.3], false, 1.0, 1),
            4 => ([0.8, 0.98, 0.74], false, 1.0, 2),
            _ => {
                let gold = [0.96, 0.74, 0.22];
                let mut c = mul(gold, 0.95 + 0.1 * hash3((lp * 20.0).floor() + n));
                if n.y > 0.5 {
                    c = mul(c, 1.08);
                } else if n.y < -0.5 {
                    c = mul(c, 0.7);
                } else if size.y > 0.1 {
                    // 皇冠的圈:上下兩條深的邊,中間一顆顆寶石
                    let ry = rel.y / size.y;
                    if !(0.14..0.86).contains(&ry) {
                        c = mul(gold, 0.72);
                    } else {
                        let k = along / 0.13;
                        let (cell, fu) = (k.floor(), fract(k));
                        if (0.3..0.7).contains(&fu) && (0.3..0.7).contains(&ry) {
                            c = if (cell as i32).rem_euclid(2) == 0 { [0.86, 0.12, 0.2] } else { [0.18, 0.5, 0.95] };
                            if fu < 0.42 && ry > 0.55 {
                                c = mix(c, [1.0, 1.0, 1.0], 0.5);
                            }
                        }
                    }
                }
                (c, false, 1.0, 2)
            }
        },
        21 => {
            // 古樹王:樹精的樹皮和葉子,胸口一個發綠光的螺旋
            if slot == 4 {
                let (fu, fv) = (rel[u] / size[u] - 0.5, rel[v] / size[v] - 0.5);
                if n.z < 0.5 {
                    return ([0.2, 0.42, 0.14], true, 1.0, 2);
                }
                let r = fu.abs().max(fv.abs());
                let ring = (r * 7.0).floor() as i32;
                // 方形螺旋:每一圈留一個缺口,缺口位置跟著圈數轉
                let gap = match ring % 4 {
                    0 => fu > 0.0 && fv.abs() < 0.12,
                    1 => fv > 0.0 && fu.abs() < 0.12,
                    2 => fu < 0.0 && fv.abs() < 0.12,
                    _ => fv < 0.0 && fu.abs() < 0.12,
                };
                let line = ring % 2 == 1 && !gap;
                return (if line { [0.6, 1.0, 0.42] } else { [0.12, 0.36, 0.1] }, true, 1.0, 2);
            }
            let (c, g, al, mode) = skin(12, slot, pi, lp, n, d, a, b, face, face_part, eyes);
            if slot == 0 && n.y.abs() < 0.5 && hash3((lp * 10.0).floor() + n * 4.0) < 0.035 {
                return (mix([0.34, 0.5, 0.18], [0.5, 0.62, 0.24], hash3((lp * 24.0).floor())), false, 1.0, 1);
            }
            (c, g, al, mode)
        }
        22 => {
            // 沙漠法老:繃帶身體、藍金條紋的頭巾和鬍子、金項圈和腰帶、藍色前襬
            let gold = [0.96, 0.76, 0.24];
            let blue = [0.14, 0.3, 0.74];
            match slot {
                1 => {
                    let t = if n.y.abs() > 0.5 { lp.z * 12.0 } else { lp.y * 14.0 };
                    let c = if fract(t) < 0.5 { blue } else { gold };
                    (mul(c, if n.y < -0.5 { 0.7 } else { 1.0 }), false, 1.0, 2)
                }
                2 => {
                    let mut c = gold;
                    if size.x > 0.3 && n.y.abs() < 0.5 {
                        let ry = rel.y / size.y;
                        if (0.38..0.62).contains(&ry) && fract(along * 9.0) < 0.6 {
                            c = blue;
                        } else if ry < 0.14 || ry > 0.86 {
                            c = mul(gold, 0.74);
                        }
                    }
                    (mul(c, if n.y < -0.5 { 0.7 } else { 1.0 }), false, 1.0, 2)
                }
                4 => {
                    let (fu, fv) = (rel.x / size.x, rel.y / size.y);
                    let c = if fu < 0.16 || fu > 0.84 || fv > 0.86 || (0.44..0.56).contains(&fu) { gold } else { blue };
                    (c, false, 1.0, 2)
                }
                _ => skin(11, 0, pi, lp, n, d, a, b, face, face_part, eyes),
            }
        }
        23 => {
            // 熔岩巨獸:熔岩怪的岩石和裂縫,背上一排發光的火焰
            if slot == 2 {
                let t = rel.y / size.y;
                let h = hash3((lp * 18.0).floor() + n * 3.0) * 0.18;
                return (mix([0.92, 0.26, 0.04], [1.0, 0.6, 0.14], (t + h).min(1.0)), true, 1.0, 2);
            }
            skin(18, slot, pi, lp, n, d, a, b, face, face_part, eyes)
        }
        24 => {
            // 冰霜巨人:淡藍的石塊、頂面積雪往下滴、胸口發光的藍水晶、頭上冰皇冠
            match slot {
                4 => {
                    let (fu, fv) = (rel[u] / size[u], rel[v] / size[v]);
                    let c = if !(0.12..0.88).contains(&fu) || !(0.12..0.88).contains(&fv) {
                        [0.12, 0.3, 0.58]
                    } else if fract((fu + fv) * 3.0) < 0.2 {
                        [0.72, 0.94, 1.0]
                    } else {
                        [0.3, 0.66, 0.98]
                    };
                    (c, true, 1.0, 2)
                }
                2 => {
                    let k = fract((rel[u] / size[u] + rel[v] / size[v]) * 2.0);
                    let c = if k < 0.25 { [0.86, 0.97, 1.0] } else if k > 0.8 { [0.5, 0.76, 0.94] } else { [0.64, 0.87, 0.98] };
                    (c, false, 1.0, 2)
                }
                _ => {
                    let snow = |p: Vec3| mix([0.9, 0.94, 0.98], [0.98, 0.99, 1.0], hash3((p * 24.0).floor() + n));
                    if n.y > 0.5 && !face_part && hash3((lp * 16.0).floor()) < 0.85 {
                        return (snow(lp), false, 1.0, 1);
                    }
                    if n.y.abs() < 0.5 && !face_part {
                        let drip = 0.03 + hash3(Vec3::new((along * 18.0).floor(), pf, 5.0)).powi(2) * 0.16;
                        if b.y - lp.y < drip && size.y > 0.2 {
                            return (snow(lp), false, 1.0, 1);
                        }
                    }
                    if hash3((lp * 12.0).floor() + n * 2.0) < 0.02 {
                        return (snow(lp), false, 1.0, 1);
                    }
                    let base = if slot == 1 { [0.64, 0.75, 0.87] } else { [0.76, 0.86, 0.95] };
                    let (s, t) = if n.y.abs() > 0.5 { (lp.x, lp.z) } else { (along, lp.y) };
                    let row = (t / 0.2).floor();
                    let off = if (row as i32).rem_euclid(2) == 0 { 0.0 } else { 0.13 };
                    let col = ((s + off) / 0.26).floor();
                    let (fu, fv) = (fract((s + off) / 0.26), fract(t / 0.2));
                    let id = hash3(Vec3::new(row, col, pf + n.x * 3.0 + n.z * 5.0 + n.y * 7.0));
                    let mut c = mul(base, 0.9 + id * 0.18);
                    if fu < 0.05 || fv < 0.07 {
                        c = mul(base, 0.74);
                    } else if fv > 0.86 {
                        c = mul(c, 1.05);
                    } else if id < 0.35 && (fu - 0.2 - fv * 0.6 + id).abs() < 0.06 {
                        c = mul(base, 0.74);
                    }
                    (c, false, 1.0, 1)
                }
            }
        }
        _ => ([1.0; 3], false, 1.0, 0),
    }
}

/// 烤一種怪物的網格:每組動畫一份(一般的、發光的)。
/// pet:召喚的動物(網頁版寵物的畫法:眼睛小一點、一定是畫的,小龍的眼睛發光;花紋 5 鱗片和肚子、6 尾巴尖)
pub(crate) fn bake(kd: &Kind, pet: bool) -> Vec<(Joint, [Option<Mesh>; 6])> {
    // 會擺的方塊(旗標 1、8)一塊一組,繞自己的關節轉;其他照動畫旗標併在一起
    let mut groups: HashMap<(u8, u16), (Buf, Buf, Buf, Vec3, f32, bool)> = HashMap::new();
    // 最近一個會擺的方塊(旗標 128 的黏在它上面)
    let mut last = None;
    // 沒用 32 自己排好左右腳的(兩隻腳的怪物):左右腳反著擺,手臂跟同一邊的腳反著擺
    let auto = !kd.parts.iter().any(|p| (p[7] as u8) & 32 != 0);
    let top = kd.h();
    let res = if matches!(kd.pat, 25..=40) { 64.0 } else if matches!(kd.pat, 8..=24) { 48.0 } else { 32.0 };
    let pal = |slot: usize| -> ([f32; 3], bool) {
        let c = kd.pal[slot];
        ([c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0], c[3] == 1)
    };
    for (pi, p) in kd.parts.iter().enumerate() {
        let (a, b) = (Vec3::new(p[0], p[1], p[2]), Vec3::new(p[3], p[4], p[5]));
        let (cslot, fl) = (p[6] as usize, p[7] as u8);
        let (key, pivot) = if let (true, Some(k)) = (fl & STICK != 0, last) {
            (k, Vec3::ZERO)
        } else if fl & 1 != 0 {
            // 腿、手臂:上面那一端的中間
            ((fl & ANIM, pi as u16), Vec3::new((a.x + b.x) * 0.5, b.y, (a.z + b.z) * 0.5))
        } else if fl & 8 != 0 {
            // 尾巴、翅膀:靠身體中間那一端
            ((fl & ANIM, pi as u16), Vec3::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5, 0f32.clamp(a.z, b.z)))
        } else {
            ((fl & ANIM, u16::MAX), Vec3::ZERO)
        };
        let sign = if fl & 32 != 0 {
            -1.0
        } else if auto && fl & 1 != 0 {
            let side = if pivot.x < 0.0 { -1.0 } else { 1.0 };
            if a.y < 0.05 { side } else { -side * 0.7 }
        } else {
            1.0
        };
        if fl & (1 | 8) != 0 {
            last = Some(key);
        }
        // 會擺的、不是貼地的那種:手臂(出手、Boss 跳起來時會舉起來)
        let arm = fl & 1 != 0 && fl & STICK == 0 && a.y >= 0.05;
        let (lit, glow, clear, _, _, _) = groups.entry(key).or_insert_with(|| (Buf::default(), Buf::default(), Buf::default(), pivot, sign, arm));
        for d in 0..3 {
            for s in [false, true] {
                let (_, n) = face_corners(a, b, d, s);
                let (u, v) = ((d + 1) % 3, (d + 2) % 3);
                let nu = ((b[u] - a[u]) * res).ceil().max(1.0) as i32;
                let nv = ((b[v] - a[v]) * res).ceil().max(1.0) as i32;
                for iu in 0..nu {
                    for iv in 0..nv {
                        let lo = |k: usize, i: i32, nn: i32| a[k] + (b[k] - a[k]) * i as f32 / nn as f32;
                        let (mut ca, mut cb) = (a, b);
                        ca[u] = lo(u, iu, nu);
                        cb[u] = lo(u, iu + 1, nu);
                        ca[v] = lo(v, iv, nv);
                        cb[v] = lo(v, iv + 1, nv);
                        let mut lp = (ca + cb) * 0.5;
                        lp[d] = if s { b[d] } else { a[d] };
                        if kd.pat >= 11 {
                            let face = fl & 16 != 0 && d == 2 && s;
                            let (c, g, al, mode) = if matches!(kd.pat, 25..=40) {
                                let base = if cslot < 4 { pal(cslot).0 } else { [1.0; 3] };
                                let along = if n.x.abs() > 0.5 { lp.z } else { lp.x };
                                pet_skin(kd.pat, cslot, base, lp, n, a, b, along, pi as f32)
                            } else {
                                skin(kd.pat, cslot, pi, lp, n, d, a, b, face, fl & 16 != 0, kd.pal[3][3] == 3)
                            };
                            let edge = nu >= 3 && nv >= 3 && (iu == 0 || iu == nu - 1 || iv == 0 || iv == nv - 1);
                            let k = if mode == 2 { 1.0 } else { detail(lp, n, edge, top, mode == 0) };
                            let (q, _) = face_corners(ca, cb, d, s);
                            if g {
                                glow.quad(q, n, c.map(|v| v * k * 1.1));
                            } else if fl & CLEAR != 0 {
                                clear.quad_a(q, n, c.map(|v| v * k * shade(n)), al);
                            } else {
                                lit.quad(q, n, c.map(|v| v * k * shade(n)));
                            }
                            continue;
                        }
                        let mut slot = cslot;
                        let mut scale = 1.0;
                        if slot == 0 && kd.pat == 5 {
                            if n.y < -0.5 {
                                slot = 2;
                            } else if ((lp.x * 14.0).floor() + (lp.y * 14.0).floor() + (lp.z * 14.0).floor()) as i32 % 2 == 0 {
                                scale = 0.88;
                            }
                        }
                        if slot == 0 && kd.pat == 6 && fl & 8 != 0 && lp.z < a.z + (b.z - a.z) * 0.3 {
                            slot = 1;
                        }
                        if slot == 0 {
                            let alt = match kd.pat {
                                4 => fract(lp.x * 7.0) < 0.16 || fract(lp.z * 7.0) < 0.16,
                                8 => fl == 0 && fract(lp.y * 12.0) < 0.35,
                                9 => fract(lp.y * 9.0 + (lp.x + lp.z) * 3.0) < 0.22,
                                // 寵物:牛的斑點、蜜蜂的條紋、虎斑
                                1 => hash3((lp * 7.0).floor()) < 0.32,
                                2 => fract(lp.z * 9.0) < 0.45,
                                3 => fract(lp.z * 10.0 + lp.y * 4.0) < 0.3,
                                _ => false,
                            };
                            if alt {
                                slot = 1;
                            } else if kd.pat == 10 && hash3((lp * 9.0).floor()) < 0.22 {
                                slot = 2;
                            }
                        }
                        let (c, g) = pal(slot);
                        let edge = nu >= 3 && nv >= 3 && (iu == 0 || iu == nu - 1 || iv == 0 || iv == nv - 1);
                        let k = detail(lp, n, edge, top, true) * scale;
                        let col = if g { c.map(|v| v * k * 1.1) } else { c.map(|v| v * k * shade(n)) };
                        let (q, _) = face_corners(ca, cb, d, s);
                        if g { &mut *glow } else { &mut *lit }.quad(q, n, col);
                    }
                }
            }
        }
        // 臉:前面兩隻眼睛(浮出來一點點);眼睛欄第 4 個值 3 = 貼圖自己畫
        if fl & 16 != 0 && (kd.pal[3][3] != 3 || pet) {
            let (w, hh) = (b.x - a.x, b.y - a.y);
            let er = w.min(hh) * 0.12;
            let ec = kd.pal[3];
            let mut ecol = [ec[0] as f32 / 255.0, ec[1] as f32 / 255.0, ec[2] as f32 / 255.0];
            let mut paint = ec[3] == 2;
            if pet {
                paint = !matches!(kd.pat, 5 | 27);
                ecol = if kd.pat == 27 { ecol } else { [1.0, 0.85, 0.3] };
            }
            let cy = a.y + hh * 0.62;
            let z = b.z + 0.003;
            let n = Vec3::Z;
            for sgn in [-1.0f32, 1.0] {
                let cx = (a.x + b.x) * 0.5 + sgn * w * 0.27;
                let rect = |x0: f32, y0: f32, x1: f32, y1: f32, zz: f32| {
                    [Vec3::new(x0, y0, zz), Vec3::new(x1, y0, zz), Vec3::new(x1, y1, zz), Vec3::new(x0, y1, zz)]
                };
                if pet && matches!(kd.pat, 7 | 38) {
                    // 貓頭鷹:黃色的大眼睛,中間黑的
                    let er = w.min(hh) * 0.17;
                    lit.quad(rect(cx - er * 0.6, cy - er * 1.2, cx + er * 0.6, cy + er * 1.2, z), n, [0.98, 0.82, 0.25]);
                    lit.quad(rect(cx - er * 0.45, cy - er * 0.45, cx + er * 0.45, cy + er * 0.45, z + 0.001), n, [0.05, 0.05, 0.05]);
                } else if paint && matches!(kd.pat, 13 | 20) {
                    // 凝膠:圓一點的大眼睛、亮點,旁邊粉紅臉頰
                    let er = er * 2.1;
                    let cx = (a.x + b.x) * 0.5 + sgn * w * 0.19;
                    let cy = a.y + hh * 0.58;
                    let (ex, ey) = (er * 0.75, er * 1.05);
                    lit.quad(rect(cx - ex, cy - ey, cx + ex, cy + ey, z), n, [0.149, 0.145, 0.188]);
                    let (gx0, gx1) = if sgn > 0.0 { (cx + ex * 0.05, cx + ex * 0.8) } else { (cx - ex * 0.8, cx - ex * 0.05) };
                    lit.quad(rect(gx0, cy + ey * 0.2, gx1, cy + ey * 0.9, z + 0.001), n, [1.0, 1.0, 1.0]);
                    if kd.pat == 20 {
                        let bx = cx + sgn * er * 1.9;
                        lit.quad(rect(bx - er * 0.9, cy - er * 2.0, bx + er * 0.9, cy - er * 1.3, z), n, [0.98, 0.62, 0.66]);
                    }
                    if sgn > 0.0 && kd.pat == 13 {
                        // 凝膠:小小的笑嘴(U 形)
                        let (mx, my, t) = ((a.x + b.x) * 0.5, cy - er * 1.9, er * 0.34);
                        let ink = [0.2, 0.16, 0.2];
                        lit.quad(rect(mx - er * 0.7, my - t, mx + er * 0.7, my, z), n, ink);
                        for side in [-1.0f32, 1.0] {
                            let ox = mx + side * er * 0.7;
                            lit.quad(rect(ox - t * 0.5, my - t, ox + t * 0.5, my + t * 1.2, z), n, ink);
                        }
                    } else if sgn > 0.0 {
                        // 嘴巴 ω:兩個小 U
                        let (mx, my, t) = ((a.x + b.x) * 0.5, cy - er * 2.0, er * 0.34);
                        let ink = [0.2, 0.16, 0.2];
                        for side in [-1.0f32, 1.0] {
                            let ox = mx + side * er * 0.55;
                            lit.quad(rect(ox - er * 0.55, my - t, ox + er * 0.55, my, z), n, ink);
                            lit.quad(rect(ox + side * er * 0.55 - t * 0.5, my - t, ox + side * er * 0.55 + t * 0.5, my + t * 1.4, z), n, ink);
                        }
                        lit.quad(rect(mx - t * 0.5, my - t, mx + t * 0.5, my + t * 1.4, z), n, ink);
                    }
                } else if paint {
                    let (ex, ey) = (er * 0.6, er * 1.2);
                    lit.quad(rect(cx - ex, cy - ey, cx + ex, cy + ey, z), n, [0.149, 0.145, 0.188]);
                    // 亮點:外側上面
                    let (gx0, gx1) = if sgn > 0.0 { (cx + ex * 0.1, cx + ex) } else { (cx - ex, cx - ex * 0.1) };
                    lit.quad(rect(gx0, cy + ey * 0.3, gx1, cy + ey, z + 0.001), n, [1.0, 1.0, 1.0]);
                } else {
                    glow.quad(rect(cx - er, cy - er, cx + er, cy + er, z), n, ecol.map(|v| v * 1.1));
                }
            }
        }
    }
    let mut out: Vec<((u8, u16), Joint, [Option<Mesh>; 6])> = groups
        .into_iter()
        .map(|(k, (l, g, c, pivot, sign, arm))| {
            let (lh, gh, ch) = (l.hurt(), g.hurt(), c.hurt());
            (k, Joint { fl: k.0, pivot, sign, arm }, [l.mesh(), g.mesh(), lh.mesh(), gh.mesh(), c.mesh(), ch.mesh()])
        })
        .collect();
    out.sort_by_key(|g| g.0);
    out.into_iter().map(|(_, j, m)| (j, m)).collect()
}

/// 一組會動的方塊:動畫旗標、轉的地方(模型座標)、往哪邊擺(左右腳反過來)
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    fl: u8,
    pivot: Vec3,
    sign: f32,
    arm: bool,
}

/// 一組方塊這一幀的擺法:腿和手臂繞上端前後擺,尾巴左右擺,會飄的上下浮。
/// raise:手臂往前舉(0 → 1,1 是舉過頭)
fn joint_tf(j: Joint, ph: f32, amp: f32, raise: f32) -> Transform {
    let r = if j.arm && raise > 0.0 {
        Quat::from_rotation_x(ph.sin() * 0.5 * amp * j.sign * (1.0 - raise) - raise * 2.5)
    } else if j.fl & 1 != 0 {
        Quat::from_rotation_x(ph.sin() * 0.5 * amp * j.sign)
    } else if j.fl & 8 != 0 {
        Quat::from_rotation_y((ph * 0.9 + 1.0).sin() * 0.3)
    } else {
        Quat::IDENTITY
    };
    let bob = if j.fl & 4 != 0 { Vec3::Y * (ph * 2.3).sin() * 0.035 } else { Vec3::ZERO };
    Transform { translation: j.pivot - r * j.pivot + bob, rotation: r, scale: Vec3::ONE }
}

#[derive(Component)]
pub struct MobPart(Joint);
#[derive(Component)]
pub struct MobMesh;
#[derive(Component)]
pub struct ArrowView;

/// 畫面上的一隻(怪物或召喚的動物)
pub struct Body {
    /// 第幾種樣子(怪物 0..9,召喚的動物接在後面)
    pub look: usize,
    pub p: Vec3,
    pub yaw: f32,
    pub moving: bool,
    pub ws: f32,
    pub hurt: bool,
    /// 寶寶小一點
    pub scale: f32,
    /// 剛出手還剩多少(1 剛出手 → 0)
    pub atk: f32,
    /// 剛被打還剩多少(1 → 0)
    pub hk: f32,
    /// 蹲(Boss 要跳起來砸地前 0 → 1;往上跳時是負的,拉長)
    pub crouch: f32,
    /// Boss 發怒了
    pub rage: bool,
    /// Boss 吼叫(0 → 1 → 0):手舉高、往後仰
    pub roar: f32,
    /// 趴下(寵物坐著、睡覺):0 站著 → 1 趴好
    pub rest: f32,
}

impl Body {
    pub fn of_mob(m: &mobs::Mob, me: Vec3) -> Body {
        Body {
            look: m.k,
            p: Vec3::new(m.x, m.y, m.z),
            yaw: if m.yw.is_nan() { (me.x - m.x).atan2(me.z - m.z) } else { m.yw },
            moving: m.moving,
            ws: m.ws,
            hurt: m.ht > 0.0,
            scale: 1.0,
            atk: m.at / 0.35,
            hk: (m.ht / 0.25).clamp(0.0, 1.0),
            crouch: match m.kind().boss {
                Some(b) if b.sk == 1 && m.sl == 0 && m.gr && m.sc < 0.6 => 1.0 - m.sc / 0.6,
                Some(_) if m.sl == 2 => -0.6,
                _ => 0.0,
            },
            rage: m.rg,
            roar: if m.rr > 0.0 { (std::f32::consts::PI * (1.0 - m.rr / 1.4)).sin().max(0.0).sqrt() } else { 0.0 },
            rest: 0.0,
        }
    }
    pub fn of_ally(a: &mobs::Ally) -> Body {
        Body {
            look: KINDS.len() + a.k,
            p: Vec3::new(a.x, a.y, a.z),
            yaw: a.yaw,
            moving: a.moving,
            ws: a.ws,
            hurt: false,
            scale: 1.0,
            atk: a.at / 0.35,
            hk: 0.0,
            crouch: 0.0,
            rage: false,
            roar: 0.0,
            rest: 0.0,
        }
    }
    /// 寵物和野生動物(接在召喚的動物後面)
    pub fn of_pet(p: &crate::pets::Pet) -> Body {
        Body {
            look: KINDS.len() + ALLY_KINDS.len() + p.s,
            p: Vec3::new(p.x, p.y, p.z),
            yaw: p.a,
            moving: p.amp > 0.5,
            ws: p.t,
            hurt: false,
            scale: p.grown,
            atk: p.hit / 0.35,
            hk: 0.0,
            crouch: 0.0,
            rage: false,
            roar: 0.0,
            rest: p.rest,
        }
    }
}

fn kind_of(look: usize) -> &'static Kind {
    let n = KINDS.len() + ALLY_KINDS.len();
    if look < KINDS.len() {
        &KINDS[look]
    } else if look < n {
        &ALLY_KINDS[look - KINDS.len()]
    } else {
        &crate::pets::LOOKS[look - n]
    }
}

/// 一隻的樣子:每個網格(物件、平常的、剛被打的)、受傷了沒、跟著亮度變暗的材質、走路的擺動
struct Look1 {
    shown: Vec<(Entity, Handle<Mesh>, Handle<Mesh>)>,
    hurt: bool,
    /// 跟著亮度變暗的材質(發光的部分另一個,永遠是亮的)
    lit: Handle<CharMaterial>,
    /// 半透明的部分(霧影腳下的霧)用的,也跟著亮度變暗
    clear: Option<Handle<CharMaterial>>,
    /// 走路的擺動(慢慢變大變小)
    wa: f32,
}

/// 怪物實體身上的:牠的樣子和血條(血條另外兩個實體,跟著怪物一起拿掉)
#[derive(Component)]
pub struct MobView {
    look: Look1,
    bar: Option<(Entity, Entity)>,
}

#[derive(Resource, Default)]
pub struct MobLook {
    /// 每種怪物:每組動畫的 [一般, 發光, 一般(被打), 發光(被打), 半透明, 半透明(被打)]
    kinds: Vec<Vec<(Joint, [Option<Handle<Mesh>>; 6])>>,
    bar_quad: Handle<Mesh>,
    bar_mats: (Handle<StandardMaterial>, Handle<StandardMaterial>),
    arrow_mesh: Handle<Mesh>,
    arrow_mat: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    fire_mesh: Handle<Mesh>,
    fire_mat: Handle<StandardMaterial>,
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut look = MobLook::default();
    for (i, kd) in KINDS.iter().chain(ALLY_KINDS.iter()).chain(crate::pets::LOOKS.iter()).enumerate() {
        let groups = bake(kd, i >= KINDS.len()).into_iter().map(|(f, ms)| (f, ms.map(|m| m.map(|m| meshes.add(m))))).collect();
        look.kinds.push(groups);
    }
    look.bar_quad = meshes.add(Rectangle::new(1.0, 1.0));
    let flat = |c: Color| StandardMaterial { base_color: c, unlit: true, cull_mode: None, ..default() };
    look.bar_mats = (mats.add(flat(Color::BLACK)), mats.add(flat(Color::srgb_u8(0x6e, 0xe2, 0x7a))));
    look.glow = mats.add(StandardMaterial { unlit: true, ..default() });
    look.arrow_mesh = meshes.add(Cuboid::new(0.05, 0.05, 0.6));
    look.arrow_mat = mats.add(StandardMaterial { base_color: Color::srgb_u8(0xd9, 0xd2, 0xc0), unlit: true, ..default() });
    look.fire_mesh = meshes.add(Cuboid::new(0.32, 0.32, 0.32));
    look.fire_mat = mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.62, 0.2), unlit: true, ..default() });
    commands.insert_resource(look);
    commands.spawn((
        DirectionalLight { shadow_maps_enabled: true, illuminance: 0.0, ..default() },
        CascadeShadowConfigBuilder { num_cascades: 2, first_cascade_far_bound: 12.0, maximum_distance: 40.0, ..default() }.build(),
        Transform::default(),
        SunLight,
    ));
}

/// 在 e 底下掛上第 kind 種的方塊(每組動畫一個小物件)
fn add_model(e: &mut EntityCommands, ml: &MobLook, kind: usize, cm: &mut Assets<CharMaterial>) -> Look1 {
    let lit = cm.add(CharMaterial::new(false));
    let glow = ml.glow.clone();
    let has_clear = ml.kinds.get(kind).into_iter().flatten().any(|(_, ms)| ms[4].is_some());
    let clear = has_clear.then(|| cm.add(CharMaterial::new(true)));
    let mut shown = Vec::new();
    e.with_children(|c| {
        for (f, ms) in ml.kinds.get(kind).into_iter().flatten() {
            let mut e = c.spawn((Transform::default(), Visibility::Inherited, MobPart(*f)));
            e.with_children(|cc| {
                for (j, h) in [(0, 2), (1, 3), (4, 5)] {
                    if let (Some(a), Some(b)) = (&ms[j], &ms[h]) {
                        let mut e = cc.spawn((Mesh3d(a.clone()), Transform::default(), MobMesh));
                        match j {
                            0 => e.insert(MeshMaterial3d(lit.clone())),
                            1 => e.insert(MeshMaterial3d(glow.clone())),
                            _ => e.insert((MeshMaterial3d(clear.clone().unwrap_or_else(|| lit.clone())), NotShadowCaster)),
                        };
                        shown.push((e.id(), a.clone(), b.clone()));
                    }
                }
            });
        }
    });
    Look1 { shown, hurt: false, lit, clear, wa: 0.0 }
}

/// 擺一隻:位置、面向、動畫、亮度和受傷變紅。回傳根的 Transform
#[allow(clippy::too_many_arguments)]
fn pose<F: bevy::ecs::query::QueryFilter>(
    l: &mut Look1,
    root: Entity,
    m: &Body,
    t: f32,
    br: f32,
    sun: Vec4,
    mats: &mut Assets<CharMaterial>,
    children: &Query<&Children>,
    parts: &mut Query<(&MobPart, &mut Transform), F>,
    mesh_q: &mut Query<&mut Mesh3d, With<MobMesh>>,
) -> Transform {
    let kd = kind_of(m.look);
    l.wa += ((if m.moving && m.rest < 0.2 { 1.0 } else { 0.0 }) - l.wa) * 0.25;
    // 坐下:往下沉、前面抬高;趴著睡:再沉一點、放平
    let (sit, lie) = (m.rest.min(1.0), (m.rest - 1.0).clamp(0.0, 1.0));
    let ph = m.ws % 6283.2 + t * 2.5;
    // 出手:很快往前撲再收回來;被打:往後仰、縮一下;平常:呼吸
    let lunge = if m.atk > 0.0 { (std::f32::consts::PI * (1.0 - m.atk.min(1.0))).sin() } else { 0.0 };
    // 手臂:出手時往前揮;Boss 蹲下準備跳時慢慢舉高,跳起來時舉過頭
    let raise = (lunge * 0.55).max(if m.crouch > 0.0 { m.crouch * 0.9 } else if m.crouch < 0.0 { 1.0 } else { 0.0 }).max(m.roar);
    if let Ok(ch) = children.get(root) {
        for c in ch.iter() {
            if let Ok((p, mut ptf)) = parts.get_mut(c) {
                *ptf = joint_tf(p.0, ph, l.wa, raise);
            }
        }
    }
    // 發怒的 Boss 一閃一闪變紅
    let red = if m.rage { 0.3 * (0.5 + 0.5 * (t * 6.0).sin()) } else { 0.0 };
    let tint = Vec4::new(br, br * (1.0 - red), br * (1.0 - red), 1.0);
    for h in std::iter::once(&l.lit).chain(l.clear.as_ref()) {
        if let Some(mut mm) = mats.get_mut(h) {
            mm.u = CharUniform { tint, sun };
        }
    }
    if m.hurt != l.hurt {
        l.hurt = m.hurt;
        for (e, a, h) in &l.shown {
            if let Ok(mut mh) = mesh_q.get_mut(*e) {
                mh.0 = if m.hurt { h.clone() } else { a.clone() };
            }
        }
    }
    let lean = 0.35 * lunge - 0.3 * m.hk - 0.3 * m.roar - 0.2 * sit * (1.0 - lie);
    let fwd = Vec3::new(m.yaw.sin(), 0.0, m.yaw.cos());
    let breath = 1.0 + 0.025 * (t * 2.2 + m.p.x + m.p.z).sin();
    let squash = breath * (1.0 - 0.12 * m.hk - 0.25 * m.crouch - 0.1 * lie);
    let sink = Vec3::Y * (0.2 * sit + 0.12 * lie) * kd.h() * kd.sy * m.scale;
    let wide = 1.0 + 0.06 * m.hk + 0.12 * m.crouch.max(0.0);
    // 發怒的 Boss 會一直抖
    let shake = if m.rage { Vec3::new((t * 53.0).sin(), 0.0, (t * 47.0).cos()) * 0.025 * kd.sx } else { Vec3::ZERO };
    Transform {
        translation: m.p + shake - sink + fwd * (0.22 * lunge - 0.1 * m.hk) * kd.sx,
        rotation: Quat::from_rotation_y(m.yaw) * Quat::from_rotation_x(lean),
        scale: Vec3::new(kd.sx * wide, kd.sy * squash, kd.sx * wide) * m.scale,
    }
}

/// 打倒的怪物:先倒向一邊,再沉下去縮小,1.2 秒後拿掉
#[derive(Component)]
pub struct Dying {
    t: f32,
    from: Transform,
    side: f32,
}

/// 倒下的動畫
pub fn dying(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Dying, &mut Transform)>) {
    for (e, mut d, mut tf) in &mut q {
        d.t += time.delta_secs();
        if d.t >= 1.2 {
            commands.entity(e).despawn();
            continue;
        }
        let k = (d.t / 0.35).min(1.0);
        let tip = k * k * (3.0 - 2.0 * k) * std::f32::consts::FRAC_PI_2 * d.side;
        let sink = ((d.t - 0.6) / 0.6).clamp(0.0, 1.0);
        *tf = d.from;
        tf.rotation = d.from.rotation * Quat::from_rotation_z(tip);
        tf.translation.y += 0.15 * k - 0.8 * sink;
        tf.scale = d.from.scale * (1.0 - 0.7 * sink);
    }
}

/// 血條的兩片:黑底、綠色(f:剩多少)
fn bar_tf(m: &Body, f: f32, eye: &Transform) -> (Transform, Transform) {
    let kd = kind_of(m.look);
    let top = m.p + Vec3::Y * (kd.h() + 0.18) * kd.sy;
    let (bw, bh) = (0.8, 0.07);
    let right = eye.rotation * Vec3::X;
    let toward = (eye.translation - top).normalize_or_zero() * 0.01;
    let c = top - right * (bw * (1.0 - f) / 2.0) + toward;
    (
        Transform { translation: top, rotation: eye.rotation, scale: Vec3::new(bw, bh, 1.0) },
        Transform { translation: c, rotation: eye.rotation, scale: Vec3::new(bw * f.max(0.001), bh, 1.0) },
    )
}

/// 規則那邊這一幀打倒的、新生的怪物和箭:拿掉、生成實體(怪物掛上方塊,箭掛上網格)
pub fn sync(
    mut commands: Commands,
    mut st: ResMut<mobs::Mobs>,
    ml: Res<MobLook>,
    mut mats: ResMut<Assets<CharMaterial>>,
    (mut ps, pet_q): (ResMut<crate::pets::Pets>, Query<(Entity, &crate::pets::Pet)>),
    mob_q: Query<(Entity, &mobs::Mob, &MobView, &Transform)>,
    dying_q: Query<Entity, With<Dying>>,
    arrow_q: Query<(Entity, &mobs::Arrow)>,
    ally_q: Query<(Entity, &mobs::Ally)>,
) {
    let st = &mut *st;
    let wa = std::mem::take(&mut st.wipe_allies);
    for (e, a) in &ally_q {
        if wa || st.gone_allies.contains(&a.id) {
            commands.entity(e).despawn();
        }
    }
    st.gone_allies.clear();
    for a in st.born_allies.drain(..) {
        let look = KINDS.len() + a.k;
        let mut e = commands.spawn((Transform::from_xyz(a.x, a.y, a.z), Visibility::Visible, a));
        let look = add_model(&mut e, &ml, look, &mut mats);
        e.insert(MobView { look, bar: None });
    }
    let ps = &mut *ps;
    let wp = std::mem::take(&mut ps.wipe);
    for (e, p) in &pet_q {
        if wp || ps.gone.contains(&p.id) {
            commands.entity(e).despawn();
        }
    }
    ps.gone.clear();
    for p in ps.born.drain(..) {
        let look = KINDS.len() + ALLY_KINDS.len() + p.s;
        let mut e = commands.spawn((Transform::from_xyz(p.x, p.y, p.z), Visibility::Visible, p));
        let look = add_model(&mut e, &ml, look, &mut mats);
        e.insert(MobView { look, bar: None });
    }
    let wipe = std::mem::take(&mut st.wipe);
    if wipe {
        for e in &dying_q {
            commands.entity(e).despawn();
        }
    }
    for (e, m, v, tf) in &mob_q {
        if wipe || st.gone.contains(&m.id) {
            if let Some((a, b)) = v.bar {
                commands.entity(a).despawn();
                commands.entity(b).despawn();
            }
            if !wipe && m.hp <= 0 {
                // 打倒的:留著播倒下的動畫
                let side = if m.id % 2 == 0 { 1.0 } else { -1.0 };
                commands.entity(e).remove::<mobs::Mob>().insert(Dying { t: 0.0, from: *tf, side });
            } else {
                commands.entity(e).despawn();
            }
        }
    }
    for (e, a) in &arrow_q {
        if wipe || st.gone_arrows.contains(&a.id) {
            commands.entity(e).despawn();
        }
    }
    st.gone.clear();
    st.gone_arrows.clear();
    for m in st.born.drain(..) {
        let k = m.k;
        let mut e = commands.spawn((Transform::from_xyz(m.x, m.y, m.z), Visibility::Visible, m));
        let look = add_model(&mut e, &ml, k, &mut mats);
        e.insert(MobView { look, bar: None });
    }
    for mut a in st.born_arrows.drain(..) {
        st.aseq += 1;
        a.id = st.aseq;
        let (mesh, mat) = if a.k > 0 { (&ml.fire_mesh, &ml.fire_mat) } else { (&ml.arrow_mesh, &ml.arrow_mat) };
        commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::from_xyz(a.x, a.y, a.z), Visibility::Hidden, ArrowView, a));
    }
}

/// 截圖用的側身(VOXEL_POSE_SIDE),只讀一次環境變數
fn side_view() -> bool {
    static SIDE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SIDE.get_or_init(|| std::env::var_os("VOXEL_POSE_SIDE").is_some())
}

/// 血條的實體
#[derive(Component)]
pub struct Bar;

/// 每幀:每隻怪物擺到位置、面向你、動畫、亮度和受傷變紅、血條(沒滿才有);箭和火球跟著飛
#[allow(clippy::too_many_arguments)]
pub fn place(
    mut commands: Commands,
    time: Res<Time>,
    chunks: Res<crate::Chunks>,
    clock: Res<crate::Clock>,
    ml: Res<MobLook>,
    cam: Single<&Transform, With<crate::Me>>,
    me: Single<&crate::Me>,
    mut mats: ResMut<Assets<CharMaterial>>,
    mut mob_q: Query<(Entity, AnyOf<(&mobs::Mob, &mobs::Ally, &crate::pets::Pet)>, &mut MobView, &mut Transform), Without<crate::Me>>,
    mut parts: Query<(&MobPart, &mut Transform), (Without<crate::Me>, Without<MobView>)>,
    mut bars: Query<(&mut Transform, &mut Visibility), (With<Bar>, Without<crate::Me>, Without<MobView>, Without<MobPart>)>,
    mut arrow_q: Query<(&mobs::Arrow, &mut Transform, &mut Visibility), (Without<crate::Me>, Without<MobView>, Without<MobPart>, Without<Bar>)>,
    children: Query<&Children>,
    mut mesh_q: Query<&mut Mesh3d, With<MobMesh>>,
) {
    let t = time.elapsed_secs() % 3600.0;
    let bright = crate::bright_fn(&chunks, &clock);
    let sun = sun_vec(&clock);
    let p = me.body.pos;
    let mev = Vec3::new(p[0], p[1], p[2]);
    let eye: &Transform = &cam;
    for (e, (m, a, pet), mut v, mut tf) in &mut mob_q {
        let b = match (m, a, pet) {
            (Some(m), _, _) => {
                let mut b = Body::of_mob(m, mev);
                // 截圖用:VOXEL_POSE_SIDE 讓怪物側身(看得到往前撲、往後仰)
                if side_view() {
                    b.yaw += std::f32::consts::FRAC_PI_2;
                }
                b
            }
            (_, Some(a), _) => Body::of_ally(a),
            (_, _, Some(p)) => Body::of_pet(p),
            _ => continue,
        };
        *tf = pose(&mut v.look, e, &b, t, bright(b.p + Vec3::Y), sun, &mut mats, &children, &mut parts, &mut mesh_q);
        let Some(m) = m else { continue };
        let full = (m.hp < m.mx).then(|| (m.hp.max(0) as f32 / m.mx as f32).clamp(0.0, 1.0));
        match (full, v.bar) {
            (Some(f), Some((bk, fr))) => {
                let (tb, tfr) = bar_tf(&b, f, eye);
                for (e, tt) in [(bk, tb), (fr, tfr)] {
                    if let Ok((mut t0, mut vis)) = bars.get_mut(e) {
                        *t0 = tt;
                        *vis = Visibility::Visible;
                    }
                }
            }
            (Some(f), None) => {
                let (tb, tfr) = bar_tf(&b, f, eye);
                let bk = commands.spawn((Mesh3d(ml.bar_quad.clone()), MeshMaterial3d(ml.bar_mats.0.clone()), tb, Visibility::Visible, Bar, NotShadowCaster)).id();
                let fr = commands.spawn((Mesh3d(ml.bar_quad.clone()), MeshMaterial3d(ml.bar_mats.1.clone()), tfr, Visibility::Visible, Bar, NotShadowCaster)).id();
                v.bar = Some((bk, fr));
            }
            (None, Some((bk, fr))) => {
                for e in [bk, fr] {
                    if let Ok((_, mut vis)) = bars.get_mut(e) {
                        *vis = Visibility::Hidden;
                    }
                }
            }
            (None, None) => {}
        }
    }
    for (a, mut t0, mut vis) in &mut arrow_q {
        let pos = Vec3::new(a.x, a.y, a.z);
        if a.k > 0 {
            // 火球、流星:發光的橘色方塊(會轉)
            let sc = if a.k == 2 { 2.2 } else { 1.0 };
            *t0 = Transform { translation: pos, rotation: Quat::from_euler(EulerRot::XYZ, t * 7.0, t * 5.0, 0.0), scale: Vec3::splat(sc) };
            *vis = Visibility::Visible;
        } else {
            let vel = Vec3::new(a.vx, a.vy, a.vz);
            *t0 = Transform::from_translation(pos).looking_to(vel.normalize_or(Vec3::Z), Vec3::Y);
            // 剛射出去、還貼在眼前的箭先不畫(不然會變成一大塊白色擋住畫面)
            *vis = if pos.distance(eye.translation) < 1.2 { Visibility::Hidden } else { Visibility::Visible };
        }
    }
}
