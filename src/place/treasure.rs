//! 尋寶:藏寶圖指的地方在哪、挖下去挖到什麼;還沒有人開過的寶箱(地城的、挖到的)一件一件打開。
//! 上面是規則,不碰畫面;下面接遊戲:看地圖、挖到、打開。
//!
//! 寶藏在哪記在地圖那一格的 g(第一次看才決定,離看的人 90–220 格),箱子是挖到的那一刻才放進世界的,
//! 所以地圖賣掉、丟掉也不會在世界裡留下什麼。沒開過的寶箱記在 sealed.txt,連線時由房主管。

use bevy::prelude::*;
use serde_json::json;

use crate::block::*;
use crate::items::{self, CHEST_SLOTS, Id, Slot, TREASURE_MAP};
use crate::terrain::{Gen, OFF, WATER_LVL};
use crate::ui::Inv;
use crate::world::{CW, Chunk, ChunkPos, World, split};
use crate::{Game, Me, Story, arena, build, dungeon, edit, gear, mobs, save, sites, sound::Snd};

/// 寶藏離第一次看地圖的人多遠(最近、最遠)
pub const FAR: (f32, f32) = (90.0, 220.0);
/// 站在這麼近就說「就在腳下」
const HERE: f32 = 2.5;

/// 寶藏的位置記成一個數字:x、z 各留 16 位元。0 = 還沒看過
pub fn pack([x, z]: [i32; 2]) -> u32 {
    (x as u16 as u32) << 16 | z as u16 as u32
}
/// 記的是哪裡:每 65536 格重複一次,離你最近的那個就是(還沒看過 None)
pub fn spot(g: u32, me: [f32; 3]) -> Option<[i32; 2]> {
    let back = |v: u32, p: f32| {
        let p = p.floor() as i32;
        p + (v as u16).wrapping_sub(p as u16) as i16 as i32
    };
    (g != 0).then(|| [back(g >> 16, me[0]), back(g, me[2])])
}

/// 挑一個埋寶藏的地方:乾的平常地面,不在村子、Boss 場地、地城裡,也沒有人動過那塊地。
/// saved:沒載入的區塊有沒有存檔(有 = 有人動過)
pub fn hide(w: &World, tg: &Gen, story: &Story, saved: &dyn Fn(ChunkPos) -> bool, me: [f32; 3], rnd: &mut dyn FnMut() -> f32) -> Option<[i32; 2]> {
    (0..300).find_map(|_| {
        let (a, d) = (rnd() * std::f32::consts::TAU, FAR.0 + (FAR.1 - FAR.0) * rnd());
        let (x, z) = ((me[0] + a.cos() * d).floor() as i32, (me[2] + a.sin() * d).floor() as i32);
        // 旁邊兩格也在同一個區塊裡,生一塊來看就夠
        let (cp, lx, lz) = split(x, z);
        let inner = 2..CW - 2;
        if !inner.contains(&lx) || !inner.contains(&lz) || pack([x, z]) == 0 || !clear(tg, story, x, z) {
            return None;
        }
        let now = w.chunks.get(&cp);
        if now.is_none() && saved(cp) {
            return None;
        }
        let c = tg.generate(cp);
        plain(&c, now, tg, x, z).then_some([x, z])
    })
}
/// 離蓋好的、準備要蓋的地方都夠遠
fn clear(tg: &Gen, story: &Story, x: i32, z: i32) -> bool {
    let far = |p: [i32; 2], r: i32| ((p[0] - x) as f32).hypot((p[1] - z) as f32) > r as f32;
    far([0, 0], build::VILLAGE_R + 8)
        && sites::near(tg.seed, &story.plan, x as f32, z as f32, 120.0).iter().all(|s| far([s.x, s.z], s.reach() + 8))
        && story.villages.iter().all(|v| far([v[0], v[2]], build::VILLAGE_R + 8))
        && story.arenas.iter().all(|a| far([a.a[0], a.a[2]], arena::REACH + 8))
        && story.dungeons.iter().all(|d| far([d.e[0], d.e[2]], 40) && far([d.t[0], d.t[2]], 40))
}
/// 5×5 都是乾的平常地面(下面四格是實的,沒有洞和水),中間 3×3 上面沒有樹;已經載入的話跟原本的樣子一樣
fn plain(c: &Chunk, now: Option<&Chunk>, tg: &Gen, x: i32, z: i32) -> bool {
    let (_, lx, lz) = split(x, z);
    let mid = tg.height_g(x + OFF, z + OFF);
    mid > WATER_LVL + 1
        && (-2..=2).all(|dz: i32| {
            (-2..=2).all(|dx: i32| {
                let h = tg.height_g(x + dx + OFF, z + dz + OFF);
                let at = |y: i32| c.get(lx + dx, y, lz + dz);
                (h - mid).abs() <= 2
                    && matches!(at(h), GRASS | DIRT | SAND | STONE | SNOWB | BASALT)
                    && (h - 4..h).all(|y| solid(at(y)))
                    && !is_liquid(at(h + 1))
                    && (dx.abs().max(dz.abs()) == 2 || matches!(at(h + 1), AIR | TALL | SUSUKI))
                    && now.is_none_or(|n| (h - 4..h + 3).all(|y| n.get(lx + dx, y, lz + dz) == at(y) || at(y) == TALL))
            })
        })
}

