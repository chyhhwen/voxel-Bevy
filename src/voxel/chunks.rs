//! 區塊:跟著玩家讀進、生成(背景做)、存回,液體流動,背景做網格再放進畫面

use crate::*;

pub(crate) fn chunk_of(p: [f32; 3]) -> ChunkPos {
    world::split(p[0].floor() as i32, p[2].floor() as i32).0
}

/// 一個區塊變了:它和旁邊八個都可能要重畫(火把光會跨區塊)
pub(crate) fn mark_around(world: &World, ch: &mut Chunks, cp: ChunkPos) {
    for dz in -1..=1 {
        for dx in -1..=1 {
            let n = (cp.0 + dx, cp.1 + dz);
            if world.chunks.contains_key(&n) {
                ch.pending.insert(n);
            }
        }
    }
}

/// 離你這麼多區塊的看得到嗎(要畫)。r:可視距離
pub(crate) fn in_view(dx: i32, dz: i32, r: i32) -> bool {
    dx * dx + dz * dz <= r * r
}

/// 要載入嗎:看得到的,加上它們旁邊那一圈。光會跨區塊,旁邊八個都在才畫得對;先多載入一圈,
/// 走過去時看得到的每一塊就只要畫一次(以前旁邊每多一塊就整個重畫)
pub(crate) fn wanted(dx: i32, dz: i32, r: i32) -> bool {
    in_view((dx.abs() - 1).max(0), (dz.abs() - 1).max(0), r)
}

/// 要載入的那些,用離你多少區塊表示
pub(crate) fn around(r: i32) -> impl Iterator<Item = ChunkPos> {
    let e = r + 1;
    (-e..=e).flat_map(move |dz| (-e..=e).map(move |dx| (dx, dz))).filter(move |&(dx, dz)| wanted(dx, dz, r))
}

/// 旁邊八個都載入了嗎
fn whole(world: &World, cp: ChunkPos) -> bool {
    (-1..=1).all(|dz| (-1..=1).all(|dx| world.chunks.contains_key(&(cp.0 + dx, cp.1 + dz))))
}

/// 從存檔讀一個區塊,沒有就生成
fn read_chunk(dir: &std::path::Path, tg: &terrain::Gen, cp: ChunkPos) -> world::Chunk {
    save::load(dir, tg, cp)
}

/// 讀好的區塊放進世界,叫它和旁邊的重畫
fn add_chunk(world: &mut World, ch: &mut Chunks, cp: ChunkPos, chunk: world::Chunk) {
    world.chunks.insert(cp, chunk);
    world.find_nails(cp);
    world.wake_chunk(cp);
    mark_around(world, ch, cp);
}

/// 馬上載入(或生成)一個區塊(房主要送區塊給客人時用)
pub(crate) fn load_chunk_now(g: &mut Game, cp: ChunkPos) {
    if !g.world.chunks.contains_key(&cp) {
        g.chunks.loads.remove(&cp);
        let c = read_chunk(&g.saves.dir, &g.terrain.0, cp);
        add_chunk(&mut g.world, &mut g.chunks, cp, c);
    }
}

/// 客人:房主送來(或照種子自己生)的一塊放進世界
pub(crate) fn put_chunk(world: &mut World, ch: &mut Chunks, cp: ChunkPos, chunk: world::Chunk) {
    if world.chunks.contains_key(&cp) {
        world.forget_chunk(cp);
    }
    world.chunks.insert(cp, chunk);
    world.find_nails(cp);
    mark_around(world, ch, cp);
}

/// 客人:房主說這塊太遠了,拿掉(不存檔;畫面上的實體交給呼叫的人拿掉)
pub(crate) fn drop_chunk(world: &mut World, ch: &mut Chunks, cp: ChunkPos) -> Vec<Entity> {
    if world.chunks.remove(&cp).is_none() {
        return Vec::new();
    }
    world.forget_chunk(cp);
    ch.torch.remove(&cp);
    ch.pending.remove(&cp);
    ch.tasks.remove(&cp);
    ch.entities.remove(&cp).map(|es| es.into_iter().flatten().collect()).unwrap_or_default()
}

