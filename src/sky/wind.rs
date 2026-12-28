//! 五道風:打倒一區的 Boss,那一區就開始起風。草和樹葉會搖,花瓣、葉子、沙、火星、冰屑跟著飄,一陣一陣的。
//! 還沒打倒的地區跟以前一樣安靜。哪幾道風回來了只看 `Story.boss_beaten`(存檔本來就有);客人的由房主在 `env` 裡告訴他。
//! 風只管好看、好聽,不影響玩法。
//! 第一道風回來之後可以叫風帶路(`call`,G 鍵):往要去的地方吹 8 秒,金色的線飛過去。要去哪由 `goal` 照順序挑。

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::arena;
use crate::items::{self, Id};
use crate::sound::Snd;
use crate::village::Quests;
use crate::weather::open_above;
use crate::world::World;

/// 平常的風多大(一陣大的加到 1)
const CALM: f32 = 0.35;
/// 兩陣大的隔幾秒、一陣吹幾秒
const GAP: [f32; 2] = [9.0, 20.0];
const GUST: f32 = 4.5;
/// 那道風剛回來:連續吹幾秒大的
const FIRST: f32 = 14.0;
/// 叫風帶路:吹幾秒、離多近算到了
const LEAD: f32 = 8.0;
const NEAR: f32 = 10.0;
/// 平常往哪吹(跟雲一樣往 +x,偏一點點)
const EAST: Vec2 = Vec2::new(0.966, 0.259);
/// 最多飄幾片、幾條風的線
const BITS: usize = 420;
const LINES: usize = 10;
/// 身邊多遠的範圍有東西在飄(水平)、多高
const R: f32 = 14.0;
const LOW: f32 = -4.0;
const HIGH: f32 = 8.0;
/// 一條風的線有幾段、每段多長(秒)
const SEG: usize = 18;
const STEP: f32 = 0.055;

/// 比這小的是沙、火星、冰屑(畫成細細的一條,不是會翻的片)
const THIN: f32 = 0.056;

/// 飄著的一片
struct Bit {
    p: Vec3,
    /// 每片不同的相位(怎麼晃、怎麼翻)和大小、顏色
    ph: f32,
    size: f32,
    col: [f32; 3],
    /// 自己會亮(火星、冰屑)
    glow: bool,
    /// 飄了多久、可以飄多久
    t: f32,
    life: f32,
}

/// 一條風的線:淡淡的白線往前捲過去
struct Line {
    /// 走過的點,新的在後面
    pts: Vec<Vec3>,
    p: Vec3,
    ph: f32,
    t: f32,
    life: f32,
    /// 帶路的那種(金色)
    lead: bool,
}

#[derive(Resource)]
pub struct Wind {
    /// 回來的風(一個位元一個地區)。None:剛進遊戲,還沒看過存檔
    pub back: Option<u8>,
    /// 現在吹多大 0..1(沒有風的地方慢慢停下來)
    pub k: f32,
    /// 往哪吹(水平的單位向量,x 和 z)
    pub dir: Vec2,
    /// 著色器的草浪走到哪(風越大走越快,所以要自己累加)
    pub wave: f32,
    /// 這一陣大的還剩幾秒、幾秒後再來一陣
    gust: f32,
    next: f32,
    /// 正在帶路:往哪裡、還剩幾秒
    lead: Option<([f32; 2], f32)>,
    /// 上次看到地圖上選的旗子
    flag: Option<[i32; 2]>,
    /// 這次開遊戲叫過風帶路了(畫面上不用再教)
    pub used: bool,
    bits: Vec<Bit>,
    lines: Vec<Line>,
    /// 還欠幾片沒放(一幀放不到一片時先記著)
    owe: f32,
    rng: u32,
    mesh: Handle<Mesh>,
}

impl Default for Wind {
    fn default() -> Self {
        Wind { back: None, k: 0.0, dir: EAST, wave: 0.0, gust: 0.0, next: 4.0, lead: None, flag: None, used: false, bits: Vec::new(), lines: Vec::new(), owe: 0.0, rng: 0x2f6e_2b1d, mesh: Handle::default() }
    }
}

