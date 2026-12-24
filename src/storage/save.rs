//! 存檔寫在硬碟,一個改過的區塊一個檔:`saves/<世界>/c_<x>_<z>.bin`。
//! 內容先是方塊,再是液體離源頭幾格,各自用「值、連續幾格」兩個位元組一組壓(跟網頁版 voxelW4 一樣的壓法)。
//! 沒改過的區塊不存,讀不到檔就重新生成。
//! VXC3(第 2 段):VXC2 後面再接箱子:箱子數 u16,每個是格子編號 u16 + 24 格 × (物品 u16、數量 u16、屬性 u32),小端序。
//! VXC4(第 5 段):VXC3 後面再接種田:筆數 u16,每筆是格子編號 u16 + 值 f32(作物長了多少、耕地還濕幾小時),
//! 最後是這個區塊的田算到農場時鐘第幾小時 f64。
//! VXC5:跟 VXC4 一樣,只是箱子從 24 格變 30 格。
//! VXC6:世界往下加深 64 格以後,0 以下改過的區塊才用:格子編號從最底下(y = −64)算。
//! 0 以下沒改過的照樣存成 VXC5(只有 0 以上),讀進來 0 以下照種子補(`load`)。
//! 第 1 段存的 VXC2、第 2–4 段的 VXC3、箱子 24 格的 VXC4 照樣讀得進來(多的格子是空的)。骨架版的 VXC1 讀不進來,所以存在另一個資料夾。

use std::borrow::Cow;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, Once};
use std::time::{Duration, Instant};

use crate::block::is_farm_cell;
use crate::items::{self, BAG, Bag, CHEST_SLOTS, Slot};
use crate::terrain::Gen;
use crate::world::{CH, CHUNK_LEN, CW, Chunk, ChunkPos};

const MAGIC: &[u8; 4] = b"VXC6";
const MAGIC5: &[u8; 4] = b"VXC5";
const MAGIC4: &[u8; 4] = b"VXC4";
const MAGIC3: &[u8; 4] = b"VXC3";
const MAGIC2: &[u8; 4] = b"VXC2";
/// VXC3、VXC4 的箱子有幾格
const OLD_CHEST: usize = 24;
/// VXC5 以前一塊幾格(只有 0 以上)
const OLD_LEN: usize = (CW * CH * CW) as usize;
/// 以前的格子編號要加多少
const LOW: usize = CHUNK_LEN - OLD_LEN;

pub fn chunk_path(dir: &Path, cp: ChunkPos) -> PathBuf {
    dir.join(format!("c_{}_{}.bin", cp.0, cp.1))
}

fn rle(out: &mut Vec<u8>, v: &[u8]) {
    let mut i = 0;
    while i < v.len() {
        let id = v[i];
        let mut run = 1;
        while run < 255 && i + run < v.len() && v[i + run] == id {
            run += 1;
        }
        out.push(id);
        out.push(run as u8);
        i += run;
    }
}

/// 解一段 RLE,前面先空 low 格,剛好 CHUNK_LEN 格就停;回傳內容和用掉幾個位元組
fn unrle(body: &[u8], low: usize) -> Option<(Vec<u8>, usize)> {
    let mut v = Vec::with_capacity(CHUNK_LEN);
    v.resize(low, 0);
    let mut used = 0;
    while v.len() < CHUNK_LEN {
        let pair = body.get(used..used + 2)?;
        let (id, run) = (pair[0], pair[1] as usize);
        if run == 0 || v.len() + run > CHUNK_LEN {
            return None;
        }
        v.extend(std::iter::repeat_n(id, run));
        used += 2;
    }
    Some((v, used))
}

