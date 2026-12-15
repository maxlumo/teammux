#!/usr/bin/env node
// Board #301, ON DEMAND (never a test:browser case: that tier is at its 30 s budget): what an open Hub costs
// when it is fresh and after it has taken a whole day's rows LIVE, in the tier's pinned Chromium over its CDP
// door, inside the isolated runner. It prints figures; it asserts nothing. Run (the set is test:browser's):
//
//   ./scripts/heavy-slot -- node scripts/isolated.mjs --ro <set> --limit 60 -- node scripts/browser/hub-age.mjs <set>
//
// where <set> is the prepared browser directory (default $TEAMMUX_BROWSER_DIR/chrome-headless-shell-148.0.7778.96).
// The page is scripts/browser/hub-age-entry.js: the real Hub over a stand-in gateway with a GENERATED room.
//
// What each figure is, and how it is taken (printed with the figures):
//   nodes      document.getElementsByTagName('*').length, after a forced GC
//   heap       Performance.getMetrics JSHeapUsedSize, after HeapProfiler.collectGarbage
//   idle       a 30 s window with nothing arriving: the deltas of Performance.getMetrics TaskDuration (all main
//              thread work), ScriptDuration, RecalcStyleDuration, LayoutDuration, in ms per 30 s
//   poll       one message pushed and 5 activity rows taken by the next activity poll, 5 times: the time from
//              the push / the poll's answer to the end of the next frame (rAF, then a task), median and max
//   roster     one agent's state flips (a turn edge with no message), 5 times: the roster poll's answer to the end
//              of its frame, median and max
//   key        20 keystrokes into the composer (Input.dispatchKeyEvent): keydown's timeStamp to the end of the
//              frame after its input event, median and max
//   scroll     60 frames, each moving the feed up 150 px (scrollTop, in rAF): frame intervals, median and max
//   switch     a press on the other project, until its tail is in the feed; and back, until alpha's newest
//              message is; in-page performance.now(), polled each frame
//   profile    a 30 s idle window and the day's live arrival under the V8 sampling profiler (500 µs), self and
//              inclusive time by source file and function through the build's source map
//   traffic    every stand-in call by method with its request and answer bytes (JSON frames, before any seal)
import { spawn } from 'node:child_process';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, extname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadavg } from 'node:os';
import { randomInt } from 'node:crypto';
import { insideRunner } from '../isolation-guard.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const say = (line) => console.log(`[hub-age] ${line}`);
const out = join(process.env.ISOLATED_RUN_DIR ?? join(root, 'temp', 'hub-age'), 'hub-age');
const LAYOUTS = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false },
  { name: 'phone-390', width: 390, height: 844, touch: true },
];
// `--quick`: a fifth of the day in 30 s and short windows, to check the script itself; its figures are not cited.
const QUICK = process.argv.includes('--quick');
// `--return-only`: only the RETURN pass (a night's rows while the page is hidden, then shown), at both widths.
const RETURN_ONLY = process.argv.includes('--return-only');
// `--tail-trace` (ruling 301-8): only the tail trace: a burst of 51 pushes, and 50 then one, on a fresh desktop page,
// every write to the feed's scrollTop logged with the geometry at that moment, and what grew after the last write.
const TAIL_TRACE = process.argv.includes('--tail-trace');
const NIGHT = { messages: Math.round(2570 / 3), activity: Math.round(12200 / 3) }; // eight hours of the day's shape
// `--nolabels`: the stand-in's roster answer carries no `labels` (a probe of one mechanism, for the note's ranking).
const NOLABELS = process.argv.includes('--nolabels');
// The day: its first hour LIVE (each message pushed, activity by the 5 s poll), profiled; the other 23 hours by the
// poll road (DAY.rest), which leaves the page holding the same rows in a bounded run (a 1/5 day by pushes alone
// took 112 s on desktop, growing with the rows: measured, quick run 20261214T125044Z-af2c363b).
const DAY = QUICK ? { messages: 514, activity: 2440, hour: 1 / 5 } : { messages: 2570, activity: 12200, hour: 1 / 24 };
DAY.live = { messages: Math.round(DAY.messages * DAY.hour), activity: Math.round(DAY.activity * DAY.hour), ms: 15_000 };
DAY.rest = { messages: DAY.messages - DAY.live.messages, activity: DAY.activity - DAY.live.activity };
const IDLE_MS = QUICK ? 5_000 : 30_000, TRAFFIC_MS = QUICK ? 20_000 : 300_000;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

