//! 玩家動手:挖、放、用手上的東西、打怪、跟村民說話、餵動物、睡覺、撿東西、種田(從 main.rs 搬出來,內容沒改)

use crate::bind::Act;
use crate::*;

/// 左鍵、右鍵、E:面板開著(或滑鼠沒抓住、倒下、還沒載入好)時就按著的不算,要放開再按一次。
/// 不然按「傳過去」的那一下,面板一關就變成在挖後面的方塊
#[derive(Default)]
pub(crate) struct Hands {
    /// 上一格是在動手,不是在面板裡
    on: bool,
    /// 還沒放開的舊按鍵
    old: [bool; 3],
}
impl Hands {
    /// (按著的, 這一格才按下的),照左鍵、右鍵、E 排
    fn read(&mut self, mouse: &ButtonInput<MouseButton>, keys: &ButtonInput<KeyCode>) -> ([bool; 3], [bool; 3]) {
        let down = [mouse.pressed(MouseButton::Left), mouse.pressed(MouseButton::Right), Act::Use.down(keys)];
        let new = [mouse.just_pressed(MouseButton::Left), mouse.just_pressed(MouseButton::Right), Act::Use.hit(keys)];
        for i in 0..3 {
            self.old[i] = if self.on { self.old[i] && down[i] && !new[i] } else { down[i] };
        }
        self.on = true;
        (std::array::from_fn(|i| down[i] && !self.old[i]), std::array::from_fn(|i| new[i] && !self.old[i]))
    }
}