pub fn encode(c: &Chunk) -> Vec<u8> {
    let mut out = Vec::with_capacity(4096);
    let low = if c.deep { 0 } else { LOW };
    out.extend_from_slice(if c.deep { MAGIC } else { MAGIC5 });
    rle(&mut out, &c.blocks[low..]);
    rle(&mut out, &c.flow[low..]);
    let mut keys: Vec<&u16> = c.chests.keys().collect();
    keys.sort_unstable();
    out.extend_from_slice(&(keys.len() as u16).to_le_bytes());
    for k in keys {
        out.extend_from_slice(&(k - low as u16).to_le_bytes());
        for s in c.chests[k].iter() {
            out.extend_from_slice(&s.id.to_le_bytes());
            out.extend_from_slice(&s.n.to_le_bytes());
            out.extend_from_slice(&s.g.to_le_bytes());
        }
    }
    let mut keys: Vec<(&u16, &f32)> = c.farm.iter().collect();
    keys.sort_unstable_by_key(|k| *k.0);
    out.extend_from_slice(&(keys.len() as u16).to_le_bytes());
    for (k, v) in keys {
        out.extend_from_slice(&(k - low as u16).to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&c.farm_t.to_le_bytes());
    out
}

/// 一格:編號不認得或數量超過一組的就當空的(檔案被改壞時也不會塞進怪東西)
fn slot_ok(id: u16, n: u16, g: u32) -> Slot {
    if id == 0 || n == 0 || !items::exists(id) { Slot::EMPTY } else { Slot { id, n: n.min(items::max_stack(id)), g } }
}

pub fn decode(bytes: &[u8]) -> Option<Chunk> {
    let (body, ver) = if let Some(b) = bytes.strip_prefix(MAGIC) {
        (b, 6)
    } else if let Some(b) = bytes.strip_prefix(MAGIC5) {
        (b, 5)
    } else if let Some(b) = bytes.strip_prefix(MAGIC4) {
        (b, 4)
    } else if let Some(b) = bytes.strip_prefix(MAGIC3) {
        (b, 3)
    } else {
        (bytes.strip_prefix(MAGIC2)?, 2)
    };
    let low = if ver >= 6 { 0 } else { LOW };
    let (blocks, n) = unrle(body, low)?;
    let (flow, m) = unrle(&body[n..], low)?;
    let mut rest = &body[n + m..];
    let mut chests = HashMap::new();
    let u16_ = |r: &mut &[u8]| -> Option<u16> {
        let (a, b) = r.split_first_chunk::<2>()?;
        *r = b;
        Some(u16::from_le_bytes(*a))
    };
    if ver >= 3 {
        let count = u16_(&mut rest)?;
        for _ in 0..count {
            let k = u16_(&mut rest)?.checked_add(low as u16)?;
            let mut s = Box::new([Slot::EMPTY; CHEST_SLOTS]);
            for q in s.iter_mut().take(if ver >= 5 { CHEST_SLOTS } else { OLD_CHEST }) {
                let id = u16_(&mut rest)?;
                let n = u16_(&mut rest)?;
                let (g, r) = rest.split_first_chunk::<4>()?;
                rest = r;
                *q = slot_ok(id, n, u32::from_le_bytes(*g));
            }
            if (k as usize) < CHUNK_LEN {
                chests.insert(k, s);
            }
        }
    }
    let mut farm = HashMap::new();
    let mut farm_t = -1.0;
    if ver >= 4 {
        let count = u16_(&mut rest)?;
        for _ in 0..count {
            let k = u16_(&mut rest)?.checked_add(low as u16)?;
            let (v, r) = rest.split_first_chunk::<4>()?;
            rest = r;
            let v = f32::from_le_bytes(*v);
            if (k as usize) < CHUNK_LEN && v.is_finite() && is_farm_cell(blocks[k as usize]) {
                farm.insert(k, v.clamp(0.0, 24.0));
            }
        }
        let (t, r) = rest.split_first_chunk::<8>()?;
        rest = r;
        farm_t = Some(f64::from_le_bytes(*t)).filter(|t| t.is_finite()).unwrap_or(-1.0);
    }
    // 舊存檔、或檔案裡漏掉的:耕地和作物格都要有一筆
    for (i, &b) in blocks.iter().enumerate() {
        if is_farm_cell(b) {
            farm.entry(i as u16).or_insert(0.0);
        }
    }
    rest.is_empty().then_some(Chunk { blocks, flow, dirty: false, chests, farm, farm_t, deep: low == 0, shallow: low > 0 })
}

// ---- 寫檔 ----
//
// 寫一個小檔大約 1 毫秒(防毒、OneDrive 都會看一眼),自動存檔一次十幾個檔,在主執行緒寫就會頓一下。
// 所以遊戲中都用 `chunk_later`、`text_later`:照順序排進清單,由背景的一條執行緒寫。還沒寫完的,`load_chunk`、
// `load_text` 會先看清單,不會讀到舊的。要確定都寫完了才能做的事(關遊戲、換世界、重開)先呼叫 `flush`。
// 直接寫的 `save_chunk`、`save_text` 留給還沒開始玩的時候(第一次蓋世界、匯入網頁版存檔)和測試。

/// 要寫的東西。區塊整個交過來,壓也在背景壓
enum Data {
    Text(String),
    Chunk(Chunk),
}

impl Data {
    fn bytes(&self) -> Cow<'_, [u8]> {
        match self {
            Data::Text(t) => Cow::Borrowed(t.as_bytes()),
            Data::Chunk(c) => Cow::Owned(encode(c)),
        }
    }
}

