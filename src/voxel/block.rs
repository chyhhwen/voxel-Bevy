//! 方塊種類,編號和網頁版一樣(index.html 的 AIR…ICE),之後讀網頁版存檔時不用換號。
//! 存檔裡一格就是一個 u8,所以新方塊只能加在沒用到的編號,不能改既有的。

pub const AIR: u8 = 0;
pub const SAND: u8 = 1;
pub const DIRT: u8 = 2;
pub const WOOD: u8 = 3;
pub const LEAF: u8 = 4;
pub const GLASS: u8 = 5;
pub const TORCH: u8 = 6;
pub const STONE: u8 = 7;
pub const COAL: u8 = 8;
pub const IRON: u8 = 9;
pub const DIAMOND: u8 = 10;
pub const GRASS: u8 = 11;
pub const FARM: u8 = 12;
pub const FARM_W: u8 = 13;
pub const FARM_F: u8 = 14;
pub const FARM_FW: u8 = 15;
pub const WATER: u8 = 16;
pub const TALL: u8 = 17;
pub const SPRINK: u8 = 18;
pub const SPRINK2: u8 = 19;
pub const BED: u8 = 20;
pub const PLANK: u8 = 21;
pub const EGG: u8 = 22;
pub const EGG3: u8 = 24;
pub const ROOF: u8 = 25;
pub const PLASTER: u8 = 26;
pub const TIMBER: u8 = 27;
pub const CEDAR: u8 = 28;
pub const SHOJI: u8 = 29;
pub const TATAMI: u8 = 30;
pub const LACQUER: u8 = 31;
pub const GRAVEL: u8 = 32;
pub const PAVING: u8 = 33;
pub const LANTERN: u8 = 34;
pub const TOURO: u8 = 35;
pub const SLAB_ROOF: u8 = 36;
pub const SLAB_ROOF_T: u8 = 37;
pub const SLAB_WOOD: u8 = 38;
pub const SLAB_WOOD_T: u8 = 39;
pub const SLOPE0: u8 = 40;
pub const SLOPE_END: u8 = 76;
pub const CHEST0: u8 = 76;
/// 芒草(秋天的芒花,砂丘上一叢一叢):網頁版這格是仙人掌,網頁版的人看到的還是仙人掌
pub const SUSUKI: u8 = 80;
pub const SNOWB: u8 = 81;
pub const BASALT: u8 = 82;
pub const MAGMA: u8 = 83;
pub const LAVA: u8 = 84;
pub const ICE: u8 = 85;
// ---- 以下是電腦版新加的(網頁版沒有這些編號,網頁版的人看不到) ----
/// 竹子:竹林的竹竿,一格一格疊上去,竹竿之間看得穿
pub const BAMBOO: u8 = 86;
/// 杉葉:杉木、雪松的深綠針葉(四季不變色、不開花)
pub const SUGI: u8 = 87;
/// 祠:石頭底座上的朱紅小屋頂,對它右鍵傳送到另一座祠(shrine.rs)
pub const SHRINE: u8 = 88;
/// 結界釘:釘在地上,8 格內的連成線、圍成圈,擋住怪物和動物(ward.rs)
pub const NAIL: u8 = 89;
/// 緋緋色金礦:只在 −32 以下,要翠玉鎬才挖得動
pub const HIHI: u8 = 90;
/// 拉門:上下兩格高,右鍵開關(edit::toggle_door)。91–98 是同一種門的樣子,見 `door_id`
pub const DOOR0: u8 = 91;
pub const DOOR_END: u8 = 99;
/// 被褥的下半(腳那頭):BED_FOOT0 + 枕頭在哪邊(0 +x、1 +z、2 −x、3 −z)。枕頭那頭是 BED;旁邊沒有下半的 BED 是以前一格的被褥。
/// 100 以後跟物品的編號重疊,方塊的資料要用 `items::of_block` 查
pub const BED_FOOT0: u8 = 99;
pub const BED_END: u8 = 103;
/// 一年四季都開著的樹葉(有特色的村子種的):0 櫻花、1 楓葉(橘)、2 紅葉、3 藤花、4 梅花。挖下來是一般的樹葉
pub const BLOOM0: u8 = 103;
pub const BLOOM_END: u8 = 108;
pub fn is_bloom(b: u8) -> bool {
    (BLOOM0..BLOOM_END).contains(&b)
}
/// 熄掉的石燈籠:只有鳥居裡的村子有(mirror.rs),對它右鍵點亮
pub const TOURO_OFF: u8 = 108;
/// 雲(只有雲上的城有,拿不到)
pub const CLOUD: u8 = 109;
/// 最後一個方塊編號(之後到作物之前的編號都當空氣)
pub const LAST: u8 = CLOUD;
/// 作物格:128 + 作物*4 + 階段(第 5 段才會用到)
pub const CROP0: u8 = 128;

