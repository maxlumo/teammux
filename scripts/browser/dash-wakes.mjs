// The Dashboard's Scheduled section in a real browser (board #296, rulings 296-1 and 296-3): the REAL Dashboard on the
// pure black page's bundle (?dash=1, dash-wakes-entry.js), one load per layout, at 1280 and 390. Each case reads the
// section with seven wakes (one of another project, one with a long text, one late), takes frames in both languages,
// light and dark, then runs the view's own installed 20 s poll (the case owns its clock, ruling 296-2 (F5)) after a
// wake is SET, after one FIRES and after one is CANCELLED ELSEWHERE, each seen at that poll; and a real press opens
// the long row (its whole text, its id, who set it, no control) and a second at the same point folds it. One wake
// repeats (board #297): its row says its interval.
// Frames: dash-wakes-<layout>-<en|zh>-<dark|light>.png in the run's frames/.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const DASH_CASES = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false, id: 'desktop-1280/wakes' },
  { name: 'phone-390', width: 390, height: 844, touch: true, id: 'phone-390/wakes' },
];
const settled = `!document.getAnimations().some((x) => x.playState === 'running')`;
const READ = `(() => { const s = document.querySelector('section[data-wakes]');
  const r = (e) => { if (!e) return null; const b = e.getBoundingClientRect(); return { left: Math.round(b.left), right: Math.round(b.right), top: Math.round(b.top), bottom: Math.round(b.bottom), height: Math.round(b.height) }; };
  if (!s) return { section: false };
  const rows = [...s.querySelectorAll('button.dash-wake')];
  return { section: true, heading: s.querySelector('h2')?.textContent ?? '', shown: s.querySelectorAll(':scope > button.dash-wake').length,
    rows: rows.map((b) => ({ text: b.textContent.replace(/\\s+/g, ' ').trim(), open: b.getAttribute('aria-expanded'), ...r(b) })),
    more: s.querySelector('.dash-finished summary')?.textContent?.trim() ?? null, opened: s.querySelectorAll('.dash-wake-open').length,
    body: s.querySelector('.dash-wake-body')?.textContent ?? null, meta: s.querySelector('.dash-wake-open .dash-meta')?.textContent ?? null,
    controls: s.querySelectorAll('.dash-wake-open button').length, vw: innerWidth, overflow: document.documentElement.scrollWidth - innerWidth }; })()`;

