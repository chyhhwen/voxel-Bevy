//! 地形生成,照網頁版 generateWorld 搬過來:起伏的地面、湖、五個地區、礦石、樹、芒草、岩漿池、冰湖、雜草。
//!
//! 網頁版世界是 256×256,出生點在中間 (128, 128)。電腦版地圖沒有邊界,出生點在 (0, 0),
//! 所以這裡的計算都先換成網頁版座標(gx = 世界 x + 128),中間 256×256 那塊的地區、山和火山跟網頁版同一個位置;
//! 地區是一塊一塊的(每塊約 PATCH 格寬),五種輪流出現,隔壁兩塊一定不一樣;
//! 出生點那塊一定是草原,每塊火山中間都有一座火山口。
//!
//! 只看種子和座標:同一個種子永遠生出同一塊地,所以沒改過的區塊不用存檔。
//! 網頁版用 Math.random 放的東西(礦、樹、芒草、池子)這裡改用座標雜湊,結果固定但跟網頁版不會一模一樣。

use crate::block::*;
use crate::sites;
use crate::world::{CH, CW, Cell, Chunk, ChunkPos, Y0};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// 一塊地區大約幾格寬(中心排成格子,再各自偏一點)
pub const PATCH: i32 = 320;
/// 離地區邊界幾格以上才算「在地區深處」(t = 1)
const BLEND: f32 = 50.0;
/// 火山口離中心多遠是火山錐
const CONE: f32 = 46.0;

pub const WATER_LVL: i32 = 21;
/// 世界座標 + OFF = 網頁版座標
pub const OFF: i32 = 128;
const SY: i32 = CH;

pub const REGION_NAMES: [&str; 5] = ["草原", "森林", "砂丘", "火山", "雪山"];

/// 網頁版 valueNoise:0..1 的平滑 2D 雜訊
#[derive(Clone, Copy)]
struct Noise(i32);
impl Noise {
    fn h(&self, x: i32, z: i32) -> f32 {
        let mut n = x.wrapping_mul(374_761_393) ^ z.wrapping_mul(668_265_263) ^ self.0;
        n = (n ^ ((n as u32) >> 13) as i32).wrapping_mul(1_274_126_177);
        ((n ^ ((n as u32) >> 16) as i32) as u32) as f32 / 4_294_967_296.0
    }
    fn at(&self, x: f32, z: f32) -> f32 {
        let (xi, zi) = (x.floor(), z.floor());
        let (mut u, mut v) = (x - xi, z - zi);
        u = u * u * (3.0 - 2.0 * u);
        v = v * v * (3.0 - 2.0 * v);
        let (xi, zi) = (xi as i32, zi as i32);
        let a = self.h(xi, zi);
        let b = self.h(xi + 1, zi);
        let c = self.h(xi, zi + 1);
        let d = self.h(xi + 1, zi + 1);
        a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
    }
    fn fbm(&self, mut x: f32, mut z: f32, oct: u32) -> f32 {
        let (mut v, mut a, mut t) = (0.0, 1.0, 0.0);
        for _ in 0..oct {
            v += self.at(x, z) * a;
            t += a;
            a *= 0.5;
            x *= 2.0;
            z *= 2.0;
        }
        v / t
    }
}

/// 座標雜湊 → 0..1(取代網頁版的 Math.random,salt 分開不同用途)
fn rand(x: i32, y: i32, z: i32, salt: u32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0x6c8e_9cf5)
        ^ (z as u32).wrapping_mul(0xd816_3841)
        ^ salt.wrapping_mul(0x9e37_79b9)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0
}

/// 一連串固定的亂數(網頁版 seeded())
struct Seq(u32);
impl Seq {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64 / 4_294_967_296.0) as f32
    }
}

/// 要挖掉、換成液體的一個池子:每一欄 (gx, gz, 原本的地面高),池面在 level
#[derive(Clone, Debug)]
struct Pool {
    cells: Vec<(i32, i32, i32)>,
    level: i32,
    ice: bool,
    /// 範圍(含外圈),用來挑影響某區塊的池子、避開種樹
    x0: i32,
    x1: i32,
    z0: i32,
    z1: i32,
}

pub struct Gen {
    pub seed: u32,
    nh: Noise,
    nm: Noise,
    nf: Noise,
    rn: Noise,
    shift: f32,
    /// 一塊一塊的排法:五種地區對到 (i + 2j) mod 5 的順序(0 一定是草原)
    perm: [u8; 5],
    /// 每塊火山的岩漿池(第一次用到才算)
    lava_at: Mutex<HashMap<(i32, i32), Arc<Vec<Pool>>>>,
    /// 抽中可能有洞口的區塊:洞口挖掉哪些格(第一次用到才算)
    holes: Mutex<HashMap<ChunkPos, Option<Arc<Vec<Cell>>>>>,
    /// 每一格的地底湖(第一次用到才找)
    lake_at: Mutex<HashMap<(i32, i32), Option<Lake>>>,
    /// 黃泉的大廳在哪(第一次用到才找)
    yomi_at: OnceLock<Option<Yomi>>,
    /// Boss 場地在哪(洞口要避開,第一次用到才算)
    arenas: OnceLock<[Option<[i32; 2]>; 5]>,
    sky: OnceLock<crate::nameless::Spot>,
}

/// 地底湖:世界切成這麼大的格子,每格最多一座
const LAKE_CELL: i32 = 96;
/// 湖往下最深幾格(下面再留兩格石頭)
const LAKE_DEEP: i32 = 5;

/// 一座地底湖(世界座標):一個圓頂的大洞,中間是水,岸邊留一圈可以站的地
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lake {
    pub x: i32,
    pub z: i32,
    /// 水面那一格的 y
    pub level: i32,
    /// 大洞的半徑(水大約到 0.72 倍)
    pub r: f32,
}

/// 黃泉:世界底下只有一座的大廳(半徑、地板那一格的 y),餓者髑髏在這裡
pub const YOMI_R: f32 = 15.0;
pub const YOMI_Y: i32 = -60;
pub struct Yomi {
    /// 大廳中心(世界座標 x, z)
    pub hall: [i32; 2],
    /// 坡道在哪個區塊、挖掉哪些格(區塊內座標)
    pub cp: ChunkPos,
    pub path: Arc<Vec<Cell>>,
    /// 坡道入口的鳥居:兩根柱子站的格(區塊內 x, z)和橫梁的 y
    pub gate: ([(i32, i32); 2], i32),
    /// 從坡底往大廳的方向
    u: (f32, f32),
}

