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

/// 同一份存檔同時只能有一個遊戲在跑,不然兩邊互相蓋掉。鎖住 saves/lock,遊戲結束(當掉也算)時系統自己放開。
/// 已經有一個在跑:等 wait 這麼久還沒關就回 Err。這裡不能鎖的話(資料夾不能寫)照樣讓人玩
pub(crate) fn lock_saves(top: &std::path::Path, wait: std::time::Duration) -> Result<Option<std::fs::File>, ()> {
    let _ = std::fs::create_dir_all(top);
    let Ok(f) = std::fs::File::options().create(true).truncate(false).write(true).open(top.join("lock")) else { return Ok(None) };
    let t = std::time::Instant::now();
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(Some(f)),
            Err(std::fs::TryLockError::Error(_)) => return Ok(None),
            Err(std::fs::TryLockError::WouldBlock) if t.elapsed() >= wait => return Err(()),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
}

/// 每天第一次開遊戲留一份備份:這個世界的放在它自己的資料夾裡(換世界時跟著走),成就、設定的放在 saves/backup。
/// 日期照台北時間。做不成就算了,不要擋著不讓人玩
pub(crate) fn daily_backup(top: &std::path::Path) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let day = &crate::crash::date(now + 8 * 3600)[..10];
    for dir in [top.to_path_buf(), top.join("main")] {
        if let Err(e) = save::backup(&dir, day) {
            eprintln!("備份失敗 {}: {e}", dir.display()); // 這時候紀錄(log)還沒開始
        }
    }
}

/// 有檔壞掉時跟玩家說的話,補回來的、救不回來的各一句(files:檔名、用哪天的備份補回來)
pub(crate) fn bad_msg(files: &[(String, Option<String>)]) -> Vec<String> {
    let list = |fixed: bool| {
        let (land, other): (Vec<&str>, Vec<&str>) = files.iter().filter(|f| f.1.is_some() == fixed).map(|f| f.0.as_str()).partition(|f| f.starts_with("c_"));
        let land = (!land.is_empty()).then(|| format!("{} 塊地", land.len()));
        land.into_iter().chain(other.into_iter().map(String::from)).collect::<Vec<_>>().join("、")
    };
    let day = files.iter().filter_map(|f| f.1.as_ref()).min();
    let fixed = day.map(|d| format!("存檔壞了一部分,用 {d} 的備份補回來了:{}", list(true)));
    let lost = list(false);
    let lost = (!lost.is_empty()).then(|| format!("存檔壞了一部分,沒有備份,變回原本的樣子:{lost}"));
    fixed.into_iter().chain(lost).collect()
}

/// 存檔出狀況就告訴玩家:有檔壞了、存不進去(一直存不進去就每 30 秒再說一次)、又存得進去了
pub(crate) fn warn_saves(time: Res<Time<Real>>, mut inv: ResMut<Inv>, mut again: Local<Option<f32>>, mut bad: Local<(Vec<(String, Option<String>)>, f32)>) {
    // 區塊一塊一塊讀進來:等 2 秒沒有新的再一起說
    let more = save::take_bad();
    if !more.is_empty() {
        bad.0.extend(more);
        bad.1 = time.elapsed_secs() + 2.0;
    } else if !bad.0.is_empty() && time.elapsed_secs() >= bad.1 {
        for s in bad_msg(&std::mem::take(&mut bad.0)) {
            inv.toast_for(s, 12.0);
        }
    }
    match (save::trouble(), *again) {
        (Some(why), t) if t.is_none_or(|t| time.elapsed_secs() >= t) => {
            inv.toast_for(format!("存不進去:{why}。修好之前,關掉遊戲就會少掉後來玩的"), 8.0);
            *again = Some(time.elapsed_secs() + 30.0);
        }
        (None, Some(_)) => {
            inv.toast("好了,又存得進去了");
            *again = None;
        }
        _ => {}
    }
}

