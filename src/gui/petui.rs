//! 寵物頁(網頁版 drawPets):你的寵物、孵蛋中、圖鑑。還有頭上的名牌、改名字。

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::atlas::Atlas;
use crate::farm::season_text;
use crate::items;
use crate::jobs::Page;
use crate::pets::{self, PET_ICON0, PET_MAX, PETS};
use crate::ui::{Hit, Icons, Inv, UiFont, icon};
use crate::theme;
use crate::typein::{TypeIn, TypeSpot, shown};
use crate::Me;

const PINK: Color = Color::srgb(1.0, 0.48, 0.58);
/// 怪物的名牌:一般怪物白色、Boss 金色
const MOB_TAG: Color = Color::srgb(1.0, 0.94, 0.9);
const BOSS_TAG: Color = Color::srgb(1.0, 0.8, 0.28);
/// 名牌幾格內看得到(最後 2 格慢慢淡掉):寵物 9、怪物 16(跟牠發現你一樣遠)、Boss 32
const PET_TAG_R: f32 = 9.0;
pub const MOB_TAG_R: f32 = 16.0;
pub const BOSS_TAG_R: f32 = 32.0;
/// 正在改誰的名字:寵物的編號,或大地圖上第幾支旗子
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Named {
    Pet(u32),
    Mark(usize),
}

const OK: Color = Color::srgb(0.55, 0.9, 0.55);

/// 寵物頁上按得到的東西
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PetHit {
    Mode(u32),
    Call(u32),
    Free(u32),
    CallAll,
    Rename(u32),
}

/// 正在孵的蛋(寵物頁的「孵蛋中」)
pub struct EggRow {
    pub egg: u8,
    pub x: i32,
    pub z: i32,
    pub warm: bool,
    pub pct: i32,
}

fn text(p: &mut ChildSpawnerCommands, font: &UiFont, s: impl Into<String>, size: f32, c: Color) {
    p.spawn((Text::new(s), font.tf(size), TextColor(c)));
}
fn btn(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, h: PetHit, warn: bool) {
    p.spawn((
        Node { padding: UiRect::axes(px(10), px(4)), border_radius: BorderRadius::all(px(5)), ..default() },
        BackgroundColor(if warn { Color::srgba(0.85, 0.3, 0.3, 0.9) } else { theme::BTN }),
        Hit::Pet(h),
    ))
    .with_children(|c| text(c, font, label, 12.0, if warn { theme::ON_ACCENT } else { theme::DIM }));
}

pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, pets: &pets::PetsMut, day: u32, eggs: &[EggRow], icons: &Icons, font: &UiFont) {
    let all = pets.view();
    let mine: Vec<&pets::Pet> = all.mine().copied().collect();
    p.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
        text(
            r,
            font,
            format!("我的寵物 {} / {PET_MAX} · 圖鑑 {} / {}(馴服過 {} 種)", mine.len(), pets.seen_n(), PETS.len(), pets.tamed_n()),
            13.0,
            theme::DIM,
        );
        if !mine.is_empty() {
            btn(r, font, "全部叫過來", PetHit::CallAll, false);
        }
    });
    p.spawn(Node { column_gap: px(14), ..default() }).with_children(|row| {
        // 左邊:我的寵物、孵蛋中
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), width: px(470), height: px(470), overflow: Overflow::scroll_y(), ..default() })
            .with_children(|l| {
                if mine.is_empty() {
                    text(
                        l,
                        font,
                        "還沒有寵物。拿著野生動物最愛的食物對牠右鍵(有時要多餵幾次),牠就會跟你走。草叢、稀有作物和礦石裡偶爾藏著寵物蛋,放在地上就會孵化。",
                        13.0,
                        theme::DIM,
                    );
                }
                for q in &mine {
                    pet_row(l, inv, q, day, icons, font);
                }
                if !eggs.is_empty() {
                    text(l, font, "孵蛋中", 14.0, theme::INK);
                    for e in eggs {
                        l.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, flex_shrink: 0.0, ..default() }).with_children(|r| {
                            r.spawn((icon(icons, e.egg as items::Id), Node { width: px(22), height: px(22), ..default() }));
                            let warm = if e.warm { " · 竹燈籠保暖" } else { "" };
                            text(r, font, format!("{} · ({}, {}){warm}", crate::block::name(e.egg), e.x, e.z), 12.0, theme::DIM);
                            text(r, font, format!("{}%", e.pct), 12.0, theme::INK);
                        });
                    }
                }
            });
        // 右邊:圖鑑
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), width: px(290), height: px(470), overflow: Overflow::scroll_y(), ..default() })
            .with_children(|r| {
                text(r, font, "圖鑑", 14.0, theme::INK);
                for (k, d) in PETS.iter().enumerate() {
                    let seen = pets.seen >> k & 1 != 0;
                    let tamed = pets.tamed >> k & 1 != 0;
                    r.spawn((
                        Node { column_gap: px(8), padding: UiRect::all(px(4)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
                        BackgroundColor(if tamed { Color::srgba(0.4, 0.8, 0.4, 0.12) } else { theme::BTN_OFF }),
                    ))
                    .with_children(|c| {
                        if seen {
                            c.spawn((icon(icons, PET_ICON0 + k as items::Id), Node { width: px(32), height: px(32), flex_shrink: 0.0, ..default() }));
                        } else {
                            c.spawn(Node { width: px(32), height: px(32), justify_content: JustifyContent::Center, align_items: AlignItems::Center, flex_shrink: 0.0, ..default() })
                                .with_children(|q| text(q, font, "?", 18.0, theme::DIM));
                        }
                        c.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|x| {
                            x.spawn(Node { column_gap: px(6), ..default() }).with_children(|t| {
                                text(t, font, if seen { d.n } else { "???" }, 13.0, theme::INK);
                                if tamed {
                                    text(t, font, "✓ 馴服過", 11.0, OK);
                                } else if seen {
                                    text(t, font, "見過", 11.0, theme::DIM);
                                }
                            });
                            let wh = if d.w > 0.0 {
                                let habs: Vec<&str> = d.hab.iter().map(|&h| pets::hab_name(h)).collect();
                                format!("{} · {} · {}天", habs.join("、"), pets::time_name(d.time), season_text(d.sea))
                            } else {
                                "只能從龍蛋孵出來".into()
                            };
                            text(x, font, wh, 11.0, theme::DIM);
                            if seen {
                                text(x, font, format!("最愛:{}", items::name(d.food)), 11.0, theme::DIM);
                            }
                        });
                    });
                }
            });
    });
}

fn pet_row(p: &mut ChildSpawnerCommands, inv: &Inv, q: &pets::Pet, day: u32, icons: &Icons, font: &UiFont) {
    let d = &PETS[q.s];
    p.spawn((
        Node { column_gap: px(8), padding: UiRect::all(px(6)), border_radius: BorderRadius::all(px(6)), flex_shrink: 0.0, ..default() },
        BackgroundColor(theme::BTN_OFF),
    ))
    .with_children(|c| {
        c.spawn((icon(icons, PET_ICON0 + q.s as items::Id), Node { width: px(44), height: px(44), flex_shrink: 0.0, ..default() }));
        c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), flex_grow: 1.0, ..default() }).with_children(|x| {
            x.spawn(Node { column_gap: px(6), align_items: AlignItems::Center, ..default() }).with_children(|t| {
                // 名字:點一下改名(正在改的顯示輸入中的字和游標)
                let editing = inv.rename.as_ref().filter(|r| r.0 == Named::Pet(q.id));
                let (label, col) = match editing {
                    Some((_, s)) => (shown(s, &inv.pre), theme::GOLD),
                    None => (q.name.clone(), theme::INK),
                };
                let mut name = t.spawn((
                    Node {
                        padding: UiRect::axes(px(4), px(1)),
                        border_radius: BorderRadius::all(px(3)),
                        ..default()
                    },
                    BackgroundColor(if editing.is_some() { theme::WELL } else { Color::NONE }),
                    Hit::Pet(PetHit::Rename(q.id)),
                ));
                name.with_children(|n| text(n, font, label, 15.0, col));
                if editing.is_some() {
                    name.insert(TypeSpot);
                }
                let baby = if q.grown < 1.0 { format!("寶寶 {}%", (q.grown * 100.0).round()) } else { String::new() };
                text(t, font, format!("{}{baby}", d.n), 12.0, theme::DIM);
                text(t, font, q.hearts(), 13.0, PINK);
            });
            text(x, font, d.text, 12.0, theme::BLUE);
            let at = if q.mode == 1 { format!("待在 ({}, {})", q.hx.floor(), q.hz.floor()) } else { "跟著你".into() };
            text(
                x,
                font,
                format!(
                    "最愛:{} · {} · {} · {at}",
                    items::name(d.food),
                    if q.fed == day { "今天餵過了" } else { "今天還沒餵" },
                    if q.pat == day { "摸過了" } else { "還沒摸" }
                ),
                11.0,
                theme::DIM,
            );
            x.spawn(Node { column_gap: px(6), margin: UiRect::top(px(2)), ..default() }).with_children(|b| {
                btn(b, font, if q.mode == 1 { "跟我走" } else { "待在這裡" }, PetHit::Mode(q.id), false);
                btn(b, font, "叫過來", PetHit::Call(q.id), false);
                let armed = inv.free_arm.0 == q.id && inv.clock_now() - inv.free_arm.1 < 3.0;
                btn(b, font, if armed { "確定放生?" } else { "放生" }, PetHit::Free(q.id), armed);
            });
        });
    });
}

