#!/usr/bin/env node
// `pnpm run test:browser` (board #93): the editor's save result, MEASURED in a real browser.
//
// The incident (#90 round 2, 2026-11-09): a mount test passed while the "saved, but not applied" alert
// was in the DOM and hidden in an 850 px desktop pane; only validator's Chromium rig, kept in an ignored
// temp/, saw it. This is that rig, retained: the real AgentsPage and stylesheet against a mocked RPC,
// 4 layouts × 2 outcomes (scripts/browser/agents-save.mjs). Mocked-RPC browser evidence, not a device.
//
// Two steps, as check:mac:
//   1. on the HOST, the pinned browser is used as a prepared set, or prepared once from the pinned
//      local image (docker create + cp, offline). Nothing is skipped: no image, no set or another
//      browser version fails by name with the one instruction that fixes it;
//   2. in scripts/isolated.mjs (no network, private HOME), the set mounted read-only by --ro: one Vite
//      build of the fixture page, then the cases.
// `--control round2` (on demand, never in the gate) builds the page with #90 round 2's alert placement
// put back; reduced-850 must then fail by name.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, realpathSync, writeFileSync } from 'node:fs';
import { dirname, isAbsolute, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ensureSet, Refusal } from './mac-check.mjs';
import { insideRunner } from './isolation-guard.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const DIR_ENV = 'TEAMMUX_BROWSER_DIR';
export const DEFAULT_DIR = '/opt/dlami/nvme/work/teammux/browser';
/** The pinned browser: Chrome for Testing's headless shell inside this image, by digest. */
export const IMAGE = 'mcr.microsoft.com/playwright:v1.60.0-noble@sha256:9bd26ad900bb5e0f4dee75839e957a89ae89c2b7ab1e76050e559790e946b948';
export const IN_IMAGE = '/ms-playwright/chromium_headless_shell-1223/chrome-headless-shell-linux64';
export const PINNED = 'HeadlessChrome/148.0.7778.96';
export const KEY = 'chrome-headless-shell-148.0.7778.96';
const BINARY = 'chrome-headless-shell';
const say = (line) => console.error(`[test:browser] ${line}`);

