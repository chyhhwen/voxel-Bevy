//! 玩家物理和視線,照網頁版 movePlayer / collide / snapDown / target 移過來。
//! 半磚和斜坡只有一部分是實心的:身體站在斜坡表面上,可以走上走下。
//! 都是純函式,不依賴 Bevy。

use crate::block::*;
use crate::world::{World, Y0};

pub const EYE: f32 = 1.5; // 眼睛高度
pub const PW: f32 = 0.3; // 半個身體寬
pub const PH: f32 = 1.6; // 身體高
pub const STEP: f32 = 0.55; // 不用跳就能走上去的高度:半磚、屋頂斜坡
pub const GRAV: f32 = 18.0;
pub const FALL_MAX: f32 = 40.0;
pub const JUMP_V: f32 = 8.0;
pub const REACH: i32 = 7; // 視線走幾格

pub fn fall_v(v: f32, h: f32) -> f32 {
    (v - GRAV * h).max(-FALL_MAX)
}

#[derive(Clone, Debug)]
pub struct Player {
    /// 腳底中心
    pub pos: [f32; 3],
    pub vx: f32,
    pub vz: f32,
    /// 垂直速度(網頁版 P.g)
    pub g: f32,
    pub on_ground: bool,
    pub flying: bool,
    landed: bool,
    /// 翅膀:停止飛行後慢慢滑翔到地上(往下最快 wings::GLIDE,不摔傷),落地就沒了
    pub glide: bool,
    /// 飛的時候腳最高到哪(翅膀的離地高度;沒限制 = f32::MAX)
    pub ceil: f32,
}

impl Player {
    pub fn new(pos: [f32; 3]) -> Self {
        Player { pos, vx: 0.0, vz: 0.0, g: 0.0, on_ground: false, flying: false, landed: false, glide: false, ceil: f32::MAX }
    }
}

/// 對身體範圍內每個實心部分呼叫 f(x, y, z, 底, 頂, 方塊);f 回傳 false 就停
pub fn for_overlaps(
    w: &World,
    (x0, x1, y0, y1, z0, z1): (f32, f32, f32, f32, f32, f32),
    mut f: impl FnMut(i32, i32, i32, f32, f32, u8) -> bool,
) {
    for y in y0.floor() as i32..=y1.floor() as i32 {
        for z in z0.floor() as i32..=z1.floor() as i32 {
            for x in x0.floor() as i32..=x1.floor() as i32 {
                let b = w.get(x, y, z);
                let (xf, yf, zf) = (x as f32, y as f32, z as f32);
                if !solid(b) || !(x1 > xf && x0 < xf + 1.0 && z1 > zf && z0 < zf + 1.0) {
                    continue;
                }
                let lo = yf + span_lo(b);
                let hi = yf
                    + span_hi(b, (x0 - xf).max(0.0), (x1 - xf).min(1.0), (z0 - zf).max(0.0), (z1 - zf).min(1.0));
                if y1 > lo && y0 < hi && !f(x, y, z, lo, hi, b) {
                    return;
                }
            }
        }
    }
}

pub fn box_free(w: &World, b: (f32, f32, f32, f32, f32, f32)) -> bool {
    let mut free = true;
    for_overlaps(w, b, |_, _, _, _, _, _| {
        free = false;
        false
    });
    free
}

fn body(p: &Player) -> (f32, f32, f32, f32, f32, f32) {
    let [x, y, z] = p.pos;
    (x - PW, x + PW, y, y + PH, z - PW, z + PW)
}

/// 往 v 的方向撞到第 c 格:身體中心要退到哪。f32 捨入後可能還碰到牆一點點(1 + 0.3 − 0.3 < 1),
/// 那樣處理上下時會把牆當成地板、把人彈到牆頂上,所以再多退一點點
fn beside(c: i32, v: f32) -> f32 {
    if v > 0.0 {
        let (wall, at) = (c as f32, c as f32 - PW);
        if at + PW > wall { at.next_down() } else { at }
    } else {
        let (wall, at) = (c as f32 + 1.0, c as f32 + 1.0 + PW);
        if at - PW < wall { at.next_up() } else { at }
    }
}

