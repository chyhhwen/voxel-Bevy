//! 村子裡不是方塊的擺設:燈籠串、大門的旗子、攤位的棚子和貨、祭典的燈籠和煙火;還有罩住整個村子的結界薄膜。
//! 都照 `square::Square` 算出來,不佔格子、不進存檔、拿不走;客人那邊照房主送的廣場畫,看到的一樣。
//! 每件擺設用一小格一小格的點堆出來(1/16 格),烤成一個網格,走近村子才做。著色器在 assets/shaders/village.wesl。

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;

use crate::mobs::SAFE_R;
use crate::square::Square;
use crate::style::{Hang, Plot, Style, Tree};

#[derive(ShaderType, Clone, Copy, Default, Debug, PartialEq)]
pub struct VillageUniform {
    /// 薄膜的顏色;擺設的 x 是還剩幾成(煙火散掉);w 擺設那格火把加的亮度
    tint: Vec4,
    /// 薄膜:村子中間的地面,w 半徑(0 = 這是擺設,z 是 1 的話半透明:霧、熱氣)
    dome: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct VillageMaterial {
    /// 跟方塊同一份(天光、太陽、霧)
    #[storage(0, read_only)]
    sky: Handle<ShaderBuffer>,
    #[uniform(1)]
    u: VillageUniform,
}

impl Material for VillageMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/village.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        if self.u.dome.w > 0.0 || self.u.dome.z > 0.0 { AlphaMode::Blend } else { AlphaMode::Opaque }
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        true
    }
    // 薄膜裡外兩面都看得到;擺設裡薄薄的旗子也是
    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        d.primitive.cull_mode = None;
        Ok(())
    }
}

// ---- 一點一點堆 ----

/// 一點的顏色(0–1)和它自己亮不亮
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot(pub [f32; 3], pub bool);

pub fn hex(v: u32) -> [f32; 3] {
    [(v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}
pub(crate) fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 65_536.0
}

/// 要烤成網格的一堆面
#[derive(Default)]
pub struct Kit {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Kit {
    /// 從 lo 開始、一點 px 格大、長寬高 n 點的範圍,f(點的中心) 說那一點有沒有東西。只留看得到的面
    pub fn dots(&mut self, lo: Vec3, px: f32, n: [i32; 3], f: &dyn Fn(Vec3) -> Option<Dot>) {
        let [nx, ny, nz] = n;
        let at = |x: i32, y: i32, z: i32| (x + nx * (z + nz * y)) as usize;
        let mut g: Vec<Option<Dot>> = Vec::with_capacity((nx * ny * nz) as usize);
        for y in 0..ny {
            for z in 0..nz {
                for x in 0..nx {
                    g.push(f(lo + Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5) * px));
                }
            }
        }
        let get = |x: i32, y: i32, z: i32| if x < 0 || y < 0 || z < 0 || x >= nx || y >= ny || z >= nz { None } else { g[at(x, y, z)] };
        for y in 0..ny {
            for z in 0..nz {
                for x in 0..nx {
                    let Some(Dot(c, glow)) = get(x, y, z) else { continue };
                    let grain = if glow { 1.0 } else { 0.94 + 0.09 * hash(x, y, z) };
                    for (d, s) in [(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)] {
                        let mut q = [x, y, z];
                        q[d] += s;
                        if get(q[0], q[1], q[2]).is_some() {
                            continue;
                        }
                        // 每面的明暗跟村民一樣:上面亮、下面暗
                        let sh = grain * if glow { 1.0 } else { [[0.86, 0.86], [1.0, 0.6], [0.94, 0.94]][d][(s < 0) as usize] };
                        self.face(lo + Vec3::new(x as f32, y as f32, z as f32) * px, px, d, s, c.map(|v| v * sh), glow);
                    }
                }
            }
        }
    }
    fn face(&mut self, p: Vec3, px: f32, d: usize, s: i32, c: [f32; 3], glow: bool) {
        let mut n = Vec3::ZERO;
        n[d] = s as f32;
        let (mut a, mut b) = (Vec3::ZERO, Vec3::ZERO);
        a[(d + 1) % 3] = px;
        b[(d + 2) % 3] = px;
        let o = if s > 0 { p + n * px } else { p };
        let q = if s > 0 { [o, o + a, o + a + b, o + b] } else { [o, o + b, o + a + b, o + a] };
        let lin = Color::srgb(c[0].min(1.0), c[1].min(1.0), c[2].min(1.0)).to_linear();
        let i = self.pos.len() as u32;
        for v in q {
            self.pos.push(v.to_array());
            self.nrm.push(n.to_array());
            self.col.push([lin.red, lin.green, lin.blue, if glow { 0.0 } else { 1.0 }]);
        }
        self.idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    /// 一個方盒子(一點 px 大)
    pub fn cuboid(&mut self, lo: Vec3, hi: Vec3, px: f32, f: &dyn Fn(Vec3) -> Dot) {
        let n = ((hi - lo) / px).round().max(Vec3::ONE).as_ivec3();
        self.dots(lo, px, n.to_array(), &|p| Some(f(p)));
    }
    /// 從 a 到 b 的一根細棍子(繩子、竹竿),粗 2r
    pub fn rod(&mut self, a: Vec3, b: Vec3, r: f32, c: u32) {
        let d = (b - a).normalize_or(Vec3::Y);
        let u = d.any_orthonormal_vector() * r;
        let v = d.cross(u);
        let c = hex(c);
        for (n, m, k) in [(u, v, 0.94), (v, -u, 1.0), (-u, -v, 0.86), (-v, u, 0.7)] {
            let lin = Color::srgb(c[0] * k, c[1] * k, c[2] * k).to_linear();
            let i = self.pos.len() as u32;
            for p in [a + n - m, b + n - m, b + n + m, a + n + m] {
                self.pos.push(p.to_array());
                self.nrm.push((n / r).to_array());
                self.col.push([lin.red, lin.green, lin.blue, 1.0]);
            }
            self.idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
    }
    /// 一片平躺在地上的小方塊(只有上面)
    fn flat(&mut self, p: Vec3, s: f32, c: u32) {
        let lin = Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8).to_linear();
        let i = self.pos.len() as u32;
        for v in [p, p + Vec3::Z * s, p + Vec3::new(s, 0.0, s), p + Vec3::X * s] {
            self.pos.push(v.to_array());
            self.nrm.push([0.0, 1.0, 0.0]);
            self.col.push([lin.red, lin.green, lin.blue, 1.0]);
        }
        self.idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    /// 把另一份縮成 k 倍、移到 at 放進來
    fn put(&mut self, mut o: Kit, at: Vec3, k: f32) {
        o.pos.iter_mut().for_each(|p| *p = (Vec3::from_array(*p) * Vec3::new(k, 1.0, k) + at).to_array());
        self.add(o);
    }
    fn add(&mut self, o: Kit) {
        let n = self.pos.len() as u32;
        self.pos.extend(o.pos);
        self.nrm.extend(o.nrm);
        self.col.extend(o.col);
        self.idx.extend(o.idx.into_iter().map(|i| i + n));
    }
    /// 有幾個面
    #[cfg(test)]
    pub fn faces(&self) -> usize {
        self.idx.len() / 6
    }
    fn mesh(self) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.col);
        m.insert_indices(Indices::U32(self.idx));
        m
    }
}

const PX: f32 = 1.0 / 16.0;
const POLE: u32 = 0x4a3526;
const CAP: u32 = 0x23201f;

/// 一個紙燈籠,掛在 top 下面。中間一條白底的花紋
fn lantern(k: &mut Kit, top: Vec3, paper: u32) {
    let c = top - Vec3::Y * 0.42;
    k.dots(c - Vec3::new(0.3125, 0.375, 0.3125), PX, [10, 13, 10], &|p| {
        let q = p - c;
        let r = q.x.hypot(q.z);
        if q.y.abs() > 0.28 {
            return (r < 0.15).then_some(Dot(hex(CAP), false));
        }
        let wide = 0.3 * (1.0 - (q.y / 0.42).powi(2)).sqrt();
        // 一圈一圈的竹骨
        let rib = ((q.y + 0.28) / PX) as i32 % 3 == 2;
        let mark = q.y.abs() < 0.1 && (q.x.abs() < 0.1 || q.z.abs() < 0.1);
        let base = if mark { hex(0xfff1cf) } else { hex(paper) };
        (r < wide).then_some(Dot(base.map(|v| v * if rib { 0.84 } else { 1.0 }), true))
    });
}

/// 一根立著的木柱(中心 x, z),頂上蓋一塊
fn pole(k: &mut Kit, x: f32, z: f32, h: f32) {
    let r = 0.0625;
    k.cuboid(Vec3::new(x - r, 0.0, z - r), Vec3::new(x + r, h, z + r), PX, &|_| Dot(hex(POLE), false));
    k.cuboid(Vec3::new(x - 0.125, h, z - 0.125), Vec3::new(x + 0.125, h + PX, z + 0.125), PX, &|_| Dot(hex(CAP), false));
}

/// 怎麼動:不動 · 繞著 x 軸輕輕晃(燈籠串)· 繞著自己的柱子飄(旗子)· 繞著 z 軸轉(水車)· 慢慢往上散掉(熱氣)· 晚上到處飄(螢火蟲)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sway {
    Still,
    Swing,
    Flap,
    Spin,
    Rise,
    Drift,
}

