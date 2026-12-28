//! 新手引導和成就:引導每一步、成就的條件和檢查(從 main.rs 搬出來,內容沒改)

use crate::*;

/// 成就要看的:世界、職業、寵物現在的樣子
pub(crate) fn prog_ctx(g: &Game) -> prog::Ctx {
    prog::Ctx {
        quest_ch: g.quests.ch,
        crops: g.farm.discovered.count_ones(),
        crops_all: farm::CROPS.len() as u32,
        tamed_kinds: g.pets.tamed_n(),
        pets_all: pets::PETS.len() as u32,
        band: g.band.n() as u32,
        lodgers: g.story.homes.iter().filter(|l| l.k == lodge::LODGE).count() as u32,
        lv: if g.rpg.job.is_some() { g.rpg.lv.max(0) as u32 } else { 0 },
        lv_max: rpg::LV_MAX as u32,
        facs: g.rpg.fac.iter().filter(|f| f.is_some()).count() as u32,
        round: g.story.rounds.done.into_iter().max().unwrap_or(0) as u32,
        round_all: g.story.rounds.done.iter().filter(|&&d| d >= arena::ROUNDS).count() as u32,
    }
}

/// 新手引導的第 k 步(共六步)
fn tut_text(k: usize) -> String {
    match k {
        0 => format!("用 {} 移動", bind::walk_names()),
        1 => if pad::on() { "推右搖桿看四周" } else { "移動滑鼠看四周" }.into(),
        2 => "按住左鍵,挖掉一個方塊".into(),
        3 => "拿第 1 格的泥土,右鍵放到地上".into(),
        4 => format!("按 {} 打開背包", bind::Act::Bag.name()),
        _ => "拿鋤頭右鍵翻土,再拿種子右鍵種下".into(),
    }
}

/// 新手引導:第 k 步做到了
pub(crate) fn tut_mark(g: &mut Game, inv: &mut Inv, k: usize) {
    let Some(v) = g.tut.on else { return };
    if v >> k & 1 != 0 {
        return;
    }
    let v = v | 1 << k;
    if v == 63 {
        g.tut.on = None;
        inv.toast("新手引導完成!按 Esc 看操作和設定");
    } else {
        g.tut.on = Some(v);
        g.tut.ok = 1.4;
    }
}

/// 新手引導:走了幾步、轉了多少頭、打開背包了沒
pub(crate) fn tut_tick(g: &mut Game, inv: &mut Inv, feet: [f32; 3], yaw: f32, dt: f32) {
    if g.tut.on.is_none() {
        return;
    }
    g.tut.ok = (g.tut.ok - dt).max(0.0);
    if let Some((p, a)) = g.tut.last {
        let d = ((feet[0] - p[0]).powi(2) + (feet[2] - p[2]).powi(2)).sqrt();
        if d < 2.0 {
            g.tut.walk += d;
        }
        g.tut.turn += (yaw - a).abs().min(0.5);
    }
    g.tut.last = Some((feet, yaw));
    if g.tut.walk > 4.0 {
        tut_mark(g, inv, 0);
    }
    if g.tut.turn > 1.4 {
        tut_mark(g, inv, 1);
    }
    if inv.open && inv.chest.is_none() && inv.page == jobs::Page::Bag {
        tut_mark(g, inv, 4);
    }
}

pub(crate) fn tut_line(t: &Tut) -> Option<(String, String)> {
    let v = t.on?;
    let n = v.count_ones() as usize;
    if t.ok > 0.0 {
        return Some((format!("新手引導 ({n}/6)"), "✓ 做得好!".to_string()));
    }
    let k = (0..6).find(|k| v >> k & 1 == 0)?;
    Some((format!("新手引導 ({}/6)", n + 1), pad::say(&tut_text(k))))
}

/// 成就和任務:把這一格發生的事算進去;每 2 秒看地區、地城寶箱房、穿的裝備,看有沒有新成就
pub(crate) fn prog_tick(g: &mut Game, inv: &mut Inv, feet: [f32; 3], dt: f32) {
    let notes = std::mem::take(&mut inv.notes);
    if inv.creative {
        return;
    }
    for e in notes {
        g.prog.note(e);
        for t in g.quests.note(e, 1) {
            inv.toast(t);
        }
    }
    g.story.prog_t -= dt;
    if g.story.prog_t > 0.0 {
        return;
    }
    g.story.prog_t = 2.0;
    let (x, z) = (feet[0].floor() as i32, feet[2].floor() as i32);
    let reg = g.terrain.0.region_at_world(x, z) as usize;
    if g.prog.reg >> reg & 1 == 0 {
        g.prog.note(prog::Ev::Reg(reg));
    }
    // 走到無名神社(主線第七章的第一步)
    if g.quests.list.iter().any(|q| q.step == 0 && q.id == format!("m{}", arena::SKY)) && g.story.arenas.iter().any(|a| a.r == arena::SKY) && g.terrain.0.nameless().near(feet, 24.0) {
        inv.notes.push(prog::Ev::Sky);
        inv.toast_for("風到這裡就停了", 4.0);
    }
    // 走到神社後面黑色的鳥居(第八章的第一步)
    if g.quests.list.iter().any(|q| q.step == 0 && q.id == format!("m{}", faceless::WALK)) && g.story.arenas.iter().any(|a| a.r == arena::SKY) {
        let p = g.terrain.0.nameless().gate();
        if (p[0] - feet[0]).hypot(p[2] - feet[2]) < 6.0 && (p[1] - feet[1]).abs() < 6.0 {
            inv.notes.push(prog::Ev::Sky);
            inv.toast_for("鳥居開著,裡面沒有風", 6.0);
            inv.toast_for("一排腳印從這裡走出去,往櫻花村的方向", 6.0);
        }
    }
    if let Some(k) = dungeon::in_treasure(&g.story.dungeons, feet) {
        let r = g.story.dungeons[k].r;
        if g.prog.dun >> r & 1 == 0 {
            g.prog.note(prog::Ev::Dun(r));
            inv.toast(format!("走到{}地城的寶箱房了!", terrain::REGION_NAMES[r]));
        }
    }
    for s in &g.worn.s {
        if gear::of(s.id).is_some() {
            g.prog.gr = g.prog.gr.max(gear::rarity(s.g) as i32);
        }
    }
    let ctx = prog_ctx(g);
    let day = g.clock.day;
    for k in g.prog.check(&ctx, day) {
        inv.toast(format!("成就達成:{}", prog::ACH[k].n));
        g.fx.puff(&mobs::Puff::new([feet[0], feet[1] + 1.6, feet[2]], 0xffd24a, 18, 0.9, 2.4));
    }
}
