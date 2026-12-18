//! 地形生成,照網頁版 generateWorld 搬過來:起伏的地面、湖、五個地區、礦石、樹、芒草、岩漿池、冰湖、雜草。
//!
//! 網頁版世界是 256×256,出生點在中間 (128, 128)。電腦版地圖沒有邊界,出生點在 (0, 0),
//! 所以這裡的計算都先換成網頁版座標(gx = 世界 x + 128),中間 256×256 那塊的地區、山和火山跟網頁版同一個位置;
//! 再往外,地區照方位角一直延伸下去(森林東、砂丘南、火山西、雪山北)。
//!
//! 只看種子和座標:同一個種子永遠生出同一塊地,所以沒改過的區塊不用存檔。
//! 網頁版用 Math.random 放的東西(礦、樹、芒草、池子)這裡改用座標雜湊,結果固定但跟網頁版不會一模一樣。

use crate::block::*;
use crate::world::{CH, CW, Chunk, ChunkPos};

pub const WATER_LVL: i32 = 21;
/// 世界座標 + OFF = 網頁版座標
pub const OFF: i32 = 128;
const SPX: f32 = 128.0;
const SPZ: f32 = 128.0;
const VOLC: (f32, f32) = (SPX - 92.0, SPZ);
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
    lava: Vec<Pool>,
}

/// 冰湖的格子大小(網頁版 256×256 的雪山約有 6 個冰湖,大約每 1,900 欄一個)
const POND_CELL: i32 = 44;

impl Gen {
    pub fn new(seed: u32) -> Self {
        let s = seed as i32;
        let mut g = Gen {
            seed,
            nh: Noise(s),
            nm: Noise(s ^ 0x5bd1_e995u32 as i32),
            nf: Noise(s ^ 0x27d4_eb2f),
            rn: Noise(0x51ed_2701),
            shift: 0.0,
            lava: Vec::new(),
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
        g.lava = g.lava_pools();
        g
    }

    fn raw(&self, x: f32, z: f32) -> f32 {
        (self.nh.fbm(x / 34.0, z / 34.0, 4) - 0.5) * 34.0
            + (self.nm.fbm(x / 52.0 + 9.0, z / 52.0 + 3.0, 3) - 0.5).max(0.0) * 64.0
    }

    /// 地區(0 草原、1 森林、2 砂丘、3 火山、4 雪山)、超過草原邊界多深(0–1)、方位角
    pub fn region_info(&self, gx: i32, gz: i32) -> (u8, f32, f32) {
        let (x, z) = (gx as f32, gz as f32);
        let d = (x - SPX).abs().max((z - SPZ).abs());
        let edge = 62.0 + (self.rn.fbm(x / 23.0, z / 23.0, 2) - 0.5) * 20.0;
        let a = (z - SPZ).atan2(x - SPX) + (self.rn.fbm(x / 31.0 + 40.0, z / 31.0 + 40.0, 2) - 0.5) * 0.9;
        // Math.round:一半時往正的方向
        let q = (a / std::f32::consts::FRAC_PI_2 + 0.5).floor() as i32;
        let r = if d < edge { 0 } else { 1 + (q % 4 + 4) % 4 } as u8;
        (r, ((d - edge) / 14.0).clamp(0.0, 1.0), a)
    }
    pub fn region_at_world(&self, wx: i32, wz: i32) -> u8 {
        self.region_info(wx + OFF, wz + OFF).0
    }

    /// 地面高度,照地區改形狀(網頁版 regionHeight)
    fn region_height(&self, gx: i32, gz: i32, mut h: f32) -> f32 {
        let (_, t, a) = self.region_info(gx, gz);
        if t <= 0.0 {
            return h;
        }
        let mut w = [0f32; 4];
        let mut sum = 0.0;
        for (j, wj) in w.iter_mut().enumerate() {
            let mut e = (a - j as f32 * std::f32::consts::FRAC_PI_2).abs() % (2.0 * std::f32::consts::PI);
            if e > std::f32::consts::PI {
                e = 2.0 * std::f32::consts::PI - e;
            }
            *wj = (0.5 + (std::f32::consts::FRAC_PI_4 - e) / 0.5).clamp(0.0, 1.0);
            sum += *wj;
        }
        for wj in w.iter_mut() {
            *wj = *wj / sum * t;
        }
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
            let dv = (x - VOLC.0).hypot(z - VOLC.1);
            let cone = (1.0 - dv / 46.0).max(0.0);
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
        let d = (x - SPX).hypot(z - SPZ) / 26.0;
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
        (x - VOLC.0).hypot(z - VOLC.1) < 6.5 || self.rn.fbm(x / 7.0 + 200.0, z / 7.0, 2) > 0.7
    }

    /// 礦石:鑽石只在很深的地方,鐵大多在深處,煤到處都有
    fn ore(&self, gx: i32, y: i32, gz: i32) -> u8 {
        let r = rand(gx, y, gz, 1, self.seed);
        if r < if y < 5 { 0.014 } else { 0.0 } {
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

    /// 火山:火山口一個岩漿湖,山坡上幾個小池(固定的,開世界時算一次)
    fn lava_pools(&self) -> Vec<Pool> {
        let rock = |b: u8| b == BASALT || b == MAGMA;
        let mut made: Vec<Pool> = Vec::new();
        let (vx, vz) = (VOLC.0 as i32, VOLC.1 as i32);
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
        let mut rng = Seq(self.seed ^ 0x1a7a);
        let mut centers: Vec<(i32, i32)> = made.iter().map(|p| ((p.x0 + p.x1) / 2, (p.z0 + p.z1) / 2)).collect();
        for _ in 0..400 {
            if made.len() >= 6 {
                break;
            }
            let a = rng.next() * std::f32::consts::TAU;
            let d = 10.0 + rng.next() * 30.0;
            let x = (VOLC.0 + a.cos() * d).round() as i32;
            let z = (VOLC.1 + a.sin() * d).round() as i32;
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

    /// 生成一個區塊
    pub fn generate(&self, cp: ChunkPos) -> Chunk {
        let mut c = Chunk::empty();
        let gx0 = cp.0 * CW + OFF;
        let gz0 = cp.1 * CW + OFF;
        let inside = |gx: i32, gz: i32| (gx0..gx0 + CW).contains(&gx) && (gz0..gz0 + CW).contains(&gz);
        // 影響這個區塊的池子
        let mut pools: Vec<Pool> = self
            .lava
            .iter()
            .filter(|p| p.x1 >= gx0 - 1 && p.x0 <= gx0 + CW && p.z1 >= gz0 - 1 && p.z0 <= gz0 + CW)
            .cloned()
            .collect();
        for cz in (gz0 - 6).div_euclid(POND_CELL)..=(gz0 + CW + 6).div_euclid(POND_CELL) {
            for cx in (gx0 - 6).div_euclid(POND_CELL)..=(gx0 + CW + 6).div_euclid(POND_CELL) {
                if let Some(p) = self.ice_pond(cx, cz) {
                    if p.x1 >= gx0 - 1 && p.x0 <= gx0 + CW && p.z1 >= gz0 - 1 && p.z0 <= gz0 + CW {
                        pools.push(p);
                    }
                }
            }
        }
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
                if rand(gx, 0, gz, 5, self.seed) >= p || near_pool(gx, gz) {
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

#[cfg(test)]
pub fn region_counts(g: &Gen) -> [usize; 5] {
    let mut n = [0; 5];
    for z in 0..256 {
        for x in 0..256 {
            n[g.region_info(x, z).0 as usize] += 1;
        }
    }
    n
}
