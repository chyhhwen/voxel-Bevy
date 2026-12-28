//! Boss 戰的音樂:每一隻一首循環的鋼琴曲,半血發怒之後換成快一點、厚一點的那版。
//! 牠一出場就在背景排好(一首大約 5 MB,打完就丟掉),所以不放在 `Snd` 裡。

use crate::sfx::{Pcm, Sfx};
use crate::sound::{C1, Hit, Piano, ROOT, SR, h, miyako};
use bevy::audio::{AudioSink, AudioSinkPlayback, PlaybackMode, Volume};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

/// 一首曲子。時間的單位是一格(`step` 秒),一小節 `bass.len()` 格;主旋律 a、b 各四小節,排成 a a' b a'
struct Song {
    step: f32,
    /// 一小節的低音:離這小節的根音幾個半音,X 是休息
    bass: &'static [i32],
    /// 一小節的太鼓(最低的音一起敲):多大力(0..9),0 是休息
    drum: &'static [u8],
    /// 主旋律:第幾格、幾格長、都節音階的第幾個音
    a: &'static [(i32, i32, i32)],
    b: &'static [(i32, i32, i32)],
    /// 主旋律比最低的 C 高幾個半音
    high: i32,
    /// 伴奏:0 沒有、1 每小節一組往上爬的分散和弦、2 晚一點、高八度跟著學主旋律(影子)
    extra: u8,
}
const X: i32 = 99;

