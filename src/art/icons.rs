//! 快捷欄、背包、手上、地上用的小圖:全部是 16×16 的像素畫。方塊用自己在遊戲裡的材質,剪成石塊、土堆、木頭這些形狀(`block_icon`)。
//! 其他的照網頁版的 sprite / pxTones / toolSprite / farmToolIcons / makeIcons 搬過來。
//! 只算出 RGBA 像素,不依賴 Bevy;main.rs 再把它們變成貼圖。

use std::collections::HashMap;

use crate::block::*;
use crate::items::{self, Id};
use crate::textures::{self, Rng, TEX};

/// 一張小圖:邊長和 RGBA
pub struct Icon {
    pub size: u32,
    pub rgba: Vec<u8>,
}

type C = [f32; 3];
const PX_OUTLINE: C = [38.0, 37.0, 48.0];
const STICK_D: C = [98.0, 70.0, 38.0];
const STICK_L: C = [150.0, 112.0, 64.0];
/// 式神使的杖(不是物品,只有小圖:放技能時拿在手上)
pub const ROD_ICON: Id = 899;

fn shade_c(c: C, k: f32) -> C {
    [(c[0] * k).min(255.0), (c[1] * k).min(255.0), (c[2] * k).min(255.0)]
}
/// JavaScript 的 Math.round(.5 往上)
fn jround(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

// ---- 方塊:拿它在遊戲裡的材質,剪成跟那樣東西有關的形狀(石塊、土堆、木頭…),再跟其他物品一樣描邊 ----

/// 剪影:一個字一個像素。大寫用側面材質(A 照原樣、B 亮、C 暗、D 更暗),小寫用上面的(a、b、c、d 一樣),k 是縫
const ROCK: &str = "
................
.........BB.....
....BBB.BBAA....
...BBBBBBAAAA...
..BBBBBBAAAAAC..
..BBBBBAAAAAAC..
.BBBBAAAAAAAACC.
.BBAAAAACCAAACC.
.BAAAAAACCCACCC.
.AAAAAAACCCCCCD.
.AAAACCACCCCCCD.
.CAACCCCCCCCDDD.
.CCCCCDDCCCDDDD.
...DDDDDDDDDD...
................
................";
/// 土堆:上面一層用上面的材質,草地才看得到草
const HEAP: &str = "
................
................
......bbb.......
.....bbbaaa.....
....bbbaaaaa....
...bbbaaaaaaa...
...bbaaaaaaacc..
..bbaaaaaaaacc..
..aaaaaaaaaaccc.
.AAcaAAcaaAcACC.
.AAAAAAAAAAACCC.
.AAAAAAAAACCCCD.
.CAAAACCCCCCDDD.
..CCCCCCDDDDDD..
................
................";
const LOG: &str = "
................
................
................
..BBBBBBBBBbbb..
.BBBBBBBBBkbbbk.
.BBBBBBBBkbdddbk
.AAAAAAAAkbdbbdk
.AAAAAAAAkbdbkdk
.AAAACCAAkbdbbdk
.CAACCCCAkbdddbk
.CCCCCCCCkbbbbbk
.CCCCCCCCCkbbbk.
..DDDDDDDDDkkk..
................
................
................";
/// 三片疊起來的板子
const BOARDS: &str = "
................
................
...bbbbbbbbbbb..
..aaaaaaaaaaac..
..CCCCCCCCCCCD..
.kkkkkkkkkkkkk..
.bbbbbbbbbbbbbb.
.aaaaaaaaaaaaac.
.CCCCCCCCCCCCCD.
..kkkkkkkkkkkkk.
..bbbbbbbbbbbb..
..aaaaaaaaaaac..
..CCCCCCCCCCCD..
................
................
................";
/// 立著的一片(玻璃、紙門、白牆)
const PANEL: &str = "
................
..BBBBBBBBBBBC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..BAAAAAAAAAAC..
..CCCCCCCCCCCD..
................
................";
/// 一柱
const POST: &str = "
.....bbbbbb.....
....baaaaaac....
....baaccaac....
....caaaaaac....
....DccccccD....
....BAAAAAAC....
....BAAAAAAC....
....BAAAAAAC....
....BAAAAAAC....
....BAAAAAAC....
....BAAAAAAC....
....BAAAAAAC....
....BAAAAACC....
....CCCCCCCD....
................
................";
/// 屋瓦:兩排弧形的瓦
const TILES: &str = "
................
..bbac.bbac.bb..
.bbaacbbaacbbaa.
.baaacbaaacbaac.
.baaacbaaacbaac.
.aaaccaaaccaacc.
.ccccdccccdcccd.
.kddkkkddkkkddk.
.bbacbbbacbbbac.
.baacbbaacbbaac.
.baaacbaaacbaac.
.aaaccaaaccaacc.
.ccccdccccdcccd.
..dd...dd...dd..
................
................";
/// 捲起來的蓆子
const ROLL: &str = "
................
................
................
....bbbbbbbbbb..
..bbbbbbbbbbbbb.
.akkkabbbbbbbbb.
.kaaakaaaaaaaaa.
.kakakaaaaaaaaa.
.kaakaaaaaaaaaa.
.akkaacccccccccc
..aacccccccccccc
....dddddddddddc
.........cccccc.
................
................
................";
/// 幾塊踏腳石
const STEPS: &str = "
................
....bbbbb.......
..bbbaaaac......
..baaaaaac.bbb..
..caaaaacdbbaac.
...cccccd.baaac.
....ddd..bbaaac.
..........caacd.
..bbbb.....ccd..
.bbaaabb........
.baaaaaacbbbb...
.caaaaaacbaaaac.
..ccaacccaaaaac.
...dddd.ccaaccd.
..........dddd..
................";
const BUSH: &str = "
................
.....BBBB.......
...BBBBBAABB....
..BBBBBAAABBBA..
..BBBAAAABBBAAC.
.BBBAAAAABBAAAC.
.BBAAAACABAAACC.
.AAAAACCAAAACCC.
.AABBAACAAACCCD.
.CABBBAACAACCCD.
.CAABAAACCCCCD..
..CCAACCCCCDDD..
...CCCCDDDDDD...
.....DD..DD.....
................
................";
const SHARDS: &str = "
................
.......BB.......
......BBAC......
......BAAC......
..B..BBAAC......
.BBC.BBAAC..B...
.BAC.BBAAACBBC..
.BACBBBAAACBAC..
.BAABBBAAACBACC.
.BAABBBAAACAACC.
.BAABBAAAAAAACC.
.CAABBAAAAAACCC.
..CAAAAAAACCCC..
...CCCCCCDDDD...
................
................";
const DROP: &str = "
................
.......BB.......
.......BB.......
......BBAA......
......BAAA......
.....BBAAAC.....
.....BAAAAC.....
....BBAAAACC....
....BAAAAAAC....
...BBAAAAAACC...
...BAAAAAAACC...
...AAAAAAAACC...
...CAAAAAACCC...
....CCCCCCCC....
.....DDDDDD.....
................";
/// 半磚:一片厚瓦或厚板
const SLAB: &str = "
................
................
................
................
................
................
..bbbbbbbbbbbb..
.bbbaaaaaaaaaac.
.aaaaaaaaaaaaac.
.BAAAAAAAAAAACC.
.AAAAAAAAAAAACC.
.CCCCCCCCCCCCDD.
................
................
................
................";
const STEEP: &str = "
................
............bb..
...........bbaC.
..........bbaCC.
.........bbaCAC.
........bbaCAAC.
.......bbaCAAAC.
......bbaCAAAAC.
.....bbaCAAAAAC.
....bbaCAAAAAAC.
...bbaCAAAAAAAC.
..bbaCAAAAAAAAC.
.bbaCAAAAAAAAAC.
.CCCCCCCCCCCCCD.
................
................";
const GENTLE: &str = "
................
................
................
................
................
............bb..
..........bbaaC.
........bbaaCCC.
......bbaaCAAAC.
....bbaaCAAAAAC.
..bbaaCAAAAAAAC.
.baaCAAAAAAAAAC.
.CCCCCCCCCCCCCD.
................
................
................";
const LAMP: &str = "
......kkkk......
.....kkkkkk.....
...BBBAAAAAC....
..BBAAAAAAAACC..
..CCCCCCCCCCCC..
.BBAAAAAAAAAACC.
.BAAAAAAAAAAACC.
.CCCCCCCCCCCCCD.
.BAAAAAAAAAAACC.
.BBAAAAAAAAAACC.
..CCCCCCCCCCCD..
..BAAAAAAAAACC..
...CCAAAAACCC...
.....kkkkkk.....
.......kk.......
.......kk.......";
const STONE_LAMP: &str = "
.......bb.......
......bbaa......
....bbbaaacc....
..bbbaaaaaaccc..
.bbaaaaaaaaaacc.
.dddddddddddddd.
...BBAAAAAACC...
...BAAAAAAAAC...
...BAAAAAAAAC...
...BAAAAAAAAC...
...CCCCCCCCCC...
.....BAAAAC.....
.....BAAAAC.....
...bbbaaaaccc...
..dddddddddddd..
................";
const HUT: &str = "
................
.......bb.......
.....bbbaaa.....
...bbbbaaaaac...
.bbbbaaaaaaaacc.
.dddddddddddddd.
...BAAkkkkAAC...
...BAkkkkkkAC...
...BAkkkkkkAC...
...BAkkkkkkAC...
...BAAAAAAAAC...
...CCCCCCCCCD...
..CCCCCCCCCCCC..
.DDDDDDDDDDDDDD.
................
................";
const BOX: &str = "
................
................
...BBBBBBBBBB...
..BBAAAAAAAACC..
.BAAAAAAAAAAACC.
.BAAAAAAAAAAACC.
.BAAAAAAAAAAACC.
.BAAAAAAAAAAACC.
.BAAAAAAAAAAACC.
.BAAAAAAAAAAACC.
.BAAAAAAAAAAACC.
.BAAAAAAAAAAACC.
.CCCCCCCCCCCCCD.
..DDDDDDDDDDDD..
................
................";

/// 用上面(top)、側面(side)兩層材質填滿剪影
fn cut(tex: &[u8], top: usize, side: usize, shape: &str) -> Icon {
    sprite(|s| {
        for (y, row) in shape.lines().skip(1).enumerate() {
            for (x, ch) in row.bytes().enumerate().filter(|q| q.1 != b'.') {
                let k = (if ch.is_ascii_lowercase() { top } else { side } * TEX * TEX + y * TEX + x) * 4;
                // 看得穿的地方墊一層底色:玻璃是淡淡的天色,樹葉是裡面的暗處
                let a = tex[k + 3] as f32 / 255.0;
                let back = if shape == BUSH { [34.0, 74.0, 44.0] } else { [206.0, 230.0, 240.0] };
                let c = [0, 1, 2].map(|j| tex[k + j] as f32 * a + back[j] * (1.0 - a));
                let light = match ch.to_ascii_lowercase() {
                    b'a' => 1.0,
                    b'b' => 1.2,
                    b'c' => 0.78,
                    b'd' => 0.6,
                    _ => 0.42,
                };
                s.set(x as f32, y as f32, shade_c(c, light));
            }
        }
    })
}

fn block_icon(tex: &[u8], id: u8) -> Option<Icon> {
    let shape = match id {
        STONE | COAL | IRON | DIAMOND | HIHI | BASALT | MAGMA => ROCK,
        SAND | DIRT | GRASS | GRAVEL | SNOWB | FARM..=FARM_FW => HEAP,
        WOOD => LOG,
        PLANK | CEDAR | LACQUER => BOARDS,
        GLASS | SHOJI | PLASTER => PANEL,
        TIMBER | BAMBOO => POST,
        ROOF => TILES,
        TATAMI => ROLL,
        PAVING => STEPS,
        LEAF | SUGI => BUSH,
        ICE => SHARDS,
        WATER | LAVA => DROP,
        SLAB_ROOF | SLAB_WOOD => SLAB,
        LANTERN => LAMP,
        TOURO => STONE_LAMP,
        SHRINE => HUT,
        _ if id as Id == items::STEEP => STEEP,
        _ if id as Id == items::GENTLE => GENTLE,
        CHEST0 => BOX,
        _ => return None,
    };
    let top = textures::layer(id, 0);
    let side = match id {
        SNOWB => top,
        // 箱子畫有鎖扣的那一面
        CHEST0 => textures::layer(id, 1) + 2,
        _ => textures::layer(id, 1),
    };
    Some(cut(tex, top, side, shape))
}

struct Sprite {
    px: [Option<C>; 256],
}
impl Sprite {
    fn set(&mut self, x: f32, y: f32, c: C) {
        let (x, y) = (jround(x), jround(y));
        if (0..16).contains(&x) && (0..16).contains(&y) {
            self.px[(y * 16 + x) as usize] = Some(c);
        }
    }
}

/// 同一個色系超過 4 個顏色就照亮度分成 4 階,每階換成那一階的平均色
fn px_tones(px: &mut [Option<C>; 256]) {
    let lum = |c: C| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    let mut fam: Vec<(C, Vec<usize>)> = Vec::new();
    for (i, c) in px.iter().enumerate() {
        let Some(c) = *c else { continue };
        if c[0].min(c[1]).min(c[2]) > 247.0 {
            continue;
        }
        let t = c[0] + c[1] + c[2] + 30.0;
        let h = [c[0] / t, c[1] / t, c[2] / t];
        match fam.iter_mut().find(|f| (f.0[0] - h[0]).abs() + (f.0[1] - h[1]).abs() + (f.0[2] - h[2]).abs() < 0.07) {
            Some(f) => f.1.push(i),
            None => fam.push((h, vec![i])),
        }
    }
    for (_, l) in fam.iter_mut() {
        let mut kinds: Vec<[i32; 3]> = l.iter().map(|&i| px[i].unwrap().map(|v| jround(v))).collect();
        kinds.sort_unstable();
        kinds.dedup();
        if kinds.len() <= 4 {
            continue;
        }
        // 亮的在前(JavaScript 的 sort 是穩定的,一樣亮的照原來順序)
        l.sort_by(|&a, &b| lum(px[b].unwrap()).partial_cmp(&lum(px[a].unwrap())).unwrap());
        let n = l.len() as f32;
        let tone = |k: usize| {
            let r = k as f32 / n;
            (r >= 0.15) as usize + (r >= 0.6) as usize + (r >= 0.9) as usize
        };
        let mut sum = [[0.0f32; 4]; 4];
        for (k, &i) in l.iter().enumerate() {
            let m = &mut sum[tone(k)];
            let c = px[i].unwrap();
            for j in 0..3 {
                m[j] += c[j];
            }
            m[3] += 1.0;
        }
        for (k, &i) in l.iter().enumerate() {
            let m = sum[tone(k)];
            px[i] = Some([0, 1, 2].map(|j| jround(m[j] / m[3]) as f32));
        }
    }
}

fn sprite(draw: impl FnOnce(&mut Sprite)) -> Icon {
    let mut s = Sprite { px: [None; 256] };
    draw(&mut s);
    px_tones(&mut s.px);
    let mut out = vec![0u8; 256 * 4];
    for i in 0..256 {
        let c = match s.px[i] {
            Some(c) => c,
            None => {
                let (x, y) = (i & 15, i >> 4);
                let p = &s.px;
                if (x > 0 && p[i - 1].is_some())
                    || (x < 15 && p[i + 1].is_some())
                    || (y > 0 && p[i - 16].is_some())
                    || (y < 15 && p[i + 16].is_some())
                {
                    PX_OUTLINE
                } else {
                    continue;
                }
            }
        };
        for j in 0..3 {
            out[i * 4 + j] = c[j].round().clamp(0.0, 255.0) as u8;
        }
        out[i * 4 + 3] = 255;
    }
    Icon { size: 16, rgba: out }
}

/// 一層材質原樣當小圖(雜草這種平面的)
fn flat(tex: &[u8], layer: usize) -> Icon {
    Icon { size: 16, rgba: tex[layer * 1024..(layer + 1) * 1024].to_vec() }
}

fn handle(s: &mut Sprite, len: i32) {
    for i in 0..=len {
        let i = i as f32;
        s.set(2.0 + i, 13.0 - i, STICK_D);
        s.set(3.0 + i, 13.0 - i, STICK_L);
    }
}

fn tool_sprite(kind: items::Tool, col: C) -> Icon {
    use items::Tool::*;
    let (hi, lo) = (shade_c(col, 1.25), shade_c(col, 0.7));
    sprite(|s| {
        if kind == Sword {
            // 刀:刀身斜著,圓的刀鍔;刀柄纏深色的線、露出白色的菱形
            for i in 0..10 {
                let f = i as f32;
                s.set(5.0 + f, 10.0 - f, if i > 7 { hi } else { col });
                s.set(6.0 + f, 10.0 - f, hi);
                s.set(5.0 + f, 9.0 - f, lo);
            }
            for (x, y) in [(4.0, 10.0), (3.0, 11.0), (4.0, 11.0), (5.0, 11.0), (4.0, 12.0)] {
                s.set(x, y, [96.0, 80.0, 52.0]);
            }
            s.set(3.0, 12.0, [58.0, 56.0, 82.0]);
            s.set(2.0, 13.0, [226.0, 220.0, 200.0]);
            s.set(1.0, 14.0, [58.0, 56.0, 82.0]);
            return;
        }
        handle(s, if kind == Pick { 9 } else { 8 });
        match kind {
            Pick => {
                let mut t = -1.0f32;
                while t <= 1.001 {
                    let bx = 11.6 + t * 6.0 * 0.707 - t * t * 2.2 * 0.707;
                    let by = 3.6 + t * 6.0 * 0.707 + t * t * 2.2 * 0.707;
                    s.set(bx, by, col);
                    s.set(bx + 0.7, by - 0.7, hi);
                    s.set(bx - 0.7, by + 0.7, lo);
                    t += 0.02;
                }
            }
            Axe => {
                for y in 0..16 {
                    for x in 0..16 {
                        let (rx, ry) = (x as f32 - 10.5, y as f32 - 4.5);
                        let (a, b) = ((rx - ry) * 0.707, (-rx - ry) * 0.707);
                        if a > -3.6 && a < 1.8 && b > -0.8 && b < 5.2 - ((a + 0.9).abs() - 1.6).max(0.0) * 0.9 {
                            s.set(x as f32, y as f32, if b > 4.0 { hi } else if b < 0.6 { lo } else { col });
                        }
                    }
                }
            }
            Hoe => {
                for x in 8..=12 {
                    s.set(x as f32, 2.0, hi);
                    s.set(x as f32, 3.0, if x == 8 { lo } else { col });
                }
                s.set(12.0, 4.0, col);
                s.set(11.0, 4.0, lo);
            }
            _ => {
                for y in 0..=7 {
                    for x in 8..=15 {
                        let (dx, dy) = (x as f32 - 12.0, y as f32 - 3.5);
                        if dx * dx + dy * dy < 7.5 {
                            s.set(x as f32, y as f32, if dx + dy < -1.5 { hi } else if dx + dy > 1.5 { lo } else { col });
                        }
                    }
                }
            }
        }
    })
}

fn pail(fill: u8) -> Icon {
    // 銅壺:圓肚子、短脖子,肩上接一條竹提把;壺口看得到裝了什麼
    sprite(|s| {
        // 提把先畫,壺身蓋在上面
        for q in 0..=24 {
            let a = std::f32::consts::PI * (1.0 + q as f32 / 24.0);
            s.set((7.5 + a.cos() * 5.2).round(), (8.0 + a.sin() * 7.0).round(), [176.0, 150.0, 84.0]);
        }
        for y in 7..15 {
            for x in 2..14 {
                let (xf, yf) = (x as f32, y as f32);
                if ((xf - 7.5) / 5.6).hypot((yf - 10.8) / 4.0) >= 1.0 {
                    continue;
                }
                let l = (xf - 4.5).hypot(yf - 8.5);
                let c = if l < 1.6 { [240.0, 186.0, 132.0] } else if xf < 7.0 { [214.0, 140.0, 86.0] } else if xf < 11.0 { [184.0, 108.0, 64.0] } else { [138.0, 76.0, 46.0] };
                s.set(xf, yf, c);
            }
        }
        // 肚子上一圈箍
        for x in 3..13 {
            s.set(x as f32, 11.0, [120.0, 66.0, 40.0]);
        }
        // 脖子和壺口
        for y in 5..7 {
            for x in 6..10 {
                s.set(x as f32, y as f32, if x < 8 { [214.0, 140.0, 86.0] } else { [162.0, 94.0, 56.0] });
            }
        }
        for x in 5..11 {
            s.set(x as f32, 4.0, [196.0, 122.0, 74.0]);
        }
        for x in 6..10 {
            let c = match fill {
                1 => if x % 2 == 0 { [60.0, 120.0, 220.0] } else { [120.0, 180.0, 250.0] },
                2 => if x % 2 == 0 { [236.0, 88.0, 22.0] } else { [255.0, 196.0, 70.0] },
                _ => [70.0, 40.0, 26.0],
            };
            s.set(x as f32, 4.0, c);
        }
    })
}

fn sprinkler(col: C) -> Icon {
    sprite(|s| {
        for x in 4..12 {
            s.set(x as f32, 14.0, shade_c(col, 0.7));
        }
        for y in 7..14 {
            s.set(7.0, y as f32, col);
            s.set(8.0, y as f32, shade_c(col, 0.8));
        }
        for x in 5..11 {
            s.set(x as f32, 6.0, shade_c(col, 1.15));
        }
        for x in 6..10 {
            s.set(x as f32, 5.0, col);
        }
        for (x, y) in [(3, 3), (12, 3), (2, 6), (13, 6), (5, 1), (10, 1)] {
            s.set(x as f32, y as f32, [120.0, 190.0, 250.0]);
        }
    })
}

/// 所有物品的小圖。tex 是 `textures::make()` 的材質。
pub fn make(tex: &[u8]) -> HashMap<Id, Icon> {
    let mut m: HashMap<Id, Icon> = HashMap::new();
    for id in 1..BLOOM0 {
        if let Some(ic) = block_icon(tex, id) {
            m.insert(id as Id, ic);
        }
    }
    // 拉門:木框、紙格子、木頭腰板、門把
    m.insert(
        DOOR0 as Id,
        sprite(|s| {
            for y in 0..16 {
                for x in 4..12 {
                    let c = if x == 4 || x == 11 || y == 0 || y == 15 {
                        [118.0, 86.0, 54.0]
                    } else if y == 9 {
                        [146.0, 110.0, 70.0]
                    } else if y > 9 {
                        if x == 7 { [112.0, 78.0, 46.0] } else { [170.0, 126.0, 80.0] }
                    } else if x == 7 || y == 3 || y == 6 {
                        [158.0, 122.0, 80.0]
                    } else {
                        [246.0, 242.0, 229.0]
                    };
                    s.set(x as f32, y as f32, c);
                }
            }
            for y in 7..9 {
                s.set(10.0, y as f32, [52.0, 40.0, 32.0]);
            }
        }),
    );
    // 結界釘:釘頭、朱紅繩、往下變尖
    m.insert(
        NAIL as Id,
        sprite(|s| {
            for x in 5..11 {
                s.set(x as f32, 2.0, [176.0, 180.0, 190.0]);
                s.set(x as f32, 3.0, [128.0, 132.0, 142.0]);
            }
            for y in 4..14 {
                s.set(7.0, y as f32, [150.0, 154.0, 164.0]);
                s.set(8.0, y as f32, [98.0, 102.0, 112.0]);
            }
            s.set(7.0, 14.0, [120.0, 124.0, 134.0]);
            for x in 6..10 {
                s.set(x as f32, 6.0, [214.0, 62.0, 42.0]);
                s.set(x as f32, 7.0, [172.0, 44.0, 32.0]);
            }
        }),
    );
    // 竹燈籠:竹竿、和紙燈箱、竹皮小屋頂
    m.insert(
        TORCH as Id,
        sprite(|s| {
            for y in 9..16 {
                let node = y == 12;
                s.set(7.0, y as f32, if node { [96.0, 126.0, 62.0] } else { [138.0, 172.0, 86.0] });
                s.set(8.0, y as f32, if node { [80.0, 106.0, 52.0] } else { [108.0, 140.0, 66.0] });
            }
            for y in 3..9 {
                for x in 5..11 {
                    let frame = x == 5 || x == 10 || y == 3 || y == 8;
                    let c = if frame {
                        [84.0, 62.0, 40.0]
                    } else if y == 5 {
                        [236.0, 198.0, 132.0]
                    } else if x == 6 || x == 9 {
                        [255.0, 222.0, 160.0]
                    } else {
                        [255.0, 238.0, 190.0]
                    };
                    s.set(x as f32, y as f32, c);
                }
            }
            for x in 4..12 {
                s.set(x as f32, 2.0, if x == 4 || x == 11 { [62.0, 46.0, 32.0] } else { [92.0, 70.0, 46.0] });
            }
            s.set(7.0, 1.0, [70.0, 52.0, 36.0]);
            s.set(8.0, 1.0, [70.0, 52.0, 36.0]);
        }),
    );
    m.insert(
        items::STICK,
        sprite(|s| {
            for i in 0..10 {
                let i = i as f32;
                s.set(3.0 + i, 12.0 - i, STICK_D);
                s.set(4.0 + i, 12.0 - i, STICK_L);
            }
        }),
    );
    m.insert(
        items::ARROW,
        sprite(|s| {
            for i in 0..10 {
                let i = i as f32;
                s.set(3.0 + i, 12.0 - i, STICK_L);
            }
            for (x, y, c) in [
                (13, 1, 200.0),
                (12, 1, 150.0),
                (13, 2, 150.0),
                (12, 2, 220.0),
                (11, 3, 170.0),
            ] {
                s.set(x as f32, y as f32, [c, c, c + 5.0]);
            }
            for (x, y, c) in [(2, 12, 240.0), (3, 13, 240.0), (1, 12, 210.0), (3, 14, 210.0), (2, 14, 230.0), (1, 13, 230.0)] {
                s.set(x as f32, y as f32, [c, c, c]);
            }
        }),
    );
    m.insert(
        items::BOW,
        sprite(|s| {
            let mut a = std::f32::consts::PI;
            while a <= 1.5 * std::f32::consts::PI + 0.01 {
                s.set(14.0 + a.cos() * 11.5, 14.0 + a.sin() * 11.5, [140.0, 100.0, 55.0]);
                s.set(14.0 + a.cos() * 12.4, 14.0 + a.sin() * 12.4, [104.0, 72.0, 38.0]);
                a += 0.03;
            }
            for x in 3..=13 {
                s.set(x as f32, 16.4 - x as f32, [230.0, 230.0, 222.0]);
            }
        }),
    );
    m.insert(
        items::COAL_ITEM,
        sprite(|s| {
            let mut r = Rng::new(91);
            for y in 3..14 {
                for x in 2..14 {
                    let (dx, dy) = ((x as f32 - 7.5) / 5.5, (y as f32 - 8.5) / 4.8);
                    if dx * dx + dy * dy < 1.0 - r.next() * 0.25 {
                        let c = if r.next() < 0.2 { [72.0, 72.0, 76.0] } else { [34.0, 34.0, 36.0] };
                        s.set(x as f32, y as f32, c);
                    }
                }
            }
        }),
    );
    // 錠:上面、前面最上一排、前面、側面的顏色
    for (id, [t, e, f, d]) in [
        (items::IRON_INGOT, [[240.0, 236.0, 228.0], [214.0, 206.0, 196.0], [196.0, 188.0, 178.0], [150.0, 142.0, 134.0]]),
        (items::HIHI_ITEM, [[255.0, 206.0, 120.0], [246.0, 120.0, 78.0], [220.0, 68.0, 54.0], [150.0, 36.0, 42.0]]),
    ] {
        m.insert(
            id,
            sprite(|s| {
                for y in 5..12 {
                    for x in 1..15 {
                        let (xf, yf) = (x as f32, y as f32);
                        let top = y < 8 && xf >= 4.0 - (yf - 5.0) && xf <= 13.0 - (yf - 5.0) + 1.0 && xf >= 1.0 + (7.0 - yf);
                        let front = y >= 8 && (2..=12).contains(&x);
                        let side = y >= 8 && x > 12 && xf <= 14.0 - (yf - 8.0) * 0.6;
                        if top {
                            s.set(xf, yf, t);
                        } else if front {
                            s.set(xf, yf, if y == 8 { e } else { f });
                        } else if side {
                            s.set(xf, yf, d);
                        }
                    }
                }
            }),
        );
    }
    m.insert(
        items::DIAMOND_ITEM,
        // 翠玉:一顆勾玉(大圓的一半 + 上面的頭 - 下面挖掉),頭上有穿繩的洞
        sprite(|s| {
            let (r, hr, br) = (6.8f32, 6.8 * 0.58, 6.8 * 0.44);
            let (ca, sa) = ((-0.35f32).cos(), (-0.35f32).sin());
            for y in 0..16 {
                for x in 0..16 {
                    let (xf, yf) = (x as f32 + 0.5 - 8.0, y as f32 + 0.5 - 8.0);
                    let (u, v) = (xf * ca + yf * sa, -xf * sa + yf * ca);
                    let head = (u + 0.3).hypot(v + r - hr);
                    let inside = (u.hypot(v) < r && u < 0.4 && u.hypot(v - (r - br)) >= br) || head < hr;
                    if !inside || head < 1.0 {
                        continue;
                    }
                    let c = if (u + 2.2).hypot(v + r - hr + 1.4) < 1.2 {
                        [184.0, 240.0, 202.0]
                    } else if x + y < 14 {
                        [112.0, 208.0, 148.0]
                    } else if x + y < 20 {
                        [80.0, 172.0, 118.0]
                    } else {
                        [48.0, 130.0, 90.0]
                    };
                    s.set(x as f32, y as f32, c);
                }
            }
        }),
    );
    m.insert(
        items::DARK_CORE,
        sprite(|s| {
            for y in 2..15 {
                for x in 2..15 {
                    let (dx, dy) = (x as f32 - 8.0, y as f32 - 8.5);
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < 5.6 {
                        let c = if d < 1.8 {
                            [236.0, 190.0, 255.0]
                        } else if dx + dy < -3.0 {
                            [170.0, 110.0, 220.0]
                        } else if d > 4.4 {
                            [70.0, 36.0, 100.0]
                        } else {
                            [123.0, 79.0, 168.0]
                        };
                        s.set(x as f32, y as f32, c);
                    }
                }
            }
        }),
    );
    // 各區域的素材:破傘紙、天狗羽、琥珀、熔岩核心、冰晶;地底的冥骨
    for k in 0..6 {
        m.insert(items::MAT0 + k as Id, mat_icon(k));
    }
    const TIER_C: [C; 6] = [[0.0; 3], [168.0, 128.0, 76.0], [140.0, 140.0, 140.0], [226.0, 226.0, 226.0], [96.0, 196.0, 138.0], [232.0, 84.0, 58.0]];
    for id in items::all() {
        if let Some((k, t)) = items::info(id).tool {
            m.insert(id, tool_sprite(k, if id == items::YOMI_SWORD { [104.0, 132.0, 214.0] } else { TIER_C[t as usize] }));
        }
    }
    m.insert(
        items::CAN,
        sprite(|s| {
            for y in 6..14 {
                for x in 3..11 {
                    s.set(x as f32, y as f32, if x < 5 { [150.0, 200.0, 214.0] } else { [110.0, 168.0, 186.0] });
                }
            }
            for q in 0..5 {
                s.set(11.0 + q as f32, 8.0 - q as f32 * 0.8, [110.0, 168.0, 186.0]);
            }
            for x in 4..10 {
                s.set(x as f32, 4.0, [90.0, 140.0, 160.0]);
            }
            s.set(4.0, 5.0, [90.0, 140.0, 160.0]);
            s.set(9.0, 5.0, [90.0, 140.0, 160.0]);
            s.set(15.0, 3.0, [120.0, 190.0, 250.0]);
            s.set(14.0, 2.0, [120.0, 190.0, 250.0]);
        }),
    );
    m.insert(items::BUCKET, pail(0));
    m.insert(items::WATER_BUCKET, pail(1));
    m.insert(items::LAVA_BUCKET, pail(2));
    m.insert(
        items::FERT,
        sprite(|s| {
            for y in 5..15 {
                for x in 3..13 {
                    if !(y < 7 && (x < 5 || x > 10)) {
                        s.set(x as f32, y as f32, if x < 6 { [176.0, 140.0, 90.0] } else { [140.0, 106.0, 64.0] });
                    }
                }
            }
            for x in 5..11 {
                s.set(x as f32, 4.0, [110.0, 84.0, 50.0]);
            }
            s.set(7.0, 9.0, [90.0, 170.0, 70.0]);
            s.set(8.0, 8.0, [110.0, 190.0, 80.0]);
            s.set(8.0, 10.0, [90.0, 170.0, 70.0]);
            s.set(7.0, 11.0, [70.0, 140.0, 60.0]);
        }),
    );
    m.insert(SPRINK as Id, sprinkler([160.0, 166.0, 174.0]));
    m.insert(SPRINK2 as Id, sprinkler([226.0, 190.0, 80.0]));
    m.insert(
        BED as Id,
        sprite(|s| {
            for y in 7..12 {
                for x in 1..15 {
                    let c = if x < 5 {
                        [244.0, 242.0, 236.0]
                    } else if y == 7 {
                        [226.0, 80.0, 64.0]
                    } else {
                        [200.0, 58.0, 48.0]
                    };
                    s.set(x as f32, y as f32, c);
                }
            }
            for y in 12..15 {
                s.set(1.0, y as f32, [140.0, 100.0, 60.0]);
                s.set(14.0, y as f32, [140.0, 100.0, 60.0]);
            }
            for x in 1..15 {
                s.set(x as f32, 12.0, [150.0, 110.0, 64.0]);
            }
        }),
    );
    m.insert(TALL as Id, flat(tex, textures::TALL_L));
    m.insert(SUSUKI as Id, flat(tex, textures::layer(SUSUKI, 0)));
    // 同一樣東西的其他方向、上下半(拿不到,只有圖示清單會問):跟掉下來的那個一樣
    for b in 1..BLOOM0 {
        if !m.contains_key(&(b as Id))
            && let Some(ic) = m.get(&items::drop_of(b))
        {
            let ic = Icon { size: ic.size, rgba: ic.rgba.clone() };
            m.insert(b as Id, ic);
        }
    }
    // 錫杖(陰陽師)和式神使的御幣(不是物品,放技能時拿在手上):木棒斜著
    let pole = |s: &mut Sprite| {
        for i in 0..10 {
            let i = i as f32;
            s.set(2.0 + i, 13.0 - i, STICK_D);
            s.set(3.0 + i, 13.0 - i, STICK_L);
        }
    };
    // 錫杖:頂上一個金屬圈,圈上掛兩個小環
    m.insert(
        items::STAFF,
        sprite(|s| {
            pole(s);
            for y in 0..16 {
                for x in 0..16 {
                    let (dx, dy) = (x as f32 - 12.0, y as f32 - 3.0);
                    let d = dx.hypot(dy);
                    if (1.4..2.6).contains(&d) {
                        s.set(x as f32, y as f32, if dx + dy < 0.0 { [236.0, 226.0, 190.0] } else { [176.0, 160.0, 120.0] });
                    }
                }
            }
            for (x, y) in [(9.0, 4.0), (9.0, 5.0), (14.0, 6.0), (14.0, 7.0)] {
                s.set(x, y, [210.0, 196.0, 150.0]);
            }
        }),
    );
    // 御幣:頂上兩條白紙,一折一折往下垂
    m.insert(
        ROD_ICON,
        sprite(|s| {
            pole(s);
            for (x0, y0) in [(9.0, 2.0), (13.0, 4.0)] {
                for k in 0..5 {
                    let k = k as f32;
                    let x = x0 + if (k as i32) % 2 == 0 { 0.0 } else { 1.0 };
                    s.set(x, y0 + k, [246.0, 244.0, 236.0]);
                    s.set(x + 1.0, y0 + k, if (k as i32) % 2 == 0 { [222.0, 218.0, 206.0] } else { [246.0, 244.0, 236.0] });
                }
            }
        }),
    );
    // 技能卷:捲好的卷軸,外面包職業顏色的布,上下兩根木軸,中間貼一張白色的題簽、綁金色的繩子
    for (i, c) in [[196.0, 60.0, 52.0], [64.0, 150.0, 80.0], [60.0, 110.0, 200.0], [132.0, 80.0, 190.0]].into_iter().enumerate() {
        m.insert(
            items::BOOK0 + i as Id,
            sprite(|s| {
                for y in 3..13 {
                    for x in 4..12 {
                        let col = if x == 9 && (4..10).contains(&y) {
                            [240.0, 234.0, 214.0]
                        } else if x == 4 {
                            shade_c(c, 1.25)
                        } else if x == 11 {
                            shade_c(c, 0.7)
                        } else {
                            c
                        };
                        s.set(x as f32, y as f32, col);
                    }
                }
                for x in 3..13 {
                    s.set(x as f32, 2.0, [126.0, 88.0, 50.0]);
                    s.set(x as f32, 13.0, [126.0, 88.0, 50.0]);
                }
                for x in 4..12 {
                    s.set(x as f32, 10.0, [242.0, 201.0, 76.0]);
                }
            }),
        );
    }
    // 修練卷軸:捲起來的紙(高級的有金邊)
    for (id, edge) in [(items::SCROLL, [232.0, 217.0, 176.0]), (items::SCROLL2, [242.0, 201.0, 76.0])] {
        m.insert(
            id,
            sprite(|s| {
                for y in 3..13 {
                    for x in 3..13 {
                        let c = if y == 3 || y == 12 { edge } else { [232.0, 217.0, 176.0] };
                        s.set(x as f32, y as f32, c);
                    }
                }
                for y in 2..14 {
                    s.set(2.0, y as f32, [150.0, 110.0, 60.0]);
                    s.set(13.0, y as f32, [150.0, 110.0, 60.0]);
                }
                for y in [5, 7, 9] {
                    for x in 5..11 {
                        s.set(x as f32, y as f32, [150.0, 120.0, 80.0]);
                    }
                }
            }),
        );
    }
    // 契約符:上下紅邊的長符紙,一隻閉著的鬼眼、三道墨、紅色的印
    m.insert(
        items::PACT,
        sprite(|s| {
            let (paper, red, ink) = ([246.0, 238.0, 212.0], [196.0, 52.0, 44.0], [44.0, 36.0, 40.0]);
            for y in 1..15 {
                for x in 4..12 {
                    s.set(x as f32, y as f32, if y < 3 || y == 14 { red } else { paper });
                }
            }
            for (x, y) in [(6, 5), (7, 4), (8, 4), (9, 5), (6, 6), (7, 7), (8, 7), (9, 6), (7, 9), (8, 9), (6, 10), (9, 10)] {
                s.set(x as f32, y as f32, ink);
            }
            for (x, y) in [(7, 5), (8, 5), (7, 6), (8, 6), (7, 11), (8, 11), (7, 12), (8, 12)] {
                s.set(x as f32, y as f32, red);
            }
        }),
    );
    // 藏寶圖:邊緣破破的舊紙,虛線走到紅色的叉叉
    m.insert(
        items::TREASURE_MAP,
        sprite(|s| {
            for y in 2..14 {
                for x in 1..15 {
                    let torn = matches!((x, y), (1, 2) | (2, 2) | (14, 2) | (1, 7) | (14, 9) | (1, 13) | (13, 13) | (14, 13) | (7, 13));
                    if !torn {
                        let edge = x == 1 || x == 14 || y == 2 || y == 13;
                        s.set(x as f32, y as f32, if edge { [186.0, 150.0, 92.0] } else { [234.0, 216.0, 168.0] });
                    }
                }
            }
            for (x, y) in [(3, 11), (4, 10), (6, 10), (7, 9), (8, 7)] {
                s.set(x as f32, y as f32, [120.0, 82.0, 44.0]);
            }
            for (x, y) in [(3, 5), (4, 4), (5, 5), (4, 5)] {
                s.set(x as f32, y as f32, [92.0, 140.0, 84.0]);
            }
            for (x, y) in [(9, 4), (10, 5), (11, 6), (12, 7), (12, 4), (11, 5), (10, 6), (9, 7)] {
                s.set(x as f32, y as f32, [206.0, 44.0, 36.0]);
            }
        }),
    );
    farm_icons(&mut m);
    pet_icons(&mut m);
    stage7_icons(&mut m);
    m
}

/// 各區的顏色(召喚石中間透出來的光):傘紙紅、天狗靛藍、砂丘金、火山橘、雪山冰藍
const MAT_COL: [C; 6] = [[212.0, 72.0, 66.0], [88.0, 104.0, 190.0], [236.0, 164.0, 56.0], [255.0, 110.0, 32.0], [150.0, 214.0, 255.0], [96.0, 150.0, 255.0]];

/// 網頁版 matIcon
fn mat_icon(k: usize) -> Icon {
    if k == 5 {
        // 冥骨:一根斜放的骨頭,兩頭各兩個圓,裂縫裡透出藍光
        return sprite(|s| {
            for y in 0..16 {
                for x in 0..16 {
                    let (xf, yf) = (x as f32, y as f32);
                    let (a, b) = (xf - 7.5, yf - 7.5);
                    let along = (a - b) * std::f32::consts::FRAC_1_SQRT_2;
                    let perp = (a + b) * std::f32::consts::FRAC_1_SQRT_2;
                    let knob = [(-6.2f32, -1.7f32), (-6.2, 1.7), (6.2, -1.7), (6.2, 1.7)].iter().any(|&(p, q)| (along - p).hypot(perp - q) < 2.2);
                    if !knob && (along.abs() > 6.5 || perp.abs() > 1.5) {
                        continue;
                    }
                    let mut c = shade_c([222.0, 214.0, 190.0], 1.06 - 0.09 * perp);
                    if (perp - (along * 1.7).sin() * 0.8).abs() < 0.5 && along.abs() < 3.6 {
                        c = [96.0, 206.0, 255.0];
                    }
                    s.set(xf, yf, c);
                }
            }
        });
    }
    let col = MAT_COL[k];
    if k == 0 {
        // 破傘紙:唐傘撕下來的一片,上窄下寬,下緣撕得參差;兩邊是傘骨,中間一條竹骨,還有一個破洞
        return sprite(|s| {
            for y in 1..15 {
                for x in 0..16 {
                    let (xf, yf) = (x as f32, y as f32);
                    let w = 0.8 + (yf - 1.0) * 0.5;
                    let dx = xf - 7.5 - (yf - 8.0) * 0.12;
                    let torn = [14.0, 12.0, 13.0, 11.0, 14.0, 13.0, 10.0, 12.0, 14.0, 11.0, 13.0, 14.0, 12.0, 13.0, 11.0, 14.0][x];
                    if dx.abs() > w || yf > torn {
                        continue;
                    }
                    let mut c = if dx < -w * 0.35 { [234.0, 120.0, 80.0] } else if dx < w * 0.45 { [214.0, 92.0, 56.0] } else { [170.0, 64.0, 44.0] };
                    if dx.abs() > w - 0.9 {
                        c = [150.0, 58.0, 40.0]; // 兩邊的傘骨
                    }
                    if dx.abs() < 0.5 {
                        c = [176.0, 134.0, 80.0]; // 竹骨
                    }
                    if (xf - 9.5).hypot(yf - 8.5) < 1.2 {
                        continue; // 破洞
                    }
                    s.set(xf, yf, c);
                }
            }
            s.set(6.0, 4.0, [246.0, 170.0, 130.0]);
            s.set(5.0, 6.0, [246.0, 170.0, 130.0]);
        });
    }
    if k == 1 {
        // 天狗羽:一根黑色的長羽毛斜放,白色羽根在左下,羽片帶一點藍色的光澤,邊上有兩道缺口
        return sprite(|s| {
            for y in 0..16 {
                for x in 0..16 {
                    let (a, b) = (x as f32 - 2.5, y as f32 - 13.5);
                    let along = (a - b) * std::f32::consts::FRAC_1_SQRT_2;
                    let perp = (a + b) * std::f32::consts::FRAC_1_SQRT_2;
                    if !(0.0..15.0).contains(&along) {
                        continue;
                    }
                    if along < 4.0 {
                        if perp.abs() < 0.6 {
                            s.set(x as f32, y as f32, [226.0, 220.0, 204.0]);
                        }
                        continue;
                    }
                    let t = (along - 4.0) / 11.0;
                    let w = (std::f32::consts::PI * t).sin().powf(0.6) * if perp < 0.0 { 3.4 } else { 2.6 };
                    if perp.abs() > w {
                        continue;
                    }
                    if perp.abs() > w * 0.45 && [(6.5, 1.0), (10.0, -1.0)].iter().any(|&(n, side)| perp * side > 0.0 && (along - n - perp.abs() * 0.4).abs() < 0.5) {
                        continue; // 缺口
                    }
                    let c = if perp.abs() < 0.5 {
                        [196.0, 190.0, 176.0]
                    } else if perp < 0.0 && perp > -1.8 {
                        [84.0, 96.0, 140.0]
                    } else if perp.abs() > w - 0.9 {
                        [44.0, 42.0, 56.0]
                    } else {
                        [60.0, 60.0, 78.0]
                    };
                    s.set(x as f32, y as f32, c);
                }
            }
        });
    }
    let inside = |x: f32, y: f32| -> bool {
        match k {
            2 => (x - 7.5).hypot(y - 9.5) < 4.6 || ((x - 7.5).abs() < (y - 1.5) * 0.6 && y < 9.5),
            3 => (x - 7.5).hypot(y - 7.5) < 5.6,
            _ => (x - 7.5).abs() * 1.7 + (y - 7.5).abs() < 8.5,
        }
    };
    sprite(|s| {
        for y in 0..16 {
            for x in 0..16 {
                let (xf, yf) = (x as f32, y as f32);
                if !inside(xf, yf) {
                    continue;
                }
                let l = 1.25 - (xf + yf) * 0.03;
                let hot = if k == 3 { (1.0 - (xf - 7.5).hypot(yf - 7.5) / 4.0).max(0.0) } else { 0.0 };
                s.set(xf, yf, [(col[0] * l + hot * 80.0).min(255.0), (col[1] * l + hot * 120.0).min(255.0), (col[2] * l + hot * 60.0).min(255.0)]);
            }
        }
        s.set(5.0, 6.0, [255.0, 255.0, 255.0]);
        s.set(6.0, 5.0, [255.0, 255.0, 240.0]);
    })
}

// ---- 種田的小圖:種子袋、作物、料理(網頁版 seedIcon / produceIcon / dishIcon) ----

/// 整張 16×16 掃一遍,橢圓裡的格子用 f(dx, dy, x, y) 上色
fn disk(s: &mut Sprite, cx: f32, cy: f32, rx: f32, ry: f32, mut f: impl FnMut(f32, f32, f32, f32) -> C) {
    for y in 0..16 {
        for x in 0..16 {
            let (x, y) = (x as f32, y as f32);
            let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
            if dx * dx + dy * dy <= 1.0 {
                s.set(x, y, f(dx, dy, x, y));
            }
        }
    }
}

fn produce_icon(cr: &crate::farm::Crop) -> Icon {
    let f = cr.f;
    let xc = cr.x.unwrap_or(shade_c(f, 0.7));
    let l = cr.l;
    let (fh, fd) = (shade_c(f, 1.2), shade_c(f, 0.75));
    let shade3 = move |dx: f32, dy: f32| if dx + dy < -0.6 { fh } else if dx + dy > 0.7 { fd } else { f };
    let leaf_top = |s: &mut Sprite, x: f32, y: f32| {
        s.set(x, y, l);
        s.set(x - 1.0, y - 1.0, l);
        s.set(x + 1.0, y - 1.0, shade_c(l, 1.2));
        s.set(x, y - 2.0, l);
    };
    let ic = cr.ic;
    sprite(|s| match ic {
        "ear" => {
            for k in 0..3 {
                for q in 0..11 {
                    let c = if q > 5 { if q % 2 == 1 { f } else { fd } } else { shade_c(f, 0.6) };
                    s.set(5.0 + k as f32 * 2.0 + q as f32 * 0.15, 14.0 - q as f32, c);
                }
            }
        }
        "rice" => {
            for k in 0..3 {
                for q in 0..10 {
                    let qq = if q > 6 { (q - 6) as f32 } else { 0.0 };
                    s.set(4.0 + k as f32 * 3.0 + qq * 0.6, 14.0 - q as f32, if q > 5 { f } else { shade_c(l, 0.8) });
                }
            }
        }
        "carrot" => {
            for q in 0..9 {
                let mut w = 0.0;
                while w <= (8 - q) as f32 * 0.35 {
                    s.set(7.0 + w, 5.0 + q as f32, if w != 0.0 { fd } else { f });
                    s.set(7.0 - w, 5.0 + q as f32, f);
                    w += 1.0;
                }
            }
            leaf_top(s, 7.0, 4.0);
        }
        "daikon" => {
            for q in 0..10 {
                let mut w = 0.0;
                while w <= 2.0 - q as f32 * 0.15 {
                    s.set(7.0 + w, 4.0 + q as f32, if w > 1.0 { fd } else { f });
                    s.set(7.0 - w, 4.0 + q as f32, f);
                    w += 1.0;
                }
            }
            leaf_top(s, 7.0, 3.0);
        }
        "potato" | "taro" => disk(s, 7.5, 8.5, 5.0, 4.0, |dx, dy, x, y| if (x as i32 * 5 + y as i32 * 3) % 11 == 0 { fd } else { shade3(dx, dy) }),
        "yam" => disk(s, 7.5, 8.5, 6.0, 3.0, |dx, dy, _, _| shade3(dx, dy)),
        "onion" => {
            disk(s, 7.5, 9.5, 4.5, 4.2, |dx, dy, _, _| shade3(dx, dy));
            s.set(7.0, 4.0, l);
            s.set(8.0, 3.0, l);
            s.set(7.0, 5.0, shade_c(f, 0.8));
        }
        "round" | "bell" | "ume" | "yuzu" => {
            disk(s, 7.5, 9.0, 5.0, if ic == "bell" { 5.2 } else { 4.5 }, |dx, dy, _, _| shade3(dx, dy));
            leaf_top(s, 7.0, 5.0);
        }
        "eggplant" => {
            for q in 0..10 {
                let q = q as f32;
                let mut w = 0.0;
                while w <= 1.4 + q * 0.15 {
                    s.set(8.0 + q * 0.3 + w, 5.0 + q, if w > 1.0 { fd } else { f });
                    s.set(8.0 + q * 0.3 - w, 5.0 + q, fh);
                    w += 1.0;
                }
            }
            leaf_top(s, 8.0, 4.0);
        }
        "chili" => {
            for q in 0..10 {
                let qq = if q > 6 { (q - 6) as f32 } else { 0.0 };
                let qf = q as f32;
                s.set(9.0 - qf * 0.5 + qq, 4.0 + qf, f);
                s.set(10.0 - qf * 0.5 + qq, 4.0 + qf, if q < 8 { fd } else { f });
            }
            s.set(9.0, 3.0, l);
        }
        "pod" => {
            for q in 0..11 {
                let qf = q as f32;
                s.set(3.0 + qf, 11.0 - qf * 0.6, f);
                s.set(3.0 + qf, 12.0 - qf * 0.6, fd);
                if q % 3 == 1 {
                    s.set(3.0 + qf, 10.5 - qf * 0.6, fh);
                }
            }
        }
        "cob" => {
            for q in 0..10 {
                for w in -1i32..=1 {
                    s.set(7.0 + w as f32 + q as f32 * 0.2, 4.0 + q as f32, if (q + w) % 2 != 0 { f } else { fd });
                }
            }
            for q in 0..6 {
                let qf = q as f32;
                s.set(5.0 + qf * 0.2, 8.0 + qf, l);
                s.set(10.0 + qf * 0.2, 8.0 + qf, shade_c(l, 0.8));
            }
        }
        "head" | "cauli" => disk(s, 7.5, 8.5, 5.5, 5.0, |dx, dy, _, _| {
            let r = dx * dx + dy * dy;
            if ic == "cauli" && r > 0.55 {
                l
            } else if r > 0.7 {
                shade_c(f, 0.8)
            } else {
                shade3(dx, dy)
            }
        }),
        "cane" => {
            for k in 0..2 {
                for q in 0..12 {
                    s.set(6.0 + k as f32 * 3.0 + q as f32 * 0.1, 14.0 - q as f32, if q % 4 == 3 { fd } else { f });
                }
            }
            s.set(7.0, 2.0, l);
            s.set(10.0, 2.0, l);
        }
        "berry" => {
            for q in 0..8 {
                let mut w = 0.0f32;
                while w <= 3.5 - q as f32 * 0.45 {
                    let seed = (q + w as i32) % 3 == 1;
                    s.set(7.5 + w, 5.0 + q as f32, if seed { [250.0, 230.0, 120.0] } else { f });
                    s.set(7.5 - w, 5.0 + q as f32, if seed { [250.0, 230.0, 120.0] } else { fh });
                    w += 1.0;
                }
            }
            leaf_top(s, 8.0, 4.0);
        }
        "berries" => {
            for (x, y) in [(6.0, 7.0), (9.0, 6.0), (8.0, 10.0), (5.0, 11.0), (11.0, 10.0)] {
                disk(s, x, y, 1.8, 1.8, |dx, dy, _, _| shade3(dx, dy));
            }
        }
        "grape" => {
            for q in 0..5 {
                for w in 0..=(4 - q) {
                    disk(s, 4.5 + w as f32 * 2.0 + q as f32, 5.0 + q as f32 * 2.0, 1.2, 1.2, |dx, dy, _, _| shade3(dx, dy));
                }
            }
            s.set(8.0, 3.0, l);
        }
        "pumpkin" => {
            disk(s, 7.5, 9.0, 6.0, 4.8, |dx, dy, _, _| if dx.abs() > 0.3 && dx.abs() < 0.45 { fd } else { shade3(dx, dy) });
            s.set(7.0, 4.0, shade_c(l, 0.7));
            s.set(8.0, 3.0, shade_c(l, 0.7));
        }
        "melon" => disk(s, 7.5, 8.5, 6.0, 5.0, |_, _, x, _| if x as i32 % 3 == 0 { xc } else { f }),
        "sunflower" => disk(s, 7.5, 7.5, 6.0, 6.0, |dx, dy, _, _| if dx * dx + dy * dy < 0.35 { xc } else { f }),
        "kiku" => {
            // 菊:很多細花瓣圍成一圈,中間深一點
            disk(s, 7.5, 6.5, 4.6, 4.6, |dx, dy, _, _| {
                if dx * dx + dy * dy < 0.12 {
                    fd
                } else if ((dy.atan2(dx) + 3.2) * 3.8) as i32 % 2 == 0 {
                    f
                } else {
                    fh
                }
            });
            for q in 0..4 {
                s.set(7.5, 11.0 + q as f32, l);
            }
            s.set(9.0, 13.0, l);
        }
        "wasabi" => {
            // 山葵:一截粗粗的綠色根莖,一節一節,頂上冒出葉柄
            disk(s, 7.5, 10.0, 3.0, 4.4, |dx, dy, _, y| if y as i32 % 2 == 0 { fd } else { shade3(dx, dy) });
            leaf_top(s, 7.0, 5.0);
            s.set(9.0, 4.0, l);
            s.set(10.0, 3.0, shade_c(l, 1.2));
        }
        "moon" => {
            for a in 0..5 {
                let a = a as f32 * 1.257 - 1.57;
                for q in 1..6 {
                    s.set(7.5 + a.cos() * q as f32, 7.5 + a.sin() * q as f32, if q > 4 { fh } else { f });
                }
            }
            s.set(7.5, 7.5, [255.0, 255.0, 220.0]);
        }
        "leaf" | "shiso" => {
            for q in 0..11 {
                let qf = q as f32;
                let mut w = 0.0f32;
                while w <= (qf / 10.0 * std::f32::consts::PI).sin() * 3.4 {
                    s.set(4.0 + qf * 0.7 + w * 0.6, 12.0 - qf * 0.7 + w * 0.6, if w != 0.0 { f } else { shade_c(f, 0.7) });
                    s.set(4.0 + qf * 0.7 - w * 0.6, 12.0 - qf * 0.7 - w * 0.6, fh);
                    w += 1.0;
                }
            }
        }
        "star" => {
            for a in 0..5 {
                let a = a as f32 * 1.257 - 1.57;
                for q in 0..6 {
                    s.set(7.5 + a.cos() * q as f32, 7.8 + a.sin() * q as f32, if q < 2 { fh } else { f });
                }
            }
            disk(s, 7.5, 7.8, 2.0, 2.0, |_, _, _, _| fh);
        }
        _ => disk(s, 7.5, 8.5, 5.0, 5.0, |dx, dy, _, _| shade3(dx, dy)),
    })
}

/// 種子:一個小布袋,中間印著作物的顏色
fn seed_icon(cr: &crate::farm::Crop) -> Icon {
    sprite(|s| {
        for y in 5..15 {
            for x in 3..13 {
                let (dx, dy) = ((x as f32 - 7.5) / 5.0, (y as f32 - 10.0) / 5.0);
                if dx * dx + dy * dy * 0.7 <= 1.0 {
                    let c = if dx < -0.4 {
                        [222.0, 196.0, 150.0]
                    } else if dx > 0.5 {
                        [168.0, 136.0, 90.0]
                    } else {
                        [200.0, 170.0, 120.0]
                    };
                    s.set(x as f32, y as f32, c);
                }
            }
        }
        for x in 6..10 {
            s.set(x as f32, 4.0, [150.0, 118.0, 76.0]);
            s.set(x as f32, 3.0, [200.0, 170.0, 120.0]);
        }
        // 袋子上印著作物:小圖縮成一半。平均的時候不算黑框(細的作物會變一團黑),只剩黑框的格子畫成袋子的暗色
        if cr.ic == "ear" {
            // 麥穗太細,縮小就看不出來:直接畫三支
            for (x, top) in [(5, 8), (7, 6), (9, 8)] {
                for y in top..13 {
                    let c = if y < top + 4 { [246.0, 196.0, 52.0] } else { [128.0, 104.0, 44.0] };
                    s.set(x as f32, y as f32, c);
                    if y > top && y < top + 4 {
                        s.set((x + 1) as f32, y as f32, [150.0, 100.0, 30.0]);
                    }
                }
            }
            return;
        }
        let p = produce_icon(cr).rgba;
        for y in 0..8 {
            for x in 0..8 {
                let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| ((y * 2 + b) * 16 + x * 2 + a) * 4);
                let on = four.iter().filter(|&&i| p[i + 3] > 127).count();
                let col: Vec<[f32; 3]> = four.iter().filter(|&&i| p[i + 3] > 127).map(|&i| [0, 1, 2].map(|k| p[i + k] as f32)).filter(|c| *c != PX_OUTLINE.map(f32::round)).collect();
                if on >= 2 {
                    let c = if col.is_empty() { [118.0, 86.0, 54.0] } else { [0, 1, 2].map(|k| col.iter().map(|c| c[k]).sum::<f32>() / col.len() as f32) };
                    // 跟袋子差不多顏色的(馬鈴薯)畫深一點
                    let near = (0..3).map(|k| (c[k] - [200.0, 170.0, 120.0][k]).abs()).sum::<f32>() < 90.0;
                    s.set((x + 4) as f32, (y + 6) as f32, if near { c.map(|v| v * 0.72) } else { c });
                }
            }
        }
    })
}

