//! 村子裡的住戶:民家住著婆婆、木匠、小孩和擺攤的老闆,神社有巫女,五重塔有僧人。白天出門在村子裡走動,
//! 傍晚(或下雨)走回家、開門進去、把門關上,坐在被褥上睡覺。每天有的送你東西、有的拜託你帶東西來、有的只聊天。
//!
//! 誰住哪一棟、叫什麼、今天有什麼事,全部照房子的清單(Story.homes)和地圖的種子算:不用存,客人那邊算出來也一樣。
//! 走路由房主算,位置送給客人(mp.rs)。哪天幫過忙記在 Quests.folk,跟著任務一起存。
//! 1.4.0 以前就蓋好的村子沒有記房子的清單,那裡沒有住戶。

use bevy::prelude::*;

use crate::block::*;
use crate::build::{self, HALL, HOUSE, Lot, STALL, TOWER};
use crate::farm::{CROP_ITEM0, CROPS, DISH0, SEED0};
use crate::items::{self, Id};
use crate::lodge::{self, LODGE};
use crate::mobs::{Eye, in_sight};
use crate::square::{self, Square};
use crate::village::{Card, Quests, reward_text};
use crate::world::{World, Y0};
use crate::{edit, fish, path, physics, village};

/// 住戶在 people::Person、Page::Talk 裡的編號:DWELL0 + 編號(前面是 village::NPCS)
pub const DWELL0: usize = 100;
/// 有人離家這麼近才出現、離這麼遠就收起來
const NEAR: f32 = 88.0;
const FAR: f32 = 104.0;
/// 有人站這麼近就停下來,最多等幾秒(不然站在路上就回不了家)
const STOP_R: f32 = 2.8;
const STOP_T: f32 = 7.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Granny,
    Carpenter,
    Kid,
    Miko,
    Monk,
    /// 擺攤的:白天站在攤位後面
    Vendor,
    /// 搬進玩家蓋的房子的(lodge.rs):LODGER 的第幾種
    Lodger(u8),
}

/// 一個住戶是誰:工作、名字、樣子(people.rs 的 look 和衣服顏色)、身高
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Who {
    pub job: Job,
    pub n: &'static str,
    pub look: u8,
    pub col: usize,
    pub size: f32,
}

const GRANNY: [&str; 6] = ["阿梅婆婆", "阿竹婆婆", "阿絹婆婆", "阿菊婆婆", "阿鈴婆婆", "千鶴婆婆"];
const CARPENTER: [&str; 6] = ["木匠源太", "木匠平助", "木匠政吉", "木匠留藏", "木匠權八", "木匠佐平"];
const BOY: [&str; 6] = ["小太郎", "阿吉", "小健", "寅吉", "阿松", "小虎"];
const GIRL: [&str; 6] = ["小鈴", "小春", "阿花", "小夜", "小楓", "小菊"];
const MIKO: [&str; 6] = ["巫女千代", "巫女紗夜", "巫女琴音", "巫女美月", "巫女伊織", "巫女初音"];
const VENDOR: [&str; 6] = ["攤主阿福", "攤主金助", "攤主小梅", "攤主文吉", "攤主阿常", "攤主小滿"];
const MONK: [&str; 6] = ["僧人了然", "僧人海空", "僧人慧心", "僧人玄水", "僧人無塵", "僧人淨雲"];

