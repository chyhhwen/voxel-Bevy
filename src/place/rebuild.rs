//! 重蓋舊村子:沒有 `Square` 的村子(1.5.0 以前蓋的)照新的樣子重蓋。開遊戲、還沒讀存檔之前做,做完才進遊戲,
//! 所以不用管有沒有載入、連線的客人看到什麼。
//!
//! 不在原本的世界上改:整個世界抄一份到 main-new,在那邊改好,再跟 main 換名字。原本的世界一個檔都不動,留成 main-old-1、
//! main-old-2……(跟換世界時一樣)。中途當掉、硬碟滿了,main 都還是原本那個。
//!
//! 動到的每一欄(新村子的平地和邊坡、舊房子周圍)從地面下 `DEEP` 格往上換成「照種子生的地 + 新村子」。
//! 原本那裡的東西收進廣場旁邊的箱子:箱子裡的、掉在地上的照舊,自己蓋的拆成方塊;舊村子自己的房子不算。更深的地方不動。

use crate::block::*;
use crate::build::{self, Lot};
use crate::farm::{CROP_ITEM0, SEED0};
use crate::items::{self, CHEST_SLOTS, Id, Slot};
use crate::square::{self, Square};
use crate::terrain::Gen;
use crate::world::{CH, CW, Chunk, ChunkPos, World};
use crate::{save, savegame, sites};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::Path;

/// 地面下幾格以上算村子的範圍
const DEEP: i32 = 8;
/// 沒寫完的新世界放這裡;squares.txt 最後才寫,有它就是寫完了
const TMP: &str = "main-new";

/// top:saves 資料夾。有舊村子就重蓋,回傳開場要跟玩家說的話
pub fn run(top: &Path) -> Option<String> {
    let (dir, tmp) = (top.join("main"), top.join(TMP));
    if !dir.exists() && tmp.join("squares.txt").exists() {
        // 上次剛好在換名字的中間當掉
        return match std::fs::rename(&tmp, &dir) {
            Ok(()) => Some("村子照新的樣子重蓋好了".into()),
            Err(e) => Some(format!("重蓋好的世界換不過來:{e}")),
        };
    }
    let old = old_villages(&dir);
    if old.is_empty() {
        return None;
    }
    let t0 = std::time::Instant::now();
    Some(match redo(&dir, &tmp, &old) {
        Ok((kept, chests)) => {
            eprintln!("重蓋了 {} 個村子,{} 個箱子,{:.0} ms", old.len(), chests, t0.elapsed().as_secs_f32() * 1000.0); // 這時候紀錄(log)還沒開始
            let name = kept.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let got = if chests > 0 { "原本放在村子裡的東西收在廣場旁邊的箱子。" } else { "" };
            format!("{} 個村子照新的樣子重蓋好了。{got}原本的世界整份留在 saves/{name}", old.len())
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            format!("村子這次沒有重蓋,世界還是原本的樣子,下次開遊戲再試:{e}")
        }
    })
}

/// 還沒重蓋的村子:(第幾個, 中心 x, z)。第 0 個是出生點那個
fn old_villages(dir: &Path) -> Vec<(usize, i32, i32)> {
    if !["player.txt", "npcs.txt"].iter().any(|f| dir.join(f).exists()) {
        return Vec::new(); // 還沒開過的世界
    }
    let cells = save::load_text(dir, "villages.txt").map(|t| sites::cells_from(&t)).unwrap_or_default();
    let have: HashSet<usize> = squares(dir).iter().map(|s| s.k).collect();
    std::iter::once([0, 0, 0]).chain(cells).enumerate().filter(|(k, _)| !have.contains(k)).map(|(k, v)| (k, v[0], v[2])).collect()
}
fn squares(dir: &Path) -> Vec<Square> {
    save::load_text(dir, "squares.txt").map(|t| square::from_text(&t)).unwrap_or_default()
}

