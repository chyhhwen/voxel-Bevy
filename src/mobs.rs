//! 怪物、弓箭、玩家的血量。照網頁版 MOBK / spawnMob / tickEntities / hurtMob / hurtPlayer / melee / shoot。
//! 不依賴 Bevy,`cargo test` 測得到。
//!
//! 一個人玩的版本:怪物只會找你;Boss 和召喚石、裝備掉落、職業加成等第 4、7 段再加。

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
}

impl Kind {
    /// 模型的高度(最高的方塊頂)
    pub fn h(&self) -> f32 {
        self.parts.iter().map(|p| p[4]).fold(0.0, f32::max)
    }
}

const fn k(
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
    Kind { n, hp, sp, dmg, sx, sy, core, w, reg, mat, shoot, pal, pat, parts }
}

pub static KINDS: [Kind; 9] = [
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
];

#[derive(Clone, Debug)]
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
}

impl Mob {
    pub fn kind(&self) -> &'static Kind {
        &KINDS[self.k]
    }
    pub fn new(id: u32, k: usize, x: f32, y: f32, z: f32) -> Mob {
        Mob { id, k, x, y, z, vy: 0.0, kx: 0.0, kz: 0.0, hp: KINDS[k].hp, gr: false, ht: 0.0, ck: 0.0, jc: 0.0, bn: 0.0, lv: 0.5, ws: 0.0, moving: false }
    }
}

#[derive(Clone, Debug)]
pub struct Arrow {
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
}

/// 玩家的血量
#[derive(Clone, Debug)]
pub struct Health {
    pub hp: i32,
    /// 剛被打(畫面變紅)
    pub hurt_t: f32,
    pub regen_t: f32,
    /// 畫面晃
    pub shake_t: f32,
    pub dead: bool,
    lava_t: f32,
}

impl Default for Health {
    fn default() -> Self {
        Health { hp: HP_MAX, hurt_t: 0.0, regen_t: 0.0, shake_t: 0.0, dead: false, lava_t: 0.0 }
    }
}

