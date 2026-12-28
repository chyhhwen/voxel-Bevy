//! 連線(第 9 段):只連電腦版。一起玩的世界跟一個人玩一樣大。
//!
//! 房主的電腦跑整個世界(怪物、動物、作物、箱子、地上的東西、時間)。
//! 每個世界的地圖不一樣,客人進來時先換成房主的地圖編號(種子)。
//! 每個客人身邊視距內的區塊由房主送去:沒改過的只說「照種子自己生」,改過的送整塊(箱子裡的東西不送,打開才問)。
//! 之後每 0.1 秒把改過的方塊和附近會動的東西傳給看得到的客人;客人只送自己做的事
//! (位置、改的方塊、打到哪隻怪、箱子裡動了什麼、丟出去 / 撿起來的東西、點了哪隻動物),其他的都照房主傳來的畫。
//! 箱子、地上的東西、動物都是房主世界裡的,客人離開後還在,房主存檔時一起存。

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::block::{self, CROP0};
use crate::items::{self, CHEST_SLOTS, Id, Slot};
use crate::rtc::{self, Ev, Peer};
use crate::ui::Inv;
use crate::world::{CH, CW, Chunk, ChunkPos, World, Y0};
use crate::{Game, Me};

/// 連線的版本:不一樣就不讓連(訊息的意思可能變了)
pub const VER: i64 = 32;
/// 一個房間最多幾個人(連房主)
pub const MAX: usize = 8;
/// 一則方塊變更最多幾格(訊息要小於 64 KB)
const ED_MAX: usize = 1500;
/// 送區塊:一段最多幾個位元組、每一格每個客人最多送幾塊、對方還沒收的超過多少就先等
const PIECE: usize = 60_000;
const SEND_PER_FRAME: usize = 4;
const BUF_MAX: usize = 1 << 20;
/// 看得到的範圍(怪物、動物、箭、地上的東西、特效):64 格
const NEAR2: f32 = 64.0 * 64.0;
/// 治療術補到朋友(派系「聖光」):幾格內、一次最多幾點
const HEAL_R: f32 = 6.0;
const HEAL_MAX: i32 = 60;
/// Boss 被打倒的時候,幾格內的人都算一起打的
const BOSS_R: f32 = 48.0;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Role {
    #[default]
    Alone,
    Host,
    Guest,
}

/// 一條連線:房主那邊一個客人一條,客人那邊只有房主一條
pub struct Link {
    peer: Peer,
    pub id: u32,
    pub name: String,
    pub col: usize,
    open: bool,
    /// 房主:打過招呼了 · 客人:房主歡迎了
    ready: bool,
    /// 房主:回覆碼貼上之後過了幾秒(25 秒還沒通就放棄)
    t: f32,
    /// 房主:這個客人手上有的區塊
    seen: HashSet<ChunkPos>,
    /// 房主:這個客人正打開的箱子
    chest: Option<[i32; 3]>,
}

impl Link {
    fn new(peer: Peer, id: u32, name: String) -> Link {
        Link { peer, id, name, col: 0, open: false, ready: false, t: 0.0, seen: HashSet::new(), chest: None }
    }
}

/// 一起玩的另一個人(位置是世界座標,面向:0 朝 +z)。是實體上的 Component(netui::draw_players 在上面做身體)
#[derive(Clone, Debug, bevy::prelude::Component)]
pub struct Other {
    pub id: u32,
    pub name: String,
    pub col: usize,
    pub p: [f32; 3],
    pub a: f32,
    pub b: f32,
    to: [f32; 3],
    ta: f32,
    tb: f32,
    /// 走路的擺幅、步伐的相位
    pub amp: f32,
    pub t: f32,
    pub fly: bool,
    pub dead: bool,
    pub held: Id,
    /// 左手的燈籠(沒有 0)
    pub left: Id,
    pub ht: f32,
    pub cr: bool,
    pub j: i32,
    pub lv: i32,
    /// 樣子:翅膀和盔甲(wings::look)
    pub lk: u16,
    /// 正在做什麼動作(gesture::code)、演到哪裡
    pub act: u8,
    pub gest: crate::gesture::Gest,
    /// 正在跟哪個住戶說話(房主讓他站著等)
    pub talk: Option<usize>,
    /// 他要看多遠(區塊):房主只送這個範圍
    view: i32,
}

impl Other {
    /// 示範用:要它走去哪、朝哪、抬頭多少(跟收到連線的位置一樣慢慢過去)
    pub(crate) fn steer(&mut self, to: [f32; 3], a: f32, b: f32) {
        self.to = to;
        self.ta = a;
        self.tb = b;
    }

    pub(crate) fn new(id: u32, name: &str, col: usize, p: [f32; 3]) -> Other {
        Other { id, name: name.into(), col, p, a: 0.0, b: 0.0, to: p, ta: 0.0, tb: 0.0, amp: 0.0, t: 0.0, fly: false, dead: false, held: 0, left: 0, ht: 0.0, cr: false, j: -1, lv: 0, lk: 0, act: 0, gest: default(), talk: None, view: crate::VIEW }
    }
}

/// 一起玩的守則,寫在連線頁上(商店規定玩家看得到彼此打的字就要有)。完整的在 msix/RULES.md,兩邊要一起改
pub const RULES: &str = "一起玩請守規矩:不要罵人、騷擾別人,不要傳色情、暴力、違法的內容,也不要說出自己或別人的個人資料。遇到了先按「檢舉」告訴開發者,再離開房間。";
/// 按「檢舉」打開的網頁
pub(crate) const REPORT_URL: &str = "https://github.com/chyhhwen/voxel-Bevy/issues/new";

/// 用瀏覽器打開網址
pub(crate) fn open_url(url: &str) {
    let app = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(app).arg(url).spawn();
}

/// 聊天室的一行:誰(系統訊息沒有)、說什麼、過了幾秒
pub struct Line {
    pub who: Option<(String, usize)>,
    pub text: String,
    pub age: f32,
}

/// 正在打字:聊天,或自己的名字
#[derive(Clone, PartialEq, Debug)]
pub enum Typing {
    Chat(String),
    Name(String),
}

/// 客人:正打開的箱子。base = 房主那邊應該是的樣子(None:房主還沒告訴我們);pre = 打開時自己這邊的樣子
struct GChest {
    at: [i32; 3],
    base: Option<[Slot; CHEST_SLOTS]>,
    pre: [Slot; CHEST_SLOTS],
}

/// 客人:收到一半的區塊
struct Part {
    cp: ChunkPos,
    n: usize,
    buf: Vec<u8>,
}

#[derive(Default)]
#[derive(bevy::prelude::Resource)]
pub struct Net {
    pub role: Role,
    pub name: String,
    pub id: u32,
    pub col: usize,
    pub pvp: bool,
    /// 連上的(房主:客人們 · 客人:房主)
    pub links: Vec<Link>,
    /// 房主:邀請碼發出去、還沒貼回覆碼的 · 客人:回覆碼給了、房主還沒歡迎的
    pending: Option<Link>,
    /// 一起玩的人是實體(Other)。這裡只在 mp::system 裡面有東西:開頭從實體抄進來,做完寫回去(load_players / store_players)。
    /// 別的系統看 Game.player_q(PlayerQ)
    pub players: Vec<Other>,
    /// 下次 mp::system 先拿掉所有一起玩的人(關房間)
    wipe_players: bool,
    /// 區塊上次傳出去(房主)/ 收到(客人)時的方塊(跟現在比就知道哪幾格改了)。房主只留有客人看得到的
    shadow: HashMap<ChunkPos, Vec<u8>>,
    /// 房主:客人改過的格子。就算最後跟影子一樣也要再送一次:很多人同時改同一格,改來改去又回到原樣時,
    /// 光比影子看不出來,那個客人就一直停在自己改的樣子
    touched: HashSet<[i32; 3]>,
    tick: f32,
    env_t: f32,
    farm_t: f32,
    pets_t: f32,
    me_t: f32,
    next_id: u32,
    pub chat: Vec<Line>,
    /// 連線頁上的狀態(壞消息是紅的)
    pub status: String,
    pub bad: bool,
    /// 自己這邊的碼(邀請碼或回覆碼),已經複製了;None 還在做
    pub code: Option<String>,
    pub making: bool,
    pub typing: Option<Typing>,
    /// 房主:有人打開的箱子上次送出去的樣子
    chest_sent: HashMap<[i32; 3], [Slot; CHEST_SLOTS]>,
    /// 房主:這一格客人送來的特效(誰送的),要轉給其他人
    fx_in: Vec<(u32, crate::fx::Sent)>,
    /// 地形的指紋(照種子生出來的一塊):兩邊不一樣就不能「照種子自己生」
    gh: Option<u32>,
    /// 地城、場地、村子的清單送到第幾版了(Story::ver)
    lst_ver: u32,
    /// 客人:正打開的箱子、收到一半的區塊
    gchest: Option<GChest>,
    part: Option<Part>,
    /// 客人:房主的怪物(位置、面向;面向 NaN = 沒傳)、動物、地上的東西要滑到哪裡
    mob_to: HashMap<u32, ([f32; 3], f32)>,
    /// 別人叫出來的動物(主人的連線編號, 主人那邊的編號)要滑到哪裡、面向
    ally_to: HashMap<(u32, u32), ([f32; 3], f32)>,
    /// 客人:上次送給房主的自己叫出來的動物不是空的(變空了要再說一次)
    al_sent: bool,
    /// 房主:每個客人(照名字)在這個世界的任務,存在 guest_quests.txt;None = 還沒讀
    gq: Option<std::collections::BTreeMap<String, String>>,
    gq_dirty: bool,
    /// 客人:上次送給房主的任務
    q_sent: String,
    /// 互打:這一格自己揮劍打到的人(連線編號、傷害),mp::system 裡送出去
    pvp_out: Vec<(u32, i32)>,
    /// 互打:最近一次被誰打(幾秒內倒下就算他打倒的)
    hit_by: Option<(String, f32)>,
    pet_to: HashMap<u32, ([f32; 3], f32)>,
    drop_to: HashMap<u32, [f32; 3]>,
    /// 客人:撿東西問過房主了(哪一個、幾秒後可以再問)
    pick_t: f32,
    asked: HashMap<u32, f32>,
    spawn: [f32; 3],
    was_dead: bool,
    /// 連線頁要重畫
    pub dirty: bool,
    /// 客人要離開(或房主不見了):存好口袋就重開遊戲,回到自己的世界
    pub leave: Option<String>,
    clip: Mutex<Option<arboard::Clipboard>>,
    /// 測試用:VOXEL_NET_TEST=<資料夾>,碼寫到 out.txt、從 in.txt 讀對方的碼
    pub(crate) test: Option<std::path::PathBuf>,
}

/// 系統通知不要彩色符號(👋 💀……):拿掉,前後的空白也去掉。玩家自己打的(聊天、名字)不經過這裡
pub fn plain(s: &str) -> String {
    s.chars()
        .filter(|&c| !matches!(c as u32, 0x1F000.. | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x200D))
        .collect::<String>()
        .trim()
        .to_string()
}

fn r2(v: f32) -> f64 {
    (v as f64 * 100.0).round() / 100.0
}
fn num(v: &Value) -> f32 {
    // 太大的變成無限大,之後算格子會壞掉
    v.as_f64().map(|v| v.clamp(-3e7, 3e7) as f32).unwrap_or(0.0)
}
fn int(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).unwrap_or(0)
}
fn txt(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn pt(m: &Value) -> Option<[f32; 3]> {
    let v = [&m["x"], &m["y"], &m["z"]];
    v.iter().all(|v| v.is_number()).then(|| [num(v[0]), num(v[1]), num(v[2])])
}
/// [x, y, z] 的格子
fn cell(v: &Value) -> Option<[i32; 3]> {
    let a = v.as_array()?;
    (a.len() == 3 && a.iter().all(|v| v.as_i64().is_some_and(|v| v.abs_diff(0) < 1 << 25))).then(|| [int(&a[0]) as i32, int(&a[1]) as i32, int(&a[2]) as i32])
}
fn row(v: &Value) -> &[Value] {
    v.as_array().map(|v| &v[..]).unwrap_or(&[])
}
fn ang(a: f32, b: f32, k: f32) -> f32 {
    use std::f32::consts::PI;
    a + ((b - a) % (2.0 * PI) + 3.0 * PI).rem_euclid(2.0 * PI) * k - PI * k
}
fn d2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)
}
/// a、b 在 r 格內(上下也算)
/// 互打開著時,準心對著的一起玩的人:(連線編號, 水平距離)。距離、角度跟打怪一樣
pub fn pvp_aim(g: &Game, me: [f32; 3], look: [f32; 3]) -> Option<(u32, f32)> {
    if !g.net.pvp || !g.net.on() {
        return None;
    }
    let ey = me[1] + crate::physics::EYE;
    let mut best: Option<(u32, f32)> = None;
    for (_, o) in g.player_q.iter() {
        if o.dead || o.id == g.net.id {
            continue;
        }
        let (dx, dy, dz) = (o.p[0] - me[0], o.p[1] + 0.9 - ey, o.p[2] - me[2]);
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if d > crate::mobs::REACH || (dx * look[0] + dy * look[1] + dz * look[2]) / d.max(1e-6) < 0.55 {
            continue;
        }
        let h = dx.hypot(dz);
        if best.is_none_or(|b| h < b.1) {
            best = Some((o.id, h));
        }
    }
    best
}

fn near3(a: [f32; 3], b: [f32; 3], r: f32) -> bool {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>() <= r * r
}

// ---- 箱子的格子 ----

fn slots_json(s: &[Slot; CHEST_SLOTS]) -> Value {
    Value::Array(s.iter().map(|q| json!([q.id, q.n, q.g])).collect())
}
/// 收到的箱子內容:不認得的東西當空的、超過一組的數量改小
fn slots_of(v: &Value) -> Option<[Slot; CHEST_SLOTS]> {
    let a = v.as_array().filter(|a| a.len() == CHEST_SLOTS)?;
    let mut out = [Slot::EMPTY; CHEST_SLOTS];
    for (o, r) in out.iter_mut().zip(a) {
        let r = row(r);
        let (id, n, g) = (r.first().map_or(0, int), r.get(1).map_or(0, int), r.get(2).map_or(0, int));
        if (1..=u16::MAX as i64).contains(&id) && items::exists(id as Id) && n > 0 {
            *o = Slot { id: id as Id, n: n.min(items::max_stack(id as Id) as i64) as u16, g: g.clamp(0, u32::MAX as i64) as u32 };
        }
    }
    Some(out)
}
/// a 比 b 多了什麼(負的是少了):照 (東西, 屬性) 算
pub fn delta(a: &[Slot], b: &[Slot]) -> Vec<(Id, u32, i32)> {
    let mut m: HashMap<(Id, u32), i32> = HashMap::new();
    for s in a.iter().filter(|s| !s.is_empty()) {
        *m.entry((s.id, s.g)).or_default() += s.n as i32;
    }
    for s in b.iter().filter(|s| !s.is_empty()) {
        *m.entry((s.id, s.g)).or_default() -= s.n as i32;
    }
    let mut v: Vec<(Id, u32, i32)> = m.into_iter().filter(|(_, d)| *d != 0).map(|((id, g), d)| (id, g, d)).collect();
    v.sort_unstable();
    v
}

// ---- 區塊:一塊拆成幾段送(第一段 'C' + cx + cz + 總長,之後 '+') ----

pub fn pieces(cp: ChunkPos, data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut head = vec![b'C'];
    head.extend_from_slice(&cp.0.to_le_bytes());
    head.extend_from_slice(&cp.1.to_le_bytes());
    head.extend_from_slice(&(data.len() as u32).to_le_bytes());
    let first = data.len().min(PIECE - head.len());
    head.extend_from_slice(&data[..first]);
    out.push(head);
    for c in data[first..].chunks(PIECE - 1) {
        let mut p = vec![b'+'];
        p.extend_from_slice(c);
        out.push(p);
    }
    out
}

/// 收到一段:湊齊了就回傳那一塊(壞掉的回傳 Err)
fn feed(part: &mut Option<Part>, b: &[u8]) -> Result<Option<(ChunkPos, Vec<u8>)>, &'static str> {
    match b.first() {
        Some(b'C') if b.len() >= 13 => {
            let i = |k: usize| i32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
            let n = u32::from_le_bytes([b[9], b[10], b[11], b[12]]) as usize;
            *part = Some(Part { cp: (i(1), i(5)), n, buf: b[13..].to_vec() });
        }
        Some(b'+') => match part {
            Some(p) => p.buf.extend_from_slice(&b[1..]),
            None => return Err("區塊資料少了開頭"),
        },
        _ => return Err("看不懂的區塊資料"),
    }
    let p = part.as_ref().unwrap();
    if p.buf.len() > p.n {
        *part = None;
        return Err("區塊資料比應該的長");
    }
    if p.buf.len() == p.n {
        let p = part.take().unwrap();
        return Ok(Some((p.cp, p.buf)));
    }
    Ok(None)
}

/// 地形的指紋:照種子生出原點那一塊,算它的方塊
fn gen_hash(t: &crate::Terrain) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    // 出生點一塊、遠一點一塊(兩種地區排法在出生點長得一樣)
    for cp in [(0, 0), (24, 2)] {
        for &b in t.0.generate(cp).blocks.iter() {
            h = (h ^ b as u32).wrapping_mul(0x0100_0193);
        }
    }
    h
}

impl Net {
    /// 一個人玩:沒有開房間、沒有連到別人、也沒有在等對方回覆
    pub fn alone(&self) -> bool {
        self.role == Role::Alone && self.links.is_empty() && self.pending.is_none()
    }

