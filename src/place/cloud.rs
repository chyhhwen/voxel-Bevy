//! 雲上的城(主線第十章,最後一章):風羽族住過的地方,現在一個人都沒有,頭上掛著一顆很大的暗核。
//!
//! 位置固定在 (X, Z),跟鳥居裡的村子同一帶(`terrain::beyond`)。中間一座城,外面五座浮島,一座一個地區;
//! 島跟島之間走進往上吹的風就飛得過去(`Ride`),不用會飛。亮著沒有都看方塊,不另外存檔:
//! 五座島的風燈(`lamp`)、城裡祭壇那一盞(`altar`,打倒暗核才會亮)。
//!
//! 玩法由房主算(`tick`):踏上一座島,那一區的妖怪就圍上來,打完才點得亮風燈;五盞都亮了,暗核就掉下來。
//! 大場面(雲海、頭上的暗核、結局)在 mob/finale.rs,每個人的畫面自己演。

use crate::block::*;
use crate::mobs::{self, Puff};
use crate::square::Square;
use crate::terrain::beyond;
use crate::ui::Inv;
use crate::world::World;
use crate::*;

/// 主線第幾章、`Kind::reg`、「Boss 打倒了」的編號
pub const HEAVEN: usize = 9;
/// 暗核在 `mobs::KINDS` 的第幾個
pub const CORE: usize = 22;
pub const X: i32 = 8600;
pub const Z: i32 = 0;
/// 站的地方多高
pub const F: i32 = 40;
/// 中間那座多大、浮島離中間多遠、浮島多大
const R: i32 = 27;
const OUT: f32 = 64.0;
const ISLE: i32 = 11;
pub const REACH: i32 = 82;
/// 進來的人站的 z;白色鳥居在它後面
const GATE: i32 = 24;
/// 飛一趟幾秒
const FLY: f32 = 2.6;
const WINDS: [&str; 5] = ["草原", "森林", "砂丘", "火山", "雪山"];

pub fn within(p: [f32; 3]) -> bool {
    p[0] > 8300.0 && beyond(p[0] as i32, p[2] as i32)
}
/// 當成一個廣場(鏡頭、站的地方用)
pub fn plaza() -> Square {
    Square { x: X, z: Z, y: F, r: 0, k: 0 }
}
/// 第 i 座島在哪個方向(單位長)
fn way(i: usize) -> [f32; 2] {
    let a = (36.0 + 72.0 * i as f32).to_radians();
    [a.sin(), a.cos()]
}
/// 第 i 座島的中間
pub fn isle(i: usize) -> [i32; 2] {
    let d = way(i);
    [X + (d[0] * OUT) as i32, Z + (d[1] * OUT) as i32]
}
/// 第 i 座島的風燈
pub fn lamp(i: usize) -> [i32; 3] {
    let [x, z] = isle(i);
    [x, F + 1, z]
}
pub fn altar() -> [i32; 3] {
    [X, F + 1, Z - 12]
}
pub fn door() -> [i32; 3] {
    [X, F, Z + GATE - 4]
}
fn mid(c: [i32; 3]) -> [f32; 3] {
    [c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5]
}
/// 往上吹的風:從哪裡走進去、飛到哪裡。前五個從城裡出去,後五個回來
pub fn vents() -> [[[f32; 3]; 2]; 10] {
    std::array::from_fn(|n| {
        let i = n % 5;
        let (d, c) = (way(i), isle(i));
        let city = |r: f32| [X as f32 + 0.5 + d[0] * r, F as f32, Z as f32 + 0.5 + d[1] * r];
        let isle = |r: f32| [c[0] as f32 + 0.5 - d[0] * r, F as f32, c[1] as f32 + 0.5 - d[1] * r];
        if n < 5 { [city(21.0), isle(5.0)] } else { [isle(8.5), city(16.5)] }
    })
}
/// 五座島亮了沒、祭壇亮了沒。None:還沒載入
pub fn lit(w: &World) -> Option<([bool; 5], bool)> {
    let on = |c: [i32; 3]| match w.get(c[0], c[1], c[2]) {
        TOURO => Some(true),
        TOURO_OFF => Some(false),
        _ => None,
    };
    let mut l = [false; 5];
    for (i, l) in l.iter_mut().enumerate() {
        *l = on(lamp(i)).unwrap_or(false);
    }
    Some((l, on(altar())?))
}

