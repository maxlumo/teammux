// The on-demand witness of #301 ruling 301-12 (4) (hub-age.mjs --held-top; NOT a test:browser case): the REAL Feed with
// the REAL stylesheet over a room built so that a person's message follows every kind of row the feed renders (an
// agent's message, another person's message (a continued run), a lifecycle line, a prompt row, a day separator, and an
// agent's message that grows after it is laid out). For each person's row it scrolls one pixel at a time through the
// taking of a hold at the top edge (scrolling down) and at the bottom edge (scrolling up), and at every step reads the
// one sticky row's top two ways: OLD, the static read the feed used before (the row set static, read, restored: this
// diagnostic's own write), and NEW, held-top.ts as the feed now reads it. It prints the difference, and runs the anchor's
// two pure rules over both readings to compare their transitions. It asserts nothing.
import { mount, tick } from 'svelte';
import Feed from '../../src/lib/hub/Feed.svelte';
import { heldTop } from '../../src/lib/hub/held-top.ts';
import { pickAnchor } from '../../src/lib/hub/hub.ts';
import { heldAnchor } from '../../src/lib/hub/hub-reading.ts';
import { boxFromOffsets } from '../../src/lib/ui/indicator.ts';
import { reactiveProps } from '../../src/lib/test/mount-reactive.svelte.ts';
import '../../src/app.css';

document.documentElement.setAttribute('data-theme', 'dark');
const DAY = 86_400_000, t0 = Date.parse('2026-12-01T08:00:00Z');
const KINDS = ['msg', 'cont', 'sys', 'prompt', 'day', 'grow'];
const blocks = []; let ts = t0, n = 0;
const say = (who, text, to = who === 'human' ? ['bob'] : ['human']) => ({ type: 'msg', ts: (ts += 60_000), delivered: true, msg: { id: `m${++n}`, from: who, to, body: text, ts } });
const words = (k) => `${'A line of an agent reply that wraps across the feed. '.repeat(k)}`;
const targets = [];
for (let round = 0; round < 2; round++) {
  for (const kind of KINDS) {
    // Agents' replies taller than the viewport between two person's rows, so a person's row can reach an edge and be
    // held (with another person's row in view the anchor moves to it instead).
    // Addressed to another agent, so the replies after the first continue one run (.cont: a negative top margin): in
    // the round of kind 'msg' the person's row follows such a continued row. (A person's own message never continues a
    // run, hub.ts continuesRun, so the sticky row itself never carries that margin.)
    for (let k = 0; k < 4; k++) blocks.push(say('bob', `bob ${words((innerWidth < 760 ? 15 : 30) + round)}`, kind === 'msg' ? ['alice'] : ['human']));
    if (kind === 'cont') blocks.push(say('human', `first of a run ${round}`));
    if (kind === 'sys') blocks.push({ type: 'sys', ts: (ts += 60_000), key: `sys${n}`, items: ['[tmm] spawned bob'], ids: [`s${n}`] });
    if (kind === 'prompt') blocks.push({ type: 'prompt', ts: (ts += 60_000), window: 'bob', text: `a prompt typed into bob's pane ${round}` });
    if (kind === 'day') ts += DAY;
    const ask = say('human', `a person's question after ${kind}, round ${round}`);
    blocks.push(ask);
    targets.push({ id: ask.msg.id, kind });
  }
}
blocks.push(say('bob', `bob ${words(12)}`));
const box = document.createElement('div');
box.style.cssText = 'position:fixed;inset:0;display:flex;flex-direction:column;';
// The production ancestor (Hub's root), so the feed's scoped compact rules (gap, padding, a continued row's margin)
// are the ones measured at a compact width (ruling 301-13 (2)).
box.className = innerWidth < 760 ? 'hub-root compact' : 'hub-root';
// `?zoom=` (ruling 301-13 (1)): a CSS zoom on the root, which changes layout.
const params = new URLSearchParams(location.search);
if (params.has('zoom')) document.documentElement.style.zoom = params.get('zoom');
document.body.append(box);
const agents = [{ name: 'bob', window: 0, managed: true, agent: 'kiro', state: 'idle' }];
const live = reactiveProps({ blocks, agents, managedNames: ['bob'], selected: 'fixture', visible: true, roomReady: true, compact: innerWidth < 760 });
mount(Feed, { target: box, props: live.props });

