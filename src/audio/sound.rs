//! 聲音:全部是鋼琴。每種聲音是一小段「譜」(哪個時間彈哪個音、多大力、多久放開),
//! 用史坦威的單音錄音(assets/piano)排出來。播放在 sfx.rs;這裡只有規則,
//! `cargo test` 可以測、可以匯出 wav 試聽。

/// 取樣率
pub const SR: f32 = 44100.0;

macro_rules! snds {
    ($($v:ident = $n:literal, $g:literal;)*) => {
        /// 一種聲音
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Snd { $($v),* }
        impl Snd {
            pub const ALL: &'static [Snd] = &[$(Snd::$v),*];
            /// 名字(試聽檔的檔名)
            pub fn name(self) -> &'static str { match self { $(Snd::$v => $n),* } }
            /// 音量(排好之後先把最大聲調到 1,再乘這個,讓各種聲音差不多大)
            fn gain(self) -> f32 { match self { $(Snd::$v => $g),* } }
        }
    };
}

snds! {
    BreakStone = "挖石頭", 0.6;
    BreakWood = "挖木頭", 0.55;
    BreakSoft = "挖泥土", 0.45;
    BreakGlass = "打破玻璃", 0.45;
    Place = "放方塊", 0.45;
    Door = "拉門", 0.35;
    StepSoft = "走路-草地泥土", 0.16;
    StepHard = "走路-石頭木頭", 0.16;
    Splash = "掉進水裡", 0.4;
    Land = "摔下來", 0.6;
    Hurt = "受傷", 0.55;
    Down = "被擊倒", 0.55;
    Swing = "揮劍", 0.35;
    Bow = "射箭", 0.4;
    ArrowHit = "箭射中", 0.4;
    MobHurt = "怪物被打", 0.5;
    MobDie = "怪物倒下", 0.55;
    MobGrowl = "怪物低吼", 0.35;
    BossRoar = "Boss怒吼", 0.8;
    Boom = "砸地爆炸", 0.8;
    Cast = "施法", 0.4;
    Pickup = "撿東西", 0.3;
    Coin = "買賣", 0.3;
    Click = "介面點一下", 0.2;
    Eat = "吃東西", 0.35;
    LevelUp = "升級", 0.45;
    Chime = "任務完成", 0.45;
    Tame = "馴服", 0.4;
    Talk = "村民說話", 0.22;
    Thunder = "打雷", 0.75;
    Rain = "下雨", 0.14;
    Bark = "狗", 0.4;
    Meow = "貓", 0.35;
    Cluck = "雞", 0.3;
    Moo = "牛", 0.4;
    Oink = "豬", 0.35;
    Quack = "鴨子", 0.35;
    Buzz = "蜜蜂", 0.22;
    Hoot = "貓頭鷹", 0.35;
    Squawk = "綠繡眼", 0.3;
    Squeak = "小動物", 0.25;
    Dragon = "小龍", 0.45;
    Bite = "魚上鉤", 0.4;
    Drip = "地底滴水", 0.3;
    Hum = "黃泉低鳴", 0.3;
    Breeze = "一陣風", 0.16;
    Bell = "風鈴", 0.22;
    Enter = "Boss出場", 0.8;
    Strike = "Boss出場-短", 0.8;
    Home = "回家", 0.7;
}

/// 一種聲音做幾個版本(常聽到的多做幾個,才不會每次都一樣)
pub fn variants(s: Snd) -> u32 {
    use Snd::*;
    match s {
        StepSoft | StepHard | Talk | Drip => 5,
        Breeze | Bell => 4,
        // 每一隻 Boss 一首
        Enter | Strike => ROOT.len() as u32,
        BreakStone | BreakWood | BreakSoft | Place | Door | MobHurt | Hurt | Swing | ArrowHit | Eat => 3,
        _ => 1,
    }
}

/// 一直重複播的:一輪幾秒(0 = 只播一次)
pub fn looping(s: Snd) -> f32 {
    match s {
        Snd::Rain => 4.0,
        Snd::Hum => HUM,
        _ => 0.0,
    }
}
/// 黃泉低鳴一輪幾秒
const HUM: f32 = 9.0;

