//! 百鬼夜行:每 7 天有一個晚上,地面上的妖怪變多、各地的都會來,打倒牠們拿到的東西也比較好。
//! 簡單難度、和平模式沒有。村子裡一樣安全,上床睡覺就直接天亮。
//! 連線時由房主算(`Clock.parade`),跟時間一起每秒送給客人;天空的顏色和通知各算各的。

use crate::*;
use crate::ui::Inv;

/// 每幾天一次:第 7、14、21… 天的晚上
pub const EVERY: u32 = 7;
/// 那天晚上地面上的怪物多幾倍(下雨也一樣,不會再乘上去)
pub const MOBS: f32 = 1.75;
/// 別的地區的妖怪也會來,機會是在自己地區的幾成
pub const VISIT: f32 = 0.3;
/// 打倒牠們,掉裝備的機會是平常的幾倍(稀有度跟地城的寶箱一樣)
pub const GEAR: f32 = 2.0;
/// 從天黑到天亮,跟平常怪物在地面上出來的時間一樣(18:36–5:24)
pub const DUSK: f32 = 0.775;
pub const DAWN: f32 = 0.225;
/// 快天黑時再提醒一次(17:00)
const WARN: f32 = 17.0 / 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Parade {
    #[default]
    No,
    /// 今天晚上會有(早上 6 點到天黑)
    Tonight,
    Now,
}

impl Parade {
    pub fn from_u8(n: u8) -> Parade {
        [Parade::No, Parade::Tonight, Parade::Now][n.min(2) as usize]
    }
}

/// 第 day 天的這個時間(半夜過後還算前一天的晚上)
pub fn of(day: u32, tod: f32) -> Parade {
    let hit = |d: u32| d > 0 && d.is_multiple_of(EVERY);
    if tod >= DUSK && hit(day) || tod < DAWN && hit(day.saturating_sub(1)) {
        Parade::Now
    } else if (0.25..DUSK).contains(&tod) && hit(day) {
        Parade::Tonight
    } else {
        Parade::No
    }
}

/// 上次通知到哪:哪個階段、哪一天提醒過快天黑了
#[derive(Default)]
pub(crate) struct Seen {
    at: Parade,
    warned: u32,
}

/// 每一幀:現在是不是、天空的紅慢慢進來(6 秒)、該說的話
pub(crate) fn tick(time: Res<Time>, mut clock: ResMut<Clock>, story: Res<Story>, net: Res<mp::Net>, mut inv: ResMut<Inv>, mut sfx: ResMut<sfx::Sfx>, mut seen: Local<Seen>) {
    if !net.guest() {
        clock.parade = if story.peace || story.level == 0 { Parade::No } else { of(clock.day, clock.tod) };
    }
    let (p, was) = (clock.parade, seen.at);
    let step = time.delta_secs().min(0.1) / 6.0;
    let to = if p == Parade::Now { 1.0 } else { 0.0 };
    clock.haze += (to - clock.haze).clamp(-step, step);
    seen.at = p;
    if inv.creative {
        return; // 創造模式怪物不理你:天空照樣紅,不用提醒
    }
    let late = p == Parade::Tonight && clock.tod >= WARN;
    match p {
        Parade::Tonight if was != p || (late && seen.warned != clock.day) => {
            if late {
                seen.warned = clock.day;
            }
            inv.toast_for(if late { "天快黑了,今晚是百鬼夜行" } else { "今天晚上是百鬼夜行:妖怪變多,掉的東西也更好" }, 6.0);
            inv.toast_for("不想碰上的話,待在村子裡,或上床睡到天亮", 6.0);
        }
        Parade::Now if was != p => {
            inv.toast_for("百鬼夜行開始了!", 5.0);
            sfx.play(sound::Snd::BossRoar);
        }
        // 睡醒的不用說(已經有「早安」)
        Parade::No if was == Parade::Now && (0.2..0.5).contains(&clock.tod) && clock.sleep_fade <= 0.0 => {
            inv.toast_for("天亮了,百鬼夜行散了", 5.0);
        }
        _ => {}
    }
}