async function build() {
  const { build: viteBuild } = await import('vite');
  const { svelte } = await import('@sveltejs/vite-plugin-svelte');
  const { transportStandIn } = await import('./pure-black.mjs');
  const dir = join(out, 'page');
  const result = await viteBuild({
    configFile: false, root, publicDir: false, cacheDir: join(out, 'vite-cache'), logLevel: 'error', plugins: [transportStandIn(), svelte({ configFile: false })],
    build: { target: 'esnext', outDir: dir, emptyOutDir: true, minify: false, sourcemap: true, lib: { entry: join(root, 'scripts/browser/hub-age-entry.js'), name: 'Fixture', formats: ['es'], fileName: 'entry' }, rollupOptions: { output: { inlineDynamicImports: true } } },
  });
  const output = (Array.isArray(result) ? result : [result])[0].output;
  const js = output.find((x) => x.type === 'chunk').fileName;
  const css = output.filter((x) => x.type === 'asset' && x.fileName.endsWith('.css')).map((x) => `<link rel="stylesheet" href="${x.fileName}">`).join('');
  writeFileSync(join(dir, 'index.html'), `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">${css}</head><body><script type="module" src="${js}"></script></body></html>`);
}

// ── Source map: a profile frame's bundle position to its source file ────────
const span = (a, z) => Array.from({ length: z.charCodeAt(0) - a.charCodeAt(0) + 1 }, (_, i) => String.fromCharCode(a.charCodeAt(0) + i));
const B64 = Object.fromEntries([...span('A', 'Z'), ...span('a', 'z'), ...span('0', '9'), '+', '/'].map((c, i) => [c, i]));
function sourceMap(file) {
  const map = JSON.parse(readFileSync(file, 'utf8'));
  const lines = map.mappings.split(';').map(() => []);
  let src = 0, sl = 0, sc = 0;
  map.mappings.split(';').forEach((line, li) => {
    let col = 0;
    for (const seg of line.split(',')) {
      if (!seg) continue;
      const v = []; let shift = 0, acc = 0;
      for (const ch of seg) { const d = B64[ch]; acc += (d & 31) << shift; if (d & 32) shift += 5; else { v.push(acc & 1 ? -(acc >> 1) : acc >> 1); acc = 0; shift = 0; } }
      col += v[0];
      if (v.length >= 4) { src += v[1]; sl += v[2]; sc += v[3]; lines[li].push([col, src]); }
    }
  });
  return (line, column) => {
    const segs = lines[line]; if (!segs?.length) return null;
    let lo = 0, hi = segs.length - 1, best = segs[0];
    while (lo <= hi) { const mid = (lo + hi) >> 1; if (segs[mid][0] <= column) { best = segs[mid]; lo = mid + 1; } else hi = mid - 1; }
    return map.sources[best[1]].replace(/^(\.\.\/)+/u, '');
  };
}
const group = (file) => !file ? null
  : /node_modules\/svelte\//u.test(file) ? 'svelte runtime'
    : /node_modules\/(marked|katex|highlight\.js|mermaid|dompurify)/u.test(file) ? `markdown/highlight (${file.match(/node_modules\/([^/]+)/u)[1]})`
      : /node_modules\//u.test(file) ? `dependency ${file.match(/node_modules\/((@[^/]+\/)?[^/]+)/u)[1]}` : file;

/** Self and inclusive time per source file and per function of one CPU profile. */
function attribute(profile, where) {
  const byId = new Map(profile.nodes.map((n) => [n.id, n]));
  const parent = new Map();
  for (const n of profile.nodes) for (const c of n.children ?? []) parent.set(c, n.id);
  const keyOf = (n) => {
    const f = n.callFrame;
    if (!f.url) return { file: f.functionName || '(anonymous)', fn: f.functionName || '(anonymous)' };
    const file = f.url.endsWith('/entry.js') ? group(where(f.lineNumber, f.columnNumber)) ?? 'entry.js' : f.url.replace(/^.*\//u, '');
    return { file, fn: `${file} ${f.functionName || '(anonymous)'}` };
  };
  const keys = new Map(profile.nodes.map((n) => [n.id, keyOf(n)]));
  const self = { file: {}, fn: {} }, incl = { file: {}, fn: {} };
  let total = 0;
  profile.samples.forEach((id, i) => {
    const dt = (profile.timeDeltas[i + 1] ?? profile.timeDeltas[i] ?? 0) / 1000;
    total += dt;
    const k = keys.get(id);
    self.file[k.file] = (self.file[k.file] ?? 0) + dt;
    self.fn[k.fn] = (self.fn[k.fn] ?? 0) + dt;
    const seenFile = new Set(), seenFn = new Set();
    for (let n = id; n !== undefined; n = parent.get(n)) {
      const kk = keys.get(n);
      if (!seenFile.has(kk.file)) { seenFile.add(kk.file); incl.file[kk.file] = (incl.file[kk.file] ?? 0) + dt; }
      if (!seenFn.has(kk.fn)) { seenFn.add(kk.fn); incl.fn[kk.fn] = (incl.fn[kk.fn] ?? 0) + dt; }
    }
  });
  const top = (o, n) => Object.entries(o).sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, v]) => [k, Math.round(v), +(100 * v / total).toFixed(1)]);
  return { total_ms: Math.round(total), self_file: top(self.file, 14), self_fn: top(self.fn, 18), incl_fn: top(incl.fn, 22), busy_ms: Math.round(total - (self.file['(idle)'] ?? 0)) };
}

