//! 怪物、召喚的動物、箭和火球、怪物血條畫在畫面上。
//! 怪物和箭是實體:sync 把規則那邊新生的生成實體、打倒的拿掉,place 每幀擺;召喚的動物和寵物還用一池物件輪流畫。
//! 怪物的樣子照網頁版:一個個方塊,顏色加上花紋、雜訊、臉上的眼睛,先烤進頂點顏色(網頁版在著色器裡每個像素算)。
//! 會動的部分(走路擺腿、飄、晃)分成小物件,每幀照網頁版 petOff 移。

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::mobs::{self, ALLY_KINDS, KINDS, Kind};

/// 旗標裡跟動畫有關的位元
const ANIM: u8 = 1 | 4 | 8 | 32;

#[derive(Default)]
struct Buf {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Buf {
    fn quad(&mut self, c: [Vec3; 4], n: Vec3, col: [f32; 3]) {
        let b = self.pos.len() as u32;
        let lin = Color::srgb(col[0].min(1.0), col[1].min(1.0), col[2].min(1.0)).to_linear();
        for p in c {
            self.pos.push(p.to_array());
            self.nrm.push(n.to_array());
            self.col.push([lin.red, lin.green, lin.blue, 1.0]);
        }
        self.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    /// 剛被打的樣子:顏色往淺紅混 60%(網頁版 mix(base, (1, .5, .5), .6))
    fn hurt(&self) -> Buf {
        let red = Color::srgb(1.0, 0.5, 0.5).to_linear();
        let col = self
            .col
            .iter()
            .map(|c| [c[0] * 0.4 + red.red * 0.6, c[1] * 0.4 + red.green * 0.6, c[2] * 0.4 + red.blue * 0.6, 1.0])
            .collect();
        Buf { pos: self.pos.clone(), nrm: self.nrm.clone(), col, idx: self.idx.clone() }
    }
    fn mesh(self) -> Option<Mesh> {
        if self.idx.is_empty() {
            return None;
        }
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.col);
        m.insert_indices(Indices::U32(self.idx));
        Some(m)
    }
}

fn hash3(p: Vec3) -> f32 {
    let h = (p.x * 127.1 + p.y * 311.7 + p.z * 74.7).sin() * 43_758.547;
    h - h.floor()
}
fn fract(v: f32) -> f32 {
    v - v.floor()
}

/// 一個方塊的一面:軸 d(0 x、1 y、2 z),s 正面或背面;回傳四個角(逆時針朝外)
fn face_corners(a: Vec3, b: Vec3, d: usize, s: bool) -> ([Vec3; 4], Vec3) {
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
    let c = [mk(a[u], a[v]), mk(b[u], a[v]), mk(b[u], b[v]), mk(a[u], b[v])];
    // (u, v, d) 是右手系;背面要反過來
    if s { (c, n) } else { ([c[0], c[3], c[2], c[1]], n) }
}

/// 一面的明暗(網頁版 uShade 和底面的 AO)
fn shade(n: Vec3) -> f32 {
    if n.x.abs() > 0.5 {
        0.8
    } else if n.y > 0.5 {
        1.0
    } else if n.y < -0.5 {
        0.6
    } else {
        0.9
    }
}

/// 烤一種怪物的網格:每組動畫一份(一般的、發光的)。
/// pet:召喚的動物(網頁版寵物的畫法:眼睛小一點、一定是畫的,小龍的眼睛發光;花紋 5 鱗片和肚子、6 尾巴尖)
fn bake(kd: &Kind, pet: bool) -> Vec<(u8, [Option<Mesh>; 4])> {
    let mut groups: HashMap<u8, (Buf, Buf)> = HashMap::new();
    let res = if matches!(kd.pat, 8 | 9 | 10) { 48.0 } else { 32.0 };
    let pal = |slot: usize| -> ([f32; 3], bool) {
        let c = kd.pal[slot];
        ([c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0], c[3] == 1)
    };
    for p in kd.parts {
        let (a, b) = (Vec3::new(p[0], p[1], p[2]), Vec3::new(p[3], p[4], p[5]));
        let (cslot, fl) = (p[6] as usize, p[7] as u8);
        let (lit, glow) = groups.entry(fl & ANIM).or_default();
        for d in 0..3 {
            for s in [false, true] {
                let (_, n) = face_corners(a, b, d, s);
                let (u, v) = ((d + 1) % 3, (d + 2) % 3);
                let nu = ((b[u] - a[u]) * res).ceil().max(1.0) as i32;
                let nv = ((b[v] - a[v]) * res).ceil().max(1.0) as i32;
                for iu in 0..nu {
                    for iv in 0..nv {
                        let lo = |k: usize, i: i32, nn: i32| a[k] + (b[k] - a[k]) * i as f32 / nn as f32;
                        let (mut ca, mut cb) = (a, b);
                        ca[u] = lo(u, iu, nu);
                        cb[u] = lo(u, iu + 1, nu);
                        ca[v] = lo(v, iv, nv);
                        cb[v] = lo(v, iv + 1, nv);
                        let mut lp = (ca + cb) * 0.5;
                        lp[d] = if s { b[d] } else { a[d] };
                        let mut slot = cslot;
                        let mut scale = 1.0;
                        if slot == 0 && kd.pat == 5 {
                            if n.y < -0.5 {
                                slot = 2;
                            } else if ((lp.x * 14.0).floor() + (lp.y * 14.0).floor() + (lp.z * 14.0).floor()) as i32 % 2 == 0 {
                                scale = 0.88;
                            }
                        }
                        if slot == 0 && kd.pat == 6 && fl & 8 != 0 && lp.z < a.z + (b.z - a.z) * 0.3 {
                            slot = 1;
                        }
                        if slot == 0 {
                            let alt = match kd.pat {
                                4 => fract(lp.x * 7.0) < 0.16 || fract(lp.z * 7.0) < 0.16,
                                8 => fl == 0 && fract(lp.y * 12.0) < 0.35,
                                9 => fract(lp.y * 9.0 + (lp.x + lp.z) * 3.0) < 0.22,
                                // 寵物:牛的斑點、蜜蜂的條紋、虎斑
                                1 => hash3((lp * 7.0).floor()) < 0.32,
                                2 => fract(lp.z * 9.0) < 0.45,
                                3 => fract(lp.z * 10.0 + lp.y * 4.0) < 0.3,
                                _ => false,
                            };
                            if alt {
                                slot = 1;
                            } else if kd.pat == 10 && hash3((lp * 9.0).floor()) < 0.22 {
                                slot = 2;
                            }
                        }
                        let (c, g) = pal(slot);
                        let k = (0.94 + 0.1 * hash3((lp * 24.0).floor())) * scale;
                        let col = if g { c.map(|v| v * k * 1.1) } else { c.map(|v| v * k * shade(n)) };
                        let (q, _) = face_corners(ca, cb, d, s);
                        if g { &mut *glow } else { &mut *lit }.quad(q, n, col);
                    }
                }
            }
        }
        // 臉:前面兩隻眼睛(浮出來一點點)
        if fl & 16 != 0 {
            let (w, hh) = (b.x - a.x, b.y - a.y);
            let er = w.min(hh) * if pet { 0.09 } else { 0.12 };
            let ec = kd.pal[3];
            let mut ecol = [ec[0] as f32 / 255.0, ec[1] as f32 / 255.0, ec[2] as f32 / 255.0];
            let mut paint = ec[3] == 2;
            if pet {
                paint = kd.pat != 5;
                ecol = [1.0, 0.85, 0.3];
            }
            let cy = a.y + hh * 0.62;
            let z = b.z + 0.003;
            let n = Vec3::Z;
            for sgn in [-1.0f32, 1.0] {
                let cx = (a.x + b.x) * 0.5 + sgn * w * 0.27;
                let rect = |x0: f32, y0: f32, x1: f32, y1: f32, zz: f32| {
                    [Vec3::new(x0, y0, zz), Vec3::new(x1, y0, zz), Vec3::new(x1, y1, zz), Vec3::new(x0, y1, zz)]
                };
                if pet && kd.pat == 7 {
                    // 貓頭鷹:黃色的大眼睛,中間黑的
                    let er = w.min(hh) * 0.17;
                    lit.quad(rect(cx - er * 0.6, cy - er * 1.2, cx + er * 0.6, cy + er * 1.2, z), n, [0.98, 0.82, 0.25]);
                    lit.quad(rect(cx - er * 0.45, cy - er * 0.45, cx + er * 0.45, cy + er * 0.45, z + 0.001), n, [0.05, 0.05, 0.05]);
                } else if paint {
                    let (ex, ey) = (er * 0.6, er * 1.2);
                    lit.quad(rect(cx - ex, cy - ey, cx + ex, cy + ey, z), n, [0.149, 0.145, 0.188]);
                    // 亮點:外側上面
                    let (gx0, gx1) = if sgn > 0.0 { (cx + ex * 0.1, cx + ex) } else { (cx - ex, cx - ex * 0.1) };
                    lit.quad(rect(gx0, cy + ey * 0.3, gx1, cy + ey, z + 0.001), n, [1.0, 1.0, 1.0]);
                } else {
                    glow.quad(rect(cx - er, cy - er, cx + er, cy + er, z), n, ecol.map(|v| v * 1.1));
                }
            }
        }
    }
    let mut out: Vec<(u8, [Option<Mesh>; 4])> = groups
        .into_iter()
        .map(|(f, (l, g))| {
            let (lh, gh) = (l.hurt(), g.hurt());
            (f, [l.mesh(), g.mesh(), lh.mesh(), gh.mesh()])
        })
        .collect();
    out.sort_by_key(|g| g.0);
    out
}

/// 動畫的位移(網頁版 petOff)
fn pet_off(fl: u8, ph: f32, amp: f32) -> Vec3 {
    Vec3::new(
        if fl & 8 != 0 { (ph * 0.9 + 1.0).sin() * 0.03 } else { 0.0 },
        if fl & 4 != 0 { (ph * 2.3).sin() * 0.035 } else { 0.0 },
        if fl & 1 != 0 { ph.sin() * 0.07 * amp * if fl & 32 != 0 { -1.0 } else { 1.0 } } else { 0.0 },
    )
}

#[derive(Component)]
pub struct MobBody;
#[derive(Component)]
pub struct MobPart(u8);
#[derive(Component)]
pub struct MobMesh;
#[derive(Component)]
pub struct ArrowView;

/// 畫面上的一隻(怪物或召喚的動物)
pub struct Body {
    /// 第幾種樣子(怪物 0..9,召喚的動物接在後面)
    pub look: usize,
    pub id: u32,
    pub p: Vec3,
    pub yaw: f32,
    pub moving: bool,
    pub ws: f32,
    pub hurt: bool,
    /// 寶寶小一點
    pub scale: f32,
}

impl Body {
    pub fn of_mob(m: &mobs::Mob, me: Vec3) -> Body {
        Body {
            look: m.k,
            id: m.id,
            p: Vec3::new(m.x, m.y, m.z),
            yaw: (me.x - m.x).atan2(me.z - m.z),
            moving: m.moving,
            ws: m.ws,
            hurt: m.ht > 0.0,
            scale: 1.0,
        }
    }
    pub fn of_ally(a: &mobs::Ally) -> Body {
        Body { look: KINDS.len() + a.k, id: a.id, p: Vec3::new(a.x, a.y, a.z), yaw: a.yaw, moving: a.moving, ws: a.ws, hurt: false, scale: 1.0 }
    }
    /// 寵物和野生動物(接在召喚的動物後面)
    pub fn of_pet(p: &crate::pets::Pet) -> Body {
        Body {
            look: KINDS.len() + ALLY_KINDS.len() + p.s,
            id: p.id | 0x8000_0000,
            p: Vec3::new(p.x, p.y, p.z),
            yaw: p.a,
            moving: p.amp > 0.5,
            ws: p.t,
            hurt: false,
            scale: p.grown,
        }
    }
}

fn kind_of(look: usize) -> &'static Kind {
    let n = KINDS.len() + ALLY_KINDS.len();
    if look < KINDS.len() {
        &KINDS[look]
    } else if look < n {
        &ALLY_KINDS[look - KINDS.len()]
    } else {
        &crate::pets::LOOKS[look - n]
    }
}

