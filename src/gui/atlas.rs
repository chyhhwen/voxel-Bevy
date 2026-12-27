//! 大地圖(按 M):看過的地方都記得,拖著看、滾輪放大縮小,點一下插旗子(marks.rs),點祠傳過去(shrine.rs)。
//! 看過的區塊一塊記 8 × 8 個顏色(2 格一個),就是最後看到的樣子;沒看過的地方是暗的。
//! 自己的世界存在 map.txt、marks.txt;朋友的世界存在 map-種子.txt、marks-種子.txt,下次再去還在。

use std::collections::HashMap;
use std::path::Path;

use base64::Engine;
use base64::prelude::BASE64_STANDARD_NO_PAD as B64;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};

use crate::jobs::Page;
use crate::marks::{self, COLS, MAX, Mark};
use crate::minimap::{Canvas, Mini, colour, image};
use crate::petui::{Named, finish_rename, start_rename};
use crate::shrine::{self, Shrine};
use crate::talkui::TalkHit;
use crate::typein::{TypeSpot, shown};
use crate::ui::{Hit, Inv, UiFont};
use crate::world::{CW, ChunkPos, World, split};
use crate::{Game, Me, theme};

/// 一塊一邊記幾個顏色、一個顏色是幾格
const N: usize = 8;
const STEP: i32 = CW / N as i32;
/// 畫面上幾個點畫一個像素;放大到最大、縮到最小時一個像素是幾格
const DOT: f32 = 2.0;
const ZOOM: [f32; 5] = [0.5, 1.0, 2.0, 4.0, 8.0];
/// 沒看過的地方,和上面每 128 格一條的格線
const DARK: [u8; 3] = [34, 38, 50];
const LINE: [u8; 3] = [44, 49, 63];

/// 地圖上點得到的東西:第幾支旗子、哪一座祠
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Flag(usize),
    Shrine([i32; 3]),
}

/// 顏色用 5、6、5 位元存
type Tile = [u16; N * N];

#[derive(Resource, Default)]
pub struct Atlas {
    /// 朋友的世界:那個世界的種子
    friend: Option<u32>,
    tiles: HashMap<ChunkPos, Tile>,
    pub marks: Vec<Mark>,
    /// 還沒寫進硬碟的
    changed: bool,
    /// 等著記的區塊:載入的那些輪流記,全部記完再從頭
    queue: Vec<ChunkPos>,
    img: Handle<Image>,
    /// 上次畫的時候地圖有幾個像素
    size: Vec2,
    /// 畫面中間是世界的哪裡、ZOOM 的第幾個、多久沒畫了
    at: Vec2,
    zoom: usize,
    t: f32,
    /// 按住地圖:上一格滑鼠在哪、有沒有拖動過
    hold: Option<(Vec2, bool)>,
    /// 點了什麼
    pub sel: Option<Pick>,
    /// 請風帶去哪一支旗子(位置;不存檔)。wind::call 看到換了就開始吹
    pub to: Option<[i32; 2]>,
}

fn pack(c: [u8; 3]) -> u16 {
    (c[0] as u16 >> 3) << 11 | (c[1] as u16 >> 2) << 5 | c[2] as u16 >> 3
}
fn unpack(v: u16) -> [u8; 3] {
    [(v >> 11 << 3) as u8, (v >> 5 << 2) as u8, (v << 3) as u8]
}

/// 一行一塊:x z 顏色
fn tiles_text(t: &HashMap<ChunkPos, Tile>) -> String {
    let mut s = String::with_capacity(t.len() * 190);
    for (cp, t) in t {
        let b: Vec<u8> = t.iter().flat_map(|v| v.to_le_bytes()).collect();
        s += &format!("{} {} ", cp.0, cp.1);
        B64.encode_string(b, &mut s);
        s.push('\n');
    }
    s
}
fn tiles_from(t: &str) -> HashMap<ChunkPos, Tile> {
    let one = |l: &str| {
        let mut it = l.split(' ');
        let cp = (it.next()?.parse().ok()?, it.next()?.parse().ok()?);
        let b: [u8; N * N * 2] = B64.decode(it.next()?).ok()?.try_into().ok()?;
        Some((cp, std::array::from_fn(|k| u16::from_le_bytes([b[k * 2], b[k * 2 + 1]]))))
    };
    t.lines().filter_map(one).collect()
}

