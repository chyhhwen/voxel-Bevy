//! 遊戲 wiki 的資料:從程式裡的表倒出來,寫進 voxel-wiki(GitHub Pages 開的就是它)。改了數值、加了東西就重跑一次:
//!
//! ```text
//! cargo test export_wiki -- --ignored
//! ```
//!
//! voxel-wiki 要放在這個專案旁邊(同一層資料夾);放別的地方就用環境變數 `VOXEL_WIKI` 指到它。
//! 會蓋掉 plugins/data.js(所有表格)、img/icons.png(物品和技能的圖示)、img/figures.png(怪物、寵物、村民、鎮村之寶的樣子)、
//! img/poses.png(怪物快要出手的樣子)。
//! 版面和說明文字在 index.html、plugins/wiki.css、plugins/wiki.js,是手寫的,不會被蓋掉。

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::mesh::{Indices, Mesh, VertexAttributeValues as Va};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use serde_json::{Value, json};

use crate::items::{self, Id};
use crate::style::{Hang, Plot, Tree};
use crate::{arena, bind, block, creative, farm, festival, fish, folk, gear, icons, market, marks, mobs, mobview, moves, parade, people, pets, prog, rpg, shrine, sites, skills, style, terrain, textures, tools, treasure, village, ward, weather, wings};

/// 技能圖示在 icons.png 裡的編號:接在物品後面
const SKILL_ICON: usize = 5000;
/// 一個圖示、一個模型幾像素;一排幾個
const ICON: usize = 16;
const FIG: usize = 224;
const ICON_ROW: usize = 32;
const FIG_ROW: usize = 8;
/// Boss 剩一半血以後多的那一招(照地區;跟 mobs.rs 的 alt_sk 一樣)。最後是無名神社的影子,拿武士的當例子(shadow::moves)
const ALT: [u8; crate::cloud::HEAVEN + 1] = [2, 1, 2, 1, 3, 2, 1, 3, 3, 3];

#[test]
#[ignore]
fn export_wiki() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(std::env::var("VOXEL_WIKI").unwrap_or("../voxel-wiki".into()));
    assert!(dir.join("plugins/wiki.js").exists(), "找不到 wiki 的資料夾 {},把 voxel-wiki 放到這個專案旁邊", dir.display());

    let art = icons::make(&textures::make());
    let mut small: Vec<(usize, Vec<u8>)> = art.iter().filter(|(_, i)| i.size as usize == ICON).map(|(&k, i)| (k as usize, i.rgba.clone())).collect();
    small.extend(rpg::SKILLS.iter().enumerate().map(|(k, s)| (SKILL_ICON + k, skills::make(k, crate::jobs::JOB_COL[s.job]).rgba)));
    small.sort_by_key(|q| q.0);
    sheet(&dir.join("img/icons.png"), ICON, ICON_ROW, small.iter().map(|q| &q.1[..]));

    let figs = figures();
    sheet(&dir.join("img/figures.png"), FIG, FIG_ROW, figs.iter().map(|v| &v[..]));
    // 一種怪物兩格:一般怪物是輪流用的兩種打法,Boss 是原本的招和剩一半血以後多的那招
    let tells: Vec<Vec<u8>> = (0..mobs::KINDS.len()).flat_map(tell).collect();
    sheet(&dir.join("img/poses.png"), FIG, FIG_ROW, tells.iter().map(|v| &v[..]));

    let mut d = data();
    d.push(("icon", json!({ "row": ICON_ROW, "ids": small.iter().map(|q| q.0).collect::<Vec<_>>() })));
    d.push(("fig", json!({ "row": FIG_ROW, "n": figs.len() })));
    // 一項一行:改了一個數值,git diff 只有那一行不同
    let mut out = String::from("// 由 cargo test export_wiki -- --ignored 產生,不要手改\nwindow.WIKI = {\n");
    for (k, mut v) in d {
        tidy(&mut v);
        out += &match v {
            Value::Array(l) => format!("{k:?}: [\n{}\n],\n", l.iter().map(Value::to_string).collect::<Vec<_>>().join(",\n")),
            v => format!("{k:?}: {v},\n"),
        };
    }
    std::fs::write(dir.join("plugins/data.js"), out + "};\n").unwrap();
}