    pub fn guest(&self) -> bool {
        self.role == Role::Guest
    }
    /// 房主:打開、關掉玩家互打,告訴所有客人
    pub fn set_pvp(&mut self, on: bool) {
        if !self.host() || self.pvp == on {
            return;
        }
        self.pvp = on;
        self.all(&json!({"t": "set", "pvp": on}), None, false);
        self.sys(if on { "⚔ 你打開了玩家互打" } else { "🕊 你關掉了玩家互打" });
    }
    /// 互打:揮劍打到一起玩的人(mp::system 裡才送出去)
    pub fn pvp_hit(&mut self, to: u32, d: i32) {
        if self.pvp {
            self.pvp_out.push((to, d));
        }
    }
    /// 房主:互打打到客人,那人記得是誰打的
    fn pvp_hurt(&mut self, id: u32, d: i32, fx: f32, fz: f32, by: &str) {
        if let Some(l) = self.links.iter().find(|l| l.id == id && l.ready) {
            send(l, &json!({"t": "hurt", "d": d, "fx": r2(fx), "fz": r2(fz), "by": by, "pv": 1}), false);
        }
        if let Some(q) = self.players.iter_mut().find(|q| q.id == id) {
            q.ht = 0.25;
        }
    }
    /// 房主:客人的任務改過了才給存檔的文字
    pub fn guest_quests_text(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.gq_dirty) {
            return None;
        }
        self.gq.as_ref().map(|m| m.iter().map(|(n, q)| format!("@{n}\n{q}")).collect())
    }
    pub fn host(&self) -> bool {
        self.role == Role::Host
    }
    pub fn on(&self) -> bool {
        self.role != Role::Alone
    }
    /// 房主:有客人看得到這塊(就算離自己很遠也不能卸下)
    pub fn holds(&self, cp: ChunkPos) -> bool {
        self.host() && self.shadow.contains_key(&cp)
    }
    /// 房主:跟每個客人說一句
    pub fn shout(&self, s: &str) {
        self.all(&json!({"t": "boss", "say": s}), None, false);
    }
    /// 房主:任務清單裡有一行以 q 開頭的客人(還活著、不是創造模式)在哪
    pub fn guests_on(&self, q: &str) -> Vec<[f32; 3]> {
        let Some(gq) = self.gq.as_ref().filter(|_| self.host()) else { return vec![] };
        self.players.iter().filter(|o| !o.dead && !o.cr && gq.get(&o.name).is_some_and(|t| t.lines().any(|l| l.starts_with(q)))).map(|o| o.p).collect()
    }
    /// 名字:存在 saves/name.txt,第一次是「玩家」
    pub fn load_name(&mut self) {
        self.name = std::fs::read_to_string("saves/name.txt").ok().map(|s| clean_name(&s)).filter(|s| !s.is_empty()).unwrap_or_else(|| "玩家".into());
        self.test = std::env::var_os("VOXEL_NET_TEST").map(std::path::PathBuf::from);
    }
    pub fn set_name(&mut self, s: &str) {
        let s = clean_name(s);
        if !s.is_empty() {
            self.name = s;
            let _ = std::fs::create_dir_all("saves");
            let _ = std::fs::write("saves/name.txt", &self.name);
        }
        self.dirty = true;
    }

    fn say(&mut self, s: impl Into<String>, bad: bool) {
        self.status = s.into();
        self.bad = bad;
        self.dirty = true;
    }
    pub fn sys(&mut self, s: impl Into<String>) {
        self.chat.push(Line { who: None, text: plain(&s.into()), age: 0.0 });
    }
    fn chat_line(&mut self, who: &str, col: usize, s: &str) {
        self.chat.push(Line { who: Some((who.to_string(), col)), text: s.to_string(), age: 0.0 });
        bevy::log::info!("聊天 {who}:{s}");
    }

    // ---- 剪貼簿 ----
    fn copy(&mut self, s: &str) -> bool {
        if let Some(d) = &self.test {
            let _ = std::fs::write(d.join("out.txt"), s);
            return true;
        }
        let mut c = self.clip.lock().unwrap();
        if c.is_none() {
            *c = arboard::Clipboard::new().ok();
        }
        c.as_mut().is_some_and(|c| c.set_text(s.to_string()).is_ok())
    }
    pub fn paste(&mut self) -> Option<String> {
        if let Some(d) = &self.test {
            return std::fs::read_to_string(d.join("in.txt")).ok();
        }
        let mut c = self.clip.lock().unwrap();
        if c.is_none() {
            *c = arboard::Clipboard::new().ok();
        }
        c.as_mut().and_then(|c| c.get_text().ok())
    }
    pub fn copy_again(&mut self) {
        if let Some(c) = self.code.clone() {
            let ok = self.copy(&c);
            self.say(if ok { "又複製了一次" } else { "複製不了:這台電腦的剪貼簿打不開" }, !ok);
        }
    }

    // ---- 檢舉 ----

    /// 檢舉要貼的內容:版本、房間裡有誰、最近的聊天(others:其他人的名字)
    pub fn report_text(&self, others: &[String]) -> String {
        let role = match self.role {
            Role::Host => "房主",
            Role::Guest => "客人",
            Role::Alone => "一個人",
        };
        let mut s = format!(
            "VOXEL 檢舉\n版本:{}\n我的名字:{}({role})\n房間裡的人:{}\n發生了什麼事:\n\n最近的聊天:\n",
            env!("CARGO_PKG_VERSION"),
            self.name,
            others.join("、")
        );
        for l in &self.chat {
            if let Some((who, _)) = &l.who {
                s += &format!("{who}:{}\n", l.text);
            }
        }
        s
    }
    /// 複製檢舉的內容、打開回報的網頁。要不要貼、貼什麼由玩家決定
    pub fn report(&mut self, others: &[String]) {
        let ok = self.copy(&self.report_text(others));
        if self.test.is_none() {
            open_url(REPORT_URL);
        }
        self.say(
            if ok {
                "檢舉的內容複製好了,也打開了回報的網頁:貼上去,寫下發生了什麼事。那裡大家都看得到,不想公開的先刪掉。"
            } else {
                "打開了回報的網頁:寫下發生了什麼事(這台電腦的剪貼簿打不開,聊天沒有複製到)。"
            },
            !ok,
        );
    }

    // ---- 房主 ----

    /// 開房間(區塊等客人來了才照他站的地方送)
    pub fn open_room(&mut self, g: &mut Game) {
        if self.on() {
            return;
        }
        self.shadow.clear();
        self.touched.clear();
        self.chest_sent.clear();
        self.gh = Some(gen_hash(&g.terrain));
        self.role = Role::Host;
        self.id = 1;
        self.col = 0;
        self.pvp = false;
        self.next_id = 2;
        self.sys("🏠 房間開好了");
        self.say("房間開好了", false);
    }

    /// 產生邀請碼(取代還沒回覆的那張)
    pub fn invite(&mut self) {
        if self.links.len() >= MAX - 1 {
            self.say("房間滿了(最多 8 個人)", true);
            return;
        }
        self.pending = Some(Link::new(Peer::offer(&self.name), 0, String::new()));
        self.code = None;
        self.making = true;
        self.say("正在做邀請碼…", false);
    }

    /// 房主貼上朋友的回覆碼
    pub fn accept(&mut self, text: &str) {
        let d = match rtc::unpack(text) {
            Ok(d) => d,
            Err(e) => return self.say(e, true),
        };
        if !d.answer {
            return self.say("這是邀請碼,不是回覆碼:請朋友貼你的邀請碼,再把他給的回覆碼貼回來", true);
        }
        let Some(mut l) = self.pending.take() else { return self.say("先按「產生邀請碼」", true) };
        l.peer.accept(d.clone());
        l.id = self.next_id;
        self.next_id += 1;
        l.name = self.unique(&d.name);
        l.col = (1..MAX).find(|c| !self.links.iter().any(|p| p.col == *c)).unwrap_or(1);
        self.say(format!("正在連 {}…", l.name), false);
        self.links.push(l);
        self.code = None;
    }

    fn unique(&self, n: &str) -> String {
        let n = clean_name(n);
        let n = if n.is_empty() { "玩家".to_string() } else { n };
        let taken = |s: &str| s == self.name || self.links.iter().any(|p| p.name == s);
        let mut v = n.clone();
        let mut k = 2;
        while taken(&v) {
            v = format!("{}{k}", n.chars().take(8).collect::<String>());
            k += 1;
        }
        v
    }

    /// 關遊戲前:跟大家說再見,等話送出去(最多 1 秒)
    pub fn hang_up(&mut self) {
        if self.host() {
            for l in &self.links {
                send(l, &json!({"t": "bye", "why": "bye"}), false);
            }
        }
        self.pending = None;
        rtc::hang_up(self.links.drain(..).map(|l| l.peer).collect());
    }

    /// 關房間:跟大家說再見
    pub fn close_room(&mut self) {
        for l in &self.links {
            send(l, &json!({"t": "bye", "why": "bye"}), false);
        }
        self.links.clear();
        self.pending = None;
        self.players.clear();
        self.wipe_players = true;
        self.shadow.clear();
        self.touched.clear();
        self.chest_sent.clear();
        self.fx_in.clear();
        self.role = Role::Alone;
        self.code = None;
        self.sys("房間關了");
        self.say("房間關了", false);
    }

    // ---- 客人 ----

    /// 貼上房主的邀請碼:做回覆碼
    pub fn join(&mut self, text: &str) {
        let d = match rtc::unpack(text) {
            Ok(d) => d,
            Err(e) => return self.say(e, true),
        };
        if d.answer {
            return self.say("這是回覆碼:要加入別人的房間,請貼房主給你的邀請碼", true);
        }
        let host = if d.name.is_empty() { "房主".to_string() } else { d.name.clone() };
        self.pending = Some(Link::new(Peer::answer(d, &self.name), 1, host));
        self.code = None;
        self.making = true;
        self.say("正在做回覆碼…", false);
    }

    /// 客人按「離開」:存好口袋,重開遊戲回到自己的世界
    pub fn leave_room(&mut self) {
        if self.guest() {
            self.leave = Some("離開了朋友的世界".into());
        } else {
            self.pending = None;
            self.code = None;
            self.say("", false);
        }
    }

    /// 給怪物追的人:位置、編號(倒下的、創造模式的不算)
    pub fn targets(&self, q: &PlayerQ) -> (Vec<[f32; 3]>, Vec<u32>) {
        if !self.host() {
            return (Vec::new(), Vec::new());
        }
        let mut v: Vec<&Other> = q.iter().map(|(_, o)| o).filter(|o| !o.dead && !o.cr).collect();
        v.sort_by_key(|o| o.id);
        v.into_iter().map(|o| (o.p, o.id)).unzip()
    }

    /// 創造模式的客人站在哪:只有叫出來的 Boss 和怪物會理他們,打不痛
    pub fn watchers(&self, q: &PlayerQ) -> Vec<[f32; 3]> {
        if !self.host() {
            return Vec::new();
        }
        q.iter().map(|(_, o)| o).filter(|o| !o.dead && o.cr).map(|o| o.p).collect()
    }

    /// 房主(mp::system 外面):一起玩的人被怪物打到,實體上的 ht 也設好
    pub fn hurt_other(&mut self, q: &mut PlayerQ, id: u32, d: i32, fx: f32, fz: f32, by: &str) {
        self.hurt(id, d, fx, fz, by);
        if let Some((_, mut o)) = q.iter_mut().find(|(_, o)| o.id == id) {
            o.ht = 0.25;
        }
    }

    /// 房主:一起玩的人被怪物打到
    pub fn hurt(&mut self, id: u32, d: i32, fx: f32, fz: f32, by: &str) {
        if let Some(l) = self.links.iter().find(|l| l.id == id && l.ready) {
            send(l, &json!({"t": "hurt", "d": d, "fx": r2(fx), "fz": r2(fz), "by": by}), false);
        }
        if let Some(q) = self.players.iter_mut().find(|q| q.id == id) {
            q.ht = 0.25;
        }
    }

    /// 房主:客人的寵物帶回來的東西、金幣、話(照主人的名字送給那個客人;不在的就算了)
    pub fn owed(&mut self, items: &[(String, Id, u16)], toasts: &[(String, String)], coins: &[(String, u32)]) {
        if !self.host() || (items.is_empty() && toasts.is_empty() && coins.is_empty()) {
            return;
        }
        for l in self.links.iter().filter(|l| l.ready) {
            let got: Vec<Value> = items.iter().filter(|(o, _, _)| *o == l.name).map(|(_, id, n)| json!([id, n, 0])).collect();
            let ts: Vec<Value> = toasts.iter().filter(|(o, _)| *o == l.name).map(|(_, s)| json!([s])).collect();
            let c: u32 = coins.iter().filter(|(o, _)| *o == l.name).map(|(_, c)| *c).sum();
            if !got.is_empty() || !ts.is_empty() || c > 0 {
                send(l, &json!({"t": "give", "l": got, "c": c, "ts": ts}), false);
            }
        }
    }

    /// 聊天(自己說的)
    pub fn say_chat(&mut self, s: &str) {
        let s: String = s.trim().chars().take(80).collect();
        if s.is_empty() || !self.on() {
            return;
        }
        let name = self.name.clone();
        self.chat_line(&name, self.col, &s);
        if self.host() {
            self.all(&json!({"t": "chat", "n": self.name, "c": 0, "m": s}), None, false);
        } else if let Some(h) = self.links.first() {
            send(h, &json!({"t": "chat", "m": s}), false);
        }
    }

    /// 客人:送一則給房主
    pub fn to_host(&self, m: &Value) {
        if self.guest()
            && let Some(h) = self.links.first()
        {
            send(h, m, false);
        }
    }

    /// 客人用召喚石:請房主叫 Boss(房主說好了才拿掉召喚石)
    pub fn ask_boss(&self, r: usize, p: [f32; 3], yaw: f32, pitch: f32) {
        self.to_host(&json!({"t": "boss", "r": r, "px": r2(p[0]), "py": r2(p[1]), "pz": r2(p[2]), "pa": r2(yaw + std::f32::consts::PI), "pb": r2(pitch)}));
    }

    /// 客人用怪物召喚符:請房主叫(跟 Boss 一樣,房主說好了才拿掉)
    pub fn ask_mob(&self, k: usize, p: [f32; 3], yaw: f32) {
        self.to_host(&json!({"t": "mob", "k": k, "px": r2(p[0]), "py": r2(p[1]), "pz": r2(p[2]), "pa": r2(yaw + std::f32::consts::PI)}));
    }

    fn all(&self, m: &Value, except: Option<u32>, fast: bool) {
        let s = m.to_string();
        for l in self.links.iter().filter(|l| l.ready && Some(l.id) != except) {
            l.peer.send(&s, fast);
        }
    }
}

/// 自己放了治療術,而且學了「聖光」:補到 6 格內一起玩的人(房主直接告訴客人;客人請房主轉)
pub fn heal_friends(g: &mut Game, at: [f32; 3], n: i32) {
    let n = n.clamp(1, HEAL_MAX);
    if g.net.host() {
        let ps: Vec<(u32, [f32; 3], bool)> = g.player_q.iter().map(|(_, o)| (o.id, o.p, o.dead)).collect();
        let crate::Game { net, fx, .. } = g;
        let by = net.name.clone();
        heal_guests(net, fx, &ps, at, n, &by, None);
    } else if g.net.guest() {
        g.net.to_host(&json!({"t": "heal", "n": n, "x": r2(at[0]), "y": r2(at[1]), "z": r2(at[2])}));
    }
}

/// 房主:at 旁邊 6 格內、還站著的客人各補 n 點(except:放的人自己)
fn heal_guests(net: &Net, fx: &mut crate::fx::Fx, players: &[(u32, [f32; 3], bool)], at: [f32; 3], n: i32, by: &str, except: Option<u32>) {
    for &(id, p, dead) in players {
        if dead || Some(id) == except || !near3(p, at, HEAL_R) {
            continue;
        }
        if let Some(l) = net.links.iter().find(|l| l.id == id && l.ready) {
            send(l, &json!({"t": "heal", "n": n, "by": by}), false);
            fx.puff(&crate::mobs::Puff::glyph([p[0], p[1] + 0.6, p[2]], 0x8fe0a0, 6, 0.8, 1.4));
        }
    }
}

/// 客人用召喚石、召喚符時站的地方和面向:客人說的(比較準),離我們看到的不遠才算
fn said_at(m: &Value, q: &Other) -> ([f32; 3], f32) {
    let said = [num(&m["px"]), num(&m["py"]), num(&m["pz"])];
    let ok = [&m["px"], &m["py"], &m["pz"]].iter().all(|v| v.is_number()) && (0..3).map(|i| (said[i] - q.p[i]).powi(2)).sum::<f32>() < 16.0;
    (if ok { said } else { q.p }, if m["pa"].is_number() { num(&m["pa"]) } else { q.a })
}

fn send(l: &Link, m: &Value, fast: bool) {
    l.peer.send(&m.to_string(), fast);
}

/// 房主:每個客人在這個世界的任務。guest_quests.txt 是「@名字」一行,接著那人的任務(Quests::to_text)
fn guest_quests<'a>(net: &'a mut Net, dir: &std::path::Path) -> &'a mut std::collections::BTreeMap<String, String> {
    net.gq.get_or_insert_with(|| crate::save::load_text(dir, "guest_quests.txt").map(|t| gq_from(&t)).unwrap_or_default())
}
fn gq_from(t: &str) -> std::collections::BTreeMap<String, String> {
    let mut m = std::collections::BTreeMap::new();
    let mut cur: Option<String> = None;
    for line in t.lines() {
        if let Some(n) = line.strip_prefix('@') {
            cur = Some(n.to_string());
            m.insert(n.to_string(), String::new());
        } else if let Some(q) = cur.as_ref().and_then(|n| m.get_mut(n)) {
            q.push_str(line);
            q.push('\n');
        }
    }
    m
}

fn clean_name(s: &str) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(10).collect()
}

// ---- 每一格 ----

