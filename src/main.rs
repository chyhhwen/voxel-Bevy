//! VOXEL 電腦版。遊戲邏輯(方塊、地形、世界、光、網格、物理、存檔)在其他檔案,不依賴 Bevy;
//! 這裡只負責接上畫面、輸入、日夜和介面。

mod block;
mod edit;
mod light;
mod mesh;
mod physics;
mod save;
mod terrain;
mod textures;
mod world;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use bevy::shader::ShaderRef;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use bevy::text::FontSize;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use world::{CW, ChunkPos, World};

/// 視距(區塊半徑)。8 = 周圍約 200 個區塊、半徑 128 格。網頁版整個世界是 256 × 256。
const VIEW: i32 = 8;
/// 每幀最多生成或讀入幾個區塊,避免一次全做卡住畫面
const LOAD_PER_FRAME: usize = 4;
/// 同時在背景畫幾個區塊
const MESH_TASKS: usize = 12;
const SEED: u32 = 20_261_216;
const MOUSE_SENS: f32 = 0.0025;
const SEASONS: [&str; 4] = ["春", "夏", "秋", "冬"];
const WEATHER: [&str; 3] = ["晴", "雨", "雪"];
const DAYS_PER_SEASON: u32 = 2;

// ---- 方塊的材質:自己寫的著色器 ----

#[derive(ShaderType, Clone, Copy, Default, Debug)]
struct VoxelUniform {
    sun: Vec4,
    zen: Vec4,
    hor: Vec4,
    fog: Vec4,
    grass: Vec4,
    leaf: Vec4,
    leaf2: Vec4,
    eye: Vec4,
    cloud: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct VoxelMaterial {
    #[uniform(0)]
    u: VoxelUniform,
    #[texture(1, dimension = "2d_array")]
    #[sampler(2)]
    tex: Handle<Image>,
    /// 半透明(水、玻璃)的那一份
    blend: bool,
}

impl Material for VoxelMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/voxel.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        if self.blend { AlphaMode::Blend } else { AlphaMode::Opaque }
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

// ---- 遊戲狀態 ----

#[derive(Resource)]
struct Game {
    world: World,
    terrain_gen: Arc<terrain::Gen>,
    /// 每個區塊的兩個網格(不透明、半透明)
    entities: HashMap<ChunkPos, [Option<Entity>; 2]>,
    tasks: HashMap<ChunkPos, Task<mesh::MeshData>>,
    pending: HashSet<ChunkPos>,
    dir: PathBuf,
    solid: Handle<VoxelMaterial>,
    blend: Handle<VoxelMaterial>,
    day: u32,
    tod: f32,
    weather: u8,
    rng: u32,
    cloud_t: f32,
}

impl Game {
    fn season(&self) -> usize {
        (((self.day - 1) / DAYS_PER_SEASON) % 4) as usize
    }
    fn rnd(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }
}

#[derive(Component)]
struct Me {
    body: physics::Player,
    yaw: f32,
    pitch: f32,
    slot: usize,
    jump_cd: f32,
    /// 腳下的區塊載入了才開始算物理
    ready: bool,
    from_save: bool,
}

#[derive(Component)]
struct Hud;
#[derive(Component)]
struct HudBar;
#[derive(Component)]
struct HudAim;
#[derive(Component)]
struct SkyBox;
#[derive(Component)]
struct Drop {
    x: f32,
    y: f32,
    ph: f32,
}

#[derive(Resource)]
struct AutoSave(Timer);

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window { title: "VOXEL".into(), ..default() }),
                ..default()
            }),
            MaterialPlugin::<VoxelMaterial>::default(),
        ))
        .insert_resource(ClearColor(Color::srgb(0.55, 0.7, 0.9)))
        .insert_resource(AutoSave(Timer::from_seconds(5.0, TimerMode::Repeating)))
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (grab_cursor, look, stream_chunks, clock, movement, interact, simulate, start_meshing, finish_meshing, hud, weather_fx, autosave)
                .chain(),
        )
        .add_systems(Last, save_on_exit)
        .add_systems(Update, screenshot_and_quit.run_if(|| std::env::var_os("VOXEL_SHOT").is_some()))
        .run();
}

