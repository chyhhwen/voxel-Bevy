//! 存檔:世界和玩家怎麼寫進 saves/、讀回來,自動存、關遊戲時存,拖進網頁版存檔(從 main.rs 搬出來,內容沒改)

use super::*;

/// 存檔的 weather.txt:五個地區的天氣、五個「還剩幾小時」
pub(crate) fn weather_to_text(c: &Clock) -> String {
    let k: Vec<String> = c.wx.iter().map(|k| k.to_string()).collect();
    let l: Vec<String> = c.wx_left.iter().map(|l| format!("{l:.2}")).collect();
    format!("{} {}", k.join(" "), l.join(" "))
}

pub(crate) fn weather_from_text(t: &str) -> Option<([u8; 5], [f32; 5])> {
    let v: Vec<f32> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() != 10 {
        return None;
    }
    let mut wx = [0u8; 5];
    let mut left = [0f32; 5];
    for i in 0..5 {
        wx[i] = (v[i].max(0.0) as u8).min(weather::KINDS as u8 - 1);
        left[i] = v[i + 5].clamp(0.0, 24.0);
    }
    Some((wx, left))
}

pub(crate) fn save_dir() -> PathBuf {
    PathBuf::from("saves").join("main")
}

/// 天色的亮度(地上的東西、怪物用)
/// 第一次開這個世界:新世界在出生點周圍蓋村子;每個世界(舊的也是)蓋一次地城。
/// 在一個暫用的世界裡蓋好,改到的區塊直接存檔,之後照平常載入
/// world.txt:打倒過的 Boss、蓋過的藍圖、和平模式
pub(crate) fn world_text(g: &Game) -> String {
    format!("w7\n{}\n{}\n{}\n", g.story.boss_beaten, g.story.built.map(|b| b.to_string()).join(" "), g.story.peace as u8)
}

pub(crate) fn world_from_text(t: &str) -> (u8, [u16; 5], bool) {
    let mut l = t.lines();
    if l.next() != Some("w7") {
        return (0, [0; 5], false);
    }
    let bb = l.next().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0) & 31;
    let mut built = [0u16; 5];
    for (k, v) in l.next().unwrap_or("").split_whitespace().take(5).enumerate() {
        built[k] = v.parse().unwrap_or(0);
    }
    (bb, built, l.next().is_some_and(|v| v.trim() == "1"))
}

/// 這個世界的地區怎麼排(layout.txt):新世界一塊一塊;之前就有的世界照舊(四個方向),走過的地方才不會變
pub(crate) fn world_layout(dir: &std::path::Path, fresh: bool) -> terrain::Layout {
    if let Some(l) = save::load_text(dir, "layout.txt").and_then(|t| terrain::Layout::from_name(&t)) {
        return l;
    }
    let old = !fresh || save::load_text(dir, "dungeons.txt").is_some();
    let l = if old { terrain::Layout::Wedge } else { terrain::Layout::Patch };
    if let Err(e) = save::save_text(dir, "layout.txt", l.name()) {
        error!("地區排法存檔失敗: {e}");
    }
    l
}

/// 世界第一次開:蓋村子(只有新世界)、挖地城、蓋 Boss 場地、放村民。舊存檔第一次開也補上地城、場地和村民。
/// 新排法的世界只在出生點蓋起始村子;地城和場地走近了才蓋(sites.rs)
pub(crate) fn make_world(dir: &std::path::Path, tg: &terrain::Gen, fresh: bool) -> (Vec<dungeon::Dun>, Vec<village::Spot>, Vec<arena::Arena>) {
    let dun = save::load_text(dir, "dungeons.txt").map(|t| dungeon::from_text(&t));
    let npcs = save::load_text(dir, "npcs.txt").map(|t| village::spots_from(&t)).filter(|l| !l.is_empty());
    let ars = save::load_text(dir, "arenas.txt").map(|t| arena::from_text(&t));
    if let (Some(d), Some(n), Some(a)) = (&dun, &npcs, &ars) {
        return (d.clone(), n.clone(), a.clone());
    }
    let t0 = std::time::Instant::now();
    let mut w = World::default();
    let patch = tg.layout() == terrain::Layout::Patch;
    let r = if patch { build::VILLAGE_R / CW + 1 } else { dungeon::HALF / CW };
    for cz in -r - 1..=r {
        for cx in -r - 1..=r {
            let c = save::load_chunk(dir, (cx, cz)).unwrap_or_else(|| tg.generate((cx, cz)));
            w.chunks.insert((cx, cz), c);
        }
    }
    let n = if fresh && dun.is_none() { build::village(&mut w) } else { 0 };
    let list = match dun {
        Some(d) => d,
        None if patch => Vec::new(),
        None => dungeon::build(&mut w, tg, SEED),
    };
    let spots = npcs.unwrap_or_else(|| village::place(&w));
    if let Err(e) = save::save_text(dir, "npcs.txt", &village::spots_text(&spots)) {
        error!("村民存檔失敗: {e}");
    }
    let ars = ars.unwrap_or_else(|| {
        if patch {
            return Vec::new();
        }
        let avoid: Vec<(i32, i32)> = list.iter().map(|d| (d.e[0], d.e[2])).chain(spots.iter().map(|s| (s.x.floor() as i32, s.z.floor() as i32))).collect();
        arena::build(&mut w, tg, SEED, &avoid)
    });
    let mut saved = 0;
    for (cp, c) in &w.chunks {
        if c.dirty {
            match save::save_chunk(dir, *cp, c) {
                Ok(()) => saved += 1,
                Err(e) => error!("存檔失敗 {cp:?}: {e}"),
            }
        }
    }
    if let Err(e) = save::save_text(dir, "dungeons.txt", &dungeon::to_text(&list)) {
        error!("地城存檔失敗: {e}");
    }
    if let Err(e) = save::save_text(dir, "arenas.txt", &arena::to_text(&ars)) {
        error!("Boss 場地存檔失敗: {e}");
    }
    info!("新世界:村子 {n} 棟、地城 {} 座、Boss 場地 {} 座,存了 {saved} 個區塊,{:.0} ms", list.len(), ars.len(), t0.elapsed().as_secs_f32() * 1000.0);
    for d in &list {
        info!("地城 {} 入口 {:?} 寶箱 {:?}", terrain::REGION_NAMES[d.r], d.e, d.t);
    }
    for a in &ars {
        info!("Boss 場地 {} 祭壇 {:?}", terrain::REGION_NAMES[a.r], a.a);
    }
    info!("村民 {} 個:{:?}", spots.len(), spots.iter().map(|s| (s.x, s.y, s.z)).collect::<Vec<_>>());
    (list, spots, ars)
}

