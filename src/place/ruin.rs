//! 村子被打壞、村民再蓋回去(主線第八章,faceless.rs)。
//!
//! 只拆「照藍圖蓋的、到現在還一模一樣」的那幾格牆和屋頂:你改過的、你放的、貼著你放的東西的都不拆,門、被褥、箱子、地板也不拆。
//! 拆掉的記在 ruin.txt(先寫這個再改世界),天亮以後村民一棟一棟、從低的往高的一格一格補:那一格空著才補,你放了東西就讓給你。
//! 補完整批才把清單清掉,所以中途關遊戲、當掉、人走遠了都接得下去;重開時從頭再看一遍,已經補好的跳過。

use crate::block::*;
use crate::build::{self, HALL, HOUSE, Lot, TOWER};
use crate::world::{CH, World, split};
use crate::*;
use std::collections::HashMap;

const FILE: &str = "ruin.txt";
/// 一棟最多壞掉幾成
const MOST: f32 = 0.45;
/// 村民一秒補幾格;人不在的時候最多先攢這麼多格,回來一次補上
const RATE: f32 = 3.0;
const SAVED: f32 = 6000.0;

#[derive(Default)]
pub struct Ruin {
    /// 壞掉的:哪一格、原本是什麼
    pub list: Vec<([i32; 3], u8)>,
    /// 補到第幾格、可以補幾格了、剛剛補的那一格(村民往那裡走)
    at: usize,
    due: f32,
    pub now: Option<[i32; 3]>,
    /// 剛補的時候有人站在那裡,最後再補
    wait: Vec<([i32; 3], u8)>,
}

impl Ruin {
    pub fn load(t: Option<String>) -> Ruin {
        let line = |l: &str| {
            let v: Vec<i32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            (v.len() == 4 && (1..CH).contains(&v[1]) && (1..=255).contains(&v[3]) && soft(v[3] as u8)).then(|| ([v[0], v[1], v[2]], v[3] as u8))
        };
        Ruin { list: t.map(|t| t.lines().filter_map(line).collect()).unwrap_or_default(), ..default() }
    }
    fn save(&self, dir: &std::path::Path) {
        let t: String = self.list.iter().map(|([x, y, z], b)| format!("{x} {y} {z} {b}\n")).collect();
        save::text_later(dir, FILE, t);
    }
    pub fn busy(&self) -> bool {
        !self.list.is_empty()
    }
}

/// 拆得掉的(門、被褥、箱子、燈都留著)
fn soft(b: u8) -> bool {
    b != AIR && !is_door(b) && !is_bed(b) && !is_chest(b) && !matches!(b, TOURO | SHRINE | NAIL)
}

/// 這一棟現在的牆和屋頂:每一格、還是不是原本的樣子。沒有人住的(庭園、攤位)不算
fn shell(l: &Lot) -> Option<HashMap<[i32; 3], u8>> {
    if !matches!(l.k, HOUSE | HALL | TOWER) {
        return None;
    }
    let floor = l.y + build::rooms(l.k)?.door[1];
    Some(build::cells_of(l).into_iter().filter(|c| c.1 >= floor && c.3 != AIR).map(|(x, y, z, b)| ([x, y, z], b)).collect())
}

