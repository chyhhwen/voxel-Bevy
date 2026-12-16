//! 方塊種類。存檔裡一格就是一個 u8,所以新方塊只能加在最後面,不能改既有的編號。

pub const AIR: u8 = 0;
pub const GRASS: u8 = 1;
pub const DIRT: u8 = 2;
pub const STONE: u8 = 3;
pub const SAND: u8 = 4;
pub const LOG: u8 = 5;
pub const LEAVES: u8 = 6;
pub const PLANKS: u8 = 7;
pub const BEDROCK: u8 = 8;

/// 快捷欄 1–6 能放的方塊(依序)。
pub const HOTBAR: [u8; 6] = [GRASS, DIRT, STONE, SAND, PLANKS, LOG];

/// 畫面上顯示的名字。Bevy 內建字型沒有中文字,所以先用英文。
pub fn name(id: u8) -> &'static str {
    match id {
        GRASS => "Grass",
        DIRT => "Dirt",
        STONE => "Stone",
        SAND => "Sand",
        LOG => "Log",
        LEAVES => "Leaves",
        PLANKS => "Planks",
        BEDROCK => "Bedrock",
        _ => "Air",
    }
}

/// 會擋路、也會遮住旁邊方塊的面。
pub fn is_solid(id: u8) -> bool {
    id != AIR
}

/// 挖不掉的方塊。
pub fn is_unbreakable(id: u8) -> bool {
    id == BEDROCK
}

/// 骨架階段先用頂點顏色代替材質圖。`top` 是朝上那一面,草地的頂面和側面顏色不同。
pub fn color(id: u8, top: bool) -> [f32; 3] {
    match (id, top) {
        (GRASS, true) => [0.36, 0.70, 0.27],
        (GRASS, false) => [0.53, 0.40, 0.25],
        (DIRT, _) => [0.53, 0.40, 0.25],
        (STONE, _) => [0.52, 0.52, 0.54],
        (SAND, _) => [0.86, 0.81, 0.58],
        (LOG, true) => [0.66, 0.53, 0.33],
        (LOG, false) => [0.42, 0.30, 0.18],
        (LEAVES, _) => [0.24, 0.52, 0.20],
        (PLANKS, _) => [0.74, 0.58, 0.36],
        (BEDROCK, _) => [0.20, 0.20, 0.22],
        _ => [1.0, 0.0, 1.0],
    }
}
