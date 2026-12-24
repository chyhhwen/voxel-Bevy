//! 畫面上的東西:快捷欄、背包面板(格子、說明、合成)、箱子面板、拖曳、提示和通知、手上拿的東西。
//! 照網頁版的 drawBar / drawInv / drawItemInfo / drawCraft / drawChest / bag drag / toast / showHint。
//!
//! 面板的內容有變(`Inv::dirty`)就整個重畫:一百多個節點,重畫一次很便宜,比一格一格同步簡單。
//! 滑鼠指到哪一格由這裡自己算(節點的位置和大小),不用 Bevy 的點選事件。

use std::collections::HashMap;

use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::ui::{CalculatedClip, ComputedNode, UiGlobalTransform};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::bind::Act;
use crate::items::{self, Area, Bag, CHEST_SLOTS, HOT, Id, RECIPES, Slot};
use crate::jobs::{self, JobHit, Page};
use crate::petui::Named;
use crate::sound::Snd;
use crate::treasure::{self, Beat, Look, Reveal};
use crate::{Game, Me, gear, theme};

/// 每個物品的小圖(貼圖)
#[derive(Resource, Default)]
pub struct Icons {
    pub img: HashMap<Id, Handle<Image>>,
    /// 同一批小圖的像素(手上的東西照這個做成一片,gesture.rs)
    pub px: HashMap<Id, crate::icons::Icon>,
    /// 圓形按鈕上的小圖(theme::glyph)
    pub glyph: Vec<Handle<Image>>,
    /// 每招技能的小圖(skills.rs)
    pub skill: Vec<Handle<Image>>,
}

#[derive(Resource, Clone)]
pub struct UiFont(pub Handle<Font>);

impl UiFont {
    pub fn tf(&self, px: f32) -> TextFont {
        TextFont { font: self.0.clone().into(), font_size: FontSize::Px(px), ..default() }
    }
}

/// 背包和面板的狀態
#[derive(Resource)]
pub struct Inv {
    pub bag: Bag,
    /// 手上拿的是快捷欄第幾格
    pub sel: usize,
    pub open: bool,
    /// 打開的箱子在哪一格
    pub chest: Option<[i32; 3]>,
    /// 這個寶箱第一次有人打開:正在一件一件看(treasure.rs)
    pub reveal: Option<Reveal>,
    /// 上次「全部放進箱子」是哪個箱子、背包每格原本放什麼:「全部拿出來」照這個放回去(不存檔)
    home: Option<([i32; 3], [Slot; items::BAG])>,
    /// 垃圾桶裡最後丟的一樣:點一下拿回來,再丟別的就真的不見了(不存檔)
    pub trash: Slot,
    /// 說明欄在講背包第幾格
    pub info: Option<usize>,
    press: Option<Press>,
    /// 面板要重畫
    pub dirty: bool,
    hint: String,
    hint_t: f32,
    /// 現在那行字是一直指路的那種(guide),別的提示可以蓋過去
    guiding: bool,
    pub(crate) toasts: Vec<(String, f32)>,
    /// 換手上的東西時,快捷欄上面顯示名字和用途
    held_t: f32,
    held_id: Id,
    pick: (Id, u32, f32),
    /// 揮手的動畫(秒)
    pub swing: f32,
    /// 釣魚的線在外面(fish.rs 每幀設)
    pub line: bool,
    clock: f32,
    pub craft_scroll: f32,
    pub scroll2: f32,
    /// 點了穿在身上的哪一格(說明欄改講它)
    pub eq_sel: Option<usize>,
    /// 創造模式:開著沒、自己的快捷欄、目錄上指著的物品、挖方塊的間隔
    pub creative: bool,
    /// Esc 選單開著、一個人玩:遊戲暫停中
    pub paused: bool,
    /// 畫面有多亮(theme::bright 算的):越亮面板越灰
    pub bright: f32,
    /// 點了背包第幾格:旁邊彈出小選單(穿上、拿在手上、丟出…)
    pub menu: Option<usize>,
    pub cinv: [Id; 6],
    /// 創造模式左手的燈籠(生存的在 gear::Worn,不動它)
    pub cleft: Id,
    pub info_id: Id,
    pub ccd: f32,
    /// 品種圖上點選的作物
    pub tree_sel: Option<usize>,
    /// 面板顯示背包還是職業頁
    pub page: Page,
    /// 重選派系:第一次按的時間(4 秒內再按一次才算)
    pub confirm_at: f32,
    /// 正在改名字(哪隻寵物、哪支旗子,打到一半的字)
    pub rename: Option<(Named, String)>,
    /// 輸入法組到一半的字(注音),還不算打進去(typein)
    pub pre: String,
    /// 設定按鍵頁:正在等哪個動作的新按鍵、上面那行字(空的就寫說明)
    pub key_wait: Option<Act>,
    pub key_msg: String,
    /// 寵物頁:放生按了第一下(哪隻、什麼時候;3 秒內再按一次才算)
    pub free_arm: (u32, f32),
    /// 這一格發生、成就和任務要算的事(遊戲每格拿走)
    pub notes: Vec<crate::prog::Ev>,
    /// 背包左邊的角色圖(wings::portrait 畫)
    pub portrait: Handle<Image>,
}

pub struct Press {
    area: Area,
    k: usize,
    at: Vec2,
    moved: bool,
    /// 右鍵:只搬一半
    half: bool,
    /// 按下去之前這格的選單是開著的(放開時不再打開)
    pub had_menu: bool,
}

impl Inv {
    /// 正在跟哪個住戶說話(folk.rs 的編號)
    pub fn dweller(&self) -> Option<usize> {
        match self.page {
            Page::Talk(i) if self.open && self.chest.is_none() => i.checked_sub(crate::folk::DWELL0),
            _ => None,
        }
    }

    pub fn new(bag: Bag, sel: usize) -> Self {
        Inv {
            bag,
            sel: sel.min(HOT - 1),
            open: false,
            chest: None,
            reveal: None,
            home: None,
            trash: Slot::EMPTY,
            info: None,
            press: None,
            dirty: true,
            hint: String::new(),
            hint_t: 0.0,
            guiding: false,
            toasts: Vec::new(),
            held_t: 0.0,
            held_id: 0,
            pick: (0, 0, -9.0),
            swing: 0.0,
            line: false,
            clock: 0.0,
            craft_scroll: 0.0,
            scroll2: 0.0,
            eq_sel: None,
            paused: false,
            bright: 0.0,
            menu: None,
            creative: false,
            cinv: crate::creative::CINV0,
            cleft: 0,
            info_id: 0,
            ccd: 0.0,
            tree_sel: None,
            page: Page::Bag,
            confirm_at: -9.0,
            rename: None,
            pre: String::new(),
            key_wait: None,
            key_msg: String::new(),
            free_arm: (0, -9.0),
            notes: Vec::new(),
            portrait: Handle::default(),
        }
    }
    #[cfg(test)]
    pub fn tick_clock(&mut self, dt: f32) {
        self.clock += dt;
    }
    pub fn clock_now(&self) -> f32 {
        self.clock
    }
    pub fn held(&self) -> Id {
        if self.creative { self.cinv[self.sel] } else { self.bag.s[self.sel].id }
    }
    /// 左手的燈籠(沒有 0)
    pub fn left(&self, worn: &gear::Worn) -> Id {
        if self.creative { self.cleft } else { worn.s[gear::LEFT].id }
    }
    /// 手上的格子(創造模式:無限的一組)
    pub fn held_slot(&self) -> Slot {
        if self.creative {
            let id = self.cinv[self.sel];
            if id == 0 { Slot::default() } else { Slot::new(id, items::max_stack(id)) }
        } else {
            self.bag.s[self.sel]
        }
    }
    /// 準心下面的一行字,t 秒後消失
    pub fn show_hint(&mut self, s: impl Into<String>, t: f32) {
        self.hint = s.into();
        self.hint_t = t;
        self.guiding = false;
    }
    /// 一直顯示的指路(每一幀都要叫):有別的提示時先讓它
    pub fn guide(&mut self, s: String) {
        if self.guiding || self.hint_t <= 0.0 {
            (self.hint, self.hint_t, self.guiding) = (s, 0.2, true);
        }
    }
    /// 畫面上方的通知(最多四則)
    pub fn toast(&mut self, s: impl Into<String>) {
        self.toast_for(s, 2.8);
    }
    /// 留幾秒的通知(要讀一下的)
    pub fn toast_for(&mut self, s: impl Into<String>, secs: f32) {
        self.toasts.push((s.into(), secs));
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }
    /// 「撿到 …」:連續撿同樣的東西會加起來
    pub fn picked(&mut self, id: Id, n: u16) {
        if self.pick.0 != id || self.clock - self.pick.2 > 1.5 {
            self.pick = (id, 0, self.clock);
        }
        self.pick.1 += n as u32;
        self.pick.2 = self.clock;
        let s = format!("撿到 {} ×{}", items::name(id), self.pick.1);
        self.show_hint(s, 1.2);
    }
    /// 手上的東西用掉一個
    pub fn take_held(&mut self) {
        if self.creative {
            return; // 創造模式:用不完
        }
        self.bag.take_from(self.sel, 1);
        self.dirty = true;
    }
    /// 手上的東西換成另一個(水桶裝水、倒水)
    pub fn swap_held(&mut self, id: Id) {
        if self.creative {
            return;
        }
        self.bag.s[self.sel] = Slot::new(id, 1);
        self.dirty = true;
    }
    /// 放進背包,放不下的回傳給呼叫的人丟在腳邊(並提示)
    pub fn give(&mut self, id: Id, n: u16, g: u32) -> u16 {
        let left = self.bag.give(id, n, g);
        if left > 0 {
            let s = format!("背包滿了:{} ×{} 掉在腳邊", items::name(id), left);
            self.show_hint(s, 1.8);
        }
        self.dirty = true;
        left
    }
    pub fn select(&mut self, i: usize) {
        self.sel = i.min(HOT - 1);
        self.dirty = true;
    }
}

