//! 祭典:每 7 天有一個晚上(跟百鬼夜行錯開),每個村子都不回家睡覺,出來逛到九點多;攤位照開,廣場多掛一圈燈籠、放煙火。
//! 只看第幾天和幾點,客人那邊算出來一樣,不用另外傳。煙火只是好看,各自放各自的。

use crate::ui::Inv;
use crate::*;

/// 第 4、11、18… 天的晚上(百鬼夜行是 7、14、21…)
const EVERY: u32 = 7;
const FIRST: u32 = 4;
/// 下午四點掛燈籠,九點四十左右散場
const FROM: f32 = 16.0 / 24.0;
pub const TO: f32 = 21.7 / 24.0;
/// 天黑後才放煙火
pub const DARK: f32 = 18.6 / 24.0;

/// 這天晚上有祭典嗎
pub fn of(day: u32) -> bool {
    day % EVERY == FIRST
}
/// 現在正在辦(燈籠掛起來了)
pub fn on(day: u32, tod: f32) -> bool {
    of(day) && (FROM..TO).contains(&tod)
}

/// 早上說一次、開始時說一次
pub(crate) fn tick(clock: Res<Clock>, mut inv: ResMut<Inv>, mut said: Local<(u32, u8)>) {
    if !of(clock.day) || clock.sleep_fade > 0.0 {
        return;
    }
    let step = if on(clock.day, clock.tod) { 2 } else if (0.25..FROM).contains(&clock.tod) { 1 } else { return };
    if said.0 == clock.day && said.1 >= step {
        return;
    }
    *said = (clock.day, step);
    inv.toast_for(if step == 1 { "今天晚上村子裡有祭典" } else { "祭典開始了,天黑後廣場會放煙火" }, 6.0);
}