// ── The page ──────────────────────────────────────────────────────────────────
async function openPage(browser, layout) {
  const { browserContextId } = await browser.send('Target.createBrowserContext');
  const { targetId } = await browser.send('Target.createTarget', { url: 'about:blank', browserContextId });
  const { sessionId } = await browser.send('Target.attachToTarget', { targetId, flatten: true });
  const send = (m, p = {}) => browser.send(m, p, sessionId);
  await send('Emulation.setDeviceMetricsOverride', { width: layout.width, height: layout.height, deviceScaleFactor: 1, mobile: layout.touch });
  await send('Emulation.setTouchEmulationEnabled', { enabled: layout.touch, maxTouchPoints: layout.touch ? 5 : 1 });
  await send('Page.addScriptToEvaluateOnNewDocument', { source: "window.__errors=[];addEventListener('error',(e)=>__errors.push(String(e.message||e.target?.src)),true);addEventListener('unhandledrejection',(e)=>__errors.push(String(e.reason)))" });
  for (const d of ['Performance', 'Profiler', 'HeapProfiler']) await send(`${d}.enable`);
  const evaluate = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  const until = async (expression, what, ms = 60_000) => {
    for (const end = Date.now() + ms; Date.now() < end; await wait(25)) { const v = await evaluate(expression).catch(() => null); if (v) return v; }
    throw new Error(`timed out after ${ms} ms waiting for ${what}`);
  };
  const metrics = async () => Object.fromEntries((await send('Performance.getMetrics')).metrics.map((m) => [m.name, m.value]));
  return { layout, send, evaluate, until, metrics, close: () => browser.send('Target.disposeBrowserContext', { browserContextId }) };
}

const median = (xs) => { if (!xs.length) return null; const s = [...xs].sort((a, b) => a - b); return +s[Math.floor(s.length / 2)].toFixed(1); };
const max = (xs) => (xs.length ? +Math.max(...xs).toFixed(1) : null);
const ms = (s) => Math.round(s * 1000);

async function resting(p) {
  await p.send('HeapProfiler.collectGarbage');
  const m = await p.metrics();
  const dom = await p.evaluate(`({ nodes: document.getElementsByTagName('*').length, msgs: document.querySelectorAll('.feed .msg').length, asks: document.querySelectorAll('.feed [data-ask]').length, stickies: document.querySelectorAll('.feed .ask-top, .feed .ask-bottom').length, height: document.querySelector('.feed').scrollHeight })`);
  return { nodes: dom.nodes, feed_msgs: dom.msgs, data_ask: dom.asks, stickies: dom.stickies, feed_px: dom.height, heap_mb: +(m.JSHeapUsedSize / 1048576).toFixed(1), listeners: m.JSEventListeners };
}

/** A window of `msWin` with nothing arriving: main-thread work by kind, and the idle polls' answer-to-frame. */
async function idleWindow(p, msWin) {
  await p.evaluate('__age.reset()');
  const a = await p.metrics();
  await wait(msWin);
  const b = await p.metrics();
  const frames = await p.evaluate('__age.frames()');
  const calls = await p.evaluate('__age.calls()');
  const d = (k) => ms(b[k] - a[k]);
  return { task_ms: d('TaskDuration'), script_ms: d('ScriptDuration'), style_ms: d('RecalcStyleDuration'), layout_ms: d('LayoutDuration'), style_n: b.RecalcStyleCount - a.RecalcStyleCount, layout_n: b.LayoutCount - a.LayoutCount,
    poll_frame_ms: Object.fromEntries(Object.entries(frames).map(([k, v]) => [k, { n: v.length, median: median(v), max: max(v) }])), calls };
}

async function profiled(p, run) {
  await p.send('Profiler.setSamplingInterval', { interval: 500 });
  await p.send('Profiler.start');
  const value = await run();
  const { profile } = await p.send('Profiler.stop');
  return { value, profile };
}

