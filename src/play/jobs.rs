//! 職業的畫面:放技能(Z、V)、快捷欄上面的等級和魔力條、技能按鈕、選職業、選派系、職業頁(J)。
//! 規則都在 rpg.rs;這裡只管按鍵和畫面。照網頁版 castSlot / drawRpgHud / drawJobPage / showJobPick / showFacPick。

use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};

use crate::bind::Act;
use crate::fx::{FxLook, FxPart};
use crate::icons::ROD_ICON;
use crate::items::{self, Id, Slot};
use crate::mobs::{self, Puff};
use crate::rpg::{self, FACTIONS, FAC_LV, JOBS, News, Rpg, SKILLS, TREE_ROWS};
use crate::ui::{self, Hit, Inv, UiFont};
use crate::theme;
use crate::{Game, Me};

/// 職業的顏色(技能書的書皮也是這個顏色)
pub const JOB_COL: [[u8; 3]; 4] = [[196, 60, 52], [64, 150, 80], [60, 110, 200], [132, 80, 190]];
pub fn job_color(j: usize) -> Color {
    let c = JOB_COL[j];
    Color::srgb_u8(c[0], c[1], c[2])
}
/// 放技能時手上拿的東西
pub fn weapon_of(j: usize) -> Id {
    [120, items::BOW, items::STAFF, ROD_ICON][j]
}
const KEYS: [Act; 2] = [Act::Skill1, Act::Skill2];
const GOLD: Color = Color::srgb(0.95, 0.78, 0.3);
/// 小字的底:站在雪地上也看得清楚
const DARK: Color = Color::srgba(0.0, 0.0, 0.0, 0.8);

/// 面板現在顯示什麼
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Bag,
    /// 合成(背包旁邊的分頁)
    Craft,
    Job,
    PickJob,
    PickFac,
    /// 料理頁、品種圖(farmui.rs)
    Cook,
    Tree,
    /// 魚圖鑑(farmui.rs)
    Fish,
    /// 寵物頁(petui.rs)
    Pets,
    /// 市集(market.rs)
    Shop,
    /// 跟第幾個村民說話、成就、設定(talkui.rs)
    Talk(usize),
    /// 祠的清單(對著哪一座祠打開的,shrine.rs)
    Shrine([i32; 3]),
    /// 大地圖(atlas.rs)
    Map,
    Prog,
    Menu,
    /// 設定按鍵(bind.rs),從設定頁進去
    Keys,
    /// 連線(netui.rs)
    Net,
}

/// 職業頁、選職業、選派系上的按鈕
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum JobHit {
    Pick(usize),
    Fac(usize),
    FacLater,
    OpenFac,
    Buy(usize),
    Bar(usize, usize),
    Reset,
    Change,
    Cancel,
}

// ---- 快捷欄上面的等級、魔力、經驗,和技能按鈕 ----

#[derive(Component, Clone, Copy, PartialEq)]
pub enum HudText {
    Lv,
    Mp,
    Buff,
    Key(usize),
}
/// 第幾個按鈕上的技能小圖
#[derive(Component)]
pub struct SkillFace(usize);
#[derive(Component, Clone, Copy, PartialEq)]
pub enum HudBar {
    /// 整排(還沒選職業就藏起來)
    Row,
    MpFill,
    XpFill,
    Btn,
    Cd(usize),
}

