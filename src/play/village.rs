//! 村民和任務(跟著世界存,像職業一樣)。出生點附近站著五個村民,每個世界放一次(舊存檔第一次開時放;以前只有四個的,補上漁夫)。
//! 村長照順序派你去打五個地區的 Boss(一次一章),打完再派你去黃泉;另外四個人每天各有一件小事;漁夫還會幫你把釣竿一級一級升上去(f0–f2),也賣魚餌。任務靠 prog::Ev 往前走,
//! 所以任務算的跟成就算的一樣。任務記成 (id, 第幾步, 數到多少),文字從 def(id) 來。
//! 照網頁版 NPCS / questDef / dailyId / npcOffer / questNote / npcAct 移過來。

use crate::block::*;
use crate::farm::{CROP_ITEM0, CROPS};
use crate::fish;
use crate::items::{self, BOSS0, BOSS_N, Id, SCROLL, SCROLL2};
use crate::mobs::KINDS;
use crate::arena::{SKY, place as region};
use crate::faceless::WALK;
use crate::cloud::HEAVEN;
use crate::mirror::DUSK;
use crate::prog::{Ev, REG_MOBS, YOMI_MOB};
use crate::terrain::WATER_LVL;
use crate::world::{CH, World};

pub struct Npc {
    pub n: &'static str,
    /// 樣子:0 村長(長袍、白鬍子、寬帽子)、1 其他人(草帽、圍裙)
    pub look: u8,
    /// 上衣顏色(網頁版 NET_COLS)
    pub col: usize,
    pub hi: &'static str,
}

pub const NPCS: [Npc; 5] = [
    Npc { n: "村長", look: 0, col: 4, hi: "村子平靜的日子,都靠你們這些冒險者了。" },
    Npc { n: "農夫禾吉", look: 1, col: 2, hi: "種田最要緊的是耐心,還有水。" },
    Npc { n: "獵人鐵平", look: 2, col: 1, hi: "晚上怪物比較多,出門記得帶竹燈籠。" },
    Npc { n: "牧場小雪", look: 3, col: 7, hi: "動物吃到最愛的食物,會跟你更親喔。" },
    Npc { n: "漁夫海吉", look: 4, col: 0, hi: "釣魚急不得,浮標沉下去再收竿。" },
];
/// 漁夫是第幾個村民
pub const FISHER: usize = 4;

/// 升級釣竿:要釣幾條、是不是要在地底湖釣、交什麼材料、幾個、金幣、經驗
const ROD_UP: [(u32, bool, Id, u32, u32, u32); 3] = [(5, false, items::IRON_INGOT, 5, 50, 30), (10, false, items::DIAMOND_ITEM, 3, 120, 80), (5, true, items::HIHI_ITEM, 3, 300, 200)];
const ROD_TXT: [&str; 3] = [
    "你那支竹竿太軟了,大魚一拉就跑。釣幾條魚給我看看,再帶點銅來,我幫你包上銅。",
    "手法不錯!再練練,帶翠玉來,我把竿尖換成翠玉的,魚一碰就知道。",
    "地底下有湖,裡面的魚從沒見過太陽。去那裡釣幾條,再帶緋緋色金來,我做一支最好的給你。",
];

/// 主線有幾章:五個地區、黃泉、無名神社、無臉、鳥居裡的村子、雲上的城
pub const MAIN: usize = 10;
const MAIN_TXT: [&str; MAIN] = [
    "最近草原的唐傘小僧多到跳進菜園了,帶頭的是大唐傘。",
    "森林裡的天狗開始搶旅人的東西,聽說是大天狗回到山上了。",
    "商隊說砂丘的砂婆晚上一直灑砂,是土蜘蛛在底下召集手下。",
    "火山這陣子一直冒煙,火車到處跑,輪入道在山上滾來滾去。",
    "最後是雪山:雪女把山路都凍住了。打倒她,五個地區就都平靜了。",
    "五個地區是平靜了,可是夜裡地底下傳來骨頭磨動的聲音。古書說,暗核就是從死者的國度黃泉冒出來的,最底下睡著餓者髑髏。",
    "五道風吹了一整夜,都往同一個方向去。古書裡畫過一座沒有名字的神社,說風到了那裡就不見了。\n現在風聽你的了,請它帶你去看看吧。",
    "你說神社後面那座黑色的鳥居?古書上沒有畫。\n昨天夜裡有人敲我的門。我打開一看,站著一個人,戴著白色的面具,上面什麼都沒有。他就那樣看著我,燈一亮就不見了。\n我覺得他是從那座鳥居來的。你去看一眼吧。",
    "鳥居裡面有一座村子,跟我們的一模一樣,只是燈一盞都沒有亮,天也沒有亮過。\n你的族人忘了自己的名字,就一直待在那裡。\n古書上說,有光的地方,名字就回得來。去把那裡的燈點起來吧。",
    "那個人把整座城都想起來了。他說,他們的家在雲上面,最早的那顆暗核就是從那裡掉下來的。\n去鳥居裡那座村子的盡頭吧。風都在等你,這一次它們托得起你了。\n孩子,去把你的家要回來。",
];
/// 主線每章:要打幾隻、金幣、經驗、給的卷軸
const MAIN_N: [u32; MAIN] = [5, 6, 6, 8, 8, 8, 1, 1, 1, 1];
const MAIN_C: [u32; MAIN] = [150, 250, 400, 550, 700, 1000, 1500, 2000, 2500, 5000];
const MAIN_X: [u32; MAIN] = [80, 150, 250, 350, 450, 600, 800, 1000, 1200, 2000];
const MAIN_IT: [(Id, u16); MAIN] = [(SCROLL, 1), (SCROLL, 2), (SCROLL2, 1), (SCROLL2, 1), (SCROLL2, 2), (SCROLL2, 3), (SCROLL2, 3), (SCROLL2, 4), (SCROLL2, 5), (SCROLL2, 8)];
/// 第 r 章先要打倒的怪物:那一區的,黃泉是骨武者
fn main_mob(r: usize) -> usize {
    REG_MOBS.get(r).copied().unwrap_or(YOMI_MOB)
}