// ---- 節點上的標記 ----

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Slot(Area, usize),
    Craft(usize),
    Btn(Btn),
    /// 面板本身(放在這上面不算丟出去)
    Panel,
    CraftList,
    /// 職業頁、選職業、選派系上的東西
    Job(JobHit),
    /// 料理頁、品種圖
    Farm(crate::farmui::FarmHit),
    /// 寵物頁
    Pet(crate::petui::PetHit),
    /// 大地圖下面那排
    Map(crate::atlas::MapHit),
    /// 市集
    Shop(crate::market::ShopHit),
    /// 穿在身上的第幾格
    Eq(usize),
    /// 垃圾桶
    Trash,
    /// 創造模式:快捷欄第幾格(true)或目錄裡的物品(false)
    Cat(bool, Id),
    /// 村民對話、成就、設定
    Talk(crate::talkui::TalkHit),
    /// 連線頁
    Net(crate::netui::NetHit),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Btn {
    Hold,
    Toss1,
    TossAll,
    Split,
    TakeAll,
    PutAll,
    /// 箱子裡有的,背包裡一樣的都收進去
    Stash,
    /// 整理背包(快捷欄不動)、整理箱子
    Tidy(Area),
    Close,
    Equip,
    Unequip,
    /// 燈籠拿到左手
    Left,
}

#[derive(Component)]
pub struct HotSlot(usize);
#[derive(Component)]
pub struct HotIcon(usize);
#[derive(Component)]
pub struct HotCount(usize);
#[derive(Component)]
pub struct PanelRoot;
#[derive(Component)]
pub struct CraftScroll;
/// 第二個可以捲的列表(市集的賣出)
#[derive(Component)]
pub struct Scroll2;
#[derive(Component)]
pub struct Ghost;
#[derive(Component)]
pub struct HintText;
#[derive(Component)]
pub struct HeldText;
#[derive(Component)]
pub struct ToastText;
/// 上方通知那一排(ToastText 的外框)
#[derive(Component)]
pub struct ToastRow;
#[derive(Component)]
pub struct Hand;
#[derive(Component)]
pub struct LeftHand;
/// 面板旁邊那排圓形按鈕(滑鼠在上面滾輪換頁)
#[derive(Component)]
pub struct TabCol;

pub const SLOT_BG: Color = Color::srgba(0.0, 0.0, 0.0, 0.45);
const SLOT_EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.18);
pub const DIM: Color = Color::srgba(1.0, 1.0, 1.0, 0.6);

/// 準心周圍、快捷欄、面板、拖曳中的小圖。setup 時呼叫一次。
/// 生命條(在魔力條左邊):外框、裡面的紅色(照比例)、上面的數字
#[derive(Component, Clone, Copy, PartialEq)]
pub enum HpBar {
    /// 整條(創造模式藏起來)
    Box,
    Fill,
    Text,
}
pub const HP_BG: Color = Color::srgba(0.2, 0.04, 0.08, 0.75);
pub const HP_RED: Color = Color::srgb(0.886, 0.271, 0.361);

/// 準心周圍、快捷欄、面板、拖曳中的小圖。setup 時呼叫一次。
pub fn spawn(commands: &mut Commands, font: &UiFont) {
    // 準心下面的提示
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            top: percent(54),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|p| {
            p.spawn((Text::new(""), font.tf(16.0), TextShadow::default(), HintText));
        });
    // 上方的通知(打 Boss 時 bossbar 會把它往下挪)
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: px(14),
                justify_content: JustifyContent::Center,
                ..default()
            },
            ToastRow,
        ))
        .with_children(|p| {
            p.spawn((Text::new(""), font.tf(17.0), TextShadow::default(), TextLayout::justify(Justify::Center), ToastText));
        });
    // 快捷欄和它上面那行字
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: px(12),
            width: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(6),
            ..default()
        })
        .with_children(|p| {
            p.spawn((Text::new(""), font.tf(15.0), TextShadow::default(), TextLayout::justify(Justify::Center), HeldText));
            // 生命條,右邊是等級、魔力、經驗(選了職業才有)
            jobs::spawn_bar(p, font);
            p.spawn(Node { column_gap: px(4), ..default() }).with_children(|row| {
                for i in 0..HOT {
                    row.spawn((
                        Node {
                            width: px(52),
                            height: px(52),
                            border: UiRect::all(px(2)),
                            border_radius: BorderRadius::all(px(6)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(SLOT_BG),
                        BorderColor::all(SLOT_EDGE),
                        HotSlot(i),
                    ))
                    .with_children(|s| {
                        s.spawn((ImageNode::default(), Node { width: px(36), height: px(36), ..default() }, HotIcon(i)));
                        s.spawn((
                            Text::new(format!("{}", i + 1)),
                            font.tf(11.0),
                            TextColor(DIM),
                            Node { position_type: PositionType::Absolute, left: px(3), top: px(1), ..default() },
                        ));
                        s.spawn((
                            Text::new(""),
                            font.tf(13.0),
                            TextShadow::default(),
                            Node { position_type: PositionType::Absolute, right: px(3), bottom: px(0), ..default() },
                            HotCount(i),
                        ));
                    });
                }
                jobs::spawn_skills(row, font);
            });
        });
    // 右下角:手上拿的東西
    commands.spawn((
        ImageNode::default(),
        Node { position_type: PositionType::Absolute, right: px(40), bottom: px(-10), width: px(150), height: px(150), ..default() },
        UiTransform::IDENTITY,
        Visibility::Hidden,
        Hand,
    ));
    // 左下角:左手提的燈籠(比右手小一點,不蓋到聊天)
    commands.spawn((
        ImageNode::default(),
        Node { position_type: PositionType::Absolute, left: px(40), bottom: px(-24), width: px(120), height: px(120), ..default() },
        UiTransform::IDENTITY,
        Visibility::Hidden,
        LeftHand,
    ));
    // 面板(打開時才顯示,內容由 draw_panel 重畫)
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::FlexStart,
            padding: UiRect::top(px(6)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
        GlobalZIndex(10),
        PanelRoot,
    ));
    // 拖曳中的小圖
    commands.spawn((
        ImageNode::default(),
        Node { position_type: PositionType::Absolute, width: px(40), height: px(40), ..default() },
        GlobalZIndex(20),
        Visibility::Hidden,
        Ghost,
    ));
}

pub fn icon(icons: &Icons, id: Id) -> ImageNode {
    match icons.img.get(&id) {
        Some(h) => ImageNode::new(h.clone()),
        None => ImageNode { color: Color::NONE, ..default() },
    }
}

/// 一格:小圖、數量(面板裡的,白底灰框;快捷欄那排金框,手上的金色粗框,點開的藍框)
fn slot_node<'a>(p: &'a mut ChildSpawnerCommands, icons: &Icons, font: &UiFont, s: Slot, hit: Hit, gold: bool, on: bool, pick: bool, src: bool) -> EntityCommands<'a> {
    let edge = if on {
        theme::ACCENT
    } else if pick {
        theme::BLUE
    } else if gold {
        Color::srgba(0.85, 0.6, 0.12, 0.55)
    } else {
        theme::EDGE
    };
    let mut e = p.spawn((slot_box(), BackgroundColor(if on { Color::srgba(1.0, 0.85, 0.45, 0.25) } else { theme::WELL }), BorderColor::all(edge), hit));
    e.with_children(|c| {
        if !s.is_empty() {
            let mut im = icon(icons, s.id);
            if src {
                im.color = Color::srgba(1.0, 1.0, 1.0, 0.35);
            }
            c.spawn((im, Node { width: px(32), height: px(32), ..default() }));
            if s.n > 1 {
                c.spawn((
                    Text::new(format!("{}", s.n)),
                    font.tf(12.0),
                    TextColor(theme::INK),
                    TextShadow { offset: Vec2::new(1.0, 1.0), color: Color::srgba(1.0, 1.0, 1.0, 0.9) },
                    Node { position_type: PositionType::Absolute, right: px(3), bottom: px(0), ..default() },
                ));
            }
        }
    });
    e
}
fn slot_box() -> Node {
    Node {
        width: px(46),
        height: px(46),
        border: UiRect::all(px(2)),
        border_radius: BorderRadius::all(px(6)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// 垃圾桶和「整理背包」,背包底下那一排的右邊
fn bag_tools(p: &mut ChildSpawnerCommands, inv: &Inv, icons: &Icons, font: &UiFont) {
    p.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|r| {
        let mut e = slot_node(r, icons, font, inv.trash, Hit::Trash, false, false, false, true);
        if inv.trash.is_empty() {
            // 空的:畫一個桶子(把手、蓋子、桶身)
            e.insert(Node { flex_direction: FlexDirection::Column, row_gap: px(2), ..slot_box() }).with_children(|c| {
                c.spawn((Node { width: px(8), height: px(3), ..default() }, BackgroundColor(theme::DIM)));
                c.spawn((Node { width: px(22), height: px(3), ..default() }, BackgroundColor(theme::DIM)));
                c.spawn((Node { width: px(16), height: px(18), border_radius: BorderRadius::bottom(px(3)), ..default() }, BackgroundColor(theme::DIM)));
            });
        }
        button(r, font, "整理背包", Btn::Tidy(Area::Bag), true);
    });
}

/// 寶箱第 k 格:還沒打開的是木頭色的問號,正在開的那格框的顏色一級一級往上跳;打開的照稀有度框起來
fn hoard_node(p: &mut ChildSpawnerCommands, icons: &Icons, font: &UiFont, r: &Reveal, s: &[Slot], k: usize, src: bool) {
    match r.look(k, s) {
        Look::Open(n) => {
            let mut e = slot_node(p, icons, font, s[k], Hit::Slot(Area::Chest, k), false, false, false, src);
            if n > 0 {
                e.insert(BorderColor::all(rank_color(n)));
            }
        }
        Look::Shut(now) => {
            let edge = now.map_or(Color::srgb(0.36, 0.26, 0.17), |n| theme::vivid(n));
            p.spawn((slot_box(), BackgroundColor(Color::srgb(0.47, 0.34, 0.22)), BorderColor::all(edge), Hit::Slot(Area::Chest, k))).with_children(|c| {
                c.spawn((Text::new("?"), font.tf(20.0), TextColor(if now.is_some() { theme::vivid(now.unwrap_or(0)) } else { Color::srgba(1.0, 0.93, 0.8, 0.55) })));
            });
        }
    }
}
fn rank_color(n: usize) -> Color {
    theme::rarity(n as u32 * gear::G24)
}

fn button(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, b: Btn, on: bool) {
    theme::button(p, font, label, Hit::Btn(b), on);
}

fn heading(p: &mut ChildSpawnerCommands, font: &UiFont, s: &str) {
    theme::heading(p, font, s);
}

fn grid(p: &mut ChildSpawnerCommands, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn(Node {
        display: Display::Grid,
        grid_template_columns: RepeatedGridTrack::px(6, 46.0),
        column_gap: px(4),
        row_gap: px(4),
        ..default()
    })
    .with_children(f);
}

/// 人物框裡 9 格的位置(左上角)和細線連到身上哪裡:頭、身體、職業道具、腳在左邊,背(翅膀)、武器、兩個戒指、左手的燈籠在右邊
const EQ_AT: [(f32, f32, f32, f32); 9] = [
    (0.0, 10.0, 160.0, 84.0),
    (0.0, 72.0, 158.0, 132.0),
    (0.0, 196.0, 163.0, 220.0),
    (314.0, 50.0, 212.0, 146.0),
    (314.0, 100.0, 214.0, 156.0),
    (314.0, 150.0, 216.0, 166.0),
    (314.0, 0.0, 215.0, 108.0),
    (0.0, 134.0, 148.0, 162.0),
    (314.0, 200.0, 218.0, 192.0),
];
const FIG_W: f32 = 360.0;
const FIG_H: f32 = 250.0;

/// 一格穿在身上的(空的寫部位)
fn eq_slot(p: &mut ChildSpawnerCommands, inv: &Inv, worn: &gear::Worn, icons: &Icons, font: &UiFont, k: usize) {
    let q = worn.s[k];
    let on = inv.eq_sel == Some(k);
    let edge = if on {
        theme::ACCENT
    } else if q.id != 0 && gear::of(q.id).is_some() {
        theme::rarity(q.g)
    } else if q.id != 0 {
        theme::BLUE
    } else {
        theme::EDGE
    };
    let (x, y, _, _) = EQ_AT[k];
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(x),
            top: px(y),
            width: px(46),
            height: px(46),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(6)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
        BorderColor::all(edge),
        BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.12), px(0), px(1), px(0), px(3)),
        Hit::Eq(k),
    ))
    .with_children(|c| {
        if q.id != 0 {
            c.spawn((icon(icons, q.id), Node { width: px(32), height: px(32), ..default() }));
        } else {
            c.spawn((Text::new(gear::part_name(gear::EQ_PART[k])), font.tf(12.0), TextColor(theme::FAINT)));
        }
    });
}