/// 快捷欄上面:生命條(一直都在,創造模式藏起來);右邊 Lv、魔力條(上面寫數字)、金色的經驗條、正在作用的戰吼、鷹眼、盾牆、光盾
pub fn spawn_bar(p: &mut ChildSpawnerCommands, font: &UiFont) {
    p.spawn(Node { width: px(442), column_gap: px(8), align_items: AlignItems::Start, ..default() }).with_children(|r| {
        // 生命條:跟魔力條一樣高,下面空一條經驗條的高度好對齊
        r.spawn((Node { flex_direction: FlexDirection::Column, row_gap: px(2), width: px(176), ..default() }, crate::ui::HpBar::Box))
            .with_children(|c| {
                c.spawn((
                    Node { height: px(18), border_radius: BorderRadius::all(px(5)), overflow: Overflow::clip(), ..default() },
                    BackgroundColor(crate::ui::HP_BG),
                    Outline::new(px(1), px(0), Color::srgba(0.0, 0.0, 0.0, 0.5)),
                ))
                .with_children(|b| {
                    b.spawn((
                        Node { width: percent(100), height: percent(100), ..default() },
                        BackgroundGradient::from(LinearGradient::to_right(vec![
                            ColorStop::auto(Color::srgb_u8(0xc8, 0x34, 0x4c)),
                            ColorStop::auto(crate::ui::HP_RED),
                            ColorStop::auto(Color::srgb_u8(0xf4, 0x8a, 0x8e)),
                        ])),
                        crate::ui::HpBar::Fill,
                    ));
                    b.spawn((Node { position_type: PositionType::Absolute, width: percent(100), justify_content: JustifyContent::Center, ..default() },))
                        .with_children(|t| {
                            t.spawn((Text::new(""), font.tf(12.0), crate::theme::shadow(), crate::ui::HpBar::Text));
                        });
                });
            });
        r.spawn((Node { column_gap: px(6), align_items: AlignItems::Start, ..default() }, Visibility::Hidden, HudBar::Row))
        .with_children(|r| {
            r.spawn((
                Node { padding: UiRect::axes(px(6), px(1)), border_radius: BorderRadius::all(px(4)), ..default() },
                BackgroundColor(DARK),
            ))
            .with_children(|t| {
                t.spawn((Text::new("Lv 1"), font.tf(13.0), TextColor(GOLD), TextLayout::no_wrap(), HudText::Lv));
            });
            r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), width: px(176), ..default() }).with_children(|c| {
                c.spawn((
                    Node { height: px(18), border_radius: BorderRadius::all(px(5)), overflow: Overflow::clip(), ..default() },
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.2, 0.75)),
                    Outline::new(px(1), px(0), Color::srgba(0.0, 0.0, 0.0, 0.5)),
                ))
                .with_children(|b| {
                    b.spawn((
                        Node { width: percent(100), height: percent(100), ..default() },
                        BackgroundGradient::from(LinearGradient::to_right(vec![
                            ColorStop::auto(Color::srgb_u8(0x3a, 0x6e, 0xe8)),
                            ColorStop::auto(Color::srgb_u8(0x6c, 0xc4, 0xff)),
                        ])),
                        HudBar::MpFill,
                    ));
                    b.spawn((
                        Node { position_type: PositionType::Absolute, width: percent(100), justify_content: JustifyContent::Center, ..default() },
                    ))
                    .with_children(|t| {
                        t.spawn((Text::new(""), font.tf(12.0), crate::theme::shadow(), HudText::Mp));
                    });
                });
                c.spawn((Node { height: px(3), border_radius: BorderRadius::all(px(2)), overflow: Overflow::clip(), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5))))
                    .with_children(|b| {
                        b.spawn((Node { width: percent(0), height: percent(100), ..default() }, BackgroundColor(GOLD), HudBar::XpFill));
                    });
            });
            // 掛在這一排的右邊外面:字再長也不會把等級和魔力條擠扁
            r.spawn((
                Text::new(""),
                font.tf(12.0),
                crate::theme::shadow(),
                TextColor(Color::srgb(1.0, 0.9, 0.6)),
                TextLayout::no_wrap(),
                Node { position_type: PositionType::Absolute, left: percent(100), margin: UiRect::left(px(6)), ..default() },
                HudText::Buff,
            ));
        });
    });
}