/// 一格一格排成一張 PNG
fn sheet<'a>(path: &std::path::Path, px: usize, row: usize, all: impl ExactSizeIterator<Item = &'a [u8]>) {
    let (w, h) = (px * row, px * all.len().div_ceil(row));
    let mut out = vec![0u8; w * h * 4];
    for (i, one) in all.enumerate() {
        let (x, y) = (i % row * px, i / row * px);
        for (j, line) in one.chunks(px * 4).enumerate() {
            let at = ((y + j) * w + x) * 4;
            out[at..at + px * 4].copy_from_slice(line);
        }
    }
    let size = Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 };
    let im = Image::new(size, TextureDimension::D2, out, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::all());
    im.try_into_dynamic().unwrap().save(path).unwrap();
}

fn names(v: impl IntoIterator<Item = (Id, u16)>) -> Vec<Value> {
    v.into_iter().map(|(id, n)| json!([id, n])).collect()
}
/// 小數最多兩位、整數不帶小數點(f32 直接寫出去會變成 1.2999999523)
fn tidy(v: &mut Value) {
    match v {
        Value::Number(n) if n.is_f64() => {
            let x = (n.as_f64().unwrap() * 100.0).round() / 100.0;
            *v = if x.fract() == 0.0 { json!(x as i64) } else { json!(x) };
        }
        Value::Array(l) => l.iter_mut().for_each(tidy),
        Value::Object(m) => m.values_mut().for_each(tidy),
        _ => {}
    }
}

