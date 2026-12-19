//! 預告片錄影:照腳本擺場景、走鏡頭、一格一格錄下來。不開視窗、不出聲,算得再慢成品也是順的。
//! TRAILER=腳本 TRAILER_OUT=輸出資料夾 TRAILER_SS=每邊放大幾倍再縮回來(反鋸齒)

use crate::*;
use bevy::app::{AppExit, ScheduleRunnerPlugin};
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::time::TimeUpdateStrategy;
use std::collections::{BTreeMap, VecDeque};
use std::io::Write as _;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TRAILER").is_some())
}
fn env_n(k: &str, d: u32) -> u32 {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}
fn size() -> (u32, u32, u32) {
    static S: OnceLock<(u32, u32, u32)> = OnceLock::new();
    *S.get_or_init(|| (env_n("TRAILER_W", 1920), env_n("TRAILER_H", 1080), env_n("TRAILER_SS", 2).max(1)))
}
fn fps() -> f32 {
    env_n("TRAILER_FPS", 60) as f32
}

// ---- 給遊戲其他檔案問的:鏡頭在哪、自己的身體畫不畫、血條畫不畫 ----
static EYE: Mutex<Option<Vec3>> = Mutex::new(None);
static SELF_ON: AtomicU8 = AtomicU8::new(0);
static BARS: AtomicU8 = AtomicU8::new(0);
pub fn eye() -> Option<Vec3> {
    if on() { *EYE.lock().unwrap() } else { None }
}
pub fn self_shown(game: bool) -> bool {
    match SELF_ON.load(Relaxed) {
        1 => true,
        2 => false,
        _ => game,
    }
}
pub fn bars() -> bool {
    !on() || BARS.load(Relaxed) == 1
}

/// 沒有視窗、照固定時間一格一格跑的 App
pub fn plugins() -> bevy::app::PluginGroupBuilder {
    let (w, h, _) = size();
    let mut win = Window { title: "VOXEL trailer".into(), visible: false, resolution: bevy::window::WindowResolution::new(w, h), ..default() };
    win.resolution.set_scale_factor_override(Some(1.0));
    DefaultPlugins
        .set(WindowPlugin { primary_window: Some(win), exit_condition: bevy::window::ExitCondition::DontExit, ..default() })
        .set(bevy::render::RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
        .disable::<bevy::winit::WinitPlugin>()
        .disable::<bevy::audio::AudioPlugin>()
}

pub fn plugin(app: &mut App) {
    app.add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / fps() as f64)))
        .init_resource::<sfx::Sfx>()
        .add_systems(PostStartup, start)
        .add_systems(PreUpdate, drive.after(bevy::input::InputSystems).after(wings::cam_restore))
        .add_systems(Update, cam_set.after(hud::combat_ui).before(mobview::sync))
        .add_systems(Update, walkers.after(mp::system).before(netui::draw_players))
        .add_systems(Update, pet_walkers.after(act::farming).before(mobview::sync))
        .add_systems(PostUpdate, cam_set.after(wings::cam_apply).before(bevy::transform::TransformSystems::Propagate))
        .add_systems(PostUpdate, sfx::watch)
        .add_systems(Last, (log_sounds, capture).chain());
}

// ---- 腳本 ----

#[derive(Clone, Debug)]
struct Line {
    /// 前面有 @秒數 的:錄影時到那一刻才做
    t: Option<f32>,
    w: Vec<String>,
}
impl Line {
    fn f(&self, i: usize) -> f32 {
        self.w.get(i).and_then(|v| v.parse().ok()).unwrap_or(0.0)
    }
    fn or(&self, i: usize, d: f32) -> f32 {
        self.w.get(i).and_then(|v| v.parse().ok()).unwrap_or(d)
    }
    fn n(&self, i: usize) -> i32 {
        self.f(i).round() as i32
    }
    fn s(&self, i: usize) -> &str {
        self.w.get(i).map_or("", |v| v.as_str())
    }
    fn on(&self, i: usize) -> bool {
        matches!(self.s(i), "on" | "1" | "yes")
    }
}

fn parse(t: &str) -> VecDeque<Line> {
    t.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut w: Vec<String> = l.split_whitespace().map(|s| s.to_string()).collect();
            let t = w[0].strip_prefix('@').and_then(|v| v.parse().ok());
            if t.is_some() {
                w.remove(0);
            }
            Line { t, w }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum St {
    Run,
    /// 等幾格
    Wait(u32),
    /// 等區塊都好了、再穩定幾格
    Ready(u32, u32),
    /// 正在錄(時間從 t0 走到 end)
    Rec { end: f32 },
    /// 等寫檔的寫完就關掉
    Quit,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cam {
    /// 遊戲自己的鏡頭
    Game,
    /// 世界座標
    Free,
    /// 跟著自己(位置、看的地方都是離自己多遠,不跟著轉)
    Rel,
    /// 跟著自己、跟著面向轉:x 右、y 上、z 前
    Body,
    /// 跟著某個一起玩的人
    Other(u32),
    /// 跟著某隻怪物(照牠面向的方向)
    Mob(u32),
}

/// 位置和看的地方、視角、側傾
#[derive(Clone, Copy, Debug)]
struct Key {
    t: f32,
    v: [f32; 8],
}

/// 經過每個點的平滑曲線(照時間間隔算切線);兩端照 ease 停下來或保持速度
fn spline<const N: usize>(ks: &[(f32, [f32; N])], t: f32, ease: (bool, bool)) -> [f32; N] {
    let n = ks.len();
    if n == 0 {
        return [0.0; N];
    }
    if n == 1 || t <= ks[0].0 {
        return ks[0].1;
    }
    if t >= ks[n - 1].0 {
        return ks[n - 1].1;
    }
    let i = ks.windows(2).position(|w| t < w[1].0).unwrap_or(n - 2);
    let (a, b) = (&ks[i], &ks[i + 1]);
    let h = (b.0 - a.0).max(1e-5);
    let u = (t - a.0) / h;
    let mut out = [0.0; N];
    for k in 0..N {
        let slope = |i: usize| -> f32 {
            if i == 0 {
                if ease.0 { 0.0 } else { (ks[1].1[k] - ks[0].1[k]) / (ks[1].0 - ks[0].0).max(1e-5) }
            } else if i == n - 1 {
                if ease.1 { 0.0 } else { (ks[n - 1].1[k] - ks[n - 2].1[k]) / (ks[n - 1].0 - ks[n - 2].0).max(1e-5) }
            } else {
                // 前後兩段速度照時間長短加權(時間間隔不一樣也不會晃)
                let (h0, h1) = ((ks[i].0 - ks[i - 1].0).max(1e-5), (ks[i + 1].0 - ks[i].0).max(1e-5));
                let (d0, d1) = ((ks[i].1[k] - ks[i - 1].1[k]) / h0, (ks[i + 1].1[k] - ks[i].1[k]) / h1);
                (d0 * h1 + d1 * h0) / (h0 + h1)
            }
        };
        let (m0, m1) = (slope(i) * h, slope(i + 1) * h);
        let (u2, u3) = (u * u, u * u * u);
        out[k] = (2.0 * u3 - 3.0 * u2 + 1.0) * a.1[k] + (u3 - 2.0 * u2 + u) * m0 + (3.0 * u2 - 2.0 * u3) * b.1[k] + (u3 - u2) * m1;
    }
    out
}

/// 釘住的怪物:每格擺回這裡
#[derive(Clone, Copy)]
struct Pin {
    p: [f32; 3],
    yaw: f32,
    walk: f32,
}

#[derive(Default, Clone)]
struct Actor {
    path: Vec<(f32, [f32; 3])>,
    yaw: Option<f32>,
    walk: bool,
}

struct Frame {
    /// 哪一段、第幾格;still 是存成一張圖
    clip: String,
    still: bool,
    data: Vec<u8>,
}
enum Msg {
    Frame(u64, Frame),
    Quit,
}

#[derive(Resource)]
pub struct Dir {
    lines: VecDeque<Line>,
    st: St,
    t: f32,
    dt: f32,
    clip: String,
    /// 這一格停住(區塊還沒好):時間不走、不錄
    stall: bool,
    stalls: u32,
    cam: Vec<Key>,
    cam_mode: Cam,
    ease: (bool, bool),
    look: Vec<(f32, [f32; 2])>,
    path: Vec<(f32, [f32; 3])>,
    path_yaw: Option<f32>,
    path_tilt: f32,
    tod: Vec<(f32, [f32; 1])>,
    over: Vec<(f32, [f32; 1])>,
    ev: Vec<Line>,
    ev_i: usize,
    names: HashMap<String, u32>,
    pins: HashMap<u32, Pin>,
    actors: HashMap<u32, Actor>,
    mpaths: HashMap<u32, (Vec<(f32, [f32; 4])>, f32)>,
    ppaths: HashMap<usize, (Vec<(f32, [f32; 3])>, f32)>,
    /// 腳本放的動物(世界裡可能還有野生的,照身分編號找)
    pet_ids: Vec<u32>,
    /// 一直看著這隻怪物(高度多少、轉多快)
    aim: Option<(u32, f32, f32)>,
    builds: Vec<Build>,
    hud: bool,
    grab: bool,
    inf: bool,
    noburn: bool,
    still: Option<String>,
    /// 手持的晃、撞擊的晃
    hand: (f32, f32),
    kick: (f32, f32, f32),
    pose: Option<(Vec3, Quat, f32)>,
    lag: (Vec3, f32, f32),
    release: Vec<KeyCode>,
    click: bool,
    seq: u64,
    tx: SyncSender<Msg>,
    target: RenderTarget,
    log: Option<std::fs::File>,
    frames: u32,
    t_start: std::time::Instant,
}

/// 一棟慢慢蓋起來的房子
struct Build {
    cells: Vec<(i32, i32, i32, u8)>,
    t0: f32,
    t1: f32,
    done: usize,
    dust: u32,
}

static WRITTEN: AtomicU64 = AtomicU64::new(0);

fn out_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("TRAILER_OUT").unwrap_or_else(|| "out".into()))
}

