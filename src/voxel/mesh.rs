//! 把一個區塊變成網格。在背景執行緒跑,輸入是 light.rs 的 Pad(區塊和周圍的複本)。
//!
//! 每個頂點帶:位置、法線、uv(面內 0..1)、uv_b(材質層、樹的顏色亂數)、
//! color(火把光 0–1、天光 0–1、角落陰影 AO、旗標/255)。著色器(assets/shaders/voxel.wesl)照網頁版的公式打光。
//! 不透明和挖洞的(樹葉)放一個網格,半透明的(水、玻璃、紙拉門)放另一個。

use crate::block::*;
use crate::light::{PAD, PX, Pad, pidx};
use crate::textures::{TALL_L, layer};
use crate::world::{CH, CW, Chunk, Y0};

// 旗標(color.w × 255)
pub const F_GRASS: u32 = 1;
pub const F_LEAF: u32 = 2;
pub const F_GLOW: u32 = 4; // 整面發光(火把)
pub const F_SNOW: u32 = 8; // 這一欄最上面的方塊:冬天積雪
pub const F_LAVA: u32 = 16; // 岩漿:流動的紅黃色帶
pub const F_GLOW_A: u32 = 32; // 材質透明度 < .97 的像素發光(燈籠、石燈籠的火、龍蛋)
pub const F_PLANT: u32 = 64; // 雜草:四面受光
pub const F_WATER: u32 = 128; // 水面
pub const F_SKY: u32 = 256; // 天空(畫在跟著相機的大盒子內側)
pub const F_GLASS: u32 = 512; // 玻璃、紙拉門:照材質透明

#[derive(Default)]
pub struct Buffers {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub uvb: Vec<[f32; 2]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}
impl Buffers {
    pub fn is_empty(&self) -> bool {
        self.idx.is_empty()
    }
}

#[derive(Default)]
pub struct MeshData {
    pub solid: Buffers,
    pub blend: Buffers,
    /// 0 以下不透明的面。另外放一個網格:在地面上時遠處的地底不用畫
    pub deep: Buffers,
    /// 這個區塊的火把光(照 Chunk::idx 排),給怪物生成和亮度用
    pub torch: Vec<u8>,
}

/// 遮住角落光線的方塊(網頁版 solidB:不透明整格,樹葉也算)
fn occ(b: u8) -> bool {
    opaque_cube(b) || leafy(b)
}

struct Ctx<'a> {
    p: &'a Pad,
    out: MeshData,
}

/// 面的一個頂點:位置 (格子內)、uv
struct V {
    p: [f32; 3],
    uv: [f32; 2],
}

