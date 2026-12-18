<div align="center">

# VOXEL 電腦版

**網頁版 VOXEL 用 Rust + Bevy 重寫的電腦版:種田、養寵物、打怪、下地城,能跟網頁版一起連線玩。**

### `cargo run`

網頁版的玩法都搬過來了,也能讀網頁版的舊存檔

<img src="screenshots/day.png" alt="VOXEL 電腦版:出生點附近的櫻花樹和河邊" width="100%">

</div>

## 可以做什麼

| 玩法 | 內容 |
| --- | --- |
| 🌱 **種田** | 32 種作物、33 道料理,翻土、播種、澆水、收成,會雜交出新品種。一天 24 分鐘,每季 2 天。 |
| 🐾 **寵物** | 13 種動物,餵牠愛吃的就可能馴服,會跟著你、幫你打怪;你站著不動會坐下,晚上在家會睡,熟了會跑來蹭你、兩隻繞著你追著玩。 |
| ⚔️ **職業** | 武士、弓手、陰陽師、式神使,共 16 招技能;Lv5 選派系、點技能樹。 |
| 🗺️ **地區** | 草原、森林、砂丘、火山、雪山五區,各有自己的怪、素材和一隻 Boss;怪會繞過牆、幾隻一起從不同方向圍過來,Boss 剩一半血會怒吼、換招。 |
| 🛡️ **裝備** | 六個裝備格、五種稀有度、隨機屬性;用召喚石把 Boss 叫出來。 |
| 📜 **任務** | 出生點附近四個村民:村長的五章主線,另外三個村民每天各有一個委託。 |
| 🏰 **地城** | 每區地底下一座,最深處有寶箱房。 |
| 🏆 **成就** | 30 個成就,開新世界也留著。 |
| ⛩️ **建築** | 市集賣五種藍圖:鳥居、枯山水庭園、民家、神社、五重塔。 |
| 🌋 **生存** | 晚上和地道裡會生怪,竹燈籠旁邊不會;摔 5 格以上扣血;水和岩漿會流。設定裡可以開「和平模式」。 |
| 🎹 **聲音** | 全部是史坦威鋼琴彈的:挖方塊、走路、打怪、寵物叫,每種有自己的音型;聽得出遠近和左右,下雨有雨聲。設定裡調音量。 |
| 👥 **連線** | 最多 8 人,不需要伺服器,互傳連線碼就連上,電腦版和網頁版可以混著玩。 |

<table>
<tr>
<td width="50%"><img src="screenshots/village.png" alt="村長揮手打招呼"><br><sub>村長看到你會揮手</sub></td>
<td width="50%"><img src="screenshots/mobs.png" alt="天狗、唐傘小僧、幽靈、石燈籠守衛"><br><sub>天狗、唐傘小僧、幽靈、石燈籠守衛</sub></td>
</tr>
<tr>
<td><img src="screenshots/farm.png" alt="田和作物"><br><sub>種田</sub></td>
<td><img src="screenshots/net-web-guest.png" alt="電腦版當房主,網頁版的朋友走過來"><br><sub>電腦版當房主,網頁版的朋友進來</sub></td>
</tr>
</table>

## 操作

| 鍵盤滑鼠 | 動作 |
| --- | --- |
| WASD · 滑鼠 · Shift · 空白鍵 | 走 · 看 · 跑 · 跳 |
| 左鍵 · 右鍵 / E | 挖、打怪 · 放方塊、用手上的東西、跟村民說話、餵動物 |
| Z · V · 1–6 / 滾輪 | 技能 · 快捷欄 |
| I | 背包(上面分頁:料理、品種圖、市集、成就、連線、設定) |
| J · P · M | 職業 · 寵物 · 放大小地圖 |
| Q(Shift+Q 一整組) · T(按住) · C | 丟東西 · 時間快轉 · 創造模式 |
| F | 起飛 / 降落(要戴翅膀,創造模式不用) |
| Enter | 連線時聊天 |

<details>
<summary><b>▶️ 執行</b></summary>

```
cargo run
```

- 用 Rust 1.100.1 和 Bevy 0.20.1 編譯、測試過。第一次編譯要等一陣子。
- Linux 另外要裝 `libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev`,執行時要 `libxkbcommon-x11-0`。

</details>

<details>
<summary><b>👥 多人連線怎麼開</b></summary>

1. 房主:背包 →「連線」→「開房間」。邀請碼會自動複製,傳給朋友。
2. 朋友:複製房主的邀請碼,按「貼上邀請碼」,把自動複製好的回覆碼傳回房主。
3. 房主按「貼上回覆碼」。一組邀請碼只給一個人。

