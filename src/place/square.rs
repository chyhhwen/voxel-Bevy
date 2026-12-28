//! 村子的版面:中間石板廣場(玩家出生在這裡),一頭是神社,另一頭是大街和鳥居大門,房子圍在旁邊。
//! 整個村子先整成一塊平地,外圍一圈慢慢接回原本的地形。每個村子記一筆 `Square`(存成 squares.txt,也送給客人):
//! 燈籠串、旗子這些不是方塊的擺設(decor.rs)照它畫。以前蓋的村子沒有這一筆。

use crate::block::*;
use crate::build::{self, GARDEN, HALL, HOUSE, Lot, STALL, TOWER};
use crate::style::{Plot, Tree};
use crate::terrain::WATER_LVL;
use crate::world::{CH, World};
use std::collections::HashMap;

/// 一個村子的廣場:中心 (x, z)、站在廣場上的腳的高度 y、大門朝哪邊(轉幾次,0 = +z)、是第幾個村子(sites::village_name)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Square {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub r: u8,
    pub k: usize,
}

impl Square {
    /// 村子自己的座標(x 右、z 往大門)換成世界的 (x, z)
    pub fn at(&self, x: i32, z: i32) -> [i32; 2] {
        match self.r {
            0 => [self.x + x, self.z + z],
            1 => [self.x - z, self.z + x],
            2 => [self.x - x, self.z - z],
            _ => [self.x + z, self.z - x],
        }
    }
    /// 世界的 (x, z) 換成村子自己的座標
    pub fn local(&self, x: i32, z: i32) -> [i32; 2] {
        let (dx, dz) = (x - self.x, z - self.z);
        match self.r {
            0 => [dx, dz],
            1 => [dz, -dx],
            2 => [-dx, -dz],
            _ => [-dz, dx],
        }
    }
    /// 正面中間在村子座標 (x, z)、自己再轉 r 次的一棟
    fn lot(&self, k: usize, x: i32, z: i32, r: u8) -> Lot {
        let [wx, wz] = self.at(x, z);
        Lot { k, x: wx, y: self.y, z: wz, r: (self.r + r) & 3 }
    }
}

/// 準心指著的鎮村之寶(4.5 格內,比方塊近;指著它的台子也算):第幾個廣場
pub fn gem_at(l: &[Square], eye: [f32; 3], look: [f32; 3], block: f32) -> Option<Square> {
    l.iter()
        .find(|q| {
            let [x, z] = q.at(DAIS[0], DAIS[1]);
            let (x, y, z) = (x as f32 + 0.5, q.y as f32, z as f32 + 0.5);
            (x - eye[0]).hypot(z - eye[2]) < 7.0 && crate::pets::ray_box(eye, look, [x - 1.5, y, z - 1.5], [x + 1.5, y + 4.0, z + 1.5]) < 4.5f32.min(block + 0.6)
        })
        .copied()
}
/// 這一格是不是鎮村之寶的台子(挖不掉)
pub fn dais(l: &[Square], c: [i32; 3]) -> bool {
    l.iter().any(|q| {
        let [x, z] = q.local(c[0], c[2]);
        c[1] == q.y && (x - DAIS[0]).abs() <= 1 && (z - DAIS[1]).abs() <= 1
    })
}

/// 腳在這一格 = 踩在寶物的台子上(村民不會站上去)
pub fn on_dais(l: &[Square], c: [i32; 3]) -> bool {
    dais(l, [c[0], c[1] - 1, c[2]])
}

/// squares.txt:一行一個「第幾個村子 x y z 大門朝哪」
pub fn to_text(l: &[Square]) -> String {
    l.iter().map(|s| format!("{} {} {} {} {}\n", s.k, s.x, s.y, s.z, s.r)).collect()
}
pub fn from_text(t: &str) -> Vec<Square> {
    t.lines()
        .filter_map(|l| {
            let v: Vec<i32> = l.split_whitespace().map_while(|x| x.parse().ok()).collect();
            let &[k, x, y, z, r] = v.as_slice() else { return None };
            (k >= 0 && (0..4).contains(&r)).then_some(Square { x, y, z, r: r as u8, k: k as usize })
        })
        .collect()
}

/// 平地是這個長方形(村子座標 x0, z0, x1, z1),四個角是圓的
const FLAT: [i32; 4] = [-23, -35, 25, 31];
const CORNER: f32 = 12.0;
/// 平地外面這麼多格慢慢接回原本的地形
const BLEND: f32 = 14.0;

