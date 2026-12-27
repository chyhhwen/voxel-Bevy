//! 有人搬來住:在自己蓋的房子裡放一張被褥和一盞燈,隔天早上就有人搬進來,一張床一個人。
//! 他們跟村子的住戶用同一套(folk.rs:白天出門、晚上回家、每天有的送東西有的要東西),
//! 記在同一份清單 `Story.homes`(homes.txt),所以連線、存檔都跟著走。清單的 (x, y, z) 是枕頭那格。
//! 睡過的床是自己的,不會有人搬進來;村子房子裡的床不算。
//! 編號是清單的第幾個,所以搬走的也留著一行(`GONE`),後面的人才不會換成別人。

use std::collections::HashSet;

use crate::block::*;
use crate::build::{self, Lot};
use crate::world::{CH, World};
use crate::*;

/// Lot.k:有人住的、空的床(等明天早上)、不用了的。接在 builds() 後面
pub const LODGE: usize = 6;
pub const SPARE: usize = 7;
pub const GONE: usize = 8;
/// 一間屋子最多幾格(再大就當成外面)
const BIG: usize = 2000;

/// 門(下半格)、門裡面那格、門前那格
pub type Way = ([i32; 3], [i32; 3], [i32; 3]);

/// 從 c 往六個方向找,牆和門擋住;超過 BIG 格(外面)就 None
fn inside(w: &World, c: [i32; 3]) -> Option<HashSet<[i32; 3]>> {
    let mut seen = HashSet::from([c]);
    let mut todo = vec![c];
    while let Some([x, y, z]) = todo.pop() {
        for n in [[x + 1, y, z], [x - 1, y, z], [x, y + 1, z], [x, y - 1, z], [x, y, z + 1], [x, y, z - 1]] {
            let b = w.get(n[0], n[1], n[2]);
            if solid(b) || is_door(b) || !seen.insert(n) {
                continue;
            }
            if seen.len() > BIG || n[1] >= CH - 1 || !w.loaded(n[0], n[2]) {
                return None;
            }
            todo.push(n);
        }
    }
    Some(seen)
}

/// 枕頭在 bed 的這間屋子:通到外面的門、有沒有燈。Err:少了什麼
fn room(w: &World, bed: [i32; 3]) -> Result<(Way, bool), &'static str> {
    let cells = inside(w, bed).ok_or("要放在房子裡(四面有牆、上面有屋頂)")?;
    let near = |c: [i32; 3]| [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]].map(|d| [c[0] + d[0], c[1] + d[1], c[2] + d[2]]);
    let lit = cells.iter().any(|&c| emit(w.get(c[0], c[1], c[2])) > 0 || near(c).iter().any(|n| emit(w.get(n[0], n[1], n[2])) > 0));
    let mut doors: Vec<Way> = Vec::new();
    for &c in cells.iter().filter(|c| path::stand(w, c[0], c[1], c[2])) {
        for n in &near(c)[..4] {
            let out = [2 * n[0] - c[0], n[1], 2 * n[2] - c[2]];
            if edit::door_foot(w, *n) == Some(*n)
                && let Some(porch) = path::cell_of(w, [out[0] as f32 + 0.5, out[1] as f32, out[2] as f32 + 0.5])
                && !cells.contains(&porch)
            {
                doors.push((*n, c, porch));
            }
        }
    }
    doors.sort_unstable(); // 集合的順序每次不一樣,固定挑同一扇
    let door = doors.into_iter().find(|d| inside(w, d.2).is_none()).ok_or("還缺一扇通到外面的門")?;
    let walk = path::find_dry(w, door.1, bed, &|_| false).is_some_and(|p| p.last().is_none_or(|c| *c == bed) && (door.1 == bed || !p.is_empty()));
    if walk { Ok((door, lit)) } else { Err("從門口走不到床邊") }
}
/// 住在這裡的人怎麼進出
pub fn way(w: &World, bed: [i32; 3]) -> Option<Way> {
    room(w, bed).ok().map(|r| r.0)
}
/// 住得了人嗎;不行就說少了什麼
pub fn ready(w: &World, bed: [i32; 3]) -> Result<(), &'static str> {
    room(w, bed).and_then(|r| if r.1 { Ok(()) } else { Err("還缺一盞燈") })
}

