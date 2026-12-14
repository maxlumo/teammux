// The ask dock's cases of test:browser (board #259; the owner, 2026-12-10: "agent ask的提升卡片 在消息页面应该保持在
// 最下方 避免被其他消息冲的看不见了"). Measured on the real app before the dock (main 8e76600e, rig note 1): two open
// asks then 50 later lines put both cards 2508-3791 px above the feed's viewport at 1280 and 390. Each case reads the
// REAL Hub of the pure black page (pure-black-entry.js: room alpha holds those two asks and the 50 lines), on the
// page and the ONE load its layout's pure black cases already made (no build, no load of its own):
//   desktop-1280/visible, phone-390/visible (default dark): the dock's line is inside the viewport between the feed
//     and the composer while the ask's own message is above the feed's viewport; it starts FOLDED (no option in the
//     DOM), and a press opens it with the whole card inside the viewport (1280: 1 / 2 with the second ask reachable);
//   desktop-1280/position: off the tail, folding, opening, the dock going and an ask arriving move the top line by at
//     most 1 px (#195's rule), an arrival shows folded, and the back-to-tail control reaches the tail with the dock up;
//   phone-390/keyboard: at 390x508 (the keyboard SIMULATED by the viewport's height, not a device) the folded dock,
//     the composer and the feed fit; opened with the focus in the dock's own box, the box and its Answer button are
//     inside the viewport and the feed keeps at least FEED_MIN px; the composer's focus folds it;
//   phone-390/black: under pure black the dock's edge against the black feed is 1px of --border, not black (#260);
//   phone-390/skip, desktop-1280/skip (board #298, rulings 298-1 (5) and 298-2 (4), (5)): the open card's three acts
//     and Discuss in both languages, light and dark (frames); at 390 the English acts row WRAPS (measured before the
//     presses); then three asks behind each other, one REAL press each: Skip (and a second press at the SAME point,
//     which closes nothing more), Won't answer, an option (the answer). Each close is judged by the door the page was
//     asked through and the closed word the feed's record then reads; after each, the next ask folded, focus on the line.
// Frames: dock-<case>-<state>.png in the run's frames/ (the owner is shown these).
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { RAISED } from './pure-black.mjs';

export const ASK_DOCK_CASES = [
  { name: 'desktop-1280', id: 'desktop-1280/visible' },
  { name: 'desktop-1280', id: 'desktop-1280/position' },
  { name: 'phone-390', id: 'phone-390/visible' },
  { name: 'phone-390', id: 'phone-390/keyboard' },
  { name: 'phone-390', id: 'phone-390/black' },
  { name: 'phone-390', id: 'phone-390/names' },
  { name: 'desktop-1280', id: 'desktop-1280/names' },
  { name: 'phone-390', id: 'phone-390/skip' },
  { name: 'desktop-1280', id: 'desktop-1280/skip' },
];
/** The open card's acts row in each language (ruling 298-1 (3)), as the person reads it. */
export const ACTS = { en: ['Skip', "Won't answer", 'Discuss in chat'], zh: ['跳过', '不回答', '在聊天里讨论'] };

/** The asker names the line must hold (ruling 259-4): the longest agents.rs allows (MAX_NAME_LEN 64) and one letter. */
export const NAMES = ['a'.repeat(64), 'x'];
/** What of the feed must stay with the dock open and the focus in its own box, at 390x508 (asks.md § The dock). */
export const FEED_MIN = 120;

const STYLE = { dark: `(() => { const h = document.documentElement; h.setAttribute('data-theme', 'dark'); h.removeAttribute('data-style'); return true; })()`,
  black: `(() => { const h = document.documentElement; h.setAttribute('data-theme', 'dark'); h.setAttribute('data-style', 'black'); return true; })()` };