const feed = () => document.querySelector('.feed');
const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 0))));
const sticky = () => feed().querySelector('.ask-top, .ask-bottom');
const isSticky = (el) => el.classList.contains('ask-top') || el.classList.contains('ask-bottom');
/** OLD: the read the feed made before ruling 301-12, in a caller's space. */
const oldTop = (el, topOf) => { el.style.position = 'static'; const v = topOf(el); el.style.removeProperty('position'); return v; };
const raw = (r) => r.offsetTop;
const rowTop = (r) => boxFromOffsets(r, feed()).offsetTop;
/** NEW: as syncAsk reads it now (Feed.svelte naturalTopOf, raw offsets); the jumps keep the old read (ruling 301-14). */
const newTop = (el) => (!isSticky(el) ? raw(el) : heldTop(el, feed(), el.offsetParent === feed() ? 0 : feed().offsetTop + feed().clientTop));
const prevKind = (el) => { let p = el.previousElementSibling; while (p && getComputedStyle(p).display === 'none') p = p.previousElementSibling;
  return !p ? 'none' : p.classList.contains('day-sep') ? 'day-sep' : p.classList.contains('prompt') ? 'prompt' : p.querySelector?.('.sys, .s-line') || p.className.includes('sys') ? 'sys'
    : p.dataset.ask ? 'person' : p.classList.contains('msg') ? (p.classList.contains('cont') ? 'agent message (continued run)' : 'agent message') : p.className.split(' ')[0]; };

/** The anchor's two pure rules over one reading of every person's row. */
const decide = (read, st, direction, state) => {
  const f = feed();
  const items = [...f.querySelectorAll('[data-ask]')].map((el) => ({ key: el.dataset.ask, top: read(el), height: el.offsetHeight }));
  const picked = pickAnchor(items, st, f.clientHeight, f.scrollHeight, direction, { key: state.key, edge: state.edge });
  return heldAnchor(picked, items.find((it) => it.key === picked.key), state, st, st + f.clientHeight);
};

/** The smallest step the scroller takes (ruling 301-14 (2): under a CSS zoom scrollTop lands only on multiples of
 * 0.8 px), found by asking ever larger steps from one position and reading back what was reached. */
function quantum() {
  const f = feed(), from = (f.scrollTop = 200, f.scrollTop);
  for (const d of [0.05, 0.1, 0.2, 0.25, 0.4, 0.5, 0.8, 1]) { f.scrollTop = from + d; if (f.scrollTop !== from) { const q = f.scrollTop - from; f.scrollTop = from; return q; } }
  return 1;
}
/** One pass over the whole feed, down (holds taken at the top edge) or up (at the bottom): ONE REACHABLE POSITION a
 * step within 24 px of every scroll position where a person's row meets an edge (its top or bottom at the view's top
 * or bottom, in the feed's content and in the raw offsets the anchor compares), 16 px a step elsewhere, always
 * forward; every position is the one read back, and each transition is recorded with its step's index. */
async function sweep(direction) {
  const f = feed(), max = f.scrollHeight - f.clientHeight, ch = f.clientHeight, q = quantum();
  const origin = (el) => (el.offsetParent === f ? 0 : f.offsetTop + f.clientTop);
  const shift = [0, ...new Set([...f.querySelectorAll('[data-ask]')].map(origin))];
  const near = [];
  for (const el of f.querySelectorAll('[data-ask]')) { const t = oldTop(el, rowTop), h = el.offsetHeight;
    for (const d of shift) for (const x of [t, t + h, t - ch, t + h - ch]) near.push(x + d); }
  const fine = (st) => near.some((x) => Math.abs(st - x) <= 24);
  const sign = direction === 'down' ? 1 : -1;
  f.scrollTop = direction === 'down' ? 0 : max;
  await frame();
  const rows = [], seq = { old: [], new: [] };
  let sOld = { key: '', edge: '', held: false }, sNew = { ...sOld };
  for (let i = 0, last = null; ; i++) {
    if (last !== null) {
      // The next reachable position: ask one quantum (or 16 px off the zones) further, more if the scroller stayed.
      let ask = last + sign * (fine(last) ? q : 16);
      f.scrollTop = ask;
      while (f.scrollTop === last && Math.abs(ask - last) < 64) { ask += sign * q; f.scrollTop = ask; }
      if (f.scrollTop === last) break;
    }
    await frame();
    const st = f.scrollTop, s = sticky();
    last = st;
    const nOld = decide((r) => (isSticky(r) ? oldTop(r, raw) : raw(r)), st, direction, sOld);
    const nNew = decide((r) => newTop(r), st, direction, sNew);
    for (const [name, prev, next] of [['old', sOld, nOld], ['new', sNew, nNew]]) if (prev.key !== next.key || prev.edge !== next.edge || prev.held !== next.held) seq[name].push({ i, st, ...next });
    sOld = nOld; sNew = nNew;
    if (s) rows.push({ st, id: s.dataset.msg, edge: s.classList.contains('ask-top') ? 'top' : 'bottom', held: s.classList.contains('held'), prev: prevKind(s),
      raw: { old: oldTop(s, raw), new: newTop(s), control: raw(s) } });
    if ((direction === 'down' && st >= max) || (direction === 'up' && st <= 0)) break;
  }
  return { direction, quantum: q, rows, seq };
}