/// 按住左鍵(或 F)挖、右鍵(或 E)用手上的東西;看著的方塊畫外框
#[allow(clippy::too_many_arguments)]
pub(crate) fn interact(
    time: Res<Time>,
    mut g: Game,
    mut inv: ResMut<Inv>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    me: Single<(&Me, &Transform)>,
    mut gizmos: Gizmos,
    mut hands: Local<Hands>,
    mut fishing: ResMut<fish::Fishing>,
) {
    let (me, tf) = me.into_inner();
    let dt = time.delta_secs().min(0.1);
    g.mining.cd = (g.mining.cd - dt).max(0.0);
    if inv.open || !grabbed(&cursor) || !me.ready || g.health.dead {
        g.mining.at = None;
        hands.on = false;
        return;
    }
    let ([dig, _, use_held], [hit_now, use_now, e_now]) = hands.read(&mouse, &keys);
    let once = use_now || e_now;
    let eye = tf.translation.to_array();
    let look = tf.forward().to_array();
    let held = inv.held();
    if let Some(hit) = physics::target(&g.world, eye, look, false) {
        let b = g.world.get(hit.block[0], hit.block[1], hit.block[2]);
        // 框住看著的方塊:半磚框一半,拉門框整片門(上下兩格)
        let (c, lo, hi) = match (edit::door_foot(&g.world, hit.block), block::shape(b)) {
            (Some(c), _) => {
                let (lo, hi) = physics::door_at(&g.world, hit.block);
                (c, lo, [hi[0], hi[1] + 1.0, hi[2]])
            }
            (_, 2) => (hit.block, [0.0; 3], [1.0, 0.5, 1.0]),
            (_, 3) => (hit.block, [0.0, 0.5, 0.0], [1.0; 3]),
            _ => (hit.block, [0.0; 3], [1.0; 3]),
        };
        let (lo, hi) = (Vec3::from_array(lo), Vec3::from_array(hi));
        let at = Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) + (lo + hi) / 2.0;
        gizmos.cube(Transform::from_translation(at).with_scale(hi - lo + 0.004), Color::srgba(0.0, 0.0, 0.0, 0.7));
    }
    // 拿著藍圖:畫出整棟的範圍,蓋得下是綠的
    if let Some(k) = items::bp_index(held) {
        let o = physics::target(&g.world, eye, look, false);
        if let (Some(p), why) = build::blueprint_plan(&g.world, o.as_ref(), k, edit::facing_dir(look), me.body.pos) {
            let lo = Vec3::new(p.x0 as f32, p.ay as f32, p.z0 as f32);
            let hi = Vec3::new((p.x1 + 1) as f32, (p.y1 + 1) as f32, (p.z1 + 1) as f32);
            let c = if why.is_empty() { Color::srgb(0.47, 0.94, 0.59) } else { Color::srgb(1.0, 0.38, 0.31) };
            gizmos.cube(Transform::from_translation((lo + hi) / 2.0).with_scale(hi - lo), c);
        }
    }

    // ---- 打怪:準心附近有怪物就打牠(按一下打一下),沒有才挖 ----
    let p = me.body.pos;
    let mob_d = {
        let h = g.herd();
        h.under_aim(p, look).map(|i| (h.list[i].x - p[0]).hypot(h.list[i].z - p[2]))
    };
    // 玩家互打開著:準心對著一起玩的人,比怪物近就打他
    let foe = crate::mp::pvp_aim(&g, p, look).filter(|f| mob_d.is_none_or(|m| f.1 < m));
    let aimed = mob_d.is_some() || foe.is_some();
    if aimed && hit_now {
        let it = items::info(held);
        let sword = matches!(it.tool, Some((items::Tool::Sword, _)));
        let r = g.rnd();
        let dmg = g.rpg.melee(it.dmg.max(1), sword, r);
        g.sfx.play(sound::Snd::Swing);
        inv.swing = 0.18;
        if let Some((to, _)) = foe {
            g.net.pvp_hit(to, dmg);
        } else {
            let mut out = mobs::Out::default();
            g.herd().melee(p, look, dmg, &mut out);
            give_loot(&mut g, &mut inv, p, out);
        }
    }
    // ---- 挖 ----
    if aimed {
        g.mining.at = None;
    } else if dig {
        mine(&mut g, &mut inv, me, eye, look, dt);
    } else {
        g.mining.at = None;
    }

    // ---- 用:箱子、水桶、放方塊 ----
    let tap = use_now || (use_held && g.mining.cd <= 0.0);
    if !tap {
        return;
    }
    g.mining.cd = 0.15;
    // 線拋出去了:右鍵一定是收竿,就算準心剛好對著箱子、村民或動物
    if fish::rod_of(held).is_some() && fishing.line.is_some() {
        fishing.pull = once;
        return;
    }
    // 契約符:面前有妖怪就貼上去,旁邊的箱子、村民先不管
    if held == items::PACT && once && band::pact(&mut g, &mut inv, me.body.pos, look) {
        return;
    }
    let o = physics::target(&g.world, eye, look, held == items::BUCKET);
    let b = o.as_ref().map_or(block::AIR, |o| g.world.get(o.block[0], o.block[1], o.block[2]));
    // 動物:餵、馴服、摸摸(比準心的方塊近才算)
    let block_d = o.as_ref().map_or(f32::INFINITY, |o| dist3(eye, o.block));
    let npc = people::pick(&people::spots(&g.story, &g.npc_q), eye, look, block_d);
    let dweller = folk::pick(&g.folks, g.terrain.0.seed, &g.story.homes, eye, look, block_d).filter(|_| npc.is_none());
    // 攤位(檯子或老闆):老闆在就開市集頁
    let stall = dweller.filter(|&i| g.story.homes[i / 2].k == crate::build::STALL).or_else(|| folk::stall_at(&g.story.homes, o.as_ref().filter(|_| npc.or(dweller).is_none())?.block));
    if let Some(i) = stall {
        if once {
            if folk::minding(&g.folks, &g.story.homes, i) {
                inv.chest = None;
                ui::set_open(&mut inv, &mut cursor, true);
                inv.page = jobs::Page::Shop;
            } else {
                inv.toast("老闆不在,白天沒下雨時再來");
            }
        }
        return;
    }
    if let Some(i) = npc.or(dweller.map(|i| folk::DWELL0 + i)) {
        if once {
            inv.chest = None;
            ui::set_open(&mut inv, &mut cursor, true);
            inv.page = jobs::Page::Talk(i);
            g.folks.talks += 1;
        }
        return;
    }
    // 鎮村之寶:每個村子一天一次,給你一點加成
    if let Some(q) = square::gem_at(&g.story.squares, eye, look, block_d) {
        if once {
            pray(&mut g, &mut inv, &q);
        }
        return;
    }
    if let Some(i) = g.pets.view().pick(eye, look, block_d) {
        // 在朋友的世界:動物是房主的,點了請房主算(結果房主回給我們)
        if g.net.guest() {
            if once {
                let id = g.pets.view().0[i].id;
                g.net.to_host(&serde_json::json!({"t": "pet", "a": "use", "id": id, "h": held, "cr": inv.creative}));
                inv.swing = 0.18;
            }
            return;
        }
        let day = g.clock.day;
        let u = g.pets.pen().use_on(i, held, day, inv.creative);
        if u.used {
            if once {
                if u.take {
                    inv.take_held();
                }
                if u.tame {
                    inv.notes.push(prog::Ev::Tame);
                }
                if u.fed {
                    inv.notes.push(prog::Ev::Feed);
                }
                if let Some((h, t)) = u.hint {
                    inv.show_hint(h, t);
                }
                if let Some(t) = u.toast {
                    inv.toast(t);
                }
                for f in &u.puffs {
                    g.fx.puff(f);
                }
                inv.swing = 0.18;
            }
            return;
        }
    }
    if o.is_some() && block::is_bed(b) {
        if once {
            if g.net.guest() {
                g.net.to_host(&serde_json::json!({"t": "sleep", "p": o.as_ref().map(|o| o.block)}));
            } else {
                let Game { world, story, clock, .. } = &mut g;
                if let Some(o) = o.as_ref().filter(|_| !(0.25..=0.75).contains(&clock.tod)) {
                    lodge::mine(world, story, o.block);
                }
                sleep(&mut g, &mut inv);
            }
        }
        return;
    }
    // 拉門:打開、關上(有人站在門口就關不起來)
    if let Some(o) = &o
        && let Some(c) = edit::door_foot(&g.world, o.block)
    {
        if once {
            let open = !block::door_open(b);
            if !open && someone_in(&g, me, c) {
                inv.show_hint("門口有人,關不起來", 1.5);
            } else {
                edit::set_door(&mut g.world, c, open);
                g.sfx.at(sound::Snd::Door, mid([c[0], c[1] + 1, c[2]]));
                inv.swing = 0.18;
            }
        }
        return;
    }
    // 無名神社的鏡子:影子走出來
    if let Some(o) = &o
        && b == block::ICE
        && g.story.arenas.iter().any(|a| a.r == arena::SKY && a.a[0] == o.block[0] && a.a[2] == o.block[2])
    {
        if once {
            shadow::touch(&mut g, &mut inv, me);
        }
        return;
    }
    // 祠:打開清單,挑一座傳過去
    if let Some(o) = &o
        && b == block::SHRINE
    {
        if once {
            inv.chest = None;
            ui::set_open(&mut inv, &mut cursor, true);
            inv.page = jobs::Page::Shrine(o.block);
        }
        return;
    }
    if let Some(o) = &o
        && block::is_chest(b)
    {
        inv.chest = Some(o.block);
        inv.swing = 0.18;
        ui::set_open(&mut inv, &mut cursor, true);
        // 沒有人開過的寶箱:一件一件打開
        if treasure::unseal(&mut g, o.block) {
            inv.reveal = Some(treasure::Reveal::new());
        }
        return;
    }
    // 熟的作物:右鍵收成,就地重種
    if let Some(o) = &o
        && b >= block::CROP0
        && block::stage_of(b) == 3
    {
        let h = with_rnd(&mut g, |g, rnd| farm::harvest(&mut g.world, &mut g.farm, o.block, true, rnd));
        let (loot, msg) = farm::harvest_loot(&h);
        // 創造模式收成:生存背包不動
        if !inv.creative {
            give_all(&mut g, &mut inv, me.body.pos, &loot);
            inv.show_hint(msg, 1.4);
            inv.notes.push(prog::Ev::Harv);
        }
        inv.swing = 0.18;
        return;
    }
    // 裝備:右鍵穿上(原本穿的換到手上這格)
    if gear::part_of(held).is_some() && !inv.creative {
        if once {
            let sel = inv.sel;
            let Game { worn, rpg, .. } = &mut g;
            if let Some(why) = tools::wrong_job(held, rpg.job) {
                inv.toast(why);
            } else if let Some(k) = worn.equip(&mut inv.bag, sel, None, rpg.job) {
                worn.apply(rpg);
                let q = worn.s[k];
                inv.toast(format!("穿上了 {}", gear::slot_name(q.id, q.g)));
                inv.dirty = true;
                inv.swing = 0.18;
            }
        }
        return;
    }
    // 藍圖:對著地面蓋一整棟
    if let Some(k) = items::bp_index(held) {
        if once {
            let (plan, why) = build::blueprint_plan(&g.world, o.as_ref(), k, edit::facing_dir(look), me.body.pos);
            match plan {
                Some(plan) if why.is_empty() => {
                    build::apply_plan(&mut g.world, &plan);
                    if !inv.creative {
                        inv.take_held();
                    }
                    let b = &build::builds()[k];
                    let c = [(plan.x0 + plan.x1 + 1) as f32 / 2.0, plan.ay as f32 + 1.0, (plan.z0 + plan.z1 + 1) as f32 / 2.0];
                    g.fx.puff(&mobs::Puff::new(c, 0xebe1cd, 40, b.w.max(b.d) as f32 * 0.6, 3.0));
                    g.story.built[k] = g.story.built[k].saturating_add(1);
                    inv.notes.push(prog::Ev::Build);
                    let live = if build::rooms(k).is_some() { "。放一張被褥,就有人搬來住" } else { "" };
                    inv.toast(format!("蓋好了:{}{live}", items::BP_LIST[k].0));
                    inv.swing = 0.18;
                }
                _ => inv.show_hint(why, 1.8),
            }
        }
        return;
    }
    if held == items::PACT {
        if once {
            inv.show_hint("走到妖怪面前再貼", 1.5);
        }
        return;
    }
    // 藏寶圖:說寶藏往哪走
    if held == items::TREASURE_MAP {
        if once {
            treasure::read(&mut g, &mut inv, me.body.pos);
        }
        return;
    }
    // 召喚石:在那一區的祭壇旁邊叫出 Boss
    if (items::BOSS0..items::BOSS0 + items::BOSS_N.len() as Id).contains(&held) {
        if once {
            let r = (held - items::BOSS0) as usize;
            let p = me.body.pos;
            if g.story.peace {
                inv.show_hint("和平模式不能叫 Boss", 2.0);
                return;
            }
            if g.net.guest() {
                // 怪物是房主的:請房主叫(成功了房主會說,召喚石才拿掉)
                g.net.ask_boss(r, p, me.yaw, me.pitch);
                inv.swing = 0.18;
                return;
            }
            let (p, home) = match arena::summon_for(inv.creative, &g.story.arenas, &g.story.plan, r, items::BOSS_N[r], p) {
                Ok(Some(o)) => (o.base(), Some(o)),
                Ok(None) => (p, None),
                Err(why) => {
                    inv.show_hint(why, 3.0);
                    return;
                }
            };
            // 創造模式:哪一區都叫得出來
            let here = if inv.creative || r == arena::YOMI { r } else { g.terrain.0.region_at_world(p[0].floor() as i32, p[2].floor() as i32) as usize };
            let (peace, round) = (g.story.peace, g.story.rounds.next(r));
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            match mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_boss(world, r, round, here, peace, p, me.yaw + std::f32::consts::PI, home) {
                Ok(s) => {
                    inv.take_held();
                    inv.toast(s);
                    inv.swing = 0.18;
                }
                Err(why) => inv.show_hint(why, 2.0),
            }
        }
        return;
    }
    // 怪物召喚符:在面前叫出一隻
    if let Some(k) = items::mob_index(held) {
        if once {
            let (p, peace) = (me.body.pos, g.story.peace);
            if g.net.guest() && !peace {
                g.net.ask_mob(k, p, me.yaw);
                inv.swing = 0.18;
                return;
            }
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            match mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_called(world, k, peace, p, me.yaw + std::f32::consts::PI) {
                Ok(s) => {
                    inv.take_held();
                    inv.toast(s);
                    inv.swing = 0.18;
                }
                Err(why) => inv.show_hint(why, 2.0),
            }
        }
        return;
    }
    // 料理:右鍵吃掉
    if let Some(j) = farm::dish_of(held) {
        if once {
            let msg = farm::eat(&mut g.farm, j);
            let max = g.max_hp();
            g.health.set_max(max);
            g.health.hp = (g.health.hp + farm::DISHES[j].heal as i32).min(max);
            inv.take_held();
            inv.toast(msg);
            g.sfx.play(sound::Snd::Eat);
            inv.swing = 0.18;
        }
        return;
    }
    // 釣竿:拋竿(fish::tick)
    if fish::rod_of(held).is_some() {
        fishing.pull = once;
        return;
    }
    let it = items::info(held);
    if it.bow {
        // 弓:一次射一支,背包裡要有箭(飛的時候不用)
        if once {
            if inv.creative || inv.bag.take(items::ARROW, 1) {
                inv.dirty = true;
                let r = g.rnd();
                let d = g.rpg.arrow_dmg(r);
                g.herd().shoot(me.body.pos, look, d);
                inv.swing = 0.18;
            } else {
                inv.show_hint("背包裡沒有箭(木頭可以做箭)", 1.5);
            }
        }
        return;
    }
    // 技能書、修練卷軸:右鍵讀
    if (rpg::book_skill(held).is_some() || rpg::scroll_xp(held) > 0)
        && once
    {
        match g.rpg.read(held) {
            Ok(msg) => {
                inv.take_held();
                inv.toast(msg);
                inv.swing = 0.18;
            }
            Err(msg) if !msg.is_empty() => inv.show_hint(msg, 1.8),
            Err(_) => {}
        }
        return;
    }
    let Some(o) = o else { return };
    if b == block::TOURO_OFF {
        if once {
            if o.block[0] < cloud::X - 300 { mirror::light(&mut g, &mut inv, o.block) } else { cloud::light(&mut g, &mut inv, o.block) }
        }
        return;
    }
    if held == items::BUCKET {
        if block::is_liquid(b) {
            let [x, y, z] = o.block;
            g.world.set(x, y, z, block::AIR);
            inv.swap_held(if b == block::WATER { items::WATER_BUCKET } else { items::LAVA_BUCKET });
            g.sfx.at(sound::Snd::Splash, mid(o.block));
            inv.swing = 0.18;
        }
        return;
    }
    if held == items::WATER_BUCKET || held == items::LAVA_BUCKET {
        let [x, y, z] = o.prev;
        let cur = g.world.get(x, y, z);
        if g.world.loaded(x, z) && (cur == block::AIR || cur == block::TALL) {
            g.world.set(x, y, z, if held == items::WATER_BUCKET { block::WATER } else { block::LAVA });
            inv.swap_held(items::BUCKET);
            g.sfx.at(sound::Snd::Splash, mid([x, y, z]));
            inv.swing = 0.18;
        }
        return;
    }
    if let Some((items::Tool::Hoe, tier)) = it.tool {
        if farm::till(&mut g.world, o.block, tier).is_empty() {
            inv.show_hint("草地或泥土才能翻土", 1.5);
        } else {
            inv.swing = 0.18;
        }
        return;
    }
    if let Some(c) = farm::seed_crop(held) {
        let season = g.season();
        match farm::plant(&mut g.world, o.block, c, season) {
            Some(warn) => {
                inv.take_held();
                inv.swing = 0.18;
                tut_mark(&mut g, &mut inv, 5);
                if !warn.is_empty() {
                    inv.show_hint(warn, 2.6);
                }
            }
            None => inv.show_hint("種在耕地上(先用鋤頭翻土)", 1.5),
        }
        return;
    }
    if held == items::CAN {
        if farm::water_at(&mut g.world, o.block).is_some() {
            inv.swing = 0.18;
        } else {
            inv.show_hint("對著耕地或作物澆水", 1.5);
        }
        return;
    }
    if held == items::FERT {
        if farm::fertilize(&mut g.world, o.block).is_some() {
            inv.take_held();
            inv.swing = 0.18;
        } else {
            inv.show_hint("對著還沒施肥的耕地", 1.5);
        }
        return;
    }
    if held == block::SHRINE as Id && g.story.shrines.len() >= shrine::MAX {
        inv.show_hint(format!("祠最多 {} 座,先拆掉一座再放", shrine::MAX), 2.0);
        return;
    }
    let nail = held == block::NAIL as Id;
    if nail && !block::solid(g.world.get(o.prev[0], o.prev[1] - 1, o.prev[2])) {
        inv.show_hint("結界釘要釘在地上", 1.5);
        return;
    }
    if items::placeable(held) && edit::place(&mut g.world, &me.body, &o, held as u8, look) {
        if nail {
            inv.show_hint(
                match g.world.wards.set_of(o.prev) {
                    Some(s) if s.ring => "結界圍好了:怪物和動物進不來也出不去(擋不住 Boss)".to_string(),
                    Some(s) if s.nails.len() > 1 => "連成一條線了".to_string(),
                    _ => format!("{} 格內再釘一根,就會連成線", ward::LINK),
                },
                2.0,
            );
        }
        g.sfx.at(sound::Snd::Place, mid(o.prev));
        inv.take_held();
        inv.swing = 0.18;
        tut_mark(&mut g, &mut inv, 3);
    }
}

