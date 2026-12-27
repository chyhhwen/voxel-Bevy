//! 你的百鬼夜行:用契約符收服一般的妖怪(12 種各一隻)。平常天黑後帶一隻出門(寵物頁點牠),
//! 百鬼夜行那晚全部都來,排在你後面走。天亮就回去。
//! 走路、打架跟召喚的動物是同一套(mobs.rs 的 Ally,`sk` 是 `SK`),連線時也跟牠們一樣各算各的、傳給大家看。
//! 收服了哪幾種跟著自己走(band.txt),在朋友的世界收服的也算。

use crate::*;
use crate::mobs::{ALLY_KINDS, KINDS, Mob, Puff};
use crate::ui::Inv;

/// Ally.sk:不是哪一招叫出來的,是這裡的
pub const SK: usize = 99;
/// 排隊:前後隔幾格
pub const GAP: f32 = 1.3;
/// 一隻一隻出來,隔幾秒
const EACH: f32 = 0.35;
/// 頭上的火:跟百鬼夜行的藍色鬼火分得出來
pub const FIRE: u32 = 0xffb45e;

/// 收服了哪幾種(一個位元一種,照 mobs::normals() 的順序)、平常晚上帶哪一種
#[derive(Clone, Debug, Default, PartialEq, bevy::prelude::Resource)]
pub struct Band {
    pub got: u32,
    pub lead: usize,
    /// 再幾秒換下一隻出來
    next: f32,
    /// 今晚說過「出門了」
    said: bool,
}

/// 一共幾種
pub fn all() -> usize {
    mobs::normals().count()
}
/// 第幾格是 KINDS 的第幾種
pub fn kind(slot: usize) -> usize {
    mobs::normals().nth(slot).unwrap_or(0)
}
/// KINDS 的第 k 種在第幾格(Boss 沒有)
pub fn slot(k: usize) -> Option<usize> {
    mobs::normals().position(|q| q == k)
}

impl Band {
    pub fn has(&self, slot: usize) -> bool {
        self.got >> slot & 1 == 1
    }
    pub fn n(&self) -> usize {
        self.got.count_ones() as usize
    }
    /// 現在該在外面的,排頭的在前面
    pub fn out(&self, tod: f32, parade: parade::Parade) -> Vec<usize> {
        if (parade::DAWN..parade::DUSK).contains(&tod) || !self.has(self.lead) {
            return Vec::new();
        }
        let rest = (0..all()).filter(|&s| s != self.lead && self.has(s) && parade == parade::Parade::Now);
        std::iter::once(self.lead).chain(rest).collect()
    }
    pub fn to_text(&self) -> String {
        format!("{} {}", self.got, self.lead)
    }
    pub fn from_text(t: &str) -> Band {
        let mut v = t.split_whitespace().map(|x| x.parse::<u32>().unwrap_or(0));
        let got = v.next().unwrap_or(0) & ((1 << all()) - 1);
        let lead = v.next().unwrap_or(0) as usize;
        // 帶的那隻不對就換成第一隻
        let lead = if lead < all() && got >> lead & 1 == 1 { lead } else { got.trailing_zeros().min(31) as usize };
        Band { got, lead, ..Default::default() }
    }
}

/// 貼一張契約符:剩三分之一血以下就收服(Some(0)),不然貼掉三分之一血(還要幾張)。最多三張
pub fn stick(hp: i32, mx: i32) -> (i32, i32) {
    let bite = (mx + 2) / 3;
    let rest = (hp - bite).max(1);
    if hp * 3 <= mx { (hp, 0) } else { (rest, if rest * 3 <= mx { 1 } else { 2 }) }
}

/// 房主(或自己玩):貼在第 i 隻身上。回傳還要幾張,0 = 收服了(那隻不見了)
pub fn paste(herd: &mut mobs::Herd, i: usize, out: &mut Vec<Puff>) -> i32 {
    let m: &mut Mob = &mut herd.list[i];
    let (hp, left) = stick(m.hp, m.mx);
    m.hp = hp;
    m.ht = 0.25;
    let at = [m.x, m.y + 0.6 * m.kind().h(), m.z];
    out.push(Puff::glyph(at, 0xfff0c4, 8, 0.6, 1.2));
    if left == 0 {
        out.push(Puff::new(at, FIRE, 26, 0.9, 2.2));
        herd.kill(i);
    }
    left
}