/// 快捷欄右邊的兩個技能按鈕:框裡只有圖,按鍵寫在框的右邊
pub fn spawn_skills(row: &mut ChildSpawnerCommands, font: &UiFont) {
    for i in 0..2 {
        row.spawn((
            Node {
                width: px(52),
                height: px(52),
                margin: UiRect::left(px(if i == 0 { 10 } else { 4 })),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::all(px(8)),
                align_self: AlignSelf::Center,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.25)),
            Visibility::Hidden,
            HudBar::Btn,
        ))
        .with_children(|b| {
            b.spawn((ImageNode::default(), Node { width: px(48), height: px(48), border_radius: BorderRadius::all(px(6)), ..default() }, SkillFace(i)));
            // 冷卻:從上面蓋下來的暗色
            b.spawn((Node { position_type: PositionType::Absolute, top: px(0), left: px(0), width: percent(100), height: percent(0), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7)), HudBar::Cd(i)));
        });
        row.spawn((
            Text::new(""),
            font.tf(13.0),
            TextLayout::no_wrap(),
            Node { align_self: AlignSelf::End, padding: UiRect::horizontal(px(4)), border_radius: BorderRadius::all(px(4)), ..default() },
            BackgroundColor(DARK),
            Visibility::Hidden,
            HudBar::Btn,
            HudText::Key(i),
        ));
    }
}

/// 每幀:等級、魔力、經驗、技能按鈕(冷卻、魔力不夠變暗、還沒學會半透明)、作用中的效果
pub fn hud(
    health: Res<crate::mobs::Health>,
    rpg: Res<crate::rpg::Rpg>,
    inv: Res<Inv>,
    icons: Res<ui::Icons>,
    mut texts: Query<(&HudText, &mut Text)>,
    mut bars: Query<(&HudBar, &mut Node, &mut Visibility)>,
    mut faces: Query<(&SkillFace, &mut ImageNode)>,
) {
    let r = &rpg;
    if r.job.is_none() {
        for (b, _, mut v) in &mut bars {
            if matches!(b, HudBar::Row | HudBar::Btn) {
                *v = Visibility::Hidden;
            }
        }
        return;
    }
    let creative = inv.creative;
    let mx = r.max_mp();
    let bar = r.skill_bar();
    // 收 Mut 才不會一碰就算改過:沒變的字不必每一格重新排版
    let set = |mut t: Mut<Text>, s: String| {
        if t.0 != s {
            t.0 = s;
        }
    };
    for (h, t) in &mut texts {
        match *h {
            HudText::Lv => set(t, format!("Lv {}", r.lv)),
            HudText::Mp => set(t, format!("魔力 {} / {}", r.mp.floor() as i32, mx)),
            HudText::Buff => {
                let mut v = Vec::new();
                if r.roar > 0.0 {
                    v.push(format!("戰吼 {}", r.roar.ceil() as i32));
                }
                if r.eagle > 0.0 {
                    v.push(format!("鷹眼 {}", r.eagle.ceil() as i32));
                }
                if health.wall > 0.0 {
                    v.push(format!("盾牆 {}", health.wall.ceil() as i32));
                }
                if health.ward > 0.0 {
                    v.push(format!("光盾 {} 點", health.wd));
                }
                set(t, v.join(" · "));
            }
            HudText::Key(i) => set(t, KEYS[i].name().into()),
        }
    }
    for (f, mut im) in &mut faces {
        let k = bar[f.0];
        if im.image != icons.skill[k] {
            im.image = icons.skill[k].clone();
        }
        // 還沒學會:淡淡的;魔力不夠:暗紅
        im.color = if !r.learn.contains(&k) {
            Color::srgba(1.0, 1.0, 1.0, 0.3)
        } else if !creative && r.mp < r.sk_mp(k) as f32 {
            Color::srgb(0.6, 0.3, 0.36)
        } else {
            Color::WHITE
        };
    }
    for (b, mut n, mut v) in &mut bars {
        match *b {
            HudBar::Row => *v = Visibility::Inherited,
            HudBar::MpFill => n.width = percent(100.0 * (r.mp / mx as f32).clamp(0.0, 1.0)),
            HudBar::XpFill => {
                let f = if r.lv >= rpg::LV_MAX { 1.0 } else { r.xp as f32 / rpg::xp_need(r.lv) as f32 };
                n.width = percent(100.0 * f.clamp(0.0, 1.0));
            }
            HudBar::Btn => *v = Visibility::Inherited,
            HudBar::Cd(i) => {
                let k = bar[i];
                let full = r.sk_cd(k).max(0.01);
                n.height = percent(100.0 * (r.cd[k] / full).clamp(0.0, 1.0));
            }
        }
    }
}

