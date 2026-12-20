# 商店版(MSIX)

把遊戲包成 MSIX,上架 Microsoft Store。做法照[毛球貓](https://github.com/chyhhwen/Yarncat)那一份。商店審核通過後會幫 MSIX 簽章,從商店安裝的人不會被 SmartScreen、智慧型應用程式控制擋下來。

| 檔案 | 做什麼 |
| --- | --- |
| `AppxManifest.xml` | 套件資訊:名稱、發行者、權限、圖示。版本號和 exe 檔名由 `build.ps1` 填 |
| `build.ps1` | 編正式版,從 `icon.png` 產生各種尺寸的圖示,建 `resources.pri`,用 `makeappx` 打包 |
| `store/` | 商店頁要填的文字、海報和截圖 |
| `RULES.md` | 連線守則,中文和英文(公開給玩家看的) |
| `icon.png` | 圖示,遊戲裡石燈籠的圖放大 8 倍(512×512),頂端半透明的珠子補成不透明。要換就放一張邊長 400 以上的正方形 PNG |

## 產生 .msix

兩種方法,跑的是同一支 `build.ps1`。

### 用 GitHub Actions

推一個 `v` 開頭的標籤就會自動打包(`.github/workflows/msix.yml`):

```
git tag v1.2.0
git push origin v1.2.0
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
| `Package/Identity/Name` | `<Identity Name="…">` | `chyhhwen.VOXEL` |
| `Package/Identity/Publisher` | `<Identity Publisher="CN=…">` | 已填,跟毛球貓同一個帳號 |
| `Package/Properties/PublisherDisplayName` | `<PublisherDisplayName>` | 已填(`chyhhwen`) |

兩個 `DisplayName`(`<DisplayName>` 和 `uap:VisualElements` 的)要跟保留的名稱一樣,不然上傳時會被拒。現在寫的是保留好的「VOXEL 櫻與妖怪」。以後改名,其他要一起改的地方見 [`store/README.md`](store/README.md)。

### 版本號

自動用 `Cargo.toml` 的版本,後面補一個 `.0`(1.2.0 → 1.2.0.0)。商店的規定:

- 第一段不能是 0(現在是 1.2.0)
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
3. 從開始功能表打開「VOXEL 櫻與妖怪」。它直接執行 `test` 資料夾裡的檔案,測完之前不要刪掉資料夾。重新打包前先關掉遊戲。

不要直接點兩下 .msix:它沒有簽章,Windows 會說「無法驗證此應用程式套件的發行者憑證」,這是正常的。測試版也沒有簽章,開著「智慧型應用程式控制」的電腦可能會擋下來;商店版有簽章,不會。

移除:「設定」→「應用程式」→「已安裝的應用程式」→「VOXEL 櫻與妖怪」→「解除安裝」。填好 Partner Center 的 `Name` 之後算是另一個 app,之前裝的測試版要自己移除。

## 存檔

裝起來的版本存檔在 `C:\Users\你\Saved Games\VOXEL\saves`,解除安裝也會留著。執行檔旁邊有 `AppxManifest.xml` 就會換到那裡(`src/storage/savegame.rs` 的 `use_data_dir`),平常 `cargo run` 照舊存在專案的 `saves`。

不放 AppData,是因為 Windows 會把它導到套件自己的資料夾,解除安裝就一起刪掉。

想接著玩 `cargo run` 的世界:關掉遊戲,把專案的 `saves` 資料夾整個複製到 `Saved Games\VOXEL`。

## 商店頁要填的文字和圖

全部在 [`store/README.md`](store/README.md),照 Partner Center 的頁面順序:保留名稱、價格、隱私權政策、年齡分級、介紹文字、截圖、runFullTrust 的理由、給審核人員的說明。海報和截圖也在那個資料夾。

商店規定:玩家看得到彼此打的字,遊戲裡和網路上就都要有守則,遊戲裡還要能檢舉。遊戲裡的在連線頁(`src/net/mp.rs` 的 `RULES` 和 `report`),網路上的是 [`RULES.md`](RULES.md),推到 GitHub 別人才看得到。兩邊要一起改。

## 改程式時要注意

- 開遊戲才讀的檔案,只包了 `assets/fonts` 和 `assets/shaders`(圖和鋼琴錄音已經編進 exe)。以後多了別的,`build.ps1` 也要加,不然裝起來的版本會找不到。
- 程式的資料夾裝起來之後不能寫。要存東西就照現在的寫法用 `saves/…`,會自動存到 Saved Games。
