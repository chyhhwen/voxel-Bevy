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
/// 技能的小圖:網頁版是表情符號,字型裡沒有,改成技能名字的第一個字放在職業顏色的方塊裡
pub fn glyph(k: usize) -> String {
    SKILLS[k].n.chars().next().unwrap_or('?').to_string()
}

const KEYS: [Act; 2] = [Act::Skill1, Act::Skill2];
const DIM: Color = Color::srgba(1.0, 1.0, 1.0, 0.6);
const GOLD: Color = Color::srgb(0.95, 0.78, 0.3);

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
    Bag,
}

// ---- 快捷欄上面的等級、魔力、經驗,和技能按鈕 ----

#[derive(Component, Clone, Copy, PartialEq)]
pub enum HudText {
    Lv,
    Mp,
    Buff,
    Glyph(usize),
    Key(usize),
    Sec(usize),
}
#[derive(Component, Clone, Copy, PartialEq)]
pub enum HudBar {
    /// 整排(還沒選職業就藏起來)
    Row,
    MpFill,
    XpFill,
    Btn(usize),
    Face(usize),
    Cd(usize),
}

/// 快捷欄上面:生命條(一直都在,創造模式藏起來);右邊 Lv、魔力條(上面寫數字)、金色的經驗條、正在作用的戰吼、鷹眼、盾牆、光盾
pub fn spawn_bar(p: &mut ChildSpawnerCommands, font: &UiFont) {
    p.spawn(Node { width: px(442), column_gap: px(8), align_items: AlignItems::Start, ..default() }).with_children(|r| {
        // 生命條:跟魔力條一樣高,下面空一條經驗條的高度好對齊
        r.spawn((Node { flex_direction: FlexDirection::Column, row_gap: px(2), width: px(176), ..default() }, crate::ui::HpBar::Box))
            .with_children(|c| {
                c.spawn((
                    Node { height: px(14), border_radius: BorderRadius::all(px(4)), overflow: Overflow::clip(), ..default() },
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
                            t.spawn((Text::new(""), font.tf(10.0), TextShadow::default(), crate::ui::HpBar::Text));
                        });
                });
            });
        r.spawn((Node { column_gap: px(6), align_items: AlignItems::Start, ..default() }, Visibility::Hidden, HudBar::Row))
        .with_children(|r| {
            r.spawn((
                Node { padding: UiRect::axes(px(6), px(1)), border_radius: BorderRadius::all(px(4)), ..default() },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            ))
            .with_children(|t| {
                t.spawn((Text::new("Lv 1"), font.tf(13.0), TextColor(GOLD), HudText::Lv));
            });
            r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), width: px(176), ..default() }).with_children(|c| {
                c.spawn((
                    Node { height: px(14), border_radius: BorderRadius::all(px(4)), overflow: Overflow::clip(), ..default() },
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
                        t.spawn((Text::new(""), font.tf(10.0), TextShadow::default(), HudText::Mp));
                    });
                });
                c.spawn((Node { height: px(3), border_radius: BorderRadius::all(px(2)), overflow: Overflow::clip(), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5))))
                    .with_children(|b| {
                        b.spawn((Node { width: percent(0), height: percent(100), ..default() }, BackgroundColor(GOLD), HudBar::XpFill));
                    });
            });
            r.spawn((Text::new(""), font.tf(12.0), TextShadow::default(), TextColor(Color::srgb(1.0, 0.9, 0.6)), HudText::Buff));
        });
    });
}