/// 身上第 k 格的東西現在在哪
fn on_text(k: usize) -> &'static str {
    if k == gear::LEFT { "拿在左手" } else { "穿在身上" }
}

/// 彈出來的小選單(一排按鈕),放在 position: relative 的框裡。left / right 擇一
fn pop(p: &mut ChildSpawnerCommands, left: Option<f32>, right: Option<f32>, top: f32, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: left.map_or(Val::Auto, px),
            right: right.map_or(Val::Auto, px),
            top: px(top),
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            padding: UiRect::all(px(6)),
            min_width: px(104),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(8)),
            ..default()
        },
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.98)),
        BorderColor::all(theme::EDGE),
        BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.22), px(0), px(3), px(0), px(8)),
        ZIndex(5),
        Hit::Panel,
    ))
    .with_children(f);
}

/// 選單裡的一行:按得到的是按鈕,不然是淡字
fn pop_row(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, b: Option<Btn>, main: bool) {
    let mut e = p.spawn((
        Node { padding: UiRect::axes(px(10), px(5)), border_radius: BorderRadius::all(px(5)), ..default() },
        BackgroundColor(if main && b.is_some() { theme::ACCENT } else if b.is_some() { theme::BTN } else { Color::NONE }),
    ));
    if let Some(b) = b {
        e.insert(Hit::Btn(b));
    }
    e.with_children(|c| {
        let col = match b {
            None => theme::DIM,
            Some(_) if main => theme::ON_ACCENT,
            Some(_) => theme::INK,
        };
        c.spawn((Text::new(label), font.tf(13.0), TextColor(col)));
    });
}

/// 背包左邊:名字、職業,自己的樣子(正面,跟著穿的盔甲和翅膀變)和 9 格裝備、細線連到身上,下面是 7 項屬性和套裝效果
fn body_pane(p: &mut ChildSpawnerCommands, inv: &Inv, g: &Game, icons: &Icons, font: &UiFont) {
    let worn = &*g.worn;
    let rpg = &*g.rpg;
    let name = if g.net.name.trim().is_empty() { "旅人" } else { g.net.name.trim() };
    let job = rpg.job.map_or("還沒選職業", |j| crate::rpg::JOBS[j].n);
    p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::End, width: px(FIG_W), ..default() }).with_children(|h| {
        h.spawn(Node { column_gap: px(8), align_items: AlignItems::End, ..default() }).with_children(|n| {
            n.spawn((Text::new(name), font.tf(16.0), TextColor(theme::INK)));
            n.spawn((Text::new(format!("{job} · Lv {}", rpg.lv)), font.tf(12.0), TextColor(theme::DIM)));
        });
        h.spawn((Text::new(format!("生命 {} 顆心 · 魔力 {}", rpg.max_hp(), rpg.max_mp())), font.tf(12.0), TextColor(theme::DIM)));
    });
    // 人物框:淡淡的圓台、腳下的影子、自己,兩邊 9 格和連到身上的細線
    p.spawn((
        Node { width: px(FIG_W), height: px(FIG_H), flex_shrink: 0.0, ..default() },
        BackgroundColor(Color::NONE),
    ))
    .with_children(|f| {
        f.spawn((
            Node { position_type: PositionType::Absolute, left: px(95.0), top: px(30.0), width: px(170), height: px(170), border_radius: BorderRadius::MAX, ..default() },
            BackgroundColor(Color::srgba(0.2, 0.22, 0.26, 0.05)),
        ));
        f.spawn((
            Node { position_type: PositionType::Absolute, left: px(122.0), top: px(225.0), width: px(116), height: px(14), border_radius: BorderRadius::MAX, ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.13)),
        ));
        f.spawn((
            ImageNode::new(inv.portrait.clone()),
            Node { position_type: PositionType::Absolute, left: px(70.0), top: px(10.0), width: px(220), height: px(230), ..default() },
        ));
        for (k, &(x, y, tx, ty)) in EQ_AT.iter().enumerate() {
            let from = if x < 100.0 { Vec2::new(x + 49.0, y + 23.0) } else { Vec2::new(x - 3.0, y + 23.0) };
            let lit = worn.s[k].id != 0 || inv.eq_sel == Some(k);
            if lit {
                theme::wire(f, from, Vec2::new(tx, ty));
            } else {
                // 空的格子:線淡一點
                f.spawn(Node { position_type: PositionType::Absolute, width: px(FIG_W), height: px(FIG_H), ..default() }).with_children(|w| {
                    theme::wire(w, from, Vec2::new(tx, ty));
                });
            }
        }
        for k in 0..EQ_AT.len() {
            eq_slot(f, inv, worn, icons, font, k);
        }
        // 點了身上的一格:旁邊彈出「脫下」
        if let Some(k) = inv.eq_sel
            && worn.s[k].id != 0
        {
            let (x, y, _, _) = EQ_AT[k];
            let (l, r) = if x < 100.0 { (Some(52.0), None) } else { (None, Some(FIG_W - x + 6.0)) };
            pop(f, l, r, y, |m| {
                pop_row(m, font, on_text(k), None, false);
                pop_row(m, font, if k == gear::LEFT { "收起來" } else { "脫下" }, Some(Btn::Unequip), true);
            });
        }
    });
    // 7 項屬性(沒加到的淡淡的)
    p.spawn(Node {
        display: Display::Grid,
        grid_template_columns: RepeatedGridTrack::flex(2, 1.0),
        column_gap: px(18),
        row_gap: px(3),
        width: px(FIG_W),
        ..default()
    })
    .with_children(|gr| {
        for &k in gear::STATS.iter() {
            let st = gear::stat(k);
            let e = worn.eff(k) as i32;
            let capped = worn.sum[k as usize] > e;
            let col = if e == 0 { theme::FAINT } else { theme::INK };
            gr.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|c| {
                c.spawn((Text::new(st.n), font.tf(12.0), TextColor(if e == 0 { theme::FAINT } else { theme::DIM })));
                let v = format!("+{e}{}{}", st.u.trim(), if capped { "(上限)" } else { "" });
                c.spawn((Text::new(v), font.tf(12.0), TextColor(col)));
            });
        }
    });
    for line in set_lines(worn) {
        p.spawn((Text::new(line.0), font.tf(12.0), TextColor(if line.1 { theme::GOLD } else { theme::DIM }), Node { max_width: px(FIG_W), ..default() }));
    }
    if let Some(t) = crate::wings::worn_tier(worn) {
        let w = &crate::wings::TIERS[t];
        let up = if w.up > 0.0 { format!("最高離地 {} 格", w.up) } else { "能飛到最高處".into() };
        p.spawn((Text::new(format!("{}:按 {} 起飛 · 速度 {} · {up}", w.n, Act::Fly.name(), w.speed)), font.tf(12.0), TextColor(theme::BLUE), Node { max_width: px(FIG_W), ..default() }));
    }
    if let Some((j, t)) = worn.tool() {
        let k = &crate::tools::TIERS[t];
        let jn = crate::rpg::JOBS[j].n;
        let (line, col) = if rpg.job == Some(j) {
            (format!("{}:{jn}的技能威力 +{}% · 冷卻 −{}%", crate::tools::name(j, t), k.dmg, k.cd), crate::jobs::job_color(j))
        } else {
            (format!("{}:現在不是{jn},沒有效果", crate::tools::name(j, t)), theme::FAINT)
        };
        p.spawn((Text::new(line), font.tf(12.0), TextColor(col), Node { max_width: px(FIG_W), ..default() }));
    }
}

