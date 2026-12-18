//! VOXEL 電腦版。遊戲規則(方塊、地形、世界、光、網格、物理、存檔)在其他檔案,不碰畫面;
//! 遊戲狀態是一份份 Bevy 資源(下面「遊戲狀態」),這裡接上畫面、輸入、日夜和介面。

mod arena;
mod block;
mod bossbar;
mod wings;
mod drops;
mod dropview;
mod edit;
mod cropart;
mod farm;
mod farmui;
mod fx;
mod gear;
mod market;
mod build;
mod creative;
mod dungeon;
mod icons;
mod items;
mod jobs;
mod light;
mod mesh;
mod minimap;
mod mobs;
mod mobview;
mod mp;
mod path;
mod sound;
mod sfx;
mod netui;
mod rtc;
mod people;
mod pets;
mod petui;
mod physics;
mod prog;
mod rpg;
mod save;
mod terrain;
mod textures;
mod talkui;
mod ui;
mod village;
mod weather;
mod theme;
mod tools;
mod websave;
mod world;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use bevy::shader::ShaderRef;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use bevy::text::FontSize;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use items::{Id, Slot};
use ui::{Icons, Inv, UiFont};
use world::{CW, ChunkPos, World};

/// 視距(區塊半徑)。8 = 周圍約 200 個區塊、半徑 128 格。網頁版整個世界是 256 × 256。
const VIEW: i32 = 8;
/// 每幀最多生成或讀入幾個區塊,避免一次全做卡住畫面
const LOAD_PER_FRAME: usize = 4;
/// 同時在背景畫幾個區塊
const MESH_TASKS: usize = 12;
const SEED: u32 = 20_261_216;
const MOUSE_SENS: f32 = 0.0025;
use farm::{DAYS_PER_SEASON, SEASONS};
/// 雲層的高度(著色器 voxel.wesl 的 CLOUD_Y 要一樣)
pub const CLOUD_Y: f32 = 104.0;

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
    /// 天氣:x 陰天的程度 0..1(其他之後用)
    wx: Vec4,
    /// 正在挖的那格(xyz),w 裂痕的層(沒在挖是 -1)
    mine: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct VoxelMaterial {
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
        true
    }
}

// ---- 遊戲狀態:一份份資源,系統只拿自己要的 ----

/// 地形產生器(背景執行緒也要用,所以包在 Arc 裡)
#[derive(Resource)]
pub struct Terrain(pub Arc<terrain::Gen>);

/// 區塊的畫面:網格實體、背景畫的工作、火把光、兩種材質
#[derive(Resource)]
pub struct Chunks {
    /// 每個區塊的兩個網格(不透明、半透明)
    pub entities: HashMap<ChunkPos, [Option<Entity>; 2]>,
    pub tasks: HashMap<ChunkPos, Task<mesh::MeshData>>,
    pub pending: HashSet<ChunkPos>,
    /// 每個區塊的火把光(畫網格時順便算好的),怪物生成和亮度用
    pub torch: HashMap<ChunkPos, Vec<u8>>,
    pub solid: Handle<VoxelMaterial>,
    pub blend: Handle<VoxelMaterial>,
}

impl Chunks {
    /// 火把光 0–14(區塊還沒畫好就當 0)
    pub fn torch_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if !(0..world::CH).contains(&y) {
            return 0;
        }
        let (cp, lx, lz) = world::split(x, z);
        self.torch.get(&cp).map_or(0, |t| t[world::Chunk::idx(lx, y, lz)])
    }
}

/// 存檔:資料夾、什麼時候存、匯入的網頁版存檔
#[derive(Resource)]
pub struct Saves {
    pub dir: PathBuf,
    /// 下一格就存檔(睡醒)
    pub save_now: bool,
    /// 拖進來、等你按「換成這個世界」的網頁版存檔
    pub import: Option<Box<websave::Import>>,
    /// 按了「換成這個世界」:下一次存檔時換
    pub import_go: bool,
    /// 已經換掉了、正在重開:不再寫任何存檔
    pub frozen: bool,
}

/// 時間和天氣
#[derive(Resource)]
pub struct Clock {
    pub day: u32,
    pub tod: f32,
    pub weather: u8,
    pub rng: u32,
    /// 雲被風吹走了幾格(往 +x)
    pub cloud_t: f32,
    /// 天氣的樣子(陰天、霧、雷雨的黑、天空的顏色),換天氣時慢慢跟過去,不會一下子跳
    pub look: weather::Look,
    /// 五個地區各自的天氣(weather::CLEAR…)和這一陣還剩幾個遊戲小時。weather 是你現在所在地區的
    pub wx: [u8; 5],
    pub wx_left: [f32; 5],
    /// 睡覺後畫面從黑慢慢亮回來(1 → 0)
    pub sleep_fade: f32,
    /// 早上 6 點到了(或睡醒):寵物帶東西回來
    pub morning: bool,
}

impl Clock {
    pub fn season(&self) -> usize {
        farm::season_of(self.day)
    }
    pub fn rnd(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }
    /// 陰天整個暗一點:晴天 1、全陰 0.72,雷雨再暗一些(方塊、角色、掉落物、村民都乘這個)
    pub fn dim(&self) -> f32 {
        (1.0 - 0.28 * self.look.ov) * (1.0 - 0.22 * self.look.dark)
    }
    /// 樣子往現在的天氣靠過去(大約 20 秒換完)
    pub fn ease_weather(&mut self, dt: f32) {
        let to = weather::Look::of(self.weather);
        self.look.ease(to, dt);
    }
    /// 新的時鐘:五個地區都是同一種天氣、這一陣還有 3 小時(舊存檔、網頁版只有一種天氣)
    pub fn new(day: u32, tod: f32, weather: u8) -> Clock {
        let weather = weather.min(weather::KINDS as u8 - 1);
        Clock {
            day,
            tod,
            weather,
            rng: 12345,
            cloud_t: 0.0,
            look: weather::Look::of(weather),
            wx: [weather; 5],
            wx_left: [3.0; 5],
            sleep_fade: 0.0,
            morning: false,
        }
    }
}

/// 正在挖哪一格、挖了多少(0..1);按住 E 連續放方塊的間隔
#[derive(Resource, Default)]
pub struct Mining {
    pub at: Option<([i32; 3], f32)>,
    pub cd: f32,
}

/// 金幣(市集買賣、綠繡眼撿回來的)
#[derive(Resource, Default)]
pub struct Wallet {
    pub coins: u32,
}

/// 這個世界的故事:Boss、蓋過的房子、地城、村民站的地方
#[derive(Resource)]
pub struct Story {
    /// 打倒過哪些地區的 Boss(一個位元一個地區)
    pub boss_beaten: u8,
    /// 每種藍圖蓋過幾棟(成就用)
    pub built: [u16; 5],
    pub dungeons: Vec<dungeon::Dun>,
    /// Boss 的場地和祭壇(每個地區一座)
    pub arenas: Vec<arena::Arena>,
    /// 和平模式:不生怪物、叫不出 Boss(設定)
    pub peace: bool,
    /// 村民是實體(people::Person + village::Spot);這裡只放還沒變成實體的(people::sync 生成)
    pub born_npcs: Vec<village::Spot>,
    /// 下次 people::sync 先拿掉所有村民(進朋友的世界)
    pub wipe_npcs: bool,
    /// 下次看地區、地城、成就的倒數(秒)
    pub prog_t: f32,
}

impl Story {
    /// 拿掉所有村民(下次 people::sync 把實體拿掉)
    pub fn clear_npcs(&mut self) {
        self.born_npcs.clear();
        self.wipe_npcs = true;
    }
}

/// 新手引導:做完了哪幾步(位元,None 關掉了)、走了多遠、轉了多少、「做得好」還要顯示多久
#[derive(Resource, Default)]
pub struct Tut {
    pub on: Option<u8>,
    pub last: Option<([f32; 3], f32)>,
    pub walk: f32,
    pub turn: f32,
    pub ok: f32,
}

/// 要跳出來的通知(沒有背包可用的地方先放這裡,例如換季)
#[derive(Resource, Default, Deref, DerefMut)]
pub struct Says(pub Vec<String>);

/// 大部分系統用不到這麼多;只有串起整個遊戲的那幾個(移動、互動、連線、存檔)一次拿全部
#[derive(bevy::ecs::system::SystemParam)]
pub struct Game<'w, 's> {
    pub world: ResMut<'w, World>,
    pub terrain: Res<'w, Terrain>,
    pub chunks: ResMut<'w, Chunks>,
    pub saves: ResMut<'w, Saves>,
    pub clock: ResMut<'w, Clock>,
    pub drops: ResMut<'w, drops::Drops>,
    pub mining: ResMut<'w, Mining>,
    pub mobs: ResMut<'w, mobs::Mobs>,
    pub health: ResMut<'w, mobs::Health>,
    pub rpg: ResMut<'w, rpg::Rpg>,
    pub fx: ResMut<'w, fx::Fx>,
    pub farm: ResMut<'w, farm::Farm>,
    pub pets: pets::PetsMut<'w, 's>,
    pub worn: ResMut<'w, gear::Worn>,
    pub wallet: ResMut<'w, Wallet>,
    pub story: ResMut<'w, Story>,
    pub prog: ResMut<'w, prog::Prog>,
    pub quests: ResMut<'w, village::Quests>,
    pub tut: ResMut<'w, Tut>,
    pub say: ResMut<'w, Says>,
    pub net: ResMut<'w, mp::Net>,
    pub sfx: ResMut<'w, sfx::Sfx>,
    /// 怪物和箭是實體;要一次改全部時用 herd() 借成一排
    pub mob_q: Query<'w, 's, &'static mut mobs::Mob>,
    pub arrow_q: Query<'w, 's, &'static mut mobs::Arrow>,
    pub ally_q: Query<'w, 's, &'static mut mobs::Ally>,
    /// 地上的東西也是實體(drops::pile 借成一排)
    pub drop_q: Query<'w, 's, &'static mut drops::Drop>,
    pub npc_q: people::Folk<'w, 's>,
    pub player_q: mp::PlayerQ<'w, 's>,
}

impl Game<'_, '_> {
    /// 全部的怪物和箭(借來改;打倒的、新生的 sync 時才變)
    fn herd(&mut self) -> mobs::Herd<'_> {
        mobs::herd(&mut self.mobs, &mut self.mob_q, &mut self.arrow_q, &mut self.ally_q)
    }
    fn torch_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.chunks.torch_at(x, y, z)
    }
    fn season(&self) -> usize {
        self.clock.season()
    }
    /// 生命上限:職業給的,加上味噌湯的「生命+2心」
    fn max_hp(&self) -> i32 {
        max_hp(&self.rpg, &self.farm)
    }
    fn rnd(&mut self) -> f32 {
        self.clock.rnd()
    }
}

/// 生命上限:職業給的,加上味噌湯的「生命+2心」
fn max_hp(rpg: &rpg::Rpg, farm: &farm::Farm) -> i32 {
    rpg.max_hp() + if farm.buff(farm::Fx::Hp) { 4 } else { 0 }
}

/// 半夜:下一天,也許換季(天氣是 weather::advance 一陣一陣換的)
fn new_day(c: &mut Clock, say: &mut Says) {
    let was = c.season();
    c.day += 1;
    if c.season() != was {
        say.push(format!("{}天到了", SEASONS[c.season()]));
    }
}

/// 存檔的 weather.txt:五個地區的天氣、五個「還剩幾小時」
fn weather_to_text(c: &Clock) -> String {
    let k: Vec<String> = c.wx.iter().map(|k| k.to_string()).collect();
    let l: Vec<String> = c.wx_left.iter().map(|l| format!("{l:.2}")).collect();
    format!("{} {}", k.join(" "), l.join(" "))
}
fn weather_from_text(t: &str) -> Option<([u8; 5], [f32; 5])> {
    let v: Vec<f32> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() != 10 {
        return None;
    }
    let mut wx = [0u8; 5];
    let mut left = [0f32; 5];
    for i in 0..5 {
        wx[i] = (v[i].max(0.0) as u8).min(weather::KINDS as u8 - 1);
        left[i] = v[i + 5].clamp(0.0, 24.0);
    }
    Some((wx, left))
}

#[derive(Component)]
pub struct Me {
    body: physics::Player,
    yaw: f32,
    pitch: f32,
    jump_cd: f32,
    /// 腳下的區塊載入了才開始算物理
    ready: bool,
    from_save: bool,
    /// 上次按空白鍵的時間(創造模式連按兩下飛)
    space_t: f32,
}

/// 左上面板(座標、任務、操作說明)和小地圖下面那兩行
#[derive(Component, Clone, Copy, PartialEq)]
enum Hud {
    Coord,
    /// 任務:0 = 新手引導(主線),1 = 村子的任務
    Quest(u8),
    Extra,
    Info,
}
#[derive(Component)]
struct HudAim;
#[derive(Component)]
struct SkyBox;
#[derive(Resource)]
struct AutoSave(Timer);

/// 受傷時畫面四周變紅
#[derive(Component)]
struct DmgOverlay;
/// 「你被擊倒了」
#[derive(Component)]
struct DeadOverlay;
#[derive(Component)]
struct RespawnButton;

/// 開場要跳出來的話:命令列給了網頁版存檔,或換完世界重開
static START_MSG: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        let msg = websave::read_file(std::path::Path::new(&path))
            .and_then(|im| websave::install(&im, &save_dir()).map_err(|e| format!("換世界失敗:{e}")))
            .map_or_else(|e| e, |old| websave::done_msg(old.as_deref()));
        let _ = START_MSG.set(msg);
    } else if let Some(m) = std::env::var_os("VOXEL_NET_MSG") {
        let _ = START_MSG.set(m.to_string_lossy().into_owned());
    }    if let Some(b) = std::env::var_os("VOXEL_IMPORTED") {
        let b = PathBuf::from(b);
        let _ = START_MSG.set(websave::done_msg(Some(&b).filter(|b| !b.as_os_str().is_empty()).map(|b| b.as_path())));
    }
    App::new()
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window { title: "VOXEL".into(), ..default() }),
                ..default()
            }),
            MaterialPlugin::<VoxelMaterial>::default(),
            MaterialPlugin::<mobview::CharMaterial>::default(),
        ))
        .insert_resource(ClearColor(Color::srgb(0.55, 0.7, 0.9)))
        .insert_resource(AutoSave(Timer::from_seconds(5.0, TimerMode::Repeating)))
        .add_plugins(sfx::plugin)
        .init_resource::<people::People>()
        .init_resource::<netui::Buddies>()
        .init_resource::<bossbar::Seen>()
        .init_resource::<wings::Cam3>()
        .init_resource::<wings::SelfLook>()
        .add_systems(Update, ui::pause.after(ui::keys))
        .add_systems(Update, theme::bright)
        .add_systems(PreUpdate, wings::cam_restore)
        .add_systems(PostUpdate, wings::cam_apply.before(bevy::transform::TransformSystems::Propagate))
        .add_systems(Startup, (setup, mobview::setup, dropview::setup, fx::setup, weather::setup))
        .add_systems(
            Update,
            (
                (netui::typing,
                grab_cursor,
                petui::type_name,
                ui::keys,
                ui::panel_mouse,
                look,
                stream_chunks,
                clock,
                movement,
                interact,
                jobs::cast,
                combat_ui,
                simulate,
                farming,
                tick_drops,
                mp::system,
                mobview::sync,
                dropview::sync,
                people::sync)
                    .chain(),
                (start_meshing,
                finish_meshing,
                ui::draw,
                hud,
                bossbar::update,
                dropview::place,
                mobview::place,
                mobview::dying,
                mobview::sun_light,
                petui::name_tags,
                people::draw,
                wings::self_body,
                wings::portrait,
                minimap::toggle,
                minimap::draw,
                jobs::draw_fx,
                jobs::hud,
                weather::update,
                autosave)
                    .chain(),
                (netui::draw_players, netui::chat_hud)
                    .chain(),
            )
                .chain(),
        )
        .add_systems(Update, drop_file.before(ui::draw))
        .add_systems(Last, save_on_exit)
        .add_systems(Update, screenshot_and_quit.after(interact).before(mobview::sync).run_if(|| std::env::var_os("VOXEL_SHOT").is_some()))
        .run();
}

fn save_dir() -> PathBuf {
    PathBuf::from("saves").join("main")
}

