//! 挖方塊和放方塊,照網頁版 place / placeSlab / placeSlope / reshape 移過來。
//! 斜坡相鄰成直角時自動變成屋脊角(外角)和屋谷角(內角)。

use crate::block::*;
use crate::physics::{DX, DZ, Player, RayHit, touches_player};
use crate::world::{CH, World, Y0};

/// 視線方向最接近哪一邊:0 +x、1 +z、2 −x、3 −z
pub fn facing_dir(look: [f32; 3]) -> u8 {
    if look[0].abs() > look[2].abs() {
        if look[0] > 0.0 { 0 } else { 2 }
    } else if look[2] > 0.0 {
        1
    } else {
        3
    }
}

/// 放進空格(水、岩漿、雜草會讓開),不能卡到玩家
pub fn put_block(w: &mut World, p: &Player, x: i32, y: i32, z: i32, b: u8) -> bool {
    let cur = w.get(x, y, z);
    if !(Y0..CH).contains(&y) || !w.loaded(x, z) || (cur != AIR && !is_liquid(cur) && cur != TALL) {
        return false;
    }
    if solid(b) && touches_player(p, b, x, y, z) {
        return false;
    }
    w.set(x, y, z, b)
}

/// 挖掉一格;旁邊的斜坡可能不再是角
pub fn break_block(w: &mut World, [x, y, z]: [i32; 3]) -> u8 {
    let b = w.get(x, y, z);
    if b == AIR || !(Y0 + 1..CH).contains(&y) {
        return AIR; // 最底層挖不掉
    }
    // 門、被褥的另一半一起拿掉
    let half = other_half(w, [x, y, z]);
    w.set(x, y, z, AIR);
    if let Some([x, y, z]) = half {
        w.set(x, y, z, AIR);
    }
    for k in 0..4 {
        reshape(w, x + DX[k], y, z + DZ[k], Some(((k + 2) & 3) as u8));
    }
    b
}

/// 門、被褥的另一半在哪(不是、或只剩這一半就 None)
fn other_half(w: &World, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
    let b = w.get(x, y, z);
    if is_door(b) {
        let o = if door_upper(b) { y - 1 } else { y + 1 };
        let q = w.get(x, o, z);
        return (is_door(q) && door_upper(q) != door_upper(b)).then_some([x, o, z]);
    }
    if !is_bed(b) {
        return None;
    }
    let d = bed_dir(b, &|dx, dz| w.get(x + dx, y, z + dz))? as usize;
    // 下半往枕頭找,枕頭往反方向找
    let s = if b == BED { -1 } else { 1 };
    let c = [x + s * DX[d], y, z + s * DZ[d]];
    is_bed(w.get(c[0], c[1], c[2])).then_some(c)
}

/// 門的下半在哪(點到哪一半都一樣);不是門就 None
pub fn door_foot(w: &World, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
    let b = w.get(x, y, z);
    is_door(b).then(|| [x, if door_upper(b) { y - 1 } else { y }, z])
}
/// 把門打開或關上(兩半一起);回傳有沒有動。關上之前要自己確定門口沒有人
pub fn set_door(w: &mut World, c: [i32; 3], open: bool) -> bool {
    let Some([x, y, z]) = door_foot(w, c) else { return false };
    let mut moved = false;
    for yy in [y, y + 1] {
        let b = w.get(x, yy, z);
        if is_door(b) && door_open(b) != open {
            moved |= w.set(x, yy, z, door_id(door_along_z(b), open, door_upper(b)));
        }
    }
    moved
}
/// 這個身體(腳底中心 p、半寬 r、高 h)有沒有站在門口(門的下半在 c):有的話門關不起來
pub fn in_doorway([x, y, z]: [i32; 3], p: [f32; 3], r: f32, h: f32) -> bool {
    let (xf, yf, zf) = (x as f32, y as f32, z as f32);
    p[0] + r > xf && p[0] - r < xf + 1.0 && p[2] + r > zf && p[2] - r < zf + 1.0 && p[1] + h > yf && p[1] < yf + 2.0
}

/// 挖掉一格(一節竹子,或竹子底下的地面)之後,上面連著的竹子整段斷掉;回傳斷掉的格子(由下往上,不含挖的那一格)
pub fn fell_bamboo(w: &mut World, [x, y, z]: [i32; 3]) -> Vec<[i32; 3]> {
    let mut cut = Vec::new();
    for yy in y + 1..CH {
        if w.get(x, yy, z) != BAMBOO {
            break;
        }
        break_block(w, [x, yy, z]);
        cut.push([x, yy, z]);
    }
    cut
}

