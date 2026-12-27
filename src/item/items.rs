//! 物品:名字、挖多久、要什麼工具、挖下來給什麼、一組幾個;背包 30 格;合成表;箱子的格子怎麼搬。
//! 照網頁版的 IT / TKIND / RCP / give / take / chestApply / chDrop。不依賴 Bevy,`cargo test` 測得到。
//!
//! 物品編號跟網頁版一樣:方塊 1–99 就是方塊編號,100–107 材料,110 起工具,160–164 水壺水桶肥料。
//! 種子 200 起、作物 300 起、料理 400 起(第 5 段);寵物、裝備、召喚石、藍圖的編號也照網頁版,等各自的階段再加進來。

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::block::*;
use crate::{farm, fish, gear};

pub type Id = u16;

pub const BOW: Id = 100;
pub const ARROW: Id = 101;
pub const DARK_CORE: Id = 102;
pub const STICK: Id = 103;
pub const COAL_ITEM: Id = 104;
pub const IRON_INGOT: Id = 105;
pub const DIAMOND_ITEM: Id = 106;
/// 緋緋色金:地底 −32 以下的礦挖出來的,做最高一級的鎬和刀
pub const HIHI_ITEM: Id = 107;
pub const CAN: Id = 160;
pub const BUCKET: Id = 161;
pub const WATER_BUCKET: Id = 162;
pub const FERT: Id = 163;
pub const LAVA_BUCKET: Id = 164;
/// 釣竿(fish.rs):四級,165 普通、166 銅、167 翠玉、168 緋緋色金。後三級要找漁夫升級
pub const ROD: Id = 165;
/// 魚餌(fish.rs 的 BAITS):170 蚯蚓、171 螢光餌
pub const BAIT0: Id = 170;
/// 各區域怪物掉的素材(850 + 區域):破傘紙、天狗羽、砂丘琥珀、熔岩核心、寒冰結晶;855 是地底妖怪掉的冥骨
pub const MAT0: Id = 850;
/// 錫杖(陰陽師)、技能書(四本,順序:武士、弓手、陰陽師、式神使)、修練卷軸
pub const STAFF: Id = 800;
pub const BOOK0: Id = 810;
pub const SCROLL: Id = 820;
pub const SCROLL2: Id = 821;
/// 藏寶圖(treasure.rs):g 記著寶藏在哪,0 = 還沒看過
pub const TREASURE_MAP: Id = 822;
/// 契約符(band.rs):貼在妖怪身上收服牠
pub const PACT: Id = 823;
/// Boss 召喚石(860 + 區域):在那一區的祭壇旁邊右鍵叫出牠的 Boss(arena.rs)
pub const BOSS0: Id = 860;
/// 前五個照地區,最後一個在黃泉
pub const BOSS_N: [&str; 6] = ["大唐傘", "大天狗", "土蜘蛛", "輪入道", "雪女", "餓者髑髏"];
/// 冥府太刀:只有餓者髑髏會掉
pub const YOMI_SWORD: Id = 125;
/// 怪物召喚符(只有一般怪物):右鍵叫出一隻。只在創造模式的目錄裡,做不出來也撿不到。
/// 地面上的九種是 870–878;880 起是翅膀,所以後來加的(mobs::KINDS 14 起)從 886 接著排
pub const MOB0: Id = 870;
/// 叫第 k 種怪物的召喚符
pub fn mob_charm(k: usize) -> Id {
    if k < 9 { MOB0 + k as Id } else { 886 + (k - 14) as Id }
}
/// 召喚符叫的是第幾種怪物
pub fn mob_index(id: Id) -> Option<usize> {
    crate::mobs::normals().find(|&k| mob_charm(k) == id)
}
/// 藍圖(700 + k):一次蓋好一棟建築;名字和市集價格
pub const BP0: Id = 700;
/// 藍圖是第幾種
pub fn bp_index(id: Id) -> Option<usize> {
    (BP0..BP0 + BP_LIST.len() as Id).contains(&id).then(|| (id - BP0) as usize)
}
pub const BP_LIST: [(&str, u32); 5] = [("鳥居", 250), ("枯山水庭園", 400), ("民家", 900), ("神社", 1600), ("五重塔", 4200)];
pub const MATS: [(&str, u32); 6] = [("破傘紙", 8), ("天狗羽", 20), ("砂丘琥珀", 20), ("熔岩核心", 30), ("寒冰結晶", 30), ("冥骨", 35)];
/// 兩種斜坡物品:放下去才決定是哪一塊(方向、轉角)
pub const STEEP: Id = slope_id(0, 0, 0) as Id;
pub const GENTLE: Id = slope_id(1, 0, 0) as Id;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pick,
    Sword,
    Axe,
    Shovel,
    Hoe,
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub name: String,
    /// 空手挖幾秒(0 = 沒寫,當 0.5)
    pub hd: f32,
    /// 用哪種工具挖得快
    pub tl: Option<Tool>,
    /// 要幾級以上的工具才挖得動(1 木、2 石、3 鐵、4 鑽石、5 緋緋色金)
    pub tr: u8,
    /// 挖下來給什麼(0 = 自己)
    pub dp: Id,
    /// 一組最多幾個(0 = 64)
    pub st: u16,
    /// 工具:種類和等級
    pub tool: Option<(Tool, u8)>,
    pub spd: f32,
    pub dmg: i32,
    pub sell: u32,
    pub bow: bool,
}

/// 工具的五種材料等級:名字、用什麼做
pub const TMAT: [(&str, Id); 6] = [("", 0), ("竹", WOOD as Id), ("石", STONE as Id), ("銅", IRON_INGOT), ("翠玉", DIAMOND_ITEM), ("緋緋色金", HIHI_ITEM)];
/// 工具種類:種類、名字、第一個編號、要幾個材料、基本傷害、有幾級
const TKIND: [(Tool, &str, Id, u16, i32, u8); 5] = [
    (Tool::Pick, "鎬", 110, 3, 2, 5),
    (Tool::Sword, "刀", 120, 2, 4, 5),
    (Tool::Axe, "斧", 130, 3, 3, 3),
    (Tool::Shovel, "鏟", 140, 1, 1, 3),
    (Tool::Hoe, "鋤", 150, 2, 1, 4),
];

