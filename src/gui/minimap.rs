//! 右上角的圓形小地圖(外面一圈黃銅羅盤,標 N E S W):你身邊 64 × 64 格,北邊朝上,一格 3 個像素。按 M 打開的大地圖在 atlas.rs。
//! 地面顏色是那一格最上面方塊的材質平均色(草和葉子照季節、水越深越暗、耕地和作物看得出來),高的地方亮一點。
//! 地面走一格只算新露出來的那一排,其他的每一幀輪流重算幾排(半秒一輪,看得到改過的地方);怪物(Boss 大一點、金色)、村民(❗ 黃、✓ 綠)、地城入口(紫)、看過的藏寶圖(紅叉叉)和自己插的旗子(太遠就畫在羅盤上)、你的寵物(白)、村子的安全區(淡黃虛線)和你
//! 每 0.1 秒畫上去。照網頁版 drawMini / mapColour / mapNpcs 移過來。

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::block::*;
use crate::terrain::WATER_LVL;
use crate::textures::{TEX, layer};
use crate::ui::Inv;
use crate::village::{NPCS, Now};
use crate::world::{CH, Chunk, OUTSIDE, World, Y0, split};
use crate::Me;

/// 一格幾個像素、一邊幾格
pub const PX: usize = 3;
pub const SIZE: usize = 64;
const MAP_GRASS: [[u8; 3]; 4] = [[109, 187, 74], [90, 168, 60], [184, 164, 68], [223, 230, 234]];

#[derive(Component)]
pub struct MiniNode;

#[derive(Resource)]
pub struct Mini {
    img: Handle<Image>,
    ground: Ground,
    dots_t: f32,
}

impl Mini {
    /// 每種方塊的平均色
    pub fn cols(&self) -> &[[u8; 3]] {
        &self.ground.cols
    }
}

/// 地面:一格一個顏色
pub struct Ground {
    /// 每種方塊上面那一面的平均色
    cols: Vec<[u8; 3]>,
    /// n × n 格,從北到南一排一排
    pub px: Vec<[u8; 3]>,
    /// 從哪一格開始、一邊幾格
    at: (i32, i32, usize),
    /// 輪到重算第幾排
    row: usize,
}

impl Ground {
    pub fn new(cols: Vec<[u8; 3]>) -> Ground {
        Ground { cols, px: Vec::new(), at: (0, 0, 0), row: 0 }
    }

    /// 換成從 (x0, z0) 開始的 n × n 格,回傳有沒有動。走路時重疊的搬過來,只算新露出來的;
    /// 其他的每一幀輪流重算幾排,半秒一輪(看得到改過的地方)
    pub fn follow(&mut self, world: &World, sea: usize, at: (i32, i32, usize), dt: f32) -> bool {
        let (x0, z0, n) = at;
        let moved = self.at != at;
        if moved {
            let (ox, oz, on) = std::mem::replace(&mut self.at, at);
            let old = std::mem::take(&mut self.px);
            // 放大縮小(n 變了)就整張重算
            let kept = |x: i32, z: i32| {
                let (i, j) = (x - ox, z - oz);
                (on == n && i >= 0 && j >= 0 && i < n as i32 && j < n as i32).then(|| old[j as usize * n + i as usize])
            };
            let cell = |k: usize| {
                let (x, z) = (x0 + (k % n) as i32, z0 + (k / n) as i32);
                kept(x, z).unwrap_or_else(|| colour(world, sea, &self.cols, x, z))
            };
            self.px = (0..n * n).map(cell).collect();
        }
        for _ in 0..((n as f32 * dt / 0.5).ceil() as usize).min(n) {
            self.row = (self.row + 1) % n;
            for k in 0..n {
                self.px[self.row * n + k] = colour(world, sea, &self.cols, x0 + k as i32, z0 + self.row as i32);
            }
        }
        moved
    }
}

/// 每種方塊的平均色(從材質算)
fn colours(pix: &[u8]) -> Vec<[u8; 3]> {
    (0..=255u8)
        .map(|b| {
            let l = layer(b, 0);
            let base = l * TEX * TEX * 4;
            let (mut s, mut n) = ([0u32; 3], 0u32);
            for k in 0..TEX * TEX {
                let p = &pix.get(base + k * 4..base + k * 4 + 4).unwrap_or(&[0, 0, 0, 0]);
                if p[3] > 128 {
                    for c in 0..3 {
                        s[c] += p[c] as u32;
                    }
                    n += 1;
                }
            }
            if n == 0 { [51, 51, 51] } else { s.map(|v| (v / n) as u8) }
        })
        .collect()
}

