//! 面板的樣子:白色半透明面板、灰字,旁邊一排圓形按鈕(選到的是金色)。
//! 面板裡的顏色都從這裡拿;站在雪地、沙地這種很亮的地方,面板和背景會稍微變灰,字才看得清楚。
//! 準心、快捷欄、血量這些疊在世界上的字不在面板裡,還是原本的深色樣子。

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use bevy::prelude::*;

/// 主要的字
pub const INK: Color = Color::srgb(0.2, 0.21, 0.24);
/// 次要的字(說明、提示)
pub const DIM: Color = Color::srgba(0.2, 0.21, 0.24, 0.66);
/// 很淡的字(空格子寫的部位、做不出來的)
pub const FAINT: Color = Color::srgba(0.2, 0.21, 0.24, 0.32);
/// 標題、套裝效果、金幣這類重點
pub const GOLD: Color = Color::srgb(0.7, 0.48, 0.05);
/// 翅膀、選到的格子
pub const BLUE: Color = Color::srgb(0.16, 0.45, 0.78);
/// 不夠、壞消息
pub const MISS: Color = Color::srgb(0.82, 0.22, 0.18);
/// 好消息、做得到
pub const OK: Color = Color::srgb(0.18, 0.58, 0.26);
/// 金色按鈕(選到的分頁、主要的按鈕)和它上面的白字
pub const ACCENT: Color = Color::srgb(0.93, 0.66, 0.14);
pub const ON_ACCENT: Color = Color::WHITE;
/// 一般按鈕
pub const BTN: Color = Color::srgba(0.2, 0.22, 0.26, 0.1);
/// 按不了的按鈕
pub const BTN_OFF: Color = Color::srgba(0.2, 0.22, 0.26, 0.04);
/// 格子的底和框
pub const WELL: Color = Color::srgba(0.2, 0.22, 0.26, 0.09);
pub const EDGE: Color = Color::srgba(0.2, 0.22, 0.26, 0.22);
/// 一張卡片、一列的底(在面板上再淡一層)
pub const CARD: Color = Color::srgba(1.0, 1.0, 1.0, 0.6);
/// 細線、分隔線
pub const LINE: Color = Color::srgba(0.2, 0.22, 0.26, 0.35);

/// 介面是照這麼大的視窗排的;視窗比它大、比它小,字、按鈕、面板都跟著變(最小六成)
pub const BASE: Vec2 = Vec2::new(1280.0, 720.0);
pub fn scale(win: Vec2) -> f32 {
    // 一段一段的(每段 5%),拖視窗的邊時字不會每一格都重畫
    ((win / BASE).min_element() * 20.0).floor().clamp(12.0, 80.0) / 20.0
}
static NOW: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0
/// 照視窗的大小乘上設定頁的「介面大小」。調得比較大、打開的面板放不下時,那一頁縮到剛好放得下。
/// 按著滑鼠時先不變:正在拖「介面大小」那條,條自己不能跑掉
pub fn fit(
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    (view, inv, mouse, stage): (Res<crate::view::View>, Res<crate::ui::Inv>, Res<ButtonInput<MouseButton>>, Res<crate::title::Stage>),
    root: Query<&Children, With<crate::ui::PanelRoot>>,
    nodes: Query<&ComputedNode>,
    mut ui: ResMut<UiScale>,
) {
    if inv.open && mouse.pressed(MouseButton::Left) {
        return;
    }
    let win = window.size();
    let need = root.iter().flatten().filter(|_| inv.open).find_map(|&e| nodes.get(e).ok()).map_or(Vec2::ZERO, |n| n.size * n.inverse_scale_factor);
    // 主畫面本來就排得滿滿的:可以縮小,不放大
    let size = if *stage == crate::title::Stage::Play { view.size } else { view.size.min(100) };
    let k = sized(win, size, need);
    if ui.0 != k {
        ui.0 = k;
    }
    NOW.store(k.to_bits(), Relaxed);
}
/// size:設定頁的百分比;need:打開的面板多大(沒開是 0)
pub fn sized(win: Vec2, size: i32, need: Vec2) -> f32 {
    let base = scale(win);
    let most = if need.min_element() > 0.0 { (win / (need + 12.0)).min_element().max(base) } else { f32::MAX };
    ((base * size as f32 / 100.0).min(most) * 20.0 + 0.001).floor().max(10.0) / 20.0
}
/// 畫面上的一點(world_to_viewport、滑鼠)換成介面的座標
pub fn on_ui(at: Vec2) -> Vec2 {
    at / f32::from_bits(NOW.load(Relaxed))
}

