// Board #301 (rulings 301-2 to 301-4): the bound's cut, by identity. A trimmed page, walked older to its start
// through the server's own cursors, shows the same rows in the same order as a page that was never trimmed.
import test from 'node:test';
import assert from 'node:assert/strict';
import { ACT_BOUND, CHAT_BOUND, boundLists, cutActivity, cutChat, type ActPair } from './hub-history.ts';
import { mergeEvents, mergeMessages } from './hub.ts';

type Msg = { id: string; seq: number; ts: number };
type Ev = { id: number; ts: number };

/** hub_log's before_seq page, as rooms.rs answers it: the newest `limit` rows below the seq, oldest first. */
const chatPage = (room: Msg[], before: number, limit = 100) => {
  const below = room.filter((m) => m.seq < before).sort((a, b) => a.seq - b.seq);
  const page = below.slice(Math.max(0, below.length - limit));
  return { messages: page, oldest_seq: page[0]?.seq ?? 0, has_more: below.length > limit };
};
/** hub_activity's (ts, id) page, exclusive. */
const actPage = (log: Ev[], before: ActPair, limit = 200) => {
  const below = log.filter((e) => e.ts < before.ts || (e.ts === before.ts && e.id < before.id));
  const page = below.slice(Math.max(0, below.length - limit));
  return { events: page, oldest: page[0] ? { ts: page[0].ts, id: page[0].id } : null, has_more: below.length > limit };
};
const ids = (xs: { id: string | number }[]) => xs.map((x) => String(x.id));

/** A room of `n` messages: seq gapless; `clock(i)` gives the ms (equal ms and a stepped clock are cases). */
const room = (n: number, clock: (i: number) => number): Msg[] => Array.from({ length: n }, (_, i) => ({ id: `m${i + 1}`, seq: i + 1, ts: clock(i) }));

for (const [name, clock] of [
  ['a steady clock', (i: number) => 1000 + i * 10],
  ['equal times at the boundary (ten rows per ms)', (i: number) => 1000 + Math.floor(i / 10)],
  ['a stepped clock (it jumps back 5 s at row 120)', (i: number) => (i < 120 ? 100_000 + i * 10 : 95_000 + i * 10)],
] as const) {
  test(`chat: a cut page walked to its start equals the untrimmed page, by id and order: ${name}`, () => {
    const all = room(400, clock);
    const held = mergeMessages([], all.slice(200)); // the page holds the newest 200 (more than 150)
    const cut = cutChat(held)!;
    assert.ok(cut, 'past 150 rows the list is cut');
    assert.equal(cut.feed.length, CHAT_BOUND.keep, 'to one first page');
    assert.equal(cut.histSeq, Math.min(...cut.feed.map((m) => m.seq)), 'the cursor is the oldest kept seq');
    let feed = cut.feed, cursor = cut.histSeq, more = true;
    while (more) { const p = chatPage(all, cursor); feed = mergeMessages(feed, p.messages); cursor = p.oldest_seq; more = p.has_more && cursor > 0; }
    assert.deepEqual(ids(feed), ids(mergeMessages([], all)), 'the same rows in the same order: none lost, none twice');
  });
}

test('chat: at or under 150 rows nothing is cut; rows with no seq and a pending post stay', () => {
  assert.equal(cutChat(room(150, (i) => i)), null);
  const rows = [...room(160, (i) => i), { id: 'legacy', ts: 0 } as unknown as Msg];
  const cut = cutChat(rows, null, new Set(['m3']))!;
  assert.ok(cut.feed.some((m) => m.id === 'legacy'), 'a row the walk cannot reach is never cut');
  assert.ok(cut.feed.some((m) => m.id === 'm3'), "a pending post's own row is kept for its judge");
  assert.equal(cut.feed.filter((m) => m.seq).length, CHAT_BOUND.keep + 1);
});

test("chat: a seam from the server's page cuts exactly there; a push above the page stays", () => {
  const old = room(60, (i) => i);                          // rows held before an absence
  const page = room(300, (i) => i).slice(200);             // the poll's newest page, seqs 201..300
  const push = { id: 'm301', seq: 301, ts: 301 };          // arrived while the poll was in flight
  const cut = cutChat(mergeMessages(mergeMessages(old, [push]), page), 201)!;
  assert.deepEqual(ids(cut.feed), [...ids(page), 'm301'], 'the old rows below the seam go; the page and the push stay');
  assert.equal(cut.histSeq, 201, 'the cursor is the seam, so the walk reaches the span 61..200');
});