/// 搬來住的六種人:兩個名字、會說的兩句話、送的東西(物品、幾個、怎麼說)
type Lodger = ([&'static str; 2], [&'static str; 2], (Id, u16, &'static str));
const LODGER: [Lodger; 6] = [
    (["藥師清庵", "藥師阿杏"], ["附近的草我都認得了。哪裡不舒服就來找我。", "這一帶空氣好,藥草曬得特別乾。"], (DISH0 + 5, 1, "剛熬好的湯,趁熱喝。")),
    (["裁縫阿縫", "裁縫阿錦"], ["你那件衣服的袖口鬆了,改天幫你補。", "窗邊光線好,穿針一次就過。"], (TATAMI as Id, 2, "多出來的榻榻米,你拿去鋪。")),
    (["畫師小墨", "畫師青山"], ["我在畫你的房子。等屋頂上停了鳥再畫完。", "這裡的晚霞,我調了三天顏色還是調不像。"], (LANTERN as Id, 1, "畫壞的紙拿去糊了一盞燈,還是會亮的。")),
    (["茶師宗見", "茶師道安"], ["水要慢慢煮。急不得。", "改天來喝茶。茶碗我帶了兩個。"], (DISH0 + 7, 1, "配茶的飯糰,多捏了一個。")),
    (["樂師阿絃", "樂師小笛"], ["晚上練琴會不會吵到你?那我彈小聲一點。", "起風的時候,燈籠會自己打拍子。"], (SEED0 + 3, 2, "路上人家送的種子,我不會種。")),
    (["旅人信吉", "旅人千里"], ["五個地方我都走過了,最後停在這裡。", "以前一雙草鞋穿半個月,現在一雙穿好久了。"], (items::ARROW, 8, "路上撿的箭,我用不到了。")),
];

fn hash(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}
fn hash_lot(seed: u32, l: &Lot) -> u32 {
    hash(seed ^ (l.x as u32).wrapping_mul(0x8da6_b343), (l.z as u32).wrapping_mul(0xd816_3841))
}

/// 第 id 個住戶是誰(id = 第幾棟 × 2 + 第幾張床);沒有這個人就 None
pub fn who(seed: u32, homes: &[Lot], id: usize) -> Option<Who> {
    let (h, s) = (id / 2, id % 2);
    let lot = homes.get(h)?;
    if lot.k == STALL {
        // 同一個村子的四個攤位連著排,名字也連著
        let i = homes[..h].iter().rev().take_while(|l| l.k == STALL).count();
        let n = (hash_lot(seed, &homes[h - i]) >> 3) as usize + i;
        abode(homes, h)?;
        return (s == 0).then(|| Who { job: Job::Vendor, n: VENDOR[n % 6], look: 11, col: n % 3, size: 1.0 });
    }
    if lot.k == LODGE {
        // 照搬來的順序輪流,十二個都來過才會重複;搬走的也算,後面的人才不會變
        let i = homes[..h].iter().filter(|l| l.k >= LODGE).count() + seed as usize % 12;
        let (k, m) = (i % 6, i / 6 % 2);
        return (s == 0).then(|| Who { job: Job::Lodger(k as u8), n: LODGER[k].0[m], look: 12, col: k, size: [1.0, 0.95][m] });
    }
    if s >= build::rooms(lot.k)?.beds.len() {
        return None;
    }
    let mut n = (hash_lot(seed, lot) >> 3) as usize % 6;
    // 同一個村子前面的民家已經有人叫這個名字:換下一個
    if lot.k == HOUSE {
        let near = |l: &Lot| (l.x - lot.x).abs() < 130 && (l.z - lot.z).abs() < 130;
        let used: Vec<&str> = (0..h).rev().take_while(|&i| near(&homes[i])).filter_map(|i| who(seed, homes, i * 2 + s)).map(|q| q.n).collect();
        while used.contains(&dweller(seed, homes, h, s, n)?.n) {
            n = (n + 1) % 6;
        }
    }
    dweller(seed, homes, h, s, n)
}

/// 第 h 棟第 s 張床的人,用第 n 個名字
fn dweller(seed: u32, homes: &[Lot], h: usize, s: usize, n: usize) -> Option<Who> {
    Some(match (homes[h].k, s) {
        (HOUSE, _) => {
            // 民家兩間兩間算:先蓋的住婆婆,後蓋的住木匠;一家一個男孩、一家一個女孩
            let nth = homes[..h].iter().filter(|l| l.k == HOUSE).count();
            let second = nth % 2;
            let boy = (hash(seed, nth as u32 / 2) as usize + second) % 2 == 0;
            match (s, second) {
                (0, 0) => Who { job: Job::Granny, n: GRANNY[n], look: 5, col: n % 3, size: 0.92 },
                (0, _) => Who { job: Job::Carpenter, n: CARPENTER[n], look: 8, col: n % 2, size: 1.03 },
                _ if boy => Who { job: Job::Kid, n: BOY[n], look: 6, col: n % 3, size: 0.7 },
                _ => Who { job: Job::Kid, n: GIRL[n], look: 7, col: n % 3, size: 0.68 },
            }
        }
        (HALL, _) => Who { job: Job::Miko, n: MIKO[n], look: 9, col: 0, size: 0.97 },
        (TOWER, _) => Who { job: Job::Monk, n: MONK[n], look: 10, col: 0, size: 1.0 },
        _ => return None,
    })
}

/// 第 h 棟的人晚上回哪一棟:攤位的老闆住前面第四棟的民家(square::build 的順序),其他人就是那一棟
fn abode(homes: &[Lot], h: usize) -> Option<Lot> {
    let lot = *homes.get(h)?;
    if lot.k != STALL {
        return Some(lot);
    }
    h.checked_sub(4).map(|k| homes[k]).filter(|l| l.k == HOUSE)
}

/// 走多快(格/秒)
fn speed(j: Job) -> f32 {
    match j {
        Job::Granny => 1.3,
        Job::Carpenter => 2.0,
        Job::Kid => 3.0,
        Job::Miko => 1.7,
        Job::Monk => 1.5,
        Job::Vendor | Job::Lodger(_) => 1.8,
    }
}

/// 睡著了嗎(在家的人):晚上九點到早上六點前
pub fn bedtime(tod: f32) -> bool {
    !(0.24..0.875).contains(&tod)
}

/// 現在該在家嗎:天黑到天亮(每個人差一點點,不會同時出門),或外面在下雨。fest:今晚有祭典,逛到散場才回家
pub fn home_time(id: usize, tod: f32, wet: bool, fest: bool) -> bool {
    let off = (hash(id as u32, 77) % 100) as f32 / 100.0 * 0.03 - 0.015;
    let late = if fest { crate::festival::TO } else { 0.745 };
    wet || !(0.265 + off..late + off).contains(&tod)
}

#[derive(Clone, Debug)]
pub struct Dweller {
    pub id: usize,
    /// 腳底中心
    pub p: [f32; 3],
    pub a: f32,
    /// 走了多遠(腳前後擺)、擺多大 0..1
    pub ws: f32,
    pub amp: f32,
    /// 坐在被褥上睡覺
    pub sit: bool,
    /// 在門的裡面這一邊
    inside: bool,
    /// 接下來要踩的格子
    path: Vec<[i32; 3]>,
    /// 正在過的門(下半格);過完關上
    door: Option<[i32; 3]>,
    /// 還要站多久
    wait: f32,
    /// 有人在旁邊:已經停多久了
    held: f32,
    /// 連續幾次走不到
    lost: u8,
    /// 客人:房主傳來的位置和面向
    pub to: ([f32; 3], f32),
}

impl Dweller {
    pub fn new(id: usize, p: [f32; 3], a: f32) -> Dweller {
        Dweller { id, p, a, ws: 0.0, amp: 0.0, sit: false, inside: false, path: Vec::new(), door: None, wait: 0.0, held: 0.0, lost: 0, to: (p, a) }
    }
}

/// 這一刻村子裡的狀況
pub struct Town<'a> {
    pub seed: u32,
    pub homes: &'a [Lot],
    /// 村子的廣場:白天大家多半在這裡和大街上
    pub squares: &'a [Square],
    pub tod: f32,
    /// 今晚有祭典
    pub fest: bool,
    /// 那裡在下雨嗎
    pub wet: &'a dyn Fn(i32, i32) -> bool,
    /// 大家的腳(自己和一起玩的人)
    pub people: &'a [[f32; 3]],
    pub eyes: &'a [Eye],
    /// 站在門口會擋住門的其他東西(怪物、動物)
    pub block: &'a [[f32; 3]],
    /// 正在跟誰說話
    pub talk: &'a [usize],
    /// 正在補被打壞的哪一格(ruin.rs):大人都過去幫忙
    pub work: Option<[i32; 3]>,
}

#[derive(Resource, Default)]
pub struct Folks {
    /// 附近村子裡的住戶(走遠了就收起來)
    pub list: Vec<Dweller>,
    roll_t: f32,
    rng: u32,
    /// 過完了、等著關上的門,還能等幾秒
    shut: Vec<([i32; 3], f32)>,
    /// 打開過幾次對話(每次說不一樣的話)
    pub talks: u32,
}

fn cell(p: [f32; 3]) -> [i32; 3] {
    p.map(|v| v.floor() as i32)
}
fn mid(c: [i32; 3]) -> [f32; 3] {
    [c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5]
}
fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}
/// 站在哪一格(站在半磚上時腳比那一格低半格)
fn here(w: &World, p: [f32; 3]) -> Option<[i32; 3]> {
    path::cell_of(w, p).or_else(|| path::cell_of(w, [p[0], p[1] + 0.55, p[2]]))
}

/// (x, z) 這一點、高度 from 以下最高的地面(半磚、斜坡照它們的形狀)
fn floor_at(w: &World, x: f32, z: f32, from: f32) -> Option<f32> {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let (fx, fz) = (x - bx as f32, z - bz as f32);
    let top = from.floor() as i32;
    (Y0.max(top - 5)..=top).rev().find_map(|y| {
        let b = w.get(bx, y, bz);
        let hi = y as f32 + if solid(b) { span_hi(b, fx, fx, fz, fz) } else { return None };
        (hi <= from).then_some(hi)
    })
}

