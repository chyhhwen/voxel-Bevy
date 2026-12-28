# 上架時每一頁要填什麼

照 Partner Center 的頁面順序。要貼的文字都在灰色方塊裡,直接複製。套件怎麼產生、怎麼測試,見[上一層的 README](../README.md)。

## 1. 名稱

`VOXEL 櫻與妖怪` 已經保留了(單獨的 VOXEL 有人用了)。保留 3 個月,2027 年 3 月中以前要送審,不然會被收回。

Product identity 的三個值已經填進 `../AppxManifest.xml` 了(Name 是 `chyhhwen.VOXEL`)。

以後要改名,這些地方要一起改:

- `../AppxManifest.xml` 的兩個 `DisplayName`
- 遊戲的標題畫面(`src/gui/title.rs`)和視窗標題(`src/main.rs`)
- `../RULES.md` 的標題、這一頁的隱私權政策和 Notes for certification
- `poster-1440x2160.png`、`box-2160.png` 上的字
- 預告片片尾和縮圖上的標題(`voxel-trailer-epic` 要重做)

## 2. Pricing and availability

| 欄位 | 填什麼 |
| --- | --- |
| Markets | 建議先選台灣、香港、澳門:遊戲只有繁體中文。之後隨時可以多開 |
| Audience、Discoverability、Schedule | 不用改 |
| Base price | Free(要收費就改這裡) |

## 3. Properties

| 欄位 | 填什麼 |
| --- | --- |
| Category | Games;genre 最多三個:Action + adventure、Role playing、Simulation |
| 會不會收集、傳送個人資料 | **Yes**:連線時名字和網路位址會傳給朋友的電腦 |
| Privacy policy | 選「Provide privacy policy text」(直接貼文字),貼下面那一份 |
| Website | `https://github.com/chyhhwen/voxel-Bevy` |
| Support contact info | `https://github.com/chyhhwen/voxel-Bevy/issues` |
| Game settings | 線上多人,2 到 8 人;不能跟 Xbox 一起玩 |
| Display mode | 都不勾 |
| Product declarations | 不用改。「generative AI」不勾:遊戲執行時不會用 AI 產生內容 |
| System requirements | Minimum 勾 Keyboard 和 Mouse |

**隱私權政策**(這份只存在 Partner Center,連線、存檔或檢舉的做法改了,兩邊要一起改。最後的回報連結,repo 要是公開的別人才打得開):