/// 256 層 16×16 材質,加上 8、4、2、1 像素的縮小版(遠處才不會閃)
fn texture_array(base: &[u8]) -> Image {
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
    let pixels = textures::make();
    let mut icon_set = Icons::default();
    for (id, ic) in icons::make(&pixels) {
        let mut img = Image::new(
            Extent3d { width: ic.size, height: ic.size, depth_or_array_layers: 1 },
            TextureDimension::D2,
            ic.rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        // 自己畫的圖示比格子大,縮小時要平滑;程式畫的像素畫保持銳利
        img.sampler = if ic.size == icons::ART_SIZE { ImageSampler::linear() } else { ImageSampler::nearest() };
        icon_set.cube.insert(id, ic.size >= 32);
        icon_set.img.insert(id, images.add(img));
    }
    for k in 0..theme::GLYPH_COUNT {
        let ic = theme::glyph(k);
        let mut img = Image::new(
            Extent3d { width: ic.size, height: ic.size, depth_or_array_layers: 1 },
            TextureDimension::D2,
            ic.rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        img.sampler = ImageSampler::nearest();
        icon_set.glyph.push(images.add(img));
    }
    commands.insert_resource(icon_set);
    minimap::setup(&mut commands, &mut images, &pixels);
    let tex = images.add(texture_array(&pixels));
    let solid = materials.add(VoxelMaterial { u: VoxelUniform::default(), tex: tex.clone(), blend: false });
    let blend = materials.add(VoxelMaterial { u: VoxelUniform::default(), tex, blend: true });
    let saved = save::load_player(&dir);
    let terrain_gen0 = Arc::new(terrain::Gen::new(SEED));
    let (dungeons, npcs, arenas) = make_world(&dir, &terrain_gen0, saved.is_none());
    let prog = save::load_text(dir.parent().unwrap_or(&dir), "achievements.txt").map_or_else(prog::Prog::new, |t| prog::Prog::from_text(&t));
    let quests = save::load_text(&dir, "quests.txt").map(|t| village::Quests::from_text(&t)).unwrap_or_default();
    let tut = match save::load_text(dir.parent().unwrap_or(&dir), "tut.txt") {
        Some(t) if t.trim() == "done" => None,
        Some(t) => Some(t.trim().parse::<u8>().unwrap_or(0) & 63),
        None => Some(0),
    };
    let (boss_beaten, built, peace) = save::load_text(&dir, "world.txt").map_or((0, [0; 5], false), |t| world_from_text(&t));
    let dir_for_drops = dir.clone();
    let bag = save::load_bag(&dir).unwrap_or_else(items::Bag::new_kit);
    let rpg = save::load_rpg(&dir).map(|t| rpg::Rpg::from_text(&t)).unwrap_or_default();
    let farm = save::load_farm(&dir).map(|t| farm::Farm::from_text(&t)).unwrap_or_default();
    let mut pets = save::load_pets(&dir).map_or_else(|| pets::Pets::new(SEED ^ 0x9e75), |t| pets::Pets::from_text(&t, SEED ^ 0x9e75));
    let (cre_on, cinv) = save::load_text(&dir, "creative.txt").map_or((false, creative::CINV0), |t| creative::from_text(&t));
    let worn = save::load_text(&dir, "eq.txt").map(|t| gear::Worn::from_text(&t)).unwrap_or_default();
    let mut rpg = rpg;
    worn.apply(&mut rpg);
    // 第 6 段的金幣記在寵物檔,搬過來
    let coins = save::load_text(&dir, "coins.txt").and_then(|t| t.trim().parse::<u32>().ok()).unwrap_or(0) + std::mem::take(&mut pets.coins);
    let (day, tod, weather) = match saved {
        Some(v) => ((v[6] as u32).max(1), v[7].rem_euclid(1.0), (v[8] as u8).min(weather::KINDS as u8 - 1)),
        None => (1, 0.35, 0),
    };
    let wx_saved = save::load_text(&dir, "weather.txt").and_then(|t| weather_from_text(&t));
    commands.insert_resource(World::default());
    commands.insert_resource(Terrain(terrain_gen0));
    commands.insert_resource(Chunks {
        entities: HashMap::new(),
        tasks: HashMap::new(),
        pending: HashSet::new(),
        torch: HashMap::new(),
        solid: solid.clone(),
        blend,
    });
    commands.insert_resource(Saves { dir, save_now: false, import: None, import_go: false, frozen: false });
    commands.insert_resource({
        let mut c = Clock::new(day, tod, weather);
        if let Some((wx, left)) = wx_saved {
            c.wx = wx;
            c.wx_left = left;
        }
        c
    });
    commands.insert_resource({
        let mut d = drops::Drops::default();
        for (s, p) in save::load_drops(&dir_for_drops) {
            d.spawn(s, p, [0.0; 3], 0.0);
        }
        d
    });
    commands.insert_resource(Mining::default());
    commands.insert_resource(mobs::Mobs::new(SEED ^ 0x5eed));
    commands.insert_resource(mobs::Health::with_hp(saved.map_or(rpg.max_hp(), |v| v[9] as i32), rpg.max_hp()));
    commands.insert_resource(rpg);
    commands.insert_resource(fx::Fx::default());
    commands.insert_resource(farm);
    commands.insert_resource(pets);
    commands.insert_resource(worn);
    commands.insert_resource(Wallet { coins });
    commands.insert_resource(Story { boss_beaten, built, dungeons, arenas, peace, born_npcs: npcs, wipe_npcs: false, prog_t: 1.0 });
    commands.insert_resource(prog);
    commands.insert_resource(quests);
    commands.insert_resource(Tut { on: tut, ..default() });
    commands.insert_resource(Says::default());
    commands.insert_resource({
        let mut n = mp::Net::default();
        n.load_name();
        n
    });

    let (pos, yaw, pitch, slot) = match saved {
        Some(v) => ([v[0], v[1], v[2]], v[3], v[4], (v[5].max(0.0) as usize).min(items::HOT - 1)),
        None => ([0.5, 0.0, 0.5], 0.0, -0.2, 0),
    };
    // VOXEL_HOLD=k:拍照時手上拿快捷欄第 k 格
    let slot = std::env::var("VOXEL_HOLD").ok().and_then(|v| v.parse::<usize>().ok()).map_or(slot, |k| k.min(items::HOT - 1));
    let mut inv0 = Inv::new(bag, slot);
    inv0.creative = cre_on;
    inv0.cinv = cinv;
    if let Some(m) = START_MSG.get() {
        inv0.show_hint(m.clone(), 12.0);
    }
    commands.insert_resource(inv0);
    commands.spawn((
        Camera3d::default(),
        SpatialListener::new(0.4),
        Tonemapping::None,
        DebandDither::Disabled,
        Transform::from_xyz(pos[0], pos[1] + physics::EYE, pos[2]),
        Me { body: physics::Player::new(pos), yaw, pitch, jump_cd: 0.0, ready: false, from_save: saved.is_some(), space_t: -9.0 },
    ));
    commands.spawn((Mesh3d(meshes.add(sky_mesh())), MeshMaterial3d(solid), Transform::default(), SkyBox, bevy::light::NotShadowCaster));

    let font: Handle<Font> = assets.load("fonts/voxel-tc.otf");
    let ui_font = UiFont(font.clone());
    ui::spawn(&mut commands, &ui_font);
    bossbar::spawn(&mut commands, &ui_font);
    commands.insert_resource(ui_font);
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
            // 小圓點:中間白點、外面一圈淡淡的黑邊
            p.spawn((
                Node { width: px(5), height: px(5), border_radius: BorderRadius::all(px(3)), ..default() },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
                Outline::new(px(1), px(0), Color::srgba(0.0, 0.0, 0.0, 0.45)),
            ));
        });
    // 左上:半透明面板,一行座標、金色的任務、淡色的操作說明
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(10),
                top: px(10),
                flex_direction: FlexDirection::Column,
                row_gap: px(3),
                padding: UiRect::axes(px(12), px(8)),
                border_radius: BorderRadius::all(px(6)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.06, 0.07, 0.1, 0.55)),
        ))
        .with_children(|p| {
            p.spawn((Text::new(""), tf(16.0), TextShadow::default(), Hud::Coord));
            for k in 0..2 {
                p.spawn((Text::new(""), tf(16.0), TextColor(theme::GOLD), TextShadow::default(), Node { display: Display::None, ..default() }, Hud::Quest(k)))
                    .with_child((TextSpan::new(""), tf(16.0), TextColor(Color::WHITE)));
            }
            p.spawn((Text::new(""), tf(13.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.72)), TextShadow::default(), Node { display: Display::None, max_width: px(460), ..default() }, Hud::Extra));
        });
    // 小地圖下面:日子、季節、時間、天氣、金幣,下一行地區
    commands.spawn((
        Text::new(""),
        tf(14.0),
        TextShadow::default(),
        TextLayout::justify(Justify::Center),
        Node { position_type: PositionType::Absolute, right: px(10), top: px(206), width: px(192), justify_content: JustifyContent::Center, ..default() },
        Hud::Info,
    ));
    // 右上(資訊下面):看著的方塊
    commands.spawn((
        Text::new(""),
        tf(15.0),
        TextShadow::default(),
        Node { position_type: PositionType::Absolute, right: px(12), top: px(254), ..default() },
        HudAim,
    ));
    // 受傷變紅(四周)、被擊倒
    commands.spawn((
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        BackgroundGradient::default(),
        Visibility::Hidden,
        DmgOverlay,
    ));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(60.0 / 255.0, 6.0 / 255.0, 14.0 / 255.0, 0.6)),
            GlobalZIndex(5),
            Visibility::Hidden,
            DeadOverlay,
        ))
        .with_children(|p| {
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(10),
                padding: UiRect::axes(px(34), px(24)),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            })
            .insert(BackgroundColor(Color::srgba(0.08, 0.09, 0.12, 0.85)))
            .with_children(|c| {
                c.spawn((Text::new("你被擊倒了"), tf(22.0)));
                c.spawn((Text::new("背包裡的東西都還在,會在出生點重生"), tf(13.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.7))));
                c.spawn((
                    Node { padding: UiRect::axes(px(22), px(8)), border_radius: BorderRadius::all(px(8)), ..default() },
                    BackgroundColor(Color::srgb(0.25, 0.55, 0.95)),
                    RespawnButton,
                ))
                .with_children(|b| {
                    b.spawn((Text::new("重生(R)"), tf(16.0)));
                });
            });
        });
}

fn grabbed(c: &CursorOptions) -> bool {
    c.grab_mode != CursorGrabMode::None
}