// ---- 蓋 ----

/// 每一欄固定的亂數 0–1
fn noise(x: i32, z: i32) -> f32 {
    let mut k = (x as u32).wrapping_mul(0x8da6_b343) ^ (z as u32).wrapping_mul(0xd816_3841);
    k ^= k >> 13;
    k = k.wrapping_mul(0x5bd1_e995);
    ((k ^ k >> 15) & 1023) as f32 / 1023.0
}

/// 一座浮島:上面平的,底下是一團雲,邊上的雲鼓起來一點
fn float(w: &mut World, cx: i32, cz: i32, r: i32, top: [u8; 2]) {
    let far = r + 4;
    for z in -far..=far {
        for x in -far..=far {
            // 兩層波浪疊起來,雲的邊才是一團一團的
            let n = 0.5 + 0.25 * ((x as f32 * 0.7).sin() + (z as f32 * 0.6 + x as f32 * 0.2).cos());
            let d = (x as f32).hypot(z as f32);
            let puff = r as f32 + 0.8 + 2.6 * n;
            if d > puff {
                continue;
            }
            let k = 1.0 - (d / puff).powi(2);
            let deep = 1 + (k * (3.0 + r as f32 * 0.3) + 2.0 * n * k.sqrt()) as i32;
            let (x, z) = (cx + x, cz + z);
            if d <= r as f32 + 0.3 {
                w.set(x, F - 1, z, top[0]);
                w.set(x, F - 2, z, top[1]);
            }
            for y in F - 2 - deep..F - 2 {
                w.set(x, y, z, CLOUD);
            }
            if d > r as f32 + 0.3 {
                w.set(x, F - 2, z, CLOUD);
            }
        }
    }
}

fn tree(w: &mut World, x: i32, z: i32, h: i32, leaf: u8) {
    for y in 0..h {
        w.set(x, F + y, z, WOOD);
    }
    for (a, b, c) in (-2..=2i32).flat_map(|a| (-2..=2i32).flat_map(move |b| (-1..=2i32).map(move |c| (a, b, c)))) {
        let round = if leaf == SUGI { a.abs() + b.abs() <= 2 - c.max(0) } else { a * a + b * b + c * c * 2 <= 6 };
        if round && w.get(x + a, F + h + c, z + b) == AIR {
            w.set(x + a, F + h + c, z + b, leaf);
        }
    }
}

/// 一層樓:白牆、紅柱、紙窗,上面一片往外伸的屋頂
fn storey(w: &mut World, cx: i32, cz: i32, y: i32, half: [i32; 2], high: i32) {
    let [a, b] = half;
    for z in -b - 2..=b + 2 {
        for x in -a - 2..=a + 2 {
            let (ex, ez) = (x.abs() - a, z.abs() - b);
            let mut set = |y: i32, id: u8| {
                w.set(cx + x, y, cz + z, id);
            };
            if ex <= 0 && ez <= 0 {
                set(y - 1, PLANK);
                for k in 0..high {
                    let wall = ex == 0 || ez == 0;
                    let post = ex == 0 && ez == 0 || wall && (x.abs() + z.abs()) % 4 == 0;
                    let door = z == b && x.abs() <= 1 && k < 3;
                    set(y + k, if !wall || door { AIR } else if post { LACQUER } else if (1..high - 1).contains(&k) { SHOJI } else { PLASTER });
                }
            }
            // 屋頂:往外伸兩格,邊上低一格,四個角翹起來
            let rim = ex.max(ez);
            let up = if rim == 2 && ex == 2 && ez == 2 { 1 } else if rim >= 1 { 0 } else { 1 };
            set(y + high - 1 + up, ROOF);
        }
    }
}

/// 白色的鳥居(中間在 (x, z),人從 z 方向走過去)
fn torii(w: &mut World, x: i32, z: i32) {
    for y in 0..=6 {
        w.set(x - 3, F + y, z, CLOUD);
        w.set(x + 3, F + y, z, CLOUD);
    }
    for a in -4..=4 {
        w.set(x + a, F + 5, z, CLOUD);
        w.set(x + a, F + 7, z, CLOUD);
    }
}

