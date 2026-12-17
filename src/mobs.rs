//! 怪物、弓箭、玩家的血量。照網頁版 MOBK / spawnMob / tickEntities / hurtMob / hurtPlayer / melee / shoot。
//! 不依賴 Bevy,`cargo test` 測得到。
//!
//! 一個人玩的版本:怪物只會找你。第 7 段加了 Boss(召喚石叫出來,見 spawn_boss / boss_tick)和裝備掉落。
//! 第 4 段加了:火球爆炸、貫穿箭、旋風斬、衝鋒、盾牆、光盾,和召喚出來幫你打的動物(Ally)。

use crate::block::*;
use crate::items::{self, Id};
use crate::physics::{self, Player};
use crate::world::{CH, World};

/// 同時最多幾隻怪物
pub const MOB_MAX: usize = 14;
/// 玩家的血量上限(10 顆心,一顆 2 點)
pub const HP_MAX: i32 = 20;
/// 近戰打得到多遠
pub const REACH: f32 = 3.2;

/// 一種怪物。parts:一個個方塊 [x0, y0, z0, x1, y1, z1, 顏色, 旗標],面朝 +z、腳在 0(還沒乘 sx、sy)。
/// 顏色 0–2 是身體,pal[3] 是眼睛(第 4 個值 2 = 畫上去的,否則會發光;身體顏色第 4 個值 1 = 發光)。
/// 旗標:1 走路前後擺 · 4 上下飄 · 8 左右晃 · 16 臉(前面畫眼睛) · 32 反著擺
pub struct Kind {
    pub n: &'static str,
    pub hp: i32,
    pub sp: f32,
    pub dmg: i32,
    pub sx: f32,
    pub sy: f32,
    pub core: i32,
    pub w: f32,
    /// 只出現在哪個區域(−1 = 到處)
    pub reg: i8,
    /// 掉的區域素材(0 = 沒有)
    pub mat: Id,
    /// 射箭的傷害(0 = 不射)
    pub shoot: i32,
    pub pal: [[u8; 4]; 4],
    /// 花紋:4 甲片 · 8 肋骨 · 9 繃帶 · 10 裂縫裡的岩漿
    pub pat: u8,
    pub parts: &'static [[f32; 8]],
    /// Boss 才有:招式、傷害、顏色
    pub boss: Option<Boss>,
}

/// Boss 的招式。sk:1 跳起來砸地(sd 傷害,落地 4.5 格內)· 2 叫兩隻地區的怪物 · 3 一排箭(an 支、ad 傷害)
#[derive(Clone, Copy, Debug)]
pub struct Boss {
    pub sk: u8,
    pub sd: i32,
    pub ad: i32,
    pub an: u32,
    /// 粒子顏色
    pub fx: u32,
    pub xp: i32,
}

impl Kind {
    /// 模型的高度(最高的方塊頂)
    pub fn h(&self) -> f32 {
        self.parts.iter().map(|p| p[4]).fold(0.0, f32::max)
    }
}

pub const fn k(
    n: &'static str,
    hp: i32,
    sp: f32,
    dmg: i32,
    sx: f32,
    sy: f32,
    core: i32,
    w: f32,
    reg: i8,
    shoot: i32,
    pal: [[u8; 4]; 4],
    pat: u8,
    parts: &'static [[f32; 8]],
) -> Kind {
    let mat = if reg >= 0 { items::MAT0 + reg as Id } else { 0 };
    Kind { n, hp, sp, dmg, sx, sy, core, w, reg, mat, shoot, pal, pat, parts, boss: None }
}

/// Boss:不會自己生(權重 0),不掉一般的區域素材(打倒時另外給)
#[allow(clippy::too_many_arguments)]
pub const fn kb(n: &'static str, hp: i32, sp: f32, dmg: i32, sx: f32, sy: f32, core: i32, reg: i8, pal: [[u8; 4]; 4], pat: u8, b: Boss, parts: &'static [[f32; 8]]) -> Kind {
    Kind { n, hp, sp, dmg, sx, sy, core, w: 0.0, reg, mat: 0, shoot: 0, pal, pat, parts, boss: Some(b) }
}

/// 一般怪物有幾種(後面接 5 隻 Boss,照地區排)
pub const NORMAL: usize = 9;

