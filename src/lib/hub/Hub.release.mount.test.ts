import assert from 'node:assert/strict';
import test from 'node:test';
import { compileMount } from '../test/mount.ts';

// Board #220: a held agent's card menu offers Release (CLI/UI parity with
// `tmm agent release`), through the one ContextMenu; an agent that is not
// held offers none, and neither does one still waiting for its own
// evidence (`restore_confirming`, ruling 220-4 (4)). Choosing it sends
// hub_agent_release for that agent.
let compilation: ReturnType<typeof compileMount> | undefined;
const compiledHub = () => compilation ??= compileMount(new URL('./Hub.svelte', import.meta.url), [
  new URL('../core/ws.ts', import.meta.url),
], { serverScope: true });

test('a held agent card offers Release, a free or still-confirming one does not, and Release asks the server for that agent (#220)', { timeout: 60000 }, async (context) => {
  const fixture = await compiledHub();
  const released: [string, string][] = [];
  const app = await fixture.mount(context, {
    props: { visible: true },
    modules: [{
      projectList: async () => ({ projects: [{ project: { id: 'fixture', name: 'Fixture', session: 'fixture', path: '/fixture' }, live: true, slots: [] }] }),
      listSessionsWithPanes: async () => ({ panes: [] }),
      hubRooms: async () => ({ rooms: {}, states: {} }),
      hubUnread: async () => ({ rooms: {} }),
      hubRead: async () => ({ rooms: {} }),
      registryList: async () => ({ agents: [] }),
      teamsList: async () => ({ teams: [] }),
      hubAgents: async () => ({ agents: [
        { name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' },
        { name: 'bob', window: 1, managed: true, agent: 'pi', state: 'idle', detail: 'restore_not_ready' },
        { name: 'carol', window: 2, managed: true, agent: 'pi', state: 'idle', detail: 'restore_confirming' },
      ] }),
      hubLog: async () => ({ messages: [], has_more: false }),
      hubActivity: async () => ({ events: [], has_more: false }),
      hubAgentRelease: async (session: string, agent: string) => { released.push([session, agent]); return { released: [agent], refused: [] }; },
      addTeamMessageListener: () => undefined,
      removeTeamMessageListener: () => undefined,
      addAgentRenamedListener: () => undefined,
      removeAgentRenamedListener: () => undefined,
      getCaps: () => ['board_dispatch', 'spawn_join', 'agent_team'],
      onCaps: () => undefined,
    }],
  });
  try {
    for (let i = 0; i < 10 && app.document.querySelectorAll('.acard:not(.add)').length < 3; i++) await app.flush();
    const items = async (name: string) => {
      app.document.querySelector<HTMLElement>(`.acard[data-agent="${name}"] .agent-select`)!
        .dispatchEvent(new app.window.MouseEvent('contextmenu', { bubbles: true }));
      await app.flush();
      return [...app.document.querySelectorAll<HTMLButtonElement>('[role=menu] .menu-item')];
    };
    const close = async () => { app.document.dispatchEvent(new app.window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await app.flush(); };
    assert.ok(!(await items('alice')).some((b) => b.textContent!.trim() === 'Release'), 'not held: no Release');
    await close();
    assert.ok(!(await items('carol')).some((b) => b.textContent!.trim() === 'Release'), 'waiting for its own evidence: no Release');
    await close();
    const release = (await items('bob')).find((b) => b.textContent!.trim() === 'Release');
    assert.ok(release, 'held by a restore: Release is offered');
    release!.click();
    await app.flush();
    assert.deepEqual(released, [['fixture', 'bob']]);
  } finally {
    await app.close();
  }
});
