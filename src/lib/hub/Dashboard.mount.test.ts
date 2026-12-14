import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

// Board #109: the Dashboard view inside the Board tab, mounted in its server's
// scope as App mounts the Board.
const compiled = compileMount(new URL('./Board.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function flush(app: App) { for (let i = 0; i < 10; i++) await app.flush(); }

const counts = { todo: 2, doing: 1, review: 0, done: 5, total: 8 };
const dash = (over: Record<string, unknown> = {}) => ({
  session: 'fixture', asks: [{ seq: 9, asker: 'lead', question: 'Which?' }],
  board: { counts, oldest_doing: { id: 4, title: 'wire it', assignee: 'dev', last_change: 100 } },
  agents: [
    { name: 'dev', state: 'running', detail: '', since: 1, issue: { id: 4, title: 'wire it' }, status: { text: 'compiling', ts: 1000 } },
    { name: 'idle1', state: 'idle', detail: '', since: 1, issue: null, status: null },
    { name: 'ops', state: 'idle', detail: 'auth_expired', since: 1, issue: null, status: null },
    { name: 'qa', state: 'waiting', detail: '', since: 1, issue: null, status: null },
  ],
  stopped: 2, finished: [{ id: 7, title: 'shipped', assignee: 'dev', done_at: 200 }], labels: [{ agent: 'dev', label: 'robin', aliases: [] }], generated_at: 1,
  ...over,
});
const msg = (seq: number, from: string, to: string[], body: string, kind = 'msg') => ({ seq, id: `m${seq}`, ts: seq * 1000, from, to, body, kind });

function rpc(extra: Record<string, (...args: any[]) => unknown> = {}) {
  return {
    getCaps: () => ['board_dispatch', 'dashboard'], onCaps: () => undefined,
    addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
    projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'Fixture', room: 'proj:fixture' }, live: true }] }),
    hubRooms: async () => ({ rooms: {} }),
    boardCounts: async () => ({ counts: { fixture: counts } }),
    askCounts: async () => ({ counts: {} }),
    hubAgents: async () => ({ agents: [] }),
    boardList: async () => ({ issues: [] }),
    dashboard: async () => dash(),
    hubLog: async () => ({ messages: [msg(1, 'dev', ['human'], 'old note'), msg(2, 'dev', ['lead'], 'chatter'), msg(3, 'lead', ['human'], '@human pick', 'ask'), msg(4, 'dev', ['human'], 'note B'), msg(5, 'qa', ['human'], 'note C')], has_more: false }),
    hubUnread: async () => ({ rooms: {}, marks: { 'proj:fixture': { seq: 4, ts: 0 } } }),
    hubRead: async () => { throw new Error('the dashboard must never move the read mark'); },
    ...extra,
  };
}
const setup = (store: Record<string, string> = {}) => (w: { Element: { prototype: object }; localStorage: Storage }) => {
  (w.Element.prototype as unknown as { getAnimations: () => [] }).getAnimations = () => [];
  for (const [k, v] of Object.entries(store)) w.localStorage.setItem(k, v);
};

test('the Board tab opens on the Dashboard: Now, Notes for you, and never the read mark (#109)', async (context) => {
  let reads = 0;
  const jumps: unknown[] = [], agents: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true, onJumpMessage: (_s: string, m: unknown) => jumps.push(m), onOpenAgent: (_s: string, a: string) => agents.push(a) },
    setup: setup(), modules: [rpc({ hubRead: async () => { reads++; return { rooms: {} }; } })],
  });
  try {
    await flush(app);
    const d = app.document;
    assert.ok(d.querySelector('.dash'), 'Dashboard is the default view (D2)');
    assert.ok(d.querySelector('.page-head [role=radiogroup], .page-head .segmented, .page-head .seg'), 'the Segmented is in the page head');
    // Now: the counts line, then rows only for failed, waiting, working.
    assert.deepEqual([...d.querySelectorAll('.dash-agent .side-win-name')].map((e) => e.textContent), ['ops', 'qa', 'robin'], 'failed, waiting, working; labels shown');
    assert.match(d.querySelector('[data-counts]')?.textContent?.trim() ?? '', /^1 working · 1 waiting · 1 idle · 1 need you · 2 stopped$/u);
    assert.match(d.querySelector('.dash-agent:last-of-type')?.textContent ?? '', /#4 wire it[\s\S]*compiling/u);
    // Notes: the three newest To-me lines, the ask left out, unread after the mark (seq 4).
    const notes = [...d.querySelectorAll<HTMLElement>('.dash-note-row')];
    assert.deepEqual(notes.map((n) => n.querySelector('.dash-text')?.textContent), ['note C', 'note B', 'old note']);
    assert.deepEqual(notes.map((n) => n.classList.contains('fresh')), [true, false, false]);
    notes[0]!.click(); await flush(app);
    assert.equal((jumps[0] as { seq: number }).seq, 5, 'a note opens the chat at it');
    d.querySelector<HTMLElement>('.dash-agent')!.click(); await flush(app);
    assert.deepEqual(agents, ['ops'], 'a row opens the chat with that agent');
    await app.advance(20_000); await flush(app);
    assert.equal(reads, 0, 'open, poll and a Notes tap never call hub_read');
    // The count line opens the Board view, and the choice is remembered. The
    // Dashboard is HIDDEN, the same element, never torn down (#111, leader Q5):
    // its project page's frame must not reload.
    const view = d.querySelector('.dash');
    d.querySelector<HTMLElement>('.dash-line')!.click(); await flush(app);
    assert.equal(d.querySelector('.dash'), view, 'the same Dashboard element');
    assert.ok(view!.closest('[hidden]'), 'hidden under the Board view');
    assert.equal(app.window.localStorage.getItem('tmux_board_view'), 'board');
  } finally { await app.close(); }
});

