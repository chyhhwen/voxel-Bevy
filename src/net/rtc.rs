//! 連線的傳輸層:跟網頁版一模一樣的「互傳碼」和兩條資料通道('r' 可靠有序、'u' 不可靠)。
//!
//! 網頁版用瀏覽器的 RTCPeerConnection;這裡用 str0m(純 Rust 的 WebRTC),不走 SDP,
//! 直接把互傳碼裡的 ICE 帳密、DTLS 指紋、候選位址交給它。每條連線一條執行緒、一個 UDP 埠,
//! 遊戲那邊只透過 Peer 的 send / poll 跟它說話。跟 Bevy 無關,可以單獨測。

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::crypto::Fingerprint;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, IceCreds, Input, Output, Rtc, RtcConfig};

// ---------------------------------------------------------------- 互傳碼

const B64U: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
pub const CAND_T: [&str; 4] = ["host", "srflx", "prflx", "relay"];
pub const SETUP: [&str; 3] = ["actpass", "active", "passive"];
/// 網頁版的 STUN 伺服器(拿到自己在外面看到的位址)。
const STUN: [&str; 2] = ["stun.l.google.com:19302", "stun1.l.google.com:19302"];
/// 關掉時最多花多久把排著的話送完、再花多久讓「關了」送出去
const BYE: [Duration; 2] = [Duration::from_millis(600), Duration::from_millis(900)];
/// 對方沒在 SDP 說可以收多大,str0m 就照 64 KB 算:比這大的訊息送不出去。
pub const MAX_MSG: usize = 64 * 1024;

pub fn b64u(u: &[u8]) -> String {
    let mut s = String::new();
    for c in u.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(B64U[(n >> 18 & 63) as usize] as char);
        s.push(B64U[(n >> 12 & 63) as usize] as char);
        if c.len() > 1 { s.push(B64U[(n >> 6 & 63) as usize] as char); }
        if c.len() > 2 { s.push(B64U[(n & 63) as usize] as char); }
    }
    s
}

pub fn unb64u(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for ch in s.bytes() {
        let v = B64U.iter().position(|&b| b == ch)? as u32;
        acc = (acc << 6 | v) & 0xff_ffff;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits & 255) as u8); }
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cand { pub t: u8, pub addr: String, pub port: u16 }

/// 一張互傳碼的內容(邀請碼 = offer,回覆碼 = answer)。
#[derive(Clone, Debug, PartialEq)]
pub struct Desc {
    pub answer: bool,
    pub setup: u8, // 0 actpass · 1 active · 2 passive
    pub ufrag: String,
    pub pwd: String,
    pub fp: [u8; 32],
    pub cands: Vec<Cand>,
    pub name: String,
}

/// 網頁版的 codePack:這邊的描述一定裝得進 V1,所以不做 V0。
pub fn pack(d: &Desc) -> String {
    let mut b = vec![16 | d.answer as u8 | d.setup.min(2) << 1];
    let str = |b: &mut Vec<u8>, s: &str| {
        let u = &s.as_bytes()[..s.len().min(255)];
        b.push(u.len() as u8);
        b.extend_from_slice(u);
    };
    str(&mut b, &d.ufrag);
    str(&mut b, &d.pwd);
    b.extend_from_slice(&d.fp);
    let cs = &d.cands[..d.cands.len().min(12)];
    b.push(cs.len() as u8);
    for c in cs {
        if let Ok(v4) = c.addr.parse::<Ipv4Addr>() {
            b.push(c.t);
            b.extend_from_slice(&v4.octets());
        } else if let Some(u) = mdns_uuid(&c.addr) {
            b.push(c.t | 4);
            b.extend_from_slice(&u);
        } else {
            b.push(c.t | 8);
            str(&mut b, &c.addr);
        }
        b.extend_from_slice(&c.port.to_be_bytes());
    }
    let name: String = d.name.chars().take(10).collect();
    str(&mut b, &name);
    let sum = b.iter().fold(0u8, |s, &x| s.wrapping_add(x));
    b.push(sum);
    format!("V1{}", b64u(&b))
}

fn mdns_uuid(a: &str) -> Option<[u8; 16]> {
    let h = a.strip_suffix(".local")?;
    let parts: Vec<&str> = h.split('-').collect();
    if parts.iter().map(|p| p.len()).collect::<Vec<_>>() != [8, 4, 4, 4, 12] { return None; }
    let hex: String = parts.concat();
    let mut u = [0u8; 16];
    for i in 0..16 { u[i] = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?; }
    Some(u)
}

