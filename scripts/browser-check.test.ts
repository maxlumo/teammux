import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// Board #93: `pnpm run test:browser`. What can be checked without a browser is checked here: the set
// is never skipped (a missing image refuses by name and publishes nothing), an existing set is used
// without docker, the on-demand round-2 control refuses when its lines moved, and the matrix is the
// eight named cases. The browser cases themselves run only through `pnpm run test:browser`.
import { test } from 'node:test';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DEFAULT_DIR, DIR_ENV, IMAGE, KEY, prepare, round2Placement, setsRoot } from './browser-check.mjs';
import { CASES, establish, judge, runCases } from './browser/agents-save.mjs';
import { launch } from './browser/cdp.mjs';
import { tallyAfter } from './browser/cross-origin.mjs';
import { RECEIPT, Refusal } from './mac-check.mjs';

/** A script-src source for `body`, made with node:crypto called directly (board #251: the expectation is the text). */
const sha = (body: string) => `'sha256-${createHash('sha256').update(body).digest('base64')}'`;

test('the sets live on the NVMe by default, and the override must be a plain absolute path', () => {
  assert.equal(setsRoot({ env: {} }), '/opt/dlami/nvme/work/teammux/browser');
  assert.equal(DEFAULT_DIR, '/opt/dlami/nvme/work/teammux/browser');
  assert.equal(setsRoot({ env: { [DIR_ENV]: '/x/browser' } }), '/x/browser');
  assert.throws(() => setsRoot({ env: { [DIR_ENV]: 'rel/dir' } }), Refusal);
  assert.throws(() => setsRoot({ env: { [DIR_ENV]: '/a:b' } }), Refusal);
});

test('a missing pinned image refuses with the pull that fixes it, and publishes nothing', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'browser-sets-'));
  const calls: string[][] = [];
  const docker = (args: string[]) => { calls.push(args); return { status: 1, stdout: '', stderr: 'No such image' }; };
  await assert.rejects(prepare({ env: { [DIR_ENV]: dir }, docker }), (e: Error) => e instanceof Refusal && e.message.includes(`docker pull ${IMAGE}`));
  assert.deepEqual(calls.map((c) => c[0]), ['image'], 'only asked whether the image is here');
  assert.deepEqual(readdirSync(dir), [], 'no set and no stage left');
});

test('a prepared set is used as it is, without docker', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'browser-sets-'));
  mkdirSync(join(dir, KEY, 'chrome'), { recursive: true });
  writeFileSync(join(dir, KEY, 'chrome', 'chrome-headless-shell'), '');
  const set = await prepare({ env: { [DIR_ENV]: dir }, docker: () => { throw new Error('docker must not run'); } });
  assert.deepEqual(set, { dir: join(dir, KEY), outcome: 'used' });
});

test('a prepared set is the image\'s browser directory under its receipt', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'browser-sets-'));
  const docker = (args: string[]) => {
    if (args[0] === 'cp') { mkdirSync(args[2], { recursive: true }); writeFileSync(join(args[2], 'chrome-headless-shell'), ''); }
    return { status: 0, stdout: args[0] === 'create' ? 'c0ffee\n' : '', stderr: '' };
  };
  const set = await prepare({ env: { [DIR_ENV]: dir }, docker });
  assert.equal(set.outcome, 'published');
  assert.deepEqual(JSON.parse(readFileSync(join(dir, KEY, RECEIPT), 'utf8')), { kind: 'browser', key: 'chrome-headless-shell-148.0.7778.96' });
  assert.ok(existsSync(join(dir, KEY, 'chrome', 'chrome-headless-shell')));
});

test('the round-2 control puts #90 round 2 placement back, and refuses by name when the lines moved', () => {
  // Synthetic source (reviewer, #93 P1): the gate never reads the real page for this control, so an
  // edit of those two lines in AgentsPage breaks only `--control round2`, which says so by name.
  const page = '<a>{#if !backendsFront && error}<b/>{/if}</a><c>{#if backendsFront && error}<d/>{/if}</c>';
  assert.equal(round2Placement(page), '<a>{#if section && error}<b/>{/if}</a><c>{#if !section && error}<d/>{/if}</c>');
  assert.throws(() => round2Placement(page.replace('{#if !backendsFront && error}', '{#if moved}')), /no longer has exactly one `\{#if !backendsFront && error\}`/);
});

