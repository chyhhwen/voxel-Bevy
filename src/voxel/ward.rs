//! 結界釘:地上的釘子 8 格內會自動連起來。兩根連成一條線,三根以上圍成一圈(小結界)。
//! 怪物和動物跨不過線;Boss 太強,擋不住(誰不受影響由 mobs.rs 決定)。不依賴 Bevy,`cargo test` 測得到。
//!
//! 連線只看釘子的位置,不看放的順序:存檔、連線都只要有方塊就好,不用另外記。

/// 兩根釘子最遠幾格(水平)會連在一起、高低最多差幾格
pub const LINK: i32 = 8;
pub const RISE: i32 = 3;
/// 怪物、動物的中心離線多近就走不過去(超過半格:停下來時一定在線旁邊那一格,找路才不會算錯邊)
pub const R: f32 = 0.55;
/// 線往下、往上幾格有效
const DOWN: f32 = 3.0;
const UP: f32 = 6.0;

type P2 = [f32; 2];

/// 一條線:兩根釘子底部的中心
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub a: [f32; 3],
    pub b: [f32; 3],
}

/// 連在一起的一組釘子(照連線的順序);ring:頭尾相連,圍成一圈
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub nails: Vec<[i32; 3]>,
    pub ring: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Wards {
    pub lines: Vec<Line>,
    pub sets: Vec<Set>,
}

fn mid(c: [i32; 3]) -> [f32; 3] {
    [c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5]
}

/// 一組釘子排成連線的順序:繞著中心轉一圈;排成一直線的從一頭排到另一頭,不算一圈
fn order(mut v: Vec<[i32; 3]>) -> Set {
    v.sort_unstable_by_key(|c| (c[0], c[2], c[1]));
    let a = v[0];
    let flat = v.iter().all(|b| v.iter().all(|c| {
        let cross = (b[0] - a[0]) as i64 * (c[2] - a[2]) as i64 - (b[2] - a[2]) as i64 * (c[0] - a[0]) as i64;
        cross == 0
    }));
    if flat {
        return Set { nails: v, ring: false };
    }
    let n = v.len() as f64;
    let (sx, sz) = v.iter().fold((0.0, 0.0), |s, c| (s.0 + (c[0] - a[0]) as f64, s.1 + (c[2] - a[2]) as f64));
    let polar = |c: &[i32; 3]| {
        let (x, z) = ((c[0] - a[0]) as f64 - sx / n, (c[2] - a[2]) as f64 - sz / n);
        (z.atan2(x), x.hypot(z))
    };
    v.sort_by(|p, q| {
        let (p, q) = (polar(p), polar(q));
        p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1))
    });
    Set { nails: v, ring: true }
}

impl Wards {
    /// 照釘子的位置重新連線
    pub fn link(nails: impl IntoIterator<Item = [i32; 3]>) -> Wards {
        let mut rest: Vec<[i32; 3]> = nails.into_iter().collect();
        rest.sort_unstable();
        let near = |p: &[i32; 3], q: &[i32; 3]| (p[0] - q[0]).pow(2) + (p[2] - q[2]).pow(2) <= LINK * LINK && (p[1] - q[1]).abs() <= RISE;
        let mut out = Wards::default();
        while let Some(first) = rest.pop() {
            let mut group = vec![first];
            let mut i = 0;
            while i < group.len() {
                let p = group[i];
                rest.retain(|q| {
                    let hit = near(&p, q);
                    if hit {
                        group.push(*q);
                    }
                    !hit
                });
                i += 1;
            }
            let set = order(group);
            out.lines.extend(set.nails.windows(2).map(|w| Line { a: mid(w[0]), b: mid(w[1]) }));
            if set.ring {
                out.lines.push(Line { a: mid(set.nails[set.nails.len() - 1]), b: mid(set.nails[0]) });
            }
            out.sets.push(set);
        }
        out
    }