/// 這一軸撞到東西就推出去。往旁邊撞到夠矮的(半磚、斜坡)就踩上去
fn collide(w: &World, p: &mut Player, axis: usize, v: f32) {
    let bx = body(p);
    if axis == 1 {
        let (mut y, mut g, mut landed) = (p.pos[1], p.g, p.landed);
        for_overlaps(w, bx, |_, _, _, lo, hi, _| {
            if v > 0.0 {
                y = y.min(lo - PH);
            } else {
                y = y.max(hi);
                landed = true;
            }
            g = 0.0;
            true
        });
        (p.pos[1], p.g, p.landed) = (y, g, landed);
        return;
    }
    let (x0, x1, y0, y1, z0, z1) = bx;
    let (mut step, mut wall) = (0f32, false);
    for_overlaps(w, bx, |_, _, _, _, hi, b| {
        if hi - y0 <= STEP && !p.flying && (p.on_ground || shape(b) != 0) {
            step = step.max(hi - y0);
        } else {
            wall = true;
        }
        true
    });
    if !wall && step > 0.0 && box_free(w, (x0, x1, y0 + step, y1 + step, z0, z1)) {
        p.pos[1] += step;
        return;
    }
    let mut pos = p.pos;
    for_overlaps(w, bx, |x, _, z, _, _, _| {
        if axis == 0 {
            pos[0] = beside(x, v);
        } else {
            pos[2] = beside(z, v);
        }
        true
    });
    p.pos = pos;
}

/// 走下斜坡或走出半磚:貼著地面,不要一跳一跳
fn snap_down(w: &World, p: &mut Player) {
    let (x0, x1, y, _, z0, z1) = body(p);
    let mut top = -1e9f32;
    for_overlaps(w, (x0, x1, y - STEP, y, z0, z1), |_, _, _, _, hi, _| {
        if hi <= y + 1e-6 {
            top = top.max(hi);
        }
        true
    });
    if top > y - STEP && top < y {
        p.pos[1] = top;
        p.g = 0.0;
        p.landed = true;
    }
}

fn cell(v: f32) -> i32 {
    v.floor() as i32
}
/// 站在 pos 的人腳下 gap 格內有沒有東西踩(看別人是不是跳起來了用)
pub fn floor_near(w: &World, pos: [f32; 3], gap: f32) -> bool {
    let [x, y, z] = pos;
    let mut hit = false;
    for_overlaps(w, (x - 0.3, x + 0.3, y - gap, y + 0.05, z - 0.3, z + 0.3), |_, _, _, _, _, _| {
        hit = true;
        false
    });
    hit
}

/// 泡在水裡或岩漿裡(岩漿也能游)
pub fn in_water(w: &World, p: &Player) -> bool {
    let [x, y, z] = p.pos;
    is_liquid(w.get(cell(x), cell(y + 0.4), cell(z))) || is_liquid(w.get(cell(x), cell(y + 1.2), cell(z)))
}

/// 一個物理小步(h 秒)。a:面向角度;mu、mv:左右、前後的輸入(−1..1);lift:飛行時上升 1、下降 −1。
/// 回傳摔傷的血量(0 = 沒摔傷)
pub fn step(w: &World, p: &mut Player, h: f32, a: f32, mu: f32, mv: f32, speed: f32, lift: f32) -> i32 {
    let (cx, sx) = (a.cos(), a.sin());
    let mut hurt = 0;
    if p.flying {
        let s = speed * h;
        let (vx, vz) = ((mu * cx + mv * sx) * s, (-mu * sx + mv * cx) * s);
        p.g += (lift * 7.0 - p.g) * (h * 10.0).min(1.0);
        // 翅膀的高度上限:到了就不再往上,超過(例如飛出懸崖)就慢慢降下來
        if p.pos[1] >= p.ceil {
            p.g = p.g.min(if p.pos[1] > p.ceil + 0.6 { -crate::wings::GLIDE } else { 0.0 });
        }
        let vy = p.g * h;
        p.pos[0] += vx;
        collide(w, p, 0, vx);
        p.pos[2] += vz;
        collide(w, p, 2, vz);
        p.pos[1] += vy;
        collide(w, p, 1, vy);
        if vy < 0.0 && p.g == 0.0 {
            p.flying = false; // 落地:變回走路
        }
        if p.pos[1] > crate::world::CH as f32 + 12.0 {
            p.pos[1] = crate::world::CH as f32 + 12.0;
            p.g = p.g.min(0.0);
        }
        return 0;
    }
    let wet = in_water(w, p);
    let s = speed * if wet { 0.55 } else { 1.0 };
    p.g = if wet { (p.g - 6.0 * h).max(-2.5) } else { fall_v(p.g, h) };
    if p.glide && !wet {
        p.g = p.g.max(-crate::wings::GLIDE);
    }
    // 速度往想要的速度靠:地上很快、空中很慢(跳起來保留助跑),冰上起步慢、停也慢
    let on_ice = p.on_ground && w.get(cell(p.pos[0]), cell(p.pos[1] - 0.1), cell(p.pos[2])) == ICE;
    let (tx, tz) = ((mu * cx + mv * sx) * s, (-mu * sx + mv * cx) * s);
    let k = (h * if on_ice {
        1.2
    } else if p.on_ground {
        14.0
    } else if wet {
        6.0
    } else {
        3.0
    })
    .min(1.0);
    p.vx += (tx - p.vx) * k;
    p.vz += (tz - p.vz) * k;
    // 被推開才算撞到牆,所以直接比推之前的位置。不能算「走了多少 − 該走多少」:
    // 離原點幾十格 f32 的誤差就超過容許值,平地也會被當成牆,速度一直歸零
    let (vx, vz) = (p.vx * h, p.vz * h);
    p.pos[0] += vx;
    let x = p.pos[0];
    collide(w, p, 0, vx);
    if p.pos[0] != x {
        p.vx = 0.0;
    }
    p.pos[2] += vz;
    let z = p.pos[2];
    collide(w, p, 2, vz);
    if p.pos[2] != z {
        p.vz = 0.0;
    }
    p.landed = false;
    let vy = p.g;
    p.pos[1] += p.g * h;
    collide(w, p, 1, p.g);
    if p.landed && vy < -12.0 && !wet {
        // 摔 5 格扣 1,每多一格多扣 1
        let fell = vy * vy / (2.0 * GRAV);
        if fell >= 4.5 {
            hurt = (fell - 3.5).floor() as i32;
        }
    }
    if !p.landed && p.on_ground && p.g <= 0.0 && !wet {
        snap_down(w, p);
    }
    p.on_ground = p.landed;
    if p.landed || wet {
        p.glide = false;
    }
    hurt
}

