//! 主畫面和載入。開遊戲先看到自己的世界(鏡頭在你頭上慢慢轉),背景同時把附近的區塊讀好、畫好、該蓋的地方蓋好。
//! 按「進入遊戲」(或 Enter)就開始玩;還沒好就先看進度,好了自己進去。
//! 進去之前時間不走、沒有怪物、不存檔,遊戲的介面都藏著。
//! 「開新世界」按兩下才算:現在的世界整個資料夾改名留著,重開遊戲,抽一張新地圖(savegame::swap_world)。

use crate::*;

/// 現在在哪。只會往後走,進去了就不會回來(「回到主畫面」是重開遊戲)
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Title,
    /// 按了「進入遊戲」,等載入
    Loading,
    Play,
}

impl Stage {
    /// 開遊戲時從哪開始:截圖和連線測試直接進去;離開朋友的世界、換世界、開新世界會重開遊戲,不用再按一次「進入遊戲」。
    /// VOXEL_DEMO=title 或 loading:拍這兩個畫面
    pub fn first() -> Stage {
        let has = |k: &str| std::env::var_os(k).is_some();
        match std::env::var("VOXEL_DEMO").as_deref() {
            Ok("title") => Stage::Title,
            Ok("loading") => Stage::Loading,
            _ if has("VOXEL_SHOT") || has("VOXEL_NET_TEST") => Stage::Play,
            _ if has("VOXEL_NET_MSG") || has("VOXEL_IMPORTED") => Stage::Loading,
            _ => Stage::Title,
        }
    }
}

/// 給 run_if 用:進遊戲了才跑的系統
pub fn playing(stage: Res<Stage>) -> bool {
    *stage == Stage::Play
}

/// 附近載入了幾成(0..1),1 = 全部好了:每個區塊讀好算一份,視距內的畫好再算一份,附近該蓋的也都蓋好
pub fn progress(world: &World, ch: &Chunks, sites: &sites::Sites, center: ChunkPos, r: i32) -> f32 {
    let (mut done, mut all) = (0, 0);
    for (dx, dz) in chunks::around(r) {
        let cp = (center.0 + dx, center.1 + dz);
        all += 1;
        done += world.chunks.contains_key(&cp) as usize;
        if chunks::in_view(dx, dz, r) {
            all += 1;
            done += (ch.entities.contains_key(&cp) && !ch.pending.contains(&cp) && !ch.tasks.contains_key(&cp)) as usize;
        }
    }
    let k = done as f32 / all as f32;
    if sites.idle { k } else { k.min(0.97) }
}

/// 整個畫面:底色在載入好之前蓋住世界
#[derive(Component)]
pub struct Root;
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Btn {
    Enter,
    New,
    Quit,
}
/// 「開新世界」按鈕上的字(按了第一下會換)
#[derive(Component)]
pub struct NewLabel;
/// 按鈕那一排(載入中收起來)
#[derive(Component)]
pub struct Buttons;
/// 進度:底條(好了就收起來)、填滿的那段、字
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Bar {
    Track,
    Fill,
    Text,
}

/// 進遊戲之前記著的事
#[derive(Default)]
pub struct Memo {
    on: bool,
    /// 先藏起來的遊戲介面,和它原本的樣子
    hidden: Vec<(Entity, Visibility)>,
    press: Option<Btn>,
    /// 「開新世界」按了第一下:還剩幾秒可以按第二下
    pub sure: f32,
    /// 載入了幾成(只往前,不倒退)
    done: f32,
    /// 世界露出來多少(0 = 底色全蓋住)
    open: f32,
    /// 鏡頭的高度(世界載入好了才知道要多高)
    y: Option<f32>,
    t: f32,
}

const NIGHT: Color = Color::srgb(0.05, 0.06, 0.11);
const NEW: &str = "開新世界";
const NEW_SURE: &str = "再按一次:開新世界";

