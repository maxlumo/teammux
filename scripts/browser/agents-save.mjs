// The eight cases of test:browser (board #93; the #90 incident: a save's result alert was in the DOM but
// hidden in an 850 px desktop pane, and a mount test cannot see CSS). Each case opens the page fresh,
// edits grok's harness default, saves ONCE, and returns to Backends; then the result is MEASURED.
import { createServer } from 'node:http';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { extname, join, resolve } from 'node:path';
import { launch } from './cdp.mjs';

export const LAYOUTS = [
  { name: 'wide-1280', query: '', width: 1280, height: 900, touch: false },
  { name: 'reduced-850', query: 'reduced', width: 1280, height: 900, touch: false },
  { name: 'stacked-650', query: 'stacked', width: 1280, height: 900, touch: false },
  { name: 'phone-390', query: 'phone', width: 390, height: 844, touch: true },
];
export const OUTCOMES = ['mixed', 'quiet'];
export const CASES = LAYOUTS.flatMap((l) => OUTCOMES.map((o) => ({ ...l, outcome: o, id: `${l.name}/${o}` })));

/** In the page: is `e` visible to a person? Non-empty client rects, not hidden by display, visibility
 * or opacity, and a positive area inside ONE box: the viewport narrowed by every clipping ancestor.
 * Returns the verdict with its numbers, so a failure names the condition that failed. */
const VISIBLE = `(e) => {
  if (!e) return { visible: false, missing: true };
  const rects = e.getClientRects().length, shown = e.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  const name = (a) => a.tagName.toLowerCase() + (a.className && typeof a.className === 'string' ? '.' + a.className.trim().split(/\\s+/).join('.') : '');
  const r = e.getBoundingClientRect();
  const area = (q) => Math.max(0, Math.min(r.right, q.r) - Math.max(r.left, q.l)) * Math.max(0, Math.min(r.bottom, q.b) - Math.max(r.top, q.t));
  let box = { l: 0, t: 0, r: innerWidth, b: innerHeight }, cut = null;
  for (let a = e.parentElement; a; a = a.parentElement) {
    const cs = getComputedStyle(a);
    if (cs.overflowX === 'visible' && cs.overflowY === 'visible') continue;
    const q = a.getBoundingClientRect();
    const next = { l: Math.max(box.l, q.left), t: Math.max(box.t, q.top), r: Math.min(box.r, q.right), b: Math.min(box.b, q.bottom) };
    if (area(next) < area(box)) cut = name(a);
    box = next;
  }
  const w = Math.min(r.right, box.r) - Math.max(r.left, box.l), h = Math.min(r.bottom, box.b) - Math.max(r.top, box.t);
  const round = (o) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, Math.round(v * 10) / 10]));
  // What hides it, if anything does: a display:none on the way up first (it removes every box), else
  // the nearest hidden visibility or zero opacity.
  let hidden = null;
  for (const hides of [(cs) => cs.display === 'none', (cs) => cs.visibility === 'hidden' || cs.opacity === '0']) {
    for (let a = e; a && !hidden; a = a.parentElement) { const cs = getComputedStyle(a); if (hides(cs)) hidden = name(a) + ' (display ' + cs.display + ', visibility ' + cs.visibility + ', opacity ' + cs.opacity + ')'; }
  }
  const running = document.getAnimations().filter((x) => x.playState === 'running').map((x) => (x.animationName ?? x.transitionProperty ?? x.constructor.name) + ' on ' + (x.effect?.target ? name(x.effect.target) : '?'));
  return { visible: rects > 0 && shown && w > 0 && h > 0, rects, shown, w: Math.round(w * 10) / 10, h: Math.round(h * 10) / 10,
    rect: round({ l: r.left, t: r.top, r: r.right, b: r.bottom }), box: round(box), viewport: { w: innerWidth, h: innerHeight }, cut, hidden, running };
}`;
const row = (sel, text) => `[...document.querySelectorAll(${JSON.stringify(sel)})].find((r) => r.querySelector('.r-name')?.textContent.trim() === ${JSON.stringify(text)})`;
const clickWhenReady = (find) => `(() => { const e = ${find}; if (!e || e.disabled) return false; e.click(); return true; })()`;
const SAVE = `[...document.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent.trim()) === 'Save')`;
const SETTLED = `document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity)`;

