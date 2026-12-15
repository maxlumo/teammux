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
//   --trace    ruling 301-7's matched cells only (traceCells below): no figure there is a gate or a threshold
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
// `--trace` (ruling 301-7, note 138): only the trace's matched cells: (a) the phone keystroke, fresh against a day-old page
// holding the same 100 rows; (b) the desktop events at 100 and 150 rows; (d) an idle desktop page fresh and a day old.
const TRACE = process.argv.includes('--trace');
// `--trace-reads` (ruling 301-11 (1)): only (b)'s desktop cells, with every layout read over 1 ms and its caller recorded
// (the stand-in wraps the layout getters, so this pass's frame times are not the trace's figures).
const TRACE_READS = process.argv.includes('--trace-reads');
// `--trace-keys` (ruling 301-11 amended, note 147): only (a)'s phone cells, with the one-owner recorder.
const TRACE_KEYS = process.argv.includes('--trace-keys');
// `--held-top` (ruling 301-12 (4)): only the held row's witness, on its own page (held-top-entry.js: the real Feed),
// at 1280 and 390, at 100 %, page zoom 80 % and 125 % and a CSS zoom of 0.8 and 1.25: the new read against the old.
const HELD_TOP = process.argv.includes('--held-top');
// `--follow-trace` (board #306): fresh desktop cells, each a burst of 51 pushes (under the read wrappers with
// `--slow`); every scrollTop write (its caller), every scroll event the feed receives (the gap it sees), every push
// and every appearance of the back-to-tail cue on one clock; printed for each cell the cue appeared in.
const FOLLOW_TRACE = process.argv.includes('--follow-trace');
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
    build: { target: 'esnext', outDir: dir, emptyOutDir: true, minify: false, sourcemap: true, lib: { entry: join(root, HELD_TOP ? 'scripts/browser/held-top-entry.js' : 'scripts/browser/hub-age-entry.js'), name: 'Fixture', formats: ['es'], fileName: 'entry' }, rollupOptions: { output: { inlineDynamicImports: true } } },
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
  // The follow's and the held ask's own functions, whatever their rank (ruling 301-7: is it 301-1's item C).
  const watched = Object.fromEntries(Object.entries(incl.fn).filter(([k]) => /Feed\.svelte (syncAsk|writeTail|scrollToTail)$|pickAnchor$/u.test(k)).map(([k, v]) => [k, Math.round(v)]));
  const top = (o, n) => Object.entries(o).sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, v]) => [k, Math.round(v), +(100 * v / total).toFixed(1)]);
  return { total_ms: Math.round(total), self_file: top(self.file, 14), self_fn: top(self.fn, 18), incl_fn: top(incl.fn, 22), busy_ms: Math.round(total - (self.file['(idle)'] ?? 0)), watched };
}