/// 每一格跑一次:收訊息、送位置和改過的方塊、送區塊
#[allow(clippy::too_many_arguments)]
pub fn run(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, dt: f32, wipe: &mut Vec<bevy::prelude::Entity>) {
    for l in &mut net.chat {
        l.age += dt;
    }
    if net.chat.len() > 60 {
        net.chat.drain(..net.chat.len() - 60);
    }
    // 連線時自己這邊的特效也記下來給別人
    g.fx.relay = net.on();
    if !net.on() {
        g.fx.sent.clear();
    }
    // 自己這邊的碼做好了:複製
    if net.making
        && let Some(p) = &net.pending
        && let Some(r) = p.peer.code()
    {
        net.making = false;
        match r {
            Ok(c) => {
                let ok = net.copy(&c);
                bevy::log::info!("互傳碼:{c}");
                net.code = Some(c);
                let what = if net.on() { "邀請碼" } else { "回覆碼" };
                net.say(if ok { format!("{what}已經複製了,傳給朋友") } else { format!("{what}做好了,但剪貼簿打不開") }, !ok);
            }
            Err(e) => {
                net.pending = None;
                net.say(e, true);
            }
        }
    }
    // 測試用:open 出現了就當成按了開房間
    if let Some(d) = net.test.clone()
        && std::fs::remove_file(d.join("open")).is_ok()
        && !net.on()
    {
        net.open_room(g);
        net.invite();
    }
    // 測試用:in.txt 出現了就當成按了貼上
    if let Some(d) = net.test.clone()
        && let Ok(t) = std::fs::read_to_string(d.join("in.txt"))
        && !t.trim().is_empty()
    {
        let _ = std::fs::remove_file(d.join("in.txt"));
        if net.host() {
            net.accept(&t);
        } else if !net.guest() {
            net.join(&t);
        }
    }

    // 客人還沒被歡迎的那條也要收(開了、歡迎、區塊)
    let host = net.host();
    if let Some(p) = net.pending.as_mut().filter(|_| !host) {
        let mut evs = p.peer.poll().into_iter();
        while let Some(e) = evs.next() {
            match e {
                Ev::Open => {
                    if let Some(p) = &mut net.pending {
                        p.open = true;
                        send(p, &json!({"t": "hi", "n": net.name, "v": VER}), false);
                    }
                    net.say("連上了,等房主…", false);
                }
                Ev::Text(s) => {
                    if let Ok(m) = serde_json::from_str::<Value>(&s)
                        && m["t"] == "wel"
                        && let Some(l) = net.pending.take()
                    {
                        net.links = vec![l];
                        guest_msg(net, g, inv, me, &m, wipe);
                        // 同一批收到的(區塊開始傳了)接著照客人的方式收
                        for e in evs.by_ref() {
                            guest_ev(net, g, inv, me, e, wipe);
                        }
                    } else if let Ok(m) = serde_json::from_str::<Value>(&s)
                        && m["t"] == "bye"
                    {
                        net.pending = None;
                        net.code = None;
                        net.say(if m["why"] == "ver" { "兩邊的遊戲版本不同,連不起來" } else { "房主關了房間" }, true);
                    }
                }
                Ev::Bin(_) => {}
                Ev::Closed(why) => {
                    net.pending = None;
                    net.code = None;
                    net.say(why, true);
                }
            }
            if net.pending.is_none() {
                break;
            }
        }
    }

    match net.role {
        Role::Alone => {}
        Role::Host => host_tick(net, g, inv, me, dt),
        Role::Guest => guest_tick(net, g, inv, me, dt, wipe),
    }
    // 打倒了 Boss:旁邊一起打的人也算打倒,主線才會往前
    for (r, p, wind) in std::mem::take(&mut g.story.fell) {
        if !net.host() {
            continue;
        }
        for q in net.players.iter().filter(|q| !q.cr && near3(q.p, p, BOSS_R)) {
            if let Some(l) = net.links.iter().find(|l| l.id == q.id) {
                send(l, &json!({"t": "boss", "down": r}), false);
            }
        }
        if wind {
            net.all(&json!({"t": "boss", "say": crate::act::wind_text(r)}), None, false);
        }
    }
    // 互打:自己揮劍打到的人(房主直接算,客人請房主算)
    for (to, d) in std::mem::take(&mut net.pvp_out) {
        if !net.pvp {
            continue;
        }
        if net.host() {
            let (p, by) = (me.body.pos, net.name.clone());
            net.pvp_hurt(to, d.clamp(1, 20), p[0], p[2], &by);
        } else if let Some(h) = net.links.first() {
            send(h, &json!({"t": "pvp", "to": to, "d": d}), false);
        }
    }
    if let Some(b) = &mut net.hit_by {
        b.1 -= dt;
        if b.1 <= 0.0 {
            net.hit_by = None;
        }
    }
    prune_ghosts(net, g);
    smooth(net, g, dt);

    // 倒下了:告訴大家
    let dead = g.health.dead;
    if dead && !net.was_dead && net.on() {
        // 剛被一起玩的人打過:算他打倒的
        let by = net.hit_by.take().map(|b| b.0).unwrap_or_default();
        let s = if by.is_empty() { format!("💀 {} 倒下了", net.name) } else { format!("💀 {by} 打倒了 {}", net.name) };
        net.sys(s.clone());
        if net.host() {
            net.all(&json!({"t": "sys", "m": s}), None, false);
        } else if let Some(h) = net.links.first() {
            send(h, &json!({"t": "dead", "by": by}), false);
        }
    }
    net.was_dead = dead;
}

/// 房主那邊自己的樣子('pl' 的一筆)
fn me_row(g: &Game, inv: &Inv, me: &Me) -> Value {
    let p = me.body.pos;
    json!([1, r2(p[0]), r2(p[1]), r2(p[2]), r2(me.yaw + std::f32::consts::PI), r2(me.pitch), me.body.flying as u8, g.health.dead as u8,
           inv.held(), (g.health.hurt_t > 0.0) as u8, inv.creative as u8, g.rpg.job.map_or(-1, |j| j as i64), g.rpg.lv, crate::wings::look(&g.worn), inv.left(&g.worn), crate::gesture::code(inv, &g.rpg)])
}

/// 跟上次傳出去的比:每塊改了的格子([x, y, z, 方塊, …]),順便更新影子;客人改過的(touched)一定送
fn scan(net: &mut Net, w: &World) -> Vec<(ChunkPos, Vec<i32>)> {
    let mut out = Vec::new();
    for [x, y, z] in std::mem::take(&mut net.touched) {
        let (cp, lx, lz) = crate::world::split(x, z);
        let id = w.get(x, y, z);
        // 跟影子不一樣的,下面本來就會送
        if w.chunks.contains_key(&cp) && net.shadow.get(&cp).is_some_and(|sh| sh[Chunk::idx(lx, y, lz)] == id) {
            out.push((cp, vec![x, y, z, id as i32]));
        }
    }
    for (cp, sh) in net.shadow.iter_mut() {
        let Some(c) = w.chunks.get(cp) else { continue };
        if c.blocks[..] == sh[..] {
            continue;
        }
        let mut e = Vec::new();
        for (i, (a, b)) in c.blocks.iter().zip(sh.iter_mut()).enumerate() {
            if a != b {
                *b = *a;
                let (x, y, z) = Chunk::cell(i);
                e.extend_from_slice(&[cp.0 * CW + x, y, cp.1 * CW + z, *a as i32]);
            }
        }
        out.push((*cp, e));
    }
    out
}

/// 房主:客人送來的格子,能改的留下來;每一格都記進 touched,下次 scan 把最後的樣子送回去。
/// 祭壇不給挖,所以不留:客人收到的就是原本的方塊
fn guest_edits(net: &mut Net, ars: &[crate::arena::Arena], e: &[Value]) -> Vec<Value> {
    let mut keep = Vec::new();
    for p in e.chunks(4).filter(|p| p.len() == 4) {
        let c = [int(&p[0]) as i32, int(&p[1]) as i32, int(&p[2]) as i32];
        if (Y0..CH).contains(&c[1]) && net.shadow.contains_key(&crate::world::split(c[0], c[2]).0) {
            net.touched.insert(c);
        }
        if !crate::arena::locked(ars, c) {
            keep.extend_from_slice(p);
        }
    }
    keep
}

/// 別人改的格子放進世界([x, y, z, 方塊, …])。
/// from_guest:房主收到客人的(濕的耕地從這時開始算一天;箱子被打掉,裡面的東西灑在房主的地上)
fn apply_edits(net: &mut Net, w: &mut World, mut drops: Option<&mut crate::drops::Drops>, e: &[Value], gr: Option<&[Value]>, from_guest: bool) {
    let guest = net.guest();
    for p in e.chunks(4) {
        if p.len() < 4 || !p.iter().all(Value::is_i64) {
            continue;
        }
        let (x, y, z, id) = (int(&p[0]) as i32, int(&p[1]) as i32, int(&p[2]) as i32, int(&p[3]));
        if !(Y0..CH).contains(&y) || !(0..256).contains(&id) {
            continue;
        }
        let id = id as u8;
        if id > block::LAST && id < CROP0 {
            continue;
        }
        let (cp, lx, lz) = crate::world::split(x, z);
        if guest && let Some(sh) = net.shadow.get_mut(&cp) {
            sh[Chunk::idx(lx, y, lz)] = id;
        }
        let old = w.get(x, y, z);
        if old == id {
            continue;
        }
        if block::is_chest(old)
            && !block::is_chest(id)
            && let Some(s) = w.take_chest(x, y, z)
            && let Some(d) = drops.as_deref_mut()
        {
            d.spill([x, y, z], &s);
        }
        let keep = (old >= CROP0 && id >= CROP0 && block::crop_of(old) == block::crop_of(id)).then(|| w.farm_v(x, y, z));
        w.set(x, y, z, id);
        if let Some(v) = keep {
            w.set_farm_v(x, y, z, v);
        }
        if from_guest && (id == block::FARM_W || id == block::FARM_FW) && old != block::FARM_W && old != block::FARM_FW {
            w.set_farm_v(x, y, z, 24.0);
        }
    }
    if let Some(gr) = gr {
        for p in gr.chunks(4) {
            if p.len() < 4 {
                continue;
            }
            let (x, y, z, v) = (int(&p[0]) as i32, int(&p[1]) as i32, int(&p[2]) as i32, int(&p[3]));
            if !(Y0..CH).contains(&y) {
                continue;
            }
            let b = w.get(x, y, z);
            if b >= CROP0 || (22..=24).contains(&b) {
                w.set_farm_v(x, y, z, v as f32 / 1000.0);
            }
        }
    }
}

/// 作物、蛋長了多少([x, y, z, 千分比, …]):只看這些區塊
fn farm_g<'a>(w: &World, cps: impl Iterator<Item = &'a ChunkPos>) -> Vec<i32> {
    let mut g = Vec::new();
    let mut cps: Vec<&ChunkPos> = cps.collect();
    cps.sort_unstable();
    for cp in cps {
        let Some(c) = w.chunks.get(cp) else { continue };
        let mut ks: Vec<_> = c.farm.iter().filter(|(k, v)| **v > 0.0 && { let b = c.blocks[**k as usize]; b >= CROP0 || (22..=24).contains(&b) }).collect();
        ks.sort_by_key(|(k, _)| **k);
        for (&k, &v) in ks {
            let (x, y, z) = Chunk::cell(k as usize);
            g.extend_from_slice(&[cp.0 * CW + x, y, cp.1 * CW + z, (v.min(1.0) * 1000.0).round() as i32]);
        }
    }
    g
}

fn disc_list(g: &Game) -> Vec<usize> {
    (0..32).filter(|c| g.farm.discovered >> c & 1 != 0).collect()
}

/// 特效 → 訊息:團 [x, y, z, 顏色, 幾顆, 散開, 往上, 符號] · 光圈 [第幾種, x, y, z]
fn fx_rows(list: &[&crate::fx::Sent]) -> (Vec<Value>, Vec<Value>) {
    use crate::fx::{RINGS, Sent};
    let (mut pu, mut ri) = (Vec::new(), Vec::new());
    for s in list {
        match s {
            Sent::Puff(f) if pu.len() < 40 => pu.push(json!([r2(f.p[0]), r2(f.p[1]), r2(f.p[2]), f.col, f.n.min(60), r2(f.spread), r2(f.up), f.glyph as u8])),
            Sent::Ring(n, p) if ri.len() < 12 => {
                if let Some(k) = RINGS.iter().position(|r| r == n) {
                    ri.push(json!([k, r2(p[0]), r2(p[1]), r2(p[2])]));
                }
            }
            _ => {}
        }
    }
    (pu, ri)
}
/// 收到的特效
fn fx_of(m: &Value) -> Vec<crate::fx::Sent> {
    use crate::fx::{RINGS, Sent};
    let mut out = Vec::new();
    for r in row(&m["pu"]).iter().take(40) {
        let r = row(r);
        if r.len() < 8 {
            continue;
        }
        let mut f = crate::mobs::Puff::new([num(&r[0]), num(&r[1]), num(&r[2])], int(&r[3]).clamp(0, 0xff_ffff) as u32, int(&r[4]).clamp(0, 60) as u32, num(&r[5]).clamp(0.0, 8.0), num(&r[6]).clamp(-8.0, 8.0));
        f.glyph = int(&r[7]) != 0;
        out.push(Sent::Puff(f));
    }
    for r in row(&m["ri"]).iter().take(12) {
        let r = row(r);
        if r.len() < 4 {
            continue;
        }
        if let Some(n) = RINGS.get(int(&r[0]).clamp(0, 99) as usize) {
            out.push(Sent::Ring(n, [num(&r[1]), num(&r[2]), num(&r[3])]));
        }
    }
    out
}
/// 別人叫出來的一隻:(主人, 主人那邊的編號, 種類, 位置, 面向, 剛出手)
type AllyRow = (u32, u32, usize, [f32; 3], f32, f32);

/// [主人, 編號, 種類, x, y, z, 面向, 剛出手]
fn ally_row(v: &Value) -> Option<AllyRow> {
    let r = row(v);
    (r.len() >= 8 && r.iter().all(Value::is_number)).then(|| {
        let k = (int(&r[2]).max(0) as usize).min(crate::mobs::ALLY_KINDS.len() + crate::mobs::KINDS.len() - 1);
        (int(&r[0]) as u32, int(&r[1]) as u32, k, [num(&r[3]), num(&r[4]), num(&r[5])], num(&r[6]), num(&r[7]).clamp(0.0, 1.0))
    })
}

/// 自己叫出來的動物(送給房主 / 客人):[主人, 編號, 種類, x, y, z, 面向, 剛出手]
fn own_allies(g: &Game, owner: u32) -> Vec<Value> {
    g.mobs.all_allies(&g.ally_q).filter(|a| a.ghost.is_none()).take(30)
        .map(|a| json!([owner, a.id, a.k, r2(a.x), r2(a.y), r2(a.z), r2(a.yaw), r2(a.at)])).collect()
}

/// 別人叫出來的動物照傳來的放:有的滑過去、新的放一隻、mine(主人) 範圍裡沒傳來的拿掉
fn put_allies(herd: &mut crate::mobs::Herd, to: &mut HashMap<(u32, u32), ([f32; 3], f32)>, rows: &[AllyRow], mine: impl Fn(u32) -> bool) {
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    for &(o, id, k, p, yaw, at) in rows {
        let key = (o, id);
        seen.insert(key);
        match herd.allies.iter().position(|a| a.ghost == Some(key)) {
            Some(i) if herd.allies[i].k == k => {
                let a = &mut herd.allies[i];
                a.at = a.at.max(at);
            }
            Some(i) => {
                // 種類變了(不會發生,保險):換一隻
                herd.kill_ally(i);
                herd.ghost_ally(key, k, p, yaw);
            }
            None => herd.ghost_ally(key, k, p, yaw),
        }
        to.insert(key, (p, yaw));
    }
    for i in (0..herd.allies.len()).rev() {
        if let Some(key) = herd.allies[i].ghost
            && mine(key.0)
            && !seen.contains(&key)
        {
            herd.kill_ally(i);
            to.remove(&key);
        }
    }
}

fn sent_at(s: &crate::fx::Sent) -> [f32; 3] {
    match s {
        crate::fx::Sent::Puff(f) => f.p,
        crate::fx::Sent::Ring(_, p) => *p,
    }
}
fn play(fx: &mut crate::fx::Fx, s: &crate::fx::Sent) {
    match s {
        crate::fx::Sent::Puff(f) => fx.play_puff(f),
        crate::fx::Sent::Ring(n, p) => fx.play_ring(n, *p),
    }
}

// ---- 房主 ----

fn host_tick(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, dt: f32) {
    // 連線的事件
    let mut gone: Vec<(u32, String)> = Vec::new();
    for k in 0..net.links.len() {
        let evs = net.links[k].peer.poll();
        if !evs.is_empty() && net.links[k].open {
            net.links[k].t = 0.0;
        }
        for e in evs {
            match e {
                Ev::Open => {
                    net.links[k].open = true;
                    net.links[k].t = 0.0;
                    net.dirty = true;
                }
                Ev::Text(s) => {
                    if let Ok(m) = serde_json::from_str::<Value>(&s) {
                        host_msg(net, g, inv, me, k, &m);
                    }
                }
                Ev::Bin(_) => {}
                Ev::Closed(why) => gone.push((net.links[k].id, why)),
            }
        }
        let l = &mut net.links[k];
        l.t += dt;
        if !l.open && l.t > 25.0 {
            gone.push((l.id, format!("連不上 {}:兩邊的網路可能互相擋住了", l.name)));
        } else if l.open && l.t > 20.0 {
            // 20 秒沒有任何消息(客人一秒傳 15 次位置):當成離開了
            gone.push((l.id, format!("{} 沒有回應,連線斷了", l.name)));
        }
    }
    for (id, why) in gone {
        drop_link(net, id, &why);
    }
    if !net.links.iter().any(|l| l.ready) {
        g.fx.sent.clear();
        net.fx_in.clear();
        let links = &net.links;
        net.shadow.retain(|cp, _| links.iter().any(|l| l.seen.contains(cp)));
        return;
    }
    stream(net, g);
    // 走到哪蓋到哪:清單變了就再送一次
    if net.lst_ver != g.story.ver {
        net.lst_ver = g.story.ver;
        net.all(&json!({"t": "lst", "f": lists(g)}), None, false);
    }
    net.tick += dt;
    if net.tick >= 0.1 {
        net.tick = 0.0;
        // 改過的方塊:只送給手上有那塊的人
        let e = scan(net, &g.world);
        if !e.is_empty() {
            for l in net.links.iter().filter(|l| l.ready) {
                let mine: Vec<i32> = e.iter().filter(|(cp, _)| l.seen.contains(cp)).flat_map(|(_, v)| v.iter().copied()).collect();
                for part in mine.chunks(ED_MAX * 4) {
                    send(l, &json!({"t": "ed", "e": part}), false);
                }
            }
        }
        chests(net, g);
        // 特效:自己這邊的、客人送來的(不送回給送的人),只給附近的人
        let mine = std::mem::take(&mut g.fx.sent);
        let from = std::mem::take(&mut net.fx_in);
        let me_row = me_row(g, inv, me);
        for l in net.links.iter().filter(|l| l.ready) {
            let at = net.players.iter().find(|q| q.id == l.id).map_or(me.body.pos, |q| q.p);
            send(l, &entities(net, g, l, at, &me_row), true);
            let list: Vec<&crate::fx::Sent> = mine.iter().chain(from.iter().filter(|(w, _)| *w != l.id).map(|(_, s)| s)).filter(|s| d2(sent_at(s), at) < NEAR2).collect();
            if !list.is_empty() {
                let (pu, ri) = fx_rows(&list);
                send(l, &json!({"t": "fx", "pu": pu, "ri": ri}), true);
            }
        }
    }
    net.env_t += dt;
    if net.env_t >= 1.0 {
        net.env_t = 0.0;
        net.all(&json!({"t": "env", "tod": g.clock.tod, "day": g.clock.day, "wxr": g.clock.wx, "par": g.clock.parade as u8, "wd": g.story.boss_beaten}), None, false);
    }
    net.pets_t += dt;
    if net.pets_t >= 1.0 {
        net.pets_t = 0.0;
        let all = g.pets.view();
        for l in net.links.iter().filter(|l| l.ready) {
            let at = net.players.iter().find(|q| q.id == l.id).map_or(me.body.pos, |q| q.p);
            let rows: Vec<Value> = all.0.iter().filter(|p| !p.wild && (p.o == l.name || d2([p.x, p.y, p.z], at) < NEAR2))
                .map(|p| json!([p.id, p.name, p.aff, p.fed, p.pat, p.mode, p.o])).collect();
            send(l, &json!({"t": "pets", "l": rows}), false);
        }
    }
    net.farm_t += dt;
    if net.farm_t >= 2.0 {
        net.farm_t = 0.0;
        let disc = disc_list(g);
        for l in net.links.iter().filter(|l| l.ready) {
            send(l, &json!({"t": "farm", "g": farm_g(&g.world, l.seen.iter()), "disc": disc}), false);
        }
    }
}

