//! 時間和天空:一天的時間、季節的顏色、太陽、天氣換、每個位置的亮度(從 main.rs 搬出來,內容沒改)

use crate::*;

/// 半夜:下一天,也許換季(天氣是 weather::advance 一陣一陣換的)
pub(crate) fn new_day(c: &mut Clock, say: &mut Says) {
    let was = c.season();
    c.day += 1;
    if c.season() != was {
        say.push(format!("{}天到了", SEASONS[c.season()]));
    }
}

/// 季節的顏色:草、樹葉、一部分的樹(春天開花、秋天紅葉),在一季的第一個早上慢慢換過去
pub(crate) fn season_look(c: &Clock) -> ([f32; 3], [f32; 3], [f32; 3], f32, f32) {
    const TG: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [0.92, 1.03, 0.78], [1.45, 1.0, 0.58], [1.2, 0.95, 0.74]];
    const TL: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [0.84, 0.96, 0.8], [1.84, 0.64, 0.19], [0.8, 0.94, 1.0]];
    const TL2: [[f32; 3]; 4] = [[2.17, 0.87, 1.71], [0.84, 0.96, 0.8], [1.95, 0.35, 0.19], [0.8, 0.94, 1.0]];
    const TM: [f32; 4] = [0.16, 0.0, 0.5, 0.0];
    let s = c.season();
    let prev = (s + 3) % 4;
    let k = if c.day <= DAYS_PER_SEASON {
        1.0
    } else {
        ((((c.day - 1) % DAYS_PER_SEASON) as f32 + c.tod) * 2.0).min(1.0)
    };
    let mix3 = |a: [f32; 3], b: [f32; 3]| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
    let snow = if s == 3 {
        k
    } else if prev == 3 {
        1.0 - k
    } else {
        0.0
    };
    (mix3(TG[prev], TG[s]), mix3(TL[prev], TL[s]), mix3(TL2[prev], TL2[s]), TM[prev] + (TM[s] - TM[prev]) * k, snow)
}

/// 拿著燈的人(腳的位置、手上的東西)排成著色器要的樣子:最近的 LAMPS 盞,光在手的高度
pub(crate) fn lamps_of(me: [f32; 3], held: impl IntoIterator<Item = ([f32; 3], Id)>) -> [Vec4; LAMPS] {
    let mut v: Vec<Vec4> = held
        .into_iter()
        .map(|(p, id)| Vec4::new(p[0], p[1] + 1.2, p[2], items::hand_light(id)))
        .filter(|l| l.w > 0.0)
        .collect();
    let me = Vec3::from_array(me);
    v.sort_by(|a, b| a.truncate().distance_squared(me).total_cmp(&b.truncate().distance_squared(me)));
    std::array::from_fn(|i| v.get(i).copied().unwrap_or(Vec4::ZERO))
}

/// 兩隻手裡會亮的那個(一個人只算一盞)
pub(crate) fn lit_hand(right: Id, left: Id) -> Id {
    if items::hand_light(right) > 0.0 { right } else { left }
}

/// 你和一起玩的人手上的燈(右手或左手)
pub(crate) fn hand_lamps(stage: Res<Stage>, me: Single<&Me>, inv: Res<Inv>, worn: Res<crate::gear::Worn>, health: Res<mobs::Health>, others: Query<&mp::Other>, mut out: ResMut<HandLamps>) {
    let mine = (*stage == Stage::Play && !health.dead).then(|| (me.body.pos, lit_hand(inv.held(), inv.left(&worn))));
    out.0 = lamps_of(me.body.pos, mine.into_iter().chain(others.iter().filter(|o| !o.dead).map(|o| (o.p, lit_hand(o.held, o.left)))));
}

