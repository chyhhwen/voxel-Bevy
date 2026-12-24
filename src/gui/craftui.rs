//! 合成頁(背包的「合成」):上面分類,左邊一格一格(做得出來的亮、排前面),右邊是選到的那樣要什麼材料、按「做」。
//! 配方在 items::RECIPES;新的東西照 `kind` 自動分類。

use bevy::prelude::*;

use crate::block::{BED, LANTERN, NAIL, SHRINE, SPRINK, SPRINK2, TORCH, TOURO, is_chest, is_door};
use crate::items::{self, Id, RECIPES, Slot};
use crate::ui::{CELL, CraftScroll, GAP, Hit, Icons, Inv, UiFont, icon, slot_node};
use crate::{Game, gear, theme, tools, wings};

/// 第 0 類是現在材料夠的,不管是什麼
pub const TABS: [&str; 6] = ["能做的", "工具", "生活", "建材", "裝備", "其他"];
const COLS: u16 = 8;
const H: f32 = 402.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CraftHit {
    Tab(usize),
    /// 選第幾條配方
    Pick(usize),
    /// 做第幾條配方幾次
    Make(usize, u16),
}

/// 在第幾類
pub fn kind(id: Id) -> usize {
    let i = items::info(id);
    let b = id as u8;
    if gear::of(id).is_some() {
        4
    } else if i.tool.is_some() || i.bow || matches!(id, items::ARROW | items::BUCKET | items::CAN | items::ROD | items::STAFF) {
        1
    } else if matches!(id, items::STICK | items::FERT) || id < 100 && (matches!(b, TORCH | BED | SPRINK | SPRINK2 | LANTERN | TOURO | SHRINE | NAIL) || is_chest(b) || is_door(b)) {
        2
    } else if items::placeable(id) || matches!(id, items::STEEP | items::GENTLE) {
        3
    } else {
        5
    }
}

/// 這一類要列哪幾條配方、做不做得出來。一樣東西只列一格(有好幾種做法就挑做得出來的);
/// 翅膀和職業道具只列下一級,別的職業的要有前一級才列。做得出來的排前面
pub fn list(inv: &Inv, worn: &gear::Worn, job: Option<usize>, tab: usize) -> Vec<(usize, bool)> {
    let have = |id: Id| inv.bag.count(id) > 0 || worn.s.iter().any(|q| q.id == id);
    let top = |first: Id, n: usize| (0..n).rev().find(|&t| have(first + t as Id));
    let hide = |id: Id| {
        if let Some(t) = wings::tier_of(id) {
            t != top(wings::WING0, wings::TIERS.len()).unwrap_or(0) + 1
        } else if let Some((j, t)) = tools::of(id) {
            let now = top(tools::id(j, 0), tools::TIERS.len());
            t != now.unwrap_or(0) + 1 || now.is_none() && job != Some(j)
        } else {
            false
        }
    };
    let mut l: Vec<(usize, bool)> = Vec::new();
    for (i, r) in RECIPES.iter().enumerate() {
        let id = r.out.0;
        let ok = items::can_craft(&inv.bag, r);
        if (if tab == 0 { !ok } else { kind(id) != tab }) || hide(id) {
            continue;
        }
        match l.iter_mut().find(|x| RECIPES[x.0].out.0 == id) {
            Some(x) if ok && !x.1 => *x = (i, ok),
            Some(_) => {}
            None => l.push((i, ok)),
        }
    }
    l.sort_by_key(|&(i, ok)| (!ok, i));
    l
}

/// 做 id 的配方:做得出來的先,沒有就第一條
fn recipe_of(inv: &Inv, id: Id) -> Option<usize> {
    let all = || RECIPES.iter().enumerate().filter(|(_, r)| r.out.0 == id);
    all().find(|(_, r)| items::can_craft(&inv.bag, r)).or(all().next()).map(|x| x.0)
}