/// 一棟房子裡要走到的幾個地方:門(下半格)、門裡面那格、門前那格。門那裡被牆封起來就 None
fn way(w: &World, lot: &Lot) -> Option<lodge::Way> {
    if lot.k == LODGE {
        return lodge::way(w, lot.at(0, 0, 0));
    }
    let d = build::rooms(lot.k)?.door;
    let door = lot.at(d[0], d[1], d[2]);
    let inner = lot.at(d[0], d[1], d[2] + 1);
    let porch = path::cell_of(w, mid(lot.at(d[0], d[1], d[2] - 1)))?;
    let open = (0..2).all(|k| is_door(w.get(door[0], door[1] + k, door[2])) || !solid(w.get(door[0], door[1] + k, door[2])));
    (open && path::stand(w, inner[0], inner[1], inner[2])).then_some((door, inner, porch))
}
/// 住戶 id 的被褥在哪一格
fn bed(homes: &[Lot], id: usize) -> Option<[i32; 3]> {
    let lot = abode(homes, id / 2)?;
    if lot.k >= LODGE {
        return (lot.k == LODGE).then(|| lot.at(0, 0, 0));
    }
    let s = if homes[id / 2].k == STALL { 2 } else { id % 2 };
    let b = *build::rooms(lot.k)?.beds.get(s)?;
    Some(lot.at(b[0], b[1], b[2]))
}
/// 攤位後面老闆站的那格,和他面對的方向(大街)
fn behind(l: &Lot) -> ([i32; 3], f32) {
    let (c, f) = (l.at(1, 0, 1), l.at(1, 0, 0));
    (c, ((f[0] - c[0]) as f32).atan2((f[2] - c[2]) as f32))
}

/// 這一格是不是哪個攤位的檯子:回傳老闆的編號
pub fn stall_at(homes: &[Lot], c: [i32; 3]) -> Option<usize> {
    homes.iter().position(|l| l.k == STALL && (0..3).any(|x| l.at(x, 0, 0) == c)).map(|h| h * 2)
}
/// 老闆站在攤位後面嗎(不在就不能買賣)
pub fn minding(folks: &Folks, homes: &[Lot], id: usize) -> bool {
    let Some(l) = homes.get(id / 2) else { return false };
    folks.get(id).is_some_and(|d| flat(d.p, mid(behind(l).0)) < 3.0)
}

impl Folks {
    pub fn get(&self, id: usize) -> Option<&Dweller> {
        self.list.iter().find(|d| d.id == id)
    }
    fn rnd(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }

    /// 客人:房主傳來的(編號、位置、面向、坐著)。沒傳來的收起來
    pub fn follow(&mut self, rows: &[(usize, [f32; 3], f32, bool)]) {
        self.list.retain(|d| rows.iter().any(|r| r.0 == d.id));
        for &(id, p, a, sit) in rows {
            match self.list.iter_mut().find(|d| d.id == id) {
                Some(d) => (d.to, d.sit) = ((p, a), sit),
                None => {
                    let mut d = Dweller::new(id, p, a);
                    d.sit = sit;
                    self.list.push(d);
                }
            }
        }
    }
    /// 客人:滑到最後看到的地方(太遠就直接過去)。k 這一幀走幾成
    pub fn glide(&mut self, k: f32, dt: f32) {
        for d in &mut self.list {
            let (to, a) = d.to;
            let far = flat(to, d.p);
            let k = if far > 8.0 { 1.0 } else { k };
            for i in 0..3 {
                d.p[i] += (to[i] - d.p[i]) * k;
            }
            d.a = crate::people::wrap(d.a + crate::people::wrap(a - d.a) * k);
            let mv = far * k;
            d.ws += mv.min(1.0) * 4.5;
            d.amp += (if mv > dt * 0.5 && !d.sit { 1.0 } else { 0.0 } - d.amp) * (dt * 8.0).min(1.0);
        }
    }

    /// 往前走 h 秒。doors:這一步開或關了哪些門(放聲音用)
    pub fn tick(&mut self, w: &mut World, t: &Town, h: f32, doors: &mut Vec<[i32; 3]>) {
        self.roll_t -= h;
        if self.roll_t <= 0.0 {
            self.roll_t = 0.5;
            self.roll(w, t);
        }
        // 過完的門:門口沒有人了就關上
        for k in (0..self.shut.len()).rev() {
            self.shut[k].1 -= h;
            let (c, left) = self.shut[k];
            let busy = t.people.iter().any(|p| edit::in_doorway(c, *p, physics::PW, physics::PH))
                || t.block.iter().any(|p| edit::in_doorway(c, *p, 0.3, 1.2))
                || self.list.iter().any(|d| d.door == Some(c) || edit::in_doorway(c, d.p, 0.3, 1.8));
            if !busy && edit::set_door(w, c, false) {
                doors.push(c);
            }
            if !busy || left <= 0.0 {
                self.shut.swap_remove(k);
            }
        }
        // 找路一步最多一次
        let mut find = true;
        for i in 0..self.list.len() {
            self.step(w, t, i, h, &mut find, doors);
        }
    }

    /// 誰該出現(有人走近他家)、誰該收起來
    fn roll(&mut self, w: &World, t: &Town) {
        let near = |l: &Lot, r: f32| t.people.iter().any(|p| (p[0] - l.x as f32).hypot(p[2] - l.z as f32) < r);
        self.list.retain(|d| t.homes.get(d.id / 2).is_some_and(|l| near(l, FAR) && w.loaded(l.x, l.z)));
        // 一個都還沒有 = 剛走進來、剛開遊戲:直接站在外面,不用管有沒有人看到
        let fresh = self.list.is_empty();
        for h in (0..t.homes.len()).filter(|&h| near(&t.homes[h], NEAR)) {
            for id in h * 2..h * 2 + 2 {
                if who(t.seed, t.homes, id).is_some()
                    && self.get(id).is_none()
                    && let Some(d) = self.place(w, t, id, fresh)
                {
                    self.list.push(d);
                }
            }
        }
    }

    /// 剛出現的人在哪:該在家就在被褥上,白天多半已經在外面(不在誰眼前冒出來)
    fn place(&mut self, w: &World, t: &Town, id: usize, fresh: bool) -> Option<Dweller> {
        let b = bed(t.homes, id)?;
        let l = &abode(t.homes, id / 2)?;
        let loaded = |c: [i32; 3]| w.loaded(c[0], c[2]);
        if !loaded(b) {
            return None;
        }
        let home = home_time(id, t.tod, (t.wet)(l.x, l.z), t.fest);
        if !home && (self.rnd() < 0.65 || t.homes[id / 2].k == STALL) {
            for _ in 0..12 {
                if let Some(c) = self.stroll(w, t, id)
                    && (fresh || !in_sight(w, t.eyes, mid(c)))
                {
                    let mut d = Dweller::new(id, mid(c), self.rnd() * 6.28);
                    d.wait = self.rnd() * 6.0;
                    return Some(d);
                }
            }
        }
        // 屋裡:被褥那格站不住(房子被改過)就門裡面,再不行就門前面
        let way = way(w, l);
        let ok = |c: &[i32; 3]| path::stand(w, c[0], c[1], c[2]);
        let c = Some(b).filter(ok).or(way.map(|q| q.1));
        let mut d = Dweller::new(id, mid(c.or_else(|| path::cell_of(w, mid(l.at(5, 1, -2))).filter(|_| l.k < LODGE))?), 0.0);
        d.inside = c.is_some();
        d.wait = if home { 0.0 } else { self.rnd() * 25.0 };
        if home && c == Some(b) {
            sit(w, &mut d, l, b, who(t.seed, t.homes, id)?.size);
        }
        Some(d)
    }

