//! Boss 出場:召喚之後先演一段,演完才開打。
//! 天暗下來、燈籠熄掉 → 祭壇衝出一道光,Boss 照自己的方式現身 → 撲到地上,震開一圈一圈 → 怒吼、報名字。
//!
//! 規則那邊只有一個數字:`Mob::en`(還剩幾秒),在倒數的 Boss 不動、也打不到。這裡照它演,所以連線的客人看到的一樣。
//! 每次開遊戲第一次叫的那隻演完整的(FULL):鏡頭拉出去拍,這段時間你不能動、也不會受傷,跳的鍵可以跳過。
//! 之後再叫只演最後面(SHORT):從撲下來開始,鏡頭不動,人可以走。
//!
//! 沒有 Boss 也會演的場面(第一次走進鳥居、天亮了)是 `Scene`,用同一套鏡頭、黑邊、名字。
//!
//! 折翼(主線第八章)不在石台上:村子大門外升起一座黑色的鳥居,他從裡面走出來。鳥居留到他不見為止。

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::arena;
use crate::mobs::{Health, Mob};
use crate::mobview::Body;
use crate::sfx::Sfx;
use crate::sound::Snd;
use crate::{Me, block, physics};

/// 完整的、短的各演幾秒(短的就是完整的最後這幾秒)
pub const FULL: f32 = 7.4;
pub const SHORT: f32 = 2.6;
/// 完整的第幾秒:現身、撲下來、落地
pub const RISE: f32 = 1.5;
pub const DIVE: f32 = 4.6;
pub const HIT: f32 = 5.4;
/// 剩這麼多秒:鏡頭開始回到你的眼睛
pub const BACK: f32 = 0.8;

/// 每一隻的:光的顏色、飄的東西的顏色、震起來的石頭的顏色、名字下面那一行
pub struct Look {
    pub col: u32,
    bits: [u32; 3],
    rock: [u32; 2],
    say: &'static str,
}
pub const LOOKS: [Look; crate::sound::ROOT.len()] = [
    Look { col: 0xff7fa8, bits: [0xffb7d0, 0xff8fb4, 0xe2553f], rock: [0xb8b4aa, 0x6f9a4a], say: "曾經守著草原的風" },
    Look { col: 0xa8dcff, bits: [0x1c1a20, 0x2c2a34, 0xf4f2ea], rock: [0x8a8478, 0x6a4a30], say: "曾經守著森林的風" },
    Look { col: 0xffc850, bits: [0xe6cf90, 0xd8b878, 0xf4f2ea], rock: [0xe0cf98, 0xc8b070], say: "曾經守著砂丘的風" },
    Look { col: 0xff7a2a, bits: [0xff7a2a, 0xffc040, 0xff4418], rock: [0x3c3638, 0x5a2a1c], say: "曾經守著火山的風" },
    Look { col: 0xa8e4ff, bits: [0xffffff, 0xdff4ff, 0xa8e4ff], rock: [0xeef6fc, 0x9ad4f4], say: "曾經守著雪山的風" },
    Look { col: 0x54b0ff, bits: [0x54b0ff, 0xdcd6be, 0x9ad0ff], rock: [0x3c3638, 0xdcd6be], say: "在黃泉磨著骨頭等你" },
    Look { col: 0x8a78f0, bits: [0x1c1830, 0x2c2848, 0xe2ded4], rock: [0x8a8478, 0x4a4458], say: "忘了自己是誰的人" },
    Look { col: 0xffb050, bits: [0xffd890, 0xffb050, 0x1c1830], rock: [0x8a8478, 0x4a4458], say: "吞掉了所有的光" },
    Look { col: 0x9a60ff, bits: [0x2a2046, 0x9a60ff, 0x120e1e], rock: [0xe8e4dc, 0x2a2046], say: "吞掉了一整族人的名字" },
];
/// 第 k 種怪物的出場是哪一種(0–4 五區的 Boss、黃泉 5、折翼 6、吞燈 7、暗核 8)
fn region(k: usize) -> usize {
    match crate::mobs::KINDS[k].reg.max(0) as usize {
        crate::faceless::WALK => 6,
        crate::mirror::DUSK => 7,
        crate::cloud::HEAVEN => 8,
        r => r.min(5),
    }
}