fn b(name: &str, hd: f32, tl: Option<Tool>, tr: u8, dp: Id, sell: u32) -> Info {
    Info { name: name.into(), hd, tl, tr, dp, sell, ..Default::default() }
}
fn m(name: &str, st: u16, sell: u32) -> Info {
    Info { name: name.into(), st, sell, ..Default::default() }
}

static IT: LazyLock<HashMap<Id, Info>> = LazyLock::new(|| {
    use Tool::*;
    let mut it: HashMap<Id, Info> = HashMap::new();
    let mut put = |id: u8, i: Info| {
        it.insert(id as Id, i);
    };
    put(SAND, b("沙土", 0.55, Some(Shovel), 0, 0, 0));
    put(DIRT, b("泥土", 0.55, Some(Shovel), 0, 0, 0));
    put(WOOD, b("木頭", 1.3, Some(Axe), 0, 0, 2));
    put(LEAF, b("樹葉", 0.3, None, 0, 0, 0));
    put(GLASS, b("玻璃", 0.4, None, 0, 0, 2));
    put(TORCH, b("竹燈籠", 0.1, None, 0, 0, 0));
    put(STONE, b("石頭", 1.6, Some(Pick), 1, 0, 1));
    put(COAL, b("煤礦", 2.2, Some(Pick), 1, COAL_ITEM, 0));
    put(IRON, b("銅礦", 2.8, Some(Pick), 2, IRON_INGOT, 0));
    put(DIAMOND, b("翠玉礦", 4.2, Some(Pick), 3, DIAMOND_ITEM, 0));
    put(HIHI, b("緋緋色金礦", 6.0, Some(Pick), 4, HIHI_ITEM, 0));
    put(GRASS, b("草地", 0.6, Some(Shovel), 0, DIRT as Id, 0));
    put(FARM, b("耕地", 0.55, Some(Shovel), 0, DIRT as Id, 0));
    put(FARM_W, b("濕潤的耕地", 0.55, Some(Shovel), 0, DIRT as Id, 0));
    put(FARM_F, b("施過肥的耕地", 0.55, Some(Shovel), 0, DIRT as Id, 0));
    put(FARM_FW, b("施過肥的耕地", 0.55, Some(Shovel), 0, DIRT as Id, 0));
    put(WATER, b("水", 0.0, None, 0, 0, 0));
    put(TALL, b("雜草", 0.05, None, 0, 0, 0));
    put(SPRINK, b("灑水器", 0.4, None, 0, 0, 60));
    put(SPRINK2, b("高級灑水器", 0.4, None, 0, 0, 200));
    put(BED, b("被褥", 0.4, None, 0, 0, 30));
    put(PLANK, b("木板", 1.0, Some(Axe), 0, 0, 1));
    put(22, Info { st: 16, ..b("寵物蛋", 0.3, None, 0, 0, 60) });
    put(23, Info { st: 16, ..b("稀有寵物蛋", 0.3, None, 0, 0, 200) });
    put(24, Info { st: 16, ..b("龍蛋", 0.3, None, 0, 0, 800) });
    put(SUSUKI, b("芒草", 0.05, None, 0, 0, 2));
    put(SNOWB, b("雪塊", 0.5, Some(Shovel), 0, 0, 1));
    put(BASALT, b("火山岩", 2.0, Some(Pick), 1, 0, 1));
    put(MAGMA, b("岩漿石", 2.4, Some(Pick), 2, 0, 6));
    put(LAVA, b("岩漿", 0.0, None, 0, 0, 0));
    put(ICE, b("冰塊", 0.8, Some(Pick), 0, 0, 1));
    put(BAMBOO, b("竹子", 1.0, Some(Axe), 0, 0, 1));
    put(SUGI, b("杉葉", 0.3, None, 0, 0, 0));
    put(ROOF, b("屋瓦", 1.0, Some(Pick), 0, 0, 2));
    put(PLASTER, b("白灰牆", 1.0, Some(Pick), 0, 0, 2));
    put(TIMBER, b("木柱", 1.2, Some(Axe), 0, 0, 2));
    put(CEDAR, b("燒杉板", 1.0, Some(Axe), 0, 0, 2));
    put(SHOJI, b("紙拉門", 0.4, None, 0, 0, 3));
    put(TATAMI, b("榻榻米", 0.6, None, 0, 0, 3));
    put(LACQUER, b("朱紅木", 1.0, Some(Axe), 0, 0, 3));
    put(GRAVEL, b("白碎石", 0.6, Some(Shovel), 0, 0, 1));
    put(PAVING, b("石板", 1.5, Some(Pick), 1, 0, 2));
    put(LANTERN, b("紙燈籠", 0.3, None, 0, 0, 8));
    put(TOURO, b("石燈籠", 1.5, Some(Pick), 1, 0, 20));
    put(SHRINE, b("祠", 1.5, Some(Pick), 1, 0, 40));
    put(NAIL, b("結界釘", 0.2, None, 0, 0, 4));
    put(SLAB_ROOF, b("屋瓦半磚", 0.7, Some(Pick), 0, 0, 1));
    put(SLAB_WOOD, b("木板半磚", 0.6, Some(Axe), 0, 0, 1));
    put(SLAB_ROOF_T, b("屋瓦半磚", 0.7, Some(Pick), 0, SLAB_ROOF as Id, 1));
    put(SLAB_WOOD_T, b("木板半磚", 0.6, Some(Axe), 0, SLAB_WOOD as Id, 1));
    for s in SLOPE0..SLOPE_END {
        let (item, name) = if slope_fam(s) != 0 { (GENTLE, "屋瓦斜坡(緩)") } else { (STEEP, "屋瓦斜坡(陡)") };
        put(s, b(name, 0.9, Some(Pick), 0, item, 1));
    }
    for d in 0..4 {
        put(CHEST0 + d, b("箱子", 1.4, Some(Axe), 0, CHEST0 as Id, 8));
    }
    for d in DOOR0..DOOR_END {
        put(d, b("拉門", 0.8, Some(Axe), 0, DOOR0 as Id, 4));
    }

    it.insert(BOW, Info { bow: true, ..m("弓", 1, 0) });
    it.insert(ARROW, m("箭", 0, 0));
    it.insert(DARK_CORE, m("暗核", 0, 10));
    it.insert(STICK, m("木棒", 0, 0));
    it.insert(COAL_ITEM, m("煤炭", 0, 5));
    it.insert(IRON_INGOT, m("銅錠", 0, 15));
    it.insert(DIAMOND_ITEM, m("翠玉", 0, 80));
    it.insert(HIHI_ITEM, m("緋緋色金", 0, 200));
    for (k, name, first, _, d, tiers) in TKIND {
        for t in 1..=tiers {
            let spd = ((1.0 + t as f32 * 1.9) * 10.0).round() / 10.0;
            let dmg = (d as f32 + t as f32 * 1.4).floor() as i32;
            let name = format!("{}{}", TMAT[t as usize].0, name);
            it.insert(first + t as Id - 1, Info { name, st: 1, tool: Some((k, t)), spd, dmg, ..Default::default() });
        }
    }
    it.insert(YOMI_SWORD, Info { name: "冥府太刀".into(), st: 1, sell: 600, tool: Some((Sword, 5)), spd: 10.5, dmg: 14, ..Default::default() });
    it.insert(CAN, m("澆水壺", 1, 0));
    it.insert(BUCKET, m("銅壺", 1, 0));
    it.insert(WATER_BUCKET, m("裝水的銅壺", 1, 0));
    it.insert(FERT, m("肥料", 0, 4));
    it.insert(LAVA_BUCKET, m("裝岩漿的銅壺", 1, 0));
    for (t, r) in fish::RODS.iter().enumerate() {
        it.insert(ROD + t as Id, m(r.n, 1, 0));
    }
    for (k, b) in fish::BAITS.iter().enumerate() {
        it.insert(BAIT0 + k as Id, m(b.n, 0, 0));
    }
    for (k, q) in fish::FISH.iter().enumerate() {
        it.insert(fish::FISH0 + k as Id, m(q.n, 0, q.p));
    }
    for (k, (name, sell)) in MATS.iter().enumerate() {
        it.insert(MAT0 + k as Id, m(name, 0, *sell));
    }
    for (t, k) in crate::wings::TIERS.iter().enumerate() {
        it.insert(crate::wings::WING0 + t as Id, m(k.n, 1, k.sell));
    }
    for id in crate::tools::all() {
        let (j, t) = crate::tools::of(id).unwrap();
        it.insert(id, m(&crate::tools::name(j, t), 1, crate::tools::TIERS[t].sell));
    }
    it.insert(STAFF, Info { dmg: 3, ..m("錫杖", 1, 0) });
    for (i, sk) in ["戰吼", "鷹眼", "治療術", "召喚狐狸"].iter().enumerate() {
        it.insert(BOOK0 + i as Id, m(&format!("{sk}之卷"), 16, 0));
    }
    it.insert(SCROLL, m("修練卷軸", 16, 0));
    it.insert(SCROLL2, m("高級修練卷軸", 16, 0));
    it.insert(TREASURE_MAP, m("藏寶圖", 1, 40));
    it.insert(PACT, m("契約符", 16, 0));
    // 種田(第 5 段):種子、收成的作物、料理。賣價在市集(第 7 段)算
    for (i, c) in farm::CROPS.iter().enumerate() {
        it.insert(farm::SEED0 + i as Id, m(&format!("{}種子", c.n), 0, 0));
        it.insert(farm::CROP_ITEM0 + i as Id, m(c.n, 0, 0));
    }
    for (j, d) in farm::DISHES.iter().enumerate() {
        it.insert(farm::DISH0 + j as Id, m(d.n, 16, 0));
    }
    // 寵物帶回來的料理材料(第 6 段)
    for (k, (n, st, sell)) in [("雞蛋", 0, 8), ("牛奶", 16, 12), ("蜂蜜", 16, 25), ("松茸", 0, 80)].into_iter().enumerate() {
        it.insert(crate::pets::ITEM_EGG + k as Id, m(n, st, sell));
    }
    // 第 7 段:裝備、召喚石、藍圖
    for s in 0..gear::SETS.len() {
        for p in 0..gear::PARTS.len() {
            let id = gear::id(s, p);
            it.insert(id, m(&format!("{}{}", gear::SETS[s].n, gear::PARTS[p].n), 1, gear::sell(id)));
        }
    }
    for (r, n) in BOSS_N.iter().enumerate() {
        it.insert(BOSS0 + r as Id, m(&format!("{n}召喚石"), 16, 40 + 20 * r as u32));
    }
    for k in crate::mobs::normals() {
        it.insert(mob_charm(k), m(&format!("{}召喚符", crate::mobs::KINDS[k].n), 16, 0));
    }
    for (k, (n, _)) in BP_LIST.iter().enumerate() {
        it.insert(BP0 + k as Id, m(&format!("{n}藍圖"), 16, 0));
    }
    it
});

