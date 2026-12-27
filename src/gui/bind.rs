//! 按鍵設定:每個動作用哪個鍵,存在 saves/keys.txt(跟音量一樣,換世界也不變)。設定頁的「設定按鍵」打開這一頁。
//! 遊戲裡問「按了沒」都用 Act(Act::Jump.down(&keys)),說明文字裡的鍵名用 Act::name(),不要直接寫 KeyCode。
//! 不能改的:Esc、Enter、Tab、1–6、滑鼠,和打字用的鍵。

use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use bevy::prelude::*;

use crate::jobs::Page;
use crate::talkui::{TalkHit, btn, text};
use crate::theme;
use crate::ui::{Hit, Inv, UiFont};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Fwd,
    Back,
    Left,
    Right,
    Jump,
    /// 走路時跑、飛的時候往下
    Run,
    /// 飛的時候加速(走路時也是跑)
    Dash,
    Fly,
    Use,
    Skill1,
    Skill2,
    Drop,
    Lamp,
    Bag,
    Job,
    Pets,
    Map,
    Creative,
    Time,
    /// 讓風帶路(wind::call)
    Wind,
}

pub const N: usize = 20;

/// 動作、存檔裡的名字、畫面上的名字、預設的鍵。順序跟 Act 一樣
pub const ACTS: [(Act, &str, &str, KeyCode); N] = [
    (Act::Fwd, "fwd", "往前", KeyCode::KeyW),
    (Act::Back, "back", "往後", KeyCode::KeyS),
    (Act::Left, "left", "往左", KeyCode::KeyA),
    (Act::Right, "right", "往右", KeyCode::KeyD),
    (Act::Jump, "jump", "跳、飛高", KeyCode::Space),
    (Act::Run, "run", "跑、飛低", KeyCode::ShiftLeft),
    (Act::Dash, "dash", "跑、飛行加速", KeyCode::ControlLeft),
    (Act::Fly, "fly", "起飛、降落", KeyCode::KeyF),
    (Act::Use, "use", "放、用、說話", KeyCode::KeyE),
    (Act::Skill1, "skill1", "技能一", KeyCode::KeyZ),
    (Act::Skill2, "skill2", "技能二", KeyCode::KeyV),
    (Act::Drop, "drop", "丟東西", KeyCode::KeyQ),
    (Act::Lamp, "lamp", "左手提燈", KeyCode::KeyX),
    (Act::Bag, "bag", "背包", KeyCode::KeyI),
    (Act::Job, "job", "職業頁", KeyCode::KeyJ),
    (Act::Pets, "pets", "寵物頁", KeyCode::KeyP),
    (Act::Map, "map", "大地圖", KeyCode::KeyM),
    (Act::Creative, "creative", "創造模式", KeyCode::KeyC),
    (Act::Time, "time", "時間快轉", KeyCode::KeyT),
    (Act::Wind, "wind", "讓風帶路", KeyCode::KeyG),
];

/// 可以拿來用的鍵和它的名字
const KEYS: [(KeyCode, &str); 84] = [
    (KeyCode::KeyA, "A"),
    (KeyCode::KeyB, "B"),
    (KeyCode::KeyC, "C"),
    (KeyCode::KeyD, "D"),
    (KeyCode::KeyE, "E"),
    (KeyCode::KeyF, "F"),
    (KeyCode::KeyG, "G"),
    (KeyCode::KeyH, "H"),
    (KeyCode::KeyI, "I"),
    (KeyCode::KeyJ, "J"),
    (KeyCode::KeyK, "K"),
    (KeyCode::KeyL, "L"),
    (KeyCode::KeyM, "M"),
    (KeyCode::KeyN, "N"),
    (KeyCode::KeyO, "O"),
    (KeyCode::KeyP, "P"),
    (KeyCode::KeyQ, "Q"),
    (KeyCode::KeyR, "R"),
    (KeyCode::KeyS, "S"),
    (KeyCode::KeyT, "T"),
    (KeyCode::KeyU, "U"),
    (KeyCode::KeyV, "V"),
    (KeyCode::KeyW, "W"),
    (KeyCode::KeyX, "X"),
    (KeyCode::KeyY, "Y"),
    (KeyCode::KeyZ, "Z"),
    (KeyCode::Digit7, "7"),
    (KeyCode::Digit8, "8"),
    (KeyCode::Digit9, "9"),
    (KeyCode::Digit0, "0"),
    (KeyCode::Space, "空白鍵"),
    (KeyCode::ShiftLeft, "Shift"),
    (KeyCode::ControlLeft, "Ctrl"),
    (KeyCode::AltLeft, "Alt"),
    (KeyCode::CapsLock, "Caps"),
    (KeyCode::Backspace, "Backspace"),
    (KeyCode::Backquote, "`"),
    (KeyCode::Minus, "-"),
    (KeyCode::Equal, "="),
    (KeyCode::BracketLeft, "["),
    (KeyCode::BracketRight, "]"),
    (KeyCode::Backslash, "\\"),
    (KeyCode::Semicolon, ";"),
    (KeyCode::Quote, "'"),
    (KeyCode::Comma, ","),
    (KeyCode::Period, "."),
    (KeyCode::Slash, "/"),
    (KeyCode::ArrowUp, "↑"),
    (KeyCode::ArrowDown, "↓"),
    (KeyCode::ArrowLeft, "←"),
    (KeyCode::ArrowRight, "→"),
    (KeyCode::Insert, "Insert"),
    (KeyCode::Delete, "Delete"),
    (KeyCode::Home, "Home"),
    (KeyCode::End, "End"),
    (KeyCode::PageUp, "PgUp"),
    (KeyCode::PageDown, "PgDn"),
    (KeyCode::Numpad0, "Num0"),
    (KeyCode::Numpad1, "Num1"),
    (KeyCode::Numpad2, "Num2"),
    (KeyCode::Numpad3, "Num3"),
    (KeyCode::Numpad4, "Num4"),
    (KeyCode::Numpad5, "Num5"),
    (KeyCode::Numpad6, "Num6"),
    (KeyCode::Numpad7, "Num7"),
    (KeyCode::Numpad8, "Num8"),
    (KeyCode::Numpad9, "Num9"),
    (KeyCode::NumpadAdd, "Num+"),
    (KeyCode::NumpadSubtract, "Num-"),
    (KeyCode::NumpadMultiply, "Num*"),
    (KeyCode::NumpadDivide, "Num/"),
    (KeyCode::NumpadDecimal, "Num."),
    (KeyCode::F1, "F1"),
    (KeyCode::F2, "F2"),
    (KeyCode::F3, "F3"),
    (KeyCode::F4, "F4"),
    (KeyCode::F5, "F5"),
    (KeyCode::F6, "F6"),
    (KeyCode::F7, "F7"),
    (KeyCode::F8, "F8"),
    (KeyCode::F9, "F9"),
    (KeyCode::F10, "F10"),
    (KeyCode::F11, "F11"),
    (KeyCode::F12, "F12"),
];

