//! 區塊:跟著玩家讀進、生成、存回,液體流動,背景做網格再放進畫面(從 main.rs 搬出來,內容沒改)

use super::*;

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

/// 載入視距內缺的區塊(近的先),卸下太遠的(改過的先存檔)
/// 馬上載入(或生成)一個區塊(房主要送區塊給客人時用)
pub(crate) fn load_chunk_now(g: &mut Game, cp: ChunkPos) {
    if !g.world.chunks.contains_key(&cp) {
        load_chunk(&mut g.world, &mut g.chunks, &g.saves, &g.terrain, cp);
    }
}

/// 從存檔讀一個區塊(沒有就生成),叫旁邊的區塊重畫
pub(crate) fn load_chunk(world: &mut World, ch: &mut Chunks, saves: &Saves, terrain: &Terrain, cp: ChunkPos) {
    let chunk = save::load_chunk(&saves.dir, cp).unwrap_or_else(|| terrain.0.generate(cp));
    world.chunks.insert(cp, chunk);
    world.wake_chunk(cp);
    mark_around(world, ch, cp);
}

/// 客人:房主送來(或照種子自己生)的一塊放進世界
pub(crate) fn put_chunk(world: &mut World, ch: &mut Chunks, cp: ChunkPos, chunk: world::Chunk) {
    if world.chunks.contains_key(&cp) {
        world.forget_chunk(cp);
    }
    world.chunks.insert(cp, chunk);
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

pub(crate) fn stream_chunks(mut commands: Commands, mut world: ResMut<World>, mut ch: ResMut<Chunks>, saves: Res<Saves>, terrain: Res<Terrain>, net: Res<mp::Net>, mut me: Single<&mut Me>) {
    let center = chunk_of(me.body.pos);
    let mut missing: Vec<(i32, ChunkPos)> = Vec::new();
    // 在朋友的世界:區塊是房主送來的(房主叫拿掉才拿掉),這裡不載入、不卸下、不存
    let guest = net.guest();
    let host = net.host();
    for dz in -VIEW..=VIEW {
        for dx in -VIEW..=VIEW {
            let d2 = dx * dx + dz * dz;
            let cp = (center.0 + dx, center.1 + dz);
            if d2 <= VIEW * VIEW && !guest && !world.chunks.contains_key(&cp) {
                missing.push((d2, cp));
            }
        }
    }
    missing.sort_unstable();
    for &(_, cp) in missing.iter().take(LOAD_PER_FRAME) {
        load_chunk(&mut world, &mut ch, &saves, &terrain, cp);
    }

    let far: Vec<ChunkPos> = world
        .chunks
        .keys()
        .copied()
        .filter(|cp| {
            let (dx, dz) = (cp.0 - center.0, cp.1 - center.1);
            // 客人不自己載區塊(房主送來的才有);房主那邊有客人看得到的區塊一直載著
            !guest && !(host && net.holds(*cp)) && dx * dx + dz * dz > (VIEW + 2) * (VIEW + 2)
        })
        .collect();
    for cp in far {
        let chunk = world.chunks.remove(&cp).unwrap();
        world.forget_chunk(cp);
        ch.torch.remove(&cp);
        ch.pending.remove(&cp);
        ch.tasks.remove(&cp);
        if chunk.dirty
            && let Err(e) = save::save_chunk(&saves.dir, cp, &chunk)
        {
            error!("存檔失敗 {cp:?}: {e}");
        }
        if let Some(es) = ch.entities.remove(&cp) {
            for e in es.into_iter().flatten() {
                commands.entity(e).despawn();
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

/// 水和岩漿流動、沙子掉落、草地蔓延
/// 水流、草長;改過的區塊排去重畫
pub(crate) fn simulate(time: Res<Time>, mut world: ResMut<World>, mut ch: ResMut<Chunks>, clock: Res<Clock>, net: Res<mp::Net>) {
    let dt = time.delta_secs().min(0.1);
    // 在朋友的世界:水、草、作物都是房主算好傳來的
    if !net.guest() {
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

pub(crate) fn start_meshing(mut ch: ResMut<Chunks>, world: Res<World>, me: Single<&Me>) {
    if ch.pending.is_empty() || ch.tasks.len() >= MESH_TASKS {
        return;
    }
    let c = chunk_of(me.body.pos);
    let mut list: Vec<(i32, ChunkPos)> = ch
        .pending
        .iter()
        .filter(|cp| !ch.tasks.contains_key(cp))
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
        let old = ch.entities.remove(&cp).unwrap_or([None, None]);
        for e in old.into_iter().flatten() {
            commands.entity(e).despawn();
        }
        let tf = Transform::from_xyz((cp.0 * CW) as f32, 0.0, (cp.1 * CW) as f32);
        let mut es = [None, None];
        for (k, (buf, mat)) in [(data.solid, ch.solid.clone()), (data.blend, ch.blend.clone())].into_iter().enumerate() {
            if buf.is_empty() {
                continue;
            }
            let mut e = commands.spawn((Mesh3d(meshes.add(to_mesh(buf))), MeshMaterial3d(mat), tf));
            if k == 1 {
                e.insert(bevy::light::NotShadowCaster); // 水和玻璃不擋太陽
            }
            es[k] = Some(e.id());
        }
        ch.entities.insert(cp, es);
    }
}