/// 一隻的樣子:每個網格(物件、平常的、剛被打的)、受傷了沒、跟著亮度變暗的材質、走路的擺動
struct Look1 {
    shown: Vec<(Entity, Handle<Mesh>, Handle<Mesh>)>,
    hurt: bool,
    /// 跟著亮度變暗的材質(發光的部分另一個,永遠是亮的)
    lit: Handle<StandardMaterial>,
    /// 走路的擺動(慢慢變大變小)
    wa: f32,
}

/// 怪物實體身上的:牠的樣子和血條(血條另外兩個實體,跟著怪物一起拿掉)
#[derive(Component)]
pub struct MobView {
    look: Look1,
    bar: Option<(Entity, Entity)>,
}

/// 召喚的動物和寵物還沒變成實體:用一池物件輪流畫
struct Slot {
    root: Entity,
    look: Look1,
    id: u32,
}

#[derive(Resource, Default)]
pub struct MobLook {
    /// 每種怪物:每組動畫的 [一般, 發光, 一般(被打), 發光(被打)]
    kinds: Vec<Vec<(u8, [Option<Handle<Mesh>>; 4])>>,
    pool: Vec<Vec<Slot>>,
    bar_quad: Handle<Mesh>,
    bar_mats: (Handle<StandardMaterial>, Handle<StandardMaterial>),
    arrow_mesh: Handle<Mesh>,
    arrow_mat: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    fire_mesh: Handle<Mesh>,
    fire_mat: Handle<StandardMaterial>,
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut look = MobLook::default();
    for (i, kd) in KINDS.iter().chain(ALLY_KINDS.iter()).chain(crate::pets::LOOKS.iter()).enumerate() {
        let groups = bake(kd, i >= KINDS.len()).into_iter().map(|(f, ms)| (f, ms.map(|m| m.map(|m| meshes.add(m))))).collect();
        look.kinds.push(groups);
        look.pool.push(Vec::new());
    }
    look.bar_quad = meshes.add(Rectangle::new(1.0, 1.0));
    let flat = |c: Color| StandardMaterial { base_color: c, unlit: true, cull_mode: None, ..default() };
    look.bar_mats = (mats.add(flat(Color::BLACK)), mats.add(flat(Color::srgb_u8(0x6e, 0xe2, 0x7a))));
    look.glow = mats.add(StandardMaterial { unlit: true, ..default() });
    look.arrow_mesh = meshes.add(Cuboid::new(0.05, 0.05, 0.6));
    look.arrow_mat = mats.add(StandardMaterial { base_color: Color::srgb_u8(0xd9, 0xd2, 0xc0), unlit: true, ..default() });
    look.fire_mesh = meshes.add(Cuboid::new(0.32, 0.32, 0.32));
    look.fire_mat = mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.62, 0.2), unlit: true, ..default() });
    commands.insert_resource(look);
}

