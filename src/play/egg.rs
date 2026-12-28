//! 彩蛋:主線之外、沒有人會告訴你的小事。每一件對到一個成就(prog::ACH),拿到就不會再來。
//! 都只在自己的畫面上,連線的時候每個人各自遇到。

use crate::ui::Inv;
use crate::*;

/// 第幾個彩蛋(`Prog::egg` 的第幾個位元)
pub const NAMED: u8 = 0;

#[derive(Default)]
pub struct Night {
    /// 今晚走掉了(看第幾天的晚上)
    gone: Option<u32>,
    /// 提著燈籠站在旁邊多久了、說到第幾句
    t: f32,
    said: usize,
}

/// 打完第八章以後的晚上,水井旁邊站著一個沒有臉的人。直接走過去他就不見了;左手提著燈籠過去,他會等你
pub fn named(time: Res<Time>, mut g: Game, mut inv: ResMut<Inv>, me: Single<&Me>, mut show: ResMut<entrance::Show>, mut st: Local<Night>) {
    show.still = None;
    let done = prog::ACH.iter().position(|a| a.id == "egg0").is_some_and(|k| g.prog.got[k] > 0);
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
            let kind = 2 + (g.rnd() * 6.0) as usize % 6;
            let id = gear::id(kind, (g.rnd() * 5.0) as usize % 5);
            let gg = gear::roll(gear::Src::Strong(3), &mut || g.rnd());
            g.drops.spawn(Slot { id, n: 1, g: gg }, [p[0], p[1] + 1.0, p[2]], [0.0, 3.0, 0.0], 0.8);
            st.gone = Some(night);
        }
        st.said += 1;
    }
}
