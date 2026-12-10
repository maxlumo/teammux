// The project page's cases of test:browser (board #213; the owner, 2026-12-07: "logo图案在dashboard显示不出来").
// The measured cause: the frame's height was installed at its LOAD event, which waits for every picture, so a
// first load sat at 150 px and an adopted revision at the previous height until the slowest picture arrived,
// and the new last picture was cut off. Each case MEASURES, while the door still holds held.png (it holds it
// until the case releases it): the frame is as tall as its document (within 2 px), and the held picture has a
// visible place inside the frame, marked loading; then, once released and arrived, the same with the mark gone;
// and the 404 picture marked failed at its place. Every wait reads the fact it waits for (ruling 213-4 (d)):
// no sleep, no hold time.
const LAYOUTS = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false },
  { name: 'phone-390', width: 390, height: 844, touch: true },
];
const SCHEMES = ['app-dark-system-light', 'app-dark-system-dark', 'app-light-system-dark', 'app-light-system-light'];
export const PAGE_CASES = [
  ...LAYOUTS.flatMap((l) => ['first-load-held', 'adopted-held'].map((s) => ({ ...l, step: s, id: `${l.name}/${s}` }))),
  // Ruling 213-1: an author's color-scheme (CSS and meta) cannot move the frame's scheme off the app's.
  ...SCHEMES.map((s) => ({ ...LAYOUTS[0], step: s, id: `${LAYOUTS[0].name}/${s}` })),
  // Board #252: a picture changed behind the door without a publish shows after the header's refresh control.
  { ...LAYOUTS[0], step: 'refresh-fresh', id: `${LAYOUTS[0].name}/refresh-fresh` },
];
const TOLERANCE = 2;
const READ = `(() => { const f = document.querySelector('iframe.page-frame'); const d = f?.contentDocument;
  if (!d || d.URL !== 'about:srcdoc' || !d.documentElement) return null;
  const box = (id) => { const e = d.getElementById(id); if (!e) return null; const r = e.getBoundingClientRect();
    return { top: Math.round(r.top), bottom: Math.round(r.bottom), h: Math.round(r.height), loaded: e.complete && e.naturalWidth > 0, cls: e.className }; };
  return { title: d.title, frameH: Math.round(f.getBoundingClientRect().height), docH: Math.ceil(d.documentElement.getBoundingClientRect().height), held: box('held'), gone: box('gone') }; })()`;

function judge(s, phase) {
  const why = [];
  if (!s) return ['no project page document'];
  if (Math.abs(s.frameH - s.docH) > TOLERANCE) why.push(`${phase}: the frame is ${s.frameH} px for a ${s.docH} px document: what lies below ${s.frameH} px is cut off`);
  if (!s.held) why.push(`${phase}: no held picture`);
  else {
    if (s.held.bottom > s.frameH + TOLERANCE) why.push(`${phase}: the last picture ends at ${s.held.bottom} px, outside the ${s.frameH} px frame`);
    if (s.held.h <= 0) why.push(`${phase}: the last picture has no visible place (${s.held.h} px)`);
    if (phase === 'held' && !/tmm-pic-loading/u.test(s.held.cls)) why.push(`held: the last picture is not marked loading (class "${s.held.cls}")`);
    if (phase === 'arrived' && (!s.held.loaded || /tmm-pic-/u.test(s.held.cls))) why.push(`arrived: the picture loaded ${s.held.loaded}, class "${s.held.cls}"`);
  }
  if (phase === 'arrived' && (!s.gone || !/tmm-pic-failed/u.test(s.gone.cls) || s.gone.h <= 0)) why.push(`arrived: the missing picture is not shown as failed at its place (${JSON.stringify(s.gone)})`);
  return why;
}

const SCHEME = `(() => { const f = document.querySelector('iframe.page-frame'); const d = f?.contentDocument;
  if (!d || d.title !== 'p3') return null;
  return { doc: getComputedStyle(d.documentElement).colorScheme, frame: getComputedStyle(f).colorScheme,
    meta: !!d.querySelector('meta[name="color-scheme" i]'), text: getComputedStyle(d.body).color }; })()`;