test('a browser that cannot start, or dies by a signal, ends the run at once and by name', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'browser-gone-'));
  const page = join(dir, 'page');
  mkdirSync(page);
  const script = (name: string, body: string, mode = 0o755) => { const p = join(dir, name); writeFileSync(p, `#!/bin/sh\n${body}\n`, { mode }); return p; };
  const killed = script('killed.sh', 'kill -9 $$');
  // validator-2's two piped terminal paths: a browser that reads the first request, then dies.
  const readThenKilled = script('read-then-killed.sh', 'head -c 1 <&3 >/dev/null; kill -9 $$');
  const unexecutable = script('unexecutable', 'exit 0', 0o644);
  for (const [binary, said] of [[join(dir, 'absent'), /ENOENT/u], [unexecutable, /EACCES/u], [killed, /signal SIGKILL|its protocol pipe (broke|closed)/u], [readThenKilled, /signal SIGKILL|its protocol pipe (broke|closed)/u]] as const) {
    const lines: string[] = [];
    const started = Date.now();
    const failed = await runCases({ binary, uiDir: page, pinned: 'HeadlessChrome/148.0.7778.96', log: (l: string) => lines.push(l) });
    assert.deepEqual(failed, ['browser']);
    assert.match(lines.join('\n'), /FAIL browser: it did not start: the browser is gone/u);
    assert.match(lines.join('\n'), said);
    assert.match(lines.join('\n'), /remove the prepared set .* and run pnpm run test:browser again/u, 'with the one instruction that fixes it');
    assert.ok(Date.now() - started < 5000, `returned in ${Date.now() - started} ms`);
  }
  // validator-2's note 28: a stand-in that answers the version, then dies at the first page request.
  // Every case fails by name (setup failed: the browser is gone), never an uncaught throw.
  const late = script('late.sh', `head -c 1 <&3 >/dev/null; printf '{"id":1,"result":{"product":"HeadlessChrome/148.0.7778.96"}}\\000' >&4; head -c 1 <&3 >/dev/null; kill -9 $$`);
  const lines: string[] = [];
  const failed = await runCases({ binary: late, uiDir: page, pinned: 'HeadlessChrome/148.0.7778.96', log: (l: string) => lines.push(l) });
  assert.deepEqual(failed, CASES.map((c) => c.id), lines.join('\n'));
  assert.ok(lines.slice(1).every((l) => /^FAIL \S+ null — setup failed: the browser is gone/u.test(l)), lines.join('\n'));
  // The reviewer's note on fbb515d0: launch() itself throws (its private profile cannot be made):
  // the run rejects by name and the page server it started is closed, not left listening.
  // No other row of this file leaves a listener, so the end state is none at all.
  const servers = () => process.getActiveResourcesInfo().filter((r) => r === 'TCPServerWrap').length;
  const tmp = process.env.TMPDIR;
  process.env.TMPDIR = join(dir, 'no-such-dir');
  try {
    await assert.rejects(runCases({ binary: killed, uiDir: page, pinned: 'x', log: () => {} }), /ENOENT/u);
  } finally {
    if (tmp === undefined) delete process.env.TMPDIR; else process.env.TMPDIR = tmp;
  }
  // (A closed listener leaves the list a moment after its close callback: poll, at most 2 s.)
  for (const end = Date.now() + 2000; servers() !== 0 && Date.now() < end;) await new Promise((r) => setTimeout(r, 20));
  assert.equal(servers(), 0, 'the page server is closed');
  // The reviewer's control (note 22): a live process that closes its protocol pipes, and one that
  // keeps them open and never answers. Each is refused by name, and close() ends the process.
  for (const [body, said, answerMs] of [['exec 3<&- 4>&-; sleep 30', /its protocol pipe (broke|closed)/u, 15_000], ['sleep 30', /no answer to Browser.getVersion in 300 ms/u, 300]] as const) {
    const started = Date.now();
    const alive = launch(script(`alive-${answerMs}.sh`, body), { answerMs });
    await assert.rejects(alive.send('Browser.getVersion'), said);
    await alive.close();
    assert.ok(Date.now() - started < 5000, `refused and ended in ${Date.now() - started} ms`);
  }
  const gone = launch(join(dir, 'absent'));
  await gone.close();
  await assert.rejects(gone.send('Browser.getVersion'), /the browser is gone/u, 'a request after the end is refused, never left waiting');
});

