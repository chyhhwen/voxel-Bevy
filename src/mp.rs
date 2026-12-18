//! 連線(第 8 段):跟網頁版一樣的互傳碼、一樣的訊息,所以電腦版、網頁版的人能在同一個世界玩。
//!
//! 一起玩的世界是網頁版的大小:256 × 256(電腦版座標 −128..128,區塊 −8..7)。
//! 房主的電腦跑整個世界(怪物、作物、時間),每 0.1 秒把改過的方塊和附近會動的東西傳給大家;
//! 客人只送自己做的事(位置、改的方塊、打到哪隻怪),其他的都照房主傳來的畫。
//! 訊息的樣子照網頁版 index.html 的 HOST / GUEST(NET_VER 7),座標換成網頁版的(x、z 加 128)。

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::block::{self, AIR, CROP0};
use crate::items::{self, Id};
use crate::rtc::{self, Ev, Peer};
use crate::ui::Inv;
use crate::world::{CH, CW, Chunk, ChunkPos, World};
use crate::{Game, Me};

/// 網頁版的 NET_VER:不一樣就不讓連(訊息的意思可能變了)
pub const VER: i64 = 7;
/// 一個房間最多幾個人(連房主)
pub const MAX: usize = 8;
/// 一起玩的世界:區塊 −R..R
const R: i32 = 8;
/// 電腦版座標 + OFF = 網頁版座標
const OFF: f32 = 128.0;
const LEN: usize = (CW * CW * CH) as usize;
/// 一則方塊變更最多幾格(訊息要小於 64 KB)
const ED_MAX: usize = 3000;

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
    /// 房主:打過招呼、世界開始送了 · 客人:房主的世界收到了
    ready: bool,
    /// 房主:回覆碼貼上之後過了幾秒(25 秒還沒通就放棄)
    t: f32,
    /// 正在送的世界和送到哪裡
    world: Option<(Vec<u8>, usize)>,
}

/// 一起玩的另一個人(位置是電腦版座標,面向用網頁版的角度:0 朝 +z)。是實體上的 Component(netui::draw_players 在上面做身體)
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
    pub ht: f32,
    pub cr: bool,
    pub j: i32,
    pub lv: i32,
    /// 樣子:翅膀和盔甲(wings::look)
    pub lk: u16,
}

impl Other {
    /// 示範用:要它走去哪、朝哪、抬頭多少(跟收到連線的位置一樣慢慢過去)
    pub(crate) fn steer(&mut self, to: [f32; 3], a: f32, b: f32) {
        self.to = to;
        self.ta = a;
        self.tb = b;
    }