世界是房主的;背包、金幣、職業、裝備各自保留。離開後回到自己的世界,自己的世界沒有動過。有些公司、學校的網路會擋,連不上就換網路(手機熱點通常可以)。

還沒同步的:電腦版當客人看不到房主地上的東西、寵物和箭;客人打不開房主的箱子;村民和地城不傳給客人;電腦版還不能打別的玩家。

</details>

<details>
<summary><b>💾 存檔存在哪裡、怎麼讀網頁版的舊存檔</b></summary>

每 5 秒和關視窗時自動存在 `saves/main/`:改過的區塊一個一個 `c_x_z.bin`,其他是文字檔(`player.txt`、`bag.txt`、`farm.txt`、`pets.txt`、`quests.txt`…)。成就、新手引導和音量存在上一層 `saves/`,所以開新世界也留著。

讀網頁版的舊存檔:

1. 用平常玩的瀏覽器打開網頁版,等世界讀完。
2. 按 F12,切到「Console」。Chrome 第一次要先打 `allow pasting`。
3. 貼上這段按 Enter:

```js
let o = {};
for (const k of Object.keys(localStorage)) {
  if (k.startsWith('voxel')) o[k] = localStorage.getItem(k);
}
let b = new Blob([JSON.stringify(o)], {type: 'application/json'});
let a = document.createElement('a');
a.href = URL.createObjectURL(b);
a.download = 'voxel-save.json';
a.click();
console.log('有世界:', 'voxelW4' in o, Object.keys(o).length, b.size);
```

4. 確認主控台印的是 `有世界: true`。是 `false` 就是這個瀏覽器沒有世界。
5. 把下載的 `voxel-save.json` 拖進電腦版視窗,按「換成這個世界」。
6. 原本的世界留在 `saves/main-old-1`。要換回去就關遊戲,把它改名回 `main`。

</details>

<details>
<summary><b>🔀 跟網頁版不同的地方</b></summary>

- 世界沒有邊界。網頁版的 (x, z) 是電腦版的 (x − 128, z − 128),所以讀進來的世界外圍會有一條接縫。
- 影子只算頭頂有沒有東西擋,沒有斜照的影子。
- 表情符號換成字(字型裡沒有)。
- 陰陽師的「聖光」還不會補到一起玩的人。
- 沒有觸控操作。

</details>

<details>
<summary><b>🛠️ 開發:改之前要知道的</b></summary>

- 程式用 Bevy 的 ECS 寫:遊戲狀態是一份份資源,怪物、箭、動物、地上的東西、村民、一起玩的人都是實體。`src/` 43 個檔、29,759 行,`cargo test` 70 個測試。

