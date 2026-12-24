//! 二十五個村子的特色:種什麼樹、那塊地做什麼、街上掛什麼、攤位賣什麼、鎮村之寶長什麼樣子。
//! 一個名字一列(`STYLES` 的順序:櫻花村、然後照 sites::NAMES),跟第幾個蓋的沒有關係。
//! 方塊由 square.rs 放,不是方塊的由 decor.rs 畫。

use bevy::math::Vec3;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::block::*;
use crate::decor::{Dot, Goods, hash, hex, teapot};
use crate::farm::Fx;

/// 種什麼樹
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tree {
    /// 圓圓一大叢(哪種樹葉)
    Round(u8),
    /// 一叢竹子
    Bamboo,
    /// 尖尖的杉木
    Cedar,
    /// 歪脖子老松
    Pine,
}

/// 塔後面那塊 11×11 的地
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plot {
    /// 菜園
    Crops,
    /// 整片麥子
    Wheat,
    /// 花圃(三種顏色)
    Flowers([u32; 3]),
    /// 花圃中間鋪賞花的紅席子
    Mats([u32; 3]),
    /// 一排一排的茶樹
    Tea,
    /// 水田和白鷺
    Paddy,
    /// 池子;有鶴
    Cranes,
    /// 池邊長滿草,晚上有螢火蟲
    Reeds,
    /// 水渠和會轉的水車
    Canal,
    /// 溫泉
    Spring,
    /// 林子
    Grove,
    /// 賞月、觀星的木台;true 是觀星
    Deck(bool),
    /// 晾著的染布
    Dye,
    /// 鳥屋
    Birds,
    /// 一排排石燈籠
    Lamps,
}

/// 街上和廣場的繩子掛什麼
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hang {
    Lantern,
    Bell,
    Umbrella,
    Crane,
    Persimmon,
    Wisteria,
}

