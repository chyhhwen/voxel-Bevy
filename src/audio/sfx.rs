//! 聲音放進遊戲:開始時把每種聲音彈好放著(sound.rs 的譜),
//! 遊戲裡發生事情就排進 Sfx,這裡負責播:有位置的聽得出遠近、左右,
//! 同一種聲音太密就跳過,同時最多 MAX 個。下雨時一直播雨聲。

use crate::sound::{self, Piano, Snd};
use bevy::audio::{AddAudioSource, AudioSink, AudioSinkPlayback, ChannelCount, Decodable, PlaybackMode, SampleRate, Source, SpatialScale, Volume};
use bevy::prelude::*;
use std::sync::Arc;
use std::time::Duration;

/// 同時最多幾個聲音
const MAX: usize = 24;
/// 多遠以外聽不到(格)
const FAR: f32 = 40.0;
/// 幾格以內是最大聲(再遠照距離平方變小)
const NEAR: f32 = 5.0;

/// 彈好的一段聲音(單聲道 44.1k)
#[derive(Asset, TypePath)]
pub struct Pcm(pub Arc<[f32]>);

pub struct PcmIter {
    d: Arc<[f32]>,
    i: usize,
}

impl Iterator for PcmIter {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let x = self.d.get(self.i).copied();
        self.i += 1;
        x
    }
}

impl Source for PcmIter {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(sound::SR as u32).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f32(self.d.len() as f32 / sound::SR))
    }
}

impl Decodable for Pcm {
    type Decoder = PcmIter;
    fn decoder(&self) -> PcmIter {
        PcmIter { d: self.0.clone(), i: 0 }
    }
}

/// 每種聲音的幾個版本
#[derive(Resource)]
pub struct Bank(Vec<Vec<Handle<Pcm>>>);

/// 要播的聲音。遊戲裡哪裡發生事情就 play / at
#[derive(Resource)]
pub struct Sfx {
    /// 什麼聲音、從哪裡、第幾個版本(None:隨便挑一個)
    q: Vec<(Snd, Option<Vec3>, Option<usize>)>,
    /// 音量 0..1(設定頁調)
    pub vol: f32,
    /// 正在下雨(播雨聲)
    pub rain: bool,
    /// 雨聲多大(0..1):在屋簷下、洞裡變小,雷雨大一點
    pub rain_k: f32,
    /// 黃泉低鳴多大(0..1):離大廳越近越大
    pub hum: f32,
    rng: u32,
    /// 每種聲音上次什麼時候播的
    last: Vec<f32>,
    /// 音量存在哪個資料夾(沒有就不存:測試用)
    dir: Option<std::path::PathBuf>,
}

/// 音量分幾格(0 是靜音)
pub const VOL_MAX: i32 = 10;

impl Default for Sfx {
    fn default() -> Self {
        Sfx { q: Vec::new(), vol: 0.8, rain: false, rain_k: 0.0, hum: 0.0, rng: 0x51f1_5eed, last: vec![-9.0; Snd::ALL.len()], dir: None }
    }
}

impl Sfx {
    /// 設定頁調過的音量(0–10 格,存在 volume.txt,換世界也不變);之後也存在這個資料夾
    pub fn load_vol(&mut self, dir: &std::path::Path) {
        self.dir = Some(dir.into());
        if let Some(v) = crate::save::load_text(dir, "volume.txt").and_then(|t| t.trim().parse::<i32>().ok()) {
            self.vol = v.clamp(0, VOL_MAX) as f32 / VOL_MAX as f32;
        }
    }
    /// 音量在第幾格
    pub fn vol_step(&self) -> i32 {
        (self.vol * VOL_MAX as f32).round() as i32
    }
    pub fn save_vol(&self) {
        if let Some(dir) = &self.dir {
            crate::save::text_later(dir, "volume.txt", self.vol_step().to_string());
        }
    }
    /// 自己的聲音(不分左右)
    pub fn play(&mut self, s: Snd) {
        self.q.push((s, None, None));
    }
    /// 從某個位置傳來
    pub fn at(&mut self, s: Snd, p: [f32; 3]) {
        self.q.push((s, Some(Vec3::from_array(p)), None));
    }
    /// 指定第 v 個版本(Boss 出場:每一隻一個)
    pub fn play_v(&mut self, s: Snd, v: usize) {
        self.q.push((s, None, Some(v)));
    }
    fn f(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }
}

#[derive(Component)]
struct Playing;
/// 一直重複播的那幾種(下雨、黃泉低鳴)
#[derive(Component)]
struct Looping(Snd);