// ---- 放技能 ----

/// Z、V 放技能;通知(升級、熟練度、學會);第一次玩先選職業;到 Lv 5 選派系
#[allow(clippy::too_many_arguments)]
pub fn cast(
    keys: Res<ButtonInput<KeyCode>>,
    mut g: Game,
    mut inv: ResMut<Inv>,
    me: Single<(&mut Me, &Transform)>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut asked: Local<bool>,
) {
    let (mut me, tf) = me.into_inner();
    // 第一次玩:先選職業
    if g.rpg.job.is_none() && !*asked && me.ready && !inv.open && !g.health.dead {
        *asked = true;
        open_page(&mut inv, &mut cursor, Page::PickJob);
    }
    for i in 0..2 {
        if !KEYS[i].hit(&keys) || inv.open || !me.ready || g.health.dead {
            continue;
        }
        if g.rpg.job.is_none() {
            inv.show_hint(format!("還沒選職業:按 {} 選一個", Act::Job.name()), 1.6);
            continue;
        }
        cast_now(&mut g, &mut inv, &mut me, tf.forward().to_array(), i);
    }
    // 通知
    let news = std::mem::take(&mut g.rpg.news);
    if !news.is_empty() && inv.open {
        inv.dirty = true;
    }
    for n in news {
        let r = &g.rpg;
        match n {
            News::LevelUp(lv, up) => {
                let mut s = format!("升到 Lv {lv}!魔力上限 {}", r.max_mp());
                if (lv - up + 1..=lv).any(|l| l % 5 == 0) {
                    s += " · 生命多一顆心";
                }
                if lv >= FAC_LV {
                    s += &format!(" · 技能樹 +{} 點", up.min(lv - FAC_LV + 1));
                }
                inv.toast(s);
                let p = me.body.pos;
                g.fx.puff(&Puff::glyph([p[0], p[1] + 1.2, p[2]], 0xffd766, 16, 1.0, 2.0));
            }
            News::Rank(k, rank) => inv.toast(format!("「{}」熟練度升到 {rank}!更強,冷卻也更短", SKILLS[k].n)),
            News::Learned(k) => {
                let on = r.skill_bar().contains(&k);
                let tail = if on { String::new() } else { format!(":按 {} 打開職業頁,可以換到 {} / {}", Act::Job.name(), KEYS[0].name(), KEYS[1].name()) };
                inv.toast(format!("學會了「{}」{tail}", SKILLS[k].n));
            }
            News::FacReady => {
                inv.toast(format!("{}到了 Lv {FAC_LV},可以選派系", r.job.map_or("", |j| JOBS[j].n)));
                if !inv.open && !g.health.dead {
                    open_page(&mut inv, &mut cursor, Page::PickFac);
                }
            }
        }
    }
}

