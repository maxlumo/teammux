// Board #301 (rulings 301-2 to 301-6, the contract of delivery 2): the live lists are bounded at the tail, in each
// walk's own order, and nothing a person can do is lost. The REAL Hub over a stand-in gateway that answers hub_log
// and hub_activity as hub_rpc.rs does (the newest page, since_ts filtered, has_more and oldest_seq read from the raw
// page; before_seq and the (ts, id) pair exclusive), with pushes as the connection delivers them. Every wait is on a
// fact (a request seen, a row present), never on a count of flushes alone (ruling 301-5 (5d)).
import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';

let compilation: ReturnType<typeof compileMount> | undefined;
const compiledHub = () => compilation ??= compileMount(new URL('./Hub.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });

type Msg = { id: string; seq: number; ts: number; from: string; to: string[]; body: string; room: string; kind: string };
type Ev = { id: number; ts: number; window: string; kind: string; text: string };
type Req = { method: string; session: string; params: Record<string, unknown>; events?: Ev[] };
const T0 = 1_799_990_000_000;

/** One room per session, its log and activity, and the requests the page made. */
function gateway(sessions: Record<string, { messages: number; activity?: number; tie?: number }>) {
  const rooms: Record<string, Msg[]> = {}, logs: Record<string, Ev[]> = {};
  let clock = T0, tie = 1, run = 0;
  // Two agents alternate; every 25th line is the person's (a turn the rail and the anchor read).
  const msg = (s: string, seq: number, id = `${s}-${seq}`): Msg => ({ id, seq, ts: ++clock, from: seq % 25 === 0 ? 'human' : seq % 2 ? 'alice' : 'bob', to: [seq % 25 === 0 ? 'alice' : 'human'], body: `${s} line ${seq}`, room: `proj:${s}`, kind: 'msg' });
  // Activity in runs of `tie` rows sharing one ms (equal times: the walk orders them by id).
  const ev = (s: string, id: number): Ev => ({ id, ts: run++ % tie === 0 ? ++clock : clock, window: 'alice', kind: 'tool', text: `${s} step ${id}` });
  for (const [s, n] of Object.entries(sessions)) {
    tie = n.tie ?? 1; run = 0;
    rooms[s] = Array.from({ length: n.messages }, (_, i) => msg(s, i + 1));
    logs[s] = Array.from({ length: n.activity ?? 0 }, (_, i) => ev(s, i + 1));
  }
  const reqs: Req[] = [];
  const listeners = new Set<(m: Msg) => void>();
  let held: (() => void)[] | null = null, olderOnly = false;
  // The answer is taken when the request ARRIVES (the gateway reads its store then); a held one is delivered later.
  const later = <T>(f: () => T, older: boolean) => new Promise<T>((ok) => {
    const v = JSON.parse(JSON.stringify(f())); const go = () => ok(v);
    if (held && (!olderOnly || older)) held.push(go); else go();
  });
  const hubLog = (s: string, sinceTs = 0, limit = 100, beforeSeq = 0) => {
    reqs.push({ method: 'hub_log', session: s, params: { sinceTs, beforeSeq } });
    const all = rooms[s] ?? [];
    return later(() => {
      const below = beforeSeq > 0 ? all.filter((m) => m.seq < beforeSeq) : all;
      let page = below.slice(Math.max(0, below.length - limit));
      const raw = page[0];
      let more = below.length > limit;
      if (sinceTs > 0 && !(beforeSeq > 0)) { page = page.filter((m) => m.ts > sinceTs); more = !!raw && raw.ts > sinceTs; }
      return { messages: page, has_more: more, oldest_seq: raw?.seq ?? 0 };
    }, beforeSeq > 0);
  };
  const hubActivity = async (s: string, sinceTs = 0, opts: { limit?: number; before?: { ts: number; id: number } } = {}) => {
    const b = opts.before;
    const match = (logs[s] ?? []).filter((e) => e.ts > sinceTs && (!b || e.ts < b.ts || (e.ts === b.ts && e.id < b.id)));
    const events = match.slice(Math.max(0, match.length - (opts.limit ?? 600)));
    reqs.push({ method: 'hub_activity', session: s, params: JSON.parse(JSON.stringify({ sinceTs, ...opts })), events });
    return JSON.parse(JSON.stringify({ events, has_more: match.length > (opts.limit ?? 600), oldest: events[0] ? { ts: events[0].ts, id: events[0].id } : null }));
  };
  const project = (s: string) => ({ project: { id: s, name: s, session: s, path: `/${s}` }, live: true, slots: [] });
  return {
    rooms, logs, reqs,
    /** Hold hub_log answers (`older`: only the before_seq walks); `false` releases every held one. */
    hold(on: boolean, older = false) { if (on) { held = []; olderOnly = older; } else { const q = held ?? []; held = null; olderOnly = false; for (const go of q) go(); } },
    /** `n` messages appended; pushed to the page unless `quiet` (rows the page did not see: an absence). `ids` names some. */
    add(s: string, n: number, quiet = false, ids: Record<number, string> = {}) {
      for (let i = 0; i < n; i++) {
        const seq = rooms[s]!.length + 1;
        const m = msg(s, seq, ids[seq]);
        rooms[s]!.push(m);
        if (!quiet) for (const l of listeners) l(JSON.parse(JSON.stringify(m)));
      }
    },
    act(s: string, n: number) { for (let i = 0; i < n; i++) logs[s]!.push(ev(s, logs[s]!.length + 1)); },
    rpc: {
      projectList: async () => ({ projects: Object.keys(sessions).map(project) }),
      listSessionsWithPanes: async () => ({ panes: [] }), hubRooms: async () => ({ rooms: {}, states: {} }),
      hubUnread: async () => ({ rooms: {} }), hubRead: async (r: unknown) => (reqs.push({ method: 'hub_read', session: '', params: { r } }), { rooms: {} }),
      registryList: async () => ({ agents: [] }), teamsList: async () => ({ teams: [] }), modelsList: async () => ({ models: [] }), boardList: async () => ({ issues: [] }),
      hubAgents: async (s: string) => (reqs.push({ method: 'hub_agents', session: s, params: {} }), { agents: [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle', since: 0 }, { name: 'bob', window: 1, managed: true, agent: 'codex', state: 'idle', since: 0 }], labels: [] }),
      hubLog, hubActivity,
      addTeamMessageListener: (f: (m: Msg) => void) => listeners.add(f), removeTeamMessageListener: (f: (m: Msg) => void) => listeners.delete(f),
      addAgentRenamedListener: () => undefined, removeAgentRenamedListener: () => undefined,
      getCaps: () => [] as string[], onCaps: () => undefined,
    } as Record<string, (...args: never[]) => unknown>,
  };
}

async function open(context: TestContext, g: ReturnType<typeof gateway>, opts: { project?: string; storage?: Record<string, string> } = {}) {
  const app = await (await compiledHub()).mount(context, {
    props: { visible: true, mobile: false },
    setup(window) {
      for (const [k, v] of Object.entries(opts.storage ?? {})) window.localStorage.setItem(k, v);
      window.localStorage.setItem('tmux_hub_project', opts.project ?? 'alpha');
      window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null;
    },
    modules: [g.rpc],
  });
  /** Flush until `fact` holds (a bound only so a broken row fails by name instead of hanging). */
  const until = async (fact: () => boolean, what: string) => { for (let i = 0; i < 200 && !fact(); i++) await app.flush(); assert.ok(fact(), `waited for: ${what}`); };
  const shown = () => [...app.document.querySelectorAll<HTMLElement>('.feed .msg[data-msg]')].map((e) => e.dataset.msg!);
  const feed = () => app.document.querySelector<HTMLElement>('.feed')!;
  /** jsdom lays nothing out: give the feed a box, put the reader at `top` px (the tail is 99,300), and let the
   * scroll's frame run (its fact: the to-tail control shows exactly when the reader is off the tail). */
  const scrollTo = async (top: number) => {
    const el = feed();
    Object.defineProperty(el, 'scrollHeight', { get: () => 100_000, configurable: true });
    Object.defineProperty(el, 'clientHeight', { get: () => 700, configurable: true });
    Object.defineProperty(el, 'clientWidth', { get: () => 900, configurable: true });
    el.scrollTop = top;
    el.dispatchEvent(new app.window.Event('scroll'));
    const atTail = top >= 100_000 - 700 - 24;
    await until(() => !!app.document.querySelector('.to-tail') !== atTail, atTail ? 'the reader at the tail' : 'the reader off the tail');
  };
  const count = (method: string, pred: (r: Req) => boolean = () => true) => g.reqs.filter((r) => r.method === method && pred(r)).length;
  await until(() => shown().length > 0, 'the first page');
  return { app, until, shown, scrollTo, count };
}
/** The activity rows the Hub RENDERS, in page order: every steps lane opened (each press waits for its lane to open),
 * then each row's id read from its text ('<room> step <id>'). What the page holds, not what the fixture sent. */
async function activityShown(h: Awaited<ReturnType<typeof open>>) {
  const closed = () => h.app.document.querySelector<HTMLElement>('.feed .steps:not(.open) .s-head');
  for (let el = closed(); el; el = closed()) {
    const lanes = h.app.document.querySelectorAll('.feed .steps.open').length;
    el.click();
    await h.until(() => h.app.document.querySelectorAll('.feed .steps.open').length > lanes, 'the lane opened');
  }
  return [...h.app.document.querySelectorAll('.feed .steps .st-text')].map((e) => Number(/step (\d+)/u.exec(e.textContent ?? '')?.[1]));
}
/** Walk activity older from the reader's place OFF the tail (at the tail the bound would cut the walked rows again):
 * each step scrolls near the top and waits for its request, until the server says no more. */
async function walkActivity(h: Awaited<ReturnType<typeof open>>, g: ReturnType<typeof gateway>) {
  const walks = () => g.reqs.filter((r) => r.method === 'hub_activity' && actWalk(r));
  for (let k = 0; k < 20 && (walks().length === 0 || walks().at(-1)!.events!.length === 200); k++) {
    const n = walks().length;
    await h.scrollTo(k % 2 ? 60 : 0);
    await h.until(() => walks().length > n, 'an older activity page asked');
  }
  return walks();
}
const range = (s: string, a: number, b: number) => Array.from({ length: b - a + 1 }, (_, i) => `${s}-${a + i}`);
const older = (r: Req) => Number(r.params.beforeSeq) > 0;
const actWalk = (r: Req) => !!r.params.before;

/** Walk the chat to its start: scroll to the top until the oldest row is shown (each step waits for its request). */
async function walkChat(h: Awaited<ReturnType<typeof open>>, first: string) {
  for (let k = 0; k < 20 && h.shown()[0] !== first; k++) {
    const top = h.shown()[0];
    await h.scrollTo(0);
    await h.until(() => h.shown()[0] !== top, 'the older page rendered above');
    await h.scrollTo(100_000 - 700); // the next scroll to the top is a new frame's decision
  }
}

test('at the tail, live pushes past 150 are cut to the newest 100, and the older walk shows every row back in order (#301)', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 120 } });
  const h = await open(context, g);
  try {
    assert.deepEqual(h.shown(), range('alpha', 21, 120), 'the first page');
    g.add('alpha', 40);
    await h.until(() => h.shown().includes('alpha-160'), 'the 40 pushes');
    assert.equal(h.shown().length, 140, 'at 140 nothing is cut');
    g.add('alpha', 11);
    await h.until(() => h.shown().includes('alpha-171'), 'the 11 pushes');
    assert.deepEqual(h.shown(), range('alpha', 72, 171), 'past 150: exactly the newest 100 by seq');
    assert.equal(h.app.document.querySelector('.to-tail'), null, 'still at the tail: no back-to-tail control');
    await walkChat(h, 'alpha-1');
    assert.equal(g.reqs.find(older)?.params.beforeSeq, 72, 'the walk starts at the cut');
    assert.deepEqual(h.shown(), range('alpha', 1, 171), 'walked to its start: every row, once, in order');
  } finally { await h.app.close(); }
});

test('a reader scrolled up is never cut; back at the tail the cut runs at once (#301)', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 100 } });
  const h = await open(context, g);
  try {
    await h.scrollTo(30_000);
    g.add('alpha', 80);
    await h.until(() => h.shown().includes('alpha-180'), 'the 80 pushes');
    assert.equal(h.shown().length, 180, 'reading history: the page grows as today (the named limit)');
    await h.scrollTo(100_000 - 700);
    await h.until(() => h.shown().length === 100, 'the cut at the return to the tail');
    assert.deepEqual(h.shown(), range('alpha', 81, 180), 'at the tail: cut to the newest 100');
  } finally { await h.app.close(); }
});

