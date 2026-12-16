//! 地形生成。只看種子和座標,同一個種子永遠生出同一塊地,所以沒改過的區塊不用存檔。

use crate::block::*;
use crate::world::{CH, CW, Chunk, ChunkPos};

/// 整數雜湊 → 0..1。
fn hash(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (z as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 0x0100_0000 as f32
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// 數值雜訊,格子大小 `cell`。
fn value_noise(x: f32, z: f32, cell: f32, seed: u32) -> f32 {
    let (fx, fz) = (x / cell, z / cell);
    let (ix, iz) = (fx.floor() as i32, fz.floor() as i32);
    let (tx, tz) = (smooth(fx - ix as f32), smooth(fz - iz as f32));
    let a = hash(ix, iz, seed);
    let b = hash(ix + 1, iz, seed);
    let c = hash(ix, iz + 1, seed);
    let d = hash(ix + 1, iz + 1, seed);
    let ab = a + (b - a) * tx;
    let cd = c + (d - c) * tx;
    ab + (cd - ab) * tz
}

pub const SEA: i32 = 22; // 這個高度以下的地表是沙

/// 某一欄地表的高度。
pub fn height(wx: i32, wz: i32, seed: u32) -> i32 {
    let (x, z) = (wx as f32, wz as f32);
    let n = value_noise(x, z, 64.0, seed) * 0.6
        + value_noise(x, z, 24.0, seed ^ 0x51) * 0.3
        + value_noise(x, z, 8.0, seed ^ 0xa3) * 0.1;
    (14.0 + n * 26.0) as i32
}

pub fn generate(cp: ChunkPos, seed: u32) -> Chunk {
    let mut c = Chunk::empty();
    let (bx, bz) = (cp.0 * CW, cp.1 * CW);
    for lz in 0..CW {
        for lx in 0..CW {
            let h = height(bx + lx, bz + lz, seed).clamp(1, CH - 10);
            for y in 0..=h {
                let id = if y == 0 {
                    BEDROCK
                } else if y < h - 3 {
                    STONE
                } else if h <= SEA {
                    SAND
                } else if y == h {
                    GRASS
                } else {
                    DIRT
                };
                c.set(lx, y, lz, id);
            }
        }
    }
    // 樹:整棵樹都放在區塊裡面(離邊 2 格),就不用跨區塊寫方塊。
    for lz in 2..CW - 2 {
        for lx in 2..CW - 2 {
            let (wx, wz) = (bx + lx, bz + lz);
            if hash(wx, wz, seed ^ 0x7ee) > 0.985 {
                let h = height(wx, wz, seed).clamp(1, CH - 10);
                if c.get(lx, h, lz) != GRASS {
                    continue;
                }
                let top = h + 5;
                for y in h + 1..top {
                    c.set(lx, y, lz, LOG);
                }
                for y in top - 2..=top {
                    let r = if y == top { 1 } else { 2 };
                    for dz in -r..=r {
                        for dx in -r..=r {
                            if c.get(lx + dx, y, lz + dz) == AIR {
                                c.set(lx + dx, y, lz + dz, LEAVES);
                            }
                        }
                    }
                }
            }
        }
    }
    c
}
