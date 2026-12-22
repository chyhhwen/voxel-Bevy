//! 地上的東西:從背包丟出來的、打破箱子灑出來的、背包滿了放不下的。走過去就飛進背包。
//! 照網頁版的 tickDrops / tossFrom / dropAtFeet / chestGone / mergeDrops(連線時客人那邊只照房主傳來的畫,丟出去的交給房主)。
//! 地上的每個東西是一個實體(身上是 `Drop`);規則一次要看全部(疊在一起),所以用 `pile()` 借成一排。
//! 規則不碰畫面,`cargo test` 測得到。

use crate::block::{LAVA, WATER};
use crate::mobs::Held;
use crate::items::{self, Bag, Id, Slot};
use crate::physics::{EYE, box_free, fall_v, for_overlaps};
use crate::world::{World, Y0};

/// 最多幾個,再多最舊的消失
pub const DROP_MAX: usize = 512;
/// 半寬、高
pub const DROP_R: f32 = 0.125;
pub const DROP_H: f32 = 0.25;

#[derive(Clone, Debug, bevy::prelude::Component)]
pub struct Drop {
    pub id: u32,
    pub s: Slot,
    /// 底部中間
    pub p: [f32; 3],
    pub v: [f32; 3],
    /// 還要幾秒才撿得起來
    pub pick: f32,
    /// 躺著不動(每 mt 秒看一次底下有沒有變)
    pub rest: bool,
    pub mt: f32,
    /// 正飛向玩家
    pub mag: bool,
    /// 自己的時鐘(上下浮動用)
    pub t: f32,
}

#[derive(Default)]
#[derive(bevy::prelude::Resource)]
pub struct Drops {
    /// 這一幀新掉的、撿走 / 燒掉 / 疊掉的(還沒變成實體 / 還沒拿掉);sync 系統處理
    pub born: Vec<Drop>,
    pub gone: Vec<u32>,
    /// 全部清掉
    pub wipe: bool,
    /// 連線時當客人:地上的東西是房主的。這裡掉出去的記進 out 給房主,自己不生
    pub remote: bool,
    pub out: Vec<(Slot, [f32; 3], [f32; 3], f32)>,
    seq: u32,
    merge_t: f32,
    rng: u32,
}

/// 撿到的東西(畫面上提示「撿到 …」)
pub struct Picked {
    pub id: Id,
    pub n: u16,
}

fn hits(w: &World, p: [f32; 3]) -> bool {
    !box_free(w, (p[0] - DROP_R, p[0] + DROP_R, p[1], p[1] + DROP_H, p[2] - DROP_R, p[2] + DROP_R))
}

impl Drops {
    pub fn rnd(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 16_777_216.0
    }

    /// 多一個東西在地上(超過上限最舊的消失)
    pub fn spawn(&mut self, s: Slot, p: [f32; 3], v: [f32; 3], pick: f32) {
        if s.is_empty() || !items::exists(s.id) {
            return;
        }
        if self.remote {
            self.out.push((s, p, v, pick));
            return;
        }
        let t = self.rnd() * std::f32::consts::TAU;
        self.seq += 1;
        self.born.push(Drop { id: self.seq, s, p: [p[0], p[1].max(Y0 as f32), p[2]], v, pick, rest: false, mt: 0.0, mag: false, t });
    }

    /// 從站在 feet、面向 a(網頁版的角度:0 朝 +z)、仰角 b 的人手上丟出去:眼睛前面一點,往前上方飛 2–3 格
    pub fn toss(&mut self, w: &World, feet: [f32; 3], a: f32, b: f32, s: Slot) {
        let b = b.clamp(-0.35, 0.8);
        let cp = b.cos();
        let (lx, ly, lz) = (a.sin() * cp, b.sin(), a.cos() * cp);
        let sp = 4.0 + self.rnd() * 0.5;
        let mut p = [feet[0] + lx * 0.3, feet[1] + EYE - 0.45 + ly * 0.3, feet[2] + lz * 0.3];
        if hits(w, p) {
            p = [feet[0], feet[1] + 0.9, feet[2]]; // 鼻子貼著牆:從身體中間
        }
        self.spawn(s, p, [lx * sp, ly * sp + 1.6, lz * sp], 1.5);
    }

    /// 背包滿了放不下的,放在腳邊
    pub fn at_feet(&mut self, feet: [f32; 3], s: Slot) {
        self.spawn(s, [feet[0], feet[1] + 0.2, feet[2]], [0.0, 1.2, 0.0], 2.0);
    }

    /// 箱子被打破:裡面的東西灑出來
    pub fn spill(&mut self, cell: [i32; 3], slots: &[Slot]) {
        let (x, y, z) = (cell[0] as f32 + 0.5, cell[1] as f32 + 0.3, cell[2] as f32 + 0.5);
        for &q in slots.iter().filter(|q| !q.is_empty()) {
            let (r1, r2) = (self.rnd() - 0.5, self.rnd() - 0.5);
            let v = [(self.rnd() - 0.5) * 2.4, 2.0 + self.rnd() * 2.0, (self.rnd() - 0.5) * 2.4];
            self.spawn(q, [x + r1 * 0.4, y, z + r2 * 0.4], v, 0.6);
        }
    }

