//! VOXEL 電腦版。遊戲規則(方塊、地形、世界、光、網格、物理、存檔)在其他檔案,不碰畫面;
//! 遊戲狀態是一份份 Bevy 資源(下面「遊戲狀態」),這裡接上畫面、輸入、日夜和介面。

// 正式版(--release、MSIX)不另外開主控台視窗;開發時留著,看得到印出來的東西
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// 一個資料夾一類,裡面有哪些檔看各自的 mod.rs
mod art;
mod audio;
mod dev;
mod gui;
mod item;
mod mob;
mod net;
mod place;
mod play;
mod sky;
mod storage;
mod voxel;

// 短名字:到處都寫 crate::mobs、crate::world,不用管檔案在哪個資料夾。加新檔時這裡也要加
use art::{cropart, icons, skills, textures};
use audio::{sfx, sound, tune};
use dev::demo;
use gui::{atlas, bind, bossbar, craftui, farmui, hud, minimap, netui, pad, petui, talkui, theme, title, typein, ui, view};
use item::{drops, dropview, gear, items, market, tools, wings};
use mob::{band, entrance, faceless, finale, folk, folkview, gesture, mobs, mobview, moves, people, pets, shadow};
use net::{mp, rtc};
use place::{arena, build, cloud, decor, dungeon, lodge, marks, mirror, nameless, rebuild, ruin, shrine, sites, square, style, treasure};
use play::{act, creative, egg, farm, fish, fx, jobs, prog, rpg, tutorial, village, walk};
use sky::{daynight, festival, parade, weather, wind};
use storage::{crash, save, savegame, websave};
use voxel::{block, chunks, edit, light, mesh, path, physics, terrain, ward, world};

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use bevy::shader::ShaderRef;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use bevy::text::FontSize;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use items::{Id, Slot};
use title::{Stage, playing};
use ui::{Icons, Inv, UiFont};
use world::{CW, ChunkPos, World};

use demo::screenshot_and_quit;
use chunks::{load_chunk_now, stream_chunks, simulate, start_meshing, finish_meshing};
use daynight::{new_day, clock, sun_now};
use walk::movement;
use act::{interact, give_all, sleep, give_loot, tick_drops, farming, dist3};
use hud::{hud, combat_ui};
use savegame::{save_dir, use_data_dir, weather_from_text, world_from_text, world_seed, make_world, save_all, net_leave, autosave, drop_file, swap_world};
use tutorial::{prog_ctx, tut_mark, tut_tick, tut_line, prog_tick};

/// 預設的視距(區塊半徑),玩家可以在設定調(view::View)。8 = 周圍約 200 個區塊、半徑 128 格(再多載入一圈)。
/// 網頁版整個世界是 256 × 256。
pub(crate) const VIEW: i32 = 8;
/// 同時在背景讀(或生成)幾個區塊
const LOAD_TASKS: usize = 16;
/// 同時在背景畫幾個區塊
const MESH_TASKS: usize = 12;
/// 1.4.0 以前每個世界都是這張地圖:以前開的世界、網頁版搬來的、拍照和測試照舊用它。新世界的地圖是抽的(savegame::world_seed)
pub(crate) const SEED: u32 = 20_261_216;
const MOUSE_SENS: f32 = 0.0025;
use farm::{DAYS_PER_SEASON, SEASONS};
/// 雲層的高度(著色器 voxel.wesl 的 CLOUD_Y 要一樣)
pub const CLOUD_Y: f32 = 104.0;

/// 同時最多幾盞手上的燈(一個房間最多 8 人;兩個著色器的 LAMPS 要一樣)
pub const LAMPS: usize = mp::MAX;
/// 大家手上拿著的燈,每幀由 `daynight::hand_lamps` 算,方塊和角色的著色器共用
#[derive(Resource, Default)]
pub struct HandLamps(pub [Vec4; LAMPS]);

// ---- 方塊的材質:自己寫的著色器 ----

