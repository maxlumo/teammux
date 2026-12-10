// The app shell's one bar with a device notice (board #250, ruling 250-1 (f)): at 1280 and 390, MEASURED in a
// real browser. Each case reads, once the bar has risen: exactly one bar, the standing kind (role alert, the top
// place), inside the viewport with nothing cut off sideways, and the words of its state; it keeps the frame (a
// PNG) as evidence in the run's frames/ directory.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const LAYOUTS = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false },
  { name: 'phone-390', width: 390, height: 844, touch: true },
];
const STATES = ['alone', 'loss', 'more'];
export const NOTICE_CASES = LAYOUTS.flatMap((l) => STATES.map((s) => ({ ...l, step: s, id: `${l.name}/${s}` })));

const READ = `(() => { const bars = [...document.querySelectorAll('.notice-bar')];
  const b = bars[0]; if (!b) return { bars: 0 };
  const r = b.getBoundingClientRect();
  return { bars: bars.length, role: b.getAttribute('role'), standing: b.classList.contains('standing'),
    device: !!b.querySelector('[data-device-notice]'), loss: !!b.querySelector('[data-server-loss]'),
    buttons: b.querySelectorAll('button').length, text: b.textContent.replace(/\\s+/g, ' ').trim(),
    left: Math.round(r.left), right: Math.round(r.right), top: Math.round(r.top), bottom: Math.round(r.bottom),
    overflow: b.scrollWidth - b.clientWidth, install: !!document.querySelector('.install-banner'),
    moving: b.getAnimations().some((a) => a.playState === 'running') }; })()`;

function judge(s, c) {
  const why = [];
  if (s.bars !== 1) return [`${s.bars} bars, not one`];
  if (s.role !== 'alert' || !s.standing) why.push(`the bar is ${s.role}${s.standing ? '' : ', not standing'}`);
  if (s.left < 0 || s.right > c.width || s.top < 0 || s.bottom > c.height) why.push(`the bar lies outside the ${c.width}×${c.height} view (${s.left},${s.top})–(${s.right},${s.bottom})`);
  if (s.overflow > 1) why.push(`the bar's content is ${s.overflow} px wider than the bar`);
  if (s.install) why.push('the install offer shows beside the notice');
  if (c.step === 'loss') {
    if (!s.loss || s.device) why.push('with a loss standing, the bar is not the loss');
  } else {
    if (!s.device) why.push('no device notice');
    if (s.buttons !== 0) why.push(`${s.buttons} buttons for a session that may not dismiss`);
    if (!/tmm gateway devices dismiss/u.test(s.text)) why.push('the host line is missing');
    if (c.step === 'alone' && !/laptop was added by the host/u.test(s.text)) why.push(`the words: ${s.text}`);
    if (c.step === 'more' && !/the build machine in the office was added by the host/u.test(s.text)) why.push(`the newest notice: ${s.text}`);
    if (c.step === 'more' && !/\+2 more/u.test(s.text)) why.push('no +2 more');
  }
  return why;
}

export async function runNoticeCases({ browser, base, frames, log }) {
  const failed = [];
  mkdirSync(frames, { recursive: true });
  // One page per layout, each state a fresh load of the fixture in it (time: the tier is past 27 s, #250).
  const pages = new Map();
  for (const c of NOTICE_CASES) {
    const t0 = Date.now();
    try {
      if (!pages.has(c.name)) pages.set(c.name, await browser.page(c));
      const page = pages.get(c.name);
      await page.goto(`${base}/notice/?state=${c.step}`);
      await page.until(`location.search === ${JSON.stringify(`?state=${c.step}`)}`, 'the state\'s load');
      await page.until(`((s) => s.bars === 1 && !s.moving)(${READ})`, 'the bar, risen');
      const seen = await page.evaluate(READ);
      writeFileSync(join(frames, `${c.id.replace('/', '-')}.png`), await page.screenshot());
      const why = judge(seen, c);
      log(`${why.length ? 'FAIL' : 'ok  '} notice ${c.id} in ${Date.now() - t0} ms ${JSON.stringify(seen)}${why.length ? ` — ${why.join('; ')}` : ''}`);
      if (why.length) failed.push(`notice ${c.id}`);
    } catch (e) {
      failed.push(`notice ${c.id}`); log(`FAIL notice ${c.id} — ${e.message}`);
    }
  }
  for (const page of pages.values()) await page.close().catch(() => {});
  return failed;
}