/// 一件擺設:原點在村子座標的哪裡(y 從廣場的地面算)、原點自己再轉多少、怎麼動
pub struct Piece {
    pub at: Vec3,
    pub turn: f32,
    pub sway: Sway,
    /// 看得到幾成(霧、熱氣是稀稀的)
    pub thick: f32,
    /// 貼在地上、屋頂上的:不投影子
    pub flat: bool,
    pub kit: Kit,
}

/// 一串:從原點往 +x 拉 len 格的繩子,中間垂下來,掛 n 個
fn string(len: f32, n: usize, hang: Hang, paper: u32) -> Kit {
    let mut k = Kit::default();
    let sag = len * 0.06;
    let y = |x: f32| -sag * 4.0 * (x / len) * (1.0 - x / len);
    let at = |i: i32| Vec3::new(len * i as f32 / 16.0, y(len * i as f32 / 16.0), 0.0);
    for i in 0..16 {
        k.rod(at(i), at(i + 1), 0.022, CAP);
    }
    for i in 0..n {
        let x = len * (i as f32 + 0.5) / n as f32;
        dangle(&mut k, Vec3::new(x, y(x), 0.0), hang, paper, i);
    }
    k
}

/// 繩子上掛的一個,頂在 top
fn dangle(k: &mut Kit, top: Vec3, hang: Hang, paper: u32, i: usize) {
    let bit = |c: u32| Some(Dot(hex(c), false));
    match hang {
        Hang::Lantern => lantern(k, top, paper),
        Hang::Bell => {
            // 玻璃風鈴:倒扣的小碗,下面一條紙籤
            let c = top - Vec3::Y * 0.3;
            k.rod(top, top - Vec3::Y * 0.75, 0.01, 0xf2efe4);
            k.dots(c - Vec3::new(0.25, 0.1875, 0.25), PX, [8, 7, 8], &|p| {
                let q = p - c;
                (q.y > -0.12 && q.length() < 0.24 && q.length() > 0.14).then_some(Dot(hex(if q.y < -0.05 { 0x4fa8c8 } else { [0xa4dff0, 0xf2b8c4, 0xd2f0a8][i % 3] }), true))
            });
            k.dots(top - Vec3::new(0.09375, 1.125, 0.03125), PX, [3, 8, 1], &|_| bit([0xfff6dc, 0xf7c8d0, 0xcfe8f4][i % 3]));
        }
        Hang::Umbrella => {
            let c = [0xc8402f, 0x3f6fa8, 0xe0a83a, 0x5f8a5a, 0x8a5fa8][i % 5];
            // 紙透光,當成自己會亮
            let o = top - Vec3::Y * 0.95;
            k.dots(o - Vec3::new(0.75, 0.0, 0.75), 1.5 * PX, [16, 11, 16], &|p| crate::style::umbrella(p - o, 0.72, 0.92, c).map(|q| Dot(q.0, true)));
        }
        Hang::Crane => {
            // 三隻紙鶴串在一起
            k.rod(top, top - Vec3::Y * 1.05, 0.01, 0xf2efe4);
            for j in 0..3 {
                let c = top - Vec3::Y * (0.3 + j as f32 * 0.34);
                let col = [0xe2493f, 0xf7c84a, 0x3f9fd0, 0x6ab04a, 0xf28ab0, 0xffffff][(i * 2 + j) % 6];
                k.dots(c - Vec3::new(0.25, 0.125, 0.1875), PX, [8, 5, 6], &|p| {
                    let q = p - c;
                    let wing = (q.y - q.x.abs() * 0.5 + 0.02).abs() < 0.045 && q.z.abs() < 0.13 - q.x.abs() * 0.35;
                    let body = q.x.abs() < 0.04 && (q.y - q.z.abs() * 0.6 + 0.04).abs() < 0.05;
                    (wing || body).then_some(Dot(hex(col), false))
                });
            }
        }
        Hang::Persimmon => {
            // 曬柿餅:一條繩子四顆
            k.rod(top, top - Vec3::Y * 1.2, 0.012, 0xd9bb84);
            for j in 0..4 {
                let c = top - Vec3::Y * (0.25 + j as f32 * 0.28);
                k.dots(c - Vec3::new(0.15625, 0.125, 0.15625), PX, [5, 5, 5], &|p| {
                    ball(p, c, Vec3::new(0.15, 0.12, 0.15)).then_some(Dot(hex(if p.y - c.y > 0.07 { 0x6a8f3a } else if (i + j) % 3 == 0 { 0xd8641c } else { 0xf0862c }), false))
                });
            }
        }
        Hang::Wisteria => {
            // 一串藤花,上面寬、下面尖
            let len = 0.8 + 0.35 * hash(i as i32, 3, 7);
            k.dots(top - Vec3::new(0.21875, len, 0.21875), PX, [7, (len / PX) as i32, 7], &|p| {
                let t = (top.y - p.y) / len;
                let r = 0.2 * (1.0 - t).powf(0.7);
                let q = p - top;
                (q.x.hypot(q.z) < r && hash((p.x * 16.0) as i32, (p.y * 16.0) as i32, (p.z * 16.0) as i32 + i as i32) < 0.82)
                    .then_some(Dot(hex(if t > 0.75 { 0xe9dcfa } else if hash((p.x * 16.0) as i32, (p.y * 12.0) as i32, 3) < 0.4 { 0x8f6fd0 } else { 0xb79be8 }), false))
            });
        }
    }
}

/// 直立的長旗:柱子在原點,布往 +x
fn flag(cloth: u32, mark: u32) -> Kit {
    let mut k = Kit::default();
    pole(&mut k, 0.0, 0.0, 3.6);
    k.cuboid(Vec3::new(0.0, 3.4375, -0.03125), Vec3::new(0.75, 3.5, 0.03125), PX, &|_| Dot(hex(POLE), false));
    k.dots(Vec3::new(0.0625, 0.9, -0.03125), PX, [11, 40, 1], &|p| {
        let (x, y) = (p.x - 0.0625 - 5.5 * PX, p.y - 0.9);
        // 上下一條邊,中間三個圓點
        let edge = !(0.16..=2.34).contains(&y);
        let dot = [0.62, 1.25, 1.88].iter().any(|c| x.hypot(y - c) < 0.2);
        Some(Dot(hex(if edge || dot { mark } else { cloth }), false))
    });
    k
}

/// 攤位賣的東西(檯子上擺什麼)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goods {
    /// 一籃一籃圓圓的:蔬果、柿子
    Fruit([u32; 3]),
    /// 一串三顆:糰子
    Sticks([u32; 3]),
    /// 躺在木板上的魚
    Fish,
    /// 陶甕、瓶子:梅干、楓糖
    Jars(u32),
    /// 碗,裡面裝什麼顏色:熱粥、湯、麵
    Bowls(u32),
    /// 茶壺
    Pots(u32),
    /// 竹簍
    Baskets,
    /// 小盆栽
    Bonsai,
    /// 一捲一捲的布
    Rolls([u32; 3]),
    /// 立著的風箏
    Kites([u32; 3]),
}

/// 圓的一點一點:中心 c、半徑 r(x、y、z 可以不一樣)
fn ball(p: Vec3, c: Vec3, r: Vec3) -> bool {
    ((p - c) / r).length_squared() < 1.0
}

