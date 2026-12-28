//! 方塊世界:切成 16 × 128 × 16 的區塊(地面以上到 y = 63,地底到 y = −64),走到哪載到哪,所以地圖沒有邊界。
//! 液體流動、沙子掉落、草地蔓延也在這裡(照網頁版 liqStep / fallStep / tickGrass)。
//! 這個檔案不依賴 Bevy,邏輯都能用 `cargo test` 測。

use std::collections::{HashMap, HashSet};

use crate::block::*;
use crate::items::{CHEST_SLOTS, Slot};
use crate::ward::Wards;

pub const CW: i32 = 16; // 區塊寬(x、z)
pub const CH: i32 = 64; // 世界頂(最高那格是 CH − 1),跟網頁版一樣
/// 世界底:最低那格,挖不掉。0 以上跟網頁版一樣,0 以下是後來加深的地底
pub const Y0: i32 = -64;
/// 一個區塊幾格
pub const CHUNK_LEN: usize = (CW * (CH - Y0) * CW) as usize;

pub type ChunkPos = (i32, i32);
pub type Cell = (i32, i32, i32);

#[derive(Clone)]
pub struct Chunk {
    pub blocks: Vec<u8>,
    /// 流動中的液體離源頭幾格(0 = 源頭或不是液體),網頁版的 flow
    pub flow: Vec<u8>,
    /// 改過、還沒存檔。沒改過的區塊不存,下次直接重新生成。
    pub dirty: bool,
    /// 箱子裡的東西,用區塊內的格子編號(`Chunk::idx`)找。放了東西才有。
    pub chests: HashMap<u16, Box<[Slot; CHEST_SLOTS]>>,
    /// 耕地和作物格的數字(區塊內格子編號 → 值):作物是長了多少(0..1),耕地是還會濕幾個遊戲小時。
    /// `World::set` 會自己加上、拿掉,種田的規則在 farm.rs
    pub farm: HashMap<u16, f32>,
    /// 這個區塊的田上次算到農場時鐘的第幾小時(區塊沒載入時田不會動,載回來一次補上)
    pub farm_t: f64,
    /// 0 以下改過。沒改過的話存檔、連線都只帶 0 以上,檔案才不會變大;讀的那邊照種子補
    pub deep: bool,
    /// 剛讀進來、0 以下還是空的:`Gen::deepen` 補上才能用
    pub shallow: bool,
}