/// 所有表格
fn data() -> Vec<(&'static str, Value)> {
    let mut full = farm::Farm::default();
    full.discovered = u32::MAX;
    let shop = market::shop_list(&full);
    let mut list = Vec::new();
    for (c, (_, ids)) in creative::catalog().into_iter().enumerate() {
        for id in ids {
            let i = items::info(id);
            // 當季和非當季的賣價(只有作物不一樣)
            let sell = |on: bool| (0..4).filter(|&s| farm::produce_crop(id).is_none_or(|k| farm::in_season(k, s) == on)).map(|s| market::sell_price(id, 0, s)).next();
            let mut v = json!({ "id": id, "n": i.name, "c": c, "h": items::how(id), "s": items::max_stack(id), "p": sell(true).unwrap_or(0) });
            if farm::produce_crop(id).is_some() {
                v["p2"] = json!(sell(false));
            }
            if let Some(&(_, b)) = shop.iter().find(|q| q.0 == id) {
                v["b"] = json!(b);
            }
            if id < 100 {
                v["dig"] = json!([if i.hd > 0.0 { i.hd } else { 0.5 }, i.tl.map(tool_name), items::TMAT[i.tr as usize].0, items::drop_of(id as u8)]);
            }
            if let Some((k, t)) = i.tool {
                v["tool"] = json!([tool_name(k), t, i.spd, i.dmg]);
            }
            if gear::of(id).is_some() {
                v["stat"] = json!(gear::stats(id, 0).into_iter().map(gear::stat_text).collect::<Vec<_>>().join("、"));
            }
            list.push(v);
        }
    }
    let share = |w: f32, total: f32| (w / total * 1000.0).round() / 10.0;
    let kinds: Vec<Value> = mobs::KINDS
        .iter()
        .enumerate()
        .map(|(k, m)| {
            // 在自己的地方(到處都有的算草原)佔幾成;地底的看 −24 以下
            let here = |q: &mobs::Kind| q.reg < 0 || q.reg == m.reg.max(0);
            let total: f32 = mobs::KINDS.iter().filter(|q| here(q)).map(|q| q.w).sum();
            json!({ "n": m.n, "hp": m.hp, "sp": m.sp, "dmg": m.dmg, "shoot": m.shoot, "core": m.core, "reg": m.reg, "mat": m.mat, "xp": rpg::xp_for(k), "rate": share(m.w, total), "bone": m.pat == mobs::BONE,
                "boss": m.boss.map(|b| json!({ "sk": b.sk, "sk2": ALT[m.reg as usize], "sd": b.sd, "ad": b.ad, "an": b.an })) })
        })
        .collect();
    let rounds: Vec<Value> = (0..items::BOSS_N.len())
        .map(|r| {
            let k = mobs::Mobs::boss_kind(r);
            json!({ "k": k, "stone": items::BOSS0 + r as Id, "place": arena::place(r), "r": (1..=arena::ROUNDS).map(|n| {
                let mut m = mobs::Mob::new(0, k, 0.0, 0.0, 0.0);
                m.strengthen(n);
                json!([m.mx, m.dmg(m.kind().dmg)])
            }).collect::<Vec<_>>() })
        })
        .collect();
    // 說明文字裡用到的數字(wiki.js 的 K)
    let k = json!({
    "season_days": farm::DAYS_PER_SEASON,
    "gem_min": style::GEM_T / 60.0,
    "parade": (1..40).filter(|&d| parade::of(d, 0.9) == parade::Parade::Now).take(3).collect::<Vec<u32>>(),
    "parade_mobs": (parade::MOBS - 1.0) * 100.0,
    "fest": (1..40).filter(|&d| festival::of(d)).take(3).collect::<Vec<u32>>(),
    "safe": mobs::SAFE_R,
    "village_cell": sites::CELL,
    "ward": ward::LINK,
    "shrine_max": shrine::MAX, "shrine_mp": shrine::COST, "shrine_calm": shrine::CALM,
    "far": treasure::FAR, "coins": [treasure::coins(0, 0.0), treasure::coins(3, 0.999)],
    "wait": [fish::wait_time(0.0), fish::wait_time(1.0)], "pack": fish::PACK,
    "pet_max": pets::PET_MAX,
    "fac_lv": rpg::FAC_LV, "fac_reset": rpg::FAC_RESET, "lv_max": rpg::LV_MAX, "rank": rpg::RANK_AT, "book_xp": rpg::XP_BOOK,
    "arena": arena::BIG, "near": arena::NEAR, "heal": (1.0 / arena::HEAL).round(), "rounds": arena::ROUNDS,
    "patch": terrain::PATCH, "yomi": terrain::YOMI_Y, "bolt": mobs::BOLT_DMG as f32 / 2.0,
    "sight": mobs::SIGHT, "fog": weather::FOG_SIGHT, "snow": (1.0 - weather::SNOW_WALK) * 100.0, "rain_mobs": (weather::RAIN_MOBS - 1.0) * 100.0,
    "bag": items::BAG, "chest": items::CHEST_SLOTS, "deeper": mobs::DEEPER, "shikome": mobs::SHIKOME_Y, "spike": mobs::SPIKE_T,
    "marks": marks::MAX, "windup": (1..=4).map(moves::windup).collect::<Vec<_>>(),
    "hearts": mobs::HP_MAX / 2, "deep_bed": block::BED,
    });
    vec![
        ("ver", json!(env!("CARGO_PKG_VERSION"))),
        ("cats", json!(creative::catalog().iter().map(|c| c.0).collect::<Vec<_>>())),
        ("items", json!(list)),
        ("recipes", json!(items::RECIPES.iter().map(|r| json!({ "o": [r.out.0, r.out.1], "i": names(r.ins.iter().copied()) })).collect::<Vec<_>>())),
        ("regions", json!(terrain::REGION_NAMES)),
        ("mobs", json!(kinds)),
        ("bosses", json!(rounds)),
        ("levels", json!(mobs::LEVELS.iter().map(|l| json!([l.n, l.max, l.every])).collect::<Vec<_>>())),
        ("crops", json!((0..farm::CROPS.len()).map(crop).collect::<Vec<_>>())),
        ("dishes", json!(farm::DISHES.iter().map(|d| json!({ "n": d.n, "i": names(d.i.iter().map(|&(c, n)| (farm::ing_id(c), n))), "heal": d.heal, "p": d.p, "fx": d.fx.iter().map(|&(f, t)| json!([farm::fx_name(f), t])).collect::<Vec<_>>() })).collect::<Vec<_>>())),
        ("fish", json!((0..fish::FISH.len()).map(one_fish).collect::<Vec<_>>())),
        ("baits", json!(fish::BAITS.iter().map(|b| json!([b.d, b.p])).collect::<Vec<_>>())),
        ("pets", json!(pets::PETS.iter().map(|p| json!({ "n": p.n, "food": p.food, "hab": p.hab.iter().map(|&h| pets::hab_name(h)).collect::<Vec<_>>(), "time": pets::time_name(p.time), "sea": farm::season_text(p.sea), "wild": p.w > 0.0, "tame": p.tame * 100.0, "dmg": p.dmg, "text": p.text })).collect::<Vec<_>>())),
        ("eggs", json!((22..=24u8).map(|e| { let l = pets::egg_pool(e); let t: f32 = l.iter().map(|q| q.1).sum(); json!({ "id": e, "h": pets::egg_hours(e), "l": l.iter().map(|q| json!([q.0, share(q.1, t)])).collect::<Vec<_>>() }) }).collect::<Vec<_>>())),
        ("rarity", json!(gear::RARITY.iter().map(|r| json!([r.n, format!("#{:02x}{:02x}{:02x}", r.c[0], r.c[1], r.c[2])])).collect::<Vec<_>>())),
        ("rolls", json!(rolls())),
        ("parts", json!(gear::PARTS.iter().map(|p| json!([p.n, p.s])).collect::<Vec<_>>())),
        ("stats", json!(gear::STATS.iter().map(|&k| { let s = gear::stat(k); json!([s.n, s.u, if s.cap < 1e8 { Some(s.cap) } else { None }]) }).collect::<Vec<_>>())),
        ("sets", json!(gear::SETS.iter().enumerate().map(|(k, s)| json!({ "n": s.n, "mat": s.mat, "reg": s.reg, "ids": (0..gear::PARTS.len()).map(|p| gear::id(k, p)).collect::<Vec<_>>(),
            "b3": gear::stat_text((s.acc, gear::set_value(k, gear::SET_FULL[0]))), "b5": gear::stat_text((s.acc, gear::set_value(k, gear::SET_FULL[1]))) })).collect::<Vec<_>>())),
        ("wings", json!(wings::TIERS.iter().enumerate().map(|(t, w)| json!({ "id": wings::WING0 + t as Id, "sp": w.speed, "up": w.up })).collect::<Vec<_>>())),
        ("tools", json!(tools::TIERS.iter().enumerate().map(|(t, q)| json!({ "ids": (0..tools::KIND.len()).map(|j| tools::id(j, t)).collect::<Vec<_>>(), "dmg": q.dmg, "cd": q.cd })).collect::<Vec<_>>())),
        ("jobs", json!((0..rpg::JOBS.len()).map(job).collect::<Vec<_>>())),
        ("skills", json!(rpg::SKILLS.iter().enumerate().map(|(k, s)| json!({ "ic": SKILL_ICON + k, "n": s.n, "job": s.job, "mp": s.mp, "cd": s.cd, "book": s.book, "fac": s.fac, "d": s.d })).collect::<Vec<_>>())),
        ("xp", json!((1..rpg::LV_MAX).map(rpg::xp_need).collect::<Vec<_>>())),
        ("villages", json!(villages())),
        ("weather", json!(weather_tables())),
        ("ores", json!(ores())),
        ("kit", json!(names(items::Bag::new_kit().s.iter().filter(|s| !s.is_empty()).map(|s| (s.id, s.n))))),
        ("main", json!((0..village::MAIN).map(|r| quest(&format!("m{r}"), r as u32, 0)).collect::<Vec<_>>())),
        ("rods", json!((0..3).map(|r| quest(&format!("f{r}"), 0, r)).collect::<Vec<_>>())),
        ("daily", json!(daily())),
        ("folk", json!(residents())),
        ("npcs", json!(village::NPCS.iter().map(|n| json!([n.n, n.hi])).collect::<Vec<_>>())),
        ("story", json!(village::STORY)),
        ("ach", json!(prog::ACH.iter().map(|a| json!([a.n, a.d, prog::CATS[a.cat]])).collect::<Vec<_>>())),
        ("keys", json!(bind::ACTS.iter().map(|a| json!([a.2, a.0.name()])).collect::<Vec<_>>())),
        ("k", k),
    ]
}