/** How long a case's result may take to hold, polled, before it fails. */
const POLL_MS = 5000;
/** In the page: what a case judges. */
const SEEN = `(() => { const visible = ${VISIBLE};
  return { alerts: [...document.querySelectorAll('[role="alert"]')].map((e) => ({ text: e.textContent.trim(), ...visible(e) })),
    saves: window.__calls.filter((x) => x[0] === 'save').length, category: localStorage.getItem('tmux_agents_cat'),
    backends: visible(${row('.side-row.harness', 'grok')}) }; })()`;

/** Why `seen` fails case `c`, each condition with its numbers (empty: it passes). */
export function judge(c, seen) {
  const why = [];
  const geometry = (v) => `rects ${v.rects}, checkVisibility ${v.shown}, ${v.w}x${v.h} px inside the box ${JSON.stringify(v.box)} (viewport ${v.viewport.w}x${v.viewport.h}, cut by ${v.cut ?? 'nothing but the viewport'}${v.hidden ? `, hidden by ${v.hidden}` : ''}), its rect ${JSON.stringify(v.rect)}, running animations: ${v.running.length ? v.running.join(', ') : 'none'}`;
  if (seen.saves !== 1) why.push(`${seen.saves} saves were sent, not 1`);
  if (seen.category !== 'backends') why.push(`the stored category is ${seen.category}, not backends`);
  if (!seen.backends.visible) why.push(`grok's harness row is not visible: ${seen.backends.missing ? 'not in the page' : geometry(seen.backends)}`);
  if (c.outcome === 'mixed') {
    const [a, ...more] = seen.alerts;
    if (!a || more.length) why.push(`${seen.alerts.length} result alerts, not 1`);
    else {
      if (!a.visible) why.push(`the result alert is in the page but NOT VISIBLE in its pane: ${geometry(a)}`);
      for (const words of ['permission denied', 'application not confirmed', 'its recipe is not readable']) if (!a.text.includes(words)) why.push(`the alert does not say "${words}"`);
    }
  } else if (seen.alerts.length) why.push(`a full success is not quiet: ${seen.alerts.length} alert(s)`);
  return why;
}

/** A case's verdict, ESTABLISHED (ruling 93-3): it passes only when a passing sample is CONFIRMED by the
 * next one (each taken after the animations settle). Sampling stops at `deadline`; a pass not yet
 * confirmed by then, a first green at the deadline included, is still confirmed by one more sample and
 * never passes on its own. Otherwise the last sample's reasons fail the case. */
export async function establish({ sample, judge, deadline, now = Date.now, wait = (ms) => new Promise((r) => setTimeout(r, ms)) }) {
  let samples = 0;
  const take = async () => { samples++; const seen = await sample(); return { seen, why: judge(seen) }; };
  for (let last = await take(); ; last = await take()) {
    if (!last.why.length) {
      const confirm = await take();
      if (!confirm.why.length) return { ...confirm, samples };
      if (now() >= deadline) return { seen: confirm.seen, why: ['a passing sample was NOT CONFIRMED by the next one', ...confirm.why], samples };
      last = confirm;
    }
    if (now() >= deadline) return { ...last, samples };
    await wait(50);
  }
}

/** A failed case's evidence: the page's state and a screenshot of what it showed. */
async function evidence(page, c, shots) {
  const out = [];
  const state = await page.evaluate(`({ ready: document.readyState, url: location.href, errors: window.__errors, editor: !!document.querySelector('.editor'), body: document.body?.innerHTML.length ?? 0, saves: window.__calls?.filter((x) => x[0] === 'save').length, root: document.querySelector('.agents-root')?.className })`).catch((x) => `unreadable: ${x.message}`);
  out.push(`the page: ${JSON.stringify(state)}`);
  if (shots) {
    const file = join(shots, `${c.id.replace('/', '-')}.png`);
    await page.screenshot().then((png) => { mkdirSync(shots, { recursive: true }); writeFileSync(file, png); out.push(`the page as it was: ${file}`); }, () => {});
  }
  return out;
}