/// 門口(門的下半在 c)有沒有人、怪物或動物
fn someone_in(g: &Game, me: &Me, c: [i32; 3]) -> bool {
    let at = |p: [f32; 3], r: f32, h: f32| edit::in_doorway(c, p, r, h);
    at(me.body.pos, physics::PW, physics::PH)
        || g.player_q.iter().any(|(_, o)| !o.dead && at(o.p, physics::PW, physics::PH))
        || g.mob_q.iter().any(|m| at([m.x, m.y, m.z], 0.3, 1.6))
        || g.ally_q.iter().any(|a| at([a.x, a.y, a.z], 0.3, 1.0))
        || g.pets.view().0.iter().any(|p| at([p.x, p.y, p.z], 0.3, 0.8))
        || people::spots(&g.story, &g.npc_q).iter().any(|s| at([s.x, s.y, s.z], 0.3, 1.8))
        || g.folks.list.iter().any(|d| at(d.p, 0.3, 1.8))
}

/// 方塊的中心
pub(crate) fn mid(c: [i32; 3]) -> [f32; 3] {
    [c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5]
}

/// 用遊戲的亂數跑一段要亂數的程式(農場的規則拿 &mut dyn FnMut() -> f32)
pub(crate) fn with_rnd<T>(g: &mut Game, f: impl FnOnce(&mut Game, &mut dyn FnMut() -> f32) -> T) -> T {
    let mut seed = g.clock.rng;
    let mut rnd = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let out = f(g, &mut rnd);
    g.clock.rng = seed;
    out
}