pub fn ease(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}
/// a 到 b 之間走了幾成
pub fn part(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}
pub fn rgb(c: u32) -> Vec3 {
    Vec3::new((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32) / 255.0
}
/// 繞著直的軸轉
pub fn turn(v: Vec3, a: f32) -> Vec3 {
    Quat::from_rotation_y(a) * v
}

/// 在哪裡演:祭壇中間的地板、Boss 落在哪、石台半徑、Boss 面向(朝著叫牠的人)
#[derive(Clone, Copy, Default, Debug)]
pub struct Set {
    pub c: Vec3,
    pub land: Vec3,
    pub w: f32,
    pub yaw: f32,
}

/// 折翼那座鳥居:第幾秒升到頂、裡面亮起來(他也在這時候現身);兩根柱子離中間多遠、多高
const OPEN: f32 = 3.2;
const WIDE: f32 = 9.5;
const HIGH: f32 = 22.0;
/// 立在村口的黑色鳥居
#[derive(Clone, Copy)]
struct Gate {
    c: Vec3,
    yaw: f32,
    /// 升起來幾成、裡面亮了多少
    up: f32,
    lit: f32,
}

/// 沒有 Boss 的場面:第一次走進鳥居、天亮了;天亮以後再進來什麼都不演
pub const FIRST: usize = 0;
pub const DAWN: usize = 1;
/// 雲上的城(finale.rs):第一次上來、結局
pub const RISEN: usize = 2;
pub const END: usize = 3;
pub const HOME: usize = usize::MAX;
/// 各演幾秒、名字和下面那一行、名字第幾秒出來
pub const SCENES: [(f32, &str, &str, f32); 4] = [
    (7.0, "夜裡的櫻花村", "這裡的天,從來沒有亮過", 2.6),
    (11.0, "天亮了", "他們想起了自己的名字", 6.6),
    (9.0, "雲上的城", "風羽族住過的地方,現在一個人都沒有", 4.8),
    (17.0, "雲上的故鄉", "他們都回來了", 8.4),
];
#[derive(Clone, Copy)]
pub struct Scene {
    pub k: usize,
    pub t: f32,
    c: Vec3,
    yaw: f32,
    sq: crate::square::Square,
}

/// 第 t 秒 Boss 的樣子:位置、面向、整隻再轉多少。None:還沒現身
pub fn place(reg: usize, t: f32, s: &Set) -> Option<(Vec3, f32, Quat)> {
    if t < RISE {
        return None;
    }
    if reg == 6 {
        // 折翼:從鳥居的光裡浮出來,停在半空,再張開斷掉的翅膀撲下來
        let (u, v) = (ease(part(t, OPEN, DIVE)), part(t, DIVE, HIT));
        let from = s.c + turn(Vec3::Z, s.yaw) * (4.0 * u - 1.5) + Vec3::Y * (2.0 + 5.0 * u);
        return (t >= OPEN).then(|| (from.lerp(s.land, v * v) + Vec3::Y * 4.0 * (std::f32::consts::PI * v).sin(), s.yaw, Quat::from_rotation_x(0.35 * u * (1.0 - v) + 0.6 * v * (1.0 - v))));
    }
    let (u, v) = (part(t, RISE, DIVE), part(t, DIVE, HIT));
    let front = turn(Vec3::Z, s.yaw);
    let fall = v * v;
    // 從 a 掉到落地的地方,中間多跳 up 格高
    let drop = |a: Vec3, up: f32| a.lerp(s.land, fall) + Vec3::Y * up * (std::f32::consts::PI * v).sin();
    // 繞著石台跑:走到第 a 弧度
    let round = |a: f32, r: f32| s.c + turn(front, a) * r;
    Some(match reg {
        // 大唐傘:從天上轉著飄下來,再收起來刺到地上
        0 => (drop(s.c + Vec3::Y * (14.0 - 7.0 * ease(u)), 1.5), s.yaw + (1.0 - u) * 16.0 + v * TAU * 2.0, Quat::from_rotation_x(0.25 * (u * 9.0).sin() * (1.0 - u))),
        // 大天狗:在石台上空繞一大圈,衝到祭壇正上方,俯衝
        1 => {
            let a = 2.6 + u * TAU;
            let r = s.w * 0.5 * (1.0 - ease(part(u, 0.72, 1.0)));
            let at = round(a, r) + Vec3::Y * (9.5 - 1.5 * u);
            let turned = ease(part(u, 0.8, 1.0));
            // 飛的時候朝前面、往裡面側;到了中間轉回來面對你
            let fly = s.yaw + a + std::f32::consts::FRAC_PI_2;
            (drop(at, 1.0), fly + crate::mobs::wrap(s.yaw - fly) * turned, Quat::from_rotation_x(0.7 * (1.0 - turned) + 0.9 * (v * (1.0 - v) * 4.0)) * Quat::from_rotation_z(-0.45 * (1.0 - turned)))
        }
        // 土蜘蛛:從祭壇底下爬出來,吊在蛛絲上晃,掉下來
        2 => {
            let up = -6.0 + 14.5 * ease(part(u, 0.0, 0.75));
            (drop(s.c + Vec3::Y * up, 0.8), s.yaw + 0.25 * (t * 2.3).sin() * (1.0 - v), Quat::from_rotation_z(0.12 * (t * 3.1).sin() * (1.0 - v)))
        }
        // 輪入道:沿著石台邊越滾越快,最後跳過祭壇
        3 => {
            let a = 1.2 + TAU * 1.5 * u * u;
            let at = round(a, s.w - 5.0);
            let go = s.yaw + a + std::f32::consts::FRAC_PI_2;
            (drop(at, 7.0), go + crate::mobs::wrap(s.yaw - go) * ease(v), Quat::from_rotation_z(-0.3 * u * (1.0 - v)))
        }
        // 雪女:跟著雪慢慢轉下來,輕輕落地(冰在那一刻炸開)
        4 => (s.c.lerp(s.land, ease(v)) + Vec3::Y * (13.0 - 7.5 * ease(u)) * (1.0 - ease(v)), s.yaw + (1.0 - u) * 7.0, Quat::IDENTITY),
        // 暗核:天上那一顆整顆砸下來(finale.rs 的 orb),碎開以後才看到他
        8 => (if t < HIT - 0.06 { return None } else { s.land }, s.yaw, Quat::IDENTITY),
        // 餓者髑髏、吞燈:從地底一節一節撐起來
        _ => {
            let g = part(t, RISE, HIT);
            let heave = (g * 4.0).floor() / 4.0 + ease((g * 4.0).fract() * 2.0) / 4.0;
            (s.land - Vec3::Y * 7.0 * (1.0 - heave.min(1.0)) + Vec3::X * 0.06 * (t * 60.0).sin() * (1.0 - g), s.yaw, Quat::IDENTITY)
        }
    })
}

/// 一塊飛的東西:方塊屑、花瓣、火、雪
struct Bit {
    p: Vec3,
    v: Vec3,
    life: f32,
    max: f32,
    size: f32,
    col: Vec3,
    /// 會發光(疊加)
    glow: bool,
    /// 往下掉多快;負的往上飄
    grav: f32,
    /// 繞著祭壇轉(每秒幾弧度)
    swirl: f32,
}

/// 正在演的那一場
#[derive(Resource, Default)]
pub struct Show {
    /// 哪一隻(怪物編號、第幾種)。None:沒在演
    now: Option<(u32, usize)>,
    pub set: Set,
    /// 完整版的第幾秒;一直走的鐘(光在動、人影在晃)
    t: f32,
    pub clock: f32,
    /// 鏡頭在拍(不是短的、你在附近、沒有跳過)
    film: bool,
    /// 天暗了多少、燈熄了多少、閃一下的亮度、光的顏色和位置(天空、方塊、角色的打光用)
    pub dark: f32,
    pub out: f32,
    pub flash: f32,
    pub col: Vec3,
    pub at: Vec4,
    pub shake: f32,
    bits: Vec<Bit>,
    rng: u32,
    /// 折翼、吞燈上一幀在哪;鳥居裡的廣場
    last: Vec3,
    pub sq: Option<crate::square::Square>,
    /// 閃電打在第幾根柱子、還亮多久
    bolt: (usize, f32),
    /// 正在演的場面;鳥居裡的村子現在多暗(1 全暗、0 天亮了);吞燈還在嗎
    pub scene: Option<Scene>,
    pub dusk: f32,
    big: bool,
    /// 在雲上的城:現在的樣子、自己記的(finale.rs);長椅上的人讓出多少位子(egg.rs)
    pub heaven: Option<crate::finale::Sky>,
    pub mine: crate::finale::Mine,
    pub sit: Option<f32>,
    /// 折翼的鳥居;打倒他的地方、那之後幾秒(光從那裡推過整個村子)
    gate: Option<Gate>,
    win: Option<(Vec3, f32)>,
    /// 井邊那個人:在哪、面向(egg.rs)
    pub still: Option<(Vec3, f32)>,
    /// 天亮以後,村子盡頭的白色鳥居(mirror.rs)
    pub road: Option<Vec3>,
    /// 鳥居裡的貓(egg.rs):站在哪、臉朝哪
    pub cat: Option<(Vec3, f32)>,
    /// 鏡頭:上一幀在哪、看哪裡;拍之前眼睛在哪(下一幀開頭放回去)
    cam: Option<(Vec3, Vec3)>,
    eye: Option<Transform>,
    /// 拍的時候藏起來的介面,原本看不看得到
    hid: Vec<(Entity, Visibility)>,
}

impl Show {
    pub fn f(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }
    /// −1..1
    pub fn s(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
    /// 這一隻正在演:牠現在的位置、面向、轉多少(還沒現身、還沒輪到都是 None)
    fn pose(&self, m: &Mob) -> Option<(Vec3, f32, Quat)> {
        if self.now != Some((m.id, m.k)) { None } else { place(region(m.k), self.t, &self.set) }
    }
    /// 出場中的 Boss 擺成該有的樣子。回傳整隻再轉多少;None:先不要畫
    pub fn dress(&self, m: &Mob, b: &mut Body) -> Option<Quat> {
        let (p, yaw, q) = self.pose(m)?;
        (b.p, b.yaw) = (p, yaw);
        let t = self.t;
        b.air = t < HIT && region(m.k) != 3;
        b.moving = t < HIT;
        // 輪子越滾越快
        b.ws = if region(m.k) == 3 { part(t, RISE, HIT).powi(2) * 150.0 } else { t * 12.0 };
        let r = part(t, HIT + 0.35, FULL - 0.4);
        b.roar = (r * 5.0).min((1.0 - r) * 3.0).clamp(0.0, 1.0);
        Some(q)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn bit(&mut self, p: Vec3, v: Vec3, life: f32, size: f32, col: u32, glow: bool, grav: f32, swirl: f32) {
        if self.bits.len() < 1400 {
            let k = 0.7 + 0.6 * self.f();
            self.bits.push(Bit { p, v, life: life * k, max: life * k, size: size * k, col: rgb(col), glow, grav, swirl });
        }
    }
    /// 演一段沒有 Boss 的場面
    pub fn play(&mut self, k: usize, sq: crate::square::Square) {
        if k < SCENES.len() {
            let [x, z] = sq.at(0, 10);
            let c = Vec3::new(sq.x as f32 + 0.5, sq.y as f32, sq.z as f32 + 0.5);
            self.scene = Some(Scene { k, t: 0.0, c, yaw: ((x - sq.x) as f32).atan2((z - sq.z) as f32), sq });
            (self.film, self.cam) = (true, None);
            self.rng |= 1;
        }
    }
    /// 暗核正在砸下來:第幾秒
    pub fn falling(&self) -> Option<f32> {
        (self.now.is_some_and(|n| region(n.1) == 8) && self.t < HIT).then_some(self.t)
    }
    /// 天亮那一段演到第幾秒
    pub fn dawn(&self) -> Option<f32> {
        self.scene.filter(|s| s.k == DAWN).map(|s| s.t)
    }
    /// 鏡頭還沒要回來
    fn away(&self) -> bool {
        self.film && self.scene.map_or(self.t < FULL - BACK, |s| s.t < SCENES[s.k].0 - BACK)
    }
    /// 一秒 n 個:這一幀放幾個
    pub fn count(&mut self, n: f32, dt: f32) -> usize {
        (n * dt + self.f()) as usize
    }
}

/// 鏡頭沒在拍(可以動、可以轉頭)
pub fn free(h: Res<Health>) -> bool {
    !h.safe
}

/// 找附近正在出場的 Boss,照牠剩幾秒往下演:天色、聲音、飛的東西、震動
#[allow(clippy::too_many_arguments)]
pub fn tick(
    time: Res<Time>,
    mut show: ResMut<Show>,
    mut mob_q: Query<&mut Mob>,
    story: Res<crate::Story>,
    net: Res<crate::mp::Net>,
    (mut health, mut sfx, inv, keys): (ResMut<Health>, ResMut<Sfx>, Res<crate::ui::Inv>, Res<ButtonInput<KeyCode>>),
    clock: Res<crate::Clock>,
    mut me: Single<&mut Me>,
) {
    let dt = time.delta_secs().min(0.1);
    let s = &mut *show;
    let feet = Vec3::from_array(me.body.pos);
    // 客人那邊的怪物不會自己倒數
    if net.guest() {
        for mut m in mob_q.iter_mut().filter(|m| m.en > 0.0) {
            m.en -= dt;
        }
    }
    let boss = mob_q.iter().filter(|m| m.en > 0.0 && (m.x - feet.x).hypot(m.z - feet.z) < if region(m.k) == 6 { 72.0 } else { 48.0 }).min_by_key(|m| m.id);
    let was = s.t;
    s.clock = time.elapsed_secs();
    match boss {
        Some(m) => {
            s.t = FULL - m.en;
            if s.now != Some((m.id, m.k)) {
                s.now = Some((m.id, m.k));
                let land = Vec3::new(m.x, m.y, m.z);
                // 在祭壇叫的:石台中間;創造模式在別的地方叫的:牠前面幾格
                let o = story.arenas.iter().find(|o| Vec3::from_array(o.base()).distance(land) < o.w as f32);
                let front = turn(Vec3::Z, m.yw);
                s.set = Set { c: o.map_or(land + front * 6.0, |o| Vec3::from_array(o.base())), land, w: o.map_or(arena::SMALL, |o| o.w) as f32, yaw: m.yw };
                let far = if region(m.k) == 6 {
                    // 大門外,朝著廣場
                    if let Some(q) = story.squares.iter().find(|q| q.k == 0) {
                        let [x, z] = q.at(0, 42);
                        s.set.c = Vec3::new(x as f32 + 0.5, q.y as f32, z as f32 + 0.5);
                    }
                    let d = land - s.set.c;
                    (s.set.w, s.set.yaw) = (arena::BIG as f32, d.x.atan2(d.z));
                    70.0
                } else if region(m.k) >= 7 {
                    // 廣場正中間
                    (s.set.c, s.set.w) = (land, 13.0);
                    60.0
                } else {
                    s.set.w + 14.0
                };
                s.rng = m.id.wrapping_mul(7919) | 1;
                s.film = m.en > SHORT + 0.5 && feet.distance(s.set.c) < far && !inv.open && !health.dead;
                (s.cam, s.bits) = (None, Vec::new());
                let v = region(m.k);
                sfx.play_v(if m.en > SHORT + 0.5 { Snd::Enter } else { Snd::Strike }, v);
            }
        }
        None if s.now.is_some() => s.now = None,
        None => {}
    }
    // 跳過:鏡頭先回來,牠還是把剩下的演完
    if s.film && (crate::bind::Act::Jump.hit(&keys) && s.scene.map_or(s.t, |x| x.t) > 0.4 || inv.open || health.dead || s.now.is_none() && s.scene.is_none()) {
        s.film = false;
    }
    health.safe = s.film;
    stage(s, &mob_q, &mut sfx, feet, clock.still, dt);
    let (t, on) = (s.t, s.now.is_some());
    let past = |a: f32| on && was < a && t >= a;

    // ---- 天色、燈、閃光 ----
    s.flash = (s.flash - dt * 2.6).max(0.0);
    s.shake = (s.shake - dt * 1.1).max(0.0);
    // 無臉在附近:天暗一半,燈籠一閃一閃
    let eerie = mob_q.iter().any(|m| matches!(m.k, crate::faceless::KIND | crate::faceless::LEAD) && (m.x - feet.x).hypot(m.z - feet.z) < 70.0);
    let black = s.now.is_some_and(|n| region(n.1) >= 6);
    let to = (if on { ease(t / 1.2) * (1.0 - ease(part(t, HIT + 0.9, FULL))) } else { 0.0 }).max(0.25 * eerie as u8 as f32);
    // 晚上本來就暗,留一點才看得到村子
    let to = if black || eerie { to * 0.4 } else { to };
    s.dark += (to - s.dark) * (dt * 6.0).min(1.0);
    // 燈籠:閃兩下才熄;落地那一刻全部點回來
    let out = if on && (t < HIT || black) { (ease((t - 0.2) / 0.9) + 0.4 * (t * 34.0).sin() * (1.0 - (t - 0.6).abs() * 2.0).max(0.0)).clamp(0.0, 1.0) } else { 0.0 };
    let blink = if eerie { (0.18 + 0.4 * (time.elapsed_secs() * 2.3).sin() * (time.elapsed_secs() * 5.9).sin()).max(0.0) } else { 0.0 };
    s.out = if on { out.max(blink) } else { s.out + (blink - s.out) * (dt * 5.0).min(1.0) };
    // 折翼不見了:晚上不見的就是打倒了
    let lead = mob_q.iter().find(|m| m.k == crate::faceless::LEAD).map(|m| Vec3::new(m.x, m.y, m.z));
    portal(s, t, lead, crate::faceless::night(clock.tod), feet.distance(s.last) < 60.0, dt);
    let Some((_, k)) = s.now else {
        s.at.w = 0.0;
        if let Some(g) = s.gate {
            (s.col, s.at) = (rgb(LOOKS[6].col), (g.c + Vec3::new(0.0, 5.0, 0.0)).extend(16.0 * g.lit));
        }
        if let Some(x) = s.scene {
            (s.col, s.at) = if x.k == DAWN { (rgb(0xffd090), (x.c + Vec3::Y * 6.0).extend(90.0 * ease(part(x.t, 1.0, 2.4)) * (1.0 - part(x.t, 6.0, 10.0)))) } else { (rgb(LOOKS[6].col), Vec4::ZERO) };
        }
        if let Some((p, t)) = s.win {
            (s.col, s.at) = (rgb(0xffe0a0), (p + Vec3::Y * 4.0).extend(60.0 * (1.0 - part(t, 0.0, 5.0))));
        }
        fly(s, dt);
        return;
    };
    let reg = region(k);
    let lk = &LOOKS[reg];
    s.col = rgb(lk.col);
    let set = s.set;
    let body = place(reg, t, &set).map(|p| p.0);
    let glow = if t < RISE { 5.0 * t } else if t < HIT { 20.0 + 3.0 * (t * 21.0).sin() } else { 26.0 * (1.0 - part(t, HIT, FULL)) };
    s.at = (body.unwrap_or(set.c) + Vec3::Y * 3.0).extend(glow);
    if let Some(g) = s.gate.filter(|_| reg == 6) {
        // 鳥居裡的光照進大街
        s.at = (set.c + turn(Vec3::Z, set.yaw) * 4.0 + Vec3::Y * 6.0).extend(48.0 * g.lit * (0.9 + 0.1 * (t * 9.0).sin()));
    }

    // ---- 一次的事 ----
    if past(RISE) {
        s.flash = 0.7;
        s.shake = s.shake.max(0.5);
    }
    if past(HIT) {
        s.flash = 1.0;
        s.shake = 1.3;
        health.shake_t = 0.9;
        burst(s, reg);
        if reg == 6 {
            // 大門兩邊的屋頂被震飛(真的拆掉是 faceless.rs)
            for i in 0..200 {
                let side = if i % 2 == 0 { -10.0 } else { 10.0 };
                let d = turn(Vec3::X, s.f() * TAU);
                let p = set.land + turn(Vec3::X * side, set.yaw) + d * s.f() * 4.0 + Vec3::Y * (4.0 + s.f() * 4.0);
                let (v, big) = (d * (3.0 + s.f() * 7.0) + Vec3::Y * (4.0 + s.f() * 9.0), 0.3 + 0.4 * s.f());
                s.bit(p, v, 2.2, big, [0x4a4e5a, 0x7a5636, 0xe8e2d4][i % 3], false, 16.0, 0.0);
            }
        }
        // 站太近的被震開(不扣血)
        let d = (feet - set.land) * Vec3::new(1.0, 0.0, 1.0);
        if d.length() < 8.0 && !me.body.flying {
            let to = d.normalize_or(turn(Vec3::Z, set.yaw)) * 7.0;
            me.body.vx += to.x;
            me.body.vz += to.z;
        }
    }
    if past(HIT + 0.45) {
        s.flash = s.flash.max(0.35);
        s.shake = 1.0;
        sfx.play(Snd::BossRoar);
    }
    // 大天狗:雷一根一根打在柱子上
    if reg == 1 {
        for (i, a) in [RISE, 2.2, 2.8, 3.4, 4.0, HIT].into_iter().enumerate() {
            if past(a) {
                s.bolt = ([0, 3, 6, 1, 4, 7][i], 0.3);
                s.flash = s.flash.max(0.75);
                sfx.play(Snd::Thunder);
            }
        }
    }
    s.bolt.1 = (s.bolt.1 - dt).max(0.0);
    // 地面一直震,越來越大
    if t < HIT {
        s.shake = s.shake.max(0.12 + 0.28 * part(t, 0.0, DIVE));
    }
    shed(s, reg, body, dt);
    fly(s, dt);
    // 鏡頭回來時你正對著牠
    if s.film && t > FULL - BACK {
        let d = set.land + Vec3::Y * 2.5 - feet - Vec3::Y * physics::EYE;
        me.yaw = (-d.x).atan2(-d.z);
        me.pitch = (d.y / d.xz().length().max(1.0)).atan().clamp(-0.4, 0.5);
    }
}

/// 沒有 Boss 的場面往前演;打倒吞燈的那一刻接到天亮
fn stage(s: &mut Show, mob_q: &Query<&mut Mob>, sfx: &mut Sfx, feet: Vec3, still: Option<f32>, dt: f32) {
    let Some(tod) = still else {
        (s.dusk, s.big, s.scene, s.mine) = (0.0, false, None, default());
        return;
    };
    if let Some(h) = s.heaven {
        let core = mob_q.iter().find(|m| m.k == crate::cloud::CORE).map(|m| Vec3::new(m.x, m.y, m.z));
        crate::finale::stage(s, h, core, sfx, dt);
        let Some(mut x) = s.scene else { return };
        let a = x.t;
        x.t += dt;
        s.scene = (x.t < SCENES[x.k].0).then_some(x);
        s.film &= s.scene.is_some() || s.now.is_some();
        crate::finale::act(s, x.k, a, x.t, sfx, dt);
        return;
    }
    let big = mob_q.iter().find(|m| m.k == crate::mirror::BIG).map(|m| (Vec3::new(m.x, m.y, m.z), m.hp));
    let was = std::mem::replace(&mut s.big, big.is_some());
    if let Some((p, _)) = big {
        s.last = p;
    }
    if was && big.is_none() && tod > 0.5 && s.last.distance(feet) < 80.0 && let Some(q) = s.sq {
        s.play(DAWN, q);
        (s.flash, s.shake) = (1.0, 1.0);
        sfx.play(Snd::Chime);
    }
    s.dusk = match s.dawn() {
        Some(t) => 1.0 - ease(part(t, 1.6, 4.4)),
        None => (tod > 0.5) as u8 as f32,
    };
    let Some(mut x) = s.scene else { return };
    let (a, len) = (x.t, SCENES[x.k].0);
    x.t += dt;
    let t = x.t;
    s.scene = (t < len).then_some(x);
    if t >= len {
        s.film &= s.now.is_some();
        return;
    }
    let past = |v: f32| a < v && t >= v;
    if x.k == FIRST {
        if past(dt) {
            sfx.play(Snd::Hum);
        }
        // 黑暗裡往上飄的碎屑
        for _ in 0..s.count(60.0, dt) {
            let p = x.c + turn(Vec3::X, s.f() * TAU) * (10.0 + s.f() * 40.0) + Vec3::Y * (s.f() * 26.0 - 12.0);
            let v = Vec3::new(s.s() * 0.6, 0.8 + s.f() * 1.6, s.s() * 0.6);
            s.bit(p, v, 3.0, 0.22, LOOKS[6].col, true, 0.0, 0.0);
        }
        return;
    }
    // 天亮:一盞一盞衝上去的光、羽毛
    for (i, v) in [1.2, 1.9, 2.5, 3.0, 3.4].into_iter().enumerate() {
        if past(v) {
            sfx.play(if i == 0 { Snd::Boom } else { Snd::Bell });
            (s.flash, s.shake) = (s.flash.max(0.45), s.shake.max(0.5));
        }
    }
    if past(6.4) {
        sfx.play(Snd::Chime);
    }
    if (1.2..8.5).contains(&t) {
        for _ in 0..s.count(170.0, dt) {
            let p = x.c + turn(Vec3::X, s.f() * TAU) * (s.f().sqrt() * 40.0) + Vec3::Y * s.f() * 5.0;
            let v = Vec3::new(s.s() * 1.2, 2.5 + s.f() * 5.0, s.s() * 1.2);
            let white = s.f() < 0.7;
            s.bit(p, v, 4.0, 0.24, if white { 0xf8f4ea } else { 0xffe0a0 }, !white, 0.2, 0.05);
        }
    }
}

/// 鳥居升起來、亮著、散掉;打倒他之後的羽毛
fn portal(s: &mut Show, t: f32, lead: Option<Vec3>, dark: bool, near: bool, dt: f32) {
    if let Some(p) = lead {
        s.last = p;
    }
    if s.now.is_some_and(|n| region(n.1) == 6) {
        let up = ease(part(t, RISE - 0.3, OPEN));
        s.gate = Some(Gate { c: s.set.c, yaw: s.set.yaw, up, lit: ease(part(t, OPEN - 0.1, OPEN + 0.5)) });
        if up > 0.0 && up < 1.0 {
            // 土石從柱子腳邊往外翻
            for _ in 0..s.count(420.0, dt) {
                let (side, d) = (if s.f() < 0.5 { -WIDE } else { WIDE }, turn(Vec3::X, s.f() * TAU));
                let p = s.set.c + turn(Vec3::X * side, s.set.yaw) + d * (1.4 + s.f() * 1.4);
                let (v, big) = (d * (2.0 + s.f() * 5.0) + Vec3::Y * (4.0 + s.f() * 9.0), 0.25 + 0.4 * s.f());
                s.bit(p, v, 1.5, big, LOOKS[6].rock[(big * 20.0) as usize % 2], false, 18.0, 0.0);
            }
        }
        if t >= OPEN && t - dt < OPEN {
            (s.flash, s.shake) = (1.0, 1.1);
            // 村子的結界破了:碎片從天上掉下來
            for _ in 0..420 {
                let d = turn(Vec3::X, s.f() * TAU) * (6.0 + s.f() * 26.0);
                let (p, v) = (s.set.land + d + Vec3::Y * (14.0 + s.f() * 14.0), Vec3::new(s.s(), -1.0 - s.f() * 3.0, s.s()));
                let col = if s.f() < 0.5 { 0xffc4dc } else { LOOKS[6].col };
                s.bit(p, v, 3.0, 0.3, col, true, 2.5, 0.0);
            }
        }
    } else if let Some(mut g) = s.gate {
        if lead.is_none() {
            if g.up >= 1.0 && dark && near {
                s.win = Some((s.last, 0.0));
                (s.flash, s.shake) = (1.0, 0.9);
                for _ in 0..500 {
                    let d = turn(Vec3::X, s.f() * TAU);
                    let (p, v) = (s.last + d * s.f() * 3.0 + Vec3::Y * (1.0 + s.f() * 2.0), d * (2.0 + s.f() * 9.0) + Vec3::Y * (3.0 + s.f() * 7.0));
                    let col = if s.f() < 0.75 { 0xf8f4ea } else { 0xffe0a0 };
                    s.bit(p, v, 4.5, 0.2, col, col == 0xffe0a0, 0.9, 0.0);
                }
            }
            // 裡面先暗掉,再沉回地底
            g.lit = (g.lit - dt * 1.5).max(0.0);
            g.up -= dt * 0.35 * (1.0 - g.lit);
        }
        s.gate = (g.up > 0.0).then_some(g);
    }
    s.win = s.win.map(|(p, t)| (p, t + dt)).filter(|w| w.1 < 6.0);
}

/// 飛的東西往前走一步
fn fly(s: &mut Show, dt: f32) {
    let c = s.set.c;
    for b in &mut s.bits {
        b.life -= dt;
        b.v.y -= b.grav * dt;
        b.p += b.v * dt;
        if b.swirl != 0.0 {
            let d = turn(b.p - c, b.swirl * dt);
            b.p = c + Vec3::new(d.x, d.y, d.z);
        }
        // 石頭落地彈一下
        if b.grav > 5.0 && b.p.y < c.y + b.size * 0.5 && b.v.y < 0.0 {
            b.p.y = c.y + b.size * 0.5;
            b.v = Vec3::new(b.v.x * 0.5, -b.v.y * 0.35, b.v.z * 0.5);
        }
    }
    s.bits.retain(|b| b.life > 0.0);
}

/// 一直冒的:光柱旁邊往上捲的、每一隻自己的東西、撲下來的尾巴、柱子上的火
fn shed(s: &mut Show, reg: usize, body: Option<Vec3>, dt: f32) {
    let (t, set, lk) = (s.t, s.set, &LOOKS[reg]);
    let (c, w) = (set.c, set.w);
    // 光往祭壇聚
    if t < RISE + 0.3 {
        for _ in 0..s.count(130.0, dt) {
            let (a, r) = (s.f() * TAU, w * (0.4 + 0.6 * s.f()));
            let p = c + turn(Vec3::X, a) * r + Vec3::Y * (0.2 + s.f() * 2.0);
            s.bit(p, (c + Vec3::Y * 2.5 - p) * 0.9, 1.0, 0.13, lk.col, true, 0.0, 1.2);
        }
    }
    if (RISE..DIVE).contains(&t) {
        for _ in 0..s.count(90.0, dt) {
            let a = s.f() * TAU;
            let (p, up) = (c + turn(Vec3::X, a) * (1.6 + s.f() * 1.6) + Vec3::Y * s.f(), 6.0 + s.f() * 9.0);
            s.bit(p, Vec3::Y * up, 1.4, 0.2, lk.col, true, 0.0, 4.0);
        }
        // 捲著石台轉的花瓣、羽毛、沙、火星、雪:越後面越快
        let (n, fast) = ([170.0, 130.0, 150.0, 70.0, 220.0, 60.0, 150.0, 200.0, 190.0][reg], 0.8 + 1.6 * part(t, RISE, DIVE));
        for i in 0..s.count(n, dt) {
            let (a, r) = (s.f() * TAU, 3.0 + s.f() * (w - 3.0));
            let p = c + turn(Vec3::X, a) * r + Vec3::Y * s.f() * 9.0;
            let col = lk.bits[(i + (r * 7.0) as usize) % 3];
            let v = Vec3::new(s.s(), 0.6 + s.f() * 2.2, s.s());
            s.bit(p, v, 1.7, [0.2, 0.24, 0.15, 0.16, 0.15, 0.18, 0.24, 0.18, 0.3][reg], col, reg == 3 || reg == 7 && col != 0x1c1830 || reg == 5 && col != 0xdcd6be, 0.0, fast);
        }
    }
    let Some(b) = body else { return };
    match reg {
        // 蜘蛛爬出來:祭壇旁邊的沙往外噴
        2 if t < RISE + 1.6 => {
            for _ in 0..s.count(160.0, dt) {
                let d = turn(Vec3::X, s.f() * TAU);
                let v = d * (2.0 + s.f() * 5.0) + Vec3::Y * (5.0 + s.f() * 8.0);
                s.bit(c + d * 2.0, v, 1.1, 0.24, lk.bits[0], false, 16.0, 0.0);
            }
        }
        // 輪子滾過的地方一路是火
        3 if t < DIVE => {
            for _ in 0..s.count(260.0, dt) {
                let p = b + Vec3::new(s.s() * 0.7, 0.1, s.s() * 0.7);
                let col = lk.bits[(s.f() * 3.0) as usize % 3];
                let v = Vec3::new(s.s(), 2.0 + s.f() * 3.5, s.s());
                s.bit(p, v, 1.3, 0.34, col, true, 0.0, 0.0);
            }
        }
        // 骷髏撐起來:地面裂開、碎石和藍火往上冒
        5 if t < HIT => {
            for _ in 0..s.count(170.0, dt) {
                let d = turn(Vec3::X, s.f() * TAU);
                let (fire, r) = (s.f() < 0.6, 1.0 + s.f() * 2.8);
                let v = d * (1.0 + s.f() * 2.0) + Vec3::Y * (3.0 + s.f() * 5.0);
                s.bit(set.land + d * r, v, 1.0, 0.26, if fire { lk.col } else { lk.rock[1] }, fire, if fire { 0.0 } else { 14.0 }, 0.0);
            }
        }
        _ => {}
    }
    // 撲下來:拖一條尾巴
    if (DIVE..HIT).contains(&t) {
        for _ in 0..s.count(300.0, dt) {
            let p = b + Vec3::new(s.s() * 1.4, 1.0 + s.f() * 3.0, s.s() * 1.4);
            let v = Vec3::new(s.s(), 3.0 + s.f() * 5.0, s.s());
            s.bit(p, v, 0.8, 0.26, lk.col, true, 0.0, 0.0);
        }
    }
    // 落地之後:八根柱子頂上噴火
    if t > HIT && t < FULL - 0.5 && reg < 6 {
        for q in arena::posts(w as i32) {
            for _ in 0..s.count(26.0, dt) {
                let p = post_top(&set, q) + Vec3::new(s.s() * 0.5, 0.0, s.s() * 0.5);
                let v = Vec3::new(s.s() * 0.6, 4.0 + s.f() * 5.0, s.s() * 0.6);
                s.bit(p, v, 0.9, 0.42, if s.rng & 64 == 0 { lk.col } else { lk.bits[1] }, true, 0.0, 0.0);
            }
        }
    }
}

/// 柱子頂上那盞石燈籠
fn post_top(set: &Set, q: [i32; 2]) -> Vec3 {
    let big = set.w > arena::SMALL as f32;
    // 大的兩格見方,中間差半格
    let mid = if big { 0.5 } else { 0.0 };
    set.c + Vec3::new(q[0] as f32 + mid, if big { 9.0 } else { 4.0 }, q[1] as f32 + mid)
}

/// 落地那一下:地上的石頭整片掀起來,碎屑往外噴
fn burst(s: &mut Show, reg: usize) {
    let (lk, land) = (&LOOKS[reg], s.set.land);
    for i in 0..150 {
        let d = turn(Vec3::X, s.f() * TAU);
        let (r, out, up) = (0.8 + s.f() * 3.0, 4.0 + s.f() * 11.0, 5.0 + s.f() * 11.0);
        s.bit(land + d * r + Vec3::Y * 0.3, d * out + Vec3::Y * up, 1.9, if i % 5 == 0 { 0.6 } else { 0.34 }, lk.rock[i % 2], false, 20.0, 0.0);
    }
    for i in 0..220 {
        let d = turn(Vec3::X, s.f() * TAU);
        let v = d * (8.0 + s.f() * 16.0) + Vec3::Y * (0.5 + s.f() * 5.0);
        s.bit(land + d + Vec3::Y * 0.4, v, 1.0, 0.24, if i % 3 == 0 { lk.bits[1] } else { lk.col }, i % 3 != 0 || reg == 3, 2.0, 0.0);
    }
}

// ---- 畫 ----

/// 每幀重畫的網格:一份不透明的(石頭、花瓣、蛛絲、冰),一份發光疊加的(光柱、震開的圈、火、閃電)
#[derive(Resource)]
pub struct Look2 {
    mesh: [Handle<Mesh>; 2],
}
#[derive(Component)]
pub struct Drawn(usize);
/// 上下黑邊和名字
#[derive(Component)]
pub struct FilmUi;
#[derive(Component, Clone, Copy, PartialEq)]
pub enum FilmPart {
    Top,
    Bottom,
    Name,
    Say,
    Skip,
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, assets: Res<AssetServer>) {
    let mesh = [0, 1].map(|k| {
        let h = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
        let mat = StandardMaterial { unlit: true, cull_mode: None, alpha_mode: if k == 0 { AlphaMode::Opaque } else { AlphaMode::Add }, ..default() };
        // 網格每幀都換,範圍不固定:不要照範圍藏起來
        commands.spawn((Mesh3d(h.clone()), MeshMaterial3d(mats.add(mat)), Transform::default(), Visibility::Hidden, Drawn(k), bevy::light::NotShadowCaster, bevy::camera::visibility::NoFrustumCulling));
        h
    });
    commands.insert_resource(Look2 { mesh });
    let font: Handle<Font> = assets.load("fonts/voxel-tc.otf");
    let tf = |px: f32| TextFont { font: font.clone().into(), font_size: FontSize::Px(px), ..default() };
    let row = |bottom: f32| Node { position_type: PositionType::Absolute, width: percent(100), bottom: percent(bottom), justify_content: JustifyContent::Center, ..default() };
    commands
        .spawn((Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }, GlobalZIndex(5), Visibility::Hidden, FilmUi))
        .with_children(|p| {
            for (part, top) in [(FilmPart::Top, true), (FilmPart::Bottom, false)] {
                let mut n = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(0), ..default() };
                if top { n.top = px(0) } else { n.bottom = px(0) }
                p.spawn((n, BackgroundColor(Color::BLACK), part));
            }
            for (part, size, up) in [(FilmPart::Name, 92.0, 19.0), (FilmPart::Say, 24.0, 14.5)] {
                p.spawn(row(up)).with_children(|r| {
                    r.spawn((Text::new(""), tf(size), TextColor(Color::NONE), crate::theme::shadow(), UiTransform::IDENTITY, part));
                });
            }
            p.spawn((Text::new(""), tf(14.0), TextColor(Color::NONE), Node { position_type: PositionType::Absolute, right: px(24), bottom: px(18), ..default() }, FilmPart::Skip));
        });
}

/// 一份網格的頂點(顏色是線性的,透明度只有發光那份用)
#[derive(Default)]
pub struct Paint {
    pos: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
impl Paint {
    /// 四個角、每個角的顏色和濃度(發光的那份直接乘進顏色)
    pub fn quad(&mut self, p: [Vec3; 4], c: Vec3, a: [f32; 4]) {
        let i = self.pos.len() as u32;
        let c = c.powf(2.2);
        for (p, a) in p.into_iter().zip(a) {
            self.pos.push(p.to_array());
            self.col.push([c.x * a, c.y * a, c.z * a, 1.0]);
        }
        self.idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    /// 一塊方的(sz:邊長),上面亮、側面暗
    pub fn cube(&mut self, p: Vec3, sz: Vec3, q: Quat, c: Vec3, a: f32) {
        let h = sz * 0.5;
        for (n, u, v, k) in [(Vec3::Y, Vec3::X, Vec3::Z, 1.0f32), (Vec3::NEG_Y, Vec3::X, Vec3::Z, 0.5), (Vec3::X, Vec3::Y, Vec3::Z, 0.8), (Vec3::NEG_X, Vec3::Y, Vec3::Z, 0.8), (Vec3::Z, Vec3::X, Vec3::Y, 0.65), (Vec3::NEG_Z, Vec3::X, Vec3::Y, 0.65)] {
            let at = |s: f32, t: f32| p + q * ((n + u * s + v * t) * h);
            self.quad([at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)], c, [a * k.powf(1.6); 4]);
        }
    }
    /// 朝著鏡頭的一條(兩頭的濃度可以不同)
    pub fn line(&mut self, eye: Vec3, a: Vec3, b: Vec3, wide: f32, c: Vec3, k: [f32; 2]) {
        let side = (b - a).cross(a - eye).normalize_or(Vec3::X) * wide * 0.5;
        self.quad([a - side, a + side, b + side, b - side], c, [k[0], k[0], k[1], k[1]]);
    }
    /// 平躺的一圈:裡面半徑 r0、外面 r1,濃度從裡到外
    pub fn ring(&mut self, p: Vec3, r0: f32, r1: f32, c: Vec3, k: [f32; 2]) {
        const N: usize = 48;
        let at = |i: usize, r: f32| p + turn(Vec3::X, i as f32 / N as f32 * TAU) * r;
        for i in 0..N {
            self.quad([at(i, r0), at(i, r1), at(i + 1, r1), at(i + 1, r0)], c, [k[0], k[1], k[1], k[0]]);
        }
    }
    /// 直立的光柱:幾片交叉的面,邊上淡掉、往上淡掉
    pub fn beam(&mut self, p: Vec3, r: f32, h: f32, c: Vec3, k: f32) {
        for i in 0..6 {
            let d = turn(Vec3::X, i as f32 / 6.0 * std::f32::consts::PI) * r;
            for s in [-1.0, 1.0] {
                self.quad([p, p + d * s, p + d * s + Vec3::Y * h, p + Vec3::Y * h], c, [k, 0.0, 0.0, k * 0.25]);
            }
        }
    }
    fn mesh(self) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; self.pos.len()]);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.col);
        m.insert_indices(Indices::U32(self.idx));
        m
    }
}

