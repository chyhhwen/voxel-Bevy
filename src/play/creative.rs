//! 創造模式(第 7 段):C 切換。有自己的快捷欄(6 格,全部無限),背包變成全部物品的目錄;
//! 生存背包原封不動,切回來就還給你。挖方塊一下就掉(不給東西),不會受傷,怪物不理你(自己叫出來的 Boss 和怪物除外),
//! 連按兩下空白鍵飛。照網頁版的 CAT、CINV、setCreative、drawCatalog。

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::prelude::*;

use crate::block::*;
use crate::farm::{CROP_ITEM0, CROPS, DISH0, DISHES, SEED0};
use crate::{fish, gear};
use crate::items::{self, BOSS_N, BOSS0, BP_LIST, BP0, GENTLE, Id, STEEP};
use crate::pets;
use crate::ui::{Hit, Icons, Inv, UiFont, icon};
use crate::theme;

/// 目錄:分類名稱和裡面的物品。新物品要加進來,漏了測試會說(creative_catalog_lists_every_item)
pub fn catalog() -> Vec<(&'static str, Vec<Id>)> {
    let b = |v: &[u8]| v.iter().map(|&x| x as Id).collect::<Vec<Id>>();
    vec![
        ("方塊", b(&[GRASS, DIRT, SAND, STONE, WOOD, PLANK, LEAF, GLASS, TORCH, COAL, IRON, DIAMOND, HIHI, SUSUKI, SNOWB, ICE, BASALT, MAGMA, BAMBOO, SUGI])),
        ("建築", {
            let mut v = b(&[ROOF]);
            v.extend([STEEP, GENTLE]);
            v.extend(b(&[SLAB_ROOF, PLASTER, TIMBER, CEDAR, SHOJI, DOOR0, TATAMI, LACQUER, PAVING, GRAVEL, SLAB_WOOD, LANTERN, TOURO]));
            v
        }),
        ("藍圖", (0..BP_LIST.len()).map(|k| BP0 + k as Id).collect()),
        ("裝置", b(&[SPRINK, SPRINK2, BED, CHEST0, SHRINE, NAIL])),
        ("工具", vec![110, 111, 112, 113, 114, 130, 131, 132, 140, 141, 142, items::ROD, items::ROD + 1, items::ROD + 2, items::ROD + 3, items::BAIT0, items::BAIT0 + 1, items::TREASURE_MAP]),
        ("武器", vec![120, 121, 122, 123, 124, items::YOMI_SWORD, 100, 101, items::STAFF]),
        ("裝備", gear::all()),
        ("翅膀", (0..crate::wings::TIERS.len()).map(|t| crate::wings::WING0 + t as Id).collect()),
        ("職業道具", crate::tools::all()),
        ("技能書和卷軸", (0..4).map(|k| items::BOOK0 + k).chain([items::SCROLL, items::SCROLL2]).collect()),
        ("召喚石", (0..BOSS_N.len()).map(|k| BOSS0 + k as Id).collect()),
        ("怪物召喚符", crate::mobs::normals().map(items::mob_charm).collect()),
        ("農具", vec![150, 151, 152, 153, 160, 161, 162, items::LAVA_BUCKET, 163]),
        ("材料", vec![103, 104, 105, 106, 107, 102, 850, 851, 852, 853, 854, 855]),
        ("種子", (0..CROPS.len()).map(|c| SEED0 + c as Id).collect()),
        ("作物", (0..CROPS.len()).map(|c| CROP_ITEM0 + c as Id).collect()),
        ("魚", (0..fish::FISH.len()).map(|k| fish::FISH0 + k as Id).collect()),
        ("料理", (0..DISHES.len()).map(|j| DISH0 + j as Id).collect()),
        ("寵物", {
            let mut v = b(&[EGG, EGG + 1, EGG3]);
            v.extend(pets::ITEM_EGG..=pets::ITEM_TRUFFLE);
            v
        }),
    ]
}

/// 整理背包時排第幾:照目錄的順序(方塊、建築、工具、裝備…),一樣的東西排在一起
pub fn order(id: Id) -> usize {
    static ORDER: LazyLock<HashMap<Id, usize>> = LazyLock::new(|| catalog().into_iter().flat_map(|c| c.1).enumerate().map(|(i, id)| (id, i)).collect());
    ORDER.get(&id).copied().unwrap_or(usize::MAX)
}

