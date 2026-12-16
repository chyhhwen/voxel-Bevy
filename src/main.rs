//! VOXEL 電腦版骨架:分區塊的方塊世界、第一人稱走動、挖放方塊、存檔寫硬碟。
//! 遊戲邏輯(世界、地形、網格、碰撞、存檔)在其他檔案,不依賴 Bevy;這裡只負責接上畫面和輸入。

mod block;
mod mesh;
mod physics;
mod save;
mod terrain;
mod world;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bevy::asset::RenderAssetUsages;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use world::{CW, ChunkPos, World};

/// 視距(區塊半徑)。8 = 周圍約 200 個區塊、半徑 128 格。
const VIEW: i32 = 8;
/// 每幀最多生成或讀入幾個區塊,避免一次全做卡住畫面。
const LOAD_PER_FRAME: usize = 4;
const SEED: u32 = 20_261_216;
const REACH: f32 = 6.0;
const WALK: f32 = 4.3;
const RUN: f32 = 6.5;
const MOUSE_SENS: f32 = 0.0025;
const SKY: Color = Color::srgb(0.55, 0.75, 0.95);

#[derive(Resource)]
struct Voxels {
    world: World,
    entities: HashMap<ChunkPos, Entity>,
    remesh: HashSet<ChunkPos>,
    dir: PathBuf,
    material: Handle<StandardMaterial>,
}

#[derive(Component)]
struct Player {
    /// 腳底中心
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
    slot: usize,
    /// 腳下的區塊載入了才開始算物理,不然會卡在「沒載入當實心」的地方
    ready: bool,
    /// 有沒有讀到存檔的位置(沒有就等出生區塊生成後站到地面上)
    from_save: bool,
}

#[derive(Component)]
struct Hud;

#[derive(Resource)]
struct AutoSave(Timer);

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "VOXEL".into(), ..default() }),
            ..default()
        }))
        .insert_resource(ClearColor(SKY))
        .insert_resource(AutoSave(Timer::from_seconds(5.0, TimerMode::Repeating)))
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (grab_cursor, look, stream_chunks, remesh, movement, interact, hud, autosave).chain(),
        )
        .add_systems(Last, save_on_exit)
        .add_systems(Update, screenshot_and_quit.run_if(|| std::env::var_os("VOXEL_SHOT").is_some()))
        .run();
}

fn save_dir() -> PathBuf {
    PathBuf::from("saves").join("world1")
}

fn setup(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let dir = save_dir();
    // 方塊顏色在頂點顏色裡,材質本身是白色、不打光
    let material = materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, ..default() });
    commands.insert_resource(Voxels {
        world: World::default(),
        entities: HashMap::new(),
        remesh: HashSet::new(),
        dir: dir.clone(),
        material,
    });

    let saved = save::load_player(&dir);
    let (pos, yaw, pitch, slot) = match saved {
        Some(v) => (Vec3::new(v[0], v[1], v[2]), v[3], v[4], (v[5] as usize).min(block::HOTBAR.len() - 1)),
        None => (Vec3::new(8.5, 0.0, 8.5), 0.0, -0.2, 0),
    };
    commands.spawn((
        Camera3d::default(),
        Transform::from_translation(pos + Vec3::Y * physics::EYE),
        DistanceFog {
            color: SKY,
            falloff: FogFalloff::Linear { start: (VIEW - 3) as f32 * CW as f32, end: (VIEW - 1) as f32 * CW as f32 },
            ..default()
        },
        Player { pos, vel: Vec3::ZERO, yaw, pitch, on_ground: false, slot, ready: false, from_save: saved.is_some() },
    ));

    // 準心
    commands
        .spawn(Node {
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|p| {
            p.spawn((Text::new("+"), TextFont { font_size: FontSize::Px(28.0), ..default() }));
        });
    // 左上角說明和快捷欄
    commands.spawn((
        Text::new(""),
        TextFont { font_size: FontSize::Px(16.0), ..default() },
        Node { position_type: PositionType::Absolute, left: px(10), top: px(8), ..default() },
        Hud,
    ));
}

fn grabbed(c: &CursorOptions) -> bool {
    c.grab_mode != CursorGrabMode::None
}

/// 點畫面抓住滑鼠,Esc 放開。
fn grab_cursor(
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    } else if mouse.just_pressed(MouseButton::Left) && !grabbed(&cursor) {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
}

fn look(
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    motion: Res<AccumulatedMouseMotion>,
    mut player: Single<&mut Player>,
) {
    if !grabbed(&cursor) {
        return;
    }
    let d = motion.delta;
    player.yaw -= d.x * MOUSE_SENS;
    player.pitch = (player.pitch - d.y * MOUSE_SENS).clamp(-1.55, 1.55);
}