/// 彈一個音:t 秒時彈 MIDI 音高 m(60 = 中央 C),力道 v(0..1),按住 hold 秒後放開
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f32,
    pub m: i32,
    pub v: f32,
    pub hold: f32,
}

pub fn h(t: f32, m: i32, v: f32, hold: f32) -> Hit {
    Hit { t, m, v, hold }
}

struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[((self.f() * v.len() as f32) as usize).min(v.len() - 1)]
    }
}

// 音名 → MIDI(C4 = 60)
pub const C1: i32 = 24;
const C2: i32 = 36;
const C3: i32 = 48;
const C4: i32 = 60;
const C5: i32 = 72;
const C6: i32 = 84;
const C7: i32 = 96;

/// 五聲音階(走路、下雨、村民說話從這裡挑,怎麼疊都好聽)
const PENTA: [i32; 5] = [0, 2, 4, 7, 9];

/// 一種聲音第 v 個版本的譜
pub fn score(s: Snd, v: u32) -> Vec<Hit> {
    use Snd::*;
    let r = &mut Rng(0x9e37_79b9 ^ (s as u32 * 7919 + v * 104_729 + 1));
    let p = |r: &mut Rng, base: i32| base + r.pick(&PENTA);
    match s {
        // 挖:低音區短短按一下,石頭是不和諧的小叢集、木頭是空心的五度、泥土是很輕的低音
        BreakStone => {
            let b = C2 + r.pick(&[0, 2, 5]);
            vec![h(0.0, b, 0.75, 0.12), h(0.0, b + 1, 0.7, 0.12), h(0.0, b + 6, 0.6, 0.12), h(0.05, b + 12, 0.35, 0.06)]
        }
        BreakWood => {
            let b = C3 - 5 + r.pick(&[0, 2, 4]);
            vec![h(0.0, b, 0.7, 0.1), h(0.0, b + 7, 0.6, 0.1), h(0.06, b + 12, 0.3, 0.05)]
        }
        BreakSoft => {
            let b = C2 - 3 + r.pick(&[0, 2, 3]);
            vec![h(0.0, b, 0.45, 0.08), h(0.01, b + 7, 0.3, 0.07)]
        }
        // 玻璃:最高音區很快往下撒
        BreakGlass => (0..6).map(|i| h(i as f32 * 0.035, C7 + [7, 4, 2, 0, -3, -5][i], 0.55 - i as f32 * 0.05, 0.08)).collect(),
        Place => vec![h(0.0, C3 + r.pick(&[0, 2, 4]), 0.55, 0.06)],
        // 拉門:門片滑過去的一串輕輕的音,最後「喀」一聲靠到邊
        Door => {
            let b = C3 + 5 + r.pick(&[0, 2]);
            let mut v: Vec<Hit> = (0..5).map(|i| h(i as f32 * 0.04, b + [0, 2, 0, 2, 4][i], 0.24, 0.04)).collect();
            v.extend([h(0.23, C3 - 5, 0.6, 0.07), h(0.23, C3 + 2, 0.4, 0.05)]);
            v
        }
        // 走路:每一步一個很輕的五聲音,草地在低音、石頭在中音
        StepSoft => vec![h(0.0, p(r, C3 - 12), 0.22, 0.09)],
        StepHard => vec![h(0.0, p(r, C4 - 12), 0.25, 0.05)],
        Splash => [0, 2, 4, 7, 9, 12, 9, 7].iter().enumerate().map(|(i, d)| h(i as f32 * 0.03, C6 + d, 0.3, 0.12)).collect(),
        Land => vec![h(0.0, C1, 0.8, 0.18), h(0.0, C2, 0.7, 0.18)],
        // 受傷:小二度,一聽就是「痛」
        Hurt => {
            let b = C4 + r.pick(&[4, 5, 7]);
            vec![h(0.0, b, 0.7, 0.15), h(0.0, b + 1, 0.7, 0.15)]
        }
        Down => vec![h(0.0, C4 + 7, 0.6, 0.2), h(0.18, C4 + 3, 0.55, 0.2), h(0.36, C4, 0.5, 0.2), h(0.54, C3 + 7, 0.5, 1.4), h(0.54, C3 + 3, 0.4, 1.4)],
        // 揮劍:很快往上滑三個音
        Swing => {
            let b = C4 + r.pick(&[0, 2, 5]);
            vec![h(0.0, b, 0.35, 0.05), h(0.025, b + 4, 0.4, 0.05), h(0.05, b + 7, 0.45, 0.08)]
        }
        Bow => vec![h(0.0, C5 - 3, 0.55, 0.05), h(0.04, C5 + 4, 0.4, 0.1)],
        ArrowHit => vec![h(0.0, C3 + r.pick(&[2, 3, 5]), 0.6, 0.05)],
        // 怪物:低音的三全音
        MobHurt => {
            let b = C3 + r.pick(&[0, 1, 3]);
            vec![h(0.0, b, 0.65, 0.1), h(0.0, b + 6, 0.55, 0.1)]
        }
        MobDie => {
            let mut v: Vec<Hit> = (0..5).map(|i| h(i as f32 * 0.07, C3 + 4 - i, 0.55, 0.08)).collect();
            v.extend([h(0.38, C2, 0.6, 0.8), h(0.38, C2 + 1, 0.5, 0.8), h(0.38, C2 + 6, 0.45, 0.8)]);
            v
        }
        MobGrowl => (0..8).map(|i| h(i as f32 * 0.07, C1 + 7 + (i % 2) as i32, 0.35, 0.09)).collect(),
        // Boss 怒吼:整個低音區重重壓下去,再連敲三下
        BossRoar => {
            let mut v: Vec<Hit> = [0, 1, 2, 3, 6, 12, 13, 18].iter().map(|d| h(0.0, C1 + d, 1.0, 1.3)).collect();
            for i in 1..4 {
                v.extend([h(i as f32 * 0.22, C2 + 6, 0.7, 0.15), h(i as f32 * 0.22, C2 + 7, 0.7, 0.15)]);
            }
            v
        }
        Boom => vec![h(0.0, C1 - 3, 1.0, 0.9), h(0.0, C1, 1.0, 0.9), h(0.0, C1 + 4, 0.9, 0.9), h(0.0, C2, 0.8, 0.9)],
        // 施法:全音音階往上
        Cast => (0..6).map(|i| h(i as f32 * 0.045, C5 + i * 2, 0.4, 0.2)).collect(),
        Pickup => vec![h(0.0, C6 + 4, 0.4, 0.08), h(0.05, C6 + 11, 0.45, 0.15)],
        Coin => vec![h(0.0, C6 + 7, 0.45, 0.1), h(0.0, C7 + 2, 0.35, 0.1), h(0.08, C6 + 7, 0.4, 0.2), h(0.08, C7 + 2, 0.3, 0.2)],
        Click => vec![h(0.0, C6, 0.3, 0.03)],
        Eat => vec![h(0.0, C4 + 7 + r.pick(&[0, 2]), 0.35, 0.04)],
        LevelUp => {
            let mut v: Vec<Hit> = [0, 4, 7, 12].iter().enumerate().map(|(i, d)| h(i as f32 * 0.08, C5 + d, 0.55, 0.3)).collect();
            v.extend([0, 4, 7, 12].iter().map(|d| h(0.34, C4 + d, 0.5, 0.9)));
            v
        }
        // 任務完成:C 大九和弦慢慢琶音上去
        Chime => [0, 7, 14, 16, 19, 24].iter().enumerate().map(|(i, d)| h(i as f32 * 0.09, C4 + d, 0.45, 1.4)).collect(),
        Tame => vec![h(0.0, C5 + 4, 0.4, 0.3), h(0.0, C6, 0.35, 0.3), h(0.2, C5 + 5, 0.4, 0.6), h(0.2, C6 + 2, 0.35, 0.6)],
        // 村民說話:中音區的五聲音,一次一個字
        Talk => vec![h(0.0, p(r, C4), 0.3, 0.06)],
        Thunder => {
            let mut v: Vec<Hit> = [0, 1, 3, 4, 7].iter().map(|d| h(0.0, C1 - 3 + d, 0.95, 2.0)).collect();
            v.extend((0..6).map(|i| h(0.3 + i as f32 * 0.25, C1 + i % 3, 0.4 - i as f32 * 0.05, 0.3)));
            v
        }
        // 下雨:高音區零零落落的五聲音,4 秒一輪
        Rain => (0..14)
            .map(|i| {
                let (t, up, v) = (i as f32 * 0.28 + r.f() * 0.15, 12 * (r.f() < 0.3) as i32, 0.12 + r.f() * 0.1);
                h(t, p(r, C6 + up), v, 0.25)
            })
            .collect(),
        // 動物:每種一個小動機
        Bark => vec![h(0.0, C4 - 5, 0.65, 0.07), h(0.16, C4 - 5, 0.6, 0.07)],
        Meow => vec![h(0.0, C5 + 4, 0.35, 0.08), h(0.06, C5 + 7, 0.45, 0.15), h(0.2, C5 + 2, 0.35, 0.35)],
        Cluck => (0..3).map(|i| h(i as f32 * 0.09, C5 + (i == 2) as i32 * 5, 0.4, 0.04)).collect(),
        Moo => vec![h(0.0, C2 + 2, 0.55, 0.6), h(0.0, C3 + 2, 0.35, 0.6), h(0.5, C2, 0.45, 0.6)],
        Oink => vec![h(0.0, C4 - 2, 0.45, 0.06), h(0.12, C4 - 1, 0.45, 0.08)],
        Quack => vec![h(0.0, C4 + 5, 0.5, 0.06), h(0.15, C4 + 5, 0.45, 0.06)],
        Buzz => (0..10).map(|i| h(i as f32 * 0.045, C5 + 9 + (i % 2) as i32, 0.2, 0.05)).collect(),
        Hoot => vec![h(0.0, C4 + 4, 0.4, 0.15), h(0.3, C4, 0.4, 0.5)],
        Squawk => vec![h(0.0, C7, 0.45, 0.05), h(0.05, C6 + 5, 0.45, 0.08)],
        Squeak => vec![h(0.0, C7 + 4, 0.3, 0.05)],
        Dragon => vec![h(0.0, C2, 0.6, 0.3), h(0.08, C2 + 7, 0.55, 0.3), h(0.16, C3 + 2, 0.55, 0.3), h(0.3, C3 + 1, 0.6, 0.4), h(0.3, C3 + 7, 0.5, 0.4)],
        // 魚上鉤:往下扯兩下
        Bite => vec![h(0.0, C6 + 2, 0.5, 0.05), h(0.05, C5 + 9, 0.45, 0.08), h(0.2, C6 + 2, 0.5, 0.05), h(0.25, C5 + 9, 0.45, 0.15)],
        // 地底滴水:高音一滴,後面兩下越來越輕的回音
        Drip => {
            let up = 12 * (r.f() < 0.4) as i32;
            let m = p(r, C6 + up);
            vec![h(0.0, m, 0.4, 0.06), h(0.02, m + 12, 0.18, 0.05), h(0.26, m, 0.2, 0.05), h(0.52, m, 0.12, 0.05)]
        }
        // 一陣風:中高音區的五聲音很輕地往上捲,再慢慢落下來
        Breeze => {
            let b = C4 + r.pick(&[0, 5, 7]);
            (0..16)
                .map(|i| {
                    let x = i as f32 / 15.0;
                    let up = (x * std::f32::consts::PI).sin();
                    let k = (up * 9.0 + r.f() * 1.5) as i32;
                    h(i as f32 * 0.13 + r.f() * 0.05, b + k / 5 * 12 + PENTA[k as usize % 5], 0.1 + 0.16 * up, 0.5)
                })
                .collect()
        }
        // 風鈴:最高音區三四個清脆的單音,長長地響
        Bell => (0..3 + r.pick(&[0, 1])).map(|i| h(i as f32 * (0.22 + r.f() * 0.2), p(r, C6 + 12), 0.34 - i as f32 * 0.05, 1.1)).collect(),
        Enter => enter(v as usize),
        Home => home(),
        // 短的:撲下來那一串,0.6 秒落地
        Strike => {
            let k = v as usize;
            dive(k, 0.05).into_iter().chain(strike(k, 0.6)).collect()
        }
        // 黃泉低鳴:最低音區的五度夾一個小二度,每個音慢慢浮上來、互相疊著(render 的 swell)
        Hum => (0..18).map(|i| h(i as f32 * HUM / 18.0, [C2, C1 + 7, C2 + 7, C2 + 1, C1, C2 + 7][i % 6], [0.5, 0.5, 0.35, 0.3, 0.6, 0.35][i % 6], 2.2)).collect(),
    }
}