fn dish_icon(d: &crate::farm::Dish) -> Icon {
    let c = d.col;
    let (ch, cd) = (shade_c(c, 1.18), shade_c(c, 0.78));
    let (w, wd) = ([240.0, 238.0, 232.0], [196.0, 194.0, 188.0]);
    let ic = d.ic;
    sprite(|s| match ic {
        "bread" => disk(s, 7.5, 9.0, 6.5, 4.0, |_, dy, x, _| {
            if dy < -0.2 && x as i32 % 3 == 0 {
                cd
            } else if dy < 0.0 {
                ch
            } else {
                c
            }
        }),
        "bowl" | "salad" | "noodle" => {
            disk(s, 7.5, 8.0, 6.0, 2.0, |dx, _, x, y| {
                let (x, y) = (x as i32, y as i32);
                if ic == "noodle" {
                    // 烏龍麵:湯裡一條一條白色的粗麵
                    if x % 3 != 0 { [246.0, 240.0, 222.0] } else { c }
                } else if ic == "salad" {
                    if (x + y) % 3 != 0 {
                        [110.0, 180.0, 70.0]
                    } else if x % 4 != 0 {
                        [220.0, 60.0, 50.0]
                    } else {
                        [240.0, 140.0, 40.0]
                    }
                } else if dx < -0.3 {
                    ch
                } else {
                    c
                }
            });
            for y in 9..14 {
                for x in 2..14 {
                    let ww = 6.0 - (y - 9) as f32 * 1.1;
                    if (x as f32 - 7.5).abs() <= ww {
                        s.set(x as f32, y as f32, if x < 7 { [214.0, 176.0, 120.0] } else { [182.0, 142.0, 92.0] });
                    }
                }
            }
        }
        "fish" => {
            // 烤魚:長盤子上一整條,身上幾道焦痕
            disk(s, 7.5, 11.0, 7.4, 3.0, |dx, dy, _, _| if dx * dx + dy * dy > 0.6 { wd } else { w });
            fish_body(s, 8.5, 2.2, |x, dy| if (4..10).contains(&x) && x % 3 == 0 { cd } else if dy < -0.2 { ch } else { c });
        }
        "plate" => {
            disk(s, 7.5, 10.0, 7.0, 3.2, |dx, dy, _, _| if dx * dx + dy * dy > 0.6 { wd } else { w });
            disk(s, 7.5, 9.0, 4.2, 2.2, |dx, _, _, _| if dx < -0.3 { ch } else { c });
        }
        "tempura" => {
            // 天婦羅:盤子上斜放兩塊金黃的炸物,麵衣一粒一粒
            disk(s, 7.5, 11.0, 7.0, 2.6, |dx, dy, _, _| if dx * dx + dy * dy > 0.6 { wd } else { w });
            for (x0, y0) in [(5.0, 8.0), (9.5, 7.0)] {
                for k in 0..6 {
                    let kf = k as f32;
                    for w in [-1.0, 0.0, 1.0] {
                        let (x, y) = (x0 - 2.0 + kf * 0.8 + w * 0.5, y0 + 2.0 - kf * 0.6 + w * 0.6);
                        s.set(x, y, if (k + w as i32) % 2 == 0 { ch } else if w > 0.0 { cd } else { c });
                    }
                }
            }
        }
        "daifuku" => {
            // 大福:白白圓圓的麻糬,上面撒粉,透出一點柚子的黃
            disk(s, 7.5, 9.0, 5.6, 4.6, |dx, dy, x, y| {
                if dx + dy < -0.7 {
                    [255.0, 254.0, 248.0]
                } else if dx + dy > 0.8 {
                    cd
                } else if (x as i32 * 7 + y as i32 * 3) % 9 == 0 {
                    [255.0, 255.0, 250.0]
                } else {
                    c
                }
            });
        }
        "onigiri" => {
            for y in 3..14 {
                for x in 2..14 {
                    let (xf, yf) = (x as f32, y as f32);
                    if (xf - 7.5).abs() <= (yf - 2.0) * 0.6 {
                        s.set(xf, yf, if y > 10 && (xf - 7.5).abs() < 3.0 { [30.0, 44.0, 34.0] } else if (4..8).contains(&y) && d.col[2] < 200.0 { c } else { w });
                    }
                }
            }
        }
        "cake" | "starcake" => {
            for y in 5..14 {
                for x in 2..14 {
                    s.set(x as f32, y as f32, if y < 7 { ch } else if y % 3 == 0 { c } else { [246.0, 230.0, 196.0] });
                }
            }
            if ic == "starcake" {
                let gold = [255.0, 236.0, 120.0];
                s.set(7.0, 2.0, gold);
                s.set(6.0, 3.0, gold);
                s.set(8.0, 3.0, gold);
                s.set(7.0, 3.0, [255.0, 250.0, 200.0]);
                s.set(7.0, 4.0, gold);
            } else {
                s.set(7.0, 4.0, [230.0, 30.0, 50.0]);
                s.set(8.0, 4.0, [230.0, 30.0, 50.0]);
                s.set(7.0, 3.0, [90.0, 150.0, 60.0]);
            }
        }
        "balls" => {
            for (x, y) in [(5.0, 10.0), (10.0, 10.0), (7.5, 6.0)] {
                disk(s, x, y, 2.8, 2.8, |dx, dy, _, _| if dx + dy < -0.5 { ch } else if dx + dy > 0.6 { cd } else { c });
            }
        }
        "cup" => {
            for y in 3..14 {
                for x in 4..12 {
                    let edge = x == 4 || x == 11 || y == 13;
                    let col = if edge {
                        [220.0, 236.0, 244.0]
                    } else if y < 5 {
                        [230.0, 244.0, 250.0]
                    } else if x < 6 {
                        ch
                    } else {
                        c
                    };
                    s.set(x as f32, y as f32, col);
                }
            }
            for y in 6..10 {
                s.set(12.0, y as f32, [220.0, 236.0, 244.0]);
            }
        }
        "jar" => {
            for y in 4..14 {
                for x in 3..13 {
                    let col = if y < 6 {
                        [200.0, 160.0, 110.0]
                    } else if x == 3 || x == 12 {
                        [220.0, 236.0, 244.0]
                    } else if x < 6 {
                        ch
                    } else {
                        c
                    };
                    s.set(x as f32, y as f32, col);
                }
            }
        }
        "egg" => {
            for y in 3..14 {
                for x in 1..15 {
                    let (dx, dy) = ((x as f32 - 7.5) / 6.5, (y as f32 - 8.5) / 4.8);
                    if dx * dx + dy * dy <= 1.0 - 0.12 * (dy.atan2(dx) * 5.0).sin() {
                        s.set(x as f32, y as f32, if dx > 0.5 { wd } else { w });
                    }
                }
            }
            disk(s, 8.5, 8.0, 2.6, 2.3, |dx, dy, _, _| if dx + dy < -0.5 { [255.0, 238.0, 150.0] } else { [250.0, 190.0, 36.0] });
        }
        "pudding" => {
            disk(s, 7.5, 13.0, 7.0, 1.8, |dx, dy, _, _| if dx * dx + dy * dy > 0.45 { wd } else { w });
            for y in 4..13 {
                for x in 2..14 {
                    let ww = 2.8 + (y - 4) as f32 * 0.42;
                    if (x as f32 - 7.5).abs() <= ww {
                        s.set(x as f32, y as f32, if y < 6 { [150.0, 84.0, 30.0] } else if x < 6 { ch } else { c });
                    }
                }
            }
        }
        _ => disk(s, 7.5, 8.5, 5.0, 5.0, |_, _, _, _| c),
    })
}