impl Wind {
    fn f(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 16_777_216.0
    }
    /// 給著色器的:往哪吹、多大、草浪走到哪
    pub fn uniform(&self) -> Vec4 {
        Vec4::new(self.dir.x, self.dir.y, self.k, self.wave)
    }
    /// 正在帶路往哪裡
    #[cfg(test)]
    pub fn leading(&self) -> Option<[f32; 2]> {
        self.lead.map(|x| x.0)
    }
    /// 空中有幾片東西在飄
    #[cfg(test)]
    pub fn flying(&self) -> usize {
        self.bits.len()
    }
}

/// 這個地區、這個季節飄的是什麼:兩種顏色、多大、會不會亮。
/// 地區 0 草原、1 森林、2 砂丘、3 火山、4 雪山;季節 0 春、1 夏、2 秋、3 冬
fn look(region: usize, season: usize) -> ([[f32; 3]; 2], f32, bool) {
    match (region, season) {
        (0, 0) => ([[1.0, 0.72, 0.82], [1.0, 0.88, 0.92]], 0.095, false),
        (0, 1) => ([[0.62, 0.82, 0.42], [0.98, 0.98, 0.92]], 0.06, false),
        (0, 2) => ([[0.94, 0.55, 0.22], [0.86, 0.33, 0.2]], 0.095, false),
        (0, _) => ([[0.98, 0.95, 0.96], [0.95, 0.62, 0.7]], 0.06, false),
        (1, 2) => ([[0.92, 0.72, 0.26], [0.78, 0.5, 0.2]], 0.08, false),
        (1, _) => ([[0.42, 0.62, 0.3], [0.68, 0.8, 0.42]], 0.08, false),
        (2, _) => ([[0.95, 0.83, 0.55], [0.85, 0.68, 0.4]], 0.035, false),
        (3, _) => ([[1.0, 0.52, 0.16], [1.0, 0.3, 0.12]], 0.04, true),
        _ => ([[0.86, 0.95, 1.0], [0.7, 0.86, 1.0]], 0.04, true),
    }
}

/// 畫花瓣和風的線的那個實體(沒風就藏起來)
#[derive(Component)]
pub struct Blowing;

pub fn setup(mut commands: Commands, meshes: Res<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mesh = meshes.reserve_handle();
    let mat = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        double_sided: true,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((Blowing, Mesh3d(mesh.clone()), MeshMaterial3d(mat), Transform::default(), Visibility::Hidden, NoFrustumCulling, NotShadowCaster, NotShadowReceiver));
    // 截圖用(VOXEL_WIND):一直吹大的
    let gust = if std::env::var_os("VOXEL_WIND").is_some() { 600.0 } else { 0.0 };
    commands.insert_resource(Wind { mesh, gust, ..default() });
}

/// 風要帶你去哪
#[derive(Debug, PartialEq)]
pub struct Goal {
    pub at: [f32; 2],
    pub n: String,
}