impl Atlas {
    fn file(&self, name: &str) -> String {
        self.friend.map_or(format!("{name}.txt"), |s| format!("{name}-{s}.txt"))
    }
    /// 換成這個世界的(friend:在朋友的世界,那個世界的種子)
    pub fn load(&mut self, dir: &Path, friend: Option<u32>) {
        *self = Atlas { friend, img: std::mem::take(&mut self.img), ..default() };
        let read = |name| crate::save::load_text(dir, &self.file(name)).unwrap_or_default();
        (self.tiles, self.marks) = (tiles_from(&read("map")), marks::from_text(&read("marks")));
    }
    pub fn save(&mut self, dir: &Path) {
        if std::mem::take(&mut self.changed) {
            crate::save::text_later(dir, &self.file("map"), tiles_text(&self.tiles));
            crate::save::text_later(dir, &self.file("marks"), marks::to_text(&self.marks));
        }
    }
    fn seen(&self, x: i32, z: i32) -> bool {
        self.tiles.contains_key(&split(x, z).0)
    }
    /// 記一塊;沒載入的不動
    pub fn note(&mut self, world: &World, sea: usize, cols: &[[u8; 3]], cp: ChunkPos) {
        if !world.chunks.contains_key(&cp) {
            return;
        }
        let at = |k: usize| (cp.0 * CW + (k % N) as i32 * STEP, cp.1 * CW + (k / N) as i32 * STEP);
        let t: Tile = std::array::from_fn(|k| pack(colour(world, sea, cols, at(k).0, at(k).1)));
        self.changed |= self.tiles.insert(cp, t) != Some(t);
    }
    /// 一個像素幾格
    fn scale(&self) -> f32 {
        ZOOM[self.zoom]
    }
    /// 地圖上的點(從左上角算,w × h 像素)是世界的哪裡,和反過來
    fn world_at(&self, p: Vec2, size: Vec2) -> Vec2 {
        self.at + (p - size / 2.0) * self.scale()
    }
    fn dot_at(&self, x: f32, z: f32, size: Vec2) -> Vec2 {
        (Vec2::new(x, z) - self.at) / self.scale() + size / 2.0
    }
    /// 名字寫在哪裡(在它的右邊;畫面外的不寫)
    fn name_at(&self, k: Pick) -> (Val, Val, Visibility) {
        let mid = |x: i32, z: i32| self.dot_at(x as f32 + 0.5, z as f32 + 0.5, self.size);
        let at = match k {
            Pick::Flag(k) => self.marks.get(k).map(|m| mid(m.x, m.z)),
            Pick::Shrine(p) => Some(mid(p[0], p[2]) + Vec2::new(-4.0, 5.0)),
        };
        match at.filter(|q| q.cmpge(Vec2::ZERO).all() && q.cmple(self.size).all()) {
            Some(q) => (px((q.x + 12.0) * DOT), px((q.y - 12.0) * DOT), Visibility::Inherited),
            None => (Val::Auto, Val::Auto, Visibility::Hidden),
        }
    }
    /// 點到什麼:旗子在祠上面,後面插的在上面
    fn pick(&self, p: Vec2, size: Vec2, shrines: &[Shrine]) -> Option<Pick> {
        let off = |x: i32, z: i32| p - self.dot_at(x as f32 + 0.5, z as f32 + 0.5, size);
        let flag = self.marks.iter().rposition(|m| {
            let d = off(m.x, m.z);
            (-2.0..11.0).contains(&d.x) && (-13.0..3.0).contains(&d.y)
        });
        let shrine = || shrines.iter().rfind(|s| off(s.p[0], s.p[2]).abs().max_element() <= 6.0);
        flag.map(Pick::Flag).or_else(|| shrine().map(|s| Pick::Shrine(s.p)))
    }
}

/// 地圖那一塊(圖貼在上面),和旗子、祠旁邊的名字
#[derive(Component)]
pub struct MapNode;
#[derive(Component)]
pub struct MapName(Pick);

/// 地圖有幾個像素
fn dots(node: &ComputedNode) -> Vec2 {
    (node.size * node.inverse_scale_factor / DOT).round().max(Vec2::ONE)
}

pub fn setup(commands: &mut Commands, images: &mut Assets<Image>, dir: &Path) {
    let mut a = Atlas { img: images.add(image(1, 1)), ..default() };
    a.load(dir, None);
    commands.insert_resource(a);
}

/// 打開大地圖,自己在正中間
pub fn open(inv: &mut Inv, g: &mut Game, me: &Me, cursor: &mut CursorOptions) {
    crate::jobs::open_page(inv, cursor, Page::Map);
    inv.chest = None;
    let a = &mut *g.atlas;
    (a.at, a.sel, a.hold, a.t) = (Vec2::new(me.body.pos[0], me.body.pos[2]), None, None, 0.0);
    a.zoom = a.zoom.max(1);
}

