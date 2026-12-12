// Board #258 (R2): a delivered line carries its agent's context field after the stamp, `[tmm chat <stamp> ctx 47%]`;
// the feed's `promptParts` takes the stamp off with it, so the feed reads the line exactly as before.
import test from 'node:test';
import assert from 'node:assert/strict';
import { promptParts } from './hub.ts';

test('promptParts strips the context field with the stamp (#258)', () => {
  assert.deepEqual(promptParts('[tmm chat 2026-12-11 21:12 ctx 47%] lead: please rebase'),
    { from: 'lead', board: null, text: 'please rebase' });
  assert.deepEqual(promptParts('[tmm chat 2026-12-11 21:12 ctx 47%] human: [board #15] a title: status doing → todo'),
    { from: 'human', board: { id: '15', tag: null }, text: 'a title: status doing → todo' });
});