/// 放第 i 個按鈕的技能(Z 或 V),結果交給 give_loot
pub fn cast_now(g: &mut Game, inv: &mut Inv, me: &mut Me, look: [f32; 3], i: usize) {
    let creative = inv.creative;
    let mut out = mobs::Out::default();
    let Game { world, mobs, health, rpg, clock, mob_q, arrow_q, ally_q, .. } = g;
    let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
    let mut rnd = || clock.rnd();
    let mut c = rpg::Cast { world, me: &mut me.body, look, mobs: &mut herd, hp: health, creative, out: &mut out, rnd: &mut rnd };
    let done = rpg.cast(i, &mut c);
    if let Err(msg) = &done
        && !msg.is_empty()
    {
        inv.show_hint(msg.clone(), 1.6);
    }
    drop(herd);
    if done.is_ok() {
        g.sfx.play(crate::sound::Snd::Cast);
    }
    let p = me.body.pos;
    let heals = std::mem::take(&mut out.heals);
    crate::give_loot(g, inv, p, out);
    for (at, n) in heals {
        crate::mp::heal_friends(g, at, n);
    }
}

pub fn open_page(inv: &mut Inv, cursor: &mut CursorOptions, page: Page) {
    ui::set_open(inv, cursor, true);
    inv.page = page;
    inv.dirty = true;
}

/// 特效:粒子動、光圈畫線
pub fn draw_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut fx: ResMut<crate::fx::Fx>,
    mut look: ResMut<FxLook>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(&mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>), With<FxPart>>,
    mut gizmos: Gizmos,
) {
    fx.tick(time.delta_secs().min(0.1));
    crate::fx::draw(&mut commands, &fx, &mut look, &mut mats, &mut q, &mut gizmos);
}

// ---- 面板:選職業、選派系、職業頁 ----

fn btn(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, h: JobHit, on: bool) {
    theme::button(p, font, label, Hit::Job(h), on);
}

fn text(p: &mut ChildSpawnerCommands, font: &UiFont, s: impl Into<String>, px_: f32, c: Color) {
    p.spawn((Text::new(s.into()), font.tf(px_), TextColor(c)));
}

/// 技能的小圖(size 是 16 的倍數才清楚);還沒學會就淡一點
fn skill_box(p: &mut ChildSpawnerCommands, icons: &ui::Icons, k: usize, size: f32, lit: bool) {
    p.spawn((
        ImageNode { image: icons.skill[k].clone(), color: Color::WHITE.with_alpha(if lit { 1.0 } else { 0.35 }), ..default() },
        Node { width: px(size), height: px(size), border_radius: BorderRadius::all(px(6)), flex_shrink: 0.0, ..default() },
    ));
}

fn card(p: &mut ChildSpawnerCommands, h: JobHit, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: px(8), padding: UiRect::all(px(14)), width: px(250), border_radius: BorderRadius::all(px(10)), ..default() },
        BackgroundColor(theme::BTN),
        Hit::Job(h),
    ))
    .with_children(f);
}

/// 一招的說明:魔力、冷卻、熟練度;還沒學會就說怎麼學
fn skill_line(r: &Rpg, k: usize) -> String {
    let s = &SKILLS[k];
    if !r.learn.contains(&k) {
        if s.fac {
            return "在技能樹點這一招就會了".into();
        }
        let how = items::RECIPES
            .iter()
            .find(|x| x.out.0 == s.book)
            .map(|x| x.ins.iter().map(|&(id, n)| format!("{}×{}", items::name(id), n)).collect::<Vec<_>>().join("+"))
            .unwrap_or_else(|| "小麥做的書".into());
        return format!("讀「{}之卷」學會({how})", s.n);
    }
    let rank = r.rank(k);
    let next = if rank < 5 { format!(",再用 {} 次升級", rpg::RANK_AT[rank as usize] - r.u[k]) } else { String::new() };
    format!("魔力 {} · 冷卻 {:.1} 秒 · 熟練 {rank}/5{next}", r.sk_mp(k), r.sk_cd(k))
}

/// 面板裡的職業頁(page 不是 Bag 時 ui::draw_panel 呼叫)
pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, r: &Rpg, icons: &ui::Icons, font: &UiFont) {
    match inv.page {
        Page::PickJob => pick_job(p, r, icons, font),
        Page::PickFac => pick_fac(p, r, icons, font),
        _ => job_page(p, inv, r, icons, font),
    }
}