/// 往哪走
pub fn way(at: [i32; 2], me: [f32; 3]) -> String {
    let (dx, dz) = (at[0] as f32 + 0.5 - me[0], at[1] as f32 + 0.5 - me[2]);
    let d = dx.hypot(dz);
    if d < HERE { "寶藏就在腳下,往下挖兩格".into() } else { format!("寶藏在{}邊約 {} 格(小地圖上的紅色叉叉)", arena::dir8(dx, dz), d.round() as i32) }
}
/// 挖掉 c 這一格,是不是挖到了埋在 at 的寶藏:旁邊一格也算,地面那一格不算(往下第二格起)
pub fn hit(tg: &Gen, at: [i32; 2], c: [i32; 3]) -> bool {
    (c[0] - at[0]).abs() <= 1 && (c[2] - at[1]).abs() <= 1 && c[1] < tg.height_g(c[0] + OFF, c[2] + OFF)
}

/// 挖到的寶箱裡有什麼,越好的排越後面。r:地區(0–4),tier:離出生點多遠(dungeon::tier)
pub fn hoard(r: usize, tier: u8, rnd: &mut dyn FnMut() -> f32) -> Vec<Slot> {
    let mut v = vec![Slot::new(items::MAT0 + r as Id, 4 + 2 * tier as u16 + (rnd() * 4.0) as u16), Slot::new(items::DIAMOND_ITEM, 1 + (rnd() * 3.0) as u16)];
    if rnd() < 0.5 {
        v.push(Slot::new(items::BAIT0 + 1, 5));
    }
    if rnd() < 0.5 {
        v.push(Slot::new(items::SCROLL2, 1));
    }
    if rnd() < 0.25 + 0.1 * tier as f32 {
        v.push(Slot::new(items::HIHI_ITEM, 1));
    }
    for _ in 0..1 + (rnd() < 0.35) as usize {
        let part = ((rnd() * gear::PARTS.len() as f32) as usize).min(gear::PARTS.len() - 1);
        let g = gear::roll(gear::Src::Dungeon, &mut *rnd);
        v.push(Slot { id: gear::id(2 + r, part), n: 1, g });
    }
    v.sort_by_key(rank);
    v
}
/// 挖到時拿到的金幣(r:0..1 的亂數)
pub fn coins(tier: u8, r: f32) -> u32 {
    60 + 40 * tier as u32 + (r * 80.0) as u32
}

/// 多稀有(0 普通 … 4 傳說、神話):裝備照它自己的,其他東西大概分一下。決定要等多久、框什麼顏色
pub fn rank(s: &Slot) -> usize {
    if gear::of(s.id).is_some() {
        return gear::rarity(s.g).min(4);
    }
    match s.id {
        items::HIHI_ITEM => 2,
        TREASURE_MAP => 1,
        id if (items::BOSS0..items::BOSS0 + items::BOSS_N.len() as Id).contains(&id) => 1,
        _ => 0,
    }
}