pub static KINDS: [Kind; 14] = [
    k("怪物", 12, 2.6, 3, 1.0, 1.0, 1, 50.0, -1, 0,
        [[142, 114, 198, 0], [106, 82, 160, 0], [221, 208, 182, 0], [38, 37, 48, 2]], 0,
        &[[-0.22, 0.0, -0.1, -0.04, 0.62, 0.12, 1.0, 1.0], [0.04, 0.0, -0.1, 0.22, 0.62, 0.12, 1.0, 1.0],
          [-0.44, 0.5, -0.05, -0.27, 1.3, 0.18, 0.0, 1.0], [0.27, 0.5, -0.05, 0.44, 1.3, 0.18, 0.0, 1.0],
          [-0.27, 0.6, -0.14, 0.27, 1.32, 0.22, 0.0, 0.0], [-0.2, 1.18, 0.1, 0.2, 1.55, 0.46, 0.0, 18.0],
          [-0.2, 1.55, 0.18, -0.12, 1.78, 0.26, 2.0, 0.0], [0.12, 1.55, 0.18, 0.2, 1.78, 0.26, 2.0, 0.0],
          [-0.05, 1.22, -0.22, 0.05, 1.42, -0.12, 2.0, 0.0], [-0.05, 0.98, -0.2, 0.05, 1.14, -0.12, 2.0, 0.0]]),
    k("骷髏射手", 10, 2.4, 2, 0.85, 1.0, 1, 22.0, -1, 3,
        [[246, 239, 224, 0], [110, 114, 144, 0], [156, 102, 52, 0], [38, 37, 48, 2]], 8,
        &[[-0.16, 0.0, -0.05, -0.07, 0.72, 0.05, 0.0, 1.0], [0.07, 0.0, -0.05, 0.16, 0.72, 0.05, 0.0, 1.0],
          [-0.3, 0.95, -0.04, -0.21, 1.35, 0.22, 0.0, 0.0], [0.21, 0.95, -0.04, 0.3, 1.35, 0.06, 0.0, 0.0],
          [-0.18, 0.66, -0.07, 0.18, 0.78, 0.07, 0.0, 0.0], [-0.04, 0.78, -0.04, 0.04, 0.9, 0.04, 1.0, 0.0],
          [-0.22, 0.9, -0.11, 0.22, 1.36, 0.11, 0.0, 0.0], [-0.2, 1.38, -0.18, 0.2, 1.76, 0.2, 0.0, 18.0],
          [-0.38, 0.76, 0.22, -0.32, 1.56, 0.28, 2.0, 0.0], [0.06, 0.95, -0.24, 0.18, 1.42, -0.12, 2.0, 0.0]]),
    k("影子", 6, 4.2, 2, 0.75, 0.75, 1, 20.0, -1, 0,
        [[62, 54, 86, 0], [106, 82, 160, 0], [46, 42, 64, 0], [200, 140, 255, 0]], 0,
        &[[-0.12, 0.18, -0.12, 0.12, 0.46, 0.12, 2.0, 4.0], [-0.2, 0.44, -0.16, 0.2, 0.86, 0.16, 0.0, 4.0],
          [-0.28, 0.84, -0.2, 0.28, 1.3, 0.2, 0.0, 4.0], [-0.2, 1.28, -0.18, 0.2, 1.62, 0.2, 0.0, 20.0],
          [-0.08, 1.62, -0.1, 0.08, 1.82, 0.06, 0.0, 4.0], [-0.62, 0.96, -0.08, -0.28, 1.06, 0.1, 1.0, 4.0],
          [0.28, 0.96, -0.08, 0.62, 1.06, 0.1, 1.0, 4.0], [-0.62, 0.72, 0.02, -0.54, 0.96, 0.1, 1.0, 4.0],
          [0.54, 0.72, 0.02, 0.62, 0.96, 0.1, 1.0, 4.0]]),
    k("石巨人", 32, 1.7, 6, 1.35, 1.35, 3, 8.0, -1, 0,
        [[182, 184, 194, 0], [128, 130, 142, 0], [79, 168, 96, 0], [38, 37, 48, 2]], 0,
        &[[-0.36, 0.0, -0.18, -0.1, 0.5, 0.18, 0.0, 1.0], [0.1, 0.0, -0.18, 0.36, 0.5, 0.18, 0.0, 1.0],
          [-0.64, 0.22, -0.18, -0.42, 1.4, 0.2, 0.0, 1.0], [0.42, 0.22, -0.18, 0.64, 1.4, 0.2, 0.0, 1.0],
          [-0.42, 0.48, -0.24, 0.42, 1.38, 0.26, 0.0, 0.0], [-0.17, 1.3, -0.06, 0.17, 1.6, 0.3, 1.0, 18.0],
          [-0.5, 1.38, -0.2, -0.16, 1.48, 0.2, 2.0, 0.0], [0.16, 1.38, -0.2, 0.5, 1.48, 0.2, 2.0, 0.0],
          [-0.24, 0.84, 0.26, 0.1, 1.12, 0.3, 1.0, 0.0], [-0.14, 1.6, -0.04, 0.08, 1.66, 0.2, 2.0, 0.0]]),
    k("史萊姆", 8, 2.2, 2, 0.9, 0.7, 1, 30.0, 0, 0,
        [[108, 192, 112, 0], [63, 148, 84, 0], [168, 224, 138, 0], [38, 37, 48, 2]], 0,
        &[[-0.42, 0.0, -0.42, 0.42, 0.84, 0.42, 0.0, 20.0], [-0.22, 0.84, -0.2, 0.22, 1.0, 0.2, 0.0, 4.0],
          [-0.12, 0.18, 0.42, 0.12, 0.26, 0.45, 1.0, 4.0], [-0.46, 0.08, 0.06, -0.42, 0.32, 0.18, 1.0, 4.0],
          [0.42, 0.14, -0.2, 0.46, 0.4, -0.08, 1.0, 4.0], [-0.3, 0.62, -0.3, -0.14, 0.78, -0.14, 2.0, 4.0]]),
    k("樹精", 26, 1.9, 4, 1.2, 1.5, 2, 35.0, 1, 0,
        [[156, 102, 52, 0], [108, 192, 112, 0], [110, 68, 38, 0], [38, 37, 48, 2]], 0,
        &[[-0.3, 0.0, -0.16, -0.06, 0.5, 0.16, 2.0, 1.0], [0.06, 0.0, -0.16, 0.3, 0.5, 0.16, 2.0, 1.0],
          [-0.26, 0.46, -0.2, 0.26, 1.34, 0.2, 0.0, 16.0], [-0.5, 0.96, -0.08, -0.26, 1.08, 0.08, 0.0, 0.0],
          [-0.58, 1.06, -0.08, -0.46, 1.42, 0.06, 0.0, 0.0], [0.26, 0.84, -0.08, 0.5, 0.96, 0.08, 0.0, 0.0],
          [0.46, 0.94, -0.08, 0.58, 1.3, 0.06, 0.0, 0.0], [-0.46, 1.32, -0.4, 0.46, 1.7, 0.4, 1.0, 0.0],
          [-0.3, 1.7, -0.26, 0.3, 1.84, 0.26, 1.0, 0.0], [-0.7, 1.36, -0.14, -0.46, 1.56, 0.1, 1.0, 0.0],
          [0.48, 1.24, -0.12, 0.68, 1.42, 0.1, 1.0, 0.0]]),
    k("木乃伊", 18, 2.5, 4, 1.0, 1.05, 2, 35.0, 2, 0,
        [[236, 200, 150, 0], [189, 140, 82, 0], [164, 116, 62, 0], [38, 37, 48, 2]], 9,
        &[[-0.2, 0.0, -0.1, -0.03, 0.7, 0.1, 0.0, 1.0], [0.03, 0.0, -0.1, 0.2, 0.7, 0.1, 0.0, 1.0],
          [-0.36, 1.1, -0.06, -0.22, 1.24, 0.52, 0.0, 1.0], [0.22, 1.1, -0.06, 0.36, 1.24, 0.52, 0.0, 1.0],
          [-0.22, 0.68, -0.12, 0.22, 1.3, 0.12, 0.0, 0.0], [-0.19, 1.3, -0.17, 0.19, 1.68, 0.19, 0.0, 18.0],
          [-0.05, 0.46, -0.26, 0.05, 1.1, -0.12, 1.0, 8.0], [0.12, 1.5, -0.24, 0.17, 1.62, -0.17, 1.0, 8.0]]),
    k("熔岩怪", 30, 2.2, 7, 1.15, 1.2, 3, 35.0, 3, 0,
        [[92, 62, 56, 0], [70, 48, 46, 0], [255, 112, 30, 1], [255, 225, 74, 0]], 10,
        &[[-0.32, 0.0, -0.16, -0.08, 0.45, 0.16, 0.0, 1.0], [0.08, 0.0, -0.16, 0.32, 0.45, 0.16, 0.0, 1.0],
          [-0.6, 0.42, -0.16, -0.38, 1.24, 0.16, 0.0, 1.0], [0.38, 0.42, -0.16, 0.6, 1.24, 0.16, 0.0, 1.0],
          [-0.4, 0.42, -0.26, 0.4, 1.42, 0.28, 0.0, 0.0], [-0.2, 1.3, 0.0, 0.2, 1.6, 0.34, 0.0, 18.0],
          [-0.6, 1.24, -0.18, -0.34, 1.44, 0.18, 2.0, 0.0], [0.34, 1.24, -0.18, 0.6, 1.44, 0.18, 2.0, 0.0],
          [-0.08, 1.42, -0.22, 0.08, 1.72, -0.06, 2.0, 0.0]]),
    k("雪怪", 34, 2.3, 6, 1.3, 1.4, 3, 35.0, 4, 0,
        [[251, 248, 242, 0], [106, 184, 230, 0], [182, 226, 248, 0], [38, 37, 48, 2]], 0,
        &[[-0.3, 0.0, -0.18, -0.06, 0.6, 0.18, 0.0, 1.0], [0.06, 0.0, -0.18, 0.3, 0.6, 0.18, 0.0, 1.0],
          [-0.6, 0.32, -0.14, -0.36, 1.36, 0.16, 0.0, 1.0], [0.36, 0.32, -0.14, 0.6, 1.36, 0.16, 0.0, 1.0],
          [-0.36, 0.55, -0.26, 0.36, 1.4, 0.26, 0.0, 0.0], [-0.2, 1.32, -0.12, 0.2, 1.68, 0.26, 0.0, 0.0],
          [-0.15, 1.36, 0.26, 0.15, 1.6, 0.3, 1.0, 16.0], [-0.32, 1.52, 0.0, -0.2, 1.8, 0.1, 2.0, 0.0],
          [0.2, 1.52, 0.0, 0.32, 1.8, 0.1, 2.0, 0.0], [-0.16, 1.37, 0.3, -0.1, 1.42, 0.33, 2.0, 0.0],
          [0.1, 1.37, 0.3, 0.16, 1.42, 0.33, 2.0, 0.0]]),
    kb(items::BOSS_N[0], 260, 2.4, 5, 2.3, 1.8, 4, 0,
        [[108, 192, 112, 0], [63, 148, 84, 0], [242, 201, 76, 0], [38, 37, 48, 2]], 0,
        Boss { sk: 1, sd: 5, ad: 0, an: 0, fx: 0x7bd36a, xp: 300 },
        &[[-0.45, 0.0, -0.45, 0.45, 0.86, 0.45, 0.0, 20.0],
          [-0.3, 0.86, -0.28, 0.3, 1.02, 0.28, 0.0, 4.0],
          [-0.24, 1.02, -0.22, 0.24, 1.12, 0.22, 2.0, 4.0],
          [-0.24, 1.12, -0.04, -0.16, 1.3, 0.04, 2.0, 4.0],
          [0.16, 1.12, -0.04, 0.24, 1.3, 0.04, 2.0, 4.0],
          [-0.04, 1.12, -0.22, 0.04, 1.3, -0.14, 2.0, 4.0],
          [-0.04, 1.12, 0.14, 0.04, 1.36, 0.22, 2.0, 4.0],
          [-0.2, 0.18, 0.45, 0.2, 0.28, 0.47, 1.0, 4.0],
          [-0.48, 0.1, 0.1, -0.45, 0.34, 0.22, 1.0, 4.0],
          [0.45, 0.16, -0.24, 0.48, 0.42, -0.1, 1.0, 4.0]]),
    kb(items::BOSS_N[1], 360, 1.8, 7, 2.0, 2.4, 5, 1,
        [[156, 102, 52, 0], [63, 148, 84, 0], [110, 68, 38, 0], [38, 37, 48, 2]], 0,
        Boss { sk: 2, sd: 0, ad: 0, an: 0, fx: 0x9ac04a, xp: 400 },
        &[[-0.34, 0.0, -0.2, -0.08, 0.48, 0.2, 2.0, 1.0],
          [0.08, 0.0, -0.2, 0.34, 0.48, 0.2, 2.0, 1.0],
          [-0.56, 0.56, -0.1, -0.32, 1.2, 0.1, 0.0, 1.0],
          [0.32, 0.56, -0.1, 0.56, 1.2, 0.1, 0.0, 1.0],
          [-0.3, 0.44, -0.24, 0.3, 1.32, 0.24, 0.0, 16.0],
          [-0.52, 1.3, -0.44, 0.52, 1.62, 0.44, 1.0, 0.0],
          [-0.36, 1.62, -0.3, 0.36, 1.74, 0.3, 1.0, 0.0],
          [-0.48, 1.6, -0.06, -0.38, 1.92, 0.06, 2.0, 0.0],
          [-0.62, 1.8, -0.06, -0.48, 1.9, 0.06, 2.0, 0.0],
          [0.38, 1.6, -0.06, 0.48, 1.92, 0.06, 2.0, 0.0],
          [0.48, 1.8, -0.06, 0.62, 1.9, 0.06, 2.0, 0.0]]),
    kb(items::BOSS_N[2], 320, 2.7, 6, 1.7, 2.0, 5, 2,
        [[246, 207, 78, 0], [62, 100, 176, 0], [246, 239, 224, 0], [38, 37, 48, 2]], 0,
        Boss { sk: 3, sd: 0, ad: 4, an: 5, fx: 0xf0c060, xp: 400 },
        &[[-0.3, 0.14, -0.22, 0.3, 0.86, 0.22, 2.0, 4.0],
          [-0.26, 0.84, -0.16, 0.26, 1.36, 0.16, 2.0, 4.0],
          [-0.3, 1.26, -0.18, 0.3, 1.38, 0.18, 0.0, 4.0],
          [-0.16, 1.38, -0.12, 0.16, 1.68, 0.18, 2.0, 20.0],
          [-0.24, 1.64, -0.2, 0.24, 1.84, 0.16, 0.0, 4.0],
          [-0.26, 1.3, -0.16, -0.16, 1.68, 0.12, 1.0, 4.0],
          [0.16, 1.3, -0.16, 0.26, 1.68, 0.12, 1.0, 4.0],
          [-0.42, 0.98, -0.06, -0.28, 1.34, 0.18, 2.0, 4.0],
          [0.28, 0.98, -0.06, 0.42, 1.34, 0.18, 2.0, 4.0],
          [0.42, 0.2, 0.1, 0.48, 1.8, 0.16, 0.0, 4.0],
          [0.38, 1.8, 0.08, 0.52, 1.94, 0.2, 1.0, 4.0],
          [-0.04, 1.72, 0.16, 0.04, 1.84, 0.22, 1.0, 4.0]]),
    kb(items::BOSS_N[3], 460, 2.0, 9, 2.4, 2.2, 6, 3,
        [[80, 52, 48, 0], [64, 42, 40, 0], [255, 96, 28, 1], [255, 225, 74, 0]], 10,
        Boss { sk: 3, sd: 0, ad: 6, an: 3, fx: 0xff7a2a, xp: 500 },
        &[[-0.42, 0.0, 0.22, -0.22, 0.55, 0.42, 0.0, 1.0],
          [0.22, 0.0, 0.22, 0.42, 0.55, 0.42, 0.0, 1.0],
          [-0.42, 0.0, -0.5, -0.22, 0.55, -0.3, 0.0, 1.0],
          [0.22, 0.0, -0.5, 0.42, 0.55, -0.3, 0.0, 1.0],
          [-0.44, 0.5, -0.56, 0.44, 1.15, 0.48, 0.0, 0.0],
          [-0.26, 0.62, 0.44, 0.26, 1.08, 0.78, 0.0, 18.0],
          [-0.32, 1.0, 0.5, -0.22, 1.34, 0.6, 2.0, 0.0],
          [0.22, 1.0, 0.5, 0.32, 1.34, 0.6, 2.0, 0.0],
          [-0.1, 1.15, -0.4, 0.1, 1.38, 0.3, 2.0, 0.0],
          [-0.08, 0.7, -0.82, 0.08, 0.86, -0.56, 0.0, 8.0],
          [-0.18, 0.64, 0.78, 0.18, 0.76, 0.82, 2.0, 0.0]]),
    kb(items::BOSS_N[4], 520, 2.1, 9, 2.2, 2.6, 6, 4,
        [[166, 214, 242, 0], [230, 242, 250, 0], [182, 226, 248, 1], [38, 37, 48, 2]], 0,
        Boss { sk: 1, sd: 7, ad: 0, an: 0, fx: 0xcfeaff, xp: 600 },
        &[[-0.3, 0.0, -0.16, -0.06, 0.62, 0.16, 0.0, 1.0],
          [0.06, 0.0, -0.16, 0.3, 0.62, 0.16, 0.0, 1.0],
          [-0.56, 0.56, -0.14, -0.34, 1.36, 0.14, 0.0, 1.0],
          [0.34, 0.56, -0.14, 0.56, 1.36, 0.14, 0.0, 1.0],
          [-0.36, 0.6, -0.22, 0.36, 1.42, 0.22, 0.0, 0.0],
          [-0.2, 1.42, -0.18, 0.2, 1.78, 0.2, 0.0, 18.0],
          [-0.18, 1.2, 0.2, 0.18, 1.52, 0.28, 1.0, 0.0],
          [-0.5, 1.38, -0.1, -0.38, 1.72, 0.08, 2.0, 0.0],
          [0.38, 1.38, -0.1, 0.5, 1.72, 0.08, 2.0, 0.0],
          [-0.12, 1.78, -0.06, 0.12, 1.92, 0.08, 2.0, 0.0]]),
];