fn save_dir() -> PathBuf {
    PathBuf::from("saves").join("main")
}

/// 256 層 16×16 材質,加上 8、4、2、1 像素的縮小版(遠處才不會閃)
fn texture_array() -> Image {
    let base = textures::make();
    let t = textures::TEX;
    let mut data = Vec::with_capacity(base.len() * 4 / 3 + 1024);
    for l in 0..textures::LAYERS {
        let mut cur: Vec<[f32; 4]> = (0..t * t)
            .map(|i| {
                let o = (l * t * t + i) * 4;
                [base[o] as f32, base[o + 1] as f32, base[o + 2] as f32, base[o + 3] as f32]
            })
            .collect();
        let mut size = t;
        loop {
            for p in &cur {
                data.extend(p.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
            }
            if size == 1 {
                break;
            }
            let half = size / 2;
            let mut next = Vec::with_capacity(half * half);
            for y in 0..half {
                for x in 0..half {
                    let ps = [cur[2 * y * size + 2 * x], cur[2 * y * size + 2 * x + 1], cur[(2 * y + 1) * size + 2 * x], cur[(2 * y + 1) * size + 2 * x + 1]];
                    let a: f32 = ps.iter().map(|p| p[3]).sum();
                    let mut c = [0.0, 0.0, 0.0, a / 4.0];
                    for p in ps {
                        let w = if a > 0.0 { p[3] / a } else { 0.25 };
                        for k in 0..3 {
                            c[k] += p[k] * w;
                        }
                    }
                    next.push(c);
                }
            }
            cur = next;
            size = half;
        }
    }
    let mut img = Image::new_uninit(
        Extent3d { width: t as u32, height: t as u32, depth_or_array_layers: textures::LAYERS as u32 },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = 5;
    img.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// 天空:跟著相機的大盒子,內側朝裡,著色器看到旗標就畫天空
fn sky_mesh() -> Mesh {
    let s = 400.0;
    let mut pos = Vec::new();
    let mut idx = Vec::new();
    let corners = |d: usize| -> [[f32; 3]; 4] {
        match d {
            0 => [[s, -s, -s], [s, -s, s], [s, s, s], [s, s, -s]],
            1 => [[-s, -s, s], [-s, -s, -s], [-s, s, -s], [-s, s, s]],
            2 => [[-s, s, -s], [s, s, -s], [s, s, s], [-s, s, s]],
            3 => [[-s, -s, -s], [-s, -s, s], [s, -s, s], [s, -s, -s]],
            4 => [[s, -s, s], [-s, -s, s], [-s, s, s], [s, s, s]],
            _ => [[-s, -s, -s], [s, -s, -s], [s, s, -s], [-s, s, -s]],
        }
    };
    for d in 0..6 {
        let b = pos.len() as u32;
        pos.extend(corners(d));
        idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    let n = pos.len();
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n]);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]; n]);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0f32, 0.0]; n]);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32, 0.0, 0.0, mesh::F_SKY as f32 / 255.0]; n]);
    m.insert_indices(Indices::U32(idx));
    m
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<VoxelMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<AssetServer>,
) {
    let dir = save_dir();
    let tex = images.add(texture_array());
    let solid = materials.add(VoxelMaterial { u: VoxelUniform::default(), tex: tex.clone(), blend: false });
    let blend = materials.add(VoxelMaterial { u: VoxelUniform::default(), tex, blend: true });
    let saved = save::load_player(&dir);
    let (day, tod, weather) = match saved {
        Some(v) => ((v[6] as u32).max(1), v[7].rem_euclid(1.0), (v[8] as u8).min(2)),
        None => (1, 0.35, 0),
    };
    commands.insert_resource(Game {
        world: World::default(),
        terrain_gen: Arc::new(terrain::Gen::new(SEED)),
        entities: HashMap::new(),
        tasks: HashMap::new(),
        pending: HashSet::new(),
        dir,
        solid: solid.clone(),
        blend,
        day,
        tod,
        weather,
        rng: 12345,
        cloud_t: 0.0,
    });

    let (pos, yaw, pitch, slot) = match saved {
        Some(v) => ([v[0], v[1], v[2]], v[3], v[4], (v[5] as usize).min(block::HOTBAR.len() - 1)),
        None => ([0.5, 0.0, 0.5], 0.0, -0.2, 0),
    };
    commands.spawn((
        Camera3d::default(),
        Tonemapping::None,
        DebandDither::Disabled,
        Transform::from_xyz(pos[0], pos[1] + physics::EYE, pos[2]),
        Me { body: physics::Player::new(pos), yaw, pitch, slot, jump_cd: 0.0, ready: false, from_save: saved.is_some() },
    ));
    commands.spawn((Mesh3d(meshes.add(sky_mesh())), MeshMaterial3d(solid), Transform::default(), SkyBox));

    let font: Handle<Font> = assets.load("fonts/voxel-tc.otf");
    let tf = |px: f32| TextFont { font: font.clone().into(), font_size: FontSize::Px(px), ..default() };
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
            p.spawn((Text::new("+"), tf(28.0)));
        });
    // 左上:日子、季節、時間、區域
    commands.spawn((
        Text::new(""),
        tf(17.0),
        TextShadow::default(),
        Node { position_type: PositionType::Absolute, left: px(10), top: px(8), ..default() },
        Hud,
    ));
    // 下面:看著的方塊、快捷欄
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: px(14),
            width: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(6),
            ..default()
        })
        .with_children(|p| {
            p.spawn((Text::new(""), tf(17.0), TextShadow::default(), HudAim));
            p.spawn((Text::new(""), tf(18.0), TextShadow::default(), HudBar));
        });
    // 雨和雪(畫面上的小點,跟網頁版一樣畫在最上層)
    for i in 0..160 {
        let x = (i as f32 * 97.31) % 1.0;
        commands.spawn((
            Node { position_type: PositionType::Absolute, width: px(1.6), height: px(1.6), display: Display::None, ..default() },
            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
            Drop { x: x * 1920.0, y: (i as f32 * 37.7) % 1080.0, ph: i as f32 * 1.7 },
        ));
    }
}