impl Chunk {
    pub fn empty() -> Self {
        Chunk {
            blocks: vec![AIR; CHUNK_LEN],
            flow: vec![0; CHUNK_LEN],
            dirty: false,
            chests: HashMap::new(),
            farm: HashMap::new(),
            farm_t: -1.0,
            deep: false,
            shallow: false,
        }
    }
    #[inline]
    pub fn idx(x: i32, y: i32, z: i32) -> usize {
        ((y - Y0) * CW * CW + z * CW + x) as usize
    }
    /// `idx` 反過來:格子編號 → 區塊內的 (x, y, z)
    #[inline]
    pub fn cell(i: usize) -> Cell {
        let i = i as i32;
        (i % CW, i / (CW * CW) + Y0, (i / CW) % CW)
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

/// 沒載入的地方和世界底下回傳這個:當成實心,物理和網格都不會「掉出去」或多畫一圈邊
pub const OUTSIDE: u8 = STONE;

#[derive(Default)]
#[derive(bevy::prelude::Resource)]
pub struct World {
    pub chunks: HashMap<ChunkPos, Chunk>,
    /// 要重畫的區塊
    pub remesh: HashSet<ChunkPos>,
    wake_w: HashSet<Cell>,
    wake_l: HashSet<Cell>,
    wake_f: HashSet<Cell>,
    tw: f32,
    tl: f32,
    tf: f32,
    rng: u32,
    /// 放下(true)或拿掉(false)的祠:shrine::tick 拿去改清單
    pub shrine_ev: Vec<([i32; 3], bool)>,
    /// 新放下的被褥(枕頭那格):lodge::tick 拿去等人搬進來
    pub bed_ev: Vec<[i32; 3]>,
    /// 每個區塊裡的結界釘。區塊卸下後還記著(圈有一半在遠處時才不會斷掉),載回來時重新找
    nails: HashMap<ChunkPos, Vec<[i32; 3]>>,
    /// 結界釘連成的線和圈
    pub wards: Wards,
    /// 蓋東西的時候打開:平常鳥居裡的村子一格都不能改(mirror.rs)
    pub free: bool,
    /// 村子的安全區:每個村子的中心 (x, z),第 0 個是起始村子(sites::zones 照村子的清單放;用法見 mobs::safe)
    pub safe: Vec<[f32; 2]>,
}

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
fn open(b: u8) -> bool {
    b == AIR || b == TALL || b == SUSUKI
}
fn falls(b: u8) -> bool {
    b == SAND || b == GRAVEL
}

impl World {
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < Y0 {
            return OUTSIDE;
        }
        if y >= CH {
            return AIR;
        }
        let (cp, lx, lz) = split(x, z);
        match self.chunks.get(&cp) {
            Some(c) => c.get(lx, y, lz),
            None => OUTSIDE,
        }
    }
    pub fn loaded(&self, x: i32, z: i32) -> bool {
        self.chunks.contains_key(&split(x, z).0)
    }
    pub fn flow(&self, (x, y, z): Cell) -> u8 {
        if !(Y0..CH).contains(&y) {
            return 0;
        }
        let (cp, lx, lz) = split(x, z);
        self.chunks.get(&cp).map_or(0, |c| c.flow[Chunk::idx(lx, y, lz)])
    }
    fn set_flow(&mut self, (x, y, z): Cell, f: u8) {
        let (cp, lx, lz) = split(x, z);
        if let Some(c) = self.chunks.get_mut(&cp) {
            c.flow[Chunk::idx(lx, y, lz)] = f;
            c.dirty = true;
            c.deep |= y < 0;
        }
    }

    /// 改一格,記下要重畫的區塊。改到光(透光、發光)時,15 格內的光都可能變,所以重畫周圍九個區塊
    pub fn set(&mut self, x: i32, y: i32, z: i32, id: u8) -> bool {
        if !(Y0..CH).contains(&y) {
            return false;
        }
        let (cp, lx, lz) = split(x, z);
        let Some(c) = self.chunks.get_mut(&cp) else { return false };
        let i = Chunk::idx(lx, y, lz);
        let old = c.blocks[i];
        // 鳥居裡面:只能把燈點亮、開關門
        if !self.free && crate::terrain::beyond(x, z) && (old, id) != (TOURO_OFF, TOURO) && !(is_door(old) && is_door(id)) {
            return false;
        }
        if old != id && (old == SHRINE || id == SHRINE) {
            self.shrine_ev.push(([x, y, z], id == SHRINE));
        }
        if id == BED && old != BED {
            self.bed_ev.push([x, y, z]);
        }
        if old != id && (old == NAIL || id == NAIL) {
            let l = self.nails.entry(cp).or_default();
            l.retain(|c| *c != [x, y, z]);
            if id == NAIL {
                l.push([x, y, z]);
            }
            self.link_nails();
        }
        let Some(c) = self.chunks.get_mut(&cp) else { return false };
        c.blocks[i] = id;
        c.flow[i] = 0;
        c.dirty = true;
        c.deep |= y < 0;
        match (is_farm_cell(old), is_farm_cell(id)) {
            (false, true) => {
                c.farm.insert(i as u16, 0.0);
            }
            (true, false) => {
                c.farm.remove(&(i as u16));
            }
            _ => {}
        }
        let light = pass(old) != pass(id) || emit(old) != emit(id) || sky_pass(old) != sky_pass(id);
        for dz in -1..=1 {
            for dx in -1..=1 {
                let near_x = dx == 0 || (dx < 0 && lx == 0) || (dx > 0 && lx == CW - 1);
                let near_z = dz == 0 || (dz < 0 && lz == 0) || (dz > 0 && lz == CW - 1);
                if light || (near_x && near_z) {
                    self.remesh.insert((cp.0 + dx, cp.1 + dz));
                }
            }
        }
        self.poke((x, y, z));
        true
    }

    /// 耕地、作物格的數字(見 `Chunk::farm`),沒有就是 0
    pub fn farm_v(&self, x: i32, y: i32, z: i32) -> f32 {
        if !(Y0..CH).contains(&y) {
            return 0.0;
        }
        let (cp, lx, lz) = split(x, z);
        self.chunks.get(&cp).and_then(|c| c.farm.get(&(Chunk::idx(lx, y, lz) as u16)).copied()).unwrap_or(0.0)
    }
    pub fn set_farm_v(&mut self, x: i32, y: i32, z: i32, v: f32) {
        if !(Y0..CH).contains(&y) {
            return;
        }
        let (cp, lx, lz) = split(x, z);
        if let Some(c) = self.chunks.get_mut(&cp) {
            let i = Chunk::idx(lx, y, lz);
            if is_farm_cell(c.blocks[i]) {
                c.farm.insert(i as u16, v);
                c.dirty = true;
            }
        }
    }
    /// 載入的區塊裡所有耕地和作物格,和它們離上次算過了幾個小時(順便把區塊的時鐘撥到 now)
    pub fn farm_cells(&mut self, now: f64) -> Vec<(Cell, f32)> {
        let mut out = Vec::new();
        for (cp, c) in self.chunks.iter_mut() {
            if c.farm_t < 0.0 || c.farm.is_empty() {
                c.farm_t = now;
                continue;
            }
            let dh = (now - c.farm_t) as f32;
            if dh <= 0.0 {
                continue;
            }
            c.farm_t = now;
            for &k in c.farm.keys() {
                let (x, y, z) = Chunk::cell(k as usize);
                out.push(((cp.0 * CW + x, y, cp.1 * CW + z), dh));
            }
        }
        out.sort_unstable_by_key(|&(p, _)| p);
        out
    }

    /// 載入的區塊裡正在孵的寵物蛋:位置、哪種蛋、孵了多少
    pub fn eggs(&self) -> Vec<(Cell, u8, f32)> {
        let mut out = Vec::new();
        for (cp, c) in self.chunks.iter() {
            for (&k, &v) in c.farm.iter() {
                let b = c.blocks[k as usize];
                if (22..=24).contains(&b) {
                    let (x, y, z) = Chunk::cell(k as usize);
                    out.push(((cp.0 * CW + x, y, cp.1 * CW + z), b, v));
                }
            }
        }
        out.sort_unstable_by_key(|e| e.0);
        out
    }

    /// 這格的箱子(沒放過東西就給一個空的)。不是箱子回傳 None。改了要記得 `chest_changed`。
    pub fn chest_mut(&mut self, x: i32, y: i32, z: i32) -> Option<&mut [Slot; CHEST_SLOTS]> {
        if !(Y0..CH).contains(&y) || !is_chest(self.get(x, y, z)) {
            return None;
        }
        let (cp, lx, lz) = split(x, z);
        let c = self.chunks.get_mut(&cp)?;
        let s = c.chests.entry(Chunk::idx(lx, y, lz) as u16).or_insert_with(|| Box::new([Slot::EMPTY; CHEST_SLOTS]));
        Some(s)
    }
    /// 箱子的內容改了:區塊要存檔(全空就不留)
    pub fn chest_changed(&mut self, x: i32, y: i32, z: i32) {
        let (cp, lx, lz) = split(x, z);
        if let Some(c) = self.chunks.get_mut(&cp) {
            let i = Chunk::idx(lx, y, lz) as u16;
            if c.chests.get(&i).is_some_and(|s| s.iter().all(Slot::is_empty)) {
                c.chests.remove(&i);
            }
            c.dirty = true;
        }
    }
    /// 拿走這格箱子裡的東西(箱子被打破時)
    pub fn take_chest(&mut self, x: i32, y: i32, z: i32) -> Option<[Slot; CHEST_SLOTS]> {
        if !(Y0..CH).contains(&y) {
            return None;
        }
        let (cp, lx, lz) = split(x, z);
        let c = self.chunks.get_mut(&cp)?;
        let s = c.chests.remove(&(Chunk::idx(lx, y, lz) as u16))?;
        c.dirty = true;
        Some(*s)
    }

    // ---- 液體和掉落的方塊 ----
    fn poke_one(&mut self, p: Cell) {
        if !(Y0..CH).contains(&p.1) {
            return;
        }
        match self.get(p.0, p.1, p.2) {
            WATER => {
                self.wake_w.insert(p);
            }
            LAVA => {
                self.wake_l.insert(p);
            }
            b if falls(b) => {
                self.wake_f.insert(p);
            }
            _ => {}
        }
    }
    /// 這格變了:它和旁邊六格可能要動
    pub fn poke(&mut self, (x, y, z): Cell) {
        self.poke_one((x, y, z));
        for (dx, dz) in SIDES {
            self.poke_one((x + dx, y, z + dz));
        }
        self.poke_one((x, y - 1, z));
        self.poke_one((x, y + 1, z));
    }
    fn link_nails(&mut self) {
        self.wards = Wards::link(self.nails.values().flatten().copied());
    }
    /// 剛放進世界的區塊:找出裡面的結界釘
    pub fn find_nails(&mut self, cp: ChunkPos) {
        let Some(c) = self.chunks.get(&cp) else { return };
        let at = |i: usize| {
            let (x, y, z) = Chunk::cell(i);
            [cp.0 * CW + x, y, cp.1 * CW + z]
        };
        let l: Vec<[i32; 3]> = c.blocks.iter().enumerate().filter(|&(_, &b)| b == NAIL).map(|(i, _)| at(i)).collect();
        let old = self.nails.remove(&cp).unwrap_or_default();
        if l.is_empty() && old.is_empty() {
            return;
        }
        self.nails.insert(cp, l);
        self.link_nails();
    }
    /// 換世界:釘子全部忘掉
    pub fn clear_nails(&mut self) {
        self.nails.clear();
        self.wards = Wards::default();
    }
    /// 剛載入的區塊:流動中的液體要重新檢查源頭還在不在
    pub fn wake_chunk(&mut self, cp: ChunkPos) {
        let Some(c) = self.chunks.get(&cp) else { return };
        // 大部分的區塊沒有在流的水:整片或起來是 0 就不用一格一格看
        if c.flow.iter().fold(0, |a, f| a | f) == 0 {
            return;
        }
        let mut cells = Vec::new();
        for (i, &f) in c.flow.iter().enumerate() {
            if f > 0 && is_liquid(c.blocks[i]) {
                let (x, y, z) = Chunk::cell(i);
                cells.push((cp.0 * CW + x, y, cp.1 * CW + z));
            }
        }
        for p in cells {
            self.poke_one(p);
        }
    }
    pub fn forget_chunk(&mut self, cp: ChunkPos) {
        let gone = |p: &Cell| split(p.0, p.2).0 == cp;
        self.wake_w.retain(|p| !gone(p));
        self.wake_l.retain(|p| !gone(p));
        self.wake_f.retain(|p| !gone(p));
    }

    /// 旁邊的液體看這格:源頭是 0,從上面流下來的也從 0 重新擴散
    fn level(&self, p: Cell, id: u8) -> u8 {
        if p.1 < CH - 1 && self.get(p.0, p.1 + 1, p.2) == id { 0 } else { self.flow(p) }
    }
    /// 這格液體會不會餵給旁邊(源頭,或底下有東西撐著)
    fn spreads(&self, p: Cell, id: u8) -> bool {
        if self.level(p, id) == 0 {
            return true;
        }
        let dn = if p.1 > Y0 { self.get(p.0, p.1 - 1, p.2) } else { STONE };
        !open(dn) && dn != id
    }
    fn liq_set(&mut self, p: Cell, id: u8, f: u8) {
        if self.set(p.0, p.1, p.2, id) {
            self.set_flow(p, f);
        }
    }
    fn liq_step(&mut self, p: Cell, id: u8) {
        let reach = if id == WATER { 4 } else { 2 };
        let (x, y, z) = p;
        let up = if y < CH - 1 { self.get(x, y + 1, z) } else { AIR };
        let dn = if y > Y0 { self.get(x, y - 1, z) } else { STONE };
        if id == LAVA {
            // 岩漿碰到水變火山岩
            let wet = up == WATER || dn == WATER || SIDES.iter().any(|&(dx, dz)| self.get(x + dx, y, z + dz) == WATER);
            if wet {
                self.set(x, y, z, BASALT);
                return;
            }
        }
        let mut f = self.flow(p);
        if f > 0 {
            // 流動中的格子:上面還有在餵,或旁邊有離源頭更近的?
            let mut need = if up == id { 1 } else { 99 };
            if need > 1 {
                for (dx, dz) in SIDES {
                    let q = (x + dx, y, z + dz);
                    if self.get(q.0, q.1, q.2) == id && self.spreads(q, id) {
                        need = need.min(self.level(q, id) + 1);
                    }
                }
            }
            if need > reach {
                self.set(x, y, z, AIR); // 源頭沒了:乾掉
                return;
            }
            if need != f {
                f = need;
                self.set_flow(p, f);
                self.poke(p);
            }
        }
        if y > Y0 && open(dn) {
            self.liq_set((x, y - 1, z), id, 1); // 先往下
            return;
        }
        if y > Y0 && dn == id {
            return; // 往下流進自己:不往旁邊擴散
        }
        let lv = if up == id { 0 } else { f };
        if lv >= reach {
            return;
        }
        for (dx, dz) in SIDES {
            let q = (x + dx, y, z + dz);
            if !self.loaded(q.0, q.2) {
                continue;
            }
            let b = self.get(q.0, q.1, q.2);
            if open(b) {
                self.liq_set(q, id, lv + 1);
            } else if b == id && self.flow(q) > lv + 1 {
                self.set_flow(q, lv + 1);
                self.poke(q);
            }
        }
    }
    /// 沙子和白碎石往下掉一格(可以掉過雜草、水、岩漿)
    fn fall_step(&mut self, (x, y, z): Cell) {
        let b = self.get(x, y, z);
        if !falls(b) || y == Y0 {
            return;
        }
        let dn = self.get(x, y - 1, z);
        if open(dn) || is_liquid(dn) {
            self.set(x, y - 1, z, b);
            self.set(x, y, z, AIR);
        }
    }
    fn run(&mut self, which: u8, cap: usize) {
        let set = match which {
            0 => &mut self.wake_f,
            1 => &mut self.wake_w,
            _ => &mut self.wake_l,
        };
        if set.is_empty() {
            return;
        }
        let mut now: Vec<Cell> = set.drain().collect();
        now.sort(); // 每次順序固定
        let rest = now.split_off(cap.min(now.len()));
        match which {
            0 => self.wake_f.extend(rest),
            1 => self.wake_w.extend(rest),
            _ => self.wake_l.extend(rest),
        }
        for p in now {
            match which {
                0 => self.fall_step(p),
                1 => {
                    if self.get(p.0, p.1, p.2) == WATER {
                        self.liq_step(p, WATER)
                    }
                }
                _ => {
                    if self.get(p.0, p.1, p.2) == LAVA {
                        self.liq_step(p, LAVA)
                    }
                }
            }
        }
    }
    /// 掉落的方塊一秒約 16 格、水一秒 4 步、岩漿一秒 1 步
    pub fn tick_liquids(&mut self, dt: f32) {
        self.tf += dt;
        if self.tf >= 0.06 {
            self.tf = 0.0;
            self.run(0, 1500);
        }
        self.tw += dt;
        if self.tw >= 0.25 {
            self.tw = 0.0;
            self.run(1, 3000);
        }
        self.tl += dt;
        if self.tl >= 1.0 {
            self.tl = 0.0;
            self.run(2, 1500);
        }
    }

    fn rnd(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }

    /// 草地爬到裸露的泥土上、被蓋住的草變回泥土、雜草長出來又消失(冬天消失得快、不長新的)
    pub fn tick_grass(&mut self, dt: f32, winter: bool) {
        if self.chunks.is_empty() {
            return;
        }
        let keys: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        // 網頁版:每 32³ 格每秒查 240 次。只查 0 以上:地底照不到太陽,不長草
        let cells = (CW * CH * CW) as usize;
        let total = (dt * 240.0 * (keys.len() * cells) as f32 / 32768.0).round() as usize;
        for _ in 0..total {
            let cp = keys[(self.rnd() * keys.len() as f32) as usize % keys.len()];
            let i = (self.rnd() * cells as f32) as usize % cells;
            let (x, y, z) = Chunk::cell(Chunk::idx(0, 0, 0) + i);
            let (x, z) = (cp.0 * CW + x, cp.1 * CW + z);
            let b = self.get(x, y, z);
            if b == TALL {
                if self.rnd() < if winter { 0.12 } else { 0.01 } {
                    self.set(x, y, z, AIR);
                }
                continue;
            }
            if b != DIRT && b != GRASS {
                continue;
            }
            let top = y == CH - 1;
            let above = if top { AIR } else { self.get(x, y + 1, z) };
            let opened = !solid(above) || above == GLASS || leafy(above);
            if if b == GRASS { !opened } else { opened && self.grass_near(x, y, z) } {
                self.set(x, y, z, if b == GRASS { DIRT } else { GRASS });
            } else if b == GRASS && above == AIR && !top && !winter && self.rnd() < 0.0015 {
                self.set(x, y + 1, z, TALL);
            }
        }
    }
    fn grass_near(&self, x: i32, y: i32, z: i32) -> bool {
        for dy in -1..=1 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if (dx, dy, dz) != (0, 0, 0) && self.get(x + dx, y + dy, z + dz) == GRASS {
                        return true;
                    }
                }
            }
        }
        false
    }
}
