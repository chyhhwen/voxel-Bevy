//! 翅膀(飾品):村長見面送的雛翼,和照村長主線順序用 Boss 素材一級一級鍛造的五種。
//! 戴著就能飛:連按兩下空白鍵起飛,空白鍵往上、Shift 往下,飛的時候不扣任何東西;
//! 越高級飛越快、能離地越高。Boss 石台和地下城裡飛不起來(飛進去會慢慢滑翔到地上,不摔傷)。
//! 起飛時鏡頭拉到背後變成第三人稱,看得到自己的身體、盔甲和拍動的翅膀;落地切回第一人稱。

use bevy::prelude::*;

use crate::gear::{self, Worn};
use crate::gesture;
use crate::items::{DARK_CORE, Id, MAT0};
use crate::people::{self, Pose};
use crate::world::World;
use crate::Me;

/// 雛翼的編號;第 t 級是 WING0 + t
pub const WING0: Id = 880;
/// 不能飛的地方:滑翔往下掉最快這麼快(格/秒,摔傷要 12 以上)
pub const GLIDE: f32 = 3.0;
/// 第三人稱:鏡頭在背後幾格
pub const BACK: f32 = 5.0;
/// 第三人稱鏡頭比眼睛高多少(自己在畫面偏下,看得到前面)
pub const LIFT: f32 = 0.5;
/// 合成一級要的那區素材、暗核
pub const NEED_MAT: u16 = 6;
pub const NEED_CORE: u16 = 4;

pub struct Tier {
    pub n: &'static str,
    /// 飛行速度(格/秒;走路 5)
    pub speed: f32,
    /// 最高離地幾格;0 = 世界最高處
    pub up: f32,
    /// 翅膀根部、尖端的顏色
    pub col: [[f32; 3]; 2],
    /// 幾片羽毛、多長
    pub feathers: usize,
    pub len: f32,
    pub sell: u32,
}

pub static TIERS: [Tier; 6] = [
    Tier { n: "雛翼", speed: 5.0, up: 4.0, col: [[0.93, 0.91, 0.86], [0.76, 0.82, 0.92]], feathers: 3, len: 0.42, sell: 0 },
    Tier { n: "傘紙之翼", speed: 6.0, up: 8.0, col: [[0.6, 0.18, 0.16], [0.94, 0.46, 0.36]], feathers: 4, len: 0.56, sell: 60 },
    Tier { n: "天狗之翼", speed: 7.0, up: 14.0, col: [[0.1, 0.1, 0.13], [0.34, 0.38, 0.54]], feathers: 5, len: 0.7, sell: 90 },
    Tier { n: "琥珀之翼", speed: 8.0, up: 22.0, col: [[0.72, 0.42, 0.1], [1.0, 0.84, 0.38]], feathers: 5, len: 0.82, sell: 120 },
    Tier { n: "熔岩之翼", speed: 10.0, up: 32.0, col: [[0.22, 0.1, 0.09], [1.0, 0.5, 0.1]], feathers: 6, len: 0.94, sell: 160 },
    Tier { n: "寒冰之翼", speed: 12.0, up: 0.0, col: [[0.5, 0.72, 0.95], [0.93, 0.98, 1.0]], feathers: 7, len: 1.08, sell: 200 },
];

/// 是第幾級的翅膀
pub fn tier_of(id: Id) -> Option<usize> {
    let t = id.checked_sub(WING0)? as usize;
    (t < TIERS.len()).then_some(t)
}

/// 身上戴的翅膀(背那一格)
pub fn worn_tier(w: &Worn) -> Option<usize> {
    tier_of(w.s[crate::gear::BACK].id)
}

/// 物品說明
pub fn how(t: usize) -> String {
    let k = &TIERS[t];
    let up = if k.up > 0.0 { format!("最高離地 {} 格", k.up) } else { "能飛到世界最高處".into() };
    format!("翅膀(飾品):戴上後{} · 速度 {} · {up}", keys_text(), k.speed)
}

/// 怎麼飛(照現在的按鍵設定)
pub fn keys_text() -> String {
    use crate::bind::Act;
    format!("按 {} 起飛,{} 往上、{} 往下", Act::Fly.name(), Act::Jump.name(), Act::Run.name())
}

