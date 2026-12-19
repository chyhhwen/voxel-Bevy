# 預告片配樂:遊戲自己的史坦威取樣 + 合成的箏、太鼓、拍子木、鐘、弦樂。120 BPM,30 小節 = 60 秒
# 寫到 target/trailer/stems.npz,每種樂器一軌;音量在 mix.py 調
import subprocess
import numpy as np
from scipy.signal import butter, sosfilt, fftconvolve
from lib import ROOT, WORK
SR = 48000
BPM = 120.0
BEAT = 60.0 / BPM
DUR = 62.0
N = int(SR * DUR)
PIANO = ROOT + '/assets/piano/'
rng = np.random.default_rng(20261219)

# ---------- 工具 ----------
NAMES = {'C': 0, 'D': 2, 'E': 4, 'F': 5, 'G': 7, 'A': 9, 'B': 11}
def midi(n):
    """'A4'、'F#3'、'Bb2' → 音高編號"""
    if isinstance(n, (int, float)):
        return n
    i = 1
    v = NAMES[n[0]]
    while n[i] in '#b':
        v += 1 if n[i] == '#' else -1
        i += 1
    return v + 12 * (int(n[i:]) + 1)
def hz(m):
    return 440.0 * 2 ** ((m - 69) / 12)
def sos(kind, f, order=2):
    return butter(order, np.array(f) / (SR / 2), kind, output='sos')
def lp(x, f, o=2):
    return sosfilt(sos('low', f, o), x)
def hp(x, f, o=2):
    return sosfilt(sos('high', f, o), x)
def bp(x, a, b, o=2):
    return sosfilt(sos('band', [a, b], o), x)
def load(path):
    r = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-ac', '1', '-ar', str(SR), '-f', 'f32le', '-'], capture_output=True).stdout
    return np.frombuffer(r, np.float32).astype(np.float64)

class Bus:
    """一條立體聲軌"""
    def __init__(s):
        s.b = np.zeros((N, 2))
    def add(s, t, x, g=1.0, pan=0.0):
        i = int(round(t * SR))
        if i >= N:
            return
        if i < 0:
            x, i = x[-i:], 0
        m = min(len(x), N - i)
        if x.ndim == 1:
            a = (pan + 1) * np.pi / 4
            s.b[i:i + m, 0] += x[:m] * g * np.cos(a) * 1.414
            s.b[i:i + m, 1] += x[:m] * g * np.sin(a) * 1.414
        else:
            s.b[i:i + m] += x[:m] * g

# ---------- 樂器 ----------
_p, _c = {}, {}
def cents(x, f0, parts):
    """取樣跟標準音差幾音分(看前幾個泛音的峰)"""
    a = x[int(.08 * SR):int(1.6 * SR)]
    n = 1 << 19
    s = np.abs(np.fft.rfft(a * np.hanning(len(a)), n))
    fr = np.fft.rfftfreq(n, 1 / SR)
    num = den = 0.0
    for k in parts:
        w = np.flatnonzero((fr > f0 * k * .972) & (fr < f0 * k * 1.028))
        i = w[np.argmax(s[w])]
        y0, y1, y2 = np.log(s[i - 1:i + 2] + 1e-12)
        f = fr[i] + .5 * (y0 - y2) / (y0 - 2 * y1 + y2) * fr[1]
        num += s[i] * 1200 * np.log2(f / (f0 * k))
        den += s[i]
    return float(np.clip(num / den, -40, 40))
def piano(note, dur, vel=0.7):
    m = midi(note)
    key = (m, round(dur, 3), round(vel, 2))
    if key in _p:
        return _p[key]
    s = int(min(range(24, 101, 4), key=lambda k: abs(k - m)))
    if s not in _c:
        x = load(PIANO + f'{s}.ogg')
        _c[s] = (x, cents(x, hz(s), (2, 3) if s < 45 else (1,)))
    x, off = _c[s]
    r = 2 ** ((m - s) / 12 - off / 1200)
    n = int(len(x) / r) - 3
    pos = np.arange(n) * r
    i = pos.astype(int)
    f = pos - i
    x0, x1, x2, x3 = x[np.maximum(i - 1, 0)], x[i], x[np.minimum(i + 1, len(x) - 1)], x[np.minimum(i + 2, len(x) - 1)]
    x = x1 + 0.5 * f * (x2 - x0 + f * (2 * x0 - 5 * x1 + 4 * x2 - x3 + f * (3 * (x1 - x2) + x3 - x0)))
    rel = 0.35
    n = min(len(x), int((dur + rel) * SR))
    x = x[:n].copy()
    # 亮度:中頻自己乘自己(越大聲越多,衰減也比較快,像琴槌打得重),再加一點琴槌聲
    pk = np.abs(x).max() + 1e-9
    b = hp(x / pk, 420)
    h = hp(b * np.abs(b), 1500) * 1.6 + hp(np.tanh(b * 3.0), 2200) * .16
    x = x / pk + lp(h, 9500) * (0.35 + 1.5 * vel ** 1.5)
    g = np.random.default_rng(int(m * 31))
    q = int(.03 * SR)
    x[:q] += bp(g.standard_normal(q), 1500, 6500) * np.exp(-np.arange(q) / SR * 170) * .16 * vel ** 1.5
    k = int(dur * SR)
    if k < n:
        x[k:] *= np.linspace(1, 0, n - k) ** 2
    tail = min(n, int(0.05 * SR))
    x[-tail:] *= np.linspace(1, 0, tail)
    x = lp(x, min(18000, 2200 + 15000 * vel ** 1.6), 1) * .9 * vel ** 1.3
    _p[key] = x
    return x

