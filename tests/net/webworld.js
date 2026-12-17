const SX = 256, SY = 64, SZ = 256, XM = SX - 1, YM = SY - 1, ZM = SZ - 1, ZSH = 8, YSH = 16;
const TILE = 16, TILES_X = SX / TILE, TILES_Z = SZ / TILE;   // 16×16-column tiles: GPU uploads and saves go tile by tile
const VOL = SX*SY*SZ; const world = new Uint8Array(VOL); let tilePacks = new Array(TILES_X*TILES_Z).fill(null);
const packTmp = new Uint8Array(TILE * TILE * SY * 2);
function packTile(tx, tz) {
  let o = 0, prev = -1, n = 0;
  for (let y = 0; y < SY; y++) for (let z = tz * TILE; z < tz * TILE + TILE; z++)
    for (let i = y << YSH | z << ZSH | tx * TILE, e = i + TILE; i < e; i++) {
      const b = world[i];
      if (b === prev && n < 256) { n++; continue; }
      if (n) { packTmp[o++] = prev; packTmp[o++] = n - 1; }
      prev = b; n = 1;
    }
  packTmp[o++] = prev; packTmp[o++] = n - 1;
  return packTmp.slice(0, o);
}
function unpackWorldBytes(u, dst = world, n = SX) {   // n: the world's width and depth (OLD3 for a 128² save, into dst)
  const zsh = Math.log2(n), ysh = zsh * 2, T = n / TILE;
  let k = 0;
  for (let tz = 0; tz < T; tz++) for (let tx = 0; tx < T; tx++) {
    let left = 0, b = 0;
    for (let y = 0; y < SY; y++) for (let z = tz * TILE; z < tz * TILE + TILE; z++)
      for (let i = y << ysh | z << zsh | tx * TILE, e = i + TILE; i < e; i++) {
        if (!left) { if (k + 1 >= u.length) return false; b = u[k]; left = u[k + 1] + 1; k += 2; }
        dst[i] = b; left--;
      }
    if (left) return false;                   // a run ran past its tile: not a save of ours
  }
  if (dst === world) tilePacks.fill(null);
  return k === u.length;
}
module.exports={SX,SY,SZ,VOL,world,packTile,unpackWorldBytes,TILES_X,TILES_Z};