/// 每一級等這麼久:普通 0.5 秒,傳說 2.5 秒
pub const STEP: f32 = 0.5;
/// 正在一件一件打開的寶箱
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
    /// 前幾格已經看得到了
    n: usize,
    /// 下一件等了幾秒
    t: f32,
    /// 剛打開的是第幾格
    pub last: Option<usize>,
}
/// 這一步發生的事
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Beat {
    /// 框的顏色往上跳了一級
    Step,
    /// 打開了一件,多稀有
    Open(usize),
}
/// 一格畫成什麼樣子
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// 還沒打開;正在開的這一格:框是第幾級的顏色
    Shut(Option<usize>),
    /// 看得到了,多稀有
    Open(usize),
}

impl Reveal {
    pub fn new() -> Reveal {
        Reveal { n: 0, t: 0.0, last: None }
    }
    /// 全部打開
    pub fn all(self) -> Reveal {
        Reveal { n: CHEST_SLOTS, t: 0.0, last: None }
    }
    pub fn done(&self) -> bool {
        self.n >= CHEST_SLOTS
    }
    /// 下一件還沒打開的
    fn next(&self, s: &[Slot]) -> Option<usize> {
        (self.n..s.len()).find(|&k| !s[k].is_empty())
    }
    /// 還有幾件沒打開
    pub fn left(&self, s: &[Slot]) -> usize {
        s.iter().skip(self.n).filter(|q| !q.is_empty()).count()
    }
    /// 過了 dt 秒。箱子是空的就等著(客人的箱子內容要等房主送來)
    pub fn tick(&mut self, s: &[Slot], dt: f32) -> Option<Beat> {
        if self.done() || s.iter().all(Slot::is_empty) {
            return None;
        }
        let Some(k) = self.next(s) else {
            self.n = CHEST_SLOTS;
            return None;
        };
        let step = |t: f32| (t / STEP + 1e-4) as usize;
        let (was, r) = (step(self.t), rank(&s[k]));
        self.t += dt;
        let now = step(self.t);
        if now > r {
            *self = Reveal { n: k + 1, t: 0.0, last: Some(k) };
            return Some(Beat::Open(r));
        }
        (now > was).then_some(Beat::Step)
    }
    pub fn look(&self, k: usize, s: &[Slot]) -> Look {
        if k < self.n || s[k].is_empty() {
            return Look::Open(rank(&s[k]));
        }
        Look::Shut((self.next(s) == Some(k)).then_some((self.t / STEP + 1e-4) as usize))
    }
}

// ---- 接上遊戲 ----

/// 右鍵看藏寶圖:第一次看才決定寶藏在哪,之後每次說往哪走
pub(crate) fn read(g: &mut Game, inv: &mut Inv, me: [f32; 3]) {
    if inv.creative {
        inv.show_hint("藏寶圖要在生存模式才看得懂", 2.0);
        return;
    }
    inv.swing = 0.18;
    let sel = inv.sel;
    let at = spot(inv.bag.s[sel].g, me).or_else(|| {
        let tg = g.terrain.0.clone();
        let (dir, guest) = (g.saves.dir.clone(), g.net.guest());
        let at = crate::act::with_rnd(g, |g, rnd| hide(&g.world, &tg, &g.story, &|cp| !guest && save::has_chunk(&dir, cp), me, rnd))?;
        inv.bag.s[sel].g = pack(at);
        inv.dirty = true;
        g.sfx.play(Snd::Chime);
        Some(at)
    });
    match at {
        Some(at) => inv.show_hint(way(at, me), 3.0),
        None => inv.show_hint("這附近沒有藏東西的地方,換個地方再看看", 2.5),
    }
}

