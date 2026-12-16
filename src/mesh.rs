//! 把一個區塊變成三角形:只畫旁邊是空氣的那一面。
//! 每一面的亮度直接烤進頂點顏色(上亮、下暗、側面中間),所以不用打光。

use crate::block;
use crate::world::{CH, CW, ChunkPos, World};

#[derive(Default)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn faces(&self) -> usize {
        self.positions.len() / 4
    }
}

/// 六個面:法向量、四個角(逆時針,從外面看)、亮度。
const FACES: [([i32; 3], [[f32; 3]; 4], f32); 6] = [
    ([1, 0, 0], [[1., 0., 1.], [1., 0., 0.], [1., 1., 0.], [1., 1., 1.]], 0.80),
    ([-1, 0, 0], [[0., 0., 0.], [0., 0., 1.], [0., 1., 1.], [0., 1., 0.]], 0.80),
    ([0, 1, 0], [[0., 1., 1.], [1., 1., 1.], [1., 1., 0.], [0., 1., 0.]], 1.00),
    ([0, -1, 0], [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]], 0.50),
    ([0, 0, 1], [[0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]], 0.65),
    ([0, 0, -1], [[1., 0., 0.], [0., 0., 0.], [0., 1., 0.], [1., 1., 0.]], 0.65),
];

/// 頂點座標是區塊內的座標,實體再用 Transform 移到區塊位置。
pub fn build(world: &World, cp: ChunkPos) -> MeshData {
    let mut m = MeshData::default();
    let Some(chunk) = world.chunks.get(&cp) else { return m };
    let (bx, bz) = (cp.0 * CW, cp.1 * CW);
    for y in 0..CH {
        for z in 0..CW {
            for x in 0..CW {
                let id = chunk.get(x, y, z);
                if !block::is_solid(id) {
                    continue;
                }
                for (n, corners, shade) in FACES.iter() {
                    let (nx, ny, nz) = (x + n[0], y + n[1], z + n[2]);
                    // 區塊內就直接查,貼邊才問世界(鄰居沒載入時當實心,不畫)
                    let neighbor = if (0..CW).contains(&nx) && (0..CW).contains(&nz) && (0..CH).contains(&ny) {
                        chunk.get(nx, ny, nz)
                    } else {
                        world.get(bx + nx, ny, bz + nz)
                    };
                    if block::is_solid(neighbor) {
                        continue;
                    }
                    // 顏色表寫的是 sRGB,頂點顏色要線性值,不轉的話整片會偏白
                    let c = block::color(id, n[1] == 1).map(|v| (v * shade).powf(2.2));
                    let col = [c[0], c[1], c[2], 1.0];
                    let base = m.positions.len() as u32;
                    for p in corners {
                        m.positions.push([x as f32 + p[0], y as f32 + p[1], z as f32 + p[2]]);
                        m.normals.push([n[0] as f32, n[1] as f32, n[2] as f32]);
                        m.colors.push(col);
                    }
                    m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }
    }
    m
}
