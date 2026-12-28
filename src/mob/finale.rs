//! 雲上的城的大場面(主線第十章):腳下的雲海、頭上那顆很大的暗核、一座一座亮起來的風、結局。
//! 跟 entrance.rs 同一份網格、同一套鏡頭,由那邊的 tick / paint / pan 叫進來;只管畫面,規則在 place/cloud.rs。

use crate::cloud::{self, F, X, Z};
use crate::entrance::{BACK, DIVE, END, HIT, LOOKS, Paint, RISEN, SCENES, Scene, Show, ease, part, rgb, turn, winged};
use crate::sound::Snd;
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

/// 現在的樣子:五座島亮了沒、打完了沒、暗核下來了沒(cloud::pass 每幀寫)
#[derive(Clone, Copy, Default)]
pub struct Sky {
    pub on: [bool; 5],
    pub done: bool,
    pub core: bool,
}

/// 暗核砸下來的時候第 t 秒在哪、多大
pub fn fall(t: f32) -> (Vec3, f32) {
    let (u, v) = (ease(part(t, 0.6, DIVE)), part(t, DIVE, HIT));
    let h = HANG - 13.0 * u;
    (hub() + Vec3::Y * (h + (3.0 - h) * v * v), BIG * (1.0 - 0.45 * u))
}

/// 自己記的:每一道風亮了幾成、頭上那顆多大、上一幀暗核在不在、那之後幾秒
#[derive(Default)]
pub struct Mine {
    wind: [f32; 5],
    size: f32,
    was: bool,
    /// 倒下了,等祭壇的燈亮起來就演結局
    fell: bool,
    last: Vec3,
}

/// 暗核掛在廣場上面多高、半徑多大
const HANG: f32 = 30.0;
const BIG: f32 = 9.0;

fn hub() -> Vec3 {
    Vec3::new(X as f32 + 0.5, F as f32, Z as f32 + 0.5)
}
fn torch(i: usize) -> Vec3 {
    let c = cloud::lamp(i);
    Vec3::new(c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5)
}
/// 結局演到第幾秒
fn end(s: &Show) -> Option<f32> {
    s.scene.filter(|x| x.k == END).map(|x| x.t)
}

/// 天色停在幾點:打倒暗核以前一直是黃昏過後;結局演到一半太陽才出來,之後一直是早上
pub fn tod(s: &Show) -> f32 {
    match (end(s), s.heaven) {
        (Some(t), _) => (0.98 + 0.33 * ((t - 2.4) / 6.6).clamp(0.0, 1.0)).fract(),
        (_, Some(h)) if h.done => 0.31,
        _ => 0.98,
    }
}

/// 每一幀:風一道一道亮起來、暗核打倒了就接到結局
pub fn stage(s: &mut Show, h: Sky, core: Option<Vec3>, sfx: &mut crate::sfx::Sfx, dt: f32) {
    if let Some(p) = core {
        s.mine.last = p;
    }
    if std::mem::replace(&mut s.mine.was, core.is_some()) && core.is_none() {
        s.mine.fell = true;
    }
    if h.done && std::mem::take(&mut s.mine.fell) {
        s.play(END, cloud::plaza());
        (s.flash, s.shake) = (1.0, 1.4);
        sfx.play(Snd::Boom);
        burst(s);
    }
    for i in 0..5 {
        let to = h.on[i] as u8 as f32;
        if to > 0.0 && s.mine.wind[i] == 0.0 && !h.done && s.scene.is_none() {
            (s.flash, s.shake) = (0.6, 0.8);
        }
        s.mine.wind[i] += (to - s.mine.wind[i]).clamp(-dt, dt * 0.8);
    }
    // 頭上那顆:五道風都到了、掉下來以後就沒有了
    s.mine.size = if h.done || h.core { 0.0 } else { (s.mine.size + dt * 2.0).min(1.0) };
    let calm = s.mine.wind.iter().sum::<f32>() / 5.0;
    s.dusk = match end(s) {
        Some(t) => 0.9 * (1.0 - ease(part(t, 2.4, 6.0))),
        None if h.done => 0.0,
        None => 0.95 - 0.35 * calm,
    };
}