/// 一秒記兩百塊,載入的大約一秒一輪;還沒記過的先記
pub fn record(time: Res<Time>, world: Res<World>, clock: Res<crate::Clock>, mini: Res<Mini>, mut atlas: ResMut<Atlas>) {
    if atlas.queue.is_empty() {
        let a = &mut *atlas;
        a.queue.extend(world.chunks.keys());
        a.queue.sort_unstable_by_key(|cp| !a.tiles.contains_key(cp));
    }
    for _ in 0..((time.delta_secs() * 200.0).ceil() as usize).min(8) {
        if let Some(cp) = atlas.queue.pop() {
            atlas.note(&world, clock.season(), mini.cols(), cp);
        }
    }
}

/// 大地圖上的滑鼠:拖著看、滾輪放大縮小、點一下插旗子或選旗子
pub fn mouse(mouse: Res<ButtonInput<MouseButton>>, scroll: Res<AccumulatedMouseScroll>, mut window: Single<&mut Window, With<PrimaryWindow>>, map: Query<(&ComputedNode, &UiGlobalTransform), With<MapNode>>, mut inv: ResMut<Inv>, mut g: Game, mut last: Local<f32>) {
    let (Ok((node, tf)), Some(p), true) = (map.single(), window.physical_cursor_position(), inv.open && inv.page == Page::Map) else {
        g.atlas.hold = None;
        return;
    };
    let size = dots(node);
    if node.size.min_element() <= 0.0 {
        return; // 剛打開,還沒排好位置
    }
    let q = ((p - tf.translation) / node.size + 0.5) * size;
    let inside = node.contains_point(*tf, p);
    let now = inv.clock_now();
    // 一下滾很多格也只換一級
    if inside && scroll.delta.y != 0.0 && (now - *last).abs() > 0.08 {
        *last = now;
        let a = &mut *g.atlas;
        let old = a.world_at(q, size);
        a.zoom = if scroll.delta.y > 0.0 { a.zoom.saturating_sub(1) } else { (a.zoom + 1).min(ZOOM.len() - 1) };
        a.at += old - a.world_at(q, size); // 滑鼠指著的地方不動
        a.t = 0.0;
    }
    if inside && mouse.just_pressed(MouseButton::Left) {
        g.atlas.hold = Some((q, false));
    }
    let Some((from, moved)) = g.atlas.hold else { return };
    let moved = moved || (q - from).length() > 3.0;
    if mouse.pressed(MouseButton::Left) {
        if moved {
            let a = &mut *g.atlas;
            a.at -= (q - from) * a.scale();
            (a.hold, a.t) = (Some((q, true)), 0.0);
        }
        return;
    }
    g.atlas.hold = None;
    if !moved {
        click(q, size, &mut inv, &mut g, &mut window);
    }
}

/// 點了地圖上的 q:旗子、祠就選它;選著別的就放開;不然插一支新的,接著打名字
fn click(q: Vec2, size: Vec2, inv: &mut Inv, g: &mut Game, window: &mut Window) {
    finish_rename(inv, &mut g.pets.pen(), &mut g.atlas, window, true);
    inv.dirty = true;
    let a = &mut *g.atlas;
    a.t = 0.0;
    let (hit, old) = (a.pick(q, size, &g.story.shrines), a.sel.take());
    if hit.is_some() || old.is_some() {
        a.sel = hit;
        return;
    }
    let w = a.world_at(q, size).floor().as_ivec2();
    if !marks::add(&mut a.marks, w.x, w.y, g.terrain.0.region_at_world(w.x, w.y) as usize) {
        inv.show_hint("旗子插滿了,先刪掉一支", 2.0);
        return;
    }
    a.changed = true;
    let k = a.marks.len() - 1;
    a.sel = Some(Pick::Flag(k));
    start_rename(inv, Named::Mark(k), String::new(), window);
}

/// 選著的旗子改名
pub fn rename(a: &mut Atlas, k: usize, s: &str) {
    marks::rename(&mut a.marks, k, s);
    a.changed = true;
}

