//! 職業:武士、弓手、陰陽師、式神使。等級、魔力、每職業兩招技能(一招一開始就會,一招讀技能書),
//! 熟練度(越用越強、冷卻越短),Lv 5 起選派系、點技能樹。照網頁版 JOBS / SKILLS / FACTIONS / doSkill / rpgTick。
//! 不依賴 Bevy,`cargo test` 測得到。
//! 裝備加成在 `gear`(第 7 段,gear.rs 算好放進來)。

use crate::block::*;
use crate::gear;
use crate::items::{self, Id};
use crate::mobs::{self, Health, Out, Puff};
use crate::physics::{self, Player};
use crate::world::{CH, World, Y0};

pub const LV_MAX: i32 = 30;
pub const XP_CAST: i32 = 2;
pub const XP_BOOK: i32 = 60;
/// 從 lv 升到 lv + 1 要的經驗
pub fn xp_need(lv: i32) -> i32 {
    40 + lv * 20
}
/// 熟練度 2..5 要用幾次
pub const RANK_AT: [i32; 5] = [0, 10, 30, 60, 100];
/// 到幾級可以選派系;從這級起每升一級給 1 點
pub const FAC_LV: i32 = 5;
/// 重選派系要的金幣(創造模式免費)
pub const FAC_RESET: u32 = 100;
/// 放技能時手上武器動的時間
pub const CAST_DUR: f32 = 0.45;
/// 打倒每種怪物的經驗(順序跟 mobs::KINDS 一樣;0 = Boss,看牠自己的)
pub const KILL_XP: [i32; 23] = [15, 20, 10, 45, 12, 35, 28, 50, 45, 0, 0, 0, 0, 0, 40, 30, 60, 0, 0, 40, 0, 0, 0];

/// 打倒一隻 kind 拿到的經驗(連線時房主算好送給打倒的人)
pub fn xp_for(kind: usize) -> i32 {
    let xp = mobs::KINDS.get(kind).and_then(|k| k.boss).map(|b| b.xp);
    xp.or(KILL_XP.get(kind).copied()).unwrap_or(15)
}

pub use items::{SCROLL, SCROLL2, STAFF};

pub struct Job {
    pub key: &'static str,
    pub n: &'static str,
    pub hp: i32,
    pub mp: i32,
    /// 魔力回復:每點要幾秒
    pub mpr: f32,
    pub kit: &'static [(Id, u16)],
    pub sk: [usize; 2],
    pub d: &'static str,
}

pub static JOBS: [Job; 4] = [
    Job { key: "sword", n: "武士", hp: 4, mp: 0, mpr: 1.0, kit: &[(120, 1)], sk: [WHIRL, ROAR], d: "近身打怪,血比較多。拿刀攻擊傷害 +2" },
    Job { key: "bow", n: "弓手", hp: 0, mp: 0, mpr: 1.0, kit: &[(items::BOW, 1), (items::ARROW, 16)], sk: [TRI, EAGLE], d: "遠距離射箭。箭的傷害 +2" },
    Job { key: "mage", n: "陰陽師", hp: 0, mp: 20, mpr: 0.6, kit: &[(STAFF, 1)], sk: [FIRE, HEAL], d: "魔力多、回得快,丟火球、幫自己補血" },
    Job { key: "summ", n: "式神使", hp: 0, mp: 10, mpr: 1.0, kit: &[(120, 1)], sk: [DOG, FOX], d: "叫出動物幫你打,打倒的怪也算你的經驗" },
];

pub const WHIRL: usize = 0;
pub const ROAR: usize = 1;
pub const TRI: usize = 2;
pub const EAGLE: usize = 3;
pub const FIRE: usize = 4;
pub const HEAL: usize = 5;
pub const DOG: usize = 6;
pub const FOX: usize = 7;
pub const CHARGE: usize = 8;
pub const WALL: usize = 9;
pub const PIERCE: usize = 10;
pub const RAIN: usize = 11;
pub const METEOR: usize = 12;
pub const WARD: usize = 13;
pub const PACK: usize = 14;
pub const DRAKE: usize = 15;

pub struct Skill {
    pub key: &'static str,
    pub job: usize,
    pub n: &'static str,
    pub mp: i32,
    pub cd: f32,
    /// 教這招的技能書(0 = 一開始就會,或派系技能)
    pub book: Id,
    /// 派系技能(點技能樹學)
    pub fac: bool,
    pub d: &'static str,
}

const fn sk(key: &'static str, job: usize, n: &'static str, mp: i32, cd: f32, book: Id, fac: bool, d: &'static str) -> Skill {
    Skill { key, job, n, mp, cd, book, fac, d }
}

pub static SKILLS: [Skill; 16] = [
    sk("whirl", 0, "旋風斬", 12, 6.0, 0, false, "砍身邊一圈 3 格內所有的怪"),
    sk("roar", 0, "戰吼", 15, 30.0, 810, false, "20 秒內攻擊力 ×1.5"),
    sk("tri", 1, "三連箭", 10, 5.0, 0, false, "一次射出三支箭,不用消耗箭"),
    sk("eagle", 1, "鷹眼", 15, 30.0, 811, false, "20 秒內每支箭傷害 +5"),
    sk("fire", 2, "火球", 10, 3.0, 0, false, "丟出一顆直直飛的火球,碰到東西爆開,炸到周圍的怪"),
    sk("heal", 2, "治療術", 18, 12.0, 812, false, "馬上回 8 點血"),
    sk("dog", 3, "召喚狗", 20, 20.0, 0, false, "叫出一隻狗幫你打怪 30 秒"),
    sk("fox", 3, "召喚狐狸", 25, 30.0, 813, false, "叫出兩隻狐狸幫你打怪 40 秒"),
    sk("charge", 0, "衝鋒", 15, 10.0, 0, true, "往前衝 6 格,撞到路上的怪"),
    sk("wall", 0, "盾牆", 20, 30.0, 0, true, "4 秒內不受任何傷害"),
    sk("pierce", 1, "貫穿箭", 12, 8.0, 0, true, "一支很痛的箭,穿過一路上所有的怪"),
    sk("rain", 1, "箭雨", 25, 20.0, 0, true, "準心指的地方落下 12 支箭"),
    sk("meteor", 2, "流星", 30, 20.0, 0, true, "準心指的地方掉下一顆大火球,炸得更大"),
    sk("ward", 2, "光盾", 20, 25.0, 0, true, "15 秒內替你擋下 8 點傷害"),
    sk("pack", 3, "召喚狗群", 30, 35.0, 0, true, "一次叫出三隻狗幫你打怪 25 秒"),
    sk("drake", 3, "召喚小龍", 35, 45.0, 0, true, "叫出一隻會飛、會吐火球的小龍幫你打怪 30 秒"),
];