/// 縮小(線性光):s×s 個像素平均成一個,去掉透明度
fn shrink(src: &[u8], w: usize, h: usize, s: usize) -> Vec<u8> {
    static LIN: OnceLock<([f32; 256], Vec<u8>)> = OnceLock::new();
    const M: usize = 16383;
    let (lin, back) = LIN.get_or_init(|| {
        let mut a = [0.0; 256];
        for (i, v) in a.iter_mut().enumerate() {
            let c = i as f32 / 255.0;
            *v = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        }
        let b = (0..=M)
            .map(|i| {
                let c = i as f32 / M as f32;
                let g = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
                (g * 255.0).round().clamp(0.0, 255.0) as u8
            })
            .collect();
        (a, b)
    });
    let mut out = vec![0u8; w * h * 3];
    let sw = w * s;
    let k = M as f32 / (s * s) as f32;
    let bands = 4;
    let rows = h.div_ceil(bands);
    std::thread::scope(|sc| {
        for (b, chunk) in out.chunks_mut(rows * w * 3).enumerate() {
            sc.spawn(move || {
                for (j, row) in chunk.chunks_mut(w * 3).enumerate() {
                    let y = b * rows + j;
                    for x in 0..w {
                        if s == 1 {
                            let o = (y * sw + x) * 4;
                            row[x * 3..x * 3 + 3].copy_from_slice(&src[o..o + 3]);
                            continue;
                        }
                        let mut acc = [0.0f32; 3];
                        for yy in 0..s {
                            let o = ((y * s + yy) * sw + x * s) * 4;
                            for p in src[o..o + s * 4].chunks_exact(4) {
                                acc[0] += lin[p[0] as usize];
                                acc[1] += lin[p[1] as usize];
                                acc[2] += lin[p[2] as usize];
                            }
                        }
                        for c in 0..3 {
                            row[x * 3 + c] = back[(acc[c] * k + 0.5) as usize];
                        }
                    }
                }
            });
        }
    });
    out
}

fn ffmpeg(args: &[&str]) -> std::process::Child {
    use std::os::windows::process::CommandExt as _;
    std::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .stdin(std::process::Stdio::piped())
        .creation_flags(0x0800_0000 | 0x0000_4000)
        .spawn()
        .expect("ffmpeg")
}