/// 跟著玩家:背景讀好的放進世界,缺的交給背景讀(近的先),太遠的卸下(改過的存檔)
pub(crate) fn stream_chunks(mut commands: Commands, mut world: ResMut<World>, mut ch: ResMut<Chunks>, saves: Res<Saves>, terrain: Res<Terrain>, net: Res<mp::Net>, view: Res<view::View>, mut me: Single<&mut Me>) {
    let center = chunk_of(me.body.pos);
    let r = view.range(&net);
    let from = |cp: ChunkPos| (cp.0 - center.0, cp.1 - center.1);
    // 在朋友的世界:區塊是房主送來的(房主叫拿掉才拿掉),這裡不載入、不卸下、不存
    if !net.guest() {
        let mut got = Vec::new();
        ch.loads.retain(|&cp, task| {
            let (dx, dz) = from(cp);
            if !wanted(dx, dz, r) {
                return false; // 讀到一半你走遠了
            }
            match block_on(poll_once(task)) {
                Some(c) => {
                    got.push((cp, c));
                    false
                }
                None => true,
            }
        });
        for (cp, c) in got {
            add_chunk(&mut world, &mut ch, cp, c);
        }

        let mut missing: Vec<(i32, ChunkPos)> = around(r)
            .map(|(dx, dz)| (dx * dx + dz * dz, (center.0 + dx, center.1 + dz)))
            .filter(|(_, cp)| !world.chunks.contains_key(cp) && !ch.loads.contains_key(cp))
            .collect();
        missing.sort_unstable();
        let room = LOAD_TASKS.saturating_sub(ch.loads.len());
        for (_, cp) in missing.into_iter().take(room) {
            let (dir, tg) = (saves.dir.clone(), terrain.0.clone());
            ch.loads.insert(cp, AsyncComputeTaskPool::get().spawn(async move { read_chunk(&dir, &tg, cp) }));
        }

        // 比要載入的再遠一點才卸下,在邊界來回走不會一直卸下又載入。有客人看得到的區塊,房主一直載著
        let far: Vec<ChunkPos> = world
            .chunks
            .keys()
            .copied()
            .filter(|&cp| {
                let (dx, dz) = from(cp);
                dx * dx + dz * dz > (r + 3) * (r + 3) && !(net.host() && net.holds(cp))
            })
            .collect();
        for cp in far {
            let chunk = world.chunks.remove(&cp).unwrap();
            world.forget_chunk(cp);
            ch.torch.remove(&cp);
            ch.pending.remove(&cp);
            ch.tasks.remove(&cp);
            if chunk.dirty {
                save::chunk_later(&saves.dir, cp, chunk);
            }
            if let Some(es) = ch.entities.remove(&cp) {
                for e in es.into_iter().flatten() {
                    commands.entity(e).despawn();
                }
            }
        }
    }

    if !me.ready && world.chunks.contains_key(&center) {
        if !me.from_save {
            // 第一次進來:站在出生點的地面上
            let (x, z) = (me.body.pos[0].floor() as i32, me.body.pos[2].floor() as i32);
            let mut y = world::CH - 1;
            while y > 0 && !block::solid(world.get(x, y, z)) {
                y -= 1;
            }
            me.body.pos[1] = y as f32 + 1.0;
        }
        me.ready = true;
    }
}

/// 水和岩漿流動、沙子掉落、草地蔓延;改過的區塊排去重畫
pub(crate) fn simulate(time: Res<Time>, stage: Res<Stage>, mut world: ResMut<World>, mut ch: ResMut<Chunks>, clock: Res<Clock>, net: Res<mp::Net>) {
    let dt = time.delta_secs().min(0.1);
    // 在朋友的世界:水、草、作物都是房主算好傳來的;還在主畫面:水和草先不動
    if !net.guest() && *stage == Stage::Play {
        world.tick_liquids(dt);
        world.tick_grass(dt, clock.season() == 3);
    }
    let World { remesh, chunks, .. } = &mut *world;
    for cp in remesh.drain() {
        if chunks.contains_key(&cp) {
            ch.pending.insert(cp);
        }
    }
}