/// 把地圖和上面的記號畫出來:動了馬上畫,不然每 0.1 秒一次
pub fn draw(time: Res<Time>, inv: Res<Inv>, story: Res<crate::Story>, me: Single<&Me>, map: Query<&ComputedNode, With<MapNode>>, mut names: Query<(&MapName, &mut Node, &mut Visibility)>, mut atlas: ResMut<Atlas>, mut images: ResMut<Assets<Image>>) {
    let a = &mut *atlas;
    a.t -= time.delta_secs();
    let Ok(node) = map.single() else { return };
    if a.t > 0.0 || !inv.open || node.size.min_element() <= 0.0 {
        return;
    }
    a.t = 0.1;
    let size = dots(node);
    a.size = size;
    let (w, h) = (size.x as usize, size.y as usize);
    let Some(mut img) = images.get_mut(&a.img) else { return };
    if (img.width() as usize, img.height() as usize) != (w, h) {
        *img = image(w, h);
    }
    let Some(data) = img.data.as_mut() else { return };
    let mut cv = Canvas { px: data, w, h };
    ground(a, &mut cv);
    let p = me.body.pos;
    let dot = |x: f32, z: f32| a.dot_at(x, z, size);
    let mid = |x: i32, z: i32| dot(x as f32 + 0.5, z as f32 + 0.5);
    for [x, _, z] in story.villages.iter().filter(|v| a.seen(v[0], v[2])) {
        cv.village(mid(*x, *z));
    }
    for d in story.dungeons.iter().filter(|d| a.seen(d.e[0], d.e[2])) {
        cv.dungeon(mid(d.e[0], d.e[2]));
    }
    // 祠沒看過也畫:清單本來就大家共用
    for s in &story.shrines {
        cv.shrine(mid(s.p[0], s.p[2]), a.sel == Some(Pick::Shrine(s.p)));
    }
    for r in story.arenas.iter().filter(|r| a.seen(r.a[0], r.a[2])) {
        cv.arena(mid(r.a[0], r.a[2]));
    }
    for [x, z] in crate::treasure::marks(&inv, p) {
        cv.cross(mid(x, z).clamp(Vec2::splat(9.0), size - 9.0));
    }
    for (k, m) in a.marks.iter().enumerate() {
        cv.flag(mid(m.x, m.z), COLS[m.c], a.sel == Some(Pick::Flag(k)));
    }
    cv.arrow(dot(p[0], p[2]), me.yaw);
    for (n, mut node, mut vis) in &mut names {
        (node.left, node.top, *vis) = a.name_at(n.0);
    }
}

