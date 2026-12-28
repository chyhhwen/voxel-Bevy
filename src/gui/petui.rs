//! 寵物頁(網頁版 drawPets):你的寵物、孵蛋中、圖鑑。還有頭上的名牌、改名字。

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::atlas::Atlas;
use crate::band::{self, Band};
use crate::farm::season_text;
use crate::items;
use crate::jobs::Page;
use crate::mobs::KINDS;
use crate::pets::{self, PET_ICON0, PET_MAX, PETS};
use crate::ui::{Hit, Icons, Inv, UiFont, icon};
use crate::theme;
use crate::typein::{TypeIn, TypeSpot, shown};
use crate::Me;

const PINK: Color = Color::srgb(1.0, 0.48, 0.58);
/// 怪物的名牌:一般怪物白色、Boss 金色
const MOB_TAG: Color = Color::srgb(1.0, 0.94, 0.9);
/// 收服的妖怪:亮綠色
const ALLY_TAG: Color = Color::srgb(0.66, 1.0, 0.62);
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
    /// 祠(位置)
    Shrine([i32; 3]),
}

/// 寵物頁上按得到的東西
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PetHit {
    Mode(u32),
    Call(u32),
    Free(u32),
    CallAll,
    Rename(u32),
    /// 平常晚上帶這一隻妖怪(第幾格)
    Lead(usize),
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
fn btn(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, h: PetHit, on: bool) {
    theme::button(p, font, label, Hit::Pet(h), on);
}

pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, pets: &pets::PetsMut, band: &Band, day: u32, eggs: &[EggRow], icons: &Icons, font: &UiFont) {
    let all = pets.view();
    let mine: Vec<&pets::Pet> = all.mine().copied().collect();
    p.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|r| {
        text(
            r,
            font,
            format!("我的寵物 {}/{PET_MAX}", mine.len()),
            17.0,
            theme::DIM,
        );
        if !mine.is_empty() {
            btn(r, font, "全部叫過來", PetHit::CallAll, false);
        }
    });
    p.spawn(Node { column_gap: px(14), ..default() }).with_children(|row| {
        // 左邊:我的寵物、孵蛋中
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), width: px(500), height: px(530), overflow: Overflow::scroll_y(), ..default() })
            .with_children(|l| {
                if mine.is_empty() {
                    text(
                        l,
                        font,
                        "拿野生動物最愛的食物對牠按右鍵,多餵幾次,牠就會跟你走。",
                        18.0,
                        theme::DIM,
                    );
                }
                for q in &mine {
                    pet_row(l, inv, q, day, icons, font);
                }
                if !eggs.is_empty() {
                    text(l, font, "孵蛋中", 17.0, theme::INK);
                    for e in eggs {
                        l.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, flex_shrink: 0.0, ..default() }).with_children(|r| {
                            r.spawn((icon(icons, e.egg as items::Id), Node { width: px(32), height: px(32), ..default() }));
                            let warm = if e.warm { ",有保暖" } else { "" };
                            text(r, font, format!("{} 在 X {} Z {}{warm}", crate::block::name(e.egg), e.x, e.z), 15.0, theme::DIM);
                            text(r, font, format!("{}%", e.pct), 17.0, theme::INK);
                        });
                    }
                }
            });
        // 右邊:圖鑑
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), width: px(400), height: px(530), overflow: Overflow::scroll_y(), ..default() })
            .with_children(|r| {
                yokai(r, band, icons, font);
                text(r, font, format!("圖鑑 {}/{}", pets.seen_n(), PETS.len()), 17.0, theme::INK);
                for (k, d) in PETS.iter().enumerate() {
                    let seen = pets.seen >> k & 1 != 0;
                    let tamed = pets.tamed >> k & 1 != 0;
                    r.spawn((
                        Node { column_gap: px(10), align_items: AlignItems::Center, padding: UiRect::axes(px(8), px(5)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
                        BackgroundColor(if tamed { Color::srgba(0.4, 0.8, 0.4, 0.12) } else { theme::BTN_OFF }),
                    ))
                    .with_children(|c| {
                        if seen {
                            c.spawn((icon(icons, PET_ICON0 + k as items::Id), Node { width: px(40), height: px(40), flex_shrink: 0.0, ..default() }));
                        } else {
                            c.spawn(Node { width: px(40), height: px(40), justify_content: JustifyContent::Center, align_items: AlignItems::Center, flex_shrink: 0.0, ..default() })
                                .with_children(|q| text(q, font, "?", 18.0, theme::DIM));
                        }
                        c.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|x| {
                            text(x, font, if seen { d.n } else { "???" }, 17.0, if tamed { theme::OK } else { theme::INK });
                            let wh = if d.w > 0.0 {
                                let habs: Vec<&str> = d.hab.iter().map(|&h| pets::hab_name(h)).collect();
                                format!("{} · {} · {}天", habs.join("、"), pets::time_name(d.time), season_text(d.sea))
                            } else {
                                "只能從龍蛋孵出來".into()
                            };
                            text(x, font, wh, 14.0, theme::DIM);
                        });
                        // 最愛的食物
                        if seen {
                            c.spawn((icon(icons, d.food), Node { width: px(32), height: px(32), flex_shrink: 0.0, ..default() }));
                        }
                    });
                }
            });
    });
}

