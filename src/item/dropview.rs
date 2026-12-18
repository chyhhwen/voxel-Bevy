//! 地上的東西畫在畫面上:每個東西是一個實體(身上是 `drops::Drop`),底下掛三張朝著相機的小圖,疊越多張露出越多。
//! sync 把規則那邊新掉的生成實體、撿走的拿掉;place 每幀擺。

use std::collections::HashMap;

use bevy::prelude::*;

use crate::Me;
use crate::drops::{self, DROP_MAX, Drop};
use crate::items::Id;
use crate::ui::Icons;

/// 一個東西底下的第幾張小圖
#[derive(Component)]
pub struct DropSprite(u8);

#[derive(Resource, Default)]
pub struct DropLook {
    quad: Handle<Mesh>,
    /// 每種物品一個材質(圖示),亮度一起變
    mats: HashMap<Id, Handle<StandardMaterial>>,
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(DropLook { quad: meshes.add(Rectangle::new(1.0, 1.0)), mats: HashMap::new() });
}

/// 規則那邊這一幀拿掉的、新掉的:拿掉、生成實體;超過上限最舊的消失
pub fn sync(
    mut commands: Commands,
    mut st: ResMut<drops::Drops>,
    mut look: ResMut<DropLook>,
    icons: Option<Res<Icons>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    q: Query<(Entity, &Drop)>,
) {
    let st = &mut *st;
    let wipe = std::mem::take(&mut st.wipe);
    let mut live: Vec<(u32, Entity)> = Vec::new();
    for (e, d) in &q {
        if wipe || st.gone.contains(&d.id) {
            commands.entity(e).despawn();
        } else {
            live.push((d.id, e));
        }
    }
    st.gone.clear();
    let over = (live.len() + st.born.len()).saturating_sub(DROP_MAX);
    if over > 0 {
        live.sort_by_key(|x| x.0);
        for &(_, e) in live.iter().take(over) {
            commands.entity(e).despawn();
        }
        let rest = over.saturating_sub(live.len()).min(st.born.len());
        st.born.drain(..rest);
    }
    let quad = look.quad.clone();
    for d in st.born.drain(..) {
        let img = icons.as_ref().and_then(|i| i.img.get(&d.s.id)).cloned();
        let mat = img.map(|img| {
            look.mats
                .entry(d.s.id)
                .or_insert_with(|| {
                    mats.add(StandardMaterial { base_color_texture: Some(img), unlit: true, alpha_mode: AlphaMode::Mask(0.5), cull_mode: None, ..default() })
                })
                .clone()
        });
        commands.spawn((Transform::from_xyz(d.p[0], d.p[1], d.p[2]), Visibility::Hidden, d)).with_children(|c| {
            if let Some(m) = mat {
                for i in 0..3 {
                    c.spawn((Mesh3d(quad.clone()), MeshMaterial3d(m.clone()), Transform::default(), Visibility::Hidden, DropSprite(i), bevy::light::NotShadowCaster));
                }
            }
        });
    }
}

/// 每幀:24 格內的朝著相機、上下浮動、扁的會轉;跟著天色變暗(火把的光這裡先不算)
#[allow(clippy::type_complexity)]
pub fn place(
    clock: Res<crate::Clock>,
    look: Res<DropLook>,
    icons: Option<Res<Icons>>,
    cam: Single<&Transform, With<Me>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(&Drop, &mut Transform, &mut Visibility, Option<&Children>), Without<Me>>,
    mut sprites: Query<(&DropSprite, &mut Transform, &mut Visibility), (Without<Drop>, Without<Me>)>,
) {
    let sun_el = ((clock.tod - 0.25) * std::f32::consts::TAU).sin();
    let light = (sun_el * 1.4 + 0.5).clamp(0.22, 1.0) * clock.dim();
    let dayf = (sun_el * 1.6 + 0.5).clamp(0.0, 1.0);
    let lv = (((light * 0.85 + dayf * 0.3).min(1.0) - 0.3) / 0.1).round().clamp(0.0, 7.0);
    let bright = 0.3 + 0.1 * lv;
    // 亮度只有 8 級,有變才寫:`get_mut` 就算值一樣也會讓材質算改過
    let c = Color::srgb(bright, bright, bright);
    for h in look.mats.values() {
        if mats.get(h).is_some_and(|m| m.base_color != c)
            && let Some(mut m) = mats.get_mut(h)
        {
            m.base_color = c;
        }
    }
    let eye = cam.translation;
    let rot = cam.rotation;
    for (d, mut tf, mut vis, ch) in &mut q {
        if Vec3::new(d.p[0] - eye.x, d.p[1] + 0.15 - eye.y, d.p[2] - eye.z).length_squared() >= 576.0 {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Visible;
        let cube = icons.as_ref().and_then(|i| i.cube.get(&d.s.id).copied()).unwrap_or(false);
        let w = if cube { 0.5 } else { 0.4 };
        let cy = d.p[1] + 0.16 + ((d.t * 2.4).sin() + 1.0) * 0.045;
        let turn = (d.t * 1.6 + d.id as f32).cos();
        let sx = if cube { 1.0 } else { turn.signum() * turn.abs().max(0.2) };
        let copies = if d.s.n >= 16 { 2 } else if d.s.n > 1 { 1 } else { 0 };
        *tf = Transform { translation: Vec3::new(d.p[0], cy, d.p[2]), rotation: rot, scale: Vec3::ONE };
        for c in ch.into_iter().flatten() {
            if let Ok((s, mut st, mut sv)) = sprites.get_mut(*c) {
                let i = s.0 as f32;
                *st = Transform { translation: Vec3::new(i * w * 0.2, i * w * 0.16, -i * 0.001), rotation: Quat::IDENTITY, scale: Vec3::new(w * sx, w, 1.0) };
                *sv = if s.0 <= copies { Visibility::Inherited } else { Visibility::Hidden };
            }
        }
    }
}