test('the matrix is four layouts by two outcomes, by name', () => {
  assert.deepEqual(CASES.map((c) => c.id), [
    'wide-1280/mixed', 'wide-1280/quiet', 'reduced-850/mixed', 'reduced-850/quiet',
    'stacked-650/mixed', 'stacked-650/quiet', 'phone-390/mixed', 'phone-390/quiet',
  ]);
});

test('a failed visibility names the condition that failed, with its numbers (ruling 93-2)', () => {
  const box = { l: 0, t: 0, r: 650, b: 900 };
  const view = { viewport: { w: 1280, h: 900 }, cut: 'body', running: [] };
  const row = { visible: true, rects: 1, shown: true, w: 200, h: 30, rect: { l: 0, t: 100, r: 200, b: 130 }, box, ...view };
  const text = 'grok-1 (teammux): permission denied; application not confirmed: grok-2 (other): its recipe is not readable';
  const hidden = { text, visible: false, rects: 1, shown: true, w: 0, h: 24, rect: { l: 650, t: 40, r: 900, b: 64 }, box, ...view, running: ['CSSTransition on div.err'] };
  const c = { outcome: 'mixed' };
  assert.deepEqual(judge(c, { alerts: [{ ...hidden, visible: true, w: 250 }], saves: 1, category: 'backends', backends: row }), [], 'control: visible passes');
  assert.deepEqual(judge(c, { alerts: [hidden], saves: 1, category: 'backends', backends: row }), [
    'the result alert is in the page but NOT VISIBLE in its pane: rects 1, checkVisibility true, 0x24 px inside the box {"l":0,"t":0,"r":650,"b":900} (viewport 1280x900, cut by body), its rect {"l":650,"t":40,"r":900,"b":64}, running animations: CSSTransition on div.err',
  ]);
  assert.deepEqual(judge({ outcome: 'quiet' }, { alerts: [], saves: 2, category: 'agents', backends: { visible: false, missing: true } }), [
    '2 saves were sent, not 1', 'the stored category is agents, not backends', "grok's harness row is not visible: not in the page",
  ]);
});

test('a pass needs a confirming sample; a first green at the deadline never passes unconfirmed (ruling 93-3)', async () => {
  // A scripted page: each sample is green (true) or red (false), and the clock reads `t`; the deadline is 100.
  const run = async (script: boolean[], clock: number[]) => {
    let i = 0, t = 0;
    const sample = async () => { t = clock[i] ?? t; return script[i++] ?? false; };
    return establish({ sample, judge: (green: boolean) => (green ? [] : ['red']), deadline: 100, now: () => t, wait: async () => {} });
  };
  assert.deepEqual(await run([true, true], [0, 1]), { seen: true, why: [], samples: 2 }, 'confirmed at once');
  assert.deepEqual(await run([true, false, true, true], [0, 1, 2, 3]), { seen: true, why: [], samples: 4 }, 'a failed confirmation is sampled again within the deadline');
  assert.deepEqual(await run([false, false, true, false], [0, 50, 100, 101]), { seen: false, why: ['a passing sample was NOT CONFIRMED by the next one', 'red'], samples: 4 }, 'the first green AT the deadline does not pass on its own');
  assert.deepEqual(await run([false, true, true], [0, 100, 101]), { seen: true, why: [], samples: 3 }, 'a green at the deadline that its next sample confirms passes');
  assert.deepEqual(await run([false, false], [0, 100]), { seen: false, why: ['red'], samples: 2 }, 'never green: the last reasons');
});

test('the reading filter cases are eight steps at desktop and phone, by name (board #195)', async () => {
  const { READING_CASES } = await import('./browser/reading-filter.mjs');
  const steps = ['off-on-kept', 'off-on-survivor', 'off-on-none-visible', 'on-off', 'round-trip', 'per-frame', 'long-reply', 'tail'];
  assert.deepEqual(READING_CASES.map((c: { id: string }) => c.id), ['desktop-1280', 'phone-390'].flatMap((l) => steps.map((s) => `${l}/${s}`)));
});

