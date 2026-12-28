//! 彩蛋:主線之外、沒有人會告訴你的小事。每一件對到一個成就(prog::ACH),拿到就不會再來。
//! 都只在自己的畫面上,連線的時候每個人各自遇到。

use crate::ui::Inv;
use crate::*;

/// 第幾個彩蛋(`Prog::egg` 的第幾個位元)
pub const NAMED: u8 = 0;
pub const CAT: u8 = 1;
pub const BENCH: u8 = 2;
pub const TOP: u8 = 3;

/// 這一件遇過了(以前拿到成就的也算)
fn had(g: &Game, k: u8) -> bool {
    g.prog.egg >> k & 1 == 1 || prog::ACH.iter().position(|a| a.id == format!("egg{k}")).is_some_and(|i| g.prog.got.get(i).is_some_and(|d| *d > 0))
}

#[derive(Default)]
pub struct Night {
    /// 今晚走掉了(看第幾天的晚上)
    gone: Option<u32>,
    /// 提著燈籠站在旁邊多久了、說到第幾句
    t: f32,
    said: usize,
}

/// 打完第八章以後的晚上,水井旁邊站著一個無臉。直接走過去他就不見了;左手提著燈籠過去,他會等你
pub fn named(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>, mut show: ResMut<entrance::Show>, mut st: Local<Night>) {
    show.still = None;
    let done = had(&g, NAMED);
    // 半夜過後算前一天的晚上
    let night = g.clock.day - (g.clock.tod < 0.5) as u32;
    if (g.quests.ch as usize) <= faceless::WALK || (done && st.said < 3) || !faceless::night(g.clock.tod) || g.story.walk.on() || st.gone == Some(night) {
        return;
    }
    let Some(q) = g.story.squares.iter().find(|q| q.k == 0).copied() else { return };
    let Some(p) = [[11, 11], [8, 9], [14, 9]].iter().find_map(|c| faceless::foot(&g.world, &q, c[0], c[1])) else { return };
    let d = [me.body.pos[0] - p[0], me.body.pos[2] - p[2]];
    let far = d[0].hypot(d[1]);
    if far > 60.0 {
        return;
    }
    show.still = Some((Vec3::from_array(p), d[0].atan2(d[1])));
    if far > 7.0 {
        st.t = 0.0;
        return;
    }
    if inv.left(&g.worn) == 0 && inv.held() != block::LANTERN as items::Id {
        st.gone = Some(night);
        g.fx.play_puff(&mobs::Puff::new([p[0], p[1] + 1.0, p[2]], 0x1c1830, 24, 0.9, 2.0));
        inv.toast_for("他好像怕黑", 4.0);
        return;
    }
    if far < 3.5 {
        st.t += time.delta_secs();
    }
    const SAY: [&str; 4] = ["他看著你的燈籠,看了很久", "「……這個光,我記得。」", "他小聲唸了一個名字,是他自己的", "面具上慢慢浮出一張笑臉"];
    if st.t > 1.0 + 2.6 * st.said as f32 {
        if let Some(s) = SAY.get(st.said) {
            inv.toast_for(*s, 5.0);
            g.sfx.play(sound::Snd::Bell);
        } else {
            g.prog.egg |= 1 << NAMED;
            g.fx.play_puff(&mobs::Puff::new([p[0], p[1] + 1.2, p[2]], 0xfff0c8, 40, 1.4, 3.0));
            faceless::loot(&mut g, p, 1);
            st.gone = Some(night);
        }
        st.said += 1;
    }
}

