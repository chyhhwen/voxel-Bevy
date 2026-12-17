//! 連線頁(第 8 段)、聊天、畫出一起玩的人。
//! 連線頁在背包的「連線」分頁:開房間 → 產生邀請碼(自動複製)→ 貼上朋友的回覆碼;
//! 或貼上朋友的邀請碼加入 → 回覆碼自動複製,傳回給房主。Enter 聊天。

use std::collections::HashMap;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::window::{Ime, PrimaryWindow};

use crate::mp::{MAX, Role, Typing};
use crate::people::{BODY, EYES, SHIRT, bake};
use crate::ui::{DIM, GOLD, Hit, Inv, UiFont};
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
}

fn text(p: &mut ChildSpawnerCommands, font: &UiFont, s: impl Into<String>, size: f32, c: Color) {
    p.spawn((Text::new(s), font.tf(size), TextColor(c)));
}

fn btn(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, h: NetHit, on: bool) {
    p.spawn((
        Node { padding: UiRect::axes(px(12), px(5)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
        BackgroundColor(if on { Color::srgba(0.35, 0.55, 0.85, 0.9) } else { Color::srgba(1.0, 1.0, 1.0, 0.12) }),
        Hit::Net(h),
    ))
    .with_children(|c| text(c, font, label, 14.0, Color::WHITE));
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

pub fn panel(p: &mut ChildSpawnerCommands, g: &Game, font: &UiFont) {
    let n = &g.net;
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(12), width: px(640), ..default() }).with_children(|c| {
        // 名字
        c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
            match &n.typing {
                Some(Typing::Name(s)) => {
                    text(r, font, format!("你的名字:{s}▏"), 16.0, GOLD);
                    text(r, font, "Enter 存 · Esc 取消(最多 10 個字)", 13.0, DIM);
                }
                _ => {
                    text(r, font, format!("你的名字:{}", n.name), 16.0, Color::WHITE);
                    if !n.on() && n.code.is_none() {
                        btn(r, font, "改名字", NetHit::Name, false);
                    }
                }
            }
        });
        match n.role {
            Role::Alone => {
                if n.making || n.code.is_some() {
                    text(c, font, "回覆碼(已經複製了)傳給房主,房主貼上就連得上。連上之後會自動進到房主的世界。", 14.0, Color::WHITE);
                    if let Some(code) = &n.code {
                        text(c, font, short(code), 13.0, DIM);
                    }
                    c.spawn(Node { column_gap: px(12), ..default() }).with_children(|r| {
                        if n.code.is_some() {
                            btn(r, font, "再複製一次", NetHit::Copy, false);
                        }
                        btn(r, font, "取消", NetHit::Leave, false);
                    });
                } else {
                    text(c, font, "跟朋友一起玩(電腦版、網頁版都可以)", 16.0, GOLD);
                    c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        btn(r, font, "開房間", NetHit::Open, true);
                        text(r, font, "你當房主,朋友來你的世界", 13.0, DIM);
                    });
                    c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        btn(r, font, "貼上邀請碼", NetHit::Join, false);
                        text(r, font, "先複製房主給你的邀請碼,再按這裡", 13.0, DIM);
                    });
                }
            }
            Role::Host => {
                text(c, font, format!("你的房間({} / {MAX} 人)", n.players.len() + 1), 16.0, GOLD);
                if n.making {
                    text(c, font, "正在做邀請碼…", 14.0, DIM);
                } else if let Some(code) = &n.code {
                    text(c, font, "邀請碼已經複製了:傳給朋友,朋友貼上後會給你一段回覆碼,複製回覆碼再按「貼上回覆碼」。", 14.0, Color::WHITE);
                    text(c, font, short(code), 13.0, DIM);
                }
                c.spawn(Node { column_gap: px(12), ..default() }).with_children(|r| {
                    btn(r, font, "產生邀請碼", NetHit::Invite, n.code.is_none() && !n.making);
                    if n.code.is_some() {
                        btn(r, font, "貼上回覆碼", NetHit::Accept, true);
                        btn(r, font, "再複製一次", NetHit::Copy, false);
                    }
                    btn(r, font, "關房間", NetHit::Close, false);
                });
                text(c, font, "一個邀請碼只能給一個人;每多邀一個人,按一次「產生邀請碼」。一起玩的地方是網頁版大小的 256 × 256(出生點周圍)。", 13.0, DIM);
            }
            Role::Guest => {
                let host = n.links.first().map(|h| h.name.clone()).unwrap_or_default();
                text(c, font, format!("在 {host} 的世界"), 16.0, GOLD);
                text(c, font, "背包、金幣、職業、裝備跟著你;這個世界是房主的,離開後回到自己的世界(自己的世界沒有動過)。", 13.0, DIM);
                c.spawn(Node { column_gap: px(12), ..default() }).with_children(|r| btn(r, font, "離開", NetHit::Leave, false));
            }
        }
        if n.on() {
            let mut who = vec![(n.name.clone(), n.col, true)];
            if n.guest()
                && let Some(h) = n.links.first()
            {
                who.push((h.name.clone(), 0, false));
            }
            for q in n.players.iter().filter(|q| !(n.guest() && q.id == 1)) {
                who.push((q.name.clone(), q.col, false));
            }
            c.spawn(Node { column_gap: px(14), flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|r| {
                for (name, col, me) in who {
                    text(r, font, if me { format!("● {name}(你)") } else { format!("● {name}") }, 14.0, shirt(col));
                }
            });
        }
        if !n.status.is_empty() {
            text(c, font, n.status.clone(), 14.0, if n.bad { Color::srgb(1.0, 0.45, 0.4) } else { Color::srgb(0.55, 0.9, 0.6) });
        }
        text(c, font, "連上之後按 Enter 聊天。兩台電腦的網路要能直接互通(大部分家裡、手機熱點都可以;有些公司、學校的網路會擋)。", 13.0, DIM);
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
        NetHit::Name => {
            g.net.typing = Some(Typing::Name(g.net.name.clone()));
            window.ime_enabled = true;
        }
    }
}

