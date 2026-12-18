//! 祠:放在地上,對它右鍵列出所有的祠,挑一座傳過去。
//! 清單大家共用(連線時房主記、送給客人),存在 shrines.txt。名字自動取:那一區的名字加「之祠」,重複了加號碼。

use bevy::prelude::*;
use bevy::window::CursorOptions;

use crate::block::SHRINE;
use crate::jobs::Page;
use crate::talkui::TalkHit;
use crate::terrain::REGION_NAMES;
use crate::ui::{Hit, Inv, UiFont};
use crate::world::World;
use crate::{Game, Me, Story, theme};

/// 清單最多幾座
pub const MAX: usize = 16;
/// 傳一次要幾點魔力
pub const COST: f32 = 10.0;
/// 被打之後幾秒內不能傳
pub const CALM: f32 = 5.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Shrine {
    pub p: [i32; 3],
    pub n: String,
}

/// 一行一座:x y z 名字
pub fn to_text(l: &[Shrine]) -> String {
    l.iter().map(|s| format!("{} {} {} {}\n", s.p[0], s.p[1], s.p[2], s.n)).collect()
}
pub fn from_text(t: &str) -> Vec<Shrine> {
    let mut out = Vec::new();
    for line in t.lines() {
        let mut it = line.splitn(4, ' ');
        let mut num = || it.next().and_then(|v| v.parse::<i32>().ok());
        let (Some(x), Some(y), Some(z)) = (num(), num(), num()) else { continue };
        let n: String = it.next().unwrap_or("").chars().filter(|c| !c.is_control()).take(16).collect();
        if out.len() < MAX && !out.iter().any(|s: &Shrine| s.p == [x, y, z]) {
            out.push(Shrine { p: [x, y, z], n: if n.is_empty() { "祠".into() } else { n } });
        }
    }
    out
}

/// 新的祠叫什麼:「森林之祠」,有了就「森林之祠 2」、「森林之祠 3」……
pub fn name_for(l: &[Shrine], region: usize) -> String {
    let base = format!("{}之祠", REGION_NAMES[region.min(REGION_NAMES.len() - 1)]);
    if !l.iter().any(|s| s.n == base) {
        return base;
    }
    (2..).map(|k| format!("{base} {k}")).find(|n| !l.iter().any(|s| &s.n == n)).unwrap_or(base)
}

/// 放下、拿掉的祠改進清單;改了回傳 true。滿了的話新放的不進清單(只是擺著好看)
pub fn note(l: &mut Vec<Shrine>, ev: &[([i32; 3], bool)], region: impl Fn(i32, i32) -> usize) -> bool {
    let mut changed = false;
    for &(p, put) in ev {
        let at = l.iter().position(|s| s.p == p);
        match (put, at) {
            (true, None) if l.len() < MAX => {
                let n = name_for(l, region(p[0], p[2]));
                l.push(Shrine { p, n });
                changed = true;
            }
            (false, Some(i)) => {
                l.remove(i);
                changed = true;
            }
            _ => {}
        }
    }
    changed
}

/// 傳到祠旁邊站哪裡(腳的位置):先找前面、再找左右後面,腳下要踩得住、身體兩格要空;都不行就站在屋頂上
pub fn landing(w: &World, p: [i32; 3]) -> [f32; 3] {
    let open = |x: i32, y: i32, z: i32| !crate::block::solid(w.get(x, y, z));
    for (dx, dz) in [(0, 1), (1, 0), (-1, 0), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)] {
        let (x, z) = (p[0] + dx, p[2] + dz);
        for dy in [0, 1, -1] {
            let y = p[1] + dy;
            if crate::block::solid(w.get(x, y - 1, z)) && open(x, y, z) && open(x, y + 1, z) {
                return [x as f32 + 0.5, y as f32, z as f32 + 0.5];
            }
        }
    }
    [p[0] as f32 + 0.5, p[1] as f32 + 1.0, p[2] as f32 + 0.5]
}

/// 世界裡放下、拿掉了祠:房主(或自己一個人玩)改清單、存檔,清單版本加一(連線時再送給客人)。
/// 客人那邊的清單是房主送來的,自己的事件丟掉
pub(crate) fn tick(mut world: ResMut<World>, mut story: ResMut<Story>, saves: Res<crate::Saves>, net: Res<crate::mp::Net>, terrain: Res<crate::Terrain>) {
    if world.shrine_ev.is_empty() {
        return;
    }
    let ev = std::mem::take(&mut world.shrine_ev);
    if net.guest() {
        return;
    }
    let tg = &terrain.0;
    if note(&mut story.shrines, &ev, |x, z| tg.region_at_world(x, z) as usize) {
        story.ver += 1;
        if let Err(e) = crate::save::save_text(&saves.dir, "shrines.txt", &to_text(&story.shrines)) {
            error!("存檔失敗 shrines.txt: {e}");
        }
    }
}

