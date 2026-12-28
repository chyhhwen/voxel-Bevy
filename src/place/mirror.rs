//! 鳥居裡的村子(主線第九章):跟你的櫻花村一模一樣,你蓋的房子也在,可是燈全熄了,天也沒有亮過。
//!
//! 位置固定在很遠的 (X, Z),那一帶(`terrain::beyond`)地形是空的,走路到不了。接到第九章的人走近黑色的鳥居,就照那一刻的櫻花村抄一份
//! (sites.rs 蓋,一個世界一次),箱子、床、作物、水不抄。裡面的方塊不能挖也不能放(`World::set` 擋掉),只有熄掉的石燈籠點得亮。
//!
//! 玩法由房主算(`tick`):暗的地方一直有無臉,走進點亮的燈旁邊就想起自己是誰;點亮 `NEED` 盞,「吞燈」就來了。
//! 打倒他,天就亮了。主線做完第九章的人看到的都是天亮的(`Clock::still`)。

use crate::block::*;
use crate::mobs::{self, Puff};
use crate::square::{self, Square};
use crate::terrain::beyond;
use crate::ui::Inv;
use crate::world::{CH, World};
use crate::*;

/// 主線第幾章、`Kind::reg`、「Boss 打倒了」的編號
pub const DUSK: usize = 8;
/// 吞燈在 `mobs::KINDS` 的第幾個
pub const BIG: usize = 21;
/// 廣場的中間
pub const X: i32 = 8000;
pub const Z: i32 = 0;
/// 抄多大一片(離廣場中間幾格)
const R: i32 = 45;
/// 蓋的時候動到多遠
pub const REACH: i32 = R + 4;
/// 點亮幾盞他才來
pub const NEED: usize = 12;
/// 一盞燈照多遠
const LIGHT: f32 = 6.5;
/// 出去的鳥居在村子座標的 z(進來的人站在它前面幾格)
const EXIT: i32 = 38;
/// 村子盡頭那座白色鳥居的 z
const ROAD: i32 = -34;

/// 在鳥居裡的村子(同一帶還有雲上的城)
pub fn within(p: [f32; 3]) -> bool {
    beyond(p[0] as i32, p[2] as i32) && !crate::cloud::within(p)
}
/// 那邊的廣場:高度、大門朝哪都跟原本的一樣
pub fn there(q: &Square) -> Square {
    Square { x: X, z: Z, ..*q }
}
pub fn home(story: &Story) -> Option<Square> {
    story.squares.iter().find(|q| q.k == 0).copied()
}

/// 抄過去的樣子:會亮的都熄掉,會動、有人用的拿掉
fn copy(b: u8) -> u8 {
    match b {
        TOURO => TOURO_OFF,
        TORCH | LANTERN | SHRINE | NAIL | SPRINK | SPRINK2 | 22..=24 | LAVA => AIR,
        WATER => ICE,
        MAGMA => BASALT,
        _ if is_farm(b) => DIRT,
        _ if b >= CROP0 || is_bed(b) || is_chest(b) => AIR,
        _ => b,
    }
}

