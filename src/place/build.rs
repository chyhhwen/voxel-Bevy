//! 日式建築:藍圖對著地面右鍵就蓋一棟,照網頁版 BUILDS / buildPlan / checkPlan / applyPlan 移過來。
//! 每棟在自己的座標裡畫:x 是正面左到右(0..w-1),z 往後(0..d-1,正面朝 −z),y 從地面往上
//! (y = 0 是地面上第一層,y = −1 是地面本身)。斜坡跟著整棟轉。

use crate::block::*;
use crate::farm::{DISH0, SEED0};
use crate::items::{self, Id, Slot};
use crate::physics::{PH, PW, RayHit};
use crate::world::{CH, World};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub struct Build {
    pub w: i32,
    pub d: i32,
    pub h: i32,
    /// (x, y, z, 方塊),同一格後放的算
    pub cells: Vec<(i32, i32, i32, u8)>,
    pub y0: i32,
}

type Put<'a> = dyn FnMut(i32, i32, i32, u8) + 'a;

fn bfill(put: &mut Put, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, b: u8) {
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                put(x, y, z, b);
            }
        }
    }
}
/// 長方形的一圈
fn bring(put: &mut Put, x0: i32, z0: i32, x1: i32, z1: i32, y: i32, b: u8) {
    for x in x0..=x1 {
        put(x, y, z0, b);
        put(x, y, z1, b);
    }
    for z in z0 + 1..z1 {
        put(x0, y, z, b);
        put(x1, y, z, b);
    }
}
/// 正面(沿著 x 的牆)上的一扇拉門,關著;(x, y, z) 是下半
fn door(put: &mut Put, x: i32, y: i32, z: i32) {
    put(x, y, z, door_id(false, false, false));
    put(x, y + 1, z, door_id(false, false, true));
}
/// 從屋簷往內第 e 格的高度
fn pitch(list: &[f32], e: i32) -> f32 {
    (0..e).map(|k| list[(k as usize).min(list.len() - 1)]).sum()
}
/// 四個角的高度(半格為單位)→ 那塊斜坡
fn pieces() -> &'static HashMap<[i32; 4], u8> {
    static P: OnceLock<HashMap<[i32; 4], u8>> = OnceLock::new();
    P.get_or_init(|| {
        let mut m = HashMap::new();
        m.insert([1, 1, 1, 1], SLAB_ROOF);
        for b in SLOPE0..SLOPE_END {
            let c = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(x, z)| (slope_top(b, x, z) * 2.0).round() as i32);
            m.insert(c, b);
        }
        m
    })
}
/// 屋頂:角 (x0, z0)..(x1, z1),每個角的表面高度 y0 + h(x, z)(半格),每一柱放四角對得上的斜坡;
/// 平的那柱(屋脊)放 ridge。keep 可以跳過一些柱子
fn roof_over(put: &mut Put, x0: i32, z0: i32, x1: i32, z1: i32, y0: i32, h: &dyn Fn(i32, i32) -> f32, ridge: u8, keep: Option<&dyn Fn(i32, i32) -> bool>) {
    for z in z0..z1 {
        for x in x0..x1 {
            if let Some(k) = keep
                && !k(x, z)
            {
                continue;
            }
            let c = [h(x, z), h(x + 1, z), h(x, z + 1), h(x + 1, z + 1)];
            let y = (c.iter().cloned().fold(f32::INFINITY, f32::min) + 1e-6).floor();
            let key = c.map(|v| ((v - y) * 2.0).round() as i32);
            if let Some(&b) = pieces().get(&key) {
                put(x, y0 + y as i32, z, b);
            } else if key == [0, 0, 0, 0] && ridge != 0 {
                put(x, y0 + y as i32, z, ridge);
            }
        }
    }
}
/// 鳥居,九格寬:石頭上的朱紅柱子,黑色的笠木兩端翹起來
fn torii(put: &mut Put, ox: i32, oz: i32) {
    for x in [ox + 2, ox + 6] {
        put(x, 0, oz, PAVING);
        bfill(put, x, 1, oz, x, 5, oz, LACQUER);
    }
    bfill(put, ox + 1, 4, oz, ox + 7, 4, oz, LACQUER);
    put(ox + 4, 5, oz, CEDAR);
    bfill(put, ox + 1, 6, oz, ox + 7, 6, oz, LACQUER);
    bfill(put, ox, 7, oz, ox + 8, 7, oz, CEDAR);
    put(ox, 8, oz, slope_id(0, 0, 2));
    put(ox + 8, 8, oz, slope_id(0, 0, 0));
}