/// 要重畫的交給背景畫,近的先。旁邊八個還沒到齊的先等著;看不到的不畫,走近了再畫
pub(crate) fn start_meshing(mut ch: ResMut<Chunks>, world: Res<World>, net: Res<mp::Net>, view: Res<view::View>, me: Single<&Me>) {
    if ch.pending.is_empty() || ch.tasks.len() >= MESH_TASKS {
        return;
    }
    let c = chunk_of(me.body.pos);
    // 客人:房主送來的就這些,最外圈永遠等不到旁邊的,有什麼畫什麼。
    // 房主:客人身邊的也要畫,順便算的火把光,那邊生怪物要用
    let (guest, r) = (net.guest(), view.range(&net));
    let can = |cp: ChunkPos| if guest { true } else if in_view(cp.0 - c.0, cp.1 - c.1, r) { whole(&world, cp) } else { net.holds(cp) };
    let mut list: Vec<(i32, ChunkPos)> = ch
        .pending
        .iter()
        .filter(|&&cp| !ch.tasks.contains_key(&cp) && can(cp))
        .map(|&cp| ((cp.0 - c.0).pow(2) + (cp.1 - c.1).pow(2), cp))
        .collect();
    list.sort_unstable();
    let pool = AsyncComputeTaskPool::get();
    let room = MESH_TASKS - ch.tasks.len();
    for (_, cp) in list.into_iter().take(room) {
        ch.pending.remove(&cp);
        let pad = light::Pad::copy(&world, cp);
        let task = pool.spawn(async move {
            let mut pad = pad;
            pad.light();
            mesh::build(&pad)
        });
        ch.tasks.insert(cp, task);
    }
}

pub(crate) fn to_mesh(b: mesh::Buffers) -> Mesh {
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, b.pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, b.nrm);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, b.uv);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_1, b.uvb);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, b.col);
    m.insert_indices(Indices::U32(b.idx));
    m
}

/// 畫好的網格放上畫面(換掉舊的)
pub(crate) fn finish_meshing(mut commands: Commands, mut ch: ResMut<Chunks>, world: Res<World>, mut meshes: ResMut<Assets<Mesh>>) {
    let mut done = Vec::new();
    for (cp, task) in ch.tasks.iter_mut() {
        if let Some(data) = block_on(poll_once(task)) {
            done.push((*cp, data));
        }
    }
    for (cp, mut data) in done {
        ch.tasks.remove(&cp);
        if !world.chunks.contains_key(&cp) {
            continue;
        }
        ch.torch.insert(cp, std::mem::take(&mut data.torch));
        let old = ch.entities.remove(&cp).unwrap_or([None; 3]);
        for e in old.into_iter().flatten() {
            commands.entity(e).despawn();
        }
        let tf = Transform::from_xyz((cp.0 * CW) as f32, 0.0, (cp.1 * CW) as f32);
        let mut es = [None; 3];
        for (k, (buf, mat)) in [(data.solid, ch.solid.clone()), (data.blend, ch.blend.clone()), (data.deep, ch.solid.clone())].into_iter().enumerate() {
            if buf.is_empty() {
                continue;
            }
            let mut e = commands.spawn((Mesh3d(meshes.add(to_mesh(buf))), MeshMaterial3d(mat), tf));
            if k > 0 {
                e.insert(bevy::light::NotShadowCaster); // 水和玻璃不擋太陽,地底本來就照不到
            }
            es[k] = Some(e.id());
        }
        ch.entities.insert(cp, es);
    }
}

/// 在地面上時,離你這麼多區塊以外的地底不畫(看不到)
const DEEP_NEAR: i32 = 4;
/// 眼睛低於這個高度就當作在地底,全部都畫
const DEEP_EYE: f32 = 12.0;

/// 地底的網格要不要畫。洞穴的面跟地面以上差不多多,在地面上走的時候不用全部畫
pub(crate) fn show_deep(ch: Res<Chunks>, me: Single<&Me>, mut vis: Query<&mut Visibility>) {
    let c = chunk_of(me.body.pos);
    let down = me.body.pos[1] < DEEP_EYE;
    for (cp, es) in &ch.entities {
        let Some(mut v) = es[2].and_then(|e| vis.get_mut(e).ok()) else { continue };
        let near = (cp.0 - c.0).pow(2) + (cp.1 - c.1).pow(2) <= DEEP_NEAR * DEEP_NEAR;
        v.set_if_neq(if down || near { Visibility::Inherited } else { Visibility::Hidden });
    }
}