test('back after an absence with nothing pending: no walk, the page merged and cut at its own oldest seq; a push during the poll stays (#301, ruling 301-4)', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 100 } });
  const h = await open(context, g);
  try {
    g.add('alpha', 300, true);                 // an absence: 300 rows the page never saw
    g.hold(true);
    const polls = h.count('hub_log');
    await h.app.advance(10_000);               // the feed poll asks; its answer is held
    await h.until(() => h.count('hub_log') > polls, 'the poll asked');
    g.add('alpha', 1);                         // a push arrives while the poll is in flight (seq 401)
    await h.until(() => h.shown().includes('alpha-401'), 'the push');
    g.hold(false);
    await h.until(() => h.shown()[0] === 'alpha-301', 'the poll merged and cut');
    assert.deepEqual(h.shown(), range('alpha', 301, 401), "cut at the page's oldest seq (301); the push above it stays");
    assert.equal(h.count('hub_log', older), 0, 'no gap walk request was made');
    await walkChat(h, 'alpha-1');
    assert.deepEqual(h.shown(), range('alpha', 1, 401), 'the span behind the page is history: the older walk shows it all, in order');
  } finally { await h.app.close(); }
});

test('the return while an older page is in flight: the walk runs, and walked to its start the page holds all 600 rows in order (#301, ruling 301-5; validator note 51)', { timeout: 60000 }, async (context) => {
  // Red on e28c28e8 (validator's witness, receipt 20261214T204633Z-44b4dc6d: 'missing alpha-301..alpha-500').
  const g = gateway({ alpha: { messages: 300 } });
  const h = await open(context, g);
  try {
    g.hold(true, true);                        // older pages held; the poll answers
    await h.scrollTo(0);
    await h.until(() => h.count('hub_log', older) === 1, 'the older page below 201 asked');
    await h.scrollTo(100_000 - 700);           // back at the tail before it lands
    g.add('alpha', 300, true);                 // an absence: 301..600, the poll's page 501..600 says more lie behind
    const polls = h.count('hub_log', (r) => !older(r));
    await h.app.advance(10_000);
    await h.until(() => h.count('hub_log', (r) => !older(r)) > polls, 'the poll asked');
    await h.until(() => h.count('hub_log', older) > 1, 'with an older page in flight the gap walk runs');
    g.hold(false);
    await h.until(() => h.shown().includes('alpha-600'), 'the poll merged');
    await walkChat(h, 'alpha-1');
    assert.deepEqual(h.shown(), range('alpha', 1, 600), 'all 600 rows, once, in order');
  } finally { await h.app.close(); }
});