test('no dashboard capability: no switch, the Board as today (#109 L1); the embedded board offers it too (#147, was L7)', async (context) => {
  // #109 L7 said the Hub drawer's embedded board never shows the Dashboard; the owner asked
  // for it there (2026-11-17 02:10), so L7 is now: the embedded board offers it, its switch in
  // the drawer's head (#153; it was a row of its own body), and an older server shows neither.
  for (const [props, caps, shown] of [
    [{}, ['board_dispatch'], false],
    [{ embedded: true }, ['board_dispatch'], false],
    [{ embedded: true }, ['board_dispatch', 'dashboard'], true],
  ] as const) {
    let asked = 0;
    const handed: unknown[] = [];
    const app = await (await compiled).mount(context, {
      props: { session: 'fixture', visible: true, ...props, onHeadControl: (c: unknown) => handed.push(c) }, setup: setup(),
      modules: [rpc({ getCaps: () => caps, dashboard: async () => { asked++; return dash(); } })],
    });
    try {
      await flush(app);
      const what = JSON.stringify({ props, caps });
      assert.equal(!!app.document.querySelector('.dash'), shown, what);
      assert.equal(asked > 0, shown, what);
      if ('embedded' in props) {
        assert.equal(app.document.querySelector('.page-head'), null, `${what}: the embedded board still has no page head`);
        assert.equal(typeof handed.at(-1) === 'function', shown, `${what}: the switch is handed to the drawer head (#153; old: the body's top row)`);
      }
    } finally { await app.close(); }
  }
});

test('a failed read keeps the last complete dashboard, muted; a first failure draws nothing (#109 L2/L5)', async (context) => {
  let fail = false;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ dashboard: async () => { if (fail) throw new Error('down'); return dash(); } })],
  });
  try {
    await flush(app);
    assert.equal(app.document.querySelectorAll('.dash-agent').length, 3);
    fail = true;
    await app.advance(20_000); await flush(app);
    assert.ok(app.document.querySelector('.dash.muted'), 'muted');
    assert.equal(app.document.querySelectorAll('.dash-agent').length, 3, 'the last complete data stays');
  } finally { await app.close(); }
  const first = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ dashboard: async () => { throw new Error('down'); } })],
  });
  try {
    await flush(first);
    assert.equal(first.document.querySelectorAll('.dash-agent, .dash-note-row').length, 0, 'nothing before a first success');
    assert.ok(first.document.querySelector('.dash.muted'));
  } finally { await first.close(); }
});

test('hidden, the view reads nothing; shown, it reads at once (#109 L6)', async (context) => {
  let asked = 0;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ dashboard: async () => { asked++; return dash(); } })],
  });
  try {
    await flush(app);
    const after = asked;
    await app.setProps({ visible: false });
    await app.advance(60_000); await flush(app);
    assert.equal(asked, after, 'no read while hidden');
    await app.setProps({ visible: true }); await flush(app);
    assert.equal(asked, after + 1, 'one read on return');
  } finally { await app.close(); }
});

test('a late answer for the project left behind is dropped (#109 L4)', async (context) => {
  let release!: () => void;
  const answers: Record<string, () => Promise<unknown>> = {
    fixture: () => new Promise((ok) => { release = () => ok(dash({ agents: [{ name: 'stale', state: 'running', detail: '', issue: null, status: null }] })); }),
    other: async () => dash({ session: 'other', agents: [{ name: 'fresh', state: 'running', detail: '', issue: null, status: null }] }),
  };
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      projectList: async () => ({ projects: [
        { project: { id: 'fixture', session: 'fixture', name: 'Fixture', room: 'proj:fixture' }, live: true },
        { project: { id: 'other', session: 'other', name: 'Other', room: 'proj:other' }, live: true },
      ] }),
      boardCounts: async () => ({ counts: { fixture: counts, other: counts } }),
      dashboard: (s: string) => answers[s]!(),
    })],
  });
  try {
    await flush(app);
    await app.setProps({ session: 'other' }); await flush(app);
    release(); await flush(app);
    assert.deepEqual([...app.document.querySelectorAll('.dash-agent .side-win-name')].map((e) => e.textContent), ['fresh']);
  } finally { await app.close(); }
});

test('Notes pages back until three To-me lines, and says when it stopped at the cap (#109)', async (context) => {
  const pages = Array.from({ length: 12 }, (_, i) => ({ messages: [msg(1000 - i * 10, 'dev', ['lead'], 'chatter')], has_more: true, oldest_seq: 1000 - i * 10 }));
  let calls = 0;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubLog: async () => pages[Math.min(calls++, pages.length - 1)] })],
  });
  try {
    await flush(app);
    assert.equal(calls, 10, 'at most 10 pages');
    assert.ok(app.document.querySelector('.dash-sec:last-of-type .dash-meta'), 'the cap is said');
  } finally { await app.close(); }
});

test('a socket close keeps the Dashboard, muted as not connected; the offer follows the last login answer (#109 S1)', async (context) => {
  const listeners: ((caps: string[] | undefined) => void)[] = [];
  let up = true;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      onCaps: (fn: (caps: string[] | undefined) => void) => { listeners.push(fn); },
      dashboard: async () => { if (!up) throw new Error('socket closed'); return dash(); },
    })],
  });
  try {
    await flush(app);
    assert.equal(app.document.querySelectorAll('.dash-agent').length, 3);
    up = false;
    for (const fn of listeners) fn(undefined); // the real close edge (connection.ts onCaps(undefined))
    await flush(app);
    assert.ok(app.document.querySelector('.dash.muted'), 'still the Dashboard, muted');
    assert.equal(app.document.querySelectorAll('.dash-agent').length, 3, 'the last data stays');
    assert.ok(app.document.querySelector('.page-head .segmented'), 'the switch stays');
    up = true;
    for (const fn of listeners) fn(['board_dispatch', 'dashboard']); // the redial's login
    await flush(app);
    assert.equal(app.document.querySelector('.dash.muted'), null, 'live again at once, with no poll waited for');
    for (const fn of listeners) fn(['board_dispatch']); // a login that no longer offers it
    await flush(app);
    assert.equal(app.document.querySelector('.dash'), null, 'a server without the capability: the Board');
  } finally { await app.close(); }
});

test('while three To-me lines are held, a poll re-reads the newest page only (#109 S2)', async (context) => {
  const before: (number | undefined)[] = [];
  const page0 = { messages: [msg(204, 'dev', ['human'], 'n2'), msg(205, 'dev', ['human'], 'n3')], has_more: true, oldest_seq: 201 };
  const page1 = { messages: [msg(150, 'qa', ['human'], 'n1')], has_more: false, oldest_seq: 101 };
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubLog: async (_s: string, _t: number, _l: number, b?: number) => { before.push(b); return b ? page1 : page0; } })],
  });
  try {
    await flush(app);
    assert.deepEqual(before, [undefined, 201], 'the first read pages back to three');
    before.length = 0;
    await app.advance(20_000); await flush(app);
    assert.deepEqual(before, [undefined], 'the poll reads page 0 only');
    assert.deepEqual([...app.document.querySelectorAll('.dash-note-row .dash-text')].map((e) => e.textContent), ['n3', 'n2', 'n1'], 'the held older line still counts');
  } finally { await app.close(); }
});