/// 技能樹節點的效果(每點一級加多少)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ef {
    /// 武士:近戰 ×(1+) · 旋風斬範圍 + · 戰吼時間 ×(1+) · 戰吼 ×2 · 受傷 − · 血量上限 + · 盾牆秒數 + · 留一口氣
    Atk,
    Wr,
    Rl,
    Rx,
    Dr,
    Hp,
    Wt,
    Ud,
    /// 弓手:箭 ×(1+) · 鷹眼時間 ×(1+) · 貫穿箭 ×(1+) · 兩倍機率 · 移動速度 ×(1+) · 箭雨多幾支 · 五連箭
    Ad,
    Eg,
    Pd,
    Crit,
    Ms,
    Rn,
    Five,
    /// 陰陽師:火球 ×(1+) · 爆炸範圍 + · 流星 ×(1+) · 治療 ×(1+) · 魔力回復 ×(1+) · 光盾多擋 · 治療朋友
    Fd,
    Br,
    Md,
    Hl,
    Mr,
    Wa,
    Hf,
    /// 式神使:動物攻擊 ×(1+) · 召喚時間 ×(1+) · 召喚冷卻 − · 魔力上限 + · 召喚魔力 − · 小龍火球 ×(1+) · 狗群多一隻 · 小龍留兩倍久
    Dm,
    Lm,
    Cd,
    Mp,
    Mpm,
    Fm,
    Ex,
    El,
    /// 三連箭冷卻 − · 火球冷卻 −
    CdTri,
    CdFire,
}

pub struct Node {
    /// 網頁版的代號(對照用)
    #[allow(dead_code)]
    pub id: &'static str,
    pub n: &'static str,
    pub max: i32,
    /// 這棵樹要先點滿幾點才能點
    pub sp: i32,
    /// 要先點哪一個節點(在這棵樹裡第幾個)
    pub need: Option<usize>,
    /// 幾級以上才能點
    pub lv: i32,
    pub skill: Option<usize>,
    /// 說明:{} 換成「每級 dv × 級數」(dp 位小數)
    pub d: &'static str,
    pub dv: f32,
    pub dp: usize,
    pub ef: &'static [(Ef, f32)],
}

impl Node {
    pub fn desc(&self, r: i32) -> String {
        let v = self.dv * r.max(1) as f32;
        self.d.replace("{}", &format!("{:.*}", self.dp, v))
    }
}

pub struct Faction {
    pub id: &'static str,
    pub n: &'static str,
    pub d: &'static str,
    pub sk: usize,
    pub nodes: [Node; 5],
}

#[allow(clippy::too_many_arguments)]
const fn nd(
    id: &'static str,
    n: &'static str,
    max: i32,
    sp: i32,
    need: Option<usize>,
    lv: i32,
    skill: Option<usize>,
    d: &'static str,
    dv: f32,
    dp: usize,
    ef: &'static [(Ef, f32)],
) -> Node {
    Node { id, n, max, sp, need, lv, skill, d, dv, dp, ef }
}