/// 一個任務步驟要的事
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need {
    Kill(Option<usize>),
    Boss(usize),
    Harv,
    Cook,
    Feed,
    Tame,
    /// 釣魚(true:只算地底湖釣到的)
    Fish(bool),
    /// 走到無名神社(第七章是石台,第八章是後面黑色的鳥居,第九章是走進去)
    Sky,
    /// 把東西交給村民
    Give(Id),
}

pub struct Step {
    pub need: Need,
    pub n: u32,
    pub words: String,
}

pub struct Def {
    pub npc: usize,
    pub t: String,
    pub st: Vec<Step>,
    /// 金幣、經驗、物品、數量
    pub r: (u32, u32, Id, u16),
}

/// 任務的內容;id 不對回 None。m0–m8 村長的九章 · f0–f2 漁夫升級釣竿 · d<村民>_<事>_<什麼>_<幾個> 一天的小事
pub fn def(id: &str) -> Option<Def> {
    if let Some(r) = id.strip_prefix('m').and_then(|s| s.parse::<usize>().ok()).filter(|&r| r < MAIN && id.len() == 2) {
        if r == SKY {
            return Some(Def {
                npc: 0,
                t: region(r).into(),
                st: vec![
                    Step { need: Need::Sky, n: 1, words: "跟著風,找到無名神社".into() },
                    Step { need: Need::Boss(r), n: 1, words: "對鏡子右鍵,打贏自己的影子".into() },
                ],
                r: (MAIN_C[r], MAIN_X[r], MAIN_IT[r].0, MAIN_IT[r].1),
            });
        }
        if r == WALK {
            return Some(Def {
                npc: 0,
                t: "無臉".into(),
                st: vec![
                    Step { need: Need::Sky, n: 1, words: "回無名神社,看看後面那座黑色的鳥居".into() },
                    Step { need: Need::Boss(r), n: 1, words: "天黑後待在櫻花村,守住三波".into() },
                ],
                r: (MAIN_C[r], MAIN_X[r], MAIN_IT[r].0, MAIN_IT[r].1),
            });
        }
        if r == DUSK {
            return Some(Def {
                npc: 0,
                t: "夜裡的櫻花村".into(),
                st: vec![
                    Step { need: Need::Sky, n: 1, words: "從無名神社後面的黑色鳥居走進去".into() },
                    Step { need: Need::Boss(r), n: 1, words: format!("對熄掉的石燈籠按右鍵,點亮 {} 盞", crate::mirror::NEED) },
                ],
                r: (MAIN_C[r], MAIN_X[r], MAIN_IT[r].0, MAIN_IT[r].1),
            });
        }
        if r == HEAVEN {
            return Some(Def {
                npc: 0,
                t: "雲上的故鄉".into(),
                st: vec![
                    Step { need: Need::Sky, n: 1, words: "走進鳥居裡那座村子盡頭的白色鳥居".into() },
                    Step { need: Need::Boss(r), n: 1, words: "到五座浮島上打倒妖怪、點亮風燈,再回到城裡".into() },
                ],
                r: (MAIN_C[r], MAIN_X[r], MAIN_IT[r].0, MAIN_IT[r].1),
            });
        }
        let k = main_mob(r);
        return Some(Def {
            npc: 0,
            t: BOSS_N[r].to_string(),
            st: vec![
                Step { need: Need::Kill(Some(k)), n: MAIN_N[r], words: format!("打倒{} ×{}", KINDS[k].n, MAIN_N[r]) },
                Step { need: Need::Boss(r), n: 1, words: format!("打倒{}", BOSS_N[r]) },
            ],
            r: (MAIN_C[r], MAIN_X[r], MAIN_IT[r].0, MAIN_IT[r].1),
        });
    }
    if let Some(t) = rod_quest(id) {
        let (n, deep, mat, k, coins, xp) = ROD_UP[t];
        let rod = items::ROD + t as Id + 1;
        return Some(Def {
            npc: FISHER,
            t: format!("升級成{}", items::name(rod)),
            st: vec![
                Step { need: Need::Fish(deep), n, words: format!("{}釣到 {n} 條魚", if deep { "在地底湖" } else { "" }) },
                Step { need: Need::Give(mat), n: k, words: format!("帶 {k} 個{}給海吉", items::name(mat)) },
            ],
            r: (coins, xp, rod, 1),
        });
    }
    let rest = id.strip_prefix('d')?;
    let v: Vec<&str> = rest.split('_').collect();
    if v.len() != 4 {
        return None;
    }
    let i: usize = v[0].parse().ok()?;
    let a: i64 = v[2].parse().ok()?;
    let n: u32 = v[3].parse().ok()?;
    if !(1..=30).contains(&n) {
        return None;
    }
    let (need, w, c) = match (i, v[1], a) {
        (1, "harv", -1) => (Need::Harv, format!("收成 {n} 次作物"), 80),
        (1, "cook", -1) => (Need::Cook, format!("做 {n} 道料理"), 90),
        (1, "give", a) if a >= CROP_ITEM0 as i64 && a < CROP_ITEM0 as i64 + CROPS.len() as i64 => {
            let c = &CROPS[(a - CROP_ITEM0 as i64) as usize];
            let coins = ((c.p as f32 * n as f32 * 1.5).round() as u32).clamp(60, 400);
            (Need::Give(a as Id), format!("帶 {n} 個{}給禾吉", items::name(a as Id)), coins)
        }
        (2, "kill", -1) => (Need::Kill(None), format!("打倒 {n} 隻怪物"), 100),
        (2, "kill", a) if REG_MOBS.contains(&(a as usize)) && a >= 0 => {
            let k = a as usize;
            (Need::Kill(Some(k)), format!("打倒 {n} 隻{}", KINDS[k].n), 60 + 20 * KINDS[k].reg.max(0) as u32)
        }
        (3, "feed", -1) => (Need::Feed, format!("餵寵物 {n} 次"), 70),
        (3, "tame", -1) => (Need::Tame, format!("馴服 {n} 隻動物"), 120),
        (FISHER, "fish", -1) => (Need::Fish(false), format!("釣到 {n} 條魚"), 70),
        (FISHER, "give", a) if fish::fish_of(a as Id).is_some() => (Need::Give(a as Id), format!("帶 {n} 條{}給海吉", items::name(a as Id)), 80),
        _ => return None,
    };
    // 漁夫多給幾個蚯蚓
    let (it, k) = if i == FISHER { (items::BAIT0, 3) } else { (0, 0) };
    Some(Def { npc: i, t: w.clone(), st: vec![Step { need, n, words: w }], r: (c, c >> 1, it, k) })
}
/// f0–f2:升到第幾級之前那一級
pub fn rod_quest(id: &str) -> Option<usize> {
    id.strip_prefix('f').and_then(|s| s.parse::<usize>().ok()).filter(|&t| t < ROD_UP.len() && id.len() == 2)
}

