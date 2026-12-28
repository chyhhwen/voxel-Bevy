//! 怪物和 Boss 的動作:每一種自己走路、站著、蓄力、出手、挨打、出招、出場、倒下的樣子。
//! 只管看起來怎麼動;傷害、什麼時候打到、走多快都在 mobs.rs,這裡不碰。
//! 身體分成幾塊骨頭(`part` 決定每個方塊跟著哪一塊),`pose` 算出每塊的角度,`Pose::place` 換成每塊的位置。
//! 角度的方向(模型面向 +z、右手在 +x):x 正 = 往前彎、手往前舉是負的;y 正 = 往右轉;z 正 = 右手往外抬。

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use bevy::prelude::*;

use crate::mobs::KINDS;

/// 骨頭:腰以下、上身、頭、兩手、兩腳、兩邊的翅膀(尾巴、鬼火)、前臂、另外一塊(弓、舌頭、錫杖、下巴、蜘蛛肚子)、裙襬
pub const ROOT: usize = 0;
pub const TORSO: usize = 1;
pub const HEAD: usize = 2;
const AL: usize = 3;
const AR: usize = 4;
const LL: usize = 5;
const LR: usize = 6;
const TL: usize = 7;
const TR: usize = 8;
const FL: usize = 9;
const FR: usize = 10;
const X1: usize = 11;
const X2: usize = 12;
/// 蜘蛛的八隻腳從這裡開始(蜘蛛沒有裙襬,借同一格)
const LEG: usize = 12;
pub const N: usize = 20;

/// Boss 出招前幾秒開始擺姿勢(招式 1 砸地、2 叫手下、3 射一排、4 骨刺、5 轉一圈砍)
pub fn windup(sk: u8) -> f32 {
    match sk {
        1 => 0.6,
        2 => 1.0,
        3 => 0.7,
        5 => 0.8,
        _ => 0.9,
    }
}
/// 出招之後的動作演幾秒
pub const CAST: f32 = 0.9;
/// 出手的動作演幾秒(打到的那一下在最前面)
const BLOW: f32 = 0.55;

/// 第 k 種怪物的第 i 個方塊跟著哪塊骨頭(只有不照旗標分的才寫在這裡)
fn special(k: usize, i: usize) -> Option<usize> {
    let r = |a: usize, b: usize| (a..=b).contains(&i);
    Some(match k {
        0 if r(17, 27) => HEAD,
        1 if r(13, 18) => HEAD,
        1 if r(19, 22) => X1,
        2 => match i {
            0 => X2,
            1 | 2 => TORSO,
            9..=11 => AL,
            14..=16 => AR,
            17 | 18 => TL,
            19 | 20 => TR,
            _ => HEAD,
        },
        3 if i >= 18 => HEAD,
        4 | 9 => match i {
            0..=4 => ROOT,
            13 | 14 => X1,
            15 => AL,
            16 => AR,
            _ => TORSO,
        },
        5 if r(14, 20) => HEAD,
        6 if r(14, 16) || i >= 20 => HEAD,
        7 if r(24, 25) || r(28, 31) || r(34, 38) || i == 41 => HEAD,
        8 if r(11, 12) => HEAD,
        10 if r(10, 11) => X1,
        10 if r(14, 20) || r(25, 26) => HEAD,
        11 => match i {
            0..=23 => LEG + i / 3,
            24 | 25 => X1,
            26 => TORSO,
            _ => HEAD,
        },
        12 => match i {
            38..=40 | 48 | 49 => HEAD,
            _ => TORSO,
        },
        13 => match i {
            0..=6 => return None,
            7 | 8 => X2,
            9..=12 => TORSO,
            20 | 22 => TL,
            21 | 23 | 24 => TR,
            _ => HEAD,
        },
        14 if i == 32 => X1,
        14 if i >= 31 => HEAD,
        15 => match i {
            0 => HEAD,
            4..=8 => X1,
            14 | 15 => TL,
            16 | 17 => TR,
            18 | 19 => X2,
            _ => TORSO,
        },
        16 if r(5, 9) => FL,
        16 if r(12, 16) => FR,
        16 if r(24, 26) || i >= 29 => HEAD,
        17 if r(22, 24) => X2,
        17 if r(29, 35) => FL,
        17 if r(37, 43) => FR,
        17 if i == 45 => X1,
        17 if i >= 46 => HEAD,
        19 | 20 if r(11, 16) => HEAD,
        _ => return None,
    })
}

/// 沒寫在 `special` 裡的:會擺的腿和手臂看高度和左右,黏著的跟前一個,翅膀看左右,其他都算上身
pub struct Sorter {
    k: usize,
    last: usize,
}
impl Sorter {
    pub fn new(k: usize) -> Self {
        Sorter { k, last: TORSO }
    }
    pub fn part(&mut self, i: usize, p: &[f32; 8]) -> usize {
        let fl = p[7] as u8;
        let (x, low) = (p[0] + p[3], p[1] < 0.05);
        // 火車四隻腳:前腳算手、後腳算腳
        let leg = if self.k == 7 { p[2] + p[5] < 0.0 } else { low };
        let b = if fl & 128 != 0 {
            self.last
        } else if fl & 1 != 0 {
            match (leg, x < 0.0) {
                (true, true) => LL,
                (true, false) => LR,
                (false, true) => AL,
                (false, false) => AR,
            }
        } else if fl & 8 != 0 {
            if x < 0.0 { TL } else { TR }
        } else {
            TORSO
        };
        if fl & (1 | 8) != 0 && fl & 128 == 0 {
            self.last = b;
        }
        special(self.k, i).unwrap_or(b)
    }
}

/// 每塊骨頭接在哪塊上面
fn parent(k: usize, b: usize) -> usize {
    match b {
        TORSO | LL | LR => ROOT,
        HEAD => if k == 12 { ROOT } else { TORSO },
        TL | TR => if matches!(k, 2 | 13 | 15) { ROOT } else { TORSO },
        FL => AL,
        FR => AR,
        X1 => match k {
            1 => AL,
            10 => AR,
            14 | 17 => HEAD,
            _ => TORSO,
        },
        X2 => if k == 17 { TORSO } else { ROOT },
        _ if b > X2 => ROOT,
        _ => TORSO,
    }
}