/// 抄一份、重蓋、換過去。回傳原本的世界留在哪、放了幾個箱子
fn redo(dir: &Path, tmp: &Path, old: &[(usize, i32, i32)]) -> io::Result<(std::path::PathBuf, usize)> {
    if tmp.exists() {
        std::fs::remove_dir_all(tmp)?;
    }
    std::fs::create_dir_all(tmp)?;
    for e in std::fs::read_dir(dir)? {
        // 每天的備份跟著原本的世界:用舊的一塊補新的世界會接不起來
        let from = e?.path();
        if from.is_file()
            && let Some(name) = from.file_name()
        {
            std::fs::copy(&from, tmp.join(name))?;
        }
    }
    let tg = Gen::new(savegame::seed_of(tmp, None));
    let homes = save::load_text(tmp, "homes.txt").map(|t| build::lots_from(&t)).unwrap_or_default();
    let mut drops = save::load_drops(tmp);
    // 村子之間隔 300 格以上,不會動到同一塊
    let done: Vec<Village> = std::thread::scope(|s| {
        let jobs: Vec<_> = old.iter().map(|&v| s.spawn({ let (tg, homes, drops) = (&tg, &homes, &drops); move || village(tmp, tg, v, homes, drops) })).collect();
        jobs.into_iter().map(|j| j.join().expect("重蓋村子")).collect()
    });
    let mut chests = 0;
    for v in &done {
        chests += v.chests;
        for (cp, c) in v.w.chunks.iter().filter(|(_, c)| c.dirty) {
            save::save_chunk(tmp, *cp, c)?;
        }
    }

    // 村子和房子的清單:重蓋的換掉,其他的照舊
    let mut cells = save::load_text(tmp, "villages.txt").map(|t| sites::cells_from(&t)).unwrap_or_default();
    let mut sq = squares(tmp);
    let mut lots = homes;
    lots.retain(|l| !old.iter().any(|&(_, x, z)| here(l, x, z)));
    for v in &done {
        if let Some(c) = v.sq.k.checked_sub(1).and_then(|k| cells.get_mut(k)) {
            *c = [v.sq.x, v.sq.y, v.sq.z];
        }
        lots.extend(&v.lots);
        sq.push(v.sq);
    }
    save::save_text(tmp, "homes.txt", &build::lots_text(&lots))?;
    if !cells.is_empty() {
        save::save_text(tmp, "villages.txt", &sites::cells_text(&cells))?;
    }

    // 有位置的東西:掉在地上的已經收進箱子;人和寵物站的地方不能站了就搬到廣場;祠拆掉了就從清單拿掉
    let spot = |p: [f32; 3]| -> Option<[f32; 3]> { done.iter().find_map(|v| v.moved(p)) };
    if drops.iter().any(|d| done.iter().any(|v| v.has(d.1))) {
        drops.retain(|d| !done.iter().any(|v| v.has(d.1)));
        save::save_text(tmp, "drops.txt", &save::drops_text(&drops))?;
    }
    if let Some(mut p) = save::load_player(tmp)
        && let Some(q) = spot([p[0], p[1], p[2]])
    {
        p[..3].copy_from_slice(&q);
        save::save_text(tmp, "player.txt", &save::player_text(p))?;
    }
    if let Some(t) = save::load_pets(tmp) {
        // 一行一隻:第 1–3 個字是在哪,第 8–10 個是叫牠待著的地方
        let line = |l: &str| {
            let mut v: Vec<String> = l.splitn(14, ' ').map(String::from).collect();
            for i in if v.len() == 14 { [1, 8].as_slice() } else { &[] } {
                let p: Vec<f32> = v[*i..i + 3].iter().filter_map(|x| x.parse().ok()).collect();
                if let Some(q) = <[f32; 3]>::try_from(p).ok().and_then(spot) {
                    v.splice(*i..i + 3, q.map(|x| x.to_string()));
                }
            }
            v.join(" ") + "\n"
        };
        save::save_text(tmp, "pets.txt", &t.lines().map(line).collect::<String>())?;
    }
    if let Some(t) = save::load_text(tmp, "shrines.txt") {
        let mut l = crate::shrine::from_text(&t);
        l.retain(|s| !done.iter().any(|v| v.has(s.p.map(|c| c as f32 + 0.5))));
        save::save_text(tmp, "shrines.txt", &crate::shrine::to_text(&l))?;
    }
    // 村民重新找地方站;住戶換了一批,以前幫過誰的忙不算
    if old.iter().any(|v| v.0 == 0) {
        let _ = std::fs::remove_file(tmp.join("npcs.txt"));
    }
    if let Some(t) = save::load_text(tmp, "quests.txt") {
        let mut q = crate::village::Quests::from_text(&t);
        q.folk.retain(|id, _| *id >= crate::style::GEM0);
        save::save_text(tmp, "quests.txt", &q.to_text())?;
    }
    save::save_text(tmp, "squares.txt", &square::to_text(&sq))?;
    Ok((savegame::swap_in(tmp, dir)?.unwrap_or_default(), chests))
}