// ── The page ──────────────────────────────────────────────────────────────────
async function openPage(browser, layout, zoom = 1) {
  const { browserContextId } = await browser.send('Target.createBrowserContext');
  const { targetId } = await browser.send('Target.createTarget', { url: 'about:blank', browserContextId });
  const { sessionId } = await browser.send('Target.attachToTarget', { targetId, flatten: true });
  const send = (m, p = {}) => browser.send(m, p, sessionId);
  await send('Emulation.setDeviceMetricsOverride', { width: layout.width, height: layout.height, deviceScaleFactor: zoom, mobile: layout.touch });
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

/** ONE key recorder per sampler phase, removed at the phase's end (validator, note 144: recorders stacked on one page,
 * and an earlier one's entry could answer for a later key). It records only the key whose token is armed: keydown's
 * timeStamp to the end of the frame after that key's input event; the synthetic clear is never armed. */
const KEY_RECORDER = `(() => { window.__keyRec?.stop.abort(); const ta = document.querySelector('.c-input'); ta.focus();
  const r = (window.__keyRec = { stop: new AbortController(), token: null, t: 0, out: [] }); const signal = r.stop.signal;
  addEventListener('keydown', (e) => { if (r.token !== null) r.t = e.timeStamp; }, { capture: true, signal });
  ta.addEventListener('input', () => { const tok = r.token, t0 = r.t; if (tok === null) return; r.token = null;
    requestAnimationFrame(() => setTimeout(() => r.out.push({ tok, ms: performance.now() - t0 }), 0)); }, { signal });
  return true; })()`;
const CLEAR_COMPOSER = `(() => { __keyRec.stop.abort(); __keyRec.token = null; const ta = document.querySelector('.c-input'); ta.value = ''; ta.dispatchEvent(new Event('input', { bubbles: true })); ta.blur(); return true; })()`;
/** One key `i` through the recorder: its latency in ms. */
async function oneKey(p, i) {
  const ch = 'measured'[i % 8];
  await p.evaluate(`__keyRec.token = ${i}`);
  await p.send('Input.dispatchKeyEvent', { type: 'keyDown', key: ch, text: ch, unmodifiedText: ch, code: `Key${ch.toUpperCase()}`, windowsVirtualKeyCode: ch.toUpperCase().charCodeAt(0) });
  await p.send('Input.dispatchKeyEvent', { type: 'keyUp', key: ch, code: `Key${ch.toUpperCase()}`, windowsVirtualKeyCode: ch.toUpperCase().charCodeAt(0) });
  return p.until(`__keyRec.out.find((k) => k.tok === ${i})?.ms ?? null`, `keystroke ${i + 1} in a frame`);
}
async function keys(p) {
  await p.evaluate(KEY_RECORDER);
  const lat = [];
  for (let i = 0; i < 20; i++) lat.push(await oneKey(p, i));
  await p.evaluate(CLEAR_COMPOSER);
  return { median: median(lat), max: max(lat) };
}

async function scroll(p) {
  const gaps = await p.evaluate(`new Promise((done) => { const el = document.querySelector('.feed'); const gaps = []; let last = 0, n = 0;
    const step = (t) => { if (last) gaps.push(t - last); last = t; el.scrollTop = Math.max(0, el.scrollTop - 150); if (++n < 61) requestAnimationFrame(step); else { el.scrollTop = el.scrollHeight; done(gaps); } };
    requestAnimationFrame(step); })`);
  await following(p);
  return { median: median(gaps), max: max(gaps), over_33: gaps.filter((g) => g > 33.4).length };
}
/** The page FOLLOWING its tail by its own fact (#301 note 127): the back-to-tail cue gone, not a geometric gap, which is
 * reached one frame before the scroll event that sets the page's follow state. */
const following = (p) => p.until(`!!document.querySelector('.feed .msg[data-msg]') && !document.querySelector('.to-tail.to-bottom')`, 'the page following its tail (the back-to-tail cue cleared)');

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
  // Every metric starts on a page that is following, even when the list already holds 150 (note 127).
  const fill = async () => { await following(p); const { rows } = await at(); if (rows < 150) await p.evaluate(`__age.arrive(${150 - rows}, 0, 3000)`); await following(p); return at(); };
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
    await following(p);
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
/** Board #306: the follow's timeline. The page's own state is not read; what it does is: every write to the feed's
 * scrollTop (the caller), every scroll event the feed receives (scrollTop, scrollHeight, the gap at that instant),
 * every push (the stand-in logs it), and the back-to-tail cue appearing or going; a write run in an animation frame
 * names the frame's scheduler, and a scroll event that sees a gap names the blocks that grew since the last write. */
const FOLLOW_INSTALL = `(() => {
  const el = document.querySelector('.feed'), log = (window.__followLog = []);
  const desc = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollTop');
  const geo = () => ({ top: Math.round(desc.get.call(el)), height: el.scrollHeight, gap: Math.round(el.scrollHeight - desc.get.call(el) - el.clientHeight), rows: el.querySelectorAll('.msg[data-msg]').length });
  const frames = (skip) => (new Error().stack ?? '').split(String.fromCharCode(10)).slice(skip, skip + 3).map((l) => l.trim().replace(/[(].*[/]entry[.]js/u, '(entry.js')).join(' < ');
  // A write run inside an animation frame has no caller on its stack: the frame's SCHEDULER is kept beside it.
  const raf = window.requestAnimationFrame.bind(window); let scheduler = '';
  window.requestAnimationFrame = (cb) => { const s = frames(2) + ' < ' + frames(5); return raf((t) => { const was = scheduler; scheduler = s; try { cb(t); } finally { scheduler = was; } }); };
  // Which blocks changed height between the last write and a scroll event: the growth the event's gap includes.
  const sizes = () => [...el.children].map((c, i) => [(c.dataset.msg ?? c.querySelector('[data-msg]')?.dataset.msg ?? '') + ' #' + i + ' ' + String(c.className).split(' ')[0] + (c.querySelector('.steps') ? ' +steps' : ''), c.offsetHeight]);
  let atWrite = null, muts = {};
  // What changed in the feed since the last write (mutations by kind, attribute and the target's class), and the font
  // doors (a web font finishing, the app's own font swap): which work grew the blocks the event's gap includes.
  new MutationObserver((list) => { for (const m of list) { const k = m.type + ':' + (m.attributeName ?? '') + ':' + String(m.target.className ?? m.target.parentElement?.className ?? '').split(' ')[0]; muts[k] = (muts[k] ?? 0) + 1; } })
    .observe(el, { subtree: true, childList: true, attributes: true, characterData: true });
  document.fonts?.addEventListener('loadingdone', (e) => log.push({ t: +performance.now().toFixed(1), ev: 'fonts-done', faces: e.fontfaces.map((f) => f.family), ...geo() }));
  document.addEventListener('tmux:font', () => log.push({ t: +performance.now().toFixed(1), ev: 'font-swap', ...geo() }));
  const grew = () => { if (!atWrite) return []; const was = new Map(atWrite); return sizes().map(([k, h]) => ({ k, d: h - (was.get(k) ?? 0) })).filter((x) => x.d !== 0).sort((a, b) => Math.abs(b.d) - Math.abs(a.d)).slice(0, 4); };
  Object.defineProperty(el, 'scrollTop', { configurable: true, get() { return desc.get.call(this); }, set(v) {
    const before = geo(); desc.set.call(this, v);
    log.push({ t: +performance.now().toFixed(1), ev: 'write', before, after: geo(), where: frames(2), frame: scheduler });
    atWrite = sizes(); muts = {};
  } });
  el.addEventListener('scroll', () => { const g = geo(); log.push({ t: +performance.now().toFixed(1), ev: 'scroll', ...g, grew: g.gap >= 40 ? grew() : [], muts: g.gap >= 40 ? Object.entries(muts).sort((a, b) => b[1] - a[1]).slice(0, 6) : [] }); }, { capture: true });
  let shown = false;
  log.push({ t: +performance.now().toFixed(1), ev: 'install', ...geo() });
  new MutationObserver(() => { const now = !!document.querySelector('.to-tail.to-bottom'); if (now !== shown) { shown = now; log.push({ t: +performance.now().toFixed(1), ev: now ? 'cue-shown' : 'cue-gone', ...geo() }); } })
    .observe(document.body, { childList: true, subtree: true });
  return true; })()`;
const TRACE_SETTLE = `new Promise((done) => { const el = document.querySelector('.feed'); let last = '', same = 0, n = 0;
  const f = () => { const g = [el.scrollHeight, el.scrollTop, el.querySelectorAll('.msg[data-msg]').length].join(); same = g === last ? same + 1 : 0; last = g;
    if (same >= 30 || ++n > 600) done({ frames: n, height: el.scrollHeight, top: Math.round(el.scrollTop), gap: Math.round(el.scrollHeight - el.scrollTop - el.clientHeight), rows: el.querySelectorAll('.msg[data-msg]').length, cue: !!document.querySelector('.to-tail') }); else requestAnimationFrame(f); };
  requestAnimationFrame(f); })`;

// ── Ruling 301-7's trace (note 138), on demand: `--trace` ─────────────────────
const settle = (p) => p.evaluate('new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => r(true), 0))))');
/** What the page holds when a sample starts: rows, held asks, anchors, the gap, the cue, nodes (in the feed and in all). */
const facts = (p) => p.evaluate(`(() => { const el = document.querySelector('.feed'); const rows = [...el.querySelectorAll('.msg[data-msg]')];
  return { rows: rows.length, newest: rows.at(-1)?.dataset.msg, last100: rows.slice(-100).map((x) => x.dataset.msg).join(), stickies: el.querySelectorAll('.ask-top, .ask-bottom').length,
    anchors: el.querySelectorAll('[data-ask]').length, gap: Math.round(el.scrollHeight - el.scrollTop - el.clientHeight), cue: !!document.querySelector('.to-tail.to-bottom'),
    feed_nodes: el.getElementsByTagName('*').length, nodes: document.getElementsByTagName('*').length,
    live_dots: document.querySelectorAll('.live-dot').length, running_animations: document.getAnimations().filter((a) => a.playState === 'running').length }; })()`);
const shown = ({ last100, ...x }) => x;

/** One sample: `run` between two reads of the main thread's counters, settled two frames after; with the long frames
 * the page saw meanwhile (each script mapped to its source file) and its writes to stored state. */
async function sample(p, run) {
  await p.evaluate('__age.reset()');
  const m0 = await p.metrics();
  const value = await run();
  await settle(p);
  const m1 = await p.metrics();
  const d = (k) => +(1000 * (m1[k] - m0[k])).toFixed(1);
  const loafs = (await p.evaluate('__age.loafs()')).map((f) => ({ ...f, scripts: f.scripts.map((x) => ({ ...x, at: x.at >= 0 ? p.atChar(x.at) : null })) }));
  return { value, task_ms: d('TaskDuration'), script_ms: d('ScriptDuration'), style_ms: d('RecalcStyleDuration'), layout_ms: d('LayoutDuration'),
    style_n: m1.RecalcStyleCount - m0.RecalcStyleCount, layout_n: m1.LayoutCount - m0.LayoutCount, loafs, writes: await p.evaluate('__age.writes()') };
}

/** (a) One keystroke at a time into the composer, each its own sample: its latency (keydown to the end of the frame after
 * its input event), the main thread's script, style and layout in it, and what it wrote to stored state. */
async function keySamples(p, n) {
  await p.evaluate(KEY_RECORDER);
  const out = [];
  for (let i = 0; i < n; i++) {
    out.push(await sample(p, async () => +(await oneKey(p, i)).toFixed(1)));
  }
  await p.evaluate(CLEAR_COMPOSER);
  const col = (k) => ({ median: median(out.map((x) => x[k])), max: max(out.map((x) => x[k])) });
  const written = {};
  for (const x of out) for (const [k, w] of Object.entries(x.writes)) { const t = (written[k] ??= { n: 0, bytes: 0 }); t.n += w.n; t.bytes += w.bytes; }
  return { n, latency_ms: col('value'), script_ms: col('script_ms'), style_ms: col('style_ms'), layout_ms: col('layout_ms'), style_n: col('style_n'), layout_n: col('layout_n'),
    long_frames: out.flatMap((x) => x.loafs), written_per_key: Object.fromEntries(Object.entries(written).map(([k, w]) => [k, { writes: +(w.n / n).toFixed(2), chars: Math.round(w.bytes / n) }])) };
}

/** After a cell's 51 pushes: the page at its tail holding `wanted` rows. A page left not following by the burst (note
 * 127's sequence: a push between a jump and its scroll event; more often under the read wrappers) is brought back the
 * person's way, the back-to-tail cue pressed, and that is printed with the states before it. */
async function toTail(p, wanted) {
  await p.until(`document.querySelector('.feed [data-msg="m5191"]')`, 'the 51st push rendered');
  await settle(p);
  const pushed = shown(await facts(p));
  const pressed = await p.evaluate(`(() => { const c = document.querySelector('.to-tail.to-bottom'); c?.click(); return !!c; })()`);
  await following(p);
  await p.until(`document.querySelectorAll('.feed .msg[data-msg]').length === ${wanted}`, `${wanted} rows at the tail`);
  return { pushed, cue_pressed: pressed };
}

/** Ruling 301-12 (4): the held row's witness at each width and zoom, summarised: per kind of previous row and edge the
 * largest |new - old| in both spaces and the control's (the sticky row's own raw offsetTop); per sweep whether the
 * transitions agree (same rows, same states, each at the same scroll position or one pixel from it); the jumps. */
async function heldTopWitness({ browser, base }) {
  const out = {};
  // Zooms that change layout (ruling 301-13 (1), note 184: one above and one below 100 %): a PAGE zoom as Chromium's
  // browser zoom applies it [inferred: zoom for device scale], a layout viewport 1/z as wide at a device scale of z, so the
  // same screen holds 1/z the CSS pixels; and a CSS zoom of 0.8 and of 1.25 on the root at a device scale of 1 (how the
  // app applies its own UI zoom on the phone and in the browser, ruling 301-14). The device scale
  // alone changed no layout (ec40c1fa's run printed the same numbers).
  const ZOOMS = [{ name: '100 %', scale: 1, css: null }, { name: 'page zoom 80 %', scale: 0.8, css: null }, { name: 'page zoom 125 %', scale: 1.25, css: null }, { name: 'CSS zoom 0.8', scale: 1, css: '0.8' }, { name: 'CSS zoom 1.25', scale: 1, css: '1.25' }];
  for (const layout of LAYOUTS) for (const z of ZOOMS) {
    if (process.argv.includes('--one') && (layout !== LAYOUTS[0] || z !== ZOOMS[0])) continue;   // a check of the witness itself
    const shown = { ...layout, width: Math.round(layout.width / z.scale), height: Math.round(layout.height / z.scale) };
    const p = await openPage(browser, shown, z.scale);
    try {
      await p.send('Page.navigate', { url: `${base}/${z.css ? `?zoom=${z.css}` : ''}` });
      await p.until('window.__ready?.()', 'the witness feed rendered');
      const r = await p.evaluate('__heldTop()');
      const table = {};
      const add = (row, edge) => {
        const k = `${row.prev} / ${edge}`, c = (table[k] ??= { samples: 0, held: 0, max_diff: 0, control_max_diff_held: 0 });
        c.samples++;
        c.max_diff = Math.max(c.max_diff, +Math.abs(row.raw.new - row.raw.old).toFixed(3));
        if (row.held) { c.held++; c.control_max_diff_held = Math.max(c.control_max_diff_held, Math.abs(row.raw.control - row.raw.old)); }
      };
      for (const sw of r.sweeps) for (const row of sw.rows) add(row, row.edge);
      for (const row of r.grown) add({ ...row, held: true }, 'top, after the row above grew');
      const sweeps = r.sweeps.map((t) => {
        // Ruling 301-14 (2): the same rows and states, each transition at the same reachable position or at most TWO
        // reachable positions (steps of the scroller's quantum) from the old read's.
        const same = t.seq.old.length === t.seq.new.length && t.seq.old.every((o, i) => { const n = t.seq.new[i]; return o.key === n.key && o.edge === n.edge && o.held === n.held && Math.abs(o.i - n.i) <= 2; });
        const steps = t.seq.old.map((o, i) => Math.abs(o.i - (t.seq.new[i]?.i ?? o.i)));
        return { direction: t.direction, quantum: t.quantum, transitions: t.seq.old.length, verdict: same ? 'equal' : 'DIFFERENT', shifted_by_one_position: steps.filter((d) => d === 1).length, shifted_by_two: steps.filter((d) => d === 2).length, old: t.seq.old, new: t.seq.new };
      });
      const key = `${layout.name} @ ${z.name}`;
      out[key] = { viewport: `${shown.width}x${shown.height} at device scale ${z.scale}`, terms: r.terms, table, sweeps, jumps: r.jumps.map((j) => ('landed' in j ? { ...j, diff: j.landed - j.expected } : j)) };
      say(`held-top ${key} ${JSON.stringify(out[key])}`);
    } finally { await p.close(); }
  }
  return out;
}

async function traceCells({ open, report, seed, parts = 'abd', readsOnly = false }) {
  const T = (report.trace = { phone_keys: [], desktop_cells: [], idle: {} });
  const day = async (p) => {
    await p.evaluate(`__age.arrive(${DAY.live.messages}, ${DAY.live.activity}, ${DAY.live.ms})`);
    await p.evaluate(`__age.age(${DAY.rest.messages}, ${DAY.rest.activity})`);
    const seq = await p.evaluate('__age.totals().messages');
    await p.until(`document.querySelector('.feed [data-msg="m${seq}"]')`, "the day's last message rendered");
    await following(p);
    return seq;
  };
  // (a) Phone width: three fresh cells and three day-old cells (validator's note 97 setup: the day, then the pushes that
  // make the cut 150 -> 100 happen, so both hold exactly 100 rows), alternating, each its own browser context.
  for (let n = 1; n <= (parts.includes('a') ? 3 : 0); n++) {
    for (const mode of n % 2 ? ['fresh', 'day'] : ['day', 'fresh']) {
      const p = await open(LAYOUTS[1]);
      try {
        let pushed = 0;
        if (mode === 'day') {
          const seq = await day(p);
          pushed = 151 - (await facts(p)).rows;
          await p.evaluate(`__age.arrive(${pushed}, 0, 1500)`);
          await p.until(`(() => { const r = document.querySelectorAll('.feed .msg[data-msg]'); return r.length === 100 && r[r.length - 1].dataset.msg === 'm${seq + pushed}'; })()`, 'the day page cut to 100 at its new tail');
        }
        await following(p);
        await p.evaluate('__age.reset()');
        await p.until(`__age.frames().hub_agents?.length`, 'a roster answer in a frame before the sample');
        const before = await facts(p);
        const stored = await p.evaluate('__age.stored()');
        // The stock sampler first (20 keys back to back, note 97's figure), then each key alone with its parts.
        const backToBack = await keys(p);
        const prof = await profiled(p, () => keySamples(p, 20));
        const cell = { repetition: n, mode, pushed_to_cut: pushed, before: shown(before), stored_chars_before: stored, back_to_back_ms: backToBack, ...prof.value, profile: attribute(prof.profile, p.where), after: shown(await facts(p)), stored_chars_after: await p.evaluate('__age.stored()') };
        // The control, ONE thing changed: the agents' live states swapped (a day page's writers all idle; a fresh page's
        // all working), read from the page once the roster has drawn it, then the stock sampler again.
        await p.evaluate(`__age.reset(), ${mode === 'day' ? '__age.idle()' : '__age.busyAll()'}`);
        await p.until(`__age.frames().hub_agents?.length`, 'the roster answer with the swapped live states, in a frame');
        await settle(p);
        await following(p);
        cell.control = { swapped: mode === 'day' ? 'every agent idle' : 'every agent working', before: shown(await facts(p)), back_to_back_ms: await keys(p) };
        T.phone_keys.push(cell);
        say(`trace (a) phone ${mode} ${JSON.stringify({ ...cell, long_frames: cell.long_frames.length, profile: { busy_ms: cell.profile.busy_ms, self_fn: cell.profile.self_fn.slice(0, 8), watched: cell.profile.watched } })}`);
      } finally { await p.close(); }
    }
  }
  // (b) Desktop width: three pairs of cells at 100 and 150 rows with the same newest 100 (validator's note 101 setup: the
  // 150 cell opens on 99 rows, both take 51 pushes); per cell three samples of each event, profiled per event kind.
  for (let n = 1; n <= (parts.includes('b') ? 3 : 0); n++) {
    let pair;
    for (const wanted of n % 2 ? [100, 150] : [150, 100]) {
      const p = await open(LAYOUTS[0], `&first=${wanted === 150 ? 99 : 100}${readsOnly ? '&reads=1' : ''}`);
      try {
        await p.evaluate('__age.arrive(51, 0, 1500)');
        const prep = await toTail(p, wanted);
        await p.evaluate('__age.reset()');
        await p.until(`__age.frames().hub_agents?.length`, 'a roster answer in a frame before the samples');
        const first = await facts(p);
        if (pair !== undefined && pair !== first.last100) throw new Error('the pair does not hold the same newest 100 rows');
        pair = first.last100;
        const cell = { repetition: n, wanted, prep, events: {} };
        const kinds = {
          activity: async () => { await p.evaluate('__age.arrive(0, 5, 1)'); return +(await p.until(`__age.frames()['hub_activity:rows']?.at(-1) ?? null`, 'an activity batch in a frame')).toFixed(1); },
          roster: async () => { await p.evaluate('__age.flip()'); return +(await p.until(`__age.frames().hub_agents?.at(-1) ?? null`, 'the roster edge in a frame')).toFixed(1); },
          scroll: async () => (await scroll(p)).median,
          push: async () => { await p.evaluate('__age.arrive(1, 0, 1)'); return +(await p.until(`__age.frames()['push:team_message']?.at(-1) ?? null`, 'the push in a frame')).toFixed(1); },
        };
        for (const [kind, run] of Object.entries(kinds)) {
          const samples = [];
          const prof = await profiled(p, async () => {
            for (let k = 0; k < 3; k++) {
              // The push cuts at 150: the 150 cell is filled back to 150 before each push sample, and each prints its count.
              if (kind === 'push' && wanted === 150) { const { rows } = await facts(p); if (rows < 150) { await p.evaluate(`__age.arrive(${150 - rows}, 0, 1500)`); await p.until(`document.querySelectorAll('.feed .msg[data-msg]').length === 150`, 'refilled to 150'); } }
              await following(p);
              const before = shown(await facts(p));
              if (readsOnly) await p.evaluate('__age.readsOn()');
              const s = await sample(p, run);
              const slowReads = readsOnly ? (await p.evaluate('__age.reads()')).map((r) => ({ ...r, stack: r.stack.map((l) => p.atLine(l)) })) : undefined;
              samples.push({ before, slow_reads: slowReads, ms: s.value, task_ms: s.task_ms, script_ms: s.script_ms, style_ms: s.style_ms, layout_ms: s.layout_ms, style_n: s.style_n, layout_n: s.layout_n, long_frames: s.loafs, after: shown(await facts(p)) });
            }
          });
          cell.events[kind] = { samples, profile: attribute(prof.profile, p.where) };
        }
        T.desktop_cells.push(cell);
        say(`trace (b) desktop ${wanted} rows ${JSON.stringify(prep)} ${JSON.stringify(Object.fromEntries(Object.entries(cell.events).map(([k, e]) => [k, { samples: e.samples.map(({ long_frames, ...x }) => ({ ...x, long_frames: long_frames.map((f) => [f.ms, f.style_layout_start, f.scripts.map((s) => [s.fn, s.ms, s.forced_style_layout_ms])]) })), watched: e.profile.watched, busy_ms: e.profile.busy_ms }])))}`);
      } finally { await p.close(); }
    }
  }
  // The reviewer's control (note 146): the same scroll pass on cells whose room has NO person's message (so no [data-ask]
  // row and no held ask), at 100 and 150 rows; the browser's own layout count per 60 frames, and the slow reads.
  for (const wanted of parts.includes('c') ? [100, 150] : []) {
    const p = await open(LAYOUTS[0], `&first=${wanted === 150 ? 99 : 100}&nohuman=1${readsOnly ? '&reads=1' : ''}`);
    try {
      const opened = shown(await facts(p));
      await p.evaluate('__age.arrive(51, 0, 1500)');
      const { pushed, cue_pressed: pressed } = await toTail(p, wanted);
      const samples = [];
      for (let k = 0; k < 3; k++) {
        await following(p);
        const before = shown(await facts(p));
        if (readsOnly) await p.evaluate('__age.readsOn()');
        const s = await sample(p, async () => (await scroll(p)).median);
        const slowReads = readsOnly ? (await p.evaluate('__age.reads()')).map((r) => ({ ...r, stack: r.stack.map((l) => p.atLine(l)) })) : undefined;
        samples.push({ before, slow_reads: slowReads, ms: s.value, task_ms: s.task_ms, script_ms: s.script_ms, style_ms: s.style_ms, layout_ms: s.layout_ms, style_n: s.style_n, layout_n: s.layout_n, long_frames: s.loafs.length });
      }
      (T.no_ask_scroll ??= []).push({ wanted, opened, pushed, cue_pressed_before: pressed, samples });
      say(`trace no-ask scroll ${wanted} rows ${JSON.stringify({ opened, pushed, pressed })} ${JSON.stringify(samples.map(({ slow_reads, ...x }) => ({ ...x, slow_reads: slow_reads?.length })))}`);
    } finally { await p.close(); }
  }
  if (!parts.includes('d')) return;
  // (d) Desktop width, nothing arriving: one page fresh, then the same page a day old; 60 s each (10 s with --quick), every answer's frame
  // by method and every long frame (the 0.8 s frame after a read/unread answer, delivery 1's note, if still there).
  {
    const p = await open(LAYOUTS[0]);
    try {
      for (const label of ['fresh', 'day']) {
        if (label === 'day') await day(p);
        await following(p);
        const before = shown(await facts(p));
        const s = await sample(p, async () => { await wait(2 * IDLE_MS); return p.evaluate('__age.frames()'); });
        T.idle[label] = { before, ...s, value: undefined, frames: Object.fromEntries(Object.entries(s.value).map(([k, v]) => [k, { n: v.length, median: median(v), max: max(v) }])) };
        say(`trace (d) desktop idle ${2 * IDLE_MS / 1000} s ${label} ${JSON.stringify(T.idle[label])}`);
      }
    } finally { await p.close(); }
  }
}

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
  const built = await new Promise((ok) => spawn(process.execPath, [fileURLToPath(import.meta.url), 'build', ...(HELD_TOP ? ['--held-top'] : [])], { cwd: root, stdio: 'inherit' }).on('exit', (c, s) => ok(c ?? s)));
  if (built !== 0) { say(`FAIL build: exit ${built}`); return 1; }
  say(`page built in ${Date.now() - started} ms`);
  const where = sourceMap(join(out, 'page', 'entry.js.map'));
  // A long frame's script names a character of the bundle: its source file through the same map.
  const bundle = readFileSync(join(out, 'page', 'entry.js'), 'utf8');
  const starts = [0]; for (let i = 0; i < bundle.length; i++) if (bundle.charCodeAt(i) === 10) starts.push(i + 1);
  // A stack line 'at fn (…/entry.js:L:C)' as 'fn <source file>'.
  const atLine = (l) => { const m = /^at (?:(.*?) \()?.*\/entry\.js:(\d+):(\d+)\)?$/u.exec(l); return m ? `${m[1] ?? '(anonymous)'} ${group(where(Number(m[2]) - 1, Number(m[3]) - 1))}` : l; };
  const atChar = (c) => { let lo = 0, hi = starts.length - 1; while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (starts[mid] <= c) lo = mid; else hi = mid - 1; } return group(where(lo, c - starts[lo])); };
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
  const open = async (layout, query = '') => {
    const p = await openPage(browser, layout);
    p.where = where; p.atChar = atChar; p.atLine = atLine;
    const t0 = Date.now();
    await p.send('Page.navigate', { url: `${base}/?seed=${seed}${NOLABELS ? '&nolabels=1' : ''}${query}` });
    await p.until(`window.__age && document.querySelectorAll('.feed .msg').length > 0 && __age.calls().hub_activity?.n >= 1 && __age.calls().hub_agents?.n >= 1`, 'the Hub open on alpha, its first pages read');
    p.opened_ms = Date.now() - t0;
    return p;
  };
  const kept = [];
  try {
    if (FOLLOW_TRACE) {
      report.follow_trace = [];
      for (let n = 0; n < 8; n++) {
        // Opened by hand so the timeline starts with the feed element, before the first page and the first tail write.
        const p = await openPage(browser, LAYOUTS[0]);
        p.where = where; p.atChar = atChar;
        try {
          await p.send('Page.navigate', { url: `${base}/?seed=${seed}${process.argv.includes('--slow') ? '&reads=1' : ''}` });
          await p.until(`!!document.querySelector('.feed')`, 'the feed element', 60_000);
          await p.evaluate(FOLLOW_INSTALL);
          await p.until(`window.__age && document.querySelectorAll('.feed .msg').length > 0 && __age.calls().hub_activity?.n >= 1 && __age.calls().hub_agents?.n >= 1`, 'the Hub open on alpha, its first pages read');
          await settle(p);
          (await p.evaluate('__followLog')).length;
          await p.evaluate(`__followLog.push({ t: +performance.now().toFixed(1), ev: 'opened', cue: !!document.querySelector('.to-tail.to-bottom') })`);
          await p.evaluate('__age.arrive(51, 0, 1500)');
          await p.until(`document.querySelector('.feed [data-msg="m5191"]')`, 'the 51st push rendered');
          await settle(p);
          const end = shown(await facts(p));
          const log = await p.evaluate('__followLog');
          const cue = log.findIndex((e) => e.ev === 'cue-shown');
          const cell = { n, end, cue_at: cue, opened_at: log.findIndex((e) => e.ev === 'opened'), window: cue >= 0 ? log.filter((e) => e.ev !== 'frame' || false).slice(Math.max(0, log.filter((e) => e.ev !== 'frame').findIndex((e) => e.ev === 'cue-shown') - 30), log.filter((e) => e.ev !== 'frame').findIndex((e) => e.ev === 'cue-shown') + 5) : null, events: log.length };
          report.follow_trace.push(cell);
          say(`follow-trace cell ${n} ${JSON.stringify(cell)}`);
        } finally { await p.close(); }
      }
      writeFileSync(join(out, 'report.json'), JSON.stringify({ ...report, wall_ms: Date.now() - started }, null, 1));
      say(`report ${relative(root, join(out, 'report.json'))}; wall ${Date.now() - started} ms`);
      return 0;
    }
    if (HELD_TOP) {
      report.held_top = await heldTopWitness({ browser, base });
      writeFileSync(join(out, 'report.json'), JSON.stringify({ ...report, wall_ms: Date.now() - started }, null, 1));
      say(`report ${relative(root, join(out, 'report.json'))}; wall ${Date.now() - started} ms`);
      return 0;
    }
    if (TRACE || TRACE_READS || TRACE_KEYS) {
      await traceCells({ open, report, seed, parts: TRACE ? 'abd' : `${TRACE_KEYS ? 'a' : ''}${TRACE_READS ? 'bc' : ''}`, readsOnly: TRACE_READS });
      writeFileSync(join(out, 'report.json'), JSON.stringify({ ...report, wall_ms: Date.now() - started, load_end: loadavg() }, null, 1));
      say(`report ${relative(root, join(out, 'report.json'))}; wall ${Date.now() - started} ms; load average at end ${loadavg().map((x) => x.toFixed(1)).join(' ')}`);
      return 0;
    }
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
