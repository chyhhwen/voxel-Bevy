# 預告片

2026-12-24 起,要放上商店頁的改成另一支 39 秒的,見 [`msix/store/README.md`](../msix/store/README.md)。這裡是 12 月 19 日那支的做法。

商店頁的 60 秒預告片,整支由程式做出來:錄影程式開著遊戲,照腳本擺場景、走鏡頭,一格一格畫下來,再配樂、上字幕、編碼。

成品在 [`msix/store/`](../msix/store/):

| 檔案 | 是什麼 |
| --- | --- |
| `trailer.mp4` | 預告片,1080p、每秒 60 格、381 MB。GitHub 一個檔最多 100 MB,所以不進 git,只在做它的那台電腦上 |
| `trailer-1920x1080.png` | 預告片的縮圖 |
| `hero-3840x2160.png` | 商店頁最上面的大圖,沒有文字 |

## 重做

要有:

- Rust
- [Python 3](https://www.python.org/downloads/),裝好會有 `py` 指令
- `ffmpeg`(`winget install Gyan.FFmpeg`)
- Windows 11:字幕用它內建的 Noto 字型
- 獨立顯示卡:主視覺圖要先畫成 7680×4320 再縮小

在專案資料夾執行:

```
py -m pip install -r trailer/requirements.txt
py trailer/make.py
```

影片檢查全部通過,才會換掉 `msix/store/` 裡的成品。素材和暫存檔放在 `target/trailer/`,`cargo clean` 會一起清掉,重跑一次就有。

編譯用的是遊戲的 `target/`,Bevy 編過就不用再編;沒編過的話要先等十幾分鐘。

## 只改一部分

素材還在的話,不用全部重來:

| 想改 | 改哪裡 | 改完執行 |
| --- | --- | --- |
| 字幕 | `cut.py` 的 `CAP` | `py trailer/make.py cut check` |
| 標題 | `cut.py` 的 `title_layers`;方塊排的 VOXEL 在 `shots.py` 的 `s21` | 同上;改了方塊字要先錄 `s21` |
| 某個鏡頭 | `shots.py` | `py trailer/shots.py draft s14` 試拍,滿意了再 `py trailer/shots.py s14`,最後 `py trailer/make.py mix cut check` |
| 順序、每鏡幾秒 | `lib.py` 的 `EDIT` | 錄有改長度的鏡頭,再 `py trailer/make.py mix cut check` |
| 音量 | `mix.py` | `py trailer/make.py mix cut check` |
| 配樂 | `music.py` | `py trailer/make.py music mix cut check` |
| 主視覺圖 | `shots.py` 的 `HERO_ART` | `py trailer/make.py art` |

同一鏡重錄,粒子、怪物的小動作、翅膀拍到哪裡每次都有一點不同。錄完看一下 `target/trailer/final/` 裡同名的 `.jpg`(平均挑 8 格),不滿意就再錄一次。

正式編碼比較久,想先看一遍就執行 `py trailer/cut.py draft`,小片在 `target/trailer/preview.mp4`。

配樂固定 30 小節、120 BPM。`EDIT` 加起來要是 60 秒,切點要落在拍子上(0.5 秒的倍數)。字幕、白閃、標題(`cut.py`)和白天那幾段的音效(`mix.py`)是照現在的順序寫死的時間,順序改了要一起改。

## 遊戲改過以後

- 遊戲的 `src/` 裡沒有預告片的程式。`make.py build` 複製一份到 `target/trailer/game`,由 `patch.py` 加上 `recorder.rs` 和遊戲裡要接的地方。哪一段對不上,會停下來說是哪個檔,照新的程式改 `patch.py` 的那一條。
- 字幕寫了遊戲裡的數字和名字:32 種作物、13 種動物、5 種藍圖、6 級翅膀、最多 8 人,還有職業、招式、地區、Boss。這些改了,字幕也要改。
- 鏡頭是照地形的座標擺的。地形或村子改了,每一鏡都要重新看過。
- 怪物的位置、血量、什麼時候倒下都是腳本安排的,打擊才會落在拍子上;特效、傷害閃光、天空都是遊戲自己畫的。

## 檔案

| 檔案 | 做什麼 |
| --- | --- |
| `make.py` | 依序做每一步 |
| `patch.py`、`recorder.rs` | 在遊戲的複本上加錄影功能 |
| `lib.py` | 資料夾、剪接順序、開錄影程式 |
| `shots.py` | 29 個鏡頭和主視覺圖 |
| `music.py` | 配樂:遊戲的鋼琴錄音,加上程式合成的箏、太鼓、弦樂、尺八、鐘 |
| `mix.py` | 配樂加遊戲音效。打鬥的音效照錄影時遊戲發出聲音的時間放 |
| `cut.py` | 剪接、字幕、標題、編碼 |
| `check.py` | 照[商店的規格](https://learn.microsoft.com/windows/apps/publish/publish-your-app/msix/screenshots-and-images)檢查,也檢查聲音和畫面有沒有對齊 |