async function pollWithRows(p) {
  const push = [], act = [], layouts = [], styles = [];
  for (let k = 0; k < 5; k++) {
    await p.evaluate('__age.reset()');
    const m0 = await p.metrics();
    await p.evaluate('__age.arrive(1, 5, 1)');
    const f = await p.until(`(() => { const f = __age.frames(); return f['push:team_message']?.length && f.hub_activity?.length ? f : null; })()`, 'the push and the activity poll, each in a frame');
    const m1 = await p.metrics();
    push.push(...f['push:team_message']); act.push(Math.max(...f.hub_activity));
    layouts.push(m1.LayoutCount - m0.LayoutCount); styles.push(m1.RecalcStyleCount - m0.RecalcStyleCount);
  }
  return { push_frame_ms: { median: median(push), max: max(push) }, activity_frame_ms: { median: median(act), max: max(act) }, layouts_per_round: layouts, styles_per_round: styles };
}

/** A turn edge with no message, 5 times: one agent's state flips and the next roster poll (5 s) reads it; the time
 * from that answer to the end of its frame (the largest hub_agents record of the round: the flipped one). */
async function rosterEdge(p) {
  const f = [];
  for (let k = 0; k < 5; k++) {
    await p.evaluate('__age.reset(), __age.flip()');
    const v = await p.until(`__age.frames().hub_agents?.length ? __age.frames().hub_agents : null`, 'the roster poll after a flip, in a frame');
    f.push(Math.max(...v));
  }
  return { median: median(f), max: max(f) };
}

async function keys(p) {
  await p.evaluate(`(() => { const ta = document.querySelector('.c-input'); ta.focus(); window.__keys = []; let t = 0;
    addEventListener('keydown', (e) => { t = e.timeStamp; }, true);
    ta.addEventListener('input', () => { const t0 = t; requestAnimationFrame(() => setTimeout(() => __keys.push(performance.now() - t0), 0)); });
    return true; })()`);
  for (let i = 0; i < 20; i++) {
    const ch = 'measured'[i % 8];
    await p.send('Input.dispatchKeyEvent', { type: 'keyDown', key: ch, text: ch, unmodifiedText: ch, code: `Key${ch.toUpperCase()}`, windowsVirtualKeyCode: ch.toUpperCase().charCodeAt(0) });
    await p.send('Input.dispatchKeyEvent', { type: 'keyUp', key: ch, code: `Key${ch.toUpperCase()}`, windowsVirtualKeyCode: ch.toUpperCase().charCodeAt(0) });
    await p.until(`__keys.length >= ${i + 1}`, `keystroke ${i + 1} in a frame`);
  }
  const lat = await p.evaluate('__keys');
  await p.evaluate(`(() => { const ta = document.querySelector('.c-input'); ta.value = ''; ta.dispatchEvent(new Event('input', { bubbles: true })); ta.blur(); return true; })()`);
  return { median: median(lat), max: max(lat) };
}

async function scroll(p) {
  const gaps = await p.evaluate(`new Promise((done) => { const el = document.querySelector('.feed'); const gaps = []; let last = 0, n = 0;
    const step = (t) => { if (last) gaps.push(t - last); last = t; el.scrollTop = Math.max(0, el.scrollTop - 150); if (++n < 61) requestAnimationFrame(step); else { el.scrollTop = el.scrollHeight; done(gaps); } };
    requestAnimationFrame(step); })`);
  await p.until(`(() => { const el = document.querySelector('.feed'); return el.scrollHeight - el.scrollTop - el.clientHeight < 24; })()`, 'the feed back at its tail');
  return { median: median(gaps), max: max(gaps), over_33: gaps.filter((g) => g > 33.4).length };
}

/** A press on `name`'s row (on the phone the drawer is opened first, outside the timing), then each frame until `done`. */
const pressRow = (touch, name, done) => `new Promise(async (ok) => {
  if (${touch}) { document.querySelector('.hub-root [aria-label="Projects"]').click(); await new Promise((r) => setTimeout(r, 0)); }
  const row = [...document.querySelectorAll('.proj-row')].find((r) => r.textContent.includes(${JSON.stringify(name)}));
  const t0 = performance.now(); row.querySelector('.proj-pick').click();
  const f = () => (${done} ? ok(+(performance.now() - t0).toFixed(1)) : requestAnimationFrame(f)); requestAnimationFrame(f); })`;
async function switchBack(p) {
  const tail = await p.evaluate(`(() => { const ms = document.querySelectorAll('.feed .msg'); return ms.length ? ms[ms.length - 1].textContent.trim().slice(0, 60) : ''; })()`);
  const away = await p.evaluate(pressRow(p.layout.touch, 'beta', `document.querySelector('.feed')?.textContent.includes('beta-tail-marker')`));
  const back = await p.evaluate(pressRow(p.layout.touch, 'alpha', `(() => { const ms = document.querySelectorAll('.feed .msg'); return ms.length && !document.querySelector('.feed').textContent.includes('beta-tail-marker') && ms[ms.length - 1].textContent.trim().startsWith(${JSON.stringify(tail)}); })()`));
  return { away_ms: away, back_ms: back, after: await resting(p) };
}

