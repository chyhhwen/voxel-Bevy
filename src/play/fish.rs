//! 釣魚:拿釣竿對著水右鍵拋竿,浮標往下沉的時候再按一次收竿。
//! 上面是規則(哪裡釣得到什麼、浮標怎麼飛、等多久),不碰畫面;下面是每幀的系統和畫浮標、釣線。
//!
//! 只動自己的背包,不改世界,所以連線時房主和客人都能釣,不用另外傳東西(別人看不到你的浮標)。

use bevy::prelude::*;

use crate::block;
use crate::items::{self, Id, Slot};
use crate::sound::Snd;
use crate::world::World;
use crate::{drops, fx, mesh, mobs, sfx, weather};

/// 魚的編號 = FISH0 + FISH 的第幾種(存檔靠它,只能往後加)
pub const FISH0: Id = 520;

pub struct Fish {
    pub n: &'static str,
    /// 市集賣價
    pub p: u32,
    /// 多常見(跟那時候釣得到的其他魚比)
    w: f32,
    when: When,
    /// 背的顏色、肚子的顏色(圖示用)
    pub c: [[f32; 3]; 2],
}

/// 什麼時候釣得到
#[derive(Clone, Copy, PartialEq, Debug)]
enum When {
    Any,
    /// 哪一季(0 春 … 3 冬)
    Season(usize),
    /// 冬天,或雪山(先把冰挖開)
    Cold,
    Rain,
    Night,
    /// 只有地底湖(0 以下的水)
    Deep,
}

const fn f(n: &'static str, p: u32, w: f32, when: When, back: [f32; 3], belly: [f32; 3]) -> Fish {
    Fish { n, p, w, when, c: [back, belly] }
}

pub const FISH: [Fish; 13] = [
    f("鯽魚", 5, 30.0, When::Any, [112.0, 118.0, 92.0], [206.0, 202.0, 170.0]),
    f("鯉魚", 10, 14.0, When::Any, [124.0, 92.0, 52.0], [222.0, 184.0, 112.0]),
    f("泥鰍", 9, 24.0, When::Rain, [104.0, 84.0, 56.0], [196.0, 172.0, 122.0]),
    f("山女魚", 18, 16.0, When::Season(0), [120.0, 132.0, 120.0], [238.0, 190.0, 190.0]),
    f("香魚", 16, 16.0, When::Season(1), [104.0, 132.0, 74.0], [232.0, 226.0, 150.0]),
    f("鮭魚", 22, 14.0, When::Season(2), [92.0, 108.0, 132.0], [232.0, 140.0, 116.0]),
    f("公魚", 12, 18.0, When::Cold, [140.0, 156.0, 172.0], [236.0, 242.0, 248.0]),
    f("鰻魚", 28, 10.0, When::Night, [62.0, 66.0, 58.0], [198.0, 192.0, 150.0]),
    f("錦鯉", 150, 1.5, When::Any, [226.0, 78.0, 44.0], [248.0, 244.0, 236.0]),
    f("盲眼魚", 20, 30.0, When::Deep, [236.0, 196.0, 190.0], [250.0, 230.0, 224.0]),
    f("燈籠魚", 35, 16.0, When::Deep, [52.0, 58.0, 96.0], [112.0, 126.0, 176.0]),
    f("地震鯰", 60, 8.0, When::Deep, [74.0, 70.0, 84.0], [176.0, 168.0, 160.0]),
    f("夜光龍魚", 300, 1.5, When::Deep, [36.0, 150.0, 150.0], [190.0, 255.0, 226.0]),
];

pub fn fish_of(id: Id) -> Option<usize> {
    (FISH0..FISH0 + FISH.len() as Id).contains(&id).then(|| (id - FISH0) as usize)
}

/// 只有地底湖才有的魚
pub fn deep(k: usize) -> bool {
    FISH[k].when == When::Deep
}

