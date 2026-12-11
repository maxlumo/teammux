// Board #266 (rulings 266-1, 266-2): the TEMPORARY record of what the socket was doing when an answer did not come.
// Each field by a fake clock (both clocks, set apart on purpose), a fake store and a fake tick: no real time passes.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createDiagLog, createRpcDiag, DIAG_KEEP, LATE_WINDOW_MS, OPEN_TIMED_OUT_KEEP, platformOf, rebuild, TICK_MS, type DiagDeps, type DiagRecord } from './rpc-diag.ts';

/** A clock whose two readings can disagree (a suspended page), a store, and a tick the test turns by hand. */
function rig(over: Partial<DiagDeps> = {}) {
  const t = { wall: 1_000_000, mono: 500 };
  let saved: string | null = null;
  let tick: (() => void) | null = null;
  const state = { visible: true as boolean | null, online: true as boolean | null };
  const log = createDiagLog({
    clock: { wall: () => t.wall, mono: () => t.mono },
    store: { get: () => saved, set: (v) => { saved = v; } },
    setTick: (fn) => { tick = fn; return 1; },
    clearTick: () => { tick = null; },
    now: { visible: () => state.visible, online: () => state.online, link: () => ({ type: 'cellular', effective: '4g', rtt: 150, downlink: 1.5 }) },
    ...over,
  });
  const diag = createRpcDiag(log);
  const pass = (wall: number, mono = wall) => { t.wall += wall; t.mono += mono; };
  return { t, log, diag, pass, state, saved: () => saved, tick: () => tick, turn: () => tick?.() };
}
const socket = (state: number, buffered: number, sealed = false) => ({ readyState: state, bufferedAmount: buffered, _cipher: sealed ? {} : null });

test('a post that passes its timer: its record names the call, both clocks, the socket and the link (266-1 (2))', () => {
  const r = rig();
  r.log.post('cid-266-aaaa', { chip: 'one', attachments: 2 });
  r.diag.begin(7, 'hub_post', { id: 'cid-266-aaaa', body: 'NEVER-RECORDED' }, 6000);
  r.diag.begin(8, 'hub_agents', { session: 'NEVER-RECORDED' }, 6000);
  r.pass(40);
  r.diag.written(7, socket(1, 120, true));
  r.diag.inbound('x'.repeat(299) + '中'); // a text frame: 300 UTF-16 code units (302 bytes in UTF-8: not encoded)
  r.diag.inbound(new ArrayBuffer(9000));
  r.pass(6000, 6010);
  r.diag.timedOut(7, socket(1, 0), [7, 8]);
  const [rec] = r.log.all();
  assert.ok(rec);
  assert.deepEqual([rec.why, rec.method, rec.postId, rec.sealed, rec.timeoutMs, rec.at], ['timeout', 'hub_post', 'cid-266-aaaa', true, 6000, 1_000_000], 'sealed: the socket encrypted its frames at the write');
  assert.deepEqual(rec.written, { wall: 40, mono: 40 });
  assert.deepEqual(rec.timer, { wall: 6040, mono: 6050 }, 'both clocks, disagreeing as the page did');
  assert.deepEqual([rec.atWrite, rec.atTimer], [{ state: 1, buffered: 120 }, { state: 1, buffered: 0 }]);
  assert.deepEqual(rec.inbound, { frames: 2, textUnits: 300, binaryBytes: 9000, largest: 9000, largestKind: 'binary', lastAgo: { wall: 6000, mono: 6010 } });
  assert.deepEqual(rec.pending, [{ method: 'hub_agents', age: { wall: 6040, mono: 6050 } }]);
  assert.deepEqual([rec.visibleAtTimer, rec.link], [true, { type: 'cellular', effective: '4g', rtt: 150, downlink: 1.5 }]);
  assert.deepEqual([rec.chip, rec.attachments, rec.refused], ['one', 2, null]);
  assert.equal(typeof rec.conn, 'number', 'the connection\'s small number');
  assert.equal(rec.lastRoundTripAgo, null, 'no round trip had completed');
  assert.ok(!JSON.stringify(rec).includes('NEVER-RECORDED'), 'no parameter but the post id is read');
  assert.equal(JSON.parse(r.saved()!).length, 1, 'kept in its one key');
});