/// 按下寵物頁上的東西
pub fn press(h: PetHit, inv: &mut Inv, pets: &mut pets::Pen, atlas: &mut Atlas, window: &mut Window) {
    inv.dirty = true;
    if !matches!(h, PetHit::Rename(_)) {
        finish_rename(inv, pets, atlas, window, true);
    }
    match h {
        PetHit::Mode(id) => {
            pets.toggle_mode(id);
            pets.ask(id, "mode", "");
        }
        PetHit::Call(id) => {
            if let Some(q) = pets.list.iter_mut().find(|q| q.id == id) {
                q.mode = 0;
            }
            pets.calls.push(id);
            pets.ask(id, "call", "");
        }
        PetHit::CallAll => {
            let me = pets.me.clone();
            let ids: Vec<u32> = pets.list.iter().filter(|q| q.mine(&me)).map(|q| q.id).collect();
            for q in pets.list.iter_mut().filter(|q| q.mine(&me)) {
                q.mode = 0;
            }
            pets.calls.extend(ids);
            pets.ask(0, "callall", "");
        }
        PetHit::Free(id) => {
            let now = inv.clock_now();
            if inv.free_arm.0 == id && now - inv.free_arm.1 < 3.0 {
                inv.free_arm = (0, -9.0);
                if let Some(msg) = pets.free(id) {
                    inv.toast(msg);
                }
                pets.ask(id, "free", "");
            } else {
                inv.free_arm = (id, now); // 放生要按兩下
            }
        }
        PetHit::Rename(id) => {
            if inv.rename.as_ref().is_some_and(|r| r.0 == Named::Pet(id)) {
                return;
            }
            finish_rename(inv, pets, atlas, window, true);
            if let Some(q) = pets.list.iter().find(|q| q.id == id) {
                start_rename(inv, Named::Pet(id), q.name.clone(), window);
            }
        }
    }
}

/// 開始改名:s 是一開始就在那裡的字
pub fn start_rename(inv: &mut Inv, who: Named, s: String, window: &mut Window) {
    inv.rename = Some((who, s));
    inv.pre.clear();
    window.ime_enabled = true;
}

/// 改名結束:keep 就存起來(空的不算)
pub fn finish_rename(inv: &mut Inv, pets: &mut pets::Pen, atlas: &mut Atlas, window: &mut Window, keep: bool) {
    if let Some((who, s)) = inv.rename.take() {
        match who {
            Named::Pet(id) if keep => {
                pets.rename(id, &s);
                pets.ask(id, "name", &s);
            }
            Named::Mark(k) if keep => crate::atlas::rename(atlas, k, &s),
            _ => {}
        }
        window.ime_enabled = false;
        inv.pre.clear();
        inv.dirty = true;
    }
}