/** One message arrives while the list is at its high-water, so the bound cuts: the bottom gap and the newest message
 * id at the bottom before and after (the tail must stay the tail), and the rows held. Read after the frame settles. */
async function cutPosition(p) {
  const read = `(() => { const el = document.querySelector('.feed'); const ms = el.querySelectorAll('.msg[data-msg]');
    return { gap: Math.round(el.scrollHeight - el.scrollTop - el.clientHeight), last: ms[ms.length - 1]?.dataset.msg ?? '', rows: ms.length }; })()`;
  const before = await p.evaluate(read);
  await p.evaluate('__age.reset()');
  await p.evaluate('__age.arrive(1, 0, 1)');
  await p.until(`__age.frames()['push:team_message']?.length`, 'the push in a frame');
  await p.evaluate('new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(true))))');
  return { before, after: await p.evaluate(read) };
}

/** The chat list at its HIGH-WATER, each metric measured at the row count it prints (note 82): before each one the list
 * is filled back to 150 message rows with pushes, and the rows and the held asks (stickies) are read right before it.
 * The push is measured LAST, because its first round crosses the cut (150 -> 100): its rounds print their counts. */
async function highWater(p) {
  const at = () => p.evaluate(`(() => { const el = document.querySelector('.feed'); return { rows: el.querySelectorAll('.msg[data-msg]').length, stickies: el.querySelectorAll('.ask-top, .ask-bottom').length,
    gap: Math.round(el.scrollHeight - el.scrollTop - el.clientHeight), toTail: !!document.querySelector('.to-tail') }; })()`);
  const fill = async () => { const { rows } = await at(); if (rows < 150) await p.evaluate(`__age.arrive(${150 - rows}, 0, 3000)`); return at(); };
  const out = {};
  out.rest = { at: await fill(), ...(await resting(p)) };
  out.idle = { at: await fill(), ...(await idleWindow(p, IDLE_MS)), calls: undefined };
  out.roster_edge_ms = { at: await fill(), ...(await rosterEdge(p)) };
  out.key = { at: await fill(), ...(await keys(p)) };
  out.scroll = { at: await fill(), ...(await scroll(p)) };
  // The push and the activity poll, round by round, each printed with the rows it STARTED at (note 95): only the first
  // round is at 150 (its push crosses the cut); the later ones start near 100.
  await fill();
  const rounds = [];
  for (let k = 0; k < 5; k++) {
    const before = await at();
    await p.evaluate('__age.reset()');
    await p.evaluate('__age.arrive(1, 5, 1)');
    const f = await p.until(`(() => { const f = __age.frames(); return f['push:team_message']?.length && f.hub_activity?.length ? f : null; })()`, 'the push and the activity poll, each in a frame');
    rounds.push({ rows_before: before.rows, stickies: before.stickies, gap_before: before.gap, to_tail_cue: before.toTail, push_frame_ms: +Math.max(...f['push:team_message']).toFixed(1), activity_frame_ms: +Math.max(...f.hub_activity).toFixed(1) });
  }
  out.poll_rounds = rounds;
  return out;
}

/** Ruling 301-8's trace: every write to the feed's scrollTop (the stack's first app frame, the geometry before and after
 * it), and each message row's height at the last write, to say what grew after it. */
const TRACE_INSTALL = `(() => {
  const el = document.querySelector('.feed');
  const desc = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollTop');
  const writes = []; let lastHeights = null; let label = '';
  // Every child of the feed, keyed by its message id or its position and class (a row that is not a message counts too).
  const heights = () => Object.fromEntries([...el.children].map((c, i) => [c.querySelector('[data-msg]')?.dataset.msg ?? c.dataset?.msg ?? ('#' + i + ' ' + c.className), c.offsetHeight]));
  Object.defineProperty(el, 'scrollTop', { configurable: true, get() { return desc.get.call(this); }, set(v) {
    const before = { top: desc.get.call(this), height: this.scrollHeight };
    desc.set.call(this, v);
    const where = (new Error().stack ?? '').split(String.fromCharCode(10)).slice(2, 5).map((l) => l.trim().replace(/[(].*[/]entry[.]js/u, '(entry.js')).join(' < ');
    writes.push({ label, t: Math.round(performance.now()), asked: Math.round(v), before, after: { top: desc.get.call(this), height: this.scrollHeight, gap: Math.round(this.scrollHeight - desc.get.call(this) - this.clientHeight) }, where });
    lastHeights = heights();
  } });
  window.__trace = { writes, mark: (l) => { label = l; return true; },
    grewSinceLastWrite: () => { const now = heights(); const grew = []; const kids = [...el.children]; for (const [id, h] of Object.entries(now)) if (!lastHeights || lastHeights[id] !== h) { const i = Number(/^#([0-9]+)/u.exec(id)?.[1] ?? -1); grew.push({ id, was: lastHeights?.[id] ?? null, now: h, html: i >= 0 ? kids[i].outerHTML.split(String.fromCharCode(10)).join(' ').slice(0, 600) : '' }); } return { grew, sticky: [...el.querySelectorAll('.ask-top, .ask-bottom')].map((m) => ({ id: m.dataset.msg, h: m.offsetHeight, pos: getComputedStyle(m).position })) }; } };
  return true; })()`;