/// 每一隻 Boss 出場的調(離最低的 C 幾個半音)和主題(都節音階的第幾個音):五個地區、黃泉、折翼、吞燈、暗核
pub const ROOT: [i32; 9] = [2, 9, 4, 0, 7, -3, 5, -2, -5];
const THEME: [[i32; 4]; 9] = [[0, 2, 3, 5], [3, 5, 4, 7], [0, 1, 0, 2], [0, 3, 2, 5], [5, 4, 3, 7], [0, 1, 3, 1], [5, 4, 2, 1], [0, 2, 1, 5], [5, 3, 1, 0]];
/// 都節音階:日本的陰音階,小二度聽起來緊張
pub fn miyako(k: i32) -> i32 {
    k.div_euclid(5) * 12 + [0, 1, 5, 7, 8][k.rem_euclid(5) as usize]
}
/// 落地:整台鋼琴一起壓下去,0.45 秒後夾小二度再吼一次,再落回來、高音像碎片散開
fn strike(k: usize, t: f32) -> Vec<Hit> {
    let b = C1 + ROOT[k];
    let mut v: Vec<Hit> = [0, 7, 12, 13, 19, 24, 31, 36, 43, 48].iter().map(|d| h(t, b + d, 1.0, 0.9)).collect();
    v.extend([1, 8, 13, 20, 25, 32, 37].iter().map(|d| h(t + 0.45, b + d, 0.9, 0.16)));
    v.extend([0, 7, 12, 19, 24, 27, 36].iter().map(|d| h(t + 0.63, b + d, 1.0, 1.3)));
    v.extend((0..7).map(|i| h(t + 0.7 + i as f32 * 0.07, b + 60 + miyako(6 - i), 0.4 - i as f32 * 0.03, 0.4)));
    v
}
/// 撲下來:從最高音一路刷到最低,越來越大聲
fn dive(k: usize, t: f32) -> Vec<Hit> {
    (0..18).map(|i| h(t + i as f32 * 0.03, C1 + ROOT[k] + 60 + miyako(-i), 0.4 + i as f32 * 0.03, 0.08)).collect()
}
/// 結局那一段:整首遊戲裡唯一的大調。左手的分散和弦一直往上推,右手的旋律後半疊上高八度
fn home() -> Vec<Hit> {
    const BAR: f32 = 1.75;
    // 每小節的根音、是不是小調;旋律:第幾拍、音、幾拍
    const CHORD: [(i32, bool); 8] = [(43, false), (38, false), (40, true), (36, false), (43, false), (38, false), (36, false), (43, false)];
    const SONG: [&[(f32, i32, f32)]; 8] = [
        &[(0.0, 71, 2.0), (2.0, 74, 1.5), (3.5, 76, 0.5)],
        &[(0.0, 74, 2.0), (2.0, 69, 2.0)],
        &[(0.0, 71, 1.5), (1.5, 74, 1.0), (2.5, 79, 1.5)],
        &[(0.0, 76, 3.0), (3.0, 74, 1.0)],
        &[(0.0, 79, 2.0), (2.0, 78, 1.0), (3.0, 79, 1.0)],
        &[(0.0, 81, 2.0), (2.0, 74, 2.0)],
        &[(0.0, 76, 1.5), (1.5, 79, 1.0), (2.5, 83, 1.5)],
        &[(0.0, 79, 4.0)],
    ];
    let mut v = vec![];
    for (b, ((root, minor), song)) in CHORD.into_iter().zip(SONG).enumerate() {
        let (t0, up) = (b as f32 * BAR, 0.24 + 0.035 * b as f32);
        let third = if minor { 15 } else { 16 };
        for (i, d) in [0, 7, 12, third, 19, third, 12, 7].into_iter().enumerate() {
            v.push(h(t0 + i as f32 * BAR / 8.0, root + d, up, 0.5));
        }
        v.push(h(t0, root - 12, up + 0.12, 1.6));
        for &(at, m, len) in song {
            let (t, hold) = (t0 + at * BAR / 4.0, len * BAR / 4.0);
            v.push(h(t, m, 0.5 + 0.04 * b as f32, hold));
            v.push(h(t, m - 12, 0.3, hold));
            if b >= 4 {
                v.push(h(t, m + 12, 0.36, hold));
            }
        }
    }
    v
}
/// 完整的出場(時間照 entrance.rs:1.5 秒現身、4.6 秒撲下來、5.4 秒落地):
/// 低音滾奏慢慢變大 → 低音重敲、主題一次比一次高 → 往下刷 → 落地
fn enter(k: usize) -> Vec<Hit> {
    let b = C1 + ROOT[k];
    let mut v: Vec<Hit> = (0..21).map(|i| h(i as f32 * 0.07, b + 12 * (i % 2) as i32, 0.16 + i as f32 * 0.018, 0.1)).collect();
    v.extend([0, 7, 12, 19, 24].iter().map(|d| h(1.5, b + d, 0.85, 1.0)));
    let (mut t, mut i) = (1.9, 0);
    while t < 4.55 {
        // 越來越密的低音
        let near = (t - 1.9) / 2.65;
        v.extend([h(t, b + 12 * (i % 2), 0.5 + 0.3 * near, 0.1), h(t, b + 7 + 12 * (i % 2), 0.4 + 0.3 * near, 0.1)]);
        if i % 2 == 0 {
            // 主題:四個音一句,每一句高兩個音;八度一起彈
            let n = THEME[k][(i / 2 % 4) as usize] + i / 8 * 2;
            v.extend([24, 36, 48].iter().map(|o| h(t, b + o + miyako(n), 0.55 + 0.35 * near, 0.32)));
        }
        t += 0.2 - 0.07 * near;
        i += 1;
    }
    v.extend(dive(k, 4.82));
    v.extend(strike(k, 5.4));
    v
}