static NONE: LazyLock<Info> = LazyLock::new(Info::default);

pub fn info(id: Id) -> &'static Info {
    IT.get(&id).unwrap_or(&NONE)
}
/// 方塊 b 的資料(挖多久、掉什麼)。被褥的下半跟物品的編號重疊,用枕頭那半的
pub fn of_block(b: u8) -> &'static Info {
    info(if is_bed(b) { BED } else if is_bloom(b) { LEAF } else { b } as Id)
}
pub fn exists(id: Id) -> bool {
    IT.contains_key(&id)
}
pub fn name(id: Id) -> &'static str {
    &info(id).name
}
pub fn max_stack(id: Id) -> u16 {
    match info(id).st {
        0 => 64,
        s => s,
    }
}
/// 畫面右下角會畫出來的手上東西:只有武器和工具(方塊、素材、食物都不畫)
pub fn in_hand(id: Id) -> bool {
    let i = info(id);
    i.tool.is_some() || i.bow || i.dmg > 0 || matches!(id, CAN | BUCKET | WATER_BUCKET | LAVA_BUCKET) || fish::rod_of(id).is_some() || crate::tools::of(id).is_some()
}
/// 拿在手上照亮幾格(0 = 不會亮)。只是看得清楚,不會擋怪物出生,也不會幫作物照光:那要放在地上
pub fn hand_light(id: Id) -> f32 {
    if id == TORCH as Id || id == LANTERN as Id { 10.0 } else { 0.0 }
}
/// 拿在手上右鍵會放成方塊的(耕地、水、雜草不行)
pub fn placeable(id: Id) -> bool {
    id > 0 && id < 100 && !(FARM as Id..=FARM_FW as Id).contains(&id) && id != WATER as Id && id != TALL as Id
}
/// 所有物品編號(小到大),給測試和圖示用
pub fn all() -> Vec<Id> {
    let mut v: Vec<Id> = IT.keys().copied().collect();
    v.sort_unstable();
    v
}

