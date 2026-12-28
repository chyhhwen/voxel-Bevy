//! 進度和成就:跟著你,像最高分一樣。開新世界也留著(存在 saves/ 底下,不在世界的資料夾裡)。
//! 有算數的事發生就記一筆(創造模式不算);每 2 秒也看一下世界和職業已經顯示的(發現的作物、圖鑑、
//! 等級、派系、穿過最好的裝備)。照網頁版 note / progCheck / ACH 移過來。

use crate::arena::{ROUNDS, YOMI};
use crate::fish::FISH;
use crate::mobs::KINDS;

/// 算數的事
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    /// 打倒一隻(種類)
    Kill(usize),
    /// 打倒地區的 Boss
    Boss(usize),
    /// 走進一個地區
    Reg(usize),
    Harv,
    Cook,
    /// 在市集賣到多少金幣
    Sold(u32),
    Tame,
    Feed,
    Build,
    /// 完成村民的日常任務
    Qd,
    /// 走進地區地城的寶箱房
    Dun(usize),
    /// 釣到一條魚(在不在地底湖)
    Fish(usize),
    /// 走到無名神社
    Sky,
}

/// 五個地區自己的怪(種類編號,照地區排)
pub const REG_MOBS: [usize; 5] = [4, 5, 6, 7, 8];
/// 黃泉那章要打的:骨武者(0 以下到處都有)
pub const YOMI_MOB: usize = 14;

#[derive(Clone, Debug, Default, PartialEq)]
#[derive(bevy::prelude::Resource)]
pub struct Prog {
    pub kill: u32,
    pub kk: Vec<u32>,
    pub boss: [u32; 5],
    pub reg: u8,
    pub harv: u32,
    pub cook: u32,
    pub sold: u32,
    pub tame: u32,
    pub build: u32,
    pub qd: u32,
    pub dun: u8,
    /// 穿過最好的稀有度(−1 還沒穿過)
    pub gr: i32,
    /// 遇到的彩蛋(egg.rs;一個位元一個,拿到成就就記住了,不另外存)
    pub egg: u8,
    /// 拿到的成就:第幾天拿到的(0 還沒)
    pub got: Vec<u32>,
    /// 魚圖鑑:每種魚釣過幾條
    pub fish: [u32; FISH.len()],
}

/// 2 秒看一次的:世界、職業、寵物現在的樣子
#[derive(Clone, Copy, Default)]
pub struct Ctx {
    pub quest_ch: u32,
    pub crops: u32,
    pub crops_all: u32,
    pub tamed_kinds: u32,
    pub pets_all: u32,
    /// 收服了幾種妖怪
    pub band: u32,
    /// 自己蓋的房子裡住了幾個人
    pub lodgers: u32,
    pub lv: u32,
    pub lv_max: u32,
    pub facs: u32,
    /// 強化 Boss:打到最深的第幾輪、五輪都打完的有幾隻
    pub round: u32,
    pub round_all: u32,
}

pub struct Ach {
    pub id: &'static str,
    pub n: &'static str,
    pub d: &'static str,
    pub v: fn(&Prog, &Ctx) -> u32,
    pub goal: fn(&Ctx) -> u32,
    pub cat: usize,
}

pub const CATS: [&str; 6] = ["探索", "戰鬥", "種田", "寵物", "職業", "生活"];

fn bits(v: u8) -> u32 {
    v.count_ones()
}
fn bosses(p: &Prog) -> u32 {
    p.boss.iter().filter(|&&b| b > 0).count() as u32
}

macro_rules! ach {
    ($id:expr, $n:expr, $d:expr, $v:expr, $goal:expr, $cat:expr) => {
        Ach { id: $id, n: $n, d: $d, v: $v, goal: $goal, cat: $cat }
    };
}

