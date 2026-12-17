// node webpeer.js guest|host <dir>: a scripted web player (the web's own code functions + world packing,
// real libwebrtc) against a desktop game started with VOXEL_NET_TEST=<dir>
const fs = require('fs');
const { RTCPeerConnection } = require('@roamhq/wrtc');
eval(fs.readFileSync(__dirname + '/webcode.js', 'utf8') + '\nglobalThis.codePack=codePack;globalThis.codeUnpack=codeUnpack;');
const W = require('./webworld.js');
const [mode, dir] = process.argv.slice(2);
const log = (...a) => console.error(new Date().toISOString().slice(17, 23), ...a);
const pc = new RTCPeerConnection({ iceServers: [] });
const r = pc.createDataChannel('r', { negotiated: true, id: 0 });
const u = pc.createDataChannel('u', { negotiated: true, id: 1, ordered: false, maxRetransmits: 0 });
r.binaryType = 'arraybuffer';
const send = (m, fast) => { const ch = fast ? u : r; if (ch.readyState === 'open') ch.send(JSON.stringify(m)); };
const got = {}; const sum = { mode, ck: 0 };
const count = t => { got[t] = (got[t] || 0) + 1; };
const iceDone = ms => new Promise(res => {
  if (pc.iceGatheringState === 'complete') return res();
  const t = setTimeout(res, ms);
  pc.addEventListener('icegatheringstatechange', () => { if (pc.iceGatheringState === 'complete') { clearTimeout(t); res(); } });
});
const waitFile = async f => { for (;;) { try { const s = fs.readFileSync(f, 'utf8').trim(); if (s) { fs.unlinkSync(f); return s; } } catch (e) {} await new Promise(r => setTimeout(r, 200)); } };
const widx = (x, y, z) => y << 16 | z << 8 | x;
const end = () => { sum.got = got; console.log(JSON.stringify(sum)); setTimeout(() => process.exit(0), 200); };