/// 一條魚:頭朝左、尾巴朝右,中間在第 cy 列,ry 是半個身體高。col(x, dy):第 x 欄、離中間多遠(−1 背 … 1 肚子)的顏色
fn fish_body(s: &mut Sprite, cy: f32, ry: f32, col: impl Fn(i32, f32) -> C) {
    disk(s, 6.5, cy, 5.5, ry, |_, dy, x, _| col(x as i32, dy));
    for (x, h) in [(11, 0.5), (12, 1.0), (13, 2.0), (14, 3.0)] {
        for y in 0..16 {
            let d = y as f32 - cy;
            if d.abs() <= h {
                s.set(x as f32, y as f32, col(x, (d / ry).clamp(-1.0, 1.0)));
            }
        }
    }
    s.set(3.0, cy - 0.6, [28.0, 28.0, 34.0]);
}

/// 釣到的魚:背深肚子淺;鰻魚、泥鰍是細長彎彎的一條,錦鯉有一塊一塊的斑
fn fish_icon(k: usize) -> Icon {
    let q = &crate::fish::FISH[k];
    let [back, belly] = q.c;
    let hi = shade_c(back, 1.25);
    sprite(|s| match q.n {
        "鰻魚" | "泥鰍" => {
            let r = if q.n == "鰻魚" { 1.6 } else { 1.2 };
            for i in 0..=60 {
                let t = i as f32 / 60.0;
                let (x, y) = (2.0 + t * 12.0, 8.0 + (t * 5.6).sin() * 3.2);
                let r = r * (1.0 - t * 0.55);
                s.set(x, y - r, back);
                s.set(x, y, if t < 0.25 { hi } else { back });
                s.set(x, y + r, belly);
            }
            s.set(3.0, 8.0, [240.0, 236.0, 200.0]);
        }
        // 眼睛的地方蓋掉,只剩一點淡淡的痕跡
        "盲眼魚" => {
            fish_body(s, 8.0, 2.6, |_, dy| if dy < -0.3 { hi } else if dy < 0.3 { back } else { belly });
            s.set(3.0, 7.4, shade_c(back, 0.88));
        }
        // 頭上一根桿子吊著小燈,眼睛很大
        "燈籠魚" => {
            fish_body(s, 9.5, 4.0, |x, dy| if dy > 0.2 && x % 3 == 0 { [150.0, 230.0, 255.0] } else if dy < 0.1 { back } else { belly });
            s.set(4.0, 8.0, [250.0, 246.0, 200.0]);
            for (x, y) in [(6.0, 4.0), (5.0, 3.0), (4.0, 3.0), (3.0, 3.0)] {
                s.set(x, y, hi);
            }
            for (x, y) in [(2.0, 4.0), (1.0, 4.0), (2.0, 5.0), (1.0, 5.0)] {
                s.set(x, y, [255.0, 232.0, 120.0]);
            }
        }
        // 扁扁的大頭,兩邊長鬍鬚,身上閃電的紋路
        "地震鯰" => {
            fish_body(s, 8.0, 3.6, |x, dy| if dy < 0.3 && matches!((x, (dy * 3.0).round() as i32), (6 | 9, -2) | (7 | 10, -1) | (6 | 9, 0)) { [255.0, 214.0, 84.0] } else if dy < 0.25 { back } else { belly });
            for (x, y) in [(1.0, 9.0), (0.0, 10.0), (0.0, 11.0), (2.0, 11.0), (1.0, 12.0), (1.0, 13.0)] {
                s.set(x, y, hi);
            }
        }
        // 細長的龍身、背鰭一排、金角,肚子發亮
        "夜光龍魚" => {
            for i in 0..=70 {
                let t = i as f32 / 70.0;
                let (x, y) = (3.0 + t * 11.5, 8.5 + (t * 6.6).sin() * 2.6);
                let r = 2.3 * (1.0 - t * 0.6);
                for k in 0..=6 {
                    let v = k as f32 / 3.0 - 1.0;
                    s.set(x, y + v * r, if v < -0.3 { back } else if v < 0.35 { hi } else { belly });
                }
                if i % 12 < 5 && i > 12 {
                    s.set(x, y - r - 1.0, [255.0, 214.0, 96.0]);
                }
            }
            for (x, y) in [(4.0, 5.0), (5.0, 4.0), (6.0, 3.0)] {
                s.set(x, y, [255.0, 214.0, 96.0]);
            }
            s.set(3.0, 8.0, [28.0, 28.0, 34.0]);
        }
        "錦鯉" => fish_body(s, 8.0, 3.4, |x, dy| if matches!(x, 2..=4 | 7..=9 | 12) && dy < 0.45 { back } else { belly }),
        n => {
            // 香魚、公魚細一點
            let ry = if matches!(n, "香魚" | "公魚") { 2.4 } else { 3.4 };
            fish_body(s, 8.0, ry, |x, dy| {
                if n == "山女魚" && dy.abs() < 0.35 && x % 3 == 1 {
                    shade_c(back, 0.6)
                } else if dy < -0.55 {
                    hi
                } else if dy < 0.15 {
                    back
                } else {
                    belly
                }
            });
        }
    })
}

