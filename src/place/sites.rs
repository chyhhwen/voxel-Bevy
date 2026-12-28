//! 走到哪蓋到哪:村子、地城和 Boss 場地不擠在出生點旁邊,散在整個世界,第一次有人走近時才在背景蓋。
//!
//! 世界切成 CELL × CELL 的格子,每一格有兩個地方:格子中間附近一個村子(出生點那格是起始村子,開世界時就蓋好),
//! 格子角落附近一座地城。五座 Boss 場地各在自己地區的一塊裡,離出生點 400–800 格(那格就不蓋村子或地城)。
//! 位置只看種子和格子編號,蓋的時候先把那一大片地照種子生出來(改過存檔的照存檔),在一個暫用的世界裡蓋好,
//! 再把改到的方塊放進真的世界(沒載入的直接存檔)。蓋過的記在 sites.txt。
//! 以前開的世界出生點附近原本就有的地城和場地留著:場地不再另外蓋,出生點 OLD_KEEP 格內不再多挖地城。

use crate::block::*;
use crate::terrain::{Gen, OFF, PATCH, WATER_LVL};
use crate::world::{CW, Chunk, ChunkPos, World};
use crate::{arena, build, dungeon, nameless, save, square};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 格子大小:村子大約隔這麼遠
pub const CELL: i32 = 384;
/// 每個地方從格子上的點偏多少(兩邊各這麼多)
const JIT: f32 = 40.0;
/// Boss 場地附近這麼近的村子、地城不蓋
const CLEAR: f32 = 230.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Village,
    Dungeon,
    Arena(u8),
    /// 無名神社(整個世界一座,不在 `near` 裡:位置跟 `Gen` 問)
    Nameless,
    /// 鳥居裡的村子(mirror.rs;接到第九章的人走近鳥居才蓋)
    Mirror,
    /// 雲上的城(cloud.rs;接到第十章的人走進鳥居裡的村子才蓋)
    Cloud,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub kind: Kind,
    pub cell: (i32, i32),
    pub x: i32,
    pub z: i32,
}

impl Site {
    /// 記在 sites.txt 的名字
    pub fn key(&self) -> String {
        match self.kind {
            Kind::Village => format!("v {} {}", self.cell.0, self.cell.1),
            Kind::Dungeon => format!("d {} {}", self.cell.0, self.cell.1),
            Kind::Arena(r) => format!("a {r}"),
            Kind::Nameless => "n".into(),
            Kind::Mirror => "m".into(),
            Kind::Cloud => "c".into(),
        }
    }
    /// 蓋的時候會動到離 (x, z) 多遠
    pub fn reach(&self) -> i32 {
        match self.kind {
            Kind::Village => build::VILLAGE_R,
            Kind::Dungeon => dungeon::REACH + 3,
            Kind::Arena(_) => arena::REACH,
            Kind::Nameless => nameless::REACH,
            Kind::Mirror => crate::mirror::REACH,
            Kind::Cloud => crate::cloud::REACH,
        }
    }
}

fn h01(i: i32, j: i32, salt: u32, seed: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x8da6_b343) ^ (j as u32).wrapping_mul(0xd816_3841) ^ salt.wrapping_mul(0x9e37_79b9) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0
}

/// 以前開的世界出生點附近已經有地城(±HALF 格裡,房間會往外伸):這麼近的地方不再多蓋
pub const OLD_KEEP: f32 = 300.0;

/// 五座 Boss 場地預定的地方:每種地區挑一塊中心離出生點 400–800 格、最近的那塊(以前開的世界已經蓋在出生點附近的,開機時拿掉)
pub fn arena_targets(tg: &Gen) -> [Option<[i32; 2]>; 5] {
    let mut out = [None; 5];
    let n = 800 / PATCH + 2;
    for (lo, hi) in [(400.0, 800.0), (300.0, 1200.0)] {
        let mut best: [Option<(f32, [i32; 2])>; 5] = [None; 5];
        for j in -n..=n {
            for i in -n..=n {
                let (cx, cz, r) = tg.patch(i, j);
                let d = cx.hypot(cz);
                // 中心真的在這塊的深處(邊界彎彎曲曲,偶爾會被隔壁吃掉)
                let (rr, t, _) = tg.patch_at(cx, cz);
                if d < lo || d > hi || rr != r || t < 0.9 {
                    continue;
                }
                let k = r as usize;
                if best[k].is_none_or(|b| d < b.0) {
                    best[k] = Some((d, [cx.round() as i32, cz.round() as i32]));
                }
            }
        }
        for k in 0..5 {
            if out[k].is_none() {
                out[k] = best[k].map(|b| b.1);
            }
        }
    }
    out
}