/// 改名字的時候:打字(中文輸入法打完的字也收)、Backspace、Enter 存、Esc 取消
pub fn type_name(
    mut input: TypeIn,
    mut net: ResMut<crate::mp::Net>,
    mut buttons: ResMut<ButtonInput<KeyCode>>,
    mut inv: ResMut<Inv>,
    mut pets: crate::pets::PetsMut,
    mut atlas: ResMut<Atlas>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    let (page, cap) = match inv.rename {
        None => {
            input.clear();
            return;
        }
        Some((Named::Pet(_), _)) => (Page::Pets, 8),
        Some((Named::Mark(_), _)) => (Page::Map, crate::marks::NAME),
    };
    if !inv.open || inv.page != page {
        finish_rename(&mut inv, &mut pets.pen(), &mut atlas, &mut window, true);
        return;
    }
    // 打的字只給名字用:不然打 c 會切換創造模式、Esc 會連面板一起關
    buttons.reset_all();
    let inv = &mut *inv;
    let t = input.read(&mut inv.pre, || net.paste());
    if let Some((_, s)) = inv.rename.as_mut() {
        t.apply(s, cap);
    }
    inv.dirty |= t.changed();
    if let Some(keep) = t.done {
        finish_rename(inv, &mut pets.pen(), &mut atlas, &mut window, keep);
    }
}

#[derive(Component)]
pub struct NameTag(usize);

/// 頭上的名牌:看得到的自己的寵物(名字和好感)、怪物(名字),牆後面的不顯示
pub fn name_tags(
    mut commands: Commands,
    world: Res<crate::world::World>, pets: crate::pets::PetsRef,
    mob_q: Query<&crate::mobs::Mob>,
    cam: Single<(&Camera, &GlobalTransform), With<Me>>,
    font: Res<UiFont>,
    mut tags: Query<(&NameTag, &mut Node, &mut Text, &mut TextColor, &mut TextShadow, &mut Visibility)>,
) {
    let (camera, ctf) = cam.into_inner();
    let eye = ctf.translation();
    let mut shown = Vec::new();
    // (字, 頭頂的位置, 幾格內看得到, 顏色)
    let mut want: Vec<(String, Vec3, f32, Color)> = Vec::new();
    for q in pets.view().0.into_iter().filter(|q| !q.wild) {
        want.push((format!("{} {}", q.name, q.hearts()), Vec3::new(q.x, q.y + q.h() + 0.35, q.z), PET_TAG_R, PINK));
    }
    for m in &mob_q {
        let kd = m.kind();
        // 血條上面一點(血條在模型頂上 0.18 格)
        let top = Vec3::new(m.x, m.y + (kd.h() + 0.18) * kd.sy + 0.3, m.z);
        let (r, c) = if kd.boss.is_some() { (BOSS_TAG_R, BOSS_TAG) } else { (MOB_TAG_R, MOB_TAG) };
        want.push((kd.n.to_string(), top, r, c));
    }
    for (s, top, r, c) in want {
        let d = top.distance(eye);
        if d > r || crate::mobs::line_blocked(&world, eye.to_array(), top.to_array()) {
            continue;
        }
        let Ok(sp) = camera.world_to_viewport(ctf, top) else { continue };
        // Boss 頭上的名字跑到畫面最上面時,不要壓在上方的 Boss 血條上(血條已經寫了名字)
        if c == BOSS_TAG && sp.y < crate::bossbar::TOP_H {
            continue;
        }
        shown.push((s, sp, c.with_alpha(((r - d) / 2.0).min(1.0))));
    }
    let mut n = 0;
    for (tag, mut node, mut txt, mut col, mut shadow, mut vis) in &mut tags {
        if let Some((s, sp, c)) = shown.get(tag.0) {
            if txt.0 != *s {
                txt.0 = s.clone();
            }
            node.left = px(sp.x - 60.0);
            node.top = px(sp.y - 10.0);
            col.0 = *c;
            // 黑色的影子:天空、雪地上也看得清楚,跟字一起淡掉
            shadow.color = Color::BLACK.with_alpha(0.75 * c.alpha());
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
        n = n.max(tag.0 + 1);
    }
    for k in n..shown.len() {
        commands.spawn((
            Text::new(""),
            font.tf(13.0),
            TextColor(Color::NONE),
            TextShadow::default(),
            TextLayout::justify(Justify::Center),
            Node { position_type: PositionType::Absolute, width: px(120), ..default() },
            Visibility::Hidden,
            NameTag(k),
        ));
    }
}
