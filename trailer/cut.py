# 剪接:29 個鏡頭 + 直排字幕 + 標題 + 混好的聲音 → 商店規格的 MP4
#   py trailer/cut.py draft   → target/trailer/preview.mp4(960x540,編得快,先看一遍)
#   py trailer/cut.py         → target/trailer/trailer.mp4 和縮圖 thumbnail.png
import math
import subprocess
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter
from lib import EDIT, START, WORK, need
W, H, F = 1920, 1080, 60
TITLE = 57.0           # 標題第幾秒出現
TITLE_Y = 508          # 標題中心的高度
THUMB = 58.2           # 縮圖用第幾秒的畫面
NF = 3598              # 成品幾格:60 秒少兩格,最後兩格本來就是黑的
SEG = [(0, 16), (16, 32), (32, 46), (46, 60)]   # 分四段同時做

# ---------- 夜晚的鏡頭稍微提亮(暗部曲線,黑的還是黑的) ----------
GAMMA = dict(s11=.93, s12a=.84, s12b=.80, s12c=.80, s12d=.76, s12e=.86, s13=.86, s14=.86, s15=.80, s16=.82, s17=.82, s18a=.92, s18b=.84, s18d=.92, s19=.88)
def lut(g):
    x = np.arange(256, dtype=np.float32) / 255
    return (x ** g * 255).astype(np.float32)

# ---------- 字 ----------
RED = (176, 36, 28)
def font(n, s, w):
    f = ImageFont.truetype('C:/Windows/Fonts/' + n, s)
    f.set_variation_by_axes([w])
    return f
def smooth(u):
    u = min(1.0, max(0.0, u))
    return u * u * (3 - 2 * u)
class Layer:
    """一塊要疊上去的圖:顏色(已乘透明度)、透明度、影子"""
    def __init__(s, rgba, shadow=(.66, .62), big=26):
        a = np.asarray(rgba, np.float32)
        al = a[..., 3:] / 255
        s.c, s.a = a[..., :3] * al, al
        m = rgba.getchannel('A')
        b = [np.asarray(m.filter(ImageFilter.GaussianBlur(r)), np.float32)[..., None] / 255 for r in (big, 5)]
        s.s = 1 - (1 - np.clip(b[0] * 1.8, 0, 1) * shadow[0]) * (1 - np.clip(b[1] * 1.6, 0, 1) * shadow[1])
        s.h, s.w = a.shape[:2]
    def put(s, fr, x, y, k=1.0, rev=None):
        y0, x0, y1, x1 = max(0, y), max(0, x), min(H, y + s.h), min(W, x + s.w)
        if y1 <= y0 or x1 <= x0 or k <= 0:
            return
        q = (slice(y0 - y, y1 - y), slice(x0 - x, x1 - x))
        r = k if rev is None else (rev * k)[q[0]]
        b = fr[y0:y1, x0:x1]
        b *= 1 - s.s[q] * r
        b *= 1 - s.a[q] * r
        b += s.c[q] * r
PAD = 84
def caption(main, sub, size, seal=False):
    """直排:主字在右邊、小字在左邊;seal 是朱印(地區名)"""
    f, step = font('NotoSerifTC-VF.ttf', size, 900), int(size * 1.13)
    n = len(main)
    ss = 48
    g, st2 = font('NotoSansTC-VF.ttf', ss, 700), int(ss * 1.28)
    side = 0
    if sub:
        side = 88 if seal else 84
    h = 2 * PAD + max(step * n, st2 * len(sub) + 40)
    w = 2 * PAD + size + side
    im = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    cx = w - PAD - size / 2
    for i, c in enumerate(main):
        d.text((cx, PAD + step * (i + .5)), c, font=f, fill=(255, 253, 248, 255), anchor='mm')
    if sub and seal:
        bw, bh = 72, st2 * len(sub) + 28
        x0, y0 = PAD - 4, PAD + step * n - bh - int(size * .06)
        d.rounded_rectangle([x0, y0, x0 + bw, y0 + bh], 9, fill=RED + (255,))
        q = font('NotoSerifTC-VF.ttf', ss, 900)
        for i, c in enumerate(sub):
            d.text((x0 + bw / 2 + .5, y0 + 14 + st2 * (i + .5)), c, font=q, fill=(255, 250, 244, 255), anchor='mm')
    elif sub:
        x0, y0 = PAD + ss / 2, PAD + int(size * .10)
        for i, c in enumerate(sub):
            d.text((x0, y0 + st2 * (i + .5)), c, font=g, fill=(255, 253, 248, 250), anchor='mm')
        lx = PAD + ss + 15
        d.rectangle([lx, y0 + 4, lx + 4, y0 + st2 * len(sub) - 4], fill=RED + (255,))
    return Layer(im), step