/// 魚餌:蚯蚓是彎彎的一條,螢光餌是三顆發亮的小球
fn bait_icon(k: usize) -> Icon {
    sprite(|s| {
        if k == 0 {
            for i in 0..=50 {
                let t = i as f32 / 50.0;
                let (x, y) = (2.5 + t * 10.5, 8.0 + (t * 9.0).sin() * 3.0);
                let c = if i % 8 < 2 { [166.0, 84.0, 84.0] } else { [214.0, 124.0, 116.0] };
                s.set(x, y, if (18..26).contains(&i) { [236.0, 166.0, 150.0] } else { c });
                s.set(x, y + 1.0, [150.0, 72.0, 76.0]);
            }
            return;
        }
        for (x, y, r) in [(5.0, 9.5, 2.8), (10.5, 10.5, 2.4), (8.5, 5.0, 2.2)] {
            disk(s, x, y, r, r, |dx, dy, _, _| if dx + dy < -0.5 { [240.0, 255.0, 214.0] } else if dx * dx + dy * dy < 0.6 { [168.0, 244.0, 142.0] } else { [84.0, 176.0, 96.0] });
        }
    })
}

/// 釣竿:細長的竹竿,竿尖垂一條線,掛著紅白浮標
fn rod_icon(t: usize) -> Icon {
    // 竿身、竹節或包上去的金屬
    let (c, d) = [([196.0, 170.0, 92.0], [128.0, 104.0, 48.0]), ([214.0, 172.0, 142.0], [150.0, 104.0, 78.0]), ([112.0, 208.0, 148.0], [48.0, 130.0, 90.0]), ([246.0, 120.0, 78.0], [178.0, 44.0, 44.0])][t];
    sprite(|s| {
        for i in 0..12 {
            let f = i as f32;
            s.set(1.0 + f, 14.0 - f, if i % 4 == 3 { d } else { c });
            if i < 4 {
                s.set(2.0 + f, 14.0 - f, STICK_D);
            }
        }
        for y in 3..9 {
            s.set(13.0, y as f32, [226.0, 228.0, 224.0]);
        }
        s.set(13.0, 9.0, [244.0, 242.0, 236.0]);
        s.set(13.0, 10.0, [212.0, 52.0, 42.0]);
    })
}

