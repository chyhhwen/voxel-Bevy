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

use crate::items::{self, Area, Bag, CHEST_SLOTS, HOT, Id, RECIPES, Slot};
use crate::jobs::{self, JobHit, Page};
use crate::{Game, Me, gear};

/// 每個物品的小圖(貼圖),和它是不是 32×32 的立體方塊
#[derive(Resource, Default)]
pub struct Icons {
    pub img: HashMap<Id, Handle<Image>>,
    pub cube: HashMap<Id, bool>,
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
    /// 說明欄在講背包第幾格
    pub info: Option<usize>,
    press: Option<Press>,
    /// 面板要重畫
    pub dirty: bool,
    hint: String,
    hint_t: f32,
    pub(crate) toasts: Vec<(String, f32)>,
    /// 換手上的東西時,快捷欄上面顯示名字和用途
    held_t: f32,
    held_id: Id,
    pick: (Id, u32, f32),
    /// 揮手的動畫(秒)
    pub swing: f32,
    clock: f32,
    pub craft_scroll: f32,
    pub scroll2: f32,
    /// 點了穿在身上的哪一格(說明欄改講它)
    pub eq_sel: Option<usize>,
    /// 創造模式:開著沒、自己的快捷欄、目錄上指著的物品、挖方塊的間隔
    pub creative: bool,
    /// Esc 選單開著、一個人玩:遊戲暫停中
    pub paused: bool,
    pub cinv: [Id; 6],
    pub info_id: Id,
    pub ccd: f32,
    /// 品種圖上點選的作物
    pub tree_sel: Option<usize>,
    /// 面板顯示背包還是職業頁
    pub page: Page,
    /// 重選派系:第一次按的時間(4 秒內再按一次才算)
    pub confirm_at: f32,
    /// 寵物頁:正在改名字(哪隻、打到一半的字)
    pub rename: Option<(u32, String)>,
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
}

