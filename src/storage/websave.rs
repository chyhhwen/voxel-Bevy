//! 讀網頁版的存檔(第 8 段)。網頁版存在瀏覽器的 localStorage,電腦版讀不到,所以在網頁版貼一段程式
//! 把 voxel 開頭的鍵全部存成一個 JSON 檔(值都是字串),再把檔案拖進電腦版的視窗,或 `cargo run -- 檔名`。
//! 這裡只把那個檔轉成電腦版的存檔檔案,不碰畫面:網頁版 256 × 256 的世界放在電腦版的 −128..127
//! (正好 16 × 16 個區塊),外面照電腦版的地形長。照網頁版 loadGame / loadFarm / rpgLoad / questLoad / progLoad 讀。
//! 只讀 voxelW4(256 × 256)的世界:更舊的 voxelW3 / voxelW 網頁版自己開一次就會轉成 W4。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde_json::Value;

use crate::block::{AIR, CROP0, LAST, is_chest, is_farm_cell};
use crate::items::{self, BAG, CHEST_SLOTS, Id, Slot};
use crate::world::{CH, CW, Chunk, ChunkPos};

/// 網頁版世界的大小和格子編號 y << 16 | z << 8 | x
const SX: i32 = 256;
const SY: i32 = CH;
const OFF: i32 = 128;
const VOL: usize = (SX * SY * SX) as usize;
const fn widx(x: i32, y: i32, z: i32) -> usize {
    (y << 16 | z << 8 | x) as usize
}

/// 轉好的存檔:寫到世界資料夾的檔案、區塊,和放在 saves/ 底下的(成就、新手引導)
pub struct Import {
    pub chunks: Vec<(ChunkPos, Chunk)>,
    pub files: Vec<(&'static str, String)>,
    pub prog: crate::prog::Prog,
    /// 新手引導:None = 走完了,Some(做過哪幾步)
    pub tut: Option<u8>,
    pub name: String,
    pub sum: String,
}

fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        o => Some(o.to_string()),
    }
}
/// 一個鍵的值當 JSON 讀(壞掉、沒有就是 Null)
fn json_of(m: &HashMap<String, String>, k: &str) -> Value {
    m.get(k).and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null)
}
fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}
fn int(v: &Value) -> i64 {
    v.as_f64().filter(|f| f.is_finite()).map_or(0, |f| f as i64)
}
fn slot_of(id: i64, n: i64, g: i64) -> Slot {
    let Ok(id) = Id::try_from(id) else { return Slot::EMPTY };
    if id == 0 || n <= 0 || !items::exists(id) {
        return Slot::EMPTY;
    }
    let g = crate::gear::clean(id, g.clamp(0, u32::MAX as i64) as u32);
    Slot { id, n: (n.min(u16::MAX as i64) as u16).min(items::max_stack(id)), g }
}
fn slot_json(q: &Value) -> Slot {
    slot_of(int(&q["id"]), int(&q["n"]), int(&q["g"]))
}

/// 網頁版的 RLE:每個小塊(16 × 16 根柱子)自己壓,一組是方塊和「連續幾格減一」
fn unpack_world(b64: &str) -> Result<Vec<u8>, String> {
    let u = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| "世界的資料壞掉了(不是 base64)".to_string())?;
    let mut w = vec![AIR; VOL];
    let mut k = 0;
    for tz in 0..SX / CW {
        for tx in 0..SX / CW {
            let (mut left, mut b) = (0usize, 0u8);
            for y in 0..SY {
                for z in tz * CW..tz * CW + CW {
                    let i0 = widx(tx * CW, y, z);
                    for i in i0..i0 + CW as usize {
                        if left == 0 {
                            if k + 1 >= u.len() {
                                return Err("世界的資料比應該的短".into());
                            }
                            b = u[k];
                            left = u[k + 1] as usize + 1;
                            k += 2;
                        }
                        w[i] = b;
                        left -= 1;
                    }
                }
            }
            if left != 0 {
                return Err("世界的資料對不起來".into());
            }
        }
    }
    if k != u.len() {
        return Err("世界的資料比應該的長".into());
    }
    // 電腦版沒有的編號當空氣
    for b in w.iter_mut() {
        if *b > LAST && *b < CROP0 {
            *b = AIR;
        }
    }
    Ok(w)
}

