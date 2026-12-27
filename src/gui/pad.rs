//! 手把:把手把翻成鍵盤和滑鼠(按 A 就當作按了跳的鍵,按 RT 就當作按了左鍵),所以遊戲其他地方不用管手把,
//! 接著手把時鍵盤滑鼠也照常能用。只有走路的左搖桿是直接讀的(`Pad::mv`),才能慢慢走。
//! 面板、主畫面裡:十字鍵跳到隔壁的按鈕,左搖桿移動滑鼠,A 是點一下。
//! 最後用的是手把時(`on`),畫面上的鍵名換成手把的;Xbox、Switch、PS 各有一套名字(`NAMES`),位置和功能都一樣。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use bevy::input::InputSystems;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::bind::{self, Act};
use crate::title::Stage;
use crate::ui::{Hit, Inv};
use crate::{theme, view::View};

use GamepadButton as B;

/// 遊戲中的按鈕:哪一顆、做什麼
const PLAY: [(B, Act); 10] = [
    (B::South, Act::Jump),
    (B::West, Act::Skill1),
    (B::East, Act::Skill2),
    (B::North, Act::Bag),
    (B::DPadUp, Act::Fly),
    (B::DPadDown, Act::Drop),
    (B::DPadLeft, Act::Pets),
    (B::DPadRight, Act::Lamp),
    (B::RightThumb, Act::Run),
    (B::Select, Act::Map),
];
/// 每一家的按鈕叫什麼(同一排是同一個位置):下、右、左、上、肩鍵四顆、Select、Start
const NAMES: [(B, [&str; 3]); 10] = [
    (B::South, ["A", "B", "×"]),
    (B::East, ["B", "A", "○"]),
    (B::West, ["X", "Y", "□"]),
    (B::North, ["Y", "X", "△"]),
    (B::LeftTrigger, ["LB", "L", "L1"]),
    (B::RightTrigger, ["RB", "R", "R1"]),
    (B::LeftTrigger2, ["LT", "ZL", "L2"]),
    (B::RightTrigger2, ["RT", "ZR", "R2"]),
    (B::Select, ["Select", "− 鍵", "Share"]),
    (B::Start, ["Start", "＋ 鍵", "Options"]),
];
/// 哪一家的(NAMES 的第幾欄)
pub const XBOX: usize = 0;
pub const SWITCH: usize = 1;
pub const PS: usize = 2;
/// 設定頁上選的名字:自動,或指定哪一家
pub const PICK: [&str; 4] = ["自動", "Xbox", "Switch", "PS"];

/// 看廠商編號,沒有就看名字;都認不出來照 Xbox
pub fn maker(vendor: Option<u16>, name: &str) -> usize {
    let n = name.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|x| n.contains(x));
    match vendor {
        Some(0x057e) => SWITCH,
        Some(0x054c) => PS,
        _ if has(&["switch", "nintendo", "joy-con"]) => SWITCH,
        _ if has(&["dualshock", "dualsense", "playstation", "ps4", "ps5"]) => PS,
        _ => XBOX,
    }
}
/// 面板裡按哪一顆是「好」、哪一顆是「關掉」:Switch 的 A 在右邊,其他家在下面
fn yes_no(kind: usize) -> (B, B) {
    if kind == SWITCH { (B::East, B::South) } else { (B::South, B::East) }
}
/// 這顆按鈕在現在這支手把上叫什麼
pub fn label(b: B) -> &'static str {
    match b {
        B::DPadUp => "十字鍵上",
        B::DPadDown => "十字鍵下",
        B::DPadLeft => "十字鍵左",
        B::DPadRight => "十字鍵右",
        B::LeftThumb => "按左搖桿",
        B::RightThumb => "按右搖桿",
        _ => NAMES.iter().find(|x| x.0 == b).map_or("?", |x| x.1[KIND.load(Relaxed)]),
    }
}
/// 點、關掉的那兩顆叫什麼
pub fn yes() -> &'static str {
    label(yes_no(KIND.load(Relaxed)).0)
}
/// 按鍵頁上寫的說明
pub fn help() -> String {
    let [a, b, x, y, lb, rb, lt, rt, sel, start] = NAMES.map(|n| label(n.0));
    let (yes, no) = yes_no(KIND.load(Relaxed));
    format!(
        "手把:左搖桿 走,按下去 跑   右搖桿 看   {rt} 挖、打   {lt} 放、用、說話   {lb} {rb} 換東西
{a} 跳   {x} {b} 技能   {y} 背包   十字鍵 上飛 下丟 左寵物 右提燈   {sel} 地圖   {start} 選單   按右搖桿 讓風帶路
面板裡:十字鍵 選   {} 按   {x} 右鍵   {} 關掉   {lb} {rb} 換頁   右搖桿 捲動",
        label(yes),
        label(no)
    )
}

