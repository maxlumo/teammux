import assert from 'node:assert/strict';
import test from 'node:test';
import { PENDING_BOUND, createPendingPosts, newPostId, outcomeOf, unconfirmedKey } from './send-outcome.ts';

test('three outcomes: a server answer is refused, a frame never written unsent, a written one with no answer unknown (#257, ruling 257-2 (5))', () => {
  assert.equal(outcomeOf(Object.assign(new Error('no'), { code: -32602 })), 'refused');
  assert.equal(outcomeOf(Object.assign(new Error('not connected'), { code: 'DISCONNECTED', outcome: 'unsent' })), 'unsent');
  assert.equal(outcomeOf(Object.assign(new Error('connection lost'), { code: 'DISCONNECTED', outcome: 'unknown' })), 'unknown');
  assert.equal(outcomeOf(Object.assign(new Error('request timeout'), { outcome: 'unknown' })), 'unknown');
  assert.equal(outcomeOf(new Error('something else')), 'unsent', 'no word from the connection: it never left');
});

/** The store as hubPrefs keeps it: a JSON round trip per room, as localStorage does. */
function memStore() {
  const rooms: Record<string, string> = {};
  return {
    pendingPosts: (room: string) => JSON.parse(rooms[room] ?? '[]'),
    setPendingPosts: (room: string, list: unknown[]) => { if (list.length) rooms[room] = JSON.stringify(list); else delete rooms[room]; },
    rooms,
  };
}
const post = (text: string, more: Partial<{ raw: string; re: string; atts: { path: string; kind: 'image' | 'file'; name: string; n: number }[] }> = {}) =>
  ({ text, raw: more.raw ?? text, re: more.re, quote: more.re ? { id: more.re, from: 'alice', preview: 'x' } : null, atts: more.atts ?? [], to: '' });
const empty = { raw: '', atts: [], re: undefined };

test('ids are per content and per room, kept while the outcome is unknown; an answer ends only its own (#257, L2, ruling 257-5 (1))', () => {
  let n = 0;
  const p = createPendingPosts(memStore(), () => `id-${++n}-xxxx`);
  const a = p.stage('r1', post('A'));
  p.failed('r1', a, 'unknown', true);
  const b = p.stage('r1', post('B'));
  p.answered('r1', b);
  const c = p.stage('r2', post('C'));
  p.answered('r2', c);
  assert.equal(p.stage('r1', post('A')), a, 'A again in its room: its id, whatever was sent meanwhile here or elsewhere');
  assert.notEqual(p.stage('r2', post('A')), a, 'the same text in another room is another message');
  assert.notEqual(p.stage('r1', post('A', { re: 'm1' })), a, 'another quote is another message');
});

test('a load finds a post in flight from a page that is gone: unknown; this page\'s own flight is left alone (#257, validator-2 note 19)', () => {
  const store = memStore();
  const gone = createPendingPosts(store, () => 'id-gone-xx');
  gone.stage('r', post('hello'));
  const now = createPendingPosts(store, () => 'id-mine-xx');
  const r = now.judge('r', new Set(), empty, true);
  assert.equal(r.restore?.raw, 'hello', 'the staged draft comes back');
  assert.equal(r.line?.id, 'id-gone-xx', 'with the line: its outcome is unknown');
  now.stage('r', post('mine'));
  assert.equal(now.judge('r', new Set(), { raw: 'other', atts: [], re: undefined }, true, true).line, null, 'a post still in flight on this page is not judged, and the restored one left beside another draft');
});

test('the feed showing the id ends the entry, and empties only a draft that holds exactly it (#257, L1)', () => {
  const store = memStore();
  const p = createPendingPosts(store, () => 'id-xxxxxxx');
  const att = { path: '/u/a.webp', kind: 'image' as const, name: 'a.webp', n: 1 };
  p.stage('r', post('t ![](/u/a.webp)', { raw: 't [img:1]', re: 'm1', atts: [att] }));
  p.failed('r', 'id-xxxxxxx', 'unknown', true);
  assert.equal(p.judge('r', new Set(['id-xxxxxxx']), { raw: 't [img:1]', atts: [], re: 'm1' }, true).empty, false, 'an attachment removed: kept');
  assert.equal(store.rooms.r, undefined, 'the entry left all the same');
  p.stage('r', post('t ![](/u/a.webp)', { raw: 't [img:1]', re: 'm1', atts: [att] }));
  p.failed('r', 'id-xxxxxxx', 'unknown', true);
  assert.equal(p.judge('r', new Set(['id-xxxxxxx']), { raw: 't [img:1]', atts: [{ path: '/u/a.webp' }], re: 'm1' }, true).empty, true, 'exactly it: emptied');
});