fn tool_name(t: items::Tool) -> &'static str {
    match t {
        items::Tool::Pick => "鎬",
        items::Tool::Sword => "刀",
        items::Tool::Axe => "斧",
        items::Tool::Shovel => "鏟",
        items::Tool::Hoe => "鋤",
    }
}

fn crop(c: usize) -> Value {
    let q = &farm::CROPS[c];
    json!({ "n": q.n, "s": (0..4).filter(|&s| farm::in_season(c, s)).collect::<Vec<_>>(), "g": q.g, "again": q.r > 0.0, "left": q.g * (1.0 - q.r), "w": q.w, "p": q.p, "sd": q.sd, "t": farm::tier(c), "ab": if q.a < 0 { None } else { Some([q.a, q.b]) } })
}

fn one_fish(k: usize) -> Value {
    // 比重跟「什麼時候」無關:試遍所有情況拿最大的
    let mut w = 0.0f32;
    for n in 0..64 {
        w = w.max(fish::weight(k, fish::Spot { season: n & 3, night: n & 4 != 0, rain: n & 8 != 0, region: if n & 16 != 0 { 4 } else { 0 }, deep: n & 32 != 0 }));
    }
    json!({ "n": fish::FISH[k].n, "p": fish::FISH[k].p, "when": fish::when(k), "deep": fish::deep(k), "w": w })
}