impl Inv {
    pub fn new(bag: Bag, sel: usize) -> Self {
        Inv {
            bag,
            sel: sel.min(HOT - 1),
            open: false,
            chest: None,
            info: None,
            press: None,
            dirty: true,
            hint: String::new(),
            hint_t: 0.0,
            toasts: Vec::new(),
            held_t: 0.0,
            held_id: 0,
            pick: (0, 0, -9.0),
            swing: 0.0,
            clock: 0.0,
            craft_scroll: 0.0,
            scroll2: 0.0,
            eq_sel: None,
            paused: false,
            creative: false,
            cinv: crate::creative::CINV0,
            info_id: 0,
            ccd: 0.0,
            tree_sel: None,
            page: Page::Bag,
            confirm_at: -9.0,
            rename: None,
            free_arm: (0, -9.0),
            notes: Vec::new(),
            portrait: Handle::default(),
        }
    }
    pub fn clock_now(&self) -> f32 {
        self.clock
    }
    pub fn held(&self) -> Id {
        if self.creative { self.cinv[self.sel] } else { self.bag.s[self.sel].id }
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
    }
    /// 畫面上方的通知(最多四則)
    pub fn toast(&mut self, s: impl Into<String>) {
        self.toasts.push((s.into(), 2.8));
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
    /// 市集
    Shop(crate::market::ShopHit),
    /// 穿在身上的第幾格
    Eq(usize),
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
    Close,
    Equip,
    Unequip,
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

pub const GOLD: Color = Color::srgb(0.95, 0.78, 0.3);
pub const SLOT_BG: Color = Color::srgba(0.0, 0.0, 0.0, 0.45);
const SLOT_EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.18);
pub const DIM: Color = Color::srgba(1.0, 1.0, 1.0, 0.6);
pub const MISS: Color = Color::srgb(1.0, 0.45, 0.4);

/// 準心周圍、快捷欄、面板、拖曳中的小圖。setup 時呼叫一次。
/// 一顆心(外框)和裡面的紅色(半顆就一半寬)
#[derive(Component)]
pub struct Heart(pub usize);
#[derive(Component)]
pub struct HeartFill(pub usize);
pub const HEART_BG: Color = Color::srgb(0.227, 0.082, 0.125);
/// 最多幾顆心(滿級、派系都點滿也不到 25 顆)
pub const HEARTS: usize = 25;
pub const HEART_RED: Color = Color::srgb(0.886, 0.271, 0.361);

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
            // 等級、魔力、經驗(選了職業才有)
            jobs::spawn_bar(p, font);
            // 血量:一顆 2 點,升級會多,超過一排就換行;在快捷欄左上
            p.spawn(Node { width: px(442), column_gap: px(3), row_gap: px(3), flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|row| {
                for i in 0..HEARTS {
                    row.spawn((
                        Node { width: px(13), height: px(13), border_radius: BorderRadius::all(px(3)), overflow: Overflow::clip(), ..default() },
                        BackgroundColor(HEART_BG),
                        Outline::new(px(1), px(0), Color::srgba(0.0, 0.0, 0.0, 0.5)),
                        Heart(i),
                    ))
                    .with_children(|h| {
                        h.spawn((Node { width: percent(100), height: percent(100), ..default() }, BackgroundColor(HEART_RED), HeartFill(i)));
                    });
                }
            });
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
    // 面板(打開時才顯示,內容由 draw_panel 重畫)
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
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

/// 一格:小圖、數量
fn slot_node(p: &mut ChildSpawnerCommands, icons: &Icons, font: &UiFont, s: Slot, hit: Hit, gold: bool, on: bool, pick: bool, src: bool) {
    let edge = if on {
        Color::WHITE
    } else if pick {
        Color::srgb(0.55, 0.85, 1.0)
    } else if gold {
        GOLD
    } else {
        SLOT_EDGE
    };
    p.spawn((
        Node {
            width: px(46),
            height: px(46),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(SLOT_BG),
        BorderColor::all(edge),
        hit,
    ))
    .with_children(|c| {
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
                    TextShadow::default(),
                    Node { position_type: PositionType::Absolute, right: px(2), bottom: px(0), ..default() },
                ));
            }
        }
    });
}

fn button(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, b: Btn, on: bool) {
    p.spawn((
        Node {
            padding: UiRect::axes(px(10), px(4)),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(if on { Color::srgba(0.35, 0.55, 0.85, 0.9) } else { Color::srgba(1.0, 1.0, 1.0, 0.12) }),
        Hit::Btn(b),
    ))
    .with_children(|c| {
        c.spawn((Text::new(label), font.tf(13.0), TextColor(if on { Color::WHITE } else { DIM })));
    });
}

fn heading(p: &mut ChildSpawnerCommands, font: &UiFont, s: &str) {
    p.spawn((Text::new(s), font.tf(15.0), TextColor(Color::srgb(1.0, 0.92, 0.7))));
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

/// 一格穿在身上的(空的寫部位)
fn eq_slot(p: &mut ChildSpawnerCommands, inv: &Inv, worn: &gear::Worn, icons: &Icons, font: &UiFont, k: usize) {
    let q = worn.s[k];
    let on = inv.eq_sel == Some(k);
    let edge = if on {
        Color::WHITE
    } else if q.id != 0 && gear::of(q.id).is_some() {
        rarity_color(q.g)
    } else if q.id != 0 {
        Color::srgb(0.55, 0.85, 1.0)
    } else {
        SLOT_EDGE
    };
    p.spawn((
        Node {
            width: px(46),
            height: px(46),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.15, 0.13, 0.1, 0.9)),
        BorderColor::all(edge),
        Hit::Eq(k),
    ))
    .with_children(|c| {
        if q.id != 0 {
            c.spawn((icon(icons, q.id), Node { width: px(32), height: px(32), ..default() }));
        } else {
            c.spawn((Text::new(gear::PARTS[gear::EQ_PART[k]].s), font.tf(12.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.3))));
        }
    });
}