/** #298's frames: the app's default dark and its light theme. */
const THEME = { dark: STYLE.dark, light: `(() => { const h = document.documentElement; h.setAttribute('data-theme', 'light'); h.removeAttribute('data-style'); return true; })()` };
const settled = `!document.getAnimations().some((x) => x.playState === 'running')`;
/** Every box the cases judge, in viewport px. */
const READ = `(() => { const r = (e) => { if (!e) return null; const b = e.getBoundingClientRect(); return { top: Math.round(b.top), bottom: Math.round(b.bottom), height: Math.round(b.height), left: Math.round(b.left), right: Math.round(b.right) }; };
  const q = (s) => document.querySelector(s); const line = q('.ask-dock-line');
  return { vh: innerHeight, feed: r(q('.feed')), dock: r(q('.ask-dock')), line: r(line), card: r(q('.ask-dock .ask-card')), composer: r(q('.compose-shell')),
    record: r(q('.bubble [data-ask-seq="2"]')), opts: document.querySelectorAll('.ask-dock .ask-opts button').length, open: line?.getAttribute('aria-expanded') ?? null,
    who: q('.ask-dock-who')?.textContent ?? null, more: q('.ask-dock-more')?.textContent ?? null, count: q('.ask-dock-count')?.textContent ?? null,
    acts: [...document.querySelectorAll('.ask-dock .ask-acts button')].map((b) => ({ text: b.textContent.trim(), ...r(b) })),
    dockSeq: q('.ask-dock .ask-card')?.dataset.askSeq ?? null, closed: __askFix.closed(),
    states: Object.fromEntries([...document.querySelectorAll('.bubble .ask-card')].map((c) => [c.dataset.askSeq, c.querySelector('.ask-state')?.textContent ?? null])),
    box: r(q('.ask-dock textarea')), answer: r([...document.querySelectorAll('.ask-dock .ask-answer button')].pop()), focused: document.activeElement?.className ?? '',
    chev: r([...document.querySelectorAll('.ask-dock-head button')].pop()), head: r(q('.ask-dock-head')), q: r(q('.ask-dock-q')), qLine: r(line),
    headPad: q('.ask-dock-head') ? parseFloat(getComputedStyle(q('.ask-dock-head')).paddingRight) : 0,
    vw: innerWidth, count2: r(q('.ask-dock-count')), whoBox: r(q('.ask-dock-who')),
    linePad: line ? parseFloat(getComputedStyle(line).paddingLeft) + parseFloat(getComputedStyle(line).paddingRight) : 0, bubble: r(q('.feed .msg .bubble')), cardBox: r(q('.ask-dock .ask-card')), cap: q('.ask-dock')?.style.maxHeight ?? '', closes: __askFix.closes() }; })()`;
const inView = (b, vh) => !!b && b.top >= 0 && b.bottom <= vh;

/** #298's three acts (rulings 298-1 (5), 298-2 (4)): the acts row in each language; at 390 the English row wraps
 * before the presses; each real press closed ITS ask through ITS door and the feed's record reads its closed word; the
 * second press at Skip's point closed nothing more; after each close the next ask folded with the focus on the line. */
export const DONE = [['skip', 'Skipped'], ['dismiss', "Won't answer"], ['answer', 'Answered']];
export function judgeSkip(seen, { phone = false } = {}) {
  const why = [];
  for (const [k, words] of Object.entries(ACTS)) for (const th of ['dark', 'light']) {
    const got = seen[`${k}-${th}`]?.acts?.map((a) => a.text);
    if (JSON.stringify(got) !== JSON.stringify(words)) why.push(`${k} ${th}: the acts row reads ${JSON.stringify(got)}, not ${JSON.stringify(words)}`);
  }
  const b = seen.before;
  if (phone && new Set((b?.acts ?? []).map((a) => a.top)).size < 2) why.push('at 390 the English acts row did not wrap: the case proves nothing of the wrapped row');
  // Open, the head counts the asks ('1 / 3'); folded, the line says '+2'.
  if (!b?.more && !/ \/ [3-9]/u.test(b?.count ?? '')) why.push('fewer than three open asks behind each other: the case proves nothing');
  const want = DONE.map(([door], i) => `${door}:${seen.seqs?.[i]}`);
  if (JSON.stringify(seen.end?.closed) !== JSON.stringify(want)) why.push(`the page was asked ${JSON.stringify(seen.end?.closed)}, not ${JSON.stringify(want)}`);
  for (const [i, [door, word]] of DONE.entries()) {
    const st = seen.end?.states?.[seen.seqs?.[i]];
    if (st !== word) why.push(`after ${door}, the feed's record of ask ${seen.seqs?.[i]} reads ${JSON.stringify(st)}, not ${JSON.stringify(word)}`);
    const a = seen.after?.[i];
    if (i < DONE.length - 1 && (a?.open !== 'false' || a?.opts)) why.push(`after ${door} the next ask did not show folded (expanded ${a?.open}, ${a?.opts} options)`);
    if (i < DONE.length - 1 && !String(a?.focused ?? '').split(' ').includes('ask-dock-line')) why.push(`after ${door} the focus is on ${JSON.stringify(a?.focused)}, not the dock's line`);
  }
  return why;
}