/// 說明只留第一句
pub fn short(id: Id) -> String {
    if let Some((_, p)) = gear::of(id) {
        return format!("裝備:{}。做好才知道加什麼", gear::PARTS[p].s);
    }
    let mut s = items::how(id);
    // 翅膀:怎麼飛背包裡有寫,這裡只留多快、多高
    if wings::tier_of(id).is_some() {
        s = s.split_once(" · ").map_or(s.clone(), |x| x.1.into());
    }
    // 第一句太短(「放在地上」)就再接一句
    let end = s.char_indices().filter(|&(i, c)| i > 15 && matches!(c, '。' | ';')).map(|x| x.0).next().unwrap_or(s.len());
    crate::pad::say(s[..end].trim_end_matches('。'))
}

pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, g: &Game, icons: &Icons, font: &UiFont) {
    let list = list(inv, &g.worn, g.rpg.job, inv.craft_tab);
    let pick = inv.craft_pick.or(list.first().map(|x| x.0));
    let now = pick.map_or(0, |ri| RECIPES[ri].out.0);
    p.spawn(Node { column_gap: px(8), ..default() }).with_children(|t| {
        for (k, n) in TABS.iter().enumerate() {
            theme::button(t, font, n, Hit::Craft(CraftHit::Tab(k)), inv.craft_tab == k);
        }
    });
    p.spawn(Node { column_gap: px(18), ..default() }).with_children(|row| {
        row.spawn((
            Node {
                display: Display::Grid,
                grid_template_columns: RepeatedGridTrack::px(COLS, CELL),
                align_content: AlignContent::Start,
                column_gap: px(GAP),
                row_gap: px(GAP),
                width: px(COLS as f32 * (CELL + GAP) - GAP),
                height: px(H),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition(Vec2::new(0.0, inv.craft_scroll)),
            Hit::CraftList,
            CraftScroll,
        ))
        .with_children(|l| {
            for &(ri, ok) in &list {
                let (id, n) = RECIPES[ri].out;
                slot_node(l, icons, font, Slot::new(id, n), Hit::Craft(CraftHit::Pick(ri)), false, false, id == now, !ok);
            }
            if list.is_empty() {
                l.spawn((Text::new("材料還不夠做東西,點上面的分類看看要什麼"), font.tf(16.0), TextColor(theme::DIM), Node { grid_column: GridPlacement::span(COLS), ..default() }));
            }
        });
        row.spawn((
            Node { flex_direction: FlexDirection::Column, width: px(270), height: px(H), padding: UiRect::all(px(14)), row_gap: px(10), border_radius: BorderRadius::all(px(10)), ..default() },
            BackgroundColor(theme::CARD),
        ))
        .with_children(|c| {
            if let Some(ri) = pick {
                detail(c, ri, inv, &g.worn, icons, font);
            }
        });
    });
}

/// 右邊那張:圖、名字、說明、材料、按鈕
fn detail(c: &mut ChildSpawnerCommands, ri: usize, inv: &Inv, worn: &gear::Worn, icons: &Icons, font: &UiFont) {
    let r = &RECIPES[ri];
    let id = r.out.0;
    c.spawn(Node { column_gap: px(12), align_items: AlignItems::Center, ..default() }).with_children(|h| {
        h.spawn((icon(icons, id), Node { width: px(64), height: px(64), flex_shrink: 0.0, ..default() }));
        h.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), ..default() }).with_children(|x| {
            x.spawn((Text::new(items::recipe_title(r)), font.tf(20.0), TextColor(theme::INK)));
            x.spawn((Text::new(format!("有 {}", inv.bag.count(id))), font.tf(15.0), TextColor(theme::DIM)));
        });
    });
    c.spawn((Text::new(short(id)), font.tf(15.0), TextColor(theme::DIM)));
    c.spawn((Node { width: percent(100), height: px(1), flex_shrink: 0.0, ..default() }, BackgroundColor(theme::LINE)));
    for &(m, k) in &r.ins {
        let have = inv.bag.count(m);
        let ok = have >= k as u32;
        // 材料自己也做得出來的有底色:點一下看它怎麼做
        let from = recipe_of(inv, m);
        let mut e = c.spawn((
            Node { column_gap: px(10), height: px(theme::BTN_H), flex_shrink: 0.0, padding: UiRect::axes(px(8), px(0)), border_radius: BorderRadius::all(px(8)), align_items: AlignItems::Center, ..default() },
            BackgroundColor(if from.is_some() { theme::BTN } else { Color::NONE }),
        ));
        e.with_children(|q| {
            q.spawn((icon(icons, m), Node { width: px(30), height: px(30), flex_shrink: 0.0, ..default() }));
            q.spawn((Text::new(items::name(m)), font.tf(16.0), TextColor(theme::INK), Node { flex_grow: 1.0, ..default() }));
            // 升級要的前一級穿在身上:先脫下來才能用
            let s = if !ok && worn.s.iter().any(|q| q.id == m) { "先脫下來".to_string() } else { format!("{have}/{k}") };
            q.spawn((Text::new(s), font.tf(17.0), TextColor(if ok { theme::OK } else { theme::MISS })));
        });
        if let Some(f) = from {
            e.insert(Hit::Craft(CraftHit::Pick(f)));
        }
    }
    c.spawn(Node { flex_grow: 1.0, ..default() });
    c.spawn(Node { column_gap: px(8), justify_content: JustifyContent::End, ..default() }).with_children(|b| {
        // 同一樣東西的另一種做法
        let same: Vec<usize> = (0..RECIPES.len()).filter(|&i| RECIPES[i].out.0 == id).collect();
        if let [_, _, ..] = same[..] {
            let k = same.iter().position(|&i| i == ri).unwrap_or(0);
            theme::button(b, font, "換做法", Hit::Craft(CraftHit::Pick(same[(k + 1) % same.len()])), false);
        }
        if items::max_stack(id) > 1 {
            theme::go(b, font, "做 5 次", Hit::Craft(CraftHit::Make(ri, 5)), r.ins.iter().all(|&(m, k)| inv.bag.has(m, k * 5)));
        }
        // 前後的空白:這顆寬一點
        let make = if crate::pad::on() { format!("做({})", crate::pad::yes()) } else { "  做  ".into() };
        theme::go(b, font, &make, Hit::Craft(CraftHit::Make(ri, 1)), items::can_craft(&inv.bag, r));
    });
}