pub struct Style {
    pub tree: Tree,
    pub plot: Plot,
    pub hang: Hang,
    /// 招牌攤位賣的
    pub goods: Goods,
    /// 燈籠紙、旗子和棚子的布、結界的顏色
    pub paper: u32,
    pub cloth: u32,
    pub dome: u32,
    /// 落在地上的花瓣、葉子、青苔
    pub floor: Option<[u32; 2]>,
    pub snow: bool,
    pub mist: bool,
    /// 鎮村之寶:名字、每天一次給你的加成、樣子(原點在台子上面中間,+z 朝廣場)
    pub gem: (&'static str, Fx, fn(Vec3) -> Option<Dot>),
}

/// 哪天摸過第 k 個村子的寶物,記在 Quests.folk 的第 GEM0 + k 號(住戶的編號遠遠到不了這裡)
pub const GEM0: u32 = 1_000_000;
/// 加成多久(秒)
pub const GEM_T: f32 = 300.0;

const PINK: [u32; 2] = [0xf6b8cd, 0xfbdbe6];

macro_rules! th {
    ($tree:expr, $plot:expr, $hang:ident, $goods:expr, $paper:literal, $cloth:literal, $dome:literal, $gem:expr $(, $k:ident: $v:expr)*) => {
        #[allow(clippy::needless_update)]
        Style { $($k: $v,)* ..Style { tree: $tree, plot: $plot, hang: Hang::$hang, goods: $goods, paper: $paper, cloth: $cloth, dome: $dome, floor: None, snow: false, mist: false, gem: $gem } }
    };
}

const SAKURA: Tree = Tree::Round(BLOOM0);
const MAPLE: Tree = Tree::Round(BLOOM0 + 1);
const RED: Tree = Tree::Round(BLOOM0 + 2);
const FUJI: Tree = Tree::Round(BLOOM0 + 3);
const PLUM: Tree = Tree::Round(BLOOM0 + 4);
const GREEN: Tree = Tree::Round(LEAF);

pub static STYLES: [Style; 25] = [
    // 櫻花
    th!(SAKURA, Plot::Crops, Lantern, Goods::Sticks([0xf2a7bd, 0xfdf6e8, 0x8fbf6a]), 0xe2492f, 0xc8402f, 0xffc4da, ("千年櫻", Fx::Hp, |p| tree_gem(p, [0xf0a4c0, 0xf9c8d8, 0xe58aae], false)), floor: Some(PINK)),
    // 朝霧
    th!(GREEN, Plot::Cranes, Lantern, Goods::Bowls(0xfaf4e4), 0xe8eef2, 0x5f7f93, 0xdfeef5, ("霧中銅鏡", Fx::Night, mirror), mist: true),
    // 夕暮
    th!(MAPLE, Plot::Crops, Lantern, Goods::Fruit([0xf08a2c, 0xe2553a, 0xf7c04a]), 0xf58a2e, 0xc9591f, 0xffb27a, ("夕陽石", Fx::Run, sunset)),
    // 月見
    th!(GREEN, Plot::Deck(false), Lantern, Goods::Sticks([0xfdf6e8, 0xfdf6e8, 0xf4ead0]), 0xf7e6a2, 0x3b4a78, 0xf6edc0, ("滿月石", Fx::Night, moon)),
    // 花見
    th!(SAKURA, Plot::Mats([0xf27a9a, 0xf7c14a, 0xffffff]), Lantern, Goods::Rolls([0xe8708c, 0xf2b84a, 0x7fb069]), 0xf49ab0, 0xb83a5e, 0xffd6e2, ("大花車", Fx::Breed, cart), floor: Some([0xf6b8cd, 0xffffff])),
    // 楓葉
    th!(MAPLE, Plot::Grove, Lantern, Goods::Jars(0xb8641e), 0xe2832f, 0xa8481c, 0xffc890, ("金楓葉", Fx::Yield, leaf), floor: Some([0xe07a24, 0xf0b040])),
    // 竹音
    th!(Tree::Bamboo, Plot::Grove, Lantern, Goods::Baskets, 0xcfe08a, 0x4f7a3a, 0xc6eaa8, ("大竹笛", Fx::Jump, flute)),
    // 雪見
    th!(Tree::Cedar, Plot::Spring, Lantern, Goods::Bowls(0xe8a24a), 0xf4f7fb, 0x3f6f9f, 0xe6f4ff, ("不融冰晶", Fx::Dig, crystal), snow: true),
    // 螢火
    th!(GREEN, Plot::Reeds, Lantern, Goods::Baskets, 0xbfe06a, 0x2f5a46, 0xd2f59a, ("螢光壺", Fx::Night, jar)),
    // 青葉
    th!(GREEN, Plot::Tea, Lantern, Goods::Pots(0x3f6b58), 0x9cc46a, 0x3d7f56, 0xb4e6a4, ("大茶壺", Fx::Run, |p| teapot(Vec3::new(p.x, p.y - 0.75, p.z) / 3.1, 0x4f8a72))),
    // 石燈
    th!(Tree::Pine, Plot::Lamps, Lantern, Goods::Jars(0x6d6a66), 0xe9d9b0, 0x5a5650, 0xe4dfd0, ("巨石燈籠", Fx::Dig, stone_lantern)),
    // 鶴舞
    th!(Tree::Pine, Plot::Cranes, Lantern, Goods::Sticks([0xffffff, 0xe2492f, 0xffffff]), 0xffffff, 0xb8322c, 0xffffff, ("銅鶴像", Fx::Jump, |p| bird(p, true))),
    // 風鈴
    th!(GREEN, Plot::Crops, Bell, Goods::Jars(0x7fc4d8), 0xa8dcea, 0x2f7f9f, 0xb0eaf5, ("大風鈴", Fx::Run, chime)),
    // 白鷺
    th!(GREEN, Plot::Paddy, Lantern, Goods::Fish, 0xf2f6f4, 0x5f8f8a, 0xe8f8f4, ("白鷺石像", Fx::Yield, |p| bird(p, false))),
    // 水車
    th!(GREEN, Plot::Canal, Lantern, Goods::Fruit([0x6aa544, 0xf0f0e0, 0xd8452e]), 0xe2b04a, 0x7a5a30, 0xa8d8f0, ("黃金水車", Fx::Yield, wheel)),
    // 松風
    th!(Tree::Pine, Plot::Grove, Lantern, Goods::Bonsai, 0xe6d9a8, 0x3a5f4a, 0xbfe0c4, ("千年盆松", Fx::Hp, bonsai)),
    // 藤花
    th!(FUJI, Plot::Flowers([0xb79be8, 0x8f6fd0, 0xe6daf8]), Wisteria, Goods::Sticks([0xb79be8, 0xf4eefc, 0x8f6fd0]), 0xcbb2f0, 0x6f4fa8, 0xd8c4ff, ("紫藤神木", Fx::Breed, |p| tree_gem(p, [0x9f7fdc, 0xc4a8f0, 0x7f5fc0], true)), floor: Some([0xb79be8, 0xe6daf8])),
    // 梅香
    th!(PLUM, Plot::Grove, Lantern, Goods::Jars(0xa8304a), 0xf4b8c4, 0xa03050, 0xffd8de, ("梅花大瓶", Fx::Hp, vase), floor: Some([0xffffff, 0xf4b8c4])),
    // 桔梗
    th!(GREEN, Plot::Dye, Lantern, Goods::Rolls([0x5a4fb0, 0x8a7fe0, 0xf2f0ff]), 0x9a8ae6, 0x4a3f9a, 0xc4bcff, ("桔梗大旗", Fx::Dig, banner)),
    // 紅葉
    th!(RED, Plot::Spring, Lantern, Goods::Bowls(0xd8442e), 0xd8342a, 0x8f1f22, 0xffb0a0, ("紅葉屏風", Fx::Hp, screen), floor: Some([0xc02c28, 0xe8603c])),
    // 千鳥
    th!(GREEN, Plot::Birds, Crane, Goods::Kites([0xd8452e, 0x3f8fd0, 0xe0a030]), 0xf2c04a, 0x2f6f9f, 0xc8e4ff, ("千羽紙鶴", Fx::Jump, thousand)),
    // 夜雨
    th!(GREEN, Plot::Reeds, Umbrella, Goods::Rolls([0x3f5f8f, 0x7f9fb8, 0xc85a4a]), 0x8fb0d0, 0x3a4f78, 0xb0c8e8, ("巨大紙傘", Fx::Yield, |p| umbrella(p, 1.35, 2.6, 0xc8402f)), floor: Some([0x5f8a4a, 0x7aa35a])),
    // 星見
    th!(Tree::Cedar, Plot::Deck(true), Lantern, Goods::Pots(0x3a4a8a), 0x6f9ff0, 0x26305a, 0x9fb8ff, ("墜星石", Fx::Night, star)),
    // 麥浪
    th!(GREEN, Plot::Wheat, Lantern, Goods::Bowls(0xf0dca0), 0xf0c850, 0xa87a28, 0xffe8a0, ("黃金麥穗", Fx::Yield, wheat), floor: Some([0xe6c860, 0xd0aa40])),
    // 柿子
    th!(GREEN, Plot::Grove, Persimmon, Goods::Fruit([0xf07a24, 0xf08c2c, 0xe86a1c]), 0xf59a3a, 0xb85a1c, 0xffcf9a, ("金柿子", Fx::Breed, persimmon)),
];

// ---- 寶物的樣子:每個都是「這一點有沒有東西、什麼顏色」,大約 2.8 格寬、3.2 格高 ----

fn d(c: u32) -> Option<Dot> {
    Some(Dot(hex(c), false))
}
fn lit(c: u32) -> Option<Dot> {
    Some(Dot(hex(c), true))
}
/// 在橢圓球裡嗎
fn ball(p: Vec3, c: [f32; 3], r: [f32; 3]) -> bool {
    ((p - Vec3::from_array(c)) / Vec3::from_array(r)).length_squared() < 1.0
}
fn boxy(p: Vec3, a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (a[i]..b[i]).contains(&p[i]))
}
/// 離 a–b 這條線多遠、走到線上的哪裡(0–1)
fn seg(p: Vec3, a: [f32; 3], b: [f32; 3]) -> (f32, f32) {
    let (a, b) = (Vec3::from_array(a), Vec3::from_array(b));
    let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    (p.distance(a + (b - a) * t), t)
}
fn round(p: Vec3) -> f32 {
    p.x.hypot(p.z)
}
/// 粗一點的格子裡固定的亂數
fn spot(p: Vec3, k: f32) -> f32 {
    hash((p.x * k).floor() as i32, (p.y * k).floor() as i32, (p.z * k).floor() as i32)
}