/** The judge of a visible case's two reads (folded, then opened). */
export function judgeVisible(folded, opened) {
  const why = [];
  if (!folded.line) return ['no dock'];
  if (!inView(folded.line, folded.vh)) why.push(`the folded line ${JSON.stringify(folded.line)} is not inside the viewport (${folded.vh})`);
  if (folded.line.top < folded.feed.bottom - 1 || folded.dock.bottom > folded.composer.top + 1) why.push('the dock is not between the feed and the composer');
  if (folded.record && folded.record.bottom > folded.feed.top) why.push('the ask\'s own message is in view: the 50 later lines did not push it away, so the case proves nothing');
  if (folded.open !== 'false' || folded.opts) why.push(`it did not start folded (expanded ${folded.open}, ${folded.opts} options)`);
  if (folded.who !== 'alice' || folded.more !== '+1') why.push(`the folded line names ${folded.who} with ${folded.more}, not the oldest ask (alice) and +1`);
  if (opened.open !== 'true' || opened.opts !== 2) why.push(`a press did not open it (expanded ${opened.open}, ${opened.opts} options)`);
  if (!inView(opened.card, opened.vh) || opened.card.bottom > opened.composer.top) why.push(`the open card ${JSON.stringify(opened.card)} is not inside the viewport above the composer`);
  if (opened.count !== '1 / 2') why.push(`the count is ${opened.count}, not 1 / 2`);
  return why;
}

/** The same point pressed twice (ruling 259-3): the line's box never moves when the dock opens, the second press
 * folds, nothing is answered; at 1280 the dock's card keeps the feed's reading column (its left edge and measure). */
export function judgeSamePoint(seen) {
  const why = [], f = seen.folded.line, o = seen.pressedOpen;
  if (!o?.line || o.open !== 'true') return ['the first press did not open the dock'];
  if (o.line.top !== f.top || o.line.left !== f.left) why.push(`the line moved from ${JSON.stringify(f)} to ${JSON.stringify(o.line)} when the dock opened`);
  if (seen.second.open !== 'false') why.push('the second press at the same point did not fold it');
  if (seen.chevOpen?.open !== 'true' || seen.chevOpen.chev.left !== seen.second.chev.left) why.push('the chevron did not open in place');
  if (seen.second.closes !== 0 || seen.opened.closes !== 0) why.push(`${seen.opened.closes} close(s) asked for: a press answered or dismissed an ask`);
  if (Math.abs(seen.opened.cardBox.left - seen.opened.bubble.left) > 1) why.push(`the card's left edge ${seen.opened.cardBox.left} is not the feed's bubbles' ${seen.opened.bubble.left}`);
  if (!seen.opened.cap) why.push('the open dock has no cap');
  // The line takes the dock's full width: the chevron ends the row (inside its padding), and folded the question
  // has at least half the line (leader, b1fb3702 at 390: it showed 14 characters with 80 px empty beyond the chevron).
  const s = seen.second;
  if (Math.abs(s.chev.right - (s.head.right - s.headPad)) > 1) why.push(`the chevron ends at ${s.chev.right}, not at the row's end ${s.head.right - s.headPad}`);
  if (!s.q || s.q.right - s.q.left < (s.qLine.right - s.qLine.left) / 2 - 1) why.push(`the folded question is ${s.q ? s.q.right - s.q.left : 0} px of a ${s.qLine.right - s.qLine.left} px line, under half`);
  return why;
}

