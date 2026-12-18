//! 右上角的小地圖:你身邊 64 × 64 格(按 M 放大成 128 × 128),北邊朝上,一格 3 個像素。
//! 地面顏色是那一格最上面方塊的材質平均色(草和葉子照季節、水越深越暗、耕地和作物看得出來),高的地方亮一點。
//! 地面走到另一格或每半秒重算;怪物(Boss 大一點、金色)、村民(❗ 黃、✓ 綠)、地城入口(紫)、你的寵物(白)和你
//! 每 0.1 秒畫上去。照網頁版 drawMini / mapColour / mapNpcs 移過來。

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::block::*;
use crate::terrain::WATER_LVL;
use crate::textures::{TEX, layer};
use crate::ui::Inv;
use crate::village::{NPCS, Now};
use crate::world::CH;
use crate::Me;

const PX: usize = 3;
const MAP_GRASS: [[u8; 3]; 4] = [[109, 187, 74], [90, 168, 60], [184, 164, 68], [223, 230, 234]];

#[derive(Component)]
pub struct MiniNode;

#[derive(Resource)]
pub struct Mini {
    img: Handle<Image>,
    /// 每種方塊上面那一面的平均色
    cols: Vec<[u8; 3]>,
    /// 地面(一格一個顏色)和它從哪一格開始
    ground: Vec<[u8; 3]>,
    at: (i32, i32, usize),
    t: f32,
    dots_t: f32,
    pub big: bool,
}

/// 每種方塊的平均色(從材質算)
fn colours(pix: &[u8]) -> Vec<[u8; 3]> {
    (0..=255u8)
        .map(|b| {
            let l = layer(b, 0);
            let base = l * TEX * TEX * 4;
            let (mut s, mut n) = ([0u32; 3], 0u32);
            for k in 0..TEX * TEX {
                let p = &pix.get(base + k * 4..base + k * 4 + 4).unwrap_or(&[0, 0, 0, 0]);
                if p[3] > 128 {
                    for c in 0..3 {
                        s[c] += p[c] as u32;
                    }
                    n += 1;
                }
            }
            if n == 0 { [51, 51, 51] } else { s.map(|v| (v / n) as u8) }
        })
        .collect()
}