/// 每個來源各稀有度的機率(%):把亂數從 0 掃到 1 數出來
fn rolls() -> Vec<Value> {
    use gear::Src::*;
    let all = [("自己做", Craft), ("怪物掉的", Drop), ("地城、寶藏、百鬼夜行", Dungeon), ("Boss", Boss), ("強化 1", Strong(1)), ("強化 2", Strong(2)), ("強化 3", Strong(3)), ("強化 4", Strong(4)), ("強化 5", Strong(5))];
    all.into_iter()
        .map(|(n, src)| {
            let mut c = [0u32; gear::RARITY.len()];
            for x in 0..1000 {
                c[gear::rarity(gear::roll(src, &mut || (x as f32 + 0.5) / 1000.0))] += 1;
            }
            json!([n, c.map(|v| v as f32 / 10.0)])
        })
        .collect()
}

fn job(j: usize) -> Value {
    let q = &rpg::JOBS[j];
    let fac = |f: &rpg::Faction| json!({ "n": f.n, "d": f.d, "sk": f.sk, "nodes": f.nodes.iter().map(|n| json!({ "n": n.n, "max": n.max, "lv": n.lv, "sp": n.sp, "need": n.need.map(|k| f.nodes[k].n), "d1": n.desc(1), "d": n.desc(n.max) })).collect::<Vec<_>>() });
    json!({ "n": q.n, "d": q.d, "hp": q.hp / 2, "mp": q.mp, "mpr": q.mpr, "kit": names(q.kit.iter().copied()), "tool": tools::id(j, 0), "sk": q.sk, "fac": rpg::FACTIONS[j].iter().map(fac).collect::<Vec<_>>() })
}

fn quest(id: &str, ch: u32, rod: usize) -> Value {
    let q = village::def(id).unwrap();
    // 村民說的話:剛好輪到這一章的時候去問他
    let qs = village::Quests { ch, rod, gift: true, ..Default::default() };
    let now = village::Now { day: 1, found: &[], peace: false, reg: 0, tamed_kinds: 0 };
    let say = village::talk(&qs, q.npc, &now, false, true, &|_| 0, &|_| String::new()).0;
    json!({ "t": q.t, "say": say, "st": q.st.iter().map(|s| s.words.clone()).collect::<Vec<_>>(), "r": [q.r.0, q.r.1, q.r.2, q.r.3] })
}

/// 四個村民每天可能拜託什麼:把很多天都問一遍
fn daily() -> Vec<Value> {
    let found: Vec<usize> = Vec::new();
    (1..village::NPCS.len())
        .map(|i| {
            let mut l: Vec<(String, u32, u32)> = Vec::new();
            for day in 1..400 {
                for tamed_kinds in [0, 1] {
                    let id = village::daily_id(i, &village::Now { day, found: &found, peace: false, reg: 31, tamed_kinds });
                    if let Some(d) = village::def(&id) {
                        l.push((d.t, d.r.0, d.r.1));
                    }
                }
            }
            l.sort();
            l.dedup();
            json!([i, l])
        })
        .collect()
}

/// 住戶每天可能送什麼、要什麼:一樣是把很多天都問一遍
fn residents() -> Vec<Value> {
    use folk::{Deal, Job};
    [(Job::Granny, "婆婆"), (Job::Carpenter, "木匠"), (Job::Kid, "小孩"), (Job::Miko, "巫女"), (Job::Monk, "僧人")]
        .into_iter()
        .map(|(j, n)| {
            let (mut gift, mut want) = (Vec::new(), Vec::new());
            for day in 0..600 {
                match folk::deal(j, day as usize % 7, 1, day, false, &[]) {
                    Deal::Gift(id, k, _) => gift.push((id, k)),
                    Deal::Want { id, n, coins, .. } => want.push((id, n, coins)),
                    Deal::Chat => {}
                }
            }
            gift.sort();
            gift.dedup();
            want.sort();
            want.dedup();
            json!({ "n": n, "gift": gift, "want": want })
        })
        .collect()
}