/// 把種田的小圖都放進表裡
fn farm_icons(m: &mut HashMap<Id, Icon>) {
    use crate::farm::{CROP_ITEM0, CROPS, DISH0, DISHES, SEED0};
    for (i, c) in CROPS.iter().enumerate() {
        m.insert(SEED0 + i as Id, seed_icon(c));
        m.insert(CROP_ITEM0 + i as Id, produce_icon(c));
    }
    for (j, d) in DISHES.iter().enumerate() {
        m.insert(DISH0 + j as Id, dish_icon(d));
    }
    for k in 0..crate::fish::FISH.len() {
        m.insert(crate::fish::FISH0 + k as Id, fish_icon(k));
    }
    for t in 0..crate::fish::RODS.len() {
        m.insert(items::ROD + t as Id, rod_icon(t));
    }
    for k in 0..crate::fish::BAITS.len() {
        m.insert(items::BAIT0 + k as Id, bait_icon(k));
    }
}

// ---- 寵物(第 6 段):蛋、雞蛋牛奶蜂蜜松茸、每種動物的側面小圖 ----

/// 站著的蛋,給 s1 就有斑點
fn egg_icon(base: C, s1: Option<C>, s2: Option<C>, seed: u32, w0: f32) -> Icon {
    let mut r = crate::textures::Rng::new(seed);
    sprite(|s| {
        for y in 1..15 {
            let t = y as f32 - 9.5;
            let w = w0 * (1.0 - (t / if t < 0.0 { 7.8 } else { 5.4 }).powi(2)).max(0.0).sqrt();
            for x in 1..15 {
                let dx = x as f32 - 7.5;
                let sp = r.next();
                if dx.abs() > w {
                    continue;
                }
                let c = match (s1, s2) {
                    (Some(a), _) if sp < 0.09 => a,
                    (_, Some(b)) if sp < 0.14 => b,
                    _ => shade_c(base, if dx < -w * 0.35 && t < 1.0 { 1.12 } else if dx > w * 0.4 { 0.82 } else { 1.0 }),
                };
                s.set(x as f32, y as f32, c);
            }
        }
    })
}