/// 手上拿著 sel,對著 o 按右鍵
pub fn place(w: &mut World, p: &Player, o: &RayHit, sel: u8, look: [f32; 3]) -> bool {
    if sel == AIR || sel > LAST {
        return false;
    }
    if sel == SLAB_ROOF || sel == SLAB_WOOD {
        return place_slab(w, p, o, sel);
    }
    if is_slope(sel) {
        return place_slope(w, p, o, slope_fam(sel) != 0, look);
    }
    if is_door(sel) {
        return place_door(w, p, o, look);
    }
    if sel == BED {
        return place_bed(w, o, look);
    }
    let [x, y, z] = o.prev;
    let b = if is_chest(sel) { CHEST0 + ((facing_dir(look) + 2) & 3) } else { sel };
    put_block(w, p, x, y, z, b)
}

/// 被褥:指到的那格是腳那頭,枕頭在你看過去的那邊;那邊放不下就換個方向。四邊都放不下就不放
fn place_bed(w: &mut World, o: &RayHit, look: [f32; 3]) -> bool {
    let [x, y, z] = o.prev;
    let free = |x: i32, z: i32| {
        let b = w.get(x, y, z);
        (Y0..CH).contains(&y) && w.loaded(x, z) && (b == AIR || is_liquid(b) || b == TALL)
    };
    let f = facing_dir(look);
    let Some(d) = [f, (f + 1) & 3, (f + 3) & 3, (f + 2) & 3].into_iter().find(|&d| free(x, z) && free(x + DX[d as usize], z + DZ[d as usize])) else { return false };
    w.set(x, y, z, BED_FOOT0 + d) && w.set(x + DX[d as usize], y, z + DZ[d as usize], BED)
}

/// 拉門:上下兩格都要空。點到門洞的上面那格也會落到地上;門片順著兩邊的牆(或旁邊那扇門),看不出來就正對著你
fn place_door(w: &mut World, p: &Player, o: &RayHit, look: [f32; 3]) -> bool {
    let [x, mut y, z] = o.prev;
    let free = |y: i32| {
        let b = w.get(x, y, z);
        (Y0..CH).contains(&y) && (b == AIR || is_liquid(b) || b == TALL)
    };
    if free(y - 1) && (!free(y - 2) || !free(y + 1)) {
        y -= 1;
    }
    if !w.loaded(x, z) || !free(y) || !free(y + 1) {
        return false;
    }
    let holds = |dx: i32, dz: i32| {
        let b = w.get(x + dx, y, z + dz);
        let ok = if is_door(b) { door_along_z(b) == (dz != 0) } else { solid(b) };
        ok as i32
    };
    let (ax, az) = (holds(-1, 0) + holds(1, 0), holds(0, -1) + holds(0, 1));
    let along_z = if ax != az { az > ax } else { facing_dir(look) & 1 == 0 };
    if (0..2).any(|k| touches_player(p, DOOR0, x, y + k, z)) {
        return false;
    }
    w.set(x, y, z, door_id(along_z, false, false)) && w.set(x, y + 1, z, door_id(along_z, false, true))
}

/// 半磚放在指到的那一半(方塊頂面 → 下半磚,側面上半 → 上半磚);
/// 半磚疊在同種半磚空的那一半 → 變成整塊屋瓦或木板
fn place_slab(w: &mut World, p: &Player, o: &RayHit, sel: u8) -> bool {
    let full = if sel == SLAB_ROOF { ROOF } else { PLANK };
    let [bx, by, bz] = o.block;
    let b = w.get(bx, by, bz);
    let ny = o.n[1];
    if (b == sel && ny > 0.5) || (b == sel + 1 && ny < -0.5) {
        return w.set(bx, by, bz, full);
    }
    let [x, y, z] = o.prev;
    let nb = w.get(x, y, z);
    if nb == sel || nb == sel + 1 {
        return w.set(x, y, z, full);
    }
    let top = ny < -0.5 || (ny.abs() < 0.5 && o.p[1] - y as f32 > 0.5);
    put_block(w, p, x, y, z, if top { sel + 1 } else { sel })
}

