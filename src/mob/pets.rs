//! 寵物:野生動物、馴服、跟著你、幫忙種田、早上帶東西回來、寵物蛋孵化。
//! 照網頁版的 PETS / spawnAnimal / petStep / tickPets / petChores / petsMorning / hatchEgg / petUse。
//! 召喚出來的狗、狐狸、小龍(東方的龍)(職業技能)在 mobs.rs 的 allies,這裡只管野生的和馴服的。
//! 每隻動物是一個實體(身上是 `Pet`);要一次看全部、改全部時用 `pen()` 借成一排(`Pen`),跟怪物的 `Herd` 一樣。

use crate::block::*;
use crate::farm::{self, CROP_ITEM0, CROPS, Farm, SEED0};
use crate::items::Id;
use crate::mobs::{self, Held, Kind, Puff, body_hits, line_blocked, solid_at};
use crate::physics;
use crate::world::{CH, World, Y0};

pub const ITEM_EGG: Id = 500;
pub const ITEM_MILK: Id = 501;
pub const ITEM_HONEY: Id = 502;
pub const ITEM_TRUFFLE: Id = 503;
/// 圖鑑和寵物頁的頭像(物品圖示的編號,不是真的物品)
pub const PET_ICON0: Id = 600;
pub const PET_MAX: usize = 20;
pub const WILD_MAX: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Abil {
    Guard,
    Gift,
    Egg,
    Milk,
    Grow,
    Truffle,
    Weed,
    Pollen,
    Wet,
    Forage,
    Night,
    Coin,
    Dragon,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hab {
    Grass,
    Forest,
    Shore,
    Beach,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Time {
    Day,
    Dusk,
    Night,
}

pub fn hab_name(h: Hab) -> &'static str {
    match h {
        Hab::Grass => "草地",
        Hab::Forest => "樹林裡",
        Hab::Shore => "水邊的草地",
        Hab::Beach => "水邊的沙灘",
    }
}
pub fn time_name(t: Time) -> &'static str {
    match t {
        Time::Day => "白天",
        Time::Dusk => "傍晚到夜裡",
        Time::Night => "夜裡",
    }
}

/// 一種動物。food:最愛吃的物品 · hab:出現在哪 · sea:哪幾季(位元)· w:出現的權重(0 = 只能孵出來)·
/// tame:每餵一次馴服的機率 · dmg:會咬怪物 · r、h:身體半徑和高 · fly:飛多高 · hop:用跳的
pub struct PetKind {
    pub n: &'static str,
    pub food: Id,
    pub hab: &'static [Hab],
    pub time: Time,
    pub sea: u8,
    pub w: f32,
    pub tame: f32,
    pub abil: Abil,
    pub dmg: i32,
    pub spd: f32,
    pub r: f32,
    pub h: f32,
    pub fly: f32,
    pub hop: bool,
    pub text: &'static str,
}

pub const NAMES: [&str; 30] = [
    "小白", "小黑", "小豆", "小玉", "福丸", "小太郎", "丸子", "團子", "麻糬", "抹茶", "花子", "大福", "小鐵", "小春", "櫻",
    "小梅", "年糕", "銀杏", "芝麻", "黑糖", "小虎", "金太", "斑斑", "雪球", "棉花", "小橘", "烏龍", "小葵", "仙貝", "栗子",
];
/// 小龍是第幾種
pub const DRAGON: usize = 12;
/// 每種蛋孵出什麼:[(種類, 權重)]
pub fn egg_pool(egg: u8) -> &'static [(usize, f32)] {
    match egg {
        22 => &[(0, 5.0), (1, 4.0), (2, 5.0), (3, 4.0), (4, 5.0), (5, 4.0), (6, 3.0), (7, 3.0), (8, 3.0)],
        23 => &[(9, 5.0), (10, 5.0), (11, 4.0), (7, 2.0), (8, 2.0), (DRAGON, 1.0)],
        _ => &[(DRAGON, 1.0)],
    }
}
/// 孵化要幾個遊戲小時(旁邊有火把快一倍)
pub fn egg_hours(egg: u8) -> f32 {
    match egg {
        22 => 16.0,
        23 => 24.0,
        _ => 48.0,
    }
}