/// 背包左邊:自己的樣子(正面,跟著穿的盔甲和翅膀變),兩邊是穿在身上的 6 格,下面是加起來的屬性和套裝效果
fn body_pane(p: &mut ChildSpawnerCommands, inv: &Inv, worn: &gear::Worn, icons: &Icons, font: &UiFont) {
    p.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|r| {
        r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(10), ..default() }).with_children(|c| {
            for k in 0..3 {
                eq_slot(c, inv, worn, icons, font, k);
            }
        });
        r.spawn((
            ImageNode::new(inv.portrait.clone()),
            Node { width: px(220), height: px(230), border_radius: BorderRadius::all(px(8)), ..default() },
            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.05)),
        ));
        r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(10), ..default() }).with_children(|c| {
            for k in 3..6 {
                eq_slot(c, inv, worn, icons, font, k);
            }
        });
    });
    let l: Vec<String> = gear::STATS
        .iter()
        .filter(|&&k| worn.sum[k as usize] != 0)
        .map(|&k| {
            let e = worn.eff(k) as i32;
            format!("{} +{e}{}{}", gear::stat(k).n, gear::stat(k).u, if worn.sum[k as usize] > e { "(上限)" } else { "" })
        })
        .collect();
    let s = if l.is_empty() { "還沒穿裝備:合成或打怪拿到後,點它按「穿上」".to_string() } else { format!("裝備:{}", l.join(" · ")) };
    p.spawn((Text::new(s), font.tf(12.0), TextColor(DIM), Node { max_width: px(330), ..default() }));
    for line in set_lines(worn) {
        p.spawn((Text::new(line.0), font.tf(12.0), TextColor(if line.1 { GOLD } else { DIM }), Node { max_width: px(330), ..default() }));
    }
    if let Some(t) = crate::wings::worn_tier(worn) {
        let w = &crate::wings::TIERS[t];
        let up = if w.up > 0.0 { format!("最高離地 {} 格", w.up) } else { "能飛到最高處".into() };
        p.spawn((Text::new(format!("{}:連按兩下空白鍵起飛 · 速度 {} · {up}", w.n, w.speed)), font.tf(12.0), TextColor(Color::srgb(0.55, 0.85, 1.0)), Node { max_width: px(330), ..default() }));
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

fn rarity_color(g: u32) -> Color {
    let c = gear::RARITY[gear::rarity(g)].c;
    Color::srgb_u8(c[0], c[1], c[2])
}

/// 裝備的稀有度、部位和屬性(網頁版 gearHTML)
fn gear_lines(c: &mut ChildSpawnerCommands, font: &UiFont, id: Id, g: u32) {
    if let Some(t) = crate::wings::tier_of(id) {
        let w = &crate::wings::TIERS[t];
        let up = if w.up > 0.0 { format!("最高離地 {} 格", w.up) } else { "能飛到最高處".into() };
        c.spawn((Text::new(format!("翅膀 · 飾品 · 第 {} 級", t + 1)), font.tf(13.0), TextColor(Color::srgb(0.55, 0.85, 1.0))));
        c.spawn((Text::new(format!("飛行速度 {}\n{up}", w.speed)), font.tf(12.0)));
        return;
    }
    let Some((set, part)) = gear::of(id) else { return };
    c.spawn((Text::new(format!("{} · {}", gear::RARITY[gear::rarity(g)].n, gear::PARTS[part].s)), font.tf(13.0), TextColor(rarity_color(g))));
    let st: Vec<String> = gear::stats(id, g).into_iter().map(gear::stat_text).collect();
    c.spawn((Text::new(st.join("\n")), font.tf(12.0)));
    let k = gear::stat(gear::SETS[set].acc);
    c.spawn((
        Text::new(format!("{}套裝:3 件 {} +{}{} · 5 件 共 +{}{}", gear::SETS[set].n, k.n, gear::set_value(set, 3), k.u, gear::set_value(set, 5), k.u)),
        font.tf(12.0),
        TextColor(GOLD),
    ));
}

/// 背包第 i 格的說明(網頁版 drawItemInfo)
fn info_pane(p: &mut ChildSpawnerCommands, inv: &Inv, worn: &gear::Worn, season: usize, icons: &Icons, font: &UiFont) {
    if let Some(k) = inv.eq_sel
        && worn.s[k].id != 0
    {
        let q = worn.s[k];
        p.spawn(Node { column_gap: px(10), min_height: px(96), width: px(300), ..default() }).with_children(|r| {
            r.spawn((icon(icons, q.id), Node { width: px(48), height: px(48), flex_shrink: 0.0, ..default() }));
            r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), ..default() }).with_children(|c| {
                c.spawn((Text::new(items::name(q.id)), font.tf(15.0)));
                gear_lines(c, font, q.id, q.g);
                c.spawn(Node { column_gap: px(6), align_items: AlignItems::Center, ..default() }).with_children(|b| {
                    b.spawn((Text::new("穿在身上"), font.tf(13.0), TextColor(DIM)));
                    button(b, font, "脫下", Btn::Unequip, true);
                });
            });
        });
        return;
    }
    let s = inv.info.map(|i| inv.bag.s[i]).unwrap_or_default();
    p.spawn(Node { column_gap: px(10), min_height: px(96), width: px(300), ..default() }).with_children(|r| {
        if s.is_empty() {
            r.spawn((Text::new("滑鼠指著物品,看它的用途;按住拖曳可以搬到別格,用右鍵拖曳只搬一半"), font.tf(13.0), TextColor(DIM)));
            return;
        }
        r.spawn((icon(icons, s.id), Node { width: px(48), height: px(48), flex_shrink: 0.0, ..default() }));
        r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), ..default() }).with_children(|c| {
            let nm = if s.n > 1 { format!("{} ×{}", items::name(s.id), s.n) } else { items::name(s.id).to_string() };
            c.spawn((Text::new(nm), font.tf(15.0)));
            gear_lines(c, font, s.id, s.g);
            let how = items::how(s.id);
            if !how.is_empty() {
                c.spawn((Text::new(how), font.tf(12.0), TextColor(DIM)));
            }
            let sell = crate::market::sell_price(s.id, s.g, season);
            if sell > 0 {
                c.spawn((Text::new(format!("市集收購 {sell} 元")), font.tf(12.0), TextColor(DIM)));
            }
            c.spawn(Node { column_gap: px(6), flex_wrap: FlexWrap::Wrap, row_gap: px(4), ..default() }).with_children(|b| {
                if gear::part_of(s.id).is_some() {
                    button(b, font, "穿上", Btn::Equip, true);
                }
                if inv.info == Some(inv.sel) {
                    b.spawn((Text::new("正拿在手上"), font.tf(13.0), TextColor(DIM)));
                } else {
                    button(b, font, "拿在手上", Btn::Hold, true);
                }
                button(b, font, "丟出 1 個", Btn::Toss1, false);
                if s.n > 1 {
                    button(b, font, "整組丟出", Btn::TossAll, false);
                    button(b, font, "分一半", Btn::Split, false);
                }
            });
        });
    });
}