use Ef::*;
pub static FACTIONS: [[Faction; 2]; 4] = [
    [
        Faction { id: "berserk", n: "修羅", d: "打得更痛、旋風斬更大,學得會「衝鋒」", sk: CHARGE, nodes: [
            nd("rage", "怒氣", 8, 0, None, 0, None, "近戰攻擊 +{}%", 5.0, 0, &[(Atk, 0.05)]),
            nd("spin", "大旋風", 6, 0, None, 0, None, "旋風斬範圍 +{} 格", 0.25, 2, &[(Wr, 0.25)]),
            nd("charge", "衝鋒", 1, 2, None, 0, Some(CHARGE), "新招:往前衝,撞到路上的怪", 0.0, 0, &[]),
            nd("fury", "怒吼", 10, 0, Some(2), 0, None, "戰吼時間 +{}%", 5.0, 0, &[(Rl, 0.05)]),
            nd("frenzy", "狂暴", 1, 0, Some(3), 20, None, "戰吼時攻擊力 ×2(原本 ×1.5)", 0.0, 0, &[(Rx, 1.0)]),
        ] },
        Faction { id: "guard", n: "金剛", d: "受傷更少、血更多,學得會「盾牆」", sk: WALL, nodes: [
            nd("hide", "厚皮", 6, 0, None, 0, None, "受到的傷害 −{}%", 5.0, 0, &[(Dr, 0.05)]),
            nd("body", "體魄", 10, 0, None, 0, None, "血量上限 +{} 顆心", 0.5, 1, &[(Hp, 1.0)]),
            nd("wall", "盾牆", 1, 2, None, 0, Some(WALL), "新招:幾秒內完全不受傷", 0.0, 0, &[]),
            nd("hold", "堅守", 8, 0, Some(2), 0, None, "盾牆 +{} 秒", 0.25, 2, &[(Wt, 0.25)]),
            nd("undying", "不倒", 1, 0, Some(3), 20, None, "會被打倒時留 1 點血(兩分鐘一次)", 0.0, 0, &[(Ud, 1.0)]),
        ] },
    ],
    [
        Faction { id: "sniper", n: "弓聖", d: "箭更痛、鷹眼更久,學得會「貫穿箭」", sk: PIERCE, nodes: [
            nd("aim", "準心", 8, 0, None, 0, None, "箭的傷害 +{}%", 5.0, 0, &[(Ad, 0.05)]),
            nd("far", "遠望", 10, 0, None, 0, None, "鷹眼時間 +{}%", 5.0, 0, &[(Eg, 0.05)]),
            nd("pierce", "貫穿箭", 1, 2, None, 0, Some(PIERCE), "新招:穿過一路上所有怪的箭", 0.0, 0, &[]),
            nd("lethal", "致命", 6, 0, Some(2), 0, None, "貫穿箭傷害 +{}%", 10.0, 0, &[(Pd, 0.1)]),
            nd("head", "爆頭", 1, 0, Some(3), 20, None, "每支箭有 15% 機會兩倍傷害", 0.0, 0, &[(Crit, 0.15)]),
        ] },
        Faction { id: "ranger", n: "忍", d: "跑得更快、射得更多,學得會「箭雨」", sk: RAIN, nodes: [
            nd("light", "輕盈", 8, 0, None, 0, None, "移動速度 +{}%", 2.5, 1, &[(Ms, 0.025)]),
            nd("rapid", "連射", 6, 0, None, 0, None, "三連箭冷卻 −{}%", 5.0, 0, &[(CdTri, 0.05)]),
            nd("rain", "箭雨", 1, 2, None, 0, Some(RAIN), "新招:準心指的地方落下一陣箭", 0.0, 0, &[]),
            nd("dense", "密集", 10, 0, Some(2), 0, None, "箭雨多 {} 支", 1.0, 0, &[(Rn, 1.0)]),
            nd("gale", "疾風", 1, 0, Some(3), 20, None, "三連箭變成五連箭", 0.0, 0, &[(Five, 1.0)]),
        ] },
    ],
    [
        Faction { id: "pyro", n: "火行", d: "火球更痛、炸得更大,學得會「流星」", sk: METEOR, nodes: [
            nd("flame", "烈焰", 10, 0, None, 0, None, "火球傷害 +{}%", 5.0, 0, &[(Fd, 0.05)]),
            nd("blast", "爆炸", 8, 0, None, 0, None, "爆炸範圍 +{} 格", 0.125, 2, &[(Br, 0.125)]),
            nd("meteor", "流星", 1, 2, None, 0, Some(METEOR), "新招:從天上砸下一顆大火球", 0.0, 0, &[]),
            nd("magma", "熔岩", 6, 0, Some(2), 0, None, "流星傷害 +{}%", 10.0, 0, &[(Md, 0.1)]),
            nd("ifrit", "炎魔", 1, 0, Some(3), 20, None, "火球冷卻減半", 0.0, 0, &[(CdFire, 0.5)]),
        ] },
        Faction { id: "light", n: "結界", d: "補得更多、魔力回得更快,學得會「光盾」", sk: WARD, nodes: [
            nd("bless", "祝福", 10, 0, None, 0, None, "治療量 +{}%", 5.0, 0, &[(Hl, 0.05)]),
            nd("medit", "冥想", 8, 0, None, 0, None, "魔力回復 +{}%", 6.25, 1, &[(Mr, 0.0625)]),
            nd("ward", "光盾", 1, 2, None, 0, Some(WARD), "新招:一層替你擋傷害的光", 0.0, 0, &[]),
            nd("glow", "光輝", 6, 0, Some(2), 0, None, "光盾多擋 {} 點", 2.5, 1, &[(Wa, 2.5)]),
            nd("holy", "聖光", 1, 0, Some(3), 20, None, "治療術也補到 6 格內的朋友", 0.0, 0, &[(Hf, 1.0)]),
        ] },
    ],
    [
        Faction { id: "beast", n: "百獸", d: "狗和狐狸咬得更痛、留得更久,學得會「召喚狗群」", sk: PACK, nodes: [
            nd("fang", "利牙", 10, 0, None, 0, None, "召喚出來的動物攻擊 +{}%", 5.0, 0, &[(Dm, 0.05)]),
            nd("stam", "耐力", 8, 0, None, 0, None, "召喚的時間 +{}%", 6.25, 1, &[(Lm, 0.0625)]),
            nd("pack", "召喚狗群", 1, 2, None, 0, Some(PACK), "新招:一次叫出三隻狗", 0.0, 0, &[]),
            nd("quick", "快速召喚", 6, 0, Some(2), 0, None, "召喚技能冷卻 −{}%", 5.0, 0, &[(Cd, 0.05)]),
            nd("alpha", "狗王", 1, 0, Some(3), 20, None, "狗群多一隻,召喚出來的動物攻擊再 +25%", 0.0, 0, &[(Dm, 0.25), (Ex, 1.0)]),
        ] },
        Faction { id: "drake", n: "龍神", d: "魔力更多、召喚更省,學得會「召喚小龍」", sk: DRAKE, nodes: [
            nd("blood", "龍血", 10, 0, None, 0, None, "魔力上限 +{}", 2.0, 0, &[(Mp, 2.0)]),
            nd("thrift", "省力", 6, 0, None, 0, None, "召喚技能少花 {}% 魔力", 5.0, 0, &[(Mpm, 0.05)]),
            nd("drake", "召喚小龍", 1, 2, None, 0, Some(DRAKE), "新招:叫出會飛、會吐火球的小龍", 0.0, 0, &[]),
            nd("breath", "龍息", 8, 0, Some(2), 0, None, "小龍的火球傷害 +{}%", 7.5, 1, &[(Fm, 0.075)]),
            nd("elder", "長老", 1, 0, Some(3), 20, None, "小龍留兩倍久,火球吐得更快", 0.0, 0, &[(El, 1.0)]),
        ] },
    ],
];
/// 五個節點在頁面上怎麼排
pub const TREE_ROWS: [&[usize]; 4] = [&[0, 1], &[2], &[3], &[4]];

/// 召喚的動物:哪一種(mobs::ALLY_KINDS)、幾隻、幾秒
fn summon_of(k: usize) -> Option<(usize, usize, f32)> {
    match k {
        DOG => Some((0, 1, 30.0)),
        FOX => Some((1, 2, 40.0)),
        PACK => Some((0, 3, 25.0)),
        DRAKE => Some((2, 1, 30.0)),
        _ => None,
    }
}

/// 要告訴玩家的事(main 拿去顯示成通知)
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// 升到幾級、升了幾級
    LevelUp(i32, i32),
    /// 技能熟練度升到幾
    Rank(usize, i32),
    /// 學會了(讀書或點技能樹)
    Learned(usize),
    /// 到 Lv 5,可以選派系了
    FacReady,
}

/// 一個玩家的職業資料
/// 衝鋒:衝幾格、幾秒衝完
const DASH: f32 = 6.0;
const DASH_T: f32 = 0.3;
/// 衝到一半的衝鋒:方向、還剩幾格、傷害、撞過的怪(一隻只撞一次)
#[derive(Clone, Debug)]
pub struct Dash {
    dir: [f32; 2],
    left: f32,
    d: i32,
    hit: Vec<u32>,
}