/// 模型(跟怪物同一種格式,mobview.rs 畫)
pub static LOOKS: [Kind; 13] = [
    mobs::k("狗", 1, 4.4, 5, 1.0, 1.0, 0, 0.0, -1, 0,
        [[184, 132, 82, 0], [226, 194, 146, 0], [230, 190, 70, 0], [52, 98, 196, 0]], 28,
        &[[-0.17, 0.3, -0.32, 0.17, 0.6, 0.3, 0.0, 0.0],
          [-0.12, 0.32, 0.3, 0.12, 0.54, 0.33, 1.0, 2.0],
          [-0.15, 0.46, 0.26, 0.15, 0.76, 0.52, 0.0, 18.0],
          [-0.08, 0.48, 0.52, 0.08, 0.6, 0.64, 1.0, 2.0],
          [-0.035, 0.44, 0.56, 0.035, 0.49, 0.62, 4.0, 2.0],
          [-0.19, 0.54, 0.3, -0.15, 0.76, 0.42, 0.0, 2.0],
          [0.15, 0.54, 0.3, 0.19, 0.76, 0.42, 0.0, 2.0],
          [-0.16, 0.43, 0.23, 0.16, 0.5, 0.34, 3.0, 0.0],
          [-0.03, 0.38, 0.33, 0.03, 0.44, 0.37, 2.0, 0.0],
          [-0.15, 0.0, 0.16, -0.06, 0.32, 0.25, 0.0, 1.0],
          [-0.155, 0.0, 0.155, -0.055, 0.07, 0.255, 1.0, 128.0],
          [0.06, 0.0, 0.16, 0.15, 0.32, 0.25, 0.0, 33.0],
          [0.055, 0.0, 0.155, 0.155, 0.07, 0.255, 1.0, 128.0],
          [-0.15, 0.0, -0.28, -0.06, 0.32, -0.19, 0.0, 33.0],
          [-0.155, 0.0, -0.285, -0.055, 0.07, -0.185, 1.0, 128.0],
          [0.06, 0.0, -0.28, 0.15, 0.32, -0.19, 0.0, 1.0],
          [0.055, 0.0, -0.285, 0.155, 0.07, -0.185, 1.0, 128.0],
          [-0.03, 0.52, -0.42, 0.03, 0.6, -0.3, 0.0, 8.0],
          [-0.04, 0.58, -0.47, 0.04, 0.78, -0.38, 1.0, 128.0]]),
    mobs::k("貓", 1, 4.0, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[232, 150, 66, 0], [176, 100, 42, 0], [248, 236, 222, 0], [240, 150, 165, 0]], 29,
        &[[-0.12, 0.24, -0.28, 0.12, 0.46, 0.24, 0.0, 0.0],
          [-0.08, 0.26, 0.24, 0.08, 0.42, 0.26, 2.0, 2.0],
          [-0.12, 0.36, 0.2, 0.12, 0.58, 0.4, 0.0, 18.0],
          [-0.06, 0.36, 0.4, 0.06, 0.44, 0.44, 2.0, 2.0],
          [-0.02, 0.43, 0.435, 0.02, 0.455, 0.45, 3.0, 2.0],
          [-0.12, 0.58, 0.26, -0.05, 0.68, 0.32, 0.0, 2.0],
          [0.05, 0.58, 0.26, 0.12, 0.68, 0.32, 0.0, 2.0],
          [-0.105, 0.58, 0.32, -0.065, 0.65, 0.325, 3.0, 2.0],
          [0.065, 0.58, 0.32, 0.105, 0.65, 0.325, 3.0, 2.0],
          [-0.125, 0.33, 0.17, 0.125, 0.39, 0.3, 4.0, 0.0],
          [-0.045, 0.26, 0.28, 0.045, 0.35, 0.33, 4.0, 0.0],
          [-0.1, 0.0, 0.12, -0.04, 0.25, 0.18, 0.0, 1.0],
          [-0.105, 0.0, 0.115, -0.035, 0.07, 0.185, 2.0, 128.0],
          [0.04, 0.0, 0.12, 0.1, 0.25, 0.18, 0.0, 33.0],
          [0.035, 0.0, 0.115, 0.105, 0.07, 0.185, 2.0, 128.0],
          [-0.1, 0.0, -0.24, -0.04, 0.25, -0.18, 0.0, 33.0],
          [-0.105, 0.0, -0.245, -0.035, 0.07, -0.175, 2.0, 128.0],
          [0.04, 0.0, -0.24, 0.1, 0.25, -0.18, 0.0, 1.0],
          [0.035, 0.0, -0.245, 0.105, 0.07, -0.175, 2.0, 128.0],
          [-0.025, 0.4, -0.33, 0.025, 0.46, -0.26, 0.0, 8.0],
          [-0.03, 0.44, -0.36, 0.03, 0.8, -0.3, 0.0, 128.0]]),
    mobs::k("雞", 1, 3.0, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[246, 244, 238, 0], [214, 40, 40, 0], [240, 170, 40, 0], [226, 222, 214, 0]], 30,
        &[[-0.13, 0.18, -0.16, 0.13, 0.42, 0.16, 0.0, 0.0],
          [-0.07, 0.4, 0.06, 0.07, 0.6, 0.18, 0.0, 18.0],
          [-0.03, 0.48, 0.18, 0.03, 0.53, 0.25, 2.0, 2.0],
          [-0.02, 0.6, 0.06, 0.02, 0.68, 0.18, 1.0, 2.0],
          [-0.02, 0.41, 0.16, 0.02, 0.48, 0.2, 1.0, 2.0],
          [-0.16, 0.22, -0.12, -0.13, 0.38, 0.12, 3.0, 4.0],
          [-0.06, 0.0, -0.02, -0.03, 0.18, 0.02, 2.0, 1.0],
          [-0.08, 0.0, -0.03, -0.01, 0.02, 0.07, 2.0, 128.0],
          [0.03, 0.0, -0.02, 0.06, 0.18, 0.02, 2.0, 33.0],
          [0.01, 0.0, -0.03, 0.08, 0.02, 0.07, 2.0, 128.0],
          [0.13, 0.22, -0.12, 0.16, 0.38, 0.12, 3.0, 4.0],
          [-0.07, 0.32, -0.24, 0.07, 0.56, -0.14, 0.0, 8.0]]),
    mobs::k("牛", 1, 3.0, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[244, 242, 236, 0], [44, 40, 38, 0], [236, 160, 160, 0], [232, 220, 186, 0]], 31,
        &[[-0.28, 0.42, -0.48, 0.28, 0.92, 0.44, 0.0, 0.0],
          [-0.18, 0.56, 0.4, 0.18, 0.94, 0.7, 0.0, 18.0],
          [-0.14, 0.56, 0.68, 0.14, 0.72, 0.78, 2.0, 2.0],
          [-0.24, 0.9, 0.5, -0.14, 0.97, 0.56, 3.0, 2.0],
          [0.14, 0.9, 0.5, 0.24, 0.97, 0.56, 3.0, 2.0],
          [-0.26, 0.95, 0.5, -0.21, 1.04, 0.56, 3.0, 2.0],
          [0.21, 0.95, 0.5, 0.26, 1.04, 0.56, 3.0, 2.0],
          [-0.27, 0.78, 0.47, -0.18, 0.84, 0.56, 0.0, 2.0],
          [0.18, 0.78, 0.47, 0.27, 0.84, 0.56, 0.0, 2.0],
          [-0.19, 0.54, 0.38, 0.19, 0.6, 0.46, 3.0, 0.0],
          [-0.05, 0.43, 0.42, 0.05, 0.55, 0.52, 4.0, 0.0],
          [-0.09, 0.36, -0.26, 0.09, 0.43, -0.1, 2.0, 0.0],
          [-0.26, 0.0, 0.26, -0.12, 0.44, 0.38, 0.0, 1.0],
          [-0.265, 0.0, 0.255, -0.115, 0.08, 0.385, 1.0, 128.0],
          [0.12, 0.0, 0.26, 0.26, 0.44, 0.38, 0.0, 33.0],
          [0.115, 0.0, 0.255, 0.265, 0.08, 0.385, 1.0, 128.0],
          [-0.26, 0.0, -0.44, -0.12, 0.44, -0.32, 0.0, 33.0],
          [-0.265, 0.0, -0.445, -0.115, 0.08, -0.315, 1.0, 128.0],
          [0.12, 0.0, -0.44, 0.26, 0.44, -0.32, 0.0, 1.0],
          [0.115, 0.0, -0.445, 0.265, 0.08, -0.315, 1.0, 128.0],
          [-0.03, 0.6, -0.56, 0.03, 0.88, -0.48, 0.0, 8.0],
          [-0.045, 0.5, -0.575, 0.045, 0.62, -0.465, 1.0, 128.0]]),
    mobs::k("兔子", 1, 3.8, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[170, 140, 110, 0], [238, 230, 218, 0], [236, 170, 180, 0], [112, 92, 78, 0]], 32,
        &[[-0.11, 0.08, -0.14, 0.11, 0.28, 0.12, 0.0, 0.0],
          [-0.08, 0.2, 0.08, 0.08, 0.36, 0.22, 0.0, 18.0],
          [-0.045, 0.2, 0.22, 0.045, 0.26, 0.28, 1.0, 2.0],
          [-0.07, 0.36, 0.11, -0.025, 0.6, 0.15, 0.0, 2.0],
          [0.025, 0.36, 0.11, 0.07, 0.6, 0.15, 0.0, 2.0],
          [-0.045, 0.13, -0.2, 0.045, 0.22, -0.12, 1.0, 8.0],
          [-0.08, 0.09, 0.11, 0.08, 0.24, 0.125, 1.0, 2.0],
          [-0.11, 0.0, -0.12, -0.05, 0.1, 0.02, 0.0, 33.0],
          [0.05, 0.0, -0.12, 0.11, 0.1, 0.02, 0.0, 1.0],
          [-0.07, 0.0, 0.06, -0.03, 0.12, 0.1, 0.0, 1.0],
          [0.03, 0.0, 0.06, 0.07, 0.12, 0.1, 0.0, 33.0]]),
    mobs::k("豬", 1, 3.2, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[242, 176, 178, 0], [222, 136, 142, 0], [230, 140, 152, 0], [120, 82, 82, 0]], 33,
        &[[-0.2, 0.24, -0.34, 0.2, 0.56, 0.3, 0.0, 0.0],
          [-0.17, 0.3, 0.26, 0.17, 0.58, 0.5, 0.0, 18.0],
          [-0.08, 0.34, 0.5, 0.08, 0.46, 0.56, 2.0, 2.0],
          [-0.17, 0.52, 0.3, -0.07, 0.6, 0.42, 1.0, 2.0],
          [0.07, 0.52, 0.3, 0.17, 0.6, 0.42, 1.0, 2.0],
          [-0.17, 0.0, 0.14, -0.08, 0.25, 0.24, 0.0, 1.0],
          [-0.175, 0.0, 0.135, -0.075, 0.05, 0.245, 3.0, 128.0],
          [0.08, 0.0, 0.14, 0.17, 0.25, 0.24, 0.0, 33.0],
          [0.075, 0.0, 0.135, 0.175, 0.05, 0.245, 3.0, 128.0],
          [-0.17, 0.0, -0.3, -0.08, 0.25, -0.2, 0.0, 33.0],
          [-0.175, 0.0, -0.305, -0.075, 0.05, -0.195, 3.0, 128.0],
          [0.08, 0.0, -0.3, 0.17, 0.25, -0.2, 0.0, 1.0],
          [0.075, 0.0, -0.305, 0.175, 0.05, -0.195, 3.0, 128.0],
          [-0.02, 0.44, -0.39, 0.02, 0.5, -0.33, 1.0, 8.0],
          [-0.02, 0.5, -0.4, 0.02, 0.55, -0.36, 1.0, 128.0]]),
    mobs::k("鴨子", 1, 2.8, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[172, 168, 162, 0], [40, 104, 62, 0], [240, 150, 40, 0], [134, 84, 54, 0]], 34,
        &[[-0.12, 0.1, -0.18, 0.12, 0.3, 0.14, 0.0, 0.0],
          [-0.1, 0.13, 0.14, 0.1, 0.3, 0.17, 3.0, 2.0],
          [-0.065, 0.27, 0.05, 0.065, 0.3, 0.17, 4.0, 2.0],
          [-0.07, 0.3, 0.06, 0.07, 0.46, 0.18, 1.0, 18.0],
          [-0.05, 0.33, 0.18, 0.05, 0.37, 0.28, 2.0, 2.0],
          [-0.135, 0.14, -0.14, -0.12, 0.28, 0.1, 0.0, 4.0],
          [0.12, 0.14, -0.14, 0.135, 0.28, 0.1, 0.0, 4.0],
          [-0.05, 0.22, -0.24, 0.05, 0.3, -0.18, 0.0, 8.0],
          [-0.06, 0.02, 0.0, -0.03, 0.1, 0.04, 2.0, 1.0],
          [-0.075, 0.0, -0.01, -0.015, 0.02, 0.09, 2.0, 128.0],
          [0.03, 0.02, 0.0, 0.06, 0.1, 0.04, 2.0, 33.0],
          [0.015, 0.0, -0.01, 0.075, 0.02, 0.09, 2.0, 128.0]]),
    mobs::k("蜜蜂", 1, 3.6, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[248, 204, 40, 0], [42, 34, 30, 0], [230, 242, 252, 0], [120, 90, 30, 0]], 35,
        &[[-0.1, 0.08, -0.15, 0.1, 0.28, 0.13, 0.0, 0.0],
          [-0.08, 0.1, 0.12, 0.08, 0.26, 0.22, 0.0, 18.0],
          [-0.02, 0.14, -0.2, 0.02, 0.18, -0.15, 1.0, 8.0],
          [-0.24, 0.27, -0.06, -0.04, 0.29, 0.1, 2.0, 68.0],
          [0.04, 0.27, -0.06, 0.24, 0.29, 0.1, 2.0, 68.0],
          [-0.05, 0.26, 0.19, -0.03, 0.34, 0.21, 1.0, 2.0],
          [0.03, 0.26, 0.19, 0.05, 0.34, 0.21, 1.0, 2.0],
          [-0.06, 0.33, 0.19, -0.03, 0.36, 0.22, 1.0, 2.0],
          [0.03, 0.33, 0.19, 0.06, 0.36, 0.22, 1.0, 2.0],
          [-0.08, 0.04, -0.06, -0.06, 0.09, 0.06, 1.0, 2.0],
          [0.06, 0.04, -0.06, 0.08, 0.09, 0.06, 1.0, 2.0]]),
    mobs::k("烏龜", 1, 1.6, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[96, 146, 72, 0], [62, 98, 50, 0], [150, 190, 110, 0], [202, 192, 122, 0]], 36,
        &[[-0.24, 0.1, -0.28, 0.24, 0.32, 0.26, 0.0, 0.0],
          [-0.18, 0.32, -0.2, 0.18, 0.38, 0.18, 0.0, 0.0],
          [-0.25, 0.08, -0.29, 0.25, 0.12, 0.27, 1.0, 0.0],
          [-0.07, 0.08, 0.24, 0.07, 0.2, 0.42, 2.0, 18.0],
          [-0.28, 0.0, 0.12, -0.18, 0.1, 0.22, 2.0, 1.0],
          [0.18, 0.0, 0.12, 0.28, 0.1, 0.22, 2.0, 33.0],
          [-0.28, 0.0, -0.22, -0.18, 0.1, -0.12, 2.0, 33.0],
          [0.18, 0.0, -0.22, 0.28, 0.1, -0.12, 2.0, 1.0],
          [-0.03, 0.1, -0.34, 0.03, 0.14, -0.28, 2.0, 8.0]]),
    mobs::k("狐狸", 1, 4.8, 3, 1.0, 1.0, 0, 0.0, -1, 0,
        [[226, 112, 42, 0], [246, 238, 226, 0], [52, 36, 30, 0], [40, 30, 26, 0]], 37,
        &[[-0.13, 0.26, -0.3, 0.13, 0.5, 0.26, 0.0, 0.0],
          [-0.13, 0.38, 0.22, 0.13, 0.62, 0.44, 0.0, 18.0],
          [-0.06, 0.4, 0.44, 0.06, 0.5, 0.56, 1.0, 2.0],
          [-0.135, 0.38, 0.3, 0.135, 0.46, 0.445, 1.0, 2.0],
          [-0.1, 0.28, 0.25, 0.1, 0.48, 0.27, 1.0, 2.0],
          [-0.13, 0.62, 0.28, -0.06, 0.74, 0.34, 0.0, 2.0],
          [0.06, 0.62, 0.28, 0.13, 0.74, 0.34, 0.0, 2.0],
          [-0.125, 0.74, 0.285, -0.065, 0.83, 0.335, 2.0, 2.0],
          [0.065, 0.74, 0.285, 0.125, 0.83, 0.335, 2.0, 2.0],
          [-0.11, 0.0, 0.14, -0.05, 0.27, 0.2, 0.0, 1.0],
          [-0.115, 0.0, 0.135, -0.045, 0.12, 0.205, 2.0, 128.0],
          [0.05, 0.0, 0.14, 0.11, 0.27, 0.2, 0.0, 33.0],
          [0.045, 0.0, 0.135, 0.115, 0.12, 0.205, 2.0, 128.0],
          [-0.11, 0.0, -0.26, -0.05, 0.27, -0.2, 0.0, 33.0],
          [-0.115, 0.0, -0.265, -0.045, 0.12, -0.195, 2.0, 128.0],
          [0.05, 0.0, -0.26, 0.11, 0.27, -0.2, 0.0, 1.0],
          [0.045, 0.0, -0.265, 0.115, 0.12, -0.195, 2.0, 128.0],
          [-0.07, 0.34, -0.6, 0.07, 0.48, -0.28, 0.0, 8.0],
          [-0.075, 0.335, -0.72, 0.075, 0.485, -0.6, 1.0, 128.0]]),
    mobs::k("貓頭鷹", 1, 4.0, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[140, 100, 66, 0], [226, 204, 170, 0], [82, 58, 42, 0], [150, 140, 124, 0]], 38,
        &[[-0.13, 0.08, -0.12, 0.13, 0.44, 0.12, 0.0, 0.0],
          [-0.11, 0.1, 0.12, 0.11, 0.4, 0.14, 1.0, 0.0],
          [-0.15, 0.42, -0.12, 0.15, 0.66, 0.13, 0.0, 2.0],
          [-0.12, 0.44, 0.13, 0.12, 0.64, 0.15, 1.0, 18.0],
          [-0.02, 0.46, 0.15, 0.02, 0.53, 0.19, 3.0, 2.0],
          [-0.15, 0.66, -0.02, -0.08, 0.75, 0.04, 2.0, 2.0],
          [0.08, 0.66, -0.02, 0.15, 0.75, 0.04, 2.0, 2.0],
          [-0.16, 0.1, -0.1, -0.13, 0.4, 0.1, 0.0, 4.0],
          [0.13, 0.1, -0.1, 0.16, 0.4, 0.1, 0.0, 4.0],
          [-0.08, 0.0, 0.02, -0.02, 0.08, 0.1, 3.0, 2.0],
          [0.02, 0.0, 0.02, 0.08, 0.08, 0.1, 3.0, 2.0]]),
    // 綠繡眼:橄欖綠的小鳥,黃喉嚨、白肚子,眼睛一圈白,尾巴短
    mobs::k("綠繡眼", 1, 4.2, 0, 1.0, 1.0, 0, 0.0, -1, 0,
        [[112, 150, 54, 0], [228, 212, 84, 0], [236, 232, 214, 0], [56, 54, 52, 0]], 39,
        &[[-0.09, 0.1, -0.1, 0.09, 0.33, 0.1, 0.0, 0.0],
          [-0.07, 0.12, 0.1, 0.07, 0.24, 0.12, 2.0, 0.0],
          [-0.065, 0.24, 0.1, 0.065, 0.33, 0.12, 1.0, 0.0],
          [-0.08, 0.31, -0.05, 0.08, 0.46, 0.1, 0.0, 18.0],
          [-0.015, 0.36, 0.1, 0.015, 0.39, 0.16, 3.0, 2.0],
          [-0.11, 0.13, -0.1, -0.09, 0.31, 0.07, 0.0, 4.0],
          [0.09, 0.13, -0.1, 0.11, 0.31, 0.07, 0.0, 4.0],
          [-0.03, 0.12, -0.27, 0.03, 0.18, -0.09, 0.0, 8.0],
          [-0.045, 0.0, 0.0, -0.015, 0.1, 0.03, 3.0, 2.0],
          [0.015, 0.0, 0.0, 0.045, 0.1, 0.03, 3.0, 2.0]]),
    // 小龍:東方的龍,翠綠的長身體扭來扭去,金肚子、白鹿角、長鬍鬚,背上一排紅鬃毛
    mobs::k("小龍", 1, 5.0, 8, 1.0, 1.0, 0, 0.0, -1, 0,
        [[60, 156, 124, 0], [234, 204, 110, 0], [240, 230, 204, 0], [255, 214, 90, 1]], 40,
        &[[-0.08, 0.42, 0.12, 0.08, 0.58, 0.32, 0.0, 0.0],
          [-0.09, 0.32, -0.12, 0.09, 0.5, 0.14, 0.0, 0.0],
          [-0.085, 0.4, -0.36, 0.085, 0.56, -0.1, 0.0, 0.0],
          [-0.08, 0.3, -0.6, 0.08, 0.46, -0.34, 0.0, 0.0],
          [-0.07, 0.3, -0.1, 0.07, 0.32, 0.12, 1.0, 0.0],
          [-0.065, 0.38, -0.34, 0.065, 0.4, -0.12, 1.0, 0.0],
          [-0.065, 0.28, -0.58, 0.065, 0.3, -0.36, 1.0, 0.0],
          [-0.11, 0.5, 0.28, 0.11, 0.68, 0.5, 0.0, 18.0],
          [-0.05, 0.5, 0.5, 0.05, 0.58, 0.68, 0.0, 2.0],
          [-0.045, 0.47, 0.46, 0.045, 0.5, 0.64, 1.0, 2.0],
          [-0.22, 0.55, 0.64, -0.05, 0.57, 0.66, 2.0, 2.0],
          [0.05, 0.55, 0.64, 0.22, 0.57, 0.66, 2.0, 2.0],
          [-0.24, 0.45, 0.64, -0.21, 0.57, 0.66, 2.0, 2.0],
          [0.21, 0.45, 0.64, 0.24, 0.57, 0.66, 2.0, 2.0],
          [-0.09, 0.68, 0.32, -0.06, 0.86, 0.36, 2.0, 2.0],
          [-0.15, 0.76, 0.32, -0.09, 0.79, 0.35, 2.0, 2.0],
          [0.06, 0.68, 0.32, 0.09, 0.86, 0.36, 2.0, 2.0],
          [0.09, 0.76, 0.32, 0.15, 0.79, 0.35, 2.0, 2.0],
          [-0.03, 0.58, 0.12, 0.03, 0.66, 0.3, 3.0, 0.0],
          [-0.03, 0.5, -0.1, 0.03, 0.58, 0.12, 3.0, 0.0],
          [-0.03, 0.56, -0.34, 0.03, 0.64, -0.12, 3.0, 0.0],
          [-0.03, 0.46, -0.58, 0.03, 0.54, -0.36, 3.0, 0.0],
          [-0.065, 0.38, -0.86, 0.065, 0.5, -0.58, 0.0, 8.0],
          [-0.05, 0.42, -1.04, 0.05, 0.51, -0.84, 0.0, 128.0],
          [-0.08, 0.42, -1.16, 0.08, 0.58, -1.02, 3.0, 128.0],
          [-0.13, 0.16, -0.02, -0.07, 0.34, 0.06, 0.0, 1.0],
          [0.07, 0.16, -0.02, 0.13, 0.34, 0.06, 0.0, 33.0],
          [-0.12, 0.14, -0.52, -0.06, 0.32, -0.44, 0.0, 33.0],
          [0.06, 0.14, -0.52, 0.12, 0.32, -0.44, 0.0, 1.0]]),
];

