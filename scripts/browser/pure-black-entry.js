// The seventh page test:browser opens (board #260): the REAL Hub (its Sidebar, its Feed, its composer) with the
// REAL stylesheet under dark + pure black (the cases switch the page to the other three styles), over a
// mocked transport (`core/ws.ts` is replaced at build time by pure-black.mjs's stand-in, as the mount harness
// replaces it). Beside it, one `.side-row.open` (the shared atom Settings and Agents wear). Room alpha holds two
// open asks and then 50 later lines (board #259: the ask dock's cases, ask-dock.mjs, read this same page);
// `window.__askFix` closes an ask and pushes a message as the gateway would.
import { mount } from 'svelte';
import Hub from '../../src/lib/hub/Hub.svelte';
import { testScopeContext } from '../../src/lib/test/server-scope-host.ts';
import { setLocale } from '../../src/lib/core/i18n.svelte.ts';
import '../../src/app.css';
// Board #296: ?dash=1 is the Dashboard's page on this bundle (dash-wakes-entry.js), so it needs no build of its own.
import { mountDash } from './dash-wakes-entry.js';

document.documentElement.setAttribute('data-theme', 'dark');
document.documentElement.setAttribute('data-style', 'black');
localStorage.setItem('tmux_hub_project', 'alpha');
const T0 = 1800000000000;
const ask = (seq, asker, question) => ({ seq, room: 'proj:alpha', ts: T0 + seq * 1000, asker, question, options: [{ key: 'A', label: '1px' }, { key: 'B', label: '2px' }],
  recommend: 'A', issue: null, state: 'open', closed_seq: null, closed_at: null, answer_key: null, said: null, closing: null, delivery: null });
const asks = new Map([[2, ask(2, 'alice', 'Which border width should the drawer edge use?')], [3, ask(3, 'bob', 'Ship the dock today or after the owner look?')]]);
const line = (seq, from, body, kind = 'msg') => ({ seq, id: `m${seq}`, ts: T0 + seq * 1000, from, to: ['human'], body, room: 'proj:alpha', kind });
const messages = [line(2, 'alice', '@human [ask] Which border width should the drawer edge use?', 'ask'), line(3, 'bob', '@human [ask] Ship the dock today or after the owner look?', 'ask'),
  ...Array.from({ length: 50 }, (_, i) => line(10 + i, i % 2 ? 'bob' : 'alice', `@human progress line ${i + 1}: built and checked another piece of the work`))];
const listeners = new Set();
let closes = 0; // every answer, skip or dismissal the page asked for (#259: a press that lands on one is counted)
const closed = []; // #298: WHICH door closed WHICH ask, in order (ruling 298-2 (4): the judge names the act)
const close = (seq, patch) => { asks.set(seq, { ...asks.get(seq), ...patch, closed_at: T0 + 90000, delivery: 'found' }); return { applied: true, ask: asks.get(seq) }; };
const push = (m) => { messages.push(m); for (const f of listeners) f(m); };
globalThis.__askFix = {
  closes: () => closes,
  closed: () => closed.map((c) => `${c.door}:${c.seq}`),
  locale: (l) => (setLocale(l), true), // #298's frames in both languages, on the one load
  withdrawAll: () => { for (const [seq, a] of asks) if (a.state === 'open') globalThis.__askFix.withdraw(seq); },
  withdraw: (seq) => { close(seq, { state: 'withdrawn', said: 'withdrawn: moot' }); push({ ...line(900 + seq, asks.get(seq).asker, 'withdrawn'), id: `ask:${seq}:close` }); },
  arrive: (seq, asker, question) => { asks.set(seq, ask(seq, asker, question)); push(line(seq, asker, `@human [ask] ${question}`, 'ask')); },
};
const project = (session) => ({ project: { id: session, name: session, session, path: `/${session}` }, live: true, slots: [] });
const transport = {
  projectList: async () => ({ projects: [project('alpha'), project('beta')] }),
  listSessionsWithPanes: async () => ({ panes: [] }),
  hubRooms: async () => ({ rooms: {}, states: {} }),
  hubUnread: async () => ({ rooms: {} }),
  hubRead: async () => ({ rooms: {} }),
  registryList: async () => ({ agents: [] }),
  teamsList: async () => ({ teams: [] }),
  hubAgents: async () => ({ agents: [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }, { name: 'bob', window: 1, managed: true, agent: 'codex', state: 'idle' }] }),
  hubLog: async (session) => ({ messages: session === 'alpha' ? [...messages] : [], has_more: false }),
  hubAskList: async (session, all = true) => ({ asks: session === 'alpha' ? [...asks.values()].filter((a) => all || a.state === 'open') : [] }),
  hubAskAnswer: async (_s, seq, option) => (closes++, closed.push({ door: 'answer', seq }), close(seq, { state: 'answered', answer_key: option ?? null, said: option ?? '' })),
  hubAskDismiss: async (_s, seq) => (closes++, closed.push({ door: 'dismiss', seq }), close(seq, { state: 'dismissed', said: 'dismissed: no' })),
  hubAskSkip: async (_s, seq) => (closes++, closed.push({ door: 'skip', seq }), close(seq, { state: 'skipped', said: 'skipped: no answer needed' })),
  hubActivity: async () => ({ events: [], has_more: false }),
  addTeamMessageListener: (f) => listeners.add(f), removeTeamMessageListener: (f) => listeners.delete(f),
  addAgentRenamedListener: () => {}, removeAgentRenamedListener: () => {},
  getCaps: () => ['asks'], onCaps: () => undefined,
};
globalThis.__pureBlackTransport = transport;
if (new URLSearchParams(location.search).has('dash')) mountDash();
else {
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;inset:0;display:flex;flex-direction:column;';
  document.body.append(box);
  const open = document.createElement('button');
  open.className = 'side-row open';
  open.id = 'open-row';
  open.textContent = 'open';
  open.style.cssText = 'position:fixed;left:0;bottom:0;width:120px;z-index:-1;';
  document.body.append(open);
  mount(Hub, { target: box, props: { visible: true, mobile: innerWidth < 760 }, context: testScopeContext(transport) });
}