    /// 白天想去哪裡走走:照工作挑一個地方,回傳站得住的那格
    fn stroll(&mut self, w: &World, t: &Town, id: usize) -> Option<[i32; 3]> {
        let j = who(t.seed, t.homes, id)?.job;
        let me = t.homes[id / 2];
        if let Some(c) = t.work.filter(|c| j != Job::Kid && (c[0] - me.x).abs().max((c[2] - me.z).abs()) < 60)
            && self.rnd() < 0.85
        {
            let (a, r) = (self.rnd() * std::f32::consts::TAU, 2.0 + self.rnd() * 3.0);
            let (x, z) = (c[0] + (a.cos() * r).round() as i32, c[2] + (a.sin() * r).round() as i32);
            let y = (me.y - 1..me.y + 3).find(|&y| path::stand(w, x, y, z));
            return y.map(|y| [x, y, z]).filter(|&c| !square::on_dais(t.squares, c));
        }
        // 一半以上的時候去廣場和大街
        let sq = t.squares.iter().filter(|_| j != Job::Vendor).find(|s| (s.x - me.x).abs().max((s.z - me.z).abs()) < 60);
        if let Some(q) = sq
            && self.rnd() < if t.fest && t.tod > 0.7 { 0.9 } else if j == Job::Miko { 0.35 } else { 0.6 }
        {
            let (r1, r2) = (self.rnd(), self.rnd());
            let [x, z] = if r1 < 0.6 {
                let (a, r) = (r2 * std::f32::consts::TAU, 3.0 + self.rnd() * 5.0);
                [(a.cos() * r).round() as i32, (a.sin() * r).round() as i32]
            } else {
                [(self.rnd() * 5.0) as i32 - 2, 9 + (r2 * 20.0) as i32]
            };
            let [x, z] = q.at(x, z);
            return village::stand(w, x, z).map(|y| [x, y, z]).filter(|&c| !square::on_dais(t.squares, c));
        }
        let front = |l: &Lot, n: i32| l.at(build::builds()[l.k].w / 2, 0, -n);
        // 同一個村子的其他房子
        let town: Vec<&Lot> = t.homes.iter().filter(|l| l.k < LODGE && (l.x - me.x).abs() < 130 && (l.z - me.z).abs() < 130).collect();
        let (r1, r2, r3) = (self.rnd(), self.rnd(), self.rnd());
        let kid = self.list.iter().find(|d| d.id != id && !d.inside && who(t.seed, t.homes, d.id).is_some_and(|q| q.job == Job::Kid)).map(|d| cell(d.p));
        let any = |v: &[&Lot]| v.get((r1 * v.len() as f32) as usize).map(|l| front(l, 4));
        let (c, r) = match j {
            Job::Granny => (front(&me, 5), 7.0),
            // 在門口附近走走
            Job::Lodger(_) => (way(w, &me)?.2, 10.0),
            Job::Miko => (front(&me, 5), 10.0),
            Job::Vendor => {
                let c = behind(&me).0;
                return path::stand(w, c[0], c[1], c[2]).then_some(c);
            }
            Job::Carpenter => (any(&town)?, 6.0),
            Job::Monk => (any(&town.iter().copied().filter(|l| l.k != HOUSE).collect::<Vec<_>>())?, 7.0),
            // 小孩:一半的時候跑去找另一個小孩
            Job::Kid => match kid.filter(|c| r1 < 0.5 && flat(mid(*c), mid([me.x, 0, me.z])) < 70.0) {
                Some(c) => (c, 4.0),
                None => (front(&me, 8), 18.0),
            },
        };
        let (a, r) = (r2 * std::f32::consts::TAU, r * r3.sqrt());
        let (x, z) = (c[0] + (a.cos() * r).round() as i32, c[2] + (a.sin() * r).round() as i32);
        // 自己家的屋頂上不去
        village::stand(w, x, z).filter(|y| !matches!(j, Job::Lodger(_)) || (y - c[1]).abs() < 3).map(|y| [x, y, z])
    }

