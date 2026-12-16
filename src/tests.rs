//! 不開視窗就能跑的邏輯測試:`cargo test`
//! 量數字的那個測試加 `-- --nocapture` 才看得到輸出。

use crate::block::*;
use crate::world::{CH, CHUNK_LEN, CW, Chunk, World};
use crate::{mesh, physics, save, terrain};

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

#[test]
fn split_handles_negative_coordinates() {
    assert_eq!(crate::world::split(-1, -16), ((-1, -1), 15, 0));
    assert_eq!(crate::world::split(16, 31), ((1, 1), 0, 15));
}

#[test]
fn terrain_is_deterministic() {
    let a = terrain::generate((3, -7), SEED);
    let b = terrain::generate((3, -7), SEED);
    assert_eq!(a.blocks, b.blocks);
    assert_ne!(a.blocks, terrain::generate((3, -7), SEED + 1).blocks);
    // 最底層一定是基岩,最上面一定是空氣
    for z in 0..CW {
        for x in 0..CW {
            assert_eq!(a.get(x, 0, z), BEDROCK);
            assert_eq!(a.get(x, CH - 1, z), AIR);
        }
    }
}

#[test]
fn save_roundtrip_and_rejects_bad_files() {
    let mut c = terrain::generate((0, 0), SEED);
    c.set(5, 40, 5, PLANKS);
    let bytes = save::encode(&c);
    let back = save::decode(&bytes).expect("decode");
    assert_eq!(back.blocks, c.blocks);
    assert!(save::decode(&bytes[..bytes.len() - 2]).is_none(), "少一組要拒絕");
    assert!(save::decode(b"XXXX\x01\x01").is_none(), "檔頭不對要拒絕");

    let dir = std::env::temp_dir().join(format!("voxel-test-{}", std::process::id()));
    save::save_chunk(&dir, (-2, 9), &c).unwrap();
    assert_eq!(save::load_chunk(&dir, (-2, 9)).unwrap().blocks, c.blocks);
    assert!(save::load_chunk(&dir, (0, 0)).is_none());
    save::save_player(&dir, [1.5, 30.0, -2.25, 0.5, -0.1, 3.0]).unwrap();
    assert_eq!(save::load_player(&dir), Some([1.5, 30.0, -2.25, 0.5, -0.1, 3.0]));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn mesh_only_draws_exposed_faces() {
    let mut w = World::default();
    w.chunks.insert((0, 0), Chunk::empty());
    // 周圍區塊也要在,不然貼邊會被當成實心
    for n in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        w.chunks.insert(n, Chunk::empty());
    }
    w.set(5, 10, 5, STONE);
    assert_eq!(mesh::build(&w, (0, 0)).faces(), 6);
    w.set(6, 10, 5, STONE);
    assert_eq!(mesh::build(&w, (0, 0)).faces(), 10, "相鄰兩塊中間那兩面不畫");
}

#[test]
fn mesh_hides_border_until_neighbor_loads() {
    let mut w = World::default();
    w.chunks.insert((0, 0), Chunk::empty());
    w.set(0, 10, 5, STONE); // 貼著 x = 0 的邊
    assert_eq!(mesh::build(&w, (0, 0)).faces(), 5, "鄰居沒載入,朝外那面先不畫");
    w.chunks.insert((-1, 0), Chunk::empty());
    assert_eq!(mesh::build(&w, (0, 0)).faces(), 6);
}

#[test]
fn set_on_border_asks_neighbor_to_remesh() {
    let mut w = flat_world(1, 5);
    assert_eq!(w.set(15, 20, 3, DIRT), vec![(0, 0), (1, 0)]);
    assert_eq!(w.set(-16, 20, -1, DIRT), vec![(-1, -1), (-2, -1), (-1, 0)]);
    assert!(w.chunks[&(0, 0)].dirty);
}

#[test]
fn player_lands_and_walls_stop_it() {
    let mut w = flat_world(1, 5);
    // 從高處掉下來,停在地面(y = 6)
    let mut p = [8.5, 20.0, 8.5];
    for _ in 0..200 {
        let (np, _) = physics::move_body(&w, p, [0.0, -0.5, 0.0]);
        p = np;
    }
    assert!((p[1] - 6.0).abs() < 1e-3, "停在 {}", p[1]);
    // 前面放一道牆,走不過去
    for y in 6..9 {
        w.set(10, y, 8, STONE);
    }
    let (np, hit) = physics::move_body(&w, p, [5.0, 0.0, 0.0]);
    assert!(hit[0]);
    assert!(np[0] <= 10.0 - physics::HALF_W + 1e-3, "卡在牆前 x={}", np[0]);
}

#[test]
fn raycast_finds_block_and_face() {
    let w = flat_world(1, 5);
    // 往正下方看,打到 y = 5 那層的頂面
    let hit = physics::raycast(&w, [3.5, 8.0, 3.5], [0.0, -1.0, 0.0], 6.0).unwrap();
    assert_eq!(hit.block, [3, 5, 3]);
    assert_eq!(hit.normal, [0, 1, 0]);
    // 太遠打不到
    assert!(physics::raycast(&w, [3.5, 20.0, 3.5], [0.0, -1.0, 0.0], 6.0).is_none());
    // 斜著看
    let hit = physics::raycast(&w, [0.5, 7.5, 0.5], [1.0, -1.0, 0.3], 6.0).unwrap();
    assert_eq!(hit.block[1], 5);
}

/// 量數字:`cargo test measure -- --nocapture`
#[test]
fn measure() {
    let r = 8;
    let start = std::time::Instant::now();
    let mut w = World::default();
    for cz in -r..=r {
        for cx in -r..=r {
            if cx * cx + cz * cz <= r * r {
                w.chunks.insert((cx, cz), terrain::generate((cx, cz), SEED));
            }
        }
    }
    let gen_t = start.elapsed();
    let n = w.chunks.len();
    let start = std::time::Instant::now();
    let mut faces = 0;
    for cp in w.chunks.keys().copied().collect::<Vec<_>>() {
        faces += mesh::build(&w, cp).faces();
    }
    let mesh_t = start.elapsed();
    let sizes: Vec<usize> = w.chunks.values().map(|c| save::encode(c).len()).collect();
    let max = *sizes.iter().max().unwrap();
    let avg = sizes.iter().sum::<usize>() / sizes.len();
    println!("視距 {r}:{n} 個區塊");
    println!("生成 {:?}(每個 {:?})", gen_t, gen_t / n as u32);
    println!("網格 {:?}(每個 {:?}),共 {faces} 面", mesh_t, mesh_t / n as u32);
    println!("一個區塊原始 {CHUNK_LEN} 位元組,壓縮後平均 {avg}、最大 {max}");
}