/// 網頁版的 codeUnpack:中間夾了空白或換行(聊天軟體常這樣)也沒關係。
pub fn unpack(code: &str) -> Result<Desc, String> {
    let bad = || "這不是互傳碼,請整段複製再貼一次".to_string();
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some(rest) = code.strip_prefix("V0") {
        let j: serde_json::Value = serde_json::from_slice(&unb64u(rest).ok_or_else(bad)?).map_err(|_| bad())?;
        let t = j["t"].as_str().ok_or_else(bad)?;
        let s = j["s"].as_str().ok_or_else(bad)?;
        let name: String = j["n"].as_str().unwrap_or("").chars().take(10).collect();
        return from_sdp(s, t == "answer", name).ok_or_else(bad);
    }
    let u = unb64u(code.strip_prefix("V1").ok_or_else(bad)?).ok_or_else(bad)?;
    if u.len() < 40 { return Err(bad()); }
    let sum = u[..u.len() - 1].iter().fold(0u8, |s, &x| s.wrapping_add(x));
    if sum != u[u.len() - 1] { return Err(bad()); }
    let mut rd = Rd { u: &u, k: 0, end: u.len() - 1 };
    let h0 = rd.byte()?;
    if h0 >> 4 != 1 { return Err(bad()); }
    let answer = h0 & 1 == 1;
    let setup = (h0 >> 1 & 3).min(2);
    let ufrag = rd.str()?;
    let pwd = rd.str()?;
    let mut fp = [0u8; 32];
    for f in fp.iter_mut() { *f = rd.byte()?; }
    let n = rd.byte()?;
    let mut cands = Vec::new();
    for _ in 0..n {
        let tb = rd.byte()?;
        let (t, kind) = (tb & 3, tb >> 2 & 3);
        let addr = match kind {
            0 => format!("{}.{}.{}.{}", rd.byte()?, rd.byte()?, rd.byte()?, rd.byte()?),
            1 => {
                let mut h = String::new();
                for _ in 0..16 { h += &format!("{:02x}", rd.byte()?); }
                format!("{}-{}-{}-{}-{}.local", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
            }
            _ => rd.str()?,
        };
        let port = (rd.byte()? as u16) << 8 | rd.byte()? as u16;
        cands.push(Cand { t, addr, port });
    }
    let name = rd.str()?;
    Ok(Desc { answer, setup, ufrag, pwd, fp, cands, name })
}

struct Rd<'a> { u: &'a [u8], k: usize, end: usize }
impl Rd<'_> {
    fn byte(&mut self) -> Result<u8, String> {
        if self.k >= self.end { return Err("這不是互傳碼,請整段複製再貼一次".into()); }
        self.k += 1;
        Ok(self.u[self.k - 1])
    }
    fn str(&mut self) -> Result<String, String> {
        let n = self.byte()? as usize;
        if self.k + n > self.end { return Err("這不是互傳碼,請整段複製再貼一次".into()); }
        let s = String::from_utf8_lossy(&self.u[self.k..self.k + n]).into_owned();
        self.k += n;
        Ok(s)
    }
}

/// V0 碼帶的是整份 SDP:挑出同樣那幾個欄位。
fn from_sdp(sdp: &str, answer: bool, name: String) -> Option<Desc> {
    let get = |k: &str| sdp.lines().find_map(|l| l.trim().strip_prefix(&format!("a={k}:")).map(|v| v.trim().to_string()));
    let ufrag = get("ice-ufrag")?;
    let pwd = get("ice-pwd")?;
    let fpl = get("fingerprint")?;
    let (hf, hex) = fpl.split_once(' ')?;
    if !hf.eq_ignore_ascii_case("sha-256") { return None; }
    let bytes: Vec<u8> = hex.split(':').filter_map(|h| u8::from_str_radix(h, 16).ok()).collect();
    let fp: [u8; 32] = bytes.try_into().ok()?;
    let setup = SETUP.iter().position(|s| Some(s.to_string()) == get("setup")).unwrap_or(0) as u8;
    let mut cands = Vec::new();
    for l in sdp.lines() {
        let Some(c) = l.trim().strip_prefix("a=candidate:") else { continue };
        let f: Vec<&str> = c.split_whitespace().collect();
        if f.len() < 8 || f[1] != "1" || !f[2].eq_ignore_ascii_case("udp") || f[6] != "typ" { continue; }
        let Some(t) = CAND_T.iter().position(|x| *x == f[7]) else { continue };
        let Ok(port) = f[5].parse() else { continue };
        if cands.len() < 12 { cands.push(Cand { t: t as u8, addr: f[4].to_string(), port }); }
    }
    Some(Desc { answer, setup, ufrag, pwd, fp, cands, name })
}