/// 這一棟是不是中心 (x, z) 那個村子的
fn here(l: &Lot, x: i32, z: i32) -> bool {
    (l.x - x).abs().max((l.z - z).abs()) <= build::VILLAGE_R
}

/// 重蓋好的一個村子
struct Village {
    sq: Square,
    lots: Vec<Lot>,
    /// 動到的每一欄 → 從哪個高度往上
    cols: HashMap<(i32, i32), i32>,
    w: World,
    chests: usize,
}

impl Village {
    /// 這個位置在動到的範圍裡嗎
    fn has(&self, p: [f32; 3]) -> bool {
        let [x, y, z] = p.map(|v| v.floor() as i32);
        self.cols.get(&(x, z)).is_some_and(|&lo| y >= lo)
    }
    /// 站在範圍裡、可是那裡現在不能站(在牆裡、腳下空了):改站到廣場
    fn moved(&self, p: [f32; 3]) -> Option<[f32; 3]> {
        let [x, y, z] = p.map(|v| (v + 0.01).floor() as i32);
        let hard = |y: i32| solid(self.w.get(x, y, z));
        if !self.has(p) || (!hard(y) && !hard(y + 1) && (hard(y - 1) || hard(y - 2))) {
            return None;
        }
        let [x, z] = self.sq.at(0, 3);
        Some([x as f32 + 0.5, self.sq.y as f32, z as f32 + 0.5])
    }
}

