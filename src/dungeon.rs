//! 地城:每個地區地底下一座古墳的石室,從地面挖一道樓梯下去(入口兩根大石柱)。每個世界蓋一次(舊世界第一次開時才蓋,
//! 只挖沒動過的地:那裡有蓋過、挖過東西就換地方)。都是普通方塊:房間是暗的,所以那個地區的怪物
//! 會像在地道裡一樣跑來;最後一間有燈,一個裝了地區寶物的箱子(只裝一次)。走進那間算數(成就)。
//! 照網頁版 dunPlan / dunBuild / dunTick 移過來。座標是世界座標(出生點 0, 0)。
//! 新世界的地城不在出生點附近:第一次走近時才挖(見 sites.rs),離出生點越遠房間越多、寶箱越好、裡面的怪越強。

use crate::block::*;
use crate::gear::{self, Src};
use crate::items::{BOSS0, DARK_CORE, Id, MAT0, Slot};
use crate::physics::{DX, DZ};
use crate::terrain::{Gen, OFF, REGION_NAMES, WATER_LVL};
use crate::world::{CH, World};
use std::collections::{HashMap, HashSet};

/// 古墳的石室:牆是兩種大石頭疊起來(兩格一顆)· 地板 · 天花板(大石板)· 地板上點綴的,照地區
const PAL: [[u8; 5]; 5] = [
    [STONE, PAVING, GRAVEL, PAVING, DIRT],
    [STONE, DIRT, DIRT, STONE, GRAVEL],
    [STONE, PLASTER, SAND, PAVING, GRAVEL],
    [BASALT, STONE, BASALT, BASALT, GRAVEL],
    [STONE, SNOWB, ICE, STONE, STONE],
];
/// 牆上這格用第二種石頭嗎:兩格一顆,看起來像大石頭疊的
fn boulder(x: i32, y: i32, z: i32) -> bool {
    let h = (x.div_euclid(2) as u32).wrapping_mul(73_856_093) ^ (y.div_euclid(2) as u32).wrapping_mul(19_349_663) ^ (z.div_euclid(2) as u32).wrapping_mul(83_492_791);
    h.wrapping_mul(2_654_435_761) >> 30 == 0
}
/// 樓梯往下幾階到房間
const DEEP: i32 = 14;
/// 網頁版整個世界 256 × 256,出生點在中間;地城只蓋在這一塊(世界座標 −128..127)
pub const HALF: i32 = 128;