/// 把這一刻畫成兩份網格
fn paint(s: &Show, eye: Vec3) -> [Paint; 2] {
    let mut out = [Paint::default(), Paint::default()];
    let [solid, glow] = &mut out;
    for b in &s.bits {
        // 飛到鏡頭前面的不畫,才不會擋住整個畫面
        if b.p.distance(eye) < 2.0 + b.size * 8.0 {
            continue;
        }
        let k = (b.life / b.max).clamp(0.0, 1.0);
        let q = Quat::from_euler(EulerRot::XYZ, b.p.x * 1.3 + b.life * 4.0, b.p.z + b.life * 3.0, 0.0);
        let size = Vec3::splat(b.size * (0.3 + 0.7 * (k * 2.0).min(1.0)));
        if b.glow {
            glow.cube(b.p, size, q, b.col, (k * 1.6).min(1.0));
        } else {
            // 天暗的時候跟著暗
            solid.cube(b.p, size, q, b.col, 1.0 - 0.6 * s.dark);
        }
    }
    if let Some(h) = s.heaven {
        crate::finale::paint(s, h, eye, solid, glow);
    }
    if let Some((p, yaw)) = s.still {
        let q = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(0.03 * (s.clock * 0.8).sin());
        for (y, sz, c) in [(0.4, Vec3::new(0.68, 0.8, 0.5), 0x16131f), (1.0, Vec3::new(0.54, 0.5, 0.38), 0x221e30), (1.5, Vec3::new(0.44, 0.5, 0.4), 0x1a1624)] {
            solid.cube(p + q * Vec3::Y * y, sz, q, rgb(c), 1.0);
        }
        solid.cube(p + q * Vec3::new(0.0, 1.47, 0.2), Vec3::new(0.32, 0.38, 0.06), q, rgb(0xe2ded4), 0.8);
    }
    if let Some(p) = s.road {
        // 風一直往上吹:淡淡的光和一片一片往上飄的羽毛
        glow.beam(p, 2.2, 60.0, rgb(0xcfe6ff), 0.3 * part((p - eye).xz().length(), 2.0, 9.0));
        for i in 0..26 {
            let (h, a) = ((s.clock * 0.09 + i as f32 * 0.618).fract(), i as f32 * 2.4 + s.clock * 0.7);
            let at = p + turn(Vec3::X, a) * (1.0 + 1.6 * (i as f32 * 1.7).sin().abs()) + Vec3::Y * h * 34.0;
            solid.cube(at, Vec3::new(0.12, 0.04, 0.34), Quat::from_euler(EulerRot::YXZ, a, 0.6 * (a * 1.3).sin(), 0.4), rgb(0xf4f2ea), 1.0);
        }
    }
    if let Some((p, yaw)) = s.cat {
        // 坐著的黑貓:身體、頭、耳朵、晃來晃去的尾巴;金色的眼睛偶爾眨一下
        let q = Quat::from_rotation_y(yaw);
        let mut b = |x: f32, y: f32, z: f32, sz: [f32; 3], c: u32, light: f32| solid.cube(p + q * Vec3::new(x, y, z), Vec3::from_array(sz), q, rgb(c), light);
        b(0.0, 0.22, -0.05, [0.3, 0.44, 0.36], 0x1a1622, 1.0);
        b(0.0, 0.12, 0.17, [0.26, 0.24, 0.12], 0x221c2c, 1.0);
        b(0.0, 0.57, 0.06, [0.34, 0.28, 0.28], 0x1e1a28, 1.0);
        for i in 0..4 {
            b(0.09 * i as f32 * (s.clock * 1.6).sin(), 0.06 + 0.02 * i as f32, -0.28 - 0.1 * i as f32, [0.09, 0.09, 0.12], 0x1a1622, 1.0);
        }
        for e in [-1.0, 1.0] {
            b(0.11 * e, 0.76, 0.04, [0.1, 0.12, 0.08], 0x1e1a28, 1.0);
        }
        if (s.clock * 0.35).fract() > 0.05 {
            for e in [-0.09, 0.09] {
                glow.cube(p + q * Vec3::new(e, 0.59, 0.205), Vec3::new(0.07, 0.07, 0.02), q, rgb(0xffd060), 1.0);
            }
        }
    }
    if let Some(g) = &s.gate {
        gate(g, s, solid, glow);
    }
    // 打倒折翼:一圈暖光推過整個村子
    if let Some((p, t)) = s.win {
        for (at, k) in [(0.0, 1.0), (0.35, 0.6), (0.8, 0.35)] {
            let v = part(t, at, at + 3.2);
            if v > 0.0 && v < 1.0 {
                let r = 2.0 + 75.0 * (1.0 - (1.0 - v).powi(2));
                glow.ring(p + Vec3::Y * 0.4, (r - 7.0).max(0.0), r, rgb(0xffd890), [0.0, k * (1.0 - v)]);
            }
        }
        // 站在光柱裡的時候淡一點,才不會整片白
        let out = part((p - eye).xz().length(), 2.0, 9.0);
        glow.beam(p, 4.0, 60.0, rgb(0xffe8b8), (0.12 + 0.68 * out) * (1.0 - part(t, 0.0, 3.0)));
    }
    if let Some(x) = s.scene.filter(|x| x.k == DAWN) {
        for l in crate::square::LAMPS {
            // 從中間往外,一盞一盞射出光柱
            let [a, b] = x.sq.at(l[0], l[1]);
            let p = Vec3::new(a as f32 + 0.5, x.c.y + 0.6, b as f32 + 0.5);
            let v = x.t - 1.2 - p.distance(x.c) * 0.075;
            if v > 0.0 {
                let k = ease(v / 0.25) * (1.0 - part(x.t, 6.0, 9.0));
                glow.beam(p, 0.8, 70.0 * ease(v / 0.5), rgb(0xffd890), 0.4 * k * part((p - eye).xz().length(), 3.0, 10.0));
                glow.ring(p, 0.0, 5.0, rgb(0xffd890), [0.5 * k, 0.0]);
            }
        }
        for (at, k) in [(1.2, 1.0), (2.0, 0.7), (2.8, 0.5)] {
            let v = part(x.t, at, at + 2.6);
            if v > 0.0 && v < 1.0 {
                let r = 2.0 + 55.0 * (1.0 - (1.0 - v).powi(2));
                glow.ring(x.c + Vec3::Y * 0.3, (r - 8.0).max(0.0), r, rgb(0xffe0a8), [0.0, k * (1.0 - v)]);
            }
        }
    }
    // 天亮以後:想起自己是誰的人站在廣場上
    if let Some(q) = s.sq.filter(|_| s.dusk < 0.4) {
        for (i, [x, z]) in [[-5, 4], [-3, 6], [4, 5], [6, 2], [-6, -1], [5, -3], [2, 8], [-2, 11], [3, 13]].into_iter().enumerate() {
            let [a, b] = q.at(x, z);
            winged(solid, Vec3::new(a as f32 + 0.5, q.y as f32, b as f32 + 0.5), eye, i, s);
        }
    }
    let Some((_, k)) = s.now else { return out };
    let (t, set, reg) = (s.t, &s.set, region(k));
    let (c, w, col) = (set.c, set.w, rgb(LOOKS[reg].col));
    let floor = Vec3::Y * 0.06;
    let posts = arena::posts(w as i32);
    // 地上的光:從八根柱子往祭壇跑,落地後往外散掉
    let (run, gone) = (ease(t / (RISE - 0.1)), part(t, HIT, HIT + 0.6));
    if t > 0.1 && gone < 1.0 && reg < 6 {
        let k = (1.0 - gone) * (0.65 + 0.2 * (t * 13.0).sin());
        for q in posts {
            let p = post_top(set, q);
            let far = Vec3::new(p.x, c.y, p.z) + floor;
            let near = far.lerp(c + floor, run * (1.0 - 1.8 / w));
            let side = (near - far).cross(Vec3::Y).normalize_or_zero();
            for (wide, k) in [(0.12, 1.0), (0.5, 0.35)] {
                glow.quad([far - side * wide, far + side * wide, near + side * wide, near - side * wide], col, [k; 4].map(|v| v * k));
            }
        }
        for r in [2.6, 7.0, w - 3.5].into_iter().filter(|r| *r < w - 1.0) {
            let k = k * ease(run * 2.0 - 0.6);
            glow.ring(c + floor, r, r + 0.35, col, [k, k * 0.5]);
        }
    }
    // 祭壇的光柱
    if let Some(q) = s.sq.filter(|_| reg == 7 && t < HIT + 0.2) {
        // 吞燈:每一盞燈的光都被拉過去,吸進胸口
        let chest = place(reg, t.max(RISE), set).map_or(set.land, |b| b.0) + Vec3::Y * 4.4;
        for (i, l) in crate::square::LAMPS.iter().enumerate() {
            let [a, b] = q.at(l[0], l[1]);
            let p = Vec3::new(a as f32 + 0.5, set.land.y + 0.7, b as f32 + 0.5);
            let k = ease((t - 0.3 - i as f32 * 0.1) / 0.8) * (1.0 - part(t, DIVE, HIT + 0.2));
            if k <= 0.0 {
                continue;
            }
            // 中間往上拱的一條光,上面一顆一顆往他那邊跑
            let at = |v: f32| p.lerp(chest, v) + Vec3::Y * (v * (1.0 - v) * 10.0);
            for j in 0..10 {
                let (v, w) = (j as f32 / 10.0, (j + 1) as f32 / 10.0);
                glow.line(eye, at(v), at(w), 0.3 + 0.12 * (t * 8.0 + i as f32).sin(), col, [0.75 * k; 2]);
            }
            for j in 0..4 {
                let v = (t * 0.9 + j as f32 * 0.25 + i as f32 * 0.13).fract();
                let near = part(at(v).distance(eye), 3.0, 9.0);
                glow.cube(at(v), Vec3::splat(0.34 * near), Quat::from_rotation_y(t * 5.0), Vec3::ONE, k);
            }
            glow.ring(p, 0.0, 3.5, col, [0.6 * k, 0.0]);
        }
    }
    if t > RISE && t < HIT + 0.4 && reg < 6 {
        let (up, thin) = (ease((t - RISE) / 0.3), 1.0 - ease(part(t, DIVE, HIT + 0.4)));
        let r = (1.1 + 0.2 * (t * 17.0).sin()) * (0.25 + 0.75 * thin) * (1.0 + 1.5 * (1.0 - up));
        glow.beam(c, r * 2.6, 60.0 * up, col, 0.42 * thin.max(0.1));
        glow.beam(c, r, 60.0 * up, Vec3::ONE, 0.32 * thin.max(0.05));
    }
    let body = place(reg, t, set);
    match reg {
        // 蛛絲:從身體拉到八根柱子頂上,落地就斷
        2 if (RISE + 0.7..HIT + 0.15).contains(&t) => {
            if let Some((b, ..)) = body {
                let from = b + Vec3::Y * 2.6;
                for (i, q) in posts.into_iter().enumerate() {
                    let g = ease((t - RISE - 0.7 - i as f32 * 0.09) / 0.35);
                    if g > 0.0 {
                        solid.line(eye, from, from.lerp(post_top(set, q), g), 0.16, rgb(0xf4f2ea), [0.9; 2]);
                    }
                }
            }
        }
        // 冰柱:一圈從地上長出來,落地那一刻全碎(碎片是 burst 放的)
        4 if (RISE..HIT).contains(&t) => {
            for i in 0..14 {
                let a = i as f32 / 14.0 * TAU;
                let r = if i % 2 == 0 { w * 0.45 } else { w * 0.62 };
                let foot = c + turn(Vec3::X, a) * r;
                // 擋在鏡頭和雪女中間、離鏡頭太近的縮回去
                let to = body.map_or(c, |b| b.0) - eye;
                let on = ((foot - eye).xz().dot(to.xz()) / to.xz().length_squared().max(1.0)).clamp(0.0, 1.0);
                let clear = ease(((foot - eye).xz().distance(to.xz() * on) - 1.8) / 2.0) * ease((foot.distance(eye) - 7.0) / 2.5);
                let h = (3.0 + (i * 5 % 4) as f32 * 1.4) * ease((t - RISE - i as f32 * 0.12) / 0.5) * clear;
                if h > 0.05 {
                    let q = Quat::from_rotation_y(a * 3.0) * Quat::from_rotation_z(0.18 * ((i * 7) as f32).sin());
                    let p = foot + Vec3::Y * h * 0.5;
                    solid.cube(p, Vec3::new(0.9, h, 0.9), q, rgb(0x8fd4f6), 0.75);
                    glow.cube(p, Vec3::new(1.15, h + 0.3, 1.15), q, col, 0.22);
                }
            }
        }
        _ => {}
    }
    // 落地:一圈一圈往外推
    if t > HIT {
        for (at, k) in [(HIT, 1.0), (HIT + 0.14, 0.7), (HIT + 0.45, 0.9), (HIT + 0.62, 0.5)] {
            let v = part(t, at, at + 0.85);
            if v > 0.0 && v < 1.0 {
                let (r, k) = (1.0 + (w + 16.0) * (1.0 - (1.0 - v).powi(2)), k * (1.0 - v));
                glow.ring(set.land + floor * 2.0, (r - 3.2).max(0.0), r, col, [0.0, k]);
                glow.ring(set.land + Vec3::Y * 0.5, (r - 0.9).max(0.0), r, Vec3::ONE, [0.0, k * 0.7]);
            }
        }
        let k = 1.0 - part(t, HIT, HIT + 0.5);
        glow.beam(set.land, 4.5 * (1.4 - k), 45.0, col, k);
    }
    // 閃電:歪歪扭扭一條打在柱子頂上
    if s.bolt.1 > 0.0 && (s.bolt.1 * 60.0).sin() > -0.4 {
        let to = if t >= HIT { set.land } else { post_top(set, posts[s.bolt.0]) };
        let mut a = to + Vec3::new(3.0, 48.0, -2.0);
        for i in 1..=10 {
            let j = |v: f32| ((i as f32 + s.bolt.0 as f32 * 3.7) * v).sin() * 2.4 * (i < 10) as u8 as f32;
            let b = (to + Vec3::new(3.0, 48.0, -2.0)).lerp(to, i as f32 / 10.0) + Vec3::new(j(12.9), 0.0, j(7.3));
            glow.line(eye, a, b, 0.5, Vec3::ONE, [1.0; 2]);
            glow.line(eye, a, b, 2.4, col, [0.35; 2]);
            a = b;
        }
    }
    out
}

