//! 方塊世界:切成 16 × 64 × 16 的區塊,走到哪載到哪,所以地圖沒有邊界。
//! 這個檔案不依賴 Bevy,邏輯都能用 `cargo test` 測。

use std::collections::HashMap;

use crate::block::{self, AIR, BEDROCK};

pub const CW: i32 = 16; // 區塊寬(x、z)
pub const CH: i32 = 64; // 世界高(y),跟網頁版一樣
pub const CHUNK_LEN: usize = (CW * CH * CW) as usize;

pub type ChunkPos = (i32, i32);

#[derive(Clone)]
pub struct Chunk {
    pub blocks: Vec<u8>,
    /// 玩家改過、還沒存檔。沒改過的區塊不存,下次直接重新生成。
    pub dirty: bool,
}

impl Chunk {
    pub fn empty() -> Self {
        Chunk { blocks: vec![AIR; CHUNK_LEN], dirty: false }
    }

    #[inline]
    pub fn idx(x: i32, y: i32, z: i32) -> usize {
        (y * CW * CW + z * CW + x) as usize
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        self.blocks[Self::idx(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, z: i32, id: u8) {
        self.blocks[Self::idx(x, y, z)] = id;
    }
}

/// 世界座標 → (區塊座標, 區塊內座標)
#[inline]
pub fn split(wx: i32, wz: i32) -> (ChunkPos, i32, i32) {
    ((wx.div_euclid(CW), wz.div_euclid(CW)), wx.rem_euclid(CW), wz.rem_euclid(CW))
}

#[derive(Default)]
pub struct World {
    pub chunks: HashMap<ChunkPos, Chunk>,
}

impl World {
    /// 沒載入的區塊當成實心,物理和網格都不會「掉出去」或多畫一圈邊。
    pub fn get(&self, wx: i32, wy: i32, wz: i32) -> u8 {
        if wy < 0 {
            return BEDROCK;
        }
        if wy >= CH {
            return AIR;
        }
        let (cp, lx, lz) = split(wx, wz);
        match self.chunks.get(&cp) {
            Some(c) => c.get(lx, wy, lz),
            None => BEDROCK,
        }
    }

    /// 改一格。回傳要重畫的區塊(自己,加上貼邊時的鄰居)。
    pub fn set(&mut self, wx: i32, wy: i32, wz: i32, id: u8) -> Vec<ChunkPos> {
        if !(0..CH).contains(&wy) {
            return vec![];
        }
        let (cp, lx, lz) = split(wx, wz);
        let Some(c) = self.chunks.get_mut(&cp) else { return vec![] };
        c.set(lx, wy, lz, id);
        c.dirty = true;
        let mut out = vec![cp];
        if lx == 0 { out.push((cp.0 - 1, cp.1)); }
        if lx == CW - 1 { out.push((cp.0 + 1, cp.1)); }
        if lz == 0 { out.push((cp.0, cp.1 - 1)); }
        if lz == CW - 1 { out.push((cp.0, cp.1 + 1)); }
        out
    }

    pub fn solid(&self, wx: i32, wy: i32, wz: i32) -> bool {
        block::is_solid(self.get(wx, wy, wz))
    }
}