/// 套裝:穿了 2 件以上的每一套一行(有效果的亮)
fn set_lines(worn: &gear::Worn) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for (si, set) in gear::SETS.iter().enumerate() {
        let n = worn.set_count(si);
        if n < 2 {
            continue;
        }
        let st = gear::stat(set.acc);
        let three = gear::set_value(si, 3);
        let five = gear::set_value(si, 5);
        let s = format!("套裝 {} {n}/5:3 件 {} +{three}{} · 5 件 共 +{five}{}", set.n, st.n, st.u, st.u);
        out.push((s, n >= gear::SET_FULL[0]));
    }
    out
}

/// 裝備的稀有度、部位和屬性(網頁版 gearHTML)
fn gear_lines(c: &mut ChildSpawnerCommands, font: &UiFont, id: Id, g: u32) {
    if let Some((j, t)) = crate::tools::of(id) {
        let k = &crate::tools::TIERS[t];
        c.spawn((Text::new(format!("職業道具 · {} · 第 {} 級", crate::rpg::JOBS[j].n, t + 1)), font.tf(13.0), TextColor(crate::jobs::job_color(j))));
        c.spawn((Text::new(format!("{}的技能威力 +{}% · 冷卻 −{}%", crate::rpg::JOBS[j].n, k.dmg, k.cd)), font.tf(12.0), TextColor(theme::INK)));
        return;
    }
    if let Some(t) = crate::wings::tier_of(id) {
        let w = &crate::wings::TIERS[t];
        let up = if w.up > 0.0 { format!("最高離地 {} 格", w.up) } else { "能飛到最高處".into() };
        c.spawn((Text::new(format!("翅膀 · 背 · 第 {} 級", t + 1)), font.tf(13.0), TextColor(theme::BLUE)));
        c.spawn((Text::new(format!("飛行速度 {} · {up}", w.speed)), font.tf(12.0), TextColor(theme::INK)));
        return;
    }
    let Some((set, part)) = gear::of(id) else { return };
    c.spawn((Text::new(format!("{} · {}", gear::RARITY[gear::rarity(g)].n, gear::PARTS[part].s)), font.tf(13.0), TextColor(theme::rarity(g))));
    let st: Vec<String> = gear::stats(id, g).into_iter().map(gear::stat_text).collect();
    c.spawn((Text::new(st.join(" · ")), font.tf(12.0), TextColor(theme::INK)));
    let k = gear::stat(gear::SETS[set].acc);
    c.spawn((
        Text::new(format!("{}套裝:3 件 {} +{}{} · 5 件 共 +{}{}", gear::SETS[set].n, k.n, gear::set_value(set, 3), k.u, gear::set_value(set, 5), k.u)),
        font.tf(12.0),
        TextColor(theme::GOLD),
    ));
}

/// 人物下面的說明框:指著(或點開)的物品,或點了身上的那件
fn info_pane(p: &mut ChildSpawnerCommands, inv: &Inv, worn: &gear::Worn, season: usize, icons: &Icons, font: &UiFont) {
    p.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(6),
            width: px(FIG_W),
            min_height: px(104),
            padding: UiRect::all(px(10)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(8)),
            ..default()
        },
        BackgroundColor(theme::CARD),
        BorderColor::all(theme::EDGE),
    ))
    .with_children(|bx| {
        bx.spawn((Text::new("說明"), font.tf(11.0), TextColor(theme::DIM)));
        let (s, on_body) = match inv.eq_sel {
            Some(k) if worn.s[k].id != 0 => (worn.s[k], Some(k)),
            _ => (inv.menu.or(inv.info).map(|i| inv.bag.s[i]).unwrap_or_default(), None),
        };
        if s.is_empty() {
            bx.spawn((Text::new("滑鼠指著物品看它的用途,點一下會在旁邊出現選單"), font.tf(13.0), TextColor(theme::DIM)));
            return;
        }
        bx.spawn(Node { column_gap: px(10), ..default() }).with_children(|r| {
            r.spawn((icon(icons, s.id), Node { width: px(44), height: px(44), flex_shrink: 0.0, ..default() }));
            r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(3), ..default() }).with_children(|c| {
                let nm = if s.n > 1 { format!("{} ×{}", items::name(s.id), s.n) } else { items::name(s.id).to_string() };
                c.spawn((Text::new(nm), font.tf(15.0), TextColor(theme::INK)));
                gear_lines(c, font, s.id, s.g);
                if let Some(k) = on_body {
                    c.spawn((Text::new(on_text(k)), font.tf(12.0), TextColor(theme::DIM)));
                    return;
                }
                // 職業道具的效果上面寫過了,這裡只寫怎麼拿到
                let how = crate::tools::of(s.id).map_or_else(|| items::how(s.id), |(j, t)| crate::tools::source(j, t));
                if !how.is_empty() {
                    c.spawn((Text::new(how), font.tf(12.0), TextColor(theme::DIM), Node { max_width: px(290), ..default() }));
                }
                let sell = crate::market::sell_price(s.id, s.g, season);
                if sell > 0 {
                    c.spawn((Text::new(format!("市集收購 {sell} 元")), font.tf(12.0), TextColor(theme::GOLD)));
                }
            });
        });
    });
}

/// 點了背包第 i 格:旁邊彈出的選單
fn bag_menu(p: &mut ChildSpawnerCommands, inv: &Inv, font: &UiFont, i: usize) {
    let s = inv.bag.s[i];
    if s.is_empty() {
        return;
    }
    let (col, row) = ((i % 6) as f32, (i / 6) as f32);
    let (l, r) = if col < 3.0 { (Some(col * 50.0 + 50.0), None) } else { (None, Some(300.0 - col * 50.0)) };
    pop(p, l, r, row * 50.0, |m| {
        if gear::part_of(s.id).is_some() {
            pop_row(m, font, "穿上", Some(Btn::Equip), true);
        }
        let lamp = items::hand_light(s.id) > 0.0;
        if lamp {
            pop_row(m, font, "拿在左手", Some(Btn::Left), true);
        }
        if i == inv.sel {
            pop_row(m, font, "正拿在手上", None, false);
        } else {
            pop_row(m, font, "拿在手上", Some(Btn::Hold), gear::part_of(s.id).is_none() && !lamp);
        }
        pop_row(m, font, "丟出 1 個", Some(Btn::Toss1), false);
        if s.n > 1 {
            pop_row(m, font, "整組丟出", Some(Btn::TossAll), false);
            pop_row(m, font, "分一半", Some(Btn::Split), false);
        }
    });
}