/// 每種的資料
pub static PETS: [PetKind; 13] = [
    PetKind { n: "狗", food: 400, hab: &[Hab::Grass], time: Time::Day, sea: 15, w: 10.0, tame: 0.34, abil: Abil::Guard, dmg: 5, spd: 4.4, r: 0.2, h: 0.85, fly: 0.0, hop: false,
        text: "保護你:衝過去咬靠近你的怪物" },
    PetKind { n: "貓", food: 501, hab: &[Hab::Grass, Hab::Forest], time: Time::Day, sea: 15, w: 5.0, tame: 0.25, abil: Abil::Gift, dmg: 0, spd: 4.0, r: 0.15, h: 0.7, fly: 0.0, hop: false,
        text: "每天早上叼種子回來,偶爾是稀有品種的種子或寵物蛋" },
    PetKind { n: "雞", food: 200, hab: &[Hab::Grass], time: Time::Day, sea: 15, w: 10.0, tame: 0.4, abil: Abil::Egg, dmg: 0, spd: 3.0, r: 0.15, h: 0.68, fly: 0.0, hop: false,
        text: "每天下蛋(雞蛋可以做料理),偶爾下出寵物蛋" },
    PetKind { n: "牛", food: 300, hab: &[Hab::Grass], time: Time::Day, sea: 15, w: 8.0, tame: 0.34, abil: Abil::Milk, dmg: 0, spd: 3.0, r: 0.32, h: 1.02, fly: 0.0, hop: false,
        text: "每天產牛奶(可以做料理,也是貓最愛的食物)" },
    PetKind { n: "兔子", food: 301, hab: &[Hab::Grass, Hab::Forest], time: Time::Day, sea: 7, w: 9.0, tame: 0.34, abil: Abil::Grow, dmg: 0, spd: 3.8, r: 0.13, h: 0.6, fly: 0.0, hop: true,
        text: "附近 6 格內的作物長得快 30%" },
    PetKind { n: "豬", food: 302, hab: &[Hab::Forest], time: Time::Day, sea: 15, w: 7.0, tame: 0.34, abil: Abil::Truffle, dmg: 0, spd: 3.2, r: 0.21, h: 0.66, fly: 0.0, hop: false,
        text: "跟著你走在草地上時會拱出松茸(很值錢)" },
    PetKind { n: "鴨子", food: 306, hab: &[Hab::Shore, Hab::Beach], time: Time::Day, sea: 15, w: 7.0, tame: 0.25, abil: Abil::Weed, dmg: 0, spd: 2.8, r: 0.14, h: 0.5, fly: 0.0, hop: false,
        text: "把附近 6 格內的雜草吃掉,偶爾從草裡翻出種子給你" },
    PetKind { n: "蜜蜂", food: 316, hab: &[Hab::Grass, Hab::Forest], time: Time::Day, sea: 3, w: 5.0, tame: 0.25, abil: Abil::Pollen, dmg: 0, spd: 3.6, r: 0.12, h: 0.36, fly: 1.3, hop: false,
        text: "附近 8 格內雜交機率變兩倍;身邊有開花作物時每天產蜂蜜" },
    PetKind { n: "烏龜", food: 305, hab: &[Hab::Beach], time: Time::Day, sea: 7, w: 6.0, tame: 0.25, abil: Abil::Wet, dmg: 0, spd: 1.6, r: 0.26, h: 0.4, fly: 0.0, hop: false,
        text: "身邊 3 格內的耕地一直保持濕潤,像會走路的灑水器" },
    PetKind { n: "狐狸", food: 319, hab: &[Hab::Forest], time: Time::Dusk, sea: 15, w: 3.0, tame: 0.2, abil: Abil::Forage, dmg: 3, spd: 4.8, r: 0.15, h: 0.75, fly: 0.0, hop: false,
        text: "幫忙趕走怪物;每天早上帶回一份採來的作物" },
    PetKind { n: "貓頭鷹", food: 310, hab: &[Hab::Forest], time: Time::Night, sea: 15, w: 3.0, tame: 0.2, abil: Abil::Night, dmg: 0, spd: 4.0, r: 0.15, h: 0.74, fly: 1.6, hop: false,
        text: "晚上跟在你身邊時,四周看得清楚(夜視)" },
    PetKind { n: "綠繡眼", food: 326, hab: &[Hab::Forest], time: Time::Day, sea: 2, w: 2.0, tame: 0.15, abil: Abil::Coin, dmg: 0, spd: 4.2, r: 0.1, h: 0.5, fly: 1.7, hop: false,
        text: "每天早上撿金幣回來,好感越高撿越多" },
    PetKind { n: "小龍", food: 330, hab: &[], time: Time::Day, sea: 15, w: 0.0, tame: 0.0, abil: Abil::Dragon, dmg: 8, spd: 5.0, r: 0.2, h: 0.8, fly: 1.9, hop: false,
        text: "最強的保護者;身邊 16 格內晚上不會生怪。只能從龍蛋孵出來" },
];

/// 亂數(跟其他地方一樣的 LCG)
#[derive(Clone, Debug)]
pub struct Rng(pub u32);
impl Rng {
    pub fn f(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 16_777_216.0
    }
    fn pick(&mut self, n: usize) -> usize {
        ((self.f() * n as f32) as usize).min(n.saturating_sub(1))
    }
}

/// 一隻動物(野生的或你的)
#[derive(Clone, Debug, bevy::prelude::Component)]
pub struct Pet {
    pub id: u32,
    /// PETS 的第幾種
    pub s: usize,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// 面向(網頁版的角度:0 朝 +z)
    pub a: f32,
    pub vy: f32,
    gr: bool,
    pub wild: bool,
    pub name: String,
    /// 主人的名字(連線時客人馴服的);空的 = 這個世界的主人
    pub o: String,
    /// 好感 0–100
    pub aff: i32,
    /// 哪一天餵過、摸過
    pub fed: u32,
    pub pat: u32,
    /// 0 跟著你 · 1 待在家(hx, hy, hz)
    pub mode: u8,
    pub hx: f32,
    pub hy: f32,
    pub hz: f32,
    /// 長大了多少(寶寶 0.55 → 1)
    pub grown: f32,
    /// 動畫的相位、走路的擺幅
    pub t: f32,
    pub amp: f32,
    cd: f32,
    /// 剛出手(動畫用:0.35 秒倒數到 0)
    pub hit: f32,
    foe: Option<u32>,
    /// 今天拱出幾朵松茸
    pub tr: u8,
    goal: Option<[f32; 2]>,
    wt: f32,
    life: f32,
    stuck: f32,
    tries: u32,
    at: f32,
    lift: f32,
    side: f32,
    side_t: f32,
    fw: bool,
    fb: [f32; 2],
    /// 坐下、趴下:0 站著 · 1 坐著(你站著不動時)· 2 趴著睡(待在家、該睡的時候)
    pub rest: f32,
    /// 正在做的事:0 沒有 · 1 跑過來蹭你 · 2 跟另一隻繞著你追著玩 · 3 討食;還剩幾秒
    pub mood: u8,
    mt: f32,
    /// 幾秒後可以再來蹭你、找人玩;追著玩的相位;睡覺冒 z 的計時
    fun: f32,
    ph: f32,
    zt: f32,
}