/// 這個世界是哪一張地圖。新世界抽一張,馬上記在 seed.txt;資料夾裡有東西卻沒有這個檔,就是 1.4.0 以前開的
/// (或網頁版搬來的),地圖照舊。拍照、示範、連線測試要每次都一樣,也用原本那張;VOXEL_SEED=編號:新世界指定一張
pub(crate) fn world_seed(dir: &std::path::Path) -> u32 {
    let ask = std::env::var("VOXEL_SEED").ok().and_then(|v| v.trim().parse().ok());
    let same = ["VOXEL_SHOT", "VOXEL_DEMO", "VOXEL_NET_TEST"].iter().any(|k| std::env::var_os(k).is_some());
    seed_of(dir, ask.or(same.then_some(SEED)))
}

pub(crate) fn seed_of(dir: &std::path::Path, ask: Option<u32>) -> u32 {
    // 編號壞了整張地圖就換掉了,所以存兩份:一份壞了用另一份,順便補好
    let files = ["seed.txt", "seed-copy.txt"];
    let had = files.map(|f| std::fs::read_to_string(dir.join(f)).ok().and_then(|t| t.trim().parse::<u32>().ok()));
    if let Some(s) = had[0].or(had[1]) {
        for (f, _) in files.iter().zip(had).filter(|(_, h)| *h != Some(s)) {
            let _ = save::save_text(dir, f, &format!("{s}\n"));
        }
        return s;
    }
    if std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some()) {
        if dir.join(files[0]).exists() {
            // 兩份都壞了:備份裡還有
            let old = save::from_backup(&dir.join(files[0]), true, |b| std::str::from_utf8(b).ok()?.trim().parse::<u32>().ok());
            if let Some((s, _)) = old {
                return s;
            }
            save::note_bad(&dir.join(files[0]), None);
        }
        return SEED;
    }
    let s = ask.unwrap_or_else(|| {
        use std::hash::{BuildHasher, Hasher};
        let t0 = std::time::Instant::now();
        let s = sites::pick(std::hash::RandomState::new().build_hasher().finish() as u32);
        info!("新世界:抽到地圖 {s},{:.0} ms", t0.elapsed().as_secs_f32() * 1000.0);
        s
    });
    // 記不下來就用原本那張:下次開會當成以前的世界,地圖才接得上
    match save::save_text(dir, files[0], &format!("{s}\n")) {
        Ok(()) => {
            let _ = save::save_text(dir, files[1], &format!("{s}\n"));
            s
        }
        Err(e) => {
            error!("地圖編號存檔失敗: {e}");
            SEED
        }
    }
}

/// world.txt:打倒過的 Boss、蓋過的藍圖、和平模式、難度、強化 Boss
pub(crate) fn world_text(g: &Game) -> String {
    format!("w7\n{}\n{}\n{}\n{}\n{}\n", g.story.boss_beaten, g.story.built.map(|b| b.to_string()).join(" "), g.story.peace as u8, g.story.level, g.story.rounds.to_text())
}

pub(crate) fn world_from_text(t: &str) -> (u8, [u16; 5], bool, usize, arena::Rounds) {
    let mut l = t.lines();
    if l.next() != Some("w7") {
        return (0, [0; 5], false, mobs::LEVEL0, arena::Rounds::default());
    }
    let bb = l.next().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0) & 127;
    let mut built = [0u16; 5];
    for (k, v) in l.next().unwrap_or("").split_whitespace().take(5).enumerate() {
        built[k] = v.parse().unwrap_or(0);
    }
    let peace = l.next().is_some_and(|v| v.trim() == "1");
    // 以前的存檔沒有這一行:普通
    let level = l.next().and_then(|v| v.trim().parse().ok()).filter(|&k| k < mobs::LEVELS.len()).unwrap_or(mobs::LEVEL0);
    let rounds = arena::Rounds { open: bb >> arena::YOMI & 1 != 0, ..arena::Rounds::from_text(l.next().unwrap_or("")) };
    (bb, built, peace, level, rounds)
}

