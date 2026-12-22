import assert from 'node:assert/strict';
import test from 'node:test';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';

let compilation: ReturnType<typeof compileMount> | undefined;
const compiledHub = () => compilation ??= compileMount(new URL('./Hub.svelte', import.meta.url), [
  new URL('../core/ws.ts', import.meta.url),
], { serverScope: true });

async function mountTeam(context: TestContext, rpc: Record<string, unknown>) {
  const app = await (await compiledHub()).mount(context, { props: { visible: true }, setup(window) { window.Element.prototype.getAnimations = () => []; }, modules: [{
    listSessionsWithPanes: async () => ({ panes: [] }),
    hubRooms: async () => ({ rooms: {}, states: {} }),
    hubUnread: async () => ({ rooms: {} }),
    hubRead: async () => ({ rooms: {} }),
    registryList: async () => ({ agents: [] }),
    teamsList: async () => ({ teams: [] }),
    hubLog: async () => ({ messages: [], has_more: false }),
    hubActivity: async () => ({ events: [], has_more: false }),
    addTeamMessageListener: () => undefined,
    removeTeamMessageListener: () => undefined,
    addAgentRenamedListener: () => undefined,
    removeAgentRenamedListener: () => undefined,
    getCaps: () => [],
    onCaps: () => undefined,
    projectList: async () => ({ projects: [{ project: { id: 'fixture', name: 'Fixture', session: 'fixture', path: '/fixture' }, live: true, slots: [] }] }),
    ...rpc,
  }] });
  const choose = (label: string) => [...app.document.querySelectorAll<HTMLButtonElement>('.ctx button')].find((b) => b.textContent?.trim() === label)!.click();
  return { ...app, choose };
}

// Board #313: "Start stopped (n)" with nobody running asked for n agents and started only the members.
test('Start stopped on a team with nobody running starts every agent it counts, or names it (#313)', { timeout: 60000 }, async (context) => {
  const perAgent: string[] = [];
  let answer: () => Promise<unknown> = async () => ({ team: 'squad', restarted: ['dev'], stopped: [], spawned: [], errors: [{ name: 'qa', error: 'no' }] });
  const names = ['dev', 'qa', 'dev-2', 'helper'];
  const app = await mountTeam(context, {
    projectList: async () => ({ projects: [{
      project: { id: 'fixture', name: 'Fixture', session: 'fixture', path: '/fixture' }, live: true,
      slots: names.map((window_name) => ({ window_name, kind: 'agent', command: 'kiro' })),
    }] }),
    hubAgents: async () => ({ agents: [{ name: 'solo', window: 2, managed: true, agent: 'codex', state: 'idle' }], stopped_teams: Object.fromEntries(names.map((n) => [n, 'squad'])) }),
    hubAgentRestart: async (_s: string, name: string) => { perAgent.push(name); if (name === 'helper') throw new Error('no'); return {}; },
    hubTeamRestart: async () => answer(),
  });
  const label = () => app.document.querySelector<HTMLButtonElement>('.roster-cluster.team.off[data-team="squad"] .team-label');
  const start = async () => {
    for (let i = 0; i < 30 && (!label() || label()!.disabled); i++) await app.flush();
    label()!.click();
    await app.flush();
    app.choose('Start stopped (4)');
    for (let i = 0; i < 30 && (i < 3 || label()!.disabled); i++) await app.flush();
    return app.document.body.textContent!;
  };
  try {
    assert.match(await start(), /Resume failed for: qa, helper(?! \()/, 'the ones that failed are named: the restart\'s and the start\'s, with no reason of the whole');
    assert.deepEqual(perAgent.sort(), ['dev-2', 'helper'], 'the fork and the joiner are started; what the restart answered for is not run again');
    perAgent.length = 0;
    // The definition was deleted: its forks and joiners are still counted, and no retry can start them (board #318).
    answer = async () => { throw new Error("no team named 'squad'"); };
    assert.match(await start(), /Resume failed for: dev, qa, dev-2, helper \(no team named 'squad'\)/, 'a restart that failed whole names everyone, and the server\'s reason');
    assert.deepEqual(perAgent, []);
  } finally { await app.close(); }
});

// Leader's ruling on note 2: an idle team's restart runs at once, with no dialog; when the call itself failed, nothing was said.
test('Restart team names everyone and the reason when the restart call itself fails (#313, #318)', { timeout: 60000 }, async (context) => {
  const app = await mountTeam(context, {
    hubAgents: async () => ({ agents: ['lead', 'dev'].map((name, window) => ({ name, window, managed: true, agent: 'kiro', state: 'idle', team: 'squad' })), stopped_teams: {} }),
    hubTeamRestart: async () => { throw new Error('project already has 16 agents (cap 16)'); },
  });
  try {
    const label = () => app.document.querySelector<HTMLButtonElement>('.roster-cluster[data-team="squad"] .team-label');
    for (let i = 0; i < 30 && !label(); i++) await app.flush();
    label()!.dispatchEvent(new app.window.MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }));
    await app.flush();
    app.choose('Restart team (2)');
    for (let i = 0; i < 10; i++) await app.flush();
    assert.match(app.document.body.textContent!, /Restart failed for: lead, dev \(project already has 16 agents \(cap 16\)\)/);
  } finally { await app.close(); }
});