#[derive(Clone, Copy, Default, Debug)]
pub struct VoxelUniform {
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
    /// 風(`wind::Wind`):往哪吹(x、z)、多大 0..1、草浪走到哪
    wind: Vec4,
    /// 手上的燈(`daynight::hand_lamps`):xyz 位置,w 照多遠(0 = 沒有)
    lamps: [Vec4; LAMPS],
    /// Boss 出場(`entrance::Show`):光的顏色、燈籠熄了多少 · 光在哪、照多遠
    show: Vec4,
    show_at: Vec4,
}

impl VoxelUniform {
    /// 照欄位順序排成一排 vec4(著色器的 Voxel 也是這個順序)
    fn words(&self) -> Vec<Vec4> {
        let mut v = vec![self.sun, self.zen, self.hor, self.fog, self.grass, self.leaf, self.leaf2, self.eye, self.cloud, self.wx, self.mine, self.wind, self.show, self.show_at];
        v.extend(self.lamps);
        v
    }
}

/// 方塊著色器的參數:天空、太陽、霧每幀由 `daynight::clock` 算,正在挖的那格由 `hud` 寫。
/// 放在兩份材質共用的 storage buffer,不放進材質:改材質會讓所有區塊網格每幀重新準備一次
#[derive(Resource)]
pub struct VoxelParams {
    pub u: VoxelUniform,
    pub buf: Handle<ShaderBuffer>,
}