/// 開滿花的老樹,腰上圍著注連繩;droop:一串一串垂下來(紫藤)
fn tree_gem(p: Vec3, c: [u32; 3], droop: bool) -> Option<Dot> {
    let trunk = [([0.0, 0.0, 0.0], [0.12, 0.8, 0.0], 0.3, 0.22), ([0.12, 0.8, 0.0], [-0.12, 1.5, 0.05], 0.22, 0.16), ([0.0, 1.1, 0.0], [0.7, 1.8, -0.1], 0.13, 0.08), ([-0.05, 1.3, 0.0], [-0.7, 1.85, 0.15], 0.13, 0.08)];
    let crown = [([0.0, 2.35, 0.0], [0.85, 0.55, 0.8]), ([-0.72, 1.95, 0.15], [0.6, 0.42, 0.62]), ([0.75, 1.95, -0.1], [0.6, 0.45, 0.6]), ([0.1, 2.0, 0.72], [0.62, 0.4, 0.5]), ([0.0, 2.0, -0.7], [0.65, 0.42, 0.5])];
    for (a, b, r0, r1) in trunk {
        let (q, t) = seg(p, a, b);
        if q < r0 + (r1 - r0) * t {
            // 注連繩:白繩和垂下來的紙
            if a[1] == 0.0 && (0.45..0.58).contains(&p.y) {
                return d(0xf4ecd4);
            }
            return d(if spot(p, 9.0) < 0.35 { 0x4a3426 } else { 0x5f4433 });
        }
    }
    if (0.22..0.47).contains(&p.y) && (0.27..0.36).contains(&round(p - Vec3::new(0.05, 0.0, 0.0))) && ((p.z.atan2(p.x) + PI) / TAU * 6.0).fract() < 0.28 {
        return d(0xfffaf0);
    }
    // 花的邊緣不整齊
    let rough = 0.9 + 0.2 * spot(p, 6.0);
    if crown.iter().any(|(a, r)| ball(p, *a, r.map(|v| v * rough))) {
        return d(c[(spot(p, 7.0) * 3.0) as usize % 3]);
    }
    if droop && (1.0..2.0).contains(&p.y) {
        // 一格一格的小串,越往下越細、越白
        let (gx, gz) = ((p.x * 3.4).floor(), (p.z * 3.4).floor());
        let h = hash(gx as i32, 5, gz as i32);
        let (fx, fz) = ((p.x * 3.4).fract().abs() - 0.5, (p.z * 3.4).fract().abs() - 0.5);
        let end = 1.0 + h * 0.6;
        let k = ((p.y - end) / 0.8).clamp(0.0, 1.0);
        if h > 0.25 && gx.hypot(gz) < 4.6 && p.y > end && fx.hypot(fz) < 0.12 + 0.3 * k {
            return d(if k < 0.3 { 0xe9dcfa } else { c[(spot(p, 8.0) * 3.0) as usize % 3] });
        }
    }
    None
}

/// 立在木架上的大銅鏡
fn mirror(p: Vec3) -> Option<Dot> {
    let q = p - Vec3::new(0.0, 1.65, 0.0);
    let r = q.x.hypot(q.y);
    if boxy(p, [-0.8, 0.0, -0.35], [0.8, 0.18, 0.35]) || p.z.abs() < 0.12 && ((0.7..0.85).contains(&p.x.abs()) && p.y < 1.0 || p.y < 0.7 && p.x.abs() < 0.12) {
        return d(0x5a3a28);
    }
    if r > 1.1 || q.z.abs() > 0.1 {
        return None;
    }
    if r > 0.9 {
        return d(if ((q.y.atan2(q.x) / TAU + 1.0) * 24.0).fract() < 0.4 { 0x8a7a3a } else { 0xb59a4a });
    }
    // 正面照得亮亮的,斜斜兩道光;背面綠綠的銅
    if q.z < 0.0 {
        return d(if (0.4..0.5).contains(&r) || r < 0.14 { 0x9aa86a } else { 0x5f8a72 });
    }
    let g = (q.x + q.y) * 0.9;
    d(if (0.1..0.28).contains(&g) || (0.38..0.44).contains(&g) { 0xffffff } else if q.y > 0.0 { 0xd8ecf0 } else { 0xb4d2da })
}