#[derive(Clone, Debug)]
#[derive(bevy::prelude::Resource)]
pub struct Rpg {
    pub job: Option<usize>,
    pub lv: i32,
    pub xp: i32,
    pub mp: f32,
    pub learn: Vec<usize>,
    /// 每招用了幾次
    pub u: [i32; 16],
    /// 每招還要冷卻幾秒(不存檔)
    pub cd: [f32; 16],
    /// 戰吼、鷹眼還剩幾秒(不存檔)
    pub roar: f32,
    pub eagle: f32,
    /// 每個職業 Z、V 鍵上的技能(None = 職業本來的兩招)
    pub bar: [Option<[usize; 2]>; 4],
    /// 每個職業選的派系
    pub fac: [Option<usize>; 4],
    /// 每個職業的技能樹點數
    pub tree: [[i32; 5]; 4],
    /// 正在放的技能和剩下的時間(手上武器的動畫)
    pub cast_k: usize,
    pub cast_t: f32,
    /// 正在衝鋒
    pub dash: Option<Dash>,
    pub news: Vec<News>,
    /// 穿的裝備加起來(有上限的已經取上限),順序照 gear::STATS;main.rs 換裝備時設
    pub gear: [f32; 7],
    /// 戴著的職業道具(職業, 第幾級);main.rs 換裝備時設
    pub tool: Option<(usize, usize)>,
}

impl Default for Rpg {
    fn default() -> Self {
        Rpg {
            job: None,
            lv: 1,
            xp: 0,
            mp: 30.0,
            learn: Vec::new(),
            u: [0; 16],
            cd: [0.0; 16],
            roar: 0.0,
            eagle: 0.0,
            bar: [None; 4],
            fac: [None; 4],
            tree: [[0; 5]; 4],
            cast_k: 0,
            cast_t: 0.0,
            dash: None,
            news: Vec::new(),
            gear: [0.0; 7],
            tool: None,
        }
    }
}

/// 找職業、技能的編號
pub fn job_of(key: &str) -> Option<usize> {
    JOBS.iter().position(|j| j.key == key)
}
pub fn skill_of(key: &str) -> Option<usize> {
    SKILLS.iter().position(|s| s.key == key)
}
/// 這個物品是哪一招的技能書
pub fn book_skill(id: Id) -> Option<usize> {
    if id == 0 {
        return None;
    }
    SKILLS.iter().position(|s| s.book == id)
}
/// 修練卷軸給多少經驗
pub fn scroll_xp(id: Id) -> i32 {
    match id {
        SCROLL => 40,
        SCROLL2 => 200,
        _ => 0,
    }
}

