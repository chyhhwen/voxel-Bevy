# VOXEL 電腦版

網頁版 VOXEL 用 Rust + Bevy 0.20 重寫的電腦版。網頁版的功能都搬過來了,可以讀網頁版的舊存檔,也能跟網頁版連線一起玩。
程式用 Bevy 的 ECS 寫:遊戲狀態是一份份資源,怪物、動物、地上的東西、村民、一起玩的人都是實體。

<img src="screenshots/village.png" alt="村長和小地圖" width="49%"> <img src="screenshots/mobs.png" alt="怪物" width="49%">
<img src="screenshots/farm.png" alt="田和作物" width="49%"> <img src="screenshots/net-web-guest.png" alt="電腦版當房主,網頁版的朋友走過來" width="49%">

## 執行

```
cargo run
```

- 要 Rust 1.97.1 以上。第一次編譯要等一陣子。
- Linux 另外要裝 `libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev`,執行時要 `libxkbcommon-x11-0`。
- 存檔在 `saves/main/`,每 5 秒和關視窗時自動存。

## 操作

| 按鍵 | 動作 |
| --- | --- |
| WASD · 滑鼠 · Shift · 空白鍵 | 走 · 看 · 跑 · 跳 |
| 左鍵或 F | 挖、打怪 |
| 右鍵或 E | 放方塊、用手上的東西、跟村民說話、餵動物 |
| Z · V | 放技能 |
| 1–6 · 滾輪 | 換快捷欄 |
| I | 背包(上面分頁:料理、品種圖、市集、成就、連線、設定) |
| J · P · M | 職業頁 · 寵物頁 · 放大小地圖 |
| Q | 丟東西(Shift+Q 丟一整組) |
| T(按住)· C | 時間快轉 · 創造模式 |
| Enter | 連線時聊天 |

## 讀網頁版的舊存檔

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

## 連線

最多 8 人,電腦版和網頁版可以混著玩,不用伺服器。

- **當房主**:背包 →「連線」→「開房間」。邀請碼會自動複製,傳給朋友;朋友傳回回覆碼後按「貼上回覆碼」。一個邀請碼只給一個人。
- **加入**:複製房主的邀請碼,按「貼上邀請碼」,把自動複製好的回覆碼傳回給房主。
- 當客人時,背包、金幣、職業、裝備跟著你;世界是房主的。離開後回到自己的世界,自己的世界沒有動過。
- 有些公司、學校的網路會擋,連不上就換網路(手機熱點通常可以)。

還沒同步的:電腦版當客人看不到房主地上的東西、寵物和箭;客人打不開房主的箱子;村民和地城不傳給客人;電腦版還不能打別的玩家。

## 跟網頁版不同的地方

- 世界沒有邊界。網頁版的 (x, z) 是電腦版的 (x − 128, z − 128),所以讀進來的世界外圍會有一條接縫。
- 影子只算頭頂有沒有東西擋,沒有斜照的影子。
- 表情符號換成字(字型裡沒有)。
- 魔法師的「聖光」還不會補到一起玩的人。

## 量過的數字

| 項目 | 數字 |
| --- | --- |
| 測試 | `cargo test` 64 個全過 |
| 程式碼 | `src/` 40 個檔,25,995 行 |
| 生成一個區塊 · 算光加網格 | 約 0.29 毫秒 · 約 2.7 毫秒 |
| 房主傳給客人的世界 | 約 890 KB |

## 改之前要知道的

- **新系統只拿自己要的資源**。`Game` 是全部資源的組合,只給 `movement`、`interact`、`mp::system` 這些串起整個遊戲的系統用;拿太多 Bevy 就沒辦法讓系統一起跑。
- **會一次改一整批的實體,用「借成一排」**:`g.herd()`(怪物、箭、召喚的動物)、`g.pets.pen()`(動物)、`drops::pile()`(地上的東西)。新的先放 `born`、拿掉的記在 `gone`,第一串最後的 `sync` 才真的生成、拿掉實體。只看的系統用 `Query<&Mob>` 這類。
- **動物要拿 `pets::PetsMut` 或 `PetsRef`**,不要只拿 `Res<Pets>`:那裡面已經沒有動物了。
- **村民用 `people::spots(&story, &folk)` 看**(照編號排)。進朋友的世界用 `story.clear_npcs()`。
- **一起玩的人在 `mp::system` 外面要看 `Game.player_q`**。`Net.players` 只在 `mp::system` 裡面有東西:開頭從實體抄進來,最後寫回去。
- **規則檔不碰畫面**(`world.rs`、`mobs.rs`、`farm.rs`、`pets.rs`、`rpg.rs` 這些),`cargo test` 不用開視窗;系統可以用 `run_system_once` 測(`tests.rs` 最後的 `ecs_` 測試)。
- **方塊和物品編號跟網頁版一樣,只能往後加**:存檔和讀網頁版存檔都靠它。
- **中文字型是子集**:畫面要加不常用的字,要重做 `assets/fonts/voxel-tc.otf` 的子集,不然會顯示空白。
- **連線版本 `NET_VER = 7`**:網頁版改版本號,`mp.rs` 也要改。
- **連線測試**:`tests/net/` 是假的網頁版玩家。先在那裡 `npm install`,再 `bash tests/net/run.sh host` 或 `guest`。
- **截圖測試**:`VOXEL_SHOT=shot.png cargo run`。`VOXEL_DEMO=` 先擺好場景(`bag`、`mobs`、`fight`、`farm`、`pets`、`talk`、`net`…),`VOXEL_NPC=0..3` 站到村民面前,`VOXEL_TOD=0.5` 是中午。

## 更新紀錄

- **v(待定)**:改成 ECS 第 5 段:村民和一起玩的人變成實體;README 精簡。
- **v(待定)**:改成 ECS 第 4 段:召喚的動物、寵物、野生動物變成實體。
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