/// 照 home 抄一份到 w。q:原本的廣場;broken:正壞著、還沒補好的房子
pub fn build(w: &mut World, home: &World, q: &Square, broken: &[([i32; 3], u8)]) {
    w.free = true;
    let fix: std::collections::HashMap<[i32; 3], u8> = broken.iter().copied().collect();
    let edge = |x: i32, z: i32| R as f32 - 3.0 + 3.0 * ((x as f32 * 0.31).sin() + (z as f32 * 0.27).cos());
    for z in -R - 3..=R + 3 {
        for x in -R - 3..=R + 3 {
            let d = (x as f32).hypot(z as f32);
            if d > edge(x, z) {
                continue;
            }
            // 底下像一座浮著的島:中間厚、邊上薄
            let deep = (2.0 + 13.0 * (1.0 - d / (R as f32 + 4.0)).powf(0.6) + (x as f32 * 0.9).sin() + (z as f32 * 0.8).sin()) as i32;
            for y in (q.y - 1 - deep).max(1)..CH {
                let c = [q.x + x, y, q.z + z];
                let b = match home.get(c[0], c[1], c[2]) {
                    AIR => fix.get(&c).copied().unwrap_or(AIR),
                    b => b,
                };
                // 山坡挖空的洞補起來
                let b = if b == AIR && y < q.y - 4 { STONE } else { copy(b) };
                if b != AIR {
                    w.set(X + x, y, Z + z, b);
                }
            }
        }
    }
    // 石燈籠都要在(你拆掉的也補回來),旁邊留得出站的地方
    let m = there(q);
    for [x, z] in square::LAMPS {
        let [x, z] = m.at(x, z);
        if !solid(w.get(x, q.y - 1, z)) {
            w.set(x, q.y - 1, z, PAVING);
        }
        w.set(x, q.y, z, TOURO_OFF);
        w.set(x, q.y + 1, z, AIR);
    }
    // 進來的地方:一條石板,盡頭是黑色的鳥居
    for z in 26..=EXIT + 2 {
        for x in -2..=2 {
            let [a, b] = m.at(x, z);
            w.set(a, q.y - 1, b, PAVING);
            w.set(a, q.y - 2, b, STONE);
            for y in q.y..q.y + 4 {
                if z != EXIT && z > 30 {
                    w.set(a, y, b, AIR);
                }
            }
        }
    }
    // 神社後面,村子的盡頭:一座白色的鳥居,天亮以後路才開
    for z in ROAD - 3..=ROAD + 3 {
        for x in -4..=4 {
            let [a, b] = m.at(x, z);
            if x.abs() <= 3 {
                w.set(a, q.y - 1, b, PAVING);
                w.set(a, q.y - 2, b, STONE);
            }
            for y in q.y..q.y + 10 {
                w.set(a, y, b, AIR);
            }
        }
    }
    for (at, id) in [(EXIT, BASALT), (ROAD, CLOUD)] {
        let mut put = |x: i32, y: i32| {
            let [a, b] = m.at(x, at);
            w.set(a, q.y + y, b, id);
        };
        for y in 0..=6 {
            put(-3, y);
            put(3, y);
        }
        for x in -4..=4 {
            put(x, 5);
            put(x, 7);
        }
    }
    w.free = false;
}

/// 村子盡頭的白色鳥居
pub fn road(q: &Square) -> [f32; 3] {
    let [x, z] = there(q).at(0, ROAD);
    [x as f32 + 0.5, q.y as f32, z as f32 + 0.5]
}
/// 出去的鳥居、進來站的地方(腳)
pub fn exit(q: &Square) -> [f32; 3] {
    let [x, z] = there(q).at(0, EXIT);
    [x as f32 + 0.5, q.y as f32, z as f32 + 0.5]
}
pub fn door(q: &Square) -> [i32; 3] {
    let [x, z] = there(q).at(0, EXIT - 5);
    [x, q.y, z]
}

/// 哪幾盞亮著、哪幾盞還沒(`LAMPS` 的順序;沒載入的都不算)
fn lamps(w: &World, q: &Square) -> (Vec<[i32; 3]>, Vec<[i32; 3]>) {
    let m = there(q);
    let all = square::LAMPS.iter().map(|l| m.at(l[0], l[1])).map(|[x, z]| [x, q.y, z]);
    let (on, off): (Vec<_>, Vec<_>) = all.filter(|c| matches!(w.get(c[0], c[1], c[2]), TOURO | TOURO_OFF)).partition(|c| w.get(c[0], c[1], c[2]) == TOURO);
    (on, off)
}
fn far(a: [f32; 3], c: [i32; 3]) -> f32 {
    (a[0] - c[0] as f32 - 0.5).hypot(a[2] - c[2] as f32 - 0.5)
}

/// 對著熄掉的石燈籠按右鍵:點亮(客人點的,房主那邊收到這一格也會亮)
pub fn light(g: &mut Game, inv: &mut Inv, c: [i32; 3]) {
    if g.world.set(c[0], c[1], c[2], TOURO) {
        inv.swing = 0.18;
        let p = [c[0] as f32 + 0.5, c[1] as f32 + 0.8, c[2] as f32 + 0.5];
        g.sfx.at(sound::Snd::Bell, p);
        g.fx.puff(&Puff::new(p, 0xffd890, 22, 1.0, 2.4));
    }
}

