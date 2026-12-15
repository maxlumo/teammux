import assert from 'node:assert/strict';
import test from 'node:test';
import { naturalTop } from './held-top.ts';

// Board #301 ruling 301-12 (1): the ONE sticky row's natural top, from the numbers the browser gives for its flow
// neighbour. The worked examples are the feed's own: a column flex with a row gap, margins that never collapse, a
// continued row's negative top margin.

test('below a previous sibling: its top, its height, its bottom margin, the row gap and the row\'s own top margin', () => {
  assert.equal(naturalTop({ prev: { top: 400, height: 120, marginBottom: 0 }, rowGap: 10, marginTop: 0, origin: 0, paddingTop: 18 }), 530);
  assert.equal(naturalTop({ prev: { top: 400, height: 120, marginBottom: 4 }, rowGap: 10, marginTop: 2, origin: 0, paddingTop: 18 }), 536);
});

test('a continued row\'s negative top margin pulls it up toward its predecessor', () => {
  assert.equal(naturalTop({ prev: { top: 400, height: 120, marginBottom: 0 }, rowGap: 10, marginTop: -6, origin: 0, paddingTop: 18 }), 524);
});

test('the first row (no in-flow previous sibling): the content box\'s origin, the feed\'s top padding and its own margin', () => {
  assert.equal(naturalTop({ prev: null, rowGap: 10, marginTop: 0, origin: 0, paddingTop: 18 }), 18);
  assert.equal(naturalTop({ prev: null, rowGap: 10, marginTop: -5, origin: 32, paddingTop: 14 }), 41);
});

test('fractional numbers are summed as given, never rounded here', () => {
  assert.equal(naturalTop({ prev: { top: 100.5, height: 20.25, marginBottom: 0 }, rowGap: 9, marginTop: 0, origin: 0, paddingTop: 14 }), 129.75);
});