/// 東西放進背包,放不下的掉在腳邊
pub(crate) fn give_all(g: &mut Game, inv: &mut Inv, feet: [f32; 3], list: &[(Id, u16)]) {
    for &(id, n) in list {
        let left = inv.give(id, n, 0);
        if left > 0 {
            g.drops.at_feet(feet, Slot::new(id, left));
        }
    }
}

/// 床:晚上睡到天亮。作物照睡掉的時間長,怪物散掉,血補滿
pub(crate) fn sleep(g: &mut Game, inv: &mut Inv) {
    if g.clock.tod > 0.25 && g.clock.tod < 0.75 {
        inv.show_hint("只有晚上才能睡覺", 1.5);
        return;
    }
    let hours = if g.clock.tod >= 0.75 { 1.25 - g.clock.tod } else { 0.25 - g.clock.tod } * 24.0;
    if g.clock.tod >= 0.75 {
        new_day(&mut g.clock, &mut g.say);
    }
    g.clock.tod = 0.25;
    g.farm.hours += hours as f64;
    g.pets.pen().grow(hours);
    g.clock.morning = true;
    g.mobs.clear_mobs();
    g.health.hp = g.max_hp();
    g.clock.sleep_fade = 1.0;
    let day = g.clock.day;
    let season = SEASONS[g.season()];
    inv.toast(format!("早安!第 {day} 天 · {season}天"));
    g.saves.save_now = true;
}