/// 第 t 級(1..5)的合成:前一級翅膀 + 那區的素材 + 暗核
pub fn recipe(t: usize) -> [(Id, u16); 3] {
    [(WING0 + t as Id - 1, 1), (MAT0 + t as Id - 1, NEED_MAT), (DARK_CORE, NEED_CORE)]
}

/// 飛的時候腳最高能到哪(地面 + 離地幾格;寒冰之翼不限)
pub fn ceil(w: &World, pos: [f32; 3], t: usize) -> f32 {
    let up = TIERS[t].up;
    if up <= 0.0 {
        return f32::MAX;
    }
    let (x, z) = (pos[0].floor() as i32, pos[2].floor() as i32);
    let mut y = (pos[1].floor() as i32).min(crate::world::CH as i32 - 1);
    while y > crate::world::Y0 && w.get(x, y, z) == crate::block::AIR {
        y -= 1;
    }
    (y + 1) as f32 + up
}

/// 這裡不能飛:Boss 石台(圍牆往外 2 格,多高都算)和地下城裡面
pub fn no_fly(story: &crate::Story, p: [f32; 3]) -> bool {
    let arena = story.arenas.iter().any(|a| {
        let b = a.base();
        (p[0] - b[0]).hypot(p[2] - b[2]) <= a.w as f32 + 2.0 && p[1] > b[1] - 8.0 && (a.r != crate::arena::YOMI || p[1] < b[1] + 14.0)
    });
    arena || story.dungeons.iter().any(|d| in_dungeon(d, p))
}

/// 在地下城裡面:入口到寶箱房那一塊、入口那階以下
pub fn in_dungeon(d: &crate::dungeon::Dun, p: [f32; 3]) -> bool {
    const PAD: f32 = 8.0;
    let (x0, x1) = (d.e[0].min(d.t[0]) as f32 - PAD, d.e[0].max(d.t[0]) as f32 + 1.0 + PAD);
    let (z0, z1) = (d.e[2].min(d.t[2]) as f32 - PAD, d.e[2].max(d.t[2]) as f32 + 1.0 + PAD);
    (x0..x1).contains(&p[0]) && (z0..z1).contains(&p[2]) && p[1] >= d.t[1] as f32 - 3.0 && p[1] < d.e[1] as f32
}

// ---- 樣子:翅膀 + 盔甲,一個數字就能傳給一起玩的人 ----

/// 樣子:位元 0–3 翅膀(0 沒有、1 = 雛翼…),4–7 兜、8–11 胴、12–15 脛當的套裝(0 沒穿、套裝 + 1)
pub fn look(w: &Worn) -> u16 {
    let wing = worn_tier(w).map_or(0, |t| t + 1) as u16;
    let mut v = wing;
    for k in 0..3 {
        let s = gear::of(w.s[k].id).map_or(0, |(s, _)| s + 1) as u16;
        v |= s.min(15) << (4 + k * 4);
    }
    v
}
/// 翅膀第幾級
pub fn look_wing(v: u16) -> Option<usize> {
    let t = (v & 15) as usize;
    (t >= 1 && t <= TIERS.len()).then(|| t - 1)
}
/// 兜、胴、脛當各是哪一套
pub fn look_armor(v: u16) -> [Option<usize>; 3] {
    [0, 1, 2].map(|k| {
        let s = (v >> (4 + k * 4) & 15) as usize;
        (s >= 1 && s <= gear::SETS.len()).then(|| s - 1)
    })
}