pub fn plugin(app: &mut App) {
    app.add_audio_source::<Pcm>().init_resource::<Sfx>().add_systems(Startup, (setup, load_vol)).init_resource::<crate::tune::Tune>().add_systems(PostUpdate, (watch, crate::tune::tick)).add_systems(Last, play);
}

/// 開始時把全部聲音彈好(有錄音用錄音,沒有用算出來的鋼琴)
fn setup(mut commands: Commands, mut pcm: ResMut<Assets<Pcm>>) {
    let piano = Piano::best();
    let bank = Snd::ALL
        .iter()
        .map(|&s| (0..sound::variants(s)).map(|v| pcm.add(Pcm(piano.sound(s, v).into()))).collect())
        .collect();
    commands.insert_resource(Bank(bank));
}

fn load_vol(mut sfx: ResMut<Sfx>) {
    sfx.load_vol(std::path::Path::new("saves"));
}

/// VOXEL_SFX_LOG:把播的每個聲音印出來(沒有喇叭的機器上檢查用)
fn log_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VOXEL_SFX_LOG").is_some())
}

/// 同一種聲音最少隔多久(太密就跳過,例如一群怪物同時被打)
fn gap(s: Snd) -> f32 {
    match s {
        Snd::StepSoft | Snd::StepHard => 0.12,
        Snd::Click => 0.04,
        _ => 0.06,
    }
}

#[allow(clippy::too_many_arguments)]
fn play(
    mut commands: Commands,
    time: Res<Time>,
    mut sfx: ResMut<Sfx>,
    bank: Option<Res<Bank>>,
    ear: Query<&GlobalTransform, With<SpatialListener>>,
    playing: Query<(), With<Playing>>,
    mut loops: Query<(Entity, &Looping, Option<&mut AudioSink>)>,
) {
    let Some(bank) = bank else { return };
    let now = time.elapsed_secs();
    let ear = ear.iter().next().map(|t| t.translation());
    let mut n = playing.iter().count();
    let q = std::mem::take(&mut sfx.q);
    for (s, p, v) in q {
        let i = s as usize;
        if n >= MAX || now - sfx.last[i] < gap(s) {
            continue;
        }
        if let (Some(p), Some(e)) = (p, ear)
            && p.distance(e) > FAR
        {
            continue;
        }
        sfx.last[i] = now;
        if log_on() {
            info!("聲音 {} {:?}", s.name(), p.zip(ear).map(|(p, e)| p.distance(e).round()));
        }
        let vs = &bank.0[i];
        let h = vs[v.unwrap_or((sfx.f() * vs.len() as f32) as usize).min(vs.len() - 1)].clone();
        // 每次音高差一點點,聽起來不會一模一樣
        let speed = 1.0 + (sfx.f() - 0.5) * 0.03;
        let settings = PlaybackSettings {
            mode: PlaybackMode::Despawn,
            volume: Volume::Linear(sfx.vol),
            speed,
            spatial: p.is_some(),
            spatial_scale: Some(SpatialScale::new(1.0 / NEAR)),
            ..default()
        };
        commands.spawn((AudioPlayer::<Pcm>(h), settings, Transform::from_translation(p.unwrap_or_default()), Playing));
        n += 1;
    }
    // 下雨、黃泉低鳴:一直播,停了就拿掉;音量跟著設定
    for (s, k) in [(Snd::Rain, if sfx.rain { sfx.rain_k } else { 0.0 }), (Snd::Hum, sfx.hum)] {
        let vol = Volume::Linear(sfx.vol * k);
        let on = k > 0.0 && sfx.vol > 0.0;
        match (on, loops.iter_mut().find(|l| l.1.0 == s)) {
            (true, None) => {
                if log_on() {
                    info!("聲音 {} 開始", s.name());
                }
                let h = bank.0[s as usize][0].clone();
                commands.spawn((AudioPlayer::<Pcm>(h), PlaybackSettings { mode: PlaybackMode::Loop, volume: vol, ..default() }, Looping(s)));
            }
            (false, Some((e, ..))) => {
                if log_on() {
                    info!("聲音 {} 停", s.name());
                }
                commands.entity(e).despawn();
            }
            (true, Some((_, _, Some(mut sink)))) => sink.set_volume(vol),
            _ => {}
        }
    }
}

/// 野生動物、寵物的叫聲(PETS 的順序)
pub fn voice(s: usize) -> Snd {
    use Snd::*;
    [Bark, Meow, Cluck, Moo, Squeak, Oink, Quack, Buzz, Squeak, Squeak, Hoot, Squawk, Dragon].get(s).copied().unwrap_or(Squeak)
}