/// 夕陽的顏色慢慢往上變的圓石
fn sunset(p: Vec3) -> Option<Dot> {
    if p.y < 0.25 && (0.5..1.0).contains(&round(p)) {
        return d(0x6a6058);
    }
    if !ball(p, [0.0, 1.25, 0.0], [1.1, 1.1, 1.1]) {
        return None;
    }
    // 一層一層的雲
    let band = ((p.y * 5.0 + (p.x * 2.0).sin() * 0.4).floor() as i32).rem_euclid(2) == 0;
    lit(match (p.y / 0.44) as i32 {
        0 => 0x4a2f6a,
        1 => if band { 0x7a3a78 } else { 0x9a4070 },
        2 => if band { 0xc84a52 } else { 0xe2603f },
        3 => if band { 0xf08038 } else { 0xf79a3e },
        _ => if band { 0xffbe55 } else { 0xffd978 },
    })
}

fn moon(p: Vec3) -> Option<Dot> {
    if p.y < 0.2 && round(p) < 0.6 {
        return d(0x4a3a30);
    }
    if !ball(p, [0.0, 1.3, 0.0], [1.15, 1.15, 1.15]) {
        return None;
    }
    let holes = [([0.35, 1.75, 1.0], 0.36), ([-0.45, 1.35, 1.0], 0.28), ([0.2, 0.8, 1.0], 0.3), ([1.0, 1.2, 0.2], 0.36), ([-1.0, 1.7, -0.2], 0.34), ([0.0, 1.5, -1.1], 0.4), ([-0.6, 0.6, 0.8], 0.2)];
    lit(if holes.iter().any(|(c, r)| p.distance(Vec3::from_array(*c)) < *r) { 0xe6cf86 } else if spot(p, 5.0) < 0.2 { 0xf8e6a6 } else { 0xfff4c8 })
}

/// 兩輪花車,花堆得滿出來
fn cart(p: Vec3) -> Option<Dot> {
    for x in [-0.95f32, 0.95] {
        let r = (p.y - 0.62).hypot(p.z);
        if (p.x - x).abs() < 0.09 && (r < 0.62) && (r > 0.48 || r < 0.12 || ((p.y - 0.62).atan2(p.z) / TAU * 8.0).rem_euclid(1.0) < 0.22) {
            return d(if r > 0.48 { 0x2b2320 } else { 0xb8322c });
        }
    }
    if boxy(p, [-0.82, 0.62, -0.95], [0.82, 1.0, 0.95]) {
        return d(if (0.72..0.8).contains(&p.y) { 0xe8c060 } else { 0x9c2f2a });
    }
    if (0.55..0.68).contains(&p.x.abs()) && (0.62..0.76).contains(&p.y) && (0.9..1.4).contains(&p.z) {
        return d(0x5a3a28);
    }
    if p.y >= 1.0 && ball(p, [0.0, 1.0, 0.0], [0.95, 1.35, 1.05].map(|v| v * (0.88 + 0.24 * spot(p, 5.0)))) {
        let c = [0xf27a9a, 0xffffff, 0xf7c14a, 0xe2493f, 0xc79bf0, 0x5f9a4a, 0x7ab55a];
        return d(c[(spot(p, 5.0) * 7.0) as usize % 7]);
    }
    None
}

/// 立著的大楓葉:五個尖,中間有葉脈
fn leaf(p: Vec3) -> Option<Dot> {
    let q = p - Vec3::new(0.0, 1.55, 0.0);
    if q.z.abs() < 0.07 && q.x.abs() < 0.07 && p.y < 1.1 {
        return d(0xc99a2c);
    }
    if p.y < 0.2 && round(p) < 0.55 {
        return d(0x5a3a28);
    }
    let (r, a) = (q.x.hypot(q.y), q.y.atan2(q.x));
    // 五個尖:上、左右上、左右下
    let tips = [(FRAC_PI_2, 1.45), (0.62, 1.3), (PI - 0.62, 1.3), (-0.25, 0.95), (PI + 0.25 - TAU, 0.95)];
    let mut near = (9.0f32, 0.0);
    for (t, l) in tips {
        let k = ((a - t + PI).rem_euclid(TAU) - PI).abs();
        if k < near.0 {
            near = (k, l);
        }
    }
    let edge = near.1 * (1.0 - near.0 / 0.62).max(0.0).powf(0.8).max(0.36) - 0.05 * ((r * 16.0) as i32 % 2) as f32;
    if q.z.abs() < 0.09 && r < edge {
        return d(if near.0 * r < 0.045 { 0xa87418 } else if spot(p, 6.0) < 0.3 { 0xffe07a } else { 0xf2bc38 });
    }
    None
}

/// 架在台子上的大笛子
fn flute(p: Vec3) -> Option<Dot> {
    for x in [-0.7f32, 0.7] {
        let top = 1.12 + x * 0.36;
        if (p.x - x).abs() < 0.08 && p.y < top - 0.1 && (p.z.abs() - 0.12 - (top - p.y) * 0.22).abs() < 0.08 {
            return d(0x4a2f22);
        }
    }
    let (r, t) = seg(p, [-1.38, 0.72, 0.0], [1.38, 1.72, 0.0]);
    if r > 0.21 || t <= 0.0 || t >= 1.0 {
        return None;
    }
    // 竹節、七個洞、纏的紅線
    let hole = p.z > 0.05 && r > 0.12 && (0.3..0.93).contains(&t) && ((t - 0.3) / 0.09).fract() < 0.42 && (p.z - 0.19).abs() < 0.09;
    d(if hole { 0x2a1c12 } else if [0.08, 0.27, 0.95].iter().any(|k| (t - k).abs() < 0.018) { 0xb8322c } else if [0.16, 0.5, 0.8].iter().any(|k| (t - k).abs() < 0.012) { 0x8a6a2a } else { 0xd8b45a })
}