const TRACE_SETTLE = `new Promise((done) => { const el = document.querySelector('.feed'); let last = '', same = 0, n = 0;
  const f = () => { const g = [el.scrollHeight, el.scrollTop, el.querySelectorAll('.msg[data-msg]').length].join(); same = g === last ? same + 1 : 0; last = g;
    if (same >= 30 || ++n > 600) done({ frames: n, height: el.scrollHeight, top: Math.round(el.scrollTop), gap: Math.round(el.scrollHeight - el.scrollTop - el.clientHeight), rows: el.querySelectorAll('.msg[data-msg]').length, cue: !!document.querySelector('.to-tail') }); else requestAnimationFrame(f); };
  requestAnimationFrame(f); })`;

async function state(p, label, { arrival = null } = {}) {
  const r = { label, rest: await resting(p) };
  r.idle = await idleWindow(p, IDLE_MS);
  const prof = await profiled(p, () => wait(IDLE_MS));
  r.idle_profile = attribute(prof.profile, p.where);
  r.poll = await pollWithRows(p);
  r.roster_edge_ms = await rosterEdge(p);
  const k = await profiled(p, () => keys(p));
  r.key = { ...k.value, profile: attribute(k.profile, p.where) };
  const sc = await profiled(p, () => scroll(p));
  r.scroll = { ...sc.value, profile: attribute(sc.profile, p.where) };
  if (arrival) r.arrival = arrival;
  return r;
}

