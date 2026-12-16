//! 存檔寫在硬碟,一個改過的區塊一個檔:`saves/<世界>/c_<x>_<z>.bin`。
//! 內容是「方塊編號、連續幾格」兩個位元組一組(跟網頁版 voxelW4 一樣的壓法,只是不轉 base64)。
//! 沒改過的區塊不存,讀不到檔就重新生成。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::world::{CHUNK_LEN, Chunk, ChunkPos};

const MAGIC: &[u8; 4] = b"VXC1";

pub fn chunk_path(dir: &Path, cp: ChunkPos) -> PathBuf {
    dir.join(format!("c_{}_{}.bin", cp.0, cp.1))
}

pub fn encode(c: &Chunk) -> Vec<u8> {
    let mut out = Vec::with_capacity(1024);
    out.extend_from_slice(MAGIC);
    let mut i = 0;
    while i < c.blocks.len() {
        let id = c.blocks[i];
        let mut run = 1;
        while run < 255 && i + run < c.blocks.len() && c.blocks[i + run] == id {
            run += 1;
        }
        out.push(id);
        out.push(run as u8);
        i += run;
    }
    out
}

pub fn decode(bytes: &[u8]) -> Option<Chunk> {
    let body = bytes.strip_prefix(MAGIC)?;
    if body.len() % 2 != 0 {
        return None;
    }
    let mut blocks = Vec::with_capacity(CHUNK_LEN);
    for pair in body.chunks_exact(2) {
        let (id, run) = (pair[0], pair[1] as usize);
        if run == 0 || blocks.len() + run > CHUNK_LEN {
            return None;
        }
        blocks.extend(std::iter::repeat_n(id, run));
    }
    (blocks.len() == CHUNK_LEN).then_some(Chunk { blocks, dirty: false })
}

/// 先寫暫存檔再改名,存到一半當掉也不會留下壞掉的區塊。
pub fn save_chunk(dir: &Path, cp: ChunkPos, c: &Chunk) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = chunk_path(dir, cp);
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, encode(c))?;
    fs::rename(tmp, path)
}

pub fn load_chunk(dir: &Path, cp: ChunkPos) -> Option<Chunk> {
    decode(&fs::read(chunk_path(dir, cp)).ok()?)
}

/// 玩家位置和視角,一行文字:x y z 水平角 仰角 快捷欄
pub fn save_player(dir: &Path, v: [f32; 6]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let line = v.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(" ");
    fs::write(dir.join("player.txt"), line)
}

pub fn load_player(dir: &Path) -> Option<[f32; 6]> {
    let s = fs::read_to_string(dir.join("player.txt")).ok()?;
    let v: Vec<f32> = s.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    v.try_into().ok()
}