/// 收服的妖怪:12 格,點一下換平常晚上帶哪一隻(金框)
fn yokai(p: &mut ChildSpawnerCommands, band: &Band, icons: &Icons, font: &UiFont) {
    text(p, font, format!("我的百鬼 {}/{}", band.n(), band::all()), 17.0, theme::INK);
    let how = match band.got {
        0 => "拿契約符貼在妖怪身上就能收服。符用破傘紙和暗核做".to_string(),
        _ => format!("天黑後跟著你:{}。百鬼夜行那晚全部都來", KINDS[band::kind(band.lead)].n),
    };
    text(p, font, how, 14.0, theme::DIM);
    p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(6), row_gap: px(6), flex_shrink: 0.0, margin: UiRect::bottom(px(8)), ..default() }).with_children(|r| {
        for s in 0..band::all() {
            let on = band.has(s) && band.lead == s;
            let mut c = r.spawn((
                Node { width: px(56), height: px(56), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(5)), ..default() },
                BackgroundColor(if band.has(s) { Color::srgba(1.0, 0.7, 0.36, 0.14) } else { theme::BTN_OFF }),
                BorderColor::all(if on { theme::GOLD } else { Color::NONE }),
            ));
            if band.has(s) {
                c.insert(Hit::Pet(PetHit::Lead(s)));
                c.with_children(|q| _ = q.spawn((icon(icons, items::mob_charm(band::kind(s))), Node { width: px(44), height: px(44), ..default() })));
            } else {
                c.with_children(|q| text(q, font, "?", 18.0, theme::DIM));
            }
        }
    });
}

