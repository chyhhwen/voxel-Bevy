//! 面板裡三頁:跟村民說話(網頁版 npcDraw / npcAct)、成就(drawProg)、設定(和平模式、新手引導、操作說明)。

use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::window::CursorOptions;

use crate::arena::ROUNDS;
use crate::bind::{self, Act};
use crate::folk::{self, DWELL0};
use crate::items::{BOSS_N, Id, Slot};
use crate::jobs::Page;
use crate::mobs::LEVELS;
use crate::prog::{ACH, CATS, Ev};
use crate::ui::{Hit, Inv, UiFont};
use crate::theme;
use crate::sfx::VOL_MAX;
use crate::view::{Bar, FOV_STEP, SENS_STEP, SIZE_STEP};
use crate::village::{self, NPCS, Now};
use crate::Game;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TalkHit {
    /// 對話框裡第幾張卡片的按鈕
    Card(usize),
    Bye,
    Peace,
    /// 強化 Boss 開 / 關
    Strong,
    /// 難度換成第幾級(mobs::LEVELS)
    Level(usize),
    /// 音量調小 / 調大一格
    Vol(i8),
    /// 滑鼠靈敏度換成百分之幾
    Sens(i32),
    /// 手把靈敏度
    PadSens(i32),
    /// 手把按鈕的名字照哪一家的
    PadNames(usize),
    /// 介面大小
    Size(i32),
    /// 視野角度換成幾度
    Fov(i32),
    Dist(i32),
    /// 打開設定按鍵頁 / 回到設定
    Keys,
    Menu,
    /// 設定按鍵頁:換這個動作的鍵、全部換回預設
    Key(Act),
    KeysReset,
    Tut,
    /// 回到主畫面
    Home,
    /// 換成拖進來的網頁版世界 / 不換
    Import,
    NoImport,
    /// 祠的清單、大地圖:傳到哪一座
    Warp([i32; 3]),
    /// 祠的名字:點了就改(ui.rs 直接處理,要用到視窗)
    NameShrine([i32; 3]),
}

pub fn text(p: &mut ChildSpawnerCommands, font: &UiFont, s: impl Into<String>, size: f32, c: Color) {
    p.spawn((Text::new(s), font.tf(size), TextColor(c)));
}

pub fn btn(p: &mut ChildSpawnerCommands, font: &UiFont, label: &str, h: TalkHit, on: bool) {
    theme::button(p, font, label, Hit::Talk(h), on);
}

/// 一條刻度:按住拖曳,或點哪一格就換到那一格(view::drag)
fn bar(p: &mut ChildSpawnerCommands, b: Bar, g: &Game) {
    let now = b.now(&g.sfx, &g.view);
    p.spawn((Node { align_items: AlignItems::Center, height: px(theme::BTN_H), ..default() }, b)).with_children(|r| {
        for i in 0..b.n() {
            r.spawn(Node { padding: UiRect::axes(px(1), px(0)), ..default() }).with_children(|s| {
                s.spawn((
                    Node { width: px(16), height: px(if i == now { 26 } else { 14 }), border_radius: BorderRadius::all(px(2)), ..default() },
                    BackgroundColor(if i <= now { theme::ACCENT } else { theme::BTN }),
                ));
            });
        }
    });
}

/// 「請他搬走」按過一下(Inv.free_arm 的編號從這裡往下數,不會跟寵物的撞到)
const LEAVE: u32 = u32::MAX;

/// 正在跟誰說話:五位村民,或村子裡的住戶
pub fn name_of(g: &Game, i: usize) -> &'static str {
    match i.checked_sub(DWELL0) {
        Some(id) => folk::who(g.terrain.0.seed, &g.story.homes, id).map_or("", |q| q.n),
        None => NPCS[i].n,
    }
}

