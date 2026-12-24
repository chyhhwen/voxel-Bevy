//! 村子裡不是方塊的擺設:燈籠串、大門的旗子;還有罩住整個村子的結界薄膜。
//! 都照 `square::Square` 算出來,不佔格子、不進存檔、拿不走;客人那邊照房主送的廣場畫,看到的一樣。
//! 每件擺設用一小格一小格的點堆出來(1/16 格),烤成一個網格,走近村子才做。著色器在 assets/shaders/village.wesl。

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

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

#[derive(ShaderType, Clone, Copy, Default, Debug, PartialEq)]
pub struct VillageUniform {
    /// 薄膜的顏色;w 擺設那格火把加的亮度
    tint: Vec4,
    /// 薄膜:村子中間的地面,w 半徑(0 = 這是擺設)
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
        if self.u.dome.w > 0.0 { AlphaMode::Blend } else { AlphaMode::Opaque }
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
fn hash(x: i32, y: i32, z: i32) -> f32 {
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
    pub fn block(&mut self, lo: Vec3, hi: Vec3, px: f32, f: &dyn Fn(Vec3) -> Dot) {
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
    k.block(Vec3::new(x - r, 0.0, z - r), Vec3::new(x + r, h, z + r), PX, &|_| Dot(hex(POLE), false));
    k.block(Vec3::new(x - 0.125, h, z - 0.125), Vec3::new(x + 0.125, h + PX, z + 0.125), PX, &|_| Dot(hex(CAP), false));
}

/// 怎麼動:不動 · 繞著 x 軸輕輕晃(燈籠串)· 繞著自己的柱子飄(旗子)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sway {
    Still,
    Swing,
    Flap,
}

/// 一件擺設:原點在村子座標的哪裡(y 從廣場的地面算)、原點自己再轉多少、怎麼動
pub struct Piece {
    pub at: Vec3,
    pub turn: f32,
    pub sway: Sway,
    pub kit: Kit,
}

/// 一串燈籠:從原點往 +x 拉 len 格,中間垂下來,n 個燈籠
fn string(len: f32, n: usize, paper: u32) -> Kit {
    let mut k = Kit::default();
    let sag = len * 0.06;
    let y = |x: f32| -sag * 4.0 * (x / len) * (1.0 - x / len);
    let at = |i: i32| Vec3::new(len * i as f32 / 16.0, y(len * i as f32 / 16.0), 0.0);
    for i in 0..16 {
        k.rod(at(i), at(i + 1), 0.022, CAP);
    }
    for i in 0..n {
        let x = len * (i as f32 + 0.5) / n as f32;
        lantern(&mut k, Vec3::new(x, y(x), 0.0), paper);
    }
    k
}

/// 直立的長旗:柱子在原點,布往 +x
fn flag(cloth: u32, mark: u32) -> Kit {
    let mut k = Kit::default();
    pole(&mut k, 0.0, 0.0, 3.6);
    k.block(Vec3::new(0.0, 3.4375, -0.03125), Vec3::new(0.75, 3.5, 0.03125), PX, &|_| Dot(hex(POLE), false));
    k.dots(Vec3::new(0.0625, 0.9, -0.03125), PX, [11, 40, 1], &|p| {
        let (x, y) = (p.x - 0.0625 - 5.5 * PX, p.y - 0.9);
        // 上下一條邊,中間三個圓點
        let edge = !(0.16..=2.34).contains(&y);
        let dot = [0.62, 1.25, 1.88].iter().any(|c| x.hypot(y - c) < 0.2);
        Some(Dot(hex(if edge || dot { mark } else { cloth }), false))
    });
    k
}

/// 廣場四個角和大街兩邊掛燈籠串的柱子
const CORNER: f32 = 7.0;
const STREET: f32 = 3.0;
const STRUNG: f32 = 4.75;

/// 這個村子的擺設
pub fn pieces(_sq: &Square) -> Vec<Piece> {
    let (paper, cloth, mark) = (0xe2492f, 0xb8322c, 0xfff1cf);
    let mut out = Vec::new();
    let mut add = |x: f32, y: f32, z: f32, turn: f32, sway: Sway, kit: Kit| out.push(Piece { at: Vec3::new(x, y, z), turn, sway, kit });
    let one = |h: f32| {
        let mut k = Kit::default();
        pole(&mut k, 0.0, 0.0, h);
        k
    };
    let c = CORNER;
    for (x, z) in [(-c, -c), (c, -c), (-c, c), (c, c)] {
        add(x, 0.0, z, 0.0, Sway::Still, one(STRUNG));
    }
    add(-c, STRUNG, -c, 0.0, Sway::Swing, string(2.0 * c, 7, paper));
    add(-c, STRUNG, c, 0.0, Sway::Swing, string(2.0 * c, 7, paper));
    add(-c, STRUNG, c, FRAC_PI_2, Sway::Swing, string(2.0 * c, 7, paper));
    add(c, STRUNG, c, FRAC_PI_2, Sway::Swing, string(2.0 * c, 7, paper));
    for z in [11.0, 14.0, 21.0, 24.0] {
        for x in [-STREET, STREET] {
            add(x, 0.0, z, 0.0, Sway::Still, one(STRUNG));
        }
        add(-STREET, STRUNG, z, 0.0, Sway::Swing, string(2.0 * STREET, 4, paper));
    }
    for z in [27.0, 30.0, 33.0] {
        add(3.5, 0.0, z, 0.0, Sway::Flap, flag(cloth, mark));
        add(-3.5, 0.0, z, TAU / 2.0, Sway::Flap, flag(cloth, mark));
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
    base: Quat,
    ph: f32,
}

#[derive(Resource, Default)]
pub struct Shown {
    /// 做好的村子:照哪個廣場做的、實體
    towns: HashMap<usize, (Square, Vec<Entity>)>,
    /// 一個村子一件一件做,還沒做的
    todo: Vec<(usize, Piece)>,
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
    (world, story, chunks, params): (Res<crate::world::World>, Res<crate::Story>, Res<crate::Chunks>, Res<crate::VoxelParams>),
    me: Single<&crate::Me>,
    mut shown: ResMut<Shown>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<VillageMaterial>>,
    mut all: Query<(&Decor, &mut Transform)>,
) {
    let shown = &mut *shown;
    let p = me.body.pos;
    let far = |x: f32, z: f32| (p[0] - x).hypot(p[2] - z);
    // 收起來:走遠了、換了世界
    shown.towns.retain(|k, (sq, list)| {
        let keep = story.squares.iter().any(|s| s.k == *k && s == sq) && far(sq.x as f32, sq.z as f32) < FAR;
        if !keep {
            list.iter().for_each(|e| commands.entity(*e).despawn());
            shown.todo.retain(|t| t.0 != *k);
        }
        keep
    });
    if let Some(sq) = story.squares.iter().find(|s| !shown.towns.contains_key(&s.k) && far(s.x as f32, s.z as f32) < NEAR) {
        shown.towns.insert(sq.k, (*sq, Vec::new()));
        shown.todo.extend(pieces(sq).into_iter().map(|q| (sq.k, q)));
    }
    // 一幀做兩件
    for _ in 0..2 {
        let Some((k, q)) = shown.todo.pop() else { break };
        let Some((sq, list)) = shown.towns.get_mut(&k) else { continue };
        let rot = facing(sq);
        let at = Vec3::new(sq.x as f32 + 0.5, sq.y as f32, sq.z as f32 + 0.5) + rot * q.at;
        let torch = crate::mobview::torch_add(&chunks, at.x.floor() as i32, (at.y + 1.0).floor() as i32, at.z.floor() as i32);
        let base = rot * Quat::from_rotation_y(q.turn);
        let mat = mats.add(VillageMaterial { sky: params.buf.clone(), u: VillageUniform { tint: Vec4::new(1.0, 1.0, 1.0, torch), dome: Vec4::ZERO } });
        let e = commands.spawn((
            Mesh3d(meshes.add(q.kit.mesh())),
            MeshMaterial3d(mat),
            Transform::from_translation(at).with_rotation(base),
            Decor { sway: q.sway, base, ph: at.x * 0.7 + at.z * 1.3 },
        ));
        list.push(e.id());
    }
    let t = time.elapsed_secs() % 3600.0;
    for (d, mut tf) in &mut all {
        tf.rotation = match d.sway {
            Sway::Still => continue,
            Sway::Swing => d.base * Quat::from_rotation_x((t * 1.1 + d.ph).sin() * 0.09),
            Sway::Flap => d.base * Quat::from_rotation_y((t * 1.7 + d.ph).sin() * 0.12 + (t * 3.9 + d.ph * 2.0).sin() * 0.05),
        };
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
            let u = VillageUniform { tint: Vec4::new(0.55, 0.86, 1.0, 0.0), dome: c.extend(SAFE_R) };
            let mat = mats.add(VillageMaterial { sky: params.buf.clone(), u });
            (c, commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(c), NotShadowCaster, NotShadowReceiver)).id())
        });
    }
}