/// 動物從右邊看過去的方塊(遠的那邊先畫)
fn pet_icon(d: &crate::mobs::Kind) -> Icon {
    let (mut z0, mut z1, mut y1) = (1e9f32, -1e9f32, 0.0f32);
    for q in d.parts {
        z0 = z0.min(q[2]);
        z1 = z1.max(q[5]);
        y1 = y1.max(q[4]);
    }
    let k = 14.0 / (z1 - z0).max(y1);
    let ox = (16.0 - (z1 - z0) * k) / 2.0;
    let mut order: Vec<usize> = (0..d.parts.len()).collect();
    order.sort_by(|&a, &b| {
        let (pa, pb) = (&d.parts[a], &d.parts[b]);
        (pa[0] + pa[3]).partial_cmp(&(pb[0] + pb[3])).unwrap()
    });
    // 新的花紋號碼(25 以後)對回小圖的畫法;欄 4 是發光的項圈、水晶、舌頭這些
    let pat = match d.pat {
        26 | 37 => 6,
        27 | 40 => 5,
        29 => 3,
        31 => 1,
        35 => 2,
        36 => 4,
        38 => 7,
        p if p <= 7 => p,
        _ => 0,
    };
    let pal = |c: usize| -> C {
        if c >= 4 {
            return match d.pat {
                25 => [170.0, 130.0, 250.0],
                26 => [140.0, 200.0, 255.0],
                28 => [245.0, 128.0, 143.0],
                29 => [220.0, 36.0, 36.0],
                31 => [250.0, 200.0, 66.0],
                _ => [246.0, 246.0, 242.0],
            };
        }
        [d.pal[c][0] as f32, d.pal[c][1] as f32, d.pal[c][2] as f32]
    };
    sprite(|s| {
        for &j in &order {
            let q = &d.parts[j];
            let fl = q[7] as u32;
            let far = q[0] + q[3] < -0.02;
            let xa = jround(ox + (q[2] - z0) * k);
            let xb = (xa + 1).max(jround(ox + (q[5] - z0) * k));
            let yb = (jround(15.0 - q[4] * k) + 1).max(jround(15.0 - q[1] * k));
            let mut ya = jround(15.0 - q[4] * k);
            if fl & 4 != 0 && q[3] - q[0] > 0.12 {
                ya = jround(ya as f32 - (q[3] - q[0]) * k * 0.8); // 大翅膀:畫高一點
            }
            for y in ya..yb {
                for x in xa..xb {
                    let mut c = q[6] as usize;
                    if pat == 1 && c == 0 && (x * 7 + y * 13).rem_euclid(5) == 0 {
                        c = 1; // 牛的斑點
                    } else if pat == 2 && c == 0 && (x - xa).rem_euclid(3) == 1 {
                        c = 1; // 蜜蜂的條紋
                    } else if pat == 3 && c == 0 && (x + y).rem_euclid(3) == 0 {
                        c = 1; // 虎斑
                    } else if pat == 4 && c == 0 && (x.rem_euclid(3) == 0 || y.rem_euclid(3) == 0) {
                        c = 1; // 龜殼
                    } else if pat == 5 && c == 0 && y == yb - 1 {
                        c = 2; // 龍的白肚子
                    } else if pat == 6 && fl & 8 != 0 && (x as f32) < xa as f32 + (xb - xa) as f32 * 0.35 {
                        c = 1; // 狐狸的白尾巴尖
                    }
                    s.set(x as f32, y as f32, shade_c(pal(c), if far { 0.72 } else if y == ya { 1.12 } else { 1.0 }));
                }
            }
            if fl & 16 != 0 {
                let eye = if pat == 7 { [250.0, 208.0, 60.0] } else { PX_OUTLINE };
                s.set((xb - 2) as f32, ya as f32 + (yb - ya) as f32 * 0.35, eye);
            }
        }
    })
}

