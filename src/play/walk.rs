//! 玩家移動:走、跳、飛、創造模式切換,和同一個小步裡的戰鬥(摔傷、岩漿、怪物、箭)(從 main.rs 搬出來,內容沒改)

use crate::bind::Act;
use crate::*;

/// 下雪、在屋外、走在地上(不是飛):走慢一點
pub(crate) fn snow_slows(w: &World, c: &Clock, b: &physics::Player) -> bool {
    c.weather == weather::SNOW && !b.flying && weather::open_above(w, b.pos[0].floor() as i32, b.pos[1].floor() as i32 + 1, b.pos[2].floor() as i32)
}

/// 走路、跳、飛,加上同一個小步裡的戰鬥:摔傷、岩漿、怪物、箭
pub(crate) fn movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut g: Game,
    mut inv: ResMut<Inv>,
    me: Single<(&mut Me, &mut Transform)>,
    precip: Res<weather::Precip>,
    pad: Option<Res<pad::Pad>>,
) {
    let (mut me, mut tf) = me.into_inner();
    let dt = time.delta_secs().min(0.1);
    // 看 Boss 出場的時候也不能動
    let dead = g.health.dead || g.health.safe;
    if me.ready {
        let mut mu = 0.0;
        let mut mv = 0.0;
        if !dead && inv.rename.is_none() {
            if Act::Fwd.down(&keys) {
                mv += 1.0;
            }
            if Act::Back.down(&keys) {
                mv -= 1.0;
            }
            if Act::Right.down(&keys) {
                mu += 1.0;
            }
            if Act::Left.down(&keys) {
                mu -= 1.0;
            }
        }
        // 手把的搖桿:推多少走多快
        if let Some(p) = pad.as_ref().filter(|p| p.mv != Vec2::ZERO && !dead) {
            (mu, mv) = (p.mv.x, p.mv.y);
        }
        let l: f32 = (mu * mu + mv * mv) as f32;
        if l > 1.0 {
            mu /= l.sqrt();
            mv /= l.sqrt();
        }
        // C:創造模式 ↔ 生存;創造模式連按兩下空白鍵:飛 / 落下
        if Act::Creative.hit(&keys) && !dead {
            inv.creative = !inv.creative;
            inv.dirty = true;
            if !inv.creative {
                if me.body.flying {
                    me.body.glide = true;
                }
                me.body.flying = false;
                inv.show_hint("生存模式", 1.2);
            } else {
                inv.toast(format!("創造模式:東西用不完,按 {} 飛行", Act::Fly.name()));
            }
        }
        // 翅膀(生存模式):戴著就能飛,跟創造模式一樣連按兩下空白鍵
        let wing = if inv.creative { None } else { wings::worn_tier(&g.worn) };
        // F:起飛 / 降落(連按兩下空白鍵也行)
        let mut fly_key = Act::Fly.hit(&keys);
        if Act::Jump.hit(&keys) {
            let now = inv.clock_now();
            if now - me.space_t < 0.3 {
                fly_key = true;
                me.space_t = -9.0;
            } else {
                me.space_t = now;
            }
        }
        if Act::Fly.hit(&keys) && !(inv.creative || wing.is_some()) && !dead {
            inv.show_hint("要戴翅膀才能飛", 1.5);
        } else if fly_key && (inv.creative || wing.is_some()) && !dead {
            {
                if !me.body.flying && !inv.creative && wings::no_fly(&g.story, me.body.pos) {
                    inv.show_hint("這裡不能飛", 1.5);
                } else {
                    me.body.flying = !me.body.flying;
                    me.body.g = if me.body.flying { 3.0 } else { 0.0 };
                    me.body.glide = !me.body.flying && !inv.creative;
                    let s = if me.body.flying {
                        format!("飛行中 · {} 上升 · {} 下降 · {} 降落", Act::Jump.name(), Act::Run.name(), Act::Fly.name())
                    } else {
                        "降落".into()
                    };
                    inv.show_hint(s, 2.0);
                }
            }
        }
        if me.body.flying && !inv.creative {
            match wing {
                // 拿下翅膀、飛進石台或地下城:滑翔下去
                Some(_) if wings::no_fly(&g.story, me.body.pos) => {
                    me.body.flying = false;
                    me.body.glide = true;
                    inv.show_hint("這裡不能飛,慢慢滑下去", 2.0);
                }
                None => {
                    me.body.flying = false;
                    me.body.glide = true;
                }
                Some(_) => {}
            }
        }
        me.body.ceil = match wing {
            Some(t) if me.body.flying => wings::ceil(&g.world, me.body.pos, t),
            _ => f32::MAX,
        };
        let shift = Act::Run.down(&keys);
        let run = (shift && !me.body.flying) || Act::Dash.down(&keys);
        let speed = match (me.body.flying, run) {
            // 翅膀:那一級的速度,按 Ctrl 快 1.4 倍
            (true, r) if wing.is_some() => wings::TIERS[wing.unwrap_or(0)].speed * if r { 1.4 } else { 1.0 },
            (true, true) => 14.0,
            (true, false) => 8.0,
            (false, true) => 7.0,
            (false, false) => 5.0,
        } * if me.body.flying { 1.0 } else { 1.0 + g.rpg.eff(rpg::Ef::Ms) + g.rpg.g(gear::Stat::Spd) / 100.0 }
            * if g.farm.buff(farm::Fx::Run) { 1.35 } else { 1.0 }
            * if snow_slows(&g.world, &g.clock, &me.body) { weather::SNOW_WALK } else { 1.0 }
            * if g.health.web > 0.0 && !me.body.flying { 0.45 } else { 1.0 };
        if g.health.web > 2.4 {
            inv.show_hint("被蛛絲黏住了,走不快", 1.5);
        }
        let lift = if !me.body.flying || dead {
            0.0
        } else if Act::Jump.down(&keys) {
            1.0
        } else if shift {
            -1.0
        } else {
            0.0
        };
        me.jump_cd -= dt;
        if Act::Jump.down(&keys) && !me.body.flying && !dead {
            let wet = physics::in_water(&g.world, &me.body);
            if wet || me.jump_cd <= 0.0 {
                let Me { body, .. } = &mut *me;
                if physics::jump(&g.world, body) && !wet {
                    if g.farm.buff(farm::Fx::Jump) && body.g == physics::JUMP_V {
                        body.g = 10.0; // 跳高
                    }
                    me.jump_cd = 0.35;
                }
            }
        }
        // 網頁版的面向:a = 0 朝 +z。Bevy 的 yaw = 0 朝 −z,所以差半圈
        let a = me.yaw + std::f32::consts::PI;
        let steps = (dt / 0.02).ceil().max(1.0) as i32;
        let h = dt / steps as f32;
        let (sun_el, dayf, sun) = sun_now(g.clock.tod);
        let mut out = mobs::Out::default();
        let max_hp = g.max_hp();
        let season = g.season();
        let mut pet_out = pets::Out::default();
        // 連線時一起玩的人(房主這邊的怪物也會追他們)
        let (others, other_ids) = g.net.targets(&g.player_q);
        let watchers = g.net.watchers(&g.player_q);
        // 大家站在哪、看哪邊:怪物和動物不在誰的 8 格內、也不在誰眼前冒出來
        let mut eyes = vec![mobs::Eye { p: me.body.pos, a, b: me.pitch }];
        eyes.extend(g.player_q.iter().map(|(_, o)| mobs::Eye { p: o.p, a: o.a, b: o.b }));
        let guest = g.net.guest();
        // 連線時一起玩的人:他們身邊也有動物,他們的寵物跟著他們
        let pet_others: Vec<(String, pets::Lead)> = if g.net.host() {
            g.player_q.iter().map(|(_, o)| (o.name.clone(), pets::Lead { x: o.p[0], y: o.p[1], z: o.p[2], a: o.a, fly: o.fly, held: o.held, dead: o.dead })).collect()
        } else {
            Vec::new()
        };
        // 天氣:起霧怪物要 8 格內才發現你、下雨的晚上怪物多一半;閃電只在第一小步算一次
        let here = g.clock.weather;
        let sight = if here == weather::FOG { weather::FOG_SIGHT } else { mobs::SIGHT };
        let parade = g.clock.parade == parade::Parade::Now;
        let more = if parade { parade::MOBS } else if weather::wet(here) { weather::RAIN_MOBS } else { 1.0 };
        let strikes: Vec<[f32; 3]> = precip.strikes.iter().map(|s| s.to_array()).collect();
        let Game { world, mobs, health, chunks, terrain, rpg, pets, story, net, mob_q, arrow_q, ally_q, player_q, .. } = &mut g;
        mobs.eyes = eyes;
        let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
        let mut pen = pets.pen();
        let (terrain_gen, peace) = (&terrain.0, &story.peace);
        let level = &mobs::LEVELS[story.level];
        // 小龍身邊 16 格(上下 16 格)不會生怪物
        let dragons: Vec<[f32; 3]> = pen.list.iter().filter(|p| !p.wild && p.s == pets::DRAGON).map(|p| [p.x, p.y, p.z]).collect();
        let peace = *peace;
        // 黃泉的大廳裡也不會(那裡是 Boss 的地方)
        let hall = story.arenas.iter().find(|a| a.r == crate::arena::YOMI).map(|a| a.base());
        let no_spawn = |x: f32, y: f32, z: f32| peace || terrain::beyond(x as i32, z as i32) || hall.is_some_and(|c| (x - c[0]).hypot(z - c[2]) < terrain::YOMI_R && (y - c[1]).abs() < 14.0) || dragons.iter().any(|d| (d[1] - y).abs() < 16.0 && (d[0] - x).powi(2) + (d[2] - z).powi(2) < 256.0);
        let sky = pets::Sky { dayf, sun_el, season };
        health.set_max(max_hp);
        health.dr = rpg.eff(rpg::Ef::Dr);
        health.def = rpg.g(gear::Stat::Def);
        health.ud = rpg.eff(rpg::Ef::Ud) > 0.0;
        let torch_at = |x: i32, y: i32, z: i32| chunks.torch_at(x, y, z);
        let region = |x: i32, z: i32| terrain_gen.region_at_world(x, z);
        for step in 0..steps {
            let Me { body, .. } = &mut *me;
            let creative = inv.creative;
            if health.dead {
                rpg.dash = None;
            }
            let fell = if rpg.run_dash(world, body, &mut herd, h, &mut out) { 0 } else { physics::step(world, body, h, a, -mu, mv, speed, lift) };
            health.hurt(fell, None, body, creative);
            health.lava(world, body, h, creative);
            let strikes = if step == 0 { &strikes[..] } else { &[] };
            let env = mobs::Env { world, dayf, sun_el, sun, torch: &torch_at, region: &region, creative, no_spawn: &no_spawn, others: &others, watchers: &watchers, sight, more, parade, level, strikes };
            herd.tick(&env, body, health, h, &mut out);
            rpg.tick(h, creative, health.dead);
            let lead = pets::Lead { x: body.pos[0], y: body.pos[1], z: body.pos[2], a, fly: creative, held: inv.held(), dead: health.dead };
            if !guest {
                pen.tick(world, &lead, &pet_others, &mut herd, &sky, h, &mut pet_out, &mut out);
            }
        }
        drop(pen);
        drop(herd);
        for (k, d, fx, fz) in std::mem::take(&mut out.hit_others) {
            if let Some(&id) = other_ids.get(k) {
                net.hurt_other(player_q, id, d, fx, fz, "");
            }
        }
        if let Some(c) = health.guard.take() {
            out.puffs.push(mobs::Puff::glyph([me.body.pos[0], me.body.pos[1] + 1.0, me.body.pos[2]], c, 6, 0.8, 1.2));
        }
        if std::mem::take(&mut health.saved) {
            inv.toast("不倒!留下 1 點血");
        }
        let feet = me.body.pos;
        give_loot(&mut g, &mut inv, feet, out);
        prog_tick(&mut g, &mut inv, feet, dt);
        tut_tick(&mut g, &mut inv, feet, me.yaw, dt);
        for t in pet_out.toasts {
            inv.toast(t);
        }
        give_all(&mut g, &mut inv, feet, &pet_out.gives);
        g.net.owed(&pet_out.owed, &pet_out.owed_toasts, &[]);
        if std::mem::take(&mut g.clock.morning) && !guest {
            let Game { world, pets, farm, .. } = &mut g;
            let m = pets.pen().morning(world, farm);
            give_all(&mut g, &mut inv, feet, &m.gives);
            g.wallet.coins += std::mem::take(&mut g.pets.coins);
            g.net.owed(&m.owed, &[], &m.owed_coins);
            for t in m.toasts {
                inv.toast(t);
            }
        }
    }
    let p = me.body.pos;
    let sh = g.health.shake_t;
    let (jx, jy) = if sh > 0.0 { (g.rnd() - 0.5, g.rnd() - 0.5) } else { (0.0, 0.0) };
    tf.translation = Vec3::new(p[0], p[1] + physics::EYE, p[2]);
    tf.rotation = Quat::from_euler(EulerRot::YXZ, me.yaw + jx * sh * 0.03, me.pitch + jy * sh * 0.03, 0.0);
}