/** One case: what was seen, and the reasons it failed (empty: it passed). */
async function runCase(browser, base, c, shots) {
  let page = null;
  try {
    page = await browser.page(c);
    const query = [c.query, c.outcome === 'mixed' ? 'fail-save' : ''].filter(Boolean).join('&');
    await page.goto(`${base}/${query ? `?${query}` : ''}`);
    if (c.name.startsWith('stacked')) await page.until(clickWhenReady(row('.sidebar .side-row', 'Backends')), 'the Backends category');
    await page.until(clickWhenReady(row('.side-row.harness', 'grok')), "grok's harness row");
    await page.until(`document.querySelector('.editor textarea')`, 'the editor');
    await page.evaluate(`(() => { const t = document.querySelector('.editor textarea'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(t, 'Edited default'); t.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await page.until(clickWhenReady(SAVE), 'an enabled Save');
    await page.until(`!document.querySelector('.editor')`, 'the editor to close');
    // The fact is polled within a bound, and a pass is CONFIRMED by the next sample (`establish`): one
    // sample after a settle can still precede the layout the result lands in (rulings 93-2, 93-3).
    const sample = async () => { await page.until(SETTLED, 'the animations to settle'); return page.evaluate(SEEN); };
    const t0 = Date.now();
    const { seen, why, samples } = await establish({ sample, judge: (v) => judge(c, v), deadline: t0 + POLL_MS });
    if (why.length) why.push(...await evidence(page, c, shots));
    // How the result was established: the samples taken and when the last one was (polled, then confirmed).
    return { seen: { ...seen, samples, held_ms: Date.now() - t0 }, why };
  } catch (e) {
    const why = [`setup failed: ${e.message}`];
    if (page) why.push(...await evidence(page, c, shots));
    return { seen: null, why };
  } finally {
    await page?.close().catch(() => {});
  }
}

/** Serve `uiDir` on 127.0.0.1 at an OS-assigned port, start `binary`, run every case; one line per case. */
export async function runCases({ binary, uiDir, pinned, log, shots = null, more = null }) {
  const root = resolve(uiDir);
  const types = { '.html': 'text/html', '.js': 'application/javascript', '.css': 'text/css', '.svg': 'image/svg+xml' };
  const server = createServer((req, res) => {
    let p = resolve(root, `.${new URL(req.url, 'http://fixture').pathname}`);
    if (p === root || req.url.split('?')[0].endsWith('/')) p = join(p, 'index.html');
    if (!p.startsWith(`${root}/`)) return res.writeHead(404).end();
    try { res.setHeader('Content-Type', types[extname(p)] ?? 'application/octet-stream'); res.end(readFileSync(p)); } catch { res.writeHead(404).end(); }
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const failed = [];
  let browser = null;
  try {
    browser = launch(binary);
    const product = await browser.send('Browser.getVersion').then((v) => v.product, (e) => { log(`FAIL browser: it did not start: ${e.message}; remove the prepared set (\$TEAMMUX_BROWSER_DIR, default /opt/dlami/nvme/work/teammux/browser) and run pnpm run test:browser again to prepare it`); return null; });
    if (product === null) { failed.push('browser'); return failed; }
    log(`browser ${product}`);
    if (product !== pinned) {
      failed.push('browser');
      log(`FAIL browser: ${product} is not the pinned ${pinned}; re-prepare the set (see docs/conventions/testing.md § test:browser)`);
      return failed;
    }
    const base = `http://127.0.0.1:${server.address().port}`;
    for (const c of CASES) {
      const { seen, why } = await runCase(browser, base, c, shots);
      log(`${why.length ? 'FAIL' : 'ok  '} ${c.id} ${JSON.stringify(seen)}${why.length ? ` — ${why.join('; ')}` : ''}`);
      if (why.length) failed.push(c.id);
    }
    // Another fixture's cases in the same browser and page server (board #195: the reading filter).
    if (more) failed.push(...await more({ browser, base }));
    return failed;
  } finally {
    // The listener closes on every path, a launch that threw before the browser existed included.
    try { await browser?.close(); } finally { await new Promise((r) => server.close(r)); }
  }
}
