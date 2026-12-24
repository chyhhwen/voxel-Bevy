//! 視野角度(FOV)、可視距離、滑鼠和手把的靈敏度:設定頁調,存在 saves/fov.txt、saves/view.txt、saves/mouse.txt、saves/pad.txt、手把按鈕的名字 saves/padname.txt、介面大小 saves/ui.txt(跟音量一樣,換世界也不變)。
//! 角度是垂直的,左右看多寬跟著視窗的比例。
//! 設定頁的刻度條也在這裡拖。

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::{Me, VIEW};
use crate::sfx::{Sfx, VOL_MAX};
use crate::ui::Inv;

/// 沒調過的角度(Bevy 預設的 π/4)
pub const FOV0: i32 = 45;
pub const FOV_MIN: i32 = 30;
/// 再大的話,寬螢幕貼著牆時畫面的角會穿進牆裡(near 平面的角離眼睛超過身體的半寬 0.3)
pub const FOV_MAX: i32 = 100;
pub const FOV_STEP: i32 = 5;
/// 可視距離(區塊半徑)可以調到多近、多遠;沒調過是 crate::VIEW。
pub const DIST_MIN: i32 = 5;
pub const DIST_MAX: i32 = 12;

/// 滑鼠、手把的靈敏度(原本速度的百分之幾)
pub const SENS_MIN: i32 = 20;
pub const SENS_MAX: i32 = 240;
pub const SENS_STEP: i32 = 20;

/// 介面大小(照視窗算出來的百分之幾)
pub const SIZE_MIN: i32 = 70;
pub const SIZE_MAX: i32 = 150;
pub const SIZE_STEP: i32 = 10;

#[derive(Resource)]
pub struct View {
    pub sens: i32,
    /// 手把的右搖桿
    pub pad: i32,
    /// 手把按鈕的名字(pad::PICK 的第幾個)
    pub pad_names: usize,
    /// 介面大小
    pub size: i32,
    /// 度
    pub fov: i32,
    /// 設定的可視距離(區塊半徑);要用的時候問 `range`
    pub dist: i32,
    /// 存在哪個資料夾(沒有就不存:測試用)
    dir: Option<PathBuf>,
}
impl Default for View {
    fn default() -> Self {
        View { sens: 100, pad: 100, pad_names: 0, size: 100, fov: FOV0, dist: VIEW, dir: None }
    }
}
impl View {
    pub fn load(dir: &Path) -> View {
        let num = |f| crate::save::load_text(dir, f).and_then(|t| t.trim().parse::<i32>().ok());
        View { sens: num("mouse.txt").map_or(100, snap_sens), pad: num("pad.txt").map_or(100, snap_sens), pad_names: num("padname.txt").map_or(0, |k| k.clamp(0, crate::pad::PICK.len() as i32 - 1) as usize), size: num("ui.txt").map_or(100, snap_size), fov: num("fov.txt").map_or(FOV0, snap), dist: num("view.txt").map_or(VIEW, |d| d.clamp(DIST_MIN, DIST_MAX)), dir: Some(dir.into()) }
    }
    /// 設定頁的 − +:馬上換,也存起來
    pub fn set(&mut self, v: i32) {
        self.fov = snap(v);
        self.save();
    }
    pub fn set_dist(&mut self, d: i32) {
        self.dist = d.clamp(DIST_MIN, DIST_MAX);
        self.save();
    }
    pub fn set_sens(&mut self, s: i32) {
        self.sens = snap_sens(s);
        self.save();
    }
    pub fn set_pad(&mut self, s: i32) {
        self.pad = snap_sens(s);
        self.save();
    }
    pub fn set_pad_names(&mut self, k: usize) {
        self.pad_names = k.min(crate::pad::PICK.len() - 1);
        self.save();
    }
    pub fn set_size(&mut self, s: i32) {
        self.size = snap_size(s);
        self.save();
    }
    /// 真的畫多遠。在朋友的世界最遠到 VIEW:區塊是房主載入、送來的,不讓客人加重房主的負擔
    pub fn range(&self, net: &crate::mp::Net) -> i32 {
        if net.guest() { self.dist.min(VIEW) } else { self.dist }
    }
    fn save(&self) {
        if let Some(dir) = &self.dir {
            crate::save::text_later(dir, "fov.txt", self.fov.to_string());
            crate::save::text_later(dir, "view.txt", self.dist.to_string());
            crate::save::text_later(dir, "mouse.txt", self.sens.to_string());
            crate::save::text_later(dir, "pad.txt", self.pad.to_string());
            crate::save::text_later(dir, "padname.txt", self.pad_names.to_string());
            crate::save::text_later(dir, "ui.txt", self.size.to_string());
        }
    }
}

/// 夾在範圍裡、對到最近的一格
fn snap(v: i32) -> i32 {
    (v.clamp(FOV_MIN, FOV_MAX) as f32 / FOV_STEP as f32).round() as i32 * FOV_STEP
}

fn snap_sens(v: i32) -> i32 {
    v.clamp(SENS_MIN, SENS_MAX) / SENS_STEP * SENS_STEP
}

fn snap_size(v: i32) -> i32 {
    v.clamp(SIZE_MIN, SIZE_MAX) / SIZE_STEP * SIZE_STEP
}

/// 設定頁的刻度條(整條)
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Bar {
    Vol,
    Sens,
    Pad,
    Size,
    Fov,
    Dist,
}
impl Bar {
    /// 有幾格
    pub fn n(self) -> i32 {
        match self {
            Bar::Vol => VOL_MAX + 1,
            Bar::Sens | Bar::Pad => (SENS_MAX - SENS_MIN) / SENS_STEP + 1,
            Bar::Size => (SIZE_MAX - SIZE_MIN) / SIZE_STEP + 1,
            Bar::Fov => (FOV_MAX - FOV_MIN) / FOV_STEP + 1,
            Bar::Dist => DIST_MAX - DIST_MIN + 1,
        }
    }
    /// 現在在第幾格(從 0 算)
    pub fn now(self, sfx: &Sfx, view: &View) -> i32 {
        match self {
            Bar::Vol => sfx.vol_step(),
            Bar::Sens => (view.sens - SENS_MIN) / SENS_STEP,
            Bar::Pad => (view.pad - SENS_MIN) / SENS_STEP,
            Bar::Size => (view.size - SIZE_MIN) / SIZE_STEP,
            Bar::Fov => (view.fov - FOV_MIN) / FOV_STEP,
            Bar::Dist => view.dist - DIST_MIN,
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
            _ => view.save(),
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
            Bar::Sens => view.sens = SENS_MIN + i * SENS_STEP,
            Bar::Pad => view.pad = SENS_MIN + i * SENS_STEP,
            Bar::Size => view.size = SIZE_MIN + i * SIZE_STEP,
            Bar::Fov => view.fov = FOV_MIN + i * FOV_STEP,
            Bar::Dist => view.dist = DIST_MIN + i,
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
