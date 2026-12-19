# 混音:配樂各軌 + 遊戲音效(打鬥的照錄影時記下的時間放)→ target/trailer/mix.wav,順便印出每小節的大小
import os
import subprocess
import wave
import numpy as np
from scipy.signal import butter, sosfilt, resample_poly, sosfiltfilt
from lib import START, WORK, need
SR, DUR = 48000, 60.0
N = int(SR * DUR)
TARGET, CEIL = -16.0, -1.5          # LUFS、dBTP
db = lambda x: 10 ** (x / 20)
def sos(kind, f, o=2):
    return butter(o, np.array(f) / (SR / 2), kind, output='sos')
def load(p):
    r = subprocess.run(['ffmpeg', '-v', 'error', '-i', p, '-ac', '1', '-ar', str(SR), '-f', 'f32le', '-'], capture_output=True).stdout
    return np.frombuffer(r, np.float32).astype(np.float64)
def shelf(x, f, gain, high=True):
    """簡單的架式等化:把高(低)頻那一半加減幾 dB"""
    y = sosfilt(sos('high' if high else 'low', f, 1), x, axis=0)
    return x + y * (db(gain) - 1)
def bell_eq(x, f, gain, q=1.0):
    A, w = 10 ** (gain / 40), 2 * np.pi * f / SR
    al = np.sin(w) / (2 * q)
    b = np.array([1 + al * A, -2 * np.cos(w), 1 - al * A]) / (1 + al / A)
    a = np.array([1, -2 * np.cos(w) / (1 + al / A), (1 - al / A) / (1 + al / A)])
    return sosfilt(np.r_[b, a][None, :], x, axis=0)

# ---------- 音量自動化(秒, dB):每段要多大聲 ----------
def auto(*pts):
    t = np.arange(N) / SR
    return db(np.interp(t, [p[0] for p in pts], [p[1] for p in pts]))[:, None]

def music():
    z = np.load(WORK + '/stems.npz')
    g = {k: z[k][:N].astype(np.float64) for k in z}
    #          開頭   日常        飛           天黑   打鬥          朋友   標題
    lv = {
        'piano': auto((0, -5), (8, -6), (20, -6), (21.9, -4), (22, -4), (31.5, -5), (32, -6), (38, -5.5), (46, -6.5), (51.9, -8), (52, -4.5), (57, -2.5), (60, -2)),
        'koto':  auto((0, -3), (7.9, -2), (8, -1), (22, 2), (32, 1), (38, 2), (52, 3), (56, 2), (60, 2)),
        'str':   auto((0, -3), (8, -1), (21.9, 1), (22, 2), (32, 0), (34, 1), (38, 2.5), (52, 1.5), (57, 0), (60, -1)),
        'drum':  auto((0, -10), (8, -15), (20, -12), (21.9, -10), (22, -10.5), (31.9, -10.5), (32, -10), (35, -8.5), (37.9, -8), (38, -6.5), (51.9, -6.5), (52, -9.5), (56, -11), (57, -8), (60, -8)),
        'bass':  auto((0, -20), (8, -13), (21.9, -11.5), (22, -11), (32, -11), (38, -12), (52, -10.5), (60, -11)),
        'fx':    auto((0, -4), (22, -4), (32, -3), (38, -4), (52, -4), (57, -4), (60, -4)),
        'bell':  auto((0, -8), (32, -4), (38, -4), (57, -6), (60, -6)),
        'flute': auto((0, -11), (8, -11), (22, -15), (32, -15), (52, -14), (57, -14), (60, -14)),
    }
    for k in g:
        g[k] = g[k] * lv[k]
    # 箏撥下去那一瞬間太尖,7.5 kHz 以上慢慢收掉
    g['koto'] = sosfilt(sos('low', 7500, 2), bell_eq(g['koto'], 3200, -2.0, .9), axis=0)
    g['str'] = shelf(bell_eq(g['str'], 320, -2.0, .8), 5000, 3.0)
    g['piano'] = shelf(bell_eq(g['piano'], 260, -1.5, .9), 2500, 2.5)
    # 太鼓打下去的時候低音讓一下,才不會糊在一起
    e = np.abs(g['drum']).max(1)
    e = sosfiltfilt(sos('low', 14, 1), e)
    duck = 1 / (1 + (np.maximum(e, 0) / .16) ** 1.5 * .55)
    for k in ('bass', 'str'):
        g[k] = g[k] * (duck if k == 'bass' else duck ** .35)[:, None]
    return g