    /// 房主那邊的一個(客人照房主給的編號放)
    pub fn mirror(&mut self, id: u32, s: Slot, p: [f32; 3]) {
        let t = self.rnd() * std::f32::consts::TAU;
        self.born.push(Drop { id, s, p, v: [0.0; 3], pick: 0.0, rest: true, mt: 0.0, mag: false, t });
    }

    /// 全部清掉(sync 時拿掉實體)
    pub fn clear(&mut self) {
        self.wipe = true;
        self.born.clear();
        self.gone.clear();
    }

    /// 現在地上全部的(只看不改):實體的(去掉這一幀拿掉的)加上剛掉的
    pub fn all<'a>(&'a self, q: impl IntoIterator<Item = &'a Drop>) -> impl Iterator<Item = &'a Drop> {
        q.into_iter().filter(|d| !self.wipe && !self.gone.contains(&d.id)).chain(self.born.iter())
    }
}

/// 地上全部的東西借成一排(照 id 排,舊的在前);拿掉的記進 gone、新的放回 born
pub struct Pile<'a> {
    st: &'a mut Drops,
    pub list: Vec<Held<'a, Drop>>,
}

impl std::ops::Drop for Pile<'_> {
    fn drop(&mut self) {
        for d in self.list.drain(..) {
            if let Held::New(d) = d {
                self.st.born.push(d);
            }
        }
    }
}

impl std::ops::Deref for Pile<'_> {
    type Target = Drops;
    fn deref(&self) -> &Drops {
        self.st
    }
}
impl std::ops::DerefMut for Pile<'_> {
    fn deref_mut(&mut self) -> &mut Drops {
        self.st
    }
}

/// 從 Bevy 借:pile(&mut drops, &mut drop_q)
pub fn pile<'a>(st: &'a mut Drops, q: &'a mut bevy::prelude::Query<'_, '_, &'static mut Drop>) -> Pile<'a> {
    Pile::new(st, q.iter_mut().map(|d| d.into_inner()))
}