/// 斜坡:SLOPE0 + (fam*3 + kind)*4 + dir。fam 0 陡(45°)、1 緩坡下半、2 緩坡上半;
/// kind 0 直的、1 外角、2 內角;dir 往哪邊升高:0 +x、1 +z、2 −x、3 −z。
pub const fn slope_id(fam: u8, kind: u8, dir: u8) -> u8 {
    SLOPE0 + (fam * 3 + kind) * 4 + dir
}
pub fn is_slope(b: u8) -> bool {
    (SLOPE0..SLOPE_END).contains(&b)
}
pub fn slope_fam(b: u8) -> u8 {
    ((b - SLOPE0) >> 2) / 3
}
pub fn slope_kind(b: u8) -> u8 {
    ((b - SLOPE0) >> 2) % 3
}
pub fn slope_dir(b: u8) -> u8 {
    (b - SLOPE0) & 3
}
/// 耕地(乾、濕、施肥)
pub fn is_farm(b: u8) -> bool {
    (FARM..=FARM_FW).contains(&b)
}
/// 種田要一直算的格子:耕地和作物
/// (寵物蛋 22–24 也記孵化進度)
pub fn is_farm_cell(b: u8) -> bool {
    is_farm(b) || b >= CROP0 || (22..=24).contains(&b)
}
/// 作物格是哪種作物、第幾階段(0 發芽 · 1 小苗 · 2 長大 · 3 成熟)
pub fn crop_of(b: u8) -> usize {
    ((b - CROP0) >> 2) as usize
}
pub fn stage_of(b: u8) -> u8 {
    (b - CROP0) & 3
}
pub fn crop_id(c: usize, st: u8) -> u8 {
    CROP0 + c as u8 * 4 + st
}
/// 成熟的金南瓜、星光果、月光花會發光(作物 29、30、31)
pub fn glows(b: u8) -> bool {
    b >= CROP0 && stage_of(b) == 3 && crop_of(b) >= 29
}
pub fn is_chest(b: u8) -> bool {
    (CHEST0..CHEST0 + 4).contains(&b)
}

/// 拉門的編號:along_z 門片沿著 z 走(不然沿著 x)· open 開著 · upper 上半
pub const fn door_id(along_z: bool, open: bool, upper: bool) -> u8 {
    DOOR0 + along_z as u8 * 4 + open as u8 * 2 + upper as u8
}
pub fn is_door(b: u8) -> bool {
    (DOOR0..DOOR_END).contains(&b)
}
pub fn door_open(b: u8) -> bool {
    is_door(b) && (b - DOOR0) & 2 != 0
}
pub fn door_upper(b: u8) -> bool {
    is_door(b) && (b - DOOR0) & 1 != 0
}
pub fn door_along_z(b: u8) -> bool {
    is_door(b) && (b - DOOR0) & 4 != 0
}
pub fn is_bed_foot(b: u8) -> bool {
    (BED_FOOT0..BED_END).contains(&b)
}
pub fn is_bed(b: u8) -> bool {
    b == BED || is_bed_foot(b)
}
/// 被褥的枕頭朝哪邊;一格的舊被褥是 None。near(dx, dz) 是旁邊的方塊
pub fn bed_dir(b: u8, near: &dyn Fn(i32, i32) -> u8) -> Option<u8> {
    if is_bed_foot(b) {
        return Some(b - BED_FOOT0);
    }
    // 枕頭:下半在 d 的反方向,而且指著這裡
    [(-1, 0), (0, -1), (1, 0), (0, 1)].iter().zip(0u8..).find(|&(&(dx, dz), d)| b == BED && near(dx, dz) == BED_FOOT0 + d).map(|q| q.1)
}
/// 門片的厚度(格子中間這一段)、開著時露在外面的寬度
const DOOR_T: [f32; 2] = [7.0 / 16.0, 9.0 / 16.0];
pub const DOOR_REST: f32 = 5.0 / 16.0;
/// 門往哪邊縮:false 座標小的那邊(預設)、true 大的那邊。那邊要有牆;並排兩扇就各往外縮,中間讓開。
/// near(dx, dy, dz):旁邊的方塊。上下兩半都看下半旁邊的,才會縮進同一邊
pub fn door_flip(b: u8, near: &dyn Fn(i32, i32, i32) -> u8) -> bool {
    let dy = -(door_upper(b) as i32);
    let side = |s: i32| if door_along_z(b) { near(0, dy, s) } else { near(s, dy, 0) };
    let (lo, hi) = (side(-1), side(1));
    let wall = |n: u8| solid(n) && !is_door(n);
    let mate = |n: u8| is_door(n) && door_along_z(n) == door_along_z(b);
    !wall(lo) && (wall(hi) || (mate(lo) && !mate(hi)))
}
/// 門片在格子裡佔的範圍(低角、高角):關著是薄薄一整片,開著只剩旁邊一截
pub fn door_box(b: u8, near: &dyn Fn(i32, i32, i32) -> u8) -> ([f32; 3], [f32; 3]) {
    let (a, c) = if !door_open(b) {
        (0.0, 1.0)
    } else if door_flip(b, near) {
        (1.0 - DOOR_REST, 1.0)
    } else {
        (0.0, DOOR_REST)
    };
    let [t0, t1] = DOOR_T;
    if door_along_z(b) { ([t0, 0.0, a], [t1, 1.0, c]) } else { ([a, 0.0, t0], [c, 1.0, t1]) }
}
pub fn is_liquid(b: u8) -> bool {
    b == WATER || b == LAVA
}