/// 這一格被褥的枕頭在哪
fn pillow(w: &World, [x, y, z]: [i32; 3]) -> [i32; 3] {
    match bed_dir(w.get(x, y, z), &|dx, dz| w.get(x + dx, y, z + dz)) {
        Some(d) if is_bed_foot(w.get(x, y, z)) => [x + [1, 0, -1, 0][d as usize], y, z + [0, 1, 0, -1][d as usize]],
        _ => [x, y, z],
    }
}
/// 腳那頭在哪(坐在床上時面對的方向)
pub fn foot(w: &World, [x, y, z]: [i32; 3]) -> [i32; 3] {
    let d = bed_dir(w.get(x, y, z), &|dx, dz| w.get(x + dx, y, z + dz)).unwrap_or(2) as usize;
    [x - [1, 0, -1, 0][d], y, z - [0, 1, 0, -1][d]]
}
/// 清單裡的哪一個是這張床
fn at(homes: &[Lot], p: [i32; 3]) -> Option<usize> {
    homes.iter().position(|l| matches!(l.k, LODGE | SPARE) && [l.x, l.y, l.z] == p)
}

/// 準心對著被褥:誰的床、明天會不會有人來、還缺什麼
pub fn tip(w: &World, homes: &[Lot], seed: u32, c: [i32; 3]) -> Option<String> {
    let p = is_bed(w.get(c[0], c[1], c[2])).then(|| pillow(w, c))?;
    let h = at(homes, p)?;
    Some(match (homes[h].k, ready(w, p)) {
        (LODGE, _) => format!("{}的床", folk::who(seed, homes, h * 2)?.n),
        (_, Ok(())) => "空床 · 明天早上會有人搬來(自己睡過就不會)".into(),
        (_, Err(why)) => format!("空床 · 想要有人搬來住,{why}"),
    })
}

/// 有人睡過這張床:自己的,不會有人搬進來
pub fn mine(world: &World, story: &mut Story, c: [i32; 3]) {
    if let Some(h) = at(&story.homes, pillow(world, c)).filter(|&h| story.homes[h].k == SPARE) {
        (story.homes[h].k, story.homes_new) = (GONE, true);
    }
}
/// 請第 h 個搬走
pub fn leave(g: &mut Game, inv: &mut ui::Inv, h: usize) {
    let Some(q) = folk::who(g.terrain.0.seed, &g.story.homes, h * 2) else { return };
    (g.story.homes[h].k, g.story.homes_new) = (GONE, true);
    inv.toast_for(format!("{}收拾好行李,上路了", q.n), 4.0);
}

/// 新放下的床記下來;每秒看一次:天亮了有人搬進來、床不見的搬走
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick(time: Res<Time>, mut world: ResMut<World>, mut story: ResMut<Story>, saves: Res<Saves>, net: Res<mp::Net>, clock: Res<Clock>, terrain: Res<Terrain>, mut inv: ResMut<ui::Inv>, mut sfx: ResMut<sfx::Sfx>, mut wait: Local<f32>) {
    let new = if world.bed_ev.is_empty() { Vec::new() } else { std::mem::take(&mut world.bed_ev) };
    if net.guest() {
        return;
    }
    let today = (clock.day % 4) as u8;
    for [x, y, z] in new {
        let town = |l: &Lot| {
            let (x0, x1, z0, z1) = build::plan_rect(l.k, l.x, l.z, l.r);
            (x0..=x1).contains(&x) && (z0..=z1).contains(&z)
        };
        if !story.homes.iter().any(|l| l.k < LODGE && town(l)) && at(&story.homes, [x, y, z]).is_none() {
            story.homes.push(Lot { k: SPARE, x, y, z, r: today });
            story.homes_new = true;
        }
    }
    *wait -= time.delta_secs();
    if *wait <= 0.0 {
        *wait = 1.0;
        for h in 0..story.homes.len() {
            let Lot { k, x, y, z, r } = story.homes[h];
            if k != LODGE && k != SPARE || !world.loaded(x, z) {
                continue;
            }
            let name = |story: &Story| folk::who(terrain.0.seed, &story.homes, h * 2).map_or("", |q| q.n);
            if world.get(x, y, z) != BED {
                if k == LODGE {
                    inv.toast_for(format!("{}的床不見了,搬走了", name(&story)), 5.0);
                }
                (story.homes[h].k, story.homes_new) = (GONE, true);
            } else if k == SPARE && r != today && (0.25..0.7).contains(&clock.tod) && ready(&world, [x, y, z]).is_ok() {
                (story.homes[h].k, story.homes_new) = (LODGE, true);
                inv.toast_for(format!("{}搬進了你蓋的房子(X {x}、Z {z})", name(&story)), 6.0);
                sfx.play(sound::Snd::Chime);
            }
        }
    }
    if std::mem::take(&mut story.homes_new) {
        story.ver += 1;
        save::text_later(&saves.dir, "homes.txt", build::lots_text(&story.homes));
    }
}