/// 點畫面抓住滑鼠,Esc 放開
fn grab_cursor(
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    inv: Res<Inv>,
    health: Res<crate::mobs::Health>,
) {
    if inv.open || health.dead {
        return; // 面板開著:Esc 先關面板(ui::keys);被擊倒時要按重生
    }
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
fn mark_around(world: &World, ch: &mut Chunks, cp: ChunkPos) {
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
/// 馬上載入(或生成)一個區塊(開房間時一次載入一起玩的整個世界)
fn load_chunk_now(g: &mut Game, cp: ChunkPos) {
    if !g.world.chunks.contains_key(&cp) {
        load_chunk(&mut g.world, &mut g.chunks, &g.saves, &g.terrain, cp);
    }
}

/// 從存檔讀一個區塊(沒有就生成),叫旁邊的區塊重畫
fn load_chunk(world: &mut World, ch: &mut Chunks, saves: &Saves, terrain: &Terrain, cp: ChunkPos) {
    let chunk = save::load_chunk(&saves.dir, cp).unwrap_or_else(|| terrain.0.generate(cp));
    world.chunks.insert(cp, chunk);
    world.wake_chunk(cp);
    mark_around(world, ch, cp);
}

fn stream_chunks(mut commands: Commands, mut world: ResMut<World>, mut ch: ResMut<Chunks>, saves: Res<Saves>, terrain: Res<Terrain>, net: Res<mp::Net>, mut me: Single<&mut Me>) {
    let center = chunk_of(me.body.pos);
    let mut missing: Vec<(i32, ChunkPos)> = Vec::new();
    // 在朋友的世界:只有房主傳來的那一塊,不載入、不生成、不存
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
            // 開房間時一起玩的世界一直載著(客人在那裡走動)
            !guest && !(host && mp::in_region(*cp)) && dx * dx + dz * dz > (VIEW + 2) * (VIEW + 2)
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

/// 季節的顏色:草、樹葉、一部分的樹(春天開花、秋天紅葉),在一季的第一個早上慢慢換過去
fn season_look(c: &Clock) -> ([f32; 3], [f32; 3], [f32; 3], f32, f32) {
    const TG: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [0.92, 1.03, 0.78], [1.45, 1.0, 0.58], [1.2, 0.95, 0.74]];
    const TL: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [0.84, 0.96, 0.8], [1.84, 0.64, 0.19], [0.8, 0.94, 1.0]];
    const TL2: [[f32; 3]; 4] = [[2.17, 0.87, 1.71], [0.84, 0.96, 0.8], [1.95, 0.35, 0.19], [0.8, 0.94, 1.0]];
    const TM: [f32; 4] = [0.16, 0.0, 0.5, 0.0];
    let s = c.season();
    let prev = (s + 3) % 4;
    let k = if c.day <= DAYS_PER_SEASON {
        1.0
    } else {
        ((((c.day - 1) % DAYS_PER_SEASON) as f32 + c.tod) * 2.0).min(1.0)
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
    world: Res<crate::world::World>, chunks: Res<crate::Chunks>, mut clock: ResMut<crate::Clock>, mut farm: ResMut<crate::farm::Farm>, mut pets: crate::pets::PetsMut, mut say: ResMut<crate::Says>, net: Res<crate::mp::Net>,
    mut materials: ResMut<Assets<VoxelMaterial>>,
    me: Single<&Me>,
    mut sky: Single<&mut Transform, (With<SkyBox>, Without<Me>)>,
    mut clear: ResMut<ClearColor>,
    (terrain, precip): (Res<Terrain>, Res<weather::Precip>),
) {
    let dt = time.delta_secs().min(0.1);
    // 在朋友的世界:時間跟著房主(這裡只是在房主每秒的時間之間走著)
    let guest = net.guest();
    let d_tod = dt / 1440.0 * if keys.pressed(KeyCode::KeyT) && !guest { 100.0 } else { 1.0 };
    if clock.tod + d_tod >= 1.0 && !guest {
        new_day(&mut clock, &mut say);
    }
    let was = clock.tod;
    clock.tod = (clock.tod + d_tod) % 1.0;
    if guest {
        // (天亮、作物、寵物長大都是房主那邊算)
    } else {
        if was < 0.25 && clock.tod >= 0.25 {
            clock.morning = true;
        }
        farm.hours += d_tod as f64 * 24.0;
        pets.pen().grow(d_tod * 24.0);
        // 各地區的天氣一陣一陣換
        let c = &mut *clock;
        let (season, mut rng) = (c.season(), c.rng);
        let mut rnd = || {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (rng >> 8) as f32 / 16_777_216.0
        };
        weather::advance(&mut c.wx, &mut c.wx_left, season, was * 24.0, d_tod * 24.0, &mut rnd);
        c.rng = rng;
    }
    // 你現在所在地區的天氣(畫面、聲音、田用這個)
    let reg = terrain.0.region_at_world(me.body.pos[0].floor() as i32, me.body.pos[2].floor() as i32) as usize;
    clock.weather = clock.wx[reg.min(4)];
    clock.cloud_t += dt * 1.6; // 風:每秒吹走 1.6 格
    clock.ease_weather(dt);

    let sun_a = (clock.tod - 0.25) * std::f32::consts::TAU;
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
    let look = clock.look;
    let ov = look.ov;
    light *= clock.dim();
    light += precip.flash * 0.55; // 閃電:一瞬間整個亮起來
    if farm.buff(farm::Fx::Night) {
        light = light.max(0.62); // 夜視
    }
    let me_at = [me.body.pos[0], me.body.pos[1], me.body.pos[2]];
    if dayf < 0.6 && pets.view().near(pets::Abil::Night, me_at, 12.0, 99.0) {
        light = light.max(0.55); // 貓頭鷹在身邊:看得到一點夜路
    }
    // 陰天:天空褪成灰色(不是只把藍色調暗)
    let grey = |c: Vec3| {
        let l = c.dot(Vec3::new(0.3, 0.55, 0.15));
        c.lerp(Vec3::splat(l) * Vec3::new(0.97, 1.0, 1.05), ov * 0.85) * clock.dim()
    };
    zen = grey(zen);
    hor = grey(hor);
    // 霧是白的、火山灰是紅褐的;晚上一樣暗下去
    let tint = Vec3::new(look.tint[0], look.tint[1], look.tint[2]) * 255.0 * (0.2 + 0.8 * dayf) * clock.dim();
    zen = zen.lerp(tint, look.tint[3] * 0.6);
    hor = hor.lerp(tint, look.tint[3]);
    zen += Vec3::splat(precip.flash * 120.0);
    hor += Vec3::splat(precip.flash * 140.0);
    // 雲:晴天三成左右的天空有雲,陰天整片;亮度跟著白天,陰天的雲是灰的
    let cover = 0.41 + 0.45 * ov; // 0.41 → 三成的格子有雲,0.86 → 整片(雜訊分布量過)
    let cbr = (0.16 + 0.8 * dayf) * (1.0 - 0.4 * ov);
    let far_clear = ((VIEW - 1) * CW) as f32;
    // 霧:下雨看到 60 格左右、起霧只剩 24 格;在洞裡、屋裡淡一些
    let fog = look.fog * (0.4 + 0.6 * precip.out);
    let far = far_clear + (24.0 - far_clear) * fog;
    let fs = far_clear * 0.45 + (2.0 - far_clear * 0.45) * fog;
    let (gr, lf, lf2, mixk, snow) = season_look(&clock);
    let eye = Vec3::new(me.body.pos[0], me.body.pos[1] + physics::EYE, me.body.pos[2]);
    let under = {
        let (x, y, z) = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32);
        world.get(x, y, z) == block::WATER && (world.get(x, y + 1, z) == block::WATER || eye.y - (y as f32) < 0.875)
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
        cloud: Vec4::new(clock.cloud_t, cover, cbr, clock.tod),
        wx: Vec4::new(ov, look.dark, 0.0, 0.0),
        mine: Vec4::ZERO,
    };
    for h in [chunks.solid.clone(), chunks.blend.clone()] {
        if let Some(mut m) = materials.get_mut(&h) {
            m.u = VoxelUniform { mine: m.u.mine, ..u };
        }
    }
    sky.translation = eye;
    let h = hor / 255.0;
    clear.0 = Color::srgb(h.x, h.y, h.z);
}

/// 太陽:高度、白天的程度、方向(跟 clock 一樣算)
pub fn sun_now(tod: f32) -> (f32, f32, [f32; 3]) {
    let sun_a = (tod - 0.25) * std::f32::consts::TAU;
    let sun_el = sun_a.sin();
    let dayf = (sun_el * 1.6 + 0.5).clamp(0.0, 1.0);
    (sun_el, dayf, Vec3::new(sun_a.cos(), sun_el, 0.15).normalize().to_array())
}

/// 下雪、在屋外、走在地上(不是飛):走慢一點
fn snow_slows(w: &World, c: &Clock, b: &physics::Player) -> bool {
    c.weather == weather::SNOW && !b.flying && weather::open_above(w, b.pos[0].floor() as i32, b.pos[1].floor() as i32 + 1, b.pos[2].floor() as i32)
}

/// 走路、跳、飛,加上同一個小步裡的戰鬥:摔傷、岩漿、怪物、箭
fn movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut g: Game,
    mut inv: ResMut<Inv>,
    me: Single<(&mut Me, &mut Transform)>,
    precip: Res<weather::Precip>,
) {
    let (mut me, mut tf) = me.into_inner();
    let dt = time.delta_secs().min(0.1);
    let dead = g.health.dead;
    if me.ready {
        let mut mu = 0.0;
        let mut mv = 0.0;
        if !dead && inv.rename.is_none() {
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
        }
        let l: f32 = (mu * mu + mv * mv) as f32;
        if l > 1.0 {
            mu /= l.sqrt();
            mv /= l.sqrt();
        }
        // C:創造模式 ↔ 生存;創造模式連按兩下空白鍵:飛 / 落下
        if keys.just_pressed(KeyCode::KeyC) && !dead {
            inv.creative = !inv.creative;
            inv.dirty = true;
            if !inv.creative {
                if me.body.flying {
                    me.body.glide = true;
                }
                me.body.flying = false;
                inv.show_hint("生存模式", 1.2);
            } else {
                inv.toast("創造模式:背包裡有全部物品(無限),按 F 飛行");
            }
        }
        // 翅膀(生存模式):戴著就能飛,跟創造模式一樣連按兩下空白鍵
        let wing = if inv.creative { None } else { wings::worn_tier(&g.worn) };
        // F:起飛 / 降落(連按兩下空白鍵也行)
        let mut fly_key = keys.just_pressed(KeyCode::KeyF);
        if keys.just_pressed(KeyCode::Space) {
            let now = inv.clock_now();
            if now - me.space_t < 0.3 {
                fly_key = true;
                me.space_t = -9.0;
            } else {
                me.space_t = now;
            }
        }
        if keys.just_pressed(KeyCode::KeyF) && !(inv.creative || wing.is_some()) && !dead {
            inv.show_hint("要戴翅膀才能飛", 1.5);
        } else if fly_key && (inv.creative || wing.is_some()) && !dead {
            {
                if !me.body.flying && !inv.creative && wings::no_fly(&g.story, me.body.pos) {
                    inv.show_hint("這裡不能飛", 1.5);
                } else {
                    me.body.flying = !me.body.flying;
                    me.body.g = if me.body.flying { 3.0 } else { 0.0 };
                    me.body.glide = !me.body.flying && !inv.creative;
                    inv.show_hint(if me.body.flying { "飛行中 · 空白鍵上升 · Shift 下降 · F 降落" } else { "降落" }, 2.0);
                }
            }
        }
        if me.body.flying && !inv.creative {
            match wing {
                // 拿下翅膀、飛進石台或地下城:滑翔下去
                Some(_) if wings::no_fly(&g.story, me.body.pos) => {
                    me.body.flying = false;
                    me.body.glide = true;
                    inv.show_hint("這裡不能飛,慢慢滑下去", 2.0);
                }
                None => {
                    me.body.flying = false;
                    me.body.glide = true;
                }
                Some(_) => {}
            }
        }
        me.body.ceil = match wing {
            Some(t) if me.body.flying => wings::ceil(&g.world, me.body.pos, t),
            _ => f32::MAX,
        };
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let run = (shift && !me.body.flying) || keys.pressed(KeyCode::ControlLeft);
        let speed = match (me.body.flying, run) {
            // 翅膀:那一級的速度,按 Ctrl 快 1.4 倍
            (true, r) if wing.is_some() => wings::TIERS[wing.unwrap_or(0)].speed * if r { 1.4 } else { 1.0 },
            (true, true) => 14.0,
            (true, false) => 8.0,
            (false, true) => 7.0,
            (false, false) => 5.0,
        } * if me.body.flying { 1.0 } else { 1.0 + g.rpg.eff(rpg::Ef::Ms) + g.rpg.g(gear::Stat::Spd) / 100.0 }
            * if g.farm.buff(farm::Fx::Run) { 1.35 } else { 1.0 }
            * if snow_slows(&g.world, &g.clock, &me.body) { weather::SNOW_WALK } else { 1.0 }
            * if g.health.web > 0.0 && !me.body.flying { 0.45 } else { 1.0 };
        if g.health.web > 2.4 {
            inv.show_hint("被蛛絲黏住了,走不快", 1.5);
        }
        let lift = if !me.body.flying || dead {
            0.0
        } else if keys.pressed(KeyCode::Space) {
            1.0
        } else if shift {
            -1.0
        } else {
            0.0
        };
        me.jump_cd -= dt;
        if keys.pressed(KeyCode::Space) && !me.body.flying && !dead {
            let wet = physics::in_water(&g.world, &me.body);
            if wet || me.jump_cd <= 0.0 {
                let Me { body, .. } = &mut *me;
                if physics::jump(&g.world, body) && !wet {
                    if g.farm.buff(farm::Fx::Jump) && body.g == physics::JUMP_V {
                        body.g = 10.0; // 跳高
                    }
                    me.jump_cd = 0.35;
                }
            }
        }
        // 網頁版的面向:a = 0 朝 +z。Bevy 的 yaw = 0 朝 −z,所以差半圈
        let a = me.yaw + std::f32::consts::PI;
        let steps = (dt / 0.02).ceil().max(1.0) as i32;
        let h = dt / steps as f32;
        let (sun_el, dayf, sun) = sun_now(g.clock.tod);
        let mut out = mobs::Out::default();
        let max_hp = g.max_hp();
        let season = g.season();
        let mut pet_out = pets::Out::default();
        // 連線時一起玩的人(房主這邊的怪物也會追他們)
        let (others, other_ids) = g.net.targets(&g.player_q);
        let guest = g.net.guest();
        // 天氣:起霧怪物要 8 格內才發現你、下雨的晚上怪物多一半;閃電只在第一小步算一次
        let here = g.clock.weather;
        let sight = if here == weather::FOG { weather::FOG_SIGHT } else { mobs::SIGHT };
        let more = if weather::wet(here) { weather::RAIN_MOBS } else { 1.0 };
        let strikes: Vec<[f32; 3]> = precip.strikes.iter().map(|s| s.to_array()).collect();
        let Game { world, mobs, health, chunks, terrain, rpg, pets, story, net, mob_q, arrow_q, ally_q, player_q, .. } = &mut g;
        let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
        let mut pen = pets.pen();
        let (terrain_gen, peace) = (&terrain.0, &story.peace);
        // 小龍身邊 16 格(上下 16 格)不會生怪物
        let dragons: Vec<[f32; 3]> = pen.list.iter().filter(|p| !p.wild && p.s == pets::DRAGON).map(|p| [p.x, p.y, p.z]).collect();
        let peace = *peace;
        let no_spawn = |x: f32, y: f32, z: f32| peace || dragons.iter().any(|d| (d[1] - y).abs() < 16.0 && (d[0] - x).powi(2) + (d[2] - z).powi(2) < 256.0);
        let sky = pets::Sky { dayf, sun_el, season };
        health.set_max(max_hp);
        health.dr = rpg.eff(rpg::Ef::Dr);
        health.def = rpg.g(gear::Stat::Def);
        health.ud = rpg.eff(rpg::Ef::Ud) > 0.0;
        let torch_at = |x: i32, y: i32, z: i32| chunks.torch_at(x, y, z);
        let region = |x: i32, z: i32| terrain_gen.region_at_world(x, z);
        for step in 0..steps {
            let Me { body, .. } = &mut *me;
            let creative = inv.creative;
            let fell = physics::step(world, body, h, a, -mu, mv, speed, lift);
            health.hurt(fell, None, body, creative);
            health.lava(world, body, h, creative);
            let strikes = if step == 0 { &strikes[..] } else { &[] };
            let env = mobs::Env { world, dayf, sun_el, sun, torch: &torch_at, region: &region, creative, no_spawn: &no_spawn, others: &others, sight, more, strikes };
            herd.tick(&env, body, health, h, &mut out);
            rpg.tick(h, creative, health.dead);
            let lead = pets::Lead { x: body.pos[0], y: body.pos[1], z: body.pos[2], a, fly: creative, held: inv.held(), dead: health.dead };
            if !guest {
                pen.tick(world, &lead, &mut herd, &sky, h, &mut pet_out, &mut out);
            }
        }
        drop(pen);
        drop(herd);
        for (k, d, fx, fz) in std::mem::take(&mut out.hit_others) {
            if let Some(&id) = other_ids.get(k) {
                net.hurt_other(player_q, id, d, fx, fz, "");
            }
        }
        if let Some(c) = health.guard.take() {
            out.puffs.push(mobs::Puff::glyph([me.body.pos[0], me.body.pos[1] + 1.0, me.body.pos[2]], c, 6, 0.8, 1.2));
        }
        if std::mem::take(&mut health.saved) {
            inv.toast("不倒!留下 1 點血");
        }
        let feet = me.body.pos;
        give_loot(&mut g, &mut inv, feet, out);
        prog_tick(&mut g, &mut inv, feet, dt);
        tut_tick(&mut g, &mut inv, feet, me.yaw, dt);
        for t in pet_out.toasts {
            inv.toast(t);
        }
        give_all(&mut g, &mut inv, feet, &pet_out.gives);
        if std::mem::take(&mut g.clock.morning) && !guest {
            let Game { world, pets, farm, .. } = &mut g;
            let m = pets.pen().morning(world, farm);
            give_all(&mut g, &mut inv, feet, &m.gives);
            g.wallet.coins += std::mem::take(&mut g.pets.coins);
            for t in m.toasts {
                inv.toast(t);
            }
        }
    }
    let p = me.body.pos;
    let sh = g.health.shake_t;
    let (jx, jy) = if sh > 0.0 { (g.rnd() - 0.5, g.rnd() - 0.5) } else { (0.0, 0.0) };
    tf.translation = Vec3::new(p[0], p[1] + physics::EYE, p[2]);
    tf.rotation = Quat::from_euler(EulerRot::YXZ, me.yaw + jx * sh * 0.03, me.pitch + jy * sh * 0.03, 0.0);
}

/// 按住左鍵(或 F)挖、右鍵(或 E)用手上的東西;看著的方塊畫外框
#[allow(clippy::too_many_arguments)]
fn interact(
    time: Res<Time>,
    mut g: Game,
    mut inv: ResMut<Inv>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    me: Single<(&Me, &Transform)>,
    mut gizmos: Gizmos,
) {
    let (me, tf) = me.into_inner();
    let dt = time.delta_secs().min(0.1);
    g.mining.cd = (g.mining.cd - dt).max(0.0);
    if inv.open || !grabbed(&cursor) || !me.ready || g.health.dead {
        g.mining.at = None;
        return;
    }
    let eye = tf.translation.to_array();
    let look = tf.forward().to_array();
    let held = inv.held();
    if let Some(hit) = physics::target(&g.world, eye, look, false) {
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
    }
    // 拿著藍圖:畫出整棟的範圍,蓋得下是綠的
    if let Some(k) = items::bp_index(held) {
        let o = physics::target(&g.world, eye, look, false);
        if let (Some(p), why) = build::blueprint_plan(&g.world, o.as_ref(), k, edit::facing_dir(look), me.body.pos) {
            let lo = Vec3::new(p.x0 as f32, p.ay as f32, p.z0 as f32);
            let hi = Vec3::new((p.x1 + 1) as f32, (p.y1 + 1) as f32, (p.z1 + 1) as f32);
            let c = if why.is_empty() { Color::srgb(0.47, 0.94, 0.59) } else { Color::srgb(1.0, 0.38, 0.31) };
            gizmos.cube(Transform::from_translation((lo + hi) / 2.0).with_scale(hi - lo), c);
        }
    }

    // ---- 打怪:準心附近有怪物就打牠(按一下打一下),沒有才挖 ----
    let p = me.body.pos;
    let aimed = g.herd().under_aim(p, look).is_some();
    if aimed && mouse.just_pressed(MouseButton::Left) {
        let it = items::info(held);
        let sword = matches!(it.tool, Some((items::Tool::Sword, _)));
        let r = g.rnd();
        let dmg = g.rpg.melee(it.dmg.max(1), sword, r);
        let mut out = mobs::Out::default();
        g.herd().melee(p, look, dmg, &mut out);
        g.sfx.play(sound::Snd::Swing);
        inv.swing = 0.18;
        give_loot(&mut g, &mut inv, p, out);
    }
    // ---- 挖 ----
    if aimed {
        g.mining.at = None;
    } else if mouse.pressed(MouseButton::Left) {
        mine(&mut g, &mut inv, me, eye, look, dt);
    } else {
        g.mining.at = None;
    }

    // ---- 用:箱子、水桶、放方塊 ----
    let tap = mouse.just_pressed(MouseButton::Right) || (keys.pressed(KeyCode::KeyE) && g.mining.cd <= 0.0);
    if !tap {
        return;
    }
    g.mining.cd = 0.15;
    let o = physics::target(&g.world, eye, look, held == items::BUCKET);
    let b = o.as_ref().map_or(block::AIR, |o| g.world.get(o.block[0], o.block[1], o.block[2]));
    let once = mouse.just_pressed(MouseButton::Right) || keys.just_pressed(KeyCode::KeyE);
    // 動物:餵、馴服、摸摸(比準心的方塊近才算)
    let block_d = o.as_ref().map_or(f32::INFINITY, |o| dist3(eye, o.block));
    if let Some(i) = people::pick(&people::spots(&g.story, &g.npc_q), eye, look, block_d) {
        if once {
            inv.page = jobs::Page::Talk(i);
            inv.chest = None;
            ui::set_open(&mut inv, &mut cursor, true);
            inv.page = jobs::Page::Talk(i);
        }
        return;
    }
    if let Some(i) = g.pets.view().pick(eye, look, block_d) {
        let day = g.clock.day;
        let u = g.pets.pen().use_on(i, held, day, inv.creative);
        if u.used {
            if once {
                if u.take {
                    inv.take_held();
                }
                if u.tame {
                    inv.notes.push(prog::Ev::Tame);
                }
                if u.fed {
                    inv.notes.push(prog::Ev::Feed);
                }
                if let Some((h, t)) = u.hint {
                    inv.show_hint(h, t);
                }
                if let Some(t) = u.toast {
                    inv.toast(t);
                }
                for f in &u.puffs {
                    g.fx.puff(f);
                }
                inv.swing = 0.18;
            }
            return;
        }
    }
    if o.is_some() && b == block::BED {
        if once {
            if g.net.guest() {
                g.net.to_host(&serde_json::json!({"t": "sleep"}));
            } else {
                sleep(&mut g, &mut inv);
            }
        }
        return;
    }
    if let Some(o) = &o
        && block::is_chest(b)
    {
        inv.chest = Some(o.block);
        inv.swing = 0.18;
        ui::set_open(&mut inv, &mut cursor, true);
        return;
    }
    // 熟的作物:右鍵收成,就地重種
    if let Some(o) = &o
        && b >= block::CROP0
        && block::stage_of(b) == 3
    {
        let h = with_rnd(&mut g, |g, rnd| farm::harvest(&mut g.world, &mut g.farm, o.block, true, rnd));
        let (loot, msg) = farm::harvest_loot(&h);
        // 創造模式收成:生存背包不動
        if !inv.creative {
            give_all(&mut g, &mut inv, me.body.pos, &loot);
            inv.show_hint(msg, 1.4);
            inv.notes.push(prog::Ev::Harv);
        }
        inv.swing = 0.18;
        return;
    }
    // 裝備:右鍵穿上(原本穿的換到手上這格)
    if gear::part_of(held).is_some() && !inv.creative {
        if once {
            let sel = inv.sel;
            let Game { worn, rpg, .. } = &mut g;
            if let Some(why) = tools::wrong_job(held, rpg.job) {
                inv.toast(why);
            } else if let Some(k) = worn.equip(&mut inv.bag, sel, None, rpg.job) {
                worn.apply(rpg);
                let q = worn.s[k];
                inv.toast(format!("穿上了 {}", gear::slot_name(q.id, q.g)));
                inv.dirty = true;
                inv.swing = 0.18;
            }
        }
        return;
    }
    // 藍圖:對著地面蓋一整棟
    if let Some(k) = items::bp_index(held) {
        if once {
            let (plan, why) = build::blueprint_plan(&g.world, o.as_ref(), k, edit::facing_dir(look), me.body.pos);
            match plan {
                Some(plan) if why.is_empty() => {
                    build::apply_plan(&mut g.world, &plan);
                    if !inv.creative {
                        inv.take_held();
                    }
                    let b = &build::builds()[k];
                    let c = [(plan.x0 + plan.x1 + 1) as f32 / 2.0, plan.ay as f32 + 1.0, (plan.z0 + plan.z1 + 1) as f32 / 2.0];
                    g.fx.puff(&mobs::Puff::new(c, 0xebe1cd, 40, b.w.max(b.d) as f32 * 0.6, 3.0));
                    g.story.built[k] = g.story.built[k].saturating_add(1);
                    inv.notes.push(prog::Ev::Build);
                    inv.toast(format!("蓋好了:{}", items::BP_LIST[k].0));
                    inv.swing = 0.18;
                }
                _ => inv.show_hint(why, 1.8),
            }
        }
        return;
    }
    // 召喚石:在那一區的祭壇旁邊叫出 Boss
    if (items::BOSS0..items::BOSS0 + items::BOSS_N.len() as Id).contains(&held) {
        if once {
            let r = (held - items::BOSS0) as usize;
            if inv.creative {
                inv.show_hint("創造模式叫不出 Boss(怪物不會打創造模式的人)", 2.0);
                return;
            }
            let p = me.body.pos;
            if g.story.peace {
                inv.show_hint("和平模式不能叫 Boss", 2.0);
                return;
            }
            if g.net.guest() {
                // 怪物是房主的:請房主叫(成功了房主會說,召喚石才拿掉)
                g.net.ask_boss(r, p, me.yaw, me.pitch);
                inv.swing = 0.18;
                return;
            }
            let (p, home) = match arena::summon_at(&g.story.arenas, r, items::BOSS_N[r], p) {
                Ok(Some(c)) => (c, Some(c)),
                Ok(None) => (p, None),
                Err(why) => {
                    inv.show_hint(why, 3.0);
                    return;
                }
            };
            let here = g.terrain.0.region_at_world(p[0].floor() as i32, p[2].floor() as i32) as usize;
            let peace = g.story.peace;
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            match mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_boss(world, r, here, peace, p, me.yaw + std::f32::consts::PI, home) {
                Ok(s) => {
                    inv.take_held();
                    inv.toast(s);
                    inv.swing = 0.18;
                }
                Err(why) => inv.show_hint(why, 2.0),
            }
        }
        return;
    }
    // 料理:右鍵吃掉
    if let Some(j) = farm::dish_of(held) {
        if once {
            let msg = farm::eat(&mut g.farm, j);
            let max = g.max_hp();
            g.health.set_max(max);
            g.health.hp = (g.health.hp + farm::DISHES[j].heal as i32).min(max);
            inv.take_held();
            inv.toast(msg);
            g.sfx.play(sound::Snd::Eat);
            inv.swing = 0.18;
        }
        return;
    }
    let it = items::info(held);
    if it.bow {
        // 弓:一次射一支,背包裡要有箭(飛的時候不用)
        if mouse.just_pressed(MouseButton::Right) || keys.just_pressed(KeyCode::KeyE) {
            if inv.creative || inv.bag.take(items::ARROW, 1) {
                inv.dirty = true;
                let r = g.rnd();
                let d = g.rpg.arrow_dmg(r);
                g.herd().shoot(me.body.pos, look, d);
                inv.swing = 0.18;
            } else {
                inv.show_hint("背包裡沒有箭(木頭可以做箭)", 1.5);
            }
        }
        return;
    }
    // 技能書、修練卷軸:右鍵讀
    if (rpg::book_skill(held).is_some() || rpg::scroll_xp(held) > 0)
        && (mouse.just_pressed(MouseButton::Right) || keys.just_pressed(KeyCode::KeyE))
    {
        match g.rpg.read(held) {
            Ok(msg) => {
                inv.take_held();
                inv.toast(msg);
                inv.swing = 0.18;
            }
            Err(msg) if !msg.is_empty() => inv.show_hint(msg, 1.8),
            Err(_) => {}
        }
        return;
    }
    let Some(o) = o else { return };
    if held == items::BUCKET {
        if block::is_liquid(b) {
            let [x, y, z] = o.block;
            g.world.set(x, y, z, block::AIR);
            inv.swap_held(if b == block::WATER { items::WATER_BUCKET } else { items::LAVA_BUCKET });
            g.sfx.at(sound::Snd::Splash, mid(o.block));
            inv.swing = 0.18;
        }
        return;
    }
    if held == items::WATER_BUCKET || held == items::LAVA_BUCKET {
        let [x, y, z] = o.prev;
        let cur = g.world.get(x, y, z);
        if g.world.loaded(x, z) && (cur == block::AIR || cur == block::TALL) {
            g.world.set(x, y, z, if held == items::WATER_BUCKET { block::WATER } else { block::LAVA });
            inv.swap_held(items::BUCKET);
            g.sfx.at(sound::Snd::Splash, mid([x, y, z]));
            inv.swing = 0.18;
        }
        return;
    }
    if let Some((items::Tool::Hoe, tier)) = it.tool {
        if farm::till(&mut g.world, o.block, tier).is_empty() {
            inv.show_hint("草地或泥土才能翻土", 1.5);
        } else {
            inv.swing = 0.18;
        }
        return;
    }
    if let Some(c) = farm::seed_crop(held) {
        let season = g.season();
        match farm::plant(&mut g.world, o.block, c, season) {
            Some(warn) => {
                inv.take_held();
                inv.swing = 0.18;
                tut_mark(&mut g, &mut inv, 5);
                if !warn.is_empty() {
                    inv.show_hint(warn, 2.6);
                }
            }
            None => inv.show_hint("種在耕地上(先用鋤頭翻土)", 1.5),
        }
        return;
    }
    if held == items::CAN {
        if farm::water_at(&mut g.world, o.block).is_some() {
            inv.swing = 0.18;
        } else {
            inv.show_hint("對著耕地或作物澆水", 1.5);
        }
        return;
    }
    if held == items::FERT {
        if farm::fertilize(&mut g.world, o.block).is_some() {
            inv.take_held();
            inv.swing = 0.18;
        } else {
            inv.show_hint("對著還沒施肥的耕地", 1.5);
        }
        return;
    }
    if items::placeable(held) && edit::place(&mut g.world, &me.body, &o, held as u8, look) {
        g.sfx.at(sound::Snd::Place, mid(o.prev));
        inv.take_held();
        inv.swing = 0.18;
        tut_mark(&mut g, &mut inv, 3);
    }
}