fn villages() -> Vec<Value> {
    // 名字和特色照種子排:用同一個種子把二十五種各問一次,再照特色的順序排回來
    let mut l: Vec<(usize, String)> = (0..style::STYLES.len()).map(|k| (sites::style_no(1, k), sites::village_name(1, k))).collect();
    l.sort();
    l.into_iter()
        .map(|(s, n)| {
            let q = &style::STYLES[s];
            let tree = match q.tree {
                Tree::Round(b) => match b.checked_sub(block::BLOOM0) {
                    Some(0) => "櫻花樹",
                    Some(1) => "楓樹",
                    Some(2) => "紅葉樹",
                    Some(3) => "紫藤樹",
                    Some(_) => "梅樹",
                    None => "綠樹",
                },
                Tree::Bamboo => "竹叢",
                Tree::Cedar => "杉木",
                Tree::Pine => "老松",
            };
            let plot = match q.plot {
                Plot::Crops => "菜園",
                Plot::Wheat => "麥田",
                Plot::Flowers(_) => "花圃",
                Plot::Mats(_) => "花圃和賞花席",
                Plot::Tea => "茶田",
                Plot::Paddy => "水田和白鷺",
                Plot::Cranes => "水池和鶴",
                Plot::Reeds => "池邊草叢,晚上有螢火蟲",
                Plot::Canal => "水渠和水車",
                Plot::Spring => "溫泉",
                Plot::Grove => "林子",
                Plot::Deck(false) => "賞月台",
                Plot::Deck(true) => "觀星台",
                Plot::Dye => "晾著的染布",
                Plot::Birds => "鳥屋",
                Plot::Lamps => "一排排石燈籠",
            };
            let hang = match q.hang {
                Hang::Lantern => "燈籠",
                Hang::Bell => "風鈴",
                Hang::Umbrella => "紙傘",
                Hang::Crane => "紙鶴",
                Hang::Persimmon => "柿餅",
                Hang::Wisteria => "紫藤花",
            };
            let more = [(q.snow, "屋頂積雪"), (q.mist, "晨霧"), (q.floor.is_some(), "滿地花葉")];
            json!({ "n": n, "gem": q.gem.0, "fx": farm::fx_name(q.gem.1), "tree": tree, "plot": plot, "hang": hang, "more": more.iter().filter(|m| m.0).map(|m| m.1).collect::<Vec<_>>(), "col": format!("#{:06x}", q.cloth) })
        })
        .collect()
}

/// 每一段深度,石頭裡各種礦佔百分之幾:真的生一塊地形出來數
fn ores() -> Vec<Value> {
    let tg = terrain::Gen::new(crate::SEED);
    let bands = [(20, 40), (12, 20), (5, 12), (0, 5), (-32, 0), (-48, -32), (-60, -48)];
    let mut n = [[0u32; 5]; 7];
    for c in (0..400).map(|k| tg.generate((k % 20 * 7 - 70, k / 20 * 7 - 70))) {
        for (x, z) in (0..crate::CW).flat_map(|x| (0..crate::CW).map(move |z| (x, z))) {
            for (i, &(lo, hi)) in bands.iter().enumerate() {
                for y in lo..hi {
                    if let Some(k) = [block::STONE, block::COAL, block::IRON, block::DIAMOND, block::HIHI].iter().position(|&b| b == c.get(x, y, z)) {
                        n[i][k] += 1;
                    }
                }
            }
        }
    }
    bands.iter().zip(n).map(|(&(lo, hi), n)| json!([lo, hi - 1, (1..5).map(|k| n[k] as f32 * 100.0 / n.iter().sum::<u32>().max(1) as f32).collect::<Vec<_>>()])).collect()
}

/// 每個地區、每一季的天氣:剩下的是晴
fn weather_tables() -> Vec<Value> {
    (0..5)
        .map(|r| {
            json!((0..4)
                .map(|s| {
                    let t = weather::table(r, s);
                    let mut v: Vec<(&str, f32)> = t.iter().map(|&(k, p)| (weather::NAMES[k as usize], (p * 100.0).round())).collect();
                    v.insert(0, (weather::NAMES[0], (100.0 - t.iter().map(|q| q.1 * 100.0).sum::<f32>()).round()));
                    v
                })
                .collect::<Vec<_>>())
        })
        .collect()
}