impl Pet {
    /// 是 me 的寵物(馴服了、主人是 me)
    pub fn mine(&self, me: &str) -> bool {
        !self.wild && self.o == me
    }
    /// 截圖用:馬上開始做某件事(1 蹭你、2 追著玩,ph 是繞圈的起點),做久一點
    pub fn act(&mut self, mood: u8, ph: f32) {
        (self.mood, self.ph, self.fun) = (mood, ph, 99.0);
        self.mt = if mood == 2 { 99.0 } else { 5.0 };
    }
    pub(crate) fn new(id: u32, s: usize, [x, y, z]: [f32; 3], wild: bool, rng: &mut Rng) -> Pet {
        Pet {
            id,
            s,
            x,
            y,
            z,
            a: rng.f() * 6.2832,
            vy: 0.0,
            gr: false,
            wild,
            name: String::new(),
            o: String::new(),
            aff: 0,
            fed: 0,
            pat: 0,
            mode: 0,
            hx: x,
            hy: y,
            hz: z,
            grown: 1.0,
            t: 0.0,
            amp: 0.0,
            cd: 0.0,
            hit: 0.0,
            foe: None,
            tr: 0,
            goal: None,
            wt: 0.0,
            life: 0.0,
            stuck: 0.0,
            tries: 0,
            at: rng.f(),
            lift: 0.0,
            side: 1.0,
            side_t: 0.0,
            fw: false,
            fb: [0.0, 0.0],
            rest: 0.0,
            mood: 0,
            mt: 0.0,
            fun: 10.0 + rng.f() * 20.0,
            ph: 0.0,
            zt: 0.0,
        }
    }
    pub fn r(&self) -> f32 {
        PETS[self.s].r * self.grown
    }
    pub fn h(&self) -> f32 {
        PETS[self.s].h * self.grown
    }
    /// 站著不動(示範畫面用)
    pub fn still(&mut self) {
        self.goal = None;
        self.wt = 1e9;
        self.lift = 0.0;
        self.foe = None;
    }
    pub fn hearts(&self) -> String {
        let n = ((self.aff as f32 / 20.0).round() as usize).min(5);
        "♥".repeat(n) + &"♡".repeat(5 - n)
    }
}

/// 寵物眼中的你
#[derive(Clone, Copy, Debug)]
pub struct Lead {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// 面向(網頁版的角度)
    pub a: f32,
    pub fly: bool,
    pub held: Id,
    pub dead: bool,
}

/// 天色和季節(出現時段、貓頭鷹夜視)
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    pub dayf: f32,
    pub sun_el: f32,
    pub season: usize,
}

/// 這一步發生的事:通知、要給你的東西
#[derive(Default, Debug)]
pub struct Out {
    pub toasts: Vec<String>,
    pub gives: Vec<(Id, u16)>,
    /// 改了地形(鴨子吃掉雜草):要重畫
    pub edits: Vec<[i32; 3]>,
    /// 別人(連線的客人)的寵物找到的:給誰、什麼、幾個 · 給誰看的通知
    pub owed: Vec<(String, Id, u16)>,
    pub owed_toasts: Vec<(String, String)>,
}

impl Out {
    /// 寵物找到東西:給牠的主人
    fn give(&mut self, p: &Pet, id: Id, n: u16, toast: String) {
        if p.o.is_empty() {
            self.gives.push((id, n));
            self.toasts.push(toast);
        } else {
            self.owed.push((p.o.clone(), id, n));
            self.owed_toasts.push((p.o.clone(), toast));
        }
    }
}

/// 右鍵點動物的結果
#[derive(Default, Debug)]
pub struct Used {
    /// false:不是給牠的(手上拿工具或方塊,照常用在方塊上)
    pub used: bool,
    /// 手上的東西用掉一個
    pub take: bool,
    pub hint: Option<(String, f32)>,
    pub toast: Option<String>,
    pub puffs: Vec<Puff>,
    /// 馴服了一隻、餵了自己的寵物(成就、任務算)
    pub tame: bool,
    pub fed: bool,
}

/// 早上 6 點寵物帶回來的東西
#[derive(Default, Debug)]
pub struct Morning {
    pub gives: Vec<(Id, u16)>,
    pub coins: u32,
    pub toasts: Vec<String>,
    /// 客人的寵物帶回來的(給誰、什麼、幾個)、撿的金幣
    pub owed: Vec<(String, Id, u16)>,
    pub owed_coins: Vec<(String, u32)>,
}

#[derive(bevy::prelude::Resource)]
pub struct Pets {
    /// 這一幀新來的、走掉的(還沒變成實體 / 還沒拿掉);sync 系統處理;wipe 全部拿掉
    pub born: Vec<Pet>,
    pub gone: Vec<u32>,
    pub wipe: bool,
    /// 圖鑑:見過、馴服過哪幾種(一個位元一種)
    pub seen: u16,
    pub tamed: u16,
    /// 綠繡眼撿回來的金幣(市集做好之前先存著)
    pub coins: u32,
    seq: u32,
    spawn_t: f32,
    think_t: f32,
    pub rng: Rng,
    /// 寵物頁按的「叫過來」(下一步拉到你旁邊)
    pub calls: Vec<u32>,
    /// 你站著不動幾秒了、上一步在哪
    still: f32,
    last: [f32; 2],
    /// 連線時一起玩的人各自站著不動幾秒了、上一步在哪(他們的寵物照他們坐下)
    still_o: std::collections::HashMap<String, (f32, [f32; 2])>,
    /// 自己的名字(寵物的 o 跟它一樣才是「你的」);自己的世界是空的,在朋友的世界是連線的名字
    pub me: String,
    /// 在朋友的世界:動物是房主的,寵物頁按的(哪隻、做什麼、字)記在這裡給房主
    pub remote: bool,
    pub asks: Vec<(u32, &'static str, String)>,
}

impl Pets {
    pub fn new(seed: u32) -> Pets {
        Pets { born: Vec::new(), gone: Vec::new(), wipe: false, seen: 0, tamed: 0, coins: 0, seq: 0, spawn_t: 2.0, think_t: 0.0, rng: Rng(seed.max(1)), calls: Vec::new(), still: 0.0, last: [0.0, 0.0], still_o: Default::default(), me: String::new(), remote: false, asks: Vec::new() }
    }
    /// 在朋友的世界:寵物頁按的事也告訴房主
    pub fn ask(&mut self, id: u32, a: &'static str, v: &str) {
        if self.remote {
            self.asks.push((id, a, v.to_string()));
        }
    }
    pub fn seen_n(&self) -> u32 {
        self.seen.count_ones()
    }
    pub fn tamed_n(&self) -> u32 {
        self.tamed.count_ones()
    }
    /// 全部拿掉(換世界、連線時)
    pub fn clear(&mut self) {
        self.wipe = true;
        self.born.clear();
        self.gone.clear();
    }
    /// 現在全部的動物(只看不改),照 id 排(跟 pen() 的順序一樣):實體的(去掉這一幀走掉的)加上剛來的
    pub fn all<'a>(&'a self, q: impl IntoIterator<Item = &'a Pet>) -> View<'a> {
        let mut v: Vec<&Pet> = q.into_iter().filter(|p| !self.wipe && !self.gone.contains(&p.id)).collect();
        v.sort_by_key(|p| p.id);
        v.extend(self.born.iter());
        View(v, &self.me)
    }
}

/// 全部的動物排成一排,只看不改(照 id 排,第幾隻跟 `Pen` 一樣)
pub struct View<'a>(pub Vec<&'a Pet>, pub &'a str);

impl View<'_> {
    pub fn tamed_count(&self) -> usize {
        self.0.iter().filter(|p| p.mine(self.1)).count()
    }
    /// 你的寵物
    pub fn mine(&self) -> impl Iterator<Item = &&Pet> {
        self.0.iter().filter(|p| p.mine(self.1))
    }
    /// 你的寵物裡有沒有這種能力的,在 (x, z) 的 r 格內(上下 dy 格)
    pub fn near(&self, abil: Abil, [x, y, z]: [f32; 3], r: f32, dy: f32) -> bool {
        self.0.iter().any(|p| {
            p.mine(self.1) && PETS[p.s].abil == abil && (p.y - y).abs() <= dy && (p.x - x).powi(2) + (p.z - z).powi(2) <= r * r
        })
    }
    /// 準心(4 格內)指著的動物;block:準心指的方塊距離(動物在方塊後面就不算)
    pub fn pick(&self, eye: [f32; 3], look: [f32; 3], block: f32) -> Option<usize> {
        let mut t_max = 4.0f32.min(block);
        let mut best = None;
        for (i, p) in self.0.iter().enumerate() {
            let r = p.r() + 0.08;
            let t = ray_box(eye, look, [p.x - r, p.y, p.z - r], [p.x + r, p.y + p.h() + 0.05, p.z + r]);
            if t < t_max {
                t_max = t;
                best = Some(i);
            }
        }
        best
    }
    /// 準心指著動物時的說明
    pub fn tip(&self, i: usize, held: Id, day: u32) -> String {
        let p = self.0[i];
        let d = &PETS[p.s];
        if p.wild {
            format!("野生的{} · 最愛吃{}{}", d.n, crate::items::name(d.food), if held == d.food { " · 右鍵餵牠" } else { "" })
        } else {
            format!(
                "{}({}{})♥{} · {}{}",
                p.name,
                d.n,
                if p.grown < 1.0 { "寶寶" } else { "" },
                p.aff,
                if p.fed == day { "今天吃飽了" } else { "拿食物右鍵餵牠" },
                if p.pat == day { "" } else { " · 空手右鍵摸摸" }
            )
        }
    }
}

/// 系統要改動物時拿這個:規則的狀態加上每隻動物的實體;pen() 借成一排
#[derive(bevy::ecs::system::SystemParam)]
pub struct PetsMut<'w, 's> {
    pub st: bevy::prelude::ResMut<'w, Pets>,
    pub q: bevy::prelude::Query<'w, 's, &'static mut Pet>,
}
impl PetsMut<'_, '_> {
    pub fn pen(&mut self) -> Pen<'_> {
        pen(&mut self.st, &mut self.q)
    }
    pub fn view(&self) -> View<'_> {
        self.st.all(&self.q)
    }
}
impl std::ops::Deref for PetsMut<'_, '_> {
    type Target = Pets;
    fn deref(&self) -> &Pets {
        &self.st
    }
}
impl std::ops::DerefMut for PetsMut<'_, '_> {
    fn deref_mut(&mut self) -> &mut Pets {
        &mut self.st
    }
}
/// 只看不改的系統拿這個
#[derive(bevy::ecs::system::SystemParam)]
pub struct PetsRef<'w, 's> {
    pub st: bevy::prelude::Res<'w, Pets>,
    pub q: bevy::prelude::Query<'w, 's, &'static Pet>,
}
impl PetsRef<'_, '_> {
    pub fn view(&self) -> View<'_> {
        self.st.all(&self.q)
    }
}
impl std::ops::Deref for PetsRef<'_, '_> {
    type Target = Pets;
    fn deref(&self) -> &Pets {
        &self.st
    }
}

/// 從 Game 借:g.pets.pen()
pub fn pen<'a>(st: &'a mut Pets, q: &'a mut bevy::prelude::Query<'_, '_, &'static mut Pet>) -> Pen<'a> {
    Pen::new(st, q.iter_mut().map(|p| p.into_inner()))
}

/// 動物借成一排(照 id 排):實體的借來改,新來的先放著,還回去時放進 born
pub struct Pen<'a> {
    st: &'a mut Pets,
    pub list: Vec<Held<'a, Pet>>,
}

impl Drop for Pen<'_> {
    fn drop(&mut self) {
        for p in self.list.drain(..) {
            if let Held::New(p) = p {
                self.st.born.push(p);
            }
        }
    }
}
impl std::ops::Deref for Pen<'_> {
    type Target = Pets;
    fn deref(&self) -> &Pets {
        self.st
    }
}
impl std::ops::DerefMut for Pen<'_> {
    fn deref_mut(&mut self) -> &mut Pets {
        self.st
    }
}

/// 走掉的動物:是實體的話記下來,sync 時拿掉
fn bury(gone: &mut Vec<u32>, p: Held<Pet>) {
    if let Held::Live(p) = p {
        gone.push(p.id);
    }
}