fn image(n: usize) -> Image {
    let mut img = Image::new(
        Extent3d { width: (n * PX) as u32, height: (n * PX) as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0; n * PX * n * PX * 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::nearest();
    img
}

pub fn setup(commands: &mut Commands, images: &mut Assets<Image>, pix: &[u8]) {
    let img = images.add(image(64));
    commands.spawn((
        ImageNode::new(img.clone()),
        Node {
            position_type: PositionType::Absolute,
            right: px(10),
            top: px(10),
            width: px(64 * PX),
            height: px(64 * PX),
            border: UiRect::all(px(2)),
            ..default()
        },
        BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        MiniNode,
    ));
    commands.insert_resource(Mini { img, cols: colours(pix), ground: Vec::new(), at: (i32::MIN, 0, 0), t: 0.0, dots_t: 0.0, big: false });
}

/// 一格最上面的方塊(玻璃看穿過去)
fn column_top(world: &crate::world::World, x: i32, z: i32) -> Option<(i32, u8)> {
    if !world.chunks.contains_key(&crate::world::split(x, z).0) {
        return None;
    }
    for y in (0..CH).rev() {
        let b = world.get(x, y, z);
        if b == AIR || b == TORCH || b == GLASS {
            continue;
        }
        return Some((y, b));
    }
    Some((0, AIR))
}

fn colour(world: &crate::world::World, sea: usize, cols: &[[u8; 3]], x: i32, z: i32) -> [u8; 3] {
    let Some((y, b)) = column_top(world, x, z) else { return [26, 20, 16] };
    let (c, relief) = if b >= CROP0 || is_farm(b) {
        let under = if b >= CROP0 { world.get(x, y - 1, z) } else { b };
        let wet = under == FARM_W || under == FARM_FW;
        let soil = if wet { [74, 50, 32] } else { [122, 86, 54] };
        if b >= CROP0 && stage_of(b) == 3 { (cols[b as usize], false) } else { (soil, false) }
    } else if b == WATER {
        let mut d = 0;
        while d < 8 && y - d > 0 && world.get(x, y - d - 1, z) == WATER {
            d += 1;
        }
        ([58 - d as u8 * 4, 120 - d as u8 * 7, 216 - d as u8 * 8], false)
    } else if b == LAVA {
        ([255, 112, 32], false)
    } else if b == GRASS || b == TALL {
        (MAP_GRASS[sea], true)
    } else if b == LEAF {
        (
            match sea {
                2 => [200, 112, 42],
                3 => [200, 214, 214],
                _ => [47, 110, 42],
            },
            true,
        )
    } else {
        (cols[b as usize], true)
    };
    if !relief {
        return c;
    }
    let k = (0.92 + (y - WATER_LVL) as f32 * 0.012).clamp(0.72, 1.25);
    c.map(|v| (v as f32 * k).min(255.0) as u8)
}

pub fn toggle(keys: Res<ButtonInput<KeyCode>>, inv: Res<Inv>, mut mini: ResMut<Mini>, mut node: Single<&mut Node, With<MiniNode>>) {
    if keys.just_pressed(KeyCode::KeyM) && inv.rename.is_none() {
        mini.big = !mini.big;
        let n = if mini.big { 128 } else { 64 };
        node.width = px(n * PX);
        node.height = px(n * PX);
        mini.at = (i32::MIN, 0, 0);
    }
    // 面板開著時收起來(很寬的頁面,旁邊那排圓形按鈕會蓋到小地圖)
    let d = if inv.open { Display::None } else { Display::Flex };
    if node.display != d {
        node.display = d;
    }
}

pub fn draw(time: Res<Time>, world: Res<crate::world::World>, clock: Res<crate::Clock>, mobs: Query<&crate::mobs::Mob>, farm: Res<crate::farm::Farm>, pets: crate::pets::PetsRef, story: Res<crate::Story>, folk: crate::people::Folk, prog: Res<crate::prog::Prog>, quests: Res<crate::village::Quests>, inv: Res<Inv>, me: Single<&Me>, mut mini: ResMut<Mini>, mut images: ResMut<Assets<Image>>) {
    let dt = time.delta_secs();
    let n = if mini.big { 128 } else { 64 };
    let p = me.body.pos;
    let (x0, z0) = (p[0].floor() as i32 - n as i32 / 2, p[2].floor() as i32 - n as i32 / 2);
    mini.t -= dt;
    mini.dots_t -= dt;
    let moved = mini.at != (x0, z0, n);
    if moved || mini.t <= 0.0 {
        mini.t = 0.5;
        mini.at = (x0, z0, n);
        let cols = std::mem::take(&mut mini.cols);
        let sea = clock.season();
        mini.ground = (0..n * n).map(|k| colour(&world, sea, &cols, x0 + (k % n) as i32, z0 + (k / n) as i32)).collect();
        mini.cols = cols;
        mini.dots_t = 0.0;
    }
    if mini.dots_t > 0.0 {
        return;
    }
    mini.dots_t = 0.1;
    let w = n * PX;
    let Some(mut img) = images.get_mut(&mini.img) else { return };
    if img.width() as usize != w {
        *img = image(n);
    }
    let Some(data) = img.data.as_mut() else { return };
    for (k, c) in mini.ground.iter().enumerate() {
        let (cx, cz) = (k % n, k / n);
        for r in 0..PX {
            for q in 0..PX {
                let o = ((cz * PX + r) * w + cx * PX + q) * 4;
                data[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }
    let sx = |x: f32| (x - x0 as f32) * PX as f32;
    let put = |data: &mut Vec<u8>, x: f32, y: f32, c: [u8; 3]| {
        if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < w {
            let o = ((y as usize) * w + x as usize) * 4;
            data[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    };
    let disc = |data: &mut Vec<u8>, x: f32, z: f32, r: f32, c: [u8; 3], ring: Option<[u8; 3]>| {
        let (cx, cy) = (sx(x), (z - z0 as f32) * PX as f32);
        let rr = r + if ring.is_some() { 1.5 } else { 0.0 };
        for dy in -(rr.ceil() as i32)..=rr.ceil() as i32 {
            for dx in -(rr.ceil() as i32)..=rr.ceil() as i32 {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                if d <= r {
                    put(data, cx + dx as f32, cy + dy as f32, c);
                } else if let Some(k) = ring
                    && d <= rr
                {
                    put(data, cx + dx as f32, cy + dy as f32, k);
                }
            }
        }
    };
    for d in &story.dungeons {
        let (cx, cz) = (d.e[0] as f32 + 0.5, d.e[2] as f32 + 0.5);
        for dz in -4..=4 {
            for dx in -4..=4 {
                let edge = dx * dx == 16 || dz * dz == 16;
                put(data, sx(cx) + dx as f32, (cz - z0 as f32) * PX as f32 + dz as f32, if edge { [185, 140, 255] } else { [20, 18, 28] });
            }
        }
    }
    // Boss 祭壇:紅色的菱形,金邊
    for a in &story.arenas {
        let (cx, cz) = (sx(a.a[0] as f32 + 0.5), (a.a[2] as f32 + 0.5 - z0 as f32) * PX as f32);
        for dz in -6i32..=6 {
            for dx in -6i32..=6 {
                let d = dx.abs() + dz.abs();
                if d <= 6 {
                    put(data, cx + dx as f32, cz + dz as f32, if d >= 5 { [255, 210, 90] } else { [200, 40, 40] });
                }
            }
        }
    }
    for pt in pets.view().0.into_iter().filter(|q| !q.wild) {
        disc(data, pt.x, pt.z, 2.0, [255, 255, 255], None);
    }
    for m in &mobs {
        let boss = m.kind().boss.is_some();
        disc(data, m.x, m.z, if boss { 5.0 } else { 3.0 }, if boss { [255, 194, 58] } else { [255, 90, 60] }, boss.then_some([0, 0, 0]));
    }
    let (found, tk) = crate::people::now(&farm, &pets.st);
    let now = Now { day: clock.day, found: &found, peace: story.peace, reg: prog.reg, tamed_kinds: tk };
    let count = |id| inv.bag.count(id);
    for (i, s) in crate::people::spots(&story, &folk).iter().enumerate().take(NPCS.len()) {
        let m = if inv.creative { ' ' } else { quests.mark(i, &now, &count) };
        let ring = match m {
            '✓' => [95, 208, 104],
            '!' => [255, 194, 58],
            _ => [255, 255, 255],
        };
        disc(data, s.x, s.z, 3.5, [20, 18, 28], Some(ring));
    }
    // 你:朝看的方向的箭頭(網頁版 a = 0 朝 +z)
    let a = me.yaw + std::f32::consts::PI;
    let (fx, fz) = (a.sin(), a.cos());
    let (cx, cy) = (sx(p[0]), (p[2] - z0 as f32) * PX as f32);
    let r = 7.0;
    let tip = (cx + fx * r, cy + fz * r);
    let (lx, ly) = (cx - fx * r * 0.6 - fz * r * 0.7, cy - fz * r * 0.6 + fx * r * 0.7);
    let (rx, ry) = (cx - fx * r * 0.6 + fz * r * 0.7, cy - fz * r * 0.6 - fx * r * 0.7);
    let inside = |x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32, ccx: f32, ccy: f32| {
        let s = |px: f32, py: f32, qx: f32, qy: f32| (x - qx) * (py - qy) - (px - qx) * (y - qy);
        let (d1, d2, d3) = (s(ax, ay, bx, by), s(bx, by, ccx, ccy), s(ccx, ccy, ax, ay));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    };
    for dy in -9..=9 {
        for dx in -9..=9 {
            let (x, y) = (cx + dx as f32 + 0.5, cy + dy as f32 + 0.5);
            let a1 = inside(x, y, tip.0, tip.1, lx, ly, cx, cy) || inside(x, y, tip.0, tip.1, cx, cy, rx, ry);
            if a1 {
                put(data, x, y, [255, 255, 255]);
            } else {
                let near = (-1..=1).any(|oy| (-1..=1).any(|ox| inside(x + ox as f32 * 1.5, y + oy as f32 * 1.5, tip.0, tip.1, lx, ly, cx, cy) || inside(x + ox as f32 * 1.5, y + oy as f32 * 1.5, tip.0, tip.1, cx, cy, rx, ry)));
                if near {
                    put(data, x, y, [0, 0, 0]);
                }
            }
        }
    }
}