/// 腳下是軟的(草、泥土、沙、雪、葉子、榻榻米)還是硬的
pub fn soft_ground(b: u8) -> bool {
    use crate::block::*;
    leafy(b) || matches!(b, SAND | DIRT | GRASS | TALL | SUSUKI | SNOWB | TATAMI | GRAVEL) || is_farm(b)
}

/// 挖掉方塊 b 的聲音
pub fn break_snd(b: u8) -> Snd {
    use crate::block::*;
    use crate::items::{self, Tool};
    match b {
        GLASS | ICE | SHOJI | LANTERN => Snd::BreakGlass,
        _ => match items::of_block(b).tl {
            Some(Tool::Axe) => Snd::BreakWood,
            Some(Tool::Pick) => Snd::BreakStone,
            _ => Snd::BreakSoft,
        },
    }
}

/// 黃泉低鳴多大:0 以下離大廳 75 格開始聽得到,走到 20 格內最大聲
pub fn hum_at(p: [f32; 3], hall: [i32; 2]) -> f32 {
    if p[1] >= 0.0 {
        return 0.0;
    }
    let at = Vec3::new(hall[0] as f32, crate::world::Y0 as f32 + 5.0, hall[1] as f32);
    ((75.0 - at.distance(Vec3::from_array(p))) / 55.0).clamp(0.0, 1.0)
}

/// 上一幀看到的樣子(跟這一幀比,有變就發聲)
#[derive(Default)]
pub struct Seen {
    on: bool,
    hp: i32,
    dead: bool,
    coins: u32,
    lv: i32,
    quest: usize,
    open: bool,
    talk: bool,
    pos: [f32; 3],
    ground: bool,
    g: f32,
    wet: bool,
    walk: f32,
    /// 幾秒後滴一滴水(只有 0 以下)
    drip: f32,
    mobs: std::collections::HashMap<u32, (f32, f32, f32)>,
    arrows: std::collections::HashMap<u32, [f32; 3]>,
    /// 動物:野不野、哪天餵過、哪天摸過、幾秒後叫一聲
    pets: std::collections::HashMap<u32, (bool, u32, u32, f32)>,
}

