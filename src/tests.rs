//! 不開視窗就能跑的邏輯測試:`cargo test`
//! 量數字的那個測試加 `-- --nocapture` 才看得到輸出。

use crate::block::*;
use crate::light::Pad;
use crate::physics::{self, Player};
use crate::world::{CH, CHUNK_LEN, CW, Chunk, World};
use crate::{edit, mesh, save, terrain};

const SEED: u32 = 42;

fn flat_world(radius: i32, ground: i32) -> World {
    let mut w = World::default();
    for cz in -radius..=radius {
        for cx in -radius..=radius {
            let mut c = Chunk::empty();
            for y in 0..=ground {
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

fn quads(w: &World, cp: (i32, i32)) -> (usize, usize) {
    let mut p = Pad::copy(w, cp);
    p.light();
    let m = mesh::build(&p);
    (m.solid.idx.len() / 6, m.blend.idx.len() / 6)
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
    let counts = terrain::region_counts(&g);
    println!("網頁版那 256 × 256 格裡,各區域格數:{counts:?}");
    assert!(counts.iter().all(|&c| c > 1000), "五個區域都要有:{counts:?}");
}

#[test]
fn save_roundtrip_and_rejects_bad_files() {
    let mut c = terrain::Gen::new(SEED).generate((0, 0));
    c.set(5, 40, 5, PLANK);
    c.flow[Chunk::idx(5, 41, 5)] = 3;
    let bytes = save::encode(&c);
    let back = save::decode(&bytes).expect("decode");
    assert_eq!(back.blocks, c.blocks);
    assert_eq!(back.flow, c.flow);
    assert!(save::decode(&bytes[..bytes.len() - 2]).is_none(), "少一組要拒絕");
    assert!(save::decode(b"VXC1\x01\x01").is_none(), "骨架版的舊格式不讀");

    let dir = std::env::temp_dir().join(format!("voxel-test-{}", std::process::id()));
    save::save_chunk(&dir, (-2, 9), &c).unwrap();
    assert_eq!(save::load_chunk(&dir, (-2, 9)).unwrap().blocks, c.blocks);
    assert!(save::load_chunk(&dir, (0, 0)).is_none());
    let st = [1.5, 30.0, -2.25, 0.5, -0.1, 3.0, 7.0, 0.5, 1.0, 13.0];
    save::save_player(&dir, st).unwrap();
    assert_eq!(save::load_player(&dir), Some(st));
    // 第 2 段以前的存檔(9 個數字,沒有血量):血量當成滿的
    std::fs::write(dir.join("player.txt"), "1.5 30 -2.25 0.5 -0.1 3 7 0.5 1").unwrap();
    assert_eq!(save::load_player(&dir).unwrap()[9], 20.0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn mesh_only_draws_exposed_faces() {
    let mut w = flat_world(1, -1);
    w.set(5, 10, 5, STONE);
    assert_eq!(quads(&w, (0, 0)), (6, 0));
    w.set(6, 10, 5, STONE);
    assert_eq!(quads(&w, (0, 0)), (10, 0), "相鄰兩塊中間那兩面不畫");
    w.set(5, 12, 5, GLASS);
    assert_eq!(quads(&w, (0, 0)), (10, 6), "玻璃放半透明的網格");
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
    let (mut tris, mut verts) = (0, 0);
    for mut p in pads {
        p.light();
        let m = mesh::build(&p);
        tris += (m.solid.idx.len() + m.blend.idx.len()) / 3;
        verts += m.solid.pos.len() + m.blend.pos.len();
    }
    let mesh_t = start.elapsed();
    let sizes: Vec<usize> = w.chunks.values().map(|c| save::encode(c).len()).collect();
    let max = *sizes.iter().max().unwrap();
    let avg = sizes.iter().sum::<usize>() / sizes.len();
    println!("視距 {r}:{n} 個區塊");
    println!("生成 {:?}(每個 {:?})", gen_t, gen_t / n as u32);
    println!("抄周圍(主執行緒){:?}(每個 {:?})", copy_t, copy_t / n as u32);
    println!("光 + 網格(背景){:?}(每個 {:?}),共 {tris} 個三角形、{verts} 個頂點", mesh_t, mesh_t / n as u32);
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
    b.drag(to, 23);
    assert_eq!(b.s[23].n, 5);
    // 塞滿:每格都放不同的東西,再給就回傳放不下的數量
    let mut f = Bag::default();
    let ids: Vec<Id> = items::all().into_iter().filter(|&i| items::max_stack(i) > 1).take(24).collect();
    assert_eq!(ids.len(), 24);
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
        assert_eq!(items::craft(&mut b, r), Some(0));
        assert_eq!(b.count(r.out.0), r.out.1 as u32, "{}", items::recipe_title(r));
        for &(id, _) in &r.ins {
            if id != r.out.0 {
                assert_eq!(b.count(id), 0, "材料要扣掉");
            }
        }
        assert_eq!(items::craft(&mut b, r).filter(|_| r.ins.iter().all(|&(i, _)| i != r.out.0)), None);
    }
    let icons = crate::icons::make(&crate::textures::make());
    for id in items::all() {
        let ic = icons.get(&id).unwrap_or_else(|| panic!("{} 沒有圖示", items::name(id)));
        assert_eq!(ic.rgba.len() as u32, ic.size * ic.size * 4);
        assert!(ic.rgba.chunks(4).any(|p| p[3] > 0), "{} 的圖示是空的", items::name(id));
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
    assert!(items::chest_take_all(&mut bag, c) == false);
    assert_eq!(bag.count(TORCH as Id), 20);
    assert!(c.iter().all(|s| s.is_empty()));
    w2.chest_changed(3, 11, 3);
    assert!(w2.chunks[&(0, 0)].chests.is_empty(), "空箱子不存");

    // 「全部放進箱子」不動快捷欄(網頁版也是),背包後面的才放
    bag.drag(bag.s.iter().position(|q| q.id == TORCH as Id).unwrap(), 10);
    let c = w2.chest_mut(3, 11, 3).unwrap();
    assert!(!items::chest_put_all(&mut bag, c));
    // 打破箱子:東西拿出來
    w2.chest_changed(3, 11, 3);
    let got = w2.take_chest(3, 11, 3).expect("有東西");
    assert_eq!(got[0], Slot::new(TORCH as Id, 20));
    assert!(w2.take_chest(3, 11, 3).is_none());
}

#[test]
fn old_v2_saves_still_load_and_bag_file_roundtrips() {
    let c = terrain::Gen::new(SEED).generate((0, 0));
    let mut v3 = save::encode(&c);
    // 把 VXC3 改回 VXC2:拿掉最後的箱子數量(0 個 = 2 bytes)
    v3.truncate(v3.len() - 2);
    v3[..4].copy_from_slice(b"VXC2");
    let back = save::decode(&v3).expect("舊存檔要讀得到");
    assert_eq!(back.blocks, c.blocks);
    assert!(back.chests.is_empty());

    let dir = std::env::temp_dir().join(format!("voxel-bag-{}", std::process::id()));
    let mut b = Bag::new_kit();
    b.give(items::IRON_INGOT, 7, 0);
    save::save_bag(&dir, &b).unwrap();
    assert_eq!(save::load_bag(&dir).unwrap().s, b.s);
    let d = vec![(Slot::new(DIRT as Id, 3), [1.5, 20.25, -4.0])];
    save::save_drops(&dir, &d).unwrap();
    assert_eq!(save::load_drops(&dir), d);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn drops_fall_rest_get_picked_and_burn() {
    let mut w = flat_world(1, 10);
    let mut d = Drops::default();
    let mut bag = Bag::default();
    d.spawn(Slot::new(DIRT as Id, 2), [5.5, 15.0, 5.5], [0.0, 0.0, 0.0], 0.0);
    d.spawn(Slot::new(DIRT as Id, 3), [5.6, 15.0, 5.4], [0.0, 0.0, 0.0], 0.0);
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
    // 掉進岩漿燒掉
    w.set(8, 11, 8, LAVA);
    d.spawn(Slot::new(DIRT as Id, 1), [8.5, 13.0, 8.5], [0.0, 0.0, 0.0], 0.0);
    for _ in 0..200 {
        d.tick(&w, 0.02, None, &mut bag, |_, _| true);
    }
    assert!(d.list.is_empty(), "岩漿燒掉");
}

// ---- 第 3 階段:戰鬥 ----

use crate::mobs::{self, Env, Health, KINDS, Mobs, Out};

fn env<'a>(w: &'a World, day: bool, creative: bool, torch: &'a dyn Fn(i32, i32, i32) -> u8) -> Env<'a> {
    static REGION: fn(i32, i32) -> u8 = |_, _| 0;
    Env {
        world: w,
        dayf: if day { 1.0 } else { 0.0 },
        sun_el: if day { 1.0 } else { -1.0 },
        sun: [0.0, 1.0, 0.0],
        torch,
        region: &REGION,
        creative,
    }
}

fn dark(_: i32, _: i32, _: i32) -> u8 {
    0
}

/// 地面上第一隻不射箭的怪物
fn melee_kind() -> usize {
    KINDS.iter().position(|k| k.shoot == 0).unwrap()
}

fn run(m: &mut Mobs, e: &Env, me: &mut Player, hp: &mut Health, secs: f32) -> Out {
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
    let mut m = Mobs::new(1);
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

#[test]
fn melee_kills_and_drops_cores_and_materials() {
    let k = KINDS.iter().position(|k| k.mat != 0).unwrap();
    let kd = &KINDS[k];
    let mut m = Mobs::new(7);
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
    let mut m = Mobs::new(3);
    m.add(k, [16.5, 11.0, 8.5]);
    let mut me = Player::new([8.5, 11.0, 8.5]);
    let mut hp = Health::default();
    m.shoot(me.pos, [1.0, 0.0, 0.0]);
    run(&mut m, &e, &mut me, &mut hp, 1.0);
    assert!(m.arrows.is_empty());
    assert_eq!(m.list[0].hp, KINDS[k].hp - 7, "一箭 7 點");
    // 中間有牆:箭停在牆上
    for y in 11..15 {
        w.set(12, y, 8, STONE);
    }
    let e = env(&w, false, true, &dark);
    m.shoot(me.pos, [1.0, 0.0, 0.0]);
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
    let mut hp = Health::with_hp(10);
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
    let mut m = Mobs::new(5);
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
    let mut m = Mobs::new(9);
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
    let mut m = Mobs::new(9);
    for _ in 0..200 {
        m.spawn(&e, me, true);
    }
    assert!(m.list.is_empty());
}
