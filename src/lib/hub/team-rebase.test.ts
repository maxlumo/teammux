// Board #155 (leader's condition 4): the team editor's rebase is the board's one three-way rule
// over the rules text and each member keyed by its name. Rows: a member added, removed and
// renamed underneath, each untouched and touched by the person.
import test from 'node:test';
import assert from 'node:assert/strict';
import { rebaseTeam, memberKey } from './team-rebase.ts';

type M = { name: string; team?: string; role: string };
const ops = { toEditor: (m: Record<string, unknown>) => ({ name: String(m.name ?? ''), team: m.team ? String(m.team) : undefined, role: String(m.role ?? '') }), payload: (m: M) => m };
const team = (description: string, members: M[]) => ({ description, members: JSON.stringify(members) });
const a = { name: 'a', role: 'build' }, b = { name: 'b', role: 'review' };
const base = team('D1', [a, b]);
const names = (r: { members: M[] }) => r.members.map((m) => `${m.name}:${m.role}`);

test('a member is identified by its name; a sub-team member by its team', () => {
  assert.equal(memberKey({ name: ' a ' }), 'name:a');
  assert.equal(memberKey({ name: '', team: 'review' }), 'team:review');
});

test('untouched by the person, every change underneath follows the server: added, removed, renamed, the rules (#155)', () => {
  const draft = { description: 'D1', members: [a, b] };
  assert.deepEqual(names(rebaseTeam(draft, base, team('D1', [a, b, { name: 'c', role: 'new' }]), ops)), ['a:build', 'b:review', 'c:new'], 'added underneath');
  assert.deepEqual(names(rebaseTeam(draft, base, team('D1', [a]), ops)), ['a:build'], 'removed underneath');
  const renamed = rebaseTeam(draft, base, team('D2', [a, { name: 'bee', role: 'review' }]), ops);
  assert.deepEqual(names(renamed), ['a:build', 'bee:review'], 'renamed underneath');
  assert.equal(renamed.description, 'D2', 'the rules text follows too');
  assert.deepEqual(renamed.loaded, [{ description: true }, { member: 'bee', team: false, fields: [] }, { member: 'b', team: false, fields: [] }], 'all of it listed as loaded');
  assert.deepEqual(renamed.conflicts, [], 'nothing of theirs is overwritten');
});

test('touched by the person, their edit is kept over the change underneath; the rest still follows (#155)', () => {
  const server = team('D2', [a, { name: 'b', role: 'review hard' }, { name: 'c', role: 'new' }]);
  const editedA = rebaseTeam({ description: 'D1', members: [{ name: 'a', role: 'lead' }, b] }, base, server, ops);
  assert.deepEqual(names(editedA), ['a:lead', 'b:review hard', 'c:new'], 'my edit of a kept; their b and c taken');
  assert.equal(editedA.description, 'D2');
  const clash = rebaseTeam({ description: 'mine', members: [a, { name: 'b', role: 'mine' }] }, base, server, ops);
  assert.deepEqual(names(clash), ['a:build', 'b:mine', 'c:new'], 'the same member touched by both: mine kept, my second save is deliberate');
  assert.equal(clash.description, 'mine');
  const removedByMe = rebaseTeam({ description: 'D1', members: [a] }, base, team('D1', [a, b, { name: 'c', role: 'new' }]), ops);
  assert.deepEqual(names(removedByMe), ['a:build', 'c:new'], 'a member I removed stays removed; theirs added');
  const addedByMe = rebaseTeam({ description: 'D1', members: [a, b, { name: 'd', role: 'mine' }] }, base, team('D1', [a]), ops);
  assert.deepEqual(names(addedByMe), ['a:build', 'd:mine'], 'a member I added stays; the one they removed goes');
  const renamedUnderMyEdit = rebaseTeam({ description: 'D1', members: [a, { name: 'b', role: 'mine' }] }, base, team('D1', [a, { name: 'bee', role: 'review' }]), ops);
  assert.deepEqual(names(renamedUnderMyEdit), ['a:build', 'bee:review', 'b:mine'], 'renamed under my edit: their new name and my edited old one, to review');
});

// Leader ruling 11: the refusal names what the person's next Save overwrites, and what it loaded.
type F = { name: string; role: string; model: string; effort: string };
const fops = { toEditor: (m: Record<string, unknown>) => ({ name: String(m.name ?? ''), role: String(m.role ?? ''), model: String(m.model ?? ''), effort: String(m.effort ?? '') }), payload: (m: F) => m };
const dev = { name: 'dev', role: 'build', model: 'm1', effort: 'low' };
const fbase = { description: 'D1', members: JSON.stringify([dev]) };

test('a conflict on the description is named; nothing else is (#155 ruling 11)', () => {
  const r = rebaseTeam({ description: 'MINE', members: [dev] }, fbase, { description: 'THEIRS', members: JSON.stringify([dev]) }, fops);
  assert.deepEqual([r.conflicts, r.loaded], [[{ description: true }], []]);
});

test('a conflict on one member names that member and the field of theirs it overwrites (#155 ruling 11)', () => {
  const r = rebaseTeam({ description: 'D1', members: [{ ...dev, role: 'lead' }] }, fbase, { description: 'D1', members: JSON.stringify([{ ...dev, model: 'm9' }]) }, fops);
  assert.deepEqual(r.conflicts, [{ member: 'dev', team: false, fields: ['model'] }], 'my role edit keeps the member whole: their model is overwritten');
  assert.deepEqual(r.loaded, []);
  const same = rebaseTeam({ description: 'D1', members: [{ ...dev, role: 'lead', model: 'm9' }] }, fbase, { description: 'D1', members: JSON.stringify([{ ...dev, model: 'm9' }]) }, fops);
  assert.deepEqual(same.conflicts, [], 'I already carry their model: nothing is overwritten');
});

test('untouched changes are listed as loaded, with their fields; no conflict says none (#155 ruling 11)', () => {
  const r = rebaseTeam({ description: 'D1', members: [dev] }, fbase, { description: 'D2', members: JSON.stringify([{ ...dev, effort: 'high' }]) }, fops);
  assert.deepEqual(r.loaded, [{ description: true }, { member: 'dev', team: false, fields: ['effort'] }]);
  assert.deepEqual(r.conflicts, []);
});

test('a member removed underneath that I edited, or one we both added, is a whole-member conflict (#155 ruling 11)', () => {
  const gone = rebaseTeam({ description: 'D1', members: [{ ...dev, role: 'lead' }] }, fbase, { description: 'D1', members: '[]' }, fops);
  assert.deepEqual(gone.conflicts, [{ member: 'dev', team: false, fields: [] }]);
  const both = rebaseTeam({ description: 'D1', members: [dev, { ...dev, name: 'x', role: 'mine' }] }, fbase, { description: 'D1', members: JSON.stringify([dev, { ...dev, name: 'x', role: 'theirs' }]) }, fops);
  assert.deepEqual(both.conflicts, [{ member: 'x', team: false, fields: [] }]);
});

test('a bare member\'s agent fields are named inside the agent (#155 ruling 11)', () => {
  type B = { name: string; agent: { model: string; system: string } };
  const bops = { toEditor: (m: Record<string, unknown>) => m as unknown as B, payload: (m: B) => m };
  const was = { name: 'b', agent: { model: 'm1', system: 's' } };
  const r = rebaseTeam({ description: '', members: [was] }, { members: JSON.stringify([was]) }, { members: JSON.stringify([{ name: 'b', agent: { model: 'm2', system: 's' } }]) }, bops);
  assert.deepEqual(r.loaded, [{ member: 'b', team: false, fields: ['agent.model'] }]);
});
