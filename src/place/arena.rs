//! Boss 的場地:每個地區一座圓形石台,正中間一座祭壇,朝村子那道門上一座鳥居。拿那一區的召喚石站在祭壇旁邊右鍵,
//! Boss 才會出來(在石台上)。第一次有人走近預定的地方時才蓋(sites.rs),存在 arenas.txt。
//! 只蓋在沒動過的地上;都是普通方塊,所以網頁版和連線的人看到的一樣。
//!
//! 第六座在黃泉(YOMI,地底最深處,整個世界一座):跟洞穴、湖一樣照種子直接生在地形裡(yomi_hall),不用存、不用傳。

use crate::block::*;
use crate::square;
use crate::terrain::{Gen, OFF, REGION_NAMES, WATER_LVL, YOMI_R, YOMI_Y};
use crate::world::{CH, CW, Chunk, World};

/// 石台半徑(格):新蓋的;1.7.0 以前蓋的、黃泉和無名神社是 SMALL。每一座自己記在 `Arena::w`
pub const BIG: i32 = 16;
pub const SMALL: i32 = 10;
/// 石台外面多寬一圈的地修成斜坡(走得上來,也不會被山壁擋住)
const SLOPE: i32 = 7;
/// 四道門外面的路修得更遠,旁邊是高山也走得上來
const LANE: i32 = 13;
/// 離祭壇幾格內(水平)才叫得出 Boss
pub const NEAR: f32 = 4.5;
/// 石台上沒有人時,Boss 每秒回最大血量的這麼多(0.03 = 約 33 秒回滿)
pub const HEAL: f32 = 0.03;

/// 黃泉的 Boss 和祭壇的編號(接在五個地區後面)
pub const YOMI: usize = 5;

/// 無名神社的石台和你的影子(nameless.rs、mob/shadow.rs)。沒有召喚石,對鏡子右鍵;沒有強化
pub const SKY: usize = 6;

/// 強化 Boss 最多幾輪
pub const ROUNDS: u8 = 5;
/// 強化 Boss:打倒過黃泉的餓者髑髏之後,每一隻都可以再挑戰,一輪比一輪強、掉的裝備更好
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rounds {
    /// 可以打了沒(打倒過黃泉的 Boss)
    pub open: bool,
    /// 在設定裡關掉了:叫出來的是原本的
    pub off: bool,
    /// 每一隻打過了第幾輪(五個地區,最後是黃泉)
    pub done: [u8; YOMI + 1],
}
impl Rounds {
    /// 現在叫第 r 隻會是第幾輪(0 = 原本的)。五輪都打過了就一直是第五輪
    pub fn next(&self, r: usize) -> u8 {
        if self.open && !self.off { (self.done[r] + 1).min(ROUNDS) } else { 0 }
    }
    /// 存檔的一行:關掉了沒,每一隻打過第幾輪
    pub fn to_text(self) -> String {
        format!("{} {}", self.off as u8, self.done.map(|d| d.to_string()).join(" "))
    }
    pub fn from_text(t: &str) -> Rounds {
        let v: Vec<u8> = t.split_whitespace().map(|v| v.parse().unwrap_or(0)).collect();
        let at = |k: usize| v.get(k).copied().unwrap_or(0);
        Rounds { open: false, off: at(0) == 1, done: std::array::from_fn(|k| at(k + 1).min(ROUNDS)) }
    }
}

/// 這座祭壇在哪一區
pub fn place(r: usize) -> &'static str {
    match r {
        SKY => "無名神社",
        crate::faceless::WALK => "櫻花村",
        crate::mirror::DUSK => "鳥居裡面",
        crate::cloud::HEAVEN => "雲上的城",
        _ => REGION_NAMES.get(r).copied().unwrap_or("黃泉"),
    }
}

/// 黃泉的祭壇(照種子算的)
pub fn yomi(tg: &Gen) -> Option<Arena> {
    tg.yomi().map(|y| y.hall).map(|[x, z]| Arena { r: YOMI, a: [x, YOMI_Y + 2, z], w: SMALL })
}