fn chunk_of(p: Vec3) -> ChunkPos {
    world::split(p.x.floor() as i32, p.z.floor() as i32).0
}

/// 載入視距內缺的區塊(近的先),卸下太遠的(改過的先存檔)。
fn stream_chunks(mut commands: Commands, mut vox: ResMut<Voxels>, mut player: Single<&mut Player>) {
    let center = chunk_of(player.pos);
    let mut missing: Vec<(i32, ChunkPos)> = Vec::new();
    for dz in -VIEW..=VIEW {
        for dx in -VIEW..=VIEW {
            let d2 = dx * dx + dz * dz;
            let cp = (center.0 + dx, center.1 + dz);
            if d2 <= VIEW * VIEW && !vox.world.chunks.contains_key(&cp) {
                missing.push((d2, cp));
            }
        }
    }
    missing.sort_unstable();
    for &(_, cp) in missing.iter().take(LOAD_PER_FRAME) {
        let chunk = save::load_chunk(&vox.dir, cp).unwrap_or_else(|| terrain::generate(cp, SEED));
        vox.world.chunks.insert(cp, chunk);
        vox.remesh.insert(cp);
        for n in [(cp.0 + 1, cp.1), (cp.0 - 1, cp.1), (cp.0, cp.1 + 1), (cp.0, cp.1 - 1)] {
            if vox.world.chunks.contains_key(&n) {
                vox.remesh.insert(n);
            }
        }
    }

    let far: Vec<ChunkPos> = vox
        .world
        .chunks
        .keys()
        .copied()
        .filter(|cp| {
            let (dx, dz) = (cp.0 - center.0, cp.1 - center.1);
            dx * dx + dz * dz > (VIEW + 2) * (VIEW + 2)
        })
        .collect();
    for cp in far {
        let chunk = vox.world.chunks.remove(&cp).unwrap();
        if chunk.dirty {
            if let Err(e) = save::save_chunk(&vox.dir, cp, &chunk) {
                error!("存檔失敗 {cp:?}: {e}");
            }
        }
        if let Some(e) = vox.entities.remove(&cp) {
            commands.entity(e).despawn();
        }
    }

    if !player.ready && vox.world.chunks.contains_key(&center) {
        if !player.from_save {
            let (x, z) = (player.pos.x.floor() as i32, player.pos.z.floor() as i32);
            let mut y = world::CH - 1;
            while y > 0 && !vox.world.solid(x, y, z) {
                y -= 1;
            }
            player.pos.y = y as f32 + 1.0;
        }
        player.ready = true;
    }
}

fn remesh(mut commands: Commands, mut vox: ResMut<Voxels>, mut meshes: ResMut<Assets<Mesh>>) {
    let todo: Vec<ChunkPos> = vox.remesh.drain().collect();
    for cp in todo {
        if !vox.world.chunks.contains_key(&cp) {
            continue;
        }
        let data = mesh::build(&vox.world, cp);
        if data.faces() == 0 {
            if let Some(e) = vox.entities.remove(&cp) {
                commands.entity(e).despawn();
            }
            continue;
        }
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, data.positions);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, data.colors);
        m.insert_indices(Indices::U32(data.indices));
        let handle = meshes.add(m);
        match vox.entities.get(&cp) {
            Some(&e) => {
                commands.entity(e).insert(Mesh3d(handle));
            }
            None => {
                let e = commands
                    .spawn((
                        Mesh3d(handle),
                        MeshMaterial3d(vox.material.clone()),
                        Transform::from_xyz((cp.0 * CW) as f32, 0.0, (cp.1 * CW) as f32),
                    ))
                    .id();
                vox.entities.insert(cp, e);
            }
        }
    }
}

fn movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    vox: Res<Voxels>,
    player: Single<(&mut Player, &mut Transform)>,
) {
    let (mut p, mut tf) = player.into_inner();
    let dt = time.delta_secs().min(0.05);
    if p.ready {
        let (s, c) = p.yaw.sin_cos();
        let forward = Vec3::new(-s, 0.0, -c);
        let right = Vec3::new(c, 0.0, -s);
        let mut wish = Vec3::ZERO;
        if keys.pressed(KeyCode::KeyW) { wish += forward; }
        if keys.pressed(KeyCode::KeyS) { wish -= forward; }
        if keys.pressed(KeyCode::KeyD) { wish += right; }
        if keys.pressed(KeyCode::KeyA) { wish -= right; }
        let speed = if keys.pressed(KeyCode::ShiftLeft) { RUN } else { WALK };
        let horiz = wish.normalize_or_zero() * speed;
        p.vel.x = horiz.x;
        p.vel.z = horiz.z;
        if p.on_ground && keys.pressed(KeyCode::Space) {
            p.vel.y = physics::JUMP_V;
        }
        p.vel.y -= physics::GRAVITY * dt;
        let delta = p.vel * dt;
        let (np, hit) = physics::move_body(&vox.world, p.pos.to_array(), delta.to_array());
        p.on_ground = hit[1] && delta.y < 0.0;
        if hit[1] {
            p.vel.y = 0.0;
        }
        p.pos = Vec3::from_array(np);
    }
    tf.translation = p.pos + Vec3::Y * physics::EYE;
    tf.rotation = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.0);
}