/// 房主:那邊現在怎麼樣(不存檔;亮了哪幾盞看方塊就知道)
#[derive(Default)]
pub struct Dusk {
    /// 下一個走出來還要幾秒、吞燈下一次吞燈還要幾秒、還要等幾秒他才來
    pub next: f32,
    eat: f32,
    rest: f32,
    /// 吞燈落地那一下吞過了沒
    ate: bool,
    /// 上次說亮了幾盞
    told: usize,
}

/// 每一幀(房主或一個人玩):有接到第九章、還沒打完的人在裡面才算
pub fn tick(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>) {
    if g.net.guest() {
        return;
    }
    let Some(q) = home(&g.story) else { return };
    let dt = time.delta_secs().min(0.1);
    g.story.dusk.rest = (g.story.dusk.rest - dt).max(0.0);
    let inside = within;
    let id = format!("m{DUSK}");
    let mut who: Vec<[f32; 3]> = g.net.players.iter().filter(|o| !o.dead && !o.cr && inside(o.p)).map(|o| o.p).collect();
    if !g.health.dead && !inv.creative && inside(me.body.pos) {
        who.push(me.body.pos);
    }
    let doing = g.quests.list.iter().any(|o| o.id == id && o.step < 2) || [0, 1].iter().any(|s| !g.net.guests_on(&format!("{id} {s} ")).is_empty());
    if who.is_empty() {
        // 大家都倒下了:他走回廣場中間等
        let ([x, z], y) = (there(&q).at(0, 1), q.y as f32);
        if let Some(m) = g.herd().list.iter_mut().find(|m| m.k == BIG && m.en <= 0.0) {
            (m.x, m.y, m.z) = (x as f32 + 0.5, y, z as f32 + 0.5);
        }
    }
    if who.is_empty() || !doing || g.story.peace || !g.world.loaded(X, Z) {
        return;
    }
    let (on, off) = lamps(&g.world, &q);
    if off.is_empty() && g.story.dusk.rest <= 0.0 && !g.mobs.all(&g.mob_q).any(|m| m.k == BIG) {
        // 以前有人打完了,又有人接到這一章:從全暗開始
        put_out(&mut g, &on);
        return;
    }
    // 走進燈光裡的:想起自己是誰
    let mut freed = vec![];
    {
        let mut herd = g.herd();
        for i in (0..herd.list.len()).rev() {
            let m = &herd.list[i];
            if m.k == faceless::KIND && inside([m.x, m.y, m.z]) && on.iter().any(|&c| far([m.x, m.y, m.z], c) < LIGHT - 2.0) {
                freed.push([m.x, m.y + 1.0, m.z]);
                herd.kill(i);
            }
        }
    }
    for &p in &freed {
        g.fx.puff(&Puff::new(p, 0xfff0c8, 26, 1.2, 2.6));
        g.sfx.at(sound::Snd::Chime, p);
    }
    let boss = g.mobs.all(&g.mob_q).find(|m| m.k == BIG).map(|m| ([m.x, m.y, m.z], m.en));
    if on.len() > g.story.dusk.told && boss.is_none() && on.len() < NEED {
        let say = match on.len() {
            1 => "燈亮了。光照得到的地方,他們進不來".to_string(),
            n => format!("亮了 {n} 盞,再 {} 盞", NEED - n),
        };
        faceless::tell(&g.net, &mut inv, &say);
    }
    g.story.dusk.told = on.len();
    // 暗的地方一直有人走出來;吞燈在的時候少一點
    g.story.dusk.next -= dt;
    let here = g.mobs.all(&g.mob_q).filter(|m| m.k == faceless::KIND).count();
    let most = if boss.is_some() { 2 } else { 3 + (on.len() / 3) } + who.len();
    if g.story.dusk.next <= 0.0 && here < most && boss.is_none_or(|b| b.1 <= 0.0) {
        g.story.dusk.next = 2.4;
        let p = who[(g.rnd() * who.len() as f32) as usize % who.len()];
        let (a, r) = (g.rnd() * std::f32::consts::TAU, 13.0 + g.rnd() * 9.0);
        let c = there(&q).local((p[0] + a.cos() * r) as i32, (p[2] + a.sin() * r) as i32);
        if let Some(p) = faceless::foot(&g.world, &there(&q), c[0], c[1]).filter(|p| p[1] < q.y as f32 + 2.0 && on.iter().all(|&c| far(*p, c) > LIGHT + 1.0)) {
            let mut herd = g.herd();
            let i = herd.add(faceless::KIND, p);
            let m: &mut mobs::Mob = &mut herd.list[i];
            (m.called, m.ck) = (true, 1.0);
            drop(herd);
            g.fx.puff(&Puff::new([p[0], p[1] + 1.0, p[2]], 0x1c1830, 14, 0.9, 1.6));
        }
    }
    // 吞燈
    let Some((bp, en)) = boss else {
        if on.len() >= NEED && g.story.dusk.rest <= 0.0 {
            let m = there(&q);
            let ([x, z], [ox, oz]) = (m.at(0, 1), m.at(0, 9));
            let a = ((ox - x) as f32).atan2((oz - z) as f32) + std::f32::consts::PI;
            let peace = g.story.peace;
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            let up = mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_boss(world, DUSK, 0, DUSK, peace, [x as f32 + 0.5, q.y as f32, z as f32 + 0.5], a, None).is_ok();
            g.story.dusk.rest = 5.0;
            (g.story.dusk.ate, g.story.dusk.eat) = (!up, 12.0);
        }
        return;
    };
    if !g.story.dusk.ate && en < entrance::FULL - entrance::HIT {
        g.story.dusk.ate = true;
        put_out(&mut g, &on);
        faceless::tell(&g.net, &mut inv, "他把燈全吞了。再點起來!光照著他,才傷得到他");
    }
    if en > 0.0 {
        return;
    }
    let lit = on.iter().any(|&c| far(bp, c) < LIGHT + 3.0);
    let mut herd = g.herd();
    if let Some(m) = herd.list.iter_mut().find(|m| m.k == BIG) {
        m.shade = !lit;
    }
    drop(herd);
    // 隔一陣子吞掉旁邊的一盞;光照著他太久,或附近的燈都暗著,就不吞
    g.story.dusk.eat -= dt;
    if g.story.dusk.eat <= 0.0 {
        g.story.dusk.eat = 11.0;
        let near = on.iter().copied().min_by(|a, b| far(bp, *a).total_cmp(&far(bp, *b))).filter(|&c| far(bp, c) < 9.0);
        if let Some(c) = near {
            put_out(&mut g, &[c]);
        }
    }
    if off.is_empty() {
        g.story.dusk.eat = g.story.dusk.eat.min(4.0);
    }
}

