// The cross-origin cases of test:browser (board #249, ruling 249-1). The owner's phone APP showed no picture of
// the project page while the phone BROWSER did. The measured cause: a srcdoc frame inherits the app page's CSP, whose
// base-uri 'self' drops the frame's <base href=door> when the gateway is another origin. Each case serves the page
// at http://tauri.localhost:<port> (the Android app's origin) under the APP's own policy (tauri.conf.json), the door
// at http://gateway.lan or https://gateway.lan (self-signed; the case's browser context alone ignores the
// certificate), and passes only when every picture of the author's page loads in the frame AND the door was asked
// for each of them, CSS backgrounds included. The same-origin cases serve the UI from the door's own origin (a
// browser on the gateway) and must stay green. No signed URL exists here: the fixture's scope is unsigned.
import { createServer } from 'node:http';
import { createServer as createHttps } from 'node:https';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { extname, join, relative, resolve } from 'node:path';
import { png } from './agents-save.mjs';

const root = resolve(import.meta.dirname, '../..');
const LAYOUTS = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false },
  { name: 'phone-390', width: 390, height: 844, touch: true },
];
// Each case holds BOTH frames, the project page's and the Files HTML preview's, on one page.
export const CROSS_CASES = [
  ...LAYOUTS.flatMap((l) => ['http', 'https'].map((gw) => ({ ...l, gw, same: false, id: `${l.name}/across-${gw}` }))),
  { ...LAYOUTS[0], gw: 'http', same: true, id: `${LAYOUTS[0].name}/same-origin` },
  { ...LAYOUTS[0], gw: 'http', same: true, srcset: true, id: `${LAYOUTS[0].name}/srcset-vectors` },
];
const WANT = ['logo.png', 'logo.svg', 'sub/pic.png', 'style-bg.png', 'rule-bg.png', 'var-bg.png'];
const APP_CSP = JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8')).app.security.csp;

export async function buildCrossPage(out, plugins) {
  const { build } = await import('vite');
  const src = join(out, 'cross-src');
  mkdirSync(src, { recursive: true });
  writeFileSync(join(src, 'index.html'), `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"></head><body><script type="module" src="./${relative(src, join(root, 'scripts/browser/cross-origin-entry.js'))}"></script></body></html>`);
  await build({ configFile: false, root: src, base: './', publicDir: false, cacheDir: join(out, 'vite-cache-cross'), logLevel: 'error', plugins,
    build: { target: 'esnext', outDir: join(out, 'cross'), emptyOutDir: true, minify: false } });
}

const PNG = png(1, 1, [40, 120, 200]);
const SVG = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>');
const TYPES = { '.html': 'text/html', '.js': 'application/javascript', '.css': 'text/css', '.svg': 'image/svg+xml' };

/** One server's handler: the door (with the real door's headers) and the built page under the APP's policy. */
function handler(dir, asked) {
  return (req, res) => {
    const path = new URL(req.url, 'http://fixture').pathname;
    if (path.startsWith('/dl/s/9999999999/pp/')) {
      const name = path.slice('/dl/s/9999999999/pp/'.length);
      asked.push(name);
      if (!WANT.includes(name)) return res.writeHead(404, { 'X-Content-Type-Options': 'nosniff' }).end();
      res.writeHead(200, { 'Content-Type': name.endsWith('.svg') ? 'image/svg+xml' : 'image/png', 'X-Content-Type-Options': 'nosniff', 'Access-Control-Allow-Origin': '*', 'Referrer-Policy': 'no-referrer', 'Content-Security-Policy': "sandbox; default-src 'none'; style-src 'unsafe-inline'" });
      return res.end(name.endsWith('.svg') ? SVG : PNG);
    }
    if (!path.startsWith('/cross/')) return res.writeHead(404).end();
    let p = resolve(dir, `.${path.slice('/cross'.length)}`);
    if (path.endsWith('/')) p = join(p, 'index.html');
    if (!p.startsWith(`${resolve(dir)}/`) || !existsSync(p)) return res.writeHead(404).end();
    res.writeHead(200, { 'Content-Type': TYPES[extname(p)] ?? 'application/octet-stream', ...(p.endsWith('.html') ? { 'Content-Security-Policy': APP_CSP } : {}) });
    res.end(readFileSync(p));
  };
}

/** Board #299: has each wanted background been asked for by BOTH frames (the door's log, a fact with no element state). */
export const tallyWhole = (asked) => WANT.every((w) => asked.filter((a) => a === w).length >= 2);

/** The door's tally as a fact the case WAITS on (board #299, rulings 299-2 and 299-3), in `until`'s own form (25 ms
 * steps, `ms` at most) but over the door's log, which lives in this process, not in the page. ONE READ DECIDES: the
 * answer is the word WITH the snapshot that read took, and the case judges and prints that snapshot, never a later
 * read; the loop's last act is a read (step, then read), so no step goes unread. Words: whole at the first read, whole
 * later, or not whole at the bound. THE RULE IS HELD HERE ONCE (ruling 299-4): the answer also carries the failure
 * reasons made from THAT snapshot, so the case composes nothing. `step` and `now` are the row's to own. */