pub fn build(w: &mut World) {
    w.free = true;
    float(w, X, Z, R, [GRASS, DIRT]);
    // 廣場和往南的路
    for z in -14..=GATE {
        for x in -14..=14i32 {
            let d = (x as f32).hypot(z as f32);
            let id = if d <= 14.3 { if (8.0..9.2).contains(&d) || d < 2.3 { GRAVEL } else if d > 13.2 { PLASTER } else { PAVING } } else if x.abs() <= 2 && z > 0 { PAVING } else { continue };
            w.set(X + x, F - 1, Z + z, id);
        }
    }
    torii(w, X, Z + GATE);
    // 廣場旁邊六根柱子:上面的燈本來是熄的
    for i in 0..6 {
        let a = (30.0 + 60.0 * i as f32).to_radians();
        let (x, z) = (X + (a.sin() * 12.0).round() as i32, Z + (a.cos() * 12.0).round() as i32);
        for y in 0..5 {
            w.set(x, F + y, z, if y == 4 { LACQUER } else { CLOUD });
        }
        w.set(x, F + 5, z, TOURO_OFF);
    }
    // 祭壇、宮殿:三層,一層比一層小
    let [ax, ay, az] = altar();
    for (x, z) in (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))) {
        w.set(ax + x, ay - 1, az + z, PLASTER);
    }
    w.set(ax, ay, az, TOURO_OFF);
    storey(w, X, Z - 20, F, [8, 4], 5);
    storey(w, X, Z - 20, F + 6, [5, 3], 4);
    storey(w, X, Z - 20, F + 11, [3, 2], 4);
    for y in 0..4 {
        w.set(X, F + 16 + y, Z - 20, if y < 3 { LACQUER } else { GRAVEL });
    }
    // 空著的房子和樹
    for (x, z) in [(-19, 6), (19, 6)] {
        storey(w, X + x, Z + z, F, [3, 2], 4);
    }
    for (x, z) in [(-9, 17), (9, 17), (-16, 14), (16, 14), (-13, -16), (13, -16), (-20, -13), (20, -13), (-24, 13), (24, 13)] {
        if w.get(X + x, F, Z + z) == AIR && (x as f32).hypot(z as f32) > 14.5 {
            tree(w, X + x, Z + z, 4 + (x & 1), BLOOM0);
        }
    }
    // 五座浮島
    const TOP: [[u8; 2]; 5] = [[GRASS, DIRT], [GRASS, DIRT], [SAND, SAND], [BASALT, BASALT], [SNOWB, SNOWB]];
    for (i, top) in TOP.into_iter().enumerate() {
        let [cx, cz] = isle(i);
        float(w, cx, cz, ISLE, top);
        for z in -ISLE..=ISLE {
            for x in -ISLE..=ISLE {
                let (d, n) = ((x as f32).hypot(z as f32), noise(x + 40 * i as i32, z));
                // 中間和兩邊的風留空
                let open = d < 6.5 || {
                    let v = way(i);
                    let (px, pz) = (x as f32 + v[0] * 8.5, z as f32 + v[1] * 8.5);
                    px.hypot(pz) < 3.6
                };
                if open || d > ISLE as f32 - 0.7 || n > 0.12 {
                    continue;
                }
                let (x, z) = (cx + x, cz + z);
                match i {
                    0 => tree(w, x, z, 4, BLOOM0),
                    1 => tree(w, x, z, 7, SUGI),
                    2 => (0..3 + (n * 30.0) as i32).for_each(|y| {
                        w.set(x, F + y, z, SAND);
                    }),
                    3 => {
                        w.set(x, F - 1, z, MAGMA);
                        w.set(x + 1, F, z, BASALT);
                        w.set(x + 1, F + 1, z, BASALT);
                    }
                    _ => (0..2 + (n * 40.0) as i32).for_each(|y| {
                        w.set(x, F + y, z, ICE);
                    }),
                }
            }
        }
        // 風燈:石台、四根紅柱、一片屋頂
        for z in -2..=2i32 {
            for x in -2..=2i32 {
                w.set(cx + x, F - 1, cz + z, PAVING);
                for y in 0..=6 {
                    w.set(cx + x, F + y, cz + z, if x.abs() == 2 && z.abs() == 2 && y < 5 { LACQUER } else if y == 5 || y == 6 && x.abs() < 2 && z.abs() < 2 { ROOF } else { AIR });
                }
            }
        }
        w.set(cx, F, cz, PLASTER);
        let [x, y, z] = lamp(i);
        w.set(x, y, z, TOURO_OFF);
    }
    // 起風的地方:一圈白碎石
    for [p, _] in vents() {
        for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
            let (x, z) = (p[0].floor() as i32 + a, p[2].floor() as i32 + b);
            w.set(x, F - 1, z, if a == 0 && b == 0 { PLASTER } else { GRAVEL });
            (F..F + 4).for_each(|y| {
                w.set(x, y, z, AIR);
            });
        }
    }
    // 宮殿後面,底下還有一座很小的
    let [bx, by, bz] = BENCH;
    for (x, z) in (-6..=6i32).flat_map(|x| (-6..=6i32).map(move |z| (x, z))) {
        let d = (x as f32).hypot(z as f32);
        for k in 0..4 {
            if d < [5.0, 5.6, 4.4, 2.5][k as usize] {
                w.set(bx + x, by - 1 - k, bz + z, if k == 0 { GRASS } else { CLOUD });
            }
        }
    }
    for x in -1..=1 {
        w.set(bx + x, by, bz - 2, SLAB_WOOD);
    }
    w.free = false;
}
/// 長椅在哪(前面兩格)
pub const BENCH: [i32; 3] = [X, F - 9, Z - 37];

