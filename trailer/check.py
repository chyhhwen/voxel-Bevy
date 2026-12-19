"""照微軟商店的規格檢查編碼好的預告片,順便對聲音和畫面。有問題的前面是 !!,全部過了結束碼才是 0。
    py trailer/check.py [影片]        不寫就是 target/trailer/trailer.mp4
規格:https://learn.microsoft.com/windows/apps/publish/publish-your-app/msix/screenshots-and-images
"""
import json
import os
import re
import struct
import subprocess
import sys

import numpy as np
from PIL import Image

from cut import NF, THUMB
from lib import WORK, need

bad = 0


def ok(name, good, val=''):
    global bad
    bad += not good
    print('OK ' if good else '!! ', name, val, flush=True)


def run(*a, **kw):
    return subprocess.run(a, capture_output=True, **kw)


def rows(f, what):
    """ffprobe 逐格(逐封包)的資料"""
    out = run('ffprobe', '-v', 'error', '-select_streams', 'v:0', '-show_entries', what, '-of', 'compact=p=0', f).stdout.decode()
    return [dict(x.split('=', 1) for x in r.split('|') if '=' in x) for r in out.split()]


def container(f):
    size, off, top, moov = os.path.getsize(f), 0, [], b''
    with open(f, 'rb') as h:
        while off < size:
            h.seek(off)
            b = h.read(16)
            n, kind = struct.unpack('>I4s', b[:8])
            if n == 1:
                n = struct.unpack('>Q', b[8:])[0]
            elif n == 0:
                n = size - off
            top.append(kind.decode('latin1'))
            if kind == b'moov':
                h.seek(off)
                moov = h.read(n)
            off += n
    ok('moov 在 mdat 前面', top.index('moov') < top.index('mdat'), top)
    ok('沒有 edit list', b'elst' not in moov and b'edts' not in moov)
    ok('小於 2 GB', size < 2e9, f'{size / 1e6:.1f} MB')


def streams(f):
    j = json.loads(run('ffprobe', '-v', 'error', '-count_packets', '-show_streams', '-show_format', '-of', 'json', f).stdout)
    v = next(s for s in j['streams'] if s['codec_type'] == 'video')
    a = next(s for s in j['streams'] if s['codec_type'] == 'audio')
    def same(name, s, **want):
        got = {k: s.get(k) for k in want}
        ok(name, got == want, ' '.join(str(x) for x in got.values()))
    same('影片格式', v, codec_name='h264', profile='High', width=1920, height=1080, pix_fmt='yuv420p', avg_frame_rate='60/1', field_order='progressive')
    same('顏色標記', v, color_range='tv', color_space='bt709', color_transfer='bt709', color_primaries='bt709')
    same('聲音格式', a, codec_name='aac', profile='LC', sample_rate='48000', channels=2)
    ok('格數', v['nb_read_packets'] == str(NF), v['nb_read_packets'])
    ok('60 秒以內', float(j['format']['duration']) <= 60, j['format']['duration'])
    ok('影片位元率', 45e6 < int(v['bit_rate']) < 62e6, f"{int(v['bit_rate']) / 1e6:.1f} Mbps")


def frames(f):
    """回傳第一格的時間(沒有 edit list,所以不是 0)"""
    p = rows(f, 'packet=pts,dts,flags')
    pts, dts = (np.array([int(x[k]) for x in p]) for k in ('pts', 'dts'))
    ok('每一格一樣長', len(set(np.diff(np.sort(pts)))) == 1 and len(set(np.diff(dts))) == 1)
    ok('封閉 GOP', all((pts[i + 1:] > pts[i]).all() for i, x in enumerate(p) if 'K' in x['flags']))
    q = rows(f, 'frame=key_frame,pts_time,pict_type')
    kinds = ''.join(x['pict_type'] for x in q)
    ok('每 30 格一個關鍵格', [i for i, x in enumerate(q) if x['key_frame'] == '1'] == list(range(0, NF, 30)), kinds[:31])
    ok('連續 2 個 B 格', max(map(len, re.findall('B+', kinds))) == 2)
    return float(q[0]['pts_time'])