test('A → B → A with A s read in flight: A is read again at once, never left to the next poll (#109 L4)', async (context) => {
  const calls: string[] = [];
  let releaseFirst!: () => void;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      projectList: async () => ({ projects: [
        { project: { id: 'fixture', session: 'fixture', name: 'Fixture', room: 'proj:fixture' }, live: true },
        { project: { id: 'other', session: 'other', name: 'Other', room: 'proj:other' }, live: true },
      ] }),
      boardCounts: async () => ({ counts: { fixture: counts, other: counts } }),
      dashboard: (s: string) => {
        calls.push(s);
        if (s === 'fixture' && calls.filter((c) => c === 'fixture').length === 1) return new Promise((ok) => { releaseFirst = () => ok(dash()); });
        return Promise.resolve(dash({ agents: [{ name: s === 'fixture' ? 'again' : 'b', state: 'running', detail: '', issue: null, status: null }] }));
      },
    })],
  });
  try {
    await flush(app);
    await app.setProps({ session: 'other' }); await flush(app);
    await app.setProps({ session: 'fixture' }); await flush(app);
    releaseFirst(); await flush(app);
    assert.deepEqual([...app.document.querySelectorAll('.dash-agent .side-win-name')].map((e) => e.textContent), ['again'], 'A s own fresh read, before any poll');
  } finally { await app.close(); }
});

test('a 250-message burst with a To-me line in its middle: the unseen gap is read down to topSeen, never past it (#109 note 29)', async (context) => {
  const before: (number | undefined)[] = [];
  let burst = false;
  // Held: three lines up to seq 300 (topSeen 300).
  const first = { messages: [msg(298, 'dev', ['human'], 'a'), msg(299, 'dev', ['human'], 'b'), msg(300, 'dev', ['human'], 'c')], has_more: true, oldest_seq: 201 };
  // Then 250 rows arrive (301-550); a To-me line sits at 400.
  const chatter = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => msg(from + i, 'dev', ['lead'], 'x'));
  const pages: Record<string, { messages: unknown[]; has_more: boolean; oldest_seq: number }> = {
    top: { messages: chatter(451, 550), has_more: true, oldest_seq: 451 },
    451: { messages: [...chatter(351, 399), msg(400, 'qa', ['human'], 'in the gap'), ...chatter(401, 450)], has_more: true, oldest_seq: 351 },
    351: { messages: chatter(251, 350), has_more: true, oldest_seq: 251 },
  };
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubLog: async (_s: string, _t: number, _l: number, b?: number) => { before.push(b); return burst ? pages[b ?? 'top'] : first; } })],
  });
  try {
    await flush(app);
    assert.deepEqual(before, [undefined], 'three lines on page 0');
    before.length = 0; burst = true;
    await app.advance(20_000); await flush(app);
    assert.deepEqual(before, [undefined, 451, 351], 'the gap is read down to topSeen (300) and no further');
    assert.deepEqual([...app.document.querySelectorAll('.dash-note-row .dash-text')].map((e) => e.textContent), ['in the gap', 'c', 'b']);
    before.length = 0; burst = false;
    pages.top = { messages: [...chatter(452, 550), msg(551, 'dev', ['lead'], 'one more')], has_more: true, oldest_seq: 452 };
    burst = true;
    await app.advance(20_000); await flush(app);
    assert.deepEqual(before, [undefined], 'a one-row advance: page 0 only');
  } finally { await app.close(); }
});

test('hidden → shown with a read still in flight: the entry reads again, and the earlier answer never lands (#109 S4)', async (context) => {
  let release!: () => void, n = 0;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ dashboard: () => { n++; return n === 1 ? new Promise((ok) => { release = () => ok(dash({ agents: [{ name: 'before', state: 'running', detail: '', issue: null, status: null }] })); }) : Promise.resolve(dash({ agents: [{ name: 'after', state: 'running', detail: '', issue: null, status: null }] })); } })],
  });
  try {
    await flush(app);
    await app.setProps({ visible: false }); await flush(app);
    await app.setProps({ visible: true }); await flush(app);
    release(); await flush(app);
    assert.equal(n, 2, 'one read per entry, the second queued behind the first');
    assert.deepEqual([...app.document.querySelectorAll('.dash-agent .side-win-name')].map((e) => e.textContent), ['after']);
  } finally { await app.close(); }
});

test('a 1250-row unseen gap is read to topSeen, past the first fill s 10-page stop (#109 S2, leader note 30)', async (context) => {
  const before: (number | undefined)[] = [];
  let burst = false;
  const first = { messages: [msg(298, 'dev', ['human'], 'a'), msg(299, 'dev', ['human'], 'b'), msg(300, 'dev', ['human'], 'c')], has_more: true, oldest_seq: 201 };
  const chatter = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => msg(from + i, 'dev', ['lead'], 'x'));
  // Rows 301-1550 in pages of 100, newest first; a To-me line at 500.
  const page = (top: number) => { const lo = Math.max(301, top - 99); const rows = chatter(lo, top).map((m) => (m.seq === 500 ? msg(500, 'qa', ['human'], 'deep in the gap') : m)); return { messages: rows, has_more: true, oldest_seq: lo }; };
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubLog: async (_s: string, _t: number, _l: number, b?: number) => { before.push(b); return burst ? page(b ? b - 1 : 1550) : first; } })],
  });
  try {
    await flush(app);
    before.length = 0; burst = true;
    await app.advance(20_000); await flush(app);
    assert.deepEqual(before, [undefined, 1451, 1351, 1251, 1151, 1051, 951, 851, 751, 651, 551, 451, 351], 'page 0, then back to the page holding 301 (topSeen 300 + 1), thirteen pages, past the first fill s 10');
    assert.equal(app.document.querySelector('.dash-note-row .dash-text')?.textContent, 'deep in the gap');
  } finally { await app.close(); }
});