_k = {}
def koto(note, dur=2.2, vel=0.7, bend=0.0):
    """箏:撥弦模型(雜訊在一個週期的延遲裡繞圈、每圈磨掉一點高頻)"""
    m = midi(note)
    key = (m, round(dur, 2), round(vel, 2), bend)
    if key in _k:
        return _k[key]
    f = hz(m)
    n = int(dur * SR)
    period = SR / f
    b = float(np.clip(0.5 - (m - 57) * 0.008, 0.26, 0.5))
    L = int(period - b)
    frac = period - b - L
    r = np.random.default_rng(int(m * 97))
    ex = r.uniform(-1, 1, L + 1)
    ex = lp(ex, 2500 + 9000 * vel, 1)
    # 撥的位置:靠近琴橋(少掉第 6 泛音附近)
    pk = max(1, int(L * 0.16))
    ex = ex - np.roll(ex, pk) * 0.9
    ex /= np.abs(ex).max() + 1e-9
    out = np.zeros(n)
    buf = np.zeros(L + 2)
    buf[:L + 1] = ex
    decay = 0.5 ** (period / SR / (0.55 + 60.0 / f))
    # 一整段一整段算(向量化)
    cur = ex[:L + 1].copy()
    pos = 0
    prev_last = 0.0
    total = np.zeros(n + L + 2)
    total[:L + 1] = cur
    # y[i] = decay * (0.5*(1-frac')...) 用迴圈以週期為單位
    i = L + 1
    y = total
    while i < n:
        e = min(i + L - 1, n)
        idx = np.arange(i, e)
        d0 = y[idx - L] * (1 - frac) + y[idx - L - 1] * frac
        d1 = y[idx - L - 1] * (1 - frac) + y[np.maximum(idx - L - 2, 0)] * frac
        y[i:e] = decay * ((1 - b) * d0 + b * d1)
        i = e
    out = y[:n]
    # 琴身:兩個寬寬的共鳴
    body = bp(out, 180, 420) * 0.5 + bp(out, 700, 1500) * 0.35
    out = out + body
    # 撥的聲音
    nz = bp(r.standard_normal(int(0.02 * SR)), 2500, 7000) * np.linspace(1, 0, int(0.02 * SR)) ** 2
    out[:len(nz)] += nz * 0.25 * vel
    if bend:
        # 按弦:開頭低一點滑上來
        t = np.arange(n) / SR
        sh = 2 ** ((-bend * np.exp(-t * 14)) / 12)
        ph = np.cumsum(sh)
        out = np.interp(ph, np.arange(n), out)
    out[-int(0.1 * SR):] *= np.linspace(1, 0, int(0.1 * SR))
    out *= vel / (np.abs(out).max() + 1e-9)
    _k[key] = out
    return out

def taiko(size=1.0, vel=1.0, dur=1.6, seed=0):
    """太鼓:往下滑的鼓皮音 + 鼓皮振型 + 鼓棒打在皮上的聲音。size 越大越低"""
    r = np.random.default_rng(1000 + seed)
    n = int(dur * SR)
    t = np.arange(n) / SR
    f0 = 74 / size
    ph = 2 * np.pi * np.cumsum(f0 * (1 + 0.6 * np.exp(-t * 34))) / SR
    x = np.sin(ph) * np.exp(-t * 4.0 / size)
    for k, g, d in ((1.593, .62, 6.5), (2.135, .50, 8.5), (2.295, .34, 10), (2.653, .34, 12), (2.917, .26, 14), (3.155, .22, 15), (3.5, .18, 18), (4.06, .13, 22), (5.1, .08, 28)):
        x += g * np.sin(ph * k + r.uniform(0, 6)) * np.exp(-t * d)
    nz = r.standard_normal(n)
    x += bp(nz, 130, 1000) * np.exp(-t * 24) * 1.5 + bp(nz, 1200, 5500) * np.exp(-t * 110) * 1.25
    x = np.tanh(x * 1.5) / np.tanh(1.5)
    x[:24] *= np.linspace(0, 1, 24)
    return x * vel
def shime(vel=1.0, seed=0, f=430):
    """締太鼓:又高又緊的小鼓"""
    r = np.random.default_rng(2000 + seed)
    n = int(0.28 * SR)
    t = np.arange(n) / SR
    ph = 2 * np.pi * np.cumsum(f * (1 + 0.35 * np.exp(-t * 70))) / SR
    x = np.sin(ph) * np.exp(-t * 26) + 0.5 * np.sin(ph * 1.62) * np.exp(-t * 34)
    x += bp(r.standard_normal(n), 1800, 6500) * np.exp(-t * 60) * 1.0
    return np.tanh(x) * vel
def clap(vel=1.0, seed=0, f=1850):
    """拍子木:兩塊硬木頭互敲"""
    r = np.random.default_rng(3000 + seed)
    n = int(0.35 * SR)
    t = np.arange(n) / SR
    x = sum(g * np.sin(2 * np.pi * f * k * t + r.uniform(0, 6)) * np.exp(-t * d) for k, g, d in ((1, 1, 38), (1.47, 0.6, 52), (2.09, 0.45, 70), (2.9, 0.25, 90)))
    x += bp(r.standard_normal(n), 3000, 9000) * np.exp(-t * 260) * 1.2
    return np.tanh(x * 0.9) * vel
