//! 作物的 16×16 圖:照網頁版 cropSprite 搬過來(同樣的亂數種子、同樣的畫法)。
//! 每種作物 4 個階段:0 剛種、1 長葉、2 快熟、3 熟了。

use crate::farm::{Arch, CROPS};
use crate::textures::Rng;

pub type Px = [f32; 4];

fn c3(c: [f32; 3]) -> Px {
    [c[0], c[1], c[2], 255.0]
}
fn shade(c: Px, k: f32) -> Px {
    [(c[0] * k).min(255.0), (c[1] * k).min(255.0), (c[2] * k).min(255.0), 255.0]
}
/// JS 的 Math.round(.5 往上)
fn jround(v: f32) -> f32 {
    (v + 0.5).floor()
}

struct Sp {
    px: Vec<Px>,
    r: Rng,
    l: Px,
    ld: Px,
    lh: Px,
}
impl Sp {
    fn rnd(&mut self) -> f32 {
        self.r.next()
    }
    fn set(&mut self, x: f32, y: f32, c: Px) {
        let (x, y) = (jround(x), jround(y));
        if (0.0..16.0).contains(&x) && (0.0..16.0).contains(&y) {
            self.px[y as usize * 16 + x as usize] = c;
        }
    }
    fn leafy(&mut self) -> Px {
        if self.rnd() < 0.22 {
            self.ld
        } else if self.rnd() < 0.25 {
            self.lh
        } else {
            self.l
        }
    }
    fn blob(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, mut f: impl FnMut(&mut Sp, f32, f32, f32, f32) -> Px) {
        let mut y = (cy - ry).floor();
        while y <= cy + ry {
            let mut x = (cx - rx).floor();
            while x <= cx + rx {
                let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
                if dx * dx + dy * dy <= 1.0 {
                    let c = f(self, x, y, dx, dy);
                    self.set(x, y, c);
                }
                x += 1.0;
            }
            y += 1.0;
        }
    }
    fn stem(&mut self, x: f32, y0: f32, y1: f32, c: Px) {
        let mut y = y0;
        while y >= y1 {
            self.set(x, y, c);
            y -= 1.0;
        }
    }
    fn leaf_line(&mut self, x0: f32, y0: f32, dx: f32, dy: f32, n: f32) {
        let mut k = 0.0;
        while k < n {
            let c = if k == n - 1.0 { self.lh } else { self.leafy() };
            self.set(x0 + dx * k, y0 + dy * k, c);
            k += 1.0;
        }
    }
}