test('the Dashboard s teardown retires a queued entry read: settling the old read starts none (#109 S4)', async (context) => {
  let release!: () => void, n = 0;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ dashboard: () => { n++; return n === 1 ? new Promise((ok) => { release = () => ok(dash()); }) : Promise.resolve(dash()); } })],
  });
  try {
    await flush(app);
    await app.setProps({ visible: false }); await flush(app);
    await app.setProps({ visible: true }); await flush(app); // an entry read queued behind the held one
    app.document.querySelector<HTMLElement>('.page-head .segmented button:last-child')!.click(); await flush(app); // the Board view: the Dashboard is hidden (#111)
    assert.ok(app.document.querySelector('.dash')!.closest('[hidden]'), 'kept, hidden');
    release(); await flush(app);
    assert.equal(n, 1, 'no read starts after the view is left');
  } finally { await app.close(); }
});

test('hide → show → hide with a read held: the queued entry retires, zero new reads; hide → show alone: exactly one (#109 L6, leader note 62)', async (context) => {
  for (const [steps, want] of [[[false, true, false], 1], [[false, true], 2]] as const) {
    let release!: () => void, n = 0;
    const app = await (await compiled).mount(context, {
      props: { session: 'fixture', visible: true }, setup: setup(),
      modules: [rpc({ dashboard: () => { n++; return n === 1 ? new Promise((ok) => { release = () => ok(dash()); }) : Promise.resolve(dash()); } })],
    });
    try {
      await flush(app);
      for (const v of steps) await app.setProps({ visible: v });
      await flush(app);
      release(); await flush(app);
      assert.equal(n, want, JSON.stringify(steps));
    } finally { await app.close(); }
  }
});

test('an age runs on the Board s clock, also on a row kept muted after a failed poll (#109 S5, leader note 64)', async (context) => {
  let fail = false;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ dashboard: async () => { if (fail) throw new Error('read failed'); return dash({ agents: [{ name: 'dev', state: 'running', detail: '', issue: null, status: { text: 'kept', ts: 1_800_000_000_000 - 30_000 } }] }); } })],
  });
  try {
    await flush(app);
    const age = () => app.document.querySelector('.dash-status .side-age')?.textContent;
    assert.equal(age(), 'now', '30 s old: the formatter s word for under a minute');
    fail = true;
    await app.advance(60_000); await flush(app);
    assert.ok(app.document.querySelector('.dash.muted'), 'the poll failed: muted');
    assert.equal(age(), '1m', 'the age kept moving against the current clock');
  } finally { await app.close(); }
});

test('a part of the snapshot that fails early holds the read until every part settles: one dashboard read in flight (#109 S4, validator note 49)', async (context) => {
  let active = 0, peak = 0, logs = 0;
  const releases: (() => void)[] = [];
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      dashboard: () => { active++; peak = Math.max(peak, active); return new Promise((ok) => releases.push(() => { active--; ok(dash()); })); },
      hubLog: async () => { if (++logs === 1) throw new Error('page 0 failed while the dashboard read is pending'); return { messages: [], has_more: false }; },
    })],
  });
  try {
    await flush(app);
    await app.setProps({ visible: false }); await app.setProps({ visible: true }); await flush(app);
    assert.equal(peak, 1, 'the early failure did not free the lock');
    for (const release of releases.splice(0)) release();
    await flush(app);
    for (const release of releases.splice(0)) release(); // the entry read queued behind it
    await flush(app);
    assert.equal(peak, 1, 'still one at a time');
  } finally { await app.close(); }
});

const askRow = (over: Record<string, unknown> = {}) => ({
  seq: 9, room: 'proj:fixture', ts: 1, asker: 'lead', question: 'Which **way**?', options: [{ key: 'a', label: 'own row' }, { key: 'b', label: 'the card' }],
  recommend: 'a', issue: null, state: 'open', closed_seq: null, closed_at: null, answer_key: null, said: null, closing: null, delivery: null, ...over,
});
const askCaps = () => ['board_dispatch', 'dashboard', 'asks'];

test('Needs you is #107 s AskCard: answered in place, and the open list is read again (#109 AC2)', async (context) => {
  const answers: unknown[] = [];
  let open = true, dashReads = 0;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      getCaps: askCaps,
      dashboard: async () => { dashReads++; return dash({ asks: open ? [{ seq: 9, asker: 'lead', question: 'Which **way**?' }] : [] }); },
      hubAskList: async () => ({ asks: [askRow(open ? {} : { state: 'answered', answer_key: 'a', closed_at: 2000, said: 'a · own row' })] }),
      hubAskAnswer: async (_s: string, seq: number, option?: string) => { answers.push([seq, option]); open = false; return { applied: true, ask: askRow({ state: 'answered', answer_key: option, closed_at: 2000, said: 'a · own row' }) }; },
    })],
  });
  try {
    await flush(app);
    const d = app.document;
    const card = d.querySelector('.dash-asks .ask-card');
    assert.ok(card, 'the one ask component');
    assert.match(card!.innerHTML, /<strong>way<\/strong>/u, 'its question through markdown');
    const before = dashReads;
    [...d.querySelectorAll<HTMLButtonElement>('.dash-asks .ask-opt button')][0]!.click(); await flush(app);
    assert.deepEqual(answers, [[9, 'a']], 'hub_ask_answer, as the chat s card calls it');
    assert.ok(dashReads > before, 'the open list is the server s: read again');
    assert.equal(d.querySelectorAll('.dash-asks .ask-card').length, 0, 'answered: no longer open, gone from Needs you');
    assert.match(d.querySelector('.dash-sec h2')?.textContent ?? '', /· 0$/u);
  } finally { await app.close(); }
});