```
VOXEL 櫻與妖怪 隱私權政策

VOXEL 櫻與妖怪 不會自己把任何個人資料傳給開發者。遊戲沒有帳號、統計、廣告或自動更新功能。

・一個人玩的時候,遊戲不會連上網路。
・只有你開房間、產生邀請碼或貼上朋友的邀請碼時,遊戲才會連網:先向 Google 的公開 STUN 伺服器(stun.l.google.com)詢問這台電腦對外的網路位址,再跟朋友的電腦直接連線。Google 會看到你的網路位址,依照 Google 的隱私權政策處理。
・邀請碼和回覆碼裡有你在遊戲裡的名字,以及這台電腦在區域網路和對外的網路位址,朋友的電腦要靠它連上你。請只傳給你信任的人。
・連線時,同一個房間的人會互相傳送遊戲內容(名字、角色的樣子和動作、聊天、房主的世界)。內容加密,在玩家的電腦之間直接傳送,不經過開發者的伺服器。
・按「檢舉」時,遊戲會把遊戲版本、你的名字、房間裡其他人的名字和最近的聊天複製到剪貼簿,再用瀏覽器打開 GitHub 上的回報網頁。遊戲不會自己送出這些內容,要不要貼上由你決定。貼在那裡的內容是公開的,依照 GitHub 的隱私權聲明處理。
・只有你按「貼上邀請碼」、「貼上回覆碼」,或打字時按 Ctrl+V 貼上,遊戲才會讀取剪貼簿。
・世界、設定和你的名字只存在你的電腦上(Saved Games\VOXEL)。解除安裝後會留著,不要的話可以自己刪掉那個資料夾。
・從 Microsoft Store 下載、更新遊戲的過程,由微軟依照微軟隱私權聲明處理。

有問題請到 https://github.com/chyhhwen/voxel-Bevy/issues 回報。
最後更新:2026 年 12 月 20 日

VOXEL 櫻與妖怪 Privacy Policy

VOXEL 櫻與妖怪 does not send any personal information to the developer on its own. The game has no accounts, analytics, ads, or automatic updates of its own.

- When you play alone, the game does not use the network.
- The game goes online only when you open a room, create an invite code, or paste a friend's invite code. It asks a public STUN server run by Google (stun.l.google.com) for this computer's public network address, then connects directly to your friend's computer. Google can see your network address and handles it under the Google Privacy Policy.
- Invite and reply codes contain your in-game name and this computer's local and public network addresses, which your friend's computer needs to reach you. Share them only with people you trust.
- While connected, players in the same room exchange game data (names, character appearance and movement, chat, and the host's world). It is encrypted and sent directly between the players' computers, not through any server run by the developer.
- When you press "檢舉" (Report), the game copies the game version, your name, the names of the other players in the room, and the recent chat to the clipboard, then opens a report page on GitHub in your web browser. The game does not send this by itself; you decide whether to paste it. Anything posted there is public and is handled under the GitHub Privacy Statement.
- The game reads the clipboard only when you press the "貼上邀請碼" (paste invite code) or "貼上回覆碼" (paste reply code) button, or press Ctrl+V while typing in a text field.
- Worlds, settings, and your in-game name are stored only on your computer (Saved Games\VOXEL). They are kept after uninstalling; you can delete that folder yourself.
- Downloading and updating the game through the Microsoft Store is handled by Microsoft under the Microsoft Privacy Statement.

Questions: https://github.com/chyhhwen/voxel-Bevy/issues
Last updated: December 20, 2026
```

## 4. Age ratings

問卷會照你的回答往下問,題目照實回答。這個遊戲的情況:

| 會問到的 | 這個遊戲 |
| --- | --- |
| 類型 | 遊戲 |
| 暴力 | 有:用刀、弓箭、法術打妖怪和 Boss。方塊造型,被打會閃紅光,倒下後縮小消失;石燈籠守衛、骨武者、餓者髑髏是石頭和骨頭做的,倒下時散成一塊一塊。沒有血,人和動物不會斷手斷腳 |
| 打人形的角色 | 有:無名神社的 Boss 是玩家自己的影子,全黑的方塊人;第八到第十章有「無臉」和帶頭的「折翼」,沒有臉的方塊人。打贏了會倒下、縮小消失,沒有血。房主打開「玩家互打」時,也可以用刀打一起玩的人(預設關著)。村民打不到 |
| 恐怖 | 有妖怪、幽靈和骷髏,方塊造型,沒有血腥畫面 |
| 色情、裸露、粗話、菸酒、毒品 | 沒有 |
| 賭博、抽獎、轉蛋 | 沒有。寵物蛋是撿到或寵物下的;寶箱要自己走過去找、自己挖,裡面的東西一件一件打開來看。都不能用錢買 |
| 玩家之間能不能交流 | **可以**:同一個房間的人能打字聊天,看得到對方取的名字 |
| 分享所在位置 | 沒有 |
| 用錢買東西 | 沒有 |

## 5. Packages

上傳 `target\msix\VOXEL_1.8.0.0_x64.msix`。Product identity 的值已經填好了。每次重新送審,版本號都要比上一次高。

## 6. Store listings(繁體中文)

Description、What's new、Product features 每次都要重新貼,舊的整個刪掉再貼。2026-12-28 看線上那一頁(1.7.0),Description 和 What's new 是新的,**Product features 還是最早的 15 條**:寫著 33 道料理,地城和村子列了兩次,少了釣魚、地底、祭典、百鬼夜行和手把。這次記得把那 15 條全部刪掉再貼。

**Description**