/// 洞穴每 4 格算一次雜訊,中間用內插,比一格一格算快很多
const STEP: i32 = 4;
const LAT: usize = (CW / STEP + 1) as usize;
const LAY: usize = (-Y0 / STEP + 1) as usize;
/// 抽中的區塊比例,抽中了還要地形合適才真的有洞口
const HOLE_P: f32 = 0.06;

/// 冰湖的格子大小(網頁版 256×256 的雪山約有 6 個冰湖,大約每 1,900 欄一個)
const POND_CELL: i32 = 44;

impl Yomi {
    /// 入口鳥居的位置(世界座標 x, z)
    pub fn door(&self) -> [i32; 2] {
        let [a, b] = self.gate.0;
        [self.cp.0 * CW + (a.0 + b.0) / 2, self.cp.1 * CW + (a.1 + b.1) / 2]
    }
}

/// 鳥居裡面的地方(mirror.rs):離出生點很遠的一帶,地形是空的,不長東西、不生怪物、不蓋村子
pub fn beyond(x: i32, z: i32) -> bool {
    (7680..8960).contains(&x) && (-640..640).contains(&z)
}

impl Gen {
    pub fn new(seed: u32) -> Self {
        let s = seed as i32;
        let mut perm = [0u8, 1, 2, 3, 4];
        let mut q = Seq(seed ^ 0x7e9a);
        for k in (2..5).rev() {
            let j = 1 + ((q.next() * k as f32) as usize).min(k - 1);
            perm.swap(k, j);
        }
        let mut g = Gen {
            seed,
            nh: Noise(s),
            nm: Noise(s ^ 0x5bd1_e995u32 as i32),
            nf: Noise(s ^ 0x27d4_eb2f),
            rn: Noise(0x51ed_2701),
            shift: 0.0,
            perm,
            lava_at: Mutex::new(HashMap::new()),
            holes: Mutex::new(HashMap::new()),
            lake_at: Mutex::new(HashMap::new()),
            arenas: OnceLock::new(),
            sky: OnceLock::new(),
            yomi_at: OnceLock::new(),
        };
        // 網頁版:把 256×256 的原始高度排序,讓大約六分之一的地面在水面下
        let mut raw = Vec::with_capacity(256 * 256);
        for z in 0..256 {
            for x in 0..256 {
                raw.push(g.raw(x as f32, z as f32));
            }
        }
        raw.sort_by(|a, b| a.partial_cmp(b).unwrap());
        g.shift = WATER_LVL as f32 - 0.5 - raw[(256.0 * 256.0 * 0.16) as usize];
        g
    }

    /// 第 (i, j) 塊地區:中心(世界座標)和是哪一區。出生點那塊在 (0, 0)、是草原
    pub fn patch(&self, i: i32, j: i32) -> (f32, f32, u8) {
        if i == 0 && j == 0 {
            return (0.0, 0.0, 0);
        }
        let p = PATCH as f32;
        let jx = (rand(i, 0, j, 31, self.seed) - 0.5) * 0.5 * p;
        let jz = (rand(i, 0, j, 32, self.seed) - 0.5) * 0.5 * p;
        (i as f32 * p + jx, j as f32 * p + jz, self.perm[(i + 2 * j).rem_euclid(5) as usize])
    }

    /// 世界座標 (x, z) 在哪一塊:地區、離邊界多深(0–1)、那塊的格子編號
    pub fn patch_at(&self, x: f32, z: f32) -> (u8, f32, (i32, i32)) {
        // 邊界彎彎曲曲:先把座標推歪一點再找最近的中心
        let wx = x + (self.rn.fbm(x / 97.0 + 11.0, z / 97.0, 2) - 0.5) * 110.0;
        let wz = z + (self.rn.fbm(x / 97.0, z / 97.0 + 77.0, 2) - 0.5) * 110.0;
        let p = PATCH as f32;
        let (ci, cj) = ((wx / p).round() as i32, (wz / p).round() as i32);
        let mut best = [(f32::MAX, 0f32, 0f32, 0u8, (0, 0)); 2];
        for j in cj - 1..=cj + 1 {
            for i in ci - 1..=ci + 1 {
                let (cx, cz, r) = self.patch(i, j);
                let d = (wx - cx).powi(2) + (wz - cz).powi(2);
                if d < best[0].0 {
                    best[1] = best[0];
                    best[0] = (d, cx, cz, r, (i, j));
                } else if d < best[1].0 {
                    best[1] = (d, cx, cz, r, (i, j));
                }
            }
        }
        let (a, b) = (best[0], best[1]);
        // 到兩個中心的垂直平分線的距離
        let gap = (b.1 - a.1).hypot(b.2 - a.2).max(1.0);
        let edge = (b.0 - a.0) / (2.0 * gap);
        let t = if b.3 == a.3 { 1.0 } else { (edge / BLEND).clamp(0.0, 1.0) };
        (a.3, t, a.4)
    }

    /// 這塊火山的火山口(網頁版座標)
    fn crater(&self, cell: (i32, i32)) -> (f32, f32) {
        let (cx, cz, _) = self.patch(cell.0, cell.1);
        (cx + OFF as f32, cz + OFF as f32)
    }

    fn raw(&self, x: f32, z: f32) -> f32 {
        (self.nh.fbm(x / 34.0, z / 34.0, 4) - 0.5) * 34.0
            + (self.nm.fbm(x / 52.0 + 9.0, z / 52.0 + 3.0, 3) - 0.5).max(0.0) * 64.0
    }

    /// 地區(0 草原、1 森林、2 砂丘、3 火山、4 雪山)、離地區邊界多深(0–1)
    pub fn region_info(&self, gx: i32, gz: i32) -> (u8, f32) {
        let (r, t, _) = self.patch_at((gx - OFF) as f32, (gz - OFF) as f32);
        (r, t)
    }
    pub fn region_at_world(&self, wx: i32, wz: i32) -> u8 {
        self.region_info(wx + OFF, wz + OFF).0
    }