/// 跟村民說話要的:對話、卡片
fn talk_of(g: &Game, inv: &Inv, i: usize) -> (String, Vec<village::Card>) {
    if let Some(id) = i.checked_sub(DWELL0) {
        let seed = g.terrain.0.seed;
        let Some(q) = folk::who(seed, &g.story.homes, id) else { return default() };
        let mood = match (g.clock.parade, folk::mood(g.folks.get(id).is_some_and(|d| d.sit), g.clock.tod)) {
            (crate::parade::Parade::Now, _) => folk::Mood::Parade,
            (_, folk::Mood::Out) if g.story.ruin.now.is_some() => folk::Mood::Mend,
            (crate::parade::Parade::Tonight, folk::Mood::Out) => folk::Mood::Omen,
            (_, folk::Mood::Out) if crate::festival::of(g.clock.day) => folk::Mood::Fest,
            (_, m) => m,
        };
        let (say, mut cards) = folk::talk(&g.quests, &q, id, seed, g.clock.day, g.folks.talks, mood, inv.creative, g.rpg.job.is_some(), &folk::found(&g.farm), &|it| inv.bag.count(it));
        // 搬來住的可以請他走(要按兩下);客人不行,房子是房主的
        if matches!(q.job, folk::Job::Lodger(_)) && !g.net.guest() {
            let sure = inv.free_arm.0 == LEAVE - id as u32 && inv.clock_now() - inv.free_arm.1 < 3.0;
            cards.push(village::Card { id: "leave".into(), act: 'l', title: "要用這張床".into(), steps: vec![], reward: String::new(), verb: if sure { "確定?" } else { "請他搬走" }.into() });
        }
        return (say, cards);
    }
    let (found, tk) = crate::people::now(&g.farm, &g.pets);
    let w = Now { day: g.clock.day, found: &found, peace: g.story.peace, reg: g.prog.reg, tamed_kinds: tk };
    let count = |id: Id| inv.bag.count(id);
    let hint = |r: usize| match g.terrain.0.yomi().filter(|_| r == crate::arena::YOMI) {
        // 黃泉:說的是地面上那座鳥居在哪
        Some(q) => {
            let [x, z] = q.door();
            format!("入口是一座朱紅的鳥居,在出生點往{}約 {:.0} 格(X {x}、Z {z}),沿著坡道走到最底下就是祭壇。帶夠竹燈籠和吃的。", crate::arena::dir8(x as f32, z as f32), (x as f32).hypot(z as f32))
        }
        None => format!("{}{}", crate::arena::hint(&g.story.arenas, &g.story.plan, r), crate::dungeon::hint(r)),
    };
    let (mut say, cards) = village::talk(&g.quests, i, &w, inv.creative, g.rpg.job.is_some(), &count, &hint);
    if i == village::FISHER
        && let Some(s) = crate::people::spots(&g.story, &g.npc_q).get(i)
        && let Some(l) = g.terrain.0.lakes(s.x as i32, s.z as i32, 300).first()
    {
        say += &format!("\n\n聽說最近的地底湖在 X {}、Z {} 的底下,大約 Y {} 那麼深。", l.x, l.z, l.level + 1);
    }
    (say, cards)
}

pub fn talk_panel(p: &mut ChildSpawnerCommands, inv: &Inv, g: &Game, i: usize, font: &UiFont) {
    let (say, cards) = talk_of(g, inv, i);
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(10), width: px(640), ..default() }).with_children(|c| {
        text(c, font, say, 18.0, theme::INK);
        for (k, cd) in cards.iter().enumerate() {
            // 賣的東西:一樣一行
            if cd.act == 'b' {
                c.spawn((
                    Node { column_gap: px(10), align_items: AlignItems::Center, padding: UiRect::axes(px(12), px(4)), border_radius: BorderRadius::all(px(8)), ..default() },
                    BackgroundColor(theme::BTN_OFF),
                ))
                .with_children(|b| {
                    b.spawn((Text::new(cd.title.clone()), font.tf(17.0), TextColor(theme::INK), Node { width: px(150), ..default() }));
                    b.spawn((Text::new(cd.steps.join(" ")), font.tf(15.0), TextColor(theme::DIM), Node { flex_grow: 1.0, ..default() }));
                    btn(b, font, &cd.verb, TalkHit::Card(k), true);
                });
                continue;
            }
            // 任務:左邊寫要做什麼、給什麼,右邊是按鈕
            c.spawn((
                Node { column_gap: px(12), align_items: AlignItems::Center, padding: UiRect::axes(px(12), px(8)), border_radius: BorderRadius::all(px(8)), ..default() },
                BackgroundColor(theme::BTN_OFF),
            ))
            .with_children(|r| {
                r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), flex_grow: 1.0, flex_basis: px(0), ..default() }).with_children(|b| {
                    text(b, font, format!("{} {}", if cd.act == 'i' { "✓" } else { "◆" }, cd.title), 18.0, theme::INK);
                    for s in &cd.steps {
                        text(b, font, s, 16.0, theme::INK);
                    }
                    if !cd.reward.is_empty() {
                        text(b, font, format!("獎勵:{}", cd.reward), 16.0, theme::GOLD);
                    }
                });
                if cd.act == ' ' {
                    text(r, font, &cd.verb, 16.0, theme::DIM);
                } else {
                    btn(r, font, &cd.verb, TalkHit::Card(k), !matches!(cd.act, 'n' | 'l'));
                }
            });
        }
        c.spawn(Node { margin: UiRect::top(px(6)), ..default() }).with_children(|r| btn(r, font, "再見", TalkHit::Bye, false));
    });
}