fn garden(put: &mut Put) {
    for z in 0..7 {
        for x in 0..9 {
            put(x, -1, z, if x == 0 || z == 0 || x == 8 || z == 6 { PAVING } else { GRAVEL });
        }
    }
    for (x, z) in [(5, 3), (6, 3), (5, 4), (6, 4), (7, 4)] {
        put(x, -1, z, GRASS);
    }
    for (x, y, z) in [(6, 0, 3), (6, 1, 3), (5, 0, 4), (2, 0, 2), (3, 0, 3)] {
        put(x, y, z, STONE);
    }
    put(1, 0, 5, TOURO);
    put(7, 0, 5, WOOD);
    put(7, 1, 5, WOOD);
    for (x, y, z) in [(6, 2, 5), (7, 2, 5), (7, 2, 4), (6, 2, 4), (7, 3, 5), (7, 2, 6), (6, 3, 4)] {
        put(x, y, z, LEAF);
    }
}

fn hip(x0: i32, z0: i32, x1: i32, z1: i32, p: &'static [f32]) -> impl Fn(i32, i32) -> f32 {
    move |x, z| pitch(p, (x - x0).min(x1 - x).min(z - z0).min(z1 - z))
}

fn house(put: &mut Put) {
    bfill(put, 1, -1, 1, 9, -1, 5, PAVING);
    put(5, -1, 0, PAVING);
    bring(put, 1, 1, 9, 5, 0, TIMBER);
    bfill(put, 2, 0, 2, 8, 0, 4, TATAMI);
    for y in 1..=3 {
        bring(put, 1, 1, 9, 5, y, if y == 1 { CEDAR } else { PLASTER });
    }
    for (x, z) in [(1, 1), (9, 1), (1, 5), (9, 5), (5, 5)] {
        bfill(put, x, 1, z, x, 3, z, TIMBER);
    }
    for (x, z) in [(3, 1), (7, 1), (1, 3), (9, 3), (3, 5), (7, 5)] {
        put(x, 2, z, SHOJI);
    }
    door(put, 5, 1, 1);
    put(5, 3, 1, TIMBER);
    put(5, 0, 0, SLAB_WOOD);
    bring(put, 1, 1, 9, 5, 4, TIMBER);
    bfill(put, 2, 4, 3, 8, 4, 3, TIMBER);
    put(5, 3, 3, LANTERN);
    put(7, 4, 0, LANTERN);
    roof_over(put, 0, 0, 11, 7, 5, &hip(0, 0, 11, 7, &[0.5, 0.5, 1.0, 1.0]), SLAB_ROOF, None);
}

fn shrine(put: &mut Put) {
    torii(put, 1, 1);
    bfill(put, 4, -1, 0, 6, -1, 9, PAVING);
    put(2, 0, 6, TOURO);
    put(8, 0, 6, TOURO);
    bfill(put, 4, 0, 9, 6, 0, 9, SLAB_WOOD);
    bfill(put, 1, 0, 10, 9, 0, 18, PAVING);
    bfill(put, 2, 1, 11, 8, 1, 16, PLANK);
    for y in 2..=4 {
        bring(put, 2, 12, 8, 16, y, PLASTER);
    }
    for (x, z) in [(2, 12), (4, 12), (6, 12), (8, 12), (2, 14), (8, 14), (2, 16), (5, 16), (8, 16)] {
        bfill(put, x, 2, z, x, 4, z, LACQUER);
    }
    // 正面中間是紙窗,前面放賽錢箱;左右各一扇拉門,門前的簷廊低半格當階梯
    bfill(put, 5, 2, 12, 5, 3, 12, SHOJI);
    for x in [3, 7] {
        door(put, x, 2, 12);
        put(x, 1, 11, SLAB_WOOD);
    }
    bring(put, 2, 12, 8, 16, 5, LACQUER);
    put(5, 2, 11, CEDAR);
    put(5, 4, 11, LANTERN);
    // 殿裡的神桌和燈
    put(5, 2, 15, CEDAR);
    put(5, 3, 15, LANTERN);
    let h = |_x: i32, z: i32| pitch(&[0.5, 0.5, 1.0, 1.0], (z - 10).min(19 - z));
    roof_over(put, 1, 10, 10, 19, 6, &h, ROOF, None);
    for z in 12..=16 {
        let top = 6 + (h(0, z).min(h(0, z + 1)) + 1e-6).floor() as i32;
        for y in 6..top {
            put(2, y, z, PLASTER);
            put(8, y, z, PLASTER);
        }
    }
    put(1, 10, 14, slope_id(0, 0, 2));
    put(9, 10, 14, slope_id(0, 0, 0));
}