// ---- 挖方塊 ----

/// 拿著 held 挖方塊 b 的速度倍數(對的工具才快)
pub fn break_speed(b: u8, held: Id) -> f32 {
    let t = info(held);
    match (t.tool, of_block(b).tl) {
        (Some((k, _)), Some(tl)) if k == tl => t.spd,
        _ => 1.0,
    }
}
/// 挖一秒前進多少(到 1 就挖下來)
pub fn mine_rate(b: u8, held: Id) -> f32 {
    let hd = match of_block(b).hd {
        h if h > 0.0 => h,
        _ => 0.5,
    };
    break_speed(b, held) / hd
}
/// 拿的東西等級不夠時的提示,夠的話 None
pub fn tier_hint(b: u8, held: Id) -> Option<String> {
    let bi = of_block(b);
    let have = info(held).tool.map_or(0, |t| t.1);
    (bi.tr > have).then(|| {
        format!("需要{}質以上的{}", TMAT[bi.tr as usize].0, if bi.tl == Some(Tool::Pick) { "鎬" } else { "工具" })
    })
}
/// 挖下方塊 b 拿到什麼
pub fn drop_of(b: u8) -> Id {
    match of_block(b).dp {
        _ if is_bed(b) => BED as Id,
        _ if is_bloom(b) => LEAF as Id,
        0 => b as Id,
        d => d,
    }
}

// ---- 格子和背包 ----

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Slot {
    pub id: Id,
    pub n: u16,
    /// 裝備自己的屬性、藏寶圖指的地方(treasure::pack),其他東西都是 0
    pub g: u32,
}
impl Slot {
    pub const EMPTY: Slot = Slot { id: 0, n: 0, g: 0 };
    pub fn new(id: Id, n: u16) -> Slot {
        Slot { id, n, g: 0 }
    }
    pub fn is_empty(&self) -> bool {
        self.id == 0 || self.n == 0
    }
}

pub const BAG: usize = 30;
/// 第一排 6 格是快捷欄
pub const HOT: usize = 6;
/// 改這個數字時存檔(save.rs 的 VXC 版本)和連線(mp::VER)都要加一版
pub const CHEST_SLOTS: usize = 30;

