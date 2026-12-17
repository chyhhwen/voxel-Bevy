//! 市集(第 7 段):賣背包裡的東西、買工具和方塊、買發現過的種子。
//! 照網頁版的 SHOP、sellPrice、shopList、sellSlot、buyItem、drawShop。

use bevy::prelude::*;

use crate::block;
use crate::farm::{self, CROPS, DISHES, Farm, SEED0};
use crate::gear;
use crate::items::{self, BP_LIST, BP0, Bag, Id};
use crate::ui::{DIM, Hit, Icons, Inv, UiFont, icon};

const GOLD: Color = Color::srgb(1.0, 0.85, 0.4);

/// 一定買得到的東西 [編號, 價錢](藍圖接在後面,種子看發現了哪些)
const SHOP: [(Id, u32); 17] = [
    (150, 20),
    (152, 150),
    (160, 30),
    (161, 40),
    (163, 12),
    (block::SPRINK as Id, 160),
    (block::SPRINK2 as Id, 480),
    (block::BED as Id, 80),
    (block::CHEST0 as Id, 20),
    (block::GLASS as Id, 3),
    (block::PLANK as Id, 2),
    (block::TORCH as Id, 3),
    (block::ROOF as Id, 3),
    (block::PLASTER as Id, 2),
    (block::SHOJI as Id, 4),
    (block::TATAMI as Id, 4),
    (block::LANTERN as Id, 12),
];

/// 市集收購一個多少錢(0 = 不收)
pub fn sell_price(id: Id, g: u32, season: usize) -> u32 {
    if let Some(c) = farm::produce_crop(id) {
        let k = if farm::in_season(c, season) { 1.0 } else { 1.3 };
        return (CROPS[c].p as f32 * k).round() as u32;
    }
    if let Some(c) = farm::seed_crop(id) {
        return (CROPS[c].sd >> 1).max(1);
    }
    if let Some(d) = farm::dish_of(id) {
        return DISHES[d].p;
    }
    if gear::of(id).is_some() {
        return (gear::sell(id) as f32 * (1.0 + 0.6 * gear::rarity(g) as f32)).round() as u32;
    }
    items::info(id).sell
}

/// 買得到的東西 [編號, 價錢]
pub fn shop_list(f: &Farm) -> Vec<(Id, u32)> {
    let mut v: Vec<(Id, u32)> = SHOP.to_vec();
    v.extend(BP_LIST.iter().enumerate().map(|(k, &(_, p))| (BP0 + k as Id, p)));
    v.extend((0..CROPS.len()).filter(|&c| f.known(c)).map(|c| (SEED0 + c as Id, CROPS[c].sd)));
    v
}

/// 賣掉背包第 i 格的 1 個或整組,回傳賺了多少(0 = 沒賣)
pub fn sell_slot(bag: &mut Bag, coins: &mut u32, i: usize, all: bool, season: usize) -> u32 {
    let s = bag.s[i];
    let price = if s.is_empty() { 0 } else { sell_price(s.id, s.g, season) };
    if price == 0 {
        return 0;
    }
    let n = if all { s.n } else { 1 };
    bag.take_from(i, n);
    *coins += price * n as u32;
    price * n as u32
}

/// 買 n 個(錢不夠、背包放不下就少買),回傳買了幾個;0 的時候附上原因
pub fn buy(bag: &mut Bag, coins: &mut u32, id: Id, price: u32, n: u16) -> Result<u16, &'static str> {
    let n = n.min((*coins / price.max(1)).min(u16::MAX as u32) as u16);
    let n = bag.room_for(id, n);
    if n == 0 {
        return Err(if *coins < price { "金幣不夠" } else { "背包滿了" });
    }
    *coins -= price * n as u32;
    bag.give(id, n, 0);
    Ok(n)
}

// ---- 市集頁 ----

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ShopHit {
    Sell(usize, bool),
    Buy(Id, u32, u16),
}

fn text(p: &mut ChildSpawnerCommands, font: &UiFont, s: impl Into<String>, size: f32, c: Color) {
    p.spawn((Text::new(s), font.tf(size), TextColor(c)));
}