/// 一張作物圖(256 格,透明度 0 = 空)
pub fn sprite(c: usize, st: usize) -> Vec<Px> {
    let cr = &CROPS[c];
    let l = c3(cr.l);
    let f = c3(cr.f);
    let xc = cr.x.map(c3).unwrap_or(shade(f, 0.72));
    let ripe = st == 3;
    let glow = |col: Px| if cr.glow && ripe { [col[0], col[1], col[2], 240.0] } else { col };
    let mut s = Sp { px: vec![[0.0; 4]; 256], r: Rng::new(1000 + c as u32 * 13 + st as u32), l, ld: shade(l, 0.7), lh: shade(l, 1.22) };
    let (ld, lh) = (s.ld, s.lh);
    let hh = [3.0, 7.0, 11.0, 14.0][st];
    let stf = st as f32;
    use std::f32::consts::PI;
    match cr.arch {
        Arch::Grain => {
            for sx in [2.0, 5.0, 8.0, 11.0, 14.0] {
                let h = hh - (s.rnd() * 3.0).floor();
                let bend = if c == 6 && ripe { 1.0 } else { 0.0 };
                let mut y = 15.0;
                while y > 15.0 - h {
                    let col = if ripe {
                        shade(f, if y > 12.0 { 0.62 } else { 0.82 })
                    } else if y > 12.0 {
                        ld
                    } else {
                        l
                    };
                    s.set(sx + if y < 16.0 - h * 0.5 { bend } else { 0.0 }, y, col);
                    y -= 1.0;
                }
                if st >= 2 {
                    for k in 0..4 {
                        let k = k as f32;
                        s.set(sx - 1.0 + bend, 16.0 - h + k, if ripe { f } else { lh });
                        s.set(sx + 1.0 + bend, 17.0 - h + k, if ripe { shade(f, 1.1) } else { l });
                    }
                }
            }
        }
        Arch::Root => {
            let n = st + 3;
            let spread = if cr.big { 1.6 } else { 1.0 };
            for k in 0..n {
                let a = -PI / 2.0 + (k as f32 - (n as f32 - 1.0) / 2.0) * 0.42 * spread;
                let len = hh * if cr.big { 0.8 } else { 0.9 } - (k % 2) as f32 * 1.5;
                s.leaf_line(7.5, 15.0, a.cos() * 0.9, a.sin(), len);
                if cr.big && st >= 2 {
                    s.blob(7.5 + a.cos() * len, 15.0 + a.sin() * len, 1.6, 1.2, |s, _, _, _, _| s.leafy());
                }
            }
            if ripe {
                s.blob(7.5, 14.6, if c == 15 { 2.2 } else { 2.8 }, 1.8, |_, _, y, _, _| if y >= 15.0 { shade(f, 0.8) } else { f });
            }
        }
        Arch::Bush | Arch::Low | Arch::Star => {
            let low = cr.arch == Arch::Low;
            let rr = if low { [2.0, 3.2, 4.2, 4.8] } else { [2.0, 3.6, 5.2, 6.2] }[st];
            let k = if low { 0.7 } else { 0.95 };
            let cy = 15.5 - rr * k;
            s.blob(7.5, cy, rr * 1.15, rr * k, |s, _, _, _, _| s.leafy());
            s.stem(7.0, 15.0, jround(cy + rr * 0.5), ld);
            if st == 2 && (low || cr.arch == Arch::Star) {
                for _ in 0..3 {
                    let x = 4.0 + s.rnd() * 8.0;
                    let y = cy - rr * 0.5 + s.rnd() * rr;
                    s.set(x, y, [250.0, 250.0, 240.0, 255.0]);
                }
            }
            if ripe {
                let spots = match cr.ic {
                    "grape" => 3,
                    "leaf" => 0,
                    _ => 6,
                };
                for k in 0..spots {
                    let fx = 3.5 + s.rnd() * 8.5;
                    let fy = cy - rr * 0.6 + s.rnd() * rr * 1.2;
                    match cr.ic {
                        "eggplant" | "chili" | "pod" => {
                            for q in 0..3 {
                                let col = if q == 2 && cr.ic == "chili" { shade(f, 0.8) } else { f };
                                s.set(fx, fy + q as f32, col);
                            }
                        }
                        "bell" => {
                            let base = if k % 2 == 1 { xc } else { f };
                            s.set(fx, fy, base);
                            s.set(fx + 1.0, fy, base);
                            s.set(fx, fy + 1.0, shade(base, 0.85));
                            s.set(fx + 1.0, fy + 1.0, shade(base, 0.85));
                        }
                        "grape" => {
                            for q in 0..3 {
                                for w in 0..=(2 - q) {
                                    let col = if (q + w) % 2 == 1 { shade(f, 0.8) } else { f };
                                    s.set(fx + w as f32 + q as f32 * 0.5, fy + q as f32, col);
                                }
                            }
                        }
                        _ if cr.arch == Arch::Star => {
                            s.set(fx, fy, glow(f));
                            s.set(fx - 1.0, fy, glow(f));
                            s.set(fx + 1.0, fy, glow(f));
                            s.set(fx, fy - 1.0, glow(f));
                            s.set(fx, fy + 1.0, glow(shade(f, 0.85)));
                        }
                        _ => {
                            s.set(fx, fy, glow(f));
                            if cr.ic == "round" || cr.ic == "berry" {
                                s.set(fx + 1.0, fy, glow(f));
                                s.set(fx, fy + 1.0, glow(shade(f, 0.8)));
                                s.set(fx + 1.0, fy + 1.0, glow(shade(f, 0.8)));
                            }
                        }
                    }
                }
                if cr.ic == "leaf" {
                    for _ in 0..8 {
                        let x = 3.0 + s.rnd() * 10.0;
                        let y = cy - rr * 0.7 + s.rnd() * rr * 0.8;
                        s.set(x, y, f);
                    }
                }
            }
        }
        Arch::Leafy => {
            let rr = [1.8, 3.4, 4.8, 5.6][st];
            s.blob(7.5, 15.0 - rr * 0.55, rr * 1.3, rr * 0.75, |s, _, _, _, _| s.leafy());
            if st >= 2 {
                s.blob(7.5, 15.0 - rr * 0.75, rr * 0.6, rr * 0.5, |_, x, y, _, _| {
                    if !ripe {
                        lh
                    } else if (x + y) as i32 % 3 != 0 {
                        f
                    } else {
                        shade(f, 0.9)
                    }
                });
            }
        }
        Arch::Tall => {
            s.stem(7.0, 15.0, 16.0 - hh, l);
            s.stem(8.0, 15.0, 17.0 - hh, ld);
            let mut y = 14.0;
            while y > 17.0 - hh {
                s.leaf_line(7.0, y, -1.0, -0.5, 4.0 + stf);
                s.leaf_line(8.0, y - 1.0, 1.0, -0.5, 4.0 + stf);
                y -= 3.0;
            }
            if ripe {
                for q in 0..4 {
                    let q = q as f32;
                    s.set(9.0, 7.0 + q, f);
                    s.set(10.0, 8.0 + q, shade(f, 0.85));
                    s.set(5.0, 9.0 + q, f);
                }
                s.set(10.0, 7.0, l);
                s.set(4.0, 9.0, l);
                for q in 0..3 {
                    s.set(6.0 + q as f32, 1.0 + (q % 2) as f32, [210.0, 190.0, 120.0, 255.0]);
                }
            }
        }
        Arch::Cane => {
            for sx in [4.0, 8.0, 12.0] {
                let h = hh - (s.rnd() * 2.0).floor();
                let mut y = 15.0;
                while y > 15.0 - h {
                    s.set(sx, y, if (15.0 - y) as i32 % 4 == 3 { shade(f, 0.7) } else { f });
                    y -= 1.0;
                }
                if st >= 1 {
                    s.leaf_line(sx, 16.0 - h, -1.0, -0.4, 3.0);
                    s.leaf_line(sx, 16.0 - h, 1.0, -0.4, 3.0);
                }
            }
        }
        Arch::Gourd => {
            for _ in 0..3 + st {
                let dx = (s.rnd() - 0.5) * 2.2;
                let dy = -0.35 - s.rnd() * 0.3;
                s.leaf_line(7.5, 15.0, dx, dy, 3.0 + stf);
            }
            s.blob(4.0, 13.0, 1.6 + stf * 0.4, 1.2 + stf * 0.3, |s, _, _, _, _| s.leafy());
            s.blob(11.0, 13.0, 1.6 + stf * 0.4, 1.2 + stf * 0.3, |s, _, _, _, _| s.leafy());
            if st >= 2 {
                let rr = if ripe { 3.6 } else { 1.8 };
                let melon = cr.ic == "melon";
                s.blob(7.5, 15.4 - rr * 0.85, rr * 1.15, rr * 0.85, |_, x, _, dx, _| {
                    let band = if melon { (jround(x * 0.9) as i32 % 3).abs() == 0 } else { dx.abs() > 0.35 && dx.abs() < 0.55 };
                    glow(if band {
                        xc
                    } else if dx < -0.4 {
                        shade(f, 1.12)
                    } else {
                        f
                    })
                });
                if ripe && !melon {
                    s.set(7.5, 15.4 - rr * 1.75, ld);
                }
            }
        }
        Arch::Flower => {
            let h = if cr.tall { hh } else { hh.min([3.0, 6.0, 9.0, 11.0][st]) };
            s.stem(7.0, 15.0, 16.0 - h, l);
            if st >= 1 {
                s.leaf_line(7.0, 14.0, -1.0, -0.6, 3.0);
                s.leaf_line(8.0, 13.0, 1.0, -0.6, 3.0);
            }
            let ty = 16.0 - h;
            if st == 2 {
                let bud = if cr.ic == "lavender" { shade(f, 0.7) } else { lh };
                s.blob(7.0, ty, 1.0, 1.3, |_, _, _, _, _| bud);
            }
            if ripe {
                match cr.ic {
                    "sunflower" => s.blob(7.5, ty + 1.0, 3.4, 3.0, |_, _, _, dx, dy| if dx * dx + dy * dy < 0.3 { xc } else { f }),
                    "lavender" => {
                        for q in 0..5 {
                            let y = ty + q as f32;
                            s.set(7.0, y, f);
                            if q % 2 == 1 {
                                s.set(6.0, y, shade(f, 0.85));
                                s.set(8.0, y, shade(f, 0.85));
                            }
                        }
                    }
                    "tulip" => {
                        let top = jround(ty - 1.0);
                        s.blob(7.0, ty + 1.0, 2.0, 2.2, |_, x, y, _, _| if y == top && x == 7.0 { shade(f, 0.8) } else { f });
                    }
                    "moon" => {
                        for a in 0..5 {
                            let a = a as f32 * 1.257;
                            for q in 1..4 {
                                let col = glow(if q == 3 { shade(f, 1.1) } else { f });
                                s.set(7.0 + a.cos() * q as f32, ty + 1.0 + a.sin() * q as f32, col);
                            }
                        }
                        s.set(7.0, ty + 1.0, glow([255.0, 255.0, 220.0, 255.0]));
                    }
                    _ => s.blob(7.0, ty + 1.0, 2.3, 2.0, |_, x, y, _, _| glow(if (x + y) as i32 % 2 != 0 { f } else { shade(f, 0.8) })),
                }
            }
        }
        Arch::Pine => {
            for k in 0..6 + st {
                let a = -PI / 2.0 + (k as f32 - (5.0 + stf) / 2.0) * 0.38;
                s.leaf_line(7.5, 15.0, a.cos(), a.sin() * 0.8, 2.0 + stf * 1.6);
            }
            if ripe {
                s.blob(7.5, 10.5, 2.5, 3.0, |_, x, y, _, _| if (x + y) as i32 % 2 != 0 { f } else { shade(f, 0.7) });
                for q in 0..4 {
                    s.set(6.5 + q as f32 * 0.7, 6.0 - (q % 2) as f32, l);
                }
            }
        }
    }
    if st == 0 {
        s.set(7.0, 15.0, l);
        s.set(8.0, 14.0, lh);
        s.set(6.0, 14.0, l);
    }
    s.px
}