// ---- 玩 ----

/// 房主:現在怎麼樣(不存檔)
#[derive(Default)]
pub struct Heaven {
    /// 每座島的守衛:叫出來了沒
    out: [bool; 5],
    /// 暗核還要幾秒才下來、躲進黑暗裡幾次了、族人下一次幫忙還要幾秒
    rest: f32,
    hid: usize,
    help: f32,
    /// 說過要先打完了沒
    said: f32,
}
/// 正在飛:從哪裡、到哪裡、第幾秒
#[derive(Clone, Copy)]
pub struct Ride {
    a: Vec3,
    b: Vec3,
    t: f32,
}

fn near(a: [f32; 3], c: [f32; 3]) -> f32 {
    (a[0] - c[0]).hypot(a[2] - c[2])
}

/// 對風燈按右鍵。旁邊還有妖怪的點不亮
pub fn light(g: &mut Game, inv: &mut Inv, c: [i32; 3]) {
    let Some(i) = (0..5).find(|&i| lamp(i) == c) else {
        inv.toast(if c == altar() { "祭壇的燈點不亮。頭上那顆暗核把光都吸走了" } else { "點不亮。這裡沒有風" });
        return;
    };
    let p = mid(c);
    if g.mobs.all(&g.mob_q).any(|m| near([m.x, m.y, m.z], p) < 14.0) {
        inv.toast("風還吹不進來。先把圍上來的打倒");
        return;
    }
    if g.world.set(c[0], c[1], c[2], TOURO) {
        inv.swing = 0.18;
        g.sfx.play(sound::Snd::Chime);
        g.fx.puff(&Puff::new(p, 0xcfe6ff, 40, 1.6, 4.0));
        let left = lit(&g.world).map_or(0, |l| l.0.iter().filter(|v| !**v).count());
        let say = format!("{}的風回來了{}", WINDS[i], if left > 0 { format!(",還有 {left} 道") } else { "。五道風都到了,小心頭上!".into() });
        faceless::tell(&g.net, inv, &say);
    }
}