test('a failure while another room was shown comes back once into an empty composer, with no line; beside another draft it leaves (#257, ruling 257-5 (2), note 33 (B))', () => {
  const p = createPendingPosts(memStore(), () => 'id-yyyyyyy');
  p.stage('r', post('left'));
  p.failed('r', 'id-yyyyyyy', 'refused', false);
  const r = p.judge('r', new Set(), empty, true);
  assert.equal(r.restore?.raw, 'left');
  assert.equal(r.line, null, 'refused: nothing to say about having been sent');
  assert.equal(p.judge('r', new Set(), empty, true).restore, null, 'and it has left');
  p.stage('r', post('again'));
  p.failed('r', 'id-yyyyyyy', 'unknown', false);
  assert.equal(p.judge('r', new Set(), { raw: 'mine', atts: [], re: undefined }, true).restore, null, 'the person has another draft there: theirs stays');
  assert.equal(p.judge('r', new Set(), empty, true).restore, null, 'and the displaced one has left for good (a named limit)');
});

test('an unsent retry is not an answer: the written entry keeps its id and its line (#257, validator-2 note 34, 257-8 (1))', () => {
  let n = 0;
  const p = createPendingPosts(memStore(), () => `id-${++n}-wwww`);
  const a = p.stage('r', post('x'));
  p.failed('r', a, 'unknown', true);
  assert.equal(p.stage('r', post('x')), a);
  p.failed('r', a, 'unsent', true);
  assert.equal(p.judge('r', new Set(), { raw: 'x', atts: [], re: undefined }, false).line?.id, a, 'the line stays beside the same draft');
  assert.equal(p.stage('r', post('x')), a, 'and the next press carries the id');
  p.answered('r', a);
  assert.notEqual(p.stage('r', post('x')), a, 'the gateway answered: the same text later is a new message');
});

test('an edit of the restored draft ends the entry and its line (#257, 257-8 (2))', () => {
  const p = createPendingPosts(memStore(), () => 'id-eeeeeee');
  p.stage('r', post('x'));
  p.failed('r', 'id-eeeeeee', 'unknown', true);
  assert.equal(p.judge('r', new Set(), { raw: 'x!', atts: [], re: undefined }, false).line, null);
  assert.notEqual(p.stage('r', post('x')), undefined);
  assert.equal(p.judge('r', new Set(), empty, true).restore, null, 'nothing waits to come back');
});

test('at most PENDING_BOUND entries per room; the oldest goes first', () => {
  const store = memStore();
  let n = 0;
  const p = createPendingPosts(store, () => `id-${++n}-zzzz`);
  for (let i = 0; i < PENDING_BOUND + 3; i++) p.stage('r', post(`m${i}`));
  const kept = JSON.parse(store.rooms.r!) as { text: string }[];
  assert.equal(kept.length, PENDING_BOUND);
  assert.equal(kept[0]!.text, 'm3');
});

test('an entry is read whole or dropped: a malformed one, a bad attachment, is ignored, never thrown on (#257, note 33 (6))', () => {
  const good = { id: 'ok-id-xxx', text: 't', raw: 't', re: null, quote: null, atts: [], to: '', state: 'restored', written: true, quiet: false };
  const store = { pendingPosts: () => [null, 7, { id: 1 }, { ...good, id: 'bad-att-x', atts: [{ path: 3 }] }, good], setPendingPosts: () => {} };
  const p = createPendingPosts(store);
  assert.equal(p.judge('r', new Set(), { raw: 't', atts: [], re: undefined }, false).line?.id, 'ok-id-xxx');
});

test('a made id is what the gateway accepts: 8 to 64 characters of [A-Za-z0-9_-]', () => {
  for (let i = 0; i < 50; i++) assert.match(newPostId(), /^[A-Za-z0-9_-]{8,64}$/u);
});

test('the line is chosen by the login caps: post_id says sending again is safe, an older gateway says to look first (#257, ruling 257-2 (4))', () => {
  assert.equal(unconfirmedKey(['asks', 'post_id']), 'hubPostUnconfirmed');
  assert.equal(unconfirmedKey(['asks']), 'hubPostMaybeSent');
  assert.equal(unconfirmedKey(undefined), 'hubPostMaybeSent');
});