/** What is VISIBLE of a box: its intersection with the line and with the viewport (validator-2's form). */
const shown = (b, line, vw) => (b ? Math.max(0, Math.min(b.right, line.right, vw) - Math.max(b.left, line.left, 0)) : 0);
/** One asker name on the line (ruling 259-4): folded, the question keeps half the line's content VISIBLE and the name
 * shows; open, the name shows beside the count; the chevron is inside the viewport at the row's end, one place in both
 * states, the count before it; the accessible name carries the WHOLE asker and question. */
export function judgeNames(name, folded, opened, label) {
  const why = [], l = folded.qLine;
  const half = (l.right - l.left - folded.linePad) / 2 - 1;
  const q = shown(folded.q, l, folded.vw);
  if (q < half) why.push(`folded, ${q} px of the question are visible on a ${l.right - l.left} px line (half is ${Math.ceil(half)})`);
  if (shown(folded.whoBox, l, folded.vw) < 1) why.push('folded, the name is not visible');
  if (shown(opened.whoBox, opened.qLine, opened.vw) < 1) why.push('open, the name is not visible');
  for (const [n, r] of [['folded', folded], ['open', opened]]) {
    if (!r.chev || r.chev.left < 0 || r.chev.right > r.vw || Math.abs(r.chev.right - (r.head.right - r.headPad)) > 1) why.push(`${n}, the chevron ${JSON.stringify(r.chev)} is not at the row's end inside the viewport`);
  }
  if (opened.chev && folded.chev && opened.chev.left !== folded.chev.left) why.push(`the chevron moved from ${folded.chev.left} to ${opened.chev.left}`);
  if (!opened.count2 || opened.count2.right > opened.chev.left || opened.count2.left < opened.qLine.right - 1) why.push(`open, the count ${JSON.stringify(opened.count2)} is not between the line and the chevron`);
  if (!label?.includes(name) || !label.includes('Which border width should the drawer edge use?')) why.push(`the accessible name ${JSON.stringify(label)} does not carry the whole asker and question`);
  return why;
}