pub const ACH: [Ach; 44] = [
    ach!("out", "踏出草原", "走進草原以外的地區", |p, _| bits(p.reg & 30), |_| 1, 0),
    ach!("reg5", "五區走透透", "五個地區都去過", |p, _| bits(p.reg), |_| 5, 0),
    ach!("dun1", "地城探險", "走到一座地城最深處的寶箱房", |p, _| bits(p.dun), |_| 1, 0),
    ach!("dun5", "地城制霸", "五個地區的地城都走到底", |p, _| bits(p.dun), |_| 5, 0),
    ach!("hero", "村子的英雄", "完成村長主線的前五章", |_, c| c.quest_ch, |_| 5, 0),
    ach!("k1", "第一戰", "打倒一隻怪物", |p, _| p.kill, |_| 1, 1),
    ach!("k100", "怪物獵人", "打倒 100 隻怪物", |p, _| p.kill, |_| 100, 1),
    ach!("k500", "怪物剋星", "打倒 500 隻怪物", |p, _| p.kill, |_| 500, 1),
    ach!("kreg", "五區清道夫", "五個地區自己的怪各打倒一隻", |p, _| REG_MOBS.iter().filter(|&&k| p.kk.get(k).copied().unwrap_or(0) > 0).count() as u32, |_| 5, 1),
    ach!("b1", "王者之路", "打倒一隻 Boss", |p, _| bosses(p), |_| 1, 1),
    ach!("b5", "五王討伐", "五隻 Boss 都打倒過", |p, _| bosses(p), |_| 5, 1),
    ach!("yomi", "黃泉歸來", "打倒黃泉的餓者髑髏", |p, _| p.kk.get(17).copied().unwrap_or(0), |_| 1, 1),
    ach!("self", "勝過自己", "在無名神社打贏自己的影子", |p, _| p.kk.get(crate::shadow::KIND).copied().unwrap_or(0), |_| 1, 1),
    ach!("end", "回家", "打倒暗核,把族人帶回來", |p, _| p.kk.get(crate::cloud::CORE).copied().unwrap_or(0), |_| 1, 1),
    ach!("r1", "再戰一場", "打倒一隻強化 Boss", |_, c| c.round, |_| 1, 1),
    ach!("r5", "愈戰愈勇", "同一隻 Boss 的五輪強化都打完", |_, c| c.round, |_| ROUNDS as u32, 1),
    ach!("r30", "百戰鬼神", "六隻 Boss 的五輪強化全部打完", |_, c| c.round_all, |_| YOMI as u32 + 1, 1),
    ach!("h1", "第一次收成", "收成一次作物", |p, _| p.harv, |_| 1, 2),
    ach!("h200", "大豐收", "收成 200 次", |p, _| p.harv, |_| 200, 2),
    ach!("c16", "培育家", "這個世界發現 16 種作物", |_, c| c.crops, |_| 16, 2),
    ach!("c32", "作物大全", "32 種作物全部發現", |_, c| c.crops, |c| c.crops_all, 2),
    ach!("ck1", "小廚師", "做一道料理", |p, _| p.cook, |_| 1, 2),
    ach!("ck50", "大廚", "做 50 道料理", |p, _| p.cook, |_| 50, 2),
    ach!("t1", "好朋友", "馴服一隻動物", |p, c| p.tame.max(c.tamed_kinds), |_| 1, 3),
    ach!("t5", "小小牧場", "圖鑑裡馴服過 5 種", |_, c| c.tamed_kinds, |_| 5, 3),
    ach!("t13", "動物大師", "13 種動物都馴服過", |_, c| c.tamed_kinds, |c| c.pets_all, 3),
    ach!("y1", "結緣", "收服一隻妖怪", |_, c| c.band, |_| 1, 3),
    ach!("y12", "百鬼之主", "12 種妖怪都收服", |_, c| c.band, |_| crate::band::all() as u32, 3),
    ach!("lv5", "初出茅廬", "升到 Lv 5", |_, c| c.lv, |_| 5, 4),
    ach!("lv15", "獨當一面", "升到 Lv 15", |_, c| c.lv, |_| 15, 4),
    ach!("lv30", "傳奇冒險者", "升到 Lv 30", |_, c| c.lv, |c| c.lv_max, 4),
    ach!("fac", "入門弟子", "選一個派系", |_, c| c.facs, |_| 1, 4),
    ach!("g2", "好裝備", "穿上稀有(藍)以上的裝備", |p, _| (p.gr >= 2) as u32, |_| 1, 4),
    ach!("g4", "傳說之力", "穿上傳說(橙)裝備", |p, _| (p.gr >= 4) as u32, |_| 1, 4),
    ach!("g5", "神話降臨", "穿上神話(紅)裝備", |p, _| (p.gr >= 5) as u32, |_| 1, 4),
    ach!("s1k", "小有積蓄", "在市集賣到 1,000 金幣", |p, _| p.sold, |_| 1000, 5),
    ach!("s10k", "大富翁", "在市集賣到 10,000 金幣", |p, _| p.sold, |_| 10000, 5),
    ach!("bp", "建築師", "用藍圖蓋好一棟建築", |p, _| p.build, |_| 1, 5),
    ach!("home", "房東", "有人搬進你蓋的房子", |_, c| c.lodgers, |_| 1, 5),
    ach!("egg0", "你叫什麼名字", "櫻花村的夜裡,有人站在井邊", |p, _| (p.egg & 1) as u32, |_| 1, 5),
    ach!("egg1", "只有牠記得", "沒有天亮的地方,有人聽到貓叫", |p, _| (p.egg >> 1 & 1) as u32, |_| 1, 5),
    ach!("egg2", "三個人的位子", "城的後面,再往下一點", |p, _| (p.egg >> 2 & 1) as u32, |_| 1, 5),
    ach!("egg3", "第一次飛", "雲上面最高的地方", |p, _| (p.egg >> 3 & 1) as u32, |_| 1, 5),
    ach!("qd10", "好鄰居", "完成 10 個村民的日常任務", |p, _| p.qd, |_| 10, 5),
];