/// 選職業、選派系的一張卡:大圖、名字、一句話、會的招式(圖和名字)
fn pick_card(p: &mut ChildSpawnerCommands, icons: &ui::Icons, font: &UiFont, h: JobHit, (name, about, now): (&str, &str, bool), skills: &[usize]) {
    card(p, h, |c| {
        c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|t| {
            skill_box(t, icons, skills[0], 64.0, true);
            text(t, font, name, 22.0, if now { theme::GOLD } else { theme::INK });
        });
        text(c, font, about, 16.0, theme::INK);
        for &k in skills {
            c.spawn(Node { column_gap: px(8), align_items: AlignItems::Start, ..default() }).with_children(|r| {
                skill_box(r, icons, k, 32.0, true);
                r.spawn(Node { flex_direction: FlexDirection::Column, flex_shrink: 1.0, ..default() }).with_children(|x| {
                    text(x, font, SKILLS[k].n, 16.0, theme::INK);
                    text(x, font, SKILLS[k].d, 14.0, theme::DIM);
                });
            });
        }
    });
}

fn pick_job(p: &mut ChildSpawnerCommands, r: &Rpg, icons: &ui::Icons, font: &UiFont) {
    let change = r.job.is_some();
    text(p, font, if change { "換職業,等級和學過的技能都會留著" } else { "選一個職業,之後可以換" }, 18.0, theme::INK);
    p.spawn(Node { column_gap: px(10), ..default() }).with_children(|row| {
        for (j, jb) in JOBS.iter().enumerate() {
            pick_card(row, icons, font, JobHit::Pick(j), (jb.n, jb.d, r.job == Some(j)), &jb.sk);
        }
    });
    if change {
        p.spawn(Node::default()).with_children(|b| btn(b, font, "不換了", JobHit::Cancel, false));
    }
}

fn pick_fac(p: &mut ChildSpawnerCommands, r: &Rpg, icons: &ui::Icons, font: &UiFont) {
    let Some(j) = r.job else { return };
    text(p, font, "選一個派系,之後每升一級給 1 點", 18.0, theme::INK);
    p.spawn(Node { column_gap: px(10), ..default() }).with_children(|row| {
        for (f, fc) in FACTIONS[j].iter().enumerate() {
            pick_card(row, icons, font, JobHit::Fac(f), (fc.n, fc.d, false), &[fc.sk]);
        }
    });
    p.spawn(Node::default()).with_children(|b| btn(b, font, "之後再選", JobHit::FacLater, false));
}

