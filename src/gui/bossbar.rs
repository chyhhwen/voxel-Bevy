//! Boss 血條:打 Boss 的時候畫在畫面最上面中間(名字、一條血、血量數字)。
//! 48 格內有活著的 Boss 才出現(從叫出來到打倒),離太遠先藏起來。
//! 血量剩不到一半(Boss 變強的時候)血條變深紅;血量往上跑(Boss 在回血)外框閃綠光。
//! 連線的客人收到的怪物也有血量,所以客人看到的是同一條。

use bevy::prelude::*;

use crate::Me;
use crate::mobs::{self, Mob};
use crate::ui::UiFont;

/// 離 Boss 幾格內才顯示
pub const NEAR: f32 = 48.0;
/// 名字加血條佔掉畫面最上面幾像素(Boss 頭上的名字進到這裡就不畫)
pub const TOP_H: f32 = 64.0;
/// 血條寬(像素)
const W: f32 = 420.0;
const NAME: Color = Color::srgb(1.0, 0.8, 0.28);
const RED: Color = Color::srgb(0.86, 0.2, 0.22);
const DEEP: Color = Color::srgb(0.5, 0.03, 0.08);
const BACK: Color = Color::srgba(0.0, 0.0, 0.0, 0.55);
const EDGE: Color = Color::srgba(0.0, 0.0, 0.0, 0.8);
const GLOW: Color = Color::srgb(0.35, 0.95, 0.45);
/// 回一次血,外框亮幾秒
const GLOW_T: f32 = 0.8;

/// 整條(名字 + 血條),沒有 Boss 時藏起來
#[derive(Component)]
pub struct BossBar;
#[derive(Component)]
pub struct BossName;
/// 血條的框(回血時框變綠)
#[derive(Component)]
pub struct BossFrame;
#[derive(Component)]
pub struct BossFill;
#[derive(Component)]
pub struct BossNum;

/// 上一幀看到的 Boss 和牠的血,用來看出「在回血」
#[derive(Resource, Default)]
pub struct Seen {
    id: Option<u32>,
    hp: i32,
    glow: f32,
}

impl Seen {
    /// 這一幀看到 id 這隻 Boss 有 hp 點血:同一隻、血變多就亮外框。回傳外框還要亮多久(0 = 不亮)
    pub fn step(&mut self, boss: Option<(u32, i32)>, h: f32) -> f32 {
        self.glow = (self.glow - h).max(0.0);
        match boss {
            Some((id, hp)) => {
                if self.id == Some(id) && hp > self.hp {
                    self.glow = GLOW_T;
                }
                if self.id != Some(id) {
                    self.glow = 0.0;
                }
                self.id = Some(id);
                self.hp = hp;
            }
            None => *self = Seen::default(),
        }
        self.glow
    }
}

/// 血條要畫多長(0..1)、要不要變深紅(剩不到一半)
pub fn look(hp: i32, mx: i32) -> (f32, bool) {
    let mx = mx.max(1);
    ((hp.max(0) as f32 / mx as f32).clamp(0.0, 1.0), hp * 2 < mx)
}

pub fn spawn(commands: &mut Commands, font: &UiFont) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: px(10),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(3),
                ..default()
            },
            Visibility::Hidden,
            BossBar,
        ))
        .with_children(|p| {
            p.spawn((Text::new(""), font.tf(18.0), TextColor(NAME), crate::theme::shadow(), BossName));
            p.spawn((
                Node {
                    width: px(W),
                    height: px(18),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(4)),
                    overflow: Overflow::clip(),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(BACK),
                BorderColor::all(EDGE),
                BossFrame,
            ))
            .with_children(|f| {
                f.spawn((
                    Node { position_type: PositionType::Absolute, left: px(0), top: px(0), width: percent(100), height: percent(100), ..default() },
                    BackgroundColor(RED),
                    BossFill,
                ));
                f.spawn((Text::new(""), font.tf(12.0), crate::theme::shadow(), BossNum));
            });
        });
}

/// 每幀:找 48 格內最近的 Boss,更新名字、血條長度和顏色、數字、回血的綠框
#[allow(clippy::type_complexity)]
pub fn update(
    time: Res<Time>,
    mut seen: ResMut<Seen>,
    me: Single<&GlobalTransform, With<Me>>,
    mob_q: Query<&Mob>,
    mut bar: Single<&mut Visibility, With<BossBar>>,
    mut name: Single<&mut Text, (With<BossName>, Without<BossNum>)>,
    mut num: Single<&mut Text, (With<BossNum>, Without<BossName>)>,
    mut fill: Single<(&mut Node, &mut BackgroundColor), (With<BossFill>, Without<BossFrame>)>,
    mut frame: Single<&mut BorderColor, With<BossFrame>>,
    mut toast: Single<&mut Node, (With<crate::ui::ToastRow>, Without<BossFill>)>,
    mut hint: Single<&mut Node, (With<crate::ui::HintRow>, Without<BossFill>, Without<crate::ui::ToastRow>)>,
    inv: Res<crate::ui::Inv>,
) {
    let mut list: Vec<&Mob> = mob_q.iter().collect();
    list.sort_by_key(|m| m.id);
    let p = me.translation().to_array();
    // 出場的時候先不出來,落地之後再從空的填滿
    let boss = mobs::boss_near(list.iter().copied(), p, NEAR).filter(|m| crate::entrance::bar(m.en).is_some());
    let glow = seen.step(boss.map(|m| (m.id, m.hp)), time.delta_secs());
    let show = boss.is_some();
    // 上方的通知往下挪,不要壓在血條上;面板開著時放到最下面,不擋面板上的按鈕
    let (top, bottom) = if inv.open { (auto(), px(4)) } else if show { (px(TOP_H), auto()) } else { (px(14), auto()) };
    if (toast.top, toast.bottom) != (top, bottom) {
        (toast.top, toast.bottom) = (top, bottom);
    }
    // 準心下面的提示也一樣,放在通知上面
    let (top, bottom) = if inv.open { (auto(), px(42)) } else { (percent(66), auto()) };
    if (hint.top, hint.bottom) != (top, bottom) {
        (hint.top, hint.bottom) = (top, bottom);
    }
    let vis = if show { Visibility::Inherited } else { Visibility::Hidden };
    if **bar != vis {
        **bar = vis;
    }
    let Some(m) = boss else { return };
    let (f, deep) = look(m.hp, m.mx);
    let n = m.name();
    if name.0 != n {
        name.0 = n;
    }
    let s = format!("{} / {}", m.hp.max(0), m.mx);
    if num.0 != s {
        num.0 = s;
    }
    let (node, bg) = &mut *fill;
    node.width = percent(f * crate::entrance::bar(m.en).unwrap_or(1.0) * 100.0);
    bg.0 = if deep { DEEP } else { RED };
    **frame = BorderColor::all(if glow > 0.0 { GLOW.with_alpha(0.4 + 0.6 * (glow / GLOW_T)) } else { EDGE });
}