/// 順序:五個地區、黃泉、影子、折翼、吞燈、暗核
const SONGS: [Song; 10] = [
    // 大唐傘:蹦蹦跳跳的六八拍
    Song {
        step: 0.115,
        bass: &[0, X, 12, X, 12, X, 7, X, 12, X, 12, X],
        drum: &[8, 0, 0, 0, 3, 0, 6, 0, 0, 3, 3, 0],
        a: &[(0, 3, 5), (3, 2, 4), (5, 1, 5), (6, 4, 7), (10, 2, 6), (12, 3, 5), (15, 3, 3), (18, 6, 4), (24, 3, 3), (27, 2, 2), (29, 1, 3), (30, 4, 4), (34, 2, 3), (36, 3, 2), (39, 3, 1), (42, 6, 0)],
        b: &[(0, 2, 7), (2, 2, 8), (4, 2, 7), (6, 6, 5), (12, 2, 6), (14, 2, 7), (16, 2, 6), (18, 6, 4), (24, 2, 5), (26, 2, 6), (28, 2, 5), (30, 3, 3), (33, 3, 4), (36, 4, 2), (40, 2, 3), (42, 6, 1)],
        high: 36,
        extra: 0,
    },
    // 大天狗:急風一樣的十六分音符
    Song {
        step: 0.1,
        bass: &[0, X, 0, 0, 12, X, 0, 0, 7, X, 0, 0, 12, X, 7, X],
        drum: &[9, 0, 0, 0, 5, 0, 0, 3, 7, 0, 0, 3, 5, 0, 4, 0],
        a: &[
            (0, 6, 3), (6, 1, 4), (7, 1, 5), (8, 8, 7), (16, 1, 8), (17, 1, 7), (18, 1, 6), (19, 1, 5), (20, 4, 6), (24, 8, 4),
            (32, 6, 3), (38, 1, 4), (39, 1, 5), (40, 6, 8), (46, 2, 7), (48, 1, 7), (49, 1, 6), (50, 1, 5), (51, 1, 4), (52, 4, 3), (56, 8, 1),
        ],
        b: &[
            (0, 2, 5), (2, 2, 8), (4, 2, 7), (6, 2, 8), (8, 8, 10), (16, 2, 9), (18, 2, 8), (20, 2, 7), (22, 2, 6), (24, 8, 7),
            (32, 2, 5), (34, 2, 6), (36, 2, 7), (38, 2, 8), (40, 4, 9), (44, 4, 7), (48, 4, 6), (52, 4, 4), (56, 8, 3),
        ],
        high: 24,
        extra: 0,
    },
    // 土蜘蛛:五拍,小二度爬來爬去
    Song {
        step: 0.14,
        bass: &[0, 1, 0, X, 12, 0, 1, X, 13, 12],
        drum: &[8, 0, 0, 4, 0, 6, 0, 0, 4, 0],
        a: &[(0, 3, 5), (3, 2, 6), (5, 5, 5), (10, 3, 3), (13, 2, 4), (15, 5, 1), (20, 3, 5), (23, 2, 6), (25, 3, 7), (28, 2, 6), (30, 5, 4), (35, 5, 3)],
        b: &[(0, 1, 8), (1, 1, 9), (2, 3, 8), (5, 1, 6), (6, 1, 5), (7, 3, 6), (10, 1, 7), (11, 1, 8), (12, 3, 6), (15, 5, 4), (20, 2, 3), (22, 3, 4), (25, 2, 5), (27, 3, 6), (30, 5, 7), (35, 5, 6)],
        high: 24,
        extra: 0,
    },
    // 輪入道:低音一直滾,主旋律是一聲一聲的吼
    Song {
        step: 0.105,
        bass: &[0, 7, 12, 7, 0, 7, 12, 7, 0, 7, 13, 7, 0, 7, 12, 7],
        drum: &[9, 0, 0, 0, 7, 0, 0, 0, 9, 0, 0, 4, 7, 0, 4, 0],
        a: &[(0, 6, 0), (6, 2, 1), (8, 8, 2), (16, 6, 3), (22, 2, 2), (24, 8, 1), (32, 6, 0), (38, 2, 2), (40, 4, 3), (44, 4, 4), (48, 12, 3), (60, 4, 1)],
        b: &[(0, 4, 5), (4, 4, 4), (8, 4, 5), (12, 4, 7), (16, 8, 6), (24, 8, 4), (32, 4, 3), (36, 4, 4), (40, 4, 5), (44, 4, 6), (48, 8, 4), (56, 8, 3)],
        high: 36,
        extra: 0,
    },
    // 雪女:三拍子,高音像雪一直落下來
    Song {
        step: 0.15,
        bass: &[0, X, X, X, 7, X, X, X, 12, X, X, X],
        drum: &[5, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0],
        a: &[(0, 8, 5), (8, 4, 4), (12, 10, 3), (22, 2, 4), (24, 6, 5), (30, 2, 6), (32, 4, 5), (36, 12, 3)],
        b: &[(0, 6, 7), (6, 2, 8), (8, 4, 7), (12, 8, 6), (20, 4, 5), (24, 6, 4), (30, 2, 5), (32, 4, 6), (36, 6, 4), (42, 6, 3)],
        high: 24,
        extra: 1,
    },
    // 餓者髑髏:慢慢踩過來,一步一聲
    Song {
        step: 0.13,
        bass: &[0, X, X, X, X, X, 0, X, 1, X, X, X, 0, X, X, X],
        drum: &[9, 0, 0, 0, 0, 0, 5, 0, 9, 0, 0, 0, 0, 0, 4, 4],
        a: &[(0, 8, 0), (8, 8, 1), (16, 6, 3), (22, 2, 2), (24, 8, 1), (32, 8, 3), (40, 8, 4), (48, 6, 5), (54, 2, 4), (56, 8, 3)],
        b: &[(0, 4, 5), (4, 4, 6), (8, 8, 5), (16, 4, 4), (20, 4, 3), (24, 8, 4), (32, 4, 5), (36, 4, 6), (40, 8, 7), (48, 8, 6), (56, 8, 3)],
        high: 36,
        extra: 0,
    },
    // 影子:同一句話,晚一點又聽見一次
    Song {
        step: 0.115,
        bass: &[0, X, 7, X, 12, X, 7, X, 0, X, 7, X, 13, X, 7, X],
        drum: &[8, 0, 0, 0, 4, 0, 0, 0, 7, 0, 3, 0, 4, 0, 0, 3],
        a: &[(0, 4, 0), (4, 4, 2), (8, 6, 3), (16, 4, 4), (20, 4, 3), (24, 6, 1), (32, 4, 0), (36, 4, 2), (40, 6, 5), (48, 4, 4), (52, 4, 2), (56, 6, 3)],
        b: &[(0, 4, 5), (4, 4, 7), (8, 6, 6), (16, 4, 5), (20, 4, 4), (24, 6, 3), (32, 4, 5), (36, 4, 6), (40, 6, 8), (48, 4, 7), (52, 4, 4), (56, 6, 3)],
        high: 36,
        extra: 2,
    },
    // 折翼:影子那句話倒過來唱,底下一直走路的腳步聲
    Song {
        step: 0.12,
        bass: &[0, X, X, X, 12, X, X, X, 1, X, X, X, 12, X, 7, X],
        drum: &[7, 0, 0, 0, 5, 0, 0, 0, 7, 0, 0, 0, 5, 0, 0, 3],
        a: &[(0, 6, 5), (6, 2, 4), (8, 6, 3), (16, 6, 2), (22, 2, 3), (24, 7, 1), (32, 6, 5), (38, 2, 6), (40, 6, 7), (48, 4, 6), (52, 4, 4), (56, 8, 3)],
        b: &[(0, 4, 8), (4, 4, 7), (8, 4, 6), (12, 4, 5), (16, 6, 7), (22, 2, 6), (24, 8, 4), (32, 4, 5), (36, 4, 4), (40, 4, 3), (44, 4, 1), (48, 8, 2), (56, 8, 0)],
        high: 36,
        extra: 1,
    },
    // 吞燈:很慢很重的低音,上面是搖籃曲
    Song {
        step: 0.15,
        bass: &[0, X, 0, X, X, X, 7, X, 0, X, 0, X, 13, X, 12, X],
        drum: &[8, 0, 0, 3, 0, 0, 6, 0, 8, 0, 0, 3, 0, 6, 0, 4],
        a: &[(0, 4, 7), (4, 4, 5), (8, 6, 4), (14, 2, 5), (16, 8, 2), (24, 8, 3), (32, 4, 7), (36, 4, 8), (40, 6, 7), (46, 2, 5), (48, 16, 4)],
        b: &[(0, 6, 10), (6, 2, 9), (8, 8, 7), (16, 6, 9), (22, 2, 8), (24, 8, 5), (32, 6, 7), (38, 2, 5), (40, 8, 4), (48, 8, 2), (56, 8, 0)],
        high: 36,
        extra: 2,
    },
    // 暗核:結局那段旋律(sound::home)困在小調裡,底下是跑起來的低音
    Song {
        step: 0.105,
        bass: &[0, 12, 0, 7, 0, 12, 1, 0, 0, 12, 0, 7, 13, 12, 8, 7],
        drum: &[9, 0, 3, 5, 0, 3, 7, 0, 9, 0, 3, 5, 0, 7, 5, 7],
        a: &[(0, 8, 5), (8, 6, 7), (14, 2, 8), (16, 8, 7), (24, 8, 4), (32, 6, 5), (38, 4, 7), (42, 6, 10), (48, 12, 8), (60, 4, 7)],
        b: &[(0, 8, 10), (8, 4, 9), (12, 4, 10), (16, 8, 11), (24, 8, 7), (32, 6, 8), (38, 4, 10), (42, 6, 12), (48, 16, 10)],
        high: 36,
        extra: 1,
    },
];
/// 四小節的根音(半音):一直回到主音;b 那一句換個地方站
const PATH: [[i32; 4]; 2] = [[0, 0, -4, -5], [5, 5, 1, -5]];