/// 把 n 個 id 塞進這些格子:先疊到同樣的東西上,再放空格。回傳放不下的數量。
pub fn fill(slots: &mut [Slot], id: Id, mut n: u16, g: u32) -> u16 {
    let m = max_stack(id);
    for s in slots.iter_mut() {
        if n == 0 {
            break;
        }
        if s.id == id && s.n < m {
            let k = (m - s.n).min(n);
            s.n += k;
            n -= k;
        }
    }
    for s in slots.iter_mut() {
        if n == 0 {
            break;
        }
        if s.is_empty() {
            let k = m.min(n);
            *s = Slot { id, n: k, g };
            n -= k;
        }
    }
    n
}
/// 這些格子還放得下幾個(最多 n)
pub fn room(slots: &[Slot], id: Id, n: u16) -> u16 {
    let m = max_stack(id) as u32;
    let r: u32 = slots
        .iter()
        .map(|s| if s.is_empty() { m } else if s.id == id { m.saturating_sub(s.n as u32) } else { 0 })
        .sum();
    r.min(n as u32) as u16
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bag {
    pub s: [Slot; BAG],
}

impl Default for Bag {
    fn default() -> Self {
        Bag { s: [Slot::EMPTY; BAG] }
    }
}

impl Bag {
    /// 新世界的背包(跟網頁版 newKit 一樣):泥土、火把、木鋤、澆水壺、小麥/胡蘿蔔/馬鈴薯種子、兩個麵包
    pub fn new_kit() -> Bag {
        let mut b = Bag::default();
        b.s[0] = Slot::new(DIRT as Id, 16);
        b.s[1] = Slot::new(TORCH as Id, 8);
        b.s[2] = Slot::new(150, 1);
        b.s[3] = Slot::new(CAN, 1);
        b.s[4] = Slot::new(farm::SEED0, 8);
        b.s[5] = Slot::new(farm::SEED0 + 1, 4);
        b.s[6] = Slot::new(farm::SEED0 + 2, 4);
        b.s[7] = Slot::new(farm::DISH0, 2);
        b
    }
    /// 放進背包,回傳放不下的數量(呼叫的人把它丟在腳邊)
    pub fn give(&mut self, id: Id, n: u16, g: u32) -> u16 {
        if id == 0 || !exists(id) {
            return 0;
        }
        fill(&mut self.s, id, n, g)
    }
    pub fn room_for(&self, id: Id, n: u16) -> u16 {
        room(&self.s, id, n)
    }
    pub fn count(&self, id: Id) -> u32 {
        self.s.iter().filter(|s| s.id == id).map(|s| s.n as u32).sum()
    }
    pub fn has(&self, id: Id, n: u16) -> bool {
        self.count(id) >= n as u32
    }
    pub fn take(&mut self, id: Id, mut n: u16) -> bool {
        if !self.has(id, n) {
            return false;
        }
        for s in self.s.iter_mut() {
            if n == 0 {
                break;
            }
            if s.id == id {
                let k = s.n.min(n);
                s.n -= k;
                n -= k;
                if s.n == 0 {
                    *s = Slot::EMPTY;
                }
            }
        }
        true
    }
    /// 從第 i 格拿走 n 個(不夠就拿全部),回傳拿到的
    pub fn take_from(&mut self, i: usize, n: u16) -> Slot {
        let s = &mut self.s[i];
        let k = s.n.min(n);
        let out = Slot { id: s.id, n: k, g: s.g };
        s.n -= k;
        if s.n == 0 {
            *s = Slot::EMPTY;
        }
        out
    }
    /// 拖曳:第 i 格放到第 j 格,一樣的東西疊起來,不一樣就交換
    pub fn drag(&mut self, i: usize, j: usize) {
        if i == j || self.s[i].is_empty() {
            return;
        }
        let (a, b) = (self.s[i], self.s[j]);
        let m = max_stack(a.id);
        if a.id == b.id && b.n < m {
            let k = (m - b.n).min(a.n);
            self.s[j].n += k;
            self.s[i].n -= k;
            if self.s[i].n == 0 {
                self.s[i] = Slot::EMPTY;
            }
        } else {
            self.s[i] = b;
            self.s[j] = a;
        }
    }
    /// 分一半(往下取整)到第 to 格;沒指定就放第一個空格(先找快捷欄以外的)。回傳放到哪一格。
    pub fn split(&mut self, i: usize, to: Option<usize>) -> Option<usize> {
        let a = self.s[i];
        if a.is_empty() || a.n < 2 {
            return None;
        }
        let to = match to {
            Some(t) => t,
            None => (HOT..BAG).chain(0..HOT).find(|&j| self.s[j].is_empty())?,
        };
        let b = self.s[to];
        if to == i || (!b.is_empty() && b.id != a.id) {
            return None;
        }
        let k = a.n / 2;
        let k = if b.is_empty() { k } else { k.min(max_stack(a.id) - b.n) };
        if k == 0 {
            return None;
        }
        self.s[to] = Slot { id: a.id, n: if b.is_empty() { k } else { b.n + k }, g: a.g };
        self.s[i].n -= k;
        Some(to)
    }
}

// ---- 合成 ----

pub struct Recipe {
    pub ins: Vec<(Id, u16)>,
    pub out: (Id, u16),
}

/// 合成表,順序跟網頁版一樣。
pub static RECIPES: LazyLock<Vec<Recipe>> = LazyLock::new(|| {
    let r = |ins: &[(Id, u16)], out: (Id, u16)| Recipe { ins: ins.to_vec(), out };
    let (wood, leaf, plank, glass, torch) = (WOOD as Id, LEAF as Id, PLANK as Id, GLASS as Id, TORCH as Id);
    let (dirt, stone, sand, roof, shoji) = (DIRT as Id, STONE as Id, SAND as Id, ROOF as Id, SHOJI as Id);
    let wheat = farm::CROP_ITEM0;
    let mut v = vec![
        r(&[(wood, 1)], (torch, 4)),
        r(&[(wood, 1)], (STICK, 4)),
        r(&[(wood, 1)], (ARROW, 4)),
        r(&[(wood, 2), (leaf, 2)], (BOW, 1)),
        r(&[(DARK_CORE, 1)], (torch, 8)),
        r(&[(COAL_ITEM, 1), (STICK, 1)], (torch, 4)),
    ];
    for (_, _, first, c, _, tiers) in TKIND {
        for t in 1..=tiers {
            v.push(r(&[(TMAT[t as usize].1, c), (STICK, 2)], (first + t as Id - 1, 1)));
        }
    }
    v.extend([
        r(&[(wood, 1)], (plank, 4)),
        r(&[(IRON_INGOT, 3)], (BUCKET, 1)),
        r(&[(IRON_INGOT, 2), (plank, 1)], (CAN, 1)),
        r(&[(IRON_INGOT, 2), (glass, 1)], (SPRINK as Id, 1)),
        r(&[(IRON_INGOT, 2), (DIAMOND_ITEM, 1)], (SPRINK2 as Id, 1)),
        r(&[(plank, 3), (wheat, 3)], (BED as Id, 1)),
        r(&[(plank, 8)], (CHEST0 as Id, 1)),
        r(&[(plank, 6)], (DOOR0 as Id, 1)),
        r(&[(DARK_CORE, 1)], (FERT, 4)),
        r(&[(wheat, 4)], (FERT, 2)),
        r(&[(dirt, 2), (COAL_ITEM, 1)], (roof, 4)),
        r(&[(roof, 3)], (STEEP, 4)),
        r(&[(roof, 3)], (GENTLE, 4)),
        r(&[(roof, 1)], (SLAB_ROOF as Id, 2)),
        r(&[(plank, 1)], (SLAB_WOOD as Id, 2)),
        r(&[(stone, 1), (sand, 1)], (PLASTER as Id, 2)),
        r(&[(wood, 1)], (TIMBER as Id, 2)),
        r(&[(plank, 4), (COAL_ITEM, 1)], (CEDAR as Id, 4)),
        r(&[(STICK, 2), (farm::CROP_ITEM0 + 7, 1)], (shoji, 2)),
        r(&[(farm::CROP_ITEM0 + 6, 3)], (TATAMI as Id, 2)),
        r(&[(plank, 4), (IRON_INGOT, 1)], (LACQUER as Id, 4)),
        r(&[(stone, 1)], (GRAVEL as Id, 2)),
        r(&[(stone, 1)], (PAVING as Id, 1)),
        r(&[(shoji, 1), (torch, 1)], (LANTERN as Id, 1)),
        r(&[(stone, 4), (torch, 1)], (TOURO as Id, 1)),
        r(&[(stone, 4), (wood, 2), (IRON_INGOT, 1)], (SHRINE as Id, 1)),
        r(&[(IRON_INGOT, 1), (DARK_CORE, 1)], (NAIL as Id, 4)),
        r(&[(BAMBOO as Id, 2), (IRON_INGOT, 1)], (ROD, 1)),
        // 職業(第 4 段)
        r(&[(STICK, 2), (COAL_ITEM, 1)], (STAFF, 1)),
        r(&[(IRON_INGOT, 3), (plank, 4)], (BOOK0, 1)),
        r(&[(ARROW, 16), (IRON_INGOT, 2)], (BOOK0 + 1, 1)),
        r(&[(wheat, 6), (IRON_INGOT, 2)], (BOOK0 + 2, 1)),
        r(&[(DIAMOND_ITEM, 1), (plank, 4)], (BOOK0 + 3, 1)),
        r(&[(COAL_ITEM, 2), (plank, 2)], (SCROLL, 1)),
        r(&[(DIAMOND_ITEM, 1), (IRON_INGOT, 2)], (SCROLL2, 1)),
        r(&[(MAT0, 1), (DARK_CORE, 1)], (PACT, 3)),
    ]);
    // 裝備(第 7 段):鐵和鑽石用本身,各區的用那區的素材加鐵錠
    for (si, st) in gear::SETS.iter().enumerate() {
        let m = st.mat;
        let list: [&[(Id, u16)]; 5] = match (st.reg, m) {
            (None, IRON_INGOT) => [&[(m, 5)], &[(m, 8)], &[(m, 4)], &[(m, 3), (STICK, 1)], &[(m, 2), (DARK_CORE, 2)]],
            (None, _) => [&[(m, 3)], &[(m, 5)], &[(m, 2)], &[(m, 2), (STICK, 1)], &[(m, 1), (DARK_CORE, 2)]],
            _ => [
                &[(m, 4), (IRON_INGOT, 2)],
                &[(m, 6), (IRON_INGOT, 3)],
                &[(m, 3), (IRON_INGOT, 2)],
                &[(m, 3), (IRON_INGOT, 2), (STICK, 1)],
                &[(m, 4), (DARK_CORE, 2)],
            ],
        };
        for (p, ing) in list.into_iter().enumerate() {
            v.push(r(ing, (gear::id(si, p), 1)));
        }
    }
    // 召喚石:那區的素材和暗核(最難的兩隻再加一顆鑽石,黃泉的加一顆緋緋色金)
    for k in 0..6u16 {
        let mut ing = vec![(MAT0 + k, if k == 0 { 10 } else { 8 }), (DARK_CORE, [4, 6, 6, 8, 8, 10][k as usize])];
        if k == 5 {
            ing.push((HIHI_ITEM, 1));
        } else if k >= 3 {
            ing.push((DIAMOND_ITEM, 1));
        }
        v.push(r(&ing, (BOSS0 + k, 1)));
    }
    // 翅膀:前一級翅膀 + 那區 Boss 的素材 + 暗核(照村長主線的順序)
    for t in 1..crate::wings::TIERS.len() {
        v.push(r(&crate::wings::recipe(t), (crate::wings::WING0 + t as Id, 1)));
    }
    // 職業道具:前一級 + 那區 Boss 的素材 ×4 + 暗核 ×2
    for j in 0..crate::tools::KIND.len() {
        for t in 1..crate::tools::TIERS.len() {
            v.push(r(&crate::tools::recipe(j, t), (crate::tools::id(j, t), 1)));
        }
    }
    v
});

pub fn can_craft(bag: &Bag, r: &Recipe) -> bool {
    r.ins.iter().all(|&(id, n)| bag.has(id, n))
}
/// 做一個:材料夠就扣掉、成品放進背包。回傳放不下的成品數量(丟腳邊);材料不夠回傳 None。
/// 做一個:g 是裝備自己的屬性(做裝備時才擲,其他東西給 0)
pub fn craft(bag: &mut Bag, r: &Recipe, g: u32) -> Option<u16> {
    if !can_craft(bag, r) {
        return None;
    }
    for &(id, n) in &r.ins {
        bag.take(id, n);
    }
    Some(bag.give(r.out.0, r.out.1, g))
}

// ---- 箱子:點一下整組搬到另一邊,拖曳放到想要的格子 ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Area {
    Bag,
    Chest,
}