test('an ask closed elsewhere (the chat, another client) repaints here on the server s push; a disconnect keeps the card (#109 AC2)', async (context) => {
  const listeners: ((m: unknown) => void)[] = [];
  const caps: ((c: string[] | undefined) => void)[] = [];
  let closed = false;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      getCaps: askCaps,
      onCaps: (fn: (c: string[] | undefined) => void) => { caps.push(fn); },
      addTeamMessageListener: (fn: (m: unknown) => void) => { listeners.push(fn); },
      removeTeamMessageListener: () => undefined,
      dashboard: async () => dash({ asks: [{ seq: 9, asker: 'lead', question: 'Which?' }] }),
      hubAskList: async () => ({ asks: [askRow(closed ? { state: 'answered', answer_key: 'b', closed_at: 2000, said: 'b · the card' } : {})] }),
    })],
  });
  try {
    await flush(app);
    const d = app.document;
    assert.ok(d.querySelector('.dash-asks .ask-opt button'), 'open, with its options');
    for (const fn of caps) fn(undefined); await flush(app);
    assert.ok(d.querySelector('.dash-asks .ask-card'), 'a closed socket keeps the card');
    for (const fn of caps) fn(askCaps()); await flush(app);
    closed = true;
    for (const fn of listeners) fn({ room: 'proj:fixture', kind: 'msg', id: 'ask:9:close', seq: 12, from: 'human', body: 'answered' });
    await flush(app);
    assert.equal(d.querySelector('.dash-asks .ask-opt button'), null, 'the close made in the chat repaints here: no live controls');
    assert.match(d.querySelector('.dash-asks .ask-card')?.textContent ?? '', /Answered/u);
  } finally { await app.close(); }
});

// Board #298 (ruling 298-1 (5)): a skip, here or on another client, takes the ask out of Needs you and its count on
// the normal close push, with the card already mounted.
test('a skip: here through its own door, and from another client on the close push, Needs you and its count follow (#298)', async (context) => {
  const listeners: ((m: unknown) => void)[] = [];
  const skips: number[] = [];
  let open = [9, 10];
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      getCaps: askCaps,
      addTeamMessageListener: (fn: (m: unknown) => void) => { listeners.push(fn); },
      removeTeamMessageListener: () => undefined,
      dashboard: async () => dash({ asks: open.map((seq) => ({ seq, asker: 'lead', question: `q${seq}` })) }),
      hubAskList: async () => ({ asks: [9, 10].map((seq) => askRow({ seq, question: `q${seq}`, ...(open.includes(seq) ? {} : { state: 'skipped', closed_at: 2000, said: 'skipped: no answer needed' }) })) }),
      hubAskSkip: async (_s: string, seq: number) => { skips.push(seq); open = open.filter((x) => x !== seq); return { applied: true, ask: askRow({ seq, state: 'skipped', closed_at: 2000, said: 'skipped: no answer needed' }) }; },
    })],
  });
  try {
    await flush(app);
    const d = app.document;
    assert.match(d.querySelector('.dash-sec h2')?.textContent ?? '', /· 2$/u);
    const skip = [...d.querySelectorAll<HTMLButtonElement>('.dash-asks .ask-card[data-ask-seq="9"] .ask-acts button')].find((b) => b.textContent?.trim() === 'Skip')!;
    skip.click(); await flush(app);
    assert.deepEqual(skips, [9], 'hub_ask_skip, as the chat s card calls it');
    assert.match(d.querySelector('.dash-sec h2')?.textContent ?? '', /· 1$/u, 'skipped here: the count follows');
    open = [];
    for (const fn of listeners) fn({ room: 'proj:fixture', kind: 'msg', id: 'ask:10:close', seq: 12, from: 'human', body: 'skipped' });
    await flush(app);
    assert.equal(d.querySelectorAll('.dash-asks .ask-card').length, 0, 'skipped elsewhere: gone from Needs you on the push');
    assert.match(d.querySelector('.dash-sec h2')?.textContent ?? '', /· 0$/u);
  } finally { await app.close(); }
});

// The mount harness lays nothing out: a question is made to overflow its clamp, or not.
const overflowing = (cut: boolean) => (w: { Element: { prototype: object }; HTMLElement: { prototype: object }; localStorage: Storage }) => {
  setup()(w);
  Object.defineProperty(w.HTMLElement.prototype, 'scrollHeight', { configurable: true, get() { return (this as HTMLElement).classList.contains('ask-q') && cut ? 200 : 0; } });
  Object.defineProperty(w.HTMLElement.prototype, 'clientHeight', { configurable: true, get() { return (this as HTMLElement).classList.contains('ask-q') ? 60 : 0; } });
};

test('the Dashboard s card is AskCard s compact form: asker and age on it, the question clamped and opened by a tap (#109 AC2, leader note 88)', async (context) => {
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: overflowing(true),
    modules: [rpc({
      getCaps: askCaps,
      dashboard: async () => dash({ asks: [{ seq: 9, asker: 'dev', question: 'Which?' }] }),
      hubAskList: async () => ({ asks: [askRow({ asker: 'dev', ts: 1_800_000_000_000 - 5 * 60_000, question: 'Which **way**, [see](https://example.com)?' })] }),
    })],
  });
  try {
    await flush(app);
    const card = app.document.querySelector<HTMLElement>('.dash-asks .ask-card')!;
    assert.equal(card.querySelector('.ask-meta .ask-who')?.textContent, 'robin', 'the asker, by its label');
    assert.equal(card.querySelector('.ask-meta .side-age')?.textContent, '5m', 'the ask s age');
    const q = card.querySelector<HTMLElement>('.ask-q')!;
    assert.ok(q.classList.contains('clamp') && !q.classList.contains('open'), 'clamped');
    q.querySelector<HTMLElement>('a')!.click(); await flush(app);
    assert.ok(!q.classList.contains('open'), 'a tap on a link inside is the link s');
    q.click(); await flush(app);
    assert.ok(q.classList.contains('open') && q.getAttribute('aria-expanded') === 'true', 'a tap opens it');
    q.click(); await flush(app);
    assert.ok(!q.classList.contains('open'), 'a second tap closes it');
    assert.ok(card.querySelector('.ask-opt button') && card.querySelector('.ask-acts'), 'options and acts as in the chat');
  } finally { await app.close(); }
});

test('a close pushed while the Dashboard is hidden reads nothing; the next showing reads it, and the close lands (#109 S8, L6)', async (context) => {
  const listeners: ((m: unknown) => void)[] = [];
  let reads = 0, closed = false;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      getCaps: askCaps,
      addTeamMessageListener: (fn: (m: unknown) => void) => { listeners.push(fn); },
      dashboard: async () => dash({ asks: closed ? [] : [{ seq: 9, asker: 'lead', question: 'Which?' }] }),
      hubAskList: async () => { reads++; return { asks: [askRow(closed ? { state: 'answered', answer_key: 'a', closed_at: 2000, said: 'a · own row' } : {})] }; },
    })],
  });
  try {
    await flush(app);
    await app.setProps({ visible: false }); await flush(app);
    const before = reads;
    closed = true;
    for (const fn of listeners) fn({ room: 'proj:fixture', kind: 'msg', id: 'ask:9:close', seq: 12, from: 'human', body: 'answered' });
    await flush(app);
    assert.equal(reads, before, 'hidden: no ask read on a push');
    await app.setProps({ visible: true }); await flush(app);
    assert.ok(reads > before, 'shown: the stale book is read');
    assert.equal(app.document.querySelectorAll('.dash-asks .ask-card').length, 0, 'the close made while away has landed');
  } finally { await app.close(); }
});