/// 在 e 底下掛上第 kind 種的方塊(每組動畫一個小物件)
fn add_model(e: &mut EntityCommands, ml: &MobLook, kind: usize, mats: &mut Assets<StandardMaterial>) -> Look1 {
    let lit = mats.add(StandardMaterial { unlit: true, ..default() });
    let glow = ml.glow.clone();
    let mut shown = Vec::new();
    e.with_children(|c| {
        for (f, ms) in ml.kinds.get(kind).into_iter().flatten() {
            let mut e = c.spawn((Transform::default(), Visibility::Inherited, MobPart(*f)));
            e.with_children(|cc| {
                for (j, mat) in [(0, &lit), (1, &glow)] {
                    if let (Some(a), Some(b)) = (&ms[j], &ms[j + 2]) {
                        let id = cc.spawn((Mesh3d(a.clone()), MeshMaterial3d(mat.clone()), Transform::default(), MobMesh)).id();
                        shown.push((id, a.clone(), b.clone()));
                    }
                }
            });
        }
    });
    Look1 { shown, hurt: false, lit, wa: 0.0 }
}

/// 擺一隻:位置、面向、動畫、亮度和受傷變紅。回傳根的 Transform
#[allow(clippy::too_many_arguments)]
fn pose<F: bevy::ecs::query::QueryFilter>(
    l: &mut Look1,
    root: Entity,
    m: &Body,
    t: f32,
    br: f32,
    mats: &mut Assets<StandardMaterial>,
    children: &Query<&Children>,
    parts: &mut Query<(&MobPart, &mut Transform), F>,
    mesh_q: &mut Query<&mut Mesh3d, With<MobMesh>>,
) -> Transform {
    let kd = kind_of(m.look);
    l.wa += ((if m.moving { 1.0 } else { 0.0 }) - l.wa) * 0.25;
    let ph = m.ws % 6283.2 + t * 2.5;
    if let Ok(ch) = children.get(root) {
        for c in ch.iter() {
            if let Ok((p, mut ptf)) = parts.get_mut(c) {
                ptf.translation = pet_off(p.0, ph, l.wa);
            }
        }
    }
    if let Some(mut mm) = mats.get_mut(&l.lit) {
        mm.base_color = Color::srgb(br, br, br);
    }
    if m.hurt != l.hurt {
        l.hurt = m.hurt;
        for (e, a, h) in &l.shown {
            if let Ok(mut mh) = mesh_q.get_mut(*e) {
                mh.0 = if m.hurt { h.clone() } else { a.clone() };
            }
        }
    }
    Transform { translation: m.p, rotation: Quat::from_rotation_y(m.yaw), scale: Vec3::new(kd.sx, kd.sy, kd.sx) * m.scale }
}