export async function tallyAfter(asked, { ms = 10_000, step = () => new Promise((r) => setTimeout(r, 25)), now = Date.now } = {}) {
  const answer = (word, seen) => ({ word, seen, why: tallyWhy(seen) });
  let seen = [...asked];
  if (tallyWhole(seen)) return answer('whole at the first read', seen);
  for (const end = now() + ms; now() < end;) {
    await step();
    seen = [...asked];
    if (tallyWhole(seen)) return answer('whole later', seen);
  }
  return answer(`not whole at ${ms} ms`, seen);
}

/** What a tally snapshot fails on: each wanted background asked for fewer than two times, by name and count. */
const tallyWhy = (seen) => WANT.filter((w) => seen.filter((a) => a === w).length < 2).map((w) => `the door was asked for ${w} ${seen.filter((a) => a === w).length} time(s), not by both frames`);

const READ = (sel) => `(() => { const d = document.querySelector('${sel}')?.contentDocument; if (!d || !d.getElementById('png')) return null;
  const im = [...d.images].map((i) => ({ id: i.id, ok: i.complete && i.naturalWidth > 0, done: i.complete }));
  return { im, base: d.baseURI.startsWith('about:') ? 'about' : 'door' }; })()`;

export async function runCrossCases({ browser, dir, log }) {
  const asked = [];
  const listen = (s) => new Promise((ok) => s.listen(0, '127.0.0.1', () => ok(s.address().port)));
  const app = createServer(handler(dir, asked));
  const gw = createServer(handler(dir, asked));
  const tmp = join(process.env.ISOLATED_RUN_DIR ?? join(root, 'temp'), 'cross-tls');
  mkdirSync(tmp, { recursive: true });
  execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1', '-subj', '/CN=gateway.lan', '-keyout', join(tmp, 'k.pem'), '-out', join(tmp, 'c.pem')], { stdio: 'ignore' });
  const gws = createHttps({ key: readFileSync(join(tmp, 'k.pem')), cert: readFileSync(join(tmp, 'c.pem')) }, handler(dir, asked));
  const [pa, pg, ps] = [await listen(app), await listen(gw), await listen(gws)];
  const failed = [];
  const t0 = Date.now();
  try {
    for (const c of CROSS_CASES) {
      let page = null;
      asked.length = 0;
      try {
        page = await browser.page({ ...c, insecureTls: c.gw === 'https' });
        const door = c.gw === 'https' ? `https://gateway.lan:${ps}` : `http://gateway.lan:${pg}`;
        const url = c.same ? `${door}/cross/${c.srcset ? '?srcset=1' : ''}` : `http://tauri.localhost:${pa}/cross/?door=${encodeURIComponent(door)}`;
        await page.goto(url);
        if (c.srcset) {
          // The web-platform-tests vectors (scripts/browser/srcset-vectors.json, BSD-3-Clause): parseSrcset's list
          // gives the browser's own choice for each, or the case names the index.
          const r = await page.until('window.__srcset', 'the srcset vectors read', 60_000).catch(() => null);
          const why = !r ? ['the vectors were not read'] : r.differ.length ? [`the browser chose another candidate for vector(s) ${r.differ.join(', ')}`] : [];
          log(`${why.length ? 'FAIL' : 'ok  '} cross ${c.id} ${JSON.stringify(r)}${why.length ? ` — ${why.join('; ')}` : ''}`);
          if (why.length) failed.push(`cross ${c.id}`);
          continue;
        }
        const both = `({ page: ${READ('iframe.page-frame')}, files: ${READ('iframe.html-preview')} })`;
        const settled = `((s) => ['page', 'files'].every((k) => s[k] && s[k].im.length === 3 && s[k].im.every((i) => i.done)) ? s : null)(${both})`;
        const seen = await page.until(settled, 'both frames\' pictures settled').catch(() => page.evaluate(both).catch(() => null));
        const why = [];
        for (const k of ['page', 'files']) {
          if (!seen?.[k]) why.push(`${k}: no frame document`);
          else for (const i of seen[k].im) if (!i.ok) why.push(`${k}: ${i.id} did not load`);
        }
        // The CSS backgrounds have no element state to read: the door's log says each was asked for, by both frames. Nothing
        // orders a background's request before a picture's completion, so the tally is WAITED on (board #299).
        const tally = await tallyAfter(asked);
        why.push(...tally.why);
        log(`${why.length ? 'FAIL' : 'ok  '} cross ${c.id} ${JSON.stringify({ seen, tally: tally.word, asked: [...tally.seen].sort() })}${why.length ? ` — ${why.join('; ')}` : ''}`);
        if (why.length) failed.push(`cross ${c.id}`);
      } catch (e) {
        failed.push(`cross ${c.id}`); log(`FAIL cross ${c.id} — ${e.message}`);
      } finally {
        await page?.close().catch(() => {});
      }
    }
  } finally {
    for (const s of [app, gw, gws]) s.close();
  }
  log(`cross-origin cases ran in ${Date.now() - t0} ms`);
  return failed;
}