/// 每一幀(房主或一個人玩)
pub fn tick(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>) {
    if g.net.guest() {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    // 掉下去的怪物就沒了(那一帶底下是空的)
    {
        let mut herd = g.herd();
        for i in (0..herd.list.len()).rev() {
            let m = &herd.list[i];
            if m.kind().boss.is_none() && beyond(m.x as i32, m.z as i32) && m.y < if within([m.x, m.y, m.z]) { F as f32 - 12.0 } else { 0.0 } {
                herd.kill(i);
            }
        }
    }
    g.story.heaven.rest = (g.story.heaven.rest - dt).max(0.0);
    let id = format!("m{HEAVEN}");
    let mut who: Vec<[f32; 3]> = g.net.players.iter().filter(|o| !o.dead && !o.cr && within(o.p)).map(|o| o.p).collect();
    if !g.health.dead && !inv.creative && within(me.body.pos) {
        who.push(me.body.pos);
    }
    let c = mid([X, F, Z]);
    if who.is_empty() {
        if let Some(m) = g.herd().list.iter_mut().find(|m| m.k == CORE && m.en <= 0.0) {
            (m.x, m.y, m.z) = (c[0], c[1], c[2]);
        }
        return;
    }
    let doing = g.quests.list.iter().any(|o| o.id == id && o.step < 2) || [0, 1].iter().any(|s| !g.net.guests_on(&format!("{id} {s} ")).is_empty());
    let Some((on, done)) = lit(&g.world).filter(|_| doing && !g.story.peace) else { return };
    if done {
        // 以前有人打完了,又有人接到這一章:從頭來
        if g.story.heaven.rest <= 0.0 && !g.mobs.all(&g.mob_q).any(|m| m.k == CORE) {
            all(&mut g, TOURO_OFF);
            g.story.heaven = Heaven::default();
        }
        return;
    }
    // 踏上一座島:那一區的妖怪圍上來
    for i in 0..5 {
        let [x, z] = isle(i);
        let c = [x as f32 + 0.5, F as f32, z as f32 + 0.5];
        let n = who.iter().filter(|p| near(**p, c) < 9.0 && (p[1] - c[1]).abs() < 8.0).count();
        if on[i] || n == 0 {
            // 走光了、沒打完:下次再來
            if g.story.heaven.out[i] && !on[i] && who.iter().all(|p| near(*p, c) > 30.0) {
                g.story.heaven.out[i] = false;
                let mut herd = g.herd();
                for j in (0..herd.list.len()).rev() {
                    if near([herd.list[j].x, 0.0, herd.list[j].z], c) < 20.0 {
                        herd.kill(j);
                    }
                }
            }
            continue;
        }
        if std::mem::replace(&mut g.story.heaven.out[i], true) {
            continue;
        }
        let k = prog::REG_MOBS[i];
        let mut at = vec![];
        for j in 0..2 + n {
            let a = j as f32 * std::f32::consts::TAU / (2 + n) as f32 + 0.6;
            let p = [c[0] + a.sin() * 6.0, F as f32, c[2] + a.cos() * 6.0];
            let mut herd = g.herd();
            let m = herd.add(k, p);
            let m: &mut mobs::Mob = &mut herd.list[m];
            (m.called, m.ck) = (true, 1.2);
            at.push(p);
        }
        for p in at {
            g.fx.puff(&Puff::new([p[0], p[1] + 1.0, p[2]], 0x1c1830, 24, 1.0, 2.2));
        }
        g.sfx.at(sound::Snd::MobGrowl, c);
    }
    let boss = g.mobs.all(&g.mob_q).find(|m| m.k == CORE).map(|m| ([m.x, m.y, m.z], m.en, m.hp as f32 / m.mx.max(1) as f32));
    let Some((bp, en, hp)) = boss else {
        if on.iter().all(|v| *v) && g.story.heaven.rest <= 0.0 && who.iter().any(|p| near(*p, c) < 17.0) {
            let peace = g.story.peace;
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            let _ = mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_boss(world, HEAVEN, 0, HEAVEN, peace, c, std::f32::consts::PI, None);
            g.story.heaven = Heaven { out: g.story.heaven.out, rest: 5.0, help: 6.0, ..default() };
        }
        return;
    };
    if en > 0.0 {
        return;
    }
    // 剩三分之二、三分之一:躲進黑暗,叫無臉出來擋
    let h = &mut g.story.heaven;
    let hide = h.hid < 2 && hp < [0.67, 0.34][h.hid];
    if hide {
        h.hid += 1;
        faceless::tell(&g.net, &mut inv, "暗核把自己包起來了。先把叫出來的打倒");
        for j in 0..2 + who.len() {
            let a = j as f32 * std::f32::consts::TAU / (2 + who.len()) as f32;
            let p = [bp[0] + a.sin() * 5.0, F as f32, bp[2] + a.cos() * 5.0];
            let mut herd = g.herd();
            let m = herd.add(faceless::KIND, p);
            let m: &mut mobs::Mob = &mut herd.list[m];
            (m.called, m.ck) = (true, 1.0);
        }
        g.sfx.at(sound::Snd::BossRoar, bp);
    }
    let guard = g.mobs.all(&g.mob_q).any(|m| m.k == faceless::KIND && within([m.x, m.y, m.z]));
    let last = g.story.heaven.hid == 2 && !guard;
    let mut herd = g.herd();
    if let Some(m) = herd.list.iter_mut().find(|m| m.k == CORE) {
        // 被打下平台的話拉回來
        if m.y < F as f32 - 6.0 || near([m.x, m.y, m.z], c) > 26.0 {
            (m.x, m.y, m.z) = (c[0], c[1], c[2]);
        }
        m.shade = guard;
    }
    drop(herd);
    // 最後三分之一:族人回來幫忙,五道風輪流打在他身上
    g.story.heaven.said = (g.story.heaven.said - dt).max(0.0);
    if last {
        g.story.heaven.help -= dt;
        if g.story.heaven.help <= 0.0 {
            g.story.heaven.help = 4.0;
            if g.story.heaven.said <= 0.0 {
                g.story.heaven.said = 999.0;
                faceless::tell(&g.net, &mut inv, "你聽,他們回來了!五道風都站在你這邊");
            }
            let mut out = mobs::Out::default();
            let mut herd = g.herd();
            // 只幫忙,最後一下留給你
            if let Some(i) = herd.list.iter().position(|m| m.k == CORE && m.hp > 40) {
                herd.hurt(i, 24, bp[0], bp[2], &mut out);
            }
            drop(herd);
            g.fx.puff(&Puff::new([bp[0], bp[1] + 3.0, bp[2]], 0xcfe6ff, 50, 2.0, 6.0));
            g.sfx.at(sound::Snd::Bell, bp);
        }
    }
}

/// 五座島、祭壇、廣場的燈一起換
fn all(g: &mut Game, to: u8) {
    g.world.free = true;
    let mut l: Vec<[i32; 3]> = (0..5).map(lamp).collect();
    l.push(altar());
    l.extend((0..6).map(|i| {
        let a = (30.0 + 60.0 * i as f32).to_radians();
        [X + (a.sin() * 12.0).round() as i32, F + 5, Z + (a.cos() * 12.0).round() as i32]
    }));
    for c in l {
        g.world.set(c[0], c[1], c[2], to);
    }
    g.world.free = false;
}

/// 打倒暗核(房主或一個人玩):燈全亮,主線結束。結局(finale.rs)每個人自己演
pub fn won(g: &mut Game, inv: &mut Inv, p: [f32; 3]) {
    all(g, TOURO);
    let mut herd = g.herd();
    for i in (0..herd.list.len()).rev() {
        let m = &herd.list[i];
        if m.k == faceless::KIND || within([m.x, m.y, m.z]) {
            herd.kill(i);
        }
    }
    drop(herd);
    g.story.heaven = Heaven { rest: 60.0, ..default() };
    g.story.fell.push((HEAVEN, p, false));
    faceless::loot(g, mid([X, F, Z + 3]), 5);
    faceless::tell(&g.net, inv, "暗核裂開了。吞下去的名字,全部都飛了出來");
}

#[derive(Default)]
pub struct Pass {
    cool: f32,
    seen: bool,
    wait: f32,
    ride: Option<Ride>,
}

/// 從鳥居裡的村子走上來、走回去;被風帶著飛;掉下去的接回來。每個人自己過
pub fn pass(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, mut me: Single<&mut Me>, sites: Res<sites::Sites>, mut show: ResMut<entrance::Show>, mut st: Local<Pass>) {
    let dt = time.delta_secs().min(0.1);
    let p = me.body.pos;
    st.cool = (st.cool - dt).max(0.0);
    let past = g.quests.ch as usize > HEAVEN;
    let up = g.quests.list.iter().any(|o| o.id == format!("m{HEAVEN}")) || past;
    if !within(p) {
        (st.seen, st.wait, st.ride, show.heaven) = (false, 0.0, None, None);
        let Some(q) = mirror::home(&g.story).filter(|_| up && show.road.is_some()) else { return };
        let road = mirror::road(&q);
        if !g.net.guest() {
            g.story.want_cloud = true;
        }
        if near(p, road) > 1.5 || (p[1] - road[1]).abs() > 3.0 || st.cool > 0.0 || g.story.warp.is_some() || g.health.dead {
            return;
        }
        st.cool = 3.0;
        if g.net.guest() && !g.net.players.iter().any(|o| o.id == 1 && within(o.p)) {
            // 房主上去了才確定那邊蓋好了
            inv.toast("等房主先上去,你再跟上來");
        } else if !g.net.guest() && !sites.done.contains("c") {
            inv.toast("風還在變大。再等一下");
        } else {
            g.story.warp = Some((door(), false));
            g.sfx.play(sound::Snd::Breeze);
        }
        return;
    }
    let got = lit(&g.world);
    let (on, done) = got.unwrap_or(([past; 5], past));
    let core = g.mobs.all(&g.mob_q).any(|m| m.k == CORE);
    show.heaven = Some(finale::Sky { on, done, core });
    let tod = finale::tod(&show);
    g.clock.still = Some(tod);
    if g.story.warp.is_some() || !me.ready || g.health.dead {
        st.ride = None;
        return;
    }
    st.wait += dt;
    if !st.seen && got.is_some() && (st.wait > 3.0 || (0..5).all(|i| g.world.loaded(isle(i)[0], isle(i)[1]))) {
        st.seen = true;
        if !done {
            show.play(entrance::RISEN, plaza());
        }
        inv.notes.push(prog::Ev::Sky);
        if g.story.peace && !done {
            inv.toast_for("和平模式裡牠們不會出來,先到設定關掉", 6.0);
        }
    }
    // 飛
    if let Some(mut r) = st.ride {
        r.t += dt;
        let k = (r.t / FLY).min(1.0);
        let e = k * k * (3.0 - 2.0 * k);
        me.body.pos = (r.a.lerp(r.b, e) + Vec3::Y * 8.0 * (std::f32::consts::PI * k).sin()).to_array();
        (me.body.g, me.body.vx, me.body.vz, me.body.flying) = (0.0, 0.0, 0.0, false);
        for i in 0..2 {
            let q = Vec3::from_array(me.body.pos) + Vec3::new(g.rnd() * 3.0 - 1.5, g.rnd() * 2.0 - 0.5 * i as f32, g.rnd() * 3.0 - 1.5);
            g.fx.puff(&Puff::new(q.to_array(), 0xf4f8ff, 1, 0.5, 0.8));
        }
        st.ride = (k < 1.0).then_some(r);
        st.cool = 0.6;
        return;
    }
    if st.cool <= 0.0 && !g.health.safe && (p[1] - F as f32).abs() < 1.5 && let Some([_, b]) = vents().into_iter().find(|v| near(p, v[0]) < 1.4) {
        st.ride = Some(Ride { a: Vec3::from_array(p), b: Vec3::from_array(b), t: 0.0 });
        g.sfx.play(sound::Snd::Breeze);
        return;
    }
    if p[1] < F as f32 - 18.0 {
        g.story.warp = Some((door(), false));
        inv.toast("風把你托了回來");
    } else if st.cool <= 0.0 && near(p, mid([X, F, Z + GATE])) < 1.6 && (p[1] - F as f32).abs() < 3.0 {
        let Some(q) = mirror::home(&g.story) else { return };
        let r = mirror::road(&q);
        // 站在白色鳥居前面,朝著神社
        let [x, z] = mirror::there(&q).at(0, 3);
        let d = [x as f32 - r[0], z as f32 - r[2]];
        let l = d[0].hypot(d[1]).max(1.0);
        g.story.warp = Some(([(r[0] + d[0] / l * 4.0) as i32, q.y, (r[2] + d[1] / l * 4.0) as i32], false));
        g.sfx.play(sound::Snd::Breeze);
        st.cool = 4.0;
    }
}
