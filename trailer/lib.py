"""共用的東西:資料夾、剪接順序、寫鏡頭腳本、開錄影程式。"""
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__)).replace('\\', '/')
ROOT = os.path.dirname(HERE)  # 專案資料夾
# 素材和暫存檔都放這裡(git 不管 target/)。想放別的地方就設環境變數 TRAILER_WORK
WORK = os.environ.get('TRAILER_WORK', ROOT + '/target/trailer').replace('\\', '/')
EXE = WORK + '/voxel-trailer.exe'


def need(step, *files):
    """少了前面的步驟做的檔案就停下來,說要先執行哪一步"""
    gone = [f for f in files if not os.path.exists(f'{WORK}/{f}')]
    if gone:
        more = f' 等 {len(gone)} 個檔' if len(gone) > 1 else ''
        sys.exit(f'{WORK} 裡沒有 {gone[0]}{more},先執行:py trailer/make.py {step}')



# 剪接順序:(鏡頭, 幾秒)。音樂是 120 BPM,一拍 0.5 秒,切點都要落在拍子上,加起來 60 秒
EDIT = [
    ('s01', 4), ('s02', 4), ('s03', 4), ('s04', 4), ('s05', 6),  # 天亮、過日子
    ('s06', 2), ('s07', 2), ('s08', 2), ('s09', 2), ('s10', 2),  # 飛
    ('s11', 3), ('s12a', 1), ('s12b', .5), ('s12c', .5), ('s12d', .5), ('s12e', .5),  # 天黑、妖怪
    ('s13', 2), ('s14', 2), ('s15', 1), ('s16', 1), ('s17', 2),  # 職業
    ('s18a', 1), ('s18b', 1), ('s18c', 1), ('s18d', 1), ('s19', 2),  # Boss
    ('s20a', 2), ('s20b', 2), ('s21', 4),  # 朋友、標題
]
START = {}  # 每個鏡頭從第幾秒開始
_t = 0.0
for _n, _d in EDIT:
    START[_n] = _t
    _t += _d

# 方塊編號
AIR, SAND, DIRT, WOOD, LEAF, TORCH, STONE, GRASS, FARM_W, WATER, TALL, PLANK, LACQ, LANTERN, TOURO = \
    0, 1, 2, 3, 4, 6, 7, 11, 13, 16, 17, 21, 31, 34, 35

# ---------- 鏡頭腳本 ----------
SHOTS = {}
BASE = ['creative on', 'npcclear', 'fly on', 'day 1', 'wx 0', 'self off', 'bars off', 'hud off']


class Script:
    """s('指令', …):開錄前照順序做。s.at(秒, '指令'):錄到那一刻才做。s.cam(…):鏡頭路線。"""

    def __init__(self):
        self.lines = list(BASE)

    def __call__(self, *cmds):
        self.lines += cmds

    def at(self, t, cmd):
        self.lines.append(f'@{t:.4f} {cmd}')

    def cam(self, *keys, mode='free', ease=None):
        """每個點是 (秒, 鏡頭位置, 看哪裡, 視角, 側傾);後兩個可以不寫"""
        self.lines.append('cammode ' + mode)
        if ease:
            self.lines.append('ease ' + ease)
        for k in keys:
            t, pos, look = k[:3]
            fov = k[3] if len(k) > 3 else 45
            roll = k[4] if len(k) > 4 else 0
            p = ' '.join(f'{v:.3f}' for v in (*pos, *look))
            self.lines.append(f'cam {t:.3f} {p} {fov:.2f} {roll:.2f}')


def shot(name, dur, pre=0.5):
    """登記一個鏡頭:錄 dur 秒,開錄前先空跑 pre 秒(讓動作先動起來)"""
    def deco(fn):
        SHOTS[name] = (dur, pre, fn)
        return fn
    return deco


def write_script(name, text):
    os.makedirs(WORK + '/scripts', exist_ok=True)
    p = f'{WORK}/scripts/{name}.txt'
    with open(p, 'w', encoding='utf-8', newline='\n') as f:
        f.write(text)
    return p


def shot_script(name):
    dur, pre, fn = SHOTS[name]
    s = Script()
    fn(s)
    s(f'rec {name} {dur} {pre}')
    return write_script(name, '\n'.join(s.lines) + '\n')


# ---------- 錄影 ----------
def run_game(script, out, ss, w, h):
    """跑一次錄影程式(最低優先權)。存檔寫在用完就丟的資料夾,不會碰到你的世界"""
    need('build', 'voxel-trailer.exe')
    os.makedirs(out, exist_ok=True)
    cwd = tempfile.mkdtemp(prefix='run-', dir=WORK)
    env = dict(os.environ, BEVY_ASSET_ROOT=WORK + '/game', RUST_LOG='warn', TRAILER=script, TRAILER_OUT=out,
               TRAILER_SS=str(ss), TRAILER_W=str(w), TRAILER_H=str(h))
    r = subprocess.run([EXE], cwd=cwd, env=env, capture_output=True, creationflags=subprocess.IDLE_PRIORITY_CLASS)
    shutil.rmtree(cwd, ignore_errors=True)
    log = (r.stdout + r.stderr).decode('utf-8', 'replace')
    if r.returncode:
        sys.exit(f'錄影程式出錯({script}):\n{log[-3000:]}')
    return '\n'.join(x for x in log.splitlines() if x.startswith('[trailer]'))


def sheet(name, out, cols=4, rows=2, w=480):
    """把一個鏡頭平均挑 8 格排成一張圖,方便看"""
    n, frames = cols * rows, int(SHOTS[name][0] * 60)
    pick = '+'.join(f'eq(n,{min(frames - 1, int((i + .5) * frames / n))})' for i in range(n))
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-i', f'{out}/{name}.mkv', '-vf', f"select='{pick}',scale={w}:-2,tile={cols}x{rows}",
                    '-frames:v', '1', '-q:v', '3', f'{out}/{name}.jpg'])


def record(mode, names):
    """draft:960x540 試拍,放 draft/。final:用兩倍大小畫再縮成 1920x1080,放 final/"""
    unknown = [n for n in names if n not in SHOTS]
    if unknown:
        sys.exit(f'沒有這些鏡頭:{" ".join(unknown)}')
    out = f'{WORK}/{mode}'
    ss, w, h, jobs = (1, 960, 540, 3) if mode == 'draft' else (2, 1920, 1080, 2)
    scripts = [shot_script(n) for n in names]
    with ThreadPoolExecutor(jobs) as ex:
        for n, log in zip(names, ex.map(lambda p: run_game(p, out, ss, w, h), scripts)):
            print(log, flush=True)
            sheet(n, out)