/// 擋住身體的方塊(網頁版的 SOLID)。作物、火把、結界釘、水、雜草、芒草、床、蛋、燈籠、灑水器、岩漿、開著的門不擋。
pub fn solid(b: u8) -> bool {
    if b == AIR || b >= CROP0 {
        return false;
    }
    !matches!(b, TORCH | WATER | TALL | SUSUKI | SPRINK | SPRINK2 | BED | BED_FOOT0..BED_END | 22..=24 | LANTERN | LAVA | NAIL) && !door_open(b)
}

/// 方塊只佔一部分:1 斜坡、2 下半磚、3 上半磚、0 整格(或沒有)
pub fn shape(b: u8) -> u8 {
    match b {
        SLAB_ROOF | SLAB_WOOD => 2,
        SLAB_ROOF_T | SLAB_WOOD_T => 3,
        _ if is_slope(b) => 1,
        _ => 0,
    }
}

/// 火把光能不能穿過:1 能、2/3 斜坡和半磚(從開口那面照進來但不往外傳)、0 擋住
pub fn pass(b: u8) -> u8 {
    match shape(b) {
        3 => 3,
        1 | 2 => 2,
        _ if !solid(b) || b == GLASS || b == SHOJI || matches!(b, TOURO | TOURO_OFF | SHRINE) || is_door(b) => 1,
        _ => 0,
    }
}

/// 自己發的光(0–14)
pub fn emit(b: u8) -> u8 {
    match b {
        TORCH => 14,
        LANTERN => 13,
        TOURO | LAVA => 12,
        SHRINE => 9,
        MAGMA => 10,
        _ if glows(b) => 10,
        _ => 0,
    }
}

/// 樹葉(闊葉和杉葉):看得穿、天光穿過會暗一點、砍樹時一起清掉
pub fn leafy(b: u8) -> bool {
    b == LEAF || b == SUGI || is_bloom(b)
}
/// 樹幹(木頭和竹子)
pub fn trunk(b: u8) -> bool {
    b == WOOD || b == BAMBOO
}

/// 天光能不能穿過(樹葉也讓天光過,只是會暗一點,見 light.rs)
pub fn sky_pass(b: u8) -> bool {
    pass(b) != 0 || leafy(b) || b == BAMBOO
}

/// 怎麼畫
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Draw {
    None,
    /// 不透明整格
    Cube,
    /// 有洞的整格(樹葉):跟同種方塊相鄰的面也畫
    Holey,
    /// 半透明整格(玻璃、紙拉門):放另一個網格
    Glass,
    /// 液體:表面低一點,水半透明、岩漿發光
    Liquid,
    /// 半磚、斜坡
    Shape,
    /// 小模型(火把、燈籠、箱子、床、蛋、灑水器、拉門)
    Model,
    /// 交叉的兩片(雜草、作物)
    Cross,
}

pub fn draw(b: u8) -> Draw {
    match b {
        AIR => Draw::None,
        LEAF | SUGI | BAMBOO | BLOOM0..BLOOM_END => Draw::Holey,
        GLASS | SHOJI => Draw::Glass,
        WATER | LAVA => Draw::Liquid,
        TALL | SUSUKI => Draw::Cross,
        _ if b >= CROP0 => Draw::Cross,
        TORCH | NAIL | LANTERN | TOURO | TOURO_OFF | SHRINE | BED | BED_FOOT0..BED_END | SPRINK | SPRINK2 | 22..=24 => Draw::Model,
        _ if is_chest(b) || is_door(b) => Draw::Model,
        _ if shape(b) != 0 => Draw::Shape,
        _ if b > LAST => Draw::None,
        _ => Draw::Cube,
    }
}