/// 檯子上的貨:x 從 −1.4 到 1.4,z 從 −0.4(大街那邊)到 0.4,檯面 y = 1
fn goods(k: &mut Kit, g: Goods) {
    let top = 1.0;
    // 一排三份,中間在 x
    let three = [-0.95f32, 0.0, 0.95];
    match g {
        Goods::Rolls(c) => {
            // 布捲橫著疊:下面三捲、上面兩捲
            for (i, (x, y)) in [(-0.9, 0.14), (0.0, 0.14), (0.9, 0.14), (-0.45, 0.4), (0.45, 0.4)].into_iter().enumerate() {
                let o = Vec3::new(x, top + y, 0.0);
                k.dots(o - Vec3::new(0.4, 0.15625, 0.3125), PX, [13, 5, 10], &|p| {
                    let q = p - o;
                    let r = (q.y / 0.15).hypot(q.z / 0.28);
                    let end = q.x.abs() > 0.34;
                    (r < 1.0).then_some(Dot(hex(if end && r < 0.45 { 0xc9a36a } else { c[i % 3] }).map(|v| v * if r > 0.8 && end { 0.8 } else { 1.0 }), false))
                });
            }
        }
        Goods::Fruit(c) => {
            for (i, x) in three.into_iter().enumerate() {
                basket(k, Vec3::new(x, top, 0.0), 0.42, 0.2);
                for (j, (dx, dy, dz)) in [(-0.18, 0.2, -0.15), (0.17, 0.2, -0.17), (-0.15, 0.2, 0.17), (0.19, 0.2, 0.15), (0.0, 0.36, 0.0)].into_iter().enumerate() {
                    let o = Vec3::new(x + dx, top + dy + 0.02, dz);
                    k.dots(o - Vec3::splat(0.15625), PX, [5, 5, 5], &|p| {
                        ball(p, o, Vec3::splat(0.15)).then_some(Dot(if p.y - o.y > 0.1 && (p - o).x.hypot((p - o).z) < 0.05 { hex(0x3f6b34) } else { hex(c[(i + j / 4) % 3]) }, false))
                    });
                }
            }
        }
        Goods::Sticks(c) => {
            for x in three {
                k.cuboid(Vec3::new(x - 0.375, top, -0.3125), Vec3::new(x + 0.375, top + PX, 0.3125), PX, &|_| Dot(hex(0xe9e2d3), false));
                for (i, dz) in [-0.2f32, 0.0, 0.2].into_iter().enumerate() {
                    let y = top + 0.14 + if i == 1 { 0.03 } else { 0.0 };
                    k.rod(Vec3::new(x - 0.36, y, dz), Vec3::new(x + 0.3, y, dz), 0.015, 0xd9bb84);
                    for (j, cc) in c.into_iter().enumerate() {
                        let o = Vec3::new(x - 0.14 + j as f32 * 0.17, y, dz);
                        k.dots(o - Vec3::splat(0.09375), PX / 2.0, [6, 6, 6], &|p| ball(p, o, Vec3::splat(0.088)).then_some(Dot(hex(cc), false)));
                    }
                }
            }
        }
        Goods::Fish => {
            k.dots(Vec3::new(-1.375, top, -0.375), PX, [44, 6, 12], &|p| (p.y - top < 0.08 + (p.z + 0.375) * 0.3).then_some(Dot(if p.y - top < 0.05 { hex(0x7a5a3a) } else { hex(0xdff1f7) }, false)));
            for i in 0..5 {
                let o = Vec3::new(-1.08 + i as f32 * 0.54, top + 0.27, 0.0);
                let body = [0x7f9db0, 0xd9705a, 0x8fa9a0, 0x6f8fb8, 0xc9ced4][i];
                k.dots(o - Vec3::new(0.125, 0.125, 0.375), PX, [4, 5, 12], &|p| {
                    let q = p - o;
                    // 頭朝大街;尾巴在後面張開
                    let half = if q.z > 0.2 { 0.04 + (q.z - 0.2) * 0.6 } else { 0.115 * (1.0 - ((q.z + 0.06) / 0.32).powi(2)).max(0.0).sqrt() };
                    let on = q.x.abs() < half && (q.y - q.z * 0.3).abs() < 0.075;
                    on.then_some(Dot(if q.z < -0.2 && q.x.abs() > 0.05 { hex(0x20242c) } else if q.x.abs() < 0.04 { hex(body).map(|v| v * 0.8) } else { hex(body) }, false))
                });
            }
        }
        Goods::Jars(c) => {
            for x in three {
                for (dx, dz, h) in [(-0.2, 0.12, 0.5), (0.2, 0.12, 0.5), (0.0, -0.2, 0.36)] {
                    let o = Vec3::new(x + dx, top, dz);
                    k.dots(o - Vec3::new(0.1875, 0.0, 0.1875), PX, [6, (h / PX) as i32, 6], &|p| {
                        let (r, y) = ((p.x - o.x).hypot(p.z - o.z), (p.y - top) / h);
                        let wide = if y > 0.82 { 0.12 } else if y > 0.7 { 0.09 } else { 0.18 * (1.0 - (y - 0.4).powi(2)).sqrt() };
                        (r < wide).then_some(Dot(hex(if y > 0.82 { 0xe9dcc0 } else if (0.3..0.5).contains(&y) && p.z < o.z { 0xfff4dc } else { c }), false))
                    });
                }
            }
        }
        Goods::Bowls(c) => {
            for x in three {
                for dz in [-0.18f32, 0.2] {
                    let o = Vec3::new(x + if dz > 0.0 { 0.12 } else { -0.12 }, top, dz);
                    k.dots(o - Vec3::new(0.1875, 0.0, 0.1875), PX, [6, 4, 6], &|p| {
                        let (r, y) = ((p.x - o.x).hypot(p.z - o.z), p.y - top);
                        let wide = 0.1 + y * 0.45;
                        (r < wide).then_some(Dot(if y > 0.18 && r < 0.13 { hex(c) } else { hex(0xb5372c) }, false))
                    });
                }
            }
            // 後面一大鍋
            let o = Vec3::new(1.05, top, 0.28);
            k.dots(o - Vec3::new(0.3125, 0.0, 0.3125), PX, [10, 7, 10], &|p| {
                let (r, y) = ((p.x - o.x).hypot(p.z - o.z), p.y - top);
                (r < 0.3).then_some(Dot(if y > 0.37 && r < 0.24 { hex(c) } else { hex(0x33302f) }, false))
            });
        }
        Goods::Pots(c) => {
            for x in three {
                let o = Vec3::new(x, top + 0.2, 0.0);
                k.dots(o - Vec3::new(0.4375, 0.25, 0.25), PX, [14, 11, 8], &|p| teapot(p - o, c));
            }
        }
        Goods::Baskets => {
            for (x, h) in three.into_iter().zip([0.42f32, 0.3, 0.5]) {
                basket(k, Vec3::new(x, top, 0.0), 0.36, h);
            }
        }
        Goods::Bonsai => {
            for (i, x) in three.into_iter().enumerate() {
                let o = Vec3::new(x, top, 0.0);
                k.dots(o - Vec3::new(0.375, 0.0, 0.3125), PX, [12, 13, 10], &|p| {
                    let q = p - o;
                    if q.y < 0.14 {
                        return (q.x.abs() < 0.26 && q.z.abs() < 0.18).then_some(Dot(hex([0x35506e, 0x7a3b2c, 0x4d6b4f][i]), false));
                    }
                    let lean = (q.y * 5.0).sin() * 0.09;
                    if ball(q, Vec3::new(lean + 0.12, 0.46, 0.0), Vec3::new(0.22, 0.09, 0.2)) || ball(q, Vec3::new(-0.13, 0.62, 0.0), Vec3::new(0.2, 0.1, 0.18)) {
                        return Some(Dot(hex(0x3f7a43), false));
                    }
                    ((q.x - lean).abs() < 0.05 && q.z.abs() < 0.05 && q.y < 0.62).then_some(Dot(hex(0x5b4030), false))
                });
            }
        }
        Goods::Kites(c) => {
            for (i, x) in three.into_iter().enumerate() {
                let o = Vec3::new(x, top + 0.45, 0.2);
                k.dots(o - Vec3::new(0.40625, 0.4375, 0.03125), PX, [13, 14, 1], &|p| {
                    let q = p - o;
                    let d = q.x.abs() / 0.4 + q.y.abs() / 0.44;
                    let bone = q.x.abs() < 0.04 || q.y.abs() < 0.04;
                    (d < 1.0).then_some(Dot(hex(if bone { 0x7a5a3a } else if d > 0.72 || (q.x * q.y) > 0.0 { c[i] } else { 0xfff4dc }), false))
                });
                k.rod(o - Vec3::Y * 0.44, o - Vec3::new(0.12, 0.45, 0.4), 0.015, c[i]);
            }
        }
    }
}
/// 竹簍:一條一條編起來的
fn basket(k: &mut Kit, o: Vec3, r: f32, h: f32) {
    let n = (2.0 * r / PX).ceil() as i32;
    k.dots(o - Vec3::new(r, 0.0, r), PX, [n, (h / PX).round() as i32, n], &|p| {
        let d = (p.x - o.x).hypot(p.z - o.z);
        let weave = (((p.x + p.z) / PX / 2.0).floor() as i32 + ((p.y - o.y) / PX) as i32) % 2 == 0;
        (d < r && (d > r - 0.11 || p.y - o.y < PX)).then_some(Dot(hex(if p.y - o.y > h - PX { 0x8a6432 } else if weave { 0xc9a15c } else { 0xb18a48 }), false))
    });
}
/// 一把茶壺(中心在原點,大約 0.85 寬)
pub(crate) fn teapot(q: Vec3, c: u32) -> Option<Dot> {
    let body = ball(q, Vec3::ZERO, Vec3::new(0.24, 0.19, 0.24));
    let lid = q.y > 0.15 && q.y < 0.21 && q.x.hypot(q.z) < 0.13 || q.y >= 0.21 && q.y < 0.28 && q.x.hypot(q.z) < 0.05;
    let spout = q.z.abs() < 0.05 && q.x > 0.18 && q.x < 0.4 && (q.y - (q.x - 0.2) * 0.9).abs() < 0.06;
    let ring = (q.x + 0.25).hypot(q.y);
    let grip = q.z.abs() < 0.04 && q.x < -0.15 && (0.08..0.15).contains(&ring);
    let band = q.y.abs() < 0.04 && body;
    (body || lid || spout || grip).then_some(Dot(hex(if band { 0xf0e2c0 } else { c }), false))
}