/// 方塊的中心
fn mid(c: [i32; 3]) -> [f32; 3] {
    [c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5]
}

/// 用遊戲的亂數跑一段要亂數的程式(農場的規則拿 &mut dyn FnMut() -> f32)
fn with_rnd<T>(g: &mut Game, f: impl FnOnce(&mut Game, &mut dyn FnMut() -> f32) -> T) -> T {
    let mut seed = g.clock.rng;
    let mut rnd = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let out = f(g, &mut rnd);
    g.clock.rng = seed;
    out
}

/// 東西放進背包,放不下的掉在腳邊
fn give_all(g: &mut Game, inv: &mut Inv, feet: [f32; 3], list: &[(Id, u16)]) {
    for &(id, n) in list {
        let left = inv.give(id, n, 0);
        if left > 0 {
            g.drops.at_feet(feet, Slot::new(id, left));
        }
    }
}

/// 床:晚上睡到天亮。作物照睡掉的時間長,怪物散掉,血補滿
fn sleep(g: &mut Game, inv: &mut Inv) {
    if g.clock.tod > 0.25 && g.clock.tod < 0.75 {
        inv.show_hint("只有晚上才能睡覺", 1.5);
        return;
    }
    let hours = if g.clock.tod >= 0.75 { 1.25 - g.clock.tod } else { 0.25 - g.clock.tod } * 24.0;
    if g.clock.tod >= 0.75 {
        new_day(&mut g.clock, &mut g.say);
    }
    g.clock.tod = 0.25;
    g.farm.hours += hours as f64;
    g.pets.pen().grow(hours);
    g.clock.morning = true;
    g.mobs.clear_mobs();
    g.health.hp = g.max_hp();
    g.clock.sleep_fade = 1.0;
    let day = g.clock.day;
    let season = SEASONS[g.season()];
    inv.toast(format!("早安!第 {day} 天 · {season}天"));
    g.saves.save_now = true;
}

/// 打倒怪物拿到的:暗核進背包(滿了掉腳邊),區域素材掉在地上;經驗;火球炸開的方塊;特效
fn give_loot(g: &mut Game, inv: &mut Inv, feet: [f32; 3], out: mobs::Out) {
    for &k in &out.killed {
        g.rpg.kill(k);
        inv.notes.push(prog::Ev::Kill(k));
    }
    for &(p, r) in &out.booms {
        g.sfx.at(sound::Snd::Boom, p);
        let mut seed = g.clock.rng;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let drops = rpg::boom_blocks(&mut g.world, p, r, &mut rnd);
        g.clock.rng = seed;
        for (id, q) in drops {
            let (vx, vz) = ((g.rnd() - 0.5) * 4.0, (g.rnd() - 0.5) * 4.0);
            g.drops.spawn(Slot::new(id, 1), q, [vx, 3.5, vz], 0.4);
        }
    }
    for (name, p) in &out.rings {
        g.fx.ring(name, *p);
    }
    for f in &out.puffs {
        g.fx.puff(f);
    }
    if out.core > 0 {
        let left = inv.give(items::DARK_CORE, out.core as u16, 0);
        if left > 0 {
            g.drops.at_feet(feet, Slot::new(items::DARK_CORE, left));
        }
    }
    for (id, p) in out.drops {
        g.drops.spawn(Slot::new(id, 1), p, [0.0, 3.0, 0.0], 0.4);
    }
    for s in &out.say {
        inv.toast(s.clone());
    }
    // 打倒 Boss:一件地區套裝(史詩或傳說)、區域素材、暗核
    for &(k, p) in &out.boss_down {
        let kd = &mobs::KINDS[k];
        let reg = kd.reg.max(0) as usize;
        let at = |g: &mut Game, s: Slot| {
            let v = [(g.rnd() - 0.5) * 4.0, 4.5, (g.rnd() - 0.5) * 4.0];
            g.drops.spawn(s, [p[0], p[1] + 1.0, p[2]], v, 0.8);
        };
        let id = gear::id(2 + reg, (g.rnd() * 5.0) as usize % 5);
        let gg = gear::roll(gear::Src::Boss, &mut || g.rnd());
        at(g, Slot { id, n: 1, g: gg });
        at(g, Slot::new(items::MAT0 + reg as Id, 4));
        at(g, Slot::new(items::DARK_CORE, kd.core as u16));
        if let Some(b) = kd.boss {
            g.fx.puff(&mobs::Puff::new([p[0], p[1] + 1.5, p[2]], b.fx, 24, 1.6, 3.0));
        }
        g.story.boss_beaten |= 1 << reg;
        inv.notes.push(prog::Ev::Boss(reg));
        inv.toast(format!("打倒了 {}!牠掉了一件裝備", kd.n));
    }
    for p in out.gear {
        let reg = g.terrain.0.region_at_world(p[0].floor() as i32, p[2].floor() as i32) as usize;
        let id = gear::id(2 + reg.min(4), (g.rnd() * 5.0) as usize % 5);
        let gg = gear::roll(gear::Src::Drop, &mut || g.rnd());
        g.drops.spawn(Slot { id, n: 1, g: gg }, p, [0.0, 3.4, 0.0], 0.4);
    }
}

/// 挖一下(按住每幀呼叫):對的工具挖得快,等級不夠挖不動,雜草一下就掉;挖下來的東西放進背包
fn mine(g: &mut Game, inv: &mut Inv, me: &Me, eye: [f32; 3], look: [f32; 3], dt: f32) {
    let Some(hit) = physics::target(&g.world, eye, look, false) else {
        g.mining.at = None;
        return;
    };
    let c = hit.block;
    let b = g.world.get(c[0], c[1], c[2]);
    if b == block::AIR || c[1] < 1 {
        g.mining.at = None;
        return;
    }
    if arena::locked(&g.story.arenas, c) {
        g.mining.at = None;
        inv.show_hint("祭壇挖不壞", 1.2);
        return;
    }
    if inv.creative {
        // 一下就掉,但不是一幀一塊;不給東西
        if inv.ccd <= 0.0 {
            if let Some(s) = block::is_chest(b).then(|| g.world.take_chest(c[0], c[1], c[2])).flatten() {
                g.drops.spill(c, &s);
            }
            edit::break_block(&mut g.world, c);
            g.sfx.at(sfx::break_snd(b), mid(c));
            inv.ccd = 0.2;
            inv.swing = 0.18;
        }
        g.mining.at = None;
        return;
    }
    let held = inv.held();
    let prog = match g.mining.at {
        Some((cell, p)) if cell == c => p,
        _ => 0.0,
    };
    if b == block::TALL || b >= block::CROP0 {
        // 植物一下就掉:作物給作物或種子,雜草有時候給種子
        break_plant(g, inv, me, c);
        g.mining.at = None;
        inv.swing = 0.18;
        return;
    }
    if let Some(h) = items::tier_hint(b, held) {
        g.mining.at = Some((c, 0.0));
        inv.show_hint(h, 1.2);
        return;
    }
    let fast = if g.farm.buff(farm::Fx::Dig) { 1.6 } else { 1.0 };
    let prog = prog + dt * items::mine_rate(b, held) * fast;
    if prog < 1.0 {
        g.mining.at = Some((c, prog));
        return;
    }
    g.mining.at = None;
    inv.swing = 0.18;
    // 挖耕地(或任何東西)時,上面的作物一起掉
    let up = [c[0], c[1] + 1, c[2]];
    let ub = g.world.get(up[0], up[1], up[2]);
    if ub == block::TALL || ub >= block::CROP0 {
        break_plant(g, inv, me, up);
    }
    let spilled = if block::is_chest(b) { g.world.take_chest(c[0], c[1], c[2]) } else { None };
    let got = edit::break_block(&mut g.world, c);
    if got == block::AIR {
        return;
    }
    g.sfx.at(sfx::break_snd(b), mid(c));
    tut_mark(g, inv, 2);
    if let Some(s) = spilled {
        g.drops.spill(c, &s);
    }
    let id = items::drop_of(got);
    let left = inv.give(id, 1, 0);
    if left > 0 {
        g.drops.at_feet(me.body.pos, Slot::new(id, left));
    }
    // 礦石裡偶爾藏著寵物蛋
    let egg = if got == block::DIAMOND && g.rnd() < 0.08 {
        Some((block::EGG3, "翠玉礦裡藏著一顆龍蛋!"))
    } else if got == block::STONE && c[1] < 8 && g.rnd() < 0.005 {
        Some((block::EGG3 - 1, "石頭裡挖出一顆稀有寵物蛋!"))
    } else {
        None
    };
    if let Some((e, msg)) = egg {
        give_all(g, inv, me.body.pos, &[(e as Id, 1)]);
        inv.toast(msg);
    }
}

fn break_plant(g: &mut Game, inv: &mut Inv, me: &Me, c: [i32; 3]) {
    let season = g.season();
    let (loot, msg) = with_rnd(g, |g, rnd| farm::break_plant(&mut g.world, &mut g.farm, c, season, rnd));
    g.sfx.at(sound::Snd::BreakSoft, mid(c));
    give_all(g, inv, me.body.pos, &loot);
    if !msg.is_empty() {
        inv.show_hint(msg, 1.4);
    }
}