/// 一個鋼琴單音的錄音(或算出來的):MIDI 音高、單聲道樣本
pub struct Note {
    pub m: i32,
    pub s: Vec<f32>,
}

/// 史坦威 Model B 的單音錄音:愛荷華大學 MIS 鋼琴錄音(mf),每隔大三度一個,剪成 3 秒
/// (網站寫明可以用在任何專案,沒有限制)
const REC: &[(i32, &[u8])] = &[
    (24, include_bytes!("../../assets/piano/24.ogg")),
    (28, include_bytes!("../../assets/piano/28.ogg")),
    (32, include_bytes!("../../assets/piano/32.ogg")),
    (36, include_bytes!("../../assets/piano/36.ogg")),
    (40, include_bytes!("../../assets/piano/40.ogg")),
    (44, include_bytes!("../../assets/piano/44.ogg")),
    (48, include_bytes!("../../assets/piano/48.ogg")),
    (52, include_bytes!("../../assets/piano/52.ogg")),
    (56, include_bytes!("../../assets/piano/56.ogg")),
    (60, include_bytes!("../../assets/piano/60.ogg")),
    (64, include_bytes!("../../assets/piano/64.ogg")),
    (68, include_bytes!("../../assets/piano/68.ogg")),
    (72, include_bytes!("../../assets/piano/72.ogg")),
    (76, include_bytes!("../../assets/piano/76.ogg")),
    (80, include_bytes!("../../assets/piano/80.ogg")),
    (84, include_bytes!("../../assets/piano/84.ogg")),
    (88, include_bytes!("../../assets/piano/88.ogg")),
    (92, include_bytes!("../../assets/piano/92.ogg")),
    (96, include_bytes!("../../assets/piano/96.ogg")),
    (100, include_bytes!("../../assets/piano/100.ogg")),
    (104, include_bytes!("../../assets/piano/104.ogg")),
    (108, include_bytes!("../../assets/piano/108.ogg")),
];