/** The judge of one case's reads. Every sample is REQUIRED: a missing one is red by its name (ruling 296-2 (F5)). */
export function judgeWakes(seen, { width }) {
  const why = [];
  const need = ['first', 'set', 'fired', 'elsewhere', 'opened', 'again'];
  for (const k of need) if (!seen[k]) why.push(`no '${k}' sample`);
  if (why.length) return why;
  const f = seen.first;
  if (!f.section) return ['no Scheduled section'];
  if (!/ · 7$/u.test(f.heading)) why.push(`the heading reads ${JSON.stringify(f.heading)}, not seven wakes`);
  if (f.shown !== 5 || !/2 more/u.test(f.more ?? '')) why.push(`${f.shown} rows shown and ${JSON.stringify(f.more)}, not 5 and '2 more'`);
  if (!/late/u.test(f.rows[0]?.text ?? '')) why.push(`the first row is not the late one: ${f.rows[0]?.text}`);
  if (!f.rows.some((x) => /\bweb\b/u.test(x.text))) why.push('no row names the other project');
  if (!f.rows.some((x) => /next patrol/u.test(x.text) && /(every 30m|每 30m)/u.test(x.text))) why.push('the repeating wake\'s row does not say its interval (board #297)');
  if (f.overflow > 1) why.push(`the page is ${f.overflow} px wider than its ${width} px view`);
  for (const x of f.rows.slice(0, f.shown)) if (x.right > width || x.height < (width < 760 ? 44 : 28)) why.push(`a row ${JSON.stringify(x)} is outside the view or under the control height`);
  if (!seen.set.rows.some((x) => /a wake set just now/u.test(x.text))) why.push('the wake set after the first read is not listed after the poll');
  if (seen.fired.rows.some((x) => /check the build once it ends/u.test(x.text))) why.push('the wake that fired is still listed after the poll');
  if (seen.elsewhere.rows.some((x) => /weekly review/u.test(x.text))) why.push('the wake cancelled elsewhere is still listed after the poll');
  const o = seen.opened;
  if (o.opened !== 1 || !/then restart the gateway only if nothing differs\nand say so in the room$/u.test(o.body ?? '')) why.push(`the opened row does not show the whole text: ${JSON.stringify(o.body)}`);
  if (o.controls !== 0) why.push(`the opened row holds ${o.controls} control(s); it holds none (ruling 296-3)`);
  if (!/^#3 · Set by lead/u.test(o.meta ?? '')) why.push(`the opened row does not say its id and who set it: ${JSON.stringify(o.meta)}`);
  if (seen.again.opened !== 0) why.push(`the second press at the same point did not fold it (${seen.again.opened} open)`);
  return why;
}

export async function runDashWakesCases({ browser, base, frames, log }) {
  const failed = [];
  mkdirSync(frames, { recursive: true });
  for (const c of DASH_CASES) {
    const t0 = Date.now();
    const seen = {};
    let page;
    try {
      page = await browser.page(c);
      await page.goto(`${base}/black/?dash=1`);
      await page.until(`document.querySelector('section[data-wakes]') && ${settled}`, 'the Scheduled section');
      seen.first = await page.evaluate(READ);
      for (const k of ['en', 'zh']) for (const th of ['dark', 'light']) {
        await page.evaluate(`(__wakes.locale('${k}'), document.documentElement.setAttribute('data-theme', '${th}'), true)`);
        await page.until(`document.querySelector('section[data-wakes] h2')?.textContent.startsWith(${JSON.stringify(k === 'zh' ? '定时' : 'Scheduled')}) && ${settled}`, `the section in ${k}, ${th}`);
        writeFileSync(join(frames, `dash-wakes-${c.name}-${k}-${th}.png`), await page.screenshot());
      }
      await page.evaluate(`(__wakes.locale('en'), document.documentElement.setAttribute('data-theme', 'dark'), true)`);
      const hand = async (x, y) => { await page.mouse('mousePressed', x, y); await page.mouse('mouseReleased', x, y); };
      const mid = (b) => [Math.round((b.left + b.right) / 2), Math.round((b.top + b.bottom) / 2)];
      const rowOf = (r, re) => r.rows.find((x) => re.test(x.text));
      const has = (t) => `[...document.querySelectorAll('button.dash-wake')].some((b) => b.textContent.includes(${JSON.stringify(t)}))`;
      // SET, FIRED, CANCELLED ELSEWHERE: each seen at the view's own poll, run by the case.
      await page.evaluate(`(__wakes.set((l, w) => [...l.slice(0, 2), w(20, 'alpha', 'lead', '@dev a wake set just now', 40), ...l.slice(2)]), __wakes.poll())`);
      await page.until(`${has('a wake set just now')} && ${settled}`, 'the set wake listed at the poll');
      seen.set = await page.evaluate(READ);
      await page.evaluate(`(__wakes.set((l) => l.filter((x) => x.id !== 11)), __wakes.poll())`);
      await page.until(`!${has('check the build once it ends')} && ${settled}`, 'the fired wake gone at the poll');
      seen.fired = await page.evaluate(READ);
      await page.evaluate(`(__wakes.set((l) => l.filter((x) => x.id !== 6)), __wakes.poll())`);
      await page.until(`!${has('weekly review')} && ${settled}`, 'the wake cancelled elsewhere gone at the poll');
      seen.elsewhere = await page.evaluate(READ);
      // OPEN in place by a real press on the long one, then a second real press at the same point.
      seen.at = mid(rowOf(seen.elsewhere, /read the deploy log/u));
      await hand(...seen.at);
      await page.until(`document.querySelectorAll('.dash-wake-open').length === 1 && ${settled}`, 'the row opened');
      seen.opened = await page.evaluate(READ);
      await hand(...seen.at);
      await page.until(`document.querySelectorAll('.dash-wake-open').length === 0 && ${settled}`, 'the second press folding it');
      seen.again = await page.evaluate(READ);
    } catch (e) {
      seen.error = e.message;
    }
    const why = seen.error ? [seen.error, ...judgeWakes(seen, c)] : judgeWakes(seen, c);
    log(`${why.length ? 'FAIL' : 'ok  '} dash ${c.id} in ${Date.now() - t0} ms ${JSON.stringify(seen)}${why.length ? ` — ${why.join('; ')}` : ''}`);
    if (why.length) failed.push(`dash ${c.id}`);
    await page?.close().catch(() => {});
  }
  return failed;
}