    fn step(&mut self, w: &mut World, t: &Town, i: usize, h: f32, find: &mut bool, doors: &mut Vec<[i32; 3]>) {
        let id = self.list[i].id;
        let (Some(q), Some(lot)) = (who(t.seed, t.homes, id), abode(t.homes, id / 2)) else { return };
        let Some(bed) = bed(t.homes, id) else { return };
        let c0 = cell(self.list[i].p);
        if !w.loaded(c0[0], c0[2]) {
            return;
        }
        let wet = (t.wet)(lot.x, lot.z);
        let home = home_time(id, t.tod, wet, t.fest);
        let d = &mut self.list[i];
        d.amp -= d.amp * (h * 8.0).min(1.0);
        // 有人在旁邊(或正在說話):停下來。站在門口的時候不停,免得擋住門
        let close = t.people.iter().copied().filter(|p| flat(*p, d.p) < STOP_R && (p[1] - d.p[1]).abs() < 2.0).min_by(|a, b| flat(*a, d.p).total_cmp(&flat(*b, d.p)));
        let talk = t.talk.contains(&id);
        d.held = if close.is_some() { (d.held + h).min(STOP_T + 3.0) } else { (d.held - h).max(0.0) };
        if !d.sit && d.door.is_none() && (talk || close.is_some() && d.held < STOP_T) {
            if let Some(p) = close {
                turn(d, (p[0] - d.p[0]).atan2(p[2] - d.p[2]), h);
            }
            return;
        }
        if !d.path.is_empty() {
            let v = speed(q.job) * if wet && !d.inside { 1.5 } else { 1.0 };
            stride(w, d, v, h, q.size, doors);
            return;
        }
        // 走到了:過完門就把門關上
        if let Some(c) = d.door.take() {
            d.inside = !d.inside;
            self.shut.retain(|s| s.0 != c);
            self.shut.push((c, 20.0));
            return;
        }
        d.wait -= h;
        // 待在原地的(睡覺、顧攤位)不用找路,別佔掉這一步的機會
        if d.sit && home {
            return;
        }
        if q.job == Job::Vendor && !home && !d.sit {
            let (c, a) = behind(&t.homes[id / 2]);
            if cell(d.p) == c {
                if close.is_none() {
                    turn(d, a, h);
                }
                return;
            }
        }
        if d.wait > 0.0 || !*find {
            return;
        }
        // 接下來做什麼
        *find = false;
        let way = way(w, &lot);
        if d.sit {
            // 起床:從被褥上站起來
            d.sit = false;
            d.p = mid(bed);
            d.wait = 1.5;
            return;
        }
        let Some(at) = here(w, d.p) else {
            // 站的地方被挖掉、被埋住:回家重來(沒人看到的時候)
            d.lost = d.lost.saturating_add(1);
            d.wait = 1.0;
            if d.lost > 3 {
                self.back_home(w, t, i, &lot);
            }
            return;
        };
        let Some((door, inner, porch)) = way else {
            // 門前或門裡面站不住(房子被拆了、堵住了):就在外面晃
            d.wait = 4.0;
            d.inside = false;
            if let Some(c) = self.stroll(w, t, id) {
                self.go(w, t, i, at, c);
            }
            return;
        };
        // 現在要走到哪一格;到了要不要過門
        let (goal, cross) = match (home, d.inside) {
            (true, true) => (bed, None),
            (true, false) => (porch, Some(inner)),
            (false, true) => (inner, Some(porch)),
            (false, false) => {
                let r = self.rnd();
                match self.stroll(w, t, id) {
                    Some(c) => self.go(w, t, i, at, c),
                    None => return,
                }
                self.list[i].wait = match q.job {
                    Job::Kid => 0.5 + r * 3.0,
                    _ => 3.0 + r * 9.0,
                };
                return;
            }
        };
        if at == goal {
            d.lost = 0;
            match cross {
                Some(to) => {
                    if edit::set_door(w, door, true) {
                        doors.push(door);
                    }
                    d.door = Some(door);
                    d.path = vec![[door[0], door[1], door[2]], to];
                }
                None => sit(w, d, &lot, bed, q.size),
            }
            return;
        }
        let was = flat(d.p, mid(goal));
        self.go(w, t, i, at, goal);
        let d = &mut self.list[i];
        // 這次走完還是沒有比較近:走不到。幾次之後,沒人看到就直接回家
        if d.path.last().is_none_or(|c| *c != goal && flat(mid(*c), mid(goal)) > was - 2.0) {
            d.lost = d.lost.saturating_add(1);
            d.path.clear();
            d.wait = 1.5;
            if d.lost > 3 {
                self.back_home(w, t, i, &lot);
            }
        }
    }

    fn go(&mut self, w: &World, t: &Town, i: usize, from: [i32; 3], to: [i32; 3]) {
        self.list[i].path = path::find_dry(w, from, to, &|c| square::on_dais(t.squares, c)).unwrap_or_default();
    }

    /// 走不回去:兩邊都沒人看到的時候,直接出現在家裡
    fn back_home(&mut self, w: &World, t: &Town, i: usize, lot: &Lot) {
        let id = self.list[i].id;
        let Some(b) = bed(t.homes, id) else { return };
        if in_sight(w, t.eyes, self.list[i].p) || in_sight(w, t.eyes, mid(b)) || !path::stand(w, b[0], b[1], b[2]) {
            return;
        }
        let mut d = Dweller::new(id, mid(b), 0.0);
        d.inside = true;
        if home_time(id, t.tod, (t.wet)(lot.x, lot.z), t.fest) {
            sit(w, &mut d, lot, b, who(t.seed, t.homes, id).map_or(1.0, |q| q.size));
        }
        self.list[i] = d;
    }
}

/// 坐到被褥上:臉朝屋子中間,腳伸直(people.rs 畫成坐著)
fn sit(w: &World, d: &mut Dweller, lot: &Lot, b: [i32; 3], size: f32) {
    let low = w.get(b[0], b[1], b[2]) == BED;
    // 坐著時屁股在 0.6 高,被褥高 9/16
    d.p = [b[0] as f32 + 0.5, b[1] as f32 + if low { 0.5625 } else { 0.0 } - 0.6 * size, b[2] as f32 + 0.5];
    let c = mid(match lot.k {
        HOUSE => lot.at(4, 0, 3),
        HALL => lot.at(5, 0, 13),
        LODGE => lodge::foot(w, b),
        _ => lot.at(4, 0, 4),
    });
    let (dx, dz) = (c[0] - d.p[0], c[2] - d.p[2]);
    // 對齊四個方向:腳才會順著被褥
    d.a = if dx.abs() > dz.abs() { dx.signum() * std::f32::consts::FRAC_PI_2 } else if dz > 0.0 { 0.0 } else { std::f32::consts::PI };
    d.sit = true;
    d.path.clear();
}

fn turn(d: &mut Dweller, to: f32, h: f32) {
    d.a = crate::people::wrap(d.a + crate::people::wrap(to - d.a) * (h * 8.0).min(1.0));
}

/// 沿著要踩的格子走 h 秒。路被擋住了就停下來重新找
fn stride(w: &mut World, d: &mut Dweller, v: f32, h: f32, size: f32, doors: &mut Vec<[i32; 3]>) {
    let c = d.path[0];
    if let Some(door) = d.door {
        // 走到一半被人關上:再打開
        if edit::set_door(w, door, true) {
            doors.push(door);
        }
    } else if !path::stand(w, c[0], c[1], c[2]) {
        d.path.clear();
        d.wait = 0.4;
        return;
    }
    let (dx, dz) = (c[0] as f32 + 0.5 - d.p[0], c[2] as f32 + 0.5 - d.p[2]);
    let left = dx.hypot(dz);
    let go = v * h;
    if left <= go {
        (d.p[0], d.p[2]) = (c[0] as f32 + 0.5, c[2] as f32 + 0.5);
        d.path.remove(0);
    } else {
        d.p[0] += dx / left * go;
        d.p[2] += dz / left * go;
        turn(d, dx.atan2(dz), h);
    }
    d.ws += go * 4.5 / size;
    d.amp += (1.0 - d.amp) * (h * 16.0).min(1.0);
    let from = d.p[1].max(c[1] as f32) + 0.6;
    if let Some(y) = floor_at(w, d.p[0], d.p[2], from) {
        let k = (y - d.p[1]) * (h * 14.0).min(1.0);
        d.p[1] = if (y - d.p[1]).abs() < 0.02 { y } else { d.p[1] + k };
    }
}

