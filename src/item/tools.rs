//! 職業道具:四個職業各一種(武士籠手、弓手矢筒、陰陽師符卷、式神使召喚鈴),戴在身上第 8 格。
//! 只有同職業戴著才有用:那個職業的技能威力變高、冷卻變短。分 6 級,第一級選職業時送,
//! 之後用上一級 + 那區 Boss 的素材 + 暗核合成(順序跟翅膀一樣)。

use crate::items::{self, Id};

/// 第一個職業道具的編號;職業 j 第 t 級是 TOOL0 + j * 6 + t(970–993,裝備是 900–969 和 1000 起)
pub const TOOL0: Id = 970;
/// 每個職業的道具叫什麼(順序照 rpg::JOBS)
pub const KIND: [&str; 4] = ["籠手", "矢筒", "符卷", "召喚鈴"];
/// 合成要幾個那區的素材、幾個暗核
pub const NEED_MAT: u16 = 4;
pub const NEED_CORE: u16 = 2;

pub struct Tier {
    /// 名字的前兩個字
    pub n: &'static str,
    /// 技能威力 +%
    pub dmg: f32,
    /// 技能冷卻 −%
    pub cd: f32,
    pub sell: u32,
    /// 顏色(圖示用)
    pub col: [f32; 3],
}
pub static TIERS: [Tier; 6] = [
    Tier { n: "見習", dmg: 5.0, cd: 5.0, sell: 0, col: [168.0, 136.0, 100.0] },
    Tier { n: "傘紙", dmg: 10.0, cd: 8.0, sell: 40, col: [212.0, 72.0, 66.0] },
    Tier { n: "天狗", dmg: 15.0, cd: 11.0, sell: 60, col: [78.0, 80.0, 102.0] },
    Tier { n: "琥珀", dmg: 20.0, cd: 14.0, sell: 80, col: [236.0, 164.0, 56.0] },
    Tier { n: "熔岩", dmg: 30.0, cd: 17.0, sell: 110, col: [255.0, 110.0, 32.0] },
    Tier { n: "寒冰", dmg: 40.0, cd: 20.0, sell: 140, col: [150.0, 214.0, 255.0] },
];

pub fn id(job: usize, t: usize) -> Id {
    TOOL0 + (job * TIERS.len() + t) as Id
}
/// (職業, 第幾級);不是職業道具就 None
pub fn of(id: Id) -> Option<(usize, usize)> {
    let k = id.checked_sub(TOOL0)? as usize;
    (k < KIND.len() * TIERS.len()).then(|| (k / TIERS.len(), k % TIERS.len()))
}
pub fn all() -> Vec<Id> {
    (0..KIND.len()).flat_map(|j| (0..TIERS.len()).map(move |t| id(j, t))).collect()
}
pub fn name(job: usize, t: usize) -> String {
    format!("{}{}", TIERS[t].n, KIND[job])
}
/// 合成:上一級 + 那區素材 ×4 + 暗核 ×2(t ≥ 1)
pub fn recipe(job: usize, t: usize) -> [(Id, u16); 3] {
    [(id(job, t - 1), 1), (items::MAT0 + t as Id - 1, NEED_MAT), (items::DARK_CORE, NEED_CORE)]
}
/// 怎麼拿到
pub fn source(job: usize, t: usize) -> String {
    if t == 0 { "選職業時送的".to_string() } else { format!("合成:{} + {} ×{NEED_MAT} + 暗核 ×{NEED_CORE}", name(job, t - 1), items::name(items::MAT0 + t as Id - 1)) }
}
/// 物品說明
pub fn how(job: usize, t: usize) -> String {
    let k = &TIERS[t];
    let j = crate::rpg::JOBS[job].n;
    format!("{j}戴著:{j}的技能威力 +{}%、冷卻 −{}%。{}", k.dmg, k.cd, source(job, t))
}
/// 現在的職業戴不上這個:回傳提示
pub fn wrong_job(id: Id, job: Option<usize>) -> Option<String> {
    let (j, _) = of(id)?;
    (job != Some(j)).then(|| format!("這是{}的道具,{}才戴得上", crate::rpg::JOBS[j].n, crate::rpg::JOBS[j].n))
}
/// 戴著的職業道具對現在職業的技能:(威力倍數, 冷卻倍數);職業不對或沒戴是 (1, 1)
pub fn bonus(job: Option<usize>, worn: Option<(usize, usize)>, skill_job: usize) -> (f32, f32) {
    match worn {
        Some((j, t)) if job == Some(j) && skill_job == j => (1.0 + TIERS[t].dmg / 100.0, 1.0 - TIERS[t].cd / 100.0),
        _ => (1.0, 1.0),
    }
}

/// 選了職業 job:戴著別的職業的道具就脫回背包;身上和背包都沒有這個職業的,送第一級。
/// 回傳背包放不下、要掉在腳邊的
pub fn on_pick(worn: &mut crate::gear::Worn, bag: &mut items::Bag, job: usize) -> Vec<items::Slot> {
    use crate::gear::TOOL;
    let mut out = Vec::new();
    if worn.tool().is_some_and(|(j, _)| j != job) {
        let q = worn.s[TOOL];
        if worn.unequip(bag, TOOL).is_none() {
            worn.s[TOOL] = items::Slot::EMPTY;
            worn.changed();
            out.push(q);
        }
    }
    let has = |s: &items::Slot| of(s.id).is_some_and(|(j, _)| j == job);
    if !worn.s.iter().any(has) && !bag.s.iter().any(has) {
        let q = items::Slot::new(id(job, 0), 1);
        match bag.s.iter().position(|s| s.id == 0) {
            Some(i) => bag.s[i] = q,
            None => out.push(q),
        }
    }
    out
}