/// 一叢冰柱
fn crystal(p: Vec3) -> Option<Dot> {
    let rods = [([0.0, 0.0, 0.0], [0.05, 3.1, 0.0], 0.46), ([0.2, 0.0, 0.1], [1.05, 1.9, 0.35], 0.3), ([-0.2, 0.0, 0.0], [-1.0, 2.1, -0.2], 0.32), ([0.0, 0.0, 0.2], [-0.35, 1.5, 0.95], 0.26), ([0.1, 0.0, -0.2], [0.35, 1.7, -0.9], 0.26)];
    for (i, (a, b, r)) in rods.into_iter().enumerate() {
        let (q, t) = seg(p, a, b);
        // 上面削尖
        let w = if t > 0.7 { r * (1.0 - t) / 0.3 } else { r };
        if q < w && t < 1.0 {
            let side = ((p.x * 4.0 + i as f32).floor() as i32 + (p.z * 4.0).floor() as i32).rem_euclid(3);
            return lit([0xbfe4fa, 0xe6f7ff, 0x93cdf0][side as usize]);
        }
    }
    (p.y < 0.16 && round(p) < 1.0 + 0.2 * spot(p, 4.0)).then_some(Dot(hex(0xf4faff), false))
}

/// 玻璃壺,裡面一堆螢火蟲
fn jar(p: Vec3) -> Option<Dot> {
    let (r, y) = (round(p), p.y);
    if (2.1..2.4).contains(&y) && r < 0.62 || (2.4..2.55).contains(&y) && r < 0.2 {
        return d(0x6a4630);
    }
    if y < 0.12 && r < 0.95 {
        return d(0x9fc8c0);
    }
    let wide = if y > 1.75 { 1.0 - (y - 1.75) * 1.2 } else { 1.0 };
    // 玻璃只畫邊框:透過去看得到裡面
    let a = ((p.z.atan2(p.x) / TAU + 1.0) * 8.0).fract();
    if y < 2.1 && (wide - 0.09..wide).contains(&r) && (a < 0.1 || (y * 1.45).fract() < 0.07) {
        return d(0xbfe8e0);
    }
    let h = spot(p, 6.0);
    (y < 2.0 && r < wide - 0.18 && h > 0.955).then_some(Dot(hex(if h > 0.98 { 0xfaffc0 } else { 0xd2f55a }), true))
}

fn stone_lantern(p: Vec3) -> Option<Dot> {
    let (x, y, z) = (p.x.abs(), p.y, p.z.abs());
    let sq = x.max(z);
    let stone = |k: f32| d(if spot(p, 7.0) < k { 0x6f7a62 } else if spot(p, 5.0) < 0.4 { 0x8f8d86 } else { 0xa3a199 });
    if y < 0.3 && sq < 0.95 || (0.3..0.45).contains(&y) && sq < 0.7 {
        return stone(0.3);
    }
    if (0.45..1.3).contains(&y) && round(p) < 0.32 || (1.3..1.5).contains(&y) && sq < 0.72 {
        return stone(0.12);
    }
    if (1.5..2.2).contains(&y) && sq < 0.56 {
        // 四面的窗,裡面亮著
        if x.min(z) < 0.3 && (1.6..2.08).contains(&y) {
            return if sq > 0.42 && (x.min(z) < 0.05 || (y - 1.84).abs() < 0.05) { d(0x5a4a3a) } else { (sq < 0.46).then_some(Dot(hex(0xffd27a), true)) };
        }
        return stone(0.05);
    }
    // 屋頂:四角翹起來
    let roof = 1.25 - (y - 2.2) * 1.5 + if y < 2.4 { x.min(z) * 0.12 } else { 0.0 };
    if (2.2..2.8).contains(&y) && sq < roof {
        return stone(0.3);
    }
    (y >= 2.8 && ball(p, [0.0, 2.95, 0.0], [0.22, 0.26, 0.22])).then(|| stone(0.0)).flatten()
}

/// 站著的大鳥:true 銅鶴(脖子伸長、一腳縮起來)、false 白鷺石像(展開翅膀)
fn bird(p: Vec3, crane: bool) -> Option<Dot> {
    // 斜斜地站,從廣場看得到側面
    let p = if crane { bevy::math::Quat::from_rotation_y(-0.95) * p } else { p };
    let c = |a: u32, b: u32| d(if spot(p, 7.0) < 0.3 { b } else { a });
    if p.y < 0.2 && round(p) < 0.75 {
        return c(0x7a786f, 0x6a6860);
    }
    let skin = || if crane { c(0xd9a544, 0xb98434) } else { c(0xe9ebe6, 0xcfd3cc) };
    // 腳
    if seg(p, [0.14, 0.2, 0.0], [0.12, 1.2, 0.0]).0 < 0.06 {
        return skin();
    }
    if if crane { seg(p, [-0.14, 1.2, 0.0], [-0.16, 0.85, 0.3]).0.min(seg(p, [-0.16, 0.85, 0.3], [-0.16, 0.7, 0.05]).0) } else { seg(p, [-0.14, 0.2, 0.0], [-0.12, 1.2, 0.0]).0 } < 0.06 {
        return skin();
    }
    if ball(p, [0.0, 1.45, -0.1], [0.34, 0.36, 0.62]) || seg(p, [0.0, 1.5, -0.5], [0.0, 1.25, -1.05]).0 < 0.16 {
        return if crane && p.z < -0.5 { d(0x4f7a68) } else { skin() };
    }
    let neck = [([0.0, 1.6, 0.35], [0.0, 2.1, 0.62], 0.12), ([0.0, 2.1, 0.62], [0.0, 2.7, 0.45], 0.09)];
    if neck.iter().any(|(a, b, r)| seg(p, *a, *b).0 < *r) || ball(p, [0.0, 2.78, 0.52], [0.13, 0.13, 0.17]) {
        return if crane && p.y > 2.84 { d(0xb8402c) } else { skin() };
    }
    if seg(p, [0.0, 2.78, 0.6], [0.0, 2.72, 1.05]).0 < 0.045 {
        return d(if crane { 0x4a4a3a } else { 0xd0a84a });
    }
    // 翅膀
    let s = p.x.abs();
    let (up, back) = if crane { (0.0, 0.3) } else { (0.75, 0.35) };
    let lift = 1.55 + (s - 0.3) * up;
    let span = if crane { 0.42 } else { 1.38 };
    if (0.25..span).contains(&s) && (p.y - lift).abs() < 0.1 + if crane { 0.16 } else { 0.0 } && p.z < 0.3 - (s - 0.3) * back && p.z > -0.55 - (s - 0.3) * 0.2 - 0.12 * ((s * 8.0) as i32 % 2) as f32 {
        return skin();
    }
    None
}

