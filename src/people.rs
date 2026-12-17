//! 村民畫在畫面上:跟網頁版其他玩家一樣的方塊人(PL_BODY),加上村長的長袍、白鬍子、寬帽子,
//! 或其他人的草帽、圍裙(PL_LOOK elder / folk)。站在原地,你走近(8 格內)就轉頭看你,手輕輕擺。
//! 頭上的名字和 ❗(有事拜託你)、✓(可以交任務)用畫面上的字。

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::ui::{Inv, UiFont};
use crate::village::{NPCS, Now, Spot};
use crate::Me;

/// 方塊 [x0, y0, z0, x1, y1, z1, 顏色, 擺動]:朝 +z,腳在 0。顏色 0 上衣、1 皮膚、2 褲子、3 頭髮、4–5 樣子自己的
pub(crate) const BODY: [[f32; 8]; 6] = [
    [-0.24, 0.0, -0.12, -0.01, 0.72, 0.12, 2.0, 1.0],
    [0.01, 0.0, -0.12, 0.24, 0.72, 0.12, 2.0, 2.0],
    [-0.24, 0.72, -0.13, 0.24, 1.36, 0.13, 0.0, 0.0],
    [-0.46, 0.74, -0.12, -0.25, 1.36, 0.12, 0.0, 2.0],
    [0.25, 0.74, -0.12, 0.46, 1.36, 0.12, 0.0, 1.0],
    [-0.23, 1.36, -0.23, 0.23, 1.82, 0.23, 1.0, 0.0],
];
const ELDER: [[f32; 8]; 4] = [
    [-0.27, 0.12, -0.15, 0.27, 0.74, 0.15, 0.0, 0.0],
    [-0.2, 1.36, 0.2, 0.2, 1.52, 0.27, 5.0, 0.0],
    [-0.38, 1.8, -0.38, 0.38, 1.86, 0.38, 4.0, 0.0],
    [-0.2, 1.86, -0.2, 0.2, 1.98, 0.2, 4.0, 0.0],
];
const FOLK: [[f32; 8]; 3] = [
    [-0.34, 1.8, -0.34, 0.34, 1.85, 0.34, 4.0, 0.0],
    [-0.16, 1.85, -0.16, 0.16, 1.97, 0.16, 4.0, 0.0],
    [-0.2, 0.4, 0.13, 0.2, 1.2, 0.16, 5.0, 0.0],
];
/// 眼睛(網頁版畫在臉上)
pub(crate) const EYES: [[f32; 8]; 2] = [[-0.13, 1.56, 0.23, -0.06, 1.63, 0.24, 6.0, 0.0], [0.06, 1.56, 0.23, 0.13, 1.63, 0.24, 6.0, 0.0]];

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
/// 村長、其他人的顏色 4 和 5(網頁版 PL_JOBC)
const JC: [[[u8; 3]; 2]; 2] = [[[92, 64, 48], [240, 240, 236]], [[214, 184, 112], [236, 226, 200]]];