/// 網頁版格子編號 → (區塊, 區塊內編號)
fn cell(i: i64) -> Option<(ChunkPos, u16)> {
    if !(0..VOL as i64).contains(&i) {
        return None;
    }
    let i = i as i32;
    let (x, y, z) = (i & 255, i >> 16, i >> 8 & 255);
    let (wx, wz) = (x - OFF, z - OFF);
    let cp = (wx.div_euclid(CW), wz.div_euclid(CW));
    Some((cp, Chunk::idx(wx.rem_euclid(CW), y, wz.rem_euclid(CW)) as u16))
}

pub fn parse(text: &str) -> Result<Import, String> {
    let top: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "這不是 JSON 檔".to_string())?;
    let obj = top.as_object().ok_or("這不是網頁版匯出的存檔")?;
    let m: HashMap<String, String> = obj.iter().filter_map(|(k, v)| Some((k.clone(), text_of(v)?))).collect();
    let Some(w4) = m.get("voxelW4") else {
        return Err(if m.contains_key("voxelW3") || m.contains_key("voxelW") {
            "這是比較舊的網頁版存的世界:先用網頁版開一次(它會轉成新格式),再匯出一次".into()
        } else {
            "檔案裡沒有網頁版的世界(voxelW4)".into()
        });
    };
    let world = unpack_world(w4)?;
    let f = json_of(&m, "voxelF4");

    // 時間:第幾天、一天裡的哪個時候、天氣
    let day = (int(&f["d"]).max(1)).min(1_000_000) as u32;
    let tod = m.get("voxelT").and_then(|t| t.trim().parse::<f32>().ok()).filter(|t| (0.0..1.0).contains(t)).unwrap_or(0.35);
    let weather = int(&f["wx"]).clamp(0, 2) as u8;
    let hours = ((day - 1) as f64 + tod as f64) * 24.0;

    // 區塊:網頁版的 16 × 16 個小塊正好是電腦版 −8..7 的區塊
    let mut chunks: HashMap<ChunkPos, Chunk> = HashMap::new();
    let n = SX / CW;
    for cz in -n / 2..n / 2 {
        for cx in -n / 2..n / 2 {
            let mut c = Chunk::empty();
            for y in 0..SY {
                for lz in 0..CW {
                    for lx in 0..CW {
                        let b = world[widx(cx * CW + lx + OFF, y, cz * CW + lz + OFF)];
                        c.blocks[Chunk::idx(lx, y, lz)] = b;
                    }
                }
            }
            for (i, &b) in c.blocks.iter().enumerate() {
                if is_farm_cell(b) {
                    c.farm.insert(i as u16, 0.0);
                }
            }
            c.farm_t = hours;
            c.dirty = true;
            chunks.insert((cx, cz), c);
        }
    }
    // 流動中的液體離源頭幾格
    let l = json_of(&m, "voxelL4");
    if let Some(a) = l["f"].as_array() {
        for p in a.chunks(2) {
            if let [i, n] = p
                && let Some((cp, k)) = cell(int(i))
                && let Some(c) = chunks.get_mut(&cp)
                && crate::block::is_liquid(c.blocks[k as usize])
            {
                c.flow[k as usize] = int(n).clamp(0, 7) as u8;
            }
        }
    }
    // 作物長了多少(千分之幾)、耕地還濕幾小時(十分之幾)
    for (key, scale, cap) in [("g", 1000.0, 1.0f32), ("w", 10.0, 24.0)] {
        for p in f[key].as_array().map_or(&[][..], |v| v).chunks(2) {
            if let [i, v] = p
                && let Some((cp, k)) = cell(int(i))
                && let Some(c) = chunks.get_mut(&cp)
                && is_farm_cell(c.blocks[k as usize])
                && let Some(v) = num(v)
            {
                c.farm.insert(k, ((v / scale) as f32).clamp(0.0, cap));
            }
        }
    }
    // 箱子:[格子, [格, 物品, 數量, …], [格, 屬性, …]]
    let mut n_chest = 0;
    for ch in f["ch"].as_array().map_or(&[][..], |v| v) {
        let Some((cp, k)) = cell(int(&ch[0])) else { continue };
        let Some(c) = chunks.get_mut(&cp) else { continue };
        if !is_chest(c.blocks[k as usize]) {
            continue;
        }
        let mut s = Box::new([Slot::EMPTY; CHEST_SLOTS]);
        let gs: HashMap<i64, i64> = ch[2].as_array().map_or(&[][..], |v| v).chunks(2).filter_map(|p| Some((p.first()?.as_i64()?, p.get(1)?.as_i64()?))).collect();
        for t in ch[1].as_array().map_or(&[][..], |v| v).chunks(3) {
            if let [at, id, n] = t {
                let at = int(at);
                if (0..CHEST_SLOTS as i64).contains(&at) {
                    s[at as usize] = slot_of(int(id), int(n), gs.get(&at).copied().unwrap_or(0));
                }
            }
        }
        if s.iter().any(|q| !q.is_empty()) {
            c.chests.insert(k, s);
            n_chest += 1;
        }
    }
    // 只存跟電腦版地形不一樣的區塊也可以,不過網頁版每個世界的地形種子不一樣,整塊都算改過
    let mut chunks: Vec<(ChunkPos, Chunk)> = chunks.into_iter().collect();
    chunks.sort_by_key(|(p, _)| *p);

    let mut files: Vec<(&'static str, String)> = Vec::new();

    // 玩家:網頁版的水平角 a 往 (sin a, cos a) 看,電腦版的鏡頭往 −z 看,差半圈
    let p = json_of(&m, "voxelP4");
    let pos = [num(&p["x"]), num(&p["y"]), num(&p["z"])];
    let (x, y, z) = match pos {
        [Some(x), Some(y), Some(z)] => (x as f32 - OFF as f32, y as f32, z as f32 - OFF as f32),
        _ => (0.5, top_y(&world, OFF, OFF) as f32, 0.5),
    };
    let yaw = num(&p["a"]).unwrap_or(0.0) as f32 + std::f32::consts::PI;
    let pitch = (num(&p["b"]).unwrap_or(0.0) as f32).clamp(-1.5, 1.5);
    let hp = crate::mobs::HP_MAX;
    files.push(("player.txt", format!("{x} {y} {z} {yaw} {pitch} 0 {day} {tod} {weather} {hp}")));

    // 背包(網頁版 24 格,後面的是空的)
    let inv = json_of(&m, "voxelI");
    let mut bag = String::new();
    let mut n_items = 0;
    for k in 0..BAG {
        let s = slot_json(&inv[k]);
        if !s.is_empty() {
            n_items += 1;
        }
        bag += &format!("{} {} {}\n", s.id, s.n, s.g);
    }
    files.push(("bag.txt", bag));

    // 身上的裝備 6 格(gear.rs 讀的時候會再看一次部位對不對)
    let eq = json_of(&m, "voxelE");
    files.push(("eq.txt", (0..6).map(|k| { let s = slot_json(&eq[k]); format!("{} {}\n", s.id, s.g) }).collect()));

    // 創造模式的快捷欄(開著還是關著網頁版沒存:關著)
    let c = json_of(&m, "voxelC");
    let cinv: Vec<String> = (0..6).map(|k| int(&c[k]).to_string()).collect();
    files.push(("creative.txt", format!("0\n{}\n", cinv.join(" "))));

    // 職業
    let r = json_of(&m, "voxelR");
    let rpg_text = rpg_text(&r);
    let job = crate::rpg::Rpg::from_text(&rpg_text);
    if job.job.is_some() {
        files.push(("rpg.txt", rpg_text));
    }

    // 種田:累積的遊戲時數、發現的品種、各作物收成數、料理效果
    let mut disc: u32 = 0xff;
    for c in f["disc"].as_array().map_or(&[][..], |v| v) {
        let c = int(c);
        if (0..32).contains(&c) {
            disc |= 1 << c;
        }
    }
    let mut farm = format!("{hours} {disc}");
    for k in 0..32 {
        farm += &format!(" {}", int(&f["h"][k]).max(0));
    }
    for k in ["run", "jump", "night", "dig", "yield", "breed", "hp"] {
        farm += &format!(" {}", num(&f["b"][k]).unwrap_or(0.0).clamp(0.0, 3600.0).round());
    }
    files.push(("farm.txt", farm));

    // 寵物(馴服的才有存)
    let bits = |v: &Value| v.as_array().map_or(0u32, |a| a.iter().map(int).filter(|&k| (0..13).contains(&k)).fold(0, |m, k| m | 1 << k));
    let tamed = bits(&f["tamed"]);
    let seen = bits(&f["seen"]) | tamed;
    let mut pets = Vec::new();
    for q in f["pets"].as_array().map_or(&[][..], |v| v) {
        let s = int(&q["s"]);
        let (Some(x), Some(y), Some(z)) = (num(&q["x"]), num(&q["y"]), num(&q["z"])) else { continue };
        if !(0..crate::pets::PETS.len() as i64).contains(&s) || q["o"].as_str().is_some_and(|o| !o.is_empty()) {
            continue; // 朋友的寵物(連線時跟著朋友)不帶過來
        }
        let name: String = q["n"].as_str().unwrap_or("").replace(['\n', '\r'], " ").trim().chars().take(12).collect();
        let name = if name.is_empty() { crate::pets::PETS[s as usize].n.to_string() } else { name };
        let o = OFF as f64;
        let h = |k: &str, d: f64| num(&q[k]).unwrap_or(d);
        pets.push(format!(
            "{} {:.2} {:.2} {:.2} {} {} {} {} {:.2} {:.2} {:.2} {:.3} {} {}",
            s,
            x - o,
            y,
            z - o,
            int(&q["a"]).clamp(0, 100),
            int(&q["f"]).max(0),
            int(&q["p"]).max(0),
            (int(&q["m"]) != 0) as u8,
            h("hx", x) - o,
            h("hy", y),
            h("hz", z) - o,
            h("g", 1.0).clamp(0.55, 1.0),
            int(&q["tr"]).clamp(0, 3),
            name
        ));
    }
    let n_pets = pets.len();
    files.push(("pets.txt", format!("{} {seen} {tamed} 0\n{}", n_pets, pets.iter().map(|l| format!("{l}\n")).collect::<String>())));

    // 錢包
    let coins = num(&f["c"]).unwrap_or(0.0).clamp(0.0, u32::MAX as f64) as u32;
    files.push(("coins.txt", coins.to_string()));

    // 地上的東西:[物品, 數量, x, y, z, 屬性]
    let mut drops = String::new();
    for d in f["dr"].as_array().map_or(&[][..], |v| v) {
        let s = slot_of(int(&d[0]), int(&d[1]), int(&d[5]));
        if let (false, Some(x), Some(y), Some(z)) = (s.is_empty(), num(&d[2]), num(&d[3]), num(&d[4])) {
            drops += &format!("{} {} {} {} {} {}\n", s.id, s.n, s.g, x - OFF as f64, y, z - OFF as f64);
        }
    }
    files.push(("drops.txt", drops));

    // 村民站哪、地城在哪
    let mut npcs = String::new();
    for p in f["npc"].as_array().map_or(&[][..], |v| v).iter().take(4) {
        if let (Some(x), Some(y), Some(z)) = (num(&p[0]), num(&p[1]), num(&p[2])) {
            npcs += &format!("{:.2} {:.2} {:.2}\n", x - OFF as f64, y, z - OFF as f64);
        }
    }
    if !npcs.is_empty() {
        files.push(("npcs.txt", npcs));
    }
    if let Some(a) = f["dun"].as_array() {
        let mut s = String::from("dun1\n");
        for d in a {
            let v: Vec<i64> = d.as_array().map_or(Vec::new(), |v| v.iter().filter_map(|x| x.as_i64()).collect());
            if v.len() == 7 && (0..5).contains(&v[0]) {
                let o = OFF as i64;
                s += &format!("{} {} {} {} {} {} {}\n", v[0], v[1] - o, v[2], v[3] - o, v[4] - o, v[5], v[6] - o);
            }
        }
        files.push(("dungeons.txt", s));
    }

    // 任務
    let q = json_of(&m, "voxelQ");
    let mut qt = format!("quest1\n{}\n", int(&q["ch"]).clamp(0, 5));
    qt += &(1..4).map(|i| q["d"][i.to_string()].as_i64().map_or("-".to_string(), |d| d.max(0).to_string())).collect::<Vec<_>>().join(" ");
    qt.push('\n');
    for e in q["q"].as_array().map_or(&[][..], |v| v) {
        if let Some(id) = e[0].as_str()
            && !id.contains(char::is_whitespace)
        {
            qt += &format!("{} {} {}\n", id, int(&e[1]).max(0), int(&e[2]).max(0));
        }
    }
    files.push(("quests.txt", qt));

    // 成就(跟著你,不跟世界)和打倒過的 Boss、和平模式
    let prog = prog_of(&json_of(&m, "voxelA"));
    let beaten = prog.boss.iter().enumerate().fold(0u8, |b, (k, &n)| if n > 0 { b | 1 << k } else { b });
    let peace = int(&json_of(&m, "voxelS")["p"]) != 0;
    files.push(("world.txt", format!("w7\n{beaten}\n0 0 0 0 0\n{}\n", peace as u8)));

    // 新手引導:'done' 或做過的步驟
    const TUT_K: [&str; 6] = ["move", "look", "mine", "place", "bag", "plant"];
    let tut = match m.get("voxelTut").map(|s| s.as_str()) {
        Some("done") => None,
        Some(t) => {
            let v: Value = serde_json::from_str(t).unwrap_or(Value::Null);
            let mut b = 0u8;
            for k in v.as_array().map_or(&[][..], |v| v) {
                if let Some(i) = k.as_str().and_then(|k| TUT_K.iter().position(|t| *t == k)) {
                    b |= 1 << i;
                }
            }
            if b == 63 { None } else { Some(b) }
        }
        None => Some(0),
    };

    let name: String = m.get("voxelName").map_or(String::new(), |s| s.trim().chars().take(10).collect());
    let job_s = job.job.map_or("還沒選職業".to_string(), |j| format!("{} Lv {}", crate::rpg::JOBS[j].n, job.lv));
    let sum = format!(
        "第 {day} 天、金幣 {coins}、背包 {n_items} 格有東西、{job_s}、寵物 {n_pets} 隻、箱子 {n_chest} 個;世界 256 × 256 格"
    );
    Ok(Import { chunks, files, prog, tut, name, sum })
}