fn pet_icons(m: &mut HashMap<Id, Icon>) {
    use crate::pets::{ITEM_EGG, ITEM_HONEY, ITEM_MILK, ITEM_TRUFFLE, LOOKS, PET_ICON0};
    let eggs: [(Id, C, C, Option<C>); 3] = [
        (22, [240.0, 228.0, 198.0], [156.0, 112.0, 70.0], Some([118.0, 168.0, 88.0])),
        (23, [168.0, 214.0, 240.0], [240.0, 198.0, 72.0], Some([252.0, 252.0, 255.0])),
        (24, [74.0, 44.0, 114.0], [255.0, 122.0, 242.0], Some([128.0, 86.0, 180.0])),
    ];
    for (id, base, s1, s2) in eggs {
        m.insert(id, egg_icon(base, Some(s1), s2, 300 + id as u32, 4.9));
    }
    m.insert(ITEM_EGG, egg_icon([244.0, 234.0, 214.0], None, None, 310, 4.2));
    m.insert(
        ITEM_MILK,
        sprite(|s| {
            for y in 6..15 {
                for x in 4..12 {
                    s.set(x as f32, y as f32, if x == 4 { [255.0; 3] } else if x > 9 { [212.0, 218.0, 226.0] } else { [244.0, 246.0, 248.0] });
                }
            }
            for y in 3..6 {
                for x in 6..10 {
                    s.set(x as f32, y as f32, if x < 7 { [255.0; 3] } else { [222.0, 228.0, 236.0] });
                }
            }
            for x in 6..10 {
                s.set(x as f32, 2.0, [70.0, 130.0, 220.0]);
            }
            for x in 4..12 {
                s.set(x as f32, 10.0, [110.0, 170.0, 240.0]);
                s.set(x as f32, 11.0, [90.0, 150.0, 226.0]);
            }
        }),
    );
    m.insert(
        ITEM_HONEY,
        sprite(|s| {
            for y in 6..15 {
                for x in 3..13 {
                    s.set(x as f32, y as f32, if x < 5 { [255.0, 214.0, 110.0] } else if x > 10 { [206.0, 136.0, 30.0] } else { [240.0, 176.0, 50.0] });
                }
            }
            for x in 3..13 {
                s.set(x as f32, 5.0, [226.0, 206.0, 170.0]);
                s.set(x as f32, 4.0, [196.0, 166.0, 126.0]);
            }
            s.set(6.0, 8.0, [255.0, 238.0, 176.0]);
            s.set(6.0, 9.0, [255.0, 238.0, 176.0]);
        }),
    );
    m.insert(
        ITEM_TRUFFLE,
        // 松茸:白色粗柄,上面一頂還沒張開的褐色菌傘
        sprite(|s| {
            for y in 7..15 {
                for x in 5..10 {
                    let c = if x == 5 { [250.0, 246.0, 234.0] } else if (x + y) % 4 == 0 { [196.0, 176.0, 150.0] } else { [232.0, 222.0, 204.0] };
                    s.set(x as f32, y as f32, c);
                }
            }
            for y in 2..8 {
                for x in 3..12 {
                    let (dx, dy) = ((x as f32 - 7.0) / 4.6, (y as f32 - 7.0) / 5.0);
                    if dx * dx + dy * dy < 1.0 {
                        let c = if dx + dy < -0.6 { [166.0, 112.0, 70.0] } else if (x * 3 + y) % 5 == 0 { [96.0, 62.0, 40.0] } else { [128.0, 84.0, 52.0] };
                        s.set(x as f32, y as f32, c);
                    }
                }
            }
        }),
    );
    for (i, d) in LOOKS.iter().enumerate() {
        m.insert(PET_ICON0 + i as Id, pet_icon(d));
    }
}

// ---- 第 7 段:召喚石、裝備、藍圖(網頁版 summonIcon / gearIcon / blueprintIcon) ----

/// 召喚石:灰色的石頭,中間透出那一區的顏色,上面一頂皇冠
fn summon_icon(k: usize) -> Icon {
    let col = MAT_COL[k];
    sprite(|s| {
        for y in 4..16 {
            for x in 0..16 {
                let (xf, yf) = (x as f32, y as f32);
                if ((xf - 7.5) / 6.6).hypot((yf - 10.0) / 5.6) >= 1.0 {
                    continue;
                }
                let l = 1.2 - (xf + yf) * 0.025;
                let g = (1.0 - (xf - 7.5).hypot(yf - 10.0) / 3.4).max(0.0);
                let c = [0, 1, 2].map(|i| (118.0 * l * (1.0 - g) + col[i] * (0.85 + g * 0.4) * g).min(255.0));
                s.set(xf, yf, c);
            }
        }
        for x in 4..=11 {
            s.set(x as f32, 3.0, [255.0, 206.0, 64.0]);
            s.set(x as f32, 2.0, [232.0, 170.0, 40.0]);
        }
        for x in [4.0, 7.0, 8.0, 11.0] {
            s.set(x, 1.0, [255.0, 220.0, 90.0]);
        }
        for x in [4.0, 11.0, 7.0] {
            s.set(x, 0.0, [255.0, 240.0, 160.0]);
        }
    })
}