/// 搖桿推多少以內當作沒推
const DEAD: f32 = 0.2;
/// 右搖桿推到底,一秒轉幾弧度
const TURN: f32 = 3.4;
/// 十字鍵按著不放:多久開始連跳、多久跳一下
const AGAIN: (f32, f32) = (0.35, 0.11);

/// 最後用的是手把(不是鍵盤滑鼠);物品說明這些不是系統的地方也要問,所以放全域
static ON: AtomicBool = AtomicBool::new(false);
/// 有接手把
static HERE: AtomicBool = AtomicBool::new(false);
/// 哪一家的名字
static KIND: AtomicUsize = AtomicUsize::new(XBOX);
pub fn on() -> bool {
    ON.load(Relaxed)
}
pub fn here() -> bool {
    HERE.load(Relaxed)
}
/// 用手把時這個動作的按鈕叫什麼
pub fn name(a: Act) -> Option<&'static str> {
    if a == Act::Dash {
        return Some(label(B::LeftThumb));
    }
    // 走路時按右搖桿(飛的時候是往下):wind::call 直接看手把
    if a == Act::Wind {
        return Some(label(B::RightThumb));
    }
    PLAY.iter().find(|x| x.1 == a).map(|x| label(x.0))
}
/// 用手把時,句子裡的左鍵、右鍵換成手把的
pub fn say(s: &str) -> String {
    if on() { s.replace("右鍵", label(B::LeftTrigger2)).replace("左鍵", label(B::RightTrigger2)) } else { s.into() }
}

/// 手把的一顆按鈕當作按了什麼
#[derive(Clone, Copy, PartialEq, Debug)]
enum Out {
    Key(KeyCode),
    Mouse(MouseButton),
}

#[derive(Resource, Default)]
pub struct Pad {
    /// 最後用的是手把、有接手把
    pub on: bool,
    pub here: bool,
    /// 正在用的那支是哪一家的(maker);設定頁指定了就照指定的
    auto: usize,
    pub kind: usize,
    /// 左搖桿(遊戲中):x 往右、y 往前,最長 1
    pub mv: Vec2,
    /// 按著的按鈕,按下去時當作按了什麼(放開時放開同一個,中間開了面板也不會卡住)
    held: Vec<(B, Out)>,
    /// 左搖桿按過一下:跑到停下來為止
    run: bool,
    /// 十字鍵再過多久跳下一格
    again: f32,
    /// 剛打開的面板:先跳到第一顆按鈕
    fresh: bool,
    page: Option<crate::jobs::Page>,
}

/// 搖桿:中間一小塊不算,外面從 0 開始算到 1
pub fn dead(v: Vec2) -> Vec2 {
    let l = v.length();
    if l <= DEAD { Vec2::ZERO } else { v / l * ((l - DEAD) / (1.0 - DEAD)).min(1.0) }
}

/// p 在哪一顆上:疊在一起的(一列和它裡面的按鈕)算小的那顆
fn at_of(p: Vec2, all: &[Rect]) -> Option<Rect> {
    all.iter().filter(|r| r.contains(p)).min_by(|a, b| a.size().element_product().total_cmp(&b.size().element_product())).copied()
}

/// 從 p 往 dir 那邊最近的一個:偏得越多越不想要。左右先找同一排的。那邊沒有就是 None
pub fn next(p: Vec2, dir: Vec2, all: &[Rect]) -> Option<Rect> {
    let from = at_of(p, all).map_or(p, |r| r.center());
    let cost = |r: &Rect| {
        let d = r.center() - from;
        let (along, side) = (d.dot(dir), d.perp_dot(dir).abs());
        let other_row = dir.y == 0.0 && (r.min.y >= from.y || r.max.y <= from.y);
        (along > 4.0 && !r.contains(from)).then_some((other_row, along + side * 2.5))
    };
    all.iter().filter_map(|r| Some((cost(r)?, *r))).min_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1))).map(|x| x.1)
}

/// 選到的按鈕外面的框
#[derive(Component)]
pub struct Ring;

/// 按得到的東西
type Spots<'w, 's> = Query<
    'w,
    's,
    (&'static ComputedNode, &'static UiGlobalTransform, Option<&'static CalculatedClip>, Option<&'static Hit>),
    Or<(With<Hit>, With<crate::title::Btn>)>,
>;

pub fn plugin(app: &mut App) {
    app.init_resource::<Pad>().add_systems(Startup, |mut c: Commands| {
        c.spawn((
            Node { position_type: PositionType::Absolute, display: Display::None, border: UiRect::all(px(3)), border_radius: BorderRadius::all(px(10)), ..default() },
            BorderColor::all(theme::BLUE),
            GlobalZIndex(60),
            Ring,
        ));
    });
    app.add_systems(PreUpdate, (tick, share).chain().after(InputSystems));
}