/// 地上的東西:跟著物理走(同樣的小步數),走過去就撿起來
fn tick_drops(time: Res<Time>, world: Res<World>, mut drops: ResMut<drops::Drops>, mut drop_q: Query<&'static mut drops::Drop>, mut inv: ResMut<Inv>, me: Single<&Me>, mut sfx: ResMut<sfx::Sfx>) {
    let mut pile = drops::pile(&mut drops, &mut drop_q);
    if !me.ready || pile.list.is_empty() {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let steps = (dt / 0.02).ceil().max(1.0) as i32;
    let h = dt / steps as f32;
    let mut got = Vec::new();
    for _ in 0..steps {
        got.extend(pile.tick(&world, h, Some(me.body.pos), &mut inv.bag, |x, z| world.loaded(x.floor() as i32, z.floor() as i32)));
    }
    if !got.is_empty() {
        sfx.play(sound::Snd::Pickup);
    }
    for p in got {
        inv.picked(p.id, p.n);
        inv.dirty = true;
    }
}

/// 水和岩漿流動、沙子掉落、草地蔓延
/// 水流、草長;改過的區塊排去重畫
fn simulate(time: Res<Time>, mut world: ResMut<World>, mut ch: ResMut<Chunks>, clock: Res<Clock>, net: Res<mp::Net>) {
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

/// 農場時鐘、作物長大、蛋孵化;順便把換季之類的通知跳出來
fn farming(
    time: Res<Time>,
    (mut world, ch, net): (ResMut<World>, Res<Chunks>, Res<mp::Net>),
    (mut clock, mut say): (ResMut<Clock>, ResMut<Says>),
    (mut farm, mut pets, mut fx): (ResMut<farm::Farm>, pets::PetsMut, ResMut<fx::Fx>),
    (mut health, rpg, terrain): (ResMut<mobs::Health>, Res<rpg::Rpg>, Res<Terrain>),
    mut inv: ResMut<Inv>,
) {
    let dt = time.delta_secs().min(0.1);
    clock.sleep_fade = (clock.sleep_fade - dt * 0.8).max(0.0);
    for s in std::mem::take(&mut say.0) {
        inv.toast(s);
    }
    let was_hp = farm.buff(farm::Fx::Hp);
    if !farm.advance(dt, 0.0) || net.guest() {
        return;
    }
    if was_hp && !farm.buff(farm::Fx::Hp) {
        health.set_max(max_hp(&rpg, &farm));
    }
    let (sun_el, _, _) = sun_now(clock.tod);
    let season = clock.season();
    let wx = clock.wx;
    let rain_at = |x: i32, z: i32| weather::wet(wx[(terrain.0.region_at_world(x, z) as usize).min(4)]);
    let news = {
        let pv = pets.view();
        let near = |ab: pets::Abil, p: [f32; 3], r: f32| pv.near(ab, p, r, 4.0);
        let hatch_room = pets::PET_MAX.saturating_sub(pv.tamed_count());
        let torch_at = |x: i32, y: i32, z: i32| ch.torch_at(x, y, z);
        let env = farm::Env { season, rain: &rain_at, sun_up: sun_el > 0.0, torch: &torch_at, pet: &near, hatch_room };
        let mut rnd = || clock.rnd();
        farm::tick(&mut world, &mut farm, &env, &mut rnd)
    };
    for n in news {
        match n {
            farm::News::Found(c) => inv.toast(format!("發現新品種:{}!", farm::CROPS[c].n)),
            farm::News::Hatch(egg, at) => {
                let msg = pets.pen().hatch(egg, at, clock.day);
                let p = [at[0] as f32 + 0.5, at[1] as f32 + 0.5, at[2] as f32 + 0.5];
                fx.puff(&mobs::Puff::new(p, 0xfff6d8, 12, 0.6, 1.6));
                inv.toast(msg);
            }
        }
    }
}

fn start_meshing(mut ch: ResMut<Chunks>, world: Res<World>, me: Single<&Me>) {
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
fn finish_meshing(mut commands: Commands, mut ch: ResMut<Chunks>, world: Res<World>, mut meshes: ResMut<Assets<Mesh>>) {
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

fn hud(
    (world, terrain, chunks, clock, mining, mob_q): (Res<crate::world::World>, Res<crate::Terrain>, Res<crate::Chunks>, Res<crate::Clock>, Res<crate::Mining>, Query<&crate::mobs::Mob>),
    (farm, pets, wallet, story, quests, tut): (Res<crate::farm::Farm>, crate::pets::PetsRef, Res<crate::Wallet>, Res<crate::Story>, Res<crate::village::Quests>, Res<crate::Tut>),
    folk: people::Folk,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    me: Single<(&Me, &Transform)>,
    inv: Res<Inv>,
    mut materials: ResMut<Assets<VoxelMaterial>>,
    (mini, mut parts, mut spans): (Option<Res<crate::minimap::Mini>>, Query<(&Hud, &mut Text, &mut Node, Option<&Children>), Without<HudAim>>, Query<&mut TextSpan>),
    mut aim: Single<(&mut Text, &mut Node), (With<HudAim>, Without<Hud>)>,
) {
    let (me, tf) = me.into_inner();
    let p = me.body.pos;
    let (wx, wz) = (p[0].floor() as i32, p[2].floor() as i32);
    let region = terrain::REGION_NAMES[terrain.0.region_at_world(wx, wz) as usize];
    let mins = (clock.tod * 24.0 * 60.0) as u32;
    let help = if inv.open {
        ""
    } else if grabbed(&cursor) {
        "WASD 走  Shift 跑  空白鍵 跳  左鍵 按住挖  右鍵/E 放、用  1–6 換  I 背包  Q 丟  T 快轉  F 起飛/降落  C 創造模式  Esc 放開滑鼠"
    } else {
        "點一下畫面開始玩"
    };
    let info = format!(
        "第 {} 天  {}  {:02}:{:02}  {}  金幣 {}\n{}",
        clock.day,
        SEASONS[clock.season()],
        mins / 60,
        mins % 60,
        weather::NAMES[clock.weather as usize],
        wallet.coins,
        region,
    );
    let coord = format!(
        "座標: X: {:.0}  Y: {:.0}  Z: {:.0}{}",
        p[0],
        p[1],
        p[2],
        match (inv.creative, me.body.flying) {
            (true, true) => "  創造模式 · 飛行中",
            (true, false) => "  創造模式",
            _ => "",
        }
    );
    // 任務:新手引導是主線,村子的任務排在下面
    let tq = tut_line(&tut);
    let qline = quests.hud(&|id| inv.bag.count(id));
    let vq = (!qline.is_empty() && !inv.creative).then(|| ("任務".to_string(), qline.trim_start_matches("任務:").to_string()));
    let mut extra = help.to_string();
    let buffs = farm::buff_text(&farm);
    if !buffs.is_empty() {
        extra = if extra.is_empty() { format!("料理效果:{buffs}") } else { format!("料理效果:{buffs}\n{extra}") };
    }
    // 小地圖按 M 會放大,下面的字跟著往下
    let map = if mini.is_some_and(|m| m.big) { 128.0 * 3.0 } else { 64.0 * 3.0 };
    for (part, mut t, mut node, kids) in &mut parts {
        let (main, rest, show) = match *part {
            Hud::Coord => (coord.clone(), None, true),
            Hud::Extra => (extra.clone(), None, !extra.is_empty()),
            Hud::Info => {
                if node.top != px(map + 14.0) {
                    node.top = px(map + 14.0);
                    node.width = px(map);
                }
                (info.clone(), None, !inv.open)
            }
            Hud::Quest(k) => match if k == 0 { tq.clone() } else { vq.clone() } {
                Some((l, w)) => (l, Some(format!("  ·  {w}")), true),
                None => (String::new(), None, false),
            },
        };
        let d = if show { Display::Flex } else { Display::None };
        if node.display != d {
            node.display = d;
        }
        if t.0 != main {
            t.0 = main;
        }
        if let (Some(r), Some(kids)) = (rest, kids)
            && let Some(&c) = kids.first()
            && let Ok(mut sp) = spans.get_mut(c)
            && sp.0 != r
        {
            sp.0 = r;
        }
    }
    let aim_top = px(map + 62.0);
    if aim.1.top != aim_top {
        aim.1.top = aim_top;
    }
    let mut mob_list: Vec<&mobs::Mob> = mob_q.iter().collect();
    mob_list.sort_by_key(|m| m.id);
    // 挖的裂痕:傳給著色器
    let mine = match mining.at {
        Some((c, p)) if p > 0.0 => {
            Vec4::new(c[0] as f32, c[1] as f32, c[2] as f32, textures::CRACK0 as f32 + (p.min(0.999) * 10.0).floor())
        }
        _ => Vec4::new(0.0, 0.0, 0.0, -1.0),
    };
    for h in [chunks.solid.clone(), chunks.blend.clone()] {
        if let Some(m) = materials.get(&h)
            && m.u.mine != mine
            && let Some(mut m) = materials.get_mut(&h)
        {
            m.u.mine = mine;
        }
    }
    let look = tf.forward().to_array();
    let eye = tf.translation.to_array();
    let block_d = physics::target(&world, eye, look, false).map_or(f32::INFINITY, |h| dist3(eye, h.block));
    aim.0.0 = if let Some(i) = people::pick(&people::spots(&story, &folk), eye, look, block_d) {
        format!("{} · 右鍵說話", village::NPCS[i].n)
    } else if let Some(i) = pets.view().pick(eye, look, block_d) {
        pets.view().tip(i, inv.held(), clock.day)
    } else if let Some(i) = mobs::under_aim(mob_list.iter().copied(), me.body.pos, look) {
        let m = mob_list[i];
        format!("{}  {} / {}", m.kind().n, m.hp.max(0), m.mx)
    } else if let Some(k) = items::bp_index(inv.held()) {
        // 拿著藍圖:蓋得下嗎
        let o = physics::target(&world, eye, look, false);
        let (_, why) = build::blueprint_plan(&world, o.as_ref(), k, edit::facing_dir(look), me.body.pos);
        let b = &build::builds()[k];
        let what = if why.is_empty() {
            format!("右鍵在這裡蓋(寬 {} × 深 {} × 高 {},正面朝你)", b.w, b.d, b.h)
        } else {
            why
        };
        format!("{}藍圖 · {what}", items::BP_LIST[k].0)
    } else {
        match physics::target(&world, tf.translation.to_array(), look, false) {
            Some(h) => {
                let torch_at = |x: i32, y: i32, z: i32| chunks.torch_at(x, y, z);
                let pv = pets.view();
                let near = |ab: pets::Abil, p: [f32; 3], r: f32| pv.near(ab, p, r, 4.0);
                let hatch_room = pets::PET_MAX.saturating_sub(pv.tamed_count());
                let rain_at = |x: i32, z: i32| weather::wet(clock.wx[(terrain.0.region_at_world(x, z) as usize).min(4)]);
                let env = farm::Env {
                    season: clock.season(),
                    rain: &rain_at,
                    sun_up: sun_now(clock.tod).0 > 0.0,
                    torch: &torch_at,
                    pet: &near,
                    hatch_room,
                };
                farm::tip(&world, h.block, &env)
                    .unwrap_or_else(|| block::name(world.get(h.block[0], h.block[1], h.block[2])).to_string())
            }
            None => String::new(),
        }
    };
}

/// 血量的心、受傷變紅、被擊倒的畫面;按重生(或 R)回出生點
#[allow(clippy::too_many_arguments)]
fn combat_ui(
    clock: Res<crate::Clock>, mut mining: ResMut<crate::Mining>, mut mobs: ResMut<crate::mobs::Mobs>, mut health: ResMut<crate::mobs::Health>, net: Res<crate::mp::Net>,
    (keys, mouse, time): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>, Res<Time>),
    mut me: Single<&mut Me>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut inv: ResMut<Inv>,
    window: Single<&Window, With<PrimaryWindow>>,
    button: Query<(&ComputedNode, &UiGlobalTransform), With<RespawnButton>>,
    mut hp_ui: Query<(&ui::HpBar, Option<&mut Node>, Option<&mut Text>, &mut Visibility), (Without<DmgOverlay>, Without<DeadOverlay>)>,
    mut dmg: Single<(&mut BackgroundGradient, &mut Visibility), (With<DmgOverlay>, Without<DeadOverlay>)>,
    mut dead_ui: Single<&mut Visibility, (With<DeadOverlay>, Without<DmgOverlay>, Without<ui::HpBar>)>,
) {
    let creative = inv.creative;
    let hp = health.hp;
    let max = health.max;
    // 生命條:照比例填滿,上面寫數字;創造模式不用看血
    for (b, n, t, mut v) in hp_ui.iter_mut() {
        match b {
            ui::HpBar::Box => *v = if creative { Visibility::Hidden } else { Visibility::Inherited },
            ui::HpBar::Fill => {
                if let Some(mut n) = n {
                    n.width = percent(100.0 * hp.max(0) as f32 / max.max(1) as f32);
                }
            }
            ui::HpBar::Text => {
                if let Some(mut t) = t {
                    let s = format!("生命 {} / {}", hp.max(0), max);
                    if t.0 != s {
                        t.0 = s;
                    }
                }
            }
        }
    }
    // 四周的紅:被擊倒、剛被打、血少的時候一直微微閃
    let h = &health;
    let t = time.elapsed_secs();
    let o = if h.dead {
        0.55
    } else if h.hurt_t > 0.0 {
        h.hurt_t / 0.35 * 0.6
    } else if hp < 7 && !creative {
        0.16 + 0.05 * (t * 4.0).sin()
    } else {
        0.0
    };
    let (grad, vis) = &mut *dmg;
    if clock.sleep_fade > 0.0 {
        // 睡醒:黑畫面慢慢亮回來
        **vis = Visibility::Visible;
        let a = clock.sleep_fade.min(1.0);
        let c = Color::srgba(0.0, 0.0, 0.02, a);
        grad.0 = vec![Gradient::Linear(LinearGradient::new(0.0, vec![ColorStop::auto(c), ColorStop::auto(c)]))];
    } else if o > 0.0 {
        **vis = Visibility::Visible;
        grad.0 = vec![Gradient::Radial(RadialGradient::new(
            UiPosition::CENTER,
            RadialGradientShape::FarthestCorner,
            vec![
                ColorStop::new(Color::srgba(190.0 / 255.0, 20.0 / 255.0, 40.0 / 255.0, 0.0), percent(35)),
                ColorStop::new(Color::srgba(190.0 / 255.0, 20.0 / 255.0, 40.0 / 255.0, 0.55 * o), percent(100)),
            ],
        ))];
    } else {
        **vis = Visibility::Hidden;
    }
    let dead = health.dead;
    **dead_ui = if dead { Visibility::Visible } else { Visibility::Hidden };
    if !dead {
        return;
    }
    // 被擊倒:放開滑鼠,關掉背包,等按重生
    if grabbed(&cursor) || inv.open {
        ui::set_open(&mut inv, &mut cursor, false);
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
    let pressed = mouse.just_pressed(MouseButton::Left)
        && window.physical_cursor_position().is_some_and(|c| button.iter().any(|(n, tf)| n.contains_point(*tf, c)));
    if pressed || keys.just_pressed(KeyCode::KeyR) || keys.just_pressed(KeyCode::Enter) {
        health.respawn();
        if !net.on() {
            mobs.clear();
        }
        mining.at = None;
        me.body = physics::Player::new([0.5, 0.0, 0.5]);
        me.ready = false;
        me.from_save = false;
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
}

/// 跟方塊的打光一樣:天光 × 0.7 + 白天的太陽,火把旁邊再亮起來
pub fn bright_fn<'a>(chunks: &'a Chunks, clock: &Clock) -> impl Fn(Vec3) -> f32 + 'a {
    let (sun_el, dayf, _) = sun_now(clock.tod);
    let light = (sun_el * 1.4 + 0.5).clamp(0.22, 1.0) * clock.dim();
    let sky = (light * 0.7 + dayf * 0.4).min(1.0);
    move |p: Vec3| -> f32 {
        let t = chunks.torch_at(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) as f32 / 14.0;
        sky.max((sky + t * t * 0.9).min(1.0))
    }
}

/// 天色的亮度(地上的東西、怪物用)
/// 第一次開這個世界:新世界在出生點周圍蓋村子;每個世界(舊的也是)蓋一次地城。
/// 在一個暫用的世界裡蓋好,改到的區塊直接存檔,之後照平常載入
/// world.txt:打倒過的 Boss、蓋過的藍圖、和平模式
fn world_text(g: &Game) -> String {
    format!("w7\n{}\n{}\n{}\n", g.story.boss_beaten, g.story.built.map(|b| b.to_string()).join(" "), g.story.peace as u8)
}
fn world_from_text(t: &str) -> (u8, [u16; 5], bool) {
    let mut l = t.lines();
    if l.next() != Some("w7") {
        return (0, [0; 5], false);
    }
    let bb = l.next().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0) & 31;
    let mut built = [0u16; 5];
    for (k, v) in l.next().unwrap_or("").split_whitespace().take(5).enumerate() {
        built[k] = v.parse().unwrap_or(0);
    }
    (bb, built, l.next().is_some_and(|v| v.trim() == "1"))
}

/// 世界第一次開:蓋村子(只有新世界)、挖地城、蓋 Boss 場地、放村民。舊存檔第一次開也補上地城、場地和村民
fn make_world(dir: &std::path::Path, tg: &terrain::Gen, fresh: bool) -> (Vec<dungeon::Dun>, Vec<village::Spot>, Vec<arena::Arena>) {
    let dun = save::load_text(dir, "dungeons.txt").map(|t| dungeon::from_text(&t));
    let npcs = save::load_text(dir, "npcs.txt").map(|t| village::spots_from(&t)).filter(|l| !l.is_empty());
    let ars = save::load_text(dir, "arenas.txt").map(|t| arena::from_text(&t));
    if let (Some(d), Some(n), Some(a)) = (&dun, &npcs, &ars) {
        return (d.clone(), n.clone(), a.clone());
    }
    let t0 = std::time::Instant::now();
    let mut w = World::default();
    let r = dungeon::HALF / CW;
    for cz in -r - 1..=r {
        for cx in -r - 1..=r {
            let c = save::load_chunk(dir, (cx, cz)).unwrap_or_else(|| tg.generate((cx, cz)));
            w.chunks.insert((cx, cz), c);
        }
    }
    let n = if fresh && dun.is_none() { build::village(&mut w) } else { 0 };
    let list = match dun {
        Some(d) => d,
        None => dungeon::build(&mut w, tg, SEED),
    };
    let spots = npcs.unwrap_or_else(|| village::place(&w));
    if let Err(e) = save::save_text(dir, "npcs.txt", &village::spots_text(&spots)) {
        error!("村民存檔失敗: {e}");
    }
    let ars = ars.unwrap_or_else(|| {
        let avoid: Vec<(i32, i32)> = list.iter().map(|d| (d.e[0], d.e[2])).chain(spots.iter().map(|s| (s.x.floor() as i32, s.z.floor() as i32))).collect();
        arena::build(&mut w, tg, SEED, &avoid)
    });
    let mut saved = 0;
    for (cp, c) in &w.chunks {
        if c.dirty {
            match save::save_chunk(dir, *cp, c) {
                Ok(()) => saved += 1,
                Err(e) => error!("存檔失敗 {cp:?}: {e}"),
            }
        }
    }
    if let Err(e) = save::save_text(dir, "dungeons.txt", &dungeon::to_text(&list)) {
        error!("地城存檔失敗: {e}");
    }
    if let Err(e) = save::save_text(dir, "arenas.txt", &arena::to_text(&ars)) {
        error!("Boss 場地存檔失敗: {e}");
    }
    info!("新世界:村子 {n} 棟、地城 {} 座、Boss 場地 {} 座,存了 {saved} 個區塊,{:.0} ms", list.len(), ars.len(), t0.elapsed().as_secs_f32() * 1000.0);
    for d in &list {
        info!("地城 {} 入口 {:?} 寶箱 {:?}", terrain::REGION_NAMES[d.r], d.e, d.t);
    }
    for a in &ars {
        info!("Boss 場地 {} 祭壇 {:?}", terrain::REGION_NAMES[a.r], a.a);
    }
    info!("村民 {} 個:{:?}", spots.len(), spots.iter().map(|s| (s.x, s.y, s.z)).collect::<Vec<_>>());
    (list, spots, ars)
}

/// 成就要看的:世界、職業、寵物現在的樣子
fn prog_ctx(g: &Game) -> prog::Ctx {
    prog::Ctx {
        quest_ch: g.quests.ch,
        crops: g.farm.discovered.count_ones(),
        crops_all: farm::CROPS.len() as u32,
        tamed_kinds: g.pets.tamed_n(),
        pets_all: pets::PETS.len() as u32,
        lv: if g.rpg.job.is_some() { g.rpg.lv.max(0) as u32 } else { 0 },
        lv_max: rpg::LV_MAX as u32,
        facs: g.rpg.fac.iter().filter(|f| f.is_some()).count() as u32,
    }
}

/// 新手引導的六步
const TUT: [&str; 6] = [
    "用 WASD 移動",
    "點一下畫面,再移動滑鼠看看四周",
    "對準一個方塊,按住左鍵把它挖掉",
    "按 1 拿泥土,對著地面按右鍵放下",
    "按 I 打開背包看看",
    "拿鋤頭對草地按右鍵翻土,再拿種子對耕地按右鍵種下",
];
/// 新手引導:第 k 步做到了
fn tut_mark(g: &mut Game, inv: &mut Inv, k: usize) {
    let Some(v) = g.tut.on else { return };
    if v >> k & 1 != 0 {
        return;
    }
    let v = v | 1 << k;
    if v == 63 {
        g.tut.on = None;
        inv.toast("新手引導完成!更多玩法在背包的「設定」頁");
    } else {
        g.tut.on = Some(v);
        g.tut.ok = 1.4;
    }
}
/// 新手引導:走了幾步、轉了多少頭、打開背包了沒
fn tut_tick(g: &mut Game, inv: &mut Inv, feet: [f32; 3], yaw: f32, dt: f32) {
    if g.tut.on.is_none() {
        return;
    }
    g.tut.ok = (g.tut.ok - dt).max(0.0);
    if let Some((p, a)) = g.tut.last {
        let d = ((feet[0] - p[0]).powi(2) + (feet[2] - p[2]).powi(2)).sqrt();
        if d < 2.0 {
            g.tut.walk += d;
        }
        g.tut.turn += (yaw - a).abs().min(0.5);
    }
    g.tut.last = Some((feet, yaw));
    if g.tut.walk > 4.0 {
        tut_mark(g, inv, 0);
    }
    if g.tut.turn > 1.4 {
        tut_mark(g, inv, 1);
    }
    if inv.open && inv.chest.is_none() && inv.page == jobs::Page::Bag {
        tut_mark(g, inv, 4);
    }
}
fn tut_line(t: &Tut) -> Option<(String, String)> {
    let v = t.on?;
    let n = v.count_ones() as usize;
    if t.ok > 0.0 {
        return Some((format!("主線任務 ({n}/6)"), "✓ 做得好!".to_string()));
    }
    let k = (0..6).find(|k| v >> k & 1 == 0)?;
    Some((format!("主線任務 ({}/6)", n + 1), TUT[k].to_string()))
}

/// 成就和任務:把這一格發生的事算進去;每 2 秒看地區、地城寶箱房、穿的裝備,看有沒有新成就
fn prog_tick(g: &mut Game, inv: &mut Inv, feet: [f32; 3], dt: f32) {
    let notes = std::mem::take(&mut inv.notes);
    if inv.creative {
        return;
    }
    for e in notes {
        g.prog.note(e);
        for t in g.quests.note(e, 1) {
            inv.toast(t);
        }
    }
    g.story.prog_t -= dt;
    if g.story.prog_t > 0.0 {
        return;
    }
    g.story.prog_t = 2.0;
    let (x, z) = (feet[0].floor() as i32, feet[2].floor() as i32);
    let reg = g.terrain.0.region_at_world(x, z) as usize;
    if g.prog.reg >> reg & 1 == 0 {
        g.prog.note(prog::Ev::Reg(reg));
    }
    if let Some(k) = dungeon::in_treasure(&g.story.dungeons, feet) {
        let r = g.story.dungeons[k].r;
        if g.prog.dun >> r & 1 == 0 {
            g.prog.note(prog::Ev::Dun(r));
            inv.toast(format!("走到{}地城的寶箱房了!", terrain::REGION_NAMES[r]));
        }
    }
    for s in &g.worn.s {
        if gear::of(s.id).is_some() {
            g.prog.gr = g.prog.gr.max(gear::rarity(s.g) as i32);
        }
    }
    let ctx = prog_ctx(g);
    let day = g.clock.day;
    for k in g.prog.check(&ctx, day) {
        inv.toast(format!("成就達成:{}", prog::ACH[k].n));
        g.fx.puff(&mobs::Puff::new([feet[0], feet[1] + 1.6, feet[2]], 0xffd24a, 18, 0.9, 2.4));
    }
}

fn save_all(g: &mut Game, me: &Me, inv: &Inv) {
    if g.saves.frozen {
        return;
    }
    if g.net.guest() {
        save_pockets(g, inv);
        return;
    }
    let dir = g.saves.dir.clone();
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
        let v = [p[0], p[1], p[2], me.yaw, me.pitch, inv.sel as f32, g.clock.day as f32, g.clock.tod, g.clock.weather as f32, g.health.hp.max(1) as f32];
        if let Err(e) = save::save_player(&dir, v) {
            error!("玩家存檔失敗: {e}");
        }
        if g.rpg.job.is_some()
            && let Err(e) = save::save_rpg(&dir, &g.rpg.to_text())
        {
            error!("職業存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "weather.txt", &weather_to_text(&g.clock)) {
            error!("天氣存檔失敗: {e}");
        }
        if let Err(e) = save::save_farm(&dir, &g.farm.to_text()) {
            error!("農場存檔失敗: {e}");
        }
        if let Err(e) = save::save_pets(&dir, &g.pets.pen().to_text()) {
            error!("寵物存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "eq.txt", &g.worn.to_text()) {
            error!("裝備存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "coins.txt", &g.wallet.coins.to_string()) {
            error!("金幣存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "creative.txt", &creative::to_text(inv.creative, &inv.cinv)) {
            error!("創造模式存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "world.txt", &world_text(g)) {
            error!("世界進度存檔失敗: {e}");
        }
        if let Err(e) = save::save_text(&dir, "quests.txt", &g.quests.to_text()) {
            error!("任務存檔失敗: {e}");
        }
        let top = dir.parent().unwrap_or(&dir);
        if let Err(e) = save::save_text(top, "achievements.txt", &g.prog.to_text()) {
            error!("成就存檔失敗: {e}");
        }
        let tut = g.tut.on.map_or("done".to_string(), |v| v.to_string());
        if let Err(e) = save::save_text(top, "tut.txt", &tut) {
            error!("新手引導存檔失敗: {e}");
        }
        if let Err(e) = save::save_bag(&dir, &inv.bag) {
            error!("背包存檔失敗: {e}");
        }
        let list: Vec<(Slot, [f32; 3])> = g.drops.all(&g.drop_q).map(|d| (d.s, d.p)).collect();
        if let Err(e) = save::save_drops(&dir, &list) {
            error!("地上的東西存檔失敗: {e}");
        }
    }
    if n > 0 {
        info!("存了 {n} 個區塊");
    }
}

/// 在朋友的世界:只存跟著自己的東西(背包、錢、職業、裝備、創造模式、成就),自己的世界不動
fn save_pockets(g: &Game, inv: &Inv) {
    let dir = g.saves.dir.clone();
    let mut bad = Vec::new();
    if g.rpg.job.is_some() && save::save_rpg(&dir, &g.rpg.to_text()).is_err() {
        bad.push("職業");
    }
    if save::save_text(&dir, "eq.txt", &g.worn.to_text()).is_err() {
        bad.push("裝備");
    }
    if save::save_text(&dir, "coins.txt", &g.wallet.coins.to_string()).is_err() {
        bad.push("金幣");
    }
    if save::save_text(&dir, "creative.txt", &creative::to_text(inv.creative, &inv.cinv)).is_err() {
        bad.push("創造模式");
    }
    if save::save_bag(&dir, &inv.bag).is_err() {
        bad.push("背包");
    }
    let top = dir.parent().unwrap_or(&dir);
    if save::save_text(top, "achievements.txt", &g.prog.to_text()).is_err() {
        bad.push("成就");
    }
    if !bad.is_empty() {
        error!("存檔失敗:{}", bad.join("、"));
    }
}

/// 離開朋友的世界(或房主不見了):存好口袋,重開遊戲回到自己的世界
fn net_leave(g: &mut Game, inv: &Inv, why: &str, exit: &mut MessageWriter<AppExit>) {
    info!("連線:離開了({why}),重開回自己的世界");
    save_pockets(g, inv);
    g.saves.frozen = true;
    let again = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).env("VOXEL_NET_MSG", why).env_remove("VOXEL_DROP").env_remove("VOXEL_NET_TEST").spawn());
    if let Err(e) = again {
        error!("回到自己的世界要重開遊戲,但重開失敗,請自己再開一次: {e}");
    }
    exit.write(AppExit::Success);
}

fn autosave(time: Res<Time>, mut timer: ResMut<AutoSave>, mut g: Game, me: Single<&Me>, mut inv: ResMut<Inv>, mut exit: MessageWriter<AppExit>) {
    if g.saves.import_go {
        g.saves.import_go = false;
        import_now(&mut g, &me, &mut inv, &mut exit);
        return;
    }
    if timer.0.tick(time.delta()).just_finished() || g.saves.save_now {
        g.saves.save_now = false;
        save_all(&mut g, &me, &inv);
    }
}

/// 換成拖進來的網頁版世界:先把現在的存好,整個資料夾改名留著,寫進轉好的,再重開遊戲
fn import_now(g: &mut Game, me: &Me, inv: &mut Inv, exit: &mut MessageWriter<AppExit>) {
    let Some(im) = g.saves.import.take() else { return };
    save_all(g, me, inv);
    let dir = g.saves.dir.clone();
    match websave::install(&im, &dir) {
        Ok(old) => {
            // 之後這個行程再寫什麼都寫進留著的舊世界,不碰新的
            g.saves.frozen = true;
            if let Some(b) = &old {
                g.saves.dir = b.clone();
            }
            let name = old.as_ref().and_then(|b| b.file_name()).map(|n| n.to_os_string()).unwrap_or_default();
            let again = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).env("VOXEL_IMPORTED", &name).env_remove("VOXEL_DROP").spawn());
            if let Err(e) = again {
                error!("換好了,但重開遊戲失敗,請自己再開一次: {e}");
            }
            exit.write(AppExit::Success);
        }
        Err(e) => inv.toast(format!("換世界失敗,還在原本的世界:{e}")),
    }
}

/// 把網頁版匯出的存檔拖進視窗:讀得懂就打開設定頁問要不要換
fn drop_file(mut drops: MessageReader<bevy::window::FileDragAndDrop>, mut saves: ResMut<crate::Saves>, mut inv: ResMut<Inv>, mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>, mut demo: Local<bool>, time: Res<Time>) {
    let mut paths: Vec<PathBuf> = drops
        .read()
        .filter_map(|d| match d {
            bevy::window::FileDragAndDrop::DroppedFile { path_buf, .. } => Some(path_buf.clone()),
            _ => None,
        })
        .collect();
    // 測試用:VOXEL_DROP=<檔名> 當作開場 3 秒時拖了這個檔進來
    if !*demo && time.elapsed_secs() > 3.0 {
        *demo = true;
        if let Some(p) = std::env::var_os("VOXEL_DROP") {
            paths.push(PathBuf::from(p));
        }
    }
    let Some(path) = paths.pop() else { return };
    if saves.frozen || saves.import_go {
        return;
    }
    match websave::read_file(&path) {
        Ok(im) => {
            saves.import = Some(Box::new(im));
            ui::set_open(&mut inv, &mut cursor, true);
            inv.page = jobs::Page::Menu;
        }
        Err(e) => inv.toast(e),
    }
}

fn save_on_exit(mut exit: MessageReader<AppExit>, mut g: Game, me: Query<&Me>, inv: Option<Res<Inv>>) {
    if exit.read().next().is_some()
        && let Ok(p) = me.single()
        && let Some(inv) = inv
    {
        save_all(&mut g, p, &inv);
    }
}

/// 測試用:設了環境變數 VOXEL_SHOT=<檔名> 就在第 N 秒截圖(VOXEL_SHOT_AT,預設 8)、再過 3 秒結束。
/// VOXEL_LOOK=水平角,仰角 可以指定看哪裡,VOXEL_TOD 指定時間,VOXEL_WX 指定天氣。平常玩不會跑。
fn set_open_demo(inv: &mut Inv, cursor: &mut CursorOptions) {
    let chest = inv.chest;
    ui::set_open(inv, cursor, true);
    inv.chest = chest;
}

#[allow(clippy::too_many_arguments)]
fn screenshot_and_quit(
    time: Res<Time<Real>>, // 真實時間:Esc 選單暫停時也照樣拍照、結束
    mut commands: Commands,
    mut shot: Local<bool>,
    mut exit: MessageWriter<AppExit>,
    me: Single<(&mut Me, &Transform)>,
    mut g: Game,
    mut inv: ResMut<Inv>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut demo: Local<bool>,
    mut posed: Local<bool>,
    (mut shots, mut last_shot): (Local<u32>, Local<f32>),
    mut crowd: Local<Option<(Vec3, Vec3, Vec3, f32)>>,
    mut vt: ResMut<Time<Virtual>>,
) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    let (mut me, tf) = me.into_inner();
    let t = time.elapsed_secs();
    let at: f32 = std::env::var("VOXEL_SHOT_AT").ok().and_then(|s| s.parse().ok()).unwrap_or(8.0);
    // VOXEL_DEMO=bag,chest,drops,mine:截圖前擺好背包、箱子、地上的東西、挖到一半的裂痕
    let want = std::env::var("VOXEL_DEMO").unwrap_or_default();
    let demo_at: f32 = std::env::var("VOXEL_DEMO_AT").ok().and_then(|s| s.parse().ok()).unwrap_or(at - 3.0);
    // VOXEL_JOB=0..3、VOXEL_LV、VOXEL_FAC=0/1:截圖用的職業(兩招都會、派系點滿能點的)
    if let Some(j) = std::env::var("VOXEL_JOB").ok().and_then(|s| s.parse::<usize>().ok()).filter(|&j| j < 4)
        && g.rpg.job != Some(j)
    {
        let r = &mut g.rpg;
        r.pick_job(j);
        r.lv = std::env::var("VOXEL_LV").ok().and_then(|s| s.parse().ok()).unwrap_or(1).clamp(1, rpg::LV_MAX);
        let second = rpg::JOBS[j].sk[1];
        if !r.learn.contains(&second) {
            r.learn.push(second);
        }
        if let Some(f) = std::env::var("VOXEL_FAC").ok().and_then(|s| s.parse().ok())
            && r.pick_fac(f)
        {
            for _ in 0..30 {
                for i in 0..5 {
                    r.buy(i);
                }
            }
        }
        r.mp = r.max_mp() as f32;
        r.news.clear();
        let mx = r.max_hp();
        g.health.set_max(mx);
        g.health.hp = mx;
        if inv.open && inv.page != jobs::Page::Bag {
            ui::set_open(&mut inv, &mut cursor, false);
        }
    }
    if !want.is_empty() && me.ready && t > demo_at {
        let eye = tf.translation.to_array();
        let look = tf.forward().to_array();
        let hit = physics::target(&g.world, eye, look, false);
        if !*demo {
            *demo = true;
            let kit: [(Id, u16); 14] = [
                (block::WOOD as Id, 12), (block::PLANK as Id, 40), (block::STONE as Id, 64), (items::STICK, 9),
                (items::COAL_ITEM, 7), (items::IRON_INGOT, 5), (111, 1), (121, 1), (130, 1),
                (block::GLASS as Id, 20), (block::LANTERN as Id, 3), (items::BUCKET, 1), (items::DIAMOND_ITEM, 2), (block::SAND as Id, 30),
            ];
            if want.contains("fight") {
                inv.bag.give(if items::exists(124) { 124 } else { 121 }, 1, 0);
            }
            if want.contains("mobs") || want.contains("kit") || want.contains("fight") {
                inv.bag.give(items::BOW, 1, 0);
                inv.bag.give(items::ARROW, 16, 0);
            }
            for (id, n) in kit {
                if items::exists(id) {
                    inv.bag.give(id, n, 0);
                }
            }
            if want.contains("drops") {
                let p = tf.translation + tf.forward() * 3.0;
                for (i, id) in [block::DIRT as Id, block::STONE as Id, items::COAL_ITEM, block::TORCH as Id, items::IRON_INGOT].iter().enumerate() {
                    let a = i as f32 * 1.3;
                    g.drops.spawn(Slot::new(*id, 1 + i as u16), [p.x + a.cos() * 0.8, p.y + 1.0, p.z + a.sin() * 0.8], [0.0, 0.0, 0.0], 0.0);
                }
            }
            if want.contains("chest")
                && let Some(h) = &hit
            {
                let [x, y, z] = h.prev;
                g.world.set(x, y, z, block::CHEST0);
                if let Some(c) = g.world.chest_mut(x, y, z) {
                    c[0] = Slot::new(block::TORCH as Id, 16);
                    c[1] = Slot::new(items::IRON_INGOT, 3);
                    c[5] = Slot::new(block::LANTERN as Id, 2);
                }
                g.world.chest_changed(x, y, z);
                inv.chest = Some([x, y, z]);
            }
            // mobs:清出一塊平地(只在示範用的世界)
            if want.contains("mobs") || want.contains("fight") || want.split(',').any(|x| matches!(x, "pets" | "petfeed" | "eggs" | "poses" | "crowd" | "wings" | "fly" | "wall" | "flank" | "roar" | "boss" | "shots" | "petplay" | "blocks" | "lantern")) {
                let p = me.body.pos.map(|v| v.floor() as i32);
                for x in p[0] - 10..=p[0] + 10 {
                    for z in p[2] - 10..=p[2] + 10 {
                        for y in p[1] - 1..world::CH {
                            g.world.set(x, y, z, if y == p[1] - 1 { block::GRASS } else { block::AIR });
                        }
                    }
                }
            }
            // lantern:前面 5 格擺三支竹燈籠(看模型和光用)
            if want.split(',').any(|x| x == "lantern") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                let a = me.yaw + std::f32::consts::PI;
                let (fx, fz) = (a.sin().round() as i32, a.cos().round() as i32);
                let (rx, rz) = (fz, -fx);
                for col in [-2, 0, 2] {
                    g.world.set(p[0] + fx * 5 + rx * col, p[1], p[2] + fz * 5 + rz * col, block::TORCH);
                }
            }
            // blocks:前面 6 格排一面牆,所有畫過的方塊(看貼圖用)
            if want.split(',').any(|x| x == "blocks") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                let a = me.yaw + std::f32::consts::PI;
                let (fx, fz) = (a.sin().round() as i32, a.cos().round() as i32);
                let (rx, rz) = (fz, -fx);
                let ids: [u8; 41] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 76, 80, 81, 82, 83, 85];
                for (k, &b) in ids.iter().enumerate() {
                    let (col, row) = ((k % 14) as i32 - 7, (k / 14) as i32);
                    let d = 11;
                    let (x, z) = (p[0] + fx * d + rx * col, p[2] + fz * d + rz * col);
                    g.world.set(x, p[1] + row, z, b);
                    for y in p[1]..p[1] + row {
                        if g.world.get(x, y, z) == block::AIR {
                            g.world.set(x, y, z, block::STONE);
                        }
                    }
                }
            }
            // farm:前面一塊田,32 種熟作物排 4 排,最前排是四個階段,旁邊有水、灑水器、床、雜草
            if want.split(',').any(|x| x == "farm") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                let f = tf.forward();
                let (fx, fz) = if f.x.abs() > f.z.abs() { (f.x.signum() as i32, 0) } else { (0, f.z.signum() as i32) };
                let (sx, sz) = (-fz, fx); // 往右
                let gy = p[1] - 1;
                for d in 1..=18 {
                    for w in -7..=7 {
                        let (x, z) = (p[0] + fx * d + sx * w, p[2] + fz * d + sz * w);
                        for y in gy..world::CH {
                            g.world.set(x, y, z, if y == gy { block::GRASS } else { block::AIR });
                        }
                    }
                }
                let at = |d: i32, w: i32| (p[0] + fx * d + sx * w, p[2] + fz * d + sz * w);
                // 第一排:小麥、番茄、南瓜、向日葵的四個階段
                for (k, c) in [0usize, 3, 28, 21].into_iter().enumerate() {
                    for st in 0..4u8 {
                        let (x, z) = at(6, k as i32 * 4 - 7 + st as i32);
                        g.world.set(x, gy, z, block::FARM_W);
                        g.world.set(x, gy + 1, z, block::crop_id(c, st));
                    }
                }
                // 後面四排:32 種都熟了
                for c in 0..32 {
                    let (x, z) = at(8 + (c / 8) as i32 * 2, (c % 8) as i32 * 2 - 7);
                    g.world.set(x, gy, z, if c % 3 == 0 { block::FARM_FW } else { block::FARM_W });
                    g.world.set(x, gy + 1, z, block::crop_id(c, 3));
                }
                let (x, z) = at(5, 6);
                g.world.set(x, gy, z, block::WATER);
                let (x, z) = at(5, 4);
                g.world.set(x, gy + 1, z, block::SPRINK);
                let (x, z) = at(5, -6);
                g.world.set(x, gy + 1, z, block::BED);
                for w in [-3, -1, 1] {
                    let (x, z) = at(5, w);
                    g.world.set(x, gy + 1, z, block::TALL);
                }
                let (x, z) = at(5, 2);
                g.world.set(x, gy, z, block::FARM);
            }
            // fight:前面放三隻會追人的(不固定位置,真的會走過來打你)
            if want.contains("fight") {
                let k = mobs::KINDS.iter().position(|k| k.shoot == 0).unwrap_or(0);
                let f = tf.forward();
                let p = me.body.pos;
                g.mobs.clear();
                for (d, side) in [(5.0, 0.0), (8.0, -2.5), (8.0, 2.5)] {
                    let (x, z) = (p[0] + f.x * d - f.z * side, p[2] + f.z * d + f.x * side);
                    g.herd().add(k, [x, p[1] + 0.5, z]);
                }
            }
            // 拍怪物、寵物的動作時把村民拿掉(村長會擋在鏡頭前)
            if want.split(',').any(|x| matches!(x, "wall" | "flank" | "roar" | "petplay")) {
                g.story.wipe_npcs = true;
            }
            // wall:前面 4 格一道 3 格高、9 格寬的牆,牆後三隻會追人的(看牠們繞過來)
            // flank:三隻擠在前面同一邊(看牠們散開包抄);兩種都把你往後退 5 格、抬到 6 格高(怪物 16 格內才會追)往下看
            if want.split(',').any(|x| x == "wall" || x == "flank") {
                let f = tf.forward();
                let (fx, fz) = if f.x.abs() > f.z.abs() { (f.x.signum() as i32, 0) } else { (0, f.z.signum() as i32) };
                let p = me.body.pos.map(|v| v.floor() as i32);
                let wall = want.split(',').any(|x| x == "wall");
                if wall {
                    for w in -4..=4 {
                        for y in 0..3 {
                            g.world.set(p[0] + fx * 4 - fz * w, p[1] + y, p[2] + fz * 4 + fx * w, block::STONE);
                        }
                    }
                }
                g.mobs.clear();
                let ks: Vec<usize> = (0..mobs::KINDS.len()).filter(|&k| mobs::KINDS[k].shoot == 0 && mobs::KINDS[k].boss.is_none()).take(3).collect();
                for (j, k) in ks.into_iter().enumerate() {
                    let side = (j as f32 - 1.0) * 0.9;
                    let (x, z) = (p[0] as f32 + 0.5 + fx as f32 * 7.5 - fz as f32 * side, p[2] as f32 + 0.5 + fz as f32 * 7.5 + fx as f32 * side);
                    g.herd().add(k, [x, p[1] as f32 + 0.2, z]);
                }
                // 包抄:改成在正上方 12 格往下看,三隻從哪個方向過來看得清楚
                let back = if wall { 5.0 } else { 0.0 };
                me.body.pos[0] -= fx as f32 * back;
                me.body.pos[2] -= fz as f32 * back;
                me.body.pos[1] += if wall { 6.0 } else { 12.0 };
                me.body.flying = true;
                me.body.g = 0.0;
            }
            // petplay:四隻收服的寵物在身邊(第一、二隻追著玩,第三隻跑過來蹭你,第四隻坐下),你在 6 格高往下看
            if want.split(',').any(|x| x == "petplay") {
                let p = me.body.pos;
                let f = tf.forward();
                let mut pen = g.pets.pen();
                pen.clear();
                for (j, s) in [0usize, 1, 2, 4].into_iter().enumerate() {
                    let a = j as f32 * 1.4 - 2.1;
                    let i = pen.add(s, [p[0] + f.x * 4.0 + a, p[1] + 0.3, p[2] + f.z * 4.0], false);
                    pen.list[i].aff = 80;
                }
                drop(pen);
                // 抬到 6 格高往下看,繞著你跑的也拍得到
                me.body.pos[1] += 6.0;
                me.body.flying = true;
                me.body.g = 0.0;
            }
            if want.contains("bag") || want.contains("chest") {
                inv.info = Some(6);
                set_open_demo(&mut inv, &mut cursor);
            }
            // job:職業頁;fac:選派系;pickjob:換職業
            // cook:料理頁(背包裡放一些作物);tree:品種圖(多發現幾種、選一個)
            if want.split(',').any(|x| x == "cook") {
                for (c, n) in [(0, 9), (1, 4), (2, 5), (3, 3), (4, 2), (6, 4)] {
                    inv.bag.give(farm::CROP_ITEM0 + c, n, 0);
                }
            }
            if want.split(',').any(|x| x == "bed") {
                inv.bag.s[0] = Slot::new(block::BED as Id, 1);
            }
            // pets:13 種排在前面(每幀擺回原位);petfeed:野生的狗、手上拿牠最愛的;eggs:三種蛋放在腳邊
            if want.split(',').any(|x| x == "pets") {
                let p = me.body.pos;
                let mut pen = g.pets.pen();
                pen.clear();
                // VOXEL_PET_ONLY=11,12:只放這幾種,近一點(看模型用)
                let only: Option<Vec<usize>> = std::env::var("VOXEL_PET_ONLY").ok().map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect());
                for s in (0..pets::PETS.len()).filter(|s| only.as_ref().is_none_or(|o| o.contains(s))) {
                    let i = pen.add(s, p, false);
                    if s % 4 == 3 {
                        pen.list[i].grown = 0.6;
                    }
                    pen.list[i].aff = (s as i32 * 9) % 100;
                }
            }
            if want.split(',').any(|x| x == "petpage") {
                g.pets.seen |= 0x0fff;
                g.wallet.coins = 23;
            }
            if want.split(',').any(|x| x == "petfeed") {
                let f = tf.forward();
                let p = me.body.pos;
                let mut pen = g.pets.pen();
                let i = pen.add(0, [p[0] + f.x * 3.0, p[1] + 0.5, p[2] + f.z * 3.0], true);
                pen.list[i].a = me.yaw;
                pen.list[i].still();
                drop(pen);
                inv.bag.s[0] = Slot::new(pets::PETS[0].food, 5);
                inv.bag.s[1] = Slot::new(pets::PETS[2].food, 5);
                inv.sel = 0;
            }
            if want.split(',').any(|x| x == "eggs") {
                let f = tf.forward();
                let p = me.body.pos.map(|v| v.floor() as i32);
                let (fx, fz) = (f.x.round() as i32, f.z.round() as i32);
                for (k, e) in [block::EGG, block::EGG + 1, block::EGG3].into_iter().enumerate() {
                    let k = k as i32 - 1;
                    let (x, z) = (p[0] + fx * 3 - fz * k, p[2] + fz * 3 + fx * k);
                    g.world.set(x, p[1], z, e);
                    g.world.set_farm_v(x, p[1], z, 0.3 + 0.3 * (k + 1) as f32);
                }
                inv.bag.s[0] = Slot::new(block::TORCH as Id, 4);
            }
            // gear:穿兩件、背包放三件不同稀有度;shop:市集(有錢、背包有作物和裝備)
            if want.split(',').any(|x| x == "gear" || x == "shop") {
                let r = gear::G24;
                let mk = |set, part, rar: u32, seed: u32| Slot { id: gear::id(set, part), n: 1, g: rar * r + seed };
                g.worn.s[0] = mk(1, 0, 2, 77);
                g.worn.s[3] = mk(5, 3, 3, 1234);
                g.worn.s[4] = mk(2, 4, 1, 9);
                g.worn.changed();
                g.worn.apply(&mut g.rpg);
                // tools:背包後面 12 格放四種職業道具的第 1、3、6 級(看圖示)
                if want.split(',').any(|x| x == "tools") {
                    for (i, (j, t)) in (0..4).flat_map(|j| [0, 2, 5].map(|t| (j, t))).enumerate() {
                        inv.bag.s[12 + i] = Slot::new(tools::id(j, t), 1);
                    }
                }
                inv.bag.s[7] = mk(0, 1, 0, 5);
                inv.bag.s[8] = mk(6, 2, 4, 4242);
                inv.bag.s[9] = mk(3, 4, 2, 31);
                for (c, n) in [(0, 9), (1, 4), (5, 3)] {
                    inv.bag.give(farm::CROP_ITEM0 + c, n, 0);
                }
                inv.info = Some(8);
                g.wallet.coins = 640;
                set_open_demo(&mut inv, &mut cursor);
                if want.split(',').any(|x| x == "shop") {
                    inv.page = jobs::Page::Shop;
                }
            }
            // talk:接了村長第一章、打了 2 隻;ach:一些進度和成就;menu:設定頁
            if want.split(',').any(|x| x == "talk") {
                g.quests.gift = true;
                g.quests.list.push(village::Quest { id: "m0".into(), step: 0, n: 2 });
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Talk(0);
            }
            // gift:第一次跟村長說話(身世和見面禮);craft:合成分頁
            if want.split(',').any(|x| x == "gift") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Talk(0);
            }
            if want.split(',').any(|x| x == "craft") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Craft;
            }
            // gear:穿上第 VOXEL_WING 級翅膀(預設 4)和第 VOXEL_SET 套整套(預設 5 熔岩)
            if want.split(',').any(|x| x == "gear" || x == "fly") {
                let t: Id = std::env::var("VOXEL_WING").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
                let set: usize = std::env::var("VOXEL_SET").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
                g.worn.s[gear::BACK] = Slot::new(wings::WING0 + t, 1);
                if set < gear::SETS.len() {
                    for k in 0..4 {
                        g.worn.s[k] = Slot::new(gear::id(set, k), 1);
                    }
                    g.worn.s[4] = Slot::new(gear::id(set, 4), 1);
                    g.worn.s[5] = Slot::new(gear::id(set, 4), 1);
                }
                // 職業道具:現在職業的第 VOXEL_TOOL 級(預設 4 熔岩)
                if let Some(j) = g.rpg.job {
                    let t: usize = std::env::var("VOXEL_TOOL").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
                    g.worn.s[gear::TOOL] = Slot::new(tools::id(j, t.min(tools::TIERS.len() - 1)), 1);
                }
                g.worn.changed();
                g.worn.apply(&mut g.rpg);
                // tools:背包後面 12 格放四種職業道具的第 1、3、6 級(看圖示)
                if want.split(',').any(|x| x == "tools") {
                    for (i, (j, t)) in (0..4).flat_map(|j| [0, 2, 5].map(|t| (j, t))).enumerate() {
                        inv.bag.s[12 + i] = Slot::new(tools::id(j, t), 1);
                    }
                }
            }
            // VOXEL_MENU=i:點開背包第 i 格的選單;VOXEL_EQ=k:點開身上第 k 格(拍彈出來的選單)
            if let Some(i) = std::env::var("VOXEL_MENU").ok().and_then(|s| s.parse::<usize>().ok()) {
                inv.menu = Some(i);
                inv.info = Some(i);
                inv.dirty = true;
            }
            if let Some(k) = std::env::var("VOXEL_EQ").ok().and_then(|s| s.parse::<usize>().ok()) {
                inv.eq_sel = Some(k);
                inv.dirty = true;
            }
            // snowy:腳下附近鋪成雪地(拍很亮的地方面板變灰)
            if want.split(',').any(|x| x == "snowy") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                for dz in -14..=14 {
                    for dx in -14..=14 {
                        let (x, z) = (p[0] + dx, p[2] + dz);
                        let mut y = world::CH - 1;
                        while y > 0 && !block::solid(g.world.get(x, y, z)) {
                            y -= 1;
                        }
                        g.world.set(x, y, z, block::SNOWB);
                    }
                }
            }
            // fly:用翅膀飛起來(第三人稱)
            if want.split(',').any(|x| x == "fly") {
                me.body.flying = true;
                me.body.g = 0.0;
                me.body.pos[1] += 3.0;
            }
            if want.split(',').any(|x| x == "talk1") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Talk(1);
            }
            if want.split(',').any(|x| x == "ach") {
                for e in [prog::Ev::Kill(4), prog::Ev::Kill(5), prog::Ev::Harv, prog::Ev::Reg(0), prog::Ev::Reg(1), prog::Ev::Sold(320), prog::Ev::Boss(0)] {
                    g.prog.note(e);
                }
                let c = prog_ctx(&g);
                let day = g.clock.day;
                g.prog.check(&c, day);
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Prog;
            }
            if want.split(',').any(|x| x == "menu") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Menu;
            }
            if want.split(',').any(|x| x == "net" || x == "room") {
                if want.split(',').any(|x| x == "room") {
                    let mut n = std::mem::take(&mut *g.net);
                    n.open_room(&mut g);
                    n.invite();
                    *g.net = n;
                }
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Net;
            }
            if want.split(',').any(|x| x == "big") {
                inv.notes.clear();
            }
            if want.split(',').any(|x| x == "tree") {
                g.farm.discovered |= (1 << 8) | (1 << 9) | (1 << 12) | (1 << 16) | (1 << 21);
                inv.tree_sel = Some(9);
            }
            for (w, page) in [
                ("job", jobs::Page::Job),
                ("fac", jobs::Page::PickFac),
                ("pickjob", jobs::Page::PickJob),
                ("cook", jobs::Page::Cook),
                ("tree", jobs::Page::Tree),
                ("petpage", jobs::Page::Pets),
            ] {
                if want.split(',').any(|x| x == w) {
                    jobs::open_page(&mut inv, &mut cursor, page);
                }
            }
            // VOXEL_CAST=0 或 1:這時候放一招(Z 或 V)
            if let Some(i) = std::env::var("VOXEL_CAST").ok().and_then(|s| s.parse::<usize>().ok()) {
                let look = tf.forward().to_array();
                jobs::cast_now(&mut g, &mut inv, &mut me, look, i.min(1));
            }
        }
        if want.contains("mine")
            && let Some(h) = &hit
        {
            g.mining.at = Some((h.block, 0.55));
        }
        // mobs:九種怪物排成半圈站在前面(每幀擺回原位、不會曬傷),幾隻掉了血、一隻剛被打
        if want.contains("mobs") {
            // VOXEL_MOBS_SHIFT:整排往旁邊轉幾格,看畫面外的那幾隻
            let shift: f32 = std::env::var("VOXEL_MOBS_SHIFT").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let base = me.yaw + std::f32::consts::PI + shift * 0.26;
            let p = me.body.pos;
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
            while herd.list.len() < mobs::NORMAL {
                let k = herd.list.len();
                herd.add(k, p);
            }
            for (k, m) in herd.list.iter_mut().enumerate() {
                let a = base + (k as f32 - 4.0) * 0.26;
                let d = 7.0;
                let (x, z) = (p[0] + a.sin() * d, p[2] + a.cos() * d);
                let (cx, cz) = (x.floor() as i32, z.floor() as i32);
                let mut y = world::CH - 1;
                while y > 0 && (!block::solid(world.get(cx, y, cz)) || block::leafy(world.get(cx, y, cz)) || block::trunk(world.get(cx, y, cz))) {
                    y -= 1;
                }
                (m.x, m.y, m.z, m.vy, m.bn) = (x, y as f32 + 1.0, z, 0.0, 0.0);
                m.hp = if k % 3 == 1 { m.kind().hp / 2 } else { m.kind().hp };
                m.ht = if k == 4 { 0.2 } else { 0.0 };
                m.moving = k % 2 == 0;
                m.ws += 0.05;
            }
        }
        // shots:輪入道的火輪(下排,往旁邊滾)和土蜘蛛的蛛絲(上排)擺在前面,每幀放回原位
        if want.split(',').any(|x| x == "shots") {
            let base = me.yaw + std::f32::consts::PI;
            let p = me.body.pos;
            let Game { mobs, mob_q, arrow_q, ally_q, .. } = &mut g;
            let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
            while herd.arrows.len() < 6 {
                let mut a = mobs::Arrow::new(p, [0.0; 3], 999.0, 0);
                a.mob = true;
                a.k = if herd.arrows.len() < 3 { 4 } else { 3 };
                herd.arrows.push(mobs::Held::New(a));
            }
            for (i, a) in herd.arrows.iter_mut().enumerate() {
                let o = (i % 3) as f32 - 1.0;
                let (d, ang) = (4.5, base + o * 0.35);
                (a.x, a.z) = (p[0] + ang.sin() * d, p[2] + ang.cos() * d);
                a.y = if a.k == 4 { p[1] + 0.45 } else { p[1] + 1.8 };
                // 火輪往旁邊滾(看得到整個環),蛛絲朝你飛
                (a.vx, a.vy, a.vz) = if a.k == 4 { (ang.cos() * 0.01, 0.0, -ang.sin() * 0.01) } else { (-ang.sin() * 0.01, 0.0, -ang.cos() * 0.01) };
                a.life = 999.0;
            }
        }
        // poses:四隻同一種怪物(VOXEL_POSE_K,預設 0)排一排:走路、出手、剛被打、截圖前 0.45 秒打倒(倒下中)
        if want.split(',').any(|x| x == "poses") {
            let k = std::env::var("VOXEL_POSE_K").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(mobs::KINDS.len() - 1);
            let base = me.yaw + std::f32::consts::PI;
            let p = me.body.pos;
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
            // VOXEL_POSE_KS=6,5,4,3:改成這幾種排一排站著(拍跟參考圖的對照)
            let ks: Option<Vec<usize>> = std::env::var("VOXEL_POSE_KS")
                .ok()
                .map(|v| v.split(',').filter_map(|x| x.trim().parse::<usize>().ok()).map(|x| x.min(mobs::KINDS.len() - 1)).collect());
            let n = ks.as_ref().map_or(4, |v| v.len());
            while !*posed && herd.list.len() < n {
                herd.add(ks.as_ref().map_or(k, |v| v[herd.list.len()]), p);
            }
            let sxm = ks.as_ref().map_or(mobs::KINDS[k].sx, |v| v.iter().map(|&i| mobs::KINDS[i].sx).fold(0.0, f32::max));
            let d: f32 = std::env::var("VOXEL_POSE_D").ok().and_then(|v| v.parse().ok()).unwrap_or(4.5);
            for (j, m) in herd.list.iter_mut().enumerate() {
                let a = base + (j as f32 - (n as f32 - 1.0) / 2.0) * 1.6 * sxm.max(1.0) * 1.2 / d;
                let (x, z) = (p[0] + a.sin() * d, p[2] + a.cos() * d);
                let (cx, cz) = (x.floor() as i32, z.floor() as i32);
                let mut y = world::CH - 1;
                while y > 0 && !block::solid(world.get(cx, y, cz)) {
                    y -= 1;
                }
                (m.x, m.y, m.z, m.vy, m.bn, m.kx, m.kz) = (x, y as f32 + 1.0, z, 0.0, 0.0, 0.0, 0.0);
                m.ck = 99.0;
                m.sc = 99.0;
                m.moving = j == 0 && ks.is_none();
                m.ws += 0.05;
                if ks.is_some() {
                    (m.at, m.ht) = (0.0, 0.0);
                    continue;
                }
                // VOXEL_POSE_LOOP:出手、被打每秒重來一次(做動圖);平常停在中間
                let lp = std::env::var_os("VOXEL_POSE_LOOP").is_some();
                m.at = match (j, lp) {
                    (1, false) => 0.175,
                    (1, true) => (0.35 - t % 1.0).max(0.0),
                    _ => 0.0,
                };
                m.ht = match (j, lp) {
                    (2, false) => 0.2,
                    (2, true) => (0.25 - t % 1.0).max(0.0),
                    _ => 0.0,
                };
            }
            let kill_at: f32 = std::env::var("VOXEL_POSE_KILL").ok().and_then(|v| v.parse().ok()).unwrap_or(at - 0.45);
            if !*posed && ks.is_none() && t > kill_at && herd.list.len() >= 4 {
                herd.list[3].hp = 0;
                herd.kill(3);
                *posed = true;
            }
        }
        // crowd:八個一起玩的人排一排(衣服八種顏色),各做一種動作:走路、站著、拿東西、拿東西走、抬頭低頭轉身、飛、被打、轉一圈
        // wings:六個一起玩的人飛在前面,背對你,翅膀從雛翼排到寒冰之翼(穿那一區的盔甲,雛翼穿鐵)
        if want.split(',').any(|x| x == "wings") {
            let (c, _fwd, right, yaw) = *crowd.get_or_insert_with(|| {
                let f = Vec3::new(-me.yaw.sin(), 0.0, -me.yaw.cos());
                let r = Vec3::new(me.yaw.cos(), 0.0, -me.yaw.sin());
                let p = Vec3::from_array(me.body.pos);
                let mut at = p + f * 10.0;
                let (x, z) = (at.x.floor() as i32, at.z.floor() as i32);
                let mut y = world::CH as i32 - 1;
                while y > 0 && g.world.get(x, y, z) == block::AIR {
                    y -= 1;
                }
                at.y = y as f32 + 4.0;
                (at, f, r, me.yaw)
            });
            if g.player_q.is_empty() {
                for k in 0..6u32 {
                    let at = c + right * (k as f32 - 2.5) * 1.9;
                    commands.spawn((Transform::from_translation(at), Visibility::Hidden, mp::Other::new(100 + k, wings::TIERS[k as usize].n, k as usize, at.to_array())));
                }
            }
            let turn: f32 = std::env::var("VOXEL_TURN").ok().and_then(|s| s.parse().ok()).unwrap_or(0.5);
            for (_, mut o) in g.player_q.iter_mut() {
                let k = o.id.wrapping_sub(100) as usize;
                let home = c + right * (k as f32 - 2.5) * 1.9 + Vec3::Y * (t * 1.5 + k as f32).sin() * 0.15;
                let side = if k < 3 { -turn } else { turn };
                o.steer(home.to_array(), yaw + std::f32::consts::PI + side, 0.0);
                o.fly = true;
                let a = [0u16, 2, 3, 4, 5, 6][k.min(5)] + 1;
                o.lk = (k as u16 + 1) | (a << 4) | (a << 8) | (a << 12);
            }
        }
        if want.split(',').any(|x| x == "crowd") {
            let (c, fwd, right, yaw) = *crowd.get_or_insert_with(|| {
                let f = Vec3::new(-me.yaw.sin(), 0.0, -me.yaw.cos());
                let r = Vec3::new(me.yaw.cos(), 0.0, -me.yaw.sin());
                let p = Vec3::from_array(me.body.pos);
                (Vec3::new(p.x, p.y.floor(), p.z) + f * 8.5, f, r, me.yaw)
            });
            if g.player_q.is_empty() {
                for k in 0..8u32 {
                    let at = c + right * (k as f32 - 3.5) * 1.3;
                    commands.spawn((Transform::from_translation(at), Visibility::Hidden, mp::Other::new(100 + k, &format!("玩家{}", k + 1), k as usize, at.to_array())));
                }
            }
            use std::f32::consts::PI;
            for (_, mut o) in g.player_q.iter_mut() {
                let k = o.id.wrapping_sub(100) as usize;
                let home = c + right * (k as f32 - 3.5) * 1.3;
                let walk = matches!(k, 0 | 3);
                let w = (t * 2.2 + k as f32).sin();
                let to = if walk { home + fwd * w * 1.2 } else if k == 5 { home + Vec3::Y * 1.2 } else { home };
                let toward = if walk && (t * 2.2 + k as f32).cos() > 0.0 { yaw + PI } else { yaw };
                let (a, b) = match k {
                    4 => (yaw + (t * 0.7).sin() * 0.7, (t * 1.3).sin() * 0.9),
                    7 => (yaw + t * 0.9, 0.0),
                    _ => (toward, -0.15),
                };
                o.steer(to.to_array(), a, b);
                o.held = if matches!(k, 2 | 3) { block::PLANK as Id } else { 0 };
                o.fly = k == 5;
                if k == 6 {
                    o.ht = (0.25 - t % 1.5).max(0.0);
                }
            }
        }
        // boss:第一個地區的 Boss 站在前面,掉了一半血
        if want.split(',').any(|x| x == "boss" || x == "roar") && g.herd().boss_near(me.body.pos, 48.0).is_none() {
            let p = me.body.pos;
            let a = me.yaw + std::f32::consts::PI;
            // VOXEL_BOSS_I=0..4:換成第幾個地區的 Boss(拍對照圖用)
            let k = mobs::Mobs::boss_kind(std::env::var("VOXEL_BOSS_I").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            let mut mobs = mobs::herd(mobs, mob_q, arrow_q, ally_q);
            let d = 8.0;
            let (x, z) = (p[0] + a.sin() * d, p[2] + a.cos() * d);
            let (cx, cz) = (x.floor() as i32, z.floor() as i32);
            let mut y = world::CH - 1;
            while y > 0 && (!block::solid(world.get(cx, y, cz)) || block::leafy(world.get(cx, y, cz)) || block::trunk(world.get(cx, y, cz))) {
                y -= 1;
            }
            mobs.add(k, [x, y as f32 + 1.0, z]);
            if let Some(m) = mobs.list.last_mut() {
                m.hp = m.mx / 2;
                if !want.split(',').any(|x| x == "roar") {
                    m.ck = 99.0;
                }
            }
        }
        // roar:Boss 站在前面,剛好一半血;連拍一開始再打一下,看牠吼、換招
        if want.split(',').any(|x| x == "roar") && t > at + 0.3 && !*posed {
            if let Some(m) = g.herd().list.iter_mut().find(|m| m.kind().boss.is_some()) {
                m.hp = m.mx / 2 - 1;
                *posed = true;
            }
        }
        if want.split(',').any(|x| x == "petplay") && t > at - 0.5 && !*posed {
            let mut pen = g.pets.pen();
            if pen.list.len() >= 3 {
                pen.list[0].act(2, 0.0);
                pen.list[1].act(2, std::f32::consts::PI);
                pen.list[2].act(1, 0.0);
                *posed = true;
            }
        }
        if want.split(',').any(|x| x == "pets") && t <= at {
            let base = me.yaw + std::f32::consts::PI;
            let p = me.body.pos;
            let Game { pets, world, .. } = &mut g;
            let mut pen = pets.pen();
            let few = std::env::var("VOXEL_PET_ONLY").is_ok();
            let list_n = pen.list.len();
            for (k, q) in pen.list.iter_mut().enumerate() {
                let (row, col, n) = if few { (0, k, list_n) } else if k < 7 { (0, k, 7) } else { (1, k - 7, 6) };
                let a = base + (col as f32 - (n - 1) as f32 / 2.0) * if few { 0.45 } else if row == 0 { 0.3 } else { 0.26 };
                let d = if few { 3.6 } else if row == 0 { 4.5 } else { 7.5 };
                let (x, z) = (p[0] + a.sin() * d, p[2] + a.cos() * d);
                let y = (p[1].floor() as i32..world::CH).find(|&y| !block::solid(world.get(x.floor() as i32, y, z.floor() as i32))).unwrap_or(0);
                (q.x, q.y, q.z) = (x, y as f32 + pets::PETS[q.s].fly * 0.6, z);
                (q.hx, q.hy, q.hz) = (q.x, q.y, q.z);
                q.mode = 1;
                q.vy = 0.0;
                q.still();
                q.a = (p[0] - x).atan2(p[2] - z) + 0.5;
                // VOXEL_PET_REST=1 坐著、2 趴著睡(拍姿勢對照)
                if let Some(r) = std::env::var("VOXEL_PET_REST").ok().and_then(|v| v.parse().ok()) {
                    q.rest = r;
                }
            }
        }
        if want.split(',').any(|x| x == "petfeed") && t <= at {
            let a = me.yaw + std::f32::consts::PI;
            let p = me.body.pos;
            if let Some(q) = g.pets.pen().list.iter_mut().find(|q| q.wild) {
                (q.x, q.y, q.z) = (p[0] + a.sin() * 3.4, p[1].floor(), p[2] + a.cos() * 3.4);
                q.a = a + std::f32::consts::FRAC_PI_2;
                q.vy = 0.0;
                q.still();
            }
        }
        // hurt:血剩 6 點、剛被打;dead:被擊倒的畫面
        if want.contains("hurt") {
            g.health.hp = 6;
            g.health.hurt_t = 0.2;
        }
        if want.contains("dead") {
            g.health.hp = 0;
            g.health.dead = true;
        }
    }
    // VOXEL_SLOW=0.25:連拍前把遊戲時間放慢(截圖慢的電腦上連拍,動圖才不會跳格)
    if t > demo_at + 0.5
        && let Some(k) = std::env::var("VOXEL_SLOW").ok().and_then(|s| s.parse::<f32>().ok())
        && vt.relative_speed() != k
    {
        vt.set_relative_speed(k);
    }
    // 視角和時間只在擺場景前固定,之後交給玩家(實際按鍵測試要能轉頭、快轉)
    let pin = t <= demo_at + 0.5;
    if pin && let Ok(s) = std::env::var("VOXEL_LOOK") {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 2 {
            me.yaw = v[0];
            me.pitch = v[1];
        }
    }
    // VOXEL_POS=x,y,z:飛在那裡(看村子之類)
    if pin && t > 1.0 && let Ok(s) = std::env::var("VOXEL_POS") {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 3 {
            me.body.pos = [v[0], v[1], v[2]];
            me.body.flying = true;
            me.body.g = 0.0;
        }
    }
    // VOXEL_NPC=i:站在第 i 個村民前面看著他(VOXEL_NPC_AT=秒:那時才走過去,拍村民揮手)
    let npc_at: f32 = std::env::var("VOXEL_NPC_AT").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    if pin && t > npc_at && let Some(i) = std::env::var("VOXEL_NPC").ok().and_then(|s| s.parse::<usize>().ok())
        && let Some(sp) = people::spots(&g.story, &g.npc_q).get(i).copied()
    {
        me.body.pos = [sp.x + sp.a.sin() * 3.5, sp.y, sp.z + sp.a.cos() * 3.5];
        // VOXEL_NPC_CLEAR:把村民和鏡頭中間的樹葉、樹幹清掉(只在截圖的世界)
        if std::env::var_os("VOXEL_NPC_CLEAR").is_some() {
            for k in 0..=10 {
                let d = 0.6 + k as f32 * 0.35;
                let (cx, cz) = (sp.x + sp.a.sin() * d, sp.z + sp.a.cos() * d);
                for x in cx.floor() as i32 - 1..=cx.floor() as i32 + 1 {
                    for z in cz.floor() as i32 - 1..=cz.floor() as i32 + 1 {
                        for y in sp.y.floor() as i32..sp.y.floor() as i32 + 6 {
                            if g.world.get(x, y, z) != block::AIR {
                                g.world.set(x, y, z, block::AIR);
                            }
                        }
                    }
                }
            }
        }
        me.yaw = sp.a;
        me.pitch = -0.1;
        me.body.flying = true;
        me.body.g = 0.0;
    }
    if let Some(tod) = std::env::var("VOXEL_TOD").ok().and_then(|s| s.parse::<f32>().ok())
        && pin
    {
        g.clock.tod = tod;
    }
    // VOXEL_WX=0..5:指定天氣(晴、雨、雪、雷雨、霧、火山灰),五個地區都一樣,直接換好不用等過渡
    if let Some(wx) = std::env::var("VOXEL_WX").ok().and_then(|s| s.parse::<u8>().ok())
        && pin
    {
        let wx = wx.min(weather::KINDS as u8 - 1);
        g.clock.weather = wx;
        g.clock.wx = [wx; 5];
        g.clock.wx_left = [6.0; 5];
        g.clock.look = weather::Look::of(wx);
    }
    // VOXEL_SHOT_N=n:從第 at 秒起連拍 n 張(檔名後面加 _00、_01…,做動圖用)
    let n_shots: u32 = std::env::var("VOXEL_SHOT_N").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    if t > at && !*shot {
        let path = std::env::var("VOXEL_SHOT").unwrap();
        if n_shots == 0 {
            *shot = true;
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        } else {
            let stem = path.strip_suffix(".png").unwrap_or(&path).to_string();
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("{stem}_{:02}.png", *shots)));
            *shots += 1;
            *shot = *shots >= n_shots;
            *last_shot = t;
        }
    }
    if t > at.max(*last_shot) + 3.0 {
        exit.write(AppExit::Success);
    }
}

/// 眼睛到方塊中心的距離(動物在方塊後面就點不到)
fn dist3(e: [f32; 3], b: [i32; 3]) -> f32 {
    let d = [b[0] as f32 + 0.5 - e[0], b[1] as f32 + 0.5 - e[1], b[2] as f32 + 0.5 - e[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() - 0.5
}
