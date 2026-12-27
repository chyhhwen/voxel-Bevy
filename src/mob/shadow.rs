//! 無名神社的影子:鏡子裡走出來的另一個你,主線第七章。規則跟 Boss 一樣(`mobs.rs`,區域編號 `arena::SKY`),
//! 只有招式照叫出來的人的職業換。樣子是每個人自己畫面上的自己(身上的裝備、翅膀、手上的東西),只是全黑、眼睛發光,
//! 所以連線不用另外傳。贏了第一次,神社就有名字,變成可以傳送的祠。

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::arena::{self, SKY};
use crate::items::{Id, Slot};
use crate::mobs::{self, Mob};
use crate::people::Pose;
use crate::ui::Inv;
use crate::{Game, Me, gear, gesture, mobview, people, rpg, shrine, sound, wings};

/// 在 `mobs::KINDS` 的第幾個
pub const KIND: usize = 18;
/// 手上的東西在 `gesture::Props` 的編號
const HAND: u32 = u32::MAX - 1;
/// 黑影的顏色(乘在原本的顏色上)
const INK: Vec3 = Vec3::new(0.14, 0.13, 0.24);

/// 兩招:平常一直用的,和剩一半血以後輪流用的。照職業:
/// 武士 轉一圈砍(5)、跳起來砸(1) · 弓手 射一排箭(3) · 陰陽師 丟藍火(3) · 式神使 叫兩隻幽靈(2);後面三個剩一半血也會轉一圈砍
pub fn moves(job: u8) -> (u8, u8) {
    match job {
        1 | 2 => (3, 5),
        3 => (2, 5),
        _ => (5, 1),
    }
}

/// 叫得出來嗎:有沒有走到鏡子前面、主線到了沒。None = 可以
fn why_not(g: &Game, creative: bool) -> Option<&'static str> {
    if g.story.peace {
        return Some("和平模式裡,鏡子裡只有你自己");
    }
    let ok = creative || g.quests.ch as usize > SKY || g.quests.list.iter().any(|q| q.id == format!("m{SKY}"));
    (!ok).then_some("鏡子裡只有霧。黃泉也安靜了以後,聽聽村長怎麼說")
}

/// 對鏡子右鍵
pub fn touch(g: &mut Game, inv: &mut Inv, me: &Me) {
    if let Some(why) = why_not(g, inv.creative) {
        inv.show_hint(why, 2.4);
        return;
    }
    inv.swing = 0.18;
    if g.net.guest() {
        g.net.ask_boss(SKY, me.body.pos, me.yaw, me.pitch);
        return;
    }
    match call(g, me.body.pos, me.yaw + std::f32::consts::PI, g.rpg.job.unwrap_or(0) as u8) {
        Ok(s) => inv.toast(s),
        Err(why) => inv.show_hint(why, 2.0),
    }
}

/// 房主(或一個人玩):讓影子從鏡子走出來,站在 p 的人面前。job:學誰的職業
pub fn call(g: &mut Game, p: [f32; 3], a: f32, job: u8) -> Result<String, String> {
    let Some(c) = g.story.arenas.iter().find(|o| o.r == SKY).map(|o| o.base()) else { return Err("這裡沒有鏡子".into()) };
    if !arena::on_arena(c, p) {
        return Err("走到鏡子前面再試".into());
    }
    let peace = g.story.peace;
    let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = g;
    let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
    herd.spawn_boss(world, SKY, 0, SKY, peace, c, a, Some(c))?;
    if let Some(m) = herd.list.iter_mut().find(|m| m.k == KIND) {
        m.job = job;
    }
    g.sfx.play(sound::Snd::Bell);
    Ok("鏡子裡的你走出來了".into())
}

/// 打贏了(房主或一個人玩):第一次的話掉兩件裝備、神社有名字。之後再打只有經驗
pub fn won(g: &mut Game, inv: &mut Inv, p: [f32; 3]) {
    if inv.creative {
        inv.toast("影子回到鏡子裡了");
        return;
    }
    g.story.fell.push((SKY, p, false));
    if g.story.boss_beaten >> SKY & 1 == 1 {
        inv.toast("影子回到鏡子裡了。再摸一次鏡子,牠還會出來");
        return;
    }
    g.story.boss_beaten |= 1 << SKY;
    for _ in 0..2 {
        let id = gear::id(2 + (g.rnd() * (SKY as f32)) as usize % SKY, (g.rnd() * 5.0) as usize % 5);
        let gg = gear::roll(gear::Src::Strong(3), &mut || g.rnd());
        let v = [(g.rnd() - 0.5) * 4.0, 4.5, (g.rnd() - 0.5) * 4.0];
        g.drops.spawn(Slot { id, n: 1, g: gg }, [p[0], p[1] + 1.0, p[2]], v, 0.8);
    }
    // 祠:先寫好名字,`shrine::note` 看到已經在清單裡就不會再取
    let at = g.terrain.0.nameless().stone();
    let who = g.net.name.trim();
    let n = if who.is_empty() { "無名神社".to_string() } else { format!("{who}神社") };
    g.story.shrines.retain(|s| s.p != at);
    g.story.shrines.insert(0, shrine::Shrine { p: at, n: n.clone() });
    g.world.set(at[0], at[1], at[2], crate::block::SHRINE);
    g.story.ver += 1;
    crate::save::text_later(&g.saves.dir, "shrines.txt", shrine::to_text(&g.story.shrines));
    inv.toast_for(format!("這座神社有名字了:{n}"), 6.0);
    inv.toast_for("對旁邊的祠右鍵可以傳送、改名字", 6.0);
    g.sfx.play(sound::Snd::Chime);
}

