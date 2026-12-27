//! 住戶(folk.rs)畫在畫面上:跟村民一樣是 people.rs 的方塊人,七種樣子的衣服和頭髮在這裡。
//! 走路時手腳前後擺,你走近就看著你、揮揮手,晚上坐在被褥上打瞌睡。頭上的名字也在這裡。

use std::collections::HashMap;

use bevy::prelude::*;

use crate::folk::{self, DWELL0, Folks, Job, Who};
use crate::mobview::{CharMaterial, CharUniform, set_char, torch_add};
use crate::people::{BODY, EYES, Pose, bake, wrap};
use crate::ui::{Inv, UiFont};
use crate::{Me, Stage};

/// 婆婆(5):長到腳踝的和服、腰帶和背後的結、圍裙、腦後的髮髻和髮簪
const GRANNY: [[f32; 8]; 7] = [
    [-0.26, 0.08, -0.17, 0.26, 0.8, 0.17, 0.0, 0.0],
    [-0.255, 0.92, -0.145, 0.255, 1.1, 0.145, 4.0, 0.0],
    [-0.1, 0.88, -0.23, 0.1, 1.12, -0.145, 4.0, 0.0],
    [-0.19, 0.3, 0.17, 0.19, 0.94, 0.19, 5.0, 0.0],
    [-0.11, 1.68, -0.37, 0.11, 1.88, -0.21, 3.0, 5.0],
    [-0.18, 1.79, -0.31, 0.18, 1.815, -0.28, 9.0, 5.0],
    [-0.245, 1.7, -0.245, 0.245, 1.85, 0.2, 3.0, 5.0],
];
/// 男孩(6):甚平的下襬、蓬蓬的頭髮、頭頂綁一小撮
const BOY: [[f32; 8]; 4] = [
    [-0.255, 0.58, -0.145, 0.255, 0.8, 0.145, 0.0, 0.0],
    [-0.255, 1.62, -0.265, 0.255, 1.88, 0.19, 3.0, 5.0],
    [-0.055, 1.88, -0.12, 0.055, 1.92, -0.01, 5.0, 5.0],
    [-0.08, 1.92, -0.145, 0.08, 2.02, 0.015, 3.0, 5.0],
];
/// 女孩(7):到小腿的和服、寬腰帶和大大的蝴蝶結、瀏海、兩邊的髮束和髮圈
const GIRL: [[f32; 8]; 10] = [
    [-0.26, 0.2, -0.17, 0.26, 0.8, 0.17, 0.0, 0.0],
    [-0.255, 0.9, -0.145, 0.255, 1.12, 0.145, 4.0, 0.0],
    [-0.24, 0.92, -0.24, -0.04, 1.2, -0.145, 4.0, 0.0],
    [0.04, 0.92, -0.24, 0.24, 1.2, -0.145, 4.0, 0.0],
    [-0.25, 1.58, -0.26, 0.25, 1.87, 0.2, 3.0, 5.0],
    [-0.24, 1.7, 0.2, 0.24, 1.87, 0.255, 3.0, 5.0],
    [-0.37, 1.34, -0.13, -0.25, 1.66, 0.03, 3.0, 5.0],
    [0.25, 1.34, -0.13, 0.37, 1.66, 0.03, 3.0, 5.0],
    [-0.35, 1.66, -0.12, -0.24, 1.72, 0.02, 5.0, 5.0],
    [0.24, 1.66, -0.12, 0.35, 1.72, 0.02, 5.0, 5.0],
];
/// 木匠(8):半纏的下襬、工具腰帶、腰上的槌子、頭上綁的手巾和額頭的結、耳朵上的鉛筆
const CARPENTER: [[f32; 8]; 7] = [
    [-0.26, 0.5, -0.15, 0.26, 0.76, 0.15, 0.0, 0.0],
    [-0.265, 0.76, -0.155, 0.265, 0.84, 0.155, 7.0, 0.0],
    [0.265, 0.42, -0.02, 0.305, 0.8, 0.02, 9.0, 0.0],
    [0.24, 0.8, -0.07, 0.33, 0.89, 0.07, 8.0, 0.0],
    [-0.245, 1.67, -0.245, 0.245, 1.745, 0.245, 5.0, 5.0],
    [0.04, 1.69, 0.245, 0.17, 1.8, 0.28, 5.0, 5.0],
    [-0.255, 1.6, -0.08, -0.23, 1.625, 0.14, 4.0, 5.0],
];
/// 巫女(9):緋袴、寬袖口、長頭髮(後面、臉旁兩撮、綁起來的一束和和紙)、頭上的紅白髮飾
const MIKO: [[f32; 8]; 11] = [
    [-0.28, 0.05, -0.18, 0.28, 0.88, 0.18, 4.0, 0.0],
    [-0.06, 0.62, 0.18, 0.06, 0.9, 0.2, 4.0, 0.0],
    [-0.49, 0.8, -0.17, -0.235, 1.02, 0.15, 5.0, 3.0],
    [0.235, 0.8, -0.17, 0.49, 1.02, 0.15, 5.0, 4.0],
    [-0.245, 1.3, -0.27, 0.245, 1.86, -0.14, 3.0, 5.0],
    [-0.245, 1.72, -0.14, 0.245, 1.86, 0.25, 3.0, 5.0],
    [-0.25, 1.16, 0.12, -0.18, 1.74, 0.25, 3.0, 5.0],
    [0.18, 1.16, 0.12, 0.25, 1.74, 0.25, 3.0, 5.0],
    [-0.1, 0.72, -0.27, 0.1, 1.24, -0.16, 3.0, 5.0],
    [-0.11, 1.22, -0.285, 0.11, 1.32, -0.15, 8.0, 5.0],
    [-0.12, 1.86, -0.02, 0.12, 1.92, 0.12, 8.0, 5.0],
];
/// 僧人(10):長袍、脖子後面的念珠(斜披的袈裟和胸前的念珠畫在身上)、右手掛著的一小串
const MONK: [[f32; 8]; 3] = [
    [-0.265, 0.06, -0.17, 0.265, 0.8, 0.17, 0.0, 0.0],
    [-0.2, 1.31, -0.155, 0.2, 1.365, 0.145, 8.0, 0.0],
    [-0.39, 0.62, 0.1, -0.33, 0.8, 0.135, 8.0, 3.0],
];
/// 擺攤的老闆(11):半纏的下襬、圍裙和口袋裡的毛巾、頭上綁的毛巾和旁邊的結
const VENDOR: [[f32; 8]; 6] = [
    [-0.26, 0.5, -0.15, 0.26, 0.76, 0.15, 0.0, 0.0],
    [-0.265, 0.76, -0.155, 0.265, 0.82, 0.155, 7.0, 0.0],
    [-0.2, 0.36, 0.155, 0.2, 0.8, 0.175, 5.0, 0.0],
    [0.09, 0.42, 0.175, 0.17, 0.62, 0.19, 5.0, 0.0],
    [-0.245, 1.67, -0.245, 0.245, 1.74, 0.245, 5.0, 5.0],
    [-0.3, 1.66, -0.06, -0.245, 1.78, 0.06, 5.0, 5.0],
];

