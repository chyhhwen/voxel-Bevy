//! 16×16 像素材質,照網頁版 makeTextures / pxTextures 一筆一筆搬過來(同樣的亂數種子,同樣的圖)。
//! 277 層(262、263 是祠,264 是結界釘,265 是緋緋色金礦,266、267 是拉門,268–272 是四季都開的花葉,273–275 是熄掉的石燈籠,276 是雲):第 L 層在 data[L*1024 ..],每格 RGBA。哪個方塊哪一面用哪一層見 `layer()`。

use crate::block::*;

pub const TEX: usize = 16;
pub const LAYERS: usize = 277;
/// 竹子(上下、側)、杉葉:256 層之後新加的
pub const BAMBOO_L: usize = 256;
/// 杉葉:258 上、260 側、261 下(259 是竹子下面)
pub const SUGI_L: usize = 258;
/// 祠:262 上(屋頂)、263 側;下面用石頭的
pub const SHRINE_L: usize = 262;
/// 結界釘(每一面都一樣:上面一截朱紅繩,下面是鐵)
pub const NAIL_L: usize = 264;
/// 緋緋色金礦(每一面都一樣)
pub const HIHI_L: usize = 265;
/// 拉門:下半、上半(每一面都一樣)
pub const DOOR_L: usize = 266;
/// 四季都開的花葉(block::BLOOM0 開始,每種一層)
pub const BLOOM_L: usize = 268;
/// 熄掉的石燈籠:上、側、下
pub const OFF_L: usize = 273;
/// 雲(每一面都一樣)
pub const CLOUD_L: usize = 276;
pub const CRACK0: usize = 96;
pub const TALL_L: usize = 240;
pub const EGG_L: usize = 241;
pub const CHEST_L: usize = 106;
/// 作物圖:PLANT0 + 作物 × 4 + 階段
pub const PLANT0: usize = 112;
const REG_L: [usize; 4] = [0, 51, 110, 111];

type Px = [f32; 4];

fn rgb(r: f32, g: f32, b: f32) -> Px {
    [r, g, b, 255.0]
}
fn shade(c: Px, k: f32) -> Px {
    [(c[0] * k).min(255.0), (c[1] * k).min(255.0), (c[2] * k).min(255.0), 255.0]
}

/// 網頁版的 seeded():mulberry32,讓材質每次都長一樣
pub struct Rng(u32);
impl Rng {
    pub fn new(s: u32) -> Self {
        Rng(s)
    }
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64 / 4_294_967_296.0) as f32
    }
}

/// 方塊的第一層:x3 是三個面(0 上、1 側、2 下)
pub fn base(b: u8) -> usize {
    match b {
        _ if b < 32 => b as usize * 3,
        _ if b < SLAB_ROOF => 244 + (b as usize - 32) * 3,
        ICE => REG_L[1] + 2,
        TOURO_OFF => OFF_L,
        SUSUKI..=LAVA => REG_L[(b.min(MAGMA) - SUSUKI) as usize],
        _ if is_chest(b) => CHEST_L,
        SLAB_WOOD | SLAB_WOOD_T => PLANK as usize * 3,
        _ => ROOF as usize * 3,
    }
}
/// 方塊某一面用的層(f:0 上、1 側、2 下)
pub fn layer(b: u8, f: usize) -> usize {
    if b == SNOWB && f == 2 {
        return DIRT as usize * 3 + 2;
    }
    if b == TALL {
        return TALL_L;
    }
    if b == BAMBOO {
        return [BAMBOO_L, BAMBOO_L + 1, BAMBOO_L + 3][f.min(2)];
    }
    if b == SUGI {
        return [SUGI_L, SUGI_L + 2, SUGI_L + 3][f.min(2)];
    }
    if b == SHRINE {
        return [SHRINE_L, SHRINE_L + 1, STONE as usize * 3 + 2][f.min(2)];
    }
    if b == NAIL {
        return NAIL_L;
    }
    if b == CLOUD {
        return CLOUD_L;
    }
    if b == HIHI {
        return HIHI_L;
    }
    if is_door(b) {
        return DOOR_L + door_upper(b) as usize;
    }
    if is_bloom(b) {
        return BLOOM_L + (b - BLOOM0) as usize;
    }
    if is_bed_foot(b) {
        return base(BED) + f;
    }
    if b >= CROP0 {
        return PLANT0 + (b - CROP0) as usize;
    }
    base(b) + if (BASALT..=ICE).contains(&b) { 0 } else { f }
}