/// 擋住旁邊方塊的面(不畫被它蓋住的面)
pub fn opaque_cube(b: u8) -> bool {
    draw(b) == Draw::Cube
}

/// 畫面上的名字(網頁版的 IT[id].n)
pub fn name(b: u8) -> &'static str {
    match b {
        SAND => "沙土",
        DIRT => "泥土",
        WOOD => "木頭",
        LEAF | BLOOM0..BLOOM_END => "樹葉",
        GLASS => "玻璃",
        TORCH => "竹燈籠",
        STONE => "石頭",
        COAL => "煤礦",
        IRON => "銅礦",
        DIAMOND => "翠玉礦",
        HIHI => "緋緋色金礦",
        GRASS => "草地",
        FARM => "耕地",
        FARM_W => "濕潤的耕地",
        FARM_F | FARM_FW => "施過肥的耕地",
        WATER => "水",
        TALL => "雜草",
        SPRINK => "灑水器",
        SPRINK2 => "高級灑水器",
        BED | BED_FOOT0..BED_END => "被褥",
        PLANK => "木板",
        22 => "寵物蛋",
        23 => "稀有寵物蛋",
        24 => "龍蛋",
        ROOF => "屋瓦",
        PLASTER => "白灰牆",
        TIMBER => "木柱",
        CEDAR => "燒杉板",
        SHOJI => "紙拉門",
        TATAMI => "榻榻米",
        LACQUER => "朱紅木",
        GRAVEL => "白碎石",
        PAVING => "石板",
        LANTERN => "紙燈籠",
        TOURO => "石燈籠",
        TOURO_OFF => "熄掉的石燈籠",
        CLOUD => "雲",
        SLAB_ROOF | SLAB_ROOF_T => "屋瓦半磚",
        SLAB_WOOD | SLAB_WOOD_T => "木板半磚",
        _ if is_slope(b) => {
            if slope_fam(b) == 0 { "屋瓦斜坡(陡)" } else { "屋瓦斜坡(緩)" }
        }
        _ if is_chest(b) => "箱子",
        SUSUKI => "芒草",
        SNOWB => "雪塊",
        BASALT => "火山岩",
        MAGMA => "岩漿石",
        LAVA => "岩漿",
        ICE => "冰塊",
        BAMBOO => "竹子",
        SUGI => "杉葉",
        SHRINE => "祠",
        NAIL => "結界釘",
        _ if is_door(b) => "拉門",
        _ => "空氣",
    }
}


/// 斜坡在格子內 (fx, fz) 的表面高度(0..1)
pub fn slope_top(b: u8, fx: f32, fz: f32) -> f32 {
    let d = slope_dir(b);
    let mut s = across(d, fx, fz);
    let kind = slope_kind(b);
    if kind != 0 {
        let s2 = across((d + 1) & 3, fx, fz);
        s = if kind == 1 { s.min(s2) } else { s.max(s2) };
    }
    slope_base(b) + slope_k(b) * s
}
pub fn slope_k(b: u8) -> f32 {
    if slope_fam(b) != 0 { 0.5 } else { 1.0 }
}
pub fn slope_base(b: u8) -> f32 {
    if slope_fam(b) == 2 { 0.5 } else { 0.0 }
}
/// 低邊 0、高邊 1
pub fn across(d: u8, fx: f32, fz: f32) -> f32 {
    match d & 3 {
        0 => fx,
        1 => fz,
        2 => 1.0 - fx,
        _ => 1.0 - fz,
    }
}

/// 實心部分從格子的哪裡開始
pub fn span_lo(b: u8) -> f32 {
    if shape(b) == 3 { 0.5 } else { 0.0 }
}
/// 格子內 [x0,x1]×[z0,z1] 這塊範圍裡,實心部分最高到哪(網頁版 spanHi)
pub fn span_hi(b: u8, x0: f32, x1: f32, z0: f32, z1: f32) -> f32 {
    match shape(b) {
        2 => return 0.5,
        1 => {}
        _ => return 1.0,
    }
    let top = |d: u8| match d & 3 {
        0 => x1,
        1 => z1,
        2 => 1.0 - x0,
        _ => 1.0 - z0,
    };
    let d = slope_dir(b);
    let mut s = top(d);
    match slope_kind(b) {
        1 => s = s.min(top(d + 1)),
        2 => s = s.max(top(d + 1)),
        _ => {}
    }
    slope_base(b) + slope_k(b) * s
}