pub fn press(h: CraftHit, inv: &mut Inv, g: &mut Game, feet: [f32; 3]) {
    inv.dirty = true;
    match h {
        CraftHit::Tab(k) => {
            inv.craft_tab = k;
            inv.craft_pick = None;
            inv.craft_scroll = 0.0;
        }
        // 手把:選好的那格再按一次就做,不用一路跳到右下角
        CraftHit::Pick(ri) if inv.craft_pick == Some(ri) && crate::pad::on() => press(CraftHit::Make(ri, 1), inv, g, feet),
        CraftHit::Pick(ri) => inv.craft_pick = Some(ri),
        CraftHit::Make(ri, times) => {
            let r = &RECIPES[ri];
            // 材料用完、不在「能做的」裡了,右邊也還是這樣東西
            inv.craft_pick = Some(ri);
            let (mut made, mut left, mut best) = (0, 0, 0);
            for _ in 0..times {
                // 裝備做出來時才擲稀有度和屬性
                let gg = if gear::of(r.out.0).is_some() { gear::roll(gear::Src::Craft, &mut || g.rnd()) } else { 0 };
                let Some(over) = items::craft(&mut inv.bag, r, gg) else { break };
                if made == 0 || gear::rarity(gg) > gear::rarity(best) {
                    best = gg;
                }
                made += r.out.1;
                left += over;
                // 每一件的屬性不一樣,一件一件掉
                g.drops.at_feet(feet, Slot { id: r.out.0, n: over, g: gg });
            }
            if made == 0 {
                return;
            }
            let n = if made > 1 { format!(" ×{made}") } else { String::new() };
            inv.toast(format!("做好了:{}{n}", gear::slot_name(r.out.0, best)));
            if left > 0 {
                inv.show_hint(format!("背包滿了:{} ×{left} 掉在腳邊", items::name(r.out.0)), 1.8);
            }
        }
    }
}