/// 影子身上的:做好的是哪個樣子、動作
#[derive(Component)]
pub struct Echo {
    baked: (u16, usize),
    mat: Handle<mobview::CharMaterial>,
    pose: Pose,
    gest: gesture::Gest,
    t: f32,
}
/// 影子的一塊(people::Pose 的第幾組)
#[derive(Component)]
pub struct EchoLimb(u8);

/// 現在的動作,用玩家的那一套演
fn act(m: &Mob, job: Option<usize>, held: Id) -> u8 {
    let bow = crate::items::info(held).bow;
    match (m.ca > 0.0, m.cs) {
        (true, 5) => gesture::CAST0 + rpg::WHIRL as u8,
        (true, 3) => gesture::CAST0 + if job == Some(2) { rpg::FIRE } else { rpg::TRI } as u8,
        (true, 2) => gesture::CAST0 + rpg::DOG as u8,
        (true, _) => gesture::SWING,
        _ if m.at > 0.0 => if bow { gesture::SHOOT } else { gesture::SWING },
        _ => 0,
    }
}

/// 每幀:照自己現在的樣子做一個黑色的身體掛在那隻怪物底下,跟著走路、出招
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn draw(
    mut commands: Commands,
    time: Res<Time>,
    (chunks, worn, inv, net, rpg): (Res<crate::Chunks>, Res<gear::Worn>, Res<Inv>, Res<crate::mp::Net>, Res<rpg::Rpg>),
    (mut meshes, mut mats, mut glow): (ResMut<Assets<Mesh>>, ResMut<Assets<mobview::CharMaterial>>, ResMut<Assets<StandardMaterial>>),
    mut props: ResMut<gesture::Props>,
    mut fx: ResMut<crate::fx::Fx>,
    mut q: Query<(Entity, &Mob, Option<&mut Echo>, Option<&Children>)>,
    mut limbs: Query<(&EchoLimb, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.1);
    let look = (wings::look(&worn), net.col);
    for (e, m, echo, kids) in &mut q {
        if m.k != KIND {
            continue;
        }
        let Some(mut echo) = echo.filter(|x| x.baked == look) else {
            commands.entity(e).despawn_children();
            let mat = mats.add(mobview::CharMaterial::new(false));
            let boxes = wings::player_boxes(look.0, 0);
            let eyes = glow.add(StandardMaterial { base_color: Color::srgb(0.62, 0.86, 1.0), unlit: true, ..default() });
            commands.entity(e).with_children(|c| {
                for k in 0..8u8 {
                    if let Some(b) = people::bake(&boxes, people::PLAYER, look.1, k as f32) {
                        c.spawn((Mesh3d(meshes.add(b)), MeshMaterial3d(mat.clone()), Transform::default(), EchoLimb(k)));
                    }
                }
                for x in [-0.1, 0.1] {
                    let b = Cuboid::new(0.075, 0.05, 0.03).mesh().build().translated_by(Vec3::new(x, 1.6, 0.24));
                    c.spawn((Mesh3d(meshes.add(b)), MeshMaterial3d(eyes.clone()), Transform::default(), EchoLimb(5), NotShadowCaster));
                }
                c.spawn(gesture::Prop::new(HAND, mat.clone()));
            });
            commands.entity(e).insert(Echo { baked: look, mat, pose: Pose::default(), gest: default(), t: 0.0 });
            continue;
        };
        let echo = &mut *echo;
        echo.t = (echo.t + dt) % 3600.0;
        let mut p = Pose::default();
        let s = if m.moving { (m.ws * 1.6).sin() } else { 0.0 };
        p.legs = [s * 0.75, -s * 0.75];
        p.arms = [[-s * 0.55 - 1.5 * m.wu, 0.08], [s * 0.55 - if m.cs > 0 { 1.2 * m.wu } else { 0.0 }, 0.08]];
        p.wing = if m.sl > 0 { wings::flapping(echo.t, 0) } else { wings::folded(echo.t) };
        echo.pose.toward(&p, (dt * 12.0).min(1.0));
        let held = inv.held();
        echo.gest.step(act(m, rpg.job, held), dt);
        let sh = echo.gest.show(&echo.pose, held);
        if let Some(x) = sh.prop {
            props.now.insert(HAND, x);
        }
        for k in kids.into_iter().flatten() {
            if let Ok((l, mut tf)) = limbs.get_mut(*k) {
                let t = sh.pose.tf(l.0);
                *tf = Transform { translation: sh.turn * t.translation - Vec3::Y * sh.drop, rotation: sh.turn * t.rotation, scale: t.scale };
            }
        }
        let light = mobview::torch_add(&chunks, m.x.floor() as i32, m.y as i32 + 1, m.z.floor() as i32);
        let ink = if m.ht > 0.0 { Vec3::new(0.9, 0.25, 0.3) } else { INK };
        mobview::set_char(&mut mats, &echo.mat, mobview::CharUniform { tint: ink.extend(light) });
        // 身上一直冒黑煙
        if (echo.t * 7.0) as i32 != ((echo.t - dt) * 7.0) as i32 {
            fx.puff(&mobs::Puff::new([m.x, m.y + 0.9, m.z], if m.rg { 0x4a2a6a } else { 0x241f3a }, 1, 0.5, 0.7));
        }
    }
}