/// 合成卡片:做得出來的排前面,材料夠的深字、不夠的紅字(網頁版 drawCraft)
fn craft_list(p: &mut ChildSpawnerCommands, inv: &Inv, icons: &Icons, font: &UiFont) {
    let mut list: Vec<(usize, bool)> = RECIPES.iter().enumerate().map(|(i, r)| (i, items::can_craft(&inv.bag, r))).collect();
    list.sort_by_key(|&(i, ok)| (!ok, i));
    p.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            width: px(620),
            height: px(460),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollPosition(Vec2::new(0.0, inv.craft_scroll)),
        Hit::CraftList,
        CraftScroll,
    ))
    .with_children(|l| {
        for (ri, ok) in list {
            let r = &RECIPES[ri];
            l.spawn((
                Node {
                    column_gap: px(8),
                    padding: UiRect::all(px(5)),
                    border_radius: BorderRadius::all(px(6)),
                    align_items: AlignItems::Center,
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(if ok { theme::CARD } else { theme::BTN_OFF }),
            ))
            .with_children(|c| {
                c.spawn((icon(icons, r.out.0), Node { width: px(34), height: px(34), flex_shrink: 0.0, ..default() }));
                c.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, row_gap: px(2), ..default() }).with_children(|x| {
                    x.spawn((Text::new(items::recipe_title(r)), font.tf(14.0), TextColor(if ok { theme::INK } else { theme::DIM })));
                    x.spawn(Node { column_gap: px(8), flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|g| {
                        for &(id, k) in &r.ins {
                            let have = inv.bag.count(id);
                            g.spawn(Node { column_gap: px(2), align_items: AlignItems::Center, ..default() }).with_children(|q| {
                                q.spawn((icon(icons, id), Node { width: px(16), height: px(16), ..default() }));
                                q.spawn((
                                    Text::new(format!("{} {}/{}", items::name(id), have, k)),
                                    font.tf(12.0),
                                    TextColor(if have >= k as u32 { theme::DIM } else { theme::MISS }),
                                ));
                            });
                        }
                    });
                });
                c.spawn((
                    Node { padding: UiRect::axes(px(12), px(5)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
                    BackgroundColor(if ok { theme::ACCENT } else { theme::BTN_OFF }),
                    Hit::Craft(ri),
                ))
                .with_children(|b| {
                    b.spawn((Text::new("做"), font.tf(14.0), TextColor(if ok { theme::ON_ACCENT } else { theme::FAINT })));
                });
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_panel(
    commands: &mut Commands,
    root: Entity,
    inv: &Inv,
    chest: Option<&[Slot; CHEST_SLOTS]>,
    icons: &Icons,
    font: &UiFont,
    g: &Game,
    eggs: &[crate::petui::EggRow],
    me: [f32; 3],
) {
    let rpg = &g.rpg;
    commands.entity(root).despawn_children();
    let src = inv.press.as_ref().filter(|p| p.moved).map(|p| (p.area, p.k));
    commands.entity(root).with_children(|r| {
        r.spawn(Node { column_gap: px(14), align_items: AlignItems::FlexStart, ..default() }).with_children(|row| {
        row.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::new(px(20), px(20), px(14), px(18)),
                row_gap: px(10),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(theme::panel(inv.bright)),
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.7)),
            BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.25), px(0), px(6), px(0), px(18)),
            Hit::Panel,
        ))
        .with_children(|p| {
            let (job_title, pets_title) = (format!("職業({})", Act::Job.name()), format!("寵物({})· 點名字可以改名", Act::Pets.name()));
            let title = match (inv.chest.is_some(), inv.page) {
                (true, _) if inv.reveal.is_some() => "寶箱",
                (true, _) => "箱子",
                (false, Page::Bag) if inv.creative => "創造模式 · 全部物品",
                (false, Page::Bag) => "背包",
                (false, Page::Craft) => "合成 · 材料夠的排在前面",
                (false, Page::Job | Page::PickJob | Page::PickFac) => &job_title,
                (false, Page::Cook) => "料理",
                (false, Page::Tree) => "品種圖",
                (false, Page::Fish) => "魚圖鑑",
                (false, Page::Pets) => &pets_title,
                (false, Page::Shop) => "市集",
                (false, Page::Talk(_)) => "村民",
                (false, Page::Shrine(_)) => "祠 · 傳送",
                (false, Page::Map) => "大地圖",
                (false, Page::Prog | Page::Menu | Page::Keys | Page::Net) if inv.paused => "選單 · 遊戲暫停中",
                (false, Page::Prog | Page::Menu | Page::Keys | Page::Net) => "選單 · 連線中不會暫停",
            };
            theme::title(p, font, title);
            if inv.chest.is_none() && inv.page == Page::Pets {
                crate::petui::panel(p, inv, &g.pets, g.clock.day, eggs, icons, font);
                return;
            }
            if inv.chest.is_none() {
                match inv.page {
                    Page::Talk(i) => return crate::talkui::talk_panel(p, inv, g, i, font),
                    Page::Shrine(at) => return crate::shrine::panel(p, at, g, font),
                    Page::Map => return crate::atlas::panel(p, inv, g, me, font),
                    Page::Prog => return crate::talkui::prog_panel(p, inv, g, font),
                    Page::Menu => return crate::talkui::menu_panel(p, g, font),
                    Page::Keys => return crate::bind::panel(p, inv, font),
                    Page::Net => return crate::netui::panel(p, g, &inv.pre, font),
                    _ => {}
                }
            }
            if inv.chest.is_none() && inv.page == Page::Shop {
                crate::market::panel(p, inv, &g.farm, g.wallet.coins, g.season(), icons, font);
                return;
            }
            if inv.chest.is_none() && matches!(inv.page, Page::Cook | Page::Tree | Page::Fish) {
                crate::farmui::panel(p, inv, &g.farm, &g.prog.fish, icons, font);
                return;
            }
            if inv.chest.is_none() && inv.page == Page::Craft {
                craft_list(p, inv, icons, font);
                return;
            }
            if inv.chest.is_none() && inv.page != Page::Bag {
                jobs::panel(p, inv, rpg, icons, font);
                return;
            }
            if chest.is_none() && inv.creative {
                crate::creative::panel(p, inv, icons, font);
                return;
            }
            match chest {
                Some(ch) => {
                    p.spawn(Node { column_gap: px(24), ..default() }).with_children(|cols| {
                        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), ..default() }).with_children(|c| {
                            let used = ch.iter().filter(|q| !q.is_empty()).count();
                            let left = inv.reveal.map_or(0, |r| r.left(ch));
                            heading(c, font, &if left > 0 { format!("寶箱  還有 {left} 件沒打開") } else { format!("箱子  放了 {used} / {CHEST_SLOTS} 格") });
                            grid(c, |g| {
                                for (k, &q) in ch.iter().enumerate() {
                                    let src = src == Some((Area::Chest, k));
                                    match &inv.reveal {
                                        Some(r) => hoard_node(g, icons, font, r, ch, k, src),
                                        None => {
                                            slot_node(g, icons, font, q, Hit::Slot(Area::Chest, k), false, false, false, src);
                                        }
                                    }
                                }
                            });
                            if let Some(r) = &inv.reveal {
                                // 剛打開的是什麼
                                let (s, n) = r.last.map(|k| ch[k]).filter(|s| !s.is_empty()).map_or((" ".to_string(), 0), |s| {
                                    let n = if s.n > 1 { format!(" ×{}", s.n) } else { String::new() };
                                    (format!("{}{n}", gear::slot_name(s.id, s.g)), treasure::rank(&s))
                                });
                                c.spawn((Text::new(s), font.tf(17.0), TextColor(rank_color(n))));
                            }
                            c.spawn(Node { column_gap: px(8), ..default() }).with_children(|b| {
                                button(b, font, "全部拿出來", Btn::TakeAll, true);
                                button(b, font, "全部放進箱子", Btn::PutAll, true);
                            });
                            // 寶箱正在一件一件看:照格子記著哪件打開了,不能重排
                            if inv.reveal.is_none() {
                                c.spawn(Node { column_gap: px(8), ..default() }).with_children(|b| {
                                    button(b, font, "收進同樣的", Btn::Stash, true);
                                    button(b, font, "整理箱子", Btn::Tidy(Area::Chest), true);
                                });
                            }
                        });
                        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), ..default() }).with_children(|c| {
                            heading(c, font, "背包");
                            grid(c, |g| {
                                for (j, &q) in inv.bag.s.iter().enumerate() {
                                    let s = src == Some((Area::Bag, j));
                                    slot_node(g, icons, font, q, Hit::Slot(Area::Bag, j), j < HOT, j == inv.sel, false, s);
                                }
                            });
                            bag_tools(c, inv, icons, font);
                        });
                    });
                    let tip = if inv.reveal.is_some_and(|r| r.left(ch) > 0) { "一件一件打開中 · 點一下就全部打開" } else { "點一下:整組搬到另一邊 · 拖曳:放到想要的格子 · 拖到面板外面:丟出去 · 拖到垃圾桶:不要了" };
                    p.spawn((Text::new(tip), font.tf(13.0), TextColor(theme::DIM)));
                }
                None => {
                    // 左邊:自己和穿在身上的、說明;右邊:背包(點一下旁邊彈出選單)。合成在「合成」分頁
                    p.spawn(Node { column_gap: px(28), ..default() }).with_children(|cols| {
                        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), width: px(FIG_W), ..default() }).with_children(|c| {
                            body_pane(c, inv, g, icons, font);
                            info_pane(c, inv, &g.worn, g.season(), icons, font);
                        });
                        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(10), width: px(296), ..default() }).with_children(|c| {
                            c.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|h| {
                                heading(h, font, "道具");
                                let used = inv.bag.s.iter().filter(|q| !q.is_empty()).count();
                                h.spawn((Text::new(format!("{used} / {} 格", inv.bag.s.len())), font.tf(12.0), TextColor(theme::DIM)));
                            });
                            c.spawn(Node { ..default() }).with_children(|gw| {
                                grid(gw, |g| {
                                    for (i, &q) in inv.bag.s.iter().enumerate() {
                                        let s = src == Some((Area::Bag, i));
                                        let pick = inv.menu.or(inv.info) == Some(i) && inv.eq_sel.is_none();
                                        slot_node(g, icons, font, q, Hit::Slot(Area::Bag, i), i < HOT, i == inv.sel, pick, s);
                                    }
                                });
                                if let Some(i) = inv.menu {
                                    bag_menu(gw, inv, font, i);
                                }
                            });
                            c.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|b| {
                                b.spawn((Text::new(format!("金幣 {}", g.wallet.coins)), font.tf(13.0), TextColor(theme::GOLD)));
                                bag_tools(b, inv, icons, font);
                            });
                            c.spawn((
                                Text::new(format!("金框那排是快捷欄(1~6)\n點物品:旁邊出現選單\n按住拖曳:搬到別格 · 右鍵拖曳:搬一半\n拖到面板外面:丟出去 · 拖到垃圾桶:不要了\n垃圾桶點一下:拿回最後丟的\n燈籠:拖到「左手」那格,或按 {}", Act::Lamp.name())),
                                font.tf(12.0),
                                TextColor(theme::DIM),
                            ));
                        });
                    });
                }
            }
        });
        // 旁邊一排圓形按鈕:分頁和回去
        // 視窗太矮放不下時這排可以捲,捲到選到的那顆看得到(放得下時會被夾回 0)
        let at = crate::farmui::tab_index(inv.page).filter(|_| inv.chest.is_none()).unwrap_or(0) as f32;
        row.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(7),
                padding: UiRect::new(px(6), px(6), px(10), px(8)),
                max_height: vh(92),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition(Vec2::new(0.0, (at * 70.0 - 220.0).max(0.0))),
            Hit::Panel,
            TabCol,
        ))
        .with_children(|c| {
            if inv.chest.is_none() && !matches!(inv.page, Page::Talk(_) | Page::Shrine(_) | Page::Map) {
                crate::farmui::tabs(c, inv, icons, font, rpg.job.is_some());
                c.spawn((Node { width: px(30), height: px(1), margin: UiRect::axes(px(8), px(2)), ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.6))));
            }
            let close = if crate::farmui::esc_page(inv.page) { "回到遊戲" } else { "關閉 Esc" };
            theme::round(c, icons, font, theme::G_BACK, close, false, Hit::Btn(Btn::Close));
        });
        });
    });
}

/// 滑鼠底下最上層的標記(格子、按鈕、卡片),和是不是在面板上
fn hit_at(
    q: &Query<(&Hit, &ComputedNode, &UiGlobalTransform, Option<&CalculatedClip>)>,
    p: Vec2,
) -> (Option<Hit>, bool) {
    let mut best = None;
    let mut on_panel = false;
    for (h, node, tf, clip) in q.iter() {
        if !node.contains_point(*tf, p) || clip.is_some_and(|c| !c.contains_point(p)) {
            continue;
        }
        match h {
            Hit::Panel => on_panel = true,
            Hit::CraftList => {}
            // 彈出的選單蓋在格子上:按鈕優先
            _ if matches!(best, Some(Hit::Btn(_))) && !matches!(h, Hit::Btn(_)) => {}
            _ => best = Some(*h),
        }
    }
    (best, on_panel)
}

fn feet_and_aim(me: &Me) -> ([f32; 3], f32, f32) {
    (me.body.pos, me.yaw + std::f32::consts::PI, me.pitch)
}

/// 丟出背包第 i 格(一個或整組)
fn throw_slot(inv: &mut Inv, g: &mut Game, me: &Me, i: usize, all: bool) {
    let s = inv.bag.s[i];
    if s.is_empty() {
        return;
    }
    let n = if all { s.n } else { 1 };
    let out = inv.bag.take_from(i, n);
    let (f, a, b) = feet_and_aim(me);
    let Game { world, drops, .. } = g;
    drops.toss(world, f, a, b, out);
    inv.swing = 0.18;
    inv.toast(format!("丟出了 {}{}(走過去就能撿回來)", items::name(s.id), if n > 1 { format!(" ×{n}") } else { String::new() }));
    inv.dirty = true;
}

