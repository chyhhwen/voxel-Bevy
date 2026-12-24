//! 怪物找路:格子上的 A*。站得住的格子 = 腳下實心、身體兩格空、不碰岩漿;
//! 一次最多爬 1 格、最多往下掉 3 格,斜著走要兩邊都空。不依賴 Bevy,`cargo test` 測得到。
//! 走不到目標時(例如你站在柱子上),回到離目標最近的那一格。

use crate::block::*;
use crate::world::World;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// 一次最多看幾格(太遠或繞太大圈就放棄,先走到看過最近的那格)
pub const NODES: usize = 1200;

fn free(w: &World, x: i32, y: i32, z: i32) -> bool {
    let b = w.get(x, y, z);
    !solid(b) && b != LAVA
}

/// 站得住:腳下實心、身體兩格空、腳下不是岩漿
pub fn stand(w: &World, x: i32, y: i32, z: i32) -> bool {
    free(w, x, y, z) && free(w, x, y + 1, z) && solid(w.get(x, y - 1, z))
}

/// 從 (x, y, z) 往旁邊一格走到 (nx, nz) 會站在哪一層
fn next_y(w: &World, x: i32, y: i32, z: i32, nx: i32, nz: i32) -> Option<i32> {
    if stand(w, nx, y, nz) {
        return Some(y);
    }
    if stand(w, nx, y + 1, nz) && free(w, x, y + 2, z) {
        return Some(y + 1);
    }
    if free(w, nx, y, nz) && free(w, nx, y + 1, nz) {
        for k in 1..=3 {
            if stand(w, nx, y - k, nz) {
                return Some(y - k);
            }
            if !free(w, nx, y - k, nz) {
                break;
            }
        }
    }
    None
}

/// 腳在 p 時站的那一格(跳起來、被打飛時往下找 3 格)
pub fn cell_of(w: &World, p: [f32; 3]) -> Option<[i32; 3]> {
    let (x, z) = (p[0].floor() as i32, p[2].floor() as i32);
    let y = (p[1] + 0.05).floor() as i32;
    (0..4).map(|k| y - k).find(|&yy| stand(w, x, yy, z)).map(|yy| [x, yy, z])
}

/// 從 a 走到 b 會不會被結界擋住、會不會踩進村子。at:怪物真正的位置,起點 a 那格用它算(格子中心可能在線的另一邊);
/// None = 不管結界和村子(Boss)
fn warded(w: &World, at: Option<[f32; 2]>, start: [i32; 3], a: [i32; 3], b: [i32; 3]) -> bool {
    let Some(at) = at else { return false };
    let mid = |c: [i32; 3]| [c[0] as f32 + 0.5, c[2] as f32 + 0.5];
    let (p, q) = (if a == start { at } else { mid(a) }, mid(b));
    w.wards.blocks(p, q, b[1] as f32) || crate::mobs::enters(w, [p[0], a[1] as f32, p[1]], [q[0], b[1] as f32, q[1]])
}

fn key(c: [i32; 3]) -> i64 {
    ((c[0] as i64 & 0xfffff) << 40) | ((c[1] as i64 & 0xfffff) << 20) | (c[2] as i64 & 0xfffff)
}

fn h(a: [i32; 3], b: [i32; 3]) -> f32 {
    let (dx, dz) = ((a[0] - b[0]).abs() as f32, (a[2] - b[2]).abs() as f32);
    dx.max(dz) + 0.414 * dx.min(dz)
}

/// 從 a 走到 b 的路(不含 a;最後一格是 b,走不到就是離 b 最近的那格)。None:a 站不住。at 見 `warded`
pub fn find(w: &World, a: [i32; 3], b: [i32; 3], at: Option<[f32; 2]>) -> Option<Vec<[i32; 3]>> {
    search(w, a, b, at, None)
}
/// 村民走的路:不管結界,不下水,盡量不踩田,一次只上下一格(去得了就回得來)。no:不能踩的格子
pub fn find_dry(w: &World, a: [i32; 3], b: [i32; 3], no: &dyn Fn([i32; 3]) -> bool) -> Option<Vec<[i32; 3]>> {
    search(w, a, b, None, Some(no))
}

fn search(w: &World, a: [i32; 3], b: [i32; 3], at: Option<[f32; 2]>, no: Option<&dyn Fn([i32; 3]) -> bool>) -> Option<Vec<[i32; 3]>> {
    let dry = no.is_some();
    if !stand(w, a[0], a[1], a[2]) {
        return None;
    }
    let mut open = BinaryHeap::new();
    // 走到這格花多少、從哪一格來
    let mut seen: HashMap<i64, (f32, [i32; 3])> = HashMap::new();
    seen.insert(key(a), (0.0, a));
    open.push((Reverse((h(a, b) * 16.0) as u32), a));
    let (mut best, mut best_h) = (a, h(a, b) + (a[1] - b[1]).abs() as f32);
    let mut n = 0;
    while let Some((_, c)) = open.pop() {
        if c == b {
            best = c;
            break;
        }
        n += 1;
        if n > NODES {
            break;
        }
        let g = seen[&key(c)].0;
        let ch = h(c, b) + (c[1] - b[1]).abs() as f32;
        if ch < best_h {
            (best, best_h) = (c, ch);
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (nx, nz) = (c[0] + dx, c[2] + dz);
            let ny = if dx != 0 && dz != 0 {
                // 斜著:同一層,兩邊都要空
                let y = c[1];
                if !stand(w, nx, y, nz) || !free(w, c[0] + dx, y, c[2]) || !free(w, c[0] + dx, y + 1, c[2]) || !free(w, c[0], y, c[2] + dz) || !free(w, c[0], y + 1, c[2] + dz) {
                    continue;
                }
                y
            } else {
                match next_y(w, c[0], c[1], c[2], nx, nz) {
                    Some(y) => y,
                    None => continue,
                }
            };
            let nc = [nx, ny, nz];
            if warded(w, at, a, c, nc) || dry && ny < c[1] - 1 || no.is_some_and(|f| f(nc)) {
                continue;
            }
            let mut cost = if dx != 0 && dz != 0 { 1.414 } else { 1.0 };
            if ny > c[1] {
                cost += 1.0;
            }
            if w.get(nx, ny, nz) == WATER {
                if dry {
                    continue;
                }
                cost += 2.0;
            }
            if dry && is_farm(w.get(nx, ny - 1, nz)) {
                cost += 8.0;
            }
            let ng = g + cost;
            if seen.get(&key(nc)).is_none_or(|e| ng < e.0) {
                seen.insert(key(nc), (ng, c));
                open.push((Reverse(((ng + h(nc, b)) * 16.0) as u32), nc));
            }
        }
    }
    let mut out = vec![];
    let mut c = best;
    while c != a {
        out.push(c);
        c = seen[&key(c)].1;
    }
    out.reverse();
    Some(simplify(w, a, out, at, dry))
}