async function inside(setDir) {
  if (!insideRunner()) { say('REFUSED: runs only inside scripts/isolated.mjs (see the header for the line)'); return 96; }
  const started = Date.now();
  say(`load average at start ${loadavg().map((x) => x.toFixed(1)).join(' ')}`);
  mkdirSync(out, { recursive: true });
  const built = await new Promise((ok) => spawn(process.execPath, [fileURLToPath(import.meta.url), 'build'], { cwd: root, stdio: 'inherit' }).on('exit', (c, s) => ok(c ?? s)));
  if (built !== 0) { say(`FAIL build: exit ${built}`); return 1; }
  say(`page built in ${Date.now() - started} ms`);
  const where = sourceMap(join(out, 'page', 'entry.js.map'));
  const page = resolve(out, 'page');
  const types = { '.html': 'text/html', '.js': 'application/javascript', '.css': 'text/css', '.map': 'application/json' };
  const server = createServer((req, res) => {
    let f = resolve(page, `.${new URL(req.url, 'http://x').pathname}`);
    if (f === page || req.url.split('?')[0].endsWith('/')) f = join(f, 'index.html');
    if (!f.startsWith(`${page}/`)) return res.writeHead(404).end();
    try { res.setHeader('Content-Type', types[extname(f)] ?? 'application/octet-stream'); res.end(readFileSync(f)); } catch { res.writeHead(404).end(); }
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${server.address().port}`;
  const { launch } = await import('./cdp.mjs');
  const browser = launch(join(setDir, 'chrome', 'chrome-headless-shell'), { answerMs: 600_000 });
  // `--seed N`: the room of an earlier run, so a before and an after compare the same rows (#301).
  const at = process.argv.indexOf('--seed'), given = at > 0 ? Number(process.argv[at + 1]) : NaN;
  const seed = Number.isInteger(given) && given > 0 ? given : randomInt(1, 2 ** 31);
  const report = { quick: QUICK, nolabels: NOLABELS, seed, started: new Date(started).toISOString(), browser: (await browser.send('Browser.getVersion')).product, layouts: {} };
  say(`browser ${report.browser}; seed ${seed}; room: 2 days of history, then one day (${DAY.messages} messages, ${DAY.activity} activity rows): ${JSON.stringify(DAY.live)} live, ${JSON.stringify(DAY.rest)} by the poll road`);
  const open = async (layout) => {
    const p = await openPage(browser, layout);
    p.where = where;
    const t0 = Date.now();
    await p.send('Page.navigate', { url: `${base}/?seed=${seed}${NOLABELS ? '&nolabels=1' : ''}` });
    await p.until(`window.__age && document.querySelectorAll('.feed .msg').length > 0 && __age.calls().hub_activity?.n >= 1 && __age.calls().hub_agents?.n >= 1`, 'the Hub open on alpha, its first pages read');
    p.opened_ms = Date.now() - t0;
    return p;
  };
  const kept = [];
  try {
    if (TAIL_TRACE) {
      report.tail_trace = {};
      for (const [name, plan] of [['burst-51', [51]], ['50-then-1', [50, 1]]]) {
        const p = await open(LAYOUTS[0]);
        await p.evaluate(TRACE_INSTALL);
        const steps = [];
        for (const n of plan) {
          await p.evaluate(`__trace.mark(${JSON.stringify(`push ${n}`)})`);
          await p.evaluate(`__age.arrive(${n}, 0, 1)`);
          // Settled: 30 frames in a row with no change of the feed's scrollHeight, scrollTop or row count (a fact read
          // from the page, bounded).
          steps.push(await p.evaluate(TRACE_SETTLE));
        }
        report.tail_trace[name] = { steps, writes: await p.evaluate('__trace.writes'), grew: await p.evaluate('__trace.grewSinceLastWrite()') };
        say(`tail trace ${name} ${JSON.stringify(report.tail_trace[name])}`);
        await p.close();
      }
      return 0;
    }
    // #301 ruling 301-5 (2): THE RETURN. A fresh page is hidden while a night's rows arrive, then shown at its tail.
    report.return = {};
    for (const layout of LAYOUTS) {
      const p = await open(layout);
      report.return[layout.name] = await p.evaluate(`__age.night(${NIGHT.messages}, ${NIGHT.activity})`);
      say(`${layout.name} RETURN after a night (${NIGHT.messages} messages, ${NIGHT.activity} activity rows while hidden) ${JSON.stringify(report.return[layout.name])}`);
      await p.close();
    }
    for (const layout of RETURN_ONLY ? [] : LAYOUTS) {
      const L = (report.layouts[layout.name] = {});
      const p = await open(layout);
      kept.push(p);
      L.history = await p.evaluate('__age.history');
      L.open_ms = p.opened_ms;
      say(`${layout.name}: open in ${p.opened_ms} ms`);
      L.fresh = await state(p, 'fresh');
      say(`${layout.name} fresh ${JSON.stringify({ rest: L.fresh.rest, idle: { ...L.fresh.idle, calls: undefined }, poll: L.fresh.poll, roster_edge_ms: L.fresh.roster_edge_ms, key: { ...L.fresh.key, profile: undefined }, scroll: { ...L.fresh.scroll, profile: undefined } })}`);
      const m0 = await p.metrics();
      const live = await profiled(p, () => p.evaluate(`__age.arrive(${DAY.live.messages}, ${DAY.live.activity}, ${DAY.live.ms})`));
      const m1 = await p.metrics();
      L.arrival = { ...live.value, task_ms: ms(m1.TaskDuration - m0.TaskDuration), layout_ms: ms(m1.LayoutDuration - m0.LayoutDuration), layouts: m1.LayoutCount - m0.LayoutCount, styles: m1.RecalcStyleCount - m0.RecalcStyleCount, profile: attribute(live.profile, where) };
      say(`${layout.name} the live hour took ${live.value.ms} ms of ${DAY.live.ms} planned; ${L.arrival.layouts} layouts, ${L.arrival.layout_ms} ms of layout, ${L.arrival.task_ms} ms of main-thread work`);
      L.rest = await p.evaluate(`__age.age(${DAY.rest.messages}, ${DAY.rest.activity})`);
      say(`${layout.name} the other 23 hours by the poll road in ${L.rest.ms} ms (${L.rest.steps} steps)`);
      L.day = await state(p, 'day');
      L.totals = await p.evaluate('__age.totals()');
      say(`${layout.name} day ${JSON.stringify({ rest: L.day.rest, idle: { ...L.day.idle, calls: undefined }, poll: L.day.poll, roster_edge_ms: L.day.roster_edge_ms, key: { ...L.day.key, profile: undefined }, scroll: { ...L.day.scroll, profile: undefined } })}`);
      // #301 delivery 2: the chat list at its HIGH-WATER (150 rows, the most it holds before a cut), measured the same
      // way, and the reading position across the cut one more message makes. Activity is then somewhere between its
      // 600 and 900 rows (not readable from the page).
      const rowsHeld = () => p.evaluate(`document.querySelectorAll('.feed .msg[data-msg]').length`);
      const before = await rowsHeld();
      if (before < 150) await p.evaluate(`__age.arrive(${150 - before}, 0, 3000)`);
      L.high_rows = await rowsHeld();
      L.cut = await cutPosition(p);
      say(`${layout.name} across a cut ${JSON.stringify(L.cut)}`);
      L.high = await highWater(p);
      say(`${layout.name} high-water, each metric at the count it prints (activity rows held: not read, the page's list is not exposed to the entry) ${JSON.stringify(L.high)}`);
      L.unknown = await p.evaluate('__age.unknown()');
      L.errors = await p.evaluate('window.__errors');
    }
    if (!RETURN_ONLY) {
    // #301 delivery 2's named limit: a reader who sits in history while the day arrives is never cut. Its figure: a
    // desktop page scrolled to the middle of its feed before the day's rows arrive, its resting figures and idle work.
    {
      const p = await open(LAYOUTS[0]);
      kept.push(p);
      await p.evaluate(`(() => { const el = document.querySelector('.feed'); el.scrollTop = el.scrollHeight / 2; el.dispatchEvent(new Event('scroll')); return true; })()`);
      await p.until(`!!document.querySelector('.to-tail')`, 'the reader off the tail (the back-to-tail control shown)').catch(() => null);
      await p.evaluate(`__age.arrive(${DAY.live.messages}, ${DAY.live.activity}, ${DAY.live.ms})`);
      await p.evaluate(`__age.age(${DAY.rest.messages}, ${DAY.rest.activity})`);
      report.scrolled_up = { rest: await resting(p), idle: { ...(await idleWindow(p, IDLE_MS)), calls: undefined } };
      say(`desktop-1280 scrolled up through the day ${JSON.stringify(report.scrolled_up)}`);
    }
    // M2: idle traffic for five minutes, a fresh desktop page beside the two day-old pages (all at once: traffic
    // does not depend on CPU), then 100 messages (and 475 activity rows) arriving over 20 s on each.
    const fresh = await open(LAYOUTS[0]);
    const pages = { 'desktop-1280 fresh': fresh, 'desktop-1280 day': kept[0], 'phone-390 day': kept[1] };
    for (const q of Object.values(pages)) await q.evaluate('__age.reset()');
    const t0 = Date.now();
    await wait(TRAFFIC_MS);
    report.traffic_idle = { ms: Date.now() - t0 };
    for (const [k, q] of Object.entries(pages)) report.traffic_idle[k] = await q.evaluate('__age.calls()');
    say(`idle traffic over ${report.traffic_idle.ms} ms ${JSON.stringify(report.traffic_idle)}`);
    report.traffic_arrival = {};
    for (const [k, q] of Object.entries(pages)) {
      await q.evaluate('__age.reset()');
      const a = await q.evaluate('__age.arrive(100, 475, 20000)');
      report.traffic_arrival[k] = { ...a, calls: await q.evaluate('__age.calls()') };
    }
    say(`traffic while 100 messages arrive ${JSON.stringify(report.traffic_arrival)}`);
    // M1's last figure, last because it may change what the page holds: a switch away and back.
    for (const [k, q] of Object.entries(pages)) {
      report.switch = report.switch ?? {};
      report.switch[k] = await switchBack(q);
      say(`switch ${k} ${JSON.stringify(report.switch[k])}`);
    }
    }
  } finally {
    for (const q of kept) await q.close().catch(() => {});
    await browser.close();
    await new Promise((r) => server.close(r));
  }
  report.wall_ms = Date.now() - started;
  report.load_end = loadavg();
  writeFileSync(join(out, 'report.json'), JSON.stringify(report, null, 1));
  say(`report ${relative(root, join(out, 'report.json'))}; wall ${report.wall_ms} ms; load average at end ${loadavg().map((x) => x.toFixed(1)).join(' ')}`);
  for (const [name, L] of Object.entries(report.layouts)) {
    for (const s of ['fresh', 'day']) for (const w of ['idle_profile', 'key', 'scroll']) say(`${name} ${s} ${w} profile ${JSON.stringify(w === 'idle_profile' ? L[s][w] : L[s][w].profile)}`);
    say(`${name} arrival profile ${JSON.stringify(L.arrival.profile)}`);
  }
  return 0;
}

async function main(argv) {
  if (argv[0] === 'build') { if (!insideRunner()) return 96; await build(); return 0; }
  if (!argv[0]) { say('usage: hub-age.mjs <browser set dir> (inside scripts/isolated.mjs --ro <set>)'); return 2; }
  return inside(argv[0]);
}

process.exitCode = await main(process.argv.slice(2));
