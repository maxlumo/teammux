// The page test:browser opens (board #93, from validator's #90 fixture): the REAL AgentsPage with the
// REAL stylesheet, against a mocked RPC. Query switches: ?phone (the phone's Backends section),
// ?reduced (an 850 px desktop pane), ?stacked (650 px), ?fail-save (the save answers one failed and one
// unconfirmed running agent; without it, every agent applied). window.__calls records each RPC.
import { mount } from 'svelte';
import AgentsPage from '../../src/lib/hub/AgentsPage.svelte';
import { scopeContext } from '../../src/lib/app/server-context.ts';
import { createServerState } from '../../src/lib/app/server-state.ts';
import { BACKENDS_CHECK } from '../../src/lib/core/login-caps.ts';
import '../../src/app.css';

document.documentElement.setAttribute('data-theme', 'dark');
document.documentElement.style.setProperty('--sidebar-w', '240px');
document.documentElement.style.setProperty('--ui-zoom', '1');
const q = new URLSearchParams(location.search);
localStorage.setItem('tmux_agents_cat', 'backends');
const names = ['kiro', 'claude', 'codex', 'grok', 'omp', 'pi', 'kimi', 'dsh'];
const availability = (name) => ({ state: name === 'grok' ? 'unavailable' : name === 'pi' ? 'unknown' : 'available', reason: name === 'grok' ? 'not_found' : null, missing: [] });
let defs = names.map((name) => ({ name, backend: name, group: 'default', model: '', effort: '', system: '', skills: '[]', mcp: '[]', input_mode: 'queue', availability: availability(name) }));
defs.push({ ...defs[0], name: 'pentester', backend: 'pi', group: 'custom' });
const unapplied = [
  { project: '/work/teammux', window: 'grok-1', kind: 'failed', error: 'permission denied' },
  { project: '/work/other', window: 'grok-2', kind: 'unknown', error: 'its recipe is not readable' },
];
window.__calls = [];
const api = {
  registryList: async () => ({ agents: defs }),
  registrySave: async (value) => {
    window.__calls.push(['save', value]);
    defs = defs.map((d) => (d.name === value.name ? { ...d, ...value } : d));
    return { ok: true, unapplied: q.has('fail-save') ? unapplied : [] };
  },
  registryDelete: async () => ({ ok: true }),
  teamsList: async () => ({ teams: [] }), skillsList: async () => ({ skills: [] }), mcpList: async () => ({ mcp: [] }), modelsList: async () => ({ models: [] }),
  globalPromptGet: async () => ({ text: '', path: '/config/AGENTS.md', max_bytes: 100000 }),
  backendsCheck: async (arg) => {
    window.__calls.push(['check', arg]);
    return { backends: names.map((name) => ({ name, program: name, installed: { state: name === 'grok' ? 'missing' : 'present', path: `/managed/bin/${name}`, version: '1.5.0' }, set_up: { state: 'present', basis: 'config', via: 'native settings' }, answers: { state: 'unknown', reason: 'test_only' } })), baseline: { state: 'present' } };
  },
};
// Every RPC answers in a LATER task, as one over the WebSocket does. Answered in the same microtask
// chain, the wide page froze after a save in about 1 run in 3 under load (#93 round 3, measured:
// Runtime.evaluate went unanswered), which no real connection can produce.
for (const [name, call] of Object.entries(api)) api[name] = (...args) => new Promise((r) => setTimeout(r, 0)).then(() => call(...args));
const connection = { getCaps: () => [BACKENDS_CHECK], onCaps: () => () => {} };
const runtime = { id: 'fixture93', api, connection, alive: () => true, onDetach: () => () => {} };
const state = createServerState(localStorage);
state.backends.set(names.map((name) => ({ name, icon: `/assets/${name}.svg`, color: `--backend-${name}`, efforts: ['low', 'high'], input_modes: true, default_input_mode: 'queue' })));
if (q.has('reduced')) document.body.style.width = '850px';
if (q.has('stacked')) document.body.style.width = '650px';
mount(AgentsPage, { target: document.body, props: { visible: true, section: q.has('phone') ? 'backends' : null }, context: scopeContext({ runtime, state }) });
