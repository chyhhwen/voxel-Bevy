//! 技能的特效:一小團一小團的粒子(網頁版 puff)和地上、身上的光圈(網頁版 ringFx)。
//! 粒子是很小的發光方塊,光圈用 Gizmos 畫線。資料放在 Fx(純資料),畫的部分在 draw。

use std::collections::HashMap;

use bevy::prelude::*;

use crate::mobs::Puff;

/// 同時最多幾顆粒子
const MAX: usize = 300;

struct Part {
    p: Vec3,
    v: Vec3,
    life: f32,
    max: f32,
    col: u32,
    grav: f32,
    size: f32,
}

struct Ring {
    name: &'static str,
    p: Vec3,
    t: f32,
}

#[derive(Default)]
#[derive(bevy::prelude::Resource)]
pub struct Fx {
    parts: Vec<Part>,
    rings: Vec<Ring>,
    rng: u32,
    /// 連線時:自己這邊做出來的特效也記一份,mp 送給一起玩的人(他們收到的用 play_* 放,不會再傳回來)
    pub relay: bool,
    pub sent: Vec<Sent>,
}

/// 要送給一起玩的人的特效
#[derive(Clone, Debug, PartialEq)]
pub enum Sent {
    Puff(Puff),
    Ring(&'static str, [f32; 3]),
}

/// 光圈的名字(連線收到的字串換回這裡的)
pub const RINGS: [&str; 11] = ["whirl", "roar", "boom", "eagle", "rain", "meteor", "charge", "wall", "ward", "heal", "summon"];

/// 每種光圈留多久(網頁版 FX_DUR)
fn dur(name: &str) -> f32 {
    match name {
        "whirl" | "boom" | "charge" => 0.5,
        "roar" => 0.7,
        "eagle" | "wall" => 0.8,
        "ward" => 0.9,
        "summon" => 1.3,
        _ => 1.0,
    }
}

fn rgb(c: u32) -> Color {
    Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

impl Fx {
    fn rnd(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }
    pub fn puff(&mut self, f: &Puff) {
        if self.relay {
            self.sent.push(Sent::Puff(f.clone()));
        }
        self.play_puff(f);
    }
    /// 放一團粒子(別人那邊來的:不再送出去)
    pub fn play_puff(&mut self, f: &Puff) {
        for _ in 0..f.n.min(60) {
            if self.parts.len() >= MAX {
                self.parts.remove(0);
            }
            let (a, b, c) = (self.rnd(), self.rnd(), self.rnd());
            let p = Vec3::new(f.p[0] + (a - 0.5) * f.spread, f.p[1] + b * 0.2, f.p[2] + (c - 0.5) * f.spread);
            let (d, e, g) = (self.rnd(), self.rnd(), self.rnd());
            let v = Vec3::new((d - 0.5) * 1.8, f.up * (0.5 + e * 0.7), (g - 0.5) * 1.8);
            let life = 0.45 + self.rnd() * 0.4 + if f.glyph { 0.5 } else { 0.0 };
            let size = if f.glyph { 0.07 } else { 0.04 };
            self.parts.push(Part { p, v, life, max: life, col: f.col, grav: if f.glyph { 1.2 } else { 9.0 }, size });
        }
    }
    pub fn ring(&mut self, name: &'static str, p: [f32; 3]) {
        if self.relay {
            self.sent.push(Sent::Ring(name, p));
        }
        self.play_ring(name, p);
    }
    pub fn play_ring(&mut self, name: &'static str, p: [f32; 3]) {
        self.rings.push(Ring { name, p: Vec3::from_array(p), t: 0.0 });
    }
    pub fn tick(&mut self, h: f32) {
        for q in self.parts.iter_mut() {
            q.life -= h;
            q.v.y -= q.grav * h;
            q.p += q.v * h;
        }
        self.parts.retain(|q| q.life > 0.0);
        for r in self.rings.iter_mut() {
            r.t += h;
        }
        self.rings.retain(|r| r.t < dur(r.name));
    }
    #[cfg(test)]
    pub fn count(&self) -> (usize, usize) {
        (self.parts.len(), self.rings.len())
    }
}

/// 結界釘之間的線:一條亮的,上面兩條淡的,慢慢一明一暗。太遠的不畫
pub fn draw_wards(world: Res<crate::World>, time: Res<Time>, me: Single<&crate::Me>, mut gizmos: Gizmos) {
    let eye = Vec3::from_array(me.body.pos);
    let pulse = 0.8 + 0.2 * (time.elapsed_secs() * 2.2).sin();
    for l in &world.wards.lines {
        let (a, b) = (Vec3::from_array(l.a), Vec3::from_array(l.b));
        if a.distance(eye).min(b.distance(eye)) > 64.0 {
            continue;
        }
        for (y, c, k) in [(0.5, 0xff5a3c, 1.0), (0.54, 0xffd766, 0.9), (1.0, 0xffd766, 0.45), (1.5, 0xffd766, 0.2)] {
            gizmos.line(a + Vec3::Y * y, b + Vec3::Y * y, rgb(c).with_alpha(k * pulse));
        }
    }
}

#[derive(Component)]
pub struct FxPart;

#[derive(Resource, Default)]
pub struct FxLook {
    cube: Handle<Mesh>,
    mats: HashMap<u32, Handle<StandardMaterial>>,
    pool: Vec<Entity>,
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(FxLook { cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)), ..default() });
}