/// 還沒蓋的 Boss 場地預定在哪:以前開的世界在出生點附近已經有的不再另外蓋
pub fn plan(tg: &Gen, built: &[arena::Arena]) -> [Option<[i32; 2]>; 5] {
    let mut out = arena_targets(tg);
    for a in built {
        // 無名神社也記在 built 裡(arena::SKY),它不是這五座
        if let Some(p) = out.get_mut(a.r) {
            *p = None;
        }
    }
    out
}

/// 這張地圖適合開新世界嗎:五座 Boss 石台都有地方,村子旁邊釣得到魚,洞口、黃泉的鳥居、地城、別的村子都走得到。
/// 大約一半的地圖過關(tests 的 survey_random_maps 量得到)
pub fn good(tg: &Gen) -> bool {
    let from0 = |x: i32, z: i32| (x as f32).hypot(z as f32);
    let targets = arena_targets(tg);
    let sites = near(tg.seed, &targets, 0.0, 0.0, 420.0);
    let deep = |x: i32, z: i32| tg.height_g(x + OFF, z + OFF) <= WATER_LVL - 2;
    let r = 13;
    targets.iter().all(Option::is_some)
        && sites.iter().any(|s| s.kind == Kind::Village)
        && sites.iter().any(|s| s.kind == Kind::Dungeon && from0(s.x, s.z) <= 330.0)
        && (-20..=20).any(|b| (-20..=20).any(|a| deep(a * 2, b * 2)))
        && tg.yomi().is_some_and(|y| from0(y.door()[0], y.door()[1]) <= 260.0)
        && (-r..=r).any(|b| (-r..=r).any(|a| from0(a * CW + 8, b * CW + 8) <= 200.0 && tg.hole((a, b)).is_some()))
}

/// 新世界抽一張地圖:從 s 開始一張一張試,第一張適合的就是它(一張大約 25 毫秒)
pub fn pick(mut s: u32) -> u32 {
    for _ in 0..40 {
        if good(&Gen::new(s)) {
            return s;
        }
        s = s.wrapping_mul(0x9e37_79b9).wrapping_add(0x7f4a_7c15);
    }
    crate::SEED
}

/// 格子 (i, j) 裡的村子和地城(靠近 Boss 場地的不算)
pub fn in_cell(seed: u32, targets: &[Option<[i32; 2]>; 5], i: i32, j: i32) -> Vec<Site> {
    let mut out = Vec::new();
    let clear = |x: f32, z: f32| targets.iter().flatten().all(|t| (t[0] as f32 - x).hypot(t[1] as f32 - z) >= CLEAR);
    let jit = |salt: u32| (h01(i, j, salt, seed) - 0.5) * 2.0 * JIT;
    if (i, j) != (0, 0) {
        let (x, z) = ((i * CELL) as f32 + jit(1), (j * CELL) as f32 + jit(2));
        if clear(x, z) {
            out.push(Site { kind: Kind::Village, cell: (i, j), x: x.round() as i32, z: z.round() as i32 });
        }
    }
    let (x, z) = ((i * CELL + CELL / 2) as f32 + jit(3), (j * CELL + CELL / 2) as f32 + jit(4));
    if clear(x, z) {
        out.push(Site { kind: Kind::Dungeon, cell: (i, j), x: x.round() as i32, z: z.round() as i32 });
    }
    out
}

