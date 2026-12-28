"""在遊戲的複本上加錄影功能:錄影程式 recorder.rs,加上遊戲裡幾個要接的地方。

只改 target/trailer/game 那份複本,不碰你的 src/。遊戲改過以後,要是哪一段對不上,
會停下來說是哪個檔,照新的程式改下面那一條就好。
"""
import shutil
import sys

from lib import HERE

# (檔案, 原本的字, 換成什麼)。原本的字在檔案裡要剛好出現一次
EDITS = [
    # 換個名字,才不會蓋掉遊戲自己的執行檔
    ('Cargo.toml', 'name = "voxel-desktop"', 'name = "voxel-trailer"'),
    ('Cargo.toml', '[profile.dev.package.voxel-desktop]', '[profile.dev.package.voxel-trailer]'),
    ('Cargo.lock', 'name = "voxel-desktop"', 'name = "voxel-trailer"'),
    ('src/dev/mod.rs', 'pub mod demo;\n', 'pub mod demo;\npub mod trailer;\n'),
    # 不開視窗、不出聲,直接從「在玩」開始
    ('src/main.rs', 'use dev::demo;', 'use dev::{demo, trailer};'),
    ('src/main.rs',
     '    App::new()\n        .add_plugins((\n            DefaultPlugins.set(WindowPlugin {',
     '    let mut app = App::new();\n    app\n        .add_plugins((\n'
     '            if trailer::on() { trailer::plugins() } else { DefaultPlugins.set(WindowPlugin {'),
    ('src/main.rs',
     '            }),\n            MaterialPlugin::<VoxelMaterial>::default(),',
     '            }) },\n            MaterialPlugin::<VoxelMaterial>::default(),'),
    ('src/main.rs',
     '.insert_resource(Stage::first())\n        .add_plugins((sfx::plugin, view::plugin, bind::plugin))\n',
     '.insert_resource(if trailer::on() { Stage::Play } else { Stage::first() })\n'
     '        .add_plugins((view::plugin, bind::plugin))\n'),
    ('src/main.rs',
     '.is_some()))\n        .run();',
     '.is_some()));\n    if trailer::on() {\n        trailer::plugin(&mut app);\n    } else {\n'
     '        app.add_plugins(sfx::plugin);\n    }\n    app.run();'),
    # 天空、太陽跟著錄影的鏡頭走
    ('src/sky/daynight.rs',
     'else { cam.translation };\n    let under = {',
     'else { cam.translation };\n    let eye = crate::trailer::eye().unwrap_or(eye);\n    let under = {'),
    # 自己的身體、怪物頭上的血條,由腳本決定畫不畫
    ('src/item/wings.rs', '*vis = if cam.k > 0.15 || cam.film {', '*vis = if crate::trailer::self_shown(cam.k > 0.15 || cam.film) {'),
    ('src/mob/mobview.rs',
     'let full = (m.hp < m.mx).then(',
     'let full = (m.hp < m.mx && crate::trailer::bars()).then('),
    # 座標、操作說明、快捷欄上的說明不要入鏡
    ('src/gui/hud.rs', 'let help = if inv.open {', 'let help = if inv.open || trailer::on() {'),
    ('src/gui/hud.rs',
     'Hud::Coord => (coord.clone(), None, true),',
     'Hud::Coord => (coord.clone(), None, !trailer::on()),'),
    ('src/gui/ui.rs', 'h != 0 && !inv.open {', 'h != 0 && !inv.open && !crate::trailer::on() {'),
    # 指定時間打雷、記下每一格發出的聲音、拿掉假的一起玩的人
    ('src/sky/weather.rs', 'impl Precip {\n', '''impl Precip {
    /// 預告片:這時候在這裡打一道閃電
    pub fn bolt_at(&mut self, hit: Vec3, flash: f32) {
        let mut pts = vec![Vec3::new(hit.x + (self.f() - 0.5) * 6.0, crate::CLOUD_Y, hit.z + (self.f() - 0.5) * 6.0)];
        for s in 1..12 {
            let k = s as f32 / 12.0;
            let base = pts[0].lerp(hit, k);
            pts.push(base + Vec3::new((self.f() - 0.5) * 4.0, 0.0, (self.f() - 0.5) * 4.0));
        }
        pts.push(hit);
        self.bolts.push(Bolt { pts, life: 0.28 });
        self.flash = self.flash.max(flash);
    }
'''),
    ('src/audio/sfx.rs', 'impl Sfx {\n', '''impl Sfx {
    /// 預告片:這一格要發的聲音(不播,只記名字和位置)
    pub fn drain_names(&mut self) -> Vec<(&'static str, Option<Vec3>)> {
        std::mem::take(&mut self.q).into_iter().map(|(s, p)| (s.name(), p)).collect()
    }
'''),
    ('src/net/mp.rs', 'impl Net {\n', '''impl Net {
    /// 預告片:拿掉所有假的一起玩的人
    pub fn wipe_players(&mut self) {
        self.wipe_players = true;
    }
'''),
]


def apply(game):
    for path, old, new in EDITS:
        with open(f'{game}/{path}', encoding='utf-8') as f:  # 換行一律當 \n 讀
            text = f.read()
        if text.count(old) != 1:
            sys.exit(f'{path} 跟做預告片的時候不一樣了,這段找到 {text.count(old)} 處(要剛好 1 處):\n{old}\n'
                     '照現在的程式改 trailer/patch.py 裡的那一條')
        with open(f'{game}/{path}', 'w', encoding='utf-8', newline='\n') as f:
            f.write(text.replace(old, new))
    shutil.copy2(HERE + '/recorder.rs', game + '/src/dev/trailer.rs')