test('back after an absence with a post pending whose echo lies in the second page of the walk: the walk finds it and the line settles (#301, ruling 301-4 (a))', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 100 } });
  const h = await open(context, g);
  try {
    const prefs = (h.app.window as unknown as { __serverState: { prefs: { pendingPosts(s: string): unknown[]; setPendingPosts(s: string, v: unknown[]): void } } }).__serverState.prefs;
    // A post whose answer never came (#257), as the composer leaves it; its echo is row 150 of the absence.
    prefs.setPendingPosts('alpha', [{ id: 'post-1', text: 'hello', raw: 'hello', re: null, quote: null, atts: [], to: 'alice', state: 'waiting', written: true, quiet: false }]);
    g.add('alpha', 300, true, { 150: 'post-1' }); // the poll's page is 301..400; the walk's pages 201..300, then 101..200
    await h.app.advance(10_000);
    await h.until(() => h.count('hub_log', older) >= 2, 'the walk reads two pages behind the poll');
    await h.until(() => prefs.pendingPosts('alpha').length === 0, 'the echo found: the line settled');
    assert.ok(h.shown().length <= 101, `the ordinary cut followed (the newest 100, and the echo while it was pending): ${h.shown().length}`);
  } finally { await h.app.close(); }
});

test('activity: two more-behind answers while scrolled up keep the NEWER seam; at the tail the walk asks from its exact pair and recovers every row once, in order, on equal times; no read mark is sent (#301)', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 10, activity: 50, tie: 7 } });
  const h = await open(context, g);
  try {
    await h.until(() => h.count('hub_activity') > 0, 'the first activity page');
    await h.scrollTo(30_000);
    const reads = h.count('hub_read');
    for (const n of [700, 700]) {
      g.act('alpha', n);
      const asked = h.count('hub_activity');
      await h.app.advance(5000);
      await h.until(() => h.count('hub_activity') > asked, 'the activity poll asked');
    }
    const seam = g.logs.alpha!.at(-600)!;      // the second answer's oldest row
    await h.scrollTo(100_000 - 700);           // at the tail: the list is cut at the remembered seam
    await h.until(() => h.count('hub_activity') > 0, 'the tail reached');
    const walks = await walkActivity(h, g);
    assert.deepEqual(walks[0]!.params.before, { ts: seam.ts, id: seam.id }, 'the walk asks from the seam: its ts AND id');
    const all = g.logs.alpha!.map((e) => e.id);
    assert.deepEqual(await activityShown(h), all, 'the page renders every activity row once, in order (equal times ordered by id)');
    assert.equal(h.count('hub_read'), reads, 'a cut writes no read mark');
  } finally { await h.app.close(); }
});