    /// 地面高度,照地區改形狀(網頁版 regionHeight)
    fn region_height(&self, gx: i32, gz: i32, mut h: f32) -> f32 {
        let mut w = [0f32; 4];
        // 只有這塊的地區,越靠邊越平
        let (r, t, cell) = self.patch_at((gx - OFF) as f32, (gz - OFF) as f32);
        if r == 0 || t <= 0.0 {
            return h;
        }
        w[r as usize - 1] = t;
        let volc = if r == 3 { self.crater(cell) } else { (0.0, 0.0) };
        let (x, z) = (gx as f32, gz as f32);
        let rn = &self.rn;
        if w[0] > 0.0 {
            h += w[0] * (rn.fbm(x / 18.0 + 7.0, z / 18.0, 2) - 0.5) * 8.0; // 森林:凹凸不平
        }
        if w[1] > 0.0 {
            // 砂丘:水面上方的低沙丘
            h += w[1] * (WATER_LVL as f32 + 3.0 + (rn.fbm(x / 14.0, z / 9.0 + 50.0, 2) - 0.5) * 10.0 - h) * 0.75;
        }
        if w[2] > 0.0 {
            // 火山:中間有火山口的錐
            let dv = (x - volc.0).hypot(z - volc.1);
            let cone = (1.0 - dv / CONE).max(0.0);
            h += w[2] * (3.0 + cone.powf(1.4) * 22.0 - (6.0 - dv).max(0.0) * 2.2);
        }
        if w[3] > 0.0 {
            h += w[3] * (5.0 + (rn.fbm(x / 26.0 + 90.0, z / 26.0, 3) - 0.38).max(0.0) * 70.0); // 雪山:山峰
        }
        h
    }

    /// 某一欄(網頁版座標)地面的高度
    pub fn height_g(&self, gx: i32, gz: i32) -> i32 {
        let (x, z) = (gx as f32, gz as f32);
        let mut h = self.region_height(gx, gz, self.raw(x, z) + self.shift);
        // 出生點附近保持乾燥平緩
        let d = (x - OFF as f32).hypot(z - OFF as f32) / 26.0;
        if d < 1.0 {
            let w = (1.0 - d) * (1.0 - d);
            h += (h.max(WATER_LVL as f32 + 3.0) - h) * w;
            h += (WATER_LVL as f32 + 4.0 - h) * w * 0.35;
        }
        h.clamp(6.0, (SY - 14) as f32).round() as i32
    }

    /// 地表那一格本來是什麼(還沒放樹和池子)
    fn top_block(&self, gx: i32, gz: i32, h: i32, r: u8) -> u8 {
        let shore = h <= WATER_LVL + 1;
        if shore && r != 3 {
            return SAND;
        }
        let top = match r {
            2 => SAND,
            3 => BASALT,
            4 => SNOWB,
            _ => GRASS,
        };
        if r == 3 && h > WATER_LVL + 1 && self.magma(gx, gz) {
            return MAGMA;
        }
        top
    }
    fn magma(&self, gx: i32, gz: i32) -> bool {
        let (x, z) = (gx as f32, gz as f32);
        let v = self.crater(self.patch_at((gx - OFF) as f32, (gz - OFF) as f32).2);
        (x - v.0).hypot(z - v.1) < 6.5 || self.rn.fbm(x / 7.0 + 200.0, z / 7.0, 2) > 0.7
    }

    /// 礦石:緋緋色金只在 −32 以下,越深越多,到最底 0.3%。鑽石只在很深的地方,鐵大多在深處,煤到處都有。0 以下鑽石從 0.04% 往下慢慢多到 0.2%,整塊大約是 0 以上的兩倍
    fn ore(&self, gx: i32, y: i32, gz: i32) -> u8 {
        let r = rand(gx, y, gz, 1, self.seed);
        // 從 0–1 的另一頭取,才不會動到其他礦的位置
        if r > 1.0 - 0.003 * ((-32 - y) as f32 / 32.0).max(0.0) {
            return HIHI;
        }
        let deep = 0.0004 + 0.0016 * y as f32 / Y0 as f32;
        if r < if y < 0 { deep } else if y < 5 { 0.014 } else { 0.0 } {
            DIAMOND
        } else if r < if y < 12 { 0.05 } else { 0.012 } {
            IRON
        } else if r < 0.09 {
            COAL
        } else {
            STONE
        }
    }

    /// 池子:陷進地裡,池面那一層周圍都是岩石。ok_top 決定哪些地表可以挖
    fn pool(&self, cx: i32, cz: i32, r: i32, steep: i32, region: u8, ok_top: &dyn Fn(u8) -> bool, ice: bool) -> Option<Pool> {
        let l = self.height_g(cx, cz);
        let mut cells = Vec::new();
        for dz in -r - 1..=r + 1 {
            for dx in -r - 1..=r + 1 {
                let (x, z) = (cx + dx, cz + dz);
                if self.region_info(x, z).0 != region {
                    return None;
                }
                let t = self.height_g(x, z);
                if t < l || t > l + steep || !ok_top(self.top_block(x, z, t, region)) {
                    return None;
                }
                let lim = if ice { r * r + 1 } else { r * r };
                if dx * dx + dz * dz <= lim {
                    cells.push((x, z, t));
                }
            }
        }
        Some(Pool { cells, level: l, ice, x0: cx - r - 1, x1: cx + r + 1, z0: cz - r - 1, z1: cz + r + 1 })
    }