impl VoxelParams {
    /// 寫進 GPU(大小不變,Bevy 沿用同一個 buffer,材質不算改過)
    pub fn upload(&self, buffers: &mut Assets<ShaderBuffer>) {
        if let Some(mut b) = buffers.get_mut(&self.buf) {
            b.clear();
            b.extend_from_slice(&self.u.words());
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct VoxelMaterial {
    #[storage(0, read_only)]
    u: Handle<ShaderBuffer>,
    #[texture(1, dimension = "2d_array")]
    #[sampler(2)]
    tex: Handle<Image>,
    /// 半透明(水、玻璃)的那一份
    blend: bool,
}

impl Material for VoxelMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/voxel.wesl".into()
    }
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

/// 區塊:背景讀和畫的工作、網格實體、火把光、兩種材質
#[derive(Resource)]
pub struct Chunks {
    /// 每個區塊的三個網格(不透明、半透明、0 以下不透明)
    pub entities: HashMap<ChunkPos, [Option<Entity>; 3]>,
    /// 正在背景讀(或生成)的
    pub loads: HashMap<ChunkPos, Task<world::Chunk>>,
    /// 正在背景畫的、等著要畫的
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
        if !(world::Y0..world::CH).contains(&y) {
            return 0;
        }
        let (cp, lx, lz) = world::split(x, z);
        self.torch.get(&cp).map_or(0, |t| t[world::Chunk::idx(lx, y, lz)])
    }
}

/// 存檔:資料夾、什麼時候存、匯入的網頁版存檔
#[derive(Resource, Default)]
pub struct Saves {
    pub dir: PathBuf,
    /// 下一格就存檔(睡醒)
    pub save_now: bool,
    /// 拖進來、等你按「換成這個世界」的網頁版存檔
    pub import: Option<Box<websave::Import>>,
    /// 按了「換成這個世界」:下一次存檔時換
    pub import_go: bool,
    /// 主畫面按了「開新世界」:savegame::swap_world 換
    pub new_world: bool,
    /// 主畫面選了別的世界:它的資料夾(也是 savegame::swap_world 換)
    pub other: Option<PathBuf>,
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
    /// 百鬼夜行(房主算,客人收到的)和天空有多紅 0–1
    pub parade: parade::Parade,
    pub haze: f32,
    /// 在鳥居裡面:天色停在這個時間(時鐘照走)
    pub still: Option<f32>,
}

impl Clock {
    pub fn season(&self) -> usize {
        farm::season_of(self.day)
    }
    /// 天空、光線看的時間
    pub fn sky(&self) -> f32 {
        self.still.unwrap_or(self.tod)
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
            still: None,
            cloud_t: 0.0,
            look: weather::Look::of(weather),
            wx: [weather; 5],
            wx_left: [3.0; 5],
            sleep_fade: 0.0,
            morning: false,
            parade: parade::Parade::No,
            haze: 0.0,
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
#[derive(Resource, Default)]
pub struct Story {
    /// 打倒過哪些地區的 Boss(一個位元一個地區,接著是黃泉、無名神社的影子)
    pub boss_beaten: u8,
    /// 剛打倒的 Boss:哪一區、在哪裡、是不是第一次(mp 拿去告訴一起打的人)
    pub fell: Vec<(usize, [f32; 3], bool)>,
    /// 每種藍圖蓋過幾棟(成就用)
    pub built: [u16; 5],
    pub dungeons: Vec<dungeon::Dun>,
    /// Boss 的場地和祭壇(每個地區一座)
    pub arenas: Vec<arena::Arena>,
    /// 和平模式:不生怪物、叫不出 Boss(設定)
    pub peace: bool,
    /// 難度:mobs::LEVELS 的第幾級(設定)
    pub level: usize,
    /// 村民是實體(people::Person + village::Spot);這裡只放還沒變成實體的(people::sync 生成)
    pub born_npcs: Vec<village::Spot>,
    /// 下次 people::sync 先拿掉所有村民(進朋友的世界)
    pub wipe_npcs: bool,
    /// 下次看地區、地城、成就的倒數(秒)
    pub prog_t: f32,
    /// 還沒蓋的 Boss 場地預定在哪(走近了才蓋)
    pub plan: [Option<[i32; 2]>; 5],
    /// 蓋好的村子(出生點的不算)
    pub villages: Vec<[i32; 3]>,
    /// 現在在哪個村子(World.safe 的第幾個)
    pub here: Option<usize>,
    /// 村子裡蓋好的每一棟(出生點的也算;以前的版本蓋的沒有記)
    pub homes: Vec<build::Lot>,
    /// 有人搬進搬出(lodge.rs):要存檔、送給客人
    pub homes_new: bool,
    /// 每個村子的廣場(以前的版本蓋的沒有)
    pub squares: Vec<square::Square>,
    /// 地城、場地、村子、祠的清單改了就加一(房主再送給客人)
    pub ver: u32,
    /// 還沒有人開過的寶箱(第一次打開時一件一件看)
    pub sealed: Vec<[i32; 3]>,
    /// 祠(大家共用的傳送清單)
    pub shrines: Vec<shrine::Shrine>,
    /// 強化 Boss 打到第幾輪
    pub rounds: arena::Rounds,
    /// 要傳到哪一座祠、人移過去了沒(shrine::land)
    pub warp: Option<([i32; 3], bool)>,
    /// 無臉今晚走到第幾波(房主算)
    pub walk: faceless::Walk,
    /// 鳥居裡的村子現在怎麼樣(房主算)、要不要蓋了
    pub dusk: mirror::Dusk,
    pub want_mirror: bool,
    /// 雲上的城(房主算)、要不要蓋了
    pub heaven: cloud::Heaven,
    pub want_cloud: bool,
    /// 村子被打壞的地方(天亮村民來補)
    pub ruin: ruin::Ruin,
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
    /// 進朋友的世界時換成房主那張地圖(mp)
    pub terrain: ResMut<'w, Terrain>,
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
    pub band: ResMut<'w, band::Band>,
    pub story: ResMut<'w, Story>,
    pub prog: ResMut<'w, prog::Prog>,
    pub quests: ResMut<'w, village::Quests>,
    pub tut: ResMut<'w, Tut>,
    pub say: ResMut<'w, Says>,
    pub net: ResMut<'w, mp::Net>,
    pub sfx: ResMut<'w, sfx::Sfx>,
    pub view: ResMut<'w, view::View>,
    pub atlas: ResMut<'w, atlas::Atlas>,
    /// 怪物和箭是實體;要一次改全部時用 herd() 借成一排
    pub mob_q: Query<'w, 's, &'static mut mobs::Mob>,
    pub arrow_q: Query<'w, 's, &'static mut mobs::Arrow>,
    pub ally_q: Query<'w, 's, &'static mut mobs::Ally>,
    /// 地上的東西也是實體(drops::pile 借成一排)
    pub drop_q: Query<'w, 's, &'static mut drops::Drop>,
    pub npc_q: people::Folk<'w, 's>,
    /// 村子裡的住戶(走來走去的那些)
    pub folks: ResMut<'w, folk::Folks>,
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

/// 左上的任務、料理效果和小地圖下面那幾行
#[derive(Component, Clone, Copy, PartialEq)]
enum Hud {
    /// 任務:0 = 新手引導(主線),1 = 村子的任務
    Quest(u8),
    Extra,
    Info,
}
#[derive(Component)]
struct HudAim;
/// 準心下面那一條:對著的東西、按鍵、會做什麼(外框 / 東西、做什麼、按鍵三段字)
#[derive(Component)]
struct HudPill;
#[derive(Component)]
struct HudAct(usize);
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
static START_MSG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
fn start_msg(m: String) {
    START_MSG.lock().unwrap_or_else(|e| e.into_inner()).push(m);
}

fn main() {
    // 當機時另外開的那一份:只負責跳出說明
    if crash::helper() {
        return;
    }
    crash::watch();
    if !matches!(std::panic::catch_unwind(play), Ok(AppExit::Success)) {
        std::process::exit(101);
    }
    crash::fine();
}

fn play() -> AppExit {
    if let Err(e) = use_data_dir() {
        start_msg(e);
    }
    // 自己重開的(離開朋友的世界、換世界、回到主畫面):等前一個收拾完
    let again = ["VOXEL_NET_MSG", "VOXEL_IMPORTED", "VOXEL_HOME"].iter().any(|k| std::env::var_os(k).is_some());
    let Ok(_lock) = savegame::lock_saves(std::path::Path::new("saves"), std::time::Duration::from_secs(if again { 15 } else { 3 })) else {
        crash::tell("VOXEL 已經開著了。\n\n同一份存檔一次只能開一個,不然兩邊會互相蓋掉。請先關掉原本那個。");
        return AppExit::Success;
    };
    savegame::daily_backup(std::path::Path::new("saves"));
    if let Some(path) = std::env::args_os().nth(1) {
        let msg = websave::read_file(std::path::Path::new(&path))
            .and_then(|im| websave::install(&im, &save_dir()).map_err(|e| format!("換世界失敗:{e}")))
            .map_or_else(|e| e, |old| websave::done_msg(old.as_deref()));
        start_msg(msg);
    } else if let Some(m) = std::env::var_os("VOXEL_NET_MSG") {
        start_msg(m.to_string_lossy().into_owned());
    }
    if let Some(b) = std::env::var_os("VOXEL_IMPORTED") {
        let b = PathBuf::from(b);
        start_msg(websave::done_msg(Some(&b).filter(|b| !b.as_os_str().is_empty()).map(|b| b.as_path())));
    }
    // 以前蓋的村子照新的樣子重蓋
    if let Some(m) = rebuild::run(std::path::Path::new("saves")) {
        savegame::daily_backup(std::path::Path::new("saves")); // 新的世界也留一份今天的
        start_msg(m);
    }
    App::new()
        .insert_resource(crash::gpu_errors())
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window { title: "VOXEL 櫻與妖怪".into(), ..default() }),
                ..default()
            }),
            MaterialPlugin::<VoxelMaterial>::default(),
            MaterialPlugin::<mobview::CharMaterial>::default(),
            MaterialPlugin::<decor::VillageMaterial>::default(),
        ))
        .insert_resource(ClearColor(Color::srgb(0.55, 0.7, 0.9)))
        .add_systems(PreUpdate, theme::fit)
        .add_systems(PostUpdate, ui::pills.before(bevy::ui::UiSystems::Layout))
        .add_systems(Last, ui::drop_old_glyphs)
        .insert_resource(AutoSave(Timer::from_seconds(5.0, TimerMode::Repeating)))
        .insert_resource(Stage::first())
        .add_plugins((sfx::plugin, view::plugin, bind::plugin, pad::plugin, savegame::plugin))
        .init_resource::<people::People>()
        .init_resource::<folk::Folks>()
        .init_resource::<folkview::Looks>()
        .init_resource::<decor::Shown>()
        .init_resource::<netui::Buddies>()
        .init_resource::<bossbar::Seen>()
        .init_resource::<wings::Cam3>()
        .init_resource::<wings::SelfLook>()
        .add_systems(Update, ui::pause.after(ui::keys))
        .add_systems(Update, theme::bright)
        .add_systems(PostUpdate, typein::ime_spot.after(bevy::ui::UiSystems::Layout))
        .init_resource::<HandLamps>()
        .init_resource::<fish::Fishing>()
        .init_resource::<gesture::Props>()
        .init_resource::<entrance::Show>()
        .add_systems(PreUpdate, (entrance::cam_restore, wings::cam_restore).chain())
        .add_systems(PostUpdate, (wings::cam_apply, entrance::cam_apply).chain().before(bevy::transform::TransformSystems::Propagate))
        .add_systems(PostUpdate, entrance::hide_ui.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate))
        .add_systems(Startup, crash::note_gpu)
        .add_systems(Update, crash::rehearse.run_if(|| std::env::var_os("VOXEL_CRASH").is_some()))
        .add_systems(Startup, (setup, mobview::setup, dropview::setup, fx::setup, fish::setup, weather::setup, wind::setup, entrance::setup))
        .add_systems(
            Update,
            (
                // 主畫面和載入:進遊戲之前只有它、天空、區塊和村民在動,其他的都等進去了才跑
                title::tick.run_if(not(playing)),
                (netui::typing, grab_cursor, petui::type_name, bind::capture, ui::keys, ui::panel_mouse, atlas::mouse, view::drag, look.run_if(entrance::free)).chain().run_if(playing),
                (stream_chunks, daynight::hand_lamps, clock).chain(),
                (movement, interact.run_if(entrance::free), fish::tick, jobs::cast.run_if(entrance::free), combat_ui).chain().run_if(playing),
                simulate,
                (farming, tick_drops, folk::tick, mp::system, mobview::sync, entrance::tick, dropview::sync).chain().run_if(playing),
                (people::sync, start_meshing, finish_meshing, chunks::show_deep).chain(),
                (ui::draw, ui::left_hand, hud, bossbar::update, dropview::place, mobview::place, mobview::dying).chain().run_if(playing),
                mobview::sun_light,
                petui::name_tags.run_if(playing),
                (people::draw, folkview::draw, decor::draw, decor::fireworks.run_if(playing)).chain(),
                (
                    wings::self_body,
                    wings::portrait,
                    minimap::draw,
                    (atlas::record, atlas::draw).chain(),
                    jobs::draw_fx,
                    fx::draw_wards,
                    fish::draw,
                    jobs::hud,
                    weather::update,
                    wind::draw,
                    autosave,
                    netui::draw_players,
                    shadow::draw,
                    gesture::draw,
                    (netui::chat_hud, entrance::draw).chain(),
                )
                    .chain()
                    .run_if(playing),
            )
                .chain(),
        )
        .add_systems(Update, sites::tick.after(stream_chunks).before(simulate))
        .add_systems(Update, sites::zones.after(stream_chunks).before(movement).run_if(playing))
        .add_systems(Update, (parade::tick, faceless::tick, faceless::gate, ruin::tick, egg::named, mirror::tick, mirror::pass, egg::cat, cloud::tick, cloud::pass, egg::home, band::tick).chain().after(clock).before(movement).run_if(playing))
        .add_systems(Update, (wind::call, wind::tick).chain().after(stream_chunks).before(clock).run_if(playing))
        .add_systems(Update, festival::tick.after(clock).before(ui::draw).run_if(playing))
        .add_systems(Update, treasure::tick.after(interact).before(ui::draw).run_if(playing))
        .add_systems(Update, (lodge::tick, shrine::tick, shrine::land).chain().after(stream_chunks).before(movement))
        .add_systems(Update, (drop_file, savegame::warn_saves).before(ui::draw))
        .add_systems(Update, swap_world.after(title::tick).run_if(|s: Res<Saves>| s.new_world || s.other.is_some()))
        .add_systems(Update, screenshot_and_quit.after(interact).before(mobview::sync).run_if(|| std::env::var_os("VOXEL_SHOT").is_some()))
        .add_systems(Update, (demo::fake_use.before(interact).after(look), demo::fake_use_end.after(interact)).run_if(|| std::env::var_os("VOXEL_USE_AT").is_some()))
        .add_systems(Last, fps_log.run_if(|| std::env::var_os("VOXEL_FPS").is_some()))
        .run()
}