test('a parked room with an activity seam is cut at it when left; the other room is untouched; back, both walks show every row once, in order (#301, note 18)', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 100, activity: 50 }, beta: { messages: 30 } });
  const h = await open(context, g);
  try {
    await h.until(() => h.count('hub_activity') > 0, 'the first activity page');
    await h.scrollTo(30_000);
    g.add('alpha', 80);
    g.act('alpha', 700);
    const asked = h.count('hub_activity');
    await h.app.advance(5000);
    await h.until(() => h.count('hub_activity') > asked && h.shown().includes('alpha-180'), 'the pushes and the more-behind activity answer');
    assert.equal(h.shown().length, 180, 'scrolled up: not cut');
    const press = (name: string) => [...h.app.document.querySelectorAll('.proj-row')].find((r) => r.textContent?.includes(name))!.querySelector<HTMLElement>('.proj-pick')!.click();
    press('beta');
    await h.until(() => !!h.shown()[0]?.startsWith('beta'), 'beta shown');
    assert.deepEqual(h.shown(), range('beta', 1, 30), 'the other room is its own');
    press('alpha');
    await h.until(() => !!h.shown()[0]?.startsWith('alpha'), 'alpha shown again');
    assert.deepEqual(h.shown(), range('alpha', 81, 180), 'parked bounded: entered at its tail with its first page');
    const seam = g.logs.alpha!.at(-600)!;
    const n = g.reqs.filter((r) => r.method === 'hub_activity' && actWalk(r)).length;
    await h.scrollTo(0);
    await h.until(() => g.reqs.filter((r) => r.method === 'hub_activity' && actWalk(r)).length > n, 'the older activity page asked');
    assert.deepEqual(g.reqs.filter((r) => r.method === 'hub_activity' && actWalk(r))[0]!.params.before, { ts: seam.ts, id: seam.id }, 'the park consumed the seam: the walk asks from it');
    await walkActivity(h, g);
    assert.deepEqual(await activityShown(h), g.logs.alpha!.map((e) => e.id), 'the page renders every activity row once, in order');
    await h.scrollTo(100_000 - 700);
    await walkChat(h, 'alpha-1');
    assert.deepEqual(h.shown(), range('alpha', 1, 180), 'the chat walked back whole');
  } finally { await h.app.close(); }
});