/// 對到弗里吉亞音階(都節音階多兩個音):低音和和弦換了根音也不會跑調
fn fit(d: i32) -> i32 {
    d.div_euclid(12) * 12 + [0, 1, 1, 3, 3, 5, 5, 7, 8, 8, 10, 10][d.rem_euclid(12) as usize]
}

/// 第 k 隻的譜和一輪幾秒。rage:發怒之後的
pub fn score(k: usize, rage: bool) -> (Vec<Hit>, f32) {
    let s = &SONGS[k];
    let n = s.bass.len() as i32;
    let step = s.step * if rage { 0.87 } else { 1.0 };
    // 影子的主音跟主線一樣停在 F
    let root = C1 + ROOT[k.min(6)];
    let mut v = Vec::new();
    for bar in 0..16 {
        let (part, i) = (bar / 4, bar % 4);
        let t = |x: i32| (bar * n + x) as f32 * step;
        let at = PATH[(part == 2) as usize][i as usize];
        for x in 0..n {
            let d = s.bass[x as usize];
            if d != X {
                let m = root + 12 + fit(at + d);
                let v0 = if x == 0 { 0.62 } else { 0.42 };
                v.push(h(t(x), m, v0, step * 0.9));
                // 鋼琴最低到 21
                if rage && m >= 33 {
                    v.push(h(t(x), m - 12, v0 * 0.9, step * 0.9));
                }
            }
            let mut d = s.drum[x as usize] as f32 / 9.0;
            // 每四小節最後半小節:鼓越打越密
            if i == 3 && x >= n / 2 {
                d = d.max(0.35 + 0.5 * (x - n / 2) as f32 / (n / 2) as f32);
            } else if rage && x % 2 == 0 {
                d = d.max(0.4);
            }
            if d > 0.0 {
                v.extend([0, 1, 7].map(|o| h(t(x), root + o, d * 0.8, 0.05)));
            }
        }
        // 每小節第一拍壓一個和弦
        v.extend([0, 3, 7].map(|o| h(t(0), root + 24 + fit(at + o), 0.4, step * n as f32 * 0.45)));
        if s.extra == 1 {
            for x in 0..n {
                // 高音往下落的分散和弦
                let up = [12, 7, 3, 0][(x % 4) as usize] + 12 * (2 - x / 4);
                v.push(h(t(x), root + 36 + fit(at + up), 0.26 + 0.08 * (x % 4 == 0) as i32 as f32, step * 2.0));
            }
        }
    }
    for part in 0..4 {
        let t0 = (part * 4 * n) as f32 * step;
        // 第二、四句高八度疊上去
        let full = part % 2 == 1 || rage;
        for &(x, len, d) in if part == 2 { s.b } else { s.a } {
            let (m, hold) = (root + s.high + miyako(d), len as f32 * step * 0.92);
            let t = t0 + x as f32 * step;
            v.push(h(t, m, 0.74, hold));
            v.push(h(t, m - 12, 0.5, hold));
            if full {
                v.push(h(t, m + 12, 0.6, hold));
            }
            if s.extra == 2 {
                v.push(h(t + 3.0 * step, m + 12, 0.36, hold));
            }
        }
    }
    (v, (16 * n) as f32 * step)
}

