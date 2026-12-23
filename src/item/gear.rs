//! 裝備(第 7 段):頭 · 身體 · 腳 · 武器 · 飾品 ×2 · 背(翅膀)· 職業道具 · 左手(燈籠)。
//! 一件裝備是普通的物品(一組 1 個,可以放背包、箱子、地上),格子的 g 記著稀有度 × 2^24 + 自己的亂數種子,
//! 屬性每次從編號和 g 算出來。g = 0(創造模式拿的):普通,只有主屬性。照網頁版的 GSETS、GPART、gearStats。

use crate::items::Id;

/// 裝備的編號:前七套 900–969(每套 10 個);970–993 是職業道具,所以第八套(冥骨)從 1000 起
pub const GEAR0: Id = 900;
const GEAR1: Id = 1000;
const OLD_SETS: usize = 7;
/// 冥骨套裝:地底 0 以下的怪物和餓者髑髏會掉(地區的套裝是 2 + 地區,黃泉接在五區後面)
pub const YOMI_SET: usize = 2 + crate::arena::YOMI;
pub const G24: u32 = 16_777_216;

pub struct Part {
    pub n: &'static str,
    /// 穿在哪裡
    pub s: &'static str,
    /// 主屬性(戒指照套裝)
    pub m: Option<Stat>,
}
pub static PARTS: [Part; 5] = [
    Part { n: "兜", s: "頭", m: Some(Stat::Def) },
    Part { n: "胴", s: "身體", m: Some(Stat::Def) },
    Part { n: "脛當", s: "腳", m: Some(Stat::Spd) },
    Part { n: "戰刃", s: "武器", m: Some(Stat::Atk) },
    Part { n: "戒指", s: "飾品", m: None },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stat {
    Atk,
    Def,
    Hp,
    Mp,
    Spd,
    Crit,
    Cdr,
}
pub const STATS: [Stat; 7] = [Stat::Atk, Stat::Def, Stat::Hp, Stat::Mp, Stat::Spd, Stat::Crit, Stat::Cdr];
pub struct StatInfo {
    pub n: &'static str,
    pub b: f32,
    pub u: &'static str,
    pub cap: f32,
}
pub fn stat(k: Stat) -> &'static StatInfo {
    static S: [StatInfo; 7] = [
        StatInfo { n: "攻擊", b: 6.0, u: "%", cap: 100.0 },
        StatInfo { n: "防禦", b: 5.0, u: "%", cap: 60.0 },
        StatInfo { n: "生命", b: 1.0, u: " 顆心", cap: 1e9 },
        StatInfo { n: "魔力", b: 6.0, u: "", cap: 1e9 },
        StatInfo { n: "速度", b: 4.0, u: "%", cap: 30.0 },
        StatInfo { n: "爆擊", b: 4.0, u: "%", cap: 50.0 },
        StatInfo { n: "冷卻縮短", b: 4.0, u: "%", cap: 40.0 },
    ];
    &S[k as usize]
}

pub struct Rarity {
    pub n: &'static str,
    pub c: [u8; 3],
}
pub static RARITY: [Rarity; 6] = [
    Rarity { n: "普通", c: [0xc9, 0xcc, 0xd2] },
    Rarity { n: "優良", c: [0x5f, 0xd0, 0x68] },
    Rarity { n: "稀有", c: [0x4a, 0x9c, 0xff] },
    Rarity { n: "史詩", c: [0xb3, 0x6b, 0xff] },
    Rarity { n: "傳說", c: [0xff, 0xa8, 0x34] },
    // 只有強化 Boss 會掉
    Rarity { n: "神話", c: [0xff, 0x4d, 0x5e] },
];