/// 寫檔的執行緒:照順序把每一格縮小、交給 ffmpeg
fn writer(rx: std::sync::mpsc::Receiver<Msg>) {
    let (w, h, s) = size();
    let sz = format!("{w}x{h}");
    let rate = format!("{}", fps());
    let mut wait: BTreeMap<u64, Frame> = BTreeMap::new();
    let mut next = 0u64;
    let mut cur: Option<(String, std::process::Child)> = None;
    let close = |c: &mut Option<(String, std::process::Child)>| {
        if let Some((n, mut ch)) = c.take() {
            drop(ch.stdin.take());
            let ok = ch.wait().map(|s| s.success()).unwrap_or(false);
            println!("[trailer] {n} 寫完 {}", if ok { "ok" } else { "失敗" });
        }
    };
    for m in rx {
        let Msg::Frame(i, f) = m else { break };
        wait.insert(i, f);
        while let Some(f) = wait.remove(&next) {
            next += 1;
            let rgb = shrink(&f.data, w as usize, h as usize, s as usize);
            if f.still && std::env::var_os("TRAILER_DIAG").is_some() {
                let avg = |d: &[u8]| d.iter().map(|v| *v as u64).sum::<u64>() as f64 / d.len().max(1) as f64;
                println!("[trailer] 診斷 原始 {} 位元組 平均 {:.1},縮小後 {} 平均 {:.1}", f.data.len(), avg(&f.data), rgb.len(), avg(&rgb));
            }
            let base = ["-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &sz, "-r", &rate, "-i", "-"];
            if f.still {
                let path = out_dir().join(format!("{}.png", f.clip)).to_string_lossy().into_owned();
                let mut a = base.to_vec();
                a.extend(["-frames:v", "1", &path]);
                let mut ch = ffmpeg(&a);
                let _ = ch.stdin.take().unwrap().write_all(&rgb);
                let _ = ch.wait();
                println!("[trailer] 圖 {path}");
            } else {
                if cur.as_ref().is_none_or(|c| c.0 != f.clip) {
                    close(&mut cur);
                    let path = out_dir().join(format!("{}.mkv", f.clip)).to_string_lossy().into_owned();
                    let mut a = base.to_vec();
                    let crf = std::env::var("TRAILER_CRF").unwrap_or_else(|_| "8".into());
                    a.extend(["-an", "-vf", "scale=in_range=full:out_range=tv:out_color_matrix=bt709:flags=accurate_rnd+full_chroma_int", "-c:v", "libx264", "-preset", "veryfast", "-crf", &crf, "-g", "30", "-threads", "6", "-pix_fmt", "yuv444p"]);
                    a.extend(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv", &path]);
                    cur = Some((f.clip.clone(), ffmpeg(&a)));
                }
                if let Some((_, ch)) = cur.as_mut()
                    && let Some(i) = ch.stdin.as_mut()
                {
                    let _ = i.write_all(&rgb);
                }
            }
            WRITTEN.store(next, Relaxed);
        }
    }
    close(&mut cur);
    WRITTEN.store(u64::MAX, Relaxed);
}

/// 開始:讀腳本、做一張圖當畫布、鏡頭改畫在上面
fn start(mut commands: Commands, mut images: ResMut<Assets<Image>>, cam: Single<Entity, With<Me>>, mut g: Game, mut giz: ResMut<bevy::gizmos::config::GizmoConfigStore>) {
    let (w, h, s) = size();
    let (c, _) = giz.config_mut::<bevy::gizmos::config::DefaultGizmoConfigGroup>();
    c.line.width *= s as f32;
    let mut img = Image::new_target_texture(w * s, h * s, TextureFormat::Rgba8UnormSrgb, None);
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    img.data = None;
    let target = images.add(img);
    // 截圖是照「畫布 + 比例」找畫面的,兩邊要用同一個目標,不然拍到空白
    let target = RenderTarget::Image(ImageRenderTarget { handle: target, scale_factor: s as f32 });
    commands.entity(*cam).insert(target.clone());
    let path = std::env::var("TRAILER").unwrap();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    std::fs::create_dir_all(out_dir()).unwrap();
    let (tx, rx) = sync_channel(6);
    std::thread::spawn(move || writer(rx));
    g.story.peace = true;
    commands.insert_resource(Dir {
        lines: parse(&text),
        st: St::Wait(5),
        t: 0.0,
        dt: 1.0 / fps(),
        clip: String::new(),
        stall: false,
        stalls: 0,
        cam: vec![],
        cam_mode: Cam::Game,
        ease: (false, false),
        look: vec![],
        path: vec![],
        path_yaw: None,
        path_tilt: 0.0,
        tod: vec![],
        over: vec![],
        ev: vec![],
        ev_i: 0,
        names: HashMap::new(),
        pins: HashMap::new(),
        actors: HashMap::new(),
        mpaths: HashMap::new(),
        ppaths: HashMap::new(),
        pet_ids: vec![],
        aim: None,
        builds: vec![],
        hud: false,
        grab: false,
        inf: true,
        noburn: true,
        still: None,
        hand: (0.0, 1.0),
        kick: (-9.0, 0.0, 1.0),
        pose: None,
        lag: (Vec3::ZERO, 0.0, 0.0),
        release: vec![],
        click: false,
        seq: 0,
        tx,
        target,
        log: None,
        frames: 0,
        t_start: std::time::Instant::now(),
    });
}

fn key_of(s: &str) -> Option<KeyCode> {
    Some(match s {
        "w" => KeyCode::KeyW,
        "a" => KeyCode::KeyA,
        "s" => KeyCode::KeyS,
        "d" => KeyCode::KeyD,
        "e" => KeyCode::KeyE,
        "f" => KeyCode::KeyF,
        "z" => KeyCode::KeyZ,
        "v" => KeyCode::KeyV,
        "space" => KeyCode::Space,
        "shift" => KeyCode::ShiftLeft,
        "ctrl" => KeyCode::ControlLeft,
        _ => return None,
    })
}

/// 地面(最上面一格實心的頂),不算樹
fn ground(w: &World, x: f32, z: f32) -> f32 {
    let (x, z) = (x.floor() as i32, z.floor() as i32);
    let mut y = world::CH - 1;
    while y > 0 && (!block::solid(w.get(x, y, z)) || block::leafy(w.get(x, y, z)) || block::trunk(w.get(x, y, z))) {
        y -= 1;
    }
    y as f32 + 1.0
}
/// 高度:數字,或 g、g+1.5(離地面多高)
fn height(w: &World, s: &str, x: f32, z: f32) -> f32 {
    match s.strip_prefix('g') {
        Some(r) => ground(w, x, z) + r.trim_start_matches('+').parse::<f32>().unwrap_or(0.0),
        None => s.parse().unwrap_or(0.0),
    }
}

/// 一件事(擺場景、或錄到某一刻做的)
#[allow(clippy::too_many_arguments)]
fn exec(l: &Line, d: &mut Dir, g: &mut Game, inv: &mut Inv, me: &mut Me, commands: &mut Commands, cam_e: Entity, precip: &mut weather::Precip, mouse: &mut ButtonInput<MouseButton>, keys: &mut ButtonInput<KeyCode>) {
    match l.s(0) {
        // ---- 自己 ----
        "me" => {
            let (x, z) = (l.f(1), l.f(3));
            me.body.pos = [x, height(&g.world, l.s(2), x, z), z];
            me.body.g = 0.0;
            (me.body.vx, me.body.vz) = (0.0, 0.0);
            if l.w.len() > 4 {
                me.yaw = l.f(4).to_radians();
                me.pitch = l.f(5).to_radians();
            }
            d.path.clear();
            d.look.clear();
        }
        "fly" => {
            me.body.flying = l.on(1);
            me.body.g = 0.0;
        }
        "creative" => inv.creative = l.on(1),
        "self" => SELF_ON.store(match l.s(1) { "on" => 1, "off" => 2, _ => 0 }, Relaxed),
        "col" => g.net.col = l.n(1) as usize,
        // wear 翅膀(0 沒有) 兜 胴 脛當(套裝 + 1,0 沒穿)
        "wear" => {
            g.worn.s[gear::BACK] = if l.n(1) > 0 { Slot::new(wings::WING0 + l.n(1) as Id - 1, 1) } else { Slot::default() };
            for k in 0..3 {
                let s = l.n(2 + k);
                g.worn.s[k] = if s > 0 { Slot::new(gear::id(s as usize - 1, k), 1) } else { Slot::default() };
            }
            g.worn.changed();
            g.worn.apply(&mut g.rpg);
        }
        "look" => d.look.push((l.f(1), [l.f(2), l.f(3)])),
        // aim 名字 高度 快慢:準心跟著牠;aim off
        "aim" => d.aim = d.names.get(l.s(1)).map(|&id| (id, l.or(2, 1.2), l.or(3, 9.0))),
        "path" => {
            let (x, z) = (l.f(2), l.f(4));
            d.path.push((l.f(1), [x, height(&g.world, l.s(3), x, z), z]));
        }
        "pathyaw" => d.path_yaw = l.s(1).parse().ok(),
        "pathtilt" => d.path_tilt = l.f(1),
        "hold" => {
            inv.bag.s[0] = Slot::new(l.n(1) as Id, l.or(2, 1.0) as u16);
            inv.sel = 0;
            inv.dirty = true;
        }
        "bag" => {
            inv.bag.s[l.n(1) as usize] = Slot::new(l.n(2) as Id, l.or(3, 1.0) as u16);
            inv.dirty = true;
        }
        "sel" => inv.select(l.n(1) as usize),
        "job" => {
            let r = &mut g.rpg;
            let j = l.n(1) as usize;
            r.pick_job(j);
            r.lv = l.or(2, 20.0) as i32;
            for k in 0..rpg::SKILLS.len() {
                if rpg::SKILLS[k].job == j && !r.learn.contains(&k) {
                    r.learn.push(k);
                }
            }
            r.mp = r.max_mp() as f32;
            r.news.clear();
            let mx = r.max_hp();
            g.health.set_max(mx);
            g.health.hp = mx;
        }
        // fac 0/1:選派系,學會那一派的招
        "fac" => {
            let j = g.rpg.job.unwrap_or(0);
            let f = l.n(1) as usize;
            g.rpg.fac[j] = Some(f);
            let k = rpg::FACTIONS[j][f].sk;
            if !g.rpg.learn.contains(&k) {
                g.rpg.learn.push(k);
            }
        }
        "bar" => {
            let j = g.rpg.job.unwrap_or(0);
            g.rpg.bar[j] = Some([l.n(1) as usize, l.n(2) as usize]);
        }
        "cast" => {
            let look = Quat::from_euler(EulerRot::YXZ, me.yaw, me.pitch, 0.0) * Vec3::NEG_Z;
            jobs::cast_now(g, inv, me, look.to_array(), l.n(1) as usize);
        }
        "hp" => g.health.hp = l.n(1),
        "inf" => d.inf = l.on(1),
        "key" => {
            if let Some(k) = key_of(l.s(1)) {
                if l.on(2) {
                    keys.press(k);
                } else {
                    keys.release(k);
                }
            }
        }
        "tap" => {
            if let Some(k) = key_of(l.s(1)) {
                keys.press(k);
                d.release.push(k);
            }
        }
        "click" => {
            let b = if l.s(1) == "right" { MouseButton::Right } else { MouseButton::Left };
            mouse.press(b);
            d.click = true;
        }
        "mouse" => {
            if l.on(1) { mouse.press(MouseButton::Left) } else { mouse.release(MouseButton::Left) }
        }
        "swing" => inv.swing = 0.18,
        // ---- 鏡頭 ----
        "cam" => {
            let mut v = [0.0; 8];
            for (k, q) in v.iter_mut().enumerate() {
                *q = l.f(2 + k);
            }
            if d.cam_mode == Cam::Free {
                v[1] = height(&g.world, l.s(3), v[0], v[2]);
                v[4] = height(&g.world, l.s(6), v[3], v[5]);
            }
            v[6] = l.or(8, 45.0);
            v[7] = l.or(9, 0.0);
            d.cam.push(Key { t: l.f(1), v });
        }
        "cammode" => {
            d.cam.clear();
            d.cam_mode = match l.s(1) {
                "free" => Cam::Free,
                "rel" => Cam::Rel,
                "body" => Cam::Body,
                "other" => Cam::Other(l.n(2) as u32),
                "mob" => Cam::Mob(d.names.get(l.s(2)).copied().unwrap_or(0)),
                _ => Cam::Game,
            };
        }
        "ease" => d.ease = (l.on(1), l.on(2)),
        "lag" => d.lag.2 = l.f(1),
        "handheld" => d.hand = (l.f(1), l.or(2, 1.0)),
        "kick" => d.kick = (d.t, l.f(1), l.or(2, 0.4)),
        "shake" => g.health.shake_t = l.f(1),
        // ---- 時間、天氣 ----
        "day" => g.clock.day = l.n(1) as u32,
        "tod" => {
            if l.w.len() > 2 {
                d.tod.push((l.f(1), [l.f(2)]));
            } else {
                d.tod.clear();
                g.clock.tod = l.f(1);
            }
        }
        "wx" => {
            let wx = l.n(1) as u8;
            g.clock.weather = wx;
            g.clock.wx = [wx; 5];
            g.clock.wx_left = [600.0; 5];
            if l.s(2) != "ease" {
                g.clock.look = weather::Look::of(wx);
            }
        }
        // 雲量、陰天的程度(0..1)
        "overcast" => d.over.push((l.f(1), [l.f(2)])),
        "wind" => g.clock.cloud_t = l.f(1),
        "bolt" => precip.bolt_at(Vec3::new(l.f(1), height(&g.world, l.s(2), l.f(1), l.f(3)), l.f(3)), l.or(4, 1.0)),
        // ---- 怪物 ----
        // mob 名字 種類 x y z 面向
        "mob" => {
            let (x, z) = (l.f(3), l.f(5));
            let y = height(&g.world, l.s(4), x, z);
            let mut h = g.herd();
            let i = h.add(l.n(2) as usize, [x, y, z]);
            let m = &mut h.list[i];
            m.yw = l.f(6).to_radians();
            m.ck = 1.0;
            let id = m.id;
            d.names.insert(l.s(1).into(), id);
        }
        "mset" => {
            let id = d.names.get(l.s(1)).copied();
            let v = l.f(3);
            for m in g.herd().list.iter_mut().filter(|m| l.s(1) == "*" || Some(m.id) == id) {
                match l.s(2) {
                    "hp" => m.hp = v as i32,
                    "mx" => m.mx = v as i32,
                    "hpk" => m.hp = (m.mx as f32 * v) as i32,
                    "ck" => m.ck = v,
                    "sc" => m.sc = v,
                    "at" => m.at = v,
                    "ht" => m.ht = v,
                    "rr" => m.rr = v,
                    "rg" => m.rg = v > 0.0,
                    "yw" => m.yw = v.to_radians(),
                    "mv" => m.mv = v as u8,
                    "vy" => m.vy = v,
                    "kx" => m.kx = v,
                    "kz" => m.kz = v,
                    "pw" => m.pw = v,
                    "home" => m.home = Some([m.x, m.y, m.z]),
                    _ => println!("[trailer] mset {}?", l.s(2)),
                }
            }
        }
        // mpin 名字 x y z 面向 走路速度
        "mpin" => {
            if let Some(&id) = d.names.get(l.s(1)) {
                let (x, z) = (l.f(2), l.f(4));
                d.pins.insert(id, Pin { p: [x, height(&g.world, l.s(3), x, z), z], yaw: l.f(5).to_radians(), walk: l.f(6) });
            }
        }
        // mpath 名字 t x y z 面向:照路線走;mwalk 名字 步伐快慢
        "mpath" => {
            if let Some(&id) = d.names.get(l.s(1)) {
                let (x, z) = (l.f(3), l.f(5));
                let y = height(&g.world, l.s(4), x, z);
                d.mpaths.entry(id).or_insert((vec![], 8.0)).0.push((l.f(2), [x, y, z, l.f(6).to_radians()]));
            }
        }
        "mwalk" => {
            if let Some(&id) = d.names.get(l.s(1)) {
                d.mpaths.entry(id).or_insert((vec![], 8.0)).1 = l.f(2);
            }
        }
        "munpin" => {
            if let Some(id) = d.names.get(l.s(1)) {
                d.pins.remove(id);
                d.mpaths.remove(id);
            }
        }
        "mkill" => {
            let id = d.names.get(l.s(1)).copied();
            let mut h = g.herd();
            if let Some(i) = h.list.iter().position(|m| Some(m.id) == id) {
                h.list[i].hp = 0;
                h.kill(i);
            }
        }
        "mclear" => {
            g.mobs.clear();
            d.pins.clear();
            d.mpaths.clear();
            d.names.clear();
        }
        "peace" => g.story.peace = l.on(1),
        "noburn" => d.noburn = l.on(1),
        "bars" => BARS.store(l.on(1) as u8, Relaxed),
        // ---- 動物 ----
        // pet 種類 x y z 面向 mode(0 跟著 1 待著) 大小
        "pet" => {
            let (x, z) = (l.f(2), l.f(4));
            let y = height(&g.world, l.s(3), x, z);
            let mut pen = g.pets.pen();
            let i = pen.add(l.n(1) as usize, [x, y, z], false);
            let p = &mut pen.list[i];
            p.a = l.f(5).to_radians();
            p.mode = l.n(6) as u8;
            (p.hx, p.hy, p.hz) = (x, y, z);
            p.aff = 90;
            p.grown = l.or(7, 1.0);
            let id = p.id;
            d.pet_ids.push(id);
        }
        "pact" => {
            let mut pen = g.pets.pen();
            let id = d.pet_ids.get(l.n(1) as usize).copied();
            if let Some(p) = pen.list.iter_mut().find(|p| Some(p.id) == id) {
                p.act(l.n(2) as u8, l.f(3));
            }
        }
        // ppath 第幾隻 t x y z:照路線走;pwalk 第幾隻 步伐快慢
        "ppath" => {
            let (x, z) = (l.f(3), l.f(5));
            let y = height(&g.world, l.s(4), x, z);
            d.ppaths.entry(l.n(1) as usize).or_insert((vec![], 9.0)).0.push((l.f(2), [x, y, z]));
        }
        "pwalk" => d.ppaths.entry(l.n(1) as usize).or_insert((vec![], 9.0)).1 = l.f(2),
        "pclear" => {
            g.pets.pen().clear();
            d.ppaths.clear();
            d.pet_ids.clear();
        }
        // ---- 一起玩的人 ----
        // pl 編號 名字 衣服 翅膀 套裝 x y z 面向
        "pl" => {
            let id = l.n(1) as u32;
            let (x, z) = (l.f(6), l.f(8));
            let p = [x, height(&g.world, l.s(7), x, z), z];
            let mut o = mp::Other::new(id, l.s(2), l.n(3) as usize, p);
            let set = l.n(5) as u16;
            o.lk = l.n(4) as u16 | set << 4 | set << 8 | set << 12;
            o.a = l.f(9).to_radians();
            o.steer(p, o.a, 0.0);
            d.actors.insert(id, Actor { yaw: Some(o.a), ..default() });
            commands.spawn((Transform::from_xyz(p[0], p[1], p[2]), Visibility::Hidden, o));
        }
        "plpath" => {
            let (x, z) = (l.f(3), l.f(5));
            let y = height(&g.world, l.s(4), x, z);
            let a = d.actors.entry(l.n(1) as u32).or_default();
            a.yaw = None;
            a.path.push((l.f(2), [x, y, z]));
        }
        "plwalk" => d.actors.entry(l.n(1) as u32).or_default().walk = l.on(2),
        "plyaw" => d.actors.entry(l.n(1) as u32).or_default().yaw = Some(l.f(2).to_radians()),
        "plfly" | "plhold" | "plht" => {
            for (_, mut o) in g.player_q.iter_mut().filter(|(_, o)| o.id == l.n(1) as u32) {
                match l.s(0) {
                    "plfly" => o.fly = l.on(2),
                    "plht" => o.ht = l.f(2),
                    _ => o.held = l.n(2) as Id,
                }
            }
        }
        "npcclear" => g.story.clear_npcs(),
        // ---- 世界 ----
        "set" => {
            let (x, z) = (l.f(1), l.f(3));
            let y = height(&g.world, l.s(2), x, z);
            g.world.set(x.floor() as i32, y.floor() as i32, z.floor() as i32, l.n(4) as u8);
        }
        "fill" => {
            for x in l.n(1)..=l.n(4) {
                for z in l.n(3)..=l.n(6) {
                    for y in l.n(2)..=l.n(5) {
                        g.world.set(x, y, z, l.n(7) as u8);
                    }
                }
            }
        }
        // flat x0 z0 x1 z1 y 方塊:鋪平,上面清空
        "flat" => {
            for x in l.n(1)..=l.n(3) {
                for z in l.n(2)..=l.n(4) {
                    for y in l.n(5) - 3..world::CH {
                        let b = if y == l.n(5) { l.n(6) as u8 } else if y < l.n(5) { block::DIRT } else { block::AIR };
                        g.world.set(x, y, z, b);
                    }
                }
            }
        }
        // notree x0 z0 x1 z1:只拿掉樹和草叢
        "notree" => {
            for x in l.n(1)..=l.n(3) {
                for z in l.n(2)..=l.n(4) {
                    for y in 1..world::CH {
                        let b = g.world.get(x, y, z);
                        if block::leafy(b) || block::trunk(b) || b == block::TALL || b == block::SUSUKI {
                            g.world.set(x, y, z, block::AIR);
                        }
                    }
                }
            }
        }
        // build 種類 x y z 轉向 [t0 t1 一次幾格灰塵]
        "build" => {
            let (x, z) = (l.n(2), l.n(4));
            let y = height(&g.world, l.s(3), x as f32, z as f32) as i32;
            let plan = build::build_plan(l.n(1) as usize, x, y, z, l.n(5) as u8);
            if l.w.len() > 7 {
                let (cx, cz) = ((plan.x0 + plan.x1) as f32 / 2.0, (plan.z0 + plan.z1) as f32 / 2.0);
                let mut cells = plan.cells;
                cells.sort_by(|a, b| {
                    let f = |c: &(i32, i32, i32, u8)| (c.1, ((c.0 as f32 - cx).atan2(c.2 as f32 - cz) * 1000.0) as i32);
                    f(a).cmp(&f(b))
                });
                cells.retain(|c| c.3 != block::AIR);
                d.builds.push(Build { cells, t0: l.f(6), t1: l.f(7), done: 0, dust: l.n(8) as u32 });
            } else {
                build::apply_plan(&mut g.world, &plan);
            }
        }
        "crop" => {
            let (x, z) = (l.f(1), l.f(3));
            let y = height(&g.world, l.s(2), x, z);
            g.world.set(x.floor() as i32, y.floor() as i32, z.floor() as i32, block::crop_id(l.n(4) as usize, l.n(5) as u8));
        }
        // ---- 特效 ----
        // puff x y z 顏色 幾顆 散開 往上 [glyph]
        "puff" => {
            let col = u32::from_str_radix(l.s(4).trim_start_matches("0x"), 16).unwrap_or(0xffffff);
            let p = [l.f(1), height(&g.world, l.s(2), l.f(1), l.f(3)), l.f(3)];
            let mut q = mobs::Puff::new(p, col, l.n(5) as u32, l.f(6), l.f(7));
            q.glyph = l.s(8) == "glyph";
            g.fx.puff(&q);
        }
        "ring" => {
            if let Some(n) = fx::RINGS.iter().find(|n| **n == l.s(1)) {
                let p = [l.f(2), height(&g.world, l.s(3), l.f(2), l.f(4)), l.f(4)];
                g.fx.ring(n, p);
            }
        }
        // ---- 畫面 ----
        "hud" => {
            d.hud = l.on(1);
            if d.hud {
                commands.entity(cam_e).insert(bevy::ui::IsDefaultUiCamera);
            } else {
                commands.entity(cam_e).remove::<bevy::ui::IsDefaultUiCamera>();
            }
        }
        "grab" => d.grab = l.on(1),
        // ---- 查東西 ----
        "ground" => println!("[trailer] 地面 {} {} = {}", l.f(1), l.f(2), ground(&g.world, l.f(1), l.f(2))),
        "where" => {
            println!("[trailer] 自己 {:?} yaw {:.1} tod {:.3} 天 {}", me.body.pos, me.yaw.to_degrees(), g.clock.tod, g.clock.day);
            for a in &g.story.arenas {
                println!("[trailer] 場地 {} {:?}", a.r, a.base());
            }
            println!("[trailer] 預定 {:?} 村子 {:?} 地城 {:?}", g.story.plan, g.story.villages, g.story.dungeons.iter().map(|q| q.e).collect::<Vec<_>>());
            for s in people::spots(&g.story, &g.npc_q) {
                println!("[trailer] 村民 {:.1} {:.1} {:.1}", s.x, s.y, s.z);
            }
        }
        // map x0 z0 x1 z1 檔名:從上面看的地圖(每格最上面的方塊和高度)
        "map" => {
            let mut s = String::new();
            for z in l.n(2)..=l.n(4) {
                for x in l.n(1)..=l.n(3) {
                    let mut y = world::CH - 1;
                    while y > 0 && g.world.get(x, y, z) == block::AIR {
                        y -= 1;
                    }
                    s += &format!("{},{} ", g.world.get(x, y, z), y);
                }
                s.push('\n');
            }
            let _ = std::fs::write(out_dir().join(l.s(5)), s);
        }
        // regions x0 z0 x1 z1 間隔 檔名:每個點是哪個地區、多高
        "regions" => {
            let mut s = String::new();
            let st = l.n(5).max(1);
            let mut z = l.n(2);
            while z <= l.n(4) {
                let mut x = l.n(1);
                while x <= l.n(3) {
                    s += &format!("{},{} ", g.terrain.0.region_at_world(x, z), g.terrain.0.height_g(x + terrain::OFF, z + terrain::OFF));
                    x += st;
                }
                s.push('\n');
                z += st;
            }
            let _ = std::fs::write(out_dir().join(l.s(6)), s);
        }
        "" => {}
        w => println!("[trailer] 看不懂:{w}"),
    }
}

/// 區塊都好了嗎(看得到的都畫好、沒有在排隊的)
fn settled(w: &World, ch: &Chunks, me: &Me) -> bool {
    if !ch.tasks.is_empty() {
        return false;
    }
    let c = chunks::chunk_of(me.body.pos);
    chunks::around().all(|(dx, dz)| {
        let cp = (c.0 + dx, c.1 + dz);
        w.chunks.contains_key(&cp) && (!chunks::in_view(dx, dz) || (ch.entities.contains_key(&cp) && !ch.pending.contains(&cp)))
    })
}

#[allow(clippy::too_many_arguments)]
fn drive(
    mut commands: Commands,
    mut d: ResMut<Dir>,
    mut g: Game,
    mut inv: ResMut<Inv>,
    me: Single<(Entity, &mut Me, &mut Projection)>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut precip: ResMut<weather::Precip>,
    sites: Res<sites::Sites>,
    mut exit: MessageWriter<AppExit>,
) {
    let (cam_e, mut me, _) = me.into_inner();
    let d = &mut *d;
    if d.stall {
        return;
    }
    // 上一格按的鍵放開
    for k in std::mem::take(&mut d.release) {
        keys.release(k);
    }
    if std::mem::take(&mut d.click) {
        mouse.release_all();
    }
    d.still = None;
    cursor.grab_mode = if d.grab { CursorGrabMode::Locked } else { CursorGrabMode::None };
    // ---- 走到哪了 ----
    if let St::Rec { end } = d.st {
        d.t += d.dt;
        if d.t >= end - 1e-4 {
            println!("[trailer] {} 錄完 {} 格,停了 {} 次,{:.1} 秒", d.clip, d.frames, d.stalls, d.t_start.elapsed().as_secs_f32());
            d.st = St::Run;
            d.ev.clear();
            d.ev_i = 0;
            d.log = None;
        }
    }
    if let St::Wait(n) = d.st {
        d.st = if n == 0 { St::Run } else { St::Wait(n - 1) };
    }
    if let St::Ready(n, left) = d.st {
        let ok = me.ready && sites.idle && settled(&g.world, &g.chunks, &me);
        let n = if ok { n + 1 } else { 0 };
        if left % 600 == 0 {
            println!("[trailer] 等區塊…… {:.0}%", title::progress(&g.world, &g.chunks, &sites, chunks::chunk_of(me.body.pos)) * 100.0);
        }
        d.st = if n >= 12 { St::Run } else { St::Ready(n, left.wrapping_add(1)) };
    }
    while d.st == St::Run {
        let Some(l) = d.lines.pop_front() else {
            d.st = St::Quit;
            break;
        };
        match l.s(0) {
            "wait" => d.st = St::Wait(l.n(1).max(1) as u32),
            "ready" => d.st = St::Ready(0, 1),
            "still" => {
                d.still = Some(l.s(1).into());
                d.st = St::Wait(0);
            }
            // reset:清掉鏡頭和軌道
            "reset" => {
                d.cam.clear();
                d.cam_mode = Cam::Game;
                d.ease = (false, false);
                d.look.clear();
                d.path.clear();
                d.path_yaw = None;
                d.path_tilt = 0.0;
                d.aim = None;
                d.tod.clear();
                d.over.clear();
                d.builds.clear();
                d.ev.clear();
                d.hand = (0.0, 1.0);
                d.kick.0 = -9.0;
                d.lag.2 = 0.0;
                d.actors.clear();
                g.net.wipe_players();
                // 拿掉的人要等下一格才真的拿掉,新來的才不會一起被清掉
                d.st = St::Wait(1);
            }
            // rec 名字 幾秒 [先跑幾秒]
            "rec" => {
                d.clip = l.s(1).into();
                d.t = -l.f(3);
                d.st = St::Rec { end: l.f(2) };
                d.ev.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
                d.ev_i = 0;
                d.frames = 0;
                d.stalls = 0;
                d.t_start = std::time::Instant::now();
                d.log = std::fs::File::create(out_dir().join(format!("{}.events.txt", d.clip))).ok();
                d.lag.0 = Vec3::splat(f32::NAN);
            }
            _ if l.t.is_some() => d.ev.push(l),
            _ => exec(&l, d, &mut g, &mut inv, &mut me, &mut commands, cam_e, &mut precip, &mut mouse, &mut keys),
        }
    }
    if d.st == St::Quit {
        let n = WRITTEN.load(Relaxed);
        if n == u64::MAX {
            exit.write(AppExit::Success);
        } else if n >= d.seq {
            let _ = d.tx.try_send(Msg::Quit);
        }
    }
    // ---- 到時間的事 ----
    if matches!(d.st, St::Rec { .. }) {
        while d.ev_i < d.ev.len() && d.ev[d.ev_i].t.unwrap() <= d.t + 1e-4 {
            let l = d.ev[d.ev_i].clone();
            d.ev_i += 1;
            exec(&l, d, &mut g, &mut inv, &mut me, &mut commands, cam_e, &mut precip, &mut mouse, &mut keys);
        }
    }
    let t = d.t;
    let rec = matches!(d.st, St::Rec { .. });
    // ---- 軌道 ----
    if !d.look.is_empty() {
        let v = spline(&d.look, t, (false, false));
        me.yaw = v[0].to_radians();
        me.pitch = v[1].to_radians();
    }
    if !d.path.is_empty() {
        let p = spline(&d.path, t, (false, false));
        me.body.pos = p;
        me.body.g = 0.0;
        (me.body.vx, me.body.vz) = (0.0, 0.0);
        let q = spline(&d.path, t + 0.05, (false, false));
        let o = spline(&d.path, t - 0.05, (false, false));
        let v = Vec3::from_array(q) - Vec3::from_array(o);
        match d.path_yaw {
            Some(y) => me.yaw = y.to_radians(),
            None if v.xz().length() > 1e-4 && d.look.is_empty() => {
                me.yaw = v.x.atan2(v.z) + std::f32::consts::PI;
                me.pitch = (v.y.atan2(v.xz().length()) * d.path_tilt).clamp(-1.2, 1.2);
            }
            _ => {}
        }
    }
    if let Some((id, dy, k)) = d.aim
        && let Some(q) = g.mob_q.iter().find(|m| m.id == id).map(|m| [m.x, m.y + dy, m.z])
    {
        let e = me.body.pos;
        let v = Vec3::new(q[0] - e[0], q[1] - e[1] - physics::EYE, q[2] - e[2]);
        let yaw = v.x.atan2(v.z) + std::f32::consts::PI;
        let pitch = v.y.atan2(v.xz().length()).clamp(-1.2, 1.2);
        let turn = (yaw - me.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        // 開錄前直接對準,錄的時候慢慢跟(像手在轉滑鼠)
        let a = if rec && t > -0.2 { 1.0 - (-k * d.dt).exp() } else { 1.0 };
        me.yaw += turn * a;
        me.pitch += (pitch - me.pitch) * a;
    }
    if !d.tod.is_empty() {
        let v = spline(&d.tod, t, (false, false))[0];
        g.clock.tod = v.rem_euclid(1.0);
    }
    if !d.over.is_empty() {
        g.clock.look.ov = spline(&d.over, t, (false, false))[0];
    }
    // 慢慢蓋
    if rec {
        for b in d.builds.iter_mut() {
            let k = ((t - b.t0) / (b.t1 - b.t0).max(1e-3)).clamp(0.0, 1.0);
            let want = (k * b.cells.len() as f32) as usize;
            let mut n = 0;
            while b.done < want {
                let (x, y, z, id) = b.cells[b.done];
                g.world.set(x, y, z, id);
                b.done += 1;
                if b.dust > 0 && n % b.dust == 0 {
                    g.fx.puff(&mobs::Puff::new([x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5], 0xebe1cd, 2, 0.8, 1.2));
                }
                n += 1;
            }
        }
    }
    // ---- 每格都擺好的 ----
    if d.noburn || !d.pins.is_empty() || !d.mpaths.is_empty() {
        let dt = d.dt;
        let noburn = d.noburn;
        let pins = &d.pins;
        let paths = &d.mpaths;
        for m in g.herd().list.iter_mut() {
            if let Some((p, w)) = paths.get(&m.id)
                && !p.is_empty()
            {
                let v = spline(p, t, (false, false));
                (m.x, m.y, m.z) = (v[0], v[1], v[2]);
                (m.vy, m.kx, m.kz) = (0.0, 0.0, 0.0);
                m.yw = v[3];
                m.ck = 99.0;
                m.sc = 99.0;
                m.moving = *w > 0.0 && t < p[p.len() - 1].0;
                m.ws += if m.moving { *w * dt } else { 0.0 };
            }
            if noburn {
                m.bn = 0.0;
            }
            if let Some(p) = pins.get(&m.id) {
                (m.x, m.y, m.z) = (p.p[0], p.p[1], p.p[2]);
                (m.vy, m.kx, m.kz) = (0.0, 0.0, 0.0);
                m.yw = p.yaw;
                m.ck = 99.0;
                m.sc = 99.0;
                m.moving = p.walk > 0.0;
                m.ws += p.walk * dt;
            }
        }
    }
    if d.inf {
        g.rpg.mp = g.rpg.max_mp() as f32;
        g.rpg.cd = [0.0; 16];
        g.health.hp = g.health.max;
        g.health.dead = false;
    }
    if inv.open {
        ui::set_open(&mut inv, &mut cursor, false);
        cursor.grab_mode = if d.grab { CursorGrabMode::Locked } else { CursorGrabMode::None };
    }
    g.tut.on = None;
    inv.show_hint("", 0.0);
    inv.toasts.clear();
    inv.notes.clear();
    let ids = &d.pet_ids;
    g.pets.pen().list.retain(|p| ids.contains(&p.id) || !p.wild);
    g.say.clear();
    g.rpg.news.clear();
    g.sfx.vol = 0.0;
    g.sfx.rain = false;
    // 霧、天空要先知道鏡頭在哪
    d.pose = pose(d, &me, &g);
    *EYE.lock().unwrap() = d.pose.map(|p| p.0);
}

/// 現在的鏡頭:位置、方向、視角(遊戲自己的鏡頭是 None)
fn pose(d: &Dir, me: &Me, g: &Game) -> Option<(Vec3, Quat, f32)> {
    if d.cam_mode == Cam::Game || d.cam.is_empty() {
        return None;
    }
    let ks: Vec<(f32, [f32; 8])> = d.cam.iter().map(|k| (k.t, k.v)).collect();
    let v = spline(&ks, d.t, d.ease);
    let (mut p, mut q) = (Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]));
    let base = |at: [f32; 3], a: Option<f32>| -> (Vec3, Quat) { (Vec3::from_array(at), a.map_or(Quat::IDENTITY, Quat::from_rotation_y)) };
    let b = match d.cam_mode {
        Cam::Free | Cam::Game => None,
        Cam::Rel => Some(base(me.body.pos, None)),
        Cam::Body => Some(base(me.body.pos, Some(me.yaw + std::f32::consts::PI))),
        Cam::Other(id) => g.player_q.iter().find(|(_, o)| o.id == id).map(|(_, o)| base(o.p, Some(o.a))),
        Cam::Mob(id) => g.mob_q.iter().find(|m| m.id == id).map(|m| base([m.x, m.y, m.z], Some(m.yw))),
    };
    if let Some((o, r)) = b {
        // 面向 +z 時,右邊是 −x
        let f = |v: Vec3| o + r * Vec3::new(-v.x, v.y, v.z);
        if matches!(d.cam_mode, Cam::Rel) {
            (p, q) = (o + p, o + q);
        } else {
            (p, q) = (f(p), f(q));
        }
    }
    let dir = (q - p).normalize_or(Vec3::NEG_Z);
    let mut rot = Transform::IDENTITY.looking_to(dir, Vec3::Y).rotation * Quat::from_rotation_z(v[7].to_radians());
    // 手持:幾個不同快慢的正弦疊起來;撞擊:很快地抖、慢慢停
    let t = d.t;
    let n = |a: f32, b: f32, c: f32| (t * a).sin() * 0.5 + (t * b + 1.3).sin() * 0.3 + (t * c + 2.1).sin() * 0.2;
    let (ha, hf) = d.hand;
    let mut e = Vec3::new(n(1.7 * hf, 3.1 * hf, 5.3 * hf), n(1.3 * hf, 2.7 * hf, 4.9 * hf), n(1.1 * hf, 2.3 * hf, 3.7 * hf) * 0.5) * ha.to_radians();
    let ks = t - d.kick.0;
    if (0.0..d.kick.2).contains(&ks) {
        let a = (1.0 - ks / d.kick.2).powi(2) * d.kick.1.to_radians();
        e += Vec3::new((ks * 71.0).sin(), (ks * 83.0 + 1.0).sin(), (ks * 59.0 + 2.0).sin() * 0.6) * a;
    }
    rot *= Quat::from_euler(EulerRot::YXZ, e.x, e.y, e.z);
    Some((p, rot, v[6]))
}

/// 鏡頭擺到定位(遊戲自己的鏡頭時不動);照路線走的時候,把自己放回路線上、填上真的速度(走路的動作看速度)
fn cam_set(mut d: ResMut<Dir>, mut q: Query<(&mut Transform, &mut Projection, &mut Me)>, g: Game) {
    let Ok((mut tf, mut pj, mut m)) = q.single_mut() else { return };
    if !d.path.is_empty() {
        let (a, b) = (spline(&d.path, d.t - 0.02, (false, false)), spline(&d.path, d.t + 0.02, (false, false)));
        m.body.pos = spline(&d.path, d.t, (false, false));
        (m.body.vx, m.body.vz) = ((b[0] - a[0]) / 0.04, (b[2] - a[2]) / 0.04);
    }
    let p = pose(&d, &m, &g);
    d.pose = p;
    let fov = p.map_or(45.0, |p| p.2).to_radians();
    if let Projection::Perspective(pp) = &mut *pj
        && (pp.fov - fov).abs() > 1e-6
    {
        pp.fov = fov;
    }
    if let Some((p, r, _)) = p {
        tf.translation = p;
        tf.rotation = r;
    }
}

/// 一起玩的人照路線走
fn walkers(d: Res<Dir>, mut q: Query<&mut mp::Other>) {
    for mut o in &mut q {
        let Some(a) = d.actors.get(&o.id) else { continue };
        if a.path.is_empty() {
            continue;
        }
        let p = spline(&a.path, d.t, (false, false));
        let (n, b) = (spline(&a.path, d.t + 0.05, (false, false)), spline(&a.path, d.t - 0.05, (false, false)));
        let v = Vec3::from_array(n) - Vec3::from_array(b);
        let yaw = a.yaw.unwrap_or_else(|| if v.xz().length() > 1e-4 { v.x.atan2(v.z) } else { o.a });
        if a.walk {
            // 走路:自己算步伐
            let sp = v.xz().length() / 0.1;
            o.amp = (sp / 4.0).min(1.0);
            o.t += sp * d.dt * 2.2;
        }
        let look = o.b;
        o.steer(p, yaw, look);
        o.p = p;
        o.a = yaw;
    }
}

/// 動物照路線走(牠們自己的 AI 走完之後再擺回路線上)
fn pet_walkers(d: Res<Dir>, mut g: Game) {
    if d.ppaths.is_empty() || d.stall {
        return;
    }
    let mut pen = g.pets.pen();
    for (i, (path, walk)) in &d.ppaths {
        let Some(p) = d.pet_ids.get(*i).and_then(|id| pen.list.iter_mut().find(|p| p.id == *id)) else { continue };
        let (a, b) = (spline(path, d.t - 0.02, (false, false)), spline(path, d.t + 0.02, (false, false)));
        let v = spline(path, d.t, (false, false));
        (p.x, p.y, p.z) = (v[0], v[1], v[2]);
        let (vx, vz) = (b[0] - a[0], b[2] - a[2]);
        if vx.hypot(vz) > 1e-4 {
            p.a = vx.atan2(vz);
            p.amp = 1.0;
            p.t += walk * d.dt;
        } else {
            p.amp = 0.0;
        }
        (p.rest, p.mood, p.vy) = (0.0, 0, 0.0);
    }
}

/// 遊戲這一刻會發出什麼聲音,記下來(配樂時對時間用)
fn log_sounds(mut d: ResMut<Dir>, mut sfx: ResMut<sfx::Sfx>, ear: Single<&GlobalTransform, With<Me>>) {
    let t = d.t;
    let e = ear.translation();
    for (n, p) in sfx.drain_names() {
        if let Some(f) = d.log.as_mut() {
            let _ = writeln!(f, "{t:.3} {n} {:.1}", p.map_or(0.0, |p| p.distance(e)));
        }
    }
}

/// 這一格要錄就拍下來;區塊還沒好就停住時間等
fn capture(mut commands: Commands, mut d: ResMut<Dir>, w: Res<World>, ch: Res<Chunks>, me: Single<&Me>, mut step: ResMut<TimeUpdateStrategy>) {
    let d = &mut *d;
    let rec = matches!(d.st, St::Rec { .. }) && d.t > -1e-4;
    let want = if let Some(n) = &d.still { Some((n.clone(), true)) } else if rec { Some((d.clip.clone(), false)) } else { None };
    d.stall = want.is_some() && !settled(&w, &ch, &me);
    *step = TimeUpdateStrategy::ManualDuration(if d.stall { Duration::ZERO } else { Duration::from_secs_f64(d.dt as f64) });
    if d.stall {
        d.stalls += 1;
        return;
    }
    let Some((clip, still)) = want else { return };
    let seq = d.seq;
    d.seq += 1;
    d.frames += 1;
    let tx = d.tx.clone();
    commands.spawn(Screenshot(d.target.clone())).observe(move |ev: On<ScreenshotCaptured>| {
        let data = ev.image.data.clone().unwrap_or_default();
        let _ = tx.send(Msg::Frame(seq, Frame { clip: clip.clone(), still, data }));
    });
}