/// 什麼時候釣得到(物品說明、魚圖鑑)
pub fn when(k: usize) -> String {
    match FISH[k].when {
        When::Deep if FISH[k].w < 5.0 => "很少見,只有地底湖釣得到".to_string(),
        When::Deep => "只有地底湖釣得到".to_string(),
        When::Any if FISH[k].w < 5.0 => "很少見的魚,什麼時候都有機會".to_string(),
        When::Any => "什麼時候都釣得到".to_string(),
        When::Season(s) => format!("{}天釣得到", crate::farm::SEASONS[s]),
        When::Cold => "冬天釣得到;雪山一年四季都有,先把冰挖開".to_string(),
        When::Rain => "下雨的時候釣得到".to_string(),
        When::Night => "晚上釣得到".to_string(),
    }
}

/// 物品說明:什麼時候釣得到、能做什麼
pub fn how(k: usize) -> String {
    let cook = crate::farm::DISHES.iter().any(|d| d.i.iter().any(|q| q.0 == (FISH0 as usize + k)));
    format!("{} · {}", when(k), if cook { "可以煮成料理,也可以賣錢" } else { "可以賣錢" })
}

/// 浮標那裡現在的樣子
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub season: usize,
    pub night: bool,
    pub rain: bool,
    /// 地區(4 = 雪山)
    pub region: usize,
    /// 0 以下的水:只有地底的魚
    pub deep: bool,
}

/// 這時候第 k 種魚多常見(0 = 釣不到)
pub fn weight(k: usize, s: Spot) -> f32 {
    if s.deep != (FISH[k].when == When::Deep) {
        return 0.0;
    }
    let ok = match FISH[k].when {
        When::Any | When::Deep => true,
        When::Season(q) => s.season == q,
        When::Cold => s.season == 3 || s.region == 4,
        When::Rain => s.rain,
        When::Night => s.night,
    };
    if ok { FISH[k].w } else { 0.0 }
}

/// 釣到哪一種(r:0..1 的亂數)。rare:少見的魚(比重 10 以下)多幾倍
pub fn pick(s: Spot, rare: f32, r: f32) -> usize {
    let weight = |k, s| weight(k, s) * if FISH[k].w <= 10.0 { rare } else { 1.0 };
    let all: f32 = (0..FISH.len()).map(|k| weight(k, s)).sum();
    let mut left = r * all;
    for k in 0..FISH.len() {
        let w = weight(k, s);
        if left < w {
            return k;
        }
        left -= w;
    }
    0
}

/// 釣竿一級:名字、等魚的時間 ×、咬住後幾秒內要收竿、少見的魚多幾倍
pub struct Rod {
    pub n: &'static str,
    wait: f32,
    bite: f32,
    rare: f32,
}
/// 照等級排,編號是 ROD + 第幾級(存檔靠它)
pub const RODS: [Rod; 4] = [
    Rod { n: "釣竿", wait: 1.0, bite: 1.3, rare: 1.0 },
    Rod { n: "銅釣竿", wait: 0.85, bite: 1.6, rare: 1.5 },
    Rod { n: "翠玉釣竿", wait: 0.7, bite: 1.9, rare: 2.0 },
    Rod { n: "緋緋色金釣竿", wait: 0.5, bite: 2.2, rare: 3.0 },
];
pub fn rod_of(id: Id) -> Option<usize> {
    (items::ROD..items::ROD + RODS.len() as Id).contains(&id).then(|| (id - items::ROD) as usize)
}
pub fn rod_how(t: usize) -> String {
    let r = &RODS[t];
    let more = match t {
        0 => "找漁夫接任務可以升級".to_string(),
        _ => format!("上鉤快 {:.0}%,少見的魚多 {} 倍,收竿有 {} 秒", (1.0 / r.wait - 1.0) * 100.0, r.rare, r.bite),
    };
    format!("對著水右鍵拋竿(水要兩格深);浮標往下沉時再按一次收竿。{more}")
}

/// 魚餌:名字、說明、漁夫賣多少(一包 PACK 個)、等魚的時間 ×、少見的魚多幾倍
pub struct Bait {
    pub n: &'static str,
    pub d: &'static str,
    pub p: u32,
    wait: f32,
    rare: f32,
}
pub const PACK: u16 = 5;
pub const BAITS: [Bait; 2] = [
    Bait { n: "蚯蚓", d: "上鉤快一倍", p: 20, wait: 0.5, rare: 1.0 },
    Bait { n: "螢光餌", d: "少見的魚多 3 倍", p: 100, wait: 1.0, rare: 3.0 },
];
pub fn bait_of(id: Id) -> Option<usize> {
    (items::BAIT0..items::BAIT0 + BAITS.len() as Id).contains(&id).then(|| (id - items::BAIT0) as usize)
}