/// 世界第一次開:在出生點蓋起始村子(只有新世界)、放村民(以前的世界少了誰就補誰)。地城和 Boss 場地走近了才蓋(sites.rs);
/// 以前開的世界原本在出生點附近的地城和場地照舊留著(記在 dungeons.txt、arenas.txt)
pub(crate) fn make_world(dir: &std::path::Path, tg: &terrain::Gen, fresh: bool) -> (Vec<dungeon::Dun>, Vec<village::Spot>, Vec<arena::Arena>) {
    let dun = save::load_text(dir, "dungeons.txt").map(|t| dungeon::from_text(&t));
    let npcs = save::load_text(dir, "npcs.txt").map(|t| village::spots_from(&t)).unwrap_or_default();
    let ars = save::load_text(dir, "arenas.txt").map(|t| arena::from_text(&t));
    if let (Some(d), Some(a)) = (&dun, &ars)
        && npcs.len() == village::NPCS.len()
    {
        return (d.clone(), npcs, a.clone());
    }
    let t0 = std::time::Instant::now();
    let mut w = World::default();
    let r = build::VILLAGE_R / CW + 1;
    for cz in -r - 1..=r {
        for cx in -r - 1..=r {
            let c = save::load(dir, tg, (cx, cz));
            w.chunks.insert((cx, cz), c);
        }
    }
    let mut lots = Vec::new();
    if fresh && dun.is_none() {
        let sq;
        (sq, lots) = sites::raise_village(&mut w, tg, 0, 0, 0);
        for (f, t) in [("homes.txt", build::lots_text(&lots)), ("squares.txt", square::to_text(&[sq]))] {
            if let Err(e) = save::save_text(dir, f, &t) {
                error!("{f} 存檔失敗: {e}");
            }
        }
    }
    let list = dun.unwrap_or_default();
    let spots = village::place(&w, npcs);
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
    info!("第一次開這個世界:村子 {} 棟、地城 {} 座、Boss 場地 {} 座,存了 {saved} 個區塊,{:.0} ms", lots.len(), list.len(), ars.len(), t0.elapsed().as_secs_f32() * 1000.0);
    for d in &list {
        info!("地城 {} 入口 {:?} 寶箱 {:?}", terrain::REGION_NAMES[d.r], d.e, d.t);
    }
    for a in &ars {
        info!("Boss 場地 {} 祭壇 {:?}", arena::place(a.r), a.a);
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
            save::chunk_later(&dir, *cp, chunk.clone());
            chunk.dirty = false;
            n += 1;
        }
    }
    if me.ready {
        let p = me.body.pos;
        let v = [p[0], p[1], p[2], me.yaw, me.pitch, inv.sel as f32, g.clock.day as f32, g.clock.tod, g.clock.weather as f32, g.health.hp.max(1) as f32];
        save::text_later(&dir, "player.txt", save::player_text(v));
        save::text_later(&dir, "weather.txt", weather_to_text(&g.clock));
        save::text_later(&dir, "farm.txt", g.farm.to_text());
        save::text_later(&dir, "pets.txt", g.pets.pen().to_text());
        save::text_later(&dir, "world.txt", world_text(g));
        save::text_later(&dir, "quests.txt", g.quests.to_text());
        if let Some(t) = g.net.guest_quests_text() {
            save::text_later(&dir, "guest_quests.txt", t);
        }
        let tut = g.tut.on.map_or("done".to_string(), |v| v.to_string());
        save::text_later(dir.parent().unwrap_or(&dir), "tut.txt", tut);
        save_pockets(g, inv);
        let list: Vec<(Slot, [f32; 3])> = g.drops.all(&g.drop_q).map(|d| (d.s, d.p)).collect();
        save::text_later(&dir, "drops.txt", save::drops_text(&list));
    }
    if n > 0 {
        info!("存了 {n} 個區塊");
    }
}

/// 跟著自己的東西:背包、錢、職業、裝備、創造模式、成就、大地圖(朋友的世界另外一份)。在朋友的世界只存這些,自己的世界不動
pub(crate) fn save_pockets(g: &mut Game, inv: &Inv) {
    g.atlas.save(&g.saves.dir);
    let dir = &g.saves.dir;
    if g.rpg.job.is_some() {
        save::text_later(dir, "rpg.txt", g.rpg.to_text());
    }
    save::text_later(dir, "eq.txt", g.worn.to_text());
    save::text_later(dir, "coins.txt", g.wallet.coins.to_string());
    save::text_later(dir, "band.txt", g.band.to_text());
    save::text_later(dir, "creative.txt", creative::to_text(inv.creative, &inv.cinv, inv.cleft));
    save::text_later(dir, "bag.txt", save::bag_text(&inv.bag));
    save::text_later(dir.parent().unwrap_or(dir), "achievements.txt", g.prog.to_text());
}