/// 查卡頓用:設了 VOXEL_FPS 就每秒在主控台印一行幀數、平均和最慢一幀,
/// 超過 33 毫秒(低於 30 幀)的幀數也算出來:一直慢是整體慢,偶爾一頓是有東西突然很花時間
fn fps_log(time: Res<Time<Real>>, mut acc: Local<(u32, f32, f32, u32, f32)>) {
    let ms = time.delta_secs() * 1000.0;
    let (n, sum, worst, slow, t) = &mut *acc;
    *n += 1;
    *sum += ms;
    *worst = worst.max(ms);
    *slow += (ms > 33.3) as u32;
    *t += time.delta_secs();
    if *t >= 1.0 {
        println!("[fps] {:.0} 幀/秒 平均 {:.1} ms 最慢 {:.1} ms 超過 33 ms 的 {} 幀", *n as f32 / *t, *sum / *n as f32, *worst, *slow);
        *acc = default();
    }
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
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<AssetServer>,
) {
    let dir = save_dir();
    let pixels = textures::make();
    let mut icon_set = Icons::default();
    let mut pic = |ic: &icons::Icon| {
        let mut img = Image::new(
            Extent3d { width: ic.size, height: ic.size, depth_or_array_layers: 1 },
            TextureDimension::D2,
            ic.rgba.clone(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        img.sampler = ImageSampler::nearest();
        images.add(img)
    };
    let art = icons::make(&pixels);
    icon_set.img = art.iter().map(|(&id, ic)| (id, pic(ic))).collect();
    icon_set.px = art;
    icon_set.glyph = (0..theme::GLYPH_COUNT).map(|k| pic(&theme::glyph(k))).collect();
    icon_set.skill = rpg::SKILLS.iter().enumerate().map(|(k, s)| pic(&skills::make(k, jobs::JOB_COL[s.job]))).collect();
    commands.insert_resource(icon_set);
    minimap::setup(&mut commands, &mut images, &pixels);
    let tex = images.add(texture_array(&pixels));
    // 沒在挖:裂痕那一層是 -1(0 會在 (0,0,0) 那格畫出第一層裂痕)
    let u = VoxelUniform { mine: Vec4::new(0.0, 0.0, 0.0, -1.0), ..default() };
    let buf = buffers.add(ShaderBuffer::new(u.words().to_vec(), RenderAssetUsages::default()));
    let solid = materials.add(VoxelMaterial { u: buf.clone(), tex: tex.clone(), blend: false });
    let blend = materials.add(VoxelMaterial { u: buf.clone(), tex, blend: true });
    commands.insert_resource(VoxelParams { u, buf });
    let saved = save::load_player(&dir);
    let seed = world_seed(&dir);
    let terrain_gen0 = Arc::new(terrain::Gen::new(seed));
    let (dungeons, npcs, arenas) = make_world(&dir, &terrain_gen0, saved.is_none());
    let sites0 = sites::Sites::load(&dir);
    let plan = sites::plan(&terrain_gen0, &arenas);
    // 黃泉的祭壇照種子算,不在存檔裡
    let arenas: Vec<arena::Arena> = arenas.into_iter().chain(arena::yomi(&terrain_gen0)).collect();
    let villages = sites0.villages.clone();
    let homes = save::load_text(&dir, "homes.txt").map(|t| build::lots_from(&t)).unwrap_or_default();
    let squares = save::load_text(&dir, "squares.txt").map(|t| square::from_text(&t)).unwrap_or_default();
    let sealed = save::load_text(&dir, "sealed.txt").map(|t| sites::cells_from(&t)).unwrap_or_default();
    let shrines = save::load_text(&dir, "shrines.txt").map(|t| shrine::from_text(&t)).unwrap_or_default();
    let ruin = ruin::Ruin::load(save::load_text(&dir, "ruin.txt"));
    atlas::setup(&mut commands, &mut images, &dir);
    commands.insert_resource(sites0);
    let prog = save::load_text(dir.parent().unwrap_or(&dir), "achievements.txt").map_or_else(prog::Prog::new, |t| prog::Prog::from_text(&t));
    let quests = save::load_text(&dir, "quests.txt").map(|t| village::Quests::from_text(&t)).unwrap_or_default();
    let tut = match save::load_text(dir.parent().unwrap_or(&dir), "tut.txt") {
        Some(t) if t.trim() == "done" => None,
        Some(t) => Some(t.trim().parse::<u8>().unwrap_or(0) & 63),
        None => Some(0),
    };
    let (boss_beaten, built, peace, level, mut rounds) = save::load_text(&dir, "world.txt").map_or((0, [0; 5], false, mobs::LEVEL0, arena::Rounds::default()), |t| world_from_text(&t));
    // 以前重開遊戲會忘記打倒過黃泉的 Boss:主線最後一章做完了也算
    rounds.open |= quests.ch as usize > arena::YOMI;
    let dir_for_drops = dir.clone();
    let bag = save::load_bag(&dir).unwrap_or_else(items::Bag::new_kit);
    let rpg = save::load_rpg(&dir).map(|t| rpg::Rpg::from_text(&t)).unwrap_or_default();
    let farm = save::load_farm(&dir).map(|t| farm::Farm::from_text(&t)).unwrap_or_default();
    let mut pets = save::load_pets(&dir).map_or_else(|| pets::Pets::new(seed ^ 0x9e75), |t| pets::Pets::from_text(&t, seed ^ 0x9e75));
    let (cre_on, cinv, cleft) = save::load_text(&dir, "creative.txt").map_or((false, creative::CINV0, 0), |t| creative::from_text(&t));
    let worn = save::load_text(&dir, "eq.txt").map(|t| gear::Worn::from_text(&t)).unwrap_or_default();
    let mut rpg = rpg;
    worn.apply(&mut rpg);
    // 第 6 段的金幣記在寵物檔,搬過來
    let coins = save::load_text(&dir, "coins.txt").and_then(|t| t.trim().parse::<u32>().ok()).unwrap_or(0).saturating_add(std::mem::take(&mut pets.coins));
    let (day, tod, weather) = match saved {
        Some(v) => ((v[6] as u32).max(1), v[7].rem_euclid(1.0), (v[8] as u8).min(weather::KINDS as u8 - 1)),
        None => (1, 0.35, 0),
    };
    let wx_saved = save::load_text(&dir, "weather.txt").and_then(|t| weather_from_text(&t));
    commands.insert_resource(World::default());
    commands.insert_resource(Terrain(terrain_gen0));
    commands.insert_resource(Chunks {
        entities: HashMap::new(),
        loads: HashMap::new(),
        tasks: HashMap::new(),
        pending: HashSet::new(),
        torch: HashMap::new(),
        solid: solid.clone(),
        blend,
    });
    commands.insert_resource(Saves { dir, ..default() });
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
    commands.insert_resource(mobs::Mobs::new(seed ^ 0x5eed));
    commands.insert_resource(mobs::Health::with_hp(saved.map_or(rpg.max_hp(), |v| v[9] as i32), rpg.max_hp()));
    commands.insert_resource(rpg);
    commands.insert_resource(fx::Fx::default());
    commands.insert_resource(farm);
    commands.insert_resource(pets);
    commands.insert_resource(worn);
    commands.insert_resource(Wallet { coins });
    commands.insert_resource(save::load_text(&dir_for_drops, "band.txt").map(|t| band::Band::from_text(&t)).unwrap_or_default());
    commands.insert_resource(Story { boss_beaten, built, dungeons, arenas, peace, level, born_npcs: npcs, prog_t: 1.0, plan, villages, homes, squares, sealed, shrines, rounds, ruin, ..default() });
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
    inv0.cleft = cleft;
    let said = std::mem::take(&mut *START_MSG.lock().unwrap_or_else(|e| e.into_inner()));
    if !said.is_empty() {
        inv0.show_hint(said.join("\n"), 12.0);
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
    // 左上:任務(小字是哪一種,大字是要做什麼)、料理效果
    let card = || (Node { display: Display::None, max_width: px(420), padding: UiRect::axes(px(12), px(7)), border_radius: BorderRadius::all(px(8)), ..default() }, BackgroundColor(Color::srgba(0.06, 0.07, 0.1, 0.55)));
    commands
        .spawn(Node { position_type: PositionType::Absolute, left: px(10), top: px(10), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexStart, row_gap: px(6), ..default() })
        .with_children(|p| {
            for k in 0..2 {
                p.spawn((Text::new(""), tf(14.0), TextColor(theme::ACCENT), card(), Hud::Quest(k))).with_child((TextSpan::new(""), tf(19.0), TextColor(Color::WHITE)));
            }
            p.spawn((Text::new(""), tf(16.0), card(), Hud::Extra));
        });
    // 準心下面:對著的東西能做什麼
    commands
        .spawn(Node { position_type: PositionType::Absolute, width: percent(100), top: percent(60), justify_content: JustifyContent::Center, ..default() })
        .with_children(|p| {
            p.spawn((
                Node { display: Display::None, column_gap: px(8), align_items: AlignItems::Center, padding: UiRect::axes(px(12), px(6)), border_radius: BorderRadius::all(px(8)), ..default() },
                BackgroundColor(Color::srgba(0.06, 0.07, 0.1, 0.55)),
                HudPill,
            ))
            .with_children(|p| {
                p.spawn((Text::new(""), tf(18.0), HudAct(0)));
                p.spawn((Node { padding: UiRect::axes(px(8), px(1)), border_radius: BorderRadius::all(px(5)), ..default() }, BackgroundColor(Color::WHITE)))
                    .with_children(|k| {
                        k.spawn((Text::new("右鍵"), tf(15.0), TextColor(theme::INK), HudAct(2)));
                    });
                p.spawn((Text::new(""), tf(18.0), HudAct(1)));
            });
        });
    // 小地圖下面:日子、季節、時間、天氣、金幣,下一行地區
    commands.spawn((
        Text::new(""),
        tf(14.0),
        crate::theme::shadow(),
        TextLayout::justify(Justify::Center),
        Node { position_type: PositionType::Absolute, right: px(10), top: px(206), width: px(192), justify_content: JustifyContent::Center, ..default() },
        Hud::Info,
    ));
    // 右上(資訊下面):看著的方塊
    commands.spawn((
        Text::new(""),
        tf(15.0),
        crate::theme::shadow(),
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
                    b.spawn((Text::new("重生"), tf(16.0)));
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

fn look(cursor: Single<&CursorOptions, With<PrimaryWindow>>, motion: Res<AccumulatedMouseMotion>, view: Res<view::View>, mut me: Single<&mut Me>) {
    if !grabbed(&cursor) {
        return;
    }
    let d = motion.delta * MOUSE_SENS * view.sens as f32 / 100.0;
    me.yaw -= d.x;
    me.pitch = (me.pitch - d.y).clamp(-1.55, 1.55);
}