#[derive(Clone, Debug, bevy::prelude::Component)]
pub struct Mob {
    pub id: u32,
    pub k: usize,
    /// 腳底中心
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vy: f32,
    /// 被打飛的速度
    pub kx: f32,
    pub kz: f32,
    pub hp: i32,
    pub gr: bool,
    /// 剛被打(變紅)
    pub ht: f32,
    /// 攻擊冷卻
    pub ck: f32,
    /// 跳的冷卻
    pub jc: f32,
    /// 曬太陽多久了
    pub bn: f32,
    /// 泡岩漿多久了
    pub lv: f32,
    /// 走了多遠(動畫用)
    pub ws: f32,
    /// 這一小步有沒有在走
    pub moving: bool,
    /// 滿血(Boss 照來的人數加)
    pub mx: i32,
    /// Boss:幾秒後出招、砸地中(2 跳起來 · 1 在空中)、發怒了沒(剩一半血:快 1.3 倍、出招快)
    pub sc: f32,
    pub sl: u8,
    pub rg: bool,
}

impl Mob {
    pub fn kind(&self) -> &'static Kind {
        &KINDS[self.k]
    }
    pub fn new(id: u32, k: usize, x: f32, y: f32, z: f32) -> Mob {
        let hp = KINDS[k].hp;
        Mob { id, k, x, y, z, vy: 0.0, kx: 0.0, kz: 0.0, hp, gr: false, ht: 0.0, ck: 0.0, jc: 0.0, bn: 0.0, lv: 0.5, ws: 0.0, moving: false, mx: hp, sc: 4.0, sl: 0, rg: false }
    }
}

#[derive(Clone, Debug, bevy::prelude::Component)]
pub struct Arrow {
    /// 0 = 還沒變成實體
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub life: f32,
    pub d: i32,
    /// 骷髏射的(穿過怪物、打你)
    pub mob: bool,
    /// 0 箭 · 1 火球 · 2 流星(火球不會掉、碰到東西就爆開)
    pub k: u8,
    /// 爆炸範圍
    pub br: f32,
    /// 貫穿箭:已經打過的怪物(不會停)
    pub pc: Option<Vec<u32>>,
}

impl Arrow {
    pub fn new(p: [f32; 3], v: [f32; 3], life: f32, d: i32) -> Arrow {
        Arrow { id: 0, x: p[0], y: p[1], z: p[2], vx: v[0], vy: v[1], vz: v[2], life, d, mob: false, k: 0, br: 0.0, pc: None }
    }
}

/// 一小團粒子(顏色 0xRRGGBB);glyph:飄得慢、留得久的(網頁版畫成符號)
#[derive(Clone, Debug, PartialEq)]
pub struct Puff {
    pub p: [f32; 3],
    pub col: u32,
    pub n: u32,
    pub spread: f32,
    pub up: f32,
    pub glyph: bool,
}

impl Puff {
    pub fn new(p: [f32; 3], col: u32, n: u32, spread: f32, up: f32) -> Puff {
        Puff { p, col, n, spread, up, glyph: false }
    }
    pub fn glyph(p: [f32; 3], col: u32, n: u32, spread: f32, up: f32) -> Puff {
        Puff { p, col, n, spread, up, glyph: true }
    }
}

/// 玩家的血量
#[derive(Clone, Debug)]
#[derive(bevy::prelude::Resource)]
pub struct Health {
    pub hp: i32,
    /// 剛被打(畫面變紅)
    pub hurt_t: f32,
    pub regen_t: f32,
    /// 畫面晃
    pub shake_t: f32,
    pub dead: bool,
    lava_t: f32,
    /// 血量上限(20 + 職業給的)
    pub max: i32,
    /// 盾牆還剩幾秒(完全不受傷)
    pub wall: f32,
    /// 光盾還剩幾秒、還能擋幾點
    pub ward: f32,
    pub wd: i32,
    /// 受傷減少的比例(守護者「厚皮」)
    pub dr: f32,
    /// 裝備的防禦(%)
    pub def: f32,
    /// 會被打倒時留 1 點血(守護者「不倒」),和它的冷卻
    pub ud: bool,
    pub ud_cd: f32,
    /// 這一步被「不倒」救了(main 顯示通知後清掉)
    pub saved: bool,
    /// 盾牆、光盾擋下來了:要冒的粒子顏色(main 拿去畫)
    pub guard: Option<u32>,
}

impl Default for Health {
    fn default() -> Self {
        Health {
            hp: HP_MAX,
            hurt_t: 0.0,
            regen_t: 0.0,
            shake_t: 0.0,
            dead: false,
            lava_t: 0.0,
            max: HP_MAX,
            wall: 0.0,
            ward: 0.0,
            wd: 0,
            dr: 0.0,
            def: 0.0,
            ud: false,
            ud_cd: 0.0,
            saved: false,
            guard: None,
        }
    }
}

impl Health {
    pub fn with_hp(hp: i32, max: i32) -> Health {
        let max = max.max(1);
        Health { hp: hp.clamp(1, max), max, ..Default::default() }
    }
    /// 職業改了血量上限:多出來的心是空的,少了就把多的血拿掉
    pub fn set_max(&mut self, max: i32) {
        self.max = max.max(1);
        self.hp = self.hp.min(self.max);
    }
    /// 受傷。from:從哪裡被打(被往反方向打飛),None 不會飛。
    /// 照網頁版 hurtPlayer:盾牆擋全部 → 厚皮減少 → 光盾先吸 → 扣血 → 不倒
    pub fn hurt(&mut self, n: i32, from: Option<(f32, f32)>, me: &mut Player, creative: bool) {
        if creative || self.dead || n <= 0 {
            return;
        }
        if self.wall > 0.0 {
            self.guard = Some(0x9cc8ff);
            return;
        }
        let mut n = n;
        if self.dr > 0.0 {
            n = ((n as f32 * (1.0 - self.dr)).round() as i32).max(1);
        }
        if self.def > 0.0 {
            n = ((n as f32 * (1.0 - self.def / 100.0)).round() as i32).max(1);
        }
        if self.ward > 0.0 && self.wd > 0 {
            let a = n.min(self.wd);
            self.wd -= a;
            n -= a;
            if self.wd <= 0 {
                self.ward = 0.0;
            }
            self.guard = Some(0xfff3a0);
            if n <= 0 {
                return;
            }
        }
        self.hp -= n;
        self.hurt_t = 0.35;
        self.regen_t = 0.0;
        self.shake_t = 0.3;
        if let Some((fx, fz)) = from {
            let (dx, dz) = (me.pos[0] - fx, me.pos[2] - fz);
            let l = dx.hypot(dz).max(1e-6);
            me.vx += dx / l * 4.5;
            me.vz += dz / l * 4.5;
            if !me.flying {
                me.g = me.g.max(4.5);
                me.on_ground = false;
            }
        }
        if self.hp <= 0 && self.ud && self.ud_cd <= 0.0 {
            self.hp = 1;
            self.ud_cd = 120.0;
            self.saved = true;
        }
        if self.hp <= 0 {
            self.hp = 0;
            self.dead = true;
        }
    }
    /// 計時:變紅、晃動慢慢退,沒被打時每 4 秒回 1 點;盾牆、光盾倒數
    pub fn tick(&mut self, h: f32, creative: bool) {
        self.hurt_t = (self.hurt_t - h).max(0.0);
        self.shake_t = (self.shake_t - h).max(0.0);
        self.wall = (self.wall - h).max(0.0);
        self.ud_cd = (self.ud_cd - h).max(0.0);
        if self.ward > 0.0 {
            self.ward = (self.ward - h).max(0.0);
            if self.ward == 0.0 {
                self.wd = 0;
            }
        }
        if !self.dead && self.hp < self.max {
            self.regen_t += h;
            if self.regen_t > 4.0 {
                self.regen_t = 0.0;
                self.hp = (self.hp + 1).min(self.max);
            }
        }
        if creative {
            self.hp = self.max;
        }
    }
    /// 泡在岩漿裡:馬上扣 2,之後每半秒再扣 2
    pub fn lava(&mut self, w: &World, me: &mut Player, h: f32, creative: bool) {
        let [x, y, z] = me.pos;
        let c = |v: f32| v.floor() as i32;
        let in_lava = w.get(c(x), c(y + 0.4), c(z)) == LAVA || w.get(c(x), c(y + 1.2), c(z)) == LAVA;
        if !in_lava || self.dead {
            self.lava_t = 0.0;
            return;
        }
        self.lava_t -= h;
        if self.lava_t > 0.0 {
            return;
        }
        self.lava_t = 0.5;
        self.hurt(2, None, me, creative);
    }
    /// 重生:血滿,上限和派系的效果留著
    pub fn respawn(&mut self) {
        *self = Health { hp: self.max, max: self.max, dr: self.dr, ud: self.ud, ..Default::default() };
    }
}

/// 周圍的狀況(這一幀)
pub struct Env<'a> {
    pub world: &'a World,
    /// 白天的程度 0–1 和太陽高度(跟天空一樣算)
    pub dayf: f32,
    pub sun_el: f32,
    /// 太陽的方向(單位向量)
    pub sun: [f32; 3],
    /// 火把光 0–14
    pub torch: &'a dyn Fn(i32, i32, i32) -> u8,
    /// 哪個區域 0–4
    pub region: &'a dyn Fn(i32, i32) -> u8,
    /// 飛行中(創造模式做好之前先當成創造模式:不會受傷、怪物不理你)
    pub creative: bool,
    /// 怪物不會在這裡出生(小龍身邊)
    pub no_spawn: &'a dyn Fn(f32, f32, f32) -> bool,
    /// 連線時一起玩的人(腳的位置;倒下的、創造模式的不算):怪物也會追他們、打他們
    pub others: &'a [[f32; 3]],
}

