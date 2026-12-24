//! 玩家的動作:放技能(每招一套)、揮手(挖、打、放)、射箭、吃東西、釣魚、看地圖、翻背包和箱子、看書,還有手上拿的東西。
//! 自己(飛起來從背後看)和一起玩的人(netui)用同一份。連線只傳一個數字(`code`),動作各自在自己的畫面上演。

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::icons::Icon;
use crate::items::{self, Id};
use crate::jobs::{self, Page};
use crate::mobview::CharMaterial;
use crate::people::Pose;
use crate::rpg::{self, SKILLS};

pub const SWING: u8 = 1;
pub const SHOOT: u8 = 2;
pub const EAT: u8 = 3;
/// 從這裡開始是「做著就一直擺著」的
pub const FISH: u8 = 4;
pub const MAP: u8 = 5;
pub const RUMMAGE: u8 = 6;
pub const BOOK: u8 = 7;
/// CAST0 + 第幾招
pub const CAST0: u8 = 16;

/// 地圖、書:不是物品,只有看的時候拿在手上
const MAP_PROP: Id = Id::MAX;
const BOOK_PROP: Id = Id::MAX - 1;

/// 自己現在在做什麼(0 = 沒有)
pub fn code(inv: &crate::ui::Inv, r: &rpg::Rpg) -> u8 {
    if r.cast_t > 0.0 {
        return CAST0 + r.cast_k as u8;
    }
    if inv.open {
        return match inv.page {
            _ if inv.chest.is_some() => RUMMAGE,
            Page::Map => MAP,
            Page::Bag | Page::Craft | Page::Cook | Page::Shop => RUMMAGE,
            Page::Talk(_) | Page::Menu | Page::Keys | Page::Net => 0,
            _ => BOOK,
        };
    }
    if inv.line {
        return FISH;
    }
    if inv.swing <= 0.0 {
        return 0;
    }
    let h = inv.held();
    if items::info(h).bow {
        SHOOT
    } else if crate::farm::dish_of(h).is_some() {
        EAT
    } else {
        SWING
    }
}

/// 連線來的數字:沒看過的當作沒有動作
pub fn known(v: i64) -> u8 {
    let c = u8::try_from(v).unwrap_or(0);
    if c <= BOOK || (c >= CAST0 && ((c - CAST0) as usize) < SKILLS.len()) { c } else { 0 }
}

/// 一次動作幾秒
fn dur(c: u8) -> f32 {
    match c {
        SWING => 0.32,
        SHOOT => 0.4,
        EAT => 0.5,
        _ if c < CAST0 => f32::INFINITY,
        _ => match (c - CAST0) as usize {
            rpg::WHIRL => 0.55,
            rpg::CHARGE => 0.45,
            rpg::ROAR | rpg::EAGLE | rpg::DRAKE | rpg::METEOR => 1.0,
            _ => 0.8,
        },
    }
}

/// 一個人正在做的動作
#[derive(Clone, Copy, Default, Debug)]
pub struct Gest {
    pub code: u8,
    t: f32,
    /// 上一幀傳進來的
    last: u8,
    /// 做到幾分(0 平常的樣子 .. 1):開始和結束都慢慢變,不會一下子跳過去
    w: f32,
}

/// 動作加上去以後,身體多轉、多低一點,手上的東西怎麼拿
#[derive(Clone, Copy, Default)]
struct Extra {
    yaw: f32,
    lean: f32,
    drop: f32,
    /// 刀尖抬多高(跟手臂垂直是 0,順著手臂伸出去是 −π/2)
    wrist: f32,
}

/// 畫的時候要的:每一組的擺法、整個人的轉向和高低、手上的東西(None = 空手)
pub(crate) struct Shown {
    pub pose: Pose,
    pub turn: Quat,
    pub drop: f32,
    pub prop: Option<(Id, Transform)>,
}