test('the build step refuses outside the runner before any write, and takes no path from its caller (board #198)', async () => {
  const { spawnSync } = await import('node:child_process');
  // An owned scratch run directory with a sentinel where the build would empty its page directory.
  const run = mkdtempSync(join(tmpdir(), 'browser-build-guard-'));
  mkdirSync(join(run, 'test-browser', 'page'), { recursive: true });
  writeFileSync(join(run, 'test-browser', 'page', 'sentinel.txt'), 'keep');
  const script = new URL('./browser-check.mjs', import.meta.url).pathname;
  const r = spawnSync(process.execPath, [script, 'build', join(run, 'aimed')], { encoding: 'utf8', env: { PATH: process.env.PATH ?? '', ISOLATED_RUN_DIR: run } });
  assert.equal(r.status, 96, r.stderr);
  assert.match(r.stderr, /REFUSED: the build step runs only inside scripts\/isolated\.mjs/u);
  assert.equal(readFileSync(join(run, 'test-browser', 'page', 'sentinel.txt'), 'utf8'), 'keep', 'nothing was emptied');
  assert.ok(!existsSync(join(run, 'aimed')), 'nothing was built where the caller pointed');
  const source = readFileSync(script, 'utf8');
  assert.match(source, /if \(argv\[0\] === 'build'\) return buildStep\(argv\[1\] === 'round2', argv\[2\]\);/u, 'the arguments are the control and which page (board #238), never a path');
  assert.match(source, /async function buildStep\(control, which\) \{\s*if \(!insideRunner\(\)\) \{[\s\S]*?\}\n\s*const step = which === 'csp' \? buildCsp\(pagesDir\(\)\) : which === 'noise' \? buildNoise\(pagesDir\(\)\) : which === 'cross' \? buildCross\(pagesDir\(\)\) : which === 'sub' \? buildSub\(pagesDir\(\)\) : which === 'black' \? buildBlack\(pagesDir\(\)\) : buildPage\(pagesDir\(\), control\);/u, 'the refusal comes first, before Vite is imported; every page goes to pagesDir() (the device-road page too, board #236, the cross-origin page, board #249, the pages under page/, board #250, and the pure black Hub, board #260)');
});

test('the CSP cases: enforced at 1280, enforced with a changed inline script at 390, and a control with no policy (board #238)', async () => {
  const { CSP_CASES, servedPolicy, appsPolicy } = await import('./browser/csp.mjs');
  assert.deepEqual(CSP_CASES.map((c: { id: string }) => c.id), ['desktop-1280/enforced', 'phone-390/enforced-changed-script', 'desktop-1280/control-no-policy']);
  // The rig's policy follows ui.rs's rule; the hash is made here from the script's text (board #251).
  assert.equal(servedPolicy('<head><script>window.__a = 1;</script><script type="module" src="./a.js"></script>'),
    appsPolicy().replace("script-src 'self' 'wasm-unsafe-eval';", `script-src 'self' 'wasm-unsafe-eval' ${sha('window.__a = 1;')};`));
  assert.equal(servedPolicy('<head></head>'), appsPolicy());
});

test('the pure black cases: black at 1280 and 390, and the other three styles at 1280 (board #260)', async () => {
  const { PURE_BLACK_CASES, judge } = await import('./browser/pure-black.mjs');
  assert.deepEqual(PURE_BLACK_CASES.map((c: { id: string }) => c.id), ['desktop-1280/black', 'phone-390/black', 'desktop-1280/brand', 'desktop-1280/light', 'desktop-1280/paper']);
  // The judge, on main's measured black (ac33cb19: sidebar 6,6,12; feed 2,2,5) and on the fixed one.
  const black = [0, 0, 0, 255], raised = [28, 28, 28, 255];
  const fixed = { sidebar: black, feed: black, composer: raised, open: raised, hovered: [255, 255, 255, 19], '--bg': black, '--bg2': black, '--bg3': black, '--nav-bg': black };
  const desk = { style: 'black', touch: false };
  assert.deepEqual(judge(desk, fixed), []);
  assert.deepEqual(judge(desk, { ...fixed, sidebar: [6, 6, 12, 255], feed: [2, 2, 5, 255] }), ['sidebar is [6,6,12,255], not black', 'feed is [2,2,5,255], not black']);
  // What is raised is held at its measured value, not at "not black": a lighter composer fails as a black one does.
  assert.deepEqual(judge(desk, { ...fixed, composer: black, hovered: [0, 0, 0, 0] }), ['the raised composer is [0,0,0,255], measured [28,28,28,255]', 'the raised hovered is [0,0,0,0], measured [255,255,255,19]']);
  assert.deepEqual(judge(desk, { ...fixed, open: [40, 40, 40, 255] }), ['the raised open is [40,40,40,255], measured [28,28,28,255]']);
  // A phone has no pointer: no hovered row is asked of it; its open drawer must wear 1px of --border.
  const edge = { width: '1px', color: [255, 255, 255, 19] };
  const phone = { style: 'black', touch: true };
  assert.deepEqual(judge(phone, { ...fixed, hovered: null, edge }), []);
  assert.deepEqual(judge(phone, { ...fixed, hovered: null, edge: null }), ["the open drawer's edge is null, not 1px of [255,255,255,19]"]);
  assert.equal(judge(phone, { ...fixed, hovered: null, edge: { ...edge, color: [0, 0, 0, 255] } }).length, 1);
  // The other styles: a literal token is held exactly, so a one-channel palette change fails; the feed (a
  // color-mix) and --nav-bg (translucent) keep one channel for the canvas's rounding.
  const { OTHER_STYLES } = await import('./browser/pure-black.mjs');
  const brand = { style: 'brand', touch: false };
  assert.deepEqual(judge(brand, { ...OTHER_STYLES.brand }), []);
  assert.deepEqual(judge(brand, { ...OTHER_STYLES.brand, '--bg': [11, 10, 15, 255] }), ['--bg is [11,10,15,255], main has [10,10,15,255]']);
  assert.deepEqual(judge(brand, { ...OTHER_STYLES.brand, '--hub-tab-frame': [6, 6, 11, 255] }), ['--hub-tab-frame is [6,6,11,255], main has [6,6,10,255]']);
  assert.deepEqual(judge(brand, { ...OTHER_STYLES.brand, feed: [13, 12, 18, 255], '--nav-bg': [12, 13, 20, 242] }), []);
  assert.equal(judge(brand, { ...OTHER_STYLES.brand, feed: [14, 12, 18, 255] }).length, 1);
});

test('the ask dock cases ride the pure black page; the visible judge fails main\'s page and an open dock by default (board #259)', async () => {
  const { ASK_DOCK_CASES, judgeVisible } = await import('./browser/ask-dock.mjs');
  assert.deepEqual(ASK_DOCK_CASES.map((c: { id: string }) => c.id), ['desktop-1280/visible', 'desktop-1280/position', 'phone-390/visible', 'phone-390/keyboard', 'phone-390/black', 'phone-390/names', 'desktop-1280/names', 'phone-390/skip', 'desktop-1280/skip']);
  // Measured on the dock's page at 1280 (the test:browser run of #259).
  const feed = { top: 42, bottom: 790, height: 748 }, composer = { top: 859, bottom: 893, height: 34 }, record = { top: -2921, bottom: -2869, height: 52 };
  const folded = { vh: 900, feed, dock: { top: 790, bottom: 819, height: 29 }, line: { top: 791, bottom: 819, height: 28 }, composer, record, opts: 0, open: 'false', who: 'alice', more: '+1', count: null };
  const opened = { ...folded, feed: { top: 42, bottom: 560, height: 518 }, dock: { top: 560, bottom: 819, height: 260 }, card: { top: 589, bottom: 811, height: 222 }, opts: 2, open: 'true', count: '1 / 2' };
  assert.deepEqual(judgeVisible(folded, opened), []);
  // main 8e76600e: no dock at all, the card in the feed 2,508 px and more above the viewport.
  const main = { vh: 900, feed: { top: 42, bottom: 819, height: 777 }, dock: null, line: null, composer, record, opts: 0, open: null, who: null, more: null, count: null };
  assert.deepEqual(judgeVisible(main, main), ['no dock']);
  assert.match(judgeVisible({ ...folded, open: 'true', opts: 2 }, opened).join(), /did not start folded/u, 'an arrival that opens the dock fails');
  assert.match(judgeVisible({ ...folded, record: { top: 300, bottom: 352, height: 52 } }, opened).join(), /proves nothing/u, 'the ask in view: the fixture failed, not the dock');
  assert.match(judgeVisible(folded, { ...opened, card: { top: 589, bottom: 880, height: 291 } }).join(), /not inside the viewport above the composer/u);  // Ruling 259-3: the same point pressed twice. With the line at the dock's TOP (64b114e9) opening moved it up;
  // a close asked for, a moved line or a card off the bubbles' edge each fail by name.
  const { judgeSamePoint } = await import('./browser/ask-dock.mjs');
  const ln = { top: 791, bottom: 819, left: 287 }, chev = { left: 1036, right: 1060 };
  const good = { folded: { line: ln }, pressedOpen: { open: 'true', line: ln }, second: { open: 'false', chev, closes: 0, head: { right: 1080 }, headPad: 20, q: { left: 420, right: 900 }, qLine: { left: 287, right: 1034 } }, chevOpen: { open: 'true', chev }, opened: { closes: 0, cardBox: { left: 291 }, bubble: { left: 291 }, cap: '374px' } };
  assert.deepEqual(judgeSamePoint(good), []);
  assert.match(judgeSamePoint({ ...good, pressedOpen: { open: 'true', line: { ...ln, top: 561 } } }).join(), /the line moved/u);
  assert.match(judgeSamePoint({ ...good, opened: { ...good.opened, closes: 1 } }).join(), /1 close\(s\) asked for/u);
  assert.match(judgeSamePoint({ ...good, opened: { ...good.opened, cardBox: { left: 252 } } }).join(), /left edge 252/u);
  assert.match(judgeSamePoint({ ...good, opened: { ...good.opened, cap: '' } }).join(), /no cap/u);
  // b1fb3702 at 390: the line stopped at the reading column, the question 14 characters wide.
  assert.match(judgeSamePoint({ ...good, second: { ...good.second, chev: { left: 1000, right: 1000 }, q: { left: 420, right: 520 } } }).join(), /not at the row's end.*under half/u);
});

// Board #296: the Scheduled section's browser judge, each failure by name; every sample required (rulings 296-2 (F5), 296-3).
test('the dash cases: seven rows, set/fired/cancelled elsewhere at the poll, a row opened with its id and no control, the same point folding it (#296)', async () => {
  const { DASH_CASES, judgeWakes } = await import('./browser/dash-wakes.mjs');
  assert.deepEqual(DASH_CASES.map((c: { id: string }) => c.id), ['desktop-1280/wakes', 'phone-390/wakes']);
  const row = (text: string, top = 200) => ({ text, open: 'false', left: 12, right: 378, top, bottom: top + 44, height: 44 });
  const first = { section: true, heading: 'Scheduled · 7', shown: 5, more: '2 more', overflow: 0,
    rows: [row('05:05 late lead → dev @dev check the build once it ends'), row('05:35 in 24m lead → dev @dev read the deploy log'), row('06:00 in 49m ops → qa web @qa re-run the e2e suite'),
      row('06:40 in 1h every 30m dev → dev @dev next patrol of the queue')] };
  const good = { first, set: { rows: [row('x @dev a wake set just now')] }, fired: { rows: [row('y')] }, elsewhere: { rows: [row('y')] },
    opened: { opened: 1, body: 'a\nthen restart the gateway only if nothing differs\nand say so in the room', meta: '#3 · Set by lead · 09:00', controls: 0 }, again: { opened: 0 } };
  const j = (patch: Record<string, unknown>) => judgeWakes({ ...good, ...patch }, { width: 390 }).join();
  assert.deepEqual(judgeWakes(good, { width: 390 }), []);
  assert.deepEqual(judgeWakes({ ...good, first: { section: false } }, { width: 390 }), ['no Scheduled section']);
  // Board #297: the repeating wake's row without its interval is red by name.
  const noInterval = { ...first, rows: [...first.rows.slice(0, 3), row('06:40 in 1h dev → dev @dev next patrol of the queue')] };
  assert.deepEqual(judgeWakes({ ...good, first: noInterval }, { width: 390 }), ["the repeating wake's row does not say its interval (board #297)"]);
  // validator-2's measurement on round 1: a missing sample passed the judge.
  assert.match(j({ fired: undefined }), /no 'fired' sample/u);
  assert.match(j({ set: { rows: [] } }), /set after the first read is not listed/u);
  assert.match(j({ fired: { rows: [row('@dev check the build once it ends')] } }), /fired is still listed/u);
  assert.match(j({ elsewhere: { rows: [row('@lead weekly review')] } }), /cancelled elsewhere is still listed/u);
  assert.match(j({ opened: { ...good.opened, controls: 1 } }), /holds 1 control/u);
  assert.match(j({ opened: { ...good.opened, meta: 'Set by lead' } }), /does not say its id/u);
  assert.match(j({ again: { opened: 1 } }), /did not fold it/u);
  assert.match(j({ first: { ...first, rows: [row('x', 200), { ...row('y'), height: 28 }] } }), /under the control height/u);
});

// Board #298 (rulings 298-1 (5), 298-2 (4)): the three-acts case's judge. Each close by ITS door with the feed's
// closed word, the 390 wrap before the presses, the next ask folded with the focus on the line; each failure by name.
test('the three-acts case: each real press closes its ask by its own door; the 390 row wraps first (#298)', async () => {
  const { judgeSkip } = await import('./browser/ask-dock.mjs');
  const row = (texts: string[]) => ({ acts: texts.map((text) => ({ text })) });
  const en = ['Skip', "Won't answer", 'Discuss in chat'], zh = ['跳过', '不回答', '在聊天里讨论'];
  const folded = { open: 'false', opts: 0, focused: 'ask-dock-line svelte-x' };
  const good = { 'en-dark': row(en), 'en-light': row(en), 'zh-dark': row(zh), 'zh-light': row(zh),
    before: { count: '1 / 3', more: null, acts: [{ text: 'Skip', top: 657 }, { text: "Won't answer", top: 657 }, { text: 'Discuss in chat', top: 705 }] },
    seqs: ['82', '83', '90'], after: [folded, folded],
    end: { closed: ['skip:82', 'dismiss:83', 'answer:90'], states: { 82: 'Skipped', 83: "Won't answer", 90: 'Answered' } } };
  assert.deepEqual(judgeSkip(good, { phone: true }), []);
  // validator-2's control: a dismissal where the skip should be passed the round-1 judge.
  const wrongDoor = { ...good, end: { closed: ['dismiss:82', 'dismiss:83', 'answer:90'], states: { 82: "Won't answer", 83: "Won't answer", 90: 'Answered' } } };
  assert.match(judgeSkip(wrongDoor, { phone: true }).join(), /the page was asked \["dismiss:82".*after skip, the feed's record of ask 82 reads "Won't answer", not "Skipped"/u);
  assert.match(judgeSkip({ ...good, end: { ...good.end, closed: ['skip:82', 'skip:82', 'dismiss:83', 'answer:90'] } }).join(), /the page was asked/u, 'a second close at the skip\'s point');
  const flat = { ...good, before: { ...good.before, acts: good.before.acts.map((a) => ({ ...a, top: 657 })) } };
  assert.match(judgeSkip(flat, { phone: true }).join(), /did not wrap/u);
  assert.deepEqual(judgeSkip(flat), [], 'at 1280 the row need not wrap');
  assert.match(judgeSkip({ ...good, after: [{ ...folded, focused: 'compose-text' }, folded] }).join(), /after skip the focus is on "compose-text"/u);
  assert.match(judgeSkip({ ...good, before: { ...good.before, count: '1 / 2' } }).join(), /proves nothing/u);
  assert.match(judgeSkip({ ...good, 'zh-light': row(['跳过', '不答', '在聊天里讨论']) }).join(), /zh light: the acts row reads/u);
});

test('the device-road cases: the road on a non-secure origin at 390, and a control without wasm-unsafe-eval at 1280 (board #236)', async () => {
  const { NOISE_CASES } = await import('./browser/noise.mjs');
  assert.deepEqual(NOISE_CASES.map((c: { id: string }) => c.id), ['phone-390/device-road', 'desktop-1280/control-no-wasm-unsafe-eval']);
  const { FLAGS } = await import('./browser/cdp.mjs');
  assert.ok(FLAGS.some(([f]: [string]) => f === '--host-resolver-rules=MAP gateway.lan 127.0.0.1'), 'the non-secure origin is a name mapped to loopback');
});

test('the rig\u2019s script finder reads the ONE set of vectors ui.rs reads (ruling 238-3 (1))', async () => {
  const { scriptHashes } = await import('./browser/csp.mjs');
  const { vectors } = JSON.parse(readFileSync(new URL('../src-tauri/src/server/csp-vectors.json', import.meta.url), 'utf8'));
  assert.ok(vectors.length >= 10);
  for (const v of vectors) assert.deepEqual(scriptHashes(v.html), v.scripts.map(sha), v.what);
});

test('the product\u2019s own index.html is judged by parse5, the standard\u2019s parser (ruling 238-2 (1), 238-3 (1))', async () => {
  const { inlineScripts, scriptHashes } = await import('./browser/csp.mjs');
  // The source, and the BUILT file when this checkout has one (Vite keeps a classic inline script verbatim).
  for (const file of ['../index.html', '../dist/index.html']) {
    const url = new URL(file, import.meta.url);
    if (file.startsWith('../dist') && !existsSync(url)) continue;
    const html = readFileSync(url, 'utf8');
    const scripts = inlineScripts(html);
    assert.equal(scripts.length, 1, `${file}: the one #517 normaliser`);
    // What ui.rs's own row reads by plain search: the body between the bare <script> and the next </script>.
    const plain = html.split('<script>')[1]!.split('</script>')[0]!;
    assert.equal(scripts[0]!.body, plain, file);
    assert.deepEqual(scriptHashes(html), [`'sha256-${createHash('sha256').update(plain).digest('base64')}'`], file);
  }
});

test('the project page cases: a held last picture (first load, adopted; desktop, phone) and an author colour scheme in four app x system themes (board #213)', async () => {
  const { PAGE_CASES } = await import('./browser/project-page.mjs');
  assert.deepEqual(PAGE_CASES.map((c: { id: string }) => c.id), ['desktop-1280/first-load-held', 'desktop-1280/adopted-held', 'phone-390/first-load-held', 'phone-390/adopted-held',
    'desktop-1280/app-dark-system-light', 'desktop-1280/app-dark-system-dark', 'desktop-1280/app-light-system-dark', 'desktop-1280/app-light-system-light', 'desktop-1280/refresh-fresh']);
  // Ruling 213-4 (d): the door holds the picture until the case releases it; no hold time, no sleep.
  const source = readFileSync(new URL('./browser/project-page.mjs', import.meta.url), 'utf8');
  assert.doesNotMatch(source, /setTimeout|HELD_MS/u, 'the project page cases wait on facts, not on time');
  assert.match(source, /release\(\) === 0/u, 'the held picture is released by the case, after the held state is read');
});

// Board #299 (rulings 299-2, 299-3): the cross-origin cases WAIT on the door's tally of CSS background requests, and
// ONE READ DECIDES, in ONE function (ruling 299-4): the wait answers its word, the snapshot its last poll read and the
// failure reasons made from that snapshot; the case only spreads those reasons, so the row asserts what the case uses.
// The row owns its clock (each step moves it 25 ms; the bound is 100 ms, so the steps end at 25, 50, 75 and 100).
// Mutants: the wait removed (a single read) turns the late cases red; a loop that steps after its last read misses the
// last step's request; reasons made from the live log after the answer pass the case whose request came too late.
test('cross-origin: the door\'s tally is waited on and one read decides: whole at once, later, at the last step, or red at its bound with that read\'s counts (#299)', async () => {
  const want = ['logo.png', 'logo.svg', 'sub/pic.png', 'style-bg.png', 'rule-bg.png', 'var-bg.png'];
  const clock = (late: string[] | null, at: number, asked: string[]) => {
    let t = 0;
    return { now: () => t, step: async () => { t += 25; if (late && t === at) asked.push(...late); } };
  };
  const whole = [...want, ...want];
  const short = (name: string) => whole.filter((w, i) => !(w === name && i >= want.length));
  const first = await tallyAfter([...whole], { ms: 100, ...clock(null, 0, []) });
  assert.deepEqual([first.word, first.why], ['whole at the first read', []]);
  const lateAsked = short('rule-bg.png');
  const later = await tallyAfter(lateAsked, { ms: 100, ...clock(['rule-bg.png'], 75, lateAsked) });
  assert.deepEqual([later.word, later.why], ['whole later', []]);
  const lastAsked = short('style-bg.png');
  const last = await tallyAfter(lastAsked, { ms: 100, ...clock(['style-bg.png'], 100, lastAsked) });
  assert.deepEqual([last.word, last.why], ['whole later', []], 'whole at the last step: the loop reads after its last step');
  // Never whole within the bound, and whole only AFTER the wait returned: the case is red with the wait's own counts.
  const tooLate = short('var-bg.png');
  const never = await tallyAfter(tooLate, { ms: 100, ...clock(null, 0, tooLate) });
  tooLate.push('var-bg.png');
  assert.deepEqual([never.word, never.why], ['not whole at 100 ms', ['the door was asked for var-bg.png 1 time(s), not by both frames']]);
});
