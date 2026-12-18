# 商店版(MSIX)

把遊戲包成 MSIX,上架 Microsoft Store。做法照[毛球貓](https://github.com/chyhhwen/Yarncat)那一份。商店審核通過後會幫 MSIX 簽章,從商店安裝的人不會被 SmartScreen、智慧型應用程式控制擋下來。

| 檔案 | 做什麼 |
| --- | --- |
| `AppxManifest.xml` | 套件資訊:名稱、發行者、權限、圖示。版本號和 exe 檔名由 `build.ps1` 填 |
| `build.ps1` | 編正式版,從 `icon.png` 產生各種尺寸的圖示,建 `resources.pri`,用 `makeappx` 打包 |
| `icon.png` | 圖示,遊戲裡石燈籠的圖放大 8 倍(512×512),頂端半透明的珠子補成不透明。要換就放一張邊長 400 以上的正方形 PNG |

## 產生 .msix

兩種方法,跑的是同一支 `build.ps1`。

### 用 GitHub Actions

推一個 `v` 開頭的標籤就會自動打包(`.github/workflows/msix.yml`):

```
git tag v1.0.0
git push origin v1.0.0
```

也可以不用標籤:在 GitHub 的「Actions」頁選左邊的「打包 MSIX」,按「Run workflow」。

跑完後在那次執行的頁面最下面「Artifacts」下載 `msix`(要登入 GitHub)。套件的版本號看 `Cargo.toml`,不看標籤。

第一次 Bevy 要整個重編,會很久。在 `main` 手動跑過一次之後,編好的 Bevy 會留著,之後的就快很多;超過 7 天沒用到會被 GitHub 清掉。

### 在自己電腦

要有 Rust 和 Windows SDK。在專案資料夾執行,產出在 `target\msix`:

```
powershell -ExecutionPolicy Bypass -File msix\build.ps1
```

它會先編一份正式版,跟平常 `cargo run` 的分開放,所以第一次也要等一陣子。

### 產出

- `VOXEL_x.x.x.0_x64.msix`:上傳到 Partner Center。沒有簽章,點兩下裝不起來(見「在自己電腦測試」)
- `test` 資料夾:在自己電腦測試用

還不能送審的原因(Partner Center 的值還沒填、版本號是 0 開頭)會印黃色警告。在 GitHub Actions 上,警告顯示在那次執行的頁面最上面。

## 送審前要改的

### Partner Center 給的值

先在 Partner Center 保留遊戲的名稱,再把「Product management」→「Product identity」頁的值抄進 `AppxManifest.xml`。這是商店指定的,大小寫、空格都要一樣:

| Product identity 頁 | AppxManifest.xml | 現在 |
| --- | --- | --- |
| `Package/Identity/Name` | `<Identity Name="…">` | **還沒填**(`chyhhwen.FILL-IN`) |
| `Package/Identity/Publisher` | `<Identity Publisher="CN=…">` | 抄毛球貓的,用同一個帳號上架就不用改 |
| `Package/Properties/PublisherDisplayName` | `<PublisherDisplayName>` | 同上 |

兩個 `DisplayName`(`<DisplayName>` 和 `uap:VisualElements` 的)要跟保留的名稱一樣,不然上傳時會被拒。現在寫的是「VOXEL」,保留到別的名字就把這兩個地方一起改。

### 版本號

自動用 `Cargo.toml` 的版本,後面補一個 `.0`(1.0.0 → 1.0.0.0)。商店的規定:

- 第一段不能是 0:現在是 0.1.0,要升到 1.0.0 以上才能送審
- 第四段要是 0,留給商店用
- 要比上一次送審的高,已經安裝的人才會收到更新

## 在自己電腦測試

只想看跑不跑得起來,點兩下 `target\msix\test` 裡的 `voxel-desktop.exe` 就可以。要連圖示、開始功能表、安裝和移除一起測:

1. 按 Win + R,輸入 `ms-settings:developers`,打開「開發人員模式」(要系統管理員權限)。
2. 在 `target\msix\test` 資料夾裡按右鍵「在終端機中開啟」,執行:
   ```
   Add-AppxPackage -Register "$PWD\AppxManifest.xml"
   ```
   出現 0x80073CFF 表示開發人員模式還沒打開。
3. 從開始功能表打開 VOXEL。它直接執行 `test` 資料夾裡的檔案,測完之前不要刪掉資料夾。重新打包前先關掉遊戲。

不要直接點兩下 .msix:它沒有簽章,Windows 會說「無法驗證此應用程式套件的發行者憑證」,這是正常的。測試版也沒有簽章,開著「智慧型應用程式控制」的電腦可能會擋下來;商店版有簽章,不會。

移除:「設定」→「應用程式」→「已安裝的應用程式」→ VOXEL →「解除安裝」。填好 Partner Center 的 `Name` 之後算是另一個 app,之前裝的測試版要自己移除。

## 存檔

裝起來的版本存檔在 `C:\Users\你\Saved Games\VOXEL\saves`,解除安裝也會留著。執行檔旁邊有 `AppxManifest.xml` 就會換到那裡(`src/storage/savegame.rs` 的 `use_data_dir`),平常 `cargo run` 照舊存在專案的 `saves`。

不放 AppData,是因為 Windows 會把它導到套件自己的資料夾,解除安裝就一起刪掉。

想接著玩 `cargo run` 的世界:關掉遊戲,把專案的 `saves` 資料夾整個複製到 `Saved Games\VOXEL`。

## 送審要填的文字

上傳 .msix 之後 Partner Center 會多問幾件事,下面的可以直接貼。

**runFullTrust 的理由**(Submission options 頁):

```
Win32 game written in Rust with the Bevy engine, packaged as MSIX, not UWP. Full trust is needed to run the native desktop executable, which renders with Direct3D 12 or Vulkan, captures the mouse for first-person control, and saves worlds to the user's Saved Games\VOXEL folder so they are kept after uninstalling.
```

**Notes for certification**(「Additional Testing Information」頁):

```
VOXEL is a first-person voxel game. The interface is in Traditional Chinese. There is no account or sign-in. The game opens on a title screen: choose "進入遊戲" (or press Enter) to start, or "離開遊戲" to quit. If nearby terrain is still loading, a progress bar is shown and the game starts by itself when it is done. The first time, the game asks the player to pick one of four jobs.

Controls: the mouse is captured while playing; if it is free, click the window to capture it again. WASD to move, mouse to look, Space to jump, left-click to mine or attack, right-click or E to place, use or talk, I or Tab for the bag, Esc to release the mouse and open the menu (settings, achievements, multiplayer). "存檔並離開" in the settings page saves and quits.

Multiplayer is optional and needs two computers. In the Esc menu open "連線" and choose "開房間"; the game copies an invite code to the clipboard, which the player sends to a friend outside the game. The friend chooses "貼上邀請碼" and sends back the reply code. There are no public rooms and no matchmaking. The game uses the network only for this: it asks a public STUN server (stun.l.google.com) for this computer's public address, then connects directly to the friend's computer. Players in the same room can send each other text chat.

Worlds are saved in Saved Games\VOXEL and are kept after uninstalling.
```

**隱私權政策**(選「Provide privacy policy text」直接貼。這份只存在 Partner Center,連線或存檔的做法改了,兩邊要一起改。最後的回報連結,repo 要是公開的別人才打得開):

```
VOXEL 隱私權政策

VOXEL 不會把任何個人資料傳給開發者。遊戲沒有帳號、統計、廣告或自動更新功能。

・一個人玩的時候,遊戲不會連上網路。
・只有你開房間、產生邀請碼或貼上朋友的邀請碼時,遊戲才會連網:先向 Google 的公開 STUN 伺服器(stun.l.google.com)詢問這台電腦對外的網路位址,再跟朋友的電腦直接連線。Google 會看到你的網路位址,依照 Google 的隱私權政策處理。
・邀請碼和回覆碼裡有你在遊戲裡的名字,以及這台電腦在區域網路和對外的網路位址,朋友的電腦要靠它連上你。請只傳給你信任的人。
・連線時,同一個房間的人會互相傳送遊戲內容(名字、角色的樣子和動作、聊天、房主的世界)。內容加密,在玩家的電腦之間直接傳送,不經過開發者的伺服器。
・只有你按「貼上邀請碼」或「貼上回覆碼」時,遊戲才會讀取剪貼簿。
・世界、設定和你的名字只存在你的電腦上(Saved Games\VOXEL)。解除安裝後會留著,不要的話可以自己刪掉那個資料夾。
・從 Microsoft Store 下載、更新遊戲的過程,由微軟依照微軟隱私權聲明處理。

有問題請到 https://github.com/chyhhwen/voxel-Bevy/issues 回報。
最後更新:2026 年 12 月 18 日

VOXEL Privacy Policy

VOXEL does not send any personal information to the developer. The game has no accounts, analytics, ads, or automatic updates of its own.

- When you play alone, the game does not use the network.
- The game goes online only when you open a room, create an invite code, or paste a friend's invite code. It asks a public STUN server run by Google (stun.l.google.com) for this computer's public network address, then connects directly to your friend's computer. Google can see your network address and handles it under the Google Privacy Policy.
- Invite and reply codes contain your in-game name and this computer's local and public network addresses, which your friend's computer needs to reach you. Share them only with people you trust.
- While connected, players in the same room exchange game data (names, character appearance and movement, chat, and the host's world). It is encrypted and sent directly between the players' computers, not through any server run by the developer.
- The game reads the clipboard only when you press the "貼上邀請碼" (paste invite code) or "貼上回覆碼" (paste reply code) button.
- Worlds, settings, and your in-game name are stored only on your computer (Saved Games\VOXEL). They are kept after uninstalling; you can delete that folder yourself.
- Downloading and updating the game through the Microsoft Store is handled by Microsoft under the Microsoft Privacy Statement.

Questions: https://github.com/chyhhwen/voxel-Bevy/issues
Last updated: December 18, 2026
```

商店頁另外要準備:

- 至少一張 1366×768 以上的 PNG 截圖。`screenshots/` 裡的是 1280×720,不夠大,把遊戲視窗放到最大再截
- 年齡分級問卷:有打怪,連線時同一個房間的人可以打字聊天、看得到對方取的名字
- 介紹文字
- 商店用的圖(選填):毛球貓的在它的 `src-tauri/msix/store/`,這裡還沒做。不給的話商店會拿套件裡的圖示放大

## 改程式時要注意

- 開遊戲才讀的檔案,只包了 `assets/fonts` 和 `assets/shaders`(圖和鋼琴錄音已經編進 exe)。以後多了別的,`build.ps1` 也要加,不然裝起來的版本會找不到。
- 程式的資料夾裝起來之後不能寫。要存東西就照現在的寫法用 `saves/…`,會自動存到 Saved Games。