/// 風羽族的人:淺色的衣服、收起來的翅膀,有臉了,慢慢轉過來看你
pub fn winged(o: &mut Paint, p: Vec3, eye: Vec3, i: usize, s: &Show) {
    let d = eye - p;
    let (sway, near) = ((s.clock * 1.1 + i as f32 * 1.7).sin(), d.xz().length() < 14.0);
    let yaw = if near { d.x.atan2(d.z) } else { i as f32 * 2.1 + 0.4 * (s.clock * 0.3 + i as f32).sin() };
    let q = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(0.02 * sway);
    let tall = [1.0, 0.92, 1.05, 0.7, 0.98][i % 5];
    let robe = rgb([0xe8e0d0, 0xc8d8e4, 0xe4ccd0, 0xd0dcc4][i % 4]);
    let hair = rgb([0x2a2420, 0x4a3828, 0x8a8478, 0x1c1c24][i * 7 % 4]);
    let mut put = |x: f32, y: f32, z: f32, w: f32, h: f32, l: f32, c: Vec3| o.cube(p + q * (Vec3::new(x, y, z) * tall), Vec3::new(w, h, l) * tall, q, c, 1.0 - 0.6 * s.dark);
    put(0.0, 0.36, 0.0, 0.56, 0.72, 0.4, robe * 0.9);
    put(0.0, 0.98, 0.0, 0.52, 0.56, 0.32, robe);
    put(0.0, 0.8, 0.0, 0.54, 0.1, 0.34, rgb(0x8a78c8));
    for x in [-1.0, 1.0] {
        put(0.33 * x, 0.94, 0.02 * sway, 0.15, 0.6, 0.22, robe * 0.95);
        put(0.33 * x, 0.6, 0.02, 0.11, 0.1, 0.12, rgb(0xf0cda8));
        // 翅膀
        put(0.26 * x, 1.0, -0.24, 0.2, 0.7, 0.1, rgb(0xf8f4ea));
        put(0.4 * x, 0.78, -0.26, 0.16, 0.76, 0.08, rgb(0xe8e2d4));
        put(0.09 * x, 1.5, 0.205, 0.06, 0.07, 0.02, rgb(0x201a18));
    }
    put(0.0, 1.48, 0.0, 0.4, 0.42, 0.4, rgb(0xf0cda8));
    put(0.0, 1.66, -0.02, 0.44, 0.14, 0.44, hair);
    put(0.0, 1.5, -0.19, 0.44, 0.4, 0.08, hair);
    put(0.0, 1.38, 0.205, 0.12, 0.03, 0.02, rgb(0xa85848));
}

