//! Boss 的場地:每個地區一座圓形石台,正中間一座祭壇,朝村子那道門上一座鳥居。拿那一區的召喚石站在祭壇旁邊右鍵,
//! Boss 才會出來(在石台上)。跟地城一樣每個世界蓋一次(舊世界第一次開時補上),存在 arenas.txt。
//! 只蓋在沒動過的地上;都是普通方塊,所以網頁版和連線的人看到的一樣。

use crate::block::*;
use crate::dungeon::HALF;
use crate::terrain::{Gen, OFF, REGION_NAMES, WATER_LVL};
use crate::world::{CH, World};

/// 石台半徑(格)
pub const R: i32 = 10;
/// 離祭壇幾格內(水平)才叫得出 Boss
pub const NEAR: f32 = 4.5;
/// 祭壇叫出來的 Boss 離石台中心最遠幾格(圍牆在 R,再往外走會被擋住)
pub const LEASH: f32 = R as f32 - 1.0;
/// 石台上沒有人時,Boss 每秒回最大血量的這麼多(0.03 = 約 33 秒回滿)
pub const HEAL: f32 = 0.03;

/// p 站在這座石台上:圍牆以內(站在牆上也算)、上下 6 格內
pub fn on_arena(home: [f32; 3], p: [f32; 3]) -> bool {
    (p[0] - home[0]).hypot(p[2] - home[2]) <= R as f32 + 0.5 && (p[1] - home[1]).abs() < 6.0
}

/// 地板 · 圍牆和柱子 · 地板上的一圈花紋,照地區
const PAL: [[u8; 3]; 5] = [
    [PAVING, STONE, GRAVEL],
    [GRAVEL, CEDAR, PAVING],
    [PAVING, PLASTER, SAND],
    [BASALT, BASALT, MAGMA],
    [SNOWB, STONE, PAVING],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arena {
    pub r: usize,
    /// 祭壇:正中間那根朱紅柱的格子(石台地板在它下面兩格)
    pub a: [i32; 3],
}

impl Arena {
    /// Boss 從這裡往你面對的方向出來(石台地板上一格)
    pub fn base(&self) -> [f32; 3] {
        [self.a[0] as f32 + 0.5, (self.a[1] - 1) as f32, self.a[2] as f32 + 0.5]
    }
}

/// 連線時傳給客人的
pub fn to_json(list: &[Arena]) -> Vec<[i32; 4]> {
    list.iter().map(|o| [o.r as i32, o.a[0], o.a[1], o.a[2]]).collect()
}
pub fn from_json(v: &serde_json::Value) -> Vec<Arena> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let v: Vec<i64> = e.as_array()?.iter().filter_map(|x| x.as_i64()).collect();
            (v.len() == 4 && (0..5).contains(&v[0])).then(|| Arena { r: v[0] as usize, a: [v[1] as i32, v[2] as i32, v[3] as i32] })
        })
        .collect()
}

pub fn to_text(list: &[Arena]) -> String {
    let mut s = String::from("arena1\n");
    for o in list {
        s += &format!("{} {} {} {}\n", o.r, o.a[0], o.a[1], o.a[2]);
    }
    s
}
pub fn from_text(t: &str) -> Vec<Arena> {
    t.lines()
        .skip(1)
        .filter_map(|l| {
            let v: Vec<i32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            (v.len() == 4 && (0..5).contains(&v[0])).then(|| Arena { r: v[0] as usize, a: [v[1], v[2], v[3]] })
        })
        .collect()
}

/// 沒動過的地(跟地城一樣)
fn ok(b: u8) -> bool {
    matches!(b, STONE | COAL | IRON | DIAMOND | DIRT | SAND | GRAVEL | GRASS | SNOWB | BASALT | MAGMA)
}

/// 這一欄沒動過的地面頂端(樹下面也算);−1:上面有別的東西或是水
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