/// 一個攤位:棚子、檯子前的布、貨。原點在檯子中間那格的地面,−z 是大街
fn stall(cloth: u32, g: Goods) -> Kit {
    let mut k = Kit::default();
    for (x, z, h) in [(-1.6, -0.55, 2.5), (1.6, -0.55, 2.5), (-1.6, 1.7, 2.9), (1.6, 1.7, 2.9)] {
        k.rod(Vec3::new(x, 0.0, z), Vec3::new(x, h, z), 0.05, POLE);
    }
    // 斜的布棚:紅白直條,前面垂下來一片一片的
    let px = 0.125;
    let slope = |z: f32| 2.42 + (z + 0.9) * 0.19;
    k.dots(Vec3::new(-1.875, 2.0, -1.0), px, [30, 9, 24], &|p| {
        let stripe = ((p.x + 1.875) / 0.375).floor() as i32 % 2 == 0;
        let c = Dot(hex(if stripe { cloth } else { 0xf6ecd8 }), false);
        if p.z < -0.875 {
            let u = ((p.x + 1.875) / 0.375).fract();
            return (p.y < slope(p.z) + 0.07 && p.y > if (0.2..0.8).contains(&u) { 2.06 } else { 2.2 }).then_some(c);
        }
        ((p.y - slope(p.z)).abs() < 0.07).then_some(c)
    });
    // 檯子前面的布,中間一個白圓
    k.dots(Vec3::new(-1.5, 0.1875, -0.5625), PX, [48, 13, 1], &|p| {
        let r = p.x.hypot(p.y - 0.6);
        Some(Dot(hex(if r < 0.24 && r > 0.15 || r < 0.07 { 0xfff4dc } else { cloth }).map(|v| v * if p.y < 0.26 { 0.8 } else { 1.0 }), false))
    });
    k.cuboid(Vec3::new(-1.5625, 1.0, -0.5625), Vec3::new(1.5625, 1.0625, 0.5625), PX, &|p| Dot(hex(0x8a6440).map(|v| v * if (p.z * 5.0).fract().abs() < 0.12 { 0.82 } else { 1.0 }), false));
    let mut top = Kit::default();
    goods(&mut top, g);
    for p in &mut top.pos {
        p[1] += PX;
    }
    k.add(top);
    lantern(&mut k, Vec3::new(-1.35, 2.35, -0.6), cloth);
    lantern(&mut k, Vec3::new(1.35, 2.35, -0.6), cloth);
    k
}

/// 祭典的太鼓:架子上橫躺的大鼓
fn drum() -> Kit {
    let mut k = Kit::default();
    for (x, z) in [(-0.5, -0.4), (0.5, -0.4), (-0.5, 0.4), (0.5, 0.4)] {
        k.rod(Vec3::new(x * 1.2, 0.0, z), Vec3::new(x * 0.8, 1.0, z), 0.06, POLE);
    }
    let o = Vec3::new(0.0, 1.45, 0.0);
    k.dots(o - Vec3::new(0.625, 0.625, 0.5), PX, [20, 20, 16], &|p| {
        let q = p - o;
        let r = q.x.hypot(q.y);
        let skin = q.z.abs() > 0.43;
        let c = if skin {
            // 鼓皮上三個巴紋,邊上一圈鉚釘
            if r > 0.5 { 0x2b2422 } else if (0..3).any(|i| { let a = i as f32 * TAU / 3.0; (q.x - a.cos() * 0.17).hypot(q.y - a.sin() * 0.17) < 0.11 }) { 0x2b2422 } else { 0xf3e4c4 }
        } else if q.z.abs() > 0.36 { 0xd9b04a } else { 0x9c3226 };
        (r < 0.56 + 0.06 * (1.0 - (q.z / 0.45).powi(2))).then_some(Dot(hex(c), false))
    });
    k
}

/// 廣場四個角和大街兩邊掛燈籠串的柱子
const CORNER: f32 = 7.0;
const STREET: f32 = 3.0;
/// 大街上掛燈籠的地方(中間空出來的兩段是攤位)
const ROWS: [f32; 4] = [10.0, 15.0, 20.0, 25.0];
const STRUNG: f32 = 4.75;

/// 祭典才掛出來的:廣場上空交叉的彩色燈籠、祭壇兩邊的太鼓
pub fn festive() -> Vec<Piece> {
    let len = CORNER * 2.0 * std::f32::consts::SQRT_2;
    let mut out = Vec::new();
    for (x, turn, c) in [(-CORNER, FRAC_PI_4, 0xf2b632), (CORNER, 3.0 * FRAC_PI_4, 0x3f8fd0)] {
        out.push(Piece { at: Vec3::new(x, STRUNG, CORNER), turn, sway: Sway::Swing, thick: 1.0, flat: false, kit: string(len, 10, Hang::Lantern, c) });
    }
    for (x, turn) in [(-3.2, 0.4), (3.2, -0.4)] {
        out.push(Piece { at: Vec3::new(x, 0.0, -6.0), turn, sway: Sway::Still, thick: 1.0, flat: false, kit: drum() });
    }
    for z in ROWS {
        out.push(Piece { at: Vec3::new(-STREET, STRUNG - 0.9, z + 2.5), turn: 0.0, sway: Sway::Swing, thick: 1.0, flat: false, kit: string(2.0 * STREET, 3, Hang::Lantern, 0xf2b632) });
    }
    out
}

/// 灑在地上的花瓣、落葉:(村子座標) 方塊頂上薄薄的小片。only:那格能不能灑
fn petals(c: [u32; 2], near: impl Fn(i32, i32) -> f32) -> Kit {
    let mut k = Kit::default();
    for z in -20..=30i32 {
        for x in -20..=22i32 {
            for i in 0..3 {
                if hash(x, z, i) < near(x, z) {
                    let (u, v) = (hash(x, i, z + 50), hash(z, i + 9, x));
                    let p = Vec3::new(x as f32 - 0.5 + u * 0.85, 0.005 + 0.004 * i as f32, z as f32 - 0.5 + v * 0.85);
                    k.flat(p, 0.09 + 0.07 * hash(x, z, i + 20), c[(hash(z, x, i) * 2.0) as usize % 2]);
                }
            }
        }
    }
    k
}