fn village(dir: &Path, tg: &Gen, (k, x, z): (usize, i32, i32), homes: &[Lot], drops: &[(Slot, [f32; 3])]) -> Village {
    let r = build::VILLAGE_R + 3;
    let area: Vec<ChunkPos> = ((z - r).div_euclid(CW)..=(z + r).div_euclid(CW)).flat_map(|b| ((x - r).div_euclid(CW)..=(x + r).div_euclid(CW)).map(move |a| (a, b))).collect();
    // now 現在的世界、seed 照種子生的、new 照種子生的地上蓋好新村子
    let (mut now, mut seed, mut new) = (World::default(), World::default(), World::default());
    for &cp in &area {
        now.chunks.insert(cp, save::load(dir, tg, cp));
        let c = tg.generate(cp);
        seed.chunks.insert(cp, c.clone());
        new.chunks.insert(cp, c);
    }
    let (sq, lots) = sites::raise_village(&mut new, tg, x, z, k);

    let mut old: Vec<Lot> = homes.iter().filter(|l| here(l, x, z)).copied().collect();
    // 還沒有 homes.txt 的時候蓋的:照樣子找。可能找到玩家用藍圖蓋的,所以那些方塊也還
    let known = !old.is_empty();
    if !known {
        old = guess(&now, x, z);
    }
    let mut ours: HashMap<[i32; 3], u8> = HashMap::new();
    // 舊房子周圍的每一欄 → 房子的地面多高(蓋在山坡上的,地面挖低過)
    let mut around: HashMap<(i32, i32), i32> = HashMap::new();
    for l in &old {
        if known {
            ours.extend(build::cells_of(l).into_iter().map(|(x, y, z, b)| ([x, y, z], b)));
        }
        let (x0, x1, z0, z1) = build::plan_rect(l.k, l.x, l.z, l.r);
        for (x, z) in (z0 - 3..=z1 + 3).flat_map(|z| (x0 - 3..=x1 + 3).map(move |x| (x, z))) {
            let y = around.entry((x, z)).or_insert(CH);
            *y = l.y.min(*y);
        }
    }

    // 動到哪些欄
    let mut cols: HashMap<(i32, i32), i32> = HashMap::new();
    for z in z - r..=z + r {
        for x in x - r..=x + r {
            let first = (1..CH).find(|&y| new.get(x, y, z) != seed.get(x, y, z));
            if first.is_some() || around.contains_key(&(x, z)) || square::level(&sq, x, z) {
                let ground = (1..CH).rev().find(|&y| solid(seed.get(x, y, z)) && !leafy(seed.get(x, y, z)) && !trunk(seed.get(x, y, z))).unwrap_or(1);
                cols.insert((x, z), (first.unwrap_or(CH).min(ground).min(around.get(&(x, z)).copied().unwrap_or(CH)) - DEEP).max(1));
            }
        }
    }

    // 換過去,原本的東西收起來
    let mut mine: Vec<Slot> = Vec::new();
    let mut blocks: BTreeMap<Id, u32> = BTreeMap::new();
    let mut order: Vec<_> = cols.iter().map(|(&c, &lo)| (c, lo)).collect();
    order.sort_unstable();
    for ((x, z), lo) in order {
        for y in lo..CH {
            let (b, n, s) = (now.get(x, y, z), new.get(x, y, z), seed.get(x, y, z));
            if is_chest(b) {
                mine.extend(now.take_chest(x, y, z).into_iter().flatten().filter(|s| !s.is_empty()));
            }
            let same = ours.get(&[x, y, z]).is_some_and(|&o| o == b || is_door(o) && is_door(b));
            // 舊村子整地填的土;草長過去、翻過的土
            let soil = matches!(b, DIRT | GRASS | SAND | BASALT | SNOWB) && around.contains_key(&(x, z)) || (is_farm(b) || matches!(b, DIRT | GRASS)) && solid(s);
            if b != s && !same && !soil {
                for (id, n) in parts(b) {
                    *blocks.entry(id).or_default() += n;
                }
            }
            if b != n {
                now.set(x, y, z, n);
            }
        }
    }
    // 新房子的箱子裡本來就有的東西
    for (cp, c) in &new.chunks {
        for (&i, s) in &c.chests {
            let (lx, y, lz) = Chunk::cell(i as usize);
            let p = [cp.0 * CW + lx, y, cp.1 * CW + lz];
            fill(&mut now, p, &s[..]);
        }
    }
    let v = Village { sq, lots, cols, w: now, chests: 0 };
    mine.extend(drops.iter().filter(|d| v.has(d.1)).map(|d| d.0));
    for (id, mut n) in blocks {
        while n > 0 {
            let k = n.min(items::max_stack(id) as u32);
            mine.push(Slot::new(id, k as u16));
            n -= k;
        }
    }
    give_back(v, &mine)
}

/// 拆掉一格拿到什麼
fn parts(b: u8) -> Vec<(Id, u32)> {
    if b >= CROP0 {
        let c = crop_of(b) as Id;
        return if stage_of(b) == 3 { vec![(CROP_ITEM0 + c, 1), (SEED0 + c, 1)] } else { vec![(SEED0 + c, 1)] };
    }
    if matches!(b, AIR | TALL | SUSUKI) || is_liquid(b) || is_door(b) && door_upper(b) || is_bed_foot(b) {
        return Vec::new();
    }
    vec![(items::drop_of(b), 1)]
}