impl Ctx<'_> {
    /// 在 a 格前面那一面四個角落的 AO(網頁版 cornerAO)
    fn ao(&self, a: [i32; 3], axis: usize) -> [f32; 4] {
        let u = if axis == 0 { [0, 0, 1] } else { [1, 0, 0] };
        let v = if axis == 1 { [0, 0, 1] } else { [0, 1, 0] };
        let o = |du: i32, dv: i32| {
            let c = [a[0] + du * u[0] + dv * v[0], a[1] + du * u[1] + dv * v[1], a[2] + du * u[2] + dv * v[2]];
            occ(self.p.get(c[0], c[1], c[2])) as i32 as f32
        };
        let (s0, s1, s2, s3) = (o(-1, 0), o(1, 0), o(0, -1), o(0, 1));
        let corner = |sa: f32, sb: f32, du: i32, dv: i32| if sa * sb > 0.5 { 0.0 } else { 3.0 - sa - sb - o(du, dv) };
        [corner(s0, s2, -1, -1), corner(s1, s2, 1, -1), corner(s0, s3, -1, 1), corner(s1, s3, 1, 1)]
    }

    /// 火把光和天光:在 q 這一點對周圍八格中心做三線性內插(跟網頁版的 3D 材質一樣)
    fn lights(&self, q: [f32; 3]) -> (f32, f32) {
        let s = [q[0] - 0.5, q[1] - 0.5, q[2] - 0.5];
        let c = [s[0].floor() as i32, s[1].floor() as i32, s[2].floor() as i32];
        let f = [s[0] - c[0] as f32, s[1] - c[1] as f32, s[2] - c[2] as f32];
        let (mut t, mut k) = (0.0, 0.0);
        // 八格都在複本裡(幾乎都是)就直接算編號,不用一格一格查有沒有超出去
        let inside = (Y0..CH - 1).contains(&c[1]) && [c[0], c[2]].iter().all(|v| (-PAD..CW + PAD - 1).contains(v));
        let base = if inside { pidx(c[0], c[1], c[2]) } else { 0 };
        let (row, layer) = (PX as usize, (PX * PX) as usize);
        for dy in 0..2 {
            for dz in 0..2 {
                for dx in 0..2 {
                    let w = (if dx == 1 { f[0] } else { 1.0 - f[0] })
                        * (if dy == 1 { f[1] } else { 1.0 - f[1] })
                        * (if dz == 1 { f[2] } else { 1.0 - f[2] });
                    if w == 0.0 {
                        continue;
                    }
                    if inside {
                        let i = base + dx as usize + dz as usize * row + dy as usize * layer;
                        t += w * self.p.torch[i] as f32;
                        k += w * self.p.sky[i] as f32;
                        continue;
                    }
                    let (x, y, z) = (c[0] + dx, c[1] + dy, c[2] + dz);
                    t += w * self.p.torch_at(x, y, z);
                    k += w * self.p.sky_at(x, y, z);
                }
            }
        }
        (t / 14.0, k / 255.0)
    }

    /// 一面(三或四個頂點,逆時針朝外)。cell:方塊在區塊內的座標。
    /// front:算 AO 用的那一格(面在格子邊上就是前面那格,在格子裡面就是自己)。ao:固定值就不算角落
    #[allow(clippy::too_many_arguments)]
    fn face(&mut self, blend: bool, cell: [i32; 3], vs: &[V], n: [f32; 3], lay: usize, flags: u32, front: [i32; 3], ao: Option<f32>, tree: f32) {
        let axis = if n[0].abs() > 0.99 {
            0
        } else if n[1].abs() > 0.5 {
            1
        } else if n[0].abs() > n[2].abs() {
            0
        } else {
            2
        };
        let corners = if ao.is_none() { self.ao(front, axis) } else { [0.0; 4] };
        let mut cols = [[0f32; 4]; 4];
        for (v, col) in vs.iter().zip(&mut cols) {
            let wp = [cell[0] as f32 + v.p[0], cell[1] as f32 + v.p[1], cell[2] as f32 + v.p[2]];
            let (t, s) = self.lights([wp[0] + n[0] * 0.5, wp[1] + n[1] * 0.5, wp[2] + n[2] * 0.5]);
            let a = ao.unwrap_or_else(|| {
                let fp = [wp[0] - front[0] as f32, wp[1] - front[1] as f32, wp[2] - front[2] as f32];
                let (fu, fv) = match axis {
                    0 => (fp[2], fp[1]),
                    1 => (fp[0], fp[2]),
                    _ => (fp[0], fp[1]),
                };
                let (fu, fv) = (fu.clamp(0.0, 1.0), fv.clamp(0.0, 1.0));
                let m = |a: f32, b: f32, t: f32| a + (b - a) * t;
                0.42 + 0.58 * m(m(corners[0], corners[1], fu), m(corners[2], corners[3], fu), fv) / 3.0
            });
            *col = [t, s, a, flags as f32 / 255.0];
        }
        let buf = if blend {
            &mut self.out.blend
        } else if cell[1] < 0 {
            &mut self.out.deep
        } else {
            &mut self.out.solid
        };
        let base = buf.pos.len() as u32;
        for (v, c) in vs.iter().zip(cols) {
            buf.pos.push([cell[0] as f32 + v.p[0], cell[1] as f32 + v.p[1], cell[2] as f32 + v.p[2]]);
            buf.nrm.push(n);
            buf.uv.push(v.uv);
            buf.uvb.push([lay as f32, tree]);
            buf.col.push(c);
        }
        if vs.len() == 4 {
            // 沿著亮度比較接近的對角線切,角落陰影才不會歪
            let c = &buf.col[base as usize..];
            if (c[0][2] + c[2][2]) >= (c[1][2] + c[3][2]) {
                buf.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            } else {
                buf.idx.extend([base, base + 1, base + 3, base + 1, base + 2, base + 3]);
            }
        } else {
            buf.idx.extend([base, base + 1, base + 2]);
        }
    }
}

