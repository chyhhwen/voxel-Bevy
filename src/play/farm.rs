//! 種田:32 種作物、耕地、澆水、施肥、季節、雜交、收成、料理和吃了的效果。
//! 照網頁版的 CROPS / DISHES / growInfo / tickFarm / tryBreed / till / plant / waterAt / fertilize / harvest /
//! breakFarmBlock / eat / cookDish 搬過來。不依賴 Bevy,`cargo test` 測得到。
//!
//! 每格作物長了多少、每格耕地還會濕多久,放在區塊裡(`Chunk::farm`),跟著區塊存檔。
//! 時間用「農場時鐘」:遊戲裡的小時(一天 24 小時 = 現實 24 分鐘)。沒載入的區塊不動,載回來一次補上。

use crate::block::*;
use crate::items::{Bag, Id};
use crate::pets;
use crate::world::{CH, World, Y0};

pub const SEED0: Id = 200;
pub const CROP_ITEM0: Id = 300;
pub const DISH0: Id = 400;
pub const SEASONS: [&str; 4] = ["春", "夏", "秋", "冬"];
pub const DAYS_PER_SEASON: u32 = 2;

type C = [f32; 3];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arch {
    Grain,
    Root,
    Bush,
    Low,
    Star,
    Leafy,
    Tall,
    Cane,
    Gourd,
    Flower,
}

/// 一種作物。s:哪些季節長得好(1 春 2 夏 4 秋 8 冬)· g:幾個遊戲小時成熟 · r:收成後從多少重新長(0 = 重種)
/// w:耕地旁邊要有水 · p:賣價 · sd:種子價 · a、b:雜交的親代(-1 = 不是雜交來的)· f / l / x:果、葉、另一個顏色
pub struct Crop {
    pub n: &'static str,
    pub arch: Arch,
    pub ic: &'static str,
    pub s: u8,
    pub g: f32,
    pub r: f32,
    pub w: bool,
    #[allow(dead_code)] // 賣價、種子價:市集(第 7 段)用
    pub p: u32,
    #[allow(dead_code)]
    pub sd: u32,
    pub a: i8,
    pub b: i8,
    pub f: C,
    pub l: C,
    pub x: Option<C>,
    pub glow: bool,
    pub tall: bool,
    pub big: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fx {
    Run,
    Jump,
    Night,
    Dig,
    Yield,
    Breed,
    Hp,
}
pub const FX_ALL: [Fx; 7] = [Fx::Run, Fx::Jump, Fx::Night, Fx::Dig, Fx::Yield, Fx::Breed, Fx::Hp];
pub fn fx_name(f: Fx) -> &'static str {
    match f {
        Fx::Run => "跑快",
        Fx::Jump => "跳高",
        Fx::Night => "夜視",
        Fx::Dig => "挖快",
        Fx::Yield => "豐收",
        Fx::Breed => "雜交↑",
        Fx::Hp => "生命+2心",
    }
}

/// 一道料理。i:材料 [(作物, 幾個)] · heal:回幾點血(半顆心)· p:賣價 · fx:效果和秒數
pub struct Dish {
    pub n: &'static str,
    pub i: &'static [(usize, u16)],
    pub heal: i32,
    #[allow(dead_code)] // 市集(第 7 段)用
    pub p: u32,
    pub fx: &'static [(Fx, f32)],
    pub ic: &'static str,
    pub col: C,
}