/// 創造模式的快捷欄一開始放的東西
pub const CINV0: [Id; 6] = [GRASS as Id, DIRT as Id, SAND as Id, WOOD as Id, PLANK as Id, LEAF as Id];

/// creative.txt:第一行 1/0(開著沒),第二行快捷欄 6 個編號,第三行左手的燈籠(舊存檔沒有)
pub fn to_text(on: bool, cinv: &[Id; 6], left: Id) -> String {
    format!("{}\n{}\n{left}\n", on as u8, cinv.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(" "))
}
pub fn from_text(t: &str) -> (bool, [Id; 6], Id) {
    let mut l = t.lines();
    let on = l.next().is_some_and(|s| s.trim() == "1");
    let v: Vec<Id> = l.next().unwrap_or("").split_whitespace().filter_map(|s| s.parse().ok()).collect();
    let mut c = CINV0;
    if v.len() == 6 && v.iter().all(|&id| id == 0 || items::exists(id)) {
        c.copy_from_slice(&v);
    }
    let left = l.next().and_then(|s| s.trim().parse().ok()).filter(|&id| items::hand_light(id) > 0.0).unwrap_or(0);
    (on, c, left)
}

/// 背包頁(創造模式):上面是創造快捷欄,下面是全部物品
pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, icons: &Icons, font: &UiFont) {
    p.spawn(Node { column_gap: px(4), align_items: AlignItems::Center, ..default() }).with_children(|r| {
        r.spawn((Text::new("快捷欄"), font.tf(13.0), TextColor(theme::DIM), Node { margin: UiRect::right(px(6)), ..default() }));
        for (i, &id) in inv.cinv.iter().enumerate() {
            r.spawn((
                Node {
                    width: px(46),
                    height: px(46),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(5)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(theme::WELL),
                BorderColor::all(if i == inv.sel { theme::INK } else { theme::GOLD }),
                Hit::Cat(true, i as Id),
            ))
            .with_children(|c| {
                if id != 0 {
                    c.spawn((icon(icons, id), Node { width: px(32), height: px(32), ..default() }));
                }
            });
        }
    });
    p.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: px(6), width: px(720), height: px(420), overflow: Overflow::scroll_y(), ..default() },
        ScrollPosition(Vec2::new(0.0, inv.craft_scroll)),
        crate::ui::CraftScroll,
        Hit::CraftList,
    ))
    .with_children(|l| {
        for (h, ids) in catalog() {
            l.spawn((Text::new(format!("{h}  {}", ids.len())), font.tf(14.0), TextColor(theme::INK), Node { flex_shrink: 0.0, ..default() }));
            l.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(3), row_gap: px(3), flex_shrink: 0.0, ..default() }).with_children(|g| {
                for id in ids {
                    g.spawn((
                        Node {
                            width: px(40),
                            height: px(40),
                            border_radius: BorderRadius::all(px(4)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(if inv.info_id == id { theme::ACCENT } else { theme::WELL }),
                        Hit::Cat(false, id),
                    ))
                    .with_children(|c| {
                        c.spawn((icon(icons, id), Node { width: px(30), height: px(30), ..default() }));
                    });
                }
            });
        }
    });
    let s = if inv.info_id != 0 {
        let how = items::how(inv.info_id);
        if how.is_empty() { items::name(inv.info_id).to_string() } else { format!("{}:{how}", items::name(inv.info_id)) }
    } else {
        "點一個物品放進選中的快捷欄格子(1–6 換格子),全部無限;生存背包原封不動".to_string()
    };
    p.spawn((Text::new(s), font.tf(13.0), TextColor(theme::DIM), Node { max_width: px(720), ..default() }));
}

/// 按目錄裡的東西:放進選中的快捷欄格子;按快捷欄:選那格
pub fn press(hot: bool, id: Id, inv: &mut Inv) {
    inv.dirty = true;
    if hot {
        inv.select(id as usize);
    } else {
        let sel = inv.sel;
        inv.cinv[sel] = id;
        inv.toast(format!("快捷欄 {}:{}", sel + 1, items::name(id)));
    }
}