    /// 這根釘子在哪一組
    pub fn set_of(&self, c: [i32; 3]) -> Option<&Set> {
        self.sets.iter().find(|s| s.nails.contains(&c))
    }

    /// 高度 y 的身體從 from 走到 to 會不會被線擋住:會碰到線、而且比原本更靠近才算(已經貼著線的可以離開)
    pub fn blocks(&self, from: P2, to: P2, y: f32) -> bool {
        self.lines.iter().any(|l| {
            l.level(to, y) && {
                let (f, t, b) = l.local(from, to);
                let d = seg_seg(f, t, b);
                d < R && d < dist_to(f, [0.0; 2], b)
            }
        })
    }

    /// 兩點中間有沒有隔著一條線
    pub fn between(&self, p: P2, q: P2, y: f32) -> bool {
        self.lines.iter().any(|l| {
            let (f, t, b) = l.local(p, q);
            l.level(q, y) && crosses(f, t, [0.0; 2], b)
        })
    }

    /// 在結界(一圈)裡面嗎
    pub fn inside(&self, p: P2, y: f32) -> bool {
        self.sets.iter().filter(|s| s.ring).any(|s| {
            let lo = s.nails.iter().map(|c| c[1]).min().unwrap_or(0) as f32 - DOWN;
            let hi = s.nails.iter().map(|c| c[1]).max().unwrap_or(0) as f32 + UP;
            if y < lo || y > hi {
                return false;
            }
            let mut odd = false;
            for (i, &c) in s.nails.iter().enumerate() {
                let (a, b) = (mid(c), mid(s.nails[(i + 1) % s.nails.len()]));
                if (a[2] > p[1]) != (b[2] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[2]) / (b[2] - a[2]) {
                    odd = !odd;
                }
            }
            odd
        })
    }
}

impl Line {
    /// 換成以 a 為原點的座標再算:離世界原點很遠時 f32 才不會有誤差
    fn local(&self, p: P2, q: P2) -> (P2, P2, P2) {
        let o = |v: P2| [v[0] - self.a[0], v[1] - self.a[2]];
        (o(p), o(q), o([self.b[0], self.b[2]]))
    }
    /// 高度 y 在不在線擋得到的範圍(線跟著兩根釘子的高低斜斜的)
    fn level(&self, at: P2, y: f32) -> bool {
        let (p, _, b) = self.local(at, at);
        let ly = self.a[1] + (self.b[1] - self.a[1]) * along(p, [0.0; 2], b);
        y >= ly - DOWN && y <= ly + UP
    }
}

/// p 投影到 a–b 上的位置 0–1
fn along(p: P2, a: P2, b: P2) -> f32 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dz * dz;
    if l2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0) }
}
/// 點 p 到線段 a–b 多遠
fn dist_to(p: P2, a: P2, b: P2) -> f32 {
    let t = along(p, a, b);
    (p[0] - a[0] - (b[0] - a[0]) * t).hypot(p[1] - a[1] - (b[1] - a[1]) * t)
}
/// 兩條線段(p–q 和 原點–b)最近多遠
fn seg_seg(p: P2, q: P2, b: P2) -> f32 {
    let o = [0.0; 2];
    if crosses(p, q, o, b) {
        return 0.0;
    }
    dist_to(p, o, b).min(dist_to(q, o, b)).min(dist_to(o, p, q)).min(dist_to(b, p, q))
}
/// 兩條線段有沒有交叉
fn crosses(p: P2, q: P2, a: P2, b: P2) -> bool {
    let side = |o: P2, u: P2, v: P2| (u[0] - o[0]) * (v[1] - o[1]) - (u[1] - o[1]) * (v[0] - o[0]);
    let (s1, s2, s3, s4) = (side(a, b, p), side(a, b, q), side(p, q, a), side(p, q, b));
    s1 * s2 <= 0.0 && s3 * s4 <= 0.0 && (s1 != 0.0 || s2 != 0.0)
}