def bell(f=98.0, dur=7.0, vel=1.0):
    """寺裡的鐘:不成整數倍的泛音,低的拖很久,慢慢起伏"""
    n = int(dur * SR)
    t = np.arange(n) / SR
    x = np.zeros(n)
    for k, g, d in ((1.0, 1.0, 0.55), (1.004, 0.7, 0.55), (2.0, 0.55, 0.9), (2.41, 0.5, 1.2), (3.02, 0.36, 1.6), (4.17, 0.28, 2.2), (5.43, 0.2, 3.0), (6.8, 0.12, 4.2), (8.2, 0.08, 6)):
        x += g * np.sin(2 * np.pi * f * k * t + k) * np.exp(-t * d)
    x += lp(rng.standard_normal(n), 700) * np.exp(-t * 30) * 0.8
    x[:60] *= np.linspace(0, 1, 60)
    return x * vel / 3.2
def chime(note, dur=2.5, vel=0.4):
    """風鈴"""
    f = hz(midi(note))
    n = int(dur * SR)
    t = np.arange(n) / SR
    x = np.sin(2 * np.pi * f * t) * np.exp(-t * 2.6) + 0.45 * np.sin(2 * np.pi * f * 2.76 * t) * np.exp(-t * 5) + 0.2 * np.sin(2 * np.pi * f * 5.4 * t) * np.exp(-t * 9)
    x[:40] *= np.linspace(0, 1, 40)
    return x * vel
def strings(notes, dur, vel=0.5, a=0.25, r=0.4, bright=2600, trem=0.0, seed=0):
    """弦樂群:每個音幾把稍微不準的鋸齒波,左右分開,濾掉刺的高頻"""
    n = int((dur + r) * SR)
    t = np.arange(n) / SR
    out = np.zeros((n, 2))
    g = np.random.default_rng(4000 + seed)
    for nt in notes:
        f = hz(midi(nt))
        for k in range(6):
            det = 2 ** (g.uniform(-9, 9) / 1200)
            vib = 1 + 0.0028 * np.sin(2 * np.pi * g.uniform(4.6, 5.8) * t + g.uniform(0, 6)) * np.minimum(t / 0.6, 1)
            ph = np.cumsum(f * det * vib) / SR + g.uniform()
            # 加法做的鋸齒(不會有假頻)
            w = np.zeros(n)
            top = int(min(30, (SR * 0.42) / f, bright * 5.5 / f + 2))
            for h in range(1, top + 1):
                w += np.sin(2 * np.pi * h * ph) / h * np.exp(-((h * f) / (bright * 2.3)) ** 1.4)
            pan = g.uniform(-0.8, 0.8)
            an = (pan + 1) * np.pi / 4
            out[:, 0] += w * np.cos(an)
            out[:, 1] += w * np.sin(an)
    e = np.minimum(t / a, 1) ** 1.3
    k = int(dur * SR)
    e[k:] *= np.linspace(1, 0, n - k) ** 1.5
    if trem:
        e *= 1 - trem * 0.5 * (1 + np.sin(2 * np.pi * 11 * t))
    out *= e[:, None]
    for c in (0, 1):
        bow = bp(g.standard_normal(n), 1800, 7000, 1) * e * np.sqrt(len(notes)) * .16 * min(bright / 3000, 1.3)
        out[:, c] = lp(out[:, c], bright * 1.5, 1) + bow
    return out * vel / (3.2 * np.sqrt(len(notes) * 6))
def flute(note, dur, vel=0.5, seed=0):
    f = hz(midi(note))
    n = int((dur + .25) * SR)
    t = np.arange(n) / SR
    g = np.random.default_rng(6000 + seed + int(f))
    vib = np.clip((t - .28) / .5, 0, 1)
    c = -45 * np.exp(-t * 20) + 16 * vib * np.sin(2 * np.pi * 5.1 * t + g.uniform(0, 6))
    ph = 2 * np.pi * np.cumsum(f * 2 ** (c / 1200)) / SR
    x = np.sin(ph) + .30 * np.sin(2 * ph + .4) + .17 * np.sin(3 * ph + 1.1) + .06 * np.sin(4 * ph) + .03 * np.sin(5 * ph)
    air = bp(g.standard_normal(n), f * .8, min(f * 3.2, 15000), 1)
    e = np.minimum(t / .055, 1) ** 1.2 * (1 + .10 * vib * np.sin(2 * np.pi * 5.1 * t))
    k = int(dur * SR)
    e[k:] *= np.linspace(1, 0, n - k) ** 1.6
    return (x * e + air * e * (.10 + .55 * np.exp(-t * 26))) * vel * .6
def bass(note, dur, vel=0.7):
    """低音:正弦推大聲,長出小喇叭聽得到的泛音"""
    f = hz(midi(note))
    n = int((dur + 0.12) * SR)
    t = np.arange(n) / SR
    x = np.sin(2 * np.pi * f * t) + 0.45 * np.sin(4 * np.pi * f * t) + 0.22 * np.sin(6 * np.pi * f * t) + .10 * np.sin(8 * np.pi * f * t)
    e = np.minimum(t / 0.008, 1) * np.exp(-t * 0.9)
    k = int(dur * SR)
    e[k:] *= np.linspace(1, 0, n - k)
    return lp(np.tanh(x * 1.5), 1800, 1) * e * vel