/// 黑色的鳥居:兩根柱子、兩道橫木、翹起來的兩頭,裡面一片紫色的光,光裡站著一排人影
fn gate(g: &Gate, s: &Show, solid: &mut Paint, glow: &mut Paint) {
    let q = Quat::from_rotation_y(g.yaw);
    let base = g.c - Vec3::Y * (HIGH + 5.0) * (1.0 - g.up);
    let at = |x: f32, y: f32, z: f32| base + q * Vec3::new(x, y, z);
    let (black, edge, col) = (rgb(0x1a1622), rgb(0x2c2638), rgb(LOOKS[6].col));
    for x in [-WIDE, WIDE] {
        solid.cube(at(x, HIGH * 0.5 - 4.0, 0.0), Vec3::new(2.2, HIGH + 8.0, 2.2), q, black, 1.0);
        solid.cube(at(x, 0.6, 0.0), Vec3::new(3.4, 2.4, 3.4), q, edge, 1.0);
        solid.cube(at(x, HIGH - 0.6, 0.0), Vec3::new(3.0, 0.8, 3.0), q, edge, 1.0);
        // 柱子上的裂痕透著光
        for i in 0..9 {
            let y = 2.5 + i as f32 * 1.9;
            let k = g.up * (0.5 + 0.5 * (s.t * 3.0 + y).sin()).max(g.lit * 0.6);
            glow.cube(at(x + 0.5 * (y * 4.1).sin(), y, 1.12), Vec3::new(0.14, 2.1, 0.06), q * Quat::from_rotation_z(0.6 * (y * 2.7).sin()), col, k);
        }
    }
    solid.cube(at(0.0, HIGH - 4.0, 0.0), Vec3::new(WIDE * 2.0 + 5.0, 1.5, 1.5), q, black, 1.0);
    solid.cube(at(0.0, HIGH - 1.7, 0.0), Vec3::new(1.8, 3.2, 0.9), q, edge, 1.0);
    solid.cube(at(0.0, HIGH + 0.6, 0.0), Vec3::new(WIDE * 2.0 + 5.0, 1.7, 2.4), q, black, 1.0);
    solid.cube(at(0.0, HIGH + 1.9, 0.0), Vec3::new(WIDE * 2.0 + 6.0, 1.0, 3.2), q, edge, 1.0);
    for x in [-1.0, 1.0] {
        solid.cube(at(x * (WIDE + 4.3), HIGH + 1.5, 0.0), Vec3::new(4.2, 1.7, 2.8), q * Quat::from_rotation_z(0.28 * x), black, 1.0);
    }
    if g.lit <= 0.0 {
        return;
    }
    // 裡面:一格一格慢慢翻動的光,中間最亮
    let (w, h) = (WIDE - 1.0, HIGH - 4.7);
    let (nx, ny) = (12, 10);
    let v = |i: i32, j: i32| {
        let (x, y) = (i as f32 / nx as f32 * 2.0 - 1.0, j as f32 / ny as f32);
        let wave = (x * 5.0 + s.clock * 1.3).sin() * (y * 7.0 - s.clock * 1.9).sin() + (x * 9.0 - y * 4.0 + s.clock * 0.8).sin() * 0.5;
        g.lit * (0.5 + 0.22 * wave) * (1.15 - 0.6 * x * x) * (1.1 - 0.5 * y)
    };
    let p = |i: i32, j: i32| at((i as f32 / nx as f32 * 2.0 - 1.0) * w, j as f32 / ny as f32 * h, 0.0);
    for i in 0..nx {
        for j in 0..ny {
            glow.quad([p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)], col, [v(i, j), v(i + 1, j), v(i + 1, j + 1), v(i, j + 1)]);
        }
    }
    // 地上被照亮的一片
    let f = |x: f32, z: f32| g.c + q * Vec3::new(x, 0.08, z);
    glow.quad([f(-w, 0.0), f(w, 0.0), f(w * 1.8, 15.0), f(-w * 1.8, 15.0)], col, [0.5 * g.lit, 0.5 * g.lit, 0.0, 0.0]);
    // 光裡站著的人:還沒走出來
    for i in 0..9 {
        let x = (i as f32 - 4.0) * 1.8 + 0.3 * (i as f32 * 5.1).sin();
        let tall = 5.2 + 1.6 * (i as f32 * 3.7).sin().abs();
        let sway = Quat::from_rotation_z(0.05 * (s.clock * 0.9 + i as f32).sin());
        for (y, sx, sy) in [(0.32, 1.7, 0.64), (0.72, 1.2, 0.3), (0.92, 0.9, 0.2)] {
            solid.cube(at(x, tall * y, 0.5 + 0.5 * (i % 2) as f32), Vec3::new(sx, tall * sy, 0.3), q * sway, rgb(0x0b0910), 1.0);
        }
        // 有一隻混進來的貓
        for e in [-0.28, 0.28].into_iter().filter(|_| i == 6) {
            solid.cube(at(x + e, tall * 1.03, 0.5), Vec3::new(0.3, 0.45, 0.3), q * sway, rgb(0x0b0910), 1.0);
        }
    }
}