/// 怪物召喚符:上下紅邊的符紙,中間是那隻怪物從正面看過去(近的後畫)
fn mob_icon(d: &crate::mobs::Kind) -> Icon {
    let (mut x0, mut x1, mut y1) = (1e9f32, -1e9f32, 0.0f32);
    for q in d.parts {
        x0 = x0.min(q[0]);
        x1 = x1.max(q[3]);
        y1 = y1.max(q[4]);
    }
    let k = (10.0 / (x1 - x0)).min(11.0 / y1);
    let mid = (x0 + x1) / 2.0;
    let mut order: Vec<&[f32; 8]> = d.parts.iter().collect();
    order.sort_by(|a, b| a[5].total_cmp(&b[5]));
    sprite(|s| {
        for y in 0..16 {
            for x in 2..14 {
                let red = y < 2 || y == 15;
                s.set(x as f32, y as f32, if red { [196.0, 52.0, 44.0] } else { [244.0, 234.0, 206.0] });
            }
        }
        for q in order {
            let xa = jround(8.0 + (q[0] - mid) * k);
            let xb = (xa + 1).max(jround(8.0 + (q[3] - mid) * k));
            let ya = jround(14.0 - q[4] * k);
            let yb = (ya + 1).max(jround(14.0 - q[1] * k));
            let p = d.pal[(q[6] as usize).min(3)];
            for y in ya..yb {
                for x in xa..xb {
                    s.set(x as f32, y as f32, shade_c([p[0] as f32, p[1] as f32, p[2] as f32], if y == ya { 1.12 } else { 1.0 }));
                }
            }
        }
    })
}

/// 一對翅膀:中間一小段,兩邊往上斜張開,羽毛一層一層;根部到尖端照那一級的顏色
fn wing_icon(t: usize) -> Icon {
    let k = &crate::wings::TIERS[t];
    let [r, tip] = k.col;
    let span = 3.0 + t as f32 * 0.8;
    sprite(|s| {
        for y in 0..16 {
            for x in 0..16 {
                let (xf, yf) = (x as f32, y as f32);
                let d = (xf - 7.5).abs();
                if d < 1.0 {
                    if (5.0..11.0).contains(&yf) {
                        s.set(xf, yf, [120.0, 96.0, 70.0]);
                    }
                    continue;
                }
                // 翅膀上緣:越往外越高;下緣:一片一片羽毛的鋸齒
                let f = ((d - 1.0) / span).min(1.0);
                let top = 6.0 - f * 4.5;
                let bottom = 7.0 + (1.0 - f) * 5.5 + if (d as i32) % 2 == 0 { 0.6 } else { 0.0 };
                if d - 1.0 > span + 0.5 || yf < top || yf > bottom {
                    continue;
                }
                let c = [0, 1, 2].map(|i| (r[i] + (tip[i] - r[i]) * f) * 255.0);
                let shade = if yf - top < 1.0 { 1.12 } else if (yf as i32 + d as i32) % 3 == 0 { 0.86 } else { 1.0 };
                s.set(xf, yf, c.map(|v| (v * shade).min(255.0)));
            }
        }
    })
}

/// 職業道具:籠手、矢筒、符卷、召喚鈴,那一級的顏色
fn tool_icon(job: usize, col: C) -> Icon {
    let inside = |x: f32, y: f32| -> u8 {
        // 0 = 空;1 = 本色;2 = 深色細節;3 = 亮點
        match job {
            0 => {
                // 籠手:下面一圈袖口,上面四根手指和大拇指
                if (11.0..=14.0).contains(&y) && (4.0..=11.0).contains(&x) {
                    return if y == 11.0 { 2 } else { 1 };
                }
                if (5.0..=10.0).contains(&y) && (4.0..=11.0).contains(&x) {
                    return 1;
                }
                if (2.0..=4.0).contains(&y) && [4.0, 6.0, 8.0, 10.0].contains(&x) {
                    return if y == 2.0 { 3 } else { 1 };
                }
                if (7.0..=9.0).contains(&y) && (12.0..=13.0).contains(&x) {
                    return 1;
                }
                0
            }
            1 => {
                // 矢筒:斜放的筒,上面露出三支箭的羽毛
                let u = x - y * 0.5;
                if (5.0..=14.0).contains(&y) && (1.5..=6.5).contains(&u) {
                    return if (u - 1.5).abs() < 1.0 { 2 } else if y == 9.0 { 2 } else { 1 };
                }
                if (1.0..=4.0).contains(&y) && [4.0, 6.0, 8.0].iter().any(|&c| (x - (c + (4.0 - y) * 0.3)).abs() < 0.8) {
                    return 3;
                }
                0
            }
            2 => {
                // 符卷:一疊長條的符紙,外框是那一級的顏色,中間白紙上一行字
                if (1.0..=14.0).contains(&y) && (5.0..=10.0).contains(&x) {
                    if x == 5.0 || x == 10.0 || y == 1.0 || y == 14.0 {
                        return 1;
                    }
                    if (7.0..=8.0).contains(&x) && (3.0..=12.0).contains(&y) && (y as i32) % 3 != 2 {
                        return 2;
                    }
                    return 4;
                }
                0
            }
            _ => {
                // 召喚鈴:鈴身、上面的把手、下面的鈴舌
                if (1.0..=3.0).contains(&y) && (x - 7.5).abs() < 1.6 {
                    return 2;
                }
                let half = 2.0 + (y - 4.0) * 0.45;
                if (4.0..=11.0).contains(&y) && (x - 7.5).abs() <= half {
                    return if y == 11.0 { 2 } else { 1 };
                }
                if (12.0..=13.0).contains(&y) && (x - 7.5).abs() < 1.0 {
                    return 3;
                }
                0
            }
        }
    };
    sprite(|s| {
        for y in 0..16 {
            for x in 0..16 {
                let (xf, yf) = (x as f32, y as f32);
                let k = inside(xf, yf);
                if k == 0 {
                    continue;
                }
                let l = 1.2 - (xf + yf) * 0.025;
                let c = match k {
                    2 => col.map(|v| v * 0.6),
                    3 => [255.0, 236.0, 150.0],
                    4 => [242.0, 236.0, 220.0],
                    _ => col.map(|v| (v * l).min(255.0)),
                };
                s.set(xf, yf, c);
            }
        }
    })
}

/// 兜 · 胴 · 脛當 · 戰刃 · 戒指,套裝的顏色
fn gear_icon(p: usize, col: C) -> Icon {
    let inside = |x: f32, y: f32| -> bool {
        match p {
            0 => (3.0..=11.0).contains(&y) && ((x - 7.5) / 6.5).hypot((y - 11.0) / 8.0) < 1.0 && !(y >= 8.0 && (x - 7.5).abs() < 2.6),
            1 => {
                (2.0..=13.0).contains(&x)
                    && (3.0..=13.0).contains(&y)
                    && !(y < 5.0 && (x - 7.5).abs() < 2.6)
                    && !(y >= 7.0 && (x < 4.0 || x > 11.0))
            }
            2 => {
                ((4.0..=13.0).contains(&y) && ((2.0..=5.0).contains(&x) || (9.0..=12.0).contains(&x)))
                    || ((11.0..=13.0).contains(&y) && ((2.0..=7.0).contains(&x) || (9.0..=14.0).contains(&x)))
            }
            3 => {
                ((x + y - 16.0).abs() <= 1.0 && (6.0..=14.0).contains(&x))
                    || ((x - y + 8.0).abs() <= 1.0 && (2.0..=7.0).contains(&x) && (9.0..=15.0).contains(&y) && (x + y - 13.0).abs() <= 1.0)
                    || ((2.0..=5.0).contains(&x) && (12.0..=14.0).contains(&y) && (x - (16.0 - y)).abs() <= 1.5)
            }
            _ => {
                let d = (x - 7.5).hypot(y - 9.5);
                (3.0..5.0).contains(&d) || ((2.0..=5.0).contains(&y) && (x - 7.5).abs() <= 5.0 - y + 1.0 && (x - 7.5).abs() < 2.5)
            }
        }
    };
    sprite(|s| {
        for y in 0..16 {
            for x in 0..16 {
                let (xf, yf) = (x as f32, y as f32);
                if !inside(xf, yf) {
                    continue;
                }
                let l = 1.25 - (xf + yf) * 0.03;
                let gem = p == 4 && y <= 5;
                s.set(xf, yf, if gem { [255.0, 90.0 + xf * 4.0, 140.0] } else { col.map(|v| (v * l).min(255.0)) });
            }
        }
        if p == 1 {
            for y in 7..=12 {
                s.set(8.0, y as f32, col.map(|v| v * 0.8));
            }
            for x in 4..=11 {
                s.set(x as f32, 10.0, col.map(|v| v * if x < 8 { 0.8 } else { 0.62 }));
            }
        }
        if p == 0 {
            // 兜:頂上金色的鍬形(兩根往外張的角,中間一顆圓飾)
            for (x, y) in [(4.0, 0.0), (5.0, 1.0), (6.0, 2.0), (11.0, 0.0), (10.0, 1.0), (9.0, 2.0)] {
                s.set(x, y, [242.0, 201.0, 76.0]);
            }
            s.set(7.0, 2.0, [255.0, 226.0, 120.0]);
            s.set(8.0, 2.0, [214.0, 168.0, 56.0]);
        }
        if p != 4 {
            s.set(4.0, 5.0, [255.0, 255.0, 255.0]);
            s.set(5.0, 4.0, [255.0, 255.0, 240.0]);
        }
    })
}

/// 藍圖:一捲藍色的紙,上面一棟白色的小建築
fn blueprint_icon(k: usize) -> Icon {
    sprite(|s| {
        let b = [56.0, 104.0, 162.0];
        let w = [236.0, 244.0, 252.0];
        for y in 3..14 {
            for x in 2..14 {
                s.set(x as f32, y as f32, if y == 3 || y == 13 { [104.0, 150.0, 204.0] } else { b });
            }
        }
        for y in 3..14 {
            s.set(1.0, y as f32, [40.0, 80.0, 132.0]);
            s.set(14.0, y as f32, [40.0, 80.0, 132.0]);
        }
        match k {
            0 => {
                for x in 3..13 {
                    s.set(x as f32, 5.0, w);
                }
                for x in 5..11 {
                    s.set(x as f32, 7.0, w);
                }
                for y in 5..12 {
                    s.set(5.0, y as f32, w);
                    s.set(10.0, y as f32, w);
                }
            }
            1 => {
                for y in [6, 8, 10] {
                    for x in 3..13 {
                        if (x + y) % 3 != 0 {
                            s.set(x as f32, y as f32, w);
                        }
                    }
                }
                s.set(9.0, 7.0, [160.0; 3]);
                s.set(10.0, 7.0, [160.0; 3]);
                s.set(9.0, 8.0, [130.0; 3]);
            }
            4 => {
                for t in 0..4 {
                    for x in 4 + t..12 - t {
                        s.set(x as f32, (11 - t * 2) as f32, w);
                    }
                }
                s.set(7.5, 4.0, w);
                s.set(8.0, 3.0, w);
            }
            _ => {
                for q in 0..5 {
                    let qf = q as f32;
                    s.set(3.0 + qf, 8.0 - qf * 0.8, w);
                    s.set(12.0 - qf, 8.0 - qf * 0.8, w);
                }
                for x in 4..12 {
                    s.set(x as f32, 11.0, w);
                }
                for y in 8..12 {
                    s.set(4.0, y as f32, w);
                    s.set(11.0, y as f32, w);
                }
                if k == 3 {
                    s.set(7.0, 9.0, [230.0, 80.0, 60.0]);
                    s.set(8.0, 9.0, [230.0, 80.0, 60.0]);
                }
            }
        }
    })
}

fn stage7_icons(m: &mut HashMap<Id, Icon>) {
    for id in crate::gear::all() {
        let (s, p) = crate::gear::of(id).unwrap();
        m.insert(id, gear_icon(p, crate::gear::SETS[s].col));
    }
    for t in 0..crate::wings::TIERS.len() {
        m.insert(crate::wings::WING0 + t as Id, wing_icon(t));
    }
    for id in crate::tools::all() {
        let (j, t) = crate::tools::of(id).unwrap();
        m.insert(id, tool_icon(j, crate::tools::TIERS[t].col));
    }
    for k in crate::mobs::normals() {
        m.insert(items::mob_charm(k), mob_icon(&crate::mobs::KINDS[k]));
    }
    for k in 0..items::BOSS_N.len() {
        m.insert(items::BOSS0 + k as Id, summon_icon(k));
    }
    for k in 0..5 {
        m.insert(items::BP0 + k as Id, blueprint_icon(k));
    }
}