if (mode === 'guest') {
  let loading = null, spawn = null, t0 = 0, mobs = [], hostSeen = 0;
  r.onopen = () => { log('open'); send({ t: 'hi', n: '網頁客人', v: 7 }); };
  r.onmessage = u.onmessage = e => {
    if (typeof e.data !== 'string') { if (loading) { loading.parts.push(new Uint8Array(e.data)); loading.got += e.data.byteLength; } return; }
    const m = JSON.parse(e.data); count(m.t);
    if (m.t === 'wel') { spawn = [m.x, m.y, m.z]; sum.wel = { id: m.id, col: m.col, name: m.name, host: m.host, pvp: m.pvp, players: m.players, spawn }; log('wel', JSON.stringify(sum.wel)); }
    else if (m.t === 'wbeg') { loading = { n: m.n, got: 0, parts: [], f: m.f }; sum.farm = { day: m.f.day, tod: m.f.tod, wx: m.f.wx, g: m.f.g.length, disc: m.f.disc.length }; }
    else if (m.t === 'wend') {
      const all = new Uint8Array(loading.got); let o = 0;
      for (const p of loading.parts) { all.set(p, o); o += p.length; }
      const ok = loading.got === loading.n && W.unpackWorldBytes(all);
      let solid = 0; for (let i = 0; i < W.VOL; i++) if (W.world[i]) solid++;
      const [sx, sy, sz] = spawn.map(Math.floor);
      sum.world = { bytes: loading.got, ok, solid, under: W.world[widx(sx, sy - 1, sz)], at: W.world[widx(sx, sy, sz)] };
      log('world', JSON.stringify(sum.world));
      t0 = Date.now(); start();
    }
    else if (m.t === 'ent') { mobs = m.m; const h = m.pl.find(q => q[0] === 1); if (h) { hostSeen++; sum.hostPl = h; } sum.entM = m.m.length; }
    else if (m.t !== 'env' && m.t !== 'farm' && m.t !== 'ed') log('msg', e.data.slice(0, 200));
    if (m.t === 'ed') sum.lastEd = m.e.slice(0, 6);
  };
  const start = () => {
    let k = 0;
    const iv = setInterval(() => {
      const s = (Date.now() - t0) / 1000, a = s * 0.8;
      const c = sum.wel.players[0];
      send({ t: 'me', x: c.x + Math.sin(a) * 1.2, y: c.y, z: c.z - 3.5 + Math.cos(a) * 1.2, a: a + Math.PI / 2, b: 0, f: 0, d: 0, h: 1, cr: 0, hu: 0, j: 1, l: 4 }, true);
      k++;
    }, 66);
    setTimeout(() => {   // a block on top of the ground beside the spawn
      const [x, y, z] = [Math.floor(spawn[0]) + 2, Math.floor(spawn[1]), Math.floor(spawn[2])];
      sum.placed = [x, y, z]; send({ t: 'ed', e: [widx(x, y, z), 7], g: [] }); send({ t: 'chat', m: '哈囉 電腦版!' });
    }, 1500);
    setInterval(() => send({ t: 'chat', m: '第 ' + (++sum.ck) + ' 句:哈囉' }), 4000);
    setTimeout(() => { send({ t: 'toss', it: 7, n: 3 }); send({ t: 'chest', a: 'open', i: 5 }); send({ t: 'chest', a: 'put', i: 5, it: 2, n: 4, to: 3 }); }, 2500);
    setTimeout(() => { if (mobs.length) { sum.hitMob = mobs[0][0]; for (let i = 0; i < 30; i++) send({ t: 'hit', m: mobs[0][0], d: 160 }); } }, 4000);
    setTimeout(() => { clearInterval(iv); sum.hostSeen = hostSeen; end(); }, +process.env.T || 16000);
  };
  (async () => {
    const d = codeUnpack(await waitFile(dir + '/out.txt'));
    log('invite from', d.name, d.type);
    await pc.setRemoteDescription({ type: 'offer', sdp: d.sdp });
    await pc.setLocalDescription(await pc.createAnswer());
    await iceDone(3500);
    fs.writeFileSync(dir + '/in.txt', codePack(pc.localDescription, '網頁客人'));
    setTimeout(() => { log('timeout'); end(); }, 60000);
  })();
} else {
  // a little world: stone to y 8, dirt, grass at 10, a stone tower at the spawn's side
  for (let x = 0; x < 256; x++) for (let z = 0; z < 256; z++) for (let y = 0; y <= 10; y++) W.world[widx(x, y, z)] = y < 8 ? 7 : y < 10 ? 2 : 11;
  for (let y = 11; y < 16; y++) W.world[widx(131, y, 131)] = 7;
  const parts = []; for (let tz = 0; tz < 16; tz++) for (let tx = 0; tx < 16; tx++) parts.push(W.packTile(tx, tz));
  const bytes = new Uint8Array(parts.reduce((a, p) => a + p.length, 0)); let o = 0; for (const p of parts) { bytes.set(p, o); o += p.length; }
  const H = [128.5, 11, 126.5]; let gp = null, t0 = 0; const seenEd = [];
  r.onopen = () => log('open');
  r.onmessage = u.onmessage = async e => {
    if (typeof e.data !== 'string') return;
    const m = JSON.parse(e.data); count(m.t);
    if (m.t === 'hi') {
      sum.hi = m;
      const [x, y, z] = [129.5, 11, 128.5];
      send({ t: 'wel', id: 2, col: 3, name: m.n, host: '網頁房主', pvp: false, players: [{ id: 1, n: '網頁房主', c: 0, x: H[0], y: H[1], z: H[2] }], x, y, z });
      send({ t: 'wbeg', n: bytes.length, f: { g: [], disc: [3, 5], h: [], day: 4, tod: 0.3, wx: 0, npc: [], dun: [] } });
      for (let o = 0; o < bytes.length; o += 16384) {
        while (r.bufferedAmount > 1 << 20) await new Promise(res => setTimeout(res, 25));
        r.send(bytes.slice(o, o + 16384));
      }
      send({ t: 'wend' }); sum.sent = bytes.length; t0 = Date.now(); run();
    } else if (m.t === 'me') { gp = m; sum.me = m; }
    else if (m.t === 'ed') { seenEd.push(m.e); sum.eds = seenEd.slice(0, 4); }
    else log('msg', e.data.slice(0, 200));
  };
  const run = () => {
    const iv = setInterval(() => {
      const s = (Date.now() - t0) / 1000, a = s;
      const hx = H[0] + Math.sin(a) * 1.5, hz = H[2] + Math.cos(a) * 1.5;
      send({ t: 'ent', m: [[77, 125.5, 11, 133.5, 0, 20, 0, 0]], p: [], ar: [], pl: [[1, hx, 11, hz, a + Math.PI / 2, 0, 0, 0, 1, 0, 0, 2, 6]], dr: [] }, true);
    }, 100);
    const ev = setInterval(() => send({ t: 'env', tod: 0.3, day: 4, wx: 0 }), 1000);
    setTimeout(() => { send({ t: 'ed', e: [widx(127, 11, 129), 3, widx(127, 12, 129), 3] }); send({ t: 'chat', n: '網頁房主', c: 0, m: '歡迎來我的世界' }); }, 2000);
    setTimeout(() => { send({ t: 'give', l: [[7, 5, 0]], c: 12, ts: [['房主給你 5 個石頭', '']] }); send({ t: 'sys', m: '🎉 測試訊息' }); }, 3000);
    setTimeout(() => send({ t: 'hurt', d: 2, fx: 128, fz: 126, by: '網頁房主' }), 4000);
    setTimeout(() => { clearInterval(iv); clearInterval(ev); end(); }, +process.env.T || 16000);
  };
  (async () => {
    await pc.setLocalDescription(await pc.createOffer());
    await iceDone(3500);
    fs.writeFileSync(dir + '/in.txt', codePack(pc.localDescription, '網頁房主'));
    const d = codeUnpack(await waitFile(dir + '/out.txt'));
    log('reply from', d.name, d.type);
    await pc.setRemoteDescription({ type: 'answer', sdp: d.sdp });
    setTimeout(() => { log('timeout'); end(); }, 60000);
  })();
}