/// 第一次打倒這一區的 Boss
pub(crate) fn wind_text(reg: usize) -> String {
    format!("{}的風回來了", arena::place(reg))
}

/// 打倒怪物拿到的:暗核進背包(滿了掉腳邊),區域素材掉在地上;經驗;火球炸開的方塊;特效
pub(crate) fn give_loot(g: &mut Game, inv: &mut Inv, feet: [f32; 3], out: mobs::Out) {
    for &k in &out.killed {
        g.rpg.kill(k);
        inv.notes.push(prog::Ev::Kill(k));
    }
    for &(p, r) in &out.booms {
        g.sfx.at(sound::Snd::Boom, p);
        let mut seed = g.clock.rng;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let drops = rpg::boom_blocks(&mut g.world, p, r, &mut rnd);
        g.clock.rng = seed;
        for (id, q) in drops {
            let (vx, vz) = ((g.rnd() - 0.5) * 4.0, (g.rnd() - 0.5) * 4.0);
            g.drops.spawn(Slot::new(id, 1), q, [vx, 3.5, vz], 0.4);
        }
    }
    for (name, p) in &out.rings {
        g.fx.ring(name, *p);
    }
    for f in &out.puffs {
        g.fx.puff(f);
    }
    if out.core > 0 {
        let left = inv.give(items::DARK_CORE, out.core as u16, 0);
        if left > 0 {
            g.drops.at_feet(feet, Slot::new(items::DARK_CORE, left));
        }
    }
    for (id, p) in out.drops {
        g.drops.spawn(Slot::new(id, 1), p, [0.0, 3.0, 0.0], 0.4);
    }
    for s in &out.say {
        inv.toast(s.clone());
    }
    // 打倒 Boss:一件地區套裝(史詩或傳說)、區域素材、暗核。強化的掉傳說或神話,第 3 輪起多一件,素材也多
    for m in &out.boss_down {
        let (kd, p, n) = (m.kind(), [m.x, m.y, m.z], m.round);
        let reg = kd.reg.max(0) as usize;
        if reg == arena::SKY {
            inv.notes.push(prog::Ev::Boss(reg));
            shadow::won(g, inv, p);
            continue;
        }
        if reg == cloud::HEAVEN {
            inv.notes.push(prog::Ev::Boss(reg));
            cloud::won(g, inv, p);
            continue;
        }
        if reg == mirror::DUSK {
            inv.notes.push(prog::Ev::Boss(reg));
            mirror::won(g, inv, p);
            continue;
        }
        if reg == faceless::WALK {
            inv.notes.push(prog::Ev::Boss(reg));
            faceless::won(g, inv, p);
            continue;
        }
        let at = |g: &mut Game, s: Slot| {
            let v = [(g.rnd() - 0.5) * 4.0, 4.5, (g.rnd() - 0.5) * 4.0];
            g.drops.spawn(s, [p[0], p[1] + 1.0, p[2]], v, 0.8);
        };
        // 黃泉的 Boss 掉兩件,加一把冥府太刀
        let yomi = reg == arena::YOMI;
        let src = if n > 0 { gear::Src::Strong(n) } else { gear::Src::Boss };
        let pieces = 1 + yomi as usize + (n >= 3) as usize;
        for _ in 0..pieces {
            let id = gear::id(2 + reg, (g.rnd() * 5.0) as usize % 5);
            let gg = gear::roll(src, &mut || g.rnd());
            at(g, Slot { id, n: 1, g: gg });
        }
        if yomi {
            at(g, Slot::new(items::YOMI_SWORD, 1));
        }
        at(g, Slot::new(items::MAT0 + reg as Id, 4 + 2 * n as u16));
        at(g, Slot::new(items::DARK_CORE, kd.core as u16 + 2 * n as u16));
        if let Some(b) = kd.boss {
            g.fx.puff(&mobs::Puff::new([p[0], p[1] + 1.5, p[2]], b.fx, 24, 1.6, 3.0));
        }
        inv.notes.push(prog::Ev::Boss(reg));
        let what = match (yomi, pieces) {
            (true, _) => format!("冥府太刀和 {pieces} 件裝備"),
            (_, 1) => "一件裝備".into(),
            _ => format!("{pieces} 件裝備"),
        };
        inv.toast(format!("打倒了 {}!牠掉了{what}", m.name()));
        // 創造模式打倒的不算
        if !inv.creative {
            // 第一次打倒這一區的:那道風回來了
            let wind = g.story.boss_beaten >> reg & 1 == 0 && !yomi;
            if wind {
                inv.toast(wind_text(reg));
            }
            g.story.boss_beaten |= 1 << reg;
            g.story.fell.push((reg, p, wind));
            let r = &mut g.story.rounds;
            if n > r.done[reg] {
                r.done[reg] = n;
                inv.toast(if n < arena::ROUNDS { format!("再叫一次會是強化 {}", n + 1) } else { format!("{}的五輪強化都打完了!", kd.n) });
            }
            if yomi && !r.open {
                r.open = true;
                inv.toast("強化 Boss 開放了!打贏會掉神話裝備,設定裡可以關");
            }
        }
    }
    for (p, src) in out.gear {
        let reg = g.terrain.0.region_at_world(p[0].floor() as i32, p[2].floor() as i32) as usize;
        // 0 以下是黃泉:掉冥骨套裝
        let set = if p[1] < 0.0 { gear::YOMI_SET } else { 2 + reg.min(4) };
        let id = gear::id(set, (g.rnd() * 5.0) as usize % 5);
        let gg = gear::roll(src, &mut || g.rnd());
        g.drops.spawn(Slot { id, n: 1, g: gg }, p, [0.0, 3.4, 0.0], 0.4);
    }
}