/// 畫:兩份網格、黑邊、名字
#[allow(clippy::type_complexity)]
pub fn draw(
    s: Res<Show>,
    look: Res<Look2>,
    mut meshes: ResMut<Assets<Mesh>>,
    cam: Single<&Transform, With<Me>>,
    mut vis: Query<(&Drawn, &mut Visibility), Without<FilmUi>>,
    mut root: Single<&mut Visibility, With<FilmUi>>,
    mob_q: Query<&Mob>,
    mut parts: Query<(&FilmPart, Option<&mut Node>, Option<&mut Text>, Option<&mut TextColor>, Option<&mut UiTransform>, Option<&mut TextShadow>)>,
) {
    let busy = s.now.is_some() || !s.bits.is_empty() || s.gate.is_some() || s.still.is_some() || s.cat.is_some() || s.road.is_some() || s.heaven.is_some() || s.win.is_some() || s.scene.is_some() || s.sq.is_some();
    let mut done = [false; 2];
    if busy {
        for (i, p) in paint(&s, s.cam.map_or(cam.translation, |c| c.0)).into_iter().enumerate() {
            done[i] = !p.idx.is_empty();
            if done[i] {
                let _ = meshes.insert(&look.mesh[i], p.mesh());
            }
        }
    }
    for (d, mut v) in &mut vis {
        v.set_if_neq(if done[d.0] { Visibility::Visible } else { Visibility::Hidden });
    }
    // 名字、下面那一行、演到第幾秒、總共幾秒、名字第幾秒出來
    let (name, line, t, len, at) = match (s.now, s.scene) {
        (Some((id, k)), _) => (mob_q.iter().find(|m| m.id == id).map_or(String::new(), Mob::name), LOOKS[region(k)].say, s.t, FULL, HIT + 0.45),
        (_, Some(x)) => (SCENES[x.k].1.to_string(), SCENES[x.k].2, x.t, SCENES[x.k].0, SCENES[x.k].3),
        _ => {
            root.set_if_neq(Visibility::Hidden);
            return;
        }
    };
    root.set_if_neq(Visibility::Visible);
    let bars = if s.film { ease(t / 0.7) * (1.0 - ease(part(t, len - BACK, len - 0.1))) } else { 0.0 };
    // 名字:落地之後大大地蓋上來
    let (come, go) = (part(t, at, at + if s.now.is_some() { 0.2 } else { 1.2 }), part(t, len - 0.5, len));
    let show = ease(come) * (1.0 - go);
    for (part, node, text, color, tf, dim) in &mut parts {
        let (say, col, scale) = match part {
            FilmPart::Top | FilmPart::Bottom => {
                if let Some(mut n) = node {
                    n.height = percent(11.0 * bars);
                }
                continue;
            }
            FilmPart::Name => (name.clone(), Color::srgba(1.0, 0.95, 0.86, show), 1.0 + if s.now.is_some() { 1.2 } else { 0.15 } * (1.0 - ease(come))),
            FilmPart::Say => (line.into(), Color::srgba(1.0, 0.86, 0.6, show * 0.95), 1.0),
            FilmPart::Skip => (format!("{} 跳過", crate::bind::Act::Jump.name()), Color::srgba(1.0, 1.0, 1.0, 0.5 * bars), 1.0),
        };
        if let Some(mut x) = text
            && x.0 != say
        {
            x.0 = say;
        }
        if let Some(mut c) = color {
            c.0 = col;
        }
        if let Some(mut d) = dim {
            d.color = Color::BLACK.with_alpha(col.alpha() * 0.8);
        }
        if let Some(mut u) = tf {
            u.scale = Vec2::splat(scale);
        }
    }
}