fn grabbed(c: &CursorOptions) -> bool {
    c.grab_mode != CursorGrabMode::None
}

/// 點畫面抓住滑鼠,Esc 放開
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

fn look(cursor: Single<&CursorOptions, With<PrimaryWindow>>, motion: Res<AccumulatedMouseMotion>, mut me: Single<&mut Me>) {
    if !grabbed(&cursor) {
        return;
    }
    let d = motion.delta;
    me.yaw -= d.x * MOUSE_SENS;
    me.pitch = (me.pitch - d.y * MOUSE_SENS).clamp(-1.55, 1.55);
}

fn chunk_of(p: [f32; 3]) -> ChunkPos {
    world::split(p[0].floor() as i32, p[2].floor() as i32).0
}

/// 一個區塊變了:它和旁邊八個都可能要重畫(火把光會跨區塊)
fn mark_around(g: &mut Game, cp: ChunkPos) {
    for dz in -1..=1 {
        for dx in -1..=1 {
            let n = (cp.0 + dx, cp.1 + dz);
            if g.world.chunks.contains_key(&n) {
                g.pending.insert(n);
            }
        }
    }
}

/// 載入視距內缺的區塊(近的先),卸下太遠的(改過的先存檔)
fn stream_chunks(mut commands: Commands, mut g: ResMut<Game>, mut me: Single<&mut Me>) {
    let center = chunk_of(me.body.pos);
    let mut missing: Vec<(i32, ChunkPos)> = Vec::new();
    for dz in -VIEW..=VIEW {
        for dx in -VIEW..=VIEW {
            let d2 = dx * dx + dz * dz;
            let cp = (center.0 + dx, center.1 + dz);
            if d2 <= VIEW * VIEW && !g.world.chunks.contains_key(&cp) {
                missing.push((d2, cp));
            }
        }
    }
    missing.sort_unstable();
    for &(_, cp) in missing.iter().take(LOAD_PER_FRAME) {
        let chunk = save::load_chunk(&g.dir, cp).unwrap_or_else(|| g.terrain_gen.generate(cp));
        g.world.chunks.insert(cp, chunk);
        g.world.wake_chunk(cp);
        mark_around(&mut g, cp);
    }

    let far: Vec<ChunkPos> = g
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
        let chunk = g.world.chunks.remove(&cp).unwrap();
        g.world.forget_chunk(cp);
        g.pending.remove(&cp);
        g.tasks.remove(&cp);
        if chunk.dirty
            && let Err(e) = save::save_chunk(&g.dir, cp, &chunk)
        {
            error!("存檔失敗 {cp:?}: {e}");
        }
        if let Some(es) = g.entities.remove(&cp) {
            for e in es.into_iter().flatten() {
                commands.entity(e).despawn();
            }
        }
    }

    if !me.ready && g.world.chunks.contains_key(&center) {
        if !me.from_save {
            // 第一次進來:站在出生點的地面上
            let (x, z) = (me.body.pos[0].floor() as i32, me.body.pos[2].floor() as i32);
            let mut y = world::CH - 1;
            while y > 0 && !block::solid(g.world.get(x, y, z)) {
                y -= 1;
            }
            me.body.pos[1] = y as f32 + 1.0;
        }
        me.ready = true;
    }
}