fn colour(c: usize, look: u8, shirt: usize, y: f32) -> [f32; 3] {
    match c {
        0 => SHIRT[shirt % 8],
        1 => [0.93, 0.76, 0.6],
        2 if y < 0.1 => [0.2, 0.15, 0.12],
        2 => [0.22, 0.27, 0.42],
        3 => [0.3, 0.2, 0.12],
        4 | 5 => JC[(look as usize).min(1)][c - 4].map(|v| v as f32 / 255.0),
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

/// 一組方塊烤成一個網格;sw:只要這種擺動的(0 不動、1、2)
pub(crate) fn bake(boxes: &[[f32; 8]], look: u8, shirt: usize, sw: f32) -> Option<Mesh> {
    let (mut pos, mut nrm, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::<u32>::new());
    for q in boxes.iter().filter(|q| q[7] == sw) {
        let (a, b) = (Vec3::new(q[0], q[1], q[2]), Vec3::new(q[3], q[4], q[5]));
        for d in 0..3 {
            for s in [false, true] {
                let (u, v) = ((d + 1) % 3, (d + 2) % 3);
                let mut n = Vec3::ZERO;
                n[d] = if s { 1.0 } else { -1.0 };
                let w = if s { b[d] } else { a[d] };
                let mk = |pu: f32, pv: f32| {
                    let mut p = Vec3::ZERO;
                    p[d] = w;
                    p[u] = pu;
                    p[v] = pv;
                    p
                };
                let mut c = [mk(a[u], a[v]), mk(b[u], a[v]), mk(b[u], b[v]), mk(a[u], b[v])];
                if !s {
                    c.reverse();
                }
                let base = pos.len() as u32;
                for p in c {
                    let k = colour(q[6] as usize, look, shirt, p.y.min(q[4] - 0.001).max(q[1]));
                    let sh = shade(n);
                    let lin = Color::srgb(k[0] * sh, k[1] * sh, k[2] * sh).to_linear();
                    pos.push(p.to_array());
                    nrm.push(n.to_array());
                    col.push([lin.red, lin.green, lin.blue, 1.0]);
                }
                idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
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

#[derive(Component)]
pub struct Person(usize);
#[derive(Component)]
pub struct Limb(f32);
#[derive(Component)]
pub struct PersonTag(usize);

#[derive(Resource, Default)]
pub struct People {
    mats: std::collections::HashMap<usize, Handle<StandardMaterial>>,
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
    inv: Res<Inv>,
    font: Res<UiFont>,
    mut look: ResMut<People>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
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
        let mat = mats.add(StandardMaterial { unlit: true, ..default() });
        look.mats.insert(i, mat.clone());
        let mut all: Vec<[f32; 8]> = BODY.to_vec();
        all.extend_from_slice(if n.look == 0 { &ELDER[..] } else { &FOLK[..] });
        all.extend_from_slice(&EYES);
        commands.entity(e).with_children(|c| {
            for sw in [0.0, 1.0, 2.0] {
                if let Some(m) = bake(&all, n.look, n.col, sw) {
                    c.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), Transform::default(), Limb(sw)));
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
            PersonTag(i),
        ));
    }
    let (camera, ctf) = cam.into_inner();
    let eye = ctf.translation();
    let t = time.elapsed_secs() % 3600.0;
    let (sun_el, dayf, _) = crate::sun_now(clock.tod);
    let light = (sun_el * 1.4 + 0.5).clamp(0.22, 1.0) * if clock.weather != 0 { 0.72 } else { 1.0 };
    let sky = (light * 0.7 + dayf * 0.4).min(1.0);
    let mut at: Vec<Option<Spot>> = vec![None; NPCS.len()];
    for (p, s, mut tf, mut vis) in &mut bodies {
        if let Some(x) = at.get_mut(p.0) {
            *x = Some(*s);
        }
        let (dx, dz) = (eye.x - s.x, eye.z - s.z);
        let a = if dx * dx + dz * dz < 64.0 { dx.atan2(dz) } else { s.a };
        tf.translation = Vec3::new(s.x, s.y, s.z);
        tf.rotation = tf.rotation.slerp(Quat::from_rotation_y(a), 0.15);
        *vis = Visibility::Visible;
        let tq = chunks.torch_at(s.x.floor() as i32, s.y as i32 + 1, s.z.floor() as i32) as f32 / 14.0;
        let b = sky.max((sky + tq * tq * 0.9).min(1.0));
        if let Some(mut m) = look.mats.get(&p.0).and_then(|h| mats.get_mut(h)) {
            m.base_color = Color::srgb(b, b, b);
        }
    }
    // 手輕輕擺(待著不動的樣子)
    for (l, mut tf) in &mut limbs {
        let s = (t * 1.6).sin() * 0.02;
        tf.translation = Vec3::new(0.0, 0.0, if l.0 == 1.0 { s } else if l.0 == 2.0 { -s } else { 0.0 });
    }
    let (found, tk) = now(&farm, &pets);
    let w = Now { day: clock.day, found: &found, peace: story.peace, reg: prog.reg, tamed_kinds: tk };
    let count = |id| inv.bag.count(id);
    for (tag, mut node, mut txt, mut col, mut vis) in &mut tags {
        let Some(s) = at.get(tag.0).copied().flatten() else { continue };
        let top = Vec3::new(s.x, s.y + 2.15, s.z);
        let d = top.distance(eye);
        if inv.open || d > 14.0 || crate::mobs::line_blocked(&world, eye.to_array(), top.to_array()) {
            *vis = Visibility::Hidden;
            continue;
        }
        let Ok(sp) = camera.world_to_viewport(ctf, top) else {
            *vis = Visibility::Hidden;
            continue;
        };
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
