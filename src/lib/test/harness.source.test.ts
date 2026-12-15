// Board #177 (lead, 2026-09-12): two `npm test` runs on one machine — the
// launch checkout and a worktree — made every render/mount case in one of
// them time out at 60 s with "WebSocket server error: Port 24678 is already
// in use". Vite 6's `createServer` in middleware mode opens its OWN http
// server for the HMR websocket on the fixed default 24678 even with
// `server.hmr: false` — that flag stops the updates, `server.ws: false` is
// what stops the socket (dep-*.js: `if (config.server.ws === false)`).
// Concurrent suites are normal here (several agents, one host), so no
// harness may hold a fixed port. The rule lives in ONE helper.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const root = fileURLToPath(new URL('../../../', import.meta.url));
// Board #10: the sources are read with Node's own file API, never a host
// tool. The test used to shell out to ripgrep, which a host need not have
// and the isolation runner rightly does not mount: under isolation it failed
// with `spawnSync rg ENOENT`. Like rg, the walk skips hidden entries and
// node_modules. Paths are repo-relative with `/`, built with path functions,
// never a URL: a checkout path holding `#` or `%` is read as a fragment or
// an escape by URL parsing (reviewer, #10 round 1).
const files = (...dirs: string[]): string[] => dirs.flatMap((dir) => readdirSync(join(root, dir), { recursive: true, withFileTypes: true })
  .filter((e) => e.isFile())
  .map((e) => relative(root, join(e.parentPath, e.name)).split(sep).join('/'))
  .filter((f) => !f.split('/').some((part) => part.startsWith('.') || part === 'node_modules')))
  .sort();
const listed = (pattern: RegExp) => files('src', 'scripts')
  .filter((f) => /\.(?:ts|mjs|js)$/u.test(f) && !f.endsWith('harness.source.test.ts') && pattern.test(readFileSync(join(root, f), 'utf8')));

test('the ONE Vite SSR helper opens no socket: ws:false, hmr:false, no port', async () => {
  const ssr = await readFile(new URL('./ssr.ts', import.meta.url), 'utf8');
  assert.match(ssr, /server:\s*\{\s*middlewareMode:\s*true,\s*hmr:\s*false,\s*ws:\s*false\s*\}/u, 'middleware mode, no HMR, and NO websocket server');
  assert.doesNotMatch(ssr, /port\s*:/u, 'no fixed port anywhere in the helper');
  assert.match(ssr, /appType:\s*'custom'/u);
});

test('the render tier is ONE process: every *.render.ts suite is collected by render.test.ts and shares the harness (board #178)', async () => {
  // Seven files were seven processes, each paying ~2.5 s CPU of fixed cost
  // (jsdom import, vite import, server start) plus the svelte runtime graph
  // — 44 s CPU for the tier, which a busy host stretched to 35–42 s per test
  // against a 60 s budget. The suites now run in one process behind one
  // warm server; the fixed cost is paid once, outside any test's timer.
  const creators = listed(/createServer\(/u);
  // The render tier's server is the helper's. The one other creator is not a render
  // process: scripts/vite-config.test.ts (board #393) runs the dev server's real file
  // watcher in middleware mode on a scratch root — no port, no socket, no component —
  // to prove a changed build-output .html is not reported (Vite turns it into a reload).
  // scripts/browser/agents-save.mjs (board #93) is node:http's createServer, not Vite's: it
  // serves test:browser's built page to a real Chrome inside the isolated runner, never a render suite.
  // scripts/browser/noise.mjs (board #236) is node:http's too: the device-road page and its WebSocket.
  // scripts/browser/cross-origin.mjs (board #249) is node:http's and node:https's: the app origin and the gateway's door.
  // scripts/browser/hub-age.mjs (board #301) is node:http's: the on-demand measurement's page server, test:browser's tooling, inside the isolated runner.
  // scripts/browser/board-thread-anchor.mjs (board #269 row 2) is node:http's too: an on-demand measurement's page server, inside the isolated runner.
  // scripts/long-echo.test.ts (board #285) is node:net's: a loopback stand-in of the gateway's socket for long-echo's typing program, inside the isolated runner, never a render suite.
  assert.deepEqual(creators, ['scripts/browser/agents-save.mjs', 'scripts/browser/board-thread-anchor.mjs', 'scripts/browser/cross-origin.mjs', 'scripts/browser/hub-age.mjs', 'scripts/browser/noise.mjs', 'scripts/long-echo.test.ts', 'scripts/vite-config.test.ts', 'src/lib/test/ssr.ts'], 'createServer( exists once for the render tier, in the helper (plus the watcher test and test:browser\'s page server)');
  const strays = files('src', 'scripts').filter((f) => f.endsWith('.render.test.ts'));
  assert.deepEqual(strays, [], 'no component owns a render PROCESS of its own — a *.render.test.ts is a stray');
  const suites = files('src').filter((f) => f.endsWith('.render.ts'));
  assert.ok(suites.length >= 7, `render suites found: ${suites.length}`);
  const collector = await readFile(new URL('./render.test.ts', import.meta.url), 'utf8');
  for (const f of suites) {
    const rel = f.replace(/^src\/lib\//u, '../').replace(/\.ts$/u, '.ts');
    assert.ok(collector.includes(`import '${rel}';`), `${f} is collected by render.test.ts`);
    const src = await readFile(join(root, f), 'utf8');
    assert.match(src, /import \{ (?:[^}]*, )?renderHarness(?:, [^}]*)? \} from '\.\.\/test\/ssr\.ts'/u, `${f} uses the shared harness`);
    assert.doesNotMatch(src, /from '(?:vite|jsdom)'/u, `${f} does not reach for vite or jsdom itself`);
    assert.doesNotMatch(src, /timeout:\s*\d/u, `${f}: the budget is the harness constant, not a literal`);
    assert.match(src, /timeout: RENDER_TIMEOUT_MS/u, `${f} runs under the one render budget`);
    assert.doesNotMatch(src, /globalThis|\.close\(\)/u, `${f} installs no globals and closes nothing — the harness owns the environment`);
  }
});

test('the render budget is the harness constant, at least 3x the measured typical', async () => {
  const { RENDER_TIMEOUT_MS, RENDER_TYPICAL_MS } = await import('./ssr.ts');
  assert.ok(RENDER_TIMEOUT_MS >= 3 * RENDER_TYPICAL_MS, `${RENDER_TIMEOUT_MS} >= 3 × ${RENDER_TYPICAL_MS}`);
  assert.ok(RENDER_TIMEOUT_MS <= 60_000, 'no bigger than the budget the incident proved was not one');
});

test('the mount harness builds; it never serves', async () => {
  const mount = await readFile(new URL('./mount.ts', import.meta.url), 'utf8');
  assert.match(mount, /await build\(\{/u);
  assert.doesNotMatch(mount, /createServer|server:\s*\{|hmr|24678/u, 'a build has no listener to collide on');
});