/// 點一下:箱子裡的整組搬進背包(放得下多少搬多少),背包的整組搬進箱子。回傳提示。
pub fn chest_tap(bag: &mut Bag, chest: &mut [Slot], src: Area, k: usize) -> Option<&'static str> {
    match src {
        Area::Chest => {
            let q = chest[k];
            if q.is_empty() {
                return None;
            }
            let n = bag.room_for(q.id, q.n);
            if n == 0 {
                return Some("背包滿了");
            }
            chest[k].n -= n;
            if chest[k].n == 0 {
                chest[k] = Slot::EMPTY;
            }
            bag.give(q.id, n, q.g);
        }
        Area::Bag => {
            let q = bag.s[k];
            if q.is_empty() {
                return None;
            }
            let n = room(chest, q.id, q.n);
            if n == 0 {
                return Some("箱子滿了");
            }
            bag.take_from(k, n);
            fill(chest, q.id, n, q.g);
        }
    }
    None
}

/// 拖曳:從 (src, k) 放到 (dst, j)。空格或同樣的東西就疊上去,不一樣就交換。
pub fn chest_drag(bag: &mut Bag, chest: &mut [Slot], src: Area, k: usize, dst: Area, j: usize) {
    if src == dst && k == j {
        return;
    }
    match (src, dst) {
        (Area::Bag, Area::Bag) => bag.drag(k, j),
        (Area::Chest, Area::Chest) => {
            let (a, b) = (chest[k], chest[j]);
            if a.is_empty() {
                return;
            }
            let m = max_stack(a.id);
            if a.id == b.id && b.n < m {
                let c = a.n.min(m - b.n);
                chest[j].n += c;
                chest[k].n -= c;
                if chest[k].n == 0 {
                    chest[k] = Slot::EMPTY;
                }
            } else {
                chest[k] = b;
                chest[j] = a;
            }
        }
        _ => {
            let (from, to): (&mut [Slot], &mut [Slot]) =
                if src == Area::Chest { (chest, &mut bag.s[..]) } else { (&mut bag.s[..], chest) };
            let (a, b) = (from[k], to[j]);
            if a.is_empty() {
                return;
            }
            // 一樣的東西疊滿了(裝備一格一件,永遠是滿的)就交換,跟在背包裡拖一樣
            if b.is_empty() || (b.id == a.id && b.n < max_stack(a.id)) {
                let n = a.n.min(max_stack(a.id) - if b.is_empty() { 0 } else { b.n });
                to[j] = Slot { id: a.id, n: if b.is_empty() { n } else { b.n + n }, g: a.g };
                from[k].n -= n;
                if from[k].n == 0 {
                    from[k] = Slot::EMPTY;
                }
            } else {
                from[k] = b;
                to[j] = a;
            }
        }
    }
}