/// 拿著契約符對妖怪按右鍵。準心前面沒有妖怪:false(讓右鍵做別的)
pub(crate) fn pact(g: &mut Game, inv: &mut Inv, me: [f32; 3], look: [f32; 3]) -> bool {
    let mut herd = mobs::herd(&mut g.mobs, &mut g.mob_q, &mut g.arrow_q, &mut g.ally_q);
    let Some(i) = herd.under_aim(me, look) else { return false };
    let (id, k) = (herd.list[i].id, herd.list[i].k);
    let Some(s) = slot(k) else {
        inv.show_hint("Boss 不肯跟你走", 2.0);
        return true;
    };
    if g.band.has(s) {
        inv.show_hint(format!("已經有{}了,一種一隻", KINDS[k].n), 2.0);
        return true;
    }
    inv.swing = 0.18;
    if g.net.guest() {
        // 怪物是房主的:請房主貼,回來才算
        drop(herd);
        g.net.to_host(&serde_json::json!({"t": "pact", "m": id}));
        return true;
    }
    let mut puffs = Vec::new();
    let left = paste(&mut herd, i, &mut puffs);
    drop(herd);
    for p in &puffs {
        g.fx.puff(p);
    }
    stuck(g, inv, k, left);
    true
}

/// 貼好了(客人是房主說的):符用掉一張,收服了就記下來
pub(crate) fn stuck(g: &mut Game, inv: &mut Inv, k: usize, left: i32) {
    let Some(s) = slot(k) else { return };
    if !inv.creative {
        inv.bag.take(items::PACT, 1);
        inv.dirty = true;
    }
    if left > 0 {
        g.sfx.play(sound::Snd::MobHurt);
        inv.show_hint(format!("{}還不服氣,再貼 {left} 張", KINDS[k].n), 2.0);
        return;
    }
    let b = &mut *g.band;
    b.got |= 1 << s;
    b.lead = s;
    let n = b.n();
    g.sfx.play(sound::Snd::Tame);
    inv.toast_for(format!("{}願意跟你走了({n}/{})", KINDS[k].n, all()), 5.0);
    if n == 1 {
        inv.toast_for("天黑後牠會出來跟著你,寵物頁可以換一隻", 6.0);
    } else if n == all() {
        inv.toast_for("十二種妖怪都跟你走了!", 6.0);
    }
    g.saves.save_now = true;
}

/// 每一幀:該出來的一隻一隻出來,該回去的回去
pub(crate) fn tick(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>) {
    if g.band.got == 0 || !me.ready {
        return;
    }
    let Game { mobs, mob_q, arrow_q, ally_q, band, clock, fx, sfx, .. } = &mut g;
    let band = &mut **band;
    let want = band.out(clock.tod, clock.parade);
    let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
    let mut here = 0u32;
    for i in (0..herd.allies.len()).rev() {
        let a = &mut herd.allies[i];
        if a.sk != SK || a.ghost.is_some() {
            continue;
        }
        let s = slot(a.k - ALLY_KINDS.len()).unwrap_or(0);
        match want.iter().position(|&w| w == s).filter(|_| here >> s & 1 == 0) {
            Some(row) => {
                a.row = row;
                here |= 1 << s;
            }
            None => {
                fx.puff(&Puff::new([a.x, a.y + 0.9, a.z], FIRE, 12, 0.7, 1.8));
                herd.kill_ally(i);
            }
        }
    }
    band.next -= time.delta_secs();
    if band.next <= 0.0
        && let Some((row, &s)) = want.iter().enumerate().find(|(_, s)| here >> **s & 1 == 0)
    {
        band.next = EACH;
        let at = herd.join(ALLY_KINDS.len() + kind(s), row, me.body.pos);
        fx.puff(&Puff::new([at[0], at[1] + 0.9, at[2]], FIRE, 14, 0.7, 1.8));
        sfx.at(sound::Snd::Bell, at);
    }
    let big = want.len() > 1;
    if big && !band.said {
        inv.toast_for(format!("你的百鬼夜行出門了:{} 隻跟著你", want.len()), 5.0);
    }
    band.said = big;
}