/// 讓不是系統的地方也問得到(`on`、`here`);換了就重畫面板,上面的鍵名才對
fn share(pad: Res<Pad>, mut inv: ResMut<Inv>) {
    if (on(), here(), KIND.load(Relaxed)) != (pad.on, pad.here, pad.kind) {
        KIND.store(pad.kind, Relaxed);
        ON.store(pad.on, Relaxed);
        HERE.store(pad.here, Relaxed);
        inv.dirty = true;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn tick(
    time: Res<Time<Real>>,
    pads: Query<(&Gamepad, Option<&Name>)>,
    (mut keys, mut mouse, mut motion, mut scroll): (ResMut<ButtonInput<KeyCode>>, ResMut<ButtonInput<MouseButton>>, ResMut<AccumulatedMouseMotion>, ResMut<AccumulatedMouseScroll>),
    win: Single<(&mut Window, &CursorOptions), With<PrimaryWindow>>,
    (stage, health, rpg, view): (Res<Stage>, Res<crate::mobs::Health>, Res<crate::rpg::Rpg>, Res<View>),
    mut inv: ResMut<Inv>,
    mut pad: ResMut<Pad>,
    spots: Spots,
    mut ring: Single<&mut Node, With<Ring>>,
) {
    let (mut window, cursor) = win.into_inner();
    let pad = &mut *pad;
    let dt = time.delta_secs().min(0.1);
    let live = window.focused;
    // 正在用的那支;剛接上還沒按過就是第一支
    let used = pads.iter().find(|(g, _)| live && (g.get_just_pressed().next().is_some() || dead(g.left_stick()) != Vec2::ZERO || dead(g.right_stick()) != Vec2::ZERO));
    if let Some((g, n)) = used.or(pads.iter().next().filter(|_| !pad.here)) {
        pad.auto = maker(g.vendor_id(), n.map_or("", |n| n.as_str()));
    }
    pad.kind = view.pad_names.checked_sub(1).unwrap_or(pad.auto);
    let (yes, no) = yes_no(pad.kind);
    pad.here = !pads.is_empty();
    let stick = |f: fn(&Gamepad) -> Vec2| if live { pads.iter().map(|(g, _)| dead(f(g))).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or_default() } else { Vec2::ZERO };
    let (left, right) = (stick(Gamepad::left_stick), stick(Gamepad::right_stick));
    let down = |b: B| live && pads.iter().any(|(g, _)| g.pressed(b));
    let hits: Vec<B> = if live { pads.iter().flat_map(|(g, _)| g.get_just_pressed().copied()).collect() } else { Vec::new() };

    // 最後用的是哪一種
    if !hits.is_empty() || left != Vec2::ZERO || right != Vec2::ZERO {
        pad.on = true;
    } else if !pad.here || keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some() || motion.delta.length() > 3.0 {
        pad.on = false;
    }

    // 放開的
    pad.held.retain(|&(b, o)| {
        let keep = down(b);
        if !keep {
            match o {
                Out::Key(k) => keys.release(k),
                Out::Mouse(m) => mouse.release(m),
            }
        }
        keep
    });

    let title = *stage != Stage::Play;
    let free = cursor.grab_mode == CursorGrabMode::None;
    let ui = title || inv.open;
    // ---- 剛按下的 ----
    for &b in &hits {
        let esc = Out::Key(KeyCode::Escape);
        let o = match b {
            B::RightTrigger2 => Out::Mouse(MouseButton::Left),
            B::LeftTrigger2 => Out::Mouse(MouseButton::Right),
            // 被擊倒時重生;主畫面 Start 直接進遊戲
            b if (b == yes || b == B::Start) && health.dead && !title => Out::Key(KeyCode::Enter),
            B::Start if title => Out::Key(KeyCode::Enter),
            // 滑鼠還沒抓住:先抓住
            b if (b == yes || b == B::Start) && !ui && free => Out::Mouse(MouseButton::Left),
            B::Start => esc,
            b if ui && b == yes => Out::Mouse(MouseButton::Left),
            B::West if ui => Out::Mouse(MouseButton::Right),
            b if inv.open && (b == no || b == B::North) => esc,
            B::LeftTrigger | B::RightTrigger => {
                let d = if b == B::LeftTrigger { -1 } else { 1 };
                if !ui {
                    scroll.delta.y -= d as f32;
                } else if inv.open
                    && inv.chest.is_none()
                    && let Some(p) = crate::farmui::tab_step(inv.page, rpg.job.is_some(), d)
                {
                    crate::farmui::press(crate::farmui::FarmHit::Tab(p), &mut inv);
                }
                continue;
            }
            B::LeftThumb if !ui => {
                pad.run = !pad.run;
                continue;
            }
            b if !ui => match PLAY.iter().find(|x| x.0 == b) {
                Some(x) => Out::Key(bind::now().key(x.1)),
                None => continue,
            },
            _ => continue,
        };
        match o {
            Out::Key(k) => keys.press(k),
            Out::Mouse(m) => mouse.press(m),
        }
        pad.held.push((b, o));
    }

    // ---- 遊戲中:走、跑、看 ----
    pad.mv = if ui { Vec2::ZERO } else { left };
    let dash = bind::now().key(Act::Dash);
    if pad.mv == Vec2::ZERO && pad.run {
        pad.run = false;
        keys.release(dash);
    } else if pad.run && !keys.pressed(dash) {
        keys.press(dash);
    }
    if !ui {
        // 推一點點轉得慢,才瞄得準;除掉滑鼠的速度,跟滑鼠靈敏度各調各的
        let v = Vec2::new(right.x, -right.y) * right.length() * TURN * view.pad as f32 / 100.0 * dt;
        motion.delta += v / (crate::MOUSE_SENS * view.sens as f32 / 100.0);
    }

    // ---- 面板、主畫面:移動滑鼠 ----
    // 切到別的視窗時不動它,不然滑鼠一離開遊戲就被拉回來
    let point = ui && pad.on && live;
    // 每一顆在哪,和剛打開時先選哪個:背包第一格最先,旁邊那排分頁不選
    let all: Vec<(Rect, u8)> = if point {
        spots
            .iter()
            .filter(|(n, tf, clip, h)| !matches!(h, Some(Hit::Panel | Hit::CraftList)) && n.size.min_element() > 0.0 && clip.is_none_or(|c| c.contains_point(tf.translation)))
            .map(|(n, tf, _, h)| (Rect::from_center_size(tf.translation, n.size), match h {
                Some(Hit::Slot(_, 0) | Hit::Craft(crate::craftui::CraftHit::Pick(_))) => 0,
                Some(Hit::Farm(crate::farmui::FarmHit::Tab(_)) | Hit::Btn(crate::ui::Btn::Close)) => 2,
                _ => 1,
            }))
            .collect()
    } else {
        Vec::new()
    };
    let rects: Vec<Rect> = all.iter().map(|x| x.0).collect();
    let page = ui.then_some(inv.page).filter(|_| inv.open);
    if !ui {
        pad.fresh = true;
    } else if page != pad.page {
        // 換了一頁:東西下一格才畫好
        pad.fresh = true;
        pad.page = page;
    } else if pad.fresh && pad.on {
        let first = all.iter().filter(|x| x.1 < 2).min_by(|(a, i), (b, j)| i.cmp(j).then((a.min.y * 2.0 + a.min.x).total_cmp(&(b.min.y * 2.0 + b.min.x)))).map(|x| x.0);
        if let Some(r) = first {
            window.set_physical_cursor_position(Some(r.center().as_dvec2()));
            pad.fresh = false;
        }
    }
    let at = window.physical_cursor_position();
    if point {
        let size = Vec2::new(window.physical_width() as f32, window.physical_height() as f32);
        let mut p = at.unwrap_or(size / 2.0);
        p += Vec2::new(left.x, -left.y) * left.length() * size.y * 1.3 * dt;
        scroll.delta.y += right.y * 14.0 * dt;
        // 十字鍵:按一下跳一格,按著一直跳
        let dirs = [(B::DPadUp, -Vec2::Y), (B::DPadDown, Vec2::Y), (B::DPadLeft, -Vec2::X), (B::DPadRight, Vec2::X)];
        pad.again -= dt;
        if let Some((b, d)) = dirs.into_iter().find(|x| down(x.0)) {
            let new = hits.contains(&b);
            if new || pad.again <= 0.0 {
                pad.again = if new { AGAIN.0 } else { AGAIN.1 };
                let to = next(p, d, &rects);
                // 上下沒有了、或只剩歪很多的:清單捲一下,再按就跳得到
                if d.x == 0.0 && to.is_none_or(|r| (r.center().x - p.x).abs() > size.x * 0.12) {
                    scroll.delta.y -= d.y;
                } else if let Some(r) = to {
                    p = r.center();
                }
            }
        }
        let p = p.clamp(Vec2::ONE, size - 1.0);
        if at != Some(p) {
            window.set_physical_cursor_position(Some(p.as_dvec2()));
        }
    }
    // 滑鼠底下的那顆畫一個框
    let over = window.physical_cursor_position().filter(|_| point).and_then(|p| at_of(p, &rects));
    let k = spots.iter().next().map_or(1.0, |x| x.0.inverse_scale_factor);
    match over {
        Some(r) => {
            let (a, s) = (r.min * k - 4.0, r.size() * k + 8.0);
            (ring.display, ring.left, ring.top, ring.width, ring.height) = (Display::Flex, px(a.x), px(a.y), px(s.x), px(s.y));
        }
        None => ring.display = Display::None,
    }
}
