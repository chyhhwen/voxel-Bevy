//! 當機的時候不要默默消失:原因寫進 saves/crash.txt,再跳一個看得懂的視窗(沒有顯示卡、顯示卡中途停住、其他錯誤)。
//! 正式版沒有主控台,以前遇到錯誤就只是視窗不見。
//!
//! 顯示卡停住時,連收拾東西都會再出錯,整個程式會被系統直接中止,來不及說話。所以第一個錯誤一發生就再開一份自己
//! (幫手,不開遊戲畫面)等在旁邊:遊戲沒說「好好結束了」就不見,幫手才跳視窗。背景的小錯不影響遊戲,只留下紀錄。

use std::io::{Read, Write};
use std::panic::PanicHookInfo;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use bevy::prelude::*;
use bevy::render::error_handler::{ErrorType, RenderErrorHandler, RenderErrorPolicy};

/// 紀錄檔(在放存檔的資料夾裡);上一次的改名成 crash-old.txt
const FILE: &str = "saves/crash.txt";
const OLD: &str = "saves/crash-old.txt";
/// 顯示卡停住、記憶體不夠時記的字,explain 靠它認
const LOST: &str = "顯示卡停止回應";
const MEMORY: &str = "顯示卡記憶體不夠";
const SAVED: &str = "世界每 5 秒自動存一次,最多少掉最後幾秒。再開一次遊戲就能接著玩。";

/// 這次發生的錯誤,照順序(第一個通常才是真正的原因)
static FAULTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// 顯示卡的名字和驅動,開始畫了才知道
static GPU: OnceLock<String> = OnceLock::new();
/// 接到幫手的管子:遊戲不見了管子就斷
static HELPER: Mutex<Option<ChildStdin>> = Mutex::new(None);
/// 有這個環境變數就是幫手,值是紀錄檔的完整路徑
const HELP: &str = "VOXEL_CRASH_TELL";
/// 好好結束的時候跟幫手說的話
const FINE: &str = "fine";

/// 開遊戲第一件事:之後不管哪個執行緒出錯都記下來
pub fn watch() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        before(i);
        note(&describe(i));
    }));
}

/// 出了什麼錯、在哪一行、哪個執行緒
fn describe(i: &PanicHookInfo) -> String {
    let p = i.payload();
    let what = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "(沒有說明)".into());
    let at = i.location().map_or(String::new(), |l| format!("\n位置:{}:{}", short(l.file()), l.line()));
    let who = std::thread::current().name().unwrap_or("沒有名字").to_string();
    let trace = std::backtrace::Backtrace::force_capture().to_string();
    // 正式版沒有函式名字,只有一排 <unknown>,那就不用寫
    let trace = if trace.contains("voxel_desktop::") { format!("\n呼叫過程:\n{trace}") } else { String::new() };
    format!("{what}{at}\n執行緒:{who}{trace}")
}
/// 只留專案或套件裡的路徑(前面是編譯那台電腦的資料夾,沒用又會露出使用者名稱)
fn short(file: &str) -> String {
    let f = file.replace('\\', "/");
    f.rsplit_once("/registry/src/").map(|(_, r)| r.split_once('/').map_or(r, |q| q.1).to_string()).unwrap_or(f)
}

/// 記一個錯誤,馬上寫進檔案;第一個錯誤順便叫幫手
fn note(what: &str) {
    let mut l = FAULTS.lock().unwrap_or_else(|e| e.into_inner());
    if l.len() >= 20 {
        return;
    }
    let first = l.is_empty();
    if first {
        let _ = std::fs::create_dir_all("saves");
        let _ = std::fs::rename(FILE, OLD);
    }
    l.push(what.to_string());
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = std::fs::write(FILE, report(secs, GPU.get().map_or("(還沒開始畫)", |s| s), &l));
    if first && loud() {
        let file = std::path::absolute(FILE).unwrap_or_else(|_| FILE.into());
        let child = std::env::current_exe().and_then(|exe| Command::new(exe).env(HELP, file).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn());
        *HELPER.lock().unwrap_or_else(|e| e.into_inner()) = child.ok().and_then(|mut c| c.stdin.take());
    }
}

/// 要不要跳視窗:開發時和自動測試不跳(會卡住),主控台已經印了原因。VOXEL_CRASH_BOX=1:照樣跳
fn loud() -> bool {
    let auto = ["VOXEL_SHOT", "VOXEL_NET_TEST"].iter().any(|k| std::env::var_os(k).is_some());
    std::env::var_os("VOXEL_CRASH_BOX").is_some() || !cfg!(debug_assertions) && !auto
}