/// 住戶今天的事:收下他送的東西,或把他要的交給他。一天一次
fn help_folk(g: &mut Game, inv: &mut Inv, id: usize, feet: [f32; 3]) {
    let (seed, day) = (g.terrain.0.seed, g.clock.day);
    let Some(q) = folk::who(seed, &g.story.homes, id) else { return };
    let (it, n) = match folk::today(&g.quests, &q, id, seed, day, &folk::found(&g.farm)) {
        Some(folk::Deal::Gift(it, n, _)) => {
            inv.toast(format!("{}送你:{} ×{n}", q.n, crate::items::name(it)));
            (it, n)
        }
        Some(folk::Deal::Want { id: it, n, coins, extra, .. }) if inv.bag.count(it) >= n => {
            inv.bag.take(it, n as u16);
            g.wallet.coins += coins;
            let job = g.rpg.job.is_some();
            if job {
                g.rpg.gain_xp((coins >> 1) as i32);
            }
            inv.notes.push(Ev::Qd);
            inv.toast(format!("幫了{}的忙\n獎勵:{}", q.n, village::reward_text((coins, coins >> 1, extra.0, extra.1), job)));
            extra
        }
        _ => return,
    };
    g.quests.folk.insert(id as u32, day);
    let left = inv.give(it, n, 0);
    if left > 0 {
        inv.show_hint("背包滿了,東西掉在腳邊", 2.0);
        g.drops.at_feet(feet, Slot::new(it, left));
    }
}