/// 塔後面那塊地上不是方塊的東西。原點在那塊地的中間、地面上
fn yard(kind: Plot) -> Vec<(Vec3, f32, Sway, f32, Kit)> {
    let mut k = Kit::default();
    let mut more = Vec::new();
    let flowers = |k: &mut Kit, c: [u32; 3], skip: &dyn Fn(f32, f32) -> bool| {
        for i in 0..150 {
            let (x, z) = (hash(i, 1, 0) * 9.0 - 4.5, hash(i, 2, 0) * 9.0 - 4.5);
            if skip(x, z) {
                continue;
            }
            let h = 0.3 + 0.3 * hash(i, 3, 0);
            // 一條一條種同一個顏色
            let col = c[(((x + 4.5) / 3.0) as usize).min(2)];
            k.rod(Vec3::new(x, 0.0, z), Vec3::new(x, h, z), 0.02, 0x4f8a3a);
            let o = Vec3::new(x, h, z);
            k.dots(o - Vec3::new(0.15625, 0.0625, 0.15625), PX, [5, 2, 5], &|p| {
                let q = p - o;
                (q.x.abs() + q.z.abs() < 0.2).then_some(Dot(hex(if q.x.hypot(q.z) < 0.05 { 0xf2d060 } else { col }), false))
            });
        }
    };
    let puff = |s: f32, c: u32| {
        let mut k = Kit::default();
        k.dots(Vec3::splat(-0.5) * s, 0.125, [(8.0 * s) as i32; 3], &|p| (p.length() < 0.45 * s).then_some(Dot(hex(c), true)));
        k
    };
    match kind {
        Plot::Flowers(c) => flowers(&mut k, c, &|_, _| false),
        Plot::Mats(c) => {
            flowers(&mut k, c, &|x, z| x.abs() < 2.6 && z.abs() < 2.6);
            for (x, z) in [(-1.2, -1.0), (1.3, 0.9)] {
                k.cuboid(Vec3::new(x - 1.1, 0.0, z - 0.8), Vec3::new(x + 1.1, 0.0625, z + 0.8), PX, &|p| Dot(hex(if (p.x - x).abs() > 1.0 || (p.z - z).abs() > 0.7 { 0xf0dcb0 } else { 0xc0322c }), false));
                let mut g = Kit::default();
                goods(&mut g, Goods::Sticks([0xf2a7bd, 0xfdf6e8, 0x8fbf6a]));
                k.put(g, Vec3::new(x, -0.94, z), 0.7);
            }
        }
        Plot::Paddy => {
            for z in -4..=4i32 {
                for x in -4..=4i32 {
                    if x != 0 && z != 0 {
                        for (a, b) in [(-0.25, -0.25), (0.25, 0.25)] {
                            let o = Vec3::new(x as f32 + a, -0.2, z as f32 + b);
                            for t in [-0.12f32, 0.0, 0.12] {
                                k.rod(o, o + Vec3::new(t, 0.62, t * 0.5), 0.022, 0x7fb84a);
                            }
                        }
                    }
                }
            }
            for (x, z, t) in [(-2.5, 1.6, 0.7), (2.2, -2.4, 2.4), (3.3, 2.7, 4.0)] {
                more.push((Vec3::new(x, -0.15, z), t, Sway::Still, 1.0, heron(0xf6f8f4, 0xe8b84a)));
            }
        }
        Plot::Cranes => {
            for (x, z, t) in [(-1.6, 1.2, 0.5), (1.9, -0.9, 3.6), (4.9, 3.4, 4.2)] {
                more.push((Vec3::new(x, -0.12, z), t, Sway::Still, 1.0, heron(0xf6f8f4, 0xc8342c)));
            }
            lilies(&mut k);
        }
        Plot::Reeds => {
            lilies(&mut k);
            for i in 0..46 {
                let a = i as f32 * 2.4;
                let r = 3.9 + 1.2 * hash(i, 1, 1);
                let o = Vec3::new(a.cos() * r, -0.1, a.sin() * r);
                let t = Vec3::new(0.12 * a.sin(), 1.0 + 0.5 * hash(i, 2, 1), 0.12 * a.cos());
                k.rod(o, o + t, 0.022, 0x5f9a48);
                if i % 3 == 0 {
                    k.rod(o + t * 0.82, o + t * 1.05, 0.06, 0x7a4a2c);
                }
            }
        }
        Plot::Canal => {
            // 水車:架在水渠兩邊的石頭上
            let mut m = Kit::default();
            m.dots(Vec3::new(-1.75, -1.75, -0.4375), 0.125, [28, 28, 7], &|p| {
                let (r, a) = (p.x.hypot(p.y), (p.y.atan2(p.x) / TAU + 1.0) * 12.0);
                let rim = (1.3..1.5).contains(&r) && p.z.abs() > 0.25;
                let spoke = r < 1.35 && p.z.abs() > 0.25 && (a * 0.5).fract() < 0.13 / r.max(0.2);
                let paddle = (1.2..1.74).contains(&r) && a.fract() < 0.18;
                (rim || spoke || paddle || r < 0.2).then_some(Dot(hex(if paddle { 0x9a7446 } else { 0x6f4c30 }), false))
            });
            more.push((Vec3::new(0.0, 1.0, 0.0), 0.0, Sway::Spin, 1.0, m));
            k.rod(Vec3::new(0.0, 1.0, -0.9), Vec3::new(0.0, 1.0, 0.9), 0.07, POLE);
            for z in [-0.8, 0.8] {
                for x in [-0.7, 0.7] {
                    k.rod(Vec3::new(x, -0.9, z), Vec3::new(0.0, 1.05, z), 0.07, POLE);
                }
            }
        }
        Plot::Spring => {
            // 熱氣、浮在水上的木盆
            for i in 0..6 {
                let (x, z) = (hash(i, 1, 5) * 5.0 - 2.5, hash(i, 2, 5) * 5.0 - 2.5);
                more.push((Vec3::new(x, 0.2, z), 0.0, Sway::Rise, 0.16, puff(1.5 + hash(i, 3, 5), 0xffffff)));
            }
            for (x, z) in [(1.4, 1.0), (-1.7, -1.2)] {
                let o = Vec3::new(x, -0.14, z);
                k.dots(o - Vec3::new(0.3125, 0.0, 0.3125), PX, [10, 4, 10], &|p| {
                    let q = (p.x - o.x).hypot(p.z - o.z);
                    (q < 0.3 && (q > 0.23 || p.y - o.y < 0.07)).then_some(Dot(hex(if ((p.y - o.y) / PX) as i32 == 2 { 0x6a4a2c } else { 0xd2a868 }), false))
                });
            }
        }
        Plot::Deck(stars) => {
            let o = Vec3::new(0.0, 1.0, 0.0);
            if stars {
                // 渾天儀:三個圈和一根望遠筒
                k.dots(o - Vec3::new(1.125, 0.0, 1.125), 1.0 / 12.0, [27, 28, 27], &|p| {
                    let q = p - o - Vec3::new(0.0, 1.25, 0.0);
                    let r = q.length();
                    let ring = (r - 0.95).abs() < 0.07 && (q.y.abs() < 0.06 || q.x.abs() < 0.06 || (q.y - q.z).abs() < 0.08);
                    let foot = p.y - o.y < 0.3 && q.x.hypot(q.z) < 0.5 - (p.y - o.y) || q.x.hypot(q.z) < 0.08 && q.y < -0.85;
                    let tube = (q - Vec3::new(0.0, 0.7, 0.7) * q.dot(Vec3::new(0.0, 0.7, 0.7))).length() < 0.1 && r < 0.9;
                    if r < 0.2 {
                        return Some(Dot(hex(0x9fd0ff), true));
                    }
                    (ring || foot || tube).then_some(Dot(hex(if tube { 0x7a5a2c } else { 0xc8a04a }), false))
                });
            } else {
                // 供桌上一疊月見糰子和芒草瓶
                k.cuboid(o + Vec3::new(-0.625, 0.375, -0.375), o + Vec3::new(0.625, 0.5, 0.375), PX, &|_| Dot(hex(0xd2a868), false));
                for (x, z) in [(-0.5, -0.3), (0.5, -0.3), (-0.5, 0.3), (0.5, 0.3)] {
                    k.rod(o + Vec3::new(x, 0.0, z), o + Vec3::new(x, 0.4, z), 0.05, 0xa87a44);
                }
                for (i, (y, n)) in [(0.6, 3), (0.78, 2), (0.96, 1)].into_iter().enumerate() {
                    for a in 0..n * n {
                        let q = Vec3::new(((a % n) as f32 - (n - 1) as f32 / 2.0) * 0.2 - 0.2, y, ((a / n) as f32 - (n - 1) as f32 / 2.0) * 0.2);
                        let c = o + q;
                        k.dots(c - Vec3::splat(0.125), PX, [4, 4, 4], &|p| ball(p, c, Vec3::splat(0.11)).then_some(Dot(hex(if i == 2 { 0xf7e08a } else { 0xfdf8ea }), false)));
                    }
                }
                for i in 0..6 {
                    let b = o + Vec3::new(0.38, 0.5, 0.0);
                    let t = Vec3::new((i as f32 - 2.5) * 0.12, 0.8 + 0.1 * (i % 3) as f32, 0.1 * ((i % 3) as f32 - 1.0));
                    k.rod(b, b + t, 0.015, 0xb8a86a);
                    k.rod(b + t * 0.75, b + t * 1.15, 0.045, 0xf2e8c8);
                }
            }
        }
        Plot::Dye => {
            for (i, z) in [-3.6f32, -1.2, 1.2, 3.6].into_iter().enumerate() {
                for x in [-4.2, 4.2] {
                    k.rod(Vec3::new(x, 0.0, z), Vec3::new(x, 2.7, z), 0.06, POLE);
                }
                k.rod(Vec3::new(-4.4, 2.6, z), Vec3::new(4.4, 2.6, z), 0.04, 0xb89a5a);
                for j in 0..3 {
                    let c = [0x4a3f9a, 0x7a6fd8, 0xf2f0ff, 0x3f5fa8, 0xb8a8f0][(i * 2 + j) % 5];
                    let x = -2.7 + j as f32 * 2.7;
                    let mut m = Kit::default();
                    m.dots(Vec3::new(-1.0, -2.1, -0.0625), 0.125, [16, 17, 1], &|p| {
                        // 絞染的一圈一圈
                        let r = ((p.x * 1.5).fract().abs() - 0.5).hypot((p.y * 1.2).fract().abs() - 0.5);
                        Some(Dot(hex(if (0.22..0.36).contains(&r) { 0xf6f4ff } else { c }), false))
                    });
                    more.push((Vec3::new(x, 2.6, z), 0.0, Sway::Swing, 1.0, m));
                }
            }
        }
        Plot::Birds => {
            for (i, (x, z, h)) in [(-3.0f32, -2.5f32, 2.6f32), (0.5, 0.5, 3.4), (3.2, -1.5, 2.2), (-2.2, 3.0, 2.0), (3.0, 3.2, 2.9)].into_iter().enumerate() {
                k.rod(Vec3::new(x, 0.0, z), Vec3::new(x, h, z), 0.07, POLE);
                let o = Vec3::new(x, h, z);
                let c = [0xc8402f, 0x3f6fa8, 0xe0a83a, 0x5f8a5a, 0xd8d0c0][i];
                k.dots(o - Vec3::new(0.5, 0.0, 0.5), PX, [16, 17, 16], &|p| {
                    let q = p - o;
                    if q.y < 0.55 {
                        let hole = q.z > 0.2 && q.x.hypot(q.y - 0.32) < 0.12;
                        return (q.x.abs() < 0.31 && q.z.abs() < 0.31).then_some(Dot(hex(if hole { 0x1f1712 } else { 0xc79a62 }), false));
                    }
                    (q.x.abs() < 0.48 - (q.y - 0.55) * 0.95 && q.z.abs() < 0.42).then_some(Dot(hex(c), false))
                });
                // 停在屋頂上的小鳥
                let b = o + Vec3::new(0.0, 1.08, 0.0);
                k.dots(b - Vec3::new(0.125, 0.125, 0.1875), PX, [4, 5, 6], &|p| {
                    let q = p - b;
                    (ball(p, b, Vec3::new(0.1, 0.1, 0.15)) || ball(p, b + Vec3::new(0.0, 0.1, 0.1), Vec3::splat(0.075))).then_some(Dot(hex(if q.y < 0.0 { 0xf6f2e8 } else { 0x5a7a98 }), false))
                });
            }
        }
        Plot::Crops | Plot::Wheat | Plot::Tea | Plot::Grove | Plot::Lamps => {}
    }
    more.push((Vec3::ZERO, 0.0, Sway::Still, 1.0, k));
    more.retain(|m| !m.4.idx.is_empty());
    more
}