/// 挖一下(按住每幀呼叫):對的工具挖得快,等級不夠挖不動,雜草一下就掉;挖下來的東西放進背包
/// 摸摸鎮村之寶。哪天摸過記在 Quests.folk(跟住戶同一份,編號從 GEM0 開始),客人在別人的世界也各記各的
fn pray(g: &mut Game, inv: &mut Inv, q: &square::Square) {
    let (name, fx, _) = sites::style(g.terrain.0.seed, q.k).gem;
    let (key, day) = (style::GEM0 + q.k as u32, g.clock.day);
    if g.quests.folk.insert(key, day) == Some(day) {
        inv.show_hint(format!("今天摸過{name}了,明天再來"), 2.0);
        return;
    }
    let left = &mut g.farm.buffs[fx as usize];
    *left = left.max(style::GEM_T);
    g.sfx.play(sound::Snd::Chime);
    inv.swing = 0.18;
    inv.toast(format!("{name}:{} {} 分鐘", farm::fx_name(fx), (style::GEM_T / 60.0) as i32));
}

pub(crate) fn mine(g: &mut Game, inv: &mut Inv, me: &Me, eye: [f32; 3], look: [f32; 3], dt: f32) {
    let Some(hit) = physics::target(&g.world, eye, look, false) else {
        g.mining.at = None;
        return;
    };
    let c = hit.block;
    let b = g.world.get(c[0], c[1], c[2]);
    if b == block::AIR || c[1] <= world::Y0 {
        g.mining.at = None;
        return;
    }
    if terrain::beyond(c[0], c[2]) {
        g.mining.at = None;
        inv.show_hint(if b == block::TOURO_OFF { "熄掉的石燈籠:對它按右鍵點亮" } else { "這裡的東西像影子一樣,挖不動" }, 1.2);
        return;
    }
    if arena::locked(&g.story.arenas, c) {
        g.mining.at = None;
        inv.show_hint("祭壇挖不壞", 1.2);
        return;
    }
    if square::dais(&g.story.squares, c) {
        g.mining.at = None;
        inv.show_hint("這是鎮村之寶的台子,挖不動", 1.2);
        return;
    }
    if inv.creative {
        // 一下就掉,但不是一幀一塊;不給東西
        if inv.ccd <= 0.0 {
            if let Some(s) = block::is_chest(b).then(|| g.world.take_chest(c[0], c[1], c[2])).flatten() {
                g.drops.spill(c, &s);
                treasure::unseal(g, c);
            }
            if edit::break_block(&mut g.world, c) != block::AIR {
                edit::fell_bamboo(&mut g.world, c);
            }
            g.sfx.at(sfx::break_snd(b), mid(c));
            inv.ccd = 0.2;
            inv.swing = 0.18;
        }
        g.mining.at = None;
        return;
    }
    let held = inv.held();
    let prog = match g.mining.at {
        Some((cell, p)) if cell == c => p,
        _ => 0.0,
    };
    if b == block::TALL || b >= block::CROP0 {
        // 植物一下就掉:作物給作物或種子,雜草有時候給種子
        break_plant(g, inv, me, c);
        g.mining.at = None;
        inv.swing = 0.18;
        return;
    }
    if let Some(h) = items::tier_hint(b, held) {
        g.mining.at = Some((c, 0.0));
        inv.show_hint(h, 1.2);
        return;
    }
    let fast = if g.farm.buff(farm::Fx::Dig) { 1.6 } else { 1.0 };
    let prog = prog + dt * items::mine_rate(b, held) * fast;
    if prog < 1.0 {
        g.mining.at = Some((c, prog));
        // 還在挖:一下接一下揮
        if inv.swing <= 0.0 {
            inv.swing = 0.18;
        }
        return;
    }
    g.mining.at = None;
    inv.swing = 0.18;
    // 挖耕地(或任何東西)時,上面的作物一起掉
    let up = [c[0], c[1] + 1, c[2]];
    let ub = g.world.get(up[0], up[1], up[2]);
    if ub == block::TALL || ub >= block::CROP0 {
        break_plant(g, inv, me, up);
    }
    let spilled = if block::is_chest(b) { g.world.take_chest(c[0], c[1], c[2]) } else { None };
    let got = edit::break_block(&mut g.world, c);
    if got == block::AIR {
        return;
    }
    g.sfx.at(sfx::break_snd(b), mid(c));
    tut_mark(g, inv, 2);
    if let Some(s) = spilled {
        g.drops.spill(c, &s);
        treasure::unseal(g, c);
    }
    let id = items::drop_of(got);
    // 砍斷一節竹子或挖掉底下的地面,上面的竹子整段跟著倒:每一節在原本的位置掉一個
    for q in edit::fell_bamboo(&mut g.world, c) {
        g.drops.spill(q, &[Slot::new(items::drop_of(block::BAMBOO), 1)]);
    }
    let left = inv.give(id, 1, 0);
    if left > 0 {
        g.drops.at_feet(me.body.pos, Slot::new(id, left));
    }
    // 礦石裡偶爾藏著寵物蛋
    let egg = if got == block::DIAMOND && g.rnd() < 0.08 {
        Some((block::EGG3, "翠玉礦裡藏著一顆龍蛋!"))
    } else if got == block::STONE && c[1] < 8 && g.rnd() < 0.005 {
        Some((block::EGG3 - 1, "石頭裡挖出一顆稀有寵物蛋!"))
    } else {
        None
    };
    if let Some((e, msg)) = egg {
        give_all(g, inv, me.body.pos, &[(e as Id, 1)]);
        inv.toast(msg);
    }
    treasure::dug(g, inv, me.body.pos, look, c);
}