impl Rpg {
    pub fn faction(&self) -> Option<&'static Faction> {
        let j = self.job?;
        self.fac[j].map(|f| &FACTIONS[j][f])
    }
    /// 一種效果在點過的節點上加起來(沒有派系就是 0)
    pub fn eff(&self, e: Ef) -> f32 {
        let (Some(j), Some(f)) = (self.job, self.faction()) else { return 0.0 };
        let t = &self.tree[j];
        let mut v = 0.0;
        for (i, n) in f.nodes.iter().enumerate() {
            for &(k, x) in n.ef {
                if k == e {
                    v += x * t[i] as f32;
                }
            }
        }
        v
    }
    pub fn spent(&self) -> i32 {
        self.job.map_or(0, |j| self.tree[j].iter().sum())
    }
    /// 還有幾點可以點
    pub fn points(&self) -> i32 {
        (self.lv - FAC_LV + 1).max(0) - self.spent()
    }
    /// 節點 i 現在為什麼不能點("" = 可以)
    pub fn why_not(&self, i: usize) -> String {
        let (Some(j), Some(f)) = (self.job, self.faction()) else { return "還沒有派系".into() };
        let n = &f.nodes[i];
        let t = &self.tree[j];
        if t[i] >= n.max {
            return "滿了".into();
        }
        if n.lv > 0 && self.lv < n.lv {
            return format!("Lv {} 才能點", n.lv);
        }
        if let Some(k) = n.need
            && t[k] == 0
        {
            return format!("先點「{}」", f.nodes[k].n);
        }
        if n.sp > 0 && self.spent() < n.sp {
            return format!("這棵樹先點滿 {} 點", n.sp);
        }
        if self.points() < 1 {
            return "沒有點數了".into();
        }
        String::new()
    }
    /// 在派系的技能樹上點一點
    pub fn buy(&mut self, i: usize) -> bool {
        if i >= 5 || !self.why_not(i).is_empty() {
            return false;
        }
        let j = self.job.unwrap();
        self.tree[j][i] += 1;
        if let Some(k) = self.faction().unwrap().nodes[i].skill
            && !self.learn.contains(&k)
        {
            self.learn.push(k);
            self.news.push(News::Learned(k));
        }
        self.mp = self.mp.min(self.max_mp() as f32);
        true
    }
    pub fn pick_fac(&mut self, f: usize) -> bool {
        let Some(j) = self.job else { return false };
        if self.lv < FAC_LV || f >= 2 {
            return false;
        }
        self.fac[j] = Some(f);
        self.tree[j] = [0; 5];
        true
    }
    /// 重選派系:技能樹的點數還回來,派系技能忘掉
    pub fn reset_fac(&mut self) {
        let Some(j) = self.job else { return };
        if let Some(f) = self.faction() {
            let k = f.sk;
            self.learn.retain(|&x| x != k);
        }
        self.fac[j] = None;
        self.tree[j] = [0; 5];
        self.mp = self.mp.min(self.max_mp() as f32);
    }

    /// 血量上限多出來的(每 5 級一顆心、職業、派系)
    pub fn hp_bonus(&self) -> i32 {
        match self.job {
            Some(j) => (self.lv / 5) * 2 + JOBS[j].hp + self.eff(Hp) as i32,
            None => 0,
        }
    }
    pub fn max_hp(&self) -> i32 {
        mobs::HP_MAX + self.hp_bonus() + self.g(gear::Stat::Hp) as i32 * 2
    }
    pub fn max_mp(&self) -> i32 {
        30 + (self.lv - 1) * 2 + self.job.map_or(0, |j| JOBS[j].mp + self.eff(Mp) as i32) + self.g(gear::Stat::Mp) as i32
    }
    /// 裝備的一個屬性(有上限的已經取上限)
    pub fn g(&self, k: gear::Stat) -> f32 {
        self.gear[k as usize]
    }
    /// 裝備的攻擊倍數
    pub fn g_atk(&self) -> f32 {
        1.0 + self.g(gear::Stat::Atk) / 100.0
    }

    pub fn rank(&self, k: usize) -> i32 {
        let u = self.u[k];
        let mut r = 1;
        while r < 5 && u >= RANK_AT[r as usize] {
            r += 1;
        }
        r
    }
    /// 威力:每級熟練度 +15%,再乘同職業的職業道具
    pub fn power(&self, k: usize) -> f32 {
        (1.0 + (self.rank(k) - 1) as f32 * 0.15) * crate::tools::bonus(self.job, self.tool, SKILLS[k].job).0
    }
    fn summ(k: usize) -> bool {
        SKILLS[k].job == 3
    }
    pub fn sk_mp(&self, k: usize) -> i32 {
        let m = if Self::summ(k) { 1.0 - self.eff(Mpm) } else { 1.0 };
        ((SKILLS[k].mp as f32 * m).round() as i32).max(1)
    }
    pub fn sk_cd(&self, k: usize) -> f32 {
        let rank = 1.0 - (self.rank(k) - 1) as f32 * 0.08;
        let summ = if Self::summ(k) { 1.0 - self.eff(Cd) } else { 1.0 };
        let own = match k {
            TRI => 1.0 - self.eff(CdTri),
            FIRE => 1.0 - self.eff(CdFire),
            _ => 1.0,
        };
        let tool = crate::tools::bonus(self.job, self.tool, SKILLS[k].job).1;
        SKILLS[k].cd * rank * summ * own * tool * (1.0 - self.g(gear::Stat::Cdr) / 100.0)
    }
    /// 可以放到按鈕上的技能
    pub fn all_skills(&self) -> Vec<usize> {
        let Some(j) = self.job else { return Vec::new() };
        let mut v = JOBS[j].sk.to_vec();
        if let Some(f) = self.faction()
            && self.learn.contains(&f.sk)
        {
            v.push(f.sk);
        }
        v
    }
    /// Z、V 鍵上的兩招
    pub fn skill_bar(&self) -> [usize; 2] {
        let Some(j) = self.job else { return [0, 0] };
        let all = self.all_skills();
        match self.bar[j] {
            Some(b) if b[0] != b[1] && all.contains(&b[0]) && all.contains(&b[1]) => b,
            _ => JOBS[j].sk,
        }
    }
    /// 把技能 k 放到第 i 個按鈕;原本在那裡的換到 k 原來的位置(或拿下來)
    pub fn bar_put(&mut self, k: usize, i: usize) -> bool {
        let Some(j) = self.job else { return false };
        let mut b = self.skill_bar();
        if !self.all_skills().contains(&k) || i >= 2 || b[i] == k {
            return false;
        }
        if let Some(p) = b.iter().position(|&x| x == k) {
            b[p] = b[i];
        }
        b[i] = k;
        self.bar[j] = Some(b);
        true
    }

    /// 選職業。第一次:從 Lv 1 開始,回傳起始裝備。換職業:等級、學過的都留著,不給裝備
    pub fn pick_job(&mut self, j: usize) -> Vec<(Id, u16)> {
        let jb = &JOBS[j];
        if self.job == Some(j) {
            return Vec::new();
        }
        if self.job.is_some() {
            self.job = Some(j);
            if !self.learn.contains(&jb.sk[0]) {
                self.learn.push(jb.sk[0]);
            }
            self.mp = self.mp.min(self.max_mp() as f32);
            if self.fac[j].is_none() && self.lv >= FAC_LV {
                self.news.push(News::FacReady);
            }
            return Vec::new();
        }
        *self = Rpg { job: Some(j), learn: vec![jb.sk[0]], ..Default::default() };
        self.mp = self.max_mp() as f32;
        jb.kit.to_vec()
    }

    pub fn gain_xp(&mut self, n: i32) {
        let Some(j) = self.job else { return };
        if n <= 0 {
            return;
        }
        if self.lv >= LV_MAX {
            self.xp = 0;
            return;
        }
        self.xp += n;
        let mut up = 0;
        while self.lv < LV_MAX && self.xp >= xp_need(self.lv) {
            self.xp -= xp_need(self.lv);
            self.lv += 1;
            up += 1;
        }
        if self.lv >= LV_MAX {
            self.xp = 0;
        }
        if up > 0 {
            self.mp = self.max_mp() as f32;
            self.news.push(News::LevelUp(self.lv, up));
            if self.fac[j].is_none() && self.lv >= FAC_LV && self.lv - up < FAC_LV {
                self.news.push(News::FacReady);
            }
        }
    }

    /// 打倒一隻怪物(你或你召喚的動物打的)
    pub fn kill(&mut self, kind: usize) {
        self.gain_xp(xp_for(kind));
    }

    /// 讀技能書或修練卷軸(右鍵):讀了回傳 Ok(提示),手上的那本要拿掉;不能讀回傳 Err(提示)
    pub fn read(&mut self, id: Id) -> Result<String, String> {
        let Some(j) = self.job else { return Err("還沒選職業".into()) };
        let sx = scroll_xp(id);
        if sx > 0 {
            if self.lv >= LV_MAX {
                return Err("已經是最高等級了".into());
            }
            self.gain_xp(sx);
            return Ok(format!("讀完了:經驗 +{sx}"));
        }
        let Some(k) = book_skill(id) else { return Err(String::new()) };
        let s = &SKILLS[k];
        if s.job != j {
            return Err(format!("這是{}的技能書,{}學不會", JOBS[s.job].n, JOBS[j].n));
        }
        if self.learn.contains(&k) {
            return Err(format!("「{}」已經學會了", s.n));
        }
        self.learn.push(k);
        self.news.push(News::Learned(k));
        self.gain_xp(XP_BOOK);
        Ok(format!("學會了「{}」", s.n))
    }

    /// 每一小步:魔力回來、冷卻和戰吼鷹眼倒數
    pub fn tick(&mut self, h: f32, creative: bool, dead: bool) {
        self.cast_t = (self.cast_t - h).max(0.0);
        for c in self.cd.iter_mut() {
            *c = (*c - h).max(0.0);
        }
        self.roar = (self.roar - h).max(0.0);
        self.eagle = (self.eagle - h).max(0.0);
        let Some(j) = self.job else { return };
        let mx = self.max_mp() as f32;
        if creative {
            self.mp = mx;
        } else if !dead && self.mp < mx {
            self.mp = (self.mp + h / JOBS[j].mpr * (1.0 + self.eff(Mr))).min(mx);
        }
    }

    /// 正在衝鋒:往前衝一小步,撞到牆就停;回傳 true 表示這一小步不用走路、不會往下掉
    pub fn run_dash(&mut self, w: &World, me: &mut Player, mobs: &mut mobs::Herd, h: f32, out: &mut Out) -> bool {
        let Some(s) = &mut self.dash else { return false };
        let [fx, fz] = s.dir;
        let [x0, y, z0] = me.pos;
        let mut go = (DASH / DASH_T * h).min(s.left);
        s.left -= go;
        while go > 1e-4 {
            let k = go.min(0.25);
            let (nx, nz) = (me.pos[0] + fx * k, me.pos[2] + fz * k);
            let (hx, hz) = (nx + fx * 0.35, nz + fz * 0.35);
            if outside(w, hx, y + 0.3, hz) || solid_at(w, hx, y + 0.3, hz) || solid_at(w, hx, y + 1.5, hz) {
                s.left = 0.0;
                break;
            }
            me.pos[0] = nx;
            me.pos[2] = nz;
            go -= k;
        }
        me.g = 0.0;
        mobs.charge([x0, z0], [me.pos[0], me.pos[2]], y, s.d, &mut s.hit, out);
        if s.left <= 1e-4 {
            let q = me.pos;
            out.puffs.push(Puff::new([q[0], q[1] + 0.3, q[2]], 0xd8c8a8, 10, 0.8, 1.5));
            self.dash = None;
        }
        true
    }

    /// 戰吼(狂暴)和怒氣的倍數
    pub fn roar_mul(&self) -> f32 {
        let r = if self.roar > 0.0 { if self.eff(Rx) > 0.0 { 2.0 } else { 1.5 } } else { 1.0 };
        r * (1.0 + self.eff(Atk)) * self.g_atk()
    }
    /// 近戰一下的傷害:武士拿刀 +2,每 5 級 +1,戰吼和怒氣、裝備的攻擊;裝備的爆擊兩倍(r 是 0..1 的亂數)
    pub fn melee(&self, d: i32, sword: bool, r: f32) -> i32 {
        let d = match self.job {
            Some(j) => {
                let b = d + if j == 0 && sword { 2 } else { 0 } + self.lv / 5;
                b as f32 * self.roar_mul()
            }
            None => d as f32 * self.g_atk(),
        };
        let crit = if r < self.g(gear::Stat::Crit) / 100.0 { 2.0 } else { 1.0 };
        (d * crit).round() as i32
    }
    /// 一支箭的傷害:弓手 +2,鷹眼 +5,準心,爆頭(r 是 0..1 的亂數)
    pub fn arrow_dmg(&self, r: f32) -> i32 {
        let base = 7 + if self.job == Some(1) { 2 } else { 0 } + if self.eagle > 0.0 { 5 } else { 0 };
        let crit = if r < self.eff(Crit) + self.g(gear::Stat::Crit) / 100.0 { 2.0 } else { 1.0 };
        (base as f32 * (1.0 + self.eff(Ad)) * self.g_atk() * crit).round() as i32
    }

    /// 按 Z(0)或 V(1):放技能。可以放回傳 Ok(技能),不行回傳 Err(提示)
    pub fn cast(&mut self, i: usize, c: &mut Cast) -> Result<usize, String> {
        if self.job.is_none() {
            return Err(String::new());
        }
        let k = self.skill_bar()[i.min(1)];
        let s = &SKILLS[k];
        if !self.learn.contains(&k) {
            return Err(format!("「{}」還沒學會:讀「{}之卷」(合成清單裡有)", s.n, s.n));
        }
        if self.cd[k] > 0.0 {
            return Err(format!("{} 還要 {} 秒", s.n, self.cd[k].ceil() as i32));
        }
        let need = self.sk_mp(k);
        if !c.creative && self.mp < need as f32 {
            return Err(format!("魔力不夠:{}要 {} 點", s.n, need));
        }
        if !c.creative {
            self.mp -= need as f32;
        }
        let (pw, r0) = (self.power(k), self.rank(k));
        self.cd[k] = self.sk_cd(k);
        self.cast_k = k;
        self.cast_t = CAST_DUR;
        self.effect(k, pw, c);
        self.u[k] += 1;
        if self.rank(k) > r0 {
            self.news.push(News::Rank(k, self.rank(k)));
        }
        self.gain_xp(XP_CAST);
        Ok(k)
    }

    fn effect(&mut self, k: usize, pw: f32, c: &mut Cast) {
        let look = c.look;
        let hl = look[0].hypot(look[2]).max(1e-6);
        let (fx, fz) = (look[0] / hl, look[2] / hl);
        let p = c.me.pos;
        let w = c.world;
        let ring = |c: &mut Cast, name: &'static str, at: [f32; 3]| c.out.rings.push((name, at));
        match k {
            WHIRL => {
                let d = ((6 + self.lv / 3) as f32 * pw * self.roar_mul()).round() as i32;
                let r = 3.2 + self.eff(Wr);
                c.mobs.whirl(p, d, r, c.out);
                ring(c, "whirl", p);
                c.out.puffs.push(Puff::new([p[0], p[1] + 0.9, p[2]], 0xe8f4ff, 8, 3.0, 1.0));
            }
            CHARGE => {
                // 接下來每一小步往前衝(run_dash),路上的怪撞到才打
                let d = ((8 + self.lv / 3) as f32 * pw * self.roar_mul()).round() as i32;
                self.dash = Some(Dash { dir: [fx, fz], left: DASH, d, hit: Vec::new() });
                ring(c, "charge", p);
                c.out.puffs.push(Puff::new([p[0], p[1] + 0.3, p[2]], 0xd8c8a8, 10, 0.8, 1.5));
            }
            TRI => {
                let d = (self.arrow_dmg((c.rnd)()) as f32 * pw).round() as i32;
                let spread: &[f32] = if self.eff(Five) > 0.0 { &[-0.2, -0.1, 0.0, 0.1, 0.2] } else { &[-0.1, 0.0, 0.1] };
                for &s in spread {
                    let (cs, sn) = (s.cos(), s.sin());
                    let (vx, vz) = (look[0] * cs - look[2] * sn, look[0] * sn + look[2] * cs);
                    c.mobs.fly([p[0], p[1] + 1.4, p[2]], [vx * 24.0, look[1] * 24.0 + 2.0, vz * 24.0], d, 0, 0.0, false);
                }
            }
            PIERCE => {
                let d = (self.arrow_dmg((c.rnd)()) as f32 * 1.5 * pw * (1.0 + self.eff(Pd))).round() as i32;
                c.mobs.fly([p[0], p[1] + 1.4, p[2]], [look[0] * 32.0, look[1] * 32.0 + 1.0, look[2] * 32.0], d, 0, 0.0, true);
            }
            RAIN => {
                let a = aim_point(w, c.me, look, 24.0);
                let n = 12 + self.eff(Rn) as i32;
                let top = sky_above(w, a, 9.0);
                for _ in 0..n {
                    let (ang, r) = ((c.rnd)() * 6.2832, (c.rnd)().sqrt() * 2.5);
                    let d = (self.arrow_dmg((c.rnd)()) as f32 * 0.8 * pw).round() as i32;
                    let y = top - (c.rnd)();
                    let vy = -14.0 - (c.rnd)() * 4.0;
                    c.mobs.fly([a[0] + ang.cos() * r, y, a[2] + ang.sin() * r], [0.0, vy, 0.0], d, 0, 0.0, false);
                }
                ring(c, "rain", a);
            }
            FIRE => {
                let d = (9.0 * pw * (1.0 + self.eff(Fd))).round() as i32;
                let from = [p[0] + fx * 0.4, p[1] + 1.35, p[2] + fz * 0.4];
                c.mobs.fly(from, [look[0] * 16.0, look[1] * 16.0, look[2] * 16.0], d, 1, 2.4 + self.eff(Br), false);
                let at = [p[0] + look[0] * 0.8, p[1] + 1.4 + look[1] * 0.8, p[2] + look[2] * 0.8];
                c.out.puffs.push(Puff::new(at, 0xffb040, 8, 0.3, 1.2));
            }
            METEOR => {
                let a = aim_point(w, c.me, look, 24.0);
                let top = sky_above(w, a, 12.0);
                let d = (16.0 * pw * (1.0 + self.eff(Md))).round() as i32;
                c.mobs.fly([a[0], top, a[2]], [0.0, -18.0, 0.0], d, 2, 3.6 + self.eff(Br), false);
                ring(c, "meteor", a);
            }
            HEAL => {
                let n = (8.0 * pw * (1.0 + self.eff(Hl))).round() as i32;
                c.hp.hp = (c.hp.hp + n).min(c.hp.max);
                if self.eff(Hf) > 0.0 {
                    c.out.heals.push((p, n));
                }
                ring(c, "heal", p);
                c.out.puffs.push(Puff::glyph([p[0], p[1] + 0.6, p[2]], 0x8fe0a0, 10, 1.1, 1.6));
            }
            ROAR => {
                self.roar = 20.0 * pw * (1.0 + self.eff(Rl));
                ring(c, "roar", p);
                c.out.puffs.push(Puff::glyph([p[0], p[1] + 1.6, p[2]], 0xff8a6a, 6, 0.8, 1.8));
            }
            EAGLE => {
                self.eagle = 20.0 * pw * (1.0 + self.eff(Eg));
                ring(c, "eagle", p);
                c.out.puffs.push(Puff::glyph([p[0], p[1] + 1.7, p[2]], 0xffd766, 8, 0.7, 1.2));
            }
            WALL => {
                c.hp.wall = 4.0 + self.eff(Wt);
                ring(c, "wall", p);
                c.out.puffs.push(Puff::glyph([p[0], p[1] + 1.0, p[2]], 0x9cc8ff, 10, 0.9, 1.4));
            }
            WARD => {
                c.hp.ward = 15.0;
                c.hp.wd = ((8.0 + self.eff(Wa)) * pw).round() as i32;
                ring(c, "ward", p);
                c.out.puffs.push(Puff::glyph([p[0], p[1] + 1.0, p[2]], 0xfff3a0, 10, 0.9, 1.4));
            }
            _ => {
                let Some((sp, n, life)) = summon_of(k) else { return };
                // 前面一點點的地上
                let (mut x, mut z) = (p[0] + fx * 1.8, p[2] + fz * 1.8);
                if solid_at(w, x, p[1] + 0.5, z) || solid_at(w, x, p[1] + 1.5, z) {
                    x = p[0];
                    z = p[2];
                }
                let y = stand_y(w, x, p[1] + 1.0, z);
                let n = n + if k == PACK && self.eff(Ex) > 0.0 { 1 } else { 0 };
                let life = life * pw * (1.0 + self.eff(Lm)) * if k == DRAKE && self.eff(El) > 0.0 { 2.0 } else { 1.0 };
                let dm = 1.0 + self.eff(Dm);
                let fm = (1.0 + self.eff(Fm)) * pw;
                c.mobs.summon(k, sp, n, life, [x, y, z], dm, fm, self.eff(El) > 0.0);
                ring(c, "summon", [x, y, z]);
                c.out.puffs.push(Puff::new([x, y + 0.4, z], 0xc58cff, 14, 0.8, 2.4));
            }
        }
    }

    // ---- 存檔:一行一項,文字檔 ----

    pub fn to_text(&self) -> String {
        let Some(j) = self.job else { return String::new() };
        let list = |v: &[i32]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ");
        let key = |o: Option<usize>, f: &dyn Fn(usize) -> &'static str| o.map_or("-", f).to_string();
        let mut s = format!("job {}\nlv {}\nxp {}\nmp {}\n", JOBS[j].key, self.lv, self.xp, self.mp.round() as i32);
        s += &format!("learn {}\n", self.learn.iter().map(|&k| SKILLS[k].key).collect::<Vec<_>>().join(" "));
        for k in 0..16 {
            if self.u[k] > 0 {
                s += &format!("use {} {}\n", SKILLS[k].key, self.u[k]);
            }
        }
        for (jj, b) in self.bar.iter().enumerate() {
            if let Some(b) = b {
                s += &format!("bar {} {} {}\n", JOBS[jj].key, SKILLS[b[0]].key, SKILLS[b[1]].key);
            }
        }
        for jj in 0..4 {
            if let Some(f) = self.fac[jj] {
                s += &format!("fac {} {} {}\n", JOBS[jj].key, key(Some(f), &|f| FACTIONS[jj][f].id), list(&self.tree[jj]));
            }
        }
        s
    }

    /// 讀存檔;壞掉的、數字不合理的照網頁版 rpgLoad 修好
    pub fn from_text(s: &str) -> Rpg {
        let mut r = Rpg::default();
        let mut mp = 0.0;
        for line in s.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            let num = |i: usize| w.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            match w.first().copied() {
                Some("job") => r.job = w.get(1).and_then(|k| job_of(k)),
                Some("lv") => r.lv = num(1).clamp(1, LV_MAX as i64) as i32,
                Some("xp") => r.xp = num(1).clamp(0, 1_000_000) as i32,
                Some("mp") => mp = num(1).max(0) as f32,
                Some("learn") => r.learn = w[1..].iter().filter_map(|k| skill_of(k)).collect(),
                Some("use") => {
                    if let Some(k) = w.get(1).and_then(|k| skill_of(k)) {
                        r.u[k] = num(2).clamp(0, 1_000_000) as i32;
                    }
                }
                Some("bar") => {
                    let j = w.get(1).and_then(|k| job_of(k));
                    let a = w.get(2).and_then(|k| skill_of(k));
                    let b = w.get(3).and_then(|k| skill_of(k));
                    if let (Some(j), Some(a), Some(b)) = (j, a, b)
                        && SKILLS[a].job == j
                        && SKILLS[b].job == j
                    {
                        r.bar[j] = Some([a, b]);
                    }
                }
                Some("fac") => {
                    let Some(j) = w.get(1).and_then(|k| job_of(k)) else { continue };
                    let Some(f) = w.get(2).and_then(|k| FACTIONS[j].iter().position(|f| f.id == *k)) else { continue };
                    r.fac[j] = Some(f);
                    for (i, n) in FACTIONS[j][f].nodes.iter().enumerate() {
                        r.tree[j][i] = (num(3 + i) as i32).clamp(0, n.max);
                    }
                }
                _ => {}
            }
        }
        if r.job.is_none() {
            return Rpg::default();
        }
        // 點數比等級給的多:還回去
        for j in 0..4 {
            if r.tree[j].iter().sum::<i32>() > (r.lv - FAC_LV + 1).max(0) {
                r.tree[j] = [0; 5];
            }
        }
        // 派系技能:節點沒點的不算學會
        let mut own = Vec::new();
        for j in 0..4 {
            if let Some(f) = r.fac[j] {
                for (i, n) in FACTIONS[j][f].nodes.iter().enumerate() {
                    if let Some(k) = n.skill
                        && r.tree[j][i] > 0
                    {
                        own.push(k);
                    }
                }
            }
        }
        r.learn.retain(|k| !SKILLS[*k].fac || own.contains(k));
        r.learn.dedup();
        if r.lv >= LV_MAX {
            r.xp = 0;
        }
        r.mp = mp.min(r.max_mp() as f32);
        r
    }
}

