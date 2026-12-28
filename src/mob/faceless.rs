//! 無臉(主線第八章):黑色的鳥居開了以後,接到這一章的人天黑後待在櫻花村,他們就從村口走進來,一共三波,最後一波有帶頭的。
//! 誰接到了、走到哪一波都由房主算(一個人玩也一樣);客人看到的就是普通的怪物和一隻 Boss,不用另外傳。
//! 每一波有一半不理你,直接去拆房子(ruin.rs);天亮了、人都走開了就散掉,走之前再砸一次,隔天晚上從第一波再來。
//! 走到哪一波不存檔,壞掉的房子會存。

use crate::mobs::{self, Puff};
use crate::ui::Inv;
use crate::*;

/// 在 `mobs::KINDS` 的第幾個:無臉、帶頭的
pub const KIND: usize = 19;
pub const LEAD: usize = 20;
/// 帶頭的那隻的「區域」(`Kind::reg`、`Boss 打倒了` 的編號),也是主線的第幾章
pub const WALK: usize = 7;
/// 每一波幾個(多一個人一起守就多 2 個)
const WAVES: [usize; 3] = [5, 7, 6];
/// 離廣場這麼近的人才算在守
const NEAR: f32 = 60.0;
/// 一波最久幾秒,時間到下一波就來(有人卡住也不會一直等)
const LONG: f32 = 75.0;

/// 今晚走到哪
#[derive(Default)]
pub struct Walk {
    on: bool,
    /// 第幾波(0 起算)、這一波出來了沒、出來多久(負的:還要等幾秒)
    wave: usize,
    out: bool,
    t: f32,
    /// 沒有人在守多久了
    gone: f32,
    /// 多久砸一次房子、帶頭的落地那一下震過了沒
    smash: f32,
    fell: bool,
    /// 散掉之後多久才會再來
    rest: f32,
}

/// 沒有人在守(被擊倒、走開了)撐多久才算守不住:夠你重生再跑回來
const HOLD: f32 = 45.0;

impl Walk {
    pub fn on(&self) -> bool {
        self.on
    }
    /// 示範用:馬上從第 wave 波開始
    pub(crate) fn skip(&mut self, wave: usize) {
        *self = Walk { on: true, wave: wave.min(WAVES.len() - 1), t: -1.0, ..default() };
    }
}

/// 是晚上(跟平常怪物在地面上出來的時間一樣)
pub fn night(tod: f32) -> bool {
    !(parade::DAWN..parade::DUSK).contains(&tod)
}

/// 說給大家聽(客人也看得到)
pub fn tell(net: &mp::Net, inv: &mut Inv, s: &str) {
    inv.toast_for(s, 6.0);
    if net.host() {
        net.shout(s);
    }
}

/// 櫻花村的廣場
fn plaza(story: &Story) -> square::Square {
    story.squares.iter().find(|s| s.k == 0).copied().unwrap_or(square::Square { x: 0, y: 26, z: 0, r: 0, k: 0 })
}

/// 村子座標 (x, z) 那裡腳踩得到的地方;區塊還沒載入、水上都不行
pub fn foot(w: &World, q: &square::Square, x: i32, z: i32) -> Option<[f32; 3]> {
    let [x, z] = q.at(x, z);
    if !w.loaded(x, z) {
        return None;
    }
    let y = (q.y - 6..q.y + 12).rev().find(|&y| block::solid(w.get(x, y - 1, z)) && !block::leafy(w.get(x, y - 1, z)))?;
    (0..3).all(|k| !block::solid(w.get(x, y + k, z)) && !block::is_liquid(w.get(x, y + k, z))).then_some([x as f32 + 0.5, y as f32, z as f32 + 0.5])
}

/// 第 wave 波從哪裡進來(村子座標):先是大門,再來神社後面也有,最後四面都有
fn doors(wave: usize) -> &'static [[i32; 2]] {
    &[[0, 36], [0, -40], [-30, 0], [31, 0]][..[1, 2, 4][wave.min(2)]]
}