/// 離 (x, z) dist 格內的地方,近的先
pub fn near(seed: u32, targets: &[Option<[i32; 2]>; 5], x: f32, z: f32, dist: f32) -> Vec<Site> {
    let mut out: Vec<(f32, Site)> = Vec::new();
    let c = CELL as f32;
    for j in ((z - dist) / c).floor() as i32 - 1..=((z + dist) / c).floor() as i32 + 1 {
        for i in ((x - dist) / c).floor() as i32 - 1..=((x + dist) / c).floor() as i32 + 1 {
            for s in in_cell(seed, targets, i, j) {
                out.push(((s.x as f32 - x).hypot(s.z as f32 - z), s));
            }
        }
    }
    for (r, t) in targets.iter().enumerate() {
        if let Some([tx, tz]) = *t {
            out.push(((tx as f32 - x).hypot(tz as f32 - z), Site { kind: Kind::Arena(r as u8), cell: (0, 0), x: tx, z: tz }));
        }
    }
    out.retain(|o| o.0 <= dist);
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|o| o.1).collect()
}

/// 這個村子有沒有五重塔(沒有的是庭園)
fn has_tower(seed: u32, cell: (i32, i32)) -> bool {
    h01(cell.0, cell.1, 5, seed) < 0.4
}

/// 起始村子叫什麼(每張地圖都一樣:主線的村民住在這裡)
pub const HOME_NAME: &str = "櫻花村";
const NAMES: [&str; 24] = [
    "朝霧", "夕暮", "月見", "花見", "楓葉", "竹音", "雪見", "螢火", "青葉", "石燈", "鶴舞", "風鈴", "白鷺", "水車", "松風", "藤花", "梅香", "桔梗", "紅葉", "千鳥",
    "夜雨", "星見", "麥浪", "柿子",
];
/// 村子的名字:k = 0 是起始村子,其他照蓋好的順序(villages.txt;房主送給客人的清單也是這個順序)。
/// 每張地圖的順序不同,用完 24 個才會重複(後面加號碼)
pub fn village_name(seed: u32, k: usize) -> String {
    let Some(t) = style_no(seed, k).checked_sub(1) else { return HOME_NAME.into() };
    let again = (k - 1) / NAMES.len();
    if again == 0 { format!("{}村", NAMES[t]) } else { format!("{}村 {}", NAMES[t], again + 1) }
}
/// 第 k 個村子是哪一種(style::STYLES 的第幾列:0 櫻花,其他是 NAMES 的順序 + 1)
pub fn style_no(seed: u32, k: usize) -> usize {
    let Some(i) = k.checked_sub(1) else { return 0 };
    let n = NAMES.len();
    // 跟 24 互質的間隔:24 個剛好各輪到一次
    let step = [1, 5, 7, 11, 13, 17, 19, 23][(seed as usize / n) % 8];
    1 + (seed as usize % n + i % n * step) % n
}
pub fn style(seed: u32, k: usize) -> &'static crate::style::Style {
    &crate::style::STYLES[style_no(seed, k)]
}

/// 村子的安全區跟著村子的清單走(客人的清單是房主送的);走進村子時說出名字
pub fn zones(
    mut world: bevy::prelude::ResMut<World>,
    mut story: bevy::prelude::ResMut<crate::Story>,
    mut inv: bevy::prelude::ResMut<crate::ui::Inv>,
    terrain: bevy::prelude::Res<crate::Terrain>,
    me: bevy::prelude::Single<&crate::Me>,
) {
    let mid = |v: &[i32; 3]| [v[0] as f32 + 0.5, v[2] as f32 + 0.5];
    if world.safe.len() != story.villages.len() + 1 || !story.villages.iter().zip(&world.safe[1..]).all(|(v, s)| mid(v) == *s) {
        world.safe = std::iter::once([0.5, 0.5]).chain(story.villages.iter().map(mid)).collect();
        story.here = None;
    }
    // 面板開著(剛開始選職業)先不說,關掉了才看得到
    if inv.open || !me.ready {
        return;
    }
    let p = me.body.pos;
    let far = |c: &[f32; 2]| (p[0] - c[0]).hypot(p[2] - c[1]);
    // 站在邊上走來走去不會一直說:走遠一點才算離開
    if story.here.is_some_and(|k| world.safe.get(k).is_some_and(|c| far(c) < crate::mobs::SAFE_R + 8.0)) {
        return;
    }
    story.here = world.safe.iter().position(|c| far(c) < crate::mobs::SAFE_R);
    if let Some(k) = story.here {
        let n = village_name(terrain.0.seed, k);
        inv.toast(if story.peace { n } else { format!("{n} · 村子裡怪物進不來") });
    }
}

