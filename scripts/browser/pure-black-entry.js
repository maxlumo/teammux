// The seventh page test:browser opens (board #260): the REAL Hub (its Sidebar, its Feed, its composer) with the
// REAL stylesheet under dark + pure black (the cases switch the page to the other three styles), over a
// mocked transport (`core/ws.ts` is replaced at build time by pure-black.mjs's stand-in, as the mount harness
// replaces it). Beside it, one `.side-row.open` (the shared atom Settings and Agents wear).
import { mount } from 'svelte';
import Hub from '../../src/lib/hub/Hub.svelte';
import { testScopeContext } from '../../src/lib/test/server-scope-host.ts';
import '../../src/app.css';

document.documentElement.setAttribute('data-theme', 'dark');
document.documentElement.setAttribute('data-style', 'black');
localStorage.setItem('tmux_hub_project', 'alpha');
const project = (session) => ({ project: { id: session, name: session, session, path: `/${session}` }, live: true, slots: [] });
const transport = {
  projectList: async () => ({ projects: [project('alpha'), project('beta')] }),
  listSessionsWithPanes: async () => ({ panes: [] }),
  hubRooms: async () => ({ rooms: {}, states: {} }),
  hubUnread: async () => ({ rooms: {} }),
  hubRead: async () => ({ rooms: {} }),
  registryList: async () => ({ agents: [] }),
  teamsList: async () => ({ teams: [] }),
  hubAgents: async () => ({ agents: [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }] }),
  hubLog: async () => ({ messages: [], has_more: false }),
  hubActivity: async () => ({ events: [], has_more: false }),
  addTeamMessageListener: () => {}, removeTeamMessageListener: () => {},
  addAgentRenamedListener: () => {}, removeAgentRenamedListener: () => {},
  getCaps: () => [], onCaps: () => undefined,
};
globalThis.__pureBlackTransport = transport;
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
