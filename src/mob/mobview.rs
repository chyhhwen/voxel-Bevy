//! 怪物、召喚的動物、寵物和野生動物、箭和火球、怪物血條畫在畫面上。
//! 每隻都是實體:sync 把規則那邊新生的生成實體(掛上方塊)、打倒或走掉的拿掉,place 每幀擺。
//! 怪物的樣子照網頁版:一個個方塊,顏色加上花紋、雜訊、臉上的眼睛,先烤進頂點顏色(網頁版在著色器裡每個像素算)。
//! 怪物、Boss 每一種有自己的動作(moves.rs),照那邊的骨頭分成幾塊;召喚獸和寵物用下面這套共用的:
//! 會動的部分分成小物件:腿和手臂各自一個,繞著接在身上的那一端轉(走路擺動);尾巴、翅膀左右擺;會飄的上下浮。
//! 整隻還會:出手時往前撲、呼吸;Boss 發怒後一閃一閃變紅;打倒了照各自的樣子倒下才消失。

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;

use crate::mobs::{self, ALLY_KINDS, KINDS, Kind};
use crate::moves;

#[path = "yokai.rs"]
mod yokai;

/// 旗標裡跟動畫有關的位元
const ANIM: u8 = 1 | 4 | 8 | 32;
/// 旗標 64:半透明(幽靈的下半身、鬼火)
const CLEAR: u8 = 64;
/// 旗標 128:黏在前一個會擺的方塊上一起動(手上垂下來的繃帶、腳邊的樹根、拳頭)
const STICK: u8 = 128;
/// 分組用的記號:這一組是怪物的一塊骨頭
const BONE: u8 = 255;

/// 角色的材質:頂點顏色當本來的顏色,著色器(assets/shaders/char.wesl)加上太陽和影子。
/// 每隻自己的只有顏色和火把;天光、太陽放在所有角色共用的 `CHAR_SKY`,
/// 每幀改的是那個 buffer,不是材質:改材質會讓那隻的每一塊每幀重新準備一次
#[derive(ShaderType, Clone, Copy, Default, Debug, PartialEq)]
pub struct CharUniform {
    /// rgb 乘上亮度的顏色(發怒的 Boss 綠藍少一點);w 火把加的亮度,亮度 = min(天光 + w, 1)
    pub tint: Vec4,
}

impl CharUniform {
    /// 白色,加上這格的火把(`torch_add`)
    pub fn lit(torch: f32) -> Self {
        CharUniform { tint: Vec4::new(1.0, 1.0, 1.0, torch) }
    }
}

/// 所有角色共用的天光和太陽:`sun_light` 每幀寫([太陽, (天光, 0, 0, 0), 手上的燈…])
pub const CHAR_SKY: Handle<ShaderBuffer> = bevy::asset::uuid_handle!("6f1c2a54-93d8-4b7e-a0e1-5c2f8d47b913");

/// 這格的火把讓角色亮多少(跟方塊一樣算)
pub fn torch_add(chunks: &crate::Chunks, x: i32, y: i32, z: i32) -> f32 {
    let t = chunks.torch_at(x, y, z) as f32 / 14.0;
    t * t * 0.9
}