/// 搬來住的人(12):長袍、腰帶、背後的木箱和捲起來的毯子、綁成一束的頭髮
const LODGER: [[f32; 8]; 7] = [
    [-0.262, 0.1, -0.165, 0.262, 0.8, 0.165, 0.0, 0.0],
    [-0.268, 0.86, -0.155, 0.268, 0.98, 0.155, 7.0, 0.0],
    [-0.2, 0.78, -0.42, 0.2, 1.28, -0.155, 9.0, 0.0],
    [-0.22, 1.28, -0.44, 0.22, 1.32, -0.155, 7.0, 0.0],
    [-0.25, 1.32, -0.4, 0.25, 1.46, -0.22, 0.0, 0.0],
    [-0.245, 1.62, -0.25, 0.245, 1.87, 0.12, 3.0, 5.0],
    [-0.09, 1.86, -0.17, 0.09, 2.0, 0.02, 3.0, 5.0],
];

/// 這種樣子身上多的那幾塊(people::look_parts 用)
pub(crate) fn parts(look: u8) -> &'static [[f32; 8]] {
    match look {
        5 => &GRANNY[..],
        6 => &BOY[..],
        7 => &GIRL[..],
        8 => &CARPENTER[..],
        9 => &MIKO[..],
        10 => &MONK[..],
        11 => &VENDOR[..],
        12 => &LODGER[..],
        _ => &[],
    }
}
pub(crate) fn ours(look: u8) -> bool {
    (5..=12).contains(&look)
}