/// 這一步發生的事:要給背包的暗核、掉在地上的東西、打倒幾隻
#[derive(Default, Debug)]
pub struct Out {
    pub core: i32,
    pub drops: Vec<(Id, [f32; 3])>,
    /// 掉一件裝備的位置(地區的套裝,main 看地區、擲稀有度)
    pub gear: Vec<[f32; 3]>,
    pub killed: Vec<usize>,
    /// 爆炸:位置和範圍(main 拿去炸方塊)
    pub booms: Vec<([f32; 3], f32)>,
    /// 技能的光圈:名字和位置(畫面用)
    pub rings: Vec<(&'static str, [f32; 3])>,
    pub puffs: Vec<Puff>,
    /// 打倒的 Boss:哪一種、在哪(main 給裝備和素材)
    pub boss_down: Vec<(usize, [f32; 3])>,
    /// 大通知(Boss 發怒了……)
    pub say: Vec<String>,
    /// 一起玩的人被打到:第幾個(Env.others 的順序)、幾點、從哪裡打來
    pub hit_others: Vec<(usize, i32, f32, f32)>,
}

/// 召喚出來的動物(順序:狗、狐狸、小龍)。半徑、身高、飛多高照網頁版 PETS
pub static ALLY_KINDS: [Kind; 3] = [
    k("狗", 1, 4.4, 5, 1.0, 1.0, 0, 0.0, -1, 0,
        [[196, 150, 96, 0], [132, 94, 58, 0], [236, 228, 214, 0], [40, 30, 26, 2]], 0,
        &[[-0.17, 0.3, -0.32, 0.17, 0.6, 0.3, 0.0, 0.0], [-0.15, 0.46, 0.26, 0.15, 0.76, 0.52, 0.0, 18.0],
          [-0.08, 0.48, 0.52, 0.08, 0.6, 0.64, 2.0, 2.0], [-0.16, 0.7, 0.3, -0.08, 0.84, 0.38, 1.0, 2.0],
          [0.08, 0.7, 0.3, 0.16, 0.84, 0.38, 1.0, 2.0], [-0.15, 0.0, 0.16, -0.06, 0.32, 0.25, 0.0, 1.0],
          [0.06, 0.0, 0.16, 0.15, 0.32, 0.25, 0.0, 33.0], [-0.15, 0.0, -0.28, -0.06, 0.32, -0.19, 0.0, 33.0],
          [0.06, 0.0, -0.28, 0.15, 0.32, -0.19, 0.0, 1.0], [-0.03, 0.5, -0.48, 0.03, 0.58, -0.3, 1.0, 8.0]]),
    k("狐狸", 1, 4.8, 3, 1.0, 1.0, 0, 0.0, -1, 0,
        [[226, 112, 42, 0], [246, 238, 226, 0], [46, 34, 30, 0], [182, 82, 32, 2]], 6,
        &[[-0.13, 0.26, -0.3, 0.13, 0.5, 0.26, 0.0, 0.0], [-0.13, 0.38, 0.22, 0.13, 0.62, 0.44, 0.0, 18.0],
          [-0.06, 0.4, 0.44, 0.06, 0.5, 0.56, 1.0, 2.0], [-0.13, 0.62, 0.28, -0.06, 0.74, 0.34, 0.0, 2.0],
          [0.06, 0.62, 0.28, 0.13, 0.74, 0.34, 0.0, 2.0], [-0.11, 0.0, 0.14, -0.05, 0.27, 0.2, 2.0, 1.0],
          [0.05, 0.0, 0.14, 0.11, 0.27, 0.2, 2.0, 33.0], [-0.11, 0.0, -0.26, -0.05, 0.27, -0.2, 2.0, 33.0],
          [0.05, 0.0, -0.26, 0.11, 0.27, -0.2, 2.0, 1.0], [-0.07, 0.34, -0.64, 0.07, 0.48, -0.28, 0.0, 8.0]]),
    k("小龍", 1, 5.0, 8, 1.0, 1.0, 0, 0.0, -1, 0,
        [[122, 72, 192, 0], [92, 202, 192, 0], [242, 232, 202, 0], [255, 122, 242, 1]], 5,
        &[[-0.18, 0.3, -0.4, 0.18, 0.6, 0.3, 0.0, 0.0], [-0.14, 0.44, 0.26, 0.14, 0.68, 0.54, 0.0, 18.0],
          [-0.09, 0.44, 0.54, 0.09, 0.56, 0.66, 1.0, 2.0], [-0.12, 0.68, 0.3, -0.07, 0.8, 0.36, 2.0, 2.0],
          [0.07, 0.68, 0.3, 0.12, 0.8, 0.36, 2.0, 2.0], [-0.62, 0.56, -0.2, -0.18, 0.6, 0.2, 3.0, 4.0],
          [0.18, 0.56, -0.2, 0.62, 0.6, 0.2, 3.0, 4.0], [-0.05, 0.36, -0.8, 0.05, 0.46, -0.4, 0.0, 8.0],
          [-0.15, 0.0, -0.3, -0.07, 0.32, -0.2, 0.0, 1.0], [0.07, 0.0, -0.3, 0.15, 0.32, -0.2, 0.0, 33.0]]),
];
/// 身體半徑、高、飛多高(0 = 走路)
pub const ALLY_R: [f32; 3] = [0.2, 0.15, 0.2];
pub const ALLY_H: [f32; 3] = [0.85, 0.75, 0.8];
pub const ALLY_FLY: [f32; 3] = [0.0, 0.0, 1.9];

#[derive(Clone, Debug, bevy::prelude::Component)]
pub struct Ally {
    pub id: u32,
    /// 哪一招叫出來的(同一招再叫,舊的就走了)
    pub sk: usize,
    /// ALLY_KINDS 的第幾種
    pub k: usize,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vy: f32,
    pub yaw: f32,
    /// 還能留幾秒
    pub life: f32,
    cd: f32,
    think: f32,
    foe: Option<u32>,
    /// 攻擊、小龍火球的倍數;長老(火球吐得快)
    dm: f32,
    fm: f32,
    el: bool,
    row: usize,
    go: bool,
    gr: bool,
    pub ws: f32,
    pub moving: bool,
}

#[derive(Default)]
#[derive(bevy::prelude::Resource)]
pub struct Mobs {
    /// 這一幀新生的、打倒的(還沒變成實體 / 還沒拿掉);sync 系統處理
    pub born: Vec<Mob>,
    pub gone: Vec<u32>,
    pub born_arrows: Vec<Arrow>,
    pub gone_arrows: Vec<u32>,
    /// 全部清掉(sync 時拿掉所有的怪物和箭)
    pub wipe: bool,
    pub aseq: u32,
    /// 召喚的動物:跟怪物一樣,新叫的、走掉的;wipe_allies 全部拿掉
    pub born_allies: Vec<Ally>,
    pub gone_allies: Vec<u32>,
    pub wipe_allies: bool,
    /// 連線時當客人:怪物是房主的(位置房主傳來),這裡不動牠們、不生新的,打到了記在 hits 給房主算
    pub remote: bool,
    pub hits: Vec<(u32, i32)>,
    seq: u32,
    spawn_t: f32,
    rng: u32,
}

/// 整格的實心方塊(怪物和箭用整格算,跟網頁版 solidAt 一樣)
pub fn solid_at(w: &World, x: f32, y: f32, z: f32) -> bool {
    solid(w.get(x.floor() as i32, y.floor() as i32, z.floor() as i32))
}

pub fn body_hits(w: &World, x: f32, y: f32, z: f32, r: f32, ht: f32) -> bool {
    for cy in y.floor() as i32..=(y + ht).floor() as i32 {
        for cz in (z - r).floor() as i32..=(z + r).floor() as i32 {
            for cx in (x - r).floor() as i32..=(x + r).floor() as i32 {
                if solid(w.get(cx, cy, cz)) {
                    return true;
                }
            }
        }
    }
    false
}

/// 一軸一軸走,撞牆就停(也停住被打飛);往下撞到就站上去
fn body_move(w: &World, m: &mut Mob, dx: f32, dy: f32, dz: f32) {
    let (r, ht) = (0.3, 1.6);
    m.x += dx;
    if body_hits(w, m.x, m.y, m.z, r, ht) {
        m.x -= dx;
        m.kx = 0.0;
    }
    m.z += dz;
    if body_hits(w, m.x, m.y, m.z, r, ht) {
        m.z -= dz;
        m.kz = 0.0;
    }
    m.y += dy;
    if body_hits(w, m.x, m.y, m.z, r, ht) {
        m.y -= dy;
        if dy < 0.0 {
            m.gr = true;
            let (y0, fy) = (m.y, m.y.floor());
            if y0 - fy < 0.1 {
                m.y = fy;
                if body_hits(w, m.x, m.y, m.z, r, ht) {
                    m.y = y0;
                }
            }
        }
        m.vy = 0.0;
    } else {
        m.gr = false;
    }
}

fn knock(m: &mut Mob, fx: f32, fz: f32, sp: f32, up: f32) {
    let (dx, dz) = (m.x - fx, m.z - fz);
    let l = dx.hypot(dz);
    let l = if l == 0.0 { 1.0 } else { l };
    m.kx = dx / l * sp;
    m.kz = dz / l * sp;
    m.vy = m.vy.max(up);
    m.gr = false;
}

fn knock_slow(m: &mut Mob, h: f32) {
    if m.kx == 0.0 && m.kz == 0.0 {
        return;
    }
    let f = (-h * if m.gr { 10.0 } else { 1.2 }).exp();
    m.kx *= f;
    m.kz *= f;
    if m.kx * m.kx + m.kz * m.kz < 0.01 {
        m.kx = 0.0;
        m.kz = 0.0;
    }
}

/// 召喚的動物走一小步:轉向、撞牆就跳(會飛的往上),會飛的保持在地上 fly 格高
fn ally_move(w: &World, a: &mut Ally, dx: f32, dz: f32, h: f32) {
    let (r, ht, fly) = (ALLY_R[a.k], ALLY_H[a.k], ALLY_FLY[a.k]);
    let (px, pz) = (a.x, a.z);
    if dx != 0.0 || dz != 0.0 {
        let want = dx.atan2(dz);
        let mut d = want - a.yaw;
        while d > std::f32::consts::PI {
            d -= std::f32::consts::TAU;
        }
        while d < -std::f32::consts::PI {
            d += std::f32::consts::TAU;
        }
        a.yaw += d.clamp(-h * 9.0, h * 9.0);
    }
    a.x += dx;
    if body_hits(w, a.x, a.y, a.z, r, ht) {
        a.x -= dx;
    }
    a.z += dz;
    if body_hits(w, a.x, a.y, a.z, r, ht) {
        a.z -= dz;
    }
    let blocked = (a.x - px).abs() + (a.z - pz).abs() < dx.abs() + dz.abs() - 1e-4;
    if fly > 0.0 {
        let mut gy = a.y.floor();
        let mut n = 0;
        while gy > 0.0 && n < 16 && !solid_at(w, a.x, gy - 0.5, a.z) {
            gy -= 1.0;
            n += 1;
        }
        let goal = gy + fly + (a.ws * 0.35).sin() * 0.12 + if blocked { 1.5 } else { 0.0 };
        a.vy = ((goal - a.y) * 3.0).clamp(-2.5, 4.0);
    } else {
        a.vy = physics::fall_v(a.vy, h);
        if is_liquid(w.get(a.x.floor() as i32, (a.y + 0.3).floor() as i32, a.z.floor() as i32)) {
            a.vy = a.vy.max(2.0);
        }
        if blocked && a.gr {
            a.vy = 6.8;
        }
    }
    let dy = a.vy * h;
    a.y += dy;
    if body_hits(w, a.x, a.y, a.z, r, ht) {
        a.y -= dy;
        if dy < 0.0 {
            a.gr = true;
            let (y0, fy) = (a.y, a.y.floor());
            if y0 - fy < 0.1 {
                a.y = fy;
                if body_hits(w, a.x, a.y, a.z, r, ht) {
                    a.y = y0;
                }
            }
        }
        a.vy = 0.0;
    } else {
        a.gr = false;
    }
    let moved = (a.x - px).hypot(a.z - pz);
    a.ws += h * if fly > 0.0 { 9.0 } else { 1.2 } + moved * 4.5 / h.max(0.016) * h;
    a.moving = moved > 1e-4;
}

/// 頭上有三格以上的土或石頭(挖出來的地道;房子的屋頂、樹葉不算,所以白天家裡安全)
pub fn underground(w: &World, x: i32, y: i32, z: i32) -> bool {
    let mut n = 0;
    let mut k = y + 2;
    while k < CH && n < 3 {
        if matches!(w.get(x, k, z), GRASS | DIRT | STONE | SAND | COAL | IRON | DIAMOND | SNOWB | BASALT | MAGMA) {
            n += 1;
        }
        k += 1;
    }
    n >= 3
}

/// 從這點往太陽看,有沒有不透光的方塊擋住
pub fn shadowed(w: &World, p: [f32; 3], d: [f32; 3]) -> bool {
    let mut c = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
    let mut st = [0i32; 3];
    let mut t_d = [f32::INFINITY; 3];
    let mut t_m = [f32::INFINITY; 3];
    for a in 0..3 {
        if d[a] != 0.0 {
            st[a] = if d[a] > 0.0 { 1 } else { -1 };
            t_d[a] = (1.0 / d[a]).abs();
            t_m[a] = ((c[a] as f32 + if d[a] > 0.0 { 1.0 } else { 0.0 }) - p[a]) / d[a];
        }
    }
    for _ in 0..96 {
        let a = if t_m[0] < t_m[1] { if t_m[0] < t_m[2] { 0 } else { 2 } } else if t_m[1] < t_m[2] { 1 } else { 2 };
        t_m[a] += t_d[a];
        c[a] += st[a];
        if c[1] >= CH {
            return false;
        }
        if c[1] < 0 {
            return true;
        }
        let b = w.get(c[0], c[1], c[2]);
        if b != AIR && b != GLASS && b != WATER && b != TALL && b < CROP0 && !(EGG..=EGG3).contains(&b) {
            return true;
        }
    }
    false
}

/// 兩點之間有沒有實心方塊(每 1/4 格看一次)
pub fn line_blocked(w: &World, a: [f32; 3], b: [f32; 3]) -> bool {
    let d = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
    let n = (d * 4.0).ceil() as i32;
    (1..n).any(|i| {
        let t = i as f32 / n as f32;
        solid_at(w, a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t)
    })
}

impl Mobs {
    pub fn new(seed: u32) -> Mobs {
        Mobs { rng: seed.max(1), spawn_t: 2.5, ..Default::default() }
    }
    fn rnd(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }
    /// 全部清掉(怪物、箭在 sync 時拿掉,召喚的動物馬上)
    pub fn clear(&mut self) {
        self.clear_mobs();
        self.wipe_allies = true;
        self.born_allies.clear();
        self.gone_allies.clear();
    }
    /// 怪物和箭全部清掉(召喚的動物留著)
    pub fn clear_mobs(&mut self) {
        self.wipe = true;
        self.born.clear();
        self.gone.clear();
        self.born_arrows.clear();
        self.gone_arrows.clear();
    }
    /// 現在全部的怪物(只看不改):實體的(去掉這一幀打倒的)加上剛生的
    pub fn all<'a>(&'a self, q: impl IntoIterator<Item = &'a Mob>) -> impl Iterator<Item = &'a Mob> {
        q.into_iter().filter(|m| !self.wipe && !self.gone.contains(&m.id)).chain(self.born.iter())
    }
    pub fn all_arrows<'a>(&'a self, q: impl IntoIterator<Item = &'a Arrow>) -> impl Iterator<Item = &'a Arrow> {
        q.into_iter().filter(|a| !self.wipe && !self.gone_arrows.contains(&a.id)).chain(self.born_arrows.iter())
    }
    /// 區域 r 的 Boss 是第幾種
    pub fn boss_kind(r: usize) -> usize {
        KINDS.iter().position(|k| k.boss.is_some() && k.reg == r as i8).unwrap()
    }
}

/// 一隻怪物或一支箭:已經是實體的(借來改)或這一幀剛生的(還不是實體)
pub enum Held<'a, T> {
    Live(&'a mut T),
    New(T),
}
impl<T> std::ops::Deref for Held<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        match self {
            Held::Live(t) => t,
            Held::New(t) => t,
        }
    }
}
impl<T> std::ops::DerefMut for Held<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        match self {
            Held::Live(t) => t,
            Held::New(t) => t,
        }
    }
}