impl<'a> Pile<'a> {
    pub fn new(st: &'a mut Drops, live: impl IntoIterator<Item = &'a mut Drop>) -> Pile<'a> {
        let wipe = st.wipe;
        let mut list: Vec<Held<'a, Drop>> = live.into_iter().filter(|d| !wipe && !st.gone.contains(&d.id)).map(Held::Live).collect();
        list.extend(st.born.drain(..).map(Held::New));
        list.sort_by_key(|d| d.id);
        Pile { st, list }
    }
    /// 沒有實體的(測試用):全部都在 born 裡
    #[cfg(test)]
    pub fn alone(st: &'a mut Drops) -> Pile<'a> {
        Pile::new(st, std::iter::empty())
    }
    /// 拿掉第 k 個
    pub fn kill(&mut self, k: usize) -> Drop {
        match self.list.remove(k) {
            Held::Live(d) => {
                self.st.gone.push(d.id);
                d.clone()
            }
            Held::New(d) => d,
        }
    }

    /// 走一小步。feet = 玩家的腳(None = 撿不了,例如創造模式)。撿到的放進 bag,回傳撿到什麼。
    /// loaded(x, z):那一格的區塊載入了沒;沒載入的東西先停著。
    pub fn tick(
        &mut self,
        w: &World,
        h: f32,
        feet: Option<[f32; 3]>,
        bag: &mut Bag,
        loaded: impl Fn(f32, f32) -> bool,
    ) -> Vec<Picked> {
        let mut got = Vec::new();
        let mut k = self.list.len();
        while k > 0 {
            k -= 1;
            let d: &mut Drop = &mut self.list[k];
            if !loaded(d.p[0], d.p[2]) {
                continue;
            }
            d.t += h;
            let here = w.get(d.p[0].floor() as i32, (d.p[1] + 0.1).floor() as i32, d.p[2].floor() as i32);
            if here == LAVA {
                self.kill(k); // 燒掉了
                continue;
            }
            if d.pick > 0.0 {
                d.pick -= h;
            }
            if let Some(f) = feet
                && d.pick <= 0.0
                && !d.mag
            {
                let (dx, dy, dz) = (f[0] - d.p[0], f[1] + 0.6 - d.p[1], f[2] - d.p[2]);
                if dx * dx + dz * dz < 2.5 && dy > -1.0 && dy < 2.0 && bag.room_for(d.s.id, d.s.n) > 0 {
                    d.mag = true;
                    d.rest = false;
                }
            }
            if d.mag {
                match feet {
                    None => d.mag = false,
                    Some(f) => {
                        let (dx, dy, dz) = (f[0] - d.p[0], f[1] + 0.7 - d.p[1], f[2] - d.p[2]);
                        let dl = (dx * dx + dy * dy + dz * dz).sqrt();
                        if dl > 3.0 {
                            d.mag = false; // 走遠了:又掉下去
                        } else if dl < 0.5 {
                            let n = bag.room_for(d.s.id, d.s.n);
                            if n > 0 {
                                bag.give(d.s.id, n, d.s.g);
                                got.push(Picked { id: d.s.id, n });
                                d.s.n -= n;
                            }
                            if d.s.n == 0 {
                                self.kill(k);
                                continue;
                            }
                            d.mag = false;
                            d.pick = 1.0; // 剩下的放不下
                        } else {
                            let q = (h * 12.0).min(1.0);
                            d.p[0] += dx * q;
                            d.p[1] += dy * q;
                            d.p[2] += dz * q;
                            d.v = [0.0; 3];
                            continue;
                        }
                    }
                }
            }
            if d.rest {
                d.mt -= h;
                if d.mt > 0.0 {
                    continue;
                }
                d.mt = 0.25;
                if !hits(w, d.p) && hits(w, [d.p[0], d.p[1] - 0.04, d.p[2]]) {
                    continue;
                }
                d.rest = false;
            }
            if hits(w, d.p) {
                // 有方塊放進它待的地方:往上或往旁邊出來
                let (cx, cz, y1) = (d.p[0].floor() + 0.5, d.p[2].floor() + 0.5, d.p[1].floor() + 1.0);
                let tries = [[d.p[0], y1, d.p[2]], [cx + 1.0, d.p[1], cz], [cx - 1.0, d.p[1], cz], [cx, d.p[1], cz + 1.0], [cx, d.p[1], cz - 1.0]];
                let out = tries.into_iter().find(|&q| !hits(w, q));
                d.v = [0.0; 3];
                match out {
                    Some(q) => d.p = q,
                    None => {
                        d.rest = true; // 被圍住了:等著
                        d.mt = 1.0;
                    }
                }
                continue;
            }
            let wet = here == WATER;
            if wet {
                d.v[1] += (1.2 - d.v[1]) * (h * 3.0).min(1.0); // 浮上來
                let f = (-h * 2.5).exp();
                d.v[0] *= f;
                d.v[2] *= f;
            } else {
                d.v[1] = fall_v(d.v[1], h);
            }
            let x = d.p[0] + d.v[0] * h;
            if hits(w, [x, d.p[1], d.p[2]]) {
                d.v[0] *= -0.3; // 撞牆彈一點回來
            } else {
                d.p[0] = x;
            }
            let z = d.p[2] + d.v[2] * h;
            if hits(w, [d.p[0], d.p[1], z]) {
                d.v[2] *= -0.3;
            } else {
                d.p[2] = z;
            }
            let y = d.p[1] + d.v[1] * h;
            let mut ground = false;
            if hits(w, [d.p[0], y, d.p[2]]) {
                if d.v[1] < 0.0 {
                    // 落地:落在底下最高的東西上(半磚、斜坡也是)
                    let mut top = f32::MIN;
                    let cur = d.p[1];
                    for_overlaps(w, (d.p[0] - DROP_R, d.p[0] + DROP_R, y, cur + DROP_H, d.p[2] - DROP_R, d.p[2] + DROP_R), |_, _, _, _, hi, _| {
                        if hi <= cur + 1e-3 {
                            top = top.max(hi);
                        }
                        true
                    });
                    if top > f32::MIN {
                        d.p[1] = top;
                    }
                    ground = true;
                }
                d.v[1] = 0.0;
            } else {
                d.p[1] = y;
            }
            if d.p[1] < Y0 as f32 {
                d.p[1] = Y0 as f32;
                d.v[1] = 0.0;
                ground = true;
            }
            if ground {
                let f = (-h * 10.0).exp();
                d.v[0] *= f;
                d.v[2] *= f;
                if d.v[0] * d.v[0] + d.v[2] * d.v[2] < 0.004 && !wet {
                    d.v[0] = 0.0;
                    d.v[2] = 0.0;
                    d.rest = true;
                    d.mt = 0.25;
                }
            }
        }
        self.st.merge_t -= h;
        if self.st.merge_t <= 0.0 {
            self.st.merge_t = 0.5;
            self.merge();
        }
        got
    }

    /// 躺在一起的同樣東西疊成一組
    fn merge(&mut self) {
        let mut a = 0;
        while a < self.list.len() {
            if self.list[a].rest {
                let mut b = self.list.len();
                while b > a + 1 {
                    b -= 1;
                    let (da, db) = (&self.list[a], &self.list[b]);
                    if db.rest
                        && db.s.id == da.s.id
                        && db.s.g == da.s.g
                        && da.s.n + db.s.n <= items::max_stack(da.s.id)
                        && (da.p[0] - db.p[0]).abs() < 0.7
                        && (da.p[2] - db.p[2]).abs() < 0.7
                        && (da.p[1] - db.p[1]).abs() < 0.4
                    {
                        let (n, pick) = (db.s.n, db.pick);
                        self.kill(b);
                        let da: &mut Drop = &mut self.list[a];
                        da.s.n += n;
                        da.pick = da.pick.max(pick);
                    }
                }
            }
            a += 1;
        }
    }
}