/// 照順序挑:地圖上選的旗子、手上看過的藏寶圖、手上召喚石的祭壇、村長的主線(可以交了或還沒接就是村長)。
/// chief:村長站的地方
pub fn goal(atlas: &crate::atlas::Atlas, held: items::Slot, quests: &Quests, count: &dyn Fn(Id) -> u32, story: &crate::Story, tg: &crate::terrain::Gen, chief: Option<[f32; 2]>, me: [f32; 3]) -> Option<Goal> {
    let mid = |[x, z]: [i32; 2]| [x as f32 + 0.5, z as f32 + 0.5];
    if let Some(p) = atlas.to
        && let Some(m) = atlas.marks.iter().find(|m| [m.x, m.z] == p)
    {
        return Some(Goal { at: mid(p), n: m.n.clone() });
    }
    if held.id == items::TREASURE_MAP
        && let Some(p) = crate::treasure::spot(held.g, me)
    {
        return Some(Goal { at: mid(p), n: "寶藏".into() });
    }
    // 第 r 區的祭壇:蓋好的,或預定要蓋的;黃泉是地面上的鳥居
    let altar = |r: usize| {
        if r == arena::YOMI {
            return Some(Goal { at: mid(tg.yomi()?.door()), n: "通往黃泉的鳥居".into() });
        }
        if r == arena::SKY {
            // 在下面就先帶到石階口,上了島才帶到鏡子
            let s = tg.nameless();
            let at = if s.near(me, 40.0) { [s.x, s.z] } else { s.foot() };
            return Some(Goal { at: mid(at), n: if at == s.foot() { "往天上的石階".into() } else { arena::place(r).into() } });
        }
        let at = story.arenas.iter().find(|a| a.r == r).map(|a| a.base()).map(|b| [b[0], b[2]]).or_else(|| story.plan.get(r).copied().flatten().map(mid))?;
        Some(Goal { at, n: format!("{}的祭壇", items::BOSS_N[r]) })
    };
    if let Some(r) = (held.id as usize).checked_sub(items::BOSS0 as usize).filter(|&r| r < items::BOSS_N.len()) {
        return altar(r);
    }
    let home = || Some(Goal { at: chief?, n: "村長".into() });
    match quests.list.iter().find(|q| q.id.starts_with('m')) {
        Some(q) if Quests::ready(q, count) => home(),
        Some(q) if matches!(q.id[1..].parse(), Ok(crate::mirror::DUSK | crate::cloud::HEAVEN)) => {
            let s = tg.nameless();
            if s.near(me, 40.0) { Some(Goal { at: [s.gate()[0], s.gate()[2]], n: "黑色的鳥居".into() }) } else { altar(arena::SKY) }
        }
        Some(q) if q.id[1..].parse() == Ok(crate::faceless::WALK) => {
            let s = tg.nameless();
            match (q.step, s.near(me, 40.0)) {
                (0, true) => Some(Goal { at: [s.gate()[0], s.gate()[2]], n: "黑色的鳥居".into() }),
                (0, false) => altar(arena::SKY),
                _ => Some(Goal { at: home()?.at, n: "櫻花村".into() }),
            }
        }
        Some(q) => altar(q.id[1..].parse().ok()?),
        None if (quests.ch as usize) < crate::village::MAIN => home(),
        None => None,
    }
}

/// 按 G(手把在地上按右搖桿),或在地圖上選了一支旗子:讓風往那裡吹
pub fn call(
    (keys, pads): (Res<ButtonInput<KeyCode>>, Query<&Gamepad>),
    (mut wind, mut atlas, mut inv, mut sfx): (ResMut<Wind>, ResMut<crate::atlas::Atlas>, ResMut<crate::ui::Inv>, ResMut<crate::sfx::Sfx>),
    (story, quests, terrain, health): (Res<crate::Story>, Res<Quests>, Res<crate::Terrain>, Res<crate::mobs::Health>),
    folk: crate::people::Folk,
    me: Single<&crate::Me>,
) {
    let w = &mut *wind;
    let p = me.body.pos;
    // 地圖上剛選了旗子(不要了的不算)
    let picked = atlas.to != w.flag && atlas.to.is_some();
    w.flag = atlas.to;
    let key = !inv.open && (crate::bind::Act::Wind.hit(&keys) || (!me.body.flying && pads.iter().any(|g| g.just_pressed(GamepadButton::RightThumb))));
    if !(key || picked) || health.dead {
        return;
    }
    if story.boss_beaten == 0 {
        inv.show_hint("現在沒有風。打倒一隻 Boss,風才會回來帶路", 2.4);
        return;
    }
    if p[1] < 0.0 {
        inv.show_hint("地底沒有風,回到地面上再試", 2.0);
        return;
    }
    let chief = crate::people::spots(&story, &folk).first().map(|s| [s.x, s.z]);
    let Some(g) = goal(&atlas, inv.held_slot(), &quests, &|id| inv.bag.count(id), &story, &terrain.0, chief, p) else {
        inv.show_hint(format!("風不知道你要去哪:在大地圖({})上選一支旗子", crate::bind::Act::Map.name()), 2.4);
        return;
    };
    w.used = true;
    let (dx, dz) = (g.at[0] - p[0], g.at[1] - p[2]);
    let d = dx.hypot(dz);
    if d < NEAR {
        inv.toast(format!("{}就在這裡", g.n));
        // 旗子到了就不用再帶
        (atlas.to, w.flag, w.lead) = (None, None, None);
        return;
    }
    inv.toast(format!("風往{}吹:{},約 {} 格", arena::dir8(dx, dz), g.n, d.round() as i32));
    w.lead = Some((g.at, LEAD));
    sfx.play(Snd::Breeze);
}