/// 準心指著的住戶(4 格內,比方塊近):回傳編號
pub fn pick(folks: &Folks, seed: u32, homes: &[Lot], eye: [f32; 3], look: [f32; 3], block: f32) -> Option<usize> {
    let mut best = None;
    let mut t_max = 4.0f32.min(block);
    for d in &folks.list {
        let Some(q) = who(seed, homes, d.id) else { continue };
        let [x, y, z] = d.p;
        let (r, y0) = (0.38 * q.size.max(0.8), if d.sit { y + 0.5 * q.size } else { y });
        let t = crate::pets::ray_box(eye, look, [x - r, y0, z - r], [x + r, y + 1.95 * q.size, z + r]);
        if t < t_max {
            t_max = t;
            best = Some(d.id);
        }
    }
    best
}

// ---- 每天的事 ----

/// 今天有什麼事:只聊天 · 送你東西 · 想要 n 個什麼(給金幣和一點東西)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deal {
    Chat,
    Gift(Id, u16, &'static str),
    Want { id: Id, n: u32, coins: u32, extra: (Id, u16), why: &'static str },
}

/// 他們拜託的東西:(什麼, 幾個, 給多少金幣, 他說的話)。都是一天之內挖得到、釣得到、做得出來的
const WANT_G: [(Id, u32, u32, &str); 2] = [(WOOD as Id, 6, 40, "灶裡沒柴了,晚上又冷。"), (fish::FISH0, 1, 40, "好久沒吃到鯽魚了,真想念那個味道。")];
const WANT_C: [(Id, u32, u32, &str); 4] = [
    (WOOD as Id, 10, 55, "倉庫裡的木頭用完了,活都停下來了。"),
    (STONE as Id, 16, 60, "想幫神社補一段石階,石頭不夠。"),
    (BAMBOO as Id, 6, 50, "要編新的竹籬,竹子得要新鮮的。森林那邊有竹林。"),
    (items::COAL_ITEM, 5, 60, "修工具要生火,煤炭用光了。"),
];
const WANT_K: [(Id, u32, u32, &str); 3] =
    [(BAMBOO as Id, 3, 30, "我想做竹蜻蜓!竹子長在森林裡!"), (fish::FISH0, 1, 40, "我想看看魚長什麼樣子!"), (SAND as Id, 6, 25, "我要堆一座大大的城!")];
const WANT_M: [(Id, u32, u32, &str); 3] =
    [(TORCH as Id, 6, 50, "參道晚上太暗了,想多點幾盞燈。"), (items::DARK_CORE, 2, 70, "把暗核交給我吧,我來淨化它。"), (SUSUKI as Id, 4, 40, "想在神前供一把芒草。砂丘那邊長了很多。")];
const WANT_B: [(Id, u32, u32, &str); 3] =
    [(PAVING as Id, 8, 50, "塔前的石板裂了幾塊,想換新的。"), (items::COAL_ITEM, 4, 50, "香爐的炭快燒完了。"), (LANTERN as Id, 1, 45, "塔裡最上面那盞燈壞了。")];

const WANT_L: [(Id, u32, u32, &str); 4] = [
    (PLANK as Id, 8, 45, "想釘個架子放行李。"),
    (items::COAL_ITEM, 4, 50, "爐子快熄了。"),
    (fish::FISH0, 1, 40, "搬來之後還沒吃過魚。"),
    (TORCH as Id, 4, 40, "屋裡想再亮一點。"),
];

/// 民家給的吃的(都是回一點血的家常菜)
const FOOD: [usize; 6] = [0, 1, 2, 7, 25, 28];

/// 住戶 id 在第 day 天的事。first:第一次見面(一定有見面禮);found:世界裡發現過的作物
pub fn deal(j: Job, id: usize, seed: u32, day: u32, first: bool, found: &[usize]) -> Deal {
    let h = hash(seed ^ day.wrapping_mul(0x1f35_7a11), id as u32 + 1);
    let r = (h >> 8) as usize;
    let food = DISH0 + FOOD[r % FOOD.len()] as Id;
    let seeds = SEED0 + (r % 8) as Id;
    if j != Job::Vendor && (first || h % 4 == 0) {
        return match j {
            Job::Granny => Deal::Gift(food, 1, "剛做好的,帶著路上吃。"),
            Job::Carpenter if r % 2 == 0 => Deal::Gift(PLANK as Id, 8, "這些是多的材料,你拿去用。"),
            Job::Carpenter => Deal::Gift(TORCH as Id, 4, "晚上做工用的燈,分你幾盞。"),
            Job::Kid if r % 2 == 0 => Deal::Gift(items::BAIT0, 2, "我挖到的蚯蚓!送你!"),
            Job::Kid => Deal::Gift(seeds, 2, "我在路上撿到的種子!給你種!"),
            Job::Miko if r % 3 == 0 => Deal::Gift(LANTERN as Id, 1, "晚上走夜路,帶著它吧。"),
            Job::Miko => Deal::Gift(NAIL as Id, 1, "釘在家門口,怪物就不敢靠近。"),
            // 卷軸只有第一次見面給
            Job::Monk if first => Deal::Gift(items::SCROLL, 1, "相逢就是有緣,這卷給你。"),
            Job::Monk => Deal::Gift(DISH0 + 2, 1, "寺裡只有白飯,別嫌棄。"),
            Job::Lodger(k) => {
                let (id, n, why) = LODGER[k as usize % 6].2;
                Deal::Gift(id, n, why)
            }
            Job::Vendor => Deal::Chat,
        };
    }
    if h % 4 == 3 || j == Job::Vendor {
        return Deal::Chat;
    }
    let of = |l: &[(Id, u32, u32, &'static str)], extra: (Id, u16)| {
        let (id, n, coins, why) = l[r % l.len()];
        Deal::Want { id, n, coins, extra, why }
    };
    match j {
        // 婆婆多半想要菜:發現過的作物
        Job::Granny if r % 3 > 0 && !found.is_empty() => {
            let c = found[(r >> 4) % found.len()];
            Deal::Want { id: CROP_ITEM0 + c as Id, n: 3, coins: (CROPS[c].p * 9 / 2).clamp(30, 300), extra: (food, 1), why: "今天想煮點東西,家裡剛好沒有這個。" }
        }
        Job::Granny => of(&WANT_G, (food, 1)),
        Job::Carpenter => of(&WANT_C, (PLANK as Id, 8)),
        Job::Kid => of(&WANT_K, if r % 2 == 0 { (items::BAIT0, 2) } else { (seeds, 2) }),
        Job::Miko => of(&WANT_M, (NAIL as Id, 1)),
        Job::Monk => of(&WANT_B, (DISH0 + 2, 1)),
        Job::Lodger(k) => of(&WANT_L, (LODGER[k as usize % 6].2.0, 1)),
        Job::Vendor => Deal::Chat,
    }
}

fn lines(j: Job) -> &'static [&'static str] {
    match j {
        Job::Granny => &[
            "哎呀,有年輕人來陪我說話,真好。",
            "吃飽了沒?出門在外,別餓著肚子。",
            "我年輕的時候,這一帶到處都是櫻花。",
            "天黑了就早點回來,村子裡有燈,怪物不敢進來。",
            "屋裡箱子的東西想吃就拿,放著也是放著。",
            "你背上那個印記,跟我奶奶說過的故事一模一樣。",
        ],
        Job::Carpenter => &[
            "這村子的拉門都是我裝的。六塊木板就能做一扇。",
            "蓋房子先看地平不平。地不平,什麼都是歪的。",
            "市集有賣藍圖,對著地面按右鍵,一棟就蓋好了。",
            "屋頂要做斜的,雪才會自己滑下來。",
            "鋸子又鈍了……沒事,磨一磨就好。",
            "看你手上的繭,也是常常動手做東西的人吧?",
        ],
        Job::Kid => &[
            "你背上的翅膀是真的嗎?可以摸一下嗎?",
            "我們在比誰跑得快!你要不要一起?",
            "我長大要當獵人,把大唐傘打倒!",
            "我昨天在水邊看到好大一條魚!真的!",
            "你可以教我飛嗎?一下下就好!",
            "大人說晚上不可以出去。可是我都睡不著……",
            "聽說釣魚會釣到藏寶圖!我釣了好久,都只有小魚。",
        ],
        Job::Miko => &[
            "願你一路平安。",
            "這間神社守著村子,所以怪物進不來。",
            "結界釘釘三根以上圍成一圈,裡面就很安全。",
            "暗核本來是不好的東西,用對了地方,也能變成力量。",
            "對著祠按右鍵,就能到別座祠去。路上小心。",
            "神明喜歡安靜的人,也喜歡會掃地的人。",
        ],
        Job::Monk => &[
            "走慢一點,路邊的花才看得清楚。",
            "地城最深的地方有寶箱,也有很多不想讓你拿走的東西。",
            "心靜下來,連怪物的腳步聲都聽得見。",
            "黃泉的入口是一座朱紅的鳥居。沒準備好,別往下走。",
            "掃地也好,煮飯也好,都是修行。",
            "這座塔有五層,每天爬上爬下,膝蓋不太好了。",
            "地城的寶箱裡常有一張舊地圖。照著走,到了就往下挖。",
        ],
        Job::Vendor => &["歡迎光臨!"],
        Job::Lodger(_) => &[
            "這房子是你蓋的吧?風吹不進來,我很喜歡。",
            "那天遠遠看到這裡有燈,就走過來了。",
            "要是多個鄰居就好了。再放一張床吧?",
        ],
    }
}
/// 這個人平常會說的話:搬來住的多自己的兩句
fn say(j: Job) -> Vec<&'static str> {
    let own = if let Job::Lodger(k) = j { &LODGER[k as usize % 6].1[..] } else { &[] };
    own.iter().chain(lines(j)).copied().collect()
}
/// 下雨天在家
fn rainy(j: Job) -> &'static str {
    match j {
        Job::Granny => "下雨了,進來躲一下吧。茶還是熱的。",
        Job::Carpenter => "下雨天沒辦法上工,乾脆在家磨鋸子。",
        Job::Kid => "下雨好無聊喔……你陪我說說話嘛。",
        Job::Miko => "雨水會把參道洗乾淨,也不是壞事。",
        Job::Monk => "聽,雨打在瓦上的聲音,多好。",
        Job::Vendor => "下雨天不擺攤,等雨停吧。",
        Job::Lodger(_) => "下雨了。有屋頂真好。",
    }
}
/// 傍晚回到家,還沒睡
fn evening(j: Job) -> &'static str {
    match j {
        Job::Granny => "今天也平平安安過完了。你也早點休息。",
        Job::Carpenter => "忙了一天,腰都直不起來了。",
        Job::Kid => "再玩一下下就去睡!真的只有一下下!",
        Job::Miko => "晚課剛做完。外面天黑了,路上小心。",
        Job::Monk => "天色暗了。村子裡安全,在這裡歇一晚吧。",
        Job::Vendor => "收攤了,明天再來吧!",
        Job::Lodger(_) => "回到家看到燈亮著,心裡就踏實了。",
    }
}
fn asleep(j: Job) -> &'static str {
    match j {
        Job::Granny => "(揉揉眼睛)……這麼晚了,還沒睡啊?",
        Job::Carpenter => "呼……呼……嗯?明天再說吧,明天一早還要上工。",
        Job::Kid => "我才沒有睡著……呼……",
        Job::Miko => "……這麼晚了,發生什麼事了嗎?",
        Job::Monk => "……夜裡的風聲,也是一種經文。早點休息吧。",
        Job::Vendor => "……收攤了……明天請早……",
        Job::Lodger(_) => "……嗯?房東?……明天再聊……",
    }
}
/// 百鬼夜行那天的白天
fn omen(j: Job) -> &'static str {
    match j {
        Job::Granny => "今晚是百鬼夜行,天黑前一定要回來。村子裡有燈,牠們進不來。",
        Job::Carpenter => "今晚門要關好。外面妖怪排著隊走,可不是鬧著玩的。",
        Job::Kid => "今晚妖怪會排隊走路!我好想看……可是大人說不可以。",
        Job::Miko => "今晚是百鬼夜行。想出去打的話,先把吃的和武器備齊。",
        Job::Monk => "每七天一次,百鬼夜行。不想碰上,睡一覺就過去了。",
        Job::Vendor => "今晚是百鬼夜行,要補貨趁現在!",
        Job::Lodger(_) => "今晚是百鬼夜行。你早點回來,門我會關好。",
    }
}
/// 百鬼夜行的時候
fn parade(j: Job) -> &'static str {
    match j {
        Job::Granny => "外面是百鬼夜行,今晚就待在村子裡吧。",
        Job::Carpenter => "你聽,外面一堆腳步聲。天亮前我可不出去。",
        Job::Kid => "我從窗戶看到好多妖怪!你打得贏嗎?",
        Job::Miko => "今晚的妖怪身上帶著好東西,但是數量很多,別逞強。",
        Job::Monk => "天一亮牠們就散了。撐不住的話,回村子裡來。",
        Job::Vendor => "今晚不做生意了,外面太嚇人。",
        Job::Lodger(_) => "外面腳步聲好多。還好牆蓋得夠厚。",
    }
}
/// 祭典那天
fn fest(j: Job) -> &'static str {
    match j {
        Job::Granny => "今晚有祭典,我把壓箱底的和服都翻出來了。",
        Job::Carpenter => "廣場的燈籠是我掛的,好看吧?晚上還有煙火!",
        Job::Kid => "祭典!祭典!今天可以晚一點睡!",
        Job::Miko => "祭典是給神明看的,也是給大家看的。玩得開心點。",
        Job::Monk => "一年到頭,就這幾個晚上塔裡聽得到笑聲。真好。",
        Job::Vendor => "祭典攤位開到九點多,慢慢逛!",
        Job::Lodger(_) => "聽說今晚村子有祭典,要不要一起去看?",
    }
}
fn thanks(j: Job) -> &'static str {
    match j {
        Job::Granny => "你真是個好孩子,謝謝你。",
        Job::Carpenter => "幫了大忙!改天幫你修屋頂。",
        Job::Kid => "哇!謝謝你!你最好了!",
        Job::Miko => "謝謝你。神明都看在眼裡。",
        Job::Monk => "多謝施主,功德無量。",
        Job::Vendor => "多謝惠顧!",
        Job::Lodger(_) => "謝謝你,房東。",
    }
}