/// 頭上的名字放在其他介面後面,不要蓋到小地圖和提示
pub const BEHIND: GlobalZIndex = GlobalZIndex(-1);

/// 疊在世界上的字的影子(Bevy 預設的偏 4 點,介面放大後像印了兩次)
pub fn shadow() -> TextShadow {
    TextShadow { offset: Vec2::splat(1.5), ..default() }
}

/// 面板的底:一般是很白的半透明,越亮的地方越灰(bright 0..1)
pub fn panel(bright: f32) -> Color {
    let k = bright.clamp(0.0, 1.0);
    let v = 0.97 - 0.15 * k;
    Color::srgba(v, v + 0.004, v + 0.01, 0.88 + 0.06 * k)
}

/// 面板後面整個畫面蓋的一層:一般是淡淡的白(像參考圖那樣霧霧的),很亮的地方改成淡淡的灰,讓面板浮出來
pub fn backdrop(bright: f32) -> Color {
    let k = bright.clamp(0.0, 1.0);
    let v = 0.95 - 0.7 * k;
    Color::srgba(v, v, v + 0.02, 0.18 + 0.1 * k)
}

/// 每半秒看一次腳下附近的方塊和天色,算出畫面有多亮(0 一般 · 1 雪地大白天),放在 Inv.bright;
/// 腳下附近是雪、冰、沙、白牆的比例(下雪再加一些),乘上白天的亮度。變化夠大才讓面板重畫
pub fn bright(
    time: Res<Time<Real>>,
    mut t: Local<f32>,
    world: Res<crate::world::World>,
    clock: Res<crate::Clock>,
    me: Query<&crate::Me>,
    mut inv: ResMut<crate::ui::Inv>,
) {
    *t -= time.delta_secs();
    if *t > 0.0 {
        return;
    }
    *t = 0.5;
    let Ok(me) = me.single() else { return };
    let [x, y, z] = me.body.pos.map(|v| v.floor() as i32);
    let mut white = 0;
    let mut all = 0;
    for dz in -3..=3 {
        for dx in -3..=3 {
            // 往下找第一塊不是空氣的(最多 6 格)
            for dy in 0..6 {
                let id = world.get(x + dx, y - dy, z + dz);
                if id != crate::block::AIR {
                    all += 1;
                    if is_white(id) {
                        white += 1;
                    }
                    break;
                }
            }
        }
    }
    let ground = if all == 0 { 0.0 } else { white as f32 / all as f32 };
    let v = brightness(ground, clock.weather == crate::weather::SNOW, crate::sun_now(clock.tod).1);
    if (v - inv.bright).abs() > 0.12 {
        inv.bright = v;
        if inv.open {
            inv.dirty = true;
        }
    }
}

/// 腳下白色方塊的比例、有沒有在下雪、白天的亮度(0..1)→ 畫面有多亮
pub fn brightness(white: f32, snowing: bool, day: f32) -> f32 {
    ((white + if snowing { 0.35 } else { 0.0 }).min(1.0) * day).clamp(0.0, 1.0)
}

fn is_white(id: u8) -> bool {
    use crate::block::*;
    matches!(id, SNOWB | ICE | SAND | PLASTER)
}

// ---- 圓形按鈕上的小圖(16×16,自己畫的單色圖)----

pub const G_BACK: usize = 0;
pub const G_BAG: usize = 1;
pub const G_CRAFT: usize = 2;
pub const G_COOK: usize = 3;
pub const G_TREE: usize = 4;
pub const G_PETS: usize = 5;
pub const G_SHOP: usize = 6;
pub const G_JOB: usize = 7;
pub const G_MENU: usize = 8;
pub const G_PROG: usize = 9;
pub const G_NET: usize = 10;
pub const G_FISH: usize = 11;