fn hash32(v: u32) -> u32 {
    let mut v = (v ^ (v >> 16)).wrapping_mul(0x45d9f3b);
    v = (v ^ (v >> 16)).wrapping_mul(0x45d9f3b);
    v ^ (v >> 16)
}

/// 現在世界的樣子,決定村民今天拜託什麼
pub struct Now<'a> {
    pub day: u32,
    /// 發現的作物(編號)
    pub found: &'a [usize],
    pub peace: bool,
    /// 去過的地區(位元)
    pub reg: u8,
    /// 馴服過幾種
    pub tamed_kinds: u32,
}

/// 村民 i 今天的事(一整天都一樣),沒有就空字串
pub fn daily_id(i: usize, w: &Now) -> String {
    let h = hash32(w.day.wrapping_mul(4).wrapping_add(i as u32));
    let pick = h % 3;
    match i {
        1 => {
            if pick == 2 && !w.found.is_empty() {
                return format!("d1_give_{}_5", CROP_ITEM0 as usize + w.found[(h >> 4) as usize % w.found.len()]);
            }
            if pick == 1 { "d1_cook_-1_2".into() } else { format!("d1_harv_-1_{}", 10 + (h >> 8) % 3 * 2) }
        }
        2 => {
            if w.peace {
                return String::new();
            }
            let rs: Vec<usize> = (0..5).filter(|r| w.reg >> r & 1 != 0).collect();
            if pick == 2 && !rs.is_empty() {
                return format!("d2_kill_{}_4", REG_MOBS[rs[(h >> 4) as usize % rs.len()]]);
            }
            format!("d2_kill_-1_{}", 8 + (h >> 8) % 3 * 2)
        }
        // 鯽魚、鯉魚什麼時候都釣得到
        FISHER => match pick {
            0 => format!("d4_fish_-1_{}", 3 + (h >> 8) % 3),
            1 => format!("d4_give_{}_3", fish::FISH0),
            _ => format!("d4_give_{}_2", fish::FISH0 + 1),
        },
        _ => {
            if w.tamed_kinds > 0 {
                "d3_feed_-1_3".into()
            } else {
                "d3_tame_-1_1".into()
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Quest {
    pub id: String,
    pub step: usize,
    pub n: u32,
}

/// 這個世界的任務
#[derive(Clone, Debug, Default, PartialEq)]
#[derive(bevy::prelude::Resource)]
pub struct Quests {
    pub list: Vec<Quest>,
    /// 主線做完幾章
    pub ch: u32,
    /// 村民 1–4 的事做完的那天
    pub day: [Option<u32>; NPCS.len()],
    /// 漁夫幫你升了幾級釣竿
    pub rod: usize,
    /// 村長的見面禮(雛翼)拿過了
    pub gift: bool,
    /// 村子裡的住戶(folk.rs):編號 → 哪天幫過忙(或收過東西)。沒有 = 還沒說過話
    pub folk: std::collections::BTreeMap<u32, u32>,
}

/// 第一次跟村長說話:你的身世
pub const STORY: &str = "你終於醒了。三天前的夜裡,一道光落在村子外的草原上,我們趕過去,只看到你躺在那裡,手裡握著這對小小的翅膀。\n\n這片大陸以前有五道風,從草原、森林、砂丘、火山、雪原吹上天空。守著這五道風的,是住在雲上的風羽族。後來地底冒出暗核,五個地區的守護獸被它吞掉,變成現在的五隻 Boss,風就斷了,風羽族也再沒人見過。\n\n你背上的印記,跟村裡古書畫的一模一樣。這對雛翼是你的族人留下的,現在只飛得起來一點點。每打倒一隻 Boss 就能取回一道風,用牠留下的素材把翅膀重新鍛造,你就能飛得更快、更高。\n\n收下吧,這是村子給你的見面禮。";
/// 打倒第 r 章的 Boss,回來交任務時村長說的:那道風回來了
pub const WIND: [&str; MAIN] = [
    "大唐傘倒下那一刻,村口的風鈴響了。好多年沒響過了……這是草原的風,它回來了。\n牠留下的破傘紙別丟,拿去鍛造翅膀,你會飛得更高。",
    "你聽,山上的樹全都沙沙響,森林的風回來了。大天狗以前就是守著它的,是暗核讓牠忘了自己是誰。\n牠的羽毛,就用在你的翅膀上吧。",
    "商隊說,砂丘上又有風吹出來的紋路了。砂丘的風把蓋住的路都露了出來。\n你背上的印記,好像比剛醒來那天亮了一點?",
    "火山的煙散了,火山的風把灰都吹到海那邊去了。現在連村子都聞得到草的味道。\n看看你,越來越像古書裡畫的風羽族了。",
    "雪停了。五道風,今天全都吹到村子裡來了。你聽,像不像有很多人在說話?\n不知道風羽族的人,現在在哪裡。",
    "地底下那個磨骨頭的聲音停了。黃泉終於安靜了。\n可是你聽,風沒有停。五道風都往同一個方向吹,好像在找什麼。",
    "原來風找的不是地方,是人。五道風都在等一個能勝過自己的人。\n有人記得它,神社就有名字了。以後那裡也是你的家。",
    "他背上有翅膀?斷掉的翅膀……\n孩子,古書最後一頁寫著,暗核吞掉守護獸之前,先吞掉了風羽族的名字。沒有名字的人就沒有臉。\n昨晚來的那些,恐怕不是妖怪。他們是你的族人,只是忘了自己是誰。",
    "你在那裡看到天亮了?……\n昨天傍晚,村口來了一個背上有翅膀的人,站在那裡看了很久的燈籠。他說他想起來了,他以前住在雲上面。\n孩子,那不就是你來的地方嗎。",
    "……你回來了。還帶了這麼多人。\n我在這個村子等了一輩子,就是想看風羽族再飛過一次。昨天晚上他們排著隊從屋頂上飛過去,每一個人都跟我揮手,還跟我說自己叫什麼名字。\n孩子,你剛醒來那天問我,你是誰。現在你知道了吧。",
];
/// 主線都做完之後村長說的:主線到這裡結束,只留一點光在天的另一邊
pub const AFTER: &str = "想家的時候,就從那座白色的鳥居上去看看。他們給你留了一間房子,門一直開著。\n\n有人說,天氣好的晚上,在天的另一邊還看得到一點光。不知道是誰點的。大概,那又是另一個故事了吧。\n\n祭壇上還留著牠們的影子,比以前更兇,想練身手就去吧。累了記得回來,這裡也是你的家。";
/// 見面禮那張卡片的編號
pub const GIFT: &str = "gift";

impl Quests {
    /// 村民 i 現在有什麼任務給你(空字串:沒有)
    pub fn offer(&self, i: usize, w: &Now) -> String {
        if i == 0 {
            return if self.ch < MAIN as u32 && !self.list.iter().any(|q| q.id.starts_with('m')) { format!("m{}", self.ch) } else { String::new() };
        }
        // 漁夫:先把釣竿升完(一次一級),接了那件還是可以做今天的小事
        if i == FISHER && self.rod < ROD_UP.len() && !self.list.iter().any(|q| q.id.starts_with('f')) {
            return format!("f{}", self.rod);
        }
        if self.day[i] == Some(w.day) || self.list.iter().any(|q| q.id.starts_with(&format!("d{i}_"))) {
            return String::new();
        }
        daily_id(i, w)
    }
    /// 做完了,或剩下的是交出你有的東西
    pub fn ready(q: &Quest, count: &dyn Fn(Id) -> u32) -> bool {
        let Some(d) = def(&q.id) else { return false };
        match d.st.get(q.step) {
            None => true,
            Some(s) => matches!(s.need, Need::Give(id) if count(id) >= s.n),
        }
    }
    /// 頭上:'✓' 有東西可以交、'!' 有事拜託你、' ' 沒有
    pub fn mark(&self, i: usize, w: &Now, count: &dyn Fn(Id) -> u32) -> char {
        if self.list.iter().any(|q| def(&q.id).is_some_and(|d| d.npc == i) && Self::ready(q, count)) {
            '✓'
        } else if (i == 0 && !self.gift) || !self.offer(i, w).is_empty() {
            '!'
        } else {
            ' '
        }
    }
    /// 有算數的事:對得上的步驟往前走。回傳要跳的訊息
    pub fn note(&mut self, e: Ev, n: u32) -> Vec<String> {
        let mut out = Vec::new();
        for q in &mut self.list {
            let Some(d) = def(&q.id) else { continue };
            let Some(s) = d.st.get(q.step) else { continue };
            let hit = match (s.need, e) {
                (Need::Kill(None), Ev::Kill(_)) => true,
                (Need::Kill(Some(k)), Ev::Kill(j)) => k == j,
                (Need::Boss(r), Ev::Boss(j)) => r == j,
                (Need::Sky, Ev::Sky) => true,
                (Need::Harv, Ev::Harv) | (Need::Cook, Ev::Cook) | (Need::Feed, Ev::Feed) | (Need::Tame, Ev::Tame) => true,
                (Need::Fish(deep), Ev::Fish(k)) => crate::fish::deep(k) || !deep,
                _ => false,
            };
            if !hit {
                continue;
            }
            q.n += n;
            if q.n < s.n {
                continue;
            }
            q.step += 1;
            q.n = 0;
            out.push(match d.st.get(q.step) {
                Some(nx) => format!("{}:下一步 {}", d.t, nx.words),
                None => format!("任務完成:{},回去找{}", d.t, NPCS[d.npc].n),
            });
        }
        out
    }
    /// 接下任務
    pub fn accept(&mut self, id: &str) -> Option<String> {
        let d = def(id)?;
        if self.list.iter().any(|q| q.id == id) {
            return None;
        }
        self.list.push(Quest { id: id.to_string(), step: 0, n: 0 });
        Some(format!("接受任務:{}{}", d.t, if d.st.len() > 1 { format!("\n{}", d.st[0].words) } else { String::new() }))
    }
    /// 放棄村民的日常任務
    pub fn drop(&mut self, id: &str) {
        if !id.starts_with('m') {
            self.list.retain(|q| q.id != id);
        }
    }
    /// 第一次到朋友的世界:主線、釣竿、見面禮照自己的;村民每天的任務從頭開始,那裡的住戶也都還沒見過
    pub fn abroad(&mut self) {
        self.list.retain(|q| !q.id.starts_with('d'));
        self.day = Default::default();
        self.folk.clear();
    }
    /// 交任務:拿掉任務、記下;回傳要交出的東西和獎勵(main 扣東西、給獎勵)
    pub fn hand_in(&mut self, id: &str, day: u32, count: &dyn Fn(Id) -> u32) -> Option<(Option<(Id, u32)>, Def)> {
        let k = self.list.iter().position(|q| q.id == id)?;
        if !Self::ready(&self.list[k], count) {
            return None;
        }
        let q = self.list.remove(k);
        let d = def(id)?;
        let give = d.st.get(q.step).and_then(|s| if let Need::Give(i) = s.need { Some((i, s.n)) } else { None });
        if let Some(t) = rod_quest(id) {
            self.rod = self.rod.max(t + 1);
        } else if d.npc > 0 {
            self.day[d.npc] = Some(day);
        } else {
            self.ch = self.ch.max(id[1..].parse::<u32>().unwrap_or(0) + 1).min(MAIN as u32);
        }
        Some((give, d))
    }
    /// 任務的步驟:做完的 ✓、現在的 ▶(後面接進度)、還沒的 ·
    pub fn steps(q: &Quest, count: &dyn Fn(Id) -> u32) -> Vec<String> {
        let Some(d) = def(&q.id) else { return vec![] };
        d.st.iter()
            .enumerate()
            .map(|(k, s)| {
                let mark = if k < q.step { "✓ " } else if k == q.step { "▶ " } else { "· " };
                let more = if k != q.step {
                    String::new()
                } else if let Need::Give(id) = s.need {
                    format!("(背包裡有 {} 個)", count(id))
                } else if s.n > 1 {
                    format!("({} / {})", q.n, s.n)
                } else {
                    String::new()
                };
                format!("{mark}{}{more}", s.words)
            })
            .collect()
    }
    /// 地圖下面那行:你正在做的任務(村長的先)
    pub fn hud(&self, count: &dyn Fn(Id) -> u32) -> String {
        let Some(q) = self.list.iter().find(|q| q.id.starts_with('m')).or(self.list.first()) else { return String::new() };
        let Some(d) = def(&q.id) else { return String::new() };
        let what = if Self::ready(q, count) {
            format!("回去找{}", NPCS[d.npc].n)
        } else {
            let s = &d.st[q.step];
            if s.n > 1 && !matches!(s.need, Need::Give(_)) { format!("{} {}/{}", s.words, q.n, s.n) } else { s.words.clone() }
        };
        let more = if self.list.len() > 1 { format!("  +{}", self.list.len() - 1) } else { String::new() };
        format!("任務:{what}{more}")
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("quest1\n{}\n", self.ch);
        s += &format!("{}\n", (1..NPCS.len()).map(|i| self.day[i].map_or("-".to_string(), |d| d.to_string())).collect::<Vec<_>>().join(" "));
        for q in &self.list {
            s += &format!("{} {} {}\n", q.id, q.step, q.n);
        }
        if self.gift {
            s += "gift\n";
        }
        if self.rod > 0 {
            s += &format!("rod {}\n", self.rod);
        }
        for (id, day) in &self.folk {
            s += &format!("folk {id} {day}\n");
        }
        s
    }
    pub fn from_text(t: &str) -> Quests {
        let mut out = Quests::default();
        let mut l = t.lines();
        if l.next() != Some("quest1") {
            return out;
        }
        out.ch = l.next().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0).min(MAIN as u32);
        if let Some(days) = l.next() {
            for (k, d) in days.split_whitespace().take(NPCS.len() - 1).enumerate() {
                out.day[k + 1] = d.parse().ok();
            }
        }
        for line in l {
            if line.trim() == GIFT {
                out.gift = true;
                continue;
            }
            let v: Vec<&str> = line.split_whitespace().collect();
            if v.len() == 2 && v[0] == "rod" {
                out.rod = v[1].parse().unwrap_or(0).min(ROD_UP.len());
            }
            if let ["folk", id, day] = v[..]
                && let (Ok(id), Ok(day)) = (id.parse(), day.parse())
            {
                out.folk.insert(id, day);
                continue;
            }
            if v.len() == 3
                && let Some(d) = def(v[0])
                && !out.list.iter().any(|q| q.id == v[0])
            {
                let step = v[1].parse::<usize>().unwrap_or(0).min(d.st.len());
                out.list.push(Quest { id: v[0].to_string(), step, n: v[2].parse().unwrap_or(0) });
            }
        }
        out
    }
}

/// 召喚石的材料,寫成一句
pub fn stone_recipe(r: usize) -> String {
    items::RECIPES
        .iter()
        .find(|c| c.out.0 == BOSS0 + r as Id)
        .map(|c| c.ins.iter().map(|&(id, n)| format!("{}×{n}", items::name(id))).collect::<Vec<_>>().join(" + "))
        .unwrap_or_default()
}

/// 對話框:村民說的話,和任務卡片
pub struct Card {
    pub id: String,
    /// 按鈕:'o' 接受、'i' 交任務、'n' 放棄、'b' 買東西;' ' 不能按
    pub act: char,
    pub title: String,
    pub steps: Vec<String>,
    pub reward: String,
    pub verb: String,
}

pub fn reward_text(r: (u32, u32, Id, u16), job: bool) -> String {
    let mut s = format!("金幣 {}", r.0);
    if job {
        s += &format!(" · 經驗 {}", r.1);
    }
    if r.2 != 0 {
        s += &format!(" · {}×{}", items::name(r.2), r.3);
    }
    s
}

/// 跟村民 i 說話:(他說的話, 卡片)
pub fn talk(q: &Quests, i: usize, w: &Now, creative: bool, job: bool, count: &dyn Fn(Id) -> u32, dun_hint: &dyn Fn(usize) -> String) -> (String, Vec<Card>) {
    let nn = &NPCS[i];
    // 第一次跟村長說話:講你的身世,送你雛翼
    if i == 0 && !creative && !q.gift {
        let w = &crate::wings::TIERS[0];
        let card = Card {
            id: GIFT.into(),
            act: 'o',
            title: "村長的見面禮".into(),
            steps: vec![
                format!("{}:戴在「{}」那一格,{}", w.n, crate::gear::part_name(crate::gear::BACK_PART), crate::wings::keys_text()),
                format!("速度 {},最高離地 {} 格。打倒 Boss 後用牠的素材鍛造更好的翅膀", w.speed, w.up),
            ],
            reward: format!("{} ×1", w.n),
            verb: "收下".into(),
        };
        return (STORY.into(), vec![card]);
    }
    let mut say = nn.hi.to_string();
    let mut cards = Vec::new();
    let mine: Vec<&Quest> = q.list.iter().filter(|o| def(&o.id).is_some_and(|d| d.npc == i)).collect();
    let off = if creative { String::new() } else { q.offer(i, w) };
    for o in &mine {
        let d = def(&o.id).unwrap();
        let r = if i == 0 { o.id[1..].parse::<usize>().unwrap_or(0) } else { 0 };
        if Quests::ready(o, count) {
            let st = d.st.get(o.step);
            say = if st.is_some() {
                "你帶來了?太好了!".into()
            } else if i > 0 {
                "幫了大忙,謝謝你!".into()
            } else {
                WIND[r].into()
            };
            let verb = match st {
                Some(s) => format!("交出{}×{}", if let Need::Give(id) = s.need { items::name(id) } else { "" }, s.n),
                None => "交任務".into(),
            };
            cards.push(Card { id: o.id.clone(), act: 'i', title: d.t.clone(), steps: Quests::steps(o, count), reward: reward_text(d.r, job), verb });
        } else {
            say = if i > 0 {
                "慢慢來,不急。".into()
            } else if r == SKY {
                if o.step == 0 { format!("風往哪裡吹,你就往哪裡走。按 {},它會帶你去。", crate::bind::Act::Wind.name()) } else { "神社裡有一面鏡子?書上說,站在前面的人會看見自己。……那就看看你自己吧。".into() }
            } else if r == HEAVEN {
                if o.step == 0 { "村子的盡頭,神社後面那座白色的鳥居。風會托著你上去,別怕。".into() } else if w.peace { "和平模式裡牠們不會出來。在設定關掉再上去。".into() } else { "五座島,五道風。你以前把它們一道一道帶回來,現在換它們幫你了。".into() }
            } else if r == DUSK {
                if o.step == 0 { "神社後面,黑色的鳥居。這一次走進去。天黑的時候,記得燈會照著你。".into() } else if w.peace { "和平模式裡影子不會出來,燈也叫不醒他們。在設定關掉再去。".into() } else { "光照得到的地方,他們進不來。把他們引到燈旁邊,他們就會想起自己是誰。".into() }
            } else if r == WALK {
                if o.step == 0 { "神社最後面,那座黑色的鳥居。只看一眼就回來,別走進去。".into() } else if w.peace { "和平模式裡他們不會來。在設定關掉,天黑後待在村子裡。".into() } else { "他們往村子來了?……我把大家都叫進屋裡。天黑以後,你守在廣場上,我會把燈點著。".into() }
            } else {
                let mut s = format!("「{}」還在{}作亂,拜託你了。", BOSS_N[r], region(r));
                if o.step > 0 {
                    s += &format!("召喚石:{},帶到{}的祭壇右鍵叫出來。{}", stone_recipe(r), region(r), dun_hint(r));
                }
                s
            };
            let (act, verb) = if i > 0 { ('n', "放棄這個任務") } else { (' ', "進行中") };
            cards.push(Card { id: o.id.clone(), act, title: d.t.clone(), steps: Quests::steps(o, count), reward: reward_text(d.r, job), verb: verb.into() });
        }
    }
    if !off.is_empty()
        && let Some(d) = def(&off)
    {
        if mine.is_empty() {
            say = if let Some(t) = rod_quest(&off) {
                ROD_TXT[t].into()
            } else if i > 0 {
                format!("{}今天能幫我個忙嗎?", nn.hi)
            } else {
                let r = off[1..].parse::<usize>().unwrap_or(0);
                if r >= SKY { MAIN_TXT[r].into() } else { format!(
                    "{}打倒{}收集素材,做成召喚石,在{}的祭壇把牠叫出來。召喚石:{}。{}{}",
                    MAIN_TXT[r],
                    KINDS[main_mob(r)].n,
                    region(r),
                    stone_recipe(r),
                    dun_hint(r),
                    if w.peace { "(現在是和平模式,沒有怪物:在設定關掉才打得到)" } else { "" }
                ) }
            };
        }
        let fake = Quest { id: off.clone(), step: 0, n: 0 };
        cards.push(Card { id: off.clone(), act: 'o', title: d.t.clone(), steps: Quests::steps(&fake, count), reward: reward_text(d.r, job), verb: "接受".into() });
    }
    if creative {
        say = "創造模式不能接任務,切回生存模式再來吧。".into();
    } else if i == 0 && q.ch >= MAIN as u32 && mine.is_empty() {
        say = AFTER.into();
    } else if i > 0 && mine.is_empty() && off.is_empty() {
        say = if q.day[i] == Some(w.day) { "今天辛苦了,明天再來找我吧。".into() } else { "和平模式沒有怪物,今天沒有委託。".into() };
    }
    // 漁夫賣的東西:一列一樣
    if i == FISHER && !creative {
        let mut shop = vec![(items::ROD, 1, 30, "拿著它對水右鍵拋竿")];
        shop.extend(fish::BAITS.iter().enumerate().map(|(k, b)| (items::BAIT0 + k as Id, fish::PACK, b.p, b.d)));
        cards.extend(shop.into_iter().map(|(id, n, p, d)| Card {
            id: format!("{id} {n} {p}"),
            act: 'b',
            title: if n > 1 { format!("{} ×{n}", items::name(id)) } else { items::name(id).into() },
            steps: vec![d.into()],
            reward: String::new(),
            verb: format!("買 · {p} 元"),
        }));
    }
    (say, cards)
}

/// 村民站的地方(也是村民實體上的 Component,跟 people::Person 一起)
#[derive(Clone, Copy, Debug, PartialEq, bevy::prelude::Component)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub a: f32,
}

/// 這一欄站得住人的地方(空曠、天然的地上),沒有就是 None
pub(crate) fn stand(w: &World, x: i32, z: i32) -> Option<i32> {
    let mut y = CH - 1;
    while y > 0 && !solid(w.get(x, y, z)) {
        y -= 1;
    }
    y += 1;
    let at = w.get(x, y, z);
    let ok = y < CH - 3
        && matches!(w.get(x, y - 1, z), GRASS | DIRT | SAND | SNOWB | GRAVEL | PAVING | STONE)
        && (at == AIR || at == TALL)
        && w.get(x, y + 1, z) == AIR;
    ok.then_some(y)
}

/// 漁夫站在離出生點最近、釣得到魚的水邊(60 格內)
fn shore(w: &World, others: &[Spot]) -> Option<Spot> {
    let water = |x: i32, z: i32| w.get(x, WATER_LVL, z) == WATER && w.get(x, WATER_LVL - 1, z) == WATER;
    let mut best: Option<(i32, Spot)> = None;
    for z in -60..=60 {
        for x in -60..=60 {
            let d = x * x + z * z;
            if d > 3600 || best.is_some_and(|b| b.0 <= d) || !(-2..=2).any(|k| water(x + k, z) || water(x, z + k)) {
                continue;
            }
            let Some(y) = stand(w, x, z).filter(|&y| y <= WATER_LVL + 3) else { continue };
            let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
            if others.iter().all(|o| (o.x - fx).hypot(o.z - fz) >= 4.0) {
                best = Some((d, Spot { x: fx, y: y as f32, z: fz, a: (-fx).atan2(-fz) }));
            }
        }
    }
    best.map(|b| b.1)
}

/// 每個人在出生點附近空曠、天然的地上,各在自己那一邊;漁夫在水邊。out:已經站好的(舊世界只有四個人)
pub fn place(w: &World, mut out: Vec<Spot>) -> Vec<Spot> {
    for i in out.len()..NPCS.len() {
        if i == FISHER
            && let Some(s) = shore(w, &out)
        {
            out.push(s);
            continue;
        }
        'find: for r in 6..=18 {
            for s in 0..12 {
                let an = i as f32 * 1.5708 + 0.8 + (s >> 1) as f32 * if s & 1 == 1 { 0.22 } else { -0.22 };
                let (x, z) = ((an.cos() * r as f32).floor() as i32, (an.sin() * r as f32).floor() as i32);
                let Some(y) = stand(w, x, z) else { continue };
                let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
                if out.iter().any(|o| (o.x - fx).hypot(o.z - fz) < 4.0) {
                    continue;
                }
                out.push(Spot { x: fx, y: y as f32, z: fz, a: (-fx).atan2(-fz) });
                break 'find;
            }
        }
    }
    out
}

pub fn spots_text(l: &[Spot]) -> String {
    l.iter().map(|s| format!("{:.2} {:.2} {:.2}\n", s.x, s.y, s.z)).collect()
}
pub fn spots_from(t: &str) -> Vec<Spot> {
    t.lines()
        .filter_map(|l| {
            let v: Vec<f32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            (v.len() == 3 && v.iter().all(|x| x.is_finite())).then(|| Spot { x: v[0], y: v[1], z: v[2], a: (-v[0]).atan2(-v[2]) })
        })
        .take(NPCS.len())
        .collect()
}