pub fn image(w: usize, h: usize) -> Image {
    let mut img = Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0; w * h * 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::nearest();
    img
}

pub fn setup(commands: &mut Commands, images: &mut Assets<Image>, pix: &[u8]) {
    let img = images.add(image(SIZE * PX, SIZE * PX));
    commands.spawn((
        ImageNode::new(img.clone()),
        Node {
            position_type: PositionType::Absolute,
            right: px(10),
            top: px(10),
            width: px(SIZE * PX),
            height: px(SIZE * PX),
            ..default()
        },
        MiniNode,
    ));
    commands.insert_resource(Mini { img, ground: Ground::new(colours(pix)), dots_t: 0.0 });
}

/// 一格最上面的方塊(玻璃看穿過去)
fn column_top(at: impl Fn(i32) -> u8) -> (i32, u8) {
    (Y0..CH).rev().map(|y| (y, at(y))).find(|&(_, b)| !matches!(b, AIR | TORCH | NAIL | GLASS)).unwrap_or((Y0, AIR))
}

/// 地圖上一格的顏色。整直排都在同一個區塊,所以區塊只查一次:往下每看一格都問世界「這是哪個區塊」的話,
/// 一張地圖要 5 毫秒,走路時每跨一格就掉一格畫面
pub fn colour(world: &World, sea: usize, cols: &[[u8; 3]], x: i32, z: i32) -> [u8; 3] {
    let (cp, lx, lz) = split(x, z);
    let Some(chunk) = world.chunks.get(&cp) else { return [26, 20, 16] };
    let at = |y: i32| if y < Y0 { OUTSIDE } else { chunk.blocks[Chunk::idx(lx, y, lz)] };
    let (y, b) = column_top(at);
    let (c, relief) = if b >= CROP0 || is_farm(b) {
        let under = if b >= CROP0 { at(y - 1) } else { b };
        let wet = under == FARM_W || under == FARM_FW;
        let soil = if wet { [74, 50, 32] } else { [122, 86, 54] };
        if b >= CROP0 && stage_of(b) == 3 { (cols[b as usize], false) } else { (soil, false) }
    } else if b == WATER {
        let mut d = 0;
        while d < 8 && y - d > 0 && at(y - d - 1) == WATER {
            d += 1;
        }
        ([58 - d as u8 * 4, 120 - d as u8 * 7, 216 - d as u8 * 8], false)
    } else if b == LAVA {
        ([255, 112, 32], false)
    } else if b == GRASS || b == TALL {
        (MAP_GRASS[sea], true)
    } else if b == SUGI {
        (if sea == 3 { [196, 210, 212] } else { [34, 82, 52] }, true)
    } else if b == BAMBOO {
        ([118, 168, 72], true)
    } else if b == LEAF {
        (
            match sea {
                2 => [200, 112, 42],
                3 => [200, 214, 214],
                _ => [47, 110, 42],
            },
            true,
        )
    } else {
        (cols[b as usize], true)
    };
    if !relief {
        return c;
    }
    let k = (0.92 + (y - WATER_LVL) as f32 * 0.012).clamp(0.72, 1.25);
    c.map(|v| (v as f32 * k).min(255.0) as u8)
}

/// 畫記號的地方(小地圖和大地圖共用):一張 w × h 的圖,座標是像素
pub struct Canvas<'a> {
    pub px: &'a mut [u8],
    pub w: usize,
    pub h: usize,
}

/// 旗子:# 旗面、| 桿子、. 黑邊。桿子底下是那個地方
const FLAG: [&[u8]; 14] = [b"...........", b".|########.", b".|#######. ", b".|######.  ", b".|#######. ", b".|########.", b".|.........", b".|.        ", b".|.        ", b".|.        ", b".|.        ", b".|.        ", b".|.        ", b"...        "];
/// 鳥居:祠
const TORII: [&[u8]; 9] = [b"#########", b"#########", b" ##   ## ", b"#########", b" ##   ## ", b" ##   ## ", b" ##   ## ", b" ##   ## ", b" ##   ## "];