/// 怪物的規則一次要看全部:把實體上的 Mob、Arrow 借成一排(照 id 排),加上還沒變成實體的。
/// 打倒的記進 gone、新生的放回 born,由 sync 系統去生、去拿掉實體
pub struct Herd<'a> {
    st: &'a mut Mobs,
    pub list: Vec<Held<'a, Mob>>,
    pub arrows: Vec<Held<'a, Arrow>>,
    pub allies: Vec<Held<'a, Ally>>,
}

impl Drop for Herd<'_> {
    fn drop(&mut self) {
        for m in self.list.drain(..) {
            if let Held::New(m) = m {
                self.st.born.push(m);
            }
        }
        for a in self.arrows.drain(..) {
            if let Held::New(a) = a {
                self.st.born_arrows.push(a);
            }
        }
        for a in self.allies.drain(..) {
            if let Held::New(a) = a {
                self.st.born_allies.push(a);
            }
        }
    }
}

impl std::ops::Deref for Herd<'_> {
    type Target = Mobs;
    fn deref(&self) -> &Mobs {
        self.st
    }
}
impl std::ops::DerefMut for Herd<'_> {
    fn deref_mut(&mut self) -> &mut Mobs {
        self.st
    }
}

/// 從 Game 借:herd(&mut g.mobs, &mut g.mob_q, &mut g.arrow_q, &mut g.ally_q)
pub fn herd<'a>(
    st: &'a mut Mobs,
    mq: &'a mut bevy::prelude::Query<'_, '_, &'static mut Mob>,
    aq: &'a mut bevy::prelude::Query<'_, '_, &'static mut Arrow>,
    lq: &'a mut bevy::prelude::Query<'_, '_, &'static mut Ally>,
) -> Herd<'a> {
    Herd::new(st, mq.iter_mut().map(|m| m.into_inner()), aq.iter_mut().map(|a| a.into_inner()), lq.iter_mut().map(|a| a.into_inner()))
}