/// 送區塊:每個客人身邊視距內缺的(近的先),太遠的叫他拿掉
fn stream(net: &mut Net, g: &mut Game) {
    for k in 0..net.links.len() {
        if !net.links[k].ready {
            continue;
        }
        let id = net.links[k].id;
        let Some((at, view)) = net.players.iter().find(|q| q.id == id).map(|q| (q.to, q.view)) else { continue };
        let keep = (view + 2) * (view + 2);
        let c = crate::chunks::chunk_of(at);
        let l = &mut net.links[k];
        let far: Vec<ChunkPos> = l.seen.iter().filter(|cp| ((cp.0 - c.0) as i64).pow(2) + ((cp.1 - c.1) as i64).pow(2) > keep as i64).copied().collect();
        if !far.is_empty() {
            for cp in &far {
                l.seen.remove(cp);
            }
            let flat: Vec<i32> = far.iter().flat_map(|cp| [cp.0, cp.1]).collect();
            send(l, &json!({"t": "drop", "c": flat}), false);
        }
        if l.peer.buffered() >= BUF_MAX {
            continue;
        }
        let mut miss: Vec<(i32, ChunkPos)> = Vec::new();
        for dz in -view..=view {
            for dx in -view..=view {
                let cp = (c.0 + dx, c.1 + dz);
                if dx * dx + dz * dz <= view * view && !l.seen.contains(&cp) {
                    miss.push((dx * dx + dz * dz, cp));
                }
            }
        }
        miss.sort_unstable();
        for &(_, cp) in miss.iter().take(SEND_PER_FRAME) {
            crate::load_chunk_now(g, cp);
            let Some(ch) = g.world.chunks.get(&cp) else { continue };
            let l = &mut net.links[k];
            // 改過的(這次改了,或之前存過檔):整塊送(箱子裡的不送);沒改過的照種子自己生
            if ch.dirty || crate::save::has_chunk(&g.saves.dir, cp) {
                let mut c2 = ch.clone();
                c2.chests.clear();
                for p in pieces(cp, &crate::save::encode(&c2)) {
                    l.peer.send_bin(p);
                }
            } else {
                send(l, &json!({"t": "gen", "c": [cp.0, cp.1]}), false);
            }
            l.seen.insert(cp);
            net.shadow.entry(cp).or_insert_with(|| ch.blocks.clone());
        }
    }
    // 沒有人看得到的區塊不留影子(房主那邊可以卸下了)
    let links = &net.links;
    net.shadow.retain(|cp, _| links.iter().any(|l| l.seen.contains(cp)));
}

/// 有人打開的箱子:變了就告訴看著它的人;箱子不見了也說
fn chests(net: &mut Net, g: &mut Game) {
    let viewed: HashSet<[i32; 3]> = net.links.iter().filter_map(|l| l.chest).collect();
    net.chest_sent.retain(|p, _| viewed.contains(p));
    for p in viewed {
        let now = g.world.chest_mut(p[0], p[1], p[2]).map(|c| *c);
        match now {
            None => {
                net.chest_sent.remove(&p);
                for l in net.links.iter_mut().filter(|l| l.chest == Some(p)) {
                    l.chest = None;
                    send(l, &json!({"t": "chest", "a": "gone", "p": p}), false);
                }
            }
            Some(s) if net.chest_sent.get(&p) != Some(&s) => {
                net.chest_sent.insert(p, s);
                let m = json!({"t": "chest", "a": "data", "p": p, "s": slots_json(&s)});
                for l in net.links.iter().filter(|l| l.chest == Some(p)) {
                    send(l, &m, false);
                }
            }
            Some(_) => {}
        }
    }
}

/// 一個客人看到的(64 格內):怪物、動物(他自己的寵物不管多遠)、箭、地上的東西、其他玩家
fn entities(net: &Net, g: &Game, l: &Link, at: [f32; 3], me_row: &Value) -> Value {
    let near = |x: f32, z: f32| (x - at[0]).powi(2) + (z - at[2]).powi(2) < NEAR2;
    // 後面是動作:面向(沒算過是 null)、剛出手、Boss 吼叫、發怒、砸地、出招倒數、站在地上、強化第幾輪、蓄力、哪一招、出招的動作剩幾秒、出場剩幾秒
    let m: Vec<Value> = g.mobs.all(&g.mob_q).filter(|o| near(o.x, o.z)).take(100)
        .map(|o| json!([o.id, r2(o.x), r2(o.y), r2(o.z), (o.ht > 0.0) as u8, o.hp, o.k, o.mx,
                        if o.yw.is_nan() { Value::Null } else { json!(r2(o.yw)) }, r2(o.at), r2(o.rr), o.rg as u8, o.sl, r2(o.sc), o.gr as u8, o.round, r2(o.wu), o.cs, r2(o.ca), r2(o.en)])).collect();
    let p: Vec<Value> = g.pets.view().0.into_iter().filter(|o| near(o.x, o.z) || (!o.wild && o.o == l.name))
        .map(|o| json!([o.id, o.s, r2(o.x), r2(o.y), r2(o.z), r2(o.a), r2(o.amp), r2(o.grown), o.wild as u8, r2(o.hit), r2(o.rest)])).collect();
    let ar: Vec<Value> = g.mobs.all_arrows(&g.arrow_q).filter(|a| a.id > 0 && a.ghost != Some(l.id) && near(a.x, a.z)).take(60)
        .map(|a| json!([a.id, r2(a.x), r2(a.y), r2(a.z), r2(a.vx), r2(a.vy), r2(a.vz), a.k])).collect();
    let dr: Vec<Value> = g.drops.all(&g.drop_q).filter(|d| near(d.p[0], d.p[2])).take(120)
        .map(|d| json!([d.id, d.s.id, d.s.n, d.s.g, r2(d.p[0]), r2(d.p[1]), r2(d.p[2])])).collect();
    // 叫出來的動物:房主的、其他客人的(這個客人自己的不送回去)。[主人, 主人那邊的編號, 種類, x, y, z, 面向, 剛出手]
    let al: Vec<Value> = g.mobs.all_allies(&g.ally_q).filter(|a| near(a.x, a.z) && a.ghost.is_none_or(|k| k.0 != l.id)).take(30)
        .map(|a| {
            let (o, id) = a.ghost.unwrap_or((1, a.id));
            json!([o, id, a.k, r2(a.x), r2(a.y), r2(a.z), r2(a.yaw), r2(a.at)])
        }).collect();
    let mut pl = vec![me_row.clone()];
    for q in net.players.iter().filter(|q| q.id != l.id) {
        pl.push(json!([q.id, r2(q.p[0]), r2(q.p[1]), r2(q.p[2]), r2(q.a), r2(q.b), q.fly as u8, q.dead as u8, q.held, (q.ht > 0.0) as u8, q.cr as u8, q.j, q.lv, q.lk, q.left, q.act]));
    }
    // 村子裡的住戶:[編號, x, y, z, 面向, 坐著]
    let fo: Vec<Value> = g.folks.list.iter().filter(|d| near(d.p[0], d.p[2])).map(|d| json!([d.id, r2(d.p[0]), r2(d.p[1]), r2(d.p[2]), r2(d.a), d.sit as u8])).collect();
    json!({"t": "ent", "m": m, "p": p, "ar": ar, "pl": pl, "dr": dr, "al": al, "fo": fo})
}

fn drop_link(net: &mut Net, id: u32, why: &str) {
    let Some(k) = net.links.iter().position(|l| l.id == id) else { return };
    let l = net.links.remove(k);
    net.players.retain(|q| q.id != id);
    if l.ready {
        net.sys(format!("👋 {} 離開了", l.name));
        net.all(&json!({"t": "left", "id": id}), None, false);
    } else {
        net.say(why.to_string(), true);
    }
    net.dirty = true;
}

/// 自己旁邊、可以站的地方(給剛來的人)
fn spawn_near(g: &Game, me: &Me) -> [f32; 3] {
    let p = me.body.pos;
    let a = me.yaw + std::f32::consts::PI;
    let (fx, fz) = (a.sin(), a.cos());
    for (f, s) in [(1.5, 1.2), (1.5, -1.2), (0.0, 2.0), (0.0, -2.0), (-1.5, 0.0), (2.5, 0.0)] {
        let (x, z) = (p[0] + fx * f + fz * s, p[2] + fz * f - fx * s);
        let (bx, bz) = (x.floor() as i32, z.floor() as i32);
        let mut y = (p[1] + 1.5).floor() as i32;
        while y > Y0 && !block::solid(g.world.get(bx, y - 1, bz)) {
            y -= 1;
        }
        if y > Y0 && !block::solid(g.world.get(bx, y, bz)) && !block::solid(g.world.get(bx, y + 1, bz)) && (y as f32 - p[1]).abs() < 3.0 {
            return [x, y as f32, z];
        }
    }
    p
}