/// 季節的顏色:草、樹葉、一部分的樹(春天開花、秋天紅葉),在一季的第一個早上慢慢換過去
fn season_look(g: &Game) -> ([f32; 3], [f32; 3], [f32; 3], f32, f32) {
    const TG: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [0.92, 1.03, 0.78], [1.45, 1.0, 0.58], [1.2, 0.95, 0.74]];
    const TL: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [0.84, 0.96, 0.8], [1.84, 0.64, 0.19], [0.8, 0.94, 1.0]];
    const TL2: [[f32; 3]; 4] = [[2.17, 0.87, 1.71], [0.84, 0.96, 0.8], [1.95, 0.35, 0.19], [0.8, 0.94, 1.0]];
    const TM: [f32; 4] = [0.16, 0.0, 0.5, 0.0];
    let s = g.season();
    let prev = (s + 3) % 4;
    let k = if g.day <= DAYS_PER_SEASON {
        1.0
    } else {
        ((((g.day - 1) % DAYS_PER_SEASON) as f32 + g.tod) * 2.0).min(1.0)
    };
    let mix3 = |a: [f32; 3], b: [f32; 3]| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
    let snow = if s == 3 {
        k
    } else if prev == 3 {
        1.0 - k
    } else {
        0.0
    };
    (mix3(TG[prev], TG[s]), mix3(TL[prev], TL[s]), mix3(TL2[prev], TL2[s]), TM[prev] + (TM[s] - TM[prev]) * k, snow)
}