/// 離平地多遠(在裡面是負的或 0)
fn off(x: i32, z: i32) -> f32 {
    let [x0, z0, x1, z1] = FLAT.map(|v| v as f32);
    let (x, z) = (x as f32, z as f32);
    let dx = (x0 + CORNER - x).max(x - x1 + CORNER);
    let dz = (z0 + CORNER - z).max(z - z1 + CORNER);
    dx.max(0.0).hypot(dz.max(0.0)) + dx.max(dz).min(0.0) - CORNER
}

/// 世界的 (x, z) 在不在整平的那一塊
pub fn level(sq: &Square, x: i32, z: i32) -> bool {
    let [x, z] = sq.local(x, z);
    off(x, z) <= 1.0
}

/// 祭壇(鎮村之寶)在村子座標的哪裡
pub const DAIS: [i32; 2] = [0, -6];
/// 石燈籠
pub const LAMPS: [[i32; 2]; 19] = [
    [-4, 9], [4, 9], [-4, 15], [4, 15], [-4, 19], [4, 19], [-4, 25], [4, 25], [-3, -11], [3, -11], [-10, 1], [10, 1], [-10, -5], [10, -5], [9, 6],
    [-10, -14], [9, -15], [15, 12], [-16, 12],
];
/// 樹:村子座標和高度
pub const TREES: [[i32; 3]; 9] = [[-10, 8, 5], [-9, -11, 4], [9, -11, 5], [-20, 9, 5], [19, 9, 4], [-7, 28, 5], [7, 28, 5], [-21, -10, 4], [22, -11, 5]];
/// 水井中間
const WELL: [i32; 2] = [11, 8];
/// 塔後面那塊地(style::Plot):村子座標 x0, z0, x1, z1
const FIELD: [i32; 4] = [10, -26, 20, -16];
/// 那塊地的中間
pub const MIDDLE: [i32; 2] = [15, -21];

/// 每一欄的地面高度(樹和雜草看穿)和那格是不是水
fn ground(w: &World, x: i32, z: i32) -> (i32, bool) {
    let mut y = CH - 1;
    while y > 0 && {
        let b = w.get(x, y, z);
        trunk(b) || leafy(b) || matches!(b, AIR | TALL | SUSUKI)
    } {
        y -= 1;
    }
    (y, matches!(w.get(x, y, z), WATER | LAVA | ICE))
}

/// 在 (ox, oz) 蓋第 k 個村子(特色照它的名字,見 style.rs):tower 要不要五重塔(不要就是庭園;地太高塔會頂到天,也改成庭園),top 地面鋪什麼,
/// seed 決定箱子裡放什麼。w 要有 (ox, oz) 周圍 build::VILLAGE_R 格的區塊
pub fn build(w: &mut World, ox: i32, oz: i32, k: usize, tower: bool, top: u8, seed: u32) -> (Square, Vec<Lot>) {
    let st = crate::sites::style(seed, k);
    let top = if st.snow { SNOWB } else { top };
    let sq = choose(w, ox, oz, k);
    let level = sq.y - 1;
    let tower = tower && sq.y + build::builds()[TOWER].h < CH - 1;
    terrace(w, &sq, level, top);
    pave(w, &sq);
    // 神社在廣場另一頭,正面朝大門;塔(庭園)和民家的正面都朝廣場或大街
    let mut lots = vec![sq.lot(HALL, 0, -13, 2)];
    lots.push(if tower { sq.lot(TOWER, 13, -2, 3) } else { sq.lot(GARDEN, 15, -2, 3) });
    lots.extend([sq.lot(HOUSE, -13, -2, 1), sq.lot(HOUSE, 8, 17, 3), sq.lot(HOUSE, -8, 17, 1), sq.lot(HOUSE, -13, -20, 1)]);
    // 大街兩邊四個攤位:第幾個攤位的老闆住第幾間民家(folk.rs 靠這個順序)
    lots.extend([sq.lot(STALL, 4, 12, 3), sq.lot(STALL, -4, 12, 1), sq.lot(STALL, 4, 22, 3), sq.lot(STALL, -4, 22, 1)]);
    for l in &lots {
        build::raise(w, l, seed);
    }
    for (x, y, z, b) in build::build_plan(build::TORII, 0, 0, 0, 0).cells {
        put(w, &sq, [x, y, z + 28], b);
    }
    for [x, z] in LAMPS {
        put(w, &sq, [x, 0, z], TOURO);
    }
    well(w, &sq);
    plot(w, &sq, st.plot, st.tree);
    for [x, z, h] in TREES {
        plant(w, &sq, st.tree, x, z, h);
    }
    (sq, lots)
}