struct Tex {
    data: Vec<u8>,
}
impl Tex {
    fn paint(&mut self, layer: usize, mut f: impl FnMut(usize, usize) -> Px) {
        let o = layer * TEX * TEX * 4;
        for y in 0..TEX {
            for x in 0..TEX {
                let c = f(x, y);
                let i = o + (y * TEX + x) * 4;
                for k in 0..4 {
                    self.data[i + k] = c[k].clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    fn all(&mut self, id: u8, mut f: impl FnMut(usize, usize) -> Px) {
        for q in 0..3 {
            self.paint(id as usize * 3 + q, &mut f);
        }
    }
}

/// 底色加亮度抖動和隨機斑點
fn speckled(base: Px, spread: f32, specks: Vec<(f32, Px)>) -> impl FnMut(&mut Rng) -> Px {
    move |r: &mut Rng| {
        let p = r.next();
        for (chance, col) in &specks {
            if p < *chance {
                return shade(*col, 1.0 + (r.next() - 0.5) * spread * 0.6);
            }
        }
        shade(base, 1.0 + (r.next() - 0.5) * spread)
    }
}

/// 幾團相連的格子(礦石、石頭斑)。照加入順序回傳,不重複
fn blobs(r: &mut Rng, n: usize, size: usize) -> Vec<usize> {
    let mut set = Vec::new();
    for _ in 0..n {
        let mut x = (1.0 + r.next() * 13.0) as i32;
        let mut y = (1.0 + r.next() * 13.0) as i32;
        for _ in 0..size {
            let k = (y * 16 + x) as usize;
            if !set.contains(&k) {
                set.push(k);
            }
            x = (x + (r.next() * 3.0) as i32 - 1).clamp(0, 15);
            y = (y + (r.next() * 3.0) as i32 - 1).clamp(0, 15);
        }
    }
    set
}

fn grass_pix() -> impl FnMut(&mut Rng) -> Px {
    speckled(rgb(84., 138., 50.), 0.16, vec![(0.2, rgb(68., 116., 40.)), (0.3, rgb(104., 158., 62.))])
}
fn dirt_pix() -> impl FnMut(&mut Rng) -> Px {
    speckled(
        rgb(134., 96., 67.),
        0.14,
        vec![(0.03, rgb(118., 110., 102.)), (0.2, rgb(106., 75., 52.)), (0.3, rgb(156., 114., 82.))],
    )
}

/// 石頭的像素(礦石的底):dark 是深色斑塊
fn stone_pixels(r: &mut Rng, dark: &[usize]) -> Vec<Px> {
    let mut s = speckled(rgb(128., 128., 128.), 0.12, vec![(0.08, rgb(148., 148., 148.))]);
    let mut px = Vec::with_capacity(256);
    for i in 0..256 {
        px.push(if dark.contains(&i) { shade(rgb(106., 106., 108.), 1.0 + (r.next() - 0.5) * 0.1) } else { s(r) });
    }
    px
}

pub fn make() -> Vec<u8> {
    let mut t = Tex { data: vec![0; LAYERS * TEX * TEX * 4] };
    // 草地:綠色頂上零星的三葉草和小白花、小黃花;側面是泥土,頂上一條細細的草(不往下垂);底下泥土
    {
        let mut r = Rng::new(11);
        let mut g = grass_pix();
        let mut top: Vec<Px> = (0..256).map(|_| g(&mut r)).collect();
        // 三葉草:三片深一點的小葉子
        for &(cx, cy) in &[(3usize, 4usize), (11, 12), (13, 3)] {
            for (dx, dy) in [(0i32, -1i32), (-1, 0), (1, 0), (0, 0)] {
                let (x, y) = ((cx as i32 + dx) as usize, (cy as i32 + dy) as usize);
                top[y * 16 + x] = if (dx, dy) == (0, 0) { rgb(58., 104., 36.) } else { shade(rgb(74., 132., 46.), 1.0 + (r.next() - 0.5) * 0.08) };
            }
        }
        // 小花:四片花瓣、中間一點
        for &(cx, cy, col) in &[(6usize, 10usize, rgb(246., 244., 232.)), (12, 7, rgb(246., 214., 90.))] {
            for (dx, dy) in [(0i32, -1i32), (-1, 0), (1, 0), (0, 1)] {
                let (x, y) = ((cx as i32 + dx) as usize, (cy as i32 + dy) as usize);
                top[y * 16 + x] = col;
            }
            top[cy * 16 + cx] = rgb(222., 156., 60.);
        }
        t.paint(GRASS as usize * 3, |x, y| top[y * 16 + x]);
    }
    {
        let mut r = Rng::new(12);
        let (mut g, mut d) = (grass_pix(), dirt_pix());
        t.paint(GRASS as usize * 3 + 1, |_, y| match y {
            0 | 1 => g(&mut r),
            2 => shade(d(&mut r), 0.82),
            _ => d(&mut r),
        });
    }
    {
        let mut r = Rng::new(13);
        let mut d = dirt_pix();
        t.paint(GRASS as usize * 3 + 2, |_, _| d(&mut r));
    }
    {
        let mut r = Rng::new(21);
        let mut d = dirt_pix();
        t.all(DIRT, |_, _| d(&mut r));
    }
    {
        let mut r = Rng::new(31);
        let mut s = speckled(rgb(219., 206., 160.), 0.08, vec![(0.14, rgb(199., 184., 138.)), (0.24, rgb(233., 224., 184.))]);
        t.all(SAND, |_, _| s(&mut r));
    }
    // 石頭和礦石
    {
        let mut r = Rng::new(41);
        let dark = blobs(&mut r, 5, 6);
        let mut s = speckled(rgb(128., 128., 128.), 0.12, vec![(0.08, rgb(148., 148., 148.))]);
        t.all(STONE, |x, y| {
            if dark.contains(&(y * 16 + x)) {
                shade(rgb(106., 106., 108.), 1.0 + (r.next() - 0.5) * 0.1)
            } else {
                s(&mut r)
            }
        });
    }
    for (id, seed, col, hi, lo) in [
        (COAL, 51, rgb(40., 40., 42.), rgb(70., 70., 74.), rgb(24., 24., 26.)),
        (IRON, 52, rgb(214., 172., 142.), rgb(236., 204., 178.), rgb(168., 124., 96.)),
        (DIAMOND, 53, rgb(84., 184., 120.), rgb(176., 236., 190.), rgb(40., 122., 82.)),
    ] {
        let mut rr = Rng::new(seed);
        // 網頁版的順序:先決定石頭斑和礦點,再畫像素
        let dark = blobs(&mut rr, 5, 6);
        let spots = blobs(&mut rr, 5, 3);
        let mut px = stone_pixels(&mut rr, &dark);
        for i in spots {
            px[i] = if rr.next() < 0.25 {
                hi
            } else if rr.next() < 0.35 {
                lo
            } else {
                col
            };
        }
        t.all(id, |x, y| px[y * 16 + x]);
    }
    // 木頭:側面樹皮、上下年輪
    {
        let mut r = Rng::new(61);
        let mut cols = [0f32; 16];
        for c in cols.iter_mut() {
            *c = if r.next() < 0.3 { 0.78 } else { 1.0 + (r.next() - 0.5) * 0.16 };
        }
        let bark = |r: &mut Rng, x: usize| shade(rgb(106., 84., 50.), cols[x] * (1.0 + (r.next() - 0.5) * 0.1));
        t.paint(WOOD as usize * 3 + 1, |x, _| bark(&mut r, x));
        for f in [0, 2] {
            t.paint(WOOD as usize * 3 + f, |x, y| {
                let d = (x as f32 - 7.5).abs().max((y as f32 - 7.5).abs());
                if d > 6.6 {
                    bark(&mut r, x)
                } else {
                    let c = if (d.floor() as i32) % 2 == 1 { rgb(160., 127., 78.) } else { rgb(180., 146., 92.) };
                    shade(c, 1.0 + (r.next() - 0.5) * 0.08)
                }
            });
        }
    }
    // 樹葉:看得穿的洞(顏色維持綠色,遠處不會變黑)
    {
        let mut r = Rng::new(71);
        let mut g = speckled(rgb(60., 122., 42.), 0.16, vec![(0.24, rgb(42., 94., 30.)), (0.34, rgb(84., 150., 58.))]);
        t.all(LEAF, |_, _| {
            let c = g(&mut r);
            if r.next() < 0.2 { [60., 122., 42., 0.] } else { c }
        });
    }
    // 玻璃:亮框、兩道反光、裡面幾乎全透明
    t.all(GLASS, |x, y| {
        let (xi, yi) = (x as i32, y as i32);
        if x == 0 || y == 0 || x == 15 || y == 15 {
            [184., 208., 222., 125.]
        } else if (xi - yi == 3 && x > 4 && x < 10) || (xi - yi == 5 && x > 8 && x < 12) {
            [236., 246., 252., 105.]
        } else {
            [205., 232., 245., 12.]
        }
    });
    // 竹燈籠:竹竿上頂著一個和紙小燈箱,上面是竹皮做的小屋頂
    // 側面的列 = 16 - 高度(1/16 格):竹竿 0–9、紙燈 9–14、屋頂 14–15、頂上一點 15–16
    t.paint(base(TORCH) + 1, &mut |x, y| {
        let (x, y) = (x as i32, y as i32);
        match y {
            0 if (7..=8).contains(&x) => rgb(70., 52., 36.),
            1 if (4..=11).contains(&x) => if x == 4 || x == 11 { rgb(62., 46., 32.) } else { rgb(92., 70., 46.) },
            2..=6 if (5..=10).contains(&x) => {
                if x == 5 || x == 10 || y == 2 || y == 6 {
                    rgb(84., 62., 40.) // 竹框
                } else if y == 4 {
                    [236., 198., 132., 236.] // 中間一根細竹條,透著光
                } else {
                    let c = if x == 6 || x == 9 { [255., 222., 160.] } else { [255., 238., 190.] };
                    [c[0], c[1], c[2], 236.]
                }
            }
            7..=15 if (7..=8).contains(&x) => {
                if y == 10 || y == 13 {
                    rgb(96., 126., 62.) // 竹節
                } else if x == 7 {
                    rgb(138., 172., 86.)
                } else {
                    rgb(108., 140., 66.)
                }
            }
            _ => [0.; 4],
        }
    });
    t.paint(base(TORCH) + 0, &mut |x, z| if (7..=8).contains(&x) && (7..=8).contains(&z) { rgb(70., 52., 36.) } else { rgb(92., 70., 46.) });
    t.paint(base(TORCH) + 2, &mut |x, z| {
        if (6..=9).contains(&x) && (6..=9).contains(&z) { [255., 230., 176., 236.] } else { rgb(84., 62., 40.) }
    });
    make_cracks(&mut t);
    make_farm(&mut t);
    make_crops(&mut t);
    make_japan(&mut t);
    make_chest(&mut t);
    make_region(&mut t);
    make_forest(&mut t);
    pixel_look(&mut t);
    apply_art(&mut t);
    make_bloom(&mut t);
    t.data
}

/// 玩家自己畫的方塊貼圖(assets/art/blocks.bin):每塊 1 byte 方塊編號 + 上、側、下三面(各 16×16 RGBA,橫排成 48×16)。
/// 蓋過上面程式畫的;同一層被兩面共用時只寫第一次(例如火山岩三面同一層)。
const ART: &[u8] = include_bytes!("../../assets/art/blocks.bin");
/// 你畫的翠玉礦是青色的寶石;這裡把青色的點換成翠玉的綠(綠不變,藍往紅靠),石頭不動
pub fn jade_px(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        if p[3] > 0 && b > r + 30.0 && g > r + 30.0 {
            p[0] = (r * 0.9) as u8;
            p[2] = (r + (g - r) * 0.45) as u8;
        }
    }
}

/// 緋緋色金礦跟翠玉礦用同一張圖:寶石的點換成緋紅、亮的地方偏金,石頭不動
pub fn hihi_px(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        if p[3] > 0 && b > r + 30.0 && g > r + 30.0 {
            let l = (r * 0.3 + g * 0.6 + b * 0.1) / 255.0;
            let c = if l < 0.6 { [250.0 * (0.45 + l), 40.0 + 60.0 * l, 50.0] } else { [255.0, 90.0 + (l - 0.6) * 330.0, 60.0 + (l - 0.6) * 140.0] };
            for k in 0..3 {
                p[k] = c[k].min(255.0) as u8;
            }
        }
    }
}

/// 四季都開的花葉:樹葉那張圖,暗的地方到亮的地方換成花的顏色
fn make_bloom(t: &mut Tex) {
    const RAMP: [[Px; 3]; 5] = [
        [[176., 92., 128., 0.], [240., 164., 192., 0.], [255., 222., 232., 0.]],
        [[156., 70., 22., 0.], [226., 124., 36., 0.], [250., 184., 72., 0.]],
        [[112., 20., 24., 0.], [190., 40., 36., 0.], [232., 92., 60., 0.]],
        [[92., 62., 140., 0.], [150., 112., 204., 0.], [212., 186., 240., 0.]],
        [[178., 84., 108., 0.], [244., 200., 210., 0.], [255., 244., 246., 0.]],
    ];
    let n = TEX * TEX * 4;
    let from = LEAF as usize * 3 * n;
    let src = t.data[from..from + n].to_vec();
    let lum = |p: &[u8]| (p[0] as f32 * 0.3 + p[1] as f32 * 0.55 + p[2] as f32 * 0.15) / 255.0;
    let (lo, hi) = src.chunks_exact(4).filter(|p| p[3] > 0).map(lum).fold((1.0f32, 0.0f32), |(a, b), l| (a.min(l), b.max(l)));
    for (k, ramp) in RAMP.iter().enumerate() {
        t.paint(BLOOM_L + k, |x, y| {
            let p = &src[(y * TEX + x) * 4..][..4];
            let l = (lum(p) - lo) / (hi - lo).max(0.01) * 2.0;
            let (a, b, f) = if l < 1.0 { (ramp[0], ramp[1], l) } else { (ramp[1], ramp[2], l - 1.0) };
            [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f, p[3] as f32]
        });
    }
}

fn apply_art(t: &mut Tex) {
    let rec = 1 + 48 * 16 * 4;
    let mut done = [false; LAYERS];
    for r in ART.chunks_exact(rec) {
        let (b, px) = (r[0], &r[1..]);
        for f in 0..3 {
            let l = layer(b, f);
            if done[l] {
                continue;
            }
            done[l] = true;
            // 直的橫的對調,跟翠玉礦的紋路才不會一模一樣
            if b == DIAMOND && f == 1 {
                t.paint(HIHI_L, |x, y| {
                    let s = (x * 48 + f * 16 + y) * 4;
                    let mut p: [u8; 4] = px[s..s + 4].try_into().unwrap();
                    hihi_px(&mut p);
                    p.map(|v| v as f32)
                });
            }
            for y in 0..TEX {
                for x in 0..TEX {
                    let s = (y * 48 + f * 16 + x) * 4;
                    let d = (l * TEX * TEX + y * TEX + x) * 4;
                    t.data[d..d + 4].copy_from_slice(&px[s..s + 4]);
                    if b == DIAMOND {
                        jade_px(&mut t.data[d..d + 4]);
                    }
                }
            }
        }
    }
}

/// 挖掘裂痕:從中間長出的細線,分十步往外露出
fn make_cracks(t: &mut Tex) {
    let mut r = Rng::new(81);
    let mut cells: Vec<(usize, f32)> = Vec::new();
    fn walk(r: &mut Rng, cells: &mut Vec<(usize, f32)>, mut x: f32, mut y: f32, mut ang: f32, len: i32, depth: i32) {
        for k in 0..len {
            ang += (r.next() - 0.5) * 0.9;
            x += ang.cos();
            y += ang.sin();
            let (cx, cy) = (x.round(), y.round());
            if cx < 0.0 || cy < 0.0 || cx > 15.0 || cy > 15.0 {
                return;
            }
            let key = (cy * 16.0 + cx) as usize;
            if !cells.iter().any(|c| c.0 == key) {
                cells.push((key, (cx - 7.5).hypot(cy - 7.5)));
            }
            if depth < 2 && r.next() < 0.18 {
                let turn = if r.next() < 0.5 { 1.0 } else { -1.0 } * (0.8 + r.next() * 0.6);
                walk(r, cells, x, y, ang + turn, len - k - 1, depth + 1);
            }
        }
    }
    for b in 0..5 {
        let a = b as f32 * 1.256 + r.next() * 0.7;
        walk(&mut r, &mut cells, 7.5, 7.5, a, 9, 0);
    }
    let max_d = cells.iter().map(|c| c.1).fold(0.0, f32::max);
    for st in 0..10 {
        let lim = max_d * (st + 1) as f32 / 10.0;
        t.paint(CRACK0 + st, |x, y| match cells.iter().find(|c| c.0 == y * 16 + x) {
            Some(c) if c.1 <= lim => [20., 16., 12., 255.],
            _ => [0.; 4],
        });
    }
}

/// 32 種作物 × 4 個階段的圖(cropart.rs)
fn make_crops(t: &mut Tex) {
    for c in 0..crate::farm::CROPS.len() {
        for st in 0..4 {
            let px = crate::cropart::sprite(c, st);
            t.paint(PLANT0 + c * 4 + st, |x, y| px[y * 16 + x]);
        }
    }
}

fn make_farm(t: &mut Tex) {
    for (id, wet, fert) in [(FARM, false, false), (FARM_W, true, false), (FARM_F, false, true), (FARM_FW, true, true)] {
        let mut r = Rng::new(200 + id as u32);
        let k = if wet { 0.62 } else { 1.0 };
        let mut d = dirt_pix();
        t.paint(id as usize * 3, |_, y| {
            if fert && r.next() < 0.1 {
                return if r.next() < 0.5 { rgb(226., 222., 196.) } else { rgb(120., 170., 80.) };
            }
            let furrow = if y % 4 == 3 { 0.72 } else if y % 4 == 0 { 1.12 } else { 1.0 };
            shade(rgb(112., 78., 50.), k * furrow * (1.0 + (r.next() - 0.5) * 0.16))
        });
        let wk = if wet { 0.75 } else { 1.0 };
        t.paint(id as usize * 3 + 1, |_, _| shade(d(&mut r), wk));
        t.paint(id as usize * 3 + 2, |_, _| shade(d(&mut r), wk));
    }
    {
        let mut r = Rng::new(216);
        for q in 0..3 {
            t.paint(WATER as usize * 3 + q, |x, y| {
                shade(rgb(58., 110., 200.), 1.0 + ((x as f32 + y as f32 * 0.5) * 0.9).sin() * 0.08 + (r.next() - 0.5) * 0.06)
            });
        }
    }
    {
        let mut r = Rng::new(221);
        let sh = [1.0, 0.94, 1.04, 0.97];
        let off = [0, 6, 2, 9];
        for q in 0..3 {
            t.paint(PLANK as usize * 3 + q, |x, y| {
                let b = y >> 2;
                let seam = (x + off[b]) % 16 == 0 || y % 4 == 3;
                let grain = if (x * 7 + y * 3) % 11 == 0 { 0.9 } else { 1.0 };
                shade(rgb(176., 136., 80.), (if seam { 0.72 } else { sh[b] }) * (1.0 + (r.next() - 0.5) * 0.08) * grain)
            });
        }
    }
    for (id, base) in [(SPRINK, rgb(150., 156., 164.)), (SPRINK2, rgb(222., 188., 80.))] {
        t.all(id, |x, y| {
            if x % 5 == 2 && y % 5 == 2 {
                shade(base, 0.6)
            } else {
                shade(base, if (x + y) % 7 == 0 { 1.15 } else { 1.0 })
            }
        });
    }
    t.paint(BED as usize * 3, |x, y| {
        if x == 0 || x == 15 || y == 0 || y == 15 {
            rgb(150., 110., 64.)
        } else if y < 5 {
            rgb(244., 242., 236.)
        } else if (x + y) % 6 == 0 {
            rgb(176., 44., 40.)
        } else {
            rgb(200., 58., 48.)
        }
    });
    t.paint(BED as usize * 3 + 1, |_, y| {
        if y < 6 {
            rgb(200., 58., 48.)
        } else if y < 7 {
            rgb(244., 242., 236.)
        } else {
            shade(rgb(150., 110., 64.), if y > 13 { 0.75 } else { 1.0 })
        }
    });
    t.paint(BED as usize * 3 + 2, |_, _| rgb(120., 88., 52.));
    // 雜草:一叢草葉
    {
        let mut r = Rng::new(231);
        let mut px = [[0f32; 4]; 256];
        for _ in 0..9 {
            let x = 1.0 + r.next() * 14.0;
            let lean = (r.next() - 0.5) * 0.5;
            let h = 5.0 + r.next() * 9.0;
            let mut q = 0.0;
            while q < h {
                let xx = (x + lean * q).round();
                let yy = 15.0 - q;
                if (0.0..16.0).contains(&xx) {
                    let c = if q > h - 3.0 {
                        rgb(118., 176., 70.)
                    } else if r.next() < 0.3 {
                        rgb(60., 110., 40.)
                    } else {
                        rgb(84., 146., 54.)
                    };
                    px[yy as usize * 16 + xx as usize] = c;
                }
                q += 1.0;
            }
        }
        t.paint(TALL_L, |x, y| px[y * 16 + x]);
    }
    // 寵物蛋:有斑點的蛋殼(方塊三面 + 平面圖)
    let looks: [(u8, Px, Px, Px); 3] = [
        (22, rgb(240., 228., 198.), rgb(156., 112., 70.), rgb(118., 168., 88.)),
        (23, rgb(168., 214., 240.), rgb(240., 198., 72.), rgb(252., 252., 255.)),
        (24, rgb(74., 44., 114.), [255., 122., 242., 200.], rgb(128., 86., 180.)),
    ];
    for (id, base, s1, s2) in looks {
        let mut r = Rng::new(240 + id as u32);
        let mut spots: Vec<(usize, u8)> = Vec::new();
        let put = |spots: &mut Vec<(usize, u8)>, k: usize, kind: u8| {
            if let Some(e) = spots.iter_mut().find(|e| e.0 == k) {
                e.1 = kind;
            } else {
                spots.push((k, kind));
            }
        };
        for n in 0..18 {
            let x = (r.next() * 16.0) as usize;
            let y = (r.next() * 16.0) as usize;
            let kind = if n % 3 != 0 { 1 } else { 2 };
            put(&mut spots, y * 16 + x, kind);
            if r.next() < 0.4 {
                put(&mut spots, y * 16 + (x + 1).min(15), kind);
            }
        }
        let px = |r: &mut Rng, x: usize, y: usize| match spots.iter().find(|e| e.0 == y * 16 + x).map(|e| e.1) {
            Some(1) => s1,
            Some(2) => s2,
            _ => shade(base, 1.0 + (r.next() - 0.5) * 0.08),
        };
        for q in 0..3 {
            t.paint(id as usize * 3 + q, |x, y| px(&mut r, x, y));
        }
        t.paint(EGG_L + (id - EGG) as usize, |x, y| {
            let tt = y as f32 - 11.0;
            let w = 4.2 * (1.0 - (tt / if tt < 0.0 { 5.8 } else { 4.3 }).powi(2)).max(0.0).sqrt();
            if y > 4 && (x as f32 - 7.5).abs() <= w { px(&mut r, x, y) } else { [0.; 4] }
        });
    }
}

fn make_japan(t: &mut Tex) {
    let jit = |r: &mut Rng, c: Px, s: f32| shade(c, 1.0 + (r.next() - 0.5) * s);
    let lay = |t: &mut Tex, b: u8, f: usize, fun: &mut dyn FnMut(usize, usize) -> Px| t.paint(base(b) + f, fun);
    // 屋瓦
    {
        let mut r = Rng::new(301);
        let col = [rgb(58., 62., 72.), rgb(140., 147., 160.), rgb(112., 118., 131.), rgb(86., 92., 105.)];
        lay(t, ROOF, 0, &mut |x, y| {
            let k = if y % 4 == 3 { 0.66 } else if y % 4 == 0 { 1.08 } else { 1.0 };
            jit(&mut r, shade(col[x & 3], k), 0.07)
        });
        lay(t, ROOF, 1, &mut |x, y| {
            let c = if y % 4 == 3 {
                rgb(50., 54., 62.)
            } else if y % 4 == 0 {
                rgb(150., 156., 168.)
            } else if (x & 3) == 1 || (x & 3) == 2 {
                rgb(116., 122., 134.)
            } else {
                rgb(92., 98., 110.)
            };
            jit(&mut r, c, 0.06)
        });
        lay(t, ROOF, 2, &mut |x, _| jit(&mut r, if (x & 3) == 3 { rgb(52., 36., 24.) } else { rgb(112., 80., 50.) }, 0.1));
    }
    {
        let mut r = Rng::new(302);
        for f in 0..3 {
            lay(t, PLASTER, f, &mut |_, _| {
                if r.next() < 0.04 { jit(&mut r, rgb(220., 215., 202.), 0.04) } else { jit(&mut r, rgb(237., 233., 223.), 0.03) }
            });
        }
    }
    {
        let mut r = Rng::new(303);
        let mut cols = [0f32; 16];
        for c in cols.iter_mut() {
            *c = if r.next() < 0.25 { 0.82 } else { 1.0 + (r.next() - 0.5) * 0.1 };
        }
        lay(t, TIMBER, 1, &mut |x, _| jit(&mut r, shade(rgb(108., 72., 45.), cols[x]), 0.05));
        for f in [0, 2] {
            lay(t, TIMBER, f, &mut |x, y| {
                let d = (x as f32 - 7.5).abs().max((y as f32 - 7.5).abs());
                if d > 6.6 {
                    rgb(74., 50., 31.)
                } else {
                    jit(&mut r, if (d.floor() as i32) % 2 == 1 { rgb(122., 86., 54.) } else { rgb(104., 71., 44.) }, 0.05)
                }
            });
        }
    }
    {
        let mut r = Rng::new(304);
        let mut crack = Vec::new();
        for _ in 0..40 {
            let a = (r.next() * 16.0) as usize;
            let b = (r.next() * 16.0) as usize;
            crack.push(a * 16 + b);
        }
        for f in 0..3 {
            lay(t, CEDAR, f, &mut |x, y| {
                if (x & 3) == 3 {
                    rgb(27., 25., 24.)
                } else if crack.contains(&(y * 16 + x)) {
                    rgb(22., 20., 20.)
                } else {
                    jit(&mut r, if (x & 3) == 0 { rgb(58., 53., 50.) } else { rgb(45., 41., 39.) }, 0.12)
                }
            });
        }
    }
    for f in 0..3 {
        lay(t, SHOJI, f, &mut |x, y| {
            if x == 0 || y == 0 || x == 15 || y == 15 {
                [118., 86., 54., 255.]
            } else if x == 5 || x == 10 || y == 4 || y == 8 || y == 12 {
                [146., 110., 70., 255.]
            } else {
                [246., 242., 229., 205.]
            }
        });
    }
    // 拉門:上面跟紙拉門一樣的格子(紙不透明),下面是木頭腰板;靠近開口那邊(右)有一個凹下去的門把
    {
        let mut r = Rng::new(310);
        let (frame, bar, paper) = ([118., 86., 54., 255.], [146., 110., 70., 255.], [246., 242., 229., 255.]);
        t.paint(DOOR_L + 1, |x, y| if x == 0 || x == 15 || y == 0 { frame } else if x == 5 || x == 10 || y == 4 || y == 8 || y == 12 { bar } else { paper });
        t.paint(DOOR_L, |x, y| match (x, y) {
            (0 | 15, _) | (_, 14 | 15) => frame,
            (12..=13, 2..=5) => if x == 12 && y == 2 { rgb(120., 98., 70.) } else { rgb(52., 40., 32.) },
            (_, 6..=7) => bar,
            (5 | 10, 0..=5) | (_, 0) => bar,
            (_, 0..=5) => paper,
            _ if x % 4 == 3 => rgb(112., 78., 46.),
            _ => jit(&mut r, rgb(166., 122., 76.), 0.06),
        });
    }
    {
        let mut r = Rng::new(305);
        lay(t, TATAMI, 0, &mut |x, y| {
            if !(2..=13).contains(&x) {
                if x == 0 || x == 15 { rgb(40., 48., 38.) } else { rgb(64., 78., 58.) }
            } else {
                jit(&mut r, shade(rgb(184., 184., 114.), if y & 1 == 1 { 0.94 } else { 1.04 }), 0.05)
            }
        });
        let straw = |r: &mut Rng, y: usize| jit(r, shade(rgb(200., 176., 116.), if y % 3 == 2 { 0.88 } else { 1.0 }), 0.08);
        lay(t, TATAMI, 1, &mut |_, y| if y < 2 { jit(&mut r, rgb(176., 178., 108.), 0.05) } else { straw(&mut r, y) });
        lay(t, TATAMI, 2, &mut |_, y| straw(&mut r, y));
    }
    {
        let mut r = Rng::new(306);
        let mut cols = [0f32; 16];
        for c in cols.iter_mut() {
            *c = if r.next() < 0.2 { 0.92 } else { 1.0 };
        }
        for f in 0..3 {
            lay(t, LACQUER, f, &mut |x, _| jit(&mut r, shade(rgb(212., 70., 42.), cols[x]), 0.05));
        }
    }
    {
        let mut r = Rng::new(307);
        lay(t, GRAVEL, 0, &mut |x, y| {
            if r.next() < 0.08 {
                return jit(&mut r, rgb(170., 167., 158.), 0.1);
            }
            let k = (y + (x >> 3)) % 4;
            let c = if k == 0 {
                rgb(184., 181., 172.)
            } else if k == 1 {
                rgb(232., 230., 222.)
            } else {
                rgb(214., 211., 202.)
            };
            jit(&mut r, c, 0.05)
        });
        for f in [1, 2] {
            lay(t, GRAVEL, f, &mut |_, _| {
                if r.next() < 0.2 { jit(&mut r, rgb(176., 173., 164.), 0.1) } else { jit(&mut r, rgb(206., 203., 194.), 0.06) }
            });
        }
    }
    {
        let mut r = Rng::new(308);
        let mut sh = [0f32; 8];
        for s in sh.iter_mut() {
            *s = 0.9 + r.next() * 0.2;
        }
        for f in 0..3 {
            lay(t, PAVING, f, &mut |x, y| {
                let row = y >> 3;
                let jx = if row == 1 { (x + 4) & 15 } else { x };
                let gap = (y & 7) == 7 || (jx & 7) == 7;
                if gap { rgb(98., 96., 90.) } else { jit(&mut r, shade(rgb(156., 153., 145.), sh[row * 2 + (jx >> 3)]), 0.06) }
            });
        }
    }
    lay(t, LANTERN, 0, &mut |_, _| rgb(44., 36., 32.));
    lay(t, LANTERN, 2, &mut |_, _| rgb(44., 36., 32.));
    lay(t, LANTERN, 1, &mut |_, y| {
        if !(3..=12).contains(&y) {
            rgb(40., 33., 30.)
        } else if y == 5 || y == 8 || y == 11 {
            [176., 40., 32., 236.]
        } else {
            [214., 58., 44., 236.]
        }
    });
    {
        let mut r = Rng::new(309);
        let stone = |r: &mut Rng| if r.next() < 0.12 { jit(r, rgb(128., 126., 120.), 0.08) } else { jit(r, rgb(160., 158., 151.), 0.06) };
        lay(t, TOURO, 0, &mut |_, _| stone(&mut r));
        lay(t, TOURO, 2, &mut |_, _| stone(&mut r));
        lay(t, TOURO, 1, &mut |x, y| {
            if (5..=7).contains(&y) && (6..=9).contains(&x) { [255., 206., 120., 236.] } else { stone(&mut r) }
        });
        t.paint(CLOUD_L, |x, y| shade(rgb(244., 246., 252.), 0.965 + 0.035 * ((x as f32 * 0.8).sin() * (y as f32 * 0.6 + x as f32 * 0.3).cos())));
        // 熄掉的:石頭暗一點,窗子是黑的
        let cold = |r: &mut Rng| if r.next() < 0.12 { jit(r, rgb(96., 96., 104.), 0.08) } else { jit(r, rgb(122., 122., 130.), 0.06) };
        lay(t, TOURO_OFF, 0, &mut |_, _| cold(&mut r));
        lay(t, TOURO_OFF, 2, &mut |_, _| cold(&mut r));
        lay(t, TOURO_OFF, 1, &mut |x, y| {
            if (5..=7).contains(&y) && (6..=9).contains(&x) { rgb(26., 24., 34.) } else { cold(&mut r) }
        });
        // 祠:上面是朱紅屋頂(一排排瓦);側面由上往下是屋脊、屋簷、木頭小屋(中間的門、燈籠的光)、石頭底座
        let red = |r: &mut Rng, row: usize| jit(r, if row % 2 == 0 { rgb(206., 62., 40.) } else { rgb(178., 48., 34.) }, 0.05);
        t.paint(SHRINE_L, |_, y| red(&mut r, y));
        t.paint(SHRINE_L + 1, |x, y| match y {
            0..=1 => rgb(120., 40., 30.),
            2..=3 => red(&mut r, y),
            4 => red(&mut r, 0),
            5 => rgb(140., 38., 28.),
            6..=12 if (7..=8).contains(&x) && (10..=11).contains(&y) => [255., 214., 130., 236.],
            6..=12 if (6..=9).contains(&x) && y >= 8 => rgb(58., 40., 30.),
            6..=12 if x == 4 || x == 11 || y == 6 => rgb(96., 62., 40.),
            6..=12 => jit(&mut r, rgb(150., 106., 66.), 0.05),
            _ => stone(&mut r),
        });
        // 結界釘:側面由上往下是釘頭、朱紅繩、鐵
        t.paint(NAIL_L, |x, y| match y {
            5..=6 => jit(&mut r, rgb(150., 154., 164.), 0.06),
            8..=9 => red(&mut r, y),
            _ if x <= 7 => jit(&mut r, rgb(124., 128., 138.), 0.06),
            _ => jit(&mut r, rgb(92., 96., 106.), 0.06),
        });
    }
}

fn make_chest(t: &mut Tex) {
    let mut r = Rng::new(401);
    let w = rgb(164., 112., 58.);
    let wl = rgb(188., 134., 74.);
    let wd = rgb(136., 90., 45.);
    let e = rgb(84., 53., 26.);
    let s = rgb(50., 31., 15.);
    let i_ = rgb(206., 210., 216.);
    let id_ = rgb(128., 132., 140.);
    let wood = |r: &mut Rng, c: Px, x: usize, y: usize| {
        shade(c, (1.0 + (r.next() - 0.5) * 0.1) * if (x * 5 + y * 11) % 13 == 0 { 0.88 } else { 1.0 })
    };
    let latch_edge = |x: usize, y: usize| ((x == 7 || x == 8) && (y == 0 || y == 15)) || ((x == 0 || x == 15) && (y == 7 || y == 8));
    for (f, front) in [(1, false), (3, true)] {
        t.paint(CHEST_L + f, |x, y| {
            if x == 0 || x == 15 {
                return if (5..=8).contains(&y) { if y == 5 { i_ } else { id_ } } else { e };
            }
            if front && (x == 7 || x == 8) && (5..=8).contains(&y) {
                return if y == 5 || y == 8 { id_ } else if x == 7 { i_ } else { rgb(96., 98., 104.) };
            }
            if y < 2 || x == 1 || x == 14 || y == 2 || y == 15 {
                return e;
            }
            if y == 7 {
                return s;
            }
            if y == 3 {
                return wood(&mut r, wl, x, y);
            }
            if y == 6 || y == 11 {
                return wood(&mut r, wd, x, y);
            }
            wood(&mut r, w, x, y)
        });
    }
    t.paint(CHEST_L, |x, y| {
        if x == 0 || x == 15 || y == 0 || y == 15 {
            return if latch_edge(x, y) { i_ } else { e };
        }
        if x == 1 || x == 14 || y == 1 || y == 14 {
            return e;
        }
        let c = if y == 5 || y == 9 { wd } else if y == 2 || y == 6 || y == 10 { wl } else { w };
        wood(&mut r, c, x, y)
    });
    t.paint(CHEST_L + 2, |x, y| {
        if x == 0 || x == 15 || y == 0 || y == 15 {
            return if latch_edge(x, y) { id_ } else { e };
        }
        if x == 1 || x == 14 || y == 1 || y == 14 { e } else { wood(&mut r, shade(w, 0.72), x, y) }
    });
}

fn make_region(t: &mut Tex) {
    // 芒草:細長的葉子從底下散開,三四根穗彎向一邊,穗是銀白帶一點金的羽毛(三層都一樣,畫成交叉兩片)
    {
        let mut r = Rng::new(501);
        let mut px = [[0f32; 4]; 256];
        let mut put = |x: f32, y: f32, c: Px| {
            let (xx, yy) = (x.round(), y.round());
            if (0.0..16.0).contains(&xx) && (0.0..16.0).contains(&yy) {
                px[yy as usize * 16 + xx as usize] = c;
            }
        };
        for _ in 0..8 {
            let x = 2.0 + r.next() * 12.0;
            let lean = (r.next() - 0.5) * 0.9;
            let h = 5.0 + r.next() * 6.0;
            let mut q = 0.0;
            while q < h {
                let c = if q > h - 2.0 { rgb(150., 150., 84.) } else if r.next() < 0.3 { rgb(88., 112., 48.) } else { rgb(112., 136., 60.) };
                put(x + lean * q + lean * q * q * 0.04, 15.0 - q, c);
                q += 1.0;
            }
        }
        for k in 0..4 {
            let x = 3.5 + k as f32 * 3.0 + r.next();
            let h = 11.0 + r.next() * 3.5;
            let mut q = 0.0;
            while q < h {
                let bend = (q / h).powi(2) * 3.0;
                let (sx, sy) = (x + bend, 15.0 - q);
                if q > h - 5.0 {
                    let c = if r.next() < 0.35 { rgb(214., 196., 150.) } else if r.next() < 0.5 { rgb(240., 234., 214.) } else { rgb(228., 218., 186.) };
                    put(sx, sy, c);
                    if r.next() < 0.7 {
                        put(sx + 1.0, sy + 1.0, rgb(236., 228., 204.));
                    }
                    if r.next() < 0.4 {
                        put(sx - 1.0, sy + 1.0, rgb(206., 190., 146.));
                    }
                } else {
                    put(sx, sy, rgb(128., 132., 70.));
                }
                q += 1.0;
            }
        }
        for k in 0..3 {
            t.paint(REG_L[0] + k, |x, y| px[y * 16 + x]);
        }
    }
    // 雪塊:頂上雪、側面泥土上一條平的雪邊
    let mut r = Rng::new(511);
    let mut snow = speckled(rgb(236., 242., 248.), 0.06, vec![(0.1, rgb(214., 224., 236.)), (0.16, rgb(250., 252., 255.))]);
    let mut dirt = speckled(rgb(134., 96., 67.), 0.14, vec![(0.2, rgb(106., 75., 52.)), (0.3, rgb(156., 114., 82.))]);
    t.paint(REG_L[1], |_, _| snow(&mut r));
    t.paint(REG_L[1] + 1, |_, y| match y {
        0..=2 => snow(&mut r),
        3 => shade(dirt(&mut r), 0.82),
        _ => dirt(&mut r),
    });
    // 冰塊:淡藍加白紋
    let mut r = Rng::new(517);
    let ice = [rgb(150., 196., 230.), rgb(172., 214., 240.), rgb(198., 230., 248.), rgb(236., 246., 252.)];
    t.paint(REG_L[1] + 2, |x, y| {
        let s = (x + y * 2 + 3) % 11;
        let tt = (x as i32 * 2 - y as i32 + 40) % 13;
        let k = if s == 0 || tt == 0 {
            3
        } else if s < 3 || tt < 2 {
            2
        } else if r.next() < 0.55 {
            1
        } else {
            0
        };
        shade(ice[k], 0.97 + r.next() * 0.06)
    });
    // 火山岩、岩漿石
    let mut r = Rng::new(521);
    let mut basalt = speckled(rgb(52., 46., 46.), 0.2, vec![(0.06, rgb(96., 60., 44.)), (0.2, rgb(72., 66., 66.))]);
    t.paint(REG_L[2], |_, _| basalt(&mut r));
    let mut r = Rng::new(531);
    let hot = blobs(&mut r, 6, 9);
    t.paint(REG_L[3], |x, y| {
        if hot.contains(&(y * 16 + x)) { shade(rgb(255., 128., 30.), 0.9 + r.next() * 0.25) } else { shade(rgb(70., 34., 26.), 0.85 + r.next() * 0.3) }
    });
}

/// 網頁版 pxTextures:把草、土、石、沙、葉、木的每一層依亮度排名,換成固定的四階色(像素風)
fn pixel_look(t: &mut Tex) {
    let h = |c: u32| rgb((c >> 16) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32);
    let ramp = |a: [u32; 4]| a.map(h);
    let leaf = ramp([0xa8e08a, 0x6cc070, 0x4fa860, 0x3f9454]);
    let dirt = ramp([0xb88456, 0x9c6634, 0x845530, 0x6e4426]);
    let stone = ramp([0xb6b8c2, 0x9a9ca8, 0x80828e, 0x686a78]);
    let sand = ramp([0xf6e2b0, 0xecc896, 0xddb07a, 0xc99a62]);
    let bark = ramp([0x9c6634, 0x845530, 0x6e4426, 0x5a3820]);
    let ring = ramp([0xecc896, 0xe2ad72, 0xc98b4e, 0x9c6634]);
    let lum = |c: [u8; 3]| 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
    // pick 回傳這格屬於哪一組(0 不改)
    let poster = |t: &mut Tex, layer: usize, pick: &dyn Fn([u8; 3], usize) -> usize, ramps: &[[Px; 4]]| {
        let o = layer * 1024;
        let mut groups: Vec<Vec<(f32, usize)>> = vec![Vec::new(); ramps.len() + 1];
        for i in 0..256 {
            let c = [t.data[o + i * 4], t.data[o + i * 4 + 1], t.data[o + i * 4 + 2]];
            let g = pick(c, i);
            if g > 0 {
                groups[g].push((lum(c), i));
            }
        }
        for (g, l) in groups.iter_mut().enumerate() {
            if g == 0 || l.is_empty() {
                continue;
            }
            l.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let n = l.len() as f32;
            for (k, &(_, i)) in l.iter().enumerate() {
                let q = k as f32 / n;
                let tone = if q < 0.07 { 0 } else if q < 0.8 { 1 } else if q < 0.95 { 2 } else { 3 };
                let c = ramps[g - 1][tone];
                for ch in 0..3 {
                    t.data[o + i * 4 + ch] = c[ch] as u8;
                }
            }
        }
    };
    let green = |c: [u8; 3]| c[1] as f32 > c[0] as f32 * 1.08;
    let g3 = GRASS as usize * 3;
    // 頂上的小花不是綠的:留著原色
    poster(t, g3, &|c, _| if green(c) { 1 } else { 0 }, &[leaf]);
    poster(t, g3 + 1, &|c, _| if green(c) { 1 } else { 2 }, &[leaf, dirt]);
    poster(t, g3 + 2, &|_, _| 1, &[dirt]);
    for f in 0..3 {
        poster(t, DIRT as usize * 3 + f, &|_, _| 1, &[dirt]);
        poster(t, STONE as usize * 3 + f, &|_, _| 1, &[stone]);
        poster(t, SAND as usize * 3 + f, &|_, _| 1, &[sand]);
        poster(t, LEAF as usize * 3 + f, &|_, _| 1, &[leaf]);
    }
    poster(t, WOOD as usize * 3 + 1, &|_, _| 1, &[bark]);
    for f in [0, 2] {
        poster(
            t,
            WOOD as usize * 3 + f,
            &|_, i| {
                let d = ((i & 15) as f32 - 7.5).abs().max(((i >> 4) as f32 - 7.5).abs());
                if d > 6.6 { 1 } else { 2 }
            },
            &[bark, ring],
        );
    }
}

/// 竹子、杉葉(電腦版新加的方塊)
fn make_forest(t: &mut Tex) {
    // 竹子側面:三根竹竿(粗細不同)直直上去,每根在不同高度一圈竹節;竹竿之間透明
    let mut r = Rng::new(861);
    let poles: [(usize, usize, usize); 3] = [(1, 4, 3), (7, 3, 11), (12, 3, 6)];
    t.paint(BAMBOO_L + 1, |x, y| {
        for &(x0, w, node) in &poles {
            if x >= x0 && x < x0 + w {
                let k = x - x0;
                let base = if k == 0 { rgb(150., 196., 84.) } else if k + 1 == w { rgb(78., 124., 46.) } else { rgb(112., 162., 62.) };
                if y == node || y == (node + 8) % 16 {
                    return shade(rgb(196., 200., 120.), if k + 1 == w { 0.8 } else { 1.0 });
                }
                if y == (node + 1) % 16 || y == (node + 9) % 16 {
                    return shade(base, 0.8);
                }
                return shade(base, 0.95 + r.next() * 0.1);
            }
        }
        [0., 0., 0., 0.]
    });
    // 竹子上下:三個竹竿的切口(淡黃的圈、中間空心)
    t.paint(BAMBOO_L, |x, y| {
        for &(cx, cy, rr) in &[(2.5f32, 3.5f32, 2.0f32), (8.5, 9.5, 1.7), (13.0, 4.5, 1.7)] {
            let d = (x as f32 - cx).hypot(y as f32 - cy);
            if d < rr - 0.9 {
                return rgb(214., 210., 150.);
            }
            if d < rr + 0.2 {
                return rgb(104., 152., 58.);
            }
        }
        [0., 0., 0., 0.]
    });
    // 杉葉:深綠,一層層往下垂的針葉,洞少一點
    let mut r = Rng::new(871);
    t.paint(SUGI_L, |x, y| {
        let row = (y + (x % 3 == 0) as usize) % 4;
        let c = match row {
            0 => rgb(52., 98., 58.),
            1 => rgb(40., 84., 50.),
            2 => rgb(32., 70., 44.),
            _ => rgb(24., 56., 38.),
        };
        if r.next() < 0.1 {
            return [32., 70., 44., 0.];
        }
        shade(c, 0.9 + r.next() * 0.2)
    });    // 竹子下面、杉葉側面和下面:先跟上面一樣(你畫的圖會各自蓋掉)
    for (from, to) in [(BAMBOO_L, BAMBOO_L + 3), (SUGI_L, SUGI_L + 2), (SUGI_L, SUGI_L + 3)] {
        let n = TEX * TEX * 4;
        t.data.copy_within(from * n..(from + 1) * n, to * n);
    }
}