// ---- 鏡頭 ----

/// 沒有 Boss 的場面:鏡頭在哪、看哪裡
fn pan(x: &Scene) -> (Vec3, Vec3) {
    if x.k >= RISEN {
        return crate::finale::pan(x);
    }
    let (t, front) = (x.t, turn(Vec3::Z, x.yaw));
    if x.k == FIRST {
        // 從遠遠的黑暗裡飛過來:先看到整座浮著的村子
        let u = ease(part(t, 0.0, SCENES[FIRST].0 - BACK));
        return (x.c + turn(front, 0.9 - 0.75 * u) * (92.0 - 52.0 * u) + Vec3::Y * (6.0 + 13.0 * u), x.c + Vec3::Y * (2.0 + 3.0 * u));
    }
    // 天亮:從廣場上往後往上拉,看到整個村子
    let (u, up) = (ease(part(t, 2.0, 8.5)), ease(part(t, 0.8, 5.0)));
    (x.c + turn(front, -0.1 - 0.6 * u) * (12.0 + 44.0 * u) + Vec3::Y * (2.5 + 24.0 * up), x.c + Vec3::Y * (4.0 + 2.0 * u))
}

/// 第 t 秒鏡頭想在哪、看哪裡。side:人站的那邊
fn shot(t: f32, s: &Set, reg: usize, tall: f32, eye: Vec3) -> (Vec3, Vec3) {
    let front = turn(Vec3::Z, s.yaw);
    if reg == 6 && t < DIVE {
        // 從大街中間往上升,越過村子的小鳥居:後面立起一座大的
        let go = |z: f32, y: f32, side: f32| s.c + front * z + turn(front, std::f32::consts::FRAC_PI_2) * side + Vec3::Y * y;
        let (k, u) = (ease(t / 1.3), part(t, RISE, DIVE));
        let up = ease(part(t, 0.5, OPEN - 0.3));
        let p = eye.lerp(go(39.0 - 5.0 * ease(u), 7.0 + 7.0 * up, 1.5 - 3.0 * u), k) + Vec3::Y * 1.5 * (k * std::f32::consts::PI).sin();
        return (p, s.c + Vec3::Y * (5.0 + 6.0 * up));
    }
    if reg == 8 && t < DIVE {
        let ((p, l), k) = (crate::finale::low(t), ease(t / 1.2));
        return (eye.lerp(p, k), l);
    }
    let body = if reg == 8 && t < HIT { crate::finale::fall(t).0 } else { place(reg, t.max(RISE), s).map_or(s.c, |p| p.0) + Vec3::Y * tall * 0.5 };
    if t < RISE {
        // 從你的眼睛往後往上拉,看到整座石台
        let k = ease(t / 1.3);
        (eye.lerp(s.c + turn(front, 0.25) * s.w * 0.9 + Vec3::Y * 6.0, k), s.c + Vec3::Y * 3.0)
    } else if t < DIVE {
        // 低低地繞著祭壇,抬頭看牠(祭壇也要在畫面裡,才看得出多大)
        let u = part(t, RISE, DIVE);
        (s.c + turn(front, 0.25 + 1.5 * u) * s.w * if s.w > 12.0 { 0.77 } else { 0.7 } + Vec3::Y * 1.2, (s.c + Vec3::Y * 4.0).lerp(body, 0.68))
    } else if reg == 6 {
        // 大街只有七格寬,兩邊是攤位:貼著中間拍,後面是整座鳥居
        let near = 7.5 - 1.5 * ease(part(t, HIT + 0.2, FULL - BACK));
        (s.land + turn(front, 0.2) * near + Vec3::Y * 1.0, body.lerp(s.land + Vec3::Y * tall * 0.75, ease(part(t, HIT - 0.15, HIT + 0.1))))
    } else {
        // 站在落地的地方前面,仰著拍;落地後往前推
        let near = 1.75 * tall + 2.2 - 0.5 * tall * ease(part(t, HIT + 0.2, FULL - BACK));
        let (near, a) = if s.w > 12.0 { (near, 0.62) } else { (near.min(s.w * 0.85), 0.9) };
        (s.land + turn(front, a) * near + Vec3::Y * 0.9, body.lerp(s.land + Vec3::Y * tall * 0.55, ease(part(t, HIT - 0.15, HIT + 0.1))))
    }
}