```
日本風的方塊世界。草原的春天開滿櫻花,森林裡是高高的杉木和竹林,再往外走還有砂丘、火山和雪山。你可以待在村子旁邊種田、養寵物,也可以出發去打妖怪,或是找朋友一起玩。每個新世界的地圖都不一樣。

【種田、做料理】
32 種作物、37 道料理。翻土、播種、澆水、收成,不同的作物種在一起,還會雜交出新品種。

【養寵物】
13 種動物,餵牠愛吃的就有機會馴服。牠會跟著你走、幫你打怪,熟了還會跑來蹭你。

【釣魚】
13 種魚,看季節、晚上、下雨出現,有幾種只有地底湖才釣得到。找水邊的漁夫幫忙,可以把釣竿一級一級升上去。

【逛村子】
一開始就在村子的廣場上,往外走還有更多村子,一共 25 種樣子:有的滿村櫻花,有的屋頂積雪,有的晚上有螢火蟲。白天可以在大街的攤位買賣,住戶會跟你聊天、送你東西,也會請你幫忙。廣場上的鎮村之寶一天可以摸一次,得到 5 分鐘的小加成。

每 7 天有一個晚上是祭典,廣場掛滿彩色燈籠,還會放煙火。村子裡沒有怪物,累了就在這裡歇一晚。

【打妖怪】
從武士、弓手、陰陽師、式神使裡挑一個職業,一共 16 招技能。每個地區有自己的妖怪,還有一隻 Boss 等你拿召喚石去挑戰。

每 7 天有一個晚上是百鬼夜行,妖怪特別多,掉的東西也特別好。不想打的話,待在村子裡,或睡到天亮就好。

也可以收服牠們:把契約符貼在妖怪身上,最多三張,牠就願意跟你走,一共 12 種。天黑後帶一隻幫你打怪,百鬼夜行那晚,全部都來排在你後面。

【把風找回來】
打倒一區的 Boss,那一區就開始起風:草和樹葉會搖,花瓣、葉子、沙、火星跟著飄,村子裡聽得到風鈴。不知道往哪走時按 G,金色的風會往要去的地方吹。

最後,風會帶你走到天上一座沒有名字的神社。站在鏡子前面,走出來的是你自己的影子。打贏了,神社就用你的名字命名。

故事還沒完:神社後面有一座黑色的鳥居。天黑後,沒有臉的人會走進你的村子。守住它,走進鳥居,最後飛到雲上的城。主線一共十章。

【尋寶】
地城和釣魚會拿到藏寶圖。照著它說的方向走,往下挖,就挖得到寶箱。

【往地底走】
地面下有連成一片的洞穴、地底湖和少見的礦。沿著朱紅鳥居後面的坡道走到最深處,就是黃泉,Boss 餓者髑髏在那裡等你。打倒牠之後,每一隻 Boss 都能再挑戰更強的,最多 5 輪。

【戴上翅膀飛】
打倒 Boss,用牠留下的素材鍛造翅膀。一共 6 級,越高級飛得越快、越高。

【蓋房子】
一塊一塊挖、一塊一塊蓋,或是用藍圖蓋鳥居、枯山水庭園、民家、神社和五重塔。房子裡放好被褥和燈,隔天早上就有人搬來住。

【跟朋友一起玩】
最多 8 人。一個人開房間,把邀請碼傳給朋友就能連上,不用註冊帳號。

【還有】
・四季,和晴、雨、雪、雷雨、霧、火山灰六種天氣
・散在世界各處的地城
・大地圖:看過的地方會記住,可以插旗子、取名字
・40 個成就
・用鋼琴演奏的音效,每隻 Boss 都有自己的曲子
・難度可以選簡單、普通、困難,不想打怪也可以選「沒有怪物」
・世界每天自動備份一次

【玩之前請先知道】
・用鍵盤和滑鼠玩,也可以接手把。打字、創造模式和時間快轉還是要用鍵盤。不支援觸控。
・只有繁體中文。
・連線時兩邊都要用電腦版、版本相同,而且兩台電腦的網路要能直接互通。有些公司、學校的網路會擋。
・存檔在「Saved Games\VOXEL」資料夾,解除安裝後會留著。不要的話可以自己刪掉。
・沒有廣告,也沒有內購。
```

**What's new in this version**:只寫商店上那一版之後的改動。商店上是 1.7.0(2026-12-27 晚上上架),所以這一段是 1.7.0 到 1.8.0 的:

```
・主線多了三章,一共十章,故事到這裡結束。第八章「無臉」守住櫻花村,第九章「夜裡的櫻花村」把一座沒有亮過的村子點亮,第十章「雲上的故鄉」飛到雲上的城,打倒最後的暗核。打完第七章的舊世界接得下去。
・Boss 出場:五個地區和黃泉的 Boss 各有自己的出場,有光柱、音樂和名字。看過一次之後會變短,也可以按空白鍵跳過。
・Boss 戰有音樂了:每一隻一首鋼琴曲,剩一半血之後變急。
・Boss 石台變大:從 21 格寬變成 33 格,多了大柱子和四道鳥居,五隻 Boss 也變大。以前蓋好的石台維持原樣。
・其他世界:以前開過的世界都列在主畫面,點一下就換過去。
・無臉會拆村子的房子,天亮後村民會補回來。你放的、改過的東西和箱子不會動。
・多了 1 個成就,一共 40 個,還藏了幾個彩蛋。
・修好:有些地圖有一區蓋不出 Boss 石台,主線會卡住。走近那一區就會蓋出來。
・修好:石台旁邊會冒出村子或地城。已經冒出來的不會消失。
・連線時,兩邊都要更新到這一版。
```

**Product features**(一行一項,最多 20 項)

```
32 種作物、37 道料理,還能雜交出新品種
13 種魚,有幾種只有地底湖才釣得到
13 種可以馴服的動物,12 種可以收服的妖怪
武士、弓手、陰陽師、式神使,一共 16 招技能
草原、森林、砂丘、火山、雪山五個地區,各有自己的妖怪和 Boss
打倒 Boss,那一區就開始起風,風還會幫你帶路
十章的主線,從櫻花村一路走到雲上的城
地底有洞穴、湖和最深處的黃泉
打倒黃泉的 Boss 之後,還能挑戰最多 5 輪的強化 Boss
6 級翅膀,越高級飛得越快、越高
鳥居、枯山水庭園、民家、神社、五重塔五種建築藍圖
自己蓋的房子放好被褥和燈,就有人搬來住
四季、六種天氣,每個新世界的地圖都不一樣
大地圖:看過的地方會記住,可以插旗子、取名字
25 種樣子的村子,有住戶、攤位和鎮村之寶
每 7 天一次的祭典和百鬼夜行
散在世界各處的地城,照著藏寶圖走還能挖出寶箱
最多 8 人連線,傳邀請碼給朋友就能連上
可以用手把玩
三種難度,也可以選沒有怪物
```

**Screenshots**(Desktop,照這個順序放;說明貼在每張圖的 Caption)

| 檔案 | Caption |
| --- | --- |
| `01-village.png` | 戴上翅膀,飛過出生點的村子 |
| `02-boss.png` | 火山的 Boss「輪入道」,在牠的石台上等你 |
| `03-farm.png` | 翻土、播種、澆水,等著收成 |
| `04-friends.png` | 最多 8 個人一起玩 |
| `05-monsters.png` | 砂婆、天狗、唐傘小僧、石燈籠守衛、幽靈 |
| `06-pets.png` | 餵牠愛吃的東西,就有機會變成你的寵物 |
| `07-volcano.png` | 飛到遠方的火山 |
| `08-bag.png` | 穿上的盔甲、翅膀和左手的燈籠,會出現在角色身上 |

8 張都是 2026-12-24 用 1.6.1 的程式重拍的,1920×1080。人物、怪物和動物先擺好位置再拍,畫面就是遊戲裡的樣子。1.7.0 以後多的東西(風、無名神社、收服的妖怪、搬來的人、第八到第十章)還沒有截圖。

**Store logos**

| 欄位 | 檔案 |
| --- | --- |
| 2:3 Poster art | `poster-1440x2160.png` |
| 1:1 Box art | `box-2160.png` |

**Trailers and additional assets**

| 欄位 | 檔案 |
| --- | --- |
| Trailers | `voxel-trailer-epic-store.mp4`(46 秒、275 MB) |
| 預告片的縮圖 | `voxel-trailer-epic-thumbnail.png` |
| 預告片的標題 | `VOXEL 櫻與妖怪 預告片` |
| 16:9 Super hero art | `voxel-trailer-epic-hero.png` |