/// 每一幀:拿著看過的地圖就一直指路;走近了,寶藏那格地面冒金色的光點
pub fn tick(time: Res<Time>, mut inv: ResMut<Inv>, terrain: Res<crate::Terrain>, mut fx: ResMut<crate::fx::Fx>, me: Single<&Me>, mut wait: Local<f32>) {
    if inv.creative || !me.ready {
        return;
    }
    let p = me.body.pos;
    let held = inv.held_slot();
    if held.id == TREASURE_MAP
        && !inv.open
        && let Some(at) = spot(held.g, p)
    {
        inv.guide(way(at, p));
    }
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = 0.5;
    for [x, z] in marks(&inv, p) {
        if (x as f32 - p[0]).hypot(z as f32 - p[2]) < 24.0 {
            let y = terrain.0.height_g(x + OFF, z + OFF) as f32 + 1.1;
            fx.puff(&mobs::Puff::new([x as f32 + 0.5, y, z as f32 + 0.5], 0xffd24a, 6, 0.6, 2.2));
        }
    }
}
/// 背包裡看過的藏寶圖指的地方(小地圖上畫叉叉)
pub fn marks(inv: &Inv, me: [f32; 3]) -> impl Iterator<Item = [i32; 2]> {
    let on = !inv.creative;
    inv.bag.s.iter().filter(move |s| on && s.id == TREASURE_MAP).filter_map(move |s| spot(s.g, me))
}

/// 挖掉了 c 這一格:挖到寶藏的話,原地出現一個寶箱,地圖用掉,金幣直接進口袋
pub(crate) fn dug(g: &mut Game, inv: &mut Inv, me: [f32; 3], look: [f32; 3], c: [i32; 3]) {
    let tg = g.terrain.0.clone();
    let Some(i) = inv.bag.s.iter().position(|s| s.id == TREASURE_MAP && spot(s.g, me).is_some_and(|at| hit(&tg, at, c))) else { return };
    inv.bag.s[i] = Slot::EMPTY;
    inv.dirty = true;
    // 箱子面向挖的人
    let b = CHEST0 + ((edit::facing_dir(look) + 2) & 3);
    if g.net.guest() {
        // 箱子是房主的:請他放東西進去。自己這邊也先放好,送過去的改動才不會把箱子又挖掉
        g.world.set(c[0], c[1], c[2], b);
        g.net.to_host(&json!({"t": "hoard", "p": c, "b": b}));
    } else {
        bury(g, c, b);
    }
    let n = coins(dungeon::tier(c[0] as f32, c[2] as f32), g.rnd());
    g.wallet.coins += n;
    inv.toast(format!("挖到寶箱了!金幣 +{n}"));
    g.sfx.play(Snd::Chime);
    g.fx.puff(&mobs::Puff::new([c[0] as f32 + 0.5, c[1] as f32 + 1.0, c[2] as f32 + 0.5], 0xffd24a, 26, 0.9, 2.8));
}

/// 在 c 放一個裝滿的、還沒開過的寶箱(自己玩、房主)
pub(crate) fn bury(g: &mut Game, c: [i32; 3], b: u8) {
    let r = (g.terrain.0.region_at_world(c[0], c[2]) as usize).min(4);
    let list = crate::act::with_rnd(g, |_, rnd| hoard(r, dungeon::tier(c[0] as f32, c[2] as f32), rnd));
    g.world.set(c[0], c[1], c[2], b);
    let Some(ch) = g.world.chest_mut(c[0], c[1], c[2]) else { return };
    *ch = [Slot::EMPTY; CHEST_SLOTS];
    ch[..list.len()].copy_from_slice(&list);
    g.world.chest_changed(c[0], c[1], c[2]);
    g.story.sealed.push(c);
    info!("寶藏:寶箱在 {c:?},{} 樣東西", list.len());
    keep(g);
}

/// 有人打開(或打破)了 c 這個箱子:從「沒開過」的清單拿掉。回傳它本來是不是沒開過的寶箱
pub(crate) fn unseal(g: &mut Game, c: [i32; 3]) -> bool {
    let n = g.story.sealed.len();
    g.story.sealed.retain(|q| *q != c);
    if g.story.sealed.len() == n {
        return false;
    }
    info!("寶箱 {c:?} 第一次有人打開");
    if g.net.guest() {
        g.net.to_host(&json!({"t": "unseal", "p": c}));
    } else {
        keep(g);
    }
    true
}
/// 清單改了:存檔,連線時再送一次
fn keep(g: &mut Game) {
    g.story.ver += 1;
    if !g.saves.frozen {
        save::text_later(&g.saves.dir, "sealed.txt", sites::cells_text(&g.story.sealed));
    }
}