/// 跟村民 i 說話的按鈕:接受、交任務、放棄
fn act(g: &mut Game, inv: &mut Inv, i: usize, k: usize, feet: [f32; 3]) {
    if let Some(id) = i.checked_sub(DWELL0)
        && talk_of(g, inv, i).1.get(k).is_some_and(|c| c.act == 'l')
    {
        inv.dirty = true;
        let (key, now) = (LEAVE - id as u32, inv.clock_now());
        if inv.free_arm.0 == key && now - inv.free_arm.1 < 3.0 {
            inv.free_arm = (0, -9.0);
            crate::lodge::leave(g, inv, id / 2);
            inv.page = Page::Bag;
            inv.open = false;
        } else {
            inv.free_arm = (key, now);
        }
        return;
    }
    if inv.creative {
        return;
    }
    if let Some(id) = i.checked_sub(DWELL0) {
        help_folk(g, inv, id, feet);
        inv.dirty = true;
        return;
    }
    let (_, cards) = talk_of(g, inv, i);
    let Some(cd) = cards.get(k) else { return };
    match cd.act {
        // 村長的見面禮:雛翼
        'o' if cd.id == village::GIFT => {
            g.quests.gift = true;
            let left = inv.give(crate::wings::WING0, 1, 0);
            if left > 0 {
                g.drops.at_feet(feet, Slot::new(crate::wings::WING0, left));
            }
            inv.toast(format!("拿到 {}!打開背包穿上,按 {} 起飛", crate::wings::TIERS[0].n, Act::Fly.name()));
        }
        'o' => {
            if let Some(t) = g.quests.accept(&cd.id) {
                inv.toast(t);
            }
        }
        // 跟漁夫買:卡片編號是「物品 幾個 多少錢」
        'b' => {
            let v: Vec<u32> = cd.id.split(' ').filter_map(|s| s.parse().ok()).collect();
            let &[id, n, p] = &v[..] else { return };
            if g.wallet.coins < p {
                inv.show_hint("金幣不夠", 1.5);
            } else if inv.bag.room_for(id as Id, n as u16) < n as u16 {
                inv.show_hint("背包滿了", 1.5);
            } else {
                g.wallet.coins -= p;
                inv.give(id as Id, n as u16, 0);
                inv.show_hint(format!("買了{}", cd.title), 1.5);
            }
        }
        'n' => {
            g.quests.drop(&cd.id);
            inv.show_hint("放棄了", 1.2);
        }
        'i' => {
            let bag = inv.bag.clone();
            let count = |id: Id| bag.count(id);
            let day = g.clock.day;
            let Some((give, d)) = g.quests.hand_in(&cd.id, day, &count) else { return };
            if let Some((id, n)) = give {
                inv.bag.take(id, n as u16);
            }
            g.wallet.coins += d.r.0;
            if g.rpg.job.is_some() {
                g.rpg.gain_xp(d.r.1 as i32);
            }
            // 升級釣竿:背包裡有前一級的就拿去改,沒有就直接給一支新的
            if village::rod_quest(&cd.id).is_some() {
                inv.bag.take(d.r.2 - 1, 1);
            }
            if d.r.2 != 0 {
                let left = inv.give(d.r.2, d.r.3, 0);
                if left > 0 {
                    inv.show_hint("背包滿了,獎勵的東西掉在腳邊", 2.0);
                    g.drops.at_feet(feet, Slot::new(d.r.2, left));
                }
            }
            if cd.id.starts_with('d') {
                inv.notes.push(Ev::Qd);
            }
            inv.toast(format!("任務完成:{}\n獎勵:{}", d.t, village::reward_text(d.r, g.rpg.job.is_some())));
        }
        _ => {}
    }
    inv.dirty = true;
}

/// 成就頁:總數、地區和 Boss,再一組一組列出來(拿到的亮、沒拿到的顯示進度)
pub fn prog_panel(p: &mut ChildSpawnerCommands, inv: &Inv, g: &Game, font: &UiFont) {
    let pr = &g.prog;
    let c = crate::prog_ctx(g);
    text(
        p,
        font,
        format!("成就 {}/{}   地區 {}/5   Boss {}/5", pr.got_n(), ACH.len(), pr.regions(), pr.bosses()),
        18.0,
        theme::GOLD,
    );
    p.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: px(4), width: px(860), height: px(530), overflow: Overflow::scroll_y(), ..default() },
        ScrollPosition(Vec2::new(0.0, inv.craft_scroll)),
        crate::ui::CraftScroll,
        Hit::CraftList,
    ))
    .with_children(|l| {
        for (ci, cat) in CATS.iter().enumerate() {
            text(l, font, *cat, 17.0, theme::INK);
            for (k, a) in ACH.iter().enumerate().filter(|(_, a)| a.cat == ci) {
                let got = pr.got[k] > 0;
                let (v, goal) = ((a.v)(pr, &c), (a.goal)(&c));
                l.spawn(Node { column_gap: px(10), padding: UiRect::axes(px(6), px(5)), flex_shrink: 0.0, ..default() }).with_children(|r| {
                    let col = if got { theme::INK } else { theme::DIM };
                    r.spawn((Text::new(if got { "★" } else { "☆" }), font.tf(18.0), TextColor(if got { theme::GOLD } else { theme::DIM })));
                    r.spawn((Text::new(a.n), font.tf(17.0), TextColor(col), Node { width: px(140), ..default() }));
                    r.spawn((Text::new(a.d), font.tf(15.0), TextColor(col), Node { flex_grow: 1.0, ..default() }));
                    let right = if got { format!("第 {} 天", pr.got[k]) } else { format!("{} / {}", v.min(goal), goal) };
                    r.spawn((Text::new(right), font.tf(15.0), TextColor(if got { theme::GOLD } else { theme::DIM })));
                });
            }
        }
    });
}