/// 翅膀的方塊(左翅膀第 6 組、右翅膀第 7 組;顏色欄 20 + 級數)。
/// 一根骨架往外伸、尖端往上勾,下面幾片羽毛一片比一片短
pub fn wing_boxes(t: usize) -> Vec<[f32; 8]> {
    let k = &TIERS[t];
    let c = 20.0 + t as f32;
    let (z0, z1) = (-0.2, -0.165);
    let mut half: Vec<[f32; 6]> = Vec::new();
    let x0 = 0.06;
    let top = 1.46;
    // 骨架
    half.push([x0, top - 0.06, z0 - 0.005, x0 + k.len, top, z1 + 0.005]);
    // 尖端往上勾
    half.push([x0 + k.len - 0.08, top, z0, x0 + k.len, top + 0.06 + 0.04 * t as f32, z1]);
    // 羽毛
    let h = 0.075 + 0.006 * t as f32;
    for i in 0..k.feathers {
        let l = k.len * (0.94 - 0.8 * i as f32 / (k.feathers as f32 + 1.2));
        let y1 = top - 0.06 - i as f32 * h * 0.92;
        half.push([x0 + 0.02, y1 - h, z0 + 0.004, x0 + 0.02 + l, y1, z1 - 0.004]);
    }
    // 天狗:兩片八手葉(天狗的羽扇);寒冰:骨架上三根冰晶;熔岩:兩片尖角
    match t {
        2 => {
            half.push([x0 + k.len * 0.35, top, z0 + 0.006, x0 + k.len * 0.5, top + 0.07, z1 - 0.006]);
            half.push([x0 + k.len * 0.62, top, z0 + 0.006, x0 + k.len * 0.74, top + 0.05, z1 - 0.006]);
        }
        4 => {
            half.push([x0 + k.len * 0.5, top, z0, x0 + k.len * 0.56, top + 0.09, z1]);
            half.push([x0 + k.len * 0.75, top, z0, x0 + k.len * 0.8, top + 0.07, z1]);
        }
        5 => {
            for (f, hh) in [(0.3, 0.1), (0.52, 0.16), (0.72, 0.11)] {
                half.push([x0 + k.len * f, top, z0 + 0.004, x0 + k.len * f + 0.045, top + hh, z1 - 0.004]);
            }
        }
        _ => {}
    }
    let mut out = Vec::new();
    for b in &half {
        // 右翅膀(+x,第 7 組)、左翅膀(−x,第 6 組)
        out.push([b[0], b[1], b[2], b[3], b[4], b[5], c, 7.0]);
        out.push([-b[3], b[1], b[2], -b[0], b[4], b[5], c, 6.0]);
    }
    out
}

/// 盔甲的方塊(顏色欄 10 + 套裝):兜蓋住頭頂和後腦、胴加兩邊護肩、兩隻脛當
pub fn armor_boxes(a: [Option<usize>; 3]) -> Vec<[f32; 8]> {
    let mut out = Vec::new();
    if let Some(s) = a[0] {
        let c = 10.0 + s as f32;
        out.push([-0.25, 1.66, -0.25, 0.25, 1.88, 0.25, c, 5.0]);
        out.push([-0.25, 1.4, -0.25, 0.25, 1.66, -0.2, c, 5.0]);
        out.push([-0.25, 1.5, -0.2, -0.235, 1.66, 0.16, c, 5.0]);
        out.push([0.235, 1.5, -0.2, 0.25, 1.66, 0.16, c, 5.0]);
    }
    if let Some(s) = a[1] {
        let c = 10.0 + s as f32;
        out.push([-0.255, 0.8, -0.145, 0.255, 1.35, 0.145, c, 0.0]);
        out.push([-0.48, 1.17, -0.14, -0.235, 1.38, 0.14, c, 3.0]);
        out.push([0.235, 1.17, -0.14, 0.48, 1.38, 0.14, c, 4.0]);
    }
    if let Some(s) = a[2] {
        let c = 10.0 + s as f32;
        out.push([-0.255, -0.002, -0.135, -0.004, 0.3, 0.135, c, 1.0]);
        out.push([0.004, -0.002, -0.135, 0.255, 0.3, 0.135, c, 2.0]);
    }
    out
}

/// 左手提的燈籠(顏色欄 30 竹燈籠、31 紙燈籠):跟著左手(第 4 組)動
pub fn lamp_boxes(left: Id) -> Vec<[f32; 8]> {
    if crate::items::hand_light(left) <= 0.0 {
        return Vec::new();
    }
    let c = if left == crate::block::LANTERN as Id { 31.0 } else { 30.0 };
    vec![
        // 提把、上蓋、燈身、下蓋
        [0.34, 0.68, 0.06, 0.37, 0.78, 0.15, c, 4.0],
        [0.28, 0.65, 0.03, 0.43, 0.68, 0.18, c, 4.0],
        [0.26, 0.43, 0.01, 0.45, 0.65, 0.2, c, 4.0],
        [0.28, 0.4, 0.03, 0.43, 0.43, 0.18, c, 4.0],
    ]
}

