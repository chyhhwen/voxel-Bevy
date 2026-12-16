//! 玩家碰撞和視線。都是純函式,不依賴 Bevy。

use crate::world::World;

pub const HALF_W: f32 = 0.3; // 玩家寬 0.6
pub const HEIGHT: f32 = 1.8;
pub const EYE: f32 = 1.62;
pub const GRAVITY: f32 = 28.0;
pub const JUMP_V: f32 = 8.6; // 大約跳 1.3 格高

/// 腳底中心在 `p` 的身體,有沒有卡進實心方塊。
pub fn body_hits(w: &World, p: [f32; 3]) -> bool {
    let x0 = (p[0] - HALF_W).floor() as i32;
    let x1 = (p[0] + HALF_W - 1e-4).floor() as i32;
    let y0 = p[1].floor() as i32;
    let y1 = (p[1] + HEIGHT - 1e-4).floor() as i32;
    let z0 = (p[2] - HALF_W).floor() as i32;
    let z1 = (p[2] + HALF_W - 1e-4).floor() as i32;
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                if w.solid(x, y, z) {
                    return true;
                }
            }
        }
    }
    false
}

/// 一軸一軸移動,撞到就停在那一軸。回傳新位置和每一軸有沒有撞到。
/// 每次最多走 0.4 格,速度再快也不會穿牆。
pub fn move_body(w: &World, mut p: [f32; 3], delta: [f32; 3]) -> ([f32; 3], [bool; 3]) {
    let mut hit = [false; 3];
    let steps = (delta.iter().fold(0f32, |m, d| m.max(d.abs())) / 0.4).ceil().max(1.0) as i32;
    for axis in [1, 0, 2] {
        let step = delta[axis] / steps as f32;
        for _ in 0..steps {
            let mut q = p;
            q[axis] += step;
            if body_hits(w, q) {
                hit[axis] = true;
                break;
            }
            p = q;
        }
    }
    (p, hit)
}

pub struct RayHit {
    pub block: [i32; 3],
    /// 打到的那一面朝哪邊,放方塊就放在 block + normal。
    pub normal: [i32; 3],
}

/// 從 `o` 朝 `d`(不用是單位向量)走格子,最遠 `max` 格。
pub fn raycast(w: &World, o: [f32; 3], d: [f32; 3], max: f32) -> Option<RayHit> {
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len == 0.0 {
        return None;
    }
    let d = [d[0] / len, d[1] / len, d[2] / len];
    let mut cell = [o[0].floor() as i32, o[1].floor() as i32, o[2].floor() as i32];
    let mut step = [0i32; 3];
    let mut t_max = [f32::INFINITY; 3];
    let mut t_delta = [f32::INFINITY; 3];
    for i in 0..3 {
        if d[i] > 0.0 {
            step[i] = 1;
            t_max[i] = (cell[i] as f32 + 1.0 - o[i]) / d[i];
            t_delta[i] = 1.0 / d[i];
        } else if d[i] < 0.0 {
            step[i] = -1;
            t_max[i] = (o[i] - cell[i] as f32) / -d[i];
            t_delta[i] = 1.0 / -d[i];
        }
    }
    let mut normal = [0i32; 3];
    let mut t = 0.0;
    while t <= max {
        if w.solid(cell[0], cell[1], cell[2]) && (0..crate::world::CH).contains(&cell[1]) {
            return Some(RayHit { block: cell, normal });
        }
        let i = if t_max[0] < t_max[1] {
            if t_max[0] < t_max[2] { 0 } else { 2 }
        } else if t_max[1] < t_max[2] {
            1
        } else {
            2
        };
        t = t_max[i];
        t_max[i] += t_delta[i];
        cell[i] += step[i];
        normal = [0; 3];
        normal[i] = -step[i];
    }
    None
}