/// 排成接得起來的一輪
pub fn render(p: &Piano, k: usize, rage: bool) -> Vec<f32> {
    let (v, secs) = score(k, rage);
    p.looped(&v, (secs * SR) as usize, 0.42, 0.25, 0.0)
}

/// 正在播的
#[derive(Resource, Default)]
pub struct Tune {
    /// 哪一首(還在排、或排好了)
    k: Option<usize>,
    job: Option<Task<[Vec<f32>; 2]>>,
    bank: Option<[Handle<Pcm>; 2]>,
}
/// 播的那一段:是不是發怒的、現在多大聲(0..1)
#[derive(Component)]
pub struct Track(bool, f32);

/// 附近有 Boss 就播牠的曲子(落地之後才開始);牠倒了、你倒了、走遠了就淡出
#[allow(clippy::too_many_arguments)]
pub fn tick(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut tune: ResMut<Tune>,
    mut pcm: ResMut<Assets<Pcm>>,
    sfx: Res<Sfx>,
    health: Res<crate::mobs::Health>,
    me: Single<&crate::Me>,
    mob_q: Query<&crate::mobs::Mob>,
    mut tracks: Query<(Entity, &mut Track, Option<&mut AudioSink>)>,
) {
    let tune = &mut *tune;
    let boss = crate::mobs::boss_near(mob_q.iter(), me.body.pos, crate::bossbar::NEAR).filter(|_| !health.dead);
    let want = boss.map(|m| (m.kind().reg.max(0) as usize).min(SONGS.len() - 1));
    if let Some(k) = want.filter(|k| tune.k != Some(*k)) {
        (tune.k, tune.bank) = (Some(k), None);
        tune.job = Some(AsyncComputeTaskPool::get().spawn(async move {
            let p = Piano::best();
            [false, true].map(|r| render(&p, k, r))
        }));
    }
    if let Some(out) = tune.job.as_mut().and_then(|j| block_on(poll_once(j))) {
        tune.job = None;
        tune.bank = Some(out.map(|v| pcm.add(Pcm(v.into()))));
    }
    // 現在該播哪一段:出場演完前先不播
    let now = boss.filter(|m| m.en < 0.6 && want == tune.k).and(tune.bank.as_ref()).zip(boss).map(|(b, m)| (m.rg, &b[m.rg as usize]));
    let dt = time.delta_secs().min(0.1);
    let mut on = false;
    for (e, mut tr, sink) in &mut tracks {
        let keep = now.is_some_and(|n| n.0 == tr.0) && !on;
        on |= keep;
        // 進來快、出去慢
        tr.1 = (tr.1 + if keep { dt / 0.5 } else { -dt / 1.2 }).clamp(0.0, 1.0);
        if let Some(mut s) = sink {
            s.set_volume(Volume::Linear(sfx.vol * tr.1));
        }
        if !keep && tr.1 <= 0.0 {
            commands.entity(e).despawn();
        }
    }
    if let Some((rage, h)) = now.filter(|_| !on) {
        commands.spawn((AudioPlayer::<Pcm>(h.clone()), PlaybackSettings { mode: PlaybackMode::Loop, volume: Volume::Linear(0.0), ..default() }, Track(rage, 0.0)));
    }
    // 都停了:排好的丟掉
    if want.is_none() && tracks.is_empty() {
        *tune = Tune::default();
    }
}