/// 一根柱子最上面的實心方塊再上一格(找不到存檔的位置時站這)
fn top_y(w: &[u8], x: i32, z: i32) -> i32 {
    (0..SY).rev().find(|&y| w[widx(x, y, z)] != AIR).map_or(SY, |y| y + 1)
}

/// 網頁版的 voxelR(JSON)→ rpg.rs 的文字格式;rpg.rs 讀的時候再照網頁版 rpgLoad 檢查一次
fn rpg_text(r: &Value) -> String {
    use crate::rpg::{FACTIONS, JOBS};
    let Some(j) = r["job"].as_str().and_then(|k| JOBS.iter().position(|x| x.key == k)) else { return String::new() };
    fn keys(v: &Value) -> Vec<&str> {
        v.as_array().map_or(Vec::new(), |a| a.iter().filter_map(|k| k.as_str()).filter(|k| !k.contains(' ')).collect())
    }
    let mut s = format!("job {}\nlv {}\nxp {}\nmp {}\n", JOBS[j].key, int(&r["lv"]), int(&r["xp"]), int(&r["mp"]));
    s += &format!("learn {}\n", keys(&r["learn"]).join(" "));
    if let Some(u) = r["u"].as_object() {
        for (k, n) in u {
            if !k.contains(' ') {
                s += &format!("use {k} {}\n", int(n));
            }
        }
    }
    for (jj, job) in JOBS.iter().enumerate() {
        let b = keys(&r["bar"][job.key]);
        if b.len() == 2 {
            s += &format!("bar {} {} {}\n", JOBS[jj].key, b[0], b[1]);
        }
        if let Some(fid) = r["fac"][job.key].as_str()
            && let Some(fac) = FACTIONS[jj].iter().find(|f| f.id == fid)
        {
            let t: Vec<String> = fac.nodes.iter().map(|n| int(&r["tree"][job.key][n.id]).to_string()).collect();
            s += &format!("fac {} {} {}\n", job.key, fac.id, t.join(" "));
        }
    }
    s
}