    pub(crate) fn new(id: u32, name: &str, col: usize, p: [f32; 3]) -> Other {
        Other { id, name: name.into(), col, p, a: 0.0, b: 0.0, to: p, ta: 0.0, tb: 0.0, amp: 0.0, t: 0.0, fly: false, dead: false, held: 0, ht: 0.0, cr: false, j: -1, lv: 0, lk: 0 }
    }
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

struct Loading {
    n: usize,
    buf: Vec<u8>,
    f: Value,
    queue: Vec<Value>,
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
    /// 一起玩的世界上次傳出去時的樣子(跟現在比就知道哪幾格改了)
    shadow: HashMap<ChunkPos, Vec<u8>>,
    tick: f32,
    env_t: f32,
    farm_t: f32,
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
    loading: Option<Loading>,
    /// 客人:房主的怪物要滑到哪裡
    mob_to: HashMap<u32, [f32; 3]>,
    spawn: [f32; 3],
    was_dead: bool,
    /// 連線頁要重畫
    pub dirty: bool,
    /// 客人要離開(或房主不見了):存好口袋就重開遊戲,回到自己的世界
    pub leave: Option<String>,
    clip: Mutex<Option<arboard::Clipboard>>,
    /// 測試用:VOXEL_NET_TEST=<資料夾>,碼寫到 out.txt、從 in.txt 讀對方的碼
    test: Option<std::path::PathBuf>,
}

// ---- 世界:網頁版的打包方式(每 16×16 一塊,塊裡照 y、z、x 的順序,(方塊, 連續幾格 − 1)) ----

fn region() -> impl Iterator<Item = ChunkPos> {
    (-R..R).flat_map(|tz| (-R..R).map(move |tx| (tx, tz)))
}
pub fn in_region(cp: ChunkPos) -> bool {
    (-R..R).contains(&cp.0) && (-R..R).contains(&cp.1)
}

fn rle(b: &[u8], out: &mut Vec<u8>) {
    let (mut prev, mut n) = (b[0], 1usize);
    for &x in &b[1..] {
        if x == prev && n < 256 {
            n += 1;
        } else {
            out.push(prev);
            out.push((n - 1) as u8);
            prev = x;
            n = 1;
        }
    }
    out.push(prev);
    out.push((n - 1) as u8);
}

/// 一起玩的世界打包成網頁版 packWorldBytes 的樣子(電腦版區塊的格子順序剛好一樣)
pub fn pack_region(w: &World) -> Vec<u8> {
    let air = vec![AIR; LEN];
    let mut out = Vec::new();
    for cp in region() {
        rle(w.chunks.get(&cp).map_or(&air[..], |c| &c.blocks[..]), &mut out);
    }
    out
}

/// 打包的世界拆回 256 個區塊的方塊
pub fn unpack_region(u: &[u8]) -> Result<Vec<(ChunkPos, Vec<u8>)>, String> {
    let mut k = 0;
    let mut out = Vec::with_capacity(256);
    for cp in region() {
        let mut b = vec![AIR; LEN];
        let mut i = 0;
        while i < LEN {
            if k + 1 >= u.len() {
                return Err("世界資料比應該的短".into());
            }
            let (id, n) = (u[k], u[k + 1] as usize + 1);
            k += 2;
            if i + n > LEN {
                return Err("世界資料對不起來".into());
            }
            // 電腦版沒有的編號當空氣
            b[i..i + n].fill(if id > block::LAST && id < CROP0 { AIR } else { id });
            i += n;
        }
        out.push((cp, b));
    }
    if k != u.len() {
        return Err("世界資料比應該的長".into());
    }
    Ok(out)
}

/// 畫面上的字型沒有彩色符號(網頁版的 👋 💀……):拿掉,前後的空白也去掉
pub fn plain(s: &str) -> String {
    s.chars()
        .filter(|&c| !matches!(c as u32, 0x1F000.. | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x200D))
        .collect::<String>()
        .trim()
        .to_string()
}

/// 網頁版的格子編號 ↔ 電腦版座標
fn widx(x: i32, y: i32, z: i32) -> i64 {
    ((y as i64) << 16) | (((z + 128) as i64) << 8) | (x + 128) as i64
}
fn wcell(i: i64) -> Option<(i32, i32, i32)> {
    if !(0..(256 * 256 * CH as i64)).contains(&i) {
        return None;
    }
    Some(((i & 255) as i32 - 128, (i >> 16) as i32, ((i >> 8) & 255) as i32 - 128))
}

fn r2(v: f32) -> f64 {
    (v as f64 * 100.0).round() / 100.0
}
fn num(v: &Value) -> f32 {
    v.as_f64().unwrap_or(0.0) as f32
}
fn int(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).unwrap_or(0)
}
fn txt(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
/// 網頁版的點(腳的位置)→ 電腦版
fn from_web(x: f32, y: f32, z: f32) -> [f32; 3] {
    [x - OFF, y, z - OFF]
}
fn ang(a: f32, b: f32, k: f32) -> f32 {
    use std::f32::consts::PI;
    a + ((b - a) % (2.0 * PI) + 3.0 * PI).rem_euclid(2.0 * PI) * k - PI * k
}

impl Net {
    /// 一個人玩:沒有開房間、沒有連到別人、也沒有在等對方回覆
    pub fn alone(&self) -> bool {
        self.role == Role::Alone && self.links.is_empty() && self.pending.is_none()
    }

    pub fn guest(&self) -> bool {
        self.role == Role::Guest
    }
    pub fn host(&self) -> bool {
        self.role == Role::Host
    }
    pub fn on(&self) -> bool {
        self.role != Role::Alone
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
        self.chat.push(Line { who: Some((plain(who), col)), text: plain(s), age: 0.0 });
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

    // ---- 房主 ----

    /// 開房間:一起玩的 256 × 256 整個載入,記下現在的樣子
    pub fn open_room(&mut self, g: &mut Game) {
        if self.on() {
            return;
        }
        for cp in region() {
            crate::load_chunk_now(g, cp);
        }
        self.shadow = region().map(|cp| (cp, g.world.chunks[&cp].blocks.clone())).collect();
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
        self.pending = Some(Link { peer: Peer::offer(&self.name), id: 0, name: String::new(), col: 0, open: false, ready: false, t: 0.0, world: None });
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
        self.pending = Some(Link { peer: Peer::answer(d, &self.name), id: 1, name: host, col: 0, open: false, ready: false, t: 0.0, world: None });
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
            send(l, &json!({"t": "hurt", "d": d, "fx": r2(fx + OFF), "fz": r2(fz + OFF), "by": by}), false);
        }
        if let Some(q) = self.players.iter_mut().find(|q| q.id == id) {
            q.ht = 0.25;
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
        self.to_host(&json!({"t": "boss", "r": r, "px": r2(p[0] + OFF), "py": r2(p[1]), "pz": r2(p[2] + OFF), "pa": r2(yaw + std::f32::consts::PI), "pb": r2(pitch)}));
    }

    fn all(&self, m: &Value, except: Option<u32>, fast: bool) {
        let s = m.to_string();
        for l in self.links.iter().filter(|l| l.ready && Some(l.id) != except) {
            l.peer.send(&s, fast);
        }
    }
}

fn send(l: &Link, m: &Value, fast: bool) {
    l.peer.send(&m.to_string(), fast);
}

fn clean_name(s: &str) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(10).collect()
}

// ---- 每一格 ----

/// 每一格跑一次:收訊息、送位置和改過的方塊、送世界
#[allow(clippy::too_many_arguments)]
pub fn run(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, dt: f32, wipe: &mut Vec<bevy::prelude::Entity>) {
    for l in &mut net.chat {
        l.age += dt;
    }
    if net.chat.len() > 60 {
        net.chat.drain(..net.chat.len() - 60);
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

    // 客人還沒被歡迎的那條也要收(開了、歡迎、世界)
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
                        // 同一批收到的(世界開始傳了)接著照客人的方式收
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
    smooth(net, g, dt);

    // 倒下了:告訴大家
    let dead = g.health.dead;
    if dead && !net.was_dead && net.on() {
        let s = format!("💀 {} 倒下了", net.name);
        net.sys(s.clone());
        if net.host() {
            net.all(&json!({"t": "sys", "m": s}), None, false);
        } else if let Some(h) = net.links.first() {
            send(h, &json!({"t": "dead", "by": ""}), false);
        }
    }
    net.was_dead = dead;
}

/// 房主那邊自己的樣子('pl' 的一筆)
fn me_row(g: &Game, inv: &Inv, me: &Me) -> Value {
    let p = me.body.pos;
    json!([1, r2(p[0] + OFF), r2(p[1]), r2(p[2] + OFF), r2(me.yaw + std::f32::consts::PI), r2(me.pitch), me.body.flying as u8, g.health.dead as u8,
           inv.held(), (g.health.hurt_t > 0.0) as u8, inv.creative as u8, g.rpg.job.map_or(-1, |j| j as i64), g.rpg.lv, crate::wings::look(&g.worn)])
}

/// 一起玩的世界跟上次傳出去的比:改了的格子([編號, 方塊, …]),順便更新影子
fn scan(net: &mut Net, w: &World) -> Vec<i64> {
    let mut out = Vec::new();
    for (cp, sh) in net.shadow.iter_mut() {
        let Some(c) = w.chunks.get(cp) else { continue };
        if c.blocks[..] == sh[..] {
            continue;
        }
        for (i, (a, b)) in c.blocks.iter().zip(sh.iter_mut()).enumerate() {
            if a != b {
                *b = *a;
                let (x, y, z) = (i as i32 % CW, i as i32 / (CW * CW), (i as i32 / CW) % CW);
                out.push(widx(cp.0 * CW + x, y, cp.1 * CW + z));
                out.push(*a as i64);
            }
        }
    }
    out
}

/// 別人改的格子放進世界(from_guest:房主收到客人的,濕的耕地從這時開始算一天)
fn apply_edits(net: &mut Net, w: &mut World, e: &[Value], gr: Option<&[Value]>, from_guest: bool) {
    let guest = net.guest();
    for p in e.chunks(2) {
        let (Some(i), Some(id)) = (p.first().map(int), p.get(1).map(int)) else { continue };
        let Some((x, y, z)) = wcell(i) else { continue };
        if !(0..256).contains(&id) {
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
        for p in gr.chunks(2) {
            let (Some(i), Some(v)) = (p.first().map(int), p.get(1).map(int)) else { continue };
            if let Some((x, y, z)) = wcell(i) {
                let b = w.get(x, y, z);
                if b >= CROP0 || (22..=24).contains(&b) {
                    w.set_farm_v(x, y, z, v as f32 / 1000.0);
                }
            }
        }
    }
}

/// 作物、蛋長了多少([編號, 千分比, …])
fn farm_g(w: &World) -> Vec<i64> {
    let mut g = Vec::new();
    for cp in region() {
        let Some(c) = w.chunks.get(&cp) else { continue };
        let mut ks: Vec<_> = c.farm.iter().filter(|(k, v)| **v > 0.0 && { let b = c.blocks[**k as usize]; b >= CROP0 || (22..=24).contains(&b) }).collect();
        ks.sort_by_key(|(k, _)| **k);
        for (&k, &v) in ks {
            let k = k as i32;
            g.push(widx(cp.0 * CW + k % CW, k / (CW * CW), cp.1 * CW + (k / CW) % CW));
            g.push((v.min(1.0) * 1000.0).round() as i64);
        }
    }
    g
}

fn disc_list(g: &Game) -> Vec<usize> {
    (0..32).filter(|c| g.farm.discovered >> c & 1 != 0).collect()
}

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
    // 送世界(一次一點,等對方收完再送)
    for l in &mut net.links {
        if let Some((b, o)) = &mut l.world {
            while *o < b.len() && l.peer.buffered() < 1 << 20 {
                let e = (*o + 16384).min(b.len());
                l.peer.send_bin(b[*o..e].to_vec());
                *o = e;
            }
            if *o >= b.len() {
                l.world = None;
                send(l, &json!({"t": "wend"}), false);
            }
        }
    }
    if !net.links.iter().any(|l| l.ready) {
        return;
    }
    net.tick += dt;
    if net.tick >= 0.1 {
        net.tick = 0.0;
        let e = scan(net, &g.world);
        for part in e.chunks(ED_MAX * 2) {
            net.all(&json!({"t": "ed", "e": part}), None, false);
        }
        let me_row = me_row(g, inv, me);
        for l in net.links.iter().filter(|l| l.ready && l.world.is_none()) {
            let at = net.players.iter().find(|q| q.id == l.id).map_or(me.body.pos, |q| q.p);
            send(l, &entities(net, g, l.id, at, &me_row), true);
        }
    }
    net.env_t += dt;
    if net.env_t >= 1.0 {
        net.env_t = 0.0;
        net.all(&json!({"t": "env", "tod": g.clock.tod, "day": g.clock.day, "wx": crate::weather::to_web(g.clock.weather), "wxr": g.clock.wx}), None, false);
    }
    net.farm_t += dt;
    if net.farm_t >= 2.0 {
        net.farm_t = 0.0;
        net.all(&json!({"t": "farm", "g": farm_g(&g.world), "disc": disc_list(g)}), None, false);
    }
}

/// 一個客人看到的(64 格內):怪物、動物、其他玩家
fn entities(net: &Net, g: &Game, who: u32, at: [f32; 3], me_row: &Value) -> Value {
    let near = |x: f32, z: f32| (x - at[0]).powi(2) + (z - at[2]).powi(2) < 4096.0;
    let m: Vec<Value> = g.mobs.all(&g.mob_q).filter(|o| near(o.x, o.z))
        .map(|o| json!([o.id, r2(o.x + OFF), r2(o.y), r2(o.z + OFF), (o.ht > 0.0) as u8, o.hp, o.k, o.mx])).collect();
    let p: Vec<Value> = g.pets.view().0.into_iter().filter(|o| near(o.x, o.z))
        .map(|o| json!([o.id, o.s, r2(o.x + OFF), r2(o.y), r2(o.z + OFF), r2(o.a), r2(o.amp), r2(o.grown), o.wild as u8, 0])).collect();
    let ar: Vec<Value> = g.mobs.all_arrows(&g.arrow_q).filter(|a| near(a.x, a.z))
        .map(|a| json!([r2(a.x + OFF), r2(a.y), r2(a.z + OFF), r2(a.vx), r2(a.vy), r2(a.vz), matches!(a.k, 1 | 2 | 4) as u8])).collect();
    let mut pl = vec![me_row.clone()];
    for q in net.players.iter().filter(|q| q.id != who) {
        pl.push(json!([q.id, r2(q.p[0] + OFF), r2(q.p[1]), r2(q.p[2] + OFF), r2(q.a), r2(q.b), q.fly as u8, q.dead as u8, q.held, (q.ht > 0.0) as u8, q.cr as u8, q.j, q.lv, q.lk]));
    }
    json!({"t": "ent", "m": m, "p": p, "ar": ar, "pl": pl, "dr": []})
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
        while y > 0 && !block::solid(g.world.get(bx, y - 1, bz)) {
            y -= 1;
        }
        if y > 0 && !block::solid(g.world.get(bx, y, bz)) && !block::solid(g.world.get(bx, y + 1, bz)) && (y as f32 - p[1]).abs() < 3.0 {
            return [x, y as f32, z];
        }
    }
    p
}

fn host_msg(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, k: usize, m: &Value) {
    let (id, name, col) = (net.links[k].id, net.links[k].name.clone(), net.links[k].col);
    let q = net.players.iter().position(|q| q.id == id);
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
            let mut roster = vec![json!({"id": 1, "n": net.name, "c": 0, "x": r2(me.body.pos[0] + OFF), "y": r2(me.body.pos[1]), "z": r2(me.body.pos[2] + OFF)})];
            for q in &net.players {
                roster.push(json!({"id": q.id, "n": q.name, "c": q.col, "x": r2(q.p[0] + OFF), "y": r2(q.p[1]), "z": r2(q.p[2] + OFF)}));
            }
            let (wx, wy, wz) = (r2(s[0] + OFF), r2(s[1]), r2(s[2] + OFF));
            send(&net.links[k], &json!({"t": "wel", "id": id, "col": col, "name": name, "host": net.name, "pvp": net.pvp, "players": roster, "x": wx, "y": wy, "z": wz}), false);
            net.players.push(Other::new(id, &name, col, s));
            // 世界:先把影子對齊(之前改的會在世界後面以 ed 送到,一樣的就沒事)
            let bytes = pack_region(&g.world);
            let f = json!({"g": farm_g(&g.world), "disc": disc_list(g), "h": g.farm.harvested.to_vec(), "day": g.clock.day, "tod": g.clock.tod, "wx": crate::weather::to_web(g.clock.weather), "wxr": g.clock.wx, "npc": [], "dun": [], "alt": crate::arena::to_json(&g.story.arenas)});
            send(&net.links[k], &json!({"t": "wbeg", "n": bytes.len(), "f": f}), false);
            net.links[k].world = Some((bytes, 0));
            net.links[k].ready = true;
            net.all(&json!({"t": "join", "id": id, "n": name, "c": col, "x": wx, "y": wy, "z": wz}), Some(id), false);
            net.sys(format!("👋 {name} 加入了"));
            bevy::log::info!("連線:{name} 加入了");
            net.say(format!("{name} 加入了"), false);
        }
        "me" => {
            let Some(q) = q else { return };
            let q = &mut net.players[q];
            let v = [&m["x"], &m["y"], &m["z"], &m["a"], &m["b"]];
            if v.iter().any(|v| !v.is_number()) {
                return;
            }
            q.to = from_web(num(&m["x"]), num(&m["y"]), num(&m["z"]));
            q.ta = num(&m["a"]);
            q.tb = num(&m["b"]);
            q.fly = int(&m["f"]) != 0;
            q.dead = int(&m["d"]) != 0;
            q.held = int(&m["h"]).clamp(0, u16::MAX as i64) as Id;
            q.cr = int(&m["cr"]) != 0;
            q.j = int(&m["j"]) as i32;
            q.lv = int(&m["l"]) as i32;
            q.lk = int(&m["lk"]).clamp(0, u16::MAX as i64) as u16;
            if int(&m["hu"]) != 0 {
                q.ht = 0.25;
            }
        }
        "ed" => {
            if let Some(e) = m["e"].as_array() {
                // 客人挖祭壇:不收(影子記成客人那邊的樣子,下次 scan 就把原本的方塊送回去)
                let ars = g.story.arenas.clone();
                let e: Vec<Value> = e
                    .chunks(2)
                    .filter(|p| {
                        let Some((x, y, z)) = p.first().map(int).and_then(wcell) else { return true };
                        if !crate::arena::locked(&ars, [x, y, z]) {
                            return true;
                        }
                        let (cp, lx, lz) = crate::world::split(x, z);
                        if let (Some(sh), Some(id)) = (net.shadow.get_mut(&cp), p.get(1).map(int)) {
                            sh[Chunk::idx(lx, y, lz)] = id as u8;
                        }
                        false
                    })
                    .flatten()
                    .cloned()
                    .collect();
                apply_edits(net, &mut g.world, &e, m["g"].as_array().map(|v| &v[..]), true);
            }
        }
        "hit" => {
            let Some(qi) = q else { return };
            let (qx, qz) = (net.players[qi].p[0], net.players[qi].p[2]);
            let mid = int(&m["m"]) as u32;
            let d = (int(&m["d"]) as i32).clamp(1, 160);
            let mut out = crate::mobs::Out::default();
            let mut herd = g.herd();
            let Some(i) = herd.list.iter().position(|o| o.id == mid) else { return };
            let kind = herd.list[i].k;
            let killed = herd.hurt(i, d, qx, qz, &mut out);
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
            let Some(qi) = q else { return };
            if !net.pvp {
                return;
            }
            let (qx, qz) = (net.players[qi].p[0], net.players[qi].p[2]);
            let to = int(&m["to"]) as u32;
            let d = (int(&m["d"]) as i32).clamp(1, 20);
            if to == 1 {
                let c = inv.creative;
                g.health.hurt(d, Some((qx, qz)), &mut me.body, c);
            } else {
                net.hurt(to, d, qx, qz, &name);
            }
        }
        "sleep" => {
            if g.clock.tod > 0.25 && g.clock.tod < 0.75 {
                send(&net.links[k], &json!({"t": "hint", "m": "🛏 只有晚上才能睡覺", "d": 1.5}), false);
            } else {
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
            let no = if !(0..items::BOSS_N.len() as i64).contains(&r) || q.dead {
                Some("叫不出 Boss".to_string())
            } else if q.cr {
                Some("創造模式叫不出 Boss".to_string())
            } else {
                // 站的地方:客人說的(比較準),離我們看到的不遠才算
                let said = from_web(num(&m["px"]), num(&m["py"]), num(&m["pz"]));
                let ok = [&m["px"], &m["py"], &m["pz"]].iter().all(|v| v.is_number()) && (0..3).map(|i| (said[i] - q.p[i]).powi(2)).sum::<f32>() < 16.0;
                let p = if ok { said } else { q.p };
                let a = if m["pa"].is_number() { num(&m["pa"]) } else { q.a };
                // 要站在那一區的祭壇旁邊(Boss 在石台上出來)
                match crate::arena::summon_at(&g.story.arenas, r as usize, items::BOSS_N[r as usize], p) {
                    Err(why) => Some(why),
                    Ok(home) => {
                        let p = home.unwrap_or(p);
                        let here = g.terrain.0.region_at_world(p[0].floor() as i32, p[2].floor() as i32) as usize;
                        let peace = g.story.peace;
                        let crate::Game { mobs, world, mob_q, arrow_q, ally_q, .. } = &mut *g;
                        match crate::mobs::herd(mobs, mob_q, arrow_q, ally_q).spawn_boss(world, r as usize, here, peace, p, a, home) {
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
        // 箱子還不同步:打開就說沒有箱子;放進去的東西退回去(跟網頁版找不到箱子時一樣)
        "chest" if m["a"] != "close" => {
            let (it, n) = (int(&m["it"]) as Id, int(&m["n"]));
            if (m["a"] == "put" || m["a"] == "swap") && m["cr"] != true && items::exists(it) && n > 0 {
                let n = n.min(items::max_stack(it) as i64);
                let to = if m["to"].is_i64() { m["to"].clone() } else { json!(-1) };
                send(&net.links[k], &json!({"t": "chest", "a": "got", "it": it, "n": n, "to": to, "g": m["g"]}), false);
            }
            send(&net.links[k], &json!({"t": "chest", "a": "data", "i": m["i"], "s": Value::Null}), false);
        }
        // 網頁版客人射的箭、火球:放進房主的世界(打倒的怪經驗算房主的)
        "arrow" => {
            let v: Vec<f32> = ["x", "y", "z", "vx", "vy", "vz"].iter().map(|f| num(&m[*f])).collect();
            if ["x", "y", "z", "vx", "vy", "vz"].iter().all(|f| m[*f].is_number()) && g.mobs.all_arrows(&g.arrow_q).count() < 60 {
                let p = from_web(v[0], v[1], v[2]);
                let kind = match txt(&m["k"]).as_str() {
                    "f" => 1,
                    "m" => 2,
                    _ => 0,
                };
                let d = if m["d"].is_number() { (int(&m["d"]) as i32).clamp(1, 280) } else { 7 };
                let br = if kind > 0 { (num(&m["br"]).max(1.0)).min(if kind == 2 { 4.6 } else { 3.4 }) } else { 0.0 };
                g.herd().fly(p, [v[3], v[4], v[5]], d, kind, br, m["pc"] == true && kind == 0);
            }
        }
        // 網頁版客人丟出去的東西:掉在房主的世界
        "toss" => {
            let Some(qi) = q else { return };
            let (it, n) = (int(&m["it"]) as Id, int(&m["n"]));
            if !items::exists(it) || n < 1 || n > items::max_stack(it) as i64 {
                return;
            }
            let q = &net.players[qi];
            let s = items::Slot { id: it, n: n as u16, g: int(&m["g"]) as u32 };
            g.drops.toss(&g.world, q.p, q.a, q.b, s);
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
        Ev::Bin(b) => {
            if let Some(l) = &mut net.loading {
                l.buf.extend_from_slice(&b);
                net.dirty = true;
            }
        }
        Ev::Closed(why) => {
            if net.leave.is_none() {
                net.leave = Some(format!("跟房主的連線斷了({why}),回到自己的世界"));
            }
        }
        Ev::Open => {}
    }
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
        send(h, &json!({"t": "me", "x": r2(p[0] + OFF), "y": r2(p[1]), "z": r2(p[2] + OFF), "a": r2(me.yaw + std::f32::consts::PI), "b": r2(me.pitch),
                        "f": me.body.flying as u8, "d": g.health.dead as u8, "h": inv.held(), "cr": inv.creative as u8, "hu": (g.health.hurt_t > 0.0) as u8,
                        "j": g.rpg.job.map_or(-1, |j| j as i64), "l": g.rpg.lv, "lk": crate::wings::look(&g.worn)}), true);
    }
    // 自己打到的怪物(房主算血)
    for (id, d) in std::mem::take(&mut g.mobs.hits) {
        send(h, &json!({"t": "hit", "m": id, "d": d.clamp(1, 160)}), false);
    }
    net.tick += dt;
    if net.tick >= 0.1 {
        net.tick = 0.0;
        let e = scan(net, &g.world);
        if !e.is_empty() {
            let h = net.links.first().unwrap();
            for part in e.chunks(ED_MAX * 2) {
                let mut gr = Vec::new();
                for p in part.chunks(2) {
                    let b = p[1] as u8;
                    if (b >= CROP0 || (22..=24).contains(&b))
                        && let Some((x, y, z)) = wcell(p[0])
                    {
                        gr.push(p[0]);
                        gr.push((g.world.farm_v(x, y, z) * 1000.0).round() as i64);
                    }
                }
                send(h, &json!({"t": "ed", "e": part, "g": gr}), false);
            }
        }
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
                let p = from_web(num(&q["x"]), num(&q["y"]), num(&q["z"]));
                net.players.push(Other::new(int(&q["id"]) as u32, &txt(&q["n"]), int(&q["c"]) as usize % MAX, p));
            }
            net.spawn = from_web(num(&m["x"]), num(&m["y"]), num(&m["z"]));
            net.code = None;
            let host = net.links.first().map(|h| h.name.clone()).unwrap_or_default();
            net.say(format!("正在載入 {host} 的世界…"), false);
        }
        "wbeg" => {
            net.loading = Some(Loading { n: int(&m["n"]) as usize, buf: Vec::new(), f: m["f"].clone(), queue: Vec::new() });
        }
        "wend" => {
            let Some(l) = net.loading.take() else { return };
            if l.buf.len() != l.n {
                net.leave = Some("世界資料傳到一半壞掉了,請重新連一次".into());
                return;
            }
            match unpack_region(&l.buf) {
                Ok(chunks) => {
                    arrive(net, g, inv, me, chunks, &l.f, wipe);
                    for q in &l.queue {
                        guest_msg(net, g, inv, me, q, wipe);
                    }
                }
                Err(e) => net.leave = Some(format!("{e},請重新連一次")),
            }
        }
        "ed" => {
            if let Some(l) = &mut net.loading {
                l.queue.push(m.clone());
                return;
            }
            if let Some(e) = m["e"].as_array() {
                apply_edits(net, &mut g.world, e, None, false);
            }
        }
        _ if !ready => {
            if m["t"] == "bye" {
                net.leave = Some("房主關了房間".into());
            }
        }
        "env" => {
            g.clock.tod = num(&m["tod"]).rem_euclid(1.0);
            g.clock.day = int(&m["day"]).max(1) as u32;
            set_weather(&mut g.clock, m);
        }
        "farm" => {
            let mut map: HashMap<(i32, i32, i32), f32> = HashMap::new();
            for p in m["g"].as_array().map(|v| &v[..]).unwrap_or(&[]).chunks(2) {
                if let (Some(i), Some(v)) = (p.first().map(int), p.get(1).map(int))
                    && let Some(c) = wcell(i)
                {
                    map.insert(c, v as f32 / 1000.0);
                }
            }
            for cp in region() {
                let Some(c) = g.world.chunks.get_mut(&cp) else { continue };
                for (&k, v) in c.farm.iter_mut() {
                    let b = c.blocks[k as usize];
                    if b >= CROP0 || (22..=24).contains(&b) {
                        let k = k as i32;
                        *v = map.get(&(cp.0 * CW + k % CW, k / (CW * CW), cp.1 * CW + (k / CW) % CW)).copied().unwrap_or(0.0);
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
        "ent" => {
            // 房主傳來的怪物:有的照 id 更新,沒傳來的拿掉,新的生出來
            let mut herd = g.herd();
            let mut seen: HashSet<u32> = HashSet::new();
            net.mob_to.clear();
            for r in m["m"].as_array().into_iter().flatten() {
                let r = r.as_array().map(|v| &v[..]).unwrap_or(&[]);
                if r.len() < 8 {
                    continue;
                }
                let id = int(&r[0]) as u32;
                let k = (int(&r[6]) as usize).min(crate::mobs::KINDS.len() - 1);
                let p = from_web(num(&r[1]), num(&r[2]), num(&r[3]));
                seen.insert(id);
                let i = match herd.list.iter().position(|o| o.id == id && o.k == k) {
                    Some(i) => i,
                    None => {
                        if let Some(j) = herd.list.iter().position(|o| o.id == id) {
                            herd.kill(j);
                        }
                        herd.list.push(crate::mobs::Held::New(crate::mobs::Mob::new(id, k, p[0], p[1], p[2])));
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
                net.mob_to.insert(id, p);
            }
            for i in (0..herd.list.len()).rev() {
                if !seen.contains(&herd.list[i].id) {
                    herd.kill(i);
                }
            }
            drop(herd);
            for r in m["pl"].as_array().into_iter().flatten() {
                let r = r.as_array().map(|v| &v[..]).unwrap_or(&[]);
                if r.len() < 13 {
                    continue;
                }
                let Some(q) = net.players.iter_mut().find(|q| q.id == int(&r[0]) as u32) else { continue };
                q.to = from_web(num(&r[1]), num(&r[2]), num(&r[3]));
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
            }
        }
        "join" => {
            let p = from_web(num(&m["x"]), num(&m["y"]), num(&m["z"]));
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
            let from = (m["fx"].is_number() && m["fz"].is_number()).then(|| (num(&m["fx"]) - OFF, num(&m["fz"]) - OFF));
            let c = inv.creative;
            g.health.hurt(d, from, &mut me.body, c);
        }
        "heal" => {
            if !g.health.dead {
                g.health.hp = (g.health.hp + (int(&m["n"]) as i32).clamp(1, 20)).min(g.health.max);
            }
        }
        "give" => {
            let feet = me.body.pos;
            for r in m["l"].as_array().into_iter().flatten() {
                let r = r.as_array().map(|v| &v[..]).unwrap_or(&[]);
                let (Some(id), Some(n)) = (r.first().map(int), r.get(1).map(int)) else { continue };
                let gg = r.get(2).map(int).unwrap_or(0).clamp(0, u32::MAX as i64) as u32;
                if !(1..=u16::MAX as i64).contains(&id) || !items::exists(id as Id) {
                    continue;
                }
                let left = inv.give(id as Id, n.clamp(1, 64) as u16, gg);
                if left > 0 {
                    g.drops.at_feet(feet, items::Slot { id: id as Id, n: left, g: gg });
                }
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
            // 我們的召喚石成功了:拿掉一個
            if let Some(ok) = m["ok"].as_i64()
                && !inv.creative
                && inv.held() as i64 == ok
            {
                inv.take_held();
            }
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

/// 房主的世界到了:換掉畫面上的世界(只在記憶體裡,自己的存檔不動),站到房主旁邊
fn arrive(net: &mut Net, g: &mut Game, inv: &mut Inv, me: &mut Me, chunks: Vec<(ChunkPos, Vec<u8>)>, f: &Value, wipe: &mut Vec<bevy::prelude::Entity>) {
    for (_, es) in g.chunks.entities.drain() {
        wipe.extend(es.into_iter().flatten());
    }
    let old: Vec<ChunkPos> = g.world.chunks.keys().copied().collect();
    for cp in old {
        g.world.forget_chunk(cp);
    }
    g.world.chunks.clear();
    g.world.remesh.clear();
    g.chunks.torch.clear();
    g.chunks.tasks.clear();
    g.chunks.pending.clear();
    for (cp, blocks) in chunks {
        let mut c = Chunk::empty();
        for (i, &b) in blocks.iter().enumerate() {
            if block::is_farm_cell(b) {
                c.farm.insert(i as u16, if b == block::FARM_W || b == block::FARM_FW { 24.0 } else { 0.0 });
            }
        }
        c.blocks = blocks;
        self_shadow(net, cp, &c.blocks);
        g.world.chunks.insert(cp, c);
        g.chunks.pending.insert(cp);
    }
    let gr: Vec<Value> = f["g"].as_array().cloned().unwrap_or_default();
    apply_edits(net, &mut g.world, &[], Some(&gr), false);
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
    g.mobs.clear();
    g.mobs.remote = true;
    g.pets.clear();
    g.drops.clear();
    g.story.clear_npcs();
    g.story.dungeons.clear();
    g.story.arenas = crate::arena::from_json(&f["alt"]);
    g.mining.at = None;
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

fn self_shadow(net: &mut Net, cp: ChunkPos, b: &[u8]) {
    net.shadow.insert(cp, b.to_vec());
}

/// 其他人、客人那邊的怪物:滑到最後看到的地方(太遠就直接過去)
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
    }
    if !net.guest() {
        return;
    }
    for o in g.herd().list.iter_mut() {
        let Some(t) = net.mob_to.get(&o.id) else { continue };
        let (ox, oz) = (o.x, o.z);
        o.x += (t[0] - o.x) * k;
        o.y += (t[1] - o.y) * k;
        o.z += (t[2] - o.z) * k;
        o.ht = (o.ht - dt).max(0.0);
        let mv = (o.x - ox).hypot(o.z - oz);
        o.ws += mv * 5.0;
        o.moving = mv > 1e-4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_pack_roundtrip() {
        let mut w = World::default();
        for cp in region() {
            let mut c = Chunk::empty();
            for i in 0..LEN {
                c.blocks[i] = if i < 256 * 10 { 7 } else if (i + (cp.0 + 8) as usize * 3) % 97 == 0 { 3 } else { AIR };
            }
            w.chunks.insert(cp, c);
        }
        let b = pack_region(&w);
        let back = unpack_region(&b).unwrap();
        assert_eq!(back.len(), 256);
        for (cp, bl) in back {
            assert_eq!(bl, w.chunks[&cp].blocks, "{cp:?}");
        }
        assert!(unpack_region(&b[..b.len() - 2]).is_err());
    }

    #[test]
    fn emoji_out() {
        assert_eq!(plain("👋 小明 加入了"), "小明 加入了");
        assert_eq!(plain("☀ 早安"), "早安");
        assert_eq!(plain("⚔ 房主打開了玩家互打"), "房主打開了玩家互打");
    }

    #[test]
    fn web_cell_index() {
        assert_eq!(widx(-128, 0, -128), 0);
        assert_eq!(widx(127, 63, 127), (63 << 16) | (255 << 8) | 255);
        assert_eq!(wcell(widx(5, 20, -7)), Some((5, 20, -7)));
        assert_eq!(wcell(-1), None);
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

/// 房主傳來的天氣:桌面版房主會給五個地區各自的(wxr);網頁版房主只有一種(wx 0..2),五個地區都用它
fn set_weather(c: &mut crate::Clock, m: &Value) {
    let top = crate::weather::KINDS as i64 - 1;
    match m["wxr"].as_array().filter(|a| a.len() == 5) {
        Some(a) => {
            for (i, v) in a.iter().enumerate() {
                c.wx[i] = int(v).clamp(0, top) as u8;
            }
        }
        None => c.wx = [int(&m["wx"]).clamp(0, 2) as u8; 5],
    }
}