impl Prog {
    pub fn new() -> Prog {
        Prog { kk: vec![0; KINDS.len()], gr: -1, got: vec![0; ACH.len()], ..Default::default() }
    }

    /// 有算數的事發生了
    pub fn note(&mut self, e: Ev) {
        match e {
            Ev::Kill(k) => {
                self.kill += 1;
                if let Some(c) = self.kk.get_mut(k) {
                    *c += 1;
                }
            }
            Ev::Boss(r) if r < 5 => self.boss[r] += 1,
            Ev::Reg(r) if r < 8 => self.reg |= 1 << r,
            Ev::Harv => self.harv += 1,
            Ev::Cook => self.cook += 1,
            Ev::Sold(n) => self.sold = self.sold.saturating_add(n),
            Ev::Tame => self.tame += 1,
            Ev::Build => self.build += 1,
            Ev::Qd => self.qd += 1,
            Ev::Fish(k) if k < FISH.len() => self.fish[k] += 1,
            Ev::Dun(r) if r < 8 => self.dun |= 1 << r,
            _ => {}
        }
    }

    /// 新達成的成就(記下是第幾天)
    pub fn check(&mut self, c: &Ctx, day: u32) -> Vec<usize> {
        let mut out = Vec::new();
        for (k, a) in ACH.iter().enumerate() {
            if self.got[k] == 0 && (a.v)(self, c) >= (a.goal)(c) {
                self.got[k] = day.max(1);
                out.push(k);
            }
        }
        out
    }

    pub fn regions(&self) -> u32 {
        bits(self.reg)
    }
    pub fn bosses(&self) -> u32 {
        bosses(self)
    }
    pub fn got_n(&self) -> usize {
        self.got.iter().filter(|&&d| d > 0).count()
    }

    pub fn to_text(&self) -> String {
        let mut s = format!(
            "prog1\n{} {} {} {} {} {} {} {} {} {}\n",
            self.kill, self.reg, self.harv, self.cook, self.sold, self.tame, self.build, self.qd, self.dun, self.gr
        );
        s += &format!("{}\n", self.boss.map(|b| b.to_string()).join(" "));
        s += &format!("{}\n", self.kk.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(" "));
        s += &format!("fish {}\n", self.fish.map(|b| b.to_string()).join(" "));
        for (k, a) in ACH.iter().enumerate() {
            if self.got[k] > 0 {
                s += &format!("{} {}\n", a.id, self.got[k]);
            }
        }
        s
    }
    pub fn from_text(t: &str) -> Prog {
        let mut p = Prog::new();
        let mut l = t.lines();
        if l.next() != Some("prog1") {
            return p;
        }
        let nums = |s: Option<&str>| s.unwrap_or("").split_whitespace().filter_map(|x| x.parse::<i64>().ok()).collect::<Vec<_>>();
        let v = nums(l.next());
        if v.len() == 10 {
            let u = |i: usize| v[i].clamp(0, u32::MAX as i64) as u32;
            (p.kill, p.harv, p.cook, p.sold, p.tame, p.build, p.qd) = (u(0), u(2), u(3), u(4), u(5), u(6), u(7));
            p.reg = (v[1] & 0x1f) as u8;
            p.dun = (v[8] & 0x1f) as u8;
            p.gr = v[9].clamp(-1, crate::gear::RARITY.len() as i64 - 1) as i32;
        }
        for (k, b) in nums(l.next()).into_iter().take(5).enumerate() {
            p.boss[k] = b.max(0) as u32;
        }
        for (k, b) in nums(l.next()).into_iter().take(KINDS.len()).enumerate() {
            p.kk[k] = b.max(0) as u32;
        }
        for line in l {
            // 以前的存檔沒有這行:圖鑑從空的開始
            if let Some(n) = line.strip_prefix("fish ") {
                for (k, b) in nums(Some(n)).into_iter().take(FISH.len()).enumerate() {
                    p.fish[k] = b.clamp(0, u32::MAX as i64) as u32;
                }
                continue;
            }
            let mut w = line.split_whitespace();
            if let (Some(id), Some(d)) = (w.next(), w.next().and_then(|d| d.parse::<u32>().ok()))
                && let Some(k) = ACH.iter().position(|a| a.id == id)
            {
                p.got[k] = d.max(1);
            }
        }
        p
    }
}