/// X 鍵:左手有燈籠就收起來,沒有就拿一個(手上正拿著的先,再找背包)。創造模式憑空拿,不動生存的
pub(crate) fn swap_left(inv: &mut Inv, worn: &mut gear::Worn) {
    let lamp = |id: Id| items::hand_light(id) > 0.0;
    let old = inv.left(worn);
    let held = inv.held();
    inv.dirty = true;
    if inv.creative {
        inv.cleft = match (old, held) {
            (0, h) if lamp(h) => h,
            (0, _) => crate::block::TORCH as Id,
            _ => 0,
        };
    } else if old != 0 {
        if worn.unequip(&mut inv.bag, gear::LEFT).is_none() {
            inv.show_hint("背包滿了,收不起來", 1.5);
            return;
        }
        inv.eq_sel = None;
    } else {
        let Some(i) = (if lamp(held) { Some(inv.sel) } else { inv.bag.s.iter().position(|s| lamp(s.id)) }) else {
            inv.show_hint("背包裡沒有燈籠可以拿在左手", 1.5);
            return;
        };
        worn.hold_left(&mut inv.bag, i);
    }
    let now = inv.left(worn);
    inv.toast(if now != 0 { format!("左手提著 {}", items::name(now)) } else { format!("收起了 {}", items::name(old)) });
}

/// 把背包第 i 格的燈籠拿到左手(選單、拖曳)
fn bag_to_left(inv: &mut Inv, worn: &mut gear::Worn, i: usize) {
    let id = inv.bag.s[i].id;
    if items::hand_light(id) <= 0.0 {
        inv.show_hint("左手只能拿燈籠", 1.5);
    } else if worn.hold_left(&mut inv.bag, i).is_some() {
        inv.toast(format!("左手提著 {}", items::name(id)));
    } else {
        inv.show_hint("背包滿了,原本的燈籠收不起來", 1.5);
    }
}

/// I / Tab 開關背包、Esc 先關面板、1–6 和滾輪選格子、Q 丟東西
#[allow(clippy::too_many_arguments)]
pub fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut inv: ResMut<Inv>,
    mut g: Game,
    me: Single<&Me>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if inv.rename.is_some() {
        return; // 正在改名字:鍵盤給名字用
    }
    // P:寵物頁
    if Act::Pets.hit(&keys) && !g.health.dead {
        if inv.open && inv.chest.is_none() && inv.page == Page::Pets {
            set_open(&mut inv, &mut cursor, false);
        } else {
            jobs::open_page(&mut inv, &mut cursor, Page::Pets);
            inv.chest = None;
        }
    }
    // M:大地圖
    if Act::Map.hit(&keys) && !g.health.dead {
        if inv.open && inv.chest.is_none() && inv.page == Page::Map {
            set_open(&mut inv, &mut cursor, false);
        } else {
            crate::atlas::open(&mut inv, &mut g, &me, &mut cursor);
        }
    }
    // X:燈籠拿到左手 / 收起來
    if Act::Lamp.hit(&keys) && !g.health.dead {
        swap_left(&mut inv, &mut g.worn);
    }
    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6];
    for (i, k) in digits.iter().enumerate() {
        if keys.just_pressed(*k) {
            inv.select(i);
        }
    }
    if !inv.open && scroll.delta.y.abs() > 0.0 {
        let s = (inv.sel as i32 - scroll.delta.y.signum() as i32).rem_euclid(HOT as i32) as usize;
        inv.select(s);
    }
    let toggle = Act::Bag.hit(&keys) || keys.just_pressed(KeyCode::Tab);
    if toggle && inv.open && inv.chest.is_none() && matches!(inv.page, Page::Job | Page::PickJob | Page::PickFac) {
        // 職業頁開著,按 I:換成背包
        inv.page = Page::Bag;
        inv.dirty = true;
    } else if toggle || (inv.open && keys.just_pressed(KeyCode::Escape)) {
        let open = toggle && !inv.open;
        set_open(&mut inv, &mut cursor, open);
    } else if keys.just_pressed(KeyCode::Escape) && !g.health.dead {
        // 面板沒開:Esc 打開選單(設定、成就、連線)
        jobs::open_page(&mut inv, &mut cursor, Page::Menu);
    }
    // J:職業頁(還沒選職業就是選職業)
    if Act::Job.hit(&keys) && !g.health.dead {
        let want = if g.rpg.job.is_none() { Page::PickJob } else { Page::Job };
        if inv.open && inv.chest.is_none() && matches!(inv.page, Page::Job | Page::PickJob | Page::PickFac) {
            set_open(&mut inv, &mut cursor, false);
        } else {
            jobs::open_page(&mut inv, &mut cursor, want);
            inv.chest = None;
        }
    }
    if Act::Drop.hit(&keys) {
        let all = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        if !inv.open {
            if inv.held() == 0 {
                inv.show_hint("手上沒有東西可以丟", 1.2);
            } else {
                let sel = inv.sel;
                let s = inv.held_slot();
                let n = if all { s.n } else { 1 };
                // 創造模式:憑空丟出來
                let out = if inv.creative { Slot::new(s.id, n) } else { inv.bag.take_from(sel, n) };
                let (f, a, b) = feet_and_aim(&me);
                let Game { world, drops, .. } = &mut g;
                drops.toss(world, f, a, b, out);
                inv.swing = 0.18;
                inv.dirty = true;
            }
        } else if inv.chest.is_none()
            && !inv.creative
            && let Some(i) = inv.info
        {
            throw_slot(&mut inv, &mut g, &me, i, all);
        }
    }
}