/// 跳(或在水裡往上游)。回傳有沒有跳
pub fn jump(w: &World, p: &mut Player) -> bool {
    if p.flying {
        return false;
    }
    if in_water(w, p) {
        p.g = p.g.max(4.5);
        return true;
    }
    if p.on_ground {
        p.g = JUMP_V;
        p.on_ground = false;
        return true;
    }
    false
}

/// 這個方塊(照它的形狀)放下去會不會卡到玩家
pub fn touches_player(p: &Player, b: u8, x: i32, y: i32, z: i32) -> bool {
    let (x0, x1, py, _, z0, z1) = body(p);
    let (xf, yf, zf) = (x as f32, y as f32, z as f32);
    if !(xf + 1.0 > x0 && xf < x1 && zf + 1.0 > z0 && zf < z1) {
        return false;
    }
    yf + span_hi(b, (x0 - xf).max(0.0), (x1 - xf).min(1.0), (z0 - zf).max(0.0), (z1 - zf).min(1.0)) > py
        && yf + span_lo(b) < py + PH
}

pub struct RayHit {
    pub block: [i32; 3],
    /// 打到之前的那一格(放方塊放這裡)
    pub prev: [i32; 3],
    /// 打到的那一面的法線(斜坡斜面不是整數)
    pub n: [f32; 3],
    /// 打到的點
    pub p: [f32; 3],
}

pub const DX: [i32; 4] = [1, 0, -1, 0];
pub const DZ: [i32; 4] = [0, 1, 0, -1];

/// 射線打半磚、斜坡:只打實心的部分(射線可以從斜坡低的那邊上面飛過)。回傳 (t, 法線)
pub fn shape_ray(b: u8, c: [i32; 3], o: [f32; 3], d: [f32; 3], t0: f32, t1: f32, n0: [f32; 3]) -> Option<(f32, [f32; 3])> {
    let l = [o[0] - c[0] as f32, o[1] - c[1] as f32, o[2] - c[2] as f32];
    let mut best: Option<(f32, [f32; 3])> = None;
    // 一塊凸的部分:格子被 n·l ≤ c 這些平面切出來
    let mut piece = |planes: &[[f32; 4]]| {
        let (mut a, mut z, mut n) = (t0, t1, n0);
        for pl in planes {
            let f = pl[0] * l[0] + pl[1] * l[1] + pl[2] * l[2] - pl[3];
            let dn = pl[0] * d[0] + pl[1] * d[1] + pl[2] * d[2];
            if dn.abs() < 1e-12 {
                if f > 0.0 {
                    return;
                }
                continue;
            }
            let tc = -f / dn;
            if dn > 0.0 {
                z = z.min(tc);
            } else if tc > a {
                a = tc;
                n = [pl[0], pl[1], pl[2]];
            }
            if a > z {
                return;
            }
        }
        if best.is_some_and(|(bt, _)| a >= bt) {
            return;
        }
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        best = Some((a, [n[0] / len, n[1] / len, n[2] / len]));
    };
    // y ≤ base + k·(往 d 走了多少)
    let plane = |ny: f32, d: i32, k: f32, base: f32| -> [f32; 4] {
        if d < 0 {
            [0.0, ny, 0.0, base]
        } else {
            let d = (d & 3) as usize;
            [-k * DX[d] as f32, ny, -k * DZ[d] as f32, base + if d >= 2 { k } else { 0.0 }]
        }
    };
    match shape(b) {
        2 => piece(&[plane(1.0, -1, 0.0, 0.5)]),
        3 => piece(&[plane(-1.0, -1, 0.0, -0.5)]),
        _ => {
            let (d, kind, k, base) = (slope_dir(b) as i32, slope_kind(b), slope_k(b), slope_base(b));
            let p1 = plane(1.0, d, k, base);
            let p2 = plane(1.0, d + 1, k, base);
            match kind {
                0 => piece(&[p1]),
                1 => piece(&[p1, p2]),
                _ => {
                    piece(&[p1]);
                    piece(&[p2]);
                }
            }
        }
    }
    best
}