/// 黃泉的大廳:圓頂的大洞,中間一座石台(跟地面上的一樣大)和祭壇,外面圍一圈水(三途川),
/// 四座紅橋、橋頭各一座鳥居。(ox, oz):這個區塊的角落離大廳中心多遠
pub fn yomi_hall(c: &mut Chunk, ox: i32, oz: i32) {
    let f = YOMI_Y;
    let pillar = |dx: i32, dz: i32| {
        (0..8).any(|k| {
            let a = k as f32 * std::f32::consts::FRAC_PI_4 + std::f32::consts::FRAC_PI_8;
            ((a.cos() * (SMALL - 2) as f32).round() as i32, (a.sin() * (SMALL - 2) as f32).round() as i32) == (dx, dz)
        })
    };
    for lz in 0..CW {
        for lx in 0..CW {
            let (dx, dz) = (ox + lx, oz + lz);
            let d = (dx as f32).hypot(dz as f32);
            if d >= YOMI_R {
                continue;
            }
            for y in f + 1..=f + 3 + (10.0 * (1.0 - (d / YOMI_R).powi(2)).sqrt()) as i32 {
                c.set(lx, y, lz, AIR);
            }
            let (near, far) = (dx.abs().min(dz.abs()), dx.abs().max(dz.abs()));
            let river = d > SMALL as f32 + 0.5 && d < SMALL as f32 + 2.5;
            let floor = match () {
                _ if river && near > 1 => WATER,
                _ if river => LACQUER,
                _ if d >= SMALL as f32 + 2.5 => GRAVEL,
                _ if (5.5..6.5).contains(&d) || d <= 2.5 => PAVING,
                _ => BASALT,
            };
            c.set(lx, f, lz, floor);
            for y in f - 2..f {
                c.set(lx, y, lz, BASALT);
            }
            let mut col = |h: i32, b: u8| c.set(lx, f + h, lz, b);
            if pillar(dx, dz) {
                (1..=3).for_each(|h| col(h, BASALT));
                col(4, TOURO);
            }
            if far <= 1 {
                col(1, BASALT);
                if near == 1 {
                    col(2, TOURO);
                }
                if far == 0 {
                    col(2, LACQUER);
                    col(3, LACQUER);
                }
            }
            // 鳥居:兩根柱子、一根橫的貫、上面一根、頂上的笠木
            if far == SMALL + 3 && near <= 3 {
                if near == 2 {
                    (1..=3).for_each(|h| col(h, LACQUER));
                }
                if near <= 2 {
                    col(4, LACQUER);
                }
                col(5, SLAB_ROOF);
            }
        }
    }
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
    /// 石台半徑
    pub w: i32,
}

impl Arena {
    /// Boss 從這裡往你面對的方向出來(石台地板上一格)
    pub fn base(&self) -> [f32; 3] {
        [self.a[0] as f32 + 0.5, (self.a[1] - 1) as f32, self.a[2] as f32 + 0.5]
    }
    /// p 站在這座石台上:圍牆以內(站在牆上也算)、上下 6 格內
    pub fn on(&self, p: [f32; 3]) -> bool {
        let b = self.base();
        (p[0] - b[0]).hypot(p[2] - b[2]) <= self.w as f32 + 0.5 && (p[1] - b[1]).abs() < 6.0
    }
    /// 祭壇叫出來的 Boss 離中心最遠幾格(不會撞進柱子和圍牆)
    pub fn leash(&self) -> f32 {
        self.w as f32 * 0.85
    }
    /// 一排數字(連線、存檔)。以前的只有四個:沒有大小,就是 SMALL
    fn nums(&self) -> [i32; 5] {
        [self.r as i32, self.a[0], self.a[1], self.a[2], self.w]
    }
    fn from_nums(v: &[i32]) -> Option<Arena> {
        let (&[r, x, y, z], w) = (v.first_chunk()?, v.get(4).copied().unwrap_or(SMALL));
        (v.len() <= 5 && (0..=SKY as i32).contains(&r) && (SMALL..=BIG).contains(&w)).then_some(Arena { r: r as usize, a: [x, y, z], w })
    }
}

/// 連線時傳給客人的
pub fn to_json(list: &[Arena]) -> Vec<[i32; 5]> {
    list.iter().map(Arena::nums).collect()
}
pub fn from_json(v: &serde_json::Value) -> Vec<Arena> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Arena::from_nums(&e.as_array()?.iter().filter_map(|x| Some(x.as_i64()? as i32)).collect::<Vec<_>>()))
        .collect()
}