impl Gest {
    /// input:現在在做什麼。揮手、放技能這種會把一整下做完才停
    pub fn step(&mut self, input: u8, dt: f32) {
        self.t += dt;
        let fresh = input != self.last;
        self.last = input;
        let busy = self.code != 0 && self.t < dur(self.code);
        let start = if input >= CAST0 {
            // 技能:按一次演一次,可以打斷別的
            fresh
        } else {
            input != 0 && !(busy && self.code >= CAST0) && if (FISH..CAST0).contains(&self.code) { input != self.code } else { !busy }
        };
        if start {
            // 一直揮:接著上一下,不用從頭站好
            self.t = if input == self.code { self.t % dur(input) } else { 0.0 };
            self.code = input;
        }
        let on = if (FISH..CAST0).contains(&self.code) { input == self.code } else { self.t < dur(self.code) };
        let to = if on && self.code != 0 { 1.0 } else { 0.0 };
        self.w += (to - self.w) * (dt * if to > 0.0 { 22.0 } else { 9.0 }).min(1.0);
        if to == 0.0 && self.w < 0.02 {
            *self = Gest { last: input, ..default() };
        }
    }

    /// base:沒做動作時的樣子;held:手上拿的東西
    pub(crate) fn show(&self, base: &Pose, held: Id) -> Shown {
        let mut p = *base;
        let mut x = Extra::default();
        let mut prop = held;
        if self.code != 0 {
            let q = (self.t / dur(self.code)).clamp(0.0, 1.0);
            let mut to = *base;
            x = act(self.code, q, self.t, &mut to);
            p.toward(&to, self.w);
            // 轉一整圈的(旋風斬)最後剛好轉回來,不用跟著慢慢變
            if self.code != CAST0 + rpg::WHIRL as u8 {
                x.yaw *= self.w;
            }
            (x.lean, x.drop, x.wrist) = (x.lean * self.w, x.drop * self.w, x.wrist * self.w);
            prop = match self.code {
                MAP => MAP_PROP,
                BOOK => BOOK_PROP,
                RUMMAGE => 0,
                // 比狐狸耳朵的時候兩手空空
                c if c == CAST0 + rpg::FOX as u8 => 0,
                c if c >= CAST0 => weapon((c - CAST0) as usize, held),
                _ => held,
            };
        }
        let at = match prop {
            0 => None,
            // 雙手捧在胸前,斜斜的給自己看
            MAP_PROP => Some(Transform { translation: Vec3::new(0.0, 1.1 - x.drop, 0.5), rotation: reading(0.85), scale: Vec3::splat(0.86) }),
            BOOK_PROP => Some(Transform { translation: Vec3::new(0.0, 1.08, 0.5), rotation: reading(0.8), scale: Vec3::splat(0.56) }),
            _ => {
                let bow = items::info(prop).bow;
                // 弓拿在左手
                let side = if bow { 1.0 } else { -1.0 };
                let arm = p.tf(if bow { 4 } else { 3 });
                // 往天上射的時候手臂會跟著轉,弓要轉回來立著
                let up = arm.rotation.inverse() * Vec3::Y;
                let roll = if bow { up.x.atan2(up.z) * (x.wrist / FRAC_PI_2).clamp(0.0, 1.0) } else { 0.0 };
                Some(arm * grip(prop, side, x.wrist, roll))
            }
        };
        Shown { pose: p, turn: Quat::from_rotation_y(x.yaw) * Quat::from_rotation_x(x.lean), drop: x.drop, prop: at.map(|t| (prop, t)) }
    }
}

/// 放第 k 招時手上拿的:手上本來就是刀(弓)就用自己的,不然是職業的武器
fn weapon(k: usize, held: Id) -> Id {
    let j = SKILLS[k].job;
    let own = match j {
        0 => items::info(held).tool.is_some_and(|t| t.0 == items::Tool::Sword),
        1 => items::info(held).bow,
        _ => false,
    };
    if own { held } else { jobs::weapon_of(j) }
}