/// 合成卡片:做得出來的排前面,材料夠的白字、不夠的紅字(網頁版 drawCraft)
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
                BackgroundColor(if ok { Color::srgba(1.0, 1.0, 1.0, 0.1) } else { Color::srgba(1.0, 1.0, 1.0, 0.04) }),
            ))
            .with_children(|c| {
                c.spawn((icon(icons, r.out.0), Node { width: px(34), height: px(34), flex_shrink: 0.0, ..default() }));
                c.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, row_gap: px(2), ..default() }).with_children(|x| {
                    x.spawn((Text::new(items::recipe_title(r)), font.tf(14.0), TextColor(if ok { Color::WHITE } else { DIM })));
                    x.spawn(Node { column_gap: px(8), flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|g| {
                        for &(id, k) in &r.ins {
                            let have = inv.bag.count(id);
                            g.spawn(Node { column_gap: px(2), align_items: AlignItems::Center, ..default() }).with_children(|q| {
                                q.spawn((icon(icons, id), Node { width: px(16), height: px(16), ..default() }));
                                q.spawn((
                                    Text::new(format!("{} {}/{}", items::name(id), have, k)),
                                    font.tf(12.0),
                                    TextColor(if have >= k as u32 { DIM } else { MISS }),
                                ));
                            });
                        }
                    });
                });
                c.spawn((
                    Node { padding: UiRect::axes(px(12), px(5)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
                    BackgroundColor(if ok { Color::srgba(0.35, 0.55, 0.85, 0.95) } else { Color::srgba(1.0, 1.0, 1.0, 0.08) }),
                    Hit::Craft(ri),
                ))
                .with_children(|b| {
                    b.spawn((Text::new("做"), font.tf(14.0), TextColor(if ok { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.3) })));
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
) {
    let rpg = &g.rpg;
    commands.entity(root).despawn_children();
    let src = inv.press.as_ref().filter(|p| p.moved).map(|p| (p.area, p.k));
    commands.entity(root).with_children(|r| {
        r.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(16)),
                row_gap: px(10),
                border_radius: BorderRadius::all(px(10)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.08, 0.09, 0.12, 0.92)),
            Hit::Panel,
        ))
        .with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, column_gap: px(20), ..default() }).with_children(|t| {
                let title = match (inv.chest.is_some(), inv.page) {
                    (true, _) => "箱子",
                    (false, Page::Bag) if inv.creative => "創造模式 · 全部物品",
                    (false, Page::Bag) => "背包 · 金框的第一排是快捷欄",
                    (false, Page::Craft) => "合成 · 材料夠的排在前面",
                    (false, Page::Job | Page::PickJob | Page::PickFac) => "職業(J)",
                    (false, Page::Cook) => "料理",
                    (false, Page::Tree) => "品種圖",
                    (false, Page::Pets) => "寵物(P)· 點名字可以改名",
                    (false, Page::Shop) => "市集",
                    (false, Page::Talk(_)) => "村民",
                    (false, Page::Prog | Page::Menu | Page::Net) if inv.paused => "選單 · 遊戲暫停中",
                    (false, Page::Prog | Page::Menu | Page::Net) => "選單 · 連線中不會暫停",
                };
                heading(t, font, title);
                t.spawn(Node { column_gap: px(8), ..default() }).with_children(|b| {
                    if inv.chest.is_none() && !matches!(inv.page, Page::Talk(_)) {
                        crate::farmui::tabs(b, inv, font, rpg.job.is_some());
                    }
                    let close = if crate::farmui::esc_page(inv.page) { "回到遊戲(Esc)" } else { "關閉(Esc)" };
                    button(b, font, close, Btn::Close, false);
                });
            });
            if inv.chest.is_none() && inv.page == Page::Pets {
                crate::petui::panel(p, inv, &g.pets, g.clock.day, eggs, icons, font);
                return;
            }
            if inv.chest.is_none() {
                match inv.page {
                    Page::Talk(i) => return crate::talkui::talk_panel(p, inv, g, i, font),
                    Page::Prog => return crate::talkui::prog_panel(p, inv, g, font),
                    Page::Menu => return crate::talkui::menu_panel(p, g, font),
                    Page::Net => return crate::netui::panel(p, g, font),
                    _ => {}
                }
            }
            if inv.chest.is_none() && inv.page == Page::Shop {
                crate::market::panel(p, inv, &g.farm, g.wallet.coins, g.season(), icons, font);
                return;
            }
            if inv.chest.is_none() && matches!(inv.page, Page::Cook | Page::Tree) {
                crate::farmui::panel(p, inv, &g.farm, icons, font);
                return;
            }
            if inv.chest.is_none() && inv.page == Page::Craft {
                craft_list(p, inv, icons, font);
                return;
            }
            if inv.chest.is_none() && inv.page != Page::Bag {
                jobs::panel(p, inv, rpg, font);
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
                            heading(c, font, &format!("箱子  放了 {used} / {CHEST_SLOTS} 格"));
                            grid(c, |g| {
                                for (k, &q) in ch.iter().enumerate() {
                                    slot_node(g, icons, font, q, Hit::Slot(Area::Chest, k), false, false, false, src == Some((Area::Chest, k)));
                                }
                            });
                            c.spawn(Node { column_gap: px(8), ..default() }).with_children(|b| {
                                button(b, font, "全部拿出來", Btn::TakeAll, true);
                                button(b, font, "全部放進箱子", Btn::PutAll, true);
                            });
                        });
                        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), ..default() }).with_children(|c| {
                            heading(c, font, "背包");
                            grid(c, |g| {
                                for (j, &q) in inv.bag.s.iter().enumerate() {
                                    let s = src == Some((Area::Bag, j));
                                    slot_node(g, icons, font, q, Hit::Slot(Area::Bag, j), j < HOT, j == inv.sel, false, s);
                                }
                            });
                        });
                    });
                    p.spawn((Text::new("點一下:整組搬到另一邊 · 拖曳:放到想要的格子 · 拖到面板外面:丟出去"), font.tf(13.0), TextColor(DIM)));
                }
                None => {
                    // 左邊:自己和穿在身上的;右邊:背包和說明(合成在「合成」分頁)
                    p.spawn(Node { column_gap: px(24), ..default() }).with_children(|cols| {
                        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(10), width: px(340), ..default() }).with_children(|c| {
                            body_pane(c, inv, &g.worn, icons, font);
                        });
                        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(12), ..default() }).with_children(|c| {
                            grid(c, |g| {
                                for (i, &q) in inv.bag.s.iter().enumerate() {
                                    let s = src == Some((Area::Bag, i));
                                    slot_node(g, icons, font, q, Hit::Slot(Area::Bag, i), i < HOT, i == inv.sel, inv.info == Some(i), s);
                                }
                            });
                            info_pane(c, inv, &g.worn, g.season(), icons, font);
                        });
                    });
                }
            }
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
        return; // 正在改寵物的名字:鍵盤給名字用
    }
    // P:寵物頁
    if keys.just_pressed(KeyCode::KeyP) && !g.health.dead {
        if inv.open && inv.chest.is_none() && inv.page == Page::Pets {
            set_open(&mut inv, &mut cursor, false);
        } else {
            jobs::open_page(&mut inv, &mut cursor, Page::Pets);
            inv.chest = None;
        }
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
    let toggle = keys.just_pressed(KeyCode::KeyI) || keys.just_pressed(KeyCode::Tab);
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
    if keys.just_pressed(KeyCode::KeyJ) && !g.health.dead {
        let want = if g.rpg.job.is_none() { Page::PickJob } else { Page::Job };
        if inv.open && inv.chest.is_none() && matches!(inv.page, Page::Job | Page::PickJob | Page::PickFac) {
            set_open(&mut inv, &mut cursor, false);
        } else {
            jobs::open_page(&mut inv, &mut cursor, want);
            inv.chest = None;
        }
    }
    if keys.just_pressed(KeyCode::KeyQ) {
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
    if !open {
        inv.chest = None;
        inv.page = Page::Bag;
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    } else {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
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
) {
    if !inv.open {
        return;
    }
    let Some(p) = window.physical_cursor_position() else { return };
    let (hit, on_panel) = hit_at(&hits, p);
    let chest_at = inv.chest;

    // 捲動合成列表
    if scroll.delta.y.abs() > 0.0 {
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
    if (down_l || down_r)
        && let Some(Hit::Slot(area, k)) = hit
    {
        inv.press = Some(Press { area, k, at: p, moved: false, half: down_r });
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
                } else if !on_panel && !pr.half {
                    throw_slot(&mut inv, &mut g, &me, i, true);
                }
            }
            Some(c) => {
                let Some(ch) = world.chest_mut(c[0], c[1], c[2]) else { return };
                let Inv { bag, .. } = &mut *inv;
                let mut toss: Option<Slot> = None;
                let mut note = None;
                if !pr.moved {
                    note = items::chest_tap(bag, ch, pr.area, pr.k);
                } else if let Some(Hit::Slot(dst, j)) = hit {
                    items::chest_drag(bag, ch, pr.area, pr.k, dst, j);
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
            match b {
                Btn::Close => set_open(&mut inv, &mut cursor, false),
                Btn::Equip => {
                    if let Some(i) = inv.info {
                        let Game { worn, rpg, .. } = &mut g;
                        if let Some(k) = worn.equip(&mut inv.bag, i, None) {
                            rpg.gear = worn.effs();
                            let q = worn.s[k];
                            inv.toast(format!("穿上了 {}", gear::slot_name(q.id, q.g)));
                        }
                    }
                }
                Btn::Unequip => {
                    if let Some(k) = inv.eq_sel {
                        let Game { worn, rpg, .. } = &mut g;
                        let q = worn.s[k];
                        match worn.unequip(&mut inv.bag, k) {
                            Some(j) => {
                                rpg.gear = worn.effs();
                                inv.eq_sel = None;
                                inv.info = Some(j);
                                inv.toast(format!("脫下了 {}", gear::slot_name(q.id, q.g)));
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
                Btn::TakeAll | Btn::PutAll => {
                    if let Some(c) = chest_at {
                        let Game { world, .. } = &mut g;
                        if let Some(ch) = world.chest_mut(c[0], c[1], c[2]) {
                            let short = if b == Btn::TakeAll {
                                items::chest_take_all(&mut inv.bag, ch)
                            } else {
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
        Some(Hit::Pet(h)) => crate::petui::press(h, &mut inv, &mut g.pets.pen(), &mut window),
        Some(Hit::Shop(h)) => {
            let season = g.season();
            crate::market::press(h, &mut inv, &mut g.wallet.coins, season);
        }
        Some(Hit::Cat(hot, id)) => crate::creative::press(hot, id, &mut inv),
        Some(Hit::Talk(h)) => crate::talkui::press(h, &mut inv, &mut g, me.body.pos, &mut cursor, &mut exit),
        Some(Hit::Net(h)) => crate::netui::press(h, &mut inv, &mut g, &mut window),
        Some(Hit::Eq(k)) => {
            inv.eq_sel = (g.worn.s[k].id != 0).then_some(k);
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
    root: Single<(Entity, &mut Node), (With<PanelRoot>, Without<Ghost>)>,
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

    // 寵物頁開著:每秒重畫一次(孵蛋的 %、寶寶長大)
    if inv.open && inv.page == Page::Pets && (inv.clock - dt).floor() != inv.clock.floor() {
        inv.dirty = true;
    }
    let (root_e, mut root_node) = root.into_inner();
    root_node.display = if inv.open { Display::Flex } else { Display::None };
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
            draw_panel(&mut commands, root_e, &inv, chest.as_ref(), &icons, &font, &g, &eggs);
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

    // 右下角:手上的東西,揮手時往下擺
    inv.swing = (inv.swing - dt).max(0.0);
    let (him, htf, hvis) = &mut *hand;
    if let Some((wid, rot, off)) = jobs::cast_hand(&g.rpg).filter(|_| !inv.open) {
        // 放技能:手上換成職業的武器揮一下
        **him = icon(&icons, wid);
        htf.rotation = Rot2::degrees(rot);
        htf.translation = Val2::px(off.x, off.y);
        **hvis = Visibility::Visible;
    } else if h == 0 || inv.open {
        **hvis = Visibility::Hidden;
    } else {
        **him = icon(&icons, h);
        let k = (inv.swing / 0.18 * std::f32::consts::PI).sin();
        htf.rotation = Rot2::degrees(-12.0 - 35.0 * k);
        htf.translation = Val2::px(-20.0 * k, 30.0 * k);
        **hvis = Visibility::Visible;
    }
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