/// 網頁版 faceUV:f 是格子內的點;側面的 v 從上面算起
fn face_uv(f: [f32; 3], axis: usize, n: [f32; 3]) -> [f32; 2] {
    match axis {
        0 => [if n[0] > 0.0 { f[2] } else { 1.0 - f[2] }, 1.0 - f[1]],
        1 => [f[0], if n[1] > 0.0 { f[2] } else { 1.0 - f[2] }],
        _ => [if n[2] > 0.0 { 1.0 - f[0] } else { f[0] }, 1.0 - f[1]],
    }
}

const NORMALS: [[f32; 3]; 6] =
    [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
const STEP: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// 盒子的第 d 面四個角(逆時針朝外),座標在格子內
fn box_face(d: usize, lo: [f32; 3], hi: [f32; 3]) -> [[f32; 3]; 4] {
    let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
    match d {
        0 => [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        1 => [[x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [x0, y0, z0]],
        2 => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        3 => [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        4 => [[x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [x0, y0, z1]],
        _ => [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
    }
}
fn face_axis(d: usize) -> usize {
    d / 2
}
/// 第 d 面用方塊的哪一層材質(0 上、1 側、2 下)
fn face_f(d: usize) -> usize {
    match d {
        2 => 0,
        3 => 2,
        _ => 1,
    }
}

fn hash(x: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B9) ^ (z as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65536.0
}

/// 小模型的盒子(1/16 格)
fn model_boxes(b: u8) -> Vec<[u8; 6]> {
    match b {
        TORCH => vec![[7, 0, 7, 9, 9, 9], [5, 9, 5, 11, 14, 11], [4, 14, 4, 12, 15, 12], [7, 15, 7, 9, 16, 9]],
        NAIL => vec![[7, 0, 7, 9, 9, 9], [6, 9, 6, 10, 11, 10]],
        LANTERN => vec![[4, 3, 4, 12, 13, 12], [5, 13, 5, 11, 16, 11], [5, 1, 5, 11, 3, 11]],
        TOURO | TOURO_OFF => vec![[3, 0, 3, 13, 3, 13], [6, 3, 6, 10, 8, 10], [4, 8, 4, 12, 12, 12], [2, 12, 2, 14, 14, 14], [7, 14, 7, 9, 16, 9]],
        // 祠:石頭底座、木頭小屋、朱紅屋頂和屋脊,前面一盞小燈籠
        SHRINE => vec![[2, 0, 2, 14, 3, 14], [4, 3, 4, 12, 10, 11], [7, 3, 12, 9, 6, 14], [1, 10, 2, 15, 12, 14], [3, 12, 4, 13, 14, 12]],
        SPRINK => vec![[6, 0, 6, 10, 9, 10], [4, 9, 4, 12, 12, 12], [7, 12, 7, 9, 14, 9]],
        SPRINK2 => vec![[6, 0, 6, 10, 9, 10], [3, 9, 3, 13, 12, 13], [7, 12, 7, 9, 15, 9]],
        22..=24 => vec![[5, 0, 5, 11, 2, 11], [4, 2, 4, 12, 7, 12], [5, 7, 5, 11, 10, 11]],
        _ if is_chest(b) => {
            let latch = [[15, 7, 7, 16, 11, 9], [7, 7, 15, 9, 11, 16], [0, 7, 7, 1, 11, 9], [7, 7, 0, 9, 11, 1]];
            vec![[1, 0, 1, 15, 14, 15], latch[(b - CHEST0) as usize]]
        }
        _ => vec![],
    }
}

pub fn build(p: &Pad) -> MeshData {
    let mut cx = Ctx { p, out: MeshData::default() };
    // 六面都被整格擋住的(地底下幾乎都是)先跳過,不用一面一面看
    let full: [bool; 256] = std::array::from_fn(|b| opaque_cube(b as u8));
    let (row, layer) = (PX as usize, (PX * PX) as usize);
    for y in Y0..CH {
        for z in 0..CW {
            for x in 0..CW {
                let i = pidx(x, y, z);
                let b = p.b[i];
                if full[b as usize] && y > Y0 && y < CH - 1 {
                    let n = [i - 1, i + 1, i - row, i + row, i - layer, i + layer];
                    if n.iter().all(|&i| full[p.b[i] as usize]) {
                        continue;
                    }
                }
                match draw(b) {
                    Draw::None => {}
                    Draw::Cube | Draw::Holey | Draw::Glass => cube(&mut cx, b, x, y, z),
                    Draw::Liquid => liquid(&mut cx, b, x, y, z),
                    Draw::Shape => shaped(&mut cx, b, x, y, z),
                    Draw::Model => model(&mut cx, b, x, y, z),
                    Draw::Cross => cross(&mut cx, b, x, y, z),
                }
            }
        }
    }
    let mut out = cx.out;
    out.torch = vec![0; crate::world::CHUNK_LEN];
    for y in Y0..CH {
        for z in 0..CW {
            let (to, from) = (Chunk::idx(0, y, z), pidx(0, y, z));
            out.torch[to..to + CW as usize].copy_from_slice(&p.torch[from..from + CW as usize]);
        }
    }
    out
}

fn flags_for(p: &Pad, b: u8, x: i32, y: i32, z: i32) -> u32 {
    let mut f = 0;
    if b == GRASS {
        f |= F_GRASS;
    }
    if b == LEAF {
        f |= F_LEAF;
    }
    let snowy = !matches!(b, GLASS | MAGMA | LAVA) && !(FARM..=FARM_FW).contains(&b);
    if snowy && y >= p.top_at(x, z) {
        f |= F_SNOW;
    }
    if matches!(b, LANTERN | TOURO | SHRINE | EGG3 | TORCH) {
        f |= F_GLOW_A;
    }
    f
}

fn cube(cx: &mut Ctx, b: u8, x: i32, y: i32, z: i32) {
    if b == BAMBOO {
        return bamboo(cx, x, y, z);
    }
    let p = cx.p;
    let blend = draw(b) == Draw::Glass;
    let flags = flags_for(p, b, x, y, z) | if blend { F_GLASS } else { 0 };
    let tree = if b == LEAF { hash(x.div_euclid(4) + p.cp.0 * 4, z.div_euclid(4) + p.cp.1 * 4) } else { 0.0 };
    for d in 0..6 {
        let s = STEP[d];
        let nb = p.get(x + s[0], y + s[1], z + s[2]);
        if opaque_cube(nb) || (blend && nb == b) {
            continue;
        }
        let n = NORMALS[d];
        let axis = face_axis(d);
        let vs = box_face(d, [0.0; 3], [1.0; 3]).map(|q| V { p: q, uv: face_uv(q, axis, n) });
        cx.face(blend, [x, y, z], &vs, n, layer(b, face_f(d)), flags, [x + s[0], y + s[1], z + s[2]], None, tree);
    }
}

/// 竹子:八角柱竹竿,平面離中心 4/16(跟側面貼圖中間 8 欄的竹竿一樣粗)。
/// 每一面取貼圖竹竿中間 4 欄(兩側畫好的暗邊交給打光),
/// 上下切口照八角形畫,貼圖中間的圓剛好蓋住八角形;疊起來的竹子中間不畫切口
fn bamboo(cx: &mut Ctx, x: i32, y: i32, z: i32) {
    use std::f32::consts::FRAC_PI_4;
    let p = cx.p;
    let flags = flags_for(p, BAMBOO, x, y, z);
    let r = 0.25 / (FRAC_PI_4 / 2.0).cos(); // 八角形頂點離中心的距離
    let corner = |k: i32| {
        let a = (k as f32 - 0.5) * FRAC_PI_4;
        [0.5 + r * a.cos(), 0.5 + r * a.sin()]
    };
    let side = layer(BAMBOO, 1);
    for k in 0..8 {
        let (c0, c1) = (corner(k), corner(k + 1));
        let a = k as f32 * FRAC_PI_4;
        let n = [a.cos(), 0.0, a.sin()];
        let (u0, u1) = (6.0 / 16.0, 10.0 / 16.0);
        let vs = [
            V { p: [c0[0], 0.0, c0[1]], uv: [u0, 1.0] },
            V { p: [c0[0], 1.0, c0[1]], uv: [u0, 0.0] },
            V { p: [c1[0], 1.0, c1[1]], uv: [u1, 0.0] },
            V { p: [c1[0], 0.0, c1[1]], uv: [u1, 1.0] },
        ];
        cx.face(false, [x, y, z], &vs, n, side, flags, [x, y, z], Some(0.85), 0.0);
    }
    // 貼圖的圓半徑 6/16,對到八角形的頂點
    let uv = |q: [f32; 2]| [0.5 + (q[0] - 0.5) * 0.375 / r, 0.5 + (q[1] - 0.5) * 0.375 / r];
    for (d, top) in [(2usize, true), (3, false)] {
        let s = STEP[d];
        let nb = p.get(x, y + s[1], z);
        if nb == BAMBOO || opaque_cube(nb) {
            continue;
        }
        let h = if top { 1.0 } else { 0.0 };
        let lay = layer(BAMBOO, face_f(d));
        for k in 0..8 {
            // 上面從上往下看要逆時針:角度由大到小
            let (c0, c1) = if top { (corner(k + 1), corner(k)) } else { (corner(k), corner(k + 1)) };
            let vs = [[0.5, 0.5], c0, c1].map(|q| {
                let mut t = uv(q);
                if !top {
                    t[1] = 1.0 - t[1];
                }
                V { p: [q[0], h, q[1]], uv: t }
            });
            cx.face(false, [x, y, z], &vs, NORMALS[d], lay, flags, [x, y + s[1], z], Some(0.85), 0.0);
        }
    }
}

/// 水面在那一格的多高
pub const WATER_Y: f32 = 0.875;

fn liquid(cx: &mut Ctx, b: u8, x: i32, y: i32, z: i32) {
    let p = cx.p;
    let blend = b == WATER;
    let flags = if b == LAVA { F_LAVA | F_GLOW } else { F_WATER };
    let top = if p.get(x, y + 1, z) == b { 1.0 } else { WATER_Y };
    for d in 0..6 {
        let s = STEP[d];
        let nb = p.get(x + s[0], y + s[1], z + s[2]);
        if nb == b || opaque_cube(nb) {
            continue;
        }
        // 水碰到玻璃之類的就不畫(從水裡看出去由玻璃那面負責)
        if blend && draw(nb) == Draw::Glass {
            continue;
        }
        let n = NORMALS[d];
        let axis = face_axis(d);
        let vs = box_face(d, [0.0; 3], [1.0, top, 1.0]).map(|q| V { p: q, uv: face_uv(q, axis, n) });
        let front = if d == 2 && top < 1.0 { [x, y, z] } else { [x + s[0], y + s[1], z + s[2]] };
        cx.face(blend, [x, y, z], &vs, n, layer(b, face_f(d)), flags, front, None, 0.0);
    }
}

fn shaped(cx: &mut Ctx, b: u8, x: i32, y: i32, z: i32) {
    let p = cx.p;
    let flags = flags_for(p, b, x, y, z);
    let lay = |f: usize| layer(b, f);
    let sh = shape(b);
    if sh == 2 || sh == 3 {
        let (lo, hi) = if sh == 2 { ([0.0, 0.0, 0.0], [1.0, 0.5, 1.0]) } else { ([0.0, 0.5, 0.0], [1.0, 1.0, 1.0]) };
        for d in 0..6 {
            let s = STEP[d];
            // 在格子邊上的面:旁邊是整格就不畫;半磚中間那一面一定畫
            let edge = !((sh == 2 && d == 2) || (sh == 3 && d == 3));
            if edge && opaque_cube(p.get(x + s[0], y + s[1], z + s[2])) {
                continue;
            }
            let n = NORMALS[d];
            let axis = face_axis(d);
            let vs = box_face(d, lo, hi).map(|q| V { p: q, uv: face_uv(q, axis, n) });
            let front = if edge { [x + s[0], y + s[1], z + s[2]] } else { [x, y, z] };
            cx.face(false, [x, y, z], &vs, n, lay(face_f(d)), flags, front, None, 0.0);
        }
        return;
    }
    // ---- 斜坡:表面高度 h(fx, fz),角的地方沿對角線分兩塊 ----
    let h = |fx: f32, fz: f32| slope_top(b, fx, fz);
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let hs: Vec<f32> = corners.iter().map(|c| h(c[0], c[1])).collect();
    let d = slope_dir(b);
    // 兩個平面一樣高的那條對角線(直的斜坡兩條都可以)
    let same = |c: [f32; 2]| (across(d, c[0], c[1]) - across((d + 1) & 3, c[0], c[1])).abs() < 1e-6;
    let split02 = slope_kind(b) == 0 || (same(corners[0]) && same(corners[2]));
    let tris: [[usize; 3]; 2] = if split02 { [[0, 3, 2], [0, 2, 1]] } else { [[0, 3, 1], [1, 3, 2]] };
    for t in tris {
        let ps: Vec<[f32; 3]> = t.iter().map(|&i| [corners[i][0], hs[i], corners[i][1]]).collect();
        let e1 = [ps[1][0] - ps[0][0], ps[1][1] - ps[0][1], ps[1][2] - ps[0][2]];
        let e2 = [ps[2][0] - ps[0][0], ps[2][1] - ps[0][1], ps[2][2] - ps[0][2]];
        let mut n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l < 1e-9 {
            continue;
        }
        n = [n[0] / l, n[1] / l, n[2] / l];
        // 斜面的材質沿著屋頂往下(網頁版:從法線推方向)
        let sd = if n[0].abs() > n[2].abs() {
            if n[0] < 0.0 { 0 } else { 2 }
        } else if n[2] < 0.0 {
            1
        } else {
            3
        };
        let flat = n[1] > 0.99;
        let vs: Vec<V> = ps
            .iter()
            .map(|&q| {
                let uv = if flat {
                    face_uv(q, 1, n)
                } else {
                    match sd {
                        0 => [q[2], 1.0 - q[0]],
                        1 => [1.0 - q[0], 1.0 - q[2]],
                        2 => [1.0 - q[2], q[0]],
                        _ => [q[0], q[2]],
                    }
                };
                V { p: q, uv }
            })
            .collect();
        let f = if n[1] > 0.5 { 0 } else { 1 };
        cx.face(false, [x, y, z], &vs, n, lay(f), flags, [x, y, z], None, 0.0);
    }
    // 四個側面:從底到表面的梯形
    let sides: [(usize, [usize; 2]); 4] = [(0, [1, 2]), (1, [3, 0]), (4, [2, 3]), (5, [0, 1])];
    for (dd, [a, c]) in sides {
        let s = STEP[dd];
        if opaque_cube(p.get(x + s[0], y + s[1], z + s[2])) || (hs[a] <= 0.0 && hs[c] <= 0.0) {
            continue;
        }
        let n = NORMALS[dd];
        let axis = face_axis(dd);
        let (pa, pc) = (corners[a], corners[c]);
        let mut qs = vec![[pa[0], 0.0, pa[1]]];
        if hs[a] > 0.0 {
            qs.push([pa[0], hs[a], pa[1]]);
        }
        if hs[c] > 0.0 {
            qs.push([pc[0], hs[c], pc[1]]);
        }
        qs.push([pc[0], 0.0, pc[1]]);
        // 確定朝外(逆時針):跟 box_face 一樣從底下開始往上
        let vs: Vec<V> = qs.iter().map(|&q| V { p: q, uv: face_uv(q, axis, n) }).collect();
        cx.face(false, [x, y, z], &vs, n, lay(1), flags, [x + s[0], y + s[1], z + s[2]], None, 0.0);
    }
    if !opaque_cube(p.get(x, y - 1, z)) {
        let n = NORMALS[3];
        let vs = box_face(3, [0.0; 3], [1.0; 3]).map(|q| V { p: q, uv: face_uv(q, 1, n) });
        cx.face(false, [x, y, z], &vs, n, lay(2), flags, [x, y - 1, z], None, 0.0);
    }
}

/// 拉門:薄薄一片立在格子中間。材質的橫向從靠牆那邊(0)量到門把那邊(1):開著時門片縮進牆裡,露出來的就是有門把的那一截
fn door(cx: &mut Ctx, b: u8, x: i32, y: i32, z: i32) {
    let p = cx.p;
    let near = |dx: i32, dy: i32, dz: i32| p.get(x + dx, y + dy, z + dz);
    let (lo, hi) = door_box(b, &near);
    let (flip, shut) = (door_flip(b, &near), !door_open(b));
    let run = if door_along_z(b) { 2 } else { 0 };
    let flags = flags_for(p, b, x, y, z);
    let lay = layer(b, 1);
    for d in 0..6 {
        let s = STEP[d];
        let nb = near(s[0], s[1], s[2]);
        let axis = face_axis(d);
        // 上下兩半中間、貼著牆和地板的邊看不到
        if (axis == 1 || (axis == run && shut)) && (opaque_cube(nb) || is_door(nb)) {
            continue;
        }
        let n = NORMALS[d];
        let vs = box_face(d, lo, hi).map(|q| {
            let far = if flip { 1.0 - q[run] } else { q[run] };
            let u = if shut { far } else { far + 1.0 - DOOR_REST };
            let v = 1.0 - q[1];
            // 薄薄的邊:取材質最外圈的木框
            let rim = 0.5 / 16.0;
            let uv = match axis {
                1 => [u, if d == 2 { rim } else { 1.0 - rim }],
                a if a == run => [rim, v],
                _ => [u, v],
            };
            V { p: q, uv }
        });
        cx.face(false, [x, y, z], &vs, n, lay, flags, [x, y, z], Some(1.0), 0.0);
    }
}

/// 被褥:枕頭那半是整張材質;腳那半只有被子,用材質下面那截接兩次
fn bed(cx: &mut Ctx, b: u8, x: i32, y: i32, z: i32) {
    const TOP: f32 = 9.0 / 16.0;
    let p = cx.p;
    let two = bed_dir(b, &|dx, dz| p.get(x + dx, y, z + dz));
    let (head, foot) = (two.unwrap_or(3) as usize, is_bed_foot(b));
    let flags = flags_for(p, b, x, y, z);
    // 往枕頭那邊是第幾面:+x、+z、−x、−z
    let to_head = [0, 4, 1, 5];
    let seam = two.map(|_| to_head[if foot { head } else { (head + 2) & 3 }]);
    for d in (0..6).filter(|&d| Some(d) != seam) {
        let (n, axis, lay) = (NORMALS[d], face_axis(d), layer(b, face_f(d)));
        if axis != 1 {
            // 側面:被子、床單、床架
            let vs = box_face(d, [0.0; 3], [1.0, TOP, 1.0]).map(|q| V { p: q, uv: [face_uv(q, axis, n)[0], TOP - q[1]] });
            cx.face(false, [x, y, z], &vs, n, lay, flags, [x, y, z], Some(0.85), 0.0);
            continue;
        }
        // 上面和底面,從枕頭那頭量起。腳那半分兩片:第 7–14 列、第 8–15 列(前 7 列是枕頭)
        let cuts: &[(f32, f32, f32)] = if foot { &[(0.0, 0.5, 7.0 / 16.0), (0.5, 1.0, 0.0)] } else { &[(0.0, 1.0, 0.0)] };
        for &(a, e, shift) in cuts {
            let (lo, hi) = match head {
                0 => ([1.0 - e, 0.0, 0.0], [1.0 - a, TOP, 1.0]),
                1 => ([0.0, 0.0, 1.0 - e], [1.0, TOP, 1.0 - a]),
                2 => ([a, 0.0, 0.0], [e, TOP, 1.0]),
                _ => ([0.0, 0.0, a], [1.0, TOP, e]),
            };
            let vs = box_face(d, lo, hi).map(|q| {
                let (u, v) = match head {
                    0 => (q[2], 1.0 - q[0]),
                    1 => (1.0 - q[0], 1.0 - q[2]),
                    2 => (1.0 - q[2], q[0]),
                    _ => (q[0], q[2]),
                };
                V { p: q, uv: [u, v + shift] }
            });
            cx.face(false, [x, y, z], &vs, n, lay, flags, [x, y, z], Some(0.85), 0.0);
        }
    }
}

fn model(cx: &mut Ctx, b: u8, x: i32, y: i32, z: i32) {
    if is_door(b) {
        return door(cx, b, x, y, z);
    }
    if is_bed(b) {
        return bed(cx, b, x, y, z);
    }
    let flags = flags_for(cx.p, b, x, y, z);
    let chest = is_chest(b).then(|| b - CHEST0);
    for (bi, bx) in model_boxes(b).iter().enumerate() {
        let lo = [bx[0] as f32 / 16.0, bx[1] as f32 / 16.0, bx[2] as f32 / 16.0];
        let hi = [bx[3] as f32 / 16.0, bx[4] as f32 / 16.0, bx[5] as f32 / 16.0];
        for d in 0..6 {
            let n = NORMALS[d];
            let axis = face_axis(d);
            let vs: Vec<V> = box_face(d, lo, hi)
                .iter()
                .map(|&q| {
                    V { p: q, uv: face_uv(q, axis, n) }
                })
                .collect();
            let mut lay = layer(b, face_f(d));
            // 祠的石頭底座:上面也是石頭(屋頂那層只給屋頂)
            if b == SHRINE && bi == 0 && face_f(d) == 0 {
                lay = layer(STONE, 0);
            }
            if let Some(cd) = chest {
                // 箱子正面(鎖扣那面)用往後兩層的材質
                let fd = [0usize, 4, 1, 5][cd as usize];
                if bi == 0 && d == fd {
                    lay += 2;
                }
            }
            cx.face(false, [x, y, z], &vs, n, lay, flags, [x, y, z], Some(0.85), 0.0);
        }
    }
}

fn cross(cx: &mut Ctx, b: u8, x: i32, y: i32, z: i32) {
    if b >= CROP0 {
        return crop_hash(cx, b, x, y, z);
    }
    if b != TALL && b != SUSUKI {
        return;
    }
    // 芒草有三種樣子(三層),照位置挑一種
    let pick = ((x.wrapping_mul(73_856_093) ^ z.wrapping_mul(19_349_663) ^ y.wrapping_mul(83_492_791)) as u32 % 3) as usize;
    let lay = if b == TALL { TALL_L } else { layer(b, pick) };
    let flags = F_PLANT | F_GRASS;
    let planes = [[[0.0, 0.0], [1.0, 1.0]], [[1.0, 0.0], [0.0, 1.0]]];
    for [a, c] in planes {
        for back in [false, true] {
            let (s, e) = if back { (c, a) } else { (a, c) };
            let dx = e[0] - s[0];
            let dz = e[1] - s[1];
            let n = [dz * std::f32::consts::FRAC_1_SQRT_2, 0.0, -dx * std::f32::consts::FRAC_1_SQRT_2];
            let u0 = if back { 1.0 } else { 0.0 };
            let vs = [
                V { p: [s[0], 0.0, s[1]], uv: [u0, 1.0] },
                V { p: [s[0], 1.0, s[1]], uv: [u0, 0.0] },
                V { p: [e[0], 1.0, e[1]], uv: [1.0 - u0, 0.0] },
                V { p: [e[0], 0.0, e[1]], uv: [1.0 - u0, 1.0] },
            ];
            // 雜草、芒草的 AO:底下暗、上面亮(網頁版 .45 + .55 × 高度),每個頂點另外算
            let base = cx.out.solid.pos.len();
            cx.face(false, [x, y, z], &vs, n, lay, flags, [x, y, z], Some(1.0), 0.0);
            for (i, v) in vs.iter().enumerate() {
                cx.out.solid.col[base + i][2] = 0.45 + 0.55 * v.p[1];
            }
        }
    }
}

/// 作物:四片直立的面排成「#」(x = .25、.75 和 z = .25、.75),兩面都畫。熟的發光作物夜裡會亮
fn crop_hash(cx: &mut Ctx, b: u8, x: i32, y: i32, z: i32) {
    let flags = F_PLANT | if glows(b) { F_GLOW_A } else { 0 };
    let lay = layer(b, 0);
    for q in [0.25f32, 0.75] {
        for along_x in [false, true] {
            for back in [false, true] {
                // along_x:面沿著 x 走(位在 z = q);否則沿著 z 走(位在 x = q)
                let at = |u: f32, h: f32| if along_x { [u, h, q] } else { [q, h, u] };
                let (u0, u1) = if back { (1.0, 0.0) } else { (0.0, 1.0) };
                let n = match (along_x, back) {
                    (true, false) => [0.0, 0.0, 1.0],
                    (true, true) => [0.0, 0.0, -1.0],
                    (false, false) => [-1.0, 0.0, 0.0],
                    (false, true) => [1.0, 0.0, 0.0],
                };
                let vs = [
                    V { p: at(u0, 0.0), uv: [u0, 1.0] },
                    V { p: at(u0, 1.0), uv: [u0, 0.0] },
                    V { p: at(u1, 1.0), uv: [u1, 0.0] },
                    V { p: at(u1, 0.0), uv: [u1, 1.0] },
                ];
                let base = cx.out.solid.pos.len();
                cx.face(false, [x, y, z], &vs, n, lay, flags, [x, y, z], Some(1.0), 0.0);
                for (i, v) in vs.iter().enumerate() {
                    cx.out.solid.col[base + i][2] = 0.45 + 0.55 * v.p[1];
                }
            }
        }
    }
}