/// 圓裡面的每一欄(含邊上那一圈)
fn cells() -> impl Iterator<Item = (i32, i32, f32)> {
    (-R..=R).flat_map(|dz| (-R..=R).map(move |dx| (dx, dz, ((dx * dx + dz * dz) as f32).sqrt()))).filter(|&(_, _, d)| d <= R as f32 + 0.5)
}

/// 方位(小地圖上方是北:−z 北、+x 東)
pub fn dir8(dx: f32, dz: f32) -> &'static str {
    const N: [&str; 8] = ["北", "東北", "東", "東南", "南", "西南", "西", "西北"];
    let a = dx.atan2(-dz).rem_euclid(std::f32::consts::TAU);
    N[((a / std::f32::consts::FRAC_PI_4 + 0.5) as usize) % 8]
}

/// 在 (cx, cz) 蓋得下嗎:每一欄都在地區 r、是沒動過的地、在水面上。回傳地面最高和最低
fn fit(w: &World, tg: &Gen, r: usize, cx: i32, cz: i32) -> Option<(i32, i32, Vec<i32>)> {
    let mut hs = Vec::new();
    for (dx, dz, _) in cells() {
        let (x, z) = (cx + dx, cz + dz);
        if tg.region_at_world(x, z) as usize != r {
            return None;
        }
        let h = ground(w, x, z);
        if h <= WATER_LVL {
            return None;
        }
        hs.push(h);
    }
    // 旁邊一圈不能有水、岩漿、冰(會流進來或很滑)
    for dz in -R - 2..=R + 2 {
        for dx in -R - 2..=R + 2 {
            if dx * dx + dz * dz > (R + 2) * (R + 2) {
                continue;
            }
            let h = ground(w, cx + dx, cz + dz).max(WATER_LVL);
            for y in h - 1..=h + 1 {
                if matches!(w.get(cx + dx, y, cz + dz), WATER | LAVA | ICE) {
                    return None;
                }
            }
        }
    }
    let (lo, hi) = (*hs.iter().min()?, *hs.iter().max()?);
    Some((lo, hi, hs))
}

/// 這個世界的 Boss 場地,每個找得到地方的地區一座。avoid:不要靠近的地方(地城入口、村民、出生點)。
/// w 要有 −HALF..HALF 那一整塊的區塊
pub fn build(w: &mut World, tg: &Gen, seed: u32, avoid: &[(i32, i32)]) -> Vec<Arena> {
    let mut st = seed ^ 0x2545_f491;
    let mut rnd = move || {
        st ^= st << 13;
        st ^= st >> 17;
        st ^= st << 5;
        (st >> 8) as f32 / (1u32 << 24) as f32
    };
    let mut out = Vec::new();
    for r in 0..REGION_NAMES.len() {
        // 最平的那塊;夠平(高低差 3 格內)就不找了
        let mut best: Option<(i32, i32, i32, Vec<i32>)> = None;
        for _ in 0..3000 {
            let (cx, cz) = if r == 0 {
                let a = rnd() * std::f32::consts::TAU;
                let k = 38.0 + rnd() * 14.0;
                ((a.cos() * k) as i32, (a.sin() * k) as i32)
            } else {
                let m = HALF - R - 6;
                let cx = (rnd() * (2 * m) as f32) as i32 - m;
                let cz = (rnd() * (2 * m) as f32) as i32 - m;
                let (rr, t, _) = tg.region_info(cx + OFF, cz + OFF);
                if rr as usize != r || t < 0.5 {
                    continue;
                }
                (cx, cz)
            };
            if cx.abs() > HALF - R - 4 || cz.abs() > HALF - R - 4 {
                continue;
            }
            if avoid.iter().any(|&(x, z)| (x - cx).pow(2) + (z - cz).pow(2) < (R + 8).pow(2)) || cx * cx + cz * cz < 28 * 28 {
                continue;
            }
            let Some((lo, hi, hs)) = fit(w, tg, r, cx, cz) else { continue };
            if best.as_ref().is_none_or(|b| hi - lo < b.2) {
                best = Some((cx, cz, hi - lo, hs));
            }
            if hi - lo <= 3 {
                break;
            }
        }
        let Some((cx, cz, _, hs)) = best else { continue };
        out.push(raise(w, r, cx, cz, hs));
    }
    out
}