/// 有變才寫:`get_mut` 就算值一樣也會讓材質算改過
pub fn set_char(mats: &mut Assets<CharMaterial>, h: &Handle<CharMaterial>, u: CharUniform) {
    if mats.get(h).is_some_and(|m| m.u != u)
        && let Some(mut m) = mats.get_mut(h)
    {
        m.u = u;
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct CharMaterial {
    #[uniform(0)]
    pub u: CharUniform,
    #[storage(1, read_only)]
    sky: Handle<ShaderBuffer>,
    /// 半透明的那一份(幽靈的下半身、鬼火)
    pub blend: bool,
}

impl CharMaterial {
    pub fn new(blend: bool) -> Self {
        CharMaterial { u: CharUniform::lit(0.0), sky: CHAR_SKY, blend }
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

/// 這時候的太陽:方向、強度(寫進 `CHAR_SKY`、擺投影子的燈)。陰天、晚上沒有影子
fn sun_vec(clock: &crate::Clock) -> Vec4 {
    let (sun_el, dayf, sun) = crate::sun_now(clock.sky());
    let k = (1.0 - clock.look.ov) * dayf * (sun_el * 4.0).clamp(0.0, 1.0);
    Vec3::from_array(sun).extend(k)
}

/// 每幀把太陽擺到現在的方向;太陽在地平線下或陰天就不投影子
/// 也寫角色共用的天光和太陽(`CHAR_SKY`)
pub fn sun_light(
    clock: Res<crate::Clock>,
    (lamps, show): (Res<crate::HandLamps>, Res<crate::entrance::Show>),
    sun: Single<(&mut Transform, &mut DirectionalLight), With<SunLight>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let (mut tf, mut dl) = sun.into_inner();
    // Boss 出場:天暗下來
    let dim = 1.0 - 0.85 * show.dark;
    let mut s = sun_vec(&clock);
    s.w *= dim;
    if let Some(mut b) = buffers.get_mut(&CHAR_SKY) {
        b.clear();
        b.extend_from_slice(&[s, Vec4::new((crate::daynight::sky_light(&clock).max(0.7 * show.dusk) * dim + show.flash * 0.4).min(1.0), 0.0, 0.0, 0.0)]);
        b.extend_from_slice(&lamps.0);
        b.extend_from_slice(&[show.col.extend(show.out), show.at]);
    }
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
        // 東方的龍:一片片鱗、金色肚子、背上一排火焰一樣的紅鬃毛
        27 | 40 => match slot {
            3 => {
                let flick = hash3(Vec3::new((lp.z * 30.0).floor(), 0.0, pf));
                let c = mix([0.78, 0.16, 0.12], [1.0, 0.62, 0.2], (fy * 0.8 + flick * 0.4).min(1.0));
                (c, false, 1.0, 2)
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
        // 綠繡眼:橄欖綠,翅膀和尾巴深一點、羽尖帶褐;眼睛一圈白
        39 => match slot {
            0 => {
                if side && size.x < 0.04 {
                    let c = if fy < 0.3 { [0.36, 0.4, 0.22] } else { mul(base, 0.8) };
                    return (fur(c), false, 1.0, 1);
                }
                if size.z > 0.15 && size.y < 0.1 {
                    return (fur(mul(base, if fz < 0.4 { 0.62 } else { 0.8 })), false, 1.0, 1);
                }
                if front && size.y < 0.16 && size.z < 0.16 {
                    for sx in [0.23f32, 0.77] {
                        if (fx - sx).powi(2) + (fy - 0.62).powi(2) < 0.045 {
                            return ([0.97, 0.97, 0.94], false, 1.0, 2);
                        }
                    }
                }
                (fur(base), false, 1.0, 1)
            }
            3 => ([0.22, 0.22, 0.24], false, 1.0, 1),
            _ => (base, false, 1.0, 1),
        },
        _ => (base, false, 1.0, 1),
    }
}

/// 怪物的花紋:14 石燈籠守衛、16 稻草弓手;十二隻妖怪(11–13、15、17–24)在 yokai.rs。
/// 顏色欄 4 是這幾種多的一色。
/// lp:這格中心;n:朝外;d:法線的軸;a、b:這塊的兩角;pi:第幾塊;face:臉的那一面;face_part:有臉的那塊(頭)。
/// 回傳(顏色、發光、不透明度、細節:1 不要色斑、2 什麼都不加)
#[allow(clippy::too_many_arguments)]
fn skin(pat: u8, slot: usize, pi: usize, lp: Vec3, n: Vec3, d: usize, a: Vec3, b: Vec3, face: bool, face_part: bool, eyes: bool) -> ([f32; 3], bool, f32, u8) {
    if yokai::is_yokai(pat) {
        return yokai::skin(pat, slot, pi, lp, n, d, a, b, face);
    }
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
    match pat {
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
        _ => ([1.0; 3], false, 1.0, 0),
    }
}

/// 烤一種怪物的網格:每組動畫一份(一般的、發光的)。
/// KINDS 裡的怪物照 moves.rs 的骨頭分,動物照旗標分
/// pet:召喚的動物(網頁版寵物的畫法:眼睛小一點、一定是畫的,小龍的眼睛發光;花紋 5 鱗片和肚子、6 尾巴尖)
pub(crate) fn bake(kd: &Kind, pet: bool) -> Vec<(Joint, [Option<Mesh>; 6])> {
    // 會擺的方塊(旗標 1、8)一塊一組,繞自己的關節轉;其他照動畫旗標併在一起
    let mut groups: HashMap<(u8, u16), (Buf, Buf, Buf, Vec3, f32, bool)> = HashMap::new();
    // 最近一個會擺的方塊(旗標 128 的黏在它上面)
    let mut last = None;
    let mut bones = KINDS.iter().position(|k| std::ptr::eq(k, kd)).map(moves::Sorter::new);
    // 沒用 32 自己排好左右腳的(兩隻腳的怪物):左右腳反著擺,手臂跟同一邊的腳反著擺
    let auto = !kd.parts.iter().any(|p| (p[7] as u8) & 32 != 0);
    let top = kd.h();
    let res = if matches!(kd.pat, 25..=40) { 64.0 } else if matches!(kd.pat, 8..=24 | 41..) { 48.0 } else { 32.0 };
    let pal = |slot: usize| -> ([f32; 3], bool) {
        let c = kd.pal[slot];
        ([c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0], c[3] == 1)
    };
    for (pi, p) in kd.parts.iter().enumerate() {
        let (a, b) = (Vec3::new(p[0], p[1], p[2]), Vec3::new(p[3], p[4], p[5]));
        let (cslot, fl) = (p[6] as usize, p[7] as u8);
        // 妖怪的臉畫得細一點(眼睛、牙齒只有幾格大)
        let res = if fl & 16 != 0 && yokai::is_yokai(kd.pat) { res * 2.0 } else { res };
        let (key, pivot) = if let Some(s) = &mut bones {
            ((BONE, s.part(pi, p) as u16), Vec3::ZERO)
        } else if let (true, Some(k)) = (fl & STICK != 0, last) {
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
        if fl & (1 | 8) != 0 && bones.is_none() {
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
            (k, Joint { fl: k.0, bone: k.1, pivot, sign, arm }, [l.mesh(), g.mesh(), lh.mesh(), gh.mesh(), c.mesh(), ch.mesh()])
        })
        .collect();
    out.sort_by_key(|g| g.0);
    out.into_iter().map(|(_, j, m)| (j, m)).collect()
}

/// 一組會動的方塊:動畫旗標、轉的地方(模型座標)、往哪邊擺(左右腳反過來)
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    fl: u8,
    /// 怪物的:第幾塊骨頭(fl 是 BONE)
    bone: u16,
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
    /// Boss 發怒了
    pub rage: bool,
    /// Boss 吼叫(0 → 1 → 0):手舉高、往後仰
    pub roar: f32,
    /// 趴下(寵物坐著、睡覺):0 站著 → 1 趴好
    pub rest: f32,
    /// 怪物:蓄力、哪一招、出招的動作剩幾秒、在空中(見 mobs::Mob 的 wu、cs、ca、sl)
    pub wu: f32,
    pub cs: u8,
    pub ca: f32,
    pub air: bool,
    /// 每隻的時間錯開幾秒(一群站在一起才不會整齊劃一)
    pub seed: f32,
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
            rage: m.rg,
            roar: if m.rr > 0.0 { (std::f32::consts::PI * (1.0 - m.rr / 1.4)).sin().max(0.0).sqrt() } else { 0.0 },
            rest: 0.0,
            wu: m.wu,
            cs: m.cs,
            ca: m.ca,
            air: m.sl > 0,
            seed: (m.id % 97) as f32 * 1.37,
        }
    }
    pub fn of_ally(a: &mobs::Ally) -> Body {
        Body {
            look: ally_look(a.k),
            p: Vec3::new(a.x, a.y, a.z),
            yaw: a.yaw,
            moving: a.moving,
            ws: a.ws,
            hurt: false,
            scale: 1.0,
            atk: a.at / 0.35,
            hk: 0.0,
            rage: false,
            roar: 0.0,
            rest: 0.0,
            wu: 0.0,
            cs: 0,
            ca: 0.0,
            air: false,
            seed: 0.0,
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
            rage: false,
            roar: 0.0,
            rest: p.rest,
            wu: 0.0,
            cs: 0,
            ca: 0.0,
            air: false,
            seed: 0.0,
        }
    }
}

/// 幫你的第 k 種(mobs::ally_kind)用哪個模型:收服的妖怪長得跟原本一樣
fn ally_look(k: usize) -> usize {
    k.checked_sub(ALLY_KINDS.len()).unwrap_or(KINDS.len() + k)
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
    /// 半透明的部分(幽靈的下半身、鬼火)用的,也跟著亮度變暗
    clear: Option<Handle<CharMaterial>>,
    /// 走路的擺動(慢慢變大變小)
    wa: f32,
    an: Anim,
}

/// 怪物的動作演到哪裡(只有畫面自己記:規則那邊只說剛出手、剛出招)
#[derive(Default)]
struct Anim {
    /// 上一幀多高
    y: f32,
    /// 上一幀的出手倒數、出手幾秒了、第幾下、出手那一刻蓄了多少
    atk: f32,
    x: f32,
    n: u32,
    /// 慢慢跟上的蓄力:一般出手、Boss 出招
    w: f32,
    bw: f32,
    up: bool,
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
    /// 土蜘蛛的蛛絲球、輪入道的火輪
    silk_mesh: Handle<Mesh>,
    silk_mat: Handle<StandardMaterial>,
    wheel_mesh: Handle<Mesh>,
    wheel_mat: Handle<StandardMaterial>,
    /// 餓者髑髏的骨刺
    spike_mesh: Handle<Mesh>,
    /// 鬼火吐的藍火
    blue_mat: Handle<StandardMaterial>,
}

/// 火輪:外圈橘紅、裡圈黃的兩個八角方環。顏色畫在頂點上,朝前後的面亮、朝外和朝裡的面暗(不受光也看得出一面一面)
/// 骨刺:一根一根往上縮的方塊,高 1(畫的時候再拉長、壓扁)
fn spike_mesh() -> Mesh {
    let mut b = Buf::default();
    for (x, z, r, h) in [(0.0, 0.0, 0.3, 1.0f32), (-0.42, 0.2, 0.2, 0.62), (0.38, -0.3, 0.2, 0.7), (0.3, 0.42, 0.16, 0.5), (-0.3, -0.42, 0.18, 0.55)] {
        for k in 0..4 {
            let (r1, y0, y1) = (r * (1.0 - k as f32 * 0.24), h * k as f32 / 4.0, h * (k + 1) as f32 / 4.0);
            let (lo, hi) = (Vec3::new(x - r1, y0, z - r1), Vec3::new(x + r1, y1, z + r1));
            let c = mix([0.3, 0.62, 1.0], [0.93, 0.9, 0.78], (k as f32 / 2.0).min(1.0));
            for d in 0..3 {
                for s in [false, true] {
                    let (q, n) = face_corners(lo, hi, d, s);
                    b.quad(q, n, mul(c, shade(n)));
                }
            }
        }
    }
    b.mesh().unwrap()
}

fn wheel_mesh() -> Mesh {
    let ring = |inner: f32, outer: f32, c: [f32; 3]| {
        let mut m = Torus::new(inner, outer).mesh().minor_resolution(4).major_resolution(8).build();
        let cols: Vec<[f32; 4]> = match m.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(ns)) => ns.iter().map(|n| {
                let k = 0.62 + 0.38 * n[1].abs();
                // 頂點顏色是線性的,換算一下才不會變淡
                [(c[0] * k).powf(2.2), (c[1] * k).powf(2.2), (c[2] * k).powf(2.2), 1.0]
            }).collect(),
            _ => vec![],
        };
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, cols);
        m
    };
    let mut m = ring(0.3, 0.46, [1.0, 0.4, 0.1]);
    let _ = m.merge(&ring(0.18, 0.3, [1.0, 0.82, 0.3]));
    m
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    // 固定 id 的資產,插入不會失敗
    let _ = buffers.insert(CHAR_SKY.id(), ShaderBuffer::new(vec![Vec4::ZERO; 4 + crate::LAMPS], RenderAssetUsages::default()));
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
    look.spike_mesh = meshes.add(spike_mesh());
    look.blue_mat = mats.add(StandardMaterial { base_color: Color::srgb(0.36, 0.76, 1.0), unlit: true, ..default() });
    look.silk_mesh = meshes.add(Cuboid::new(0.26, 0.26, 0.26));
    look.silk_mat = mats.add(StandardMaterial { base_color: Color::srgb_u8(0xf4, 0xf2, 0xea), unlit: true, ..default() });
    // 八角形的方環(跟方塊世界搭)
    look.wheel_mesh = meshes.add(wheel_mesh());
    look.wheel_mat = mats.add(StandardMaterial { unlit: true, ..default() });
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
        // 影子的身體是 shadow.rs 照玩家的樣子做的
        for (f, ms) in ml.kinds.get(kind).filter(|_| kind != crate::shadow::KIND).into_iter().flatten() {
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
    Look1 { shown, hurt: false, lit, clear, wa: 0.0, an: Anim { x: 9.0, ..default() } }
}

/// 擺一隻:位置、面向、動畫、亮度和受傷變紅。回傳根的 Transform
#[allow(clippy::too_many_arguments)]
fn pose<F: bevy::ecs::query::QueryFilter>(
    l: &mut Look1,
    root: Entity,
    m: &Body,
    t: f32,
    dt: f32,
    torch: f32,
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
    // 手臂:出手時往前揮
    let raise = lunge * 0.55;
    let mob = m.look < KINDS.len();
    if mob {
        let bones = moves::pose(m.look, &l.an.step(m, t, dt, l.wa)).place(m.look);
        for c in children.get(root).into_iter().flatten() {
            if let Ok((p, mut ptf)) = parts.get_mut(*c) {
                *ptf = bones[p.0.bone as usize];
            }
        }
    } else if let Ok(ch) = children.get(root) {
        for c in ch.iter() {
            if let Ok((p, mut ptf)) = parts.get_mut(c) {
                *ptf = joint_tf(p.0, ph, l.wa, raise);
            }
        }
    }
    // 發怒的 Boss 一閃一闪變紅
    let red = if m.rage { 0.3 * (0.5 + 0.5 * (t * 6.0).sin()) } else { 0.0 };
    let u = CharUniform { tint: Vec4::new(1.0, 1.0 - red, 1.0 - red, torch) };
    for h in std::iter::once(&l.lit).chain(l.clear.as_ref()) {
        set_char(mats, h, u);
    }
    if m.hurt != l.hurt {
        l.hurt = m.hurt;
        for (e, a, h) in &l.shown {
            if let Ok(mut mh) = mesh_q.get_mut(*e) {
                mh.0 = if m.hurt { h.clone() } else { a.clone() };
            }
        }
    }
    // 怪物的前傾、後仰在 moves.rs 裡
    let (lunge, back) = if mob { (0.0, 0.0) } else { (lunge, m.hk) };
    let lean = 0.35 * lunge - 0.3 * back - 0.2 * sit * (1.0 - lie);
    let fwd = Vec3::new(m.yaw.sin(), 0.0, m.yaw.cos());
    let breath = 1.0 + 0.025 * (t * 2.2 + m.p.x + m.p.z).sin();
    let squash = breath * (1.0 - 0.12 * back - 0.1 * lie);
    let sink = Vec3::Y * (0.2 * sit + 0.12 * lie) * kd.h() * kd.sy * m.scale;
    let wide = 1.0 + 0.06 * back;
    // 發怒的 Boss 會一直抖
    let shake = if m.rage { Vec3::new((t * 53.0).sin(), 0.0, (t * 47.0).cos()) * 0.025 * kd.sx } else { Vec3::ZERO };
    Transform {
        translation: m.p + shake - sink + fwd * (0.22 * lunge - 0.1 * back) * kd.sx,
        rotation: Quat::from_rotation_y(m.yaw) * Quat::from_rotation_x(lean),
        scale: Vec3::new(kd.sx * wide, kd.sy * squash, kd.sx * wide) * m.scale,
    }
}

/// 打倒的怪物:照那一種的樣子倒下(moves::Fall),演完拿掉
#[derive(Component)]
pub struct Dying {
    t: f32,
    from: Transform,
    side: f32,
    k: usize,
    /// 每塊骨頭打倒那一刻的樣子
    parts: Vec<(Entity, usize, Transform)>,
}

/// 倒下的動畫
pub fn dying(mut commands: Commands, time: Res<Time>, children: Query<&Children>, mut q: Query<(Entity, &mut Dying, &mut Transform)>, mut parts: Query<(&MobPart, &mut Transform), Without<Dying>>) {
    for (e, mut d, mut tf) in &mut q {
        if d.t == 0.0 {
            d.parts = children.iter_descendants(e).filter_map(|c| parts.get(c).ok().map(|(p, tf)| (c, p.0.bone as usize, *tf))).collect();
        }
        d.t += time.delta_secs();
        if d.t >= moves::fall_time(d.k) {
            commands.entity(e).despawn();
            continue;
        }
        let r = |a: Vec3| Quat::from_euler(EulerRot::YXZ, a.y, a.x, a.z);
        let (a, m, s) = moves::fall_root(d.k, d.t, d.side);
        *tf = Transform { translation: d.from.translation + d.from.rotation * (m * d.from.scale), rotation: d.from.rotation * r(a), scale: d.from.scale * s };
        for (c, b, from) in &d.parts {
            if let Ok((_, mut ptf)) = parts.get_mut(*c) {
                let (piv, a, m, s) = moves::fall_part(d.k, *b, d.t);
                // 繞著那塊骨頭現在的轉軸轉
                let at = from.transform_point(piv);
                let rot = r(a) * from.rotation;
                let scale = from.scale * s;
                *ptf = Transform { translation: at + m - rot * (scale * piv), rotation: rot, scale };
            }
        }
    }
}

impl Anim {
    /// 走一幀,回傳給 moves::pose 的狀態
    fn step(&mut self, m: &Body, t: f32, dt: f32, wa: f32) -> moves::State {
        let kd = kind_of(m.look);
        // 剛出手:倒數突然變大
        if m.atk > self.atk + 0.3 {
            (self.x, self.n) = (0.0, self.n.wrapping_add(1));
        } else {
            self.x += dt;
        }
        self.atk = m.atk;
        let k = (dt * 14.0).min(1.0);
        // 出手的瞬間保留蓄力的姿勢(moves 那邊會很快甩出去)
        if self.x > 0.12 {
            self.w += (if m.cs == 0 { m.wu } else { 0.0 } - self.w) * k;
        }
        self.bw += (if m.cs > 0 && m.ca <= 0.0 && !m.air { m.wu } else { 0.0 } - self.bw) * k;
        if (m.p.y - self.y).abs() > 1e-4 {
            self.up = m.p.y > self.y;
        }
        self.y = m.p.y;
        moves::State {
            t: t + m.seed,
            // 大隻的步子大:同樣的距離腳擺得慢
            q: (m.ws / kd.sx.max(1.0)) % (std::f32::consts::TAU * 1000.0),
            wa,
            w: self.w,
            n: self.n,
            x: self.x,
            sk: m.cs,
            bw: self.bw,
            c: if m.ca > 0.0 { moves::CAST - m.ca } else { 9.0 },
            air: if !m.air { 0 } else if self.up { 1 } else { -1 },
            roar: m.roar,
            rage: m.rage,
            hk: m.hk,
        }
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
        let look = ally_look(a.k);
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
                commands.entity(e).remove::<mobs::Mob>().insert(Dying { t: 0.0, from: *tf, side, k: m.k, parts: vec![] });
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
        let (mesh, mat) = match a.k {
            0 => (&ml.arrow_mesh, &ml.arrow_mat),
            3 => (&ml.silk_mesh, &ml.silk_mat),
            4 => (&ml.wheel_mesh, &ml.wheel_mat),
            5 => (&ml.fire_mesh, &ml.blue_mat),
            6 | 7 => (&ml.spike_mesh, &ml.wheel_mat),
            _ => (&ml.fire_mesh, &ml.fire_mat),
        };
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
    (time, show): (Res<Time>, Res<crate::entrance::Show>),
    chunks: Res<crate::Chunks>,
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
    let torch = |p: Vec3| torch_add(&chunks, p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let p = me.body.pos;
    let mev = Vec3::new(p[0], p[1], p[2]);
    let eye: &Transform = &cam;
    for (e, (m, a, pet), mut v, mut tf) in &mut mob_q {
        // Boss 出場中:照那一段演,還沒現身就先不畫
        let mut whole = Quat::IDENTITY;
        let b = match (m, a, pet) {
            (Some(m), _, _) => {
                let mut b = Body::of_mob(m, mev);
                // 截圖用:VOXEL_POSE_SIDE 讓怪物側身(看得到往前撲、往後仰)
                if side_view() {
                    b.yaw += std::f32::consts::FRAC_PI_2;
                }
                if m.en > 0.0 {
                    let Some(q) = show.dress(m, &mut b) else {
                        tf.scale = Vec3::ZERO;
                        continue;
                    };
                    whole = q;
                }
                b
            }
            (_, Some(a), _) => Body::of_ally(a),
            (_, _, Some(p)) => Body::of_pet(p),
            _ => continue,
        };
        // 收服的妖怪頭上有火,晚上也看得清楚
        let lit = torch(b.p + Vec3::Y).max(if a.is_some_and(|a| a.k >= ALLY_KINDS.len()) { 0.55 } else { 0.0 });
        *tf = pose(&mut v.look, e, &b, t, time.delta_secs(), lit, &mut mats, &children, &mut parts, &mut mesh_q);
        tf.rotation *= whole;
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
        if a.k >= 6 {
            // 骨刺:先在地上攤平、一閃一閃(快刺出來時閃得更快),刺出來就拉高,最後縮回去
            let s = if a.k == 6 {
                let f = 0.5 + 0.5 * (t * if a.life < 0.4 { 40.0 } else { 16.0 }).sin();
                Vec3::new(1.5 + 0.3 * f, 0.04, 1.5 + 0.3 * f)
            } else {
                Vec3::new(1.4, 2.4 * (a.life / 0.2).min(1.0), 1.4)
            };
            *t0 = Transform::from_translation(pos).with_scale(s);
            *vis = Visibility::Visible;
        } else if a.k == 4 {
            // 火輪:直立的環,朝前進方向滾
            let dir = Vec3::new(a.vx, 0.0, a.vz).normalize_or(Vec3::Z);
            let look = Transform::IDENTITY.looking_to(dir, Vec3::Y).rotation;
            let rot = look * Quat::from_rotation_x(-t * 20.0) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            *t0 = Transform { translation: pos, rotation: rot, scale: Vec3::ONE };
            *vis = Visibility::Visible;
        } else if a.k > 0 {
            // 火球、流星、蛛絲球、藍火:發光的方塊(會轉)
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