export async function runAskDockCases({ pages, frames, log }) {
  const failed = [];
  const shot = async (page, id, state) => writeFileSync(join(frames, `dock-${id.replace('/', '-')}-${state}.png`), await page.screenshot());
  const read = (page) => page.evaluate(READ);
  const press = async (page, sel, want) => {
    await page.evaluate(`document.querySelector(${JSON.stringify(sel)}).click()`);
    return page.until(`(() => { const l = document.querySelector('.ask-dock-line'); return ${want === null ? '!l' : `l && l.getAttribute('aria-expanded') === '${want}'`} && ${settled}; })()`, `${sel} pressed`);
  };
  // The two layouts' pages share nothing: their cases run side by side, each page's in order (#259: the second lane
  // is the tier's critical path).
  const one = async (c) => {
    const t0 = Date.now();
    const page = pages.get(c.name);
    const why = [];
    const seen = {};
    try {
      if (!page) throw new Error(`no ${c.name} page: its pure black case did not load`);
      if (c.id.endsWith('/visible')) {
        // The phone's pure black case left its drawer open: close it, as the person would.
        if (c.name === 'phone-390') await page.evaluate(`(() => { if (document.querySelector('.hub-root aside.sidebar.open')) document.querySelector('.hub-root .proj-row.open .proj-pick').click(); return true; })()`);
        await page.evaluate(STYLE.dark);
        await page.until(`document.querySelector('.ask-dock-line') && !document.querySelector('.hub-root aside.sidebar.open') && document.querySelectorAll('.bubble').length > 40 && ${settled}`, 'the docked asks under 50 lines');
        seen.folded = await read(page);
        await shot(page, c.id, 'folded');
        // Two REAL presses at ONE point, the folded line's left end (ruling 259-3): the first opens, the
        // second must fall on the same line (it folds) and never on a control that closes.
        const f = seen.folded.line, at = [f.left + 12, Math.round((f.top + f.bottom) / 2)];
        const hand = async (x, y) => { await page.mouse('mousePressed', x, y); await page.mouse('mouseReleased', x, y); };
        await hand(...at);
        await page.until(`document.querySelector('.ask-dock-line')?.getAttribute('aria-expanded') === 'true'`, 'the first press opening the dock');
        seen.pressedOpen = await read(page);
        await hand(...at);
        await page.until(`document.querySelector('.ask-dock-line')?.getAttribute('aria-expanded') === 'false' && ${settled}`, 'the second press at the same point folding it');
        seen.second = await read(page);
        // The chevron, the line's last control in both states at one place: a double press opens and folds.
        const ch = seen.second.chev, cp = [Math.round((ch.left + ch.right) / 2), Math.round((ch.top + ch.bottom) / 2)];
        await hand(...cp);
        await page.until(`document.querySelector('.ask-dock-line')?.getAttribute('aria-expanded') === 'true'`, 'the chevron opening the dock');
        seen.chevOpen = await read(page);
        await hand(...cp);
        await page.until(`document.querySelector('.ask-dock-line')?.getAttribute('aria-expanded') === 'false' && ${settled}`, 'the chevron folding it');
        await press(page, '.ask-dock-line', 'true');
        seen.opened = await read(page);
        await shot(page, c.id, 'open');
        why.push(...judgeVisible(seen.folded, seen.opened), ...judgeSamePoint(seen));
      } else if (c.id.endsWith('/position')) {
        const top = `(() => { const f = document.querySelector('.feed'); const ft = f.getBoundingClientRect().top;
          const m = window.__mark ??= [...f.querySelectorAll('[data-msg]')].find((e) => e.getBoundingClientRect().top > ft + 40);
          return Math.round((m.getBoundingClientRect().top - ft) * 4) / 4; })()`;
        await page.evaluate(`(() => { const f = document.querySelector('.feed'); f.scrollTop = Math.round(f.scrollHeight / 2); return true; })()`);
        await page.until(`document.querySelector('.to-tail') && ${settled}`, 'off the tail');
        const at = [['start', await page.evaluate(top)]];
        await press(page, '.ask-dock-line', 'false'); at.push(['folded', await page.evaluate(top)]);
        await press(page, '.ask-dock-line', 'true'); at.push(['opened', await page.evaluate(top)]);
        await page.evaluate(`(__askFix.withdraw(2), __askFix.withdraw(3), true)`);
        await page.until(`!document.querySelector('.ask-dock') && ${settled}`, 'the dock gone after both withdrawals');
        at.push(['gone', await page.evaluate(top)]);
        // A press begun on the feed, the ask arriving while it is down, released where the line now is:
        // nothing opens and nothing is answered (ruling 259-2).
        const fb = await page.evaluate(`(() => { const b = document.querySelector('.feed').getBoundingClientRect(); return [Math.round(b.left + 40), Math.round(b.bottom - 14)]; })()`);
        await page.mouse('mousePressed', ...fb);
        await page.evaluate(`(__askFix.arrive(70, 'bob', 'One more question?'), true)`);
        await page.until(`document.querySelector('.ask-dock-line') && ${settled}`, 'an arrival docked');
        const ln = await page.evaluate(`(() => { const b = document.querySelector('.ask-dock-line').getBoundingClientRect(); return [Math.round(b.left + 12), Math.round((b.top + b.bottom) / 2)]; })()`);
        await page.mouse('mouseMoved', ...ln);
        await page.mouse('mouseReleased', ...ln);
        await page.until(settled, 'the release, settled');
        at.push(['arrived', await page.evaluate(top)]);
        seen.at = at;
        seen.arrived = await read(page);
        for (const [what, y] of at) if (Math.abs(y - at[0][1]) > 1) why.push(`the top line moved ${y - at[0][1]} px when ${what}`);
        if (seen.arrived.open !== 'false' || seen.arrived.opts) why.push('an arrival under a held press opened the dock');
        if (seen.arrived.closes !== 0) why.push(`${seen.arrived.closes} close(s) asked for: a press answered an ask`);
        await page.evaluate(`document.querySelector('.to-tail').click()`);
        seen.tail = await page.until(`(() => { const f = document.querySelector('.feed'); const gap = f.scrollHeight - f.clientHeight - f.scrollTop; return gap <= 2 && document.querySelector('.ask-dock') && ${settled} && { gap: Math.round(gap) }; })()`, 'the tail with the dock up');
      } else if (c.id.endsWith('/keyboard')) {
        await page.resize(390, 508);
        await page.until(`innerHeight === 508 && ${settled}`, 'the viewport at 390x508');
        if (await page.evaluate(`document.querySelector('.ask-dock-line').getAttribute('aria-expanded')`) === 'true') await press(page, '.ask-dock-line', 'false');
        seen.folded = await read(page);
        await shot(page, c.id, 'folded');
        await press(page, '.ask-dock-line', 'true');
        await page.evaluate(`(document.querySelector('.ask-dock textarea').focus(), true)`);
        await page.until(`document.activeElement?.matches('.ask-dock textarea') && ${settled}`, 'the focus in the dock\'s own box');
        seen.typing = await read(page);
        await shot(page, c.id, 'open-typing');
        await page.evaluate(`(document.querySelector('.compose-shell textarea').focus(), true)`);
        await page.until(`document.querySelector('.ask-dock-line').getAttribute('aria-expanded') === 'false' && ${settled}`, 'the composer\'s focus folding the dock');
        seen.composing = await read(page);
        const f = seen.folded, k = seen.typing;
        if (!inView(f.line, f.vh) || !inView(f.composer, f.vh)) why.push('folded at 390x508, the line or the composer is outside the viewport');
        if (k.open !== 'true') why.push('the focus in its own box folded it');
        for (const [n, b] of [['box', k.box], ['Answer', k.answer]]) if (!inView(b, k.vh) || b.top < k.dock.top || b.bottom > k.dock.bottom) why.push(`the ${n} ${JSON.stringify(b)} is not in view inside the dock ${JSON.stringify(k.dock)}`);
        if (!k.feed || k.feed.height < FEED_MIN) why.push(`the feed keeps ${k.feed?.height} px, under ${FEED_MIN}`);
        if (seen.composing.open !== 'false') why.push('the composer\'s focus did not fold it');
        await page.evaluate(`(document.activeElement?.blur(), true)`);
        await page.resize(390, 844);
        await page.until(`innerHeight === 844 && ${settled}`, 'the viewport back at 390x844');
      } else if (c.id.endsWith('/skip')) {
        // Three asks behind each other: the names case left two open; a third arrives.
        await page.evaluate(`(__askFix.arrive(${c.name === 'phone-390' ? 90 : 95}, 'carol', 'And a third one?'), true)`);
        await page.until(`document.querySelectorAll('.ask-dock-more').length && ${settled}`, 'three open asks docked');
        if (await page.evaluate(`document.querySelector('.ask-dock-line').getAttribute('aria-expanded')`) !== 'true') await press(page, '.ask-dock-line', 'true');
        for (const k of Object.keys(ACTS)) for (const th of ['dark', 'light']) {
          await page.evaluate(`(__askFix.locale('${k}'), ${THEME[th]})`);
          await page.until(`document.querySelector('.ask-dock .ask-acts button')?.textContent.trim() === ${JSON.stringify(ACTS[k][0])} && ${settled}`, `the card in ${k}, ${th}`);
          seen[`${k}-${th}`] = { acts: (await read(page)).acts };
          await shot(page, c.id, `open-${k}-${th}`);
        }
        await page.evaluate(`(__askFix.locale('en'), ${THEME.dark})`);
        await page.until(`document.querySelector('.ask-dock .ask-acts button')?.textContent.trim() === 'Skip' && ${settled}`, 'back in English, dark');
        seen.before = await read(page);
        seen.seqs = []; seen.after = [];
        const hand = async (x, y) => { await page.mouse('mousePressed', x, y); await page.mouse('mouseReleased', x, y); };
        const mid = (x) => [Math.round((x.left + x.right) / 2), Math.round((x.top + x.bottom) / 2)];
        const folded = (what) => page.until(`document.querySelector('.ask-dock-line')?.getAttribute('aria-expanded') !== 'true' && ${settled}`, what);
        // 1. Skip, then a second real press at the same point.
        const r1 = await read(page); seen.seqs.push(r1.dockSeq);
        const at = mid(r1.acts.find((x) => x.text === 'Skip'));
        await hand(...at); await folded('the skip folding the dock onto the next ask');
        seen.after.push(await read(page));
        await hand(...at); await page.until(settled, 'the second press, settled');
        // 2. Won't answer, on the next ask, opened by the line.
        await press(page, '.ask-dock-line', 'true');
        const r2 = await read(page); seen.seqs.push(r2.dockSeq);
        await hand(...mid(r2.acts.find((x) => x.text === "Won't answer"))); await folded('the dismissal folding the dock onto the last ask');
        seen.after.push(await read(page));
        // 3. An option (the answer), on the last ask.
        await press(page, '.ask-dock-line', 'true');
        const r3 = await read(page); seen.seqs.push(r3.dockSeq);
        const opt = await page.evaluate(`(() => { const b = document.querySelector('.ask-dock .ask-opts button').getBoundingClientRect(); return { left: b.left, right: b.right, top: b.top, bottom: b.bottom }; })()`);
        await hand(...mid(opt));
        await page.until(`!document.querySelector('.ask-dock') && ${settled}`, 'the answer emptying the dock');
        seen.end = await read(page);
        why.push(...judgeSkip(seen, { phone: c.name === 'phone-390' }));
      } else if (c.id.endsWith('/names')) {
        // The longest legal asker name and a one-letter one (validator-2, note 36; ruling 259-4): what is VISIBLE.
        // Each is the oldest of two open asks, so the open head carries the count and previous/next too.
        for (const [k, name] of NAMES.entries()) {
          const seq = 80 + 2 * k;
          await page.evaluate(`(__askFix.withdrawAll(), __askFix.arrive(${seq}, '${name}', 'Which border width should the drawer edge use?'), __askFix.arrive(${seq + 1}, 'bob', 'And the second one?'), true)`);
          await page.until(`document.querySelector('.ask-dock-who')?.textContent === '${name}' && document.querySelector('.ask-dock-more') && ${settled}`, `the ${name.length}-letter asker docked`);
          if (await page.evaluate(`document.querySelector('.ask-dock-line').getAttribute('aria-expanded')`) === 'true') await press(page, '.ask-dock-line', 'false');
          const folded = await read(page);
          if (k === 0) await shot(page, c.id, 'long-folded');
          await press(page, '.ask-dock-line', 'true');
          const opened = await read(page);
          if (k === 0) await shot(page, c.id, 'long-open');
          const label = await page.evaluate(`document.querySelector('.ask-dock-line').getAttribute('aria-label')`);
          seen[name.length] = { folded, opened, label };
          why.push(...judgeNames(name, folded, opened, label).map((w) => `${name.length}-letter name: ${w}`));
          await press(page, '.ask-dock-line', 'false');
        }
      } else {
        await page.evaluate(STYLE.black);
        if (await page.evaluate(`document.querySelector('.ask-dock-line').getAttribute('aria-expanded')`) !== 'true') await press(page, '.ask-dock-line', 'true');
        await page.until(`document.documentElement.getAttribute('data-style') === 'black' && ${settled}`, 'pure black, settled');
        seen.edge = await page.evaluate(`(() => { const c = document.createElement('canvas'); c.width = c.height = 1; const g = c.getContext('2d', { willReadFrequently: true });
          const st = getComputedStyle(document.querySelector('.ask-dock')); g.fillStyle = st.borderTopColor; g.fillRect(0, 0, 1, 1);
          return { style: st.borderTopStyle, width: st.borderTopWidth, color: [...g.getImageData(0, 0, 1, 1).data] }; })()`);
        await shot(page, c.id, 'open');
        const e = seen.edge;
        if (e.style !== 'solid' || e.width !== '1px' || !e.color.every((v, i) => Math.abs(v - RAISED.edge[i]) <= 1)) why.push(`the dock's edge is ${JSON.stringify(e)}, not 1px of ${JSON.stringify(RAISED.edge)}`);
      }
    } catch (e) {
      why.push(e.message);
    }
    log(`${why.length ? 'FAIL' : 'ok  '} dock ${c.id} in ${Date.now() - t0} ms ${JSON.stringify(seen)}${why.length ? ` — ${why.join('; ')}` : ''}`);
    if (why.length) failed.push(`dock ${c.id}`);
  };
  const layouts = [...new Set(ASK_DOCK_CASES.map((c) => c.name))];
  await Promise.all(layouts.map(async (name) => { for (const c of ASK_DOCK_CASES.filter((x) => x.name === name)) await one(c); }));
  return failed;
}