test('no cut while an older page is in flight; after it lands, the next arrival cuts (#301)', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 300 } });
  const h = await open(context, g);
  try {
    g.hold(true, true);
    await h.scrollTo(0);                       // the older walk asks for seq 101..200; its answer is held
    await h.until(() => h.count('hub_log', older) > 0, 'the older page asked');
    await h.scrollTo(100_000 - 700);           // the reader is back at the tail before it lands
    g.add('alpha', 60);                        // 160 rows at the tail, but a walk is in flight
    await h.until(() => h.shown().includes('alpha-360'), 'the pushes');
    assert.equal(h.shown().length, 160, 'not cut while the older page is in flight');
    g.hold(false);
    await h.until(() => h.shown()[0] === 'alpha-101', 'the older page lands whole');
    g.add('alpha', 1);
    await h.until(() => h.shown().includes('alpha-361'), 'the next push');
    await h.until(() => h.shown().length === 100 || h.shown().length === 261, 'the push merged');
    if (h.shown().length !== 100) { g.add('alpha', 1); await h.until(() => h.shown().length === 100, 'the cut at the next arrival after the walk is released'); }
    assert.equal(h.shown().length, 100, 'cut to the newest 100 once the walk had landed');
  } finally { await h.app.close(); }
});

test("an open ask whose row is cut stays in the dock (#301; the dock reads the ask book, not the feed)", { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 100 } });
  const asked = g.rooms.alpha![0]!;
  Object.assign(asked, { kind: 'ask', body: '@human [ask] Which border width?' });
  const ask = { seq: asked.seq, room: 'proj:alpha', ts: asked.ts, asker: 'alice', question: 'Which border width?', options: [{ key: 'A', label: 'Alpha' }, { key: 'B', label: 'Beta' }],
    recommend: 'A', issue: null, state: 'open', closed_seq: null, closed_at: null, answer_key: null, said: null, closing: null, delivery: null };
  Object.assign(g.rpc, { getCaps: () => ['asks'], hubAskList: async (s: string) => ({ asks: s === 'alpha' ? [ask] : [] }) });
  const h = await open(context, g);
  try {
    const docked = () => h.app.document.querySelector('.ask-dock')?.textContent ?? '';
    await h.until(() => docked().includes('Which border width?'), 'the open ask docked');
    g.add('alpha', 60);
    await h.until(() => h.shown().at(-1) === 'alpha-160', 'the pushes');
    await h.until(() => !h.shown().includes(asked.id), 'the cut');
    assert.ok(!h.shown().includes(asked.id), "the ask's own row was cut");
    assert.ok(docked().includes('Which border width?'), 'and the ask stays in the dock');
  } finally { await h.app.close(); }
});