/// 把這幾盞熄掉
fn put_out(g: &mut Game, l: &[[i32; 3]]) {
    g.world.free = true;
    for c in l {
        g.world.set(c[0], c[1], c[2], TOURO_OFF);
    }
    g.world.free = false;
    for c in l {
        g.fx.puff(&Puff::new([c[0] as f32 + 0.5, c[1] as f32 + 0.8, c[2] as f32 + 0.5], 0x1c1830, 16, 0.8, 1.8));
        g.sfx.at(sound::Snd::MobGrowl, [c[0] as f32 + 0.5, c[1] as f32 + 0.8, c[2] as f32 + 0.5]);
    }
}

/// 打倒吞燈(房主或一個人玩):燈全部亮起來,剩下的人都想起來了。畫面(天亮)是 entrance.rs 演的,每個人自己演
pub fn won(g: &mut Game, inv: &mut Inv, p: [f32; 3]) {
    if let Some(q) = home(&g.story) {
        let (_, off) = lamps(&g.world, &q);
        g.world.free = true;
        for c in off {
            g.world.set(c[0], c[1], c[2], TOURO);
        }
        g.world.free = false;
    }
    let mut herd = g.herd();
    for i in (0..herd.list.len()).rev() {
        if herd.list[i].k == faceless::KIND {
            herd.kill(i);
        }
    }
    drop(herd);
    g.story.dusk = Dusk { rest: 60.0, told: 99, ..default() };
    g.story.fell.push((DUSK, p, false));
    faceless::loot(g, p, 3);
    faceless::tell(&g.net, inv, "他吐出了所有的光。村子盡頭的路開了");
}