type Job = (PathBuf, Arc<Data>);

#[derive(Default)]
struct Queue {
    /// 等著寫的,照排進來的順序。正在寫的那個留在最前面,寫完才拿掉(這樣才讀得到)
    jobs: VecDeque<Job>,
    /// 寫不進去的(硬碟滿了、檔案被別的程式佔住):下次有東西要存、或 5 秒後再試
    failed: Vec<Job>,
    /// 現在寫不進去的原因(給玩家看);全部寫進去了就是 None
    trouble: Option<String>,
}

static QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(Mutex::default);
/// 清單有變(多了要寫的、寫完一個)
static CHANGED: Condvar = Condvar::new();

fn queue() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
}

/// 一直被別的程式佔住、這次讀不到的檔:裡面可能比遊戲現在用的(備份)新
static HELD: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
fn held() -> MutexGuard<'static, HashSet<PathBuf>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// 先寫暫存檔再改名,存到一半當掉也不會留下壞掉的檔。
/// sync:改名前等資料真的進硬碟;不等的話,斷電後可能只剩一個改好名字的空檔
fn write(path: &Path, bytes: &[u8], sync: bool) -> io::Result<()> {
    // 沒讀到的檔,蓋過去之前先留一份 .bad。還被佔著就算寫不進去,等一下會再試
    let mut unread = held();
    if unread.contains(path) {
        if path.exists() {
            fs::copy(path, path.with_extension("bad"))?;
        }
        unread.remove(path);
    }
    drop(unread);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let res = fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        if sync { f.sync_data() } else { Ok(()) }
    });
    let res = res.and_then(|()| fs::rename(&tmp, path));
    if res.is_err() {
        let _ = fs::remove_file(&tmp); // 硬碟滿了別再留半個檔佔位子
    }
    res
}

/// 為什麼寫不進去,說給玩家聽
fn why(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => "硬碟滿了".into(),
        io::ErrorKind::PermissionDenied => "存檔的資料夾不能寫,或檔案被別的程式佔住了".into(),
        _ => e.to_string(),
    }
}
/// 現在存不進去的原因(都存進去了是 None)
pub fn trouble() -> Option<String> {
    queue().trouble.clone()
}

/// 讀不出來的檔(檔名, 用哪一天的備份補回來;沒得補是 None),還沒告訴玩家的
static BAD: Mutex<Vec<(String, Option<String>)>> = Mutex::new(Vec::new());
pub fn take_bad() -> Vec<(String, Option<String>)> {
    std::mem::take(&mut *BAD.lock().unwrap_or_else(|e| e.into_inner()))
}
/// 記下這個檔壞了,等一下告訴玩家
pub fn note_bad(path: &Path, day: Option<String>) {
    bevy::log::error!("存檔壞掉了:{},備份:{day:?}", path.display());
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    BAD.lock().unwrap_or_else(|e| e.into_inner()).push((name, day));
}

// ---- 備份:每天第一次開遊戲,把資料夾裡的檔留一份在 backup/日期/ ----

/// 留最近幾份
const KEEP: usize = 3;
const BACKUP: &str = "backup";

/// 有哪幾天的備份,新的在前面
fn backups(dir: &Path) -> Vec<String> {
    let day = |n: &str| n.len() == 10 && n.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    let mut v: Vec<String> = fs::read_dir(dir.join(BACKUP)).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| day(n)).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v
}