fn pagoda(put: &mut Put) {
    bfill(put, 1, 0, 1, 9, 0, 9, PAVING);
    bfill(put, 4, 0, 0, 6, 0, 0, SLAB_WOOD);
    for k in 0..5 {
        let y = 1 + k * 4;
        for q in 0..2 {
            bring(put, 3, 3, 7, 7, y + q, PLASTER);
        }
        for (x, z) in [(3, 3), (5, 3), (7, 3), (3, 5), (7, 5), (3, 7), (5, 7), (7, 7)] {
            bfill(put, x, y, z, x, y + 1, z, LACQUER);
        }
        if k == 0 {
            door(put, 5, y, 3);
            // 塔裡的供桌和燈
            put(5, y, 6, CEDAR);
            put(5, y + 1, 6, LANTERN);
        } else {
            for (x, z) in [(4, 3), (6, 3), (3, 4), (3, 6), (7, 4), (7, 6), (4, 7), (6, 7)] {
                put(x, y + 1, z, SHOJI);
            }
        }
        bring(put, 3, 3, 7, 7, y + 2, TIMBER);
        bfill(put, 4, y + 2, 4, 6, y + 2, 6, PLANK);
        if k < 4 {
            bfill(put, 3, y + 3, 3, 7, y + 3, 7, PLANK);
            let out = |x: i32, z: i32| !(3..=7).contains(&x) || !(3..=7).contains(&z);
            roof_over(put, 1, 1, 10, 10, y + 3, &hip(1, 1, 10, 10, &[0.5, 0.5]), 0, Some(&out));
        } else {
            roof_over(put, 1, 1, 10, 10, y + 3, &hip(1, 1, 10, 10, &[0.5, 0.5, 1.0, 1.0]), ROOF, None);
        }
    }
    for y in 24..30 {
        put(5, y, 5, if y % 2 == 1 { TIMBER } else { CEDAR });
    }
}

/// 攤位:一排三格的檯子,老闆站在後面。棚子和貨是擺設(decor.rs)
fn stall(put: &mut Put) {
    bfill(put, 0, 0, 0, 2, 0, 0, TIMBER);
}

/// 跟 BP_LIST 同順序:藍圖 k 蓋 builds()[k];最後的攤位只有村子裡有,沒有藍圖
pub fn builds() -> &'static [Build] {
    static B: OnceLock<Vec<Build>> = OnceLock::new();
    B.get_or_init(|| {
        let list: [(i32, i32, i32, fn(&mut Put)); 6] = [
            (9, 1, 9, |p| torii(p, 0, 0)),
            (9, 7, 4, garden),
            (11, 7, 8, house),
            (11, 20, 11, shrine),
            (11, 11, 30, pagoda),
            (3, 3, 3, stall),
        ];
        list.iter()
            .map(|&(w, d, h, draw)| {
                let mut m: Vec<(i32, i32, i32, u8)> = Vec::new();
                let mut at: HashMap<(i32, i32, i32), usize> = HashMap::new();
                draw(&mut |x, y, z, b| {
                    if let Some(&i) = at.get(&(x, y, z)) {
                        m[i].3 = b;
                    } else {
                        at.insert((x, y, z), m.len());
                        m.push((x, y, z, b));
                    }
                });
                let y0 = m.iter().map(|c| c.1).min().unwrap_or(0).min(0);
                Build { w, d, h, cells: m, y0 }
            })
            .collect()
    })
}

/// 整棟轉 r 次,有方向的方塊(斜坡、箱子、門)跟著轉
pub fn turn_block(b: u8, r: u8) -> u8 {
    if is_slope(b) {
        slope_id(slope_fam(b), slope_kind(b), (slope_dir(b) + r) & 3)
    } else if is_chest(b) {
        CHEST0 + ((b - CHEST0 + r) & 3)
    } else if is_door(b) {
        door_id(door_along_z(b) != (r & 1 == 1), door_open(b), door_upper(b))
    } else if is_bed_foot(b) {
        BED_FOOT0 + ((b - BED_FOOT0 + r) & 3)
    } else {
        b
    }
}

