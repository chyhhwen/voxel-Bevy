//! 疊在世界上的字和條:座標、任務、準心、血量、受傷和倒下的畫面(從 main.rs 搬出來,內容沒改)

use crate::*;

pub(crate) fn hud(
    (world, terrain, chunks, clock, mining, mob_q): (Res<crate::world::World>, Res<crate::Terrain>, Res<crate::Chunks>, Res<crate::Clock>, Res<crate::Mining>, Query<&crate::mobs::Mob>),
    (farm, pets, wallet, story, quests, tut, wind): (Res<crate::farm::Farm>, crate::pets::PetsRef, Res<crate::Wallet>, Res<crate::Story>, Res<crate::village::Quests>, Res<crate::Tut>, Res<wind::Wind>),
    (npcs, folks): (people::Folk, Res<folk::Folks>),
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    me: Single<(&Me, &Transform)>,
    (inv, health): (Res<Inv>, Res<mobs::Health>),
    (mut params, mut buffers): (ResMut<VoxelParams>, ResMut<Assets<ShaderBuffer>>),
    (mut parts, mut spans): (Query<(&Hud, &mut Text, &mut Node, Option<&Children>), Without<HudAim>>, Query<&mut TextSpan>),
    mut aim: Single<(&mut Text, &mut Node), (With<HudAim>, Without<Hud>)>,
    (mut pill, mut acts): (Single<&mut Node, (With<HudPill>, Without<Hud>, Without<HudAim>)>, Query<(&HudAct, &mut Text), (Without<Hud>, Without<HudAim>)>),
) {
    let (me, tf) = me.into_inner();
    let p = me.body.pos;
    let (wx, wz) = (p[0].floor() as i32, p[2].floor() as i32);
    let region = terrain::REGION_NAMES[terrain.0.region_at_world(wx, wz) as usize];
    // 站在村子裡(地面上):地區後面加村子的名字
    let after = clock.still.is_some_and(|t| t < 0.5);
    let sky = crate::cloud::within(p);
    let region = if sky { if after { "雲上的故鄉" } else { "雲上的城" } } else if clock.still.is_some() { "鳥居裡面" } else { region };
    let village = if sky { String::new() } else if clock.still.is_some() { if after { " · 天亮的櫻花村" } else { " · 夜裡的櫻花村" }.into() } else { mobs::safe_in(&world, p).map_or(String::new(), |k| format!(" · {}", sites::village_name(terrain.0.seed, k))) };
    // 不在村子裡:百鬼夜行
    let omen = match clock.parade {
        parade::Parade::Tonight if village.is_empty() => " · 今晚百鬼夜行",
        parade::Parade::Now if village.is_empty() => " · 百鬼夜行",
        _ => "",
    };
    let mins = (clock.tod * 24.0 * 60.0) as u32;
    let help = if inv.open || health.dead || grabbed(&cursor) { String::new() } else { if pad::on() { format!("按 {} 開始玩", pad::yes()) } else { "點一下畫面開始玩".into() } };
    let info = format!(
        "第 {} 天  {}  {:02}:{:02}  {}\n{}{village}{omen}\nX {wx}  Y {:.0}  Z {wz}\n金幣 {}{}",
        clock.day,
        SEASONS[clock.season()],
        mins / 60,
        mins % 60,
        weather::NAMES[clock.weather as usize],
        region,
        p[1],
        wallet.coins,
        if inv.creative { "  創造模式" } else { "" },
    );
    // 任務:新手引導是主線,村子的任務排在下面
    let tq = tut_line(&tut);
    let mut qline = quests.hud(&|id| inv.bag.count(id));
    // 有風了、這次開遊戲還沒用過:說一次怎麼叫風帶路
    if !qline.is_empty() && !wind.used && story.boss_beaten != 0 && p[1] >= 0.0 {
        qline += &format!("\n{}:讓風帶路", bind::Act::Wind.name());
    }
    let vq = (!qline.is_empty() && !inv.creative).then(|| ("任務".to_string(), qline.trim_start_matches("任務:").to_string()));
    let mut extra = help.to_string();
    let buffs = farm::buff_text(&farm);
    if !buffs.is_empty() {
        extra = if extra.is_empty() { format!("料理效果:{buffs}") } else { format!("料理效果:{buffs}\n{extra}") };
    }
    let map = (minimap::SIZE * minimap::PX) as f32;
    for (part, mut t, mut node, kids) in &mut parts {
        let (main, rest, show) = match *part {
            Hud::Extra => (extra.clone(), None, !extra.is_empty() && !inv.open),
            Hud::Info => {
                if node.top != px(map + 14.0) {
                    node.top = px(map + 14.0);
                    node.width = px(map);
                }
                (info.clone(), None, !inv.open)
            }
            Hud::Quest(k) => match if k == 0 { tq.clone() } else { vq.clone() } {
                Some((l, w)) => (l, Some(format!("\n{w}")), !inv.open),
                None => (String::new(), None, false),
            },
        };
        let d = if show { Display::Flex } else { Display::None };
        if node.display != d {
            node.display = d;
        }
        if t.0 != main {
            t.0 = main;
        }
        if let (Some(r), Some(kids)) = (rest, kids)
            && let Some(&c) = kids.first()
            && let Ok(mut sp) = spans.get_mut(c)
            && sp.0 != r
        {
            sp.0 = r;
        }
    }
    let aim_top = px(map + 100.0);
    if aim.1.top != aim_top {
        aim.1.top = aim_top;
    }
    let mut mob_list: Vec<&mobs::Mob> = mob_q.iter().collect();
    mob_list.sort_by_key(|m| m.id);
    // 挖的裂痕:傳給著色器
    let mine = match mining.at {
        Some((c, p)) if p > 0.0 => {
            Vec4::new(c[0] as f32, c[1] as f32, c[2] as f32, textures::CRACK0 as f32 + (p.min(0.999) * 10.0).floor())
        }
        _ => Vec4::new(0.0, 0.0, 0.0, -1.0),
    };
    if params.u.mine != mine {
        params.u.mine = mine;
        params.upload(&mut buffers);
    }
    let look = tf.forward().to_array();
    let eye = tf.translation.to_array();
    let block_d = physics::target(&world, eye, look, false).map_or(f32::INFINITY, |h| dist3(eye, h.block));
    let line = if let Some(i) = people::pick(&people::spots(&story, &npcs), eye, look, block_d) {
        format!("{} · 右鍵說話", village::NPCS[i].n)
    } else if let Some(q) = folk::pick(&folks, terrain.0.seed, &story.homes, eye, look, block_d).and_then(|i| folk::who(terrain.0.seed, &story.homes, i)) {
        format!("{} · {}", q.n, if q.job == folk::Job::Vendor { "右鍵買賣" } else { "右鍵說話" })
    } else if let Some(q) = crate::square::gem_at(&story.squares, eye, look, block_d) {
        format!("{} · 右鍵摸一摸(一天一次)", crate::sites::style(terrain.0.seed, q.k).gem.0)
    } else if let Some(i) = pets.view().pick(eye, look, block_d) {
        pets.view().tip(i, inv.held(), clock.day)
    } else if let Some(i) = mobs::under_aim(mob_list.iter().copied(), me.body.pos, look) {
        let m = mob_list[i];
        format!("{}  {} / {}", m.name(), m.hp.max(0), m.mx)
    } else if let Some(i) = physics::target(&world, eye, look, false).and_then(|h| folk::stall_at(&story.homes, h.block)) {
        if folk::minding(&folks, &story.homes, i) { "攤位 · 右鍵買賣" } else { "攤位 · 老闆不在" }.into()
    } else if let Some(s) = physics::target(&world, eye, look, false).and_then(|h| crate::lodge::tip(&world, &story.homes, terrain.0.seed, h.block)) {
        s
    } else if let Some(k) = items::bp_index(inv.held()) {
        // 拿著藍圖:蓋得下嗎
        let o = physics::target(&world, eye, look, false);
        let (_, why) = build::blueprint_plan(&world, o.as_ref(), k, edit::facing_dir(look), me.body.pos);
        let b = &build::builds()[k];
        let what = if why.is_empty() {
            format!("右鍵在這裡蓋(寬 {} × 深 {} × 高 {},正面朝你)", b.w, b.d, b.h)
        } else {
            why
        };
        format!("{}藍圖 · {what}", items::BP_LIST[k].0)
    } else {
        match physics::target(&world, tf.translation.to_array(), look, false) {
            Some(h) => {
                let torch_at = |x: i32, y: i32, z: i32| chunks.torch_at(x, y, z);
                let pv = pets.view();
                let near = |ab: pets::Abil, p: [f32; 3], r: f32| pv.near(ab, p, r, 4.0);
                let hatch_room = pets::PET_MAX.saturating_sub(pv.tamed_count());
                let rain_at = |x: i32, z: i32| weather::wet(clock.wx[(terrain.0.region_at_world(x, z) as usize).min(4)]);
                let env = farm::Env {
                    season: clock.season(),
                    rain: &rain_at,
                    sun_up: sun_now(clock.tod).0 > 0.0,
                    torch: &torch_at,
                    pet: &near,
                    hatch_room,
                };
                farm::tip(&world, h.block, &env)
                    .unwrap_or_else(|| block::name(world.get(h.block[0], h.block[1], h.block[2])).to_string())
            }
            None => String::new(),
        }
    };
    // 能按右鍵的寫在準心下面(東西 [右鍵] 做什麼),只是名字的留在小地圖下面
    let (what, act) = line.split_once("右鍵").filter(|_| !inv.open && !health.dead).unwrap_or(("", ""));
    let d = if act.is_empty() { Display::None } else { Display::Flex };
    if pill.display != d {
        pill.display = d;
    }
    for (k, mut t) in &mut acts {
        let s = [what.trim_end_matches([' ', '·']), act.trim(), if pad::on() { pad::label(GamepadButton::LeftTrigger2) } else { "右鍵" }][k.0];
        if t.0 != s {
            t.0 = s.into();
        }
    }
    let name = if act.is_empty() && !inv.open && !health.dead { line.as_str() } else { "" };
    if aim.0.0 != name {
        aim.0.0 = name.into();
    }
}

