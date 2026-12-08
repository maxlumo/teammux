import assert from 'node:assert/strict';
import test from 'node:test';
import { compileMount } from '../test/mount.ts';

// Board #211 (ruling 211-4 (a)): with NO tmux server the pane listing fails ("no server running"),
// and it rejected the Hub's whole list read, so the declared projects vanished from the sidebar
// (measured on the rig: an empty list at 390 and 1280). The declaration is the truth (tenet 7):
// the rows stay, not live.
const compiled = compileMount(new URL('./Hub.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });

const rpc = (panes: () => Promise<unknown>) => ({
  projectList: async () => ({ projects: ['alpha', 'beta'].map((session) => ({ project: { id: session, name: session, session, path: `/${session}` }, live: false, slots: [] })) }),
  listSessionsWithPanes: panes,
  hubRooms: async () => ({ rooms: {}, states: {} }),
  hubUnread: async () => ({ rooms: {} }),
  hubRead: async () => ({ rooms: {} }),
  registryList: async () => ({ agents: [] }),
  teamsList: async () => ({ teams: [] }),
  hubAgents: async () => ({ agents: [] }),
  hubLog: async () => ({ messages: [], has_more: false }),
  hubActivity: async () => ({ events: [], has_more: false }),
  addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
  addAgentRenamedListener: () => undefined, removeAgentRenamedListener: () => undefined,
  getCaps: () => ['board_dispatch'], onCaps: () => undefined,
});

// Ruling 211-20: the client matches no tmux text. The gateway answers a server tmux confirms
// absent as an EMPTY listing (`rpc::absent_is_empty`, by `tmux::session_confirmed_absent`), and the
// declared rows are listed, not live; any other failure of the listing is an error and the list
// read fails visibly, exactly as on main.
test('with no tmux server the gateway\u2019s empty pane listing keeps the declared project rows, not live (#211)', async (context) => {
  const app = await (await compiled).mount(context, {
    props: { visible: true },
    setup(window) { window.Element.prototype.getAnimations = () => []; },
    modules: [rpc(async () => ({ sessions: [], panes: [] }))],
  });
  try {
    for (let i = 0; i < 10; i++) await app.flush();
    const rows = [...app.document.querySelectorAll('.side-row')].map((r) => r.textContent ?? '');
    assert.ok(rows.some((r) => r.includes('alpha')) && rows.some((r) => r.includes('beta')), `the lost projects are listed: ${JSON.stringify(rows)}`);
  } finally { await app.close(); }
});

test('any other failure of the pane listing fails the list read, as on main (#211, ruling 211-20)', async (context) => {
  const app = await (await compiled).mount(context, {
    props: { visible: true },
    setup(window) { window.Element.prototype.getAnimations = () => []; },
    modules: [rpc(async () => { throw new Error('tmux error: error connecting to /tmp/tmux-1000/default (Permission denied)'); })],
  });
  try {
    for (let i = 0; i < 10; i++) await app.flush();
    const rows = [...app.document.querySelectorAll('.side-row')].map((r) => r.textContent ?? '');
    assert.ok(!rows.some((r) => r.includes('alpha')), `the read failed; nothing is guessed from it: ${JSON.stringify(rows)}`);
  } finally { await app.close(); }
});