/// 拋出去的速度(格/秒);平拋大約 8 格,往上一點最遠 11 格左右
const CAST_V: f32 = 14.0;
/// 人離浮標超過這麼遠,線就收回來
const LINE_MAX: f32 = 20.0;
/// 收竿時線上還勾著一張藏寶圖的機會(普通釣竿;少見的魚多幾倍就跟著多幾倍,最多 MAP_MAX)
const MAP_P: f32 = 0.04;
const MAP_MAX: f32 = 0.12;
/// 等幾秒會有魚(最短、最長);下雨時快一倍
const WAIT: (f32, f32) = (8.0, 20.0);
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum St {
    /// 還在空中
    Fly,
    /// 浮在水上,還要等幾秒
    Wait(f32),
    /// 魚咬住了,還剩幾秒
    Bite(f32),
}

pub struct Line {
    /// 浮標
    pub p: [f32; 3],
    v: [f32; 3],
    pub st: St,
    /// 用第幾級的釣竿拋的
    pub rod: usize,
    /// 鉤子上掛著的餌(魚咬住時吃掉)
    pub bait: Option<usize>,
}

/// 這一步發生的事
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum News {
    Splash,
    Bite,
    /// 沒收竿,魚跑了(繼續等下一條)
    Lost,
    /// 線收回來了,附上原因
    Fail(&'static str),
}

pub fn wait_time(r: f32) -> f32 {
    WAIT.0 + (WAIT.1 - WAIT.0) * r
}

impl Line {
    pub fn cast(eye: [f32; 3], look: [f32; 3], rod: usize) -> Line {
        Line { p: eye, v: look.map(|v| v * CAST_V), st: St::Fly, rod, bait: None }
    }

    /// 已經浮在水上的線(截圖示範、測試用)
    pub fn still(p: [f32; 3], bite: bool) -> Line {
        Line { p, v: [0.0; 3], st: if bite { St::Bite(RODS[0].bite) } else { St::Wait(WAIT.1) }, rod: 0, bait: None }
    }

    /// 往前走 dt 秒。wait:魚要等幾秒才來(落水、魚跑掉時才問);rain:浮標那裡在下雨
    pub fn step(&mut self, w: &World, dt: f32, rain: bool, mut wait: impl FnMut() -> f32) -> Option<News> {
        let at = |p: [f32; 3]| p.map(|v| v.floor() as i32);
        match self.st {
            St::Fly => {
                let n = (dt / 0.02).ceil().max(1.0);
                let h = dt / n;
                for _ in 0..n as i32 {
                    self.v[1] -= crate::physics::GRAV * h;
                    for i in 0..3 {
                        self.p[i] += self.v[i] * h;
                    }
                    let [x, y, z] = at(self.p);
                    if y < crate::world::Y0 || !w.loaded(x, z) {
                        return Some(News::Fail("沒拋到水裡"));
                    }
                    match w.get(x, y, z) {
                        block::WATER => return Some(self.land(w, [x, y, z], wait())),
                        block::LAVA => return Some(News::Fail("岩漿裡沒有魚")),
                        b if block::solid(b) => return Some(News::Fail("沒拋到水裡")),
                        _ => {}
                    }
                }
                None
            }
            St::Wait(t) => {
                let [x, y, z] = at(self.p);
                if w.get(x, y, z) != block::WATER {
                    return Some(News::Fail("水不見了"));
                }
                let t = t - if rain { dt * 2.0 } else { dt };
                self.st = if t > 0.0 { St::Wait(t) } else { St::Bite(RODS[self.rod].bite) };
                (t <= 0.0).then_some(News::Bite)
            }
            St::Bite(t) => {
                let t = t - dt;
                self.st = if t > 0.0 { St::Bite(t) } else { St::Wait(wait()) };
                (t <= 0.0).then_some(News::Lost)
            }
        }
    }

    /// 碰到水:浮到水面上。水要兩格深(銅壺倒出來的那一灘不算)
    fn land(&mut self, w: &World, [x, mut y, z]: [i32; 3], wait: f32) -> News {
        while w.get(x, y + 1, z) == block::WATER {
            y += 1;
        }
        if block::solid(w.get(x, y + 1, z)) {
            return News::Fail("水面被蓋住了");
        }
        if w.get(x, y - 1, z) != block::WATER {
            return News::Fail("這裡的水太淺,要兩格深才有魚");
        }
        self.p[1] = y as f32 + mesh::WATER_Y;
        self.v = [0.0; 3];
        self.st = St::Wait(wait);
        News::Splash
    }
}

// ---- 每幀 ----

#[derive(Resource, Default)]
pub struct Fishing {
    /// 這一格按了右鍵(act::interact 記的):沒拋就拋、拋了就收
    pub pull: bool,
    pub line: Option<Line>,
}

#[allow(clippy::too_many_arguments)]
pub fn tick(
    time: Res<Time>,
    (world, terrain, health): (Res<World>, Res<crate::Terrain>, Res<mobs::Health>),
    mut clock: ResMut<crate::Clock>,
    mut fishing: ResMut<Fishing>,
    mut inv: ResMut<crate::ui::Inv>,
    (mut fx, mut sfx, mut drops): (ResMut<fx::Fx>, ResMut<sfx::Sfx>, ResMut<drops::Drops>),
    me: Single<(&crate::Me, &Transform)>,
) {
    let (me, tf) = me.into_inner();
    let pull = std::mem::take(&mut fishing.pull);
    inv.line = fishing.line.is_some();
    let rod = rod_of(inv.held());
    let Some(rod) = rod.filter(|_| !health.dead && me.ready) else {
        fishing.line = None;
        return;
    };
    let eye = tf.translation;
    let Some(line) = &mut fishing.line else {
        if pull {
            fishing.line = Some(Line::cast(eye.to_array(), tf.forward().to_array(), rod));
            sfx.play(Snd::Swing);
            inv.swing = 0.18;
        }
        return;
    };
    if Vec3::from_array(line.p).distance(eye) > LINE_MAX {
        fishing.line = None;
        inv.show_hint("離浮標太遠,線收回來了", 1.5);
        return;
    }
    let [x, _, z] = line.p.map(|v| v.floor() as i32);
    let region = terrain.0.region_at_world(x, z) as usize;
    let deep = line.p[1] < 0.0;
    let rain = !deep && weather::wet(clock.wx[region.min(4)]);
    let splash = |fx: &mut fx::Fx, p: [f32; 3], n: u32| fx.puff(&mobs::Puff::new(p, 0xcfe6f6, n, 0.3, 2.2));
    if pull {
        let (p, st) = (line.p, line.st);
        let rare = RODS[line.rod].rare * line.bait.map_or(1.0, |k| BAITS[k].rare);
        fishing.line = None;
        inv.swing = 0.18;
        if matches!(st, St::Bite(_)) {
            inv.show_hint("", 0.0); // 「上鉤了」不用再留著
            let spot = Spot { season: clock.season(), night: crate::sun_now(clock.tod).0 <= 0.0, rain, region, deep };
            let k = pick(spot, rare, clock.rnd());
            splash(&mut fx, p, 14);
            sfx.play(Snd::Pickup);
            inv.toast(format!("釣到了{}!", FISH[k].n));
            // 創造模式:生存背包不動
            if !inv.creative {
                inv.notes.push(crate::prog::Ev::Fish(k));
                let left = inv.give(FISH0 + k as Id, 1, 0);
                if left > 0 {
                    drops.at_feet(me.body.pos, Slot::new(FISH0 + k as Id, left));
                }
                if clock.rnd() < (MAP_P * rare).min(MAP_MAX) {
                    inv.toast("線上還勾著一張藏寶圖!");
                    if inv.give(items::TREASURE_MAP, 1, 0) > 0 {
                        drops.at_feet(me.body.pos, Slot::new(items::TREASURE_MAP, 1));
                    }
                }
            }
        }
        return;
    }
    // 背包裡排最前面的餌;要等下一條魚的時候掛上去
    let bait = if inv.creative { None } else { inv.bag.s.iter().filter(|s| !s.is_empty()).find_map(|s| bait_of(s.id)) };
    let k = RODS[line.rod].wait * bait.map_or(1.0, |b| BAITS[b].wait);
    let news = line.step(&world, time.delta_secs().min(0.1), rain, || wait_time(clock.rnd()) * k);
    let p = line.p;
    if matches!(news, Some(News::Splash | News::Lost)) {
        line.bait = bait;
    }
    let hold = RODS[line.rod].bite;
    if news == Some(News::Bite)
        && let Some(b) = line.bait
    {
        // 中途把餌拿走了:就當沒掛
        if inv.bag.take(items::BAIT0 + b as Id, 1) {
            inv.dirty = true;
        } else {
            line.bait = None;
        }
    }
    match news {
        Some(News::Splash) => {
            splash(&mut fx, p, 8);
            sfx.at(Snd::Splash, p);
        }
        Some(News::Bite) => {
            splash(&mut fx, p, 12);
            sfx.play(Snd::Bite);
            inv.show_hint("上鉤了!按右鍵收竿", hold);
        }
        Some(News::Lost) => inv.show_hint("魚跑掉了,再等下一條", 1.5),
        Some(News::Fail(why)) => {
            fishing.line = None;
            inv.show_hint(why, 1.8);
        }
        None => {}
    }
}

// ---- 畫浮標和釣線 ----

/// 手上那支釣竿的竿尖離視窗右邊、下面幾個像素(ui.rs 畫的位置和角度)
const TIP: Vec2 = Vec2::new(74.0, 114.0);

#[derive(Component)]
pub struct Bobber;

/// 浮標只有一個,一直留著,沒在釣就藏起來:下半紅、上半白,上面一小段竹籤
pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut part = |size: Vec3, y: f32, c: Color| {
        (
            Mesh3d(meshes.add(Cuboid::from_size(size))),
            MeshMaterial3d(mats.add(StandardMaterial { base_color: c, unlit: true, ..default() })),
            Transform::from_xyz(0.0, y, 0.0),
            bevy::light::NotShadowCaster,
        )
    };
    let parts = [
        part(Vec3::new(0.16, 0.09, 0.16), 0.0, Color::srgb(0.82, 0.2, 0.16)),
        part(Vec3::new(0.16, 0.07, 0.16), 0.08, Color::srgb(0.94, 0.93, 0.89)),
        part(Vec3::new(0.035, 0.16, 0.035), 0.19, Color::srgb(0.85, 0.7, 0.36)),
    ];
    commands.spawn((Transform::default(), Visibility::Hidden, Bobber)).with_children(|c| {
        for p in parts {
            c.spawn(p);
        }
    });
}