/// 走過鳥居:外面的(無名神社後面)走進去、裡面的走出來;掉下去的接回來。每個人自己過,客人要房主也在旁邊
pub fn pass(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>, sites: Res<sites::Sites>, mut show: ResMut<entrance::Show>, mut st: Local<(f32, bool, bool, f32)>) {
    let Some(q) = home(&g.story) else { return };
    let p = me.body.pos;
    let inside = within(p);
    let id = format!("m{DUSK}");
    // 天亮了沒:石燈籠全亮著、吞燈不在(方塊會存檔,大家看到的一樣)
    let (on, off) = if inside { lamps(&g.world, &q) } else { default() };
    let after = !on.is_empty() && off.is_empty() && !g.mobs.all(&g.mob_q).any(|m| m.k == BIG);
    // 天色:一直是半夜;天亮那一段演到一半,太陽才從海平面上來
    let tod = if let Some(t) = show.dawn() { 0.98 + 0.29 * ((t - 2.5) / 6.0).clamp(0.0, 1.0) } else if after { 1.27 } else { 0.98 };
    g.clock.still = inside.then_some(if tod >= 1.0 { tod - 1.0 } else { tod });
    show.sq = inside.then(|| there(&q));
    show.road = after.then(|| Vec3::from_array(road(&q)));
    st.0 = (st.0 - time.delta_secs()).max(0.0);
    if g.story.warp.is_some() || !me.ready || g.health.dead {
        return;
    }
    let close = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[2] - b[2]);
    if inside {
        st.3 += time.delta_secs();
        // 整座村子都載入了才演;看得比較近的(視野設得小)最多等 3 秒
        if !st.1 && g.world.loaded(X, Z) && (st.3 > 3.0 || [-R, 0, R].iter().all(|dx| [-R, 0, R].iter().all(|dz| g.world.loaded(X + dx, Z + dz)))) {
            // 剛進來:第一眼
            st.1 = true;
            show.play(if after { entrance::HOME } else { entrance::FIRST }, there(&q));
            inv.notes.push(prog::Ev::Sky);
            if g.story.peace && !after {
                inv.toast_for("和平模式裡他們不會出來,先到設定關掉", 6.0);
            }
        }
        if p[1] < q.y as f32 - 22.0 {
            g.story.warp = Some((door(&q), false));
            inv.toast("風把你托了回來");
        } else if after && close(p, road(&q)) < 3.0 && !st.2 && g.quests.ch as usize <= DUSK + 1 && g.quests.list.iter().all(|o| o.id != "m9") {
            st.2 = true;
            inv.toast_for("風從鳥居裡一直往上吹。雲上面好像有一座城,現在的風還托不起你", 6.0);
            g.sfx.play(sound::Snd::Breeze);
        } else if st.0 <= 0.0 && close(p, exit(&q)) < 1.6 && (p[1] - q.y as f32).abs() < 3.0 {
            let s = g.terrain.0.nameless();
            let [x, z] = s.back();
            g.story.warp = Some(([x, nameless::F + 1, z], false));
            g.sfx.play(sound::Snd::Breeze);
            st.0 = 4.0;
        }
        return;
    }
    (st.1, st.2, st.3) = (false, false, 0.0);
    let gate = g.terrain.0.nameless().gate();
    let on = g.quests.list.iter().any(|o| o.id == id) || g.quests.ch as usize > DUSK;
    let near = close(p, gate);
    if !on || near > 40.0 || (p[1] - gate[1]).abs() > 12.0 {
        return;
    }
    if !g.net.guest() {
        g.story.want_mirror = true;
    }
    if near > 1.7 || st.0 > 0.0 {
        return;
    }
    st.0 = 3.0;
    if g.net.guest() && !g.net.players.iter().any(|o| o.id == 1 && within(o.p)) {
        // 房主進去了才確定那邊蓋好了
        inv.toast("等房主先走進去,你再跟上來");
    } else if !g.net.guest() && !sites.done.contains("m") {
        inv.toast("裡面什麼都看不到。再等一下");
    } else {
        g.story.warp = Some((door(&q), false));
        g.sfx.play(sound::Snd::Hum);
    }
}