/// 快捷欄右邊的兩個技能按鈕
pub fn spawn_skills(row: &mut ChildSpawnerCommands, font: &UiFont) {
    for i in 0..2 {
        row.spawn((
            Node {
                width: px(46),
                height: px(46),
                margin: UiRect::left(px(if i == 0 { 10 } else { 0 })),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::all(px(8)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                align_self: AlignSelf::Center,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.25)),
            Visibility::Hidden,
            HudBar::Btn(i),
        ))
        .with_children(|b| {
            b.spawn((
                Node { width: px(34), height: px(34), border_radius: BorderRadius::all(px(6)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
                BackgroundColor(Color::srgb(0.4, 0.4, 0.4)),
                HudBar::Face(i),
            ))
            .with_children(|f| {
                f.spawn((Text::new(""), font.tf(19.0), TextShadow::default(), HudText::Glyph(i)));
            });
            // 冷卻:從上面蓋下來的暗色,剩下的秒數
            b.spawn((Node { position_type: PositionType::Absolute, top: px(0), left: px(0), width: percent(100), height: percent(0), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)), HudBar::Cd(i)));
            b.spawn((Node { position_type: PositionType::Absolute, ..default() },)).with_children(|t| {
                t.spawn((Text::new(""), font.tf(16.0), TextShadow::default(), HudText::Sec(i)));
            });
            b.spawn((Node { position_type: PositionType::Absolute, left: px(3), top: px(0), ..default() },)).with_children(|t| {
                t.spawn((Text::new(KEYS[i].name()), font.tf(11.0), TextShadow::default(), TextColor(DIM), HudText::Key(i)));
            });
        });
    }
}

/// 每幀:等級、魔力、經驗、技能按鈕(冷卻、魔力不夠變暗、還沒學會半透明)、作用中的效果
pub fn hud(health: Res<crate::mobs::Health>, rpg: Res<crate::rpg::Rpg>, inv: Res<Inv>, mut texts: Query<(&HudText, &mut Text, &mut TextColor)>, mut bars: Query<(&HudBar, &mut Node, &mut BackgroundColor, &mut Visibility)>) {
    let r = &rpg;
    let Some(j) = r.job else {
        for (b, _, _, mut v) in &mut bars {
            if matches!(b, HudBar::Row | HudBar::Btn(_)) {
                *v = Visibility::Hidden;
            }
        }
        return;
    };
    let creative = inv.creative;
    let mx = r.max_mp();
    let bar = r.skill_bar();
    let set = |t: &mut Text, s: String| {
        if t.0 != s {
            t.0 = s;
        }
    };
    for (h, mut t, mut c) in &mut texts {
        match *h {
            HudText::Lv => set(&mut t, format!("Lv {}", r.lv)),
            HudText::Mp => set(&mut t, format!("魔力 {} / {}", r.mp.floor() as i32, mx)),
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
                set(&mut t, v.join(" · "));
            }
            HudText::Glyph(i) => {
                let k = bar[i];
                set(&mut t, glyph(k));
                c.0 = if r.learn.contains(&k) { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.35) };
            }
            HudText::Key(i) => set(&mut t, KEYS[i].name().into()),
            HudText::Sec(i) => {
                let cd = r.cd[bar[i]];
                set(&mut t, if cd > 0.0 { format!("{}", cd.ceil() as i32) } else { String::new() });
            }
        }
    }
    for (b, mut n, mut bg, mut v) in &mut bars {
        match *b {
            HudBar::Row => *v = Visibility::Inherited,
            HudBar::MpFill => n.width = percent(100.0 * (r.mp / mx as f32).clamp(0.0, 1.0)),
            HudBar::XpFill => {
                let f = if r.lv >= rpg::LV_MAX { 1.0 } else { r.xp as f32 / rpg::xp_need(r.lv) as f32 };
                n.width = percent(100.0 * f.clamp(0.0, 1.0));
            }
            HudBar::Btn(i) => {
                *v = Visibility::Inherited;
                let k = bar[i];
                let low = !creative && r.mp < r.sk_mp(k) as f32 && r.learn.contains(&k);
                bg.0 = if low { Color::srgba(0.25, 0.05, 0.08, 0.6) } else { Color::srgba(0.0, 0.0, 0.0, 0.5) };
            }
            HudBar::Face(i) => {
                let k = bar[i];
                let c = job_color(j);
                bg.0 = if r.learn.contains(&k) { c } else { c.with_alpha(0.3) };
            }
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
    p.spawn((
        Node { padding: UiRect::axes(px(10), px(4)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
        BackgroundColor(if on { theme::ACCENT } else { theme::BTN }),
        Hit::Job(h),
    ))
    .with_children(|c| {
        c.spawn((Text::new(label), font.tf(13.0), TextColor(if on { theme::ON_ACCENT } else { theme::DIM })));
    });
}

fn text(p: &mut ChildSpawnerCommands, font: &UiFont, s: impl Into<String>, px_: f32, c: Color) {
    p.spawn((Text::new(s.into()), font.tf(px_), TextColor(c)));
}

fn skill_box(p: &mut ChildSpawnerCommands, font: &UiFont, k: usize, size: f32, lit: bool) {
    let c = job_color(SKILLS[k].job);
    p.spawn((
        Node { width: px(size), height: px(size), border_radius: BorderRadius::all(px(6)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, flex_shrink: 0.0, ..default() },
        BackgroundColor(if lit { c } else { c.with_alpha(0.3) }),
    ))
    .with_children(|b| {
        b.spawn((Text::new(glyph(k)), font.tf(size * 0.5), TextShadow { offset: Vec2::new(1.0, 1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.35) }));
    });
}

fn card(p: &mut ChildSpawnerCommands, h: JobHit, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: px(5), padding: UiRect::all(px(10)), width: px(210), border_radius: BorderRadius::all(px(8)), ..default() },
        BackgroundColor(theme::BTN_OFF),
        Hit::Job(h),
    ))
    .with_children(f);
}

/// 一招的說明:魔力、冷卻、熟練度、威力;還沒學會就說怎麼學
fn skill_line(r: &Rpg, k: usize) -> String {
    let s = &SKILLS[k];
    if !r.learn.contains(&k) {
        if s.fac {
            return "還沒學會:在派系的技能樹點這一招".into();
        }
        let how = items::RECIPES
            .iter()
            .find(|x| x.out.0 == s.book)
            .map(|x| x.ins.iter().map(|&(id, n)| format!("{}×{}", items::name(id), n)).collect::<Vec<_>>().join("+"))
            .unwrap_or_else(|| "要用小麥做,第 5 段種田才有".into());
        return format!("還沒學會:讀「{}之卷」({how})", s.n);
    }
    let rank = r.rank(k);
    let next = if rank < 5 { format!(",再用 {} 次升級", rpg::RANK_AT[rank as usize] - r.u[k]) } else { String::new() };
    format!(
        "魔力 {} · 冷卻 {:.1} 秒 · 熟練度 {rank} / 5(用了 {} 次{next})· 威力 ×{:.2}",
        r.sk_mp(k),
        r.sk_cd(k),
        r.u[k],
        r.power(k)
    )
}

/// 面板裡的職業頁(page 不是 Bag 時 ui::draw_panel 呼叫)
pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, r: &Rpg, font: &UiFont) {
    match inv.page {
        Page::PickJob => pick_job(p, r, font),
        Page::PickFac => pick_fac(p, r, font),
        _ => job_page(p, inv, r, font),
    }
}