/// 世界裡發現過的作物
pub fn found(f: &crate::farm::Farm) -> Vec<usize> {
    (0..CROPS.len()).filter(|&c| f.known(c)).collect()
}

/// 這個人今天的事(幫過忙的就是 None)
pub fn today(q: &Quests, who: &Who, id: usize, seed: u32, day: u32, found: &[usize]) -> Option<Deal> {
    let last = q.folk.get(&(id as u32));
    (last != Some(&day)).then(|| deal(who.job, id, seed, day, last.is_none(), found))
}

/// 頭上:'✓' 有東西可以交、'!' 今天有事找你、' ' 沒有
pub fn mark(q: &Quests, who: &Who, id: usize, seed: u32, day: u32, found: &[usize], count: &dyn Fn(Id) -> u32) -> char {
    match today(q, who, id, seed, day, found) {
        None | Some(Deal::Chat) => ' ',
        Some(Deal::Want { id, n, .. }) if count(id) >= n => '✓',
        Some(_) => '!',
    }
}

/// 他現在在做什麼(決定說什麼話)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Out,
    Rain,
    Evening,
    Asleep,
    /// 今晚、現在是百鬼夜行(talkui 看時鐘換的)
    Omen,
    Parade,
    /// 今晚、現在是祭典
    Fest,
    /// 房子被打壞了,正在補
    Mend,
}
pub fn mood(sit: bool, tod: f32) -> Mood {
    match sit {
        false => Mood::Out,
        true if bedtime(tod) => Mood::Asleep,
        // 白天坐在家裡 = 外面在下雨
        true if (0.28..0.73).contains(&tod) => Mood::Rain,
        true => Mood::Evening,
    }
}

