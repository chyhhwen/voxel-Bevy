//! 不開視窗就能跑的邏輯測試:`cargo test`
//! 量數字的那個測試加 `-- --nocapture` 才看得到輸出。

use crate::block::*;
use crate::light::Pad;
use crate::physics::{self, Player};
use crate::world::{CH, CHUNK_LEN, CW, Chunk, World, Y0};
use crate::{edit, mesh, save, terrain};

const SEED: u32 = 42;

fn flat_world(radius: i32, ground: i32) -> World {
    let mut w = World::default();
    for cz in -radius..=radius {
        for cx in -radius..=radius {
            let mut c = Chunk::empty();
            for y in Y0..=ground {
                for z in 0..CW {
                    for x in 0..CW {
                        c.set(x, y, z, STONE);
                    }
                }
            }
            w.chunks.insert((cx, cz), c);
        }
    }
    w
}

/// 平地,世界座標 (at, at) 在正中間的區塊
fn flat_world_at(at: i32, radius: i32, ground: i32) -> World {
    let c = crate::world::split(at, at).0;
    let mut w = flat_world(radius, ground);
    w.chunks = w.chunks.drain().map(|((x, z), ch)| ((x + c.0, z + c.1), ch)).collect();
    w
}

fn quads(w: &World, cp: (i32, i32)) -> (usize, usize) {
    let mut p = Pad::copy(w, cp);
    p.light();
    let m = mesh::build(&p);
    ((m.solid.idx.len() + m.deep.idx.len()) / 6, m.blend.idx.len() / 6)
}

/// 跑液體直到停下來(最多 n 秒)
fn settle(w: &mut World, secs: f32) {
    let mut t = 0.0;
    while t < secs {
        w.tick_liquids(0.05);
        t += 0.05;
    }
}

#[test]
fn split_handles_negative_coordinates() {
    assert_eq!(crate::world::split(-1, -16), ((-1, -1), 15, 0));
    assert_eq!(crate::world::split(16, 31), ((1, 1), 0, 15));
}

#[test]
fn terrain_is_deterministic_and_has_five_regions() {
    let g = terrain::Gen::new(SEED);
    let a = g.generate((3, -7));
    assert_eq!(a.blocks, terrain::Gen::new(SEED).generate((3, -7)).blocks);
    assert_ne!(a.blocks, terrain::Gen::new(SEED + 1).generate((3, -7)).blocks);
    for z in 0..CW {
        for x in 0..CW {
            assert_eq!(a.get(x, CH - 1, z), AIR);
            assert_ne!(a.get(x, 0, z), AIR);
        }
    }
    // 出生點附近都是草原,往外一塊一塊,五種都有
    let mut near = f32::MAX;
    let mut n = [0usize; 5];
    for z in (-1200..=1200).step_by(8) {
        for x in (-1200..=1200).step_by(8) {
            let r = g.region_at_world(x, z) as usize;
            n[r] += 1;
            if r != 0 {
                near = near.min((x as f32).hypot(z as f32));
            }
        }
    }
    println!("2400 × 2400 格裡各區域(每 8 格一點):{n:?},離出生點最近的非草原 {near} 格");
    assert!(near >= 120.0, "{near}");
    assert!(n.iter().all(|&c| c > 6000), "{n:?}");
}

#[test]
fn save_roundtrip_and_rejects_bad_files() {
    let g = terrain::Gen::new(SEED);
    let mut c = g.generate((-2, 9));
    c.set(5, 40, 5, PLANK);
    c.flow[Chunk::idx(5, 41, 5)] = 3;
    let bytes = save::encode(&c);
    let mut back = save::decode(&bytes).expect("decode");
    assert!(bytes.starts_with(b"VXC5") && back.shallow, "0 以下沒改過:只存 0 以上");
    g.deepen((-2, 9), &mut back);
    assert_eq!(back.blocks, c.blocks);
    assert_eq!(back.flow, c.flow);
    assert!(save::decode(&bytes[..bytes.len() - 2]).is_none(), "少一組要拒絕");
    assert!(save::decode(b"VXC1\x01\x01").is_none(), "骨架版的舊格式不讀");

    let dir = std::env::temp_dir().join(format!("voxel-test-{}", std::process::id()));
    save::save_chunk(&dir, (-2, 9), &c).unwrap();
    assert_eq!(save::load(&dir, &g, (-2, 9)).blocks, c.blocks);
    assert!(save::load_chunk(&dir, (0, 0)).is_none());
    let st = [1.5, 30.0, -2.25, 0.5, -0.1, 3.0, 7.0, 0.5, 1.0, 13.0];
    save::save_text(&dir, "player.txt", &save::player_text(st)).unwrap();
    assert_eq!(save::load_player(&dir), Some(st));
    // 第 2 段以前的存檔(9 個數字,沒有血量):血量當成滿的
    std::fs::write(dir.join("player.txt"), "1.5 30 -2.25 0.5 -0.1 3 7 0.5 1").unwrap();
    assert_eq!(save::load_player(&dir).unwrap()[9], 20.0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 世界往下加深到 −64:挖得到、最底層挖不掉;0 以下改過才存 0 以下,箱子和田也在;加深以前的存檔 0 以上原封不動
#[test]
fn deep_world_digs_saves_and_upgrades_old_chunks() {
    let g = terrain::Gen::new(SEED);
    let cp = (3, -4);
    let mut w = World::default();
    w.chunks.insert(cp, g.generate(cp));
    let (x, z) = (3 * CW + 2, -4 * CW + 7);
    assert_eq!((w.get(x, Y0 - 1, z), w.get(x, CH, z)), (crate::world::OUTSIDE, AIR));
    // 0 以上改了:還是只存 0 以上
    w.set(x, 50, z, PLANK);
    let old = save::encode(&w.chunks[&cp]);
    assert!(old.starts_with(b"VXC5"));
    let dir = temp_saves("deep");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(save::chunk_path(&dir, cp), &old).unwrap();
    let up = save::load(&dir, &g, cp);
    assert_eq!(up.blocks, w.chunks[&cp].blocks, "舊存檔:0 以上照舊,0 以下照種子補");
    // 往下挖:0 和 −63 挖得掉,−64 挖不掉
    assert_ne!(edit::break_block(&mut w, [x, 0, z]), AIR);
    assert_ne!(edit::break_block(&mut w, [x, Y0 + 1, z]), AIR);
    assert_eq!(edit::break_block(&mut w, [x, Y0, z]), AIR);
    w.set(x, -40, z, CHEST0);
    w.chest_mut(x, -40, z).unwrap()[3] = Slot::new(TORCH as Id, 5);
    w.set(x, -50, z, FARM);
    w.set_farm_v(x, -50, z, 7.0);
    let bytes = save::encode(&w.chunks[&cp]);
    assert!(bytes.starts_with(b"VXC6"));
    let back = save::decode(&bytes).unwrap();
    let c = &w.chunks[&cp];
    assert!(!back.shallow && back.blocks == c.blocks && back.chests == c.chests && back.farm == c.farm);
    println!("只存 0 以上 {} 位元組,0 以下也改過 {} 位元組", old.len(), bytes.len());
    // 上面三格是石頭才算地底下;那裡站得住、水流得下去
    assert!(crate::mobs::underground(&w, x, -30, z));
    std::fs::remove_dir_all(&dir).ok();
}

/// 緋緋色金礦:只在 −32 以下、有一定的量,要翠玉鎬才挖得動,做得出最高一級的鎬和刀
#[test]
fn hihi_ore_is_deep_and_makes_the_best_tools() {
    let g = terrain::Gen::new(crate::SEED);
    let (mut n, mut seen, mut jade, mut old_jade) = (0, 0, 0, 0);
    for k in 0..100 {
        let c = g.generate((k % 10 + 20, k / 10 - 5));
        for (i, &b) in c.blocks.iter().enumerate() {
            let (x, y, z) = Chunk::cell(i);
            jade += (b == DIAMOND) as i32;
            old_jade += (b == DIAMOND && y >= 0) as i32;
            if b != HIHI {
                continue;
            }
            assert!(y < -32, "y = {y} 不該有緋緋色金礦");
            n += 1;
            let air = |x: i32, y: i32, z: i32| (0..CW).contains(&x) && (0..CW).contains(&z) && y >= Y0 && c.get(x, y, z) == AIR;
            seen += (air(x + 1, y, z) || air(x - 1, y, z) || air(x, y + 1, z) || air(x, y - 1, z) || air(x, y, z + 1) || air(x, y, z - 1)) as i32;
        }
    }
    println!("100 個區塊:緋緋色金礦 {n} 個,露在洞穴牆上的 {seen} 個;翠玉礦 {jade} 個(0 以上 {old_jade} 個)");
    assert!((600..1800).contains(&n) && seen > 10);
    assert!((1.7..2.3).contains(&(jade as f32 / old_jade as f32)), "加深後翠玉礦大約是以前的兩倍,太多的話龍蛋會變得很常見");
    assert!(items::tier_hint(HIHI, 112).is_some() && items::tier_hint(HIHI, 113).is_none());
    assert_eq!(items::drop_of(HIHI), items::HIHI_ITEM);
    // 每樣東西的說明都寫得出來(工具的等級是查表的)
    for id in items::all() {
        let _ = items::how(id);
    }
    assert!(items::how(114).contains("最快") && !items::how(items::HIHI_ITEM).is_empty());
    for (id, k) in [(114, 3), (124, 2)] {
        let r = items::RECIPES.iter().find(|r| r.out.0 == id).expect("合得出來");
        assert_eq!(r.ins[0], (items::HIHI_ITEM, k));
        let (new, old) = (items::info(id), items::info(id - 1));
        assert!(new.dmg > old.dmg && new.spd > old.spd);
        println!("{} 傷害 {}、速度 {};{} 傷害 {}、速度 {}", new.name, new.dmg, new.spd, old.name, old.dmg, old.spd);
    }
}

/// 地底湖:水不會漏、到處都兩格深以上、岸邊站得住、跟洞穴連著、多常見
#[test]
fn underground_lakes_hold_water_and_open_into_caves() {
    let g = terrain::Gen::new(crate::SEED);
    let all = g.lakes(0, 0, 260);
    println!("260 格內 {} 座地底湖,最近的 {:?}", all.len(), all[0]);
    assert!(all.len() >= 6 && (all[0].x as f32).hypot(all[0].z as f32) < 160.0);
    let mut open = 0;
    for l in all.iter().take(8) {
        let (cx, cz) = (l.x.div_euclid(CW), l.z.div_euclid(CW));
        let mut w = World::default();
        for z in cz - 3..=cz + 3 {
            for x in cx - 3..=cx + 3 {
                w.chunks.insert((x, z), g.generate((x, z)));
            }
        }
        let (mut water, mut shore, mut dry) = (0, 0, std::collections::HashSet::new());
        for z in l.z - 20..=l.z + 20 {
            for x in l.x - 20..=l.x + 20 {
                for y in Y0..0 {
                    if w.get(x, y, z) != WATER {
                        continue;
                    }
                    water += 1;
                    for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
                        let b = w.get(x + dx, y + dy, z + dz);
                        assert!(b == WATER || solid(b), "{l:?} 的水 {:?} 旁邊是空的,會漏", (x, y, z));
                    }
                    if y == l.level {
                        assert!(w.get(x, y - 1, z) == WATER && w.get(x, y + 1, z) == AIR && w.get(x, y + 2, z) == AIR, "水面 {x} {z}");
                    }
                }
                let y = l.level + 1;
                if w.get(x, y, z) == AIR && w.get(x, y + 1, z) == AIR && solid(w.get(x, y - 1, z)) {
                    shore += 1;
                    dry.insert((x, y, z));
                }
            }
        }
        assert!(water > 150 && shore > 60, "{l:?} 水 {water} 岸 {shore}");
        // 從岸邊沿著空的地方走出去,走得到湖外面 12 格以上就是跟洞穴連著
        let first = *dry.iter().next().unwrap();
        let mut seen = std::collections::HashSet::from([first]);
        let mut q = vec![first];
        while let Some((x, y, z)) = q.pop() {
            if ((x - l.x) as f32).hypot((z - l.z) as f32) > l.r + 12.0 {
                open += 1;
                break;
            }
            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                let p = (x + dx, y + dy, z + dz);
                if p.1 < 0 && w.get(p.0, p.1, p.2) == AIR && seen.insert(p) {
                    q.push(p);
                }
            }
        }
    }
    println!("最近 {} 座有 {open} 座跟洞穴連著", all.len().min(8));
    assert!(open == all.len().min(8));
}

/// 魚圖鑑:釣到哪種記哪種;存得回來;以前的存檔從空的開始、成就還在;兩份存檔合起來取多的
#[test]
fn fish_dex_counts_and_saves() {
    use crate::fish::{FISH, deep, when};
    use crate::prog::{ACH, Ev, Prog};
    let mut p = Prog::new();
    for (k, n) in [(0, 3), (8, 1), (12, 2)] {
        for _ in 0..n {
            p.note(Ev::Fish(k));
        }
    }
    p.note(Ev::Fish(99)); // 沒有這種魚:不算,也不會壞
    p.got[0] = 4;
    assert_eq!((p.fish[0], p.fish[8], p.fish[12], p.fish.iter().sum::<u32>()), (3, 1, 2, 6));
    let t = p.to_text();
    let back = Prog::from_text(&t);
    assert_eq!((back.fish, &back.got), (p.fish, &p.got));
    assert!(ACH.iter().all(|a| a.id != "fish"), "跟圖鑑那行同名會讀錯");
    let old: String = t.lines().filter(|l| !l.starts_with("fish ")).map(|l| format!("{l}\n")).collect();
    let o = Prog::from_text(&old);
    assert_eq!((o.fish, o.got[0]), ([0; FISH.len()], 4), "以前的存檔");
    assert_eq!(Prog::from_text("prog1\n\n\n\nfish 7 x -3\n").fish[..3], [7, 0, 0], "壞掉的字跳過、負的當 0");
    let mut b = Prog::new();
    b.fish[0] = 1;
    b.fish[5] = 9;
    let m = crate::websave::merge(&p, &b);
    assert_eq!((m.fish[0], m.fish[5], m.fish[12]), (3, 9, 2));
    assert_eq!((0..FISH.len()).filter(|k| deep(*k)).collect::<Vec<_>>(), [9, 10, 11, 12]);
    assert!((0..FISH.len()).all(|k| !when(k).is_empty() && crate::fish::how(k).starts_with(&when(k))));
}

/// 漁夫:釣魚加交材料一級一級升釣竿、每天的小事、賣魚餌;升過幾級存得住
#[test]
fn fisher_upgrades_rods_and_sells_bait() {
    use crate::prog::Ev;
    use crate::village::{FISHER, NPCS, Now, Quests, def, talk};
    let w = Now { day: 3, found: &[], peace: true, reg: 0, tamed_kinds: 0 };
    let mut q = Quests::default();
    let hint = |_: usize| String::new();
    for t in 0..3usize {
        let id = format!("f{t}");
        assert_eq!(q.offer(FISHER, &w), id);
        assert!(q.accept(&id).is_some());
        assert!(q.offer(FISHER, &w).starts_with("d4_"), "升級的事接了,還是可以做今天的小事");
        let d = def(&id).unwrap();
        assert_eq!((d.npc, d.r.2, d.r.3), (FISHER, items::ROD + 1 + t as Id, 1));
        // 第三級只算地底湖釣到的
        q.note(Ev::Fish(0), 1);
        assert_eq!(q.list[0].n, (t < 2) as u32);
        for _ in 0..12 {
            q.note(Ev::Fish(9), 1);
        }
        assert_eq!(q.list[0].step, 1);
        let crate::village::Need::Give(mat) = d.st[1].need else { panic!() };
        assert!(q.hand_in(&id, 3, &|_| 0).is_none(), "材料不夠");
        assert_eq!(Quests::from_text(&q.to_text()), q);
        let (give, _) = q.hand_in(&id, 3, &|i| if i == mat { 9 } else { 0 }).unwrap();
        assert_eq!(give, Some((mat, d.st[1].n)));
        assert_eq!(q.rod, t + 1);
    }
    assert_eq!(Quests::from_text(&q.to_text()).rod, 3);
    assert!(q.offer(FISHER, &w).starts_with("d4_"), "升完了剩每天的小事,而且升級不算今天的事");
    let old = "quest1\n1\n3 - -\nd1_harv_-1_10 0 4\ngift\n";
    let o = Quests::from_text(old);
    assert!(o.rod == 0 && o.day[1] == Some(3) && o.day[FISHER].is_none() && o.gift && o.list.len() == 1, "以前的存檔");
    let (say, cards) = talk(&q, FISHER, &w, false, true, &|_| 0, &hint);
    let shop: Vec<_> = cards.iter().filter(|c| c.act == 'b').map(|c| c.title.as_str()).collect();
    assert_eq!(shop, ["釣竿", "蚯蚓 ×5", "螢光餌 ×5"]);
    println!("{}:{say}\n{}", NPCS[FISHER].n, cards.iter().map(|c| format!("{} | {} | {} | {}", c.title, c.steps.join(","), c.reward, c.verb)).collect::<Vec<_>>().join("\n"));
    // 餌和釣竿:少見的魚真的變多
    use crate::fish::{self, FISH, Spot};
    let s = Spot { season: 0, night: false, rain: false, region: 0, deep: true };
    let part = |rare: f32| (0..4000).filter(|&i| FISH[fish::pick(s, rare, i as f32 / 4000.0)].p == 300).count() as f32 / 40.0;
    println!("地底湖釣到夜光龍魚:普通 {:.1}%,螢光餌 {:.1}%,加上緋緋色金釣竿 {:.1}%", part(1.0), part(3.0), part(9.0));
    assert!(part(3.0) > part(1.0) * 2.0 && part(9.0) < 25.0);
    assert!((0..4000).all(|i| fish::pick(s, 1.0, i as f32 / 4000.0) >= 9), "地底湖只有地底的魚");
}

/// 地底有多少洞、連不連得起來、洞口多常見、走不走得到
#[test]
fn caves_connect_and_holes_reach_them() {
    let g = terrain::Gen::new(crate::SEED);
    let r = 16;
    let mut w = World::default();
    for cz in -r..=r {
        for cx in -r..=r {
            w.chunks.insert((cx, cz), g.generate((cx, cz)));
        }
    }
    let n = (2 * r + 1) * CW;
    let air = |x: i32, y: i32, z: i32| y < 0 && w.get(x, y, z) == AIR;
    // 每塊洞穴有多大
    let mut seen = std::collections::HashSet::new();
    let (mut total, mut best) = (0usize, std::collections::HashSet::new());
    for (&cp, c) in &w.chunks {
        for (i, &b) in c.blocks.iter().enumerate() {
            let (x, y, z) = Chunk::cell(i);
            let p = (cp.0 * CW + x, y, cp.1 * CW + z);
            if b != AIR || y >= 0 || !seen.insert(p) {
                continue;
            }
            let mut part = std::collections::HashSet::from([p]);
            let mut q = vec![p];
            while let Some((x, y, z)) = q.pop() {
                for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                    let p = (x + dx, y + dy, z + dz);
                    if air(p.0, p.1, p.2) && seen.insert(p) {
                        part.insert(p);
                        q.push(p);
                    }
                }
            }
            total += part.len();
            if part.len() > best.len() {
                best = part;
            }
        }
    }
    let share = total as f32 / (n * n * -Y0) as f32;
    let main = best.len() as f32 / total as f32;
    // 洞口:從地面用走的(每次上下 1 格,回得來)走到最大的那片洞穴
    let holes: Vec<_> = w.chunks.keys().copied().filter(|&cp| g.hole(cp).is_some()).collect();
    let mut near = f32::MAX;
    for &cp in &holes {
        near = near.min((cp.0 as f32 * 16.0 + 8.0).hypot(cp.1 as f32 * 16.0 + 8.0));
        let cells = g.hole(cp).unwrap();
        assert!(cells.iter().all(|p| (1..CW - 1).contains(&p.0) && (1..CW - 1).contains(&p.2)), "洞口整個在一個區塊裡,邊上留一格牆");
        let ok = |x: i32, y: i32, z: i32| solid(w.get(x, y - 1, z)) && !solid(w.get(x, y, z)) && !solid(w.get(x, y + 1, z));
        // 從區塊角落的地面開始走
        let (x, z) = (cp.0 * CW, cp.1 * CW);
        let start = (x, g.height_g(x + terrain::OFF, z + terrain::OFF) + 1, z);
        let mut seen = std::collections::HashMap::from([(start, start)]);
        let mut q = std::collections::VecDeque::from([start]);
        let mut got = None;
        while let Some((x, y, z)) = q.pop_front() {
            if best.contains(&(x, y, z)) {
                got = Some((x, y, z));
                break;
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                for dy in [1, 0, -1] {
                    let p = (x + dx, y + dy, z + dz);
                    let head = match dy {
                        1 => !solid(w.get(x, y + 2, z)),
                        -1 => !solid(w.get(p.0, y + 1, p.2)),
                        _ => true,
                    };
                    if (p.0 - cp.0 * CW - 8).abs() < 24 && (p.2 - cp.1 * CW - 8).abs() < 24 && ok(p.0, p.1, p.2) && head && !seen.contains_key(&p) {
                        seen.insert(p, (x, y, z));
                        q.push_back(p);
                    }
                }
            }
        }
        let low = seen.keys().map(|p| p.1).min().unwrap();
        let min = cells.iter().map(|p| p.1).min().unwrap();
        let Some(end) = got else { panic!("洞口 {cp:?} 走不到洞穴:走到最低 {low},通道最低 {min}") };
        // 用玩家的物理真的走下去,再走上來
        let mut way = vec![end];
        while *way.last().unwrap() != start {
            way.push(seen[way.last().unwrap()]);
        }
        way.reverse();
        let mut p = Player::new([start.0 as f32 + 0.5, start.1 as f32, start.2 as f32 + 0.5]);
        let back: Vec<_> = way.iter().rev().copied().collect();
        for t in way.iter().chain(&back) {
            let mut n = 0;
            loop {
                let (dx, dz) = (t.0 as f32 + 0.5 - p.pos[0], t.2 as f32 + 0.5 - p.pos[2]);
                if dx.hypot(dz) < 0.3 && (p.pos[1] - t.1 as f32).abs() < 0.1 {
                    break;
                }
                if t.1 as f32 > p.pos[1] + 0.1 {
                    physics::jump(&w, &mut p);
                }
                assert_eq!(physics::step(&w, &mut p, 0.02, dx.atan2(dz), 0.0, 1.0, 4.3, 0.0), 0, "不會摔傷");
                n += 1;
                assert!(n < 500, "洞口 {cp:?} 卡在 {:?},要去 {t:?}", p.pos);
            }
        }
    }
    println!("洞口 {:?}", holes.iter().map(|c| (c.0 * CW + 8, c.1 * CW + 8)).collect::<Vec<_>>());
    println!("0 以下 {:.1}% 是洞,最大一片佔 {:.1}%;{n}×{n} 格有 {} 個洞口,最近的離出生點 {near:.0} 格", share * 100.0, main * 100.0, holes.len());
    assert!((0.04..0.12).contains(&share) && main > 0.9 && !holes.is_empty());
}

#[test]
fn mesh_only_draws_exposed_faces() {
    let mut w = flat_world(1, -1);
    assert_eq!(quads(&w, (0, 0)), (256, 0), "平地只有上面,世界最底下那面不畫");
    w.set(5, 10, 5, STONE);
    assert_eq!(quads(&w, (0, 0)), (256 + 6, 0));
    w.set(6, 10, 5, STONE);
    assert_eq!(quads(&w, (0, 0)), (256 + 10, 0), "相鄰兩塊中間那兩面不畫");
    w.set(5, 12, 5, GLASS);
    assert_eq!(quads(&w, (0, 0)), (256 + 10, 6), "玻璃放半透明的網格");
}

#[test]
fn mesh_hides_border_until_neighbor_loads() {
    let mut w = World::default();
    w.chunks.insert((0, 0), Chunk::empty());
    w.set(0, 10, 5, STONE); // 貼著 x = 0 的邊
    assert_eq!(quads(&w, (0, 0)).0, 5, "鄰居沒載入,朝外那面先不畫");
    w.chunks.insert((-1, 0), Chunk::empty());
    assert_eq!(quads(&w, (0, 0)).0, 6);
}

#[test]
fn set_marks_chunks_to_remesh() {
    let mut w = flat_world(1, 5);
    w.remesh.clear();
    w.set(15, 5, 3, DIRT); // 石頭換泥土:光不變
    let mut v: Vec<_> = w.remesh.drain().collect();
    v.sort();
    assert_eq!(v, vec![(0, 0), (1, 0)], "貼邊只叫旁邊那個");
    w.set(8, 20, 8, TORCH);
    assert_eq!(w.remesh.len(), 9, "改到光:周圍九個都重畫");
    assert!(w.chunks[&(0, 0)].dirty);
}

#[test]
fn torch_light_spreads_and_walls_stop_it() {
    let mut w = flat_world(1, 5);
    w.set(8, 6, 8, TORCH);
    for z in 0..CW {
        for y in 6..12 {
            w.set(11, y, z, STONE); // 一道牆
        }
    }
    let mut p = Pad::copy(&w, (0, 0));
    p.light();
    assert_eq!(p.torch_at(8, 6, 8), 14.0);
    assert_eq!(p.torch_at(9, 6, 8), 13.0);
    assert_eq!(p.torch_at(8, 9, 8), 11.0);
    assert_eq!(p.torch_at(12, 6, 8), 0.0, "牆後面");
    assert!(p.torch_at(12, 13, 8) > 0.0, "從牆上面繞過去");
    assert_eq!(p.sky_at(8, 7, 8), 255.0);
}

#[test]
fn player_lands_steps_and_walls_stop_it() {
    let mut w = flat_world(1, 5);
    let mut p = Player::new([8.5, 20.0, 8.5]);
    for _ in 0..200 {
        physics::step(&w, &mut p, 0.02, 0.0, 0.0, 0.0, 5.0, 0.0);
    }
    assert!((p.pos[1] - 6.0).abs() < 1e-3, "停在 {}", p.pos[1]);
    assert!(p.on_ground);
    // 前面(+x)放半磚:走得上去
    w.set(10, 6, 8, SLAB_ROOF);
    // a = π/2 朝 +x(網頁版的方向)
    for _ in 0..40 {
        physics::step(&w, &mut p, 0.02, std::f32::consts::FRAC_PI_2, 0.0, 1.0, 5.0, 0.0);
    }
    assert!(p.pos[0] > 10.3, "走過半磚 x={}", p.pos[0]);
    // 一道兩格高的牆:走不過去
    for y in 6..9 {
        for z in 0..CW {
            w.set(13, y, z, STONE);
        }
    }
    for _ in 0..100 {
        physics::step(&w, &mut p, 0.02, std::f32::consts::FRAC_PI_2, 0.0, 1.0, 5.0, 0.0);
    }
    assert!(p.pos[0] <= 13.0 - physics::PW + 1e-3, "卡在牆前 x={}", p.pos[0]);
    assert_eq!(p.vx, 0.0, "撞到牆速度歸零");
}

/// 離原點越遠 f32 誤差越大:平地上不能被當成撞牆,不然速度一直歸零,走路一頓一頓
#[test]
fn walking_speed_is_the_same_far_from_the_origin() {
    for at in [8.5f32, 56.5, 70.5, -70.5, 1000.5] {
        let w = flat_world_at(at.floor() as i32, 1, 5);
        for fps in [60.0f32, 180.0, 360.0] {
            let mut p = Player::new([at, 6.0, at]);
            p.on_ground = true;
            let run = |p: &mut Player, secs: f32| {
                for _ in 0..(secs * fps) as i32 {
                    physics::step(&w, p, 1.0 / fps, 0.9, 0.0, 1.0, 5.0, 0.0);
                }
            };
            run(&mut p, 0.5); // 先加速到全速
            let from = p.pos;
            run(&mut p, 1.0);
            let far = (p.pos[0] - from[0]).hypot(p.pos[2] - from[2]);
            assert!((far - 5.0).abs() < 0.1, "x=z={at}、每秒 {fps} 幀:1 秒走了 {far} 格");
        }
    }
}

/// 貼著牆斜斜地走:不管牆在哪一格都要順順地滑過去,不能被彈到牆頂上
#[test]
fn sliding_along_a_wall_stays_on_the_ground() {
    for bx in [-17, -16, -1, 0, 3, 15] {
        for side in [1.0f32, -1.0] {
            let mut w = flat_world(2, 5);
            for z in -32..48 {
                for y in 6..8 {
                    w.set(bx, y, z, STONE);
                }
            }
            let mut p = Player::new([bx as f32 + 0.5 + side, 6.0, 0.5]);
            let a = (-side).atan2(1.0);
            for _ in 0..200 {
                let z = p.pos[2];
                physics::step(&w, &mut p, 0.01, a, 0.0, 1.0, 5.0, 0.0);
                let dz = p.pos[2] - z;
                assert!((0.0..0.1).contains(&dz), "牆在 x={bx}、人在 {side} 那邊:一步走了 {dz}");
                assert_eq!(p.pos[1], 6.0, "牆在 x={bx}、人在 {side} 那邊:離開地面");
            }
            assert!(p.pos[2] > 6.0, "牆在 x={bx}、人在 {side} 那邊:只走到 z={}", p.pos[2]);
        }
    }
}

#[test]
fn walking_up_a_roof_slope() {
    let mut w = flat_world(1, 5);
    // 往 +x 升高的陡斜坡,後面接一整格
    w.set(10, 6, 8, slope_id(0, 0, 0));
    w.set(11, 6, 8, STONE);
    let mut p = Player::new([8.5, 6.0, 8.5]);
    p.on_ground = true;
    let mut top = 0f32;
    for _ in 0..50 {
        physics::step(&w, &mut p, 0.02, std::f32::consts::FRAC_PI_2, 0.0, 1.0, 5.0, 0.0);
        if p.pos[0] > 11.4 && p.pos[0] < 11.6 {
            top = top.max(p.pos[1]);
        }
    }
    assert!((top - 7.0).abs() < 1e-3, "沿斜坡走到方塊上面 y={top}");
}

#[test]
fn target_sees_only_the_solid_part_of_a_slab() {
    let mut w = flat_world(1, 5);
    w.set(5, 6, 5, SLAB_ROOF);
    // 從旁邊平平看過去,高度 6.7 是半磚上面的空氣:打到後面的牆
    w.set(8, 6, 5, STONE);
    let hit = physics::target(&w, [2.5, 6.7, 5.5], [1.0, 0.0, 0.0], false).unwrap();
    assert_eq!(hit.block, [8, 6, 5]);
    let hit = physics::target(&w, [2.5, 6.3, 5.5], [1.0, 0.0, 0.0], false).unwrap();
    assert_eq!(hit.block, [5, 6, 5]);
    // 往下看:打到半磚的頂面,法線朝上
    let hit = physics::target(&w, [5.5, 9.0, 5.5], [0.0, -1.0, 0.0], false).unwrap();
    assert_eq!(hit.block, [5, 6, 5]);
    assert!((hit.p[1] - 6.5).abs() < 1e-4 && hit.n[1] > 0.99);
    assert!(physics::target(&w, [3.5, 20.0, 3.5], [0.0, -1.0, 0.0], false).is_none(), "7 格外打不到");
}

#[test]
fn water_spreads_four_and_dries_up() {
    let mut w = flat_world(2, 5);
    w.set(8, 6, 8, WATER);
    settle(&mut w, 10.0);
    assert_eq!(w.get(12, 6, 8), WATER, "流 4 格");
    assert_eq!(w.get(13, 6, 8), AIR, "第 5 格沒有");
    assert_eq!(w.flow((12, 6, 8)), 4);
    w.set(8, 6, 8, AIR);
    settle(&mut w, 10.0);
    let left: usize = (0..CW).flat_map(|z| (0..CW).map(move |x| (x, z))).filter(|&(x, z)| w.get(x, 6, z) == WATER).count();
    assert_eq!(left, 0, "源頭拿掉就乾了");
}

#[test]
fn lava_meets_water_and_sand_falls() {
    let mut w = flat_world(1, 5);
    w.set(4, 6, 4, LAVA);
    w.set(6, 6, 4, WATER);
    settle(&mut w, 4.0);
    let basalt = (0..CW).flat_map(|z| (0..CW).map(move |x| (x, z))).filter(|&(x, z)| w.get(x, 6, z) == BASALT).count();
    assert!(basalt > 0, "岩漿碰到水變火山岩");
    w.set(10, 12, 10, SAND);
    settle(&mut w, 1.0);
    assert_eq!(w.get(10, 6, 10), SAND, "沙子掉到地上");
    assert_eq!(w.get(10, 12, 10), AIR);
}

#[test]
fn cutting_bamboo_fells_everything_above() {
    let mut w = flat_world(1, 5);
    for y in 6..14 {
        w.set(4, y, 4, BAMBOO);
        w.set(5, y, 4, BAMBOO);
    }
    w.set(4, 14, 4, STONE);
    w.set(4, 15, 4, BAMBOO);
    assert_eq!(edit::break_block(&mut w, [4, 8, 4]), BAMBOO);
    let cut = edit::fell_bamboo(&mut w, [4, 8, 4]);
    assert_eq!(cut, (9..14).map(|y| [4, y, 4]).collect::<Vec<_>>(), "上面五節都斷");
    assert!((8..14).all(|y| w.get(4, y, 4) == AIR), "沒有浮在空中的");
    assert!((6..8).all(|y| w.get(4, y, 4) == BAMBOO), "下面的留著");
    assert!((6..14).all(|y| w.get(5, y, 4) == BAMBOO), "旁邊那根不動");
    assert_eq!((w.get(4, 14, 4), w.get(4, 15, 4)), (STONE, BAMBOO), "沒連著的不動");
    // 挖掉底下的地面:整根倒
    w.set(5, 5, 4, DIRT);
    assert_eq!(edit::break_block(&mut w, [5, 5, 4]), DIRT);
    assert_eq!(edit::fell_bamboo(&mut w, [5, 5, 4]).len(), 8, "整根都斷");
    assert!((6..14).all(|y| w.get(5, y, 4) == AIR));
    // 每一節都掉一個,落地後一個不少
    let mut dd = Drops::default();
    for q in cut {
        dd.spill(q, &[Slot::new(BAMBOO as Id, 1)]);
    }
    let mut d = crate::drops::Pile::alone(&mut dd);
    for _ in 0..400 {
        d.tick(&w, 0.02, None, &mut Bag::default(), |_, _| true);
    }
    assert_eq!(d.list.iter().map(|d| d.s.n).sum::<u16>(), 5);
    assert!(d.list.iter().all(|d| d.rest && d.p[1] < 9.0), "都掉下來了");
}

#[test]
fn slopes_at_right_angles_make_a_corner() {
    let mut w = flat_world(1, 5);
    let p = Player::new([0.5, 6.0, 0.5]);
    let hit = |x: i32, z: i32| physics::RayHit { block: [x, 5, z], prev: [x, 6, z], n: [0.0, 1.0, 0.0], p: [x as f32 + 0.5, 6.0, z as f32 + 0.5] };
    // 往 +x 升高的一排,再在它高的那邊放一塊往 +z 升高的:前一塊變成屋脊角
    edit::place(&mut w, &p, &hit(8, 8), slope_id(0, 0, 0), [1.0, 0.0, 0.0]);
    edit::place(&mut w, &p, &hit(9, 8), slope_id(0, 0, 0), [0.0, 0.0, 1.0]);
    let a = w.get(8, 6, 8);
    assert!(is_slope(a) && slope_kind(a) != 0, "變成角:{}", a);
    edit::break_block(&mut w, [9, 6, 8]);
    assert_eq!(w.get(8, 6, 8), slope_id(0, 0, 0), "拿掉旁邊那塊就變回直的");
}

/// 量數字:`cargo test measure -- --nocapture`
#[test]
fn measure() {
    let icons = crate::icons::make(&crate::textures::make());
    let px: usize = icons.values().map(|i| i.rgba.len()).sum();
    println!("物品 {} 種,合成表 {} 條,圖示 {} 張共 {} 位元組", crate::items::all().len(), crate::items::RECIPES.len(), icons.len(), px);
    let r = 8;
    let g = terrain::Gen::new(SEED);
    let start = std::time::Instant::now();
    let mut w = World::default();
    for cz in -r..=r {
        for cx in -r..=r {
            if cx * cx + cz * cz <= r * r {
                w.chunks.insert((cx, cz), g.generate((cx, cz)));
            }
        }
    }
    let gen_t = start.elapsed();
    let n = w.chunks.len();
    let cps: Vec<_> = w.chunks.keys().copied().collect();
    let start = std::time::Instant::now();
    let pads: Vec<Pad> = cps.iter().map(|&cp| Pad::copy(&w, cp)).collect();
    let copy_t = start.elapsed();
    let start = std::time::Instant::now();
    let (mut tris, mut deep) = (0, 0);
    for mut p in pads {
        p.light();
        let m = mesh::build(&p);
        tris += (m.solid.idx.len() + m.blend.idx.len()) / 3;
        deep += m.deep.idx.len() / 3;
    }
    let mesh_t = start.elapsed();
    let sizes: Vec<usize> = w.chunks.values().map(|c| save::encode(c).len()).collect();
    let max = *sizes.iter().max().unwrap();
    let avg = sizes.iter().sum::<usize>() / sizes.len();
    println!("視距 {r}:{n} 個區塊");
    println!("生成 {:?}(每個 {:?})", gen_t, gen_t / n as u32);
    println!("抄周圍(主執行緒){:?}(每個 {:?})", copy_t, copy_t / n as u32);
    println!("光 + 網格(背景){:?}(每個 {:?}),地面以上 {tris} 個三角形、地底 {deep} 個", mesh_t, mesh_t / n as u32);
    println!("一個區塊原始 {} 位元組 × 2,壓縮後平均 {avg}、最大 {max}", CHUNK_LEN);
}

// ---- 第 2 段:物品 ----

use crate::drops::Drops;
use crate::items::{self, Area, Bag, Id, Slot};

#[test]
fn bag_give_take_split_drag() {
    let mut b = Bag::default();
    let stone = STONE as Id;
    assert_eq!(b.give(stone, 150, 0), 0);
    assert_eq!(b.count(stone), 150);
    assert_eq!(b.s[0].n, items::max_stack(stone), "先疊滿第一格");
    assert!(b.take(stone, 140));
    assert_eq!(b.count(stone), 10);
    assert!(!b.take(stone, 11), "不夠就不扣");
    assert_eq!(b.count(stone), 10);
    let to = b.split(b.s.iter().position(|s| s.id == stone).unwrap(), None).unwrap();
    assert_eq!(b.count(stone), 10, "分一半不會變多變少");
    assert_eq!(b.s[to].n, 5);
    b.drag(to, items::BAG - 1);
    assert_eq!(b.s[items::BAG - 1].n, 5);
    // 塞滿:每格都放不同的東西,再給就回傳放不下的數量
    let mut f = Bag::default();
    let ids: Vec<Id> = items::all().into_iter().filter(|&i| items::max_stack(i) > 1).take(items::BAG).collect();
    assert_eq!(ids.len(), items::BAG);
    for &i in &ids {
        f.give(i, items::max_stack(i), 0);
    }
    assert_eq!(f.give(items::STICK, 3, 0), 3, "背包滿了,三根都放不下");
}

#[test]
fn every_recipe_crafts_and_every_item_has_an_icon() {
    for r in items::RECIPES.iter() {
        let mut b = Bag::default();
        for &(id, n) in &r.ins {
            b.give(id, n, 0);
        }
        assert!(items::can_craft(&b, r), "{}", items::recipe_title(r));
        assert_eq!(items::craft(&mut b, r, 0), Some(0));
        assert_eq!(b.count(r.out.0), r.out.1 as u32, "{}", items::recipe_title(r));
        for &(id, _) in &r.ins {
            if id != r.out.0 {
                assert_eq!(b.count(id), 0, "材料要扣掉");
            }
        }
        assert_eq!(items::craft(&mut b, r, 0).filter(|_| r.ins.iter().all(|&(i, _)| i != r.out.0)), None);
    }
    let icons = crate::icons::make(&crate::textures::make());
    for id in items::all() {
        let ic = icons.get(&id).unwrap_or_else(|| panic!("{} 沒有圖示", items::name(id)));
        assert_eq!(ic.rgba.len() as u32, ic.size * ic.size * 4);
        assert!(ic.rgba.chunks(4).any(|p| p[3] > 0), "{} 的圖示是空的", items::name(id));
    }
}

#[test]
fn chest_put_all_then_take_all_restores_the_bag() {
    let (dirt, torch, sword) = (DIRT as Id, TORCH as Id, crate::gear::id(0, 0));
    let mut bag = Bag::default();
    bag.s[0] = Slot::new(dirt, 10);
    bag.s[3] = Slot::new(torch, 5);
    bag.s[5] = Slot { id: sword, n: 1, g: 7 };
    bag.s[9] = Slot { id: sword, n: 1, g: 8 };
    bag.s[12] = Slot::new(dirt, 20); // 同樣的東西分兩格
    bag.s[23] = Slot::new(STONE as Id, 3);
    let before = bag.clone();
    let mut chest = [Slot::EMPTY; items::CHEST_SLOTS];
    chest[0] = Slot::new(SAND as Id, 4); // 箱子裡本來就有的
    let home = items::chest_home(&bag, None);
    assert!(!items::chest_put_all(&mut bag, &mut chest));
    assert!(bag.s.iter().all(|q| q.is_empty()), "快捷欄也放進去");
    // 再按一次(背包是空的)不會忘記
    let home = items::chest_home(&bag, Some(home));
    assert!(!items::chest_take_all(&mut bag, &mut chest, Some(&home)));
    assert!(chest.iter().all(|q| q.is_empty()));
    for j in (0..items::BAG).filter(|&j| !before.s[j].is_empty()) {
        assert_eq!(bag.s[j], before.s[j], "第 {j} 格回到原位");
    }
    assert_eq!(bag.count(SAND as Id), 4, "箱子原本的也拿出來");

    // 原位被別的東西佔了:放別格,一個不少
    let mut bag = before.clone();
    let home = items::chest_home(&bag, None);
    items::chest_put_all(&mut bag, &mut chest);
    bag.s[3] = Slot::new(WOOD as Id, 1);
    assert!(!items::chest_take_all(&mut bag, &mut chest, Some(&home)));
    assert_eq!(bag.s[3], Slot::new(WOOD as Id, 1));
    assert_eq!((bag.count(torch), bag.count(dirt)), (5, 30));

    // 箱子快滿了:放不下的留在背包,拿回來還是原樣
    let mut bag = before.clone();
    let mut chest = [Slot::new(SAND as Id, items::max_stack(SAND as Id)); items::CHEST_SLOTS];
    chest[0] = Slot::EMPTY;
    let home = items::chest_home(&bag, None);
    assert!(items::chest_put_all(&mut bag, &mut chest), "有些放不進去");
    items::chest_take_all(&mut bag, &mut chest, Some(&home));
    for j in (0..items::BAG).filter(|&j| !before.s[j].is_empty()) {
        assert_eq!(bag.s[j], before.s[j], "第 {j} 格沒變");
    }
}

#[test]
fn chest_moves_and_saves_v3() {
    let mut w = flat_world(1, 10);
    w.set(3, 11, 3, CHEST0);
    let mut bag = Bag::default();
    bag.give(TORCH as Id, 20, 0);
    {
        let c = w.chest_mut(3, 11, 3).expect("是箱子");
        items::chest_tap(&mut bag, c, Area::Bag, 0);
        assert_eq!(c[0], Slot::new(TORCH as Id, 20));
    }
    w.chest_changed(3, 11, 3);
    assert_eq!(bag.count(TORCH as Id), 0);
    assert!(w.chest_mut(3, 12, 3).is_none(), "不是箱子的格子沒有箱子");

    // 存檔:VXC3 帶箱子內容
    let c = &w.chunks[&(0, 0)];
    let back = save::decode(&save::encode(c)).expect("decode v3");
    assert_eq!(back.chests.len(), 1);
    assert_eq!(back.chests.values().next().unwrap()[0], Slot::new(TORCH as Id, 20));

    // 拿回來、全部放回去
    let mut w2 = flat_world(1, 10);
    w2.chunks.insert((0, 0), back);
    let c = w2.chest_mut(3, 11, 3).unwrap();
    assert!(items::chest_take_all(&mut bag, c, None) == false);
    assert_eq!(bag.count(TORCH as Id), 20);
    assert!(c.iter().all(|s| s.is_empty()));
    w2.chest_changed(3, 11, 3);
    assert!(w2.chunks[&(0, 0)].chests.is_empty(), "空箱子不存");

    // 「全部放進箱子」:背包後面的也放
    bag.drag(bag.s.iter().position(|q| q.id == TORCH as Id).unwrap(), 10);
    let c = w2.chest_mut(3, 11, 3).unwrap();
    assert!(!items::chest_put_all(&mut bag, c));
    // 打破箱子:東西拿出來
    w2.chest_changed(3, 11, 3);
    let got = w2.take_chest(3, 11, 3).expect("有東西");
    assert_eq!(got[0], Slot::new(TORCH as Id, 20));
    assert!(w2.take_chest(3, 11, 3).is_none());
}

/// 24 格時代的存檔(VXC4 的箱子、24 行的 bag.txt):東西都在原本的格子,後面多出來的是空的
#[test]
fn saves_from_24_slots_still_load() {
    let mut c = Chunk::empty();
    let (a, b) = (Chunk::idx(12, 1, 2) as u16, Chunk::idx(13, 1, 2) as u16);
    c.blocks[a as usize] = CHEST0;
    c.blocks[b as usize] = CHEST0;
    let full: [Slot; items::CHEST_SLOTS] = std::array::from_fn(|i| Slot::new(TORCH as Id, i as u16 + 1));
    c.chests.insert(a, Box::new(full));
    c.chests.insert(b, Box::new(full));
    let v5 = save::encode(&c);
    assert_eq!(save::decode(&v5).expect("VXC5").chests, c.chests, "30 格存了再讀一樣");
    // 做成 VXC4:每個箱子只留前 24 格(一格 8 bytes;最後 10 bytes 是空的田)
    let one = 2 + items::CHEST_SLOTS * 8;
    let at = v5.len() - 10 - 2 * one;
    let mut v4 = v5[..at].to_vec();
    v4[..4].copy_from_slice(b"VXC4");
    for k in 0..2 {
        v4.extend_from_slice(&v5[at + k * one..at + k * one + 2 + 24 * 8]);
    }
    v4.extend_from_slice(&v5[v5.len() - 10..]);
    let old = save::decode(&v4).expect("VXC4 要讀得到");
    assert_eq!(old.blocks, c.blocks);
    assert_eq!(old.chests.len(), 2);
    for s in old.chests.values() {
        assert_eq!(s[..24], full[..24]);
        assert!(s[24..].iter().all(|q| q.is_empty()));
    }

    let dir = std::env::temp_dir().join(format!("voxel-bag24-{}", std::process::id()));
    let mut b = Bag::default();
    b.s[..24].copy_from_slice(&full[..24]);
    let text: String = save::bag_text(&b).lines().take(24).map(|l| format!("{l}\n")).collect();
    save::save_text(&dir, "bag.txt", &text).unwrap();
    assert_eq!(save::load_bag(&dir), Some(b));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn old_v2_saves_still_load_and_bag_file_roundtrips() {
    let g = terrain::Gen::new(SEED);
    let c = g.generate((0, 0));
    let v4 = save::encode(&c);
    // VXC3:沒有最後的田(數量 2 bytes + 農場時鐘 8 bytes)
    let mut v3 = v4.clone();
    v3.truncate(v4.len() - 10);
    v3[..4].copy_from_slice(b"VXC3");
    let mut back = save::decode(&v3).expect("VXC3 要讀得到");
    g.deepen((0, 0), &mut back);
    assert_eq!(back.blocks, c.blocks);
    // VXC2:再拿掉箱子數量(0 個 = 2 bytes)
    let mut v2 = v4.clone();
    v2.truncate(v4.len() - 12);
    v2[..4].copy_from_slice(b"VXC2");
    let mut back = save::decode(&v2).expect("舊存檔要讀得到");
    g.deepen((0, 0), &mut back);
    assert_eq!(back.blocks, c.blocks);
    assert!(back.chests.is_empty());

    let dir = std::env::temp_dir().join(format!("voxel-bag-{}", std::process::id()));
    let mut b = Bag::new_kit();
    b.give(items::IRON_INGOT, 7, 0);
    save::save_text(&dir, "bag.txt", &save::bag_text(&b)).unwrap();
    assert_eq!(save::load_bag(&dir).unwrap().s, b.s);
    let d = vec![(Slot::new(DIRT as Id, 3), [1.5, 20.25, -4.0])];
    save::save_text(&dir, "drops.txt", &save::drops_text(&d)).unwrap();
    assert_eq!(save::load_drops(&dir), d);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn drops_fall_rest_get_picked_and_burn() {
    use crate::drops::Pile;
    let mut w = flat_world(1, 10);
    let mut dd = Drops::default();
    let mut bag = Bag::default();
    dd.spawn(Slot::new(DIRT as Id, 2), [5.5, 15.0, 5.5], [0.0, 0.0, 0.0], 0.0);
    dd.spawn(Slot::new(DIRT as Id, 3), [5.6, 15.0, 5.4], [0.0, 0.0, 0.0], 0.0);
    let mut d = Pile::alone(&mut dd);
    for _ in 0..200 {
        d.tick(&w, 0.02, None, &mut bag, |_, _| true);
    }
    assert_eq!(d.list.len(), 1, "疊在一起的合成一組");
    let p = d.list[0].p;
    assert!((p[1] - 11.0).abs() < 0.05, "落到地上:y = {}", p[1]);
    assert_eq!(d.list[0].s.n, 5);
    // 走過去撿
    let mut got = 0;
    for _ in 0..200 {
        got += d.tick(&w, 0.02, Some([5.5, 11.0, 6.5]), &mut bag, |_, _| true).iter().map(|g| g.n as u32).sum::<u32>();
    }
    assert_eq!(got, 5);
    assert_eq!(bag.count(DIRT as Id), 5);
    assert!(d.list.is_empty());
    drop(d);
    // 掉進岩漿燒掉(新掉的下一次借的時候才在排裡)
    w.set(8, 11, 8, LAVA);
    dd.spawn(Slot::new(DIRT as Id, 1), [8.5, 13.0, 8.5], [0.0, 0.0, 0.0], 0.0);
    let mut d = Pile::alone(&mut dd);
    assert_eq!(d.list.len(), 1);
    for _ in 0..200 {
        d.tick(&w, 0.02, None, &mut bag, |_, _| true);
    }
    assert!(d.list.is_empty(), "岩漿燒掉");
}

// ---- 第 3 階段:戰鬥 ----

use crate::mobs::{self, Env, Health, KINDS, Mobs, Out};

fn env<'a>(w: &'a World, day: bool, creative: bool, torch: &'a dyn Fn(i32, i32, i32) -> u8) -> Env<'a> {
    static REGION: fn(i32, i32) -> u8 = |_, _| 0;
    static NO: fn(f32, f32, f32) -> bool = |_, _, _| false;
    Env {
        world: w,
        dayf: if day { 1.0 } else { 0.0 },
        sun_el: if day { 1.0 } else { -1.0 },
        sun: [0.0, 1.0, 0.0],
        torch,
        region: &REGION,
        creative,
        no_spawn: &NO,
        others: &[],
        watchers: &[],
        sight: mobs::SIGHT,
        more: 1.0,
        parade: false,
        level: &mobs::LEVELS[2],
        strikes: &[],
    }
}

fn dark(_: i32, _: i32, _: i32) -> u8 {
    0
}

/// 地面上第一隻不射箭的怪物
fn melee_kind() -> usize {
    KINDS.iter().position(|k| k.shoot == 0).unwrap()
}

fn run(m: &mut mobs::Herd, e: &Env, me: &mut Player, hp: &mut Health, secs: f32) -> Out {
    let mut out = Out::default();
    let mut t = 0.0;
    while t < secs {
        physics::step(e.world, me, 0.02, 0.0, 0.0, 0.0, 4.3, 0.0);
        m.tick(e, me, hp, 0.02, &mut out);
        t += 0.02;
    }
    out
}

#[test]
fn mobs_chase_and_hit_you() {
    let w = flat_world(2, 10);
    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(1);
    let mut m = mobs::Herd::alone(&mut mm);
    let k = melee_kind();
    m.add(k, [14.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    run(&mut m, &e, &mut me, &mut hp, 6.0);
    let mb = m.list.iter().find(|x| x.k == k).unwrap();
    let d = (mb.x - me.pos[0]).hypot(mb.z - me.pos[2]);
    assert!(d < 2.5, "追過來了:距離 {d}");
    assert!(hp.hp < mobs::HP_MAX, "被打到:血 {}", hp.hp);
    // 飛行中(先當成創造模式)不會被打
    let e2 = env(&w, false, true, &dark);
    let mut hp2 = Health::default();
    run(&mut m, &e2, &mut me, &mut hp2, 3.0);
    assert_eq!(hp2.hp, mobs::HP_MAX);
}

/// 離原點越遠 f32 誤差越大:怪物和召喚的動物走平地不能被當成撞牆、一直亂跳;真的有牆還是要跳過去
#[test]
fn mobs_and_allies_only_jump_at_real_walls_far_from_the_origin() {
    const AT: i32 = 2500;
    let you = [AT as f32 + 0.5, 11.0, AT as f32 + 0.5];
    let from = [you[0] + 10.0, 11.0, you[2] + 3.0];
    for wall in [false, true] {
        let mut w = flat_world_at(AT, 2, 10);
        if wall {
            for z in AT - 30..AT + 30 {
                w.set(AT + 5, 11, z, STONE); // 一格高,整排擋在中間
            }
        }
        // None 是怪物,Some(k) 是第 k 種召喚的動物(白天測,不會有怪物來打擾)
        for who in [None, Some(0), Some(1), Some(2)] {
            for fps in [60.0f32, 180.0] {
                let e = env(&w, who.is_some(), false, &dark);
                let mut mm = Mobs::new(3);
                let mut m = mobs::Herd::alone(&mut mm);
                match who {
                    None => _ = m.add(melee_kind(), from),
                    Some(k) => m.summon(0, k, 1, 99.0, from, 1.0, 1.0, false),
                }
                let mut me = Player::new(you);
                let mut hp = Health::default();
                hp.wall = 999.0; // 盾牆:不會被打倒
                let (mut top, mut d) = (0f32, 0f32);
                for _ in 0..(8.0 * fps) as i32 {
                    m.tick(&e, &mut me, &mut hp, 1.0 / fps, &mut Out::default());
                    let p = match who {
                        None => m.list.iter().find(|x| x.id == 1).map(|x| [x.x, x.y, x.z]),
                        Some(_) => m.allies.first().map(|a| [a.x, a.y, a.z]),
                    };
                    let p = p.expect("還在");
                    top = top.max(p[1]);
                    d = (p[0] - me.pos[0]).hypot(p[2] - me.pos[2]);
                }
                if !wall {
                    let fly = who.map_or(0.0, |k| mobs::ally_body(k).2);
                    let most = 11.0 + if fly > 0.0 { fly + 0.15 } else { 0.001 };
                    assert!(top <= most, "{who:?}、每秒 {fps} 幀:在平地上跳到 {top}");
                }
                assert!(d < 4.5, "{who:?}、每秒 {fps} 幀、有牆 {wall}:沒走過來,離你 {d} 格");
            }
        }
    }
}

#[test]
fn melee_kills_and_drops_cores_and_materials() {
    let k = KINDS.iter().position(|k| k.mat != 0).unwrap();
    let kd = &KINDS[k];
    let mut mm = Mobs::new(7);
    let mut m = mobs::Herd::alone(&mut mm);
    let mut out = Out::default();
    for _ in 0..40 {
        m.add(k, [10.5, 11.0, 8.5]);
        // 第一下沒打死、第二下打死
        assert!(m.melee([8.5, 11.0, 8.5], [1.0, 0.0, 0.0], kd.hp - 1, &mut out));
        assert_eq!(m.list.len(), 1, "還沒打倒");
        assert_eq!(m.list[0].hp, 1);
        assert!(m.melee([8.5, 11.0, 8.5], [1.0, 0.0, 0.0], 5, &mut out));
        assert!(m.list.is_empty(), "打倒了");
    }
    assert_eq!(out.killed.len(), 40);
    assert!(out.core >= kd.core * 40 && out.core <= (kd.core + 1) * 40, "暗核 {}", out.core);
    assert!(out.drops.iter().all(|(id, _)| *id == kd.mat));
    let n = out.drops.len();
    assert!((12..=36).contains(&n), "素材大約六成會掉:{n} / 40");
    // 背對著打不到
    m.add(k, [10.5, 11.0, 8.5]);
    assert!(!m.melee([8.5, 11.0, 8.5], [-1.0, 0.0, 0.0], 99, &mut out));
    // 太遠打不到
    m.list[0].x = 13.0;
    assert!(!m.melee([8.5, 11.0, 8.5], [1.0, 0.0, 0.0], 99, &mut out));
}

#[test]
fn arrows_hit_mobs_and_stop_at_walls() {
    let mut w = flat_world(2, 10);
    let k = KINDS.iter().position(|k| k.hp > 7).unwrap();
    // 創造模式:怪物站著不動,只看箭
    let e = env(&w, false, true, &dark);
    let mut mm = Mobs::new(3);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(k, [16.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    m.shoot(me.pos, [1.0, 0.0, 0.0], 7);
    run(&mut m, &e, &mut me, &mut hp, 1.0);
    assert!(m.arrows.is_empty());
    assert_eq!(m.list[0].hp, KINDS[k].hp - 7, "一箭 7 點");
    // 中間有牆:箭停在牆上
    for y in 11..15 {
        w.set(12, y, 8, STONE);
    }
    let e = env(&w, false, true, &dark);
    m.shoot(me.pos, [1.0, 0.0, 0.0], 7);
    run(&mut m, &e, &mut me, &mut hp, 1.0);
    assert_eq!(m.list[0].hp, KINDS[k].hp - 7, "牆擋住了");
}

#[test]
fn falling_lava_regen_and_respawn() {
    let mut w = flat_world(1, 10);
    // 從 10 格高掉下來會受傷
    let mut me = Player::new([8.5, 21.0, 8.5]);
    let mut hp = Health::default();
    let mut t = 0.0;
    while t < 3.0 {
        let fell = physics::step(&w, &mut me, 0.02, 0.0, 0.0, 0.0, 4.3, 0.0);
        hp.hurt(fell, None, &mut me, false);
        t += 0.02;
    }
    assert!(hp.hp < mobs::HP_MAX && hp.hp > 10, "摔傷:血 {}", hp.hp);
    // 3 格高不會
    let mut me = Player::new([8.5, 14.0, 8.5]);
    let mut hp2 = Health::default();
    t = 0.0;
    while t < 2.0 {
        let fell = physics::step(&w, &mut me, 0.02, 0.0, 0.0, 0.0, 4.3, 0.0);
        hp2.hurt(fell, None, &mut me, false);
        t += 0.02;
    }
    assert_eq!(hp2.hp, mobs::HP_MAX);
    // 岩漿:馬上 −2,之後每半秒 −2
    w.set(8, 11, 8, LAVA);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    hp.lava(&w, &mut me, 0.02, false);
    assert_eq!(hp.hp, 18);
    for _ in 0..25 {
        hp.lava(&w, &mut me, 0.02, false);
    }
    assert_eq!(hp.hp, 16);
    // 沒被打時每 4 秒回 1 點
    let mut hp = Health::with_hp(10, mobs::HP_MAX);
    for _ in 0..205 {
        hp.tick(0.02, false);
    }
    assert_eq!(hp.hp, 11);
    // 打到 0 就倒下,不會再扣、不會回血;重生回滿
    hp.hurt(50, None, &mut me, false);
    assert!(hp.dead && hp.hp == 0);
    for _ in 0..500 {
        hp.tick(0.02, false);
    }
    assert_eq!(hp.hp, 0);
    hp.respawn();
    assert!(!hp.dead && hp.hp == mobs::HP_MAX);
    // 箭會把你往後打飛,一般的近身打不會
    let mut me = Player::new([8.5, 11.0, 8.5]);
    hp.hurt(1, Some((7.5, 8.5)), &mut me, false);
    assert!(me.vx > 4.0);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    hp.hurt(1, None, &mut me, false);
    assert_eq!(me.vx, 0.0);
}

#[test]
fn sunlight_burns_mobs_but_shade_does_not() {
    let mut w = flat_world(2, 10);
    // 一隻站在太陽下、一隻在厚屋頂下(三層石頭算地道,白天不會走掉)
    for x in 18..=22 {
        for z in 6..=10 {
            for y in 16..=18 {
                w.set(x, y, z, STONE);
            }
        }
    }
    let e = env(&w, true, true, &dark);
    let mut mm = Mobs::new(5);
    let mut m = mobs::Herd::alone(&mut mm);
    let k = KINDS.iter().position(|k| k.hp > 12).unwrap();
    m.add(k, [10.5, 11.0, 8.5]);
    m.add(k, [20.5, 11.0, 8.5]);
    let mut me = Player::new([30.5, 11.0, 30.5]);
    // 最後一隻在地道裡,白天慢慢走掉的規則只看最後一隻
    assert!(mobs::underground(&w, 20, 11, 8));
    let mut hp = Health::default();
    run(&mut m, &e, &mut me, &mut hp, 1.7);
    assert_eq!(m.list[0].hp, KINDS[k].hp - 6, "曬了 1.6 秒扣 6");
    assert_eq!(m.list[1].hp, KINDS[k].hp, "屋頂下不會曬傷");
}

#[test]
fn mobs_spawn_only_in_the_dark_at_night() {
    let w = flat_world(2, 10);
    let lit = |_: i32, _: i32, _: i32| 14u8;
    let me = [8.5, 11.0, 8.5];
    // 火把照到的地方不會生
    let e = env(&w, false, false, &lit);
    let mut mm = Mobs::new(9);
    let mut m = mobs::Herd::alone(&mut mm);
    for _ in 0..200 {
        m.spawn(&e, me, false);
    }
    assert!(m.list.is_empty(), "亮處不生");
    // 暗的地方會生,10–30 格外、站在地面上,最多 14 隻
    let e = env(&w, false, false, &dark);
    for _ in 0..200 {
        m.spawn(&e, me, false);
    }
    assert_eq!(m.list.len(), mobs::MOB_MAX);
    for mb in &m.list {
        let d = (mb.x - me[0]).hypot(mb.z - me[2]);
        assert!((9.0..=31.0).contains(&d), "距離 {d}");
        assert_eq!(mb.y, 11.0);
    }
    // 平地沒有地道:白天晚上都不會在地底生
    let mut mm = Mobs::new(9);
    let mut m = mobs::Herd::alone(&mut mm);
    for _ in 0..200 {
        m.spawn(&e, me, true);
    }
    assert!(m.list.is_empty());
}

/// 難度:越簡單怪物越少、越久才來一隻,下雨的晚上一樣多一半;調低時多的馬上拿掉(離你遠的先),Boss 和自己叫的留著
#[test]
fn difficulty_sets_how_many_monsters_come() {
    let w = flat_world(3, 10);
    let me0 = [8.5, 11.0, 8.5];
    let mut per_min = [0; 3];
    for (k, l) in mobs::LEVELS.iter().enumerate() {
        for (more, cap) in [(1.0, l.max), (crate::weather::RAIN_MOBS, l.max * 3 / 2)] {
            let e = Env { level: l, more, ..env(&w, false, false, &dark) };
            let mut mm = Mobs::new(9);
            let mut m = mobs::Herd::alone(&mut mm);
            for _ in 0..400 {
                m.spawn(&e, me0, false);
            }
            assert_eq!(m.list.len(), cap, "{}", l.n);
        }
        // 一出現就打倒:一分鐘來幾隻
        let e = Env { level: l, ..env(&w, false, false, &dark) };
        let mut mm = Mobs::new(9);
        let mut m = mobs::Herd::alone(&mut mm);
        let (mut me, mut hp) = (Player::new(me0), Health::with_hp(9999, 9999));
        for _ in 0..3000 {
            m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
            while !m.list.is_empty() {
                m.kill(0);
                per_min[k] += 1;
            }
        }
    }
    println!("晚上的平地,一分鐘來幾隻(簡單、普通、困難):{per_min:?}");
    assert!((6..=9).contains(&per_min[0]) && (11..=13).contains(&per_min[1]) && (22..=25).contains(&per_min[2]), "{per_min:?}");

    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(9);
    let mut m = mobs::Herd::alone(&mut mm);
    let boss = m.add(Mobs::boss_kind(0), [60.5, 11.0, 8.5]);
    let boss = m.list[boss].id;
    m.spawn_called(&w, 0, false, [40.5, 11.0, 8.5], 0.0).unwrap();
    let called = m.list[1].id;
    for _ in 0..400 {
        m.spawn(&e, me0, false);
    }
    let far = |m: &mobs::Herd| m.list.iter().filter(|q| !q.called && q.kind().boss.is_none()).map(|q| (q.x - 8.5).hypot(q.z - 8.5)).fold(0.0, f32::max);
    let before = far(&m);
    m.trim(me0, mobs::LEVELS[0].max);
    assert!(m.list.len() == 4 && m.list.iter().any(|q| q.id == boss) && m.list.iter().any(|q| q.id == called));
    assert!(far(&m) < before, "遠的先拿掉");
}

/// world.txt:難度跟著世界存;以前的存檔、亂寫的數字都當普通
#[test]
fn difficulty_is_kept_in_the_world_file() {
    use crate::savegame::world_from_text;
    assert_eq!(world_from_text("w7\n3\n1 2 3 4 5\n1\n2\n"), (3, [1, 2, 3, 4, 5], true, 2, Default::default()));
    // 強化 Boss:打倒過黃泉的(第 6 個位元)重開也記得;每一隻打過第幾輪、有沒有關掉
    let r = world_from_text("w7\n63\n0 0 0 0 0\n0\n1\n1 5 0 2 99 x 1\n");
    assert_eq!((r.0, r.4), (63, crate::arena::Rounds { open: true, off: true, done: [5, 0, 2, 5, 0, 1] }));
    assert_eq!(crate::arena::Rounds { open: true, ..crate::arena::Rounds::from_text(&r.4.to_text()) }, r.4);
    for t in ["w7\n0\n0 0 0 0 0\n0\n", "w7\n0\n0 0 0 0 0\n0\n9\n", "w7\n0\n0 0 0 0 0\n0\nx\n", "", "w6\n1\n"] {
        assert_eq!(world_from_text(t).3, mobs::LEVEL0, "{t:?}");
    }
}

/// 怪物和動物:離每個玩家都超過 8 格,而且不在誰眼前冒出來(平地上,面前沒東西擋著的都不行)
#[test]
fn nothing_appears_beside_a_player_or_in_plain_sight() {
    use crate::pets::{self, Lead, Pets, Sky};
    use mobs::Eye;
    let mut w = flat_world(4, 10);
    for x in -64..80 {
        for z in -64..80 {
            w.set(x, 10, z, GRASS);
        }
    }
    let e = env(&w, false, false, &dark);
    // 你看 +z,朋友在旁邊看 −x;朋友低著頭
    let eyes = vec![Eye { p: [8.5, 11.0, 8.5], a: 0.0, b: 0.0 }, Eye { p: [24.5, 11.0, 8.5], a: -std::f32::consts::FRAC_PI_2, b: -0.6 }];
    let ok = |p: [f32; 3], who: &str| {
        for q in &eyes {
            let (dx, dz) = (p[0] - q.p[0], p[2] - q.p[2]);
            let d = dx.hypot(dz);
            assert!(d > mobs::SPAWN_R, "{who} 離人 {d} 格");
            assert!((dx * q.a.sin() + dz * q.a.cos()) / d < 0.5, "{who} 出現在眼前:{p:?}");
        }
    };
    let mut n = 0;
    for s in 1..=40 {
        let mut mm = Mobs::new(s * 31);
        mm.eyes = eyes.clone();
        let mut m = mobs::Herd::alone(&mut mm);
        for k in 0..20 {
            m.spawn(&e, eyes[k % 2].p, false);
        }
        n += m.list.len();
        m.list.iter().for_each(|q| ok([q.x, q.y, q.z], "怪物"));
    }
    println!("800 次裡生了 {n} 隻(上限 {})", 40 * mobs::MOB_MAX);
    assert!(n > 40 * mobs::MOB_MAX * 9 / 10, "背後和旁邊還是生得出來");
    // 動物
    let day = Sky { dayf: 1.0, sun_el: 1.0, season: 0 };
    let lead = |q: &Eye| Lead { x: q.p[0], y: q.p[1], z: q.p[2], a: q.a, fly: false, held: 0, dead: false };
    let mut seen = 0;
    let mut land = w;
    for s in 1..=40 {
        let mut mm = Mobs::new(1);
        mm.eyes = eyes.clone();
        let mut herd = mobs::Herd::alone(&mut mm);
        let mut pp = Pets::new(s);
        let mut ps = pets::Pen::alone(&mut pp);
        let mut had = std::collections::HashSet::new();
        for _ in 0..1500 {
            ps.tick(&mut land, &lead(&eyes[0]), &[("朋友".into(), lead(&eyes[1]))], &mut herd, &day, 0.02, &mut pets::Out::default(), &mut Out::default());
            for q in ps.list.iter().filter(|q| q.wild) {
                if had.insert(q.id) {
                    ok([q.x, q.y, q.z], "動物");
                    seen += 1;
                }
            }
        }
    }
    assert!(seen > 60, "動物也還是會來:{seen}");
    // 中間有牆擋著,面前也可以
    for x in -10..30 {
        for y in 11..20 {
            land.set(x, y, 20, STONE);
        }
    }
    let me = &eyes[..1];
    assert!(!mobs::in_sight(&land, me, [8.5, 11.0, 28.5]) && mobs::in_sight(&land, me, [8.5, 11.0, 18.5]), "牆後面看不到,牆前面看得到");
    assert!(mobs::in_sight(&land, me, [8.5, 11.0, 1.5]) && !mobs::in_sight(&land, me, [8.5, 11.0, -1.5]), "背後:7 格不行,10 格可以");
}

/// 地底專屬的妖怪:只在 0 以下生、地區的怪物不下來;黃泉醜女更深才有;−32 以下更硬。編號接在 Boss 後面,舊存檔的數字不動
#[test]
fn deep_yokai_live_only_below_zero() {
    use mobs::YOMI;
    assert!((0..9).all(|k| KINDS[k].boss.is_none() && KINDS[k].reg != YOMI) && (9..14).all(|k| KINDS[k].boss.is_some() && KINDS[k].reg == k as i8 - 9));
    assert_eq!(rpg::KILL_XP.len(), KINDS.len());
    let hag = KINDS.iter().position(|k| k.n == "黃泉醜女").unwrap();
    // 三層一樣大的空洞:0 以上、−12、−40
    let mut w = flat_world(3, 30);
    for f in [16, -12, -40] {
        for x in -30..=30 {
            for z in -30..=30 {
                for y in f..f + 4 {
                    w.set(x, y, z, AIR);
                }
                w.set(x, f - 1, z, STONE);
            }
        }
    }
    let e = env(&w, true, false, &dark);
    let mut seen = [[0u32; KINDS.len()]; 3];
    for (i, f) in [16, -12, -40].into_iter().enumerate() {
        for s in 0..60 {
            let mut mm = Mobs::new(s * 77 + 5);
            let mut m = mobs::Herd::alone(&mut mm);
            for _ in 0..40 {
                m.spawn(&e, [8.5, f as f32, 8.5], true);
            }
            for q in &m.list {
                assert_eq!(q.y, f as f32);
                seen[i][q.k] += 1;
                assert_eq!(q.mx, if i == 2 { (KINDS[q.k].hp as f32 * 1.5).round() as i32 } else { KINDS[q.k].hp });
            }
        }
    }
    println!("生出來的(0 以上、−12、−40):{seen:?}");
    let of = |i: usize, reg: i8| (0..KINDS.len()).filter(|&k| KINDS[k].reg == reg).map(|k| seen[i][k]).sum::<u32>();
    assert!(of(0, YOMI) == 0 && of(0, 0) > 0, "0 以上照舊");
    for i in [1, 2] {
        assert!(of(i, 0) == 0 && of(i, -1) > 0 && of(i, YOMI) > of(i, -1), "地底的妖怪比較多");
    }
    assert!(seen[1][hag] == 0 && seen[2][hag] > 0);
}

/// 黃泉:找得到地方、從地面的洞口用走的走得到祭壇旁邊、水不會漏、祭壇完整;換種子也有
#[test]
fn yomi_hall_is_reachable_on_foot() {
    use crate::arena;
    for seed in [crate::SEED, SEED, 777] {
        let t0 = std::time::Instant::now();
        let g = terrain::Gen::new(seed);
        let o = arena::yomi(&g).expect("找得到黃泉");
        let find = t0.elapsed().as_secs_f32() * 1000.0;
        let [ax, ay, az] = o.a;
        let w = area(&g, ax, az, 130);
        assert_eq!((w.get(ax, ay, az), w.get(ax, ay + 1, az), w.get(ax + 1, ay, az + 1)), (LACQUER, LACQUER, TOURO));
        assert!(arena::locked(&[o], o.a));
        // 水的旁邊和底下不是水就是實心的
        let mut water = 0;
        for x in ax - 16..=ax + 16 {
            for z in az - 16..=az + 16 {
                if w.get(x, terrain::YOMI_Y, z) == WATER && (x - ax).pow(2) + (z - az).pow(2) < 200 {
                    water += 1;
                    for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                        let b = w.get(x + dx, terrain::YOMI_Y + dy, z + dz);
                        assert!(b == WATER || solid(b), "水會漏:{b}");
                    }
                }
            }
        }
        // 從坡道外面的地面開始走(一次上下 1 格,所以也走得回來)
        let ok = |x: i32, y: i32, z: i32| solid(w.get(x, y - 1, z)) && !solid(w.get(x, y, z)) && !solid(w.get(x, y + 1, z)) && !is_liquid(w.get(x, y, z));
        let mut start = vec![];
        let cp = g.yomi().unwrap().cp;
        let (x, z) = (cp.0 * CW, cp.1 * CW);
        let (x0, z0) = (x, z);
        start.push((x, g.height_g(x + terrain::OFF, z + terrain::OFF) + 1, z));
        let mut dist: std::collections::HashMap<(i32, i32, i32), u32> = start.iter().map(|&p| (p, 0)).collect();
        let mut q: std::collections::VecDeque<_> = start.into();
        let mut got = None;
        while let Some(p) = q.pop_front() {
            let (x, y, z) = p;
            if (x - ax).abs() <= 2 && (z - az).abs() <= 2 && y == terrain::YOMI_Y + 1 {
                got = Some(dist[&p]);
                break;
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                for dy in [1, 0, -1] {
                    let n = (x + dx, y + dy, z + dz);
                    let head = match dy {
                        1 => !solid(w.get(x, y + 2, z)),
                        -1 => !solid(w.get(n.0, y + 1, n.2)),
                        _ => true,
                    };
                    // 地面上只在坡道附近走
                    if n.1 > 0 && ((n.0 - x0 - 8).abs() > 12 || (n.2 - z0 - 8).abs() > 12) {
                        continue;
                    }
                    if head && ok(n.0, n.1, n.2) && !dist.contains_key(&n) {
                        dist.insert(n, dist[&p] + 1);
                        q.push_back(n);
                    }
                }
            }
        }
        println!("種子 {seed}:黃泉在 {:?}(離出生點 {:.0} 格),找了 {find:.0} ms,坡道在 {x0} {z0},水 {water} 格,從地面走 {got:?} 步", o.a, (ax as f32).hypot(az as f32));
        assert!(water > 60 && got.is_some());
    }
}

/// 真的地形裡,站在洞穴裡一分鐘(24 次)生得出幾隻
#[test]
fn caves_do_fill_with_yokai() {
    let g = terrain::Gen::new(crate::SEED);
    let w = area(&g, -70, -100, 72);
    let e = env(&w, true, false, &dark);
    let floor = |x: i32, y: i32, z: i32| solid(w.get(x, y - 1, z)) && (0..3).all(|k| w.get(x, y + k, z) == AIR);
    for (lo, hi) in [(-22, -2), (-56, -34)] {
        let (mut n, mut got, mut rare) = (0u32, vec![0u32; KINDS.len()], 0);
        for q in 0..40_000 {
            let (x, z) = (-110 + (q * 37) % 80, -140 + (q / 80 * 53) % 80);
            let y = lo + (q * 7 + q / 80) % (hi - lo);
            if n == 60 || !floor(x, y, z) {
                continue;
            }
            n += 1;
            let mut mm = Mobs::new(q as u32 + 1);
            let mut m = mobs::Herd::alone(&mut mm);
            for _ in 0..24 {
                m.spawn(&e, [x as f32 + 0.5, y as f32, z as f32 + 0.5], true);
            }
            m.list.iter().for_each(|b| got[b.k] += 1);
            rare += (m.list.len() < 3) as i32;
        }
        let sum: u32 = got.iter().sum();
        println!("y {lo}..{hi}:{n} 個地方,一分鐘平均生 {:.1} 隻({rare} 個地方不到 3 隻);骨武者 {}、鬼火 {}、黃泉醜女 {}", sum as f32 / n as f32, got[14], got[15], got[16]);
        assert!(n > 20 && sum > n * 3 && got[14] > 0 && got[15] > 0);
    }
}

/// 三種各自的特別:箭射骨武者只有一半、鬼火吐直直飛的藍火、黃泉醜女抓住人會慢一下
#[test]
fn deep_yokai_tricks() {
    let of = |n: &str| KINDS.iter().position(|k| k.n == n).unwrap();
    let (bone, fire, hag) = (of("骨武者"), of("鬼火"), of("黃泉醜女"));
    let w = flat_world(2, 10);
    let e = env(&w, false, false, &dark);
    let hit = |k: usize| {
        let mut mm = Mobs::new(3);
        let mut m = mobs::Herd::alone(&mut mm);
        m.add(k, [8.5, 11.0, 13.5]);
        let (mut me, mut hp) = (Player::new([8.5, 11.0, 8.5]), Health::default());
        m.shoot(me.pos, [0.0, 0.0, 1.0], 9);
        while !m.arrows.is_empty() {
            m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
            m.arrows.retain(|a| !a.mob);
        }
        KINDS[k].hp - m.list[0].hp
    };
    assert_eq!((hit(bone), hit(hag)), (5, 9));
    // 鬼火:火球是藍的、不往下掉,打中扣血
    let mut mm = Mobs::new(3);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(fire, [8.5, 11.0, 15.5]);
    let (mut me, mut hp) = (Player::new([8.5, 11.0, 8.5]), Health::default());
    let mut blue = 0;
    for _ in 0..200 {
        m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
        for a in &m.arrows {
            assert!(a.k == 5 && a.mob && (a.vx.hypot(a.vy).hypot(a.vz) - 8.0).abs() < 0.01, "{} {} {} {}", a.k, a.vx, a.vy, a.vz);
            blue += 1;
        }
    }
    assert!(blue > 20 && hp.hp < hp.max, "藍火 {blue}、血 {}", hp.hp);
    // 黃泉醜女:打到你的時候抓住你;創造模式抓不住
    for creative in [false, true] {
        let e = env(&w, false, creative, &dark);
        let mut mm = Mobs::new(3);
        let mut m = mobs::Herd::alone(&mut mm);
        let i = m.add(hag, [8.5, 11.0, 9.6]);
        m.list[i].called = true;
        let (mut me, mut hp) = (Player::new([8.5, 11.0, 8.5]), Health::default());
        for _ in 0..10 {
            m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
        }
        assert_eq!(hp.web > 0.0, !creative);
    }
}

/// 餓者髑髏:骨刺先亮再刺,站著不動會中、走開就沒事;剩一半血叫骨武者;石台上才叫得出來
#[test]
fn gashadokuro_spikes_can_be_dodged() {
    use crate::arena::{self, YOMI};
    let w = flat_world(3, 10);
    let e = env(&w, false, false, &dark);
    let k = Mobs::boss_kind(YOMI);
    assert_eq!((k, KINDS[k].n), (17, items::BOSS_N[YOMI]));
    for dodge in [false, true] {
        let mut mm = Mobs::new(7);
        let mut m = mobs::Herd::alone(&mut mm);
        let i = m.add(k, [8.5, 11.0, 20.5]);
        m.list[i].home = Some(crate::arena::Arena { r: YOMI, a: [8, 12, 20], w: arena::SMALL });
        (m.list[i].sc, m.list[i].ck) = (0.0, 99.0);
        let (mut me, mut hp) = (Player::new([8.5, 11.0, 8.5]), Health::with_hp(200, 200));
        let (mut lit, mut hurt_at) = (0, None);
        for s in 0..90 {
            m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
            m.list[0].sc = 9.0;
            m.list[0].ck = 99.0;
            if m.arrows.iter().any(|a| a.k == 6) {
                lit += 1;
                if dodge {
                    // 往旁邊走,離每一根都遠一點
                    let far = |p: [f32; 3], m: &mobs::Herd| m.arrows.iter().map(|a| (a.x - p[0]).hypot(a.z - p[2])).fold(9.0, f32::min);
                    let best = (0..16).map(|q| (q as f32 / 16.0 * 6.283).sin_cos()).map(|(s, c)| [me.pos[0] + c * 0.08, 11.0, me.pos[2] + s * 0.08]).max_by(|a, b| far(*a, &m).total_cmp(&far(*b, &m))).unwrap();
                    me.pos = best;
                }
            }
            if hp.hp < 200 && hurt_at.is_none() {
                hurt_at = Some(s as f32 * 0.02);
            }
        }
        println!("骨刺亮了 {:.1} 秒;躲 = {dodge},第 {hurt_at:?} 秒受傷,剩 {}", lit as f32 * 0.02, hp.hp);
        assert!((0.9..1.3).contains(&(lit as f32 * 0.02)));
        assert_eq!(hp.hp < 200, !dodge);
        assert!(m.arrows.is_empty(), "刺出來的骨刺會消失");
    }
    // 剩一半血:怒吼,之後會叫骨武者
    let mut mm = Mobs::new(7);
    let mut m = mobs::Herd::alone(&mut mm);
    let i = m.add(k, [8.5, 11.0, 14.5]);
    m.list[i].hp = m.list[i].mx / 2 - 1;
    let (mut me, mut hp) = (Player::new([8.5, 11.0, 8.5]), Health::with_hp(9999, 9999));
    for _ in 0..1000 {
        m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
    }
    assert!(m.list.iter().any(|q| q.kind().n == "骨武者"));
    // 召喚石:照種子算的祭壇,不在旁邊會說往哪走;存檔不寫它、連線會傳
    let g = terrain::Gen::new(crate::SEED);
    let o = arena::yomi(&g).unwrap();
    let b = o.base();
    let at = |p: [f32; 3]| arena::summon_at(&[o], &[None; 5], YOMI, items::BOSS_N[YOMI], p);
    assert_eq!(at([b[0] + 2.0, b[1], b[2]]), Ok(Some(o)));
    let far = at([0.5, 40.0, 0.5]).unwrap_err();
    let above = at([b[0], 40.0, b[2]]).unwrap_err();
    println!("{far}\n{above}");
    assert!(far.contains("黃泉") && far.contains("走約") && !above.contains("走約"));
    assert!(arena::from_text(&arena::to_text(&[o])).is_empty());
    assert_eq!(arena::from_json(&serde_json::json!(arena::to_json(&[o]))), vec![o]);
    let r = items::RECIPES.iter().find(|r| r.out.0 == items::BOSS0 + 5).expect("做得出召喚石");
    println!("召喚石:{:?}", r.ins.iter().map(|i| format!("{} ×{}", items::name(i.0), i.1)).collect::<Vec<_>>());
}

// ---- 第 4 階段:職業技能 ----

use crate::rpg::{self, FAC_LV, JOBS, LV_MAX, News, Rpg, SKILLS};

fn job(j: usize, lv: i32) -> Rpg {
    let mut r = Rpg::default();
    r.pick_job(j);
    r.lv = lv;
    r.mp = r.max_mp() as f32;
    r
}

/// 放一招:回傳結果和這一下的 Out
fn cast_at(r: &mut Rpg, i: usize, w: &World, me: &mut Player, m: &mut mobs::Herd, hp: &mut Health, look: [f32; 3]) -> (Result<usize, String>, Out) {
    let mut out = Out::default();
    let mut seed = 7u32;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let mut c = rpg::Cast { world: w, me, look, mobs: m, hp, creative: false, out: &mut out, rnd: &mut rnd };
    let res = r.cast(i, &mut c);
    (res, out)
}

#[test]
fn levels_xp_mana_and_job_change() {
    let mut r = Rpg::default();
    assert!(!r.pick_job(0).is_empty(), "第一次選職業給起始裝備");
    assert_eq!(r.lv, 1);
    let mp0 = r.max_mp();
    r.gain_xp(rpg::xp_need(1));
    assert_eq!((r.lv, r.xp), (2, 0));
    assert!(r.news.contains(&News::LevelUp(2, 1)));
    assert!(r.max_mp() > mp0, "升級魔力上限變多");
    // 到 Lv 5 多一顆心、可以選派系
    let hp4 = { r.lv = 4; r.max_hp() };
    r.xp = 0;
    r.news.clear();
    r.gain_xp(rpg::xp_need(4));
    assert_eq!(r.lv, 5);
    assert_eq!(r.max_hp(), hp4 + 2);
    assert!(r.news.contains(&News::FacReady));
    // 最高等級停住
    r.gain_xp(1_000_000);
    assert_eq!((r.lv, r.xp), (LV_MAX, 0));
    // 魔力會回來,死掉時不回
    r.mp = 0.0;
    r.tick(1.0, false, true);
    assert_eq!(r.mp, 0.0);
    r.tick(1.0, false, false);
    assert!(r.mp > 0.5);
    // 換職業:等級留著,不再給裝備;換回來也一樣
    assert!(r.pick_job(2).is_empty());
    assert_eq!(r.lv, LV_MAX);
    assert!(r.learn.contains(&JOBS[2].sk[0]));
    assert!(r.pick_job(0).is_empty());
    // 擊倒、讀卷軸
    let mut r = job(1, 1);
    r.kill(0);
    assert!(r.xp > 0);
    assert!(r.read(rpg::SCROLL).is_ok());
    assert!(r.read(items::BOOK0).is_err(), "弓手讀不了武士的卷");
}

#[test]
fn books_teach_the_second_skill() {
    let mut r = job(0, 1);
    let roar = JOBS[0].sk[1];
    let book = SKILLS[roar].book;
    assert_eq!(rpg::book_skill(book), Some(roar));
    assert!(r.read(book).is_ok());
    assert!(r.learn.contains(&roar));
    assert!(r.read(book).is_err(), "讀第二次沒用");
    assert!(r.news.contains(&News::Learned(roar)));
    // 每本書都有合成方法
    for s in SKILLS.iter().filter(|s| !s.fac && s.book != 0) {
        assert!(items::RECIPES.iter().any(|x| x.out.0 == s.book), "{} 之書做得出來", s.n);
    }
}

#[test]
fn faction_tree_points_and_reset() {
    let mut r = job(0, 4);
    assert!(!r.pick_fac(0), "Lv 5 才能選");
    r.lv = 10;
    assert!(r.pick_fac(0));
    assert_eq!(r.points(), 10 - FAC_LV + 1);
    let f = r.faction().unwrap();
    // 有前置的節點要先點前置
    if let Some((i, n)) = f.nodes.iter().enumerate().find(|(_, n)| n.need.is_some()) {
        assert!(!r.buy(i), "先點「{}」", f.nodes[n.need.unwrap()].n);
    }
    let mut bought = 0;
    for _ in 0..20 {
        for i in 0..5 {
            if r.buy(i) {
                bought += 1;
            }
        }
    }
    assert_eq!(bought, 6, "點數用完就停");
    assert_eq!(r.points(), 0);
    assert!(!r.why_not(0).is_empty());
    // 存檔再讀回來一樣
    let back = Rpg::from_text(&r.to_text());
    assert_eq!(back.to_text(), r.to_text());
    assert_eq!(back.tree, r.tree);
    // 重選:點數全部還回來
    r.reset_fac();
    assert!(r.faction().is_none());
    assert_eq!(r.points(), 6);
    assert!(Rpg::from_text("job x\nlv 99").job.is_none(), "亂寫的存檔不讀");
}

/// 每棵技能樹到 Lv 30 剛好點滿,點滿的效果固定是這些(強化 Boss 的血照這個算);盾牆再怎麼練最多 6 秒
#[test]
fn skill_trees_fill_up_at_level_thirty() {
    use rpg::Ef::*;
    let full = [
        [vec![(Atk, 0.4), (Wr, 1.5), (Rl, 0.5)], vec![(Dr, 0.3), (Hp, 10.0), (Wt, 2.0)]],
        [vec![(Ad, 0.4), (Eg, 0.5), (Pd, 0.6)], vec![(Ms, 0.2), (CdTri, 0.3), (Rn, 10.0)]],
        [vec![(Fd, 0.5), (Br, 1.0), (Md, 0.6)], vec![(Hl, 0.5), (Mr, 0.5), (Wa, 15.0)]],
        [vec![(Dm, 0.75), (Lm, 0.5), (Cd, 0.3)], vec![(Mp, 20.0), (Mpm, 0.3), (Fm, 0.6)]],
    ];
    for (j, two) in full.iter().enumerate() {
        for (f, want) in two.iter().enumerate() {
            let mut r = job(j, rpg::LV_MAX - 1);
            assert!(r.pick_fac(f));
            let fill = |r: &mut Rpg| (0..200).for_each(|i| _ = r.buy(i % 5));
            let left = |r: &Rpg| r.faction().unwrap().nodes.iter().zip(&r.tree[j]).map(|(n, t)| n.max - t).sum::<i32>();
            fill(&mut r);
            assert_eq!((r.points(), left(&r)), (0, 1), "Lv 29 還差一點");
            r.lv += 1;
            fill(&mut r);
            assert_eq!((r.points(), left(&r)), (0, 0), "{} Lv 30 剛好點滿", r.faction().unwrap().n);
            for &(e, v) in want {
                assert!((r.eff(e) - v).abs() < 1e-3, "{}:{} 不是 {v}", r.faction().unwrap().n, r.eff(e));
            }
            assert_eq!(Rpg::from_text(&r.to_text()).tree, r.tree);
        }
    }
    // 以前最多 5 點,存檔裡的點數照舊
    let mut r = job(0, 21);
    r.pick_fac(1);
    r.tree[0] = [5, 5, 1, 5, 1];
    assert_eq!(Rpg::from_text(&r.to_text()).tree[0], [5, 5, 1, 5, 1]);
    // 盾牆:熟練度滿、堅守點滿、最好的籠手
    let mut r = job(0, rpg::LV_MAX);
    r.pick_fac(1);
    (0..200).for_each(|i| _ = r.buy(i % 5));
    r.u[rpg::WALL] = 999;
    r.mp = 999.0;
    r.bar[0] = Some([rpg::WALL, rpg::WHIRL]);
    r.tool = Some((0, 5));
    assert!(r.power(rpg::WALL) > 2.0);
    let w = flat_world(2, 10);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    let mut hp = Health::with_hp(30, 30);
    assert_eq!(cast_at(&mut r, 0, &w, &mut me, &mut m, &mut hp, [0.0, 0.0, -1.0]).0, Ok(rpg::WALL));
    assert_eq!(hp.wall, 6.0);
    assert!(rpg::JOBS.iter().all(|j| !j.kit.is_empty()), "每個職業開局都有武器");
}

#[test]
fn whirl_hits_around_you_and_costs_mana_and_cooldown() {
    let w = flat_world(2, 10);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut mm = Mobs::new(3);
    let mut m = mobs::Herd::alone(&mut mm);
    let mut hp = Health::default();
    let k = melee_kind();
    m.add(k, [10.0, 11.0, 8.5]);
    m.add(k, [7.0, 11.0, 8.5]);
    m.add(k, [16.0, 11.0, 8.5]);
    let mut r = job(0, 30);
    let mp = r.mp;
    let (res, out) = cast_at(&mut r, 0, &w, &mut me, &mut m, &mut hp, [1.0, 0.0, 0.0]);
    assert_eq!(res, Ok(rpg::WHIRL));
    assert!(r.mp < mp, "花了魔力");
    assert!(out.rings.iter().any(|x| x.0 == "whirl"));
    let near: Vec<i32> = m.list.iter().filter(|x| x.x < 12.0).map(|x| x.hp).collect();
    let far = m.list.iter().find(|x| x.x > 12.0).unwrap();
    assert!(out.killed.len() + near.iter().filter(|&&h| h < KINDS[k].hp).count() == 2, "身邊兩隻都打到");
    assert_eq!(far.hp, KINDS[k].hp, "遠的打不到");
    let (again, _) = cast_at(&mut r, 0, &w, &mut me, &mut m, &mut hp, [1.0, 0.0, 0.0]);
    assert!(again.unwrap_err().contains("還要"), "冷卻中");
    r.cd = [0.0; 16];
    r.mp = 0.0;
    let (no_mp, _) = cast_at(&mut r, 0, &w, &mut me, &mut m, &mut hp, [1.0, 0.0, 0.0]);
    assert!(no_mp.unwrap_err().contains("魔力不夠"));
    let (locked, _) = cast_at(&mut r, 1, &w, &mut me, &mut m, &mut hp, [1.0, 0.0, 0.0]);
    assert!(locked.unwrap_err().contains("還沒學會"));
}

#[test]
fn fireball_explodes_on_mobs_and_breaks_blocks() {
    let mut w = flat_world(2, 10);
    let e = env(&w, true, true, &dark);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    let mut hp = Health::default();
    let k = melee_kind();
    m.add(k, [14.5, 11.0, 8.5]);
    let mut r = job(2, 30);
    let (res, _) = cast_at(&mut r, 0, &w, &mut me, &mut m, &mut hp, [1.0, -0.05, 0.0]);
    assert_eq!(res, Ok(rpg::FIRE));
    assert_eq!(m.arrows.iter().filter(|a| a.k == 1).count(), 1);
    let out = run(&mut m, &e, &mut me, &mut hp, 1.5);
    assert_eq!(out.booms.len(), 1, "火球炸了");
    assert!(m.list.iter().all(|x| x.hp < KINDS[k].hp), "炸到怪物");
    drop(e);
    // 爆炸會炸掉天然的方塊
    let (p, rr) = out.booms[0];
    let stone_before = (0..CW).flat_map(|x| (0..CW).map(move |z| (x, z))).filter(|&(x, z)| w.get(x, 10, z) == STONE).count();
    let mut s = 1u32;
    let mut rnd = move || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 8) as f32 / 16_777_216.0
    };
    let drops = rpg::boom_blocks(&mut w, [p[0], 10.9, p[2]], rr.max(3.0), &mut rnd);
    let stone_after = (0..CW).flat_map(|x| (0..CW).map(move |z| (x, z))).filter(|&(x, z)| w.get(x, 10, z) == STONE).count();
    assert!(stone_after < stone_before, "地面炸出洞:{stone_before} → {stone_after}");
    assert!(drops.len() <= 6);
}

#[test]
fn blast_under_bamboo_fells_it() {
    let mut w = flat_world(1, 10);
    w.set(8, 10, 8, DIRT);
    for y in 11..19 {
        w.set(8, y, 8, BAMBOO);
        w.set(14, y, 8, BAMBOO);
    }
    let drops = rpg::boom_blocks(&mut w, [8.5, 10.9, 8.5], 3.0, &mut || 0.0);
    assert!((10..19).all(|y| w.get(8, y, 8) == AIR), "地面炸掉,整根倒");
    assert!((11..19).all(|y| w.get(14, y, 8) == BAMBOO), "炸不到的不動");
    assert_eq!(drops.iter().filter(|d| d.0 == BAMBOO as Id).count(), 8, "每一節都掉");
    assert_eq!(drops.iter().filter(|d| d.0 != BAMBOO as Id).count(), 6, "其他的還是最多 6 個");
}

#[test]
fn pierce_arrow_goes_through_mobs() {
    let w = flat_world(2, 10);
    let e = env(&w, false, true, &dark);
    let mut me = Player::new([4.5, 11.0, 8.5]);
    let mut mm = Mobs::new(5);
    let mut m = mobs::Herd::alone(&mut mm);
    let mut hp = Health::default();
    let k = KINDS.iter().position(|x| x.hp > 30).unwrap_or(0);
    m.add(k, [9.5, 11.0, 8.5]);
    m.add(k, [12.5, 11.0, 8.5]);
    m.fly([4.5, 12.4, 8.5], [32.0, 0.6, 0.0], 5, 0, 0.0, true);
    run(&mut m, &e, &mut me, &mut hp, 0.6);
    assert_eq!(m.list.len(), 2);
    let hit = m.list.iter().filter(|x| x.hp < KINDS[k].hp).count();
    assert_eq!(hit, 2, "兩隻都射穿");
    m.list.clear();
    m.add(k, [9.5, 11.0, 8.5]);
    m.add(k, [12.5, 11.0, 8.5]);
    m.arrows.clear();
    m.fly([4.5, 12.4, 8.5], [32.0, 0.6, 0.0], 5, 0, 0.0, false);
    run(&mut m, &e, &mut me, &mut hp, 0.6);
    let hp_now: Vec<(f32, i32)> = m.list.iter().map(|x| (x.x, x.hp)).collect();
    assert_eq!(m.list.len(), 2);
    let hit = m.list.iter().filter(|x| x.hp < KINDS[k].hp).count();
    assert_eq!(hit, 1, "普通的箭停在第一隻:{hp_now:?} k={k} hp={}", KINDS[k].hp);
}

#[test]
fn summoned_dog_fights_and_its_kills_count() {
    let w = flat_world(2, 10);
    let e = env(&w, false, false, &dark);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut mm = Mobs::new(6);
    let mut m = mobs::Herd::alone(&mut mm);
    let mut hp = Health::default();
    hp.wall = 99.0; // 只看狗
    let mut r = job(3, 10);
    let (res, _) = cast_at(&mut r, 0, &w, &mut me, &mut m, &mut hp, [1.0, 0.0, 0.0]);
    assert_eq!(res, Ok(rpg::DOG));
    assert_eq!(m.allies.len(), 1);
    let k = melee_kind();
    m.add(k, [13.5, 11.0, 12.5]);
    let mut killed = 0;
    for _ in 0..30 {
        killed += run(&mut m, &e, &mut me, &mut hp, 1.0).killed.len();
        if killed > 0 {
            break;
        }
    }
    assert_eq!(killed, 1, "狗把怪物咬倒了");
    assert_eq!(hp.hp, mobs::HP_MAX, "盾牆擋住了");
    // 召喚的時間到了就走
    run(&mut m, &e, &mut me, &mut hp, 35.0);
    assert!(m.allies.is_empty());
}

#[test]
fn wall_ward_toughness_and_undying() {
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut h = Health::with_hp(30, 30);
    h.wall = 1.0;
    h.hurt(10, None, &mut me, false);
    assert_eq!(h.hp, 30, "盾牆完全不受傷");
    assert!(h.guard.is_some());
    h.wall = 0.0;
    h.ward = 5.0;
    h.wd = 6;
    h.hurt(4, None, &mut me, false);
    assert_eq!((h.hp, h.wd), (30, 2), "光盾先擋");
    h.hurt(5, None, &mut me, false);
    assert_eq!((h.hp, h.wd), (27, 0), "光盾破了剩下的扣血");
    h.dr = 0.5;
    h.hurt(10, None, &mut me, false);
    assert_eq!(h.hp, 22, "厚皮少一半");
    h.ud = true;
    h.hurt(100, None, &mut me, false);
    assert_eq!((h.hp, h.dead, h.saved), (1, false, true), "不倒留 1 點");
    h.hurt(100, None, &mut me, false);
    assert!(h.dead, "冷卻中就倒了");
    let r = job(0, 10);
    assert_eq!(r.max_hp(), mobs::HP_MAX + 4 + 4, "武士 +2 心、Lv 10 +2 心");
}

#[test]
fn skill_effects_fade_out() {
    let mut f = crate::fx::Fx::default();
    f.puff(&mobs::Puff::new([0.0, 12.0, 0.0], 0xffb040, 20, 1.0, 1.0));
    f.ring("whirl", [0.0, 11.0, 0.0]);
    assert_eq!(f.count(), (20, 1));
    for _ in 0..100 {
        f.tick(0.05);
    }
    assert_eq!(f.count(), (0, 0), "粒子和光圈都消失");
}

// ---- 第 5 段:種田 ----

mod farming {
    use super::flat_world;
    use crate::block::*;
    use crate::farm::{self, CROP_ITEM0, CROPS, DISH0, DISHES, Env, Farm, Fx, News, SEED0};
    use crate::items::{self, Bag, Id};
    use crate::save;
    use crate::world::World;

    fn dark(_: i32, _: i32, _: i32) -> u8 {
        0
    }
    fn no_pet(_: crate::pets::Abil, _: [f32; 3], _: f32) -> bool {
        false
    }
    fn wet(_: i32, _: i32) -> bool {
        true
    }
    fn dry(_: i32, _: i32) -> bool {
        false
    }
    fn env(season: usize, rain: bool) -> Env<'static> {
        Env { season, rain: if rain { &wet } else { &dry }, sun_up: true, torch: &dark, pet: &no_pet, hatch_room: 20 }
    }
    /// 固定的亂數(每次都一樣)
    fn rng(seed: u32) -> impl FnMut() -> f32 {
        let mut s = seed;
        move || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8) as f32 / 16_777_216.0
        }
    }
    /// 讓農場時鐘往前走 h 小時(每 0.25 小時算一次)
    fn grow(w: &mut World, f: &mut Farm, e: &Env, h: f64) -> Vec<News> {
        let mut r = rng(7);
        let mut news = farm::tick(w, f, e, &mut r);
        let mut t = 0.0;
        while t < h {
            f.hours += 0.25;
            t += 0.25;
            news.extend(farm::tick(w, f, e, &mut r));
        }
        news
    }
    /// 一塊泥土在 (x, 10, z),上面空著
    fn dirt(w: &mut World, x: i32, z: i32) {
        w.set(x, 10, z, DIRT);
    }

    #[test]
    fn till_plant_water_and_grow() {
        let mut w = flat_world(1, 10);
        let mut f = Farm::default();
        dirt(&mut w, 3, 3);
        assert_eq!(farm::till(&mut w, [3, 10, 3], 1), vec![[3, 10, 3]]);
        assert_eq!(w.get(3, 10, 3), FARM);
        assert!(farm::till(&mut w, [5, 10, 5], 1).is_empty(), "石頭不能翻");
        // 鐵鋤以上一次 3×3
        for (x, z) in [(10, 9), (10, 10), (10, 11), (9, 10), (11, 10)] {
            dirt(&mut w, x, z);
        }
        assert_eq!(farm::till(&mut w, [10, 10, 10], 3).len(), 5);

        assert_eq!(farm::plant(&mut w, [3, 10, 3], 0, 0), Some(String::new()));
        assert_eq!(w.get(3, 11, 3), crop_id(0, 0));
        assert_eq!(farm::plant(&mut w, [3, 10, 3], 0, 0), None, "種過了");
        // 乾的:長得慢(1/4)
        let e = env(0, false);
        let (rate, notes) = farm::grow_info(&w, (3, 11, 3), &e);
        assert_eq!((rate, notes), (0.25, vec!["缺水"]));
        grow(&mut w, &mut f, &e, 4.0);
        assert_eq!(stage_of(w.get(3, 11, 3)), 0, "乾的 4 小時還很小");
        // 澆水:一天都濕的,小麥 4 小時熟
        assert!(farm::water_at(&mut w, [3, 11, 3]).is_some());
        assert_eq!(w.get(3, 10, 3), FARM_W);
        let before = w.farm_v(3, 11, 3);
        grow(&mut w, &mut f, &e, 4.0);
        assert_eq!(stage_of(w.get(3, 11, 3)), 3, "濕的 4 小時熟了(先前長了 {before})");
        assert!(farm::tip(&w, [3, 11, 3], &e).unwrap().contains("成熟了"));
        // 一天後乾掉
        grow(&mut w, &mut f, &e, 24.0);
        assert_eq!(w.get(3, 10, 3), FARM);
        // 施肥:長得快 1.5 倍,只能施一次
        assert!(farm::fertilize(&mut w, [3, 10, 3]).is_some());
        assert_eq!(w.get(3, 10, 3), FARM_F);
        assert!(farm::fertilize(&mut w, [3, 10, 3]).is_none());
        // 耕地被挖掉:作物也沒了
        w.set(3, 10, 3, STONE);
        grow(&mut w, &mut f, &e, 0.5);
        assert_eq!(w.get(3, 11, 3), AIR);
    }

    #[test]
    fn rain_water_sprinklers_glass_and_paddy() {
        let mut w = flat_world(1, 10);
        let mut f = Farm::default();
        for x in 0..12 {
            dirt(&mut w, x, 3);
            farm::till(&mut w, [x, 10, 3], 1);
        }
        // 下雨:頭上沒東西的耕地會濕
        grow(&mut w, &mut f, &env(0, true), 0.5);
        assert_eq!(w.get(0, 10, 3), FARM_W);
        // 灑水器(3×3):離開 1 格內保持濕潤,2 格外會乾
        let mut w = flat_world(1, 10);
        for x in 0..8 {
            dirt(&mut w, x, 3);
            farm::till(&mut w, [x, 10, 3], 1);
        }
        w.set(0, 11, 4, SPRINK);
        grow(&mut w, &mut f, &env(0, false), 1.0);
        assert_eq!((w.get(1, 10, 3), w.get(3, 10, 3)), (FARM_W, FARM));
        // 溫室:玻璃底下不看季節(冬天種小麥)
        farm::plant(&mut w, [5, 10, 3], 0, 3).expect("種得下去");
        let (_, notes) = farm::grow_info(&w, (5, 11, 3), &env(3, false));
        assert!(notes.contains(&"非當季"));
        w.set(5, 14, 3, GLASS);
        let (_, notes) = farm::grow_info(&w, (5, 11, 3), &env(3, false));
        assert!(notes.contains(&"溫室") && !notes.contains(&"非當季"), "{notes:?}");
        // 稻米:耕地旁邊要有水
        let rice = CROPS.iter().position(|c| c.w).expect("稻米");
        assert!(farm::plant(&mut w, [6, 10, 3], rice, 1).unwrap().contains("水"));
        assert!(farm::grow_info(&w, (6, 11, 3), &env(1, false)).1.contains(&"旁邊要有水"));
        w.set(6, 10, 4, WATER);
        assert!(!farm::grow_info(&w, (6, 11, 3), &env(1, false)).1.contains(&"旁邊要有水"));
    }

    #[test]
    fn two_ripe_crops_breed_a_new_kind() {
        let child = CROPS.iter().position(|c| c.a >= 0 && farm::tier(c.a as usize) == 1 && farm::tier(c.b as usize) == 1).unwrap();
        let (a, b) = (CROPS[child].a as usize, CROPS[child].b as usize);
        assert_eq!(farm::hybrid(a, b), Some(child));
        assert_eq!(farm::hybrid(b, a), Some(child));
        assert_eq!(farm::hybrid(a, a), Some(a), "一樣的作物:多長一株");
        let mut w = flat_world(1, 10);
        let mut f = Farm::default();
        for x in 2..=4 {
            dirt(&mut w, x, 3);
            farm::till(&mut w, [x, 10, 3], 1);
        }
        w.set(2, 11, 3, crop_id(a, 3));
        w.set(4, 11, 3, crop_id(b, 3));
        assert!(!f.known(child));
        let news = grow(&mut w, &mut f, &env(0, true), 48.0);
        assert_eq!(crop_of(w.get(3, 11, 3)), child, "中間長出 {}", CROPS[child].n);
        assert_eq!(news, vec![News::Found(child)]);
        assert!(f.known(child));
    }

    #[test]
    fn harvest_replants_and_weeds_give_seeds() {
        let mut w = flat_world(1, 10);
        let mut f = Farm::default();
        let tomato = CROPS.iter().position(|c| c.r > 0.0).unwrap();
        dirt(&mut w, 3, 3);
        farm::till(&mut w, [3, 10, 3], 1);
        w.set(3, 11, 3, crop_id(tomato, 3));
        let h = farm::harvest(&mut w, &mut f, [3, 11, 3], true, &mut rng(1));
        assert_eq!(h.crop, tomato);
        assert!(h.n >= 1);
        assert_eq!(f.harvested[tomato], 1);
        // 收成後會再長的:從一半開始
        let b = w.get(3, 11, 3);
        assert_eq!((crop_of(b), stage_of(b)), (tomato, 1));
        assert_eq!(w.farm_v(3, 11, 3), CROPS[tomato].r);
        // 小麥:重種從頭來
        w.set(3, 11, 3, crop_id(0, 3));
        farm::harvest(&mut w, &mut f, [3, 11, 3], true, &mut rng(1));
        assert_eq!(w.get(3, 11, 3), crop_id(0, 0));
        // 挖掉還沒熟的:拿回種子
        let (got, _) = farm::break_plant(&mut w, &mut f, [3, 11, 3], 0, &mut rng(1));
        assert_eq!(got, vec![(SEED0, 1)]);
        assert_eq!(w.get(3, 11, 3), AIR);
        // 雜草:三成多會掉當季的種子
        let mut seeds = 0;
        let mut r = rng(3);
        for _ in 0..200 {
            w.set(5, 11, 5, TALL);
            let (got, _) = farm::break_plant(&mut w, &mut f, [5, 11, 5], 0, &mut r);
            for &(id, _) in &got {
                if id == EGG as Id {
                    continue;
                }
                seeds += 1;
                assert!(farm::seed_crop(id).is_some_and(|c| c < 8));
            }
        }
        assert!((50..90).contains(&seeds), "200 次掉了 {seeds} 次");
    }

    #[test]
    fn cook_eat_buffs_and_save_text() {
        let mut bag = Bag::default();
        let j = DISHES.iter().position(|d| !d.fx.is_empty()).unwrap();
        assert!(!farm::can_cook(&bag, j));
        for &(c, k) in DISHES[j].i {
            bag.give(CROP_ITEM0 + c as Id, k, 0);
        }
        assert!(farm::cook(&mut bag, j));
        assert_eq!(bag.count(DISH0 + j as Id), 1);
        assert!(DISHES[j].i.iter().all(|&(c, _)| bag.count(CROP_ITEM0 + c as Id) == 0));
        let mut f = Farm::default();
        let msg = farm::eat(&mut f, j);
        let (fx, secs) = DISHES[j].fx[0];
        assert!(msg.contains(farm::fx_name(fx)));
        assert!(f.buff(fx));
        f.advance(secs - 1.0, 0.0);
        assert!(f.buff(fx));
        f.advance(2.0, 0.0);
        assert!(!f.buff(fx), "時間到就沒了");
        // 存檔的一行
        f.hours = 123.5;
        f.discovered |= 1 << 20;
        f.harvested[3] = 9;
        f.buffs[Fx::Run as usize] = 42.0;
        let back = Farm::from_text(&f.to_text());
        assert_eq!((back.hours, back.discovered, back.harvested, back.buffs), (f.hours, f.discovered, f.harvested, f.buffs));
        let junk = Farm::from_text("壞掉的檔案");
        assert_eq!(junk.discovered, 0xff, "讀不懂就從頭開始");
        // 每種料理都煮得出來(材料都是作物),每種作物和種子都有名字
        for (j, d) in DISHES.iter().enumerate() {
            let mut b = Bag::default();
            for &(c, k) in d.i {
                b.give(farm::ing_id(c), k, 0);
            }
            assert!(farm::cook(&mut b, j), "{}", d.n);
        }
        for c in 0..CROPS.len() {
            assert!(items::exists(SEED0 + c as Id) && items::exists(CROP_ITEM0 + c as Id));
        }
    }

    #[test]
    fn farm_values_save_and_old_saves_get_defaults() {
        let mut w = flat_world(0, 10);
        dirt(&mut w, 3, 3);
        farm::till(&mut w, [3, 10, 3], 1);
        farm::water_at(&mut w, [3, 10, 3]);
        farm::plant(&mut w, [3, 10, 3], 0, 0);
        w.set_farm_v(3, 11, 3, 0.4);
        w.chunks.get_mut(&(0, 0)).unwrap().farm_t = 77.0;
        let c = &w.chunks[&(0, 0)];
        assert_eq!(c.farm.len(), 2);
        let bytes = save::encode(c);
        assert_eq!(&bytes[..4], b"VXC5");
        let back = save::decode(&bytes).unwrap();
        assert_eq!(back.farm, c.farm);
        assert_eq!(back.farm_t, 77.0);
        // 舊的 VXC3:耕地和作物還在,值從 0 開始
        let mut v3 = bytes.clone();
        v3.truncate(bytes.len() - 10 - 2 * 6);
        v3[..4].copy_from_slice(b"VXC3");
        let old = save::decode(&v3).expect("VXC3");
        assert_eq!(old.farm.len(), 2);
        assert!(old.farm.values().all(|&v| v == 0.0));
        // 挖掉:那格的值跟著拿掉
        let mut w2 = World::default();
        w2.chunks.insert((0, 0), back);
        w2.set(3, 11, 3, AIR);
        assert_eq!(w2.chunks[&(0, 0)].farm.len(), 1);
    }

    #[test]
    fn starter_kit_and_farm_recipes() {
        let b = Bag::new_kit();
        assert!(matches!(items::info(b.s[2].id).tool, Some((items::Tool::Hoe, _))));
        assert_eq!(b.s[4], items::Slot::new(SEED0, 8));
        for out in [BED as Id, 812, items::FERT] {
            assert!(items::RECIPES.iter().any(|r| r.out.0 == out), "{} 做得出來", items::name(out));
        }
    }
}

// ---- 第 6 段:寵物 ----

mod pets_t {
    use super::flat_world;
    use crate::block::*;
    use crate::farm::{self, Env, Farm, News};
    use crate::items::Id;
    use crate::pets::{self, Abil, PETS, Pets};

    fn kind(a: Abil) -> usize {
        PETS.iter().position(|k| k.abil == a).unwrap()
    }

    #[test]
    fn feeding_tames_and_pets_save_roundtrip() {
        let mut pp = Pets::new(3);
        let mut ps = pets::Pen::alone(&mut pp);
        let dog = ps.add(0, [5.5, 11.0, 5.5], true);
        // 沒拿東西:告訴你牠愛吃什麼,不會馴服
        let u = ps.use_on(dog, 0, 1, false);
        assert!(u.hint.unwrap().0.contains("最愛吃"));
        assert!(ps.list[dog].wild);
        // 拿著最愛的食物一直餵,幾次之內一定馴服(每失敗一次機率變高)
        let mut n = 0;
        while ps.list[dog].wild {
            let u = ps.use_on(dog, PETS[0].food, 1, false);
            assert!(u.take, "每次餵都會吃掉一個");
            n += 1;
            assert!(n < 12, "餵了 {n} 次還沒馴服");
        }
        assert_eq!(ps.tamed_count(), 1);
        assert!(ps.tamed_n() == 1 && ps.seen_n() == 1);
        // 同一天再餵:吃飽了;隔天:好感 +15
        assert!(ps.use_on(dog, PETS[0].food, 1, false).hint.unwrap().0.contains("吃飽"));
        let before = ps.list[dog].aff;
        assert!(ps.use_on(dog, PETS[0].food, 2, false).take);
        assert_eq!(ps.list[dog].aff, before + 15);
        // 創造模式:空手也能馴服
        let cat = ps.add(1, [8.5, 11.0, 5.5], true);
        ps.use_on(cat, 0, 2, true);
        assert!(!ps.list[cat].wild);
        // 改名、存檔再讀回來
        let id = ps.list[cat].id;
        ps.rename(id, "小 花");
        // 朋友傳來的名字夾著換行、tab:一行一隻,不能讀壞
        ps.rename(ps.list[dog].id, "小\n9\t白");
        ps.coins = 42;
        ps.add(4, [1.5, 11.0, 1.5], true); // 野生的不存
        let back = Pets::from_text(&ps.to_text(), 9);
        assert_eq!(back.born.len(), 2);
        assert_eq!(back.coins, 42);
        assert_eq!(back.tamed, ps.tamed);
        assert_eq!(back.born.iter().find(|p| p.s == 0).unwrap().name, "小9白");
        let c = back.born.iter().find(|p| p.s == 1).unwrap();
        assert_eq!(c.name, "小 花");
        assert_eq!(c.aff, ps.list[cat].aff);
        // 壞掉的檔案不會讓遊戲當掉
        assert!(Pets::from_text("亂七八糟\n1 2\nx y z", 1).born.is_empty());
    }

    #[test]
    fn eggs_hatch_babies_and_morning_gifts() {
        let mut pp = Pets::new(5);
        let mut ps = pets::Pen::alone(&mut pp);
        let msg = ps.hatch(EGG, [3, 11, 3], 1);
        assert!(msg.contains("寶寶"));
        let b = &ps.list[0];
        assert!(!b.wild && b.grown < 1.0 && pets::egg_pool(EGG).iter().any(|q| q.0 == b.s));
        // 龍蛋一定是小龍
        ps.hatch(EGG3, [4, 11, 3], 1);
        assert_eq!(ps.list[1].s, pets::DRAGON);
        // 兩天長大
        ps.grow(48.0);
        assert!(ps.list.iter().all(|p| p.grown >= 1.0));
        // 雞下蛋、牛產奶(寶寶不會)
        let w = flat_world(1, 10);
        let mut f = Farm::default();
        let mut pp = Pets::new(5);
        let mut ps = pets::Pen::alone(&mut pp);
        let hen = ps.add(kind(Abil::Egg), [2.5, 11.0, 2.5], false);
        let cow = ps.add(kind(Abil::Milk), [4.5, 11.0, 2.5], false);
        ps.list[cow].grown = 0.6;
        let m = ps.morning(&w, &mut f);
        let got = |id: Id| m.gives.iter().find(|g| g.0 == id).map_or(0, |g| g.1);
        assert!(got(pets::ITEM_EGG) >= 1);
        assert_eq!(got(pets::ITEM_MILK), 0, "還是寶寶,不產奶");
        assert_eq!(ps.list[hen].aff, 21, "每天早上好感 +1");
        ps.list[cow].grown = 1.0;
        let m = ps.morning(&w, &mut f);
        assert!(m.gives.iter().any(|g| g.0 == pets::ITEM_MILK));
        assert!(m.toasts[0].contains("寵物們帶來了"));
    }

    #[test]
    fn eggs_on_the_ground_hatch_unless_too_many_pets() {
        let mut w = flat_world(1, 10);
        let mut f = Farm::default();
        fn dark(_: i32, _: i32, _: i32) -> u8 {
            0
        }
        fn no_pet(_: Abil, _: [f32; 3], _: f32) -> bool {
            false
        }
        fn dry(_: i32, _: i32) -> bool {
            false
        }
        w.set(3, 11, 3, EGG);
        assert_eq!(w.eggs().len(), 1);
        let run = |w: &mut crate::world::World, f: &mut Farm, room: usize, h: f64| {
            let e = Env { season: 0, rain: &dry, sun_up: true, torch: &dark, pet: &no_pet, hatch_room: room };
            let mut s = 1u32;
            let mut r = move || {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (s >> 8) as f32 / 16_777_216.0
            };
            let mut news = farm::tick(w, f, &e, &mut r);
            let mut t = 0.0;
            while t < h {
                f.hours += 0.25;
                t += 0.25;
                news.extend(farm::tick(w, f, &e, &mut r));
            }
            news
        };
        // 寵物滿了:放了 20 小時還是蛋
        let news = run(&mut w, &mut f, 0, 20.0);
        assert!(!news.iter().any(|n| matches!(n, News::Hatch(..))));
        assert_eq!(w.get(3, 11, 3), EGG);
        assert!(w.farm_v(3, 11, 3) >= 0.99);
        // 有位子了:孵出來,蛋不見
        let news = run(&mut w, &mut f, 20, 1.0);
        assert!(news.iter().any(|n| matches!(n, News::Hatch(EGG, [3, 11, 3]))));
        assert_eq!(w.get(3, 11, 3), AIR);
    }

    #[test]
    fn pet_helpers_and_pet_dishes() {
        let mut pp = Pets::new(1);
        let mut ps = pets::Pen::alone(&mut pp);
        let r = ps.add(kind(Abil::Grow), [5.5, 11.0, 5.5], false);
        assert!(ps.near(Abil::Grow, [8.0, 11.0, 5.5], 6.0, 2.0));
        assert!(!ps.near(Abil::Grow, [20.0, 11.0, 5.5], 6.0, 2.0));
        assert!(!ps.near(Abil::Milk, [5.5, 11.0, 5.5], 6.0, 2.0));
        ps.list[r].wild = true;
        assert!(!ps.near(Abil::Grow, [5.5, 11.0, 5.5], 6.0, 2.0), "野生的不算");
        // 寵物料理的材料(雞蛋、牛奶…)一律認得
        let f = Farm::default();
        assert_eq!(farm::ing_id(pets::ITEM_MILK as usize), pets::ITEM_MILK);
        assert!(f.known(pets::ITEM_EGG as usize));
        let with_egg = farm::DISHES.iter().filter(|d| d.i.iter().any(|q| q.0 as Id == pets::ITEM_EGG)).count();
        assert!(with_egg >= 3);
    }
}

#[test]
fn village_goes_up_around_spawn() {
    let g = terrain::Gen::new(SEED);
    let mut w = World::default();
    let r = crate::build::VILLAGE_R / crate::world::CW + 1;
    for cz in -r..=r {
        for cx in -r..=r {
            w.chunks.insert((cx, cz), g.generate((cx, cz)));
        }
    }
    let lots = crate::square::build(&mut w, 0, 0, 0, true, GRASS, SEED).1;
    assert_eq!(lots.len(), 10, "神社、塔、四間民家、四個攤位");
    let mut count = std::collections::HashMap::new();
    for cz in -r..=r {
        for cx in -r..=r {
            for b in &w.chunks[&(cx, cz)].blocks {
                *count.entry(*b).or_insert(0) += 1;
            }
        }
    }
    println!("lacquer {:?} shoji {:?} tatami {:?}", count.get(&crate::block::LACQUER), count.get(&crate::block::SHOJI), count.get(&crate::block::TATAMI));
    assert!(count.get(&crate::block::LACQUER).copied().unwrap_or(0) > 50);
}

/// 把 (x, z) 周圍 reach 格的區塊照種子生出來(跟 sites::make 一樣)
fn area(g: &terrain::Gen, x: i32, z: i32, reach: i32) -> World {
    let mut w = World::default();
    let cw = crate::world::CW;
    for cz in (z - reach).div_euclid(cw)..=(z + reach).div_euclid(cw) {
        for cx in (x - reach).div_euclid(cw)..=(x + reach).div_euclid(cw) {
            w.chunks.insert((cx, cz), g.generate((cx, cz)));
        }
    }
    w
}

#[test]
fn dungeons_have_a_treasure_chest_and_get_harder_farther_out() {
    use crate::{dungeon, sites};
    for seed in [SEED, crate::SEED] {
        let g = terrain::Gen::new(seed);
        let plan = sites::arena_targets(&g);
        let list: Vec<_> = sites::near(seed, &plan, 0.0, 0.0, 1300.0).into_iter().filter(|s| s.kind == sites::Kind::Dungeon).take(14).collect();
        let mut made = Vec::new();
        for s in &list {
            let mut w = area(&g, s.x, s.z, dungeon::REACH + 3);
            let Some(d) = dungeon::build_near(&mut w, &g, seed, s.x, s.z) else { continue };
            assert_eq!(g.region_at_world(d.t[0], d.t[2]) as usize, d.r);
            let c = w.chest_mut(d.t[0], d.t[1], d.t[2]).expect("寶箱");
            assert_eq!(c[0].id, crate::items::BOSS0 + d.r as crate::items::Id);
            assert_eq!(c[3].id, items::TREASURE_MAP);
            // 裝備好的排後面(第一次打開時一件一件看)
            let rare: Vec<usize> = c[4..].iter().take_while(|s| !s.is_empty()).map(|s| crate::gear::rarity(s.g)).collect();
            assert!(rare.len() >= 2 && rare[0] >= 1 && rare.is_sorted(), "{rare:?}");
            // 樓梯頂和寶箱房之間是通的:頂階上方是空的
            assert_eq!(w.get(d.e[0], d.e[1], d.e[2]), crate::block::AIR);
            assert_eq!(w.get(d.t[0] + 1, d.t[1], d.t[2]), crate::block::AIR);
            made.push((dungeon::tier(d.e[0] as f32, d.e[2] as f32), d));
        }
        println!("seed {seed}: {} / {} 座,難度 {:?}", made.len(), list.len(), made.iter().map(|m| m.0).collect::<Vec<_>>());
        assert!(made.len() >= 11, "{made:?}");
        assert!(made.iter().any(|m| m.0 == 0) && made.iter().any(|m| m.0 >= 1), "近的簡單、遠的難");
        let all: Vec<_> = made.iter().map(|m| m.1).collect();
        assert_eq!(dungeon::from_text(&dungeon::to_text(&all)), all);
    }
}

#[test]
fn boss_arenas_one_per_region_with_an_altar() {
    use crate::block::*;
    use crate::{arena, sites};
    for seed in [SEED, crate::SEED] {
        let g = terrain::Gen::new(seed);
        let mut list = Vec::new();
        for (r, t) in sites::arena_targets(&g).iter().enumerate() {
            let [tx, tz] = t.expect("每種地區都要有預定的地方");
            let mut w = area(&g, tx, tz, arena::REACH);
            let o = arena::build_at(&mut w, &g, seed, r, tx, tz).expect("蓋得起來");
            let [x, y, z] = o.a;
            assert_eq!(o.r, r);
            assert_eq!(g.region_at_world(x, z) as usize, o.r);
            // 祭壇:兩格朱紅柱站在台子上,台子在石台地板上
            assert_eq!(w.get(x, y, z), LACQUER);
            assert_eq!(w.get(x, y + 1, z), LACQUER);
            assert!(solid(w.get(x, y - 1, z)) && solid(w.get(x, y - 2, z)));
            // 石台上是平的、空的(Boss 站得下)
            let f = y - 2;
            for (dx, dz) in [(5, 0), (-5, 0), (0, 5), (0, -5), (3, 3), (12, 0), (0, -12), (8, 8), (-8, 8)] {
                assert!(solid(w.get(x + dx, f, z + dz)), "{o:?} 地板 {dx},{dz}");
                for k in 1..=8 {
                    assert_eq!(w.get(x + dx, f + k, z + dz), AIR, "{o:?} {dx},{dz} 上面 {k}");
                }
            }
            // 四道門都走得上來:門外每一格跟前一格最多差一階(有水的那邊不修)
            let gates = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter(|(ux, uz)| {
                let mut h = f;
                (o.w + 1..=o.w + 7).all(|k| {
                    let g = (0..CH).rev().find(|&y| solid(w.get(x + ux * k, y, z + uz * k)) && !leafy(w.get(x + ux * k, y, z + uz * k))).unwrap_or(0);
                    let ok = (g - h).abs() <= 1;
                    h = g;
                    ok
                })
            });
            let n = gates.count();
            println!("  {} 區:{n} 道門走得上來", terrain::REGION_NAMES[r]);
            assert!(n >= 3, "{o:?} 只有 {n} 道門走得上來");
            list.push(o);
        }
        println!("seed {seed}: {list:?}");
        assert_eq!(arena::from_text(&arena::to_text(&list)), list);
        // 1.7.0 以前存的沒有大小:就是小的那種
        assert_eq!(arena::from_text("arena1\n0 8 20 8")[0].w, arena::SMALL);
    }
}

#[test]
fn boss_only_comes_out_at_its_altar() {
    use crate::arena::{Arena, summon_at};
    let list = [Arena { r: 0, a: [40, 23, -10], w: crate::arena::BIG }, Arena { r: 2, a: [-90, 30, 60], w: crate::arena::SMALL }];
    // 祭壇旁邊:Boss 從石台中間出來
    assert_eq!(summon_at(&list, &[None; 5], 0, "大唐傘", [42.0, 21.0, -10.5]), Ok(Some(list[0])));
    // 在石台上但離祭壇太遠
    let e = summon_at(&list, &[None; 5], 0, "大唐傘", [54.0, 21.0, -10.0]).unwrap_err();
    assert!(e.contains("走到中間的祭壇"), "{e}");
    // 在別的地方:說往哪裡走、多遠
    let e = summon_at(&list, &[None; 5], 0, "大唐傘", [0.5, 21.0, -10.5]).unwrap_err();
    assert!(e.contains("往東走約 40 格"), "{e}");
    let e = summon_at(&list, &[None; 5], 2, "土蜘蛛", [-90.5, 30.0, 0.5]).unwrap_err();
    assert!(e.contains("往南走約 60 格"), "{e}");
    // 這一區沒有場地:照舊在原地
    assert_eq!(summon_at(&list, &[None; 5], 1, "大天狗", [1.0, 2.0, 3.0]), Ok(None));
    // 創造模式:哪裡都行;在祭壇旁邊還是從石台出來
    let free = |cr: bool, p| crate::arena::summon_for(cr, &list, &[None; 5], 0, "大唐傘", p);
    assert_eq!(free(true, [0.5, 21.0, -10.5]), Ok(None));
    assert_eq!(free(true, [42.0, 21.0, -10.5]), Ok(Some(list[0])));
    assert!(free(false, [0.5, 21.0, -10.5]).is_err(), "生存模式照舊要到祭壇");
    // 祭壇挖不壞:台子、柱子、燈籠、台子底下的地板;旁邊的石台可以挖
    assert!(crate::arena::locked(&list, [40, 23, -10]) && crate::arena::locked(&list, [41, 22, -9]) && crate::arena::locked(&list, [39, 21, -11]));
    assert!(!crate::arena::locked(&list, [42, 21, -10]) && !crate::arena::locked(&list, [40, 25, -10]));
    assert_eq!(crate::arena::from_json(&serde_json::json!(crate::arena::to_json(&list))), list);
    assert_eq!(crate::arena::dir8(1.0, -1.0), "東北");
    assert_eq!(crate::arena::dir8(-1.0, 0.0), "西");
}

/// 手把:搖桿中間不算;十字鍵跳到那個方向最近的一格,那邊沒有就不動
#[test]
fn pad_sticks_and_steps() {
    use crate::pad::{dead, next};
    use bevy::math::{Rect, Vec2};
    assert_eq!(dead(Vec2::new(0.15, 0.1)), Vec2::ZERO);
    assert!((dead(Vec2::new(0.0, 1.0)) - Vec2::Y).length() < 1e-5 && (dead(Vec2::ONE).length() - 1.0).abs() < 1e-5);
    let slow = dead(Vec2::new(0.6, 0.0));
    assert!(slow.x > 0.3 && slow.x < 0.7, "推一半走一半 {slow}");
    // 3×3 格,每格 50,右邊再一顆遠遠的
    let mut all: Vec<Rect> = (0..9).map(|k| Rect::from_center_size(Vec2::new(100.0 + 58.0 * (k % 3) as f32, 100.0 + 58.0 * (k / 3) as f32), Vec2::splat(50.0))).collect();
    all.push(Rect::from_center_size(Vec2::new(500.0, 120.0), Vec2::new(90.0, 38.0)));
    let mid = all[4].center();
    for (d, k) in [(Vec2::X, 5), (-Vec2::X, 3), (Vec2::Y, 7), (-Vec2::Y, 1)] {
        assert_eq!(next(mid + Vec2::splat(9.0), d, &all), Some(all[k]), "{d}");
    }
    assert_eq!(next(all[2].center(), Vec2::X, &all), Some(all[9]));
    assert_eq!(next(all[0].center(), -Vec2::X, &all), None);
    // 設定頁:同一排的比較遠,也先跳過去,不會歪到上一排
    let menu = [Rect::new(80.0, 40.0, 150.0, 78.0), Rect::new(190.0, 0.0, 228.0, 38.0), Rect::new(400.0, 40.0, 500.0, 78.0)];
    assert_eq!(next(menu[0].center(), Vec2::X, &menu), Some(menu[2]));
    assert_eq!(next(menu[2].center(), -Vec2::Y, &menu), Some(menu[1]));
    // 市集:一列也按得到,裡面又有兩顆按鈕;從第一顆往右是第二顆
    let row = [Rect::new(0.0, 0.0, 400.0, 40.0), Rect::new(300.0, 0.0, 345.0, 38.0), Rect::new(350.0, 0.0, 398.0, 38.0)];
    assert_eq!(next(row[1].center(), Vec2::X, &row), Some(row[2]));
    assert_eq!(next(row[2].center(), -Vec2::X, &row), Some(row[1]));
}

/// 手把的名字照哪一家:看廠商編號,沒有就看名字,認不出來照 Xbox;四顆字母鍵同一個位置
#[test]
fn pad_names_follow_the_maker() {
    use crate::pad::{PS, SWITCH, XBOX, maker};
    for (v, n, want) in [
        (Some(0x057e), "Pro Controller", SWITCH),
        (Some(0x054c), "Wireless Controller", PS),
        (Some(0x045e), "Xbox Wireless Controller", XBOX),
        (Some(0x0f0d), "HORIPAD for Nintendo Switch", SWITCH),
        (None, "PS5 Controller", PS),
        (None, "USB Gamepad", XBOX),
    ] {
        assert_eq!(maker(v, n), want, "{n}");
    }
}

/// 合成頁:每條配方都在某一類裡找得到,一樣東西只有一格;升級的只列下一級;說明都放得下
#[test]
fn the_craft_page_lists_everything_once() {
    use crate::craftui::{TABS, kind, list, short};
    use crate::{block, gear, tools, wings};
    use items::RECIPES;
    let ids = |l: Vec<(usize, bool)>| l.iter().map(|x| RECIPES[x.0].out.0).collect::<Vec<_>>();
    let mut inv = crate::ui::Inv::new(Bag::default(), 0);
    let worn = gear::Worn::default();
    let up = |id: Id| wings::tier_of(id).is_some() || tools::of(id).is_some();
    let mut all: Vec<Id> = (1..TABS.len()).flat_map(|t| ids(list(&inv, &worn, Some(1), t))).collect();
    assert_eq!(all.iter().filter(|&&id| up(id)).copied().collect::<Vec<_>>(), [wings::WING0 + 1, tools::id(1, 1)]);
    all.retain(|&id| !up(id));
    all.sort();
    let mut want: Vec<Id> = RECIPES.iter().map(|r| r.out.0).filter(|&id| !up(id)).collect();
    want.sort();
    want.dedup();
    assert_eq!(all, want);
    for id in RECIPES.iter().map(|r| r.out.0) {
        assert!((1..TABS.len()).contains(&kind(id)));
        assert!((1..=40).contains(&short(id).chars().count()), "{}:{}", items::name(id), short(id));
    }
    // 什麼都沒有:能做的是空的。有木頭:只列做得出來的,而且挑用木頭的那種做法
    assert!(list(&inv, &worn, None, 0).is_empty());
    inv.bag.give(items::COAL_ITEM, 1, 0);
    inv.bag.give(items::STICK, 1, 0);
    let l = list(&inv, &worn, None, 0);
    assert!(l.iter().all(|x| x.1) && l.iter().any(|x| RECIPES[x.0].out.0 == block::TORCH as Id && RECIPES[x.0].ins[0].0 == items::COAL_ITEM));
    // 穿著第 2 級翅膀:下一個是第 3 級
    let mut on = gear::Worn::default();
    on.s[gear::BACK] = Slot::new(wings::WING0 + 2, 1);
    assert!(ids(list(&inv, &on, None, 5)).contains(&(wings::WING0 + 3)));
    assert!(!ids(list(&inv, &on, None, 5)).iter().any(|&id| tools::of(id).is_some()), "還沒選職業");
}

/// 手把翻成鍵盤滑鼠:遊戲中 A 是跳、RT 是左鍵、B 是技能;面板裡 A 是點一下、B 關掉;
/// 按著時開了面板、或手把拔掉,按著的都放得開
#[test]
fn pad_buttons_become_keys_and_clicks() {
    use crate::pad::{Pad, Ring, tick};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
    use bevy::prelude::*;
    use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
    use GamepadButton as B;
    let mut w = World::new();
    w.init_resource::<Time<Real>>();
    w.init_resource::<ButtonInput<KeyCode>>();
    w.init_resource::<ButtonInput<MouseButton>>();
    w.init_resource::<AccumulatedMouseMotion>();
    w.init_resource::<AccumulatedMouseScroll>();
    w.init_resource::<Pad>();
    w.insert_resource(crate::title::Stage::Play);
    w.insert_resource(crate::mobs::Health::default());
    w.insert_resource(crate::rpg::Rpg::default());
    w.insert_resource(crate::view::View::default());
    w.insert_resource(crate::ui::Inv::new(Bag::default(), 0));
    w.spawn((Node::default(), Ring));
    let win = w.spawn((Window { focused: true, ..default() }, CursorOptions { grab_mode: CursorGrabMode::Locked, ..default() }, PrimaryWindow)).id();
    let pad = w.spawn(Gamepad::default()).id();
    // 按一下(或放開)這些按鈕,跑一格,回傳(按著的鍵, 按著的滑鼠)
    let go = |w: &mut World, press: &[B], release: &[B]| {
        w.resource_mut::<ButtonInput<KeyCode>>().clear();
        w.resource_mut::<ButtonInput<MouseButton>>().clear();
        if let Some(mut g) = w.get_mut::<Gamepad>(pad) {
            g.digital_mut().clear();
            press.iter().for_each(|&b| g.digital_mut().press(b));
            release.iter().for_each(|&b| g.digital_mut().release(b));
        }
        w.run_system_once(tick).unwrap();
        let mut k: Vec<KeyCode> = w.resource::<ButtonInput<KeyCode>>().get_pressed().copied().collect();
        k.sort();
        (k, w.resource::<ButtonInput<MouseButton>>().get_pressed().copied().collect::<Vec<_>>())
    };
    let none = (vec![], vec![]);
    assert_eq!(go(&mut w, &[], &[]), none);
    assert!(w.resource::<Pad>().here && !w.resource::<Pad>().on);
    assert_eq!(go(&mut w, &[B::South, B::RightTrigger2], &[]), (vec![KeyCode::Space], vec![MouseButton::Left]));
    assert!(w.resource::<Pad>().on, "換成手把的按鈕名字");
    assert_eq!(go(&mut w, &[B::East], &[B::South]), (vec![KeyCode::KeyV], vec![MouseButton::Left]));
    // 按著 RT 開了面板:放開時一樣放得開
    w.resource_mut::<crate::ui::Inv>().open = true;
    assert_eq!(go(&mut w, &[], &[B::RightTrigger2, B::East]), none);
    assert_eq!(go(&mut w, &[B::South], &[]), (vec![], vec![MouseButton::Left]));
    assert_eq!(go(&mut w, &[B::East], &[B::South]), (vec![KeyCode::Escape], vec![]));
    assert_eq!(go(&mut w, &[], &[B::East]), none);
    // 換頁
    go(&mut w, &[B::RightTrigger], &[]);
    assert_eq!(w.resource::<crate::ui::Inv>().page, crate::jobs::Page::Craft);
    // 被擊倒:A 是重生
    w.resource_mut::<crate::ui::Inv>().open = false;
    w.resource_mut::<crate::mobs::Health>().dead = true;
    assert_eq!(go(&mut w, &[B::South], &[]).0, vec![KeyCode::Enter]);
    w.resource_mut::<crate::mobs::Health>().dead = false;
    // 切到別的視窗、拔掉手把:都放開
    w.get_mut::<Window>(win).unwrap().focused = false;
    assert_eq!(go(&mut w, &[], &[]), none);
    // 面板開著時切出去:滑鼠離開遊戲就讓它走,切回來才接著用
    w.resource_mut::<crate::ui::Inv>().open = true;
    w.get_mut::<Window>(win).unwrap().set_physical_cursor_position(None);
    go(&mut w, &[], &[]);
    assert!(w.resource::<Pad>().on && w.get::<Window>(win).unwrap().physical_cursor_position().is_none(), "滑鼠被拉回遊戲裡");
    w.get_mut::<Window>(win).unwrap().focused = true;
    go(&mut w, &[], &[]);
    assert!(w.get::<Window>(win).unwrap().physical_cursor_position().is_some());
    w.resource_mut::<crate::ui::Inv>().open = false;
    go(&mut w, &[], &[B::South, B::RightTrigger]);
    go(&mut w, &[B::West], &[]);
    w.despawn(pad);
    assert_eq!(go(&mut w, &[], &[]), none);
    assert!(!w.resource::<Pad>().here && !w.resource::<Pad>().on);
    // 插著手把也能用鍵盤:換回鍵盤的名字,按著的鍵不會被放開
    w.spawn(Gamepad::default());
    w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyW);
    w.resource_mut::<Pad>().on = true;
    w.run_system_once(tick).unwrap();
    assert!(w.resource::<Pad>().here && !w.resource::<Pad>().on && w.resource::<ButtonInput<KeyCode>>().pressed(KeyCode::KeyW));
    // Switch:面板裡右邊那顆(A)是點,下面那顆(B)是關掉
    w.resource_mut::<crate::view::View>().set_pad_names(2);
    w.resource_mut::<crate::ui::Inv>().open = true;
    let sw = w.query::<Entity>().iter(&w).filter(|&e| w.get::<Gamepad>(e).is_some()).next().unwrap();
    for (b, m, k) in [(B::East, true, false), (B::South, false, true)] {
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        w.resource_mut::<ButtonInput<MouseButton>>().reset_all();
        let mut g = w.get_mut::<Gamepad>(sw).unwrap();
        g.digital_mut().reset_all();
        g.digital_mut().press(b);
        w.run_system_once(tick).unwrap();
        assert_eq!((w.resource::<ButtonInput<MouseButton>>().pressed(MouseButton::Left), w.resource::<ButtonInput<KeyCode>>().pressed(KeyCode::Escape)), (m, k), "{b:?}");
    }
    // 按鍵改過:手把跟著動作走,不是跟著鍵
    assert_eq!(crate::pad::name(crate::bind::Act::Skill1), Some("X"));
}

/// 介面跟著視窗放大、縮小:寬和高看比較小的那個;再乘上自己調的大小,但打開的面板一定放得下
#[test]
fn the_interface_grows_with_the_window() {
    use crate::theme::{scale, sized};
    use bevy::math::Vec2;
    for (w, h, want) in [(1280.0, 720.0, 1.0), (1024.0, 640.0, 0.8), (400.0, 300.0, 0.6), (1920.0, 1080.0, 1.5), (2560.0, 1080.0, 1.5), (2560.0, 1440.0, 2.0), (3840.0, 2160.0, 3.0), (1366.0, 768.0, 1.05)] {
        assert_eq!(scale(Vec2::new(w, h)), want, "{w}×{h}");
    }
    let (hd, none) = (Vec2::new(1920.0, 1080.0), Vec2::ZERO);
    for (size, need, want) in [(100, none, 1.5), (120, none, 1.8), (70, none, 1.05), (150, none, 2.25), (150, Vec2::new(700.0, 588.0), 1.8), (150, Vec2::new(1268.0, 400.0), 1.5), (70, Vec2::new(700.0, 588.0), 1.05), (150, Vec2::new(900.0, 900.0), 1.5)] {
        assert_eq!(sized(hd, size, need), want, "{size}% {need}");
    }
}

/// 疊在畫面上的長字自己折行:一個字都不少,折在標點後面;介面放到最大也放得下
#[test]
fn long_messages_fold_after_punctuation() {
    use crate::ui::fold;
    assert_eq!(fold("短的\n兩行"), "短的\n兩行");
    assert_eq!(fold(&"字".repeat(80)).lines().map(|l| l.chars().count()).collect::<Vec<_>>(), [38, 38, 4]);
    let s = "2 個村子照新的樣子重蓋好了。原本放在村子裡的東西收在廣場旁邊的箱子。原本的世界整份留在 saves/main-old-1";
    assert_eq!(fold(s).lines().next(), Some("2 個村子照新的樣子重蓋好了。原本放在村子裡的東西收在廣場旁邊的箱子。"));
    for s in crate::items::all().into_iter().map(crate::items::how).chain([s.to_string()]) {
        let f = fold(&s);
        assert!(f.lines().all(|l| l.chars().count() <= 38), "{s}");
        assert_eq!(f.replace('\n', ""), s.replace('\n', ""));
    }
}

/// 視野角度:存了再讀一樣;超出範圍、壞掉的檔也不會壞;改了相機馬上跟著變
#[test]
fn fov_saves_and_reaches_the_camera() {
    use crate::view::{self, FOV0, FOV_MAX, FOV_MIN, View};
    use bevy::prelude::*;
    let dir = std::env::temp_dir().join(format!("voxel-fov-{}", std::process::id()));
    assert_eq!(View::load(&dir).fov, FOV0, "沒有檔就是預設");
    let mut v = View::load(&dir);
    for (set, want) in [(70, 70), (999, FOV_MAX), (-5, FOV_MIN), (72, 70)] {
        v.set(set);
        save::flush();
        assert_eq!((v.fov, View::load(&dir).fov), (want, want));
    }
    save::save_text(&dir, "fov.txt", "abc").unwrap();
    assert_eq!(View::load(&dir).fov, FOV0);
    // 可視距離也一樣;在朋友的世界最遠到預設的
    assert_eq!(View::load(&dir).dist, crate::VIEW);
    for (set, want) in [(6, 6), (99, view::DIST_MAX), (0, view::DIST_MIN)] {
        v.set_dist(set);
        save::flush();
        assert_eq!((v.dist, View::load(&dir).dist, v.range(&crate::mp::Net::default())), (want, want, want));
    }
    // 滑鼠靈敏度也一樣
    assert_eq!(View::load(&dir).sens, 100);
    for (set, want) in [(60, 60), (999, view::SENS_MAX), (0, view::SENS_MIN), (75, 60)] {
        v.set_sens(set);
        save::flush();
        v.set_pad(set);
        v.set_pad_names(set as usize % 9);
        save::flush();
        assert_eq!((v.sens, View::load(&dir).sens, View::load(&dir).pad), (want, want, want));
    }
    assert_eq!((v.pad_names, View::load(&dir).pad_names), (3, 3));
    // 介面大小
    assert_eq!(View::load(&dir).size, 100);
    for (set, want) in [(120, 120), (999, view::SIZE_MAX), (0, view::SIZE_MIN), (95, 90)] {
        v.set_size(set);
        save::flush();
        assert_eq!((v.size, View::load(&dir).size), (want, want));
    }
    std::fs::remove_dir_all(&dir).unwrap();

    let mut app = App::new();
    app.add_plugins(view::plugin);
    let me = crate::Me { body: Player::new([0.0; 3]), yaw: 0.0, pitch: 0.0, jump_cd: 0.0, ready: false, from_save: false, space_t: 0.0 };
    let cam = app.world_mut().spawn((Projection::default(), me)).id();
    for a in [45, 90] {
        app.world_mut().resource_mut::<View>().fov = a;
        app.update();
        let Projection::Perspective(p) = app.world().get::<Projection>(cam).unwrap() else { panic!() };
        assert!((p.fov.to_degrees() - a as f32).abs() < 1e-3, "{a}:{}", p.fov.to_degrees());
    }
}

/// 按鍵設定:換鍵、撞到就對調、不能用的不收;存成文字讀回來一樣,壞掉的行不管
#[test]
fn key_binds_swap_and_round_trip() {
    use crate::bind::{ACTS, Act, Binds};
    use bevy::prelude::KeyCode;
    for (i, x) in ACTS.iter().enumerate() {
        assert_eq!(x.0 as usize, i, "ACTS 的順序跟 Act 一樣");
        assert!(crate::bind::key_name(x.3).is_some());
    }
    let mut b = Binds::DEFAULT;
    assert_eq!(b.set(Act::Jump, KeyCode::KeyH), Ok(None));
    assert_eq!(b.set(Act::Use, KeyCode::KeyF), Ok(Some(Act::Fly)), "F 本來是飛行");
    assert_eq!((b.key(Act::Use), b.key(Act::Fly)), (KeyCode::KeyF, KeyCode::KeyE));
    assert_eq!(b.set(Act::Use, KeyCode::KeyF), Ok(None), "換成自己原本的鍵");
    assert_eq!(b.set(Act::Bag, KeyCode::ShiftRight), Ok(Some(Act::Run)), "左右 Shift 算同一顆");
    let same = b;
    for k in [KeyCode::Escape, KeyCode::Enter, KeyCode::Tab, KeyCode::Digit1, KeyCode::SuperLeft] {
        assert_eq!(b.set(Act::Jump, k), Err(()));
    }
    assert_eq!(b, same);
    assert_eq!(Binds::from_text(&b.to_text()), b);
    assert_eq!(Binds::from_text("亂寫\njump\njump Escape\nnope KeyG\n"), Binds::DEFAULT);
    // 兩個動作寫同一個鍵:讀進來還是一個動作一個鍵
    let d = Binds::from_text("jump KeyG\nuse KeyG\n");
    let mut ks: Vec<String> = ACTS.iter().map(|x| format!("{:?}", d.key(x.0))).collect();
    ks.sort();
    ks.dedup();
    assert_eq!(ks.len(), ACTS.len());
}

/// 設定按鍵頁:等新按鍵時按 Esc 是取消,別的系統看不到這一下,按住重送也不會又算一次;離開那一頁就不等了
#[test]
fn ecs_key_capture_swallows_the_press() {
    use crate::bind::{Act, Binds, now};
    use crate::jobs::Page;
    use crate::ui::Inv;
    use bevy::prelude::*;
    let (mut w, _) = title_world();
    let sys = w.register_system(crate::bind::capture);
    let mut go = |open: bool, page: Page, k: KeyCode| {
        let mut inv = w.resource_mut::<Inv>();
        (inv.open, inv.page, inv.key_wait) = (open, page, Some(Act::Jump));
        let mut b = w.resource_mut::<ButtonInput<KeyCode>>();
        b.reset_all();
        b.press(k);
        w.run_system(sys).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>().press(k);
        (w.resource::<Inv>().key_wait, w.resource::<ButtonInput<KeyCode>>().just_pressed(k))
    };
    assert_eq!(go(true, Page::Keys, KeyCode::Escape), (None, false));
    assert_eq!(go(true, Page::Keys, KeyCode::Enter), (Some(Act::Jump), false), "不能用的鍵:繼續等");
    assert_eq!(go(true, Page::Keys, KeyCode::Space), (None, false));
    assert_eq!(go(true, Page::Menu, KeyCode::KeyG), (None, true), "換頁就不等了");
    assert_eq!(go(false, Page::Keys, KeyCode::KeyG), (None, true));
    assert_eq!(now(), Binds::DEFAULT);
}

/// 拖刻度條:按在條上才開始,移到條外面還跟著,放開就停
#[test]
fn setting_bars_drag() {
    use crate::sfx::Sfx;
    use crate::view::{self, Bar, FOV_MAX, FOV_MIN, View, step_at};
    use bevy::prelude::*;
    use bevy::window::PrimaryWindow;
    // 15 格,每格一樣寬;兩邊超出去是最邊邊
    assert_eq!((Bar::Fov.n(), Bar::Vol.n(), Bar::Dist.n()), (15, 11, 8));
    for i in 0..15 {
        assert_eq!(step_at((i as f32 + 0.5) / 15.0, 15), i);
    }
    assert_eq!((step_at(-3.0, 15), step_at(1.0, 15), step_at(9.0, 15)), (0, 14, 14));

    let mut app = App::new();
    let mut inv = crate::ui::Inv::new(Bag::default(), 0);
    inv.open = true;
    inv.dirty = false;
    let dir = std::env::temp_dir().join(format!("voxel-bars-{}", std::process::id()));
    let mut sfx = Sfx::default();
    sfx.load_vol(&dir);
    app.insert_resource(inv).insert_resource(sfx).insert_resource(View::load(&dir)).init_resource::<ButtonInput<MouseButton>>().add_systems(Update, view::drag);
    let win = app.world_mut().spawn((Window::default(), PrimaryWindow)).id();
    // 條:中心 (300, 100),150 × 28 → 左邊在 225,一格 10
    let node = ComputedNode { size: Vec2::new(150.0, 28.0), ..default() };
    app.world_mut().spawn((node, UiGlobalTransform::from_translation(Vec2::new(300.0, 100.0)), Bar::Fov));
    // 音量的條在上面:中心 (300, 60),110 × 28 → 左邊在 245,一格 10
    let node = ComputedNode { size: Vec2::new(110.0, 28.0), ..default() };
    app.world_mut().spawn((node, UiGlobalTransform::from_translation(Vec2::new(300.0, 60.0)), Bar::Vol));
    let mut go = |x: f64, y: f64, btn: Option<bool>| {
        app.world_mut().get_mut::<Window>(win).unwrap().set_physical_cursor_position(Some(bevy::math::DVec2::new(x, y)));
        let mut m = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        m.clear();
        match btn {
            Some(true) => m.press(MouseButton::Left),
            Some(false) => m.release(MouseButton::Left),
            None => {}
        }
        app.update();
        let w = app.world_mut();
        let dirty = std::mem::take(&mut w.resource_mut::<crate::ui::Inv>().dirty);
        (w.resource::<View>().fov, w.resource::<Sfx>().vol_step(), dirty)
    };
    // (滑鼠在哪, 這一格按下 Some(true) / 放開 Some(false), 之後幾度);音量都不動
    let mut last = 45;
    for (x, y, btn, want) in [
        (355.0, 100.0, None, 45),
        (100.0, 100.0, Some(true), 45), // 按在條外面:不算
        (355.0, 100.0, None, 45),       // 按著滑進來也不算
        (355.0, 100.0, Some(false), 45),
        (355.0, 100.0, Some(true), 95), // 按在第 14 格
        (290.0, 100.0, None, 60),       // 拖
        (290.0, 400.0, None, 60),       // 上下跑掉還是跟著左右
        (900.0, 400.0, None, FOV_MAX),
        (10.0, 5.0, None, FOV_MIN),
        (310.0, 100.0, None, 70),
        (310.0, 100.0, Some(false), 70),
        (230.0, 100.0, None, 70), // 放開了:不跟
    ] {
        assert_eq!(go(x, y, btn), (want, 8, want != last), "滑鼠在 ({x}, {y})、{btn:?}:變了才重畫");
        last = want;
    }
    // 音量:(…, 之後第幾格);拖到視野角度的條上面也只動音量
    for (x, y, btn, want) in [
        (250.0, 60.0, Some(true), 0), // 最左邊是靜音
        (300.0, 60.0, None, 5),
        (900.0, 100.0, None, 10),
        (280.0, 100.0, None, 3),
        (280.0, 100.0, Some(false), 3),
        (340.0, 60.0, None, 3),
    ] {
        let (fov, vol, _) = go(x, y, btn);
        assert_eq!((fov, vol), (70, want), "滑鼠在 ({x}, {y})、{btn:?}");
    }
    save::flush();
    let mut sfx = Sfx::default();
    sfx.load_vol(&dir);
    assert_eq!((View::load(&dir).fov, sfx.vol_step()), (70, 3), "放開時存檔");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 每一種物品都在創造模式的目錄裡,而且只出現一次;除了拿不到手上的方塊狀態
#[test]
fn creative_catalog_lists_every_item() {
    let list: Vec<Id> = crate::creative::catalog().into_iter().flat_map(|(_, v)| v).collect();
    let hidden = |id: Id| {
        let Ok(b) = u8::try_from(id) else { return false };
        if id >= 100 {
            return false;
        }
        // 耕地用鋤頭、水和岩漿用銅壺、雜草自己長;上半磚、斜坡和箱子的各個方向放下去才決定
        is_farm(b) || matches!(b, WATER | LAVA | TALL | SLAB_ROOF_T | SLAB_WOOD_T)
            || (is_slope(b) && id != items::STEEP && id != items::GENTLE)
            || (is_chest(b) && b != CHEST0)
            || (is_door(b) && b != DOOR0)
    };
    let name = |v: Vec<Id>| v.into_iter().map(|id| format!("{id} {}", items::name(id))).collect::<Vec<_>>();
    let missing: Vec<Id> = items::all().into_iter().filter(|id| !hidden(*id) && !list.contains(id)).collect();
    assert!(missing.is_empty(), "目錄漏了:{:?}", name(missing));
    let odd: Vec<Id> = list.iter().copied().filter(|&id| hidden(id) || list.iter().filter(|&&q| q == id).count() > 1).collect();
    assert!(odd.is_empty(), "不該有或重複:{:?}", name(odd));
}

#[test]
fn creative_catalog_has_only_real_items() {
    let mut n = 0;
    for (name, ids) in crate::creative::catalog() {
        assert!(!ids.is_empty(), "{name} 是空的");
        for id in ids {
            assert!(crate::items::exists(id), "{name}:{id} 不存在");
            assert!(!crate::items::name(id).is_empty(), "{name}:{id} 沒有名字");
            n += 1;
        }
    }
    println!("創造模式目錄 {n} 樣");
    let t = crate::creative::to_text(true, &[1, 2, 3, 4, 5, 9999], LANTERN as Id);
    // 不存在的編號:整排回到預設
    assert_eq!(crate::creative::from_text(&t), (true, crate::creative::CINV0, LANTERN as Id));
    assert_eq!(crate::creative::from_text("1\n1 2 3 4 5 6\n").2, 0, "舊存檔沒有第三行");
}

#[test]
fn market_sells_and_buys_and_gear_saves() {
    use crate::items::{Bag, Slot};
    let mut bag = Bag::default();
    let mut coins = 0;
    let crop = crate::farm::CROP_ITEM0;
    bag.s[0] = Slot::new(crop, 10);
    let one = crate::market::sell_price(crop, 0, 0);
    assert!(one > 0);
    assert_eq!(crate::market::sell_slot(&mut bag, &mut coins, 0, false, 0), one);
    assert_eq!(bag.s[0].n, 9);
    let all = crate::market::sell_slot(&mut bag, &mut coins, 0, true, 0);
    assert_eq!(all, one * 9);
    assert!(bag.s[0].is_empty());
    assert_eq!(coins, one * 10);
    // 錢不夠買不了、夠就買得到
    let f = crate::farm::Farm::default();
    let (id, price) = crate::market::shop_list(&f)[0];
    let mut poor = price - 1;
    assert!(crate::market::buy(&mut bag, &mut poor, id, price, 1).is_err());
    assert_eq!(crate::market::buy(&mut bag, &mut coins, id, price, 1), Ok(1));
    assert_eq!(bag.count(id), 1);
    // 穿在身上的裝備存起來再讀回來一樣
    let mut w = crate::gear::Worn::default();
    w.s[1] = Slot { id: crate::gear::id(3, 1), n: 1, g: 2 * crate::gear::G24 + 77 };
    w.changed();
    let back = crate::gear::Worn::from_text(&w.to_text());
    assert_eq!(back.s, w.s);
    assert_eq!(back.effs(), w.effs());
}

#[test]
fn boss_needs_its_region_and_drops_when_beaten() {
    let w = flat_world(2, 20);
    let mut mm = crate::mobs::Mobs::new(7);
    let mut m = mobs::Herd::alone(&mut mm);
    let p = [0.5, 21.0, 0.5];
    assert!(m.spawn_boss(&w, 0, 0, 1, false, p, 0.0, None).is_err(), "在別的地區叫不出來");
    assert!(m.spawn_boss(&w, 0, 0, 0, true, p, 0.0, None).is_err(), "和平模式叫不出來");
    assert!(m.spawn_boss(&w, 0, 0, 0, false, p, 0.0, None).is_ok());
    assert!(m.boss_near(p, 48.0).is_some());
    let mut out = crate::mobs::Out::default();
    let i = m.list.iter().position(|q| q.kind().boss.is_some()).unwrap();
    let k = m.list[i].k;
    assert!(!m.hurt(i, 99_999, 0.0, 1.0, &mut out) && m.list[i].hp == m.list[i].mx, "出場的時候打不到");
    m.list[i].en = 0.0;
    assert!(m.hurt(i, 99_999, 0.0, 1.0, &mut out));
    assert_eq!(out.boss_down.len(), 1);
    assert_eq!(out.boss_down[0].k, k);
    assert!(m.boss_near(p, 48.0).is_none());
}

/// 強化 Boss:打倒過黃泉才有,一輪比一輪血多、打得痛,最多五輪;設定關掉就叫出原本的
#[test]
fn boss_rounds_get_stronger() {
    use crate::arena::{ROUNDS, Rounds, YOMI};
    use crate::gear::{RARITY, Src, clean, rarity, roll};
    let mut r = Rounds::default();
    assert_eq!(r.next(0), 0, "還沒打倒黃泉");
    r.open = true;
    r.done = [0, 2, 5, 0, 0, 4];
    assert_eq!([0, 1, 2, YOMI].map(|k| r.next(k)), [1, 3, 5, 5]);
    r.off = true;
    assert_eq!(r.next(1), 0);
    let w = flat_world(2, 20);
    let mut mm = crate::mobs::Mobs::new(7);
    let mut m = mobs::Herd::alone(&mut mm);
    for reg in 0..=YOMI {
        let mut last = (0, 0);
        for n in 0..=ROUNDS {
            let s = m.spawn_boss(&w, reg, n, reg, false, [0.5, 21.0, 0.5], 0.0, None).unwrap();
            let i = m.list.iter().position(|q| q.kind().boss.is_some()).unwrap();
            let b = &m.list[i];
            let kd = b.kind();
            let (hp, bite) = (b.mx, b.dmg(kd.dmg));
            assert_eq!(b.hp, b.mx);
            assert!(hp > last.0 && bite > last.1, "{s}");
            last = (hp, bite);
            if n == 0 {
                assert_eq!((hp, bite, s), (kd.hp, kd.dmg, format!("{} 出現了!", kd.n)));
            } else {
                assert_eq!(s, format!("{} 強化 {n} 出現了!", kd.n));
                // 滿級、史詩到神話的裝備:砍幾刀才倒、被咬幾下會倒(見 strengthen)
                let k = (n - 1) as f32 / (ROUNDS - 1) as f32;
                let (hit, body, def) = (53.0 + 11.0 * k, 50.0 + 16.0 * k, 0.57 + 0.03 * k);
                let (cuts, bites) = (hp as f32 / hit, body / (bite as f32 * (1.0 - def)).round());
                assert!(cuts > 40.0 && cuts < 135.0 && bites > 4.0, "{s} {cuts} {bites}");
            }
            // 第一次叫的演完整的,之後都演短的
            assert_eq!(m.list[i].en, if n == 0 { crate::entrance::FULL } else { crate::entrance::SHORT });
            m.list[i].en = 0.0;
            let mut out = crate::mobs::Out::default();
            assert!(m.hurt(i, 99_999, 0.0, 1.0, &mut out));
            assert_eq!((out.boss_down[0].round, m.boss_near([0.5, 21.0, 0.5], 48.0).is_none()), (n, true));
        }
    }
    // 掉的裝備:強化的只有傳說和神話,第五輪一定是神話;一般 Boss 掉不到神話
    let mut seed = 5u32;
    let mut rnd = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let mut share = |src| {
        let mut n = [0; RARITY.len()];
        for _ in 0..4000 {
            let g = roll(src, &mut rnd);
            assert_eq!(clean(crate::gear::id(2, 0), g), g, "存檔讀回來一樣");
            n[rarity(g)] += 1;
        }
        n.map(|v| v / 40)
    };
    assert_eq!(share(Src::Boss)[5], 0);
    let top: Vec<i32> = (1..=ROUNDS).map(|n| share(Src::Strong(n))).map(|s| {
        assert_eq!(s[..4], [0; 4]);
        s[5]
    }).collect();
    assert!(top.windows(2).all(|w| w[0] < w[1]) && top[0] > 10 && top[4] == 100, "{top:?}");
}

/// 打倒強化 Boss:記下打過第幾輪、東西比較多;打倒黃泉就開放;創造模式打倒的不算
#[test]
fn ecs_beating_bosses_counts_rounds() {
    use crate::arena::YOMI;
    use bevy::prelude::*;
    let mut w = game_world();
    let run = w.register_system(|h: In<(usize, u8, bool)>, mut inv: ResMut<crate::ui::Inv>, mut g: crate::Game| {
        let (reg, n, creative) = *h;
        let mut m = crate::mobs::Mob::new(1, crate::mobs::Mobs::boss_kind(reg), 8.5, 11.0, 8.5);
        m.strengthen(n);
        inv.creative = creative;
        let before = g.drops.born.len();
        crate::act::give_loot(&mut g, &mut inv, [8.5, 11.0, 8.5], crate::mobs::Out { boss_down: vec![m], ..Default::default() });
        let got: Vec<crate::items::Slot> = g.drops.born[before..].iter().map(|d| d.s).collect();
        (got.iter().filter(|s| crate::gear::of(s.id).is_some()).count(), g.story.rounds)
    });
    let mut beat = |reg, n, cre| w.run_system_with(run, (reg, n, cre)).unwrap();
    let (gear, r) = beat(0, 0, false);
    assert_eq!((gear, r.open, r.next(0)), (1, false, 0));
    assert!(!beat(YOMI, 0, true).1.open, "創造模式不算");
    let (gear, r) = beat(YOMI, 0, false);
    assert_eq!((gear, r.open, r.next(0), r.next(YOMI)), (2, true, 1, 1), "開放了");
    assert_eq!(beat(0, 1, true).1.next(0), 1, "創造模式不算");
    assert_eq!(beat(0, 1, false).1.next(0), 2);
    let (gear, r) = beat(0, 5, false);
    assert_eq!((gear, r.next(0), r.next(1)), (2, 5, 1), "第三輪起多一件;五輪打完一直是第五輪");
    // 成就看的:打到最深的第幾輪、五輪都打完的有幾隻
    let see = w.register_system(|g: crate::Game| {
        let c = crate::tutorial::prog_ctx(&g);
        (c.round, c.round_all)
    });
    assert_eq!(w.run_system(see).unwrap(), (5, 1));
}

#[test]
fn village_quests_main_story_and_daily_jobs() {
    use crate::prog::Ev;
    use crate::village::{Now, Quests, def, daily_id};
    let found = [0usize, 3, 5];
    let w = Now { day: 4, found: &found, peace: false, reg: 0b11, tamed_kinds: 0 };
    let none = |_| 0u32;
    let mut q = Quests::default();
    // 村長:第一章
    assert_eq!(q.offer(0, &w), "m0");
    assert_eq!(q.mark(0, &w, &none), '!');
    assert!(q.accept("m0").is_some());
    assert!(q.accept("m0").is_none(), "不能接兩次");
    assert_eq!(q.offer(0, &w), "");
    for _ in 0..4 {
        assert!(q.note(Ev::Kill(4), 1).is_empty());
    }
    assert!(q.note(Ev::Kill(5), 1).is_empty(), "別的怪不算");
    assert_eq!(q.note(Ev::Kill(4), 1).len(), 1);
    assert_eq!(q.list[0].step, 1);
    assert!(q.note(Ev::Boss(1), 1).is_empty(), "別的 Boss 不算");
    q.note(Ev::Boss(0), 1);
    assert_eq!(q.mark(0, &w, &none), '✓');
    let (give, d) = q.hand_in("m0", 4, &none).unwrap();
    assert!(give.is_none());
    assert_eq!(d.r.0, 150);
    assert_eq!(q.ch, 1);
    assert_eq!(q.offer(0, &w), "m1");
    // 三個村民的日常:每個 id 都讀得懂,同一天一樣、做完了當天不再給
    for day in 1..60 {
        let w = Now { day, found: &found, peace: false, reg: 0b11, tamed_kinds: day % 2 };
        for i in 1..5 {
            let id = daily_id(i, &w);
            assert!(def(&id).is_some(), "第 {day} 天村民 {i}:{id}");
            assert_eq!(daily_id(i, &w), id);
        }
    }
    let id = "d1_give_303_5";
    assert!(q.accept(id).is_some());
    assert_eq!(q.mark(1, &w, &|_| 3), ' ');
    assert_eq!(q.mark(1, &w, &|_| 5), '✓');
    let (give, _) = q.hand_in(id, 4, &|_| 5).unwrap();
    assert_eq!(give, Some((303, 5)));
    assert_eq!(q.offer(1, &w), "", "今天做完了");
    let w5 = Now { day: 5, ..w };
    assert!(!q.offer(1, &w5).is_empty(), "明天又有");
    // 和平模式:獵人沒事
    assert_eq!(daily_id(2, &Now { peace: true, ..w }), "");
    // 存起來再讀回來一樣;壞掉的 id 丟掉
    q.accept("d2_kill_-1_8");
    q.note(Ev::Kill(0), 3);
    let t = q.to_text();
    assert_eq!(Quests::from_text(&t), q);
    assert!(Quests::from_text(&(t + "dx_bad 0 0\nm99 0 0\n")).list.len() == q.list.len());
}

/// 打倒 Boss 回去找村長,還沒交任務時他說那道風的事;無名神社交完接到黑色鳥居的伏筆
#[test]
fn chief_tells_you_the_wind_came_back() {
    use crate::prog::Ev;
    use crate::village::{self, AFTER, MAIN, Now, Quests, WIND};
    let w = Now { day: 4, found: &[], peace: false, reg: 31, tamed_kinds: 0 };
    let none = |_| 0u32;
    let hint = |_: usize| String::new();
    let say = |q: &Quests| village::talk(q, 0, &w, false, true, &none, &hint).0;
    let mut q = Quests { gift: true, ..Default::default() };
    for (r, line) in WIND.iter().enumerate() {
        let id = format!("m{r}");
        q.accept(&id).unwrap();
        for k in 0..crate::mobs::KINDS.len() {
            q.note(Ev::Kill(k), 20);
        }
        if r == crate::arena::SKY {
            q.note(Ev::Boss(r), 1);
            assert_eq!(q.list[0].step, 0, "要先走到神社");
            q.note(Ev::Sky, 1);
            assert!(say(&q).contains("鏡子"));
        } else if matches!(r, crate::faceless::WALK | crate::mirror::DUSK | crate::cloud::HEAVEN) {
            q.note(Ev::Boss(r), 1);
            assert_eq!(q.list[0].step, 0, "要先去看鳥居");
            assert!(say(&q).contains("色的鳥居"));
        } else {
            assert!(say(&q).contains("作亂"), "第 {r} 章還沒打 Boss");
        }
        if matches!(r, crate::faceless::WALK | crate::mirror::DUSK | crate::cloud::HEAVEN) {
            q.note(Ev::Sky, 1);
        }
        q.note(Ev::Boss(r), 1);
        assert_eq!(say(&q), *line);
        q.hand_in(&id, 4, &none).unwrap();
    }
    assert_eq!(q.ch, MAIN as u32);
    assert_eq!(say(&q), AFTER);
    assert_eq!(say(&Quests::from_text("quest1\n10\n- - - -\ngift\n")), AFTER);
    assert_eq!(Quests::from_text("quest1\n7\n- - - -\ngift\n").offer(0, &w), "m7", "打完第七章的存檔接得到第八章");
    // 以前黃泉打完就沒有了的存檔:接得到第七章
    let old = Quests::from_text("quest1\n6\n- - - -\ngift\n");
    assert_eq!(old.offer(0, &w), "m6");
    assert!(say(&old).contains("沒有名字的神社"));
}

/// 「風回來了」每一區只跳第一次,黃泉和創造模式不跳;每次都要告訴一起打的人
#[test]
fn ecs_wind_comes_back_only_once() {
    use bevy::prelude::*;
    let mut w = game_world();
    let run = w.register_system(|h: In<(usize, bool)>, mut inv: ResMut<crate::ui::Inv>, mut g: crate::Game| {
        let (reg, creative) = *h;
        let m = crate::mobs::Mob::new(1, crate::mobs::Mobs::boss_kind(reg), 8.5, 11.0, 8.5);
        inv.creative = creative;
        inv.toasts.clear();
        crate::act::give_loot(&mut g, &mut inv, [8.5, 11.0, 8.5], crate::mobs::Out { boss_down: vec![m], ..Default::default() });
        let told: Vec<(usize, bool)> = std::mem::take(&mut g.story.fell).iter().map(|f| (f.0, f.2)).collect();
        (inv.toasts.iter().any(|t| format!("{t:?}").contains("的風回來了")), told)
    });
    let mut beat = |reg, cre| w.run_system_with(run, (reg, cre)).unwrap();
    assert_eq!(beat(0, true), (false, vec![]), "創造模式不算");
    assert_eq!(beat(0, false), (true, vec![(0, true)]));
    assert_eq!(beat(0, false), (false, vec![(0, false)]), "第二次不跳");
    assert_eq!(beat(4, false), (true, vec![(4, true)]));
    assert_eq!(beat(crate::arena::YOMI, false), (false, vec![(crate::arena::YOMI, false)]));
}

/// 風只吹在打倒過 Boss 的那一區:別的地區、地底都沒有;打倒的那一刻馬上來一陣大的
#[test]
fn ecs_wind_blows_where_the_boss_fell() {
    use crate::wind::{self, Wind};
    use bevy::prelude::*;
    let mut w = game_world();
    let reg = w.resource::<crate::Terrain>().0.region_at_world(0, 0) as u8;
    let me = w.spawn(someone(0.5, 11.0, 0.5)).id();
    let run = w.register_system(wind::tick);
    let go = |w: &mut bevy::ecs::world::World, secs: u32| {
        let mut most = 0f32;
        for _ in 0..secs * 10 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
            w.run_system(run).unwrap();
            most = most.max(w.resource::<Wind>().k);
        }
        (w.resource::<Wind>().k, most)
    };
    assert_eq!(go(&mut w, 60), (0.0, 0.0), "一隻都還沒打倒");
    w.resource_mut::<crate::Story>().boss_beaten = !(1 << reg) & 31;
    assert_eq!(go(&mut w, 60), (0.0, 0.0), "打倒的是別區的");
    w.resource_mut::<crate::Story>().boss_beaten |= 1 << reg;
    assert!(go(&mut w, 5).0 > 0.9, "剛回來:一陣大的");
    let (_, most) = go(&mut w, 60);
    let u = w.resource::<Wind>().uniform();
    assert!(most > 0.8 && u.z > 0.2, "之後一陣一陣的,不會停:{most} {}", u.z);
    assert!((u.xy().length() - 1.0).abs() < 1e-3);
    w.get_mut::<crate::Me>(me).unwrap().body.pos[1] = -20.0;
    assert_eq!(go(&mut w, 40).0, 0.0, "地底沒有風");
}

/// 叫風帶路:旗子、藏寶圖、召喚石、主線照順序挑;往那邊吹 8 秒就停;到了旗子就不用再帶
#[test]
fn ecs_wind_shows_the_way() {
    use crate::atlas::Atlas;
    use crate::items::{BOSS0, Slot, TREASURE_MAP};
    use crate::ui::Inv;
    use crate::wind::{self, Wind};
    use bevy::prelude::*;
    let mut w = game_world();
    w.init_resource::<ButtonInput<KeyCode>>();
    let me = w.spawn(someone(0.5, 11.0, 0.5)).id();
    let (call, tick) = (w.register_system(wind::call), w.register_system(wind::tick));
    let press = |w: &mut bevy::ecs::world::World| {
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        w.resource_mut::<ButtonInput<KeyCode>>().press(crate::bind::now().key(crate::bind::Act::Wind));
        w.run_system(call).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        w.resource::<Wind>().leading()
    };
    let blow = |w: &mut bevy::ecs::world::World, secs: u32| {
        for _ in 0..secs * 10 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
            w.run_system(tick).unwrap();
        }
        (w.resource::<Wind>().dir, w.resource::<Wind>().leading())
    };
    {
        let mut st = w.resource_mut::<crate::Story>();
        st.boss_beaten = 0;
        st.arenas.clear();
        st.plan = [Some([300, 0]), Some([0, -400]), None, None, None];
        st.born_npcs = vec![crate::village::Spot { x: 40.0, y: 11.0, z: 0.0, a: 0.0 }];
        *w.resource_mut::<crate::village::Quests>() = Default::default();
    }
    assert_eq!(press(&mut w), None, "還沒有風");
    w.resource_mut::<crate::Story>().boss_beaten = 1;
    assert_eq!(press(&mut w), Some([40.0, 0.0]), "還沒接主線:去找村長");
    let (dir, _) = blow(&mut w, 3);
    assert!(dir.x > 0.98, "往東吹:{dir}");
    // 正對面也轉得過去
    w.resource_mut::<crate::Story>().born_npcs[0].x = -40.0;
    press(&mut w);
    let (dir, _) = blow(&mut w, 3);
    assert!(dir.x < -0.98, "往西吹:{dir}");
    assert_eq!(blow(&mut w, 6).1, None, "吹完就停");
    // 接了第二章:大天狗的祭壇(還沒蓋,用預定的位置)
    {
        let mut q = w.resource_mut::<crate::village::Quests>();
        q.ch = 1;
        q.accept("m1").unwrap();
    }
    assert_eq!(press(&mut w), Some([0.5, -399.5]));
    // 手上拿著草原的召喚石、看過的藏寶圖:照手上的
    let sel = w.resource::<Inv>().sel;
    w.resource_mut::<Inv>().bag.s[sel] = Slot::new(BOSS0, 1);
    assert_eq!(press(&mut w), Some([300.5, 0.5]));
    let mut map = Slot::new(TREASURE_MAP, 1);
    map.g = crate::treasure::pack([60, 90]);
    w.resource_mut::<Inv>().bag.s[sel] = map;
    assert_eq!(press(&mut w), Some([60.5, 90.5]));
    // 在地圖上選了旗子:不用按鍵就開始吹,而且最優先
    {
        let mut a = w.resource_mut::<Atlas>();
        a.marks = crate::marks::from_text("-70 -80 0 家\n");
        a.to = Some([-70, -80]);
    }
    w.run_system(call).unwrap();
    assert_eq!(w.resource::<Wind>().leading(), Some([-69.5, -79.5]));
    // 走到了:旗子不用再帶
    w.get_mut::<crate::Me>(me).unwrap().body.pos = [-66.0, 11.0, -80.0];
    assert_eq!(press(&mut w), None);
    assert_eq!(w.resource::<Atlas>().to, None);
    // 地底叫不出來
    w.get_mut::<crate::Me>(me).unwrap().body.pos = [0.0, -20.0, 0.0];
    assert_eq!(press(&mut w), None);
}

/// 飄的東西:沒風不送空的網格;有風才有;不會穿進石頭裡
#[test]
fn ecs_petals_fly_only_in_the_open() {
    use crate::wind::{self, Blowing, Wind};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    let mut w = game_world();
    w.insert_resource(Assets::<Mesh>::default());
    w.insert_resource(Assets::<StandardMaterial>::default());
    let me = w.spawn((someone(0.5, 11.0, 0.5), Transform::from_xyz(0.5, 12.5, 0.5))).id();
    w.run_system_once(wind::setup).unwrap();
    let mut q = w.query_filtered::<&Visibility, With<Blowing>>();
    let mut run = |w: &mut bevy::ecs::world::World, k: f32, secs: u32| {
        for _ in 0..secs * 20 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(50));
            w.resource_mut::<Wind>().k = k;
            w.run_system_once(wind::draw).unwrap();
            assert!(w.resource::<Assets<Mesh>>().iter().all(|(_, m)| m.count_vertices() > 0), "不能有空的網格");
        }
        (*q.single(w).unwrap(), w.resource::<Wind>().flying())
    };
    assert_eq!(run(&mut w, 0.0, 2), (Visibility::Hidden, 0));
    let (v, n) = run(&mut w, 1.0, 4);
    assert!(v == Visibility::Inherited && n > 20, "{n} 片");
    assert_eq!(run(&mut w, 0.0, 12), (Visibility::Hidden, 0), "風停了就藏起來");
    // 在地底:一片都沒有
    w.get_mut::<Transform>(me).unwrap().translation.y = -20.0;
    assert_eq!(run(&mut w, 1.0, 4), (Visibility::Hidden, 0));
}

/// 三個地方的欄位順序要一樣:main.rs 的 words、voxel.wesl、village.wesl
#[test]
fn shader_fields_line_up() {
    let fields = |s: &str| -> Vec<String> {
        let body = s.split("struct Voxel {").nth(1).unwrap().split('}').next().unwrap();
        body.lines().filter_map(|l| Some(l.trim().split_once(": vec4")?.0.to_string())).collect()
    };
    let a = fields(include_str!("../../assets/shaders/voxel.wesl"));
    assert_eq!(a, fields(include_str!("../../assets/shaders/village.wesl")));
    let main = include_str!("../main.rs");
    let words = main.split("let mut v = vec![").nth(1).unwrap().split(']').next().unwrap();
    assert_eq!(a, words.split(", ").map(|w| w.trim_start_matches("self.").to_string()).collect::<Vec<_>>());
}

/// 村長第六章:五章做完的舊存檔接得到,打骨武者、打倒餓者髑髏就完成,接著是第七章
#[test]
fn chief_sends_you_to_yomi_after_five_regions() {
    use crate::prog::Ev;
    use crate::village::{self, Now, Quests};
    let w = Now { day: 4, found: &[], peace: false, reg: 31, tamed_kinds: 0 };
    let none = |_| 0u32;
    let hint = |r: usize| format!("<{r}>");
    let mut q = Quests::from_text("quest1\n5\n- - - -\ngift\n");
    assert_eq!((q.offer(0, &w).as_str(), q.mark(0, &w, &none)), ("m5", '!'));
    let (say, cards) = village::talk(&q, 0, &w, false, true, &none, &hint);
    println!("{say}\n{:?} {}", cards[0].steps, cards[0].reward);
    assert!(say.contains("骨武者") && say.contains("冥骨×8") && say.contains("<5>") && cards[0].act == 'o');
    q.accept("m5").unwrap();
    q.note(Ev::Kill(16), 9);
    assert_eq!(q.list[0].step, 0, "別種妖怪不算");
    q.note(Ev::Kill(14), 8);
    assert!(village::talk(&q, 0, &w, false, true, &none, &hint).0.contains("帶到黃泉的祭壇"));
    q.note(Ev::Boss(5), 1);
    let (_, d) = q.hand_in("m5", 4, &none).unwrap();
    assert_eq!((d.r.0, q.ch, q.offer(0, &w).as_str()), (1000, 6, "m6"));
    assert_eq!(Quests::from_text(&q.to_text()), q);
}

#[test]
fn achievements_count_and_save() {
    use crate::prog::{ACH, Ctx, Ev, Prog};
    let mut p = Prog::new();
    let c = Ctx { crops_all: 32, pets_all: 13, lv_max: 30, ..Default::default() };
    assert!(p.check(&c, 1).is_empty());
    p.note(Ev::Kill(4));
    p.note(Ev::Reg(2));
    p.note(Ev::Boss(0));
    p.note(Ev::Sold(1200));
    let got: Vec<&str> = p.check(&c, 3).iter().map(|&k| ACH[k].id).collect();
    assert_eq!(got, ["out", "k1", "b1", "s1k"]);
    assert!(p.check(&c, 4).is_empty(), "拿過的不再跳");
    let back = Prog::from_text(&p.to_text());
    assert_eq!(back, p);
    assert_eq!(back.got_n(), 4);
    // 強化 Boss 和神話裝備:一步一步拿到;穿過神話重開也記得
    let mut step = |round, round_all, gr| {
        p.gr = gr;
        let got: Vec<&str> = p.check(&Ctx { round, round_all, ..c }, 5).iter().map(|&k| ACH[k].id).collect();
        got
    };
    assert_eq!(step(1, 0, 3), ["r1", "g2"]);
    assert!(step(4, 0, 3).is_empty());
    assert_eq!(step(5, 1, 4), ["r5", "g4"]);
    assert_eq!(step(5, 5, 5), ["g5"]);
    assert_eq!(step(5, 6, 5), ["r30"]);
    assert_eq!(Prog::from_text(&p.to_text()), p);
}

#[test]
fn villagers_stand_on_open_ground_near_spawn() {
    let g = terrain::Gen::new(SEED);
    let mut w = World::default();
    for cz in -2..=1 {
        for cx in -2..=1 {
            w.chunks.insert((cx, cz), g.generate((cx, cz)));
        }
    }
    let l = crate::village::place(&w, vec![]);
    assert_eq!(l.len(), 5);
    for (i, s) in l.iter().enumerate() {
        let (x, y, z) = (s.x.floor() as i32, s.y as i32, s.z.floor() as i32);
        assert!(solid(w.get(x, y - 1, z)), "村民 {i} 腳下是空的");
        assert_eq!(w.get(x, y + 1, z), AIR);
        assert!(s.x.hypot(s.z) < if i == crate::village::FISHER { 61.0 } else { 19.0 });
        for o in &l[..i] {
            assert!((o.x - s.x).hypot(o.z - s.z) >= 4.0);
        }
    }
    let back = crate::village::spots_from(&crate::village::spots_text(&l));
    assert_eq!(back.len(), 5);
    // 以前的世界只有四個人:原本的不動,補上漁夫
    let more = crate::village::place(&w, back[..4].to_vec());
    assert!(more.len() == 5 && more[..4] == back[..4]);
}

/// 網頁版存檔:tests/web-save-sample.json 是拿網頁版 index.html 原封不動的 packTile 做的
#[test]
fn web_save_imports_world_bag_job_and_more() {
    use crate::block::*;
    let im = crate::websave::parse(include_str!("../../tests/web-save-sample.json")).expect("讀得進來");
    assert_eq!(im.chunks.len(), 256, "網頁版 256 × 256 = 16 × 16 個區塊");
    let at = |x, y, z| crate::websave::block_at(&im, x, y, z).unwrap();
    // 網頁版的 (x, z) 在電腦版是 (x − 128, z − 128)
    assert_eq!(at(0, 21, 0), CHEST0);
    assert_eq!(at(-128, 21, -128), DIAMOND);
    assert_eq!(at(127, 21, 127), IRON);
    assert_eq!(at(-123, 21, -123), AIR, "電腦版沒有的編號當空氣");
    assert_eq!(at(10, 20, 10), GRASS);
    assert_eq!(at(10, 5, 10), STONE);
    assert_eq!(at(72, 63, -68), WOOD, "連續超過 256 格也對");
    assert_eq!(at(72, 20, -68), GRASS);
    assert_eq!(at(3, 21, 0), CROP0 + 14);
    let file = |n: &str| im.files.iter().find(|(k, _)| *k == n).map(|(_, t)| t.clone()).unwrap_or_default();
    // 流動的水、作物長多少、耕地濕多久、箱子
    let (cp, lx, lz) = crate::world::split(12, 12);
    let c = &im.chunks.iter().find(|(p, _)| *p == cp).unwrap().1;
    assert_eq!(c.flow[crate::world::Chunk::idx(lx, 21, lz)], 3);
    let (cp, lx, lz) = crate::world::split(3, 0);
    let c = &im.chunks.iter().find(|(p, _)| *p == cp).unwrap().1;
    assert!((c.farm[&(crate::world::Chunk::idx(lx, 21, lz) as u16)] - 0.6).abs() < 1e-6);
    assert!((c.farm[&(crate::world::Chunk::idx(lx, 20, lz) as u16)] - 24.0).abs() < 1e-6);
    let (cp, lx, lz) = crate::world::split(0, 0);
    let c = &im.chunks.iter().find(|(p, _)| *p == cp).unwrap().1;
    let ch = &c.chests[&(crate::world::Chunk::idx(lx, 21, lz) as u16)];
    assert_eq!((ch[0].id, ch[0].n), (1, 12));
    assert_eq!((ch[3].id, ch[3].g), (900, 3 * 16_777_216 + 77));
    // 存檔的檔案讀得回來
    let t = std::env::temp_dir().join(format!("voxel-websave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    let dir = t.join("main");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("player.txt"), "1 2 3 0 0 0 1 0.5 0 20").unwrap();
    let old = crate::websave::install(&im, &dir).unwrap().unwrap();
    assert!(old.ends_with("main-old-1") && old.join("player.txt").exists(), "原本的世界留著");
    let p = crate::save::load_player(&dir).unwrap();
    assert_eq!((p[0], p[1], p[2], p[6], p[7], p[8]), (0.5, 21.0, -1.75, 7.0, 0.6, 1.0));
    let bag = crate::save::load_bag(&dir).unwrap();
    assert_eq!((bag.s[0].id, bag.s[0].n), (1, 5));
    assert_eq!((bag.s[2].id, bag.s[2].g), (900, 2 * 16_777_216 + 12345));
    let r = crate::rpg::Rpg::from_text(&crate::save::load_rpg(&dir).unwrap());
    assert_eq!((r.job, r.lv, r.xp), (Some(0), 8, 120));
    assert_eq!(r.fac[0], Some(0));
    assert_eq!(r.tree[0][..3], [2, 0, 1]);
    assert_eq!(r.bar[0].map(|b| crate::rpg::SKILLS[b[1]].key), Some("charge"));
    let f = crate::farm::Farm::from_text(&crate::save::load_farm(&dir).unwrap());
    assert_eq!(f.hours, (6.0 + 0.6f32 as f64) * 24.0);
    assert!(f.discovered >> 9 & 1 == 1 && f.harvested[0] == 4 && f.buffs[0] == 30.0);
    let pets = crate::pets::Pets::from_text(&crate::save::load_pets(&dir).unwrap(), 1);
    let pet = pets.born.iter().find(|p| !p.wild).unwrap();
    assert_eq!((pet.s, pet.name.as_str(), pet.aff, pet.mode), (0, "小黑 二號", 60, 1));
    assert!((pet.x - 1.5).abs() < 1e-4 && (pet.z - 1.5).abs() < 1e-4);
    assert_eq!(file("coins.txt"), "345");
    let q = crate::village::Quests::from_text(&file("quests.txt"));
    assert_eq!((q.ch, q.list.len(), q.day[2]), (1, 1, Some(6)));
    let d = crate::dungeon::from_text(&file("dungeons.txt"));
    assert_eq!((d.len(), d[0].e, d[1].t), (2, [22, 20, 22], [-98, 6, 0]));
    assert_eq!(crate::village::spots_from(&file("npcs.txt")).len(), 4);
    assert!(file("world.txt").starts_with("w7\n1\n") && file("world.txt").ends_with("1\n"), "打倒過大唐傘、和平模式");
    let a = crate::prog::Prog::from_text(&std::fs::read_to_string(t.join("achievements.txt")).unwrap());
    assert_eq!((a.kill, a.reg, a.boss[0], a.kk[4], a.gr), (33, 3, 1, 10, 2));
    assert_eq!(std::fs::read_to_string(t.join("tut.txt")).unwrap(), "7");
    // 再匯入一次:留著的資料夾換下一個名字,成就不會變少
    let old2 = crate::websave::install(&im, &dir).unwrap().unwrap();
    assert!(old2.ends_with("main-old-2"));
    std::fs::remove_dir_all(&t).unwrap();
    // 不是網頁版存檔的檔案
    assert!(crate::websave::parse("{\"a\":1}").is_err());
    assert!(crate::websave::parse("not json").is_err());
}

// ---- ECS:不開視窗,把真的系統放進 Bevy 的 World 跑 ----

fn ecs_world() -> bevy::ecs::world::World {
    use crate::{Chunks, Clock, Says};
    let mut w = bevy::ecs::world::World::new();
    w.insert_resource(bevy::prelude::Time::<()>::default());
    w.insert_resource(flat_world(1, 10));
    w.insert_resource(Chunks {
        entities: Default::default(),
        loads: Default::default(),
        tasks: Default::default(),
        pending: Default::default(),
        torch: Default::default(),
        solid: Default::default(),
        blend: Default::default(),
    });
    w.insert_resource(crate::Stage::Play);
    w.insert_resource(Clock { rng: 1, ..Clock::new(1, 0.35, 0) });
    w.insert_resource(crate::Terrain(std::sync::Arc::new(terrain::Gen::new(SEED))));
    w.insert_resource(Says::default());
    w.insert_resource(crate::mp::Net::default());
    w.insert_resource(crate::view::View::default());
    w.init_resource::<crate::atlas::Atlas>();
    w.init_resource::<crate::wind::Wind>();
    w.insert_resource(crate::farm::Farm::default());
    w.insert_resource(crate::pets::Pets::new(SEED));
    w.insert_resource(crate::fx::Fx::default());
    w.insert_resource(crate::mobs::Health::with_hp(20, 20));
    w.insert_resource(crate::rpg::Rpg::default());
    w.insert_resource(crate::ui::Inv::new(crate::items::Bag::new_kit(), 0));
    w
}

#[test]
fn ecs_simulate_queues_remesh() {
    use bevy::ecs::system::RunSystemOnce;
    let mut w = ecs_world();
    // 世界裡改過的區塊(和一個沒載入的)交給 simulate:載入的排去重畫,沒載入的丟掉
    w.resource_mut::<World>().remesh.extend([(0, 0), (1, -1), (9, 9)]);
    w.run_system_once(crate::simulate).unwrap();
    let pending = &w.resource::<crate::Chunks>().pending;
    assert!(pending.contains(&(0, 0)) && pending.contains(&(1, -1)));
    assert!(!pending.contains(&(9, 9)));
    assert!(w.resource::<World>().remesh.is_empty());
}

#[test]
fn ecs_farming_shows_notices() {
    use bevy::ecs::system::RunSystemOnce;
    let mut w = ecs_world();
    // 換季的通知放在 Says,農場系統把它變成跳出來的通知
    {
        let mut c = w.resource_mut::<crate::Clock>();
        c.day = crate::farm::DAYS_PER_SEASON;
    }
    w.run_system_once(|mut c: bevy::prelude::ResMut<crate::Clock>, mut s: bevy::prelude::ResMut<crate::Says>| crate::new_day(&mut c, &mut s)).unwrap();
    assert_eq!(w.resource::<crate::Clock>().season(), 1);
    w.run_system_once(crate::farming).unwrap();
    assert!(w.resource::<crate::Says>().is_empty());
    assert!(w.resource::<crate::ui::Inv>().toasts.iter().any(|(s, _)| s == "夏天到了"));
}

/// 第 2 段:怪物和箭是實體。規則那邊新生的、打倒的,sync 之後才變成實體 / 拿掉
#[test]
fn ecs_mobs_are_entities() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Assets, Query, ResMut, StandardMaterial};
    use crate::mobs::{Ally, Arrow, Held, Mob};
    let mut w = bevy::ecs::world::World::new();
    w.insert_resource(Mobs::new(3));
    w.insert_resource(crate::pets::Pets::new(1));
    w.insert_resource(crate::mobview::MobLook::default());
    w.insert_resource(Assets::<StandardMaterial>::default());
    w.insert_resource(Assets::<crate::mobview::CharMaterial>::default());
    let k = melee_kind();
    {
        let mut st = w.resource_mut::<Mobs>();
        let mut h = mobs::Herd::alone(&mut st);
        h.add(k, [4.5, 11.0, 4.5]);
        h.add(k, [6.5, 11.0, 4.5]);
        h.shoot([0.5, 11.0, 0.5], [1.0, 0.0, 0.0], 5);
    }
    let count = |w: &mut bevy::ecs::world::World| {
        let m = w.query::<&Mob>().iter(w).count();
        let a = w.query::<&Arrow>().iter(w).count();
        (m, a)
    };
    assert_eq!(count(&mut w), (0, 0), "sync 之前還不是實體");
    w.run_system_once(crate::mobview::sync).unwrap();
    assert_eq!(count(&mut w), (2, 1));
    assert!(w.query::<&Arrow>().iter(&w).all(|a| a.id > 0), "箭變成實體時拿到編號");
    // 借成一排來改:打倒第一隻、第二隻掉血;同一幀裡再借一次,已經看不到打倒的那隻
    w.run_system_once(|mut st: ResMut<Mobs>, mut mq: Query<&'static mut Mob>, mut aq: Query<&'static mut Arrow>, mut lq: Query<&'static mut Ally>| {
        let mut h = mobs::herd(&mut st, &mut mq, &mut aq, &mut lq);
        assert_eq!(h.list.len(), 2);
        assert!(h.list.iter().all(|m| matches!(m, Held::Live(_))));
        h.kill(0);
        h.list[0].hp = 1;
        drop(h);
        let h = mobs::herd(&mut st, &mut mq, &mut aq, &mut lq);
        assert_eq!(h.list.len(), 1);
        assert_eq!(h.list[0].hp, 1);
    })
    .unwrap();
    w.run_system_once(crate::mobview::sync).unwrap();
    assert_eq!(count(&mut w), (1, 1));
    assert_eq!(w.query::<&Mob>().iter(&w).next().unwrap().hp, 1, "改的是實體身上的");
    // 全部清掉
    w.resource_mut::<Mobs>().clear();
    w.run_system_once(crate::mobview::sync).unwrap();
    assert_eq!(count(&mut w), (0, 0));
}

/// 第 4 段:召喚的動物、寵物和野生動物是實體;走掉的 sync 時拿掉;叫新的同一招,舊的先走
#[test]
fn ecs_pets_and_allies_are_entities() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Assets, Query, ResMut, StandardMaterial};
    use crate::mobs::{Ally, Arrow, Mob};
    use crate::pets::{Pet, Pets};
    let mut w = bevy::ecs::world::World::new();
    w.insert_resource(Mobs::new(3));
    w.insert_resource(Pets::new(1));
    w.insert_resource(crate::mobview::MobLook::default());
    w.insert_resource(Assets::<StandardMaterial>::default());
    w.insert_resource(Assets::<crate::mobview::CharMaterial>::default());
    {
        let mut st = w.resource_mut::<Mobs>();
        let mut h = mobs::Herd::alone(&mut st);
        h.summon(0, 0, 2, 30.0, [5.5, 11.0, 5.5], 1.0, 1.0, false);
    }
    {
        let mut ps = w.resource_mut::<Pets>();
        let mut pen = crate::pets::Pen::alone(&mut ps);
        pen.add(0, [3.5, 11.0, 3.5], false);
        pen.add(1, [4.5, 11.0, 3.5], true);
    }
    let count = |w: &mut bevy::ecs::world::World| (w.query::<&Ally>().iter(w).count(), w.query::<&Pet>().iter(w).count());
    assert_eq!(count(&mut w), (0, 0), "sync 之前還不是實體");
    w.run_system_once(crate::mobview::sync).unwrap();
    assert_eq!(count(&mut w), (2, 2));
    // 借成一排:野生的那隻走掉;同一招再叫一次,舊的兩隻先走
    w.run_system_once(
        |mut st: ResMut<Mobs>, mut mq: Query<&'static mut Mob>, mut aq: Query<&'static mut Arrow>, mut lq: Query<&'static mut Ally>, mut pets: crate::pets::PetsMut| {
            let mut pen = pets.pen();
            assert_eq!(pen.list.len(), 2);
            assert_eq!(pen.tamed_count(), 1);
            let k = pen.list.iter().position(|p| p.wild).unwrap();
            pen.kill(k);
            drop(pen);
            let mut h = mobs::herd(&mut st, &mut mq, &mut aq, &mut lq);
            assert_eq!(h.allies.len(), 2);
            h.summon(0, 0, 1, 30.0, [5.5, 11.0, 5.5], 1.0, 1.0, false);
            assert_eq!(h.allies.len(), 1);
        },
    )
    .unwrap();
    w.run_system_once(crate::mobview::sync).unwrap();
    assert_eq!(count(&mut w), (1, 1), "舊的兩隻走了、新的一隻變成實體;野生的走了");
    w.resource_mut::<Mobs>().clear();
    w.resource_mut::<Pets>().clear();
    w.run_system_once(crate::mobview::sync).unwrap();
    assert_eq!(count(&mut w), (0, 0));
}

/// 第 3 段:地上的東西是實體;超過上限最舊的消失;撿走的 sync 時拿掉
#[test]
fn ecs_drops_are_entities() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Assets, Query, ResMut, StandardMaterial};
    use crate::drops::{DROP_MAX, Drop};
    let mut w = bevy::ecs::world::World::new();
    w.insert_resource(Drops::default());
    w.insert_resource(crate::dropview::DropLook::default());
    w.insert_resource(Assets::<StandardMaterial>::default());
    w.insert_resource(Assets::<crate::mobview::CharMaterial>::default());
    {
        let mut d = w.resource_mut::<Drops>();
        for i in 0..DROP_MAX + 5 {
            d.spawn(Slot::new(DIRT as Id, 1), [i as f32 % 30.0, 12.0, 4.5], [0.0; 3], 0.0);
        }
    }
    w.run_system_once(crate::dropview::sync).unwrap();
    let ids = |w: &mut bevy::ecs::world::World| {
        let mut v: Vec<u32> = w.query::<&Drop>().iter(w).map(|d| d.id).collect();
        v.sort();
        v
    };
    let v = ids(&mut w);
    assert_eq!(v.len(), DROP_MAX);
    assert_eq!(v[0], 6, "最舊的 5 個消失");
    // 借成一排拿掉一個;同一幀新掉的,存檔看得到
    w.run_system_once(|mut st: ResMut<Drops>, mut q: Query<&'static mut Drop>| {
        let mut p = crate::drops::pile(&mut st, &mut q);
        p.kill(0);
        drop(p);
        st.at_feet([1.5, 11.0, 1.5], Slot::new(DIRT as Id, 3));
        assert_eq!(st.all(q.iter()).count(), DROP_MAX);
    })
    .unwrap();
    w.run_system_once(crate::dropview::sync).unwrap();
    let v = ids(&mut w);
    assert_eq!(v.len(), DROP_MAX);
    assert_eq!(v[0], 7);
    w.resource_mut::<Drops>().clear();
    w.run_system_once(crate::dropview::sync).unwrap();
    assert!(ids(&mut w).is_empty());
}

/// 第 5 段:村民、一起玩的人是實體
#[test]
fn ecs_villagers_and_players_are_entities() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Commands, ResMut};
    use crate::mp::{Net, Other, PlayerQ};
    use crate::people::{Folk, Person};
    use crate::village::Spot;
    let mut w = bevy::ecs::world::World::new();
    let sp = |x: f32| Spot { x, y: 10.0, z: 2.0, a: 0.0 };
    w.insert_resource(crate::Story { born_npcs: (0..4).map(|i| sp(i as f32)).collect(), ..Default::default() });
    w.insert_resource(crate::people::People::default());
    let n = |w: &mut bevy::ecs::world::World| w.query::<&Person>().iter(w).count();
    w.run_system_once(|st: bevy::prelude::Res<crate::Story>, q: Folk| assert_eq!(crate::people::spots(&st, &q).len(), 4, "還沒變成實體也看得到")).unwrap();
    w.run_system_once(crate::people::sync).unwrap();
    assert_eq!(n(&mut w), 4);
    w.run_system_once(|st: bevy::prelude::Res<crate::Story>, q: Folk| {
        let v = crate::people::spots(&st, &q);
        assert_eq!(v.iter().map(|s| s.x).collect::<Vec<_>>(), vec![0.0, 1.0, 2.0, 3.0], "照編號排");
    })
    .unwrap();
    w.resource_mut::<crate::Story>().clear_npcs();
    w.run_system_once(crate::people::sync).unwrap();
    assert_eq!(n(&mut w), 0, "進朋友的世界:村民拿掉");
    // 一起玩的人
    w.insert_resource(Net::default());
    let m = |w: &mut bevy::ecs::world::World| w.query::<&Other>().iter(w).count();
    w.run_system_once(|mut net: ResMut<Net>, mut q: PlayerQ, mut c: Commands| {
        net.players.push(Other::new(2, "小明", 1, [1.0, 10.0, 1.0]));
        net.players.push(Other::new(3, "小華", 2, [2.0, 10.0, 1.0]));
        crate::mp::store_players(&mut net, &mut q, &mut c);
        assert!(net.players.is_empty());
    })
    .unwrap();
    assert_eq!(m(&mut w), 2);
    // 抄進來、改位置、走一個,寫回去
    w.run_system_once(|mut net: ResMut<Net>, mut q: PlayerQ, mut c: Commands| {
        crate::mp::load_players(&mut net, &q);
        assert_eq!(net.players.iter().map(|o| o.id).collect::<Vec<_>>(), vec![2, 3]);
        net.players[0].p[0] = 9.0;
        net.players.retain(|o| o.id != 3);
        crate::mp::store_players(&mut net, &mut q, &mut c);
    })
    .unwrap();
    let left: Vec<(u32, f32)> = w.query::<&Other>().iter(&w).map(|o| (o.id, o.p[0])).collect();
    assert_eq!(left, vec![(2, 9.0)]);
    // 關房間:下次不抄,全部拿掉
    w.resource_mut::<Net>().close_room();
    w.run_system_once(|mut net: ResMut<Net>, mut q: PlayerQ, mut c: Commands| {
        crate::mp::load_players(&mut net, &q);
        assert!(net.players.is_empty());
        crate::mp::store_players(&mut net, &mut q, &mut c);
    })
    .unwrap();
    assert_eq!(m(&mut w), 0);
}

/// 把程式畫的圖倒出來(美術圖):`VOXEL_ART_DIR=目錄 cargo test export_art -- --ignored`。
/// 寫原始 RGBA 和名字表,再用別的工具拼成 PNG。平常 cargo test 不跑。
#[test]
#[ignore]
fn export_art() {
    use std::fmt::Write as _;
    use std::io::Write as _;
    let Some(dir) = std::env::var_os("VOXEL_ART_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(dir.join("icons")).unwrap();
    let tex = crate::textures::make();
    std::fs::write(dir.join("textures.rgba"), &tex).unwrap();
    // 每一層是哪些方塊的哪一面
    let mut used: Vec<Vec<String>> = vec![Vec::new(); crate::textures::LAYERS];
    for b in 1..=255u8 {
        let id = b as crate::items::Id;
        if !crate::items::exists(id) {
            continue;
        }
        for (f, side) in ["上", "側", "下"].iter().enumerate() {
            let l = crate::textures::layer(b, f);
            let s = format!("{}({side})", crate::items::name(id));
            if l < used.len() && !used[l].contains(&s) {
                used[l].push(s);
            }
        }
    }
    let mut t = String::new();
    for (l, v) in used.iter().enumerate() {
        writeln!(t, "{l}\t{}", v.join("、")).unwrap();
    }
    std::fs::write(dir.join("textures.txt"), t).unwrap();
    let icons = crate::icons::make(&tex);
    let mut ids: Vec<_> = icons.keys().copied().collect();
    ids.sort();
    let mut list = std::fs::File::create(dir.join("icons.txt")).unwrap();
    for id in ids {
        let ic = &icons[&id];
        std::fs::write(dir.join("icons").join(format!("{id}.rgba")), &ic.rgba).unwrap();
        let name = if crate::items::exists(id) { crate::items::name(id) } else { "" };
        writeln!(list, "{id}\t{}\t{name}", ic.size).unwrap();
    }
    // 角色模型:不動的樣子,每個檔是幾段網格(0 一般、1 發光、2 半透明)
    use bevy::mesh::{Indices, Mesh, VertexAttributeValues};
    std::fs::create_dir_all(dir.join("models")).unwrap();
    let dump = |out: &mut Vec<u8>, m: &Mesh, kind: u32, sc: [f32; 3]| {
        let get = |a| match m.attribute(a) {
            Some(VertexAttributeValues::Float32x3(v)) => v.iter().map(|x| x.to_vec()).collect::<Vec<_>>(),
            Some(VertexAttributeValues::Float32x4(v)) => v.iter().map(|x| x.to_vec()).collect::<Vec<_>>(),
            _ => panic!("缺屬性"),
        };
        let (pos, nrm, col) = (get(Mesh::ATTRIBUTE_POSITION), get(Mesh::ATTRIBUTE_NORMAL), get(Mesh::ATTRIBUTE_COLOR));
        let idx: Vec<u32> = match m.indices() {
            Some(Indices::U32(v)) => v.clone(),
            Some(Indices::U16(v)) => v.iter().map(|&x| x as u32).collect(),
            None => (0..pos.len() as u32).collect(),
        };
        for x in [kind, pos.len() as u32, idx.len() as u32] {
            out.extend(x.to_le_bytes());
        }
        for i in 0..pos.len() {
            for k in 0..3 {
                out.extend((pos[i][k] * sc[k]).to_le_bytes());
            }
            for v in nrm[i].iter().chain(col[i].iter()) {
                out.extend(v.to_le_bytes());
            }
        }
        for i in idx {
            out.extend(i.to_le_bytes());
        }
    };
    let mut list = String::new();
    let groups: [(&str, &[crate::mobs::Kind], bool); 3] =
        [("怪物", &crate::mobs::KINDS[..], false), ("召喚", &crate::mobs::ALLY_KINDS[..], true), ("寵物", &crate::pets::LOOKS[..], true)];
    let mut n = 0;
    for (g, kinds, pet) in groups {
        for (i, kd) in kinds.iter().enumerate() {
            let mut out = Vec::new();
            for (_, ms) in crate::mobview::bake(kd, pet) {
                for (slot, kind) in [(0, 0), (1, 1), (4, 2)] {
                    if let Some(m) = &ms[slot] {
                        dump(&mut out, m, kind, [kd.sx, kd.sy, kd.sx]);
                    }
                }
            }
            let name = if g == "寵物" { crate::pets::PETS[i].n } else { kd.n };
            let g = if g == "怪物" && kd.boss.is_some() { "Boss" } else { g };
            std::fs::write(dir.join("models").join(format!("{n}.bin")), out).unwrap();
            writeln!(list, "{n}\t{g}\t{name}").unwrap();
            n += 1;
        }
    }
    use crate::people::{BODY, EYES};
    for q in crate::village::NPCS.iter() {
        let mut all: Vec<[f32; 8]> = BODY.to_vec();
        all.extend_from_slice(crate::people::look_parts(q.look));
        all.extend_from_slice(&EYES);
        let mut out = Vec::new();
        for sw in 0..6 {
            if let Some(m) = crate::people::bake(&all, q.look, q.col, sw as f32) {
                dump(&mut out, &m, 0, [1.0; 3]);
            }
        }
        std::fs::write(dir.join("models").join(format!("{n}.bin")), out).unwrap();
        writeln!(list, "{n}\t村民\t{}", q.n).unwrap();
        n += 1;
    }
    for col in 0..8 {
        let mut all: Vec<[f32; 8]> = BODY.to_vec();
        all.extend_from_slice(&EYES);
        for x in all.iter_mut() {
            x[7] = 0.0;
        }
        let mut out = Vec::new();
        if let Some(m) = crate::people::bake(&all, crate::people::PLAYER, col, 0.0) {
            dump(&mut out, &m, 0, [1.0; 3]);
        }
        std::fs::write(dir.join("models").join(format!("{n}.bin")), out).unwrap();
        writeln!(list, "{n}\t玩家\t玩家顏色{}", col + 1).unwrap();
        n += 1;
    }
    std::fs::write(dir.join("models.txt"), list).unwrap();
}

// ---- 行為:找路、包抄、Boss 換招 ----

/// 平地上 x=12 一道 3 格高的牆(z 0..=14),牆的另一頭開著
fn wall_world() -> World {
    let mut w = flat_world(2, 10);
    for z in 0..=14 {
        for y in 11..=13 {
            w.set(12, y, z, STONE);
        }
    }
    w
}

#[test]
fn path_goes_around_a_wall() {
    use crate::path;
    let w = wall_world();
    let p = path::find(&w, [16, 11, 8], [8, 11, 8], None).expect("站得住");
    assert_eq!(*p.last().unwrap(), [8, 11, 8], "走得到");
    assert!(p.iter().any(|c| c[2] >= 15), "從牆的另一頭繞過去:{p:?}");
    assert!(!path::direct(&w, [16, 11, 8], [8.5, 11.0, 8.5], None), "直直走不過去");
    // 牆另一邊的怪物真的繞過來打到你
    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(5);
    let mut m = mobs::Herd::alone(&mut mm);
    let k = melee_kind();
    m.add(k, [16.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    run(&mut m, &e, &mut me, &mut hp, 12.0);
    let mb = m.list.iter().find(|x| x.k == k).unwrap();
    let d = (mb.x - me.pos[0]).hypot(mb.z - me.pos[2]);
    assert!(d < 3.0 && hp.hp < mobs::HP_MAX, "繞過來了:距離 {d}、血 {}", hp.hp);
    // 柱子上的人:走到最近的地方等
    let mut w2 = flat_world(2, 10);
    for y in 11..=14 {
        w2.set(8, y, 8, STONE);
    }
    let p2 = path::find(&w2, [16, 11, 8], [8, 15, 8], None).unwrap();
    let end = *p2.last().unwrap();
    assert!((end[0] - 8).abs() <= 1 && (end[2] - 8).abs() <= 1, "柱子旁邊:{end:?}");
}

#[test]
fn mobs_flank_from_both_sides() {
    // 三隻從同一邊過來:走到 3 格內時,繞著你的角度散開多少
    let w = flat_world(2, 10);
    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(9);
    let mut m = mobs::Herd::alone(&mut mm);
    let k = melee_kind();
    for z in [7.9, 8.5, 9.1] {
        m.add(k, [22.5, 11.0, z]);
    }
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    hp.wall = 999.0; // 盾牆:不會被打倒
    let mut out = Out::default();
    let mut spread = 0.0;
    for _ in 0..600 {
        m.tick(&e, &mut me, &mut hp, 0.02, &mut out);
        // 只看一開始那三隻(晚上會一直生新的)
        let three: Vec<&mobs::Mob> = m.list.iter().map(|x| &**x).filter(|x| x.id <= 3).collect();
        let a: Vec<f32> = three.iter().map(|x| (x.z - me.pos[2]).atan2(x.x - me.pos[0])).collect();
        if three.iter().all(|x| (x.x - me.pos[0]).hypot(x.z - me.pos[2]) < 3.2) {
            spread = a.iter().cloned().fold(f32::MIN, f32::max) - a.iter().cloned().fold(f32::MAX, f32::min);
            break;
        }
    }
    for x in m.list.iter().filter(|x| x.id <= 3) {
        println!("  #{} ({:.1}, {:.1}) 偏 {:?}", x.id, x.x - me.pos[0], x.z - me.pos[2], x.wp.len());
    }
    println!("三隻散開的角度:{:.0} 度", spread.to_degrees());
    assert!(spread > 1.2, "從不同方向圍過來:{:.0} 度", spread.to_degrees());
}

#[test]
fn altar_boss_stays_on_its_arena() {
    // 你站在石台外面 14 格:祭壇叫的 Boss 追到圈邊就停;沒有 home 的照舊追過來
    let w = flat_world(3, 10);
    let e = env(&w, false, false, &dark);
    let home = [0.5, 11.0, 0.5];
    let mut far = [0.0f32; 2];
    let ring = |w| crate::arena::Arena { r: 4, a: [0, 12, 0], w };
    assert_eq!(ring(10).base(), home);
    for (n, h) in [(0, Some(ring(crate::arena::SMALL))), (1, None)] {
        let mut mm = Mobs::new(5);
        let mut m = mobs::Herd::alone(&mut mm);
        let i = m.add(Mobs::boss_kind(4), [home[0], 11.0, home[2]]);
        m.list[i].home = h;
        let mut me = Player::new([home[0] + 14.0, 11.0, home[2]]);
        let mut hp = Health::default();
        hp.wall = 999.0;
        let mut out = Out::default();
        for _ in 0..500 {
            m.tick(&e, &mut me, &mut hp, 0.02, &mut out);
            let b = m.list.iter().find(|x| x.kind().boss.is_some()).unwrap();
            far[n] = far[n].max((b.x - home[0]).hypot(b.z - home[2]));
        }
    }
    println!("離石台中心最遠:有 home {:.1} 格、沒有 {:.1} 格", far[0], far[1]);
    assert!(far[0] <= ring(10).leash() + 0.01, "{far:?}");
    assert!(far[1] > ring(10).leash() + 1.5, "沒有 home 的追出去了:{far:?}");
}

#[test]
fn altar_boss_heals_only_when_nobody_is_on_its_arena() {
    // 雪女剩 3/4 血,過 5 秒:你在圍牆外 14 格 → 回血;你在石台上 3 格 → 不回;沒有 home 的不回
    let w = flat_world(3, 10);
    let e = env(&w, false, false, &dark);
    let home = [0.5, 11.0, 0.5];
    let mut got = vec![];
    let mut mx = 0;
    let ring = Some(crate::arena::Arena { r: 4, a: [0, 12, 0], w: crate::arena::SMALL });
    for (h, dx) in [(ring, 14.0), (ring, 3.0), (None, 14.0)] {
        let mut mm = Mobs::new(5);
        let mut m = mobs::Herd::alone(&mut mm);
        let i = m.add(Mobs::boss_kind(4), [home[0], 11.0, home[2]]);
        m.list[i].home = h;
        mx = m.list[i].mx;
        m.list[i].hp = mx * 3 / 4;
        let mut me = Player::new([home[0] + dx, 11.0, home[2]]);
        let mut hp = Health::default();
        hp.wall = 999.0;
        let mut out = Out::default();
        for _ in 0..250 {
            m.tick(&e, &mut me, &mut hp, 0.02, &mut out);
        }
        let b = m.list.iter().find(|x| x.kind().boss.is_some()).unwrap();
        got.push(b.hp - mx * 3 / 4);
    }
    let want = (crate::arena::HEAL * mx as f32 * 5.0) as i32;
    println!("5 秒回了:在牆外 {} 點(預期約 {want})、在石台上 {}、沒有 home {}", got[0], got[1], got[2]);
    assert!((got[0] - want).abs() <= 1, "{got:?}");
    assert!(got[1] <= 0 && got[2] <= 0, "{got:?}");
}

/// 創造模式:Boss 會追、會出招,但不扣血、不推人;一般怪物還是不理你。創造模式的客人也一樣
#[test]
fn boss_fights_creative_players_without_hurting() {
    let w = flat_world(2, 10);
    // 自己是創造模式 / 客人是創造模式(自己在 40 格外,Boss 看不到)
    for guest in [false, true] {
        let spot = [8.5, 11.0, 8.5];
        let watchers = if guest { vec![spot] } else { vec![] };
        let e = Env { watchers: &watchers, ..env(&w, false, true, &dark) };
        let mut mm = Mobs::new(4);
        let mut m = mobs::Herd::alone(&mut mm);
        m.add(Mobs::boss_kind(0), [18.5, 11.0, 8.5]);
        let boss = m.list[0].id;
        m.list[0].hp = m.list[0].mx / 2 - 1;
        let mut me = Player::new(if guest { [8.5 + 40.0, 11.0, 8.5] } else { spot });
        let start = me.pos;
        let mut hp = Health::default();
        let (mut near, mut rings) = (f32::MAX, 0);
        for _ in 0..600 {
            let mut o = Out::default();
            m.tick(&e, &mut me, &mut hp, 0.02, &mut o);
            rings += o.rings.len();
            // 碰得到的只有排在 others 後面的編號(沒有生存模式的人可以打)
            assert!(guest || o.hit_others.is_empty());
            let b = m.list.iter().find(|x| x.id == boss).expect("Boss 還在");
            near = near.min((b.x - spot[0]).hypot(b.z - spot[2]));
        }
        let reach = KINDS[Mobs::boss_kind(0)].arm(); // 跟 tick 裡近戰打得到的距離一樣
        assert!(near < reach, "客人 {guest}:追到打得到的距離({reach}),最近 {near}");
        assert!(rings >= 2, "客人 {guest}:吼叫和砸地都有");
        assert_eq!(hp.hp, hp.max, "不扣血");
        assert_eq!((me.pos, me.vx, me.vz), (start, 0.0, 0.0), "不推人");
    }
    // 一般怪物不理創造模式的人
    let e = env(&w, false, true, &dark);
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(melee_kind(), [12.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    for _ in 0..200 {
        m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
    }
    assert!((m.list[0].x - 12.5).abs() < 0.01 && (m.list[0].z - 8.5).abs() < 0.01, "沒有追過來");
}

/// 召喚符:每種一般怪物都叫得出來;大白天也不會曬死、不會自己走掉,會追創造模式的人但打不痛
#[test]
fn called_mobs_hunt_creative_players_and_stay_in_daylight() {
    let w = flat_world(2, 10);
    let e = env(&w, true, true, &dark);
    for k in mobs::normals() {
        assert_eq!(items::mob_index(items::mob_charm(k)), Some(k));
        let mut mm = Mobs::new(4);
        let mut m = mobs::Herd::alone(&mut mm);
        let mut me = Player::new([8.5, 11.0, 8.5]);
        let start = me.pos;
        m.spawn_called(&w, k, false, me.pos, 0.0).unwrap();
        let mut hp = Health::default();
        let (mut hits, mut arrows) = (0, 0);
        for _ in 0..1500 {
            m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
            assert_eq!(m.list.len(), 1, "{} 不見了", KINDS[k].n);
            hits += (m.list[0].at > 0.3) as u32;
            arrows += m.arrows.len();
        }
        assert_eq!(m.list[0].hp, KINDS[k].hp, "{} 沒有曬傷", KINDS[k].n);
        assert!(hits > 0, "{} 有出手", KINDS[k].n);
        assert_eq!(arrows > 0, KINDS[k].shoot > 0);
        assert_eq!((hp.hp, me.pos), (hp.max, start), "{}:打不痛、推不動", KINDS[k].n);
    }
    assert_eq!(items::mob_index(items::MOB0 + 9), None);
    assert_eq!(items::mob_index(crate::wings::WING0), None);
    // 和平模式不行;滿了不行
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    let p = [8.5, 11.0, 8.5];
    assert!(m.spawn_called(&w, 0, true, p, 0.0).is_err());
    assert!(m.spawn_called(&w, 9, false, p, 0.0).is_err(), "不能用來叫 Boss");
    for _ in 0..mobs::MOB_MAX {
        m.spawn_called(&w, 0, false, p, 0.0).unwrap();
    }
    assert!(m.spawn_called(&w, 0, false, p, 0.0).is_err());
}

/// 白天:晚上留下來的怪物會走掉,Boss 不會
#[test]
fn daylight_clears_leftover_mobs_but_not_the_boss() {
    let w = flat_world(2, 10);
    let e = Env { sun_el: 0.0, ..env(&w, true, true, &dark) }; // 太陽很低:不會曬死,只看會不會走掉
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(melee_kind(), [2.5, 11.0, 2.5]);
    m.add(Mobs::boss_kind(0), [12.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    for _ in 0..3000 {
        m.tick(&e, &mut me, &mut Health::default(), 0.02, &mut Out::default());
    }
    assert!(m.boss_now().is_some(), "Boss 還在");
    assert!(m.list.iter().all(|x| x.k != melee_kind()), "一般怪物走掉了");
}

#[test]
fn boss_roars_at_half_and_uses_a_second_move() {
    let w = flat_world(2, 10);
    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    let k = Mobs::boss_kind(0);
    let i = m.add(k, [12.5, 11.0, 8.5]);
    let mx = m.list[i].mx;
    m.list[i].hp = mx / 2 - 1;
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    let mut out = Out::default();
    m.tick(&e, &mut me, &mut hp, 0.02, &mut out);
    assert!(out.say.iter().any(|s| s.contains("怒吼")), "{:?}", out.say);
    assert!(m.list[i].rr > 0.0 && m.list[i].rg);
    assert_eq!(hp.hp, mobs::HP_MAX - 2, "吼叫扣 1 顆心");
    // 第二階段:大唐傘除了砸地,也會叫唐傘小僧
    hp.wall = 999.0;
    // 第二階段:大唐傘除了砸地,也會在身邊叫唐傘小僧(晚上自己生的怪在 10 格外,不算)
    let mut seen: Vec<u32> = m.list.iter().map(|x| x.id).collect();
    let (mut called, mut slams) = (0, 0);
    for _ in 0..1000 {
        let bp = m.list.iter().find(|x| x.k == k).map(|b| (b.x, b.z)).unwrap();
        let mut o = Out::default();
        physics::step(e.world, &mut me, 0.02, 0.0, 0.0, 0.0, 4.3, 0.0);
        m.tick(&e, &mut me, &mut hp, 0.02, &mut o);
        slams += o.rings.len();
        for x in m.list.iter() {
            if !seen.contains(&x.id) {
                seen.push(x.id);
                if x.k == 4 && (x.x - bp.0).hypot(x.z - bp.1) < 4.0 {
                    called += 1;
                }
            }
        }
    }
    println!("第二階段 20 秒:砸地 {slams} 次、叫出 {called} 隻唐傘小僧");
    assert!(called > 0 && slams > 0, "兩招都用了:砸地 {slams}、叫 {called}");
}

#[test]
#[ignore]
fn path_speed() {
    // 量找路要多久:迷宮一樣的地,每隔一排一道有缺口的牆
    use crate::path;
    let mut w = flat_world(2, 10);
    for x in (0..40).step_by(3) {
        for z in 0..40 {
            if (z + x * 7) % 13 != 0 {
                for y in 11..=12 {
                    w.set(x, y, z, STONE);
                }
            }
        }
    }
    let t = std::time::Instant::now();
    let mut n = 0;
    for i in 0..200 {
        let a = [1 + (i % 2) * 37, 11, 2 + i % 30];
        if let Some(p) = path::find(&w, a, [38 - (i % 2) * 37, 11, 30 - i % 25], None) {
            n += p.len();
        }
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("找 200 次路:{ms:.1} ms,一次 {:.2} ms(轉彎點共 {n} 個)", ms / 200.0);
}

// ---- 寵物的互動:坐下、討食、睡覺、蹭你、追著玩 ----

fn pet_run(ps: &mut crate::pets::Pen, w: &mut World, l: &crate::pets::Lead, sky: &crate::pets::Sky, secs: f32) -> Vec<u32> {
    let mut mm = Mobs::new(1);
    let mut herd = mobs::Herd::alone(&mut mm);
    let mut cols = vec![];
    let mut t = 0.0;
    while t < secs {
        let mut out = crate::pets::Out::default();
        let mut mo = Out::default();
        ps.tick(w, l, &[], &mut herd, sky, 0.02, &mut out, &mut mo);
        cols.extend(mo.puffs.iter().filter(|p| p.glyph).map(|p| p.col));
        t += 0.02;
    }
    cols
}

#[test]
fn pets_sit_beg_sleep_and_play() {
    use crate::pets::{self, Lead, PETS, Pets, Sky};
    let mut w = flat_world(2, 10);
    let day = Sky { dayf: 1.0, sun_el: 1.0, season: 0 };
    let night = Sky { dayf: 0.0, sun_el: -1.0, season: 0 };
    let mut pp = Pets::new(3);
    let mut ps = pets::Pen::alone(&mut pp);
    let i = ps.add(0, [11.5, 11.0, 8.5], false);
    ps.list[i].aff = 30;
    let mut l = Lead { x: 8.5, y: 11.0, z: 8.5, a: 0.0, fly: false, held: 0, dead: false };
    // 你站著不動:走到旁邊坐下
    pet_run(&mut ps, &mut w, &l, &day, 7.0);
    assert!(ps.list[i].rest > 0.9, "坐下了:{}", ps.list[i].rest);
    // 拿著牠最愛吃的:站起來、看著你跳
    l.held = PETS[0].food;
    let mut hops = 0;
    for _ in 0..100 {
        pet_run(&mut ps, &mut w, &l, &day, 0.02);
        if ps.list[i].vy > 3.0 {
            hops += 1;
        }
    }
    assert_eq!(ps.list[i].mood, 3);
    assert!(ps.list[i].rest < 0.2 && hops > 0, "討食:rest {} 跳 {hops} 次", ps.list[i].rest);
    l.held = 0;
    // 待在家、晚上:趴著睡,冒 z
    ps.list[i].mode = 1;
    (ps.list[i].hx, ps.list[i].hy, ps.list[i].hz) = (ps.list[i].x, ps.list[i].y, ps.list[i].z);
    let cols = pet_run(&mut ps, &mut w, &l, &night, 6.0);
    assert!(ps.list[i].rest > 1.5 && cols.contains(&0xbcd6ff), "睡著了:{}", ps.list[i].rest);
    // 好感高:偶爾跑過來蹭你(冒愛心)
    ps.list[i].mode = 0;
    ps.list[i].aff = 80;
    let cols = pet_run(&mut ps, &mut w, &l, &day, 90.0);
    let hearts = cols.iter().filter(|&&c| c == 0xff5d86).count();
    println!("90 秒蹭了你 {hearts} 次");
    assert!(hearts > 0);
    // 兩隻:偶爾繞著你追著玩
    let j = ps.add(2, [6.5, 11.0, 8.5], false);
    let (a, b) = (ps.list[i].id, ps.list[j].id);
    let mut both = 0;
    for _ in 0..3000 {
        pet_run(&mut ps, &mut w, &l, &day, 0.04);
        let m = |id: u32| ps.list.iter().find(|p| p.id == id).map_or(0, |p| p.mood);
        if m(a) == 2 && m(b) == 2 {
            both += 1;
        }
    }
    println!("120 秒裡追著玩 {:.1} 秒", both as f32 * 0.04);
    assert!(both > 0, "追著玩過");
}

/// 帶寵物下到地底:跟著你走,不會一直冒煙瞬移;叫牠待在家的留在原地
#[test]
fn pets_walk_with_you_underground() {
    use crate::pets::{self, Lead, Pets, Sky};
    let day = Sky { dayf: 1.0, sun_el: 1.0, season: 0 };
    for f in [11, -5, -40, Y0 + 1] {
        let mut w = flat_world(2, 30);
        for x in -30..=40 {
            for z in 0..=16 {
                for y in f..f + 5 {
                    w.set(x, y, z, AIR);
                }
            }
        }
        for mode in [0, 1] {
            let mut pp = Pets::new(3);
            let mut ps = pets::Pen::alone(&mut pp);
            let y = f as f32;
            let i = ps.add(0, [5.5, y, 8.5], false);
            let p = &mut ps.list[i];
            (p.mode, p.hx, p.hy, p.hz) = (mode, 5.5, y, 8.5);
            let mut mm = Mobs::new(1);
            let mut herd = mobs::Herd::alone(&mut mm);
            let mut l = Lead { x: 8.5, y, z: 8.5, a: 0.0, fly: false, held: 0, dead: false };
            let mut puffs = 0;
            for _ in 0..250 {
                l.x += 0.05;
                let mut mo = Out::default();
                ps.tick(&mut w, &l, &[], &mut herd, &day, 0.02, &mut crate::pets::Out::default(), &mut mo);
                puffs += mo.puffs.iter().filter(|p| !p.glyph).count();
            }
            let p = &ps.list[i];
            assert_eq!((puffs, p.y), (0, y), "地板 {f}、mode {mode}:沒有瞬移");
            let (you, home) = ((p.x - l.x).hypot(p.z - l.z), (p.x - 5.5).hypot(p.z - 8.5));
            assert!(if mode == 0 { you < 8.0 && home > 5.0 } else { home < 6.0 }, "地板 {f}、mode {mode}:離你 {you}、離家 {home}");
        }
    }
}

#[test]
fn mobs_go_around_a_wall_to_a_flying_player() {
    // 你飛在牆另一邊 6 格高:怪物還是繞過牆,走到你正下方
    let w = wall_world();
    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(5);
    let mut m = mobs::Herd::alone(&mut mm);
    let k = melee_kind();
    m.add(k, [16.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 17.0, 8.5]);
    me.flying = true;
    let mut hp = Health::default();
    for _ in 0..600 {
        me.pos = [8.5, 17.0, 8.5];
        run(&mut m, &e, &mut me, &mut hp, 0.02);
    }
    let mb = m.list.iter().find(|x| x.k == k).unwrap();
    let d = (mb.x - 8.5).hypot(mb.z - 8.5);
    println!("12 秒後在 ({:.1}, {:.1}),離你正下方 {d:.1} 格", mb.x, mb.z);
    assert!(d < 3.0, "繞到你下面了:{d}");
}

/// 檢舉的內容要有版本、房間裡的人、最近的聊天;系統訊息不放
#[test]
fn report_has_the_people_and_the_recent_chat() {
    use crate::mp::{Line, Net};
    let mut n = Net::default();
    n.chat.push(Line { who: None, text: "小明 來了".into(), age: 0.0 });
    n.chat.push(Line { who: Some(("小明".into(), 1)), text: "哈囉".into(), age: 0.0 });
    let t = n.report_text(&["小明".into(), "小華".into()]);
    for want in [concat!("版本:", env!("CARGO_PKG_VERSION"), "\n"), "房間裡的人:小明、小華\n", "小明:哈囉\n"] {
        assert!(t.contains(want), "少了「{want}」:{t}");
    }
    assert!(!t.contains("來了"), "{t}");
}

// ---- 聲音(全部是鋼琴)----

#[test]
fn every_sound_renders() {
    use crate::sound::{self, Piano, Snd};
    let p = Piano::best();
    let t0 = std::time::Instant::now();
    let mut n = 0;
    for &s in Snd::ALL {
        for v in 0..sound::variants(s) {
            let a = p.sound(s, v);
            let peak = a.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(a.len() > 1000 && peak > 0.05 && peak <= 1.0, "{}:{} 個樣本、最大 {peak}", s.name(), a.len());
            assert!(a.iter().all(|x| x.is_finite()));
            n += 1;
        }
    }
    println!("{n} 個聲音,做鋼琴加排譜共 {:.0} 毫秒", t0.elapsed().as_secs_f32() * 1000.0);
}

/// 黃泉低鳴:重複播接得起來、沒有忽大忽小;離大廳越近越大,地面上和遠的地方沒有
#[test]
fn yomi_hum_loops_smoothly_and_fades_with_distance() {
    use crate::sound::{self, Piano, SR, Snd};
    let a = Piano::best().sound(Snd::Hum, 0);
    assert_eq!(a.len(), (sound::looping(Snd::Hum) * SR) as usize);
    let step = a.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let seam = (a[0] - a[a.len() - 1]).abs();
    assert!(seam <= step, "接縫跳了 {seam},裡面最多 {step}");
    let rms: Vec<f32> = a.chunks_exact((SR * 0.5) as usize).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let (lo, hi) = rms.iter().fold((9.0f32, 0.0f32), |(l, h), x| (l.min(*x), h.max(*x)));
    println!("低鳴每半秒的音量 {lo:.3}–{hi:.3},接縫 {seam:.4}(裡面最多 {step:.4})");
    assert!(hi < lo * 3.0);
    let g = crate::terrain::Gen::new(crate::SEED);
    let y = g.yomi().unwrap();
    let hum = |dx: f32, py: f32| crate::sfx::hum_at([y.hall[0] as f32 + dx, py, y.hall[1] as f32], y.hall);
    assert_eq!((hum(0.0, -59.0), hum(0.0, 20.0), hum(90.0, -59.0)), (1.0, 0.0, 0.0));
    assert!(hum(30.0, -59.0) > hum(60.0, -59.0) && hum(60.0, -59.0) > 0.0);
    // 沿著坡道往下走,走到一半左右開始聽得到
    let path: Vec<[f32; 3]> = y.path.iter().map(|c| [(y.cp.0 * 16) as f32 + c.0 as f32, c.1 as f32, (y.cp.1 * 16) as f32 + c.2 as f32]).collect();
    let top = path.iter().filter(|p| crate::sfx::hum_at(**p, y.hall) > 0.0).map(|p| p[1]).fold(f32::MIN, f32::max);
    println!("坡道上從 y = {top} 開始聽得到");
    assert!(top < 0.0);
}

/// 匯出試聽:VOXEL_SFX_OUT=資料夾 cargo test -- --ignored sound_dump
#[test]
#[ignore]
fn sound_dump() {
    use crate::sound::{self, Piano, Snd};
    let dir = std::env::var("VOXEL_SFX_OUT").expect("VOXEL_SFX_OUT");
    std::fs::create_dir_all(&dir).unwrap();
    let p = Piano::best();
    for (i, &s) in Snd::ALL.iter().enumerate() {
        // 有好幾個版本的,接在一起聽(中間空 0.25 秒)
        let mut all = vec![];
        for v in 0..sound::variants(s) {
            all.extend(p.sound(s, v));
            all.extend(std::iter::repeat_n(0.0, (sound::SR * 0.25) as usize));
        }
        std::fs::write(format!("{dir}/{:02}-{}.wav", i + 1, s.name()), sound::wav(&all)).unwrap();
    }
    // Boss 戰的曲子:平常的一輪接發怒的一輪
    for k in 0..7 {
        let all: Vec<f32> = [false, true].into_iter().flat_map(|r| crate::tune::render(&p, k, r)).collect();
        std::fs::write(format!("{dir}/boss-{k}.wav"), sound::wav(&all)).unwrap();
    }
}

#[test]
fn weather_change_eases_in_over_about_20_seconds() {
    let mut c = crate::Clock { rng: 1, ..crate::Clock::new(1, 0.4, 0) };
    assert_eq!(c.dim(), 1.0);
    c.weather = 1; // 開始下雨
    let mut t = 0.0;
    while c.look.ov < 0.95 {
        c.ease_weather(1.0 / 60.0);
        t += 1.0 / 60.0;
    }
    assert!((15.0..25.0).contains(&t), "陰下來花了 {t:.1} 秒");
    for _ in 0..60 * 60 {
        c.ease_weather(1.0 / 60.0);
    }
    assert!((c.dim() - 0.72).abs() < 0.001, "全陰的亮度 {}", c.dim());
    c.weather = 0; // 雨停,一樣慢慢亮回來
    c.ease_weather(1.0);
    assert!(c.look.ov > 0.8);
}

/// 各地區的天氣:用一整年的時間走一遍,數每種天氣佔多少時間(印出來,也檢查大方向)
#[test]
fn region_weather_over_a_year() {
    use crate::weather::*;
    let mut s = 7u32;
    let mut rnd = move || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 8) as f32 / 16_777_216.0
    };
    let (mut wx, mut left) = ([CLEAR; 5], [0.0f32; 5]);
    let mut hours = [[0.0f32; KINDS]; 5];
    let step = 0.25; // 每 15 分鐘看一次
    let days = 28 * 4 * 10; // 十年(每季 28 天)
    for d in 0..days {
        let season = (d / 28) % 4;
        let mut hr = 0.0;
        while hr < 24.0 {
            advance(&mut wx, &mut left, season, hr, step, &mut rnd);
            for r in 0..5 {
                hours[r][wx[r] as usize] += step;
            }
            hr += step;
        }
    }
    let total = days as f32 * 24.0;
    let pct = |r: usize, k: u8| hours[r][k as usize] / total * 100.0;
    for (r, name) in ["草原", "森林", "砂丘", "火山", "雪山"].iter().enumerate() {
        let row: Vec<String> = (0..KINDS).map(|k| format!("{} {:.1}%", NAMES[k], pct(r, k as u8))).collect();
        println!("{name}: {}", row.join("  "));
    }
    assert!(pct(2, RAIN) < 7.0 && pct(2, SNOW) == 0.0, "砂丘幾乎不下雨");
    assert!(pct(4, SNOW) > 40.0, "雪山常下雪");
    assert!(pct(3, ASH) > 25.0, "火山常落灰");
    assert!(pct(0, FOG) > 2.0 && pct(2, FOG) == 0.0, "霧只在草原、森林");
    assert!(pct(0, STORM) > 1.0, "草原有雷雨");
}

/// 雨雪只落在頭上看得到天的地方:屋頂、玻璃、水擋得住,樹葉擋不住;地底當然也落不到
#[test]
fn rain_falls_only_where_the_sky_is_open() {
    use crate::weather::open_above;
    let mut w = flat_world(1, 10);
    assert!(open_above(&w, 3, 11, 3), "空地");
    assert!(!open_above(&w, 3, 5, 3), "地底");
    w.set(3, 15, 3, STONE);
    assert!(!open_above(&w, 3, 11, 3), "石頭屋頂下");
    assert!(open_above(&w, 3, 16, 3), "屋頂上面");
    w.set(4, 15, 4, GLASS);
    assert!(!open_above(&w, 4, 11, 4), "玻璃屋頂下");
    w.set(5, 15, 5, LEAF);
    assert!(open_above(&w, 5, 11, 5), "樹葉下面還是會淋到");
}

/// 晴天不送空的網格(Bevy 每收到一次就印一行警告);下雨才有網格、看得到,雨停了就藏起來
#[test]
fn ecs_no_empty_precipitation_mesh() {
    use crate::weather::{self, CLEAR, Falling, RAIN};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Assets, Mesh, StandardMaterial, Time, Transform, Visibility, With};
    let mut w = ecs_world();
    w.insert_resource(Assets::<Mesh>::default());
    w.insert_resource(Assets::<StandardMaterial>::default());
    w.insert_resource(crate::sfx::Sfx::default());
    w.insert_resource(crate::view::View::default());
    let me = crate::Me { body: Player::new([0.5, 11.0, 0.5]), yaw: 0.0, pitch: 0.0, jump_cd: 0.0, ready: true, from_save: false, space_t: -9.0 };
    w.spawn((me, Transform::from_xyz(0.5, 12.5, 0.5)));
    w.run_system_once(weather::setup).unwrap();
    let mut q = w.query_filtered::<&Visibility, With<Falling>>();
    let mut run = |w: &mut bevy::ecs::world::World, sky: u8, secs: u32| {
        w.resource_mut::<crate::Clock>().weather = sky;
        for _ in 0..secs * 10 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
            w.run_system_once(weather::update).unwrap();
            assert!(w.resource::<Assets<Mesh>>().iter().all(|(_, m)| m.count_vertices() > 0), "不能有空的網格");
        }
        (*q.single(w).unwrap(), w.resource::<Assets<Mesh>>().len())
    };
    assert_eq!(run(&mut w, CLEAR, 1), (Visibility::Hidden, 0), "一開始是晴天");
    assert_eq!(run(&mut w, RAIN, 5), (Visibility::Inherited, 1), "下雨");
    assert_eq!(run(&mut w, CLEAR, 30), (Visibility::Hidden, 1), "雨停了");
}

/// weather.txt 存五個地區的天氣、讀回來一樣;壞掉的檔不讀
#[test]
fn region_weather_saves_and_loads() {
    let mut c = crate::Clock::new(3, 0.5, 1);
    c.wx = [3, 0, 1, 5, 2];
    c.wx_left = [1.5, 2.0, 0.25, 4.0, 6.0];
    assert_eq!(crate::weather_from_text(&crate::savegame::weather_to_text(&c)), Some((c.wx, c.wx_left)));
    assert_eq!(crate::weather_from_text("1 2 3"), None);
    assert_eq!(crate::weather_from_text("9 9 9 9 9 1 1 1 1 1").unwrap().0, [5; 5], "不認得的天氣當成最後一種");
}

/// 裝成 MSIX 的版本(執行檔旁邊有 AppxManifest.xml)存檔放 Saved Games,平常開發照舊放現在的資料夾
#[test]
fn packaged_game_saves_to_saved_games() {
    use crate::savegame::data_dir;
    let dir = std::env::temp_dir().join(format!("voxel-msix-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (exe, home) = (dir.join("voxel-desktop.exe"), std::path::PathBuf::from("home"));
    assert_eq!(data_dir(&exe, Some(home.clone())), None, "平常開發");
    std::fs::write(dir.join("AppxManifest.xml"), "").unwrap();
    assert_eq!(data_dir(&exe, Some(home.clone())), Some(home.join("Saved Games").join("VOXEL")), "裝起來的版本");
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---- 第三輪:天氣影響玩法 ----

/// 下雨的晚上地面上的怪物多一半:上限 14 → 21,生的速度也快一半(印出 60 秒後平均幾隻)
#[test]
fn rainy_nights_bring_more_mobs() {
    let w = flat_world(2, 10);
    let me0 = [8.5, 11.0, 8.5];
    // 上限
    for (more, cap) in [(1.0, mobs::MOB_MAX), (crate::weather::RAIN_MOBS, 21)] {
        let e = Env { more, ..env(&w, false, false, &dark) };
        let mut mm = Mobs::new(9);
        let mut m = mobs::Herd::alone(&mut mm);
        for _ in 0..400 {
            m.spawn(&e, me0, false);
        }
        assert_eq!(m.list.len(), cap);
    }
    // 一分鐘內生了幾隻(10 個種子平均)
    let mut avg = [0.0f32; 2];
    for (i, more) in [1.0, crate::weather::RAIN_MOBS].into_iter().enumerate() {
        let e = Env { more, ..env(&w, false, false, &dark) };
        for seed in 1..=10 {
            let mut mm = Mobs::new(seed);
            let mut m = mobs::Herd::alone(&mut mm);
            let mut me = Player::new(me0);
            let mut hp = Health::with_hp(9999, 9999);
            run(&mut m, &e, &mut me, &mut hp, 30.0);
            avg[i] += m.list.len() as f32 / 10.0;
        }
    }
    println!("晚上 30 秒後的怪物:晴 {:.1} 隻、雨 {:.1} 隻", avg[0], avg[1]);
    assert!(avg[1] > avg[0] * 1.3, "雨夜比較多:{avg:?}");
}

/// 起霧:12 格外的怪物看不到你,不會追過來;平常會
#[test]
fn fog_hides_you_from_mobs_further_than_8_blocks() {
    let w = flat_world(2, 10);
    let k = melee_kind();
    for (sight, comes) in [(mobs::SIGHT, true), (crate::weather::FOG_SIGHT, false)] {
        let e = Env { sight, ..env(&w, false, false, &dark) };
        let mut mm = Mobs::new(3);
        let mut m = mobs::Herd::alone(&mut mm);
        m.add(k, [20.5, 11.0, 8.5]);
        let mut me = Player::new([8.5, 11.0, 8.5]);
        let mut hp = Health::default();
        run(&mut m, &e, &mut me, &mut hp, 5.0);
        let mb = &m.list[0];
        let d = (mb.x - me.pos[0]).hypot(mb.z - me.pos[2]);
        assert_eq!(d < 3.0, comes, "看得到 {sight} 格:最後距離 {d:.1}");
        assert_eq!(hp.hp < mobs::HP_MAX, comes);
    }
}

/// 閃電:3 格內、頭上沒東西的人和怪物扣 4 點(兩顆心);屋簷下沒事
#[test]
fn lightning_hurts_only_in_the_open_within_3_blocks() {
    let mut w = flat_world(2, 10);
    let k = melee_kind();
    let hit = |w: &World, me0: [f32; 3], s: [f32; 3]| {
        let strikes = [s];
        let e = Env { strikes: &strikes, ..env(w, true, false, &dark) };
        let mut mm = Mobs::new(3);
        let mut m = mobs::Herd::alone(&mut mm);
        m.add(k, [s[0] + 1.0, 11.0, s[2]]);
        let mob0 = m.list[0].hp;
        let mut me = Player::new(me0);
        let mut hp = Health::default();
        m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
        (mobs::HP_MAX - hp.hp, mob0 - m.list.first().map_or(0, |x| x.hp))
    };
    assert_eq!(hit(&w, [8.5, 11.0, 8.5], [10.5, 11.0, 8.5]), (4, 4), "2 格外打下來");
    assert_eq!(hit(&w, [8.5, 11.0, 8.5], [14.5, 11.0, 8.5]).0, 0, "6 格外沒事");
    // 頭上蓋了屋頂:同樣 2 格外打下來,你沒事
    w.set(8, 14, 8, STONE);
    assert_eq!(hit(&w, [8.5, 11.0, 8.5], [10.5, 11.0, 8.5]).0, 0, "屋簷下");
}

/// 下雪:在屋外走路才變慢,屋簷下、飛行、不下雪都不會
#[test]
fn snow_slows_walking_outside() {
    use crate::weather::{RAIN, SNOW};
    let mut w = flat_world(1, 10);
    let mut c = crate::Clock::new(1, 0.4, SNOW);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    assert!(crate::walk::snow_slows(&w, &c, &me));
    me.flying = true;
    assert!(!crate::walk::snow_slows(&w, &c, &me), "飛行");
    me.flying = false;
    c.weather = RAIN;
    assert!(!crate::walk::snow_slows(&w, &c, &me), "下雨");
    c.weather = SNOW;
    w.set(8, 14, 8, STONE);
    assert!(!crate::walk::snow_slows(&w, &c, &me), "屋簷下");
}

#[test]
fn boss_bar_turns_deep_red_under_half_and_glows_when_healing() {
    use crate::bossbar::{Seen, look};
    // 一半以上是一般紅,不到一半變深紅;長度不會超過 0..1
    assert_eq!(look(260, 520), (0.5, false));
    assert_eq!(look(259, 520), (259.0 / 520.0, true));
    assert_eq!(look(-5, 520).0, 0.0);
    // 同一隻血變多 → 外框亮;被打(血變少)、換一隻、沒有 Boss → 不亮
    let mut s = Seen::default();
    assert_eq!(s.step(Some((7, 300)), 0.02), 0.0);
    assert_eq!(s.step(Some((7, 290)), 0.02), 0.0, "被打不亮");
    assert!(s.step(Some((7, 291)), 0.02) > 0.0, "回血要亮");
    let mut t = 0.0;
    while s.step(Some((7, 291)), 0.1) > 0.0 {
        t += 0.1;
    }
    assert!(t > 0.5 && t < 1.0, "亮一下就熄:{t}");
    s.step(Some((7, 100)), 0.02);
    assert_eq!(s.step(Some((8, 500)), 0.02), 0.0, "換一隻 Boss 不算回血");
    assert_eq!(s.step(None, 0.02), 0.0);
}

/// 套裝:同一套不同部位才算;3 件加一次戒指的屬性,5 件再加 1.5 倍;兩個同套戒指只算一件
/// 冥骨套裝:編號來回一樣、不跟別的東西撞號、合得出來、穿起來看得到、存檔讀得回來;原本七套的編號沒動
#[test]
fn bone_set_has_its_own_ids() {
    use crate::gear::{self, G24, SETS, Worn, YOMI_SET};
    assert_eq!((gear::id(6, 4), gear::id(YOMI_SET, 0), SETS[YOMI_SET].n), (964, 1000, "冥骨"));
    for id in gear::all() {
        let (s, p) = gear::of(id).unwrap();
        assert_eq!(gear::id(s, p), id);
        assert!(items::name(id).starts_with(SETS[s].n), "{id} 是 {}", items::name(id));
        assert!(crate::tools::of(id).is_none() && crate::wings::tier_of(id).is_none() && items::mob_index(id).is_none());
        assert!(items::RECIPES.iter().any(|r| r.out.0 == id));
    }
    for id in [899, 970, 993, 999, 1005, 1010] {
        assert!(gear::of(id).is_none(), "{id}");
    }
    let mut w = Worn::default();
    for k in 0..5 {
        w.s[k] = Slot { id: gear::id(YOMI_SET, k), n: 1, g: 3 * G24 + 5 };
    }
    w.changed();
    assert_eq!(crate::wings::look_armor(crate::wings::look(&w)), [Some(YOMI_SET); 3]);
    let back = Worn::from_text(&w.to_text());
    assert_eq!((back.sum, back.set_count(YOMI_SET)), (w.sum, 5));
    for k in 0..5 {
        let r = items::RECIPES.iter().find(|r| r.out.0 == gear::id(YOMI_SET, k)).unwrap();
        println!("{}:{}", items::name(r.out.0), r.ins.iter().map(|i| format!("{}×{}", items::name(i.0), i.1)).collect::<Vec<_>>().join("、"));
    }
    println!("普通一套的屬性 {:?}", { let mut p = Worn::default(); for k in 0..5 { p.s[k] = Slot::new(gear::id(YOMI_SET, k), 1); } p.changed(); p.sum });
    println!("寒冰一套的屬性 {:?}", { let mut p = Worn::default(); for k in 0..5 { p.s[k] = Slot::new(gear::id(6, k), 1); } p.changed(); p.sum });
}

#[test]
fn set_bonus_counts_distinct_parts() {
    use crate::gear::{Stat, Worn, id};
    let ice = 6; // 寒冰:防禦
    let put = |parts: &[(usize, usize)]| {
        let mut w = Worn::default();
        for (k, &(slot, part)) in parts.iter().enumerate() {
            let _ = k;
            w.s[slot] = Slot::new(id(ice, part), 1);
        }
        w.changed();
        w
    };
    // 確認過的那張表:3 件 / 5 件
    let want3 = [4, 6, 1, 11, 7, 13, 11, 10];
    let want5 = [10, 16, 3, 27, 18, 33, 27, 25];
    for si in 0..crate::gear::SETS.len() {
        assert_eq!((crate::gear::set_value(si, 3), crate::gear::set_value(si, 5)), (want3[si], want5[si]), "第 {si} 套");
        assert_eq!(crate::gear::set_value(si, 2), 0);
    }
    let two = put(&[(0, 0), (1, 1)]);
    assert!(two.set_bonus().is_empty(), "2 件沒有");
    let rings = put(&[(0, 0), (4, 4), (5, 4)]);
    assert_eq!(rings.set_count(ice), 2, "兩個戒指只算一件");
    assert!(rings.set_bonus().is_empty());
    let three = put(&[(0, 0), (1, 1), (2, 2)]);
    assert_eq!(three.set_bonus(), vec![(ice, Stat::Def, 11)]);
    let five = put(&[(0, 0), (1, 1), (2, 2), (3, 3), (4, 4)]);
    assert_eq!(five.set_bonus(), vec![(ice, Stat::Def, 27)]);
    // 套裝效果有算進總和
    let mut bare = five.clone();
    bare.sum = [0; 7];
    for q in &bare.s {
        if q.id != 0 {
            for (k, v) in crate::gear::stats(q.id, q.g) {
                bare.sum[k as usize] += v;
            }
        }
    }
    assert_eq!(five.sum[Stat::Def as usize] - bare.sum[Stat::Def as usize], 27);
}

/// 翅膀:戴在背那一格,不占戒指的格子(第二對換掉第一對),樣子編號傳得回來;舊存檔戴在飾品格的會搬到背
#[test]
fn wings_equip_and_look() {
    use crate::gear::{BACK, Worn, id};
    use crate::wings::{WING0, look, look_armor, look_wing, worn_tier};
    let mut w = Worn::default();
    let mut bag = Bag::new_kit();
    for q in bag.s.iter_mut() {
        *q = Slot::EMPTY;
    }
    bag.s[0] = Slot::new(WING0, 1);
    bag.s[1] = Slot::new(WING0 + 3, 1);
    bag.s[2] = Slot::new(id(2, 4), 1);
    bag.s[3] = Slot::new(id(5, 4), 1);
    assert_eq!(w.equip(&mut bag, 0, None, None), Some(BACK));
    assert_eq!(worn_tier(&w), Some(0));
    assert_eq!(w.equip(&mut bag, 2, None, None), Some(4), "戒指放飾品格");
    assert_eq!(w.equip(&mut bag, 3, None, None), Some(5), "兩個戒指加翅膀都戴得上");
    assert_eq!(w.equip(&mut bag, 1, None, None), Some(BACK), "第二對換掉第一對");
    assert_eq!(bag.s[1].id, WING0, "雛翼回到背包");
    assert_eq!(worn_tier(&w), Some(3));
    assert_eq!(w.equip(&mut bag, 1, Some(4), None), Some(BACK), "翅膀拖到戒指格也是戴在背");
    assert_eq!(w.s[4].id, id(2, 4), "戒指沒被換掉");
    w.equip(&mut bag, 1, None, None);
    w.s[1] = Slot::new(id(5, 1), 1);
    w.changed();
    let v = look(&w);
    assert_eq!(look_wing(v), Some(3));
    assert_eq!(look_armor(v), [None, Some(5), None]);
    assert_eq!(look_wing(0), None);
    // 存檔讀回來翅膀還在
    let back = Worn::from_text(&w.to_text());
    assert_eq!(back.s, w.s);
    assert_eq!(worn_tier(&back), Some(3));
    // 舊存檔(6 行,翅膀在第 5 格、戒指在第 6 格):翅膀搬到背,戒指不動
    let old = format!("0 0\n0 0\n0 0\n0 0\n{} 0\n{} 0\n", WING0 + 2, id(2, 4));
    let o = Worn::from_text(&old);
    assert_eq!(worn_tier(&o), Some(2));
    assert_eq!(o.s[4].id, 0);
    assert_eq!(o.s[5].id, id(2, 4));
    // 五種都合得出來:上一對 + 那區素材 ×6 + 暗核 ×4
    for t in 1..6 {
        let r = items::RECIPES.iter().find(|r| r.out.0 == WING0 + t as Id).expect("翅膀配方");
        assert!(r.ins.contains(&(WING0 + t as Id - 1, 1)));
        assert!(r.ins.contains(&(items::MAT0 + t as Id - 1, 6)));
        assert!(r.ins.contains(&(items::DARK_CORE, 4)));
    }
}

/// 飛的高度上限和滑翔:雛翼離地 4 格就停;滑下來不會摔傷,沒滑翔會
#[test]
fn wing_ceiling_and_glide() {
    use crate::wings::{TIERS, ceil};
    let w = flat_world(1, 10);
    assert_eq!(ceil(&w, [8.5, 30.0, 8.5], 0), 11.0 + TIERS[0].up);
    assert_eq!(ceil(&w, [8.5, 30.0, 8.5], 5), f32::MAX, "寒冰之翼不限");
    let mut me = Player::new([8.5, 11.0, 8.5]);
    me.flying = true;
    me.ceil = ceil(&w, me.pos, 0);
    for _ in 0..300 {
        physics::step(&w, &mut me, 0.02, 0.0, 0.0, 0.0, 5.0, 1.0);
    }
    assert!(me.pos[1] <= me.ceil + 0.3 && me.pos[1] > me.ceil - 0.5, "停在上限:{}", me.pos[1]);
    let fall = |glide: bool| {
        let mut p = Player::new([8.5, 60.0, 8.5]);
        p.glide = glide;
        let mut hurt = 0;
        for _ in 0..2000 {
            hurt += physics::step(&w, &mut p, 0.02, 0.0, 0.0, 0.0, 4.0, 0.0);
        }
        (hurt, p.glide, p.pos[1])
    };
    assert!(fall(false).0 > 0, "沒滑翔摔很痛");
    let (hurt, glide, y) = fall(true);
    assert_eq!((hurt, glide), (0, false), "滑下來沒事,落地就不滑了");
    assert!((y - 11.0).abs() < 0.01);
}

/// Boss 石台上空和地下城裡不能飛
#[test]
fn no_flying_over_arenas() {
    use crate::wings::no_fly;
    let a = crate::arena::Arena { r: 0, a: [100, 40, 100], w: crate::arena::SMALL };
    let s = crate::Story { arenas: vec![a], ..Default::default() };
    assert!(no_fly(&s, [100.5, 45.0, 100.5]));
    assert!(no_fly(&s, [100.5, 200.0, 105.0]), "多高都算");
    assert!(no_fly(&s, [111.5, 45.0, 100.5]), "圍牆外 1 格也算");
    assert!(!no_fly(&s, [114.0, 45.0, 100.5]), "外面可以飛");
    assert!(!no_fly(&s, [100.5, 20.0, 100.5]), "地底下不算");
    let s = crate::Story { arenas: vec![crate::arena::Arena { w: crate::arena::BIG, ..a }], ..Default::default() };
    assert!(no_fly(&s, [117.5, 45.0, 100.5]) && !no_fly(&s, [120.0, 45.0, 100.5]), "大石台照自己的大小");
}

/// 村長:第一次說話先講身世、送雛翼;拿過就回到主線,存檔記得
#[test]
fn chief_gives_the_gift_once() {
    use crate::village::{GIFT, Now, Quests, STORY, talk};
    let w = Now { day: 1, found: &[], peace: false, reg: 1, tamed_kinds: 0 };
    let none = |_| 0u32;
    let hint = |_| String::new();
    let mut q = Quests::default();
    let (say, cards) = talk(&q, 0, &w, false, false, &none, &hint);
    assert_eq!(say, STORY);
    assert_eq!(cards.len(), 1);
    assert_eq!((cards[0].id.as_str(), cards[0].act), (GIFT, 'o'));
    assert!(cards[0].steps[0].contains("戴在「背」那一格"), "{}", cards[0].steps[0]);
    let (_, c) = talk(&q, 0, &w, true, false, &none, &hint);
    assert!(c.iter().all(|c| c.id != GIFT), "創造模式不送");
    q.gift = true;
    let back = Quests::from_text(&q.to_text());
    assert!(back.gift);
    let (say, cards) = talk(&back, 0, &w, false, false, &none, &hint);
    assert_ne!(say, STORY);
    assert!(cards.iter().all(|c| c.id != GIFT));
}

/// 分頁:背包 7 頁、Esc 選單 3 頁,每一頁只在一組裡出現一次
#[test]
fn tabs_split_into_bag_and_esc_menu() {
    use crate::farmui::{BAG_TABS, ESC_TABS, esc_page, job_page};
    use crate::jobs::Page;
    assert_eq!(BAG_TABS.map(|t| t.1), ["背包", "合成", "料理", "品種圖", "魚圖鑑", "寵物", "市集", "職業"]);
    assert_eq!(ESC_TABS.map(|t| t.1), ["設定", "成就", "連線"]);
    assert!(BAG_TABS.iter().all(|t| !esc_page(t.0)));
    assert!(ESC_TABS.iter().all(|t| esc_page(t.0)));
    for p in [Page::Job, Page::PickJob, Page::PickFac] {
        assert!(job_page(p) && !esc_page(p));
    }
}

/// 面板的樣子:雪地大白天面板變灰一點、晚上不變;圓形按鈕的 11 個小圖都是 16×16、都有畫東西
#[test]
fn theme_grays_in_bright_places_and_glyphs_are_drawn() {
    use crate::theme::*;
    assert_eq!(brightness(0.0, false, 1.0), 0.0);
    assert_eq!(brightness(1.0, false, 1.0), 1.0);
    assert_eq!(brightness(1.0, true, 0.0), 0.0, "晚上的雪地不算亮");
    assert!((brightness(0.0, true, 1.0) - 0.35).abs() < 1e-6, "下雪加一些");
    let lum = |c: bevy::prelude::Color| {
        let s = c.to_srgba();
        s.red + s.green + s.blue
    };
    let (a, b) = (lum(panel(0.0)), lum(panel(1.0)));
    assert!(b < a && a - b < 0.6, "亮的地方灰一點點:{a} → {b}");
    assert_eq!(GLYPH_COUNT, 12);
    for k in 0..GLYPH_COUNT {
        let ic = glyph(k);
        assert_eq!((ic.size, ic.rgba.len()), (16, 16 * 16 * 4));
        let n = ic.rgba.chunks(4).filter(|p| p[3] > 0).count();
        assert!(n > 20, "第 {k} 個小圖只畫了 {n} 點");
    }
}

/// 滾輪在那排上換頁:背包那組往下一頁一頁走到職業、到頭就停;Esc 選單那組不會跑到背包那組
#[test]
fn wheel_steps_through_tabs_and_stops_at_ends() {
    use crate::farmui::tab_step;
    use crate::jobs::Page;
    let mut p = Page::Bag;
    let mut seen = vec![p];
    while let Some(n) = tab_step(p, true, 1) {
        p = n;
        seen.push(p);
    }
    assert_eq!(seen, [Page::Bag, Page::Craft, Page::Cook, Page::Tree, Page::Fish, Page::Pets, Page::Shop, Page::Job]);
    assert_eq!(tab_step(Page::Bag, true, -1), None, "最上面再往上不動");
    assert_eq!(tab_step(Page::Shop, false, 1), Some(Page::PickJob), "還沒選職業就去選職業");
    assert_eq!(tab_step(Page::PickFac, true, -1), Some(Page::Shop), "選派系也算職業那顆");
    assert_eq!(tab_step(Page::Menu, true, 1), Some(Page::Prog));
    assert_eq!(tab_step(Page::Keys, true, 1), Some(Page::Prog), "設定按鍵算設定那顆");
    assert_eq!(tab_step(Page::Net, true, 1), None);
    assert_eq!(tab_step(Page::Menu, true, -1), None);
    assert_eq!(tab_step(Page::Talk(0), true, 1), None, "村民對話沒有分頁");
}

/// 職業道具:同職業才戴得上、才有效果(技能威力變高、冷卻變短);合得出來;存檔讀回來一樣
#[test]
fn job_tools_only_help_their_own_job() {
    use crate::gear::{TOOL, Worn};
    use crate::rpg::{FIRE, JOBS, Rpg, WHIRL};
    use crate::tools::{self, TIERS};
    let mut bag = Bag::new_kit();
    for q in bag.s.iter_mut() {
        *q = Slot::EMPTY;
    }
    bag.s[0] = Slot::new(tools::id(0, 4), 1);
    bag.s[1] = Slot::new(tools::id(2, 0), 1);
    let mut w = Worn::default();
    assert_eq!(w.equip(&mut bag, 1, None, Some(0)), None, "武士戴不上符卷");
    assert!(tools::wrong_job(bag.s[1].id, Some(0)).is_some());
    assert_eq!(w.equip(&mut bag, 0, None, Some(0)), Some(TOOL));
    let mut r = Rpg::default();
    r.pick_job(0);
    let (p0, c0) = (r.power(WHIRL), r.sk_cd(WHIRL));
    w.apply(&mut r);
    assert_eq!(r.tool, Some((0, 4)));
    assert!((r.power(WHIRL) / p0 - (1.0 + TIERS[4].dmg / 100.0)).abs() < 1e-4, "旋風威力 +30%");
    assert!((r.sk_cd(WHIRL) / c0 - (1.0 - TIERS[4].cd / 100.0)).abs() < 1e-4, "冷卻 −17%");
    // 別的職業的技能不受影響;換成陰陽師,武士的籠手沒效果
    let mut m = Rpg::default();
    m.pick_job(2);
    let (f0, fc) = (m.power(FIRE), m.sk_cd(FIRE));
    w.apply(&mut m);
    assert_eq!((m.power(FIRE), m.sk_cd(FIRE)), (f0, fc));
    // 每一級都比上一級強,配方是上一級 + 那區素材 ×4 + 暗核 ×2
    for t in 1..TIERS.len() {
        assert!(TIERS[t].dmg > TIERS[t - 1].dmg && TIERS[t].cd > TIERS[t - 1].cd);
        for j in 0..JOBS.len() {
            let id = tools::id(j, t);
            let rc = items::RECIPES.iter().find(|rc| rc.out.0 == id).expect("職業道具配方");
            assert!(rc.ins.contains(&(tools::id(j, t - 1), 1)));
            assert!(rc.ins.contains(&(items::MAT0 + t as Id - 1, tools::NEED_MAT)));
            assert!(rc.ins.contains(&(items::DARK_CORE, tools::NEED_CORE)));
        }
    }
    // 編號不跟裝備、翅膀重疊;每個都有名字
    for id in tools::all() {
        assert!(crate::gear::of(id).is_none() && crate::wings::tier_of(id).is_none());
        assert!(!items::name(id).is_empty());
    }
    let back = Worn::from_text(&w.to_text());
    assert_eq!(back.s, w.s);
    assert_eq!(back.tool(), Some((0, 4)));
    // 換成弓手:籠手脫回背包、送見習矢筒;再換回武士:背包有籠手,不再送
    let mut b = Bag::new_kit();
    for q in b.s.iter_mut() {
        *q = Slot::EMPTY;
    }
    let mut w = back;
    assert!(tools::on_pick(&mut w, &mut b, 1).is_empty());
    assert_eq!(w.tool(), None);
    assert_eq!(b.count(tools::id(0, 4)), 1);
    assert_eq!(b.count(tools::id(1, 0)), 1);
    assert!(tools::on_pick(&mut w, &mut b, 0).is_empty());
    assert_eq!(b.count(tools::id(0, 0)), 0, "已經有籠手就不送");
    // 背包滿了:送的掉在腳邊
    let mut full = Bag::new_kit();
    for q in full.s.iter_mut() {
        *q = Slot::new(items::STICK, 1);
    }
    let out = tools::on_pick(&mut Worn::default(), &mut full, 3);
    assert_eq!(out, vec![Slot::new(tools::id(3, 0), 1)]);
}

/// 匯出每個方塊三個面的材質(給美術自己畫一版):cargo test dump_block_textures -- --ignored
#[test]
#[ignore]
fn dump_block_textures() {
    let data = crate::textures::make();
    let dir = std::env::var("VOXEL_TEX_OUT").unwrap_or("/tmp/tex".into());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/all.rgba"), &data).unwrap();
    let mut list = String::new();
    for b in 1u8..=255 {
        let id = b as crate::items::Id;
        if !crate::items::exists(id) || id >= 100 {
            continue;
        }
        let ls: Vec<String> = (0..3).map(|f| crate::textures::layer(b, f).to_string()).collect();
        list += &format!("{b}\t{}\t{}\n", crate::items::name(id), ls.join(","));
    }
    std::fs::write(format!("{dir}/list.tsv"), list).unwrap();
}

#[test]
fn spider_spits_silk_and_wheel_rolls_on_the_ground() {
    let w = flat_world(2, 10);
    let e = env(&w, false, false, &dark);
    // 土蜘蛛:吐蛛絲,打到會黏住(走路變慢)
    let mut mm = Mobs::new(5);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(Mobs::boss_kind(2), [16.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    let (mut silk, mut stuck) = (0, false);
    for _ in 0..800 {
        hp.hp = mobs::HP_MAX;
        let mut o = Out::default();
        physics::step(e.world, &mut me, 0.02, 0.0, 0.0, 0.0, 4.3, 0.0);
        m.tick(&e, &mut me, &mut hp, 0.02, &mut o);
        silk = silk.max(m.arrows.iter().filter(|a| a.k == 3).count());
        stuck |= hp.web > 0.0;
    }
    assert!(silk > 0 && stuck, "吐了 {silk} 團蛛絲,黏住 {stuck}");
    // 輪入道:火輪貼著地滾(中心離地 0.45),一路滾過來
    let mut mm = Mobs::new(6);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(Mobs::boss_kind(3), [22.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    let (mut n, mut far) = (0, 0.0f32);
    for _ in 0..800 {
        hp.hp = mobs::HP_MAX;
        let mut o = Out::default();
        m.tick(&e, &mut me, &mut hp, 0.02, &mut o);
        for a in m.arrows.iter().filter(|a| a.k == 4) {
            n += 1;
            assert!((a.y - 11.45).abs() < 0.05, "火輪貼著地:y {}", a.y);
            far = far.max(22.5 - a.x);
        }
    }
    assert!(n > 0 && far > 3.0, "火輪 {n} 幀,滾了 {far} 格");
}

#[test]
fn far_villages_dungeons_and_altars_build_the_same_every_time() {
    use crate::sites::{self, Kind};
    let g = terrain::Gen::new(SEED);
    let plan = sites::arena_targets(&g);
    for (r, t) in plan.iter().enumerate() {
        let [x, z] = t.expect("每種地區都要有一座 Boss 場地");
        let d = (x as f32).hypot(z as f32);
        assert!((400.0..=800.0).contains(&d), "地區 {r} 的場地 {d} 格");
        assert_eq!(g.region_at_world(x, z) as usize, r);
    }
    let list = sites::near(SEED, &plan, 0.0, 0.0, 900.0);
    let first = |k: Kind| list.iter().find(|s| s.kind == k).map(|s| (s.x as f32).hypot(s.z as f32)).unwrap();
    println!("最近的村子 {} 格、地城 {} 格", first(Kind::Village), first(Kind::Dungeon));
    assert!(first(Kind::Village) > 300.0 && first(Kind::Dungeon) > 250.0);
    let dir = std::path::Path::new("/nonexistent-voxel-save");
    let v = *list.iter().find(|s| s.kind == Kind::Village).unwrap();
    let d = *list.iter().find(|s| s.kind == Kind::Dungeon).unwrap();
    let a = sites::Site { kind: Kind::Arena(1), cell: (0, 0), x: plan[1].unwrap()[0], z: plan[1].unwrap()[1] };
    for s in [v, d, a] {
        let o = sites::make(s, &g, dir, 1);
        let again = sites::make(s, &g, dir, 1);
        println!("{} {:?} {:.0} ms,改了 {} 個區塊", s.key(), o.made, o.ms, o.edits.len());
        assert_eq!(o.edits, again.edits, "同一個種子要蓋得一樣");
        // 背景做好的整塊,跟「照種子生一塊、再把改到的放上去」一樣
        for (cp, e) in &o.edits {
            let mut c = g.generate(*cp);
            for &(i, b) in e {
                c.blocks[i as usize] = b;
            }
            let f = &o.fresh[cp];
            assert!(f.blocks == c.blocks && f.flow == c.flow, "{} {cp:?}", s.key());
            let n = o.chests.iter().filter(|(p, _)| crate::world::split(p[0], p[2]).0 == *cp).count();
            assert_eq!(f.chests.len(), n, "{} {cp:?} 的箱子", s.key());
        }
        match o.made {
            sites::Made::Village(_, ref lots) => {
                assert!(lots.len() >= 3);
                // 神社和兩間民家各一個箱子(有時再加五重塔)
                assert!(o.chests.len() >= 3, "{} 個箱子", o.chests.len());
            }
            sites::Made::Dungeon(Some(dd)) => {
                assert_eq!(o.chests.len(), 1);
                assert_eq!(o.chests[0].0, dd.t);
                assert_eq!(o.chests[0].1[0].id, crate::items::BOSS0 + dd.r as crate::items::Id);
            }
            sites::Made::Arena(Some(aa)) => assert_eq!(aa.r, 1),
            ref m => panic!("沒蓋起來:{m:?}"),
        }
    }
    // 以前開的世界不會在出生點附近再多挖地城;新世界會
    let done = Default::default();
    let first = |keep: f32| sites::next(&done, SEED, &plan, &[], &[[0.0, 40.0, 0.0]], crate::VIEW, keep).map(|s| (s.x as f32).hypot(s.z as f32));
    assert!(first(0.0).unwrap() < sites::OLD_KEEP);
    assert!(first(sites::OLD_KEEP).is_none_or(|d| d >= sites::OLD_KEEP));
}

#[test]
fn shrines_get_names_a_shared_list_and_a_place_to_stand() {
    use crate::shrine::{self, MAX, Shrine};
    // 放下、拆掉祠:世界記成事件,清單照著改,名字照地區自動取
    let mut w = flat_world(1, 4);
    assert!(w.set(3, 5, 3, SHRINE));
    assert!(w.set(10, 5, 3, SHRINE));
    let ev = std::mem::take(&mut w.shrine_ev);
    assert_eq!(ev, vec![([3, 5, 3], true), ([10, 5, 3], true)]);
    let mut list = Vec::new();
    let home = [0, 47, 0]; // 無名神社的那座
    assert!(shrine::note(&mut list, &ev, home, |_, _| 1));
    let names: Vec<&str> = list.iter().map(|s| s.n.as_str()).collect();
    assert_eq!(names, ["森林之祠", "森林之祠 2"]);
    // 同一格再放一次(沒變)不會多一筆;拆掉第一座,下一座補回沒用到的名字
    w.set(10, 5, 3, SHRINE);
    assert!(w.shrine_ev.is_empty(), "沒變的方塊不算");
    w.set(3, 5, 3, AIR);
    w.set(-6, 5, 2, SHRINE);
    let ev = std::mem::take(&mut w.shrine_ev);
    assert!(shrine::note(&mut list, &ev, home, |x, _| if x < 0 { 3 } else { 1 }));
    let names: Vec<&str> = list.iter().map(|s| s.n.as_str()).collect();
    assert_eq!(names, ["森林之祠 2", "火山之祠"]);
    // 存成文字再讀回來一樣(名字裡有空白也行)
    assert_eq!(shrine::from_text(&shrine::to_text(&list)), list);
    // 滿了:新放的不進清單
    let mut full: Vec<Shrine> = (0..MAX as i32).map(|k| Shrine { p: [k, 5, 0], n: format!("祠 {k}") }).collect();
    assert!(!shrine::note(&mut full, &[([99, 5, 0], true)], home, |_, _| 0));
    assert_eq!(full.len(), MAX);
    // 無名神社的那座不佔位子:自己的一樣放得到 16 座,第 17 座才不算
    let mut more = full.clone();
    more[0].p = home;
    assert!(shrine::note(&mut more, &[([98, 5, 0], true), ([99, 5, 0], true)], home, |_, _| 0));
    assert_eq!((more.len(), more[MAX].p), (MAX + 1, [98, 5, 0]));
    assert_eq!(shrine::from_text(&(shrine::to_text(&full) + "1 2 3 多的\n")).len(), MAX + 1, "讀檔最多 16 座,加上無名神社的那座");
    // 改名字:太長的截掉、空的不算
    assert!(shrine::rename(&mut full, [3, 5, 0], "  櫻花樹下的大神社再多兩個字 "));
    assert_eq!(full[3].n, "櫻花樹下的大神社再多");
    assert!(!shrine::rename(&mut full, [3, 5, 0], "  ") && !shrine::rename(&mut full, [99, 5, 0], "沒有這座"));
    // 被打之後 5 秒內、魔力不到 10 點不能傳;受傷會把計時歸零
    assert_eq!(shrine::why_not(2.2, 30.0, false).as_deref(), Some("剛被打,3 秒後才能傳送"));
    assert_eq!(shrine::why_not(9.0, 9.5, false).as_deref(), Some("魔力不夠(要 10 點)"));
    assert_eq!(shrine::why_not(9.0, 9.5, true), None);
    assert_eq!(shrine::why_not(5.0, 10.0, false), None);
    let mut h = Health::default();
    assert!(h.calm >= 5.0, "剛進遊戲就能傳");
    h.hurt(1, None, &mut Player::new([0.0; 3]), false);
    assert_eq!(h.calm, 0.0);
    h.tick(5.0, false);
    assert!(h.calm >= 5.0);
    // 傳過去站在祠的前面:腳下是石頭、身體兩格空著
    let p = shrine::landing(&w, [10, 5, 3]);
    assert_eq!(p, [10.5, 5.0, 4.5]);
    // 前面擋住了換旁邊
    w.set(10, 5, 4, STONE);
    w.set(10, 6, 4, STONE);
    let p = shrine::landing(&w, [10, 5, 3]);
    assert_eq!(p, [11.5, 5.0, 3.5]);
}

#[test]
fn shrine_block_has_a_model_texture_recipe_and_icon() {
    use crate::{icons, items, textures};
    assert_eq!(draw(SHRINE), Draw::Model);
    assert!(solid(SHRINE) && emit(SHRINE) > 0);
    assert_eq!(name(SHRINE), "祠");
    let r = items::RECIPES.iter().find(|r| r.out.0 == SHRINE as Id).expect("祠的做法");
    let mut ins = r.ins.clone();
    ins.sort();
    let mut want = vec![(WOOD as Id, 2), (STONE as Id, 4), (items::IRON_INGOT, 1)];
    want.sort();
    assert_eq!(ins, want);
    // 上、側兩層是祠自己的,下面用石頭的
    assert_eq!(textures::layer(SHRINE, 0), textures::SHRINE_L);
    assert_eq!(textures::layer(SHRINE, 1), textures::SHRINE_L + 1);
    assert!(textures::SHRINE_L + 1 < textures::LAYERS);
    let tex = textures::make();
    let icon = icons::make(&tex);
    assert!(icon.contains_key(&(SHRINE as Id)), "祠有圖示");
}

// ---- 結界釘 ----

/// 平地(腳在 11)釘幾根釘子
fn nail_world(nails: &[(i32, i32)]) -> World {
    let mut w = flat_world(2, 10);
    for &(x, z) in nails {
        assert!(w.set(x, 11, z, NAIL));
    }
    w
}

const RING: [(i32, i32); 4] = [(5, 5), (11, 5), (11, 11), (5, 11)];

#[test]
fn nails_link_into_lines_and_rings() {
    use crate::ward::LINK;
    let mut w = nail_world(&[(0, 0)]);
    assert!(w.wards.lines.is_empty(), "一根不會連");
    w.set(LINK + 1, 11, 0, NAIL);
    assert!(w.wards.lines.is_empty(), "太遠不會連");
    w.set(4, 11, 0, NAIL);
    assert_eq!(w.wards.lines.len(), 2, "排成一直線:只有線");
    assert!(!w.wards.sets[0].ring);
    w.set(4, 11, 5, NAIL);
    assert!(w.wards.sets[0].ring && w.wards.lines.len() == 4, "四根圍成一圈");
    assert!(w.wards.inside([4.5, 2.5], 11.0) && !w.wards.inside([4.5, -2.5], 11.0));
    // 拆掉就斷了
    w.set(4, 11, 0, AIR);
    w.set(4, 11, 5, AIR);
    assert!(w.wards.lines.is_empty());
    // 存檔讀回來的區塊:重新找出釘子;只卸下不會忘記
    let w = nail_world(&RING);
    let mut back = flat_world(2, 10);
    back.chunks.insert((0, 0), w.chunks[&(0, 0)].clone());
    back.find_nails((0, 0));
    assert_eq!(back.wards.lines.len(), 4);
    back.forget_chunk((0, 0));
    assert_eq!(back.wards.lines.len(), 4);
    // 正中央、圈外、角落
    assert!(back.wards.inside([8.5, 8.5], 11.0) && !back.wards.inside([13.0, 8.5], 11.0));
    assert!(!back.wards.inside([8.5, 8.5], 30.0), "高空不算");
}

#[test]
fn ring_keeps_mobs_out_and_in_but_not_bosses() {
    let w = nail_world(&RING);
    // 不讓別的怪物自己生出來:弓手的箭射得進結界
    let none = |_: f32, _: f32, _: f32| true;
    let e = Env { no_spawn: &none, ..env(&w, false, false, &dark) };
    let in_ring = |x: f32, z: f32| w.wards.inside([x, z], 11.0);
    // 八個方向來的怪物都進不來,你站在中間不會被打到
    let mut mm = Mobs::new(3);
    let mut m = mobs::Herd::alone(&mut mm);
    let k = melee_kind();
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4 + 0.2;
        m.add(k, [8.5 + a.cos() * 9.0, 11.0, 8.5 + a.sin() * 9.0]);
    }
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    run(&mut m, &e, &mut me, &mut hp, 15.0);
    assert!(m.list.len() >= 8);
    assert!(m.list.iter().all(|b| !in_ring(b.x, b.z)), "都在圈外");
    assert_eq!(hp.hp, mobs::HP_MAX);
    // 站在線旁邊也打不到,打飛也飛不過來
    me.pos = [10.3, 11.0, 8.5];
    for i in 0..m.list.len() {
        m.hurt(i, 0, 30.0, 8.5, &mut Out::default());
    }
    run(&mut m, &e, &mut me, &mut hp, 6.0);
    assert!(m.list.iter().all(|b| !in_ring(b.x, b.z)));
    assert_eq!(hp.hp, mobs::HP_MAX);
    // 關在裡面的出不來
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    let id = m.add(k, [8.5, 11.0, 8.5]);
    let id = m.list[id].id;
    let mut me = Player::new([16.5, 11.0, 8.5]);
    run(&mut m, &e, &mut me, &mut hp, 8.0);
    let b = m.list.iter().find(|b| b.id == id).unwrap();
    assert!(in_ring(b.x, b.z) && b.x > 9.5, "追到線前面停住:{} {}", b.x, b.z);
    // Boss 直接走進來
    let mut mm = Mobs::new(5);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(Mobs::boss_kind(0), [18.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    run(&mut m, &e, &mut me, &mut hp, 12.0);
    assert!(hp.hp < mobs::HP_MAX, "Boss 打得到你");
}

#[test]
fn mobs_walk_around_a_single_line() {
    // 兩根只是一條線:怪物從旁邊繞過來;斜的線也一樣
    for nails in [[(12, 5), (12, 12)], [(10, 5), (14, 11)]] {
        let w = nail_world(&nails);
        let e = env(&w, false, false, &dark);
        let mut mm = Mobs::new(6);
        let mut m = mobs::Herd::alone(&mut mm);
        m.add(melee_kind(), [16.5, 11.0, 8.5]);
        let mut me = Player::new([8.5, 11.0, 8.5]);
        let mut hp = Health::default();
        let (mut t, mut out) = (0.0, Out::default());
        while t < 14.0 {
            let p = [m.list[0].x, m.list[0].z];
            m.tick(&e, &mut me, &mut hp, 0.02, &mut out);
            assert!(!w.wards.between(p, [m.list[0].x, m.list[0].z], 11.0), "穿過線了");
            t += 0.02;
        }
        assert!(hp.hp < mobs::HP_MAX, "繞過來打到你:{} {}", m.list[0].x, m.list[0].z);
    }
}

/// 村子的安全區:地面上不生怪物,怪物走不進來、也不理裡面的人;外面和底下的洞照舊,Boss 不管
#[test]
fn villages_keep_monsters_out() {
    let mut w = flat_world(8, 10);
    w.safe = vec![[0.5, 0.5]];
    let r = mobs::SAFE_R;
    let far = |b: &mobs::Mob| (b.x - 0.5).hypot(b.z - 0.5);
    let at = |d: f32, a: f32| [0.5 + a.cos() * d, 11.0, 0.5 + a.sin() * d];
    // 晚上站在村子中間一隻都不生;站在邊上只生在外面
    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(9);
    let mut m = mobs::Herd::alone(&mut mm);
    for _ in 0..400 {
        m.spawn(&e, at(0.0, 0.0), false);
    }
    assert!(m.list.is_empty());
    for _ in 0..400 {
        m.spawn(&e, at(r, 0.0), false);
    }
    assert_eq!(m.list.len(), mobs::MOB_MAX);
    assert!(m.list.iter().all(|b| far(b) >= r));
    // 你站在裡面(離邊 1 格):外面的怪物不理你,被打飛也飛不進來;射箭的也不射你
    let none = |_: f32, _: f32, _: f32| true;
    let e = Env { no_spawn: &none, ..env(&w, false, false, &dark) };
    let mut mm = Mobs::new(3);
    let mut m = mobs::Herd::alone(&mut mm);
    let k = melee_kind();
    let archer = KINDS.iter().position(|k| k.shoot > 0 && k.boss.is_none()).unwrap();
    for (kind, a) in [(k, 0.0), (k, 0.05), (archer, 0.03), (archer, -0.04)] {
        m.add(kind, at(r + 1.5, a));
    }
    let mut me = Player::new(at(r - 1.0, 0.0));
    let mut hp = Health::default();
    for _ in 0..4 {
        for i in 0..m.list.len() {
            let p = at(r + 9.0, 0.0);
            m.hurt(i, 0, p[0], p[2], &mut Out::default());
        }
        run(&mut m, &e, &mut me, &mut hp, 2.0);
        assert!(m.list.len() == 4 && m.list.iter().all(|b| far(b) >= r));
    }
    assert_eq!(hp.hp, mobs::HP_MAX);
    // 一起玩的人:村子裡的不打,外面的照打(編號沒弄錯)
    let others = [at(r - 1.0, 0.0), at(r + 2.0, 0.02)];
    let out = run(&mut m, &Env { others: &others, ..env(&w, false, false, &dark) }, &mut me, &mut hp, 5.0);
    assert!(!out.hit_others.is_empty() && out.hit_others.iter().all(|h| h.0 == 1));
    assert_eq!(hp.hp, mobs::HP_MAX);
    // 你站在外面:牠貼著邊繞過來,一步都沒有踩進村子
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(k, at(r + 0.1, 0.2));
    me.pos = at(r + 0.1, 0.0);
    for _ in 0..600 {
        m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
        assert!(far(&m.list[0]) >= r - 1e-3, "踩進村子了:{}", far(&m.list[0]));
    }
    assert!(hp.hp < mobs::HP_MAX, "繞過來打到你");
    // 找路也一樣:不穿過村子
    let p = crate::path::find(&w, [-2, 11, 80], [30, 11, 72], Some([-1.5, 80.5])).unwrap();
    assert!(p.iter().all(|c| !mobs::safe(&w, [c[0] as f32 + 0.5, 11.0, c[2] as f32 + 0.5])), "{p:?}");
    // 原本就在裡面的化成煙,不算打倒;自己叫出來的留著、會追你;Boss 照樣走進來
    let mut mm = Mobs::new(5);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(k, at(20.0, 1.0));
    m.spawn_called(&w, k, false, at(30.0, 0.0), 0.0).unwrap();
    let boss = m.add(Mobs::boss_kind(0), at(r + 3.0, 0.0));
    let boss = m.list[boss].id;
    me.pos = at(30.0, 0.0);
    hp = Health::with_hp(9999, 9999);
    let out = run(&mut m, &e, &mut me, &mut hp, 6.0);
    assert!(out.killed.is_empty() && !out.puffs.is_empty());
    assert!(m.list.iter().all(|b| b.called || b.id == boss) && m.list.iter().any(|b| b.called));
    assert!(hp.hp < 9999, "叫出來的會打你");
    me.pos = at(r - 8.0, 0.0);
    m.list.iter_mut().find(|b| b.id == boss).map(|b| (b.x, b.z) = (0.5 + r + 3.0, 0.5)).unwrap();
    run(&mut m, &e, &mut me, &mut hp, 6.0);
    assert!(m.list.iter().any(|b| b.id == boss && far(b) < r - 1.0), "Boss 走得進來");
    // 底下的洞:照樣追、照樣打
    for z in -6..=6 {
        for x in -6..=6 {
            for y in 2..=4 {
                w.set(x, y, z, AIR);
            }
        }
    }
    let e = Env { no_spawn: &none, ..env(&w, false, false, &dark) };
    let mut mm = Mobs::new(6);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(k, [5.5, 2.0, 0.5]);
    let mut me = Player::new([-3.5, 2.0, 0.5]);
    let mut hp = Health::default();
    run(&mut m, &e, &mut me, &mut hp, 6.0);
    assert!(m.list.len() == 1 && hp.hp < mobs::HP_MAX, "洞裡的怪物還在");
}

/// 走進村子說一次名字,離開走遠再回來才又說;安全區跟著村子的清單走
#[test]
fn walking_into_a_village_tells_its_name() {
    use bevy::ecs::system::RunSystemOnce;
    use crate::sites::{HOME_NAME, village_name, zones};
    for seed in [0, 7, 42, crate::SEED, u32::MAX] {
        let l: std::collections::HashSet<String> = (0..=24).map(|k| village_name(seed, k)).collect();
        assert_eq!(l.len(), 25, "{l:?}");
        assert_eq!(village_name(seed, 0), HOME_NAME);
        assert_eq!(village_name(seed, 25), format!("{} 2", village_name(seed, 1)));
    }
    let mut w = ecs_world();
    w.insert_resource(crate::Story { villages: vec![[400, 20, -30]], ..Default::default() });
    w.resource_mut::<crate::ui::Inv>().open = false;
    let me = w.spawn(crate::Me { body: Player::new([90.5, 11.0, 0.5]), yaw: 0.0, pitch: 0.0, jump_cd: 0.0, ready: true, from_save: false, space_t: -9.0 }).id();
    let mut go = |x: f32, z: f32| {
        w.get_mut::<crate::Me>(me).unwrap().body.pos = [x, 11.0, z];
        w.run_system_once(zones).unwrap();
        let n = std::mem::take(&mut w.resource_mut::<crate::ui::Inv>().toasts).into_iter().map(|t| t.0).collect::<Vec<_>>();
        (n, w.resource::<crate::Story>().here)
    };
    let hi = |k| vec![format!("{} · 村子裡怪物進不來", village_name(SEED, k))];
    assert_eq!(go(90.5, 0.5), (vec![], None));
    assert_eq!(go(60.5, 0.5), (hi(0), Some(0)));
    assert_eq!(go(74.5, 0.5), (vec![], Some(0)), "在邊上走來走去不會一直說");
    assert_eq!(go(60.5, 0.5), (vec![], Some(0)));
    assert_eq!(go(90.5, 0.5), (vec![], None));
    assert_eq!(go(400.5, 0.5), (hi(1), Some(1)));
    assert_eq!(w.resource::<World>().safe, vec![[0.5, 0.5], [400.5, -29.5]]);
}

#[test]
fn animals_stay_in_the_ring_even_flyers() {
    use crate::pets::{Lead, PETS, Pen, Pets, Sky};
    let mut w = nail_world(&RING);
    let day = Sky { dayf: 1.0, sun_el: 1.0, season: 0 };
    for s in 0..PETS.len() {
        let mut st = Pets::new(7 + s as u32);
        let mut pen = Pen::alone(&mut st);
        let i = pen.add(s, [8.5, 11.0 + PETS[s].fly, 8.5], true);
        let id = pen.list[i].id;
        // 拿著牠最愛吃的站在圈外引牠
        let l = Lead { x: 13.5, y: 11.0, z: 8.5, a: 0.0, fly: false, held: PETS[s].food, dead: false };
        pet_run(&mut pen, &mut w, &l, &day, 12.0);
        let p = pen.list.iter().find(|p| p.id == id).expect("還在");
        assert!(w.wards.inside([p.x, p.z], 11.0), "{} 跑出去了:{} {} {}", PETS[s].n, p.x, p.y, p.z);
    }
}

#[test]
fn nail_block_has_a_recipe_icon_and_name() {
    use crate::{icons, items, textures};
    assert!(!solid(NAIL) && draw(NAIL) == Draw::Model && items::placeable(NAIL as Id));
    assert_eq!((name(NAIL), items::name(NAIL as Id)), ("結界釘", "結界釘"));
    assert!(items::RECIPES.iter().any(|r| r.out == (NAIL as Id, 4)));
    assert!(icons::make(&textures::make()).contains_key(&(NAIL as Id)));
}

#[test]
fn held_lanterns_light_up_the_nearest_ones_first() {
    use crate::daynight::lamps_of;
    let me = [2.0, 11.0, 0.0];
    let l = lamps_of(me, [(me, TORCH as Id), ([5.0, 11.0, 0.0], DIRT as Id), ([3.0, 11.0, 0.0], LANTERN as Id)]);
    assert!(l[0].w > 0.0 && l[0].x == 2.0 && l[0].y > 11.0, "自己的在手的高度");
    assert!(l[1].w > 0.0 && l[1].x == 3.0);
    assert_eq!(l[2].w, 0.0, "拿泥土不會亮");
    // 比格數多:只留最近的
    let many = lamps_of(me, (0..20).rev().map(|i| ([2.0 + i as f32, 11.0, 0.0], TORCH as Id)));
    assert!(many.iter().enumerate().all(|(i, l)| l.x == 2.0 + i as f32));
    // 著色器的陣列大小要一樣
    let n = format!("const LAMPS: u32 = {}u;", crate::LAMPS);
    for s in [include_str!("../../assets/shaders/voxel.wesl"), include_str!("../../assets/shaders/char.wesl"), include_str!("../../assets/shaders/village.wesl")] {
        assert!(s.contains(&n));
    }
}

/// 左手:只收燈籠、一次一個,換下來的疊回背包;存檔讀得回來;右手拿別的也會亮
#[test]
fn the_left_hand_holds_one_lantern() {
    use crate::gear::{LEFT, Worn, part_of};
    use crate::ui::{Inv, swap_left};
    let (torch, lantern) = (TORCH as Id, LANTERN as Id);
    assert_eq!(part_of(torch), None, "右鍵還是放下,不是穿上");
    let mut inv = Inv::new(Bag::default(), 0);
    let mut w = Worn::default();
    inv.creative = false;
    swap_left(&mut inv, &mut w);
    assert_eq!(w.s[LEFT].id, 0, "背包裡沒有燈籠");
    inv.bag.s[0] = Slot::new(DIRT as Id, 5);
    inv.bag.s[1] = Slot::new(torch, 3);
    inv.bag.s[2] = Slot::new(lantern, 1);
    assert!(w.hold_left(&mut inv.bag, 0).is_none(), "泥土不行");
    inv.sel = 0;
    swap_left(&mut inv, &mut w);
    assert_eq!((w.s[LEFT], inv.bag.s[1].n), (Slot::new(torch, 1), 2));
    assert_eq!(w.sum, [0; 7], "沒有屬性");
    assert_eq!(crate::daynight::lit_hand(inv.held(), inv.left(&w)), torch);
    assert_eq!(Worn::from_text(&w.to_text()).s, w.s);
    let old: String = w.to_text().lines().take(8).map(|l| format!("{l}\n")).collect();
    assert_eq!(Worn::from_text(&old).s[LEFT].id, 0, "舊存檔 8 行");
    assert_eq!(Worn::from_text(&format!("{}{} 0\n", "0 0\n".repeat(8), DIRT)).s[LEFT].id, 0);
    // 換成紙燈籠:竹燈籠疊回去,總數不變
    w.hold_left(&mut inv.bag, 2).unwrap();
    assert_eq!((w.s[LEFT].id, inv.bag.count(torch), inv.bag.count(lantern)), (lantern, 3, 0));
    // 背包滿了:收不起來也換不掉,什麼都沒少
    for s in inv.bag.s.iter_mut() {
        *s = Slot::new(DIRT as Id, 64);
    }
    inv.bag.s[3] = Slot::new(torch, 2);
    let full = inv.bag.clone();
    assert!(w.hold_left(&mut inv.bag, 3).is_none());
    swap_left(&mut inv, &mut w);
    assert_eq!((w.s[LEFT].id, &inv.bag), (lantern, &full));
    // 創造模式:憑空拿,生存的兩邊都不動
    inv.creative = true;
    swap_left(&mut inv, &mut w);
    assert_eq!((inv.left(&w), w.s[LEFT].id, &inv.bag), (torch, lantern, &full));
    swap_left(&mut inv, &mut w);
    assert_eq!(inv.left(&w), 0);
    // 看得到:燈籠掛在左手那組
    assert!(crate::wings::lamp_boxes(torch).iter().all(|b| b[7] == 4.0));
    assert!(crate::wings::lamp_boxes(0).is_empty());
}

// ---- 背景存檔、載入、主畫面 ----

pub(crate) fn temp_saves(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("voxel-{name}-{}", std::process::id()))
}

pub(crate) fn someone(x: f32, y: f32, z: f32) -> crate::Me {
    crate::Me { body: Player::new([x, y, z]), yaw: 0.0, pitch: 0.0, jump_cd: 0.0, ready: false, from_save: true, space_t: -9.0 }
}

/// 遊戲中存檔交給背景寫:還沒寫完就讀,讀到的也是最新的;全部寫完後硬碟上是最後那份
#[test]
fn background_saves_read_back_the_newest() {
    let dir = temp_saves("queue");
    let mut c = Chunk::empty();
    for n in 1..=40u8 {
        c.set(0, 0, 0, n);
        save::chunk_later(&dir, (3, -4), c.clone());
        save::text_later(&dir, "coins.txt", n.to_string());
        assert!(save::has_chunk(&dir, (3, -4)), "排著要寫的也算存過");
        assert_eq!(save::load_chunk(&dir, (3, -4)).unwrap().get(0, 0, 0), n);
        assert_eq!(save::load_text(&dir, "coins.txt").unwrap(), n.to_string());
    }
    save::flush();
    assert_eq!(std::fs::read(save::chunk_path(&dir, (3, -4))).unwrap(), save::encode(&c));
    assert_eq!(std::fs::read_to_string(dir.join("coins.txt")).unwrap(), "40");
    assert!(!save::has_chunk(&dir, (0, 0)));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 寫不進去的不會不見:還讀得到,下次存檔時再寫一次
#[test]
fn failed_saves_are_kept_and_retried() {
    let dir = temp_saves("retry");
    std::fs::write(&dir, "資料夾的位置被一個檔案佔住").unwrap();
    save::text_later(&dir, "coins.txt", "7".into());
    save::flush();
    assert_eq!(save::load_text(&dir, "coins.txt").unwrap(), "7");
    assert!(save::trouble().is_some(), "存不進去要讓玩家知道");
    std::fs::remove_file(&dir).unwrap();
    save::text_later(&dir, "eq.txt", "新的".into());
    save::flush();
    assert_eq!(save::trouble(), None, "都存進去了");
    assert_eq!(std::fs::read_to_string(dir.join("coins.txt")).unwrap(), "7");
    assert_eq!(std::fs::read_to_string(dir.join("eq.txt")).unwrap(), "新的");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// save::take_bad 是整個程式共用的一份清單:會讀它的測試不能同時跑
static BAD_LIST: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 壞掉的存檔:改名成 .bad 留著、會告訴玩家;好的、本來就沒有的不會亂報
#[test]
fn broken_saves_are_kept_and_reported() {
    let _one = BAD_LIST.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_saves("broken");
    let mut c = crate::world::Chunk::empty();
    c.set(3, 40, 3, STONE);
    for cp in [(900, 1), (900, 2)] {
        save::save_chunk(&dir, cp, &c).unwrap();
    }
    save::save_text(&dir, "broken-a.txt", "好的").unwrap();
    std::fs::write(dir.join("c_900_1.bin"), b"half").unwrap();
    std::fs::write(dir.join("broken-b.txt"), [0u8; 40]).unwrap();
    std::fs::write(dir.join("broken-c.txt"), [0xff, 0xfe, 0x41]).unwrap();
    assert!(save::load_chunk(&dir, (900, 1)).is_none());
    assert!(save::load_chunk(&dir, (900, 2)).is_some_and(|c| c.get(3, 40, 3) == STONE));
    assert!(save::load_chunk(&dir, (900, 3)).is_none(), "沒存過");
    assert_eq!(save::load_text(&dir, "broken-a.txt").unwrap(), "好的");
    assert_eq!((save::load_text(&dir, "broken-b.txt"), save::load_text(&dir, "broken-c.txt")), (None, None));
    assert_eq!(std::fs::read(dir.join("c_900_1.bad")).unwrap(), b"half", "原本的留著");
    assert!(!dir.join("c_900_1.bin").exists() && dir.join("broken-b.bad").exists() && dir.join("broken-c.bad").exists());
    let mut bad = save::take_bad();
    bad.retain(|f| f.0.starts_with("c_900_") || f.0.starts_with("broken-"));
    assert_eq!(bad, ["c_900_1.bin", "broken-b.txt", "broken-c.txt"].map(|f| (f.to_string(), None)));
    assert_eq!(crate::savegame::bad_msg(&bad), ["存檔壞了一部分,沒有備份,變回原本的樣子:1 塊地、broken-b.txt、broken-c.txt"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 每天一份備份:只留最近 3 份,之後改了存檔不會動到備份;壞掉的檔從最新的好備份補回來
#[test]
fn daily_backups_repair_broken_files() {
    let _one = BAD_LIST.lock().unwrap_or_else(|e| e.into_inner());
    use crate::savegame::{bad_msg, seed_of};
    let dir = temp_saves("backup");
    let day = |d: u32| format!("2026-12-{d:02}");
    let has = || {
        let mut v: Vec<_> = std::fs::read_dir(dir.join("backup")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    };
    save::backup(&dir, &day(1)).unwrap();
    assert!(!dir.exists(), "還沒有世界:不用備份");
    let chunk = |b: u8| {
        let mut c = crate::world::Chunk::empty();
        c.set(3, 40, 3, b);
        c
    };
    let at = |d: Option<u32>| {
        let from = d.map_or(dir.clone(), |d| dir.join("backup").join(day(d)));
        save::load_chunk(&from, (901, 1)).map(|c| c.get(3, 40, 3))
    };
    std::fs::create_dir_all(dir.join("backup").join("我自己放的")).unwrap();
    save::save_text(&dir, "seed.txt", "77\n").unwrap();
    // 第 1–4 天:每天開遊戲(備份前一天玩到的),再把那塊改掉
    for (d, b) in [(1, STONE), (2, DIRT), (3, PLANK), (4, SAND)] {
        save::save_text(&dir, "backup-bag.txt", &format!("第 {d} 天")).unwrap();
        save::save_chunk(&dir, (901, 1), &chunk(b)).unwrap();
        save::backup(&dir, &day(d)).unwrap();
        save::save_chunk(&dir, (901, 1), &chunk(GRASS)).unwrap();
        save::backup(&dir, &day(d)).unwrap();
        assert_eq!((at(Some(d)), at(None)), (Some(b), Some(GRASS)), "同一天只做一次,之後改的不會動到備份");
    }
    assert_eq!(has(), [day(2), day(3), day(4), "我自己放的".into()], "留 3 份,別的資料夾不碰");
    // 在原地被改壞(不是寫新檔再改名):備份不能跟著壞
    let two = |f: &str| std::fs::read(dir.join("backup").join(f).join("seed.txt")).unwrap();
    std::fs::write(dir.join("seed.txt"), "壞").unwrap();
    assert_eq!((two(&day(3)), two(&day(4))), (b"77\n".to_vec(), b"77\n".to_vec()));
    // 今天的備份也是壞的:用前一天的;沒備份過的那塊救不回來
    std::fs::remove_file(dir.join("backup").join(day(4)).join("c_901_1.bin")).unwrap();
    for f in ["c_901_1.bin", "c_901_2.bin", "backup-bag.txt", "seed.txt", "seed-copy.txt", "backup/2026-12-04/c_901_1.bin"] {
        std::fs::write(dir.join(f), [0u8; 30]).unwrap();
    }
    assert_eq!(at(None), Some(PLANK));
    assert!(save::load_chunk(&dir, (901, 2)).is_none());
    assert_eq!(save::load_text(&dir, "backup-bag.txt").unwrap(), "第 4 天");
    assert_eq!(seed_of(&dir, None), 77, "地圖編號兩份都壞也救得回來");
    let mut bad = save::take_bad();
    bad.retain(|f| f.0.starts_with("c_901_") || f.0.starts_with("backup-"));
    assert_eq!(bad, [("c_901_1.bin".into(), Some(day(3))), ("c_901_2.bin".into(), None), ("backup-bag.txt".into(), Some(day(4)))]);
    assert_eq!(bad_msg(&bad), ["存檔壞了一部分,用 2026-12-03 的備份補回來了:1 塊地、backup-bag.txt", "存檔壞了一部分,沒有備份,變回原本的樣子:1 塊地"]);
    // 補回去了:再讀一次是好的,不會再報
    assert_eq!(at(None), Some(PLANK));
    assert!(!save::take_bad().iter().any(|f| f.0.starts_with("c_901_")));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 存檔只是被別的程式(防毒、OneDrive)佔住:等它放開再讀。一直不放就先用備份,但比較新的那份不能弄丟
#[cfg(windows)]
#[test]
fn a_locked_save_is_not_a_broken_one() {
    use std::os::windows::fs::OpenOptionsExt;
    let _one = BAD_LIST.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_saves("held");
    save::save_text(&dir, "held.txt", "昨天").unwrap();
    save::backup(&dir, "2026-12-22").unwrap();
    save::save_text(&dir, "held.txt", "今天").unwrap();
    let hold = || std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("held.txt")).unwrap();
    let told = || save::take_bad().into_iter().filter(|f| f.0 == "held.txt").collect::<Vec<_>>();
    let a_moment = || {
        let h = hold();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            drop(h);
        })
    };
    // 佔住一下子
    let t = a_moment();
    assert_eq!(save::load_text(&dir, "held.txt").unwrap(), "今天");
    t.join().unwrap();
    assert_eq!(told(), []);
    // 一直不放
    let h = hold();
    assert_eq!(save::load_text(&dir, "held.txt").unwrap(), "昨天");
    assert_eq!(told(), [("held.txt".to_string(), Some("2026-12-22".to_string()))]);
    assert!(save::save_text(&dir, "held.txt", "昨天,接著玩").is_err(), "還佔著,寫不進去");
    drop(h);
    let now = |f: &str| std::fs::read_to_string(dir.join(f)).ok();
    assert_eq!((now("held.txt").as_deref(), now("held.bad")), (Some("今天"), None), "沒有被備份蓋掉");
    // 遊戲接著存:沒讀到的那份留在 .bad,之後再存也不會動到它
    for s in ["昨天,接著玩", "昨天,又玩一下"] {
        save::save_text(&dir, "held.txt", s).unwrap();
        assert_eq!((now("held.txt").as_deref(), now("held.bad").as_deref()), (Some(s), Some("今天")));
    }
    // 備份時剛好有檔被佔住一下子:也等得到,不會整份做不成
    let t = a_moment();
    save::backup(&dir, "2026-12-23").unwrap();
    t.join().unwrap();
    assert_eq!(now("backup/2026-12-23/held.txt").as_deref(), Some("昨天,又玩一下"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 同一份存檔只能開一個:第二個進不去,第一個關了就可以
#[test]
fn one_game_per_save() {
    use crate::savegame::lock_saves;
    use std::time::Duration;
    let dir = temp_saves("lock");
    let first = lock_saves(&dir, Duration::ZERO).unwrap();
    assert!(first.is_some());
    assert!(lock_saves(&dir, Duration::from_millis(120)).is_err());
    // 自己重開時前一個還沒關完:等它
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(first);
    });
    assert!(lock_saves(&dir, Duration::from_secs(10)).unwrap().is_some());
    t.join().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 改可視距離:調近就只留近的,調遠就把多出來的都載入、畫好;畫過的不重畫
#[test]
fn view_distance_changes_what_is_drawn() {
    use crate::chunks::{around, in_view};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Assets, Mesh};
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let dir = temp_saves("dist");
    let mut w = ecs_world();
    w.insert_resource(World::default());
    w.insert_resource(crate::Saves { dir: dir.clone(), ..Default::default() });
    w.insert_resource(Assets::<Mesh>::default());
    w.spawn(someone(8.5, 40.0, 8.5));
    let sites = crate::sites::Sites { idle: true, ..Default::default() };
    let mut go = |r: i32| {
        w.resource_mut::<crate::view::View>().dist = r;
        let t = std::time::Instant::now();
        loop {
            w.run_system_once(crate::stream_chunks).unwrap();
            w.run_system_once(crate::start_meshing).unwrap();
            w.run_system_once(crate::finish_meshing).unwrap();
            if crate::title::progress(w.resource::<World>(), w.resource::<crate::Chunks>(), &sites, (0, 0), r) >= 1.0 {
                break;
            }
            assert!(t.elapsed().as_secs() < 60, "可視距離 {r} 載入不完");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let (all, ch) = (w.resource::<World>().chunks.len(), w.resource::<crate::Chunks>());
        assert!(around(r).filter(|c| in_view(c.0, c.1, r)).all(|c| ch.entities.contains_key(&c)));
        (all, ch.entities.clone())
    };
    let (small, near) = go(5);
    assert_eq!((small, near.len()), (around(5).count(), 81));
    let (_, far) = go(12);
    assert_eq!(far.len(), 441);
    assert!(near.iter().all(|(c, e)| far[c] == *e), "本來就畫好的不用重畫");
    let (again, _) = go(5);
    assert!(again < around(8).count(), "調近就卸下遠的,還有 {again} 塊");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 整理:疊好、照種類排、一個都不少;收進箱子:只收箱子裡有的,快捷欄和裝備不動
#[test]
fn tidy_and_stash_keep_every_item() {
    use crate::items::{Bag, HOT, Slot, chest_stash, max_stack, tidy};
    let (stone, dirt) = (STONE as items::Id, DIRT as items::Id);
    let (sword, map, hat) = (120, items::TREASURE_MAP, crate::gear::id(3, 0));
    let count = |l: &[&[Slot]]| {
        let mut m = std::collections::BTreeMap::new();
        for s in l.iter().flat_map(|s| s.iter()).filter(|s| !s.is_empty()) {
            *m.entry((s.id, s.g)).or_insert(0u32) += s.n as u32;
        }
        m
    };
    let good = 3 * crate::gear::G24 + 5;
    let mut s = [Slot::EMPTY; 12];
    for (i, x) in [(1, (stone, 40, 0)), (2, (hat, 1, 5)), (4, (dirt, 3, 0)), (5, (stone, 50, 0)), (7, (hat, 1, good)), (8, (map, 1, 9)), (9, (map, 1, 4)), (11, (sword, 1, 0))] {
        s[i] = Slot { id: x.0, n: x.1, g: x.2 };
    }
    let was = count(&[&s]);
    tidy(&mut s);
    assert_eq!(count(&[&s]), was);
    let m = max_stack(stone);
    assert_eq!((s[0].id, s[1].id, s[1].n), (dirt, stone, m.min(90)), "泥土在石頭前面,跟目錄一樣");
    let hats: Vec<u32> = s.iter().filter(|q| q.id == hat).map(|q| q.g).collect();
    assert_eq!(hats, [good, 5], "好的在前面");
    let used = s.iter().filter(|q| !q.is_empty()).count();
    assert!(s[..used].iter().all(|q| !q.is_empty()), "空格都在後面");
    let same = s;
    tidy(&mut s);
    assert!(s == same, "再整理一次不會變");

    let mut bag = Bag::default();
    bag.s[0] = Slot::new(stone, 7); // 快捷欄
    bag.s[HOT] = Slot::new(stone, 20);
    bag.s[HOT + 1] = Slot::new(dirt, 9); // 箱子裡沒有
    bag.s[HOT + 2] = Slot { id: hat, n: 1, g: good };
    let mut chest = [Slot::EMPTY; items::CHEST_SLOTS];
    chest[3] = Slot::new(stone, 1);
    chest[4] = Slot { id: hat, n: 1, g: 5 };
    let was = count(&[&bag.s, &chest]);
    assert_eq!(chest_stash(&mut bag, &mut chest), (20, false));
    assert_eq!(count(&[&bag.s, &chest]), was);
    assert_eq!((bag.s[0].n, bag.s[HOT].n, bag.s[HOT + 1].n, bag.s[HOT + 2].g, chest[3].n), (7, 0, 9, good, 21));
    assert_eq!(chest_stash(&mut bag, &mut chest), (0, false));
    // 箱子快滿了:放得下多少算多少
    chest = [Slot::new(dirt, max_stack(dirt)); items::CHEST_SLOTS];
    chest[0].n -= 4;
    assert_eq!(chest_stash(&mut bag, &mut chest), (4, true));
    assert_eq!(bag.s[HOT + 1].n, 5);
}

/// 背包和箱子之間拖:裝備拖到同一種裝備上就交換(附的能力不一樣),可以疊的照樣疊
#[test]
fn dragging_gear_onto_the_same_gear_swaps() {
    use crate::items::{Area, Bag, Id, Slot, chest_drag, max_stack};
    let gear = crate::gear::id(3, 0);
    let mut bag = Bag::default();
    let mut chest = [Slot::EMPTY; crate::items::CHEST_SLOTS];
    let (a, b) = (Slot { id: gear, n: 1, g: 7 }, Slot { id: gear, n: 1, g: 4 * crate::gear::G24 + 7 });
    (bag.s[0], chest[0]) = (a, b);
    chest_drag(&mut bag, &mut chest, Area::Bag, 0, Area::Chest, 0);
    assert!(bag.s[0].g == b.g && chest[0].g == a.g);
    chest_drag(&mut bag, &mut chest, Area::Chest, 0, Area::Bag, 0);
    assert!(bag.s[0].g == a.g && chest[0].g == b.g);
    let (rock, m) = (STONE as Id, max_stack(STONE as Id));
    (bag.s[1], chest[1]) = (Slot { id: rock, n: 5, ..Slot::EMPTY }, Slot { id: rock, n: m - 2, ..Slot::EMPTY });
    chest_drag(&mut bag, &mut chest, Area::Bag, 1, Area::Chest, 1);
    assert_eq!((bag.s[1].n, chest[1].n), (3, m));
}

/// 規劃好的地城真的挖得出來,就算剛好在兩個地區的交界或水邊
/// (這些都是以前附近找不到地方、整座沒蓋出來的)
#[test]
fn dungeons_fit_at_region_edges_and_shores() {
    use crate::dungeon;
    let hard = [(2436629626, -169, -158), (2286551923, -153, -161), (3070740844, -179, -155), (641620766, 177, -178)];
    std::thread::scope(|t| {
        for (seed, x, z) in hard {
            t.spawn(move || {
                let g = terrain::Gen::new(seed);
                let mut w = World::default();
                let r = dungeon::REACH + 3;
                for cz in (z - r).div_euclid(CW)..=(z + r).div_euclid(CW) {
                    for cx in (x - r).div_euclid(CW)..=(x + r).div_euclid(CW) {
                        w.chunks.insert((cx, cz), g.generate((cx, cz)));
                    }
                }
                assert!(dungeon::build_near(&mut w, &g, seed, x, z).is_some(), "{seed} ({x}, {z})");
            });
        }
    });
}

/// 載入:背景讀,比看得到的多一圈;看得到的每一塊只畫一次,走過去也只畫新看到的。改過的卸下再載入還在
#[test]
fn ecs_streaming_draws_each_chunk_once() {
    use crate::chunks::{around, in_view};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Assets, Mesh};
    use std::collections::{HashMap, HashSet};
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    // 看得到的,旁邊八個一定都會載入
    let load: HashSet<(i32, i32)> = around(crate::VIEW).collect();
    for &(x, z) in load.iter().filter(|c| in_view(c.0, c.1, crate::VIEW)) {
        assert!((-1..=1).all(|dz| (-1..=1).all(|dx| load.contains(&(x + dx, z + dz)))), "({x}, {z})");
    }
    let dir = temp_saves("stream");
    let mut w = ecs_world();
    w.insert_resource(World::default());
    w.insert_resource(crate::Saves { dir: dir.clone(), ..Default::default() });
    w.insert_resource(Assets::<Mesh>::default());
    let me = w.spawn(someone(8.5, 40.0, 8.5)).id();
    let sites = crate::sites::Sites { idle: true, ..Default::default() };
    // 站到 (cx, cz) 那個區塊,跑到附近都載入、都畫好;回傳每一塊畫了幾次
    let go = |w: &mut bevy::ecs::world::World, cx: i32, cz: i32| {
        w.get_mut::<crate::Me>(me).unwrap().body.pos = [(cx * CW) as f32 + 8.5, 40.0, (cz * CW) as f32 + 8.5];
        let mut drawn: HashMap<(i32, i32), u32> = HashMap::new();
        let t0 = std::time::Instant::now();
        loop {
            w.run_system_once(crate::stream_chunks).unwrap();
            let was: HashSet<(i32, i32)> = w.resource::<crate::Chunks>().tasks.keys().copied().collect();
            w.run_system_once(crate::start_meshing).unwrap();
            for cp in w.resource::<crate::Chunks>().tasks.keys().filter(|cp| !was.contains(cp)) {
                *drawn.entry(*cp).or_default() += 1;
            }
            w.run_system_once(crate::finish_meshing).unwrap();
            if crate::title::progress(w.resource::<World>(), w.resource::<crate::Chunks>(), &sites, (cx, cz), crate::VIEW) >= 1.0 {
                return drawn;
            }
            assert!(t0.elapsed().as_secs() < 120, "一直載入不完");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    };
    let first = go(&mut w, 0, 0);
    assert_eq!(w.resource::<World>().chunks.len(), load.len());
    assert_eq!(first.len(), load.iter().filter(|c| in_view(c.0, c.1, crate::VIEW)).count(), "看得到的都畫、看不到的不畫");
    assert!(first.values().all(|&n| n == 1), "每一塊只畫一次:{first:?}");
    assert!(w.get::<crate::Me>(me).unwrap().ready);
    // 往東走一個區塊:只畫新看到的
    let next = go(&mut w, 1, 0);
    let new: HashSet<(i32, i32)> = load.iter().map(|c| (c.0 + 1, c.1)).filter(|c| in_view(c.0 - 1, c.1, crate::VIEW) && !in_view(c.0, c.1, crate::VIEW)).collect();
    assert_eq!(next.keys().copied().collect::<HashSet<_>>(), new);
    assert!(next.values().all(|&n| n == 1), "{next:?}");
    // 改一格,走到很遠再回來
    w.resource_mut::<World>().set(5, 60, 5, PLANK);
    go(&mut w, 40, 0);
    assert!(!w.resource::<World>().chunks.contains_key(&(0, 0)), "遠的卸下了");
    go(&mut w, 0, 0);
    assert_eq!(w.resource::<World>().get(5, 60, 5), PLANK);
    save::flush();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 背景正在讀的區塊剛好被蓋了東西:讀到的是沒蓋的樣子,不能放進世界;蓋好的比「蓋過了」先寫進硬碟
#[test]
fn ecs_site_drops_stale_loads() {
    use crate::sites::{Kind, Made, Out, Site, Sites};
    use bevy::ecs::system::RunSystemOnce;
    let pool = bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let dir = temp_saves("site");
    let mut w = ecs_world();
    w.insert_resource(crate::Saves { dir: dir.clone(), ..Default::default() });
    w.insert_resource(crate::Story { level: crate::mobs::LEVEL0, prog_t: 1.0, ..Default::default() });
    w.spawn(someone(8.5, 11.0, 8.5));
    let i = Chunk::idx(3, 50, 4);
    let out = Out { site: Site { kind: Kind::Dungeon, cell: (0, 0), x: 80, z: 80 }, made: Made::Dungeon(Some(crate::dungeon::Dun { r: 0, e: [80, 20, 80], t: [90, 5, 80] })), edits: vec![((5, 5), vec![(i as u32, PLANK)]), ((0, 0), vec![(i as u32, PLANK)])], fresh: Default::default(), chests: Vec::new(), ms: 0.0 };
    w.insert_resource(Sites { job: Some(pool.spawn(async move { out })), ..Default::default() });
    w.resource_mut::<crate::Chunks>().loads.insert((5, 5), pool.spawn(async { Chunk::empty() }));
    let t0 = std::time::Instant::now();
    while w.resource::<Sites>().job.is_some() {
        w.run_system_once(crate::sites::tick).unwrap();
        assert!(t0.elapsed().as_secs() < 60);
    }
    assert!(!w.resource::<crate::Chunks>().loads.contains_key(&(5, 5)), "讀到一半的不要了");
    assert_eq!(save::load_chunk(&dir, (5, 5)).unwrap().blocks[i], PLANK, "再讀一次就是蓋好的");
    assert_eq!(w.resource::<World>().get(3, 50, 4), PLANK, "載入中的直接改");
    save::flush();
    assert_eq!(save::decode(&std::fs::read(save::chunk_path(&dir, (0, 0))).unwrap()).unwrap().blocks[i], PLANK);
    assert!(std::fs::read_to_string(dir.join("sites.txt")).unwrap().contains("d 0 0"));
    assert_eq!(w.resource::<crate::Story>().sealed, [[90, 5, 80]], "地城的寶箱還沒有人開過");
    assert_eq!(std::fs::read_to_string(dir.join("sealed.txt")).unwrap(), "90 5 80\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 平地中間挖一個池子(x、z 各 2..13),水面在 y = 10,deep 格深
fn pond(deep: i32) -> World {
    let mut w = flat_world(1, 10);
    for x in 2..13 {
        for z in 2..13 {
            for y in 11 - deep..=10 {
                w.set(x, y, z, WATER);
            }
        }
    }
    w
}

/// 什麼時候釣得到什麼;料理用的魚編號沒有寫錯
#[test]
fn fish_come_with_the_season_night_and_rain() {
    use crate::fish::{self, FISH, FISH0, Spot};
    let can = |n: &str, s: Spot| fish::weight(FISH.iter().position(|q| q.n == n).unwrap(), s) > 0.0;
    let day = Spot { season: 0, night: false, rain: false, region: 0, deep: false };
    assert!(can("鯽魚", day) && can("錦鯉", day) && can("山女魚", day));
    assert!(!can("香魚", day) && !can("鮭魚", day) && !can("公魚", day) && !can("鰻魚", day) && !can("泥鰍", day));
    assert!(can("香魚", Spot { season: 1, ..day }) && can("鮭魚", Spot { season: 2, ..day }) && can("公魚", Spot { season: 3, ..day }));
    assert!(can("鰻魚", Spot { night: true, ..day }) && can("泥鰍", Spot { rain: true, ..day }));
    assert!(can("公魚", Spot { season: 1, region: 4, ..day }), "雪山一年四季都有");
    // 每種情形:抽到的都是釣得到的,平均賣價印出來看
    for season in 0..4 {
        for (night, rain) in [(false, false), (true, false), (false, true)] {
            let s = Spot { season, night, rain, region: 0, deep: false };
            let n = 4000;
            let got: Vec<usize> = (0..n).map(|i| fish::pick(s, 1.0, i as f32 / n as f32)).collect();
            assert!(got.iter().all(|&k| fish::weight(k, s) > 0.0));
            let avg = got.iter().map(|&k| FISH[k].p).sum::<u32>() as f32 / n as f32;
            let koi = got.iter().filter(|&&k| FISH[k].n == "錦鯉").count() as f32 / n as f32 * 100.0;
            println!("{}天 晚上 {night} 下雨 {rain}:一條平均 {avg:.1} 元,錦鯉 {koi:.1}%", crate::farm::SEASONS[season]);
        }
    }
    for (dish, want) in [("烤鯽魚", "鯽魚"), ("鹽烤香魚", "香魚"), ("鮭魚飯糰", "鮭魚"), ("鰻魚飯", "鰻魚")] {
        let d = crate::farm::DISHES.iter().find(|d| d.n == dish).unwrap();
        assert!(d.i.iter().any(|&(c, _)| c >= FISH0 as usize && items::name(c as Id) == want), "{dish}");
    }
    assert!(items::how(FISH0).contains("煮成料理") && !items::how(FISH0 + 8).contains("料理"));
}

/// 拋竿:要落在兩格深的水上;等、上鉤、沒收竿就跑掉、再等下一條;下雨快一倍
#[test]
fn fishing_line_lands_waits_and_bites() {
    use crate::fish::{Line, News, St};
    let run = |w: &World, l: &mut Line, rain: bool| {
        for i in 1..5000 {
            if let Some(n) = l.step(w, 0.02, rain, || 10.0) {
                return (n, i as f32 * 0.02);
            }
        }
        panic!("一直沒有結果");
    };
    let (eye, look) = ([1.0, 12.5, 7.5], [0.9, -0.436, 0.0]);
    let w = pond(3);
    let mut l = Line::cast(eye, look, 0);
    assert_eq!(run(&w, &mut l, false).0, News::Splash);
    assert!((l.p[1] - 10.875).abs() < 1e-4 && l.p[0] > 2.0 && l.p[0] < 13.0, "浮在水面上:{:?}", l.p);
    let (n, t) = run(&w, &mut l, false);
    assert!(n == News::Bite && (t - 10.0).abs() < 0.1, "{t}");
    let (n, t) = run(&w, &mut l, false);
    assert!(n == News::Lost && (1.0..1.6).contains(&t), "{t}");
    assert_eq!(l.st, St::Wait(10.0));
    let (n, t) = run(&w, &mut l, true);
    assert!(n == News::Bite && (t - 5.0).abs() < 0.1, "下雨:{t}");
    // 拋不成的:太淺、地上、岩漿、結冰、等到一半水沒了
    let fail = |w: &World| run(w, &mut Line::cast(eye, look, 0), false).0;
    assert!(matches!(fail(&pond(1)), News::Fail(s) if s.contains("太淺")));
    assert_eq!(fail(&flat_world(1, 10)), News::Fail("沒拋到水裡"));
    let mut lava = pond(2);
    let mut ice = pond(3);
    for x in 2..13 {
        for z in 2..13 {
            lava.set(x, 10, z, LAVA);
            ice.set(x, 10, z, ICE);
        }
    }
    assert_eq!(fail(&lava), News::Fail("岩漿裡沒有魚"));
    assert_eq!(fail(&ice), News::Fail("沒拋到水裡"));
    let mut l = Line::still([7.5, 10.875, 7.5], false);
    assert_eq!(run(&flat_world(1, 10), &mut l, false).0, News::Fail("水不見了"));
}

/// 出生點附近的水大多夠深,拿到釣竿就釣得到
#[test]
fn water_near_spawn_is_deep_enough_to_fish() {
    let g = terrain::Gen::new(crate::SEED);
    let w = area(&g, 0, 0, 96);
    let (mut all, mut deep) = (0, 0);
    let mut near = f32::MAX;
    for x in -90..=90 {
        for z in -90..=90 {
            let y = terrain::WATER_LVL;
            if w.get(x, y, z) == WATER {
                all += 1;
                if w.get(x, y - 1, z) == WATER {
                    deep += 1;
                    near = near.min((x as f32).hypot(z as f32));
                }
            }
        }
    }
    println!("出生點 90 格內:水面 {all} 格,兩格深以上 {deep} 格,最近的離出生點 {near:.0} 格");
    assert!(deep * 2 > all && near < 60.0);
}

/// 整套走一次:右鍵拋竿、上鉤時收竿拿到魚;太早收沒有魚;換手上的東西線就收回來;創造模式不給東西;背包滿了掉在腳邊
#[test]
fn ecs_fishing_puts_the_catch_in_the_bag() {
    use crate::fish::{self, FISH, FISH0, Fishing, Line, St};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    let mut w = ecs_world();
    w.insert_resource(pond(3));
    w.init_resource::<Fishing>();
    w.init_resource::<crate::drops::Drops>();
    w.insert_resource(crate::sfx::Sfx::default());
    let mut me = someone(1.0, 11.0, 7.5);
    me.ready = true;
    w.spawn((me, Transform::from_xyz(1.0, 12.5, 7.5).looking_to(Vec3::new(0.9, -0.436, 0.0), Vec3::Y)));
    let count = |w: &bevy::ecs::world::World| (0..FISH.len() as Id).map(|k| w.resource::<crate::ui::Inv>().bag.count(FISH0 + k)).sum::<u32>();
    let pull = |w: &mut bevy::ecs::world::World| {
        w.resource_mut::<Fishing>().pull = true;
        w.run_system_once(fish::tick).unwrap();
    };
    // 手上不是釣竿:什麼事都沒有
    pull(&mut w);
    assert!(w.resource::<Fishing>().line.is_none());
    w.resource_mut::<crate::ui::Inv>().bag.s[0] = Slot::new(items::ROD, 1);
    pull(&mut w);
    assert!(matches!(w.resource::<Fishing>().line, Some(Line { st: St::Fly, .. })));
    for _ in 0..200 {
        w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(16));
        w.run_system_once(fish::tick).unwrap();
    }
    assert!(matches!(w.resource::<Fishing>().line, Some(Line { st: St::Wait(_), .. })), "浮在水上等");
    // 太早收:沒有魚
    pull(&mut w);
    assert!(w.resource::<Fishing>().line.is_none() && count(&w) == 0);
    // 上鉤時收:一條,釣竿還在
    let bite = || Some(Line::still([7.5, 10.875, 7.5], true));
    w.resource_mut::<Fishing>().line = bite();
    pull(&mut w);
    assert!(w.resource::<Fishing>().line.is_none() && count(&w) == 1);
    assert_eq!(w.resource::<crate::ui::Inv>().held(), items::ROD);
    // 餌:等魚的時候掛上去,咬住時吃掉一個;釣竿好一點,收竿的時間長一點
    w.resource_mut::<crate::ui::Inv>().bag.s[0] = Slot::new(items::ROD + 3, 1);
    w.resource_mut::<crate::ui::Inv>().bag.s[5] = Slot::new(items::BAIT0, 2);
    pull(&mut w);
    let mut waited = 0.0;
    for _ in 0..4000 {
        w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(16));
        w.run_system_once(fish::tick).unwrap();
        if matches!(w.resource::<Fishing>().line, Some(Line { st: St::Bite(_), .. })) {
            break;
        }
        waited += 0.016;
    }
    assert!((1.9..6.5).contains(&waited), "最好的釣竿加蚯蚓:2 到 5 秒就上鉤 {waited}");
    let l = w.resource::<Fishing>().line.as_ref().map(|l| (l.rod, l.bait, l.st)).unwrap();
    assert!(l.0 == 3 && l.1 == Some(0) && matches!(l.2, St::Bite(t) if t > 2.0));
    assert_eq!(w.resource::<crate::ui::Inv>().bag.count(items::BAIT0), 1, "吃掉一個");
    w.resource_mut::<Fishing>().line = None;
    // 換手上的東西、走太遠:線收回來
    w.resource_mut::<Fishing>().line = bite();
    w.resource_mut::<crate::ui::Inv>().sel = 1;
    w.run_system_once(fish::tick).unwrap();
    assert!(w.resource::<Fishing>().line.is_none());
    w.resource_mut::<crate::ui::Inv>().sel = 0;
    w.resource_mut::<Fishing>().line = Some(Line::still([30.5, 10.875, 7.5], true));
    pull(&mut w);
    assert!(w.resource::<Fishing>().line.is_none() && count(&w) == 1);
    // 創造模式:背包不動
    w.resource_mut::<crate::ui::Inv>().creative = true;
    w.resource_mut::<crate::ui::Inv>().cinv[0] = items::ROD;
    w.resource_mut::<Fishing>().line = bite();
    pull(&mut w);
    assert_eq!(count(&w), 1);
    w.resource_mut::<crate::ui::Inv>().creative = false;
    // 背包滿了:掉在腳邊
    for s in w.resource_mut::<crate::ui::Inv>().bag.s[1..].iter_mut() {
        *s = Slot::new(BED as Id, 64);
    }
    w.resource_mut::<Fishing>().line = bite();
    pull(&mut w);
    assert_eq!((count(&w), w.resource::<crate::drops::Drops>().born.len()), (0, 1));
}

/// 停在主畫面的世界(什麼都還沒載入),和它的視窗
fn title_world() -> (bevy::ecs::world::World, bevy::ecs::entity::Entity) {
    use bevy::prelude::*;
    let mut w = ecs_world();
    w.insert_resource(crate::Stage::Title);
    w.insert_resource(crate::World::default());
    w.insert_resource(Time::<Real>::default());
    w.insert_resource(crate::sites::Sites::default());
    w.init_resource::<crate::Saves>();
    w.insert_resource(crate::ui::UiFont(Handle::default()));
    w.insert_resource(crate::sfx::Sfx::default());
    w.insert_resource(crate::view::View::default());
    w.init_resource::<Messages<AppExit>>();
    w.init_resource::<ButtonInput<MouseButton>>();
    w.init_resource::<ButtonInput<KeyCode>>();
    let win = w.spawn((Window { focused: true, ..default() }, bevy::window::PrimaryWindow)).id();
    w.spawn((someone(8.5, 11.0, 8.5), Transform::default()));
    (w, win)
}

/// 在面板上按「傳過去」:那一下不會又挖掉(或打)面板後面的方塊,到了那邊還沒放開也不會;放開再按才算。E 也一樣
#[test]
fn ecs_panel_click_does_not_reach_the_world() {
    use crate::jobs::Page;
    use crate::ui::{self, Hit, Inv};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::mouse::AccumulatedMouseScroll;
    use bevy::prelude::*;
    let (mut w, win) = title_world();
    w.init_resource::<AccumulatedMouseScroll>();
    let mut gizmos = GizmoConfigStore::default();
    gizmos.insert(GizmoConfig::default(), DefaultGizmoConfigGroup);
    w.insert_resource(gizmos);
    w.init_resource::<crate::drops::Drops>();
    w.init_resource::<crate::Mining>();
    w.init_resource::<crate::mobs::Mobs>();
    w.init_resource::<crate::gear::Worn>();
    w.init_resource::<crate::Wallet>();
    w.init_resource::<crate::band::Band>();
    w.init_resource::<crate::prog::Prog>();
    w.init_resource::<crate::village::Quests>();
    w.init_resource::<crate::Tut>();
    w.init_resource::<crate::folk::Folks>();
    w.init_resource::<crate::fish::Fishing>();
    w.insert_resource(crate::Saves { dir: std::env::temp_dir().join("voxel-unused"), ..Default::default() });
    w.insert_resource(crate::Story { level: crate::mobs::LEVEL0, prog_t: 1.0, ..Default::default() });
    let mut land = flat_world(1, 10);
    let (a, b) = ([8, 12, 6], [400, 11, 400]);
    land.set(a[0], a[1], a[2], SHRINE);
    w.insert_resource(land);
    w.resource_mut::<crate::mobs::Health>().calm = 999.0;
    w.resource_mut::<crate::Story>().shrines = vec![crate::shrine::Shrine { p: a, n: "甲".into() }, crate::shrine::Shrine { p: b, n: "乙".into() }];
    // 眼睛正對著祠
    let mut q = w.query::<(&mut crate::Me, &mut Transform)>();
    let (mut me, mut tf) = q.single_mut(&mut w).unwrap();
    me.ready = true;
    *tf = Transform::from_xyz(8.5, 12.5, 8.5);
    w.spawn((ComputedNode { size: Vec2::new(80.0, 30.0), ..default() }, UiGlobalTransform::from_translation(Vec2::new(300.0, 100.0)), Hit::Talk(crate::talkui::TalkHit::Warp(b))));
    w.get_mut::<Window>(win).unwrap().set_physical_cursor_position(Some(bevy::math::DVec2::new(300.0, 100.0)));
    {
        let mut inv = w.resource_mut::<Inv>();
        inv.creative = true;
        inv.cinv[0] = STONE as Id;
        inv.sel = 0;
        inv.open = true;
        inv.page = Page::Shrine(a);
    }
    let (panel, act) = (w.register_system(ui::panel_mouse), w.register_system(crate::act::interact));
    let frame = |w: &mut bevy::ecs::world::World| {
        w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
        w.resource_mut::<Inv>().ccd = 0.0;
        w.run_system(panel).unwrap();
        w.run_system(act).unwrap();
        w.resource_mut::<ButtonInput<MouseButton>>().clear();
        w.resource_mut::<ButtonInput<KeyCode>>().clear();
    };
    let at = |w: &bevy::ecs::world::World, p: [i32; 3]| w.resource::<crate::World>().get(p[0], p[1], p[2]);
    frame(&mut w);
    w.resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    frame(&mut w);
    assert!(!w.resource::<Inv>().open && w.resource::<crate::Story>().warp.is_some(), "傳了,面板關了");
    assert_eq!(at(&w, a), SHRINE, "按下去那一格");
    for _ in 0..5 {
        frame(&mut w);
    }
    assert_eq!(at(&w, a), SHRINE, "還沒放開");
    w.resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
    frame(&mut w);
    w.resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    frame(&mut w);
    assert_eq!(at(&w, a), AIR, "放開再按:照樣挖");
    w.resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);

    // E:面板開著時按住,關掉之後不會自己放方塊
    w.resource_mut::<crate::World>().set(a[0], a[1], a[2], STONE);
    let front = [8, 12, 7];
    w.resource_mut::<Inv>().open = true;
    w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyE);
    frame(&mut w);
    w.resource_mut::<Inv>().open = false;
    for _ in 0..5 {
        frame(&mut w);
    }
    assert_eq!(at(&w, front), AIR, "E 還沒放開");
    w.resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::KeyE);
    frame(&mut w);
    w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyE);
    frame(&mut w);
    assert_eq!(at(&w, front), STONE, "放開再按:照樣放");

    // 改寵物的名字:按鍵只給名字用,別的系統看不到(以前打 c 會切換創造模式)
    w.init_resource::<Messages<bevy::input::keyboard::KeyboardInput>>();
    w.init_resource::<Messages<Ime>>();
    let press = |w: &mut bevy::ecs::world::World, rename| {
        let mut inv = w.resource_mut::<Inv>();
        (inv.open, inv.page, inv.rename) = (true, Page::Pets, rename);
        let mut k = w.resource_mut::<ButtonInput<KeyCode>>();
        k.reset_all();
        k.press(KeyCode::KeyC);
        w.run_system_once(crate::petui::type_name).unwrap();
        w.resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::KeyC)
    };
    assert!(press(&mut w, None));
    assert!(!press(&mut w, Some((crate::petui::Named::Pet(1), String::new()))));

    // 垃圾桶:背包、箱子的東西拖過去就不見,點一下拿回最後丟的;再丟別的,前一樣就真的沒了
    w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    let dirt = DIRT as Id;
    let (box_at, bin, side) = ([8, 11, 6], 500.0, 600.0);
    w.resource_mut::<crate::World>().set(box_at[0], box_at[1], box_at[2], CHEST0);
    w.resource_mut::<crate::World>().chest_mut(box_at[0], box_at[1], box_at[2]).unwrap()[2] = Slot::new(dirt, 5);
    for (x, h) in [(400.0, Hit::Slot(Area::Bag, 7)), (450.0, Hit::Slot(Area::Bag, 8)), (bin, Hit::Trash), (side, Hit::Slot(Area::Chest, 2))] {
        w.spawn((ComputedNode { size: Vec2::splat(40.0), ..default() }, UiGlobalTransform::from_translation(Vec2::new(x, 400.0)), h));
    }
    {
        let mut inv = w.resource_mut::<Inv>();
        (inv.creative, inv.open, inv.page, inv.rename) = (false, true, Page::Bag, None);
        inv.bag = Bag::default();
        inv.bag.s[7] = Slot::new(STONE as Id, 9);
    }
    let go = |w: &mut bevy::ecs::world::World, from: f64, to: f64| {
        for (x, b) in [(from, Some(true)), (to, None), (to, Some(false))] {
            w.get_mut::<Window>(win).unwrap().set_physical_cursor_position(Some(bevy::math::DVec2::new(x, 400.0)));
            let mut m = w.resource_mut::<ButtonInput<MouseButton>>();
            match b {
                Some(true) => m.press(MouseButton::Left),
                Some(false) => m.release(MouseButton::Left),
                None => {}
            }
            w.run_system(panel).unwrap();
            w.resource_mut::<ButtonInput<MouseButton>>().clear();
        }
        let inv = w.resource::<Inv>();
        (inv.trash, inv.bag.count(STONE as Id), inv.bag.count(dirt))
    };
    let (rock, soil) = (Slot::new(STONE as Id, 9), Slot::new(dirt, 5));
    assert_eq!(go(&mut w, 400.0, bin as f64), (rock, 0, 0), "丟掉");
    assert_eq!(go(&mut w, 450.0, bin as f64), (rock, 0, 0), "拖空格過去:不算");
    assert_eq!(go(&mut w, bin as f64, bin as f64), (Slot::EMPTY, 9, 0), "拿回來");
    w.resource_mut::<Inv>().bag = Bag::default();
    w.resource_mut::<Inv>().trash = rock;
    w.resource_mut::<Inv>().chest = Some(box_at);
    assert_eq!(go(&mut w, side as f64, bin as f64), (soil, 0, 0), "箱子裡的也可以丟;前一樣沒了");
    assert!(w.resource_mut::<crate::World>().chest_mut(box_at[0], box_at[1], box_at[2]).unwrap()[2].is_empty());
    assert_eq!(go(&mut w, bin as f64, bin as f64), (Slot::EMPTY, 0, 5));
}

/// 打字:輸入法的中文和 emoji、Ctrl+V、Backspace 刪一整個 emoji、字數上限;組到一半的注音看得到但不算打進去
#[test]
fn ecs_typing_takes_ime_emoji_and_paste() {
    use crate::mp::{Net, Typing};
    use crate::ui::Inv;
    use bevy::input::{ButtonState, keyboard::{Key, KeyboardInput}};
    use bevy::prelude::*;
    let (mut w, win) = title_world();
    w.init_resource::<Messages<KeyboardInput>>();
    w.init_resource::<Messages<Ime>>();
    let dir = temp_saves("typing");
    std::fs::create_dir_all(&dir).unwrap();
    let clip = |s: &str| std::fs::write(dir.join("in.txt"), s).unwrap();
    w.resource_mut::<Net>().test = Some(dir.clone());
    w.get_mut::<Window>(win).unwrap().ime_enabled = true;
    let sys = w.register_system(crate::netui::typing);
    let pet = w.register_system(crate::petui::type_name);
    let key = |key_code, logical_key, text: &str, down| KeyboardInput {
        key_code,
        logical_key,
        state: if down { ButtonState::Pressed } else { ButtonState::Released },
        text: (!text.is_empty()).then(|| text.into()),
        repeat: false,
        window: win,
    };
    let ch = |c: &str| key(KeyCode::KeyA, Key::Character(c.into()), c, true);
    let v = || key(KeyCode::KeyV, Key::Character("v".into()), "v", true);
    let ctrl = |down| key(KeyCode::ControlLeft, Key::Control, "", down);
    let back = || key(KeyCode::Backspace, Key::Backspace, "\u{8}", true);
    let commit = |s: &str| Ime::Commit { window: win, value: s.into() };
    let pre = |s: &str| Ime::Preedit { window: win, value: s.into(), cursor: None };
    let run = |w: &mut bevy::ecs::world::World, ime: Vec<Ime>, keys: Vec<KeyboardInput>| {
        w.resource_mut::<Messages<Ime>>().write_batch(ime);
        w.resource_mut::<Messages<KeyboardInput>>().write_batch(keys);
        w.run_system(sys).unwrap();
        w.run_system(pet).unwrap();
        let s = match &w.resource::<Net>().typing {
            Some(Typing::Chat(s) | Typing::Name(s)) => s.clone(),
            None => "(沒在打字)".into(),
        };
        (s, w.resource::<Inv>().pre.clone())
    };
    let is = |s: &str, p: &str| (s.to_string(), p.to_string());
    w.resource_mut::<Net>().typing = Some(Typing::Chat(String::new()));
    assert_eq!(run(&mut w, vec![pre("ㄋㄧ")], vec![]), is("", "ㄋㄧ"), "注音看得到,還沒打進去");
    assert_eq!(run(&mut w, vec![pre(""), commit("你好")], vec![]), is("你好", ""));
    assert_eq!(run(&mut w, vec![commit("😀")], vec![ch("a"), ch("é")]), is("你好😀aé", ""), "emoji 和不是英文的按鍵");
    assert_eq!(run(&mut w, vec![], vec![back(), back(), back()]), is("你好", ""));
    // 一家人的 emoji 是 5 個碼:刪一下整個不見
    assert_eq!(run(&mut w, vec![commit("👨‍👩‍👧")], vec![]).0, "你好👨‍👩‍👧");
    assert_eq!(run(&mut w, vec![], vec![back()]).0, "你好");
    // 貼上:換行變空白;放開 Ctrl 之後 v 就是 v
    clip("嗨🦊\r\n大家");
    assert_eq!(run(&mut w, vec![], vec![ctrl(true), v()]).0, "你好嗨🦊 大家");
    assert_eq!(run(&mut w, vec![], vec![ctrl(false), v()]).0, "你好嗨🦊 大家v");
    // Ctrl 按著時的其他字母不是在打字
    assert_eq!(run(&mut w, vec![], vec![ctrl(true), ch("c"), ctrl(false)]).0, "你好嗨🦊 大家v");
    // 聊天最多 80 個
    clip(&"字".repeat(200));
    assert_eq!(run(&mut w, vec![], vec![ctrl(true), v(), ctrl(false)]).0.chars().count(), 80);
    assert_eq!(run(&mut w, vec![], vec![key(KeyCode::Escape, Key::Escape, "\u{1b}", true)]).0, "(沒在打字)");
    assert!(!w.get::<Window>(win).unwrap().ime_enabled);

    // 名字最多 10 個:放不下的 emoji 整個不放,不會只剩半個
    {
        let mut inv = w.resource_mut::<Inv>();
        inv.open = true;
        inv.page = crate::jobs::Page::Net;
    }
    w.resource_mut::<Net>().typing = Some(Typing::Name("一二三四五六".into()));
    assert_eq!(run(&mut w, vec![commit("👨‍👩‍👧七")], vec![]).0, "一二三四五六");
    w.resource_mut::<Net>().typing = None;

    // 寵物的名字也一樣
    {
        let mut inv = w.resource_mut::<Inv>();
        inv.page = crate::jobs::Page::Pets;
        inv.rename = Some((crate::petui::Named::Pet(1), String::new()));
    }
    clip("小白🐶");
    run(&mut w, vec![commit("阿")], vec![ctrl(true), v(), ctrl(false)]);
    assert_eq!(w.resource::<Inv>().rename, Some((crate::petui::Named::Pet(1), "阿小白🐶".into())));

    // 大地圖的旗子:Esc 不存、Enter 存;關掉大地圖就照打好的存
    crate::marks::add(&mut w.resource_mut::<crate::atlas::Atlas>().marks, 5, 5, 1);
    let mut name = |start: &str, typed: &str, k: Option<Key>, open| {
        let mut inv = w.resource_mut::<Inv>();
        (inv.page, inv.open) = (crate::jobs::Page::Map, true);
        inv.rename = Some((crate::petui::Named::Mark(0), start.into()));
        run(&mut w, vec![commit(typed)], k.into_iter().map(|k| key(KeyCode::F12, k, "", true)).collect());
        w.resource_mut::<Inv>().open = open;
        run(&mut w, vec![], vec![]);
        assert!(w.resource::<Inv>().rename.is_none());
        w.resource::<crate::atlas::Atlas>().marks[0].n.clone()
    };
    assert_eq!(name("", "鐵礦洞", Some(Key::Escape), true), "森林");
    assert_eq!(name("", "", Some(Key::Enter), true), "森林", "什麼都沒打:名字不變");
    assert_eq!(name("鐵", "礦洞", Some(Key::Enter), true), "鐵礦洞");
    assert_eq!(name("", "一二三四五六七八九十一二三四五", None, false), "一二三四五六七八九十一二");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 旗子:名字、顏色、上限,存檔讀回來一樣,壞掉的行不管
#[test]
fn map_marks_names_and_limits() {
    use crate::marks::{COLS, MAX, NAME, add, from_text, rename, to_text};
    let mut l = Vec::new();
    for (x, z, r) in [(-5, 7, 1), (-6, 7, 1), (90, -400, 4)] {
        assert!(add(&mut l, x, z, r));
    }
    let show = |l: &[crate::marks::Mark]| l.iter().map(|m| (m.n.clone(), m.c)).collect::<Vec<_>>();
    assert_eq!(show(&l), [("森林".into(), 0), ("森林 2".into(), 1), ("雪山".into(), 2)]);
    l.remove(1);
    add(&mut l, 1, 1, 1);
    assert_eq!(show(&l)[2], ("森林 2".into(), 1), "刪掉的名字和顏色可以再用");
    rename(&mut l, 0, " 鐵礦 \n洞 ");
    rename(&mut l, 1, "  ");
    rename(&mut l, 9, "沒有這個");
    assert_eq!((l[0].n.as_str(), l[1].n.as_str()), ("鐵礦 洞", "雪山"));
    while add(&mut l, 0, 0, 0) {}
    assert_eq!(l.len(), MAX);
    assert_eq!(from_text(&to_text(&l)), l);
    let odd = from_text(&format!("壞掉\n1 2 99 甲\n1 2 -1 {}\n1 2 0\n1 2 0  \n4 5 0 a b c\n", "字".repeat(40)));
    assert_eq!(odd.iter().map(|m| m.n.chars().count()).collect::<Vec<_>>(), [1, NAME, 5]);
    assert!(odd.iter().all(|m| m.c < COLS.len()));
}

/// 大地圖:點哪裡旗子就插在哪裡、拖著看、滾輪對著滑鼠放大;看過的地方記得住;自己的世界和朋友的分開存
#[test]
fn ecs_atlas_flags_pan_zoom_and_files() {
    use crate::atlas::{self, Atlas, MapHit, MapNode, Pick};
    use crate::petui::Named;
    use crate::ui::Inv;
    use bevy::input::mouse::AccumulatedMouseScroll;
    use bevy::prelude::*;
    let mut w = game_world();
    let win = w.spawn((Window { focused: true, ..default() }, bevy::window::PrimaryWindow)).id();
    w.spawn((someone(8.5, 11.0, 8.5), Transform::default()));
    w.init_resource::<ButtonInput<MouseButton>>();
    w.init_resource::<AccumulatedMouseScroll>();
    w.init_resource::<Assets<Image>>();
    let dir = temp_saves("atlas");
    std::fs::create_dir_all(&dir).unwrap();
    w.insert_resource(crate::Saves { dir: dir.clone(), ..Default::default() });
    let img = {
        let mut q = bevy::ecs::world::CommandQueue::default();
        w.resource_scope(|w, mut images: Mut<Assets<Image>>| atlas::setup(&mut Commands::new(&mut q, w), &mut images, &dir));
        q.apply(&mut w);
        w.resource::<Assets<Image>>().ids().next().unwrap()
    };
    // 地圖 800 × 600 點(400 × 300 像素),正中間在畫面的 (500, 400);人站在 (8.5, 8.5)
    w.spawn((ComputedNode { size: Vec2::new(800.0, 600.0), ..default() }, UiGlobalTransform::from_translation(Vec2::new(500.0, 400.0)), MapNode));
    let sys = w.register_system(atlas::mouse);
    let open = w.register_system(|mut inv: ResMut<Inv>, mut g: crate::Game, me: Single<&crate::Me>, mut c: Local<bevy::window::CursorOptions>| atlas::open(&mut inv, &mut g, &me, &mut c));
    let hit = w.register_system(|h: In<MapHit>, mut inv: ResMut<Inv>, mut g: crate::Game, me: Single<&crate::Me>, mut win: Single<&mut Window>| atlas::press(*h, &mut inv, &mut g, &me, &mut win));
    // 按在一個地方、拖到另一個地方放開
    let drag = |w: &mut bevy::ecs::world::World, from: [f64; 2], to: [f64; 2]| {
        for (p, down) in [(from, Some(true)), (to, None), (to, Some(false))] {
            w.get_mut::<Window>(win).unwrap().set_physical_cursor_position(Some(p.into()));
            let mut m = w.resource_mut::<ButtonInput<MouseButton>>();
            m.clear();
            match down {
                Some(true) => m.press(MouseButton::Left),
                Some(false) => m.release(MouseButton::Left),
                None => {}
            }
            w.run_system(sys).unwrap();
        }
    };
    let marks = |w: &bevy::ecs::world::World| w.resource::<Atlas>().marks.iter().map(|m| [m.x, m.z]).collect::<Vec<_>>();
    drag(&mut w, [500.0, 400.0], [500.0, 400.0]);
    assert!(marks(&w).is_empty(), "大地圖沒開:不管");
    w.run_system(open).unwrap();
    // 剛打開一個像素一格:往右 40 個像素、往上 20 個像素(一個像素 2 點)
    drag(&mut w, [580.0, 360.0], [580.0, 360.0]);
    assert_eq!(marks(&w), [[48, -12]]);
    assert_eq!(w.resource::<Inv>().rename, Some((Named::Mark(0), String::new())), "接著打名字");
    // 選著的時候點空地:只是放開。再點旗面:選起來,不會又插一支
    drag(&mut w, [300.0, 300.0], [300.0, 300.0]);
    assert_eq!((w.resource::<Atlas>().sel, w.resource::<Inv>().rename.is_none(), marks(&w).len()), (None, true, 1));
    drag(&mut w, [588.0, 346.0], [588.0, 346.0]);
    assert_eq!((w.resource::<Atlas>().sel, marks(&w).len()), (Some(Pick::Flag(0)), 1));
    drag(&mut w, [300.0, 300.0], [300.0, 300.0]);
    // 拖 100 點 = 50 格,放開不算點;再點正中間插在拖過去的地方
    drag(&mut w, [500.0, 400.0], [400.0, 400.0]);
    assert_eq!(marks(&w).len(), 1);
    drag(&mut w, [500.0, 400.0], [500.0, 400.0]);
    assert_eq!(marks(&w)[1], [58, 8]);
    w.run_system_with(hit, MapHit::Del).unwrap();
    assert_eq!(marks(&w), [[48, -12]], "刪掉選著的那支");
    // 拖到外面放開、在外面按下:都不會插
    drag(&mut w, [500.0, 400.0], [990.0, 400.0]);
    drag(&mut w, [20.0, 20.0], [20.0, 20.0]);
    assert_eq!(marks(&w).len(), 1);
    // 點祠:選起來,不會插旗子;傳過去要魔力、剛被打不行、不在了會說
    let (torii, gone) = ([-40, 11, 8], [900, 11, 900]);
    w.resource_mut::<crate::Story>().shrines = vec![crate::shrine::Shrine { p: torii, n: "森林之祠".into() }];
    w.run_system(open).unwrap();
    drag(&mut w, [406.0, 402.0], [406.0, 402.0]);
    assert_eq!((w.resource::<Atlas>().sel, marks(&w).len()), (Some(Pick::Shrine(torii)), 1));
    let warp = w.register_system(|p: In<[i32; 3]>, mut inv: ResMut<Inv>, mut g: crate::Game, mut c: Local<bevy::window::CursorOptions>| crate::shrine::go(*p, &mut inv, &mut g, &mut c));
    let mut try_go = |p, calm, mp| {
        w.resource_mut::<crate::mobs::Health>().calm = calm;
        w.resource_mut::<crate::rpg::Rpg>().mp = mp;
        w.run_system_with(warp, p).unwrap();
        (w.resource::<crate::Story>().warp.map(|x| x.0), w.resource::<crate::rpg::Rpg>().mp, w.resource::<Inv>().open)
    };
    assert_eq!(try_go(torii, 2.0, 30.0), (None, 30.0, true), "剛被打");
    assert_eq!(try_go(torii, 9.0, 9.0), (None, 9.0, true), "魔力不夠");
    assert_eq!(try_go(gone, 9.0, 30.0), (None, 30.0, true), "被拆掉了");
    assert_eq!(try_go(torii, 9.0, 30.0), (Some(torii), 20.0, false), "傳了,地圖關掉");
    w.run_system(open).unwrap();
    // 滾輪:滑鼠指著的地方不動
    w.run_system_with(hit, MapHit::Home).unwrap();
    for dy in [-1.0, -1.0, 1.0] {
        w.get_mut::<Window>(win).unwrap().set_physical_cursor_position(Some([700.0, 200.0].into()));
        w.resource_mut::<AccumulatedMouseScroll>().delta.y = dy;
        w.resource_mut::<Inv>().tick_clock(1.0);
        w.run_system(sys).unwrap();
    }
    w.resource_mut::<AccumulatedMouseScroll>().delta.y = 0.0;
    drag(&mut w, [700.0, 200.0], [700.0, 200.0]);
    assert_eq!(marks(&w)[1], [108, -92]);

    // 記下看過的區塊,畫出來:中間有顏色、沒看過的是暗的;存檔讀回來一樣
    let cols: Vec<[u8; 3]> = (0..=255u8).map(|b| [b, b.wrapping_mul(7), 255 - b]).collect();
    let n = w.resource::<crate::World>().chunks.len();
    w.resource_scope(|w, mut a: Mut<Atlas>| {
        for cx in -3..=3 {
            for cz in -3..=3 {
                a.note(w.resource::<crate::World>(), 0, &cols, (cx, cz));
            }
        }
        a.save(&dir);
    });
    crate::save::flush();
    let text = std::fs::read_to_string(dir.join("map.txt")).unwrap();
    assert_eq!(text.lines().count(), n);
    w.run_system(open).unwrap();
    let paint = w.register_system(atlas::draw);
    let shot = |w: &mut bevy::ecs::world::World| {
        w.run_system(paint).unwrap();
        let i = w.resource::<Assets<Image>>().get(img).unwrap();
        assert_eq!((i.width(), i.height()), (400, 300));
        i.data.clone().unwrap()
    };
    let a = shot(&mut w);
    let at = |v: &[u8], x: usize, y: usize| [v[(y * 400 + x) * 4], v[(y * 400 + x) * 4 + 1], v[(y * 400 + x) * 4 + 2]];
    assert!(at(&a, 3, 3)[0] < 50 && at(&a, 209, 141) != at(&a, 3, 3));
    // 進朋友的世界:旗子和看過的地方都是另外的,回來還在
    let mut go = |friend: Option<u32>| {
        let mut a = w.resource_mut::<Atlas>();
        a.save(&dir);
        a.load(&dir, friend);
        w.run_system(open).unwrap();
        (shot(&mut w), marks(&w).len())
    };
    let away = go(Some(7));
    assert!(away.1 == 0 && at(&away.0, 209, 141)[0] < 50);
    let back = go(None);
    assert_eq!(back.1, 2);
    assert_eq!(at(&back.0, 209, 141), at(&a, 209, 141));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 主畫面:遊戲的介面藏起來;按 Enter 變成載入中,附近都好了才進遊戲,介面回來、滑鼠抓住
#[test]
fn ecs_title_waits_until_loaded() {
    use crate::title::{self, Root, Stage};
    use bevy::prelude::*;
    use bevy::window::{CursorGrabMode, CursorOptions};
    let (mut w, win) = title_world();
    let (bar, hand) = (w.spawn((Node::default(), Visibility::Inherited)).id(), w.spawn((Node::default(), Visibility::Hidden)).id());
    let see = |w: &bevy::ecs::world::World, e: Entity| *w.get::<Visibility>(e).unwrap();
    let roots = |w: &mut bevy::ecs::world::World| w.query::<&Root>().iter(w).count();
    let tick = w.register_system(title::tick);
    for _ in 0..3 {
        w.run_system(tick).unwrap();
    }
    assert_eq!((*w.resource::<Stage>(), roots(&mut w)), (Stage::Title, 1));
    assert_eq!((see(&w, bar), see(&w, hand)), (Visibility::Hidden, Visibility::Hidden), "遊戲的介面先藏起來");
    // 按了,但還沒載入好:等
    w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Enter);
    for _ in 0..3 {
        w.run_system(tick).unwrap();
    }
    assert_eq!(*w.resource::<Stage>(), Stage::Loading);
    assert!(!w.resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Enter), "這一下 Enter 不會再打開聊天");
    let pct = |w: &bevy::ecs::world::World| title::progress(w.resource::<crate::World>(), w.resource::<crate::Chunks>(), w.resource::<crate::sites::Sites>(), (0, 0), crate::VIEW);
    assert_eq!(pct(&w), 0.0);
    // 區塊都好了,附近還有東西要蓋:還是等
    for cp in crate::chunks::around(crate::VIEW) {
        w.resource_mut::<crate::World>().chunks.insert(cp, Chunk::empty());
        w.resource_mut::<crate::Chunks>().entities.insert(cp, [None; 3]);
    }
    w.run_system(tick).unwrap();
    assert!(pct(&w) < 1.0);
    assert_eq!(*w.resource::<Stage>(), Stage::Loading);
    // 有一塊等著重畫:也還沒好
    w.resource_mut::<crate::sites::Sites>().idle = true;
    w.resource_mut::<crate::Chunks>().pending.insert((2, 1));
    w.run_system(tick).unwrap();
    assert_eq!(*w.resource::<Stage>(), Stage::Loading);
    w.resource_mut::<crate::Chunks>().pending.clear();
    w.run_system(tick).unwrap();
    assert_eq!((*w.resource::<Stage>(), roots(&mut w)), (Stage::Play, 0));
    assert_eq!((see(&w, bar), see(&w, hand)), (Visibility::Inherited, Visibility::Hidden), "各自回到原本的樣子");
    let c = w.get::<CursorOptions>(win).unwrap();
    assert!(c.grab_mode == CursorGrabMode::Locked && !c.visible);
    assert!(w.resource::<Messages<AppExit>>().is_empty());
}

/// 小地圖:走路時重疊的搬過來、只算新露出來的,跟整張重算一樣;改過的地方半秒內看得到
#[test]
fn minimap_scrolls_like_a_full_redraw() {
    use crate::minimap::Ground;
    let g = terrain::Gen::new(SEED);
    let mut w = World::default();
    for cz in -5..=5 {
        for cx in -5..=5 {
            w.chunks.insert((cx, cz), g.generate((cx, cz)));
        }
    }
    let cols: Vec<[u8; 3]> = (0..=255u8).map(|b| [b, b.wrapping_mul(7), 255 - b]).collect();
    let new = || Ground::new(cols.clone());
    let all = |w: &World, at: (i32, i32, usize)| {
        let mut m = new();
        m.follow(w, 0, at, 0.0);
        m.px
    };
    let mut m = new();
    let (mut x, mut z) = (-32, -32);
    // 走一格、斜著走、傳送、走到沒載入的地方、放大、縮小
    for (dx, dz, n) in [(0, 0, 64), (1, 0, 64), (0, -1, 64), (-3, 2, 64), (70, 1, 64), (0, 60, 64), (0, 0, 128), (1, 1, 128), (0, 0, 64)] {
        (x, z) = (x + dx, z + dz);
        assert!(m.follow(&w, 0, (x, z, n), 0.0));
        assert!(m.px == all(&w, (x, z, n)), "{:?}", (x, z, n));
        assert!(!m.follow(&w, 0, (x, z, n), 0.0), "沒動");
    }
    w.set(x + 10, 63, z + 20, PLANK);
    let want = all(&w, (x, z, 64));
    assert!(m.px != want, "剛放的還沒看到");
    for _ in 0..30 {
        m.follow(&w, 0, (x, z, 64), 0.5 / 30.0);
    }
    assert!(m.px == want);
}

/// 主畫面的按鈕:按下和放開都在同一顆上才算;載入中按鈕收起來了,按那裡沒反應
#[test]
fn ecs_title_buttons_take_a_whole_click() {
    use crate::title::{self, Btn, Stage};
    use bevy::prelude::*;
    let (mut w, win) = title_world();
    let tick = w.register_system(title::tick);
    w.run_system(tick).unwrap();
    // 測試裡沒有排版:大小和位置自己給
    let at = |b: Btn| Vec2::new(640.0, [Btn::Enter, Btn::New, Btn::Quit].iter().position(|x| *x == b).unwrap() as f32 * 64.0 + 400.0);
    let btns: Vec<(Entity, Btn)> = w.query::<(Entity, &Btn)>().iter(&w).map(|(e, b)| (e, *b)).collect();
    assert_eq!(btns.len(), 3, "只有一個世界:沒有「其他世界」");
    for (e, b) in btns {
        w.entity_mut(e).insert((ComputedNode { size: Vec2::new(280.0, 52.0), ..default() }, UiGlobalTransform::from_translation(at(b))));
    }
    // 在一個地方按下、拖到另一個地方放開;回傳現在在哪、有沒有要離開
    let drag = |w: &mut bevy::ecs::world::World, from: Vec2, to: Vec2| {
        for (p, down) in [(from, true), (to, false)] {
            w.get_mut::<Window>(win).unwrap().set_physical_cursor_position(Some(p.as_dvec2()));
            let mut m = w.resource_mut::<ButtonInput<MouseButton>>();
            m.clear();
            if down {
                m.press(MouseButton::Left);
            } else {
                m.release(MouseButton::Left);
            }
            w.run_system(tick).unwrap();
        }
        (*w.resource::<Stage>(), !w.resource::<Messages<AppExit>>().is_empty())
    };
    let (go, quit, sky) = (at(Btn::Enter), at(Btn::Quit), Vec2::new(100.0, 100.0));
    for (a, b) in [(go, quit), (quit, go), (sky, go), (go, sky), (sky, quit), (quit, sky), (sky, sky)] {
        assert_eq!(drag(&mut w, a, b), (Stage::Title, false), "{a} → {b}");
    }
    // 「開新世界」要按兩下;中間按了別的地方就重來。只是記下來,真的換由 savegame::swap_world 做
    let new = at(Btn::New);
    let label = |w: &mut bevy::ecs::world::World| w.query_filtered::<&Text, With<title::NewLabel>>().iter(w).next().unwrap().0.clone();
    assert_eq!(label(&mut w), "開新世界");
    for (p, asked) in [(new, false), (sky, false), (new, false), (new, true)] {
        assert_eq!(drag(&mut w, p, p), (Stage::Title, false));
        assert_eq!(w.resource::<crate::Saves>().new_world, asked, "{p}");
        assert_eq!(label(&mut w).starts_with("再按一次"), p == new && !asked);
    }
    w.resource_mut::<crate::Saves>().new_world = false;
    assert_eq!(drag(&mut w, go, go), (Stage::Loading, false), "進入遊戲");
    assert_eq!(drag(&mut w, quit, quit), (Stage::Loading, false), "載入中");
    drag(&mut w, new, new);
    drag(&mut w, new, new);
    assert!(!w.resource::<crate::Saves>().new_world, "載入中");
    *w.resource_mut::<Stage>() = Stage::Title;
    assert_eq!(drag(&mut w, quit, quit), (Stage::Title, true), "離開遊戲");
}

/// 每個世界自己的地圖:新世界抽一張、記下來、再開還是那張;以前開的(沒有 seed.txt)照舊用原本那張
#[test]
fn every_world_keeps_its_own_map() {
    use crate::savegame::{put_away, seed_of};
    let top = temp_saves("seed");
    let dir = top.join("main");
    // 新世界:兩次抽到的不一樣(一樣的機會是四十億分之一),都是適合的
    let a = seed_of(&dir, None);
    assert_eq!(save::load_text(&dir, "seed.txt").unwrap().trim(), a.to_string());
    assert_eq!((seed_of(&dir, None), seed_of(&dir, Some(5))), (a, a), "再開一次還是同一張");
    let old = put_away(&dir).unwrap().unwrap();
    assert_eq!(old, top.join("main-old-1"));
    assert!(!dir.exists());
    let b = seed_of(&dir, None);
    assert_ne!(a, b);
    for s in [a, b] {
        assert!(s != crate::SEED && crate::sites::good(&terrain::Gen::new(s)), "{s}");
    }
    assert_eq!(seed_of(&old, None), a, "換回去還是原來那張");
    // 背景正開著裡面的檔案:等它關了再改名
    let hold = std::fs::File::open(dir.join("seed.txt")).unwrap();
    let t = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(120));
        drop(hold);
    });
    assert_eq!(put_away(&dir).unwrap().unwrap(), top.join("main-old-2"));
    t.join().unwrap();
    assert!(put_away(&dir).unwrap().is_none(), "本來就沒有");
    // 指定的;以前開的世界
    assert_eq!((seed_of(&dir, Some(77)), seed_of(&dir, None)), (77, 77));
    let was = top.join("was");
    save::save_text(&was, "player.txt", "0").unwrap();
    assert_eq!((seed_of(&was, None), seed_of(&was, Some(9))), (crate::SEED, crate::SEED));
    assert!(!was.join("seed.txt").exists());
    // 編號壞了:用另外那份,順便補好;1.4.0 開的世界只有一份,開一次就補上
    let hurt = top.join("hurt");
    save::save_text(&hurt, "seed.txt", "77\n").unwrap();
    assert_eq!(seed_of(&hurt, None), 77);
    for broken in ["", "\0\0\0", "7x"] {
        for f in ["seed.txt", "seed-copy.txt"] {
            std::fs::write(hurt.join(f), broken).unwrap();
            assert_eq!(seed_of(&hurt, None), 77, "{f} {broken:?}");
            assert_eq!(std::fs::read_to_string(hurt.join(f)).unwrap().trim(), "77");
        }
    }
}

/// 量隨機地圖(平常不跑):每張有沒有黃泉、五座 Boss 場地、村子、水,東西離出生點多遠。
/// VOXEL_MAPS=幾張、VOXEL_MAPS_ARENA=其中幾張連 Boss 場地都真的蓋蓋看、VOXEL_MAPS_GOOD=1 只印適合開新世界的
#[test]
#[ignore]
fn survey_random_maps() {
    use crate::{arena, build, sites, village};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let num = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (maps, deep) = (num("VOXEL_MAPS", 200), num("VOXEL_MAPS_ARENA", 40));
    let next = AtomicUsize::new(0);
    // 每張:(種子, 名字 → 數字)
    let all: Mutex<Vec<(u32, Vec<(&'static str, f32)>)>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    if k >= maps {
                        return;
                    }
                    let seed = if k == 0 { crate::SEED } else { (k as u32).wrapping_mul(0x9e37_79b9) ^ 0x1234_5678 };
                    let mut v: Vec<(&'static str, f32)> = Vec::new();
                    let t = std::time::Instant::now();
                    let g = terrain::Gen::new(seed);
                    v.push(("ms 開始", t.elapsed().as_secs_f32() * 1e3));
                    let t = std::time::Instant::now();
                    let y = g.yomi().map(|y| y.door());
                    v.push(("ms 找黃泉", t.elapsed().as_secs_f32() * 1e3));
                    v.push(("黃泉", y.map_or(f32::NAN, |d| (d[0] as f32).hypot(d[1] as f32))));
                    let plan = sites::arena_targets(&g);
                    for (r, p) in plan.iter().enumerate() {
                        v.push((["場地 草原", "場地 森林", "場地 砂丘", "場地 火山", "場地 雪山"][r], p.map_or(f32::NAN, |p| (p[0] as f32).hypot(p[1] as f32))));
                    }
                    let near = sites::near(seed, &plan, 0.0, 0.0, 1200.0);
                    let first = |k: sites::Kind| near.iter().find(|s| s.kind == k).map_or(f32::NAN, |s| (s.x as f32).hypot(s.z as f32));
                    v.push(("地城", first(sites::Kind::Dungeon)));
                    v.push(("別的村子", first(sites::Kind::Village)));
                    v.push(("地底湖", g.lakes(0, 0, 900).first().map_or(f32::NAN, |l| (l.x as f32).hypot(l.z as f32))));
                    let mut hole = f32::NAN;
                    'far: for ring in 0..40i32 {
                        for b in -ring..=ring {
                            for a in -ring..=ring {
                                if a.abs().max(b.abs()) == ring && g.hole((a, b)).is_some() {
                                    let d = ((a * 16 + 8) as f32).hypot((b * 16 + 8) as f32);
                                    hole = hole.min(d);
                                }
                            }
                        }
                        if hole.is_finite() && (ring * 16) as f32 > hole {
                            break 'far;
                        }
                    }
                    v.push(("洞口", hole));
                    let t = std::time::Instant::now();
                    let ok = sites::good(&terrain::Gen::new(seed));
                    v.push(("ms 適不適合", t.elapsed().as_secs_f32() * 1e3));
                    v.push(("適合開新世界", ok as u8 as f32));
                    let mut near_r = [f32::NAN; 5];
                    for z in (-800..=800).step_by(16) {
                        for x in (-800..=800).step_by(16) {
                            let r = g.region_at_world(x, z) as usize;
                            near_r[r] = near_r[r].min((x as f32).hypot(z as f32));
                        }
                    }
                    for r in 1..5 {
                        v.push((["", "地區 森林", "地區 砂丘", "地區 火山", "地區 雪山"][r], near_r[r]));
                    }
                    let t = std::time::Instant::now();
                    let mut w = area(&g, 0, 0, build::VILLAGE_R + 16);
                    v.push(("ms 生出生點", t.elapsed().as_secs_f32() * 1e3));
                    let wet = |w: &World, x: i32, z: i32| w.get(x, terrain::WATER_LVL, z) == WATER && w.get(x, terrain::WATER_LVL - 1, z) == WATER;
                    let mut pond = f32::NAN;
                    for z in -76..=76 {
                        for x in -76..=76 {
                            if wet(&w, x, z) {
                                pond = pond.min((x as f32).hypot(z as f32));
                            }
                        }
                    }
                    v.push(("釣得到魚的水", pond));
                    let t = std::time::Instant::now();
                    v.push(("村子幾棟", crate::square::build(&mut w, 0, 0, 0, true, GRASS, seed).1.len() as f32));
                    let sp = village::place(&w, Vec::new());
                    v.push(("ms 蓋村子", t.elapsed().as_secs_f32() * 1e3));
                    v.push(("村民幾個", sp.len() as f32));
                    v.push(("漁夫離水", sp.get(village::FISHER).map_or(f32::NAN, |s| {
                        let mut d = f32::NAN;
                        for z in -5..=5 {
                            for x in -5..=5 {
                                if wet(&w, s.x.floor() as i32 + x, s.z.floor() as i32 + z) {
                                    d = d.min((x as f32).hypot(z as f32));
                                }
                            }
                        }
                        d
                    })));
                    let mut top = 63;
                    while !solid(w.get(0, top, 0)) {
                        top -= 1;
                    }
                    v.push(("出生點高度", top as f32));
                    if k < deep {
                        let mut ok = 0;
                        for (r, p) in plan.iter().enumerate() {
                            let Some([x, z]) = *p else { continue };
                            let mut w = area(&g, x, z, arena::REACH);
                            if arena::build_at(&mut w, &g, seed, r, x, z).is_some() {
                                ok += 1;
                            } else {
                                println!("種子 {seed}:{r} 區的 Boss 場地蓋不起來");
                            }
                        }
                        v.push(("場地真的蓋幾座", ok as f32));
                    }
                    all.lock().unwrap().push((seed, v));
                }
            });
        }
    });
    let mut all = all.into_inner().unwrap();
    if std::env::var_os("VOXEL_MAPS_GOOD").is_some() {
        all.retain(|a| a.1.iter().any(|x| x.0 == "適合開新世界" && x.1 > 0.0));
    }
    let names: Vec<&str> = all.iter().max_by_key(|a| a.1.len()).unwrap().1.iter().map(|x| x.0).collect();
    println!("{} 張地圖:名字 | 沒有 | 最小 | 10% | 中間 | 90% | 最大 | 原本那張", all.len());
    for n in names {
        let mut v: Vec<f32> = all.iter().filter_map(|a| a.1.iter().find(|x| x.0 == n).map(|x| x.1)).collect();
        let none = v.iter().filter(|x| x.is_nan()).count();
        v.retain(|x| x.is_finite());
        v.sort_by(f32::total_cmp);
        let at = |q: f32| v.get(((v.len().max(1) - 1) as f32 * q) as usize).copied().unwrap_or(f32::NAN);
        let old = all.iter().find(|a| a.0 == crate::SEED).and_then(|a| a.1.iter().find(|x| x.0 == n)).map_or(f32::NAN, |x| x.1);
        println!("{n} | {none} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {old:.0}", at(0.0), at(0.1), at(0.5), at(0.9), at(1.0));
    }
}

// ---- 拉門(1.4.0)----

/// 從 eye 往 d 的方向看(d 不用是單位向量)
fn aim(w: &World, eye: [f32; 3], d: [f32; 3]) -> Option<physics::RayHit> {
    let l = d.iter().map(|v| v * v).sum::<f32>().sqrt();
    physics::target(w, eye, d.map(|v| v / l), false)
}

/// 平地上(腳在 11)一道沿著 x 的木板牆,中間留 n 格寬、兩格高的洞(從 x = 0 開始)
fn wall_with_hole(n: i32) -> World {
    let mut w = flat_world(1, 10);
    for x in -3..=n + 2 {
        for y in 11..=13 {
            if !((0..n).contains(&x) && y < 13) {
                w.set(x, y, 0, PLANK);
            }
        }
    }
    w
}

#[test]
fn a_door_opens_closes_and_breaks_as_one_piece() {
    use crate::items;
    let mut w = wall_with_hole(1);
    let me = Player::new([0.5, 11.0, 3.5]);
    let eye = [0.5, 12.5, 3.5];
    let look = [0.0, 0.0, -1.0];
    // 對著洞口的地板放:上下兩格一起,門片順著牆
    let o = aim(&w, eye, [0.0, -1.5, -3.0]).unwrap();
    assert_eq!(o.prev, [0, 11, 0]);
    assert!(edit::place(&mut w, &me, &o, DOOR0, look));
    assert_eq!([w.get(0, 11, 0), w.get(0, 12, 0)], [door_id(false, false, false), door_id(false, false, true)]);
    assert!(!edit::place(&mut w, &me, &o, DOOR0, look), "已經有門了");
    // 關著:擋人、擋視線(打在中間薄薄的門片上),光照樣過
    for y in [11, 12] {
        let b = w.get(0, y, 0);
        assert!(solid(b) && pass(b) == 1 && sky_pass(b) && draw(b) == Draw::Model && name(b) == "拉門");
    }
    let o = aim(&w, eye, [0.0, 0.0, -1.0]).unwrap();
    assert_eq!((o.block, o.n), ([0, 12, 0], [0.0, 0.0, 1.0]));
    assert!((o.p[2] - 9.0 / 16.0).abs() < 1e-4, "{:?}", o.p);
    // 畫出來是上下兩半的正反面:貼著牆和地板的邊不用畫
    let mut bare = wall_with_hole(1);
    let hole = quads(&bare, (0, 0)).0;
    assert_eq!(quads(&w, (0, 0)).0, hole + 4);
    // 點上半也是整扇開;開著擋不住人,從中間看得過去,靠牆那一截還點得到
    w.set(0, 11, -2, CHEST0 + 1);
    let c = edit::door_foot(&w, [0, 12, 0]).unwrap();
    assert_eq!(c, [0, 11, 0]);
    assert!(edit::set_door(&mut w, [0, 12, 0], true) && !edit::set_door(&mut w, c, true));
    assert!([11, 12].iter().all(|&y| door_open(w.get(0, y, 0)) && !solid(w.get(0, y, 0))));
    assert_eq!(aim(&w, eye, [0.0, -1.0, -4.5]).unwrap().block, [0, 11, -2], "看得到門後面的箱子");
    assert_eq!(aim(&w, [0.15, 12.5, 3.5], [0.0, 0.0, -1.0]).unwrap().block, [0, 12, 0]);
    w.set(0, 11, -2, AIR);
    let mut p = Player::new([0.5, 11.0, 2.5]);
    p.on_ground = true;
    for _ in 0..100 {
        physics::step(&w, &mut p, 0.02, 0.0, 0.0, -1.0, 4.3, 0.0);
    }
    assert!(p.pos[2] < -1.5, "走得過去:{:?}", p.pos);
    // 有人站在門口的時候不能關;走開一點就可以
    assert!(edit::in_doorway(c, [0.5, 11.0, 0.9], physics::PW, physics::PH));
    assert!(!edit::in_doorway(c, [0.5, 11.0, 1.4], physics::PW, physics::PH));
    assert!(!edit::in_doorway(c, [0.5, 13.0, 0.5], physics::PW, physics::PH), "站在門框上面不算");
    assert!(edit::set_door(&mut w, c, false));
    let mut p = Player::new([0.5, 11.0, 2.5]);
    p.on_ground = true;
    for _ in 0..100 {
        physics::step(&w, &mut p, 0.02, 0.0, 0.0, -1.0, 4.3, 0.0);
    }
    assert!((p.pos[2] - 1.3).abs() < 0.01, "關著走不過去:{:?}", p.pos);
    // 挖掉一半,另一半一起不見,只給一扇門
    assert_eq!(items::drop_of(edit::break_block(&mut w, [0, 12, 0])), DOOR0 as Id);
    assert_eq!([w.get(0, 11, 0), w.get(0, 12, 0)], [AIR, AIR]);
    // 點到洞的上半(旁邊的門框)也落到地上;洞只有一格高、人站在洞裡就放不了
    let side = |y: i32| physics::RayHit { block: [-1, y, 0], prev: [0, y, 0], n: [1.0, 0.0, 0.0], p: [0.0, y as f32 + 0.5, 0.5] };
    assert!(edit::place(&mut bare, &me, &side(12), DOOR0, look));
    assert_eq!(edit::door_foot(&bare, [0, 12, 0]), Some([0, 11, 0]));
    edit::break_block(&mut bare, [0, 11, 0]);
    assert!(!edit::place(&mut bare, &Player::new([0.5, 11.0, 0.5]), &side(11), DOOR0, look), "人站在洞裡");
    bare.set(0, 12, 0, PLANK);
    assert!(!edit::place(&mut bare, &me, &side(11), DOOR0, look), "只有一格高");
    // 每一種樣子都有材質、名字,挖下來都是同一種東西;有做法和圖示
    let tex = crate::textures::make();
    for b in DOOR0..DOOR_END {
        let l = crate::textures::layer(b, 1);
        assert!(l < crate::textures::LAYERS && tex[l * 1024 + 3] == 255);
        assert_eq!(items::drop_of(b), DOOR0 as Id);
    }
    assert!(items::RECIPES.iter().any(|r| r.out.0 == DOOR0 as Id) && items::placeable(DOOR0 as Id));
    assert!(crate::icons::make(&tex).contains_key(&(DOOR0 as Id)));
}

/// 被褥佔兩格:枕頭在你看過去的那頭,放不下就換方向;挖哪一半都整張拿起來,只給一張。以前的一格照舊
#[test]
fn a_bed_is_two_cells_long() {
    use crate::items;
    let far = Player::new([0.5, 11.0, 6.5]);
    let on = |x: i32, z: i32| physics::RayHit { block: [x, 10, z], prev: [x, 11, z], n: [0.0, 1.0, 0.0], p: [x as f32 + 0.5, 11.0, z as f32 + 0.5] };
    for (d, look) in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]].into_iter().enumerate() {
        for whole in [true, false] {
            let mut w = flat_world(1, 10);
            let bare = quads(&w, (0, 0)).0;
            assert!(edit::place(&mut w, &far, &on(5, 5), BED, look));
            let (foot, head) = ([5, 11, 5], [5 + physics::DX[d], 11, 5 + physics::DZ[d]]);
            assert_eq!([w.get(foot[0], 11, foot[2]), w.get(head[0], 11, head[2])], [BED_FOOT0 + d as u8, BED]);
            assert_eq!(bed_dir(BED, &|dx, dz| w.get(head[0] + dx, 11, head[2] + dz)), Some(d as u8));
            // 每一半三個側面,枕頭上下各一片、腳那半各兩片;中間相接的面不畫
            assert_eq!(quads(&w, (0, 0)).0, bare + 12);
            assert_eq!(items::drop_of(edit::break_block(&mut w, if whole { foot } else { head })), BED as Id);
            assert_eq!([w.get(foot[0], 11, foot[2]), w.get(head[0], 11, head[2])], [AIR, AIR]);
        }
    }
    let look = [0.0, 0.0, -1.0];
    let mut w = flat_world(1, 10);
    w.set(5, 11, 4, PLANK);
    assert!(edit::place(&mut w, &far, &on(5, 5), BED, look));
    assert_eq!([w.get(5, 11, 5), w.get(6, 11, 5)], [BED_FOOT0, BED], "前面有東西:往旁邊放");
    // 只剩一格的洞放不下
    let mut w = flat_world(1, 10);
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        w.set(5 + dx, 11, 5 + dz, PLANK);
    }
    assert!(!edit::place(&mut w, &far, &on(5, 5), BED, look));
    assert_eq!(w.get(5, 11, 5), AIR);
    // 以前放的一格被褥:照樣看得到、挖得起來,旁邊別張被褥不會被它連累
    w.set(8, 11, 8, BED);
    w.set(9, 11, 8, BED);
    w.set(10, 11, 8, BED_FOOT0 + 2);
    assert_eq!(items::drop_of(edit::break_block(&mut w, [8, 11, 8])), BED as Id);
    assert_eq!([w.get(9, 11, 8), w.get(10, 11, 8)], [BED, BED_FOOT0 + 2]);
    // 下半跟物品的編號重疊:查到的要是被褥,不是弓
    for b in BED_FOOT0..BED_END {
        assert_eq!((name(b), &*items::of_block(b).name, items::drop_of(b)), ("被褥", "被褥", BED as Id));
        assert!(!solid(b) && draw(b) == Draw::Model && crate::textures::layer(b, 0) == crate::textures::layer(BED, 0));
    }
}

#[test]
fn doors_follow_the_wall_and_double_doors_part() {
    let look = [0.0, 0.0, -1.0];
    let far = Player::new([0.5, 11.0, 6.5]);
    let on = |x: i32, z: i32| physics::RayHit { block: [x, 10, z], prev: [x, 11, z], n: [0.0, 1.0, 0.0], p: [x as f32 + 0.5, 11.0, z as f32 + 0.5] };
    // 兩格寬的洞放兩扇:開著的時候各往自己的牆縮,中間讓開
    let mut w = wall_with_hole(2);
    for x in [0, 1] {
        assert!(edit::place(&mut w, &far, &on(x, 0), DOOR0, look));
        edit::set_door(&mut w, [x, 11, 0], true);
    }
    for y in [11, 12] {
        let (a, b) = (physics::door_at(&w, [0, y, 0]), physics::door_at(&w, [1, y, 0]));
        assert_eq!((a.0[0], a.1[0]), (0.0, DOOR_REST));
        assert_eq!((b.0[0], b.1[0]), (1.0 - DOOR_REST, 1.0));
    }
    // 沿著 z 的牆:門片也沿著 z,不管你從哪裡看;空地上就正對著你
    let mut w = flat_world(1, 10);
    for z in [-1, 1] {
        for y in 11..=12 {
            w.set(0, y, z, PLANK);
        }
    }
    assert!(edit::place(&mut w, &far, &on(0, 0), DOOR0, look));
    assert!(door_along_z(w.get(0, 11, 0)) && door_along_z(w.get(0, 12, 0)));
    assert!(edit::place(&mut w, &far, &on(5, 5), DOOR0, look));
    assert!(!door_along_z(w.get(5, 11, 5)));
    assert!(edit::place(&mut w, &far, &on(-5, 5), DOOR0, [1.0, 0.0, 0.0]));
    assert!(door_along_z(w.get(-5, 11, 5)));
}

#[test]
fn village_buildings_have_doors_furniture_and_full_chests() {
    use crate::{build, farm, items, path};
    for seed in [SEED, crate::SEED, 7] {
        let g = terrain::Gen::new(seed);
        let mut w = area(&g, 0, 0, build::VILLAGE_R + 16);
        let lots = crate::square::build(&mut w, 0, 0, 0, true, GRASS, seed).1;
        assert_eq!(build::lots_from(&build::lots_text(&lots)), lots);
        let mut chests = 0;
        for lot in &lots {
            let doors: Vec<[i32; 3]> = build::builds()[lot.k].cells.iter().filter(|c| is_door(c.3) && !door_upper(c.3)).map(|c| [c.0, c.1, c.2]).collect();
            assert_eq!(doors.len(), match lot.k { build::HOUSE | build::TOWER => 1, build::HALL => 2, _ => 0 });
            for d in doors {
                // 關著進不去,打開就走得到屋裡
                let c = lot.at(d[0], d[1], d[2]);
                assert_eq!(door_id(door_along_z(w.get(c[0], c[1], c[2])), false, false), w.get(c[0], c[1], c[2]), "{lot:?} 的門關著");
                let mid = |c: [i32; 3]| [c[0] as f32 + 0.5, c[1] as f32 + 1.0, c[2] as f32 + 0.5];
                let out = path::cell_of(&w, mid(lot.at(d[0], d[1], d[2] - 3))).unwrap_or_else(|| panic!("種子 {seed}:{lot:?} 門前站不住"));
                let inside = lot.at(d[0], d[1], d[2] + 1);
                assert!(path::stand(&w, inside[0], inside[1], inside[2]));
                assert_ne!(path::find(&w, out, inside, None).unwrap().last(), Some(&inside));
                edit::set_door(&mut w, c, true);
                assert_eq!(path::find(&w, out, inside, None).unwrap().last(), Some(&inside), "種子 {seed}:{lot:?} 走不進去");
                edit::set_door(&mut w, c, false);
            }
            // 箱子:一棟一個,裡面有東西;民家是兩樣吃的、三種種子
            let (x0, x1, z0, z1) = build::plan_rect(lot.k, lot.x, lot.z, lot.r);
            // 整棟都在安全區裡
            assert!((x0.abs().max(x1.abs()) as f32 + 1.0).hypot(z0.abs().max(z1.abs()) as f32 + 1.0) < mobs::SAFE_R, "{lot:?} 有一角在安全區外面");
            for y in lot.y..lot.y + 4 {
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        let Some(s) = w.chest_mut(x, y, z) else { continue };
                        chests += 1;
                        let have: Vec<Id> = s.iter().filter(|q| !q.is_empty()).map(|q| q.id).collect();
                        assert!(have.len() >= 3 && have.iter().all(|&id| items::exists(id)), "{have:?}");
                        if lot.k == build::HOUSE {
                            assert_eq!(have.iter().filter(|&&id| farm::dish_of(id).is_some()).count(), 2);
                            assert_eq!(have.iter().filter(|&&id| farm::seed_crop(id).is_some()).count(), 3);
                        }
                    }
                }
            }
        }
        assert_eq!(chests, 6, "神社、五重塔、四間民家");
    }
    // 玩家用藍圖蓋的:有門,沒有箱子和被褥;轉 90 度門片也跟著轉
    for r in 0..4 {
        let p = build::build_plan(build::HOUSE, 0, 11, 0, r);
        assert_eq!(p.cells.iter().filter(|c| is_door(c.3) && door_along_z(c.3) == (r % 2 == 1)).count(), 2);
        assert!(!p.cells.iter().any(|c| is_chest(c.3) || c.3 == BED));
    }
}

/// 二十五個村子:名字和特色對得上,每件寶物都看得到、不會大到穿過台子,擺設都畫得動
#[test]
fn every_village_has_its_own_look_and_treasure() {
    use crate::sites::{style, style_no, village_name};
    use crate::style::STYLES;
    use crate::{build, decor, square};
    // 每張地圖:前 25 個村子剛好各一種,名字和那一列對得上
    for seed in [SEED, crate::SEED, 7, 99, 240] {
        let nos: std::collections::HashSet<usize> = (0..25).map(|k| style_no(seed, k)).collect();
        assert_eq!(nos.len(), 25);
        for k in 0..60 {
            let (n, g) = (village_name(seed, k), style(seed, k).gem.0);
            let want = [
                ("櫻花", "千年櫻"), ("朝霧", "霧中銅鏡"), ("夕暮", "夕陽石"), ("月見", "滿月石"), ("花見", "大花車"), ("楓葉", "金楓葉"), ("竹音", "大竹笛"), ("雪見", "不融冰晶"), ("螢火", "螢光壺"),
                ("青葉", "大茶壺"), ("石燈", "巨石燈籠"), ("鶴舞", "銅鶴像"), ("風鈴", "大風鈴"), ("白鷺", "白鷺石像"), ("水車", "黃金水車"), ("松風", "千年盆松"), ("藤花", "紫藤神木"), ("梅香", "梅花大瓶"),
                ("桔梗", "桔梗大旗"), ("紅葉", "紅葉屏風"), ("千鳥", "千羽紙鶴"), ("夜雨", "巨大紙傘"), ("星見", "墜星石"), ("麥浪", "黃金麥穗"), ("柿子", "金柿子"),
            ];
            let (_, gem) = want.iter().find(|w| n.starts_with(w.0)).unwrap_or_else(|| panic!("{n}"));
            assert_eq!(*gem, g, "{n}");
        }
    }
    let g = terrain::Gen::new(SEED);
    let plain = area(&g, 0, 0, build::VILLAGE_R + 16);
    for t in 0..25 {
        // 種子 240 + t − 1 的第一個村子是第 t 種
        let (seed, k) = if t == 0 { (240, 0) } else { (239 + t as u32, 1) };
        assert_eq!(style_no(seed, k), t);
        let st = &STYLES[t];
        let mut w = World::default();
        w.chunks = plain.chunks.clone();
        let (sq, homes) = square::build(&mut w, 0, 0, k, true, GRASS, seed);
        // 寶物:夠大、站在台子上、四面留在台子上方
        let mut dots = 0;
        let mut top = 0.0f32;
        for y in 0..40 {
            for z in -20..20 {
                for x in -20..20 {
                    let p = bevy::prelude::Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5) / 12.0;
                    if (st.gem.2)(p).is_some() {
                        dots += 1;
                        top = top.max(p.y);
                    }
                }
            }
        }
        assert!(dots > 700 && top > 1.4, "{}:{dots} 點,高 {top}", st.gem.0);
        let all = decor::pieces(&sq, st, &homes);
        let faces: usize = all.iter().map(|p| p.kit.faces()).sum();
        println!("{t} {} {} 件 {faces} 面,寶物 {dots} 點高 {top:.1}", st.gem.0, all.len());
        assert!(all.iter().all(|p| p.kit.faces() > 0) && faces < 140_000);
        // 指著它、指著台子都算;站太遠、隔著東西不算
        let [x, z] = sq.at(square::DAIS[0], square::DAIS[1] + 4);
        let [bx, bz] = sq.at(square::DAIS[0], square::DAIS[1]);
        let eye = [x as f32 + 0.5, sq.y as f32 + 1.62, z as f32 + 0.5];
        let look = [(bx - x) as f32 / 4.0, 0.0, (bz - z) as f32 / 4.0];
        assert_eq!(square::gem_at(&[sq], eye, look, f32::INFINITY), Some(sq));
        assert_eq!(square::gem_at(&[sq], eye, look, 0.5), None);
        assert_eq!(square::gem_at(&[sq], eye, look.map(|v| -v), f32::INFINITY), None);
        assert!(square::dais(&[sq], [bx, sq.y, bz]) && !square::dais(&[sq], [x, sq.y, z]));
    }
}

/// 四季都開的花葉:挖下來是一般的樹葉,拿不到、放不出來,跟編號重疊的物品分得開
#[test]
fn blossom_leaves_are_just_leaves_to_pick_up() {
    use crate::{items, textures};
    let tex = textures::make();
    let mut seen = std::collections::HashSet::new();
    for b in BLOOM0..BLOOM_END {
        assert!(leafy(b) && solid(b) && draw(b) == Draw::Holey);
        assert_eq!((name(b), &*items::of_block(b).name, items::drop_of(b)), ("樹葉", "樹葉", LEAF as Id));
        assert!(!items::placeable(b as Id));
        let l = textures::layer(b, 0);
        assert!(l < textures::LAYERS);
        let px = &tex[l * 1024..(l + 1) * 1024];
        assert!(px.chunks_exact(4).filter(|p| p[3] > 0).count() > 100);
        seen.insert(px.to_vec());
    }
    assert_eq!(seen.len(), 5, "五種顏色都不一樣");
    // 圖示清單裡同編號的還是原本的物品
    assert!(crate::icons::make(&tex).contains_key(&(BLOOM0 as Id)) == items::exists(BLOOM0 as Id));
}

/// 祭典:每 7 天一次、跟百鬼夜行錯開;那天晚上大家逛到散場才回家,半夜都睡了
#[test]
fn festival_nights_keep_everyone_out_late() {
    use crate::festival::{TO, of, on};
    use crate::folk::home_time;
    use crate::parade::{self, Parade};
    let days: Vec<u32> = (1..40).filter(|&d| of(d)).collect();
    assert_eq!(days, [4, 11, 18, 25, 32, 39]);
    for &d in &days {
        assert!(on(d, 0.8) && !on(d, 0.5) && !on(d, TO + 0.01) && !on(d + 1, 0.8));
        assert!((0..24).all(|h| parade::of(d, h as f32 / 24.0 + 0.001) == Parade::No), "第 {d} 天沒有百鬼夜行");
    }
    for id in 0..40 {
        assert!(home_time(id, 0.85, false, false) && !home_time(id, 0.85, false, true), "平常在家,祭典還在外面");
        assert!(home_time(id, 0.85, true, true), "下雨還是回家");
        assert!(home_time(id, 0.95, false, true));
    }
}

/// 結界的罩子是完整的:每個點都是數字,最上面收成一點
#[test]
fn village_dome_has_no_hole() {
    let m = crate::decor::dome_mesh();
    let p = m.attribute(bevy::prelude::Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
    assert!(p.iter().flatten().all(|v| v.is_finite()));
    let top = p.iter().map(|v| v[1]).fold(0.0, f32::max);
    assert!(p.iter().filter(|v| v[1] == top).all(|v| v[0].hypot(v[2]) < 0.1));
}

/// 村子的版面:大門到廣場到神社一路是平的,走得到每一家門口;鄰近的地形慢慢接上;廣場的紀錄存得回來
#[test]
fn village_square_street_and_gate_connect() {
    use crate::square::{self, DAIS, Square};
    use crate::{build, path};
    for seed in [SEED, crate::SEED, 7, 99] {
        let (w, homes, [sq]) = village_of(seed);
        assert_eq!(square::from_text(&square::to_text(&[sq, Square { k: 3, r: 2, ..sq }])), [sq, Square { k: 3, r: 2, ..sq }]);
        for (x, z) in [(0, 0), (3, -7), (-5, 28), (11, 8)] {
            let [wx, wz] = sq.at(x, z);
            assert_eq!(sq.local(wx, wz), [x, z]);
        }
        let cell = |x: i32, z: i32| {
            let [wx, wz] = sq.at(x, z);
            [wx, sq.y, wz]
        };
        // 玩家的出生點站得住,從那裡走得出大門、走得到每一家門前
        let from = cell(0, 0);
        assert!(path::stand(&w, from[0], from[1], from[2]), "種子 {seed}:廣場中間站不住");
        let gate = cell(0, 31);
        assert_eq!(path::find(&w, from, gate, None).unwrap().last(), Some(&gate), "種子 {seed}:走不到大門");
        for l in homes.iter().filter(|l| build::rooms(l.k).is_some()) {
            let d = build::rooms(l.k).unwrap().door;
            let to = path::cell_of(&w, { let c = l.at(d[0], d[1], d[2] - 1); [c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5] }).unwrap();
            // 一次最多找幾十格:分兩段走
            let near = path::find(&w, from, to, None).unwrap().last().copied().unwrap_or(from);
            let end = path::find(&w, near, to, None).unwrap().last().copied().unwrap_or(near);
            assert_eq!(end, to, "種子 {seed}:從廣場走不到 {l:?} 的門前");
        }
        // 祭壇高出來一格
        let d = cell(DAIS[0], DAIS[1]);
        assert_eq!((w.get(d[0], d[1], d[2]), w.get(d[0], d[1] + 1, d[2])), (PAVING, AIR));
        // 擺設:每件都有東西,面數在一般電腦畫得動的範圍
        let all = crate::decor::pieces(&sq, crate::sites::style(seed, 0), &homes);
        let faces: usize = all.iter().map(|p| p.kit.faces()).sum();
        assert!(all.iter().all(|p| p.kit.faces() > 0) && faces < 110_000, "{} 件 {faces} 面", all.len());
    }
}

/// 村子外圍留著的樹是完整的:整地不會把葉子清掉,只剩樹幹;樹冠也不會擋住大門
#[test]
fn trees_left_around_a_village_keep_their_leaves() {
    use crate::{build, sites, square};
    let mut whole = 0;
    for seed in [SEED, crate::SEED, 7] {
        let g = terrain::Gen::new(seed);
        let far = sites::near(seed, &[None; 5], 0.0, 0.0, 800.0).into_iter().filter(|s| matches!(s.kind, sites::Kind::Village)).map(|s| (s.x, s.z));
        for (k, (x, z)) in std::iter::once((0, 0)).chain(far.take(5)).enumerate() {
            let old = area(&g, x, z, build::VILLAGE_R + 16);
            let mut w = World::default();
            w.chunks = old.chunks.clone();
            let (sq, _) = sites::raise_village(&mut w, &g, x, z, k);
            for i in 0..30 {
                let [a, b] = sq.at(i % 5 - 2, 31 + i / 5 % 2);
                assert_eq!(w.get(a, sq.y + i / 10, b), AIR, "種子 {seed} 第 {k} 個村子:大門外的路被擋住");
            }
            let r = build::VILLAGE_R;
            // 整平的那塊地上是村子自己種的樹
            for (tx, tz) in (z - r..=z + r).flat_map(|b| (x - r..=x + r).map(move |a| (a, b))).filter(|&(a, b)| !square::level(&sq, a, b)) {
                // 樹幹還在的樹(圓樹冠半徑 1,杉木 2)
                let Some(top) = (1..CH).rev().find(|&y| old.get(tx, y, tz) == WOOD && w.get(tx, y, tz) == WOOD) else { continue };
                whole += 1;
                for (dx, dz) in (-2..=2i32).flat_map(|b| (-2..=2i32).map(move |a| (a, b))) {
                    for y in top - 6..(top + 3).min(CH) {
                        let b = old.get(tx + dx, y, tz + dz);
                        let its = b == SUGI || b == LEAF && dx.abs().max(dz.abs()) < 2;
                        assert!(!its || w.get(tx + dx, y, tz + dz) != AIR, "種子 {seed} 第 {k} 個村子:({tx}, {tz}) 的樹少了葉子 ({dx}, {}, {dz})", y - top);
                    }
                }
            }
        }
    }
    assert!(whole > 100, "看了 {whole} 棵");
}

// ---- 村子裡的住戶(folk.rs) ----

/// 種子 seed 的出生點村子和裡面的每一棟
fn village_of(seed: u32) -> (World, Vec<crate::build::Lot>, [crate::square::Square; 1]) {
    let g = terrain::Gen::new(seed);
    let mut w = area(&g, 0, 0, crate::build::VILLAGE_R + 16);
    let (sq, homes) = crate::square::build(&mut w, 0, 0, 0, true, GRASS, seed);
    (w, homes, [sq])
}

#[test]
fn every_house_has_its_own_people() {
    use crate::folk::{Job, who};
    use crate::{build, folkview, people};
    let mut names = std::collections::HashSet::new();
    let mut looks = std::collections::HashSet::new();
    for seed in [SEED, crate::SEED, 7, 99, 1234] {
        let (w, homes, _) = village_of(seed);
        let all: Vec<_> = (0..homes.len() * 2).filter_map(|id| Some((id, who(seed, &homes, id)?))).collect();
        assert_eq!(all.len(), 14, "四間民家各兩個人,神社、五重塔各一個,四個攤主");
        assert_eq!(all.iter().filter(|q| q.1.job == Job::Kid).count(), 4);
        // 小孩有男孩、有女孩
        assert_eq!(all.iter().map(|q| q.1.look).collect::<std::collections::HashSet<_>>().len(), 7);
        assert_eq!(all.iter().map(|q| q.1.n).collect::<std::collections::HashSet<_>>().len(), 14, "同一個村子沒有同名的");
        for (id, q) in &all {
            names.insert(q.n);
            looks.insert((q.look, q.col));
            // 每個人的床和門真的在那裡(攤主睡前面第四棟民家的第三張床)
            let stall = homes[id / 2].k == build::STALL;
            assert_eq!(stall, q.job == Job::Vendor);
            let lot = homes[id / 2 - if stall { 4 } else { 0 }];
            let r = build::rooms(lot.k).unwrap();
            let b = r.beds[if stall { 2 } else { id % 2 }];
            let b = lot.at(b[0], b[1], b[2]);
            assert_eq!(w.get(b[0], b[1], b[2]), BED, "{} 的被褥", q.n);
            let d = lot.at(r.door[0], r.door[1], r.door[2]);
            assert!(is_door(w.get(d[0], d[1], d[2])) && is_door(w.get(d[0], d[1] + 1, d[2])));
        }
        assert_eq!(who(seed, &homes, homes.len() * 2), None);
        assert_eq!(who(seed, &[], 0), None, "以前的世界沒有記房子:沒有住戶");
    }
    assert!(names.len() > 14, "名字有變化:{names:?}");
    // 每種樣子都做得出身體,每一塊都有顏色
    for (look, col) in looks {
        let mut all: Vec<[f32; 8]> = people::BODY.to_vec();
        assert!(!folkview::parts(look).is_empty());
        all.extend_from_slice(folkview::parts(look));
        all.extend_from_slice(&people::EYES);
        for g in 0..6 {
            let m = people::bake(&all, look, col, g as f32).expect("六組都有");
            let c = m.attribute(bevy::prelude::Mesh::ATTRIBUTE_COLOR).unwrap();
            let bevy::mesh::VertexAttributeValues::Float32x4(c) = c else { panic!() };
            assert!(c.iter().flatten().all(|v| v.is_finite() && (0.0..=2.0).contains(v)), "樣子 {look} 第 {g} 組");
        }
    }
}

/// 以前蓋的村子重蓋:原本的世界一個檔都沒動,你的東西一件不少收進箱子,舊房子不見,更深和更遠的地方沒動
#[test]
fn old_villages_are_rebuilt_and_give_your_things_back() {
    use crate::{build, folk, rebuild, savegame, shrine, sites, square, village};
    let top = temp_saves("rebuild");
    let _ = std::fs::remove_dir_all(&top);
    let dir = top.join("main");
    let tg = terrain::Gen::new(crate::SEED);
    // 以前的樣子:中間空的,房子散在外面(這幾棟是真的舊存檔裡的位置)。第二個村子沒有 homes.txt 的記錄
    let far = [384, 0];
    let first = [(3, -24, -20, 2u8), (4, -41, -22, 1), (2, 10, -49, 2), (2, 27, -4, 3), (1, -31, -4, 1)];
    let mut w = World::default();
    for [cx, cz] in [[0, 0], far] {
        for b in -7..=7 {
            for a in -7..=7 {
                let cp = (cx / CW + a, cz / CW + b);
                w.chunks.insert(cp, tg.generate(cp));
            }
        }
    }
    let ground = |x: i32, z: i32| (1..CH).rev().find(|&y| solid(w.get(x, y, z)) && !leafy(w.get(x, y, z)) && !trunk(w.get(x, y, z))).unwrap();
    let lots = |[ox, oz]: [i32; 2]| first.map(|(k, x, z, r)| build::Lot { k, x: ox + x, y: ground(ox + x, oz + z) + 1, z: oz + z, r }).to_vec();
    let (home, other) = (lots([0, 0]), lots(far));
    for l in home.iter().chain(&other) {
        build::raise(&mut w, l, tg.seed);
    }
    // 你的東西:廣場正中間一間玻璃屋、裡面塞滿的箱子,一床被褥、一扇門、熟的小麥、祠;地下很深的箱子;離村子很遠的箱子
    let g = 40;
    let full = |id: Id, g: u32| Box::new([Slot { id, n: if g > 0 { 1 } else { 64 }, g }; items::CHEST_SLOTS]);
    let mut put = |x: i32, y: i32, z: i32, b: u8, s: Option<Box<[Slot; items::CHEST_SLOTS]>>| {
        w.set(x, y, z, b);
        if let (Some(s), Some(c)) = (s, w.chest_mut(x, y, z)) {
            *c = *s;
            w.chest_changed(x, y, z);
        }
    };
    for (x, z) in (0..25).map(|i| (i % 5 - 2, i / 5 - 2)) {
        put(x, g, z, GLASS, None);
    }
    put(0, g + 1, 0, CHEST0, Some(full(items::IRON_INGOT, 0)));
    put(1, g + 1, 0, CHEST0, Some(full(crate::gear::id(2, 0), 7)));
    put(-1, g + 1, 0, BED, None);
    put(-1, g + 1, 1, BED_FOOT0, None);
    put(-2, g + 1, 0, door_id(false, false, false), None);
    put(-2, g + 2, 0, door_id(false, false, true), None);
    put(2, g + 1, 0, crop_id(0, 3), None);
    put(2, g + 1, 2, SHRINE, None);
    put(0, 4, 0, CHEST0, Some(full(items::COAL_ITEM, 0)));
    put(75, g, 75, CHEST0, Some(full(items::STICK, 0)));
    for (cp, c) in w.chunks.iter().filter(|(_, c)| c.dirty) {
        save::save_chunk(&dir, *cp, c).unwrap();
    }
    for (f, t) in [
        ("player.txt", format!("0.5 {} 0.5 0 0 0 5 0.4 0 20", g + 1)),
        ("homes.txt", build::lots_text(&home)),
        ("villages.txt", format!("{} 30 {}\n", far[0], far[1])),
        ("npcs.txt", "0 30 0\n".into()),
        ("drops.txt", save::drops_text(&[(Slot::new(items::BAIT0, 5), [1.5, g as f32 + 1.0, 1.5]), (Slot::new(items::BAIT0, 9), [200.0, 40.0, 0.0])])),
        ("shrines.txt", format!("2 {} 2 草原之祠\n150 40 0 遠遠的祠\n", g + 1)),
        ("pets.txt", format!("9 1 1 0\n0 0.50 {}.00 0.50 80 0 0 1 200.00 40.00 0.00 1.000 0 小 白\n", g + 1)),
        ("quests.txt", {
            let mut q = village::Quests::default();
            q.folk.extend([(3, 4), (crate::style::GEM0, 5)]);
            q.to_text()
        }),
    ] {
        save::save_text(&dir, f, &t).unwrap();
    }
    let files = |d: &std::path::Path| -> std::collections::BTreeMap<String, Vec<u8>> { std::fs::read_dir(d).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect() };
    let was = files(&dir);

    // 寫不進去(這裡用一個同名的檔擋住):世界照舊,下次再試
    std::fs::write(top.join("main-new"), "x").unwrap();
    assert!(rebuild::run(&top).is_some_and(|m| m.contains("沒有重蓋")) && was == files(&dir));
    std::fs::remove_file(top.join("main-new")).unwrap();

    let msg = rebuild::run(&top).expect("有舊村子");
    assert!(msg.contains("2 個村子") && msg.contains("main-old-1"), "{msg}");
    assert!(was == files(&top.join("main-old-1")), "原本的世界一個位元組都不能變");
    assert!(!top.join("main-new").exists());
    assert!(rebuild::run(&top).is_none(), "蓋過就不再蓋");

    let sq = square::from_text(&save::load_text(&dir, "squares.txt").unwrap());
    assert_eq!(sq.iter().map(|s| (s.k, s.x, s.z)).collect::<Vec<_>>(), [(0, 0, 0), (1, far[0], far[1])]);
    let homes = build::lots_from(&save::load_text(&dir, "homes.txt").unwrap());
    assert_eq!(homes.len(), 20, "一個村子十棟");
    assert_eq!(sites::cells_from(&save::load_text(&dir, "villages.txt").unwrap()), [[far[0], sq[1].y, far[1]]]);
    let mut now = World::default();
    for &cp in w.chunks.keys() {
        now.chunks.insert(cp, save::load(&dir, &tg, cp));
    }
    // 跟在一塊沒人動過的地上蓋的一樣(多出來的只有箱子)
    let mut fresh = World::default();
    for &cp in w.chunks.keys() {
        fresh.chunks.insert(cp, tg.generate(cp));
    }
    for s in &sq {
        assert_eq!(sites::raise_village(&mut fresh, &tg, s.x, s.z, s.k).0, *s);
    }
    let mut bag: std::collections::BTreeMap<(Id, u32), u32> = Default::default();
    let (mut chests, mut odd) = (0, 0);
    for (cp, c) in &now.chunks {
        for (i, (&b, &f)) in c.blocks.iter().zip(&fresh.chunks[cp].blocks).enumerate() {
            let (lx, y, lz) = Chunk::cell(i);
            let (x, z) = (cp.0 * CW + lx, cp.1 * CW + lz);
            if b == f {
                continue;
            }
            if (x, y, z) == (0, 4, 0) || (x, y, z) == (75, g, 75) {
                assert!(c.chests[&(i as u16)].iter().all(|s| s.n == 64), "沒動到的箱子");
                continue;
            }
            if is_chest(b) {
                chests += 1;
                for s in c.chests[&(i as u16)].iter().filter(|s| !s.is_empty()) {
                    *bag.entry((s.id, s.g)).or_default() += s.n as u32;
                }
            } else {
                odd += 1;
            }
        }
    }
    assert!(chests >= 3, "{chests}");
    assert_eq!(odd, 0, "除了箱子都跟新蓋的一樣");
    let has = |id: Id, g: u32| bag.get(&(id, g)).copied().unwrap_or(0);
    let iron: u32 = 30 * 64;
    assert!((iron..iron + 12).contains(&has(items::IRON_INGOT, 0)), "滿箱的鐵錠(多的是舊村子箱子裡的)");
    assert_eq!(has(crate::gear::id(2, 0), 7), 30, "裝備的屬性要留著");
    assert_eq!(has(items::BAIT0, 0) % 3, 5 % 3, "地上的魚餌也收進來");
    for (id, n) in [(items::drop_of(GLASS), 25), (BED as Id, 1), (items::drop_of(SHRINE), 1), (items::drop_of(door_id(false, false, false)), 1), (crate::farm::CROP_ITEM0, 1)] {
        assert!(has(id, 0) >= n, "{}:{} < {n}", items::info(id).name, has(id, 0));
    }
    assert!(has(items::drop_of(ROOF), 0) > 0, "沒有記錄的村子分不出是誰蓋的,方塊也還");

    let p = save::load_player(&dir).unwrap();
    assert!(p[1] == sq[0].y as f32 && !solid(now.get(p[0].floor() as i32, p[1] as i32, p[2].floor() as i32)), "{p:?}");
    assert_eq!(p[6], 5.0);
    assert_eq!(save::load_drops(&dir).len(), 1, "遠遠的那個還在地上");
    assert_eq!(shrine::from_text(&save::load_text(&dir, "shrines.txt").unwrap()).len(), 1);
    let pet = save::load_text(&dir, "pets.txt").unwrap();
    assert!(pet.lines().nth(1).unwrap().ends_with("80 0 0 1 200.00 40.00 0.00 1.000 0 小 白"), "{pet}");
    let q = village::Quests::from_text(&save::load_text(&dir, "quests.txt").unwrap());
    assert_eq!(q.folk.into_iter().collect::<Vec<_>>(), [(crate::style::GEM0, 5)]);
    assert!((0..homes.len() * 2).filter(|&i| folk::who(tg.seed, &homes, i).is_some()).count() >= 20, "兩個村子都有人住");
    savegame::make_world(&dir, &tg, false);
    assert_eq!(village::spots_from(&save::load_text(&dir, "npcs.txt").unwrap()).len(), village::NPCS.len());

    // 剛好在換名字的中間當掉:下次接著換
    std::fs::rename(&dir, top.join("main-new")).unwrap();
    assert!(rebuild::run(&top).is_some() && dir.join("squares.txt").exists() && rebuild::run(&top).is_none());
    // 還沒開過的世界不動
    let new = top.join("new");
    save::save_text(&new.join("main"), "seed.txt", "7").unwrap();
    assert!(rebuild::run(&new).is_none());
    std::fs::remove_dir_all(&top).unwrap();
}

/// 在真的村子裡過一天:白天出門、傍晚走回家、晚上睡在自己的床上、門都關好
#[test]
fn villagers_go_out_by_day_and_sleep_at_home() {
    use crate::folk::{Folks, Town};
    use crate::{build, folk};
    for seed in [SEED, crate::SEED, 7, 99] {
        let (mut w, homes, sq) = village_of(seed);
        let mut f = Folks::default();
        let dry = |_: i32, _: i32| false;
        // 有人在村子裡(飛在天上,不會讓他們停下來)
        let people = [[0.5, 60.0, 0.5]];
        let (dt, mut tod) = (0.1f32, 0.2f32);
        let mut doors = Vec::new();
        let (mut far, mut out) = (vec![0.0f32; homes.len() * 2], vec![0; homes.len() * 2]);
        let mut last: Vec<[f32; 3]> = Vec::new();
        let mut steps = 0;
        while tod < 0.97 {
            let t = Town { seed, homes: &homes, squares: &sq, tod, fest: false, wet: &dry, people: &people, eyes: &[], block: &[], talk: &[], work: None };
            f.tick(&mut w, &t, dt, &mut doors);
            for (i, d) in f.list.iter().enumerate() {
                let lot = homes[d.id / 2];
                // 一步一步走,不會瞬間移動、不會卡進牆裡
                if let Some(o) = last.get(i) {
                    assert!((o[0] - d.p[0]).hypot(o[2] - d.p[2]) < 0.45, "種子 {seed}:住戶 {} 從 {o:?} 跳到 {:?}(一天的 {tod})", d.id, d.p);
                    assert!((o[1] - d.p[1]).abs() < 1.7, "種子 {seed}:住戶 {} 從 {o:?} 到 {:?}", d.id, d.p);
                }
                let c = d.p.map(|v| v.floor() as i32);
                assert!(!crate::square::on_dais(&sq, [c[0], (d.p[1] + 0.1).floor() as i32, c[2]]), "種子 {seed}:住戶 {} 踩到寶物的台子上", d.id);
                if !d.sit {
                    let head = w.get(c[0], (d.p[1] + 1.05).floor() as i32, c[2]);
                    assert!(!solid(head) || is_door(head), "種子 {seed}:住戶 {} 在 {:?} 的 {} 裡面", d.id, d.p, name(head));
                }
                far[d.id] = far[d.id].max((d.p[0] - lot.x as f32).hypot(d.p[2] - lot.z as f32));
                out[d.id] += (steps % 100 == 0 && (0.4..0.7).contains(&tod) && !d.sit) as i32;
            }
            last = f.list.iter().map(|d| d.p).collect();
            tod += dt / 1440.0;
            steps += 1;
        }
        assert_eq!(f.list.len(), 14);
        for d in &f.list {
            let stall = homes[d.id / 2].k == build::STALL;
            let lot = homes[d.id / 2 - if stall { 4 } else { 0 }];
            let q = folk::who(seed, &homes, d.id).unwrap();
            let b = build::rooms(lot.k).unwrap().beds[if stall { 2 } else { d.id % 2 }];
            let b = lot.at(b[0], b[1], b[2]);
            assert!(d.sit, "種子 {seed}:晚上 {} 還沒睡,在 {:?}(家在 {lot:?})", q.n, d.p);
            assert_eq!([d.p[0].floor() as i32, d.p[2].floor() as i32], [b[0], b[2]], "{} 睡在自己的床上", q.n);
            assert!((stall || far[d.id] > 8.0) && out[d.id] > 30, "種子 {seed}:{} 白天幾乎沒出門(最遠 {},在外面 {} 次)", q.n, far[d.id], out[d.id]);
        }
        assert!(doors.len() >= 22, "六扇門早晚各開一次、關一次(同一家的會一起過):{}", doors.len());
        // 門都關好了
        for lot in &homes {
            for c in build::builds()[lot.k].cells.iter().filter(|c| is_door(c.3)) {
                let p = lot.at(c.0, c.1, c.2);
                assert!(!door_open(w.get(p[0], p[1], p[2])), "種子 {seed}:{lot:?} 的門沒關");
            }
        }
    }
}

/// 下雨就回家坐著;門裡面的人看得到、門會關;房子的門被封起來就待在外面,不會穿牆
#[test]
fn villagers_go_home_in_the_rain_and_respect_walls() {
    use crate::folk::{Folks, Town};
    use crate::{build, folk};
    let seed = SEED;
    let (mut w, homes, sq) = village_of(seed);
    let mut f = Folks::default();
    let people = [[0.5, 60.0, 0.5]];
    let run = |f: &mut Folks, w: &mut World, rain: bool, tod: f32, secs: f32, talk: &[usize], people: &[[f32; 3]]| {
        let wet = move |_: i32, _: i32| rain;
        for _ in 0..(secs * 10.0) as i32 {
            f.tick(w, &Town { seed, homes: &homes, squares: &sq, tod, fest: false, wet: &wet, people, eyes: &[], block: &[], talk, work: None }, 0.1, &mut Vec::new());
        }
    };
    run(&mut f, &mut w, false, 0.45, 120.0, &[], &people);
    assert!(f.list.iter().filter(|d| !d.sit).count() >= 5, "晴天中午多半在外面");
    // 正在說話的不會走開(想走也等你)
    let id = f.list.iter().find(|d| !d.sit).unwrap().id;
    let p0 = f.get(id).unwrap().p;
    run(&mut f, &mut w, false, 0.45, 60.0, &[id], &people);
    assert_eq!(f.get(id).unwrap().p, p0);
    // 有人站在旁邊:停下來看著他,但不會停一輩子
    let by = [[p0[0] + 1.5, p0[1], p0[2]]];
    run(&mut f, &mut w, false, 0.45, 4.0, &[], &by);
    let d = f.get(id).unwrap();
    assert!(d.p == p0 && (d.a - std::f32::consts::FRAC_PI_2).abs() < 0.1, "面向 +x:{d:?}");
    // 下雨:都回家坐著
    run(&mut f, &mut w, true, 0.45, 150.0, &[], &people);
    assert!(f.list.iter().all(|d| d.sit), "{:?}", f.list);
    assert_eq!(folk::mood(true, 0.45), folk::Mood::Rain);
    // 趁大家在家把一間民家的門換成牆:裡面的人出不來,也不會穿牆出來;其他人照樣出門
    let h = homes.iter().position(|l| l.k == build::HOUSE).unwrap();
    let c = homes[h].at(5, 1, 1);
    for k in 0..2 {
        w.set(c[0], c[1] + k, c[2], PLASTER);
    }
    run(&mut f, &mut w, false, 0.45, 120.0, &[], &people);
    let (x0, x1, z0, z1) = build::plan_rect(homes[h].k, homes[h].x, homes[h].z, homes[h].r);
    for d in &f.list {
        let inside = d.p[0] > x0 as f32 && d.p[0] < (x1 + 1) as f32 && d.p[2] > z0 as f32 && d.p[2] < (z1 + 1) as f32;
        assert_eq!(inside, d.id / 2 == h || d.id / 2 == h + 4, "{d:?}");
    }
    // 白天攤主站在攤位後面、面向大街:可以買賣;門被封住的那個出不來就沒開
    for (i, l) in homes.iter().enumerate().filter(|(_, l)| l.k == build::STALL) {
        let id = i * 2;
        assert_eq!(folk::stall_at(&homes, l.at(0, 0, 0)), Some(id));
        assert_eq!(folk::minding(&f, &homes, id), i != h + 4, "{:?}", f.get(id));
        if i != h + 4 {
            let (d, c) = (f.get(id).unwrap(), l.at(1, 0, 0));
            let look = [d.p[0] + d.a.sin(), d.p[2] + d.a.cos()];
            assert!((look[0] - c[0] as f32 - 0.5).hypot(look[1] - c[2] as f32 - 0.5) < 0.6, "面向檯子:{d:?}");
        }
    }
    assert_eq!(folk::stall_at(&homes, [0, 0, 0]), None);
    // 走遠了收起來,走回來又在
    run(&mut f, &mut w, false, 0.45, 1.0, &[], &[[300.0, 20.0, 0.0]]);
    assert!(f.list.is_empty());
    run(&mut f, &mut w, false, 0.9, 1.0, &[], &people);
    assert_eq!(f.list.len(), 14);
    assert!(f.list.iter().all(|d| d.sit), "晚上走進村子:都已經睡在家裡");
}

/// 每天的事:第一次見面一定有見面禮;之後送東西、拜託你、只聊天輪著來;一天一次;跟任務一起存
#[test]
fn villagers_give_and_ask_once_a_day() {
    use crate::folk::{Deal, Job, Mood, deal, mark, talk, today, who};
    use crate::items;
    use crate::village::Quests;
    let (_, homes, _) = village_of(SEED);
    let found: Vec<usize> = (0..12).collect();
    let none = |_: Id| 0u32;
    let lots = |_: Id| 99u32;
    let (mut gifts, mut wants, mut chats) = (0, 0, 0);
    for id in 0..homes.len() * 2 {
        // 攤主只做買賣,沒有每天的事
        let Some(q) = who(SEED, &homes, id).filter(|q| q.job != Job::Vendor) else { continue };
        for f in [&found[..], &[]] {
            assert!(matches!(deal(q.job, id, SEED, 3, true, f), Deal::Gift(..)), "見面禮");
        }
        for day in 1..200 {
            match deal(q.job, id, SEED, day, false, &found) {
                Deal::Chat => chats += 1,
                Deal::Gift(it, n, why) => {
                    gifts += 1;
                    assert!(items::exists(it) && n > 0 && n <= items::max_stack(it) && !why.is_empty());
                    // 送的東西不值錢:不會有人天天來領錢
                    assert!(crate::market::sell_price(it, 0, 0) * n as u32 <= 60, "{} ×{n}", items::name(it));
                    // 召喚用的卷軸只有第一次見面給
                    assert_ne!(it, items::SCROLL);
                }
                Deal::Want { id: it, n, coins, extra, why } => {
                    wants += 1;
                    assert!(items::exists(it) && items::exists(extra.0) && extra.1 > 0 && !why.is_empty());
                    assert!((1..=20).contains(&n) && (20..=300).contains(&coins), "{} ×{n} 給 {coins}", items::name(it));
                    // 比拿去市集賣划算
                    assert!(coins > crate::market::sell_price(it, 0, 0) * n, "{} ×{n} 只給 {coins}", items::name(it));
                }
            }
        }
    }
    let all = (gifts + wants + chats) as f32;
    assert!((0.18..0.32).contains(&(gifts as f32 / all)) && (0.4..0.6).contains(&(wants as f32 / all)), "{gifts} {wants} {chats}");
    // 沒發現過作物的時候,婆婆不會要你沒看過的菜
    assert!((1..400).all(|day| !matches!(deal(Job::Granny, 0, 5, day, false, &[]), Deal::Want { id, .. } if crate::farm::produce_crop(id).is_some())));

    // 說話和記錄:收過、幫過之後當天就沒事了,隔天又有
    let id = (0..homes.len() * 2).find(|&i| who(SEED, &homes, i).is_some_and(|q| q.job == Job::Carpenter)).unwrap();
    let q = who(SEED, &homes, id).unwrap();
    let mut mem = Quests::default();
    let say = |mem: &Quests, day: u32, talks: u32, mood: Mood, cre: bool, count: &dyn Fn(Id) -> u32| talk(mem, &q, id, SEED, day, talks, mood, cre, false, &found, count);
    let (hi, cards) = say(&mem, 1, 0, Mood::Out, false, &none);
    assert!(hi.starts_with(&format!("初次見面,我是{}。", q.n)), "{hi}");
    assert!(cards.len() == 1 && cards[0].act == 'g');
    assert_eq!(mark(&mem, &q, id, SEED, 1, &found, &none), '!');
    assert!(say(&mem, 1, 0, Mood::Out, true, &none).1.is_empty(), "創造模式只聊天");
    mem.folk.insert(id as u32, 1);
    assert!(say(&mem, 1, 0, Mood::Out, false, &none).1.is_empty() && today(&mem, &q, id, SEED, 1, &found).is_none());
    assert_eq!(mark(&mem, &q, id, SEED, 1, &found, &lots), ' ');
    // 找一天他要東西:不夠是「還差」,夠了可以交
    let day = (2..60).find(|&d| matches!(today(&mem, &q, id, SEED, d, &found), Some(Deal::Want { .. }))).unwrap();
    let card = say(&mem, day, 0, Mood::Out, false, &none).1.remove(0);
    assert!(card.act == ' ' && card.verb.starts_with("還差"));
    assert_eq!(mark(&mem, &q, id, SEED, day, &found, &none), '!');
    assert_eq!(mark(&mem, &q, id, SEED, day, &found, &lots), '✓');
    assert_eq!(say(&mem, day, 0, Mood::Out, false, &lots).1[0].act, 'i');
    // 每次說話換一句;晚上、下雨說的不一樣
    let l: std::collections::HashSet<String> = (0..6).map(|k| say(&mem, day, k, Mood::Out, true, &none).0).collect();
    assert_eq!(l.len(), 6);
    assert_ne!(say(&mem, day, 0, Mood::Asleep, true, &none).0, say(&mem, day, 0, Mood::Rain, true, &none).0);
    // 跟任務一起存;以前的存檔沒有這幾行
    mem.folk.insert(3, 12);
    let back = Quests::from_text(&mem.to_text());
    assert_eq!(back.folk, mem.folk);
    assert!(Quests::from_text("ch 2\n").folk.is_empty());
}

/// 第一次到朋友的世界:主線照自己的;村民每天的任務和住戶從頭開始(編號一樣的住戶是另一個人,要收得到見面禮)
#[test]
fn a_first_visit_meets_everyone_anew() {
    use crate::folk::{Deal, today, who};
    use crate::village::{Quest, Quests};
    let (_, homes, _) = village_of(SEED);
    let q = who(SEED, &homes, 0).unwrap();
    let mut mem = Quests { ch: 2, rod: 1, gift: true, ..Default::default() };
    mem.accept("m2").unwrap();
    mem.list.push(Quest { id: "d3_tame_-1_1".into(), step: 0, n: 0 });
    mem.day[1] = Some(9);
    mem.folk.insert(0, 9);
    assert_eq!(today(&mem, &q, 0, SEED, 9, &[]), None, "自己的世界:今天幫過了");
    mem.abroad();
    assert!(matches!(today(&mem, &q, 0, SEED, 9, &[]), Some(Deal::Gift(..))), "朋友的世界:第一次見面");
    assert_eq!(mem.list.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(), ["m2"]);
    assert_eq!((mem.ch, mem.rod, mem.gift, mem.day), (2, 1, true, Default::default()));
}

/// 客人那邊:照房主傳來的位置滑過去,沒傳來的收起來;走路時腳會擺
#[test]
fn guests_see_the_hosts_villagers() {
    use crate::folk::Folks;
    let mut f = Folks::default();
    f.follow(&[(4, [1.0, 11.0, 2.0], 0.5, false), (7, [5.0, 11.0, 5.0], 0.0, true)]);
    assert!(f.list.len() == 2 && f.get(7).unwrap().sit && f.get(4).unwrap().p == [1.0, 11.0, 2.0]);
    f.follow(&[(4, [3.0, 11.5, 2.0], 1.5, false)]);
    assert!(f.get(7).is_none());
    for _ in 0..60 {
        f.glide(0.2, 1.0 / 60.0);
        if f.get(4).unwrap().p[0] < 2.5 {
            assert!(f.get(4).unwrap().amp > 0.0);
        }
    }
    let d = f.get(4).unwrap();
    assert!((d.p[0] - 3.0).abs() < 0.01 && (d.p[1] - 11.5).abs() < 0.01 && (d.a - 1.5).abs() < 0.01 && d.amp < 0.2 && d.ws > 5.0);
    // 差很遠(剛載入、被移回家):直接過去
    f.follow(&[(4, [30.0, 12.0, 2.0], 0.0, true)]);
    f.glide(0.2, 1.0 / 60.0);
    assert_eq!(f.get(4).unwrap().p, [30.0, 12.0, 2.0]);
}

/// 整份遊戲狀態(`Game` 用得到的都在):測按鈕、收成這種一次動很多東西的
pub(crate) fn game_world() -> bevy::ecs::world::World {
    let mut w = ecs_world();
    w.init_resource::<crate::Saves>();
    w.init_resource::<crate::drops::Drops>();
    w.init_resource::<crate::Mining>();
    w.insert_resource(crate::mobs::Mobs::new(1));
    w.init_resource::<crate::gear::Worn>();
    w.init_resource::<crate::Wallet>();
    w.init_resource::<crate::band::Band>();
    w.init_resource::<crate::Story>();
    w.insert_resource(crate::prog::Prog::new());
    w.init_resource::<crate::village::Quests>();
    w.init_resource::<crate::Tut>();
    w.init_resource::<crate::sfx::Sfx>();
    w.init_resource::<crate::view::View>();
    w.init_resource::<crate::folk::Folks>();
    w.init_resource::<bevy::prelude::Messages<bevy::app::AppExit>>();
    w
}

/// 按視窗右上角的 X:要結束的通知在那一幀的最後才發,存檔要排在它後面,不然最後幾秒都不見
#[test]
fn closing_the_window_saves_first() {
    use bevy::prelude::*;
    use bevy::window::{PrimaryWindow, WindowCloseRequested, WindowPlugin};
    // 跟遊戲一樣的順序:Bevy 關視窗的系統,加上我們的存檔
    let mut app = App::new();
    app.add_plugins((WindowPlugin::default(), crate::savegame::plugin));
    let mut last = app.world_mut().resource_mut::<Schedules>().remove(Last).unwrap();
    let dir = temp_saves("close");
    std::fs::create_dir_all(dir.join("main")).unwrap();
    let mut w = game_world();
    w.resource_mut::<crate::Saves>().dir = dir.join("main");
    w.spawn(crate::Me { ready: true, ..someone(40.5, 11.0, 8.5) });
    let window = w.spawn((Window::default(), PrimaryWindow)).id();
    w.init_resource::<Messages<WindowCloseRequested>>();
    w.write_message(WindowCloseRequested { window });
    // 說了要結束的那一幀跑完,遊戲就沒了
    for _ in 0..5 {
        if w.resource::<Messages<AppExit>>().is_empty() {
            last.run(&mut w);
        }
    }
    assert!(!w.resource::<Messages<AppExit>>().is_empty());
    let saved = std::fs::read_to_string(dir.join("main").join("player.txt")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(saved.starts_with("40.5 "), "關掉時沒有存:{saved:?}");
}

/// 位置的數字壞掉:當成沒存過,從出生點開始
#[test]
fn broken_position_starts_at_the_spawn() {
    let dir = temp_saves("where");
    for (x, ok) in [("4.5", true), ("NaN", false), ("inf", false), ("1e30", false)] {
        save::save_text(&dir, "player.txt", &format!("{x} 30 7.4 -6.3 -1.5 2 1 0.4 0 22")).unwrap();
        assert_eq!(save::load_player(&dir).is_some(), ok, "{x}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 地上的東西:平常走過去就撿;創造模式和被擊倒的時候,背包都不能動
#[test]
fn creative_and_fallen_players_pick_nothing_up() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    for (creative, dead, want) in [(true, false, 0), (false, true, 0), (false, false, 5)] {
        let mut w = game_world();
        w.insert_resource(crate::ui::Inv::new(Bag::default(), 0));
        w.resource_mut::<crate::ui::Inv>().creative = creative;
        w.resource_mut::<crate::mobs::Health>().dead = dead;
        w.spawn(crate::Me { ready: true, ..someone(4.5, 11.0, 4.5) });
        w.run_system_once(|mut g: crate::Game| {
            g.drops.spawn(Slot::new(PLANK as Id, 5), [4.5, 11.2, 4.5], [0.0; 3], 0.0);
        })
        .unwrap();
        for _ in 0..20 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(50));
            w.run_system_once(crate::act::tick_drops).unwrap();
        }
        assert_eq!(w.resource::<crate::ui::Inv>().bag.count(PLANK as Id), want, "創造 {creative} 倒下 {dead}");
    }
}

/// 手把的「關掉」只有按鍵、沒有字:一樣要能取消改名,名字不變、面板留著
#[test]
fn escape_without_text_cancels_renaming() {
    use crate::petui::{Named, type_name};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    let mut w = game_world();
    w.init_resource::<Messages<bevy::input::keyboard::KeyboardInput>>();
    w.init_resource::<Messages<Ime>>();
    w.init_resource::<ButtonInput<KeyCode>>();
    w.spawn((Window::default(), bevy::window::PrimaryWindow));
    let mut inv = w.resource_mut::<crate::ui::Inv>();
    (inv.open, inv.page) = (true, crate::jobs::Page::Pets);
    inv.rename = Some((Named::Pet(1), "打到一半".into()));
    w.run_system_once(type_name).unwrap();
    assert!(w.resource::<crate::ui::Inv>().rename.is_some());
    w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
    w.run_system_once(type_name).unwrap();
    let inv = w.resource::<crate::ui::Inv>();
    assert!(inv.rename.is_none() && inv.open && !w.resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Escape));
}

/// 背包、箱子、身上的裝備之間亂搬幾萬次:每一種東西的總數都不能變
#[test]
fn shuffling_things_around_never_makes_or_loses_any() {
    use crate::items::{BAG, CHEST_SLOTS, chest_drag, chest_home, chest_put_all, chest_stash, chest_take_all, chest_tap, tidy};
    let mut r = 0x9e37_79b9u64;
    let mut n = move |k: usize| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        (r % k as u64) as usize
    };
    let gear = crate::gear::all();
    let pool: Vec<Id> = crate::items::all().into_iter().filter(|&i| crate::gear::of(i).is_none()).step_by(9).take(8).chain(gear.iter().copied().step_by(5)).collect();
    for _ in 0..60 {
        let (mut bag, mut chest, mut worn) = (Bag::default(), [Slot::EMPTY; CHEST_SLOTS], crate::gear::Worn::default());
        for s in bag.s.iter_mut().chain(&mut chest) {
            if n(3) == 0 {
                continue;
            }
            let id = pool[n(pool.len())];
            *s = Slot { id, n: 1 + n(crate::items::max_stack(id) as usize) as u16, g: if crate::gear::of(id).is_some() { n(1 << 26) as u32 } else { 0 } };
        }
        let sum = |bag: &Bag, chest: &[Slot], worn: &crate::gear::Worn| {
            let mut m = std::collections::BTreeMap::new();
            for s in bag.s.iter().chain(chest).chain(&worn.s).filter(|s| !s.is_empty()) {
                assert!(s.n <= crate::items::max_stack(s.id));
                *m.entry((s.id, s.g)).or_insert(0u32) += s.n as u32;
            }
            m
        };
        let first = sum(&bag, &chest, &worn);
        let mut home = None;
        for _ in 0..600 {
            let (i, j, c, d) = (n(BAG), n(BAG), n(CHEST_SLOTS), n(CHEST_SLOTS));
            let what = n(15);
            match what {
                0 => bag.drag(i, j),
                1 => drop(bag.split(i, (n(2) == 0).then_some(j))),
                2 => drop(chest_tap(&mut bag, &mut chest, Area::Bag, i)),
                3 => drop(chest_tap(&mut bag, &mut chest, Area::Chest, c)),
                4 => chest_drag(&mut bag, &mut chest, Area::Bag, i, Area::Chest, c),
                5 => chest_drag(&mut bag, &mut chest, Area::Chest, c, Area::Bag, i),
                6 => chest_drag(&mut bag, &mut chest, Area::Chest, c, Area::Chest, d),
                7 if n(9) == 0 => {
                    home = Some(chest_home(&bag, home));
                    chest_put_all(&mut bag, &mut chest);
                }
                8 if n(9) == 0 => drop(chest_take_all(&mut bag, &mut chest, home.as_ref())),
                9 => drop(chest_stash(&mut bag, &mut chest)),
                10 => tidy(&mut chest),
                11 => tidy(&mut bag.s[6..]),
                12 => drop(worn.equip(&mut bag, i, None, Some(n(4)))),
                13 => drop(worn.hold_left(&mut bag, i)),
                14 => drop(worn.unequip(&mut bag, n(worn.s.len()))),
                _ => {}
            }
            assert_eq!(sum(&bag, &chest, &worn), first, "第 {what} 種搬法");
        }
    }
}

/// 存檔的文字和區塊壞成什麼樣子都好(少一截、改幾個字、數字變超大):讀的時候不能當掉,讀不懂就當沒有
#[test]
fn damaged_saves_never_crash_the_loader() {
    let mut r = 0x2545_f491_4f6c_dd1du64;
    let mut n = move |k: usize| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        (r % k as u64) as usize
    };
    const ODD: [&str; 14] = ["-1", "0", "99999999999999999999", "-2147483648", "2147483647", "4294967295", "65536", "NaN", "inf", "-1e39", "", "字", "\n", " "];
    let hurt = |t: &str, n: &mut dyn FnMut(usize) -> usize| -> String {
        let mut c: Vec<char> = t.chars().collect();
        for _ in 0..1 + n(3) {
            let at = n(c.len() + 1);
            match n(4) {
                0 => c.truncate(at),
                1 if at < c.len() => drop(c.remove(at)),
                // 一個數字整個換掉
                _ => {
                    let stop = |c: &char| c.is_whitespace() || *c == '|' || *c == ',';
                    let a = c[..at].iter().rposition(stop).map_or(0, |i| i + 1);
                    let b = c[at..].iter().position(stop).map_or(c.len(), |i| at + i);
                    c.splice(a..b.max(a), ODD[n(ODD.len())].chars());
                }
            }
        }
        c.into_iter().collect()
    };
    let gen_ = terrain::Gen::new(SEED);
    let pets = "9 3 3 42\n0 4.50 11.00 4.50 40 2 1 0 4.50 11.00 4.50 1.000 0 小白\n1 8.50 11.00 4.50 40 2 1 1 8.50 11.00 4.50 0.600 0 小黑\t甲";
    let good: [(&str, &str, fn(&str)); 19] = [
        ("dungeons", "dun1\n3 157 32 170 123 17 193\n2 212 30 -208 190 15 -200", |t| _ = crate::dungeon::from_text(t)),
        ("arenas", "arena1\n0 8 20 8\n3 90 31 -44 16", |t| _ = crate::arena::from_text(t)),
        ("rounds", "1 0 2 0 0 0 1", |t| _ = crate::arena::Rounds::from_text(t)),
        ("homes", "3 -13 26 0 1\n4 -2 26 -13 2", |t| _ = crate::build::lots_from(t)),
        ("squares", "0 0 26 0 3\n1 383 39 -5 0", |t| _ = crate::square::from_text(t)),
        ("shrines", "0 0 26 0 1\n1 383 39 -5 0", |t| _ = crate::shrine::from_text(t)),
        ("cells", "123 17 193\n190 15 -200", |t| _ = crate::sites::cells_from(t)),
        ("npcs", "4.50 26.00 4.50\n-4.50 26.00 4.50", |t| _ = crate::village::spots_from(t)),
        ("quests", "quest1\n3\n1:2 - 0:5 -\ngift 0 1\nfolk 3 9", |t| _ = crate::village::Quests::from_text(t).to_text()),
        ("achievements", "prog1\n3 4 5\n0 1 1 0\n12 9 0", |t| _ = crate::prog::Prog::from_text(t)),
        ("marks", "12 -40 1 家\n300 20 2 礦坑", |t| _ = crate::marks::from_text(t)),
        ("keys", "drop KeyQ\nbag KeyE\njump Space", |t| _ = crate::bind::Binds::from_text(t)),
        ("eq", "950 67113106\n951 0\n952 0\n0 0", |t| _ = crate::gear::Worn::from_text(t)),
        ("farm", "0.81 255 0 0 3 0 0 1 0", |t| _ = crate::farm::Farm::from_text(t)),
        ("creative", "1\n11 2 1 3 21 4\n0", |t| _ = crate::creative::from_text(t)),
        ("rpg", "job bow\nlv 9\nxp 0\nmp 46\nlearn tri eagle\nfac 1\nbar tri eagle", |t| {
            let r = crate::rpg::Rpg::from_text(t);
            assert!(r.max_hp() > 0 && r.lv > 0, "{t:?}");
        }),
        ("pets", "", |t| _ = crate::pets::Pets::from_text(t, SEED)),
        ("weather", "0 0 0 0 0 2.17 2.17 2.17 2.17 2.17", |t| _ = crate::weather_from_text(t)),
        ("world", "w7\n0\n0 0 0 0 0\n0\n1\n0 0 0 0 0 0 0", |t| _ = crate::world_from_text(t)),
    ];
    for (name, t, read) in good {
        let t = if name == "pets" { pets } else { t };
        read(t);
        for _ in 0..4000 {
            read(&hurt(t, &mut n));
        }
    }
    // 區塊:挖過、放了箱子和作物的一塊
    let mut c = gen_.generate((0, 0));
    for i in 0..400 {
        c.blocks[i * 37] = (i % 90) as u8;
    }
    let ok = save::encode(&c);
    assert!(save::decode(&ok).is_some());
    for _ in 0..3000 {
        let mut b = ok.clone();
        for _ in 0..1 + n(4) {
            let i = n(b.len());
            b[i] = n(256) as u8;
        }
        if n(3) == 0 {
            b.truncate(n(b.len()));
        }
        if let Some(c) = save::decode(&b) {
            assert!(c.chests.values().flatten().all(|s| s.is_empty() || s.n <= crate::items::max_stack(s.id)));
        }
    }
}

/// 真的按下對話卡片:收禮物、交東西,各一天一次
#[test]
fn talking_to_a_villager_hands_things_over() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{MessageWriter, ResMut};
    use crate::folk::{DWELL0, Deal, today, who};
    use crate::talkui::{TalkHit, press};
    use crate::ui::Inv;
    let (_, homes, _) = village_of(SEED);
    let id = 0;
    let q = who(SEED, &homes, id).unwrap();
    let mut w = game_world();
    w.resource_mut::<crate::Story>().homes = homes.clone();
    let click = |w: &mut bevy::ecs::world::World| {
        w.run_system_once(move |mut g: crate::Game, mut inv: ResMut<Inv>, mut exit: MessageWriter<bevy::app::AppExit>| {
            (inv.open, inv.page) = (true, crate::jobs::Page::Talk(DWELL0 + id));
            assert_eq!(inv.dweller(), Some(id));
            press(TalkHit::Card(0), &mut inv, &mut g, [0.5, 11.0, 0.5], &mut Default::default(), &mut exit);
        })
        .unwrap();
    };
    let count = |w: &bevy::ecs::world::World, it: Id| w.resource::<Inv>().bag.count(it);
    // 第一天:見面禮,按兩次只拿一次
    let Some(Deal::Gift(it, n, _)) = today(w.resource::<crate::village::Quests>(), &q, id, SEED, 1, &[]) else { panic!("見面禮") };
    let had = count(&w, it);
    click(&mut w);
    click(&mut w);
    assert_eq!(count(&w, it), had + n as u32);
    assert_eq!(w.resource::<crate::village::Quests>().folk.get(&0), Some(&1));
    // 找一天他要東西:沒帶夠按了沒用;帶夠了交出去、拿到金幣和東西、日常任務算一次
    let found = crate::folk::found(w.resource::<crate::farm::Farm>());
    let (day, it, n, coins, extra) = (2..80)
        .find_map(|d| match today(w.resource::<crate::village::Quests>(), &q, id, SEED, d, &found) {
            Some(Deal::Want { id, n, coins, extra, .. }) => Some((d, id, n, coins, extra)),
            _ => None,
        })
        .unwrap();
    w.resource_mut::<crate::Clock>().day = day;
    let have = count(&w, it);
    w.resource_mut::<Inv>().bag.take(it, have as u16);
    click(&mut w);
    assert_eq!(w.resource::<crate::Wallet>().coins, 0);
    w.resource_mut::<Inv>().bag.give(it, n as u16 + 1, 0);
    let (had, notes) = (count(&w, extra.0), w.resource::<Inv>().notes.len());
    click(&mut w);
    click(&mut w);
    assert_eq!((w.resource::<crate::Wallet>().coins, count(&w, it)), (coins, 1));
    assert_eq!(count(&w, extra.0), had + extra.1 as u32 + if extra.0 == it { 1 } else { 0 });
    assert_eq!(w.resource::<Inv>().notes.len(), notes + 1);
    assert_eq!(w.resource::<crate::village::Quests>().folk.get(&0), Some(&day));
}

// ---- 尋寶(treasure.rs)----

/// 藏寶圖指的地方:離你 90–220 格、乾的平地、沒有樹、不在村子和地城裡、沒人動過;地面那一格不算,往下第二格才挖得到
#[test]
fn treasure_maps_point_to_dry_untouched_ground() {
    use crate::terrain::OFF;
    use crate::treasure::{FAR, hide, hit, pack, spot, way};
    // 位置記成一個數字,很遠的地方、負的都讀得回來
    for at in [[5, -7], [-300, 812], [40_000, -70_000]] {
        assert_eq!(spot(pack(at), [at[0] as f32 + 150.0, 20.0, at[1] as f32 - 199.0]), Some(at));
    }
    assert_eq!(spot(0, [0.0; 3]), None, "還沒看過");
    let mut regions = [0; 5];
    for seed in [crate::SEED, 7, 4242] {
        let tg = terrain::Gen::new(seed);
        let story = crate::Story { plan: crate::sites::arena_targets(&tg), ..Default::default() };
        let mut w = World::default();
        for k in 0..30 {
            let a = k as f32;
            let me = [a.sin() * 40.0 * a, 30.0, a.cos() * 40.0 * a];
            let mut st = seed ^ (k + 1);
            let mut rnd = || {
                st = st.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (st >> 8) as f32 / 16_777_216.0
            };
            let at = hide(&w, &tg, &story, &|_| false, me, &mut rnd).expect("找得到地方");
            let d = (at[0] as f32 - me[0]).hypot(at[1] as f32 - me[2]);
            assert!((FAR.0 - 2.0..FAR.1 + 2.0).contains(&d), "{d}");
            regions[tg.region_at_world(at[0], at[1]) as usize] += 1;
            let (cp, lx, lz) = crate::world::split(at[0], at[1]);
            let c = tg.generate(cp);
            let h = tg.height_g(at[0] + OFF, at[1] + OFF);
            assert!(solid(c.get(lx, h, lz)) && solid(c.get(lx, h - 1, lz)) && !is_liquid(c.get(lx, h + 1, lz)) && !solid(c.get(lx, h + 1, lz)));
            for s in crate::sites::near(seed, &story.plan, at[0] as f32, at[1] as f32, 100.0) {
                assert!((s.x as f32 - at[0] as f32).hypot(s.z as f32 - at[1] as f32) > s.reach() as f32, "{s:?} 蓋得到 {at:?}");
            }
            assert!((at[0] as f32).hypot(at[1] as f32) > crate::build::VILLAGE_R as f32, "起始村子裡");
            let side = tg.height_g(at[0] + 1 + OFF, at[1] - 1 + OFF);
            assert!(!hit(&tg, at, [at[0], h, at[1]]) && hit(&tg, at, [at[0], h - 1, at[1]]) && hit(&tg, at, [at[0] + 1, side - 1, at[1] - 1]) && !hit(&tg, at, [at[0] + 2, h - 3, at[1]]));
            // 有人在那裡蓋了地板(載入的看現在的樣子,沒載入的看有沒有存檔):換一個地方
            if k < 4 {
                let mut c = c;
                c.set(lx, h, lz, PLANK);
                w.chunks.insert(cp, c);
                assert_ne!(hide(&w, &tg, &story, &|_| false, me, &mut { let mut st = seed ^ (k + 1); move || { st = st.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (st >> 8) as f32 / 16_777_216.0 } }), Some(at));
                w.chunks.clear();
                assert_eq!(hide(&w, &tg, &story, &|_| true, me, &mut { let mut st = 9; move || { st = (st * 7 + 3) % 1000; st as f32 / 1000.0 } }), None);
            }
        }
    }
    println!("寶藏在各地區:{regions:?}");
    assert!(regions.iter().filter(|&&n| n > 0).count() >= 4, "{regions:?}");
    assert_eq!(way([10, -90], [10.5, 30.0, 10.5]), "寶藏在北邊約 100 格(小地圖上的紅色叉叉)");
    assert_eq!(way([10, 10], [11.0, 30.0, 11.5]), "寶藏就在腳下,往下挖兩格");
}

/// 從看地圖到打開寶箱,用真的程式走一次:看了才決定在哪、挖第二格箱子出現、地圖用掉、金幣進口袋、只有第一次打開是一件一件看
#[test]
fn digging_up_a_treasure_and_opening_it() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::ResMut;
    use crate::terrain::OFF;
    use crate::treasure;
    use crate::ui::Inv;
    let mut w = game_world();
    let dir = temp_saves("treasure");
    std::fs::create_dir_all(&dir).unwrap();
    w.resource_mut::<crate::Saves>().dir = dir.clone();
    let tg = w.resource::<crate::Terrain>().0.clone();
    let (sel, home) = (2, [0.5, 30.0, 0.5]);
    w.resource_mut::<Inv>().sel = sel;
    w.resource_mut::<Inv>().bag.s[sel] = Slot::new(items::TREASURE_MAP, 1);
    let look = |w: &mut bevy::ecs::world::World, at: [f32; 3]| w.run_system_once(move |mut g: crate::Game, mut inv: ResMut<Inv>| treasure::read(&mut g, &mut inv, at)).unwrap();
    // 創造模式看不懂,地圖不變
    w.resource_mut::<Inv>().creative = true;
    w.resource_mut::<Inv>().cinv[sel] = items::TREASURE_MAP;
    look(&mut w, home);
    assert_eq!(w.resource::<Inv>().bag.s[sel].g, 0);
    w.resource_mut::<Inv>().creative = false;
    look(&mut w, home);
    let g1 = w.resource::<Inv>().bag.s[sel].g;
    look(&mut w, home);
    assert!(g1 != 0 && w.resource::<Inv>().bag.s[sel].g == g1, "再看一次還是同一個地方");
    assert_eq!(treasure::marks(w.resource::<Inv>(), home).count(), 1);
    // 走過去(把那塊地生出來),拿鎬往腳下挖
    let at = treasure::spot(g1, home).unwrap();
    let (cp, ..) = crate::world::split(at[0], at[1]);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let cp = (cp.0 + dx, cp.1 + dz);
            w.resource_mut::<World>().chunks.insert(cp, tg.generate(cp));
        }
    }
    let h = tg.height_g(at[0] + OFF, at[1] + OFF);
    w.resource_mut::<Inv>().bag.s[0] = Slot::new(114, 1);
    w.resource_mut::<Inv>().sel = 0;
    let dig = |w: &mut bevy::ecs::world::World| {
        let me = someone(at[0] as f32 + 0.5, h as f32 + 1.0, at[1] as f32 + 0.5);
        let eye = [me.body.pos[0], h as f32 + 2.6, me.body.pos[2]];
        w.run_system_once_with(|bevy::prelude::In((me, eye)): bevy::prelude::In<(crate::Me, [f32; 3])>, mut g: crate::Game, mut inv: ResMut<Inv>| crate::act::mine(&mut g, &mut inv, &me, eye, [0.0, -1.0, 0.01], 9.0), (me, eye)).unwrap();
    };
    dig(&mut w);
    assert!(w.resource::<World>().get(at[0], h, at[1]) == AIR && w.resource::<crate::Story>().sealed.is_empty(), "第一格只是地面");
    dig(&mut w);
    let c = [at[0], h - 1, at[1]];
    assert!(is_chest(w.resource::<World>().get(c[0], c[1], c[2])), "第二格挖到寶箱");
    assert_eq!(w.resource::<crate::Story>().sealed, [c]);
    assert_eq!(w.resource::<Inv>().bag.count(items::TREASURE_MAP), 0);
    assert!((60..=300).contains(&w.resource::<crate::Wallet>().coins));
    let list: Vec<Slot> = w.resource_mut::<World>().chest_mut(c[0], c[1], c[2]).unwrap().iter().copied().filter(|s| !s.is_empty()).collect();
    assert!(list.len() >= 3 && list.iter().any(|s| crate::gear::of(s.id).is_some()), "{list:?}");
    assert!(list.is_sorted_by_key(treasure::rank), "好的在後面 {list:?}");
    save::flush();
    assert_eq!(save::load_text(&dir, "sealed.txt").map(|t| crate::sites::cells_from(&t)), Some(vec![c]));
    // 打開一次就不是沒開過的了;清單也存了
    let open = |w: &mut bevy::ecs::world::World| w.run_system_once(move |mut g: crate::Game| treasure::unseal(&mut g, c)).unwrap();
    assert!(open(&mut w) && !open(&mut w));
    save::flush();
    assert_eq!(save::load_text(&dir, "sealed.txt").as_deref(), Some(""));
    std::fs::remove_dir_all(&dir).ok();
}

/// 寶箱一件一件打開:普通 0.5 秒,每高一級多 0.5 秒,傳說 2.5 秒;空格不用等;點一下就全部打開;還沒送來的箱子等著
#[test]
fn treasure_chests_open_one_by_one() {
    use crate::treasure::{Beat, Look, Reveal, rank};
    let gear = |r: u32| Slot { id: crate::gear::id(3, 0), n: 1, g: r * crate::gear::G24 + 5 };
    let mut s = [Slot::EMPTY; items::CHEST_SLOTS];
    let mut r = Reveal::new();
    for _ in 0..100 {
        assert_eq!(r.tick(&s, 0.1), None, "空的:等著");
    }
    assert!(!r.done());
    (s[0], s[1], s[3], s[4]) = (Slot::new(items::DARK_CORE, 6), gear(0), gear(2), gear(4));
    assert_eq!((rank(&s[0]), rank(&s[3]), rank(&s[4])), (0, 2, 4));
    assert_eq!((r.look(0, &s), r.look(1, &s), r.look(2, &s)), (Look::Shut(Some(0)), Look::Shut(None), Look::Open(0)));
    let (mut opens, mut steps) = (Vec::new(), 0);
    for i in 1..=200 {
        match r.tick(&s, 0.05) {
            Some(Beat::Open(n)) => opens.push((i * 5, n)),
            Some(Beat::Step) => steps += 1,
            None => {}
        }
        if r.done() {
            break;
        }
    }
    // 0.5 → 0.5 → 1.5 → 2.5 秒(百分之一秒)
    assert_eq!(opens, [(50, 0), (100, 0), (250, 2), (500, 4)]);
    assert_eq!(steps, 6);
    assert!(r.done() && r.left(&s) == 0 && r.look(4, &s) == Look::Open(4));
    let mut r = Reveal::new();
    r.tick(&s, 0.6);
    assert_eq!((r.left(&s), r.last), (3, Some(0)));
    assert!(r.all().done());
}

/// 釣魚偶爾釣到藏寶圖:普通釣竿大約 25 條魚一張,最好的釣竿大約 8 條一張
#[test]
fn fishing_sometimes_brings_up_a_treasure_map() {
    use crate::fish::{self, Fishing, Line};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    let mut w = ecs_world();
    w.insert_resource(pond(3));
    w.init_resource::<Fishing>();
    w.init_resource::<crate::drops::Drops>();
    w.insert_resource(crate::sfx::Sfx::default());
    let mut me = someone(1.0, 11.0, 7.5);
    me.ready = true;
    w.spawn((me, Transform::from_xyz(1.0, 12.5, 7.5).looking_to(Vec3::new(0.9, -0.436, 0.0), Vec3::Y)));
    let mut rate = |rod: usize| {
        let mut n = 0;
        for _ in 0..1500 {
            let mut inv = w.resource_mut::<crate::ui::Inv>();
            inv.bag.s = [Slot::EMPTY; items::BAG];
            inv.bag.s[0] = Slot::new(items::ROD + rod as Id, 1);
            let mut line = Line::still([7.5, 10.875, 7.5], true);
            line.rod = rod;
            let mut f = w.resource_mut::<Fishing>();
            (f.line, f.pull) = (Some(line), true);
            w.run_system_once(fish::tick).unwrap();
            n += w.resource::<crate::ui::Inv>().bag.count(items::TREASURE_MAP);
        }
        n as f32 / 1500.0
    };
    let (a, b) = (rate(0), rate(3));
    println!("藏寶圖:普通釣竿 {a:.3},最好的釣竿 {b:.3}");
    assert!((0.02..0.07).contains(&a) && (0.09..0.16).contains(&b));
}

// ---- 1.4.0:百鬼夜行 ----

/// 第 7、14、21… 天的晚上到隔天清晨,其他天沒有;那天白天是「今晚」
#[test]
fn the_parade_comes_every_seventh_night() {
    use crate::parade::{DAWN, DUSK, Parade, of};
    for day in 1..=30u32 {
        let (seventh, after) = (day % 7 == 0, day > 1 && (day - 1) % 7 == 0);
        let is = |yes: bool, p: Parade| if yes { p } else { Parade::No };
        assert_eq!(of(day, 0.5), is(seventh, Parade::Tonight), "第 {day} 天中午");
        assert_eq!(of(day, DUSK + 0.01), is(seventh, Parade::Now), "第 {day} 天晚上");
        assert_eq!(of(day, 0.99), is(seventh, Parade::Now), "第 {day} 天半夜");
        assert_eq!(of(day, 0.1), is(after, Parade::Now), "第 {day} 天清晨");
        assert_eq!(of(day, DAWN + 0.01), Parade::No, "第 {day} 天天亮");
    }
    // 跟怪物在地面上出來的時間對得起來
    for (t, night) in [(DUSK - 0.003, false), (DUSK + 0.003, true), (DAWN - 0.003, true), (DAWN + 0.003, false)] {
        assert_eq!(crate::sun_now(t).1 < 0.25, night, "{t}");
    }
    for p in [Parade::No, Parade::Tonight, Parade::Now] {
        assert_eq!(Parade::from_u8(p as u8), p, "連線送的編號");
    }
}

/// 地面上的怪物變多、各地的都來;黃泉的不上來;地底下和村子裡跟平常一樣;天一亮就散
#[test]
fn the_parade_brings_monsters_from_everywhere() {
    let mut w = flat_world(3, 10);
    let me0 = [8.5, 11.0, 8.5];
    let far = |w: &World, k: usize| -> (usize, Vec<bool>) {
        let e = Env { level: &mobs::LEVELS[k], more: crate::parade::MOBS, parade: true, ..env(w, false, false, &dark) };
        let mut mm = Mobs::new(9);
        let mut m = mobs::Herd::alone(&mut mm);
        for _ in 0..800 {
            m.spawn(&e, me0, false);
        }
        (m.list.len(), m.list.iter().map(|q| q.par).collect())
    };
    for (k, cap) in [(1, 14), (2, 24)] {
        let (n, par) = far(&w, k);
        assert_eq!(n, cap, "{}", mobs::LEVELS[k].n);
        assert!(par.iter().all(|p| *p));
    }
    // 哪裡來的:自己地區(草原)和到處都有的最多,別的地區也有,黃泉的沒有
    let count = |parade: bool, me: [f32; 3], under: bool, w: &World| {
        let e = Env { parade, ..env(w, false, false, &dark) };
        let mut mm = Mobs::new(4);
        let mut m = mobs::Herd::alone(&mut mm);
        let (mut n, mut par) = (std::collections::BTreeMap::new(), 0);
        for _ in 0..4000 {
            if m.spawn(&e, me, under) {
                *n.entry(m.list[0].kind().reg).or_insert(0) += 1;
                par += m.list[0].par as i32;
                m.kill(0);
            }
        }
        (n, par)
    };
    let (usual, p0) = count(false, me0, false, &w);
    assert!(p0 == 0 && usual.keys().all(|r| *r <= 0), "平常只有草原的:{usual:?}");
    let (all, _) = count(true, me0, false, &w);
    println!("百鬼夜行來的(-1 到處都有的,0 草原 … 4 雪山):{all:?}");
    assert!((-1..5).all(|r| all.get(&r).is_some_and(|n| *n > 100)) && !all.contains_key(&(mobs::YOMI)), "{all:?}");
    assert!((1..5).map(|r| all[&r]).sum::<i32>() < all[&-1]);
    // 地道裡:跟平常一樣
    let mut cave = flat_world(3, 20);
    for (x, z) in (-24..40).flat_map(|x| (-24..40).map(move |z| (x, z))) {
        for y in 5..8 {
            cave.set(x, y, z, AIR);
        }
    }
    let (under, par) = count(true, [8.5, 5.0, 8.5], true, &cave);
    assert!(!under.is_empty() && par == 0 && under.keys().all(|r| *r <= 0), "{under:?} {par}");
    // 天亮(或關掉)就散了,平常的留著
    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    for i in 0..10 {
        let k = m.add(melee_kind(), [28.5 + (i % 5) as f32 * 2.0, 11.0, 28.5 + (i / 5) as f32 * 2.0]);
        m.list[k].par = i < 8;
    }
    let (mut me, mut hp) = (Player::new(me0), Health::with_hp(9999, 9999));
    let on = Env { parade: true, ..env(&w, false, false, &dark) };
    let out = run(&mut m, &on, &mut me, &mut hp, 2.0);
    assert!(m.list.iter().filter(|q| q.par).count() >= 8 && out.puffs.iter().any(|p| p.col == 0x7fb8ff && p.n == 1), "還在走:留著,頭上有鬼火");
    run(&mut m, &e, &mut me, &mut hp, 30.0);
    assert_eq!(m.list.iter().filter(|q| q.par).count(), 0, "散了");
    assert!(m.list.len() >= 2);
    // 村子裡一隻都沒有
    w.safe = vec![[8.5, 8.5]];
    assert_eq!(far(&w, 2).0, 0);
}

/// 打倒百鬼夜行來的:素材一定有、暗核多一顆、裝備兩倍而且是地城等級的
#[test]
fn the_parade_drops_better_things() {
    let k = KINDS.iter().position(|k| k.mat != 0 && k.boss.is_none()).unwrap();
    let tally = |par: bool| {
        let mut mm = Mobs::new(4);
        let mut m = mobs::Herd::alone(&mut mm);
        let mut out = Out::default();
        for _ in 0..4000 {
            let i = m.add(k, [0.0; 3]);
            m.list[i].par = par;
            assert!(m.hurt(i, 9999, 1.0, 1.0, &mut out));
        }
        out
    };
    let (a, b) = (tally(false), tally(true));
    println!("4000 隻:平常 暗核 {} 素材 {} 裝備 {},百鬼夜行 暗核 {} 素材 {} 裝備 {}", a.core, a.drops.len(), a.gear.len(), b.core, b.drops.len(), b.gear.len());
    assert_eq!(b.drops.len(), 4000);
    assert!((2200..2600).contains(&a.drops.len()));
    assert!(b.core - a.core > 3700);
    let r = b.gear.len() as f32 / a.gear.len() as f32;
    assert!((1.7..2.4).contains(&r), "{r}");
    assert!(a.gear.iter().all(|g| g.1 == crate::gear::Src::Drop) && b.gear.iter().all(|g| g.1 == crate::gear::Src::Dungeon));
}

/// 通知:白天說一次、快天黑再說一次、開始、散了;簡單難度、和平模式、創造模式不吵;睡覺就跳過
#[test]
fn the_parade_is_announced_and_can_be_slept_through() {
    use crate::parade::Parade;
    use bevy::ecs::system::RunSystemOnce;
    let mut w = game_world();
    w.resource_mut::<crate::Story>().level = 1;
    let tick = w.register_system(crate::parade::tick);
    let at = |w: &mut bevy::ecs::world::World, day: u32, tod: f32| {
        {
            let mut c = w.resource_mut::<crate::Clock>();
            (c.day, c.tod) = (day, tod);
        }
        w.resource_mut::<crate::ui::Inv>().toasts.clear();
        w.run_system(tick).unwrap();
        let said: Vec<String> = w.resource::<crate::ui::Inv>().toasts.iter().map(|t| t.0.clone()).collect();
        (w.resource::<crate::Clock>().parade, said.join("/"))
    };
    assert_eq!(at(&mut w, 6, 0.9), (Parade::No, String::new()));
    let (p, s) = at(&mut w, 7, 0.4);
    assert!(p == Parade::Tonight && s.contains("今晚百鬼夜行") && s.contains("睡到天亮"), "{s}");
    assert_eq!(at(&mut w, 7, 0.5), (Parade::Tonight, String::new()));
    assert!(at(&mut w, 7, 0.72).1.contains("天快黑了"));
    assert_eq!(at(&mut w, 7, 0.73).1, "");
    assert_eq!(at(&mut w, 7, 0.78), (Parade::Now, "百鬼夜行開始了!".into()));
    assert_eq!(at(&mut w, 8, 0.1), (Parade::Now, String::new()), "半夜過後還在");
    assert_eq!(at(&mut w, 8, 0.23), (Parade::No, "天亮了,百鬼夜行散了".into()));
    // 快天黑才進遊戲:只說一次
    assert!(at(&mut w, 14, 0.72).1.contains("天快黑了"));
    assert_eq!(at(&mut w, 14, 0.73).1, "");
    // 睡覺:直接天亮
    assert_eq!(at(&mut w, 14, 0.8).0, Parade::Now);
    w.run_system_once(|mut g: crate::Game, mut inv: bevy::prelude::ResMut<crate::ui::Inv>| crate::sleep(&mut g, &mut inv)).unwrap();
    let c = w.resource::<crate::Clock>();
    assert!(c.day == 15 && c.tod == 0.25);
    assert_eq!(at(&mut w, 15, 0.2501), (Parade::No, String::new()), "只有早安,不再說散了");
    // 簡單、和平:沒有
    w.resource_mut::<crate::Story>().level = 0;
    assert_eq!(at(&mut w, 21, 0.8), (Parade::No, String::new()));
    w.resource_mut::<crate::Story>().level = 2;
    w.resource_mut::<crate::Story>().peace = true;
    assert_eq!(at(&mut w, 21, 0.8), (Parade::No, String::new()));
    w.resource_mut::<crate::Story>().peace = false;
    // 創造模式:天空照樣,不提醒
    w.resource_mut::<crate::ui::Inv>().creative = true;
    assert_eq!(at(&mut w, 28, 0.8), (Parade::Now, String::new()));
}

/// 衝鋒:0.3 秒內一小步一小步衝 6 格(不是一下子跳過去),路上的怪撞到才打、一隻只打一次,前面是牆就停
#[test]
fn charge_runs_there_and_hits_on_the_way() {
    let mut w = flat_world(2, 10);
    let k = melee_kind();
    let mut hp = Health::default();
    let run = |w: &World, hp: &mut Health| {
        let mut me = Player::new([4.5, 11.0, 8.5]);
        let mut mm = Mobs::new(3);
        let mut m = mobs::Herd::alone(&mut mm);
        m.add(k, [9.0, 11.0, 8.5]);
        m.list[0].hp = 500;
        let mut r = job(0, 30);
        r.pick_fac(0);
        for i in (0..5).cycle().take(30) {
            r.buy(i);
        }
        assert!(r.bar_put(rpg::CHARGE, 0), "修羅學得會衝鋒");
        let (res, _) = cast_at(&mut r, 0, w, &mut me, &mut m, hp, [1.0, 0.0, 0.0]);
        assert_eq!(res, Ok(rpg::CHARGE));
        assert_eq!((me.pos[0], m.list[0].hp), (4.5, 500), "按下去的那一刻還在原地");
        let (mut out, mut xs, mut hps) = (Out::default(), vec![me.pos[0]], vec![500]);
        while r.run_dash(w, &mut me, &mut m, 0.02, &mut out) {
            xs.push(me.pos[0]);
            hps.push(m.list[0].hp);
            assert!(xs.len() < 40, "會停");
        }
        (xs, hps)
    };
    let (xs, hps) = run(&w, &mut hp);
    assert!((xs.last().unwrap() - 10.5).abs() < 0.01, "衝了 6 格:{xs:?}");
    assert!(xs.windows(2).all(|q| q[1] - q[0] < 0.5), "沒有一下子跳過去");
    assert!((14..=17).contains(&xs.len()), "大約 0.3 秒:{}", xs.len());
    assert_eq!(hps[2], 500, "還沒撞到");
    let mut steps = hps.clone();
    steps.dedup();
    assert_eq!(steps.len(), 2, "只打一次:{steps:?}");
    // 第 7 格是牆
    for y in 11..14 {
        w.set(7, y, 8, crate::block::STONE);
    }
    let (xs, _) = run(&w, &mut hp);
    assert!((6.2..6.7).contains(xs.last().unwrap()), "停在牆前面:{xs:?}");
}

/// 技能的小圖:每一招一張,跟物品的小圖一樣大、沒有破洞、彼此看得出不同
#[test]
fn skill_icons_are_all_different() {
    let all: Vec<_> = SKILLS.iter().enumerate().map(|(k, s)| crate::skills::make(k, crate::jobs::JOB_COL[s.job])).collect();
    for (i, a) in all.iter().enumerate() {
        assert_eq!((a.size, a.rgba.len()), (16, 16 * 16 * 4), "{}", SKILLS[i].n);
        assert!(a.rgba.chunks(4).all(|p| p[3] == 255), "{} 沒有破洞", SKILLS[i].n);
        for (j, b) in all.iter().enumerate().take(i) {
            let d = a.rgba.chunks(4).zip(b.rgba.chunks(4)).filter(|(p, q)| p != q).count();
            assert!(d > 80, "{} 和 {} 太像:只差 {d} 點", SKILLS[i].n, SKILLS[j].n);
        }
    }
}

/// 玩家的動作:每一招都真的有動作、手上都有東西;做完會回到原來的樣子;連線傳來的怪數字不會出事
/// 種子袋印著作物,兩兩看得出來;只有甜椒和柚子本來就長得像
#[test]
fn seed_bags_look_different() {
    use crate::farm::{CROPS, SEED0};
    let icons = crate::icons::make(&crate::textures::make());
    let px = |k: usize| &icons[&(SEED0 + k as crate::items::Id)].rgba;
    for i in 0..CROPS.len() {
        for j in 0..i {
            let far = px(i).chunks(4).zip(px(j).chunks(4)).filter(|(a, b)| (0..3).map(|k| (a[k] as i32 - b[k] as i32).abs()).sum::<i32>() > 60).count();
            let (a, b) = (CROPS[i].n, CROPS[j].n);
            assert!(far >= 10 || matches!((a, b), ("甜椒", "柚子") | ("柚子", "甜椒")), "{a} 和 {b} 太像:{far} 點");
        }
    }
    let dish = |n: &str| (1..1000).find(|&id| items::exists(id) && items::name(id) == n).unwrap();
    assert_ne!(icons[&dish("飯糰")].rgba, icons[&dish("鮭魚飯糰")].rgba);
}

/// 跳起來和掉下去才算離地:走路、走半磚和樓梯、飛、游泳都不算;倒下的人躺一下才消失
#[test]
fn hopping_is_seen_from_where_the_feet_are() {
    use crate::gesture::{Hop, knocked};
    use crate::physics::{jump, step};
    let mut w = flat_world(2, 10);
    let air = |w: &World, p: [f32; 3]| Hop::airborne(w, p, false);
    // 一階一階往 +x 高半格的階梯
    let half = (1..=255u8).find(|&b| crate::block::solid(b) && (crate::block::span_hi(b, 0.0, 1.0, 0.0, 1.0) - 0.5).abs() < 1e-3 && crate::block::span_lo(b) == 0.0).expect("有半磚");
    for x in 0..5 {
        for z in 7..10 {
            for y in 11..11 + x / 2 {
                w.set(12 + x, y, z, crate::block::STONE);
            }
            if x % 2 == 0 {
                w.set(12 + x, 11 + x / 2, z, half);
            } else {
                w.set(12 + x, 11 + x / 2, z, crate::block::STONE);
            }
        }
    }
    let mut p = Player::new([8.5, 11.0, 8.5]);
    let mut far = 0;
    for _ in 0..240 {
        step(&w, &mut p, 1.0 / 60.0, std::f32::consts::FRAC_PI_2, 0.0, 1.0, 4.3, 0.0);
        far += air(&w, p.pos) as i32;
        if p.pos[0] > 16.5 {
            break;
        }
    }
    assert!(p.pos[0] > 16.0 && p.pos[1] > 12.9, "走上去了 {:?}", p.pos);
    assert_eq!(far, 0, "走樓梯不算跳");
    // 原地跳一下
    let mut p = Player::new([8.5, 11.0, 8.5]);
    step(&w, &mut p, 1.0 / 60.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    jump(&w, &mut p);
    let mut hop = Hop::default();
    let (mut up, mut tuck, mut dip) = (0, 0.0f32, 0.0f32);
    for _ in 0..90 {
        step(&w, &mut p, 1.0 / 60.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let a = air(&w, p.pos);
        up += a as i32;
        hop.step(a, 1.0 / 60.0);
        let mut q = crate::people::Pose::default();
        dip = dip.max(hop.legs(&mut q));
        tuck = tuck.max(-q.legs[0]);
    }
    assert!((10..60).contains(&up), "離地 {up} 步");
    assert!(tuck > 0.4 && dip > 0.05, "縮腳 {tuck}、落地蹲 {dip}");
    assert!(!Hop::airborne(&w, [8.5, 15.0, 8.5], true), "飛不算");
    for y in 11..16 {
        w.set(4, y, 4, crate::block::WATER);
    }
    assert!(!air(&w, [4.5, 13.0, 4.5]), "游泳不算");
    assert!(air(&w, [8.5, 15.0, 8.5]));
    assert_eq!(knocked(0.0), (0.0, 0.0, true));
    assert!(knocked(0.8).0 < -1.5 && knocked(0.8).2 && !knocked(1.3).2);
}

#[test]
fn maps_and_bows_face_the_holder() {
    use crate::gesture::{self, Gest};
    use bevy::math::Vec3;
    let base = crate::people::Pose::default();
    // 小圖的正面是 +Z;臉在面前這一側,正面要朝回來
    for c in [gesture::MAP, gesture::BOOK] {
        let mut g = Gest::default();
        for _ in 0..30 {
            g.step(c, 0.05);
        }
        let (_, at) = g.show(&base, 0).prop.unwrap();
        assert!((at.rotation * Vec3::Z).z < -0.4, "動作 {c} 拿給別人看了");
    }
    // 弓的小圖:弓背在左上、弦在右下
    let look = |code: u8, n: usize| {
        let mut g = Gest::default();
        for _ in 0..n {
            g.step(code, 0.02);
        }
        let s = g.show(&base, items::BOW);
        let r = s.prop.unwrap().1.rotation;
        (r * Vec3::new(-1.0, 1.0, 0.0).normalize(), r * Vec3::new(1.0, 1.0, 0.0).normalize(), s.pose.tf(4).rotation * Vec3::NEG_Y)
    };
    let (front, limb, _) = look(0, 1);
    assert!(front.z > 0.9 && limb.y > 0.9, "垂著的時候弓背要朝前");
    for c in [gesture::SHOOT, gesture::CAST0 + rpg::TRI as u8, gesture::CAST0 + rpg::PIERCE as u8, gesture::CAST0 + rpg::RAIN as u8] {
        let (front, limb, arm) = look(c, 12);
        assert!(front.dot(arm) > 0.9, "動作 {c}:弓背要朝射出去的方向");
        assert!(limb.y > 0.4 && limb.dot(arm.cross(Vec3::Y).normalize()).abs() < 0.3, "動作 {c}:弓要立著");
    }
}

#[test]
fn every_skill_moves_the_body() {
    use crate::gesture::{self, Gest};
    use crate::people::Pose;
    let base = Pose::default();
    let mut seen: Vec<[f32; 6]> = Vec::new();
    for k in 0..SKILLS.len() {
        let mut g = Gest::default();
        let mut far = 0.0f32;
        for i in 0..90 {
            // 技能的動畫 0.45 秒就停,身體把整套做完
            g.step(if i < 14 { gesture::CAST0 + k as u8 } else { 0 }, 1.0 / 30.0);
            let s = g.show(&base, 0);
            let (a, l) = (s.pose.arms, s.pose.legs);
            far = far.max((0..2).map(|i| (0..2).map(|j| (a[i][j] - base.arms[i][j]).abs()).sum::<f32>()).sum());
            assert!(s.turn.is_finite() && s.prop.is_none_or(|p| p.1.is_finite()));
            if i == 8 {
                assert_eq!(s.prop.is_some(), k != rpg::FOX, "{} 手上有武器(比狐狸耳朵時空著手)", SKILLS[k].n);
                seen.push([a[0][0], a[0][1], a[1][0], a[1][1], l[0], s.drop]);
            }
        }
        assert!(far > 0.8, "{} 手有動:{far}", SKILLS[k].n);
        let end = g.show(&base, 0);
        assert!(end.pose == base && end.turn == bevy::prelude::Quat::IDENTITY && end.prop.is_none() && g.code == 0, "{} 做完站好", SKILLS[k].n);
    }
    // 十六招兩兩不一樣
    for i in 0..seen.len() {
        for j in 0..i {
            let d: f32 = (0..6).map(|n| (seen[i][n] - seen[j][n]).abs()).sum();
            assert!(d > 0.15, "{} 和 {} 太像:{d}", SKILLS[i].n, SKILLS[j].n);
        }
    }
    // 看地圖:一直捧著,關掉就放下;挖東西:手一直揮
    let mut g = Gest::default();
    for _ in 0..60 {
        g.step(gesture::MAP, 0.05);
    }
    let s = g.show(&base, items::STAFF);
    assert!(s.pose.arms[0][0] < -0.9 && s.pose.arms[1][0] < -0.9 && s.pose.head[1] < -0.4);
    assert_ne!(s.prop.unwrap().0, items::STAFF, "手上是地圖");
    for _ in 0..30 {
        g.step(0, 0.05);
    }
    assert_eq!(g.show(&base, items::STAFF).prop.unwrap().0, items::STAFF);
    let mut hand: Vec<f32> = Vec::new();
    for _ in 0..60 {
        g.step(gesture::SWING, 0.02);
        hand.push(g.show(&base, 110).pose.arms[0][0]);
    }
    let ups = hand.windows(3).filter(|q| q[1] < q[0] && q[1] <= q[2] && q[1] < -1.5).count();
    assert!((3..=4).contains(&ups), "1.2 秒揮三四下:{ups}");
    for v in [-1, 8, 15, 32, 255, 256, i64::MAX] {
        assert_eq!(gesture::known(v), 0);
    }
    assert_eq!(gesture::known(31), 31);
}

/// 每一種怪物都有自己的動作:每塊骨頭都對得到方塊、姿勢不會壞掉,出手跟站著差很多,兩下不一樣
#[test]
fn every_monster_moves_its_own_way() {
    use crate::moves::{self, State};
    let st = State { t: 3.3, ..Default::default() };
    let far = |a: &moves::Pose, b: &moves::Pose| (0..moves::N).map(|i| (a.a[i] - b.a[i]).length() + (a.o[i] - b.o[i]).length() + (a.s[i] - b.s[i]).length()).sum::<f32>();
    let mut walks: Vec<moves::Pose> = vec![];
    // 影子用的是玩家的動作(shadow.rs)
    for (k, kd) in mobs::KINDS.iter().enumerate().filter(|x| x.0 != crate::shadow::KIND) {
        let mut s = moves::Sorter::new(k);
        let used: std::collections::HashSet<usize> = kd.parts.iter().enumerate().map(|(i, p)| s.part(i, p)).collect();
        assert!(used.contains(&moves::TORSO) && (matches!(k, 4 | 9) || used.contains(&moves::HEAD)), "{} 要有身體和頭(傘的臉就在身體上)", kd.n);
        let idle = moves::pose(k, &st);
        let one = moves::pose(k, &State { x: 0.12, n: 1, ..st });
        let two = moves::pose(k, &State { x: 0.12, n: 2, ..st });
        let ready = moves::pose(k, &State { w: 1.0, n: 1, ..st });
        let walk = moves::pose(k, &State { q: 1.2, wa: 1.0, ..st });
        assert!(far(&idle, &one) > 0.6 && far(&idle, &ready) > 0.4 && far(&idle, &walk) > 0.15, "{} 的動作太小", kd.n);
        // 弓手、蜘蛛、鬼火每一下都一樣
        assert!(matches!(k, 1 | 11 | 15) || far(&one, &two) > 0.3, "{} 兩下一樣", kd.n);
        let mut all = vec![idle, one, two, ready, walk.clone()];
        if kd.boss.is_some() {
            for sk in 1..=4 {
                all.push(moves::pose(k, &State { sk, bw: 1.0, ..st }));
                all.push(moves::pose(k, &State { sk, c: 0.2, ..st }));
            }
            all.push(moves::pose(k, &State { sk: 1, air: 1, ..st }));
            all.push(moves::pose(k, &State { sk: 1, air: -1, roar: 1.0, rage: true, ..st }));
        }
        for p in &all {
            for tf in p.place(k) {
                assert!(tf.is_finite() && tf.scale.min_element() > 0.1 && tf.translation.length() < 8.0, "{} {tf:?}", kd.n);
            }
        }
        for (j, w) in walks.iter().enumerate() {
            // 無臉那幾種走路都一樣(影子沒排進來,所以從第 18 個起)
            assert!((j, k) == (4, 9) || j >= 18 && k >= 20 || far(w, &walk) > 0.05, "{} 走路跟 {} 一樣", kd.n, mobs::KINDS[j].n);
        }
        walks.push(walk);
        // 倒下:一路都是正常的數字
        for i in 0..40 {
            let t = moves::fall_time(k) * i as f32 / 40.0;
            let (a, m, sc) = moves::fall_root(k, t, 1.0);
            assert!(a.is_finite() && m.is_finite() && sc.min_element() > 0.0);
            assert!((0..moves::N).all(|b| { let q = moves::fall_part(k, b, t); q.1.is_finite() && q.2.is_finite() && q.2.length() < 6.0 }));
        }
    }
}

/// 蓄力只給畫面看:打到之前手已經舉好,打人的間隔還是 1 秒
#[test]
fn monsters_wind_up_before_they_hit() {
    let w = flat_world(2, 10);
    let e = env(&w, false, false, &dark);
    let mut mm = Mobs::new(4);
    let mut m = mobs::Herd::alone(&mut mm);
    m.add(0, [13.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let (mut hits, mut before) = (vec![], 0.0);
    for i in 0..300 {
        let mut hp = Health::default();
        hp.wall = 999.0;
        m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
        let Some(q) = m.list.iter().find(|q| q.k == 0) else { break };
        assert!((0.0..=1.0).contains(&q.wu));
        if q.at == 0.35 {
            assert!(before > 0.8, "第 {} 下之前只蓄了 {before}", hits.len());
            hits.push(i as f32 * 0.02);
        }
        before = q.wu;
    }
    assert!(hits.len() >= 3, "{hits:?}");
    assert!(hits.windows(2).all(|h| (h[1] - h[0] - 1.0).abs() < 0.05), "{hits:?}");
}

/// Boss 擺好哪一招的姿勢,出的就是那一招
#[test]
fn a_boss_shows_the_move_it_is_about_to_make() {
    use crate::moves::CAST;
    let w = flat_world(2, 10);
    let e = env(&w, false, false, &dark);
    for r in 0..=5 {
        let mut mm = Mobs::new(4);
        let mut m = mobs::Herd::alone(&mut mm);
        let k = Mobs::boss_kind(r);
        let i = m.add(k, [12.5, 11.0, 8.5]);
        let id = m.list[i].id;
        let mut me = Player::new([8.5, 11.0, 8.5]);
        let (mut said, mut seen) = (0, std::collections::HashSet::new());
        for t in 0..2500 {
            let mut hp = Health::default();
            hp.wall = 999.0;
            m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
            let q = m.list.iter_mut().find(|q| q.id == id).unwrap();
            if t == 1200 {
                q.hp = q.mx / 2 - 1;
            }
            let fired = q.sl == 2 || (q.ca > CAST - 0.03 && q.cs != 1);
            if fired {
                assert_eq!(q.cs, said, "Boss {r} 第 {t} 步");
                seen.insert(q.cs);
                said = 0;
            } else if q.cs > 0 && q.wu > 0.0 {
                said = q.cs;
            }
        }
        assert_eq!(seen.len(), 2, "Boss {r} 兩種招都看過:{seen:?}");
    }
}

/// 整套 Bevy,但不開視窗、不用顯示卡、不碰手把和喇叭:介面真的會排版,字真的會畫成圖集。
/// 第 3 格起多幾段每一格都在變的字(遊戲裡的時鐘、村民的名字)。晚一點才放,排版時才會排在最後面:
/// Bevy 每格只留最後兩段字用到的系統字型,後面沒有別的字要排就看不出圖集一直變多
fn headless() -> bevy::prelude::App {
    use bevy::prelude::*;
    use bevy::render::{RenderPlugin, settings::WgpuSettings};
    #[derive(Component)]
    struct Busy;
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .build()
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .disable::<bevy::audio::AudioPlugin>()
            .disable::<bevy::gilrs::GilrsPlugin>()
            .set(RenderPlugin { render_creation: WgpuSettings { backends: None, ..default() }.into(), ..default() }),
    );
    let font = app.world_mut().resource_mut::<Assets<Font>>().add(Font::from_bytes(include_bytes!("../../assets/fonts/voxel-tc.otf").to_vec()));
    app.insert_resource(crate::ui::UiFont(font));
    app.world_mut().spawn(Camera2d);
    app.add_systems(Update, |mut c: Commands, font: Res<crate::ui::UiFont>, mut q: Query<&mut Text, With<Busy>>, mut n: Local<u32>| {
        *n += 1;
        if *n == 3 {
            (0..4).for_each(|_| _ = c.spawn((Text::new(""), font.tf(13.0), Busy)));
        }
        q.iter_mut().for_each(|mut t| t.0 = format!("第 {} 天", *n));
    });
    app
}

/// 先畫 20 格暖身,再畫 60 格:圖多了幾張
fn pictures_added(app: &mut bevy::prelude::App) -> usize {
    use bevy::prelude::*;
    app.finish();
    app.cleanup();
    let mut run = |n| {
        (0..n).for_each(|_| app.update());
        app.world().resource::<Assets<Image>>().len()
    };
    let a = run(20);
    run(60).saturating_sub(a)
}

/// 1.6.0 的大錯:技能按鈕旁邊的按鍵用了字型裡沒有的空白,每一格又都重新排版,每次多留一張 1 MB 的圖集,玩兩分鐘顯示卡就滿了
#[test]
fn skill_bar_does_not_pile_up_pictures() {
    use bevy::prelude::*;
    #[derive(Resource, Default)]
    struct Redone(usize);
    let mut app = headless();
    app.insert_resource(crate::rpg::Rpg { job: Some(0), ..default() });
    app.insert_resource(crate::ui::Icons { skill: vec![Handle::default(); crate::rpg::SKILLS.len()], ..default() });
    app.init_resource::<crate::mobs::Health>().insert_resource(crate::ui::Inv::new(crate::items::Bag::default(), 0)).init_resource::<Redone>();
    app.add_systems(Startup, |mut c: Commands, font: Res<crate::ui::UiFont>| {
        c.spawn(Node::default()).with_children(|p| {
            crate::jobs::spawn_bar(p, &font);
            crate::jobs::spawn_skills(p, &font);
        });
    });
    app.add_systems(Update, crate::jobs::hud);
    app.add_systems(Last, |q: Query<(), (Changed<Text>, With<crate::jobs::HudText>)>, mut r: ResMut<Redone>| r.0 += q.iter().count());
    assert_eq!(pictures_added(&mut app), 0, "畫 60 格,圖不能變多");
    let fonts: std::collections::HashSet<u32> = app.world().resource::<bevy::text::FontAtlasSet>().keys().map(|k| k.id).collect();
    assert_eq!(fonts.len(), 1, "技能列的字都在遊戲的字型裡,不用跟系統借");
    let n = app.world().resource::<Redone>().0;
    let w = app.world_mut();
    let texts: Vec<String> = w.query_filtered::<&Text, With<crate::jobs::HudText>>().iter(w).map(|t| t.0.clone()).collect();
    assert!(texts.iter().any(|t| t == "Lv 1") && texts.iter().filter(|t| t.trim().chars().count() == 1).count() == 2, "等級和兩個按鍵都有寫:{texts:?}");
    assert!(n <= 2 * texts.len(), "內容沒變就不要重新排版:80 格改了 {n} 次");
}

/// 玩家自己打的名字有 emoji:字型是跟系統借的,每重新排版一次 Bevy 就多留一張圖集。沒有字在用的要丟掉,還在用的要留著
#[test]
fn borrowed_fonts_do_not_pile_up_pictures() {
    use bevy::prelude::*;
    #[derive(Component)]
    struct Name;
    let mut app = headless();
    app.add_systems(Startup, |mut c: Commands, font: Res<crate::ui::UiFont>| {
        c.spawn((Text::new("小明🎮"), font.tf(14.0), Name));
    });
    app.add_systems(Update, |mut q: Query<&mut Text, With<Name>>| q.iter_mut().for_each(|mut t| t.set_changed()));
    app.add_systems(Last, crate::ui::drop_old_glyphs);
    let more = pictures_added(&mut app);
    assert!(more <= 1, "畫 60 格,圖多了 {more} 張");
    let w = app.world_mut();
    let used: Vec<_> = w.query::<&bevy::text::TextLayoutInfo>().iter(w).flat_map(|i| i.glyphs.iter().map(|g| g.atlas_info.texture)).collect();
    assert!(used.len() > 3 && used.iter().all(|&id| w.resource::<Assets<Image>>().contains(id)), "畫面上的字用到的圖集都還在");
}

/// 無名神社:每張地圖都有地方蓋,離出生點 320–700 格;蓋好後從石階口走得到鏡子,不會動到別的東西
#[test]
fn nameless_shrine_can_be_walked_to() {
    use crate::nameless::{self, F};
    let (mut shore, mut n) = (0, 0);
    for k in 0..12u32 {
        let seed = if k == 0 { crate::SEED } else { k.wrapping_mul(0x9e37_79b9) };
        let g = terrain::Gen::new(seed);
        let s = g.nameless();
        let d = (s.x as f32).hypot(s.z as f32);
        assert!((310.0..720.0).contains(&d), "種子 {seed}:{d}");
        n += 1;
        shore += (s.end < nameless::WATER_END) as i32;
        // 蓋起來要讀 100 個區塊,挑幾張地圖蓋就好
        if k % 6 != 0 {
            continue;
        }
        let mut w = area(&g, s.x, s.z, nameless::REACH + 3);
        let old = area(&g, s.x, s.z, nameless::REACH + 3);
        let a = nameless::build(&mut w, &s);
        assert_eq!((a.r, w.get(a.a[0], a.a[1], a.a[2])), (crate::arena::SKY, ICE));
        // 本來的石頭、泥土都還在
        for (cp, c) in &old.chunks {
            for (i, &b) in c.blocks.iter().enumerate().filter(|x| matches!(*x.1, STONE | DIRT | SAND | GRASS)) {
                let (x, y, z) = Chunk::cell(i);
                assert_eq!(w.get(cp.0 * CW + x, y, cp.1 * CW + z), b, "種子 {seed}:蓋掉了地面");
            }
        }
        // 從石階口一格一格往上走到石台邊:每一步最多高一格,頭上兩格是空的
        let mut y = None;
        for u in (12..=s.end).rev() {
            let [x, z] = s.at(u, 0);
            let stand = |y: &i32| crate::block::solid(w.get(x, *y, z)) && !crate::block::solid(w.get(x, y + 1, z)) && !crate::block::solid(w.get(x, y + 2, z));
            // 從石階口那邊的地面開始
            let from = y.unwrap_or(F - (s.end - 15) / 2);
            let t = (from - 3..=from + 1).rev().find(stand);
            assert!(t.is_some(), "種子 {seed}:第 {u} 格走不上去(前一格 {y:?})");
            y = t;
        }
        assert_eq!(y, Some(F));
        // 神社、黑色鳥居、祠要放的那一格
        let [x, z] = s.at(-34, 2);
        assert_eq!(w.get(x, F + 2, z), BASALT);
        let p = s.stone();
        assert!(w.get(p[0], p[1], p[2]) == AIR && crate::block::solid(w.get(p[0], p[1] - 1, p[2])));
        println!("種子 {seed}:({}, {}) 石階 {} 格", s.x, s.z, s.end - 15);
    }
    println!("{n} 張地圖,{shore} 張的石階走得到岸上");
    assert!(shore * 10 >= n * 8, "大多要走得到岸上:{shore}/{n}");
}

/// 蓋過無名神社的世界要開得回來:它跟五座 Boss 石台記在同一份 arenas.txt,編號卻不是五個地區裡的
#[test]
fn a_world_with_the_nameless_shrine_opens_again() {
    use crate::arena::{self, Arena, SKY};
    use bevy::log::{tracing::subscriber::with_default, tracing_subscriber};
    let dir = temp_saves("reopen");
    let tg = terrain::Gen::new(SEED);
    let list = vec![Arena { r: 1, a: [400, 30, 0], w: arena::BIG }, Arena { r: SKY, a: [320, 48, 0], w: arena::SMALL }];
    save::save_text(&dir, "arenas.txt", &arena::to_text(&list)).unwrap();
    // 村民少了的世界會重放一次,順便把每座場地寫進紀錄(要有人收紀錄,名字才真的會去查)
    let log = tracing_subscriber::fmt().with_writer(std::io::sink).finish();
    let (_, _, got) = with_default(log, || crate::savegame::make_world(&dir, &tg, false));
    assert_eq!(got, list);
    let all = crate::sites::arena_targets(&tg);
    assert_eq!(crate::sites::plan(&tg, &got), [all[0], None, all[2], all[3], all[4]], "蓋好的那座不再蓋,別的照舊");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 影子:沒接到第七章不出來;四種職業各有自己的招,轉一圈砍站遠一點就砍不到;
/// 贏了第一次神社有名字、多一座祠,第二次只有經驗
#[test]
fn ecs_your_shadow_steps_out_of_the_mirror() {
    use crate::arena::{Arena, SKY};
    use crate::ui::Inv;
    use bevy::prelude::*;
    let mut w = game_world();
    let me = w.spawn(crate::Me { ready: true, ..someone(8.5, 11.0, 4.5) }).id();
    w.resource_mut::<crate::Story>().arenas = vec![Arena { r: SKY, a: [8, 12, 8], w: crate::arena::SMALL }];
    let dir = temp_saves("shadow");
    std::fs::create_dir_all(&dir).unwrap();
    w.resource_mut::<crate::Saves>().dir = dir.clone();
    w.resource_mut::<crate::mp::Net>().name = "小明".into();
    let touch = w.register_system(|mut g: crate::Game, mut inv: ResMut<Inv>, me: Single<&crate::Me>| {
        crate::shadow::touch(&mut g, &mut inv, &me);
        g.mobs.born.iter().find(|m| m.k == crate::shadow::KIND).map(|m| (m.job, m.home, m.mx))
    });
    assert_eq!(w.run_system(touch).unwrap(), None, "還沒接到第七章");
    w.resource_mut::<crate::village::Quests>().ch = 6;
    w.resource_mut::<crate::village::Quests>().accept("m6").unwrap();
    w.resource_mut::<crate::rpg::Rpg>().pick_job(2);
    let got = w.run_system(touch).unwrap().expect("影子出來了");
    assert_eq!((got.0, got.1), (2, Some(Arena { r: SKY, a: [8, 12, 8], w: crate::arena::SMALL })));
    assert_eq!(w.get::<crate::Me>(me).unwrap().body.pos, [8.5, 11.0, 4.5]);
    // 打贏
    let win = w.register_system(|mut inv: ResMut<Inv>, mut g: crate::Game| {
        let m = mobs::Mob::new(1, crate::shadow::KIND, 8.5, 11.0, 8.5);
        inv.toasts.clear();
        let had = g.drops.born.len();
        crate::act::give_loot(&mut g, &mut inv, [8.5, 11.0, 8.5], Out { boss_down: vec![m], ..Default::default() });
        (g.drops.born.len() - had, g.story.shrines.len(), g.story.boss_beaten >> SKY & 1, inv.notes.contains(&crate::prog::Ev::Boss(SKY)))
    });
    assert_eq!(w.run_system(win).unwrap(), (2, 1, 1, true));
    let s = w.resource::<crate::Story>().shrines[0].clone();
    assert_eq!((s.n.as_str(), s.p), ("小明神社", w.resource::<crate::Terrain>().0.nameless().stone()));
    assert_eq!(w.run_system(win).unwrap().0, 0, "第二次不掉東西");
    save::flush();
    assert_eq!(crate::shrine::from_text(&save::load_text(&dir, "shrines.txt").unwrap()), vec![s]);
    let _ = std::fs::remove_dir_all(&dir);
    // 存檔認得這一個位元
    assert_eq!(crate::savegame::world_from_text("w7\n127\n0 0 0 0 0\n0\n1\n0\n").0, 127);
    // 招式
    let fw = flat_world(3, 10);
    let e = env(&fw, false, false, &dark);
    for (job, near, far) in [(0u8, true, false), (1, true, true), (2, true, true), (3, false, false)] {
        for (dist, hit) in [(3.0f32, near), (5.0, far)] {
            let mut mm = Mobs::new(7);
            let mut m = mobs::Herd::alone(&mut mm);
            let i = m.add(crate::shadow::KIND, [8.5, 11.0, 8.5 + dist]);
            m.list[i].job = job;
            (m.list[i].sc, m.list[i].ck) = (0.0, 99.0);
            let (mut me, mut hp) = (Player::new([8.5, 11.0, 8.5]), Health::with_hp(200, 200));
            let mut ghosts = 0;
            for _ in 0..60 {
                m.tick(&e, &mut me, &mut hp, 0.02, &mut Out::default());
                me.pos = [8.5, 11.0, 8.5];
                (m.list[0].sc, m.list[0].ck) = (9.0, 99.0);
                ghosts = ghosts.max(m.list.iter().filter(|q| q.kind().n == "幽靈").count());
                // 只看招式:其他的先拿走
                m.list.iter_mut().filter(|q| q.k != crate::shadow::KIND).for_each(|q| q.ck = 99.0);
            }
            assert_eq!(hp.hp < 200, hit, "職業 {job},離 {dist} 格,剩 {}", hp.hp);
            assert_eq!(ghosts > 0, job == 3, "式神使的影子叫幽靈");
        }
    }
}

/// 契約符:沒受傷的三張、剩一半的兩張、快倒的一張;不會把牠打死
#[test]
fn pact_needs_three_at_most() {
    for k in mobs::normals() {
        for lv in [0.7f32, 1.0, 1.5] {
            let mx = (mobs::KINDS[k].hp as f32 * lv).round() as i32;
            for hp in 1..=mx {
                let (mut h, mut n, mut said) = (hp, 0, None);
                loop {
                    let (left_hp, left) = crate::band::stick(h, mx);
                    n += 1;
                    assert!(left_hp > 0, "{} {hp}/{mx}", mobs::KINDS[k].n);
                    if let Some(s) = said {
                        assert_eq!(left, s - 1, "說還要 {s} 張 {hp}/{mx}");
                    }
                    if left == 0 {
                        break;
                    }
                    (h, said) = (left_hp, Some(left));
                }
                assert!(n <= 3 && (hp < mx || n == 3) && (hp * 3 > mx || n == 1), "{hp}/{mx} 用了 {n} 張");
            }
        }
    }
    use crate::band::Band;
    use crate::parade::Parade::{No, Now, Tonight};
    let b = Band::from_text("37 5");
    assert_eq!((b.n(), b.lead, Band::from_text(&b.to_text())), (3, 5, b.clone()));
    assert_eq!((b.out(0.5, No), b.out(0.6, Tonight), b.out(0.9, No), b.out(0.9, Now)), (vec![], vec![], vec![5], vec![5, 0, 2]));
    // 壞掉的存檔:帶的那隻沒收服過就換一隻;一隻都沒有就沒人出來
    assert_eq!(Band::from_text("6 9").lead, 1);
    assert!(Band::from_text("x").out(0.9, Now).is_empty() && Band::from_text("4294967295 3").n() == 12);
    assert!((0..crate::band::all()).all(|s| crate::band::slot(crate::band::kind(s)) == Some(s)));
}

/// 貼符收服一隻,天黑牠出來;百鬼夜行那晚全部排在後面走,幫你打怪;天亮就回去
#[test]
fn ecs_your_own_parade_follows_you() {
    use crate::parade::Parade;
    use crate::ui::Inv;
    use bevy::prelude::*;
    let mut w = game_world();
    w.insert_resource(flat_world(6, 10));
    let me = w.spawn(crate::Me { ready: true, ..someone(8.5, 11.0, 4.5) }).id();
    let dir = temp_saves("band");
    w.resource_mut::<crate::Saves>().dir = dir;
    w.resource_mut::<Inv>().bag.s[0] = crate::items::Slot::new(crate::items::PACT, 5);
    // 面前一隻赤鬼、背後一隻 Boss
    let near = w.register_system(|mut g: crate::Game| {
        g.herd().add(0, [8.5, 11.0, 6.5]);
        g.herd().add(9, [8.5, 11.0, 2.5]);
    });
    w.run_system(near).unwrap();
    let stick = w.register_system(|In(z): In<f32>, mut g: crate::Game, mut inv: ResMut<Inv>, me: Single<&crate::Me>| crate::band::pact(&mut g, &mut inv, me.body.pos, [0.0, 0.0, z]));
    let left = |w: &World| w.resource::<Inv>().bag.count(crate::items::PACT);
    assert!(w.run_system_with(stick, -1.0).unwrap());
    assert_eq!((left(&w), w.resource::<crate::band::Band>().got), (5, 0), "Boss 不收,符還在");
    for n in [4, 3, 2] {
        assert_eq!(w.resource::<crate::band::Band>().got, 0);
        assert!(w.run_system_with(stick, 1.0).unwrap());
        assert_eq!(left(&w), n);
    }
    assert_eq!(w.resource::<crate::band::Band>().got, 1);
    assert!(!w.run_system_with(stick, 1.0).unwrap(), "牠不在那裡了");
    // 一種一隻
    w.run_system(near).unwrap();
    w.run_system_with(stick, 1.0).unwrap();
    assert_eq!((left(&w), w.resource::<crate::band::Band>().got), (2, 1));
    w.resource_mut::<Mobs>().clear();
    let out = w.register_system(|g: crate::Game| {
        let mut v: Vec<(usize, usize, [f32; 3])> = g.mobs.all_allies(&g.ally_q).map(|a| (a.row, a.k - mobs::ALLY_KINDS.len(), [a.x, a.y, a.z])).collect();
        v.sort_by_key(|a| a.0);
        v
    });
    let tick = w.register_system(crate::band::tick);
    let night = |w: &mut World, tod: f32, p: Parade, n: usize| {
        (w.resource_mut::<crate::Clock>().tod, w.resource_mut::<crate::Clock>().parade) = (tod, p);
        for _ in 0..n {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(400));
            w.run_system(tick).unwrap();
        }
    };
    night(&mut w, 0.5, Parade::No, 3);
    assert!(w.run_system(out).unwrap().is_empty(), "白天不出來");
    night(&mut w, 0.9, Parade::No, 3);
    assert_eq!(w.run_system(out).unwrap().iter().map(|a| a.1).collect::<Vec<_>>(), [0]);
    // 12 種都有,帶第 5 格的
    *w.resource_mut::<crate::band::Band>() = crate::band::Band::from_text("4095 5");
    night(&mut w, 0.9, Parade::No, 3);
    assert_eq!(w.run_system(out).unwrap().iter().map(|a| a.1).collect::<Vec<_>>(), [5], "換一隻");
    night(&mut w, 0.9, Parade::Now, 14);
    let all = w.run_system(out).unwrap();
    assert_eq!(all.iter().map(|a| a.0).collect::<Vec<_>>(), (0..12).collect::<Vec<_>>());
    assert_eq!((all[0].1, all[1].1, all[9].1, all[11].1), (5, 0, 14, 16));
    // 往前走 24 格:排成一列跟在後面
    let walk = w.register_system(|In(z): In<f32>, mut g: crate::Game, mut me: Single<&mut crate::Me>| {
        me.body.pos[2] = z;
        let fw = flat_world(6, 10);
        let e = env(&fw, true, false, &dark);
        let mut hp = Health::default();
        let mut out = Out::default();
        g.herd().tick(&e, &mut me.body, &mut hp, 1.0 / 30.0, &mut out);
        out.killed.len()
    });
    for i in 0..180 {
        w.run_system_with(walk, 4.5 + i as f32 * 4.0 / 30.0).unwrap();
    }
    let z = w.get::<crate::Me>(me).unwrap().body.pos[2];
    let line = w.run_system(out).unwrap();
    for (row, _, p) in &line {
        let want = z - 1.8 - *row as f32 * crate::band::GAP;
        assert!((p[2] - want).abs() < 2.4 && (p[0] - 8.5).abs() < 0.8, "第 {row} 個在 {p:?},應該在 z {want}");
    }
    assert!(line.windows(2).all(|v| (0.6..2.2).contains(&(v[0].2[2] - v[1].2[2]))), "一個跟一個 {line:?}");
    // 前面來了一隻火車:大家一起上
    let foe = w.register_system(|mut g: crate::Game, me: Single<&crate::Me>| {
        let p = me.body.pos;
        g.herd().add(7, [p[0], p[1], p[2] + 3.0]);
    });
    w.run_system(foe).unwrap();
    let won = (0..240).any(|_| w.run_system_with(walk, z).unwrap() > 0);
    assert!(won, "8 秒內打倒");
    // 天亮
    night(&mut w, 0.3, Parade::No, 1);
    assert!(w.run_system(out).unwrap().is_empty());
}

/// 平地上一棟藍圖蓋的(沒有家具),放一張被褥:回傳枕頭那格
fn house_with_bed(w: &mut World, lot: &crate::build::Lot) -> [i32; 3] {
    use crate::build;
    build::apply_plan(w, &build::build_plan(lot.k, lot.x, lot.y, lot.z, lot.r));
    let bed = build::cells_of(lot).into_iter().filter(|c| is_bed(c.3)).take(2).collect::<Vec<_>>();
    for &(x, y, z, b) in &bed {
        w.set(x, y, z, b);
    }
    let p = bed.iter().find(|c| c.3 == BED).unwrap();
    [p.0, p.1, p.2]
}

/// 把一棟的燈都拆掉,回傳原本在哪、是什麼
fn no_lamps(w: &mut World, lot: &crate::build::Lot) -> Vec<([i32; 3], u8)> {
    let v: Vec<_> = crate::build::cells_of(lot).into_iter().map(|c| ([c.0, c.1, c.2], c.3)).filter(|c| crate::block::emit(c.1) > 0).collect();
    for (c, _) in &v {
        w.set(c[0], c[1], c[2], AIR);
    }
    v
}

/// 有人住的三種藍圖,轉四個方向:放床就能住;少了燈、門、牆會說少了什麼
#[test]
fn a_bed_and_a_lamp_make_a_home() {
    use crate::{build, lodge};
    for k in [build::HOUSE, build::HALL, build::TOWER] {
        for r in 0..4 {
            let mut w = flat_world(3, 10);
            let lot = build::Lot { k, x: 8, y: 11, z: 8, r };
            let bed = house_with_bed(&mut w, &lot);
            let d = build::rooms(k).unwrap().door;
            let foot = lodge::foot(&w, bed);
            assert!(is_bed_foot(w.get(foot[0], foot[1], foot[2])), "{k} {r}");
            // 藍圖本來就有燈,放床就好;燈全拆了才缺
            assert_eq!(lodge::ready(&w, bed), Ok(()), "{k} 轉 {r}");
            let lamps = no_lamps(&mut w, &lot);
            assert_eq!(lodge::ready(&w, bed), Err("還缺一盞燈"), "{k} 轉 {r}");
            for (c, b) in lamps {
                w.set(c[0], c[1], c[2], b);
            }
            let way = lodge::way(&w, bed).unwrap();
            if k == build::HOUSE {
                assert_eq!(way.0, lot.at(d[0], d[1], d[2]));
            }
            // 門封起來、牆拆一格、床移到外面
            for y in 0..2 {
                w.set(way.0[0], way.0[1] + y, way.0[2], PLASTER);
            }
            if k == build::HOUSE {
                assert_eq!(lodge::ready(&w, bed), Err("還缺一扇通到外面的門"));
            }
            w.set(way.0[0], way.0[1] + 1, way.0[2], AIR);
            assert!(lodge::ready(&w, bed).unwrap_err().contains("四面有牆"), "{k} {r}");
            w.set(30, 11, 30, BED);
            assert!(lodge::ready(&w, [30, 11, 30]).is_err());
        }
    }
    // 自己動手蓋的小屋:5 × 5,一扇門
    let mut w = flat_world(3, 10);
    for (x, z) in (0..5).flat_map(|x| (0..5).map(move |z| (x, z))) {
        let wall = x % 4 == 0 || z % 4 == 0;
        for y in 11..14 {
            w.set(x, y, z, if wall { PLANK } else { AIR });
        }
        w.set(x, 14, z, SLAB_WOOD);
    }
    (w.set(2, 11, 0, door_id(false, false, false)), w.set(2, 12, 0, door_id(false, false, true)));
    (w.set(1, 11, 2, BED_FOOT0 + 1), w.set(1, 11, 3, BED), w.set(3, 11, 3, LANTERN));
    assert_eq!(lodge::ready(&w, [1, 11, 3]), Ok(()));
    assert_eq!(lodge::way(&w, [1, 11, 3]), Some(([2, 11, 0], [2, 11, 1], [2, 11, -1])));
    w.set(3, 14, 3, AIR);
    assert!(lodge::ready(&w, [1, 11, 3]).unwrap_err().contains("屋頂"));
}

/// 放床:隔天早上有人搬進來;睡過的是自己的;床拆了就搬走;後面的人不會換成別人
#[test]
fn ecs_someone_moves_into_your_house() {
    use crate::build::{self, Lot};
    use crate::lodge::{GONE, LODGE, SPARE};
    use bevy::prelude::*;
    let mut w = game_world();
    let mut land = flat_world(5, 10);
    let lots = [Lot { k: build::HOUSE, x: 8, y: 11, z: 8, r: 0 }, Lot { k: build::HOUSE, x: 8, y: 11, z: 40, r: 1 }, Lot { k: build::HOUSE, x: -30, y: 11, z: 8, r: 2 }];
    let beds = lots.map(|l| house_with_bed(&mut land, &l));
    // 村子房子裡的床不算
    let town = Lot { k: build::HOUSE, x: 50, y: 11, z: 50, r: 0 };
    build::raise(&mut land, &town, SEED);
    w.insert_resource(land);
    let dir = temp_saves("lodge");
    std::fs::create_dir_all(&dir).unwrap();
    w.resource_mut::<crate::Saves>().dir = dir.clone();
    w.resource_mut::<crate::Story>().homes = vec![town];
    let tick = w.register_system(crate::lodge::tick);
    let go = |w: &mut World, day: u32, tod: f32| {
        (w.resource_mut::<crate::Clock>().day, w.resource_mut::<crate::Clock>().tod) = (day, tod);
        w.resource_mut::<Time>().advance_by(std::time::Duration::from_secs(2));
        w.run_system(tick).unwrap();
        w.resource::<crate::Story>().homes.iter().skip(1).map(|l| l.k).collect::<Vec<_>>()
    };
    use bevy::ecs::world::World;
    assert_eq!(go(&mut w, 3, 0.5), [SPARE; 3], "剛放下");
    // 第二張床自己睡過(點腳那頭也算)
    let mine = w.register_system(move |world: Res<crate::world::World>, mut story: ResMut<crate::Story>| {
        let f = crate::lodge::foot(&world, beds[1]);
        crate::lodge::mine(&world, &mut story, f);
    });
    w.run_system(mine).unwrap();
    assert_eq!(go(&mut w, 3, 0.9), [SPARE, GONE, SPARE]);
    assert_eq!(go(&mut w, 4, 0.1), [SPARE, GONE, SPARE], "天還沒亮");
    // 第三間的燈壞了:等修好那天才來
    no_lamps(&mut w.resource_mut::<crate::world::World>(), &lots[2]);
    assert_eq!(go(&mut w, 4, 0.3), [LODGE, GONE, SPARE]);
    let name = |w: &World, h: usize| crate::folk::who(w.resource::<crate::Terrain>().0.seed, &w.resource::<crate::Story>().homes, h * 2).map(|q| q.n);
    let tip = |w: &World, b: [i32; 3]| crate::lodge::tip(w.resource::<crate::world::World>(), &w.resource::<crate::Story>().homes, w.resource::<crate::Terrain>().0.seed, b);
    assert_eq!(tip(&w, beds[0]), Some(format!("{}的床", name(&w, 1).unwrap())));
    assert_eq!((tip(&w, beds[1]), tip(&w, beds[2]).unwrap().contains("還缺一盞燈")), (None, true));
    let c = lots[2].at(5, 1, 4);
    w.resource_mut::<crate::world::World>().set(c[0], c[1], c[2], LANTERN);
    assert_eq!(go(&mut w, 5, 0.5), [LODGE, GONE, LODGE]);
    let third = name(&w, 3).unwrap();
    assert_ne!(name(&w, 1).unwrap(), third);
    // 存檔
    save::flush();
    assert_eq!(build::lots_from(&save::load_text(&dir, "homes.txt").unwrap()), w.resource::<crate::Story>().homes);
    // 床拆了
    let b = beds[0];
    w.resource_mut::<crate::world::World>().set(b[0], b[1], b[2], AIR);
    assert_eq!(go(&mut w, 5, 0.6), [GONE, GONE, LODGE]);
    assert_eq!((name(&w, 1), name(&w, 3)), (None, Some(third)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 搬來的人在自己蓋的房子裡過一天:白天出門、晚上睡在那張床上、門會關;十二個人都不一樣、都有話說
#[test]
fn a_lodger_lives_in_the_house() {
    use crate::build::{self, Lot};
    use crate::folk::{self, Folks, Town};
    use crate::lodge::LODGE;
    for k in [build::HOUSE, build::HALL, build::TOWER] {
        let mut w = flat_world(5, 10);
        for (x, z) in (-60..60).flat_map(|x| (-60..60).map(move |z| (x, z))) {
            w.set(x, 10, z, GRASS);
        }
        let house = Lot { k, x: 8, y: 11, z: 8, r: 1 };
        let bed = house_with_bed(&mut w, &house);
        let homes = [Lot { k: LODGE, x: bed[0], y: bed[1], z: bed[2], r: 0 }];
        let mut f = Folks::default();
        let dry = |_: i32, _: i32| false;
        let people = [[0.5, 60.0, 0.5]];
        let (mut tod, mut out, mut doors) = (0.2f32, 0, Vec::new());
        while tod < 0.97 {
            let t = Town { seed: SEED, homes: &homes, squares: &[], tod, fest: false, wet: &dry, people: &people, eyes: &[], block: &[], talk: &[], work: None };
            f.tick(&mut w, &t, 0.1, &mut doors);
            out += ((0.4..0.7).contains(&tod) && f.list.iter().any(|d| (d.p[0] - bed[0] as f32).hypot(d.p[2] - bed[2] as f32) > 6.0)) as i32;
            tod += 0.1 / 1440.0;
        }
        let d = f.list.first().expect("有一個人");
        assert!(d.sit && [d.p[0].floor() as i32, d.p[2].floor() as i32] == [bed[0], bed[2]], "{k}:睡在自己的床上 {d:?}");
        assert!(out > 1500 && doors.len() >= 2, "{k}:白天出門 {out} 步,門開關 {} 次", doors.len());
        assert!(doors.iter().all(|c| !door_open(w.get(c[0], c[1], c[2]))), "{k}:門關好了");
    }
    // 十二個人
    let homes = vec![Lot { k: LODGE, x: 0, y: 11, z: 0, r: 0 }; 13];
    let all: Vec<folk::Who> = (0..13).map(|h| folk::who(5, &homes, h * 2).unwrap()).collect();
    let names: std::collections::HashSet<&str> = all.iter().map(|q| q.n).collect();
    assert_eq!((names.len(), all[12].n), (12, all[0].n));
    assert!(folk::who(5, &homes, 1).is_none());
    for (h, q) in all.iter().enumerate() {
        let mut said = std::collections::HashSet::new();
        for day in 1..60 {
            if let folk::Deal::Gift(id, n, _) | folk::Deal::Want { extra: (id, n), .. } = folk::deal(q.job, h * 2, 5, day, day == 1, &[]) {
                assert!(crate::items::exists(id) && n > 0);
            }
            said.insert(folk::talk(&crate::village::Quests::default(), q, h * 2, 5, day, day, folk::Mood::Out, true, false, &[], &|_| 0).0);
        }
        assert_eq!(said.len(), 5, "{}", q.n);
    }
}

/// 石台蓋好之後(預定的位置就清掉了),旁邊一樣不會冒出村子和地城
#[test]
fn nothing_grows_next_to_a_built_arena() {
    use crate::sites::{self, Kind};
    let (mut bad, done) = (0, Default::default());
    for s in 0..40u32 {
        let g = terrain::Gen::new((s + 1).wrapping_mul(0x9e37_79b9));
        for [x, z] in sites::arena_targets(&g).into_iter().flatten() {
            let who = [[x as f32, 40.0, z as f32]];
            let hit = |built: &[[i32; 2]]| {
                sites::next(&done, g.seed, &[None; 5], built, &who, crate::VIEW, 0.0)
                    .filter(|s| matches!(s.kind, Kind::Village | Kind::Dungeon))
                    .is_some_and(|s| ((s.x - x) as f32).hypot((s.z - z) as f32) < 150.0)
            };
            bad += hit(&[]) as u32;
            assert!(!hit(&[[x, z]]), "{} 的石台旁邊 {x} {z}", g.seed);
        }
    }
    println!("不看蓋好的石台的話:200 座裡有 {bad} 座旁邊 150 格內會冒出村子或地城");
    assert!(bad > 0);
}

/// 六隻的出場:還沒現身的時候不畫;整段動作不會跳(每一幀移動的距離有上限);落地的時候剛好在牠真正的位置、正面對著你
#[test]
fn entrances_land_where_the_boss_really_is() {
    use crate::entrance::*;
    use bevy::math::{Quat, Vec3, Vec3Swizzles};
    for w in [crate::arena::SMALL, crate::arena::BIG] {
        let set = Set { c: Vec3::new(100.5, 30.0, -40.5), land: Vec3::new(104.0, 30.0, -34.0), w: w as f32, yaw: 2.3 };
        for reg in 0..6 {
            assert!(place(reg, RISE - 0.01, &set).is_none(), "{reg}");
            let (mut was, mut top): (Option<Vec3>, f32) = (None, 0.0);
            for i in 0..=((FULL - RISE) * 60.0) as i32 {
                let t = RISE + i as f32 / 60.0;
                let (p, yaw, q) = place(reg, t, &set).unwrap();
                assert!(p.is_finite() && yaw.is_finite() && q.is_normalized(), "{reg} {t}");
                assert!((p - set.c).xz().length() < set.w && p.y > set.c.y - 8.0 && p.y < set.c.y + 20.0, "{reg} {t} {p}");
                if let Some(b) = was {
                    top = top.max(p.distance(b) * 60.0);
                }
                was = Some(p);
                if t >= HIT {
                    let turned = crate::mobs::wrap(yaw - set.yaw).abs();
                    assert!(p.distance(set.land) < 0.1 && turned < 0.01 && q.angle_between(Quat::IDENTITY) < 0.01, "{reg} {t}:{p} {turned}");
                }
            }
            println!("{reg} 區(半徑 {w}):最快每秒 {top:.0} 格");
            assert!(top < 70.0, "{reg} 跳了一下:每秒 {top}");
        }
    }
    // 短的只演落地前後
    const { assert!(FULL - SHORT > DIVE && FULL - SHORT < HIT) };
    // 血條:落地之後才出來,最後填滿
    assert!(bar(FULL).is_none() && bar(FULL - HIT).is_none() && bar(0.0) == Some(1.0));
}

/// 其他世界:清單讀得出玩到哪、最近玩的在前面;點一個就換過去,原本的留著;換來換去一個都不少
#[test]
fn other_worlds_are_listed_and_swapped() {
    use crate::savegame::{kept, swap_in};
    use crate::title::{self, Btn, Stage};
    use bevy::prelude::*;
    let top = temp_saves("worlds");
    let make = |d: &str, day: u32, lv: u32, boss: u8, ago: u64| {
        let d = top.join(d);
        save::save_text(&d, "player.txt", &format!("0 40 0 0 0 0 {day} 0.4 0 20")).unwrap();
        save::save_text(&d, "rpg.txt", &format!("job {}\nlv {lv}\n", crate::rpg::JOBS[0].key)).unwrap();
        save::save_text(&d, "world.txt", &format!("w7\n{boss}\n")).unwrap();
        save::save_text(&d, "npcs.txt", "x").unwrap();
        save::save_text(&d, "squares.txt", "x").unwrap();
        let f = std::fs::File::options().write(true).open(d.join("player.txt")).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_766_880_000 - ago)).unwrap();
    };
    make("main", 3, 2, 0, 0);
    make("main-old-1", 40, 21, 0b10110, 9000);
    make("main-old-2", 7, 5, 1, 60);
    std::fs::remove_file(top.join("main-old-1/squares.txt")).unwrap();
    // 清單以外的東西不算
    std::fs::create_dir_all(top.join("backup")).unwrap();
    std::fs::write(top.join("main-old-9"), "檔案").unwrap();
    std::fs::create_dir_all(top.join("main-old-3")).unwrap(); // 空的、什麼都讀不到也不能當掉
    let l = kept(&top);
    let days: Vec<u32> = l.iter().map(|k| k.day).collect();
    assert_eq!((days, l[0].boss, l[1].boss, l[0].before, l[1].before), (vec![7, 40, 1], 1, 3, false, true));
    let job = crate::rpg::JOBS[0].n;
    assert_eq!(title::line(&l[1]), format!("第 40 天 · Lv 21 {job} · 打倒 3 隻 Boss · 重蓋村子之前 · 12/28 05:30"));
    title::line(&l[2]);

    // 主畫面:打開清單、按 Esc 關掉、再打開、點第一個
    let (mut w, _) = title_world();
    w.resource_mut::<crate::Saves>().dir = top.join("main");
    let tick = w.register_system(title::tick);
    w.run_system(tick).unwrap();
    let find = |w: &mut bevy::ecs::world::World, b: Btn| w.query::<(Entity, &Btn)>().iter(w).find(|x| *x.1 == b).map(|x| x.0);
    let click = |w: &mut bevy::ecs::world::World, b: Btn| {
        let e = find(w, b).unwrap();
        let p = Vec2::new(300.0, 300.0);
        w.entity_mut(e).insert((ComputedNode { size: Vec2::new(280.0, 52.0), ..default() }, UiGlobalTransform::from_translation(p)));
        w.query::<&mut Window>().single_mut(w).unwrap().set_physical_cursor_position(Some(p.as_dvec2()));
        for down in [true, false] {
            let mut m = w.resource_mut::<ButtonInput<MouseButton>>();
            m.clear();
            if down { m.press(MouseButton::Left) } else { m.release(MouseButton::Left) }
            w.run_system(tick).unwrap();
        }
        w.resource_mut::<ButtonInput<MouseButton>>().clear();
        if let Ok(mut e) = w.get_entity_mut(e) {
            e.remove::<ComputedNode>();
            e.insert(ComputedNode::default());
        }
    };
    let key = |w: &mut bevy::ecs::world::World, k: KeyCode| {
        w.resource_mut::<ButtonInput<KeyCode>>().press(k);
        w.run_system(tick).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    };
    let shown = |w: &mut bevy::ecs::world::World| w.query_filtered::<&Node, With<title::List>>().single(w).unwrap().display == Display::Flex;
    click(&mut w, Btn::Worlds);
    assert!(shown(&mut w) && find(&mut w, Btn::Pick(2)).is_some() && find(&mut w, Btn::More).is_none());
    key(&mut w, KeyCode::Enter);
    assert_eq!(*w.resource::<Stage>(), Stage::Title, "清單開著時 Enter 不會進遊戲");
    key(&mut w, KeyCode::Escape);
    assert!(!shown(&mut w));
    click(&mut w, Btn::Worlds);
    click(&mut w, Btn::Pick(1));
    assert_eq!(w.resource::<crate::Saves>().other, Some(top.join("main-old-1")));

    // 換過去再換回來
    let main = top.join("main");
    let day = || save::load_player(&main).unwrap()[6] as u32;
    let old = swap_in(&top.join("main-old-1"), &main).unwrap().unwrap();
    assert_eq!((day(), kept(&top).len()), (40, 3));
    swap_in(&old, &main).unwrap();
    assert_eq!((day(), kept(&top).len()), (3, 3));
    // 換不過去(被刪掉了):原本的還在
    assert!(swap_in(&top.join("main-old-77"), &main).is_err());
    assert_eq!((day(), kept(&top).len()), (3, 3));
}

/// Boss 戰的曲子:七首都排得出來,音都在鋼琴上,一輪接一輪沒有接縫,發怒的比較快;大小聲差不多,不會破音
#[test]
fn boss_tunes_loop_and_get_faster_when_enraged() {
    use crate::{sound, tune};
    let p = sound::Piano::best();
    let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
    let mut loud = vec![];
    for k in 0..7 {
        let [a, b] = [false, true].map(|r| tune::score(k, r));
        for (v, secs) in [&a, &b] {
            assert!((18.0..36.0).contains(secs), "{k}:一輪 {secs} 秒");
            assert!(v.iter().all(|x| (20..=108).contains(&x.m) && x.t >= 0.0 && x.t < *secs && x.hold > 0.0), "{k}");
        }
        assert!(b.1 < a.1 * 0.9);
        for r in [false, true] {
            let t0 = std::time::Instant::now();
            let v = tune::render(&p, k, r);
            let took = t0.elapsed().as_secs_f32();
            assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 0.43));
            // 接縫:頭尾差的不比中間平常的起伏大
            let jump = (v[0] - v[v.len() - 1]).abs();
            let most = v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            println!("{k} 發怒 {r}:{:.1} 秒,平均大小 {:.3},接縫 {jump:.4}(最大起伏 {most:.4}),排了 {took:.2} 秒", v.len() as f32 / sound::SR, rms(&v));
            assert!(jump <= most);
            loud.push(rms(&v));
        }
    }
    let (lo, hi) = loud.iter().fold((9.0f32, 0.0f32), |(l, h), &x| (l.min(x), h.max(x)));
    assert!(hi < lo * 2.2, "最大聲 {hi} 最小聲 {lo}");
}

/// Boss 來了才排曲子,落地後開始播,發怒換一首,牠不見了就淡出、把排好的丟掉
#[test]
fn ecs_boss_tune_follows_the_fight() {
    use crate::tune::{self, Track, Tune};
    use bevy::prelude::*;
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let (mut w, _) = title_world();
    w.init_resource::<Tune>();
    w.insert_resource(Assets::<crate::sfx::Pcm>::default());
    w.insert_resource(crate::mobs::Health::default());
    let tick = w.register_system(tune::tick);
    let run = |w: &mut bevy::ecs::world::World, secs: f32| {
        for _ in 0..(secs / 0.05) as usize {
            w.resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_millis(50));
            w.run_system(tick).unwrap();
        }
        w.query::<&Track>().iter(w).count()
    };
    assert_eq!(run(&mut w, 1.0), 0);
    let mut boss = crate::mobs::Mob::new(1, crate::mobs::Mobs::boss_kind(2), 12.0, 11.0, 8.0);
    boss.en = 2.0;
    let e = w.spawn(boss).id();
    // 等背景排好:出場還沒演完,不會先播
    let t0 = std::time::Instant::now();
    while w.resource::<Assets<crate::sfx::Pcm>>().is_empty() {
        assert_eq!(run(&mut w, 0.05), 0);
        assert!(t0.elapsed().as_secs() < 20, "排不出來");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(run(&mut w, 1.0), 0);
    w.get_mut::<crate::mobs::Mob>(e).unwrap().en = 0.0;
    assert_eq!(run(&mut w, 1.0), 1);
    w.get_mut::<crate::mobs::Mob>(e).unwrap().rg = true;
    assert_eq!(run(&mut w, 0.2), 2, "兩首交叉淡入淡出");
    assert_eq!(run(&mut w, 2.0), 1);
    w.despawn(e);
    assert_eq!(run(&mut w, 0.5), 1, "慢慢淡出");
    assert_eq!(run(&mut w, 2.0), 0);
    assert!(w.resource::<Assets<crate::sfx::Pcm>>().len() <= 2);
}

/// 主線第八章:村子被打壞,村民重蓋。只拆原本的牆和屋頂,玩家改過的、放的、箱子、門、被褥都不動;補好以後一格不差
#[test]
fn the_village_is_broken_and_mended() {
    use crate::ruin::{self, Ruin};
    for seed in [SEED, 7, 99] {
        let (mut w, homes, _) = village_of(seed);
        let house = *homes.iter().find(|l| l.k == crate::build::HOUSE).unwrap();
        // 玩家在外牆上貼一支火把、把一格牆換成玻璃
        let wall = crate::build::cells_of(&house).into_iter().map(|c| [c.0, c.1, c.2]).filter(|c| c[1] == house.y + 2 && solid(w.get(c[0], c[1], c[2])) && !is_door(w.get(c[0], c[1], c[2]))).collect::<Vec<_>>();
        let (hung, stuck) = wall.iter().copied().find_map(|c| [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().map(|o| [c[0] + o[0], c[1], c[2] + o[1]]).find(|q| w.get(q[0], q[1], q[2]) == AIR).map(|q| (q, c))).unwrap();
        w.set(hung[0], hung[1], hung[2], TORCH);
        let mine = wall.iter().copied().find(|c| *c != stuck).unwrap();
        w.set(mine[0], mine[1], mine[2], GLASS);
        let all = |w: &World| -> Vec<u8> { (-60..=60).flat_map(|x| (-60..=60).flat_map(move |z| (0..CH).map(move |y| (x, y, z)))).map(|(x, y, z)| w.get(x, y, z)).collect() };
        let before = all(&w);
        let mut r = Ruin::default();
        let mut gone = vec![];
        for _ in 0..30 {
            for l in &homes {
                let c = l.at(5, 3, 3);
                gone.extend(ruin::hit(&mut w, &mut r, &homes, None, c.map(|v| v as f32), 9.0, 60));
            }
        }
        assert!(gone.len() > 300, "種子 {seed}:只拆了 {}", gone.len());
        assert!(gone.iter().all(|(c, b)| *c != stuck && *c != mine && !is_door(*b) && !is_bed(*b) && !is_chest(*b)));
        assert_eq!((w.get(hung[0], hung[1], hung[2]), w.get(mine[0], mine[1], mine[2])), (TORCH, GLASS));
        // 每一棟最多壞掉不到一半
        for l in homes.iter().filter(|l| crate::build::rooms(l.k).is_some()) {
            let cells = crate::build::cells_of(l);
            let left = cells.iter().filter(|c| c.3 != AIR && w.get(c.0, c.1, c.2) != AIR).count();
            assert!(left * 2 > cells.iter().filter(|c| c.3 != AIR).count());
        }
        // 存檔讀回來一樣;玩家在破洞放了東西、有人站在洞裡
        let text: String = r.list.iter().map(|(c, b)| format!("{} {} {} {b}\n", c[0], c[1], c[2])).collect();
        let mut r = Ruin::load(Some(text + "1 2 x\n0 999 0 5\n"));
        assert_eq!(r.list.len(), gone.len());
        let (put, there) = (gone[0].0, gone[1].0);
        w.set(put[0], put[1], put[2], GLASS);
        let mut left = 40;
        let mut done = false;
        for i in 0..20_000 {
            let stand = i < 9000;
            let (p, end) = ruin::mend(&mut w, &mut r, &homes, None, 0.1, &|c| stand && c == there);
            if stand && !p.is_empty() {
                assert_eq!(w.get(there[0], there[1], there[2]), AIR, "有人站著不能蓋上去");
            }
            // 補到一半關掉重開:從清單接著補
            left -= 1;
            if left == 0 {
                let text: String = r.list.iter().map(|(c, b)| format!("{} {} {} {b}\n", c[0], c[1], c[2])).collect();
                r = Ruin::load(Some(text));
            }
            if end {
                done = true;
                assert!(!stand);
                break;
            }
        }
        assert!(done && !r.busy(), "種子 {seed}:沒有補完");
        assert_eq!(w.get(put[0], put[1], put[2]), GLASS, "玩家放的留著");
        w.set(put[0], put[1], put[2], gone[0].1);
        assert!(before == all(&w), "種子 {seed}:補好跟原本不一樣");
    }
}

/// 無臉:接到第八章、晚上、有人在村子裡才來;一個人也打得完三波;天亮、和平模式就散掉
#[test]
fn ecs_the_faceless_come_at_night() {
    use crate::faceless::{self, KIND, LEAD, WALK};
    use bevy::prelude::*;
    let (vw, homes, sq) = village_of(SEED);
    let mut w = game_world();
    w.insert_resource(vw);
    let q = sq[0];
    {
        let mut s = w.resource_mut::<crate::Story>();
        (s.homes, s.squares) = (homes, sq.to_vec());
        s.arenas = vec![crate::arena::Arena { r: crate::arena::SKY, a: [900, 40, 900], w: crate::arena::SMALL }];
    }
    let dir = temp_saves("faceless");
    w.resource_mut::<crate::Saves>().dir = dir.clone();
    w.resource_mut::<crate::Clock>().tod = 0.95;
    w.spawn(crate::Me { ready: true, ..someone(q.x as f32 + 0.5, q.y as f32, q.z as f32 + 0.5) });
    let tick = w.register_system(faceless::tick);
    let kill = w.register_system(|h: In<usize>, mut g: crate::Game, mut inv: ResMut<crate::ui::Inv>| {
        let mut herd = g.herd();
        let mut lead = None;
        for i in (0..herd.list.len()).rev() {
            if herd.list[i].k == *h {
                if *h == LEAD {
                    lead = Some(herd.list[i].clone());
                }
                herd.kill(i);
            }
        }
        drop(herd);
        if let Some(m) = lead {
            crate::act::give_loot(&mut g, &mut inv, [m.x, m.y, m.z], crate::mobs::Out { boss_down: vec![m], ..Default::default() });
        }
    });
    // 這裡沒有把怪物變成實體的系統:都還在 born 裡
    let go = |w: &mut bevy::ecs::world::World, secs: f32| {
        for _ in 0..(secs * 10.0) as u32 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
            w.run_system(tick).unwrap();
            // 出場的倒數
            for m in &mut w.resource_mut::<crate::mobs::Mobs>().born {
                m.en = (m.en - 0.1).max(0.0);
            }
        }
    };
    let count = |w: &mut bevy::ecs::world::World, k: usize| w.resource::<crate::mobs::Mobs>().born.iter().filter(|m| m.k == k).count();
    go(&mut w, 15.0);
    assert_eq!(count(&mut w, KIND), 0, "沒接到第八章不會來");
    {
        let mut qs = w.resource_mut::<crate::village::Quests>();
        (qs.gift, qs.ch) = (true, 7);
        qs.accept("m7").unwrap();
    }
    go(&mut w, 15.0);
    assert_eq!(count(&mut w, KIND), 0, "還沒看過鳥居");
    w.resource_mut::<crate::village::Quests>().note(crate::prog::Ev::Sky, 1);
    go(&mut w, 9.0);
    assert_eq!(count(&mut w, KIND), 5, "第一波");
    // 天亮:散掉、不算輸贏
    w.resource_mut::<crate::Clock>().tod = 0.4;
    go(&mut w, 1.0);
    assert_eq!(count(&mut w, KIND), 0);
    w.resource_mut::<crate::Clock>().tod = 0.95;
    go(&mut w, 30.0);
    for n in [5, 7] {
        assert_eq!(count(&mut w, KIND), n);
        w.run_system_with(kill, KIND).unwrap();
        go(&mut w, 8.5);
    }
    assert_eq!((count(&mut w, LEAD), count(&mut w, KIND)), (1, 0), "帶頭的先出來");
    let whole = w.resource::<crate::Story>().ruin.list.len();
    go(&mut w, 8.0);
    assert_eq!((count(&mut w, LEAD), count(&mut w, KIND)), (1, 6));
    assert!(w.resource::<crate::Story>().ruin.list.len() > whole + 60, "落地震垮大門兩邊的屋頂");
    w.run_system_with(kill, LEAD).unwrap();
    go(&mut w, 0.5);
    assert_eq!((count(&mut w, LEAD), count(&mut w, KIND)), (0, 0), "帶頭的倒了,其他人就散了");
    assert!(w.resource::<crate::ui::Inv>().notes.iter().any(|e| matches!(e, crate::prog::Ev::Boss(r) if *r == WALK)));
    assert_eq!(w.resource::<crate::Story>().fell.iter().filter(|f| f.0 == WALK).count(), 1, "旁邊一起守的人也算");
    std::fs::remove_dir_all(&dir).ok();
}

/// 主線第九章:鳥居裡的村子照原本的抄,燈全熄、箱子和床不抄;裡面挖不動也放不了東西,只有燈點得亮
#[test]
fn the_village_in_the_gate_is_a_copy() {
    use crate::mirror::{self, X, Z};
    use crate::terrain::beyond;
    assert!(beyond(X, Z) && !beyond(700, 0) && !beyond(X, 5000));
    let g = terrain::Gen::new(SEED);
    assert!(g.generate((X / CW, 0)).blocks.iter().all(|&b| b == AIR), "那一帶是空的");
    let mut c = crate::world::Chunk::empty();
    g.deepen((X / CW, 0), &mut c);
    assert!(c.blocks.iter().all(|&b| b == AIR), "存檔讀回來底下也是空的");
    for seed in [SEED, 7, 99] {
        let (mut vw, homes, sq) = village_of(seed);
        let q = sq[0];
        // 你在村子裡蓋的也抄過去;壞掉還沒補好的那格抄成好的
        let mine = q.at(3, 6);
        vw.set(mine[0], q.y + 5, mine[1], GLASS);
        let wall = crate::build::cells_of(&homes[2]).into_iter().find(|c| c.1 == q.y + 2 && c.3 == PLASTER).unwrap();
        vw.set(wall.0, wall.1, wall.2, AIR);
        let mut w = World::default();
        for cz in -5..=5 {
            for cx in -5..=5 {
                w.chunks.insert((X / CW + cx, cz), crate::world::Chunk::empty());
            }
        }
        mirror::build(&mut w, &vw, &q, &[([wall.0, wall.1, wall.2], PLASTER)]);
        assert_eq!(w.get(X + mine[0], q.y + 5, Z + mine[1]), GLASS);
        assert_eq!(w.get(X + wall.0 - q.x, wall.1, Z + wall.2 - q.z), PLASTER);
        let count = |w: &World, f: &dyn Fn(u8) -> bool| w.chunks.values().flat_map(|c| &c.blocks).filter(|b| f(**b)).count();
        assert_eq!(count(&w, &|b| emit(b) > 0 || is_chest(b) || is_bed(b) || is_liquid(b) || b >= CROP0), 0, "種子 {seed}:有不該抄的");
        assert!(count(&w, &|b| b == TOURO_OFF) >= 19);
        assert!((0..3).all(|f| crate::textures::layer(TOURO_OFF, f) != crate::textures::layer(ROOF, f)), "熄掉的燈不能畫到屋瓦的圖上");
        // 進來的地方站得住,走得到廣場和神社
        let d = mirror::door(&q);
        assert!(crate::path::stand(&w, d[0], d[1], d[2]), "種子 {seed}:進來的地方站不住");
        let m = mirror::there(&q);
        let [x, z] = m.at(0, 3);
        assert!(crate::path::find(&w, d, [x, q.y, z], None).is_some(), "種子 {seed}:走不到廣場");
        for l in crate::square::LAMPS {
            let [x, z] = m.at(l[0], l[1]);
            assert!([[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|o| crate::path::stand(&w, x + o[0], q.y, z + o[1])), "種子 {seed}:燈 {l:?} 旁邊站不住");
        }
        let r = mirror::road(&q);
        assert!(crate::path::find(&w, d, r.map(|v| v.floor() as i32), None).is_some(), "種子 {seed}:走不到村子盡頭");
        // 不能挖、不能放,燈點得亮、不能自己熄
        assert!(!w.set(d[0], d[1], d[2], STONE) && !w.set(d[0], d[1] - 1, d[2], AIR));
        let [x, z] = m.at(4, 9);
        assert!(w.set(x, q.y, z, TOURO) && w.get(x, q.y, z) == TOURO);
        assert!(!w.set(x, q.y, z, TOURO_OFF) && !w.set(x, q.y, z, AIR));
    }
}

/// 點燈:影子走進燈光就想起自己是誰;亮了 `NEED` 盞吞燈才來,一來就全吞掉;暗的地方打他只剩四分之一;打倒了全部亮起來
#[test]
fn ecs_lamps_bring_them_back() {
    use crate::faceless::KIND;
    use crate::mirror::{self, BIG, DUSK, NEED};
    use bevy::prelude::*;
    let (vw, _, sq) = village_of(SEED);
    let q = sq[0];
    let mut mw = crate::world::World::default();
    for cz in -5..=5 {
        for cx in -5..=5 {
            mw.chunks.insert((mirror::X / CW + cx, cz), crate::world::Chunk::empty());
        }
    }
    mirror::build(&mut mw, &vw, &q, &[]);
    let m = mirror::there(&q);
    let lamp = |i: usize| { let [x, z] = m.at(crate::square::LAMPS[i][0], crate::square::LAMPS[i][1]); [x, q.y, z] };
    let lit = |w: &bevy::ecs::world::World| (0..19).filter(|&i| { let c = lamp(i); w.resource::<crate::world::World>().get(c[0], c[1], c[2]) == TOURO }).count();
    let mut w = game_world();
    w.insert_resource(mw);
    w.resource_mut::<crate::Story>().squares = sq.to_vec();
    let d = mirror::door(&q);
    w.spawn(crate::Me { ready: true, ..someone(d[0] as f32 + 0.5, d[1] as f32, d[2] as f32 + 0.5) });
    {
        let mut qs = w.resource_mut::<crate::village::Quests>();
        (qs.gift, qs.ch) = (true, 8);
        qs.accept("m8").unwrap();
    }
    let tick = w.register_system(mirror::tick);
    let go = |w: &mut bevy::ecs::world::World, secs: f32| {
        for _ in 0..(secs * 10.0) as u32 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
            w.run_system(tick).unwrap();
            for m in &mut w.resource_mut::<crate::mobs::Mobs>().born {
                m.en = (m.en - 0.1).max(0.0);
            }
        }
    };
    let count = |w: &bevy::ecs::world::World, k: usize| w.resource::<crate::mobs::Mobs>().born.iter().filter(|m| m.k == k).count();
    go(&mut w, 40.0);
    assert!((1..=4).contains(&count(&w, KIND)), "暗的地方會有人走出來:{}", count(&w, KIND));
    // 把一個人帶到燈旁邊,點亮
    let c = lamp(0);
    let id = { let b = &mut w.resource_mut::<crate::mobs::Mobs>().born[0]; (b.x, b.z) = (c[0] as f32 + 1.5, c[2] as f32 + 0.5); b.id };
    let light = w.register_system(|h: In<[i32; 3]>, mut g: crate::Game, mut inv: ResMut<crate::ui::Inv>| mirror::light(&mut g, &mut inv, *h));
    w.run_system_with(light, c).unwrap();
    go(&mut w, 0.3);
    assert!(w.resource::<crate::mobs::Mobs>().born.iter().all(|m| m.id != id), "走進燈光裡的想起來了");
    for i in 1..NEED - 1 {
        w.run_system_with(light, lamp(i)).unwrap();
    }
    go(&mut w, 6.0);
    assert_eq!((lit(&w), count(&w, BIG)), (NEED - 1, 0));
    w.run_system_with(light, lamp(NEED - 1)).unwrap();
    go(&mut w, 1.0);
    assert_eq!((lit(&w), count(&w, BIG)), (NEED, 1), "他來了,燈還亮著");
    go(&mut w, 8.0);
    assert_eq!(lit(&w), 0, "全吞掉了");
    // 旁邊沒有燈:打得很輕;點亮一盞再打
    let hurt = |w: &mut bevy::ecs::world::World| {
        let mut st = w.resource_mut::<crate::mobs::Mobs>();
        let mut h = mobs::Herd::alone(&mut st);
        let i = h.list.iter().position(|m| m.k == BIG).unwrap();
        let was = h.list[i].hp;
        h.hurt(i, 40, 0.0, 0.0, &mut Out::default());
        was - h.list[i].hp
    };
    assert_eq!(hurt(&mut w), 10);
    let b = w.resource::<crate::mobs::Mobs>().born.iter().find(|m| m.k == BIG).map(|m| (m.x, m.z)).unwrap();
    let near = (0..19).map(lamp).min_by(|a, c| (a[0] as f32 - b.0).hypot(a[2] as f32 - b.1).total_cmp(&(c[0] as f32 - b.0).hypot(c[2] as f32 - b.1))).unwrap();
    { let mut st = w.resource_mut::<crate::mobs::Mobs>(); let m = st.born.iter_mut().find(|m| m.k == BIG).unwrap(); (m.x, m.z) = (near[0] as f32 + 2.5, near[2] as f32 + 0.5); }
    w.run_system_with(light, near).unwrap();
    go(&mut w, 0.2);
    assert_eq!(hurt(&mut w), 40);
    // 太久沒有打倒,他又把旁邊的吞掉
    go(&mut w, 13.0);
    assert_eq!(lit(&w), 0);
    let kill = w.register_system(|mut g: crate::Game, mut inv: ResMut<crate::ui::Inv>| {
        let mut herd = g.herd();
        let i = herd.list.iter().position(|m| m.k == BIG).unwrap();
        let m = herd.list[i].clone();
        herd.kill(i);
        drop(herd);
        crate::act::give_loot(&mut g, &mut inv, [m.x, m.y, m.z], crate::mobs::Out { boss_down: vec![m], ..Default::default() });
    });
    w.run_system(kill).unwrap();
    assert_eq!((lit(&w), count(&w, KIND)), (19, 0), "全部亮起來,沒有人是影子了");
    assert!(w.resource::<crate::ui::Inv>().notes.iter().any(|e| matches!(e, crate::prog::Ev::Boss(r) if *r == DUSK)));
    // 自己打完了:不會再來;又有人接到這一章,從全暗開始
    w.resource_mut::<crate::village::Quests>().note(crate::prog::Ev::Sky, 1);
    w.resource_mut::<crate::village::Quests>().note(crate::prog::Ev::Boss(DUSK), 1);
    go(&mut w, 70.0);
    assert_eq!((lit(&w), count(&w, KIND)), (19, 0));
    w.resource_mut::<crate::village::Quests>().list = vec![crate::village::Quest { id: "m8".into(), step: 0, n: 0 }];
    go(&mut w, 1.0);
    assert_eq!(lit(&w), 0);
}

/// 鳥居裡的彩蛋:跟著走完四個地方才拿得到,拿到就不會再出現
#[test]
fn ecs_someone_small_waits_in_the_gate() {
    use bevy::prelude::*;
    let (vw, _, sq) = village_of(SEED);
    let q = sq[0];
    let mut w = game_world();
    let m = crate::mirror::there(&q);
    let mut mw = crate::world::World::default();
    for cz in -5..=5 {
        for cx in -5..=5 {
            mw.chunks.insert((crate::mirror::X / CW + cx, cz), crate::world::Chunk::empty());
        }
    }
    crate::mirror::build(&mut mw, &vw, &q, &[]);
    w.insert_resource(mw);
    w.init_resource::<crate::entrance::Show>();
    w.resource_mut::<crate::entrance::Show>().sq = Some(m);
    let me = w.spawn(crate::Me { ready: true, ..someone(m.x as f32, q.y as f32 + 30.0, m.z as f32) }).id();
    let tick = w.register_system(crate::egg::cat);
    let mut seen = vec![];
    for _ in 0..400 {
        w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
        w.run_system(tick).unwrap();
        if let Some((p, _)) = w.resource::<crate::entrance::Show>().cat {
            if seen.last() != Some(&p) {
                seen.push(p);
            }
            w.get_mut::<crate::Me>(me).unwrap().body.pos = [p.x + 1.0, p.y, p.z];
        }
    }
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert_eq!(w.resource::<crate::prog::Prog>().egg >> crate::egg::CAT & 1, 1);
    assert!(w.resource::<crate::entrance::Show>().cat.is_none());
}

/// 雲上的城:蓋出來每個地方都站得住,風飛得到的地方走得到風燈,五座島不會疊在一起
#[test]
fn the_city_above_the_clouds_stands() {
    use crate::cloud::{self, F, X, Z};
    let mut w = cloud_world();
    let at = |p: [f32; 3]| p.map(|v| v.floor() as i32);
    let d = cloud::door();
    assert!(crate::path::stand(&w, d[0], d[1], d[2]));
    assert_eq!(cloud::lit(&w), Some(([false; 5], false)));
    let beside = |c: [i32; 3]| [c[0], F, c[2] + 1];
    assert!(crate::path::find(&w, d, [X, F, Z - 9], None).is_some(), "走不到祭壇前面");
    assert!(crate::path::find(&w, d, [X, F, Z - 18], None).is_some(), "走不進宮殿");
    assert!(crate::path::find(&w, d, [X, F, Z + 23], None).is_some(), "走不到回去的鳥居");
    for (n, [a, b]) in cloud::vents().into_iter().enumerate() {
        let (a, b) = (at(a), at(b));
        assert!(crate::path::stand(&w, a[0], a[1], a[2]) && crate::path::stand(&w, b[0], b[1], b[2]), "第 {n} 道風的兩頭站不住 {a:?} {b:?}");
        let (from, to) = if n < 5 { (d, a) } else { (at(cloud::vents()[n - 5][1]), a) };
        assert!(crate::path::find(&w, from, to, None).is_some(), "第 {n} 道風走不到");
        if n < 5 {
            assert!(crate::path::find(&w, b, beside(cloud::lamp(n)), None).is_some(), "第 {n} 座島走不到風燈");
        } else {
            assert!(crate::path::find(&w, b, d, None).is_some(), "第 {n} 道風回不到城裡");
        }
    }
    let [x, y, z] = cloud::BENCH;
    assert!(crate::path::stand(&w, x, y, z), "長椅前面站不住");
    // 一樣不能挖
    assert!(!w.set(d[0], d[1] - 1, d[2], AIR));
    // 底下是空的,怪物才掉得下去
    assert_eq!(w.get(X + 40, 5, Z), AIR);
}
fn cloud_world() -> World {
    let mut w = World::default();
    for cz in -6..=6 {
        for cx in -6..=6 {
            w.chunks.insert((crate::cloud::X.div_euclid(CW) + cx, cz), crate::world::Chunk::empty());
        }
    }
    crate::cloud::build(&mut w);
    w
}

/// 最後一章從頭到尾:踏上島妖怪才來、打完才點得亮、五盞都亮暗核才下來;躲起來兩次;最後族人幫忙但留一口氣給你
#[test]
fn ecs_the_last_chapter_plays_through() {
    use crate::cloud::{self, CORE, F, HEAVEN, X, Z};
    use crate::faceless::KIND;
    use bevy::prelude::*;
    let mut w = game_world();
    w.insert_resource(cloud_world());
    let me = w.spawn(crate::Me { ready: true, ..someone(X as f32 + 0.5, F as f32, Z as f32 + 10.5) }).id();
    {
        let mut qs = w.resource_mut::<crate::village::Quests>();
        (qs.gift, qs.ch) = (true, 9);
        qs.accept("m9").unwrap();
    }
    let tick = w.register_system(cloud::tick);
    let go = |w: &mut bevy::ecs::world::World, secs: f32| {
        for _ in 0..(secs * 10.0) as u32 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
            w.run_system(tick).unwrap();
            for m in &mut w.resource_mut::<crate::mobs::Mobs>().born {
                m.en = (m.en - 0.1).max(0.0);
            }
        }
    };
    let light = w.register_system(|h: In<[i32; 3]>, mut g: crate::Game, mut inv: ResMut<crate::ui::Inv>| cloud::light(&mut g, &mut inv, *h));
    let count = |w: &bevy::ecs::world::World, f: &dyn Fn(usize) -> bool| w.resource::<crate::mobs::Mobs>().born.iter().filter(|m| f(m.k)).count();
    let on = |w: &bevy::ecs::world::World| cloud::lit(w.resource::<crate::world::World>()).unwrap();
    go(&mut w, 2.0);
    assert_eq!(count(&w, &|_| true), 0);
    for i in 0..5 {
        let c = cloud::lamp(i);
        w.get_mut::<crate::Me>(me).unwrap().body.pos = [c[0] as f32 + 0.5, F as f32, c[2] as f32 + 1.5];
        go(&mut w, 0.5);
        assert_eq!(count(&w, &|k| k == crate::prog::REG_MOBS[i]), 3, "第 {i} 座島");
        w.run_system_with(light, c).unwrap();
        assert!(!on(&w).0[i], "旁邊還有妖怪");
        w.resource_mut::<crate::mobs::Mobs>().born.clear();
        go(&mut w, 0.5);
        assert_eq!(count(&w, &|_| true), 0, "打完就不會再來");
        w.run_system_with(light, c).unwrap();
        assert!(on(&w).0[i]);
        w.run_system_with(light, cloud::altar()).unwrap();
        assert!(!on(&w).1, "祭壇的點不亮");
    }
    assert_eq!(count(&w, &|k| k == CORE), 0, "回到城裡才下來");
    w.get_mut::<crate::Me>(me).unwrap().body.pos = [X as f32 + 0.5, F as f32, Z as f32 + 10.5];
    go(&mut w, 9.0);
    assert_eq!(count(&w, &|k| k == CORE), 1);
    let hit = |w: &mut bevy::ecs::world::World, to: f32| {
        let mut st = w.resource_mut::<crate::mobs::Mobs>();
        let m = st.born.iter_mut().find(|m| m.k == CORE).unwrap();
        m.hp = (m.mx as f32 * to) as i32;
    };
    for to in [0.6, 0.3] {
        hit(&mut w, to);
        go(&mut w, 0.3);
        assert_eq!(count(&w, &|k| k == KIND), 3);
        assert!(w.resource::<crate::mobs::Mobs>().born.iter().any(|m| m.k == CORE && m.shade));
        w.resource_mut::<crate::mobs::Mobs>().born.retain(|m| m.k != KIND);
        go(&mut w, 0.3);
        assert!(w.resource::<crate::mobs::Mobs>().born.iter().any(|m| m.k == CORE && !m.shade));
    }
    go(&mut w, 200.0);
    let hp = w.resource::<crate::mobs::Mobs>().born.iter().find(|m| m.k == CORE).unwrap().hp;
    assert!((1..=40).contains(&hp), "最後一下留給你:{hp}");
    let kill = w.register_system(|mut g: crate::Game, mut inv: ResMut<crate::ui::Inv>| {
        let mut herd = g.herd();
        let i = herd.list.iter().position(|m| m.k == CORE).unwrap();
        let m = herd.list[i].clone();
        herd.kill(i);
        drop(herd);
        crate::act::give_loot(&mut g, &mut inv, [m.x, m.y, m.z], crate::mobs::Out { boss_down: vec![m], ..Default::default() });
    });
    w.run_system(kill).unwrap();
    assert_eq!(on(&w), ([true; 5], true));
    let mut q = w.resource_mut::<crate::village::Quests>();
    q.note(crate::prog::Ev::Sky, 1);
    q.note(crate::prog::Ev::Boss(HEAVEN), 1);
    go(&mut w, 70.0);
    assert_eq!(on(&w), ([true; 5], true), "打完了就一直是這樣");
    w.resource_mut::<crate::village::Quests>().list = vec![crate::village::Quest { id: "m9".into(), step: 0, n: 0 }];
    go(&mut w, 0.5);
    assert_eq!(on(&w), ([false; 5], false), "又有人接到,從頭來");
}

/// 附近沒有一塊放得下整座石台的地圖也要蓋得出來,不然那一區的 Boss 叫不出來、主線卡住;以前記成蓋過、其實沒有的會再蓋一次
#[test]
fn every_region_gets_its_arena() {
    use crate::{arena, sites};
    for (seed, r) in [(77, 1), (3906621806, 0), (340477436, 2), (28816712, 0), (3281339023, 1), (3207370904, 1)] {
        let g = terrain::Gen::new(seed);
        let [x, z] = sites::arena_targets(&g)[r].unwrap();
        let mut w = area(&g, x, z, arena::REACH);
        let o = arena::build_at(&mut w, &g, seed, r, x, z).expect("蓋得起來");
        let [cx, y, cz] = o.a;
        assert_eq!((o.r, o.w, g.region_at_world(cx, cz) as usize), (r, arena::BIG, r), "{seed}");
        assert!(y - 2 > terrain::WATER_LVL, "{seed} 石台在水面上");
        for (dx, dz) in (-15..=15).flat_map(|x| (-15..=15).map(move |z| (x, z))).filter(|(x, z)| x * x + z * z <= 225) {
            assert!(solid(w.get(cx + dx, y - 2, cz + dz)), "{seed} {dx} {dz} 地板是滿的");
            assert!(![WATER, LAVA].contains(&w.get(cx + dx, y - 1, cz + dz)), "{seed} {dx} {dz} 上面沒有水");
        }
    }
    let dir = std::env::temp_dir().join(format!("voxel-arena-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sites.txt"), "sites1\na 0\na 1\nv 1 0\n").unwrap();
    std::fs::write(dir.join("arenas.txt"), arena::to_text(&[arena::Arena { r: 0, a: [5, 30, 5], w: arena::BIG }])).unwrap();
    let s = sites::Sites::load(&dir);
    assert!(s.done.contains("a 0") && s.done.contains("v 1 0") && !s.done.contains("a 1"));
    std::fs::remove_dir_all(&dir).unwrap();
}