/// 血量的心、受傷變紅、被擊倒的畫面;按重生(或 R)回出生點
#[allow(clippy::too_many_arguments)]
pub(crate) fn combat_ui(
    (clock, mut story): (Res<crate::Clock>, ResMut<crate::Story>), mut mining: ResMut<crate::Mining>, mut mobs: ResMut<crate::mobs::Mobs>, mut health: ResMut<crate::mobs::Health>, net: Res<crate::mp::Net>,
    (keys, mouse, time): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>, Res<Time>),
    mut me: Single<&mut Me>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut inv: ResMut<Inv>,
    window: Single<&Window, With<PrimaryWindow>>,
    button: Query<(&ComputedNode, &UiGlobalTransform), With<RespawnButton>>,
    mut hp_ui: Query<(&ui::HpBar, Option<&mut Node>, Option<&mut Text>, &mut Visibility), (Without<DmgOverlay>, Without<DeadOverlay>)>,
    mut dmg: Single<(&mut BackgroundGradient, &mut Visibility), (With<DmgOverlay>, Without<DeadOverlay>)>,
    mut dead_ui: Single<&mut Visibility, (With<DeadOverlay>, Without<DmgOverlay>, Without<ui::HpBar>)>,
) {
    let creative = inv.creative;
    let hp = health.hp;
    let max = health.max;
    // 生命條:照比例填滿,上面寫數字;創造模式不用看血
    for (b, n, t, mut v) in hp_ui.iter_mut() {
        match b {
            ui::HpBar::Box => *v = if creative { Visibility::Hidden } else { Visibility::Inherited },
            ui::HpBar::Fill => {
                if let Some(mut n) = n {
                    n.width = percent(100.0 * hp.max(0) as f32 / max.max(1) as f32);
                }
            }
            ui::HpBar::Text => {
                if let Some(mut t) = t {
                    let s = format!("生命 {} / {}", hp.max(0), max);
                    if t.0 != s {
                        t.0 = s;
                    }
                }
            }
        }
    }
    // 四周的紅:被擊倒、剛被打、血少的時候一直微微閃
    let h = &health;
    let t = time.elapsed_secs();
    let o = if h.dead {
        0.55
    } else if h.hurt_t > 0.0 {
        h.hurt_t / 0.35 * 0.6
    } else if hp < 7 && !creative {
        0.16 + 0.05 * (t * 4.0).sin()
    } else {
        0.0
    };
    let (grad, vis) = &mut *dmg;
    if clock.sleep_fade > 0.0 {
        // 睡醒:黑畫面慢慢亮回來
        **vis = Visibility::Visible;
        let a = clock.sleep_fade.min(1.0);
        let c = Color::srgba(0.0, 0.0, 0.02, a);
        grad.0 = vec![Gradient::Linear(LinearGradient::new(0.0, vec![ColorStop::auto(c), ColorStop::auto(c)]))];
    } else if o > 0.0 {
        **vis = Visibility::Visible;
        grad.0 = vec![Gradient::Radial(RadialGradient::new(
            UiPosition::CENTER,
            RadialGradientShape::FarthestCorner,
            vec![
                ColorStop::new(Color::srgba(190.0 / 255.0, 20.0 / 255.0, 40.0 / 255.0, 0.0), percent(35)),
                ColorStop::new(Color::srgba(190.0 / 255.0, 20.0 / 255.0, 40.0 / 255.0, 0.55 * o), percent(100)),
            ],
        ))];
    } else {
        **vis = Visibility::Hidden;
    }
    let dead = health.dead;
    **dead_ui = if dead { Visibility::Visible } else { Visibility::Hidden };
    if !dead {
        return;
    }
    // 被擊倒:放開滑鼠,關掉背包,等按重生
    if grabbed(&cursor) || inv.open {
        ui::set_open(&mut inv, &mut cursor, false);
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
    let pressed = mouse.just_pressed(MouseButton::Left)
        && window.physical_cursor_position().is_some_and(|c| button.iter().any(|(n, tf)| n.contains_point(*tf, c)));
    if pressed || keys.just_pressed(KeyCode::KeyR) || keys.just_pressed(KeyCode::Enter) {
        // 在鳥居裡面倒下的,從進來的地方再站起來,打到一半的還在(mirror.rs)
        let back = if crate::cloud::within(me.body.pos) { Some(crate::cloud::door()) } else { crate::mirror::home(&story).filter(|_| crate::mirror::within(me.body.pos)).map(|q| crate::mirror::door(&q)) };
        health.respawn();
        if !net.on() && back.is_none() {
            mobs.clear();
        }
        mining.at = None;
        me.body = physics::Player::new([0.5, 0.0, 0.5]);
        if let Some(at) = back {
            health.wall = 4.0;
            story.warp = Some((at, false));
        }
        me.ready = false;
        me.from_save = false;
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
}