fn host_msg(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, k: usize, m: &Value) {
    let (id, name, col) = (net.links[k].id, net.links[k].name.clone(), net.links[k].col);
    let q = net.players.iter().position(|q| q.id == id);
    let qp = q.map(|q| net.players[q].p);
    match m["t"].as_str().unwrap_or("") {
        "hi" => {
            if int(&m["v"]) != VER {
                send(&net.links[k], &json!({"t": "bye", "why": "ver"}), false);
                net.say(format!("{name} 的遊戲版本不同,連不起來"), true);
                return;
            }
            if net.links[k].ready {
                return;
            }
            let s = spawn_near(g, me);
            let mut roster = vec![json!({"id": 1, "n": net.name, "c": 0, "x": r2(me.body.pos[0]), "y": r2(me.body.pos[1]), "z": r2(me.body.pos[2])})];
            for q in &net.players {
                roster.push(json!({"id": q.id, "n": q.name, "c": q.col, "x": r2(q.p[0]), "y": r2(q.p[1]), "z": r2(q.p[2])}));
            }
            let (wx, wy, wz) = (r2(s[0]), r2(s[1]), r2(s[2]));
            let gh = *net.gh.get_or_insert_with(|| gen_hash(&g.terrain));
            let npc: Vec<Value> = crate::people::spots(&g.story, &g.npc_q).iter().map(|s| json!([r2(s.x), r2(s.y), r2(s.z), r2(s.a)])).collect();
            let mut f = json!({"disc": disc_list(g), "day": g.clock.day, "tod": g.clock.tod, "wxr": g.clock.wx, "npc": npc});
            if let (Some(f), Value::Object(l)) = (f.as_object_mut(), lists(g)) {
                f.extend(l);
            }
            // 這個客人上次在這個世界的任務(沒來過:null)
            f["q"] = guest_quests(net, &g.saves.dir).get(&name).cloned().map_or(Value::Null, Value::String);
            send(&net.links[k], &json!({"t": "wel", "id": id, "col": col, "name": name, "host": net.name, "pvp": net.pvp, "players": roster,
                                        "x": wx, "y": wy, "z": wz, "seed": g.terrain.0.seed, "gh": gh, "f": f}), false);
            net.players.push(Other::new(id, &name, col, s));
            net.links[k].ready = true;
            net.all(&json!({"t": "join", "id": id, "n": name, "c": col, "x": wx, "y": wy, "z": wz}), Some(id), false);
            net.sys(format!("👋 {name} 加入了"));
            bevy::log::info!("連線:{name} 加入了");
            net.say(format!("{name} 加入了"), false);
        }
        "qs" => {
            // 客人在這個世界的任務改了:照他的名字記著,存檔時一起存
            let t = txt(&m["q"]);
            if t.len() <= 8000 {
                let q = crate::village::Quests::from_text(&t).to_text();
                guest_quests(net, &g.saves.dir).insert(name.clone(), q);
                net.gq_dirty = true;
            }
        }
        "me" => {
            let Some(q) = q else { return };
            let q = &mut net.players[q];
            let (Some(p), true) = (pt(m), m["a"].is_number() && m["b"].is_number()) else { return };
            q.to = p;
            q.ta = num(&m["a"]);
            q.tb = num(&m["b"]);
            q.fly = int(&m["f"]) != 0;
            q.dead = int(&m["d"]) != 0;
            q.held = int(&m["h"]).clamp(0, u16::MAX as i64) as Id;
            q.cr = int(&m["cr"]) != 0;
            q.j = int(&m["j"]) as i32;
            q.lv = int(&m["l"]) as i32;
            q.lk = int(&m["lk"]).clamp(0, u16::MAX as i64) as u16;
            q.left = int(&m["lh"]).clamp(0, u16::MAX as i64) as Id;
            q.act = crate::gesture::known(int(&m["ac"]));
            q.talk = usize::try_from(int(&m["tk"]).saturating_sub(1)).ok();
            // 調近的少送一點;沒說的(舊版)、調遠的都照預設
            if m["vd"].is_i64() {
                q.view = int(&m["vd"]).clamp(crate::view::DIST_MIN as i64, crate::VIEW as i64) as i32;
            }
            if int(&m["hu"]) != 0 {
                q.ht = 0.25;
            }
        }
        "ed" => {
            let Some(e) = m["e"].as_array() else { return };
            let keep = guest_edits(net, &g.story.arenas, e);
            apply_edits(net, &mut g.world, Some(&mut g.drops), &keep, m["g"].as_array().map(|v| &v[..]), true);
        }
        "hit" => {
            let Some(qp) = qp else { return };
            let mid = int(&m["m"]) as u32;
            let d = (int(&m["d"]) as i32).clamp(1, 160);
            let mut out = crate::mobs::Out::default();
            let mut herd = g.herd();
            let Some(i) = herd.list.iter().position(|o| o.id == mid) else { return };
            let kind = herd.list[i].k;
            let killed = herd.hurt(i, d, qp[0], qp[2], &mut out);
            drop(herd);
            if killed {
                let l = &net.links[k];
                send(l, &json!({"t": "xp", "n": crate::rpg::xp_for(kind), "k": kind}), false);
                let mut got: Vec<Value> = Vec::new();
                if out.core > 0 {
                    got.push(json!([items::DARK_CORE, out.core, 0]));
                }
                for (it, _) in out.drops.drain(..) {
                    got.push(json!([it, 1, 0]));
                }
                if !got.is_empty() {
                    send(l, &json!({"t": "give", "l": got, "c": 0, "ts": []}), false);
                }
                out.core = 0;
                out.killed.clear();
            }
            let feet = me.body.pos;
            crate::give_loot(g, inv, feet, out);
        }
        "pvp" => {
            let Some(qp) = qp else { return };
            if !net.pvp {
                return;
            }
            let to = int(&m["to"]) as u32;
            let d = (int(&m["d"]) as i32).clamp(1, 20);
            // 房主看到的位置打得到才算(跟揮劍一樣遠,多留一點給延遲)
            let at = if to == 1 { (!g.health.dead).then_some(me.body.pos) } else { net.players.iter().find(|o| o.id == to && !o.dead).map(|o| o.p) };
            let Some(at) = at else { return };
            if to == id || !near3(qp, at, crate::mobs::REACH + 2.0) {
                return;
            }
            if to == 1 {
                let c = inv.creative;
                g.health.hurt(d, Some((qp[0], qp[2])), &mut me.body, c);
                net.hit_by = Some((name.clone(), 5.0));
            } else {
                net.pvp_hurt(to, d, qp[0], qp[2], &name);
            }
        }
        "sleep" => {
            if g.clock.tod > 0.25 && g.clock.tod < 0.75 {
                send(&net.links[k], &json!({"t": "hint", "m": "🛏 只有晚上才能睡覺", "d": 1.5}), false);
            } else {
                if let Some(p) = cell(&m["p"]) {
                    crate::lodge::mine(&g.world, &mut g.story, p);
                }
                crate::sleep(g, inv);
                net.all(&json!({"t": "slept", "n": name}), None, false);
                inv.toast(format!("☀ 早安!{name} 睡了一覺,天亮了"));
            }
        }
        "chat" => {
            let s: String = txt(&m["m"]).trim().chars().take(80).collect();
            if s.is_empty() {
                return;
            }
            net.chat_line(&name, col, &s);
            net.all(&json!({"t": "chat", "n": name, "c": col, "m": s}), Some(id), false);
        }
        "dead" => {
            let by: String = txt(&m["by"]).chars().take(10).collect();
            let s = if by.is_empty() { format!("💀 {name} 倒下了") } else { format!("💀 {by} 打倒了 {name}") };
            net.sys(s.clone());
            net.all(&json!({"t": "sys", "m": s}), Some(id), false);
        }
        "boss" => {
            let Some(qi) = q else { return };
            let r = int(&m["r"]);
            let q = &net.players[qi];
            let no = if q.dead || !(0..=crate::arena::SKY as i64).contains(&r) {
                Some("叫不出 Boss".to_string())
            } else if r as usize == crate::arena::SKY {
                // 無名神社的鏡子:沒有召喚石,學客人的職業
                let (p, a) = said_at(m, q);
                let job = q.j.clamp(0, 3) as u8;
                match crate::shadow::call(g, p, a, job) {
                    Ok(s) => {
                        let say = format!("{name}:{s}");
                        net.all(&json!({"t": "boss", "say": say}), None, false);
                        inv.toast(say.clone());
                        net.sys(say);
                        None
                    }
                    Err(why) => Some(why),
                }
            } else {
                let cr = q.cr;
                let (p, a) = said_at(m, q);
                // 要站在那一區的祭壇旁邊(Boss 在石台上出來)
                match crate::arena::summon_for(cr, &g.story.arenas, &g.story.plan, r as usize, items::BOSS_N[r as usize], p) {
                    Err(why) => Some(why),
                    Ok(home) => {
                        let p = home.map_or(p, |o| o.base());
                        let here = if cr || r as usize == crate::arena::YOMI { r as usize } else { g.terrain.0.region_at_world(p[0].floor() as i32, p[2].floor() as i32) as usize };
                        let (peace, round) = (g.story.peace, g.story.rounds.next(r as usize));
                        let crate::Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut *g;
                        match crate::mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_boss(world, r as usize, round, here, peace, p, a, home) {
                            Ok(s) => {
                                send(&net.links[k], &json!({"t": "boss", "ok": items::BOSS0 + r as Id}), false);
                                let say = format!("{name}:{s}");
                                net.all(&json!({"t": "boss", "say": say}), None, false);
                                inv.toast(say.clone());
                                net.sys(say);
                                None
                            }
                            Err(why) => Some(why),
                        }
                    }
                }
            };
            if let Some(no) = no {
                send(&net.links[k], &json!({"t": "boss", "no": no}), false);
            }
        }
        // 客人的怪物召喚符。回答跟 Boss 用同一種訊息
        "mob" => {
            let Some(qi) = q else { return };
            let kind = int(&m["k"]);
            let q = &net.players[qi];
            if q.dead || !(0..crate::mobs::KINDS.len() as i64).contains(&kind) {
                return;
            }
            let (p, a) = said_at(m, q);
            let peace = g.story.peace;
            let crate::Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut *g;
            let re = match crate::mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_called(world, kind as usize, peace, p, a) {
                Ok(_) => json!({"t": "boss", "ok": items::mob_charm(kind as usize)}),
                Err(no) => json!({"t": "boss", "no": no}),
            };
            send(&net.links[k], &re, false);
        }
        // 客人的契約符:貼在哪隻身上(要離他夠近、不是 Boss),回他還要幾張
        "pact" => {
            let Some(qp) = qp else { return };
            let mid = int(&m["m"]) as u32;
            let mut herd = g.herd();
            let Some(i) = herd.list.iter().position(|o| o.id == mid && near3(qp, [o.x, o.y, o.z], crate::mobs::REACH + 3.0)) else { return };
            let kind = herd.list[i].k;
            if crate::band::slot(kind).is_none() {
                return;
            }
            let mut puffs = Vec::new();
            let left = crate::band::paste(&mut herd, i, &mut puffs);
            drop(herd);
            for p in &puffs {
                g.fx.puff(p);
            }
            send(&net.links[k], &json!({"t": "pact", "k": kind, "n": left}), false);
        }
        // 箱子:房主的世界裡的才算。客人改了送「從什麼變成什麼」,房主那邊還是「從」的樣子才改,不然說不行
        "chest" => {
            let Some(p) = cell(&m["p"]) else { return };
            let l = &mut net.links[k];
            match m["a"].as_str().unwrap_or("") {
                "open" => {
                    let close = qp.is_some_and(|qp| d2(qp, [p[0] as f32 + 0.5, 0.0, p[2] as f32 + 0.5]) < 100.0);
                    match g.world.chest_mut(p[0], p[1], p[2]).filter(|_| close) {
                        Some(c) => {
                            let s = *c;
                            l.chest = Some(p);
                            send(l, &json!({"t": "chest", "a": "data", "p": p, "s": slots_json(&s)}), false);
                            net.chest_sent.insert(p, s);
                        }
                        None => send(l, &json!({"t": "chest", "a": "gone", "p": p}), false),
                    }
                }
                "close" => {
                    if l.chest == Some(p) {
                        l.chest = None;
                    }
                }
                "set" => {
                    let (Some(from), Some(to)) = (slots_of(&m["from"]), slots_of(&m["to"])) else { return };
                    let Some(c) = g.world.chest_mut(p[0], p[1], p[2]) else {
                        l.chest = None;
                        send(l, &json!({"t": "chest", "a": "gone", "p": p}), false);
                        return;
                    };
                    if l.chest == Some(p) && *c == from {
                        *c = to;
                        g.world.chest_changed(p[0], p[1], p[2]);
                    } else {
                        let s = *c;
                        send(l, &json!({"t": "chest", "a": "no", "p": p, "s": slots_json(&s), "from": m["from"], "to": m["to"]}), false);
                    }
                }
                _ => {}
            }
        }
        // 客人挖到寶藏了:在他挖的那格放一個裝滿的寶箱
        "hoard" => {
            let (Some(p), Some(qp), b) = (cell(&m["p"]), qp, int(&m["b"])) else { return };
            let near = d2(qp, [p[0] as f32 + 0.5, p[1] as f32, p[2] as f32 + 0.5]) < 100.0;
            // 那裡已經有箱子就不放,不然會蓋掉裡面的東西
            let free = g.world.loaded(p[0], p[2]) && (Y0 + 1..CH).contains(&p[1]) && !block::is_chest(g.world.get(p[0], p[1], p[2]));
            if near && free && u8::try_from(b).is_ok_and(block::is_chest) && !crate::arena::locked(&g.story.arenas, p) {
                crate::treasure::bury(g, p, b as u8);
            }
        }
        // 客人第一次打開(或打破)一個寶箱
        "unseal" => {
            if let Some(p) = cell(&m["p"]) {
                crate::treasure::unseal(g, p);
            }
        }
        // 客人射的箭、火球:房主這邊放一支只給人看的(打中什麼由客人那邊算)
        "arrow" => {
            let mut herd = g.herd();
            for r in row(&m["l"]).iter().take(20) {
                let r = row(r);
                if r.len() < 7 || !r.iter().all(Value::is_number) || herd.arrows.len() > 200 {
                    continue;
                }
                let v: Vec<f32> = r.iter().map(num).collect();
                let kind = int(&r[6]).clamp(0, 4) as u8;
                let mut a = crate::mobs::Arrow::new([v[0], v[1], v[2]], [v[3], v[4], v[5]], if kind > 0 { 2.5 } else { 4.0 }, 0);
                a.k = kind;
                a.ghost = Some(id);
                herd.arrows.push(crate::mobs::Held::New(a));
            }
        }
        // 客人丟出去的東西(背包丟的、箱子丟的、背包滿了掉的):掉在房主的世界
        "toss" => {
            let Some(qp) = qp else { return };
            for r in row(&m["l"]).iter().take(40) {
                let r = row(r);
                if r.len() < 10 || !r.iter().all(Value::is_number) {
                    continue;
                }
                let (it, n) = (int(&r[0]), int(&r[1]));
                if !(1..=u16::MAX as i64).contains(&it) || !items::exists(it as Id) || n < 1 || n > items::max_stack(it as Id) as i64 {
                    continue;
                }
                let s = Slot { id: it as Id, n: n as u16, g: int(&r[2]).clamp(0, u32::MAX as i64) as u32 };
                let mut p = [num(&r[3]), num(&r[4]), num(&r[5])];
                if d2(p, qp) > 100.0 {
                    p = [qp[0], qp[1] + 1.0, qp[2]];
                }
                let v = [num(&r[6]).clamp(-20.0, 20.0), num(&r[7]).clamp(-20.0, 20.0), num(&r[8]).clamp(-20.0, 20.0)];
                g.drops.spawn(s, p, v, num(&r[9]).clamp(0.0, 5.0));
            }
        }
        // 客人走到地上的東西旁邊:房主看還在、真的在旁邊,就給他(他背包放得下幾個就給幾個)
        "pick" => {
            let Some(qp) = qp else { return };
            let (did, room) = (int(&m["id"]) as u32, int(&m["n"]).clamp(0, u16::MAX as i64) as u16);
            let mut pile = crate::drops::pile(&mut g.drops, &mut g.drop_q);
            let Some(i) = pile.list.iter().position(|d| d.id == did) else { return };
            let d = &mut pile.list[i];
            let (dx, dy, dz) = (d.p[0] - qp[0], d.p[1] - (qp[1] + 0.5), d.p[2] - qp[2]);
            if d.pick > 0.0 || dx * dx + dy * dy + dz * dz > 9.0 || room == 0 {
                return;
            }
            let s = d.s;
            let n = room.min(s.n);
            if n >= s.n {
                pile.kill(i);
            } else {
                d.s.n -= n;
            }
            drop(pile);
            send(&net.links[k], &json!({"t": "give", "l": [[s.id, n, s.g]], "c": 0, "ts": [], "pk": 1}), false);
        }
        // 客人點了動物、按了寵物頁
        "pet" => {
            let pid = int(&m["id"]) as u32;
            let day = g.clock.day;
            let a = m["a"].as_str().unwrap_or("");
            let mut pen = g.pets.pen();
            if a == "use" {
                let Some(qp) = qp else { return };
                let Some(i) = pen.list.iter().position(|p| p.id == pid) else { return };
                if d2([pen.list[i].x, 0.0, pen.list[i].z], qp) > 64.0 {
                    return;
                }
                let held = int(&m["h"]).clamp(0, u16::MAX as i64) as Id;
                let u = pen.use_by(i, held, day, m["cr"] == true, &name);
                drop(pen);
                for f in &u.puffs {
                    g.fx.puff(f);
                }
                if u.used {
                    let hint = u.hint.map(|(s, t)| json!([s, t]));
                    send(&net.links[k], &json!({"t": "pet", "a": "used", "take": u.take, "tame": u.tame, "fed": u.fed, "hint": hint, "toast": u.toast}), false);
                }
                return;
            }
            // 寵物頁的事:只有主人能做
            let mine = |pen: &crate::pets::Pen, pid: u32| pen.list.iter().any(|p| p.id == pid && p.mine(&name));
            match a {
                "mode" if mine(&pen, pid) => pen.toggle_mode(pid),
                "call" if mine(&pen, pid) => {
                    if let Some(p) = pen.list.iter_mut().find(|p| p.id == pid) {
                        p.mode = 0;
                    }
                    pen.calls.push(pid);
                }
                "callall" => {
                    let ids: Vec<u32> = pen.list.iter().filter(|p| p.mine(&name)).map(|p| p.id).collect();
                    for p in pen.list.iter_mut().filter(|p| p.mine(&name)) {
                        p.mode = 0;
                    }
                    pen.calls.extend(ids);
                }
                "name" if mine(&pen, pid) => pen.rename(pid, &txt(&m["v"])),
                "free" if mine(&pen, pid) => {
                    if let Some(s) = pen.free(pid) {
                        drop(pen);
                        send(&net.links[k], &json!({"t": "toast", "m": s}), false);
                    }
                }
                _ => {}
            }
        }
        // 客人叫出來的動物:房主這邊照著畫,再轉給看得到的其他客人(entities)
        "al" => {
            let rows: Vec<AllyRow> = row(&m["l"]).iter().take(30).filter_map(ally_row).map(|a| (id, a.1, a.2, a.3, a.4, a.5)).collect();
            let mut herd = g.herd();
            put_allies(&mut herd, &mut net.ally_to, &rows, |o| o == id);
        }
        // 客人放了治療術(派系「聖光」):補到 6 格內的房主和其他客人
        "heal" => {
            let Some(qp) = qp else { return };
            let n = (int(&m["n"]) as i32).clamp(1, HEAL_MAX);
            let said = pt(m).filter(|p| (0..3).map(|i| (p[i] - qp[i]).powi(2)).sum::<f32>() < 16.0).unwrap_or(qp);
            if !g.health.dead && near3(me.body.pos, said, HEAL_R) {
                g.health.hp = (g.health.hp + n).min(g.health.max);
                inv.show_hint(format!("{name} 的治療術補了 {n} 點血"), 1.5);
                let p = me.body.pos;
                g.fx.puff(&crate::mobs::Puff::glyph([p[0], p[1] + 0.6, p[2]], 0x8fe0a0, 6, 0.8, 1.4));
            }
            let ps: Vec<(u32, [f32; 3], bool)> = net.players.iter().map(|q| (q.id, q.p, q.dead)).collect();
            heal_guests(net, &mut g.fx, &ps, said, n, &name, Some(id));
        }
        // 客人那邊的特效:房主這邊也放,再轉給其他人
        "fx" => {
            for s in fx_of(m) {
                play(&mut g.fx, &s);
                net.fx_in.push((id, s));
            }
        }
        _ => {}
    }
}

// ---- 客人 ----

/// 客人收到房主的一件事
fn guest_ev(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, e: Ev, wipe: &mut Vec<bevy::prelude::Entity>) {
    match e {
        Ev::Text(s) => {
            if let Ok(m) = serde_json::from_str::<Value>(&s) {
                guest_msg(net, g, inv, me, &m, wipe);
            }
        }
        Ev::Bin(b) => match feed(&mut net.part, &b) {
            Ok(Some((cp, data))) => match crate::save::decode(&data) {
                Some(mut c) => {
                    if c.shallow {
                        g.terrain.0.deepen(cp, &mut c);
                    }
                    put(net, g, cp, c)
                }
                None => net.leave = Some("收到壞掉的區塊,請重新連一次".into()),
            },
            Ok(None) => {}
            Err(e) => net.leave = Some(format!("{e},請重新連一次")),
        },
        Ev::Closed(why) => {
            if net.leave.is_none() {
                net.leave = Some(format!("跟房主的連線斷了({why}),回到自己的世界"));
            }
        }
        Ev::Open => {}
    }
}

/// 客人:房主送來(或叫我們照種子生)的一塊放進世界
fn put(net: &mut Net, g: &mut Game, cp: ChunkPos, c: Chunk) {
    net.shadow.insert(cp, c.blocks.clone());
    crate::chunks::put_chunk(&mut g.world, &mut g.chunks, cp, c);
}

fn guest_tick(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, dt: f32, wipe: &mut Vec<bevy::prelude::Entity>) {
    let Some(h) = net.links.first() else { return };
    let evs = h.peer.poll();
    if let Some(h) = net.links.first_mut() {
        h.t = if evs.is_empty() { h.t + dt } else { 0.0 };
        // 20 秒沒有房主的消息(房主一秒傳 10 次):連線斷了
        if h.t > 20.0 && net.leave.is_none() {
            net.leave = Some("房主 20 秒沒有消息,連線斷了,回到自己的世界".into());
        }
    }
    for e in evs {
        guest_ev(net, g, inv, me, e, wipe);
    }
    let Some(h) = net.links.first() else { return };
    if !h.ready {
        return;
    }
    net.me_t += dt;
    if net.me_t >= 0.066 {
        net.me_t = 0.0;
        let p = me.body.pos;
        send(h, &json!({"t": "me", "x": r2(p[0]), "y": r2(p[1]), "z": r2(p[2]), "a": r2(me.yaw + std::f32::consts::PI), "b": r2(me.pitch),
                        "f": me.body.flying as u8, "d": g.health.dead as u8, "h": inv.held(), "cr": inv.creative as u8, "hu": (g.health.hurt_t > 0.0) as u8,
                        "j": g.rpg.job.map_or(-1, |j| j as i64), "l": g.rpg.lv, "lk": crate::wings::look(&g.worn), "lh": inv.left(&g.worn), "ac": crate::gesture::code(inv, &g.rpg),
                        "tk": inv.dweller().map_or(0, |i| i + 1), "vd": g.view.range(net)}), true);
    }
    // 自己打到的怪物(房主算血)
    for (id, d) in std::mem::take(&mut g.mobs.hits) {
        send(h, &json!({"t": "hit", "m": id, "d": d.clamp(1, 160)}), false);
    }
    // 自己射的箭:房主那邊也放一支給大家看
    let shot = std::mem::take(&mut g.mobs.shot);
    if !shot.is_empty() {
        let l: Vec<Value> = shot.iter().map(|(p, v, k)| json!([r2(p[0]), r2(p[1]), r2(p[2]), r2(v[0]), r2(v[1]), r2(v[2]), k])).collect();
        send(h, &json!({"t": "arrow", "l": l}), false);
    }
    // 自己丟出去的東西:掉在房主的世界
    let out = std::mem::take(&mut g.drops.out);
    // 房主一則最多收 40 個:多的分幾則送
    for out in out.chunks(40) {
        let l: Vec<Value> = out.iter().map(|(s, p, v, pk)| json!([s.id, s.n, s.g, r2(p[0]), r2(p[1]), r2(p[2]), r2(v[0]), r2(v[1]), r2(v[2]), r2(*pk)])).collect();
        send(h, &json!({"t": "toss", "l": l}), false);
    }
    // 寵物頁按的
    g.pets.st.calls.clear();
    for (id, a, v) in std::mem::take(&mut g.pets.st.asks) {
        send(h, &json!({"t": "pet", "a": a, "id": id, "v": v}), false);
    }
    guest_chest(net, g, inv);
    guest_pick(net, g, inv, me, dt);
    net.tick += dt;
    if net.tick >= 0.1 {
        net.tick = 0.0;
        let sent = std::mem::take(&mut g.fx.sent);
        if !sent.is_empty()
            && let Some(h) = net.links.first()
        {
            let (pu, ri) = fx_rows(&sent.iter().collect::<Vec<_>>());
            send(h, &json!({"t": "fx", "pu": pu, "ri": ri}), true);
        }
        // 自己叫出來的動物:給房主和其他人看(都走了再說一次,這次不能掉)
        let al = own_allies(g, net.id);
        if (!al.is_empty() || net.al_sent)
            && let Some(h) = net.links.first()
        {
            let gone = al.is_empty();
            send(h, &json!({"t": "al", "l": al}), !gone);
            net.al_sent = !gone;
        }
        // 任務改了:告訴房主,他照你的名字存在他的世界
        let qt = g.quests.to_text();
        if qt != net.q_sent
            && let Some(h) = net.links.first()
        {
            send(h, &json!({"t": "qs", "q": qt}), false);
            net.q_sent = qt;
        }
        let e: Vec<i32> = scan(net, &g.world).into_iter().flat_map(|(_, v)| v).collect();
        let Some(h) = net.links.first() else { return };
        for part in e.chunks(ED_MAX * 4) {
            let mut gr = Vec::new();
            for p in part.chunks(4) {
                let b = p[3] as u8;
                if b >= CROP0 || (22..=24).contains(&b) {
                    gr.extend_from_slice(&[p[0], p[1], p[2], (g.world.farm_v(p[0], p[1], p[2]) * 1000.0).round() as i32]);
                }
            }
            send(h, &json!({"t": "ed", "e": part, "g": gr}), false);
        }
    }
}