/// 血條的兩片:黑底、綠色(f:剩多少)
fn bar_tf(m: &Body, f: f32, eye: &Transform) -> (Transform, Transform) {
    let kd = kind_of(m.look);
    let top = m.p + Vec3::Y * (kd.h() + 0.18) * kd.sy;
    let (bw, bh) = (0.8, 0.07);
    let right = eye.rotation * Vec3::X;
    let toward = (eye.translation - top).normalize_or_zero() * 0.01;
    let c = top - right * (bw * (1.0 - f) / 2.0) + toward;
    (
        Transform { translation: top, rotation: eye.rotation, scale: Vec3::new(bw, bh, 1.0) },
        Transform { translation: c, rotation: eye.rotation, scale: Vec3::new(bw * f.max(0.001), bh, 1.0) },
    )
}

/// 規則那邊這一幀打倒的、新生的怪物和箭:拿掉、生成實體(怪物掛上方塊,箭掛上網格)
pub fn sync(
    mut commands: Commands,
    mut st: ResMut<mobs::Mobs>,
    ml: Res<MobLook>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mob_q: Query<(Entity, &mobs::Mob, &MobView)>,
    arrow_q: Query<(Entity, &mobs::Arrow)>,
) {
    let st = &mut *st;
    let wipe = std::mem::take(&mut st.wipe);
    for (e, m, v) in &mob_q {
        if wipe || st.gone.contains(&m.id) {
            commands.entity(e).despawn();
            if let Some((a, b)) = v.bar {
                commands.entity(a).despawn();
                commands.entity(b).despawn();
            }
        }
    }
    for (e, a) in &arrow_q {
        if wipe || st.gone_arrows.contains(&a.id) {
            commands.entity(e).despawn();
        }
    }
    st.gone.clear();
    st.gone_arrows.clear();
    for m in st.born.drain(..) {
        let k = m.k;
        let mut e = commands.spawn((Transform::from_xyz(m.x, m.y, m.z), Visibility::Visible, m));
        let look = add_model(&mut e, &ml, k, &mut mats);
        e.insert(MobView { look, bar: None });
    }
    for mut a in st.born_arrows.drain(..) {
        st.aseq += 1;
        a.id = st.aseq;
        let (mesh, mat) = if a.k > 0 { (&ml.fire_mesh, &ml.fire_mat) } else { (&ml.arrow_mesh, &ml.arrow_mat) };
        commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::from_xyz(a.x, a.y, a.z), Visibility::Hidden, ArrowView, a));
    }
}