# (開始, 結束, 主字, 小字, 左右, 大小, 朱印)
CAP = [
    (1.5, 3.80, '天亮了', '', 'R', 112, 0),
    (4.6, 7.75, '今天想做什麼?', '', 'L', 92, 0),
    (8.3, 11.8, '種一塊田', '三十二種作物', 'L', 104, 0),
    (12.3, 15.8, '養一群夥伴', '十三種動物', 'L', 104, 0),
    (16.3, 19.75, '蓋一座塔', '五種建築藍圖', 'R', 104, 0),
    (20.0, 21.95, '春夏秋冬', '', 'R', 128, 0),
    (22.15, 23.88, '或是飛出去', '六級翅膀', 'L', 104, 0),
    (24.08, 25.92, '森林', '', 'L', 136, 0), (26.08, 27.92, '砂丘', '', 'L', 136, 0),
    (28.08, 29.92, '雪山', '', 'R', 136, 0), (30.08, 31.92, '火山', '', 'R', 136, 0),
    (32.4, 34.85, '太陽下山以後', '', 'L', 100, 0),
    (35.5, 37.86, '妖怪就醒了', '', 'R', 108, 0),
    (38.08, 39.90, '武士', '旋風斬', 'R', 132, 0),
    (42.04, 42.95, '弓手', '箭雨', 'R', 132, 0), (43.04, 43.95, '陰陽師', '流星', 'L', 124, 0),
    (44.04, 45.90, '式神使', '召喚小龍', 'L', 124, 0),
    (46.02, 46.97, '大唐傘', '草原', 'R', 148, 1), (47.02, 47.97, '大天狗', '森林', 'R', 148, 1),
    (48.02, 48.97, '土蜘蛛', '砂丘', 'R', 148, 1), (49.02, 49.97, '雪女', '雪山', 'R', 148, 1),
    (50.02, 51.40, '輪入道', '火山', 'L', 148, 1),
    (52.45, 55.80, '找朋友一起來', '最多八人連線', 'L', 100, 0),
]

# ---------- 標題 ----------
def title_layers():
    f = font('NotoSansTC-VF.ttf', 118, 900)
    w, h, gap = 900, 260, 150
    def row(stroke, col):
        im = Image.new('RGBA', (w, h), col[:3] + (0,))
        d = ImageDraw.Draw(im)
        for i, c in enumerate('櫻與妖怪'):
            d.text((w / 2 + (i - 1.5) * gap, h / 2), c, font=f, fill=col, anchor='mm', stroke_width=stroke, stroke_fill=col)
        return im
    base = row(15, (86, 16, 14, 255))
    base.alpha_composite(row(0, (255, 250, 240, 255)))
    return Layer(base, (.42, .30), 18)
# 花瓣:跟遊戲一樣的方塊點陣,只出現在標題卡
PETAL = ['.XX..XX.', 'XXXXXXXX', 'XXXooXXX', 'XXXooXXX', '.XXooXX.', '.XXXXXX.', '..XXXX..', '...XX...']
def petals():
    out = []
    for a, b in (((255, 205, 224), (240, 150, 188)), ((250, 184, 210), (228, 128, 172)), ((255, 226, 238), (246, 176, 205))):
        im = Image.new('RGBA', (8, 8), a + (0,))
        for y, r in enumerate(PETAL):
            for x, c in enumerate(r):
                if c != '.':
                    im.putpixel((x, y), (a if c == 'X' else b) + (255,))
        out.append(im.resize((128, 128), Image.NEAREST))
    rg = np.random.default_rng(11)
    P = []
    for i in range(30):
        P.append(dict(x=rg.uniform(-500, W), y=rg.uniform(-900, H * .75), vx=rg.uniform(90, 190), vy=rg.uniform(80, 150), s=rg.uniform(.15, .36), p=rg.uniform(0, 6.28), w=rg.uniform(60, 150), k=int(rg.integers(0, 3))))
    return out, P