fn pick_job(p: &mut ChildSpawnerCommands, r: &Rpg, font: &UiFont) {
    let change = r.job.is_some();
    text(p, font, if change { "換職業" } else { "選一個職業" }, 18.0, theme::INK);
    text(
        p,
        font,
        if change {
            "等級、經驗、讀過的技能書和熟練度都會留著,換回來還能用;起始裝備不會再給一次。"
        } else {
            "每個職業有兩招技能:一招現在就會,另一招讀技能書學。之後可以在職業頁換。"
        },
        13.0,
        theme::DIM,
    );
    p.spawn(Node { column_gap: px(10), ..default() }).with_children(|row| {
        for (j, jb) in JOBS.iter().enumerate() {
            card(row, JobHit::Pick(j), |c| {
                c.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|t| {
                    skill_box(t, font, jb.sk[0], 30.0, true);
                    text(t, font, jb.n, 17.0, if r.job == Some(j) { theme::GOLD } else { theme::INK });
                });
                text(c, font, jb.d, 13.0, theme::DIM);
                text(c, font, format!("Z「{}」:{}", SKILLS[jb.sk[0]].n, SKILLS[jb.sk[0]].d), 12.0, theme::INK);
                text(c, font, format!("讀書學「{}」:{}", SKILLS[jb.sk[1]].n, SKILLS[jb.sk[1]].d), 12.0, theme::DIM);
                let kit: Vec<String> = jb.kit.iter().map(|&(id, n)| if n > 1 { format!("{}×{n}", items::name(id)) } else { items::name(id).to_string() }).collect();
                let tool = crate::tools::name(j, 0);
                if !change {
                    let all: Vec<String> = kit.into_iter().chain([tool]).collect();
                    text(c, font, format!("起始裝備:{}", all.join("、")), 12.0, theme::GOLD);
                } else if r.job != Some(j) {
                    text(c, font, format!("還沒有{}的話,送你一個{tool}", crate::tools::KIND[j]), 12.0, theme::GOLD);
                }
                if r.job == Some(j) {
                    text(c, font, "(現在的職業)", 12.0, theme::GOLD);
                }
            });
        }
    });
    if change {
        p.spawn(Node::default()).with_children(|b| btn(b, font, "不換了", JobHit::Cancel, false));
    }
}