// ---------------------------------------------------------------- 連線

pub enum Ev {
    /// 'r' 通道開了:可以說話了
    Open,
    Text(String),
    Bin(Vec<u8>),
    /// 連線斷了(或一直連不上),原因是給人看的
    Closed(String),
}

enum Cmd { Remote(Desc), Send(bool, bool, Vec<u8>), Close }

/// 一條連線。丟掉它就會關掉。
pub struct Peer {
    cmd: mpsc::Sender<Cmd>,
    ev: Mutex<mpsc::Receiver<Ev>>,
    code: Arc<Mutex<Option<Result<String, String>>>>,
    buffered: Arc<AtomicUsize>,
    thread: std::thread::JoinHandle<()>,
}

/// 關遊戲前把連線都關掉,等「再見」送出去(最多 1 秒):行程一結束,還沒送的就沒了
pub fn hang_up(peers: Vec<Peer>) {
    for p in &peers { let _ = p.cmd.send(Cmd::Close); }
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(1) && peers.iter().any(|p| !p.thread.is_finished()) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

impl Peer {
    /// 房主:開一張邀請碼。碼要等找完位址(最多約 2 秒)才拿得到,用 `code()` 問。
    pub fn offer(name: &str) -> Peer { Peer::start(None, name) }

    /// 客人:拿房主的邀請碼,做一張回覆碼。
    pub fn answer(offer: Desc, name: &str) -> Peer { Peer::start(Some(offer), name) }

    fn start(remote: Option<Desc>, name: &str) -> Peer {
        let (ctx, crx) = mpsc::channel();
        let (etx, erx) = mpsc::channel();
        let code = Arc::new(Mutex::new(None));
        let buffered = Arc::new(AtomicUsize::new(0));
        let (c2, b2, name) = (code.clone(), buffered.clone(), name.to_string());
        let thread = std::thread::Builder::new()
            .name("rtc".into())
            .spawn(move || {
                if let Err(e) = run(remote, name, crx, &etx, &c2, &b2) {
                    let mut c = c2.lock().unwrap();
                    if c.is_none() { *c = Some(Err(e.clone())); }
                    let _ = etx.send(Ev::Closed(e));
                }
            })
            .expect("thread");
        Peer { cmd: ctx, ev: Mutex::new(erx), code, buffered, thread }
    }

    /// 自己這邊的互傳碼:None = 還在找位址。
    pub fn code(&self) -> Option<Result<String, String>> { self.code.lock().unwrap().clone() }

    /// 房主:貼上客人的回覆碼。
    pub fn accept(&self, answer: Desc) { let _ = self.cmd.send(Cmd::Remote(answer)); }

    /// `fast` 走 'u'(位置這種下一筆馬上就來的),其他走 'r'。
    pub fn send(&self, text: &str, fast: bool) {
        self.buffered.fetch_add(text.len(), Ordering::Relaxed);
        let _ = self.cmd.send(Cmd::Send(fast, false, text.as_bytes().to_vec()));
    }

    pub fn send_bin(&self, b: Vec<u8>) {
        self.buffered.fetch_add(b.len(), Ordering::Relaxed);
        let _ = self.cmd.send(Cmd::Send(false, true, b));
    }

    /// 還沒送出去的位元組('r' 那條):送世界時拿來放慢。
    pub fn buffered(&self) -> usize { self.buffered.load(Ordering::Relaxed) }

    pub fn poll(&self) -> Vec<Ev> { self.ev.lock().unwrap().try_iter().collect() }
}

impl Drop for Peer {
    fn drop(&mut self) { let _ = self.cmd.send(Cmd::Close); }
}

/// 這台電腦對外的 IPv4(不真的送封包,只問作業系統會走哪張網卡)。
fn local_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

/// 問 STUN 伺服器「你看到我是哪個位址」:在路由器後面時,朋友要連的是這個。
fn stun(sock: &UdpSocket) -> Option<SocketAddr> {
    let seed = Instant::now().elapsed().as_nanos() as u64 ^ std::process::id() as u64 ^ (sock as *const _ as u64);
    let mut tx = [0u8; 12];
    for (i, t) in tx.iter_mut().enumerate() { *t = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(i as u32 * 5) >> 7) as u8; }
    let mut req = vec![0, 1, 0, 0, 0x21, 0x12, 0xA4, 0x42];
    req.extend_from_slice(&tx);
    let servers: Vec<SocketAddr> = STUN.iter().filter_map(|s| s.to_socket_addrs().ok()?.find(|a| a.is_ipv4())).collect();
    if servers.is_empty() { return None; }
    let t0 = Instant::now();
    let mut buf = [0u8; 600];
    let mut next = t0;
    while t0.elapsed() < Duration::from_millis(1500) {
        if Instant::now() >= next {
            for s in &servers { let _ = sock.send_to(&req, s); }
            next = Instant::now() + Duration::from_millis(400);
        }
        sock.set_read_timeout(Some(Duration::from_millis(50))).ok()?;
        let Ok((n, _)) = sock.recv_from(&mut buf) else { continue };
        let m = &buf[..n];
        if n < 20 || m[0] != 1 || m[1] != 1 || m[8..20] != tx { continue; }
        let mut i = 20;
        while i + 4 <= n {
            let (at, al) = (u16::from_be_bytes([m[i], m[i + 1]]), u16::from_be_bytes([m[i + 2], m[i + 3]]) as usize);
            let v = &m[(i + 4).min(n)..(i + 4 + al).min(n)];
            if v.len() >= 8 && v[1] == 1 && (at == 0x20 || at == 1) {
                let x = at == 0x20;
                let port = u16::from_be_bytes([v[2], v[3]]) ^ if x { 0x2112 } else { 0 };
                let mut ip = [v[4], v[5], v[6], v[7]];
                if x { for (j, b) in ip.iter_mut().enumerate() { *b ^= [0x21, 0x12, 0xA4, 0x42][j]; } }
                return Some(SocketAddr::from((ip, port)));
            }
            i += 4 + (al + 3) / 4 * 4;
        }
    }
    None
}