/// 木架上的玻璃大風鈴
fn chime(p: Vec3) -> Option<Dot> {
    if (1.05..1.2).contains(&p.x.abs()) && p.z.abs() < 0.08 && p.y < 3.0 || p.x.abs() < 1.35 && p.z.abs() < 0.09 && (2.9..3.05).contains(&p.y) || p.y < 0.12 && (0.9..1.35).contains(&p.x.abs()) && p.z.abs() < 0.4 {
        return d(0x5a3a28);
    }
    if round(p) < 0.03 && (0.9..2.9).contains(&p.y) {
        return d(0xf2efe4);
    }
    // 鈴:倒扣的碗,畫著金魚的顏色
    let q = p - Vec3::new(0.0, 1.95, 0.0);
    let r = q.length();
    if q.y > -0.25 && (0.56..0.7).contains(&r) {
        let wave = (q.y * 9.0 + (q.z.atan2(q.x) * 3.0).sin()).floor() as i32;
        return lit(if q.y < -0.14 { 0x5fb8d8 } else if spot(p, 4.0) > 0.82 { 0xf2604a } else if wave.rem_euclid(3) == 0 { 0xe8fbff } else { 0xa4dff0 });
    }
    if ball(p, [0.0, 1.62, 0.0], [0.1, 0.1, 0.1]) {
        return d(0x3f8fb0);
    }
    // 底下的紙籤
    if p.z.abs() < 0.05 && p.x.abs() < 0.24 && (0.35..1.15).contains(&p.y) {
        return d(if (0.5..1.0).contains(&p.y) && p.x.abs() < 0.05 { 0x2f4f7f } else { 0xfff6dc });
    }
    None
}

fn wheel(p: Vec3) -> Option<Dot> {
    let q = p - Vec3::new(0.0, 1.5, 0.0);
    let (r, a) = (q.x.hypot(q.y), (q.y.atan2(q.x) / TAU + 1.0) * 12.0);
    if (0.42..0.56).contains(&p.z.abs()) && p.y < 1.62 && (p.x.abs() - (1.62 - p.y) * 0.4).abs() < 0.09 || r < 0.09 && p.z.abs() < 0.56 {
        return d(0x5a3a28);
    }
    if p.z.abs() > 0.34 || r > 1.45 {
        return None;
    }
    let rim = (1.08..1.22).contains(&r) && p.z.abs() > 0.2;
    let spoke = r < 1.1 && p.z.abs() > 0.24 && (a * 0.5).fract() < 0.14 / r.max(0.2);
    let paddle = (1.0..1.45).contains(&r) && a.fract() < 0.2;
    if rim || spoke || paddle || r < 0.2 {
        return d(if paddle { 0xd89a24 } else if spot(p, 6.0) < 0.25 { 0xffe88a } else { 0xf2c23c });
    }
    None
}

fn bonsai(p: Vec3) -> Option<Dot> {
    let (x, z) = (p.x.abs(), p.z.abs());
    if p.y < 0.55 {
        let w = 1.1 + p.y * 0.25;
        if x < w && z < w * 0.62 && (p.y > 0.12 || x > 0.75) {
            return d(if p.y > 0.46 { if x > w - 0.12 || z > w * 0.62 - 0.1 { 0x3f5f86 } else { 0x5f7a3a } } else if (0.24..0.34).contains(&p.y) { 0xd8c27a } else { 0x35506e });
        }
        return None;
    }
    let trunk = [([-0.5, 0.45, 0.0], [0.1, 1.05, 0.05], 0.24, 0.2), ([0.1, 1.05, 0.05], [-0.2, 1.75, 0.0], 0.2, 0.14), ([-0.2, 1.75, 0.0], [0.2, 2.45, 0.0], 0.14, 0.08), ([0.05, 1.1, 0.0], [0.95, 1.35, 0.1], 0.11, 0.06), ([-0.15, 1.6, 0.0], [-0.95, 1.95, 0.0], 0.1, 0.06)];
    for (a, b, r0, r1) in trunk {
        let (q, t) = seg(p, a, b);
        if q < r0 + (r1 - r0) * t {
            return d(if spot(p, 8.0) < 0.3 { 0x7a5a44 } else { 0x5b4030 });
        }
    }
    let pads = [([1.0, 1.5, 0.1], [0.45, 0.2, 0.5]), ([-1.0, 2.1, 0.0], [0.45, 0.22, 0.5]), ([0.2, 2.6, 0.0], [0.75, 0.32, 0.65]), ([0.1, 2.0, 0.5], [0.4, 0.18, 0.4]), ([0.2, 2.1, -0.5], [0.45, 0.18, 0.4])];
    pads.iter().any(|(a, r)| ball(p, *a, r.map(|v| v * (0.88 + 0.24 * spot(p, 7.0))))).then(|| d([0x2f6a3a, 0x3f8248, 0x265a34][(spot(p, 9.0) * 3.0) as usize % 3])).flatten()
}