fn pick_fac(p: &mut ChildSpawnerCommands, r: &Rpg, font: &UiFont) {
    let Some(j) = r.job else { return };
    text(p, font, "選一個派系", 18.0, theme::INK);
    text(
        p,
        font,
        format!("{}到了 Lv {FAC_LV},可以選一個派系。從 Lv {FAC_LV} 起每升一級給 1 點,花在派系的技能樹上;之後想換,在職業頁重選。", JOBS[j].n),
        13.0,
        theme::DIM,
    );
    p.spawn(Node { column_gap: px(10), ..default() }).with_children(|row| {
        for (f, fc) in FACTIONS[j].iter().enumerate() {
            card(row, JobHit::Fac(f), |c| {
                c.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|t| {
                    skill_box(t, font, fc.sk, 30.0, true);
                    text(t, font, fc.n, 17.0, theme::INK);
                });
                text(c, font, fc.d, 13.0, theme::DIM);
                text(c, font, format!("新招「{}」:{}", SKILLS[fc.sk].n, SKILLS[fc.sk].d), 12.0, theme::INK);
            });
        }
    });
    p.spawn(Node::default()).with_children(|b| btn(b, font, "之後再選", JobHit::FacLater, false));
}

fn job_page(p: &mut ChildSpawnerCommands, inv: &Inv, r: &Rpg, font: &UiFont) {
    let Some(j) = r.job else { return };
    let jb = &JOBS[j];
    let col = || Node { flex_direction: FlexDirection::Column, row_gap: px(8), width: px(470), ..default() };
    p.spawn(Node { column_gap: px(24), ..default() }).with_children(|cols| {
        cols.spawn(col()).with_children(|p| {
            p.spawn(Node { column_gap: px(14), align_items: AlignItems::Center, ..default() }).with_children(|t| {
                text(t, font, format!("{} · Lv {}", jb.n, r.lv), 18.0, theme::INK);
                t.spawn((Node { width: px(200), height: px(6), border_radius: BorderRadius::all(px(3)), overflow: Overflow::clip(), ..default() }, BackgroundColor(theme::WELL)))
                    .with_children(|b| {
                        let f = if r.lv >= rpg::LV_MAX { 1.0 } else { r.xp as f32 / rpg::xp_need(r.lv) as f32 };
                        b.spawn((Node { width: percent(100.0 * f.clamp(0.0, 1.0)), height: percent(100), ..default() }, BackgroundColor(theme::GOLD)));
                    });
            });
            let xp = if r.lv >= rpg::LV_MAX { "最高等級".to_string() } else { format!("經驗 {} / {}", r.xp, rpg::xp_need(r.lv)) };
            text(p, font, format!("{xp} · 生命上限 {} · 魔力上限 {}", r.max_hp(), r.max_mp()), 13.0, theme::DIM);
            text(p, font, jb.d, 13.0, theme::INK);
            let bar = r.skill_bar();
            text(p, font, format!("技能按鈕:{}「{}」 {}「{}」", KEYS[0].name(), SKILLS[bar[0]].n, KEYS[1].name(), SKILLS[bar[1]].n), 13.0, theme::GOLD);
            let mut list = jb.sk.to_vec();
            if let Some(f) = r.faction() {
                list.push(f.sk);
            }
            let all = r.all_skills();
            for k in list {
                p.spawn(Node { column_gap: px(10), align_items: AlignItems::Center, width: px(470), ..default() }).with_children(|row| {
                    let lit = r.learn.contains(&k);
                    skill_box(row, font, k, 36.0, lit);
                    row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), flex_grow: 1.0, ..default() }).with_children(|c| {
                        let on = bar.iter().position(|&x| x == k).map_or(String::new(), |i| format!("  [{}]", KEYS[i].name()));
                        text(c, font, format!("{}{on}:{}", SKILLS[k].n, SKILLS[k].d), 14.0, theme::INK);
                        text(c, font, skill_line(r, k), 12.0, theme::DIM);
                    });
                    if lit && all.contains(&k) {
                        for i in 0..2 {
                            if bar[i] != k {
                                btn(row, font, &format!("放到 {}", KEYS[i].name()), JobHit::Bar(k, i), false);
                            }
                        }
                    }
                });
            }
            text(p, font, "怎麼升級:打倒怪物(召喚的動物打倒的也算) · 每放一次技能 +2 · 讀新的技能書 +60 · 修練卷軸 +40、高級的 +200", 12.0, theme::DIM);
            p.spawn(Node { column_gap: px(8), ..default() }).with_children(|b| {
                btn(b, font, "換職業", JobHit::Change, false);
                btn(b, font, "背包(I)", JobHit::Bag, false);
            });
        });
        cols.spawn(col()).with_children(|p| {
            // 派系
            match r.faction() {
                None if r.lv < FAC_LV => text(p, font, format!("到 Lv {FAC_LV} 可以選派系(現在 Lv {}),之後每升一級給 1 點技能樹點數", r.lv), 13.0, theme::DIM),
                None => {
                    p.spawn(Node { column_gap: px(10), align_items: AlignItems::Center, ..default() }).with_children(|t| {
                        text(t, font, "還沒選派系", 14.0, theme::INK);
                        btn(t, font, "選派系", JobHit::OpenFac, true);
                    });
                }
                Some(f) => {
                    p.spawn(Node { column_gap: px(10), align_items: AlignItems::Center, ..default() }).with_children(|t| {
                        text(t, font, format!("派系「{}」:{}", f.n, f.d), 14.0, theme::INK);
                        text(t, font, format!("剩 {} 點", r.points()), 14.0, theme::GOLD);
                    });
                    for row_ids in TREE_ROWS {
                        p.spawn(Node { column_gap: px(8), ..default() }).with_children(|row| {
                            for &i in row_ids {
                                let n = &f.nodes[i];
                                let have = r.tree[j][i];
                                let why = r.why_not(i);
                                row.spawn((
                                    Node { flex_direction: FlexDirection::Column, row_gap: px(2), padding: UiRect::all(px(7)), width: px(230), border_radius: BorderRadius::all(px(6)), ..default() },
                                    BackgroundColor(if have > 0 { Color::srgba(0.95, 0.78, 0.3, 0.18) } else { theme::BTN_OFF }),
                                    Hit::Job(JobHit::Buy(i)),
                                ))
                                .with_children(|c| {
                                    text(c, font, format!("{} {have} / {}", n.n, n.max), 13.0, if have > 0 { theme::GOLD } else { theme::INK });
                                    text(c, font, n.desc(have.max(1)), 12.0, theme::DIM);
                                    text(c, font, if why.is_empty() { "點一下 +1".to_string() } else { why }, 11.0, if r.why_not(i).is_empty() { theme::OK } else { theme::FAINT });
                                });
                            }
                        });
                    }
                    let confirm = inv.clock_now() - inv.confirm_at < 4.0;
                    let label = if confirm { "再按一次:確定重選(點數會還你)".to_string() } else { reset_label(inv.creative) };
                    p.spawn(Node::default()).with_children(|b| {
                        btn(b, font, &label, JobHit::Reset, confirm);
                    });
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
                inv.toast(format!("你加入了{}!職業頁(J)有技能樹,現在有 {} 點可以花", fc.n, g.rpg.points()));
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
        JobHit::Bag => inv.page = Page::Bag,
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
    if creative { "重選派系(創造模式免費)".into() } else { format!("重選派系({} 金幣)", crate::rpg::FAC_RESET) }
}