1. Trailers 按 Upload,選影片,等它傳完。
2. 同一格再傳縮圖,按鉛筆貼上標題。
3. 往下找 Windows 10 or Windows 11 and Xbox image,傳 Super hero art。這張一定要放,不然預告片不會出現在商店頁最上面。

線上現在還是 39 秒的 `voxel-trailer-adventure`。這支(2026-12-28)拍了主線第八到第十章,要跟有這三章的版本一起送審,不要先換。之後送審不用重傳,換了影片才要。

影片太大,不在 git 裡。`-store` 是照[商店的規格](https://learn.microsoft.com/windows/apps/publish/publish-your-app/msix/screenshots-and-images)做的(50 Mbps、每半秒一個關鍵格、聲音 384 kbps)。縮圖和大圖都用影片裡的畫面,大圖不能有字。

12 月 19 日那支 60 秒的拍的是舊村子,不要再用;`trailer-1920x1080.png` 和 `hero-3840x2160.png` 是跟它一套的。

**Short description**(寫成完整的句子,不要列關鍵字)

```
在櫻花盛開的日本風世界裡,蓋一個自己的家。平常照顧田地和動物,準備好了就出發挑戰各地的 Boss。可以一個人慢慢玩,也可以邀朋友一起連線。
```

**Search terms**:全部留空。

2026-12-19 第一次送審,因為 10.1.4.3(Short description 不能放搜尋用的詞)被退,列出的是「方塊、種田、寵物、妖怪、和風、冒險、生存」,正好是當時準備的 7 個 Search terms。這些詞不要再填進這兩欄。

其他欄位可以留空。

## 7. Submission options

**Publishing hold options**:不用改,審核過了就上架。想自己挑時間,選「Don't publish this submission until I select Publish now」。

**runFullTrust 的理由**

```
Win32 game written in Rust with the Bevy engine, packaged as MSIX, not UWP. Full trust is needed to run the native desktop executable, which renders with Direct3D 12 or Vulkan, captures the mouse for first-person control, and saves worlds to the user's Saved Games\VOXEL folder so they are kept after uninstalling.
```

**Notes for certification**

```
VOXEL 櫻與妖怪 is a first-person voxel game. The interface is in Traditional Chinese. There is no account or sign-in. On the title screen choose "進入遊戲" (or press Enter) to start, "開新世界" (press twice) for a new random map, or "離開遊戲" to quit. If terrain is still loading, a progress bar is shown first. The first time, the game asks for one of four jobs.

Controls: the mouse is captured while playing; click the window if it is free. WASD to move, mouse to look, Space to jump, left-click to mine or attack, right-click or E to place, use or talk, I or Tab for the bag, Esc to release the mouse and open the menu (settings, achievements, multiplayer). Keys can be changed in the settings page under "按鍵和操作". A gamepad works too but is not needed. "回到主畫面" in the settings page saves and returns to the title screen (the window closes and opens again by itself). Closing the window also saves.

The game needs a graphics device with Direct3D 12 or Vulkan. Without one it explains this in Chinese and closes. Difficulty (簡單, 普通, 困難, or 沒有怪物 for no monsters) is in the settings page.

Multiplayer is optional and needs two computers. In the Esc menu open "連線" and choose "開房間"; the game copies an invite code to the clipboard, to be sent to a friend outside the game. The friend chooses "貼上邀請碼" and sends back the reply code. There are no public rooms and no matchmaking. The game uses the network only for this: it asks a public STUN server (stun.l.google.com) for this computer's public address, then connects directly to the friend's computer.

Players in the same room can send each other text chat. The content rules and a "檢舉" (Report) button are on the same "連線" page and can be checked with one computer. The button copies the recent chat to the clipboard and opens the developer's report page in the web browser. The full rules, in Chinese and English: https://github.com/chyhhwen/voxel-Bevy/blob/main/msix/RULES.md

Worlds are saved in Saved Games\VOXEL and are kept after uninstalling.
```

## 送出之後

審核最多三個工作天,通過後大約 15 分鐘就看得到商店頁。沒過會列出原因,改好再送一次就可以。
