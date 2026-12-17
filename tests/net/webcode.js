const B64U = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
function b64u(u) {
  let s = '';
  for (let i = 0; i < u.length; i += 3) {
    const n = u[i] << 16 | (u[i + 1] || 0) << 8 | (u[i + 2] || 0);
    s += B64U[n >> 18 & 63] + B64U[n >> 12 & 63] + (i + 1 < u.length ? B64U[n >> 6 & 63] : '') + (i + 2 < u.length ? B64U[n & 63] : '');
  }
  return s;
}
function unb64u(s) {
  const out = [];
  let acc = 0, bits = 0;
  for (const ch of s) {
    const v = B64U.indexOf(ch);
    if (v < 0) throw new Error('code');
    acc = (acc << 6 | v) & 0xffffff; bits += 6;
    if (bits >= 8) { bits -= 8; out.push(acc >> bits & 255); }
  }
  return new Uint8Array(out);
}
const CAND_T = ['host', 'srflx', 'prflx', 'relay'], SETUP = ['actpass', 'active', 'passive'];
function codePack(desc, name) {                // a local description (offer or answer) and my name → a code
  const L = desc.sdp.split(/\r?\n/), get = k => { const l = L.find(x => x.startsWith('a=' + k + ':')); return l ? l.slice(k.length + 3).trim() : ''; };
  const ufrag = get('ice-ufrag'), pwd = get('ice-pwd'), fp = get('fingerprint'), setup = SETUP.indexOf(get('setup'));
  const hex = /^sha-256 /i.test(fp) ? fp.split(' ')[1].split(':') : [];
  const enc = new TextEncoder(), b = [16 | (desc.type === 'answer' ? 1 : 0) | Math.max(0, setup) << 1];
  const str = s => { const u = enc.encode(s).slice(0, 255); b.push(u.length, ...u); };
  if (!ufrag || !pwd || setup < 0 || hex.length !== 32 || ufrag.length > 64 || pwd.length > 64)
    return 'V0' + b64u(enc.encode(JSON.stringify({ t: desc.type, s: desc.sdp, n: name })));
  str(ufrag); str(pwd);
  for (const h of hex) b.push(parseInt(h, 16) & 255);
  const cands = [];
  for (const l of L) {
    const m = /^a=candidate:\S+ 1 udp \d+ (\S+) (\d+) typ (\w+)/i.exec(l);
    if (m && CAND_T.includes(m[3]) && cands.length < 12) cands.push([CAND_T.indexOf(m[3]), m[1], +m[2]]);
  }
  b.push(cands.length);
  for (const [t, a, p] of cands) {
    const v4 = /^(\d+)\.(\d+)\.(\d+)\.(\d+)$/.exec(a), md = /^([0-9a-f]{8})-([0-9a-f]{4})-([0-9a-f]{4})-([0-9a-f]{4})-([0-9a-f]{12})\.local$/i.exec(a);
    if (v4) { b.push(t); b.push(...v4.slice(1).map(Number)); }                                   // IPv4: 4 bytes
    else if (md) { b.push(t | 4); b.push(...md.slice(1).join('').match(/../g).map(h => parseInt(h, 16))); }   // mDNS name: its 16-byte UUID
    else { b.push(t | 8); str(a); }                                                              // anything else (IPv6): as text
    b.push(p >> 8 & 255, p & 255);
  }
  str(String(name || '').slice(0, 10));
  let sum = 0;
  for (const x of b) sum = sum + x & 255;
  b.push(sum);
  return 'V1' + b64u(Uint8Array.from(b));
}
function codeUnpack(code) {                    // a code (spaces and line breaks from a chat app are fine) → {type, sdp, name}
  code = String(code || '').replace(/\s+/g, '');
  if (code.startsWith('V0')) {
    let j;
    try { j = JSON.parse(new TextDecoder().decode(unb64u(code.slice(2)))); } catch (e) { throw new Error('code'); }
    if (!j || (j.t !== 'offer' && j.t !== 'answer') || typeof j.s !== 'string') throw new Error('code');
    return { type: j.t, sdp: j.s, name: String(j.n || '').slice(0, 10) };
  }
  if (!code.startsWith('V1')) throw new Error('code');
  const u = unb64u(code.slice(2));
  let sum = 0;
  for (let i = 0; i < u.length - 1; i++) sum = sum + u[i] & 255;
  if (u.length < 40 || sum !== u[u.length - 1]) throw new Error('code');
  let k = 0;
  const byte = () => { if (k >= u.length - 1) throw new Error('code'); return u[k++]; };
  const str = () => { const n = byte(); if (k + n > u.length - 1) throw new Error('code'); const s = new TextDecoder().decode(u.subarray(k, k + n)); k += n; return s; };
  const h0 = byte();
  if (h0 >> 4 !== 1) throw new Error('code');
  const type = h0 & 1 ? 'answer' : 'offer', setup = SETUP[h0 >> 1 & 3] || 'actpass';
  const ufrag = str(), pwd = str(), fp = [];
  for (let i = 0; i < 32; i++) fp.push(byte().toString(16).toUpperCase().padStart(2, '0'));
  const n = byte(), cl = [];
  for (let i = 0; i < n; i++) {
    const tb = byte(), t = tb & 3, kind = tb >> 2 & 3;
    let a;
    if (kind === 0) a = [byte(), byte(), byte(), byte()].join('.');
    else if (kind === 1) {
      let h = '';
      for (let j = 0; j < 16; j++) h += byte().toString(16).padStart(2, '0');
      a = h.slice(0, 8) + '-' + h.slice(8, 12) + '-' + h.slice(12, 16) + '-' + h.slice(16, 20) + '-' + h.slice(20) + '.local';
    } else a = str();
    const p = byte() << 8 | byte(), pri = [126, 100, 110, 0][t] * 16777216 + (65535 - i) * 256 + 255;
    cl.push('a=candidate:' + (i + 1) + ' 1 udp ' + pri + ' ' + a + ' ' + p + ' typ ' + CAND_T[t] + (t ? ' raddr 0.0.0.0 rport 0' : '') + ' generation 0');
  }
  const name = str();
  const sdp = ['v=0', 'o=- ' + (1e6 + Math.floor(Math.random() * 1e9)) + ' 2 IN IP4 127.0.0.1', 's=-', 't=0 0', 'a=group:BUNDLE 0', 'a=msid-semantic: WMS',
    'm=application 9 UDP/DTLS/SCTP webrtc-datachannel', 'c=IN IP4 0.0.0.0', ...cl, 'a=ice-ufrag:' + ufrag, 'a=ice-pwd:' + pwd,
    'a=fingerprint:sha-256 ' + fp.join(':'), 'a=setup:' + setup, 'a=mid:0', 'a=sctp-port:5000', 'a=max-message-size:262144', ''].join('\r\n');
  return { type, sdp, name };
}

// ---- peers: a connection with two data channels made the same way on both sides (no renegotiation):