/// 選好了要傳的祠:先把人移過去等區塊載入,載入了再找站的地方
pub(crate) fn land(world: Res<World>, mut story: ResMut<Story>, mut me: Single<&mut Me>) {
    let Some((p, moved)) = story.warp else { return };
    if !moved {
        me.body = crate::physics::Player::new([p[0] as f32 + 0.5, p[1] as f32, p[2] as f32 + 1.5]);
        me.ready = false;
        me.from_save = true;
        story.warp = Some((p, true));
    }
    if !world.loaded(p[0], p[2]) {
        return;
    }
    me.body.pos = landing(&world, p);
    story.warp = None;
}

/// 祠的清單:每一座一行,名字、離這座多遠、「傳過去」
pub fn panel(p: &mut ChildSpawnerCommands, at: [i32; 3], g: &Game, font: &UiFont) {
    let text = |c: &mut ChildSpawnerCommands, s: String, size: f32, col: Color| {
        c.spawn((Text::new(s), font.tf(size), TextColor(col)));
    };
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), width: px(520), ..default() }).with_children(|c| {
        let list = &g.story.shrines;
        let here = list.iter().find(|s| s.p == at).map_or("祠".to_string(), |s| s.n.clone());
        text(c, here, 18.0, theme::GOLD);
        text(c, format!("選一座祠傳過去:每次 {} 點魔力,被打之後 {} 秒內不行。最多 {} 座,現在 {} 座。", COST as i32, CALM as i32, MAX, list.len()), 13.0, theme::DIM);
        for (k, s) in list.iter().enumerate() {
            c.spawn((
                Node { align_items: AlignItems::Center, column_gap: px(10), padding: UiRect::axes(px(10), px(6)), border_radius: BorderRadius::all(px(6)), ..default() },
                BackgroundColor(theme::BTN_OFF),
            ))
            .with_children(|r| {
                let d = ((s.p[0] - at[0]) as f32).hypot((s.p[2] - at[2]) as f32).round() as i32;
                r.spawn(Node { flex_grow: 1.0, ..default() }).with_children(|n| text(n, s.n.clone(), 15.0, theme::INK));
                if s.p == at {
                    text(r, "這裡".into(), 13.0, theme::DIM);
                } else {
                    text(r, format!("約 {d} 格"), 13.0, theme::DIM);
                    r.spawn((
                        Node { padding: UiRect::axes(px(12), px(5)), border_radius: BorderRadius::all(px(5)), flex_shrink: 0.0, ..default() },
                        BackgroundColor(theme::ACCENT),
                        Hit::Talk(TalkHit::Warp(k)),
                    ))
                    .with_children(|b| text(b, "傳過去".into(), 14.0, theme::INK));
                }
            });
        }
        if list.len() <= 1 {
            text(c, "再放一座祠,就能在兩座之間傳送。".into(), 13.0, theme::DIM);
        }
    });
}

/// 現在不能傳的原因:剛被打、魔力不夠(創造模式不用魔力)
pub fn why_not(calm: f32, mp: f32, creative: bool) -> Option<String> {
    if calm < CALM {
        return Some(format!("剛被打,{} 秒後才能傳送", (CALM - calm).ceil() as i32));
    }
    if !creative && mp < COST {
        return Some(format!("魔力不夠(要 {} 點)", COST as i32));
    }
    None
}

/// 按了「傳過去」:檢查魔力、剛被打,扣魔力,關掉面板(真的移動在 land)
pub fn go(k: usize, inv: &mut Inv, g: &mut Game, cursor: &mut CursorOptions) {
    let Page::Shrine(at) = inv.page else { return };
    let Some(s) = g.story.shrines.get(k).cloned() else { return };
    if s.p == at || g.health.dead {
        return;
    }
    // 那一格看得到但已經不是祠了(被拆了,清單還沒更新)
    if g.world.loaded(s.p[0], s.p[2]) && g.world.get(s.p[0], s.p[1], s.p[2]) != SHRINE {
        inv.show_hint(format!("{}已經不在了", s.n), 2.0);
        return;
    }
    if let Some(why) = why_not(g.health.calm, g.rpg.mp, inv.creative) {
        inv.show_hint(why, 2.0);
        return;
    }
    if !inv.creative {
        g.rpg.mp -= COST;
    }
    g.story.warp = Some((s.p, false));
    crate::ui::set_open(inv, cursor, false);
    inv.toast(format!("傳送到 {}", s.n));
}
