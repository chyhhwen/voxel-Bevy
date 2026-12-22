//! 背包旁邊的三頁:料理(網頁版 drawCook)、品種圖(drawTree / drawTreeInfo)和魚圖鑑。

use bevy::prelude::*;

use crate::farm::{self, CROP_ITEM0, CROPS, DISH0, DISHES, Farm, SEASONS};
use crate::fish::{FISH, FISH0};
use crate::items::{self, Bag};
use crate::jobs::Page;
use crate::ui::{CraftScroll, Hit, Icons, Inv, UiFont, icon};
use crate::theme;


/// 料理頁、品種圖上按得到的東西
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FarmHit {
    Tab(Page),
    Cook(usize),
    Pick(usize),
}

fn text(p: &mut ChildSpawnerCommands, font: &UiFont, s: impl Into<String>, size: f32, c: Color) {
    p.spawn((Text::new(s), font.tf(size), TextColor(c)));
}

/// 背包(I / Tab)的分頁:跟道具和你養的東西有關的
pub const BAG_TABS: [(Page, &str); 8] = [(Page::Bag, "背包"), (Page::Craft, "合成"), (Page::Cook, "料理"), (Page::Tree, "品種圖"), (Page::Fish, "魚圖鑑"), (Page::Pets, "寵物"), (Page::Shop, "市集"), (Page::Job, "職業")];
/// Esc 選單的分頁
pub const ESC_TABS: [(Page, &str); 3] = [(Page::Menu, "設定"), (Page::Prog, "成就"), (Page::Net, "連線")];

/// 這頁在 Esc 選單裡
pub fn esc_page(p: Page) -> bool {
    matches!(p, Page::Menu | Page::Keys | Page::Prog | Page::Net)
}
/// 職業頁(還沒選職業時是選職業、選派系)
pub fn job_page(p: Page) -> bool {
    matches!(p, Page::Job | Page::PickJob | Page::PickFac)
}

/// 設定按鍵是從設定進去的,算在「設定」那顆
fn tab_page(p: Page) -> Page {
    if p == Page::Keys { Page::Menu } else { p }
}

/// 面板旁邊那排圓形按鈕:背包那一組,或 Esc 選單那一組。job:選過職業了沒(沒有就點「職業」去選)
pub fn tabs(p: &mut ChildSpawnerCommands, inv: &Inv, icons: &Icons, font: &UiFont, job: bool) {
    use crate::theme::*;
    let list: &[(Page, &str)] = if esc_page(inv.page) { &ESC_TABS } else { &BAG_TABS };
    for &(page, label) in list {
        let (page, on) = if page == Page::Job { (if job { Page::Job } else { Page::PickJob }, job_page(inv.page)) } else { (page, tab_page(inv.page) == page) };
        let g = match page {
            Page::Bag => G_BAG,
            Page::Craft => G_CRAFT,
            Page::Cook => G_COOK,
            Page::Tree => G_TREE,
            Page::Fish => G_FISH,
            Page::Pets => G_PETS,
            Page::Shop => G_SHOP,
            Page::Menu => G_MENU,
            Page::Prog => G_PROG,
            Page::Net => G_NET,
            _ => G_JOB,
        };
        round(p, icons, font, g, label, on, Hit::Farm(FarmHit::Tab(page)));
    }
}

/// 這頁在旁邊那排的第幾顆(職業頁、選職業、選派系都算「職業」)
pub fn tab_index(page: Page) -> Option<usize> {
    let list: &[(Page, &str)] = if esc_page(page) { &ESC_TABS } else { &BAG_TABS };
    list.iter().position(|t| t.0 == tab_page(page) || (t.0 == Page::Job && job_page(page)))
}

/// 滑鼠在那排上滾輪:往上(dir = -1)或往下(+1)換一頁,到頭就停(回傳 None)。job:選過職業了沒
pub fn tab_step(page: Page, job: bool, dir: i32) -> Option<Page> {
    let list: &[(Page, &str)] = if esc_page(page) { &ESC_TABS } else { &BAG_TABS };
    let j = tab_index(page)? as i32 + dir;
    let p = list.get(usize::try_from(j).ok()?)?.0;
    Some(if p == Page::Job && !job { Page::PickJob } else { p })
}

pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, f: &Farm, fish: &[u32], icons: &Icons, font: &UiFont) {
    match inv.page {
        Page::Cook => cook_page(p, inv, f, icons, font),
        Page::Fish => fish_page(p, inv, fish, icons, font),
        _ => tree_page(p, inv, f, icons, font),
    }
}

fn have(bag: &Bag, id: items::Id) -> u32 {
    bag.count(id)
}

fn cook_page(p: &mut ChildSpawnerCommands, inv: &Inv, f: &Farm, icons: &Icons, font: &UiFont) {
    text(p, font, "材料夠了就能煮。拿著料理右鍵吃掉,會回血並得到效果。", 13.0, theme::DIM);
    p.spawn((
        Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::flex(2, 1.0),
            column_gap: px(8),
            row_gap: px(6),
            width: px(760),
            height: px(470),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollPosition(Vec2::new(0.0, inv.craft_scroll)),
        Hit::CraftList,
        CraftScroll,
    ))
    .with_children(|l| {
        for (j, d) in DISHES.iter().enumerate() {
            let ok = farm::can_cook(&inv.bag, j);
            l.spawn((
                Node {
                    column_gap: px(8),
                    padding: UiRect::all(px(6)),
                    border_radius: BorderRadius::all(px(6)),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(if ok { theme::BTN } else { theme::BTN_OFF }),
            ))
            .with_children(|c| {
                c.spawn((icon(icons, DISH0 + j as items::Id), Node { width: px(36), height: px(36), flex_shrink: 0.0, ..default() }));
                c.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, row_gap: px(2), ..default() }).with_children(|x| {
                    text(x, font, d.n, 14.0, if ok { theme::INK } else { theme::DIM });
                    text(x, font, farm::fx_text(d), 11.0, theme::BLUE);
                    x.spawn(Node { column_gap: px(8), flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|g| {
                        for &(cr, k) in d.i {
                            let id = farm::ing_id(cr);
                            let n = have(&inv.bag, id);
                            g.spawn(Node { column_gap: px(2), align_items: AlignItems::Center, ..default() }).with_children(|q| {
                                if f.known(cr) {
                                    q.spawn((icon(icons, id), Node { width: px(16), height: px(16), ..default() }));
                                    text(q, font, format!("{} {}/{}", items::name(id), n, k), 11.0, if n >= k as u32 { theme::DIM } else { theme::MISS });
                                } else {
                                    text(q, font, format!("? 未發現 ×{k}"), 11.0, theme::MISS);
                                }
                            });
                        }
                    });
                });
                c.spawn((
                    Node { padding: UiRect::axes(px(12), px(5)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
                    BackgroundColor(if ok { theme::ACCENT } else { theme::BTN_OFF }),
                    Hit::Farm(FarmHit::Cook(j)),
                ))
                .with_children(|b| {
                    text(b, font, "煮", 14.0, if ok { theme::ON_ACCENT } else { theme::FAINT });
                });
            });
        }
    });
}

/// 魚圖鑑:釣過的看得到名字、賣價、釣過幾條;還沒釣過的只有黑影和什麼時候釣得到
fn fish_page(p: &mut ChildSpawnerCommands, inv: &Inv, got: &[u32], icons: &Icons, font: &UiFont) {
    let n = got.iter().filter(|n| **n > 0).count();
    let all: u32 = got.iter().sum();
    text(p, font, format!("釣過 {n} / {} 種 · 一共 {all} 條 · 開新世界也留著(創造模式不算)", FISH.len()), 13.0, theme::DIM);
    p.spawn((
        Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::flex(2, 1.0),
            column_gap: px(8),
            row_gap: px(6),
            width: px(760),
            max_height: px(470),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollPosition(Vec2::new(0.0, inv.craft_scroll)),
        Hit::CraftList,
        CraftScroll,
    ))
    .with_children(|l| {
        for (k, (f, &n)) in FISH.iter().zip(got).enumerate() {
            l.spawn((
                Node {
                    column_gap: px(10),
                    padding: UiRect::axes(px(8), px(6)),
                    border_radius: BorderRadius::all(px(6)),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(if n > 0 { theme::BTN } else { theme::BTN_OFF }),
            ))
            .with_children(|c| {
                let mut im = icon(icons, FISH0 + k as items::Id);
                if n == 0 {
                    im.color = Color::srgba(0.0, 0.0, 0.0, 0.45);
                }
                c.spawn((im, Node { width: px(40), height: px(40), flex_shrink: 0.0, ..default() }));
                c.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, row_gap: px(2), ..default() }).with_children(|x| {
                    let name = if n > 0 { format!("{} · 賣 {} 金幣", f.n, f.p) } else { "還沒釣過".into() };
                    text(x, font, name, 14.0, if n > 0 { theme::INK } else { theme::DIM });
                    text(x, font, crate::fish::when(k), 11.0, theme::DIM);
                });
                if n > 0 {
                    text(c, font, format!("{n} 條"), 13.0, theme::GOLD);
                }
            });
        }
    });
}

/// 「A × B」:親代都發現了才寫名字
fn parents_hint(f: &Farm, c: usize) -> String {
    let cr = &CROPS[c];
    if cr.a < 0 {
        return String::new();
    }
    let (a, b) = (cr.a as usize, cr.b as usize);
    match (f.known(a), f.known(b)) {
        (true, true) => format!("{} × {}", CROPS[a].n, CROPS[b].n),
        (true, false) => format!("{} × ?", CROPS[a].n),
        (false, true) => format!("{} × ?", CROPS[b].n),
        _ => "? × ?".into(),
    }
}

/// 每一階一欄;第 2 階以後照親代的位置排(跟網頁版 treeLayout 一樣的順序)
fn columns() -> Vec<Vec<usize>> {
    let mut cols: Vec<Vec<usize>> = vec![Vec::new(); 5];
    for c in 0..CROPS.len() {
        cols[farm::tier(c) as usize - 1].push(c);
    }
    let mut pos = [0usize; 32];
    for t in 0..5 {
        if t > 0 {
            let key = |c: usize| pos[CROPS[c].a as usize] + pos[CROPS[c].b as usize];
            cols[t].sort_by_key(|&c| key(c));
        }
        let top = 9 - cols[t].len();
        for (k, &c) in cols[t].iter().enumerate() {
            pos[c] = top + k * 2;
        }
    }
    cols
}

fn tree_page(p: &mut ChildSpawnerCommands, inv: &Inv, f: &Farm, icons: &Icons, font: &UiFont) {
    text(p, font, format!("已發現 {} / {} 種", f.known_count(), CROPS.len()), 13.0, theme::DIM);
    p.spawn(Node { column_gap: px(14), ..default() }).with_children(|row| {
        row.spawn(Node { column_gap: px(8), ..default() }).with_children(|cols| {
            for (t, col) in columns().into_iter().enumerate() {
                cols.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4),
                    justify_content: JustifyContent::Center,
                    width: px(132),
                    ..default()
                })
                .with_children(|c| {
                    text(c, font, format!("第 {} 階", t + 1), 12.0, theme::GOLD);
                    for cr in col {
                        node(c, inv, f, icons, font, cr);
                    }
                });
            }
        });
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), width: px(230), ..default() })
            .with_children(|i| info(i, inv, f, icons, font));
    });
}