/// 一天 24 分鐘(按住 T 快 100 倍)。算天空顏色、太陽方向、霧,傳給著色器
pub(crate) fn clock(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    world: Res<crate::world::World>, mut clock: ResMut<crate::Clock>, mut farm: ResMut<crate::farm::Farm>, mut pets: crate::pets::PetsMut, mut say: ResMut<crate::Says>, net: Res<crate::mp::Net>,
    (mut params, mut buffers): (ResMut<VoxelParams>, ResMut<Assets<ShaderBuffer>>),
    me: Single<(&Me, &Transform)>,
    mut sky: Single<&mut Transform, (With<SkyBox>, Without<Me>)>,
    mut clear: ResMut<ClearColor>,
    (terrain, precip, stage, lamps, view, (wind, show)): (Res<Terrain>, Res<weather::Precip>, Res<Stage>, Res<HandLamps>, Res<crate::view::View>, (Res<wind::Wind>, Res<entrance::Show>)),
) {
    let (me, cam) = me.into_inner();
    let dt = time.delta_secs().min(0.1);
    // 在朋友的世界:時間跟著房主(這裡只是在房主每秒的時間之間走著)
    let guest = net.guest();
    // 還在主畫面:雲和水照樣動,時間不走
    let play = *stage == Stage::Play;
    let d_tod = if !play { 0.0 } else { dt / 1440.0 * if crate::bind::Act::Time.down(&keys) && !guest { 100.0 } else { 1.0 } };
    if clock.tod + d_tod >= 1.0 && !guest {
        new_day(&mut clock, &mut say);
    }
    let was = clock.tod;
    clock.tod = (clock.tod + d_tod) % 1.0;
    if guest {
        // (天亮、作物、寵物長大都是房主那邊算)
    } else {
        if was < 0.25 && clock.tod >= 0.25 {
            clock.morning = true;
        }
        farm.hours += d_tod as f64 * 24.0;
        pets.pen().grow(d_tod * 24.0);
        // 各地區的天氣一陣一陣換
        let c = &mut *clock;
        let (season, mut rng) = (c.season(), c.rng);
        let mut rnd = || {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (rng >> 8) as f32 / 16_777_216.0
        };
        weather::advance(&mut c.wx, &mut c.wx_left, season, was * 24.0, d_tod * 24.0, &mut rnd);
        c.rng = rng;
    }
    // 你現在所在地區的天氣(畫面、聲音、田用這個)
    let reg = terrain.0.region_at_world(me.body.pos[0].floor() as i32, me.body.pos[2].floor() as i32) as usize;
    clock.weather = clock.wx[reg.min(4)];
    clock.cloud_t += dt * 1.6; // 風:每秒吹走 1.6 格
    clock.ease_weather(dt);

    let sun_a = (clock.sky() - 0.25) * std::f32::consts::TAU;
    let sun_el: f32 = sun_a.sin();
    let sun = Vec3::new(sun_a.cos(), sun_el, 0.15).normalize();
    let mut light = (sun_el * 1.4 + 0.5).clamp(0.22, 1.0);
    let dayf = (sun_el * 1.6 + 0.5).clamp(0.0, 1.0);
    let mut zen = Vec3::new(8.0 + 62.0 * dayf, 12.0 + 128.0 * dayf, 35.0 + 200.0 * dayf);
    let mut hor = Vec3::new(22.0 + 150.0 * dayf, 32.0 + 170.0 * dayf, 58.0 + 190.0 * dayf);
    let tw = (1.0 - sun_el.abs() * 3.0).max(0.0); // 日出日落的霞光
    hor += (Vec3::new(250.0, 145.0, 88.0) - hor) * tw * 0.8;
    let t = time.elapsed_secs();
    let flk = 0.86 + 0.09 * (t * 1000.0 * 0.011).sin() + 0.05 * (t * 1000.0 * 0.027).sin();
    let look = clock.look;
    let ov = look.ov;
    light *= clock.dim();
    light += precip.flash * 0.55; // 閃電:一瞬間整個亮起來
    if farm.buff(farm::Fx::Night) {
        light = light.max(0.62); // 夜視
    }
    let me_at = [me.body.pos[0], me.body.pos[1], me.body.pos[2]];
    if dayf < 0.6 && pets.view().near(pets::Abil::Night, me_at, 12.0, 99.0) {
        light = light.max(0.55); // 貓頭鷹在身邊:看得到一點夜路
    }
    // 陰天:天空褪成灰色(不是只把藍色調暗)
    let grey = |c: Vec3| {
        let l = c.dot(Vec3::new(0.3, 0.55, 0.15));
        c.lerp(Vec3::splat(l) * Vec3::new(0.97, 1.0, 1.05), ov * 0.85) * clock.dim()
    };
    zen = grey(zen);
    hor = grey(hor);
    // 霧是白的、火山灰是紅褐的;晚上一樣暗下去
    let tint = Vec3::new(look.tint[0], look.tint[1], look.tint[2]) * 255.0 * (0.2 + 0.8 * dayf) * clock.dim();
    zen = zen.lerp(tint, look.tint[3] * 0.6);
    hor = hor.lerp(tint, look.tint[3]);
    // 百鬼夜行:夜空暗紅、月亮是紅的
    let red = clock.haze * (1.0 - dayf);
    zen = zen.lerp(Vec3::new(36.0, 8.0, 30.0), red * 0.7);
    hor = hor.lerp(Vec3::new(92.0, 24.0, 44.0), red * 0.7);
    zen += Vec3::splat(precip.flash * 120.0);
    hor += Vec3::splat(precip.flash * 140.0);
    // 鳥居裡面還沒天亮:紫色的夜,比外面的晚上亮一點(沒有月亮也看得到路)
    light = light.max(if show.heaven.is_some() { 0.62 } else { 0.46 } * show.dusk);
    zen = zen.lerp(Vec3::new(16.0, 10.0, 40.0), show.dusk * 0.8);
    hor = hor.lerp(Vec3::new(74.0, 52.0, 116.0), show.dusk * 0.8);
    // Boss 出場:天整個暗下來,只剩牠那個顏色;落地、打雷時閃一下
    let dark = show.dark;
    light = light * (1.0 - 0.8 * dark) + show.flash * 0.6;
    zen = zen.lerp(show.col * 16.0, dark * 0.9) + show.col * show.flash * 90.0;
    hor = hor.lerp(show.col * 58.0, dark * 0.85) + show.col * show.flash * 130.0;
    // 雲:晴天三成左右的天空有雲,陰天整片;亮度跟著白天,陰天的雲是灰的
    let cover = 0.41 + 0.45 * ov; // 0.41 → 三成的格子有雲,0.86 → 整片(雜訊分布量過)
    let cbr = (0.16 + 0.8 * dayf) * (1.0 - 0.4 * ov) * (1.0 - 0.8 * dark);
    let far_clear = ((view.range(&net) - 1) * CW) as f32;
    // 霧:下雨看到 60 格左右、起霧只剩 24 格;在洞裡、屋裡淡一些
    let fog = look.fog * (0.4 + 0.6 * precip.out);
    let far = far_clear + (24.0 - far_clear) * fog;
    let fs = far_clear * 0.45 + (2.0 - far_clear * 0.45) * fog;
    let (gr, lf, lf2, mixk, snow) = season_look(&clock);
    // 主畫面的鏡頭不在你眼睛的位置
    let eye = if play { Vec3::new(me.body.pos[0], me.body.pos[1] + physics::EYE, me.body.pos[2]) } else { cam.translation };
    let under = {
        let (x, y, z) = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32);
        world.get(x, y, z) == block::WATER && (world.get(x, y + 1, z) == block::WATER || eye.y - (y as f32) < 0.875)
    };
    let u = VoxelUniform {
        sun: sun.extend(sun_el),
        zen: (zen / 255.0).extend(light),
        hor: (hor / 255.0).extend(dayf * (1.0 - 0.92 * dark)),
        fog: Vec4::new(fs, 1.0 / (far - fs), 1.0, flk),
        grass: Vec3::from_array(gr).extend(snow),
        leaf: Vec3::from_array(lf).extend(mixk),
        leaf2: Vec3::from_array(lf2).extend(t % 3600.0),
        eye: eye.extend(if under { 1.0 } else { 0.0 }),
        cloud: Vec4::new(clock.cloud_t, cover, cbr, clock.sky()),
        wx: Vec4::new(ov, look.dark, red, show.dusk),
        mine: Vec4::ZERO,
        wind: wind.uniform(),
        lamps: lamps.0,
        show: show.col.extend(show.out),
        show_at: show.at,
    };
    // 只寫共用的 buffer,不碰材質(改材質會讓所有區塊網格每幀重新準備)
    params.u = VoxelUniform { mine: params.u.mine, ..u };
    params.upload(&mut buffers);
    sky.translation = eye;
    let h = hor / 255.0;
    clear.0 = Color::srgb(h.x, h.y, h.z);
}

/// 太陽:高度、白天的程度、方向(跟 clock 一樣算)
pub(crate) fn sun_now(tod: f32) -> (f32, f32, [f32; 3]) {
    let sun_a = (tod - 0.25) * std::f32::consts::TAU;
    let sun_el = sun_a.sin();
    let dayf = (sun_el * 1.6 + 0.5).clamp(0.0, 1.0);
    (sun_el, dayf, Vec3::new(sun_a.cos(), sun_el, 0.15).normalize().to_array())
}

/// 角色的天光(跟方塊的打光一樣:天光 × 0.7 + 白天的太陽);火把另外加,見 `mobview::torch_add`
pub(crate) fn sky_light(clock: &Clock) -> f32 {
    let (sun_el, dayf, _) = sun_now(clock.sky());
    let light = (sun_el * 1.4 + 0.5).clamp(0.22, 1.0) * clock.dim();
    (light * 0.7 + dayf * 0.4).min(1.0)
}