/// 拿掉同一方向、同一層的中間格(怪物直直走過去),只留轉彎和上下的地方
fn simplify(w: &World, a: [i32; 3], p: Vec<[i32; 3]>, at: Option<[f32; 2]>, dry: bool) -> Vec<[i32; 3]> {
    let mut out: Vec<[i32; 3]> = vec![];
    let mut from = a;
    for (i, &c) in p.iter().enumerate() {
        let last = i + 1 == p.len();
        if last {
            out.push(c);
            break;
        }
        let nx = p[i + 1];
        // 下一格能從 from 直直走到(同一層、中間每格都站得住)就跳過 c
        if !straight(w, from, nx) || warded(w, at, a, from, nx) || dry && muddy(w, from, nx) {
            out.push(c);
            from = c;
        }
    }
    out
}

/// a 直直走到 b 會不會踩到水或田
fn muddy(w: &World, a: [i32; 3], b: [i32; 3]) -> bool {
    let (dx, dz) = ((b[0] - a[0]) as f32, (b[2] - a[2]) as f32);
    let n = (dx.hypot(dz) * 3.0).ceil().max(1.0) as i32;
    (0..=n).any(|i| {
        let k = i as f32 / n as f32;
        [(-0.3, -0.3), (-0.3, 0.3), (0.3, -0.3), (0.3, 0.3)].iter().any(|(ox, oz)| {
            let (x, z) = ((a[0] as f32 + 0.5 + dx * k + ox).floor() as i32, (a[2] as f32 + 0.5 + dz * k + oz).floor() as i32);
            w.get(x, a[1], z) == WATER || is_farm(w.get(x, a[1] - 1, z))
        })
    })
}

/// a 到 b 同一層,直線上每一格都站得住(身體寬 0.6,兩邊也看)
pub fn straight(w: &World, a: [i32; 3], b: [i32; 3]) -> bool {
    if a[1] != b[1] {
        return false;
    }
    let (ax, az) = (a[0] as f32 + 0.5, a[2] as f32 + 0.5);
    let (bx, bz) = (b[0] as f32 + 0.5, b[2] as f32 + 0.5);
    let len = (bx - ax).hypot(bz - az);
    let n = (len * 3.0).ceil() as i32;
    let (px, pz) = if len > 0.0 { (-(bz - az) / len * 0.3, (bx - ax) / len * 0.3) } else { (0.0, 0.0) };
    for i in 0..=n {
        let t = if n == 0 { 0.0 } else { i as f32 / n as f32 };
        let (x, z) = (ax + (bx - ax) * t, az + (bz - az) * t);
        for (ox, oz) in [(0.0, 0.0), (px, pz), (-px, -pz)] {
            if !stand(w, (x + ox).floor() as i32, a[1], (z + oz).floor() as i32) {
                return false;
            }
        }
    }
    true
}

/// 直直走得過去嗎(每一步最多爬 1 格、掉 3 格,不碰岩漿、不跨過結界、不踩進村子):可以就不用找路
pub fn direct(w: &World, a: [i32; 3], b: [f32; 3], at: Option<[f32; 2]>) -> bool {
    if at.is_some_and(|at| w.wards.blocks(at, [b[0], b[2]], a[1] as f32)) {
        return false;
    }
    let (ax, az) = (a[0] as f32 + 0.5, a[2] as f32 + 0.5);
    let len = (b[0] - ax).hypot(b[2] - az);
    let n = (len * 2.0).ceil() as i32;
    let mut c = a;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let (x, z) = ((ax + (b[0] - ax) * t).floor() as i32, (az + (b[2] - az) * t).floor() as i32);
        if x == c[0] && z == c[2] {
            continue;
        }
        let from = c;
        if (x - c[0]).abs() + (z - c[2]).abs() > 1 {
            // 斜著跨過格子角:兩條邊有一條走得過去就好
            let ok = [(x, c[2]), (c[0], z)].iter().find_map(|&(mx, mz)| {
                let y1 = next_y(w, c[0], c[1], c[2], mx, mz)?;
                next_y(w, mx, y1, mz, x, z).map(|y2| [x, y2, z])
            });
            match ok {
                Some(nc) => c = nc,
                None => return false,
            }
        } else {
            match next_y(w, c[0], c[1], c[2], x, z) {
                Some(y) => c = [x, y, z],
                None => return false,
            }
        }
        if at.is_some() && crate::mobs::enters(w, from.map(|v| v as f32 + 0.5), c.map(|v| v as f32 + 0.5)) {
            return false;
        }
    }
    true
}