/// 一天 24 分鐘(按住 T 快 100 倍)。算天空顏色、太陽方向、霧,傳給著色器
fn clock(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut g: ResMut<Game>,
    mut materials: ResMut<Assets<VoxelMaterial>>,
    me: Single<&Me>,
    mut sky: Single<&mut Transform, (With<SkyBox>, Without<Me>)>,
    mut clear: ResMut<ClearColor>,
) {
    let dt = time.delta_secs().min(0.1);
    let d_tod = dt / 1440.0 * if keys.pressed(KeyCode::KeyT) { 100.0 } else { 1.0 };
    if g.tod + d_tod >= 1.0 {
        // 半夜:下一天,也許換季,擲天氣
        g.day += 1;
        let (p, kind) = [(0.3, 1), (0.2, 1), (0.25, 1), (0.45, 2)][g.season()];
        g.weather = if g.rnd() < p { kind } else { 0 };
    }
    g.tod = (g.tod + d_tod) % 1.0;
    g.cloud_t += dt * 0.35;

    let sun_a = (g.tod - 0.25) * std::f32::consts::TAU;
    let sun_el: f32 = sun_a.sin();
    let sun = Vec3::new(sun_a.cos(), sun_el, 0.15).normalize();
    let mut light = (sun_el * 1.4 + 0.5).clamp(0.22, 1.0);
    let dayf = (sun_el * 1.6 + 0.5).clamp(0.0, 1.0);
    let mut zen = Vec3::new(8.0 + 62.0 * dayf, 12.0 + 128.0 * dayf, 35.0 + 200.0 * dayf);
    let mut hor = Vec3::new(22.0 + 150.0 * dayf, 32.0 + 170.0 * dayf, 58.0 + 190.0 * dayf);
    let tw = (1.0 - sun_el.abs() * 3.0).max(0.0); // 日出日落的霞光
    hor += (Vec3::new(250.0, 145.0, 88.0) - hor) * tw * 0.8;
    let t = time.elapsed_secs();
    let flk = 0.86 + 0.09 * (t * 1000.0 * 0.011).sin() + 0.05 * (t * 1000.0 * 0.027).sin();
    let oc = if g.weather != 0 { 0.72 } else { 1.0 }; // 陰天整個暗一點
    light *= oc;
    zen *= oc;
    hor *= oc;
    let ct = if g.weather != 0 { -0.1 } else { 0.42 };
    let cbr = (if g.weather != 0 { 140.0 } else { 70.0 }) + (if g.weather != 0 { 70.0 } else { 180.0 }) * dayf;
    let far = if g.weather != 0 { 32.0 } else { ((VIEW - 1) * CW) as f32 };
    let fs = if g.weather != 0 { 5.0 } else { far * 0.45 };
    let (gr, lf, lf2, mixk, snow) = season_look(&g);
    let eye = Vec3::new(me.body.pos[0], me.body.pos[1] + physics::EYE, me.body.pos[2]);
    let under = {
        let (x, y, z) = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32);
        g.world.get(x, y, z) == block::WATER && (g.world.get(x, y + 1, z) == block::WATER || eye.y - (y as f32) < 0.875)
    };
    let u = VoxelUniform {
        sun: sun.extend(sun_el),
        zen: (zen / 255.0).extend(light),
        hor: (hor / 255.0).extend(dayf),
        fog: Vec4::new(fs, 1.0 / (far - fs), 1.0, flk),
        grass: Vec3::from_array(gr).extend(snow),
        leaf: Vec3::from_array(lf).extend(mixk),
        leaf2: Vec3::from_array(lf2).extend(t % 3600.0),
        eye: eye.extend(if under { 1.0 } else { 0.0 }),
        cloud: Vec4::new(g.cloud_t, ct, cbr / 255.0, g.tod),
    };
    for h in [g.solid.clone(), g.blend.clone()] {
        if let Some(mut m) = materials.get_mut(&h) {
            m.u = u;
        }
    }
    sky.translation = eye;
    let h = hor / 255.0;
    clear.0 = Color::srgb(h.x, h.y, h.z);
}