fn pet_row(p: &mut ChildSpawnerCommands, inv: &Inv, q: &pets::Pet, day: u32, icons: &Icons, font: &UiFont) {
    let d = &PETS[q.s];
    p.spawn((
        Node { column_gap: px(8), padding: UiRect::all(px(6)), border_radius: BorderRadius::all(px(6)), flex_shrink: 0.0, ..default() },
        BackgroundColor(theme::BTN_OFF),
    ))
    .with_children(|c| {
        c.spawn((icon(icons, PET_ICON0 + q.s as items::Id), Node { width: px(56), height: px(56), flex_shrink: 0.0, ..default() }));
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
                name.with_children(|n| text(n, font, label, 18.0, col));
                if editing.is_some() {
                    name.insert(TypeSpot);
                }
                let baby = if q.grown < 1.0 { format!("寶寶 {}%", (q.grown * 100.0).round()) } else { String::new() };
                text(t, font, format!("{} {baby}", d.n), 15.0, theme::DIM);
                text(t, font, q.hearts(), 16.0, PINK);
            });
            text(x, font, d.text, 15.0, theme::BLUE);
            // 今天還能做的事、牠在哪;都做過了、跟著你就不寫
            let mut now: Vec<String> = Vec::new();
            if q.fed != day {
                now.push(format!("餵{}", items::name(d.food)));
            }
            if q.pat != day {
                now.push("摸摸牠".into());
            }
            if q.mode == 1 {
                now.push(format!("待在 X {} Z {}", q.hx.floor(), q.hz.floor()));
            }
            if !now.is_empty() {
                text(x, font, now.join(" · "), 15.0, theme::DIM);
            }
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
pub fn press(h: PetHit, inv: &mut Inv, pets: &mut pets::Pen, band: &mut Band, atlas: &mut Atlas, window: &mut Window) {
    inv.dirty = true;
    if !matches!(h, PetHit::Rename(_)) {
        finish_rename(inv, pets, atlas, window, true);
    }
    match h {
        PetHit::Lead(s) if band.has(s) => band.lead = s,
        PetHit::Lead(_) => {}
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
            // 清單在 Story 裡:shrine::tick 拿去改
            Named::Shrine(p) if keep => inv.shrine_name = Some((p, s)),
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
        Some((Named::Shrine(p), _)) => (Page::Shrine(p), crate::shrine::NAME),
    };
    if !inv.open || inv.page != page {
        finish_rename(&mut inv, &mut pets.pen(), &mut atlas, &mut window, true);
        return;
    }
    // 打的字只給名字用:不然打 c 會切換創造模式、Esc 會連面板一起關。手把的「關掉」只有按鍵、沒有字,先記著
    let esc = buttons.just_pressed(KeyCode::Escape);
    buttons.reset_all();
    let inv = &mut *inv;
    let t = input.read(&mut inv.pre, || net.paste());
    if let Some((_, s)) = inv.rename.as_mut() {
        t.apply(s, cap);
    }
    inv.dirty |= t.changed();
    if let Some(keep) = t.done.or(esc.then_some(false)) {
        finish_rename(inv, &mut pets.pen(), &mut atlas, &mut window, keep);
    }
}

#[derive(Component)]
pub struct NameTag(usize);

/// 頭上的名牌:看得到的自己的寵物(名字和好感)、怪物(名字),牆後面的不顯示
pub fn name_tags(
    mut commands: Commands,
    world: Res<crate::world::World>, pets: crate::pets::PetsRef,
    mob_q: Query<&crate::mobs::Mob>, ally_q: Query<&crate::mobs::Ally>,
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
    for m in mob_q.iter().filter(|m| m.en <= 0.0) {
        let kd = m.kind();
        // 血條上面一點(血條在模型頂上 0.18 格)
        let top = Vec3::new(m.x, m.y + (kd.h() + 0.18) * kd.sy + 0.3, m.z);
        let (r, c) = if kd.boss.is_some() { (BOSS_TAG_R, BOSS_TAG) } else { (MOB_TAG_R, MOB_TAG) };
        want.push((m.name(), top, r, c));
    }
    // 收服的妖怪(連線時別人的也標):跟野生的分得出來
    for a in ally_q.iter().filter(|a| a.k >= crate::mobs::ALLY_KINDS.len()) {
        let kd = crate::mobs::ally_kind(a.k);
        let s = if a.ghost.is_none() { format!("你的{}", kd.n) } else { kd.n.to_string() };
        want.push((s, Vec3::new(a.x, a.y + kd.h() * kd.sy + 0.4, a.z), MOB_TAG_R, ALLY_TAG));
    }
    for (s, top, r, c) in want {
        let d = top.distance(eye);
        if d > r || crate::mobs::line_blocked(&world, eye.to_array(), top.to_array()) {
            continue;
        }
        let Ok(sp) = camera.world_to_viewport(ctf, top) else { continue };
        let sp = crate::theme::on_ui(sp);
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
            crate::theme::shadow(),
            TextLayout::justify(Justify::Center),
            Node { position_type: PositionType::Absolute, width: px(120), ..default() },
            Visibility::Hidden,
            crate::theme::BEHIND,
            NameTag(k),
        ));
    }
}
