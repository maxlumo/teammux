// Board #155 (S1): the ONE three-way rebase (board #11's rule) on its own. Expected values are
// literals: per field, untouched (draft equals base) follows the server, touched keeps the draft.
import test from 'node:test';
import assert from 'node:assert/strict';
import { rebaseFields } from './rebase.ts';

test('an untouched field follows the server; a touched one keeps the edit (#155)', () => {
  const next = rebaseFields(['a', 'b', 'c'], { a: 'A0', b: 'mine', c: 'C0' }, { a: 'A0', b: 'B0', c: 'C0' }, { a: 'A1', b: 'B1', c: 'C0' });
  assert.deepEqual(next, { a: 'A1', b: 'mine', c: 'C0' });
});

test('a field added or removed on either side: untouched follows the server, touched stays as left (#155)', () => {
  const keys = ['theirsNew', 'theirsGone', 'mineNew', 'mineGone'];
  const next = rebaseFields(keys,
    { theirsGone: 'G', mineNew: 'N' },
    { theirsGone: 'G', mineGone: 'M' },
    { theirsNew: 'T', mineGone: 'M' });
  assert.deepEqual(next, { theirsNew: 'T', theirsGone: undefined, mineNew: 'N', mineGone: undefined });
});

test('a custom equality decides what counts as touched (#155)', () => {
  const same = (x: { v: number } | undefined, y: { v: number } | undefined) => x?.v === y?.v;
  const draft = { k: { v: 1 } }, base = { k: { v: 1 } }, server = { k: { v: 2 } };
  assert.deepEqual(rebaseFields(['k'], draft, base, server, same), { k: { v: 2 } }, 'equal by value: untouched');
  assert.deepEqual(rebaseFields(['k'], draft, base, server), { k: { v: 1 } }, 'the default (===) sees two objects as touched');
});