/// 放技能要用到的東西
pub struct Cast<'a, 'h> {
    pub world: &'a World,
    pub me: &'a mut Player,
    /// 看的方向(單位向量)
    pub look: [f32; 3],
    pub mobs: &'a mut mobs::Herd<'h>,
    pub hp: &'a mut Health,
    pub creative: bool,
    pub out: &'a mut Out,
    pub rnd: &'a mut dyn FnMut() -> f32,
}

fn solid_at(w: &World, x: f32, y: f32, z: f32) -> bool {
    solid(w.get(x.floor() as i32, y.floor() as i32, z.floor() as i32))
}
fn outside(w: &World, x: f32, y: f32, _z: f32) -> bool {
    y < Y0 as f32 || y >= CH as f32 || !w.loaded(x.floor() as i32, _z.floor() as i32)
}

/// 準心碰到方塊的地方(或 far 格外),再往下掉到地上
pub fn aim_point(w: &World, me: &Player, look: [f32; 3], far: f32) -> [f32; 3] {
    let ey = me.pos[1] + physics::EYE;
    let (mut x, mut y, mut z) = (me.pos[0], ey, me.pos[2]);
    let mut t = 0.5;
    while t <= far {
        let (nx, ny, nz) = (me.pos[0] + look[0] * t, ey + look[1] * t, me.pos[2] + look[2] * t);
        if outside(w, nx, ny, nz) || solid_at(w, nx, ny, nz) {
            break;
        }
        (x, y, z) = (nx, ny, nz);
        t += 0.5;
    }
    let mut n = 0;
    while n < 40 && y > Y0 as f32 + 0.5 && !solid_at(w, x, y - 0.5, z) {
        y -= 0.5;
        n += 1;
    }
    [x, y, z]
}