/// 射線打格子 c 裡的一個盒子(拉門的門片):從門旁邊的空隙看得過去
fn box_ray(lo: [f32; 3], hi: [f32; 3], c: [i32; 3], o: [f32; 3], d: [f32; 3]) -> Option<(f32, [f32; 3])> {
    let (mut a, mut z, mut n) = (0.0f32, f32::INFINITY, [0.0; 3]);
    for i in 0..3 {
        let (l, h) = (c[i] as f32 + lo[i] - o[i], c[i] as f32 + hi[i] - o[i]);
        if d[i].abs() < 1e-12 {
            if l > 0.0 || h < 0.0 {
                return None;
            }
            continue;
        }
        let (t0, t1) = if d[i] > 0.0 { (l / d[i], h / d[i]) } else { (h / d[i], l / d[i]) };
        if t0 > a {
            a = t0;
            n = [0.0; 3];
            n[i] = -d[i].signum();
        }
        z = z.min(t1);
    }
    (a <= z).then_some((a, n))
}
/// 門片在世界裡佔的範圍(格子內的座標)
pub fn door_at(w: &World, [x, y, z]: [i32; 3]) -> ([f32; 3], [f32; 3]) {
    door_box(w.get(x, y, z), &|dx, dy, dz| w.get(x + dx, y + dy, z + dz))
}

/// 從眼睛 o 朝 d(單位向量)看過去,最遠 7 格。水和岩漿看穿,除非 want_liquid
pub fn target(w: &World, o: [f32; 3], d: [f32; 3], want_liquid: bool) -> Option<RayHit> {
    let mut g = [cell(o[0]), cell(o[1]), cell(o[2])];
    let st = d.map(|v| if v > 0.0 { 1 } else { -1 });
    let td = [(1.0 / d[0]).abs(), (1.0 / d[1]).abs(), (1.0 / d[2]).abs()];
    let mut tm = [0f32; 3];
    for i in 0..3 {
        tm[i] = if d[i] != 0.0 {
            (g[i] as f32 + if d[i] > 0.0 { 1.0 } else { 0.0 } - o[i]) / d[i]
        } else {
            f32::INFINITY
        };
    }
    let (mut a, mut t, mut n) = (g, 0f32, [0f32; 3]);
    for _ in 0..REACH {
        let b = if (Y0..crate::world::CH).contains(&g[1]) { w.get(g[0], g[1], g[2]) } else { AIR };
        if b != AIR && (!is_liquid(b) || want_liquid) {
            let hit = if shape(b) != 0 {
                shape_ray(b, g, o, d, t, tm[0].min(tm[1]).min(tm[2]), n)
            } else if is_door(b) {
                let (lo, hi) = door_at(w, g);
                box_ray(lo, hi, g, o, d)
            } else {
                Some((t, n))
            };
            if let Some((th, hn)) = hit {
                return Some(RayHit {
                    block: g,
                    prev: a,
                    n: hn,
                    p: [o[0] + d[0] * th, o[1] + d[1] * th, o[2] + d[2] * th],
                });
            }
        }
        a = g;
        let i = if tm[0] < tm[1] {
            if tm[0] < tm[2] { 0 } else { 2 }
        } else if tm[1] < tm[2] {
            1
        } else {
            2
        };
        t = tm[i];
        tm[i] += td[i];
        g[i] += st[i];
        n = [0.0; 3];
        n[i] = -st[i] as f32;
    }
    None
}