const GLYPHS: [[&str; 16]; 12] = [
    // 返回(箭頭)
    [
        "................", "................", "................", "......#.........", ".....##.........", "....###.........", "...############.", "..#############.",
        "..#############.", "...############.", "....###.........", ".....##.........", "......#.........", "................", "................", "................",
    ],
    // 背包
    [
        "................", "......####......", ".....#....#.....", ".....#....#.....", "...##########...", "..############..", "..############..", "..####....####..",
        "..####....####..", "..############..", "..############..", "..############..", "..############..", "...##########...", "................", "................",
    ],
    // 鎚子(合成)
    [
        "................", "...#######......", "..#########.....", "..##########....", "..#########.....", "...######.......", ".......###......", "........###.....",
        ".........###....", "..........###...", "...........###..", "............###.", ".............##.", "................", "................", "................",
    ],
    // 鍋子(料理)
    [
        "................", ".....#...#......", "......#...#.....", ".....#...#......", "................", "...##########...", ".##############.", "..############..",
        "..############..", "..############..", "..############..", "...##########...", "....########....", "................", "................", "................",
    ],
    // 芽(品種圖)
    [
        "................", "..####....####..", ".######..######.", ".#######.######.", "..######.#####..", "...#####.####...", "......#..#......", ".......##.......",
        ".......##.......", ".......##.......", ".......##.......", "....########....", "...##########...", "................", "................", "................",
    ],
    // 腳印(寵物)
    [
        "................", "....##....##....", "...####..####...", "...####..####...", "....##....##....", ".##..........##.", "####........####", ".##...####...##.",
        "....########....", "...##########...", "...##########...", "....########....", ".....##..##.....", "................", "................", "................",
    ],
    // 錢幣(市集)
    [
        "................", ".....######.....", "...##########...", "..###......###..", "..##..####..##..", ".###.##..##.###.", ".###.##.....###.", ".###.##.....###.",
        ".###.##..##.###.", "..##..####..##..", "..###......###..", "...##########...", ".....######.....", "................", "................", "................",
    ],
    // 劍(職業)
    [
        "................", ".............##.", "............###.", "...........###..", "..........###...", ".........###....", "........###.....", "...#...###......",
        "....#.###.......", ".....###........", "....##.##.......", "...##...#.......", "..##............", ".##.............", "................", "................",
    ],
    // 齒輪(設定)
    [
        "................", ".......##.......", "...##..##..##...", "...##########...", "....########....", "..####....####..", ".####......####.", "..###......###..",
        "..###......###..", ".####......####.", "..####....####..", "....########....", "...##########...", "...##..##..##...", ".......##.......", "................",
    ],
    // 星星(成就)
    [
        "................", ".......##.......", ".......##.......", "......####......", "......####......", ".##############.", "..############..", "...##########...",
        "....########....", "....########....", "...####..####...", "...###....###...", "..##........##..", "................", "................", "................",
    ],
    // 地球(連線)
    [
        "................", ".....######.....", "...##..##..##...", "..#...#..#...#..", ".#....#..#....#.", ".##############.", ".#...#....#...#.", ".#...#....#...#.",
        ".#...#....#...#.", ".##############.", ".#....#..#....#.", "..#...#..#...#..", "...##..##..##...", ".....######.....", "................", "................",
    ],
    // 魚(魚圖鑑)
    [
        "................", "................", "................", "......#####.....", ".#..#########...", ".##.##########..", ".######.######..", ".#####.####..##.",
        ".#####.####..##.", ".######.#######.", ".##.##########..", ".#..#########...", "......#####.....", "................", "................", "................",
    ],
];

/// 第 k 個小圖:白色,用 ImageNode 的顏色染成灰色或白色
pub fn glyph(k: usize) -> crate::icons::Icon {
    let mut rgba = vec![0u8; 16 * 16 * 4];
    for (y, row) in GLYPHS[k].iter().enumerate() {
        for (x, ch) in row.bytes().enumerate().take(16) {
            if ch == b'#' {
                let i = (y * 16 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    crate::icons::Icon { size: 16, rgba }
}
pub const GLYPH_COUNT: usize = GLYPHS.len();

// ---- 共用的小零件 ----

use crate::ui::{Hit, Icons, UiFont};

/// 旁邊那排的一顆圓形按鈕:圓圈裡一個小圖,下面一行小字。選到的是金色、圖變白
pub fn round(p: &mut ChildSpawnerCommands, icons: &Icons, font: &UiFont, glyph: usize, label: &str, on: bool, hit: Hit) {
    p.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(1), ..default() }, hit))
        .with_children(|c| {
            c.spawn((
                Node {
                    width: px(44),
                    height: px(44),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::MAX,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(if on { ACCENT } else { Color::srgba(1.0, 1.0, 1.0, 0.92) }),
                BorderColor::all(if on { Color::srgb(0.98, 0.84, 0.45) } else { EDGE }),
                BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.18), px(0), px(2), px(0), px(4)),
            ))
            .with_children(|b| {
                let mut im = ImageNode::new(icons.glyph[glyph].clone());
                im.color = if on { ON_ACCENT } else { Color::srgb(0.42, 0.44, 0.48) };
                b.spawn((im, Node { width: px(24), height: px(24), ..default() }));
            });
            c.spawn((
                Text::new(label),
                font.tf(14.0),
                TextColor(if on { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.92) }),
                TextShadow { offset: Vec2::new(1.0, 1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.6) },
            ));
        });
}

