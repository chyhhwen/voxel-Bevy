//! 村民畫在畫面上:跟網頁版其他玩家一樣的方塊人(PL_BODY),加上村長的長袍、白鬍子、寬帽子,
//! 或其他人的草帽、圍裙(PL_LOOK elder / folk)。站在原地,你走近(8 格內)就轉頭看你,手輕輕擺。
//! 頭上的名字和 ❗(有事拜託你)、✓(可以交任務)用畫面上的字。

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::ui::{Inv, UiFont};
use crate::village::{NPCS, Now, Spot};
use crate::Me;

/// 方塊 [x0, y0, z0, x1, y1, z1, 顏色, 哪一組]:朝 +z,腳在 0。顏色 0 上衣、1 皮膚、2 褲子、3 頭髮、4–5 樣子自己的。
/// 組:0 身體(不轉)、1、2 腳、3、4 手(3 是 -x 那隻,右手)、5 頭(帽子、頭髮、鬍子、眼睛跟著頭轉)
pub(crate) const BODY: [[f32; 8]; 6] = [
    [-0.24, 0.0, -0.12, -0.01, 0.72, 0.12, 2.0, 1.0],
    [0.01, 0.0, -0.12, 0.24, 0.72, 0.12, 2.0, 2.0],
    [-0.24, 0.72, -0.13, 0.24, 1.36, 0.13, 0.0, 0.0],
    [-0.46, 0.74, -0.12, -0.25, 1.36, 0.12, 0.0, 3.0],
    [0.25, 0.74, -0.12, 0.46, 1.36, 0.12, 0.0, 4.0],
    [-0.23, 1.36, -0.23, 0.23, 1.82, 0.23, 1.0, 5.0],
];
/// 村長:長袍下襬、白鬍子(兩塊)、帽簷、帽頂、腰帶垂下來的一段
const ELDER: [[f32; 8]; 6] = [
    [-0.27, 0.22, -0.15, 0.27, 0.78, 0.15, 0.0, 0.0],
    [-0.2, 1.24, 0.22, 0.2, 1.5, 0.27, 5.0, 5.0],
    [-0.15, 1.49, 0.23, 0.15, 1.54, 0.27, 5.0, 5.0],
    [-0.29, 1.78, -0.29, 0.29, 1.86, 0.29, 4.0, 5.0],
    [-0.24, 1.86, -0.24, 0.24, 2.04, 0.24, 4.0, 5.0],
    [0.05, 0.56, 0.15, 0.12, 0.9, 0.17, 8.0, 0.0],
];
/// 農夫:草帽、吊帶褲的胸片和兩條背帶、繩結
const FARMER: [[f32; 8]; 7] = [
    [-0.4, 1.79, -0.4, 0.4, 1.84, 0.4, 4.0, 5.0],
    [-0.24, 1.84, -0.24, 0.24, 2.0, 0.24, 4.0, 5.0],
    [-0.17, 0.84, 0.13, 0.17, 1.2, 0.15, 7.0, 0.0],
    [-0.17, 1.2, 0.13, -0.1, 1.365, 0.15, 7.0, 0.0],
    [0.1, 1.2, 0.13, 0.17, 1.365, 0.15, 7.0, 0.0],
    [-0.17, 0.84, -0.15, 0.17, 1.365, -0.13, 7.0, 0.0],
    [0.02, 0.7, 0.13, 0.1, 0.86, 0.16, 8.0, 0.0],
];
/// 獵人:皮帽、羽毛、下襬、左肩皮甲、背上的箭筒和三支箭
const HUNTER: [[f32; 8]; 12] = [
    [-0.29, 1.78, -0.3, 0.29, 1.85, 0.31, 4.0, 5.0],
    [-0.22, 1.85, -0.22, 0.22, 1.98, 0.22, 4.0, 5.0],
    [0.16, 1.88, -0.09, 0.21, 2.08, -0.01, 5.0, 5.0],
    [0.165, 2.06, -0.11, 0.205, 2.2, -0.05, 5.0, 5.0],
    [-0.25, 0.5, -0.135, 0.25, 0.74, 0.135, 0.0, 0.0],
    [0.23, 1.26, -0.14, 0.48, 1.38, 0.14, 7.0, 4.0],
    [-0.21, 0.96, -0.25, -0.06, 1.5, -0.13, 7.0, 0.0],
    [-0.18, 1.5, -0.21, -0.16, 1.66, -0.19, 9.0, 0.0],
    [-0.14, 1.5, -0.2, -0.12, 1.69, -0.18, 9.0, 0.0],
    [-0.1, 1.5, -0.21, -0.08, 1.65, -0.19, 9.0, 0.0],
    [-0.19, 1.6, -0.22, -0.07, 1.65, -0.18, 5.0, 0.0],
    [-0.15, 1.64, -0.21, -0.11, 1.7, -0.17, 5.0, 0.0],
];
/// 牧場小雪:草帽、長頭髮(後面、兩邊、臉旁兩撮)、裙子、圍裙(下面、胸片)、綁帶
const RANCH: [[f32; 8]; 11] = [
    [-0.38, 1.8, -0.38, 0.38, 1.85, 0.38, 4.0, 5.0],
    [-0.23, 1.85, -0.23, 0.23, 1.99, 0.23, 4.0, 5.0],
    [-0.235, 1.02, -0.255, 0.235, 1.81, -0.23, 3.0, 5.0],
    [-0.25, 1.16, -0.23, -0.23, 1.81, 0.16, 3.0, 5.0],
    [0.23, 1.16, -0.23, 0.25, 1.81, 0.16, 3.0, 5.0],
    [-0.245, 1.24, 0.16, -0.17, 1.81, 0.245, 3.0, 5.0],
    [0.17, 1.24, 0.16, 0.245, 1.81, 0.245, 3.0, 5.0],
    [-0.255, 0.38, -0.15, 0.255, 0.8, 0.15, 2.0, 0.0],
    [-0.2, 0.36, 0.14, 0.2, 0.86, 0.17, 5.0, 0.0],
    [-0.14, 0.86, 0.13, 0.14, 1.24, 0.155, 5.0, 0.0],
    [-0.25, 0.84, -0.145, 0.25, 0.9, 0.145, 5.0, 0.0],
];
/// 漁夫:斗笠(四層疊成尖的)、脖子上的毛巾、背後的魚簍和釣竿
const FISHER: [[f32; 8]; 9] = [
    [-0.42, 1.76, -0.42, 0.42, 1.8, 0.42, 4.0, 5.0],
    [-0.3, 1.8, -0.3, 0.3, 1.88, 0.3, 4.0, 5.0],
    [-0.18, 1.88, -0.18, 0.18, 1.96, 0.18, 4.0, 5.0],
    [-0.07, 1.96, -0.07, 0.07, 2.03, 0.07, 4.0, 5.0],
    [-0.2, 1.3, -0.155, 0.2, 1.375, 0.155, 5.0, 0.0],
    [0.08, 1.06, 0.13, 0.16, 1.34, 0.155, 5.0, 0.0],
    [-0.2, 0.7, -0.32, 0.08, 1.04, -0.13, 8.0, 0.0],
    [0.13, 0.35, -0.18, 0.16, 1.7, -0.14, 9.0, 0.0],
    [0.135, 1.7, -0.175, 0.155, 2.5, -0.15, 9.0, 0.0],
];
/// 一起玩的人的樣子(look 這個值:不是村民)
pub(crate) const PLAYER: u8 = 255;
/// 每個村民身上多的那幾塊(0 村長、1 農夫、2 獵人、3 牧場、4 漁夫)
pub(crate) fn look_parts(look: u8) -> &'static [[f32; 8]] {
    match look {
        0 => &ELDER[..],
        1 => &FARMER[..],
        2 => &HUNTER[..],
        3 => &RANCH[..],
        4 => &FISHER[..],
        // 5–10:村子裡的住戶
        _ => crate::folkview::parts(look),
    }
}