/// 血條的實體
#[derive(Component)]
pub struct Bar;

/// 每幀:每隻怪物擺到位置、面向你、動畫、亮度和受傷變紅、血條(沒滿才有);箭和火球跟著飛
#[allow(clippy::too_many_arguments)]
pub fn place(
    mut commands: Commands,
    time: Res<Time>,
    chunks: Res<crate::Chunks>,
    clock: Res<crate::Clock>,
    ml: Res<MobLook>,
    cam: Single<&Transform, With<crate::Me>>,
    me: Single<&crate::Me>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut mob_q: Query<(Entity, &mobs::Mob, &mut MobView, &mut Transform), Without<crate::Me>>,
    mut parts: Query<(&MobPart, &mut Transform), (Without<crate::Me>, Without<mobs::Mob>)>,
    mut bars: Query<(&mut Transform, &mut Visibility), (With<Bar>, Without<crate::Me>, Without<mobs::Mob>, Without<MobPart>)>,
    mut arrow_q: Query<(&mobs::Arrow, &mut Transform, &mut Visibility), (Without<crate::Me>, Without<mobs::Mob>, Without<MobPart>, Without<Bar>)>,
    children: Query<&Children>,
    mut mesh_q: Query<&mut Mesh3d, With<MobMesh>>,
) {
    let t = time.elapsed_secs() % 3600.0;
    let bright = crate::bright_fn(&chunks, &clock);
    let p = me.body.pos;
    let mev = Vec3::new(p[0], p[1], p[2]);
    let eye: &Transform = &cam;
    for (e, m, mut v, mut tf) in &mut mob_q {
        let b = Body::of_mob(m, mev);
        *tf = pose(&mut v.look, e, &b, t, bright(b.p + Vec3::Y), &mut mats, &children, &mut parts, &mut mesh_q);
        let full = (m.hp < m.mx).then(|| (m.hp.max(0) as f32 / m.mx as f32).clamp(0.0, 1.0));
        match (full, v.bar) {
            (Some(f), Some((bk, fr))) => {
                let (tb, tfr) = bar_tf(&b, f, eye);
                for (e, tt) in [(bk, tb), (fr, tfr)] {
                    if let Ok((mut t0, mut vis)) = bars.get_mut(e) {
                        *t0 = tt;
                        *vis = Visibility::Visible;
                    }
                }
            }
            (Some(f), None) => {
                let (tb, tfr) = bar_tf(&b, f, eye);
                let bk = commands.spawn((Mesh3d(ml.bar_quad.clone()), MeshMaterial3d(ml.bar_mats.0.clone()), tb, Visibility::Visible, Bar)).id();
                let fr = commands.spawn((Mesh3d(ml.bar_quad.clone()), MeshMaterial3d(ml.bar_mats.1.clone()), tfr, Visibility::Visible, Bar)).id();
                v.bar = Some((bk, fr));
            }
            (None, Some((bk, fr))) => {
                for e in [bk, fr] {
                    if let Ok((_, mut vis)) = bars.get_mut(e) {
                        *vis = Visibility::Hidden;
                    }
                }
            }
            (None, None) => {}
        }
    }
    for (a, mut t0, mut vis) in &mut arrow_q {
        let pos = Vec3::new(a.x, a.y, a.z);
        if a.k > 0 {
            // 火球、流星:發光的橘色方塊(會轉)
            let sc = if a.k == 2 { 2.2 } else { 1.0 };
            *t0 = Transform { translation: pos, rotation: Quat::from_euler(EulerRot::XYZ, t * 7.0, t * 5.0, 0.0), scale: Vec3::splat(sc) };
            *vis = Visibility::Visible;
        } else {
            let vel = Vec3::new(a.vx, a.vy, a.vz);
            *t0 = Transform::from_translation(pos).looking_to(vel.normalize_or(Vec3::Z), Vec3::Y);
            // 剛射出去、還貼在眼前的箭先不畫(不然會變成一大塊白色擋住畫面)
            *vis = if pos.distance(eye.translation) < 1.2 { Visibility::Hidden } else { Visibility::Visible };
        }
    }
}