impl<'a> Pen<'a> {
    pub fn new(st: &'a mut Pets, live: impl IntoIterator<Item = &'a mut Pet>) -> Pen<'a> {
        let wipe = st.wipe;
        let mut list: Vec<Held<'a, Pet>> = live.into_iter().filter(|p| !wipe && !st.gone.contains(&p.id)).map(Held::Live).collect();
        list.sort_by_key(|p| p.id);
        list.extend(st.born.drain(..).map(Held::New));
        Pen { st, list }
    }
    /// 沒有實體的(測試用):全部都在 born 裡
    pub fn alone(st: &'a mut Pets) -> Pen<'a> {
        Pen::new(st, std::iter::empty())
    }
    /// 全部拿掉
    pub fn clear(&mut self) {
        self.list.clear();
        self.st.clear();
    }
    /// 拿掉第 i 隻(是實體的話記下來,sync 時拿掉)
    pub fn kill(&mut self, i: usize) {
        bury(&mut self.st.gone, self.list.remove(i));
    }
    /// 只看不改的一排
    pub fn view(&self) -> View<'_> {
        View(self.list.iter().map(|p| &**p).collect(), &self.st.me)
    }
    pub fn tamed_count(&self) -> usize {
        self.view().tamed_count()
    }
    /// 放一隻(測試和示範用)
    pub fn add(&mut self, s: usize, p: [f32; 3], wild: bool) -> usize {
        self.st.seq += 1;
        let mut pet = Pet::new(self.st.seq, s, p, wild, &mut self.st.rng);
        if !wild {
            pet.name = self.free_name();
            pet.aff = 20;
            self.st.seen |= 1 << s;
            self.st.tamed |= 1 << s;
        }
        self.list.push(Held::New(pet));
        self.list.len() - 1
    }
    /// 一個還沒有寵物用的名字
    fn free_name(&mut self) -> String {
        let free: Vec<&str> = NAMES.iter().copied().filter(|n| !self.list.iter().any(|p| p.name == *n)).collect();
        if free.is_empty() {
            let n = NAMES[self.st.rng.pick(NAMES.len())];
            format!("{n}{}", self.list.len() + 1)
        } else {
            free[self.st.rng.pick(free.len())].to_string()
        }
    }
    /// 你的寵物裡有沒有這種能力的,在 (x, z) 的 r 格內(上下 dy 格)
    pub fn near(&self, abil: Abil, at: [f32; 3], r: f32, dy: f32) -> bool {
        self.view().near(abil, at, r, dy)
    }
    /// 寶寶長大:兩天長滿
    pub fn grow(&mut self, dh: f32) {
        for p in self.list.iter_mut().filter(|p| !p.wild && p.grown < 1.0) {
            p.grown = (p.grown + dh / 48.0).min(1.0);
        }
    }
}

// ---- 棲地:草地 · 樹林(樹底下的草地)· 水邊的草地 · 水邊的沙灘 ----

/// 這一欄動物會站在什麼上面(穿過樹頂往下看)
fn ground_at(w: &World, x: i32, z: i32) -> (i32, u8, bool) {
    let mut y = CH - 1;
    let mut leafy = false;
    while y > Y0 {
        let b = w.get(x, y, z);
        if crate::block::leafy(b) || crate::block::trunk(b) {
            leafy = true;
        } else if solid(b) || is_liquid(b) {
            break;
        }
        y -= 1;
    }
    (y, w.get(x, y, z), leafy)
}
fn water_near(w: &World, x: i32, y: i32, z: i32, r: i32) -> bool {
    for dy in -3..=0 {
        for dz in -r..=r {
            for dx in -r..=r {
                if w.get(x + dx, y + dy, z + dz) == WATER {
                    return true;
                }
            }
        }
    }
    false
}
/// 地面的高度和棲地(位元:1 草地、2 樹林、4 水邊草地、8 沙灘)
pub fn habitat_at(w: &World, x: i32, z: i32) -> (i32, u8) {
    let (y, b, leafy) = ground_at(w, x, z);
    let mut hab = 0;
    if b == GRASS {
        if leafy {
            hab |= 2;
        } else {
            hab |= 1;
            if water_near(w, x, y, z, 4) {
                hab |= 4;
            }
        }
    } else if b == SAND && water_near(w, x, y, z, 3) {
        hab |= 8;
    }
    (y, hab)
}
fn hab_bit(h: Hab) -> u8 {
    match h {
        Hab::Grass => 1,
        Hab::Forest => 2,
        Hab::Shore => 4,
        Hab::Beach => 8,
    }
}
fn time_ok(t: Time, sky: &Sky) -> bool {
    match t {
        Time::Day => sky.dayf > 0.45,
        Time::Dusk => sky.sun_el < 0.35,
        Time::Night => sky.dayf < 0.35,
    }
}

// ---- 動:跟怪物一樣是方塊對方塊;會飛的飄著、會游的浮起來、兔子用跳的 ----

fn pet_hits(w: &World, p: &Pet) -> bool {
    body_hits(w, p.x, p.y, p.z, p.r(), p.h())
}
/// 回傳有沒有被結界的線擋住
fn pet_move(w: &World, p: &mut Pet, dx: f32, dy: f32, dz: f32) -> bool {
    let (r, ht) = (p.r(), p.h());
    let (x0, z0) = (p.x, p.z);
    let mut held = false;
    p.x += dx;
    if w.wards.blocks([x0, z0], [p.x, z0], p.y) {
        p.x = x0;
        held = true;
    } else if body_hits(w, p.x, p.y, p.z, r, ht) {
        p.x -= dx;
    }
    p.z += dz;
    if w.wards.blocks([p.x, z0], [p.x, p.z], p.y) {
        p.z = z0;
        held = true;
    } else if body_hits(w, p.x, p.y, p.z, r, ht) {
        p.z -= dz;
    }
    p.y += dy;
    if body_hits(w, p.x, p.y, p.z, r, ht) {
        p.y -= dy;
        if dy < 0.0 {
            p.gr = true;
            let (y0, fy) = (p.y, p.y.floor());
            if y0 - fy < 0.1 {
                p.y = fy;
                if body_hits(w, p.x, p.y, p.z, r, ht) {
                    p.y = y0;
                }
            }
        }
        p.vy = 0.0;
    } else {
        p.gr = false;
    }
    held
}
/// 會飛的底下第一個實心(或水)的面
fn ground_below(w: &World, p: &Pet) -> f32 {
    let (x, z) = (p.x.floor() as i32, p.z.floor() as i32);
    let mut y = (CH - 1).min(p.y.floor() as i32);
    let mut n = 0;
    while y > Y0 && n < 20 {
        let b = w.get(x, y - 1, z);
        if solid(b) || is_liquid(b) {
            return y as f32;
        }
        y -= 1;
        n += 1;
    }
    p.y - 20.0
}
/// 從 (x, y, z) 直直掉下去會站在哪(None = 沒地方)
fn stand_y(w: &World, x: f32, y: f32, z: f32) -> Option<i32> {
    let mut yy = (CH - 1).min(y.floor() as i32);
    while yy > Y0 {
        if solid_at(w, x, (yy - 1) as f32, z) {
            return Some(yy);
        }
        yy -= 1;
    }
    None
}
/// 跳到主人旁邊(後面有地方就後面),站在地上
fn teleport(w: &World, p: &mut Pet, l: &Lead, puffs: &mut Vec<Puff>) {
    let (x0, y0, z0) = (p.x, p.y, p.z);
    let fly = PETS[p.s].fly;
    let (fx, fz) = (l.a.sin(), l.a.cos());
    puffs.push(Puff::new([p.x, p.y + 0.3, p.z], 0xebebeb, 6, 0.5, 1.2));
    for (bk, sd) in [(1.6, 0.0), (1.3, 1.1), (1.3, -1.1), (0.0, 1.5), (0.0, -1.5), (-1.5, 0.0)] {
        let x = l.x - fx * bk + fz * sd;
        let z = l.z - fz * bk - fx * sd;
        let Some(y) = stand_y(w, x, l.y + 1.0, z) else { continue };
        if l.y - y as f32 > 30.0 {
            continue;
        }
        p.x = x;
        p.z = z;
        p.y = y as f32 + fly * 0.6;
        if !pet_hits(w, p) {
            p.vy = 0.0;
            p.stuck = 0.0;
            p.goal = None;
            puffs.push(Puff::new([p.x, p.y + 0.3, p.z], 0xebebeb, 6, 0.5, 1.2));
            return;
        }
    }
    // 沒地方站:站到主人的位置(主人在飛就等著)
    p.x = x0;
    p.y = y0;
    p.z = z0;
    if l.fly {
        return;
    }
    p.x = l.x;
    p.y = l.y;
    p.z = l.z;
    if pet_hits(w, p) {
        p.x = x0;
        p.y = y0;
        p.z = z0;
    } else {
        p.vy = 0.0;
        p.stuck = 0.0;
    }
}
/// 在 (cx, cz) 附近隨便走走,走走停停。None = 站著
fn wander(w: &World, p: &mut Pet, h: f32, cx: f32, cz: f32, rad: f32, rng: &mut Rng) -> Option<[f32; 2]> {
    p.wt -= h;
    if p.wt <= 0.0 {
        p.wt = 2.0 + rng.f() * 4.0;
        p.goal = None;
        if rng.f() < 0.6 {
            let x = cx + (rng.f() * 2.0 - 1.0) * rad;
            let z = cz + (rng.f() * 2.0 - 1.0) * rad;
            let d = &PETS[p.s];
            if d.fly > 0.0
                || matches!(d.abil, Abil::Weed | Abil::Wet)
                || !is_liquid(ground_at(w, x.floor() as i32, z.floor() as i32).1)
            {
                p.goal = Some([x, z]);
            }
        }
    }
    if let Some(g) = p.goal
        && (g[0] - p.x).hypot(g[1] - p.z) < 0.3
    {
        p.goal = None;
    }
    p.goal
}
/// 往 (gx, gz) 走一小步;look:站著的時候面向哪
#[allow(clippy::too_many_arguments)]
fn step(w: &World, p: &mut Pet, h: f32, gx: f32, gz: f32, speed: f32, look: Option<[f32; 2]>, rng: &mut Rng) {
    let d = &PETS[p.s];
    let ph = p.h();
    let (ddx, ddz) = (gx - p.x, gz - p.z);
    let dl = (ddx * ddx + ddz * ddz).sqrt();
    let go = speed > 0.0 && dl > 0.05;
    let wet = w.get(p.x.floor() as i32, (p.y + ph * 0.4).floor() as i32, p.z.floor() as i32) == WATER;
    let k = if wet && d.fly == 0.0 { 0.6 } else { 1.0 };
    let (mut ux, mut uz) = if go { (ddx / dl, ddz / dl) } else { (0.0, 0.0) };
    if go && p.side_t > 0.0 {
        // 繞過跳不上去的東西
        p.side_t -= h;
        let (sx, sz) = (ux * 0.3 - uz * p.side, uz * 0.3 + ux * p.side);
        let sl = sx.hypot(sz);
        ux = sx / sl;
        uz = sz / sl;
    }
    let (vx, vz) = (ux * speed * k, uz * speed * k);
    let ta = if go {
        vx.atan2(vz)
    } else if let Some(l) = look {
        (l[0] - p.x).atan2(l[1] - p.z)
    } else {
        p.a
    };
    let mut da = (ta - p.a) % 6.28319;
    if da > 3.14159 {
        da -= 6.28319;
    } else if da < -3.14159 {
        da += 6.28319;
    }
    p.a = (p.a + da * (h * 9.0).min(1.0)) % 6.28319;
    if d.fly > 0.0 {
        let goal = ground_below(w, p) + d.fly * (0.5 + p.grown * 0.5) + (p.t * 0.35).sin() * 0.12 + p.lift;
        p.vy = ((goal - p.y) * 3.0).clamp(-2.5, 4.0);
    } else if wet {
        p.vy = (p.vy + 24.0 * h).min(1.4); // 浮到水面
    } else {
        p.vy = physics::fall_v(p.vy, h);
    }
    let (ox, oz) = (p.x, p.z);
    let vy = p.vy;
    let held = pet_move(w, p, vx * h, vy * h, vz * h);
    if held {
        p.goal = None; // 走到結界邊:換個地方走
    }
    let moved = (p.x - ox).hypot(p.z - oz);
    if go && !held && moved < speed * k * h * 0.5 {
        // 有東西擋著:跳上去或繞過去(會飛的往上)
        if d.fly > 0.0 {
            p.lift = (p.lift + 5.0 * h).min(7.0);
        } else if p.gr {
            p.vy = 6.8;
            if p.stuck > 0.3 && p.side_t <= 0.0 {
                p.side = if rng.f() < 0.5 { 1.0 } else { -1.0 };
                p.side_t = 0.7;
            }
        }
        p.stuck += h;
    } else {
        p.stuck = (p.stuck - h).max(0.0);
        if d.fly > 0.0 {
            p.lift = (p.lift - 1.2 * h).max(0.0);
        }
    }
    if d.hop && go && p.gr && !wet {
        p.vy = p.vy.max(4.2);
    }
    let walking = go && moved > 1e-3 && d.fly == 0.0;
    p.amp += ((if walking { 1.0 } else { 0.0 }) - p.amp) * (h * 10.0).min(1.0);
    p.t += h * if d.fly > 0.0 { 9.0 } else { 1.2 } + moved * 4.5 / ph.max(0.45);
    if p.t > 6283.185 {
        p.t -= 6283.185;
    }
}