/// 鳥居裡的村子有一隻貓:走近牠就跳到下一個地方,跟著牠到最後一個地方,牠才等你
pub fn cat(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>, mut show: ResMut<entrance::Show>, mut st: Local<(usize, f32)>) {
    show.cat = None;
    let Some(q) = show.sq.filter(|_| !had(&g, CAT)) else {
        *st = (0, 0.0);
        return;
    };
    const AT: [&[[i32; 2]]; 4] = [&[[16, 18], [14, 20]], &[[-18, 8], [-15, 12]], &[[20, -16], [16, -18]], &[[0, -24], [3, -26], [-4, -26]]];
    // 那幾格都被房子佔掉就跳過這一站
    let Some(p) = AT[st.0].iter().find_map(|c| faceless::foot(&g.world, &q, c[0], c[1])) else {
        st.0 = (st.0 + 1) % AT.len();
        return;
    };
    let d = [me.body.pos[0] - p[0], me.body.pos[2] - p[2]];
    show.cat = Some((Vec3::from_array(p), d[0].atan2(d[1])));
    if d[0].hypot(d[1]) > if st.0 + 1 < AT.len() { 5.0 } else { 2.5 } || (me.body.pos[1] - p[1]).abs() > 4.0 {
        st.1 = 0.0;
        return;
    }
    st.1 += time.delta_secs();
    if st.0 + 1 < AT.len() {
        if st.1 > 0.5 {
            g.sfx.at(sound::Snd::Meow, p);
            g.fx.play_puff(&mobs::Puff::new([p[0], p[1] + 0.4, p[2]], 0x1c1830, 16, 0.6, 1.6));
            *st = (st.0 + 1, 0.0);
        }
    } else if st.1 > 1.5 {
        g.sfx.at(sound::Snd::Meow, p);
        g.prog.egg |= 1 << CAT;
        g.fx.play_puff(&mobs::Puff::new([p[0], p[1] + 0.6, p[2]], 0xfff0c8, 30, 1.0, 2.6));
        inv.toast_for("牠用頭碰了碰你的腿。牠一直都記得自己是誰,只是在等大家", 6.0);
        faceless::loot(&mut g, p, 1);
    }
}

/// 雲上的城,主線打完以後:宮殿後面底下的小島有人坐在長椅上;最高的屋頂上站一會兒
pub fn home(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>, mut show: ResMut<entrance::Show>, mut st: Local<[f32; 2]>) {
    show.sit = None;
    if !show.heaven.is_some_and(|h| h.done) || show.scene.is_some() {
        *st = [0.0; 2];
        return;
    }
    let (p, dt) = (me.body.pos, time.delta_secs());
    let [x, y, z] = cloud::BENCH;
    let far = (p[0] - x as f32 - 0.5).hypot(p[2] - z as f32 + 1.0);
    if far < 60.0 {
        let near = far < 4.0 && (p[1] - y as f32).abs() < 3.0;
        st[0] = if near { st[0] + dt } else { 0.0 };
        show.sit = Some((st[0] / 1.5).min(1.0));
        // 貓也在,就在他腳邊
        show.cat = Some((Vec3::new(x as f32 - 0.6, y as f32, z as f32 - 0.2), 2.6));
        if st[0] > 4.0 && !had(&g, BENCH) {
            g.prog.egg |= 1 << BENCH;
            g.sfx.play(sound::Snd::Meow);
            inv.toast_for("他往旁邊挪了挪,給你留了一個位子。你們三個一起看了很久的雲", 7.0);
            faceless::loot(&mut g, p, 1);
        }
    }
    let up = p[1] > (cloud::F + 14) as f32 && (p[0] - cloud::X as f32).hypot(p[2] - cloud::Z as f32 + 20.0) < 6.0;
    st[1] = if up { st[1] + dt } else { 0.0 };
    if st[1] > 3.0 && !had(&g, TOP) {
        g.prog.egg |= 1 << TOP;
        g.sfx.play(sound::Snd::Chime);
        g.fx.play_puff(&mobs::Puff::new([p[0], p[1] + 1.0, p[2]], 0xf8f4ea, 60, 2.4, 4.0));
        inv.toast_for("你想起來了。小時候第一次學飛,就是從這個屋頂跳下去的", 7.0);
    }
}