/// 眼睛(網頁版畫在臉上)
pub(crate) const EYES: [[f32; 8]; 2] = [[-0.13, 1.55, 0.23, -0.06, 1.64, 0.24, 6.0, 5.0], [0.06, 1.55, 0.23, 0.13, 1.64, 0.24, 6.0, 5.0]];

pub const SHIRT: [[f32; 3]; 8] = [
    [0.31, 0.56, 0.97],
    [0.94, 0.33, 0.31],
    [0.26, 0.77, 0.4],
    [0.96, 0.65, 0.14],
    [0.67, 0.37, 0.91],
    [0.94, 0.42, 0.66],
    [0.15, 0.71, 0.66],
    [0.96, 0.49, 0.2],
];
/// 一起玩的人的頭髮(照衣服顏色選,不用多傳東西):顏色、髮型(0 短、1 亂翹、2 旁分、3 長)
const HAIR: [([f32; 3], u8); 8] = [
    ([0.3, 0.19, 0.11], 0),
    ([0.52, 0.25, 0.14], 1),
    ([0.6, 0.48, 0.3], 2),
    ([0.1, 0.09, 0.09], 0),
    ([0.84, 0.68, 0.32], 2),
    ([0.42, 0.2, 0.12], 3),
    ([0.62, 0.48, 0.32], 0),
    ([0.08, 0.075, 0.075], 1),
];