/// 射線碰到方塊的距離(沒碰到 = INFINITY)
pub fn ray_box(o: [f32; 3], d: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> f32 {
    let (mut tn, mut tf) = (f32::NEG_INFINITY, f32::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-9 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return f32::INFINITY;
            }
            continue;
        }
        let (mut t0, mut t1) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
        }
        tn = tn.max(t0);
        tf = tf.min(t1);
    }
    if tn <= tf && tf > 0.0 { tn.max(0.0) } else { f32::INFINITY }
}

impl Pen<'_> {
    /// 每隔幾秒:也許在 14–34 格外、沒人看得到的地方出現一隻野生動物(eyes:大家站在哪、看哪邊)
    fn spawn_animal(&mut self, w: &World, l: &Lead, eyes: &[mobs::Eye], sky: &Sky) {
        if self.list.iter().filter(|p| p.wild).count() >= WILD_MAX || crate::terrain::beyond(l.x as i32, l.z as i32) {
            return;
        }
        for tries in (0..6).rev() {
            let ang = self.st.rng.f() * 6.2832;
            let r = 14.0 + self.st.rng.f() * 20.0;
            let x = (l.x + ang.cos() * r).floor() as i32;
            let z = (l.z + ang.sin() * r).floor() as i32;
            if !w.loaded(x, z) {
                continue;
            }
            let (y, hab) = habitat_at(w, x, z);
            if w.wards.inside([x as f32 + 0.5, z as f32 + 0.5], y as f32 + 1.0) {
                continue; // 結界裡面不會冒出來
            }
            if hab == 0 || y >= CH - 4 || solid(w.get(x, y + 1, z)) || solid(w.get(x, y + 2, z)) {
                continue;
            }
            if mobs::in_sight(w, eyes, [x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5]) {
                continue; // 不在誰旁邊、也不在誰眼前冒出來
            }
            if hab == 1 && tries > 1 && self.st.rng.f() < 0.5 {
                continue; // 樹林和水邊也要有機會
            }
            let wt = |d: &PetKind| {
                if d.w > 0.0 && d.hab.iter().any(|&hh| hab & hab_bit(hh) != 0) && time_ok(d.time, sky) && d.sea >> sky.season & 1 != 0 {
                    d.w
                } else {
                    0.0
                }
            };
            let total: f32 = PETS.iter().map(wt).sum();
            if total <= 0.0 {
                continue;
            }
            let mut roll = self.st.rng.f() * total;
            let mut s = PETS.iter().position(|d| wt(d) > 0.0).unwrap_or(0);
            for (k, d) in PETS.iter().enumerate() {
                roll -= wt(d);
                if wt(d) > 0.0 && roll < 0.0 {
                    s = k;
                    break;
                }
            }
            self.st.seq += 1;
            let p = [x as f32 + 0.5, y as f32 + 1.0 + PETS[s].fly * 0.6, z as f32 + 0.5];
            let pet = Pet::new(self.st.seq, s, p, true, &mut self.st.rng);
            self.list.push(Held::New(pet));
            return;
        }
    }

    /// 跟物理同樣的小步:出現、走路、跟著你、看家、咬怪物、幫忙做事
    #[allow(clippy::too_many_arguments)]
    /// others:連線時一起玩的人(名字、位置):他們身邊也會有動物,他們的寵物跟著他們
    pub fn tick(&mut self, w: &mut World, l: &Lead, others: &[(String, Lead)], mobs: &mut mobs::Herd, sky: &Sky, h: f32, out: &mut Out, mob_out: &mut mobs::Out) {
        self.st.spawn_t -= h;
        if self.st.spawn_t <= 0.0 {
            self.st.spawn_t = (4.0 + self.st.rng.f() * 3.0) / (1 + others.len()) as f32;
            let k = self.st.rng.pick(others.len() + 1);
            let at = others.get(k).map_or(*l, |o| o.1);
            self.spawn_animal(w, &at, mobs.eyes(), sky);
        }
        let host = *l;
        // 每隻要看的人:野生的看最近的那個,寵物看主人(主人不在就待著不動)
        let lead_of = |p: &Pet| -> Option<Lead> {
            if p.wild {
                let d = |q: &Lead| (q.x - p.x).powi(2) + (q.z - p.z).powi(2);
                Some(others.iter().map(|o| o.1).fold(host, |a, b| if d(&b) < d(&a) { b } else { a }))
            } else if p.o.is_empty() {
                Some(host)
            } else {
                others.iter().find(|o| o.0 == p.o).map(|o| o.1)
            }
        };
        // 你站著不動多久了(寵物會坐下、跑來蹭你、找人玩)
        let mv = (l.x - self.st.last[0]).hypot(l.z - self.st.last[1]);
        self.st.still = if mv < 0.02 && !l.dead { self.st.still + h } else { 0.0 };
        self.st.last = [l.x, l.z];
        let still = self.st.still;
        for (n, o) in others {
            let e = self.st.still_o.entry(n.clone()).or_insert((0.0, [o.x, o.z]));
            let mv = (o.x - e.1[0]).hypot(o.z - e.1[1]);
            e.0 = if mv < 0.02 && !o.dead { e.0 + h } else { 0.0 };
            e.1 = [o.x, o.z];
        }
        self.st.still_o.retain(|n, _| others.iter().any(|o| &o.0 == n));
        // 每隻看的是自己跟著的人站著多久(野生的、房主的看房主)
        let still_o: std::collections::HashMap<String, f32> = self.st.still_o.iter().map(|(n, e)| (n.clone(), e.0)).collect();
        let still_of = |p: &Pet| if p.wild || p.o.is_empty() { still } else { still_o.get(&p.o).copied().unwrap_or(0.0) };
        self.st.think_t -= h;
        let think = self.st.think_t <= 0.0;
        if think {
            self.st.think_t = 0.25;
        }
        let mut list = std::mem::take(&mut self.list);
        // 寵物頁按了「叫過來」
        for id in std::mem::take(&mut self.st.calls) {
            if let Some(p) = list.iter_mut().find(|p| p.id == id && !p.wild)
                && let Some(l) = lead_of(p)
            {
                p.mode = 0;
                teleport(w, p, &l, &mut mob_out.puffs);
            }
        }
        let fans = list.iter().filter(|p| !p.wild && p.mode == 0).count();
        let mut fan_j = 0;
        let spots: Vec<(u32, f32, f32)> = list.iter().filter(|p| !p.wild).map(|p| (p.id, p.x, p.z)).collect();
        let rng = &mut self.st.rng;
        // 同一個主人的兩隻、閒著的寵物,主人站著不動時偶爾繞著他追著玩(平均二十幾秒找一次)
        let mut calm: Vec<&str> = std::iter::once("").filter(|_| still > 2.0).chain(still_o.iter().filter(|e| *e.1 > 2.0).map(|e| e.0.as_str())).collect();
        calm.sort();
        if think && !calm.is_empty() && rng.f() < 0.012 {
            let who = calm[rng.pick(calm.len())];
            let idle: Vec<usize> = (0..list.len())
                .filter(|&i| {
                    let p = &list[i];
                    !p.wild && p.o == who && p.mode == 0 && p.mood == 0 && p.fun <= 0.0 && p.foe.is_none() && PETS[p.s].fly == 0.0
                })
                .collect();
            if idle.len() >= 2 {
                let a = rng.pick(idle.len());
                let b = (a + 1 + rng.pick(idle.len() - 1)) % idle.len();
                for (j, i) in [idle[a], idle[b]].into_iter().enumerate() {
                    let p = &mut list[i];
                    p.mood = 2;
                    p.mt = 5.0;
                    p.ph = j as f32 * std::f32::consts::PI;
                    p.fun = 30.0 + rng.f() * 30.0;
                }
            }
        }
        let mut k = list.len();
        while k > 0 {
            k -= 1;
            let p: &mut Pet = &mut list[k];
            let d = &PETS[p.s];
            let Some(lead) = lead_of(p) else {
                // 主人(客人)不在:原地待著
                p.cd = (p.cd - h).max(0.0);
                p.hit = (p.hit - h).max(0.0);
                step(w, p, h, 0.0, 0.0, 0.0, None, rng);
                continue;
            };
            let l = &lead;
            let still = still_of(p);
            if pet_hits(w, p) {
                // 有方塊放在牠站的地方:爬上去,不然離開那裡
                let y0 = p.y;
                p.y = p.y.floor() + 1.0;
                if pet_hits(w, p) {
                    p.y = y0;
                    if p.wild {
                        bury(&mut self.st.gone, list.remove(k));
                        continue;
                    }
                    teleport(w, p, l, &mut mob_out.puffs);
                }
            }
            if p.y < Y0 as f32 - 4.0 {
                if p.wild {
                    bury(&mut self.st.gone, list.remove(k));
                    continue;
                }
                teleport(w, p, l, &mut mob_out.puffs);
            }
            let (mut gx, mut gz, mut speed) = (0.0, 0.0, 0.0);
            let mut look: Option<[f32; 2]> = None;
            p.cd = (p.cd - h).max(0.0);
            p.hit = (p.hit - h).max(0.0);
            if p.wild {
                let (dx, dz) = (l.x - p.x, l.z - p.z);
                let dist = (dx * dx + dz * dz).sqrt();
                p.life += h;
                if dist > 56.0 || (p.life > 300.0 && dist > 24.0) {
                    bury(&mut self.st.gone, list.remove(k));
                    continue;
                }
                let hd = (host.x - p.x).hypot(host.z - p.z);
                if think && hd < 12.0 && self.st.seen >> p.s & 1 == 0 {
                    let a = [p.x, p.y + p.h() / 2.0, p.z];
                    if !line_blocked(w, a, [host.x, host.y + physics::EYE, host.z]) {
                        self.st.seen |= 1 << p.s;
                        out.toasts.push(format!("發現野生的{}!最愛吃{}(P 看圖鑑)", d.n, crate::items::name(d.food)));
                    }
                }
                if l.held == d.food && dist < 8.0 && !l.dead {
                    // 聞到最愛的食物,走過來
                    if dist > 1.5 {
                        gx = l.x;
                        gz = l.z;
                        speed = d.spd * 0.6;
                    } else {
                        look = Some([l.x, l.z]);
                    }
                } else if let Some(g) = wander(w, p, h, p.x, p.z, 5.0, rng) {
                    (gx, gz, speed) = (g[0], g[1], d.spd * 0.4);
                }
            } else if p.mode == 0 {
                // 跟著你:在你旁邊幾步的地方,自己那一邊(不會穿過你)
                let j = fan_j;
                fan_j += 1;
                let (row, col) = (j / 7, j % 7);
                let in_row = 7.min(fans - row * 7);
                let rad = 2.6 + row as f32 * 1.3 + d.r;
                let dist = (l.x - p.x).hypot(l.z - p.z);
                let py = if l.fly { stand_y(w, l.x, l.y, l.z).map_or(l.y, |y| y as f32) } else { l.y };
                if dist > 20.0 || (py - p.y).abs() > if d.fly > 0.0 { 18.0 } else { 10.0 } || (p.stuck > 3.0 && dist > 5.0) {
                    teleport(w, p, l, &mut mob_out.puffs);
                    continue;
                }
                let (ax, az) = if dist > 0.05 { ((p.x - l.x) / dist, (p.z - l.z) / dist) } else { (-l.a.sin(), -l.a.cos()) };
                if dist < rad - 1.0 {
                    p.fw = true;
                    p.fb = [ax, az];
                } else if !p.fw && dist > rad + 1.5 {
                    let b = ax.atan2(az) + (col as f32 - (in_row as f32 - 1.0) / 2.0) * 0.5;
                    p.fw = true;
                    p.fb = [b.sin(), b.cos()];
                }
                if p.fw {
                    gx = l.x + p.fb[0] * rad;
                    gz = l.z + p.fb[1] * rad;
                    let gd = (gx - p.x).hypot(gz - p.z);
                    if gd < 0.6 {
                        p.fw = false;
                        look = Some([l.x, l.z]);
                    } else {
                        speed = (d.spd * 2.4).min(gd * 3.0);
                    }
                } else {
                    look = Some([l.x, l.z]);
                    for &(qid, qx, qz) in &spots {
                        if qid == p.id {
                            continue;
                        }
                        let (ex, ez) = (p.x - qx, p.z - qz);
                        let qd = ex.hypot(ez);
                        if qd > 0.9 {
                            continue;
                        }
                        let t = if p.id < qid { 1.0 } else { -1.0 };
                        gx = p.x + if qd > 0.05 { ex / qd } else { az * t };
                        gz = p.z + if qd > 0.05 { ez / qd } else { -ax * t };
                        speed = d.spd * 0.4;
                        look = None;
                        break;
                    }
                }
            } else {
                // 待在家:在家附近走走,走太遠就回去
                if let Some(g) = wander(w, p, h, p.hx, p.hz, 4.0, rng) {
                    (gx, gz, speed) = (g[0], g[1], d.spd * 0.4);
                }
                if (p.x - p.hx).hypot(p.z - p.hz) > 12.0 || p.y < p.hy - 8.0 {
                    (p.x, p.y, p.z, p.vy) = (p.hx, p.hy, p.hz, 0.0);
                }
            }
            if !p.wild {
                let dl = (l.x - p.x).hypot(l.z - p.z);
                p.fun = (p.fun - h).max(0.0);
                p.mt = (p.mt - h).max(0.0);
                if p.mt <= 0.0 {
                    p.mood = 0;
                }
                if l.held == d.food && dl < 7.0 && !l.dead && p.mood != 2 {
                    // 討食:你拿著牠最愛吃的,走過來看著你跳
                    p.mood = 3;
                    p.mt = 0.3;
                    look = Some([l.x, l.z]);
                    if dl > p.r() + 1.2 {
                        (gx, gz, speed) = (l.x, l.z, d.spd * 1.2);
                    } else {
                        speed = 0.0;
                        if p.gr && d.fly == 0.0 && p.vy <= 0.0 && rng.f() < h * 2.5 {
                            p.vy = 4.0;
                        }
                    }
                } else if think && p.mood == 0 && p.mode == 0 && p.fun <= 0.0 && p.aff >= 50 && still > 2.0 && dl < 9.0 && rng.f() < 0.02 {
                    // 好感 50 以上:偶爾跑過來蹭你
                    p.mood = 1;
                    p.mt = 5.0;
                    p.fun = 25.0 + rng.f() * 25.0;
                }
                match p.mood {
                    1 => {
                        if dl > p.r() + 0.6 {
                            (gx, gz, speed) = (l.x, l.z, d.spd * 1.5);
                            look = None;
                        } else {
                            speed = 0.0;
                            look = Some([l.x, l.z]);
                            if p.mt > 1.2 {
                                p.mt = 1.2;
                                if d.fly == 0.0 && p.gr {
                                    p.vy = 4.5;
                                }
                                mob_out.puffs.push(Puff::glyph([p.x, p.y + p.h() + 0.1, p.z], 0xff5d86, 5, 0.5, 1.3));
                            }
                        }
                    }
                    2 => {
                        // 兩隻在你身邊的圓上,一前一後追著跑
                        p.ph += h * 1.6;
                        let r = 2.8 + d.r;
                        (gx, gz, speed) = (l.x + p.ph.sin() * r, l.z + p.ph.cos() * r, d.spd * 1.5);
                        look = None;
                    }
                    _ => {}
                }
                // 坐下(你站著不動 4 秒)、趴著睡(待在家、該睡的時候:晚上,貓頭鷹是白天)
                let sleepy = match d.time {
                    Time::Night => sky.dayf > 0.6,
                    _ => sky.dayf < 0.25,
                };
                let want = if p.foe.is_some() || p.mood != 0 || d.fly > 0.0 {
                    0.0
                } else if p.mode == 1 && sleepy {
                    2.0
                } else if p.mode == 0 && still > 4.0 && speed == 0.0 {
                    1.0
                } else {
                    0.0
                };
                p.rest += (want - p.rest).clamp(-h * 3.0, h * 1.5);
                if want > 0.0 {
                    speed = 0.0;
                }
                if p.rest > 1.5 {
                    p.zt -= h;
                    if p.zt <= 0.0 {
                        p.zt = 2.0 + rng.f();
                        mob_out.puffs.push(Puff::glyph([p.x, p.y + p.h() * 0.7 + 0.2, p.z], 0xbcd6ff, 1, 0.1, 0.5));
                    }
                }
            }
            if d.dmg > 0 && !p.wild {
                // 保護:追咬你(或家)附近的怪物
                if think {
                    p.foe = None;
                    let mut best = 10.0;
                    let (cx, cz) = if p.mode == 1 { (p.hx, p.hz) } else { (l.x, l.z) };
                    for m in &mobs.list {
                        let md = (m.x - p.x).hypot(m.z - p.z);
                        if md < best && (m.x - cx).hypot(m.z - cz) < 12.0 && (m.y - p.y).abs() < 5.0 {
                            best = md;
                            p.foe = Some(m.id);
                        }
                    }
                }
                match p.foe.and_then(|id| mobs.list.iter().position(|m| m.id == id)) {
                    Some(mi) => {
                        let (mx, my, mz) = (mobs.list[mi].x, mobs.list[mi].y, mobs.list[mi].z);
                        (gx, gz, speed) = (mx, mz, d.spd * 1.3);
                        look = None;
                        let md = (mx - p.x).hypot(mz - p.z);
                        if md < p.r() + 0.75 && (my - p.y).abs() < 2.0 && p.cd <= 0.0 {
                            p.cd = 0.8;
                            p.hit = 0.35;
                            mob_out.puffs.push(Puff::new([mx, my + 1.0, mz], 0xffffff, 4, 0.4, 1.5));
                            // 寵物咬死的:東西照掉,經驗不算你的
                            let n = mob_out.killed.len();
                            if mobs.hurt(mi, d.dmg, p.x, p.z, mob_out) {
                                mob_out.killed.truncate(n);
                                p.foe = None;
                            }
                        }
                    }
                    None => p.foe = None,
                }
            }
            if !p.wild {
                p.at -= h;
                if p.at <= 0.0 {
                    p.at = 1.0;
                    chores(w, p, rng, out, &mut mob_out.puffs);
                }
            }
            step(w, p, h, gx, gz, speed, look, rng);
        }
        self.list = list;
    }

    /// 早上 6 點(睡醒也算):好感 +1,長大的動物帶東西回來
    pub fn morning(&mut self, w: &World, farm: &mut Farm) -> Morning {
        let mut got: Vec<(Id, u16)> = Vec::new();
        let add = |got: &mut Vec<(Id, u16)>, id: Id, n: u16| {
            if n == 0 {
                return;
            }
            match got.iter_mut().find(|g| g.0 == id) {
                Some(g) => g.1 += n,
                None => got.push((id, n)),
            }
        };
        let mut m = Morning::default();
        let mut news = Vec::new();
        for k in 0..self.list.len() {
            if self.list[k].wild {
                continue;
            }
            let (s, aff, grown) = {
                let p = &mut self.list[k];
                p.aff = (p.aff + 1).min(100);
                p.tr = 0;
                (p.s, p.aff, p.grown)
            };
            if grown < 1.0 {
                continue;
            }
            let name = self.list[k].name.clone();
            // 客人的寵物帶回來的給客人(房主這邊記在 owed)
            let owner = self.list[k].o.clone();
            let mut pg: Vec<(Id, u16)> = Vec::new();
            let mut pc = 0u32;
            let (px, py, pz) = (self.list[k].x, self.list[k].y, self.list[k].z);
            let rng = &mut self.st.rng;
            match PETS[s].abil {
                Abil::Egg => {
                    add(&mut pg, ITEM_EGG, 1 + (aff >= 60) as u16 + (aff >= 100) as u16);
                    if rng.f() < 0.04 {
                        add(&mut pg, EGG as Id, 1);
                        news.push(format!("{name} 下了一顆寵物蛋!"));
                    }
                }
                Abil::Milk => add(&mut pg, ITEM_MILK, 1 + (aff >= 70) as u16),
                Abil::Pollen => {
                    if flowers_near(w, [px, py, pz], 8) {
                        add(&mut pg, ITEM_HONEY, 1 + (aff >= 80) as u16);
                    }
                }
                Abil::Coin => {
                    pc += 5 + (aff / 4) as u32 + (rng.f() * 6.0) as u32;
                    if rng.f() < 0.03 {
                        add(&mut pg, EGG as Id + 1, 1);
                        news.push(format!("{name} 撿回一顆稀有寵物蛋!"));
                    }
                }
                Abil::Forage => {
                    let known: Vec<usize> = (0..CROPS.len()).filter(|&c| farm.known(c) && farm::tier(c) <= 3).collect();
                    if !known.is_empty() {
                        let c = known[rng.pick(known.len())];
                        add(&mut pg, CROP_ITEM0 + c as Id, 1 + (aff >= 60) as u16);
                    }
                }
                Abil::Gift => {
                    let known: Vec<usize> = (0..CROPS.len()).filter(|&c| farm.known(c)).collect();
                    if !known.is_empty() {
                        let c = known[rng.pick(known.len())];
                        add(&mut pg, SEED0 + c as Id, 2);
                    }
                    if rng.f() < 0.2 {
                        // 偶爾:還沒人發現過、親代都知道的作物
                        let next: Vec<usize> = (0..CROPS.len())
                            .filter(|&c| !farm.known(c) && CROPS[c].a >= 0 && farm.known(CROPS[c].a as usize) && farm.known(CROPS[c].b as usize))
                            .collect();
                        if !next.is_empty() {
                            let c = next[rng.pick(next.len())];
                            add(&mut pg, SEED0 + c as Id, 1);
                            farm.discovered |= 1 << c;
                            news.push(format!("{name} 叼回了沒見過的種子:{}!", CROPS[c].n));
                        }
                    }
                    if rng.f() < 0.03 {
                        add(&mut pg, EGG as Id, 1);
                        news.push(format!("{name} 叼回一顆寵物蛋!"));
                    }
                }
                _ => {}
            }
            if owner.is_empty() {
                for (id, n) in pg {
                    add(&mut got, id, n);
                }
                m.coins += pc;
            } else {
                m.owed.extend(pg.into_iter().map(|(id, n)| (owner.clone(), id, n)));
                if pc > 0 {
                    m.owed_coins.push((owner.clone(), pc));
                }
            }
        }
        let mut parts: Vec<String> = got.iter().map(|&(id, n)| format!("{}×{n}", crate::items::name(id))).collect();
        if m.coins > 0 {
            parts.push(format!("金幣 +{}", m.coins));
        }
        if !parts.is_empty() {
            m.toasts.push(format!("寵物們帶來了:{}", parts.join("、")));
        }
        m.toasts.extend(news);
        self.st.coins += m.coins;
        m.gives = got;
        m
    }

    /// 蛋孵出來了:一隻已經認得你的寶寶
    pub fn hatch(&mut self, egg: u8, [x, y, z]: [i32; 3], day: u32) -> String {
        let pool = egg_pool(egg);
        let total: f32 = pool.iter().map(|q| q.1).sum();
        let mut roll = self.st.rng.f() * total;
        let mut s = pool[0].0;
        for &(k, wt) in pool {
            roll -= wt;
            if roll < 0.0 {
                s = k;
                break;
            }
        }
        self.st.seq += 1;
        let mut p = Pet::new(self.st.seq, s, [x as f32 + 0.5, y as f32, z as f32 + 0.5], false, &mut self.st.rng);
        p.grown = 0.55;
        p.aff = 40;
        p.name = self.free_name();
        p.fed = day;
        let msg = format!("蛋孵出來了!是一隻{}寶寶,取名叫「{}」", PETS[s].n, p.name);
        self.list.push(Held::New(p));
        self.st.seen |= 1 << s;
        self.st.tamed |= 1 << s;
        msg
    }

    pub fn pick(&self, eye: [f32; 3], look: [f32; 3], block: f32) -> Option<usize> {
        self.view().pick(eye, look, block)
    }

    fn love(p: &mut Pet, n: i32, puffs: &mut Vec<Puff>) {
        p.aff = (p.aff + n).min(100);
        puffs.push(Puff::glyph([p.x, p.y + p.h() + 0.1, p.z], 0xff5d86, 4, 0.5, 1.3));
    }

    /// 右鍵點動物:野生的餵最愛的食物試著馴服;自己的餵東西(一天一次)、空手摸摸(一天一次)
    pub fn use_on(&mut self, i: usize, held: Id, day: u32, creative: bool) -> Used {
        let me = self.st.me.clone();
        self.use_by(i, held, day, creative, &me)
    }
    /// 同上,who 是誰點的(連線:房主替客人算,馴服了主人就是 who)
    pub fn use_by(&mut self, i: usize, held: Id, day: u32, creative: bool, who: &str) -> Used {
        let mut u = Used { used: true, ..Default::default() };
        let tamed = self.list.iter().filter(|p| p.mine(who)).count();
        let p = &self.list[i];
        let d = &PETS[p.s];
        let food = held == d.food;
        let edible = food || farm::produce_crop(held).is_some() || farm::dish_of(held).is_some();
        if p.wild {
            if tamed >= PET_MAX {
                u.hint = Some((format!("寵物已經 {PET_MAX} 隻了"), 2.0));
                return u;
            }
            if !creative && !food {
                if held != 0 && !edible {
                    return Used::default();
                }
                u.hint = Some((format!("{}最愛吃{}", d.n, crate::items::name(d.food)), 2.0));
                return u;
            }
            if !creative {
                u.take = true;
            }
            let chance = d.tame * (1.0 + p.tries as f32 * 0.35);
            if creative || self.st.rng.f() < chance {
                let name = self.free_name();
                let mine = who == self.st.me;
                let p = &mut self.list[i];
                p.wild = false;
                p.name = name;
                p.o = who.to_string();
                p.aff = 20;
                p.mode = 0;
                p.fed = day;
                p.life = 0.0;
                p.goal = None;
                if mine {
                    self.st.tamed |= 1 << p.s;
                    self.st.seen |= 1 << p.s;
                }
                u.tame = true;
                u.puffs.push(Puff::glyph([p.x, p.y + p.h() + 0.1, p.z], 0xff5d86, 10, 0.8, 1.6));
                u.toast = Some(format!("{}願意跟著你了!取名叫「{}」(按 {} 看寵物)", d.n, p.name, crate::bind::Act::Pets.name()));
            } else {
                let p = &mut self.list[i];
                p.tries += 1;
                u.puffs.push(Puff::new([p.x, p.y + p.h(), p.z], 0xd2d2d2, 5, 0.3, 1.0));
                u.hint = Some((format!("{}吃掉了……再餵一次試試", d.n), 1.6));
            }
            return u;
        }
        let p = &mut self.list[i];
        if edible {
            if p.fed == day {
                u.hint = Some((format!("{}今天吃飽了", p.name), 1.5));
                return u;
            }
            u.take = true;
            u.fed = true;
            p.fed = day;
            Self::love(p, if food { 15 } else { 5 }, &mut u.puffs);
            u.hint = Some((format!("{}{}", p.name, if food { "最愛這個了!好感 +15" } else { "吃得很開心,好感 +5" }), 1.6));
            return u;
        }
        if held != 0 {
            return Used::default();
        }
        if p.pat != day {
            p.pat = day;
            Self::love(p, 5, &mut u.puffs);
            u.hint = Some((format!("摸摸{},好感 +5", p.name), 1.4));
        } else {
            u.puffs.push(Puff::glyph([p.x, p.y + p.h() + 0.1, p.z], 0xff5d86, 2, 0.4, 1.2));
        }
        u
    }

    pub fn tip(&self, i: usize, held: Id, day: u32) -> String {
        self.view().tip(i, held, day)
    }

    /// 寵物頁:跟我走 / 待在這裡
    pub fn toggle_mode(&mut self, id: u32) {
        if let Some(p) = self.list.iter_mut().find(|p| p.id == id && !p.wild) {
            p.mode ^= 1;
            (p.hx, p.hy, p.hz) = (p.x, p.y, p.z);
            p.goal = None;
        }
    }
    /// 寵物頁:放生(回到野外)
    pub fn free(&mut self, id: u32) -> Option<String> {
        let p = self.list.iter_mut().find(|p| p.id == id && !p.wild)?;
        let msg = format!("{} 回到野外去了", p.name);
        p.wild = true;
        p.name.clear();
        p.o.clear();
        p.life = 0.0;
        p.aff = 0;
        p.tries = 0;
        p.goal = None;
        Some(msg)
    }
    pub fn rename(&mut self, id: u32, name: &str) {
        // 朋友傳來的可能夾著換行、tab:存檔一行一隻,會讀壞
        let v: String = name.trim().chars().filter(|c| !c.is_control()).take(8).collect();
        if v.is_empty() {
            return;
        }
        if let Some(p) = self.list.iter_mut().find(|p| p.id == id && !p.wild) {
            p.name = v;
        }
    }

    /// 存檔:第一行 seq 見過 馴服過 金幣;之後每隻你的寵物一行(名字放最後)
    pub fn to_text(&self) -> String {
        let mut s = format!("{} {} {} {}\n", self.st.seq, self.st.seen, self.st.tamed, self.st.coins);
        for p in self.list.iter().filter(|p| !p.wild) {
            s += &format!(
                "{} {:.2} {:.2} {:.2} {} {} {} {} {:.2} {:.2} {:.2} {:.3} {} {}{}\n",
                p.s, p.x, p.y, p.z, p.aff, p.fed, p.pat, p.mode, p.hx, p.hy, p.hz, p.grown, p.tr, p.name,
                if p.o.is_empty() { String::new() } else { format!("\t{}", p.o) }
            );
        }
        s
    }
}

