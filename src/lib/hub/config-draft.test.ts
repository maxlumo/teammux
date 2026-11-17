import test from 'node:test';
import assert from 'node:assert/strict';
import { configFingerprint, configPayload, configValid, type ConfigDraft, type AgentDraft, type TeamDraft } from './config-draft.ts';

const agent: AgentDraft = { name: 'alpha', backend: 'codex', model: '', system: 'Original',
  skillSel: ['missing'], mcpSel: ['remote'], mcpExtra: [{ expanded: true, nested: { token: 'fixture' } }] };

test('agent payload preserves unknown references and inline MCP values', () => {
  const value = configPayload({ kind: 'agent', value: agent }) as { skills: string; mcp: string };
  assert.deepEqual(JSON.parse(value.skills), ['missing']);
  assert.deepEqual(JSON.parse(value.mcp), ['remote', ...agent.mcpExtra]);
});

test('the payload saves the input mode as the draft holds it (#245, validator 19:33)', () => {
  // No capability list is consulted here: a missing list must never rewrite
  // a saved steer. Only an explicit backend pick in the editor resets it.
  const steer = configPayload({ kind: 'agent', value: { ...agent, backend: 'kiro', input_mode: 'steer' } }) as { input_mode: string };
  assert.equal(steer.input_mode, 'steer');
  assert.equal((configPayload({ kind: 'agent', value: agent }) as { input_mode: string }).input_mode, 'queue', 'absent = queue');
});

test('team disclosure state is not a draft change, but nested MCP expanded is data', () => {
  const draft: ConfigDraft = { kind: 'team', value: {
    name: 'squad', description: '', members: [{ name: 'dev', base: '', role: '', expanded: true, agent: structuredClone(agent) }],
  } };
  const original = configFingerprint(draft);
  draft.value.members[0]!.expanded = false;
  assert.equal(configFingerprint(draft), original);
  draft.value.members[0]!.agent!.mcpExtra = [{ expanded: false }];
  assert.notEqual(configFingerprint(draft), original);
});

test('inherited team members never serialize bare-only configuration', () => {
  const draft: ConfigDraft = { kind: 'team', value: { name: 'squad', description: '', members: [
    { name: 'dev', base: 'alpha', role: 'review', model: 'model', effort: 'low', expanded: true, agent },
    { name: 'unused', base: 'unused', team: 'other', role: 'brief', expanded: false, agent },
  ] } };
  const members = JSON.parse((configPayload(draft) as { members: string }).members);
  assert.equal(members[0].agent, null);
  assert.equal(members[0].model, 'model');
  assert.equal(members[1].name, '');
  assert.equal(members[1].base, '');
  assert.equal(members[1].agent, null);
});

test('MCP JSON must parse; invalid text is still dirty and valid formatting is not', () => {
  const a: ConfigDraft = { kind: 'mcp', value: { name: 'test', defText: '{"command":"x"}' } };
  const original = configFingerprint(a);
  a.value.defText = '{\n  "command": "x"\n}';
  assert.equal(configFingerprint(a), original);
  a.value.defText = '{';
  assert.equal(configValid(a, false), false);
  assert.notEqual(configFingerprint(a), original);
});

test('skill imports allow an unnamed source but built-ins are not editable', () => {
  const draft: ConfigDraft = { kind: 'skill', value: { name: '', source: '/fixture', description: '' } };
  assert.equal(configValid(draft, true), true);
  assert.equal(configValid(draft, false), false);
  draft.value.name = 'builtin'; draft.value.source = 'builtin';
  assert.equal(configValid(draft, false), false);
});

test('global instructions cannot overwrite from an unfinished/failed read or oversized text', () => {
  const draft: ConfigDraft = { kind: 'global', value: { text: 'x', loading: true, max_bytes: 2 } };
  assert.equal(configValid(draft, false), false);
  draft.value.loading = false; draft.value.failed = true;
  assert.equal(configValid(draft, false), false);
  draft.value.failed = false;
  assert.equal(configValid(draft, false), true);
  draft.value.text = 'long';
  assert.equal(configValid(draft, false), false);
});

test('the payload carries omp’s own-tools switch only when the draft holds one (#72, R1)', () => {
  const unset = configPayload({ kind: 'agent', value: { ...agent, backend: 'omp' } }) as { omp_tools?: boolean };
  assert.ok(!('omp_tools' in unset), 'no value in the draft (an older server): none in the save (#72 R1)');
  const off = configPayload({ kind: 'agent', value: { ...agent, backend: 'omp', omp_tools: false } }) as { omp_tools: boolean };
  assert.equal(off.omp_tools, false);
  const on = configPayload({ kind: 'agent', value: { ...agent, backend: 'omp', omp_tools: true } }) as { omp_tools: boolean };
  assert.equal(on.omp_tools, true);
});

test('a team copy with a rev but no baseline is not saveable, and the baseline is never written (#155 round 1)', () => {
  const member: TeamDraft['members'][number] = { name: 'dev', base: 'alpha', team: '', role: 'R', model: '', effort: '', input_mode: '', agent: null, expanded: true };
  const value: TeamDraft = { name: 'squad', description: 'D0', members: [member], base: 'r1', read: { description: 'D0', members: '[]' } };
  const read: ConfigDraft = { kind: 'team', value };
  assert.equal(configValid(read, false), true);
  assert.equal('read' in (configPayload(read) as object), false, 'the baseline is the form\u2019s, not the save\u2019s');
  const lost: ConfigDraft = { kind: 'team', value: { ...value, read: undefined } };
  assert.equal(configValid(lost, false), false, 'never rebased against nothing');
});
