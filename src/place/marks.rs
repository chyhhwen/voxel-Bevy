//! 地圖標記:在大地圖(按 M)上插旗子,小地圖上也看得到,太遠就畫在羅盤上指方向。只有自己看得到。

use crate::terrain::REGION_NAMES;

/// 一個世界最多幾個、名字最多幾個字
pub const MAX: usize = 30;
pub const NAME: usize = 12;
/// 旗子的顏色,輪流用。避開地圖上別的記號(紅叉叉、紫色地城、朱紅村子)
pub const COLS: [[u8; 3]; 6] = [[70, 150, 255], [255, 220, 60], [255, 120, 205], [70, 225, 215], [255, 150, 40], [150, 230, 70]];

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub x: i32,
    pub z: i32,
    /// COLS 的第幾個
    pub c: usize,
    pub n: String,
}

/// 名字:去掉控制字元和前後空白,最多 NAME 個字
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(NAME).collect::<String>().trim().to_string()
}

/// 一行一個:x z 顏色 名字
pub fn to_text(l: &[Mark]) -> String {
    l.iter().map(|m| format!("{} {} {} {}\n", m.x, m.z, m.c, m.n)).collect()
}
pub fn from_text(t: &str) -> Vec<Mark> {
    let one = |l: &str| {
        let mut it = l.splitn(4, ' ');
        let mut num = || it.next()?.parse::<i32>().ok();
        let (x, z, c) = (num()?, num()?, num()?.rem_euclid(COLS.len() as i32) as usize);
        let n = clean(it.next()?);
        (!n.is_empty()).then_some(Mark { x, z, c, n })
    };
    t.lines().filter_map(one).take(MAX).collect()
}

/// 插一支:「森林」,有了就「森林 2」、「森林 3」……顏色挑用得最少的。滿了回傳 false
pub fn add(l: &mut Vec<Mark>, x: i32, z: i32, region: usize) -> bool {
    if l.len() >= MAX {
        return false;
    }
    let base = REGION_NAMES[region.min(REGION_NAMES.len() - 1)];
    let names = std::iter::once(base.to_string()).chain((2..).map(|k| format!("{base} {k}")));
    let n = names.into_iter().find(|n| !l.iter().any(|m| &m.n == n)).unwrap_or_default();
    let c = (0..COLS.len()).min_by_key(|&c| l.iter().filter(|m| m.c == c).count()).unwrap_or(0);
    l.push(Mark { x, z, c, n });
    true
}

/// 改名字(空的不算)
pub fn rename(l: &mut [Mark], k: usize, s: &str) {
    let n = clean(s);
    if let Some(m) = l.get_mut(k).filter(|_| !n.is_empty()) {
        m.n = n;
    }
}