impl Pets {
    pub fn from_text(t: &str, seed: u32) -> Pets {
        let mut ps = Pets::new(seed);
        let mut lines = t.lines();
        if let Some(head) = lines.next() {
            let v: Vec<u32> = head.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            ps.seq = v.first().copied().unwrap_or(0) % (1 << 30);
            ps.seen = v.get(1).copied().unwrap_or(0) as u16 & 0x1fff;
            ps.tamed = v.get(2).copied().unwrap_or(0) as u16 & 0x1fff;
            ps.coins = v.get(3).copied().unwrap_or(0);
        }
        for line in lines {
            let v: Vec<&str> = line.splitn(14, ' ').collect();
            if v.len() < 14 {
                continue;
            }
            let f = |i: usize| v[i].parse::<f32>().ok().filter(|x| x.is_finite());
            let u = |i: usize| v[i].parse::<u32>().ok();
            let (Some(s), Some(x), Some(y), Some(z)) = (u(0).map(|s| s as usize).filter(|&s| s < PETS.len()), f(1), f(2), f(3)) else {
                continue;
            };
            ps.seq += 1;
            let mut p = Pet::new(ps.seq, s, [x, y, z], false, &mut ps.rng);
            p.aff = u(4).unwrap_or(20).min(100) as i32;
            p.fed = u(5).unwrap_or(0);
            p.pat = u(6).unwrap_or(0);
            p.mode = u(7).unwrap_or(0).min(1) as u8;
            p.hx = f(8).unwrap_or(x);
            p.hy = f(9).unwrap_or(y);
            p.hz = f(10).unwrap_or(z);
            p.grown = f(11).unwrap_or(1.0).clamp(0.55, 1.0);
            p.tr = u(12).unwrap_or(0).min(3) as u8;
            // 名字後面有 tab 的話,後面是主人(連線的客人)的名字
            let (name, owner) = v[13].split_once('\t').unwrap_or((v[13], ""));
            p.name = name.chars().take(8).collect();
            p.o = owner.chars().filter(|c| !c.is_control()).take(10).collect();
            if p.name.is_empty() {
                p.name = NAMES[0].into();
            }
            if p.o.is_empty() {
                ps.seen |= 1 << s;
                ps.tamed |= 1 << s;
            }
            ps.born.push(p);
            if ps.born.len() >= PET_MAX {
                break;
            }
        }
        ps
    }
}