/// 燈籠的顏色:中間是亮的紙、一圈圈竹圈,蓋子和提把是深色木頭
pub fn lamp_paint(k: usize, p: Vec3, n: Vec3, a: Vec3, b: Vec3) -> [f32; 3] {
    if b.y - a.y < 0.15 || n.y.abs() > 0.5 {
        return if k == 0 { [0.42, 0.3, 0.17] } else { [0.2, 0.15, 0.13] };
    }
    let f = (p.y - a.y) / (b.y - a.y);
    if (f * 4.0).fract() < 0.2 {
        return if k == 0 { [0.66, 0.5, 0.24] } else { [0.8, 0.4, 0.22] };
    }
    if k == 0 { [1.0, 0.84, 0.46] } else { [1.0, 0.72, 0.44] }
}

/// 一起玩的人(和自己)整個身體的方塊:身體、眼睛、盔甲、翅膀、左手的燈籠
pub fn player_boxes(v: u16, left: Id) -> Vec<[f32; 8]> {
    let mut all: Vec<[f32; 8]> = people::BODY.to_vec();
    all.extend_from_slice(&people::EYES);
    all.extend(armor_boxes(look_armor(v)));
    if let Some(t) = look_wing(v) {
        all.extend(wing_boxes(t));
    }
    all.extend(lamp_boxes(left));
    all
}

/// 翅膀的顏色:根部到尖端漸層,羽毛邊亮一點;熔岩的尖端在發光
pub fn wing_paint(t: usize, p: Vec3, n: Vec3, a: Vec3, b: Vec3) -> [f32; 3] {
    let k = &TIERS[t.min(TIERS.len() - 1)];
    let f = ((p.x.abs() - 0.06) / k.len).clamp(0.0, 1.0);
    let [r, tip] = k.col;
    let mut c = [0, 1, 2].map(|i| r[i] + (tip[i] - r[i]) * f.powf(0.8));
    let fy = (p.y - a.y) / (b.y - a.y).max(1e-4);
    // 每片羽毛下緣暗一點、上緣亮一點,看得出一片一片
    let k2 = if fy < 0.18 { 0.8 } else if fy > 0.82 && n.y < 0.5 { 1.1 } else { 1.0 };
    c = c.map(|v| (v * k2).min(1.0));
    if t == 4 && f > 0.75 {
        c = [1.0, 0.62 + 0.2 * (f - 0.75) * 4.0, 0.2];
    }
    if t == 5 && (p.y * 40.0 + p.x.abs() * 25.0).sin() > 0.86 {
        c = [1.0, 1.0, 1.0];
    }
    c
}

/// 盔甲的顏色:套裝的顏色,邊上一圈深色鑲邊、胴中間一條亮線
pub fn armor_paint(s: usize, p: Vec3, n: Vec3, a: Vec3, b: Vec3) -> [f32; 3] {
    let col = gear::SETS[s.min(gear::SETS.len() - 1)].col.map(|v| v / 255.0);
    let size = b - a;
    let f = (p - a) / size.max(Vec3::splat(1e-4));
    let mul = |k: f32| col.map(|v| (v * k).min(1.0));
    // 冥骨:胴前後是一根根肋骨(縫裡透藍光),兜正面兩個黑眼窩
    if s == gear::YOMI_SET && n.z.abs() > 0.5 && size.x > 0.4 {
        if size.y > 0.3 && f.y > 0.12 && p.x.abs() > 0.025 && ((f.y * 5.0 + p.x.abs() * 1.5).fract() < 0.36) {
            return if p.x.abs() < 0.12 { [0.2, 0.46, 0.86] } else { [0.13, 0.12, 0.15] };
        }
        if n.z > 0.5 && size.y < 0.3 && (0.3..0.8).contains(&f.y) && (0.06..0.17).contains(&p.x.abs()) {
            return [0.1, 0.09, 0.12];
        }
    }
    // 下緣一圈鑲邊
    if f.y < 0.1 && size.y > 0.12 && n.y.abs() < 0.5 {
        return mul(0.62);
    }
    // 胴前面中間的亮線、兜正面的護額
    if n.z > 0.5 && size.x > 0.4 && p.x.abs() < 0.02 && size.y > 0.3 {
        return mul(1.25);
    }
    if n.z > 0.5 && size.y < 0.25 && size.x > 0.4 && f.y < 0.3 {
        return mul(0.75);
    }
    mul(0.92 + 0.1 * ((p.x * 31.0 + p.y * 17.0 + p.z * 23.0).sin() * 0.5 + 0.5))
}