/// 打字:聊天(Enter 開始、Enter 送出、Esc 取消)、改名字。打字時其他按鍵不算數
#[allow(clippy::too_many_arguments)]
pub fn typing(
    mut keys: MessageReader<KeyboardInput>,
    mut ime: MessageReader<Ime>,
    mut buttons: ResMut<ButtonInput<KeyCode>>,
    mut inv: ResMut<Inv>,
    health: Res<crate::mobs::Health>, mut net: ResMut<crate::mp::Net>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if net.typing.is_none() {
        let start = buttons.just_pressed(KeyCode::Enter) && !inv.open && net.on() && !health.dead && inv.rename.is_none();
        keys.clear();
        ime.clear();
        if start {
            net.typing = Some(Typing::Chat(String::new()));
            window.ime_enabled = true;
            buttons.reset_all();
        }
        return;
    }
    // 改名字時面板關了:不改
    if matches!(net.typing, Some(Typing::Name(_))) && !inv.open {
        net.typing = None;
        window.ime_enabled = false;
        return;
    }
    let mut add = String::new();
    let mut done: Option<bool> = None;
    let mut back = 0;
    for e in ime.read() {
        if let Ime::Commit { value, .. } = e {
            add += value;
        }
    }
    for k in keys.read() {
        if !k.state.is_pressed() {
            continue;
        }
        match &k.logical_key {
            Key::Enter => done = Some(true),
            Key::Escape => done = Some(false),
            Key::Backspace => back += 1,
            Key::Character(c) if !window.ime_enabled || c.is_ascii() => add += c.as_str(),
            Key::Space => add.push(' '),
            _ => {}
        }
    }
    buttons.reset_all();
    let cap = if matches!(net.typing, Some(Typing::Name(_))) { 10 } else { 80 };
    if let Some(Typing::Chat(s) | Typing::Name(s)) = net.typing.as_mut() {
        for _ in 0..back {
            s.pop();
        }
        for c in add.chars().filter(|c| !c.is_control()) {
            if s.chars().count() < cap {
                s.push(c);
            }
        }
    }
    inv.dirty |= matches!(net.typing, Some(Typing::Name(_)));
    if let Some(keep) = done {
        match net.typing.take() {
            Some(Typing::Chat(s)) if keep => net.say_chat(&s),
            Some(Typing::Name(s)) if keep => net.set_name(&s),
            _ => {}
        }
        window.ime_enabled = false;
        inv.dirty = true;
    }
}

#[derive(Component)]
pub struct ChatHud;