/// 每秒一次:鴨子吃雜草,豬拱松露
fn chores(w: &mut World, p: &mut Pet, rng: &mut Rng, out: &mut Out, puffs: &mut Vec<Puff>) {
    match PETS[p.s].abil {
        Abil::Weed => {
            let Some(c) = nearest_block(w, p, TALL, 6) else { return };
            w.set(c[0], c[1], c[2], AIR);
            out.edits.push(c);
            puffs.push(Puff::new([c[0] as f32 + 0.5, c[1] as f32 + 0.3, c[2] as f32 + 0.5], 0x5f9f3c, 6, 0.5, 1.5));
            if rng.f() < 0.25 {
                let c = rng.pick(8);
                out.give(p, SEED0 + c as Id, 1, format!("{} 從草裡翻出了{}種子", p.name, CROPS[c].n));
            }
        }
        Abil::Truffle
            if p.mode == 0
                && p.amp > 0.5
                && p.tr < 3
                && p.grown >= 1.0
                && w.get(p.x.floor() as i32, (p.y - 0.5).floor() as i32, p.z.floor() as i32) == GRASS =>
        {
            if rng.f() < 0.015 {
                p.tr += 1;
                out.give(p, ITEM_TRUFFLE, 1, format!("{} 拱出了一顆松露!", p.name));
                puffs.push(Puff::new([p.x, p.y + 0.2, p.z], 0x6b4a32, 8, 0.4, 1.8));
            }
        }
        _ => {}
    }
}
/// r 格內(上下 2 格)最近的這種方塊
fn nearest_block(w: &World, p: &Pet, id: u8, r: i32) -> Option<[i32; 3]> {
    let (x, y, z) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let mut best = None;
    let mut bd = i32::MAX;
    for dy in -2..=2 {
        for dz in -r..=r {
            for dx in -r..=r {
                if dx * dx + dz * dz > r * r || w.get(x + dx, y + dy, z + dz) != id {
                    continue;
                }
                let dd = dx * dx + dz * dz + dy * dy;
                if dd < bd {
                    bd = dd;
                    best = Some([x + dx, y + dy, z + dz]);
                }
            }
        }
    }
    best
}
/// 蜜蜂附近 r 格內有長大的花(上下 4 格)
fn flowers_near(w: &World, [x, y, z]: [f32; 3], r: i32) -> bool {
    let (cx, cy, cz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    for dy in -4..=4 {
        for dz in -r..=r {
            for dx in -r..=r {
                let b = w.get(cx + dx, cy + dy, cz + dz);
                if b >= CROP0 && stage_of(b) >= 2 && CROPS[crop_of(b)].arch == farm::Arch::Flower {
                    let (ex, ez) = ((cx + dx) as f32 + 0.5 - x, (cz + dz) as f32 + 0.5 - z);
                    if ex * ex + ez * ez <= (r * r) as f32 {
                        return true;
                    }
                }
            }
        }
    }
    false
}