for (const filtered of [false, true]) {
  test(`(U) back at the tail after an absence the page is what a fresh open of the room shows: the message ids in order, the read mark, which agents are marked unread, the feed rows' turn keys (one step before the rail), and the first unread message reached by the older walk${filtered ? ', with the reading filter on' : ''} (#301, rulings 301-5 (5a), note 80)`, { timeout: 60000 }, async (context) => {
    const g = gateway({ alpha: { messages: 100 } });
    const h = await open(context, g);
    const filter = async (x: Awaited<ReturnType<typeof open>>) => {
      const card = [...x.app.document.querySelectorAll<HTMLElement>('.roster [aria-label]')].find((c) => c.getAttribute('aria-label')?.startsWith('alice'))!;
      card.dispatchEvent(new x.app.window.MouseEvent('dblclick', { detail: 2, bubbles: true }));
      await x.until(() => !x.shown().some((id) => Number(id.split('-')[1]) % 2 === 0 && Number(id.split('-')[1]) % 25 !== 0), "only alice's thread");
    };
    type Prefs = { prefs: { seen(s: string): { seq: number } } };
    const mark = (x: Awaited<ReturnType<typeof open>>) => (x.app.window as unknown as { __serverState: Prefs }).__serverState.prefs.seen('alpha').seq;
    const read = (x: Awaited<ReturnType<typeof open>>) => ({
      ids: x.shown(),
      mark: mark(x),
      unread: [...x.app.document.querySelectorAll<HTMLElement>('.roster [aria-label]')].filter((c) => c.querySelector('.unread-dot')).map((c) => c.getAttribute('aria-label')!.split(' · ')[0]),
      turns: [...x.app.document.querySelectorAll<HTMLElement>('.feed [data-ask]')].map((e) => e.dataset.ask),
    });
    /** Walk older until the first message after `seq` is rendered (the first unread one, below the seam). */
    const reach = async (x: Awaited<ReturnType<typeof open>>, id: string) => { for (let k = 0; k < 10 && !x.shown().includes(id); k++) { const top = x.shown()[0]; await x.scrollTo(0); await x.until(() => x.shown()[0] !== top || x.shown().includes(id), 'the older page rendered above'); await x.scrollTo(60); } };
    try {
      if (filtered) await filter(h);
      // The read mark when the person left: the newest row then on screen at the tail, seq 100 (markSeen writes it
      // whenever the tail is written: Feed.writeTail -> onseen). The absence lies above it, and so does the seam (301).
      assert.equal(mark(h), 100, 'the mark the person left with');
      const storage = Object.fromEntries(Object.keys(h.app.window.localStorage).map((k) => [k, h.app.window.localStorage.getItem(k)!]));
      g.add('alpha', 300, true);
      const polls = h.count('hub_log'), readsBefore = h.count('hub_read');
      await h.app.advance(10_000);
      await h.until(() => h.count('hub_log') > polls && h.shown().some((id) => Number(id.split('-')[1]) > 300), 'the return merged');
      // The marks sent to the server during the return: only the newest row's, by markSeen. A cut that wrote one of
      // its own fails here (a LOCAL mark the cut wrote is overwritten by markSeen in the same step: by source, the ts
      // comparison in markSeen; the server's copy is what another device reads).
      const sent = g.reqs.filter((r) => r.method === 'hub_read').slice(readsBefore).map((r) => (r.params.r as Record<string, { seq?: number }>)['proj:alpha']?.seq);
      assert.ok(sent.length > 0 && sent.every((q) => q === 400), `marks sent during the return: ${JSON.stringify(sent)}`);
      // Back at the tail, the newest row (400) is on screen: markSeen moves the mark to it, as a fresh open does. The
      // cut writes none of its own: an impossible mark (validator note 77's mutant, 1,000,000) fails here.
      assert.equal(mark(h), 400, "the mark is the newest row's seq, the test's own number");
      const back = read(h);
      await reach(h, 'alpha-101');
      const walked = h.shown();
      await h.app.close(); // one realm at a time (the harness mocks the one clock): the fresh open follows it
      // A fresh open of the same room at that moment, from the storage as it stood BEFORE the return.
      const fresh = await open(context, g, { storage });
      try {
        await fresh.until(() => fresh.shown().some((id) => Number(id.split('-')[1]) > 300), 'the fresh open');
        if (filtered) await filter(fresh);
        assert.ok(back.ids.length > 0 && (filtered || back.turns.length > 0), 'rows (and, unfiltered, turns) to compare');
        assert.deepEqual(back, read(fresh), 'the same ids in order, the same read mark, the same agents marked unread, the same turn keys');
        await reach(fresh, 'alpha-101');
        assert.ok(walked.includes('alpha-101'), 'the first unread message (after the mark the person left with) is reached by the older walk');
        assert.deepEqual(walked, fresh.shown(), 'and walked there, both show the same ids in the same order');
      } finally { await fresh.app.close(); }
    } finally { await h.app.close(); }
  });
}

test('shown again, the room is read AT ONCE: feed, activity and roster requested before any timer moves, the newest row present when the feed answers (#301, ruling 301-6)', { timeout: 60000 }, async (context) => {
  // Mutant: the { now: true } option removed: no read until a timer advances (red).
  const g = gateway({ alpha: { messages: 100, activity: 10 } });
  const h = await open(context, g);
  try {
    await h.app.setProps({ visible: false });
    g.add('alpha', 5, true);                   // arrived while hidden
    const before = { log: h.count('hub_log'), act: h.count('hub_activity'), agents: h.count('hub_agents') };
    await h.app.setProps({ visible: true });   // no timer is advanced from here on
    await h.until(() => h.count('hub_log') > before.log && h.count('hub_activity') > before.act && h.count('hub_agents') > before.agents, 'the three reads requested on show');
    await h.until(() => h.shown().includes('alpha-105'), 'the newest row, from that first read');
  } finally { await h.app.close(); }
});

test('the first open of a room makes ONE feed read; a room switch and an older page start no new polls and no extra first reads (#301, ruling 301-6, note 65)', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 300 }, beta: { messages: 30 } });
  const h = await open(context, g);
  try {
    const feedReads = (s: string) => h.count('hub_log', (r) => r.session === s && !older(r));
    assert.equal(feedReads('alpha'), 1, 'the first open: one feed read');
    await h.scrollTo(0);
    await h.until(() => h.count('hub_log', older) === 1 && h.shown()[0] === 'alpha-101', 'an older page loaded');
    const press = (name: string) => [...h.app.document.querySelectorAll('.proj-row')].find((r) => r.textContent?.includes(name))!.querySelector<HTMLElement>('.proj-pick')!.click();
    press('beta');
    await h.until(() => !!h.shown()[0]?.startsWith('beta'), 'beta shown');
    // Read once the switch has settled (the room's first load answered), so an effect that re-ran on the older page or
    // the switch has had its frames: a poll restarted with an immediate tick shows here as a second read.
    assert.equal(feedReads('alpha'), 1, 'the older page started no new first read');
    assert.deepEqual([feedReads('beta'), h.count('hub_activity', (r) => r.session === 'beta' && !actWalk(r))], [1, 1], "the switch: the room's own first load alone");
  } finally { await h.app.close(); }
});

