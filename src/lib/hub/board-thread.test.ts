// Board #269 row 2 (ruling 269-4 (2), note 59): the thread the Board holds is one run of note numbers.
import test from 'node:test';
import assert from 'node:assert/strict';
import { earlierCursor, hasEarlier, highestNote, threadOf, withEarlier, withNewest } from './board-thread.ts';

const notes = (from: number, to: number, tag = '') => Array.from({ length: to - from + 1 }, (_, i) => ({ n: from + i, tag }));
const ns = (run: { n: number }[] | null) => run?.map((x) => x.n) ?? null;

test('the cursor is derived from the run: earlier notes exist exactly when its lowest number is above 1', () => {
  assert.deepEqual([hasEarlier(notes(913, 972)), earlierCursor(notes(913, 972))], [true, 913]);
  assert.deepEqual([hasEarlier(notes(1, 40)), hasEarlier([])], [false, false]);
});

test('a newest page that touches the run is merged, and the newer copy of a number wins', () => {
  const run = withNewest(notes(913, 972, 'old'), notes(920, 980, 'new'));
  assert.deepEqual(ns(run), notes(913, 980).map((x) => x.n), 'one run, every number once, the cursor not moved back');
  assert.equal(run.find((x) => x.n === 950)?.tag, 'new');
  assert.deepEqual(ns(withNewest(notes(913, 972), notes(973, 1030))), notes(913, 1030).map((x) => x.n), 'adjacent: merged');
});

test('a newest page wholly above the run replaces it; one wholly below it is a stale answer and is dropped', () => {
  assert.deepEqual(ns(withNewest(notes(913, 972), notes(1040, 1100))), notes(1040, 1100).map((x) => x.n), 'forward: the run is the newest page');
  // Two refetches answered in reverse order across a gap: the run stays the later one's.
  assert.deepEqual(ns(withNewest(notes(1040, 1100), notes(913, 972))), notes(1040, 1100).map((x) => x.n), 'backward: stale, dropped');
  assert.deepEqual(ns(withNewest([], notes(1, 5))), [1, 2, 3, 4, 5], 'a first open takes the page');
});

test('an earlier page that touches the run is merged; one the run moved away from is dropped (null), silently', () => {
  assert.deepEqual(ns(withEarlier(notes(913, 972), notes(853, 912))), notes(853, 972).map((x) => x.n));
  assert.equal(withEarlier(notes(1040, 1100), notes(853, 912)), null, 'the run moved while it was in flight');
  assert.deepEqual(ns(withEarlier(notes(1, 3), [])), [1, 2, 3], 'nothing below note 1');
});

test('a note that is superseded stays so when an older read of it lands later (the reviewer, note 61)', () => {
  // superseded_by only ever goes from null to one number: the set copy is the newer, whichever read lands last.
  const run = [{ n: 6, superseded_by: null }, { n: 7, superseded_by: 9 }, { n: 8, superseded_by: null }, { n: 9, superseded_by: null }];
  const stale = [{ n: 7, superseded_by: null }, { n: 8, superseded_by: null }];
  assert.deepEqual(withNewest(run, stale).map((x) => x.superseded_by), [null, 9, null, null], 'the run knew 7 as superseded');
  const fresh = [{ n: 6, superseded_by: 9 }, { n: 7, superseded_by: 9 }];
  assert.deepEqual(withEarlier(run, fresh)?.map((x) => x.superseded_by), [9, 9, null, null], 'the page knew 6 as superseded');
});

test("an issue's answer becomes the run: an older gateway's whole thread without numbers is numbered by position", () => {
  const issue: { id: number; notes: { n?: number; body: string }[] } = { id: 3, notes: [{ body: 'a' }, { body: 'b' }, { body: 'c' }] };
  const run = threadOf(issue, []);
  assert.deepEqual(Array.isArray(run.notes) && run.notes.map((x) => [x.n, x.body]), [[1, 'a'], [2, 'b'], [3, 'c']]);
  assert.equal(Array.isArray(run.notes) && hasEarlier(run.notes), false, 'the whole thread: no earlier control');
  const held = [{ n: 40, body: 'x' }, { n: 41, body: 'y' }];
  assert.deepEqual(threadOf({ id: 3, notes: [{ n: 41, body: 'y' }, { n: 42, body: 'z' }] }, held).notes, [{ n: 40, body: 'x' }, { n: 41, body: 'y' }, { n: 42, body: 'z' }]);
  assert.equal(threadOf({ id: 3, notes: 4 }, held).notes, 4, 'a count (the list) is not a thread');
  assert.deepEqual([highestNote(held), highestNote([])], [41, 0]);
});