/// 不是從方塊算出來的轉軸(腰、脖子、弓的握把…)
fn pivot(k: usize, b: usize) -> Option<Vec3> {
    let v = Vec3::new;
    Some(match (k, b) {
        (_, ROOT) => Vec3::ZERO,
        (0, TORSO) => v(0.0, 0.58, 0.0),
        (0, HEAD) => v(0.0, 1.25, 0.0),
        (1, TORSO) => v(0.0, 0.57, 0.0),
        (1, HEAD) => v(0.0, 1.16, 0.0),
        (1, X1) => v(-0.42, 0.93, 0.1),
        (2, TORSO) => v(0.0, 0.42, 0.0),
        (2, HEAD) => v(0.0, 1.38, 0.0),
        (2, X2) => v(0.0, 0.46, 0.0),
        (2, AL) => v(-0.31, 1.26, -0.02),
        (2, AR) => v(0.31, 1.26, -0.02),
        (2 | 13 | 15, TL | TR) => v(0.0, 1.0, 0.0),
        (3, TORSO) => v(0.0, 0.38, 0.0),
        (3, HEAD) => v(0.0, 1.29, 0.0),
        (4 | 9, TORSO) => v(0.0, 0.5, 0.0),
        (4 | 9, X1) => v(0.0, 0.76, 0.32),
        (4 | 9, AL) => v(-0.32, 0.88, 0.0),
        (4 | 9, AR) => v(0.32, 0.88, 0.0),
        (5 | 10, TORSO) => v(0.0, 0.6, 0.0),
        (5 | 10, HEAD) => v(0.0, 1.27, 0.0),
        (5 | 10, TL) => v(-0.08, 1.2, -0.22),
        (5 | 10, TR) => v(0.08, 1.2, -0.22),
        (10, X1) => v(0.37, 0.64, 0.13),
        (6, TORSO) => v(0.0, 0.36, 0.0),
        (6, HEAD) => v(0.0, 1.06, 0.14),
        (7, TORSO) => v(0.0, 0.6, -0.36),
        (7, HEAD) => v(0.0, 0.86, 0.42),
        (7, TL) => v(-0.15, 0.86, -0.5),
        (7, TR) => v(0.15, 0.86, -0.5),
        (8, TORSO) => v(0.0, 0.38, 0.0),
        (8, HEAD) => v(0.0, 1.32, 0.0),
        (11, TORSO) => v(0.0, 0.62, -0.05),
        (11, HEAD) => v(0.0, 0.6, 0.28),
        (11, X1) => v(0.0, 0.62, -0.22),
        (11, LEG..=19) => v(if (b - LEG) % 2 == 0 { -0.26 } else { 0.26 }, 0.77, 0.26 - 0.2 * ((b - LEG) / 2) as f32),
        (12, TORSO | HEAD) => v(0.0, 0.7, 0.0),
        (13, TORSO) => v(0.0, 0.72, 0.0),
        (13, HEAD) => v(0.0, 1.46, 0.0),
        (13, X2) => v(0.0, 0.72, 0.0),
        (14, TORSO) => v(0.0, 0.58, 0.0),
        (14, HEAD) => v(0.0, 1.24, 0.0),
        (14, X1) => v(0.0, 1.34, -0.03),
        (15, TORSO | HEAD) => v(0.0, 0.7, 0.0),
        (15, X1) => v(0.0, 0.84, -0.04),
        (15, X2) => v(0.0, 1.0, 0.0),
        (16, TORSO) => v(0.0, 0.36, 0.0),
        (16, HEAD) => v(0.0, 1.14, 0.12),
        (16, FL) => v(-0.345, 0.69, 0.09),
        (16, FR) => v(0.345, 0.69, 0.09),
        (19 | 20, TORSO) => v(0.0, 0.4, 0.0),
        (19 | 20, HEAD) => v(0.0, 1.22, 0.0),
        (17, TORSO) => v(0.0, 0.08, -0.25),
        (17, HEAD) => v(0.0, 1.24, -0.07),
        (17, X1) => v(0.0, 1.26, -0.02),
        (17, X2) => v(0.0, 0.45, 0.0),
        (17, FL) => v(-0.66, 0.5, 0.0),
        (17, FR) => v(0.66, 0.5, 0.0),
        _ => return None,
    })
}

/// 一種怪物的骨架:每塊的轉軸(模型座標)
pub struct Rig {
    piv: [Vec3; N],
}

pub fn rig(k: usize) -> &'static Rig {
    static RIGS: OnceLock<Vec<Rig>> = OnceLock::new();
    &RIGS.get_or_init(|| {
        KINDS.iter().enumerate().map(|(k, kd)| {
            let mut piv = [None; N];
            let mut s = Sorter::new(k);
            for (i, p) in kd.parts.iter().enumerate() {
                let b = s.part(i, p);
                // 腿、手臂:第一個方塊上面那一端的中間
                piv[b].get_or_insert(Vec3::new((p[0] + p[3]) * 0.5, p[4], (p[2] + p[5]) * 0.5));
            }
            Rig { piv: std::array::from_fn(|b| pivot(k, b).or(piv[b]).unwrap_or(Vec3::ZERO)) }
        }).collect()
    })[k]
}

/// 每塊骨頭的角度(弧度)、移動、縮放(縮放不會傳到接在上面的)
#[derive(Clone)]
pub struct Pose {
    pub a: [Vec3; N],
    pub o: [Vec3; N],
    pub s: [Vec3; N],
}
impl Default for Pose {
    fn default() -> Self {
        Pose { a: [Vec3::ZERO; N], o: [Vec3::ZERO; N], s: [Vec3::ONE; N] }
    }
}
impl Pose {
    fn r(&mut self, b: usize, x: f32, y: f32, z: f32) {
        self.a[b] += Vec3::new(x, y, z);
    }
    fn m(&mut self, b: usize, x: f32, y: f32, z: f32) {
        self.o[b] += Vec3::new(x, y, z);
    }
    /// 寬(x、z)和高各多幾成
    fn fat(&mut self, b: usize, w: f32, h: f32) {
        self.s[b] += Vec3::new(w, h, w);
    }
    /// 兩隻手一起:x 往前舉、y 往中間收、z 往外抬
    fn arms(&mut self, x: f32, y: f32, z: f32) {
        self.r(AL, x, y, -z);
        self.r(AR, x, -y, z);
    }
    /// 換成每塊骨頭在模型裡的 Transform
    pub fn place(&self, k: usize) -> [Transform; N] {
        let rg = rig(k);
        let mut rot = [Quat::IDENTITY; N];
        let mut at = [Vec3::ZERO; N];
        for b in 0..N {
            let own = Quat::from_euler(EulerRot::YXZ, self.a[b].y, self.a[b].x, self.a[b].z);
            let p = rg.piv[b] + self.o[b];
            if b == ROOT {
                (rot[b], at[b]) = (own, p);
            } else {
                let q = parent(k, b);
                rot[b] = rot[q] * own;
                at[b] = at[q] + rot[q] * (p - rg.piv[q]);
            }
        }
        std::array::from_fn(|b| Transform { translation: at[b] - rot[b] * (self.s[b] * rg.piv[b]), rotation: rot[b], scale: self.s[b] })
    }
}

/// 一隻現在在做什麼(從規則那邊抄來,加上畫面自己記的時間)
#[derive(Clone, Copy, Debug)]
pub struct State {
    /// 秒數(每隻錯開一點)
    pub t: f32,
    /// 走了多遠(弧度)、走路的擺動 0..1
    pub q: f32,
    pub wa: f32,
    /// 蓄力 0..1;這是第幾下(單雙數出不同的手)
    pub w: f32,
    pub n: u32,
    /// 剛出手幾秒(沒有 = 很大)
    pub x: f32,
    /// Boss:準備出哪一招、準備了多少;剛出哪一招、幾秒
    pub sk: u8,
    pub bw: f32,
    pub c: f32,
    /// 在空中:1 往上、-1 往下砸
    pub air: i8,
    pub roar: f32,
    pub rage: bool,
    /// 剛被打 1 → 0
    pub hk: f32,
}
impl Default for State {
    fn default() -> Self {
        State { t: 0.0, q: 0.0, wa: 0.0, w: 0.0, n: 0, x: 9.0, sk: 0, bw: 0.0, c: 9.0, air: 0, roar: 0.0, rage: false, hk: 0.0 }
    }
}