/// 蓋好的結果:記下什麼(村子 x, y, z 和蓋了哪幾棟 · 地城 · 場地;None = 找不到地方)
#[derive(Clone, Debug)]
pub enum Made {
    /// 鳥居裡的村子(不用記,位置是固定的)
    Mirror,
    Cloud,
    Village(square::Square, Vec<build::Lot>),
    Dungeon(Option<dungeon::Dun>),
    Arena(Option<arena::Arena>),
}

/// 背景蓋完交回來的:改到的方塊(每個區塊:格子編號 → 方塊)和箱子
pub struct Out {
    pub site: Site,
    pub made: Made,
    pub edits: Vec<(ChunkPos, Vec<(u32, u8)>)>,
    /// 改到的區塊裡還沒存過檔的,蓋好的整塊:沒載入的話直接拿去存,不用在主執行緒再照種子生一次
    pub fresh: HashMap<ChunkPos, Chunk>,
    pub chests: Vec<([i32; 3], Box<[crate::items::Slot; crate::items::CHEST_SLOTS]>)>,
    pub ms: f32,
}

/// 在 (x, z) 蓋第 k 個村子:地面照地區;出生點那個一定有塔、鋪草
pub fn raise_village(w: &mut World, tg: &Gen, x: i32, z: i32, k: usize) -> (square::Square, Vec<build::Lot>) {
    let top = match tg.region_at_world(x, z) {
        _ if k == 0 => GRASS,
        2 => SAND,
        3 => BASALT,
        4 => SNOWB,
        _ => GRASS,
    };
    let cell = [x, z].map(|v| (v as f32 / CELL as f32).round() as i32);
    square::build(w, x, z, k, k == 0 || has_tower(tg.seed, (cell[0], cell[1])), top, tg.seed)
}

/// 在暫用的世界裡蓋一個地方(背景執行緒用)。dir:存檔資料夾(改過的區塊照存檔);nth:村子的話是第幾個(`village_name` 的編號)
pub fn make(site: Site, tg: &Gen, dir: &Path, nth: usize) -> Out {
    let t0 = std::time::Instant::now();
    let seed = tg.seed;
    let mut w = World::default();
    let rr = site.reach() + 3;
    let (c0, c1) = ((site.x - rr).div_euclid(CW), (site.x + rr).div_euclid(CW));
    let (d0, d1) = ((site.z - rr).div_euclid(CW), (site.z + rr).div_euclid(CW));
    let mut before: HashMap<ChunkPos, Vec<u8>> = HashMap::new();
    // 本來就有的箱子(以前的人放的):內容不歸我們管
    let mut mine: HashSet<(ChunkPos, u16)> = HashSet::new();
    let mut unsaved: HashSet<ChunkPos> = HashSet::new();
    for cz in d0..=d1 {
        for cx in c0..=c1 {
            if !save::has_chunk(dir, (cx, cz)) {
                unsaved.insert((cx, cz));
            }
            let c = save::load(dir, tg, (cx, cz));
            before.insert((cx, cz), c.blocks.clone());
            mine.extend(c.chests.keys().map(|&i| ((cx, cz), i)));
            w.chunks.insert((cx, cz), c);
        }
    }
    let made = match site.kind {
        Kind::Village => {
            let (sq, lots) = raise_village(&mut w, tg, site.x, site.z, nth);
            Made::Village(sq, lots)
        }
        Kind::Dungeon => Made::Dungeon(dungeon::build_near(&mut w, tg, seed, site.x, site.z)),
        Kind::Arena(r) => Made::Arena(arena::build_at(&mut w, tg, seed, r as usize, site.x, site.z)),
        Kind::Nameless => Made::Arena(Some(nameless::build(&mut w, &tg.nameless()))),
        Kind::Mirror => {
            let sq = save::load_text(dir, "squares.txt").map(|t| square::from_text(&t)).unwrap_or_default();
            if let Some(q) = sq.iter().find(|q| q.k == 0) {
                let mut home = World::default();
                let r = crate::mirror::REACH;
                for cz in (q.z - r).div_euclid(CW)..=(q.z + r).div_euclid(CW) {
                    for cx in (q.x - r).div_euclid(CW)..=(q.x + r).div_euclid(CW) {
                        home.chunks.insert((cx, cz), save::load(dir, tg, (cx, cz)));
                    }
                }
                crate::mirror::build(&mut w, &home, q, &crate::ruin::Ruin::load(save::load_text(dir, "ruin.txt")).list);
            }
            Made::Mirror
        }
        Kind::Cloud => {
            crate::cloud::build(&mut w);
            Made::Cloud
        }
    };
    let mut edits = Vec::new();
    let mut chests = Vec::new();
    let mut fresh = HashMap::new();
    for (cp, c) in std::mem::take(&mut w.chunks) {
        for (i, s) in c.chests.iter().filter(|(i, _)| !mine.contains(&(cp, **i))) {
            let (lx, y, lz) = Chunk::cell(*i as usize);
            chests.push(([cp.0 * CW + lx, y, cp.1 * CW + lz], s.clone()));
        }
        let e: Vec<(u32, u8)> = c.blocks.iter().zip(&before[&cp]).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, _))| (i as u32, *a)).collect();
        if !e.is_empty() {
            edits.push((cp, e));
            if unsaved.contains(&cp) {
                fresh.insert(cp, c);
            }
        }
    }
    edits.sort_by_key(|e| e.0);
    chests.sort_by_key(|c| c.0);
    Out { site, made, edits, fresh, chests, ms: t0.elapsed().as_secs_f32() * 1000.0 }
}

