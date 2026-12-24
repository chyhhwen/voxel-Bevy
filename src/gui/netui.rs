//! 連線頁(第 8 段)、聊天、畫出一起玩的人。
//! 連線頁在 Esc 選單的「連線」:開房間 → 產生邀請碼(自動複製)→ 貼上朋友的回覆碼;
//! 或貼上朋友的邀請碼加入 → 回覆碼自動複製,傳回給房主。Enter 聊天。

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::gesture;
use crate::mp::{MAX, Other, RULES, Role, Typing};
use crate::people::{PLAYER, Pose, SHIRT, bake};
use crate::ui::{Hit, Inv, UiFont};
use crate::theme;
use crate::typein::{TypeIn, TypeSpot, shown};
use crate::{Game, Me};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NetHit {
    Open,
    Invite,
    Accept,
    Join,
    Leave,
    Close,
    Copy,
    Name,
    Pvp,
    Report,
}

fn text(p: &mut ChildSpawnerCommands, font: &UiFont, s: impl Into<String>, size: f32, c: Color) {
    p.spawn((Text::new(s), font.tf(size), TextColor(c)));
}

fn btn(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, h: NetHit, on: bool) {
    p.spawn((
        Node { padding: UiRect::axes(px(12), px(5)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
        BackgroundColor(if on { theme::ACCENT } else { theme::BTN }),
        Hit::Net(h),
    ))
    .with_children(|c| text(c, font, label, 14.0, theme::INK));
}

fn shirt(c: usize) -> Color {
    let s = SHIRT[c % MAX];
    Color::srgb(s[0], s[1], s[2])
}

/// 碼太長,頁面上只放頭尾
fn short(code: &str) -> String {
    let n = code.chars().count();
    if n <= 40 {
        return code.to_string();
    }
    let a: String = code.chars().take(18).collect();
    let b: String = code.chars().skip(n - 14).collect();
    format!("{a}…{b}({n} 字)")
}

/// 房間裡的人:(名字, 顏色, 是不是自己)
fn people_here(g: &Game) -> Vec<(String, usize, bool)> {
    let n = &g.net;
    let mut who = vec![(n.name.clone(), n.col, true)];
    if n.guest()
        && let Some(h) = n.links.first()
    {
        who.push((h.name.clone(), 0, false));
    }
    let mut ps: Vec<&crate::mp::Other> = g.player_q.iter().map(|(_, o)| o).collect();
    ps.sort_by_key(|o| o.id);
    for q in ps.into_iter().filter(|q| !(n.guest() && q.id == 1)) {
        who.push((q.name.clone(), q.col, false));
    }
    who
}

pub fn panel(p: &mut ChildSpawnerCommands, g: &Game, pre: &str, font: &UiFont) {
    let n = &g.net;
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(12), width: px(640), ..default() }).with_children(|c| {
        // 名字
        c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
            match &n.typing {
                Some(Typing::Name(s)) => {
                    r.spawn((Text::new(format!("你的名字:{}", shown(s, pre))), font.tf(16.0), TextColor(theme::GOLD), TypeSpot));
                    text(r, font, "Enter 存 · Esc 取消 · Ctrl+V 貼上(最多 10 個字)", 13.0, theme::DIM);
                }
                _ => {
                    text(r, font, format!("你的名字:{}", n.name), 16.0, theme::INK);
                    if !n.on() && n.code.is_none() {
                        btn(r, font, "改名字", NetHit::Name, false);
                    }
                }
            }
        });
        match n.role {
            Role::Alone => {
                if n.making || n.code.is_some() {
                    text(c, font, "回覆碼(已經複製了)傳給房主,房主貼上就連得上。連上之後會自動進到房主的世界。", 14.0, theme::INK);
                    if let Some(code) = &n.code {
                        text(c, font, short(code), 13.0, theme::DIM);
                    }
                    c.spawn(Node { column_gap: px(12), ..default() }).with_children(|r| {
                        if n.code.is_some() {
                            btn(r, font, "再複製一次", NetHit::Copy, false);
                        }
                        btn(r, font, "取消", NetHit::Leave, false);
                    });
                } else {
                    text(c, font, "跟朋友一起玩(兩邊都要用電腦版)", 16.0, theme::GOLD);
                    c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        btn(r, font, "開房間", NetHit::Open, true);
                        text(r, font, "你當房主,朋友來你的世界", 13.0, theme::DIM);
                    });
                    c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        btn(r, font, "貼上邀請碼", NetHit::Join, false);
                        text(r, font, "先複製房主給你的邀請碼,再按這裡", 13.0, theme::DIM);
                    });
                }
            }
            Role::Host => {
                text(c, font, format!("你的房間({} / {MAX} 人)", g.player_q.iter().count() + 1), 16.0, theme::GOLD);
                if n.making {
                    text(c, font, "正在做邀請碼…", 14.0, theme::DIM);
                } else if let Some(code) = &n.code {
                    text(c, font, "邀請碼已經複製了:傳給朋友,朋友貼上後會給你一段回覆碼,複製回覆碼再按「貼上回覆碼」。", 14.0, theme::INK);
                    text(c, font, short(code), 13.0, theme::DIM);
                }
                c.spawn(Node { column_gap: px(12), ..default() }).with_children(|r| {
                    btn(r, font, "產生邀請碼", NetHit::Invite, n.code.is_none() && !n.making);
                    if n.code.is_some() {
                        btn(r, font, "貼上回覆碼", NetHit::Accept, true);
                        btn(r, font, "再複製一次", NetHit::Copy, false);
                    }
                    btn(r, font, "關房間", NetHit::Close, false);
                });
                text(c, font, "一個邀請碼只能給一個人;每多邀一個人,按一次「產生邀請碼」。一起玩的世界跟一個人玩一樣大。", 13.0, theme::DIM);
                c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                    btn(r, font, if n.pvp { "玩家互打:開著" } else { "玩家互打:關著" }, NetHit::Pvp, n.pvp);
                    text(r, font, "開著時,大家揮劍可以打到彼此", 13.0, theme::DIM);
                });
            }
            Role::Guest => {
                let host = n.links.first().map(|h| h.name.clone()).unwrap_or_default();
                text(c, font, format!("在 {host} 的世界"), 16.0, theme::GOLD);
                text(c, font, "背包、金幣、職業、裝備跟著你;這個世界是房主的,離開後回到自己的世界(自己的世界沒有動過)。", 13.0, theme::DIM);
                text(c, font, if n.pvp { "⚔ 房主開著玩家互打:揮劍可以打到彼此" } else { "🕊 玩家互打關著(房主決定)" }, 13.0, theme::DIM);
                c.spawn(Node { column_gap: px(12), ..default() }).with_children(|r| btn(r, font, "離開", NetHit::Leave, false));
            }
        }
        if n.on() {
            c.spawn(Node { column_gap: px(14), flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|r| {
                for (name, col, me) in people_here(g) {
                    text(r, font, if me { format!("● {name}(你)") } else { format!("● {name}") }, 14.0, shirt(col));
                }
            });
        }
        if !n.status.is_empty() {
            text(c, font, n.status.clone(), 14.0, if n.bad { theme::MISS } else { theme::OK });
        }
        text(c, font, "連上之後按 Enter 聊天。兩台電腦的網路要能直接互通(大部分家裡、手機熱點都可以;有些公司、學校的網路會擋)。", 13.0, theme::DIM);
        text(c, font, RULES, 13.0, theme::DIM);
        c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
            btn(r, font, "檢舉", NetHit::Report, false);
            text(r, font, "複製最近的聊天,打開回報的網頁", 13.0, theme::DIM);
        });
    });
}