pub(crate) fn break_plant(g: &mut Game, inv: &mut Inv, me: &Me, c: [i32; 3]) {
    let season = g.season();
    let (loot, msg) = with_rnd(g, |g, rnd| farm::break_plant(&mut g.world, &mut g.farm, c, season, rnd));
    g.sfx.at(sound::Snd::BreakSoft, mid(c));
    give_all(g, inv, me.body.pos, &loot);
    if !msg.is_empty() {
        inv.show_hint(msg, 1.4);
    }
}

/// 地上的東西:跟著物理走(同樣的小步數),走過去就撿起來
pub(crate) fn tick_drops(time: Res<Time>, world: Res<World>, mut drops: ResMut<drops::Drops>, mut drop_q: Query<&'static mut drops::Drop>, mut inv: ResMut<Inv>, me: Single<&Me>, health: Res<mobs::Health>, mut sfx: ResMut<sfx::Sfx>) {
    let dead = health.dead;
    // 在朋友的世界:地上的東西是房主算的,這裡只讓它上下浮動(撿東西在 mp 問房主)
    if drops.remote {
        for mut d in &mut drop_q {
            d.t += time.delta_secs();
        }
        return;
    }
    let mut pile = drops::pile(&mut drops, &mut drop_q);
    if !me.ready || pile.list.is_empty() {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let steps = (dt / 0.02).ceil().max(1.0) as i32;
    let h = dt / steps as f32;
    let mut got = Vec::new();
    // 創造模式:生存背包不動。被擊倒了也撿不到
    let feet = (!inv.creative && !dead).then_some(me.body.pos);
    for _ in 0..steps {
        got.extend(pile.tick(&world, h, feet, &mut inv.bag, |x, z| world.loaded(x.floor() as i32, z.floor() as i32)));
    }
    if !got.is_empty() {
        sfx.play(sound::Snd::Pickup);
    }
    for p in got {
        inv.picked(p.id, p.n);
        inv.dirty = true;
    }
}

/// 農場時鐘、作物長大、蛋孵化;順便把換季之類的通知跳出來
pub(crate) fn farming(
    time: Res<Time>,
    (mut world, ch, net): (ResMut<World>, Res<Chunks>, Res<mp::Net>),
    (mut clock, mut say): (ResMut<Clock>, ResMut<Says>),
    (mut farm, mut pets, mut fx): (ResMut<farm::Farm>, pets::PetsMut, ResMut<fx::Fx>),
    (mut health, rpg, terrain): (ResMut<mobs::Health>, Res<rpg::Rpg>, Res<Terrain>),
    mut inv: ResMut<Inv>,
) {
    let dt = time.delta_secs().min(0.1);
    clock.sleep_fade = (clock.sleep_fade - dt * 0.8).max(0.0);
    for s in std::mem::take(&mut say.0) {
        inv.toast(s);
    }
    let was_hp = farm.buff(farm::Fx::Hp);
    if !farm.advance(dt, 0.0) || net.guest() {
        return;
    }
    if was_hp && !farm.buff(farm::Fx::Hp) {
        health.set_max(max_hp(&rpg, &farm));
    }
    let (sun_el, _, _) = sun_now(clock.tod);
    let season = clock.season();
    let wx = clock.wx;
    let rain_at = |x: i32, z: i32| weather::wet(wx[(terrain.0.region_at_world(x, z) as usize).min(4)]);
    let news = {
        let pv = pets.view();
        let near = |ab: pets::Abil, p: [f32; 3], r: f32| pv.near(ab, p, r, 4.0);
        let hatch_room = pets::PET_MAX.saturating_sub(pv.tamed_count());
        let torch_at = |x: i32, y: i32, z: i32| ch.torch_at(x, y, z);
        let env = farm::Env { season, rain: &rain_at, sun_up: sun_el > 0.0, torch: &torch_at, pet: &near, hatch_room };
        let mut rnd = || clock.rnd();
        farm::tick(&mut world, &mut farm, &env, &mut rnd)
    };
    for n in news {
        match n {
            farm::News::Found(c) => inv.toast(format!("發現新品種:{}!", farm::CROPS[c].n)),
            farm::News::Hatch(egg, at) => {
                let msg = pets.pen().hatch(egg, at, clock.day);
                let p = [at[0] as f32 + 0.5, at[1] as f32 + 0.5, at[2] as f32 + 0.5];
                fx.puff(&mobs::Puff::new(p, 0xfff6d8, 12, 0.6, 1.6));
                inv.toast(msg);
            }
        }
    }
}

/// 眼睛到方塊中心的距離(動物在方塊後面就點不到)
pub(crate) fn dist3(e: [f32; 3], b: [i32; 3]) -> f32 {
    let d = [b[0] as f32 + 0.5 - e[0], b[1] as f32 + 0.5 - e[1], b[2] as f32 + 0.5 - e[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() - 0.5
}