/** Bring `id` to an edge, four pixels a step, the way a reader does: down past it for the top edge, up past it for
 * the bottom edge. Returns the row then OBSERVED held at that edge (its key and edge), or null. */
async function holdAt(id, edge) {
  const f = feed(), el = f.querySelector(`[data-msg="${id}"]`), at = oldTop(el, rowTop), ch = f.clientHeight;
  if (edge === 'top') for (let st = Math.max(0, at - ch / 2); st < at + 60; st += 4) { f.scrollTop = st; await frame(); }
  else for (let st = at - ch / 2; st > at - ch - 60 && st >= 0; st -= 4) { f.scrollTop = st; await frame(); }
  const held = f.querySelector(`.msg.held.ask-${edge}`);
  return held ? { el: held, id: held.dataset.msg, edge } : null;
}
const holdNear = async (id) => !!(await holdAt(id, 'top'));

/** One jump to the message observed held at `h.edge` BEFORE it (Feed's double-click on a held bubble): where the feed
 * lands, against where the old read puts it (8 px above its natural top through rowTop, or unmoved when in view). */
async function jump(h) {
  const f = feed(), s = h.el, before = f.scrollTop, at = oldTop(s, rowTop);
  const expect = at >= before && at < before + f.clientHeight - 60 ? before : Math.max(0, at - 8);
  s.querySelector('.bubble').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
  await frame();
  return { id: h.id, edge_before: h.edge, landed: f.scrollTop, expected: Math.round(expect), before };
}

window.__heldTop = async () => {
  await tick(); await frame();
  const out = { sweeps: [], jumps: [], grown: [] };
  for (const direction of ['down', 'up']) out.sweeps.push(await sweep(direction));
  // An agent's message above a held person's row grows after the hold was taken (a late block, an opened lane).
  for (const t of targets.filter((x) => x.kind === 'grow')) {
    if (!(await holdNear(t.id))) continue;
    const s = feed().querySelector('.msg.held'), prev = s.previousElementSibling;
    prev?.querySelector('.bubble')?.append(Object.assign(document.createElement('p'), { textContent: words(6) }));
    await frame();
    const h = sticky();
    if (h) out.grown.push({ id: h.dataset.msg, prev: prevKind(h), raw: { old: oldTop(h, raw), new: newTop(h), control: raw(h) } });
  }
  for (const t of targets.filter((x) => x.kind === 'msg' || x.kind === 'cont')) for (const edge of ['top', 'bottom']) {
    const h = await holdAt(t.id, edge);
    out.jumps.push(h ? { near: t.id, ...(await jump(h)) } : { near: t.id, edge_before: edge, held: 'none observed' });
  }
  // The spacing terms in force, read where the feed lays out (ruling 301-13 (2)).
  const f = feed(), cs = getComputedStyle(f), cont = f.querySelector('.msg.cont');
  out.terms = { zoom: getComputedStyle(document.documentElement).zoom, rowGap: cs.rowGap, paddingTop: cs.paddingTop, contMarginTop: cont ? getComputedStyle(cont).marginTop : null, compact: box.className };
  return out;
};
window.__ready = () => document.querySelectorAll(".feed [data-ask]").length === blocks.filter((b) => b.msg?.from === "human").length;