fn spawn(commands: &mut Commands, font: &UiFont) {
    let shade = |a: f32| Color::srgba(0.03, 0.04, 0.09, a);
    let shadow = TextShadow { offset: Vec2::new(3.0, 4.0), color: Color::srgba(0.0, 0.0, 0.0, 0.55) };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                // 從上面排下來:按鈕收起來時標題不會跳
                padding: UiRect::top(vh(22)),
                row_gap: px(10),
                ..default()
            },
            BackgroundColor(NIGHT),
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::new(shade(0.35), percent(0)),
                ColorStop::new(shade(0.45), percent(50)),
                ColorStop::new(shade(0.7), percent(100)),
            ])),
            GlobalZIndex(50),
            Root,
        ))
        .with_children(|p| {
            p.spawn((Text::new("VOXEL"), font.tf(112.0), TextColor(Color::WHITE), shadow));
            // 名稱的下半段,兩邊一條金色短線
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(14), margin: UiRect::bottom(px(46)), ..default() }).with_children(|r| {
                let line = || (Node { width: px(56), height: px(2), ..default() }, BackgroundColor(theme::ACCENT));
                r.spawn(line());
                r.spawn((Text::new("櫻與妖怪"), font.tf(34.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.92)), crate::theme::shadow()));
                r.spawn(line());
            });
            p.spawn((Node { flex_direction: FlexDirection::Column, row_gap: px(12), ..default() }, Buttons)).with_children(|c| {
                for (b, label) in [(Btn::Enter, "進入遊戲"), (Btn::New, NEW), (Btn::Quit, "離開遊戲")] {
                    c.spawn((
                        Node {
                            width: px(280),
                            height: px(52),
                            border: UiRect::all(px(2)),
                            border_radius: BorderRadius::all(px(8)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(face(b, false, false)),
                        BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.35)),
                        b,
                    ))
                    .with_children(|t| {
                        let mut t = t.spawn((Text::new(label), font.tf(20.0), TextColor(if b == Btn::Enter { theme::ON_ACCENT } else { theme::INK })));
                        if b == Btn::New {
                            t.insert(NewLabel);
                        }
                    });
                }
            });
            p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(8), margin: UiRect::top(px(20)), ..default() }).with_children(|c| {
                c.spawn((Node { width: px(360), height: px(8), border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.22)), Bar::Track)).with_children(|b| {
                    b.spawn((Node { width: percent(0), height: percent(100), border_radius: BorderRadius::all(px(4)), ..default() }, BackgroundColor(theme::ACCENT), Bar::Fill));
                });
                c.spawn((Text::new(""), font.tf(15.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.85)), crate::theme::shadow(), Bar::Text));
            });
        });
}

/// 按鈕的底色:滑鼠指著時亮一點。sure:「開新世界」等第二下
fn face(b: Btn, over: bool, sure: bool) -> Color {
    match (b, over) {
        (Btn::Enter, false) => theme::ACCENT,
        (Btn::Enter, true) => Color::srgb(1.0, 0.76, 0.28),
        (Btn::New, _) if sure => Color::srgb(1.0, 0.72, 0.66),
        (_, false) => Color::srgba(0.97, 0.97, 0.98, 0.82),
        (_, true) => Color::WHITE,
    }
}

