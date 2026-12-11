// Board #259: the dock's state lives in the room's ask book (ruling 259-2 (4')), and a draft
// outlives a room change (acceptance 2, (6')). Which ask the dock shows and whether it is open
// are DERIVED from the rows and the person's own acts: an ask that becomes the shown one any
// other way shows folded ((1')).
import { test } from 'node:test';
import assert from 'node:assert/strict';

(globalThis as any).$state = (v: unknown) => v;
const { AskBook } = await import('./asks.svelte.ts');

const row = (seq: number, patch: Record<string, unknown> = {}) => ({
  seq, room: 'proj:p', ts: seq, asker: 'lead', question: `q${seq}`, options: [{ key: 'A', label: 'a' }],
  recommend: 'A', issue: null, state: 'open', closed_seq: null, closed_at: null, answer_key: null, said: null, closing: null, delivery: null, ...patch,
});
const closed = { state: 'withdrawn', said: 'withdrawn: moot', closed_at: 2 };

/** Rooms by session, each a list the test replaces. */
function rooms(init: Record<string, any[]>) {
  const lists = { ...init };
  const api = {
    hubAskList: async (s: string, all = true) => ({ asks: (lists[s] ?? []).filter((r) => all || r.state === 'open') }),
    hubAskAnswer: async (_s: string, seq: number) => ({ applied: true, ask: row(seq, { state: 'answered', said: 'A · a', closed_at: 3, delivery: 'found' }) }),
    hubAskDismiss: async () => { throw new Error('unused'); },
  };
  return { api: api as never, set: (s: string, next: any[]) => { lists[s] = next; } };
}

test('the dock shows the oldest open ask, folded, and counts the others; closed asks are not docked', async () => {
  const r = rooms({ p: [row(9), row(4), row(2, closed)] });
  const book = new AskBook(r.api);
  assert.equal(book.docked.length, 0, 'nothing docked before a read');
  await book.load('p');
  assert.deepEqual(book.docked.map((a) => a.seq), [4, 9], 'open asks only, oldest first');
  assert.equal(book.shown?.seq, 4);
  assert.equal(book.dockOpen, false, 'the room shown: folded');
});

test('only the person opens it; it stays open on THAT ask through a later arrival; the next one after a close shows folded', async () => {
  const r = rooms({ p: [row(4)] });
  const book = new AskBook(r.api);
  await book.load('p');
  book.openDock(4);
  assert.equal(book.dockOpen, true);
  r.set('p', [row(4), row(9)]);
  await book.load('p');
  assert.equal(book.shown?.seq, 4, 'an arrival does not take the dock');
  assert.equal(book.dockOpen, true, 'and does not fold it');
  await book.answer(4, 'A');
  assert.equal(book.shown?.seq, 9, 'the next ask takes its place');
  assert.equal(book.dockOpen, false, 'folded: no closing control is put under the person');
});

test('the shown ask is held by its seq: another ask closing does not swap it (reviewer (2))', async () => {
  const r = rooms({ p: [row(4), row(9)] });
  const book = new AskBook(r.api);
  await book.load('p');
  book.openDock(9);
  r.set('p', [row(4, closed), row(9)]);
  await book.load('p');
  assert.equal(book.shown?.seq, 9);
  assert.equal(book.dockOpen, true);
  assert.deepEqual(book.docked.map((a) => a.seq), [9]);
});

test('previous and next walk the open asks by the person\'s act and keep the dock open; fold folds', async () => {
  const r = rooms({ p: [row(4), row(9), row(12)] });
  const book = new AskBook(r.api);
  await book.load('p');
  book.openDock(4);
  book.stepDock(1);
  assert.equal(book.shown?.seq, 9);
  assert.equal(book.dockOpen, true);
  book.stepDock(1); book.stepDock(1);
  assert.equal(book.shown?.seq, 12, 'no wrap past the newest');
  book.stepDock(-1);
  assert.equal(book.shown?.seq, 9);
  book.foldDock();
  assert.equal(book.shown?.seq, 9, 'folding keeps the ask');
  assert.equal(book.dockOpen, false);
});

test('a room change folds the dock; a door for an ask that is not open opens nothing', async () => {
  const r = rooms({ p: [row(4)], q: [row(5)] });
  const book = new AskBook(r.api);
  await book.load('p');
  book.openDock(4);
  await book.load('q');
  assert.equal(book.shown?.seq, 5);
  assert.equal(book.dockOpen, false);
  book.openDock(77);
  assert.equal(book.dockOpen, false);
  assert.equal(book.shown?.seq, 5);
});

test('a draft outlives leaving the room and coming back; one whose ask closed or is gone meanwhile is dropped at the return\'s read (acceptance 2, (6\'))', async () => {
  const r = rooms({ p: [row(4), row(6), row(8)], q: [row(5)] });
  const book = new AskBook(r.api);
  await book.load('p');
  book.setDraft(4, { text: 'keep me', tried: 'A' });
  book.setDraft(6, { text: 'closed meanwhile' });
  book.setDraft(8, { text: 'gone meanwhile' });
  await book.load('q');
  assert.deepEqual({ ...book.drafts }, {}, 'another room shows none of them');
  book.setDraft(5, { text: 'q words' });
  r.set('p', [row(4), row(6, closed)]);
  await book.load('p');
  assert.deepEqual({ ...book.drafts }, { 4: { text: 'keep me', tried: 'A' } });
  await book.load('q');
  assert.deepEqual({ ...book.drafts }, { 5: { text: 'q words' } }, 'each room keeps its own');
});

test('"absent = dropped" holds only on the room\'s WHOLE set: the open-set read and a close merge onto the loaded rows and drop no other ask\'s draft (ruling 259-3 (c))', async () => {
  const r = rooms({ p: [row(4), row(6), row(9, closed)] });
  const book = new AskBook(r.api);
  await book.load('p');
  book.setDraft(4, { text: 'four' });
  book.setDraft(6, { text: 'six' });
  await book.reconcile('p');
  assert.deepEqual({ ...book.drafts }, { 4: { text: 'four' }, 6: { text: 'six' } }, 'the open-set read lists only open asks, merged onto the loaded rows: the closed row 9 is kept, no draft dropped');
  assert.equal(book.rows[9]?.state, 'withdrawn', 'the closed row the open set does not list is still held');
  await book.answer(4, 'A');
  assert.deepEqual({ ...book.drafts }, { 6: { text: 'six' } }, 'a close applied onto the loaded rows drops its own draft only');
});