/// 離開朋友的世界(或房主不見了):存好口袋,重開遊戲回到自己的世界
pub(crate) fn net_leave(g: &mut Game, inv: &Inv, why: &str, exit: &mut MessageWriter<AppExit>) {
    info!("連線:離開了({why}),重開回自己的世界");
    save_pockets(g, inv);
    save::flush(); // 重開的那個要讀得到
    g.saves.frozen = true;
    let again = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).env("VOXEL_NET_MSG", why).env_remove("VOXEL_DROP").env_remove("VOXEL_NET_TEST").spawn());
    if let Err(e) = again {
        error!("回到自己的世界要重開遊戲,但重開失敗,請自己再開一次: {e}");
    }
    exit.write(AppExit::Success);
}

/// 回到主畫面:重開遊戲,從主畫面開始。存檔和跟朋友說再見跟平常關遊戲一樣(save_on_exit),新開的那個等這邊收拾完
pub(crate) fn home(inv: &mut Inv, exit: &mut MessageWriter<AppExit>) {
    let mut c = std::process::Command::new(std::env::current_exe().unwrap_or_default());
    for k in ["VOXEL_NET_MSG", "VOXEL_IMPORTED", "VOXEL_DROP", "VOXEL_NET_TEST", "VOXEL_NEW"] {
        c.env_remove(k);
    }
    match c.env("VOXEL_HOME", "1").spawn() {
        Ok(_) => _ = exit.write(AppExit::Success),
        Err(e) => inv.toast(format!("回不了主畫面:{e}")),
    }
}

/// 用做好的世界 tmp 換掉 dir,原本的改名留著。回傳留在哪
pub(crate) fn swap_in(tmp: &std::path::Path, dir: &std::path::Path) -> std::io::Result<Option<PathBuf>> {
    let old = put_away(dir)?;
    if let Err(e) = std::fs::rename(tmp, dir) {
        // 換不過去就把原本的搬回來,不要留一個沒有 main 的 saves
        if let Some(b) = &old {
            let _ = std::fs::rename(b, dir);
        }
        return Err(e);
    }
    Ok(old)
}

/// 把世界的資料夾改名留著,回傳新的名字(本來就沒有:None)。背景可能正在讀裡面的檔案,Windows 這時不給改,所以多試幾次
pub(crate) fn put_away(dir: &std::path::Path) -> std::io::Result<Option<PathBuf>> {
    if !dir.exists() {
        return Ok(None);
    }
    let old = websave::free_backup(dir.parent().unwrap_or(dir));
    let mut res = std::fs::rename(dir, &old);
    for _ in 0..40 {
        if res.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        res = std::fs::rename(dir, &old);
    }
    res.map(|()| Some(old))
}

/// 留著的一個世界(主畫面「其他世界」的一行)
pub struct Kept {
    pub dir: PathBuf,
    /// 最後一次存檔(1970 年起的秒數)
    pub at: u64,
    pub day: u32,
    /// 等級和職業(還沒選職業就沒有)
    pub job: Option<(u32, usize)>,
    /// 打倒過幾隻 Boss
    pub boss: u32,
    /// 重蓋村子之前留下的那份
    pub before: bool,
}