/// 看遊戲的狀態有沒有變:受傷、走路、落地、錢、升級、任務、怪物被打、射箭、動物叫……
/// 連線的客人那邊也照樣有聲音(看的是畫面同步過來的狀態)
#[allow(clippy::type_complexity)]
pub fn watch(
    time: Res<Time>,
    mut sfx: ResMut<Sfx>,
    mut seen: Local<Seen>,
    (health, wallet, rpg, quests, inv, world, terrain, mouse): (
        Res<crate::mobs::Health>,
        Res<crate::Wallet>,
        Res<crate::rpg::Rpg>,
        Res<crate::village::Quests>,
        Res<crate::Inv>,
        Res<crate::World>,
        Res<crate::Terrain>,
        Res<ButtonInput<MouseButton>>,
    ),
    me: Single<&crate::Me>,
    (mob_q, dying_q, arrow_q, pet_q): (
        Query<&crate::mobs::Mob>,
        Query<&Transform, Added<crate::mobview::Dying>>,
        Query<&crate::mobs::Arrow>,
        Query<&crate::pets::Pet>,
    ),
) {
    let dt = time.delta_secs().min(0.1);
    let s = &mut *seen;
    let b = &me.body;
    let quest = quests.list.iter().map(|q| q.step).sum::<usize>() + quests.ch as usize;
    let talk = inv.open && matches!(inv.page, crate::jobs::Page::Talk(_));
    let wet = crate::physics::in_water(&world, b);
    if !s.on || !me.ready {
        // 第一幀(或還在載入):只記下來,不發聲
        *s = Seen { on: me.ready, hp: health.hp, dead: health.dead, coins: wallet.coins, lv: rpg.lv, quest, open: inv.open, talk, pos: b.pos, ground: b.on_ground, wet, ..default() };
        return;
    }
    // ---- 自己 ----
    if health.dead && !s.dead {
        sfx.play(Snd::Down);
    } else if health.hp < s.hp && !health.dead {
        sfx.play(Snd::Hurt);
    }
    let (dx, dz) = (b.pos[0] - s.pos[0], b.pos[2] - s.pos[2]);
    if b.on_ground && !b.flying && !wet {
        if !s.ground && s.g < -12.0 {
            sfx.play(Snd::Land);
        }
        s.walk += (dx * dx + dz * dz).sqrt().min(1.0);
        if s.walk > 2.2 {
            s.walk = 0.0;
            let f = |v: f32| v.floor() as i32;
            let under = world.get(f(b.pos[0]), f(b.pos[1] - 0.05), f(b.pos[2]));
            sfx.play(if soft_ground(under) { Snd::StepSoft } else { Snd::StepHard });
        }
    } else {
        s.walk = 1.6; // 一落地很快就有第一步
    }
    if wet && !s.wet && s.g < -4.0 {
        sfx.play(Snd::Splash);
    }
    if wallet.coins != s.coins {
        sfx.play(Snd::Coin);
    }
    if rpg.lv > s.lv {
        sfx.play(Snd::LevelUp);
    }
    if quest > s.quest {
        sfx.play(Snd::Chime);
    }
    // ---- 地底:滴水、黃泉低鳴 ----
    let hum = if b.pos[1] < 0.0 { terrain.0.yomi().map_or(0.0, |y| hum_at(b.pos, y.hall)) } else { 0.0 };
    // 慢慢變大變小(傳送、重生時也不會突然斷掉)
    let step = (hum - sfx.hum).clamp(-dt * 0.5, dt * 0.5);
    sfx.hum += step;
    if b.pos[1] < 0.0 {
        s.drip -= dt;
        if s.drip <= 0.0 {
            let (a, r) = (sfx.f() * std::f32::consts::TAU, 4.0 + sfx.f() * 8.0);
            let up = sfx.f() * 4.0;
            sfx.at(Snd::Drip, [b.pos[0] + a.cos() * r, b.pos[1] + up, b.pos[2] + a.sin() * r]);
            s.drip = 2.0 + sfx.f() * 7.0;
        }
    }
    // ---- 介面 ----
    if talk && !s.talk {
        sfx.play(Snd::Talk);
    } else if inv.open != s.open || (inv.open && mouse.just_released(MouseButton::Left)) {
        sfx.play(Snd::Click);
    }
    // ---- 怪物:被打、Boss 吼、出手 ----
    let mut mobs = std::collections::HashMap::with_capacity(s.mobs.len());
    for m in &mob_q {
        let p = [m.x, m.y + 1.0, m.z];
        if let Some(&(ht, rr, at)) = s.mobs.get(&m.id) {
            if m.ht > ht + 0.01 {
                sfx.at(Snd::MobHurt, p);
            }
            if m.rr > 0.0 && rr <= 0.0 {
                sfx.at(Snd::BossRoar, p);
            } else if m.at > at + 0.01 && m.kind().boss.is_none() && sfx.f() < 0.5 {
                sfx.at(Snd::MobGrowl, p);
            }
        }
        mobs.insert(m.id, (m.ht, m.rr, m.at));
    }
    s.mobs = mobs;
    for tf in &dying_q {
        sfx.at(Snd::MobDie, tf.translation.to_array());
    }
    // ---- 箭、火球:射出去、打到 ----
    let mut arrows = std::collections::HashMap::with_capacity(s.arrows.len());
    for a in &arrow_q {
        let p = [a.x, a.y, a.z];
        if !s.arrows.contains_key(&a.id) {
            sfx.at(if matches!(a.k, 1 | 2 | 4) { Snd::Cast } else { Snd::Bow }, p);
        }
        arrows.insert(a.id, p);
    }
    for (id, p) in &s.arrows {
        if !arrows.contains_key(id) {
            sfx.at(Snd::ArrowHit, *p);
        }
    }
    s.arrows = arrows;
    // ---- 動物:馴服了、餵了摸了會叫,附近的偶爾叫一聲 ----
    let mut pets = std::collections::HashMap::with_capacity(s.pets.len());
    for p in &pet_q {
        let at = [p.x, p.y + 0.5, p.z];
        let near = (p.x - b.pos[0]).powi(2) + (p.z - b.pos[2]).powi(2) < 18.0 * 18.0;
        let mut t = match s.pets.get(&p.id) {
            Some(&(wild, fed, pat, t)) => {
                if wild && !p.wild {
                    sfx.at(Snd::Tame, at);
                } else if p.fed != fed || p.pat != pat {
                    sfx.at(voice(p.s), at);
                }
                t - dt
            }
            None => 4.0 + sfx.f() * 20.0,
        };
        if t <= 0.0 {
            if near {
                sfx.at(voice(p.s), at);
            }
            t = 12.0 + sfx.f() * 25.0;
        }
        pets.insert(p.id, (p.wild, p.fed, p.pat, t));
    }
    s.pets = pets;
    s.hp = health.hp;
    s.dead = health.dead;
    s.coins = wallet.coins;
    s.lv = rpg.lv;
    s.quest = quest;
    s.open = inv.open;
    s.talk = talk;
    s.pos = b.pos;
    s.ground = b.on_ground;
    s.g = b.g;
    s.wet = wet;
}