/// 蓋過的地方、村子的位置、正在背景蓋的那一個
#[derive(bevy::prelude::Resource, Default)]
pub struct Sites {
    pub done: HashSet<String>,
    pub villages: Vec<[i32; 3]>,
    pub job: Option<Task<Out>>,
    pub wait: f32,
    /// 附近該蓋的都蓋好了(載入畫面看這個)
    pub idle: bool,
}

impl Sites {
    pub fn load(dir: &Path) -> Sites {
        let mut done: HashSet<String> = save::load_text(dir, "sites.txt").map(|t| t.lines().skip(1).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()).unwrap_or_default();
        // 記著蓋過、其實沒蓋出來的石台:走近了再蓋一次
        let arenas = save::load_text(dir, "arenas.txt").map(|t| arena::from_text(&t)).unwrap_or_default();
        done.retain(|k| k.strip_prefix("a ").and_then(|r| r.parse::<usize>().ok()).is_none_or(|r| arenas.iter().any(|a| a.r == r)));
        let villages = save::load_text(dir, "villages.txt").map(|t| cells_from(&t)).unwrap_or_default();
        Sites { done, villages, job: None, wait: 0.0, idle: false }
    }
    fn save(&self, dir: &Path) {
        let mut keys: Vec<&String> = self.done.iter().collect();
        keys.sort();
        let t = std::iter::once("sites1".to_string()).chain(keys.into_iter().cloned()).collect::<Vec<_>>().join("\n") + "\n";
        save::text_later(dir, "sites.txt", t);
        save::text_later(dir, "villages.txt", cells_text(&self.villages));
    }
}

/// 一行一個位置「x y z」(村子、還沒開過的寶箱)
pub fn cells_text(l: &[[i32; 3]]) -> String {
    l.iter().map(|v| format!("{} {} {}\n", v[0], v[1], v[2])).collect()
}
pub fn cells_from(t: &str) -> Vec<[i32; 3]> {
    t.lines()
        .filter_map(|l| {
            let v: Vec<i32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            (v.len() == 3).then(|| [v[0], v[1], v[2]])
        })
        .collect()
}

/// 有人(自己或客人)離還沒蓋的地方這麼近就開始蓋:看得到的範圍再多一個地方的大小,再多一點跑過去的時間
pub fn trigger(site: &Site, view: i32) -> f32 {
    (view * CW + site.reach() + 96) as f32
}