/// 左鍵挖、右鍵放、1–6 換方塊;看著的方塊畫外框。
fn interact(
    mut vox: ResMut<Voxels>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    player: Single<(&mut Player, &Transform)>,
    mut gizmos: Gizmos,
) {
    let (mut p, tf) = player.into_inner();
    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6];
    for (i, k) in digits.iter().enumerate() {
        if keys.just_pressed(*k) {
            p.slot = i;
        }
    }
    if !grabbed(&cursor) || !p.ready {
        return;
    }
    let Some(hit) = physics::raycast(&vox.world, tf.translation.to_array(), tf.forward().to_array(), REACH) else {
        return;
    };
    let [x, y, z] = hit.block;
    gizmos.cube(
        Transform::from_xyz(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5).with_scale(Vec3::splat(1.002)),
        Color::BLACK,
    );
    let changed = if mouse.just_pressed(MouseButton::Left) {
        if block::is_unbreakable(vox.world.get(x, y, z)) {
            vec![]
        } else {
            vox.world.set(x, y, z, block::AIR)
        }
    } else if mouse.just_pressed(MouseButton::Right) {
        let [nx, ny, nz] = [x + hit.normal[0], y + hit.normal[1], z + hit.normal[2]];
        let id = block::HOTBAR[p.slot];
        // 先放看看,會卡到自己就收回
        let changed = vox.world.set(nx, ny, nz, id);
        if physics::body_hits(&vox.world, p.pos.to_array()) {
            vox.world.set(nx, ny, nz, block::AIR);
            vec![]
        } else {
            changed
        }
    } else {
        vec![]
    };
    vox.remesh.extend(changed);
}

fn hud(cursor: Single<&CursorOptions, With<PrimaryWindow>>, player: Single<&Player>, mut text: Single<&mut Text, With<Hud>>) {
    let bar: Vec<String> = block::HOTBAR
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            if i == player.slot { format!("[{} {}]", i + 1, block::name(id)) } else { format!(" {} {} ", i + 1, block::name(id)) }
        })
        .collect();
    let help = if grabbed(&cursor) {
        "WASD move  Shift run  Space jump  LMB dig  RMB place  1-6 block  Esc release mouse"
    } else {
        "Click to play"
    };
    let p = player.pos;
    text.0 = format!("{help}\n{}\nx {:.1}  y {:.1}  z {:.1}", bar.join(""), p.x, p.y, p.z);
}

fn save_all(vox: &mut Voxels, p: &Player) {
    let dir = vox.dir.clone();
    let mut n = 0;
    for (cp, chunk) in vox.world.chunks.iter_mut() {
        if chunk.dirty {
            match save::save_chunk(&dir, *cp, chunk) {
                Ok(()) => {
                    chunk.dirty = false;
                    n += 1;
                }
                Err(e) => error!("存檔失敗 {cp:?}: {e}"),
            }
        }
    }
    if p.ready {
        let v = [p.pos.x, p.pos.y, p.pos.z, p.yaw, p.pitch, p.slot as f32];
        if let Err(e) = save::save_player(&dir, v) {
            error!("玩家存檔失敗: {e}");
        }
    }
    if n > 0 {
        info!("存了 {n} 個區塊");
    }
}

fn autosave(time: Res<Time>, mut timer: ResMut<AutoSave>, mut vox: ResMut<Voxels>, player: Single<&Player>) {
    if timer.0.tick(time.delta()).just_finished() {
        save_all(&mut vox, &player);
    }
}

fn save_on_exit(mut exit: MessageReader<AppExit>, mut vox: ResMut<Voxels>, player: Query<&Player>) {
    if exit.read().next().is_some() {
        if let Ok(p) = player.single() {
            save_all(&mut vox, p);
        }
    }
}

/// 測試用:設了環境變數 VOXEL_SHOT=<檔名> 就在第 8 秒截圖、第 11 秒結束。平常玩不會跑。
fn screenshot_and_quit(time: Res<Time>, mut commands: Commands, mut shot: Local<bool>, mut exit: MessageWriter<AppExit>) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    let t = time.elapsed_secs();
    if t > 8.0 && !*shot {
        *shot = true;
        let path = std::env::var("VOXEL_SHOT").unwrap();
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
    if t > 11.0 {
        exit.write(AppExit::Success);
    }
}