test('a full ask read a push queued while shown is retired when the view hides; the next showing reads it (#109 S8, leader note 80)', async (context) => {
  const listeners: ((m: unknown) => void)[] = [];
  let calls = 0;
  const releases: (() => void)[] = [];
  let hold = false;
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      getCaps: askCaps,
      addTeamMessageListener: (fn: (m: unknown) => void) => { listeners.push(fn); },
      dashboard: async () => dash({ asks: [{ seq: 9, asker: 'lead', question: 'Which?' }] }),
      hubAskList: async () => { calls++; if (hold) await new Promise<void>((r) => releases.push(r)); return { asks: [askRow()] }; },
    })],
  });
  try {
    await flush(app);
    hold = true;
    for (const fn of listeners) fn({ room: 'proj:fixture', kind: 'ask', id: 'q10', seq: 10, from: 'lead', body: 'another' });
    await flush(app);
    const held = calls;
    for (const fn of listeners) fn({ room: 'proj:fixture', kind: 'msg', id: 'ask:9:close', seq: 12, from: 'human', body: 'answered' });
    await flush(app); // queued behind the held read
    await app.setProps({ visible: false }); await flush(app);
    hold = false;
    for (const r of releases.splice(0)) r();
    await flush(app);
    assert.equal(calls, held, 'hidden: the queued read never started');
    await app.setProps({ visible: true }); await flush(app);
    assert.ok(calls > held, 'shown: read in full');
  } finally { await app.close(); }
});

test('a queued ask read never starts after the Dashboard is gone, or after its project is left (#109 T3/S8, leader note 85)', async (context) => {
  for (const leave of ['board view', 'other project'] as const) {
    const listeners: ((m: unknown) => void)[] = [];
    const calls: string[] = [];
    const releases: (() => void)[] = [];
    let hold = true, releaseOther: (() => void) | null = null;
    const app = await (await compiled).mount(context, {
      props: { session: 'fixture', visible: true }, setup: setup(),
      modules: [rpc({
        getCaps: askCaps,
        projectList: async () => ({ projects: ['fixture', 'other'].map((s) => ({ project: { id: s, session: s, name: s, room: `proj:${s}` }, live: true })) }),
        boardCounts: async () => ({ counts: { fixture: counts, other: counts } }),
        addTeamMessageListener: (fn: (m: unknown) => void) => { listeners.push(fn); },
        dashboard: (s: string) => (s === 'other' ? new Promise((ok) => { releaseOther = () => ok(dash({ asks: [] })); }) : Promise.resolve(dash({ asks: [{ seq: 9, asker: 'lead', question: 'Which?' }] }))),
        hubAskList: (s: string) => { calls.push(s); return hold ? new Promise((ok) => releases.push(() => ok({ asks: [askRow()] }))) : Promise.resolve({ asks: [askRow()] }); },
      })],
    });
    try {
      await flush(app);
      for (const fn of listeners) fn({ room: 'proj:fixture', kind: 'msg', id: 'ask:9:close', seq: 12, from: 'human', body: 'answered' });
      await flush(app); // a full read queued behind the held first one
      if (leave === 'board view') {
        app.document.querySelector<HTMLElement>('.page-head .segmented button:last-child')!.click(); await flush(app);
        assert.ok(app.document.querySelector('.dash')!.closest('[hidden]'), 'kept, hidden (#111)');
      } else {
        await app.setProps({ session: 'other' }); await flush(app);
        assert.ok(releaseOther, 'the other project s snapshot is still pending');
      }
      hold = false;
      for (const r of releases.splice(0)) r();
      await flush(app);
      assert.deepEqual(calls, ['fixture'], `${leave}: the queued read retired unrun`);
    } finally { hold = false; for (const r of releases.splice(0)) r(); (releaseOther as (() => void) | null)?.(); await flush(app); await app.close(); }
  }
});

test('a compact question that fits its clamp is plain text, not a control: no role, no tab stop, no toggle (#109, leader note 87)', async (context) => {
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: overflowing(false),
    modules: [rpc({ getCaps: askCaps, dashboard: async () => dash({ asks: [{ seq: 9, asker: 'dev', question: 'Short?' }] }), hubAskList: async () => ({ asks: [askRow({ question: 'Short?' })] }) })],
  });
  try {
    await flush(app);
    const q = app.document.querySelector<HTMLElement>('.dash-asks .ask-q')!;
    assert.equal(q.getAttribute('role'), null);
    assert.equal(q.getAttribute('tabindex'), null);
    assert.equal(q.getAttribute('aria-expanded'), null);
    q.click(); await flush(app);
    assert.ok(!q.classList.contains('open'), 'a tap does nothing');
  } finally { await app.close(); }
});

// Board #149: the server sends a row's status only when it belongs to the agent's current work (the rule is
// `status_is_current`, dashboard.rs); the row then shows the issue it holds and no status line, in both layouts.
for (const layout of ['desktop', 'mobile'] as const) test(`a row with a current status shows it; a row whose status the server withheld shows none (#149, ${layout})`, async (context) => {
  const agents = [
    { name: 'dev', state: 'running', detail: '', since: 1, issue: { id: 4, title: 'wire it' }, status: { text: 'compiling', ts: 1000 } },
    { name: 'validator', state: 'running', detail: '', since: 1, issue: { id: 147, title: 'verify it' }, status: null },
  ];
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true }, setup: setup({ tmux_layout_mode: layout }), modules: [rpc({ dashboard: async () => dash({ agents }) })],
  });
  try {
    await flush(app);
    const rows = [...app.document.querySelectorAll<HTMLElement>('.dash-agent')];
    const of = (name: string) => rows.find((r) => r.querySelector('.side-win-name')?.textContent === name)!;
    assert.equal(of('robin').querySelector('.dash-status-text')?.textContent, 'compiling', 'the current line is shown');
    assert.match(of('validator').textContent ?? '', /#147 verify it/u, 'the row still names the issue it holds');
    assert.equal(of('validator').querySelector('.dash-status'), null, 'and has no status line');
  } finally { await app.close(); }
});