/// 開遊戲、還沒讀寫存檔之前呼叫。day:今天(2026-12-23),已經有今天的就不做。
/// 從前一份備份到現在沒變的檔,跟前一份備份共用(硬連結),不用再複製、不多佔空間;變了的才複製。
/// 不能直接連到存檔本身:那個檔在原地壞掉的話,備份會跟著壞
pub fn backup(dir: &Path, day: &str) -> io::Result<()> {
    let old = backups(dir);
    if !dir.exists() || old.iter().any(|d| d == day) {
        return Ok(());
    }
    // 先放 tmp 再改名,做到一半當掉不會留下缺檔的備份
    let (top, tmp) = (dir.join(BACKUP), dir.join(BACKUP).join("tmp"));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    let mut any = false;
    for e in fs::read_dir(dir)? {
        let (from, name) = (e?.path(), |p: &Path| p.file_name().map(|n| tmp.join(n)));
        let (Some(to), Some(ext)) = (name(&from), from.extension().and_then(|x| x.to_str())) else { continue };
        if !matches!(ext, "bin" | "txt") || !from.is_file() {
            continue;
        }
        if !any {
            fs::create_dir_all(&tmp)?;
            any = true;
        }
        let is = |p: &Path| fs::metadata(p).and_then(|m| Ok((m.len(), m.modified()?)));
        let now = is(&from)?;
        let last = old.first().and_then(|d| Some(top.join(d).join(from.file_name()?)));
        if last.is_some_and(|l| is(&l).is_ok_and(|m| m == now) && fs::hard_link(&l, &to).is_ok()) {
            continue;
        }
        patient(|| fs::copy(&from, &to))?;
        // 時間跟原檔一樣,下次才比得出來有沒有變
        let _ = fs::File::options().write(true).open(&to).and_then(|f| f.set_modified(now.1));
    }
    if any {
        fs::rename(&tmp, top.join(day))?;
        for d in backups(dir).iter().skip(KEEP) {
            fs::remove_dir_all(top.join(d))?;
        }
    }
    Ok(())
}

/// 從最新的備份往回找,第一份讀得懂的:(內容, 哪一天)。put_back:順便寫回原本的地方
pub fn from_backup<T>(path: &Path, put_back: bool, parse: impl Fn(&[u8]) -> Option<T>) -> Option<(T, String)> {
    let (dir, name) = (path.parent()?, path.file_name()?);
    backups(dir).into_iter().find_map(|d| {
        let bytes = fs::read(dir.join(BACKUP).join(&d).join(name)).ok()?;
        let v = parse(&bytes)?;
        // 補回去:這塊之後沒再改就不會再存,下次開還是要有
        if put_back && let Err(e) = write(path, &bytes, true) {
            bevy::log::error!("備份補不回去 {}: {e}", path.display());
        }
        Some((v, d))
    })
}

/// 讀一個檔並看懂它。看不懂就改名成 .bad 留著,用備份補回來
fn load_with<T>(path: &Path, parse: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
    match read(path) {
        Ok(None) => return None,
        Ok(Some(bytes)) => {
            if let Some(v) = parse(&bytes) {
                return Some(v);
            }
            // 讀完到現在已經有新的寫進來:用新的
            if fs::read(path).is_ok_and(|b| b != bytes) {
                return parse(&fs::read(path).ok()?);
            }
        }
        Err(_) => {}
    }
    // 改不了名字 = 還被別的程式佔住,裡面可能是好的、比備份新:先用備份玩,不要寫回去蓋掉它
    let gone = fs::rename(path, path.with_extension("bad")).is_ok() || !path.exists();
    if !gone {
        held().insert(path.to_path_buf());
    }
    let (v, day) = from_backup(path, gone, parse).unzip();
    note_bad(path, day);
    v
}

/// 交給背景寫,馬上回來。順序就是寫的順序
fn later(path: PathBuf, data: Data) {
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::Builder::new().name("save".into()).spawn(writer).expect("開得了存檔的執行緒");
    });
    let q = &mut *queue();
    // 上次寫不進去的再試一次(同一個檔有新的就不用舊的了)
    q.jobs.extend(std::mem::take(&mut q.failed).into_iter().filter(|j| j.0 != path));
    q.jobs.push_back((path, Arc::new(data)));
    CHANGED.notify_all();
}