- **新系統只拿自己要的資源**。`Game` 是全部資源的組合,只給 `movement`、`interact`、`mp::system` 這些串起整個遊戲的系統用;拿太多 Bevy 就沒辦法讓系統一起跑。
- **會一次改一整批的實體,用「借成一排」**:`g.herd()`(怪物、箭、召喚的動物)、`g.pets.pen()`(動物)、`drops::pile()`(地上的東西)。新的先放 `born`、拿掉的記在 `gone`,第一串最後的 `sync` 才真的生成、拿掉實體。只看的系統用 `Query<&Mob>` 這類。
- **動物要拿 `pets::PetsMut` 或 `PetsRef`**,不要只拿 `Res<Pets>`:那裡面已經沒有動物了。
- **村民用 `people::spots(&story, &folk)` 看**(照編號排)。進朋友的世界用 `story.clear_npcs()`。
- **村民和玩家的身體零件,第 8 個數字是部位**:0 身體、1/2 腳、3/4 手、5 頭。動作用 `people::Pose` 繞關節轉,一起玩的人的動作只從現有的連線資料算,沒有多傳東西。
- **怪物找路用 `path::find`**(格子 A*,1 格寬 2 格高、能跳上 1 格、往下掉 3 格內)。一次約 1.6 毫秒,所以每幀最多找 3 次,能直直走過去就不找。新的轉身、怒吼、寵物坐下沒有放進連線資料,朋友看到的還是舊的樣子。
- **聲音分兩半**:`sound.rs` 是譜(每種聲音哪個時間彈哪個音、多大力),`sfx.rs` 負責播。加一種聲音:在 `snds!` 加名字和音量、在 `score` 寫譜,再從遊戲裡 `g.sfx.at(聲音, 位置)`(自己的聲音用 `play`);只看得到狀態的(受傷、怪物被打、動物叫)寫在 `sfx::watch`,跟上一幀比。`VOXEL_SFX_LOG=1` 印出播了什麼;`VOXEL_SFX_OUT=資料夾 cargo test -- --ignored sound_dump` 匯出每種聲音的 wav 試聽。
- **鋼琴錄音在 `assets/piano/`**:22 個中等力道的音(C1–C8 每隔大三度一個),檔名是 MIDI 音高,剪成 3 秒,編進執行檔。中間的音從最近的錄音升降調。錄音來自愛荷華大學的 [Musical Instrument Samples](https://theremin.music.uiowa.edu/MISpiano.html)(Steinway Model B),[網站寫明](https://theremin.music.uiowa.edu/MIS.html)可以用在任何專案,沒有限制。
- **一起玩的人在 `mp::system` 外面要看 `Game.player_q`**。`Net.players` 只在 `mp::system` 裡面有東西:開頭從實體抄進來,最後寫回去。
- **規則檔不碰畫面**(`world.rs`、`mobs.rs`、`farm.rs`、`pets.rs`、`rpg.rs` 這些),`cargo test` 不用開視窗;系統可以用 `run_system_once` 測(`tests.rs` 最後的 `ecs_` 測試)。
- **方塊和物品編號跟網頁版一樣,只能往後加**:存檔和讀網頁版存檔都靠它。
- **中文字型是子集**:畫面要加不常用的字,要重做 `assets/fonts/voxel-tc.otf` 的子集,不然會顯示空白。
- **連線版本 `NET_VER = 7`**:網頁版改版本號,`mp.rs` 也要改。
- **連線測試**:`tests/net/` 是假的網頁版玩家。先在那裡 `npm install`,再 `bash tests/net/run.sh host` 或 `guest`。
- **截圖測試**:`VOXEL_SHOT=shot.png cargo run`。`VOXEL_DEMO=` 先擺好場景(`bag`、`mobs`、`fight`、`farm`、`pets`、`talk`、`net`、`crowd`、`wall`、`flank`、`roar`、`petplay`、`shots`…),`VOXEL_NPC=0..3` 站到村民面前,`VOXEL_TOD=0.5` 是中午,`VOXEL_SLOW=0.25` 讓遊戲變慢方便連拍。拍怪物用 `VOXEL_TOD=0.268`,太陽太高會把怪物曬死。

</details>

## 更新紀錄

每個版本一行,新的在上面。還沒 commit 的寫「v(待定)」。

- **v(待定)**:加上聲音,全部用史坦威鋼琴錄音彈;聽得出遠近左右,設定裡調音量。
- **v(待定)**:怪物會繞路、包抄,Boss 半血怒吼換招;寵物會坐下、睡覺、討食、蹭你、追著玩。
- **v(待定)**:怪物、Boss、召喚獸、寵物、村民、玩家照參考圖重畫,材質更細;村民和玩家加上動作。
- **v(待定)**:README 改成網頁版的寫法:最上面放截圖,玩法改成表格,細節收進可展開的區塊。
- **v(待定)**:改成 ECS 第 5 段:村民和一起玩的人變成實體;README 精簡。
- **v(待定)**:改成 ECS 第 4 段:召喚的動物、寵物、野生動物變成實體。

<details>
<summary>更早的版本</summary>

- **v(待定)**:改成 ECS 第 3 段:地上的東西變成實體。
- **v(待定)**:改成 ECS 第 2 段:怪物和箭變成實體。
- **v(待定)**:改成 ECS 第 1 段:一個大的 `Game` 拆成 21 份資源,系統只拿自己要的。
- **v(待定)**:第 8 階段:讀網頁版舊存檔、跟網頁版互傳碼連線。
- **v(待定)**:第 7 階段:村民和任務、地城、Boss、市集、裝備、藍圖、成就、小地圖、創造模式。
- **v(待定)**:第 6 階段:13 種寵物、馴服、寵物蛋、寵物頁。
- **v(待定)**:第 5 階段:種田、32 種作物和雜交、料理、床。
- **v(待定)**:第 4 階段:4 個職業、16 招技能、派系技能樹。
- **v(待定)**:第 3 階段:血量、9 種怪物、劍和弓、被擊倒和重生。
- **v(待定)**:第 2 階段:背包、合成、工具、箱子、地上的東西。
- **v(待定)**:第 1 階段:方塊世界、地形、季節天氣、液體、光、存檔。

</details>