/// 沒動過的地:只有這些可以挖掉或變成牆
fn ok(b: u8) -> bool {
    matches!(b, STONE | COAL | IRON | DIAMOND | DIRT | SAND | GRAVEL | GRASS | SNOWB | BASALT | MAGMA)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dun {
    pub r: usize,
    /// 最上面那階(走進去的地方)
    pub e: [i32; 3],
    /// 寶箱房地板的中間
    pub t: [i32; 3],
}

pub fn to_text(list: &[Dun]) -> String {
    let mut s = String::from("dun1\n");
    for d in list {
        s += &format!("{} {} {} {} {} {} {}\n", d.r, d.e[0], d.e[1], d.e[2], d.t[0], d.t[1], d.t[2]);
    }
    s
}
pub fn from_text(t: &str) -> Vec<Dun> {
    t.lines()
        .skip(1)
        .filter_map(|l| {
            let v: Vec<i32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            (v.len() == 7 && (0..5).contains(&v[0])).then(|| Dun { r: v[0] as usize, e: [v[1], v[2], v[3]], t: [v[4], v[5], v[6]] })
        })
        .collect()
}

struct Bx {
    x0: i32,
    x1: i32,
    z0: i32,
    z1: i32,
    y0: i32,
    y1: i32,
    /// 's' 樓梯、'c' 走道、'r' 房間、't' 寶箱房
    k: u8,
    part: i32,
}

struct Plan {
    b: Vec<Bx>,
    air: HashSet<(i32, i32, i32)>,
    g: i32,
    ys: i32,
    t: (i32, i32, usize),
    top: HashMap<(i32, i32), i32>,
}

/// 這一欄沒動過的地面頂端(樹下面也算);−1:上面有別的東西
fn ground(w: &World, x: i32, z: i32) -> i32 {
    let mut y = CH - 1;
    while y > 0 {
        let b = w.get(x, y, z);
        if matches!(b, AIR | TALL | LEAF | WOOD | SUSUKI | SUGI | BAMBOO) {
            y -= 1;
            continue;
        }
        return if ok(b) { y } else { -1 };
    }
    -1
}

/// 離出生點多遠算第幾級(0–3):越遠的地城越難、東西越好
pub fn tier(x: f32, z: f32) -> u8 {
    ((x.hypot(z) - 200.0) / 400.0).floor().clamp(0.0, 3.0) as u8
}

/// lim:整座地城(含殼)要在這個範圍裡(世界座標 x0, z0, x1, z1)
#[allow(clippy::too_many_arguments)]
fn plan(w: &World, tg: &Gen, r: usize, ex: i32, ez: i32, d: usize, rooms: usize, lim: (i32, i32, i32, i32), rnd: &mut dyn FnMut() -> f32) -> Option<Plan> {
    let g = ground(w, ex, ez);
    let ys = g - DEEP;
    if g <= WATER_LVL || ys < 3 {
        return None;
    }
    let (px, pz) = (DX[(d + 1) & 3], DZ[(d + 1) & 3]);
    let mut part = 0;
    let mut b: Vec<Bx> = Vec::new();
    let boxit = |b: &mut Vec<Bx>, ax: i32, az: i32, bx: i32, bz: i32, y0: i32, y1: i32, k: u8, part: i32| {
        b.push(Bx { x0: ax.min(bx), x1: ax.max(bx), z0: az.min(bz), z1: az.max(bz), y0, y1, k, part });
    };
    // 最新的一段離它接著的那段之前的任何一段不到 2 格
    let clash = |b: &Vec<Bx>| {
        let n = b.last().unwrap();
        b.iter().any(|o| {
            o.part < n.part - 1 && o.x0 <= n.x1 + 2 && n.x0 <= o.x1 + 2 && o.z0 <= n.z1 + 2 && n.z0 <= o.z1 + 2 && o.y0 <= n.y1 + 2 && n.y0 <= o.y1 + 2
        })
    };
    // 樓梯三格寬:每格往下一階,頭上留四格
    for s in 0..DEEP {
        let (x, z) = (ex + DX[d] * s, ez + DZ[d] * s);
        boxit(&mut b, x - px, z - pz, x + px, z + pz, g - s, g - s + 3, b's', 0);
    }
    let (mut cx, mut cz, mut dir) = (ex + DX[d] * DEEP, ez + DZ[d] * DEEP, d);
    let mut t = None;
    // 走道接房間(rooms 次),然後寶箱房
    for n in 0..=rooms {
        let big = n == rooms;
        let half = if big { 4 } else { 3 };
        let l = 3 + (rnd() * 3.0) as i32;
        let (qx, qz) = (DX[(dir + 1) & 3], DZ[(dir + 1) & 3]);
        let (ox, oz) = (cx + DX[dir] * (l - 1), cz + DZ[dir] * (l - 1));
        part += 1;
        boxit(&mut b, cx - qx, cz - qz, ox + qx, oz + qz, ys, ys + 2, b'c', part);
        if clash(&b) {
            return None;
        }
        let (mx, mz) = (cx + DX[dir] * (l + half), cz + DZ[dir] * (l + half));
        if tg.region_at_world(mx, mz) as usize != r {
            return None;
        }
        part += 1;
        boxit(&mut b, mx - half, mz - half, mx + half, mz + half, ys, ys + if big { 4 } else { 3 }, if big { b't' } else { b'r' }, part);
        if clash(&b) {
            return None;
        }
        if big {
            t = Some((mx, mz, dir));
        } else {
            dir = [dir, (dir + 1) & 3, (dir + 3) & 3][((rnd() * 3.0) as usize).min(2)];
            cx = mx + DX[dir] * (half + 1);
            cz = mz + DZ[dir] * (half + 1);
        }
    }
    if b.iter().any(|o| o.x0 < lim.0 || o.z0 < lim.1 || o.x1 > lim.2 || o.z1 > lim.3) {
        return None;
    }
    // 入口:跟最上面那階一樣高(或低一格),站得下
    let (bx, bz) = (ex - DX[d], ez - DZ[d]);
    for k in -1..=1 {
        let h = ground(w, bx + px * k, bz + pz * k);
        if h < g - 1 || h > g {
            return None;
        }
    }
    boxit(&mut b, bx - px, bz - pz, bx + px, bz + pz, g + 1, g + 3, b's', 0);
    let mut top: HashMap<(i32, i32), i32> = HashMap::new();
    let mut g_at = |x: i32, z: i32| *top.entry((x, z)).or_insert_with(|| ground(w, x, z));
    let mut air = HashSet::new();
    for o in &b {
        for y in o.y0..=o.y1 {
            for z in o.z0..=o.z1 {
                for x in o.x0..=o.x1 {
                    let h = g_at(x, z);
                    let bl = w.get(x, y, z);
                    // 只挖沒動過的地(和葉子)
                    if h < 0 || if y <= h { !ok(bl) } else { !matches!(bl, AIR | TALL | LEAF | SUGI | SUSUKI) } {
                        return None;
                    }
                    // 房間在地底深處:怪物只會從那裡來
                    if o.k != b's' && h < o.y1 + 4 {
                        return None;
                    }
                    air.insert((x, y, z));
                }
            }
        }
    }
    for o in &b {
        for y in o.y0 - 2..=o.y1 + 2 {
            for z in o.z0 - 2..=o.z1 + 2 {
                for x in o.x0 - 2..=o.x1 + 2 {
                    let bl = w.get(x, y, z);
                    // 附近不能有水、岩漿、冰(會流進來)
                    if matches!(bl, WATER | LAVA | ICE) {
                        return None;
                    }
                    let shell = y >= o.y0 - 1 && y <= o.y1 + 1 && z >= o.z0 - 1 && z <= o.z1 + 1 && x >= o.x0 - 1 && x <= o.x1 + 1;
                    if shell && !air.contains(&(x, y, z)) && y <= g_at(x, z) && !ok(bl) {
                        return None;
                    }
                }
            }
        }
    }
    Some(Plan { b, air, g, ys, t: t?, top })
}

fn xorshift(mut st: u32) -> impl FnMut() -> f32 {
    st |= 1;
    move || {
        st ^= st << 13;
        st ^= st >> 17;
        st ^= st << 5;
        (st >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// 往哪邊挖:大多往 (vx, vz) 那邊
fn pick_dir(vx: i32, vz: i32, rnd: &mut dyn FnMut() -> f32) -> usize {
    if rnd() < 0.6 {
        if vx.abs() > vz.abs() { if vx > 0 { 0 } else { 2 } } else if vz > 0 { 1 } else { 3 }
    } else {
        ((rnd() * 4.0) as usize).min(3)
    }
}

/// 舊世界:每個找得到地方的地區一座,都在出生點附近。w 要有 −HALF..HALF 那一整塊的區塊
pub fn build(w: &mut World, tg: &Gen, seed: u32) -> Vec<Dun> {
    let mut rnd = xorshift(seed ^ 0x9e37_79b9);
    let lim = (4 - HALF, 4 - HALF, HALF - 5, HALF - 5);
    let mut out = Vec::new();
    for r in 0..REGION_NAMES.len() {
        let mut found = None;
        for _ in 0..6000 {
            let (ex, ez) = if r == 0 {
                let a = rnd() * 6.2832;
                let k = 30.0 + rnd() * 26.0;
                ((a.cos() * k) as i32, (a.sin() * k) as i32)
            } else {
                let ex = (20.0 + rnd() * (2 * HALF - 40) as f32) as i32 - HALF;
                let ez = (20.0 + rnd() * (2 * HALF - 40) as f32) as i32 - HALF;
                let (rr, t, _) = tg.region_info(ex + OFF, ez + OFF);
                if rr as usize != r || t < 0.6 {
                    continue;
                }
                (ex, ez)
            };
            // 大多往地區外面走(草原:往裡面)
            let s = if r == 0 { -1 } else { 1 };
            let d = pick_dir(ex * s, ez * s, &mut rnd);
            if let Some(p) = plan(w, tg, r, ex, ez, d, 3, lim, &mut rnd) {
                found = Some((p, ex, ez, d));
                break;
            }
        }
        let Some((p, ex, ez, d)) = found else { continue };
        out.push(dig(w, r, p, ex, ez, d, 0, &mut rnd));
    }
    out
}

/// 地城最遠挖到離 (x, z) 幾格(蓋之前要載入這麼大一塊,再多 3 格)
pub const REACH: i32 = 100;

/// 新世界:在 (x, z) 附近挖一座,哪個地區就是那一區的地城。w 要有 (x, z) 周圍 REACH + 3 格的區塊
pub fn build_near(w: &mut World, tg: &Gen, seed: u32, x: i32, z: i32) -> Option<Dun> {
    let mut rnd = xorshift(seed ^ 0x9e37_79b9 ^ (x as u32).wrapping_mul(0x27d4_eb2f) ^ (z as u32).wrapping_mul(0x1656_67b1));
    let tier = tier(x as f32, z as f32);
    let lim = (x - REACH, z - REACH, x + REACH, z + REACH);
    for _ in 0..3000 {
        let ex = x + (rnd() * 48.0) as i32 - 24;
        let ez = z + (rnd() * 48.0) as i32 - 24;
        let (r, t, _) = tg.region_info(ex + OFF, ez + OFF);
        if t < 0.6 {
            continue;
        }
        let d = ((rnd() * 4.0) as usize).min(3);
        if let Some(p) = plan(w, tg, r as usize, ex, ez, d, 3 + (tier as usize).min(2), lim, &mut rnd) {
            return Some(dig(w, r as usize, p, ex, ez, d, tier, &mut rnd));
        }
    }
    None
}

/// 照計畫挖下去:殼、空氣、燈、寶箱(tier 越高東西越多越好)、入口的石柱和燈籠
#[allow(clippy::too_many_arguments)]
fn dig(w: &mut World, r: usize, p: Plan, ex: i32, ez: i32, d: usize, tier: u8, rnd: &mut dyn FnMut() -> f32) -> Dun {
    {
        let [wall, wall2, floor, ceil, accent] = PAL[r];
        let mut put = Vec::new();
        for o in &p.b {
            for y in o.y0 - 1..=o.y1 + 1 {
                for z in o.z0 - 1..=o.z1 + 1 {
                    for x in o.x0 - 1..=o.x1 + 1 {
                        // 殼:地板、牆、天花板,只在地底下(不蓋在地面上)
                        let h = p.top.get(&(x, z)).copied().unwrap_or_else(|| ground(w, x, z));
                        if p.air.contains(&(x, y, z)) || y > h || !ok(w.get(x, y, z)) {
                            continue;
                        }
                        // 寶箱房(放棺的那間)地板和天花板都是整齊的石板
                        let b = if y < o.y0 {
                            if o.k == b't' {
                                PAVING
                            } else if o.k != b's' && rnd() < 0.15 {
                                accent
                            } else {
                                floor
                            }
                        } else if y > o.y1 {
                            if o.k == b't' { PAVING } else { ceil }
                        } else if boulder(x, y, z) {
                            wall2
                        } else {
                            wall
                        };
                        put.push((x, y, z, b));
                    }
                }
            }
        }
        for (x, y, z, b) in put {
            w.set(x, y, z, b);
        }
        for &(x, y, z) in &p.air {
            w.set(x, y, z, AIR);
        }
        let (tx, tz, tdir) = p.t;
        let ty = p.ys;
        // 寶箱房有燈
        for (sx, sz) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            w.set(tx + sx * 3, ty, tz + sz * 3, TOURO);
        }
        // 箱子面向你走進來的方向
        w.set(tx, ty, tz, CHEST0 + ((tdir + 2) & 3) as u8);
        let set = 2 + r;
        let tier = tier as usize;
        let mut rolls = vec![(0usize, 0u32); 2 + tier];
        for k in &mut rolls {
            // 越遠的地城擲越多次,留最好的那件
            let g = (0..=tier).map(|_| gear::roll(Src::Dungeon, &mut *rnd)).max().unwrap_or(0);
            *k = (((rnd() * 5.0) as usize).min(4), g);
        }
        if let Some(c) = w.chest_mut(tx, ty, tz) {
            c[0] = Slot::new(BOSS0 + r as Id, 1);
            c[1] = Slot::new(MAT0 + r as Id, 10 + 5 * tier as u16);
            c[2] = Slot::new(DARK_CORE, 6 + 3 * tier as u16);
            for (k, &(part, g)) in rolls.iter().enumerate() {
                let mut s = Slot::new(gear::id(set, part), 1);
                s.g = g;
                c[3 + k] = s;
            }
        }
        w.chest_changed(tx, ty, tz);
        // 入口:兩根大石柱、上面一塊橫的石板(古墳石室的入口),外面兩邊各一座石燈籠
        let (bx, bz) = (ex - DX[d], ez - DZ[d]);
        let (qx, qz) = (DX[(d + 1) & 3], DZ[(d + 1) & 3]);
        let g = p.g;
        let free = |w: &World, x: i32, y: i32, z: i32| matches!(w.get(x, y, z), AIR | TALL | SUSUKI) || ok(w.get(x, y, z));
        if (-2..=2).all(|k| (g + 1..=g + 4).all(|y| free(w, bx + qx * k, y, bz + qz * k))) {
            for k in [-2, 2] {
                for y in g + 1..=g + 3 {
                    w.set(bx + qx * k, y, bz + qz * k, wall);
                }
            }
            for k in -2..=2 {
                w.set(bx + qx * k, g + 4, bz + qz * k, PAVING);
            }
        }
        for k in [-3, 3] {
            let (x, z) = (bx + qx * k, bz + qz * k);
            let y = ground(w, x, z) + 1;
            if y > 0 && w.get(x, y, z) == AIR && solid(w.get(x, y - 1, z)) {
                w.set(x, y, z, TOURO);
            }
        }
        Dun { r, e: [ex, p.g + 1, ez], t: [tx, ty, tz] }
    }
}

/// 走進寶箱房了嗎(回傳那座的地區)
pub fn in_treasure(list: &[Dun], p: [f32; 3]) -> Option<usize> {
    list.iter()
        .find(|o| {
            (p[0] - o.t[0] as f32 - 0.5).abs() < 4.5
                && (p[2] - o.t[2] as f32 - 0.5).abs() < 4.5
                && p[1] >= o.t[1] as f32 - 0.5
                && p[1] < o.t[1] as f32 + 4.0
        })
        .map(|o| o.r)
}

/// 村民用:地城在哪裡
pub fn hint(r: usize) -> String {
    format!("{}的地底下有地城,最深處的寶箱裡也有一顆召喚石;離出生點越遠的地城越難,東西也越好。", REGION_NAMES[r])
}