fn job_page(p: &mut ChildSpawnerCommands, inv: &Inv, r: &Rpg, icons: &ui::Icons, font: &UiFont) {
    let Some(j) = r.job else { return };
    let jb = &JOBS[j];
    let col = |w: f32| Node { flex_direction: FlexDirection::Column, row_gap: px(12), width: px(w), ..default() };
    p.spawn(Node { column_gap: px(28), ..default() }).with_children(|cols| {
        cols.spawn(col(500.0)).with_children(|p| {
            // 名字、等級、經驗條、換職業
            p.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|t| {
                text(t, font, format!("{} Lv {}", jb.n, r.lv), 22.0, theme::INK);
                let full = r.lv >= rpg::LV_MAX;
                t.spawn((Node { flex_grow: 1.0, height: px(12), border_radius: BorderRadius::all(px(6)), overflow: Overflow::clip(), ..default() }, BackgroundColor(theme::WELL)))
                    .with_children(|b| {
                        let f = if full { 1.0 } else { r.xp as f32 / rpg::xp_need(r.lv) as f32 };
                        b.spawn((Node { width: percent(100.0 * f.clamp(0.0, 1.0)), height: percent(100), ..default() }, BackgroundColor(theme::ACCENT)));
                    });
                text(t, font, if full { "滿級".to_string() } else { format!("{}/{}", r.xp, rpg::xp_need(r.lv)) }, 15.0, theme::DIM);
                btn(t, font, "換職業", JobHit::Change, false);
            });
            // 每一招:圖、名字、說明,右邊兩顆是放在哪個鍵(亮的是現在的)
            let bar = r.skill_bar();
            let all = r.all_skills();
            for k in jb.sk.iter().copied().chain(r.faction().map(|f| f.sk)) {
                p.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|row| {
                    let lit = r.learn.contains(&k);
                    skill_box(row, icons, k, 64.0, lit);
                    row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|c| {
                        text(c, font, SKILLS[k].n, 18.0, theme::INK);
                        text(c, font, SKILLS[k].d, 15.0, theme::INK);
                        text(c, font, skill_line(r, k), 14.0, theme::DIM);
                    });
                    if lit && all.contains(&k) {
                        for i in 0..2 {
                            btn(row, font, &KEYS[i].name(), JobHit::Bar(k, i), bar[i] == k);
                        }
                    }
                });
            }
        });
        cols.spawn(col(500.0)).with_children(|p| {
            // 派系
            match r.faction() {
                None if r.lv < FAC_LV => text(p, font, format!("Lv {FAC_LV} 可以選派系"), 18.0, theme::DIM),
                None => btn(p, font, "選派系", JobHit::OpenFac, true),
                Some(f) => {
                    p.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|t| {
                        text(t, font, f.n, 22.0, theme::INK);
                        text(t, font, format!("剩 {} 點", r.points()), 18.0, theme::GOLD);
                        t.spawn(Node { flex_grow: 1.0, ..default() });
                        let confirm = inv.clock_now() - inv.confirm_at < 4.0;
                        let label = if confirm { "再按一次,點數還你".to_string() } else { reset_label(inv.creative) };
                        btn(t, font, &label, JobHit::Reset, confirm);
                    });
                    for row_ids in TREE_ROWS {
                        p.spawn(Node { column_gap: px(10), ..default() }).with_children(|row| {
                            for &i in row_ids {
                                let n = &f.nodes[i];
                                let have = r.tree[j][i];
                                let why = r.why_not(i);
                                // 能點的是金框;不能點的寫為什麼
                                row.spawn((
                                    Node { flex_direction: FlexDirection::Column, row_gap: px(4), padding: UiRect::all(px(10)), width: px(245), border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(8)), ..default() },
                                    BackgroundColor(if have > 0 { Color::srgba(0.95, 0.78, 0.3, 0.18) } else { theme::BTN_OFF }),
                                    BorderColor::all(if why.is_empty() { theme::ACCENT } else { Color::NONE }),
                                    Hit::Job(JobHit::Buy(i)),
                                ))
                                .with_children(|c| {
                                    c.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|t| {
                                        text(t, font, n.n, 17.0, if have > 0 { theme::GOLD } else { theme::INK });
                                        text(t, font, format!("{have}/{}", n.max), 17.0, if have > 0 { theme::GOLD } else { theme::DIM });
                                    });
                                    text(c, font, n.desc(have.max(1)), 14.0, theme::DIM);
                                    if !why.is_empty() && have < n.max && r.points() > 0 {
                                        text(c, font, why, 14.0, theme::MISS);
                                    }
                                });
                            }
                        });
                    }
                }
            }
        });
    });
}