/// 網頁版的 voxelA → 電腦版的成就
fn prog_of(a: &Value) -> crate::prog::Prog {
    use crate::prog::{ACH, Prog};
    let mut p = Prog::new();
    let u = |k: &str| int(&a[k]).clamp(0, u32::MAX as i64) as u32;
    (p.kill, p.harv, p.cook, p.sold, p.tame, p.build, p.qd) = (u("kill"), u("harv"), u("cook"), u("sold"), u("tame"), u("build"), u("qd"));
    p.reg = (u("reg") & 31) as u8;
    p.dun = (u("dun") & 31) as u8;
    p.gr = a["gr"].as_i64().map_or(-1, |g| g.clamp(-1, 4) as i32);
    for k in 0..5 {
        p.boss[k] = int(&a["boss"][k]).max(0) as u32;
    }
    if let Some(kk) = a["kk"].as_object() {
        for (k, n) in kk {
            if let Ok(k) = k.parse::<usize>()
                && k < p.kk.len()
            {
                p.kk[k] = int(n).max(0) as u32;
            }
        }
    }
    for (k, ach) in ACH.iter().enumerate() {
        let d = int(&a["got"][ach.id]);
        if d > 0 {
            p.got[k] = d as u32;
        }
    }
    p
}

/// 兩份成就合在一起:次數取大的、去過的地方合起來、達成的日子取早的
pub fn merge(a: &crate::prog::Prog, b: &crate::prog::Prog) -> crate::prog::Prog {
    let mut p = a.clone();
    p.kill = a.kill.max(b.kill);
    p.harv = a.harv.max(b.harv);
    p.cook = a.cook.max(b.cook);
    p.sold = a.sold.max(b.sold);
    p.tame = a.tame.max(b.tame);
    p.build = a.build.max(b.build);
    p.qd = a.qd.max(b.qd);
    p.reg |= b.reg;
    p.dun |= b.dun;
    p.gr = a.gr.max(b.gr);
    for k in 0..5 {
        p.boss[k] = a.boss[k].max(b.boss[k]);
    }
    for k in 0..p.fish.len() {
        p.fish[k] = a.fish[k].max(b.fish[k]);
    }
    for (k, n) in b.kk.iter().enumerate() {
        if let Some(c) = p.kk.get_mut(k) {
            *c = (*c).max(*n);
        }
    }
    for (k, d) in b.got.iter().enumerate() {
        if *d > 0 && (p.got[k] == 0 || *d < p.got[k]) {
            p.got[k] = *d;
        }
    }
    p
}