def compose(seg):
    """做第幾段:疊字幕、標題、淡入淡出,存成無損的 seg*.mkv"""
    caps = [(a, b, *caption(m, s, z, bool(q)), side, m) for a, b, m, s, side, z, q in CAP]
    ttl = title_layers()
    spr, pet = petals()
    rg = np.random.default_rng(1)
    noise = [(rg.random((H, W, 1), np.float32) + rg.random((H, W, 1), np.float32) - 1) * .75 for _ in range(6)]
    k0, k1 = SEG[seg]
    vf = 'scale=in_range=pc:out_range=tv:out_color_matrix=bt709:flags=accurate_rnd+full_chroma_int,format=yuv420p'
    cmd = ['ffmpeg', '-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', f'{W}x{H}', '-r', str(F), '-i', '-']
    cmd += ['-vf', vf, '-c:v', 'libx264', '-preset', 'ultrafast', '-qp', '0', '-threads', '2', f'{WORK}/seg{seg}.mkv']
    enc = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    for s, dur in EDIT:
        if not k0 <= START[s] < k1:
            continue
        n = int(round(START[s] * F))
        want = int(round(dur * F))
        p = subprocess.Popen(['ffmpeg', '-v', 'error', '-i', f'{WORK}/final/{s}.mkv', '-vf', 'scale=in_color_matrix=bt709:in_range=tv:out_range=pc:flags=accurate_rnd+full_chroma_int', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'], stdout=subprocess.PIPE)
        last, L, miss = None, lut(GAMMA[s]) if s in GAMMA else None, 0
        for _ in range(want):
            b = p.stdout.read(W * H * 3)
            if len(b) == W * H * 3:
                last = b
            else:
                miss += 1
            raw = np.frombuffer(last, np.uint8).reshape(H, W, 3)
            fr = L[raw] if L is not None else raw.astype(np.float32)
            t = n / F
            for t0, t1, lay, step, side, mn in caps:
                if not t0 <= t < t1:
                    continue
                short = t1 - t0 < 1.5
                yy = np.arange(lay.h, dtype=np.float32)[:, None, None]
                if mn == '春夏秋冬':                       # 一季一個字,跟著畫面換
                    q = (t - t0 + 1e-4) / .5
                    pos, fe = PAD + step * (int(q) + smooth((q % 1) * 3.2)), 22
                    rev = np.clip((pos - yy) / fe, 0, 1)
                    if q >= 4:
                        rev = np.ones_like(yy)
                else:                                      # 由上往下寫出來
                    pos, fe = (lay.h + 110) * smooth((t - t0) / (.17 if short else .5)), 110
                    rev = np.clip((pos - yy) / fe, 0, 1)
                k = smooth((t1 - t) / (.07 if short else .2))
                x = 70 if side == 'L' else W - 70 - lay.w
                lay.put(fr, x, (H - lay.h) // 2, k, rev)
            if t >= TITLE:
                u = t - TITLE
                for q in pet:
                    x, y = q['x'] + q['vx'] * u + 24 * math.sin(u * 1.9 + q['p']), q['y'] + q['vy'] * u * 1.2
                    if not (-70 < x < W + 10 and -70 < y < H + 10):
                        continue
                    z = int(128 * q['s'])
                    tilt = .40 + .60 * abs(math.cos(u * 2.1 + q['p']))
                    im = spr[q['k']].resize((z, max(6, int(z * tilt))), Image.BILINEAR).rotate(math.degrees(q['p']) + q['w'] * u, resample=Image.BICUBIC, expand=True)
                    a = np.asarray(im, np.float32)
                    xi, yi = int(x), int(y)
                    y0, x0, y1, x1 = max(0, yi), max(0, xi), min(H, yi + a.shape[0]), min(W, xi + a.shape[1])
                    if y1 <= y0 or x1 <= x0:
                        continue
                    a = a[y0 - yi:y1 - yi, x0 - xi:x1 - xi]
                    al = a[..., 3:] / 255 * .95 * smooth(u / .4)
                    b = fr[y0:y1, x0:x1]
                    b += (a[..., :3] - b) * al
                k = smooth(u / .2)
                ttl.put(fr, (W - ttl.w) // 2, TITLE_Y - ttl.h // 2 - int(18 * (1 - k)), k)
            # 開場從黑淡入、結尾淡出;第一下大鼓前黑 4 格
            g = smooth(t / 1.4) if t < 1.4 else smooth((59.93 - t) / .95) if t > 58.98 else 0 if 37.93 <= t < 38 else 1
            if g < 1:
                fr *= np.float32(g)
            # 白閃:開打、日出、標題排好
            fl = max(.80 * (1 - (t - 38) / .22) ** 2 if 38 <= t < 38.22 else 0, .9 * (1 - (t - 52) / .6) ** 2 if 52 <= t < 52.6 else 0, .5 * (1 - (t - 57) / .2) ** 2 if 57 <= t < 57.2 else 0)
            if fl > 0:
                fr += (255 - fr) * np.float32(fl)
            if L is not None or g < 1:
                fr += noise[n % 6]                         # 提亮過的暗部加一點點雜訊,天空才不會一階一階
            u8 = np.clip(fr + .5, 0, 255).astype(np.uint8)
            if n == int(THUMB * F):
                Image.fromarray(u8).save(WORK + '/thumbnail.png', optimize=True)
            enc.stdin.write(u8.tobytes())
            n += 1
        p.stdout.close()
        p.wait()
        if miss:
            print('少了', miss, '格', s)
    enc.stdin.close()
    if enc.wait():
        sys.exit('編碼失敗')

def encode(draft):
    """四段接起來、配上聲音。商店規格:H.264 High、2 個 B 格、封閉 GOP 30、50 Mbps、4:2:0、moov 在前面、沒有 edit list"""
    with open(WORK + '/segs.txt', 'w') as f:
        f.writelines(f"file 'seg{i}.mkv'\n" for i in range(len(SEG)))
    cmd = ['ffmpeg', '-v', 'error', '-y', '-f', 'concat', '-safe', '0', '-i', WORK + '/segs.txt', '-i', WORK + '/mix.wav']
    if draft:
        out = WORK + '/preview.mp4'
        cmd += ['-vf', 'scale=960:540', '-c:v', 'libx264', '-preset', 'veryfast', '-crf', '17', '-c:a', 'aac', '-t', '60', out]
    else:
        # 沒有 edit list,聲音要自己對時:影片因為 B 格晚 1 格(800 個取樣),AAC 開頭多 1024 個取樣,所以聲音剪掉最前面 224 個;
        # 時間戳再往後推 224,兩條軌的第一個封包才會從同一刻開始(不然第一格會比較長)。長度剪在 2810 個 AAC 框,不會超過 60 秒
        skip, n = 224, 2810 * 1024
        out = WORK + '/trailer.mp4'
        cmd += ['-af', f'atrim=start_sample={skip},asetpts=N/SR/TB,apad=whole_len={n},atrim=end_sample={n},asetpts=N/SR/TB+{skip}',
                '-vf', 'setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709', '-r', '60', '-frames:v', str(NF),
                '-c:v', 'libx264', '-preset', 'slow', '-profile:v', 'high', '-level', '4.2', '-pix_fmt', 'yuv420p',
                '-b:v', '50M', '-maxrate', '62M', '-bufsize', '78M', '-bf', '2', '-g', '30', '-keyint_min', '30',
                '-x264-params', 'b-adapt=0:b-pyramid=none:open-gop=0:scenecut=0:cabac=1:force-cfr=1',
                '-color_range', 'tv', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709',
                '-c:a', 'aac', '-profile:a', 'aac_low', '-b:a', '384k', '-ar', '48000', '-ac', '2',
                '-movflags', '+faststart', '-use_editlist', '0', '-metadata', 'title=VOXEL 櫻與妖怪', out]
    subprocess.run(cmd, check=True)
    print('寫好', out)

if __name__ == '__main__':
    if sys.argv[1:2] == ['seg']:
        compose(int(sys.argv[2]))
    else:
        need('shots', *[f'final/{s}.mkv' for s in START])
        need('mix', 'mix.wav')
        ps = [subprocess.Popen([sys.executable, __file__, 'seg', str(i)]) for i in range(len(SEG))]
        if any([p.wait() for p in ps]):
            sys.exit('有一段失敗')
        encode(sys.argv[1:2] == ['draft'])