test('THE KEY FIELD: an answer that arrives after the timer says how late and what it was (266-1 (2))', () => {
  for (const [answer, kind, code] of [[{ result: { seq: 1 } }, 'ok', null], [{ result: { duplicate: true } }, 'duplicate', null], [{ error: { code: -32602, message: 'NEVER-RECORDED' } }, 'refusal', -32602]] as const) {
    const r = rig();
    r.diag.begin(1, 'hub_post', { id: 'cid-266-bbbb' }, 6000);
    r.diag.written(1, socket(1, 0));
    r.pass(6000);
    r.diag.timedOut(1, socket(1, 0), []);
    r.pass(2500, 9000);
    r.diag.answered(1, answer);
    const rec = r.log.all()[0]!;
    assert.deepEqual([rec.late, rec.lateKind, rec.lateCode], [{ wall: 2500, mono: 9000 }, kind, code], kind);
    assert.ok(!JSON.stringify(rec).includes('NEVER-RECORDED'));
    assert.ok(JSON.parse(r.saved()!)[0].late, 'the late answer is saved too');
  }
});

test('the last round trip before the write, a close in the window, and visibility and network changes in it', () => {
  const r = rig();
  r.diag.begin(1, 'ping', {}, 6000);
  r.pass(80);
  r.diag.answered(1, { result: {} });
  r.pass(1000);
  r.diag.begin(2, 'hub_post', { id: 'cid-266-cccc' }, 6000);
  r.diag.written(2, socket(1, 0));
  r.state.visible = false;
  r.pass(100);
  r.diag.changed('visibility');
  r.state.online = false;
  r.diag.changed('online');
  r.pass(5900);
  r.diag.timedOut(2, socket(3, 0), []);
  r.pass(50);
  r.diag.ended({ how: 'closed', code: 1006 });
  const rec = r.log.all()[0]!;
  assert.deepEqual(rec.lastRoundTripAgo, { wall: 1000, mono: 1000 });
  assert.deepEqual(rec.visibility, [{ visible: false, after: { wall: 100, mono: 100 } }]);
  assert.deepEqual(rec.online, [{ online: false, after: { wall: 100, mono: 100 } }]);
  assert.deepEqual(rec.closed, { how: 'closed', code: 1006, after: { wall: 6050, mono: 6050 } });
});

test('a post rejected by a lost socket is recorded by its outcome; any other call settling early leaves nothing', () => {
  const r = rig();
  r.diag.begin(1, 'hub_post', { id: 'cid-266-dddd' }, 6000);
  r.diag.written(1, socket(1, 0));
  r.diag.rejected(1, 'unknown', { how: 'closed', code: 1006 });
  r.diag.begin(2, 'hub_post', { id: 'cid-266-eeee' }, 6000);
  r.diag.rejected(2, 'unsent', { how: 'replaced' });
  r.diag.begin(3, 'hub_agents', {}, 6000);
  r.diag.rejected(3, 'unknown', { how: 'closed', code: 1006 });
  r.diag.begin(4, 'hub_agents', {}, 6000);
  r.diag.settled(4);
  assert.deepEqual(r.log.all().map((x) => [x.why, x.postId]), [['unknown', 'cid-266-dddd'], ['unsent', 'cid-266-eeee']]);
});

test('THE MAIN THREAD: while a post is in flight a 250 ms tick records the longest gap, and no tick runs otherwise (266-2 (2))', () => {
  const r = rig();
  r.diag.begin(1, 'hub_agents', {}, 6000);
  assert.equal(r.tick(), null, 'no post: no tick');
  r.diag.begin(2, 'hub_post', { id: 'cid-266-ffff' }, 6000);
  assert.ok(r.tick(), 'a post in flight: the tick runs from its BEGINNING, before the write (266-3 (6))');
  r.diag.written(2, socket(1, 0));
  r.turn();
  r.pass(TICK_MS);
  r.turn();
  r.pass(4000, 3900); // a busy page: the next tick came 4 s late
  r.turn();
  r.pass(TICK_MS);
  r.turn();
  r.pass(1500);
  r.diag.timedOut(2, socket(1, 0), []);
  assert.deepEqual(r.log.all()[0]!.longestGap, { wall: 4000, mono: 3900 });
  r.diag.answered(2, { result: {} });
  assert.equal(r.tick(), null, 'the post settled: the tick is cleared');
  // A post whose answer never comes: the tick ends 30 s after its timer.
  r.diag.begin(3, 'hub_post', { id: 'cid-266-gggg' }, 6000);
  r.pass(6000);
  r.diag.timedOut(3, socket(1, 0), []);
  r.pass(LATE_WINDOW_MS);
  r.turn();
  assert.equal(r.tick(), null, 'cleared after its window');
  r.diag.begin(4, 'hub_post', { id: 'cid-266-hhhh' }, 6000);
  r.diag.dispose();
  assert.equal(r.tick(), null, 'a disposed connection leaves no tick');
});