/// 屋頂斜坡。指著斜坡的斜面:往屋頂上方接下一塊(緩坡下半接上半,同一高度)。
/// 不然放在那一面前面:旁邊是斜坡就同方向,靠著方塊側面就靠著它,放在東西上面就朝你看的方向升高
fn place_slope(w: &mut World, p: &Player, o: &RayHit, gentle: bool, look: [f32; 3]) -> bool {
    let [hx, hy, hz] = o.block;
    let hb = w.get(hx, hy, hz);
    let [nx, ny, nz] = o.n;
    if is_slope(hb) && ny > 0.05 && ny < 0.99 {
        let d = if nx.abs() > nz.abs() {
            if nx < 0.0 { 0 } else { 2 }
        } else if nz < 0.0 {
            1
        } else {
            3
        };
        let (x, z) = (hx + DX[d], hz + DZ[d]);
        return if slope_fam(hb) == 1 {
            put_slope(w, p, x, hy, z, if gentle { 2 } else { 0 }, d as u8)
        } else {
            put_slope(w, p, x, hy + 1, z, if gentle { 1 } else { 0 }, d as u8)
        };
    }
    let [x, y, z] = o.prev;
    let mut fam = if gentle { 1 } else { 0 };
    let d = if is_slope(hb) {
        if gentle && slope_fam(hb) != 0 {
            fam = slope_fam(hb);
        }
        facing_of(w, hx, hy, hz)
    } else if ny.abs() < 0.5 {
        if nx.abs() > nz.abs() {
            if nx > 0.0 { 2 } else { 0 }
        } else if nz > 0.0 {
            3
        } else {
            1
        }
    } else {
        facing_dir(look)
    };
    if gentle && !is_slope(hb) {
        let (lx, lz) = (x - DX[d as usize], z - DZ[d as usize]);
        let lb = w.get(lx, y, lz);
        if (is_slope(lb) && slope_fam(lb) == 1 && facing_of(w, lx, y, lz) == d)
            || (ny.abs() < 0.5 && o.p[1] - y as f32 > 0.5)
        {
            fam = 2;
        }
    }
    put_slope(w, p, x, y, z, fam, d)
}

/// 先放直的,再讓它和旁邊的斜坡變成該有的角
fn put_slope(w: &mut World, p: &Player, x: i32, y: i32, z: i32, fam: u8, d: u8) -> bool {
    if !put_block(w, p, x, y, z, slope_id(fam, 0, d)) {
        return false;
    }
    reshape(w, x, y, z, None);
    for k in 0..4 {
        reshape(w, x + DX[k], y, z + DZ[k], None);
    }
    true
}

/// from:剛被拿掉的那塊在哪個方向。角分不出原本朝哪邊,但如果有一邊靠著被拿掉的那塊,就是那邊
fn reshape(w: &mut World, x: i32, y: i32, z: i32, from: Option<u8>) {
    let b = w.get(x, y, z);
    if !is_slope(b) {
        return;
    }
    let mut f = facing_of(w, x, y, z);
    let (kind, d) = (slope_kind(b), slope_dir(b));
    if let Some(from) = from
        && kind != 0
    {
        let lean = if kind == 1 { from } else { (from + 2) & 3 };
        if lean == d || lean == ((d + 1) & 3) {
            f = lean;
        }
    }
    let nb = shape_for(w, slope_fam(b), f, x, y, z);
    if nb != b {
        w.set(x, y, z, nb);
    }
}

/// 斜坡是朝哪邊放的:直的就是它的方向;角從旁邊的斜坡推出來
pub fn facing_of(w: &World, x: i32, y: i32, z: i32) -> u8 {
    let b = w.get(x, y, z);
    let (d, kind, fam) = (slope_dir(b), slope_kind(b), slope_fam(b));
    if kind == 0 {
        return d;
    }
    let sg = if kind == 1 { 1 } else { -1 };
    for (f, side) in [(d, (d + 1) & 3), ((d + 1) & 3, d)] {
        let nb = w.get(x + sg * DX[f as usize], y, z + sg * DZ[f as usize]);
        if is_slope(nb) && slope_fam(nb) == fam && slope_kind(nb) == 0 && slope_dir(nb) == side {
            return f;
        }
    }
    d
}

/// 朝 d 放的斜坡,看旁邊(同種斜坡)該變成哪一塊
fn shape_for(w: &World, fam: u8, d: u8, x: i32, y: i32, z: i32) -> u8 {
    let same = |xx: i32, zz: i32| {
        let b = w.get(xx, y, zz);
        is_slope(b) && slope_fam(b) == fam
    };
    let same_way = |xx: i32, zz: i32| same(xx, zz) && facing_of(w, xx, y, zz) == d;
    let corner = |kind: u8, e: u8| slope_id(fam, kind, if e == ((d + 1) & 3) { d } else { (d + 3) & 3 });
    let (du, dz_) = (DX[d as usize], DZ[d as usize]);
    if same(x + du, z + dz_) {
        // 高的那邊過去有一塊朝直角方向升高:屋脊角
        let e = facing_of(w, x + du, y, z + dz_);
        if (e & 1) != (d & 1) && !same_way(x - DX[e as usize], z - DZ[e as usize]) {
            return corner(1, e);
        }
    }
    if same(x - du, z - dz_) {
        // 低的那邊過去:屋谷角
        let e = facing_of(w, x - du, y, z - dz_);
        if (e & 1) != (d & 1) && !same_way(x + DX[e as usize], z + DZ[e as usize]) {
            return corner(2, e);
        }
    }
    slope_id(fam, 0, d)
}