/// saves 裡留著的世界(main-old-1、-2…),最近玩的在前面。只讀不寫:壞掉的檔等真的換過去才修
pub fn kept(top: &std::path::Path) -> Vec<Kept> {
    let read = |d: &std::path::Path, f: &str| std::fs::read_to_string(d.join(f)).unwrap_or_default();
    let mut out: Vec<Kept> = std::fs::read_dir(top)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|d| d.is_dir() && d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("main-old-")))
        .map(|dir| {
            let secs = |f: &str| dir.join(f).metadata().and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs());
            let rpg = read(&dir, "rpg.txt");
            let word = |k: &str| rpg.lines().find_map(|l| l.strip_prefix(k)).map(str::trim);
            Kept {
                at: secs("player.txt").or_else(|| secs("seed.txt")).unwrap_or(0),
                day: read(&dir, "player.txt").split_whitespace().nth(6).and_then(|v| v.parse::<f32>().ok()).map_or(1, |d| d.max(1.0) as u32),
                job: word("job ").and_then(|k| crate::rpg::JOBS.iter().position(|j| j.key == k)).zip(word("lv ").and_then(|v| v.parse().ok())).map(|(j, lv)| (lv, j)),
                boss: world_from_text(&read(&dir, "world.txt")).0.count_ones(),
                before: dir.join("npcs.txt").exists() && !dir.join("squares.txt").exists(),
                dir,
            }
        })
        .collect();
    out.sort_by_key(|k| std::cmp::Reverse((k.at, k.dir.clone())));
    out
}

/// 主畫面按了「開新世界」或選了別的世界:現在的世界整個資料夾改名留著,重開遊戲。選了別的就把那個換進來,
/// 沒有存檔就會抽一張新地圖。成就、魚圖鑑、設定放在上一層,不會動到
pub(crate) fn swap_world(mut saves: ResMut<Saves>, mut chunks: ResMut<Chunks>, mut sites: ResMut<sites::Sites>, mut exit: MessageWriter<AppExit>, mut inv: ResMut<Inv>) {
    saves.new_world = false;
    let to = saves.other.take();
    // 背景別再讀、再蓋,等排著的都寫完
    saves.frozen = true;
    chunks.loads.clear();
    sites.job = None;
    save::flush();
    let res = to.as_ref().map_or_else(|| put_away(&saves.dir), |to| swap_in(to, &saves.dir));
    if let Err(e) = res {
        error!("換世界:資料夾改名失敗: {e}");
        saves.frozen = false;
        inv.toast(format!("換世界失敗,還在原本的世界:{e}"));
        return;
    }
    let msg = if to.is_some() { "換好了。剛才的世界也留著," } else { "新的世界開好了,地圖跟以前不一樣。原本的世界留著," }.to_string() + "在主畫面的「其他世界」換回去";
    info!("{msg}");
    let again = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).env("VOXEL_NET_MSG", &msg).env_remove("VOXEL_IMPORTED").env_remove("VOXEL_DROP").env_remove("VOXEL_NEW").spawn());
    if let Err(e) = again {
        error!("世界換好了,但重開遊戲失敗,請自己再開一次: {e}");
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
    save::flush(); // 要把整個資料夾改名,不能還有檔案在寫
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
pub(crate) fn drop_file(mut drops: MessageReader<bevy::window::FileDragAndDrop>, mut saves: ResMut<crate::Saves>, mut inv: ResMut<Inv>, mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>, mut demo: Local<bool>, time: Res<Time>, mut stage: ResMut<Stage>) {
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
    // 在主畫面拖進來:設定頁在遊戲裡,先進去
    if *stage == Stage::Title {
        *stage = Stage::Loading;
    }
}

/// 關遊戲時存檔。按視窗的 X,要結束的通知在那一幀的最後才發,發完就沒有下一幀了:
/// 沒排在 OnAppExitSystems 的話每次都早一步,最後幾秒沒存到
pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Last, save_on_exit.in_set(bevy::app::OnAppExitSystems));
}

/// 關遊戲:存好、等背景都寫完。還在主畫面就關掉的話,什麼都沒變,不用存
fn save_on_exit(mut exit: MessageReader<AppExit>, mut g: Game, stage: Res<Stage>, me: Query<&Me>, inv: Option<Res<Inv>>) {
    if exit.read().next().is_none() {
        return;
    }
    if *stage == Stage::Play
        && let Ok(p) = me.single()
        && let Some(inv) = inv
    {
        save_all(&mut g, p, &inv);
    }
    g.net.hang_up();
    save::flush();
}