/// 身體哪一塊(BODY 的順序):0、1 腳,2 身體,3、4 手,5 頭;其他 9
fn which(q: &[f32; 8]) -> usize {
    BODY.iter().position(|b| b[..6] == q[..6]).unwrap_or(9)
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

const LEATHER: [f32; 3] = [0.42, 0.27, 0.16];
const GOLD: [f32; 3] = [0.9, 0.72, 0.26];
const STRAW: [f32; 3] = [0.88, 0.74, 0.4];

/// 一格的顏色。c 是方塊的顏色欄,part 是身體哪一塊,p 這格的中間,n 朝哪邊,a、b 方塊的兩個角
fn paint(c: usize, look: u8, shirt: usize, part: usize, p: Vec3, n: Vec3, a: Vec3, b: Vec3) -> [f32; 3] {
    // 左手的燈籠(30 起)、翅膀(20 + 級數)、盔甲(10 + 套裝)
    if c >= 30 {
        return crate::wings::lamp_paint(c - 30, p, n, a, b);
    }
    if c >= 20 {
        return crate::wings::wing_paint(c - 20, p, n, a, b);
    }
    if c >= 10 {
        return crate::wings::armor_paint(c - 10, p, n, a, b);
    }
    if crate::folkview::ours(look) && c != 6 {
        return crate::folkview::paint(c, look, shirt, part, p, n, a, b);
    }
    let size = b - a;
    let f = (p - a) / size.max(Vec3::splat(1e-4));
    let front = n.z > 0.5;
    let back = n.z < -0.5;
    let top = n.y > 0.5;
    let player = look == PLAYER;
    let shirt_c = SHIRT[shirt % 8];
    let skin = if player && shirt % 8 == 7 { [0.74, 0.54, 0.4] } else { [0.93, 0.76, 0.6] };
    let (hair, style) = match look {
        0 => ([0.92, 0.92, 0.9], 0),
        1 => ([0.36, 0.24, 0.14], 0),
        2 => ([0.3, 0.2, 0.12], 0),
        3 => ([0.3, 0.19, 0.12], 3),
        _ => HAIR[shirt % 8],
    };
    match c {
        // 頭:皮膚,上面和旁邊是頭髮
        1 if part == 5 => {
            let fy = f.y;
            let col = (p.x * 40.0).floor();
            let is_hair = if top {
                true
            } else if front {
                match style {
                    1 => fy > 0.84 - 0.08 * hash(col, 1.0, 0.0),
                    2 => fy > 0.9 - 0.16 * f.x,
                    3 => fy > 0.84 || ((f.x < 0.12 || f.x > 0.88) && fy > 0.35) || (fy > 0.74 && (f.x - 0.5).abs() > 0.08),
                    _ => fy > 0.86 - 0.04 * hash(col, 2.0, 0.0),
                }
            } else if back {
                if style == 3 { true } else { fy > 0.28 }
            } else {
                // 兩側:後面多、靠臉那邊少(鬢角)
                let fz = f.z;
                if style == 3 { fy > 0.2 || fz < 0.6 } else { fy > 0.62 - 0.3 * (1.0 - fz).min(0.6) - if style == 1 { 0.06 * hash(p.z * 40.0, 3.0, 0.0) } else { 0.0 } }
            };
            if is_hair {
                let s = hash((p.x * 30.0).floor(), (p.y * 30.0).floor(), (p.z * 30.0).floor());
                return mul(hair, 0.88 + 0.18 * s);
            }
            // 臉頰微紅(臉的下面兩邊)
            if front && (0.2..0.36).contains(&fy) && (f.x < 0.24 || f.x > 0.76) {
                return mix(skin, [0.95, 0.6, 0.55], 0.25);
            }
            skin
        }
        1 => skin,
        // 身體、手、長袍
        0 => {
            let sc = match look {
                0 => [0.56, 0.3, 0.62],
                _ => shirt_c,
            };
            let y = p.y;
            if part == 3 || part == 4 {
                // 袖子:村長、小雪長袖,其他短袖;獵人手腕綁皮護腕
                let cut = match look {
                    0 | 3 => 0.88,
                    _ => 1.14,
                };
                if look == 2 && (0.78..0.98).contains(&y) {
                    return mul(LEATHER, if (0.94..0.96).contains(&y) { 0.75 } else { 1.0 });
                }
                if y < cut - 0.03 && !top {
                    return skin;
                }
                if y < cut + 0.02 {
                    return match look {
                        0 => GOLD,
                        2 if hash((p.x * 40.0).floor(), (p.z * 40.0).floor(), 5.0) < 0.5 => skin,
                        _ => mul(sc, 0.82),
                    };
                }
                return sc;
            }
            if part == 2 {
                // 腰帶
                let belt = (0.78..0.84).contains(&y);
                if belt {
                    return match look {
                        0 => mul([0.66, 0.4, 0.7], if (0.8..0.82).contains(&y) { 0.9 } else { 1.0 }),
                        1 => mul([0.78, 0.66, 0.4], if ((p.x + p.z) * 30.0 + y * 40.0).sin() > 0.0 { 1.0 } else { 0.82 }),
                        3 => sc,
                        _ => {
                            if front && p.x.abs() < 0.04 {
                                if p.x.abs() < 0.022 && (0.795..0.825).contains(&y) { [0.5, 0.36, 0.22] } else { [0.72, 0.72, 0.68] }
                            } else {
                                [0.32, 0.21, 0.13]
                            }
                        }
                    };
                }
                if look == 1 && y < 0.78 {
                    return [0.5, 0.33, 0.19];
                }
                if front || back {
                    // V 領(前面)
                    let v = (y - 1.2) * 0.55;
                    if front && y > 1.2 && look != 0 {
                        if p.x.abs() < v {
                            return skin;
                        }
                        if p.x.abs() < v + 0.02 {
                            return mul(sc, 0.78);
                        }
                    }
                    // 村長:前面中間一條金邊、領口金邊
                    if look == 0 && front && (p.x.abs() < 0.016 || (y > 1.22 && (p.x.abs() - (y - 1.22) * 0.9).abs() < 0.02)) {
                        return GOLD;
                    }
                    if look == 0 && front && y > 1.22 && p.x.abs() < (y - 1.22) * 0.9 {
                        return skin;
                    }
                    // 獵人:交叉的兩條皮帶
                    if look == 2 {
                        let d1 = (p.x - (y - 1.05) * 0.85).abs();
                        let d2 = (p.x + (y - 1.05) * 0.85).abs();
                        if d1 < 0.028 || d2 < 0.028 {
                            return mul(LEATHER, if d1.min(d2) > 0.02 { 0.78 } else { 1.0 });
                        }
                    }
                    // 衣服的皺褶:幾條淡淡的直線
                    if y < 1.1 && hash((p.x * 22.0).floor(), 7.0, 0.0) < 0.2 {
                        return mul(sc, 0.92);
                    }
                }
                if y < 0.78 {
                    // 下襬破一點
                    return if hash((p.x * 30.0 + p.z * 30.0).floor(), 8.0, 0.0) < 0.15 && y < 0.745 { mul(sc, 0.8) } else { sc };
                }
                return sc;
            }
            // 村長長袍下襬、獵人的下襬
            if look == 0 {
                if (front && p.x.abs() < 0.016) || f.y < 0.08 {
                    return GOLD;
                }
            } else if front && p.x.abs() < 0.012 {
                return mul(sc, 0.7);
            }
            sc
        }
        // 腳:褲子、靴子
        2 => {
            let y = p.y;
            if part >= 9 {
                // 小雪的裙子
                return mul([0.22, 0.19, 0.19], if f.y < 0.05 { 0.8 } else { 1.0 });
            }
            let (pants, boot_top, boot) = match look {
                0 => ([0.38, 0.26, 0.18], 0.08, [0.52, 0.52, 0.54]),
                1 => ([0.5, 0.33, 0.19], 0.2, [0.44, 0.28, 0.16]),
                2 => ([0.3, 0.22, 0.16], 0.3, [0.45, 0.29, 0.17]),
                3 => ([0.18, 0.18, 0.22], 0.2, [0.16, 0.15, 0.17]),
                4 => ([0.72, 0.66, 0.52], 0.3, [0.2, 0.26, 0.34]),
                _ => ([0.19, 0.2, 0.24], 0.2, [0.5, 0.32, 0.18]),
            };
            if n.y < -0.5 || y < 0.03 {
                return mul(boot, 0.55);
            }
            if y < boot_top {
                if y > boot_top - 0.05 && look != 0 {
                    return mul(boot, 1.15);
                }
                return boot;
            }
            // 農夫的補丁
            if look == 1 && front && (0.32..0.44).contains(&y) && (p.x.abs() - 0.13).abs() < 0.06 && (p.x > 0.0) == (y > 0.38) {
                let edge = (y - 0.32).min(0.44 - y) < 0.012 || ((p.x.abs() - 0.13).abs() - 0.06).abs() < 0.012;
                return if edge { [0.36, 0.24, 0.13] } else { [0.66, 0.5, 0.3] };
            }
            // 膝蓋一點皺褶
            if (0.36..0.38).contains(&y) || (0.33..0.35).contains(&y) && hash((p.x * 40.0).floor(), 4.0, 0.0) < 0.5 {
                return mul(pants, 0.85);
            }
            pants
        }
        3 => mul(hair, 0.9 + 0.16 * hash((p.x * 30.0).floor(), (p.y * 30.0).floor(), (p.z * 30.0).floor())),
        // 帽子
        4 => {
            let mut hat = match look {
                1 | 3 | 4 => STRAW,
                2 => [0.5, 0.33, 0.2],
                _ => [0.46, 0.3, 0.2],
            };
            if matches!(look, 1 | 3 | 4) {
                // 草編:一格一格斜紋,帽簷邊緣毛毛的
                let k = ((p.x * 36.0).floor() + (p.y * 36.0).floor() + (p.z * 36.0).floor()) as i32;
                hat = mul(hat, if k.rem_euclid(2) == 0 { 1.0 } else { 0.86 });
                if size.y < 0.06 && (f.x < 0.04 || f.x > 0.96 || f.z < 0.04 || f.z > 0.96) && hash((p.x * 50.0).floor(), (p.z * 50.0).floor(), 1.0) < 0.5 {
                    hat = mul(hat, 0.78);
                }
                return hat;
            }
            // 帽頂下面一圈:村長金邊、獵人深色帶
            if size.y > 0.1 && f.y < 0.3 && !top {
                return if look == 0 { GOLD } else { mul(hat, 0.6) };
            }
            mul(hat, 0.92 + 0.12 * hash((p.x * 30.0).floor(), (p.y * 30.0).floor(), (p.z * 30.0).floor()))
        }
        // 白鬍子、圍裙、羽毛
        5 => match look {
            0 => {
                let s = hash((p.x * 40.0).floor(), (p.y * 40.0).floor(), 6.0);
                if size.y > 0.1 && front && (0.8..0.88).contains(&f.y) && (f.x - 0.5).abs() < 0.12 {
                    return [0.62, 0.46, 0.4];
                }
                mul([0.95, 0.95, 0.93], 0.88 + 0.14 * s)
            }
            2 => {
                if (f.x - 0.5).abs() < 0.2 && !top { [0.6, 0.5, 0.4] } else { mul([0.94, 0.9, 0.82], 0.9 + 0.1 * f.y) }
            }
            _ => {
                let c = [0.93, 0.9, 0.82];
                if size.y < 0.08 {
                    return mul(c, 0.94);
                }
                // 圍裙邊縫線、口袋
                if front && (f.x < 0.04 || f.x > 0.96 || f.y < 0.03) {
                    return mul(c, 0.84);
                }
                if front && size.y > 0.4 && (0.48..0.72).contains(&f.y) && (0.22..0.78).contains(&f.x) && ((0.48..0.5).contains(&f.y) || (0.7..0.72).contains(&f.y)) {
                    return mul(c, 0.84);
                }
                mul(c, 0.96 + 0.06 * hash((p.x * 30.0).floor(), (p.y * 30.0).floor(), 2.0))
            }
        },
        // 眼睛:黑的,上面亮一點
        6 => {
            if front && f.y > 0.66 && ((p.x < 0.0 && f.x > 0.5) || (p.x > 0.0 && f.x > 0.5)) {
                [0.95, 0.95, 0.95]
            } else {
                [0.12, 0.1, 0.1]
            }
        }
        // 皮件:吊帶褲、肩甲、箭筒
        7 => {
            let base = if look == 1 { [0.5, 0.33, 0.19] } else { LEATHER };
            if look == 1 && front && size.y > 0.3 && (0.45..0.85).contains(&f.y) && (0.25..0.75).contains(&f.x) {
                // 胸前口袋
                let edge = f.y < 0.49 || f.y > 0.81 || f.x < 0.29 || f.x > 0.71;
                return mul(base, if edge { 0.72 } else { 0.94 });
            }
            let edge = f.x < 0.06 || f.x > 0.94 || f.y < 0.06 || f.y > 0.94;
            mul(base, if edge && !top { 0.78 } else { 0.92 + 0.12 * hash((p.x * 30.0).floor(), (p.y * 30.0).floor(), (p.z * 30.0).floor()) })
        }
        // 繩子、腰帶垂下來的一段
        8 => match look {
            0 => mul([0.66, 0.4, 0.7], if f.y < 0.08 { 0.8 } else { 1.0 }),
            _ => mul([0.78, 0.66, 0.4], if ((p.y * 50.0) + p.x * 30.0).sin() > 0.0 { 1.0 } else { 0.8 }),
        },
        9 => [0.5, 0.36, 0.22],
        _ => [0.15, 0.145, 0.19],
    }
}

/// 一面朝哪邊的明暗(上亮、下暗、側面中間)
fn shade(n: Vec3) -> f32 {
    if n.y > 0.5 {
        1.0
    } else if n.y < -0.5 {
        0.55
    } else if n.x.abs() > 0.5 {
        0.8
    } else {
        0.9
    }
}

/// 一組方塊烤成一個網格;sw:只要這一組的(0 身體、1、2 腳、3、4 手、5 頭)。每面切成小格,一格一個顏色
pub(crate) fn bake(boxes: &[[f32; 8]], look: u8, shirt: usize, sw: f32) -> Option<Mesh> {
    const RES: f32 = 48.0;
    let (mut pos, mut nrm, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::<u32>::new());
    for q in boxes.iter().filter(|q| q[7] == sw) {
        let part = which(q);
        let (a, b) = (Vec3::new(q[0], q[1], q[2]), Vec3::new(q[3], q[4], q[5]));
        for d in 0..3 {
            for s in [false, true] {
                let (u, v) = ((d + 1) % 3, (d + 2) % 3);
                let mut n = Vec3::ZERO;
                n[d] = if s { 1.0 } else { -1.0 };
                let w = if s { b[d] } else { a[d] };
                let nu = ((b[u] - a[u]) * RES).ceil().max(1.0) as i32;
                let nv = ((b[v] - a[v]) * RES).ceil().max(1.0) as i32;
                for iu in 0..nu {
                    for iv in 0..nv {
                        let lu = |i: i32| a[u] + (b[u] - a[u]) * i as f32 / nu as f32;
                        let lv = |i: i32| a[v] + (b[v] - a[v]) * i as f32 / nv as f32;
                        let (u0, u1, v0, v1) = (lu(iu), lu(iu + 1), lv(iv), lv(iv + 1));
                        let mk = |pu: f32, pv: f32| {
                            let mut p = Vec3::ZERO;
                            p[d] = w;
                            p[u] = pu;
                            p[v] = pv;
                            p
                        };
                        let mut c = [mk(u0, v0), mk(u1, v0), mk(u1, v1), mk(u0, v1)];
                        if !s {
                            c.reverse();
                        }
                        let mid = mk((u0 + u1) * 0.5, (v0 + v1) * 0.5);
                        let k = paint(q[6] as usize, look, shirt, part, mid, n, a, b);
                        // 布料的細紋和邊上暗一點(像描邊)
                        let edge = nu >= 3 && nv >= 3 && (iu == 0 || iu == nu - 1 || iv == 0 || iv == nv - 1);
                        let grain = 0.95 + 0.07 * hash((mid.x * 48.0).floor(), (mid.y * 48.0).floor(), (mid.z * 48.0).floor());
                        let sh = shade(n) * grain * if edge { 0.86 } else { 1.0 };
                        let lin = Color::srgb(k[0] * sh, k[1] * sh, k[2] * sh).to_linear();
                        let base = pos.len() as u32;
                        for p in c {
                            pos.push(p.to_array());
                            nrm.push(n.to_array());
                            col.push([lin.red, lin.green, lin.blue, 1.0]);
                        }
                        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                    }
                }
            }
        }
    }
    if idx.is_empty() {
        return None;
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    Some(m)
}

/// 人的擺法(村民和一起玩的人都用):每組方塊繞自己的支點轉
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Pose {
    /// 兩隻腳往後轉(1、2 組;正的腳往後)
    pub legs: [f32; 2],
    /// 兩隻手(3、4 組):[往後轉, 往外張];往前舉是負的
    pub arms: [[f32; 2]; 2],
    /// 頭:[轉左右, 抬頭, 歪頭]
    pub head: [f32; 3],
    /// 上半身往上(呼吸)
    pub bob: f32,
    /// 翅膀(6、7 組):[往後摺, 往上拍];都是 0 = 往兩邊張開
    pub wing: [f32; 2],
}

impl Pose {
    /// 慢慢變成 o 的樣子
    pub(crate) fn toward(&mut self, o: &Pose, k: f32) {
        let f = |a: &mut f32, b: f32| *a += (b - *a) * k;
        for i in 0..2 {
            f(&mut self.legs[i], o.legs[i]);
            for j in 0..2 {
                f(&mut self.arms[i][j], o.arms[i][j]);
            }
        }
        for i in 0..3 {
            f(&mut self.head[i], o.head[i]);
        }
        f(&mut self.bob, o.bob);
        for i in 0..2 {
            f(&mut self.wing[i], o.wing[i]);
        }
    }

    /// 第 g 組方塊對身體原點的位置和轉向
    pub(crate) fn tf(&self, g: u8) -> Transform {
        let up = Vec3::Y * self.bob;
        let (pivot, rot, lift) = match g {
            1 | 2 => (Vec3::new(0.0, 0.72, 0.0), Quat::from_rotation_x(self.legs[g as usize - 1]), Vec3::ZERO),
            3 | 4 => {
                let k = g as usize - 3;
                let s = if k == 0 { -1.0 } else { 1.0 };
                let [th, out] = self.arms[k];
                (Vec3::new(0.355 * s, 1.34, 0.0), Quat::from_rotation_x(th) * Quat::from_rotation_z(out * s), up)
            }
            5 => (Vec3::new(0.0, 1.36, 0.0), Quat::from_rotation_y(self.head[0]) * Quat::from_rotation_x(-self.head[1]) * Quat::from_rotation_z(self.head[2]), up),
            6 | 7 => {
                let s = if g == 7 { 1.0 } else { -1.0 };
                let [fold, flap] = self.wing;
                (Vec3::new(0.06 * s, 1.42, -0.18), Quat::from_rotation_y(fold * s) * Quat::from_rotation_z(flap * s), up)
            }
            _ => (Vec3::ZERO, Quat::IDENTITY, up),
        };
        Transform { translation: pivot + rot * -pivot + lift, rotation: rot, ..default() }
    }
}

/// 角度差變成 -π..π
pub(crate) fn wrap(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

/// 村民的動作狀態:身體朝哪、揮手、各自的小習慣(村長摸鬍子、農夫擦汗、獵人摸箭、小雪握手晃、漁夫比劃拋竿)
#[derive(Default)]
struct Anim {
    pose: Pose,
    yaw: f32,
    near: bool,
    wave: f32,
    habit: f32,
    busy: f32,
    init: bool,
}

#[derive(Component)]
pub struct Person(usize);
#[derive(Component)]
pub struct Limb(u8, usize);
#[derive(Component)]
pub struct PersonTag(usize);

#[derive(Resource, Default)]
pub struct People {
    mats: std::collections::HashMap<usize, Handle<crate::mobview::CharMaterial>>,
    anim: std::collections::HashMap<usize, Anim>,
}

/// 看村民站在哪:Query<(&Person, &Spot)>
pub type Folk<'w, 's> = Query<'w, 's, (&'static Person, &'static Spot)>;

/// 村民站的地方,照編號排(還沒變成實體的接在後面)
pub fn spots(story: &crate::Story, q: &Folk) -> Vec<Spot> {
    let mut v: Vec<(usize, Spot)> = if story.wipe_npcs { Vec::new() } else { q.iter().map(|(p, s)| (p.0, *s)).collect() };
    v.sort_by_key(|x| x.0);
    let mut v: Vec<Spot> = v.into_iter().map(|x| x.1).collect();
    v.extend(story.born_npcs.iter().copied());
    v
}

/// 村民的實體:wipe 的拿掉、born 的生成(身體和名牌在 draw 第一次看到時做)
pub fn sync(mut commands: Commands, mut story: ResMut<crate::Story>, mut look: ResMut<People>, have: Query<Entity, Or<(With<Person>, With<PersonTag>)>>, folk: Query<(), With<Person>>) {
    let wiped = std::mem::take(&mut story.wipe_npcs);
    if wiped {
        for e in &have {
            commands.entity(e).despawn();
        }
        look.mats.clear();
        look.anim.clear();
    }
    if story.born_npcs.is_empty() {
        return;
    }
    let base = if wiped { 0 } else { folk.iter().count() };
    for (k, s) in std::mem::take(&mut story.born_npcs).into_iter().enumerate() {
        commands.spawn((Transform::from_xyz(s.x, s.y, s.z), Visibility::Visible, Person(base + k), s));
    }
}

/// 準心指著的村民(4 格內,比方塊近)
pub fn pick(spots: &[Spot], eye: [f32; 3], look: [f32; 3], block: f32) -> Option<usize> {
    let mut best = None;
    let mut t_max = 4.0f32.min(block);
    for (i, s) in spots.iter().enumerate() {
        let t = crate::pets::ray_box(eye, look, [s.x - 0.35, s.y, s.z - 0.35], [s.x + 0.35, s.y + 1.95, s.z + 0.35]);
        if t < t_max {
            t_max = t;
            best = Some(i);
        }
    }
    best
}

/// 村民今天的樣子要的資料
pub fn now(farm: &crate::farm::Farm, pets: &crate::pets::Pets) -> (Vec<usize>, u32) {
    let found: Vec<usize> = (0..crate::farm::CROPS.len()).filter(|&c| farm.discovered >> c & 1 != 0).collect();
    (found, pets.tamed_n())
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    (world, chunks, clock): (Res<crate::world::World>, Res<crate::Chunks>, Res<crate::Clock>),
    (story, prog, quests, farm, pets): (Res<crate::Story>, Res<crate::prog::Prog>, Res<crate::village::Quests>, Res<crate::farm::Farm>, Res<crate::pets::Pets>),
    (inv, stage): (Res<Inv>, Res<crate::Stage>),
    font: Res<UiFont>,
    mut look: ResMut<People>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<crate::mobview::CharMaterial>>,
    cam: Single<(&Camera, &GlobalTransform), With<Me>>,
    fresh: Query<(Entity, &Person), Added<Person>>,
    mut bodies: Query<(&Person, &Spot, &mut Transform, &mut Visibility), (Without<Limb>, Without<Me>)>,
    mut limbs: Query<(&Limb, &mut Transform), (Without<Person>, Without<Me>)>,
    mut tags: Query<(&PersonTag, &mut Node, &mut Text, &mut TextColor, &mut Visibility), Without<Person>>,
) {
    // 剛生成的村民:做身體和頭上的名字
    for (e, p) in &fresh {
        let i = p.0;
        let Some(n) = NPCS.get(i) else { continue };
        let mat = mats.add(crate::mobview::CharMaterial::new(false));
        look.mats.insert(i, mat.clone());
        let mut all: Vec<[f32; 8]> = BODY.to_vec();
        all.extend_from_slice(look_parts(n.look));
        all.extend_from_slice(&EYES);
        commands.entity(e).with_children(|c| {
            for g in 0..6u8 {
                if let Some(m) = bake(&all, n.look, n.col, g as f32) {
                    c.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), Transform::default(), Limb(g, i)));
                }
            }
        });
        commands.spawn((
            Text::new(""),
            font.tf(14.0),
            TextColor(Color::NONE),
            TextLayout::justify(Justify::Center),
            Node { position_type: PositionType::Absolute, width: px(140), ..default() },
            Visibility::Hidden,
            crate::theme::BEHIND,
            PersonTag(i),
        ));
    }
    let (camera, ctf) = cam.into_inner();
    let eye = ctf.translation();
    let t = time.elapsed_secs() % 3600.0;
    let mut at: Vec<Option<Spot>> = vec![None; NPCS.len()];
    let dt = time.delta_secs().min(0.1);
    let People { mats: pm, anim } = &mut *look;
    for (p, s, mut tf, mut vis) in &mut bodies {
        let i = p.0;
        if let Some(x) = at.get_mut(i) {
            *x = Some(*s);
        }
        let an = anim.entry(i).or_default();
        if !an.init {
            an.init = true;
            an.yaw = s.a;
            an.habit = 3.0 + i as f32 * 1.3;
        }
        let (dx, dz) = (eye.x - s.x, eye.z - s.z);
        let d2 = dx * dx + dz * dz;
        let talk = inv.open && inv.page == crate::jobs::Page::Talk(i);
        // 你走近(6 格)就轉過來揮手;走遠(10 格)才不看你
        if !an.near && (d2 < 36.0 || talk) {
            an.near = true;
            if !talk {
                an.wave = 1.8;
                // 揮完手過一下就做自己的小習慣
                an.habit = an.habit.min(3.0);
            }
        } else if an.near && d2 > 100.0 && !talk {
            an.near = false;
        }
        let face = if an.near { dx.atan2(dz) } else { s.a };
        // 頭先轉,身體慢慢跟上
        an.yaw += wrap(face - an.yaw) * (dt * 2.2).min(1.0);
        tf.translation = Vec3::new(s.x, s.y, s.z);
        tf.rotation = Quat::from_rotation_y(an.yaw);
        *vis = Visibility::Visible;
        let ph = i as f32 * 1.7;
        let sway = (t * 1.6 + ph).sin() * 0.05;
        let mut tg = Pose { bob: (t * 1.8 + ph).sin() * 0.012, arms: [[sway, 0.06], [-sway, 0.06]], ..default() };
        if an.near {
            let up = (eye.y - (s.y + 1.6)).atan2(d2.sqrt().max(0.5)).clamp(-0.5, 0.6);
            tg.head = [wrap(face - an.yaw).clamp(-1.0, 1.0), up, 0.0];
        }
        an.wave = (an.wave - dt).max(0.0);
        an.habit -= dt;
        if an.busy <= 0.0 && an.habit <= 0.0 && an.wave <= 0.0 && !talk {
            an.busy = 2.6;
            an.habit = 6.0 + hash(i as f32, t.floor(), 3.0) * 4.0;
        }
        an.busy = (an.busy - dt).max(0.0);
        if talk {
            // 說話:兩手比來比去、點頭
            tg.arms[0] = [-0.55 + (t * 3.1).sin() * 0.25, 0.1 + (t * 2.0).sin() * 0.08];
            tg.arms[1] = [-0.25 + (t * 2.3 + 1.0).sin() * 0.2, 0.08];
            tg.head[1] += (t * 4.0).sin() * 0.06;
            an.busy = 0.0;
        } else if an.wave > 0.0 {
            // 右手舉高揮一揮
            tg.arms[0] = [-0.15, 2.55 + (t * 11.0).sin() * 0.3];
            tg.head[2] = 0.08;
        } else if an.busy > 0.0 {
            match NPCS.get(i).map_or(9, |n| n.look) {
                // 村長:摸鬍子
                0 => {
                    tg.arms[0] = [-1.3 + (t * 5.0).sin() * 0.12, -0.7];
                    tg.head[1] += 0.08;
                }
                // 農夫:擦額頭的汗
                1 => {
                    tg.arms[0] = [-2.75, -0.28 + (t * 6.0).sin() * 0.12];
                    tg.head[1] += 0.12;
                }
                // 獵人:伸手到背後摸箭,沒看你的時候東張西望
                2 => {
                    tg.arms[0] = [2.5, -0.35 + (t * 5.0).sin() * 0.08];
                    if !an.near {
                        tg.head[0] = (t * 1.4).sin() * 0.8;
                    }
                }
                // 漁夫:兩手握著竿子往前拋
                4 => {
                    let k = (t * 3.0).sin();
                    tg.arms = [[-0.75 - k * 0.35, -0.25], [-0.6 - k * 0.35, -0.35]];
                    tg.head[1] -= 0.05;
                }
                // 小雪:兩手握在前面,頭輕輕晃
                _ => {
                    tg.arms = [[-0.6, -0.42], [-0.6, -0.42]];
                    tg.head[2] = (t * 2.2).sin() * 0.14;
                }
            }
        }
        an.pose.toward(&tg, (dt * 7.0).min(1.0));
        if let Some(h) = pm.get(&i) {
            let tq = crate::mobview::torch_add(&chunks, s.x.floor() as i32, s.y as i32 + 1, s.z.floor() as i32);
            crate::mobview::set_char(&mut mats, h, crate::mobview::CharUniform::lit(tq));
        }
    }
    for (l, mut tf) in &mut limbs {
        if let Some(an) = anim.get(&l.1) {
            *tf = an.pose.tf(l.0);
        }
    }
    let (found, tk) = now(&farm, &pets);
    let w = Now { day: clock.day, found: &found, peace: story.peace, reg: prog.reg, tamed_kinds: tk };
    let count = |id| inv.bag.count(id);
    for (tag, mut node, mut txt, mut col, mut vis) in &mut tags {
        let Some(s) = at.get(tag.0).copied().flatten() else { continue };
        let top = Vec3::new(s.x, s.y + 2.15, s.z);
        let d = top.distance(eye);
        if inv.open || *stage != crate::Stage::Play || d > 14.0 || crate::mobs::line_blocked(&world, eye.to_array(), top.to_array()) {
            *vis = Visibility::Hidden;
            continue;
        }
        let Ok(sp) = camera.world_to_viewport(ctf, top) else {
            *vis = Visibility::Hidden;
            continue;
        };
        let sp = crate::theme::on_ui(sp);
        let m = if inv.creative { ' ' } else { quests.mark(tag.0, &w, &count) };
        let s = match m {
            '✓' => format!("✓ {}", NPCS[tag.0].n),
            '!' => format!("! {}", NPCS[tag.0].n),
            _ => NPCS[tag.0].n.to_string(),
        };
        if txt.0 != s {
            txt.0 = s;
        }
        let a = ((14.0 - d) / 3.0).min(1.0);
        col.0 = match m {
            '✓' => Color::srgba(0.37, 0.82, 0.41, a),
            '!' => Color::srgba(1.0, 0.76, 0.23, a),
            _ => Color::srgba(1.0, 1.0, 1.0, a),
        };
        node.left = px(sp.x - 70.0);
        node.top = px(sp.y - 10.0);
        *vis = Visibility::Visible;
    }
}

