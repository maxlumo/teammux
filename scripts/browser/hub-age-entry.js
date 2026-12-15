// The page hub-age.mjs measures (board #301, on demand, NOT a test:browser case): the REAL Hub with the REAL
// stylesheet over a stand-in gateway that holds a GENERATED room in memory, in the shape of one day of the
// teammux project as the leader measured it on 12-14 (about 2,570 messages and 12,200 activity rows a day, six
// agents writing, the person a handful; bodies up to 16 KiB). Nothing is copied from a real room: every row is
// made here from a seed the run passes in the URL (`?seed=`), so two runs with one seed see the same room.
//
// The stand-in answers the reads the Hub makes as the gateway does (hub_rpc.rs: hub_log's newest page, its
// since_ts tail and before_seq walk; hub_activity's newest 600, since_ts tail and (ts, id) walk), each answer
// in a LATER task and as a fresh JSON copy, as a socket gives it. It counts every call by method with the
// bytes of its request and answer frames (JSON, before any E2E seal or WebSocket framing), and for every
// answer and push it records the time from the answer to the end of the next frame (rAF, then a task): the
// merge, the derivations and the render that answer caused.
import { mount } from 'svelte';
import Hub from '../../src/lib/hub/Hub.svelte';
import { testScopeContext } from '../../src/lib/test/server-scope-host.ts';
import '../../src/app.css';
import { props } from './hub-age-props.svelte.js';

const params = new URLSearchParams(location.search);
const seed = Number(params.get('seed')) >>> 0;
const HISTORY_DAYS = Number(params.get('days') ?? 2);
const PER_DAY = { messages: 2570, activity: 12200 };
const WRITERS = ['leader', 'builder', 'validator', 'reviewer', 'builder-2', 'validator-2'];