// Board #296: the Scheduled section, every project's pending wakes, read from hub_wake_list (all) on the view's reads.
const MOUNT_NOW_S = 1_800_000_000;
const wake = (id: number, session: string, body: string, dueMin: number, project: string | null = null) =>
  ({ id, session, sender: 'lead', body, due_at: MOUNT_NOW_S + dueMin * 60, created_at: MOUNT_NOW_S - 600, project });
// The mount harness's clock (src/lib/test/mount.ts: Date mocked at 1_800_000_000_000 ms).
const wakeSec = (d: Document) => d.querySelector<HTMLElement>('section[data-wakes]');

test('no pending wake anywhere: no Scheduled section, no heading (#296 (3))', async (context) => {
  const asked: unknown[][] = [];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubWakeList: async (...a: unknown[]) => { asked.push(a); return { wakes: [] }; } })] });
  try {
    await flush(app);
    assert.deepEqual(asked[0], ['fixture', true], 'every project\'s, the read tmm wake list --all makes');
    assert.equal(wakeSec(app.document), null);
    assert.doesNotMatch(app.document.body.textContent ?? '', /Scheduled/u);
  } finally { await app.close(); }
});

test('the rows: the server\'s order, another project named, more than five folded, a row opened in place with its id; no Cancel (#296 (1), (4), ruling 296-3)', async (context) => {
  const list = [wake(4, 'fixture', '@dev check the deploy log\nsecond line of it', 30), wake(2, 'beta', '@dev re-run the e2e suite', 60, 'web'),
    ...[5, 6, 7, 8, 9].map((i) => wake(i, 'fixture', `@dev job ${i}`, 60 + i))];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubWakeList: async () => ({ wakes: list }) })] });
  try {
    await flush(app);
    const d = app.document, sec = wakeSec(d)!;
    assert.match(sec.querySelector('h2')!.textContent!, /^Scheduled · 7$/u);
    const rows = () => [...sec.querySelectorAll<HTMLButtonElement>('button.dash-wake')];
    assert.equal(rows().length, 7, 'every row is in the DOM; two under the fold');
    assert.equal(sec.querySelectorAll(':scope > button.dash-wake').length, 5, 'five shown');
    assert.match(sec.querySelector('.dash-finished summary')!.textContent!, /2 more/u);
    assert.match(rows()[0]!.textContent!, /lead → robin\s*@dev check the deploy log$/u, 'whom it wakes, the first line only');
    assert.match(rows()[0]!.querySelector('.side-age')!.textContent!, /^in \d+m$/u);
    assert.equal(rows()[0]!.querySelector('.dash-issue'), null, 'this project\'s row names no project');
    assert.equal(rows()[1]!.querySelector('.dash-issue')!.textContent, 'web', 'another project\'s row names it');
    assert.equal(rows()[1]!.querySelector('.dash-from')!.textContent, 'lead → dev', 'and its names as stored: this project\'s labels are not its');
    rows()[0]!.click(); await flush(app);
    assert.equal(sec.querySelector('.dash-wake-body')!.textContent, '@dev check the deploy log\nsecond line of it');
    assert.match(sec.querySelector('.dash-wake-open')!.textContent!, /#4 · Set by lead/u, 'its id, who set it and when');
    assert.equal(sec.querySelectorAll('.dash-wake-open button').length, 0, 'no control in the opened part (ruling 296-3)');
    rows()[1]!.click(); await flush(app);
    assert.deepEqual(rows().map((b) => b.getAttribute('aria-expanded')).slice(0, 2), ['true', 'true'], 'a press toggles its own row; another stays open');
    rows()[0]!.click(); await flush(app);
    assert.deepEqual(rows().map((b) => b.getAttribute('aria-expanded')).slice(0, 2), ['false', 'true'], 'the same row pressed again folds it');
    assert.doesNotMatch(sec.textContent!, /Cancel/u);
  } finally { await app.close(); }
});

test('board #297: a repeating wake\'s row says its interval, and its opened part its last occurrence', async (context) => {
  const list = [{ ...wake(3, 'fixture', '@dev check the queue', 30), every_secs: 1800, every: '30m', last_due: MOUNT_NOW_S - 1800, last_word: 'posted' }, wake(4, 'fixture', '@dev once', 60)];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubWakeList: async () => ({ wakes: list }) })] });
  try {
    await flush(app);
    const sec = wakeSec(app.document)!;
    const rows = [...sec.querySelectorAll<HTMLButtonElement>('button.dash-wake')];
    assert.match(rows[0]!.textContent!, /every 30m/u);
    assert.doesNotMatch(rows[1]!.textContent!, /every/u, 'a one-shot says none');
    rows[0]!.click(); await flush(app);
    assert.match(sec.querySelector('.dash-wake-open')!.textContent!, /Last \d\d:\d\d: posted/u);
  } finally { await app.close(); }
});

test('board #297b: a repeating command\'s row names its task and its argument list and wakes nobody', async (context) => {
  const list = [{ ...wake(8, 'fixture', 'task every-8', 30), every_secs: 86400, every: '1d', argv: ['./backup.sh', '@dev'] }];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubWakeList: async () => ({ wakes: list }) })] });
  try {
    await flush(app);
    const row = wakeSec(app.document)!.querySelector<HTMLButtonElement>('button.dash-wake')!;
    assert.equal(row.querySelector('.dash-from')!.textContent, 'lead', 'no arrow: a command addresses nobody');
    assert.equal(row.querySelector('.dash-text')!.textContent, 'task every-8: ./backup.sh @dev');
  } finally { await app.close(); }
});