/// 每一幀:你站的地區有沒有風、多大、往哪吹;一陣大的來的時候有聲音
pub fn tick(
    time: Res<Time>,
    mut wind: ResMut<Wind>,
    (story, clock, terrain, world): (Res<crate::Story>, Res<crate::Clock>, Res<crate::Terrain>, Res<World>),
    mut sfx: ResMut<crate::sfx::Sfx>,
    inv: Res<crate::ui::Inv>,
    me: Single<&crate::Me>,
) {
    let dt = time.delta_secs().min(0.1);
    let w = &mut *wind;
    let p = me.body.pos;
    let reg = terrain.0.region_at_world(p[0].floor() as i32, p[2].floor() as i32).min(4);
    let here = |b: u8| b >> reg & 1 == 1;
    let was = w.back.replace(story.boss_beaten).unwrap_or(story.boss_beaten);
    let first = here(story.boss_beaten) && !here(was);
    if first {
        w.gust = FIRST;
        sfx.play(Snd::Breeze);
        sfx.play(Snd::Bell);
    }
    // 地底沒有風;無名神社在有名字之前也沒有(風到那裡就不見了),有名字之後一直吹
    let shrine = terrain.0.nameless().near(p, 30.0);
    let named = story.boss_beaten >> arena::SKY & 1 == 1;
    let on = if shrine { named } else { here(story.boss_beaten) && p[1] >= 0.0 };
    if shrine {
        w.lead = None;
        w.gust = if named { 1.0 } else { 0.0 };
    }
    w.gust = (w.gust - dt).max(0.0);
    if on && w.gust <= 0.0 {
        w.next -= dt;
        if w.next <= 0.0 {
            w.next = GAP[0] + w.f() * (GAP[1] - GAP[0]);
            w.gust = GUST;
            // 屋簷下、洞裡聽不到
            if open_above(&world, p[0].floor() as i32, p[1].floor() as i32 + 2, p[2].floor() as i32) {
                sfx.play(Snd::Breeze);
            }
            // 村子裡:風鈴跟著響
            if let Some(q) = story.squares.iter().find(|q| Some(q.k) == story.here) {
                let (a, r) = (w.f() * std::f32::consts::TAU, 6.0 + w.f() * 10.0);
                sfx.at(Snd::Bell, [q.x as f32 + a.cos() * r, q.y as f32 + 3.0, q.z as f32 + a.sin() * r]);
            }
        }
    }
    // 大的一陣慢慢起來、慢慢停
    // 帶路的風:還沒有風的地區也吹得到(看著面板的時候不算時間)
    if let Some((_, t)) = &mut w.lead {
        *t -= if inv.open { 0.0 } else { dt };
        if *t <= 0.0 || p[1] < 0.0 {
            w.lead = None;
        }
    }
    let to = match (on, w.gust > 0.0 || w.lead.is_some()) {
        _ if w.lead.is_some() => 1.0,
        (false, _) => 0.0,
        (true, true) => 1.0,
        (true, false) => CALM,
    };
    w.k += (to - w.k) * (dt / if w.lead.is_some() { 0.3 } else if to > w.k { 0.9 } else { 1.8 }).min(1.0);
    if w.k < 0.003 && to == 0.0 {
        w.k = 0.0;
    }
    // 方向慢慢晃,不會一直一模一樣
    let a = (clock.cloud_t * 0.02).sin() * 0.35;
    let (to, fast) = match w.lead {
        Some((at, _)) => (Vec2::new(at[0] - p[0], at[1] - p[2]).normalize_or(EAST), 4.0),
        None => (Vec2::from_angle(a).rotate(EAST), 0.8),
    };
    // 剛好轉到正對面時會停在中間(平均是 0),先偏一點點
    let from = if w.dir.dot(to) < -0.98 { w.dir.rotate(Vec2::from_angle(0.3)) } else { w.dir };
    w.dir = (from + (to - from) * (dt * fast).min(1.0)).normalize_or(to);
    w.wave = (w.wave + dt * (0.5 + 2.4 * w.k)) % 1000.0;
}