test('the last 20 are kept, survive a reload of the key, and copy as one compact JSON object a line', () => {
  const r = rig();
  for (let i = 0; i < DIAG_KEEP + 3; i++) {
    r.diag.begin(i, 'hub_post', { id: `cid-266-${String(i).padStart(4, '0')}` }, 6000);
    r.diag.timedOut(i, socket(1, 0), []);
  }
  assert.equal(r.log.all().length, DIAG_KEEP);
  assert.equal(r.log.all()[0]!.postId, 'cid-266-0003', 'the oldest go first');
  const again = createDiagLog({ store: { get: () => r.saved(), set: () => {} } });
  assert.equal(again.all().length, DIAG_KEEP, 'a reload keeps them');
  const lines = r.log.text().split('\n');
  assert.equal(lines.length, DIAG_KEEP);
  assert.ok(lines.every((l) => JSON.parse(l).v === 1 && !l.includes('\n')));
  assert.deepEqual(r.log.text('cid-266-0010').split('\n').map((l) => JSON.parse(l).postId), ['cid-266-0010'], "one post's record");
  assert.equal(JSON.parse(lines[0]!).postId, `cid-266-${String(DIAG_KEEP + 2).padStart(4, '0')}`, 'all of them newest first');
  assert.deepEqual(createDiagLog({ store: { get: () => '{not json', set: () => {} } }).all(), [], 'a broken key is an empty log');
});

test('it only observes: a store, a clock or a tick that throws never reaches the call (266-1 (4))', () => {
  const boom = () => { throw new Error('diag broke'); };
  const r = rig({ store: { get: boom, set: boom }, setTick: boom });
  r.diag.begin(1, 'hub_post', { id: 'cid-266-iiii' }, 6000);
  r.diag.written(1, socket(1, 0));
  r.diag.timedOut(1, socket(1, 0), []);
  r.diag.answered(1, { result: {} });
  const broken = createRpcDiag({ ...r.log, add: boom, changed: boom, meta: boom } as never);
  for (const step of [() => broken.begin(2, 'hub_post', { id: 'cid-266-jjjj' }, 1), () => broken.timedOut(2, null, []), () => broken.ended({ how: 'closed', code: 1006 }), () => broken.answered(2, {})]) assert.doesNotThrow(step);
});