/// 白瓷大瓶,插著一枝梅花
fn vase(p: Vec3) -> Option<Dot> {
    let r = round(p);
    if p.y < 1.75 {
        let y = p.y;
        let w = if y < 0.12 { 0.42 } else if y < 1.2 { 0.42 + 0.4 * ((y - 0.12) / 1.08 * PI * 0.62).sin() } else if y < 1.5 { 0.8 - (y - 1.2) * 1.7 } else { 0.3 + (y - 1.5) * 0.5 };
        if r > w || y > 1.6 && r < w - 0.12 {
            return None;
        }
        // 瓶身上畫的梅花
        let a = p.z.atan2(p.x) / TAU * 6.0;
        let (u, v) = (a.rem_euclid(1.0) - 0.5, (y - 0.75) * 1.4 + 0.25 * (a.floor() as i32).rem_euclid(2) as f32);
        let t = u.hypot(v);
        return d(if y < 0.12 || (1.42..1.5).contains(&y) { 0x2f4f8f } else if t < 0.09 { 0xf2c04a } else if t < 0.24 + 0.07 * (v.atan2(u) * 5.0).cos() { 0xd8486a } else { 0xf7f5ef });
    }
    let twigs = [([0.0, 1.5, 0.0], [0.25, 2.3, 0.0]), ([0.25, 2.3, 0.0], [-0.15, 3.1, 0.1]), ([0.2, 2.2, 0.0], [0.95, 2.75, -0.1]), ([0.05, 1.9, 0.0], [-0.8, 2.6, 0.15])];
    for (a, b) in twigs {
        let (q, t) = seg(p, a, b);
        let h = hash((t * 7.0) as i32, (a[0] * 10.0) as i32, (b[0] * 10.0) as i32);
        if q < 0.06 {
            return d(0x5b4030);
        }
        if h > 0.35 && (t * 7.0).fract() < 0.75 && q < 0.17 {
            return d(if q < 0.09 { 0xf2c04a } else if h > 0.7 { 0xe8688a } else { 0xfbd8e0 });
        }
    }
    None
}

/// 桔梗花紋的大旗
fn banner(p: Vec3) -> Option<Dot> {
    if p.y < 0.22 && p.x.abs().max(p.z.abs()) < 0.45 {
        return d(0x8f8d86);
    }
    if (p.x + 0.95).hypot(p.z) < 0.08 || p.x.abs() < 1.0 && p.z.abs() < 0.06 && (3.0..3.1).contains(&p.y) || p.y < 0.35 && p.x < 0.0 && p.x > -1.0 && p.z.abs() < 0.08 {
        return d(0x3a2a22);
    }
    // 布有一點波浪
    let z = p.z - 0.09 * (p.x * 3.0 + p.y * 1.4).sin();
    if z.abs() > 0.05 || !(-0.88..1.05).contains(&p.x) || !(0.65..3.0).contains(&p.y) {
        return None;
    }
    let (u, v) = (p.x - 0.08, p.y - 1.85);
    let (r, a) = (u.hypot(v), v.atan2(u) - FRAC_PI_2);
    let petal = 0.42 + 0.26 * (a * 5.0).cos().max(-0.6);
    let edge = p.y < 0.78 || p.y > 2.86 || p.x > 0.94;
    d(if r < 0.1 { 0xf2d060 } else if r < petal { if (a * 5.0).cos() > 0.985 { 0xb8b0f0 } else { 0xf4f1ff } } else if edge { 0xe8c860 } else if spot(p, 6.0) < 0.3 { 0x52459f } else { 0x5c4fb0 })
}

/// 四折的金屏風,畫著紅葉
fn screen(p: Vec3) -> Option<Dot> {
    if p.x.abs() > 1.38 || p.y > 2.3 {
        return None;
    }
    let t = (p.x + 1.4) / 0.7;
    let zig = (t.fract() - 0.5).abs() * 2.0;
    let z = 0.3 * if t as i32 % 2 == 0 { zig } else { 1.0 - zig } - 0.1;
    if (p.z - z).abs() > 0.06 {
        return None;
    }
    let f = t.fract();
    if !(0.07..0.93).contains(&f) || p.y < 0.12 || p.y > 2.2 {
        return d(0x241c1a);
    }
    // 流水和葉子
    let water = (p.y - 0.7 - 0.18 * (p.x * 2.6).sin()).abs();
    let g = Vec3::new(p.x, p.y, 0.0);
    let h = spot(g, 4.2);
    let (u, v) = ((p.x * 4.2).rem_euclid(1.0) - 0.5, (p.y * 4.2).rem_euclid(1.0) - 0.5);
    if h > 0.5 && p.y > 0.95 && u.abs() + v.abs() < 0.48 {
        return d(if h > 0.8 { 0xc02c28 } else if h > 0.65 { 0xe0602c } else { 0x98222a });
    }
    d(if water < 0.05 || (0.12..0.16).contains(&water) { 0x3f7fa8 } else if spot(g, 5.0) < 0.3 { 0xe2b64a } else { 0xf0c85e })
}

/// 一串一串的紙鶴,從上面的圈垂下來
fn thousand(p: Vec3) -> Option<Dot> {
    if (1.15..1.3).contains(&p.x.abs()) && p.z.abs() < 0.08 && p.y < 3.05 || p.x.abs() < 1.45 && p.z.abs() < 0.08 && (2.95..3.1).contains(&p.y) || p.y < 0.12 && (1.0..1.45).contains(&p.x.abs()) && p.z.abs() < 0.4 {
        return d(0x9c3226);
    }
    if (2.75..2.85).contains(&p.y) && round(p) < 0.85 {
        return d(0xe8c860);
    }
    const C: [u32; 8] = [0xe2493f, 0xf08a2c, 0xf7c84a, 0x6ab04a, 0x3f9fd0, 0x4a62c8, 0x9a62c8, 0xf28ab0];
    for i in 0..13 {
        let (r, a) = if i < 9 { (0.72, i as f32 / 9.0 * TAU) } else { (0.3, i as f32 / 4.0 * TAU) };
        let (x, z) = (p.x - a.cos() * r, p.z - a.sin() * r);
        let low = 0.35 + 0.25 * hash(i, 3, 1) + if i < 9 { 0.35 } else { 0.0 };
        if p.y > low && p.y < 2.75 {
            let f = ((p.y - low) / 0.2).fract() - 0.5;
            if x.abs() * 0.8 + z.abs() + f.abs() * 0.24 < 0.15 {
                return d(if f > 0.25 { 0xffffff } else { C[(i as usize + ((p.y - low) / 0.6) as usize) % 8] });
            }
        }
    }
    None
}