/// 站在水裡的白鳥(crown:頭頂的顏色)
fn heron(body: u32, crown: u32) -> Kit {
    let mut k = Kit::default();
    for x in [-0.07, 0.07] {
        k.rod(Vec3::new(x, 0.0, 0.0), Vec3::new(x, 0.62, 0.0), 0.022, 0x3a3a34);
    }
    let o = Vec3::new(0.0, 0.8, 0.0);
    k.dots(o - Vec3::new(0.1875, 0.25, 0.5), PX, [6, 17, 16], &|p| {
        let q = p - o;
        let c = |v: u32| Some(Dot(hex(v), false));
        if ball(q, Vec3::new(0.0, 0.0, -0.05), Vec3::new(0.17, 0.17, 0.32)) {
            return c(if q.z < -0.25 { 0x2b2b30 } else { body });
        }
        let neck = q.x.abs() < 0.05 && q.y > 0.05 && q.y < 0.62 && (q.z - 0.2 - 0.08 * (q.y * 7.0).sin()).abs() < 0.06;
        if neck {
            return c(body);
        }
        if ball(q, Vec3::new(0.0, 0.66, 0.22), Vec3::new(0.08, 0.08, 0.1)) {
            return c(if q.y > 0.68 { crown } else { body });
        }
        (q.x.abs() < 0.03 && (q.y - 0.64).abs() < 0.03 && (0.3..0.5).contains(&q.z)).then_some(Dot(hex(0xd8a83a), false))
    });
    k
}
/// 浮在池子上的荷葉和荷花
fn lilies(k: &mut Kit) {
    for i in 0..9 {
        let a = i as f32 * 2.4;
        let r = 0.9 + 2.5 * hash(i, 4, 4);
        let o = Vec3::new(a.cos() * r, -0.11, a.sin() * r);
        k.dots(o - Vec3::new(0.375, 0.0, 0.375), PX, [12, 1, 12], &|p| {
            let q = p - o;
            (q.x.hypot(q.z) < 0.34 && !(q.z.abs() < 0.05 && q.x > 0.0)).then_some(Dot(hex(0x4f9a4a), false))
        });
        if i % 3 == 0 {
            let b = o + Vec3::new(0.05, 0.12, 0.0);
            k.dots(b - Vec3::splat(0.125), PX, [4, 4, 4], &|p| ball(p, b, Vec3::new(0.13, 0.1, 0.13)).then_some(Dot(hex(if p.y > b.y + 0.03 { 0xfff0f4 } else { 0xf29ab4 }), false)));
        }
    }
}

/// 屋頂上的積雪:每一格屋頂最上面那塊的表面鋪薄薄一層
fn snow(sq: &Square, lots: &[crate::build::Lot]) -> Kit {
    use crate::block::{shape, slope_top, solid};
    let mut k = Kit::default();
    for l in lots {
        let mut top: HashMap<(i32, i32), (i32, u8)> = HashMap::new();
        for (x, y, z, b) in crate::build::build_plan(l.k, l.x, l.y, l.z, l.r).cells {
            if solid(b) && top.get(&(x, z)).is_none_or(|t| y > t.0) {
                top.insert((x, z), (y, b));
            }
        }
        for ((x, z), (y, b)) in top {
            // 只有屋頂那麼高的才積雪
            if y < l.y + 3 {
                continue;
            }
            for i in 0..4 {
                for j in 0..4 {
                    let (fx, fz) = ((i as f32 + 0.5) / 4.0, (j as f32 + 0.5) / 4.0);
                    let h = match shape(b) {
                        1 => slope_top(b, fx, fz),
                        2 => 0.5,
                        _ => 1.0,
                    };
                    // 世界的格子換成村子的座標
                    let w = Vec3::new(x as f32 + fx - sq.x as f32 - 0.5, y as f32 + h - sq.y as f32, z as f32 + fz - sq.z as f32 - 0.5);
                    let p = facing(sq).inverse() * w;
                    k.dots(p - Vec3::new(0.125, 0.17, 0.125), 0.25, [1; 3], &|_| Some(Dot(hex(0xf4f8fc), false)));
                }
            }
        }
    }
    k
}