pub fn press(h: NetHit, inv: &mut Inv, g: &mut Game, window: &mut Window) {
    inv.dirty = true;
    match h {
        NetHit::Open => {
            let mut net = std::mem::take(&mut *g.net);
            net.open_room(g);
            net.invite();
            *g.net = net;
        }
        NetHit::Invite => g.net.invite(),
        NetHit::Accept => match g.net.paste() {
            Some(t) => g.net.accept(&t),
            None => inv.toast("讀不到剪貼簿"),
        },
        NetHit::Join => match g.net.paste() {
            Some(t) => g.net.join(&t),
            None => inv.toast("讀不到剪貼簿"),
        },
        NetHit::Leave => g.net.leave_room(),
        NetHit::Close => g.net.close_room(),
        NetHit::Copy => g.net.copy_again(),
        NetHit::Pvp => {
            let on = !g.net.pvp;
            g.net.set_pvp(on);
        }
        NetHit::Report => {
            let others: Vec<String> = people_here(g).into_iter().filter(|p| !p.2).map(|p| p.0).collect();
            g.net.report(&others);
        }
        NetHit::Name => {
            g.net.typing = Some(Typing::Name(g.net.name.clone()));
            inv.pre.clear();
            window.ime_enabled = true;
        }
    }
}

/// 打字:聊天(Enter 開始、Enter 送出、Esc 取消)、改名字。打字時其他按鍵不算數
#[allow(clippy::too_many_arguments)]
pub fn typing(
    mut input: TypeIn,
    mut buttons: ResMut<ButtonInput<KeyCode>>,
    mut inv: ResMut<Inv>,
    health: Res<crate::mobs::Health>, mut net: ResMut<crate::mp::Net>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if net.typing.is_none() {
        let start = buttons.just_pressed(KeyCode::Enter) && !inv.open && net.on() && !health.dead && inv.rename.is_none();
        input.clear();
        if start {
            inv.pre.clear();
            net.typing = Some(Typing::Chat(String::new()));
            window.ime_enabled = true;
            buttons.reset_all();
        }
        return;
    }
    // 改名字時面板關了:不改
    if matches!(net.typing, Some(Typing::Name(_))) && !inv.open {
        net.typing = None;
        inv.pre.clear();
        window.ime_enabled = false;
        return;
    }
    let t = input.read(&mut inv.pre, || net.paste());
    buttons.reset_all();
    let cap = if matches!(net.typing, Some(Typing::Name(_))) { 10 } else { 80 };
    if let Some(Typing::Chat(s) | Typing::Name(s)) = net.typing.as_mut() {
        t.apply(s, cap);
    }
    if matches!(net.typing, Some(Typing::Name(_))) && t.changed() {
        inv.dirty = true;
    }
    if let Some(keep) = t.done {
        match net.typing.take() {
            Some(Typing::Chat(s)) if keep => net.say_chat(&s),
            Some(Typing::Name(s)) if keep => net.set_name(&s),
            _ => {}
        }
        window.ime_enabled = false;
        inv.pre.clear();
        inv.dirty = true;
    }
}