for (const [name, clock] of [['a steady clock', (i: number) => 1000 + i * 3], ['equal times at the boundary', (i: number) => 1000 + Math.floor(i / 7)]] as const) {
  test(`activity: a cut list walked to its start equals the untrimmed list: ${name}`, () => {
    const log: Ev[] = Array.from({ length: 2000 }, (_, i) => ({ id: i + 1, ts: clock(i) }));
    const held = log.slice(1000);
    const cut = cutActivity(held)!;
    assert.equal(cut.activity.length, ACT_BOUND.keep);
    let act = cut.activity, cursor: ActPair | null = cut.actCursor, more = true;
    while (more && cursor) { const p = actPage(log, cursor); act = mergeEvents(act, p.events); cursor = p.oldest; more = p.has_more; }
    assert.deepEqual(ids(act), ids(log), 'the same rows in the same order');
  });
}

test('activity: at or under 900 nothing is cut; a row with no id stays; a seam cuts at its pair', () => {
  const log: Ev[] = Array.from({ length: 900 }, (_, i) => ({ id: i + 1, ts: i }));
  assert.equal(cutActivity(log), null);
  const withLegacy = [...log, { ts: 950 } as Ev, { id: 901, ts: 960 }];
  assert.ok(cutActivity(withLegacy)!.activity.some((e) => e.id === undefined), 'a row the walk cannot reach is never cut');
  const at = cutActivity(log, { ts: 500, id: 501 })!;
  assert.equal(at.activity[0]!.id, 501, 'kept from the seam on');
  assert.deepEqual(at.actCursor, { ts: 500, id: 501 });
});

test("boundLists: a 'more' flag is set only on a list that was cut; the seam is forgotten; nothing cut, the same lists", () => {
  const feed = room(200, (i) => i), activity: Ev[] = [];
  const s = { feed, histSeq: 101, histMore: false, activity, actCursor: null, actMore: false, actSeam: null };
  const b = boundLists(s);
  assert.equal(b.histMore, true, 'the cut list may walk older again');
  assert.equal(b.actMore, false, 'the empty activity keeps its own flag');
  assert.equal(b.activity, activity, 'untouched, by reference');
  const quiet = boundLists({ ...s, feed: room(10, (i) => i) });
  assert.equal(quiet.feed.length, 10);
  assert.equal(quiet.histMore, false);
  const log: Ev[] = Array.from({ length: 50 }, (_, i) => ({ id: i + 1, ts: i }));
  const seamed = boundLists({ ...s, feed: [], activity: log, actSeam: { ts: 40, id: 41 } });
  assert.deepEqual([seamed.activity.length, seamed.actCursor, seamed.actMore, seamed.actSeam], [10, { ts: 40, id: 41 }, true, null]);
});

test('the exact boundaries: chat 150 kept and 151 cut; activity 900 kept and 901 cut (ruling 301-5 (5), unit tier)', () => {
  assert.equal(cutChat(room(150, (i) => i)), null, '150 rows: no cut');
  assert.equal(cutChat(room(151, (i) => i))!.feed.length, CHAT_BOUND.keep, '151 rows: cut to 100');
  const log = (n: number): Ev[] => Array.from({ length: n }, (_, i) => ({ id: i + 1, ts: i }));
  assert.equal(cutActivity(log(900)), null, '900 rows: no cut');
  assert.equal(cutActivity(log(901))!.activity.length, ACT_BOUND.keep, '901 rows: cut to 600');
});

test('a consumed seam above the cursor becomes the cursor with nothing to drop; at or below it the cursor never moves back (note 61)', () => {
  const s = { feed: room(300, (i) => i).slice(200), histSeq: 201, histMore: false, activity: [] as Ev[], actCursor: null, actMore: false, actSeam: null };
  const up = boundLists(s, { chatSeam: 250 });
  assert.deepEqual([up.feed.length, up.histSeq, up.histMore], [51, 250, true], 'rows below 250 dropped, the cursor at the seam');
  const none = boundLists({ ...s, feed: room(300, (i) => i).slice(260), histSeq: 220 }, { chatSeam: 250 });
  assert.deepEqual([none.histSeq, none.histMore], [250, true], 'no row below the seam: the cursor still becomes the seam');
  const low = boundLists(s, { chatSeam: 150 });
  assert.deepEqual([low.histSeq, low.histMore, low.feed], [201, false, s.feed], 'a seam below the cursor moves nothing');
});

test("a pending post's row is kept only while it is pending: a settled post's row is cut", () => {
  const feed = room(160, (i) => i);
  const kept = boundLists({ feed, histSeq: 1, histMore: false, activity: [], actCursor: null, actMore: false, actSeam: null }, { pending: [{ id: 'm3' }] });
  assert.ok(kept.feed.some((m) => m.id === 'm3'), 'pending: kept');
  const settled = boundLists({ feed, histSeq: 1, histMore: false, activity: [], actCursor: null, actMore: false, actSeam: null }, { pending: [] });
  assert.ok(!settled.feed.some((m) => m.id === 'm3'), 'settled (no longer in the pending list): cut with the rest');
});
