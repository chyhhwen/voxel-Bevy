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
    let st = [1.5, 30.0, -2.25, 0.5, -0.1, 3.0, 7.0, 0.5, 1.0];
    save::save_player(&dir, st).unwrap();
    assert_eq!(save::load_player(&dir), Some(st));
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