/// 從這裡往上,東西可以從多高開始掉下來(屋頂底下就低一點)
pub fn sky_above(w: &World, p: [f32; 3], up: f32) -> f32 {
    let mut t = p[1];
    while t < p[1] + up && !outside(w, p[0], t + 1.0, p[2]) && !solid_at(w, p[0], t + 1.0, p[2]) {
        t += 1.0;
    }
    t
}

/// 從 (x, y, z) 直直掉下去會站在哪個高度
pub fn stand_y(w: &World, x: f32, y: f32, z: f32) -> f32 {
    let mut t = y.floor();
    while t > 0.0 && !solid_at(w, x, t - 0.5, z) {
        t -= 1.0;
    }
    t
}

/// 火球爆開:會自己長的地面(土、石頭、沙、草地、樹葉、礦、雜草)炸掉,其他的(蓋的東西)不動。
/// 範圍是爆炸的 0.6;最多掉 6 個,每個 25% 機會。炸掉的地面上有竹子就整根倒,每一節都掉(不算在 6 個裡)。
/// 回傳掉出來的東西和位置
pub fn boom_blocks(w: &mut World, p: [f32; 3], big_r: f32, rnd: &mut dyn FnMut() -> f32) -> Vec<(Id, [f32; 3])> {
    let r = big_r * 0.6;
    let (x0, x1) = ((p[0] - r).floor() as i32, (p[0] + r).floor() as i32);
    let (y0, y1) = (((p[1] - r).floor() as i32).max(Y0 + 1), ((p[1] + r).floor() as i32).min(CH - 1));
    let (z0, z1) = ((p[2] - r).floor() as i32, (p[2] + r).floor() as i32);
    let mut drops = Vec::new();
    let mut bamboo = Vec::new();
    for cy in y0..=y1 {
        for cz in z0..=z1 {
            for cx in x0..=x1 {
                if !w.loaded(cx, cz) {
                    continue;
                }
                let (dx, dy, dz) = (cx as f32 + 0.5 - p[0], cy as f32 + 0.5 - p[1], cz as f32 + 0.5 - p[2]);
                if (dx * dx + dy * dy + dz * dz).sqrt() > r {
                    continue;
                }
                let b = w.get(cx, cy, cz);
                if !matches!(b, DIRT | GRASS | STONE | SAND | LEAF | SUGI | COAL | IRON | DIAMOND | TALL | SUSUKI) {
                    continue;
                }
                w.set(cx, cy, cz, AIR);
                bamboo.extend(crate::edit::fell_bamboo(w, [cx, cy, cz]));
                if !matches!(b, LEAF | SUGI | TALL | SUSUKI) && drops.len() < 6 && rnd() < 0.25 {
                    drops.push((items::drop_of(b), [cx as f32 + 0.5, cy as f32 + 0.5, cz as f32 + 0.5]));
                }
            }
        }
    }
    drops.extend(bamboo.into_iter().map(|c| (items::drop_of(BAMBOO), c.map(|v| v as f32 + 0.5))));
    drops
}
