//! 截圖示範場景:VOXEL_DEMO 擺好場景、拍完截圖就關掉(從 main.rs 搬出來,內容沒改)

use crate::*;

/// 測試用:設了環境變數 VOXEL_SHOT=<檔名> 就在第 N 秒截圖(VOXEL_SHOT_AT,預設 8)、再過 3 秒結束。
/// VOXEL_LOOK=水平角,仰角 可以指定看哪裡,VOXEL_TOD 指定時間,VOXEL_DAY 指定第幾天,VOXEL_WX 指定天氣。平常玩不會跑。
pub(crate) fn set_open_demo(inv: &mut Inv, cursor: &mut CursorOptions) {
    let chest = inv.chest;
    ui::set_open(inv, cursor, true);
    inv.chest = chest;
}

/// VOXEL_USE_AT=6,8:在這幾秒各按一下右鍵(對著準心用手上的東西)。只騙過 interact 那一步,不會真的抓住你的滑鼠
pub(crate) fn fake_use(time: Res<Time<Real>>, mut mouse: ResMut<ButtonInput<MouseButton>>, mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>, mut done: Local<usize>) {
    let list: Vec<f32> = std::env::var("VOXEL_USE_AT").unwrap_or_default().split(',').filter_map(|x| x.trim().parse().ok()).collect();
    let Some(&at) = list.get(*done) else { return };
    let t = time.elapsed_secs();
    if t < at - 0.3 {
        return;
    }
    // 先「抓住」幾格,再按下去(面板剛關掉就按著的不算)
    cursor.bypass_change_detection().grab_mode = CursorGrabMode::Locked;
    if t >= at {
        mouse.press(MouseButton::Right);
        *done += 1;
    }
}
pub(crate) fn fake_use_end(mut mouse: ResMut<ButtonInput<MouseButton>>, mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    mouse.release(MouseButton::Right);
    cursor.bypass_change_detection().grab_mode = CursorGrabMode::None;
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn screenshot_and_quit(
    time: Res<Time<Real>>, // 真實時間:Esc 選單暫停時也照樣拍照、結束
    mut commands: Commands,
    mut shot: Local<bool>,
    mut exit: MessageWriter<AppExit>,
    me: Single<(&mut Me, &Transform)>,
    mut g: Game,
    mut inv: ResMut<Inv>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut demo: Local<bool>,
    mut posed: Local<bool>,
    (mut shots, mut last_shot): (Local<u32>, Local<f32>),
    mut crowd: Local<Option<(Vec3, Vec3, Vec3, f32)>>,
    (mut vt, mut fishing, mut spot): (ResMut<Time<Virtual>>, ResMut<fish::Fishing>, Local<Option<[f32; 3]>>),
) {
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    let (mut me, tf) = me.into_inner();
    let t = time.elapsed_secs();
    let at: f32 = std::env::var("VOXEL_SHOT_AT").ok().and_then(|s| s.parse().ok()).unwrap_or(8.0);
    // VOXEL_DEMO=bag,chest,drops,mine:截圖前擺好背包、箱子、地上的東西、挖到一半的裂痕
    let want = std::env::var("VOXEL_DEMO").unwrap_or_default();
    let demo_at: f32 = std::env::var("VOXEL_DEMO_AT").ok().and_then(|s| s.parse().ok()).unwrap_or(at - 3.0);
    // VOXEL_JOB=0..3、VOXEL_LV、VOXEL_FAC=0/1:截圖用的職業(兩招都會、派系點滿能點的)
    if let Some(j) = std::env::var("VOXEL_JOB").ok().and_then(|s| s.parse::<usize>().ok()).filter(|&j| j < 4)
        && g.rpg.job != Some(j)
    {
        let r = &mut g.rpg;
        r.pick_job(j);
        r.lv = std::env::var("VOXEL_LV").ok().and_then(|s| s.parse().ok()).unwrap_or(1).clamp(1, rpg::LV_MAX);
        let second = rpg::JOBS[j].sk[1];
        if !r.learn.contains(&second) {
            r.learn.push(second);
        }
        if let Some(f) = std::env::var("VOXEL_FAC").ok().and_then(|s| s.parse().ok())
            && r.pick_fac(f)
        {
            for _ in 0..30 {
                for i in 0..5 {
                    r.buy(i);
                }
            }
        }
        r.mp = r.max_mp() as f32;
        r.news.clear();
        let mx = r.max_hp();
        g.health.set_max(mx);
        g.health.hp = mx;
        if inv.open && inv.page != jobs::Page::Bag {
            ui::set_open(&mut inv, &mut cursor, false);
        }
    }
    if !want.is_empty() && me.ready && t > demo_at {
        let eye = tf.translation.to_array();
        let look = tf.forward().to_array();
        let hit = physics::target(&g.world, eye, look, false);
        if !*demo {
            *demo = true;
            let kit: [(Id, u16); 14] = [
                (block::WOOD as Id, 12), (block::PLANK as Id, 40), (block::STONE as Id, 64), (items::STICK, 9),
                (items::COAL_ITEM, 7), (items::IRON_INGOT, 5), (111, 1), (121, 1), (130, 1),
                (block::GLASS as Id, 20), (block::LANTERN as Id, 3), (items::BUCKET, 1), (items::DIAMOND_ITEM, 2), (block::SAND as Id, 30),
            ];
            if want.contains("fight") {
                inv.bag.give(if items::exists(124) { 124 } else { 121 }, 1, 0);
            }
            if want.contains("mobs") || want.contains("kit") || want.contains("fight") {
                inv.bag.give(items::BOW, 1, 0);
                inv.bag.give(items::ARROW, 16, 0);
            }
            for (id, n) in kit {
                if items::exists(id) {
                    inv.bag.give(id, n, 0);
                }
            }
            // VOXEL_BAG=822:1,120:1:<g>:背包從第一格起放這些(編號:數量:屬性)
            for (i, s) in std::env::var("VOXEL_BAG").unwrap_or_default().split(',').enumerate().take(items::BAG) {
                let v: Vec<u32> = s.split(':').filter_map(|x| x.trim().parse().ok()).collect();
                if let [id, n, ..] = v[..]
                    && items::exists(id as Id)
                {
                    inv.bag.s[i] = Slot { id: id as Id, n: n as u16, g: v.get(2).copied().unwrap_or(0) };
                    inv.dirty = true;
                }
            }
            // hoard:面前一個沒開過的寶箱,普通到傳說各一件,打開它
            if want.split(',').any(|x| x == "hoard")
                && let Some(c) = hit.as_ref().map(|h| h.prev)
            {
                treasure::bury(&mut g, c, block::CHEST0);
                if let Some(ch) = g.world.chest_mut(c[0], c[1], c[2]) {
                    *ch = [Slot::EMPTY; items::CHEST_SLOTS];
                    let gear = |part, r: u32| Slot { id: gear::id(3, part), n: 1, g: r * gear::G24 + 7 };
                    let l = [Slot::new(items::BOSS0 + 1, 1), Slot::new(items::MAT0 + 1, 10), Slot::new(items::DARK_CORE, 6), Slot::new(items::TREASURE_MAP, 1), gear(0, 1), gear(1, 2), gear(2, 3), gear(3, 4)];
                    ch[..l.len()].copy_from_slice(&l);
                }
                inv.chest = Some(c);
                set_open_demo(&mut inv, &mut cursor);
                if treasure::unseal(&mut g, c) {
                    inv.reveal = Some(treasure::Reveal::new());
                }
            }
            // dig:旁邊一格埋著寶藏,地圖看過了;先把附近整平,站在旁邊挖掉兩格,箱子出現,往下看著它(接著可以用 VOXEL_USE_AT 打開)
            if want.split(',').any(|x| x == "dig") {
                let p = me.body.pos;
                let at = [p[0].floor() as i32, p[2].floor() as i32 - 1];
                let h = g.terrain.0.height_g(at[0] + terrain::OFF, at[1] + terrain::OFF);
                for (dx, dz) in (-3..=3).flat_map(|z| (-3..=3).map(move |x| (x, z))) {
                    for y in h - 3..h + 6 {
                        g.world.set(at[0] + dx, y, at[1] + dz, if y > h { block::AIR } else { block::DIRT });
                    }
                }
                me.body.pos = [at[0] as f32 + 0.5, h as f32 + 1.0, at[1] as f32 + 1.5];
                (me.body.flying, me.body.g) = (false, 0.0);
                (me.yaw, me.pitch) = (0.0, -1.2);
                inv.bag.s[0] = Slot { id: items::TREASURE_MAP, n: 1, g: treasure::pack(at) };
                for y in [h, h - 1] {
                    g.world.set(at[0], y, at[1], block::AIR);
                    treasure::dug(&mut g, &mut inv, p, look, [at[0], y, at[1]]);
                }
            }
            if want.contains("drops") {
                let p = tf.translation + tf.forward() * 3.0;
                for (i, id) in [block::DIRT as Id, block::STONE as Id, items::COAL_ITEM, block::TORCH as Id, items::IRON_INGOT].iter().enumerate() {
                    let a = i as f32 * 1.3;
                    g.drops.spawn(Slot::new(*id, 1 + i as u16), [p.x + a.cos() * 0.8, p.y + 1.0, p.z + a.sin() * 0.8], [0.0, 0.0, 0.0], 0.0);
                }
            }
            if want.contains("chest")
                && let Some(h) = &hit
            {
                let [x, y, z] = h.prev;
                g.world.set(x, y, z, block::CHEST0);
                if let Some(c) = g.world.chest_mut(x, y, z) {
                    c[0] = Slot::new(block::TORCH as Id, 16);
                    c[1] = Slot::new(items::IRON_INGOT, 3);
                    c[5] = Slot::new(block::LANTERN as Id, 2);
                }
                g.world.chest_changed(x, y, z);
                inv.chest = Some([x, y, z]);
            }
            // mobs:清出一塊平地(只在示範用的世界)
            if want.contains("mobs") || want.contains("fight") || want.split(',').any(|x| matches!(x, "pets" | "petfeed" | "eggs" | "poses" | "crowd" | "wings" | "fly" | "wall" | "flank" | "roar" | "boss" | "shots" | "petplay" | "blocks" | "lantern")) {
                let p = me.body.pos.map(|v| v.floor() as i32);
                for x in p[0] - 10..=p[0] + 10 {
                    for z in p[2] - 10..=p[2] + 10 {
                        for y in p[1] - 1..world::CH {
                            g.world.set(x, y, z, if y == p[1] - 1 { block::GRASS } else { block::AIR });
                        }
                    }
                }
            }
            // lantern:前面 5 格擺三支竹燈籠(看模型和光用)
            if want.split(',').any(|x| x == "lantern") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                let a = me.yaw + std::f32::consts::PI;
                let (fx, fz) = (a.sin().round() as i32, a.cos().round() as i32);
                let (rx, rz) = (fz, -fx);
                for col in [-2, 0, 2] {
                    g.world.set(p[0] + fx * 5 + rx * col, p[1], p[2] + fz * 5 + rz * col, block::TORCH);
                }
            }
            // deep:在世界最底下挖一間小房間、點上火把,站進去
            if want.split(',').any(|x| x == "deep") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                let y0 = world::Y0 + 1;
                for x in p[0] - 4..=p[0] + 4 {
                    for z in p[2] - 4..=p[2] + 4 {
                        for y in y0..y0 + 4 {
                            g.world.set(x, y, z, block::AIR);
                        }
                    }
                }
                for (dx, dz) in [(-3, -3), (3, -3), (-3, 3), (3, 3)] {
                    g.world.set(p[0] + dx, y0, p[2] + dz, block::TORCH);
                }
                me.body.pos[1] = y0 as f32;
                // 牆上露出新礦和翠玉礦,手上拿緋緋色金鎬
                for (dx, dy, b) in [(-1, 1, block::HIHI), (0, 2, block::HIHI), (1, 1, block::DIAMOND), (2, 1, block::HIHI), (-2, 2, block::IRON)] {
                    g.world.set(p[0] + dx, y0 + dy, p[2] - 5, b);
                }
                let sel = inv.sel;
                inv.bag.s[sel] = Slot::new(114, 1);
                for id in [block::HIHI as Id, items::HIHI_ITEM, 124] {
                    inv.bag.give(id, 1, 0);
                }
            }
            // blocks:前面 6 格排一面牆,所有畫過的方塊(看貼圖用)
            if want.split(',').any(|x| x == "blocks") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                let a = me.yaw + std::f32::consts::PI;
                let (fx, fz) = (a.sin().round() as i32, a.cos().round() as i32);
                let (rx, rz) = (fz, -fx);
                let ids: [u8; 41] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 76, 80, 81, 82, 83, 85];
                for (k, &b) in ids.iter().enumerate() {
                    let (col, row) = ((k % 14) as i32 - 7, (k / 14) as i32);
                    let d = 11;
                    let (x, z) = (p[0] + fx * d + rx * col, p[2] + fz * d + rz * col);
                    g.world.set(x, p[1] + row, z, b);
                    for y in p[1]..p[1] + row {
                        if g.world.get(x, y, z) == block::AIR {
                            g.world.set(x, y, z, block::STONE);
                        }
                    }
                }
            }
            // farm:前面一塊田,32 種熟作物排 4 排,最前排是四個階段,旁邊有水、灑水器、床、雜草
            if want.split(',').any(|x| x == "farm") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                let f = tf.forward();
                let (fx, fz) = if f.x.abs() > f.z.abs() { (f.x.signum() as i32, 0) } else { (0, f.z.signum() as i32) };
                let (sx, sz) = (-fz, fx); // 往右
                let gy = p[1] - 1;
                for d in 1..=18 {
                    for w in -7..=7 {
                        let (x, z) = (p[0] + fx * d + sx * w, p[2] + fz * d + sz * w);
                        for y in gy..world::CH {
                            g.world.set(x, y, z, if y == gy { block::GRASS } else { block::AIR });
                        }
                    }
                }
                let at = |d: i32, w: i32| (p[0] + fx * d + sx * w, p[2] + fz * d + sz * w);
                // 第一排:小麥、番茄、南瓜、向日葵的四個階段
                for (k, c) in [0usize, 3, 28, 21].into_iter().enumerate() {
                    for st in 0..4u8 {
                        let (x, z) = at(6, k as i32 * 4 - 7 + st as i32);
                        g.world.set(x, gy, z, block::FARM_W);
                        g.world.set(x, gy + 1, z, block::crop_id(c, st));
                    }
                }
                // 後面四排:32 種都熟了
                for c in 0..32 {
                    let (x, z) = at(8 + (c / 8) as i32 * 2, (c % 8) as i32 * 2 - 7);
                    g.world.set(x, gy, z, if c % 3 == 0 { block::FARM_FW } else { block::FARM_W });
                    g.world.set(x, gy + 1, z, block::crop_id(c, 3));
                }
                let (x, z) = at(5, 6);
                g.world.set(x, gy, z, block::WATER);
                let (x, z) = at(5, 4);
                g.world.set(x, gy + 1, z, block::SPRINK);
                let (x, z) = at(5, -6);
                g.world.set(x, gy + 1, z, block::BED);
                let (x2, z2) = at(6, -6);
                g.world.set(x2, gy + 1, z2, block::BED_FOOT0 + match (fx, fz) { (1, _) => 2, (-1, _) => 0, (_, 1) => 3, _ => 1 });
                for w in [-3, -1, 1] {
                    let (x, z) = at(5, w);
                    g.world.set(x, gy + 1, z, block::TALL);
                }
                let (x, z) = at(5, 2);
                g.world.set(x, gy, z, block::FARM);
            }
            // fight:前面放三隻會追人的(不固定位置,真的會走過來打你)
            if want.contains("fight") {
                let k = mobs::KINDS.iter().position(|k| k.shoot == 0).unwrap_or(0);
                let f = tf.forward();
                let p = me.body.pos;
                g.mobs.clear();
                for (d, side) in [(5.0, 0.0), (8.0, -2.5), (8.0, 2.5)] {
                    let (x, z) = (p[0] + f.x * d - f.z * side, p[2] + f.z * d + f.x * side);
                    g.herd().add(k, [x, p[1] + 0.5, z]);
                }
            }
            // 拍怪物、寵物的動作時把村民拿掉(村長會擋在鏡頭前)
            if want.split(',').any(|x| matches!(x, "wall" | "flank" | "roar" | "petplay")) {
                g.story.wipe_npcs = true;
            }
            // wall:前面 4 格一道 3 格高、9 格寬的牆,牆後三隻會追人的(看牠們繞過來)
            // flank:三隻擠在前面同一邊(看牠們散開包抄);兩種都把你往後退 5 格、抬到 6 格高(怪物 16 格內才會追)往下看
            if want.split(',').any(|x| x == "wall" || x == "flank") {
                let f = tf.forward();
                let (fx, fz) = if f.x.abs() > f.z.abs() { (f.x.signum() as i32, 0) } else { (0, f.z.signum() as i32) };
                let p = me.body.pos.map(|v| v.floor() as i32);
                let wall = want.split(',').any(|x| x == "wall");
                if wall {
                    for w in -4..=4 {
                        for y in 0..3 {
                            g.world.set(p[0] + fx * 4 - fz * w, p[1] + y, p[2] + fz * 4 + fx * w, block::STONE);
                        }
                    }
                }
                g.mobs.clear();
                let ks: Vec<usize> = (0..mobs::KINDS.len()).filter(|&k| mobs::KINDS[k].shoot == 0 && mobs::KINDS[k].boss.is_none()).take(3).collect();
                for (j, k) in ks.into_iter().enumerate() {
                    let side = (j as f32 - 1.0) * 0.9;
                    let (x, z) = (p[0] as f32 + 0.5 + fx as f32 * 7.5 - fz as f32 * side, p[2] as f32 + 0.5 + fz as f32 * 7.5 + fx as f32 * side);
                    g.herd().add(k, [x, p[1] as f32 + 0.2, z]);
                }
                // 包抄:改成在正上方 12 格往下看,三隻從哪個方向過來看得清楚
                let back = if wall { 5.0 } else { 0.0 };
                me.body.pos[0] -= fx as f32 * back;
                me.body.pos[2] -= fz as f32 * back;
                me.body.pos[1] += if wall { 6.0 } else { 12.0 };
                me.body.flying = true;
                me.body.g = 0.0;
            }
            // petplay:四隻收服的寵物在身邊(第一、二隻追著玩,第三隻跑過來蹭你,第四隻坐下),你在 6 格高往下看
            if want.split(',').any(|x| x == "petplay") {
                let p = me.body.pos;
                let f = tf.forward();
                let mut pen = g.pets.pen();
                pen.clear();
                for (j, s) in [0usize, 1, 2, 4].into_iter().enumerate() {
                    let a = j as f32 * 1.4 - 2.1;
                    let i = pen.add(s, [p[0] + f.x * 4.0 + a, p[1] + 0.3, p[2] + f.z * 4.0], false);
                    pen.list[i].aff = 80;
                }
                drop(pen);
                // 抬到 6 格高往下看,繞著你跑的也拍得到
                me.body.pos[1] += 6.0;
                me.body.flying = true;
                me.body.g = 0.0;
            }
            if want.contains("bag") || want.contains("chest") {
                inv.info = Some(6);
                set_open_demo(&mut inv, &mut cursor);
            }
            // job:職業頁;fac:選派系;pickjob:換職業
            // cook:料理頁(背包裡放一些作物);tree:品種圖(多發現幾種、選一個)
            if want.split(',').any(|x| x == "cook") {
                for (c, n) in [(0, 9), (1, 4), (2, 5), (3, 3), (4, 2), (6, 4)] {
                    inv.bag.give(farm::CROP_ITEM0 + c, n, 0);
                }
            }
            if want.split(',').any(|x| x == "bed") {
                inv.bag.s[0] = Slot::new(block::BED as Id, 1);
            }
            // pets:13 種排在前面(每幀擺回原位);petfeed:野生的狗、手上拿牠最愛的;eggs:三種蛋放在腳邊
            if want.split(',').any(|x| x == "pets") {
                let p = me.body.pos;
                let mut pen = g.pets.pen();
                pen.clear();
                // VOXEL_PET_ONLY=11,12:只放這幾種,近一點(看模型用)
                let only: Option<Vec<usize>> = std::env::var("VOXEL_PET_ONLY").ok().map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect());
                for s in (0..pets::PETS.len()).filter(|s| only.as_ref().is_none_or(|o| o.contains(s))) {
                    let i = pen.add(s, p, false);
                    if s % 4 == 3 {
                        pen.list[i].grown = 0.6;
                    }
                    pen.list[i].aff = (s as i32 * 9) % 100;
                }
            }
            // band:收服了哪幾種(VOXEL_BAND="位元 帶第幾格",預設 12 種都有),半夜就會出來;petpage 也看得到
            if want.split(',').any(|x| x == "band") {
                *g.band = band::Band::from_text(&std::env::var("VOXEL_BAND").unwrap_or("4095 5".into()));
            }
            if want.split(',').any(|x| x == "petpage") {
                g.pets.seen |= 0x0fff;
                g.wallet.coins = 23;
            }
            if want.split(',').any(|x| x == "petfeed") {
                let f = tf.forward();
                let p = me.body.pos;
                let mut pen = g.pets.pen();
                let i = pen.add(0, [p[0] + f.x * 3.0, p[1] + 0.5, p[2] + f.z * 3.0], true);
                pen.list[i].a = me.yaw;
                pen.list[i].still();
                drop(pen);
                inv.bag.s[0] = Slot::new(pets::PETS[0].food, 5);
                inv.bag.s[1] = Slot::new(pets::PETS[2].food, 5);
                inv.sel = 0;
            }
            if want.split(',').any(|x| x == "eggs") {
                let f = tf.forward();
                let p = me.body.pos.map(|v| v.floor() as i32);
                let (fx, fz) = (f.x.round() as i32, f.z.round() as i32);
                for (k, e) in [block::EGG, block::EGG + 1, block::EGG3].into_iter().enumerate() {
                    let k = k as i32 - 1;
                    let (x, z) = (p[0] + fx * 3 - fz * k, p[2] + fz * 3 + fx * k);
                    g.world.set(x, p[1], z, e);
                    g.world.set_farm_v(x, p[1], z, 0.3 + 0.3 * (k + 1) as f32);
                }
                inv.bag.s[0] = Slot::new(block::TORCH as Id, 4);
            }
            // gear:穿兩件、背包放三件不同稀有度;shop:市集(有錢、背包有作物和裝備)
            if want.split(',').any(|x| x == "gear" || x == "shop") {
                let r = gear::G24;
                let mk = |set, part, rar: u32, seed: u32| Slot { id: gear::id(set, part), n: 1, g: rar * r + seed };
                g.worn.s[0] = mk(1, 0, 2, 77);
                g.worn.s[3] = mk(5, 3, 3, 1234);
                g.worn.s[4] = mk(2, 4, 1, 9);
                g.worn.changed();
                g.worn.apply(&mut g.rpg);
                // tools:背包後面 12 格放四種職業道具的第 1、3、6 級(看圖示)
                if want.split(',').any(|x| x == "tools") {
                    for (i, (j, t)) in (0..4).flat_map(|j| [0, 2, 5].map(|t| (j, t))).enumerate() {
                        inv.bag.s[12 + i] = Slot::new(tools::id(j, t), 1);
                    }
                }
                inv.bag.s[7] = mk(0, 1, 0, 5);
                inv.bag.s[8] = mk(6, 2, 4, 4242);
                inv.bag.s[9] = mk(3, 4, 2, 31);
                for (c, n) in [(0, 9), (1, 4), (5, 3)] {
                    inv.bag.give(farm::CROP_ITEM0 + c, n, 0);
                }
                inv.info = Some(8);
                g.wallet.coins = 640;
                set_open_demo(&mut inv, &mut cursor);
                if want.split(',').any(|x| x == "shop") {
                    inv.page = jobs::Page::Shop;
                }
            }
            // talk:接了村長第一章、打了 2 隻;ach:一些進度和成就;menu:設定頁
            if want.split(',').any(|x| x == "talk") {
                g.quests.gift = true;
                // VOXEL_CH=0..6:第幾章的 Boss 打倒了、還沒交任務;6 是全部做完
                match std::env::var("VOXEL_CH").ok().and_then(|v| v.parse::<u32>().ok()) {
                    None => g.quests.list.push(village::Quest { id: "m0".into(), step: 0, n: 2 }),
                    Some(ch) => {
                        g.quests.ch = ch;
                        g.quests.list = if ch < village::MAIN as u32 { vec![village::Quest { id: format!("m{ch}"), step: 2, n: 0 }] } else { vec![] };
                    }
                }
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Talk(0);
            }
            // fisher:跟漁夫說話,魚釣夠了、銅錠也帶來了,可以升級釣竿
            if want.split(',').any(|x| x == "fisher") {
                g.quests.list.push(village::Quest { id: "f0".into(), step: 1, n: 0 });
                inv.bag.s[0] = Slot::new(items::ROD, 1);
                g.wallet.coins += 150;
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Talk(village::FISHER);
            }
            // lamp:手上拿著竹燈籠
            if want.split(',').any(|x| x == "lamp") {
                inv.bag.s[0] = Slot::new(block::TORCH as Id, 8);
                inv.sel = 0;
            }
            // left:右手拿刀、左手提竹燈籠;leftbag:再打開背包
            if want.split(',').any(|x| x == "left" || x == "leftbag") {
                g.worn.s[gear::LEFT] = Slot::new(block::TORCH as Id, 1);
                inv.bag.s[0] = Slot::new(gear::id(1, 3), 1);
                inv.bag.s[1] = Slot::new(block::LANTERN as Id, 5);
                inv.sel = 0;
                if want.split(',').any(|x| x == "leftbag") {
                    set_open_demo(&mut inv, &mut cursor);
                    inv.menu = Some(1);
                }
            }
            // nails:面前圍一圈結界(五根),右邊兩根連成線
            if want.split(',').any(|x| x == "nails") {
                let p = me.body.pos;
                let l = look[0].hypot(look[2]).max(1e-6);
                let (fx, fz) = (look[0] / l, look[2] / l);
                let ring = (0..5).map(|i| (i as f32 / 5.0 * std::f32::consts::TAU).sin_cos()).map(|(s, c)| (9.0 + c * 3.5, s * 3.5));
                for (f, r) in ring.chain([(4.0, 13.0), (9.0, 13.0)]) {
                    let (x, z) = ((p[0] + fx * f - fz * r).floor() as i32, (p[2] + fz * f + fx * r).floor() as i32);
                    let mut y = world::CH - 2;
                    while y > 0 && !block::solid(g.world.get(x, y, z)) {
                        y -= 1;
                    }
                    g.world.set(x, y + 1, z, block::NAIL);
                }
            }
            // fish:面前挖一個三格深的池子,手上拿釣竿、線已經拋出去;fishbite:魚正咬著
            if want.split(',').any(|x| x == "fish" || x == "fishbite") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                let l = look[0].hypot(look[2]).max(1e-6);
                let (fx, fz) = ((look[0] / l).round() as i32, (look[2] / l).round() as i32);
                for f in 2..=13 {
                    for r in -6..=6i32 {
                        let (x, z) = (p[0] + fx * f - fz * r, p[2] + fz * f + fx * r);
                        let edge = f == 2 || f == 13 || r.abs() == 6;
                        for y in p[1] - 5..p[1] + 6 {
                            let b = if y >= p[1] {
                                block::AIR
                            } else if edge || y == p[1] - 5 {
                                block::GRASS
                            } else if y == p[1] - 1 {
                                block::AIR
                            } else {
                                block::WATER
                            };
                            g.world.set(x, y, z, b);
                        }
                    }
                }
                let sel = inv.sel;
                inv.bag.s[sel] = Slot::new(items::ROD, 1);
                for k in 0..fish::FISH.len() as Id {
                    inv.bag.give(fish::FISH0 + k, 1 + k, 0);
                }
                inv.dirty = true;
            }
            // shrine:面前和左右遠一點各擺一座祠;shrines:再打開面前那座的清單
            if want.split(',').any(|x| x == "shrine" || x == "shrines") {
                let p = me.body.pos;
                let f = [look[0] / look[0].hypot(look[2]).max(1e-6), look[2] / look[0].hypot(look[2]).max(1e-6)];
                let spots = [(f[0] * 4.0, f[1] * 4.0), (60.0, -20.0), (-45.0, 70.0)];
                let mut first = None;
                for (dx, dz) in spots {
                    let (x, z) = ((p[0] + dx).floor() as i32, (p[2] + dz).floor() as i32);
                    let mut y = world::CH - 2;
                    while y > 0 && !block::solid(g.world.get(x, y, z)) {
                        y -= 1;
                    }
                    if g.world.set(x, y + 1, z, block::SHRINE) {
                        first.get_or_insert([x, y + 1, z]);
                    }
                }
                let ev = std::mem::take(&mut g.world.shrine_ev);
                let tg = g.terrain.0.clone();
                if shrine::note(&mut g.story.shrines, &ev, tg.nameless().stone(), |x, z| tg.region_at_world(x, z) as usize) {
                    g.story.ver += 1;
                    let _ = save::save_text(&g.saves.dir, "shrines.txt", &shrine::to_text(&g.story.shrines));
                }
                if let Some(at) = first
                    && want.split(',').any(|x| x == "shrines")
                {
                    set_open_demo(&mut inv, &mut cursor);
                    inv.page = jobs::Page::Shrine(at);
                }
            }
            // flags:插幾支旗子(近的、遠的);map:再打開大地圖
            if want.split(',').any(|x| x == "flags" || x == "map") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                for (dx, dz) in [(12, -14), (-90, 40), (60, 300)] {
                    let r = g.terrain.0.region_at_world(p[0] + dx, p[2] + dz) as usize;
                    marks::add(&mut g.atlas.marks, p[0] + dx, p[2] + dz, r);
                }
                if want.split(',').any(|x| x == "map") {
                    atlas::open(&mut inv, &mut g, &me, &mut cursor);
                    g.atlas.sel = Some(atlas::Pick::Flag(0));
                }
            }
            // gift:第一次跟村長說話(身世和見面禮);craft:合成分頁
            if want.split(',').any(|x| x == "gift") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Talk(0);
            }
            if want.split(',').any(|x| x == "craft") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Craft;
                // VOXEL_TAB:第幾類
                inv.craft_tab = std::env::var("VOXEL_TAB").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            }
            // gear:穿上第 VOXEL_WING 級翅膀(預設 4)和第 VOXEL_SET 套整套(預設 5 熔岩)
            if want.split(',').any(|x| x == "gear" || x == "fly") {
                let t: Id = std::env::var("VOXEL_WING").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
                let set: usize = std::env::var("VOXEL_SET").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
                g.worn.s[gear::BACK] = Slot::new(wings::WING0 + t, 1);
                if set < gear::SETS.len() {
                    for k in 0..4 {
                        g.worn.s[k] = Slot::new(gear::id(set, k), 1);
                    }
                    g.worn.s[4] = Slot::new(gear::id(set, 4), 1);
                    g.worn.s[5] = Slot::new(gear::id(set, 4), 1);
                }
                // 職業道具:現在職業的第 VOXEL_TOOL 級(預設 4 熔岩)
                if let Some(j) = g.rpg.job {
                    let t: usize = std::env::var("VOXEL_TOOL").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
                    g.worn.s[gear::TOOL] = Slot::new(tools::id(j, t.min(tools::TIERS.len() - 1)), 1);
                }
                g.worn.changed();
                g.worn.apply(&mut g.rpg);
                // tools:背包後面 12 格放四種職業道具的第 1、3、6 級(看圖示)
                if want.split(',').any(|x| x == "tools") {
                    for (i, (j, t)) in (0..4).flat_map(|j| [0, 2, 5].map(|t| (j, t))).enumerate() {
                        inv.bag.s[12 + i] = Slot::new(tools::id(j, t), 1);
                    }
                }
            }
            // VOXEL_MENU=i:點開背包第 i 格的選單;VOXEL_EQ=k:點開身上第 k 格(拍彈出來的選單)
            if let Some(i) = std::env::var("VOXEL_MENU").ok().and_then(|s| s.parse::<usize>().ok()) {
                inv.menu = Some(i);
                inv.info = Some(i);
                inv.dirty = true;
            }
            if let Some(k) = std::env::var("VOXEL_EQ").ok().and_then(|s| s.parse::<usize>().ok()) {
                inv.eq_sel = Some(k);
                inv.dirty = true;
            }
            // snowy:腳下附近鋪成雪地(拍很亮的地方面板變灰)
            if want.split(',').any(|x| x == "snowy") {
                let p = me.body.pos.map(|v| v.floor() as i32);
                for dz in -14..=14 {
                    for dx in -14..=14 {
                        let (x, z) = (p[0] + dx, p[2] + dz);
                        let mut y = world::CH - 1;
                        while y > 0 && !block::solid(g.world.get(x, y, z)) {
                            y -= 1;
                        }
                        g.world.set(x, y, z, block::SNOWB);
                    }
                }
            }
            // fly:用翅膀飛起來(第三人稱)
            if want.split(',').any(|x| x == "fly") {
                me.body.flying = true;
                me.body.g = 0.0;
                me.body.pos[1] += 3.0;
            }
            if want.split(',').any(|x| x == "talk1") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Talk(1);
            }
            if want.split(',').any(|x| x == "ach") {
                for e in [prog::Ev::Kill(4), prog::Ev::Kill(5), prog::Ev::Harv, prog::Ev::Reg(0), prog::Ev::Reg(1), prog::Ev::Sold(320), prog::Ev::Boss(0)] {
                    g.prog.note(e);
                }
                let c = prog_ctx(&g);
                let day = g.clock.day;
                g.prog.check(&c, day);
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Prog;
            }
            if want.split(',').any(|x| x == "menu") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Menu;
            }
            if want.split(',').any(|x| x == "keys") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Keys;
                inv.key_wait = Some(bind::Act::Use);
            }
            if want.split(',').any(|x| x == "net" || x == "room") {
                if want.split(',').any(|x| x == "room") {
                    let mut n = std::mem::take(&mut *g.net);
                    n.open_room(&mut g);
                    n.invite();
                    *g.net = n;
                }
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Net;
            }
            // typing:正在打自己的名字(有遊戲字型沒有的字、emoji、組到一半的注音)
            if want.split(',').any(|x| x == "typing") {
                set_open_demo(&mut inv, &mut cursor);
                inv.page = jobs::Page::Net;
                g.net.typing = Some(mp::Typing::Name("欸囧鈺😀🦊".into()));
                inv.pre = "ㄋㄧˇ".into();
            }
            // chat:正在聊天
            if want.split(',').any(|x| x == "chat") {
                g.net.typing = Some(mp::Typing::Chat("欸你好😀👍🏽👨‍👩‍👧❤️🇹🇼囧".into()));
                inv.pre = "ㄇㄚ".into();
            }
            if want.split(',').any(|x| x == "big") {
                inv.notes.clear();
            }
            if want.split(',').any(|x| x == "tree") {
                g.farm.discovered |= (1 << 8) | (1 << 9) | (1 << 12) | (1 << 16) | (1 << 21);
                inv.tree_sel = Some(9);
            }
            if want.split(',').any(|x| x == "fishdex") {
                g.prog.fish = [12, 5, 0, 3, 0, 1, 0, 2, 1, 4, 0, 1, 0];
            }
            for (w, page) in [
                ("job", jobs::Page::Job),
                ("fac", jobs::Page::PickFac),
                ("pickjob", jobs::Page::PickJob),
                ("cook", jobs::Page::Cook),
                ("tree", jobs::Page::Tree),
                ("fishdex", jobs::Page::Fish),
                ("petpage", jobs::Page::Pets),
            ] {
                if want.split(',').any(|x| x == w) {
                    jobs::open_page(&mut inv, &mut cursor, page);
                }
            }
            // VOXEL_CAST=0 或 1:這時候放一招(Z 或 V)
            if let Some(i) = std::env::var("VOXEL_CAST").ok().and_then(|s| s.parse::<usize>().ok()) {
                let look = tf.forward().to_array();
                jobs::cast_now(&mut g, &mut inv, &mut me, look, i.min(1));
            }
        }
        // lot:飄在村子的一棟房子旁邊或裡面。VOXEL_LOT=第幾棟,x,y,z,往 x 看,往 z 看,仰角,門開不開(都是那棟自己的座標;門開 1 就把那一棟的門都打開)
        if !*posed
            && want.split(',').any(|x| x == "lot")
            && let Ok(v) = std::env::var("VOXEL_LOT")
        {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if let (&[n, x, y, z, dx, dz, pitch, open], Some(lot)) = (v.as_slice(), v.first().and_then(|&n| g.story.homes.get(n as usize)).copied()) {
                let at = |x: i32, z: i32| lot.at(x, 0, z);
                let (o, ex, ez) = (at(0, 0), at(1, 0), at(0, 1));
                let turn = |x: f32, z: f32| [(ex[0] - o[0]) as f32 * x + (ez[0] - o[0]) as f32 * z, (ex[2] - o[2]) as f32 * x + (ez[2] - o[2]) as f32 * z];
                let (p, d) = (turn(x, z), turn(dx, dz));
                me.body.pos = [o[0] as f32 + 0.5 + p[0], lot.y as f32 + y, o[2] as f32 + 0.5 + p[1]];
                (me.yaw, me.pitch) = ((-d[0]).atan2(-d[1]), pitch);
                me.body.flying = true;
                me.body.g = 0.0;
                if (-1..=1).all(|k| (-1..=1).all(|j| g.world.loaded(o[0] + k * 16, o[2] + j * 16))) {
                    *posed = true;
                    let doors: Vec<[i32; 3]> = build::builds()[lot.k].cells.iter().filter(|c| block::is_door(c.3)).map(|c| lot.at(c.0, c.1, c.2)).collect();
                    for c in doors.iter().filter(|_| open > 0.0) {
                        edit::set_door(&mut g.world, *c, true);
                    }
                    println!("第 {n} 棟 {lot:?},站在 {:?},門 {doors:?}", me.body.pos);
                }
            }
            return;
        }
        // square:飄在離出生點第幾近的村子裡(0 = 出生點;還沒蓋的先飛過去等它蓋)。VOXEL_SQUARE=第幾個,x,y,z,往 x 看,往 z 看,仰角(村子自己的座標,z 往大門;y 從廣場的地面算)
        if !*posed
            && want.split(',').any(|x| x == "square")
            && let Ok(v) = std::env::var("VOXEL_SQUARE")
        {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let seed = g.terrain.0.seed;
            let far = crate::sites::near(seed, &g.story.plan, 0.0, 0.0, 1500.0);
            let site = v.first().and_then(|&n| (n as usize).checked_sub(1)).and_then(|n| far.iter().filter(|s| s.kind == crate::sites::Kind::Village).nth(n));
            let [sx, sz] = site.map_or([0, 0], |s| [s.x, s.z]);
            let hit = g.story.squares.iter().find(|q| q.x == sx && q.z == sz).copied();
            if hit.is_none() {
                me.body.pos = [sx as f32 + 0.5, 60.0, sz as f32 + 0.5];
                me.body.flying = true;
            }
            if let (&[n, x, y, z, dx, dz, pitch], Some(q)) = (v.as_slice(), hit) {
                let (o, ex) = (q.at(0, 0), q.at(1, 0));
                let (c, s) = ((ex[0] - o[0]) as f32, (ex[1] - o[1]) as f32);
                let turn = |x: f32, z: f32| [c * x - s * z, s * x + c * z];
                let (p, d) = (turn(x, z), turn(dx, dz));
                me.body.pos = [o[0] as f32 + 0.5 + p[0], q.y as f32 + y, o[1] as f32 + 0.5 + p[1]];
                (me.yaw, me.pitch) = ((-d[0]).atan2(-d[1]), pitch);
                me.body.flying = true;
                me.body.g = 0.0;
                *posed = true;
                println!("第 {n} 個廣場 {q:?},站在 {:?}", me.body.pos);
            }
            return;
        }
        // folk:VOXEL_FOLK=編號,要不要打開對話(0/1),從哪邊看(度,0 正面、180 背後),離幾格:跟著這個住戶看
        if want.split(',').any(|x| x == "folk")
            && let Ok(v) = std::env::var("VOXEL_FOLK")
        {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if let Some(d) = v.first().and_then(|&id| g.folks.get(id as usize)).cloned() {
                let far = v.get(3).copied().unwrap_or(2.6);
                let a = d.a + v.get(2).copied().unwrap_or(0.0).to_radians();
                me.body.pos = [d.p[0] + a.sin() * far, d.p[1] + if d.sit { 0.6 } else { 0.1 }, d.p[2] + a.cos() * far];
                (me.yaw, me.pitch) = (a, -0.18);
                me.body.flying = true;
                me.body.g = 0.0;
                if !*posed {
                    *posed = true;
                    println!("住戶 {d:?}");
                    if v.get(1).is_some_and(|&t| t > 0.0) {
                        set_open_demo(&mut inv, &mut cursor);
                        inv.page = jobs::Page::Talk(folk::DWELL0 + d.id);
                    }
                    return;
                }
            }
        }
        // yomi:站在黃泉的祭壇旁邊,手上拿召喚石、背包有緋緋色金刀;yomiboss:從大廳邊看餓者髑髏,地上一半是還沒刺出來的骨刺;yomigate:站在坡道入口的鳥居前面
        if !*posed
            && let Some(gate) = want.split(',').find_map(|x| ["yomi", "yomigate", "yomiboss"].iter().position(|&k| k == x))
            && let Some(q) = g.terrain.0.yomi()
        {
            let (cp, hall, posts) = (q.cp, q.hall, q.gate.0);
            let (bx, bz) = ((cp.0 * CW) as f32, (cp.1 * CW) as f32);
            if gate == 1 {
                let (gx, gz) = ((posts[0].0 + posts[1].0) as f32 / 2.0 + 0.5, (posts[0].1 + posts[1].1) as f32 / 2.0 + 0.5);
                // 坡道從鳥居往一邊下去:站在另一邊看過去
                let first = q.path.iter().max_by_key(|p| p.1).copied().unwrap();
                let (dx, dz) = (first.0 as f32 + 0.5 - gx, first.2 as f32 + 0.5 - gz);
                let l = dx.hypot(dz).max(0.1);
                let (px, pz) = (bx + gx - dx / l * 11.0, bz + gz - dz / l * 11.0);
                let h = g.terrain.0.height_g(px.floor() as i32 + terrain::OFF, pz.floor() as i32 + terrain::OFF);
                me.body.pos = [px, h as f32 + 4.0, pz];
                me.body.flying = true;
                (me.yaw, me.pitch) = ((-dx).atan2(-dz), -0.3);
            } else {
                me.body.pos = [hall[0] as f32 + 0.5, terrain::YOMI_Y as f32 + 1.0, hall[1] as f32 + if gate == 2 { 11.5 } else { 4.5 }];
                (me.yaw, me.pitch) = (0.0, if gate == 2 { 0.12 } else { 0.05 });
            }
            me.body.g = 0.0;
            if (-1..=1).all(|k| (-1..=1).all(|j| g.world.loaded(me.body.pos[0] as i32 + k * 16, me.body.pos[2] as i32 + j * 16))) {
                *posed = true;
                println!("黃泉 {hall:?},坡道 {cp:?},站在 {:?}", me.body.pos);
                let sel = inv.sel;
                inv.bag.s[sel] = Slot::new(items::BOSS0 + 5, 1);
                inv.bag.s[(sel + 1) % 6] = Slot::new(124, 1);
                if gate == 2 {
                    let (x, y, z) = (hall[0] as f32 + 0.5, terrain::YOMI_Y as f32 + 1.0, hall[1] as f32 + 0.5);
                    let g_yomi = arena::yomi(&g.terrain.0);
                    let mut herd = g.herd();
                    let i = herd.add(mobs::Mobs::boss_kind(5), [x + 2.5, y, z - 4.0]);
                    let m = &mut herd.list[i];
                    (m.ck, m.sc, m.home) = (999.0, 999.0, g_yomi);
                    for (k, (dx, dz)) in [(-2.5, 4.5), (-4.5, 6.0), (-0.5, 6.5), (-6.0, 3.0)].into_iter().enumerate() {
                        let mut a = mobs::Arrow::new([x + dx, y + 0.02, z + dz], [0.0; 3], 999.0, 0);
                        (a.mob, a.k) = (true, 6 + (k as u8 & 1));
                        herd.arrows.push(mobs::Held::New(a));
                    }
                }
            }
            return;
        }
        // lake:站在離出生點最近的地底湖岸邊,四周點上火把、線拋在水上;hole:站在最近的洞口外面;cave:站在那個洞口下面的洞穴裡,旁邊點火把。區塊還沒載入就先過去等
        if !*posed
            && let Some(cave) = want.split(',').find_map(|x| ["hole", "cave", "lake"].iter().position(|&k| k == x))
        {
            if cave == 2
                && let Some(l) = g.terrain.0.lakes(0, 0, 600).first().copied()
            {
                // 從湖的東邊往中間找第一格水,站在它外面
                let y = l.level;
                me.body.pos = [l.x as f32 + 0.5, y as f32 + 1.0, l.z as f32 + 0.5];
                me.body.g = 0.0;
                if (-1..=1).all(|k| (-1..=1).all(|j| g.world.loaded(l.x + k * 16, l.z + j * 16))) {
                    *posed = true;
                    let r = (0..20).rev().find(|&r| g.world.get(l.x + r, y, l.z) == block::WATER).unwrap_or(0);
                    me.body.pos = [(l.x + r) as f32 + 1.9, y as f32 + 1.0, l.z as f32 + 0.5];
                    (me.yaw, me.pitch) = (std::f32::consts::FRAC_PI_2, -0.12);
                    println!("地底湖 {l:?},站在 {:?}", me.body.pos);
                    for k in 0..16 {
                        let a = k as f32 / 16.0 * std::f32::consts::TAU;
                        let (dx, dz) = (a.cos(), a.sin());
                        let edge = (0..20).rev().find(|&d| g.world.get(l.x + (dx * d as f32) as i32, y, l.z + (dz * d as f32) as i32) == block::WATER).unwrap_or(0) as f32 + 1.6;
                        let c = [l.x + (dx * edge) as i32, y + 1, l.z + (dz * edge) as i32];
                        if k % 2 == 0 && g.world.get(c[0], c[1], c[2]) == block::AIR && block::solid(g.world.get(c[0], y, c[2])) {
                            g.world.set(c[0], c[1], c[2], block::TORCH);
                        }
                    }
                    let sel = inv.sel;
                    inv.bag.s[sel] = Slot::new(items::ROD + 3, 1);
                    for k in 9..fish::FISH.len() as Id {
                        inv.bag.give(fish::FISH0 + k, 1, 0);
                    }
                    for k in 0..fish::BAITS.len() as Id {
                        inv.bag.give(items::BAIT0 + k, 5, 0);
                    }
                }
                return;
            }
            let far = |c: &ChunkPos| c.0 * c.0 + c.1 * c.1;
            let cp = (-40..=40).flat_map(|z| (-40..=40).map(move |x| (x, z))).filter(|&c| g.terrain.0.hole(c).is_some()).min_by_key(far);
            if let Some(cp) = cp
                && let Some(cells) = g.terrain.0.hole(cp)
            {
                let end = if cave == 1 { cells.iter().min_by_key(|p| p.1) } else { cells.iter().max_by_key(|p| p.1) };
                let &(x, y, z) = end.unwrap();
                let (bx, bz) = ((cp.0 * CW + x) as f32 + 0.5, (cp.1 * CW + z) as f32 + 0.5);
                me.body.pos = [bx, y as f32, bz];
                if cave == 0 {
                    // 往外退幾步、飛高一點,回頭往下看洞口
                    let (dx, dz) = (x as f32 - 7.5, z as f32 - 7.5);
                    let l = dx.hypot(dz).max(1.0);
                    let (px, pz) = (bx + dx / l * 4.0, bz + dz / l * 4.0);
                    let h = g.terrain.0.height_g(px.floor() as i32 + terrain::OFF, pz.floor() as i32 + terrain::OFF);
                    me.body.pos = [px, h as f32 + 6.0, pz];
                    me.body.flying = true;
                    (me.yaw, me.pitch) = (dx.atan2(dz), -0.6);
                }
                me.body.g = 0.0;
                if g.world.chunks.contains_key(&cp) {
                    *posed = true;
                    println!("洞口區塊 {cp:?},站在 {:?}", me.body.pos);
                    if cave == 1 {
                        g.world.set(cp.0 * CW + x, y, cp.1 * CW + z + 1, block::TORCH);
                    }
                }
            }
        }
        // lake:走到岸邊以後線一直在面前 6 格的水上
        if *posed && fishing.line.is_none() && want.split(',').any(|x| x == "lake") {
            let p = me.body.pos;
            fishing.line = Some(fish::Line::still([p[0] - 6.0, p[1].floor() - 1.0 + mesh::WATER_Y, p[2]], false));
        }
        // 線在面前 6 格的水上:fish 只放一次(20 秒後才會上鉤),fishbite 每幀都放回去,一直咬著
        let bite = want.split(',').any(|x| x == "fishbite");
        if bite || (!*posed && want.split(',').any(|x| x == "fish")) {
            *posed = true;
            let p = me.body.pos;
            let l = look[0].hypot(look[2]).max(1e-6);
            let at = [p[0] + look[0] / l * 6.0, p[1].floor() - 2.0 + mesh::WATER_Y, p[2] + look[2] / l * 6.0];
            fishing.line = Some(fish::Line::still(at, bite));
        }
        if want.contains("mine")
            && let Some(h) = &hit
        {
            g.mining.at = Some((h.block, 0.55));
        }
        // mobs:九種怪物排成半圈站在前面(每幀擺回原位、不會曬傷),幾隻掉了血、一隻剛被打
        if want.contains("mobs") {
            // VOXEL_MOBS_SHIFT:整排往旁邊轉幾格,看畫面外的那幾隻
            let shift: f32 = std::env::var("VOXEL_MOBS_SHIFT").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let base = me.yaw + std::f32::consts::PI + shift * 0.26;
            let p = me.body.pos;
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
            while herd.list.len() < 9 {
                let k = herd.list.len();
                herd.add(k, p);
            }
            for (k, m) in herd.list.iter_mut().enumerate() {
                let a = base + (k as f32 - 4.0) * 0.26;
                let d = 7.0;
                let (x, z) = (p[0] + a.sin() * d, p[2] + a.cos() * d);
                let (cx, cz) = (x.floor() as i32, z.floor() as i32);
                let mut y = world::CH - 1;
                while y > 0 && (!block::solid(world.get(cx, y, cz)) || block::leafy(world.get(cx, y, cz)) || block::trunk(world.get(cx, y, cz))) {
                    y -= 1;
                }
                (m.x, m.y, m.z, m.vy, m.bn) = (x, y as f32 + 1.0, z, 0.0, 0.0);
                m.hp = if k % 3 == 1 { m.kind().hp / 2 } else { m.kind().hp };
                m.ht = if k == 4 { 0.2 } else { 0.0 };
                m.moving = k % 2 == 0;
                m.ws += 0.05;
            }
        }
        // shots:輪入道的火輪(下排,往旁邊滾)和土蜘蛛的蛛絲(上排)擺在前面,每幀放回原位
        if want.split(',').any(|x| x == "shots") {
            let base = me.yaw + std::f32::consts::PI;
            let p = me.body.pos;
            let Game { mobs, mob_q, arrow_q, ally_q, .. } = &mut g;
            let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
            while herd.arrows.len() < 6 {
                let mut a = mobs::Arrow::new(p, [0.0; 3], 999.0, 0);
                a.mob = true;
                a.k = if herd.arrows.len() < 3 { 4 } else { 3 };
                herd.arrows.push(mobs::Held::New(a));
            }
            for (i, a) in herd.arrows.iter_mut().enumerate() {
                let o = (i % 3) as f32 - 1.0;
                let (d, ang) = (4.5, base + o * 0.35);
                (a.x, a.z) = (p[0] + ang.sin() * d, p[2] + ang.cos() * d);
                a.y = if a.k == 4 { p[1] + 0.45 } else { p[1] + 1.8 };
                // 火輪往旁邊滾(看得到整個環),蛛絲朝你飛
                (a.vx, a.vy, a.vz) = if a.k == 4 { (ang.cos() * 0.01, 0.0, -ang.sin() * 0.01) } else { (-ang.sin() * 0.01, 0.0, -ang.cos() * 0.01) };
                a.life = 999.0;
            }
        }
        // poses:四隻同一種怪物(VOXEL_POSE_K,預設 0)排一排:走路、出手、剛被打、截圖前 0.45 秒打倒(倒下中)
        if want.split(',').any(|x| x == "poses") {
            let k = std::env::var("VOXEL_POSE_K").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(mobs::KINDS.len() - 1);
            let base = me.yaw + std::f32::consts::PI;
            let p = me.body.pos;
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            let mut herd = mobs::herd(mobs, mob_q, arrow_q, ally_q);
            // VOXEL_POSE_KS=6,5,4,3:改成這幾種排一排站著(拍跟參考圖的對照)
            let ks: Option<Vec<usize>> = std::env::var("VOXEL_POSE_KS")
                .ok()
                .map(|v| v.split(',').filter_map(|x| x.trim().parse::<usize>().ok()).map(|x| x.min(mobs::KINDS.len() - 1)).collect());
            let n = ks.as_ref().map_or(4, |v| v.len());
            while !*posed && herd.list.len() < n {
                herd.add(ks.as_ref().map_or(k, |v| v[herd.list.len()]), p);
            }
            let sxm = ks.as_ref().map_or(mobs::KINDS[k].sx, |v| v.iter().map(|&i| mobs::KINDS[i].sx).fold(0.0, f32::max));
            let d: f32 = std::env::var("VOXEL_POSE_D").ok().and_then(|v| v.parse().ok()).unwrap_or(4.5);
            for (j, m) in herd.list.iter_mut().enumerate() {
                let a = base + (j as f32 - (n as f32 - 1.0) / 2.0) * 1.6 * sxm.max(1.0) * 1.2 / d;
                let (x, z) = (p[0] + a.sin() * d, p[2] + a.cos() * d);
                let (cx, cz) = (x.floor() as i32, z.floor() as i32);
                // 在地底就從頭上幾格開始找地板
                let mut y = if p[1] < 0.0 { p[1] as i32 + 2 } else { world::CH - 1 };
                while y > world::Y0 && !block::solid(world.get(cx, y, cz)) {
                    y -= 1;
                }
                (m.x, m.y, m.z, m.vy, m.bn, m.kx, m.kz) = (x, y as f32 + 1.0, z, 0.0, 0.0, 0.0, 0.0);
                m.ck = 99.0;
                m.sc = 99.0;
                m.moving = j == 0 && ks.is_none();
                m.ws += 0.05;
                if ks.is_some() {
                    (m.at, m.ht) = (0.0, 0.0);
                    continue;
                }
                // VOXEL_POSE_LOOP:出手、被打每秒重來一次(做動圖);平常停在中間
                let lp = std::env::var_os("VOXEL_POSE_LOOP").is_some();
                m.at = match (j, lp) {
                    (1, false) => 0.175,
                    (1, true) => (0.35 - t % 1.0).max(0.0),
                    _ => 0.0,
                };
                m.ht = match (j, lp) {
                    (2, false) => 0.2,
                    (2, true) => (0.25 - t % 1.0).max(0.0),
                    _ => 0.0,
                };
            }
            let kill_at: f32 = std::env::var("VOXEL_POSE_KILL").ok().and_then(|v| v.parse().ok()).unwrap_or(at - 0.45);
            if !*posed && ks.is_none() && t > kill_at && herd.list.len() >= 4 {
                herd.list[3].hp = 0;
                herd.kill(3);
                *posed = true;
            }
        }
        // crowd:八個一起玩的人排一排(衣服八種顏色),各做一種動作:走路、站著、拿東西、拿東西走、抬頭低頭轉身、飛、被打、轉一圈
        // wings:六個一起玩的人飛在前面,背對你,翅膀從雛翼排到寒冰之翼(穿那一區的盔甲,雛翼穿鐵)
        if want.split(',').any(|x| x == "wings") {
            let (c, _fwd, right, yaw) = *crowd.get_or_insert_with(|| {
                let f = Vec3::new(-me.yaw.sin(), 0.0, -me.yaw.cos());
                let r = Vec3::new(me.yaw.cos(), 0.0, -me.yaw.sin());
                let p = Vec3::from_array(me.body.pos);
                let mut at = p + f * 10.0;
                let (x, z) = (at.x.floor() as i32, at.z.floor() as i32);
                let mut y = world::CH as i32 - 1;
                while y > 0 && g.world.get(x, y, z) == block::AIR {
                    y -= 1;
                }
                at.y = y as f32 + 4.0;
                (at, f, r, me.yaw)
            });
            if g.player_q.is_empty() {
                for k in 0..6u32 {
                    let at = c + right * (k as f32 - 2.5) * 1.9;
                    commands.spawn((Transform::from_translation(at), Visibility::Hidden, mp::Other::new(100 + k, wings::TIERS[k as usize].n, k as usize, at.to_array())));
                }
            }
            let turn: f32 = std::env::var("VOXEL_TURN").ok().and_then(|s| s.parse().ok()).unwrap_or(0.5);
            for (_, mut o) in g.player_q.iter_mut() {
                let k = o.id.wrapping_sub(100) as usize;
                let home = c + right * (k as f32 - 2.5) * 1.9 + Vec3::Y * (t * 1.5 + k as f32).sin() * 0.15;
                let side = if k < 3 { -turn } else { turn };
                o.steer(home.to_array(), yaw + std::f32::consts::PI + side, 0.0);
                o.fly = true;
                let a = [0u16, 2, 3, 4, 5, 6][k.min(5)] + 1;
                o.lk = (k as u16 + 1) | (a << 4) | (a << 8) | (a << 12);
            }
        }
        // acts:一排玩家各做一個動作。VOXEL_ACTS=動作(gesture::code):手上的東西,…
        if want.split(',').any(|x| x == "acts") {
            let v = std::env::var("VOXEL_ACTS").unwrap_or_else(|_| "1:110,2:100,4:165,5:0,6:0,7:0,16:120,20:0".into());
            let list: Vec<(u8, Id)> = v.split(',').filter_map(|x| x.split_once(':')).filter_map(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).collect();
            let (c, _, right, yaw) = *crowd.get_or_insert_with(|| {
                let f = Vec3::new(-me.yaw.sin(), 0.0, -me.yaw.cos());
                let p = Vec3::from_array(me.body.pos);
                (Vec3::new(p.x, p.y.floor(), p.z) + f * 5.5, f, Vec3::new(me.yaw.cos(), 0.0, -me.yaw.sin()), me.yaw)
            });
            let at = |k: usize| c + right * (k as f32 - (list.len() as f32 - 1.0) / 2.0) * 1.5;
            if g.player_q.is_empty() {
                for k in 0..list.len() {
                    commands.spawn((Transform::from_translation(at(k)), Visibility::Hidden, mp::Other::new(100 + k as u32, "", k, at(k).to_array())));
                }
            }
            for (_, mut o) in g.player_q.iter_mut() {
                let k = o.id.wrapping_sub(100) as usize;
                let Some(&(a, held)) = list.get(k) else { continue };
                o.steer(at(k).to_array(), yaw + 0.5, 0.0);
                // 技能一秒多放一次
                (o.act, o.held) = (if a >= crate::gesture::CAST0 && t % 1.3 > 0.45 { 0 } else { a }, held);
            }
        }
        if want.split(',').any(|x| x == "crowd") {
            let (c, fwd, right, yaw) = *crowd.get_or_insert_with(|| {
                let f = Vec3::new(-me.yaw.sin(), 0.0, -me.yaw.cos());
                let r = Vec3::new(me.yaw.cos(), 0.0, -me.yaw.sin());
                let p = Vec3::from_array(me.body.pos);
                (Vec3::new(p.x, p.y.floor(), p.z) + f * 8.5, f, r, me.yaw)
            });
            if g.player_q.is_empty() {
                for k in 0..8u32 {
                    let at = c + right * (k as f32 - 3.5) * 1.3;
                    commands.spawn((Transform::from_translation(at), Visibility::Hidden, mp::Other::new(100 + k, &format!("玩家{}", k + 1), k as usize, at.to_array())));
                }
            }
            use std::f32::consts::PI;
            for (_, mut o) in g.player_q.iter_mut() {
                let k = o.id.wrapping_sub(100) as usize;
                let home = c + right * (k as f32 - 3.5) * 1.3;
                let walk = matches!(k, 0 | 3);
                let w = (t * 2.2 + k as f32).sin();
                let to = if walk { home + fwd * w * 1.2 } else if k == 5 { home + Vec3::Y * 1.2 } else { home };
                let toward = if walk && (t * 2.2 + k as f32).cos() > 0.0 { yaw + PI } else { yaw };
                let (a, b) = match k {
                    4 => (yaw + (t * 0.7).sin() * 0.7, (t * 1.3).sin() * 0.9),
                    7 => (yaw + t * 0.9, 0.0),
                    _ => (toward, -0.15),
                };
                o.steer(to.to_array(), a, b);
                o.held = if matches!(k, 2 | 3) { block::PLANK as Id } else { 0 };
                o.fly = k == 5;
                if k == 6 {
                    o.ht = (0.25 - t % 1.5).max(0.0);
                }
            }
        }
        // boss:第一個地區的 Boss 站在前面,掉了一半血
        if want.split(',').any(|x| x == "boss" || x == "roar") && g.herd().boss_near(me.body.pos, 48.0).is_none() {
            let p = me.body.pos;
            let a = me.yaw + std::f32::consts::PI;
            // VOXEL_BOSS_I=0..4:換成第幾個地區的 Boss(拍對照圖用);VOXEL_BOSS_ROUND=1..5:強化的第幾輪
            let num = |k| std::env::var(k).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
            let (k, round) = (mobs::Mobs::boss_kind(num("VOXEL_BOSS_I")), num("VOXEL_BOSS_ROUND") as u8);
            let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
            let mut mobs = mobs::herd(mobs, mob_q, arrow_q, ally_q);
            let d = 8.0;
            let (x, z) = (p[0] + a.sin() * d, p[2] + a.cos() * d);
            let (cx, cz) = (x.floor() as i32, z.floor() as i32);
            let mut y = world::CH - 1;
            while y > 0 && (!block::solid(world.get(cx, y, cz)) || block::leafy(world.get(cx, y, cz)) || block::trunk(world.get(cx, y, cz))) {
                y -= 1;
            }
            mobs.add(k, [x, y as f32 + 1.0, z]);
            if let Some(m) = mobs.list.last_mut() {
                m.strengthen(round);
                m.hp = m.mx / 2;
                if !want.split(',').any(|x| x == "roar") {
                    m.ck = 99.0;
                }
            }
        }
        // roar:Boss 站在前面,剛好一半血;連拍一開始再打一下,看牠吼、換招
        if want.split(',').any(|x| x == "roar") && t > at + 0.3 && !*posed {
            if let Some(m) = g.herd().list.iter_mut().find(|m| m.kind().boss.is_some()) {
                m.hp = m.mx / 2 - 1;
                *posed = true;
            }
        }
        if want.split(',').any(|x| x == "petplay") && t > at - 0.5 && !*posed {
            let mut pen = g.pets.pen();
            if pen.list.len() >= 3 {
                pen.list[0].act(2, 0.0);
                pen.list[1].act(2, std::f32::consts::PI);
                pen.list[2].act(1, 0.0);
                *posed = true;
            }
        }
        if want.split(',').any(|x| x == "pets") && t <= at {
            let base = me.yaw + std::f32::consts::PI;
            let p = me.body.pos;
            let Game { pets, world, .. } = &mut g;
            let mut pen = pets.pen();
            let few = std::env::var("VOXEL_PET_ONLY").is_ok();
            let list_n = pen.list.len();
            for (k, q) in pen.list.iter_mut().enumerate() {
                let (row, col, n) = if few { (0, k, list_n) } else if k < 7 { (0, k, 7) } else { (1, k - 7, 6) };
                let a = base + (col as f32 - (n - 1) as f32 / 2.0) * if few { 0.45 } else if row == 0 { 0.3 } else { 0.26 };
                let d = if few { 3.6 } else if row == 0 { 4.5 } else { 7.5 };
                let (x, z) = (p[0] + a.sin() * d, p[2] + a.cos() * d);
                let y = (p[1].floor() as i32..world::CH).find(|&y| !block::solid(world.get(x.floor() as i32, y, z.floor() as i32))).unwrap_or(0);
                (q.x, q.y, q.z) = (x, y as f32 + pets::PETS[q.s].fly * 0.6, z);
                (q.hx, q.hy, q.hz) = (q.x, q.y, q.z);
                q.mode = 1;
                q.vy = 0.0;
                q.still();
                q.a = (p[0] - x).atan2(p[2] - z) + 0.5;
                // VOXEL_PET_REST=1 坐著、2 趴著睡(拍姿勢對照)
                if let Some(r) = std::env::var("VOXEL_PET_REST").ok().and_then(|v| v.parse().ok()) {
                    q.rest = r;
                }
            }
        }
        if want.split(',').any(|x| x == "petfeed") && t <= at {
            let a = me.yaw + std::f32::consts::PI;
            let p = me.body.pos;
            if let Some(q) = g.pets.pen().list.iter_mut().find(|q| q.wild) {
                (q.x, q.y, q.z) = (p[0] + a.sin() * 3.4, p[1].floor(), p[2] + a.cos() * 3.4);
                q.a = a + std::f32::consts::FRAC_PI_2;
                q.vy = 0.0;
                q.still();
            }
        }
        // hurt:血剩 6 點、剛被打;dead:被擊倒的畫面
        if want.contains("hurt") {
            g.health.hp = 6;
            g.health.hurt_t = 0.2;
        }
        if want.contains("dead") {
            g.health.hp = 0;
            g.health.dead = true;
        }
    }
    // VOXEL_SLOW=0.25:連拍前把遊戲時間放慢(截圖慢的電腦上連拍,動圖才不會跳格)
    if t > demo_at + 0.5
        && let Some(k) = std::env::var("VOXEL_SLOW").ok().and_then(|s| s.parse::<f32>().ok())
        && vt.relative_speed() != k
    {
        vt.set_relative_speed(k);
    }
    // 視角和時間只在擺場景前固定,之後交給玩家(實際按鍵測試要能轉頭、快轉)
    let hold = if want.split(',').any(|x| x == "dig") { 0.0 } else { 0.5 }; // dig:挖好之後自己看著箱子
    let pin = t <= demo_at + hold;
    if pin && let Ok(s) = std::env::var("VOXEL_LOOK") {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 2 {
            me.yaw = v[0];
            me.pitch = v[1];
        }
    }
    // VOXEL_POS=x,y,z:飛在那裡(看村子之類)
    if pin && t > 1.0 && let Ok(s) = std::env::var("VOXEL_POS") {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 3 {
            me.body.pos = [v[0], v[1], v[2]];
            me.body.flying = true;
            me.body.g = 0.0;
        }
    }
    // VOXEL_NPC=i:站在第 i 個村民前面看著他(VOXEL_NPC_AT=秒:那時才走過去,拍村民揮手)
    let npc_at: f32 = std::env::var("VOXEL_NPC_AT").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    if pin && t > npc_at && let Some(i) = std::env::var("VOXEL_NPC").ok().and_then(|s| s.parse::<usize>().ok())
        && let Some(sp) = people::spots(&g.story, &g.npc_q).get(i).copied()
    {
        me.body.pos = [sp.x + sp.a.sin() * 3.5, sp.y, sp.z + sp.a.cos() * 3.5];
        // VOXEL_NPC_CLEAR:把村民和鏡頭中間的樹葉、樹幹清掉(只在截圖的世界)
        if std::env::var_os("VOXEL_NPC_CLEAR").is_some() {
            for k in 0..=10 {
                let d = 0.6 + k as f32 * 0.35;
                let (cx, cz) = (sp.x + sp.a.sin() * d, sp.z + sp.a.cos() * d);
                for x in cx.floor() as i32 - 1..=cx.floor() as i32 + 1 {
                    for z in cz.floor() as i32 - 1..=cz.floor() as i32 + 1 {
                        for y in sp.y.floor() as i32..sp.y.floor() as i32 + 6 {
                            if g.world.get(x, y, z) != block::AIR {
                                g.world.set(x, y, z, block::AIR);
                            }
                        }
                    }
                }
            }
        }
        me.yaw = sp.a;
        me.pitch = -0.1;
        me.body.flying = true;
        me.body.g = 0.0;
    }
    if let Some(tod) = std::env::var("VOXEL_TOD").ok().and_then(|s| s.parse::<f32>().ok())
        && pin
    {
        g.clock.tod = tod;
    }
    if let Some(day) = std::env::var("VOXEL_DAY").ok().and_then(|s| s.parse::<u32>().ok())
        && pin
    {
        g.clock.day = day.max(1);
    }
    // VOXEL_WIND=31:哪幾道風回來了(一個位元一個地區)
    if let Some(b) = std::env::var("VOXEL_WIND").ok().and_then(|s| s.parse::<u8>().ok()) {
        g.story.boss_beaten = b & 127;
    }
    // sky:無名神社。VOXEL_SKY=0 石階口往上看、1 從旁邊看整座島、2 站在鏡子前面;shadow:再把影子叫出來
    if want.split(',').any(|x| x == "sky" || x == "shadow") && t > 1.0 {
        let s = g.terrain.0.nameless();
        let (at, to) = match std::env::var("VOXEL_SKY").as_deref() {
            Ok("1") => ((s.at(26, 44), nameless::F + 9), (s.at(2, 0), nameless::F - 2)),
            Ok("2") => ((s.at(7, 3), nameless::F + 1), (s.at(-4, 0), nameless::F + 2)),
            Ok("3") => ((s.at(-6, 30), nameless::F + 14), (s.at(-14, 0), nameless::F + 2)),
            _ => ((s.at(s.end + 5, 2), nameless::F - (s.end - 15) / 2 + 1), (s.at(0, 0), nameless::F + 4)),
        };
        let p = [at.0[0] as f32 + 0.5, at.1 as f32, at.0[1] as f32 + 0.5];
        let d = [to.0[0] as f32 + 0.5 - p[0], to.1 as f32 - p[1] - 0.6, to.0[1] as f32 + 0.5 - p[2]];
        if t < at_s(&want, demo_at) {
            me.body.pos = p;
            (me.body.flying, me.body.g) = (true, 0.0);
            (me.yaw, me.pitch) = ((-d[0]).atan2(-d[2]), d[1].atan2(d[0].hypot(d[2])));
        }
        if want.split(',').any(|x| x == "shadow") && t > demo_at && !g.mobs.born.iter().chain(g.mob_q.iter()).any(|m| m.k == shadow::KIND) && g.story.fell.is_empty() {
            let (p, a) = (me.body.pos, me.yaw + std::f32::consts::PI);
            let job = g.rpg.job.unwrap_or(0) as u8;
            if let Err(e) = shadow::call(&mut g, p, a, job) {
                println!("影子:{e}");
            }
        }
    }
    // mirror:接了第九章,走進鳥居裡的村子。VOXEL_LIT=秒:進去幾秒後點亮 `mirror::NEED` 盞(吞燈就來了),VOXEL_WIN=秒:進去幾秒後打倒他
    if want.split(',').any(|x| x == "mirror") {
        let secs = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(f32::MAX);
        (g.health.hp, g.health.wall) = (g.max_hp(), 5.0);
        if t > 4.0 && spot.is_none() {
            g.story.want_mirror = true;
            (g.quests.gift, g.quests.ch) = (true, 8);
            g.quests.list = vec![village::Quest { id: "m8".into(), step: 0, n: 0 }];
            *spot = Some([0.0; 3]);
        }
        if let Some(q) = mirror::home(&g.story).filter(|_| spot.is_some()) {
            if t > demo_at && spot.is_some_and(|s| s[0] == 0.0) {
                g.story.warp = Some((mirror::door(&q), false));
                *spot = Some([1.0; 3]);
                let ([x, z], [a, b]) = (q.at(0, 33), q.at(0, 0));
                (me.yaw, me.pitch) = (((x - a) as f32).atan2((z - b) as f32), 0.0);
            }
            if t > demo_at + secs("VOXEL_LIT") && spot.is_some_and(|s| s[0] == 1.0) {
                *spot = Some([2.0; 3]);
                for l in square::LAMPS.iter().take(mirror::NEED) {
                    let [x, z] = mirror::there(&q).at(l[0], l[1]);
                    mirror::light(&mut g, &mut inv, [x, q.y, z]);
                }
                let [x, z] = mirror::there(&q).at(0, 13);
                me.body.pos = [x as f32 + 0.5, q.y as f32, z as f32 + 0.5];
            }
            // VOXEL_SEE=x,z,看x,看z(村子座標):第一眼演完站到那裡
            if let Some([x, z, a, b]) = std::env::var("VOXEL_SEE").ok().filter(|_| t > demo_at + 7.5).and_then(|v| <[i32; 4]>::try_from(v.split(',').filter_map(|n| n.parse().ok()).collect::<Vec<i32>>()).ok()) {
                let m = mirror::there(&q);
                let ([x, z], [a, b]) = (m.at(x, z), m.at(a, b));
                me.body.pos = [x as f32 + 0.5, q.y as f32, z as f32 + 0.5];
                g.story.dusk.next = 5.0;
                (me.yaw, me.pitch) = (((x - a) as f32).atan2((z - b) as f32), if secs("VOXEL_LIT") < 1e9 { 0.12 } else { -0.12 });
            }
            let big: Option<[f32; 3]> = g.mobs.all(&g.mob_q).find(|m| m.k == mirror::BIG).map(|m| [m.x, m.y, m.z]);
            if let Some(p) = big.filter(|_| t > demo_at + secs("VOXEL_WIN")) {
                let mut herd = g.herd();
                let i = herd.list.iter().position(|m| m.k == mirror::BIG).unwrap();
                herd.kill(i);
                drop(herd);
                inv.notes.push(prog::Ev::Boss(mirror::DUSK));
                mirror::won(&mut g, &mut inv, p);
            }
        }
    }
    // cloud:接了第十章,走上雲上的城。VOXEL_LIT、VOXEL_WIN 同上(點亮五座島、打倒暗核),VOXEL_SEE=x,y,z,看x,看z(離城中間幾格),VOXEL_DONE=1 直接看打完以後
    if want.split(',').any(|x| x == "cloud") {
        let secs = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(f32::MAX);
        (g.health.hp, g.health.wall) = (g.max_hp(), 5.0);
        if t > 4.0 && spot.is_none() {
            g.story.want_cloud = true;
            (g.quests.gift, g.quests.ch) = (true, 9);
            g.quests.list = vec![village::Quest { id: "m9".into(), step: 0, n: 0 }];
            *spot = Some([0.0; 3]);
        }
        if t > demo_at && spot.is_some_and(|s| s[0] == 0.0) {
            g.story.warp = Some((cloud::door(), false));
            *spot = Some([1.0; 3]);
            (me.yaw, me.pitch) = (0.0, 0.1);
        }
        if t > demo_at + secs("VOXEL_LIT") && spot.is_some_and(|s| s[0] == 1.0) {
            *spot = Some([2.0; 3]);
            for i in 0..5 {
                let [x, y, z] = cloud::lamp(i);
                g.world.set(x, y, z, block::TOURO);
            }
            if std::env::var_os("VOXEL_DONE").is_some() {
                cloud::won(&mut g, &mut inv, [cloud::X as f32, cloud::F as f32, cloud::Z as f32]);
            }
            me.body.pos = [cloud::X as f32 + 0.5, cloud::F as f32, cloud::Z as f32 + 12.5];
        }
        if let Some([x, y, z, a, b]) = std::env::var("VOXEL_SEE").ok().filter(|_| t > demo_at + 9.5).and_then(|v| <[f32; 5]>::try_from(v.split(',').filter_map(|n| n.parse().ok()).collect::<Vec<f32>>()).ok()) {
            me.body.pos = [cloud::X as f32 + 0.5 + x, cloud::F as f32 + y, cloud::Z as f32 + 0.5 + z];
            (me.body.flying, me.body.g) = (y > 0.5, 0.0);
            (me.yaw, me.pitch) = ((x - a).atan2(z - b), secs("VOXEL_PITCH").min(9.0) * (secs("VOXEL_PITCH") < 9.0) as u8 as f32);
        }
        let big: Option<[f32; 3]> = g.mobs.all(&g.mob_q).find(|m| m.k == cloud::CORE).map(|m| [m.x, m.y, m.z]);
        if let Some(p) = big.filter(|_| t > demo_at + secs("VOXEL_WIN")) {
            let mut herd = g.herd();
            let i = herd.list.iter().position(|m| m.k == cloud::CORE).unwrap();
            herd.kill(i);
            drop(herd);
            inv.notes.push(prog::Ev::Boss(cloud::HEAVEN));
            cloud::won(&mut g, &mut inv, p);
        }
    }
    // faceless:接了第八章,晚上站在櫻花村的廣場看著大門。VOXEL_WAVE=0..2 從第幾波開始;VOXEL_GATE=1 改成站在黑色的鳥居前面
    if want.split(',').any(|x| x == "faceless") && t > demo_at {
        (g.health.hp, g.health.wall) = (g.max_hp(), 5.0);
        if let Some(p) = spot.filter(|_| std::env::var("VOXEL_WAVE").is_ok_and(|v| v == "3")) {
            me.body.pos = p;
        }
        // VOXEL_WIN=秒:叫出來之後幾秒打倒帶頭的
        let lead: Option<[f32; 3]> = g.mobs.all(&g.mob_q).find(|m| m.k == faceless::LEAD).map(|m| [m.x, m.y, m.z]);
        if let Some(p) = lead.filter(|_| std::env::var("VOXEL_WIN").ok().and_then(|v| v.parse::<f32>().ok()).is_some_and(|w| t > demo_at + w)) {
            faceless::won(&mut g, &mut inv, p);
        }
        if spot.is_none() {
            let q = g.story.squares.iter().find(|q| q.k == 0).copied();
            if let Some(q) = q.filter(|_| std::env::var_os("VOXEL_GATE").is_none()) {
                let ([x, z], [a, b]) = (q.at(0, 7), q.at(0, 36));
                *spot = Some([x as f32 + 0.5, q.y as f32, z as f32 + 0.5]);
                (me.body.pos, me.yaw, me.pitch) = (spot.unwrap(), ((x - a) as f32).atan2((z - b) as f32), 0.0);
                g.quests.gift = true;
                g.quests.ch = 7;
                g.quests.list = vec![village::Quest { id: "m7".into(), step: 1, n: 0 }];
                match std::env::var("VOXEL_WAVE").ok().and_then(|v| v.parse().ok()).unwrap_or(0) {
                    // 3 房子已經砸壞(配 VOXEL_TOD 白天看村民補)、4 打完第八章的晚上
                    3 => {
                        faceless::demo_smash(&mut g);
                        g.quests.list.clear();
                        (g.quests.ch, g.story.walk) = (8, default());
                        let ([x, z], [a, b]) = (q.at(-2, 0), q.at(8, 20));
                        *spot = Some([x as f32 + 0.5, q.y as f32 + 13.0, z as f32 + 0.5]);
                        (me.body.flying, me.pitch) = (true, -0.45);
                        (me.body.pos, me.yaw) = (spot.unwrap(), ((x - a) as f32).atan2((z - b) as f32));
                    }
                    4 => {
                        g.quests.list.clear();
                        (g.quests.ch, g.story.walk) = (8, default());
                        let ([x, z], [a, b]) = (q.at(2, 6), q.at(11, 11));
                        (me.body.pos, me.yaw) = ([x as f32 + 0.5, q.y as f32, z as f32 + 0.5], ((x - a) as f32).atan2((z - b) as f32));
                    }
                    n => g.story.walk.skip(n),
                }
            } else {
                let s = g.terrain.0.nameless();
                let [x, z] = s.at(-28, 0);
                let p = s.gate();
                (me.body.pos, me.body.flying) = ([x as f32 + 0.5, p[1], z as f32 + 0.5], true);
                (me.yaw, me.pitch) = ((x as f32 + 0.5 - p[0]).atan2(z as f32 + 0.5 - p[2]), 0.08);
                g.quests.ch = 7;
                if g.story.arenas.iter().any(|a| a.r == arena::SKY) && g.world.loaded(x, z) {
                    *spot = Some(me.body.pos);
                    me.body.flying = false;
                }
            }
        }
    }
    // altar:站在第 VOXEL_BOSS_I 區的祭壇前面(5 是黃泉),第 demo_at 秒叫出 Boss 看出場。VOXEL_ALTAR=short 演短的、look 只從外面看石台
    if want.split(',').any(|x| x == "altar") && t > 1.0 {
        let r: usize = std::env::var("VOXEL_BOSS_I").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let how = std::env::var("VOXEL_ALTAR").unwrap_or_default();
        let o = g.story.arenas.iter().find(|o| o.r == r).copied();
        let mid = o.map(|o| o.base()).or(g.story.plan.get(r).copied().flatten().map(|[x, z]| [x as f32, 40.0, z as f32]));
        let up = g.mobs.born.iter().chain(g.mob_q.iter()).any(|m| m.kind().boss.is_some());
        if let Some(c) = mid
            && spot.is_none()
        {
            // 朝出生點那道門的方向
            let home = if c[0].abs() > c[2].abs() { [-c[0].signum(), 0.0] } else { [0.0, -c[2].signum()] };
            let (far, high) = if how == "look" { (34.0, 13.0) } else { (3.6, 0.0) };
            me.body.pos = [c[0] + home[0] * far, c[1] + high, c[2] + home[1] * far];
            (me.body.flying, me.body.g) = (how == "look" || o.is_none(), 0.0);
            (me.yaw, me.pitch) = (home[0].atan2(home[1]), if how == "look" { -0.33 } else { 0.05 });
            g.health.hp = g.max_hp();
            if o.is_some() && how != "look" && t > demo_at && !up {
                *spot = Some(c);
                if how == "short" {
                    g.mobs.met = !0;
                }
                let (p, a) = (c, me.yaw + std::f32::consts::PI);
                let Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut g;
                println!("{:?}", mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_boss(world, r, 0, r, false, p, a, o));
            }
        }
    }
    // band:繞著圈走,妖怪排在後面,看著圓心;圈子先鋪平。VOXEL_FOE=1 再放幾隻野生的
    if want.split(',').any(|x| x == "band") && t > 1.0 && t < at {
        let c = *spot.get_or_insert(me.body.pos);
        let q = c.map(|v| v.floor() as i32);
        // 地都讀進來了才鋪(石板鋪過就不再鋪)
        if [-12, 12].iter().all(|&x| [-12, 12].iter().all(|&z| g.world.loaded(q[0] + x, q[2] + z))) && g.world.get(q[0], q[1] - 1, q[2]) != block::PAVING {
            for (x, z) in (-12..=12).flat_map(|x| (-12..=12).map(move |z| (x, z))) {
                for y in q[1] - 1..q[1] + 14 {
                    g.world.set(q[0] + x, y, q[2] + z, if y >= q[1] { block::AIR } else { block::PAVING });
                }
            }
        }
        g.health.hp = g.max_hp();
        let a = (t - 1.0) * 0.5;
        // 拍照前半秒浮高一點往下看
        let up = ((t - at + 0.6) * 4.0).clamp(0.0, 1.6);
        me.body.flying = up > 0.0;
        me.body.pos = [c[0] + a.sin() * 8.5, c[1] + up, c[2] + a.cos() * 8.5];
        (me.yaw, me.pitch) = (a, -0.08 - up * 0.1);
        if std::env::var_os("VOXEL_FOE").is_some() && t > at - 1.2 && g.mobs.born.iter().chain(g.mob_q.iter()).count() == 0 {
            for (k, x) in [(0, -1.5), (4, 0.0), (7, 1.5)] {
                g.herd().add(k, [c[0] + x, c[1], c[2]]);
            }
        }
    }
    // lodge:VOXEL_POS 前面鋪一塊草地,三間藍圖蓋的房子都住了人(住戶編號接在村子後面,配 folk 看得到人)
    if want.split(',').any(|x| x == "lodge") && t > 1.0 && spot.is_none() {
        let q = me.body.pos.map(|v| v.floor() as i32);
        if (-2..=2).all(|x| (-3..=0).all(|z| g.world.loaded(q[0] + x * 10, q[2] + z * 10))) {
            *spot = Some(me.body.pos);
            for (x, z) in (-24..=24).flat_map(|x| (-30..=6).map(move |z| (x, z))) {
                for y in q[1] - 4..q[1] + 16 {
                    g.world.set(q[0] + x, y, q[2] + z, if y >= q[1] { block::AIR } else { block::GRASS });
                }
            }
            for (k, x) in [(build::HOUSE, -14), (build::TOWER, 0), (build::HOUSE, 14)] {
                let lot = build::Lot { k, x: q[0] + x, y: q[1], z: q[2] - 9, r: 2 };
                build::apply_plan(&mut g.world, &build::build_plan(k, lot.x, lot.y, lot.z, lot.r));
                for (x, y, z, b) in build::cells_of(&lot).into_iter().filter(|c| block::is_bed(c.3)).take(2) {
                    g.world.set(x, y, z, b);
                    if b == block::BED {
                        g.story.homes.push(build::Lot { k: lodge::LODGE, x, y, z, r: 0 });
                    }
                }
            }
            println!("住戶編號 {} 起", (g.story.homes.len() - 3) * 2);
        }
    }
    // pact:面前一隻天狗(客人的由房主那邊放),拿著契約符站到牠面前;配 VOXEL_USE_AT 貼上去
    if want.split(',').any(|x| x == "pact") && t > demo_at {
        if inv.held() != items::PACT {
            let sel = inv.sel;
            inv.bag.s[sel] = Slot::new(items::PACT, 5);
        }
        g.health.hp = g.max_hp();
        let p = me.body.pos;
        let near = g.mobs.all(&g.mob_q).filter(|m| m.k == 5).map(|m| [m.x, m.y, m.z]).next();
        match near {
            Some(m) => {
                me.body.pos = [m[0], m[1], m[2] + 2.2];
                (me.yaw, me.pitch) = (0.0, 0.0);
            }
            None if !g.net.guest() && spot.is_none() => {
                *spot = Some(p);
                let mut herd = g.herd();
                let i = herd.add(5, [p[0], p[1], p[2] - 3.0]);
                herd.list[i].called = true; // 村子裡、白天也不會不見
            }
            None => {}
        }
    }
    // lead:讓風往前面 120 格的旗子帶路
    if want.split(',').any(|x| x == "lead") && t > demo_at && g.atlas.to.is_none() {
        let f = tf.forward();
        let (x, z) = ((me.body.pos[0] + f.x * 120.0) as i32, (me.body.pos[2] + f.z * 120.0) as i32);
        g.atlas.marks = vec![marks::Mark { x, z, c: 0, n: "櫻花樹下的家".into() }];
        g.atlas.to = Some([x, z]);
        let _ = g.quests.accept("m0");
    }
    // VOXEL_WX=0..5:指定天氣(晴、雨、雪、雷雨、霧、火山灰),五個地區都一樣,直接換好不用等過渡
    if let Some(wx) = std::env::var("VOXEL_WX").ok().and_then(|s| s.parse::<u8>().ok())
        && pin
    {
        let wx = wx.min(weather::KINDS as u8 - 1);
        g.clock.weather = wx;
        g.clock.wx = [wx; 5];
        g.clock.wx_left = [6.0; 5];
        g.clock.look = weather::Look::of(wx);
    }
    // VOXEL_SHOT_N=n:從第 at 秒起連拍 n 張(檔名後面加 _00、_01…,做動圖用)
    let n_shots: u32 = std::env::var("VOXEL_SHOT_N").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    if t > at && !*shot {
        let path = std::env::var("VOXEL_SHOT").unwrap();
        if n_shots == 0 {
            *shot = true;
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        } else {
            let stem = path.strip_suffix(".png").unwrap_or(&path).to_string();
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("{stem}_{:02}.png", *shots)));
            *shots += 1;
            *shot = *shots >= n_shots;
            *last_shot = t;
        }
    }
    if t > at.max(*last_shot) + 3.0 {
        exit.write(AppExit::Success);
    }
}

/// sky、shadow:固定住人到什麼時候(shadow 叫出來之後就放開)
fn at_s(want: &str, demo_at: f32) -> f32 {
    if want.contains("shadow") { demo_at + 0.4 } else { f32::MAX }
}