/// 村子座標 (x, 從腳的高度往上 y, z) 放一塊。有方向的方塊只有斜坡(鳥居兩頭)
fn put(w: &mut World, sq: &Square, [x, y, z]: [i32; 3], b: u8) {
    let [wx, wz] = sq.at(x, z);
    w.set(wx, sq.y + y, wz, build::turn_block(b, sq.r));
}

/// 地面多高、大門朝哪:高度取附近的中位數,大門朝最不用整地、門外走得出去的那邊
fn choose(w: &World, ox: i32, oz: i32, k: usize) -> Square {
    const R: i32 = 48;
    let n = 2 * R + 1;
    let g: Vec<(i32, bool)> = (0..n * n).map(|i| ground(w, ox - R + i % n, oz - R + i / n)).collect();
    let at = |[x, z]: [i32; 2]| g[((z - oz + R) * n + x - ox + R) as usize];
    let mut hs: Vec<i32> = (0..n * n).filter(|i| (i % n - R).pow(2) + (i / n - R).pow(2) < 27 * 27).map(|i| g[i as usize].0).collect();
    hs.sort_unstable();
    // 民家和神社也要蓋得下
    let level = hs[hs.len() / 2].clamp(WATER_LVL + 1, CH - 16);
    let cost = |sq: &Square| {
        let mut c = 0;
        for z in (FLAT[1]..=FLAT[3]).step_by(2) {
            for x in (FLAT[0]..=FLAT[2]).step_by(2) {
                let (h, wet) = at(sq.at(x, z));
                c += (h - level).abs() + wet as i32 * 8;
            }
        }
        for z in 32..=44 {
            let (h, wet) = at(sq.at(0, z));
            c += (h - level).abs() * 20 + wet as i32 * 400;
        }
        c
    };
    (0..4).map(|r| Square { x: ox, y: level + 1, z: oz, r, k }).min_by_key(cost).unwrap()
}

/// 整成一塊平地,外圍慢慢接回原本的高度(水邊照舊)。外圍的地沒動到的話,那裡的樹整棵留著
fn terrace(w: &mut World, sq: &Square, level: i32, top: u8) {
    // 多看兩格:外面的樹,樹冠會伸進來
    let b = BLEND as i32 + 2;
    let mut cols = Vec::new();
    let mut near: Near = HashMap::new();
    for z in FLAT[1] - b..=FLAT[3] + b {
        for x in FLAT[0] - b..=FLAT[2] + b {
            let d = off(x, z);
            let [wx, wz] = sq.at(x, z);
            let (g, wet) = ground(w, wx, wz);
            let t = (d.max(0.0) / BLEND).clamp(0.0, 1.0);
            let goal = level + ((g - level) as f32 * t * t * (3.0 - 2.0 * t)).round() as i32;
            let tree = w.get(wx, g + 1, wz) == WOOD;
            // 離平地三格以內的樹,樹冠會伸進村子、擋到大門:也砍掉
            if (d <= 1.0 || goal != g || tree && d <= 3.0) && !(wet && d > 0.0) {
                cols.push((wx, wz, g, goal, if d <= 0.0 { top } else { w.get(wx, g, wz) }));
            } else if tree {
                for i in 0..25 {
                    let (dx, dz) = (i % 5 - 2, i / 5 - 2);
                    let far = near.entry((wx + dx, wz + dz)).or_insert(2);
                    *far = dx.abs().max(dz.abs()).min(*far);
                }
            }
        }
    }
    for &(x, z, g, ..) in &cols {
        fell(w, x, g, z, &near);
    }
    for (x, z, g, goal, b) in cols {
        for y in goal + 1..CH {
            let old = w.get(x, y, z);
            if old != AIR && !kept(&near, old, x, z) {
                w.set(x, y, z, AIR);
            }
        }
        // 底下補實:填高的、挖到洞的、原本是水的
        let mut y = goal - 1;
        while y > 0 && (y > g || y >= goal - 3 || matches!(w.get(x, y, z), AIR | WATER)) {
            if y > g || matches!(w.get(x, y, z), AIR | WATER | GRASS | TALL) {
                w.set(x, y, z, DIRT);
            }
            y -= 1;
        }
        w.set(x, goal, z, b);
    }
}

/// 留著的樹旁邊兩格以內的每一欄 → 離樹幹幾格
pub type Near = HashMap<(i32, i32), i32>;
/// 這一欄的這塊葉子是留著的樹的(圓樹冠半徑 1,杉木 2)
fn kept(near: &Near, b: u8, x: i32, z: i32) -> bool {
    leafy(b) && near.get(&(x, z)).is_some_and(|&d| d < 2 || b == SUGI)
}