fn writer() {
    loop {
        let mut q = queue();
        let (path, data) = loop {
            match q.jobs.front() {
                Some(j) => break j.clone(),
                None if q.failed.is_empty() => q = CHANGED.wait(q).unwrap_or_else(|e| e.into_inner()),
                // 有寫不進去的:每 5 秒自己再試一次(停在主畫面時沒有新的東西要存)
                None => {
                    let (mut g, t) = CHANGED.wait_timeout(q, Duration::from_secs(5)).unwrap_or_else(|e| e.into_inner());
                    if t.timed_out() {
                        let again = std::mem::take(&mut g.failed);
                        g.jobs.extend(again);
                    }
                    q = g;
                }
            }
        };
        drop(q);
        let bytes = data.bytes();
        // 每 5 秒存一次,大部分的檔都沒變:跟硬碟上一樣就不用再寫
        let same = fs::read(&path).is_ok_and(|b| b == *bytes);
        // 防毒、OneDrive 偶爾會佔住檔案一下子,多試幾次
        let mut res = if same { Ok(()) } else { write(&path, &bytes, true) };
        for _ in 0..4 {
            if res.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
            res = write(&path, &bytes, true);
        }
        let q = &mut *queue();
        q.jobs.pop_front();
        if let Err(e) = res {
            bevy::log::error!("存檔失敗 {}: {e}", path.display());
            q.trouble = Some(why(&e));
            if !q.jobs.iter().any(|j| j.0 == path) {
                q.failed.push((path, data.clone()));
            }
        }
        if q.jobs.is_empty() && q.failed.is_empty() {
            q.trouble = None;
        }
        CHANGED.notify_all();
    }
}

/// 等排著的都寫完(寫不進去的也試過了)
pub fn flush() {
    let mut q = queue();
    while !q.jobs.is_empty() {
        q = CHANGED.wait(q).unwrap_or_else(|e| e.into_inner());
    }
}

/// 還在清單裡、沒寫完的那份(有好幾份就拿最新的)
fn waiting(path: &Path) -> Option<Arc<Data>> {
    let q = queue();
    q.jobs.iter().rev().chain(&q.failed).find(|j| j.0 == path).map(|j| j.1.clone())
}

/// 檔案在卻打不開(防毒、OneDrive 佔住一下子):最多等 2 秒再試
fn patient<T>(f: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let t0 = Instant::now();
    loop {
        match f() {
            Err(e) if e.kind() != io::ErrorKind::NotFound && t0.elapsed() < Duration::from_secs(2) => std::thread::sleep(Duration::from_millis(40)),
            r => return r,
        }
    }
}

/// 讀檔:先看清單,沒有才讀硬碟。沒存過是 None;一直打不開是 Err,不要當成沒存過
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    if let Some(d) = waiting(path) {
        return Ok(Some(d.bytes().into_owned()));
    }
    match patient(|| fs::read(path)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        r => r.map(Some),
    }
}

pub fn save_chunk(dir: &Path, cp: ChunkPos, c: &Chunk) -> io::Result<()> {
    write(&chunk_path(dir, cp), &encode(c), false)
}

/// 遊戲中存一個區塊:交給背景寫
pub fn chunk_later(dir: &Path, cp: ChunkPos, c: Chunk) {
    later(chunk_path(dir, cp), Data::Chunk(c));
}

/// 這個區塊存過檔嗎(還在等著寫的也算)
pub fn has_chunk(dir: &Path, cp: ChunkPos) -> bool {
    let path = chunk_path(dir, cp);
    waiting(&path).is_some() || path.exists()
}

pub fn load_chunk(dir: &Path, cp: ChunkPos) -> Option<Chunk> {
    load_with(&chunk_path(dir, cp), decode)
}

/// 遊戲裡都用這個:讀存檔(加深以前存的,0 以下照種子補上),沒存過就生成
pub fn load(dir: &Path, tg: &Gen, cp: ChunkPos) -> Chunk {
    let Some(mut c) = load_chunk(dir, cp) else { return tg.generate(cp) };
    if c.shallow {
        tg.deepen(cp, &mut c);
    }
    c
}