impl Canvas<'_> {
    fn put(&mut self, x: f32, y: f32, c: [u8; 3]) {
        if x >= 0.0 && y >= 0.0 && (x as usize) < self.w && (y as usize) < self.h {
            let o = (y as usize * self.w + x as usize) * 4;
            self.px[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    fn disc(&mut self, at: Vec2, r: f32, c: [u8; 3], ring: Option<[u8; 3]>) {
        let rr = r + if ring.is_some() { 1.5 } else { 0.0 };
        for dy in -(rr.ceil() as i32)..=rr.ceil() as i32 {
            for dx in -(rr.ceil() as i32)..=rr.ceil() as i32 {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                if d <= r {
                    self.put(at.x + dx as f32, at.y + dy as f32, c);
                } else if let Some(k) = ring
                    && d <= rr
                {
                    self.put(at.x + dx as f32, at.y + dy as f32, k);
                }
            }
        }
    }
    /// 有邊的方塊
    fn square(&mut self, at: Vec2, r: i32, c: [u8; 3], edge: [u8; 3]) {
        for dy in -r..=r {
            for dx in -r..=r {
                self.put(at.x + dx as f32, at.y + dy as f32, if dx.abs() == r || dy.abs() == r { edge } else { c });
            }
        }
    }
    /// 地城入口:紫框
    pub fn dungeon(&mut self, at: Vec2) {
        self.square(at, 4, [20, 18, 28], [185, 140, 255]);
    }
    /// 外面的村子:朱紅的小方塊
    pub fn village(&mut self, at: Vec2) {
        self.square(at, 3, [215, 80, 50], [60, 30, 20]);
    }
    /// Boss 祭壇:紅色的菱形,金邊
    pub fn arena(&mut self, at: Vec2) {
        for dy in -6i32..=6 {
            for dx in -6i32..=6 {
                let d = dx.abs() + dy.abs();
                if d <= 6 {
                    self.put(at.x + dx as f32, at.y + dy as f32, if d >= 5 { [255, 210, 90] } else { [200, 40, 40] });
                }
            }
        }
    }
    /// 藏寶圖:紅色的叉叉,白邊
    pub fn cross(&mut self, at: Vec2) {
        for white in [true, false] {
            for i in -5i32..=5 {
                for (a, b) in [(i, i), (i, -i)] {
                    let r = if white { 2i32 } else { 1 };
                    for oy in -r..=r {
                        for ox in -r..=r {
                            if ox.abs() + oy.abs() <= r {
                                self.put(at.x + (a + ox) as f32, at.y + (b + oy) as f32, if white { [255, 250, 240] } else { [214, 30, 24] });
                            }
                        }
                    }
                }
            }
        }
    }
    /// 自己插的旗子;on:選著的,白邊
    pub fn flag(&mut self, at: Vec2, col: [u8; 3], on: bool) {
        for (j, row) in FLAG.iter().enumerate() {
            for (i, b) in row.iter().enumerate() {
                let c = match b {
                    b'#' => col,
                    b'|' => if on { [20, 18, 28] } else { [250, 246, 236] },
                    b'.' => if on { [255, 255, 255] } else { [20, 18, 28] },
                    _ => continue,
                };
                self.put(at.x + i as f32 - 1.0, at.y + j as f32 - 12.0, c);
            }
        }
    }
    /// 祠:朱紅的小鳥居,白邊;on:選著的,金邊
    pub fn shrine(&mut self, at: Vec2, on: bool) {
        let edge = if on { [255, 215, 60] } else { [255, 250, 240] };
        for back in [true, false] {
            for (j, row) in TORII.iter().enumerate() {
                for (i, _) in row.iter().enumerate().filter(|x| *x.1 == b'#') {
                    let (x, y) = (at.x + i as f32 - 4.0, at.y + j as f32 - 4.0);
                    if back {
                        for (ox, oy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                            self.put(x + ox, y + oy, edge);
                        }
                    } else {
                        self.put(x, y, [214, 60, 36]);
                    }
                }
            }
        }
    }
    /// 你:朝看的方向的箭頭(網頁版 a = 0 朝 +z)
    pub fn arrow(&mut self, at: Vec2, yaw: f32) {
        let a = yaw + std::f32::consts::PI;
        let (fx, fz) = (a.sin(), a.cos());
        let (cx, cy) = (at.x, at.y);
        let r = 7.0;
        let tip = (cx + fx * r, cy + fz * r);
        let (lx, ly) = (cx - fx * r * 0.6 - fz * r * 0.7, cy - fz * r * 0.6 + fx * r * 0.7);
        let (rx, ry) = (cx - fx * r * 0.6 + fz * r * 0.7, cy - fz * r * 0.6 - fx * r * 0.7);
        let inside = |x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32, ccx: f32, ccy: f32| {
            let s = |px: f32, py: f32, qx: f32, qy: f32| (x - qx) * (py - qy) - (px - qx) * (y - qy);
            let (d1, d2, d3) = (s(ax, ay, bx, by), s(bx, by, ccx, ccy), s(ccx, ccy, ax, ay));
            !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
        };
        for dy in -9..=9 {
            for dx in -9..=9 {
                let (x, y) = (cx + dx as f32 + 0.5, cy + dy as f32 + 0.5);
                let a1 = inside(x, y, tip.0, tip.1, lx, ly, cx, cy) || inside(x, y, tip.0, tip.1, cx, cy, rx, ry);
                if a1 {
                    self.put(x, y, [255, 255, 255]);
                } else {
                    let near = (-1..=1).any(|oy| (-1..=1).any(|ox| inside(x + ox as f32 * 1.5, y + oy as f32 * 1.5, tip.0, tip.1, lx, ly, cx, cy) || inside(x + ox as f32 * 1.5, y + oy as f32 * 1.5, tip.0, tip.1, cx, cy, rx, ry)));
                    if near {
                        self.put(x, y, [0, 0, 0]);
                    }
                }
            }
        }
    }
}

pub fn draw(time: Res<Time>, world: Res<World>, clock: Res<crate::Clock>, mobs: Query<&crate::mobs::Mob>, farm: Res<crate::farm::Farm>, pets: crate::pets::PetsRef, (story, terrain, atlas): (Res<crate::Story>, Res<crate::Terrain>, Res<crate::atlas::Atlas>), (npcs, folks): (crate::people::Folk, Res<crate::folk::Folks>), prog: Res<crate::prog::Prog>, quests: Res<crate::village::Quests>, inv: Res<Inv>, me: Single<&Me>, mut mini: ResMut<Mini>, mut images: ResMut<Assets<Image>>, mut node: Single<&mut Node, With<MiniNode>>) {
    // 面板開著時收起來(很寬的頁面,旁邊那排圓形按鈕會蓋到小地圖)
    let show = if inv.open { Display::None } else { Display::Flex };
    if node.display != show {
        node.display = show;
    }
    let dt = time.delta_secs();
    let n = SIZE;
    let p = me.body.pos;
    let (x0, z0) = (p[0].floor() as i32 - n as i32 / 2, p[2].floor() as i32 - n as i32 / 2);
    mini.dots_t -= dt;
    if mini.ground.follow(&world, clock.season(), (x0, z0, n), dt) {
        mini.dots_t = 0.0;
    }
    if mini.dots_t > 0.0 {
        return;
    }
    mini.dots_t = 0.1;
    let w = n * PX;
    let Some(mut img) = images.get_mut(&mini.img) else { return };
    let Some(data) = img.data.as_mut() else { return };
    for (k, c) in mini.ground.px.iter().enumerate() {
        let (cx, cz) = (k % n, k / n);
        for r in 0..PX {
            for q in 0..PX {
                let o = ((cz * PX + r) * w + cx * PX + q) * 4;
                data[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }
    let mut cv = Canvas { px: data, w, h: w };
    let dot = |x: f32, z: f32| Vec2::new((x - x0 as f32) * PX as f32, (z - z0 as f32) * PX as f32);
    let mid = |x: i32, z: i32| dot(x as f32 + 0.5, z as f32 + 0.5);
    for d in &story.dungeons {
        cv.dungeon(mid(d.e[0], d.e[2]));
    }
    // 村子的安全區:淡黃色的虛線,怪物進不來
    for c in &world.safe {
        for k in 0..150 {
            let a = k as f32 / 150.0 * std::f32::consts::TAU;
            let q = dot(c[0] + a.cos() * crate::mobs::SAFE_R, c[1] + a.sin() * crate::mobs::SAFE_R);
            for (dx, dz) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                cv.put(q.x + dx, q.y + dz, [255, 236, 150]);
            }
        }
    }
    for v in &story.villages {
        cv.village(mid(v[0], v[2]));
    }
    for a in &story.arenas {
        cv.arena(mid(a.a[0], a.a[2]));
    }
    for pt in pets.view().mine() {
        cv.disc(dot(pt.x, pt.z), 2.0, [255, 255, 255], None);
    }
    for m in &mobs {
        let boss = m.kind().boss.is_some();
        cv.disc(dot(m.x, m.z), if boss { 5.0 } else { 3.0 }, if boss { [255, 194, 58] } else { [255, 90, 60] }, boss.then_some([0, 0, 0]));
    }
    let (found, tk) = crate::people::now(&farm, &pets.st);
    let now = Now { day: clock.day, found: &found, peace: story.peace, reg: prog.reg, tamed_kinds: tk };
    let count = |id| inv.bag.count(id);
    let ring = |m: char| match m {
        '✓' => [95, 208, 104],
        '!' => [255, 194, 58],
        _ => [255, 255, 255],
    };
    // 村子裡的住戶:小一點的圓點
    let seed = terrain.0.seed;
    for d in &folks.list {
        let Some(q) = crate::folk::who(seed, &story.homes, d.id) else { continue };
        let m = if inv.creative { ' ' } else { crate::folk::mark(&quests, &q, d.id, seed, clock.day, &found, &count) };
        cv.disc(dot(d.p[0], d.p[2]), 1.5, [20, 18, 28], Some(ring(m)));
    }
    for (i, s) in crate::people::spots(&story, &npcs).iter().enumerate().take(NPCS.len()) {
        let m = if inv.creative { ' ' } else { quests.mark(i, &now, &count) };
        cv.disc(dot(s.x, s.z), 3.5, [20, 18, 28], Some(ring(m)));
    }
    cv.arrow(dot(p[0], p[2]), me.yaw);
    compass(cv.px, w);
    // 看過的藏寶圖和自己插的旗子:太遠就畫在羅盤那一圈上,指出方向
    let c = Vec2::splat(w as f32 / 2.0);
    let edge = |x: i32, z: i32| c + ((Vec2::new(x as f32 + 0.5 - p[0], z as f32 + 0.5 - p[2])) * PX as f32).clamp_length_max(c.x - RING / 2.0);
    for [x, z] in crate::treasure::marks(&inv, p) {
        cv.cross(edge(x, z));
    }
    for m in &atlas.marks {
        cv.flag(edge(m.x, m.z), crate::marks::COLS[m.c], false);
    }
}

/// 羅盤那一圈多寬(像素)
const RING: f32 = 18.0;
/// 圓形外框:圓外透明,外面一圈黃銅羅盤(左上亮、右下暗,16 個刻度),四個方位字
fn compass(data: &mut [u8], w: usize) {
    let c = w as f32 / 2.0;
    let r = c - RING;
    for y in 0..w {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d = (dx * dx + dy * dy).sqrt();
            let o = (y * w + x) * 4;
            if d <= r - 1.5 {
                continue;
            }
            let px = if d > c - 0.5 {
                [0, 0, 0, 0]
            } else if d > c - 2.0 || d <= r {
                [52, 36, 18, 255]
            } else {
                // 光從左上來
                let lit = (-(dx + dy) / (d * std::f32::consts::SQRT_2) + 1.0) * 0.5;
                let band = 1.0 - ((d - (r + c) / 2.0).abs() / (RING / 2.0)).powi(2) * 0.35;
                let k = (0.62 + 0.5 * lit) * band;
                let mut col = [196.0 * k, 150.0 * k, 70.0 * k];
                // 刻度:每 22.5 度一條,靠內圈
                let ang = dy.atan2(dx).rem_euclid(std::f32::consts::TAU);
                let step = std::f32::consts::TAU / 16.0;
                let off = ((ang / step).round() * step - ang).abs() * d;
                let major = ((ang / step).round() as i32).rem_euclid(4) == 0;
                if !major && off < 0.8 && d < r + 6.0 {
                    col = [92.0, 64.0, 28.0];
                }
                [col[0].min(255.0) as u8, col[1].min(255.0) as u8, col[2].min(255.0) as u8, 255]
            };
            data[o..o + 4].copy_from_slice(&px);
        }
    }
    const N: [u8; 7] = [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001];
    const E: [u8; 7] = [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111];
    const S: [u8; 7] = [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110];
    const W: [u8; 7] = [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001];
    let m = c - RING / 2.0;
    for (g, (ox, oy), col) in [(N, (0.0, -m), [190u8, 36, 28]), (E, (m, 0.0), [58, 38, 16]), (S, (0.0, m), [58, 38, 16]), (W, (-m, 0.0), [58, 38, 16])] {
        let (x0, y0) = ((c + ox - 5.0).round() as i32, (c + oy - 7.0).round() as i32);
        for (row, bits) in g.iter().enumerate() {
            for col_i in 0..5 {
                if bits >> (4 - col_i) & 1 == 0 {
                    continue;
                }
                for (sx, sy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (x, y) = (x0 + col_i * 2 + sx, y0 + row as i32 * 2 + sy);
                    if (0..w as i32).contains(&x) && (0..w as i32).contains(&y) {
                        let o = (y as usize * w + x as usize) * 4;
                        data[o..o + 4].copy_from_slice(&[col[0], col[1], col[2], 255]);
                    }
                }
            }
        }
    }
}