/// 把長在這一欄(地面 g)的樹砍掉:樹幹和旁邊的樹葉
pub fn fell(w: &mut World, x: i32, g: i32, z: i32, near: &Near) {
    if !trunk(w.get(x, g + 1, z)) {
        return;
    }
    for y in g + 1..CH {
        if trunk(w.get(x, y, z)) {
            w.set(x, y, z, AIR);
        }
        for i in 0..25 {
            let (xx, zz) = (x - 2 + i % 5, z - 2 + i / 5);
            let b = w.get(xx, y, zz);
            if leafy(b) && !kept(near, b, xx, zz) {
                w.set(xx, y, zz, AIR);
            }
        }
    }
}

/// 廣場(圓的,一圈白碎石)、大街、到每一家門口的路、祭壇
fn pave(w: &mut World, sq: &Square) {
    let floor = |w: &mut World, x: i32, z: i32, b: u8| put(w, sq, [x, -1, z], b);
    let mut path = |x0: i32, z0: i32, x1: i32, z1: i32| {
        for z in z0..=z1 {
            for x in x0..=x1 {
                floor(w, x, z, PAVING);
            }
        }
    };
    path(-2, 8, 2, 32);
    path(-1, -13, 1, -8);
    path(-12, -3, -8, -1);
    path(8, -3, 14, -1);
    path(-7, 16, 7, 18);
    path(-12, -21, -11, -3);
    for z in -9..=9i32 {
        for x in -9..=9i32 {
            let r = (x as f32).hypot(z as f32);
            if r <= 9.0 {
                floor(w, x, z, if (4.6..5.6).contains(&r) || r > 8.3 && (x.abs() > 2 || z < 0) && z.abs() > 1 { GRAVEL } else { PAVING });
            }
        }
    }
    let [dx, dz] = DAIS;
    for z in -1..=1 {
        for x in -1..=1 {
            put(w, sq, [dx + x, 0, dz + z], PAVING);
        }
    }
}

fn well(w: &mut World, sq: &Square) {
    let [cx, cz] = WELL;
    for z in -1..=1 {
        for x in -1..=1 {
            let mid = x == 0 && z == 0;
            put(w, sq, [cx + x, -1, cz + z], STONE);
            put(w, sq, [cx + x, 0, cz + z], if mid { WATER } else { STONE });
            put(w, sq, [cx + x, 4, cz + z], if mid { ROOF } else { SLAB_ROOF });
        }
    }
    for x in [-1, 1] {
        for y in 1..=3 {
            put(w, sq, [cx + x, y, cz], TIMBER);
        }
    }
}

/// 塔後面那塊地:每個村子不一樣
fn plot(w: &mut World, sq: &Square, kind: Plot, tree: Tree) {
    let [x0, z0, x1, z1] = FIELD;
    let [mx, mz] = MIDDLE;
    let own = w.get(sq.at(x0, z0)[0], sq.y - 1, sq.at(x0, z0)[1]);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let (dx, dz) = (x - mx, z - mz);
            let edge = dx.abs() == 5 || dz.abs() == 5;
            let r = (dx as f32).hypot(dz as f32);
            let mut set = |y: i32, b: u8| put(w, sq, [x, y, z], b);
            match kind {
                Plot::Crops | Plot::Wheat => {
                    if edge {
                        set(-1, GRAVEL);
                    } else if dx == 0 {
                        set(-2, DIRT);
                        set(-1, WATER);
                    } else {
                        let c = if kind == Plot::Wheat { 0 } else { [0, 1, 5, 12][((z - z0 - 1) / 3).clamp(0, 3) as usize] };
                        set(-1, FARM_W);
                        set(0, crop_id(c, if kind == Plot::Wheat { 3 } else { 2 + ((x * 7 + z * 3) & 1) as u8 }));
                    }
                }
                Plot::Flowers(_) | Plot::Mats(_) => set(-1, if edge { GRAVEL } else { GRASS }),
                Plot::Tea => {
                    set(-1, if dz % 2 == 0 && !edge { GRASS } else { GRAVEL });
                    if dz % 2 == 0 && !edge && dx != 0 {
                        set(0, SUGI); // 四季都綠
                    }
                }
                Plot::Paddy => {
                    set(-2, DIRT);
                    set(-1, if edge || dx == 0 || dz == 0 { DIRT } else { WATER });
                }
                Plot::Cranes | Plot::Reeds | Plot::Spring => {
                    // 圓池子,一圈石頭
                    if r < 4.4 {
                        set(-3, STONE);
                        set(-2, if r < 2.6 { WATER } else { SAND });
                        set(-1, WATER);
                    } else if r < 5.6 {
                        set(-1, if kind == Plot::Spring { PAVING } else { own });
                        if kind == Plot::Spring && r > 4.8 || (dx * 5 + dz * 3).rem_euclid(4) == 0 {
                            set(0, if kind == Plot::Reeds { TALL } else { SLAB_ROOF });
                        }
                    }
                }
                Plot::Canal => {
                    if dx.abs() <= 1 {
                        set(-3, STONE);
                        set(-2, WATER);
                        set(-1, WATER);
                    } else {
                        set(-1, if dx.abs() == 2 { STONE } else if edge { GRAVEL } else { GRASS });
                    }
                    if dx.abs() == 2 && dz == 0 {
                        set(0, STONE);
                        set(1, STONE);
                    }
                }
                Plot::Grove => {}
                Plot::Deck(_) => {
                    if !edge {
                        set(0, if dx.abs() == 4 || dz.abs() == 4 { SLAB_WOOD } else { PLANK });
                    } else if dx.abs() == 5 && dz.abs() == 5 {
                        set(0, TOURO);
                    } else if dz == -5 || dx.abs() == 5 {
                        set(0, SUSUKI);
                    }
                }
                Plot::Dye | Plot::Birds => set(-1, if edge { GRAVEL } else { GRASS }),
                Plot::Lamps => {
                    set(-1, GRAVEL);
                    if dx % 2 == 0 && dz % 3 == 0 && dx != 0 {
                        set(0, TOURO);
                    }
                }
            }
        }
    }
    if kind == Plot::Grove {
        for (i, (dx, dz)) in [(-4, -3), (0, -4), (4, -3), (-2, 1), (3, 1), (-4, 4), (1, 4)].into_iter().enumerate() {
            plant(w, sq, tree, mx + dx, mz + dz, 4 + i as i32 % 3);
        }
    }
}