/// 東西在手(垂著的時候)上怎麼擺。刀、工具這種斜著畫的小圖:握在左下角,尖端往前;其他的捧在手前面
fn grip(id: Id, side: f32, wrist: f32, roll: f32) -> Transform {
    let hand = Vec3::new(0.355 * side, 0.8, 0.0);
    let long = items::info(id).tool.is_some() || items::info(id).dmg > 0 || crate::fish::rod_of(id).is_some() || matches!(id, items::STAFF | crate::icons::ROD_ICON | items::STICK);
    if items::info(id).bow {
        // 弓直直立著:弓背朝前、弦朝自己,手握在弓背中間
        let rot = Quat::from_rotation_y(roll) * Quat::from_rotation_x(wrist) * Quat::from_rotation_y(FRAC_PI_2) * Quat::from_rotation_z(FRAC_PI_4);
        return Transform { translation: hand - rot * Vec3::new(-0.1, 0.1, 0.0), rotation: rot, scale: Vec3::splat(0.82) };
    }
    if !long {
        return Transform { translation: hand + Vec3::new(0.0, 0.02, 0.18), rotation: Quat::from_rotation_y(-0.5 * side), scale: Vec3::splat(0.4) };
    }
    let e = if matches!(id, items::STAFF | crate::icons::ROD_ICON) { 0.75 } else { 0.35 } + wrist;
    let (tip, up) = (Vec3::new(0.0, e.sin(), e.cos()), Vec3::new(0.0, e.cos(), -e.sin()));
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let rot = Quat::from_mat3(&Mat3::from_cols((tip - up) * s, (tip + up) * s, Vec3::NEG_X));
    let size = 0.86;
    // 握的地方:小圖左下角往裡面一點
    let at = Vec3::new(-0.27, -0.27, 0.0) * size;
    Transform { translation: hand - rot * at, rotation: rot, scale: Vec3::splat(size) }
}