/// 這個村子的擺設(st:它的特色;lots:村子裡的每一棟)
pub fn pieces(sq: &Square, st: &Style, lots: &[crate::build::Lot]) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut ground = Vec::new();
    let mut add = |x: f32, y: f32, z: f32, turn: f32, sway: Sway, kit: Kit| out.push(Piece { at: Vec3::new(x, y, z), turn, sway, thick: 1.0, flat: false, kit });
    let one = |h: f32| {
        let mut k = Kit::default();
        pole(&mut k, 0.0, 0.0, h);
        k
    };
    let c = CORNER;
    let (hang, paper) = (st.hang, st.paper);
    for (x, z) in [(-c, -c), (c, -c), (-c, c), (c, c)] {
        add(x, 0.0, z, 0.0, Sway::Still, one(STRUNG));
    }
    add(-c, STRUNG, -c, 0.0, Sway::Swing, string(2.0 * c, 7, hang, paper));
    add(-c, STRUNG, c, 0.0, Sway::Swing, string(2.0 * c, 7, hang, paper));
    add(-c, STRUNG, c, FRAC_PI_2, Sway::Swing, string(2.0 * c, 7, hang, paper));
    add(c, STRUNG, c, FRAC_PI_2, Sway::Swing, string(2.0 * c, 7, hang, paper));
    for z in ROWS {
        for x in [-STREET, STREET] {
            add(x, 0.0, z, 0.0, Sway::Still, one(STRUNG));
        }
        add(-STREET, STRUNG, z, 0.0, Sway::Swing, string(2.0 * STREET, 4, hang, paper));
    }
    // 藤花、柿子、紙傘這些不會亮,晚上靠兩排燈籠
    if hang != Hang::Lantern {
        for z in [12.5, 22.5] {
            add(-STREET, STRUNG - 0.4, z, 0.0, Sway::Swing, string(2.0 * STREET, 2, Hang::Lantern, paper));
        }
    }
    // 攤位:檯子的位置跟 square::build 的 STALL 一樣。第一個是這個村子的招牌,其他的輪著來
    let all = [
        Goods::Fruit([0xd8452e, 0xf0a030, 0x6aa544]),
        Goods::Sticks([0xf2a7bd, 0xfdf6e8, 0x8fbf6a]),
        Goods::Fish,
        Goods::Pots(0x3f6b58),
        Goods::Bowls(0xf3e3b8),
        Goods::Jars(0x8a4a32),
        Goods::Baskets,
        Goods::Rolls([0x3b5fa0, 0xc85a6e, 0xe0b04a]),
        Goods::Bonsai,
        Goods::Kites([0xd8452e, 0x3f8fd0, 0xe0a030]),
    ];
    let rest: Vec<Goods> = all.into_iter().filter(|g| std::mem::discriminant(g) != std::mem::discriminant(&st.goods)).collect();
    for (i, (x, z)) in [(4.0, 12.0), (-4.0, 12.0), (4.0, 22.0), (-4.0, 22.0)].into_iter().enumerate() {
        // −z 那面轉向大街
        let (cloth, g) = if i == 0 { (st.cloth, st.goods) } else { ([0x2f6f9f, 0x3d7f56, 0xd08a2c][i - 1], rest[(sq.k * 3 + i) % rest.len()]) };
        add(x, 0.0, z, if x > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 }, Sway::Still, stall(cloth, g));
    }
    for z in [27.0, 30.0, 33.0] {
        add(3.5, 0.0, z, 0.0, Sway::Flap, flag(st.cloth, 0xfff1cf));
        add(-3.5, 0.0, z, TAU / 2.0, Sway::Flap, flag(st.cloth, 0xfff1cf));
    }
    // 鎮村之寶
    let mut k = Kit::default();
    k.dots(Vec3::new(-1.5, 0.0, -1.5), 1.0 / 12.0, [36, 40, 36], &st.gem.2);
    let [gx, gz] = crate::square::DAIS;
    add(gx as f32, 1.0, gz as f32, 0.0, Sway::Still, k);
    if let Some(f) = st.floor {
        // 廣場和大街旁邊的草地上多,路上少
        let kit = petals(f, |x, z| if x.abs() <= 2 && z >= 8 || x * x + z * z < 81 { 0.1 } else { 0.42 });
        ground.push(kit);
    }
    if st.snow {
        ground.push(snow(sq, lots));
    }
    if st.tree == Tree::Round(crate::block::LEAF) && hang == Hang::Persimmon {
        let mut k = Kit::default();
        for [x, z, h] in crate::square::TREES {
            for i in 0..14 {
                let (a, y) = (i as f32 * 2.4, h as f32 - 1.0 + 2.2 * hash(i, x, z));
                let r = 2.35 - (y - h as f32).abs() * 0.5;
                let o = Vec3::new(x as f32 + a.cos() * r, y, z as f32 + a.sin() * r);
                k.dots(o - Vec3::splat(0.1875), PX, [6, 6, 6], &|p| ball(p, o, Vec3::new(0.18, 0.15, 0.18)).then_some(Dot(hex(if p.y - o.y > 0.1 { 0x5a7a30 } else { 0xf0862c }), false)));
            }
        }
        add(0.0, 0.0, 0.0, 0.0, Sway::Still, k);
    }
    out.extend(ground.into_iter().map(|kit| Piece { at: Vec3::ZERO, turn: 0.0, sway: Sway::Still, thick: 1.0, flat: true, kit }));
    let [mx, mz] = crate::square::MIDDLE;
    for (at, turn, sway, thick, kit) in yard(st.plot) {
        out.push(Piece { at: at + Vec3::new(mx as f32, 0.0, mz as f32), turn, sway, thick, flat: false, kit });
    }
    // 晚上的螢火蟲:草叢邊、廣場上都有
    if st.plot == Plot::Reeds {
        for i in 0..26 {
            let (x, z) = if i < 14 { (mx as f32 + 9.0 * hash(i, 1, 2) - 4.5, mz as f32 + 9.0 * hash(i, 2, 2) - 4.5) } else { (30.0 * hash(i, 1, 2) - 15.0, 40.0 * hash(i, 2, 2) - 12.0) };
            let mut k = Kit::default();
            k.dots(Vec3::splat(-0.035), 0.07, [1; 3], &|_| Some(Dot(hex(0xdcff6a), true)));
            out.push(Piece { at: Vec3::new(x, 1.2, z), turn: 0.0, sway: Sway::Drift, thick: 1.0, flat: false, kit: k });
        }
    }
    if st.mist {
        // 一片一片貼著地面的霧
        for i in 0..14 {
            let (x, z) = (36.0 * hash(i, 1, 8) - 18.0, 50.0 * hash(i, 2, 8) - 24.0);
            let r = Vec3::new(2.5 + 2.5 * hash(i, 3, 8), 0.45, 2.0 + 2.0 * hash(i, 4, 8));
            let mut k = Kit::default();
            k.dots(-r, 0.25, (r * 8.0).ceil().as_ivec3().to_array(), &|p| (ball(p, Vec3::ZERO, r)).then_some(Dot(hex(0xf2f6f8), false)));
            out.push(Piece { at: Vec3::new(x, 0.8 + 0.6 * hash(i, 5, 8), z), turn: 0.0, sway: Sway::Flap, thick: 0.1, flat: false, kit: k });
        }
    }
    out
}

// ---- 畫在世界裡 ----

/// 離村子這麼近才做、離這麼遠就收起來(跟住戶差不多)
const NEAR: f32 = 120.0;
const FAR: f32 = 136.0;
/// 薄膜高多少、往地底下伸多少
const DOME_H: f32 = 46.0;
const DOME_LOW: f32 = 26.0;

#[derive(Component)]
pub struct Decor {
    sway: Sway,
    at: Vec3,
    base: Quat,
    ph: f32,
}

#[derive(Resource, Default)]
pub struct Shown {
    /// 做好的村子(第幾個、是不是祭典那些):照哪個廣場做的、實體
    towns: HashMap<(usize, bool), (Square, Vec<Entity>)>,
    /// 一個村子一件一件做,還沒做的
    todo: Vec<((usize, bool), Piece)>,
    dome: Option<Handle<Mesh>>,
    /// 每個村子的薄膜(world.safe 的第幾個):中心、實體
    domes: HashMap<usize, (Vec3, Entity)>,
}

