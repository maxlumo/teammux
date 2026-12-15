// The page board-thread-anchor.mjs measures (#269 row 2, on demand, NOT a test:browser case): the REAL Board with the
// REAL stylesheet over a stand-in gateway that pages one issue's thread of 120 notes, 20 a page, as hub_board_get's
// view 'page' does (the newest, then `before` the lowest number held). Nothing here anchors: the measure is the
// browser's own scroll anchoring.
import { mount } from 'svelte';
import Board from '../../src/lib/hub/Board.svelte';
import { testScopeContext } from '../../src/lib/test/server-scope-host.ts';
import '../../src/app.css';

const COUNT = 120, PAGE = 20;
const note = (n) => ({ n, author: n % 2 ? 'builder' : 'validator', body: `note ${n}: ${'a line of the thread that wraps once or twice at a phone width. '.repeat(1 + (n % 3))}`, at: 1_700_000_000 + n, agreement: false, superseded_by: null });
const range = (a, z) => Array.from({ length: Math.max(0, z - a + 1) }, (_, i) => a + i);
const head = { id: 1, title: 'a long thread', body: 'its body', status: 'doing', assignee: 'builder', editable: false, created_by: 'human', created_at: 1_700_000_000, updated_at: 1_700_000_200, agreement: null, labels: [] };
let hold = null;
const transport = {
  getCaps: () => ['board_dispatch'], onCaps: () => undefined,
  projectList: async () => ({ projects: [{ project: { id: 'alpha', session: 'alpha', name: 'alpha', path: '/w' }, live: true }] }),
  hubRooms: async () => ({ rooms: {} }), hubAgents: async () => ({ agents: [] }), askCounts: async () => ({ counts: {} }),
  boardCounts: async () => ({ counts: { alpha: { todo: 0, doing: 1, review: 0, done: 0, total: 1 } } }),
  boardList: async () => ({ issues: [{ ...head, notes: COUNT }] }),
  boardGet: async (_s, _id, page) => {
    if (hold) await hold;
    if (!page) return { ...head, notes: range(1, COUNT).map(note) };
    if (page.before) return { notes: range(Math.max(1, page.before - PAGE), page.before - 1).map(note) };
    return { ...head, notes: range(COUNT - PAGE + 1, COUNT).map(note) };
  },
};
globalThis.__pureBlackTransport = new Proxy(transport, { get: (t, k) => (k in t ? t[k] : typeof k === 'string' && /^(hub|project|board|ask)[A-Z]/u.test(k) ? () => Promise.reject(new Error(`stand-in: no ${String(k)}`)) : undefined) });
document.documentElement.setAttribute('data-theme', 'dark');
const box = document.createElement('div');
box.style.cssText = 'position:fixed;inset:0;';
document.body.append(box);
mount(Board, { target: box, props: { session: 'alpha', visible: true, issueRequest: { session: 'alpha', id: 1, n: 1 } }, context: testScopeContext(globalThis.__pureBlackTransport) });
// The measure (ruling 269-5 (1)): the control's offset from the scroller's top, the scroll position, and the note
// directly under the control (its number and the gap between the control's bottom and its top). `hold` keeps the
// answer until the case has read the moment of the press.
window.__thread = {
  hold: () => { let open; hold = new Promise((r) => { open = r; }); window.__thread.release = () => { hold = null; open(); return true; }; return true; },
  // The control in view, 40 px below the scroller's top; its centre, for a real press.
  show: () => {
    const scroller = document.querySelector('.detail');
    const control = document.querySelector('.notes .older-hint');
    scroller.scrollTop += control.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 40;
    const b = control.getBoundingClientRect();
    return { x: Math.round((b.left + b.right) / 2), y: Math.round((b.top + b.bottom) / 2) };
  },
  read: () => {
    const scroller = document.querySelector('.detail');
    const top = scroller.getBoundingClientRect().top;
    const control = document.querySelector('.notes .older-hint');
    const under = control?.nextElementSibling?.classList.contains('note') ? control.nextElementSibling : null;
    const c = control?.getBoundingClientRect();
    return { held: document.querySelectorAll('.notes .note').length, scrollTop: Math.round(scroller.scrollTop), control: c ? Math.round(c.top - top) : null,
      visible: !!c && c.top >= top && c.bottom <= scroller.getBoundingClientRect().bottom,
      under: under?.querySelector('.n-text')?.textContent.split(':')[0] ?? null, gap: under && c ? Math.round(under.getBoundingClientRect().top - c.bottom) : null };
  },
};