fn btn(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, h: ShopHit, ok: bool) {
    p.spawn((
        Node { padding: UiRect::axes(px(9), px(3)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
        BackgroundColor(if ok { Color::srgba(0.35, 0.55, 0.85, 0.9) } else { Color::srgba(1.0, 1.0, 1.0, 0.08) }),
        Hit::Shop(h),
    ))
    .with_children(|c| {
        text(c, font, label, 13.0, if ok { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.3) });
    });
}

fn row(p: &mut ChildSpawnerCommands, icons: &Icons, font: &UiFont, id: Id, name: String, price: String, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn(Node { column_gap: px(8), align_items: AlignItems::Center, flex_shrink: 0.0, padding: UiRect::axes(px(4), px(2)), ..default() })
        .with_children(|r| {
            r.spawn((icon(icons, id), Node { width: px(28), height: px(28), flex_shrink: 0.0, ..default() }));
            r.spawn((Text::new(name), font.tf(13.0), Node { flex_grow: 1.0, ..default() }));
            text(r, font, price, 13.0, GOLD);
            f(r);
        });
}

fn column(p: &mut ChildSpawnerCommands, scroll: f32, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: px(3), width: px(400), height: px(430), overflow: Overflow::scroll_y(), ..default() },
        ScrollPosition(Vec2::new(0.0, scroll)),
        crate::ui::CraftScroll,
        Hit::CraftList,
    ))
    .with_children(f);
}

pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, f: &Farm, coins: u32, season: usize, icons: &Icons, font: &UiFont) {
    text(p, font, format!("金幣 {coins}"), 16.0, GOLD);
    p.spawn(Node { column_gap: px(20), ..default() }).with_children(|cols| {
        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|c| {
            text(c, font, "賣出", 15.0, Color::srgb(1.0, 0.92, 0.7));
            c.spawn((
                Node { flex_direction: FlexDirection::Column, row_gap: px(3), width: px(400), height: px(400), overflow: Overflow::scroll_y(), ..default() },
                ScrollPosition(Vec2::new(0.0, inv.scroll2)),
                crate::ui::Scroll2,
                Hit::CraftList,
            ))
            .with_children(|l| {
                let mut any = false;
                for (i, s) in inv.bag.s.iter().enumerate() {
                    let pr = if s.is_empty() { 0 } else { sell_price(s.id, s.g, season) };
                    if pr == 0 {
                        continue;
                    }
                    any = true;
                    let off = farm::produce_crop(s.id).is_some_and(|c| !farm::in_season(c, season));
                    let price = if off { format!("{pr} 元 非當季") } else { format!("{pr} 元") };
                    row(l, icons, font, s.id, format!("{} ×{}", gear::slot_name(s.id, s.g), s.n), price, |r| {
                        btn(r, font, "賣 1", ShopHit::Sell(i, false), true);
                        btn(r, font, "全部", ShopHit::Sell(i, true), true);
                    });
                }
                if !any {
                    text(l, font, "背包裡沒有能賣的東西", 13.0, DIM);
                }
            });
            text(c, font, "不合季節的作物賣價多 30%", 12.0, DIM);
        });
        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|c| {
            text(c, font, "購買", 15.0, Color::srgb(1.0, 0.92, 0.7));
            column(c, inv.craft_scroll, |l| {
                for (id, price) in shop_list(f) {
                    row(l, icons, font, id, items::name(id).to_string(), format!("{price} 元"), |r| {
                        btn(r, font, "買", ShopHit::Buy(id, price, 1), coins >= price);
                        btn(r, font, "×5", ShopHit::Buy(id, price, 5), coins >= price * 5);
                    });
                }
            });
            text(c, font, "發現新品種後,這裡就能買到它的種子", 12.0, DIM);
        });
    });
}

pub fn press(h: ShopHit, inv: &mut Inv, coins: &mut u32, season: usize) {
    inv.dirty = true;
    match h {
        ShopHit::Sell(i, all) => {
            let s = inv.bag.s[i];
            let got = sell_slot(&mut inv.bag, coins, i, all, season);
            if got > 0 {
                inv.notes.push(crate::prog::Ev::Sold(got));
                inv.toast(format!("金幣 +{got}({})", gear::slot_name(s.id, s.g)));
            }
        }
        ShopHit::Buy(id, price, n) => match buy(&mut inv.bag, coins, id, price, n) {
            Ok(k) => inv.toast(format!("買了 {} ×{k}", items::name(id))),
            Err(why) => inv.show_hint(why, 1.4),
        },
    }
}
