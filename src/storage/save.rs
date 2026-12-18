//! 存檔寫在硬碟,一個改過的區塊一個檔:`saves/<世界>/c_<x>_<z>.bin`。
//! 內容先是方塊,再是液體離源頭幾格,各自用「值、連續幾格」兩個位元組一組壓(跟網頁版 voxelW4 一樣的壓法)。
//! 沒改過的區塊不存,讀不到檔就重新生成。
//! VXC3(第 2 段):VXC2 後面再接箱子:箱子數 u16,每個是格子編號 u16 + 24 格 × (物品 u16、數量 u16、屬性 u32),小端序。
//! VXC4(第 5 段):VXC3 後面再接種田:筆數 u16,每筆是格子編號 u16 + 值 f32(作物長了多少、耕地還濕幾小時),
//! 最後是這個區塊的田算到農場時鐘第幾小時 f64。
//! 第 1 段存的 VXC2、第 2–4 段的 VXC3 照樣讀得進來。骨架版的 VXC1 讀不進來,所以存在另一個資料夾。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use std::collections::HashMap;

use crate::block::is_farm_cell;
use crate::items::{self, BAG, Bag, CHEST_SLOTS, Slot};
use crate::world::{CHUNK_LEN, Chunk, ChunkPos};

const MAGIC: &[u8; 4] = b"VXC4";
const MAGIC3: &[u8; 4] = b"VXC3";
const MAGIC2: &[u8; 4] = b"VXC2";

pub fn chunk_path(dir: &Path, cp: ChunkPos) -> PathBuf {
    dir.join(format!("c_{}_{}.bin", cp.0, cp.1))
}

fn rle(out: &mut Vec<u8>, v: &[u8]) {
    let mut i = 0;
    while i < v.len() {
        let id = v[i];
        let mut run = 1;
        while run < 255 && i + run < v.len() && v[i + run] == id {
            run += 1;
        }
        out.push(id);
        out.push(run as u8);
        i += run;
    }
}

/// 解一段 RLE,剛好 CHUNK_LEN 格就停;回傳內容和用掉幾個位元組
fn unrle(body: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut v = Vec::with_capacity(CHUNK_LEN);
    let mut used = 0;
    while v.len() < CHUNK_LEN {
        let pair = body.get(used..used + 2)?;
        let (id, run) = (pair[0], pair[1] as usize);
        if run == 0 || v.len() + run > CHUNK_LEN {
            return None;
        }
        v.extend(std::iter::repeat_n(id, run));
        used += 2;
    }
    Some((v, used))
}