/// 「全部放進箱子」之前記下每一格放了什麼。old 是同一個箱子上次記的(連按兩次不會忘記):現在背包裡沒有的東西才沿用
pub fn chest_home(bag: &Bag, old: Option<[Slot; BAG]>) -> [Slot; BAG] {
    let mut home = bag.s;
    if let Some(old) = old {
        for (h, o) in home.iter_mut().zip(old) {
            if h.is_empty() && !bag.s.iter().any(|q| q.id == o.id && q.g == o.g) {
                *h = o;
            }
        }
    }
    home
}
/// 全部拿出來:先照 home 放回原本的格子(那格被別的東西佔了就不放),剩下的背包放得下多少拿多少。回傳是不是有東西拿不出來。
pub fn chest_take_all(bag: &mut Bag, chest: &mut [Slot], home: Option<&[Slot; BAG]>) -> bool {
    for (s, h) in bag.s.iter_mut().zip(home.into_iter().flatten()) {
        if h.is_empty() || (!s.is_empty() && (s.id, s.g) != (h.id, h.g)) {
            continue;
        }
        for c in chest.iter_mut().filter(|c| !c.is_empty() && (c.id, c.g) == (h.id, h.g)) {
            let have = if s.is_empty() { 0 } else { s.n };
            let k = h.n.saturating_sub(have).min(c.n);
            if k == 0 {
                break;
            }
            *s = Slot { n: have + k, ..*h };
            c.n -= k;
            if c.n == 0 {
                *c = Slot::EMPTY;
            }
        }
    }
    let mut short = false;
    for k in 0..chest.len() {
        let q = chest[k];
        if q.is_empty() {
            continue;
        }
        let n = bag.room_for(q.id, q.n);
        if n < q.n {
            short = true;
        }
        if n > 0 {
            bag.give(q.id, n, q.g);
            chest[k].n -= n;
            if chest[k].n == 0 {
                chest[k] = Slot::EMPTY;
            }
        }
    }
    short
}
/// 全部放進箱子:整個背包,快捷欄也算。回傳是不是有東西放不進去。
pub fn chest_put_all(bag: &mut Bag, chest: &mut [Slot]) -> bool {
    let mut short = false;
    for j in 0..BAG {
        let q = bag.s[j];
        if q.is_empty() {
            continue;
        }
        let n = room(chest, q.id, q.n);
        if n < q.n {
            short = true;
        }
        if n > 0 {
            bag.take_from(j, n);
            fill(chest, q.id, n, q.g);
        }
    }
    short
}

/// 整理:一樣的疊在一起,照種類排好,空格排到最後。同一種裝備稀有度高的在前面
pub fn tidy(slots: &mut [Slot]) {
    let mut all: Vec<Slot> = slots.iter().copied().filter(|s| !s.is_empty()).collect();
    all.sort_by_key(|s| (crate::creative::order(s.id), s.id, std::cmp::Reverse(s.g)));
    let mut out: Vec<Slot> = Vec::new();
    for mut s in all {
        if let Some(l) = out.last_mut().filter(|l| (l.id, l.g) == (s.id, s.g)) {
            let k = max_stack(s.id).saturating_sub(l.n).min(s.n);
            l.n += k;
            s.n -= k;
        }
        if s.n > 0 {
            out.push(s);
        }
    }
    slots.fill(Slot::EMPTY);
    slots[..out.len()].copy_from_slice(&out);
}

/// 收進箱子:箱子裡已經有的東西,背包裡一樣的都放進去。快捷欄不動;裝備、工具這種一格一件的也不動(可能是比較好的那件)。
/// 回傳 (放進去幾個, 是不是有放不下的)
pub fn chest_stash(bag: &mut Bag, chest: &mut [Slot]) -> (u32, bool) {
    let (mut moved, mut short) = (0, false);
    for j in HOT..BAG {
        let q = bag.s[j];
        if q.is_empty() || max_stack(q.id) == 1 || !chest.iter().any(|c| !c.is_empty() && c.id == q.id) {
            continue;
        }
        let n = room(chest, q.id, q.n);
        short |= n < q.n;
        moved += n as u32;
        bag.take_from(j, n);
        fill(chest, q.id, n, q.g);
    }
    (moved, short)
}

// ---- 一句話說明這東西做什麼(網頁版 itemHow,只留已經搬過來的) ----

pub fn how(id: Id) -> String {
    let s = how0(id);
    // 寵物最愛吃的,加一句(網頁版也是)
    let fans: Vec<&str> = crate::pets::PETS.iter().filter(|d| d.food == id).map(|d| d.n).collect();
    if fans.is_empty() || s.is_empty() { s } else { format!("{s} · {}最愛吃", fans.join("、")) }
}

