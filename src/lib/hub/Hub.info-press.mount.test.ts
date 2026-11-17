// Board #125 (F3): on a touch screen the Hub's own ContextMenu, opened by a long-press on a sidebar
// project row (Sidebar's onmenu) or on a Roster agent card (Roster's oncontext), carries the row's
// hover card at its head, and the row's tap (select the project, address the agent) does not fire.
import assert from 'node:assert/strict';
import test from 'node:test';
import { compileMount } from '../test/mount.ts';
import { coarse, holdAndRelease, popupText } from '../test/press.ts';

const compiled = compileMount(new URL('./Hub.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true, hoverCard: true });
const counts = { todo: 0, doing: 0, review: 0, done: 0, total: 0 };

async function mountHub(context: test.TestContext) {
  const projects = ['fixture', 'other'].map((s) => ({ project: { id: s, name: s, session: s, path: `/w/${s}`, room: `proj:${s}` }, live: true, slots: [] }));
  const app = await (await compiled).mount(context, {
    props: { visible: true, mobile: false },
    setup: coarse((window) => {
      window.HTMLCanvasElement.prototype.getContext = (() => null) as never;
      window.localStorage.setItem('tmux_hub_sidebar', '1');
      window.localStorage.setItem('tmux_locale', 'en');
    }),
    modules: [{
      projectList: async () => ({ projects }), boardCounts: async () => ({ counts: { fixture: counts, other: counts } }), askCounts: async () => ({ counts: {} }),
      listSessionsWithPanes: async () => ({ panes: [] }), hubRooms: async () => ({ rooms: {}, states: {} }), hubUnread: async () => ({ rooms: {}, marks: {} }), hubRead: async () => ({ rooms: {} }),
      registryList: async () => ({ agents: [] }), teamsList: async () => ({ teams: [] }),
      hubLog: async () => ({ messages: [], has_more: false }), hubActivity: async () => ({ events: [], has_more: false }),
      addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined, addAgentRenamedListener: () => undefined, removeAgentRenamedListener: () => undefined,
      getCaps: () => [], onCaps: () => undefined,
      hubAgents: async () => ({ agents: [{ name: 'alice', window: 1, managed: true, agent: 'kiro', state: 'idle' }, { name: 'bob', window: 2, managed: true, agent: 'kiro', state: 'idle' }] }),
    }],
  });
  return app;
}

test('a long-pressed sidebar project row opens its menu headed by the card, and the project is not selected (#125)', { timeout: 60000 }, async (context) => {
  const app = await mountHub(context);
  try {
    for (let i = 0; i < 24 && app.document.querySelectorAll('.proj-row').length < 2; i++) await app.flush();
    const row = [...app.document.querySelectorAll('.proj-row')].find((r) => r.getAttribute('aria-label') === 'other')!;
    const wasOpen = row.classList.contains('open');
    const p = popupText(await holdAndRelease(app, row, row.querySelector('.proj-pick')!));
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(p.who, 'other');
    assert.match(p.info, /^path \/w\/other\b/u, 'the row\u2019s card: its path');
    assert.equal(p.solo, false); assert.ok(p.items > 0, 'its verbs under the card');
    assert.equal(wasOpen, false);
    assert.equal(row.classList.contains('open'), false, 'the row\u2019s tap (select the project) did not fire');
    // The control: the same tap, without a hold, selects it.
    app.document.body.dispatchEvent(new app.window.Event('pointerdown', { bubbles: true }));
    row.querySelector<HTMLElement>('.proj-pick')!.click();
    for (let i = 0; i < 6; i++) await app.flush();
    assert.equal([...app.document.querySelectorAll('.proj-row')].find((r) => r.getAttribute('aria-label') === 'other')!.classList.contains('open'), true, 'a plain tap selects');
  } finally { await app.close(); }
});

test('a long-pressed Roster agent card opens its menu headed by the card, and the agent is not addressed (#125)', { timeout: 60000 }, async (context) => {
  const app = await mountHub(context);
  try {
    const card = () => [...app.document.querySelectorAll<HTMLElement>('.agent-select')].find((b) => b.getAttribute('aria-label')?.startsWith('bob'));
    for (let i = 0; i < 24 && !card(); i++) await app.flush();
    assert.equal(card()!.getAttribute('aria-pressed'), 'false');
    const p = popupText(await holdAndRelease(app, card()!));
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(p.who, 'bob');
    assert.equal(p.info, 'state idle model kiro window fixture:2 path /w/fixture', 'the agent\u2019s card');
    assert.equal(p.solo, false); assert.ok(p.items > 0, 'its verbs under the card');
    assert.equal(card()!.getAttribute('aria-pressed'), 'false', 'the card\u2019s tap (address the agent) did not fire');
  } finally { await app.close(); }
});