impl Health {
    pub fn with_hp(hp: i32) -> Health {
        Health { hp: hp.clamp(1, HP_MAX), ..Default::default() }
    }
    /// 受傷。from:從哪裡被打(被往反方向打飛),None 不會飛
    pub fn hurt(&mut self, n: i32, from: Option<(f32, f32)>, me: &mut Player, creative: bool) {
        if creative || self.dead || n <= 0 {
            return;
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
        if self.hp <= 0 {
            self.hp = 0;
            self.dead = true;
        }
    }
    /// 計時:變紅、晃動慢慢退,沒被打時每 4 秒回 1 點
    pub fn tick(&mut self, h: f32, creative: bool) {
        self.hurt_t = (self.hurt_t - h).max(0.0);
        self.shake_t = (self.shake_t - h).max(0.0);
        if !self.dead && self.hp < HP_MAX {
            self.regen_t += h;
            if self.regen_t > 4.0 {
                self.regen_t = 0.0;
                self.hp = (self.hp + 1).min(HP_MAX);
            }
        }
        if creative {
            self.hp = HP_MAX;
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
    pub fn respawn(&mut self) {
        *self = Health::default();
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
}

/// 這一步發生的事:要給背包的暗核、掉在地上的東西、打倒幾隻
#[derive(Default, Debug)]
pub struct Out {
    pub core: i32,
    pub drops: Vec<(Id, [f32; 3])>,
    pub killed: Vec<usize>,
}

#[derive(Default)]
pub struct Mobs {
    pub list: Vec<Mob>,
    pub arrows: Vec<Arrow>,
    seq: u32,
    spawn_t: f32,
    rng: u32,
}

/// 整格的實心方塊(怪物和箭用整格算,跟網頁版 solidAt 一樣)
fn solid_at(w: &World, x: f32, y: f32, z: f32) -> bool {
    solid(w.get(x.floor() as i32, y.floor() as i32, z.floor() as i32))
}

fn body_hits(w: &World, x: f32, y: f32, z: f32, r: f32, ht: f32) -> bool {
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
fn line_blocked(w: &World, a: [f32; 3], b: [f32; 3]) -> bool {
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
    pub fn clear(&mut self) {
        self.list.clear();
        self.arrows.clear();
    }
    /// 放一隻(測試和示範用)
    pub fn add(&mut self, k: usize, p: [f32; 3]) -> usize {
        self.seq += 1;
        self.list.push(Mob::new(self.seq, k, p[0], p[1], p[2]));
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
        let extra = self.rnd() < 0.35;
        let drop = self.rnd() < 0.6;
        let m = &mut self.list[i];
        let kd = m.kind();
        m.hp -= dmg;
        m.ht = 0.25;
        knock(m, fx, fz, 4.0 / (kd.sx * kd.sx), 4.5 / kd.sx);
        if m.hp > 0 {
            return false;
        }
        out.core += kd.core + extra as i32;
        if kd.mat != 0 && drop {
            out.drops.push((kd.mat, [m.x, m.y + 0.5, m.z]));
        }
        out.killed.push(m.k);
        self.list.remove(i);
        true
    }

    /// 準心附近、打得到的最近一隻
    pub fn under_aim(&self, me: [f32; 3], look: [f32; 3]) -> Option<usize> {
        let ey = me[1] + physics::EYE;
        let mut best = None;
        let mut bd = 1e9;
        for (i, m) in self.list.iter().enumerate() {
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

    /// 揮一下:打到準心附近的怪物就回傳 true(沒打到就去挖方塊)
    pub fn melee(&mut self, me: [f32; 3], look: [f32; 3], dmg: i32, out: &mut Out) -> bool {
        let Some(i) = self.under_aim(me, look) else { return false };
        self.hurt(i, dmg, me[0], me[2], out);
        true
    }

    /// 射一支箭(箭要先從背包拿掉)
    pub fn shoot(&mut self, me: [f32; 3], look: [f32; 3]) {
        self.arrows.push(Arrow {
            x: me[0],
            y: me[1] + 1.4,
            z: me[2],
            vx: look[0] * 24.0,
            vy: look[1] * 24.0 + 2.0,
            vz: look[2] * 24.0,
            life: 4.0,
            d: 7,
            mob: false,
        });
    }

    /// 一個小步(h 秒):怪物追你、打你、射箭,曬太陽、泡岩漿會受傷;箭飛;時間到就生新的
    pub fn tick(&mut self, env: &Env, me: &mut Player, hp: &mut Health, h: f32, out: &mut Out) {
        let w = env.world;
        let mut i = self.list.len();
        while i > 0 {
            i -= 1;
            let m = &mut self.list[i];
            let kd = m.kind();
            m.ht = (m.ht - h).max(0.0);
            m.ck = (m.ck - h).max(0.0);
            m.jc = (m.jc - h).max(0.0);
            if env.dayf > 0.5 && env.sun_el > 0.15 && !shadowed(w, [m.x, m.y + 1.7, m.z], env.sun) {
                m.bn += h;
                if m.bn > 1.6 {
                    m.hp -= 6;
                    m.bn = 0.0;
                    m.ht = 0.25;
                    if m.hp <= 0 {
                        self.list.remove(i);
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
                        self.list.remove(i);
                        continue;
                    }
                }
            } else {
                m.lv = 0.5;
            }
            m.vy = physics::fall_v(m.vy, h);
            knock_slow(m, h);
            let (px, pz) = (m.x, m.z);
            let d = (me.pos[0] - m.x).hypot(me.pos[2] - m.z);
            let mut shot = None;
            if !hp.dead && !env.creative && d < 16.0 {
                let (dx, dz, dy) = (me.pos[0] - m.x, me.pos[2] - m.z, me.pos[1] - m.y);
                let sp = if kd.shoot > 0 {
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
                    let to = [me.pos[0], me.pos[1] + 1.2, me.pos[2]];
                    if d < 14.0 && m.ck == 0.0 && !line_blocked(w, from, to) {
                        m.ck = 2.2;
                        shot = Some((from, to, kd.shoot));
                    }
                } else if d < 1.5 * kd.sx && dy.abs() < 2.0 && m.ck == 0.0 {
                    m.ck = 1.0;
                    hp.hurt(kd.dmg, None, me, env.creative);
                }
            } else {
                let (kx, kz) = (m.kx * h, m.kz * h);
                body_move(w, m, kx, m.vy * h, kz);
            }
            let moved = (m.x - px).hypot(m.z - pz);
            m.ws += moved * 5.0;
            m.moving = moved > 1e-4;
            let far = (m.x - me.pos[0]).abs() > 64.0 || (m.z - me.pos[2]).abs() > 64.0;
            if m.y < -8.0 || far || !w.loaded(m.x.floor() as i32, m.z.floor() as i32) {
                self.list.remove(i);
                continue;
            }
            if let Some((from, to, dmg)) = shot {
                // 往高一點瞄,箭掉下來剛好打到
                let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
                let dd = dx.hypot(dz).max(1e-6);
                let (v, t) = (18.0, dd / 18.0);
                self.arrows.push(Arrow { x: from[0], y: from[1], z: from[2], vx: dx / dd * v, vy: dy / t + 8.0 * t, vz: dz / dd * v, life: 3.0, d: dmg, mob: true });
            }
        }
        self.push_apart(w, me, hp.dead, h);

        let mut i = self.arrows.len();
        while i > 0 {
            i -= 1;
            let a = &mut self.arrows[i];
            a.life -= h;
            if a.life <= 0.0 {
                self.arrows.remove(i);
                continue;
            }
            a.vy -= 16.0 * h;
            let (nx, ny, nz) = (a.x + a.vx * h, a.y + a.vy * h, a.z + a.vz * h);
            if ny < 0.0 || solid_at(w, nx, ny, nz) {
                self.arrows.remove(i);
                continue;
            }
            let a = a.clone();
            let mut hit = false;
            if !a.mob {
                let j = self.list.iter().rposition(|m| {
                    let kd = m.kind();
                    (m.x - nx).abs() < 0.45 * kd.sx && (m.z - nz).abs() < 0.45 * kd.sx && ny > m.y - 0.2 && ny < m.y + (kd.h() + 0.06) * kd.sy
                });
                if let Some(j) = j {
                    self.hurt(j, a.d, me.pos[0], me.pos[2], out);
                    hit = true;
                }
            } else {
                let p = me.pos;
                if !hp.dead && !env.creative && (p[0] - nx).abs() < 0.4 && (p[2] - nz).abs() < 0.4 && ny > p[1] - 0.1 && ny < p[1] + 1.9 {
                    hp.hurt(a.d, Some((a.x - a.vx, a.z - a.vz)), me, env.creative);
                    hit = true;
                }
            }
            if hit {
                self.arrows.remove(i);
                continue;
            }
            let b = &mut self.arrows[i];
            b.x = nx;
            b.y = ny;
            b.z = nz;
        }

        hp.tick(h, env.creative);
        self.spawn_t -= h;
        if self.spawn_t <= 0.0 {
            self.spawn_t = 2.5;
            if !env.creative {
                if env.dayf < 0.25 {
                    self.spawn(env, me.pos, false);
                }
                self.spawn(env, me.pos, true);
            }
        }
        // 白天,晚上留下來的慢慢走掉(地道裡的不會)
        if let Some(last) = self.list.last()
            && env.dayf > 0.6
            && !underground(w, last.x.floor() as i32, last.y.floor() as i32, last.z.floor() as i32)
            && self.rnd() < h * 0.15
        {
            self.list.pop();
        }
    }

    /// 疊在一起的推開:你和怪物一樣重
    fn push_apart(&mut self, w: &World, me: &mut Player, dead: bool, h: f32) {
        let k = (h * 8.0).min(1.0);
        let n = self.list.len();
        let me_in = !dead && !me.flying;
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
                        let m = &mut self.list[q];
                        let (gr, kx, kz, vy) = (m.gr, m.kx, m.kz, m.vy);
                        body_move(w, m, sx, 0.0, sz);
                        (m.gr, m.kx, m.kz, m.vy) = (gr, kx, kz, vy);
                    }
                }
            }
        }
    }
}