pub struct Set {
    pub n: &'static str,
    pub t: f32,
    pub col: [f32; 3],
    /// 戒指的主屬性
    pub acc: Stat,
    /// 用什麼做
    pub mat: Id,
    /// 哪一區的怪物會掉(鐵、鑽石沒有)
    pub reg: Option<usize>,
}
pub static SETS: [Set; 8] = [
    Set { n: "銅", t: 1.0, col: [200.0, 128.0, 80.0], acc: Stat::Crit, mat: 105, reg: None },
    Set { n: "翠玉", t: 1.6, col: [96.0, 196.0, 138.0], acc: Stat::Cdr, mat: 106, reg: None },
    Set { n: "傘紙", t: 1.3, col: [212.0, 72.0, 66.0], acc: Stat::Hp, mat: 850, reg: Some(0) },
    Set { n: "天狗", t: 1.8, col: [78.0, 80.0, 102.0], acc: Stat::Mp, mat: 851, reg: Some(1) },
    Set { n: "琥珀", t: 1.8, col: [236.0, 164.0, 56.0], acc: Stat::Spd, mat: 852, reg: Some(2) },
    Set { n: "熔岩", t: 2.2, col: [255.0, 110.0, 32.0], acc: Stat::Atk, mat: 853, reg: Some(3) },
    Set { n: "寒冰", t: 2.2, col: [150.0, 214.0, 255.0], acc: Stat::Def, mat: 854, reg: Some(4) },
    Set { n: "冥骨", t: 2.5, col: [216.0, 206.0, 178.0], acc: Stat::Crit, mat: 855, reg: Some(crate::arena::YOMI) },
];

pub fn id(set: usize, part: usize) -> Id {
    let (g, s) = if set < OLD_SETS { (GEAR0, set) } else { (GEAR1, set - OLD_SETS) };
    g + s as Id * 10 + part as Id
}
/// (套裝, 部位);不是裝備就 None
pub fn of(id: Id) -> Option<(usize, usize)> {
    let (k, first, sets) = if id < GEAR1 { (id.checked_sub(GEAR0)?, 0, OLD_SETS) } else { (id - GEAR1, OLD_SETS, SETS.len() - OLD_SETS) };
    let (s, p) = (k as usize / 10, k as usize % 10);
    (s < sets && p < PARTS.len()).then_some((first + s, p))
}
pub fn all() -> Vec<Id> {
    (0..SETS.len()).flat_map(|s| (0..PARTS.len()).map(move |p| id(s, p))).collect()
}
pub fn main_stat(id: Id) -> Stat {
    let (s, p) = of(id).unwrap();
    PARTS[p].m.unwrap_or(SETS[s].acc)
}
pub fn sell(id: Id) -> u32 {
    let (s, p) = of(id).unwrap();
    (20.0 * SETS[s].t * if p == 1 { 1.5 } else { 1.0 }).round() as u32
}

/// 從哪裡來的,決定稀有度的機率(% 普通 … 神話)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
    Craft,
    Drop,
    Boss,
    Dungeon,
    /// 強化 Boss 的第幾輪
    Strong(u8),
}
/// 新的一件:照來源擲稀有度,再給它自己的種子。r 是 0..1 的亂數
pub fn roll(src: Src, r: &mut dyn FnMut() -> f32) -> u32 {
    let w: [f32; RARITY.len()] = match src {
        Src::Craft => [70.0, 25.0, 5.0, 0.0, 0.0, 0.0],
        Src::Dungeon => [0.0, 30.0, 45.0, 20.0, 5.0, 0.0],
        Src::Drop => [25.0, 40.0, 25.0, 10.0, 0.0, 0.0],
        Src::Boss => [0.0, 0.0, 0.0, 60.0, 40.0, 0.0],
        Src::Strong(n) => {
            let top = [15.0, 30.0, 50.0, 75.0, 100.0][n.clamp(1, 5) as usize - 1];
            [0.0, 0.0, 0.0, 0.0, 100.0 - top, top]
        }
    };
    let mut x = r() * 100.0;
    let mut k = 0;
    while k + 1 < w.len() && x >= w[k] {
        x -= w[k];
        k += 1;
    }
    k as u32 * G24 + 1 + ((r() * (G24 - 1) as f32) as u32).min(G24 - 2)
}
/// 存檔或別處來的 g,檢查過
pub fn clean(id: Id, g: u32) -> u32 {
    if of(id).is_some() && g > 0 && g < RARITY.len() as u32 * G24 && g % G24 != 0 { g } else { 0 }
}
pub fn rarity(g: u32) -> usize {
    (g / G24) as usize
}