/// 遊戲好好結束了:叫幫手走
pub fn fine() {
    if let Some(mut p) = HELPER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = p.write_all(FINE.as_bytes());
    }
}

/// 我是不是幫手(開遊戲第一件事就問):是的話等遊戲結束,倒了就告訴玩家發生什麼事
pub fn helper() -> bool {
    let Some(file) = std::env::var_os(HELP) else { return false };
    let mut said = String::new();
    let _ = std::io::stdin().read_to_string(&mut said);
    if said != FINE {
        let (text, ask) = explain(&std::fs::read_to_string(&file).unwrap_or_default(), &file.to_string_lossy());
        if message(&text, ask) {
            crate::mp::open_url(crate::mp::REPORT_URL);
        }
    }
    true
}

/// 紀錄檔的內容。開頭留一個看不見的記號,記事本才會當成 UTF-8
fn report(secs: u64, gpu: &str, faults: &[String]) -> String {
    let mut s = format!("\u{feff}VOXEL 櫻與妖怪 {}\n時間:{}(世界標準時間)\n系統:{} {}\n顯示卡:{gpu}\n", env!("CARGO_PKG_VERSION"), date(secs), std::env::consts::OS, std::env::consts::ARCH);
    for (i, f) in faults.iter().enumerate() {
        s += &format!("\n---- 錯誤 {} ----\n{f}\n", i + 1);
    }
    s
}

/// 1970 年起的秒數 → 年-月-日 時:分:秒
pub fn date(secs: u64) -> String {
    let (mut d, t) = ((secs / 86400) as i64, secs % 86400);
    // 從 0000-03-01 算起,閏日就在一年的最後一天
    d += 719_468;
    let era = d.div_euclid(146_097);
    let doe = d.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// 跳出來的話:(內容, 要不要問打開回報網頁)。log 是紀錄檔的內容,file 是它的完整路徑
fn explain(log: &str, file: &str) -> (String, bool) {
    let faults: Vec<&str> = log.split("\n---- 錯誤 ").skip(1).filter_map(|s| s.split_once(" ----\n")).map(|s| s.1).collect();
    let has = |k: &str| faults.iter().any(|f| f.contains(k));
    if has("Unable to find a GPU") || has("wgpu surface") || has("RequestDeviceError") {
        return (
            format!(
                "這台電腦沒有遊戲能用的顯示卡,畫面畫不出來。\n\n可以試試:\n\
・更新顯示卡的驅動程式(Windows Update,或 NVIDIA、AMD、Intel 的網站)\n\
・遊戲要支援 DirectX 12 或 Vulkan 的顯示卡\n\
・用遠端桌面或虛擬機器的話,換成直接在電腦上開\n\n你的世界都還在。詳細的原因寫在:\n{file}"
            ),
            false,
        );
    }
    // 顯示卡一停住,wgpu 裡面後續的每個動作都會失敗:多半是那些先出錯
    let wgpu = faults.iter().any(|f| f.contains("位置:wgpu") && (f.contains("is invalid") || f.contains("lost")));
    if has(LOST) || has("DeviceLost") || has("device is lost") || wgpu {
        return (
            format!(
                "顯示卡中途停止回應,遊戲只好關掉。\n\n{SAVED}\n\n常見的原因:\n\
・顯示卡的驅動程式剛好在更新\n・顯示卡太熱\n・筆電切換了顯示卡\n\n詳細的原因寫在:\n{file}"
            ),
            false,
        );
    }
    if has(MEMORY) {
        return (
            format!("顯示卡的記憶體不夠了,遊戲只好關掉。\n\n{SAVED}\n\n先關掉其他很吃顯示卡的程式(別的遊戲、影片、很多瀏覽器分頁),再開一次遊戲。\n\n詳細的原因寫在:\n{file}"),
            false,
        );
    }
    let why = faults.first().and_then(|f| f.lines().next()).unwrap_or("不知道");
    let why: String = why.chars().take(160).collect();
    (
        format!(
            "遊戲遇到問題,只好關掉了,對不起。\n\n{SAVED}\n\n\
要打開回報問題的網頁嗎?把下面這個檔案的內容貼上去,會很有幫助:\n{file}\n\n原因:{why}"
        ),
        true,
    )
}

/// 遊戲開不了時跳出來說一句(已經有一個在跑)
pub fn tell(text: &str) {
    message(text, false);
}

/// 系統的訊息視窗;ask:有「是 / 否」兩個按鈕,按「是」回傳 true
#[cfg(windows)]
fn message(text: &str, ask: bool) -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(owner: *mut core::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    const YESNO: u32 = 0x4;
    const ERROR: u32 = 0x10;
    const FRONT: u32 = 0x1_0000 | 0x4_0000;
    const YES: i32 = 6;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (t, title) = (wide(text), wide("VOXEL 櫻與妖怪"));
    // SAFETY: 兩個字串都以 0 結尾,活到呼叫結束;沒有上層視窗可以傳空指標
    let r = unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), title.as_ptr(), if ask { YESNO } else { 0 } | ERROR | FRONT) };
    ask && r == YES
}
#[cfg(not(windows))]
fn message(text: &str, _ask: bool) -> bool {
    eprintln!("{text}");
    false
}