/// 罩子:半徑 1 的圈往上慢慢收起來,往下直直伸到地底
pub(crate) fn dome_mesh() -> Mesh {
    const SEG: usize = 96;
    const RING: usize = 20;
    let mut rows = vec![(1.0, -DOME_LOW)];
    rows.extend((0..=RING).map(|i| {
        let a = i as f32 / RING as f32 * FRAC_PI_2;
        // 邊邊直、頂上圓:走到邊上時薄膜就在安全範圍那一圈
        // 90 度的 cos 是比 0 小一點點的數,次方會變成不是數字:頂上就破一個洞
        (a.cos().max(0.0).powf(0.42), DOME_H * a.sin().powf(0.8))
    }));
    let (mut pos, mut nrm, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (j, &(r, y)) in rows.iter().enumerate() {
        let (a, b) = (rows[j.saturating_sub(1).max(1)], rows[(j + 1).min(rows.len() - 1)]);
        let (dr, dy) = ((b.0 - a.0) * SAFE_R, b.1 - a.1);
        let up = if j < 2 { Vec2::X } else { Vec2::new(dy, -dr).normalize_or(Vec2::Y) };
        for i in 0..=SEG {
            let t = i as f32 / SEG as f32 * TAU;
            pos.push([t.cos() * r * SAFE_R, y, t.sin() * r * SAFE_R]);
            nrm.push([t.cos() * up.x, up.y, t.sin() * up.x]);
            col.push([1.0f32; 4]);
            if j > 0 && i > 0 {
                let (p, q) = ((j * (SEG + 1) + i) as u32, ((j - 1) * (SEG + 1) + i) as u32);
                idx.extend([q - 1, p - 1, p, q - 1, p, q]);
            }
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m
}

/// 村子朝哪邊:村子座標轉成世界的旋轉
pub fn facing(sq: &Square) -> Quat {
    Quat::from_rotation_y(-(sq.r as f32) * FRAC_PI_2)
}

/// 這個村子中間的地面多高(以前蓋的村子沒有廣場:照清單,出生點照地面)
fn ground(world: &crate::world::World, story: &crate::Story, k: usize) -> Option<f32> {
    if let Some(s) = story.squares.iter().find(|s| s.k == k) {
        return Some(s.y as f32);
    }
    if k > 0 {
        return story.villages.get(k - 1).map(|v| v[1] as f32);
    }
    let y = (1..crate::world::CH).rev().find(|&y| crate::block::solid(world.get(0, y, 0)));
    world.loaded(0, 0).then_some(())?;
    y.map(|y| y as f32 + 1.0)
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    (world, story, chunks, params, clock, terrain, wind): (Res<crate::world::World>, Res<crate::Story>, Res<crate::Chunks>, Res<crate::VoxelParams>, Res<crate::Clock>, Res<crate::Terrain>, Res<crate::wind::Wind>),
    me: Single<&crate::Me>,
    mut shown: ResMut<Shown>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<VillageMaterial>>,
    mut all: Query<(&Decor, &mut Transform, &mut Visibility)>,
) {
    let shown = &mut *shown;
    let p = me.body.pos;
    let far = |x: f32, z: f32| (p[0] - x).hypot(p[2] - z);
    let fest = crate::festival::on(clock.day, clock.tod);
    // 收起來:走遠了、換了世界、祭典散場
    shown.towns.retain(|k, (sq, list)| {
        let keep = (fest || !k.1) && story.squares.iter().any(|s| s == sq) && far(sq.x as f32, sq.z as f32) < FAR;
        if !keep {
            list.iter().for_each(|e| commands.entity(*e).despawn());
            shown.todo.retain(|t| t.0 != *k);
        }
        keep
    });
    for f in [false, true].into_iter().filter(|f| fest || !f) {
        if let Some(sq) = story.squares.iter().find(|s| !shown.towns.contains_key(&(s.k, f)) && far(s.x as f32, s.z as f32) < NEAR) {
            shown.towns.insert((sq.k, f), (*sq, Vec::new()));
            shown.todo.extend(if f { festive() } else { pieces(sq, crate::sites::style(terrain.0.seed, sq.k), &story.homes.iter().filter(|l| l.k < crate::lodge::LODGE && (l.x - sq.x).abs().max((l.z - sq.z).abs()) < 60).copied().collect::<Vec<_>>()) }.into_iter().map(|q| ((sq.k, f), q)));
        }
    }
    // 一幀做兩件
    for _ in 0..2 {
        let Some((k, q)) = shown.todo.pop() else { break };
        let Some((sq, list)) = shown.towns.get_mut(&k) else { continue };
        let rot = facing(sq);
        let at = Vec3::new(sq.x as f32 + 0.5, sq.y as f32, sq.z as f32 + 0.5) + rot * q.at;
        let torch = crate::mobview::torch_add(&chunks, at.x.floor() as i32, (at.y + 1.0).floor() as i32, at.z.floor() as i32);
        let base = rot * Quat::from_rotation_y(q.turn);
        let mat = mats.add(VillageMaterial { sky: params.buf.clone(), u: VillageUniform { tint: Vec4::new(q.thick, 1.0, 1.0, torch), dome: Vec4::new(0.0, 0.0, (q.thick < 1.0) as u8 as f32, 0.0) } });
        let e = commands.spawn((
            Mesh3d(meshes.add(q.kit.mesh())),
            MeshMaterial3d(mat),
            Transform::from_translation(at).with_rotation(base),
            Decor { sway: q.sway, at, base, ph: at.x * 0.7 + at.z * 1.3 },
        ))
        .id();
        // 花瓣、霧、熱氣、螢火蟲不用投影子
        if q.thick < 1.0 || q.sway == Sway::Drift || q.flat {
            commands.entity(e).insert(NotShadowCaster);
        }
        list.push(e);
    }
    let t = time.elapsed_secs() % 3600.0;
    let night = !(0.26..0.76).contains(&clock.sky());
    // 有風的時候燈籠串、旗子擺得大一點
    let more = 1.0 + 1.6 * wind.k;
    for (d, mut tf, mut vis) in &mut all {
        match d.sway {
            Sway::Still => {}
            Sway::Swing => tf.rotation = d.base * Quat::from_rotation_x((t * 1.1 + d.ph).sin() * 0.09 * more),
            Sway::Flap => tf.rotation = d.base * Quat::from_rotation_y(((t * 1.7 + d.ph).sin() * 0.12 + (t * 3.9 + d.ph * 2.0).sin() * 0.05) * more),
            Sway::Spin => tf.rotation = d.base * Quat::from_rotation_z(-t * 0.7),
            Sway::Rise => {
                // 往上飄、先變大再縮掉,一直重來
                let k = (t * 0.22 + d.ph * 0.37).fract();
                tf.translation = d.at + Vec3::new((t * 0.5 + d.ph).sin() * 0.3, k * 2.6, 0.0);
                tf.scale = Vec3::splat((k * PI).sin().max(0.01));
            }
            Sway::Drift => {
                let w = |a: f32, b: f32| (t * a + d.ph * b).sin();
                tf.translation = d.at + Vec3::new(w(0.31, 1.0) * 1.8, w(0.53, 1.7) * 0.7, w(0.37, 2.3) * 1.8);
                // 一閃一閃
                tf.scale = Vec3::splat((w(1.4, 3.1) * 1.3).clamp(0.05, 1.0));
                vis.set_if_neq(if night { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
    }
    // ---- 結界薄膜 ----
    let spots: Vec<(usize, Vec3)> = world
        .safe
        .iter()
        .enumerate()
        .filter(|(_, c)| far(c[0], c[1]) < SAFE_R + FAR)
        .filter_map(|(k, c)| Some((k, Vec3::new(c[0], ground(&world, &story, k)?, c[1]))))
        .collect();
    shown.domes.retain(|k, (c, e)| {
        let keep = spots.iter().any(|s| s.0 == *k && s.1 == *c);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    for (k, c) in spots {
        shown.domes.entry(k).or_insert_with(|| {
            let mesh = shown.dome.get_or_insert_with(|| meshes.add(dome_mesh())).clone();
            let u = VillageUniform { tint: Vec3::from_array(hex(crate::sites::style(terrain.0.seed, k).dome)).extend(0.0), dome: c.extend(SAFE_R) };
            let mat = mats.add(VillageMaterial { sky: params.buf.clone(), u });
            (c, commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(c), NotShadowCaster, NotShadowReceiver)).id())
        });
    }
}

// ---- 煙火 ----

/// 一朵煙火:放了多久、實體、材質
pub struct Shot {
    t: f32,
    e: Entity,
    mat: Handle<VillageMaterial>,
}
/// 一朵多大、亮多久
const BURST_R: f32 = 9.0;
const BURST_T: f32 = 2.0;

/// 一朵煙火的光點:一層層的圓球,外面兩圈一個顏色、裡面一個
fn burst(a: u32, b: u32) -> Kit {
    let mut k = Kit::default();
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    for (n, r, s, c) in [(90, 1.0, 0.36, a), (60, 0.8, 0.26, a), (40, 0.5, 0.26, b)] {
        for i in 0..n {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let (q, t) = ((1.0 - y * y).sqrt(), golden * i as f32 + r);
            let o = Vec3::new(t.cos() * q, y, t.sin() * q) * BURST_R * r;
            k.dots(o - Vec3::splat(s / 2.0), s, [1; 3], &|_| Some(Dot(hex(c), true)));
        }
    }
    k
}

/// 祭典晚上天黑後,最近的村子上空一朵一朵放
#[allow(clippy::too_many_arguments)]
pub fn fireworks(
    mut commands: Commands,
    time: Res<Time>,
    (story, clock, params): (Res<crate::Story>, Res<crate::Clock>, Res<crate::VoxelParams>),
    me: Single<&crate::Me>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<VillageMaterial>>,
    mut sfx: ResMut<crate::sfx::Sfx>,
    mut tfs: Query<&mut Transform, With<NotShadowCaster>>,
    (mut shots, mut looks, mut wait, mut seed): (Local<Vec<Shot>>, Local<Vec<Handle<Mesh>>>, Local<f32>, Local<u32>),
) {
    let dt = time.delta_secs().min(0.1);
    shots.retain_mut(|s| {
        s.t += dt;
        if s.t >= BURST_T {
            commands.entity(s.e).despawn();
            return false;
        }
        let k = s.t / BURST_T;
        if let Ok(mut tf) = tfs.get_mut(s.e) {
            tf.scale = Vec3::splat(1.0 - (1.0 - k).powi(4));
            tf.translation.y -= dt * 2.2 * k;
        }
        // 後半段暗下去
        if let Some(mut m) = mats.get_mut(&s.mat) {
            m.u.tint = Vec4::new(1.0, 1.0, 1.0, 0.0) * (1.0 - ((k - 0.45) / 0.55).max(0.0)).powf(1.5);
        }
        true
    });
    if !crate::festival::on(clock.day, clock.tod) || clock.tod < crate::festival::DARK || crate::weather::wet(clock.weather) {
        return;
    }
    *wait -= dt;
    let p = me.body.pos;
    let far = |s: &&Square| (p[0] - s.x as f32).hypot(p[2] - s.z as f32);
    let Some(sq) = story.squares.iter().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|s| far(s) < 150.0) else { return };
    if *wait > 0.0 {
        return;
    }
    let mut rnd = || {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*seed >> 8) as f32 / 16_777_216.0
    };
    *wait = 0.7 + rnd() * 2.4;
    if looks.is_empty() {
        looks.extend([(0xff5a4a, 0xffe08a), (0x58c4ff, 0xffffff), (0xffc84a, 0xff7a3a), (0xb98cff, 0xffd0f0), (0x7dff9a, 0xfff7c0)].map(|(a, b)| meshes.add(burst(a, b).mesh())));
    }
    let look = looks[(rnd() * looks.len() as f32) as usize % looks.len()].clone();
    // 神社那一頭的天上:站在廣場和大街都看得到
    let at = facing(sq) * Vec3::new((rnd() - 0.5) * 44.0, 30.0 + rnd() * 12.0, -30.0 - rnd() * 16.0) + Vec3::new(sq.x as f32, sq.y as f32, sq.z as f32);
    let mat = mats.add(VillageMaterial { sky: params.buf.clone(), u: VillageUniform { tint: Vec4::ONE, dome: Vec4::ZERO } });
    let e = commands.spawn((Mesh3d(look), MeshMaterial3d(mat.clone()), Transform::from_translation(at).with_scale(Vec3::splat(0.01)), NotShadowCaster, NotShadowReceiver)).id();
    shots.push(Shot { t: 0.0, e, mat });
    sfx.at(crate::sound::Snd::Boom, (at.lerp(Vec3::from_array(p), 0.6)).to_array());
}