pub fn draw(
    time: Res<Time>,
    fishing: Res<Fishing>,
    cam: Single<(&Camera, &GlobalTransform), With<crate::Me>>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    bobber: Single<(&mut Transform, &mut Visibility), With<Bobber>>,
    mut gizmos: Gizmos,
) {
    let (mut tf, mut vis) = bobber.into_inner();
    let Some(line) = &fishing.line else {
        vis.set_if_neq(Visibility::Hidden);
        return;
    };
    let t = time.elapsed_secs();
    let dy = match line.st {
        St::Fly => 0.0,
        St::Wait(_) => (t * 2.2).sin() * 0.025,
        // 咬住了:往下沉,一抖一抖
        St::Bite(_) => -0.13 + (t * 26.0).sin() * 0.04,
    };
    let p = Vec3::from_array(line.p) + Vec3::Y * dy;
    *tf = Transform::from_translation(p);
    vis.set_if_neq(Visibility::Inherited);
    // 釣線:從畫面右下角那支釣竿的竿尖(離右邊、下面固定幾個像素)垂到浮標上面,魚咬住時拉直
    let (cam, tf) = cam.into_inner();
    let Ok(ray) = cam.viewport_to_world(tf, window.size() - TIP) else { return };
    let tip = ray.get_point(0.9);
    let end = p + Vec3::Y * 0.26;
    let sag = if matches!(line.st, St::Bite(_)) { 0.0 } else { tip.distance(end) * 0.04 };
    let pts = (0..=16).map(|i| {
        let k = i as f32 / 16.0;
        tip.lerp(end, k) - Vec3::Y * (sag * 4.0 * k * (1.0 - k))
    });
    gizmos.linestrip(pts, Color::srgba(0.95, 0.95, 0.92, 0.8));
}