/// 召喚的動物和寵物(還沒變成實體):一池物件輪流擺
#[allow(clippy::too_many_arguments)]
pub fn draw(
    commands: &mut Commands,
    t: f32,
    list: &[Body],
    bright: impl Fn(Vec3) -> f32,
    look: &mut MobLook,
    mats: &mut Assets<StandardMaterial>,
    q: &mut Query<(&mut Transform, &mut Visibility), (Without<crate::Me>, Without<MobPart>, Without<mobs::Mob>)>,
    parts: &mut Query<(&MobPart, &mut Transform), (Without<crate::Me>, Without<mobs::Mob>)>,
    children: &Query<&Children>,
    mesh_q: &mut Query<&mut Mesh3d, With<MobMesh>>,
) {
    let mut used = vec![0usize; look.pool.len()];
    for m in list {
        let n = used[m.look];
        used[m.look] += 1;
        if n == look.pool[m.look].len() {
            let mut e = commands.spawn((Transform::default(), Visibility::Visible, MobBody));
            let l = add_model(&mut e, look, m.look, mats);
            let root = e.id();
            look.pool[m.look].push(Slot { root, look: l, id: 0 });
        }
        let slot = &mut look.pool[m.look][n];
        if slot.id != m.id {
            slot.id = m.id;
            slot.look.wa = 0.0;
        }
        let tf = pose(&mut slot.look, slot.root, m, t, bright(m.p + Vec3::Y), mats, children, parts, mesh_q);
        if let Ok((mut t0, mut vis)) = q.get_mut(slot.root) {
            *t0 = tf;
            *vis = Visibility::Visible;
        }
    }
    for (k, pool) in look.pool.iter_mut().enumerate() {
        for s in pool.iter_mut().skip(used[k]) {
            s.id = 0;
            if let Ok((_, mut vis)) = q.get_mut(s.root) {
                *vis = Visibility::Hidden;
            }
        }
    }
}