fn node(p: &mut ChildSpawnerCommands, inv: &Inv, f: &Farm, icons: &Icons, font: &UiFont, c: usize) {
    let known = f.known(c);
    let sel = inv.tree_sel == Some(c);
    let hot = inv.tree_sel.is_some_and(|s| CROPS[c].a as isize == s as isize || CROPS[c].b as isize == s as isize);
    p.spawn((
        Node {
            column_gap: px(5),
            padding: UiRect::all(px(4)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            align_items: AlignItems::Center,
            height: px(40),
            ..default()
        },
        BackgroundColor(if known { theme::BTN } else { theme::BTN_OFF }),
        BorderColor::all(if sel {
            theme::INK
        } else if hot {
            theme::BLUE
        } else {
            theme::BTN
        }),
        Hit::Farm(FarmHit::Pick(c)),
    ))
    .with_children(|n| {
        if known {
            n.spawn((icon(icons, CROP_ITEM0 + c as items::Id), Node { width: px(28), height: px(28), flex_shrink: 0.0, ..default() }));
            n.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|t| {
                text(t, font, CROPS[c].n, 12.0, theme::INK);
                text(t, font, farm::season_text(CROPS[c].s), 10.0, theme::DIM);
            });
        } else {
            text(n, font, "?", 18.0, theme::DIM);
            n.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|t| {
                text(t, font, "未發現", 11.0, theme::DIM);
                text(t, font, parents_hint(f, c), 10.0, theme::DIM);
            });
        }
    });
}