/// 按了職業頁上的東西
pub fn press(h: JobHit, inv: &mut Inv, g: &mut Game, me: &Me, cursor: &mut CursorOptions) {
    inv.dirty = true;
    match h {
        JobHit::Pick(j) => {
            let first = g.rpg.job.is_none();
            let kit = g.rpg.pick_job(j);
            for (id, n) in kit {
                if inv.creative {
                    continue;
                }
                let left = inv.give(id, n, 0);
                if left > 0 {
                    g.drops.at_feet(me.body.pos, Slot::new(id, left));
                }
            }
            // 職業道具:戴著別的職業的就脫回背包(滿了掉在腳邊);身上和背包都沒有這個職業的,送第一級
            if !inv.creative {
                let Game { worn, rpg, drops, .. } = &mut *g;
                for q in crate::tools::on_pick(worn, &mut inv.bag, j) {
                    drops.at_feet(me.body.pos, q);
                }
                worn.apply(rpg);
            }
            g.health.set_max(g.rpg.max_hp());
            if first {
                g.health.hp = g.health.max;
                inv.toast(format!("你是{}了!按 {} 放「{}」,按 {} 看職業頁", JOBS[j].n, KEYS[0].name(), SKILLS[JOBS[j].sk[0]].n, Act::Job.name()));
                ui::set_open(inv, cursor, false);
            } else {
                inv.toast(format!("換成{}了", JOBS[j].n));
                if g.rpg.news.contains(&News::FacReady) {
                    g.rpg.news.retain(|n| *n != News::FacReady);
                    inv.page = Page::PickFac;
                } else {
                    inv.page = Page::Job;
                }
            }
        }
        JobHit::Fac(f) => {
            if g.rpg.pick_fac(f) {
                let fc = g.rpg.faction().unwrap();
                inv.toast(format!("加入{}了!技能樹有 {} 點可以點", fc.n, g.rpg.points()));
                inv.page = Page::Job;
            }
        }
        JobHit::FacLater => ui::set_open(inv, cursor, false),
        JobHit::OpenFac => inv.page = Page::PickFac,
        JobHit::Buy(i) => {
            let why = g.rpg.why_not(i);
            if !g.rpg.buy(i) {
                inv.show_hint(why, 1.4);
            }
            g.health.set_max(g.rpg.max_hp());
        }
        JobHit::Bar(k, i) => {
            g.rpg.bar_put(k, i);
        }
        JobHit::Reset => {
            if !inv.creative && g.wallet.coins < crate::rpg::FAC_RESET {
                inv.show_hint(format!("重選要 {} 金幣,金幣不夠", crate::rpg::FAC_RESET), 1.6);
            } else if inv.clock_now() - inv.confirm_at < 4.0 {
                if !inv.creative {
                    g.wallet.coins -= crate::rpg::FAC_RESET;
                }
                g.rpg.reset_fac();
                g.health.set_max(g.rpg.max_hp());
                inv.confirm_at = -9.0;
                inv.toast("派系重選了:點數都還給你");
                inv.page = Page::PickFac;
            } else {
                inv.confirm_at = inv.clock_now();
            }
        }
        JobHit::Change => inv.page = Page::PickJob,
        JobHit::Cancel => inv.page = Page::Job,
    }
}

/// 手上武器放技能的動畫:回傳(小圖、旋轉角度、位移)
pub fn cast_hand(r: &Rpg) -> Option<(Id, f32, Vec2)> {
    let j = r.job?;
    if r.cast_t <= 0.0 {
        return None;
    }
    let q = 1.0 - r.cast_t / rpg::CAST_DUR;
    let up = (q * std::f32::consts::PI).sin();
    let (rot, off) = match r.cast_k {
        rpg::WHIRL => (-80.0 + 160.0 * q, Vec2::new(-120.0 * up, 20.0)),
        rpg::CHARGE => (-45.0, Vec2::new(-60.0 * up, -60.0 * up)),
        rpg::ROAR => (-30.0 + (q * 40.0).sin() * 8.0, Vec2::new(-30.0 * up, -70.0 * up)),
        rpg::WALL => (-90.0, Vec2::new(-90.0 * up, -20.0 * up)),
        _ => (-20.0 - 15.0 * up, Vec2::new(-40.0 * up, -60.0 * up)),
    };
    Some((weapon_of(j), rot, off))
}

fn reset_label(creative: bool) -> String {
    if creative { "重選".into() } else { format!("重選({} 金幣)", crate::rpg::FAC_RESET) }
}
