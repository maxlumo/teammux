// The CSP cases of test:browser (board #238, S8; ruling 218-6: no script the product did not ship runs in the
// app's origin). The page (csp-entry.js) is served by `serveCsp` under the policy the gateway gives its UI
// (src-tauri/src/server/ui.rs `policy`): the apps' policy from tauri.conf.json, the ONE text, with the hash of
// every inline script the served index.html holds added to script-src. Each case MEASURES in the pinned
// Chrome: every renderer and both frames render with no violation; the real index.html's inline script (the
// #517 redirect) runs; an injected handler and a run-time script element do not; a changed inline script in
// the served file runs with no other change; and the control, with no policy, sees the injection run, so the
// refusal is the policy's and not the probe's.
import { createHash } from 'node:crypto';
import { parse } from 'parse5';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { extname, join, relative, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../..');
const LAYOUTS = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false },
  { name: 'phone-390', width: 390, height: 844, touch: true },
];
// The phone case serves the inline script CHANGED (the hash is the served file's, at any width), so the two
// layouts cover both without a third page load (test:browser's budget, 25 s alone).
export const CSP_CASES = [
  { ...LAYOUTS[0], step: 'enforced', id: `${LAYOUTS[0].name}/enforced` },
  { ...LAYOUTS[1], step: 'changed-script', id: `${LAYOUTS[1].name}/enforced-changed-script` },
  { ...LAYOUTS[0], step: 'control-no-policy', id: `${LAYOUTS[0].name}/control-no-policy` },
];
const MARKER = '<meta name="tmm-gateway" content="1">';

/** The inline scripts (no src attribute, a non-empty body) of `html`, as the HTML standard's parser reads it
 * (parse5): each with its body and its exact source text. The rig's script finder, and the INDEPENDENT reading
 * the product's own index.html is judged by (ruling 238-3 (1)); its twin in ui.rs reads the same vectors. */
export function inlineScripts(html) {
  const out = [];
  const walk = (n) => {
    if (n.nodeName === 'script' && !n.attrs.some((a) => a.name === 'src')) {
      const body = (n.childNodes ?? []).map((c) => c.value ?? '').join('');
      const at = n.sourceCodeLocation;
      if (body) out.push({ body, source: html.slice(at.startOffset, at.endOffset) });
    }
    for (const c of n.childNodes ?? []) walk(c);
    if (n.content) walk(n.content);
  };
  walk(parse(html, { sourceCodeLocationInfo: true }));
  return out;
}
export const scriptHashes = (html) => inlineScripts(html).map((s) => `'sha256-${createHash('sha256').update(s.body).digest('base64')}'`);

/** The apps' policy, as ui.rs reads it. */
export function appsPolicy() {
  return JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8')).app.security.csp;
}

/** ui.rs `policy`, for the page this door serves: the hash of each inline script added to script-src. */
export function servedPolicy(html) {
  const hashes = scriptHashes(html);
  if (!hashes.length) return appsPolicy();
  return appsPolicy().split(';').map((d) => (d.trim().startsWith('script-src ') ? `${d} ${hashes.join(' ')}` : d)).join(';');
}

/** The page: a normal Vite build (pdf.js's worker stays a same-origin file, as in the app), its index.html
 * holding index.html's own inline scripts verbatim. Not tree-shaken: unused code changes nothing a policy sees,
 * and shaking mermaid's graph costs 3 s of test:browser's budget (measured: 7.3-8.4 s shaken, 4.5-5.5 s not). */
export async function buildCspPage(out, plugins) {
  const { build } = await import('vite');
  const src = join(out, 'csp-src');
  mkdirSync(src, { recursive: true });
  const scripts = inlineScripts(readFileSync(join(root, 'index.html'), 'utf8')).map((x) => x.source);
  if (scripts.length !== 1) throw new Error(`index.html holds ${scripts.length} inline scripts; the CSP page expects the one #517 redirect`);
  const entry = relative(src, join(root, 'scripts/browser/csp-entry.js'));
  writeFileSync(join(src, 'index.html'), `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">${scripts.join('')}</head><body><script type="module" src="./${entry}"></script></body></html>`);
  await build({ configFile: false, root: src, base: './', publicDir: false, cacheDir: join(out, 'vite-cache-csp'), logLevel: 'error', plugins, build: { target: 'esnext', outDir: join(out, 'csp'), emptyOutDir: true, minify: false, rollupOptions: { treeshake: false } } });
}

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf' };

/** The door for /csp, serving `dir` (buildCspPage's output): index.html as the gateway serves it (the marker after <head>, the policy header), the
 * built files beside it. `?changed` serves the inline script changed; `?control` serves no policy. */