/// 砸 p 旁邊 r 格內的房子,最多 n 格,從近的開始。回傳拆掉的
pub fn hit(w: &mut World, ruin: &mut Ruin, homes: &[Lot], dir: Option<&std::path::Path>, p: [f32; 3], r: f32, n: usize) -> Vec<([i32; 3], u8)> {
    let mut out = vec![];
    for l in homes {
        let (x0, x1, z0, z1) = build::plan_rect(l.k, l.x, l.z, l.r);
        let far = (x0 as f32 - p[0]).max(p[0] - x1 as f32 - 1.0).max(z0 as f32 - p[2]).max(p[2] - z1 as f32 - 1.0);
        if far > r || out.len() >= n {
            continue;
        }
        let Some(all) = shell(l) else { continue };
        // 門開著關著都算原本的
        let same = |w: &World, c: [i32; 3]| all.get(&c).is_some_and(|&b| w.get(c[0], c[1], c[2]) == b || is_door(b));
        let gone = all.iter().filter(|(c, b)| soft(**b) && !same(w, **c)).count();
        let most = (all.len() as f32 * MOST) as usize;
        let mut near: Vec<(i32, [i32; 3], u8)> = all
            .iter()
            .filter(|(c, b)| soft(**b) && same(w, **c))
            .filter_map(|(&c, &b)| {
                let d = (0..3).map(|i| (c[i] as f32 + 0.5 - p[i]).powi(2)).sum::<f32>().sqrt();
                (d < r).then_some(((d * 100.0) as i32, c, b))
            })
            // 旁邊有不是這棟的東西(你放的火把、你接著蓋的牆):不拆
            .filter(|(_, c, _)| {
                [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().all(|o| {
                    let q = [c[0] + o[0], c[1] + o[1], c[2] + o[2]];
                    let b = w.get(q[0], q[1], q[2]);
                    b == AIR || leafy(b) || trunk(b) || same(w, q) || q[1] < l.y + 1
                })
            })
            .collect();
        near.sort_unstable();
        near.truncate(most.saturating_sub(gone).min(n - out.len()));
        out.extend(near.into_iter().map(|(_, c, b)| (c, b)));
    }
    if out.is_empty() {
        return out;
    }
    // 又被打壞:從頭來過
    ruin.list.append(&mut ruin.wait);
    for (c, b) in &out {
        ruin.list.retain(|o| o.0 != *c);
        ruin.list.push((*c, *b));
    }
    (ruin.at, ruin.due) = (0, 0.0);
    if let Some(dir) = dir {
        ruin.save(dir);
    }
    for ([x, y, z], _) in &out {
        w.set(*x, *y, *z, AIR);
    }
    out
}

/// 村民補房子:h 秒。回傳這次補的、是不是剛好全部補完
pub fn mend(w: &mut World, ruin: &mut Ruin, homes: &[Lot], dir: Option<&std::path::Path>, h: f32, busy: &dyn Fn([i32; 3]) -> bool) -> (Vec<[i32; 3]>, bool) {
    if ruin.list.is_empty() {
        return (vec![], false);
    }
    if ruin.at == 0 && ruin.wait.is_empty() {
        let of = |c: &[i32; 3]| {
            homes.iter().position(|l| {
                let (x0, x1, z0, z1) = build::plan_rect(l.k, l.x, l.z, l.r);
                l.k < lodge::LODGE && (x0..=x1).contains(&c[0]) && (z0..=z1).contains(&c[2])
            })
        };
        ruin.list.sort_by_cached_key(|(c, _)| (of(c), c[1], c[0] + c[2], c[0]));
    }
    ruin.due = (ruin.due + h * RATE).min(SAVED);
    let mut out = vec![];
    // 一幀最多補 8 格,看 400 格
    for _ in 0..400 {
        if ruin.due < 1.0 || out.len() >= 8 {
            break;
        }
        let Some(&(c, b)) = ruin.list.get(ruin.at).or_else(|| ruin.wait.first()) else {
            // 都看過一遍了:先把改過的區塊存好,才忘掉清單
            if let Some(dir) = dir {
                let l: std::collections::HashSet<_> = ruin.list.iter().map(|(c, _)| split(c[0], c[2]).0).collect();
                for cp in l {
                    if let Some(c) = w.chunks.get(&cp) {
                        save::chunk_later(dir, cp, c.clone());
                    }
                }
            }
            *ruin = Ruin::default();
            if let Some(dir) = dir {
                ruin.save(dir);
            }
            return (out, true);
        };
        if !w.loaded(c[0], c[2]) {
            break;
        }
        let late = ruin.at >= ruin.list.len();
        let empty = matches!(w.get(c[0], c[1], c[2]), AIR | TALL);
        if empty && busy(c) {
            if late {
                ruin.wait.rotate_left(1);
                break;
            }
            ruin.wait.push((c, b));
        } else {
            if empty {
                w.set(c[0], c[1], c[2], b);
                ruin.due -= 1.0;
                ruin.now = Some(c);
                out.push(c);
            }
            if late {
                ruin.wait.remove(0);
                continue;
            }
        }
        ruin.at += 1;
    }
    (out, false)
}

/// 每一幀(房主或一個人玩):天亮了、沒有臉的人不在,村民就開始補
pub fn tick(time: Res<Time>, mut g: Game, mut inv: ResMut<ui::Inv>, me: Single<&Me>) {
    if g.net.guest() || !g.story.ruin.busy() || !me.ready || faceless::night(g.clock.tod) || g.story.walk.on() {
        return;
    }
    if g.story.ruin.now.is_none() && g.story.ruin.due == 0.0 {
        faceless::tell(&g.net, &mut inv, "天亮了,村民拿著木頭和瓦片出來補房子");
    }
    let near: Vec<[f32; 3]> = std::iter::once(me.body.pos)
        .chain(g.net.players.iter().map(|o| o.p))
        .chain(g.folks.list.iter().map(|d| d.p))
        .chain(people::spots(&g.story, &g.npc_q).iter().map(|s| [s.x, s.y, s.z]))
        .chain(g.mob_q.iter().map(|m| [m.x, m.y, m.z]))
        .collect();
    let busy = |c: [i32; 3]| near.iter().any(|p| (p[0] - c[0] as f32 - 0.5).abs() < 0.9 && (p[2] - c[2] as f32 - 0.5).abs() < 0.9 && p[1] < c[1] as f32 + 1.0 && p[1] + 1.9 > c[1] as f32);
    let dir = g.saves.dir.clone();
    let Game { world, story, .. } = &mut g;
    let story = &mut **story;
    let (put, done) = mend(world, &mut story.ruin, &story.homes, Some(&dir), time.delta_secs().min(1.0), &busy);
    for c in put.iter().take(2) {
        g.fx.puff(&mobs::Puff::new([c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5], 0xd8b878, 5, 0.5, 0.8));
        g.sfx.at(sound::Snd::Place, act::mid(*c));
    }
    if done {
        faceless::tell(&g.net, &mut inv, "櫻花村的房子都補好了");
    }
}