fn hash(x: f32, y: f32, z: f32) -> f32 {
    let h = (x * 127.1 + y * 311.7 + z * 74.7).sin() * 43758.547;
    h - h.floor()
}
fn mul(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| v * k)
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

const SKIN: [f32; 3] = [0.93, 0.76, 0.6];
const RED: [f32; 3] = [0.78, 0.16, 0.14];
const WHITE: [f32; 3] = [0.95, 0.94, 0.91];
const SAFFRON: [f32; 3] = [0.88, 0.5, 0.16];

/// 衣服的顏色(每種樣子三種,照 Who.col 選)
fn cloth(look: u8, col: usize) -> [f32; 3] {
    if look == 12 {
        // 藥師、裁縫、畫師、茶師、樂師、旅人
        return [[0.33, 0.45, 0.33], [0.62, 0.3, 0.42], [0.25, 0.27, 0.34], [0.52, 0.47, 0.32], [0.36, 0.3, 0.56], [0.3, 0.42, 0.55]][col % 6];
    }
    const C: [[[f32; 3]; 3]; 7] = [
        [[0.45, 0.39, 0.54], [0.36, 0.46, 0.39], [0.55, 0.35, 0.33]],
        [[0.26, 0.45, 0.68], [0.36, 0.58, 0.34], [0.8, 0.52, 0.2]],
        [[0.9, 0.38, 0.45], [0.95, 0.62, 0.3], [0.6, 0.44, 0.8]],
        [[0.17, 0.26, 0.46], [0.2, 0.39, 0.35], [0.36, 0.24, 0.2]],
        [[0.95, 0.94, 0.91]; 3],
        [[0.24, 0.22, 0.25]; 3],
        [[0.72, 0.2, 0.17], [0.16, 0.32, 0.55], [0.22, 0.46, 0.3]],
    ];
    C[(look as usize - 5).min(6)][col % 3]
}
fn hair(look: u8) -> [f32; 3] {
    match look {
        5 => [0.8, 0.79, 0.78],
        6 => [0.24, 0.16, 0.11],
        7 => [0.2, 0.13, 0.1],
        8 => [0.17, 0.14, 0.12],
        _ => [0.11, 0.095, 0.11],
    }
}