/// 設定頁的一行:左邊名字,右邊要按的
fn line(c: &mut ChildSpawnerCommands, font: &UiFont, name: &str, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    c.spawn(Node { column_gap: px(10), align_items: AlignItems::Center, min_height: px(theme::BTN_H), ..default() }).with_children(|r| {
        r.spawn((Text::new(name), font.tf(17.0), TextColor(theme::INK), Node { width: px(110), flex_shrink: 0.0, ..default() }));
        f(r);
    });
}

pub fn menu_panel(p: &mut ChildSpawnerCommands, g: &Game, font: &UiFont) {
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(14), width: px(560), ..default() }).with_children(|c| {
        if let Some(im) = &g.saves.import {
            import_box(c, font, im, g.saves.import_go);
        }
        line(c, font, "難度", |r| {
            for (k, l) in LEVELS.iter().enumerate() {
                btn(r, font, l.n, TalkHit::Level(k), k == g.story.level && !g.story.peace);
            }
            btn(r, font, "沒有怪物", TalkHit::Peace, g.story.peace);
        });
        let rounds = g.story.rounds;
        if rounds.open && !g.net.guest() {
            line(c, font, "強化 Boss", |r| {
                btn(r, font, if rounds.off { "關" } else { "開" }, TalkHit::Strong, !rounds.off);
                let list: Vec<String> = BOSS_N.iter().zip(rounds.done).filter(|q| q.1 > 0).map(|(n, d)| format!("{n} {d}/{ROUNDS}")).collect();
                text(r, font, list.join("  "), 14.0, theme::DIM);
            });
        }
        let v = g.sfx.vol_step();
        let vol = if v == 0 { "靜音".to_string() } else { format!("{}%", v * 100 / VOL_MAX) };
        let (sens, stick, size, fov, d) = (g.view.sens, g.view.pad, g.view.size, g.view.fov, g.view.dist);
        for (name, b, less, more, now) in [
            ("音量", Bar::Vol, TalkHit::Vol(-1), TalkHit::Vol(1), vol),
            ("介面大小", Bar::Size, TalkHit::Size(size - SIZE_STEP), TalkHit::Size(size + SIZE_STEP), format!("{size}%")),
            ("滑鼠靈敏度", Bar::Sens, TalkHit::Sens(sens - SENS_STEP), TalkHit::Sens(sens + SENS_STEP), format!("{sens}%")),
            ("手把靈敏度", Bar::Pad, TalkHit::PadSens(stick - SENS_STEP), TalkHit::PadSens(stick + SENS_STEP), format!("{stick}%")),
            ("視野角度", Bar::Fov, TalkHit::Fov(fov - FOV_STEP), TalkHit::Fov(fov + FOV_STEP), format!("{fov}°")),
            ("看多遠", Bar::Dist, TalkHit::Dist(d - 1), TalkHit::Dist(d + 1), format!("{} 格", d * crate::world::CW)),
        ] {
            if b == Bar::Pad && !crate::pad::here() {
                continue;
            }
            line(c, font, name, |r| {
                btn(r, font, "−", less, false);
                bar(r, b, g);
                btn(r, font, "+", more, false);
                text(r, font, now, 17.0, theme::INK);
            });
        }
        if crate::pad::here() {
            line(c, font, "手把按鈕", |r| {
                for (k, n) in crate::pad::PICK.iter().enumerate() {
                    btn(r, font, n, TalkHit::PadNames(k), k == g.view.pad_names);
                }
            });
        }
        if g.net.guest() && d > crate::VIEW {
            text(c, font, format!("在朋友的世界最遠 {} 格", crate::VIEW * crate::world::CW), 14.0, theme::DIM);
        }
        c.spawn(Node { column_gap: px(10), margin: UiRect::top(px(8)), ..default() }).with_children(|r| {
            btn(r, font, "按鍵和操作", TalkHit::Keys, false);
            btn(r, font, "新手引導", TalkHit::Tut, false);
            r.spawn(Node { flex_grow: 1.0, ..default() });
            btn(r, font, "回到主畫面", TalkHit::Home, true);
        });
    });
}