# ---------- 遊戲音效 ----------
VAR = {}
def variants():
    """一個檔裡排了好幾個版本的,切開"""
    for f in os.listdir(WORK + '/sfx'):
        if not f.endswith('.wav'):
            continue
        x = load(WORK + '/sfx/' + f)
        name = f[3:-4]
        e = np.sqrt(np.convolve(x ** 2, np.ones(480) / 480, 'same'))
        on = e > e.max() * .03
        seg, s0, last = [], None, 0
        for i in range(0, len(x), 120):
            if on[i]:
                if s0 is None:
                    s0 = i
                last = i
            elif s0 is not None and i - last > SR * .06:
                seg.append((s0, last))
                s0 = None
        if s0 is not None:
            seg.append((s0, last))
        if name in ('下雨',):
            seg = [(0, len(x) - 1)]
        out = []
        for a, b in seg:
            y = x[max(0, a - 48):b + int(.03 * SR)].copy()
            k = min(len(y), int(.03 * SR))
            y[-k:] *= np.linspace(1, 0, k)
            out.append(y / (np.abs(y).max() + 1e-9))
        VAR[name] = out
def sfx():
    variants()
    out = np.zeros((N, 2))
    cnt = {}
    def put(name, t, level, pan=0.0, rate=1.0):
        v = VAR[name]
        cnt[name] = cnt.get(name, -1) + 1
        x = v[cnt[name] % len(v)]
        if rate != 1.0:
            p = np.arange(int(len(x) / rate) - 1) * rate
            x = np.interp(p, np.arange(len(x)), x)
        i = int(round(t * SR))
        if i < 0 or i >= N:
            return
        x = x[:N - i] * db(level)
        a = (pan + 1) * np.pi / 4
        out[i:i + len(x), 0] += x * np.cos(a) * 1.414
        out[i:i + len(x), 1] += x * np.sin(a) * 1.414
    semi = lambda n: 2 ** (n / 12)
    # 走路、狗叫
    for q in (.733, 1.4, 2.067, 2.733, 3.4):
        put('走路-石頭木頭', 4 + q, -24, -.1)
    put('狗', 4.5, -21, .35)
    put('狗', 4.75, -24, .35)
    # 種田:每 0.25 秒長出一排(放方塊的音本來就在 C 大調五聲)
    for k in range(12):
        put('挖泥土' if k % 4 == 3 else '撿東西', 8 + k * .25, -27 if k % 4 == 3 else -25 + k * .25, -.5 + k * .09, semi((0, 0, -5, 0, 0, -5, 0, 0)[k % 8]))
    # 動物:走過鏡頭前的時候叫一聲
    for t, n, l, p in ((12.2, '鴨子', -22, -.4), (12.6, '雞', -23, -.2), (13.1, '豬', -23, 0), (13.6, '牛', -21, .1), (14.3, '貓', -20, .2), (14.75, '狗', -20, .3), (15.2, '綠繡眼', -24, -.3), (15.4, '小龍', -20, .1)):
        put(n, t, l, p)
    # 蓋塔:一格一格往上,音也慢慢爬
    up = (0, 0, 2, 2, 4, 4, 7, 7, 9, 9, 12, 12, 14, 14)
    for i in range(14):
        put('放方塊', 16 + i * .25, -23 + i * .35, .35 * np.sin(i), semi(up[i] - 5))
    put('任務完成', 19.5, -15, 0)
    for i, t in enumerate((20.0, 20.5, 21.0, 21.5)):
        put('撿東西', t, -20, -.3 + i * .2)
    # 天黑、妖怪
    put('貓頭鷹', 33.0, -20, -.5)
    put('貓頭鷹', 34.1, -23, -.5)
    for i, t in enumerate((35, 36, 36.5, 37, 37.5)):
        put('怪物低吼', t, -13 + i * .6, (0, -.3, .3, -.2, 0)[i], (.8, 1.1, 1.0, .9, .75)[i])
    # 打鬥:直接照遊戲當時發出的聲音
    LV = {'揮劍': -15, '怪物被打': -16, '怪物倒下': -13, '射箭': -24, '箭射中': -22, '施法': -18, '砸地爆炸': -8, 'Boss怒吼': -9.5, '怪物低吼': -19}
    for s in ('s13', 's14', 's15', 's16', 's17', 's18a', 's18b', 's18c', 's18d', 's19'):
        p = f'{WORK}/final/{s}.events.txt'
        seen = {}
        for ln in open(p, encoding='utf-8'):
            a = ln.split()
            if len(a) < 2 or a[1] not in LV:
                continue
            t = float(a[0])
            key = (a[1], round(t, 2))
            seen[key] = seen.get(key, 0) + 1
            if t < -.12 or seen[key] > 2:
                continue
            dist = float(a[2]) if len(a) > 2 else 0
            put(a[1], START[s] + max(t, 0), LV[a[1]] - dist * .35 - (3 if seen[key] > 1 else 0), (-.25, .25)[seen[key] - 1] if seen[key] > 1 else 0)
    put('小龍', 44.35, -15, -.2)
    # 標題:方塊一格一格排上去,排好時「升級」的和弦(C E G B)
    for i in range(8):
        put('放方塊', 56 + i * .125, -20 + i * .6, -.6 + i * .17, semi((0, 0, 2, 4, 4, 7, 9, 12)[i]))
    put('升級', 57.0, -17, 0)
    return out