/// 新世界:在 (x, z) 附近(40 格內)蓋地區 r 的場地,挑最平的地方。w 要有 (x, z) 周圍 REACH 格的區塊
pub const REACH: i32 = 64;
pub fn build_at(w: &mut World, tg: &Gen, seed: u32, r: usize, x: i32, z: i32) -> Option<Arena> {
    let mut st = (seed ^ 0x2545_f491 ^ (r as u32).wrapping_mul(0x9e37_79b9)) | 1;
    let mut rnd = move || {
        st ^= st << 13;
        st ^= st >> 17;
        st ^= st << 5;
        (st >> 8) as f32 / (1u32 << 24) as f32
    };
    let mut best: Option<(i32, i32, i32, Vec<i32>)> = None;
    for k in 0..1500 {
        // 先試正中間
        let (cx, cz) = if k == 0 { (x, z) } else { (x + (rnd() * 80.0) as i32 - 40, z + (rnd() * 80.0) as i32 - 40) };
        let (rr, t, _) = tg.region_info(cx + OFF, cz + OFF);
        if rr as usize != r || t < 0.5 {
            continue;
        }
        let Some((lo, hi, hs)) = fit(w, tg, r, cx, cz) else { continue };
        if best.as_ref().is_none_or(|b| hi - lo < b.2) {
            best = Some((cx, cz, hi - lo, hs));
        }
        if hi - lo <= 3 {
            break;
        }
    }
    let (cx, cz, _, hs) = best?;
    Some(raise(w, r, cx, cz, hs))
}

/// 在 (cx, cz) 蓋起來:石台、圍牆、柱子、祭壇、朝出生點的鳥居
fn raise(w: &mut World, r: usize, cx: i32, cz: i32, mut hs: Vec<i32>) -> Arena {
    {
        // 地板高度:欄的中位數(挖掉的和填起來的差不多)
        hs.sort_unstable();
        let f = hs[hs.len() / 2].min(CH - 16);
        let [floor, wall, accent] = PAL[r];
        for (dx, dz, d) in cells() {
            let (x, z) = (cx + dx, cz + dz);
            let h = ground(w, x, z);
            // 底下填起來(低的那邊像一座台子),上面清空
            for y in (h + 1).max(1)..f {
                w.set(x, y, z, if y == f - 1 || d > R as f32 - 0.5 { wall } else { DIRT });
            }
            for y in f + 1..=h.max(f + 13).min(CH - 1) {
                w.set(x, y, z, AIR);
            }
            w.set(x, f, z, if (5.5..6.5).contains(&d) || d <= 2.5 { accent } else { floor });
            // 外圈一道矮牆,四個方向留門
            if d > R as f32 - 0.5 && dx.abs() > 1 && dz.abs() > 1 {
                w.set(x, f + 1, z, wall);
            }
        }
        // 八根柱子,頂上石燈籠
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4 + std::f32::consts::FRAC_PI_8;
            let (x, z) = (cx + (a.cos() * (R - 2) as f32).round() as i32, cz + (a.sin() * (R - 2) as f32).round() as i32);
            for y in f + 1..=f + 3 {
                w.set(x, y, z, wall);
            }
            w.set(x, f + 4, z, TOURO);
        }
        // 祭壇:3×3 的台子,中間一根朱紅柱,四個角落石燈籠
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.set(cx + dx, f + 1, cz + dz, wall);
                if dx != 0 && dz != 0 {
                    w.set(cx + dx, f + 2, cz + dz, TOURO);
                }
            }
        }
        w.set(cx, f + 2, cz, LACQUER);
        w.set(cx, f + 3, cz, LACQUER);
        // 鳥居:蓋在朝出生點(村子)那道門上。兩根朱紅柱、上面一根橫的貫、最上面黑色的笠木(兩頭多出一格)
        let (ux, uz) = if cx.abs() > cz.abs() { (-cx.signum(), 0) } else { (0, -cz.signum()) };
        let (vx, vz) = (uz, ux);
        let at = |k: i32| (cx + ux * R + vx * k, cz + uz * R + vz * k);
        // 鳥居外面一小片的樹清掉,從村子那邊走來看得到
        for s in 1..=5 {
            for k in -3..=3 {
                let (x, z) = (cx + ux * (R + s) + vx * k, cz + uz * (R + s) + vz * k);
                for y in f + 1..(f + 14).min(CH) {
                    let b = w.get(x, y, z);
                    if leafy(b) || trunk(b) || b == SUSUKI {
                        w.set(x, y, z, AIR);
                    }
                }
            }
        }
        for k in [-2, 2] {
            let (x, z) = at(k);
            for y in f + 1..=f + 5 {
                w.set(x, y, z, LACQUER);
            }
        }
        for k in -2..=2 {
            let (x, z) = at(k);
            if k.abs() < 2 {
                w.set(x, f + 4, z, LACQUER);
            }
            w.set(x, f + 6, z, LACQUER);
        }
        let (x, z) = at(0);
        w.set(x, f + 5, z, LACQUER);
        for k in -3..=3 {
            let (x, z) = at(k);
            w.set(x, f + 7, z, SLAB_ROOF);
        }
        Arena { r, a: [cx, f + 2, cz] }
    }
}

