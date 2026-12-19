"""做預告片。在專案資料夾執行:
    py trailer/make.py              從編譯到成品全部重做
    py trailer/make.py cut check    只做這幾步(例如只改了字幕)
"""
import glob
import os
import shutil
import subprocess
import sys

import patch
from lib import EXE, HERE, ROOT, WORK

STORE = ROOT + '/msix/store'


def sh(*cmd, **kw):
    """跑一個程式,優先權低一點,不搶你正在用的東西"""
    subprocess.run(cmd, check=True, creationflags=subprocess.BELOW_NORMAL_PRIORITY_CLASS, **kw)


def script(*a):
    sh(sys.executable, f'{HERE}/{a[0]}', *a[1:])


def build():
    """複製一份遊戲、加上錄影功能、編譯,再匯出遊戲的音效。相依套件跟遊戲共用,不用重編"""
    game = WORK + '/game'
    shutil.rmtree(game, ignore_errors=True)
    for d in ('src', 'assets', 'tests'):
        shutil.copytree(f'{ROOT}/{d}', f'{game}/{d}')
    for f in ('Cargo.toml', 'Cargo.lock'):
        shutil.copy2(f'{ROOT}/{f}', game)
    patch.apply(game)
    target = os.environ.get('CARGO_TARGET_DIR', ROOT + '/target')
    sh('cargo', 'build', '--target-dir', target, cwd=game)
    shutil.copy2(target + '/debug/voxel-trailer.exe', EXE)
    sh('cargo', 'test', '--target-dir', target, '--', '--ignored', 'sound_dump', cwd=game,
       env=dict(os.environ, VOXEL_SFX_OUT=WORK + '/sfx'))


def art():
    """4K 主視覺圖,直接換掉商店資料夾裡的"""
    script('shots.py', 'art')
    shutil.copy2(WORK + '/hero_art.png', STORE + '/hero-3840x2160.png')


def check():
    """全部過了才換掉商店資料夾裡的影片和縮圖,再刪掉剪接用的大暫存檔"""
    script('check.py')
    shutil.move(WORK + '/trailer.mp4', STORE + '/trailer.mp4')
    shutil.copy2(WORK + '/thumbnail.png', STORE + '/trailer-1920x1080.png')
    for f in glob.glob(WORK + '/seg*.mkv'):
        os.remove(f)
    print('成品放到', STORE)


STEPS = {
    'build': build,                         # 錄影程式和音效
    'shots': lambda: script('shots.py'),    # 29 個鏡頭
    'art': art,                             # 4K 主視覺圖
    'music': lambda: script('music.py'),    # 配樂
    'mix': lambda: script('mix.py'),        # 配樂加音效
    'cut': lambda: script('cut.py'),        # 剪接、字幕、編碼
    'check': check,                         # 照商店規格檢查,放到 msix/store
}

if __name__ == '__main__':
    todo = sys.argv[1:] or list(STEPS)
    wrong = [s for s in todo if s not in STEPS]
    if wrong:
        sys.exit(f'沒有這一步:{" ".join(wrong)}\n可以用的:{" ".join(STEPS)}')
    os.makedirs(WORK, exist_ok=True)
    for s in todo:
        print(f'== {s}', flush=True)
        try:
            STEPS[s]()
        except subprocess.CalledProcessError as e:
            sys.exit(f'{s} 這一步失敗(結束碼 {e.returncode})')
