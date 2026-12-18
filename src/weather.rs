//! 天氣:每個地區各自的天氣,一陣一陣地換(一陣 2–6 個遊戲小時),清晨可能起霧;
//! 雨、雪、火山灰是真的在身邊落下的小東西(屋簷下、地底、地城裡不會有);雷雨會打閃電。
//!
//! 網頁版只有晴、雨、雪三種:連線、讀網頁版存檔時用 `to_web` 換回那三種。

use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::block::{GLASS, is_liquid, leafy, solid};
use crate::world::{CH, World};

pub const CLEAR: u8 = 0;
pub const RAIN: u8 = 1;
pub const SNOW: u8 = 2;
pub const STORM: u8 = 3;
pub const FOG: u8 = 4;
pub const ASH: u8 = 5;
pub const KINDS: usize = 6;
pub const NAMES: [&str; KINDS] = ["晴", "雨", "雪", "雷雨", "霧", "火山灰"];

// ---- 天氣對玩法的影響 ----
/// 下雪在屋外走路的速度(慢 15%)
pub const SNOW_WALK: f32 = 0.85;
/// 起霧:怪物幾格內才發現你(平常 mobs::SIGHT = 16)
pub const FOG_SIGHT: f32 = 8.0;
/// 下雨(雷雨也算)的晚上,地面上的怪物多幾倍
pub const RAIN_MOBS: f32 = 1.5;
/// 閃電打在你身邊 12 格內的機率(其他的打在 15–70 格外)
pub const BOLT_NEAR: f32 = 1.0 / 6.0;

/// 給網頁版看的天氣(它只有 0 晴、1 雨、2 雪)
pub fn to_web(k: u8) -> u8 {
    match k {
        RAIN | STORM => 1,
        SNOW => 2,
        _ => 0,
    }
}

/// 會把田澆濕的天氣
pub fn wet(k: u8) -> bool {
    k == RAIN || k == STORM
}

/// 這個地區、這個季節,下一陣天氣:(哪種, 機率),剩下的機率是晴。
/// 地區 0 草原、1 森林、2 砂丘、3 火山、4 雪山;季節 0 春、1 夏、2 秋、3 冬
pub fn table(region: usize, season: usize) -> &'static [(u8, f32)] {
    match (region, season) {
        (0, 0) => &[(RAIN, 0.30), (STORM, 0.05)],
        (0, 1) => &[(RAIN, 0.15), (STORM, 0.15)],
        (0, 2) => &[(RAIN, 0.25), (STORM, 0.03)],
        (0, _) => &[(SNOW, 0.40)],
        (1, 0) => &[(RAIN, 0.35), (STORM, 0.05)],
        (1, 1) => &[(RAIN, 0.20), (STORM, 0.15)],
        (1, 2) => &[(RAIN, 0.30), (STORM, 0.03)],
        (1, _) => &[(SNOW, 0.45)],
        (2, _) => &[(RAIN, 0.05)],
        (3, _) => &[(ASH, 0.35), (STORM, 0.05)],
        (4, 1) => &[(SNOW, 0.25), (RAIN, 0.10)],
        (4, 3) => &[(SNOW, 0.70)],
        (4, _) => &[(SNOW, 0.45)],
        _ => &[],
    }
}

/// 清晨四點草原、森林起霧的機率(春、夏、秋、冬),霧到九點散
const FOG_P: [f32; 4] = [0.35, 0.15, 0.35, 0.20];
const FOG_FROM: f32 = 4.0;
const FOG_TO: f32 = 9.0;

/// 擲一陣新的天氣:哪種、多久(遊戲小時)
pub fn roll(region: usize, season: usize, rnd: &mut impl FnMut() -> f32) -> (u8, f32) {
    let mut r = rnd();
    let mut k = CLEAR;
    for &(kind, p) in table(region, season) {
        if r < p {
            k = kind;
            break;
        }
        r -= p;
    }
    (k, 2.0 + rnd() * 4.0)
}

