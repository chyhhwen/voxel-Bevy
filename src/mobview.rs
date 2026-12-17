//! 怪物、箭、怪物血條畫在畫面上。
//! 怪物的樣子照網頁版:一個個方塊,顏色加上花紋、雜訊、臉上的眼睛,先烤進頂點顏色(網頁版在著色器裡每個像素算)。
//! 會動的部分(走路擺腿、飄、晃)分成小物件,每幀照網頁版 petOff 移。

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::mobs::{self, KINDS, Kind};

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

/// 烤一種怪物的網格:每組動畫一份(一般的、發光的)
fn bake(kd: &Kind) -> Vec<(u8, [Option<Mesh>; 4])> {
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
                        if slot == 0 {
                            let alt = match kd.pat {
                                4 => fract(lp.x * 7.0) < 0.16 || fract(lp.z * 7.0) < 0.16,
                                8 => fl == 0 && fract(lp.y * 12.0) < 0.35,
                                9 => fract(lp.y * 9.0 + (lp.x + lp.z) * 3.0) < 0.22,
                                _ => false,
                            };
                            if alt {
                                slot = 1;
                            } else if kd.pat == 10 && hash3((lp * 9.0).floor()) < 0.22 {
                                slot = 2;
                            }
                        }
                        let (c, g) = pal(slot);
                        let k = 0.94 + 0.1 * hash3((lp * 24.0).floor());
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
            let er = w.min(hh) * 0.12;
            let ec = kd.pal[3];
            let ecol = [ec[0] as f32 / 255.0, ec[1] as f32 / 255.0, ec[2] as f32 / 255.0];
            let paint = ec[3] == 2;
            let cy = a.y + hh * 0.62;
            let z = b.z + 0.003;
            let n = Vec3::Z;
            for sgn in [-1.0f32, 1.0] {
                let cx = (a.x + b.x) * 0.5 + sgn * w * 0.27;
                let rect = |x0: f32, y0: f32, x1: f32, y1: f32, zz: f32| {
                    [Vec3::new(x0, y0, zz), Vec3::new(x1, y0, zz), Vec3::new(x1, y1, zz), Vec3::new(x0, y1, zz)]
                };
                if paint {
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
pub struct BarBack;
#[derive(Component)]
pub struct BarFront;
#[derive(Component)]
pub struct ArrowView;

struct Slot {
    root: Entity,
    /// 每個網格:物件、平常的、剛被打的
    shown: Vec<(Entity, Handle<Mesh>, Handle<Mesh>)>,
    hurt: bool,
    /// 跟著亮度變暗的材質(發光的部分另一個,永遠是亮的)
    lit: Handle<StandardMaterial>,
    /// 走路的擺動(慢慢變大變小)
    wa: f32,
    id: u32,
}

#[derive(Resource, Default)]
pub struct MobLook {
    /// 每種怪物:每組動畫的 [一般, 發光, 一般(被打), 發光(被打)]
    kinds: Vec<Vec<(u8, [Option<Handle<Mesh>>; 4])>>,
    pool: Vec<Vec<Slot>>,
    bars: Vec<(Entity, Entity)>,
    arrows: Vec<Entity>,
    bar_quad: Handle<Mesh>,
    bar_mats: (Handle<StandardMaterial>, Handle<StandardMaterial>),
    arrow_mesh: Handle<Mesh>,
    arrow_mat: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut look = MobLook::default();
    for kd in KINDS.iter() {
        let groups = bake(kd).into_iter().map(|(f, ms)| (f, ms.map(|m| m.map(|m| meshes.add(m))))).collect();
        look.kinds.push(groups);
        look.pool.push(Vec::new());
    }
    look.bar_quad = meshes.add(Rectangle::new(1.0, 1.0));
    let flat = |c: Color| StandardMaterial { base_color: c, unlit: true, cull_mode: None, ..default() };
    look.bar_mats = (mats.add(flat(Color::BLACK)), mats.add(flat(Color::srgb_u8(0x6e, 0xe2, 0x7a))));
    look.glow = mats.add(StandardMaterial { unlit: true, ..default() });
    look.arrow_mesh = meshes.add(Cuboid::new(0.05, 0.05, 0.6));
    look.arrow_mat = mats.add(StandardMaterial { base_color: Color::srgb_u8(0xd9, 0xd2, 0xc0), unlit: true, ..default() });
    commands.insert_resource(look);
}

/// 每幀:怪物擺到位置、面向你、動畫、亮度和受傷變紅;血條;箭
#[allow(clippy::too_many_arguments)]
pub fn draw(
    commands: &mut Commands,
    t: f32,
    list: (&[mobs::Mob], &[mobs::Arrow]),
    eye: Transform,
    me: Vec3,
    bright: impl Fn(Vec3) -> f32,
    look: &mut MobLook,
    mats: &mut Assets<StandardMaterial>,
    q: &mut Query<(&mut Transform, &mut Visibility), (Without<crate::Me>, Without<MobPart>)>,
    parts: &mut Query<(&MobPart, &mut Transform), Without<crate::Me>>,
    children: &Query<&Children>,
    mesh_q: &mut Query<&mut Mesh3d, With<MobMesh>>,
) {
    let (mobs, arrows) = list;
    let mut used = vec![0usize; KINDS.len()];
    let mut bars = 0;
    for m in mobs {
        let kd = m.kind();
        let pool = &mut look.pool[m.k];
        let n = used[m.k];
        used[m.k] += 1;
        if n == pool.len() {
            let lit = mats.add(StandardMaterial { unlit: true, ..default() });
            let glow = look.glow.clone();
            let mut shown = Vec::new();
            let root = commands
                .spawn((Transform::default(), Visibility::Visible, MobBody))
                .with_children(|c| {
                    for (f, ms) in &look.kinds[m.k] {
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
                })
                .id();
            pool.push(Slot { root, shown, hurt: false, lit, wa: 0.0, id: 0 });
        }
        let slot = &mut pool[n];
        if slot.id != m.id {
            slot.id = m.id;
            slot.wa = 0.0;
        }
        slot.wa += ((if m.moving { 1.0 } else { 0.0 }) - slot.wa) * 0.25;
        let yaw = (me.x - m.x).atan2(me.z - m.z);
        let tf = Transform {
            translation: Vec3::new(m.x, m.y, m.z),
            rotation: Quat::from_rotation_y(yaw),
            scale: Vec3::new(kd.sx, kd.sy, kd.sx),
        };
        if let Ok((mut t0, mut vis)) = q.get_mut(slot.root) {
            *t0 = tf;
            *vis = Visibility::Visible;
        }
        let ph = m.ws % 6283.2 + t * 2.5;
        if let Ok(ch) = children.get(slot.root) {
            for c in ch.iter() {
                if let Ok((p, mut ptf)) = parts.get_mut(c) {
                    ptf.translation = pet_off(p.0, ph, slot.wa);
                }
            }
        }
        let b = bright(Vec3::new(m.x, m.y + 1.0, m.z));
        if let Some(mut mm) = mats.get_mut(&slot.lit) {
            mm.base_color = Color::srgb(b, b, b);
        }
        let hurt = m.ht > 0.0;
        if hurt != slot.hurt {
            slot.hurt = hurt;
            for (e, a, h) in &slot.shown {
                if let Ok(mut mh) = mesh_q.get_mut(*e) {
                    mh.0 = if hurt { h.clone() } else { a.clone() };
                }
            }
        }
        // 血條(沒滿才有)
        if m.hp < kd.hp {
            if bars == look.bars.len() {
                let bk = commands.spawn((Mesh3d(look.bar_quad.clone()), MeshMaterial3d(look.bar_mats.0.clone()), Transform::default(), Visibility::Visible, BarBack)).id();
                let fr = commands.spawn((Mesh3d(look.bar_quad.clone()), MeshMaterial3d(look.bar_mats.1.clone()), Transform::default(), Visibility::Visible, BarFront)).id();
                look.bars.push((bk, fr));
            }
            let (bk, fr) = look.bars[bars];
            bars += 1;
            let top = Vec3::new(m.x, m.y + (kd.h() + 0.18) * kd.sy, m.z);
            let (bw, bh) = (0.8, 0.07);
            let f = (m.hp.max(0) as f32 / kd.hp as f32).clamp(0.0, 1.0);
            let right = eye.rotation * Vec3::X;
            let toward = (eye.translation - top).normalize_or_zero() * 0.01;
            if let Ok((mut t0, mut vis)) = q.get_mut(bk) {
                *t0 = Transform { translation: top, rotation: eye.rotation, scale: Vec3::new(bw, bh, 1.0) };
                *vis = Visibility::Visible;
            }
            if let Ok((mut t0, mut vis)) = q.get_mut(fr) {
                let c = top - right * (bw * (1.0 - f) / 2.0) + toward;
                *t0 = Transform { translation: c, rotation: eye.rotation, scale: Vec3::new(bw * f.max(0.001), bh, 1.0) };
                *vis = Visibility::Visible;
            }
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
    for &(bk, fr) in look.bars.iter().skip(bars) {
        for e in [bk, fr] {
            if let Ok((_, mut vis)) = q.get_mut(e) {
                *vis = Visibility::Hidden;
            }
        }
    }
    for (i, a) in arrows.iter().enumerate() {
        if i == look.arrows.len() {
            let e = commands.spawn((Mesh3d(look.arrow_mesh.clone()), MeshMaterial3d(look.arrow_mat.clone()), Transform::default(), Visibility::Visible, ArrowView)).id();
            look.arrows.push(e);
        }
        let v = Vec3::new(a.vx, a.vy, a.vz);
        let p = Vec3::new(a.x, a.y, a.z);
        if let Ok((mut t0, mut vis)) = q.get_mut(look.arrows[i]) {
            *t0 = Transform::from_translation(p).looking_to(v.normalize_or(Vec3::Z), Vec3::Y);
            // 剛射出去、還貼在眼前的箭先不畫(不然會變成一大塊白色擋住畫面)
            *vis = if p.distance(eye.translation) < 1.2 { Visibility::Hidden } else { Visibility::Visible };
        }
    }
    for &e in look.arrows.iter().skip(arrows.len()) {
        if let Ok((_, mut vis)) = q.get_mut(e) {
            *vis = Visibility::Hidden;
        }
    }
}
