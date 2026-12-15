#!/usr/bin/env node
// #269 row 2, ON DEMAND (never a test:browser case: that tier is at its budget, ruling 269-4 (6)): where the note being
// read stays when the Board's earlier notes load above it, in the tier's pinned Chromium over its CDP door, inside the
// isolated runner. The thread leaves the browser's own scroll anchoring on and no anchoring code exists, so this
// measures Chromium's. It prints figures; it asserts nothing. Run (the set is test:browser's):
//
//   ./scripts/heavy-slot -- node scripts/isolated.mjs --ro <set> --limit 60 -- node scripts/browser/board-thread-anchor.mjs <set>
//
// where <set> is the prepared browser directory (default $TEAMMUX_BROWSER_DIR/chrome-headless-shell-148.0.7778.96).
// Per layout: the issue opened (the newest 20 of 120 notes), the thread scrolled so the control is in view 40 px below
// the scroller's top; a real press at its centre with the answer held; the answer released. At the press, while it
// loads and after: the control's offset, whether it is in view, the scroll position, and the note directly under the
// control. Ruling 269-5 (1) turns the browser's anchoring off on the thread, so the expected reading at both widths is
// the scroll position and the control's offset unchanged and note 81 (the oldest earlier note) directly under it.
// WebKit is not measured.
import { spawn } from 'node:child_process';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { insideRunner } from '../isolation-guard.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const say = (line) => console.log(`[board-thread-anchor] ${line}`);
const out = join(process.env.ISOLATED_RUN_DIR ?? join(root, 'temp', 'board-thread-anchor'), 'board-thread-anchor');
const LAYOUTS = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false },
  { name: 'phone-390', width: 390, height: 844, touch: true },
];

async function build() {
  const { build: viteBuild } = await import('vite');
  const { svelte } = await import('@sveltejs/vite-plugin-svelte');
  const { transportStandIn } = await import('./pure-black.mjs');
  const dir = join(out, 'page');
  const result = await viteBuild({
    configFile: false, root, publicDir: false, cacheDir: join(out, 'vite-cache'), logLevel: 'error', plugins: [transportStandIn(), svelte({ configFile: false })],
    build: { target: 'esnext', outDir: dir, emptyOutDir: true, minify: false, lib: { entry: join(root, 'scripts/browser/board-thread-anchor-entry.js'), name: 'Fixture', formats: ['es'], fileName: 'entry' }, rollupOptions: { output: { inlineDynamicImports: true } } },
  });
  const output = (Array.isArray(result) ? result : [result])[0].output;
  const js = output.find((x) => x.type === 'chunk').fileName;
  const css = output.filter((x) => x.type === 'asset' && x.fileName.endsWith('.css')).map((x) => `<link rel="stylesheet" href="${x.fileName}">`).join('');
  writeFileSync(join(dir, 'index.html'), `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">${css}</head><body><script type="module" src="${js}"></script></body></html>`);
}

async function inside(setDir) {
  if (!insideRunner()) { say('REFUSED: runs only inside scripts/isolated.mjs (see the header for the line)'); return 96; }
  mkdirSync(out, { recursive: true });
  const built = await new Promise((ok) => spawn(process.execPath, [fileURLToPath(import.meta.url), 'build'], { cwd: root, stdio: 'inherit' }).on('exit', (c, s) => ok(c ?? s)));
  if (built !== 0) { say(`FAIL build: exit ${built}`); return 1; }
  const page = resolve(out, 'page');
  const types = { '.html': 'text/html', '.js': 'application/javascript', '.css': 'text/css' };
  const server = createServer((req, res) => {
    let f = resolve(page, `.${new URL(req.url, 'http://x').pathname}`);
    if (f === page || req.url.split('?')[0].endsWith('/')) f = join(f, 'index.html');
    if (!f.startsWith(`${page}/`)) return res.writeHead(404).end();
    try { res.setHeader('Content-Type', types[extname(f)] ?? 'application/octet-stream'); res.end(readFileSync(f)); } catch { res.writeHead(404).end(); }
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const { launch } = await import('./cdp.mjs');
  const browser = launch(join(setDir, 'chrome', 'chrome-headless-shell'));
  const report = { browser: (await browser.send('Browser.getVersion')).product, layouts: {} };
  const frame = `new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(true))))`;
  try {
    for (const layout of LAYOUTS) {
      const p = await browser.page(layout);
      await p.goto(`http://127.0.0.1:${server.address().port}/`);
      await p.until(`document.querySelector('.notes .older-more') && document.querySelectorAll('.notes .note').length === 20`, 'the newest page and the control');
      const at = await p.evaluate('__thread.show()');
      await p.evaluate(frame);
      const pressed = await p.evaluate('__thread.read()');
      await p.evaluate('__thread.hold()');
      await p.mouse('mousePressed', at.x, at.y); await p.mouse('mouseReleased', at.x, at.y);
      await p.until(`document.querySelector('.notes .older-hint:not(.older-more)')`, 'the read running after a real press');
      const before = await p.evaluate('__thread.read()');
      await p.evaluate('__thread.release()');
      await p.until(`document.querySelectorAll('.notes .note').length === 40`, 'the earlier page landed');
      await p.evaluate(frame);
      const after = await p.evaluate('__thread.read()');
      report.layouts[layout.name] = { pressed, before, after, errors: await p.evaluate('window.__errors') };
      say(`${layout.name} at the press ${JSON.stringify(pressed)} loading ${JSON.stringify(before)} after ${JSON.stringify(after)}`);
      await p.close();
    }
  } finally {
    await browser.close();
    await new Promise((r) => server.close(r));
  }
  say(`${report.browser}; report ${join(out, 'report.json')}`);
  writeFileSync(join(out, 'report.json'), JSON.stringify(report, null, 1));
  return 0;
}

async function main(argv) {
  if (argv[0] === 'build') { if (!insideRunner()) return 96; await build(); return 0; }
  if (!argv[0]) { say('usage: board-thread-anchor.mjs <browser set dir> (inside scripts/isolated.mjs --ro <set>)'); return 2; }
  return inside(argv[0]);
}

process.exitCode = await main(process.argv.slice(2));
