//! 無名神社:浮在天上的一座島,整個世界一座,主線第七章要去的地方。前面是決鬥的圓形石台(中間一面冰做的鏡子),
//! 後面是神社,最裡面一座黑色的鳥居。一道石階從島邊一路排著朱紅鳥居往下,走到岸邊或水面。
//! 位置只看種子(`Gen::nameless`),跟 Boss 石台一樣有人走近才蓋(sites.rs),記在 arenas.txt(編號 `arena::SKY`)。
//! 誰先走到都看得到;鏡子裡的影子要接到第七章才會走出來(mob/shadow.rs)。

use crate::arena::{self, Arena};
use crate::block::*;
use crate::build;
use crate::sites::{self, Kind};
use crate::terrain::{Gen, OFF, WATER_LVL};
use crate::world::World;

/// 島面的高度(人站在上一格)
pub const F: i32 = 46;
/// 石階從離鏡子幾格的地方開始,每 RUN 格降一格
const STEP0: i32 = 15;
const RUN: i32 = 2;
/// 一路走到水面的石階有多長
pub const WATER_END: i32 = STEP0 + (F - WATER_LVL) * RUN;
/// 蓋的時候會動到多遠
pub const REACH: i32 = STEP0 + (F - WATER_LVL) * RUN + 6;
/// 神社那半邊的圓心和兩個圓的大小
const BACK: i32 = 22;
const RIM: f32 = 14.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// 鏡子(石台正中間)
    pub x: i32,
    pub z: i32,
    /// 石階往哪個方向下去(跟 `build::plan_at` 的方向一樣:0 往 −z、1 往 +x、2 往 +z、3 往 −x)
    pub r: u8,
    /// 石階走到離鏡子第幾格:碰到地面,或到水面(`WATER_END`)
    pub end: i32,
}

impl Spot {
    /// 自己的座標換成世界的:u 往石階那邊,v 往旁邊
    pub fn at(&self, u: i32, v: i32) -> [i32; 2] {
        let (ux, uz) = [(0, -1), (1, 0), (0, 1), (-1, 0)][self.r as usize & 3];
        [self.x + ux * u - uz * v, self.z + uz * u + ux * v]
    }
    /// 石階最底下
    pub fn foot(&self) -> [i32; 2] {
        self.at(self.end, 0)
    }
    /// 贏了影子之後,祠放在哪
    pub fn stone(&self) -> [i32; 3] {
        let [x, z] = self.at(-8, 4);
        [x, F + 1, z]
    }
    /// 從那座鳥居走出來站在哪
    pub fn back(&self) -> [i32; 2] {
        self.at(-(BACK + 8), 0)
    }
    /// 神社後面那座黑色的鳥居(腳踩的高度)
    pub fn gate(&self) -> [f32; 3] {
        let [x, z] = self.at(-(BACK + 12), 0);
        [x as f32 + 0.5, (F + 1) as f32, z as f32 + 0.5]
    }
    /// p 在島上或島邊(看 `far` 格內)
    pub fn near(&self, p: [f32; 3], far: f32) -> bool {
        (p[0] - self.x as f32).hypot(p[2] - self.z as f32) < far && p[1] > (F - 12) as f32
    }
}

/// 石階在第 u 格踩的那塊有多高
fn tread(u: i32) -> i32 {
    F - (u - STEP0) / RUN
}

