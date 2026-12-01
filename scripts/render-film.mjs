#!/usr/bin/env node
// ───────────────────────────────────────────────────────────────
// Frame-exact MP4 export for the Claude Shield 70 s launch film.
// Drives headless Chrome over --remote-debugging-pipe (no ports),
// renders every frame via window.__frame(t), renders the soundtrack
// with an OfflineAudioContext, and muxes both with ffmpeg.
//
//   node scripts/render-film.mjs                             # → dist/claude-shield-launch.mp4 (1080p60)
//   node scripts/render-film.mjs --fps=30 --out=x.mp4
//   node scripts/render-film.mjs --stills=3,18.2,47          # → dist/stills/*.jpg (preview frames)
//   node scripts/render-film.mjs --page=site/film/index.html
// ───────────────────────────────────────────────────────────────
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, '..');
const arg = Object.fromEntries(process.argv.slice(2).map((a) => { const [k, ...v] = a.replace(/^--/, '').split('='); return [k, v.join('=') || '1']; }));
const FPS = Number(arg.fps || 60);
const FROM = Number(arg.from || 0);
let TO = Number(arg.to || 0); // 0 → use the page's window.__DUR (falls back to 70 s)
const PAGE = path.resolve(repoRoot, arg.page || 'site/film/index.html');
const OUT = path.resolve(arg.out || path.join(repoRoot, 'dist', 'claude-shield-launch.mp4'));
const CHROME = arg.chrome || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const work = fs.mkdtempSync(path.join(process.env.TMPDIR || os.tmpdir(), 'cs-film-'));

const chrome = spawn(CHROME, [
  '--headless=new', '--remote-debugging-pipe', `--user-data-dir=${path.join(work, 'profile')}`,
  '--no-first-run', '--no-default-browser-check', '--hide-scrollbars', '--mute-audio',
  '--allow-file-access-from-files', '--autoplay-policy=no-user-gesture-required',
  '--force-device-scale-factor=1', '--window-size=1920,1080', 'about:blank',
], { stdio: ['ignore', 'ignore', 'pipe', 'pipe', 'pipe'] });
chrome.stderr.on('data', () => {});
const [, , , pipeW, pipeR] = chrome.stdio;

let seq = 0;
const pending = new Map();
let parts = [];
pipeR.on('data', (d) => {
  let start = 0;
  for (;;) {
    const z = d.indexOf(0, start);
    if (z < 0) { parts.push(d.subarray(start)); break; }
    parts.push(d.subarray(start, z));
    const msg = JSON.parse(Buffer.concat(parts).toString('utf8'));
    parts = []; start = z + 1;
    if (msg.id && pending.has(msg.id)) {
      const { res, rej } = pending.get(msg.id); pending.delete(msg.id);
      msg.error ? rej(new Error(JSON.stringify(msg.error))) : res(msg.result);
    }
  }
});
const send = (method, params = {}, sessionId) => new Promise((res, rej) => {
  const id = ++seq; pending.set(id, { res, rej });
  pipeW.write(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }) + '\0');
});

async function main() {
  const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
  const { sessionId: S } = await send('Target.attachToTarget', { targetId, flatten: true });
  const ev = async (expression, awaitPromise = false) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise, returnByValue: true }, S);
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  await send('Page.enable', {}, S);
  await send('Emulation.setDeviceMetricsOverride', { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false }, S);
  const url = pathToFileURL(PAGE).href + '?render=1' + (arg.query ? '&' + arg.query : '');
  await send('Page.navigate', { url }, S);
  for (let i = 0; i < 200 && !(await ev('window.__ready === true').catch(() => false)); i++) await new Promise((r) => setTimeout(r, 50));
  await ev('document.fonts.ready.then(() => true)', true);
  if (!TO) TO = Number(await ev('window.__DUR || 70'));

  const grab = async (t) => Buffer.from((await ev(`__frame(${t.toFixed(5)}, 0.94)`)).split(',')[1], 'base64');

  if (arg.stills) {
    const dir = path.join(repoRoot, 'dist', 'stills'); fs.mkdirSync(dir, { recursive: true });
    for (const s of String(arg.stills).split(',').map(Number)) {
      const f = path.join(dir, `t${s.toFixed(2).padStart(5, '0')}.jpg`);
      fs.writeFileSync(f, await grab(s)); console.log('still', f);
    }
    return;
  }

  fs.mkdirSync(path.dirname(OUT), { recursive: true });
  console.log('♪ rendering soundtrack (OfflineAudioContext)…');
  const len = await ev('__renderAudio()', true), CH = 2_000_000;
  const chunks = [];
  for (let i = 0; i * CH < len; i++) chunks.push(await ev(`__wavChunk(${i}, ${CH})`));
  const wav = path.join(work, 'audio.wav');
  fs.writeFileSync(wav, Buffer.from(chunks.join(''), 'base64'));

  const frames = Math.round((TO - FROM) * FPS);
  console.log(`▶ rendering ${frames} frames @ ${FPS}fps → ${OUT}`);
  const ff = spawn('ffmpeg', [
    '-y', '-hide_banner', '-loglevel', 'error',
    '-f', 'image2pipe', '-framerate', String(FPS), '-c:v', 'mjpeg', '-i', '-',
    '-ss', String(FROM), '-i', wav,
    '-map', '0:v', '-map', '1:a', '-c:v', 'libx264', '-preset', 'slow', '-crf', '16', '-pix_fmt', 'yuv420p',
    '-profile:v', 'high', '-c:a', 'aac', '-b:a', '256k', '-shortest', '-movflags', '+faststart', OUT,
  ], { stdio: ['pipe', 'inherit', 'inherit'] });
  const t0 = Date.now();
  for (let i = 0; i < frames; i++) {
    const jpg = await grab(FROM + i / FPS);
    if (!ff.stdin.write(jpg)) await new Promise((r) => ff.stdin.once('drain', r));
    if (i % FPS === 0) process.stdout.write(`\r  ${(i / FPS).toFixed(0).padStart(2)}s / ${(TO - FROM).toFixed(0)}s  (${((Date.now() - t0) / 1000).toFixed(0)}s elapsed)`);
  }
  ff.stdin.end();
  await new Promise((r, j) => ff.on('close', (code) => (code === 0 ? r() : j(new Error('ffmpeg exit ' + code)))));
  console.log(`\n✅ done → ${OUT}`);
}

main()
  .catch((e) => { console.error('\n✖', e.message); process.exitCode = 1; })
  .finally(async () => {
    const exited = new Promise((r) => chrome.once('exit', r));
    try { chrome.kill(); } catch {}
    await Promise.race([exited, new Promise((r) => setTimeout(r, 3000))]);
    try { fs.rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch {}
    process.exit(process.exitCode || 0);
  });