/** Where the prepared sets live: $TEAMMUX_BROWSER_DIR, else the default (rebuildable data on this host's NVMe). */
export function setsRoot({ env = process.env } = {}) {
  const v = env[DIR_ENV];
  if (v === undefined || v === '') return DEFAULT_DIR;
  if (!isAbsolute(v) || /[:,"\\]/u.test(v)) throw new Refusal(`${DIR_ENV} must be an absolute path with no ':', ',', '"' or '\\': ${JSON.stringify(v)}`);
  return v;
}

/** The host step: the set, used or prepared from the pinned image. */
export async function prepare({ env = process.env, docker = (args) => spawnSync('docker', args, { encoding: 'utf8' }) } = {}) {
  const set = await ensureSet(setsRoot({ env }), KEY, 'browser', (stage) => {
    if (docker(['image', 'inspect', '--format', '{{.Id}}', IMAGE]).status !== 0) {
      throw new Refusal(`the pinned browser image is not on this host: run \`docker pull ${IMAGE}\` once (it needs the network)`);
    }
    const made = docker(['create', IMAGE]);
    if (made.status !== 0) throw new Refusal(`docker create ${IMAGE} failed: ${made.stderr.trim()}`);
    const id = made.stdout.trim();
    try {
      const cp = docker(['cp', `${id}:${IN_IMAGE}`, join(stage, 'chrome')]);
      if (cp.status !== 0) throw new Refusal(`docker cp of the browser failed: ${cp.stderr.trim()}`);
    } finally {
      docker(['rm', id]);
    }
  });
  if (!existsSync(join(set.dir, 'chrome', BINARY))) throw new Refusal(`${set.dir} holds no ${BINARY}: remove it and run again`);
  return set;
}

/** #90 round 2's placement of the save-result alert, put back in the page's source (the on-demand red
 * control). Refuses, by name, when the two lines are no longer exactly where #90 left them. */
export function round2Placement(code) {
  const lines = [['{#if !backendsFront && error}', '{#if section && error}'], ['{#if backendsFront && error}', '{#if !section && error}']];
  for (const [now] of lines) {
    if (code.split(now).length !== 2) throw new Refusal(`--control round2: AgentsPage.svelte no longer has exactly one \`${now}\`; the control must be rewritten for the new placement`);
  }
  return lines.reduce((c, [now, then]) => c.replace(now, then), code);
}

/** One Vite build of a fixture page (`entry`, under scripts/browser/) into `dir`: a real component, the
 * real stylesheet. */
async function buildOne(out, dir, entry, plugins) {
  const { build } = await import('vite');
  const result = await build({
    configFile: false, root, publicDir: false, cacheDir: join(out, 'vite-cache'), logLevel: 'error', plugins,
    build: { target: 'esnext', outDir: dir, emptyOutDir: true, minify: false, lib: { entry: join(root, 'scripts/browser', entry), name: 'Fixture', formats: ['es'], fileName: 'entry' }, rollupOptions: { output: { inlineDynamicImports: true } } },
  });
  const output = (Array.isArray(result) ? result : [result])[0].output;
  const js = output.find((x) => x.type === 'chunk').fileName;
  const css = output.filter((x) => x.type === 'asset' && x.fileName.endsWith('.css')).map((x) => `<link rel="stylesheet" href="${x.fileName}">`).join('');
  writeFileSync(join(dir, 'index.html'), `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">${css}</head><body><script type="module" src="${js}"></script></body></html>`);
}

/** The editor's save result (AgentsPage) at page/, the first cases' page: its build empties page/, so the
 * pages under it are built after it by their own child (`buildSub`, board #250). */
async function buildPage(out, control) {
  const { svelte } = await import('@sveltejs/vite-plugin-svelte');
  const plugins = [svelte({ configFile: false })];
  if (control) plugins.unshift({ name: 'round2', enforce: 'pre', transform: (code, id) => (id.endsWith('/src/lib/hub/AgentsPage.svelte') ? round2Placement(code) : undefined) });
  await buildOne(out, join(out, 'page'), 'agents-save-entry.js', plugins);
  return join(out, 'page');
}

/** The pages under page/ (the reading filter at /reading/, the project page at /project/, the shell's notice
 * at /notice/, the pure black Hub at /black/, board #260), side by side, by a child started once page/ is built: they build while the editor's cases
 * run, which need only page/ (board #250: measured, the editor's page builds in 2.7 s and the three in about
 * 5.7 s more, which the 8 editor cases, 5.3 s, now cover). */
async function buildSub(out) {
  const { svelte } = await import('@sveltejs/vite-plugin-svelte');
  await Promise.all([['reading', 'reading-filter-entry.js'], ['project', 'project-page-entry.js'], ['notice', 'shell-notice-entry.js']]
    .map(([dir, entry]) => buildOne(out, join(out, 'page', dir), entry, [svelte({ configFile: false })])));
}

/** The pure black Hub at page/black/ (board #260), by its own child beside buildSub's once page/ is built: the
 * whole Hub is the largest of the pages under page/, and in buildSub's process it took that child from about
 * 9 s to 23 s (measured). Its own Vite cache, as two builds at once must not share one. */
async function buildBlack(out) {
  const { svelte } = await import('@sveltejs/vite-plugin-svelte');
  const { transportStandIn } = await import('./browser/pure-black.mjs');
  await buildOne(join(out, 'black-cache'), join(out, 'page', 'black'), 'pure-black-entry.js', [transportStandIn(), svelte({ configFile: false })]);
}

/** Where the run's pages are built: its own private run directory, never a path it is handed (board #198:
 * the build empties its page directory). */
function pagesDir() {
  return join(process.env.ISOLATED_RUN_DIR ?? join(root, 'temp', 'test-browser'), 'test-browser');
}

/** The CSP page (board #238), built in its OWN child beside the others' (its mermaid and pdf.js are most of
 * the build), into csp/ beside page/ (buildPage empties page/) with its own Vite cache. */
async function buildCsp(out) {
  const { svelte } = await import('@sveltejs/vite-plugin-svelte');
  const { buildCspPage } = await import('./browser/csp.mjs');
  await buildCspPage(out, [svelte({ configFile: false })]);
}

/** The cross-origin page (board #249), built by a fourth child into cross/. */
async function buildCross(out) {
  const { svelte } = await import('@sveltejs/vite-plugin-svelte');
  const { buildCrossPage } = await import('./browser/cross-origin.mjs');
  await buildCrossPage(out, [svelte({ configFile: false })]);
}

/** The device-road page (board #236), built by a third child into noise/. */
async function buildNoise(out) {
  const { buildNoisePage } = await import('./browser/noise.mjs');
  await buildNoisePage(out);
}

/** The build step, the runner step's child (board #198): inside the runner only, into pagesDir(). */
async function buildStep(control, which) {
  if (!insideRunner()) {
    say('REFUSED: the build step runs only inside scripts/isolated.mjs, as the check step\'s child; run `pnpm run test:browser`');
    return 96;
  }
  const step = which === 'csp' ? buildCsp(pagesDir()) : which === 'noise' ? buildNoise(pagesDir()) : which === 'cross' ? buildCross(pagesDir()) : which === 'sub' ? buildSub(pagesDir()) : which === 'black' ? buildBlack(pagesDir()) : buildPage(pagesDir(), control);
  return step.then(() => 0, (e) => { say(`FAIL build: ${e.message}`); return 1; });
}

/** The runner step. */
async function inside(setDir, control) {
  if (!insideRunner()) {
    say('REFUSED: the check step runs only inside scripts/isolated.mjs; run `pnpm run test:browser`');
    return 96;
  }
  const { FLAGS } = await import('./browser/cdp.mjs');
  const { CASES, runCases } = await import('./browser/agents-save.mjs');
  const binary = join(setDir, 'chrome', BINARY);
  if (!existsSync(binary)) { say(`REFUSED: no browser at ${binary}`); return 97; }
  say(`pinned ${PINNED} from ${IMAGE}`);
  for (const [flag, why] of FLAGS) say(`flag ${flag}: ${why}`);
  say(`cases: ${CASES.map((c) => c.id).join(', ')}${control ? ' (control round2: #90 round 2 placement put back)' : ''}`);
  const out = pagesDir();
  const started = Date.now();
  // The pages are built in a CHILD process that has exited, with Vite's esbuild service, before Chrome
  // starts (board #198): with the builds in this process Chrome died at start in 4 of 50 runs (signal 11,
  // the fault inside libc's getenv; what triggers it is not known); with them in a child, 0 of 100 runs.
  const page = join(out, 'page');
  // The CSP page (board #238) is built by a second child, into its own directory, while the pages are built and
  // the other cases run (a child, never this process: #198); its cases wait for it.
  const child = (...args) => new Promise((ok) => spawn(process.execPath, [fileURLToPath(import.meta.url), ...args], { cwd: root, stdio: 'inherit' }).on('exit', (code, signal) => ok(code ?? signal)));
  const cspBuilt = child('build', '', 'csp').then((code) => { say(`csp page built in ${Date.now() - started} ms (exit ${code})`); return code; });
  const noiseBuilt = child('build', '', 'noise').then((code) => { say(`noise page built in ${Date.now() - started} ms (exit ${code})`); return code; });
  const crossBuilt = child('build', '', 'cross').then((code) => { say(`cross-origin page built in ${Date.now() - started} ms (exit ${code})`); return code; });
  const pages = await child('build', control ? 'round2' : '', 'pages');
  if (pages !== 0) { await Promise.all([cspBuilt, noiseBuilt, crossBuilt]); say(`FAIL build: the page build exited ${pages}`); return 1; }
  say(`page built in ${Date.now() - started} ms`);
  // runCases closes the browser and its page server on every path, a throw included.
  const { READING_CASES, runReadingCases } = await import('./browser/reading-filter.mjs');
  say(`reading cases: ${READING_CASES.map((c) => c.id).join(', ')}`);
  const { PAGE_CASES, runProjectPageCases } = await import('./browser/project-page.mjs');
  say(`project page cases: ${PAGE_CASES.map((c) => c.id).join(', ')}`);
  const { CSP_CASES, runCspCases, serveCsp } = await import('./browser/csp.mjs');
  say(`csp cases: ${CSP_CASES.map((c) => c.id).join(', ')}`);
  const { NOISE_CASES, runNoiseCases } = await import('./browser/noise.mjs');
  say(`noise cases: ${NOISE_CASES.map((c) => c.id).join(', ')}`);
  const { CROSS_CASES, runCrossCases } = await import('./browser/cross-origin.mjs');
  say(`cross-origin cases: ${CROSS_CASES.map((c) => c.id).join(', ')}`);
  const { NOTICE_CASES, runNoticeCases } = await import('./browser/shell-notice.mjs');
  say(`notice cases: ${NOTICE_CASES.map((c) => c.id).join(', ')}`);
  const { DASH_CASES, runDashWakesCases } = await import('./browser/dash-wakes.mjs');
  say(`dashboard cases: ${DASH_CASES.map((c) => c.id).join(', ')}`);
  const { PURE_BLACK_CASES, runPureBlackCases } = await import('./browser/pure-black.mjs');
  say(`pure black cases: ${PURE_BLACK_CASES.map((c) => c.id).join(', ')}`);
  const { ASK_DOCK_CASES, runAskDockCases } = await import('./browser/ask-dock.mjs');
  say(`ask dock cases (on the pure black page): ${ASK_DOCK_CASES.map((c) => c.id).join(', ')}`);
  const subBuilt = child('build', '', 'sub').then((code) => { say(`the pages under page/ built in ${Date.now() - started} ms (exit ${code})`); return code; });
  const blackBuilt = child('build', '', 'black').then((code) => { say(`the pure black page built in ${Date.now() - started} ms (exit ${code})`); return code; });
  const sub = async (run, cases) => (await subBuilt === 0 ? run() : (say('FAIL build: the pages under page/ did not build'), cases.map((c) => `sub ${c.id}`)));
  // The CSP, device-road and cross-origin pages are built by about 7.4 s, before the editor's cases end; the
  // pages under page/ about 1.6 s after (board #259, measured on 8e76600e): so those run first, in that gap.
  // Two lanes on the one browser (board #259): the pure black Hub's cases and the ask dock's, on that page's own
  // two loads, run BESIDE the reading, project and notice cases from the moment their page is built (about 17.7 s)
  // instead of after them: the lanes share nothing but the browser, and each case has its own page.
  const blackLane = ({ browser, base }) => blackBuilt.then(async (code) => (code === 0
    ? runPureBlackCases({ browser, base, frames: join(out, 'frames'), log: (l) => say(l), more: (pages) => runAskDockCases({ pages, frames: join(out, 'frames'), log: (l) => say(l) }) })
    : (say('FAIL build: the pure black page did not build'), [...PURE_BLACK_CASES.map((c) => `black ${c.id}`), ...ASK_DOCK_CASES.map((c) => `dock ${c.id}`)])));
  const reading = async ({ browser, base, release }) => {
    const pages = [
      ...(await cspBuilt === 0 ? await runCspCases({ browser, base, log: (l) => say(l) }) : (say('FAIL build: the CSP page build failed'), CSP_CASES.map((c) => `csp ${c.id}`))),
      ...(await noiseBuilt === 0 ? await runNoiseCases({ browser, dir: join(out, 'noise'), log: (l) => say(l) }) : (say('FAIL build: the noise page build failed'), NOISE_CASES.map((c) => `noise ${c.id}`))),
      ...(await crossBuilt === 0 ? await runCrossCases({ browser, dir: join(out, 'cross'), log: (l) => say(l) }) : (say('FAIL build: the cross-origin page build failed'), CROSS_CASES.map((c) => `cross ${c.id}`))),
    ];
    const black = blackLane({ browser, base });
    // Board #296: the Dashboard's cases, a third lane on the pure black page's own bundle (?dash=1) from the moment it
    // is built: a page of their own cost the tier a build beside the black page's, past 30 s with #298's cases.
    const dash = blackBuilt.then((code) => (code === 0 ? runDashWakesCases({ browser, base, frames: join(out, 'frames'), log: (l) => say(l) })
      : (say('FAIL build: the pure black page did not build'), DASH_CASES.map((c) => `dash ${c.id}`))));
    return [
      ...pages,
      ...await sub(() => runReadingCases({ browser, url: `${base}/reading/`, log: (l) => say(l) }), READING_CASES),
      ...await sub(() => runProjectPageCases({ browser, base, release, log: (l) => say(l) }), PAGE_CASES),
      ...await sub(() => runNoticeCases({ browser, base, frames: join(out, 'frames'), log: (l) => say(l) }), NOTICE_CASES),
      ...await black,
      ...await dash,
    ];
  };
  const failed = await runCases({ binary, uiDir: page, pinned: PINNED, log: (l) => say(l), shots: join(out, 'failed'), more: reading, doors: [(req, res) => serveCsp(req, res, join(out, 'csp'))] }).catch((e) => { say(`FAIL run: ${e.message}`); return ['run']; });
  await subBuilt; await blackBuilt; // a run that ended before its sub-pages were read still waits for their children
  say('the browser and the page server are closed');
  say(failed.length ? `FAILED: ${failed.join(', ')}` : `all ${CASES.length + READING_CASES.length + PAGE_CASES.length + CSP_CASES.length + NOISE_CASES.length + CROSS_CASES.length + NOTICE_CASES.length + DASH_CASES.length + PURE_BLACK_CASES.length + ASK_DOCK_CASES.length} cases passed in ${Date.now() - started} ms`);
  return failed.length ? 1 : 0;
}

async function main(argv) {
  if (argv[0] === 'inside') return inside(argv[1], argv[2] === 'round2');
  if (argv[0] === 'build') return buildStep(argv[1] === 'round2', argv[2]);
  const control = argv.includes('--control') ? argv[argv.indexOf('--control') + 1] : null;
  if (control !== null && control !== 'round2') { say(`REFUSED: unknown control ${JSON.stringify(control)}; the one control is round2`); return 2; }
  let set;
  try {
    set = await prepare();
  } catch (e) {
    if (!(e instanceof Refusal)) throw e;
    say(`REFUSED: ${e.message}`);
    return 1;
  }
  say(`${set.outcome === 'used' ? 'using' : 'prepared'} ${set.dir}`);
  const dir = realpathSync(set.dir);
  const r = spawnSync(process.execPath, [join(root, 'scripts', 'isolated.mjs'), '--ro', dir, '--', 'node', 'scripts/browser-check.mjs', 'inside', dir, ...(control ? [control] : [])], { cwd: root, stdio: 'inherit' });
  return r.status ?? 1;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = await main(process.argv.slice(2));
}