struct Chan { id: ChannelId, queue: VecDeque<(bool, Vec<u8>)> }

fn run(
    mut remote: Option<Desc>,
    name: String,
    cmd: mpsc::Receiver<Cmd>,
    ev: &mpsc::Sender<Ev>,
    code: &Mutex<Option<Result<String, String>>>,
    buffered: &AtomicUsize,
) -> Result<(), String> {
    let we_offer = remote.is_none();
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("開不了網路埠:{e}"))?;
    let port = sock.local_addr().map_err(|e| e.to_string())?.port();
    let ip = local_ip().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    let host = SocketAddr::new(ip, port);
    let srflx = std::env::var_os("VOXEL_NO_STUN").is_none().then(|| stun(&sock)).flatten();

    let mut rtc: Rtc = RtcConfig::new().set_sctp_max_buffered_amount(1 << 20).build(Instant::now());
    let mut cands = vec![Cand { t: 0, addr: ip.to_string(), port }];
    rtc.add_local_candidate(Candidate::host(host, "udp").map_err(|e| e.to_string())?);
    if let Some(s) = srflx && s != host {
        if let Ok(c) = Candidate::server_reflexive(s, host, "udp") { rtc.add_local_candidate(c); }
        cands.push(Cand { t: 1, addr: s.ip().to_string(), port: s.port() });
    }
    let creds = rtc.direct_api().local_ice_credentials();
    let fpv = rtc.direct_api().local_dtls_fingerprint().clone();
    let fp: [u8; 32] = fpv.bytes.clone().try_into().map_err(|_| "指紋長度不對".to_string())?;
    // 回覆的一方:對方說 active 我就 passive,其他(actpass)我當 active(瀏覽器也這樣選)
    let setup = match &remote { None => 0, Some(o) if o.setup == 1 => 2, Some(_) => 1 };
    let mine = Desc { answer: !we_offer, setup, ufrag: creds.ufrag.clone(), pwd: creds.pass.clone(), fp, cands, name };
    *code.lock().unwrap() = Some(Ok(pack(&mine)));

    let mut r: Option<Chan> = None;
    let mut u: Option<Chan> = None;
    let mut open = false;
    let mut started_at: Option<Instant> = None;
    // 遊戲那邊說要關了(什麼時候說的);排著的話送完才真的關,不然對方要等 20 秒才發現
    let mut bye: Option<Instant> = None;
    let mut closing = false;
    let mut buf = vec![0u8; 2000];
    loop {
        // 遊戲那邊說的話
        loop {
            match cmd.try_recv() {
                Ok(Cmd::Remote(d)) if remote.is_none() || !we_offer => remote = Some(d),
                Ok(Cmd::Remote(_)) => {}
                Ok(Cmd::Send(fast, bin, data)) => {
                    let ch = if fast { u.as_mut() } else { r.as_mut() };
                    match ch {
                        Some(c) if open && data.len() <= MAX_MSG => {
                            if fast && c.queue.len() > 64 { c.queue.pop_front(); }
                            c.queue.push_back((bin, data));
                        }
                        _ => { buffered.fetch_sub(data.len().min(buffered.load(Ordering::Relaxed)), Ordering::Relaxed); }
                    }
                }
                Ok(Cmd::Close) | Err(mpsc::TryRecvError::Disconnected) => {
                    if !open {
                        rtc.disconnect();
                        return Ok(());
                    }
                    bye.get_or_insert_with(Instant::now);
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        // 對方的碼到了:開始連
        if started_at.is_none() && let Some(d) = &remote {
            let mut api = rtc.direct_api();
            api.set_remote_ice_credentials(IceCreds { ufrag: d.ufrag.clone(), pass: d.pwd.clone() });
            api.set_remote_fingerprint(Fingerprint { hash_func: "sha-256".into(), bytes: d.fp.to_vec() });
            api.set_ice_controlling(we_offer);
            let active = if we_offer { d.setup != 1 } else { setup == 1 };
            api.start_dtls(active).map_err(|e| format!("連線失敗:{e}"))?;
            api.start_sctp(active);
            let rid = api.create_data_channel(ChannelConfig { label: "r".into(), negotiated: Some(0), ..Default::default() });
            let uid = api.create_data_channel(ChannelConfig {
                label: "u".into(),
                negotiated: Some(1),
                ordered: false,
                reliability: Reliability::MaxRetransmits { retransmits: 0 },
                ..Default::default()
            });
            r = Some(Chan { id: rid, queue: VecDeque::new() });
            u = Some(Chan { id: uid, queue: VecDeque::new() });
            for (i, c) in d.cands.iter().enumerate() {
                if c.addr.parse::<IpAddr>().is_err() { continue; } // 瀏覽器藏起來的 xxx.local:等它自己打過來
                let pri = [126u64, 100, 110, 0][c.t as usize & 3] * 16_777_216 + (65535 - i as u64) * 256 + 255;
                let raddr = if c.t > 0 { " raddr 0.0.0.0 rport 0" } else { "" };
                let l = format!("candidate:{} 1 udp {pri} {} {} typ {}{raddr}", i + 1, c.addr, c.port, CAND_T[c.t as usize & 3]);
                if let Ok(c) = Candidate::from_sdp_string(&l) { rtc.add_remote_candidate(c); }
            }
            started_at = Some(Instant::now());
        }
        if !open && let Some(t) = started_at && t.elapsed() > Duration::from_secs(25) {
            return Err("連不上對方:兩邊的網路可能互相擋住了".into());
        }
        // 排著的訊息,能送多少送多少
        for c in [r.as_mut(), u.as_mut()].into_iter().flatten() {
            while let Some((bin, data)) = c.queue.front() {
                let Some(mut ch) = rtc.channel(c.id) else { break };
                match ch.write(*bin, data) {
                    Ok(true) => {}
                    _ => break,
                }
                let (_, data) = c.queue.pop_front().unwrap();
                let _ = data;
            }
        }
        // str0m 想送的封包和發生的事
        let timeout = loop {
            match rtc.poll_output() {
                Ok(Output::Transmit(t)) => { let _ = sock.send_to(&t.contents, t.destination); }
                Ok(Output::Timeout(t)) => break t,
                Ok(Output::Event(e)) => match e {
                    Event::ChannelOpen(id, _) if r.as_ref().is_some_and(|c| c.id == id) => {
                        open = true;
                        let _ = ev.send(Ev::Open);
                    }
                    Event::ChannelData(d) => {
                        let m = if d.binary { Ev::Bin(d.data) } else { Ev::Text(String::from_utf8_lossy(&d.data).into_owned()) };
                        let _ = ev.send(m);
                    }
                    Event::ChannelClose(id) if r.as_ref().is_some_and(|c| c.id == id) => {
                        return Err("對方離開了".into());
                    }
                    Event::IceConnectionStateChange(IceConnectionState::Disconnected) if open => {
                        return Err("網路斷了".into());
                    }
                    _ => {}
                },
                Err(e) => return Err(format!("連線出錯:{e}")),
            }
        };
        let queued: usize = r.iter().flat_map(|c| c.queue.iter()).map(|(_, d)| d.len()).sum();
        let inflight = r.as_ref().and_then(|c| rtc.channel(c.id).map(|mut ch| ch.buffered_amount())).unwrap_or(0);
        buffered.store(queued + inflight, Ordering::Relaxed);
        if let Some(t) = bye {
            if !rtc.is_alive() || t.elapsed() > BYE[1] { return Ok(()); }
            if !closing && (queued + inflight == 0 || t.elapsed() > BYE[0]) {
                closing = true;
                let _ = rtc.close();
                continue;
            }
        }
        if !rtc.is_alive() { return Err("對方離開了".into()); }

        let now = Instant::now();
        let wait = timeout.saturating_duration_since(now).clamp(Duration::from_millis(1), Duration::from_millis(10));
        sock.set_read_timeout(Some(wait)).map_err(|e| e.to_string())?;
        buf.resize(2000, 0);
        match sock.recv_from(&mut buf) {
            Ok((n, source)) => {
                if let Ok(contents) = buf[..n].try_into() {
                    let inp = Input::Receive(Instant::now(), Receive { proto: Protocol::Udp, source, destination: host, contents });
                    if rtc.accepts(&inp) && let Err(e) = rtc.handle_input(inp) && open {
                        return Err(format!("連線出錯:{e}"));
                    }
                }
            }
            Err(_) => {
                if let Err(e) = rtc.handle_input(Input::Timeout(Instant::now())) && open {
                    return Err(format!("連線出錯:{e}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Desc {
        Desc {
            answer: true,
            setup: 1,
            ufrag: "abcd".into(),
            pwd: "0123456789abcdefghijkl".into(),
            fp: std::array::from_fn(|i| i as u8 * 7),
            cands: vec![
                Cand { t: 0, addr: "192.168.1.5".into(), port: 50000 },
                Cand { t: 0, addr: "1f2e3d4c-0011-2233-4455-66778899aabb.local".into(), port: 9 },
                Cand { t: 1, addr: "2001:db8::1".into(), port: 443 },
            ],
            name: "阿文".into(),
        }
    }

    #[test]
    fn code_roundtrip() {
        let d = sample();
        let c = pack(&d);
        assert!(c.starts_with("V1"));
        let spaced: String = c.chars().enumerate().flat_map(|(i, ch)| if i % 20 == 19 { vec![ch, '\n'] } else { vec![ch] }).collect();
        assert_eq!(unpack(&spaced).unwrap(), d);
        let mut broken = c.clone();
        broken.replace_range(10..11, if &c[10..11] == "A" { "B" } else { "A" });
        assert!(unpack(&broken).is_err());
        assert!(unpack("hello").is_err());
    }

    fn code_of(p: &Peer) -> Desc {
        loop {
            match p.code() {
                Some(c) => return unpack(&c.unwrap()).unwrap(),
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }
    /// 在這台電腦上真的連起來的兩邊
    fn pair() -> (Peer, Peer) {
        let a = Peer::offer("甲");
        let b = Peer::answer(code_of(&a), "乙");
        a.accept(code_of(&b));
        for p in [&a, &b] {
            let t = Instant::now();
            while !p.poll().iter().any(|e| matches!(e, Ev::Open)) {
                assert!(t.elapsed() < Duration::from_secs(20), "連不起來");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        (a, b)
    }

    /// 一邊離開(正常關、關遊戲):最後說的話都送到,另一邊馬上知道,不用等 20 秒
    #[test]
    fn leaving_is_noticed_at_once() {
        // 最後一次:還有一大堆排著(正在送世界),送不完也要馬上讓對方知道
        for (quit, len) in [(false, 100), (true, 100), (true, 50_000)] {
            let (a, b) = pair();
            for _ in 0..20 { a.send(&"滿".repeat(len), false); }
            a.send("再見", false);
            let t = Instant::now();
            if quit { hang_up(vec![a]) } else { drop(a) }
            assert!(t.elapsed() < Duration::from_millis(1500), "關的這邊自己不能卡住");
            let (mut texts, mut last) = (0, String::new());
            'wait: loop {
                for e in b.poll() {
                    match e {
                        Ev::Text(s) => (texts, last) = (texts + 1, s),
                        Ev::Closed(_) => break 'wait,
                        _ => {}
                    }
                }
                assert!(t.elapsed() < Duration::from_secs(3), "3 秒了還不知道對方離開");
                std::thread::sleep(Duration::from_millis(5));
            }
            if len < 1000 { assert_eq!((texts, last.as_str()), (21, "再見")); }
        }
    }
}