async function runScheme(page, base, step) {
  const [, app, , system] = step.split('-');
  await page.prefers(system);
  await page.goto(`${base}/project/?first=3&theme=${app}`);
  const seen = await page.until(SCHEME, 'revision 3 parsed');
  const why = [];
  if (seen.doc !== app) why.push(`the page's color-scheme is "${seen.doc}", not the app's "${app}" (the system prefers ${system})`);
  if (seen.frame !== app) why.push(`the frame element's color-scheme is "${seen.frame}", not "${app}"`);
  if (seen.meta) why.push('the author\u2019s color-scheme meta is still in the page');
  return { seen, why };
}

// The fact a phase waits for, read in the page: the conditions `judge` checks, all at once.
const SETTLED = (phase) => `((s) => !!s && s.title === 'p2' && Math.abs(s.frameH - s.docH) <= ${TOLERANCE} && !!s.held && s.held.h > 0
  && s.held.bottom <= s.frameH + ${TOLERANCE} && ${phase === 'held'
    ? "/tmm-pic-loading/u.test(s.held.cls)"
    : "s.held.loaded && !/tmm-pic-/u.test(s.held.cls) && !!s.gone && s.gone.h > 0 && /tmm-pic-failed/u.test(s.gone.cls)"})(${READ})`;

/** Wait for `phase`'s fact; the snapshot either way, so a timeout is judged and named, not thrown. */
async function settle(page, phase) {
  await page.until(SETTLED(phase), `the ${phase} state`).catch(() => {});
  return page.evaluate(READ);
}

const FRESH = `(() => { const d = document.querySelector('iframe.page-frame')?.contentDocument; const i = d?.getElementById('fresh');
  return i && i.complete ? i.naturalWidth : 0; })()`;

/** Board #252: revision 4 shows fresh.png at 10 px; the picture changes behind the door (20 px, no publish); the
 * header's refresh control is pressed; the frame must then show the 20 px picture. */
async function runRefresh(page, base) {
  await page.goto(`${base}/project/?first=4&fresh=1`);
  const why = [];
  const first = await page.until(`${FRESH} === 10 ? 10 : null`, 'revision 4 with the first picture').catch(() => page.evaluate(FRESH));
  if (first !== 10) why.push(`the first picture is ${first} px wide, not 10`);
  await page.evaluate("fetch('/fixture/fresh-bump').then(() => true)");
  const pressed = await page.evaluate("(() => { const b = document.querySelector('.pp-head button'); if (!b) return false; b.click(); return true; })()");
  if (!pressed) why.push('the page has no refresh control in its header');
  const after = await page.until(`${FRESH} === 20 ? 20 : null`, 'the changed picture').catch(() => page.evaluate(FRESH));
  if (after !== 20) why.push(`after the refresh the picture is ${after} px wide: the changed file was not fetched again`);
  return { seen: { first, after }, why };
}

async function runStep(page, base, layout, step, release) {
  if (step.startsWith('app-')) return runScheme(page, base, step);
  if (step === 'refresh-fresh') return runRefresh(page, base);
  await page.goto(`${base}/project/${step === 'first-load-held' ? '?first=2' : ''}`);
  if (step === 'adopted-held') {
    await page.until(`((s) => s?.title === 'p1' && Math.abs(s.frameH - s.docH) <= ${TOLERANCE})(${READ}) && document.querySelector('iframe.page-frame').contentDocument.getElementById('ok').complete`, 'revision 1 loaded at its height');
    await page.evaluate('window.__adopt(2)');
  }
  // While the door holds held.png: the new document is parsed, the frame must already follow it.
  const held = await settle(page, 'held');
  const why = judge(held, 'held');
  if (await release() === 0) why.push('held: the page never asked the door for held.png');
  const arrived = await settle(page, 'arrived');
  return { seen: { held, arrived }, why: [...why, ...judge(arrived, 'arrived')] };
}

export async function runProjectPageCases({ browser, base, release, log }) {
  const failed = [];
  for (const c of PAGE_CASES) {
    let page = null;
    try {
      page = await browser.page(c);
      const { seen, why } = await runStep(page, base, c, c.step, release);
      log(`${why.length ? 'FAIL' : 'ok  '} ${c.id} ${JSON.stringify(seen)}${why.length ? ` — ${why.join('; ')}` : ''}`);
      if (why.length) failed.push(c.id);
    } catch (e) {
      failed.push(c.id); log(`FAIL ${c.id} — ${e.message}`);
    } finally {
      await page?.close().catch(() => {});
    }
  }
  return failed;
}