/// 拖進網頁版存檔後的確認框
fn import_box(c: &mut ChildSpawnerCommands, font: &UiFont, im: &crate::websave::Import, going: bool) {
    c.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: px(8), padding: UiRect::all(px(12)), border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(6)), ..default() },
        BorderColor::all(theme::GOLD),
        BackgroundColor(theme::WELL),
    ))
    .with_children(|b| {
        text(b, font, "要換成網頁版的世界嗎?", 18.0, theme::GOLD);
        let who = if im.name.is_empty() { String::new() } else { format!("{}:", im.name) };
        text(b, font, format!("{who}{}", im.sum), 15.0, theme::INK);
        let keep = crate::websave::free_backup(std::path::Path::new("saves"));
        let keep = keep.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        text(b, font, format!("現在這個世界會整個留在 saves/{keep},成就和新手引導會合在一起。換好遊戲會自己重開。"), 15.0, theme::DIM);
        b.spawn(Node { column_gap: px(12), ..default() }).with_children(|r| {
            if going {
                text(r, font, "換世界中…", 16.0, theme::GOLD);
            } else {
                btn(r, font, "換成這個世界", TalkHit::Import, true);
                btn(r, font, "取消", TalkHit::NoImport, false);
            }
        });
    });
}

pub fn press(h: TalkHit, inv: &mut Inv, g: &mut Game, feet: [f32; 3], cursor: &mut CursorOptions, exit: &mut MessageWriter<AppExit>) {
    inv.dirty = true;
    match h {
        TalkHit::Card(k) => {
            if let Page::Talk(i) = inv.page {
                act(g, inv, i, k, feet);
            }
        }
        TalkHit::Bye => crate::ui::set_open(inv, cursor, false),
        TalkHit::Peace | TalkHit::Level(_) if g.net.guest() => inv.toast("難度由房主決定"),
        TalkHit::Peace => {
            g.story.peace = !g.story.peace;
            if g.story.peace {
                g.mobs.clear_mobs();
                inv.toast("和平模式:不會再有怪物");
            } else {
                inv.toast("和平模式關掉了");
            }
        }
        TalkHit::Strong => g.story.rounds.off = !g.story.rounds.off,
        TalkHit::Level(k) => {
            (g.story.level, g.story.peace) = (k, false);
            g.herd().trim(feet, LEVELS[k].max);
            inv.toast(format!("難度:{}", LEVELS[k].n));
        }
        TalkHit::Vol(d) => {
            g.sfx.vol = (g.sfx.vol_step() + d as i32).clamp(0, VOL_MAX) as f32 / VOL_MAX as f32;
            g.sfx.save_vol();
        }
        TalkHit::Sens(s) => g.view.set_sens(s),
        TalkHit::PadSens(s) => g.view.set_pad(s),
        TalkHit::PadNames(k) => g.view.set_pad_names(k),
        TalkHit::Size(s) => g.view.set_size(s),
        TalkHit::Fov(v) => g.view.set(v),
        TalkHit::Dist(d) => g.view.set_dist(d),
        TalkHit::Keys => inv.page = Page::Keys,
        TalkHit::Menu => inv.page = Page::Menu,
        TalkHit::Key(a) => {
            inv.key_wait = (inv.key_wait != Some(a)).then_some(a);
            inv.key_msg.clear();
        }
        TalkHit::KeysReset => bind::reset(inv),
        TalkHit::Tut => {
            g.tut.on = Some(0);
            crate::ui::set_open(inv, cursor, false);
        }
        TalkHit::Home => crate::savegame::home(inv, exit),
        TalkHit::Import => g.saves.import_go = g.saves.import.is_some(),
        TalkHit::NoImport => g.saves.import = None,
        TalkHit::Warp(p) => crate::shrine::go(p, inv, g, cursor),
        TalkHit::NameShrine(_) => {}
    }
}