/// 一整台鋼琴:幾個音的錄音,中間的音從最近的錄音升降調得到
pub struct Piano {
    pub notes: Vec<Note>,
}

impl Piano {
    /// 史坦威的錄音解開來(遊戲開始時一次)
    pub fn best() -> Piano {
        use bevy::audio::{AudioSource, Decodable};
        let notes = REC.iter().map(|&(m, b)| Note { m, s: AudioSource { bytes: b.into() }.decoder().collect() }).collect();
        Piano { notes }
    }

    fn nearest(&self, m: i32) -> &Note {
        self.notes.iter().min_by_key(|n| (n.m - m).abs()).unwrap()
    }

    /// 照譜排出來(單聲道),最大聲調到 g。swell:每個音花幾秒浮上來(0 = 照錄音,聽得到敲下去那一下)
    pub fn render(&self, hits: &[Hit], g: f32, tail: f32, swell: f32) -> Vec<f32> {
        let end = hits.iter().map(|x| x.t + x.hold + tail).fold(0.0, f32::max);
        let mut out = vec![0.0f32; (end * SR) as usize + 1];
        for x in hits {
            let n = self.nearest(x.m);
            let ratio = 2f32.powf((x.m - n.m) as f32 / 12.0);
            // 小力彈比較悶:力道小就把高音削一點
            let soft = 1.0 - x.v.clamp(0.0, 1.0);
            let (mut lp, k) = (0.0f32, 1.0 - (-std::f32::consts::TAU * (900.0 + 9000.0 * (1.0 - soft).powi(2)) / SR).exp());
            let o = (x.t * SR) as usize;
            let hold = (x.hold * SR) as usize;
            let rel = (tail * SR) as usize;
            let amp = x.v.clamp(0.05, 1.0).powf(1.5);
            for i in 0..(hold + rel) {
                let pos = i as f32 * ratio;
                let j = pos as usize;
                if j + 1 >= n.s.len() || o + i >= out.len() {
                    break;
                }
                let fr = pos - j as f32;
                let y = n.s[j] * (1.0 - fr) + n.s[j + 1] * fr;
                lp += k * (y - lp);
                // 放開:制音器在 tail 秒內把聲音壓掉
                let damp = if i < hold { 1.0 } else { 1.0 - (i - hold) as f32 / rel as f32 };
                let up = if swell > 0.0 { (i as f32 / (swell * SR)).min(1.0) } else { 1.0 };
                out[o + i] += lp * amp * damp * damp * up;
            }
        }
        level(&mut out, g);
        out
    }

