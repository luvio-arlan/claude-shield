'use strict';
// ───────────────────────────────────────────────────────────────
// Player: realtime playback, scrubbing, in-browser recording, and
// the headless API used by scripts/render-film.mjs for frame-exact export.
// ───────────────────────────────────────────────────────────────
const Q = new URLSearchParams(location.search);
const $ = (id) => document.getElementById(id);
const fmt = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
let actx = null, outNode = null, sess = null, playing = false, cur = 0, rec = null, recChunks = [];

function ensureAudio() {
  if (actx) return;
  actx = new AudioContext({ latencyHint: 'playback', sampleRate: 48000 });
  outNode = actx.createGain(); outNode.connect(actx.destination);
}
let lastNow = 0, playToken = 0;
function play(from = cur) {
  ensureAudio();
  if (sess) { sess.stop(); sess = null; }
  if (from >= DUR - 0.05) from = 0;
  cur = from; playing = false;
  // Start the film clock only once the audio device is really running; otherwise T0 is computed
  // against a frozen context clock and the first frames skip forward when the device wakes up.
  const token = ++playToken;
  Promise.resolve(actx.resume()).then(() => {
    if (token !== playToken) return;
    sess = audioSession(actx, outNode, from);
    lastNow = performance.now();
    playing = true; document.body.classList.add('playing');
  });
}
function pause() { playToken++; if (sess) { sess.stop(); sess = null; } playing = false; document.body.classList.remove('playing'); }
function seek(t) { cur = clamp(t, 0, DUR); if (playing) play(cur); else renderAt(cur); }
// Smooth film clock: audio-locked, but interpolated between audio callbacks
// (getOutputTimestamp) so frames advance evenly instead of in audio-quantum steps.
function filmNow() {
  const ts = actx.getOutputTimestamp ? actx.getOutputTimestamp() : null;
  if (ts && ts.contextTime > 0 && ts.performanceTime > 0) return ts.contextTime + (performance.now() - ts.performanceTime) / 1000 - sess.T0;
  return actx.currentTime - sess.T0;
}
function loop() {
  if (playing && sess) {
    // Frame-paced clock slaved gently to audio: advance by wall time (even frames), then bleed off
    // drift against the audio clock; hard-resync only on a real glitch (tab stall, device change).
    const now = performance.now(), dt = Math.min((now - lastNow) / 1000, 0.05); lastNow = now;
    const fn = filmNow(), err = fn - cur;
    if (fn < 0) cur = Math.min(cur, 0); // audio lead-in: hold the first frame until sound starts
    else cur = Math.abs(err) > 0.15 ? fn : cur + dt + err * 0.06;
    sess.pump(cur);
    if (cur >= DUR) { cur = DUR; pause(); if (rec) setTimeout(() => rec.stop(), 300); }
  }
  renderAt(clamp(cur, 0, DUR - 1e-3));
  $('scrub').value = String((cur / DUR) * 1000);
  $('time').textContent = `${fmt(cur)} / ${fmt(DUR)}`;
  requestAnimationFrame(loop);
}
function startRecording() {
  ensureAudio();
  const dest = actx.createMediaStreamDestination(); outNode.connect(dest);
  const stream = new MediaStream([...cv.captureStream(60).getVideoTracks(), ...dest.stream.getAudioTracks()]);
  const types = ['video/mp4;codecs=avc1.640028,mp4a.40.2', 'video/mp4', 'video/webm;codecs=vp9,opus', 'video/webm'];
  const mimeType = types.find((m) => MediaRecorder.isTypeSupported(m)) || '';
  rec = new MediaRecorder(stream, { mimeType, videoBitsPerSecond: 24e6, audioBitsPerSecond: 256e3 });
  recChunks = [];
  rec.ondataavailable = (e) => e.data.size && recChunks.push(e.data);
  rec.onstop = () => {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob(recChunks, { type: rec.mimeType }));
    a.download = `claude-shield-launch.${rec.mimeType.includes('mp4') ? 'mp4' : 'webm'}`;
    a.click(); outNode.disconnect(dest); rec = null; document.body.classList.remove('recording');
  };
  document.body.classList.add('recording');
  rec.start(250); play(0);
}

// ── headless export API (promo/render.mjs) ──
window.__DUR = DUR;
window.__frame = (t, q = 0.93) => { renderAt(t); return cv.toDataURL('image/jpeg', q); };
window.__renderAudio = async () => {
  const sr = 48000, oc = new OfflineAudioContext(2, Math.ceil(sr * (DUR + 0.5)), sr);
  const s = audioSession(oc, oc.destination, 0, 0);
  s.pump(DUR + 2, 0);
  const ab = await oc.startRendering();
  const L = ab.getChannelData(0), R = ab.getChannelData(1), n = L.length;
  const bytes = new Uint8Array(44 + n * 4), dv = new DataView(bytes.buffer);
  const w = (o, s2) => [...s2].forEach((ch, i) => dv.setUint8(o + i, ch.charCodeAt(0)));
  w(0, 'RIFF'); dv.setUint32(4, 36 + n * 4, true); w(8, 'WAVE'); w(12, 'fmt ');
  dv.setUint32(16, 16, true); dv.setUint16(20, 1, true); dv.setUint16(22, 2, true); dv.setUint32(24, sr, true);
  dv.setUint32(28, sr * 4, true); dv.setUint16(32, 4, true); dv.setUint16(34, 16, true); w(36, 'data'); dv.setUint32(40, n * 4, true);
  for (let i = 0; i < n; i++) { dv.setInt16(44 + i * 4, clamp(L[i], -1, 1) * 32767, true); dv.setInt16(46 + i * 4, clamp(R[i], -1, 1) * 32767, true); }
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  window.__wav = btoa(bin);
  return window.__wav.length;
};
window.__wavChunk = (i, size) => window.__wav.slice(i * size, (i + 1) * size);

(async () => {
  buildScore();
  warmAudioBuffers();
  await buildTextures();
  if (!Q.has('render')) for (let T = 0; T < DUR; T += 0.25) renderAt(T); // warm every sprite, texture and shader path
  window.__ready = true;
  if (Q.has('render')) { document.body.classList.add('headless'); renderAt(0); return; }
  document.body.classList.add('loaded');
  const still = Q.get('t');
  if (still != null) { cur = parseFloat(still) || 0; document.body.classList.add('started', 'still'); }
  $('go').onclick = () => { document.body.classList.add('started'); play(0); };
  if ($('rec')) $('rec').onclick = () => { document.body.classList.add('started'); startRecording(); };
  $('pp').onclick = () => (playing ? pause() : play(cur));
  $('fs').onclick = () => (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen());
  $('scrub').oninput = (e) => seek((+e.target.value / 1000) * DUR);
  addEventListener('keydown', (e) => {
    if (e.code === 'Space') { e.preventDefault(); document.body.classList.add('started'); playing ? pause() : play(cur); }
    if (e.code === 'ArrowRight') seek(cur + (e.shiftKey ? 5 : 1));
    if (e.code === 'ArrowLeft') seek(cur - (e.shiftKey ? 5 : 1));
    if (e.key === 'f') $('fs').click();
  });
  requestAnimationFrame(loop);
})();