/// 把剩下的化成煙
fn scatter(g: &mut Game) {
    let mut gone = vec![];
    let mut herd = g.herd();
    for i in (0..herd.list.len()).rev() {
        let m = &herd.list[i];
        if matches!(m.k, KIND | LEAD) {
            gone.push([m.x, m.y + 1.0, m.z]);
            herd.kill(i);
        }
    }
    drop(herd);
    for p in gone {
        g.fx.puff(&Puff::new(p, 0x1c1830, 16, 0.9, 2.0));
    }
}

/// 主線後面幾章的 Boss 掉的:n 件強化過的裝備
pub fn loot(g: &mut Game, p: [f32; 3], n: usize) {
    for _ in 0..n {
        let id = gear::id(2 + (g.rnd() * 6.0) as usize % 6, (g.rnd() * 5.0) as usize % 5);
        let gg = gear::roll(gear::Src::Strong(3), &mut || g.rnd());
        let v = [(g.rnd() - 0.5) * 4.0, 4.5, (g.rnd() - 0.5) * 4.0];
        g.drops.spawn(Slot { id, n: 1, g: gg }, [p[0], p[1] + 1.0, p[2]], v, 0.8);
    }
}

/// 打倒帶頭的(房主或一個人玩):今晚結束,剩下的都散了
pub fn won(g: &mut Game, inv: &mut Inv, p: [f32; 3]) {
    scatter(g);
    g.story.walk = Walk { rest: 30.0, ..default() };
    g.story.fell.push((WALK, p, false));
    loot(g, p, 2);
    g.sfx.play(sound::Snd::Chime);
    tell(&g.net, inv, "面具裂開了。他背上有一對折斷的翅膀");
}