/// 左右兩顆算同一顆(都記成左邊的)
fn same(k: KeyCode) -> KeyCode {
    match k {
        KeyCode::ShiftRight => KeyCode::ShiftLeft,
        KeyCode::ControlRight => KeyCode::ControlLeft,
        KeyCode::AltRight => KeyCode::AltLeft,
        k => k,
    }
}
fn twin(k: KeyCode) -> KeyCode {
    match k {
        KeyCode::ShiftLeft => KeyCode::ShiftRight,
        KeyCode::ControlLeft => KeyCode::ControlRight,
        KeyCode::AltLeft => KeyCode::AltRight,
        k => k,
    }
}

/// 鍵的名字;不能用的鍵是 None
pub fn key_name(k: KeyCode) -> Option<&'static str> {
    KEYS.iter().find(|x| x.0 == k).map(|x| x.1)
}

/// 每個動作現在用哪個鍵。兩個動作不會用同一個鍵
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Binds([KeyCode; N]);

impl Binds {
    pub const DEFAULT: Binds = {
        let mut b = [KeyCode::KeyW; N];
        let mut i = 0;
        while i < N {
            b[i] = ACTS[i].3;
            i += 1;
        }
        Binds(b)
    };
    pub fn key(&self, a: Act) -> KeyCode {
        self.0[a as usize]
    }
    /// 換鍵。那個鍵本來是別的動作在用,就兩個對調,回傳被換掉的動作。不能用的鍵回傳 Err
    pub fn set(&mut self, a: Act, k: KeyCode) -> Result<Option<Act>, ()> {
        let k = same(k);
        key_name(k).ok_or(())?;
        let old = self.key(a);
        let other = ACTS.iter().map(|x| x.0).find(|&b| b != a && self.key(b) == k);
        if let Some(b) = other {
            self.0[b as usize] = old;
        }
        self.0[a as usize] = k;
        Ok(other)
    }
    /// 一行一個:「jump Space」
    pub fn to_text(self) -> String {
        ACTS.iter().map(|x| format!("{} {:?}\n", x.1, self.key(x.0))).collect()
    }
    /// 看不懂的行不管,沒寫到的用預設
    pub fn from_text(t: &str) -> Binds {
        let mut b = Binds::DEFAULT;
        for l in t.lines() {
            let Some((n, k)) = l.trim().split_once(' ') else { continue };
            let act = ACTS.iter().find(|x| x.1 == n);
            let key = KEYS.iter().find(|x| format!("{:?}", x.0) == k.trim());
            if let (Some(a), Some(k)) = (act, key) {
                let _ = b.set(a.0, k.0);
            }
        }
        b
    }
}

/// 現在的設定。物品說明、提示這些不是系統的地方也要寫鍵名,所以放全域,不是資源
static NOW: RwLock<Binds> = RwLock::new(Binds::DEFAULT);
/// 存在哪個資料夾(沒有就不存:測試用)
static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn now() -> Binds {
    *NOW.read().unwrap_or_else(|e| e.into_inner())
}
fn put(b: Binds) {
    *NOW.write().unwrap_or_else(|e| e.into_inner()) = b;
    if let Some(dir) = DIR.get() {
        crate::save::text_later(dir, "keys.txt", b.to_text());
    }
}