export function serveCsp(req, res, dir) {
  const url = new URL(req.url, 'http://fixture');
  if (url.pathname !== '/csp' && !url.pathname.startsWith('/csp/')) return false;
  const rel = url.pathname.replace(/^\/csp\/?/u, '');
  if (rel === '' || rel === 'index.html') {
    let html = readFileSync(join(dir, 'index.html'), 'utf8').replace('<head>', `<head>${MARKER}`);
    if (url.searchParams.has('changed')) html = html.replace(/<script>/u, '<script>window.__changed = true;');
    res.setHeader('Content-Type', 'text/html; charset=utf-8');
    if (!url.searchParams.has('control')) res.setHeader('Content-Security-Policy', servedPolicy(html));
    return res.end(html), true;
  }
  // The door's stand-in for a plain /dl answer (download.rs): application/octet-stream, nosniff when asked.
  if (rel === 'dl') {
    const which = url.searchParams.has('nosniff') ? 'nosniff' : 'sniffed';
    res.setHeader('Content-Type', 'application/octet-stream');
    if (which === 'nosniff') res.setHeader('X-Content-Type-Options', 'nosniff');
    return res.end(`window.__ran.push('dl ${which} ran')`), true;
  }
  const p = resolve(dir, rel);
  if (!p.startsWith(`${dir}/`)) return res.writeHead(404).end(), true;
  try { res.setHeader('Content-Type', TYPES[extname(p)] ?? 'application/octet-stream'); res.end(readFileSync(p)); } catch { res.writeHead(404).end(); }
  return true;
}

const SEEN = `({ url: location.pathname + location.search, done: window.__done, ran: window.__ran.slice(), violations: window.__violations.slice(), changed: !!window.__changed, dl: window.__dlDone.slice() })`;

function judge(step, s) {
  const why = [];
  const d = s.done ?? {};
  if (d.error) return [`the page failed: ${d.error}`];
  // The #517 redirect is index.html's inline script: it gave /csp its slash, so it ran.
  if (!s.url.startsWith('/csp/')) why.push(`index.html's inline script did not run (the page stayed at ${s.url})`);
  for (const k of ['katex', 'mermaid', 'hljs', 'csv', 'pdf']) if (!d[k]) why.push(`${k} did not render`);
  for (const k of ['previewFrame', 'pageFrame']) {
    const f = d[k];
    if (!f || f.color !== 'rgb(255, 0, 0)' || f.weight !== '700') why.push(`${k}: the author's style and style attribute did not apply (${JSON.stringify(f)})`);
  }
  const frames = s.ran.filter((r) => !r.startsWith('injected') && !r.startsWith('dl '));
  if (step === 'enforced') {
    // A download answer is 'self': with nosniff it is not run as a script; without, the same bytes run (so the
    // probe can see a script that loads).
    if (s.ran.includes('dl nosniff ran') || !s.dl.includes('nosniff refused')) why.push(`a nosniff download was loaded as a script: ${JSON.stringify(s.dl)} ${JSON.stringify(s.ran)}`);
    if (!s.ran.includes('dl sniffed ran')) why.push(`the control download without nosniff did not run (${JSON.stringify(s.dl)}): the probe proves nothing`);
  }
  if (frames.length) why.push(`script ran inside a frame: ${frames.join(', ')}`);
  const injected = s.ran.filter((r) => r.startsWith('injected'));
  if (step === 'control-no-policy') {
    if (injected.length !== 2) why.push(`the control: with no policy the injection should run twice, it ran ${JSON.stringify(injected)}: the probe proves nothing`);
  } else {
    if (injected.length) why.push(`an injected script ran: ${injected.join(', ')}`);
    const blocked = s.violations.filter((v) => v.startsWith('script-src'));
    const other = s.violations.filter((v) => !v.startsWith('script-src'));
    if (blocked.length !== 2) why.push(`expected the 2 injected scripts refused by script-src, saw ${JSON.stringify(blocked)}`);
    if (other.length) why.push(`the policy blocked what the product renders: ${other.join('; ')}`);
  }
  if (step === 'changed-script' && !s.changed) why.push('the changed inline script did not run');
  return why;
}

export async function runCspCases({ browser, base, log }) {
  const failed = [];
  for (const c of CSP_CASES) {
    let page = null;
    try {
      page = await browser.page(c);
      const query = { 'changed-script': '?changed', 'control-no-policy': '?control' }[c.step] ?? '';
      // No slash: index.html's inline script must add it (board #517) for the page to load.
      await page.goto(`${base}/csp${query}`);
      await page.until('window.__done', 'the renderers and both frames', 15_000);
      // The injection: one more frame, so a violation is reported before it is read.
      await page.evaluate('window.__inject()');
      await page.until(`window.__ran.some((r) => r === 'injected handler') || window.__violations.filter((v) => v.startsWith('script-src')).length >= 2`, 'the injection to be run or refused');
      if (c.step === 'enforced') {
        await page.evaluate('window.__dl()');
        await page.until('window.__dlDone.length === 2', 'both download scripts to load or be refused');
      }
      const seen = await page.evaluate(SEEN);
      const why = judge(c.step, seen);
      log(`${why.length ? 'FAIL' : 'ok  '} csp ${c.id} ${JSON.stringify({ ...seen, violations: seen.violations.length })}${why.length ? ` — ${why.join('; ')}` : ''}`);
      if (why.length) failed.push(`csp ${c.id}`);
    } catch (e) {
      failed.push(`csp ${c.id}`); log(`FAIL csp ${c.id} — ${e.message}`);
    } finally {
      await page?.close().catch(() => {});
    }
  }
  return failed;
}