/// 一格的顏色(參數跟 people::paint 一樣;眼睛不在這裡)
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint(c: usize, look: u8, col: usize, part: usize, p: Vec3, n: Vec3, a: Vec3, b: Vec3) -> [f32; 3] {
    let size = b - a;
    let f = (p - a) / size.max(Vec3::splat(1e-4));
    let (front, back, top) = (n.z > 0.5, n.z < -0.5, n.y > 0.5);
    let sc = cloth(look, col);
    let hr = hair(look);
    let grain = |k: f32, s: f32| hash((p.x * k).floor(), (p.y * k).floor() + s, (p.z * k).floor());
    // 花紋:女孩的小花、婆婆的細條紋、男孩的十字絣
    let pattern = |base: [f32; 3]| -> [f32; 3] {
        let side = if n.x.abs() > 0.5 { p.z } else { p.x };
        match look {
            5 if ((side * 26.0).floor() as i32).rem_euclid(3) == 0 => mul(base, 0.88),
            6 => {
                let (u, v) = ((side * 11.0).rem_euclid(1.0), (p.y * 11.0).rem_euclid(1.0));
                let cross = (u - 0.5).abs() < 0.13 && (v - 0.5).abs() < 0.32 || (v - 0.5).abs() < 0.13 && (u - 0.5).abs() < 0.32;
                if cross { mix(base, WHITE, 0.55) } else { base }
            }
            7 => {
                let (gx, gy) = ((side * 7.0).floor(), (p.y * 7.0).floor());
                let (u, v) = ((side * 7.0).rem_euclid(1.0) - 0.5, (p.y * 7.0).rem_euclid(1.0) - 0.5);
                if hash(gx, gy, 4.0) < 0.42 && u.hypot(v) < 0.3 { if u.hypot(v) < 0.1 { [0.98, 0.84, 0.36] } else { mix(base, WHITE, 0.72) } } else { base }
            }
            _ => base,
        }
    };
    match c {
        // 頭
        1 if part == 5 => {
            let fy = f.y;
            if look == 10 {
                // 光頭:剃得青青的
                let shaved = top || (fy > 0.72 && !front) || (front && fy > 0.86);
                if shaved {
                    return mix(SKIN, [0.6, 0.6, 0.62], 0.16);
                }
            } else {
                let is_hair = top || back || if front { fy > 0.84 } else { f.z < 0.55 || fy > 0.66 };
                if is_hair {
                    return mul(hr, 0.88 + 0.18 * grain(30.0, 0.0));
                }
            }
            if front {
                // 婆婆的皺紋、木匠的鬍渣、孩子臉紅一點
                if look == 5 && ((0.3..0.34).contains(&fy) || (0.7..0.73).contains(&fy)) && (0.22..0.78).contains(&f.x) && (f.x - 0.5).abs() > 0.12 {
                    return mul(SKIN, 0.86);
                }
                if look == 8 && fy < 0.24 && hash((p.x * 60.0).floor(), (p.y * 60.0).floor(), 1.0) < 0.5 {
                    return mix(SKIN, [0.4, 0.33, 0.28], 0.4);
                }
                if (0.2..0.38).contains(&fy) && (f.x < 0.26 || f.x > 0.74) {
                    return mix(SKIN, [0.95, 0.5, 0.45], if matches!(look, 6 | 7) { 0.45 } else { 0.22 });
                }
                // 嘴巴
                if (0.14..0.19).contains(&fy) && (f.x - 0.5).abs() < 0.09 {
                    return [0.66, 0.4, 0.34];
                }
            }
            SKIN
        }
        1 => SKIN,
        // 衣服
        0 => {
            let y = p.y;
            // 手:長袖到手腕;男孩短袖
            if part == 3 || part == 4 {
                let cut = if look == 6 { 1.12 } else { 0.86 };
                if y < cut - 0.02 {
                    return SKIN;
                }
                return if y < cut + 0.025 { mul(sc, 0.72) } else { pattern(sc) };
            }
            if part == 2 {
                // 僧人胸前的念珠:一顆一顆排成 U 字
                if look == 10 && front && y > 1.0 {
                    let t = ((1.33 - y) / 0.3).clamp(0.0, 1.0);
                    let w = 0.15 * (1.0 - t * t).sqrt();
                    if (p.x.abs() - w).abs() < 0.024 || (y < 1.055 && p.x.abs() < 0.07) {
                        return mul([0.42, 0.22, 0.12], if ((y * 48.0).floor() as i32 + (p.x * 48.0).floor() as i32).rem_euclid(3) == 0 { 0.6 } else { 1.2 });
                    }
                }
                if front && y > 0.86 {
                    // 領口:左右交叉的 V 字,旁邊一條領子
                    let v = (y - 1.17) * 0.62;
                    let collar = match look {
                        8 | 11 => WHITE,
                        9 => RED,
                        10 => WHITE,
                        5 => [0.9, 0.87, 0.8],
                        _ => mix(sc, WHITE, 0.75),
                    };
                    if y > 1.17 && p.x.abs() < v {
                        return SKIN;
                    }
                    // 右邊的領子蓋過左邊:斜斜一條到腰帶
                    if y > 1.17 && p.x.abs() < v + 0.045 || !matches!(look, 8 | 11) && y <= 1.17 && (p.x + (1.17 - y) * 0.5 - 0.02).abs() < 0.026 {
                        return collar;
                    }
                    // 木匠的半纏:前面兩條白領子一路到底,裡面是深色的腹掛
                    if matches!(look, 8 | 11) {
                        let d = p.x.abs() - 0.075;
                        if d < 0.0 {
                            return [0.13, 0.14, 0.18];
                        }
                        if d < 0.035 {
                            return WHITE;
                        }
                    }
                }
                // 木匠背上的圓形家紋
                if matches!(look, 8 | 11) && back {
                    let r = p.x.hypot(p.y - 1.14);
                    if (0.075..0.11).contains(&r) || r < 0.03 {
                        return WHITE;
                    }
                }
                // 僧人的袈裟:從左肩斜斜蓋下來,一格一格的
                if look == 10 && (front || back || p.x > 0.0) {
                    let s = if back { -p.x } else { p.x };
                    let edge = if n.x.abs() > 0.5 { 1.0 } else { s + (y - 0.9) * 0.75 - 0.06 };
                    if edge > 0.0 {
                        let line = ((p.x * 9.0).rem_euclid(1.0) < 0.1) || ((y * 8.0).rem_euclid(1.0) < 0.1) || edge < 0.025;
                        return if line { mul(SAFFRON, 0.72) } else { SAFFRON };
                    }
                }
                return pattern(sc);
            }
            // 下襬、和服的裙子:前面一條開口,最下面深一點
            if front && (p.x - 0.03).abs() < 0.012 && matches!(look, 5 | 7 | 10 | 12) || f.y < 0.05 {
                return mul(sc, 0.72);
            }
            if look == 10 && front && p.x > 0.06 && f.y > 0.62 {
                return mul(SAFFRON, if (p.x * 9.0).rem_euclid(1.0) < 0.1 { 0.72 } else { 1.0 });
            }
            pattern(sc)
        }
        // 腳:和服的人畫成衣服的顏色,底下白襪和草鞋;男孩短褲光腳;木匠黑色的褲子和足袋
        2 => {
            let y = p.y;
            if n.y < -0.5 || y < 0.035 {
                return [0.5, 0.38, 0.22];
            }
            match look {
                6 => {
                    if y > 0.42 {
                        mul(sc, 0.8)
                    } else if (0.06..0.1).contains(&y) {
                        [0.55, 0.42, 0.26]
                    } else {
                        SKIN
                    }
                }
                8 | 11 => {
                    if y < 0.24 {
                        [0.12, 0.12, 0.15]
                    } else if (0.24..0.27).contains(&y) {
                        [0.6, 0.58, 0.54]
                    } else {
                        mul([0.23, 0.24, 0.29], 0.94 + 0.1 * grain(30.0, 1.0))
                    }
                }
                _ if y < 0.17 => mul(WHITE, 0.95),
                9 => mul(RED, 0.92),
                _ => mul(sc, 0.92),
            }
        }
        3 => {
            // 髮絲:直的細紋
            let s = hash(((p.x + p.z) * 34.0).floor(), (p.y * 9.0).floor(), 2.0);
            mul(hr, 0.86 + 0.2 * s)
        }
        4 => match look {
            // 腰帶
            5 => mul([0.62, 0.5, 0.3], if (f.y - 0.5).abs() < 0.08 && back == front { 0.7 } else { 0.95 + 0.08 * grain(24.0, 3.0) }),
            7 => {
                let base = [0.98, 0.82, 0.34];
                if (f.y - 0.5).abs() < 0.09 && !back { RED } else { mul(base, 0.92 + 0.1 * grain(24.0, 3.0)) }
            }
            // 鉛筆
            8 => {
                if f.z > 0.88 { [0.16, 0.15, 0.15] } else { [0.86, 0.62, 0.2] }
            }
            // 緋袴:直的褶子
            _ => {
                let side = if n.x.abs() > 0.5 { p.z } else { p.x };
                let k = (side * 15.0).rem_euclid(1.0);
                mul(RED, if k < 0.16 { 0.74 } else if k < 0.3 { 0.9 } else { 1.0 } * if f.y < 0.04 { 0.8 } else { 1.0 })
            }
        },
        5 => match look {
            // 圍裙:白的,邊上縫線、一個口袋
            5 => {
                let line = f.x < 0.05 || f.x > 0.95 || f.y < 0.04 || ((0.42..0.44).contains(&f.y) && (0.25..0.75).contains(&f.x));
                mul(WHITE, if line { 0.82 } else { 0.97 })
            }
            // 髮圈
            6 | 7 => RED,
            // 手巾:白底藍點
            8 | 11 => {
                let side = if n.x.abs() > 0.5 { p.z } else { p.x };
                if ((side * 20.0).floor() as i32 + (p.y * 30.0).floor() as i32).rem_euclid(4) == 0 { [0.35, 0.5, 0.75] } else { WHITE }
            }
            // 巫女的寬袖口:邊上一條紅線
            _ => {
                if f.y < 0.1 { RED } else { mul(WHITE, 0.97) }
            }
        },
        7 => mul([0.42, 0.27, 0.16], if front && p.x.abs() < 0.05 { 1.5 } else { 0.92 + 0.12 * grain(30.0, 5.0) }),
        8 => match look {
            // 槌子的鐵頭
            8 => mul([0.5, 0.52, 0.56], 0.9 + 0.15 * grain(40.0, 6.0)),
            // 和紙、髮飾:紅白
            9 => {
                if (0.38..0.62).contains(&f.y) || (f.x - 0.5).abs() < 0.1 { RED } else { WHITE }
            }
            // 念珠:一顆一顆
            _ => {
                let u = ((p.x + p.z) * 16.0).rem_euclid(1.0) - 0.5;
                let v = (p.y * 16.0).rem_euclid(1.0) - 0.5;
                let bead = u.hypot(v) < 0.42;
                mul([0.46, 0.25, 0.13], if bead { 1.15 } else { 0.55 })
            }
        },
        _ => [0.52, 0.36, 0.2],
    }
}