/// 時間過了 h 個遊戲小時(從 hour0 點走到 hour0 + h 點):到期的地區換一陣天氣;四點可能起霧
pub fn advance(wx: &mut [u8; 5], left: &mut [f32; 5], season: usize, hour0: f32, h: f32, rnd: &mut impl FnMut() -> f32) {
    let hour1 = hour0 + h;
    let fog_now = hour0 < FOG_FROM && hour1 >= FOG_FROM;
    for r in 0..5 {
        left[r] -= h;
        if left[r] <= 0.0 {
            (wx[r], left[r]) = roll(r, season, rnd);
        }
        if fog_now && r <= 1 && wx[r] == CLEAR && rnd() < FOG_P[season.min(3)] {
            wx[r] = FOG;
            left[r] = FOG_TO - FOG_FROM;
        }
    }
}

/// 天氣的樣子(天空、雲、霧、光),換天氣時慢慢跟過去
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// 陰天的程度:雲量、天空變灰、沒有直射的太陽
    pub ov: f32,
    /// 霧:看得多遠(0 平常、1 只看得到 24 格)
    pub fog: f32,
    /// 雷雨的黑:整個再暗一些
    pub dark: f32,
    /// 天空染的顏色和染多少(霧是白、火山灰是紅褐)
    pub tint: [f32; 4],
}

impl Look {
    pub fn of(k: u8) -> Look {
        let t = |r, g, b, a| [r, g, b, a];
        match k {
            RAIN => Look { ov: 1.0, fog: 0.6, dark: 0.0, tint: t(0.0, 0.0, 0.0, 0.0) },
            SNOW => Look { ov: 0.8, fog: 0.55, dark: 0.0, tint: t(0.9, 0.92, 0.96, 0.35) },
            STORM => Look { ov: 1.0, fog: 0.7, dark: 1.0, tint: t(0.3, 0.32, 0.38, 0.3) },
            FOG => Look { ov: 0.45, fog: 1.0, dark: 0.0, tint: t(0.88, 0.9, 0.92, 0.6) },
            ASH => Look { ov: 0.75, fog: 0.45, dark: 0.0, tint: t(0.56, 0.42, 0.36, 0.4) },
            _ => Look::default(),
        }
    }
    /// 往 to 靠過去(大約 20 秒換完)
    pub fn ease(&mut self, to: Look, dt: f32) {
        let k = (dt / 7.0).min(1.0);
        let m = |a: &mut f32, b: f32| *a += (b - *a) * k;
        m(&mut self.ov, to.ov);
        m(&mut self.fog, to.fog);
        m(&mut self.dark, to.dark);
        // 染色:晴天沒有顏色,顏色直接換成新的、只有「染多少」慢慢變
        if to.tint[3] > 0.0 {
            for i in 0..3 {
                let v = if self.tint[3] < 0.01 { to.tint[i] } else { self.tint[i] + (to.tint[i] - self.tint[i]) * k };
                self.tint[i] = v;
            }
        }
        m(&mut self.tint[3], to.tint[3]);
    }
}

// ---- 落下來的東西:雨、雪、火山灰,和閃電 ----

/// 身邊多大的範圍有雨(水平半徑、上面多高、下面多深)
const R: f32 = 18.0;
const TOP: f32 = 18.0;
const BOTTOM: f32 = 14.0;

struct Drop {
    p: Vec3,
    /// 雪、灰飄的相位
    ph: f32,
    live: bool,
}

struct Bolt {
    pts: Vec<Vec3>,
    life: f32,
}

#[derive(Resource)]
pub struct Precip {
    /// 正在落的是哪種(RAIN、STORM、SNOW、ASH,或 CLEAR)
    kind: u8,
    /// 落多少 0..1(換天氣時慢慢變)
    pub amount: f32,
    drops: Vec<Drop>,
    splash: Vec<(Vec3, f32)>,
    bolts: Vec<Bolt>,
    /// 等著傳到耳朵的雷聲:還要幾秒、從哪個方向
    thunder: Vec<(f32, Vec3)>,
    next_strike: f32,
    /// 剛打完閃電:整個畫面亮一下(1 → 0)
    pub flash: f32,
    /// 在屋外的程度(0 地底、屋裡 … 1 空曠的地方):雨聲大小
    pub out: f32,
    /// 這一幀打下來的閃電(第三段:打到附近的人和怪)
    pub strikes: Vec<Vec3>,
    rng: u32,
    t: f32,
    mesh: Handle<Mesh>,
}