// ---- 自己:飛行、第三人稱、自己的身體 ----

/// 第三人稱鏡頭(0 第一人稱 .. 1 拉到背後)
#[derive(Resource, Default)]
pub struct Cam3 {
    pub k: f32,
    /// 正在拍 Boss 出場(entrance.rs):鏡頭在別的地方,要看得到自己
    pub film: bool,
    /// 這一幀鏡頭往後移之前,眼睛在哪(下一幀開頭放回去,其他系統看到的都是眼睛)
    eye: Option<Vec3>,
}

/// 現在要不要第三人稱:生存模式、戴著翅膀在飛
pub fn wing_flying(me: &Me, worn: &Worn, creative: bool) -> bool {
    me.body.flying && !creative && worn_tier(worn).is_some()
}

/// 一幀開頭:把鏡頭放回眼睛的位置
pub fn cam_restore(mut c: ResMut<Cam3>, mut tf: Single<&mut Transform, With<Me>>) {
    if let Some(e) = c.eye.take() {
        tf.translation = e;
    }
}

/// 畫之前:飛的時候鏡頭往背後拉(碰到方塊就停在方塊前面)
pub fn cam_apply(time: Res<Time>, mut c: ResMut<Cam3>, world: Res<World>, worn: Res<Worn>, inv: Res<crate::ui::Inv>, me: Single<(&Me, &mut Transform)>) {
    let (me, mut tf) = me.into_inner();
    let on = wing_flying(me, &worn, inv.creative);
    let dt = time.delta_secs().min(0.1);
    let to = if on { 1.0 } else { 0.0 };
    c.k += (to - c.k) * (dt * 5.0).min(1.0);
    if (c.k - to).abs() < 0.002 {
        c.k = to;
    }
    if c.k <= 0.0 || c.film {
        return;
    }
    let eye = tf.translation;
    let back = tf.rotation * Vec3::Z;
    let want = BACK * c.k;
    let mut d = 0.0;
    while d < want {
        let q = eye + back * (d + 0.3) + Vec3::Y * LIFT * c.k;
        if world.get(q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32) != crate::block::AIR {
            break;
        }
        d += 0.1;
    }
    c.eye = Some(eye);
    tf.translation = eye + back * d.min(want) + Vec3::Y * LIFT * c.k * (d / want.max(1e-3));
}

#[derive(Component)]
pub struct MeBody;
#[derive(Component)]
pub struct MeLimb(u8);

#[derive(Resource, Default)]
pub struct SelfLook {
    /// 現在做好的身體是哪個樣子(None:還沒做)
    baked: Option<(u16, usize, Id)>,
    mat: Option<Handle<crate::mobview::CharMaterial>>,
    pose: Pose,
    gest: gesture::Gest,
    hop: gesture::Hop,
    t: f32,
}

