import assert from 'node:assert/strict';
import test from 'node:test';
import { groupActions, groupScope, runGroup, startStoppedTeam } from './group-actions.ts';

type Agent = { name: string; managed: boolean; team: string | null; joined?: boolean; restarts_with_team?: boolean; state: string };
const agents: Agent[] = [
  { name: 'lead', managed: true, team: 'squad', state: 'running' },
  { name: 'dev', managed: true, team: 'squad/sub', state: 'idle' },
  { name: 'solo', managed: true, team: null, state: 'waiting' },
  { name: 'other', managed: true, team: 'ops', state: 'idle' },
  { name: 'shell', managed: false, team: null, state: 'shell' },
];
const stopped = ['qa', 'loner', 'ops2'];
const stoppedTeams = { qa: 'squad/sub', ops2: 'ops' };
const verbs = (target: string, a = agents, s = stopped) =>
  groupActions(groupScope(target, a, s, stoppedTeams)).map((x) => `${x.verb}:${x.names.join(',')}:${x.confirm ? 'ask' : 'go'}`);

test('All covers every managed agent and every stopped identity (#258)', () => {
  assert.deepEqual(verbs('all'), [
    'interrupt:lead,solo:go',
    'restart:lead,dev,solo,other:ask',
    'start:qa,loner,ops2:go',
    'stop:lead,dev,solo,other:ask',
  ]);
});

test('a team covers only its members, nested sub-teams included, stopped ones by their recipe team', () => {
  assert.deepEqual(verbs('team:squad'), [
    'interrupt:lead:go',
    'restart:lead,dev:ask',
    'start:qa:go',
    'stop:lead,dev:ask',
    'remove:lead,dev,qa:ask',
  ]);
  assert.deepEqual(verbs('team:ops'), ['restart:other:go', 'start:ops2:go', 'stop:other:ask', 'remove:other,ops2:ask']);
});

// Board #382 (orchestrator's ruling): an agent that JOINED a team at runtime
// is in the team, so a team stop stops it; a team restart aligns the team
// with its definition, which does not list it, so the restart leaves it.
test('a team stop includes a joined agent; a team restart leaves it as it is (#382)', () => {
  const joined = [...agents, { name: 'helper', managed: true, team: 'squad', joined: true, state: 'running' }];
  assert.deepEqual(verbs('team:squad', joined), [
    'interrupt:lead,helper:go',
    'restart:lead,dev:ask',
    'start:qa:go',
    'stop:lead,dev,helper:ask',
    'remove:lead,dev,helper,qa:ask',
  ]);
  const onlyHelperBusy = joined.map((a) => ({ ...a, state: a.name === 'helper' ? 'running' : 'idle' }));
  assert.ok(verbs('team:squad', onlyHelperBusy).includes('restart:lead,dev:go'), 'a busy joiner is not a reason to ask: the restart does not touch it');
  assert.deepEqual(verbs('team:squad', [{ name: 'helper', managed: true, team: 'squad', joined: true, state: 'idle' }], []), ['stop:helper:ask', 'remove:helper:ask'],
    'only joiners running: nothing to restart');
  assert.ok(verbs('all', joined).includes('restart:lead,dev,solo,other,helper:ask'), 'All is not a team: it restarts everyone');
});

// Board #311 (owner 2026-12-22): a fork of a member runs that member's definition, so the team's restart restarts it
// too; the count and the ask-first read the server's own decision (`restarts_with_team`).
test('a team restart counts a running fork of a member it defines, and asks when that fork is busy (#311)', () => {
  const fork = { name: 'dev-2', managed: true, team: 'squad', joined: true, restarts_with_team: true, state: 'running' };
  const helper = { name: 'helper', managed: true, team: 'squad', joined: true, restarts_with_team: false, state: 'running' };
  const idle = agents.map((a) => ({ ...a, state: 'idle' }));
  assert.ok(verbs('team:squad', [...idle, fork, helper]).includes('restart:lead,dev,dev-2:ask'), 'the fork is counted, and its open turn asks');
  assert.ok(verbs('team:squad', [...idle, { ...fork, state: 'idle' }, helper]).includes('restart:lead,dev,dev-2:go'), 'the busy joiner alone does not ask');
  assert.ok(verbs('team:squad', [...idle, { ...fork, restarts_with_team: undefined }]).includes('restart:lead,dev:go'), 'an older server does not restart it, and does not say it does');
});