/// 下一個要蓋的:離 who 裡任何一個人夠近、還沒蓋的,最近的那個
/// built:蓋好的 Boss 場地(蓋好的不在 targets 裡,旁邊一樣不蓋村子和地城);view:可視距離(區塊);keep:離出生點這麼近的不蓋(以前開的世界出生點附近已經有地城了,別挖到一起)
pub fn next(done: &HashSet<String>, seed: u32, targets: &[Option<[i32; 2]>; 5], built: &[[i32; 2]], who: &[[f32; 3]], view: i32, keep: f32) -> Option<Site> {
    let mut best: Option<(f32, Site)> = None;
    // 場地會從預定的地方挪開一點去找平地
    let by = |s: &Site| matches!(s.kind, Kind::Village | Kind::Dungeon) && built.iter().any(|b| ((s.x - b[0]) as f32).hypot((s.z - b[1]) as f32) < CLEAR - 50.0);
    for p in who {
        for s in near(seed, targets, p[0], p[2], (view * CW + 200) as f32) {
            let d = (s.x as f32 - p[0]).hypot(s.z as f32 - p[2]);
            if crate::terrain::beyond(s.x, s.z) || d > trigger(&s, view) || done.contains(&s.key()) || (s.x as f32).hypot(s.z as f32) < keep || by(&s) {
                continue;
            }
            if best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, s));
            }
        }
    }
    best.map(|b| b.1)
}

/// 每一幀:蓋好的放進世界;沒在蓋就看看附近有沒有該蓋的
pub fn tick(
    time: bevy::prelude::Res<bevy::prelude::Time>,
    stage: bevy::prelude::Res<crate::Stage>,
    mut sites: bevy::prelude::ResMut<Sites>,
    mut world: bevy::prelude::ResMut<World>,
    mut chunks: bevy::prelude::ResMut<crate::Chunks>,
    mut story: bevy::prelude::ResMut<crate::Story>,
    saves: bevy::prelude::Res<crate::Saves>,
    terrain: bevy::prelude::Res<crate::Terrain>,
    net: bevy::prelude::Res<crate::mp::Net>,
    view: bevy::prelude::Res<crate::view::View>,
    me: bevy::prelude::Single<&crate::Me>,
) {
    if net.guest() || saves.frozen {
        return;
    }
    if let Some(task) = sites.job.as_mut() {
        let Some(out) = block_on(poll_once(task)) else { return };
        sites.job = None;
        // 背景可能正在讀這幾塊(讀到的是沒蓋的):不要了,改好再讀一次
        for (cp, _) in &out.edits {
            chunks.loads.remove(cp);
        }
        put(&mut sites, &mut world, &mut story, &saves.dir, &terrain.0, out);
        // 還沒進遊戲:一個接一個蓋完,不用隔半秒
        if *stage != crate::Stage::Play {
            sites.wait = 0.0;
        }
        return;
    }
    sites.wait -= time.delta_secs();
    if sites.wait > 0.0 || !me.ready {
        return;
    }
    sites.wait = 0.5;
    let mut who = vec![me.body.pos];
    who.extend(net.players.iter().map(|o| o.p));
    let old = story.dungeons.iter().any(|d| d.e[0].abs() < dungeon::HALF && d.e[2].abs() < dungeon::HALF);
    let keep = if old { OLD_KEEP } else { 0.0 };
    let far = view.dist.max(crate::VIEW);
    let sky = terrain.0.nameless();
    let sky = Site { kind: Kind::Nameless, cell: (0, 0), x: sky.x, z: sky.z };
    let sky = (!sites.done.contains(&sky.key()) && who.iter().any(|p| (sky.x as f32 - p[0]).hypot(sky.z as f32 - p[2]) <= trigger(&sky, far))).then_some(sky);
    let built: Vec<[i32; 2]> = story.arenas.iter().filter(|a| a.r < 5).map(|a| [a.a[0], a.a[2]]).collect();
    let site = next(&sites.done, terrain.0.seed, &story.plan, &built, &who, far, keep).or(sky);
    let deep = Site { kind: Kind::Mirror, cell: (0, 0), x: crate::mirror::X, z: crate::mirror::Z };
    let site = site.or((story.want_mirror && !sites.done.contains(&deep.key())).then_some(deep));
    let high = Site { kind: Kind::Cloud, cell: (0, 0), x: crate::cloud::X, z: crate::cloud::Z };
    let site = site.or((story.want_cloud && !sites.done.contains(&high.key())).then_some(high));
    sites.idle = site.is_none();
    let Some(site) = site else { return };
    let tg: Arc<Gen> = terrain.0.clone();
    let dir: PathBuf = saves.dir.clone();
    let nth = sites.villages.len() + 1;
    sites.job = Some(AsyncComputeTaskPool::get().spawn(async move { make(site, &tg, &dir, nth) }));
}