pub(crate) fn save_all(g: &mut Game, me: &Me, inv: &Inv) {
    if g.saves.frozen {
        return;
    }
    if g.net.guest() {
        save_pockets(g, inv);
        return;
    }
    let dir = g.saves.dir.clone();
    let mut n = 0;
    for (cp, chunk) in g.world.chunks.iter_mut() {
        if chunk.dirty {
            match save::save_chunk(&dir, *cp, chunk) {
                Ok(()) => {
                    chunk.dirty = false;
                    n += 1;
                }
                Err(e) => error!("存檔失敗 {cp:?}: {e}"),
            }
        }
    }
    if me.ready {
        let p = me.body.pos;
        let v = [p[0], p[1], p[2], me.yaw, me.pitch, inv.sel as f32, g.clock.day as f32, g.clock.tod, g.clock.weather as f32, g.health.hp.max(1) as f32];
        if let Err(e) = save::save_player(&dir, v) {
            error!("玩家存檔失敗: {e}");
        }
        if g.rpg.job.is_some()
            && let Err(e) = save::save_rpg(&dir, &g.rpg.to_text())
        {
            error!("職業存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "weather.txt", &weather_to_text(&g.clock)) {
            error!("天氣存檔失敗: {e}");
        }
        if let Err(e) = save::save_farm(&dir, &g.farm.to_text()) {
            error!("農場存檔失敗: {e}");
        }
        if let Err(e) = save::save_pets(&dir, &g.pets.pen().to_text()) {
            error!("寵物存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "eq.txt", &g.worn.to_text()) {
            error!("裝備存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "coins.txt", &g.wallet.coins.to_string()) {
            error!("金幣存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "creative.txt", &creative::to_text(inv.creative, &inv.cinv)) {
            error!("創造模式存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "world.txt", &world_text(g)) {
            error!("世界進度存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "quests.txt", &g.quests.to_text()) {
            error!("任務存檔失敗: {e}");
        }
        let top = dir.parent().unwrap_or(&dir);
        if let Err(e) = save::save_text(top, "achievements.txt", &g.prog.to_text()) {
            error!("成就存檔失敗: {e}");
        }
        let tut = g.tut.on.map_or("done".to_string(), |v| v.to_string());
        if let Err(e) = save::save_text(top, "tut.txt", &tut) {
            error!("新手引導存檔失敗: {e}");
        }
        if let Err(e) = save::save_bag(&dir, &inv.bag) {
            error!("背包存檔失敗: {e}");
        }
        let list: Vec<(Slot, [f32; 3])> = g.drops.all(&g.drop_q).map(|d| (d.s, d.p)).collect();
        if let Err(e) = save::save_drops(&dir, &list) {
            error!("地上的東西存檔失敗: {e}");
        }
    }
    if n > 0 {
        info!("存了 {n} 個區塊");
    }
}

/// 在朋友的世界:只存跟著自己的東西(背包、錢、職業、裝備、創造模式、成就),自己的世界不動
pub(crate) fn save_pockets(g: &Game, inv: &Inv) {
    let dir = g.saves.dir.clone();
    let mut bad = Vec::new();
    if g.rpg.job.is_some() && save::save_rpg(&dir, &g.rpg.to_text()).is_err() {
        bad.push("職業");
    }
    if save::save_text(&dir, "eq.txt", &g.worn.to_text()).is_err() {
        bad.push("裝備");
    }
    if save::save_text(&dir, "coins.txt", &g.wallet.coins.to_string()).is_err() {
        bad.push("金幣");
    }
    if save::save_text(&dir, "creative.txt", &creative::to_text(inv.creative, &inv.cinv)).is_err() {
        bad.push("創造模式");
    }
    if save::save_bag(&dir, &inv.bag).is_err() {
        bad.push("背包");
    }
    let top = dir.parent().unwrap_or(&dir);
    if save::save_text(top, "achievements.txt", &g.prog.to_text()).is_err() {
        bad.push("成就");
    }
    if !bad.is_empty() {
        error!("存檔失敗:{}", bad.join("、"));
    }
}

/// 離開朋友的世界(或房主不見了):存好口袋,重開遊戲回到自己的世界
pub(crate) fn net_leave(g: &mut Game, inv: &Inv, why: &str, exit: &mut MessageWriter<AppExit>) {
    info!("連線:離開了({why}),重開回自己的世界");
    save_pockets(g, inv);
    g.saves.frozen = true;
    let again = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).env("VOXEL_NET_MSG", why).env_remove("VOXEL_DROP").env_remove("VOXEL_NET_TEST").spawn());
    if let Err(e) = again {
        error!("回到自己的世界要重開遊戲,但重開失敗,請自己再開一次: {e}");
    }
    exit.write(AppExit::Success);
}

pub(crate) fn autosave(time: Res<Time>, mut timer: ResMut<AutoSave>, mut g: Game, me: Single<&Me>, mut inv: ResMut<Inv>, mut exit: MessageWriter<AppExit>) {
    if g.saves.import_go {
        g.saves.import_go = false;
        import_now(&mut g, &me, &mut inv, &mut exit);
        return;
    }
    if timer.0.tick(time.delta()).just_finished() || g.saves.save_now {
        g.saves.save_now = false;
        save_all(&mut g, &me, &inv);
    }
}

/// 換成拖進來的網頁版世界:先把現在的存好,整個資料夾改名留著,寫進轉好的,再重開遊戲
pub(crate) fn import_now(g: &mut Game, me: &Me, inv: &mut Inv, exit: &mut MessageWriter<AppExit>) {
    let Some(im) = g.saves.import.take() else { return };
    save_all(g, me, inv);
    let dir = g.saves.dir.clone();
    match websave::install(&im, &dir) {
        Ok(old) => {
            // 之後這個行程再寫什麼都寫進留著的舊世界,不碰新的
            g.saves.frozen = true;
            if let Some(b) = &old {
                g.saves.dir = b.clone();
            }
            let name = old.as_ref().and_then(|b| b.file_name()).map(|n| n.to_os_string()).unwrap_or_default();
            let again = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).env("VOXEL_IMPORTED", &name).env_remove("VOXEL_DROP").spawn());
            if let Err(e) = again {
                error!("換好了,但重開遊戲失敗,請自己再開一次: {e}");
            }
            exit.write(AppExit::Success);
        }
        Err(e) => inv.toast(format!("換世界失敗,還在原本的世界:{e}")),
    }
}

/// 把網頁版匯出的存檔拖進視窗:讀得懂就打開設定頁問要不要換
pub(crate) fn drop_file(mut drops: MessageReader<bevy::window::FileDragAndDrop>, mut saves: ResMut<crate::Saves>, mut inv: ResMut<Inv>, mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>, mut demo: Local<bool>, time: Res<Time>) {
    let mut paths: Vec<PathBuf> = drops
        .read()
        .filter_map(|d| match d {
            bevy::window::FileDragAndDrop::DroppedFile { path_buf, .. } => Some(path_buf.clone()),
            _ => None,
        })
        .collect();
    // 測試用:VOXEL_DROP=<檔名> 當作開場 3 秒時拖了這個檔進來
    if !*demo && time.elapsed_secs() > 3.0 {
        *demo = true;
        if let Some(p) = std::env::var_os("VOXEL_DROP") {
            paths.push(PathBuf::from(p));
        }
    }
    let Some(path) = paths.pop() else { return };
    if saves.frozen || saves.import_go {
        return;
    }
    match websave::read_file(&path) {
        Ok(im) => {
            saves.import = Some(Box::new(im));
            ui::set_open(&mut inv, &mut cursor, true);
            inv.page = jobs::Page::Menu;
        }
        Err(e) => inv.toast(e),
    }
}

pub(crate) fn save_on_exit(mut exit: MessageReader<AppExit>, mut g: Game, me: Query<&Me>, inv: Option<Res<Inv>>) {
    if exit.read().next().is_some()
        && let Ok(p) = me.single()
        && let Some(inv) = inv
    {
        save_all(&mut g, p, &inv);
    }
}