impl<'a> Herd<'a> {
    pub fn new(
        st: &'a mut Mobs,
        mobs: impl IntoIterator<Item = &'a mut Mob>,
        arrows: impl IntoIterator<Item = &'a mut Arrow>,
        allies: impl IntoIterator<Item = &'a mut Ally>,
    ) -> Herd<'a> {
        let wipe = st.wipe;
        let mut list: Vec<Held<'a, Mob>> = mobs.into_iter().filter(|m| !wipe && !st.gone.contains(&m.id)).map(Held::Live).collect();
        list.extend(st.born.drain(..).map(Held::New));
        list.sort_by_key(|m| m.id);
        let mut arrows: Vec<Held<'a, Arrow>> = arrows.into_iter().filter(|a| !wipe && !st.gone_arrows.contains(&a.id)).map(Held::Live).collect();
        arrows.sort_by_key(|a| a.id);
        arrows.extend(st.born_arrows.drain(..).map(Held::New));
        let wa = st.wipe_allies;
        let mut al: Vec<Held<'a, Ally>> = allies.into_iter().filter(|a| !wa && !st.gone_allies.contains(&a.id)).map(Held::Live).collect();
        al.sort_by_key(|a| a.id);
        al.extend(st.born_allies.drain(..).map(Held::New));
        Herd { st, list, arrows, allies: al }
    }
    /// 沒有實體的(測試用):全部都在 born 裡
    pub fn alone(st: &'a mut Mobs) -> Herd<'a> {
        Herd::new(st, std::iter::empty(), std::iter::empty(), std::iter::empty())
    }
    fn rnd(&mut self) -> f32 {
        self.st.rnd()
    }
    /// 拿掉第 i 隻(是實體的話記下來,sync 時拿掉)
    pub fn kill(&mut self, i: usize) -> Mob {
        match self.list.remove(i) {
            Held::Live(m) => {
                self.st.gone.push(m.id);
                m.clone()
            }
            Held::New(m) => m,
        }
    }
    /// 召喚的動物走了
    pub fn kill_ally(&mut self, i: usize) {
        if let Held::Live(a) = self.allies.remove(i) {
            self.st.gone_allies.push(a.id);
        }
    }
    pub fn kill_arrow(&mut self, i: usize) -> Arrow {
        match self.arrows.remove(i) {
            Held::Live(a) => {
                self.st.gone_arrows.push(a.id);
                a.clone()
            }
            Held::New(a) => a,
        }
    }
    /// 全部清掉
    pub fn clear(&mut self) {
        self.list.clear();
        self.arrows.clear();
        self.allies.clear();
        self.st.clear();
    }
    /// 放一隻(測試和示範用)
    pub fn add(&mut self, k: usize, p: [f32; 3]) -> usize {
        self.st.seq += 1;
        self.list.push(Held::New(Mob::new(self.st.seq, k, p[0], p[1], p[2])));
        self.list.len() - 1
    }

    /// 在暗處、離你 10–30 格的地方生一隻。晚上:地面上;under(白天晚上都會):地道裡,你上下 8 格內
    pub fn spawn(&mut self, env: &Env, me: [f32; 3], under: bool) -> bool {
        if self.list.len() >= MOB_MAX {
            return false;
        }
        let w = env.world;
        for _ in 0..if under { 16 } else { 8 } {
            let a = self.rnd() * 6.2832;
            let r = 10.0 + self.rnd() * 20.0;
            let x = (me[0] + a.cos() * r).floor() as i32;
            let z = (me[2] + a.sin() * r).floor() as i32;
            if !w.loaded(x, z) {
                continue;
            }
            let sol = |y: i32| solid(w.get(x, y, z));
            let mut y = -1;
            if under {
                let cy = me[1].floor() as i32;
                let mut k = (CH - 3).min(cy + 8);
                while k > 0.max(cy - 8) {
                    if sol(k) && !sol(k + 1) && !sol(k + 2) && (env.torch)(x, k + 1, z) <= 6 && underground(w, x, k + 1, z) {
                        y = k + 1;
                        break;
                    }
                    k -= 1;
                }
            } else {
                let mut k = CH - 3;
                while k > 0 {
                    if sol(k) && !sol(k + 1) && !sol(k + 2) {
                        y = k + 1;
                        break;
                    }
                    k -= 1;
                }
            }
            if y < 0 || (env.torch)(x, y, z) > 6 || is_liquid(w.get(x, y, z)) || shape(w.get(x, y - 1, z)) != 0 {
                continue;
            }
            if (env.no_spawn)(x as f32 + 0.5, y as f32, z as f32 + 0.5) {
                continue;
            }
            let reg = (env.region)(x, z) as i8;
            let wt = |kd: &Kind| if kd.reg < 0 || kd.reg == reg { kd.w } else { 0.0 };
            let total: f32 = KINDS.iter().map(wt).sum();
            let mut roll = self.rnd() * total;
            let mut k = 0;
            while k < KINDS.len() {
                roll -= wt(&KINDS[k]);
                if roll < 0.0 {
                    break;
                }
                k += 1;
            }
            if k == KINDS.len() {
                k = 0;
            }
            self.add(k, [x as f32 + 0.5, y as f32, z as f32 + 0.5]);
            return true;
        }
        false
    }

    /// 打怪物 i(被往 fx, fz 的反方向打飛)。打倒了就拿掉,回傳 true
    pub fn hurt(&mut self, i: usize, dmg: i32, fx: f32, fz: f32, out: &mut Out) -> bool {
        if self.st.remote {
            let m: &mut Mob = &mut self.list[i];
            m.ht = 0.25;
            self.st.hits.push((m.id, dmg));
            return false;
        }
        let extra = self.rnd() < 0.35;
        let drop = self.rnd() < 0.6;
        let gear_roll = self.rnd();
        let m: &mut Mob = &mut self.list[i];
        let kd = m.kind();
        m.hp -= dmg;
        m.ht = 0.25;
        if kd.boss.is_none() {
            knock(m, fx, fz, 4.0 / (kd.sx * kd.sx), 4.5 / kd.sx);
        }
        if m.hp > 0 {
            return false;
        }
        if kd.boss.is_some() {
            out.boss_down.push((m.k, [m.x, m.y, m.z]));
            out.killed.push(m.k);
            self.kill(i);
            return true;
        }
        out.core += kd.core + extra as i32;
        if kd.mat != 0 && drop {
            out.drops.push((kd.mat, [m.x, m.y + 0.5, m.z]));
        }
        // 偶爾掉一件地區的套裝(通常比做的好)
        if gear_roll < if kd.mat != 0 { 0.06 } else { 0.03 } {
            out.gear.push([m.x, m.y + 0.5, m.z]);
        }
        out.killed.push(m.k);
        self.kill(i);
        true
    }

    /// 準心附近、打得到的最近一隻
    pub fn under_aim(&self, me: [f32; 3], look: [f32; 3]) -> Option<usize> {
        under_aim(self.list.iter().map(|m| &**m), me, look)
    }

    /// 揮一下:打到準心附近的怪物就回傳 true(沒打到就去挖方塊)
    pub fn melee(&mut self, me: [f32; 3], look: [f32; 3], dmg: i32, out: &mut Out) -> bool {
        let Some(i) = self.under_aim(me, look) else { return false };
        self.hurt(i, dmg, me[0], me[2], out);
        true
    }

    /// 射一支箭(箭要先從背包拿掉),傷害 d(弓手、鷹眼算好的)
    pub fn shoot(&mut self, me: [f32; 3], look: [f32; 3], d: i32) {
        self.fly([me[0], me[1] + 1.4, me[2]], [look[0] * 24.0, look[1] * 24.0 + 2.0, look[2] * 24.0], d, 0, 0.0, false);
    }

    /// 放出一支你的箭或火球。k:0 箭、1 火球、2 流星;br 爆炸範圍;pierce 穿過一路上的怪
    pub fn fly(&mut self, p: [f32; 3], v: [f32; 3], d: i32, k: u8, br: f32, pierce: bool) {
        let mut a = Arrow::new(p, v, if k > 0 { 2.5 } else { 4.0 }, d);
        a.k = k;
        a.br = br;
        a.pc = pierce.then(Vec::new);
        self.arrows.push(Held::New(a));
    }

    /// 旋風斬:身邊 r 格內(上下 2.2 格)的都打
    pub fn whirl(&mut self, p: [f32; 3], d: i32, r: f32, out: &mut Out) {
        let mut i = self.list.len();
        while i > 0 {
            i -= 1;
            let m = &self.list[i];
            if (m.x - p[0]).hypot(m.z - p[2]) <= r && (m.y - p[1]).abs() <= 2.2 {
                self.hurt(i, d, p[0], p[2], out);
            }
        }
    }

    /// 衝鋒:從 (x0, z0) 衝到 (x1, z1),路上的都打
    #[allow(clippy::too_many_arguments)]
    pub fn charge(&mut self, x0: f32, z0: f32, x1: f32, z1: f32, y: f32, d: i32, out: &mut Out) {
        let (dx, dz) = (x1 - x0, z1 - z0);
        let l2 = (dx * dx + dz * dz).max(1e-6);
        let mut i = self.list.len();
        while i > 0 {
            i -= 1;
            let m = &self.list[i];
            let t = (((m.x - x0) * dx + (m.z - z0) * dz) / l2).clamp(0.0, 1.0);
            let dist = (m.x - (x0 + dx * t)).hypot(m.z - (z0 + dz * t));
            if dist <= 0.9 + 0.45 * m.kind().sx && (m.y - y).abs() <= 2.2 {
                self.hurt(i, d, x0, z0, out);
            }
        }
    }

    /// 火球爆開:範圍 r 內的怪越近越痛(邊上剩一半);方塊交給 main 炸
    pub fn boom(&mut self, p: [f32; 3], d: i32, r: f32, out: &mut Out) {
        let mut i = self.list.len();
        while i > 0 {
            i -= 1;
            let m = &self.list[i];
            let dist = ((m.x - p[0]).powi(2) + (m.y + 0.9 - p[1]).powi(2) + (m.z - p[2]).powi(2)).sqrt();
            if dist > r {
                continue;
            }
            let n = ((d as f32 * (1.0 - dist / r * 0.5)).round() as i32).max(1);
            self.hurt(i, n, p[0], p[2], out);
        }
        out.booms.push((p, r));
        out.rings.push(("boom", p));
        out.puffs.push(Puff::new(p, 0xff9a3a, 18, r * 0.6, 2.0));
        out.puffs.push(Puff::new(p, 0xffe08a, 8, r * 0.4, 2.6));
    }

    /// 叫出 n 隻第 kind 種動物(同一招叫的舊的先走)
    #[allow(clippy::too_many_arguments)]
    pub fn summon(&mut self, sk: usize, kind: usize, n: usize, life: f32, p: [f32; 3], dm: f32, fm: f32, el: bool) {
        let mut i = self.allies.len();
        while i > 0 {
            i -= 1;
            if self.allies[i].sk == sk {
                self.kill_ally(i);
            }
        }
        for j in 0..n {
            self.st.seq += 1;
            let (ang, r) = (j as f32 * 2.1, if j > 0 { 0.7 } else { 0.0 });
            self.allies.push(Held::New(Ally {
                id: self.st.seq,
                sk,
                k: kind,
                x: p[0] + ang.cos() * r,
                y: p[1],
                z: p[2] + ang.sin() * r,
                vy: 0.0,
                yaw: 0.0,
                life,
                cd: 0.0,
                think: 0.0,
                foe: None,
                dm,
                fm,
                el,
                row: self.allies.len(),
                go: false,
                gr: false,
                ws: 0.0,
                moving: false,
            }));
        }
    }

    /// 召喚的動物:時間到就走;找附近的怪咬(小龍吐火球),沒有就跟著你
    fn tick_allies(&mut self, w: &World, me: &Player, h: f32, out: &mut Out) {
        let mut i = self.allies.len();
        while i > 0 {
            i -= 1;
            let a = &mut self.allies[i];
            a.life -= h;
            if a.life <= 0.0 {
                out.puffs.push(Puff::new([a.x, a.y + 0.4, a.z], 0xc58cff, 12, 0.6, 1.6));
                self.kill_ally(i);
                continue;
            }
            a.cd -= h;
            a.think -= h;
            let kd = &ALLY_KINDS[a.k];
            let (r, fly) = (ALLY_R[a.k], ALLY_FLY[a.k]);
            let p = me.pos;
            let gd = (p[0] - a.x).hypot(p[2] - a.z);
            if gd > 20.0 || (p[1] - a.y).abs() > if fly > 0.0 { 18.0 } else { 10.0 } {
                (a.x, a.y, a.z, a.vy) = (p[0] + 0.6, p[1] + fly * 0.5, p[2] + 0.6, 0.0);
            }
            if a.think <= 0.0 {
                a.think = 0.25;
                a.foe = None;
                let mut best = 1e9;
                for m in &self.list {
                    let d = (m.x - a.x).hypot(m.z - a.z);
                    if d < 10.0 && (m.x - p[0]).hypot(m.z - p[2]) < 12.0 && (m.y - a.y).abs() < 5.0 && d < best {
                        best = d;
                        a.foe = Some(m.id);
                    }
                }
            }
            let a = &self.allies[i];
            let foe = a.foe.and_then(|id| self.list.iter().position(|m| m.id == id));
            let (mut mx, mut mz) = (0.0, 0.0);
            let mut bite = None;
            let mut fire = None;
            if let Some(j) = foe {
                let m = &self.list[j];
                let mk = m.kind();
                let (dx, dz) = (m.x - a.x, m.z - a.z);
                let md = dx.hypot(dz).max(1e-6);
                if fly > 0.0 && a.cd <= 0.0 && md > 1.2 && md < 8.0 {
                    let from = [a.x, a.y + 0.6, a.z];
                    let to = [m.x, m.y + 0.9 * mk.sy, m.z];
                    let v = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
                    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
                    fire = Some((from, v.map(|c| c / l * 14.0), (8.0 * a.fm).round() as i32));
                }
                let reach = r + 0.45 + 0.3 * mk.sx;
                if md > reach - 0.1 {
                    let sp = kd.sp * 1.3 * h;
                    (mx, mz) = (dx / md * sp, dz / md * sp);
                }
                if md < reach && (m.y - a.y).abs() < 2.0 && a.cd <= 0.0 {
                    bite = Some((j, (kd.dmg as f32 * a.dm).round() as i32, [m.x, m.y + 0.6, m.z]));
                }
            } else {
                let rad = 2.6 + a.row as f32 * 1.3 + r;
                let a = &mut self.allies[i];
                if gd > rad + 1.5 {
                    a.go = true;
                } else if gd < rad {
                    a.go = false;
                }
                let (dx, dz) = (p[0] - a.x, p[2] - a.z);
                let l = gd.max(1e-6);
                if a.go {
                    let sp = (kd.sp * 2.4).min(gd * 3.0) * h;
                    (mx, mz) = (dx / l * sp, dz / l * sp);
                } else if gd < rad - 1.0 {
                    let sp = kd.sp * 0.5 * h;
                    (mx, mz) = (-dx / l * sp, -dz / l * sp);
                }
            }
            let a = &mut self.allies[i];
            if let Some((from, v, d)) = fire {
                a.cd = if a.el { 1.1 } else { 1.8 };
                let mut f = Arrow::new(from, v, 1.5, d);
                f.k = 1;
                f.br = 2.4;
                self.arrows.push(Held::New(f));
            }
            if let Some((j, d, at)) = bite {
                a.cd = 0.8;
                let (ax, az) = (a.x, a.z);
                out.puffs.push(Puff::new(at, 0xffffff, 5, 0.4, 1.0));
                self.hurt(j, d, ax, az, out);
            }
            let a = &mut self.allies[i];
            ally_move(w, a, mx, mz, h);
        }
    }

    /// 一個小步(h 秒):怪物追你、打你、射箭,曬太陽、泡岩漿會受傷;箭飛;時間到就生新的
    pub fn tick(&mut self, env: &Env, me: &mut Player, hp: &mut Health, h: f32, out: &mut Out) {
        let w = env.world;
        let mut i = if self.st.remote { 0 } else { self.list.len() };
        while i > 0 {
            i -= 1;
            let m: &mut Mob = &mut self.list[i];
            let kd = m.kind();
            m.ht = (m.ht - h).max(0.0);
            m.ck = (m.ck - h).max(0.0);
            m.jc = (m.jc - h).max(0.0);
            if kd.boss.is_none() && env.dayf > 0.5 && env.sun_el > 0.15 && !shadowed(w, [m.x, m.y + 1.7, m.z], env.sun) {
                m.bn += h;
                if m.bn > 1.6 {
                    m.hp -= 6;
                    m.bn = 0.0;
                    m.ht = 0.25;
                    if m.hp <= 0 {
                        self.kill(i);
                        continue;
                    }
                }
            } else {
                m.bn = 0.0;
            }
            if w.get(m.x.floor() as i32, (m.y + 0.3).floor() as i32, m.z.floor() as i32) == LAVA {
                m.lv += h;
                if m.lv > 0.5 {
                    m.lv = 0.0;
                    m.hp -= 4;
                    m.ht = 0.25;
                    if m.hp <= 0 {
                        self.kill(i);
                        continue;
                    }
                }
            } else {
                m.lv = 0.5;
            }
            m.vy = physics::fall_v(m.vy, h);
            knock_slow(m, h);
            let (px, pz) = (m.x, m.z);
            // 追最近的人(16 格內):你,或連線時一起玩的人(ti = Some(第幾個))
            let mut d = 16.0;
            let mut ti: Option<Option<usize>> = None;
            let mut tp = me.pos;
            if !hp.dead && !env.creative {
                let dm = (me.pos[0] - m.x).hypot(me.pos[2] - m.z);
                if dm < d {
                    d = dm;
                    ti = Some(None);
                }
            }
            for (k, o) in env.others.iter().enumerate() {
                let dk = (o[0] - m.x).hypot(o[2] - m.z);
                if dk < d {
                    d = dk;
                    ti = Some(Some(k));
                    tp = *o;
                }
            }
            let mut shot = None;
            let tg = ti.is_some();
            let mut boss_do = None;
            if let Some(b) = kd.boss {
                boss_do = boss_tick(m, kd, b, tg, h, out);
            }
            if tg {
                let (dx, dz, dy) = (tp[0] - m.x, tp[2] - m.z, tp[1] - m.y);
                let angry = if m.rg { 1.3 } else { 1.0 };
                let sp = angry * if kd.shoot > 0 {
                    if d > 9.0 { kd.sp } else if d < 5.0 { -kd.sp } else { 0.0 }
                } else if d > 1.4 * kd.sx {
                    kd.sp
                } else {
                    0.0
                };
                let (mx, mz) = (dx / d.max(1e-6) * sp * h, dz / d.max(1e-6) * sp * h);
                let knocked = m.kx != 0.0 || m.kz != 0.0;
                if knocked {
                    let (kx, kz) = (m.kx * h, m.kz * h);
                    body_move(w, m, kx, m.vy * h, kz);
                } else {
                    body_move(w, m, mx, m.vy * h, mz);
                }
                if m.gr && m.jc == 0.0 && !knocked && (m.x - px).abs() + (m.z - pz).abs() < mx.abs() + mz.abs() - 1e-4 {
                    m.vy = 7.4;
                    m.jc = 0.6;
                }
                if kd.shoot > 0 {
                    let from = [m.x, m.y + 1.5, m.z];
                    let to = [tp[0], tp[1] + 1.2, tp[2]];
                    if d < 14.0 && m.ck == 0.0 && !line_blocked(w, from, to) {
                        m.ck = 2.2;
                        shot = Some((from, to, kd.shoot));
                    }
                } else if d < 1.5 * kd.sx && dy.abs() < 2.0 && m.ck == 0.0 {
                    m.ck = 1.0;
                    match ti {
                        Some(Some(k)) => out.hit_others.push((k, kd.dmg, m.x, m.z)),
                        _ => hp.hurt(kd.dmg, None, me, env.creative),
                    }
                }
            } else {
                let (kx, kz) = (m.kx * h, m.kz * h);
                body_move(w, m, kx, m.vy * h, kz);
            }
            let moved = (m.x - px).hypot(m.z - pz);
            m.ws += moved * 5.0;
            m.moving = moved > 1e-4;
            let (mx_, my_, mz_) = (m.x, m.y, m.z);
            match boss_do {
                Some(BossDo::Slam(b)) => {
                    // 落地:4.5 格內(上下 2.5 格)的人受傷
                    if !hp.dead && !env.creative && (me.pos[0] - mx_).hypot(me.pos[2] - mz_) < 4.5 && (me.pos[1] - my_).abs() < 2.5 {
                        hp.hurt(b.sd, Some((mx_, mz_)), me, env.creative);
                    }
                    for (k, o) in env.others.iter().enumerate() {
                        if (o[0] - mx_).hypot(o[2] - mz_) < 4.5 && (o[1] - my_).abs() < 2.5 {
                            out.hit_others.push((k, b.sd, mx_, mz_));
                        }
                    }
                    for j in 0..14 {
                        let a = j as f32 / 14.0 * std::f32::consts::TAU;
                        out.puffs.push(Puff::new([mx_ + a.cos() * 3.0, my_ + 0.2, mz_ + a.sin() * 3.0], b.fx, 2, 0.6, 1.4));
                    }
                    out.rings.push(("boom", [mx_, my_ + 0.3, mz_]));
                    if (me.pos[0] - mx_).hypot(me.pos[2] - mz_) < 10.0 {
                        hp.shake_t = 0.35;
                    }
                }
                Some(BossDo::Call(b)) => {
                    let reg = kd.reg;
                    let k = KINDS.iter().position(|q| q.boss.is_none() && q.reg == reg).unwrap_or(0);
                    let mut n = 0;
                    for _ in 0..8 {
                        if n >= 2 || self.list.len() >= MOB_MAX {
                            break;
                        }
                        let a = self.rnd() * std::f32::consts::TAU;
                        let (x, y, z) = (mx_ + a.cos() * 2.2, my_ + 0.2, mz_ + a.sin() * 2.2);
                        if !body_hits(w, x, y, z, 0.3, 1.6) {
                            self.add(k, [x, y, z]);
                            out.puffs.push(Puff::new([x, y + 1.0, z], b.fx, 8, 0.8, 1.8));
                            n += 1;
                        }
                    }
                }
                Some(BossDo::Volley(b)) => {
                    // 一排箭,射向你
                    let y0 = my_ + 0.7 * kd.h() * kd.sy;
                    let (dx, dy, dz) = (tp[0] - mx_, tp[1] + 1.2 - y0, tp[2] - mz_);
                    let dd = dx.hypot(dz).max(1e-6);
                    let (v, t) = (18.0, dd / 18.0);
                    let (ux, uz) = (dx / dd, dz / dd);
                    for j in 0..b.an {
                        let o = (j as f32 - (b.an as f32 - 1.0) / 2.0) * 0.2;
                        let (c, s) = (o.cos(), o.sin());
                        let mut a = Arrow::new([mx_, y0, mz_], [(ux * c - uz * s) * v, dy / t + 8.0 * t, (ux * s + uz * c) * v], 3.0, b.ad);
                        a.mob = true;
                        self.arrows.push(Held::New(a));
                    }
                    out.puffs.push(Puff::new([mx_, y0, mz_], b.fx, 10, 0.9, 2.0));
                }
                None => {}
            }
            let m: &mut Mob = &mut self.list[i];
            let off = |p: &[f32; 3]| (m.x - p[0]).abs() > 64.0 || (m.z - p[2]).abs() > 64.0;
            let far = off(&me.pos) && env.others.iter().all(off);
            if m.y < -8.0 || far || !w.loaded(m.x.floor() as i32, m.z.floor() as i32) {
                self.kill(i);
                continue;
            }
            if let Some((from, to, dmg)) = shot {
                // 往高一點瞄,箭掉下來剛好打到
                let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
                let dd = dx.hypot(dz).max(1e-6);
                let (v, t) = (18.0, dd / 18.0);
                let mut a = Arrow::new(from, [dx / dd * v, dy / t + 8.0 * t, dz / dd * v], 3.0, dmg);
                a.mob = true;
                self.arrows.push(Held::New(a));
            }
        }
        if !self.st.remote {
            self.push_apart(w, me, hp.dead || env.creative, h);
        }
        self.tick_allies(w, me, h, out);

        let mut i = self.arrows.len();
        while i > 0 {
            i -= 1;
            let a: &mut Arrow = &mut self.arrows[i];
            a.life -= h;
            if a.life <= 0.0 {
                self.kill_arrow(i);
                continue;
            }
            if a.k == 0 {
                a.vy -= 16.0 * h;
            }
            let (nx, ny, nz) = (a.x + a.vx * h, a.y + a.vy * h, a.z + a.vz * h);
            if ny < 0.0 || solid_at(w, nx, ny, nz) {
                let a = self.kill_arrow(i);
                if a.k > 0 {
                    self.boom([a.x, a.y, a.z], a.d, a.br, out);
                }
                continue;
            }
            let a = a.clone();
            let mut hit = false;
            if !a.mob {
                let over = |m: &Mob| {
                    let kd = m.kind();
                    (m.x - nx).abs() < 0.45 * kd.sx && (m.z - nz).abs() < 0.45 * kd.sx && ny > m.y - 0.2 && ny < m.y + (kd.h() + 0.06) * kd.sy
                };
                if let Some(mut pc) = a.pc.clone() {
                    // 貫穿箭:一路上的每隻打一次,不會停
                    let mut j = self.list.len();
                    while j > 0 {
                        j -= 1;
                        if over(&self.list[j]) && !pc.contains(&self.list[j].id) {
                            pc.push(self.list[j].id);
                            self.hurt(j, a.d, a.x, a.z, out);
                        }
                    }
                    self.arrows[i].pc = Some(pc);
                } else if let Some(j) = self.list.iter().rposition(|m| over(m)) {
                    if a.k > 0 {
                        self.boom([nx, ny, nz], a.d, a.br, out);
                    } else {
                        self.hurt(j, a.d, me.pos[0], me.pos[2], out);
                    }
                    hit = true;
                }
            } else {
                let p = me.pos;
                let on = |p: &[f32; 3]| (p[0] - nx).abs() < 0.4 && (p[2] - nz).abs() < 0.4 && ny > p[1] - 0.1 && ny < p[1] + 1.9;
                if !hp.dead && !env.creative && on(&p) {
                    hp.hurt(a.d, Some((a.x - a.vx, a.z - a.vz)), me, env.creative);
                    hit = true;
                } else if let Some(k) = env.others.iter().position(on) {
                    out.hit_others.push((k, a.d, a.x - a.vx, a.z - a.vz));
                    hit = true;
                }
            }
            if hit {
                self.kill_arrow(i);
                continue;
            }
            let b = &mut self.arrows[i];
            b.x = nx;
            b.y = ny;
            b.z = nz;
        }

        hp.tick(h, env.creative);
        if self.st.remote {
            return;
        }
        self.st.spawn_t -= h;
        if self.st.spawn_t <= 0.0 {
            self.st.spawn_t = 2.5;
            // 連線時輪流在每個人身邊生(跟網頁版 someone() 一樣)
            let n = env.others.len();
            let pick = if n == 0 { n } else { (self.rnd() * (n + 1) as f32) as usize };
            let (at, ok) = match env.others.get(pick) {
                Some(o) => (*o, true),
                None => (me.pos, !env.creative),
            };
            if ok {
                if env.dayf < 0.25 {
                    self.spawn(env, at, false);
                }
                self.spawn(env, at, true);
            }
        }
        // 白天,晚上留下來的慢慢走掉(地道裡的不會)
        if let Some(last) = self.list.last()
            && env.dayf > 0.6
            && !underground(w, last.x.floor() as i32, last.y.floor() as i32, last.z.floor() as i32)
            && self.rnd() < h * 0.15
        {
            let n = self.list.len() - 1;
            self.kill(n);
        }
    }

    /// 疊在一起的推開:你和怪物一樣重
    fn push_apart(&mut self, w: &World, me: &mut Player, dead: bool, h: f32) {
        let k = (h * 8.0).min(1.0);
        let n = self.list.len();
        let me_in = !dead && !me.flying; // dead:也包括創造模式(怪物不理你)
        for i in 0..n + me_in as usize {
            for j in i + 1..n + me_in as usize {
                // n 號是你
                let get = |s: &Self, q: usize| -> (f32, f32, f32, f32, f32) {
                    if q == n {
                        (me.pos[0], me.pos[1], me.pos[2], physics::PW, physics::PH)
                    } else {
                        let m = &s.list[q];
                        let kd = m.kind();
                        (m.x, m.y, m.z, 0.3 * kd.sx, kd.h() * kd.sy)
                    }
                };
                let (ax, ay, az, ar, ah) = get(self, i);
                let (bx, by, bz, br, bh) = get(self, j);
                let (dx, dz, need) = (bx - ax, bz - az, ar + br);
                if dx.abs() >= need || dz.abs() >= need || ay >= by + bh || by >= ay + ah {
                    continue;
                }
                let d = dx.hypot(dz);
                let over = need - d;
                if over <= 0.0 {
                    continue;
                }
                let (ux, uz) = if d > 1e-4 { (dx / d, dz / d) } else { (1.0, 0.0) };
                let s = over * k * 0.5;
                for (q, sgn) in [(i, -1.0), (j, 1.0)] {
                    let (sx, sz) = (ux * s * sgn, uz * s * sgn);
                    if q == n {
                        let mut p = me.clone();
                        p.pos[0] += sx;
                        p.pos[2] += sz;
                        let (x, y, z) = (p.pos[0], p.pos[1], p.pos[2]);
                        let r = physics::PW;
                        if physics::box_free(w, (x - r, x + r, y + 0.01, y + physics::PH, z - r, z + r)) {
                            me.pos = p.pos;
                        }
                    } else {
                        let m: &mut Mob = &mut self.list[q];
                        let (gr, kx, kz, vy) = (m.gr, m.kx, m.kz, m.vy);
                        body_move(w, m, sx, 0.0, sz);
                        (m.gr, m.kx, m.kz, m.vy) = (gr, kx, kz, vy);
                    }
                }
            }
        }
    }
}

