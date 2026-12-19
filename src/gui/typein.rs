//! 打字:聊天、自己的名字、寵物的名字都用這一份。
//! 收輸入法打好的字(中文、emoji 面板)、一般按鍵、Ctrl+V 貼上;組到一半的字(注音)放在 Inv.pre,由輸入框自己畫:
//! winit 會叫系統別畫,不畫的話打注音時什麼都看不到。

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::window::{Ime, PrimaryWindow};
use unicode_segmentation::UnicodeSegmentation;

use crate::netui::ChatHud;

#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    Text(String),
    Back,
}

/// 這一格打了什麼
#[derive(Default, Debug)]
pub struct Typed {
    pub ops: Vec<Op>,
    /// Enter 存(true)、Esc 取消(false)
    pub done: Option<bool>,
    /// 組到一半的字變了
    pub pre: bool,
}
impl Typed {
    /// 畫面上的字要重畫
    pub fn changed(&self) -> bool {
        self.pre || !self.ops.is_empty() || self.done.is_some()
    }
    /// 照順序改到字串上;最多 cap 個字元(名字、聊天送出時也照這個算)。一個 emoji 可能好幾個字元,放不下就整個不放
    pub fn apply(&self, s: &mut String, cap: usize) {
        for op in &self.ops {
            match op {
                Op::Back => {
                    if let Some((i, _)) = s.grapheme_indices(true).next_back() {
                        s.truncate(i);
                    }
                }
                Op::Text(t) => {
                    let mut n = s.chars().count();
                    for g in t.graphemes(true).filter(|g| !g.chars().any(char::is_control)) {
                        n += g.chars().count();
                        if n > cap {
                            break;
                        }
                        s.push_str(g);
                    }
                }
            }
        }
    }
}

/// 按著的 Ctrl(左、右)和右 Alt:AltGr 在 Windows 上是 Ctrl + Alt,那是在打字不是快捷鍵
#[derive(Default)]
pub struct Mods([bool; 3]);
impl Mods {
    fn note(&mut self, k: &KeyboardInput) {
        let i = match k.key_code {
            KeyCode::ControlLeft => 0,
            KeyCode::ControlRight => 1,
            KeyCode::AltRight => 2,
            _ => return,
        };
        self.0[i] = k.state.is_pressed();
    }
    fn ctrl(&self) -> bool {
        (self.0[0] || self.0[1]) && !self.0[2]
    }
}

#[derive(SystemParam)]
pub struct TypeIn<'w, 's> {
    keys: MessageReader<'w, 's, KeyboardInput>,
    ime: MessageReader<'w, 's, Ime>,
    mods: Local<'s, Mods>,
}
impl TypeIn<'_, '_> {
    /// 沒在打字:這一格的不要了(Ctrl 還是要記著)
    pub fn clear(&mut self) {
        for k in self.keys.read() {
            self.mods.note(k);
        }
        self.ime.clear();
    }
    /// 讀這一格打的;pre = 組到一半的字(Inv.pre),paste = 讀剪貼簿
    pub fn read(&mut self, pre: &mut String, mut paste: impl FnMut() -> Option<String>) -> Typed {
        let mut out = Typed::default();
        for e in self.ime.read() {
            let now = match e {
                Ime::Preedit { value, .. } => value.as_str(),
                Ime::Commit { value, .. } => {
                    out.ops.push(Op::Text(value.clone()));
                    ""
                }
                Ime::Disabled { .. } => "",
                Ime::Enabled { .. } => continue,
            };
            if pre != now {
                now.clone_into(pre);
                out.pre = true;
            }
        }
        for k in self.keys.read() {
            self.mods.note(k);
            if !k.state.is_pressed() || out.done.is_some() {
                continue;
            }
            match &k.logical_key {
                Key::Enter => out.done = Some(true),
                Key::Escape => out.done = Some(false),
                Key::Backspace => out.ops.push(Op::Back),
                _ if self.mods.ctrl() => {
                    if k.key_code == KeyCode::KeyV
                        && !k.repeat
                        && let Some(t) = paste()
                    {
                        // 好幾行的接成一行
                        let t: Vec<&str> = t.split(char::is_control).filter(|l| !l.is_empty()).collect();
                        out.ops.push(Op::Text(t.join(" ")));
                    }
                }
                _ => {
                    if let Some(t) = &k.text {
                        out.ops.push(Op::Text(t.to_string()));
                    }
                }
            }
        }
        out
    }
}

/// 輸入框裡看到的:打好的字、[組到一半的字]、游標
pub fn shown(s: &str, pre: &str) -> String {
    if pre.is_empty() { format!("{s}▏") } else { format!("{s}[{pre}]▏") }
}

/// 正在打字的那一格(名字):選字框放在它下面
#[derive(Component)]
pub struct TypeSpot;

/// 告訴輸入法選字框要放哪裡(不說的話在視窗左上角)
#[allow(clippy::type_complexity)]
pub fn ime_spot(mut window: Single<&mut Window, With<PrimaryWindow>>, spots: Query<(&ComputedNode, &UiGlobalTransform, Has<TypeSpot>), Or<(With<TypeSpot>, With<ChatHud>)>>) {
    if !window.ime_enabled {
        return;
    }
    // 在打名字就是那一格,不然就是左下角的聊天
    let Some((node, tf, _)) = spots.iter().filter(|s| s.0.size.x > 0.0).max_by_key(|s| s.2) else { return };
    let p = (tf.translation + node.size * Vec2::new(-0.5, 0.5)) / window.scale_factor();
    if window.ime_position.distance(p) > 0.5 {
        window.ime_position = p;
    }
}