fn info(p: &mut ChildSpawnerCommands, inv: &Inv, f: &Farm, icons: &Icons, font: &UiFont) {
    let Some(c) = inv.tree_sel else {
        text(p, font, "點一個作物看詳細資料。兩株成熟的不同作物中間留一格空耕地,就有機會長出新品種。", 13.0, theme::DIM);
        return;
    };
    let cr = &CROPS[c];
    let tier = farm::tier(c);
    if !f.known(c) {
        text(p, font, format!("? 未發現的第 {tier} 階作物"), 15.0, theme::GOLD);
        let (a, b) = (cr.a as usize, cr.b as usize);
        let s = if f.known(a) && f.known(b) {
            format!("試試把{}和{}種成熟,中間留一格空耕地。", CROPS[a].n, CROPS[b].n)
        } else {
            "先發現它的親代作物。".into()
        };
        text(p, font, s, 13.0, theme::DIM);
        return;
    }
    p.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, ..default() }).with_children(|t| {
        t.spawn((icon(icons, CROP_ITEM0 + c as items::Id), Node { width: px(36), height: px(36), ..default() }));
        text(t, font, cr.n, 16.0, theme::INK);
        text(t, font, format!("第 {tier} 階"), 12.0, theme::DIM);
    });
    let seasons: Vec<&str> = (0..4).filter(|k| cr.s >> k & 1 == 1).map(|k| SEASONS[k]).collect();
    let mut s = format!("季節:{} · 成熟 {} 小時", seasons.join(""), cr.g);
    if cr.r > 0.0 {
        s += " · 收成後會再長";
    }
    if cr.w {
        s += " · 耕地旁要有水";
    }
    if cr.glow {
        s += " · 會發光";
    }
    text(p, font, s, 13.0, theme::DIM);
    text(p, font, format!("收成過 {} 次", f.harvested[c]), 13.0, theme::DIM);
    text(
        p,
        font,
        if cr.a >= 0 { format!("來源:{} × {}", CROPS[cr.a as usize].n, CROPS[cr.b as usize].n) } else { "來源:一開始的種子、拔雜草".into() },
        13.0,
        theme::DIM,
    );
    let kids: Vec<String> = CROPS
        .iter()
        .enumerate()
        .filter(|(_, k)| k.a as isize == c as isize || k.b as isize == c as isize)
        .map(|(i, k)| {
            let other = if k.a as isize == c as isize { k.b } else { k.a };
            format!("{}(和{})", if f.known(i) { k.n } else { "?" }, CROPS[other as usize].n)
        })
        .collect();
    if !kids.is_empty() {
        text(p, font, format!("可以培育出:{}", kids.join("、")), 13.0, theme::DIM);
    }
}

/// 按下料理頁、品種圖上的東西
pub fn press(h: FarmHit, inv: &mut Inv) {
    inv.dirty = true;
    match h {
        FarmHit::Tab(p) => {
            inv.page = p;
            inv.menu = None;
            inv.eq_sel = None;
            inv.craft_scroll = 0.0;
            inv.scroll2 = 0.0;
        }
        FarmHit::Cook(j) => {
            if farm::cook(&mut inv.bag, j) {
                inv.toast(format!("煮好了:{}", DISHES[j].n));
                inv.notes.push(crate::prog::Ev::Cook);
            } else if farm::DISHES[j].i.iter().all(|&(c, k)| inv.bag.has(farm::ing_id(c), k)) {
                inv.show_hint("背包滿了", 1.4);
            } else {
                inv.show_hint("材料不夠", 1.2);
            }
        }
        FarmHit::Pick(c) => inv.tree_sel = Some(c),
    }
}