def sound(f, first):
    log = run('ffmpeg', '-hide_banner', '-nostats', '-i', f, '-vn', '-af', 'ebur128=peak=true', '-f', 'null', '-').stderr.decode('utf-8', 'replace')
    loud = float(re.findall(r'I:\s+(-?[\d.]+) LUFS', log)[-1])
    peak = float(re.findall(r'Peak:\s+(-?[\d.]+) dBFS', log)[-1])
    ok('響度', abs(loud + 16) < .3 and peak < -1, f'{loud} LUFS,真峰值 {peak} dBTP')
    got = np.frombuffer(run('ffmpeg', '-v', 'error', '-i', f, '-vn', '-f', 'f32le', '-ac', '2', '-ar', '48000', '-').stdout, np.float32)
    got, want = got.reshape(-1, 2).mean(1), np.load(WORK + '/mix.npy').mean(1).astype(np.float32)
    for t in (2.0, 37.9, 56.8):
        i = int(t * 48000)
        c = np.correlate(got[i - 3000:i + 51000], want[i:i + 48000], 'valid')
        late = (int(c.argmax()) - 3000) / 48000 - first
        ok(f'聲音對畫面({t} 秒)', abs(late) < .002, f'差 {late * 1000:+.2f} ms')


def picture(f, first):
    """成品的每一格跟剪好的無損畫面比;再找有沒有不該黑、不該停的地方"""
    run('ffmpeg', '-v', 'error', '-y', '-i', f, '-f', 'concat', '-safe', '0', '-i', 'segs.txt', '-lavfi',
        f'[0:v]settb=1/60,setpts=N[a];[1:v]settb=1/60,setpts=N,trim=end_frame={NF}[b];[a][b]ssim=stats_file=ssim.log', '-f', 'null', '-', cwd=WORK)
    with open(WORK + '/ssim.log') as h:
        s = np.array([float(re.search(r'All:([\d.]+)', x).group(1)) for x in h])
    ok('每一格都跟剪好的一樣', len(s) == NF and s.min() > .95, f'{len(s)} 格,SSIM 平均 {s.mean():.4f} 最低 {s.min():.4f}')
    raw = run('ffmpeg', '-v', 'error', '-ss', f'{THUMB + first - .004:.4f}', '-i', f, '-frames:v', '1', '-vf',
              'scale=in_color_matrix=bt709:in_range=tv:out_range=pc:flags=accurate_rnd+full_chroma_int', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-').stdout
    d = np.frombuffer(raw, np.uint8).reshape(1080, 1920, 3).astype(int) - np.asarray(Image.open(WORK + '/thumbnail.png').convert('RGB'), int)
    ok('顏色沒有跑掉', abs(d).mean() < 3 and abs(d.mean((0, 1))).max() < 1, f'平均差 {abs(d).mean():.2f}')
    g = run('ffmpeg', '-v', 'error', '-f', 'concat', '-safe', '0', '-i', 'segs.txt', '-vf', 'scale=320:180:flags=area', '-fps_mode', 'passthrough',
            '-f', 'rawvideo', '-pix_fmt', 'gray', '-', cwd=WORK).stdout
    g = np.frombuffer(g, np.uint8).reshape(-1, 180, 320).astype(np.float32)
    move = np.abs(np.diff(g, axis=0)).mean((1, 2))
    print('    全黑(秒):', spans(np.where(g.mean((1, 2)) < 2.5)[0]))
    print('    停格(秒):', spans([i + 1 for i in range(len(move)) if move[i] < .12 * np.median(move[max(0, i - 6):i + 7])]))


def spans(ix):
    out = []
    for i in ix:
        if out and i == out[-1][1] + 1:
            out[-1][1] = i
        else:
            out.append([i, i])
    return ' '.join(f'{a / 60:.2f}~{(b + 1) / 60:.2f}' for a, b in out) or '無'


if __name__ == '__main__':
    f = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else WORK + '/trailer.mp4').replace('\\', '/')
    need('cut', 'seg0.mkv', 'thumbnail.png')  # 檢查通過以後,make.py 會刪掉 seg*.mkv
    if not os.path.exists(f):
        sys.exit(f'沒有 {f}')
    container(f)
    streams(f)
    first = frames(f)
    sound(f, first)
    picture(f, first)
    print('全部都過' if not bad else f'有 {bad} 項有問題')
    sys.exit(bad > 0)