/// 每一幀(房主或一個人玩)
pub fn tick(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>) {
    if g.net.guest() || g.story.squares.is_empty() {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    g.story.walk.rest = (g.story.walk.rest - dt).max(0.0);
    let q = plaza(&g.story);
    let near = |p: [f32; 3]| (p[0] - q.x as f32).hypot(p[2] - q.z as f32) < NEAR && p[1] > (q.y - 12) as f32;
    let mine = !inv.creative && !g.health.dead && near(me.body.pos);
    let dark = night(g.clock.tod) && !g.story.peace;
    if !g.story.walk.on {
        if !dark || g.story.walk.rest > 0.0 {
            return;
        }
        let id = format!("m{WALK}");
        let want = mine && g.quests.list.iter().any(|o| o.id == id && o.step == 1) || g.net.guests_on(&format!("{id} 1 ")).into_iter().any(near);
        if want && !mine && !g.world.loaded(q.x, q.z) {
            // 只有客人在守、房主走遠了:村子沒有載入,走不進來
            g.story.walk.rest = 90.0;
            tell(&g.net, &mut inv, "房主也要在櫻花村附近,無臉才會走進來");
        } else if want {
            g.story.walk = Walk { on: true, t: -7.0, ..default() };
            g.sfx.play(sound::Snd::Bell);
            tell(&g.net, &mut inv, "燈籠暗了一下。有人從村口走進來……");
        }
        return;
    }
    // 沒有人在守、天亮了:散掉
    let crowd = mine as usize + g.net.players.iter().filter(|o| !o.dead && !o.cr && near(o.p)).count();
    g.story.walk.gone = if crowd > 0 { 0.0 } else { g.story.walk.gone + dt };
    if !dark || g.story.walk.gone > HOLD {
        rage(&mut g, if dark { 40 } else { 16 });
        scatter(&mut g);
        g.story.walk = Walk { rest: 20.0, ..default() };
        tell(&g.net, &mut inv, if dark { "沒有人守著村子。他們砸了幾棟房子,走回鳥居裡了" } else { "天亮了,無臉都不見了。今晚他們還會來" });
        return;
    }
    g.story.walk.t += dt;
    let Walk { wave, out, t, .. } = g.story.walk;
    if t < 0.0 {
        return;
    }
    if !out {
        spawn(&mut g, &mut inv, &q, wave, crowd);
        return;
    }
    wreck(&mut g, dt, crowd);
    let left = g.mobs.all(&g.mob_q).filter(|m| matches!(m.k, KIND | LEAD)).count();
    if wave + 1 < WAVES.len() && t > 1.0 && (left == 0 || t > LONG) {
        g.story.walk = Walk { on: true, wave: wave + 1, t: -5.0, ..default() };
    } else if wave + 1 == WAVES.len() && t > 1.0 && !g.mobs.all(&g.mob_q).any(|m| m.k == LEAD) {
        // 帶頭的不見了(掉進虛空、被清掉):這一波重來
        g.story.walk = Walk { on: true, wave, t: -5.0, ..default() };
    }
}

/// 砸 p 旁邊的房子,冒灰塵
fn smash(g: &mut Game, p: [f32; 3], r: f32, n: usize) -> usize {
    let dir = g.saves.dir.clone();
    let Game { world, story, .. } = &mut *g;
    let story = &mut **story;
    let gone = ruin::hit(world, &mut story.ruin, &story.homes, Some(&dir), p, r, n);
    for (c, _) in gone.iter().step_by(gone.len() / 6 + 1) {
        g.fx.puff(&Puff::new([c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5], 0x8a7458, 10, 0.8, 1.4));
    }
    if !gone.is_empty() {
        g.sfx.at(sound::Snd::Boom, p);
    }
    gone.len()
}

/// 示範用:把大門兩邊的民家砸壞
pub(crate) fn demo_smash(g: &mut Game) {
    for l in g.story.homes.clone().iter().filter(|l| l.k == build::HOUSE).skip(1).take(2) {
        let c = l.at(5, 4, 3);
        smash(g, c.map(|v| v as f32 + 0.5), 7.0, 200);
    }
}

/// 守不住、天亮要走了:還站著的每一個再砸一次
fn rage(g: &mut Game, n: usize) {
    let at: Vec<[f32; 3]> = g.mobs.all(&g.mob_q).filter(|m| matches!(m.k, KIND | LEAD)).map(|m| m.raze.unwrap_or([m.x, m.y, m.z])).take(4).collect();
    for p in at {
        smash(g, [p[0], p[1] + 2.0, p[2]], 6.0, n);
    }
}

/// 走到房子旁邊的,每 2.5 秒砸一次;帶頭的落地那一下震垮大門兩邊的屋頂
fn wreck(g: &mut Game, dt: f32, crowd: usize) {
    if !g.story.walk.fell && g.mobs.all(&g.mob_q).any(|m| m.k == LEAD && m.en < entrance::FULL - entrance::HIT) {
        g.story.walk.fell = true;
        let q = plaza(&g.story);
        for x in [-10, 10] {
            let [x, z] = q.at(x, 18);
            smash(g, [x as f32 + 0.5, q.y as f32 + 6.0, z as f32 + 0.5], 6.0, 70);
        }
        squad(g, &q, WAVES.len() - 1, crowd);
    }
    g.story.walk.smash += dt;
    if g.story.walk.smash < 2.5 {
        return;
    }
    g.story.walk.smash = 0.0;
    let at: Vec<([f32; 3], usize, bool)> = g.mobs.all(&g.mob_q).filter(|m| matches!(m.k, KIND | LEAD) && m.en <= 0.0).map(|m| ([m.x, m.y + 1.2, m.z], m.k, m.raze.is_some_and(|r| (r[0] - m.x).hypot(r[2] - m.z) < 2.0))).collect();
    for (p, k, there) in at {
        if there || k == LEAD {
            smash(g, p, if k == LEAD { 4.0 } else { 3.6 }, if k == LEAD { 14 } else { 6 });
        }
    }
}

/// 放出第 wave 波。最後一波先出帶頭的,其他人等他落地才從四面進來(不會擋到出場的鏡頭)
fn spawn(g: &mut Game, inv: &mut Inv, q: &square::Square, wave: usize, crowd: usize) {
    if wave + 1 < WAVES.len() {
        if !squad(g, q, wave, crowd) {
            g.story.walk.t = -2.0;
            return;
        }
        tell(&g.net, inv, ["第一波,從大門走進來了", "第二波,神社後面也有"][wave]);
    } else {
        let peace = g.story.peace;
        let ([x, z], [ox, oz]) = (q.at(0, 19), q.at(0, 30));
        let out = ((ox - x) as f32).atan2((oz - z) as f32);
        let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = g;
        // 出不來(村口被擋住、別的 Boss 還在)就等一下再試
        if mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_boss(world, WALK, 0, WALK, peace, [x as f32 + 0.5, q.y as f32, z as f32 + 0.5], out, None).is_err() {
            g.story.walk.t = -3.0;
            return;
        }
    }
    (g.story.walk.out, g.story.walk.t) = (true, 0.0);
}

/// 第 wave 波的那幾個走進來。一個都站不下回傳 false
fn squad(g: &mut Game, q: &square::Square, wave: usize, crowd: usize) -> bool {
    let d = doors(wave);
    let at: Vec<[f32; 3]> = (0..WAVES[wave] + 2 * crowd.saturating_sub(1))
        .filter_map(|i| {
            let [x, z] = d[i % d.len()];
            // 排成一群,前後左右錯開
            let (a, b) = ((i / d.len()) as i32, (i * 7 % 5) as i32 - 2);
            let (dx, dz) = if z != 0 { (b * 2, z.signum() * a) } else { (x.signum() * a, b * 2) };
            (0..4).find_map(|k| foot(&g.world, q, x + dx + k, z + dz))
        })
        .collect();
    let Some(&first) = at.first() else { return false };
    // 有人住的房子門口,近的先
    let mut doors: Vec<[f32; 3]> = g.story.homes.iter().filter(|l| l.k < lodge::LODGE && (l.x - q.x).abs().max((l.z - q.z).abs()) < 50).filter_map(|l| build::rooms(l.k).map(|r| l.at(r.door[0], r.door[1], r.door[2] - 2))).map(|c| [c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5]).collect();
    doors.sort_by_key(|d| (d[0] - first[0]).hypot(d[2] - first[2]) as i32);
    let mut herd = g.herd();
    for (n, &p) in at.iter().enumerate() {
        let i = herd.add(KIND, p);
        let m: &mut mobs::Mob = &mut herd.list[i];
        // 跟召喚符叫的一樣:進得了村子、不怕天亮。單數的不理你,去拆房子
        (m.called, m.ck) = (true, 1.0);
        m.raze = (n % 2 == 1 && !doors.is_empty()).then(|| doors[n / 2 % doors.len()]);
        m.yw = (q.x as f32 - p[0]).atan2(q.z as f32 - p[2]);
    }
    drop(herd);
    for &p in &at {
        g.fx.puff(&Puff::new([p[0], p[1] + 1.0, p[2]], 0x1c1830, 14, 0.9, 1.6));
        g.sfx.at(sound::Snd::MobGrowl, p);
    }
    true
}

/// 黑色的鳥居開著:走到這一章的人看得到裡面冒出黑霧
pub fn gate(time: Res<Time>, (quests, terrain, story): (Res<village::Quests>, Res<Terrain>, Res<Story>), mut fx: ResMut<fx::Fx>, me: Single<&Me>, mut t: Local<f32>) {
    if (quests.ch as usize) < WALK || !story.arenas.iter().any(|a| a.r == arena::SKY) {
        return;
    }
    let p = terrain.0.nameless().gate();
    if (p[0] - me.body.pos[0]).hypot(p[2] - me.body.pos[2]) > 40.0 {
        return;
    }
    *t += time.delta_secs().min(0.1);
    while *t > 0.05 {
        *t -= 0.05;
        let k = (time.elapsed_secs() * 7.3).sin();
        fx.puff(&Puff::new([p[0] + k * 1.2, p[1] + 1.2 + (k * 9.1).cos(), p[2] + (k * 5.7).sin() * 1.2], if k > 0.6 { 0x6a5ad0 } else { 0x120f1e }, 2, 0.5, 0.6));
    }
}