/// 0 → 1:從 a 到 b 之間平滑地變
fn ramp(q: f32, a: f32, b: f32) -> f32 {
    let k = ((q - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// 一個動作做到 q(0..1)的樣子。手:[往前舉是負的, 往外張](0 右手、1 左手);腳:往後是正的
fn act(code: u8, q: f32, t: f32, p: &mut Pose) -> Extra {
    let mut x = Extra::default();
    match code {
        SWING => {
            // 舉起來、劈下去、收回來
            let up = ramp(q, 0.0, 0.35) - ramp(q, 0.35, 0.65);
            let down = ramp(q, 0.35, 0.65) * (1.0 - ramp(q, 0.75, 1.0) * 0.5);
            p.arms[0] = [-0.75 - 1.5 * up - 0.15 * down, 0.05 - 0.25 * down];
            x.yaw = 0.18 * down - 0.16 * up;
            x.lean = 0.08 * down;
            x.wrist = 0.35 * up - 1.0 * down;
        }
        SHOOT => bow(p, &mut x, q, 0.0, p.head[1]),
        EAT => {
            p.arms[0] = [-2.0 + (t * 22.0).sin() * 0.12, -0.5];
            p.head[1] = 0.1;
        }
        FISH => {
            p.arms = [[-1.05 + (t * 1.6).sin() * 0.05, -0.2], [-0.95 + (t * 1.6).sin() * 0.05, -0.4]];
            x.wrist = 0.1;
        }
        MAP => {
            // 雙手攤開,低頭看,偶爾左右看一下
            p.arms = [[-1.12, 0.06], [-1.12, 0.06]];
            p.head = [(t * 0.8).sin() * 0.22, -0.55, 0.0];
            p.legs = [0.0; 2];
        }
        BOOK => {
            p.arms = [[-1.15, -0.28], [-1.15, -0.28]];
            p.head = [(t * 1.7).sin() * 0.12, -0.5, 0.0];
            p.legs = [0.0; 2];
        }
        RUMMAGE => {
            // 彎下腰,兩手輪流翻
            let s = (t * 7.0).sin();
            p.arms = [[-0.95 + s * 0.28, -0.12], [-0.95 - s * 0.28, -0.12]];
            p.head = [(t * 1.3).sin() * 0.15, -0.4, 0.0];
            p.legs = [0.0; 2];
            x.lean = 0.22;
        }
        _ => cast((code - CAST0) as usize, q, t, p, &mut x),
    }
    x
}

/// 側身拉弓:左手往前伸直,右手往後拉,放開時彈一下。aim:往上抬多少
fn bow(p: &mut Pose, x: &mut Extra, q: f32, recoil: f32, aim: f32) {
    let aim = aim.clamp(-0.7, 1.2);
    let pull = ramp(q, 0.0, 0.12);
    let snap = ramp(q, 0.12, 0.2) * (1.0 - ramp(q, 0.3, 0.8));
    x.yaw = -0.95;
    p.head[0] = 0.95;
    p.arms[1] = [-FRAC_PI_2 - aim, 0.95];
    p.arms[0] = [-FRAC_PI_2 - aim * 0.4, -0.6 + 1.7 * pull + 0.55 * snap];
    p.legs = [0.3, -0.35];
    x.lean = -0.08 * snap * recoil;
    x.wrist = FRAC_PI_2;
}

fn cast(k: usize, q: f32, t: f32, p: &mut Pose, x: &mut Extra) {
    // 沿著手臂伸出去(刀尖、杖頭朝外)
    let along = -FRAC_PI_2 - 0.35;
    // 出手 → 停一下 → 收回
    let hit = ramp(q, 0.0, 0.18);
    let back = 1.0 - ramp(q, 0.7, 1.0);
    match k {
        // 刀伸到外面,整個人轉一圈半收在正面
        rpg::WHIRL => {
            x.yaw = -TAU * (1.0 - (1.0 - q).powf(1.8));
            p.arms = [[-0.25, 1.5], [0.35, 1.0]];
            p.legs = [0.35, -0.35];
            x.drop = 0.1 * back;
            x.wrist = along;
        }
        // 身體壓低,刀往前刺,兩腳飛快地跑
        rpg::CHARGE => {
            let s = (t * 26.0).sin();
            p.arms = [[-1.65, -0.1], [0.95, 0.25]];
            p.legs = [s * 0.9, -s * 0.9];
            p.head[1] = 0.35;
            x.lean = 0.5 * back;
            x.drop = 0.12 * back;
            x.wrist = along;
        }
        // 舉刀仰天大吼,左手握拳往外
        rpg::ROAR => {
            let shake = (t * 38.0).sin() * 0.05 * back;
            p.arms = [[-2.95 + shake, 0.15], [-0.5, 1.0 + shake]];
            p.head[1] = 0.6 * hit;
            p.legs = [0.18, -0.18];
            x.lean = -0.16 * back;
            x.wrist = along;
        }
        // 蹲低,刀豎在身前擋著
        rpg::WALL => {
            p.arms = [[-1.4, -0.45], [-1.3, -0.4]];
            p.legs = [0.45, -0.45];
            x.drop = 0.16 * back;
            x.lean = 0.12 * back;
            x.wrist = 0.0;
        }
        // 連放三下
        rpg::TRI => bow(p, x, (q * 3.0).fract() * if q < 1.0 { 1.0 } else { 0.0 }, 1.0, p.head[1]),
        rpg::PIERCE => {
            bow(p, x, q, 3.0, p.head[1]);
            x.drop = 0.12 * back;
            p.legs = [0.55, -0.45];
        }
        // 朝天上射
        rpg::RAIN => {
            bow(p, x, (q * 2.0).fract() * if q < 1.0 { 1.0 } else { 0.0 }, 1.0, 1.05);
            x.lean = -0.12 * back;
        }
        // 右手遮在眼睛上,左右看遠方
        rpg::EAGLE => {
            p.arms = [[-2.35, -0.5], [-0.25, 0.25]];
            p.head = [(q * TAU).sin() * 0.55, 0.12, 0.0];
            x.lean = 0.08 * back;
        }
        // 杖往前一推
        rpg::FIRE => {
            let push = ramp(q, 0.0, 0.14);
            p.arms = [[-1.0 - 0.6 * push, -0.05], [0.7 * push, 0.35]];
            p.legs = [0.35, -0.4];
            x.yaw = 0.35 * push * back;
            x.lean = 0.14 * push * back;
            x.wrist = along * push;
        }
        // 雙手把杖舉過頭,流星落地的時候用力砸下來
        rpg::METEOR => {
            let slam = ramp(q, 0.5, 0.64);
            p.arms = [[-2.9 + 2.05 * slam, -0.1], [-2.8 + 1.9 * slam, -0.25]];
            p.head[1] = 0.6 * (1.0 - slam) - 0.2 * slam;
            x.lean = (-0.14 + 0.5 * slam) * back;
            x.drop = 0.1 * slam * back;
            x.wrist = 0.2 - 0.7 * slam;
        }
        // 雙手慢慢捧起來
        rpg::HEAL => {
            let up = ramp(q, 0.05, 0.7);
            p.arms = [[-0.8 - 1.5 * up, 0.25], [-0.8 - 1.5 * up, 0.25]];
            p.head[1] = 0.45 * up;
            x.drop = -0.1 * up * back;
            x.wrist = 0.2 + 1.0 * up;
        }
        // 杖插在身前,左手往前擋
        rpg::WARD => {
            p.arms = [[-0.95, -0.15], [-FRAC_PI_2, -0.12]];
            p.legs = [0.3, -0.3];
            x.drop = 0.1 * back;
            x.wrist = -0.1;
        }
        // 小龍:兩手高舉往後仰,再一起往前放
        rpg::DRAKE => {
            let throw = ramp(q, 0.3, 0.5);
            p.arms = [[-3.0 + 1.5 * throw, 0.35], [-3.0 + 1.5 * throw, 0.35]];
            p.head[1] = 0.55 * (1.0 - throw);
            p.legs = [0.35 * throw, -0.35 * throw];
            x.lean = (-0.22 + 0.42 * throw) * back;
            x.wrist = along * throw;
        }
        // 狐狸:兩手舉到頭上比成耳朵,歪一下頭,再一起往前甩
        rpg::FOX => {
            let ears = ramp(q, 0.0, 0.18);
            let throw = ramp(q, 0.5, 0.68);
            let tilt = (ramp(q, 0.15, 0.3) - ramp(q, 0.42, 0.52)) * 0.32;
            let up = -2.95 * ears + 1.45 * throw;
            p.arms = [[up, -0.2 + 0.1 * throw], [up, -0.2 + 0.1 * throw]];
            p.head = [0.0, -0.2 * throw, tilt];
            p.legs = [0.28 * throw, -0.28 * throw];
            x.lean = 0.2 * throw * back;
        }
        // 狗群:左手放嘴邊吹口哨,右手的杖由下往上掃一大圈
        rpg::PACK => {
            let sweep = ramp(q, 0.15, 0.65);
            p.arms = [[0.7 - 3.3 * sweep, 0.75], [-1.88, -0.68]];
            p.head[1] = 0.22;
            p.legs = [-0.3, 0.3];
            x.yaw = (0.45 - 0.8 * sweep) * back;
            x.lean = -0.08 * back;
            x.wrist = along * 0.8;
        }
        // 狗:左手在胸前結印,右手的杖往前一點
        _ => {
            let point = ramp(q, 0.12, 0.32);
            p.arms = [[-2.6 + 1.35 * point, 0.05], [-1.25, -0.6]];
            p.head[1] = -0.25 * point;
            p.legs = [0.25, -0.3];
            x.drop = 0.12 * point * back;
            x.lean = 0.12 * point * back;
            x.wrist = along * point * 0.8;
        }
    }
}

/// 跳起來、往下掉的樣子(連線沒有傳,看腳下有沒有東西就知道)
#[derive(Clone, Copy, Default)]
pub struct Hop {
    /// 離地幾秒
    t: f32,
    /// 縮腳縮到幾分、剛落地蹲下幾分
    k: f32,
    land: f32,
}
impl Hop {
    /// 上半格、走樓梯、飛和游泳不算
    pub fn airborne(w: &crate::world::World, pos: [f32; 3], fly: bool) -> bool {
        use crate::physics::{Player, floor_near, in_water};
        !fly && !floor_near(w, pos, 0.55) && !in_water(w, &Player::new(pos))
    }
    pub fn step(&mut self, air: bool, dt: f32) {
        if air {
            self.t += dt;
        } else {
            if self.t > 0.1 {
                self.land = 1.0;
            }
            self.t = 0.0;
        }
        self.land = (self.land - dt * 4.0).max(0.0);
        self.k += ((self.t > 0.1) as u8 as f32 - self.k) * (dt * 14.0).min(1.0);
    }
    /// 兩手張開一點(手上有動作的話,動作會蓋過去)
    pub(crate) fn arms(&self, p: &mut Pose) {
        for a in &mut p.arms {
            a[0] -= 0.35 * self.k;
            a[1] += 0.5 * self.k;
        }
    }
    /// 縮腳;回傳身體要低多少
    pub(crate) fn legs(&self, p: &mut Pose) -> f32 {
        let crouch = self.land * (1.0 - 0.6 * self.k);
        for (l, up) in p.legs.iter_mut().zip([-0.75, 0.5]) {
            *l += (up - *l) * self.k;
            *l += up * 0.5 * crouch;
        }
        0.1 * crouch
    }
}

/// 被打倒:往後倒下、躺平,再消失。t:倒下幾秒。回傳(往後轉多少、抬高多少、還看不看得到)
pub fn knocked(t: f32) -> (f32, f32, bool) {
    let k = (t / 0.5).clamp(0.0, 1.0);
    let k = k * k;
    (-FRAC_PI_2 * k, 0.17 * k, t < 1.2)
}

// ---- 手上的東西:16×16 的小圖,每個像素變成一小塊,薄薄一片 ----

/// 誰的東西(自己是 ME)
pub const ME: u32 = u32::MAX;
#[derive(Component)]
pub struct Prop {
    pub who: u32,
    id: Id,
}
impl Prop {
    /// 掛在身體底下,先不畫,等知道手上是什麼
    pub fn new(who: u32, mat: Handle<CharMaterial>) -> impl Bundle {
        (Prop { who, id: 0 }, Mesh3d(Handle::default()), MeshMaterial3d(mat), Transform::default(), Visibility::Hidden)
    }
}

#[derive(Resource, Default)]
pub struct Props {
    /// 每個人這一幀手上的東西
    pub now: HashMap<u32, (Id, Transform)>,
    meshes: HashMap<Id, Handle<Mesh>>,
}

/// 照 `now` 擺;換了東西才換網格(每種東西只做一次)
pub fn draw(mut st: ResMut<Props>, icons: Res<crate::ui::Icons>, mut meshes: ResMut<Assets<Mesh>>, mut q: Query<(&mut Prop, &mut Mesh3d, &mut Transform, &mut Visibility)>) {
    let Props { now, meshes: made } = &mut *st;
    for (mut p, mut m, mut tf, mut vis) in &mut q {
        let Some(&(id, at)) = now.get(&p.who) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        if p.id != id {
            let h = match made.get(&id) {
                Some(h) => Some(h.clone()),
                None => match id {
                    MAP_PROP => Some(plate(&map_icon(), Some(&map_back()))),
                    BOOK_PROP => Some(plate(&book_icon(), Some(&book_back()))),
                    _ => icons.px.get(&id).map(|ic| plate(ic, None)),
                }
                .map(|m| made.entry(id).or_insert(meshes.add(m)).clone()),
            };
            m.0 = h.unwrap_or_default();
            p.id = id;
        }
        *tf = at;
        vis.set_if_neq(if m.0 == Handle::default() { Visibility::Hidden } else { Visibility::Inherited });
    }
    now.clear();
}

/// 地圖和書:正面朝自己的臉,遠的那邊翹起來(tilt 弧度,0 是直直立在面前)
fn reading(tilt: f32) -> Quat {
    Quat::from_rotation_x(tilt) * Quat::from_rotation_y(std::f32::consts::PI)
}

/// 小圖變成一片有厚度的東西(back:背面的圖,沒有就跟正面一樣):中心在原點,寬 1,每個不透明的像素一塊,只畫看得到的面
pub fn plate(ic: &Icon, back: Option<&Icon>) -> Mesh {
    let n = ic.size as i32;
    let on = |x: i32, y: i32| x >= 0 && y >= 0 && x < n && y < n && ic.rgba[((y * n + x) * 4 + 3) as usize] > 127;
    let (mut pos, mut nrm, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::<u32>::new());
    let s = 1.0 / n as f32;
    let d = 0.6 / 16.0;
    for y in 0..n {
        for x in 0..n {
            if !on(x, y) {
                continue;
            }
            let i = ((y * n + x) * 4) as usize;
            let (x0, y0) = (x as f32 * s - 0.5, 0.5 - (y + 1) as f32 * s);
            let (a, b) = (Vec3::new(x0, y0, -d), Vec3::new(x0 + s, y0 + s, d));
            let c = |i: usize| Vec3::new(if i & 1 > 0 { b.x } else { a.x }, if i & 2 > 0 { b.y } else { a.y }, if i & 4 > 0 { b.z } else { a.z });
            for (v, normal, open, light) in [
                ([4, 5, 7, 6], Vec3::Z, true, 1.0),
                ([1, 0, 2, 3], Vec3::NEG_Z, true, 1.0),
                ([5, 1, 3, 7], Vec3::X, !on(x + 1, y), 0.8),
                ([0, 4, 6, 2], Vec3::NEG_X, !on(x - 1, y), 0.8),
                ([6, 7, 3, 2], Vec3::Y, !on(x, y - 1), 0.95),
                ([0, 1, 5, 4], Vec3::NEG_Y, !on(x, y + 1), 0.7),
            ] {
                if !open {
                    continue;
                }
                // 背面從後面看,左右要反過來拿
                let (ic, i) = match back {
                    Some(b) if normal == Vec3::NEG_Z => (b, ((y * n + n - 1 - x) * 4) as usize),
                    _ => (ic, i),
                };
                let px = |k: usize| ic.rgba[i + k] as f32 / 255.0 * light;
                let lin = Color::srgb(px(0), px(1), px(2)).to_linear();
                let base = pos.len() as u32;
                for k in v {
                    pos.push(c(k).to_array());
                    nrm.push(normal.to_array());
                    col.push([lin.red, lin.green, lin.blue, 1.0]);
                }
                idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m
}

/// 照字畫 16×16:每個字一種顏色,沒有的字是空的
fn drawn(s: &str, ink: &[(char, u32)]) -> Icon {
    let mut rgba = vec![0; 16 * 16 * 4];
    for (y, l) in s.trim_matches('\n').lines().enumerate() {
        for (x, c) in l.chars().enumerate() {
            if let Some(&(_, v)) = ink.iter().find(|q| q.0 == c) {
                rgba[(y * 16 + x) * 4..][..4].copy_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
            }
        }
    }
    Icon { size: 16, rgba }
}

/// 攤開的地圖:和紙、綠地、河、朱紅的路線
fn map_icon() -> Icon {
    drawn(
        "
................
................
................
bppppppppppppppb
bpggppppwwpppgpb
bpgggpppwwppggpb
bppggrrpwwpgggpb
bpppprprrrppgppb
bppppppwwprrpppb
bpgppppwwpppxppb
bpggppwwppgpppgb
bppgppwwpgggppgb
bppppppppppppppb
................
................
................",
        &[('b', 0x7a4a2c), ('p', 0xecdcb4), ('g', 0x7fae5a), ('w', 0x5a94c8), ('r', 0xc8432e), ('x', 0x8a1f1a)],
    )
}

/// 翻開的書
fn book_icon() -> Icon {
    drawn(
        "
................
................
................
................
.cccccccccccccc.
.cppppppsppppppc
.cplllppspllllpc
.cppppppsppppppc
.cpllllpspllpppc
.cppppppsppppppc
.cplllppspllllpc
.cppppppsppppppc
.cccccccccccccc.
................
................
................",
        &[('c', 0x9c3a34), ('p', 0xf2e8cc), ('l', 0x8a7a62), ('s', 0xb8a888)],
    )
}
/// 地圖的背面:舊舊的和紙,中間一個朱印
fn map_back() -> Icon {
    drawn(
        "
................
................
................
bppppppppppppppb
bpdppppppppppdpb
bppppprrrrpppppb
bppdpprpprppdppb
bppppprrrrpppppb
bppppprpprppdppb
bpdppprrrrpppppb
bppppppppppppppb
bpppdppppppdpppb
bppppppppppppppb
................
................
................",
        &[('b', 0x7a4a2c), ('p', 0xdcc898), ('d', 0xc9b27e), ('r', 0xc8432e)],
    )
}

/// 書的封面(攤開從外面看):左邊封底、中間書背、右邊貼一條書名
fn book_back() -> Icon {
    drawn(
        "
................
................
................
................
.cccccccccccccc.
cccccccsscccccc.
cccccccssccwwwc.
cccccccssccwlwc.
cccccccssccwlwc.
cccccccssccwlwc.
cccccccssccwwwc.
cccccccsscccccc.
.cccccccccccccc.
................
................
................",
        &[('c', 0x9c3a34), ('s', 0x6e2622), ('w', 0xf2e8cc), ('l', 0x5a4636)],
    )
}