/// 每一幀:飄的東西往前走,重做一次網格
pub fn draw(
    time: Res<Time>,
    (mut wind, world, clock, terrain): (ResMut<Wind>, Res<World>, Res<crate::Clock>, Res<crate::Terrain>),
    cam: Single<&Transform, With<crate::Me>>,
    mut vis: Single<&mut Visibility, With<Blowing>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let dt = time.delta_secs().min(0.1);
    let w = &mut *wind;
    let eye = cam.translation;
    let reg = terrain.0.region_at_world(eye.x.floor() as i32, eye.z.floor() as i32).min(4) as usize;
    let dir = Vec3::new(w.dir.x, 0.0, w.dir.y);
    let side = Vec3::new(-w.dir.y, 0.0, w.dir.x);
    // 擋得住的方塊裡、水裡、屋頂下面、地底都沒有
    let free = |p: Vec3| {
        let (x, y, z) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        let b = world.get(x, y, z);
        !crate::block::solid(b) && !crate::block::is_liquid(b)
    };
    let open = |p: Vec3| p.y >= 0.0 && free(p) && open_above(&world, p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);

    // ---- 花瓣:從上風處進來,一邊晃一邊往前飄 ----
    let speed = 1.4 + 6.5 * w.k;
    // 下雨下雪時天上已經很多東西了,少放一點
    let busy = 1.0 - 0.6 * clock.look.ov;
    w.owe = if w.k > 0.0 { (w.owe + dt * 170.0 * w.k * w.k * busy).min(12.0) } else { 0.0 };
    let (cols, size, glow) = look(reg, clock.season());
    while w.owe >= 1.0 {
        w.owe -= 1.0;
        if w.bits.len() >= BITS {
            continue;
        }
        let (a, b, c, d, e, f) = (w.f(), w.f(), w.f(), w.f(), w.f(), w.f());
        let at = eye - dir * (R * (0.15 + 0.85 * a)) + side * ((b * 2.0 - 1.0) * R) + Vec3::Y * (LOW + c * (HIGH - LOW));
        if open(at) {
            w.bits.push(Bit { p: at, ph: d * 40.0, size: size * (0.7 + 0.6 * e), col: cols[(f < 0.4) as usize], glow, t: 0.0, life: 4.0 + 3.0 * d });
        }
    }
    w.bits.retain_mut(|b| {
        b.t += dt;
        let s = b.t * 2.1 + b.ph;
        let v = dir * speed * (0.8 + 0.2 * (s * 0.7).sin()) + side * (s * 0.9).sin() * 1.1 + Vec3::Y * ((s * 1.3).sin() * 0.9 - 0.25);
        let to = b.p + v * dt;
        let off = to - eye;
        b.p = to;
        b.t < b.life && off.length_squared() < 26.0 * 26.0 && free(to)
    });

    // ---- 風的線:一陣大的才有,偶爾捲一圈 ----
    let lead = w.lead.is_some();
    if w.k > 0.6 && w.lines.len() < LINES * (1 + lead as usize) && w.f() < dt * if lead { 14.0 } else { 5.0 } {
        let (a, b, c, d) = (w.f(), w.f(), w.f(), w.f());
        // 帶路的從你身邊往前飛,看得出是哪一邊
        let (back, wide) = if lead { (6.0 * a - 3.0, 5.0) } else { (4.0 + 8.0 * a, 10.0) };
        let at = eye - dir * back + side * ((b * 2.0 - 1.0) * wide) + Vec3::Y * if lead { -0.6 + 3.4 * c } else { -1.0 + 4.5 * c };
        if open(at) {
            w.lines.push(Line { pts: vec![at], p: at, ph: d * 6.28, t: 0.0, life: 1.6 + a, lead });
        }
    }
    w.lines.retain_mut(|l| {
        l.t += dt;
        // 走到一半繞一個圈(帶路的不繞,一直往前,方向才清楚)
        let turn = if l.lead { 0.0 } else { ((l.t / l.life - 0.45) / 0.3).clamp(0.0, 1.0) };
        let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
        let curl = if turn > 0.0 && turn < 1.0 { (dir * (c - 1.0) + Vec3::Y * s) * 7.0 } else { Vec3::ZERO };
        let v = dir * 11.0 + Vec3::Y * (l.t * 2.6 + l.ph).sin() * if l.lead { 0.8 } else { 1.3 } + side * (l.t * 1.9 + l.ph).cos() * 1.0 + curl;
        l.p += v * dt;
        let gone = l.t >= l.life || !free(l.p);
        if gone {
            // 停住,尾巴一節一節收回來
            l.t = l.t.max(l.life);
            let n = ((dt / STEP).ceil() as usize).min(l.pts.len());
            l.pts.drain(..n);
        } else {
            l.pts.push(l.p);
            // 照時間留最後 SEG 段(幀數高的時候點比較密)
            let keep = ((SEG as f32 * STEP) / dt.max(0.001)) as usize;
            let extra = l.pts.len().saturating_sub(keep.clamp(2, 160));
            l.pts.drain(..extra);
        }
        l.pts.len() > 1 || !gone
    });

    // ---- 網格 ----
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let light = 0.3 + 0.7 * crate::sun_now(clock.tod).1 * clock.dim();
    for b in &w.bits {
        let dist = b.p.distance(eye);
        let fade = (b.t * 2.0).min(1.0) * ((b.life - b.t) * 1.5).min(1.0) * ((dist - 1.6) / 2.0).clamp(0.0, 1.0) * (1.0 - (dist - 16.0) / 10.0).clamp(0.0, 1.0);
        if fade <= 0.0 {
            continue;
        }
        // 翻來翻去的小片
        let q = Quat::from_euler(EulerRot::YXZ, b.ph + b.t * 1.7, b.t * 3.1 + b.ph * 2.0, b.t * 2.3);
        let (u, v) = if b.size < THIN {
            // 沙、火星、冰屑:順著風拉長的一小條,永遠正面朝著你
            (dir * b.size * (1.0 + 5.0 * w.k), dir.cross(b.p - eye).normalize_or_zero() * b.size * 0.3)
        } else {
            (q * Vec3::X * b.size, q * Vec3::Z * b.size * 0.68)
        };
        // 火星、冰屑一閃一閃
        let l = if b.glow { 0.75 + 0.25 * (b.t * 9.0 + b.ph).sin() } else { light };
        let i = pos.len() as u32;
        // 菱形:看起來像花瓣、葉子,不像紙片
        pos.extend([b.p - u, b.p - v, b.p + u, b.p + v].map(|p| p.to_array()));
        let c = b.col.map(|c| (c * l).powf(2.2));
        col.extend([[c[0], c[1], c[2], 0.95 * fade]; 4]);
        idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    for l in &w.lines {
        let n = l.pts.len();
        for (k, s) in l.pts.windows(2).enumerate() {
            let along = (s[1] - s[0]).normalize_or_zero();
            let wide = |p: Vec3| along.cross(p - eye).normalize_or_zero() * if l.lead { 0.026 } else { 0.018 };
            // 頭尾都淡淡的,貼在眼前的也淡掉(不然就是一大條)
            let a = |j: usize, p: Vec3| (j as f32 / n as f32 * std::f32::consts::PI).sin() * 0.45 * light * ((p.distance(eye) - if l.lead { 1.0 } else { 2.5 }) / 3.0).clamp(0.0, 1.0);
            let i = pos.len() as u32;
            pos.extend([s[0] - wide(s[0]), s[0] + wide(s[0]), s[1] + wide(s[1]), s[1] - wide(s[1])].map(|p| p.to_array()));
            let ([r, g, b], more) = if l.lead { ([1.0, 0.56, 0.1], 2.1) } else { ([1.0; 3], 1.0) };
            let (a0, a1) = ([r, g, b, (a(k, s[0]) * more).min(1.0)], [r, g, b, (a(k + 1, s[1]) * more).min(1.0)]);
            col.extend([a0, a0, a1, a1]);
            idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
    }
    // 沒東西可畫就藏起來,不送空的網格(Bevy 每收到一次就印一行警告)
    if pos.is_empty() {
        vis.set_if_neq(Visibility::Hidden);
        return;
    }
    vis.set_if_neq(Visibility::Inherited);
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; pos.len()]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    mesh.insert_indices(Indices::U32(idx));
    let _ = meshes.insert(&w.mesh, mesh);
}