fn movement(time: Res<Time>, keys: Res<ButtonInput<KeyCode>>, g: Res<Game>, me: Single<(&mut Me, &mut Transform)>) {
    let (mut me, mut tf) = me.into_inner();
    let dt = time.delta_secs().min(0.1);
    if me.ready {
        let mut mu = 0.0;
        let mut mv = 0.0;
        if keys.pressed(KeyCode::KeyW) {
            mv += 1.0;
        }
        if keys.pressed(KeyCode::KeyS) {
            mv -= 1.0;
        }
        if keys.pressed(KeyCode::KeyD) {
            mu += 1.0;
        }
        if keys.pressed(KeyCode::KeyA) {
            mu -= 1.0;
        }
        let l: f32 = (mu * mu + mv * mv) as f32;
        if l > 1.0 {
            mu /= l.sqrt();
            mv /= l.sqrt();
        }
        if keys.just_pressed(KeyCode::KeyF) {
            me.body.flying = !me.body.flying;
            me.body.g = 0.0;
        }
        let run = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ControlLeft);
        let speed = match (me.body.flying, run) {
            (true, true) => 14.0,
            (true, false) => 8.0,
            (false, true) => 7.0,
            (false, false) => 5.0,
        };
        let lift = if !me.body.flying {
            0.0
        } else if keys.pressed(KeyCode::Space) {
            1.0
        } else if keys.pressed(KeyCode::KeyC) {
            -1.0
        } else {
            0.0
        };
        me.jump_cd -= dt;
        if keys.pressed(KeyCode::Space) && !me.body.flying {
            let wet = physics::in_water(&g.world, &me.body);
            if wet || me.jump_cd <= 0.0 {
                let Me { body, .. } = &mut *me;
                if physics::jump(&g.world, body) && !wet {
                    me.jump_cd = 0.35;
                }
            }
        }
        // 網頁版的面向:a = 0 朝 +z。Bevy 的 yaw = 0 朝 −z,所以差半圈
        let a = me.yaw + std::f32::consts::PI;
        let steps = (dt / 0.02).ceil().max(1.0) as i32;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let Me { body, .. } = &mut *me;
            let _hurt = physics::step(&g.world, body, h, a, -mu, mv, speed, lift); // 血量在第 3 段
        }
    }
    let p = me.body.pos;
    tf.translation = Vec3::new(p[0], p[1] + physics::EYE, p[2]);
    tf.rotation = Quat::from_euler(EulerRot::YXZ, me.yaw, me.pitch, 0.0);
}

/// 左鍵挖、右鍵放、1–9 或滾輪換方塊;看著的方塊畫外框
fn interact(
    mut g: ResMut<Game>,
    mouse: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    keys: Res<ButtonInput<KeyCode>>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    me: Single<(&mut Me, &Transform)>,
    mut gizmos: Gizmos,
) {
    let (mut me, tf) = me.into_inner();
    let digits = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    for (i, k) in digits.iter().enumerate() {
        if keys.just_pressed(*k) {
            me.slot = i;
        }
    }
    let n = block::HOTBAR.len() as i32;
    if scroll.delta.y.abs() > 0.0 {
        me.slot = (me.slot as i32 - scroll.delta.y.signum() as i32).rem_euclid(n) as usize;
    }
    if !grabbed(&cursor) || !me.ready {
        return;
    }
    let look = tf.forward().to_array();
    let Some(hit) = physics::target(&g.world, tf.translation.to_array(), look, false) else {
        return;
    };
    let [x, y, z] = hit.block;
    let b = g.world.get(x, y, z);
    let (lo, hi) = match block::shape(b) {
        2 => (0.0, 0.5),
        3 => (0.5, 1.0),
        _ => (0.0, 1.0),
    };
    gizmos.cube(
        Transform::from_xyz(x as f32 + 0.5, y as f32 + (lo + hi) / 2.0, z as f32 + 0.5)
            .with_scale(Vec3::new(1.004, hi - lo + 0.004, 1.004)),
        Color::srgba(0.0, 0.0, 0.0, 0.7),
    );
    if mouse.just_pressed(MouseButton::Left) {
        edit::break_block(&mut g.world, hit.block);
    } else if mouse.just_pressed(MouseButton::Right) {
        let id = block::HOTBAR[me.slot];
        edit::place(&mut g.world, &me.body, &hit, id, look);
    }
}

/// 水和岩漿流動、沙子掉落、草地蔓延
fn simulate(time: Res<Time>, mut g: ResMut<Game>) {
    let dt = time.delta_secs().min(0.1);
    g.world.tick_liquids(dt);
    let winter = g.season() == 3;
    g.world.tick_grass(dt, winter);
    let changed: Vec<ChunkPos> = g.world.remesh.drain().collect();
    for cp in changed {
        if g.world.chunks.contains_key(&cp) {
            g.pending.insert(cp);
        }
    }
}