/// 第三人稱時看得到的自己:樣子變了就重做,飛的時候翅膀張開拍動
#[allow(clippy::too_many_arguments)]
pub fn self_body(
    mut commands: Commands,
    time: Res<Time>,
    chunks: Res<crate::Chunks>,
    cam: Res<Cam3>,
    worn: Res<Worn>,
    inv: Res<crate::ui::Inv>,
    (net, rpg, world, mut props): (Res<crate::mp::Net>, Res<crate::rpg::Rpg>, Res<crate::world::World>, ResMut<gesture::Props>),
    mut st: ResMut<SelfLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<crate::mobview::CharMaterial>>,
    me: Single<&Me>,
    mut body: Query<(Entity, &mut Transform, &mut Visibility), (With<MeBody>, Without<Me>, Without<MeLimb>, Without<crate::ui::Hand>, Without<crate::ui::LeftHand>)>,
    mut limbs: Query<(&MeLimb, &mut Transform), (Without<MeBody>, Without<Me>)>,
    mut hand: Query<&mut Visibility, (Or<(With<crate::ui::Hand>, With<crate::ui::LeftHand>)>, Without<MeBody>)>,
) {
    // 第三人稱:畫面下面兩手的東西不畫(看得到自己了)
    if cam.k > 0.3 || cam.film {
        for mut v in &mut hand {
            *v = Visibility::Hidden;
        }
    }
    let v = look(&worn);
    let left = inv.left(&worn);
    let col = net.col;
    let root = match body.iter().next() {
        Some((e, ..)) => e,
        None => {
            st.baked = None;
            commands.spawn((Transform::default(), Visibility::Hidden, MeBody)).id()
        }
    };
    if st.baked != Some((v, col, left)) {
        let mat = st.mat.get_or_insert_with(|| mats.add(crate::mobview::CharMaterial::new(false))).clone();
        let all = player_boxes(v, left);
        commands.entity(root).despawn_children();
        commands.entity(root).with_children(|c| {
            for g in 0..8u8 {
                if let Some(m) = people::bake(&all, people::PLAYER, col, g as f32) {
                    c.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), Transform::default(), MeLimb(g)));
                }
            }
            c.spawn(gesture::Prop::new(gesture::ME, mat.clone()));
        });
        st.baked = Some((v, col, left));
    }
    let dt = time.delta_secs().min(0.1);
    st.t = (st.t + dt) % 3600.0;
    let t = st.t;
    let fly = me.body.flying;
    let speed = me.body.vx.hypot(me.body.vz);
    let mut p = Pose::default();
    let s = (t * 8.0).sin() * (speed / 6.0).min(1.0);
    p.legs = [s * 0.7, -s * 0.7];
    p.arms = [[-s * 0.5, 0.05], [s * 0.5, 0.05]];
    p.head = [0.0, me.pitch.clamp(-1.0, 1.0), 0.0];
    p.wing = folded(t);
    if fly {
        p.legs = [0.35, 0.45];
        p.arms = [[0.25, 0.35], [0.25, 0.35]];
        p.wing = flapping(t, look_wing(v).unwrap_or(0));
    }
    st.pose.toward(&p, (dt * 8.0).min(1.0));
    st.gest.step(gesture::code(&inv, &rpg), dt);
    st.hop.step(gesture::Hop::airborne(&world, me.body.pos, fly), dt);
    let mut base = st.pose;
    st.hop.arms(&mut base);
    let mut sh = st.gest.show(&base, inv.held());
    sh.drop += st.hop.legs(&mut sh.pose);
    if let Some(x) = sh.prop {
        props.now.insert(gesture::ME, x);
    }
    if let Ok((_, mut tf, mut vis)) = body.get_mut(root) {
        let b = me.body.pos;
        tf.translation = Vec3::new(b[0], b[1] + if fly { (t * 2.2).sin() * 0.04 } else { 0.0 } - sh.drop, b[2]);
        tf.rotation = Quat::from_rotation_y(me.yaw + std::f32::consts::PI) * sh.turn * Quat::from_rotation_x(if fly { 0.18 } else { 0.0 });
        *vis = if cam.k > 0.15 || cam.film { Visibility::Visible } else { Visibility::Hidden };
    }
    for (l, mut tf) in &mut limbs {
        *tf = sh.pose.tf(l.0);
    }
    let b = me.body.pos;
    if let Some(h) = st.mat.as_ref() {
        let tq = crate::mobview::torch_add(&chunks, b[0].floor() as i32, b[1] as i32 + 1, b[2].floor() as i32);
        crate::mobview::set_char(&mut mats, h, crate::mobview::CharUniform::lit(tq));
    }
}

/// 收起來的翅膀:往後摺貼著背,輕輕動
pub fn folded(t: f32) -> [f32; 2] {
    [1.2, -0.25 + (t * 1.3).sin() * 0.04]
}
/// 飛的時候:張開往上下拍(高級的翅膀大,拍得慢一點)
pub fn flapping(t: f32, tier: usize) -> [f32; 2] {
    let rate = 9.0 - tier as f32 * 0.7;
    [0.2 + (t * rate).cos() * 0.12, (t * rate).sin() * 0.55 + 0.1]
}

/// 背包左邊的角色圖:樣子或衣服顏色變了就重畫
pub fn portrait(worn: Res<Worn>, net: Res<crate::mp::Net>, mut inv: ResMut<crate::ui::Inv>, mut images: ResMut<Assets<Image>>, mut last: Local<Option<(u16, usize, Id)>>) {
    let key = (look(&worn), net.col, inv.left(&worn));
    if *last == Some(key) && images.contains(&inv.portrait) {
        return;
    }
    *last = Some(key);
    let img = people::portrait(&player_boxes(key.0, key.2), key.1);
    inv.portrait = images.add(img);
    inv.dirty = true;
}