/// 第 k 棟,正面中間在 (ax, az),自己的 x 軸轉到方向 r:把它的 (x, z) 換成世界座標
pub fn plan_at(k: usize, ax: i32, az: i32, r: u8) -> impl Fn(i32, i32) -> (i32, i32) {
    let cx = builds()[k].w >> 1;
    move |x, z| {
        let u = x - cx;
        match r {
            0 => (ax + u, az + z),
            1 => (ax - z, az + u),
            2 => (ax - u, az - z),
            _ => (ax + z, az - u),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub x0: i32,
    pub x1: i32,
    pub z0: i32,
    pub z1: i32,
    pub ay: i32,
    pub y0: i32,
    pub y1: i32,
    pub cells: Vec<(i32, i32, i32, u8)>,
}

pub fn plan_rect(k: usize, ax: i32, az: i32, r: u8) -> (i32, i32, i32, i32) {
    let b = &builds()[k];
    let at = plan_at(k, ax, az, r);
    let (a, c) = (at(0, 0), at(b.w - 1, b.d - 1));
    (a.0.min(c.0), a.0.max(c.0), a.1.min(c.1), a.1.max(c.1))
}

pub fn build_plan(k: usize, ax: i32, ay: i32, az: i32, r: u8) -> Plan {
    let b = &builds()[k];
    let at = plan_at(k, ax, az, r);
    let cells = b
        .cells
        .iter()
        .map(|&(x, y, z, id)| {
            let (wx, wz) = at(x, z);
            (wx, ay + y, wz, turn_block(id, r))
        })
        .collect();
    let (x0, x1, z0, z1) = plan_rect(k, ax, az, r);
    Plan { x0, x1, z0, z1, ay, y0: ay + b.y0, y1: ay + b.h - 1, cells }
}

/// 可以蓋過去的:地面、石頭、水、雜草、葉子,還有樹(上面有葉子的木頭)。
/// 其他東西(別人蓋的、農田、蛋…)擋住藍圖,不會拆掉蓋好的東西
fn natural(w: &World, x: i32, y: i32, z: i32) -> bool {
    let b = w.get(x, y, z);
    if matches!(b, AIR | GRASS | DIRT | SAND | STONE | COAL | IRON | DIAMOND | LEAF | SUGI | BLOOM0..BLOOM_END | TALL | SUSUKI | WATER) {
        return true;
    }
    if !trunk(b) {
        return false;
    }
    let mut t = y;
    while t < CH - 1 && trunk(w.get(x, t + 1, z)) {
        t += 1;
    }
    leafy(w.get(x, t + 1, z))
}
/// 地面下面可以填的
fn fillable(b: u8) -> bool {
    matches!(b, AIR | WATER | TALL | SUSUKI) || leafy(b)
}

/// 能蓋就回空字串,不能就說為什麼
pub fn check_plan(w: &World, p: &Plan, me: [f32; 3]) -> String {
    for z in p.z0..=p.z1 {
        for x in p.x0..=p.x1 {
            if !w.loaded(x, z) {
                return "太遠了,走近一點再蓋".into();
            }
        }
    }
    if p.y0 < 1 {
        return "太低了,蓋不下".into();
    }
    if p.y1 > CH - 1 {
        return "太高了,蓋不下(往低一點的地方蓋)".into();
    }
    for y in p.y0..=p.y1 {
        for z in p.z0..=p.z1 {
            for x in p.x0..=p.x1 {
                if !natural(w, x, y, z) {
                    return "範圍裡有東西擋住(藍圖不會蓋到別的建築、農田上)".into();
                }
            }
        }
    }
    let inside = me[0] + PW > p.x0 as f32
        && me[0] - PW < (p.x1 + 1) as f32
        && me[2] + PW > p.z0 as f32
        && me[2] - PW < (p.z1 + 1) as f32
        && me[1] + PH > p.y0 as f32
        && me[1] < (p.y1 + 1) as f32;
    if inside {
        return "你站在範圍裡,往後退一點".into();
    }
    for z in p.z0..=p.z1 {
        for x in p.x0..=p.x1 {
            let mut n = 0;
            let mut y = p.y0 - 1;
            while y > 0 && fillable(w.get(x, y, z)) {
                n += 1;
                if n > 5 {
                    return "地面太低或下面是空的,換個平一點的地方".into();
                }
                y -= 1;
            }
        }
    }
    String::new()
}

/// 清出空間、把地面填起來、放方塊
pub fn apply_plan(w: &mut World, p: &Plan) {
    let set: HashSet<(i32, i32, i32)> = p.cells.iter().map(|c| (c.0, c.1, c.2)).collect();
    for y in p.ay..=p.y1 {
        for z in p.z0..=p.z1 {
            for x in p.x0..=p.x1 {
                if !set.contains(&(x, y, z)) && w.get(x, y, z) != AIR {
                    w.set(x, y, z, AIR);
                }
            }
        }
    }
    for z in p.z0..=p.z1 {
        for x in p.x0..=p.x1 {
            let mut y = p.ay - 1;
            while y > 0 && fillable(w.get(x, y, z)) {
                let top = y == p.ay - 1 && !set.contains(&(x, y + 1, z));
                w.set(x, y, z, if top { GRASS } else { DIRT });
                y -= 1;
            }
        }
    }
    for &(x, y, z, b) in &p.cells {
        w.set(x, y, z, b);
    }
}

/// 藍圖對著 o 會怎樣:(計畫, 為什麼不行)
pub fn blueprint_plan(w: &World, o: Option<&RayHit>, k: usize, face: u8, me: [f32; 3]) -> (Option<Plan>, String) {
    let Some(o) = o.filter(|o| o.n[1] >= 0.5) else {
        return (None, "對著地面(方塊的頂面)右鍵蓋下去".into());
    };
    let on = w.get(o.block[0], o.block[1], o.block[2]);
    if leafy(on) || trunk(on) {
        return (None, "對著地面蓋,不要對著樹".into());
    }
    // 往你看的方向伸出去,正面朝你
    let r = (face + 3) & 3;
    let p = build_plan(k, o.prev[0], o.prev[1], o.prev[2], r);
    let why = check_plan(w, &p, me);
    (Some(p), why)
}

/// builds() 裡的幾種;民家、神社、塔有人住
pub const TORII: usize = 0;
pub const GARDEN: usize = 1;
pub const HOUSE: usize = 2;
pub const HALL: usize = 3;
pub const TOWER: usize = 4;
pub const STALL: usize = 5;

/// 村子裡蓋好的一棟:第幾種(builds 的編號)、正面中間 (x, z)、地面上第一層 y、轉了幾次
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lot {
    pub k: usize,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub r: u8,
}
impl Lot {
    /// 這一棟自己的座標 (x, y, z) 在世界的哪一格
    pub fn at(&self, x: i32, y: i32, z: i32) -> [i32; 3] {
        if self.k >= builds().len() {
            return [self.x + x, self.y + y, self.z + z]; // lodge.rs 的床
        }
        let (wx, wz) = plan_at(self.k, self.x, self.z, self.r)(x, z);
        [wx, self.y + y, wz]
    }
}

/// homes.txt:一行一棟「種類 x y z 轉幾次」
pub fn lots_text(l: &[Lot]) -> String {
    l.iter().map(|b| format!("{} {} {} {} {}\n", b.k, b.x, b.y, b.z, b.r)).collect()
}
pub fn lots_from(t: &str) -> Vec<Lot> {
    t.lines()
        .filter_map(|l| {
            let v: Vec<i32> = l.split_whitespace().map_while(|x| x.parse().ok()).collect();
            let &[k, x, y, z, r] = v.as_slice() else { return None };
            ((0..=crate::lodge::GONE as i32).contains(&k) && (0..4).contains(&r)).then_some(Lot { k: k as usize, x, y, z, r: r as u8 })
        })
        .collect()
}

/// 村子裡的房子才有的家具(玩家用藍圖蓋的沒有):被褥、矮桌、箱子。箱子朝哪邊用自己的座標
fn furniture(k: usize) -> &'static [(i32, i32, i32, u8)] {
    match k {
        HOUSE => &[(2, 1, 4, BED), (3, 1, 4, BED_FOOT0 + 2), (2, 1, 2, BED), (3, 1, 2, BED_FOOT0 + 2), (8, 1, 2, SLAB_WOOD), (8, 1, 4, CHEST0 + 3), (7, 1, 4, BED), (6, 1, 4, BED_FOOT0)],
        HALL => &[(3, 2, 15, BED), (3, 2, 14, BED_FOOT0 + 1), (7, 2, 15, CHEST0 + 3)],
        TOWER => &[(4, 1, 6, BED), (4, 1, 5, BED_FOOT0 + 1), (6, 1, 6, CHEST0 + 3)],
        _ => &[],
    }
}

/// 有人住的一棟,自己的座標:拉門的下半、每張被褥的枕頭(一張睡一個人;民家第三張給擺攤的老闆)
pub struct Rooms {
    pub door: [i32; 3],
    pub beds: &'static [[i32; 3]],
}
pub fn rooms(k: usize) -> Option<Rooms> {
    match k {
        HOUSE => Some(Rooms { door: [5, 1, 1], beds: &[[2, 1, 4], [2, 1, 2], [7, 1, 4]] }),
        HALL => Some(Rooms { door: [3, 2, 12], beds: &[[3, 2, 15]] }),
        TOWER => Some(Rooms { door: [5, 1, 3], beds: &[[4, 1, 6]] }),
        _ => None,
    }
}

/// 村子的箱子裡放什麼:民家是吃的和種子,神社是供品和結界釘,五重塔是卷軸。拿完就沒了
pub fn pantry(k: usize, rnd: &mut dyn FnMut() -> f32) -> Vec<Slot> {
    let mut pick = |n: usize| ((rnd() * n as f32) as usize).min(n - 1);
    let dish = |j: usize| DISH0 + j as Id;
    let mut out = Vec::new();
    match k {
        HOUSE => {
            // 麵包、烤馬鈴薯、白飯、胡蘿蔔湯、飯糰、煎蛋、熱牛奶、烤鯽魚:兩樣
            let food = [0, 1, 2, 5, 7, 25, 28, 33];
            let a = pick(food.len());
            let b = (a + 1 + pick(food.len() - 1)) % food.len();
            out.extend([a, b].map(|i| Slot::new(dish(food[i]), 1 + pick(3) as u16)));
            // 市集買得到的八種種子:三種
            let s = pick(8);
            out.extend([0, 1 + pick(3), 4 + pick(4)].map(|d| Slot::new(SEED0 + ((s + d) % 8) as Id, 3 + pick(4) as u16)));
            let extra = [(TORCH as Id, 4), (items::STICK, 6), (items::BAIT0, 3), (PLANK as Id, 8), (items::COAL_ITEM, 3)];
            let (id, n) = extra[pick(extra.len())];
            out.push(Slot::new(id, n));
        }
        HALL => out.extend([Slot::new(dish(7), 2), Slot::new(NAIL as Id, 2 + pick(2) as u16), Slot::new(LANTERN as Id, 1)]),
        TOWER => out.extend([Slot::new(items::SCROLL, 1), Slot::new(dish(2), 2), Slot::new(items::IRON_INGOT, 1 + pick(3) as u16)]),
        _ => {}
    }
    out
}

/// 擺家具、把箱子裝滿。seed:地圖的種子(同一張地圖每次都一樣)
fn furnish(w: &mut World, lot: &Lot, seed: u32) {
    let mut h = seed ^ (lot.x as u32).wrapping_mul(0x8da6_b343) ^ (lot.z as u32).wrapping_mul(0xd816_3841);
    let mut rnd = || {
        h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (h >> 8) as f32 / 16_777_216.0
    };
    for &(x, y, z, b) in furniture(lot.k) {
        let [x, y, z] = lot.at(x, y, z);
        w.set(x, y, z, turn_block(b, lot.r));
        if let Some(c) = w.chest_mut(x, y, z) {
            for (s, q) in c.iter_mut().zip(pantry(lot.k, &mut rnd)) {
                *s = q;
            }
            w.chest_changed(x, y, z);
        }
    }
}

/// 蓋一個村子時動到離中心多遠(square.rs)、要先載入多大一片。怪物的安全區也差不多這麼大
pub const VILLAGE_R: i32 = 76;

/// 村子裡的一棟,連家具,每一格是什麼
pub fn cells_of(lot: &Lot) -> Vec<(i32, i32, i32, u8)> {
    let mut v = build_plan(lot.k, lot.x, lot.y, lot.z, lot.r).cells;
    v.extend(furniture(lot.k).iter().map(|&(x, y, z, b)| {
        let [x, y, z] = lot.at(x, y, z);
        (x, y, z, turn_block(b, lot.r))
    }));
    v
}

/// 村子裡蓋一棟:放方塊、擺家具。地要先整平、清空
pub fn raise(w: &mut World, lot: &Lot, seed: u32) {
    let p = build_plan(lot.k, lot.x, lot.y, lot.z, lot.r);
    for (x, y, z, id) in p.cells {
        w.set(x, y, z, id);
    }
    furnish(w, lot, seed);
}