test('a restart asks only when it would cut a turn; a stop always asks', () => {
  const idle = agents.map((a) => ({ ...a, state: 'idle' }));
  assert.deepEqual(verbs('all', idle, []), ['restart:lead,dev,solo,other:go', 'stop:lead,dev,solo,other:ask']);
});

test('a verb with nobody to act on is not offered', () => {
  assert.deepEqual(verbs('all', [], ['qa']), ['start:qa:go'], 'all stopped: only Start stopped');
  assert.deepEqual(verbs('team:none', agents, stopped), [], 'an unknown team has no verbs');
  const acts = groupActions(groupScope('all', agents, []));
  assert.ok(!acts.some((a) => (a.verb as string) === 'remove'), 'remove is never a group verb');
  assert.equal(acts.find((a) => a.verb === 'stop')?.danger, true);
});

test('runGroup tries every member once and reports only the failures, in order', async () => {
  const calls: string[] = [];
  const failed = await runGroup(['a', 'b', 'c', 'd'], async (name) => {
    calls.push(name);
    if (name === 'b' || name === 'd') throw new Error(`no ${name}`);
  });
  assert.deepEqual(failed, ['b', 'd']);
  assert.deepEqual(calls.sort(), ['a', 'b', 'c', 'd'], 'a failure does not stop the others; nothing is retried');
  assert.deepEqual(await runGroup([], async () => {}), []);
});

// Board #95 (owner 2026-11-09: "整个 team 我没办法在界面上全部 remove 掉"): a TEAM
// offers Remove, last (the highest consequence), over every member it has,
// running or stopped, and always asks; All never does.
test('a team offers Remove over all its members, last and confirmed; All does not (#95)', () => {
  const acts = groupActions(groupScope('team:squad', agents, stopped, stoppedTeams));
  const remove = acts.at(-1)!;
  assert.deepEqual({ verb: remove.verb, names: remove.names, confirm: remove.confirm, danger: remove.danger }, { verb: 'remove', names: ['lead', 'dev', 'qa'], confirm: true, danger: true });
  assert.ok(!groupActions(groupScope('all', agents, stopped)).some((a) => a.verb === 'remove'), 'removing everyone is not a menu row');
  assert.deepEqual(verbs('team:squad', [], ['qa']), ['start:qa:go', 'remove:qa:ask'], 'a team with nobody running can still be removed');
});

// Board #313: the count of "Start stopped" is every stopped agent of the team; its restart starts those it defines.
test('startStoppedTeam starts each counted agent the restart does not name, and names every failure (#313)', async () => {
  const run = async (answer: Parameters<typeof startStoppedTeam>[1]) => {
    const calls: string[] = [];
    const failed = await startStoppedTeam(['dev', 'qa', 'dev-2', 'helper'], answer, async (name) => { calls.push(name); if (name === 'helper') throw new Error('no'); });
    return { calls, failed };
  };
  assert.deepEqual(await run(async () => ({ restarted: ['dev'], spawned: ['new'], errors: [{ name: 'qa' }] })), { calls: ['dev-2', 'helper'], failed: ['qa', 'helper'] });
  assert.deepEqual(await run(async () => ({ restarted: ['dev', 'qa'], kept: ['dev-2'], stopped: ['helper'] })), { calls: [], failed: [] }, 'one that runs by now, or was stopped by the restart, is not started again');
  const calls: string[] = [];
  await assert.rejects(startStoppedTeam(['dev'], async () => { throw new Error('gone'); }, async (name) => { calls.push(name); }), /gone/);
  assert.deepEqual(calls, [], 'a restart that failed whole starts nobody one by one');
});