/// 客人的箱子:打開、關上告訴房主;裡面跟房主說的不一樣了(自己拿了、放了),送「從什麼變成什麼」
fn guest_chest(net: &mut Net, g: &mut Game, inv: &mut Inv) {
    let Some(h) = net.links.first() else { return };
    let want = inv.chest;
    if let Some(gc) = &net.gchest
        && Some(gc.at) != want
    {
        let p = gc.at;
        if let Some(base) = gc.base
            && let Some(c) = g.world.chest_mut(p[0], p[1], p[2])
            && *c != base
        {
            send(h, &json!({"t": "chest", "a": "set", "p": p, "from": slots_json(&base), "to": slots_json(c)}), false);
        }
        send(h, &json!({"t": "chest", "a": "close", "p": p}), false);
        // 箱子裡的東西是房主的:關上就不留(之後打破這個箱子時才不會灑兩次)
        g.world.take_chest(p[0], p[1], p[2]);
        net.gchest = None;
    }
    if let Some(p) = want
        && net.gchest.is_none()
    {
        let Some(c) = g.world.chest_mut(p[0], p[1], p[2]) else { return };
        net.gchest = Some(GChest { at: p, base: None, pre: *c });
        send(h, &json!({"t": "chest", "a": "open", "p": p}), false);
    }
    if let Some(gc) = &mut net.gchest
        && let Some(base) = gc.base
        && let Some(c) = g.world.chest_mut(gc.at[0], gc.at[1], gc.at[2])
        && *c != base
    {
        send(h, &json!({"t": "chest", "a": "set", "p": gc.at, "from": slots_json(&base), "to": slots_json(c)}), false);
        gc.base = Some(*c);
    }
}

/// 客人:箱子動過的東西退回背包(plus 比 minus 多的:箱子多了 → 還給背包;少了 → 從背包拿走)
fn undo(g: &mut Game, inv: &mut Inv, feet: [f32; 3], plus: &[Slot], minus: &[Slot]) {
    for (id, gg, d) in delta(plus, minus) {
        if d > 0 {
            let left = inv.give(id, d.min(u16::MAX as i32) as u16, gg);
            if left > 0 {
                g.drops.at_feet(feet, Slot { id, n: left, g: gg });
            }
        } else {
            // 屬性也要一樣:背包裡可能有另一件同種的裝備。剛丟進垃圾桶的也算,不然拿回來會多一份
            let mut need = (-d) as u32;
            for s in inv.bag.s.iter_mut().chain([&mut inv.trash]).filter(|s| (s.id, s.g) == (id, gg)) {
                let k = need.min(s.n as u32);
                s.n -= k as u16;
                need -= k;
                if s.n == 0 {
                    *s = Slot::EMPTY;
                }
            }
        }
    }
    inv.dirty = true;
}

/// 客人:走到地上的東西旁邊,問房主能不能撿
fn guest_pick(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &Me, dt: f32) {
    net.pick_t -= dt;
    net.asked.retain(|_, t| {
        *t -= dt;
        *t > 0.0
    });
    if net.pick_t > 0.0 || g.health.dead || inv.creative || !me.ready {
        return;
    }
    let f = me.body.pos;
    let hit = g.drops.all(&g.drop_q).find(|d| {
        let (dx, dy, dz) = (d.p[0] - f[0], d.p[1] - (f[1] + 0.5), d.p[2] - f[2]);
        dx * dx + dy * dy + dz * dz < 2.25 && !net.asked.contains_key(&d.id) && inv.bag.room_for(d.s.id, d.s.n) > 0
    });
    if let Some(d) = hit
        && let Some(h) = net.links.first()
    {
        send(h, &json!({"t": "pick", "id": d.id, "n": inv.bag.room_for(d.s.id, d.s.n)}), false);
        net.asked.insert(d.id, 1.0);
        net.pick_t = 0.1;
    }
}

fn guest_msg(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, m: &Value, wipe: &mut Vec<bevy::prelude::Entity>) {
    let ready = net.links.first().is_some_and(|h| h.ready);
    match m["t"].as_str().unwrap_or("") {
        "wel" => {
            // 自己的世界先存好(之後只存口袋:背包、錢、職業、裝備)
            crate::save_all(g, me, inv);
            net.role = Role::Guest;
            net.id = int(&m["id"]) as u32;
            net.col = int(&m["col"]) as usize % MAX;
            net.name = clean_name(&txt(&m["name"]));
            net.pvp = m["pvp"].as_bool().unwrap_or(false);
            if let Some(h) = net.links.first_mut() {
                let n = txt(&m["host"]);
                if !n.is_empty() {
                    h.name = n;
                }
            }
            net.players.clear();
            for q in m["players"].as_array().into_iter().flatten() {
                let p = pt(q).unwrap_or_default();
                net.players.push(Other::new(int(&q["id"]) as u32, &txt(&q["n"]), int(&q["c"]) as usize % MAX, p));
            }
            net.spawn = pt(m).unwrap_or_default();
            net.code = None;
            // 換成房主那張地圖。離開時會重開遊戲,自己的地圖就回來了
            if let Some(s) = m["seed"].as_u64()
                && s as u32 != g.terrain.0.seed
            {
                g.terrain.0 = std::sync::Arc::new(crate::terrain::Gen::new(s as u32));
            }
            if m["gh"].as_u64() != Some(gen_hash(&g.terrain) as u64) {
                if let Some(h) = net.links.first() {
                    send(h, &json!({"t": "bye"}), false);
                }
                net.leave = Some("兩邊的地形不一樣(遊戲版本不同),連不起來".into());
                return;
            }
            // 任務用房主幫你存的那份(自己世界的剛剛存好了,回去時讀回來)。
            // 第一次來:主線、見面禮照自己的帶進來,其他的從頭開始
            if let Some(t) = m["f"]["q"].as_str() {
                *g.quests = crate::village::Quests::from_text(t);
                net.q_sent = g.quests.to_text();
            } else {
                g.quests.abroad();
                net.q_sent = String::new();
            }
            arrive(net, g, inv, me, &m["f"], wipe);
        }
        _ if !ready => {
            if m["t"] == "bye" {
                net.leave = Some("房主關了房間".into());
            }
        }
        "lst" => set_lists(g, &m["f"]),
        "gen" => {
            let c = row(&m["c"]);
            if c.len() == 2 && c.iter().all(|c| c.as_i64().is_some_and(|c| c.abs_diff(0) < 1 << 21)) {
                let cp = (int(&c[0]) as i32, int(&c[1]) as i32);
                let ch = g.terrain.0.generate(cp);
                put(net, g, cp, ch);
            }
        }
        "drop" => {
            for c in row(&m["c"]).chunks(2) {
                if c.len() == 2 {
                    let cp = (int(&c[0]) as i32, int(&c[1]) as i32);
                    net.shadow.remove(&cp);
                    wipe.extend(crate::chunks::drop_chunk(&mut g.world, &mut g.chunks, cp));
                }
            }
        }
        "ed" => {
            if let Some(e) = m["e"].as_array() {
                apply_edits(net, &mut g.world, None, e, None, false);
            }
        }
        "env" => {
            g.clock.tod = num(&m["tod"]).rem_euclid(1.0);
            g.clock.day = int(&m["day"]).max(1) as u32;
            g.clock.parade = crate::parade::Parade::from_u8(int(&m["par"]) as u8);
            // 哪幾道風回來了照房主的(舊版的房主不會說:沒有風)
            g.story.boss_beaten = (int(&m["wd"]) & 127) as u8;
            set_weather(&mut g.clock, m);
        }
        "farm" => {
            let mut map: HashMap<(i32, i32, i32), f32> = HashMap::new();
            for p in row(&m["g"]).chunks(4) {
                if p.len() == 4 {
                    map.insert((int(&p[0]) as i32, int(&p[1]) as i32, int(&p[2]) as i32), int(&p[3]) as f32 / 1000.0);
                }
            }
            for (cp, c) in g.world.chunks.iter_mut() {
                for (&k, v) in c.farm.iter_mut() {
                    let b = c.blocks[k as usize];
                    if b >= CROP0 || (22..=24).contains(&b) {
                        let (x, y, z) = Chunk::cell(k as usize);
                        *v = map.get(&(cp.0 * CW + x, y, cp.1 * CW + z)).copied().unwrap_or(0.0);
                    }
                }
            }
            for c in m["disc"].as_array().into_iter().flatten() {
                let c = int(c);
                if (0..32).contains(&c) {
                    g.farm.discovered |= 1 << c;
                }
            }
        }
        "ent" => ent(net, g, m),
        "pets" => {
            let mut pen = g.pets.pen();
            for r in row(&m["l"]) {
                let r = row(r);
                if r.len() < 7 {
                    continue;
                }
                let Some(p) = pen.list.iter_mut().find(|p| p.id == int(&r[0]) as u32) else { continue };
                p.name = txt(&r[1]).chars().take(8).collect();
                p.aff = int(&r[2]).clamp(0, 100) as i32;
                p.fed = int(&r[3]).max(0) as u32;
                p.pat = int(&r[4]).max(0) as u32;
                p.mode = int(&r[5]).clamp(0, 1) as u8;
                p.o = clean_name(&txt(&r[6]));
                p.wild = false;
            }
        }
        "pet" => {
            if m["a"] == "used" {
                if m["take"] == true && !inv.creative {
                    inv.take_held();
                }
                if m["tame"] == true {
                    inv.notes.push(crate::prog::Ev::Tame);
                }
                if m["fed"] == true {
                    inv.notes.push(crate::prog::Ev::Feed);
                }
                if let Some(h) = m["hint"].as_array().filter(|h| h.len() == 2) {
                    inv.show_hint(&plain(&txt(&h[0])), num(&h[1]).clamp(0.5, 5.0));
                }
                if let Some(t) = m["toast"].as_str() {
                    inv.toast(plain(t));
                }
            }
        }
        "chest" => guest_chest_msg(net, g, inv, me, m),
        "fx" => {
            for s in fx_of(m) {
                play(&mut g.fx, &s);
            }
        }
        "join" => {
            let p = pt(m).unwrap_or_default();
            let n = txt(&m["n"]);
            net.players.push(Other::new(int(&m["id"]) as u32, &n, int(&m["c"]) as usize % MAX, p));
            net.sys(format!("👋 {n} 加入了"));
            net.dirty = true;
        }
        "left" => {
            let id = int(&m["id"]) as u32;
            if let Some(k) = net.players.iter().position(|q| q.id == id) {
                let q = net.players.remove(k);
                net.sys(format!("👋 {} 離開了", q.name));
            }
            net.dirty = true;
        }
        "chat" => {
            let s: String = txt(&m["m"]).chars().take(80).collect();
            net.chat_line(&txt(&m["n"]), int(&m["c"]) as usize % MAX, &s);
        }
        "sys" => net.sys(txt(&m["m"])),
        "hurt" => {
            let d = (int(&m["d"]) as i32).clamp(1, 20);
            let from = (m["fx"].is_number() && m["fz"].is_number()).then(|| (num(&m["fx"]), num(&m["fz"])));
            let c = inv.creative;
            g.health.hurt(d, from, &mut me.body, c);
            if int(&m["pv"]) == 1 {
                let by: String = txt(&m["by"]).chars().take(10).collect();
                if !by.is_empty() {
                    net.hit_by = Some((by, 5.0));
                }
            }
        }
        "heal" => {
            if !g.health.dead {
                let n = (int(&m["n"]) as i32).clamp(1, HEAL_MAX);
                g.health.hp = (g.health.hp + n).min(g.health.max);
                let by: String = txt(&m["by"]).chars().take(10).collect();
                if !by.is_empty() {
                    inv.show_hint(format!("{by} 的治療術補了 {n} 點血"), 1.5);
                }
            }
        }
        "give" => {
            let feet = me.body.pos;
            let picked = m["pk"] == 1;
            for r in m["l"].as_array().into_iter().flatten() {
                let r = row(r);
                let (Some(id), Some(n)) = (r.first().map(int), r.get(1).map(int)) else { continue };
                let gg = r.get(2).map(int).unwrap_or(0).clamp(0, u32::MAX as i64) as u32;
                if !(1..=u16::MAX as i64).contains(&id) || !items::exists(id as Id) {
                    continue;
                }
                let n = n.clamp(1, 999) as u16;
                let left = inv.give(id as Id, n, gg);
                if left > 0 {
                    g.drops.at_feet(feet, Slot { id: id as Id, n: left, g: gg });
                }
                if picked {
                    inv.picked(id as Id, n);
                }
            }
            if picked {
                g.sfx.play(crate::sound::Snd::Pickup);
            }
            g.wallet.coins += int(&m["c"]).clamp(0, 1_000_000) as u32;
            for t in m["ts"].as_array().into_iter().flatten() {
                if let Some(s) = t.get(0).and_then(|s| s.as_str()) {
                    inv.toast(plain(s));
                }
            }
            inv.dirty = true;
        }
        "toast" => inv.toast(plain(&txt(&m["m"]))),
        "hint" => inv.show_hint(&plain(&txt(&m["m"])), num(&m["d"]).clamp(0.5, 5.0)),
        "set" => {
            let p = m["pvp"].as_bool().unwrap_or(false);
            if p != net.pvp {
                net.pvp = p;
                net.sys(if p { "⚔ 房主打開了玩家互打" } else { "🕊 房主關掉了玩家互打" });
            }
        }
        "slept" => {
            g.clock.sleep_fade = 1.0;
            g.health.hp = g.health.max;
            inv.toast(format!("☀ 早安!{} 睡了一覺,天亮了", txt(&m["n"])));
        }
        "bye" => {
            net.leave = Some(if m["why"] == "ver" { "兩邊的遊戲版本不同,回到自己的世界".into() } else { "房主關了房間,回到自己的世界".into() });
        }
        "boss" => {
            if let Some(s) = m["say"].as_str() {
                inv.toast(plain(s));
                net.sys(s);
            }
            if let Some(s) = m["no"].as_str() {
                inv.show_hint(&plain(s), 2.0);
            }
            // 旁邊的 Boss 被打倒了
            if let Some(r) = m["down"].as_u64().map(|r| r as usize).filter(|&r| r < crate::village::MAIN) {
                inv.notes.push(crate::prog::Ev::Boss(r));
            }
            // 我們的召喚石成功了:拿掉一個
            if let Some(ok) = m["ok"].as_i64().and_then(|v| Id::try_from(v).ok())
                && !inv.creative
            {
                spend(inv, ok);
            }
        }
        // 契約符貼好了:哪一種、還要幾張
        "pact" => {
            let k = int(&m["k"]).clamp(0, crate::mobs::KINDS.len() as i64 - 1) as usize;
            crate::band::stuck(g, inv, k, (int(&m["n"]) as i32).clamp(0, 2));
        }
        "xp" => {
            let n = (int(&m["n"]) as i32).clamp(0, 5000);
            g.rpg.gain_xp(n);
            let k = int(&m["k"]) as usize;
            if k < crate::mobs::KINDS.len() {
                inv.notes.push(crate::prog::Ev::Kill(k));
            }
        }
        _ => {}
    }
}

/// 拿掉一個用掉的東西:手上的先拿;等房主回答時換了手上的格子,就從背包裡拿
fn spend(inv: &mut Inv, id: Id) {
    if inv.held() == id {
        inv.take_held();
    } else if inv.bag.take(id, 1) {
        inv.dirty = true;
    }
}

/// 客人:房主說箱子裡是什麼、說不行、說箱子不見了
fn guest_chest_msg(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &Me, m: &Value) {
    let Some(p) = cell(&m["p"]) else { return };
    let Some(gc) = net.gchest.as_mut().filter(|c| c.at == p) else { return };
    let feet = me.body.pos;
    let Some(local) = g.world.chest_mut(p[0], p[1], p[2]).map(|c| *c) else { return };
    let s = match m["a"].as_str().unwrap_or("") {
        "data" => {
            let Some(s) = slots_of(&m["s"]) else { return };
            match gc.base {
                // 房主的還沒到就先動了:動的不算,退回背包
                None => {
                    let pre = gc.pre;
                    gc.base = Some(s);
                    undo(g, inv, feet, &local, &pre);
                }
                Some(base) if local == base => gc.base = Some(s),
                // 自己這邊還有沒送的:先送(房主那邊變了的話會說不行)
                Some(base) => {
                    if let Some(h) = net.links.first() {
                        send(h, &json!({"t": "chest", "a": "set", "p": p, "from": slots_json(&base), "to": slots_json(&local)}), false);
                    }
                    gc.base = Some(local);
                    return;
                }
            }
            s
        }
        // 房主那邊已經變了(有人同時在動):這次動的退回背包,換成房主那邊的樣子
        "no" => {
            let (Some(s), Some(from), Some(to)) = (slots_of(&m["s"]), slots_of(&m["from"]), slots_of(&m["to"])) else { return };
            let base = gc.base.unwrap_or(local);
            gc.base = Some(s);
            undo(g, inv, feet, &to, &from);
            undo(g, inv, feet, &local, &base);
            inv.show_hint("箱子剛被別人動過了", 1.5);
            s
        }
        "gone" => {
            g.world.take_chest(p[0], p[1], p[2]);
            net.gchest = None;
            inv.chest = None;
            inv.dirty = true;
            return;
        }
        _ => return,
    };
    if let Some(c) = g.world.chest_mut(p[0], p[1], p[2]) {
        *c = s;
    }
    inv.dirty = true;
}