/// Boss 這一步要出的招(在 tick 裡做,因為要動到別的怪物和箭)
enum BossDo {
    Slam(Boss),
    Call(Boss),
    Volley(Boss),
}

/// Boss 自己的動作:剩一半血發怒;砸地的跳起和落下;時間到就出招(tg:有人可以打)
fn boss_tick(m: &mut Mob, kd: &Kind, b: Boss, tg: bool, h: f32, out: &mut Out) -> Option<BossDo> {
    if !m.rg && m.hp < m.mx / 2 {
        m.rg = true;
        out.say.push(format!("{} 發怒了!變得更快", kd.n));
    }
    if m.sl == 2 && !m.gr {
        m.sl = 1;
    }
    if m.sl == 1 && m.gr {
        m.sl = 0;
        return Some(BossDo::Slam(b));
    }
    if !tg {
        return None;
    }
    m.sc -= h;
    if m.sc > 0.0 {
        return None;
    }
    m.sc = match b.sk {
        2 => 12.0,
        1 => 6.0,
        _ => 4.0,
    } * if m.rg { 0.6 } else { 1.0 };
    match b.sk {
        1 => {
            if m.gr {
                m.vy = 10.0;
                m.sl = 2;
            } else {
                m.sc = 0.5;
            }
            None
        }
        2 => Some(BossDo::Call(b)),
        _ => Some(BossDo::Volley(b)),
    }
}