fn how0(id: Id) -> String {
    let it = info(id);
    if id == 0 || it.name.is_empty() {
        return String::new();
    }
    if let Some((k, t)) = it.tool {
        return match k {
            Tool::Pick => format!(
                "鎬:挖石頭和礦石,{}",
                ["", "能挖石頭、煤礦", "也能挖銅礦", "也能挖翠玉礦", "也能挖緋緋色金礦", "什麼礦都能挖,最快"][t as usize]
            ),
            Tool::Sword if id == YOMI_SWORD => format!("刀:打怪物,每下 {} 點傷害。做不出來,只有餓者髑髏會掉", it.dmg),
            Tool::Sword => format!("刀:打怪物,每下 {} 點傷害", it.dmg),
            Tool::Axe => "斧頭:砍木頭、木板很快".into(),
            Tool::Shovel => "鏟子:挖泥土、沙土、草地很快".into(),
            Tool::Hoe => format!("鋤頭:對草地或泥土右鍵,翻成可以種菜的耕地{}", if t >= 3 { "(一次 3×3)" } else { "" }),
        };
    }
    let s = match id {
        CAN => "對耕地右鍵澆水,周圍 3×3 濕潤一整天",
        BUCKET => "對著水或岩漿右鍵裝起來",
        LAVA_BUCKET => "右鍵把岩漿倒出來(碰到水變成火山岩)",
        WATER_BUCKET => "右鍵把水倒出來(稻米、甘蔗、芋頭要種在水旁邊)",
        FERT => "對耕地右鍵施肥,作物長快 50%",
        BOW => "右鍵射箭(背包裡要有箭)",
        ARROW => "弓的箭,用木頭做",
        DARK_CORE => "怪物掉的,可以做竹燈籠和肥料",
        STICK => "做工具和竹燈籠的材料",
        COAL_ITEM => "做竹燈籠的材料",
        IRON_INGOT => "做銅工具、銅壺、澆水壺、灑水器",
        DIAMOND_ITEM => "做翠玉工具和高級灑水器,也很值錢",
        HIHI_ITEM => "做緋緋色金鎬和緋緋色金刀,也很值錢",
        STAFF => "陰陽師的錫杖:近戰每下 3 點傷害",
        SCROLL => "右鍵讀:經驗 +40",
        SCROLL2 => "右鍵讀:經驗 +200",
        PACT => "對妖怪右鍵貼上去,最多三張牠就願意跟你走(Boss 不行)。先打傷牠可以少用幾張。收服的在寵物頁",
        TREASURE_MAP => "右鍵看寶藏在哪個方向、多遠,小地圖上也會有紅色叉叉。走到那裡往下挖兩格,會挖出寶箱。地城的寶箱裡有,釣魚偶爾也釣得到",
        _ => "",
    };
    if let Some(t) = fish::rod_of(id) {
        return fish::rod_how(t);
    }
    if let Some(k) = fish::bait_of(id) {
        return format!("放在背包裡,拋竿時自動用上,一條魚吃掉一個。{}", fish::BAITS[k].d);
    }
    if let Some(t) = crate::wings::tier_of(id) {
        return crate::wings::how(t);
    }
    if let Some((j, t)) = crate::tools::of(id) {
        return crate::tools::how(j, t);
    }
    if (BOOK0..BOOK0 + 4).contains(&id) {
        let job = ["武士", "弓手", "陰陽師", "式神使"][(id - BOOK0) as usize];
        return format!("右鍵讀:{job}學會「{}」", it.name.trim_end_matches("之卷"));
    }
    if !s.is_empty() {
        return s.into();
    }
    if let Some(c) = farm::seed_crop(id) {
        let cr = &farm::CROPS[c];
        return format!(
            "對耕地右鍵種下 · {}天的作物 · {} 小時成熟{}",
            farm::season_text(cr.s),
            cr.g,
            if cr.w { " · 要種在水旁邊" } else { "" }
        );
    }
    if farm::produce_crop(id).is_some() {
        return "可以在料理頁(背包的「料理」)煮成料理".into();
    }
    if id == crate::pets::ITEM_MILK {
        return "料理材料,也是貓最愛喝的".into();
    }
    if (crate::pets::ITEM_EGG..=crate::pets::ITEM_TRUFFLE).contains(&id) {
        return "料理材料,也可以賣錢".into();
    }
    if let Some(k) = fish::fish_of(id) {
        return fish::how(k);
    }
    if (22..=24).contains(&id) {
        return "放在地上會孵出寵物,旁邊放竹燈籠孵得快一倍".into();
    }
    if let Some(j) = farm::dish_of(id) {
        return format!("右鍵吃掉:{}", farm::fx_text(&farm::DISHES[j]));
    }
    if (BOSS0..BOSS0 + BOSS_N.len() as Id).contains(&id) {
        let k = (id - BOSS0) as usize;
        if k == crate::arena::YOMI {
            return "拿著它右鍵會告訴你黃泉在哪(地底最深處);到那裡的祭壇旁邊右鍵叫出餓者髑髏".into();
        }
        return format!("帶到{}的祭壇(小地圖上的紅色菱形),站在祭壇旁邊右鍵叫出{}", crate::terrain::REGION_NAMES[k], BOSS_N[k]);
    }
    if let Some(k) = mob_index(id) {
        return format!("右鍵在面前叫出一隻{}。叫出來的不怕太陽,創造模式的人也追(打不痛)", crate::mobs::KINDS[k].n);
    }
    if id == MAT0 + 5 {
        return "地底 0 以下的骨武者、鬼火、黃泉醜女掉的素材,可以做冥骨套裝和餓者髑髏召喚石,也可以賣錢".into();
    }
    if (MAT0..MAT0 + 5).contains(&id) {
        let k = (id - MAT0) as usize;
        let mob = ["唐傘小僧", "天狗", "砂婆", "火車", "雪入道"][k];
        return format!("{}的{}掉的素材,可以賣錢", crate::terrain::REGION_NAMES[k], mob);
    }
    let b = id as u8;
    let s = match b {
        TORCH => return format!("拿在手上照亮附近(按 {} 換到左手);右鍵放下,照亮四周", crate::bind::Act::Lamp.name()),
        BED => "佔兩格長,枕頭在遠的那頭。放下後,晚上對被褥右鍵睡到天亮",
        _ if is_chest(b) => "右鍵放下,再對它右鍵打開:可以放 30 格東西;打破箱子時,裡面的東西會掉出來",
        SPRINK => "放在田裡,周圍 3×3 的耕地一直保持濕潤",
        SPRINK2 => "放在田裡,周圍 5×5 的耕地一直保持濕潤",
        GLASS => "透明的方塊;玻璃屋頂下的作物不分季節",
        MAGMA => "方塊:右鍵放下,會發光",
        _ if id == STEEP => "45° 屋頂斜坡,朝你面對的方向往上斜;對著斜面右鍵往上接,轉角會自動接成屋簷的角",
        _ if id == GENTLE => "日式屋頂常見的緩坡(兩格升一格),上下兩段自動接好;對著斜面右鍵往上接,轉角自動接好",
        SLAB_ROOF | SLAB_WOOD => "半格高:點方塊頂面放下半格,點側面上半部放上半格;兩片疊起來變成一整塊",
        SHOJI => "半透明的紙門窗,固定不會開(要能進出的用拉門)。光透得過:晚上屋裡點燈,從外面看得到",
        _ if is_door(b) => "放在兩格高的洞口,右鍵打開、關上。關著的時候怪物進不來;並排放兩扇會往兩邊開",
        LANTERN => return format!("拿在手上照亮附近(按 {} 換到左手);右鍵放下,會發光", crate::bind::Act::Lamp.name()),
        TOURO => "右鍵放下,會發光",
        SHRINE => "放在地上。對祠右鍵,挑另一座祠傳送過去,每次 10 點魔力;大家共用同一份清單,最多 16 座",
        NAIL => "釘在地上,8 格內的會自動相連:兩根連成一條線,三根以上圍成一圈小結界。怪物和動物進不來也出不去,人可以走;擋不住 Boss 和箭",
        ROOF => "方塊:蓋在屋脊上;也能做成屋瓦斜坡和半磚",
        _ if placeable(id) => "方塊:右鍵放下",
        _ => "",
    };
    s.into()
}

/// 合成卡片上的文字:成品 ×n
pub fn recipe_title(r: &Recipe) -> String {
    if r.out.1 > 1 { format!("{} ×{}", name(r.out.0), r.out.1) } else { name(r.out.0).to_string() }
}