/// 屬性:主屬性,然後稀有度每高一級多一行
pub fn stats(id: Id, g: u32) -> Vec<(Stat, i32)> {
    let Some((s, _)) = of(id) else { return Vec::new() };
    let t = SETS[s].t;
    let r = rarity(g);
    // 自己的小亂數(mulberry32,跟網頁版一樣)
    let mut a: u32 = (g % G24) ^ (id as u32).wrapping_mul(2_654_435_761);
    let mut rnd = move || {
        a = a.wrapping_add(0x6D2B_79F5);
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    };
    let val = |k: Stat, f: f32, rnd: &mut dyn FnMut() -> f64| {
        let j = if g != 0 { 0.8 + 0.4 * rnd() as f32 } else { 1.0 };
        ((stat(k).b * t * (1.0 + 0.2 * r as f32) * f * j).round() as i32).max(1)
    };
    let m = main_stat(id);
    let mut out = vec![(m, val(m, 1.0, &mut rnd))];
    let mut pool: Vec<Stat> = STATS.iter().copied().filter(|&k| k != m).collect();
    if g != 0 {
        for _ in 0..r {
            let k = pool.remove(((rnd() * pool.len() as f64) as usize).min(pool.len() - 1));
            out.push((k, val(k, 0.6, &mut rnd)));
        }
    }
    out
}
pub fn stat_text((k, v): (Stat, i32)) -> String {
    format!("{} +{v}{}", stat(k).n, stat(k).u)
}
/// 格子的名字,裝備加上稀有度
pub fn slot_name(id: Id, g: u32) -> String {
    let n = crate::items::name(id);
    if of(id).is_some() { format!("{n}({})", RARITY[rarity(g)].n) } else { n.to_string() }
}

/// 套裝效果要穿幾件:3 件一段、5 件(全套)一段
pub const SET_FULL: [usize; 2] = [3, 5];
/// 這一套穿了 n 件加多少(戒指的屬性):3 件 = 一件普通裝備的量,5 件再加 1.5 倍
pub fn set_value(set: usize, n: usize) -> i32 {
    let b = stat(SETS[set].acc).b * SETS[set].t;
    let one = (b.round() as i32).max(1);
    // 剛好 .5 取偶數(寒冰 16.5 → 16),跟確認過的數字表一樣
    let more = ((b * 1.5).round_ties_even() as i32).max(1);
    if n >= SET_FULL[1] {
        one + more
    } else if n >= SET_FULL[0] {
        one
    } else {
        0
    }
}
/// 翅膀穿的部位「背」(不在 PARTS 裡,套裝沒有這個部位)
pub const BACK_PART: usize = 5;
/// 背那一格是身上的第幾格
pub const BACK: usize = 6;
/// 職業道具穿的部位(也不在 PARTS 裡)
pub const TOOL_PART: usize = 6;
/// 職業道具那一格是身上的第幾格
pub const TOOL: usize = 7;
/// 左手只拿燈籠。燈籠平常是右鍵放下的方塊,所以 part_of 不算它,要用 hold_left 拿
pub const LEFT_PART: usize = 7;
/// 左手那一格是身上的第幾格
pub const LEFT: usize = 8;
/// 部位的名字(格子空的時候寫的)
pub fn part_name(p: usize) -> &'static str {
    match p {
        BACK_PART => "背",
        TOOL_PART => "職業",
        LEFT_PART => "左手",
        _ => PARTS[p].s,
    }
}
/// 能穿在哪個部位(裝備照套裝;翅膀穿在背)
pub fn part_of(id: Id) -> Option<usize> {
    if crate::wings::tier_of(id).is_some() {
        return Some(BACK_PART);
    }
    if crate::tools::of(id).is_some() {
        return Some(TOOL_PART);
    }
    of(id).map(|(_, p)| p)
}

/// 身上的 9 格:頭、身體、腳、武器、飾品、飾品、背、職業道具、左手
pub const EQ_PART: [usize; 9] = [0, 1, 2, 3, 4, 4, BACK_PART, TOOL_PART, LEFT_PART];