// mulberry32: a small seeded generator, so the room is the seed's and nothing is stored.
let state = seed || 1;
const rnd = () => { state = (state + 0x6d2b79f5) >>> 0; let t = state; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const pick = (xs) => xs[Math.floor(rnd() * xs.length)];
const between = (a, b) => Math.floor(a + rnd() * (b - a));
const WORDS = ('the a verify commit branch worktree note ruling gate suite isolated runner measured inferred not tested cited row case '
  + 'feed composer roster poll merge render frame tail anchor unread mark history window ask dock turn rail receipt delivery pane '
  + 'hook prompt context field kiro codex claude grok sha main origin review validator builder leader reviewer issue board '
  + 'figure control red green pass fail exit wall seconds bytes lines files diff patch test source contract mount browser').split(' ');
/** Prose of about `n` characters with the markdown the room carries: inline code, bold, issue refs, lists, a fence. */
function prose(n) {
  let out = '';
  while (out.length < n) {
    const r = rnd();
    if (r < 0.06 && n > 400) out += `\n\n\`\`\`\n${Array.from({ length: between(2, 8) }, () => `${pick(WORDS)} ${pick(WORDS)} --${pick(WORDS)} ${between(1, 9999)}`).join('\n')}\n\`\`\`\n\n`;
    else if (r < 0.14 && n > 200) out += `\n- **${pick(WORDS)}** ${Array.from({ length: between(5, 16) }, () => pick(WORDS)).join(' ')}.`;
    else if (r < 0.2) out += ` \`${pick(WORDS)}.${pick(['ts', 'rs', 'svelte', 'mjs'])}\``;
    else if (r < 0.23) out += ` #${between(1, 330)}`;
    else out += ` ${pick(WORDS)}`;
  }
  return out.slice(0, n).trim();
}
/** A message body's length: 72% short, 21% a paragraph, 6.3% a report, 0.7% a long note up to 16 KiB (mean about 490). */
const bodyLen = () => { const r = rnd(); return r < 0.72 ? between(60, 280) : r < 0.93 ? between(280, 1100) : r < 0.993 ? between(1100, 3800) : between(3800, 16384); };
const toolLen = () => { const r = rnd(); return r < 0.7 ? between(30, 200) : r < 0.95 ? between(200, 1500) : between(1500, 6000); };

const ROOM = 'proj:alpha';
const messages = []; // the room, oldest first; seq is the bus's gapless position
const activity = []; // the activity log, oldest first; id is the row id
const beta = Array.from({ length: 200 }, (_, i) => ({ seq: i + 1, id: `b${i + 1}`, ts: 0, from: pick(WRITERS), to: ['human'], body: `${prose(120)}${i === 199 ? ' beta-tail-marker' : ''}`, room: 'proj:beta', kind: 'msg' }));
let seqN = 0, actN = 0, lastTs = 0;
const stamp = (ts) => { lastTs = Math.max(ts, lastTs + 1); return lastTs; };
function makeMessage(ts) {
  // `?nohuman=1` (the trace's no-held-ask control, note 146): no person's message in the room, so no ask row.
  const human = rnd() < 0.003 && !params.has('nohuman');
  const from = human ? 'human' : pick(WRITERS);
  const to = human ? [pick(WRITERS)] : [pick([...WRITERS.filter((w) => w !== from), 'human'])];
  if (rnd() < 0.15) to.push(pick(WRITERS.filter((w) => w !== from && !to.includes(w))));
  const m = { seq: ++seqN, id: `m${seqN}`, ts: stamp(ts), from, to, body: `${to.map((t) => `@${t}`).join(' ')} ${prose(bodyLen())}`, room: ROOM, kind: 'msg' };
  messages.push(m);
  return m;
}
function makeEvent(ts) {
  const r = rnd();
  const window = pick(WRITERS);
  const e = { id: ++actN, ts: stamp(ts), window };
  if (r < 0.52) Object.assign(e, { kind: 'tool', tool: pick(['bash', 'read', 'edit', 'write', 'execute_bash', 'fs_read']), text: prose(toolLen()) });
  else if (r < 0.865) {
    const to = [...messages].reverse().slice(0, 40).find((m) => m.to.includes(window));
    Object.assign(e, { kind: 'prompt', via: to && rnd() < 0.6 ? 'app' : 'cli', text: to ? to.body.slice(0, 4000) : prose(bodyLen()) });
    if (e.via === 'app') e.deliveries = [{ id: actN, msg: to.id }];
  } else Object.assign(e, { kind: 'notif', text: prose(between(60, 200)) });
  activity.push(e);
  return e;
}
// History before the page opens: HISTORY_DAYS days, rows spread evenly, ending one second ago.
{
  const span = HISTORY_DAYS * 86_400_000, end = Date.now() - 1000, start = end - span;
  const nm = PER_DAY.messages * HISTORY_DAYS, na = PER_DAY.activity * HISTORY_DAYS;
  for (let i = 0, j = 0; i < nm || j < na;) {
    const tm = start + (i / nm) * span, ta = start + (j / na) * span;
    if (i < nm && (j >= na || tm <= ta)) { makeMessage(tm); i++; } else { makeEvent(ta); j++; }
  }
  beta.forEach((m, i) => { m.ts = end - (200 - i) * 60_000; });
}

// ── The counters ────────────────────────────────────────────────────────────
const enc = new TextEncoder();
const bytes = (v) => enc.encode(JSON.stringify(v)).length;
let calls = {};        // method -> { n, req, res }
let frames = {};       // method -> [ms from the answer (or push) to the end of the next frame]
let unknown = new Set();
let frameId = 0;
// What the page writes to its stored state (localStorage), by key: the writes and their bytes since the last reset.
let writes = {};
const setItem = Storage.prototype.setItem;
Storage.prototype.setItem = function (k, v) { const w = (writes[k] ??= { n: 0, bytes: 0 }); w.n++; w.bytes += String(v).length; return setItem.call(this, k, v); };
// Every long animation frame (over 50 ms, the browser's own threshold): its parts and each script's share, with the
// style and layout that script forced.
let loafs = [];
// Every layout read that took over 1 ms (the one that FORCED a layout: a clean read is microseconds), with its caller's
// stack, while `reads` is on; installed only with `?reads=1` (`hub-age --trace-reads`, ruling 301-11 (1)), so no other
// figure pays for the wrappers.
let reads = null;
if (params.has('reads')) {
  const slow = (api, t0) => { const ms = performance.now() - t0; if (reads && ms > 1) reads.push({ api, ms: +ms.toFixed(1), stack: (new Error().stack ?? '').split('\n').slice(2, 6).map((l) => l.trim()) }); };
  for (const [proto, names] of [[HTMLElement.prototype, ['offsetTop', 'offsetLeft', 'offsetHeight', 'offsetWidth']], [Element.prototype, ['clientHeight', 'clientWidth', 'scrollHeight', 'scrollWidth', 'scrollTop', 'scrollLeft']]]) {
    for (const name of names) {
      const d = Object.getOwnPropertyDescriptor(proto, name);
      Object.defineProperty(proto, name, { ...d, get() { const t0 = performance.now(); const v = d.get.call(this); slow(name, t0); return v; } });
    }
  }
  for (const name of ['getBoundingClientRect', 'getClientRects']) {
    const f = Element.prototype[name];
    Element.prototype[name] = function (...a) { const t0 = performance.now(); const v = f.apply(this, a); slow(name, t0); return v; };
  }
  const gcs = window.getComputedStyle;
  window.getComputedStyle = function (...a) { const st = gcs.apply(this, a); return new Proxy(st, { get(t, k) { const t0 = performance.now(); const v = Reflect.get(t, k); const out = typeof v === 'function' ? v.bind(t) : v; slow(`getComputedStyle.${String(k)}`, t0); return out; } }); };
}
new PerformanceObserver((list) => { for (const e of list.getEntries()) loafs.push({ start: Math.round(e.startTime), ms: Math.round(e.duration),
  render_start: Math.round(e.renderStart - e.startTime), style_layout_start: Math.round(e.styleAndLayoutStart - e.startTime),
  scripts: e.scripts.map((x) => ({ ms: Math.round(x.duration), forced_style_layout_ms: Math.round(x.forcedStyleAndLayoutDuration), invoker: x.invoker, fn: x.sourceFunctionName, at: x.sourceCharPosition })) }); })
  .observe({ type: 'long-animation-frame', buffered: true });
const afterFrame = (method, t0) => requestAnimationFrame(() => setTimeout(() => { (frames[method] ??= []).push(performance.now() - t0); }, 0));
const count = (method, params, result) => {
  const c = (calls[method] ??= { n: 0, req: 0, res: 0 });
  c.n++; c.req += bytes({ id: ++frameId, method, params }); c.res += bytes({ id: frameId, result });
};
/** One RPC: answered in a later task as a fresh copy, counted, its frame timed. */
const rpc = (method, params, answer) => new Promise((ok, no) => setTimeout(() => {
  let result;
  try { result = JSON.parse(JSON.stringify(answer())); } catch (e) { no(e); return; }
  count(method, params, result);
  const t0 = performance.now();
  window.__followLog?.push({ t: +t0.toFixed(1), ev: 'answer', method });
  ok(result);
  afterFrame(method, t0);
  // An activity answer that carries rows has its own record, so a batch's frame is not an empty poll's.
  if (method === 'hub_activity' && result.events?.length) afterFrame('hub_activity:rows', t0);
}, 0));

// ── The gateway's reads, as hub_rpc.rs answers them ─────────────────────────
const roomOf = (session) => (session === 'alpha' ? messages : session === 'beta' ? beta : []);
function hubLogAnswer(session, sinceTs, limit, beforeSeq) {
  // `?first=N` (the trace's matched cells): alpha's FIRST page holds N rows, so a cell can open at 99 and reach 150
  // with the same newest 100 rows as a cell that opens at 100 (validator's setup, #301 note 101).
  if (session === 'alpha' && !sinceTs && !(beforeSeq > 0) && params.has('first')) limit = Number(params.get('first'));
  const all = roomOf(session);
  const end = beforeSeq > 0 ? all.findIndex((m) => m.seq >= beforeSeq) : -1;
  const upTo = beforeSeq > 0 ? (end < 0 ? all.length : end) : all.length;
  let page = all.slice(Math.max(0, upTo - limit), upTo);
  const rawOldest = page[0];
  let hasMore = upTo - limit > 0;
  if (sinceTs > 0 && !(beforeSeq > 0)) { page = page.filter((m) => m.ts > sinceTs); hasMore = !!rawOldest && rawOldest.ts > sinceTs; }
  if (session === 'alpha') served.msg = Math.max(served.msg, ...page.map((m) => m.seq), 0);
  return { messages: page, has_more: hasMore, oldest_seq: rawOldest?.seq ?? 0 };
}
function hubActivityAnswer(session, sinceTs, limit, before) {
  if (session !== 'alpha') return { events: [], has_more: false, oldest: null, total: 0, first_ts: 0 };
  const lt = (e) => !before || e.ts < before.ts || (e.ts === before.ts && e.id < before.id);
  const match = activity.filter((e) => e.ts > sinceTs && lt(e));
  const events = match.slice(Math.max(0, match.length - limit));
  served.act = Math.max(served.act, ...events.map((e) => e.id), 0);
  return { events, has_more: match.length > limit, oldest: events[0] ? { ts: events[0].ts, id: events[0].id } : null, total: activity.length, first_ts: activity[0]?.ts ?? 0 };
}
const served = { act: 0, msg: 0 };
const readMarks = {};
const unreadOf = (key) => { const after = roomOf(key.replace(/^proj:/u, '')).filter((m) => m.seq > (readMarks[key]?.seq ?? 0) && m.from !== 'human'); return after.length ? { count: after.length, first_seq: after[0].seq, last_seq: after.at(-1).seq } : null; };
// Each writer's backend is fixed: a roster answer changes only when a state does (a turn edge), as the gateway's.
const KINDS = ['kiro', 'codex', 'claude', 'pi', 'codex', 'claude'];
const agentRows = () => WRITERS.map((name, window) => ({ name, window, managed: true, agent: KINDS[window], command: 'x', team: 'dev', state: busy.has(name) ? 'working' : 'idle', detail: '', since: busySince[name] ?? 0, input_mode: 'queue', wake: null }));
const busy = new Set(); const busySince = {};
const listeners = new Set();
const project = (session) => ({ project: { id: session, name: session, session, path: `/${session}` }, live: true, slots: [] });
const transport = {
  projectList: (inc) => rpc('project_list', { include_archived: inc }, () => ({ projects: [project('alpha'), project('beta')] })),
  listSessionsWithPanes: () => rpc('list_sessions_with_panes', {}, () => ({ sessions: [], panes: [] })),
  hubRooms: () => rpc('hub_rooms', {}, () => ({ rooms: { [ROOM]: messages.at(-1).ts, 'proj:beta': beta.at(-1).ts }, states: {} })),
  // The read mark as the gateway keeps it (#334): hub_read persists and ACKs it, hub_unread counts after it and
  // hands the persisted marks back. (The first runs answered no mark, so the page re-sent its read every 20 s.)
  hubUnread: (rooms) => rpc('hub_unread', { rooms }, () => ({ rooms: Object.fromEntries(Object.keys(rooms).map((k) => [k, unreadOf(k)]).filter(([, u]) => u)), marks: { ...readMarks } })),
  hubRead: (rooms) => rpc('hub_read', { rooms }, () => {
    for (const [k, v] of Object.entries(rooms)) { const m = roomOf(k.replace(/^proj:/u, '')).find((x) => x.seq === v.seq); if (m && (readMarks[k]?.seq ?? 0) < m.seq) readMarks[k] = { seq: m.seq, ts: m.ts }; }
    return { rooms: Object.fromEntries(Object.keys(rooms).filter((k) => readMarks[k]).map((k) => [k, readMarks[k]])) };
  }),
  registryList: () => rpc('registry_list', {}, () => ({ agents: [] })),
  teamsList: () => rpc('teams_list', {}, () => ({ teams: [] })),
  // `?nolabels=1` (a probe of one mechanism, never the default): the roster answer carries no `labels` list.
  hubAgents: (session) => rpc('hub_agents', { session }, () => ({ agents: session === 'alpha' ? agentRows() : [], ...(params.has('nolabels') ? {} : { labels: [] }) })),
  hubLog: (session, sinceTs = 0, limit = 100, beforeSeq = 0) => rpc('hub_log', beforeSeq > 0 ? { session, limit, before_seq: beforeSeq } : { session, since_ts: sinceTs, limit },
    () => hubLogAnswer(session, sinceTs, limit, beforeSeq)),
  hubActivity: (session, sinceTs = 0, opts = {}) => rpc('hub_activity', { session, since_ts: sinceTs, ...opts },
    () => hubActivityAnswer(session, sinceTs, Math.min(opts.limit ?? 600, 1000), opts.before ?? null)),
  hubAskList: (session, all = true) => rpc('hub_ask_list', { session, all }, () => ({ asks: [] })),
  addTeamMessageListener: (f) => listeners.add(f), removeTeamMessageListener: (f) => listeners.delete(f),
  addAgentRenamedListener: () => {}, removeAgentRenamedListener: () => {},
  getCaps: () => ['asks'], onCaps: () => undefined,
};
// An RPC name the Hub calls that the stand-in does not answer is recorded (and refused), so the report names it.
globalThis.__pureBlackTransport = new Proxy(transport, { get: (t, k) => (k in t ? t[k] : typeof k === 'string' && /^(hub|project|board|models|registry|teams|fs|list)[A-Z]/u.test(k) ? () => { unknown.add(k); return Promise.reject(new Error(`stand-in: no ${k}`)); } : undefined) });

/** A live push, as the gateway's team_message event: counted as a frame, its next frame timed. */
function push(m) {
  const copy = JSON.parse(JSON.stringify(m));
  count('push:team_message', null, copy);
  const t0 = performance.now();
  window.__followLog?.push({ t: +t0.toFixed(1), ev: 'push', id: copy.id });
  for (const f of listeners) f(copy);
  afterFrame('push:team_message', t0);
}

globalThis.__age = {
  seed, history: { messages: messages.length, activity: activity.length },
  /** Rows of the room so far, and their bytes (bodies and texts). */
  totals: () => ({ messages: messages.length, activity: activity.length, bodyBytes: messages.reduce((s, m) => s + m.body.length, 0), textBytes: activity.reduce((s, e) => s + e.text.length, 0) }),
  /** Live arrival: `nm` messages (each pushed) and `na` activity rows (each left for the 5 s poll), spread
   * evenly over `ms`. Resolves once every row is appended AND the activity poll has served the last one,
   * with the wall time it took (a page that lags makes this longer: that is a finding, printed). */
  arrive(nm, na, ms) {
    const t0 = performance.now();
    return new Promise((done) => {
      let i = 0, j = 0;
      const step = Math.max(10, ms / Math.max(1, nm + na) * 20);
      const due = (k, n) => (n ? Math.min(n, Math.ceil(((performance.now() - t0) / ms) * n)) : 0);
      const tick = () => {
        for (const um = due(0, nm); i < um; i++) { const m = makeMessage(Date.now()); busy.add(m.from); busySince[m.from] = Math.floor(Date.now() / 1000); push(m); }
        for (const ua = due(0, na); j < ua; j++) makeEvent(Date.now());
        if (i < nm || j < na) { setTimeout(tick, step); return; }
        const last = activity.at(-1)?.id ?? 0;
        const wait = () => (served.act >= last || !na ? done({ ms: Math.round(performance.now() - t0), messages: nm, activity: na }) : setTimeout(wait, 50));
        wait();
      };
      tick();
    });
  },
  /** The rest of a day by the POLL road, to bound the run: rows appended without a push, at most 550 activity rows
   * per activity poll (its page is 600) and the messages in step; resolves once the polls have served them all.
   * The page ends holding the same rows as by pushes; only the road differs. */
  age(nm, na) {
    const t0 = performance.now(), steps = Math.max(1, Math.ceil(na / 550));
    return new Promise((done) => {
      let k = 0;
      const next = () => {
        if (k === steps) { done({ ms: Math.round(performance.now() - t0), messages: nm, activity: na, steps }); return; }
        const m0 = Math.round((k / steps) * nm), m1 = Math.round(((k + 1) / steps) * nm), a0 = Math.round((k / steps) * na), a1 = Math.round(((k + 1) / steps) * na);
        for (let i = m0; i < m1; i++) makeMessage(Date.now());
        for (let j = a0; j < a1; j++) makeEvent(Date.now());
        k++;
        const lastM = messages.at(-1).seq, lastA = activity.at(-1).id;
        const wait = () => (served.msg >= lastM && served.act >= lastA ? next() : setTimeout(wait, 50));
        wait();
      };
      next();
    });
  },
  /** The RETURN pass (#301, ruling 301-5 (2)): the page hidden, `nm` messages and `na` activity rows arriving while it
   * is (no push reaches a hidden room's feed), then shown. Resolves with the time from shown to the end of the first
   * frame holding the newest message, the message rows held one second after that, and the requests made meanwhile. */
  async night(nm, na) {
    props.visible = false;
    await new Promise((r) => setTimeout(r, 0));
    for (let i = 0; i < nm; i++) makeMessage(Date.now());
    for (let j = 0; j < na; j++) makeEvent(Date.now());
    const newest = messages.at(-1).id;
    calls = {};
    const t0 = performance.now();
    props.visible = true;
    const ms = await new Promise((done) => { const f = () => (document.querySelector(`.feed [data-msg="${newest}"]`) ? setTimeout(() => done(performance.now() - t0), 0) : requestAnimationFrame(f)); requestAnimationFrame(f); });
    await new Promise((r) => setTimeout(r, 1000));
    return { shown_to_newest_ms: Math.round(ms), rows_after_1s: document.querySelectorAll('.feed .msg[data-msg]').length, requests: Object.fromEntries(Object.entries(calls).map(([k, v]) => [k, v.n])) };
  },
  idle: () => busy.clear(),
  /** Every writer working (the trace's control: a fresh page with the live states a day-old page has). */
  busyAll: () => { for (const w of WRITERS) { busy.add(w); busySince[w] ??= Math.floor(Date.now() / 1000); } return busy.size; },
  /** One turn edge with no message: the first writer's state flips (working <-> idle). */
  flip: () => { const w = WRITERS[0]; if (busy.has(w)) busy.delete(w); else { busy.add(w); busySince[w] = Math.floor(Date.now() / 1000); } return busy.has(w); },
  reset: () => { calls = {}; frames = {}; writes = {}; loafs = []; },
  writes: () => writes,
  readsOn: () => { reads = []; return true; },
  reads: () => { const r = reads ?? []; reads = null; return r; },
  loafs: () => loafs,
  /** The page's stored state now: each localStorage key's length in characters. */
  stored: () => Object.fromEntries(Object.keys(localStorage).map((k) => [k, localStorage.getItem(k).length])),
  calls: () => calls,
  frames: () => frames,
  unknown: () => [...unknown],
};

localStorage.setItem('tmux_hub_project', 'alpha');
const box = document.createElement('div');
box.style.cssText = 'position:fixed;inset:0;display:flex;flex-direction:column;';
document.body.append(box);
mount(Hub, { target: box, props, context: testScopeContext(globalThis.__pureBlackTransport) });
