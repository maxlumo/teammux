// Board #306: the ECHO of the page's own tail write keeps a follower following, whatever the page grew meanwhile;
// it never grants the tail to a page that was not following, and a hidden page's events stay noise.
import test from 'node:test';
import assert from 'node:assert/strict';
import { TAIL_GAP, tailAfterScroll } from './hub.ts';

test('the echo of the page\u2019s own tail write keeps a follower following; it grants nothing to a reader (#306)', () => {
  assert.equal(tailAfterScroll(true, true, TAIL_GAP, true), true, 'a follower whose page grew under its own write keeps the tail');
  assert.equal(tailAfterScroll(true, true, TAIL_GAP, false), false, 'without the echo the gap decides, as before');
  assert.equal(tailAfterScroll(true, false, TAIL_GAP, true), false, 'an echo cannot hand the tail to a reader in history');
  assert.equal(tailAfterScroll(false, false, 0, true), false, 'hidden, the event is still noise');
});