/// 面板上方置中的標題和下面一條細線
pub fn title(p: &mut ChildSpawnerCommands, font: &UiFont, s: &str) {
    p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(6), ..default() }).with_children(|c| {
        c.spawn((Text::new(s), font.tf(20.0), TextColor(INK)));
        c.spawn((Node { width: percent(100), height: px(1), ..default() }, BackgroundColor(LINE)));
    });
}

/// 小標題(灰,前面一條金色短線)
pub fn heading(p: &mut ChildSpawnerCommands, font: &UiFont, s: &str) {
    p.spawn(Node { column_gap: px(6), align_items: AlignItems::Center, ..default() }).with_children(|c| {
        c.spawn((Node { width: px(3), height: px(14), ..default() }, BackgroundColor(ACCENT)));
        c.spawn((Text::new(s), font.tf(17.0), TextColor(INK)));
    });
}

/// 一顆長方形的按鈕。main:金色(主要的),不然是淡灰
pub fn button(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, hit: Hit, main: bool) {
    press(p, font, label, hit, if main { ACCENT } else { BTN }, if main { ON_ACCENT } else { INK });
}
/// 按了會做事、但現在做不到的時候變淡(材料不夠、錢不夠)
pub fn go(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, hit: Hit, ok: bool) {
    press(p, font, label, hit, if ok { ACCENT } else { BTN_OFF }, if ok { ON_ACCENT } else { FAINT });
}
/// 按鈕最矮多高、字多大:全部的按鈕都一樣
pub const BTN_H: f32 = 38.0;
fn press(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, hit: Hit, bg: Color, ink: Color) {
    p.spawn((
        Node {
            height: px(BTN_H),
            min_width: px(BTN_H),
            padding: UiRect::axes(px(14), px(0)),
            border_radius: BorderRadius::all(px(8)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(bg),
        hit,
    ))
    .with_children(|c| {
        c.spawn((Text::new(label), font.tf(16.0), TextColor(ink)));
    });
}

/// 從 a 到 b 的一條細線(在 position: relative 的框裡,座標是像素),兩頭各一個小圓點
pub fn wire(p: &mut ChildSpawnerCommands, a: Vec2, b: Vec2) {
    let d = b - a;
    let len = d.length();
    let mid = (a + b) * 0.5;
    p.spawn((
        Node { position_type: PositionType::Absolute, left: px(mid.x - len * 0.5), top: px(mid.y - 0.5), width: px(len), height: px(1), ..default() },
        UiTransform::from_rotation(Rot2::radians(d.y.atan2(d.x))),
        BackgroundColor(LINE),
    ));
    for (q, r) in [(a, 2.5), (b, 3.0)] {
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(q.x - r),
                top: px(q.y - r),
                width: px(r * 2.0),
                height: px(r * 2.0),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(if r > 2.6 { ACCENT } else { LINE }),
        ));
    }
}

/// 第 n 級稀有度原本的亮色(深色底上用)
pub fn vivid(n: usize) -> Color {
    let [r, g, b] = crate::gear::RARITY[n.min(4)].c;
    Color::srgb_u8(r, g, b)
}
/// 稀有度的顏色:原本的顏色調深一點,在白色面板上才看得清楚
pub fn rarity(g: u32) -> Color {
    let c = crate::gear::RARITY[crate::gear::rarity(g)].c;
    let k = 0.72 / 255.0;
    Color::srgb(c[0] as f32 * k, c[1] as f32 * k, c[2] as f32 * k)
}