/// 一幀開頭:把鏡頭放回眼睛
pub fn cam_restore(mut s: ResMut<Show>, mut tf: Single<&mut Transform, With<Me>>) {
    if let Some(e) = s.eye.take() {
        **tf = e;
    }
}

/// 畫之前:換成拍出場的鏡頭
pub fn cam_apply(time: Res<Time>, mut s: ResMut<Show>, world: Res<crate::World>, mut film: ResMut<crate::wings::Cam3>, mut tf: Single<&mut Transform, With<Me>>) {
    if let Some(x) = s.scene.filter(|_| s.film) {
        film.film = x.t < SCENES[x.k].0 - 0.25;
        let eye = **tf;
        let (p, l) = pan(&x);
        s.cam = Some((p, l));
        let j = s.shake * s.shake * 0.3;
        let tt = time.elapsed_secs();
        let mut out = Transform::from_translation(p).looking_at(l + Vec3::new((tt * 61.0).sin(), (tt * 73.0).sin(), 0.0) * j, Vec3::Y);
        let back = ease(part(x.t, SCENES[x.k].0 - BACK, SCENES[x.k].0 - 0.05));
        out.translation = out.translation.lerp(eye.translation, back);
        out.rotation = out.rotation.slerp(eye.rotation, back);
        s.eye = Some(eye);
        **tf = out;
        return;
    }
    film.film = s.film && s.t < FULL - 0.25;
    let (true, Some((_, k))) = (s.film, s.now) else {
        // 沒在拍:牠落地、怒吼時畫面還是會震(health.shake_t)
        s.cam = None;
        return;
    };
    let (t, eye) = (s.t, **tf);
    let kd = &crate::mobs::KINDS[k];
    let (want, look) = shot(t, &s.set, region(k), kd.h() * kd.sy, eye.translation);
    // 撲下來那一刻直接切鏡頭,其他的慢慢跟
    let dt = time.delta_secs().min(0.1);
    let cut = t >= DIVE && t - dt < DIVE;
    let (mut p, mut l) = match s.cam {
        Some((p, l)) if !cut => {
            let (a, b) = (1.0 - (-dt * 5.0).exp(), 1.0 - (-dt * 9.0).exp());
            (p.lerp(want, a), l.lerp(look, b))
        }
        Some(_) => (want, look),
        None => (eye.translation, eye.translation + eye.forward() * 6.0),
    };
    // 不要跑進山裡:從石台上方往鏡頭看過去,碰到方塊就停在前面
    let from = if region(k) == 6 { s.set.land + Vec3::Y * 3.0 } else { s.set.c + Vec3::Y * 4.5 };
    let n = ((p - from).length() / 0.25).ceil().max(1.0);
    for i in 1..=n as i32 {
        let q = from.lerp(p, i as f32 / n);
        if block::solid(world.get(q.x.floor() as i32, (q.y - 0.2).floor() as i32, q.z.floor() as i32)) && q.distance(s.set.c) > s.set.w * 0.7 {
            p = from.lerp(p, (i - 2).max(0) as f32 / n);
            break;
        }
    }
    s.cam = Some((p, l));
    let j = s.shake * s.shake * 0.35;
    let tt = time.elapsed_secs();
    l += Vec3::new((tt * 61.0).sin(), (tt * 73.0).sin(), (tt * 53.0).cos()) * j;
    let mut out = Transform::from_translation(p + Vec3::Y * (tt * 67.0).sin() * j * 0.4).looking_at(l, Vec3::Y);
    let back = ease(part(t, FULL - BACK, FULL - 0.05));
    if back > 0.0 {
        out.translation = out.translation.lerp(eye.translation, back);
        out.rotation = out.rotation.slerp(eye.rotation, back);
    }
    s.eye = Some(eye);
    **tf = out;
}

/// 拍的時候藏起其他介面;鏡頭要回來了就放回去
pub fn hide_ui(mut s: ResMut<Show>, mut q: Query<(Entity, &mut Visibility), (With<Node>, Without<ChildOf>, Without<FilmUi>)>) {
    if s.away() {
        for (e, mut v) in &mut q {
            if !s.hid.iter().any(|h| h.0 == e) {
                s.hid.push((e, *v));
            }
            v.set_if_neq(Visibility::Hidden);
        }
    } else {
        for (e, old) in std::mem::take(&mut s.hid) {
            if let Ok((_, mut v)) = q.get_mut(e) {
                *v = old;
            }
        }
    }
}

/// Boss 血條:落地之後才出來,從空的一路填滿
pub fn bar(en: f32) -> Option<f32> {
    let left = FULL - HIT;
    (en < left - 0.7).then(|| (1.0 - en / (left - 0.8)).clamp(0.0, 1.0))
}
