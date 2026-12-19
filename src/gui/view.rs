//! 視野角度(FOV):設定頁調,存在 saves/fov.txt(跟音量一樣,換世界也不變)。角度是垂直的,左右看多寬跟著視窗的比例。
//! 設定頁的刻度條(音量、視野角度)也在這裡拖。

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::Me;
use crate::sfx::{Sfx, VOL_MAX};
use crate::ui::Inv;

/// 沒調過的角度(Bevy 預設的 π/4)
pub const FOV0: i32 = 45;
pub const FOV_MIN: i32 = 30;
/// 再大的話,寬螢幕貼著牆時畫面的角會穿進牆裡(near 平面的角離眼睛超過身體的半寬 0.3)
pub const FOV_MAX: i32 = 100;
pub const FOV_STEP: i32 = 5;

#[derive(Resource)]
pub struct View {
    /// 度
    pub fov: i32,
    /// 存在哪個資料夾(沒有就不存:測試用)
    dir: Option<PathBuf>,
}
impl Default for View {
    fn default() -> Self {
        View { fov: FOV0, dir: None }
    }
}
impl View {
    pub fn load(dir: &Path) -> View {
        let v = crate::save::load_text(dir, "fov.txt").and_then(|t| t.trim().parse::<i32>().ok());
        View { fov: v.map_or(FOV0, snap), dir: Some(dir.into()) }
    }
    /// 設定頁的 − +:馬上換,也存起來
    pub fn set(&mut self, v: i32) {
        self.fov = snap(v);
        self.save();
    }
    fn save(&self) {
        if let Some(dir) = &self.dir {
            crate::save::text_later(dir, "fov.txt", self.fov.to_string());
        }
    }
}

/// 夾在範圍裡、對到最近的一格
fn snap(v: i32) -> i32 {
    (v.clamp(FOV_MIN, FOV_MAX) as f32 / FOV_STEP as f32).round() as i32 * FOV_STEP
}

/// 設定頁的刻度條(整條)
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Bar {
    Vol,
    Fov,
}
impl Bar {
    /// 有幾格
    pub fn n(self) -> i32 {
        match self {
            Bar::Vol => VOL_MAX + 1,
            Bar::Fov => (FOV_MAX - FOV_MIN) / FOV_STEP + 1,
        }
    }
    /// 現在在第幾格(從 0 算)
    pub fn now(self, sfx: &Sfx, view: &View) -> i32 {
        match self {
            Bar::Vol => sfx.vol_step(),
            Bar::Fov => (view.fov - FOV_MIN) / FOV_STEP,
        }
    }
}

/// n 格的刻度條上,從左邊算起的位置(0–1,超出去就算最邊邊)是第幾格:每一格一樣寬
pub fn step_at(f: f32, n: i32) -> i32 {
    ((f * n as f32).floor() as i32).clamp(0, n - 1)
}

/// 按住刻度條拖曳:按在條上開始,之後滑鼠移到條外面也跟著左右;放開才存檔
pub fn drag(
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    bars: Query<(&Bar, &ComputedNode, &UiGlobalTransform)>,
    mut view: ResMut<View>,
    mut sfx: ResMut<Sfx>,
    mut inv: ResMut<Inv>,
    mut on: Local<Option<Bar>>,
) {
    if let Some(b) = *on
        && (!inv.open || !mouse.pressed(MouseButton::Left))
    {
        *on = None;
        match b {
            Bar::Vol => sfx.save_vol(),
            Bar::Fov => view.save(),
        }
    }
    let Some(p) = window.physical_cursor_position().filter(|_| inv.open) else { return };
    if mouse.just_pressed(MouseButton::Left) {
        *on = bars.iter().find(|(_, node, tf)| node.contains_point(**tf, p)).map(|(b, ..)| *b);
    }
    let Some(b) = *on else { return };
    // 面板剛重畫的那一格還沒排好位置(寬是 0)
    let Some((_, node, tf)) = bars.iter().find(|(k, node, _)| **k == b && node.size.x > 0.0) else { return };
    let i = step_at((p.x - tf.translation.x) / node.size.x + 0.5, b.n());
    if i != b.now(&sfx, &view) {
        match b {
            Bar::Vol => {
                sfx.vol = i as f32 / VOL_MAX as f32;
                // 每換一格響一下,聽得出現在多大聲
                sfx.play(crate::sound::Snd::Click);
            }
            Bar::Fov => view.fov = FOV_MIN + i * FOV_STEP,
        }
        inv.dirty = true;
    }
}

pub fn plugin(app: &mut App) {
    app.insert_resource(View::load(Path::new("saves"))).add_systems(Update, apply.run_if(resource_changed::<View>));
}

fn apply(view: Res<View>, mut cam: Query<&mut Projection, With<Me>>) {
    for mut p in &mut cam {
        if let Projection::Perspective(p) = &mut *p {
            p.fov = (view.fov as f32).to_radians();
        }
    }
}