/// 存檔用(黃泉那座照種子算,不存)
pub fn to_text(list: &[Arena]) -> String {
    let mut s = String::from("arena1\n");
    for o in list.iter().filter(|o| o.r != YOMI) {
        s += &format!("{}\n", o.nums().map(|n| n.to_string()).join(" "));
    }
    s
}
pub fn from_text(t: &str) -> Vec<Arena> {
    t.lines()
        .skip(1)
        .filter_map(|l| Arena::from_nums(&l.split_whitespace().filter_map(|x| x.parse().ok()).collect::<Vec<_>>()))
        .filter(|o| o.r != YOMI)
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
    (-BIG..=BIG).flat_map(|dz| (-BIG..=BIG).map(move |dx| (dx, dz, ((dx * dx + dz * dz) as f32).sqrt()))).filter(|&(_, _, d)| d <= BIG as f32 + 0.5)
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
    for dz in -BIG - 2..=BIG + 2 {
        for dx in -BIG - 2..=BIG + 2 {
            if dx * dx + dz * dz > (BIG + 2) * (BIG + 2) {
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

/// 在 (x, z) 附近(34 格內)蓋地區 r 的場地,挑最平的地方;都放不下就挑差最少的(中心在那一區才行)。w 要有 (x, z) 周圍 REACH 格的區塊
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
        let (cx, cz) = if k == 0 { (x, z) } else { (x + (rnd() * 68.0) as i32 - 34, z + (rnd() * 68.0) as i32 - 34) };
        let (rr, t) = tg.region_info(cx + OFF, cz + OFF);
        if rr as usize != r || t < 0.5 {
            continue;
        }
        let Some((lo, hi, hs)) = fit(w, tg, r, cx, cz) else { continue };
        if best.as_ref().is_none_or(|b| hi - lo < b.2) {
            best = Some((cx, cz, hi - lo, hs));
        }
        if hi - lo <= 5 {
            break;
        }
    }
    if let Some((cx, cz, _, hs)) = best {
        return Some(raise(w, r, cx, cz, hs));
    }
    // 沒有一塊完全放得下的(大約 15 張地圖就有一張):挑差最少的,水上的那幾格填起來。沒有石台主線會卡住
    let mut best: Option<(i32, i32, i32)> = None;
    for k in 0..289 {
        let (cx, cz) = (x + (k % 17 - 8) * 4, z + (k / 17 - 8) * 4);
        if tg.region_at_world(cx, cz) as usize == r {
            let n = lack(w, tg, r, cx, cz);
            if best.is_none_or(|b| n < b.2) {
                best = Some((cx, cz, n));
            }
        }
    }
    let (cx, cz, _) = best?;
    let hs = cells().map(|(dx, dz, _)| ground(w, cx + dx, cz + dz).max(WATER_LVL + 1)).collect();
    Some(raise(w, r, cx, cz, hs))
}

/// 蓋在 (cx, cz) 差多少:幾格在水上或別的地區,旁邊有岩漿、冰的更差
fn lack(w: &World, tg: &Gen, r: usize, cx: i32, cz: i32) -> i32 {
    let wide = BIG + 2;
    (-wide..=wide)
        .flat_map(|dz| (-wide..=wide).map(move |dx| (cx + dx, cz + dz, dx * dx + dz * dz)))
        .filter(|c| c.2 <= wide * wide)
        .map(|(x, z, _)| {
            let top = (WATER_LVL..CH).rev().map(|y| w.get(x, y, z)).find(|b| *b != AIR).unwrap_or(AIR);
            if matches!(top, LAVA | ICE) { 4 } else { (ground(w, x, z) <= WATER_LVL || tg.region_at_world(x, z) as usize != r) as i32 }
        })
        .sum()
}

/// 四道門的方向
const GATES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// 把沒動過的一欄削低或墊高到 to。旁邊有水、岩漿、冰的不削(會流出來)
fn grade(w: &mut World, x: i32, z: i32, to: i32) {
    let g = ground(w, x, z);
    let wet = to < g && (-1..=1).any(|a| (-1..=1).any(|b| (to..=g + 1).any(|y| matches!(w.get(x + a, y, z + b), WATER | LAVA | ICE))));
    if g <= WATER_LVL || to == g || wet {
        return;
    }
    let top = w.get(x, g, z);
    for y in to + 1..=g + 1 {
        w.set(x, y, z, AIR);
    }
    for y in g..to {
        w.set(x, y, z, DIRT);
    }
    w.set(x, to, z, top);
}

/// 在 (cx, cz) 蓋起來:石台、圍牆、柱子、祭壇、四道門的鳥居(朝出生點的那座最大),外面一圈修成斜坡
fn raise(w: &mut World, r: usize, cx: i32, cz: i32, mut hs: Vec<i32>) -> Arena {
    // 地板高度:欄的中位數(挖掉的和填起來的差不多)
    hs.sort_unstable();
    let f = hs[hs.len() / 2].min(CH - 18);
    let [floor, wall, accent] = PAL[r];
    let out = BIG + LANE;
    let cols: Vec<(i32, i32, f32, i32)> = (-out..=out)
        .flat_map(|dz| (-out..=out).map(move |dx| (dx, dz, ((dx * dx + dz * dz) as f32).sqrt())))
        .filter(|&(dx, dz, d)| d <= (BIG + SLOPE) as f32 + 0.5 || dx.abs().min(dz.abs()) <= 2)
        .map(|(dx, dz, d)| (cx + dx, cz + dz, d, ground(w, cx + dx, cz + dz)))
        .collect();
    // 長在上面的樹整棵砍掉
    for &(x, z, _, g) in cols.iter().filter(|c| c.3 > 0) {
        square::fell(w, x, g, z, &Default::default());
    }
    // 外面的斜坡:高的削低、低的墊高,一格一階
    for &(x, z, d, g) in cols.iter().filter(|c| c.2 > BIG as f32 + 0.5 && c.2 <= (BIG + SLOPE) as f32 + 0.5) {
        let k = (d - BIG as f32).ceil() as i32;
        grade(w, x, z, g.clamp(f - k, f + k));
    }
    // 門外的路:五格寬,每一格跟前一格最多差一階;走到水邊就停
    for (ux, uz) in GATES {
        let mut h = f;
        for k in BIG + 1..=BIG + LANE {
            let g = ground(w, cx + ux * k, cz + uz * k);
            if g <= WATER_LVL {
                break;
            }
            h = g.clamp(h - 1, h + 1);
            (-2..=2).for_each(|v| grade(w, cx + ux * k + uz * v, cz + uz * k + ux * v, h));
        }
    }
    for &(x, z, d, g) in cols.iter().filter(|c| c.2 <= BIG as f32 + 0.5) {
        let (dx, dz) = (x - cx, z - cz);
        // 底下填起來(低的那邊像一座台子),上面清空
        for y in (g + 1).max(1)..f {
            w.set(x, y, z, if y == f - 1 || d > BIG as f32 - 0.5 { wall } else { DIRT });
        }
        for y in f + 1..=g.max(f + 17).min(CH - 1) {
            w.set(x, y, z, AIR);
        }
        // 花紋:中間一圈、外面兩圈,八條線從祭壇通到柱子
        let ray = d > 2.5 && d < BIG as f32 - 3.0 && {
            let a = (dz as f32).atan2(dx as f32) / std::f32::consts::FRAC_PI_4 - 0.5;
            (a - a.round()).abs() * std::f32::consts::FRAC_PI_4 * d < 0.6
        };
        let ring = d <= 2.5 || (6.5..7.5).contains(&d) || (12.0..13.0).contains(&d);
        w.set(x, f, z, if ring || ray { accent } else { floor });
        // 外圈兩格高的牆,四個方向留門
        if d > BIG as f32 - 0.5 && dx.abs() > 2 && dz.abs() > 2 {
            w.set(x, f + 1, z, wall);
            w.set(x, f + 2, z, wall);
        }
    }
    // 八根大柱子:兩格見方、七格高,上面一片屋簷、一盞石燈籠
    for p in posts(BIG) {
        let (x, z) = (cx + p[0], cz + p[1]);
        for (a, b) in (-1..=2).flat_map(|a| (-1..=2).map(move |b| (a, b))) {
            let mid = (0..=1).contains(&a) && (0..=1).contains(&b);
            for y in f + 1..=f + 7 {
                if mid {
                    w.set(x + a, y, z + b, if y == f + 1 || y == f + 7 { accent } else { wall });
                }
            }
            w.set(x + a, f + 8, z + b, if mid { LACQUER } else { SLAB_ROOF });
        }
        w.set(x, f + 9, z, TOURO);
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
    // 鳥居蓋在門上:朝出生點(村子)那座最大
    let home = if cx.abs() > cz.abs() { (-cx.signum(), 0) } else { (0, -cz.signum()) };
    for (ux, uz) in GATES {
        torii(w, [cx + ux * BIG, f, cz + uz * BIG], [uz, ux], (ux, uz) == home);
    }
    Arena { r, a: [cx, f + 2, cz], w: BIG }
}

/// 八根柱子在哪(離石台中心;大石台是兩格見方那根靠 −x、−z 的角)
pub fn posts(w: i32) -> [[i32; 2]; 8] {
    std::array::from_fn(|k| {
        let a = k as f32 * std::f32::consts::FRAC_PI_4 + std::f32::consts::FRAC_PI_8;
        [a.cos(), a.sin()].map(|v| (v * (w - 2) as f32).round() as i32)
    })
}

/// 鳥居:兩根朱紅柱、一根橫的貫、上面一根、最上面黑色的笠木(兩頭多出一格)。v:柱子往哪個方向排開
fn torii(w: &mut World, [x, f, z]: [i32; 3], v: [i32; 2], big: bool) {
    // 柱子離中間幾格、柱子多高
    let (s, h) = if big { (4, 9) } else { (3, 6) };
    let mut put = |k: i32, y: i32, b: u8| w.set(x + v[0] * k, f + y, z + v[1] * k, b);
    for k in -s - 1..=s + 1 {
        put(k, h + 2, SLAB_ROOF);
        if k.abs() <= s {
            put(k, h + 1, LACQUER);
            put(k, h - 1, if k.abs() < s { LACQUER } else { AIR });
        }
    }
    put(0, h, LACQUER);
    for y in 1..=h {
        put(-s, y, LACQUER);
        put(s, y, LACQUER);
    }
}

/// 祭壇挖不壞:台子、柱子、燈籠,和台子底下那層地板
pub fn locked(list: &[Arena], [x, y, z]: [i32; 3]) -> bool {
    list.iter().any(|o| (x - o.a[0]).abs() <= 1 && (z - o.a[2]).abs() <= 1 && (o.a[1] - 2..=o.a[1] + 1).contains(&y))
}

/// 拿地區 r 的召喚石站在 p 時:Some(那座石台) = Boss 從這裡出來、也待在這座石台;Err:為什麼不行。
/// 這個地區沒有場地(找不到地方蓋)就照舊:None = 在那一區哪裡都行。
/// plan:還沒蓋好的場地會在哪(走近了才蓋)
pub fn summon_at(list: &[Arena], plan: &[Option<[i32; 2]>; 5], r: usize, n: &str, p: [f32; 3]) -> Result<Option<Arena>, String> {
    let Some(o) = list.iter().find(|o| o.r == r) else {
        return match plan.get(r).copied().flatten() {
            Some([x, z]) => {
                let (dx, dz) = (x as f32 - p[0], z as f32 - p[2]);
                Err(format!("{n}要在{}的祭壇叫出來:往{}走約 {} 格", place(r), dir8(dx, dz), dx.hypot(dz).round() as i32))
            }
            None => Ok(None),
        };
    };
    let b = o.base();
    let (dx, dz) = (b[0] - p[0], b[2] - p[2]);
    let d = (dx * dx + dz * dz).sqrt();
    if d <= NEAR && (p[1] - b[1]).abs() < 4.0 {
        return Ok(Some(*o));
    }
    if d <= o.w as f32 + 1.0 && (p[1] - b[1]).abs() < 6.0 {
        return Err(format!("走到中間的祭壇旁邊再用({n}的召喚石)"));
    }
    if r == YOMI {
        // 不在正上方就說往哪走;在旁邊就只差高度
        let flat = dx.hypot(dz);
        let go = if flat > o.w as f32 { format!("往{}走約 {} 格,", dir8(dx, dz), flat.round() as i32) } else { String::new() };
        return Err(format!("{n}要在黃泉的祭壇叫出來:{go}在地底 y = {}(小地圖上的紅色記號,旁邊的鳥居是入口)", b[1] as i32));
    }
    Err(format!("{n}要在{}的祭壇叫出來:往{}走約 {} 格(小地圖上的紅色記號)", place(r), dir8(dx, dz), d.round() as i32))
}

/// 用召喚石:創造模式在哪裡都叫得出來(站在祭壇旁邊就照樣從石台出來),生存模式照 summon_at 的規則
pub fn summon_for(creative: bool, list: &[Arena], plan: &[Option<[i32; 2]>; 5], r: usize, n: &str, p: [f32; 3]) -> Result<Option<Arena>, String> {
    let at = summon_at(list, plan, r, n, p);
    if creative { Ok(at.unwrap_or(None)) } else { at }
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