#[derive(Component)]
pub struct ChatHud;

/// 左下角的聊天(12 秒後淡掉;打字時全部顯示)
pub fn chat_hud(mut commands: Commands, net: Res<crate::mp::Net>, inv: Res<Inv>, font: Res<UiFont>, hud: Query<(&mut Text, &mut Visibility), With<ChatHud>>) {
    let n = &net;
    let typing = match &n.typing {
        Some(Typing::Chat(s)) => Some(s.as_str()),
        _ => None,
    };
    let mut lines: Vec<String> = n
        .chat
        .iter()
        .filter(|l| typing.is_some() || l.age < 12.0)
        .rev()
        .take(8)
        .map(|l| match &l.who {
            Some((w, _)) => format!("{w}:{}", l.text),
            None => l.text.clone(),
        })
        .collect();
    lines.reverse();
    if let Some(s) = typing {
        lines.push(format!("說:{}(Enter 送出 · Esc 取消 · Ctrl+V 貼上)", shown(s, &inv.pre)));
    }
    let s = lines.join("\n");
    if hud.is_empty() {
        commands.spawn((
            Text::new(""),
            font.tf(15.0),
            TextColor(Color::WHITE),
            Node { position_type: PositionType::Absolute, left: px(12), bottom: px(96), max_width: px(560), padding: UiRect::all(px(6)), ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            Visibility::Hidden,
            ChatHud,
        ));
        return;
    }
    for (mut t, mut v) in hud {
        if t.0 != s {
            t.0 = s.clone();
        }
        *v = if s.is_empty() { Visibility::Hidden } else { Visibility::Visible };
    }
}

// ---- 一起玩的人:跟網頁版一樣的方塊人,上衣是自己的顏色(身體掛在 mp::Other 實體上) ----

#[derive(Component)]
pub struct BuddyLimb(u32, u8);
#[derive(Component)]
pub struct BuddyTag(u32);

#[derive(Resource, Default)]
pub struct Buddies {
    mats: HashMap<u32, Handle<crate::mobview::CharMaterial>>,
    /// 每個人現在的擺法,和慢慢變的「拿著東西」「在飛」(0..1)
    poses: HashMap<u32, (Pose, f32, f32)>,
    /// 跳起來沒有、倒下幾秒了
    hops: HashMap<u32, (gesture::Hop, f32)>,
    /// 每個人的身體是照哪個樣子(翅膀、盔甲)做的;樣子變了就重做
    baked: HashMap<u32, (u16, crate::items::Id)>,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_players(
    mut commands: Commands,
    time: Res<Time>,
    world: Res<crate::world::World>, chunks: Res<crate::Chunks>,
    inv: Res<Inv>,
    font: Res<UiFont>,
    mut b: ResMut<Buddies>,
    mut meshes: ResMut<Assets<Mesh>>,
    (mut mats, mut props): (ResMut<Assets<crate::mobview::CharMaterial>>, ResMut<gesture::Props>),
    cam: Single<(&Camera, &GlobalTransform), With<Me>>,
    fresh: Query<(Entity, &Other), Added<Other>>,
    all: Query<&Other>,
    mut bodies: Query<(Entity, &Other, &mut Transform, &mut Visibility), (Without<BuddyLimb>, Without<Me>)>,
    mut limbs: Query<(&BuddyLimb, &mut Transform), (Without<Other>, Without<Me>)>,
    mut tags: Query<(Entity, &BuddyTag, &mut Node, &mut Text, &mut TextColor, &mut Visibility), Without<Other>>,
) {
    let others: Vec<&Other> = all.iter().collect();
    // 新來的:名牌(身體在下面照樣子做)
    for (_, q) in &fresh {
        b.baked.remove(&q.id);
        commands.spawn((
            Text::new(""),
            font.tf(14.0),
            TextColor(Color::NONE),
            TextLayout::justify(Justify::Center),
            Node { position_type: PositionType::Absolute, width: px(160), ..default() },
            Visibility::Hidden,
            BuddyTag(q.id),
        ));
    }
    // 走了的:拿掉
    let here = |id: u32| others.iter().any(|q| q.id == id);
    let gone: Vec<u32> = b.mats.keys().copied().filter(|id| !here(*id)).collect();
    for id in gone {
        b.mats.remove(&id);
        b.poses.remove(&id);
        b.hops.remove(&id);
        b.baked.remove(&id);
    }
    // 身體:第一次、或翅膀和盔甲換了,重做
    for (e, q, ..) in &bodies {
        if b.baked.get(&q.id) == Some(&(q.lk, q.left)) {
            continue;
        }
        let mat = b.mats.entry(q.id).or_insert_with(|| mats.add(crate::mobview::CharMaterial::new(false))).clone();
        let all = crate::wings::player_boxes(q.lk, q.left);
        commands.entity(e).despawn_children();
        commands.entity(e).with_children(|c| {
            for k in 0..8u8 {
                if let Some(m) = bake(&all, PLAYER, q.col, k as f32) {
                    c.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), Transform::default(), BuddyLimb(q.id, k)));
                }
            }
            c.spawn(gesture::Prop::new(q.id, mat.clone()));
        });
        b.baked.insert(q.id, (q.lk, q.left));
    }
    let (camera, ctf) = cam.into_inner();
    let eye = ctf.translation();
    let t = time.elapsed_secs() % 3600.0;
    let k = (time.delta_secs() * 8.0).min(1.0);
    let dt = time.delta_secs().min(0.1);
    let Buddies { mats: bm, poses, hops, .. } = &mut *b;
    for (_, q, mut tf, mut vis) in &mut bodies {
        // 走路:腳前後、手反著擺;站著:呼吸、手輕輕晃;拿著東西:右手舉在前面;飛:腳往後、手張開;被打:往後仰
        let st = poses.entry(q.id).or_insert((Pose::default(), 0.0, 0.0));
        st.1 += ((q.held != 0) as u8 as f32 - st.1) * k;
        st.2 += (q.fly as u8 as f32 - st.2) * k;
        let (hold, fly) = (st.1, st.2);
        let ph = q.id as f32 * 1.3;
        let s = q.t.sin() * q.amp;
        let still = 1.0 - q.amp;
        let br = (t * 1.7 + ph).sin() * 0.035 * still;
        let mut p = Pose {
            legs: [s * 0.75, -s * 0.75],
            arms: [[-s * 0.6 + br, 0.05], [s * 0.6 - br, 0.05]],
            head: [0.0, q.b.clamp(-1.0, 1.0), 0.0],
            bob: (t * 1.8 + ph).sin() * 0.01 * still,
            wing: [0.0; 2],
        };
        // 右手拿著東西:舉在前面,走路只擺一點
        p.arms[0][0] = p.arms[0][0] * (1.0 - hold * 0.7) - 0.45 * hold;
        for i in 0..2 {
            p.legs[i] += (0.3 + 0.1 * i as f32 - p.legs[i]) * fly;
            p.arms[i][1] += 0.3 * fly;
        }
        // 翅膀:飛的時候張開拍,平常摺在背上
        let tier = crate::wings::look_wing(q.lk).unwrap_or(0);
        let (fw, ff) = (crate::wings::folded(t + ph), crate::wings::flapping(t + ph, tier));
        p.wing = [fw[0] + (ff[0] - fw[0]) * fly, fw[1] + (ff[1] - fw[1]) * fly];
        let hurt = (q.ht / 0.25).clamp(0.0, 1.0);
        p.arms[0][1] += 0.5 * hurt;
        p.arms[1][1] += 0.5 * hurt;
        // 挖、放技能、看地圖…(gesture.rs),加上手上的東西
        let hop = hops.entry(q.id).or_insert((gesture::Hop::default(), if q.dead { 9.0 } else { 0.0 }));
        hop.0.step(!q.dead && gesture::Hop::airborne(&world, q.p, q.fly), dt);
        hop.0.arms(&mut p);
        let sh = q.gest.show(&p, q.held);
        let mut p = sh.pose;
        let low = hop.0.legs(&mut p);
        // 被打倒:往後倒下,躺一下才消失
        hop.1 = if q.dead { hop.1 + dt } else { 0.0 };
        let (back, lift, seen) = gesture::knocked(hop.1);
        if let Some(x) = sh.prop {
            props.now.insert(q.id, x);
        }
        st.0 = p;
        // 腳張開的時候身體低一點(腳才踩在地上);飛的時候上下飄
        let drop = 0.72 * (1.0 - p.legs[0].cos());
        let float = (t * 2.2 + ph).sin() * 0.05 * fly;
        tf.translation = Vec3::from_array(q.p) + Vec3::Y * (float - drop - sh.drop - low + lift);
        tf.rotation = Quat::from_rotation_y(q.a) * sh.turn * Quat::from_rotation_x(if q.dead { back } else { -0.35 * hurt });
        *vis = if seen { Visibility::Visible } else { Visibility::Hidden };
        if let Some(h) = bm.get(&q.id) {
            // 被打:不管天光火把,直接紅(火把加 1,亮度就是 1)
            let u = if q.ht > 0.0 {
                crate::mobview::CharUniform { tint: Vec4::new(1.0, 0.45, 0.45, 1.0) }
            } else {
                crate::mobview::CharUniform::lit(crate::mobview::torch_add(&chunks, q.p[0].floor() as i32, q.p[1] as i32 + 1, q.p[2].floor() as i32))
            };
            crate::mobview::set_char(&mut mats, h, u);
        }
    }
    for (l, mut tf) in &mut limbs {
        if let Some(st) = poses.get(&l.0) {
            *tf = st.0.tf(l.1);
        }
    }
    for (e, tag, mut node, mut txt, mut col, mut vis) in &mut tags {
        let Some(q) = others.iter().find(|q| q.id == tag.0) else {
            commands.entity(e).despawn();
            continue;
        };
        let top = Vec3::new(q.p[0], q.p[1] + 2.15, q.p[2]);
        let d = top.distance(eye);
        if inv.open || q.dead || d > 32.0 || crate::mobs::line_blocked(&world, eye.to_array(), top.to_array()) {
            *vis = Visibility::Hidden;
            continue;
        }
        let Ok(sp) = camera.world_to_viewport(ctf, top) else {
            *vis = Visibility::Hidden;
            continue;
        };
        let s = if q.j >= 0 && q.lv > 0 { format!("{} · Lv {}", q.name, q.lv) } else { q.name.clone() };
        if txt.0 != s {
            txt.0 = s;
        }
        let a = ((32.0 - d) / 4.0).min(1.0);
        col.0 = shirt(q.col).with_alpha(a).mix(&Color::WHITE.with_alpha(a), 0.45);
        node.left = px(sp.x - 80.0);
        node.top = px(sp.y - 10.0);
        *vis = Visibility::Visible;
    }
}