impl Precip {
    fn f(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 16_777_216.0
    }
}

fn max_drops(k: u8) -> usize {
    match k {
        RAIN => 1500,
        STORM => 2200,
        SNOW => 1000,
        ASH => 700,
        _ => 0,
    }
}

/// 擋得住雨的方塊(樹葉讓雨漏下去,跟田一樣)
fn stops(b: u8) -> bool {
    (solid(b) && !leafy(b)) || is_liquid(b) || b == GLASS
}

/// 頭上 y 以上這一欄是空的(雨落得到)
pub fn open_above(w: &World, x: i32, y: i32, z: i32) -> bool {
    (y.max(0)..CH).all(|yy| !stops(w.get(x, yy, z)))
}

/// 這一欄最上面擋雨的方塊上面那格(閃電打的地方)
fn ground(w: &World, x: i32, z: i32) -> i32 {
    (0..CH).rev().find(|&y| stops(w.get(x, y, z))).map_or(0, |y| y + 1)
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new());
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new());
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new());
    m.insert_indices(Indices::U32(Vec::new()));
    let mesh = meshes.add(m);
    let mat = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        double_sided: true,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat), Transform::default(), NoFrustumCulling, NotShadowCaster, NotShadowReceiver));
    commands.insert_resource(Precip {
        kind: CLEAR,
        amount: 0.0,
        drops: Vec::new(),
        splash: Vec::new(),
        bolts: Vec::new(),
        thunder: Vec::new(),
        next_strike: 8.0,
        flash: 0.0,
        out: 1.0,
        strikes: Vec::new(),
        rng: 0x9e37_79b9,
        t: 0.0,
        mesh,
    });
}