/// 說話:(他說的話, 卡片)。卡片的按鈕:'g' 收下、'i' 交東西、' ' 還不夠
#[allow(clippy::too_many_arguments)]
pub fn talk(q: &Quests, who: &Who, id: usize, seed: u32, day: u32, talks: u32, mood: Mood, creative: bool, job: bool, found: &[usize], count: &dyn Fn(Id) -> u32) -> (String, Vec<Card>) {
    let l = say(who.job);
    let hi = match mood {
        Mood::Asleep => asleep(who.job),
        Mood::Rain => rainy(who.job),
        Mood::Evening => evening(who.job),
        Mood::Omen => omen(who.job),
        Mood::Parade => parade(who.job),
        Mood::Fest => fest(who.job),
        Mood::Mend => ["再遞兩片瓦給我!天黑前要補完。", "房子壞了可以再蓋,人沒事就好。", "你放的東西我們都沒動,放心。"][id % 3],
        // 每次說話換一句
        Mood::Out => l[(hash(day, id as u32) as usize / 16 + talks as usize) % l.len()],
    };
    if creative {
        return (hi.into(), vec![]);
    }
    let hi = if q.folk.contains_key(&(id as u32)) { hi.to_string() } else { format!("初次見面,我是{}。{hi}", who.n) };
    match today(q, who, id, seed, day, found) {
        None => (format!("{}\n{hi}", thanks(who.job)), vec![]),
        Some(Deal::Chat) => (hi, vec![]),
        Some(Deal::Gift(it, n, why)) => {
            let c = Card { id: "gift".into(), act: 'g', title: format!("{} ×{n}", items::name(it)), steps: vec![], reward: String::new(), verb: "收下".into() };
            (format!("{hi}\n{why}"), vec![c])
        }
        Some(Deal::Want { id: it, n, coins, extra, why }) => {
            let have = count(it);
            let nm = items::name(it);
            let c = Card {
                id: "want".into(),
                act: if have >= n { 'i' } else { ' ' },
                title: format!("帶 {n} 個{nm}來"),
                steps: vec![format!("背包裡有 {have} 個。今天之內都可以")],
                reward: reward_text((coins, coins >> 1, extra.0, extra.1), job),
                verb: if have >= n { format!("交出{nm}×{n}") } else { format!("還差 {} 個", n - have) },
            };
            (format!("{hi}\n{why}"), vec![c])
        }
    }
}

/// 每一幀:房主(或自己一個人玩)讓附近村子的住戶走動
#[allow(clippy::too_many_arguments)]
pub fn tick(
    time: Res<Time>,
    mut folks: ResMut<Folks>,
    mut world: ResMut<World>,
    (story, terrain, clock, net, mobs): (Res<crate::Story>, Res<crate::Terrain>, Res<crate::Clock>, Res<crate::mp::Net>, Res<crate::mobs::Mobs>),
    inv: Res<crate::ui::Inv>,
    mut sfx: ResMut<crate::sfx::Sfx>,
    me: Single<&crate::Me>,
    others: Query<&crate::mp::Other>,
    (mob_q, pets): (Query<&crate::mobs::Mob>, crate::pets::PetsRef),
) {
    if net.guest() || !me.ready || story.homes.is_empty() {
        return;
    }
    let people: Vec<[f32; 3]> = std::iter::once(me.body.pos).chain(others.iter().map(|o| o.p)).collect();
    let tg = &terrain.0;
    let wet = |x: i32, z: i32| crate::weather::wet(clock.wx[(tg.region_at_world(x, z) as usize).min(4)]);
    let talk: Vec<usize> = inv.dweller().into_iter().chain(others.iter().filter_map(|o| o.talk)).collect();
    // 有門等著關的時候才要看門口有沒有怪物、動物
    let block: Vec<[f32; 3]> = if folks.shut.is_empty() { Vec::new() } else { mob_q.iter().map(|m| [m.x, m.y, m.z]).chain(pets.view().0.iter().map(|p| [p.x, p.y, p.z])).collect() };
    let t = Town { seed: tg.seed, homes: &story.homes, squares: &story.squares, tod: clock.tod, fest: crate::festival::of(clock.day), wet: &wet, people: &people, eyes: &mobs.eyes, block: &block, talk: &talk, work: story.ruin.now };
    let mut doors = Vec::new();
    // 時間快轉、卡住一下的時候也不會一步跨太遠
    let dt = time.delta_secs().min(0.1);
    folks.tick(&mut world, &t, dt, &mut doors);
    for c in doors {
        sfx.at(crate::sound::Snd::Door, crate::act::mid([c[0], c[1] + 1, c[2]]));
    }
}