pub const CROPS: [Crop; 32] = [
    Crop { n: "小麥", arch: Arch::Grain, ic: "ear", s: 7, g: 4.0, r: 0.0, w: false, p: 6, sd: 3, a: -1, b: -1, f: [222.0, 190.0, 92.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "胡蘿蔔", arch: Arch::Root, ic: "carrot", s: 7, g: 4.0, r: 0.0, w: false, p: 8, sd: 4, a: -1, b: -1, f: [240.0, 128.0, 36.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "馬鈴薯", arch: Arch::Root, ic: "potato", s: 7, g: 5.0, r: 0.0, w: false, p: 9, sd: 4, a: -1, b: -1, f: [196.0, 156.0, 96.0], l: [86.0, 136.0, 58.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "番茄", arch: Arch::Bush, ic: "round", s: 2, g: 6.0, r: 0.55, w: false, p: 10, sd: 6, a: -1, b: -1, f: [222.0, 48.0, 40.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "玉米", arch: Arch::Tall, ic: "cob", s: 6, g: 7.0, r: 0.0, w: false, p: 12, sd: 6, a: -1, b: -1, f: [246.0, 210.0, 70.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "高麗菜", arch: Arch::Leafy, ic: "head", s: 13, g: 5.0, r: 0.0, w: false, p: 10, sd: 5, a: -1, b: -1, f: [176.0, 218.0, 124.0], l: [96.0, 158.0, 70.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "稻米", arch: Arch::Grain, ic: "rice", s: 2, g: 6.0, r: 0.0, w: true, p: 11, sd: 5, a: -1, b: -1, f: [226.0, 214.0, 158.0], l: [88.0, 150.0, 64.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "甘蔗", arch: Arch::Cane, ic: "cane", s: 6, g: 6.0, r: 0.0, w: true, p: 10, sd: 5, a: -1, b: -1, f: [150.0, 196.0, 96.0], l: [98.0, 160.0, 70.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "甜椒", arch: Arch::Bush, ic: "bell", s: 2, g: 7.0, r: 0.55, w: false, p: 22, sd: 11, a: 3, b: 1, f: [250.0, 196.0, 36.0], l: [70.0, 138.0, 50.0], x: Some([226.0, 60.0, 40.0]), glow: false, tall: false, big: false },
    Crop { n: "洋蔥", arch: Arch::Root, ic: "onion", s: 3, g: 6.0, r: 0.0, w: false, p: 20, sd: 10, a: 2, b: 5, f: [214.0, 170.0, 206.0], l: [90.0, 150.0, 70.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "草莓", arch: Arch::Low, ic: "berry", s: 3, g: 7.0, r: 0.55, w: false, p: 28, sd: 14, a: 3, b: 7, f: [232.0, 36.0, 58.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "地瓜", arch: Arch::Root, ic: "yam", s: 6, g: 7.0, r: 0.0, w: false, p: 24, sd: 12, a: 2, b: 7, f: [184.0, 70.0, 108.0], l: [80.0, 130.0, 70.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "南瓜", arch: Arch::Gourd, ic: "pumpkin", s: 6, g: 9.0, r: 0.0, w: false, p: 35, sd: 17, a: 4, b: 1, f: [236.0, 138.0, 30.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "茄子", arch: Arch::Bush, ic: "eggplant", s: 6, g: 7.0, r: 0.55, w: false, p: 24, sd: 12, a: 3, b: 2, f: [108.0, 48.0, 140.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "大豆", arch: Arch::Bush, ic: "pod", s: 6, g: 6.0, r: 0.0, w: false, p: 20, sd: 10, a: 0, b: 6, f: [150.0, 192.0, 80.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "白蘿蔔", arch: Arch::Root, ic: "daikon", s: 12, g: 6.0, r: 0.0, w: false, p: 22, sd: 11, a: 1, b: 5, f: [242.0, 242.0, 236.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "向日葵", arch: Arch::Flower, ic: "sunflower", s: 2, g: 8.0, r: 0.0, w: false, p: 30, sd: 15, a: 4, b: 0, f: [250.0, 200.0, 30.0], l: [70.0, 138.0, 50.0], x: Some([110.0, 70.0, 30.0]), glow: false, tall: true, big: false },
    Crop { n: "辣椒", arch: Arch::Bush, ic: "chili", s: 2, g: 8.0, r: 0.6, w: false, p: 45, sd: 22, a: 8, b: 9, f: [222.0, 28.0, 28.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "西瓜", arch: Arch::Gourd, ic: "melon", s: 2, g: 11.0, r: 0.0, w: false, p: 70, sd: 35, a: 10, b: 12, f: [58.0, 150.0, 60.0], l: [70.0, 138.0, 50.0], x: Some([30.0, 96.0, 36.0]), glow: false, tall: false, big: false },
    Crop { n: "藍莓", arch: Arch::Bush, ic: "berries", s: 2, g: 9.0, r: 0.6, w: false, p: 50, sd: 25, a: 10, b: 13, f: [72.0, 92.0, 204.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "芋頭", arch: Arch::Root, ic: "taro", s: 6, g: 9.0, r: 0.0, w: true, p: 55, sd: 27, a: 11, b: 6, f: [152.0, 112.0, 162.0], l: [70.0, 140.0, 80.0], x: None, glow: false, tall: false, big: true },
    Crop { n: "花椰菜", arch: Arch::Leafy, ic: "cauli", s: 9, g: 9.0, r: 0.0, w: false, p: 60, sd: 30, a: 15, b: 5, f: [246.0, 240.0, 218.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "菊", arch: Arch::Flower, ic: "kiku", s: 1, g: 6.0, r: 0.0, w: false, p: 40, sd: 20, a: 9, b: 16, f: [250.0, 196.0, 40.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "茶", arch: Arch::Bush, ic: "leaf", s: 3, g: 8.0, r: 0.6, w: false, p: 42, sd: 21, a: 14, b: 5, f: [130.0, 200.0, 96.0], l: [44.0, 110.0, 44.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "紫蘇", arch: Arch::Flower, ic: "shiso", s: 2, g: 7.0, r: 0.0, w: false, p: 48, sd: 24, a: 16, b: 13, f: [150.0, 52.0, 100.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "梅", arch: Arch::Bush, ic: "ume", s: 6, g: 10.0, r: 0.6, w: false, p: 85, sd: 42, a: 23, b: 17, f: [206.0, 214.0, 90.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "柚子", arch: Arch::Bush, ic: "yuzu", s: 2, g: 13.0, r: 0.0, w: false, p: 150, sd: 75, a: 18, b: 17, f: [246.0, 200.0, 40.0], l: [70.0, 140.0, 70.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "葡萄", arch: Arch::Bush, ic: "grape", s: 4, g: 11.0, r: 0.6, w: false, p: 110, sd: 55, a: 19, b: 7, f: [112.0, 58.0, 150.0], l: [70.0, 138.0, 50.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "山葵", arch: Arch::Root, ic: "wasabi", s: 3, g: 10.0, r: 0.0, w: false, p: 120, sd: 60, a: 22, b: 10, f: [130.0, 190.0, 100.0], l: [56.0, 120.0, 56.0], x: None, glow: false, tall: false, big: false },
    Crop { n: "金南瓜", arch: Arch::Gourd, ic: "pumpkin", s: 4, g: 14.0, r: 0.0, w: false, p: 220, sd: 110, a: 18, b: 11, f: [250.0, 204.0, 56.0], l: [70.0, 138.0, 50.0], x: None, glow: true, tall: false, big: false },
    Crop { n: "星光果", arch: Arch::Star, ic: "star", s: 2, g: 16.0, r: 0.0, w: false, p: 400, sd: 200, a: 26, b: 27, f: [255.0, 228.0, 90.0], l: [70.0, 138.0, 50.0], x: None, glow: true, tall: false, big: false },
    Crop { n: "月光花", arch: Arch::Flower, ic: "moon", s: 12, g: 14.0, r: 0.0, w: false, p: 350, sd: 175, a: 28, b: 24, f: [140.0, 204.0, 255.0], l: [70.0, 138.0, 50.0], x: None, glow: true, tall: false, big: false },
];
pub const DISHES: [Dish; 37] = [
    Dish { n: "麵包", i: &[(0, 3)], heal: 4, p: 30, fx: &[], ic: "bread", col: [214.0, 160.0, 90.0] },
    Dish { n: "烤馬鈴薯", i: &[(2, 2)], heal: 5, p: 28, fx: &[], ic: "plate", col: [206.0, 160.0, 90.0] },
    Dish { n: "白飯", i: &[(6, 2)], heal: 5, p: 30, fx: &[], ic: "bowl", col: [246.0, 244.0, 236.0] },
    Dish { n: "醬烤玉米", i: &[(4, 2), (14, 1)], heal: 8, p: 55, fx: &[], ic: "plate", col: [222.0, 168.0, 70.0] },
    Dish { n: "蔬菜沙拉", i: &[(5, 1), (3, 1), (1, 1)], heal: 6, p: 50, fx: &[(Fx::Run, 60.0)], ic: "salad", col: [120.0, 190.0, 80.0] },
    Dish { n: "胡蘿蔔湯", i: &[(1, 2), (9, 1)], heal: 4, p: 60, fx: &[(Fx::Night, 180.0)], ic: "bowl", col: [240.0, 140.0, 50.0] },
    Dish { n: "醬油烏龍麵", i: &[(0, 2), (14, 1)], heal: 7, p: 65, fx: &[(Fx::Dig, 120.0)], ic: "noodle", col: [196.0, 150.0, 90.0] },
    Dish { n: "飯糰", i: &[(6, 2), (14, 1)], heal: 7, p: 60, fx: &[], ic: "onigiri", col: [246.0, 244.0, 236.0] },
    Dish { n: "味噌湯", i: &[(14, 2), (9, 1)], heal: 6, p: 70, fx: &[(Fx::Hp, 300.0)], ic: "bowl", col: [190.0, 140.0, 80.0] },
    Dish { n: "炒甜椒", i: &[(8, 2), (9, 1)], heal: 6, p: 80, fx: &[(Fx::Jump, 90.0)], ic: "plate", col: [250.0, 190.0, 40.0] },
    Dish { n: "辣炒茄子", i: &[(13, 1), (17, 1)], heal: 6, p: 110, fx: &[(Fx::Run, 120.0)], ic: "plate", col: [130.0, 50.0, 120.0] },
    Dish { n: "草莓蛋糕", i: &[(0, 2), (10, 2), (7, 1)], heal: 10, p: 150, fx: &[(Fx::Jump, 120.0)], ic: "cake", col: [236.0, 60.0, 80.0] },
    Dish { n: "地瓜球", i: &[(11, 2), (7, 1)], heal: 8, p: 90, fx: &[], ic: "balls", col: [230.0, 150.0, 70.0] },
    Dish { n: "南瓜煮物", i: &[(12, 1), (14, 1), (7, 1)], heal: 10, p: 120, fx: &[(Fx::Yield, 300.0)], ic: "bowl", col: [230.0, 150.0, 50.0] },
    Dish { n: "關東煮", i: &[(15, 1), (20, 1), (14, 1)], heal: 12, p: 170, fx: &[], ic: "bowl", col: [220.0, 190.0, 150.0] },
    Dish { n: "蔬菜天婦羅", i: &[(21, 1), (2, 1), (0, 1)], heal: 10, p: 160, fx: &[(Fx::Dig, 180.0)], ic: "tempura", col: [240.0, 200.0, 110.0] },
    Dish { n: "西瓜汁", i: &[(18, 1)], heal: 4, p: 110, fx: &[(Fx::Run, 90.0), (Fx::Jump, 90.0)], ic: "cup", col: [236.0, 70.0, 80.0] },
    Dish { n: "藍莓果醬", i: &[(19, 2), (7, 1)], heal: 3, p: 140, fx: &[(Fx::Breed, 300.0)], ic: "jar", col: [80.0, 90.0, 200.0] },
    Dish { n: "綠茶", i: &[(23, 2)], heal: 3, p: 110, fx: &[(Fx::Dig, 150.0), (Fx::Run, 60.0)], ic: "cup", col: [140.0, 200.0, 100.0] },
    Dish { n: "梅干", i: &[(25, 2), (7, 1)], heal: 2, p: 230, fx: &[(Fx::Run, 180.0)], ic: "jar", col: [196.0, 52.0, 60.0] },
    Dish { n: "柚子大福", i: &[(26, 1), (6, 2), (7, 1)], heal: 20, p: 360, fx: &[(Fx::Yield, 300.0)], ic: "daifuku", col: [250.0, 236.0, 170.0] },
    Dish { n: "葡萄汁", i: &[(27, 2)], heal: 8, p: 260, fx: &[(Fx::Night, 240.0)], ic: "cup", col: [120.0, 60.0, 150.0] },
    Dish { n: "山葵茶泡飯", i: &[(28, 1), (23, 1), (6, 1)], heal: 6, p: 250, fx: &[(Fx::Breed, 300.0), (Fx::Night, 120.0)], ic: "bowl", col: [180.0, 210.0, 140.0] },
    Dish { n: "星光甜點", i: &[(30, 1), (10, 1), (7, 1)], heal: 20, p: 800, fx: &[(Fx::Run, 300.0), (Fx::Jump, 300.0), (Fx::Night, 300.0), (Fx::Yield, 300.0), (Fx::Breed, 300.0)], ic: "starcake", col: [255.0, 226.0, 110.0] },
    Dish { n: "月光花茶", i: &[(31, 1), (23, 1)], heal: 10, p: 700, fx: &[(Fx::Night, 300.0), (Fx::Breed, 400.0)], ic: "cup", col: [150.0, 200.0, 255.0] },
    // 寵物帶回來的材料(編號 500 以上 = 物品編號)
    Dish { n: "煎蛋", i: &[(500, 1)], heal: 3, p: 20, fx: &[], ic: "egg", col: [250.0, 214.0, 80.0] },
    Dish { n: "番茄炒蛋", i: &[(3, 1), (500, 1)], heal: 6, p: 45, fx: &[(Fx::Dig, 120.0)], ic: "plate", col: [236.0, 120.0, 60.0] },
    Dish { n: "布丁", i: &[(500, 1), (501, 1)], heal: 6, p: 55, fx: &[(Fx::Jump, 120.0)], ic: "pudding", col: [246.0, 206.0, 110.0] },
    Dish { n: "熱牛奶", i: &[(501, 1)], heal: 3, p: 22, fx: &[(Fx::Hp, 120.0)], ic: "cup", col: [248.0, 246.0, 240.0] },
    Dish { n: "奶茶", i: &[(23, 1), (501, 1)], heal: 5, p: 95, fx: &[(Fx::Run, 120.0), (Fx::Night, 120.0)], ic: "cup", col: [206.0, 164.0, 116.0] },
    Dish { n: "蜂蜜水", i: &[(502, 1)], heal: 4, p: 45, fx: &[(Fx::Breed, 180.0)], ic: "cup", col: [242.0, 186.0, 60.0] },
    Dish { n: "蜂蜜蛋糕", i: &[(0, 2), (500, 1), (502, 1)], heal: 12, p: 170, fx: &[(Fx::Yield, 300.0)], ic: "cake", col: [236.0, 172.0, 60.0] },
    Dish { n: "松茸飯", i: &[(6, 2), (503, 1)], heal: 14, p: 280, fx: &[(Fx::Dig, 300.0), (Fx::Yield, 300.0)], ic: "bowl", col: [214.0, 190.0, 150.0] },
    // 釣到的魚(編號 520 起,fish.rs)
    Dish { n: "烤鯽魚", i: &[(520, 1)], heal: 4, p: 14, fx: &[], ic: "fish", col: [196.0, 146.0, 88.0] },
    Dish { n: "鹽烤香魚", i: &[(524, 1)], heal: 6, p: 38, fx: &[(Fx::Run, 90.0)], ic: "fish", col: [206.0, 176.0, 104.0] },
    Dish { n: "鮭魚飯糰", i: &[(6, 2), (525, 1)], heal: 10, p: 75, fx: &[(Fx::Dig, 180.0)], ic: "onigiri", col: [236.0, 140.0, 110.0] },
    Dish { n: "鰻魚飯", i: &[(6, 2), (527, 1), (14, 1)], heal: 14, p: 110, fx: &[(Fx::Hp, 300.0), (Fx::Night, 180.0)], ic: "bowl", col: [142.0, 82.0, 40.0] },
];

pub fn seed_crop(id: Id) -> Option<usize> {
    (SEED0..SEED0 + CROPS.len() as Id).contains(&id).then(|| (id - SEED0) as usize)
}
pub fn produce_crop(id: Id) -> Option<usize> {
    (CROP_ITEM0..CROP_ITEM0 + CROPS.len() as Id).contains(&id).then(|| (id - CROP_ITEM0) as usize)
}
pub fn dish_of(id: Id) -> Option<usize> {
    (DISH0..DISH0 + DISHES.len() as Id).contains(&id).then(|| (id - DISH0) as usize)
}
/// 料理材料用的物品(作物編號 → 收成的作物;100 以上就是物品編號,像雞蛋、牛奶)
pub fn ing_id(c: usize) -> Id {
    if c >= 100 { c as Id } else { CROP_ITEM0 + c as Id }
}

/// 第幾階:市集買得到的是 1,雜交出來的是兩個親代裡高的那個 +1
pub fn tier(c: usize) -> u8 {
    let cr = &CROPS[c];
    if cr.a < 0 { 1 } else { tier(cr.a as usize).max(tier(cr.b as usize)) + 1 }
}
/// 兩種作物雜交出什麼(一樣的作物 = 多長一株)
pub fn hybrid(a: usize, b: usize) -> Option<usize> {
    if a == b {
        return Some(a);
    }
    CROPS.iter().position(|c| c.a >= 0 && ((c.a as usize, c.b as usize) == (a, b) || (c.a as usize, c.b as usize) == (b, a)))
}
pub fn in_season(c: usize, season: usize) -> bool {
    CROPS[c].s >> season & 1 != 0
}
pub fn season_text(s: u8) -> String {
    (0..4).filter(|k| s >> k & 1 != 0).map(|k| SEASONS[k]).collect()
}
pub fn season_of(day: u32) -> usize {
    (((day.max(1) - 1) / DAYS_PER_SEASON) % 4) as usize
}

/// 農場的狀態:時鐘、發現了哪些作物、收成過幾次、料理的效果
#[derive(bevy::prelude::Resource)]
pub struct Farm {
    /// 農場時鐘(遊戲小時)
    pub hours: f64,
    /// 離上次算田過了幾秒(一秒算四次)
    acc: f32,
    /// 發現過的作物(一個位元一種)。一開始就有市集買得到的八種
    pub discovered: u32,
    pub harvested: [u32; 32],
    /// 料理的效果還剩幾秒(照 FX_ALL 的順序)
    pub buffs: [f32; 7],
}

impl Default for Farm {
    fn default() -> Self {
        Farm { hours: 0.0, acc: 0.0, discovered: 0xff, harvested: [0; 32], buffs: [0.0; 7] }
    }
}

impl Farm {
    /// 認得這種作物(料理材料 100 以上的不是作物,一律算認得)
    pub fn known(&self, c: usize) -> bool {
        c >= 100 || (c < 32 && self.discovered >> c & 1 != 0)
    }
    pub fn buff(&self, f: Fx) -> bool {
        self.buffs[f as usize] > 0.0
    }
    pub fn known_count(&self) -> u32 {
        self.discovered.count_ones()
    }
    /// 時間往前走 dt 秒、農場時鐘走 dh 小時。回傳要不要現在算田(一秒四次)
    pub fn advance(&mut self, dt: f32, dh: f64) -> bool {
        self.hours += dh;
        for b in self.buffs.iter_mut() {
            *b = (*b - dt).max(0.0);
        }
        self.acc += dt;
        if self.acc >= 0.25 {
            self.acc = 0.0;
            return true;
        }
        false
    }
    /// 存檔一行:時鐘 發現 收成×32 效果×7
    pub fn to_text(&self) -> String {
        let mut s = format!("{} {}", self.hours, self.discovered);
        for h in self.harvested {
            s += &format!(" {h}");
        }
        for b in self.buffs {
            s += &format!(" {}", b.round() as i32);
        }
        s
    }
    pub fn from_text(t: &str) -> Farm {
        let v: Vec<&str> = t.split_whitespace().collect();
        let mut f = Farm::default();
        if let Some(h) = v.first().and_then(|s| s.parse::<f64>().ok()).filter(|h| h.is_finite() && *h >= 0.0) {
            f.hours = h;
        }
        if let Some(d) = v.get(1).and_then(|s| s.parse::<u32>().ok()) {
            f.discovered = d | 0xff;
        }
        for k in 0..32 {
            f.harvested[k] = v.get(2 + k).and_then(|s| s.parse().ok()).unwrap_or(0);
        }
        for k in 0..7 {
            f.buffs[k] = v.get(34 + k).and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0).clamp(0.0, 3600.0);
        }
        f
    }
}

/// 算田的時候要知道的外面的事
pub struct Env<'a> {
    pub season: usize,
    /// (x, z) 那裡正在下雨嗎(下雪不算;各地區天氣不一樣)
    pub rain: &'a dyn Fn(i32, i32) -> bool,
    /// 太陽在地平線上
    pub sun_up: bool,
    /// 這格的火把光 0–14
    pub torch: &'a dyn Fn(i32, i32, i32) -> u8,
    /// 這種能力的寵物在 (x, y, z) 的 r 格內嗎(兔子、蜜蜂、烏龜)
    pub pet: &'a dyn Fn(pets::Abil, [f32; 3], f32) -> bool,
    /// 還能孵幾隻(寵物上限扣掉已有的)
    pub hatch_room: usize,
}

/// 種田的消息:發現新品種
#[derive(Debug, PartialEq)]
pub enum News {
    Found(usize),
    /// 蛋孵出來了:哪種蛋、在哪(那格已經變成空氣)
    Hatch(u8, [i32; 3]),
}

// ---- 環境 ----

fn wet_farm(b: u8) -> bool {
    b == FARM_W || b == FARM_FW
}
/// 這格到天空之間沒有擋光的東西(玻璃、樹葉不算)
pub fn sky_open(w: &World, x: i32, y: i32, z: i32) -> bool {
    for yy in y + 1..CH {
        let b = w.get(x, yy, z);
        if solid(b) && b != GLASS && !leafy(b) {
            return false;
        }
    }
    true
}
/// 溫室:上面第一個實心的東西是玻璃
pub fn under_glass(w: &World, x: i32, y: i32, z: i32) -> bool {
    for yy in y + 1..CH {
        let b = w.get(x, yy, z);
        if b == GLASS {
            return true;
        }
        if solid(b) {
            return false;
        }
    }
    false
}
/// 耕地緊鄰著水(稻米、甘蔗、芋頭要)
pub fn water_beside(w: &World, x: i32, y: i32, z: i32) -> bool {
    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| w.get(x + dx, y, z + dz) == WATER)
}
/// 耕地 4 格內(同一層或高一層)有水,或在灑水器 3×3 / 高級灑水器 5×5 裡
pub fn near_water(w: &World, x: i32, y: i32, z: i32) -> bool {
    for dy in 0..=1 {
        for dz in -4..=4i32 {
            for dx in -4..=4i32 {
                let r = dx.abs().max(dz.abs());
                match w.get(x + dx, y + dy, z + dz) {
                    WATER => return true,
                    SPRINK2 if r <= 2 => return true,
                    SPRINK if r <= 1 => return true,
                    _ => {}
                }
            }
        }
    }
    false
}

/// 一格作物長多快(倍數)和原因(準心提示看得到)
pub fn grow_info(w: &World, (x, y, z): (i32, i32, i32), env: &Env) -> (f32, Vec<&'static str>) {
    let b = w.get(x, y, z);
    let mut rate = 1.0;
    let mut notes = Vec::new();
    if b < CROP0 {
        return (rate, notes);
    }
    let c = crop_of(b);
    let soil = w.get(x, y - 1, z);
    if !wet_farm(soil) {
        rate *= 0.25;
        notes.push("缺水");
    }
    if CROPS[c].w && !water_beside(w, x, y - 1, z) {
        rate *= 0.1;
        notes.push("旁邊要有水");
    }
    if !in_season(c, env.season) {
        if under_glass(w, x, y, z) {
            notes.push("溫室");
        } else {
            rate *= 0.25;
            notes.push("非當季");
        }
    }
    let lit = (env.sun_up && sky_open(w, x, y, z)) || (env.torch)(x, y, z) >= 8;
    if !lit {
        rate *= 0.4;
        notes.push("太暗");
    }
    if soil == FARM_F || soil == FARM_FW {
        rate *= 1.5;
        notes.push("施肥");
    }
    if (env.pet)(pets::Abil::Grow, [x as f32 + 0.5, y as f32, z as f32 + 0.5], 6.0) {
        rate *= 1.3;
        notes.push("兔子幫忙");
    }
    (rate, notes)
}

/// 準心指著農場的東西時的說明(作物進度、耕地乾濕、雜草、床、灑水器)
pub fn tip(w: &World, [x, y, z]: [i32; 3], env: &Env) -> Option<String> {
    let b = w.get(x, y, z);
    Some(if b >= CROP0 {
        let cr = &CROPS[crop_of(b)];
        if stage_of(b) == 3 {
            format!("{} · 成熟了,右鍵收成", cr.n)
        } else {
            let (_, notes) = grow_info(w, (x, y, z), env);
            let pct = (w.farm_v(x, y, z) * 100.0) as i32;
            let more = if notes.is_empty() { String::new() } else { format!(" · {}", notes.join("、")) };
            format!("{} · {}%{}", cr.n, pct, more)
        }
    } else if is_farm(b) {
        format!("耕地 · {}{}", if wet_farm(b) { "濕潤" } else { "乾" }, if b >= FARM_F { " · 已施肥" } else { "" })
    } else {
        match b {
            TALL => "雜草 · 拔掉有機會掉種子".into(),
            22..=24 => {
                let pct = ((w.farm_v(x, y, z) * 100.0) as i32).min(99);
                let more = if env.hatch_room == 0 {
                    " · 寵物太多了,孵不出來"
                } else if (env.torch)(x, y, z) >= 12 {
                    " · 竹燈籠保暖中,孵得快一倍"
                } else {
                    " · 旁邊放竹燈籠孵得快一倍"
                };
                format!("{} · 孵化 {pct}%{more}", name(b))
            }
            _ if is_bed(b) => "被褥 · 晚上右鍵睡到天亮".into(),
            _ if is_door(b) => format!("拉門 · 右鍵{}", if door_open(b) { "關上" } else { "打開" }),
            SPRINK => "灑水器 · 周圍 3×3的耕地保持濕潤".into(),
            SPRINK2 => "高級灑水器 · 周圍 5×5的耕地保持濕潤".into(),
            _ => return None,
        }
    })
}

/// 正在生效的料理效果:「跑快 0:42、夜視 2:10」
pub fn buff_text(f: &Farm) -> String {
    let v: Vec<String> = FX_ALL
        .iter()
        .filter(|&&e| f.buffs[e as usize] > 0.0)
        .map(|&e| {
            let t = f.buffs[e as usize].ceil() as i32;
            format!("{} {}:{:02}", fx_name(e), t / 60, t % 60)
        })
        .collect();
    v.join("、")
}

/// 算一次田:耕地乾濕、作物長大、空耕地長出雜交的新品種
pub fn tick(w: &mut World, f: &mut Farm, env: &Env, rnd: &mut dyn FnMut() -> f32) -> Vec<News> {
    let mut news = Vec::new();
    let breed = f.buff(Fx::Breed);
    for ((x, y, z), dh) in w.farm_cells(f.hours) {
        let b = w.get(x, y, z);
        if is_farm(b) {
            let mut v = w.farm_v(x, y, z);
            if near_water(w, x, y, z)
                || ((env.rain)(x, z) && sky_open(w, x, y, z))
                || (env.pet)(pets::Abil::Wet, [x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5], 3.0)
            {
                v = 24.0;
            } else {
                v = (v - dh).max(0.0);
            }
            let fert = b >= FARM_F;
            let want = match (v > 0.0, fert) {
                (true, true) => FARM_FW,
                (true, false) => FARM_W,
                (false, true) => FARM_F,
                (false, false) => FARM,
            };
            if want != b {
                w.set(x, y, z, want);
            }
            w.set_farm_v(x, y, z, v);
            if y + 1 < CH
                && w.get(x, y + 1, z) == AIR
                && let pollen = (env.pet)(pets::Abil::Pollen, [x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5], 8.0)
                && let Some(c) = try_breed(w, (x, y + 1, z), dh, v > 0.0, breed, pollen, rnd)
                && f.discovered >> c & 1 == 0
            {
                f.discovered |= 1 << c;
                news.push(News::Found(c));
            }
        } else if b >= CROP0 {
            if !is_farm(w.get(x, y - 1, z)) {
                w.set(x, y, z, AIR); // 底下的耕地沒了
                continue;
            }
            if stage_of(b) == 3 {
                continue;
            }
            let c = crop_of(b);
            let v = (w.farm_v(x, y, z) + dh / CROPS[c].g * grow_info(w, (x, y, z), env).0).min(1.0);
            let st = if v >= 1.0 { 3 } else { ((v * 3.0) as u8).min(2) };
            if st != stage_of(b) {
                w.set(x, y, z, crop_id(c, st));
            }
            w.set_farm_v(x, y, z, v);
        } else if (22..=24).contains(&b) {
            // 寵物蛋:慢慢孵,旁邊有火把快一倍
            let fast = if (env.torch)(x, y, z) >= 12 { 2.0 } else { 1.0 };
            let v = w.farm_v(x, y, z) + dh / pets::egg_hours(b) * fast;
            let hatched = news.iter().filter(|n| matches!(n, News::Hatch(..))).count();
            if v >= 1.0 && hatched < env.hatch_room {
                w.set(x, y, z, AIR);
                news.push(News::Hatch(b, [x, y, z]));
            } else {
                w.set_farm_v(x, y, z, v.min(1.0));
            }
        }
    }
    news
}

/// 空耕地旁邊有兩株成熟的作物:有機會長出它們的雜交種(或一樣的作物)
fn try_breed(
    w: &mut World,
    (x, y, z): (i32, i32, i32),
    dh: f32,
    wet: bool,
    breed: bool,
    pollen: bool,
    rnd: &mut dyn FnMut() -> f32,
) -> Option<usize> {
    let mut ripe = Vec::new();
    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let b = w.get(x + dx, y, z + dz);
        if b >= CROP0 && stage_of(b) == 3 {
            ripe.push(crop_of(b));
        }
    }
    if ripe.len() < 2 {
        return None;
    }
    let n = ripe.len();
    let i = (rnd() * n as f32) as usize % n;
    let j = (i + 1 + (rnd() * (n - 1) as f32) as usize % (n - 1)) % n;
    let (a, b) = (ripe[i], ripe[j]);
    let child = hybrid(a, b)?;
    let lambda = if a == b { 0.6 } else { 1.5 / tier(child) as f32 } * if wet { 1.0 } else { 0.3 } * if breed { 2.5 } else { 1.0 } * if pollen { 2.0 } else { 1.0 };
    if rnd() >= 1.0 - (-lambda * dh).exp() {
        return None;
    }
    w.set(x, y, z, crop_id(child, 0));
    w.set_farm_v(x, y, z, 0.0);
    Some(child)
}

// ---- 玩家做的事 ----

/// 準心指的耕地:耕地本身,或作物、雜草底下的
pub fn farm_at(w: &World, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
    let b = w.get(x, y, z);
    if !is_farm(b) && (b >= CROP0 || b == TALL) && is_farm(w.get(x, y - 1, z)) {
        return Some([x, y - 1, z]);
    }
    is_farm(b).then_some([x, y, z])
}

/// 鋤頭:上面空著的草地或泥土變耕地(鐵鋤以上一次 3×3)。回傳翻了哪幾格
pub fn till(w: &mut World, [x0, y0, z0]: [i32; 3], tier: u8) -> Vec<[i32; 3]> {
    let r = if tier >= 3 { 1 } else { 0 };
    let y = y0 - if w.get(x0, y0, z0) == TALL { 1 } else { 0 };
    let mut done = Vec::new();
    for dz in -r..=r {
        for dx in -r..=r {
            let (x, z) = (x0 + dx, z0 + dz);
            if !w.loaded(x, z) || !(Y0..CH - 1).contains(&y) {
                continue;
            }
            let b = w.get(x, y, z);
            let up = w.get(x, y + 1, z);
            if (b == GRASS || b == DIRT) && (up == AIR || up == TALL) {
                if up == TALL {
                    w.set(x, y + 1, z, AIR);
                }
                w.set(x, y, z, FARM);
                done.push([x, y, z]);
            }
        }
    }
    done
}

/// 種下去:耕地上面空著(或只有雜草)才行。成功回傳 Some(提醒的話,可能是空的)
pub fn plant(w: &mut World, o: [i32; 3], c: usize, season: usize) -> Option<String> {
    let [x, y, z] = farm_at(w, o)?;
    let up = w.get(x, y + 1, z);
    if y + 1 >= CH || (up != AIR && up != TALL) {
        return None;
    }
    w.set(x, y + 1, z, crop_id(c, 0));
    w.set_farm_v(x, y + 1, z, 0.0);
    let cr = &CROPS[c];
    Some(if !in_season(c, season) && !under_glass(w, x, y + 1, z) {
        format!("{}不是{}天的作物,會長得很慢(溫室裡不受季節影響)", cr.n, SEASONS[season])
    } else if cr.w && !water_beside(w, x, y, z) {
        format!("{}要種在水旁邊(耕地緊鄰水方塊)", cr.n)
    } else {
        String::new()
    })
}

/// 澆水壺:準心那格周圍 3×3 的耕地濕一整天
pub fn water_at(w: &mut World, o: [i32; 3]) -> Option<[i32; 3]> {
    let [x0, y, z0] = farm_at(w, o)?;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let (x, z) = (x0 + dx, z0 + dz);
            let b = w.get(x, y, z);
            if is_farm(b) {
                w.set(x, y, z, if b >= FARM_F { FARM_FW } else { FARM_W });
                w.set_farm_v(x, y, z, 24.0);
            }
        }
    }
    Some([x0, y, z0])
}

/// 施肥:還沒施過的耕地(作物長快 1.5 倍、收成可能多一個)
pub fn fertilize(w: &mut World, o: [i32; 3]) -> Option<[i32; 3]> {
    let [x, y, z] = farm_at(w, o)?;
    let b = w.get(x, y, z);
    if b >= FARM_F {
        return None;
    }
    let v = w.farm_v(x, y, z);
    w.set(x, y, z, b + 2);
    w.set_farm_v(x, y, z, v);
    Some([x, y, z])
}

/// 收成拿到什麼
#[derive(Debug, PartialEq)]
pub struct Harvest {
    pub crop: usize,
    pub n: u16,
    pub seeds: u16,
    /// 稀有作物底下藏著一顆稀有寵物蛋
    pub egg: bool,
}

/// 收成熟的作物:作物和種子。replant(右鍵收)就地重種,收成後會再長的從一半開始
pub fn harvest(w: &mut World, f: &mut Farm, [x, y, z]: [i32; 3], replant: bool, rnd: &mut dyn FnMut() -> f32) -> Harvest {
    let b = w.get(x, y, z);
    let c = crop_of(b);
    let cr = &CROPS[c];
    let soil = w.get(x, y - 1, z);
    let n = 1 + (rnd() < 0.5) as u16 + f.buff(Fx::Yield) as u16 + (soil >= FARM_F && is_farm(soil) && rnd() < 0.5) as u16;
    let seeds = if replant { (rnd() < 0.3) as u16 } else { 1 + (rnd() < 0.5) as u16 };
    let egg = tier(c) >= 4 && rnd() < 0.03;
    f.harvested[c] += 1;
    if replant {
        let st = if cr.r > 0.0 { ((cr.r * 3.0) as u8).min(2) } else { 0 };
        w.set(x, y, z, crop_id(c, st));
        w.set_farm_v(x, y, z, cr.r);
    } else {
        w.set(x, y, z, AIR);
    }
    Harvest { crop: c, n, seeds, egg }
}

/// 挖掉作物或雜草拿到的東西(作物、種子)。回傳 [(物品, 數量)] 和要顯示的話
pub fn break_plant(
    w: &mut World,
    f: &mut Farm,
    [x, y, z]: [i32; 3],
    season: usize,
    rnd: &mut dyn FnMut() -> f32,
) -> (Vec<(Id, u16)>, String) {
    let b = w.get(x, y, z);
    if b >= CROP0 {
        if stage_of(b) == 3 {
            let h = harvest(w, f, [x, y, z], false, rnd);
            return harvest_loot(&h);
        }
        w.set(x, y, z, AIR);
        return (vec![(SEED0 + crop_of(b) as Id, 1)], String::new());
    }
    if b == TALL {
        // 雜草有時候藏著種子,通常是當季的
        w.set(x, y, z, AIR);
        let mut got = Vec::new();
        let mut msg = String::new();
        if rnd() < 0.35 {
            let mut c = (rnd() * 8.0) as usize % 8;
            if !in_season(c, season) {
                c = (rnd() * 8.0) as usize % 8;
            }
            got.push((SEED0 + c as Id, 1));
            msg = format!("撿到 {}種子", CROPS[c].n);
        }
        // 網頁版:種子和蛋分開擲,可能兩個都拿到(蛋的訊息比較重要)
        if rnd() < 0.015 {
            got.push((EGG as Id, 1));
            msg = "草叢裡藏著一顆寵物蛋!放在地上就會慢慢孵化".into();
        }
        return (got, msg);
    }
    (Vec::new(), String::new())
}
pub fn harvest_loot(h: &Harvest) -> (Vec<(Id, u16)>, String) {
    let mut v = vec![(CROP_ITEM0 + h.crop as Id, h.n)];
    let mut msg = format!("+{} {}", h.n, CROPS[h.crop].n);
    if h.seeds > 0 {
        v.push((SEED0 + h.crop as Id, h.seeds));
        msg += &format!("  +{} 種子", h.seeds);
    }
    if h.egg {
        v.push((EGG as Id + 1, 1));
        msg = format!("在{}底下找到一顆稀有寵物蛋!", CROPS[h.crop].n);
    }
    (v, msg)
}

// ---- 料理 ----

pub fn can_cook(bag: &Bag, j: usize) -> bool {
    DISHES[j].i.iter().all(|&(c, k)| bag.has(ing_id(c), k)) && bag.room_for(DISH0 + j as Id, 1) > 0
}
/// 煮一道:材料夠、背包放得下才煮
pub fn cook(bag: &mut Bag, j: usize) -> bool {
    if !can_cook(bag, j) {
        return false;
    }
    for &(c, k) in DISHES[j].i {
        bag.take(ing_id(c), k);
    }
    bag.give(DISH0 + j as Id, 1, 0);
    true
}
/// 吃下去:效果(同一種取比較長的)和回多少血。回傳要顯示的話
pub fn eat(f: &mut Farm, j: usize) -> String {
    let d = &DISHES[j];
    for &(e, s) in d.fx {
        let b = &mut f.buffs[e as usize];
        *b = b.max(s);
    }
    let fx: Vec<&str> = d.fx.iter().map(|&(e, _)| fx_name(e)).collect();
    if fx.is_empty() { d.n.to_string() } else { format!("{} · {}", d.n, fx.join("、")) }
}
/// 料理效果那一行(料理頁、物品說明)
pub fn fx_text(d: &Dish) -> String {
    let mut s = format!("回血 {} 心", d.heal as f32 / 2.0);
    for &(e, t) in d.fx {
        let t = t as i32;
        s += &if t >= 60 { format!(" · {} {} 分", fx_name(e), t as f32 / 60.0) } else { format!(" · {} {} 秒", fx_name(e), t) };
    }
    s
}