impl Herd<'_> {
    /// 現在世界上的 Boss(一次只有一隻)
    pub fn boss_now(&self) -> Option<&Mob> {
        self.list.iter().map(|m| &**m).find(|m| m.kind().boss.is_some())
    }
    /// 叫不出來的原因(空字串 = 可以):和平模式、不在那個區域、已經有一隻
    pub fn boss_why_not(&self, r: usize, here: usize, peace: bool) -> String {
        let n = KINDS[Mobs::boss_kind(r)].n;
        if peace {
            return "和平模式不能叫 Boss".into();
        }
        if here != r {
            const REG: [&str; 5] = ["草原", "森林", "沙漠", "火山", "雪山"];
            return format!("{n}只在{}叫得出來(這裡是{})", REG[r], REG[here.min(4)]);
        }
        if let Some(b) = self.boss_now() {
            return format!("{}還在,先打倒牠", b.kind().n);
        }
        String::new()
    }
    /// 在 p 前面幾格叫出區域 r 的 Boss(a:面向)。Err:為什麼不行
    /// 離 p 在 r 格內最近的一隻 Boss
    pub fn boss_near(&self, p: [f32; 3], r: f32) -> Option<&Mob> {
        boss_near(self.list.iter().map(|m| &**m), p, r)
    }
    pub fn spawn_boss(&mut self, w: &World, r: usize, here: usize, peace: bool, p: [f32; 3], a: f32) -> Result<String, String> {
        let why = self.boss_why_not(r, here, peace);
        if !why.is_empty() {
            return Err(why);
        }
        let k = Mobs::boss_kind(r);
        let kd = &KINDS[k];
        for d in [5.0f32, 4.0, 6.0, 3.0, 7.0] {
            for o in [0.0f32, 0.6, -0.6, 1.2, -1.2, 3.14] {
                let px = (p[0] + (a + o).sin() * d).floor() + 0.5;
                let pz = (p[2] + (a + o).cos() * d).floor() + 0.5;
                let y = p[1].floor() as i32;
                let mut gy = (y + 6).min(CH - 4);
                while gy > (y - 8).max(0) {
                    let below = solid_at(w, px, gy as f32 - 1.0, pz);
                    if below && w.get(px.floor() as i32, gy, pz.floor() as i32) != WATER {
                        if body_hits(w, px, gy as f32, pz, 0.3, 1.6) {
                            break;
                        }
                        while self.list.len() >= MOB_MAX {
                            let n = self.list.iter().rposition(|m| m.kind().boss.is_none()).unwrap_or(self.list.len() - 1);
                            self.kill(n);
                        }
                        self.st.seq += 1;
                        let mut m = Mob::new(self.st.seq, k, px, gy as f32, pz);
                        m.ck = 1.5;
                        self.list.push(Held::New(m));
                        return Ok(format!("{} 出現了!", kd.n));
                    }
                    gy -= 1;
                }
            }
        }
        Err("這裡太擠了,找個空曠一點的地方".into())
    }
}

/// 離 p 在 r 格內最近的一隻 Boss
pub fn boss_near<'a>(list: impl Iterator<Item = &'a Mob>, p: [f32; 3], r: f32) -> Option<&'a Mob> {
    list
        .filter(|m| m.kind().boss.is_some() && m.hp > 0)
        .map(|m| ((m.x - p[0]).powi(2) + (m.z - p[2]).powi(2), m))
        .filter(|(d, _)| *d < r * r)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, m)| m)
    }

/// 準心附近、打得到的最近一隻
pub fn under_aim<'a>(list: impl Iterator<Item = &'a Mob>, me: [f32; 3], look: [f32; 3]) -> Option<usize> {
    let ey = me[1] + physics::EYE;
    let mut best = None;
    let mut bd = 1e9;
    for (i, m) in list.enumerate() {
        let kd = m.kind();
        let (dx, dy, dz) = (m.x - me[0], m.y + 0.45 * kd.h() * kd.sy - ey, m.z - me[2]);
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if d > REACH || (dx * look[0] + dy * look[1] + dz * look[2]) / d.max(1e-6) < 0.55 {
            continue;
        }
        if d < bd {
            bd = d;
            best = Some(i);
        }
}
    best
}