/// 暗核炸開:黑的碎片、飛出來的光(每一個都是一個名字)
fn burst(s: &mut Show) {
    let c = s.mine.last + Vec3::Y * 3.0;
    for i in 0..620 {
        let d = Quat::from_euler(EulerRot::YXZ, s.f() * TAU, (s.f() - 0.4) * PI, 0.0) * Vec3::Z;
        let (dark, v) = (i % 3 == 0, d * (4.0 + s.f() * 20.0));
        let p = c + d * s.f() * 2.0;
        s.bit(p, v, if dark { 2.4 } else { 5.0 }, if dark { 0.7 } else { 0.22 }, if dark { 0x1c1830 } else { [0xffffff, 0xffe0a0, 0xcfe6ff][i % 3] }, !dark, if dark { 9.0 } else { -1.2 }, 0.0);
    }
}

/// 場面演到第 t 秒(a:上一幀)的聲音和飛的東西
pub fn act(s: &mut Show, k: usize, a: f32, t: f32, sfx: &mut crate::sfx::Sfx, dt: f32) {
    let past = |v: f32| a < v && t >= v;
    let c = hub();
    if k == RISEN {
        if past(dt) {
            sfx.play(Snd::Breeze);
        }
        if past(3.4) {
            sfx.play(Snd::Hum);
        }
        for v in [4.4, 5.5, 6.6] {
            if past(v) {
                sfx.play(Snd::Thunder);
                s.flash = 0.6;
                s.shake = s.shake.max(0.5);
            }
        }
        return;
    }
    // 結局
    for (i, v) in [3.0, 3.6, 4.2, 4.8, 5.4].into_iter().enumerate() {
        if past(v) {
            sfx.play(if i == 0 { Snd::Boom } else { Snd::Bell });
            (s.flash, s.shake) = (s.flash.max(0.4), s.shake.max(0.5));
        }
    }
    if past(2.2) {
        sfx.play(Snd::Home);
    }
    if (3.0..13.0).contains(&t) {
        for _ in 0..s.count(150.0, dt) {
            let p = c + turn(Vec3::X, s.f() * TAU) * (s.f().sqrt() * 60.0) + Vec3::Y * (s.f() * 16.0 - 8.0);
            let v = Vec3::new(s.s() * 1.4, 2.0 + s.f() * 5.0, s.s() * 1.4);
            let white = s.f() < 0.75;
            s.bit(p, v, 4.0, 0.26, if white { 0xf8f4ea } else { 0xffe0a0 }, !white, 0.2, 0.0);
        }
    }
}

/// 鏡頭
pub fn pan(x: &Scene) -> (Vec3, Vec3) {
    let (t, c) = (x.t, hub());
    if x.k == RISEN {
        // 從雲底下往上鑽出來:先看到城,再抬頭看到那顆暗核
        let (up, u) = (ease(part(t, 0.0, 3.6)), ease(part(t, 0.4, SCENES[RISEN].0 - BACK)));
        let p = c + turn(Vec3::Z, 0.3 - 0.42 * u) * (108.0 - 62.0 * u) + Vec3::Y * (-29.0 + 45.0 * up - 9.0 * ease(part(t, 4.0, 7.5)));
        return (p, c + Vec3::Y * (2.0 + 15.0 * ease(part(t, 3.0, 6.0))));
    }
    // 結局:在廣場上抬頭看牠裂開,往後拉出去看到整片雲海和五座島
    let len = SCENES[END].0;
    let (up, u, far) = (ease(part(t, 1.6, 6.0)), ease(part(t, 3.0, 10.5)), ease(part(t, len - 4.2, len - 1.6)));
    let p = c + turn(Vec3::Z, 0.3 - 0.75 * u) * (17.0 + 81.0 * u) + Vec3::Y * (2.0 + 32.0 * up);
    let l = c + Vec3::Y * (9.0 - 6.0 * up);
    // 最後看向天的另一邊:很遠的地方,還有一點光
    (p + Vec3::Y * 4.0 * far, l.lerp(p + (star() - p).normalize() * 90.0, far))
}
/// 暗核砸下來以前:從大門那邊低低地抬頭看,宮殿也在畫面裡才看得出牠多大
pub fn low(t: f32) -> (Vec3, Vec3) {
    let u = ease(part(t, 0.0, DIVE));
    (hub() + turn(Vec3::Z, 0.34 - 0.5 * u) * (21.0 - 3.0 * u) + Vec3::Y * (1.5 + 0.8 * u), (hub() + Vec3::Y * 7.0).lerp(fall(t).0, 0.45))
}
/// 天的另一邊那點光
fn star() -> Vec3 {
    hub() + turn(Vec3::Z, 2.05) * 330.0 + Vec3::Y * 6.0
}