/// 客人:房主傳來的怪物、動物、箭、地上的東西、其他玩家。有的照 id 更新,沒傳來的拿掉,新的生出來
fn ent(net: &mut Net, g: &mut Game, m: &Value) {
    use crate::mobs::Held;
    let mut herd = g.herd();
    let mut seen: HashSet<u32> = HashSet::new();
    net.mob_to.clear();
    for r in row(&m["m"]) {
        let r = row(r);
        if r.len() < 8 {
            continue;
        }
        let id = int(&r[0]) as u32;
        let k = (int(&r[6]) as usize).min(crate::mobs::KINDS.len() - 1);
        let p = [num(&r[1]), num(&r[2]), num(&r[3])];
        seen.insert(id);
        let i = match herd.list.iter().position(|o| o.id == id && o.k == k) {
            Some(i) => i,
            None => {
                if let Some(j) = herd.list.iter().position(|o| o.id == id) {
                    herd.kill(j);
                }
                herd.list.push(Held::New(crate::mobs::Mob::new(id, k, p[0], p[1], p[2])));
                herd.list.len() - 1
            }
        };
        let o = &mut herd.list[i];
        o.hp = int(&r[5]) as i32;
        if int(&r[4]) != 0 {
            o.ht = o.ht.max(0.2);
        }
        if int(&r[7]) > 0 {
            o.mx = int(&r[7]) as i32;
        }
        let mut yw = f32::NAN;
        if r.len() >= 15 {
            yw = r[8].as_f64().map_or(f32::NAN, |v| v as f32);
            o.at = num(&r[9]).clamp(0.0, 1.0);
            o.rr = num(&r[10]).clamp(0.0, 5.0);
            o.rg = int(&r[11]) != 0;
            o.sl = int(&r[12]).clamp(0, 2) as u8;
            o.sc = num(&r[13]).clamp(-1.0, 30.0);
            o.gr = int(&r[14]) != 0;
            o.round = r.get(15).map_or(0, |v| int(v).clamp(0, crate::arena::ROUNDS as i64) as u8);
            o.wu = r.get(16).map_or(0.0, |v| num(v).clamp(0.0, 1.0));
            o.cs = r.get(17).map_or(0, |v| int(v).clamp(0, 4) as u8);
            o.ca = r.get(18).map_or(0.0, |v| num(v).clamp(0.0, crate::moves::CAST));
            // 出場:自己這邊也在倒數,差太多才照房主的(才不會一頓一頓)
            let en = r.get(19).map_or(0.0, |v| num(v).clamp(0.0, crate::entrance::FULL));
            if (o.en - en).abs() > 0.3 || en <= 0.0 {
                o.en = en;
            }
        }
        net.mob_to.insert(id, (p, yw));
    }
    for i in (0..herd.list.len()).rev() {
        if !seen.contains(&herd.list[i].id) {
            herd.kill(i);
        }
    }
    // 別人的箭:只給人看(ghost = 房主那邊的編號)
    seen.clear();
    for r in row(&m["ar"]) {
        let r = row(r);
        if r.len() < 8 {
            continue;
        }
        let hid = int(&r[0]) as u32;
        seen.insert(hid);
        let (p, v) = ([num(&r[1]), num(&r[2]), num(&r[3])], [num(&r[4]), num(&r[5]), num(&r[6])]);
        match herd.arrows.iter_mut().find(|a| a.ghost == Some(hid)) {
            Some(a) => {
                (a.x, a.y, a.z, a.vx, a.vy, a.vz) = (p[0], p[1], p[2], v[0], v[1], v[2]);
                a.life = 4.0;
                a.k = int(&r[7]).clamp(0, 7) as u8;
            }
            None => {
                let mut a = crate::mobs::Arrow::new(p, v, 4.0, 0);
                a.k = int(&r[7]).clamp(0, 7) as u8;
                a.ghost = Some(hid);
                herd.arrows.push(Held::New(a));
            }
        }
    }
    for i in (0..herd.arrows.len()).rev() {
        if herd.arrows[i].ghost.is_some_and(|h| !seen.contains(&h)) {
            herd.kill_arrow(i);
        }
    }
    // 房主和其他客人叫出來的動物(自己叫的不動)
    let me_id = net.id;
    let allies: Vec<AllyRow> = row(&m["al"]).iter().take(60).filter_map(|r| ally_row(r)).filter(|a| a.0 != me_id).collect();
    put_allies(&mut herd, &mut net.ally_to, &allies, |o| o != me_id);
    drop(herd);
    // 村子裡的住戶
    let folks: Vec<(usize, [f32; 3], f32, bool)> = row(&m["fo"]).iter().take(60).map(row).filter(|r| r.len() >= 6 && int(&r[0]) >= 0)
        .map(|r| (int(&r[0]) as usize, [num(&r[1]), num(&r[2]), num(&r[3])], num(&r[4]), int(&r[5]) != 0)).collect();
    g.folks.follow(&folks);
    // 動物
    seen.clear();
    net.pet_to.clear();
    let mut pen = g.pets.pen();
    for r in row(&m["p"]) {
        let r = row(r);
        if r.len() < 11 {
            continue;
        }
        let id = int(&r[0]) as u32;
        let s = (int(&r[1]).max(0) as usize).min(crate::pets::PETS.len() - 1);
        let p = [num(&r[2]), num(&r[3]), num(&r[4])];
        let wild = int(&r[8]) != 0;
        seen.insert(id);
        let i = match pen.list.iter().position(|q| q.id == id && q.s == s) {
            Some(i) => i,
            None => {
                if let Some(j) = pen.list.iter().position(|q| q.id == id) {
                    pen.kill(j);
                }
                let mut rng = crate::pets::Rng(id.max(1));
                pen.list.push(Held::New(crate::pets::Pet::new(id, s, p, wild, &mut rng)));
                pen.list.len() - 1
            }
        };
        let q = &mut pen.list[i];
        q.amp = num(&r[6]);
        q.grown = num(&r[7]).clamp(0.3, 1.0);
        q.wild = wild;
        q.hit = num(&r[9]);
        q.rest = num(&r[10]);
        net.pet_to.insert(id, (p, num(&r[5])));
    }
    for i in (0..pen.list.len()).rev() {
        if !seen.contains(&pen.list[i].id) {
            pen.kill(i);
        }
    }
    drop(pen);
    // 地上的東西
    seen.clear();
    net.drop_to.clear();
    let mut pile = crate::drops::pile(&mut g.drops, &mut g.drop_q);
    for r in row(&m["dr"]) {
        let r = row(r);
        if r.len() < 7 {
            continue;
        }
        let (id, it, n) = (int(&r[0]) as u32, int(&r[1]), int(&r[2]));
        if !(1..=u16::MAX as i64).contains(&it) || !items::exists(it as Id) || n < 1 {
            continue;
        }
        let s = Slot { id: it as Id, n: n.min(u16::MAX as i64) as u16, g: int(&r[3]).clamp(0, u32::MAX as i64) as u32 };
        let p = [num(&r[4]), num(&r[5]), num(&r[6])];
        seen.insert(id);
        match pile.list.iter_mut().find(|d| d.id == id) {
            Some(d) => d.s = s,
            None => pile.mirror(id, s, p),
        }
        net.drop_to.insert(id, p);
    }
    for i in (0..pile.list.len()).rev() {
        if !seen.contains(&pile.list[i].id) {
            pile.kill(i);
        }
    }
    drop(pile);
    for r in row(&m["pl"]) {
        let r = row(r);
        if r.len() < 13 {
            continue;
        }
        let Some(q) = net.players.iter_mut().find(|q| q.id == int(&r[0]) as u32) else { continue };
        q.to = [num(&r[1]), num(&r[2]), num(&r[3])];
        q.ta = num(&r[4]);
        q.tb = num(&r[5]);
        q.fly = int(&r[6]) != 0;
        q.dead = int(&r[7]) != 0;
        q.held = int(&r[8]).clamp(0, u16::MAX as i64) as Id;
        if int(&r[9]) != 0 {
            q.ht = 0.25;
        }
        q.cr = int(&r[10]) != 0;
        q.j = int(&r[11]) as i32;
        q.lv = int(&r[12]) as i32;
        q.lk = r.get(13).map_or(0, |v| int(v).clamp(0, u16::MAX as i64) as u16);
        q.left = r.get(14).map_or(0, |v| int(v).clamp(0, u16::MAX as i64) as Id);
        q.act = r.get(15).map_or(0, |v| crate::gesture::known(int(v)));
    }
}

/// 房主歡迎了:換掉畫面上的世界(只在記憶體裡,自己的存檔不動),站到房主旁邊。區塊接著照站的地方送來
/// 地城、Boss 場地(蓋好的和預定的)、村子:房主送給客人的
fn lists(g: &Game) -> Value {
    let plan: Vec<Value> = g.story.plan.iter().map(|p| p.map_or(Value::Null, |[x, z]| json!([x, z]))).collect();
    json!({"dun": crate::dungeon::to_text(&g.story.dungeons), "alt": crate::arena::to_json(&g.story.arenas), "plan": plan,
           "vil": crate::sites::cells_text(&g.story.villages), "hom": crate::build::lots_text(&g.story.homes), "sqr": crate::square::to_text(&g.story.squares), "shr": crate::shrine::to_text(&g.story.shrines),
           "sea": crate::sites::cells_text(&g.story.sealed)})
}
fn set_lists(g: &mut Game, f: &Value) {
    g.story.dungeons = crate::dungeon::from_text(f["dun"].as_str().unwrap_or(""));
    g.story.arenas = crate::arena::from_json(&f["alt"]);
    g.story.villages = crate::sites::cells_from(f["vil"].as_str().unwrap_or(""));
    g.story.sealed = crate::sites::cells_from(f["sea"].as_str().unwrap_or(""));
    g.story.homes = crate::build::lots_from(f["hom"].as_str().unwrap_or(""));
    g.story.squares = crate::square::from_text(f["sqr"].as_str().unwrap_or(""));
    g.story.shrines = crate::shrine::from_text(f["shr"].as_str().unwrap_or(""));
    let p = row(&f["plan"]);
    for (k, v) in g.story.plan.iter_mut().enumerate() {
        let q = p.get(k).map(row).unwrap_or_default();
        *v = (q.len() == 2 && q.iter().all(Value::is_i64)).then(|| [int(&q[0]) as i32, int(&q[1]) as i32]);
    }
}

fn arrive(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, f: &Value, wipe: &mut Vec<bevy::prelude::Entity>) {
    for (_, es) in g.chunks.entities.drain() {
        wipe.extend(es.into_iter().flatten());
    }
    let old: Vec<ChunkPos> = g.world.chunks.keys().copied().collect();
    for cp in old {
        g.world.forget_chunk(cp);
    }
    g.world.chunks.clear();
    g.world.clear_nails();
    g.world.remesh.clear();
    g.chunks.torch.clear();
    g.chunks.loads.clear();
    g.chunks.tasks.clear();
    g.chunks.pending.clear();
    net.shadow.clear();
    net.touched.clear();
    net.part = None;
    net.gchest = None;
    g.farm.discovered = 0;
    for c in f["disc"].as_array().into_iter().flatten() {
        let c = int(c);
        if (0..32).contains(&c) {
            g.farm.discovered |= 1 << c;
        }
    }
    g.clock.day = int(&f["day"]).max(1) as u32;
    g.clock.tod = num(&f["tod"]).rem_euclid(1.0);
    set_weather(&mut g.clock, f);
    // 怪物、動物、地上的東西都是房主的:這裡只照著畫,自己做的事告訴房主
    g.mobs.clear();
    g.mobs.remote = true;
    g.pets.clear();
    g.pets.st.remote = true;
    g.pets.st.me = net.name.clone();
    g.drops.clear();
    g.drops.remote = true;
    g.fx.relay = true;
    // 村民、地城、Boss 的祭壇:房主世界的
    g.folks.list.clear();
    g.story.clear_npcs();
    for s in row(&f["npc"]) {
        let s = row(s);
        if s.len() == 4 {
            g.story.born_npcs.push(crate::village::Spot { x: num(&s[0]), y: num(&s[1]), z: num(&s[2]), a: num(&s[3]) });
        }
    }
    set_lists(g, f);
    // 大地圖換成這個世界的,自己世界的先存好
    g.atlas.save(&g.saves.dir);
    g.atlas.load(&g.saves.dir, Some(g.terrain.0.seed));
    g.mining.at = None;
    inv.chest = None;
    me.body = crate::physics::Player::new(net.spawn);
    me.ready = false;
    me.from_save = true;
    if let Some(h) = net.links.first_mut() {
        h.ready = true;
    }
    let host = net.links.first().map(|h| h.name.clone()).unwrap_or_default();
    net.sys(format!("🏠 來到了 {host} 的世界(Enter 聊天)"));
    bevy::log::info!("連線:來到了 {host} 的世界");
    net.say(format!("已加入 {host} 的房間"), false);
    inv.toast(format!("來到了 {host} 的世界"));
}

/// 別人叫出來的動物:主人已經不在了(離開、關了房間)就拿掉
fn prune_ghosts(net: &mut Net, g: &mut Game) {
    let role = net.role;
    let links = &net.links;
    let gone = |o: u32| match role {
        Role::Alone => true,
        Role::Host => !links.iter().any(|l| l.ready && l.id == o),
        Role::Guest => false,
    };
    if !g.mobs.all_allies(&g.ally_q).any(|a| a.ghost.is_some_and(|k| gone(k.0))) {
        return;
    }
    let mut herd = g.herd();
    let mut keys = Vec::new();
    for i in (0..herd.allies.len()).rev() {
        if let Some(k) = herd.allies[i].ghost
            && gone(k.0)
        {
            herd.kill_ally(i);
            keys.push(k);
        }
    }
    drop(herd);
    for k in keys {
        net.ally_to.remove(&k);
    }
}