    /// 火山:火山口一個岩漿湖,山坡上幾個小池(每塊火山第一次用到時算)
    fn lava_pools(&self, volc: (f32, f32), salt: u32) -> Vec<Pool> {
        let rock = |b: u8| b == BASALT || b == MAGMA;
        let mut made: Vec<Pool> = Vec::new();
        let (vx, vz) = (volc.0 as i32, volc.1 as i32);
        let mut low = Vec::new();
        for z in vz - 5..=vz + 5 {
            for x in vx - 5..=vx + 5 {
                low.push((self.height_g(x, z), x, z));
            }
        }
        low.sort_by_key(|e| e.0); // 穩定排序,同高時照加入順序,跟網頁版一樣
        'crater: for r in [3, 2, 1] {
            for &(_, x, z) in low.iter().take(12) {
                if let Some(p) = self.pool(x, z, r, 10, 3, &rock, false) {
                    made.push(p);
                    break 'crater;
                }
            }
        }
        let mut rng = Seq(salt);
        let mut centers: Vec<(i32, i32)> = made.iter().map(|p| ((p.x0 + p.x1) / 2, (p.z0 + p.z1) / 2)).collect();
        for _ in 0..400 {
            if made.len() >= 6 {
                break;
            }
            let a = rng.next() * std::f32::consts::TAU;
            let d = 10.0 + rng.next() * 30.0;
            let x = (volc.0 + a.cos() * d).round() as i32;
            let z = (volc.1 + a.sin() * d).round() as i32;
            let r = 1 + (rng.next() * 2.0) as i32;
            if centers.iter().any(|&(px, pz)| ((x - px) as f32).hypot((z - pz) as f32) < 9.0) {
                continue;
            }
            if let Some(p) = self.pool(x, z, r, 2, 3, &rock, false) {
                centers.push((x, z));
                made.push(p);
            }
        }
        made
    }

    /// 這塊火山的岩漿池(算過就記著)
    fn lava_of(&self, cell: (i32, i32)) -> Arc<Vec<Pool>> {
        if let Some(v) = self.lava_at.lock().unwrap().get(&cell) {
            return v.clone();
        }
        let salt = self.seed ^ 0x1a7a ^ (cell.0 as u32).wrapping_mul(0x9e37_79b9) ^ (cell.1 as u32).wrapping_mul(0x85eb_ca6b);
        let v = Arc::new(self.lava_pools(self.crater(cell), salt));
        self.lava_at.lock().unwrap().insert(cell, v.clone());
        v
    }

    /// 影響這個範圍(網頁版座標)的岩漿池
    fn lava_near(&self, gx0: i32, gz0: i32) -> Vec<Pool> {
        let hit = |p: &&Pool| p.x1 >= gx0 - 1 && p.x0 <= gx0 + CW && p.z1 >= gz0 - 1 && p.z0 <= gz0 + CW;
        let p = PATCH as f32;
        let (x, z) = ((gx0 - OFF) as f32, (gz0 - OFF) as f32);
        let mut out = Vec::new();
        for j in ((z - 140.0) / p).round() as i32..=((z + 140.0) / p).round() as i32 {
            for i in ((x - 140.0) / p).round() as i32..=((x + 140.0) / p).round() as i32 {
                let (cx, cz, r) = self.patch(i, j);
                if r != 3 || (cx - x).abs() > CONE + 40.0 || (cz - z).abs() > CONE + 40.0 {
                    continue;
                }
                out.extend(self.lava_of((i, j)).iter().filter(hit).cloned());
            }
        }
        out
    }

    /// 雪山的冰湖:每 44×44 一格最多一個,位置由雜湊決定
    fn ice_pond(&self, cellx: i32, cellz: i32) -> Option<Pool> {
        let x = cellx * POND_CELL + 4 + (rand(cellx, 0, cellz, 7, self.seed) * (POND_CELL - 8) as f32) as i32;
        let z = cellz * POND_CELL + 4 + (rand(cellx, 0, cellz, 8, self.seed) * (POND_CELL - 8) as f32) as i32;
        if self.region_info(x, z).0 != 4 || rand(cellx, 0, cellz, 9, self.seed) > 0.75 {
            return None;
        }
        let snow = |b: u8| b == SNOWB;
        let r = 2 + (rand(cellx, 0, cellz, 10, self.seed) * 2.0) as i32;
        self.pool(x, z, r, 4, 4, &snow, true).or_else(|| self.pool(x, z, 1, 4, 4, &snow, true))
    }

    /// 平滑的 3D 雜訊 0..1(洞穴用)
    fn noise3(&self, x: f32, y: f32, z: f32, salt: u32) -> f32 {
        let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
        let s = |t: f32| t * t * (3.0 - 2.0 * t);
        let (u, v, w) = (s(x - xi), s(y - yi), s(z - zi));
        let (xi, yi, zi) = (xi as i32, yi as i32, zi as i32);
        let h = |a: i32, b: i32, c: i32| rand(xi + a, yi + b, zi + c, salt, self.seed);
        let m = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let side = |c: i32| m(m(h(0, 0, c), h(1, 0, c), u), m(h(0, 1, c), h(1, 1, c), u), v);
        m(side(0), side(1), w)
    }

    /// 這個區塊 0 以下哪些格是洞穴。兩片彎彎曲曲的面交叉的地方就是一條通道,所以到處都連得起來;越深越寬
    fn caves(&self, cp: ChunkPos, mut f: impl FnMut(i32, i32, i32)) {
        let mut n = [[[[0f32; LAT]; LAT]; LAY]; 2];
        for (k, n) in n.iter_mut().enumerate() {
            for (j, n) in n.iter_mut().enumerate() {
                for (l, n) in n.iter_mut().enumerate() {
                    for (i, n) in n.iter_mut().enumerate() {
                        let at = |c: i32, i: usize| (c * CW + i as i32 * STEP) as f32 / 18.0;
                        *n = self.noise3(at(cp.0, i), (Y0 + j as i32 * STEP) as f32 / 11.0, at(cp.1, l), 41 + k as u32) - 0.5;
                    }
                }
            }
        }
        // 通道多寬:靠近 0 和世界底收起來
        let width = |y: i32| {
            let d = y as f32 / Y0 as f32;
            let end = ((-3 - y) as f32 / 8.0).min((y - Y0 - 1) as f32 / 5.0).clamp(0.0, 1.0);
            (0.05 + 0.035 * d) * end
        };
        for j in 0..LAY - 1 {
            for l in 0..LAT - 1 {
                for i in 0..LAT - 1 {
                    // 八個角都在同一邊、離得夠遠:這 4×4×4 不會有洞
                    let near = |n: &[[[f32; LAT]; LAT]; LAY]| {
                        let c = [n[j][l][i], n[j][l][i + 1], n[j][l + 1][i], n[j][l + 1][i + 1], n[j + 1][l][i], n[j + 1][l][i + 1], n[j + 1][l + 1][i], n[j + 1][l + 1][i + 1]];
                        let none = c.iter().all(|&v| v > 0.085) || c.iter().all(|&v| v < -0.085);
                        (!none).then_some(c)
                    };
                    let (Some(a), Some(b)) = (near(&n[0]), near(&n[1])) else { continue };
                    for dy in 0..STEP {
                        let y = Y0 + j as i32 * STEP + dy;
                        let wide = width(y);
                        for dz in 0..STEP {
                            for dx in 0..STEP {
                                let (u, v, w) = (dx as f32 / STEP as f32, dy as f32 / STEP as f32, dz as f32 / STEP as f32);
                                let m = |a: f32, b: f32, t: f32| a + (b - a) * t;
                                let tri = |c: &[f32; 8]| m(m(m(c[0], c[1], u), m(c[2], c[3], u), w), m(m(c[4], c[5], u), m(c[6], c[7], u), w), v);
                                if tri(&a).abs() < wide && tri(&b).abs() < wide {
                                    f(i as i32 * STEP + dx, y, l as i32 * STEP + dz);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// 第 (i, j) 格的地底湖(抽中八成,還要找得到跟洞穴相通的地方)
    fn lake(&self, i: i32, j: i32) -> Option<Lake> {
        let r = |salt: u32| rand(i, 2, j, salt, self.seed);
        if r(51) > 0.8 {
            return None;
        }
        if let Some(l) = self.lake_at.lock().unwrap().get(&(i, j)) {
            return *l;
        }
        // 試幾個地方,挑岸邊有洞穴通進來的;都沒有就這格沒有湖
        let l = (0..16u32).find_map(|k| {
            let r = |salt: u32| rand(i, 3 + k as i32, j, salt, self.seed);
            let at = |c: i32, salt: u32| c * LAKE_CELL + 18 + (r(salt) * (LAKE_CELL - 36) as f32) as i32;
            let l = Lake { x: at(i, 52), z: at(j, 53), level: -16 - (r(54) * 34.0) as i32, r: 10.0 + r(55) * 4.0 };
            let (w, y) = (0.05 + 0.035 * l.level as f32 / Y0 as f32, l.level + 2);
            let cave = |x: i32, z: i32| (0..2).all(|k| (self.noise3(x as f32 / 18.0, y as f32 / 11.0, z as f32 / 18.0, 41 + k) - 0.5).abs() < w * 0.7);
            // 洞口的通道不能從湖裡穿過去
            let (cx, cz) = (l.x.div_euclid(CW), l.z.div_euclid(CW));
            if (-2..=2).any(|b| (-2..=2).any(|a| self.hole((cx + a, cz + b)).is_some())) {
                return None;
            }
            (0..48)
                .any(|a| {
                    let (s, c) = (a as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
                    // 沿著這個方向找到大洞的邊:裡外都是洞穴才算通
                    let p = |d: f32| (l.x + (c * d) as i32, l.z + (s * d) as i32);
                    let edge = (4..24).map(|d| d as f32).find(|&d| self.lake_q(&l, p(d).0, p(d).1) >= 1.0).unwrap_or(24.0);
                    [-1.0, 0.0, 1.0, 2.0, 3.0].iter().all(|&k| cave(p(edge + k).0, p(edge + k).1))
                })
                .then_some(l)
        });
        self.lake_at.lock().unwrap().insert((i, j), l);
        l
    }
    /// 中心離 (x, z) dist 格內的地底湖,近的先
    pub fn lakes(&self, x: i32, z: i32, dist: i32) -> Vec<Lake> {
        let c = |v: i32| v.div_euclid(LAKE_CELL);
        let far = |l: &Lake| ((l.x - x) as f32).hypot((l.z - z) as f32);
        let mut out: Vec<Lake> = (c(z - dist)..=c(z + dist)).flat_map(|j| (c(x - dist)..=c(x + dist)).filter_map(move |i| self.lake(i, j))).filter(|l| far(l) <= dist as f32).collect();
        out.sort_by(|a, b| far(a).total_cmp(&far(b)));
        out
    }
    /// 世界座標 (x, z) 離湖中心多遠(1 = 大洞的邊)。邊歪歪扭扭的,才不會是正圓
    fn lake_q(&self, l: &Lake, x: i32, z: i32) -> f32 {
        let d = ((x - l.x) as f32).hypot((z - l.z) as f32);
        d * (0.84 + 0.32 * self.nf.at(x as f32 / 5.0 + 300.0, z as f32 / 5.0)) / l.r
    }

    /// 黃泉:整個世界一座,離出生點最近、蓋得下的地方。一條繞圈的坡道(黃泉比良坂)從地面通到最底下,
    /// 坡底一條短短的通道接到大廳
    pub fn yomi(&self) -> Option<&Yomi> {
        self.yomi_at
            .get_or_init(|| {
                (7..64).find_map(|ring: i32| {
                    let mut at: Vec<ChunkPos> = (-ring..=ring).flat_map(|b| (-ring..=ring).map(move |a| (a, b))).filter(|c| c.0.abs().max(c.1.abs()) == ring).collect();
                    at.sort_by_key(|c| (c.0 * c.0 + c.1 * c.1, *c));
                    at.into_iter().find_map(|cp| self.dig_yomi(cp))
                })
            })
            .as_ref()
    }
    fn dig_yomi(&self, cp: ChunkPos) -> Option<Yomi> {
        let near = |k: i32| (-k..=k).any(|b| (-k..=k).any(|a| self.hole((cp.0 + a, cp.1 + b)).is_some()));
        let (mx, mz) = (cp.0 * CW + 8, cp.1 * CW + 8);
        if near(1) || !self.lakes(mx, mz, 70).is_empty() {
            return None;
        }
        let hs = self.hole_ground(cp)?;
        let (path, u, gate) = self.spiral(cp, &hs, None)?;
        // 大廳在坡底往外 34 格
        let hall = [mx + (u.0 * 34.0).round() as i32, mz + (u.1 * 34.0).round() as i32];
        // 大廳碰不到別的洞口的通道
        let (hx, hz) = (hall[0].div_euclid(CW), hall[1].div_euclid(CW));
        if (-2..=2).any(|b| (-2..=2).any(|a| self.hole((hx + a, hz + b)).is_some())) {
            return None;
        }
        Some(Yomi { hall, cp, path: Arc::new(path), gate, u })
    }

    /// 這個區塊的洞口:從地面繞圈往下走到洞穴的通道,回傳要挖掉的格(區塊內座標)。
    /// 整條都在同一個區塊裡,所以旁邊是加深以前存的區塊也不會被切一半
    pub fn hole(&self, cp: ChunkPos) -> Option<Arc<Vec<Cell>>> {
        if rand(cp.0, 0, cp.1, 43, self.seed) >= HOLE_P {
            return None;
        }
        if let Some(h) = self.holes.lock().unwrap().get(&cp) {
            return h.clone();
        }
        let h = self.dig_hole(cp).map(Arc::new);
        self.holes.lock().unwrap().insert(cp, h.clone());
        h
    }
    /// 這個區塊要挖的坡道:洞口,或黃泉比良坂
    pub fn shaft(&self, cp: ChunkPos) -> Option<Arc<Vec<Cell>>> {
        match self.yomi() {
            Some(y) if y.cp == cp => Some(y.path.clone()),
            _ => self.hole(cp),
        }
    }
    fn dig_hole(&self, cp: ChunkPos) -> Option<Vec<Cell>> {
        let hs = self.hole_ground(cp)?;
        let mut cave = std::collections::HashSet::new();
        self.caves(cp, |x, y, z| {
            cave.insert((x, y, z));
        });
        self.spiral(cp, &hs, Some(&cave)).map(|s| s.0)
    }
    /// 無名神社在哪(第一次問才算,約 10 毫秒)
    pub fn nameless(&self) -> crate::nameless::Spot {
        *self.sky.get_or_init(|| crate::nameless::find(self, self.arenas.get_or_init(|| sites::arena_targets(self))))
    }
    /// 這個區塊的地面適合挖洞口嗎(適合就回傳每一欄的高度)
    fn hole_ground(&self, cp: ChunkPos) -> Option<[[i32; 16]; 16]> {
        // 離出生點、村子、地城、Boss 場地遠一點
        let (mx, mz) = ((cp.0 * CW + 8) as f32, (cp.1 * CW + 8) as f32);
        let arenas = self.arenas.get_or_init(|| sites::arena_targets(self));
        let far = |x: i32, z: i32, r: i32| (x as f32 - mx).hypot(z as f32 - mz) > r as f32 + 20.0;
        if !far(0, 0, crate::build::VILLAGE_R) || !sites::near(self.seed, arenas, mx, mz, 150.0).iter().all(|s| far(s.x, s.z, s.reach())) {
            return None;
        }
        // 地面要平緩、不靠水、沒有池子
        let (gx0, gz0) = (cp.0 * CW + OFF, cp.1 * CW + OFF);
        let mut hs = [[0i32; 16]; 16];
        for lz in 0..CW {
            for lx in 0..CW {
                hs[lz as usize][lx as usize] = self.height_g(gx0 + lx, gz0 + lz);
            }
        }
        let all = || hs.iter().flatten();
        let (lo, hi) = (*all().min()?, *all().max()?);
        if lo <= WATER_LVL + 1 || hi - lo > 6 || !self.pools(gx0, gz0).is_empty() {
            return None;
        }
        Some(hs)
    }
    /// 繞著區塊中間轉、每走兩格往下一格的坡道。cave:碰到這些洞穴就停(碰不到就 None);沒給就一直到黃泉的地板。
    /// 回傳挖掉的格、坡底往外的方向、入口鳥居
    #[allow(clippy::type_complexity)]
    fn spiral(&self, cp: ChunkPos, hs: &[[i32; 16]; 16], cave: Option<&std::collections::HashSet<Cell>>) -> Option<(Vec<Cell>, (f32, f32), ([(i32, i32); 2], i32))> {
        let r = |salt: u32| rand(cp.0, 1, cp.1, salt, self.seed);
        let (turn, spin) = (r(44) * std::f32::consts::TAU, if r(45) < 0.5 { 1.0 } else { -1.0 });
        let (big, wide) = (4.4f32, 1.9f32);
        let at = |s: f32| {
            let a = turn + spin * s / big;
            (7.5 + big * a.cos(), 7.5 + big * a.sin())
        };
        let (sx, sz) = at(0.0);
        let top = hs[sz.round() as usize][sx.round() as usize] + 1;
        let mut out = std::collections::BTreeSet::new();
        let mut met = None;
        let mut end = 0.0;
        for k in 0..600 {
            let s = k as f32 * 0.5;
            let mut y = top - (s / 2.0) as i32;
            if cave.is_none() && y <= YOMI_Y + 1 {
                (y, met) = (YOMI_Y + 1, met.or(Some(s)));
            }
            if y < Y0 + 4 || met.is_some_and(|m| s > m + 2.0) {
                break;
            }
            end = s;
            let (px, pz) = at(s);
            for lz in 0..CW {
                for lx in 0..CW {
                    if (lx as f32 - px).hypot(lz as f32 - pz) > wide {
                        continue;
                    }
                    // 頭上四格;離地面不到兩格厚的就整個打開
                    let h = hs[lz as usize][lx as usize];
                    let up = if h - (y + 3) < 3 { h.max(y + 3) } else { y + 3 };
                    for yy in y..=up {
                        out.insert((lx, yy, lz));
                        if met.is_none() && y < -10 && yy <= y + 1 && cave.is_some_and(|c| c.contains(&(lx, yy, lz))) {
                            met = Some(s);
                        }
                    }
                }
            }
        }
        // 鳥居跨在入口上:一根在繞圈的裡面、一根在外面
        let post = |r: f32| ((7.5 + r * turn.cos()).round() as i32, (7.5 + r * turn.sin()).round() as i32);
        let posts = [post(big - 2.8), post(big + 2.8)];
        let gate = (posts, posts.iter().map(|p| hs[p.1 as usize][p.0 as usize]).max()? + 5);
        let a = turn + spin * end / big;
        met.map(|_| (out.into_iter().collect(), (a.cos(), a.sin()), gate))
    }

    /// 影響這個區塊(網頁版座標)的池子
    fn pools(&self, gx0: i32, gz0: i32) -> Vec<Pool> {
        let mut pools: Vec<Pool> = self.lava_near(gx0, gz0);
        for cz in (gz0 - 6).div_euclid(POND_CELL)..=(gz0 + CW + 6).div_euclid(POND_CELL) {
            for cx in (gx0 - 6).div_euclid(POND_CELL)..=(gx0 + CW + 6).div_euclid(POND_CELL) {
                if let Some(p) = self.ice_pond(cx, cz) {
                    if p.x1 >= gx0 - 1 && p.x0 <= gx0 + CW && p.z1 >= gz0 - 1 && p.z0 <= gz0 + CW {
                        pools.push(p);
                    }
                }
            }
        }
        pools
    }

    /// 0 以下的地底(礦、洞穴):只看種子,跟 0 以上有什麼無關,所以加深以前的存檔也接得上
    pub fn deepen(&self, cp: ChunkPos, c: &mut Chunk) {
        c.shallow = false;
        if beyond(cp.0 * CW, cp.1 * CW) {
            return;
        }
        let (gx0, gz0) = (cp.0 * CW + OFF, cp.1 * CW + OFF);
        for y in Y0..0 {
            for lz in 0..CW {
                for lx in 0..CW {
                    c.set(lx, y, lz, self.ore(gx0 + lx, y, gz0 + lz));
                }
            }
        }
        // 湖:每一欄先算離中心多遠
        let (wx, wz) = (cp.0 * CW, cp.1 * CW);
        let mut near: Vec<(i32, i32, i32, f32, f32)> = Vec::new();
        for l in self.lakes(wx + 8, wz + 8, 32) {
            for lz in 0..CW {
                for lx in 0..CW {
                    let q = self.lake_q(&l, wx + lx, wz + lz);
                    if q < 1.0 + 2.5 / l.r {
                        near.push((lx, lz, l.level, q, l.r));
                    }
                }
            }
        }
        // 湖水周圍和下面不能有洞,水才不會漏光
        let mut keep = [[(0, 0); CW as usize]; CW as usize];
        for &(lx, lz, level, ..) in &near {
            keep[lz as usize][lx as usize] = (level - LAKE_DEEP - 1, level);
        }
        // 黃泉大廳的地板下面也不挖洞
        let hall = self.yomi().map(|y| y.hall).filter(|h| (h[0] - wx - 8).abs() < 30 && (h[1] - wz - 8).abs() < 30);
        let from = |x: i32, z: i32| hall.map_or(f32::MAX, |h| ((wx + x - h[0]) as f32).hypot((wz + z - h[1]) as f32));
        self.caves(cp, |x, y, z| {
            let (lo, hi) = keep[z as usize][x as usize];
            if y <= YOMI_Y && from(x, z) < YOMI_R + 2.5 {
                return;
            }
            if hi == 0 || !(lo..=hi).contains(&y) {
                c.set(x, y, z, AIR);
            }
        });
        for &(x, z, level, q, r) in near.iter().filter(|n| n.3 < 1.0) {
            for y in level + 1..=level + 2 + ((1.0 - q * q).sqrt() * r * 0.5) as i32 {
                c.set(x, y, z, AIR);
            }
            let w = 1.0 - (q / 0.72).powi(2);
            if w > 0.0 {
                // 岸邊兩格深,中間最深:到處都釣得到魚
                for y in level - 1 - (w * (LAKE_DEEP - 1) as f32) as i32..=level {
                    c.set(x, y, z, WATER);
                }
            }
        }
        for &(x, y, z) in self.shaft(cp).iter().flat_map(|h| h.iter()).filter(|p| p.1 < 0) {
            c.set(x, y, z, AIR);
        }
        if let Some(q) = self.yomi() {
            self.slope_floor(q, cp, c, Y0..0);
            // 坡底到大廳的通道:寬 3 格、高 4 格,石板地
            for lz in 0..CW {
                for lx in 0..CW {
                    let (dx, dz) = ((wx + lx - q.cp.0 * CW - 8) as f32 + 0.5, (wz + lz - q.cp.1 * CW - 8) as f32 + 0.5);
                    let (along, side) = (dx * q.u.0 + dz * q.u.1, dx * q.u.1 - dz * q.u.0);
                    if (3.5..34.0 - YOMI_R + 1.5).contains(&along) && side.abs() < 1.7 {
                        c.set(lx, YOMI_Y, lz, PAVING);
                        (1..=4).for_each(|h| c.set(lx, YOMI_Y + h, lz, AIR));
                    }
                }
            }
        }
        if let Some(h) = hall {
            crate::arena::yomi_hall(c, wx - h[0], wz - h[1]);
        }
        c.shallow = false;
    }

    /// 黃泉比良坂的地板鋪石板(洞穴從下面穿過去的地方也補起來)。只動高度在 ys 裡的
    fn slope_floor(&self, q: &Yomi, cp: ChunkPos, c: &mut Chunk, ys: std::ops::Range<i32>) {
        if q.cp != cp {
            return;
        }
        for &(x, y, z) in q.path.iter().filter(|p| ys.contains(&(p.1 - 1))) {
            if q.path.binary_search(&(x, y - 1, z)).is_err() {
                c.set(x, y - 1, z, PAVING);
            }
        }
    }

    /// 生成一個區塊
    pub fn generate(&self, cp: ChunkPos) -> Chunk {
        let mut c = Chunk::empty();
        if beyond(cp.0 * CW, cp.1 * CW) {
            return c;
        }
        self.deepen(cp, &mut c);
        let gx0 = cp.0 * CW + OFF;
        let gz0 = cp.1 * CW + OFF;
        let inside = |gx: i32, gz: i32| (gx0..gx0 + CW).contains(&gx) && (gz0..gz0 + CW).contains(&gz);
        // 影響這個區塊的池子
        let pools = self.pools(gx0, gz0);
        // 每一欄:草(水邊是沙)、泥土、沙、石頭和礦;砂丘全是沙、雪山頂上雪、火山是岩石
        let mut hs = [[0i32; 16]; 16];
        let mut rs = [[0u8; 16]; 16];
        for lz in 0..CW {
            for lx in 0..CW {
                let (gx, gz) = (gx0 + lx, gz0 + lz);
                let h = self.height_g(gx, gz);
                let r = self.region_info(gx, gz).0;
                hs[lz as usize][lx as usize] = h;
                rs[lz as usize][lx as usize] = r;
                let shore = h <= WATER_LVL + 1;
                let under = match r {
                    2 => SAND,
                    3 => BASALT,
                    _ => DIRT,
                };
                for y in 0..=h.min(CH - 1) {
                    let d = h - y;
                    let b = if d == 0 {
                        self.top_block(gx, gz, h, r)
                    } else if d < 3 {
                        if shore && r != 3 { SAND } else { under }
                    } else if d < 7 {
                        if r == 3 { BASALT } else { SAND }
                    } else {
                        self.ore(gx, y, gz)
                    };
                    c.set(lx, y, lz, b);
                }
                for y in h + 1..=WATER_LVL {
                    c.set(lx, y, lz, if y == WATER_LVL && r == 4 { ICE } else { WATER });
                }
                // 砂丘的芒草:一片一片(8×8 一格的雜湊決定這片有沒有),片裡疏疏落落
                if r == 2 && h > WATER_LVL + 1 && h + 1 < CH {
                    let patch = rand(gx.div_euclid(8), 0, gz.div_euclid(8), 3, self.seed) < 0.35;
                    if patch && rand(gx, 0, gz, 4, self.seed) < 0.3 {
                        c.set(lx, h + 1, lz, SUSUKI);
                    }
                }
            }
        }
        // 池子:挖掉上面、放液體
        for p in &pools {
            for &(gx, gz, t) in &p.cells {
                if !inside(gx, gz) {
                    continue;
                }
                let (lx, lz) = (gx - gx0, gz - gz0);
                for y in p.level + 1..=t {
                    c.set(lx, y, lz, AIR);
                }
                if p.ice {
                    c.set(lx, p.level, lz, ICE);
                    c.set(lx, p.level - 1, lz, WATER);
                } else {
                    c.set(lx, p.level, lz, LAVA);
                }
            }
        }
        // 洞口:挖開,頂上懸空的沙換成石頭才不會塌
        for &(x, y, z) in self.shaft(cp).iter().flat_map(|h| h.iter()).filter(|p| p.1 >= 0) {
            c.set(x, y, z, AIR);
            if c.get(x, y + 1, z) == SAND {
                c.set(x, y + 1, z, STONE);
            }
        }
        if let Some(q) = self.yomi().filter(|q| q.cp == cp) {
            self.slope_floor(q, cp, &mut c, 0..CH);
            // 入口的朱紅鳥居
            let ([p0, p1], top) = q.gate;
            for (x, z) in [p0, p1] {
                (hs[z as usize][x as usize] + 1..=top).for_each(|y| c.set(x, y, z, LACQUER));
            }
            let n = (p1.0 - p0.0).abs().max((p1.1 - p0.1).abs()) * 2;
            for k in -2..=n + 2 {
                let t = k as f32 / n as f32;
                let at = |a: i32, b: i32| (a as f32 + (b - a) as f32 * t).round() as i32;
                let (x, z) = (at(p0.0, p1.0), at(p0.1, p1.1));
                if (0..CW).contains(&x) && (0..CW).contains(&z) {
                    if (0..=n).contains(&k) {
                        c.set(x, top - 1, z, LACQUER);
                    }
                    c.set(x, top + 1, z, SLAB_ROOF);
                }
            }
        }
        // 有洞口的區塊不長樹,洞口才看得到
        let holes: Vec<ChunkPos> = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (cp.0 + dx, cp.1 + dz))).filter(|&p| self.shaft(p).is_some()).collect();
        let bare = |gx: i32, gz: i32| holes.contains(&((gx - OFF).div_euclid(CW), (gz - OFF).div_euclid(CW)));
        // 樹:草原一叢一叢圓樹冠(春天一部分開櫻花)、森林是高高的杉木,中間一片片竹林、雪山零星幾棵雪松。
        // 範圍多看兩圈,隔壁區塊的樹冠才會長過來
        let near_pool = |gx: i32, gz: i32| pools.iter().any(|p| gx >= p.x0 - 1 && gx <= p.x1 + 1 && gz >= p.z0 - 1 && gz <= p.z1 + 1);
        for gz in gz0 - 2..gz0 + CW + 2 {
            for gx in gx0 - 2..gx0 + CW + 2 {
                if (gx - OFF).abs() < 3 && (gz - OFF).abs() < 3 {
                    continue;
                }
                let (h, r) = if inside(gx, gz) {
                    (hs[(gz - gz0) as usize][(gx - gx0) as usize], rs[(gz - gz0) as usize][(gx - gx0) as usize])
                } else {
                    (self.height_g(gx, gz), self.region_info(gx, gz).0)
                };
                if !(r == 0 || r == 1 || r == 4) || h + 13 >= CH {
                    continue;
                }
                if self.top_block(gx, gz, h, r) != if r == 4 { SNOWB } else { GRASS } {
                    continue;
                }
                let grove = ((self.nf.fbm(gx as f32 / 30.0, gz as f32 / 30.0, 2) - 0.47) * 4.0).clamp(0.0, 1.0);
                // 森林裡 14×14 一格,大約四格有一格是竹林
                let bamboo = r == 1 && rand(gx.div_euclid(14), 0, gz.div_euclid(14), 21, self.seed) < 0.27;
                let p = match r {
                    0 => 0.012 + 0.09 * grove,
                    1 if bamboo => 0.3,
                    1 => 0.05 + 0.05 * grove,
                    _ => 0.02,
                };
                if rand(gx, 0, gz, 5, self.seed) >= p || near_pool(gx, gz) || bare(gx, gz) {
                    continue;
                }
                let roll = rand(gx, 0, gz, 6, self.seed);
                if bamboo {
                    // 竹子:一根竹竿,高高低低
                    if inside(gx, gz) {
                        let (lx, lz) = (gx - gx0, gz - gz0);
                        c.set(lx, h, lz, DIRT);
                        for y in h + 1..h + 6 + (roll * 5.0) as i32 {
                            c.set(lx, y, lz, BAMBOO);
                        }
                    }
                    continue;
                }
                let (trunk, leaf, top, tiers): (u8, u8, i32, &[i32]) = match r {
                    // 圓樹冠:3×3×3 一團
                    0 => (WOOD, LEAF, h + 5 + (roll < 0.5) as i32, &[]),
                    // 杉木:樹頂往下一層層變寬再收,半徑 0、1、1、2、2、1
                    1 => (WOOD, SUGI, h + 7 + (roll * 4.0) as i32, &[0, 1, 1, 2, 2, 1, 2, 1]),
                    // 雪松:矮一點
                    _ => (WOOD, SUGI, h + 5 + (roll * 3.0) as i32, &[0, 1, 1, 2, 1]),
                };
                if inside(gx, gz) {
                    let (lx, lz) = (gx - gx0, gz - gz0);
                    c.set(lx, h, lz, DIRT);
                    // 樹幹到樹冠中間(杉木的葉子從樹頂上一格往下長,樹幹停在樹頂下面,從葉縫看不到切口)
                    for y in h + 1..top {
                        c.set(lx, y, lz, trunk);
                    }
                }
                let mut put = |x: i32, y: i32, z: i32, k: i32| {
                    if inside(x, z) && y < CH {
                        let (lx, lz) = (x - gx0, z - gz0);
                        if c.get(lx, y, lz) == AIR && (k == 0 || rand(x, y, z, 11, self.seed) < 0.88) {
                            c.set(lx, y, lz, leaf);
                        }
                    }
                };
                if tiers.is_empty() {
                    for k in 0..27 {
                        let (x, y, z) = (gx - 1 + k % 3, top - 2 + k / 9, gz - 1 + (k / 3) % 3);
                        put(x, y, z, (k == 22) as i32 ^ 1);
                    }
                    continue;
                }
                for (d, &rad) in tiers.iter().enumerate() {
                    let y = top + 1 - d as i32;
                    for dz in -rad..=rad {
                        for dx in -rad..=rad {
                            // 半徑 2 那層切掉四個角,看起來比較圓
                            if rad == 2 && dx.abs() == 2 && dz.abs() == 2 {
                                continue;
                            }
                            let edge = dx.abs().max(dz.abs()) == rad && rad > 0;
                            put(gx + dx, y, gz + dz, edge as i32);
                        }
                    }
                }
            }
        }
        // 草地上的雜草(出生點旁邊不長)
        for lz in 0..CW {
            for lx in 0..CW {
                let (gx, gz) = (gx0 + lx, gz0 + lz);
                if (gx - OFF).abs() + (gz - OFF).abs() <= 3 {
                    continue;
                }
                let mut y = CH - 2;
                while y > 0 && c.get(lx, y, lz) == AIR {
                    y -= 1;
                }
                if c.get(lx, y, lz) == GRASS && rand(gx, 0, gz, 12, self.seed) < 0.07 {
                    c.set(lx, y + 1, lz, TALL);
                }
            }
        }
        c
    }
}