/// 顯示卡中途出錯:記下來,存檔、結束(Bevy 預設只會默默結束)
pub fn gpu_errors() -> RenderErrorHandler {
    RenderErrorHandler(|e, main, _| {
        let kind = match e.ty {
            ErrorType::DeviceLost => LOST,
            ErrorType::OutOfMemory => MEMORY,
            _ => "畫面出錯",
        };
        note(&format!("{kind}({:?})\n{}", e.ty, e.description));
        main.write_message(AppExit::error());
        RenderErrorPolicy::StopRendering
    })
}

/// 記住是哪張顯示卡,紀錄檔才有用
pub fn note_gpu(info: Option<Res<bevy::render::renderer::RenderAdapterInfo>>) {
    if let Some(i) = info {
        let _ = GPU.set(format!("{}({:?},驅動 {} {})", i.name, i.backend, i.driver, i.driver_info));
    }
}

/// 測試用:VOXEL_CRASH=panic(遊戲程式出錯)、task(背景工作出錯)、gpu(顯示卡停住),開始 6 秒後發生
pub fn rehearse(time: Res<Time<Real>>, dev: Option<Res<bevy::render::renderer::RenderDevice>>, mut done: Local<bool>) {
    if *done || time.elapsed_secs() < 6.0 {
        return;
    }
    *done = true;
    match std::env::var("VOXEL_CRASH").as_deref() {
        Ok("gpu") => {
            if let Some(d) = dev {
                d.wgpu_device().destroy();
            }
        }
        Ok("task") => bevy::tasks::AsyncComputeTaskPool::get().spawn(async { panic!("測試:背景工作出錯") }).detach(),
        _ => panic!("測試:遊戲程式出錯"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_report_reads_well() {
        assert_eq!(date(0), "1970-01-01 00:00:00");
        assert_eq!(date(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(date(1_798_761_599), "2026-12-31 23:59:59");
        let r = report(1_798_761_599, "測試卡", &["甲".into(), "乙".into()]);
        assert!(r.starts_with('\u{feff}') && r.contains(env!("CARGO_PKG_VERSION")) && r.contains("顯示卡:測試卡"));
        assert!(r.find("錯誤 1").unwrap() < r.find('甲').unwrap() && r.find('甲').unwrap() < r.find("錯誤 2").unwrap());
        // 路徑不帶使用者資料夾
        assert_eq!(short(r"C:\Users\someone\.cargo\registry\src\index.crates.io-1949\bevy_ecs-0.20.1\src\x.rs"), "bevy_ecs-0.20.1/src/x.rs");
        assert_eq!(short(r"src\mob\folk.rs"), "src/mob/folk.rs");
    }

    #[test]
    fn crash_window_explains_what_to_do() {
        let say = |f: &[&str]| explain(&report(0, "卡", &f.iter().map(|s| s.to_string()).collect::<Vec<_>>()), "D:/saves/crash.txt");
        let (t, ask) = say(&["Unable to find a GPU! Make sure you have installed required drivers!\n位置:x"]);
        assert!(t.contains("DirectX 12") && t.contains("D:/saves/crash.txt") && !ask);
        assert!(say(&["顯示卡停止回應(DeviceLost)\nreset"]).0.contains("太熱"));
        // 實際停住時先看到的是這種(destroy 顯示卡試出來的)
        assert!(say(&["Failed to get mapped range for buffer: MapRangeError(\"Buffer with '' label is invalid\")\n位置:wgpu-30.0.2/src/util/device.rs:72"]).0.contains("太熱"));
        assert!(say(&["顯示卡記憶體不夠(OutOfMemory)"]).0.contains("關掉其他"));
        let (t, ask) = say(&["index out of bounds\n位置:src/a.rs:3", "後來的錯"]);
        assert!(ask && t.ends_with("原因:index out of bounds"), "{t}");
        // 很長的原因會截短;什麼都沒記到也說得出話
        assert!(say(&[&"長".repeat(5000)]).0.chars().count() < 500);
        assert!(say(&[]).0.contains("不知道"));
    }
}