/// 飛著的人:翅膀一上一下
fn flyer(o: &mut Paint, p: Vec3, yaw: f32, i: usize, beat: f32) {
    let q = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(0.9);
    let robe = rgb([0xe8e0d0, 0xc8d8e4, 0xe4ccd0, 0xd0dcc4][i % 4]);
    let mut put = |v: Vec3, sz: Vec3, r: Quat, c: Vec3| o.cube(p + q * v, sz, q * r, c, 1.0);
    put(Vec3::ZERO, Vec3::new(0.5, 1.2, 0.34), Quat::IDENTITY, robe);
    put(Vec3::Y * 0.82, Vec3::new(0.36, 0.38, 0.36), Quat::IDENTITY, rgb([0x2a2420, 0x4a3828, 0x8a8478][i % 3]));
    for x in [-1.0, 1.0] {
        let r = Quat::from_rotation_y(x * 0.8 * beat);
        put(Vec3::new(0.25 * x, 0.25, -0.2) + r * Vec3::new(0.65 * x, 0.0, 0.0), Vec3::new(1.3, 0.62, 0.08), r, rgb(0xf8f4ea));
        put(Vec3::new(0.25 * x, 0.25, -0.2) + r * Vec3::new(1.6 * x, 0.12, 0.0), Vec3::new(0.7, 0.4, 0.07), r, rgb(0xe8e2d4));
    }
}

/// 暗核:一層一層的黑塊,縫裡透著紫光,外面繞著碎片
fn orb(s: &Show, solid: &mut Paint, glow: &mut Paint, c: Vec3, r: f32, eye: Vec3) {
    let (t, col) = (s.clock, rgb(LOOKS[8].col));
    let beat = 1.0 + 0.025 * (t * 2.2).sin().max(0.0).powi(4);
    for i in 0..230 {
        // 球面上平均分布的點
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / 230.0;
        let a = i as f32 * 2.399_963 + t * 0.12;
        let d = Vec3::new((1.0 - y * y).sqrt() * a.cos(), y, (1.0 - y * y).sqrt() * a.sin());
        let bump = 0.9 + 0.16 * (i as f32 * 12.9898).sin();
        let q = Quat::from_rotation_arc(Vec3::Y, d) * Quat::from_rotation_y(i as f32);
        solid.cube(c + d * r * bump * beat, Vec3::new(0.27, 0.2, 0.27) * r, q, rgb([0x120e1e, 0x1c1630, 0x2a2046][i % 3]), 1.0);
        if i % 9 == 0 {
            let k = (0.5 + 0.5 * (t * 1.7 + i as f32).sin()).powi(2);
            glow.cube(c + d * r * bump * 1.02 * beat, Vec3::new(0.05, 0.16, 0.2) * r, q, col, 0.25 + 0.75 * k);
        }
    }
    solid.cube(c, Vec3::splat(r * 1.25), Quat::from_rotation_y(t * 0.12), rgb(0x0c0916), 1.0);
    for i in 0..44 {
        let a = i as f32 * 2.4 + t * (0.25 + 0.1 * (i % 3) as f32);
        let p = c + turn(Vec3::X, a) * r * (1.45 + 0.35 * (i as f32 * 1.7).sin()) + Vec3::Y * r * 0.3 * (i as f32 * 0.9 + t * 0.5).sin();
        solid.cube(p, Vec3::splat(r * (0.05 + 0.05 * (i % 4) as f32)), Quat::from_euler(EulerRot::XYZ, a, t, a * 0.7), rgb(0x1c1630), 1.0);
    }
    // 旁邊一圈暗紫色的光
    let side = (c - eye).normalize_or(Vec3::Z);
    let (u, v) = (side.cross(Vec3::Y).normalize_or(Vec3::X), Vec3::Y);
    for i in 0..40 {
        let at = |i: usize, r: f32| c + (u * (i as f32 / 40.0 * TAU).cos() + v * (i as f32 / 40.0 * TAU).sin()) * r;
        glow.quad([at(i, r * 1.05), at(i + 1, r * 1.05), at(i + 1, r * 1.9), at(i, r * 1.9)], col, [0.5, 0.5, 0.0, 0.0]);
    }
}