/// 地面:一排一排畫,同一塊只查一次
fn ground(a: &Atlas, cv: &mut Canvas) {
    let size = Vec2::new(cv.w as f32, cv.h as f32);
    let cell = |v: f32| (v.floor() as i32).div_euclid(STEP);
    let xs: Vec<i32> = (0..cv.w).map(|i| cell(a.world_at(Vec2::new(i as f32 + 0.5, 0.0), size).x)).collect();
    let line = |c: i32| c.rem_euclid(128 / STEP) == 0;
    for j in 0..cv.h {
        let cz = cell(a.world_at(Vec2::new(0.0, j as f32 + 0.5), size).y);
        let mut now: (Option<i32>, Option<&Tile>) = (None, None);
        for (i, &cx) in xs.iter().enumerate() {
            let tx = cx.div_euclid(N as i32);
            if now.0 != Some(tx) {
                now = (Some(tx), a.tiles.get(&(tx, cz.div_euclid(N as i32))));
            }
            let c = match now.1 {
                Some(t) => unpack(t[cz.rem_euclid(N as i32) as usize * N + cx.rem_euclid(N as i32) as usize]),
                None if line(cx) || line(cz) => LINE,
                None => DARK,
            };
            let o = (j * cv.w + i) * 4;
            cv.px[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

/// 地圖下面那排的按鈕
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MapHit {
    Home,
    Rename,
    Del,
    /// 讓風帶我去這支旗子;再按一次不要了
    Lead,
}

pub fn press(h: MapHit, inv: &mut Inv, g: &mut Game, me: &Me, window: &mut Window) {
    if h == MapHit::Rename && inv.rename.is_some() {
        return;
    }
    finish_rename(inv, &mut g.pets.pen(), &mut g.atlas, window, true);
    inv.dirty = true;
    let a = &mut *g.atlas;
    a.t = 0.0;
    match (h, a.sel) {
        (MapHit::Home, _) => a.at = Vec2::new(me.body.pos[0], me.body.pos[2]),
        (MapHit::Rename, Some(Pick::Flag(k))) if k < a.marks.len() => start_rename(inv, Named::Mark(k), a.marks[k].n.clone(), window),
        (MapHit::Del, Some(Pick::Flag(k))) if k < a.marks.len() => {
            let m = a.marks.remove(k);
            a.to = a.to.filter(|&p| p != [m.x, m.z]);
            (a.sel, a.changed) = (None, true);
        }
        (MapHit::Lead, Some(Pick::Flag(k))) if k < a.marks.len() => {
            let p = [a.marks[k].x, a.marks[k].z];
            a.to = if a.to == Some(p) { None } else { Some(p) };
        }
        _ => {}
    }
}

pub fn panel(p: &mut ChildSpawnerCommands, inv: &Inv, g: &Game, me: [f32; 3], font: &UiFont) {
    let text = |c: &mut ChildSpawnerCommands, s: String, size: f32, col: Color| {
        c.spawn((Text::new(s), font.tf(size), TextColor(col)));
    };
    let a = &g.atlas;
    p.spawn((Node { width: vw(78), height: vh(74), overflow: Overflow::clip(), ..default() }, ImageNode::new(a.img.clone()).with_mode(NodeImageMode::Stretch), MapNode)).with_children(|c| {
        let flags = a.marks.iter().enumerate().map(|(k, m)| (Pick::Flag(k), &m.n));
        for (k, n) in g.story.shrines.iter().map(|s| (Pick::Shrine(s.p), &s.n)).chain(flags) {
            let (left, top, vis) = a.name_at(k);
            c.spawn((
                Node { position_type: PositionType::Absolute, left, top, padding: UiRect::axes(px(5), px(1)), border_radius: BorderRadius::all(px(4)), ..default() },
                BackgroundColor(Color::srgba(0.05, 0.05, 0.08, 0.6)),
                vis,
                MapName(k),
            ))
            .with_children(|c| text(c, n.clone(), 15.0, Color::WHITE));
        }
    });
    p.spawn(Node { width: vw(78), height: px(theme::BTN_H), align_items: AlignItems::Center, column_gap: px(12), ..default() }).with_children(|r| {
        let far = |x: i32, z: i32| {
            let (dx, dz) = (x as f32 - me[0], z as f32 - me[2]);
            format!("往{}約 {} 格", crate::arena::dir8(dx, dz), dx.hypot(dz).round() as i32)
        };
        if let Some(Pick::Shrine(p)) = a.sel
            && let Some(s) = g.story.shrines.iter().find(|s| s.p == p)
        {
            text(r, s.n.clone(), 18.0, theme::INK);
            text(r, format!("{},{} 點魔力", far(p[0], p[2]), shrine::COST as i32), 16.0, theme::DIM);
            theme::button(r, font, "傳過去", Hit::Talk(TalkHit::Warp(p)), true);
        } else if let Some(Pick::Flag(k)) = a.sel
            && let Some(m) = a.marks.get(k)
        {
            let [cr, cg, cb] = COLS[m.c];
            r.spawn((Node { width: px(14), height: px(14), border_radius: BorderRadius::all(px(3)), ..default() }, BackgroundColor(Color::srgb_u8(cr, cg, cb))));
            let edit = inv.rename.as_ref().filter(|r| r.0 == Named::Mark(k));
            let mut name = r.spawn((
                Node { padding: UiRect::axes(px(6), px(2)), min_width: px(90), border_radius: BorderRadius::all(px(3)), ..default() },
                BackgroundColor(theme::WELL),
                Hit::Map(MapHit::Rename),
            ));
            let (s, col) = edit.map_or((m.n.clone(), theme::INK), |(_, s)| (shown(s, &inv.pre), theme::GOLD));
            name.with_children(|n| text(n, s, 18.0, col));
            if edit.is_some() {
                name.insert(TypeSpot);
            }
            let tip = if edit.is_some() { "打名字,Enter 存".into() } else { format!("{},點名字可以改", far(m.x, m.z)) };
            text(r, tip, 16.0, theme::DIM);
            if g.story.boss_beaten != 0 {
                let on = a.to == Some([m.x, m.z]);
                theme::button(r, font, if on { "不用帶路了" } else { "讓風帶路" }, Hit::Map(MapHit::Lead), !on);
            }
            theme::button(r, font, "刪掉旗子", Hit::Map(MapHit::Del), false);
        } else {
            text(r, format!("點一下插旗子,拖著移動,滾輪放大   旗子 {}/{MAX}", a.marks.len()), 16.0, theme::DIM);
        }
        r.spawn(Node { flex_grow: 1.0, ..default() });
        theme::button(r, font, "回到我這裡", Hit::Map(MapHit::Home), false);
    });
}
