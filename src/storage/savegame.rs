//! 存檔:世界和玩家怎麼寫進 saves/、讀回來,自動存、關遊戲時存,拖進網頁版存檔(從 main.rs 搬出來,內容沒改)

use crate::*;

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

/// 現在的資料夾底下的 saves/main(裝起來的版本,開遊戲時先由 use_data_dir 換過資料夾)
pub(crate) fn save_dir() -> PathBuf {
    PathBuf::from("saves").join("main")
}

/// 裝成 MSIX 的版本,存檔放「Saved Games\VOXEL」:程式的資料夾不能寫;AppData 會被 Windows 導到套件自己的資料夾,
/// 解除安裝就跟著刪掉。執行檔旁邊有 AppxManifest.xml 就是裝起來的;平常 `cargo run` 是 None,照舊放現在的資料夾
pub(crate) fn data_dir(exe: &std::path::Path, home: Option<PathBuf>) -> Option<PathBuf> {
    if !exe.with_file_name("AppxManifest.xml").is_file() {
        return None;
    }
    Some(home?.join("Saved Games").join("VOXEL"))
}

/// 開遊戲第一件事:裝起來的版本換到放存檔的資料夾,其他地方寫的 saves/ 都不用改
pub(crate) fn use_data_dir() -> Result<(), String> {
    let Some(dir) = std::env::current_exe().ok().and_then(|exe| data_dir(&exe, std::env::home_dir())) else { return Ok(()) };
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::env::set_current_dir(&dir))
        .map_err(|e| format!("存檔的資料夾打不開,這次玩的不會存下來:{e}"))
}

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

/// 世界第一次開:在出生點蓋起始村子(只有新世界)、放村民。地城和 Boss 場地走近了才蓋(sites.rs);
/// 以前開的世界原本在出生點附近的地城和場地照舊留著(記在 dungeons.txt、arenas.txt)
pub(crate) fn make_world(dir: &std::path::Path, tg: &terrain::Gen, fresh: bool) -> (Vec<dungeon::Dun>, Vec<village::Spot>, Vec<arena::Arena>) {
    let dun = save::load_text(dir, "dungeons.txt").map(|t| dungeon::from_text(&t));
    let npcs = save::load_text(dir, "npcs.txt").map(|t| village::spots_from(&t)).filter(|l| !l.is_empty());
    let ars = save::load_text(dir, "arenas.txt").map(|t| arena::from_text(&t));
    if let (Some(d), Some(n), Some(a)) = (&dun, &npcs, &ars) {
        return (d.clone(), n.clone(), a.clone());
    }
    let t0 = std::time::Instant::now();
    let mut w = World::default();
    let r = build::VILLAGE_R / CW + 1;
    for cz in -r - 1..=r {
        for cx in -r - 1..=r {
            let c = save::load_chunk(dir, (cx, cz)).unwrap_or_else(|| tg.generate((cx, cz)));
            w.chunks.insert((cx, cz), c);
        }
    }
    let n = if fresh && dun.is_none() { build::village(&mut w) } else { 0 };
    let list = dun.unwrap_or_default();
    let spots = npcs.unwrap_or_else(|| village::place(&w));
    if let Err(e) = save::save_text(dir, "npcs.txt", &village::spots_text(&spots)) {
        error!("村民存檔失敗: {e}");
    }
    let ars = ars.unwrap_or_default();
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
    info!("第一次開這個世界:村子 {n} 棟、地城 {} 座、Boss 場地 {} 座,存了 {saved} 個區塊,{:.0} ms", list.len(), ars.len(), t0.elapsed().as_secs_f32() * 1000.0);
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