/// 打開或關上面板:打開時放開滑鼠,關上時抓回來
pub fn set_open(inv: &mut Inv, cursor: &mut CursorOptions, open: bool) {
    inv.open = open;
    inv.press = None;
    inv.reveal = None;
    if !open {
        inv.chest = None;
        inv.page = Page::Bag;
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    } else {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
    inv.menu = None;
    inv.eq_sel = None;
    inv.dirty = true;
}

/// 面板裡的滑鼠:指著看說明、點、拖曳、右鍵分一半、按鈕、合成、捲動
#[allow(clippy::too_many_arguments)]
pub fn panel_mouse(
    mouse: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    hits: Query<(&Hit, &ComputedNode, &UiGlobalTransform, Option<&CalculatedClip>)>,
    mut list: Query<(&mut ScrollPosition, &ComputedNode, &UiGlobalTransform, Has<Scroll2>), Or<(With<CraftScroll>, With<Scroll2>)>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut inv: ResMut<Inv>,
    mut g: Game,
    me: Single<&Me>,
    mut exit: MessageWriter<AppExit>,
    tab_col: Query<(&ComputedNode, &UiGlobalTransform), With<TabCol>>,
    mut last_tab: Local<f32>,
) {
    if !inv.open {
        return;
    }
    let Some(p) = window.physical_cursor_position() else { return };
    let (hit, on_panel) = hit_at(&hits, p);
    let chest_at = inv.chest;

    // 滑鼠在旁邊那排圓形按鈕上:滾輪換頁(往上滾到上一頁),到頭就停;一下滾很多格也只換一頁
    let on_tabs = tab_col.iter().any(|(node, tf)| node.contains_point(*tf, p));
    if on_tabs && scroll.delta.y.abs() > 0.0 {
        if (inv.clock - *last_tab).abs() > 0.12
            && chest_at.is_none()
            && let Some(page) = crate::farmui::tab_step(inv.page, g.rpg.job.is_some(), if scroll.delta.y > 0.0 { -1 } else { 1 })
        {
            crate::farmui::press(crate::farmui::FarmHit::Tab(page), &mut inv);
            *last_tab = inv.clock;
        }
    } else if scroll.delta.y.abs() > 0.0 {
        // 捲動合成列表
        let n = list.iter().count();
        for (mut sp, node, tf, two) in &mut list {
            // 兩個列表(市集):捲滑鼠底下那個
            if n > 1 && !node.contains_point(*tf, p) {
                continue;
            }
            let dy = -scroll.delta.y * 40.0;
            sp.0.y = (sp.0.y + dy).max(0.0);
            if two {
                inv.scroll2 = sp.0.y;
            } else {
                inv.craft_scroll = sp.0.y;
            }
        }
    }
    // 指著背包的格子:說明它
    if inv.press.is_none()
        && chest_at.is_none()
        && inv.menu.is_none()
        && let Some(Hit::Slot(Area::Bag, i)) = hit
        && !inv.bag.s[i].is_empty()
        && (inv.info != Some(i) || inv.eq_sel.is_some())
    {
        inv.info = Some(i);
        inv.eq_sel = None;
        inv.dirty = true;
    }

    if let Some(Hit::Cat(false, id)) = hit
        && inv.info_id != id
    {
        inv.info_id = id;
        inv.dirty = true;
    }
    let down_l = mouse.just_pressed(MouseButton::Left);
    let down_r = mouse.just_pressed(MouseButton::Right);
    // 寶箱打開到一半:點一下就全部打開,這一下不搬東西(按「全部拿出來」照樣拿)
    if (down_l || down_r) && inv.reveal.is_some_and(|r| !r.done()) {
        inv.reveal = inv.reveal.map(Reveal::all);
        inv.dirty = true;
        if !matches!(hit, Some(Hit::Btn(_))) {
            return;
        }
    }
    // 點到選單以外的地方:彈出的選單收起來(再點同一格不會又打開)
    let mut was_menu = None;
    if (down_l || down_r) && !matches!(hit, Some(Hit::Btn(_))) {
        was_menu = inv.menu.take();
        if !matches!(hit, Some(Hit::Eq(_))) && inv.eq_sel.take().is_some() {
            inv.dirty = true;
        }
        if was_menu.is_some() {
            inv.dirty = true;
        }
    }
    if (down_l || down_r)
        && let Some(Hit::Slot(area, k)) = hit
    {
        inv.press = Some(Press { area, k, at: p, moved: false, half: down_r, had_menu: was_menu == Some(k) });
    }
    if let Some(pr) = inv.press.as_mut()
        && !pr.moved
        && (p - pr.at).abs().element_sum() > 6.0 * window.scale_factor()
    {
        pr.moved = true;
        inv.dirty = true;
    }

    let up_l = mouse.just_released(MouseButton::Left);
    let up_r = mouse.just_released(MouseButton::Right);
    if (up_l || up_r)
        && let Some(pr) = inv.press.take()
    {
        inv.dirty = true;
        let Game { world, drops, .. } = &mut g;
        match chest_at {
            None => {
                let i = pr.k;
                if !pr.moved {
                    inv.info = Some(i);
                    // 左鍵點一下:旁邊彈出選單(再點一次收起來)
                    if !pr.half && !pr.had_menu && !inv.bag.s[i].is_empty() {
                        inv.menu = Some(i);
                        inv.eq_sel = None;
                    }
                    if pr.half {
                        if inv.bag.split(i, None).is_none() && inv.bag.s[i].n >= 2 {
                            inv.show_hint("背包沒有空格可以分", 1.4);
                        }
                    } else if i < HOT {
                        inv.select(i);
                    }
                } else if let Some(Hit::Slot(Area::Bag, j)) = hit {
                    if pr.half {
                        inv.bag.split(i, Some(j));
                    } else if j != i {
                        inv.bag.drag(i, j);
                        inv.info = Some(j);
                    }
                } else if let Some(Hit::Trash) = hit {
                    let n = inv.bag.s[i].n;
                    if n > 0 {
                        inv.trash = inv.bag.take_from(i, if pr.half { n.div_ceil(2) } else { n });
                    }
                } else if let Some(Hit::Eq(gear::LEFT)) = hit {
                    bag_to_left(&mut inv, &mut g.worn, i);
                } else if !on_panel && !pr.half {
                    throw_slot(&mut inv, &mut g, &me, i, true);
                }
            }
            Some(c) => {
                let Some(ch) = world.chest_mut(c[0], c[1], c[2]) else { return };
                let Inv { bag, trash, .. } = &mut *inv;
                let mut toss: Option<Slot> = None;
                let mut note = None;
                if !pr.moved {
                    note = items::chest_tap(bag, ch, pr.area, pr.k);
                } else if let Some(Hit::Slot(dst, j)) = hit {
                    items::chest_drag(bag, ch, pr.area, pr.k, dst, j);
                } else if let Some(Hit::Trash) = hit {
                    let s = match pr.area {
                        Area::Bag => bag.take_from(pr.k, u16::MAX),
                        Area::Chest => std::mem::take(&mut ch[pr.k]),
                    };
                    if !s.is_empty() {
                        *trash = s;
                    }
                } else if !on_panel {
                    toss = Some(match pr.area {
                        Area::Bag => bag.take_from(pr.k, u16::MAX),
                        Area::Chest => std::mem::take(&mut ch[pr.k]),
                    });
                }
                world.chest_changed(c[0], c[1], c[2]);
                if let Some(n) = note {
                    inv.show_hint(n, 1.2);
                }
                if let Some(s) = toss.filter(|s| !s.is_empty()) {
                    let (f, a, b) = feet_and_aim(&me);
                    drops.toss(world, f, a, b, s);
                    inv.toast(format!("丟出了 {} ×{}(走過去就能撿回來)", items::name(s.id), s.n));
                }
            }
        }
        return;
    }

    if !down_l {
        return;
    }
    match hit {
        Some(Hit::Btn(b)) => {
            inv.dirty = true;
            // 選單上的按鈕對著點開的那格
            if let Some(i) = inv.menu {
                inv.info = Some(i);
            }
            let keep = b == Btn::Toss1 && inv.menu.is_some_and(|i| inv.bag.s[i].n > 1);
            if !keep {
                inv.menu = None;
            }
            match b {
                Btn::Close => set_open(&mut inv, &mut cursor, false),
                Btn::Equip => {
                    if let Some(i) = inv.info {
                        let Game { worn, rpg, .. } = &mut g;
                        if let Some(why) = crate::tools::wrong_job(inv.bag.s[i].id, rpg.job) {
                            inv.toast(why);
                        } else if let Some(k) = worn.equip(&mut inv.bag, i, None, rpg.job) {
                            worn.apply(rpg);
                            let q = worn.s[k];
                            inv.toast(format!("穿上了 {}", gear::slot_name(q.id, q.g)));
                        }
                    }
                }
                Btn::Left => {
                    if let Some(i) = inv.info {
                        bag_to_left(&mut inv, &mut g.worn, i);
                    }
                }
                Btn::Unequip => {
                    if let Some(k) = inv.eq_sel {
                        let Game { worn, rpg, .. } = &mut g;
                        let q = worn.s[k];
                        match worn.unequip(&mut inv.bag, k) {
                            Some(j) => {
                                worn.apply(rpg);
                                inv.eq_sel = None;
                                inv.info = Some(j);
                                inv.toast(format!("{} {}", if k == gear::LEFT { "收起了" } else { "脫下了" }, gear::slot_name(q.id, q.g)));
                            }
                            None => inv.show_hint("背包滿了,脫不下來", 1.5),
                        }
                    }
                }
                Btn::Hold => {
                    if let Some(i) = inv.info {
                        if i < HOT {
                            inv.select(i);
                        } else {
                            let sel = inv.sel;
                            inv.bag.s.swap(sel, i);
                            inv.info = Some(sel);
                        }
                        let s = format!("拿著{}", items::name(inv.held()));
                        inv.toast(s);
                    }
                }
                Btn::Toss1 | Btn::TossAll => {
                    if let Some(i) = inv.info {
                        throw_slot(&mut inv, &mut g, &me, i, b == Btn::TossAll);
                    }
                }
                Btn::Split => {
                    if let Some(i) = inv.info {
                        match inv.bag.split(i, None) {
                            Some(j) => inv.info = Some(j),
                            None => inv.show_hint("背包沒有空格可以分", 1.4),
                        }
                    }
                }
                Btn::Tidy(Area::Bag) => {
                    items::tidy(&mut inv.bag.s[HOT..]);
                    // 說明欄、選單講的那一格已經換成別的東西了
                    (inv.info, inv.menu) = (None, None);
                }
                Btn::Tidy(Area::Chest) => {
                    if let Some(c) = chest_at.filter(|_| inv.reveal.is_none())
                        && let Some(ch) = g.world.chest_mut(c[0], c[1], c[2])
                    {
                        items::tidy(ch);
                        g.world.chest_changed(c[0], c[1], c[2]);
                    }
                }
                Btn::Stash => {
                    if let Some(c) = chest_at
                        && let Some(ch) = g.world.chest_mut(c[0], c[1], c[2])
                    {
                        let old = inv.home.filter(|h| h.0 == c).map(|h| h.1);
                        inv.home = Some((c, items::chest_home(&inv.bag, old)));
                        let (n, short) = items::chest_stash(&mut inv.bag, ch);
                        g.world.chest_changed(c[0], c[1], c[2]);
                        inv.show_hint(
                            match (n, short) {
                                (_, true) => "箱子滿了,有些放不進去".to_string(),
                                (0, _) => "背包裡沒有跟箱子一樣的東西".to_string(),
                                _ => format!("收進去 {n} 個"),
                            },
                            1.5,
                        );
                    }
                }
                Btn::TakeAll | Btn::PutAll => {
                    if let Some(c) = chest_at {
                        let Game { world, .. } = &mut g;
                        if let Some(ch) = world.chest_mut(c[0], c[1], c[2]) {
                            let old = inv.home.filter(|h| h.0 == c).map(|h| h.1);
                            let short = if b == Btn::TakeAll {
                                let short = items::chest_take_all(&mut inv.bag, ch, old.as_ref());
                                if !short && old.is_some() {
                                    inv.home = None; // 都拿回來了
                                }
                                short
                            } else {
                                inv.home = Some((c, items::chest_home(&inv.bag, old)));
                                items::chest_put_all(&mut inv.bag, ch)
                            };
                            world.chest_changed(c[0], c[1], c[2]);
                            if short {
                                inv.show_hint(if b == Btn::TakeAll { "背包滿了,有些拿不出來" } else { "箱子滿了,有些放不進去" }, 1.5);
                            }
                        }
                    }
                }
            }
        }
        Some(Hit::Job(h)) => jobs::press(h, &mut inv, &mut g, &me, &mut cursor),
        Some(Hit::Farm(h)) => crate::farmui::press(h, &mut inv),
        Some(Hit::Pet(h)) => crate::petui::press(h, &mut inv, &mut g.pets.pen(), &mut g.atlas, &mut window),
        Some(Hit::Map(h)) => crate::atlas::press(h, &mut inv, &mut g, &me, &mut window),
        Some(Hit::Shop(h)) => {
            let season = g.season();
            crate::market::press(h, &mut inv, &mut g.wallet.coins, season);
        }
        Some(Hit::Cat(hot, id)) => crate::creative::press(hot, id, &mut inv),
        Some(Hit::Talk(h)) => crate::talkui::press(h, &mut inv, &mut g, me.body.pos, &mut cursor, &mut exit),
        Some(Hit::Net(h)) => crate::netui::press(h, &mut inv, &mut g, &mut window),
        Some(Hit::Trash) => {
            let s = inv.trash;
            if !s.is_empty() {
                let left = inv.bag.give(s.id, s.n, s.g);
                inv.trash.n = left;
                if left > 0 {
                    inv.show_hint("背包滿了,垃圾桶裡的拿不完", 1.5);
                } else {
                    inv.trash = Slot::EMPTY;
                }
                inv.dirty = true;
            }
        }
        Some(Hit::Eq(k)) => {
            if k == gear::LEFT && g.worn.s[k].id == 0 {
                inv.show_hint(format!("把背包裡的燈籠拖到這裡,或按 {}", Act::Lamp.name()), 2.0);
            }
            inv.eq_sel = (g.worn.s[k].id != 0 && inv.eq_sel != Some(k)).then_some(k);
            inv.dirty = true;
        }
        Some(Hit::Craft(ri)) => {
            let r = &RECIPES[ri];
            // 裝備做出來時才擲稀有度和屬性
            let gg = if crate::gear::of(r.out.0).is_some() { crate::gear::roll(crate::gear::Src::Craft, &mut || g.rnd()) } else { 0 };
            if let Some(left) = items::craft(&mut inv.bag, r, gg) {
                if gg != 0 {
                    inv.toast(format!("做好了:{}", crate::gear::slot_name(r.out.0, gg)));
                } else {
                    inv.toast(format!("做好了:{}", items::recipe_title(r)));
                }
                if left > 0 {
                    let s = format!("背包滿了:{} ×{} 掉在腳邊", items::name(r.out.0), left);
                    inv.show_hint(s, 1.8);
                    g.drops.at_feet(me.body.pos, Slot { id: r.out.0, n: left, g: gg });
                }
                inv.dirty = true;
            }
        }
        _ => {}
    }
}

/// 面板重畫、快捷欄、提示、通知、手上的東西、拖曳的小圖
#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut inv: ResMut<Inv>,
    mut g: Game,
    me: Single<&Me>,
    icons: Res<Icons>,
    font: Res<UiFont>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    root: Single<(Entity, &mut Node, &mut BackgroundColor), (With<PanelRoot>, Without<Ghost>)>,
    mut ghost: Single<(&mut ImageNode, &mut Node, &mut Visibility), (With<Ghost>, Without<PanelRoot>, Without<Hand>, Without<HotIcon>)>,
    mut hand: Single<(&mut ImageNode, &mut UiTransform, &mut Visibility), (With<Hand>, Without<Ghost>, Without<HotIcon>)>,
    mut slots: Query<(&HotSlot, &mut BorderColor)>,
    mut icons_q: Query<(&HotIcon, &mut ImageNode), (Without<Ghost>, Without<Hand>)>,
    mut counts: Query<(&HotCount, &mut Text), (Without<HintText>, Without<HeldText>, Without<ToastText>)>,
    texts: (
        Single<&mut Text, (With<HintText>, Without<HeldText>, Without<ToastText>, Without<HotCount>)>,
        Single<&mut Text, (With<HeldText>, Without<HintText>, Without<ToastText>, Without<HotCount>)>,
        Single<&mut Text, (With<ToastText>, Without<HintText>, Without<HeldText>, Without<HotCount>)>,
    ),
) {
    let (mut hint, mut held, mut toast) = texts;
    let dt = time.delta_secs().min(0.1);
    inv.clock += dt;
    inv.ccd -= dt;

    // 打開的箱子被打破了、或走太遠了:關上
    if let Some(c) = inv.chest {
        let gone = !crate::block::is_chest(g.world.get(c[0], c[1], c[2]));
        let p = me.body.pos;
        let far = ((c[0] as f32 + 0.5 - p[0]).powi(2) + (c[1] as f32 + 0.5 - p[1] - 1.0).powi(2) + (c[2] as f32 + 0.5 - p[2]).powi(2)).sqrt() >= 8.0;
        if gone || far {
            inv.show_hint(if gone { "箱子被打破了" } else { "離箱子太遠了" }, 1.5);
            set_open(&mut inv, &mut cursor, false);
        }
    }

    // 寶箱一件一件打開:越稀有等越久,聲音也不一樣
    if let (Some(mut r), Some(c)) = (inv.reveal, inv.chest)
        && let Some(s) = g.world.chest_mut(c[0], c[1], c[2]).map(|s| *s)
    {
        let done = r.done();
        if let Some(b) = r.tick(&s, dt) {
            inv.dirty = true;
            g.sfx.play(match b {
                Beat::Step => Snd::Click,
                Beat::Open(4) => Snd::LevelUp,
                Beat::Open(3) => Snd::Chime,
                Beat::Open(_) => Snd::Pickup,
            });
        }
        inv.dirty |= r.done() != done;
        inv.reveal = Some(r);
    }

    // 寵物頁開著:每秒重畫一次(孵蛋的 %、寶寶長大)
    if inv.open && inv.page == Page::Pets && (inv.clock - dt).floor() != inv.clock.floor() {
        inv.dirty = true;
    }
    let (root_e, mut root_node, mut root_bg) = root.into_inner();
    root_node.display = if inv.open { Display::Flex } else { Display::None };
    root_bg.0 = theme::backdrop(inv.bright);
    if inv.dirty {
        inv.dirty = false;
        if inv.open {
            let chest = inv.chest.and_then(|c| g.world.chest_mut(c[0], c[1], c[2]).map(|s| *s));
            let eggs: Vec<crate::petui::EggRow> = if inv.page == Page::Pets {
                g.world
                    .eggs()
                    .into_iter()
                    .map(|((x, y, z), egg, v)| crate::petui::EggRow { egg, x, z, warm: g.torch_at(x, y, z) >= 12, pct: ((v * 100.0) as i32).min(99) })
                    .collect()
            } else {
                Vec::new()
            };
            draw_panel(&mut commands, root_e, &inv, chest.as_ref(), &icons, &font, &g, &eggs, me.body.pos);
        } else {
            commands.entity(root_e).despawn_children();
        }
    }

    // 快捷欄
    for (s, mut b) in &mut slots {
        *b = BorderColor::all(if s.0 == inv.sel { Color::WHITE } else { SLOT_EDGE });
    }
    let hot: [Slot; HOT] = std::array::from_fn(|i| {
        if inv.creative {
            Slot::new(inv.cinv[i], if inv.cinv[i] == 0 { 0 } else { 1 })
        } else {
            inv.bag.s[i]
        }
    });
    for (s, mut im) in &mut icons_q {
        let q = hot[s.0];
        *im = if q.is_empty() { ImageNode { color: Color::NONE, ..default() } } else { icon(&icons, q.id) };
    }
    for (s, mut t) in &mut counts {
        let q = hot[s.0];
        let txt = if q.n > 1 { format!("{}", q.n) } else { String::new() };
        if t.0 != txt {
            t.0 = txt;
        }
    }
    // 換手上的東西:名字和用途顯示 2.8 秒
    let h = inv.held();
    if h != inv.held_id {
        inv.held_id = h;
        inv.held_t = if h != 0 { 2.8 } else { 0.0 };
    }
    inv.held_t -= dt;
    let line = if inv.held_t > 0.0 && h != 0 && !inv.open {
        let how = items::how(h);
        if how.is_empty() { items::name(h).to_string() } else { format!("{}\n{}", items::name(h), how) }
    } else {
        String::new()
    };
    if held.0 != line {
        held.0 = line;
    }

    // 提示和通知
    inv.hint_t -= dt;
    let hs = if inv.hint_t > 0.0 { inv.hint.clone() } else { String::new() };
    if hint.0 != hs {
        hint.0 = hs;
    }
    for t in inv.toasts.iter_mut() {
        t.1 -= dt;
    }
    inv.toasts.retain(|t| t.1 > 0.0);
    let ts = inv.toasts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join("\n");
    if toast.0 != ts {
        toast.0 = ts;
    }

    // 拖曳中的小圖跟著滑鼠
    let (gim, gnode, gvis) = &mut *ghost;
    let dragging = inv.press.as_ref().filter(|p| p.moved).map(|p| (p.area, p.k));
    let gid = match dragging {
        Some((Area::Bag, k)) => inv.bag.s[k].id,
        Some((Area::Chest, k)) => inv.chest.and_then(|c| g.world.chest_mut(c[0], c[1], c[2]).map(|s| s[k].id)).unwrap_or(0),
        None => 0,
    };
    match (gid, window.cursor_position()) {
        (id, Some(c)) if id != 0 => {
            **gim = icon(&icons, id);
            gnode.left = px(c.x - 20.0);
            gnode.top = px(c.y - 20.0);
            **gvis = Visibility::Visible;
        }
        _ => **gvis = Visibility::Hidden,
    }

    // 右下角:手上的武器或工具,揮手時往下擺(拿方塊、素材、食物時不畫)
    inv.swing = (inv.swing - dt).max(0.0);
    let (him, htf, hvis) = &mut *hand;
    if let Some((wid, rot, off)) = jobs::cast_hand(&g.rpg).filter(|_| !inv.open) {
        // 放技能:手上換成職業的武器揮一下
        **him = icon(&icons, wid);
        htf.rotation = Rot2::degrees(rot);
        htf.translation = Val2::px(off.x, off.y);
        **hvis = Visibility::Visible;
    } else if !items::in_hand(h) || inv.open {
        **hvis = Visibility::Hidden;
    } else {
        **him = icon(&icons, h);
        let k = (inv.swing / 0.18 * std::f32::consts::PI).sin();
        htf.rotation = Rot2::degrees(-12.0 - 35.0 * k);
        htf.translation = Val2::px(-20.0 * k, 30.0 * k);
        **hvis = Visibility::Visible;
    }
}