/// 左下角的聊天(12 秒後淡掉;打字時全部顯示)
pub fn chat_hud(mut commands: Commands, net: Res<crate::mp::Net>, font: Res<UiFont>, hud: Query<(&mut Text, &mut Visibility), With<ChatHud>>) {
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
        lines.push(format!("說:{s}▏(Enter 送出 · Esc 取消)"));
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

// ---- 一起玩的人:跟網頁版一樣的方塊人,上衣是自己的顏色 ----

#[derive(Component)]
pub struct Buddy(u32);
#[derive(Component)]
pub struct BuddyLimb(u32, u8);
#[derive(Component)]
pub struct BuddyTag(u32);

#[derive(Resource, Default)]
pub struct Buddies {
    mats: HashMap<u32, Handle<StandardMaterial>>,
}

/// 腳(0、1)和手(2、3)轉的支點高度
const PIVOT: [f32; 4] = [0.72, 0.72, 1.34, 1.34];

#[allow(clippy::too_many_arguments)]
pub fn draw_players(
    mut commands: Commands,
    world: Res<crate::world::World>, chunks: Res<crate::Chunks>, clock: Res<crate::Clock>, net: Res<crate::mp::Net>,
    inv: Res<Inv>,
    font: Res<UiFont>,
    mut b: ResMut<Buddies>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Single<(&Camera, &GlobalTransform), With<Me>>,
    mut bodies: Query<(Entity, &Buddy, &mut Transform, &mut Visibility), (Without<BuddyLimb>, Without<Me>)>,
    mut limbs: Query<(&BuddyLimb, &mut Transform), (Without<Buddy>, Without<Me>)>,
    mut tags: Query<(Entity, &BuddyTag, &mut Node, &mut Text, &mut TextColor, &mut Visibility), Without<Buddy>>,
) {
    let others = &net.players;
    // 新來的:做一個
    for q in others {
        if b.mats.contains_key(&q.id) {
            continue;
        }
        let mat = mats.add(StandardMaterial { unlit: true, ..default() });
        b.mats.insert(q.id, mat.clone());
        let mut still: Vec<[f32; 8]> = vec![BODY[2], BODY[5]];
        still.extend_from_slice(&EYES);
        for x in still.iter_mut() {
            x[7] = 0.0;
        }
        let parts: [([f32; 8], u8); 4] = [(BODY[0], 0), (BODY[1], 1), (BODY[3], 2), (BODY[4], 3)];
        commands
            .spawn((Transform::from_translation(Vec3::from_array(q.p)), Visibility::Visible, Buddy(q.id)))
            .with_children(|c| {
                if let Some(m) = bake(&still, 1, q.col, 0.0) {
                    c.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), Transform::default()));
                }
                for (mut bx, k) in parts {
                    bx[7] = 0.0;
                    if let Some(m) = bake(&[bx], 1, q.col, 0.0) {
                        c.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), Transform::default(), BuddyLimb(q.id, k)));
                    }
                }
            });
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
    }
    let (camera, ctf) = cam.into_inner();
    let eye = ctf.translation();
    let (sun_el, dayf, _) = crate::sun_now(clock.tod);
    let light = (sun_el * 1.4 + 0.5).clamp(0.22, 1.0) * if clock.weather != 0 { 0.72 } else { 1.0 };
    let sky = (light * 0.7 + dayf * 0.4).min(1.0);
    for (e, bd, mut tf, mut vis) in &mut bodies {
        let Some(q) = others.iter().find(|q| q.id == bd.0) else {
            commands.entity(e).despawn();
            continue;
        };
        tf.translation = Vec3::from_array(q.p);
        tf.rotation = Quat::from_rotation_y(q.a);
        *vis = if q.dead { Visibility::Hidden } else { Visibility::Visible };
        let tq = chunks.torch_at(q.p[0].floor() as i32, q.p[1] as i32 + 1, q.p[2].floor() as i32) as f32 / 14.0;
        let br = sky.max((sky + tq * tq * 0.9).min(1.0));
        if let Some(mut m) = b.mats.get(&q.id).and_then(|h| mats.get_mut(h)) {
            m.base_color = if q.ht > 0.0 { Color::srgb(1.0, 0.45, 0.45) } else { Color::srgb(br, br, br) };
        }
    }
    for (l, mut tf) in &mut limbs {
        let Some(q) = others.iter().find(|q| q.id == l.0) else { continue };
        let s = (q.t).sin() * 0.7 * q.amp;
        let ang = if l.1 == 0 || l.1 == 3 { s } else { -s };
        let rot = Quat::from_rotation_x(ang);
        let y0 = PIVOT[l.1 as usize];
        tf.rotation = rot;
        tf.translation = Vec3::new(0.0, y0, 0.0) + rot * Vec3::new(0.0, -y0, 0.0);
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