fn fill(w: &mut World, p: [i32; 3], s: &[Slot]) {
    if let Some(c) = w.chest_mut(p[0], p[1], p[2]) {
        for (q, s) in c.iter_mut().zip(s) {
            *q = *s;
        }
        w.chest_changed(p[0], p[1], p[2]);
    }
}

/// 收起來的東西放進廣場旁邊草地上的箱子:一排一排,中間留路;真的很多就疊到三層,再放不下就放到平地上別的空位
fn give_back(mut v: Village, mine: &[Slot]) -> Village {
    let lawn = (0..3).flat_map(|y| [5, 7, 9, 11].into_iter().flat_map(move |z| (-18..=-11).rev().map(move |x| [x, y, z])));
    let rest = (0..3).flat_map(|y| (-34..=30).flat_map(move |z| (-22..=24).map(move |x| [x, y, z])));
    let mut at = lawn.chain(rest);
    for s in mine.chunks(CHEST_SLOTS) {
        let Some(p) = at.find_map(|[x, y, z]| {
            let [wx, wz] = v.sq.at(x, z);
            let y = v.sq.y + y;
            let under = v.w.get(wx, y - 1, wz);
            (v.w.get(wx, y, wz) == AIR && v.w.get(wx, y + 1, wz) == AIR && (matches!(under, GRASS | SAND | BASALT | SNOWB) || is_chest(under))).then_some([wx, y, wz])
        }) else {
            break;
        };
        v.w.set(p[0], p[1], p[2], CHEST0 + v.sq.r);
        fill(&mut v.w, p, s);
        v.chests += 1;
    }
    v
}

/// 照樣子找村子的房子:神社、塔、庭園各一,民家兩間,七成的方塊對得上就算,一樣的挑離中心近的
fn guess(w: &World, x: i32, z: i32) -> Vec<Lot> {
    // 每一種挑一種少見的方塊來對位置
    let kinds = [(build::HALL, TOURO, 1), (build::TOWER, SHOJI, 1), (build::HOUSE, SHOJI, 2), (build::GARDEN, TOURO, 1)];
    let mut marks: HashMap<u8, Vec<[i32; 3]>> = HashMap::new();
    for (cp, c) in &w.chunks {
        for (i, &b) in c.blocks.iter().enumerate().filter(|(_, b)| matches!(**b, TOURO | SHOJI)) {
            let (lx, y, lz) = Chunk::cell(i);
            marks.entry(b).or_default().push([cp.0 * CW + lx, y, cp.1 * CW + lz]);
        }
    }
    let mut out: Vec<Lot> = Vec::new();
    for (k, mark, most) in kinds {
        let mut found: Vec<(usize, Lot)> = Vec::new();
        for r in 0..4 {
            let plan = build::build_plan(k, 0, 0, 0, r).cells;
            for &(px, py, pz, _) in plan.iter().filter(|c| c.3 == mark) {
                for m in marks.get(&mark).into_iter().flatten() {
                    let l = Lot { k, x: m[0] - px, y: m[1] - py, z: m[2] - pz, r };
                    if !here(&l, x, z) || found.iter().any(|f| f.1 == l) {
                        continue;
                    }
                    let hit = plan.iter().filter(|c| w.get(l.x + c.0, l.y + c.1, l.z + c.2) == c.3).count();
                    if hit * 10 >= plan.len() * 7 {
                        found.push((hit, l));
                    }
                }
            }
        }
        // 房子前後差不多一樣,轉半圈也對得上七成:疊在一起的留最像的那個
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        let mut kept: Vec<Lot> = Vec::new();
        for (_, l) in found {
            let mid = |l: &Lot| l.at(build::builds()[k].w / 2, 0, build::builds()[k].d / 2);
            if kept.iter().all(|q| (0..3).any(|i| (mid(q)[i] - mid(&l)[i]).abs() > 4)) {
                kept.push(l);
            }
        }
        kept.sort_by_key(|l| (l.x - x).pow(2) + (l.z - z).pow(2));
        out.extend(kept.into_iter().take(most));
    }
    out
}