/// 種一棵(一叢)樹,樹幹大約 h 格高
fn plant(w: &mut World, sq: &Square, kind: Tree, x: i32, z: i32, h: i32) {
    // 只放在空的地方,不蓋掉房子
    let leaf = |w: &mut World, dx: i32, y: i32, dz: i32, b: u8| {
        let [wx, wz] = sq.at(x + dx, z + dz);
        if w.get(wx, sq.y + y, wz) == AIR {
            w.set(wx, sq.y + y, wz, b);
        }
    };
    match kind {
        Tree::Round(b) => {
            for y in 0..h {
                put(w, sq, [x, y, z], WOOD);
            }
            // 花樹的樹冠比一般的大
            let big = if b == LEAF { 6 } else { 9 };
            for dy in -2..=2i32 {
                for dz in -3..=3i32 {
                    for dx in -3..=3i32 {
                        let d = dx * dx + dz * dz + dy * dy * 2 + (dy < 0) as i32 * 2;
                        if d <= big {
                            leaf(w, dx, h + dy, dz, b);
                        }
                    }
                }
            }
        }
        Tree::Bamboo => {
            for (i, (dx, dz)) in [(0, 0), (1, 1), (-1, 1), (1, -1), (-1, 0)].into_iter().enumerate() {
                let top = h + 1 + [3, 1, 2, 0, 1][i];
                for y in 0..top {
                    leaf(w, dx, y, dz, BAMBOO);
                }
                for (ax, az) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    leaf(w, dx + ax, top - 1 - (i as i32 & 1), dz + az, LEAF);
                }
                leaf(w, dx, top, dz, LEAF);
            }
        }
        Tree::Cedar => {
            let top = h + 4;
            for y in 0..top {
                put(w, sq, [x, y, z], WOOD);
            }
            for y in 2..=top {
                let r = ((top - y) as f32 * 0.45 + ((top - y) % 2) as f32 * 0.8).min(2.6);
                for dz in -2..=2i32 {
                    for dx in -2..=2i32 {
                        if (dx as f32).hypot(dz as f32) <= r {
                            leaf(w, dx, y, dz, SUGI);
                        }
                    }
                }
            }
        }
        Tree::Pine => {
            // 往廣場那邊歪
            let lean = if x > 0 { -1 } else { 1 };
            for y in 0..h {
                put(w, sq, [x + if y >= h / 2 { lean } else { 0 }, y, z], WOOD);
            }
            for (cx, cy, r) in [(lean, h, 2.3f32), (lean * 2, h - 2, 1.6), (-lean, h - 1, 1.6)] {
                for dz in -2..=2i32 {
                    for dx in -2..=2i32 {
                        if (dx as f32).hypot(dz as f32) <= r {
                            leaf(w, cx + dx, cy, dz, SUGI);
                        }
                    }
                }
            }
            leaf(w, lean, h + 1, 0, SUGI);
        }
    }
}