/// 每幀:雨雪落下、落地濺起來、打閃電、算在不在屋外,然後重做一次網格
#[allow(clippy::too_many_arguments)]
pub fn update(
    time: Res<Time>,
    world: Res<World>,
    clock: Res<crate::Clock>,
    mut pr: ResMut<Precip>,
    mut sfx: ResMut<crate::sfx::Sfx>,
    cam: Single<&Transform, With<crate::Me>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let dt = time.delta_secs().min(0.1);
    pr.t += dt;
    let eye = cam.translation;
    let w = &*world;
    let here = clock.weather;
    let falls = max_drops(here) > 0;

    // 在屋外的程度:身邊 9 個點(中間和 6 格外的 8 個方向)有幾個看得到天
    let mut open = 0.0;
    for (dx, dz) in [(0, 0), (6, 0), (-6, 0), (0, 6), (0, -6), (4, 4), (-4, 4), (4, -4), (-4, -4)] {
        let (x, z) = (eye.x.floor() as i32 + dx, eye.z.floor() as i32 + dz);
        if open_above(w, x, eye.y.floor() as i32, z) {
            open += 1.0 / 9.0;
        }
    }
    pr.out += (open - pr.out) * (dt * 2.0).min(1.0);

    // 落什麼、落多少:換成別種時先停,停了再換
    let want = if falls && pr.kind == here { 1.0 } else { 0.0 };
    pr.amount += (want - pr.amount) * (dt / 5.0).min(1.0);
    if pr.kind != here && pr.amount < 0.03 {
        pr.kind = if falls { here } else { CLEAR };
        pr.drops.clear();
    }
    let kind = pr.kind;
    let n = (max_drops(kind) as f32 * pr.amount) as usize;
    // 雨聲:有雨才有,屋簷下、洞裡、地城裡跟著變小
    let loud = if wet(kind) { pr.amount * pr.out * if kind == STORM { 1.0 } else { 0.75 } } else { 0.0 };
    sfx.rain_k = loud;
    sfx.rain = loud > 0.02;

    // ---- 每一滴 ----
    let vel = match kind {
        STORM => Vec3::new(4.5, -22.0, 1.5),
        RAIN => Vec3::new(1.6, -16.0, 0.4),
        SNOW => Vec3::new(0.8, -1.6, 0.2),
        _ => Vec3::new(0.6, -1.0, 0.3),
    };
    let t = pr.t;
    let mut i = 0;
    let mut splash_new = Vec::new();
    while i < pr.drops.len() {
        if i >= n {
            pr.drops.truncate(n);
            break;
        }
        let d = &mut pr.drops[i];
        if d.live {
            let mut v = vel;
            if kind == SNOW || kind == ASH {
                v.x += (t * 0.9 + d.ph).sin() * 0.7;
                v.z += (t * 0.7 + d.ph * 1.3).cos() * 0.7;
            }
            d.p += v * dt;
            let off = d.p - eye;
            let b = w.get(d.p.x.floor() as i32, d.p.y.floor() as i32, d.p.z.floor() as i32);
            if stops(b) {
                if (kind == RAIN || kind == STORM) && off.length_squared() < 14.0 * 14.0 {
                    splash_new.push(Vec3::new(d.p.x, d.p.y.floor() + if is_liquid(b) { 0.9 } else { 1.02 }, d.p.z));
                }
                d.live = false;
            } else if off.y < -BOTTOM || off.x.abs() > R || off.z.abs() > R {
                d.live = false;
            }
        }
        i += 1;
    }
    while pr.drops.len() < n {
        pr.drops.push(Drop { p: Vec3::ZERO, ph: 0.0, live: false });
    }
    // 落完的、跑出範圍的,從上面重新開始落(一開始散在整個高度,才不會一整排一起下來)
    let first = pr.amount < 0.999 || pr.t < 1.0;
    for i in 0..pr.drops.len() {
        if pr.drops[i].live {
            continue;
        }
        let (a, b, c, ph) = (pr.f(), pr.f(), pr.f(), pr.f());
        let x = eye.x + (a * 2.0 - 1.0) * R;
        let z = eye.z + (b * 2.0 - 1.0) * R;
        let y = if first { eye.y - BOTTOM + c * (TOP + BOTTOM) } else { eye.y + TOP - c * 3.0 };
        if open_above(w, x.floor() as i32, y.floor() as i32, z.floor() as i32) {
            pr.drops[i] = Drop { p: Vec3::new(x, y, z), ph: ph * 6.28, live: true };
        }
    }
    pr.splash.retain_mut(|s| {
        s.1 -= dt;
        s.1 > 0.0
    });
    pr.splash.extend(splash_new.into_iter().map(|p| (p, 0.22)));

    // ---- 閃電:雷雨時 6–20 秒打一次,在你周圍 15–70 格 ----
    pr.strikes.clear();
    pr.flash = (pr.flash - dt * 4.0).max(0.0);
    pr.bolts.retain_mut(|b| {
        b.life -= dt;
        b.life > 0.0
    });
    if here == STORM && pr.amount > 0.5 {
        pr.next_strike -= dt;
        if pr.next_strike <= 0.0 {
            pr.next_strike = 6.0 + pr.f() * 14.0;
            let a = pr.f() * std::f32::consts::TAU;
            let r = if pr.f() < BOLT_NEAR { pr.f() * 12.0 } else { 15.0 + pr.f() * 55.0 };
            let (x, z) = (eye.x + a.cos() * r, eye.z + a.sin() * r);
            let gy = ground(w, x.floor() as i32, z.floor() as i32) as f32;
            let hit = Vec3::new(x.floor() + 0.5, gy, z.floor() + 0.5);
            // 一道往下歪歪扭扭的光,從雲底到地上
            let mut pts = vec![Vec3::new(hit.x + (pr.f() - 0.5) * 6.0, crate::CLOUD_Y, hit.z + (pr.f() - 0.5) * 6.0)];
            let steps = 12;
            for s in 1..steps {
                let k = s as f32 / steps as f32;
                let base = pts[0].lerp(hit, k);
                pts.push(base + Vec3::new((pr.f() - 0.5) * 4.0, 0.0, (pr.f() - 0.5) * 4.0));
            }
            pts.push(hit);
            pr.bolts.push(Bolt { pts, life: 0.28 });
            pr.flash = pr.flash.max((1.0 - r / 90.0) * pr.out.max(0.25));
            // 聲音比光慢:遠的雷晚一點才聽到
            pr.thunder.push((r / 34.0, hit));
            pr.strikes.push(hit);
        }
    }
    let mut heard = Vec::new();
    pr.thunder.retain_mut(|(left, p)| {
        *left -= dt;
        if *left <= 0.0 {
            heard.push(*p);
            false
        } else {
            true
        }
    });
    for p in heard {
        // 太遠的聲音不會播,所以把它拉近到 30 格、方向不變(聽得出從哪邊來)
        let d = p - eye;
        let at = eye + d.normalize_or_zero() * d.length().min(30.0);
        sfx.at(crate::sound::Snd::Thunder, at.to_array());
    }

    // ---- 網格 ----
    let Some(mut mesh) = meshes.get_mut(&pr.mesh) else { return };
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let fwd = cam.forward().as_vec3();
    let right = cam.right().as_vec3();
    let up = cam.up().as_vec3();
    let night = 0.35 + 0.65 * crate::sun_now(clock.tod).1;
    let mut quad = |a: Vec3, b: Vec3, c: Vec3, d: Vec3, rgba: [f32; 4]| {
        let i = pos.len() as u32;
        pos.extend([a, b, c, d].map(|v| v.to_array()));
        col.extend([rgba; 4]);
        idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    };
    // 一條線(雨絲、閃電):朝著鏡頭的細長方形
    let line = |q: &mut dyn FnMut(Vec3, Vec3, Vec3, Vec3, [f32; 4]), a: Vec3, b: Vec3, wd: f32, rgba: [f32; 4]| {
        let dir = (b - a).normalize_or_zero();
        let side = dir.cross(a - eye).normalize_or_zero() * wd * 0.5;
        q(a - side, a + side, b + side, b - side, rgba);
    };
    for d in pr.drops.iter().filter(|d| d.live) {
        let off = d.p - eye;
        if off.dot(fwd) < 0.2 {
            continue; // 在背後
        }
        let dist = off.length();
        // 遠的淡掉;貼在眼前的也淡掉(不然一滴就是一大條)
        let fade = (1.0 - dist / (R * 1.1)).clamp(0.0, 1.0) * ((dist - 0.8) / 1.5).clamp(0.0, 1.0);
        match kind {
            RAIN | STORM => {
                let len = if kind == STORM { 0.9 } else { 0.7 };
                let tail = d.p - vel.normalize() * len;
                line(&mut quad, d.p, tail, 0.03, [0.72 * night, 0.78 * night, 0.9 * night, 0.42 * fade]);
            }
            SNOW => {
                let s = 0.07;
                quad(d.p - right * s - up * s, d.p + right * s - up * s, d.p + right * s + up * s, d.p - right * s + up * s, [0.95 * night, 0.97 * night, night, 0.9 * fade]);
            }
            _ => {
                // 火山灰:灰黑的屑,偶爾一顆還在發光的火星
                let s = 0.07;
                let ember = d.ph < 0.5;
                let c = if ember { [1.0, 0.45, 0.12, 0.9 * fade] } else { [0.5 * night, 0.47 * night, 0.45 * night, 0.9 * fade] };
                quad(d.p - right * s - up * s, d.p + right * s - up * s, d.p + right * s + up * s, d.p - right * s + up * s, c);
            }
        }
    }
    for (p, life) in &pr.splash {
        // 水花:落地的地方一圈小小的、平平的
        let k = 1.0 - life / 0.22;
        let s = 0.08 + 0.16 * k;
        let c = [0.8 * night, 0.85 * night, 0.95 * night, 0.5 * (1.0 - k)];
        let (x, z) = (Vec3::X * s, Vec3::Z * s);
        quad(*p - x - z, *p + x - z, *p + x + z, *p - x + z, c);
    }
    for b in &pr.bolts {
        let on = (b.life * 40.0).sin() > -0.3; // 一閃一閃
        if !on {
            continue;
        }
        for s in b.pts.windows(2) {
            line(&mut quad, s[0], s[1], 0.45, [0.92, 0.95, 1.0, 1.0]);
            line(&mut quad, s[0], s[1], 1.6, [0.7, 0.78, 1.0, 0.25]);
        }
    }
    let n = pos.len();
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    mesh.insert_indices(Indices::U32(idx));
}