def riser(dur, vel=0.5, f0=300, f1=7000):
    """往上衝的風聲"""
    n = int(dur * SR)
    nz = rng.standard_normal((n, 2))
    out = np.zeros((n, 2))
    B = 2048
    for i in range(0, n, B):
        k = i / n
        f = f0 * (f1 / f0) ** k
        for c in (0, 1):
            seg = nz[max(0, i - 4096):i + B, c]
            y = bp(seg, f * 0.7, min(f * 1.5, 21000), 1)
            out[i:i + B, c] = y[-min(B, n - i):] if len(y) >= min(B, n - i) else 0
    e = (np.arange(n) / n) ** 2.6
    return out * e[:, None] * vel
def swell(dur, vel=0.5):
    """反過來的鈸"""
    n = int(dur * SR)
    t = np.arange(n) / SR
    x = np.stack([hp(rng.standard_normal(n), 3800), hp(rng.standard_normal(n), 3800)], 1)
    return x * (np.exp((t - dur) * 4.2))[:, None] * vel
def crash(dur=3.0, vel=0.5):
    n = int(dur * SR)
    t = np.arange(n) / SR
    x = np.stack([hp(rng.standard_normal(n), 2600), hp(rng.standard_normal(n), 2600)], 1)
    return x * (np.exp(-t * 2.4) * np.minimum(t / 0.002, 1))[:, None] * vel
def boom(vel=1.0, f=38, dur=2.6):
    """很低的一下(電影預告那種)"""
    n = int(dur * SR)
    t = np.arange(n) / SR
    ph = 2 * np.pi * np.cumsum(f * (1 + 1.6 * np.exp(-t * 16))) / SR
    return np.tanh(np.sin(ph) * 1.6) * np.exp(-t * 2.0) * np.minimum(t / 0.004, 1) * vel
def wind(dur, vel=0.1, f=500):
    n = int(dur * SR)
    t = np.arange(n) / SR
    x = np.stack([bp(rng.standard_normal(n), f * 0.5, f * 1.8, 1) for _ in (0, 1)], 1)
    return x * ((0.6 + 0.4 * np.sin(2 * np.pi * 0.13 * t + 1)) * np.minimum(t / 1.5, 1) * np.minimum((dur - t) / 1.0, 1))[:, None] * vel
def room(dur, decay, bright, pre=0.02, seed=0):
    """殘響:左右各一條衰減的雜訊,高頻先消失"""
    g = np.random.default_rng(5000 + seed)
    n = int(dur * SR)
    t = np.arange(n) / SR
    out = []
    for c in (0, 1):
        x = g.standard_normal(n)
        a = lp(x, bright, 1) * np.exp(-t * 6.9 / decay)
        b = hp(x, bright, 1) * np.exp(-t * 6.9 / (decay * 0.35)) * 0.4
        y = hp(a + b, 140, 2)
        y = np.concatenate([np.zeros(int(pre * SR)), y])
        out.append(y / np.sqrt((y ** 2).sum()))
    return np.stack(out, 1)
def reverb(x, ir):
    return np.stack([fftconvolve(x[:, c], ir[:, c])[:N] for c in (0, 1)], 1)

# ---------- 譜 ----------
def at(bar, beat=0.0):
    """第幾小節(從 1 開始)、第幾拍 → 秒"""
    return ((bar - 1) * 4 + beat) * BEAT

