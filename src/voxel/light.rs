//! 畫一個區塊需要的周圍資料:它和旁邊八個區塊(48 × 128 × 48)的方塊,
//! 再算火把光(照網頁版 spreadLight)和天光。
//! 火把光最多 14 格,所以只看周圍 16 格就夠,不用整個世界一起算。
//! 背景執行緒用這份複本畫網格,主執行緒的世界可以繼續變。

use crate::block::*;
use crate::world::{CH, CW, Chunk, ChunkPos, OUTSIDE, World, Y0};

pub const PAD: i32 = CW; // 往外多帶幾格
pub const PX: i32 = CW + 2 * PAD; // 48
const LAYER: usize = (PX * PX) as usize;
pub const PAD_LEN: usize = LAYER * (CH - Y0) as usize;

pub struct Pad {
    pub cp: ChunkPos,
    /// 方塊;座標 (x, y, z) 從區塊左下角算,x、z 可以是 −16..32
    pub b: Vec<u8>,
    /// 火把光 0–14
    pub torch: Vec<u8>,
    /// 天光 0–255(上面沒擋住是 255,穿過樹葉變暗)
    pub sky: Vec<u8>,
    /// 每一欄最高的實心方塊 y(冬天雪積在那裡),沒有就是 NO_TOP
    pub top: Vec<i8>,
}

const NO_TOP: i8 = i8::MIN;

#[inline]
pub fn pidx(x: i32, y: i32, z: i32) -> usize {
    ((y - Y0) as usize) * LAYER + ((z + PAD) * PX + x + PAD) as usize
}

impl Pad {
    /// 從世界抄出來(光還沒算,要再呼叫 light)。沒載入的區塊當成石頭(那邊的面不畫,載入時再重畫)
    pub fn copy(w: &World, cp: ChunkPos) -> Pad {
        let mut b = vec![OUTSIDE; PAD_LEN];
        for dz in -1..=1 {
            for dx in -1..=1 {
                let Some(c) = w.chunks.get(&(cp.0 + dx, cp.1 + dz)) else { continue };
                for y in Y0..CH {
                    for z in 0..CW {
                        let src = Chunk::idx(0, y, z);
                        let dst = pidx(dx * CW, y, dz * CW + z);
                        b[dst..dst + CW as usize].copy_from_slice(&c.blocks[src..src + CW as usize]);
                    }
                }
            }
        }
        Pad { cp, b, torch: Vec::new(), sky: Vec::new(), top: Vec::new() }
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < Y0 {
            return OUTSIDE;
        }
        if y >= CH {
            return AIR;
        }
        self.b[pidx(x, y, z)]
    }
    #[inline]
    pub fn torch_at(&self, x: i32, y: i32, z: i32) -> f32 {
        if !(Y0..CH).contains(&y) || !(-PAD..CW + PAD).contains(&x) || !(-PAD..CW + PAD).contains(&z) {
            return 0.0;
        }
        self.torch[pidx(x, y, z)] as f32
    }
    #[inline]
    pub fn sky_at(&self, x: i32, y: i32, z: i32) -> f32 {
        if y >= CH {
            return 255.0;
        }
        if y < Y0 || !(-PAD..CW + PAD).contains(&x) || !(-PAD..CW + PAD).contains(&z) {
            return 0.0;
        }
        self.sky[pidx(x, y, z)] as f32
    }
    pub fn top_at(&self, x: i32, z: i32) -> i32 {
        self.top[((z + PAD) * PX + x + PAD) as usize] as i32
    }

    /// 算火把光和天光(在背景執行緒跑)
    pub fn light(&mut self) {
        // ---- 火把光:一格少一級,斜坡和半磚從開口那面照進來但不往外傳 ----
        let mut torch = vec![0u8; PAD_LEN];
        let mut q: Vec<u32> = Vec::new();
        // 先查好 256 種的亮度:一次要看 29 萬格
        let lit: [u8; 256] = std::array::from_fn(|b| emit(b as u8));
        for (i, &b) in self.b.iter().enumerate() {
            let e = lit[b as usize];
            if e > 0 {
                torch[i] = e;
                q.push(i as u32);
            }
        }
        let mut head = 0;
        while head < q.len() {
            let i = q[head] as usize;
            head += 1;
            let lv = torch[i].saturating_sub(1);
            if lv < 1 {
                continue;
            }
            let y = (i / LAYER) as i32 + Y0;
            let r = i % LAYER;
            let (z, x) = ((r / PX as usize) as i32, (r % PX as usize) as i32);
            for d in 0..6 {
                let ni = match d {
                    0 if x < PX - 1 => i + 1,
                    1 if x > 0 => i - 1,
                    2 if y < CH - 1 => i + LAYER,
                    3 if y > Y0 => i - LAYER,
                    4 if z < PX - 1 => i + PX as usize,
                    5 if z > 0 => i - PX as usize,
                    _ => continue,
                };
                let p = pass(self.b[ni]);
                if p == 0 || torch[ni] >= lv || (p == 2 && d == 2) || (p == 3 && d == 3) {
                    continue;
                }
                torch[ni] = lv;
                if p == 1 {
                    q.push(ni as u32);
                }
            }
        }
        self.torch = torch;

        // ---- 天光:從天空往下,碰到不透光的就沒了,穿過樹葉變暗 ----
        let mut sky = vec![0u8; PAD_LEN];
        let mut top = vec![NO_TOP; LAYER];
        for col in 0..LAYER {
            let mut s = 255.0f32;
            for y in (Y0..CH).rev() {
                let i = (y - Y0) as usize * LAYER + col;
                let b = self.b[i];
                if top[col] == NO_TOP && solid(b) {
                    top[col] = y as i8;
                }
                if !sky_pass(b) {
                    s = 0.0;
                } else if leafy(b) {
                    s *= 0.55;
                }
                sky[i] = s as u8;
                // 再下去都是 0,不用看了
                if s == 0.0 && top[col] != NO_TOP {
                    break;
                }
            }
        }
        self.sky = sky;
        self.top = top;
    }
}