// ---- 模型的樣子:不開遊戲,直接把網格畫成小圖 ----

/// 一個面:三個點、方向、顏色(sRGB 0–1)、透明度、會不會自己亮
struct Tri {
    p: [Vec3; 3],
    n: Vec3,
    c: [f32; 4],
    lit: bool,
}

/// 怪物(照 KINDS)、寵物(照 PETS)、五個村民、二十五個鎮村之寶
fn figures() -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    for (kinds, pet) in [(&mobs::KINDS[..], false), (&pets::LOOKS[..], true)] {
        for kd in kinds {
            let mut t = Vec::new();
            for (_, ms) in mobview::bake(kd, pet) {
                for (slot, lit) in [(0, false), (1, true), (4, false)] {
                    if let Some(m) = &ms[slot] {
                        tris(&mut t, m, Mat4::from_scale(Vec3::new(kd.sx, kd.sy, kd.sx)), lit);
                    }
                }
            }
            all.push(draw(&t));
        }
    }
    for q in &village::NPCS {
        let mut parts: Vec<[f32; 8]> = people::BODY.to_vec();
        parts.extend_from_slice(people::look_parts(q.look));
        parts.extend_from_slice(&people::EYES);
        let mut t = Vec::new();
        for joint in 0..6 {
            if let Some(m) = people::bake(&parts, q.look, q.col, joint as f32) {
                tris(&mut t, &m, Mat4::IDENTITY, false);
            }
        }
        all.push(draw(&t));
    }
    for s in &style::STYLES {
        all.push(draw(&dots(s.gem.2)));
    }
    all
}

/// 第 k 種怪物快要出手的樣子,兩張
fn tell(k: usize) -> Vec<Vec<u8>> {
    let kd = &mobs::KINDS[k];
    // 哪幾塊骨頭有東西:跟 mobview::bake 排的順序一樣
    let mut sort = moves::Sorter::new(k);
    let bones: std::collections::BTreeSet<usize> = kd.parts.iter().enumerate().map(|(i, p)| sort.part(i, p)).collect();
    let baked = mobview::bake(kd, false);
    assert_eq!(baked.len(), bones.len());
    let ready = match kd.boss {
        Some(b) => [b.sk, ALT[kd.reg as usize]].map(|sk| moves::State { sk, bw: 1.0, ..default() }),
        None => [0, 1].map(|n| moves::State { n, w: 1.0, ..default() }),
    };
    ready
        .iter()
        .map(|st| {
            let at = moves::pose(k, st).place(k);
            let mut t = Vec::new();
            for (&b, (_, ms)) in bones.iter().zip(&baked) {
                for (slot, lit) in [(0, false), (1, true), (4, false)] {
                    if let Some(m) = &ms[slot] {
                        tris(&mut t, m, Mat4::from_scale(Vec3::new(kd.sx, kd.sy, kd.sx)) * at[b].to_matrix(), lit);
                    }
                }
            }
            draw(&t)
        })
        .collect()
}

fn tris(out: &mut Vec<Tri>, m: &Mesh, at: Mat4, lit: bool) {
    let (Some(Va::Float32x3(p)), Some(Va::Float32x3(n)), Some(Va::Float32x4(c))) = (m.attribute(Mesh::ATTRIBUTE_POSITION), m.attribute(Mesh::ATTRIBUTE_NORMAL), m.attribute(Mesh::ATTRIBUTE_COLOR)) else {
        panic!("網格少了屬性")
    };
    let idx: Vec<usize> = match m.indices().unwrap() {
        Indices::U32(v) => v.iter().map(|&x| x as usize).collect(),
        Indices::U16(v) => v.iter().map(|&x| x as usize).collect(),
    };
    for t in idx.chunks(3) {
        let k = c[t[0]];
        let s = Color::linear_rgb(k[0], k[1], k[2]).to_srgba();
        out.push(Tri { p: [0, 1, 2].map(|i| at.transform_point3(Vec3::from_array(p[t[i]]))), n: at.transform_vector3(Vec3::from_array(n[t[0]])).normalize(), c: [s.red, s.green, s.blue, k[3]], lit });
    }
}