/// 玩家和世界狀態,一行文字:x y z 水平角 仰角 快捷欄 第幾天 時間(0..1) 天氣
/// 位置 xyz、面向 yaw pitch、選的格子、第幾天、時間、天氣、血量(第 2 段以前的存檔沒有血量,當成滿的)
pub const STATE_LEN: usize = 10;

pub fn player_text(v: [f32; STATE_LEN]) -> String {
    v.map(|f| f.to_string()).join(" ")
}

pub fn load_player(dir: &Path) -> Option<[f32; STATE_LEN]> {
    let s = load_text(dir, "player.txt")?;
    let mut v: Vec<f32> = s.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    if v.len() == 9 {
        v.push(crate::mobs::HP_MAX as f32);
    }
    // 數字壞掉的當成沒存過:從出生點開始,不要卡在算不出來的地方
    v.try_into().ok().filter(|v: &[f32; STATE_LEN]| v.iter().all(|f| f.abs() < 3e7))
}

/// 背包:一行一格「物品 數量 屬性」,30 行(以前的存檔 24 行,後面的格子是空的)
pub fn bag_text(b: &Bag) -> String {
    b.s.iter().map(|s| format!("{} {} {}\n", s.id, s.n, s.g)).collect()
}

pub fn load_bag(dir: &Path) -> Option<Bag> {
    let s = load_text(dir, "bag.txt")?;
    let mut b = Bag::default();
    for (i, line) in s.lines().take(BAG).enumerate() {
        let v: Vec<u32> = line.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        if let [id, n, g] = v[..] {
            b.s[i] = slot_ok(id as u16, n.min(u16::MAX as u32) as u16, g);
        }
    }
    Some(b)
}

/// 地上的東西:一行一個「物品 數量 屬性 x y z」
pub fn drops_text(d: &[(Slot, [f32; 3])]) -> String {
    d.iter().map(|(s, p)| format!("{} {} {} {} {} {}\n", s.id, s.n, s.g, p[0], p[1], p[2])).collect()
}

pub fn load_drops(dir: &Path) -> Vec<(Slot, [f32; 3])> {
    let Some(s) = load_text(dir, "drops.txt") else { return Vec::new() };
    s.lines()
        .filter_map(|line| {
            let t: Vec<&str> = line.split_whitespace().collect();
            let [id, n, g, x, y, z] = t[..] else { return None };
            let q = slot_ok(id.parse().ok()?, n.parse().ok()?, g.parse().ok()?);
            let p = [x.parse().ok()?, y.parse().ok()?, z.parse().ok()?];
            (!q.is_empty() && p.iter().all(|v: &f32| v.is_finite())).then_some((q, p))
        })
        .collect()
}

/// 職業:rpg.rs 的文字格式(一行一項)。沒有這個檔 = 還沒選職業
pub fn load_rpg(dir: &Path) -> Option<String> {
    load_text(dir, "rpg.txt")
}

/// 種田:farm.rs 的文字格式(農場時鐘、發現的作物、收成數、料理效果)
pub fn load_farm(dir: &Path) -> Option<String> {
    load_text(dir, "farm.txt")
}

/// 寵物:pets.rs 的文字格式(圖鑑、金幣、每隻你的寵物)
pub fn load_pets(dir: &Path) -> Option<String> {
    load_text(dir, "pets.txt")
}

/// 一個系統一個文字檔(職業、種田、寵物、裝備、金幣、成就……)
pub fn save_text(dir: &Path, name: &str, text: &str) -> io::Result<()> {
    write(&dir.join(name), text.as_bytes(), true)
}

/// 遊戲中存一個文字檔:交給背景寫
pub fn text_later(dir: &Path, name: &str, text: String) {
    later(dir.join(name), Data::Text(text));
}

pub fn load_text(dir: &Path, name: &str) -> Option<String> {
    // 斷電常把整個檔變成 0;我們寫的文字檔裡不會有 0
    load_with(&dir.join(name), |b| std::str::from_utf8(b).ok().filter(|t| !t.contains('\0')).map(str::to_string))
}