/// 0 → 1,頭尾慢慢來
fn ease(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}
/// 很快到底、停一下、慢慢收回來
fn hit(t: f32, up: f32, hold: f32, end: f32) -> f32 {
    if t >= end { 0.0 } else { ease(t / up) * (1.0 - ease((t - hold) / (end - hold))) }
}
/// 轉一整圈(從 0 到 TAU,轉完就是原位)
fn whirl(t: f32, dur: f32) -> f32 {
    if t >= dur { 0.0 } else { ease(t / dur) * TAU }
}

/// 第 k 種怪物現在的姿勢
pub fn pose(k: usize, st: &State) -> Pose {
    let mut p = Pose::default();
    let s = hit(st.x, 0.07, 0.18, BLOW);
    let striking = st.x < BLOW;
    // 出手的前 0.07 秒:蓄力的姿勢很快變成打出去
    let w = if striking { st.w * (1.0 - ease(st.x / 0.07)) } else { st.w };
    let odd = (st.n + !striking as u32) % 2 == 1;
    let c = hit(st.c, 0.1, 0.35, CAST);
    let (t, q, wa) = (st.t, st.q, st.wa);
    let sn = |f: f32| (t * f).sin();
    let (up, down) = ((st.air > 0) as u8 as f32, (st.air < 0) as u8 as f32);
    let (sk1, sk2, sk3, sk4) = (st.sk == 1, st.sk == 2, st.sk == 3, st.sk == 4);
    let on = |b: bool, v: f32| if b { v } else { 0.0 };
    let walk = |p: &mut Pose, leg: f32, arm: f32, bob: f32| {
        let a = q.sin() * wa;
        p.r(LL, a * leg, 0.0, 0.0);
        p.r(LR, -a * leg, 0.0, 0.0);
        p.r(AL, -a * arm, 0.0, 0.0);
        p.r(AR, a * arm, 0.0, 0.0);
        p.m(ROOT, 0.0, q.cos().abs() * bob * wa, 0.0);
    };
    match k {
        // 赤鬼:拖著棒子、左右搖著走;一下由上往下敲,一下橫著掃
        0 => {
            walk(&mut p, 0.65, 0.35, 0.05);
            let side = q.sin() * wa;
            p.r(TORSO, 0.05 + 0.03 * sn(1.8), 0.14 * side, 0.1 * side);
            p.r(HEAD, 0.0, -0.1 * side + 0.12 * sn(0.7), -0.08 * side);
            p.r(AR, -0.22, 0.0, 0.08);
            p.r(AL, 0.0, 0.0, -0.12);
            if odd {
                p.r(TORSO, 0.0, 0.9 * w - 0.95 * s, 0.0);
                p.r(AR, -0.3 * w - 1.35 * s, 0.0, 1.3 * w + 0.3 * s);
                p.r(HEAD, 0.0, -0.6 * w + 0.5 * s, 0.0);
            } else {
                p.r(TORSO, -0.3 * w + 0.6 * s, -0.15 * w, 0.0);
                p.r(AR, -2.6 * w - 0.55 * s, 0.0, 0.15 * w);
                p.r(HEAD, 0.2 * w - 0.3 * s, 0.0, 0.0);
                p.r(LR, 0.3 * w, 0.0, 0.0);
            }
            p.r(AL, -0.5 * w + 0.5 * s, 0.0, -0.3 * w);
            p.r(LL, -0.45 * s, 0.0, 0.0);
            p.m(ROOT, 0.0, -0.02 * s, -0.05 * w + 0.14 * s);
        }
        // 稻草弓手:稻草人那樣硬邦邦地晃;側身、舉弓、拉滿,放箭的手彈開
        1 => {
            walk(&mut p, 0.5, 0.12, 0.03);
            p.r(TORSO, 0.0, 0.0, 0.16 * q.sin() * wa + 0.04 * sn(1.3));
            p.r(HEAD, 0.1, 0.15 * sn(0.6), -0.2 * (q - 0.7).sin() * wa - 0.05 * (t * 1.3 - 0.7).sin());
            let d = (w + s).min(1.0);
            p.r(TORSO, 0.0, 0.55 * d, 0.0);
            p.r(HEAD, -0.05 * d, -0.55 * d, 0.0);
            p.r(AL, -1.5 * d, -0.5 * d, 0.0);
            p.r(X1, 1.5 * d + 0.12 * s * sn(60.0), 0.0, 0.0);
            p.m(X1, 0.08 * d, -0.24 * d, -0.06 * d);
            p.r(AR, -1.45 * w - 0.5 * s, -0.45 * w, 0.25 * w + 1.1 * s);
            p.m(AR, 0.0, 0.0, -0.16 * w);
            p.r(TORSO, -0.1 * s, 0.0, 0.0);
        }
        // 幽靈:飄著、裙襬拖在後面、頭突然歪一邊;雙手舉高撲過來,或轉一圈甩過去
        2 => {
            p.m(ROOT, 0.0, 0.05 + 0.07 * sn(1.7), 0.0);
            p.r(ROOT, 0.12 * wa, 0.0, 0.05 * sn(1.1));
            p.r(X2, 0.4 * wa + 0.08 * sn(2.1), 0.0, 0.14 * (t * 1.7 - 1.0).sin());
            p.r(HEAD, 0.08, 0.0, 0.55 * sn(0.7).powi(5));
            p.arms(0.12 * sn(1.4), 0.0, 0.0);
            p.r(TL, 0.0, t * 1.1, 0.0);
            p.r(TR, 0.0, t * 1.5, 0.0);
            p.m(ROOT, 0.0, 0.18 * w, -0.1 * w + 0.4 * s);
            p.r(TORSO, -0.35 * w + 0.6 * s, 0.0, 0.0);
            p.arms(-1.3 * w - 0.5 * s, 0.25 * s, 0.3 * w);
            p.r(X2, 0.9 * s, 0.0, 0.0);
            p.r(HEAD, -0.35 * s, 0.0, 0.0);
            if odd {
                p.r(ROOT, 0.0, whirl(st.x, 0.45), 0.0);
            }
        }
        // 石燈籠守衛:像搬很重的石頭一樣左右挪;雙手高舉砸下,或一拳推出去,燈蓋會跳一下
        3 => {
            walk(&mut p, 0.4, 0.15, 0.0);
            // 每一步踩下去停一下
            let step = q.sin().signum() * q.sin().abs().sqrt() * wa;
            p.r(ROOT, 0.0, 0.2 * step, 0.09 * step);
            p.m(HEAD, 0.0, 0.05 * wa * q.cos().abs().powi(6), 0.0);
            p.r(HEAD, 0.0, 0.0, -0.05 * step);
            if odd {
                p.r(TORSO, 0.0, 0.6 * w - 0.75 * s, 0.0);
                p.r(AR, 0.5 * w - 1.55 * s, 0.0, 0.2 * w);
                p.m(ROOT, 0.0, 0.0, 0.16 * s);
            } else {
                p.arms(-2.8 * w - 0.75 * s, 0.0, 0.1 * w);
                p.r(TORSO, -0.18 * w + 0.42 * s, 0.0, 0.0);
            }
            p.m(HEAD, 0.0, 0.05 * w + 0.16 * hit(st.x, 0.12, 0.13, 0.4), 0.0);
        }
        // 唐傘小僧、大唐傘:一隻腳跳,跳起來傘收、落地傘張開;舌頭甩人,或張開傘轉一圈
        4 | 9 => {
            let boss = k == 9;
            let h = (q * 0.5).sin().abs();
            let (fly, land) = (h * wa, (1.0 - h).powi(4) * wa);
            p.m(ROOT, 0.0, (if boss { 0.2 } else { 0.3 }) * fly, 0.0);
            p.r(ROOT, 0.12 * wa, 0.0, 0.07 * sn(1.6) * (1.0 - wa));
            p.fat(TORSO, 0.02 * sn(2.4) - 0.2 * fly + 0.16 * land, 0.1 * fly - 0.12 * land);
            p.r(X1, 0.2 * sn(3.1) - 0.5 * fly, 0.25 * sn(1.9), 0.0);
            p.r(AL, 0.0, 0.0, -0.2 * sn(2.0) - 0.7 * fly);
            p.r(AR, 0.0, 0.0, 0.2 * sn(2.0) + 0.7 * fly);
            // 出手
            p.r(ROOT, -0.28 * w, 0.0, 0.0);
            p.fat(TORSO, -0.32 * w, 0.1 * w);
            p.r(X1, -0.5 * w, 0.0, 0.0);
            p.fat(TORSO, 0.3 * s, -0.08 * s);
            if odd {
                p.r(ROOT, 0.1 * s, whirl(st.x, 0.5), 0.0);
                p.r(X1, -1.0 * s, 0.0, 0.0);
            } else {
                p.r(ROOT, 0.6 * s, 0.0, 0.0);
                p.r(X1, -1.5 * s, 0.0, 0.0);
                p.m(X1, 0.0, 0.0, 0.12 * s);
            }
            // 砸地:收起傘蹲低 → 像火箭衝上去 → 張開傘轉著掉下來 → 整把攤平
            let b = on(sk1, st.bw);
            p.fat(TORSO, -0.4 * b, -0.12 * b);
            p.m(ROOT, 0.012 * b * sn(55.0), 0.0, 0.0);
            p.fat(TORSO, -0.42 * up + 0.4 * down, 0.22 * up - 0.1 * down);
            p.r(ROOT, 0.0, t * 14.0 * down, 0.0);
            p.r(X1, 0.7 * up - 0.9 * down, 0.0, 0.0);
            p.r(AL, 0.0, 0.0, 0.9 * up - 1.0 * down);
            p.r(AR, 0.0, 0.0, -0.9 * up + 1.0 * down);
            let cs = on(sk1, c);
            p.fat(TORSO, 0.45 * cs, -0.34 * cs);
            // 叫手下:越轉越快,最後往後仰、舌頭伸長
            let b = on(sk2, st.bw);
            p.r(ROOT, 0.0, b * b * TAU * 2.0, 0.0);
            p.fat(TORSO, 0.2 * b, 0.0);
            let cs = on(sk2, c);
            p.r(ROOT, -0.35 * cs, 0.0, 0.12 * cs * sn(24.0));
            p.r(X1, -0.9 * cs, 0.0, 0.0);
            p.r(ROOT, 0.0, 0.0, 0.1 * st.roar * sn(30.0));
            p.fat(TORSO, 0.4 * st.roar, 0.1 * st.roar);
            p.r(X1, -1.2 * st.roar, 0.0, 0.0);
        }
        // 天狗、大天狗:挺著胸走,翅膀收在背後;出手時翅膀張開
        5 | 10 => {
            let boss = k == 10;
            walk(&mut p, 0.5, if boss { 0.12 } else { 0.25 }, 0.03);
            p.r(TORSO, -0.05, 0.07 * q.sin() * wa, 0.0);
            p.r(HEAD, 0.05 + 0.03 * sn(1.5), 0.16 * sn(0.8), 0.0);
            let flap = sn(20.0);
            let open = (w + s + on(sk2, st.bw + c) + up + down + st.roar).min(1.0);
            let wing = -0.55 * (1.0 - open) + 0.06 * sn(2.2) + 0.12 * wa * (q * 2.0).sin();
            let lift = 0.25 * open + 0.6 * flap * (up + 0.5 * down) + 0.12 * open * sn(9.0);
            p.r(TL, 0.0, wing, -lift);
            p.r(TR, 0.0, -wing, lift);
            // 錫杖(大天狗)不管手怎麼動都先保持直立,`tip` 是往前倒多少
            let mut tip = 0.0;
            if boss {
                p.r(AR, -0.3 + 0.16 * q.sin() * wa, 0.0, 0.12);
                p.r(AL, 0.0, 0.0, -0.1);
            }
            if odd {
                // 由上往下
                p.r(AR, -2.4 * w - 0.9 * s, 0.0, 0.2 * w);
                p.r(TORSO, -0.2 * w + 0.35 * s, 0.0, 0.0);
                tip += -0.5 * w + 1.5 * s;
            } else {
                // 橫著一搧(大天狗用錫杖往前刺)
                p.r(TORSO, 0.05 * s, 0.65 * w - 0.7 * s, 0.0);
                p.r(AR, -0.9 * w - 1.45 * s, 0.7 * w - if boss { -0.5 } else { 0.7 } * s, 0.5 * w);
                p.r(HEAD, 0.0, -0.5 * w + 0.5 * s, 0.0);
                tip += 0.6 * w + 1.35 * s;
            }
            p.r(AL, 0.3 * w - 0.2 * s, 0.0, -0.4 * w - 0.5 * s);
            p.r(LL, -0.4 * s, 0.0, 0.0);
            p.m(ROOT, 0.0, 0.0, 0.12 * s);
            if boss {
                // 叫手下:舉起錫杖飄起來,往地上一敲
                let b = on(sk2, st.bw);
                p.m(ROOT, 0.0, 0.22 * b, 0.0);
                p.r(AR, -2.3 * b, 0.0, 0.2 * b);
                p.r(AL, -0.3 * b, 0.0, -1.0 * b);
                p.r(TORSO, -0.18 * b, 0.0, 0.0);
                p.r(HEAD, -0.2 * b, 0.0, 0.0);
                p.r(LL, 0.35 * b, 0.0, 0.0);
                p.r(LR, 0.15 * b, 0.0, 0.0);
                let cs = on(sk2, c);
                p.r(AR, -0.55 * cs, 0.0, 0.0);
                p.m(X1, 0.0, -0.06 * cs, 0.04 * cs);
                p.r(TORSO, 0.24 * cs, 0.0, 0.0);
                p.r(AL, -0.2 * cs, 0.0, -0.9 * cs);
                // 跳起來砸地:蹲、拍翅膀衝上去、錫杖朝下刺下來
                let b = on(sk1, st.bw);
                p.m(ROOT, 0.0, -0.05 * b, 0.0);
                p.r(TORSO, 0.45 * b, 0.0, 0.0);
                p.arms(0.6 * b, 0.0, 0.3 * b);
                p.r(LL, -0.5 * (b + down) + 0.5 * up, 0.0, 0.0);
                p.r(LR, 0.4 * (b + down) + 0.7 * up, 0.0, 0.0);
                p.r(AR, -2.6 * up - 1.9 * down, 0.0, 0.0);
                p.r(TORSO, -0.1 * up + 0.4 * down, 0.0, 0.0);
                tip += 2.6 * down;
                let cs = on(sk1, c);
                p.r(TORSO, 0.5 * cs, 0.0, 0.0);
                p.r(AR, -0.8 * cs, 0.0, 0.0);
                p.r(LL, -0.6 * cs, 0.0, 0.0);
                p.r(LR, 0.5 * cs, 0.0, 0.0);
                p.m(ROOT, 0.0, -0.06 * cs, 0.0);
                p.r(TORSO, -0.2 * st.roar, 0.0, 0.0);
                p.arms(-0.5 * st.roar, 0.0, 1.3 * st.roar);
                p.r(HEAD, -0.35 * st.roar, 0.08 * st.roar * sn(28.0), 0.0);
                // 上身和手臂往前了多少,錫杖就往回轉多少
                let lean = p.a[ROOT].x + p.a[TORSO].x + p.a[AR].x;
                p.r(X1, tip - lean, 0.0, -p.a[AR].z);
            }
        }
        // 砂婆:駝背小碎步;一手往前撒沙,或兩手一起潑
        6 => {
            walk(&mut p, 0.55, 0.25, 0.03);
            p.r(TORSO, 0.1 + 0.03 * sn(2.0), 0.0, 0.05 * q.sin() * wa);
            p.r(HEAD, 0.06 * (q * 2.0).sin() * wa, 0.3 * sn(1.1), 0.0);
            p.r(AR, -0.35 + 0.05 * sn(3.0), 0.0, 0.0);
            p.r(AL, -0.2, 0.0, 0.0);
            if odd {
                p.arms(-2.1 * w - 1.0 * s, 0.3 * w, 0.4 * s);
                p.r(TORSO, -0.35 * w + 0.35 * s, 0.0, 0.0);
            } else {
                p.r(TORSO, 0.1 * s, 0.75 * w - 0.7 * s, 0.0);
                p.r(AR, 1.0 * w - 1.6 * s, 0.0, 0.5 * w + 0.2 * s);
                p.r(AL, -0.7 * w + 0.5 * s, 0.0, 0.0);
            }
            p.r(HEAD, -0.15 * w + 0.1 * s, if odd { 0.0 } else { -0.6 * w + 0.5 * s }, 0.0);
            p.m(ROOT, 0.0, 0.0, 0.08 * s);
        }
        // 火車:貓走路,斜對角的腳一起;壓低身體往前撲,或站起來一爪
        7 => {
            let a = q.sin() * wa * 0.6;
            for (b, v) in [(AL, a), (LR, a), (AR, -a), (LL, -a)] {
                p.r(b, v, 0.0, 0.0);
            }
            p.r(TORSO, 0.05 * (q * 2.0).sin() * wa, 0.05 * q.sin() * wa, 0.0);
            p.r(HEAD, -0.05 * (q * 2.0).sin() * wa + 0.04 * sn(1.3), 0.2 * sn(0.7), 0.1 * sn(0.45));
            p.r(TL, 0.14 * sn(2.6), 0.3 * sn(1.7), 0.0);
            p.r(TR, 0.14 * (t * 2.6 + 1.3).sin(), 0.3 * (t * 1.7 + 1.0).sin(), 0.0);
            p.m(ROOT, 0.0, -0.05 * w, -0.14 * w);
            p.r(TORSO, 0.16 * w, 0.0, 0.0);
            p.r(HEAD, -0.2 * w, 0.0, 0.0);
            for b in [TL, TR] {
                p.r(b, 0.5 * w - 0.3 * s, 0.0, 0.0);
            }
            p.r(AL, -0.3 * w, 0.0, 0.0);
            p.r(AR, -0.3 * w, 0.0, 0.0);
            p.r(TORSO, -0.42 * s, 0.0, 0.0);
            p.r(HEAD, 0.3 * s, 0.0, 0.0);
            if odd {
                p.r(AR, -1.7 * s, 0.0, 0.4 * s);
                p.r(TORSO, 0.0, -0.35 * s, 0.0);
                p.r(AL, -0.4 * s, 0.0, 0.0);
            } else {
                p.m(ROOT, 0.0, 0.2 * hit(st.x, 0.12, 0.13, 0.4), 0.4 * s);
                p.arms(-1.2 * s, 0.0, 0.0);
                p.r(LL, 0.7 * s, 0.0, 0.0);
                p.r(LR, 0.7 * s, 0.0, 0.0);
            }
        }
        // 雪入道:胖胖的左右搖;張開雙手抱過來,或用肚子撞
        8 => {
            walk(&mut p, 0.45, 0.2, 0.02);
            let side = q.sin() * wa;
            p.r(ROOT, 0.0, 0.1 * side, 0.15 * side);
            p.r(HEAD, 0.0, 0.0, -0.12 * side + 0.05 * sn(1.0));
            p.arms(0.0, 0.0, 0.22 + 0.05 * sn(1.7));
            p.s[TORSO].z += 0.03 * sn(1.7);
            if odd {
                p.r(TORSO, 0.2 * w - 0.4 * s, 0.0, 0.0);
                p.arms(0.3 * w + 0.5 * s, 0.0, 0.3 * w + 0.7 * s);
                p.m(ROOT, 0.0, 0.0, -0.14 * w + 0.34 * s);
                p.s[TORSO].z += 0.14 * s;
            } else {
                p.arms(-0.4 * w - 1.5 * s, 0.6 * s, 1.2 * w - 0.2 * s);
                p.r(TORSO, -0.2 * w + 0.3 * s, 0.0, 0.0);
                p.m(ROOT, 0.0, 0.0, 0.1 * s);
            }
        }
        // 土蜘蛛:八隻腳四隻四隻輪流走;舉起前腳嚇人再撲咬
        11 => {
            let front = |j: usize| if j < 2 { 1.0 } else if j < 4 { 0.45 } else { 0.0 };
            let b3 = on(sk3, st.bw);
            let c3 = on(sk3, c);
            let b2 = on(sk2, st.bw);
            for j in 0..8 {
                let left = if j % 2 == 0 { 1.0 } else { -1.0 };
                let g = q + if (j / 2 + j % 2) % 2 == 0 { 0.0 } else { PI };
                let mut lift = g.cos().max(0.0) * 0.32 * wa + 0.03 * (t * 1.7 + j as f32 * 2.3).sin().max(0.0);
                lift += front(j) * (0.95 * w + 0.7 * b3 + 1.0 * st.roar) + 0.25 * (t * 26.0 + j as f32 * 1.9).sin().max(0.0) * b2;
                lift += on(sk2, c) * 0.8 * front(j);
                let reach = front(j) * (0.5 * w + 0.75 * s) + 0.3 * g.sin() * wa;
                p.r(LEG + j, 0.0, reach * left, -lift * left);
            }
            p.m(TORSO, 0.0, 0.03 * (q * 2.0).sin() * wa + 0.02 * sn(1.4), 0.0);
            p.r(TORSO, 0.0, 0.0, 0.04 * q.sin() * wa);
            p.r(X1, 0.06 * sn(1.4), 0.08 * q.sin() * wa, 0.0);
            p.r(HEAD, 0.0, 0.14 * sn(0.8), 0.0);
            p.r(TORSO, -0.32 * w + 0.28 * s, 0.0, 0.0);
            p.r(HEAD, 0.2 * w - 0.45 * s, 0.0, 0.0);
            p.m(ROOT, 0.0, 0.0, -0.12 * w + 0.36 * s);
            // 吐絲:肚子翹過頭頂往前甩;叫手下:八隻腳敲地
            p.r(X1, 1.0 * b3 + 1.35 * c3, 0.0, 0.05 * b3 * sn(40.0));
            p.r(TORSO, 0.16 * b3 + 0.2 * c3, 0.0, 0.0);
            p.m(ROOT, 0.0, 0.0, -0.16 * c3);
            p.r(TORSO, -0.35 * on(sk2, c) - 0.4 * st.roar, 0.0, 0.0);
            p.r(X1, 0.12 * b2 * sn(30.0) - 0.3 * st.roar, 0.0, 0.0);
            p.r(HEAD, 0.0, 0.1 * st.roar * sn(30.0), 0.0);
        }
        // 輪入道:輪子滾、臉不轉;往後縮再撞上來。出招時輪子越轉越快
        12 => {
            let b = st.bw;
            p.r(TORSO, 0.0, 0.0, -(q * 1.1 + t * 0.7) - b * b * 14.0 - whirl(st.x, 0.5) - whirl(st.c, CAST) - (up + down + st.roar) * t * 16.0);
            p.r(HEAD, 0.0, 0.12 * sn(0.9), 0.07 * sn(1.3));
            p.m(HEAD, 0.0, 0.015 * sn(2.0), 0.0);
            p.r(ROOT, 0.1 * wa, 0.0, 0.07 * (q * 0.5).sin() * wa);
            p.r(ROOT, -0.3 * w + 0.4 * s, if odd { 0.5 * w - 0.5 * s } else { 0.0 }, 0.0);
            p.m(ROOT, 0.0, 0.1 * s, -0.16 * w + 0.36 * s);
            let b3 = on(sk3, b);
            let c3 = on(sk3, c);
            p.r(ROOT, -0.3 * b3 + 0.32 * c3, 0.0, 0.0);
            p.m(ROOT, 0.015 * b3 * sn(50.0), 0.0, 0.0);
            let puff = 0.22 * s - 0.12 * b3 + 0.34 * c3 + 0.3 * st.roar;
            p.s[HEAD] += Vec3::splat(puff);
            let b1 = on(sk1, b);
            let c1 = on(sk1, c);
            p.fat(TORSO, 0.1 * b1 + 0.12 * c1, -0.16 * b1 - 0.2 * c1);
            p.r(ROOT, 0.5 * down, 0.0, 0.25 * c1 * (st.c * 26.0).sin());
        }
        // 雪女:浮著,長袖子和裙襬慢慢飄;左右手輪流揮袖
        13 => {
            p.m(ROOT, 0.0, 0.06 + 0.05 * sn(1.3), 0.0);
            p.r(ROOT, 0.08 * wa, 0.0, 0.03 * sn(0.9));
            p.r(X2, 0.26 * wa + 0.04 * sn(1.6), 0.0, 0.05 * (t * 1.3 - 1.0).sin());
            p.r(HEAD, 0.04, 0.1 * sn(0.6), 0.1 * sn(0.8));
            p.arms(-0.12 + 0.08 * sn(1.1), 0.0, 0.14 + 0.07 * sn(0.9));
            p.r(TL, 0.0, t * 1.0, 0.0);
            p.r(TR, 0.0, t * 1.4, 0.0);
            let (arm, sg) = if odd { (AL, -1.0) } else { (AR, 1.0) };
            p.r(arm, -2.1 * w - 1.1 * s, -0.4 * sg * s, 0.5 * sg * w);
            p.r(TORSO, 0.1 * s, sg * (0.4 * w - 0.55 * s), 0.0);
            p.r(HEAD, 0.0, sg * (-0.3 * w + 0.4 * s), 0.0);
            // 砸地:雙手往兩邊舉高飄起來,裙襬張開落下
            let b = on(sk1, st.bw);
            p.m(ROOT, 0.0, 0.2 * b, 0.0);
            p.arms(-0.2 * b, 0.0, 1.9 * (b + up).min(1.0) + 1.0 * down);
            p.r(HEAD, -0.25 * (b + up).min(1.0) + 0.3 * down, 0.0, 0.0);
            p.r(X2, 0.3 * up, 0.0, 0.0);
            p.fat(X2, 0.25 * down, 0.05 * up);
            let cs = on(sk1, c);
            p.fat(X2, 0.4 * cs, -0.2 * cs);
            p.m(ROOT, 0.0, -0.1 * cs, 0.0);
            p.arms(0.0, 0.0, 1.2 * cs);
            p.r(TORSO, 0.2 * cs, 0.0, 0.0);
            // 冰柱:雙手收到一邊,往前一攤
            let b = on(sk3, st.bw);
            p.r(TORSO, 0.0, 0.6 * b, 0.0);
            p.arms(-1.2 * b, 0.35 * b, 0.0);
            let cs = on(sk3, c);
            p.r(TORSO, 0.1 * cs, -0.2 * cs, 0.0);
            p.arms(-1.5 * cs, -0.55 * cs, 0.0);
            p.arms(-0.4 * st.roar, 0.0, 1.8 * st.roar);
            p.r(TORSO, -0.25 * st.roar, 0.0, 0.0);
            p.r(HEAD, -0.35 * st.roar, 0.1 * st.roar * sn(26.0), 0.0);
            p.fat(X2, 0.2 * st.roar, 0.0);
        }
        // 骨武者:壓低走,下巴喀喀響;一刀直劈、一刀橫砍
        14 => {
            walk(&mut p, 0.65, 0.25, 0.04);
            p.r(TORSO, 0.1, 0.08 * q.sin() * wa, 0.0);
            p.r(HEAD, 0.05 * (q * 2.0).sin() * wa, 0.14 * sn(0.9), 0.07 * sn(2.3) * sn(0.5));
            let chat = (sn(0.8) > 0.35) as u8 as f32 * (1.0 - s);
            p.r(X1, 0.16 * chat * sn(24.0).abs() + 0.35 * s + 0.2 * w, 0.0, 0.0);
            p.r(AR, -0.25, 0.0, 0.05);
            if odd {
                p.r(TORSO, 0.05 * s, 0.95 * w - 1.0 * s, 0.0);
                p.r(AR, 0.0, 0.0, 1.3 * w + 1.1 * s);
                p.r(HEAD, 0.0, -0.7 * w + 0.7 * s, 0.0);
                p.r(AL, 0.3 * w + 0.5 * s, 0.0, -0.3 * w);
            } else {
                p.r(AR, -2.3 * w - 0.35 * s, -0.1 * w, 0.0);
                p.r(AL, -2.2 * w - 0.7 * s, 0.45 * w + 0.4 * s, 0.0);
                p.r(TORSO, -0.18 * w + 0.45 * s, 0.0, 0.0);
            }
            p.r(LL, 0.2 * w - 0.5 * s, 0.0, 0.0);
            p.r(LR, 0.3 * s, 0.0, 0.0);
            p.m(ROOT, 0.0, -0.02 * s, 0.16 * s);
        }
        // 鬼火:火苗一直跳、小火繞著轉;縮起來再噴出去
        15 => {
            p.m(ROOT, 0.0, 0.08 * sn(2.0), 0.0);
            p.r(ROOT, 0.1 * wa, 0.0, 0.08 * sn(1.3));
            let big = -0.26 * w + 0.36 * s;
            let (fw, fh) = (0.04 * sn(11.0) + 0.02 * sn(17.0), 0.06 * sn(13.0) + 0.03 * sn(7.0));
            p.fat(TORSO, big + fw, big + fh);
            p.fat(HEAD, big, big);
            p.fat(X1, big + fw, big + 2.0 * fh);
            p.r(X1, -0.5 * wa - 0.3 * s, 0.0, 0.16 * sn(5.0));
            p.m(X1, 0.0, 0.3 * big, 0.0);
            p.r(TL, 0.0, t * 1.6 + 5.0 * w, 0.0);
            p.r(TR, 0.0, t * 2.1 + 5.0 * w, 0.0);
            p.r(X2, 0.0, -t * 1.8 - 5.0 * w, 0.0);
            p.m(ROOT, 0.02 * w * sn(45.0), 0.0, -0.08 * w - 0.12 * s);
        }
        // 黃泉醜女:趴低用爪子帶著跑,頭會突然抽一下;人立起來雙爪抓下,或單手掃
        16 => {
            walk(&mut p, 0.8, 0.75, 0.05);
            p.r(TORSO, 0.28 + 0.3 * wa, 0.1 * q.sin() * wa, 0.0);
            let jerk = ((sn(0.9) > 0.86) as u8 as f32) * sn(33.0);
            p.r(HEAD, -0.22 - 0.24 * wa, 0.12 * sn(1.1), 0.3 * jerk);
            p.arms(-0.45 - 0.3 * wa, 0.0, 0.12);
            p.r(FL, -0.25 - 0.3 * (q.cos() * wa).max(0.0), 0.0, 0.0);
            p.r(FR, -0.25 - 0.3 * (-q.cos() * wa).max(0.0), 0.0, 0.0);
            p.r(TORSO, -0.6 * w + 0.25 * s, 0.0, 0.0);
            p.r(HEAD, 0.35 * w - 0.2 * s, 0.0, 0.0);
            if odd {
                p.r(TORSO, 0.0, 0.7 * w - 0.8 * s, 0.0);
                p.r(AR, -0.9 * w - 0.9 * s, -0.5 * s, 1.2 * w);
                p.r(FR, -0.7 * w + 0.2 * s, 0.0, 0.0);
            } else {
                p.arms(-2.0 * w - 0.5 * s, 0.4 * s, 0.4 * w);
                p.r(FL, -0.6 * w + 0.25 * s, 0.0, 0.0);
                p.r(FR, -0.6 * w + 0.25 * s, 0.0, 0.0);
            }
            p.m(ROOT, 0.0, 0.0, 0.18 * s);
        }
        // 餓者髑髏:兩隻大手撐著地往前爬;一手一手掃過來,骨刺那招雙拳搥地
        // 沒有臉的人、折翼的人:腳不動,整個人搖著往前滑,頭慢慢歪一邊;雙手舉起來抓下去,或轉身甩袖子。斷掉的翅膀一抖一抖
        19 | 20 => {
            let a = q.sin() * wa;
            p.r(ROOT, 0.1 * wa, 0.0, 0.1 * a + 0.03 * sn(0.9));
            p.m(ROOT, 0.0, 0.05 * q.cos().abs() * wa, 0.0);
            p.r(HEAD, 0.14 + 0.05 * sn(0.7), 0.1 * sn(0.5), 0.3 * sn(0.45).powi(3) - 0.12 * a);
            p.arms(-0.15 * wa + 0.05 * sn(1.1), 0.0, 0.06);
            p.r(TL, 0.0, 0.25 * sn(9.0) * sn(0.8).powi(8), 0.15);
            p.r(TR, 0.0, -0.25 * sn(9.0) * sn(0.8).powi(8), -0.15);
            if odd {
                p.r(ROOT, 0.0, 1.1 * w - 1.2 * s, 0.0);
                p.arms(-0.4 * w - 0.7 * s, 0.0, 1.3 * w + 1.2 * s);
            } else {
                p.arms(-2.7 * w - 1.1 * s, 0.2 * s, 0.35 * w);
                p.r(ROOT, -0.25 * w + 0.4 * s, 0.0, 0.0);
            }
            p.r(HEAD, -0.3 * w + 0.3 * s, 0.0, 0.0);
            p.m(ROOT, 0.0, 0.1 * w, -0.05 * w + 0.25 * s);
            // 出招、在空中、怒吼:張開手、張開翅膀
            let bw = st.bw;
            let open = bw.max(st.roar).max(up).max(down);
            p.arms(-0.6 * open, 0.0, 1.3 * open);
            p.r(TL, 0.0, -0.9 * open, 0.5 * open);
            p.r(TR, 0.0, 0.9 * open, -0.5 * open);
            p.r(HEAD, -0.45 * open, 0.0, 0.0);
            p.m(ROOT, 0.0, 0.25 * bw, 0.0);
            p.r(ROOT, 0.5 * down + 0.3 * c, on(sk1 || sk3, 1.2 * c), 0.0);
        }
        17 => {
            let a = q.sin() * wa;
            p.r(TORSO, 0.05 * sn(0.9) + 0.08 * wa, 0.14 * a, 0.09 * a);
            p.r(HEAD, 0.05 * sn(1.1), 0.16 * sn(0.6) - 0.1 * a, 0.07 * sn(0.75));
            p.r(X1, 0.05 + 0.05 * sn(1.1), 0.0, 0.0);
            p.r(AL, 0.5 * a - 0.45 * (q.cos() * wa).max(0.0), 0.0, 0.0);
            p.r(AR, -0.5 * a - 0.45 * (-q.cos() * wa).max(0.0), 0.0, 0.0);
            p.r(FL, -0.35 * (q.cos() * wa).max(0.0), 0.0, 0.0);
            p.r(FR, -0.35 * (-q.cos() * wa).max(0.0), 0.0, 0.0);
            p.fat(X2, 0.08 * sn(7.0), 0.12 * sn(9.0));
            let (arm, fore, sg) = if odd { (AL, FL, -1.0) } else { (AR, FR, 1.0) };
            p.r(arm, -1.5 * w - 1.35 * s, sg * (0.3 * w - 0.45 * s), sg * 0.7 * w);
            p.r(fore, -0.5 * w + 0.1 * s, 0.0, 0.0);
            p.r(TORSO, 0.2 * s, sg * (0.4 * w - 0.45 * s), 0.0);
            p.r(HEAD, 0.0, sg * (-0.3 * w + 0.3 * s), 0.0);
            p.r(X1, 0.25 * w + 0.3 * s, 0.0, 0.0);
            let b = on(sk4, st.bw);
            p.arms(-2.5 * b, 0.0, 0.25 * b);
            p.r(FL, -0.6 * b, 0.0, 0.0);
            p.r(FR, -0.6 * b, 0.0, 0.0);
            p.r(TORSO, -0.2 * b, 0.0, 0.0);
            p.r(X1, 0.45 * b, 0.0, 0.0);
            let cs = on(sk4, c);
            p.r(TORSO, 0.34 * cs, 0.0, 0.0);
            p.arms(-0.7 * cs, 0.0, 0.1 * cs);
            p.r(HEAD, -0.3 * cs, 0.0, 0.0);
            // 叫手下:仰頭,下巴一開一合地笑
            let b = on(sk2, st.bw + c).min(1.0);
            p.r(HEAD, -0.5 * b, 0.0, 0.1 * b * sn(12.0));
            p.r(TORSO, -0.12 * b, 0.0, 0.0);
            p.r(X1, 0.3 * b + 0.28 * b * sn(22.0), 0.0, 0.0);
            p.arms(-0.7 * b, 0.0, 0.6 * b);
            p.arms(-0.9 * st.roar, 0.0, 1.1 * st.roar);
            p.r(TORSO, -0.25 * st.roar, 0.0, 0.0);
            p.r(HEAD, -0.35 * st.roar, 0.08 * st.roar * sn(30.0), 0.0);
            p.r(X1, 0.75 * st.roar, 0.0, 0.0);
        }
        _ => {}
    }
    // 發怒:喘得很用力,身體一直抖
    if st.rage {
        p.r(TORSO, 0.05 * sn(8.0), 0.0, 0.02 * sn(31.0));
        p.r(HEAD, 0.04 * sn(8.0), 0.04 * sn(27.0), 0.0);
    }
    // 挨打:上身往後仰、扭一下,頭晚一點跟上
    let (hk, sg) = (st.hk, if st.n % 2 == 0 { 1.0 } else { -1.0 });
    if matches!(k, 4 | 7 | 9 | 11 | 12 | 15) {
        p.r(ROOT, -0.22 * hk, 0.0, 0.1 * sg * hk);
    } else {
        p.r(TORSO, -0.32 * hk, 0.28 * sg * hk, 0.0);
        p.r(HEAD, 0.25 * hk, 0.0, 0.15 * sg * hk);
        p.arms(-0.25 * hk, 0.0, 0.35 * hk);
    }
    p
}