test('the platform is an enum of the existing checks (266-2 (3))', () => {
  assert.equal(platformOf(true, false, 'Mozilla/5.0 (Linux; Android 14)'), 'android');
  assert.equal(platformOf(false, true, 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)'), 'mac');
  assert.equal(platformOf(false, true, 'Mozilla/5.0 (X11; Linux x86_64)'), 'desktop');
  assert.equal(platformOf(false, false, 'Mozilla/5.0 (iPhone)'), 'browser');
});

// ── Ruling 266-3: validator-2's controls at 31a8f096, taken over as rows (red there).

test('(1) a post in flight when its socket ends says how it ended, from the rejection itself (266-4 (1))', () => {
  for (const ended of [{ how: 'closed', code: 1011 }, { how: 'replaced' }, { how: 'disconnected' }, { how: 'forced' }] as const) {
    const r = rig();
    r.diag.begin(1, 'hub_post', { id: 'cid-266-cls1' }, 6000);
    r.diag.written(1, socket(1, 0, true));
    r.pass(80);
    r.diag.rejected(1, 'unknown', ended);
    assert.deepEqual(r.log.all()[0]!.closed, { how: ended.how, code: ended.how === 'closed' ? 1011 : null, after: { wall: 80, mono: 80 } }, ended.how);
  }
});

test('(4) a stored key is read through the record\'s own shape: an unknown field dropped, a wrong type drops the record', () => {
  const r = rig();
  r.diag.begin(1, 'hub_post', { id: 'cid-266-shp1' }, 6000);
  r.diag.timedOut(1, socket(1, 0), []);
  const good = r.log.all()[0]!;
  const marker = 'UNRECOGNISED-FIELD-266';
  const stored = JSON.stringify([{ ...good, extra: marker }, { ...good, method: 7 }, { v: 1, method: 'hub_post', body: marker }, { ...good, v: 2 }]);
  const back = createDiagLog({ store: { get: () => stored, set: () => {} } });
  assert.equal(back.all().length, 1, 'only the record of the right shape');
  assert.ok(!back.text().includes(marker) && !('extra' in back.all()[0]!), 'its unknown field is dropped');
  assert.deepEqual(rebuild(good), good, 'a record of the shape comes back whole');
});

test('(5) a post refused before any socket is recorded unsent, with which refusal', () => {
  const r = rig();
  r.diag.refusedNow('hub_post', { id: 'cid-266-nsk1' }, 6000, 'not-connected');
  r.diag.refusedNow('hub_post', { id: 'cid-266-nsk2' }, 6000, 'not-logged-in');
  r.diag.refusedNow('hub_agents', {}, 6000, 'not-connected');
  assert.deepEqual(r.log.all().map((x) => [x.why, x.refused, x.postId, x.closed, x.written]), [['unsent', 'not-connected', 'cid-266-nsk1', null, null], ['unsent', 'not-logged-in', 'cid-266-nsk2', null, null]], 'posts only');
  assert.equal(r.tick(), null);
});

test('(7) a post\'s records are kept APART: 25 later poll timeouts never evict it', () => {
  const r = rig();
  r.diag.begin(1, 'hub_post', { id: 'cid-266-kpt1' }, 6000);
  r.diag.timedOut(1, socket(1, 0), []);
  for (let i = 2; i <= 26; i++) { r.diag.begin(i, 'hub_agents', {}, 6000); r.diag.timedOut(i, socket(1, 0), []); }
  assert.ok(r.log.text('cid-266-kpt1'), 'still copyable');
  assert.equal(r.log.all().filter((x) => x.postId === null).length, DIAG_KEEP, 'the others: their own last 20');
});

test('(8) an entry past its window is dropped where a call begins or a timer fires, with no tick; timed-out entries are bounded', () => {
  const r = rig();
  for (let i = 1; i <= 100; i++) { r.diag.begin(i, 'hub_agents', {}, 6000); r.diag.timedOut(i, socket(1, 0), []); }
  assert.equal(r.tick(), null, 'no post: no tick to sweep');
  const last = r.log.all().at(-1)!;
  const first = r.log.all()[0]!;
  r.diag.answered(1, { result: {} }); // past the bound: dropped already
  assert.equal(first.late, null, `no more than ${OPEN_TIMED_OUT_KEEP} timed-out calls wait for an answer`);
  r.pass(LATE_WINDOW_MS + 5);
  r.diag.begin(101, 'hub_agents', {}, 6000);
  r.diag.answered(100, { result: {} });
  assert.equal(last.late, null, 'a 30-second-old entry is gone before its answer comes');
});

test('(11) the tick\'s own callback is guarded: a throw inside it is swallowed', () => {
  const t = { wall: 0, mono: 0 };
  let tick: (() => void) | null = null;
  const log = createDiagLog({ clock: { wall: () => { if (t.wall < 0) throw new Error('clock broke'); return t.wall; }, mono: () => t.mono }, store: { get: () => null, set: () => {} }, setTick: (fn) => { tick = fn; return 1; }, clearTick: () => {} });
  const d = createRpcDiag(log);
  d.begin(1, 'hub_post', { id: 'cid-266-tck1' }, 6000);
  t.wall = -1;
  assert.doesNotThrow(() => tick!());
});

// validator-2's controls at 1e3461db, taken over as rows.
test('a socket that ended before a call began leaves nothing on it; at most OPEN_TIMED_OUT_KEEP calls wait, this one included', () => {
  const r = rig();
  r.diag.ended({ how: 'closed', code: 1006 });
  r.pass(100);
  r.diag.begin(1, 'hub_post', { id: 'cid-266-stl1' }, 6000);
  r.diag.written(1, socket(1, 0));
  r.diag.timedOut(1, socket(1, 0), []);
  assert.equal(r.log.all()[0]!.closed, null, 'the earlier end is not this post\'s: nothing of it is kept');
  const q = rig();
  const made: DiagRecord[] = [];
  for (let i = 1; i <= OPEN_TIMED_OUT_KEEP + 1; i++) { q.diag.begin(i, 'hub_agents', {}, 6000); q.diag.timedOut(i, socket(1, 0), []); made.push(q.log.all().at(-1)!); }
  q.diag.answered(1, { result: {} });
  assert.equal(made[0]!.late, null, `the ${OPEN_TIMED_OUT_KEEP + 1}st timed-out call no longer waits`);
  q.diag.answered(2, { result: {} });
  assert.ok(made[1]!.late, `the newest ${OPEN_TIMED_OUT_KEEP} still do`);
});