def compose():
    B = {k: Bus() for k in ('piano', 'koto', 'str', 'drum', 'bass', 'fx', 'bell', 'flute')}
    P = lambda bar, beat, note, dur, vel=0.6, pan=0.0: B['piano'].add(at(bar, beat) + rng.uniform(-.004, .004), piano(note, dur * BEAT, vel), 1.0, pan)
    K = lambda bar, beat, note, vel=0.6, pan=0.25, dur=2.0, bend=0.0: B['koto'].add(at(bar, beat) + rng.uniform(-.004, .004), koto(note, dur, vel, bend), 1.0, pan)
    T = lambda bar, beat, vel=1.0, size=1.0, pan=0.0, seed=0: B['drum'].add(at(bar, beat), taiko(size, vel, 1.8 * size, seed), 1.0, pan)
    H = lambda bar, beat, vel=0.5, pan=0.2, seed=0: B['drum'].add(at(bar, beat), shime(vel, seed), 0.55, pan)
    C = lambda bar, beat, vel=0.6, pan=-0.2, seed=0: B['drum'].add(at(bar, beat), clap(vel, seed), 0.5, pan)
    S = lambda bar, beat, notes, beats, vel=0.5, **k: B['str'].add(at(bar, beat), strings(notes, beats * BEAT, vel, seed=int(bar * 10 + beat), **k))
    Lo = lambda bar, beat, note, beats, vel=0.7: B['bass'].add(at(bar, beat), bass(note, beats * BEAT, vel))

    Fl = lambda bar, beat, note, beats, vel=0.5: B['flute'].add(at(bar, beat), flute(note, beats * BEAT, vel, int(bar * 10 + beat)), 1.0, -0.12)

    # ===== 一(1–4):天亮。日本古謠〈櫻花〉的頭四句,鋼琴獨奏,箏在後面回答 =====
    B['fx'].add(0, wind(9.0, 0.10, 420))
    B['bell'].add(at(1), bell(110, 8, 0.55))
    for b, seq in ((1, [(0, 'A4', 1), (1, 'A4', 1), (2, 'B4', 2)]), (2, [(0, 'A4', 1), (1, 'A4', 1), (2, 'B4', 2)]),
                   (3, [(0, 'A4', 1), (1, 'B4', 1), (2, 'C5', 1), (3, 'B4', 1)]), (4, [(0, 'A4', 1), (1, 'B4', .5), (1.5, 'A4', .5), (2, 'F4', 2)])):
        for q, n, d in seq:
            P(b, q, n, d + .6, 0.62, 0.05)
            if b >= 3:
                P(b, q, midi(n) + 12, d + .4, 0.34, 0.18)
                Fl(b, q, midi(n) + 12, d, .20)
    for b, ns in ((1, ('A2', 'E3')), (2, ('A2', 'E3', 'A3')), (3, ('F2', 'C3', 'A3')), (4, ('D2', 'A2', 'F3'))):
        for i, n in enumerate(ns):
            P(b, i * .5, n, 4 - i * .5, 0.42, -0.2)
    for b, q, n in ((1, 3, 'E5'), (1, 3.5, 'F5'), (2, 3, 'E5'), (2, 3.25, 'C5'), (2, 3.5, 'B4'), (3, 3.5, 'E5'), (4, 2.5, 'A4'), (4, 2.75, 'B4'), (4, 3, 'C5'), (4, 3.25, 'E5'), (4, 3.5, 'F5'), (4, 3.75, 'A5')):
        K(b, q, n, 0.34, 0.4)
    S(1, 0, ['A3', 'E4'], 8, 0.16, a=2.4, r=1.0, bright=1500)
    S(3, 0, ['F3', 'C4', 'A4'], 4, 0.22, a=1.0, r=.6, bright=1700)
    S(4, 0, ['D3', 'A3', 'F4'], 4, 0.28, a=.8, r=.3, bright=2000)
    for t, n in ((1.1, 'E6'), (2.9, 'B6'), (4.3, 'A6'), (6.2, 'E6')):
        B['fx'].add(t, chime(n, 2.4, 0.07), 1, 0.5)
    B['fx'].add(at(5) - 1.2, swell(1.2, 0.16))

    # ===== 二(5–11):過日子。箏八分音符 + 輕的小鼓,鋼琴唱主旋律。F G Em Am | F G C =====
    prog = [(5, 'F', ('F3', 'A3', 'C4'), 'F2'), (6, 'G', ('G3', 'B3', 'D4'), 'G2'), (7, 'Em', ('E3', 'G3', 'B3'), 'E2'), (8, 'Am', ('A3', 'C4', 'E4'), 'A2'),
            (9, 'F', ('F3', 'A3', 'C4'), 'F2'), (10, 'G', ('G3', 'B3', 'D4'), 'G2'), (11, 'Am', ('A3', 'C4', 'E4'), 'A2')]
    arp = {'F': ('F4', 'A4', 'C5', 'A4', 'D5', 'C5', 'A4', 'C5'), 'G': ('G4', 'B4', 'D5', 'B4', 'E5', 'D5', 'B4', 'D5'),
           'Em': ('E4', 'G4', 'B4', 'G4', 'D5', 'B4', 'G4', 'B4'), 'Am': ('A4', 'C5', 'E5', 'C5', 'G5', 'E5', 'C5', 'E5')}
    for b, ch, pad, lo in prog:
        grow = (b - 5) / 6
        for i, n in enumerate(arp[ch]):
            K(b, i * .5, n, (0.62 if i % 4 == 0 else 0.42) * (0.85 + .25 * grow), -0.35 if i % 2 else 0.35, 1.5)
        S(b, 0, list(pad), 4, 0.24 + .14 * grow, a=.35, r=.35, bright=1900 + 700 * grow)
        Lo(b, 0, lo, 1.8, 0.5)
        Lo(b, 2, lo, 1.8, 0.42)
        P(b, 0, lo, 2, 0.5, -0.25)
        P(b, 2, midi(lo) + 7, 2, 0.4, -0.2)
        # 鼓:四下輕的大鼓 + 小鼓裝飾
        T(b, 0, 0.5 + .15 * grow, 1.0)
        T(b, 2, 0.34 + .15 * grow, 1.0, 0.05, 1)
        for q in (1, 3):
            C(b, q, 0.32, -0.25, int(q))
        for q in (.5, 1.5, 2.5, 3, 3.5):
            H(b, q, 0.26 + .12 * grow, 0.3, int(q * 2))
    mel = [(5, 0, 'A5', 1.5), (5, 1.5, 'G5', .5), (5, 2, 'E5', 1), (5, 3, 'C5', 1), (6, 0, 'D5', 1.5), (6, 1.5, 'E5', .5), (6, 2, 'G5', 2),
           (7, 0, 'G5', 1.5), (7, 1.5, 'E5', .5), (7, 2, 'D5', 1), (7, 3, 'B4', 1), (8, 0, 'C5', 1), (8, 1, 'D5', .5), (8, 1.5, 'E5', 2.5),
           (9, 0, 'A5', 1.5), (9, 1.5, 'G5', .5), (9, 2, 'A5', 1), (9, 3, 'C6', 1), (10, 0, 'B5', 1.5), (10, 1.5, 'A5', .5), (10, 2, 'G5', 1), (10, 3, 'B5', 1)]
    for b, q, n, d in mel:
        P(b, q, n, d + .15, 0.66, 0.1)
        P(b, q, midi(n) - 12, d + .1, 0.4, 0.0)
    # 第 11 小節:四季,一拍換一季——每拍一個和弦重音
    for q, ns in ((0, ('A4', 'C5', 'E5', 'A5')), (1, ('C5', 'E5', 'G5', 'C6')), (2, ('E5', 'G5', 'B5', 'E6')), (3, ('G5', 'B5', 'D6', 'G6'))):
        for n in ns:
            P(11, q, n, 1.0, 0.66, 0.1)
        T(11, q, 0.55 + q * .12, 0.85, 0, q)
        B['fx'].add(at(11, q), chime(ns[-1], 1.6, 0.10), 1, 0.3)
    for i in range(8):
        H(11, 2 + i * .25, 0.2 + i * .05, 0.3, i)
    B['fx'].add(at(12) - 1.5, riser(1.5, 0.22))
    B['fx'].add(at(12) - 1.5, swell(1.5, 0.22))

    # ===== 三(12–16):飛。整團進來。F G Em Am | Dm E =====
    B['fx'].add(at(12), crash(2.6, 0.20))
    B['fx'].add(at(12), boom(0.5, 41))
    prog = [(12, ('F3', 'A3', 'C4', 'F4', 'A4'), 'F1', 'F'), (13, ('G3', 'B3', 'D4', 'G4', 'B4'), 'G1', 'G'), (14, ('E3', 'G3', 'B3', 'E4', 'G4'), 'E1', 'Em'),
            (15, ('A3', 'C4', 'E4', 'A4', 'C5'), 'A1', 'Am'), (16, ('D3', 'F3', 'A3', 'D4', 'F4'), 'D1', None)]
    for b, pad, lo, ch in prog:
        k = (b - 12) / 4
        if b < 16:
            S(b, 0, list(pad), 4, 0.50, a=.12, r=.3, bright=3400)
        Lo(b, 0, midi(lo) + 12, 1.4, 0.8)
        Lo(b, 1.5, midi(lo) + 12, .5, 0.6)
        Lo(b, 2, midi(lo) + 12, 1.8, 0.7)
        P(b, 0, lo, 4, 0.7, -0.2)
        P(b, 0, midi(lo) + 12, 4, 0.6, -0.15)
        for q, v in ((0, 1.0), (1.5, .62), (2, .8), (3.5, .55)):
            T(b, q, v * .82, 1.12, 0, int(q * 2))
        for q in (1, 3):
            T(b, q, 0.5, 0.62, -0.3, int(q) + 5)
        for i in range(16):
            H(b, i * .25, (0.52 if i % 4 == 2 else 0.24) + .05 * k, 0.3 if i % 2 else -0.3, i % 8)
        if ch:
            for i in range(16):
                K(b, i * .25, midi(arp[ch][i % 8]) + (12 if i % 8 in (2, 4) else 0), 0.46 if i % 4 == 0 else 0.30, -0.4 if i % 2 else 0.4, 1.1)
    mel = [(12, 0, 'C6', 1.5), (12, 1.5, 'A5', .5), (12, 2, 'C6', 1), (12, 3, 'D6', 1), (13, 0, 'B5', 1.5), (13, 1.5, 'G5', .5), (13, 2, 'D6', 2),
           (14, 0, 'E6', 1.5), (14, 1.5, 'D6', .5), (14, 2, 'B5', 1), (14, 3, 'G5', 1), (15, 0, 'A5', 1), (15, 1, 'C6', 1), (15, 2, 'E6', 2),
           (16, 0, 'F6', 1.5), (16, 1.5, 'E6', .5), (16, 2, 'D6', 1), (16, 3, 'C6', 1)]
    for b, q, n, d in mel:
        P(b, q, n, d + .2, 0.9, 0.12)
        P(b, q, midi(n) - 12, d + .2, 0.72, 0.0)
        Fl(b, q, n, d, .50)
        if b < 16:
            S(b, q, [midi(n) - 12], d, 0.42, a=.06, r=.18, bright=4200)
    # 第 16 小節:火山的黃昏,往下沉
    S(16, 0, ['D3', 'F3', 'A3', 'D4'], 4, 0.5, a=.15, r=.5, bright=2400)
    B['fx'].add(at(16, 2), lp_st(riser(1.0, 0.10), 2500))

    # ===== 四(17–19):天黑。只剩低音、鐘、拍子木越敲越快 =====
    B['bell'].add(at(17), bell(73.4, 7.5, 0.95))
    B['fx'].add(at(17), boom(0.85, 34, 3.5))
    B['fx'].add(at(17), wind(6.2, 0.22, 260))
    S(17, 0, ['A1', 'E2'], 11, 0.5, a=1.2, r=.2, bright=700)
    S(17, 2, ['F4', 'E4'], 5, 0.10, a=1.6, r=.8, bright=2000, trem=.5)
    for b, q, n, bend in ((17, 1, 'E4', 1), (17, 2.5, 'F4', 1), (18, .5, 'B3', 0), (18, 1.25, 'A3', 1)):
        K(b, q, n, 0.55, 0.3, 2.6, bend)
    # 18 小節第 3 拍(35.0 秒)起:妖怪的臉,一張一下
    for t, v, z in ((35.0, 1.0, 1.35), (36.0, .85, 1.1), (36.5, .9, 1.1), (37.0, .95, 1.1), (37.5, 1.05, 1.25)):
        B['drum'].add(t, taiko(z, v, 2.2, int(t * 2)), 1.0)
        B['drum'].add(t, clap(0.55, int(t * 2), 1500), 0.5, -0.3)
        for n in ('A1', 'Bb1', 'E2'):
            B['piano'].add(t, piano(n, 0.9, 0.62), 1.0, -0.1)
    # 拍子木:越來越快
    tt, gap = 35.5, 0.25
    while tt < 37.9:
        B['drum'].add(tt, clap(0.25 + 0.3 * (tt - 35.5) / 2.4, int(tt * 50)), 0.45, 0.35)
        tt += gap
        gap = max(0.0625, gap * 0.90)
    B['fx'].add(37.0, riser(0.92, 0.34, 400, 9000))
    S(19, 0, ['A2', 'Bb2', 'E3'], 3.8, 0.42, a=1.2, r=.04, bright=2200, trem=.6)

    # ===== 五(20–26):打。大鼓群 + 低弦十六分音符 + 鋼琴低音八度。Am Am F G Am F E =====
    B['fx'].add(at(20), crash(2.4, 0.26))
    B['fx'].add(at(20), boom(1.0, 36))
    prog = [(20, 'A', ('A2', 'A2', 'E3', 'A2', 'C3', 'A2', 'B2', 'A2')), (21, 'A', ('A2', 'A2', 'E3', 'A2', 'F3', 'E3', 'C3', 'B2')), (22, 'F', ('F2', 'F2', 'C3', 'F2', 'A2', 'F2', 'C3', 'A2')),
            (23, 'G', ('G2', 'G2', 'D3', 'G2', 'B2', 'G2', 'D3', 'B2')), (24, 'A', ('A2', 'A2', 'E3', 'A2', 'C3', 'A2', 'B2', 'A2')), (25, 'F', ('F2', 'F2', 'C3', 'F2', 'A2', 'C3', 'F3', 'E3')), (26, 'E', ('E2', 'E2', 'B2', 'E2', 'E3', 'E2', 'B2', 'E3'))]
    chord = {'A': ('A3', 'C4', 'E4'), 'F': ('A3', 'C4', 'F4'), 'G': ('G3', 'B3', 'D4'), 'E': ('G#3', 'B3', 'E4')}
    for b, ch, ost in prog:
        k = (b - 20) / 6
        for i in range(16):
            n = ost[(i // 2) % 8] if i % 2 == 0 else midi(ost[(i // 2) % 8])
            B['str'].add(at(b, i * .25), strings([n, midi(n) + 12], .25 * BEAT * .8, 0.52 if i % 4 == 0 else 0.36, a=.008, r=.05, bright=2600 + 1200 * k, seed=i))
        for i in range(8):
            P(b, i * .5, midi(ost[i]) - 12, .45, 0.78 if i % 2 == 0 else 0.6, -0.15)
        Lo(b, 0, midi(ost[0]), 1.9, 0.85)
        Lo(b, 2, midi(ost[0]), 1.9, 0.8)
        S(b, 0, list(chord[ch]), 4, 0.34 + .16 * k, a=.05, r=.2, bright=3200)
        for q, v, z in ((0, 1.1, 1.25), (.75, .6, 1.0), (1.5, .8, 1.0), (2, 1.0, 1.2), (2.75, .6, 1.0), (3.5, .75, .9)):
            T(b, q, v * .88, z, 0.0, int(q * 4))
        for q in (1, 3):
            T(b, q, 0.72, 0.6, -0.35, int(q) + 11)
            C(b, q, 0.5, 0.35, int(q))
        for i in range(16):
            H(b, i * .25, 0.5 if i % 4 == 2 else 0.26, 0.35 if i % 2 else -0.35, i % 8)
    # 主題:高音鋼琴八度,打鬥版的〈櫻花〉
    mel = [(20, 0, 'A5', 1), (20, 1, 'A5', 1), (20, 2, 'B5', 2), (21, 0, 'A5', 1), (21, 1, 'A5', 1), (21, 2, 'B5', 1), (21, 3, 'C6', 1), (22, 0, 'C6', 1), (22, 1, 'B5', .5), (22, 1.5, 'A5', .5), (22, 2, 'F5', 2),
           (23, 0, 'B5', 1), (23, 1, 'A5', .5), (23, 1.5, 'G5', .5), (23, 2, 'D6', 2), (24, 0, 'E6', 1), (24, 1, 'C6', 1), (24, 2, 'A5', 1), (24, 3, 'C6', 1), (25, 0, 'F6', 1), (25, 1, 'E6', 1), (25, 2, 'C6', 1), (25, 3, 'A5', 1),
           (26, 0, 'B5', .5), (26, .5, 'B5', .5), (26, 1, 'E6', .5), (26, 1.5, 'E6', .5), (26, 2, 'G#6', 1)]
    for b, q, n, d in mel:
        P(b, q, n, d, 0.95, 0.15)
        P(b, q, midi(n) - 12, d, 0.82, 0.05)
        K(b, q, midi(n) - 12, 0.5, 0.45, 1.0)
    for b in (22, 23, 24, 25, 26):
        B['fx'].add(at(b), crash(1.6, 0.13))
    for i in range(12):
        H(26, 2 + i * .125 + .0, 0.25 + i * .03, 0, i)
        T(26, 2 + i * .125, 0.3 + i * .05, 0.75, 0, i)
    B['fx'].add(at(27) - 1.0, riser(0.95, 0.4))

    # ===== 六(27–28):朋友、日出。飛行主題再來一次,最亮的地方。F G =====
    B['fx'].add(at(27), crash(3.2, 0.28))
    B['fx'].add(at(27), boom(0.7, 43))
    for b, pad, lo, ch in ((27, ('F3', 'A3', 'C4', 'F4', 'A4', 'C5'), 'F1', 'F'), (28, ('G3', 'B3', 'D4', 'G4', 'B4', 'D5'), 'G1', 'G')):
        S(b, 0, list(pad), 4, 0.60, a=.06, r=.3, bright=3900)
        Lo(b, 0, midi(lo) + 12, 1.9, 0.85)
        Lo(b, 2, midi(lo) + 12, 1.9, 0.8)
        P(b, 0, lo, 4, 0.8, -0.2)
        P(b, 0, midi(lo) + 12, 4, 0.7, -0.15)
        for q, v in ((0, 1.0), (1.5, .6), (2, .85), (3, .5), (3.5, .6)):
            T(b, q, v * .85, 1.12, 0, int(q * 2))
        for i in range(16):
            H(b, i * .25, 0.5 if i % 4 == 2 else 0.24, 0.3 if i % 2 else -0.3, i % 8)
            K(b, i * .25, midi(arp[ch][i % 8]) + 12 * (i % 8 in (2, 4)), 0.48 if i % 4 == 0 else 0.32, -0.4 if i % 2 else 0.4, 1.1)
    for b, q, n, d in [(27, 0, 'C6', 1.5), (27, 1.5, 'D6', .5), (27, 2, 'F6', 1), (27, 3, 'E6', 1), (28, 0, 'D6', 1.5), (28, 1.5, 'E6', .5), (28, 2, 'G6', 2)]:
        P(b, q, n, d + .2, 0.95, 0.12)
        P(b, q, midi(n) - 12, d + .2, 0.8, 0)
        S(b, q, [midi(n) - 12], d, 0.5, a=.05, r=.15, bright=4600)
        Fl(b, q, n, d, .58)
    B['fx'].add(at(29) - 1.0, swell(1.0, 0.3))

    # ===== 七(29–30):標題。方塊一格一格排上去,57 秒定住;〈櫻花〉最後一句 =====
    for i in range(8):
        n = ('A4', 'C5', 'D5', 'E5', 'G5', 'A5', 'C6', 'E6')[i]
        K(29, i * .25, n, 0.5 + i * .04, -0.4 + i * .1, 1.6)
        P(29, i * .25, n, .5, 0.5 + i * .04, 0.1)
        C(29, i * .25, 0.3 + .04 * i, 0.2 if i % 2 else -0.2, i)
    S(29, 0, ['A2', 'E3', 'A3', 'C4'], 2, 0.4, a=.1, r=.1, bright=2600)
    T(29, 0, .7, 1.1)
    T(29, 2, 1.2, 1.4, 0, 3)
    B['fx'].add(at(29, 2), boom(1.0, 36, 3.5))
    B['fx'].add(at(29, 2), crash(3.6, 0.28))
    B['bell'].add(at(29, 2), bell(110, 6, 0.8))
    for n, v in (('A1', .85), ('A2', .8), ('E3', .6), ('A3', .6), ('C4', .55), ('E4', .6), ('A4', .75), ('E5', .6), ('A5', .8)):
        P(29, 2, n, 6, v, 0)
    S(29, 2, ['A2', 'E3', 'A3', 'C4', 'E4', 'A4'], 5, 0.5, a=.03, r=1.2, bright=3000)
    for b, q, n, d in ((29, 3, 'B5', .5), (29, 3.5, 'C6', .5), (30, 0, 'B5', .5), (30, .5, 'A5', .5), (30, 1, 'F5', .5), (30, 1.5, 'E5', 3)):
        P(b, q, n, d + .5, 0.55, 0.15)
        Fl(b, q, n, min(d, 2.2), .34)
    K(30, 1.5, 'E4', 0.4, 0.3, 2.4)
    for t, n in ((57.3, 'E6'), (58.0, 'A6'), (58.6, 'B6')):
        B['fx'].add(t, chime(n, 2.4, 0.08), 1, 0.4)
    return B

def lp_st(x, f):
    return np.stack([lp(x[:, 0], f), lp(x[:, 1], f)], 1)

if __name__ == '__main__':
    B = compose()
    hall, small = room(3.2, 2.6, 3800, 0.025, 1), room(1.2, 0.9, 5000, 0.008, 2)
    SEND = {'piano': (.20, hall), 'koto': (.24, hall), 'str': (.30, hall), 'drum': (.14, small), 'bass': (0, None), 'fx': (.12, hall), 'bell': (.35, hall), 'flute': (.45, hall)}
    LOW = {'piano': 38, 'koto': 150, 'str': 75, 'flute': 320, 'drum': 34, 'bass': 38}
    out = {}
    for k, (send, ir) in SEND.items():
        x = B[k].b
        if k in LOW:
            x = np.stack([hp(x[:, c], LOW[k]) for c in (0, 1)], 1)
        if ir is not None:
            x = x + reverb(x, ir) * send * 1.6
        out[k] = x.astype(np.float32)
    np.savez(WORK + '/stems.npz', **out)
    print('取樣音準(音分):', {k: round(v[1], 1) for k, v in sorted(_c.items())})
    print('音軌 rms(dB):', {k: round(float(20 * np.log10(np.sqrt((v.astype(float) ** 2).mean()) + 1e-9)), 1) for k, v in out.items()})