/// 把背景蓋好的放進世界:載入的區塊直接改(會重畫),沒載入的照存檔(或種子)讀出來、改好、存檔
pub fn put(sites: &mut Sites, world: &mut World, story: &mut crate::Story, dir: &Path, tg: &Gen, mut out: Out) {
    let t0 = std::time::Instant::now();
    let mut saved = 0;
    world.free = true;
    for (cp, e) in &out.edits {
        if world.chunks.contains_key(cp) {
            for &(i, b) in e {
                let (lx, y, lz) = Chunk::cell(i as usize);
                world.set(cp.0 * CW + lx, y, cp.1 * CW + lz, b);
            }
            world.wake_chunk(*cp);
            continue;
        }
        // 到現在還是沒存過:背景做好的就是它
        if let Some(c) = out.fresh.remove(cp)
            && !save::has_chunk(dir, *cp)
        {
            save::chunk_later(dir, *cp, c);
            saved += 1;
            continue;
        }
        let mut c = save::load(dir, tg, *cp);
        for &(i, b) in e {
            c.blocks[i as usize] = b;
            c.flow[i as usize] = 0;
            c.deep |= Chunk::cell(i as usize).1 < 0;
        }
        c.dirty = true;
        for (p, s) in &out.chests {
            let (q, lx, lz) = crate::world::split(p[0], p[2]);
            if q == *cp {
                c.chests.insert(crate::world::Chunk::idx(lx, p[1], lz) as u16, s.clone());
            }
        }
        save::chunk_later(dir, *cp, c);
        saved += 1;
    }
    for (p, s) in &out.chests {
        if world.loaded(p[0], p[2])
            && let Some(c) = world.chest_mut(p[0], p[1], p[2])
        {
            *c = **s;
            world.chest_changed(p[0], p[1], p[2]);
        }
    }
    // 載入中的區塊也馬上存:下面會記成「蓋過了」,不能等自動存檔(中途當掉就變成記了卻沒蓋)。
    // 交給背景寫也一樣:照順序寫,區塊一定比 sites.txt 先寫完
    for (cp, _) in &out.edits {
        if let Some(c) = world.chunks.get_mut(cp) {
            save::chunk_later(dir, *cp, c.clone());
            c.dirty = false;
            saved += 1;
        }
    }
    world.free = false;
    sites.done.insert(out.site.key());
    let what = match &out.made {
        Made::Village(sq, lots) => {
            sites.villages.push([sq.x, sq.y, sq.z]);
            story.homes.extend(lots);
            story.squares.push(*sq);
            save::text_later(dir, "homes.txt", build::lots_text(&story.homes));
            save::text_later(dir, "squares.txt", square::to_text(&story.squares));
            format!("村子 {} 棟 {sq:?}", lots.len())
        }
        Made::Mirror => "鳥居裡的村子".to_string(),
        Made::Cloud => "雲上的城".to_string(),
        Made::Dungeon(d) => {
            if let Some(d) = d {
                story.dungeons.push(*d);
                save::text_later(dir, "dungeons.txt", dungeon::to_text(&story.dungeons));
                story.sealed.push(d.t);
                save::text_later(dir, "sealed.txt", cells_text(&story.sealed));
            }
            format!("地城 {d:?}")
        }
        Made::Arena(a) => {
            if let Some(a) = a {
                story.arenas.push(*a);
                save::text_later(dir, "arenas.txt", arena::to_text(&story.arenas));
            }
            format!("Boss 場地 {a:?}")
        }
    };
    story.villages = sites.villages.clone();
    story.ver += 1;
    sites.save(dir);
    bevy::log::info!(
        "蓋好了 {}:{what},背景 {:.0} ms,放進世界 {:.0} ms(改了 {} 個區塊,存了 {saved} 個)",
        out.site.key(),
        out.ms,
        t0.elapsed().as_secs_f32() * 1000.0,
        out.edits.len()
    );
}