/// 挑地方:底下是水、離村子和 Boss 石台夠遠、周圍的山不會撞到島,石階最好走得到岸上。
/// 近的先看,條件一項一項放寬,所以每張地圖都一定有
pub fn find(tg: &Gen, arenas: &[Option<[i32; 2]>; 5]) -> Spot {
    let h = |x: i32, z: i32| tg.height_g(x + OFF, z + OFF);
    let mut all: Vec<(i32, i32, i32)> = (-44..=44).flat_map(|j| (-44..=44).map(move |i| (i * 16, j * 16))).map(|(x, z)| (x * x + z * z, x, z)).filter(|c| (320 * 320..=700 * 700).contains(&c.0)).collect();
    all.sort_unstable();
    let clear = |x: i32, z: i32| {
        sites::near(tg.seed, arenas, x as f32, z as f32, 170.0).iter().all(|s| match s.kind {
            Kind::Dungeon => true,
            Kind::Arena(_) => (s.x - x).pow(2) + (s.z - z).pow(2) > 120 * 120,
            _ => false,
        })
    };
    // 島底下最高的地面(每 6 格看一次)
    let top = |x: i32, z: i32| (-6..=6).flat_map(|j| (-6..=6).map(move |i| (i * 6, j * 6))).map(|(a, b)| h(x + a, z + b)).max().unwrap_or(0);
    let wet = |x: i32, z: i32| [(0, 0), (9, 0), (-9, 0), (0, 9), (0, -9)].iter().all(|&(a, b)| h(x + a, z + b) < WATER_LVL - 1);
    // 石階往 r 走到哪:(離鏡子幾格, 是不是岸上)
    let down = |x: i32, z: i32, r: u8| {
        let s = Spot { x, z, r, end: 0 };
        let hit = (STEP0..WATER_END).find(|&u| {
            let [a, b] = s.at(u, 0);
            // 上一格石階踩得到這裡的地面(最多差一格)
            h(a, b) >= tread(u - 1) - 1
        });
        (hit.unwrap_or(WATER_END), hit.is_some_and(|u| u >= STEP0 + 12 * RUN))
    };
    for (water, high, shore) in [(true, F - 14, true), (true, F - 14, false), (false, F - 14, true), (false, F - 10, false), (false, 99, false)] {
        for &(_, x, z) in &all {
            if water && !wet(x, z) || !clear(x, z) || top(x, z) > high {
                continue;
            }
            let dirs = (0..4u8).map(|r| (r, down(x, z, r)));
            let best = if shore { dirs.filter(|d| d.1.1).min_by_key(|d| d.1.0) } else { dirs.max_by_key(|d| (d.1.1, d.1.0)) };
            if let Some((r, (u, _))) = best {
                return Spot { x, z, r, end: u };
            }
        }
    }
    Spot { x: 512, z: 512, r: 0, end: WATER_END }
}

/// 空的、或長著草木的格子才放(底下真的有人蓋了東西也不會動到)
fn free(b: u8) -> bool {
    matches!(b, AIR | WATER | TALL | SUSUKI | BAMBOO | WOOD | CEDAR) || leafy(b)
}