/// 沒人用的資料夾名字:saves/main-old-1、-2…
pub fn free_backup(top: &Path) -> PathBuf {
    (1..).map(|k| top.join(format!("main-old-{k}"))).find(|p| !p.exists()).expect("總會有空的名字")
}

/// 換世界:原本的世界整個資料夾改名留著,轉好的寫進一個新的資料夾。回傳留著的資料夾
pub fn install(im: &Import, dir: &Path) -> std::io::Result<Option<PathBuf>> {
    let top = dir.parent().unwrap_or(dir).to_path_buf();
    let tmp = top.join("main-import");
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    std::fs::create_dir_all(&tmp)?;
    for (cp, c) in &im.chunks {
        crate::save::save_chunk(&tmp, *cp, c)?;
    }
    for (name, text) in &im.files {
        crate::save::save_text(&tmp, name, text)?;
    }
    let old = if dir.exists() {
        let b = free_backup(&top);
        std::fs::rename(dir, &b)?;
        Some(b)
    } else {
        None
    };
    if let Err(e) = std::fs::rename(&tmp, dir) {
        // 換不過去就把原本的搬回來,不要留一個沒有 main 的 saves
        if let Some(b) = &old {
            let _ = std::fs::rename(b, dir);
        }
        return Err(e);
    }
    let mine = crate::save::load_text(&top, "achievements.txt").map_or_else(crate::prog::Prog::new, |t| crate::prog::Prog::from_text(&t));
    crate::save::save_text(&top, "achievements.txt", &merge(&mine, &im.prog).to_text())?;
    let tut_mine = match crate::save::load_text(&top, "tut.txt") {
        Some(t) if t.trim() == "done" => None,
        Some(t) => Some(t.trim().parse::<u8>().unwrap_or(0) & 63),
        None => Some(0),
    };
    let tut = match (tut_mine, im.tut) {
        (Some(a), Some(b)) if a | b != 63 => (a | b).to_string(),
        _ => "done".into(),
    };
    crate::save::save_text(&top, "tut.txt", &tut)?;
    Ok(old)
}

/// 讀一個匯出的檔案(拖進視窗或從命令列給的)
pub fn read_file(path: &Path) -> Result<Import, String> {
    let n = std::fs::metadata(path).map_err(|e| format!("打不開這個檔:{e}"))?.len();
    if n > 64 << 20 {
        return Err("這個檔太大了,不像網頁版匯出的存檔".into());
    }
    let text = std::fs::read_to_string(path).map_err(|_| "這個檔不是文字檔,不像網頁版匯出的存檔".to_string())?;
    parse(&text)
}

/// 換好之後開場要說的話
pub fn done_msg(old: Option<&Path>) -> String {
    match old.and_then(|b| b.file_name()) {
        Some(n) => format!("讀進網頁版的存檔了。原本的世界留在 saves/{}", n.to_string_lossy()),
        None => "讀進網頁版的存檔了".into(),
    }
}

/// 區塊裡一格的方塊(測試用)
#[cfg(test)]
pub fn block_at(im: &Import, x: i32, y: i32, z: i32) -> Option<u8> {
    let (cp, lx, lz) = crate::world::split(x, z);
    im.chunks.iter().find(|(p, _)| *p == cp).map(|(_, c)| c.blocks[Chunk::idx(lx, y, lz)])
}