# ---------- 母帶 ----------
def lufs(x):
    """ITU-R BS.1770:K 加權、400 ms 一格、兩道門檻。回傳(整體, 每格)"""
    # 48 kHz 的標準係數
    s1 = np.array([[1.53512485958697, -2.69169618940638, 1.19839281085285, 1, -1.69065929318241, 0.73248077421585]])
    s2 = np.array([[1.0, -2.0, 1.0, 1, -1.99004745483398, 0.99007225036621]])
    y = sosfilt(s2, sosfilt(s1, x, axis=0), axis=0) ** 2
    c = np.r_[np.zeros((1, 2)), np.cumsum(y, 0)]
    w, h = int(.4 * SR), int(.1 * SR)
    p = np.array([(c[i + w] - c[i]).sum() / w for i in range(0, len(x) - w + 1, h)])
    L = -0.691 + 10 * np.log10(p + 1e-12)
    a = p[L > -70]
    r = -0.691 + 10 * np.log10(a.mean()) - 10
    return -0.691 + 10 * np.log10(p[(L > -70) & (L > r)].mean()), L
def peak4(x):
    """四倍取樣後每個原始取樣點附近的最大值(真峰值)"""
    u = np.abs(resample_poly(x, 4, 1, axis=0)).max(1)
    u = u[:len(x) * 4].reshape(-1, 4).max(1)
    return np.maximum(u, np.abs(x).max(1))
def limiter(x, ceil):
    """往前看 4 ms 的限幅:先算要壓多少,再平滑"""
    c = db(ceil)
    need = np.minimum(1.0, c / np.maximum(peak4(x), 1e-9))
    L = int(.004 * SR)
    from scipy.ndimage import minimum_filter1d
    g = minimum_filter1d(need, 2 * L + 1)
    k = np.hanning(2 * L + 1)
    g = np.convolve(np.pad(g, L, mode='edge'), k / k.sum(), 'valid')
    # 放開慢一點(80 ms)
    r = np.exp(-1 / (.08 * SR))
    out = np.empty_like(g)
    v = 1.0
    for i, q in enumerate(g):
        v = q if q < v else 1 - (1 - v) * r if (1 - (1 - v) * r) < q else q
        out[i] = v
    return x * out[:, None], out