/// 每幀:粒子擺到位置(快消失時變小),光圈畫線
pub fn draw(
    commands: &mut Commands,
    fx: &Fx,
    look: &mut FxLook,
    mats: &mut Assets<StandardMaterial>,
    q: &mut Query<(&mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>), With<FxPart>>,
    gizmos: &mut Gizmos,
) {
    for (i, p) in fx.parts.iter().enumerate() {
        if i == look.pool.len() {
            let e = commands.spawn((Mesh3d(look.cube.clone()), MeshMaterial3d(Handle::<StandardMaterial>::default()), Transform::default(), Visibility::Hidden, FxPart, bevy::light::NotShadowCaster)).id();
            look.pool.push(e);
            continue;
        }
        let mat = look.mats.entry(p.col).or_insert_with(|| mats.add(StandardMaterial { base_color: rgb(p.col), unlit: true, ..default() })).clone();
        if let Ok((mut tf, mut vis, mut m)) = q.get_mut(look.pool[i]) {
            let k = (p.life / p.max).clamp(0.0, 1.0);
            *tf = Transform::from_translation(p.p).with_scale(Vec3::splat(p.size * (0.4 + 0.6 * k)));
            *vis = Visibility::Visible;
            if m.0 != mat {
                m.0 = mat;
            }
        }
    }
    for &e in look.pool.iter().skip(fx.parts.len()) {
        if let Ok((_, mut vis, _)) = q.get_mut(e) {
            *vis = Visibility::Hidden;
        }
    }
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for r in &fx.rings {
        let q = (r.t / dur(r.name)).clamp(0.0, 1.0);
        let fade = 1.0 - q;
        let at = |dy: f32| r.p + Vec3::Y * dy;
        let circle = |g: &mut Gizmos, y: f32, rad: f32, c: u32| {
            g.circle(Isometry3d::new(at(y), flat), rad, rgb(c).with_alpha(fade)).resolution(40);
        };
        match r.name {
            "whirl" => {
                let rot = Quat::from_rotation_y(q * std::f32::consts::TAU * 1.2);
                gizmos.arc_3d(2.4, 2.6, Isometry3d::new(at(0.9), rot), Color::srgba(0.91, 0.96, 1.0, fade)).resolution(30);
                gizmos.arc_3d(2.4, 2.4, Isometry3d::new(at(0.95), rot), Color::srgba(0.91, 0.96, 1.0, fade * 0.6)).resolution(30);
            }
            "roar" => circle(gizmos, 0.1, 0.5 + q * 4.0, 0xff6a4a),
            "boom" => circle(gizmos, 0.0, 0.3 + q * 2.2, 0xffa040),
            "eagle" => circle(gizmos, 1.7, 1.3 - q, 0xffd766),
            "rain" => circle(gizmos, 0.05, 2.5 * (1.0 - q * 0.4), 0xd8e8ff),
            "meteor" => circle(gizmos, 0.05, 3.6 * (1.0 - q * 0.4), 0xff7a3a),
            "charge" => circle(gizmos, 0.9, 0.7 + q * 0.6, 0xd8c8a8),
            "wall" => circle(gizmos, 0.9, 0.7 + q * 0.6, 0x9cc8ff),
            "ward" => circle(gizmos, 0.9, 0.7 + q * 0.6, 0xfff3a0),
            "heal" => circle(gizmos, 0.1 + q * 1.8, 0.8, 0x8fe0a0),
            "summon" => {
                circle(gizmos, 0.05, 1.2, 0xc58cff);
                circle(gizmos, 0.05, 0.936, 0xc58cff);
                // 轉的星星
                let c = rgb(0xc58cff).with_alpha(fade);
                let pts: Vec<Vec3> = (0..6)
                    .map(|i| {
                        let a = q * 2.0 + i as f32 * std::f32::consts::TAU / 5.0 * 2.0;
                        at(0.06) + Vec3::new(a.cos(), 0.0, a.sin()) * 0.93
                    })
                    .collect();
                gizmos.linestrip(pts, c);
            }
            _ => {}
        }
    }
}
