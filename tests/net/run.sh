#!/bin/bash
# 用法:tests/net/run.sh host|guest(電腦版當房主或客人,另一邊是假的網頁版玩家)
# 先在這個資料夾 npm install;要有 Xvfb。結果:/tmp/voxel-net/node.json 和截圖
set -e
H=$(cd "$(dirname "$0")" && pwd); D=$(cd "$H/../.." && pwd)
M=$1; O=/tmp/voxel-net; T=$O/x
rm -rf "$O"; mkdir -p "$T" "$O/w"
cargo build --manifest-path "$D/Cargo.toml"
BIN=${CARGO_TARGET_DIR:-$D/target}/debug/voxel-desktop
Xvfb :81 -screen 0 1280x720x24 >/dev/null 2>&1 & XP=$!
sleep 2; export DISPLAY=:81
cd "$O/w"
BEVY_ASSET_ROOT=$D VOXEL_TOD=0.35 VOXEL_NET_TEST=$T timeout 120 "$BIN" > $O/game.log 2>&1 & GP=$!
sleep 14
if [ "$M" = host ]; then touch $T/open; NM=guest; else NM=host; fi
cd "$H"
node webpeer.js $NM $T > $O/node.json 2> $O/node.log & NP=$!
sleep 22; import -window root $O/a.png
wait $NP || true
kill $GP $XP || true
cat $O/node.json