impl Act {
    /// 按著
    pub fn down(self, keys: &ButtonInput<KeyCode>) -> bool {
        let k = now().key(self);
        keys.pressed(k) || keys.pressed(twin(k))
    }
    /// 這一格才按下
    pub fn hit(self, keys: &ButtonInput<KeyCode>) -> bool {
        let k = now().key(self);
        keys.just_pressed(k) || keys.just_pressed(twin(k))
    }
    /// 現在的鍵叫什麼(在用手把就是手把的按鈕)
    pub fn name(self) -> &'static str {
        crate::pad::name(self).filter(|_| crate::pad::on()).unwrap_or(self.key())
    }
    /// 鍵盤上的鍵叫什麼
    pub fn key(self) -> &'static str {
        key_name(now().key(self)).unwrap_or("?")
    }
}

/// 走路的四個鍵:「WASD」,鍵名不是一個字的中間空開
pub fn walk_names() -> String {
    if crate::pad::on() {
        return "左搖桿".into();
    }
    let v = [Act::Fwd, Act::Left, Act::Back, Act::Right].map(Act::name);
    v.join(if v.iter().all(|s| s.chars().count() == 1) { "" } else { " " })
}

pub fn plugin(_: &mut App) {
    let dir = Path::new("saves");
    if let Some(t) = crate::save::load_text(dir, "keys.txt") {
        put(Binds::from_text(&t));
    }
    let _ = DIR.set(dir.into());
}

/// 設定按鍵頁:點了一個動作,等玩家按新的鍵。這一下不給別的系統(不然 Esc 會連面板一起關)
pub fn capture(mut keys: ResMut<ButtonInput<KeyCode>>, mut inv: ResMut<Inv>) {
    if !inv.open || inv.page != Page::Keys {
        if inv.key_wait.is_some() || !inv.key_msg.is_empty() {
            inv.key_wait = None;
            inv.key_msg.clear();
        }
        return;
    }
    let Some(a) = inv.key_wait else { return };
    let Some(&k) = keys.get_just_pressed().next() else { return };
    // 只清掉「剛按下」:按著不放時系統會一直重送,不能當成又按了一次
    keys.clear();
    inv.dirty = true;
    if k == KeyCode::Escape {
        inv.key_wait = None;
        inv.key_msg.clear();
        return;
    }
    let mut b = now();
    match b.set(a, k) {
        Ok(other) => {
            put(b);
            inv.key_wait = None;
            inv.key_msg = match other {
                Some(o) => format!("「{}」改成 {},「{}」換成 {}", label(a), a.key(), label(o), o.key()),
                None => format!("「{}」改成 {}", label(a), a.key()),
            };
        }
        Err(()) => inv.key_msg = "這個鍵不能用,換一個(Esc 取消)".into(),
    }
}

fn label(a: Act) -> &'static str {
    ACTS[a as usize].2
}

pub fn reset(inv: &mut Inv) {
    put(Binds::DEFAULT);
    inv.key_wait = None;
    inv.key_msg = "全部換回預設的按鍵".into();
}

pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, font: &UiFont) {
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(12), width: px(640), ..default() }).with_children(|c| {
        let msg = match inv.key_wait {
            _ if !inv.key_msg.is_empty() => inv.key_msg.clone(),
            Some(a) => format!("按一個鍵給「{}」(Esc 取消)", label(a)),
            None => "點一個動作,再按想用的鍵".into(),
        };
        text(c, font, msg, 16.0, theme::GOLD);
        c.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(2, 1.0), column_gap: px(12), row_gap: px(5), ..default() }).with_children(|g| {
            for (a, _, n, _) in ACTS {
                let on = inv.key_wait == Some(a);
                g.spawn((
                    Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        height: px(34),
                        padding: UiRect::axes(px(12), px(0)),
                        border_radius: BorderRadius::all(px(6)),
                        ..default()
                    },
                    BackgroundColor(if on { theme::ACCENT } else { theme::BTN }),
                    Hit::Talk(TalkHit::Key(a)),
                ))
                .with_children(|r| {
                    text(r, font, n, 16.0, theme::INK);
                    text(r, font, if on { "按一個鍵…" } else { a.key() }, 16.0, theme::INK);
                });
            }
        });
        text(c, font, "左鍵 挖、打   右鍵 放、用、說話   1–6 或滾輪 換東西   Enter 聊天\n背包:拖曳搬東西,右鍵拖曳搬一半,拖到外面是丟掉", 15.0, theme::DIM);
        if crate::pad::here() {
            text(c, font, crate::pad::help(), 15.0, theme::INK);
        }
        c.spawn(Node { column_gap: px(12), ..default() }).with_children(|r| {
            btn(r, font, "回到設定", TalkHit::Menu, false);
            btn(r, font, "全部換回預設", TalkHit::KeysReset, false);
        });
    });
}