pub fn paint(s: &Show, h: Sky, eye: Vec3, solid: &mut Paint, glow: &mut Paint) {
    let (c, t) = (hub(), s.clock);
    // 白天的程度:雲、光柱的顏色跟著變
    let day = (((tod(s) - 0.25) * TAU).sin() * 1.6 + 0.5).clamp(0.0, 1.0);
    let (shade, lit) = (rgb(0x3a3060).lerp(rgb(0xd8c4c8), day), rgb(0x5a4c84).lerp(rgb(0xfffaf0), day));
    // ---- 雲海 ----
    for i in 0..340 {
        let f = i as f32;
        let r = 18.0 + 230.0 * ((f + 0.5) / 340.0).sqrt();
        let a = f * 2.399_963 + t * 0.6 / r;
        let n = (f * 12.9898).sin().abs();
        let p = c + turn(Vec3::X, a) * r - Vec3::Y * (23.0 + 5.0 * n - 0.6 * (t * 0.3 + f).sin());
        let sz = Vec3::new(17.0 + 16.0 * n, 4.0 + 4.0 * (f * 7.7).sin().abs(), 15.0 + 13.0 * (f * 3.3).sin().abs());
        // 鏡頭鑽出來的時候,擋在前面的先不畫
        if (p - eye).xz().length() < 48.0 && eye.y < p.y + 12.0 && s.scene.is_some_and(|x| x.k == RISEN) {
            continue;
        }
        let q = Quat::from_rotation_y((f * 1.3).sin() * 0.3);
        solid.cube(p, sz, q, shade.lerp(lit, 0.45 + 0.55 * n), 1.0);
        solid.cube(p + Vec3::new(sz.x * 0.12, sz.y * 0.55, -sz.z * 0.1), sz * Vec3::new(0.55, 0.6, 0.6), q, lit, 1.0);
    }
    // ---- 一道一道的風 ----
    let e = end(s);
    let hang = c + Vec3::Y * (HANG + 0.8 * (t * 0.5).sin());
    for i in 0..5 {
        let (p, k) = (torch(i), s.mine.wind[i]);
        let col = rgb([0xc8f0a8, 0x8fe0b0, 0xffe0a0, 0xffa070, 0xcfe6ff][i]);
        if k <= 0.0 {
            continue;
        }
        let k = ease(k);
        let gone = e.map_or(0.0, |t| part(t, 10.0, 13.0));
        glow.beam(p, 1.6, 70.0 * k, col, (0.28 + 0.2 * e.is_some() as u8 as f32 * (1.0 - gone)) * if e.is_some() { part((p - eye).xz().length(), 16.0, 70.0) } else { part((p - eye).xz().length(), 2.0, 9.0) });
        if s.mine.size > 0.05 {
            // 打在暗核上
            let to = hang + (p - hang).normalize() * BIG;
            for (w, a) in [(0.5, 0.9), (1.7, 0.3)] {
                glow.line(eye, p + Vec3::Y * 4.0, (p + Vec3::Y * 4.0).lerp(to, k), w * (1.0 + 0.15 * (t * 9.0 + i as f32).sin()), col, [a; 2]);
            }
        }
    }
    // 往上吹的風:走進去就飛得過去
    for (n, [p, _]) in cloud::vents().into_iter().enumerate() {
        let p = Vec3::from_array(p);
        let far = (p - eye).xz().length();
        if far > 70.0 {
            continue;
        }
        glow.beam(p, 1.1, 9.0, rgb(0xcfe6ff), (0.07 + 0.16 * day) * part(far, 1.0, 4.0));
        for j in 0..9 {
            let k = (t * 0.55 + j as f32 / 9.0 + n as f32 * 0.13).fract();
            let q = p + turn(Vec3::X, j as f32 * 2.4 + t * 2.0) * (0.9 + 0.3 * k) + Vec3::Y * k * 8.0;
            glow.cube(q, Vec3::new(0.08, 0.7, 0.08), Quat::IDENTITY, rgb(0xe8f4ff), 0.8 * (1.0 - k));
        }
    }
    // ---- 暗核 ----
    if let Some(t) = s.falling() {
        let (p, r) = fall(t);
        orb(s, solid, glow, p, r, eye);
        // 後面拖著一條,地上先亮一圈
        for (w, a) in [(0.8, 0.5), (0.45, 0.8)] {
            glow.beam(p, r * w, 60.0, rgb(LOOKS[8].col), a * part(t, DIVE - 0.4, DIVE + 0.2));
        }
        glow.ring(c + Vec3::Y * 0.1, 0.0, 16.0 * ease(part(t, 1.0, DIVE)), rgb(LOOKS[8].col), [0.1, 0.55]);
    }
    if s.mine.size > 0.02 {
        orb(s, solid, glow, hang, BIG * s.mine.size, eye);
        // 閃電
        let b = (t * 0.7).floor();
        if (t * 0.7).fract() < 0.12 {
            let a = (b * 78.233).sin() * 43.0;
            let to = c + turn(Vec3::X, a) * (30.0 + 30.0 * (b * 3.1).sin().abs()) - Vec3::Y * 14.0;
            let mut from = hang + turn(Vec3::X, a) * BIG;
            for j in 1..=8 {
                let k = j as f32 / 8.0;
                let next = (hang + turn(Vec3::X, a) * BIG).lerp(to, k) + if j < 8 { Vec3::new((b + k * 91.0).sin(), (b + k * 57.0).cos(), (b * 2.0 + k * 77.0).sin()) * 3.5 } else { Vec3::ZERO };
                glow.line(eye, from, next, 0.55, Vec3::ONE, [1.0; 2]);
                glow.line(eye, from, next, 2.2, rgb(LOOKS[8].col), [0.5; 2]);
                from = next;
            }
        }
    }
    if let Some(t) = e {
        for (at, k) in [(0.0, 1.0), (0.5, 0.6), (3.0, 1.0), (4.0, 0.6)] {
            let v = part(t, at, at + 3.0);
            if v > 0.0 && v < 1.0 {
                let r = 2.0 + 110.0 * (1.0 - (1.0 - v).powi(2));
                glow.ring(c + Vec3::Y * 0.4, (r - 10.0).max(0.0), r, rgb(0xffe8b8), [0.0, k * (1.0 - v)]);
            }
        }
        glow.beam(c, 4.5, 80.0, rgb(0xffe8b8), 0.5 * (1.0 - ease(part(t, 0.6, 4.0))) * part((c - eye).xz().length(), 4.0, 14.0));
    }
    // ---- 回來的人 ----
    if h.done {
        // 一圈一圈從雲海底下飛上來;演完以後留幾個在天上繞
        let n = if e.is_some() { 150 } else { 16 };
        for i in 0..n {
            let f = i as f32;
            let up = e.map_or(1.0, |t| ease(part(t, 2.6 + (f * 0.37).fract() * 4.0, 8.0 + (f * 0.61).fract() * 4.0)));
            if up <= 0.0 {
                continue;
            }
            let (lane, turn_a) = ((i % 5) as f32, if i % 2 == 0 { 1.0 } else { -1.0 });
            let r = (75.0 - 45.0 * up) * (0.6 + 0.5 * (f * 0.77).fract()) + lane * 2.0;
            let a = f * 1.7 + turn_a * (t * 9.0 / r.max(8.0) + 3.0 * up);
            let p = c + turn(Vec3::X, a) * r + Vec3::Y * (-30.0 + (42.0 + 16.0 * (f * 0.29).fract()) * up + 1.2 * (t + f).sin());
            flyer(solid, p, a + if turn_a > 0.0 { PI } else { 0.0 }, i, (t * 5.0 + f * 1.3).sin());
        }
        if e.is_none_or(|t| t > 9.0) {
            for (i, (x, z)) in [(-5, 6), (-3, 8), (5, 7), (7, 3), (-7, 1), (6, -4), (2, 11), (-3, 15), (3, 17), (-16, 4), (17, 3), (-1, -8), (1, -8)].into_iter().enumerate() {
                winged(solid, c + Vec3::new(x as f32, 0.0, z as f32), eye, i, s);
            }
        }
    }
    // 天的另一邊:一座看不清楚的島,上面有一點光
    if h.done {
        let p = star();
        let q = Quat::from_rotation_y(2.05);
        for (y, w, d) in [(0.0, 26.0, 4.0), (-4.0, 18.0, 5.0), (-8.0, 9.0, 5.0), (3.0, 10.0, 3.0), (6.0, 5.0, 4.0)] {
            solid.cube(p + Vec3::Y * (y - 4.0), Vec3::new(w, d, w * 0.6), q, rgb(0x8a86ac).lerp(rgb(0xb8cce8), day), 1.0);
        }
        let k = 0.6 + 0.4 * (t * 1.3).sin();
        glow.cube(p + Vec3::Y * 6.0 + (eye - p).normalize_or(Vec3::Z) * 9.0, Vec3::splat(1.6), Quat::from_rotation_y(t), rgb(0xffe0a0), k);
        glow.beam(p + Vec3::Y * 5.0, 1.8, 40.0, rgb(0xffe0a0), 0.5 * k);
    }
    // 長椅上的兩個(彩蛋,egg.rs)
    if let Some(sit) = s.sit {
        let [x, y, z] = cloud::BENCH;
        let p = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 - 1.5);
        let q = Quat::from_rotation_y(PI) * Quat::from_rotation_z(0.02 * (t * 0.8).sin());
        let mut b = |v: Vec3, sz: Vec3, c: u32| solid.cube(p + q * v, sz, q, rgb(c), 1.0);
        // 他坐在一頭,往旁邊挪了一點
        let off = 0.35 + 0.5 * sit;
        b(Vec3::new(off, 0.35, 0.0), Vec3::new(0.56, 0.7, 0.42), 0x221e30);
        b(Vec3::new(off, 0.1, 0.35), Vec3::new(0.5, 0.26, 0.5), 0x16131f);
        b(Vec3::new(off, 0.94, 0.0), Vec3::new(0.44, 0.48, 0.4), 0x1a1624);
        b(Vec3::new(off, 0.92, 0.2), Vec3::new(0.32, 0.38, 0.06), 0xe2ded4);
        for x in [-0.07, 0.07] {
            b(Vec3::new(off + x, 0.97, 0.24), Vec3::new(0.05, 0.03, 0.02), 0x2a2420);
        }
        b(Vec3::new(off, 0.83, 0.24), Vec3::new(0.12, 0.03, 0.02), 0xa85848);
    }
}