/// 鏡頭站多高:比附近的樹和屋頂都高
fn perch(world: &World, p: [f32; 3]) -> f32 {
    let (x, z) = (p[0].floor() as i32, p[2].floor() as i32);
    let top = |x: i32, z: i32| (0..world::CH).rev().find(|&y| world.get(x, y, z) != block::AIR).unwrap_or(0);
    let y = (-6..=6).flat_map(|dz| (-6..=6).map(move |dx| (x + dx, z + dz))).map(|(x, z)| top(x, z)).max().unwrap_or(0);
    y as f32 + 8.0
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn tick(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut stage: ResMut<Stage>,
    (world, chunks, sites, inv, font, net, view): (Res<World>, Res<Chunks>, Res<sites::Sites>, Res<Inv>, Res<UiFont>, Res<mp::Net>, Res<view::View>),
    (mut clock, mut sfx, mut saves, mut exit): (ResMut<Clock>, ResMut<sfx::Sfx>, ResMut<Saves>, MessageWriter<AppExit>),
    (mouse, mut keys): (Res<ButtonInput<MouseButton>>, ResMut<ButtonInput<KeyCode>>),
    win: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    me: Single<(&Me, &mut Transform)>,
    mut st: Local<Memo>,
    mut hud: Query<(Entity, &mut Visibility), (With<Node>, Without<ChildOf>, Without<Root>)>,
    root: Option<Single<(Entity, &mut BackgroundColor), (With<Root>, Without<Btn>)>>,
    mut btns: Query<(&Btn, &ComputedNode, &UiGlobalTransform, &mut BackgroundColor)>,
    mut boxes: Query<(&mut Node, Option<&Bar>, Has<Buttons>), Or<(With<Bar>, With<Buttons>)>>,
    mut note: Query<&mut Text, With<Bar>>,
    mut label: Query<&mut Text, (With<NewLabel>, Without<Bar>)>,
) {
    let st = &mut *st;
    if !st.on {
        st.on = true;
        for (e, mut v) in &mut hud {
            st.hidden.push((e, *v));
            *v = Visibility::Hidden;
        }
        spawn(&mut commands, &font);
        return;
    }
    let Some(root) = root else { return };
    let (root, mut cover) = root.into_inner();
    let (window, mut cursor) = win.into_inner();
    let (me, mut cam) = me.into_inner();
    let dt = time.delta_secs().min(0.1);

    // ---- 載入了幾成 ----
    st.done = st.done.max(progress(&world, &chunks, &sites, chunks::chunk_of(me.body.pos), view.range(&net)));
    let ready = st.done >= 1.0;

    // ---- 按鈕:按下和放開都在同一顆上才算 ----
    let at = window.physical_cursor_position();
    let mut over = None;
    for (b, node, tf, mut bg) in &mut btns {
        let on = *stage == Stage::Title && at.is_some_and(|p| node.contains_point(*tf, p));
        if on {
            over = Some(*b);
        }
        bg.set_if_neq(BackgroundColor(face(*b, on, st.sure > 0.0)));
    }
    if mouse.just_pressed(MouseButton::Left) {
        st.press = over;
    }
    let mut hit = None;
    st.sure = (st.sure - dt).max(0.0);
    let sure = st.sure > 0.0;
    if mouse.just_released(MouseButton::Left) {
        hit = st.press.take().filter(|b| over == Some(*b));
        st.sure = 0.0; // 按了別的地方就算了
    }
    // 這一下 Enter 用掉了,別讓後面的系統又當成打開聊天
    if *stage == Stage::Title && (keys.clear_just_pressed(KeyCode::Enter) || keys.clear_just_pressed(KeyCode::NumpadEnter)) {
        hit = Some(Btn::Enter);
    }
    match hit {
        Some(Btn::Enter) => {
            sfx.play(sound::Snd::Click);
            *stage = Stage::Loading;
        }
        Some(Btn::New) => {
            sfx.play(sound::Snd::Click);
            if sure {
                saves.new_world = true;
            } else {
                st.sure = 10.0;
            }
        }
        Some(Btn::Quit) => {
            exit.write(AppExit::Success);
        }
        None => {}
    }
    // 測試用:VOXEL_NEW=1 當作世界載入好就按了兩下「開新世界」
    if ready && *stage == Stage::Title && std::env::var_os("VOXEL_NEW").is_some() {
        saves.new_world = !saves.frozen;
    }
    let want = if st.sure > 0.0 { NEW_SURE } else { NEW };
    for mut t in &mut label {
        if t.0 != want {
            t.0 = want.into();
        }
    }

    // ---- 好了:進遊戲 ----
    if *stage == Stage::Loading && ready {
        *stage = Stage::Play;
        commands.entity(root).despawn();
        for (e, v) in st.hidden.drain(..) {
            if let Ok((_, mut now)) = hud.get_mut(e) {
                *now = v;
            }
        }
        // 主畫面時拖了存檔進來,設定頁已經開著
        if !inv.open {
            clock.sleep_fade = 1.0; // 從黑慢慢亮起來
            // 切到別的視窗了就別把滑鼠抓過來
            if window.focused {
                cursor.grab_mode = CursorGrabMode::Locked;
                cursor.visible = false;
            }
        }
        return;
    }

    // ---- 畫面 ----
    for (mut n, bar, buttons) in &mut boxes {
        if bar == Some(&Bar::Fill) {
            if n.width != percent(st.done * 100.0) {
                n.width = percent(st.done * 100.0);
            }
            continue;
        }
        let show = if buttons { *stage == Stage::Title } else { !ready };
        let d = if show { Display::Flex } else { Display::None };
        if bar != Some(&Bar::Text) && n.display != d {
            n.display = d;
        }
    }
    let s = match inv.toasts.last() {
        _ if st.sure > 0.0 => "會換一張新地圖,背包、等級、寵物從頭開始。現在的世界會留在 saves 資料夾,成就、魚圖鑑和設定不變".to_string(),
        // 開新世界失敗了(通知要進遊戲才看得到)
        Some(t) if *stage == Stage::Title => t.0.clone(),
        _ if ready => "準備好了,按 Enter 也能進去".to_string(),
        _ => format!("正在載入世界… {:.0}%", (st.done * 100.0).floor()),
    };
    for mut t in &mut note {
        if t.0 != s {
            t.0 = s.clone();
        }
    }
    if ready {
        st.open = (st.open + dt / 0.9).min(1.0);
        st.t += dt;
    }
    cover.set_if_neq(BackgroundColor(NIGHT.with_alpha(1.0 - st.open * st.open * (3.0 - 2.0 * st.open))));
    if ready && st.y.is_none() {
        st.y = Some(perch(&world, me.body.pos));
    }
    let p = me.body.pos;
    cam.translation = Vec3::new(p[0], st.y.unwrap_or(p[1] + 12.0), p[2]);
    cam.rotation = Quat::from_euler(EulerRot::YXZ, me.yaw + st.t * 0.04, -0.24, 0.0);
}