test('the set of live agents is a door of the follow: a change of it re-takes the tail; a roster answer that leaves it as it was, a reader off the tail: nothing (#301, ruling 301-10)', { timeout: 60000 }, async (context) => {
  // Mutant: the effect depending on the whole roster: the second step writes the tail too (red).
  const g = gateway({ alpha: { messages: 100 } });
  let state = 'idle', detail = 'a';
  let rosters = 0;
  Object.assign(g.rpc, { hubAgents: async () => (rosters++, { agents: [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state, detail, since: 0 }, { name: 'bob', window: 1, managed: true, agent: 'codex', state: 'idle', since: 0 }], labels: [] }) });
  const h = await open(context, g);
  try {
    const el = h.app.document.querySelector<HTMLElement>('.feed')!;
    let top = 0, writes = 0;
    Object.defineProperty(el, 'scrollHeight', { get: () => 100_000, configurable: true });
    Object.defineProperty(el, 'clientHeight', { get: () => 700, configurable: true });
    Object.defineProperty(el, 'clientWidth', { get: () => 900, configurable: true });
    Object.defineProperty(el, 'scrollTop', { get: () => top, set: (v: number) => { top = v; writes++; }, configurable: true });
    top = 100_000 - 700;
    el.dispatchEvent(new h.app.window.Event('scroll'));
    const roster = async () => { const n = rosters; await h.app.advance(5000); await h.until(() => rosters > n, 'the roster poll answered'); for (let i = 0; i < 3; i++) await h.app.flush(); };
    writes = 0; detail = 'b';
    await roster();
    assert.equal(writes, 0, 'a roster answer that changes no live state writes no tail');
    state = 'working';
    await roster();
    assert.ok(writes > 0, 'the live set changed while following: the tail is written');
    top = 30_000;                                  // the reader scrolls away into history
    el.dispatchEvent(new h.app.window.Event('scroll'));
    await h.until(() => !!h.app.document.querySelector('.to-tail'), 'the reader off the tail');
    writes = 0; state = 'idle';
    await roster();
    assert.equal(writes, 0, 'off the tail: the live set changing writes nothing');
  } finally { await h.app.close(); }
});

/** Board #306: jsdom lays nothing out, so the fixture's box grows by hand (a row per arrival, or a block laying out late)
 * and clamps scrollTop as a browser does. `writes` counts the PAGE's writes; `reader(top)` moves the position as a person
 * does, without a write; each scroll event is dispatched when the row says (a browser: a frame after the change). */
async function followBox(h: Awaited<ReturnType<typeof open>>, g: ReturnType<typeof gateway>) {
  const el = h.app.document.querySelector<HTMLElement>('.feed')!;
  const box = { height: 100_000, top: 0, writes: 0, client: 700 };
  Object.defineProperty(el, 'scrollHeight', { get: () => box.height, configurable: true });
  Object.defineProperty(el, 'clientHeight', { get: () => box.client, configurable: true });
  Object.defineProperty(el, 'clientWidth', { get: () => 900, configurable: true });
  Object.defineProperty(el, 'scrollTop', { get: () => box.top, set: (v: number) => { box.top = Math.max(0, Math.min(v, box.height - box.client)); box.writes++; }, configurable: true });
  const f = {
    box,
    tail: () => box.top === box.height - box.client,
    cue: () => !!h.app.document.querySelector('.to-tail'),
    scrollEvent: () => el.dispatchEvent(new h.app.window.Event('scroll')),
    reader: (top: number) => { box.top = top; },
    frames: async () => { for (let i = 0; i < 3; i++) await h.app.flush(); },
    /** One push from the gateway; `grow` px of row (0: the page's tail write moves nothing). */
    arrive: async (seq: number, grow = 300) => { box.writes = 0; g.add('alpha', 1); box.height += grow; await h.until(() => h.shown().includes(`alpha-${seq}`), `arrival ${seq} rendered`); },
  };
  box.top = box.height - box.client; f.scrollEvent();
  await h.until(() => !f.cue(), 'the reader at the tail');
  return f;
}