/// 把要重畫的區塊交給背景執行緒(近的先)
fn start_meshing(mut g: ResMut<Game>, me: Single<&Me>) {
    if g.pending.is_empty() || g.tasks.len() >= MESH_TASKS {
        return;
    }
    let c = chunk_of(me.body.pos);
    let mut list: Vec<(i32, ChunkPos)> = g
        .pending
        .iter()
        .filter(|cp| !g.tasks.contains_key(cp))
        .map(|&cp| ((cp.0 - c.0).pow(2) + (cp.1 - c.1).pow(2), cp))
        .collect();
    list.sort_unstable();
    let pool = AsyncComputeTaskPool::get();
    let room = MESH_TASKS - g.tasks.len();
    for (_, cp) in list.into_iter().take(room) {
        g.pending.remove(&cp);
        let pad = light::Pad::copy(&g.world, cp);
        let task = pool.spawn(async move {
            let mut pad = pad;
            pad.light();
            mesh::build(&pad)
        });
        g.tasks.insert(cp, task);
    }
}

fn to_mesh(b: mesh::Buffers) -> Mesh {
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
fn finish_meshing(mut commands: Commands, mut g: ResMut<Game>, mut meshes: ResMut<Assets<Mesh>>) {
    let mut done = Vec::new();
    for (cp, task) in g.tasks.iter_mut() {
        if let Some(data) = block_on(poll_once(task)) {
            done.push((*cp, data));
        }
    }
    for (cp, data) in done {
        g.tasks.remove(&cp);
        if !g.world.chunks.contains_key(&cp) {
            continue;
        }
        let old = g.entities.remove(&cp).unwrap_or([None, None]);
        for e in old.into_iter().flatten() {
            commands.entity(e).despawn();
        }
        let tf = Transform::from_xyz((cp.0 * CW) as f32, 0.0, (cp.1 * CW) as f32);
        let mut es = [None, None];
        for (k, (buf, mat)) in [(data.solid, g.solid.clone()), (data.blend, g.blend.clone())].into_iter().enumerate() {
            if buf.is_empty() {
                continue;
            }
            es[k] = Some(commands.spawn((Mesh3d(meshes.add(to_mesh(buf))), MeshMaterial3d(mat), tf)).id());
        }
        g.entities.insert(cp, es);
    }
}

fn hud(
    g: Res<Game>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    me: Single<(&Me, &Transform)>,
    mut text: Single<&mut Text, (With<Hud>, Without<HudBar>, Without<HudAim>)>,
    mut bar: Single<&mut Text, (With<HudBar>, Without<Hud>, Without<HudAim>)>,
    mut aim: Single<&mut Text, (With<HudAim>, Without<Hud>, Without<HudBar>)>,
) {
    let (me, tf) = me.into_inner();
    let p = me.body.pos;
    let (wx, wz) = (p[0].floor() as i32, p[2].floor() as i32);
    let region = terrain::REGION_NAMES[g.terrain_gen.region_at_world(wx, wz) as usize];
    let mins = (g.tod * 24.0 * 60.0) as u32;
    let help = if grabbed(&cursor) {
        "WASD 走  Shift 跑  空白鍵 跳  左鍵 挖  右鍵 放  1–9 換方塊  T 快轉時間  F 飛  Esc 放開滑鼠"
    } else {
        "點一下畫面開始玩"
    };
    text.0 = format!(
        "第 {} 天  {}  {:02}:{:02}  {}\n{}  x {:.0}  y {:.0}  z {:.0}{}\n{}",
        g.day,
        SEASONS[g.season()],
        mins / 60,
        mins % 60,
        WEATHER[g.weather as usize],
        region,
        p[0],
        p[1],
        p[2],
        if me.body.flying { "  飛行中" } else { "" },
        help
    );
    let items: Vec<String> = block::HOTBAR
        .iter()
        .enumerate()
        .map(|(i, &id)| if i == me.slot { format!("【{} {}】", i + 1, block::name(id)) } else { format!(" {} {} ", i + 1, block::name(id)) })
        .collect();
    bar.0 = items.join("");
    aim.0 = match physics::target(&g.world, tf.translation.to_array(), tf.forward().to_array(), false) {
        Some(h) => block::name(g.world.get(h.block[0], h.block[1], h.block[2])).to_string(),
        None => String::new(),
    };
}

/// 雨是往下斜的細線、雪是飄的小點(網頁版畫在 2D 畫布上)
fn weather_fx(
    time: Res<Time>,
    g: Res<Game>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut drops: Query<(&mut Drop, &mut Node, &mut BackgroundColor)>,
) {
    let dt = time.delta_secs().min(0.1);
    let (vw, vh) = (window.width(), window.height());
    for (mut d, mut node, mut bg) in &mut drops {
        if g.weather == 0 {
            node.display = Display::None;
            continue;
        }
        node.display = Display::Flex;
        if g.weather == 1 {
            d.y += 420.0 * dt * 1.5;
            d.x += 45.0 * dt;
            node.width = px(1.0);
            node.height = px(11.0);
            bg.0 = Color::srgba(0.75, 0.84, 1.0, 0.5);
        } else {
            d.y += 72.0 * dt;
            d.x += ((d.y * 0.05 + d.ph).sin() * 22.0 + 9.0) * dt;
            node.width = px(1.6);
            node.height = px(1.6);
            bg.0 = Color::srgba(1.0, 1.0, 1.0, 0.9);
        }
        if d.y > vh + 2.0 {
            d.y = -12.0;
            d.x = (d.x * 7.31 + d.ph * 131.0) % vw.max(1.0);
        }
        if d.x > vw + 2.0 {
            d.x -= vw + 6.0;
        }
        node.left = px(d.x);
        node.top = px(d.y);
    }
}

fn save_all(g: &mut Game, me: &Me) {
    let dir = g.dir.clone();
    let mut n = 0;
    for (cp, chunk) in g.world.chunks.iter_mut() {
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
    if me.ready {
        let p = me.body.pos;
        let v = [p[0], p[1], p[2], me.yaw, me.pitch, me.slot as f32, g.day as f32, g.tod, g.weather as f32];
        if let Err(e) = save::save_player(&dir, v) {
            error!("玩家存檔失敗: {e}");
        }
    }
    if n > 0 {
        info!("存了 {n} 個區塊");
    }
}

fn autosave(time: Res<Time>, mut timer: ResMut<AutoSave>, mut g: ResMut<Game>, me: Single<&Me>) {
    if timer.0.tick(time.delta()).just_finished() {
        save_all(&mut g, &me);
    }
}

fn save_on_exit(mut exit: MessageReader<AppExit>, mut g: ResMut<Game>, me: Query<&Me>) {
    if exit.read().next().is_some()
        && let Ok(p) = me.single()
    {
        save_all(&mut g, p);
    }
}

/// 測試用:設了環境變數 VOXEL_SHOT=<檔名> 就在第 N 秒截圖(VOXEL_SHOT_AT,預設 8)、再過 3 秒結束。
/// VOXEL_LOOK=水平角,仰角 可以指定看哪裡,VOXEL_TOD 指定時間。平常玩不會跑。
fn screenshot_and_quit(
    time: Res<Time>,
    mut commands: Commands,
    mut shot: Local<bool>,
    mut exit: MessageWriter<AppExit>,
    mut me: Single<&mut Me>,
    mut g: ResMut<Game>,
) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    let t = time.elapsed_secs();
    let at: f32 = std::env::var("VOXEL_SHOT_AT").ok().and_then(|s| s.parse().ok()).unwrap_or(8.0);
    if let Ok(s) = std::env::var("VOXEL_LOOK") {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 2 {
            me.yaw = v[0];
            me.pitch = v[1];
        }
    }
    if let Some(tod) = std::env::var("VOXEL_TOD").ok().and_then(|s| s.parse::<f32>().ok()) {
        g.tod = tod;
    }
    if t > at && !*shot {
        *shot = true;
        let path = std::env::var("VOXEL_SHOT").unwrap();
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
    if t > at + 3.0 {
        exit.write(AppExit::Success);
    }
}