/// 撐開的紙傘:r 多寬、h 多高
pub fn umbrella(p: Vec3, r: f32, h: f32, c: u32) -> Option<Dot> {
    let q = round(p);
    if q < 0.05 * r.max(0.8) && p.y > h * 0.12 && p.y < h + 0.12 * r {
        return d(0x5a3a28);
    }
    let top = h - q * 0.42;
    if q > r || (p.y - top).abs() > 0.07 {
        return None;
    }
    let a = ((p.z.atan2(p.x) / TAU + 1.0) * 16.0).fract();
    // 小把的看不清楚傘骨,就不畫
    d(if r > 1.0 && !(0.12..0.88).contains(&a) { 0x7a4a30 } else if (0.56..0.8).contains(&(q / r)) { 0xfff2d8 } else if r > 1.0 && q / r > 0.95 { 0x2b2320 } else { c })
}

/// 掉下來的星星:黑石頭,裂縫裡有光
fn star(p: Vec3) -> Option<Dot> {
    if p.y < 0.2 {
        return ((0.55..1.25).contains(&(round(p) + 0.15 * spot(p, 4.0)))).then(|| d(0x5a5450)).flatten();
    }
    let lump = 1.05 + 0.18 * (p.x * 3.1).sin() * (p.y * 2.7).cos() + 0.12 * (p.z * 4.0 + p.y).sin();
    if !ball(p, [0.0, 1.25, 0.0], [lump, lump * 1.05, lump * 0.95]) {
        // 飄在旁邊的小星光
        let bits = [[1.15f32, 2.2, 0.2], [-1.1, 1.9, 0.5], [0.4, 2.75, -0.5], [-0.7, 2.6, -0.3], [1.2, 0.9, 0.7]];
        return bits.iter().any(|b| { let q = (p - Vec3::from_array(*b)).abs(); q.x + q.y + q.z < 0.2 }).then(|| lit(0xfff3b0)).flatten();
    }
    let crack = ((p.x * 2.6 + (p.y * 3.0).sin()).sin() * (p.z * 2.4 + (p.x * 2.0).cos()).cos()).abs() < 0.1 || ((p.y * 2.9 + p.z * 1.7).sin() + (p.x * 2.2).cos()).abs() < 0.1;
    if crack { lit(if spot(p, 6.0) < 0.5 { 0x9fd0ff } else { 0xfff3b0 }) } else { d(if spot(p, 6.0) < 0.3 { 0x3a3a52 } else { 0x2a2a3c }) }
}

/// 一大束麥子,中間綁起來
fn wheat(p: Vec3) -> Option<Dot> {
    if (0.95..1.15).contains(&p.y) && round(p) < 0.42 {
        return d(0xb8322c);
    }
    for i in 0..11 {
        let (a, r) = if i == 0 { (0.0, 0.0) } else { (i as f32 * 2.4, if i < 5 { 0.4 } else { 0.85 }) };
        let (cx, cz) = (a.cos(), a.sin());
        let foot = [cx * r * 0.6, 0.0, cz * r * 0.6];
        let tie = [cx * r * 0.3, 1.05, cz * r * 0.3];
        let neck = [cx * r * 0.85, 2.05, cz * r * 0.85];
        let tip = [cx * r * 1.25, 2.95 - r * 0.45, cz * r * 1.25];
        if seg(p, foot, tie).0.min(seg(p, tie, neck).0) < 0.07 {
            return d(0xd0a63c);
        }
        // 穗:一顆一顆交錯
        let (q, t) = seg(p, neck, tip);
        let grain = ((t * 7.0).fract() - 0.5).abs();
        if t > 0.0 && t < 1.0 && q < (0.21 - 0.1 * t) * (1.15 - grain) {
            return d(if grain > 0.36 { 0xc08a24 } else if spot(p, 8.0) < 0.3 { 0xffe88a } else { 0xf6c840 });
        }
    }
    None
}

fn persimmon(p: Vec3) -> Option<Dot> {
    let a = p.z.atan2(p.x);
    let r = round(p);
    let lobe = 1.0 + 0.07 * (a * 4.0).cos().abs();
    if p.y > 1.85 {
        // 四片蒂和梗
        if r < 0.1 && p.y < 2.5 {
            return d(0x6a4a2a);
        }
        if (p.y - 2.0 - r * 0.1).abs() < 0.09 && r < 0.42 + 0.42 * (a * 2.0).cos().abs() {
            return d(if (a * 2.0).cos().abs() > 0.985 { 0x4a6a2a } else { 0x6a8f3a });
        }
    }
    if ball(p, [0.0, 1.05, 0.0], [1.28 * lobe, 1.02, 1.28 * lobe]) {
        // 左上角一塊反光
        return d(if ball(p, [-0.45, 1.6, 0.85], [0.35, 0.28, 0.4]) { 0xfff2b0 } else if spot(p, 5.0) < 0.25 { 0xffb63a } else { 0xf79a22 });
    }
    None
}