/// 背包左邊的角色圖:從正前方看(沒有透視),一格一格照 paint 上色。後面的先畫,前面的蓋上去
pub(crate) fn portrait(boxes: &[[f32; 8]], shirt: usize) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    const W: usize = 220;
    const H: usize = 230;
    const S: f32 = 90.0;
    // 畫面中間是 x = 0,腳在下面留一點
    let (cx, base) = (W as f32 / 2.0, H as f32 - 8.0);
    let mut px = vec![0u8; W * H * 4];
    let mut list: Vec<&[f32; 8]> = boxes.iter().collect();
    list.sort_by(|a, b| a[5].total_cmp(&b[5]));
    let n = Vec3::Z;
    for q in list {
        let part = which(q);
        let (a, b) = (Vec3::new(q[0], q[1], q[2]), Vec3::new(q[3], q[4], q[5]));
        let (x0, x1) = ((cx + a.x * S).round() as i32, (cx + b.x * S).round() as i32);
        let (y0, y1) = ((base - b.y * S).round() as i32, (base - a.y * S).round() as i32);
        for py in y0.max(0)..y1.min(H as i32) {
            for pxx in x0.max(0)..x1.min(W as i32) {
                let p = Vec3::new((pxx as f32 + 0.5 - cx) / S, (base - py as f32 - 0.5) / S, b.z);
                let k = paint(q[6] as usize, PLAYER, shirt, part, p, n, a, b);
                // 邊上暗一點,像描邊
                let edge = pxx == x0 || pxx == x1 - 1 || py == y0 || py == y1 - 1;
                let sh = 0.95 * if edge && (x1 - x0) > 3 && (y1 - y0) > 3 { 0.78 } else { 1.0 };
                let i = (py as usize * W + pxx as usize) * 4;
                for (j, v) in k.iter().enumerate() {
                    px[i + j] = ((v * sh).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
                px[i + 3] = 255;
            }
        }
    }
    Image::new(
        Extent3d { width: W as u32, height: H as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        px,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
}
