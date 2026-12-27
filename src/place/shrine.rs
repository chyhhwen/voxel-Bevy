//! 祠:放在地上,對它右鍵列出所有的祠,挑一座傳過去;在大地圖上點祠也可以(atlas.rs)。
//! 清單大家共用(連線時房主記、送給客人),存在 shrines.txt。名字自動取:那一區的名字加「之祠」,重複了加號碼。

use bevy::prelude::*;
use bevy::window::CursorOptions;

use crate::block::SHRINE;
use crate::jobs::Page;
use crate::petui::Named;
use crate::talkui::TalkHit;
use crate::terrain::REGION_NAMES;
use crate::typein::{TypeSpot, shown};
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
        // 無名神社的那座不算在 MAX 裡
        if out.len() <= MAX && !out.iter().any(|s: &Shrine| s.p == [x, y, z]) {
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

/// 放下、拿掉的祠改進清單;改了回傳 true。滿了的話新放的不進清單(只是擺著好看)。
/// home:無名神社的那座在哪,它不算在 MAX 裡
pub fn note(l: &mut Vec<Shrine>, ev: &[([i32; 3], bool)], home: [i32; 3], region: impl Fn(i32, i32) -> usize) -> bool {
    let mut changed = false;
    for &(p, put) in ev {
        let at = l.iter().position(|s| s.p == p);
        match (put, at) {
            (true, None) if l.iter().filter(|s| s.p != home).count() < MAX => {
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

/// 名字最多幾個字
pub const NAME: usize = 12;
/// 改名字:空的、不在清單上的不算
pub fn rename(l: &mut [Shrine], p: [i32; 3], s: &str) -> bool {
    let n = s.chars().filter(|c| !c.is_control()).take(NAME).collect::<String>().trim().to_string();
    let Some(q) = l.iter_mut().find(|q| q.p == p && !n.is_empty() && q.n != n) else { return false };
    q.n = n;
    true
}

/// 世界裡放下、拿掉了祠:房主(或自己一個人玩)改清單、存檔,清單版本加一(連線時再送給客人)。
/// 客人那邊的清單是房主送來的,自己的事件丟掉
pub(crate) fn tick(mut world: ResMut<World>, mut story: ResMut<Story>, saves: Res<crate::Saves>, net: Res<crate::mp::Net>, terrain: Res<crate::Terrain>, mut inv: ResMut<Inv>) {
    // 在面板上改好的名字
    if let Some((p, s)) = inv.shrine_name.take()
        && !net.guest()
        && rename(&mut story.shrines, p, &s)
    {
        story.ver += 1;
        inv.dirty = true;
        crate::save::text_later(&saves.dir, "shrines.txt", to_text(&story.shrines));
    }
    if world.shrine_ev.is_empty() {
        return;
    }
    let ev = std::mem::take(&mut world.shrine_ev);
    if net.guest() {
        return;
    }
    let tg = &terrain.0;
    if note(&mut story.shrines, &ev, tg.nameless().stone(), |x, z| tg.region_at_world(x, z) as usize) {
        story.ver += 1;
        crate::save::text_later(&saves.dir, "shrines.txt", to_text(&story.shrines));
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
pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, at: [i32; 3], g: &Game, font: &UiFont) {
    let text = |c: &mut ChildSpawnerCommands, s: String, size: f32, col: Color| {
        c.spawn((Text::new(s), font.tf(size), TextColor(col)));
    };
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), width: px(520), ..default() }).with_children(|c| {
        let list = &g.story.shrines;
        let here = list.iter().find(|s| s.p == at).map_or("祠".to_string(), |s| s.n.clone());
        // 名字:房主(或一個人玩)點了可以改
        let edit = inv.rename.as_ref().filter(|r| r.0 == Named::Shrine(at));
        c.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), ..default() }).with_children(|r| {
            let mut name = r.spawn((Node { padding: UiRect::axes(px(6), px(2)), min_width: px(90), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(theme::WELL)));
            if !g.net.guest() {
                name.insert(Hit::Talk(TalkHit::NameShrine(at)));
            }
            let (s, col) = edit.map_or((here, theme::GOLD), |(_, s)| (shown(s, &inv.pre), theme::GOLD));
            name.with_children(|n| text(n, s, 20.0, col));
            if edit.is_some() {
                name.insert(TypeSpot);
            }
            if !g.net.guest() {
                text(r, if edit.is_some() { "打名字,Enter 存".into() } else { "點名字可以改".into() }, 15.0, theme::DIM);
            }
        });
        text(c, format!("傳過去要 {} 點魔力,剛被打的 {} 秒內不行", COST as i32, CALM as i32), 16.0, theme::DIM);
        for s in list {
            c.spawn((
                Node { align_items: AlignItems::Center, column_gap: px(10), padding: UiRect::axes(px(10), px(6)), border_radius: BorderRadius::all(px(6)), ..default() },
                BackgroundColor(theme::BTN_OFF),
            ))
            .with_children(|r| {
                let d = ((s.p[0] - at[0]) as f32).hypot((s.p[2] - at[2]) as f32).round() as i32;
                r.spawn(Node { flex_grow: 1.0, ..default() }).with_children(|n| text(n, s.n.clone(), 18.0, theme::INK));
                if s.p == at {
                    text(r, "這裡".into(), 16.0, theme::DIM);
                } else {
                    text(r, format!("{d} 格"), 16.0, theme::DIM);
                    theme::button(r, font, "傳過去", Hit::Talk(TalkHit::Warp(s.p)), true);
                }
            });
        }
        if list.len() <= 1 {
            text(c, "再放一座祠就能傳送".into(), 16.0, theme::DIM);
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
pub fn go(p: [i32; 3], inv: &mut Inv, g: &mut Game, cursor: &mut CursorOptions) {
    if inv.page == Page::Shrine(p) || g.health.dead {
        return;
    }
    let Some(s) = g.story.shrines.iter().find(|s| s.p == p).cloned() else {
        inv.show_hint("那座祠已經不在了", 2.0);
        return;
    };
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