/// 蓋起來。w 要有 (s.x, s.z) 周圍 REACH 格的區塊
pub fn build(w: &mut World, s: &Spot) -> Arena {
    // 每一欄固定的亂數(島的邊緣、底下長短不齊)
    let noise = |u: i32, v: i32| {
        let mut k = (u as u32).wrapping_mul(0x8da6_b343) ^ (v as u32).wrapping_mul(0xd816_3841);
        k ^= k >> 13;
        k = k.wrapping_mul(0x5bd1_e995);
        ((k ^ k >> 15) & 1023) as f32 / 1023.0
    };
    let mut put = |u: i32, y: i32, v: i32, b: u8| {
        let [x, z] = s.at(u, v);
        if free(w.get(x, y, z)) {
            w.set(x, y, z, b);
        }
    };
    // ---- 島:兩個圓連在一起,越往中間越厚 ----
    for u in -(BACK + 16)..=16 {
        for v in -16..=16 {
            let n = noise(u, v);
            let r = RIM + n * 0.8;
            let d = ((u * u + v * v) as f32).sqrt().min((((u + BACK) * (u + BACK) + v * v) as f32).sqrt()) / r;
            if d > 1.0 {
                continue;
            }
            let thick = 2 + (7.0 * (1.0 - d * d) + n * 1.8) as i32;
            for k in 0..=thick {
                put(u, F - k, v, match k {
                    0 => GRASS,
                    1 | 2 => DIRT,
                    _ => STONE,
                });
            }
        }
    }
    // ---- 往下的石階:三格寬,每十格一座鳥居 ----
    for u in STEP0..s.end {
        let y = tread(u);
        for v in -1..=1 {
            put(u, y, v, PAVING);
            // 頭上的樹清掉
            (y + 1..=y + 3).for_each(|y| put(u, y, v, AIR));
        }
        if (u - STEP0) % 10 == 3 {
            torii(&mut put, u, y, LACQUER, 1);
        }
    }
    // 走到水面的:一塊平台,踩得上來;走到岸上的:前面幾格的樹也清掉
    for u in s.end..s.end + 5 {
        for v in -2..=2 {
            if s.end == WATER_END {
                put(u, WATER_LVL, v, PAVING);
            } else {
                (tread(s.end)..=tread(s.end) + 4).for_each(|y| put(u, y, v, AIR));
            }
        }
    }
    // ---- 以下在島面上,可以換掉草地 ----
    let mut set = |u: i32, y: i32, v: i32, b: u8| {
        let [x, z] = s.at(u, v);
        w.set(x, y, z, b);
    };
    for u in -10..=STEP0 {
        for v in -10..=10 {
            let d = ((u * u + v * v) as f32).sqrt();
            if d <= 10.5 {
                set(u, F, v, if (5.5..6.5).contains(&d) || d <= 2.5 { GRAVEL } else { PAVING });
                if d > 9.5 && u.abs() > 1 && v.abs() > 1 {
                    set(u, F + 1, v, PLASTER);
                }
            } else if u > 0 && v.abs() <= 1 {
                set(u, F, v, PAVING);
            }
        }
    }
    for (u, v) in [(6, 6), (6, -6), (-6, 6), (-6, -6)] {
        set(u, F + 1, v, LACQUER);
        set(u, F + 2, v, LACQUER);
        set(u, F + 3, v, TOURO);
    }
    // 鏡子:石台上兩格冰,四個角石燈籠
    for u in -1..=1i32 {
        for v in -1..=1i32 {
            set(u, F + 1, v, PAVING);
            if u != 0 && v != 0 {
                set(u, F + 2, v, TOURO);
            }
        }
    }
    set(0, F + 2, 0, ICE);
    set(0, F + 3, 0, ICE);
    // 櫻花樹
    for (u, v) in [(9, 9), (9, -9), (-16, 11), (-16, -11), (-27, 11), (-27, -11)] {
        for y in 1..=4 {
            set(u, F + y, v, WOOD);
        }
        for (a, b, c) in (-2..=2i32).flat_map(|a| (-2..=2i32).flat_map(move |b| (0..=3i32).map(move |c| (a, b, c)))) {
            let round = a * a + b * b + (c - 1) * (c - 1) * 2;
            if round <= 6 && !(a == 0 && b == 0 && c < 2) {
                set(u + a, F + 3 + c, v + b, BLOOM0);
            }
        }
    }
    // 島邊的第一座鳥居,和神社後面那座黑色的
    torii(&mut set, STEP0 - 1, F, LACQUER, 2);
    torii(&mut set, -(BACK + 12), F, BASALT, 2);
    // ---- 神社:市集那張藍圖的樣子,正面朝石台 ----
    let [ax, az] = s.at(-12, 0);
    build::apply_plan(w, &build::build_plan(3, ax, F + 1, az, s.r));
    Arena { r: arena::SKY, a: [s.x, F + 2, s.z], w: arena::SMALL }
}

/// 橫跨石階的一座鳥居:柱子在兩邊,腳下是 y。big:高幾格
fn torii(put: &mut dyn FnMut(i32, i32, i32, u8), u: i32, y: i32, b: u8, big: i32) {
    let h = 3 + big;
    for v in [-2, 2] {
        for k in 0..=h {
            put(u, y + k, v, b);
        }
    }
    for v in -2..=2 {
        if big > 1 {
            put(u, y + h - 1, v, b);
        }
        put(u, y + h + 1, v, b);
    }
    for v in -3..=3 {
        put(u, y + h + 2, v, SLAB_ROOF);
    }
}