test('a list read that failed is SAID in the section, never an empty list; the last rows stay (#296 ruling (3))', async (context) => {
  let fail = true;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubWakeList: async () => { if (fail) throw new Error('the scheduled wakes could not be read: disk'); return { wakes: [wake(4, 'fixture', '@dev x', 90)] }; } })] });
  try {
    await flush(app);
    assert.equal(wakeSec(app.document)!.querySelector('[role="status"]')!.textContent, 'The scheduled wakes could not be read.');
    assert.equal(wakeSec(app.document)!.querySelectorAll('button.dash-wake').length, 0);
    fail = false;
    await app.setProps({ visible: false }); await flush(app); await app.setProps({ visible: true }); await flush(app);
    assert.equal(wakeSec(app.document)!.querySelector('[role="status"]'), null, 'a read that succeeds clears the word');
    assert.equal(wakeSec(app.document)!.querySelectorAll('button.dash-wake').length, 1);
    fail = true;
    await app.setProps({ visible: false }); await flush(app); await app.setProps({ visible: true }); await flush(app);
    assert.ok(wakeSec(app.document)!.querySelector('[role="status"]'), 'said again');
    assert.equal(wakeSec(app.document)!.querySelectorAll('button.dash-wake').length, 1, 'the last rows stay beside the word');
  } finally { await app.close(); }
});

test('a switch of project resets the section: no row, no open row, no failure word before the next read, and none kept open after it (#296 ruling 296-2 (F1))', async (context) => {
  let release: () => void = () => {};
  let hold = false, fail = true;
  const list = [wake(4, 'fixture', '@dev x', 90), wake(5, 'other', '@dev y', 120)];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      projectList: async () => ({ projects: ['fixture', 'other'].map((s) => ({ project: { id: s, session: s, name: s === 'fixture' ? 'Fixture' : 'Other', room: `proj:${s}` }, live: true })) }),
      boardCounts: async () => ({ counts: { fixture: counts, other: counts } }),
      hubWakeList: () => (hold ? new Promise((ok) => { release = () => ok({ wakes: list }); }) : fail ? Promise.reject(new Error('down')) : Promise.resolve({ wakes: list })),
    })] });
  try {
    await flush(app);
    assert.ok(wakeSec(app.document)!.querySelector('[role="status"]'), 'the failure word stands in fixture');
    fail = false;
    await app.setProps({ visible: false }); await flush(app); await app.setProps({ visible: true }); await flush(app);
    wakeSec(app.document)!.querySelector<HTMLButtonElement>('button.dash-wake')!.click(); await flush(app);
    assert.equal(app.document.querySelectorAll('.dash-wake-open').length, 1, 'a row open in fixture');
    hold = true; fail = true;
    await app.setProps({ session: 'other' }); await flush(app);
    assert.equal(app.document.querySelectorAll('button.dash-wake').length, 0, 'before the next read: no row of the old view');
    assert.equal(app.document.querySelector('.dash-wake-open'), null);
    assert.equal(wakeSec(app.document), null, 'no failure word either');
    release(); await flush(app);
    assert.equal(app.document.querySelectorAll('button.dash-wake').length, 2, 'the new read\'s rows');
    assert.equal(app.document.querySelector('.dash-wake-open'), null, 'the row open in fixture is not open in other');
  } finally { await app.close(); }
});

test('a failed wake read is said whatever else failed: with the Notes read rejected too (#296 ruling 296-2 (F3))', async (context) => {
  let down = false;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubWakeList: async () => { if (down) throw new Error('store'); return { wakes: [wake(4, 'fixture', '@dev x', 90)] }; },
      hubLog: async () => { if (down) throw new Error('room'); return { messages: [], has_more: false }; } })] });
  try {
    await flush(app);
    down = true;
    await app.advance(20_000); await flush(app);
    const sec = wakeSec(app.document)!;
    assert.equal(sec.querySelector('[role="status"]')?.textContent, 'The scheduled wakes could not be read.', 'the section\'s own word, beside the view\'s Not live');
    assert.equal(sec.querySelectorAll('button.dash-wake').length, 1, 'the last rows kept');
  } finally { await app.close(); }
});

test('after a switch, the new dashboard answers and its wake read REJECTS: no old row, no old open row, this read\'s word only (#296 ruling 296-2 (F1))', async (context) => {
  let fail = false;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({
      projectList: async () => ({ projects: ['fixture', 'other'].map((s) => ({ project: { id: s, session: s, name: s === 'fixture' ? 'Fixture' : 'Other', room: `proj:${s}` }, live: true })) }),
      boardCounts: async () => ({ counts: { fixture: counts, other: counts } }),
      hubWakeList: async () => { if (fail) throw new Error('store'); return { wakes: [wake(4, 'fixture', '@dev x', 90)] }; },
    })] });
  try {
    await flush(app);
    app.document.querySelector<HTMLButtonElement>('button.dash-wake')!.click(); await flush(app);
    fail = true;
    await app.setProps({ session: 'other' }); await flush(app);
    const sec = wakeSec(app.document)!;
    assert.equal(sec.querySelectorAll('button.dash-wake').length, 0, 'no row of the old view');
    assert.equal(sec.querySelector('.dash-wake-open'), null);
    assert.equal(sec.querySelector('[role="status"]')?.textContent, 'The scheduled wakes could not be read.');
  } finally { await app.close(); }
});

test('a row whose wake is gone at a read closes with it; a row whose wake stays keeps its state (#296 ruling 296-3 (2))', async (context) => {
  let list = [wake(2, 'fixture', '@dev first', 30), wake(4, 'fixture', '@dev second', 60)];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ hubWakeList: async () => ({ wakes: list }) })] });
  try {
    await flush(app);
    const rows = () => [...app.document.querySelectorAll<HTMLButtonElement>('button.dash-wake')];
    rows()[0]!.click(); rows()[1]!.click(); await flush(app);
    list = [wake(4, 'fixture', '@dev second', 60)];
    await app.advance(20_000); await flush(app);
    assert.equal(rows().length, 1);
    assert.equal(rows()[0]!.getAttribute('aria-expanded'), 'true', 'the staying wake keeps its open row');
    list = [wake(4, 'fixture', '@dev second', 60), wake(2, 'fixture', '@dev first', 30)];
    await app.advance(20_000); await flush(app);
    assert.equal(rows()[1]!.getAttribute('aria-expanded'), 'false', 'the gone wake\'s row was closed by its id: it comes back folded');
  } finally { await app.close(); }
});

test('a cold failure: before any dashboard read succeeded, the wake read\'s failure is said (#296 ruling 296-3 (4), F3)', async (context) => {
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(),
    modules: [rpc({ dashboard: async () => { throw new Error('down'); }, hubWakeList: async () => { throw new Error('store'); } })] });
  try {
    await flush(app);
    assert.ok([...app.document.querySelectorAll('[role="status"]')].some((e) => e.textContent === 'The scheduled wakes could not be read.'));
  } finally { await app.close(); }
});