    /// 排成 n 個樣本的一輪:超過一輪的尾巴疊回開頭,接起來沒有接縫,也不會有一段變小聲
    pub fn looped(&self, hits: &[Hit], n: usize, g: f32, tail: f32, swell: f32) -> Vec<f32> {
        let mut out = self.render(hits, 1.0, tail, swell);
        out.resize(out.len().max(n), 0.0);
        for i in n..out.len() {
            out[i - n] += out[i];
        }
        out.truncate(n);
        level(&mut out, g);
        out
    }

    /// 一種聲音的第 v 個版本
    pub fn sound(&self, s: Snd, v: u32) -> Vec<f32> {
        if s == Snd::Hum {
            return self.looped(&score(s, v), (looping(s) * SR) as usize, s.gain(), 0.7, 1.2);
        }
        let long = looping(s);
        let tail = if long > 0.0 { 0.3 } else { 0.12 };
        let mut out = self.render(&score(s, v), s.gain(), tail, 0.0);
        if long > 0.0 {
            // 頭尾交叉淡入淡出,重複播接起來聽不出接縫
            let n = (long * SR) as usize;
            out.resize(out.len().max(n + 8820), 0.0);
            for i in 0..8820 {
                let w = i as f32 / 8820.0;
                out[i] = out[i] * w + out[n + i] * (1.0 - w);
            }
            out.truncate(n);
        }
        out
    }
}

/// 最大聲調到 g
fn level(out: &mut [f32], g: f32) {
    let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    out.iter_mut().for_each(|x| *x *= g / peak);
}

/// 寫成 16 位元單聲道 wav(試聽用)
#[cfg(test)]
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let n = samples.len() as u32;
    let mut b = Vec::with_capacity(44 + n as usize * 2);
    let mut put = |x: &[u8]| b.extend_from_slice(x);
    put(b"RIFF");
    put(&(36 + n * 2).to_le_bytes());
    put(b"WAVEfmt ");
    put(&16u32.to_le_bytes());
    put(&1u16.to_le_bytes());
    put(&1u16.to_le_bytes());
    put(&(SR as u32).to_le_bytes());
    put(&(SR as u32 * 2).to_le_bytes());
    put(&2u16.to_le_bytes());
    put(&16u16.to_le_bytes());
    put(b"data");
    put(&(n * 2).to_le_bytes());
    for x in samples {
        put(&((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    b
}