/// 祭壇挖不壞:台子、柱子、燈籠,和台子底下那層地板
pub fn locked(list: &[Arena], [x, y, z]: [i32; 3]) -> bool {
    list.iter().any(|o| (x - o.a[0]).abs() <= 1 && (z - o.a[2]).abs() <= 1 && (o.a[1] - 2..=o.a[1] + 1).contains(&y))
}

/// 拿地區 r 的召喚石站在 p 時:Some(石台中心) = Boss 從這裡出來、也待在這座石台;Err:為什麼不行。
/// 這個地區沒有場地(找不到地方蓋)就照舊:None = 在那一區哪裡都行。
/// plan:新世界還沒蓋好的場地會在哪(走近了才蓋)
pub fn summon_at(list: &[Arena], plan: &[Option<[i32; 2]>; 5], r: usize, n: &str, p: [f32; 3]) -> Result<Option<[f32; 3]>, String> {
    let Some(o) = list.iter().find(|o| o.r == r) else {
        return match plan[r] {
            Some([x, z]) => {
                let (dx, dz) = (x as f32 - p[0], z as f32 - p[2]);
                Err(format!("{n}要在{}的祭壇叫出來:往{}走約 {} 格", REGION_NAMES[r], dir8(dx, dz), dx.hypot(dz).round() as i32))
            }
            None => Ok(None),
        };
    };
    let b = o.base();
    let (dx, dz) = (b[0] - p[0], b[2] - p[2]);
    let d = (dx * dx + dz * dz).sqrt();
    if d <= NEAR && (p[1] - b[1]).abs() < 4.0 {
        return Ok(Some(b));
    }
    if d <= R as f32 + 1.0 {
        return Err(format!("走到中間的祭壇旁邊再用({n}的召喚石)"));
    }
    Err(format!("{n}要在{}的祭壇叫出來:往{}走約 {} 格(小地圖上的紅色記號)", REGION_NAMES[r], dir8(dx, dz), d.round() as i32))
}

/// 村民用:這個地區的祭壇在出生點(村子中間)的哪個方向(還沒蓋的照預定的地方說)
pub fn hint(list: &[Arena], plan: &[Option<[i32; 2]>; 5], r: usize) -> String {
    list.iter()
        .find(|o| o.r == r)
        .map(|o| [o.a[0], o.a[2]])
        .or(plan[r])
        .map(|[x, z]| format!("祭壇在出生點往{}約 {} 格。", dir8(x as f32, z as f32), ((x * x + z * z) as f32).sqrt().round() as i32))
        .unwrap_or_default()
}