/// 打倒之後怎麼不見:往後倒、一塊一塊散掉、往上飄散、傘收起來轉著倒、翻過來縮腳、像硬幣一樣轉著躺平
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fall {
    Back,
    Break,
    Fade,
    Fold,
    Curl,
    Coin,
}
pub fn fall(k: usize) -> Fall {
    match k {
        3 | 14 | 17 => Fall::Break,
        2 | 13 | 15 => Fall::Fade,
        4 | 9 => Fall::Fold,
        11 => Fall::Curl,
        12 => Fall::Coin,
        _ => Fall::Back,
    }
}
/// 倒下演幾秒(Boss 久一點)
pub fn fall_time(k: usize) -> f32 {
    if KINDS[k].boss.is_some() { 2.0 } else { 1.2 }
}

/// 倒下的第 t 秒:整隻的(角度、移動、縮放),疊在打倒那一刻的樣子上;移動是模型座標(乘過大小)
pub fn fall_root(k: usize, t: f32, side: f32) -> (Vec3, Vec3, Vec3) {
    let end = fall_time(k);
    let u = t / end;
    // 最後一段:沉下去、縮小
    let sink = ease((u - 0.62) / 0.38);
    let gone = Vec3::splat(1.0 - 0.75 * sink);
    let low = Vec3::NEG_Y * 0.35 * sink;
    match fall(k) {
        Fall::Back => {
            // 先跪一下再倒
            let kn = ease(u / 0.18);
            let k2 = ease((u - 0.14) / 0.26);
            let bounce = 0.05 * hit(u - 0.4, 0.05, 0.06, 0.16);
            (Vec3::new(-PI * 0.5 * k2 + bounce, 0.35 * side * k2, 0.12 * side * kn), low + Vec3::new(0.0, 0.1 * k2 - 0.06 * kn, 0.0), gone)
        }
        Fall::Break => (Vec3::ZERO, low * 0.6, Vec3::ONE.lerp(Vec3::splat(0.6), sink)),
        Fall::Fade => {
            let f = ease(u);
            (Vec3::new(-0.2 * f, 2.5 * side * f, 0.0), Vec3::Y * 0.7 * f, Vec3::new(1.0 - 0.9 * f, (1.0 + 0.25 * f) * (1.0 - 0.95 * ease((u - 0.55) / 0.45)), 1.0 - 0.9 * f))
        }
        Fall::Fold => {
            let f = ease((u - 0.25) / 0.3);
            (Vec3::new(0.0, (1.0 - (1.0 - u).powi(2)) * 9.0 * side, PI * 0.5 * side * f), low + Vec3::Y * 0.2 * f, gone)
        }
        Fall::Curl => {
            let f = ease(u / 0.35);
            let h = KINDS[k].h();
            (Vec3::new(0.0, 0.3 * side, PI * side * f), low + Vec3::Y * (h * 0.85 * f + 0.4 * (PI * f).sin()), gone)
        }
        Fall::Coin => {
            // 越轉越快、越躺越平
            let f = (u / 0.6).min(1.0);
            let spin = f * f * 16.0 * side;
            (Vec3::new(-PI * 0.5 * f * f, spin, 0.0), low + Vec3::Y * 0.1 * f, gone)
        }
    }
}
/// 倒下的第 t 秒:第 b 塊骨頭再怎麼動(轉軸、角度、移動、縮放)
pub fn fall_part(k: usize, b: usize, t: f32) -> (Vec3, Vec3, Vec3, Vec3) {
    let c = rig(k).piv[b];
    let u = t / fall_time(k);
    let none = (c, Vec3::ZERO, Vec3::ZERO, Vec3::ONE);
    match fall(k) {
        Fall::Break => {
            // 每塊往外彈、掉到地上、滾一下(高的先飛遠一點)
            let r = |s: f32| ((b as f32 * 12.9898 + k as f32 * 4.1 + s).sin() * 43_758.547).rem_euclid(1.0) * 2.0 - 1.0;
            let wait = 0.05 + 0.1 * (r(9.0) * 0.5 + 0.5);
            let v = (t - wait).max(0.0);
            let out = Vec3::new(c.x * 1.4 + 0.5 * r(1.0), 0.0, c.z * 1.4 + 0.5 * r(2.0));
            // 落到地上就停:高度最多掉到離地 0.1
            let dy = (1.1 * v - 4.5 * v * v).max(0.1 - c.y.max(0.1));
            let land = ((1.1 + (1.21 + 18.0 * (c.y - 0.1).max(0.0)).sqrt()) / 9.0).max(0.01);
            let f = (v / land).min(1.0);
            (c, Vec3::new(1.6 * r(3.0), 1.2 * r(4.0), 1.6 * r(5.0)) * f, out * f + Vec3::Y * dy, Vec3::ONE)
        }
        Fall::Back => match b {
            AL => (c, Vec3::new(-1.3, 0.0, -0.7) * ease(u / 0.4), Vec3::ZERO, Vec3::ONE),
            AR => (c, Vec3::new(-1.0, 0.0, 0.8) * ease(u / 0.4), Vec3::ZERO, Vec3::ONE),
            LL => (c, Vec3::new(-0.35, 0.0, -0.15) * ease(u / 0.4), Vec3::ZERO, Vec3::ONE),
            LR => (c, Vec3::new(0.2, 0.0, 0.15) * ease(u / 0.4), Vec3::ZERO, Vec3::ONE),
            HEAD => (c, Vec3::new(-0.3, 0.0, 0.25) * ease(u / 0.3), Vec3::ZERO, Vec3::ONE),
            _ => none,
        },
        Fall::Fold if b == TORSO => (c, Vec3::ZERO, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0) + Vec3::new(-0.55, 0.12, -0.55) * ease(u / 0.3)),
        Fall::Curl if b >= LEG => {
            let left = if (b - LEG) % 2 == 0 { 1.0 } else { -1.0 };
            (c, Vec3::new(0.0, 0.0, 1.1 * left) * ease((u - 0.2) / 0.3), Vec3::ZERO, Vec3::ONE)
        }
        _ => none,
    }
}

/// 下一次出招是哪一招(第二階段單數次換另一招,跟 mobs.rs 的 boss_tick 一樣)
pub fn next_skill(sk: u8, alt: u8, rg: bool, mv: u8) -> u8 {
    if rg && mv.wrapping_add(1) % 2 == 0 { alt } else { sk }
}