/// 左下角:左手提的燈籠,走路時輕輕晃
pub fn left_hand(
    inv: Res<Inv>,
    worn: Res<gear::Worn>,
    icons: Res<Icons>,
    time: Res<Time>,
    me: Single<&Me>,
    mut hand: Single<(&mut ImageNode, &mut UiTransform, &mut Visibility), With<LeftHand>>,
    mut step: Local<f32>,
    mut shown: Local<Id>,
) {
    let (im, tf, vis) = &mut *hand;
    let id = inv.left(&worn);
    if id == 0 || inv.open {
        **vis = Visibility::Hidden;
        return;
    }
    if *shown != id {
        *shown = id;
        **im = icon(&icons, id);
    }
    let speed = me.body.vx.hypot(me.body.vz).min(8.0);
    *step = (*step + time.delta_secs() * (1.2 + speed)) % std::f32::consts::TAU;
    let k = 0.2 + speed / 8.0;
    tf.rotation = Rot2::degrees(step.sin() * 5.0 * k);
    tf.translation = Val2::px(0.0, step.cos() * 4.0 * k);
    **vis = Visibility::Visible;
}

/// Esc 選單開著、一個人玩:遊戲暫停(時間、怪物、天氣都停);連線時不停
pub fn pause(mut inv: ResMut<Inv>, net: Res<crate::mp::Net>, mut vt: ResMut<Time<Virtual>>) {
    let want = inv.open && inv.chest.is_none() && crate::farmui::esc_page(inv.page) && net.alone();
    if want != vt.is_paused() {
        if want {
            vt.pause();
        } else {
            vt.unpause();
        }
    }
    if inv.paused != want {
        inv.paused = want;
        inv.dirty = true;
    }
}