/// 其他人、客人那邊的怪物、動物、地上的東西:滑到最後看到的地方(太遠就直接過去)
fn smooth(net: &mut Net, g: &mut Game, dt: f32) {
    let k = (dt * 12.0).min(1.0);
    for q in &mut net.players {
        let (ox, oz) = (q.p[0], q.p[2]);
        if (q.to[0] - q.p[0]).hypot(q.to[2] - q.p[2]) > 8.0 {
            q.p = q.to;
        } else {
            for i in 0..3 {
                q.p[i] += (q.to[i] - q.p[i]) * k;
            }
        }
        q.a = ang(q.a, q.ta, k);
        q.b += (q.tb - q.b) * k;
        let mv = (q.p[0] - ox).hypot(q.p[2] - oz);
        q.amp += ((if mv > dt * 0.6 && !q.fly { 1.0 } else { 0.0 }) - q.amp) * (dt * 8.0).min(1.0);
        q.t = (q.t + mv * 4.5) % 6283.185;
        q.ht = (q.ht - dt).max(0.0);
        q.gest.step(q.act, dt);
    }
    // 別人叫出來的動物(房主、客人都有)
    if !net.ally_to.is_empty() {
        for mut a in g.ally_q.iter_mut() {
            let Some(key) = a.ghost else { continue };
            let Some(&(t, yaw)) = net.ally_to.get(&key) else { continue };
            let (ox, oz) = (a.x, a.z);
            if (t[0] - a.x).hypot(t[2] - a.z) > 8.0 {
                (a.x, a.y, a.z) = (t[0], t[1], t[2]);
            } else {
                a.x += (t[0] - a.x) * k;
                a.y += (t[1] - a.y) * k;
                a.z += (t[2] - a.z) * k;
            }
            a.yaw = ang(a.yaw, yaw, k);
            let mv = (a.x - ox).hypot(a.z - oz);
            a.ws += mv * 5.0;
            a.moving = mv > 1e-4;
        }
    }
    if !net.guest() {
        return;
    }
    for o in g.herd().list.iter_mut() {
        let Some(&(t, yw)) = net.mob_to.get(&o.id) else { continue };
        let (ox, oz) = (o.x, o.z);
        o.x += (t[0] - o.x) * k;
        o.y += (t[1] - o.y) * k;
        o.z += (t[2] - o.z) * k;
        o.ht = (o.ht - dt).max(0.0);
        // 動作:房主 0.1 秒傳一次,中間自己倒數
        o.at = (o.at - dt).max(0.0);
        o.rr = (o.rr - dt).max(0.0);
        o.ca = (o.ca - dt).max(0.0);
        o.sc -= dt;
        o.yw = if yw.is_nan() { f32::NAN } else if o.yw.is_nan() { yw } else { ang(o.yw, yw, k) };
        let mv = (o.x - ox).hypot(o.z - oz);
        o.ws += mv * 5.0;
        o.moving = mv > 1e-4;
    }
    for mut p in g.pets.q.iter_mut() {
        let Some(&(t, a)) = net.pet_to.get(&p.id) else { continue };
        let (ox, oz) = (p.x, p.z);
        if (t[0] - p.x).hypot(t[2] - p.z) > 8.0 {
            (p.x, p.y, p.z) = (t[0], t[1], t[2]);
        } else {
            p.x += (t[0] - p.x) * k;
            p.y += (t[1] - p.y) * k;
            p.z += (t[2] - p.z) * k;
        }
        p.a = ang(p.a, a, k);
        let mv = (p.x - ox).hypot(p.z - oz);
        p.t += dt * 1.2 + mv * 4.5;
        p.hit = (p.hit - dt).max(0.0);
    }
    g.folks.glide(k, dt);
    for mut d in g.drop_q.iter_mut() {
        let Some(t) = net.drop_to.get(&d.id) else { continue };
        for i in 0..3 {
            d.p[i] += (t[i] - d.p[i]) * k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_out() {
        assert_eq!(plain("👋 小明 加入了"), "小明 加入了");
        assert_eq!(plain("☀ 早安"), "早安");
        assert_eq!(plain("⚔ 房主打開了玩家互打"), "房主打開了玩家互打");
    }

    /// 很多人同時改同一格,改來改去又回到原樣:也要送一次最後的樣子,不然先改的那個客人一直看到自己改的
    #[test]
    fn edits_that_cancel_out_are_sent_back() {
        let mut w = World::default();
        w.chunks.insert((0, 0), Chunk::empty());
        w.set(3, 20, 3, block::STONE);
        let mut net = Net::default();
        net.shadow.insert((0, 0), w.chunks[&(0, 0)].blocks.clone());
        let altar = crate::arena::Arena { r: 0, a: [8, 20, 8], w: crate::arena::BIG };
        let guest = |net: &mut Net, w: &mut World, at: [i32; 3], b: u8| {
            let keep = guest_edits(net, std::slice::from_ref(&altar), &[json!(at[0]), json!(at[1]), json!(at[2]), json!(b)]);
            apply_edits(net, w, None, &keep, None, true);
        };
        // 甲放木板,乙馬上換回石頭
        guest(&mut net, &mut w, [3, 20, 3], block::PLANK);
        guest(&mut net, &mut w, [3, 20, 3], block::STONE);
        assert_eq!(scan(&mut net, &w), [((0, 0), vec![3, 20, 3, block::STONE as i32])]);
        assert!(scan(&mut net, &w).is_empty(), "送一次就好");
        // 一般的改:送一次,不會送兩份
        guest(&mut net, &mut w, [4, 20, 4], block::PLANK);
        assert_eq!(scan(&mut net, &w), [((0, 0), vec![4, 20, 4, block::PLANK as i32])]);
        // 挖祭壇:不收,把原本的送回去
        guest(&mut net, &mut w, [8, 20, 8], block::PLANK);
        assert_eq!((w.get(8, 20, 8), scan(&mut net, &w)), (block::AIR, vec![((0, 0), vec![8, 20, 8, block::AIR as i32])]));
        // 沒人看得到的區塊不用記
        guest(&mut net, &mut w, [999, 20, 999], block::PLANK);
        assert!(net.touched.is_empty());
    }

    /// 召喚的東西:等房主回答時換了手上的格子,也照樣用掉一個
    #[test]
    fn summon_is_spent_even_after_switching() {
        let mut inv = Inv::new(items::Bag::default(), 0);
        inv.bag.s[0] = Slot::new(items::BOSS0, 2);
        spend(&mut inv, items::BOSS0);
        assert_eq!(inv.bag.count(items::BOSS0), 1, "拿在手上");
        inv.sel = 5;
        spend(&mut inv, items::BOSS0);
        assert_eq!(inv.bag.count(items::BOSS0), 0, "換到別格了");
        spend(&mut inv, items::BOSS0);
        assert_eq!(inv.bag.count(items::BOSS0), 0, "沒有了也沒事");
    }

    /// 一塊拆成幾段再湊回來:一樣;少了開頭、多了資料都算壞掉
    #[test]
    fn chunk_pieces_roundtrip() {
        for n in [0usize, 10, PIECE - 13, PIECE - 12, PIECE * 3 + 7] {
            let data: Vec<u8> = (0..n).map(|i| (i * 7 % 251) as u8).collect();
            let ps = pieces((-3, 12), &data);
            assert!(ps.iter().all(|p| p.len() <= PIECE));
            let mut part = None;
            let mut got = None;
            for (i, p) in ps.iter().enumerate() {
                let r = feed(&mut part, p).unwrap();
                if i + 1 < ps.len() {
                    assert!(r.is_none());
                } else {
                    got = r;
                }
            }
            assert_eq!(got, Some(((-3, 12), data)));
        }
        let mut part = None;
        assert!(feed(&mut part, b"+abc").is_err());
        let ps = pieces((0, 0), &[1, 2, 3]);
        let mut long = ps[0].clone();
        long.push(9);
        assert!(feed(&mut part, &long).is_err());
    }

    /// 改過的區塊照存檔的格式送(箱子拿掉):收回來方塊、作物都一樣
    #[test]
    fn chunk_send_keeps_blocks() {
        let mut c = Chunk::empty();
        for i in 0..c.blocks.len() {
            c.blocks[i] = if i < 256 * 12 { 3 } else if i % 97 == 0 { 7 } else { block::AIR };
        }
        c.blocks[256 * 12 + 5] = CROP0;
        c.deep = true;
        c.farm.insert(256 * 12 + 5, 0.5);
        c.chests.insert(9, Box::new([Slot::new(1, 3); CHEST_SLOTS]));
        let mut s = c.clone();
        s.chests.clear();
        let data = crate::save::encode(&s);
        let mut part = None;
        let mut out = None;
        for p in pieces((1, 1), &data) {
            out = feed(&mut part, &p).unwrap();
        }
        let back = crate::save::decode(&out.unwrap().1).unwrap();
        assert_eq!(back.blocks, c.blocks);
        assert_eq!(back.farm.get(&(256 * 12 + 5)), Some(&0.5));
        assert!(back.chests.is_empty(), "箱子裡的東西不送");
    }

    /// 箱子的內容送過去再讀回來一樣;不認得的東西當空的、太多的改成一組
    #[test]
    fn chest_slots_json() {
        let mut s = [Slot::EMPTY; CHEST_SLOTS];
        s[0] = Slot::new(items::DARK_CORE, 5);
        s[3] = Slot { id: items::DARK_CORE, n: 1, g: 77 };
        assert_eq!(slots_of(&slots_json(&s)), Some(s));
        let mut v = slots_json(&s);
        v[1] = json!([60000, 3, 0]);
        v[2] = json!([items::DARK_CORE, 50000, 0]);
        let got = slots_of(&v).unwrap();
        assert!(got[1].is_empty());
        assert_eq!(got[2].n, items::max_stack(items::DARK_CORE));
        assert_eq!(slots_of(&json!([])), None);
    }

    /// 箱子動了什麼:照東西和屬性算多了、少了幾個
    #[test]
    fn chest_delta() {
        let a = [Slot::new(5, 10), Slot::new(5, 3), Slot { id: 9, n: 1, g: 4 }, Slot::EMPTY];
        let b = [Slot::new(5, 20), Slot::new(8, 2), Slot::EMPTY, Slot::EMPTY];
        assert_eq!(delta(&a, &b), vec![(5, 0, -7), (8, 0, -2), (9, 4, 1)]);
        assert!(delta(&a, &a).is_empty());
    }

    /// 客人的任務存檔:寫出去再讀回來一樣;名字開頭是 @ 也不會亂
    #[test]
    fn guest_quests_roundtrip() {
        let mut a = crate::village::Quests::default();
        a.ch = 2;
        a.gift = true;
        a.day[1] = Some(7);
        a.accept("m2");
        let mut net = Net::default();
        net.gq = Some([("小明".to_string(), a.to_text()), ("@阿花".to_string(), crate::village::Quests::default().to_text())].into());
        net.gq_dirty = true;
        let t = net.guest_quests_text().unwrap();
        assert!(net.guest_quests_text().is_none());
        let m = gq_from(&t);
        assert_eq!(m.len(), 2);
        assert_eq!(crate::village::Quests::from_text(&m["小明"]), a);
        assert_eq!(crate::village::Quests::from_text(&m["@阿花"]), crate::village::Quests::default());
    }

    /// 對方傳來亂七八糟的東西(版本不同、壞掉、故意的):可以不理,不能當掉,自己的位置和背包也不能壞掉
    #[test]
    fn garbage_messages_do_no_harm() {
        use bevy::ecs::system::RunSystemOnce;
        const T: [&str; 45] = [
            "hi", "qs", "me", "ed", "hit", "pvp", "sleep", "chat", "dead", "boss", "mob", "pact", "chest", "hoard", "unseal", "arrow", "toss", "pick", "pet", "al", "heal", "fx", "lst", "gen", "drop", "env", "farm", "ent", "pets", "join",
            "left", "sys", "hurt", "give", "toast", "hint", "set", "slept", "bye", "xp", "wel", "me", "ed", "chest", "ent",
        ];
        const K: [&str; 63] = [
            "a", "b", "x", "y", "z", "f", "d", "h", "cr", "hu", "j", "l", "lk", "lh", "ac", "tk", "vd", "e", "g", "m", "to", "p", "s", "from", "id", "n", "v", "r", "k", "px", "py", "pz", "pa", "c", "ts", "pk", "day", "tod", "wxr", "par", "disc", "ar", "pl",
            "dr", "al", "fo", "pu", "ri", "why", "ok", "no", "say", "down", "q", "take", "hint", "toast", "pv", "by", "fx", "fz", "seed", "wd",
        ];
        struct R(u64);
        impl R {
            fn n(&mut self, k: usize) -> usize {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                (self.0 % k as u64) as usize
            }
            fn val(&mut self, deep: usize) -> Value {
                match self.n(if deep > 0 { 16 } else { 12 }) {
                    0 => Value::Null,
                    1 => json!(self.n(2) == 0),
                    2 => json!([i64::MAX, i64::MIN, i32::MAX as i64, i32::MIN as i64, u32::MAX as i64, -1, 65536][self.n(7)]),
                    3 => json!([1e300, -1e300, 1e-300, 0.5, 1e10, -3e7][self.n(6)]),
                    4 => json!(["", "open", "close", "set", "data", "gone", "使用", "\n@a\tb\0", "use", "name", "free", "callall", "mode"][self.n(13)]),
                    5..=7 => json!(self.n(20)),
                    8..=9 => json!(self.n(400) as i64 - 60),
                    10 => json!(self.n(3000) as f64 / 100.0 - 10.0),
                    11 => json!(self.n(3)),
                    12 => json!([self.n(20), self.n(20), self.n(20)]),
                    _ => {
                        let n = [2, 3, 4, 5, 8, 10, 19, 30][self.n(8)];
                        Value::Array((0..n).map(|_| self.val(deep - 1)).collect())
                    }
                }
            }
        }
        let dir = crate::dev::tests::temp_saves("garbage");
        for role in [Role::Host, Role::Guest] {
            let mut w = crate::dev::tests::game_world();
            w.resource_mut::<crate::Saves>().dir = dir.join("main");
            w.spawn(Me { ready: true, ..crate::dev::tests::someone(4.5, 11.0, 4.5) });
            let run = move |mut g: Game, mut inv: bevy::prelude::ResMut<Inv>, mut me: bevy::prelude::Single<&mut Me>| {
                let mut r = R(0x9e37_79b9_7f4a_7c15);
                let mut net = Net { role, id: 2, ..Net::default() };
                let mut l = Link::new(Peer::offer("甲"), if role == Role::Host { 2 } else { 1 }, "甲".into());
                (l.open, l.ready) = (true, true);
                net.links.push(l);
                net.pvp = true;
                net.gh = Some(0);
                let mut wipe = Vec::new();
                let mut row = me_row(&g, &inv, &me);
                row[0] = json!(2);
                let slot = json!([[3, 5, 0], [0, 0, 0]]);
                let good = [
                    json!({"t": "me", "x": 5.0, "y": 11.0, "z": 5.0, "a": 1.0, "b": 0.0, "f": 0, "d": 0, "h": 3, "cr": 0, "j": 1, "l": 3, "lk": 0, "lh": 0, "ac": 1, "tk": 0, "vd": 6, "hu": 0}),
                    json!({"t": "ed", "e": [5, 12, 5, 3, 6, 12, 5, 0], "g": [5, 12, 5, 1.0]}),
                    json!({"t": "gen", "c": [1, 1]}),
                    json!({"t": "arrow", "l": [[5.0, 12.0, 5.0, 1.0, 0.0, 1.0, 1]]}),
                    json!({"t": "toss", "l": [[3, 5, 0, 5.0, 12.0, 5.0, 1.0, 2.0, 1.0, 0.5]]}),
                    json!({"t": "drop", "c": [5, 12, 5, 3]}),
                    json!({"t": "chest", "a": "set", "p": [5, 12, 5], "from": slot, "to": slot}),
                    json!({"t": "give", "l": [[3, 5, 0]], "c": 5, "ts": ["金幣 +5"], "pk": 1}),
                    json!({"t": "hurt", "d": 1, "fx": 5.0, "fz": 5.0, "by": "甲", "pv": 1}),
                    json!({"t": "boss", "r": 0, "px": 5.0, "py": 11.0, "pz": 5.0, "pa": 0.0, "pb": 0.0}),
                    json!({"t": "hoard", "p": [5, 12, 5], "b": 60}),
                    json!({"t": "env", "tod": 0.4, "day": 3, "wxr": [0, 1, 0, 0, 0], "par": 0, "wd": 3}),
                    json!({"t": "fx", "pu": [[5.0, 12.0, 5.0, 255, 8, 0.3, 2.0]], "ri": [[5.0, 12.0, 5.0, 2.0, 255, 0.4]]}),
                    json!({"t": "ent", "m": [[7, 5.0, 11.0, 5.0, 0, 10, 0, 10, null, 0.0, 0.0, 0, 0, 0.0, 1, 0, 0.0, 0, 0.0]], "p": [[9, 0, 5.0, 11.0, 5.0, 0.0, 0.0, 1.0, 1, 0.0, 0.0]], "ar": [[1, 5.0, 11.0, 5.0, 1.0, 0.0, 0.0, 0]], "pl": [row], "dr": [[1, 3, 5, 0, 5.0, 11.0, 5.0]], "al": [[3, 1, 0, 5.0, 11.0, 5.0, 0.0, 0.0]], "fo": [[0, 5.0, 11.0, 5.0, 0.0, 0]]}),
                    json!({"t": "join", "id": 3, "n": "乙", "c": 2, "x": 5.0, "y": 11.0, "z": 5.0}),
                    {
                        let mut f = lists(&g);
                        f["t"] = json!("lst");
                        json!({"t": "lst", "f": f})
                    },
                ];
                for i in 0..60_000 {
                    if net.players.is_empty() {
                        net.players.push(Other::new(2, "甲", 1, [5.0, 11.0, 5.0]));
                    }
                    let t = T[r.n(T.len())];
                    if role == Role::Guest && t == "wel" || t == "hi" {
                        continue; // 這兩個會換世界、換連線,別的測試有
                    }
                    // 一半是全部亂寫的,一半是正常的訊息改壞一兩個地方
                    let mut m = json!({"t": t});
                    if r.n(2) == 0 {
                        m = good[r.n(good.len())].clone();
                        for _ in 0..r.n(3) {
                            let v = r.val(2);
                            let mut at = &mut m;
                            for _ in 0..4 {
                                let n = match &*at {
                                    Value::Array(a) => a.len(),
                                    Value::Object(o) => o.len(),
                                    _ => 0,
                                };
                                if n == 0 || r.n(5) == 0 {
                                    break;
                                }
                                let k = r.n(n);
                                at = match at {
                                    Value::Array(a) => &mut a[k],
                                    Value::Object(o) => o.iter_mut().nth(k).unwrap().1,
                                    _ => unreachable!(),
                                };
                            }
                            *at = v;
                        }
                    } else {
                        for _ in 0..1 + r.n(9) {
                            let v = r.val(3);
                            m[K[r.n(K.len())]] = v;
                        }
                    }
                    if role == Role::Host { host_msg(&mut net, &mut g, &mut inv, &mut me, 0, &m) } else { guest_msg(&mut net, &mut g, &mut inv, &mut me, &m, &mut wipe) }
                    if i % 40 == 0 {
                        smooth(&mut net, &mut g, 0.05);
                        prune_ghosts(&mut net, &mut g);
                        if role == Role::Host {
                            stream(&mut net, &mut g);
                            chests(&mut net, &mut g);
                            let row = me_row(&g, &inv, &me);
                            entities(&net, &g, &net.links[0], me.body.pos, &row);
                            net.links[0].seen.retain(|c| c.0.abs() < 9);
                        }
                        // 太多了測試會跑不完
                        g.drops.clear();
                        net.players.truncate(8);
                        net.chat.clear();
                        if g.world.chunks.len() > 400 {
                            g.world.chunks.retain(|c, _| c.0.abs() < 3 && c.1.abs() < 3);
                        }
                    }
                    assert!(me.body.pos.iter().all(|v| v.is_finite()), "{m}");
                    assert!(inv.bag.s.iter().all(|s| s.is_empty() || (items::exists(s.id) && s.n <= items::max_stack(s.id))), "{m}");
                    assert!(net.players.iter().all(|q| q.p.iter().chain(&q.to).all(|v| v.abs() < 1e9)), "{m}");
                }
            };
            w.run_system_once(run).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---- Bevy 的系統 ----

use bevy::prelude::*;

/// 看/改一起玩的人:Query<(Entity, &mut Other)>
pub type PlayerQ<'w, 's> = bevy::prelude::Query<'w, 's, (bevy::prelude::Entity, &'static mut Other)>;

/// 一起玩的人從實體抄進 net.players(照 id 排);關過房間就不抄
pub(crate) fn load_players(net: &mut Net, q: &PlayerQ) {
    net.players.clear();
    if std::mem::take(&mut net.wipe_players) {
        return;
    }
    net.players.extend(q.iter().map(|(_, o)| o.clone()));
    net.players.sort_by_key(|o| o.id);
}

/// net.players 寫回實體:同 id 的照抄、沒了的拿掉、新來的生成
pub fn store_players(net: &mut Net, q: &mut PlayerQ, commands: &mut bevy::prelude::Commands) {
    use bevy::prelude::*;
    let mut left = std::mem::take(&mut net.players);
    net.wipe_players = false;
    for (e, mut o) in q.iter_mut() {
        match left.iter().position(|p| p.id == o.id) {
            Some(k) => *o = left.remove(k),
            None => commands.entity(e).despawn(),
        }
    }
    for p in left {
        commands.spawn((Transform::from_translation(Vec3::from_array(p.p)), Visibility::Hidden, p));
    }
}

/// 收發連線的訊息;客人要離開就重開遊戲
#[allow(clippy::too_many_arguments)]
pub fn system(
    time: Res<Time>,
    mut commands: Commands,
    mut g: Game,
    mut inv: ResMut<Inv>,
    mut me: Single<&mut Me>,
    mut exit: MessageWriter<AppExit>,
) {
    if g.saves.frozen {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let mut net = std::mem::take(&mut *g.net);
    load_players(&mut net, &g.player_q);
    let mut wipe = Vec::new();
    run(&mut net, &mut g, &mut inv, &mut me, dt, &mut wipe);
    store_players(&mut net, &mut g.player_q, &mut commands);
    for e in wipe {
        commands.entity(e).despawn();
    }
    if std::mem::take(&mut net.dirty) {
        inv.dirty = true;
    }
    let leave = net.leave.take();
    *g.net = net;
    if let Some(why) = leave {
        crate::net_leave(&mut g, &inv, &why, &mut exit);
    }
}

/// 房主傳來的天氣:五個地區各自的(wxr)
fn set_weather(c: &mut crate::Clock, m: &Value) {
    let top = crate::weather::KINDS as i64 - 1;
    if let Some(a) = m["wxr"].as_array().filter(|a| a.len() == 5) {
        for (i, v) in a.iter().enumerate() {
            c.wx[i] = int(v).clamp(0, top) as u8;
        }
    }
}