/// 寶物是「這一點有沒有東西」的函式:一格 1/12,露在外面的面才要
fn dots(f: fn(Vec3) -> Option<crate::decor::Dot>) -> Vec<Tri> {
    const PX: f32 = 1.0 / 12.0;
    let at = |x: i32, y: i32, z: i32| if y < 0 { None } else { f(Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5) * PX) };
    let mut out = Vec::new();
    for (x, y, z) in (-20..20).flat_map(|x| (0..42).flat_map(move |y| (-20..20).map(move |z| (x, y, z)))) {
        let Some(d) = at(x, y, z) else { continue };
        for n in [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::Z, IVec3::NEG_Z] {
            if at(x + n.x, y + n.y, z + n.z).is_some() {
                continue;
            }
            let (n, mid) = (n.as_vec3(), (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * PX);
            let (u, v) = (if n.y != 0.0 { Vec3::X } else { Vec3::Y }, if n.z != 0.0 { Vec3::X } else { Vec3::Z });
            let (c, u, v) = (mid + n * PX * 0.5, u * PX * 0.5, v * PX * 0.5);
            let q = [c - u - v, c + u - v, c + u + v, c - u + v];
            for p in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                out.push(Tri { p, n, c: [d.0[0], d.0[1], d.0[2], 1.0], lit: d.1 });
            }
        }
    }
    out
}

/// 斜前方看過去,畫滿一格;先畫不透明的,再疊半透明的。畫兩倍大再縮,邊緣才不會有鋸齒
fn draw(all: &[Tri]) -> Vec<u8> {
    const S: usize = FIG * 2;
    let view = Quat::from_rotation_x(0.22) * Quat::from_rotation_y(-0.55);
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for p in all.iter().flat_map(|t| t.p) {
        (lo, hi) = (lo.min(view * p), hi.max(view * p));
    }
    let (mid, k) = ((lo + hi) * 0.5, S as f32 * 0.94 / (hi.x - lo.x).max(hi.y - lo.y));
    let sun = Vec3::new(0.35, 0.8, 0.5).normalize();
    let mut px = vec![[0f32; 4]; S * S];
    let mut zb = vec![f32::MIN; S * S];
    let (solid, clear): (Vec<&Tri>, Vec<&Tri>) = all.iter().partition(|t| t.c[3] > 0.99);
    for t in solid.into_iter().chain(clear) {
        let [a, b, c] = t.p.map(|p| {
            let q = (view * p - mid) * k;
            Vec3::new(S as f32 * 0.5 + q.x, S as f32 * 0.5 - q.y, q.z)
        });
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if (view * t.n).z <= 0.0 || area.abs() < 1e-6 {
            continue;
        }
        let shade = if t.lit { 1.05 } else { 0.78 + 0.34 * t.n.dot(sun).max(0.0) };
        let (x0, x1) = (a.x.min(b.x).min(c.x).max(0.0) as usize, (a.x.max(b.x).max(c.x).ceil() as usize).min(S - 1));
        let (y0, y1) = (a.y.min(b.y).min(c.y).max(0.0) as usize, (a.y.max(b.y).max(c.y).ceil() as usize).min(S - 1));
        for (x, y) in (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))) {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let u = ((b.x - fx) * (c.y - fy) - (b.y - fy) * (c.x - fx)) / area;
            let v = ((c.x - fx) * (a.y - fy) - (c.y - fy) * (a.x - fx)) / area;
            let w = 1.0 - u - v;
            let (i, z) = (y * S + x, a.z * u + b.z * v + c.z * w);
            if u < -1e-4 || v < -1e-4 || w < -1e-4 || z <= zb[i] {
                continue;
            }
            let al = t.c[3];
            if al > 0.99 {
                zb[i] = z;
            }
            for j in 0..3 {
                px[i][j] = px[i][j] * (1.0 - al) + (t.c[j] * shade).min(1.0) * al;
            }
            px[i][3] = px[i][3] + al * (1.0 - px[i][3]);
        }
    }
    let mut out = Vec::with_capacity(FIG * FIG * 4);
    for (x, y) in (0..FIG).flat_map(|y| (0..FIG).map(move |x| (x, y))) {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| px[(y * 2 + j) * S + x * 2 + i]);
        let al: f32 = four.iter().map(|q| q[3]).sum();
        for j in 0..3 {
            out.push((four.iter().map(|q| q[j]).sum::<f32>() / al.max(1e-3) * 255.0).min(255.0) as u8);
        }
        out.push((al / 4.0 * 255.0) as u8);
    }
    out
}