pub fn encode(c: &Chunk) -> Vec<u8> {
    let mut out = Vec::with_capacity(1024);
    out.extend_from_slice(MAGIC);
    rle(&mut out, &c.blocks);
    rle(&mut out, &c.flow);
    let mut keys: Vec<&u16> = c.chests.keys().collect();
    keys.sort_unstable();
    out.extend_from_slice(&(keys.len() as u16).to_le_bytes());
    for k in keys {
        out.extend_from_slice(&k.to_le_bytes());
        for s in c.chests[k].iter() {
            out.extend_from_slice(&s.id.to_le_bytes());
            out.extend_from_slice(&s.n.to_le_bytes());
            out.extend_from_slice(&s.g.to_le_bytes());
        }
    }
    let mut keys: Vec<(&u16, &f32)> = c.farm.iter().collect();
    keys.sort_unstable_by_key(|k| *k.0);
    out.extend_from_slice(&(keys.len() as u16).to_le_bytes());
    for (k, v) in keys {
        out.extend_from_slice(&k.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&c.farm_t.to_le_bytes());
    out
}

/// 一格:編號不認得或數量超過一組的就當空的(檔案被改壞時也不會塞進怪東西)
fn slot_ok(id: u16, n: u16, g: u32) -> Slot {
    if id == 0 || n == 0 || !items::exists(id) { Slot::EMPTY } else { Slot { id, n: n.min(items::max_stack(id)), g } }
}

pub fn decode(bytes: &[u8]) -> Option<Chunk> {
    let (body, ver) = if let Some(b) = bytes.strip_prefix(MAGIC) {
        (b, 4)
    } else if let Some(b) = bytes.strip_prefix(MAGIC3) {
        (b, 3)
    } else {
        (bytes.strip_prefix(MAGIC2)?, 2)
    };
    let (blocks, n) = unrle(body)?;
    let (flow, m) = unrle(&body[n..])?;
    let mut rest = &body[n + m..];
    let mut chests = HashMap::new();
    let u16_ = |r: &mut &[u8]| -> Option<u16> {
        let (a, b) = r.split_first_chunk::<2>()?;
        *r = b;
        Some(u16::from_le_bytes(*a))
    };
    if ver >= 3 {
        let count = u16_(&mut rest)?;
        for _ in 0..count {
            let k = u16_(&mut rest)?;
            let mut s = Box::new([Slot::EMPTY; CHEST_SLOTS]);
            for q in s.iter_mut() {
                let id = u16_(&mut rest)?;
                let n = u16_(&mut rest)?;
                let (g, r) = rest.split_first_chunk::<4>()?;
                rest = r;
                *q = slot_ok(id, n, u32::from_le_bytes(*g));
            }
            if (k as usize) < CHUNK_LEN {
                chests.insert(k, s);
            }
        }
    }
    let mut farm = HashMap::new();
    let mut farm_t = -1.0;
    if ver >= 4 {
        let count = u16_(&mut rest)?;
        for _ in 0..count {
            let k = u16_(&mut rest)?;
            let (v, r) = rest.split_first_chunk::<4>()?;
            rest = r;
            let v = f32::from_le_bytes(*v);
            if (k as usize) < CHUNK_LEN && v.is_finite() && is_farm_cell(blocks[k as usize]) {
                farm.insert(k, v.clamp(0.0, 24.0));
            }
        }
        let (t, r) = rest.split_first_chunk::<8>()?;
        rest = r;
        farm_t = f64::from_le_bytes(*t);
    }
    // 舊存檔、或檔案裡漏掉的:耕地和作物格都要有一筆
    for (i, &b) in blocks.iter().enumerate() {
        if is_farm_cell(b) {
            farm.entry(i as u16).or_insert(0.0);
        }
    }
    rest.is_empty().then_some(Chunk { blocks, flow, dirty: false, chests, farm, farm_t })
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

/// 玩家和世界狀態,一行文字:x y z 水平角 仰角 快捷欄 第幾天 時間(0..1) 天氣
/// 位置 xyz、面向 yaw pitch、選的格子、第幾天、時間、天氣、血量(第 2 段以前的存檔沒有血量,當成滿的)
pub const STATE_LEN: usize = 10;

pub fn save_player(dir: &Path, v: [f32; STATE_LEN]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let line = v.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(" ");
    fs::write(dir.join("player.txt"), line)
}

pub fn load_player(dir: &Path) -> Option<[f32; STATE_LEN]> {
    let s = fs::read_to_string(dir.join("player.txt")).ok()?;
    let mut v: Vec<f32> = s.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    if v.len() == 9 {
        v.push(crate::mobs::HP_MAX as f32);
    }
    v.try_into().ok()
}

/// 背包:一行一格「物品 數量 屬性」,24 行
pub fn save_bag(dir: &Path, b: &Bag) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let text: String = b.s.iter().map(|s| format!("{} {} {}\n", s.id, s.n, s.g)).collect();
    fs::write(dir.join("bag.txt"), text)
}

pub fn load_bag(dir: &Path) -> Option<Bag> {
    let s = fs::read_to_string(dir.join("bag.txt")).ok()?;
    let mut b = Bag::default();
    for (i, line) in s.lines().take(BAG).enumerate() {
        let v: Vec<u32> = line.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        if let [id, n, g] = v[..] {
            b.s[i] = slot_ok(id as u16, n.min(u16::MAX as u32) as u16, g);
        }
    }
    Some(b)
}

/// 地上的東西:一行一個「物品 數量 屬性 x y z」
pub fn save_drops(dir: &Path, d: &[(Slot, [f32; 3])]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let text: String = d.iter().map(|(s, p)| format!("{} {} {} {} {} {}\n", s.id, s.n, s.g, p[0], p[1], p[2])).collect();
    fs::write(dir.join("drops.txt"), text)
}

pub fn load_drops(dir: &Path) -> Vec<(Slot, [f32; 3])> {
    let Ok(s) = fs::read_to_string(dir.join("drops.txt")) else { return Vec::new() };
    s.lines()
        .filter_map(|line| {
            let t: Vec<&str> = line.split_whitespace().collect();
            let [id, n, g, x, y, z] = t[..] else { return None };
            let q = slot_ok(id.parse().ok()?, n.parse().ok()?, g.parse().ok()?);
            let p = [x.parse().ok()?, y.parse().ok()?, z.parse().ok()?];
            (!q.is_empty() && p.iter().all(|v: &f32| v.is_finite())).then_some((q, p))
        })
        .collect()
}

/// 職業:rpg.rs 的文字格式(一行一項)。沒有這個檔 = 還沒選職業
pub fn save_rpg(dir: &Path, text: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("rpg.txt"), text)
}

pub fn load_rpg(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join("rpg.txt")).ok()
}

/// 種田:farm.rs 的文字格式(農場時鐘、發現的作物、收成數、料理效果)
pub fn save_farm(dir: &Path, text: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("farm.txt"), text)
}

pub fn load_farm(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join("farm.txt")).ok()
}

/// 寵物:pets.rs 的文字格式(圖鑑、金幣、每隻你的寵物)
pub fn save_pets(dir: &Path, text: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("pets.txt"), text)
}

pub fn load_pets(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join("pets.txt")).ok()
}

/// 第 7 段以後的小檔(裝備、金幣、成就……),一個系統一個文字檔
pub fn save_text(dir: &Path, name: &str, text: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(name), text)
}

pub fn load_text(dir: &Path, name: &str) -> Option<String> {
    fs::read_to_string(dir.join(name)).ok()
}