// ---- 畫在世界裡 ----

/// 一個住戶的身體。記著是照誰做的:世界換了(進朋友的房間)就重做
#[derive(Component)]
pub struct Body(usize, Who);
#[derive(Component)]
pub struct Limb(u8, usize);
#[derive(Component)]
pub struct Tag(usize);

/// Limb 的第幾組是眼睛
const LIDS: u8 = 6;

#[derive(Default)]
struct Anim {
    pose: Pose,
    near: bool,
    wave: f32,
    /// 眼睛閉起來
    shut: bool,
}

#[derive(Resource, Default)]
pub struct Looks {
    /// 每種樣子、衣服顏色、哪一組的網格:做一次就留著
    mesh: HashMap<(u8, usize, u8), Option<Handle<Mesh>>>,
    mats: HashMap<usize, Handle<CharMaterial>>,
    anim: HashMap<usize, Anim>,
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    (world, chunks, clock, terrain): (Res<crate::world::World>, Res<crate::Chunks>, Res<crate::Clock>, Res<crate::Terrain>),
    (story, folks, quests, farm): (Res<crate::Story>, Res<Folks>, Res<crate::village::Quests>, Res<crate::farm::Farm>),
    (inv, stage): (Res<Inv>, Res<Stage>),
    font: Res<UiFont>,
    mut looks: ResMut<Looks>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<CharMaterial>>,
    cam: Single<(&Camera, &GlobalTransform), With<Me>>,
    mut bodies: Query<(Entity, &Body, &mut Transform), (Without<Limb>, Without<Me>)>,
    mut limbs: Query<(&Limb, &mut Transform), (Without<Body>, Without<Me>)>,
    mut tags: Query<(Entity, &Tag, &mut Node, &mut Text, &mut TextColor, &mut Visibility), Without<Body>>,
) {
    let seed = terrain.0.seed;
    let who = |id: usize| folk::who(seed, &story.homes, id);
    let Looks { mesh, mats: lm, anim } = &mut *looks;
    // 收起來的、換了世界的:拿掉
    for (e, b, _) in &bodies {
        if folks.get(b.0).is_none() || who(b.0) != Some(b.1) {
            commands.entity(e).despawn();
            lm.remove(&b.0);
            anim.remove(&b.0);
        }
    }
    for (e, t, ..) in &tags {
        if !lm.contains_key(&t.0) {
            commands.entity(e).despawn();
        }
    }
    // 新來的:一幀做一個(第一次要把樣子烤成網格)
    if let Some((d, q)) = folks.list.iter().filter(|d| !lm.contains_key(&d.id)).find_map(|d| Some((d, who(d.id)?))) {
        let mat = mats.add(CharMaterial::new(false));
        lm.insert(d.id, mat.clone());
        let key = |g: u8| (q.look, q.col, g);
        if !mesh.contains_key(&key(0)) {
            let mut all: Vec<[f32; 8]> = BODY.to_vec();
            all.extend_from_slice(parts(q.look));
            for g in 0..6u8 {
                let m = bake(&all, q.look, q.col, g as f32).map(|m| meshes.add(m));
                mesh.insert(key(g), m);
            }
            // 眼睛自己一塊:眨眼、睡著時壓扁
            mesh.insert(key(LIDS), bake(&EYES, q.look, q.col, 5.0).map(|m| meshes.add(m)));
        }
        commands
            .spawn((Transform::from_translation(Vec3::from_array(d.p)).with_scale(Vec3::splat(q.size)), Visibility::Visible, Body(d.id, q)))
            .with_children(|c| {
                for g in 0..=LIDS {
                    if let Some(Some(m)) = mesh.get(&key(g)) {
                        c.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), Transform::default(), Limb(g, d.id)));
                    }
                }
            });
        commands.spawn((
            Text::new(""),
            font.tf(14.0),
            TextColor(Color::NONE),
            TextLayout::justify(Justify::Center),
            Node { position_type: PositionType::Absolute, width: px(160), ..default() },
            Visibility::Hidden,
            crate::theme::BEHIND,
            Tag(d.id),
        ));
    }
    let (camera, ctf) = cam.into_inner();
    let eye = ctf.translation();
    let t = time.elapsed_secs() % 3600.0;
    let dt = time.delta_secs().min(0.1);
    let sleep = folk::bedtime(clock.tod);
    for (_, b, mut tf) in &mut bodies {
        let (Some(d), q) = (folks.get(b.0), b.1) else { continue };
        let an = anim.entry(b.0).or_default();
        let [x, y, z] = d.p;
        let (dx, dz) = (eye.x - x, eye.z - z);
        let d2 = dx * dx + dz * dz;
        let talk = inv.open && inv.page == crate::jobs::Page::Talk(DWELL0 + b.0);
        let asleep = d.sit && sleep;
        // 你走近(5 格):看著你,揮一次手;走遠(9 格)才不看
        if !an.near && !asleep && (d2 < 25.0 || talk) {
            an.near = true;
            an.wave = if talk { 0.0 } else { 1.6 };
        } else if an.near && (asleep || d2 > 81.0 && !talk) {
            an.near = false;
        }
        an.wave = (an.wave - dt).max(0.0);
        let ph = b.0 as f32 * 1.7;
        // 和服的人步伐小
        let k = if matches!(q.look, 5 | 7 | 9 | 10) { 0.36 } else { 0.72 };
        let s = d.ws.sin() * d.amp;
        let sway = (t * 1.6 + ph).sin() * 0.05;
        let mut tg = Pose {
            legs: [s * k, -s * k],
            arms: [[sway - s * k, 0.06], [-sway + s * k, 0.06]],
            bob: (t * 1.8 + ph).sin() * 0.012,
            ..default()
        };
        if an.near {
            let up = (eye.y - (y + 1.6 * q.size)).atan2(d2.sqrt().max(0.5)).clamp(-0.4, 0.6);
            tg.head = [wrap(dx.atan2(dz) - d.a).clamp(-1.1, 1.1), up, 0.0];
        }
        if d.sit {
            // 坐著:腿往前伸,手放在腿上;睡著了頭一點一點的
            tg.legs = [-1.5, -1.5];
            tg.arms = [[-0.75, -0.06], [-0.75, -0.06]];
            if asleep {
                tg.head = [0.0, -0.42 + (t * 0.9 + ph).sin() * 0.14, 0.12];
                tg.bob = (t * 1.1 + ph).sin() * 0.02;
            }
        }
        if talk && !asleep {
            tg.arms[0] = [-0.55 + (t * 3.1).sin() * 0.25, 0.1 + (t * 2.0).sin() * 0.08];
            tg.arms[1] = [-0.25 + (t * 2.3 + 1.0).sin() * 0.2, 0.08];
            tg.head[1] += (t * 4.0).sin() * 0.06;
        } else if an.wave > 0.0 {
            tg.arms[0] = [-0.15, 2.55 + (t * 11.0).sin() * 0.3];
            tg.head[2] = 0.08;
        }
        an.shut = asleep || (t + ph * 2.3).rem_euclid(4.3) < 0.13;
        // 走路要跟得上步伐,其他動作慢慢換
        an.pose.toward(&tg, (dt * if d.amp > 0.3 { 20.0 } else { 7.0 }).min(1.0));
        let drop = if d.sit { 0.0 } else { 0.72 * (1.0 - an.pose.legs[0].cos()) * q.size };
        // 孩子看到你:開心得蹦兩下
        let hop = if q.job == Job::Kid && an.wave > 0.0 && d.amp < 0.3 && !d.sit { (t * 9.0).sin().abs() * 0.12 } else { 0.0 };
        tf.translation = Vec3::new(x, y - drop + hop, z);
        tf.rotation = Quat::from_rotation_y(d.a);
        if let Some(h) = lm.get(&b.0) {
            let tq = torch_add(&chunks, x.floor() as i32, y.round() as i32 + 1, z.floor() as i32);
            set_char(&mut mats, h, CharUniform::lit(tq));
        }
    }
    for (l, mut tf) in &mut limbs {
        if let Some(an) = anim.get(&l.1) {
            *tf = if l.0 == LIDS {
                // 跟著頭轉,閉起來就壓成一條線
                let k = if an.shut { 0.14 } else { 1.0 };
                let y = (EYES[0][1] + EYES[0][4]) / 2.0;
                an.pose.tf(5) * Transform::from_xyz(0.0, y * (1.0 - k), 0.0).with_scale(Vec3::new(1.0, k, 1.0))
            } else {
                an.pose.tf(l.0)
            };
        }
    }
    // ---- 頭上的名字 ----
    let found = folk::found(&farm);
    let count = |id| inv.bag.count(id);
    for (_, tag, mut node, mut txt, mut col, mut vis) in &mut tags {
        let (Some(d), Some(q)) = (folks.get(tag.0), who(tag.0)) else { continue };
        let top = Vec3::new(d.p[0], d.p[1] + 2.08 * q.size + 0.05, d.p[2]);
        let far = top.distance(eye);
        let hide = inv.open || *stage != Stage::Play || far > 12.0 || crate::mobs::line_blocked(&world, eye.to_array(), top.to_array());
        let sp = if hide { None } else { camera.world_to_viewport(ctf, top).ok().map(|p| crate::theme::on_ui(p)) };
        let Some(sp) = sp else {
            *vis = Visibility::Hidden;
            continue;
        };
        let m = if inv.creative { ' ' } else { folk::mark(&quests, &q, tag.0, seed, clock.day, &found, &count) };
        let s = match m {
            '✓' => format!("✓ {}", q.n),
            '!' => format!("! {}", q.n),
            _ => q.n.to_string(),
        } + if d.sit && sleep { " Zzz" } else { "" };
        if txt.0 != s {
            txt.0 = s;
        }
        let a = ((12.0 - far) / 3.0).min(1.0);
        col.0 = match m {
            '✓' => Color::srgba(0.37, 0.82, 0.41, a),
            '!' => Color::srgba(1.0, 0.76, 0.23, a),
            _ => Color::srgba(1.0, 1.0, 1.0, a),
        };
        node.left = px(sp.x - 80.0);
        node.top = px(sp.y - 10.0);
        *vis = Visibility::Visible;
    }
}