def glue(x, thr=-20.0, ratio=1.8, att=.02, rel=.18):
    """整體輕輕壓一點(左右一起),把各樂器黏在一起"""
    e = np.sqrt(sosfilt(sos('low', 12, 1), (x ** 2).mean(1)).clip(1e-10))
    lv = 20 * np.log10(e + 1e-9)
    gr = np.minimum(0, (thr - lv) * (1 - 1 / ratio))
    a, r = np.exp(-1 / (att * SR / 48)), np.exp(-1 / (rel * SR / 48))
    s = gr[::48]
    o = np.empty_like(s)
    v = 0.0
    for i, q in enumerate(s):
        v = a * v + (1 - a) * q if q < v else r * v + (1 - r) * q
        o[i] = v
    g = np.interp(np.arange(len(x)), np.arange(len(o)) * 48, o)
    return x * db(g)[:, None], o

if __name__ == '__main__':
    need('build', 'sfx')
    need('shots', *[f'final/{s}.events.txt' for s in START])
    need('music', 'stems.npz')
    g = music()
    fx = sfx()
    m = sum(g.values())
    # 音效大聲的時候,音樂讓 2 dB 左右
    e = sosfiltfilt(sos('low', 10, 1), np.abs(fx).max(1))
    m = m / (1 + np.clip(e / .12, 0, 1.6) * .22)[:, None]
    x = sosfilt(sos('high', 28, 2), m + fx, axis=0)      # 聽不到的超低音和直流拿掉
    # 把各段拉到想要的大小(段落之間的起伏留著)
    x = shelf(bell_eq(x, 300, -1.2, .8), 7000, 2.0)
    x, gr = glue(x, -16.0, 1.6)
    x = x * auto((0, -3), (7.5, -3.2), (8, -2.5), (19.8, -2), (21.8, -.7), (22, -.5), (31, -.5), (32, -2), (34.8, -2.5), (35, -1), (37.9, .5), (38, 1.8), (51.9, 1.8), (52, 1.2), (56, 0), (57, 1), (60, 1))
    # 收尾:59 秒開始淡出,最後 0.1 秒全靜
    t = np.arange(N) / SR
    x *= np.interp(t, [0, .02, 58.8, 59.9, 60], [0, 1, 1, 0, 0])[:, None] ** 1.5
    # 38 秒前 0.07 秒全靜(畫面也黑一下),接著第一下大鼓
    x *= np.interp(t, [0, 37.915, 37.93, 37.995, 38.0], [1, 1, 0, 0, 1])[:, None]
    for _ in range(4):
        L, _s = lufs(x)
        x = x * db(TARGET - L)
        y, lim = limiter(x, CEIL - .15)
        L2, _s = lufs(y)
        x = x * db(TARGET - L2)
    y, lim = limiter(x, CEIL - .15)
    L, short = lufs(y)
    tp = 20 * np.log10(peak4(y).max())
    print(f'整體 {L:.2f} LUFS,真峰值 {tp:.2f} dBTP,限幅最多壓 {20*np.log10(lim.min()):.1f} dB(壓超過 1 dB 的時間 {(lim<db(-1)).mean()*100:.1f}%),黏合最多 {gr.min():.1f} dB')
    pcm = (np.clip(y, -1, 1) * 32767 * 256).round().astype(np.int32)
    with wave.open(WORK + '/mix.wav', 'wb') as w:
        w.setnchannels(2); w.setsampwidth(3); w.setframerate(SR)
        b = pcm.reshape(-1, 1).view(np.uint8).reshape(-1, 4)[:, :3]
        w.writeframes(b.tobytes())
    np.save(WORK + '/mix.npy', y.astype(np.float32))
    # 每小節的大小
    r = lambda q: 20 * np.log10(np.sqrt((q ** 2).mean()) + 1e-9)
    keys = list(g) + ['fx2']
    P = dict(g, fx2=fx)
    print('小節 ' + ' '.join(f'{k[:5]:>6s}' for k in keys) + '   成品(LUFS)')
    for b in range(30):
        a, c = int(b * 2 * SR), int((b + 1) * 2 * SR)
        s = short[int(b * 20):int(b * 20) + 17]
        print(f'{b+1:3d}  ' + ' '.join(f'{r(P[k][a:c]):6.1f}' for k in keys) + f'   {10*np.log10((10**(s/10)).mean()):6.1f}')