#[derive(Default, Clone)]
#[derive(bevy::prelude::Resource)]
pub struct Worn {
    pub s: [crate::items::Slot; EQ_PART.len()],
    /// 全部加起來
    pub sum: [i32; 7],
}
impl Worn {
    pub fn changed(&mut self) {
        self.sum = [0; 7];
        for q in &self.s {
            if q.id != 0 {
                for (k, v) in stats(q.id, q.g) {
                    self.sum[k as usize] += v;
                }
            }
        }
        for (_, k, v) in self.set_bonus() {
            self.sum[k as usize] += v;
        }
    }
    /// 每一套穿了幾件(不同部位才算,兩個同套的戒指算 1 件)
    pub fn set_count(&self, set: usize) -> usize {
        (0..PARTS.len()).filter(|&p| self.s.iter().any(|q| of(q.id) == Some((set, p)))).count()
    }
    /// 套裝效果:(哪一套, 加什麼, 加多少)。3 件加一次戒指的屬性,5 件再加 1.5 倍
    pub fn set_bonus(&self) -> Vec<(usize, Stat, i32)> {
        let mut out = Vec::new();
        for (si, set) in SETS.iter().enumerate() {
            let n = self.set_count(si);
            if n >= SET_FULL[0] {
                out.push((si, set.acc, set_value(si, n)));
            }
        }
        out
    }
    /// 有上限的屬性取上限
    pub fn eff(&self, k: Stat) -> f32 {
        (self.sum[k as usize] as f32).min(stat(k).cap)
    }
    /// 7 個屬性(有上限的取上限),給職業和戰鬥用
    pub fn effs(&self) -> [f32; 7] {
        STATS.map(|k| self.eff(k))
    }
    /// 戴著的職業道具(職業, 第幾級)
    pub fn tool(&self) -> Option<(usize, usize)> {
        crate::tools::of(self.s[TOOL].id)
    }
    /// 換了裝備:把屬性和職業道具告訴職業那邊
    pub fn apply(&self, r: &mut crate::rpg::Rpg) {
        r.gear = self.effs();
        r.tool = self.tool();
    }
    /// 背包第 i 格穿上去(原本那格的換回背包)· want:想穿在哪一格(合的話)· job:現在的職業(職業道具要同職業)。
    /// 回傳穿在第幾格
    pub fn equip(&mut self, bag: &mut crate::items::Bag, i: usize, want: Option<usize>, job: Option<usize>) -> Option<usize> {
        let q = bag.s[i];
        let p = part_of(q.id)?;
        if crate::tools::wrong_job(q.id, job).is_some() {
            return None;
        }
        let mut k = match want {
            Some(w) if EQ_PART[w] == p => w,
            _ => EQ_PART.iter().position(|&x| x == p).unwrap(),
        };
        if want.is_none() && p == 4 && self.s[4].id != 0 && self.s[5].id == 0 {
            k = 5;
        }
        bag.s[i] = self.s[k];
        self.s[k] = q;
        self.changed();
        Some(k)
    }
    /// 背包第 i 格的燈籠拿一個到左手(原本拿著的收回背包)。不是燈籠、或原本的沒地方收:None,什麼都不動
    pub fn hold_left(&mut self, bag: &mut crate::items::Bag, i: usize) -> Option<()> {
        let id = bag.s[i].id;
        if crate::items::hand_light(id) <= 0.0 {
            return None;
        }
        let old = self.s[LEFT];
        let mut b = bag.clone();
        b.take_from(i, 1);
        if old.id != 0 && b.give(old.id, 1, 0) > 0 {
            return None;
        }
        *bag = b;
        self.s[LEFT] = crate::items::Slot::new(id, 1);
        Some(())
    }
    /// 脫下來放進背包第一個空格(左手的燈籠先疊回一樣的);背包滿了就 None
    pub fn unequip(&mut self, bag: &mut crate::items::Bag, k: usize) -> Option<usize> {
        if self.s[k].id == 0 {
            return None;
        }
        let q = self.s[k];
        let j = if k == LEFT {
            if bag.give(q.id, 1, 0) > 0 {
                return None;
            }
            bag.s.iter().position(|s| s.id == q.id)?
        } else {
            let j = bag.s.iter().position(|s| s.id == 0)?;
            bag.s[j] = q;
            j
        };
        self.s[k] = crate::items::Slot::EMPTY;
        self.changed();
        Some(j)
    }
    pub fn to_text(&self) -> String {
        self.s.iter().map(|q| format!("{} {}\n", q.id, q.g)).collect()
    }
    pub fn from_text(t: &str) -> Worn {
        let mut w = Worn::default();
        for (k, line) in t.lines().take(EQ_PART.len()).enumerate() {
            let v: Vec<u32> = line.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            let (Some(&id), g) = (v.first(), v.get(1).copied().unwrap_or(0)) else { continue };
            let id = id as Id;
            let q = crate::items::Slot { id, n: 1, g: clean(id, g) };
            if part_of(id) == Some(EQ_PART[k]) || (k == LEFT && crate::items::hand_light(id) > 0.0) {
                w.s[k] = q;
            } else if k < BACK && part_of(id) == Some(BACK_PART) && w.s[BACK].id == 0 {
                // 舊存檔(6 格)把翅膀戴在飾品格:搬到背
                w.s[BACK] = q;
            }
        }
        w.changed();
        w
    }
}