test('a page at its tail keeps following when the scroll event of its own tail jump comes after the page grew: the next arrival lands at the tail, no cue (#306)', { timeout: 60000 }, async (context) => {
  const g = gateway({ alpha: { messages: 100 } });
  const h = await open(context, g);
  try {
    const f = await followBox(h, g);
    // An arrival inside the window: its own jump is already scheduled when the late event is handled.
    await f.arrive(101);
    assert.ok(f.box.writes > 0 && f.tail(), 'the first arrival jumped to the tail');
    g.add('alpha', 1); f.box.height += 300;
    f.scrollEvent();
    await h.until(() => h.shown().includes('alpha-102') && f.tail(), 'the second arrival at the tail');
    f.scrollEvent();
    await f.frames();
    assert.ok(f.tail() && !f.cue(), 'an arrival in the window: at the tail, no cue');
    // A block laying out late (no arrival, no door of the follow) grows the page before the jump's event comes.
    await f.arrive(103);
    assert.ok(f.box.writes > 0 && f.tail(), 'the third arrival jumped to the tail');
    f.box.height += 153;
    f.scrollEvent();
    await f.frames();
    assert.ok(f.tail() && !f.cue(), 'the page that grew under its own jump is back at the tail, no cue');
    await f.arrive(104);
    await f.frames();
    assert.ok(f.tail(), 'the next arrival lands at the tail');
    assert.ok(!f.cue(), 'no back-to-tail cue');
  } finally { await h.app.close(); }
});

test('a reader who scrolls away in the window of the page\u2019s own tail jump is released and never pulled back, even with the re-take already due (#306)', { timeout: 60000 }, async (context) => {
  // Mutants: the echo without its position check (the first phase keeps following: red); the re-take without its
  // position check when it runs (the second phase writes the tail under the reader: red).
  const g = gateway({ alpha: { messages: 100 } });
  const h = await open(context, g);
  try {
    const f = await followBox(h, g);
    // The reader scrolls up between the tail write and its event; the page also grew.
    await f.arrive(101);
    const away = f.box.top - 3000;
    f.reader(away); f.box.height += 153;
    f.scrollEvent(); await f.frames();
    assert.ok(f.cue() && f.box.top === away, 'released by the gap, left where they are');
    await f.arrive(102); await f.frames();
    assert.ok(f.box.top === away && f.box.writes === 0, 'the next arrival does not pull them back');
    // Back at the tail; then the echo queues a re-take, and the reader moves before it runs (their event not yet in).
    f.reader(f.box.height - f.box.client); f.scrollEvent(); await f.frames();
    await f.arrive(103);
    f.box.height += 153; f.scrollEvent();
    const moved = f.box.top - 3000;
    f.box.writes = 0; f.reader(moved);
    await f.frames();
    assert.ok(f.box.top === moved && f.box.writes === 0, 'the due re-take finds the reader moved: no tail write');
    f.scrollEvent(); await f.frames();
    assert.ok(f.cue() && f.box.top === moved, 'their own event then releases the follow');
  } finally { await h.app.close(); }
});

test('the tail stamp: a no-op tail write arms nothing and keeps a pending one; the first event consumes it even when swallowed; a room switch clears it (#306)', { timeout: 60000 }, async (context) => {
  // Mutants: armed by every write (phase 1 keeps following: red); consumed only past the resize return (phase 3: red);
  // kept across a room switch (phase 4: red).
  const g = gateway({ alpha: { messages: 100 }, beta: { messages: 30 } });
  const h = await open(context, g);
  try {
    const f = await followBox(h, g);
    const atTail = async () => { f.reader(f.box.height - f.box.client); f.scrollEvent(); await f.frames(); assert.ok(!f.cue(), 'at the tail'); };
    // 1. A tail write that moves nothing arms nothing: away and back inside one event after growth is judged by the gap.
    await f.arrive(101, 0);
    const stood = f.box.top;
    f.reader(stood - 380); f.reader(stood); f.box.height += 153;
    f.scrollEvent(); await f.frames();
    assert.ok(f.cue(), 'no stamp to match: the gap decides, the follow is released');
    await atTail();
    // 2. A pending stamp survives a no-op write: the late echo still keeps the follow and re-takes the tail.
    await f.arrive(102);
    await f.arrive(103, 0);
    f.box.height += 153;
    f.scrollEvent(); await f.frames();
    assert.ok(f.tail() && !f.cue(), 'the pending stamp held through the no-op: back at the tail');
    f.scrollEvent(); await f.frames();
    // 3. The first event consumes the stamp although a pending resize swallows it.
    await f.arrive(104);
    const stamped = f.box.top;
    f.box.client = 600; f.scrollEvent(); await f.frames();
    f.box.client = 700;
    f.reader(stamped); f.box.height += 153;
    f.scrollEvent(); await f.frames();
    assert.ok(f.cue(), 'the swallowed event took the stamp: a later event at that position is judged by the gap');
    await atTail();
    // 4. A room switch clears it: beta's first event at alpha's stamped position is judged by the gap.
    await f.arrive(105);
    const press = (name: string) => [...h.app.document.querySelectorAll('.proj-row')].find((r) => r.textContent?.includes(name))!.querySelector<HTMLElement>('.proj-pick')!.click();
    press('beta');
    await h.until(() => !!h.shown()[0]?.startsWith('beta'), 'beta shown');
    await f.frames();
    f.box.height += 153; f.scrollEvent(); await f.frames();
    assert.ok(f.cue(), 'beta does not take alpha\u2019s tail write for its own');
  } finally { await h.app.close(); }
});
