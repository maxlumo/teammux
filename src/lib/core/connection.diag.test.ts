// Board #266 (temporary): the diagnostic through the REAL connection (connection.ts's five points), over the
// fixture's fake socket and real server half. A timed-out post is recorded and its late answer joins its record; a
// recorder that throws changes nothing a call does.
import test from 'node:test';
import assert from 'node:assert/strict';
import { FakeE2eServer, handshake, handshakePlain, installDoubles, withWebCrypto } from './connection.fixture.ts';

installDoubles();
const { createConnection } = await import('./connection.ts');
const { diagLog } = await import('./rpc-diag.ts');

// The late answer is received and decrypted asynchronously: a row waits on THE FACT it then reads (the record holds the
// late answer's kind), with a wall-clock deadline, never on a count of event-loop turns (board #266, the second
// sighting: 20 turns can end before the receive completes; validator-2's held-decrypt control showed it).
async function untilLate(rec: { lateKind: string | null }, ms = 5000) {
  for (const end = Date.now() + ms; !rec.lateKind && Date.now() < end;) await new Promise<void>((ok) => setTimeout(ok, 2));
  assert.ok(rec.lateKind, `the late answer joined its record within ${ms} ms`);
}

// A held decrypt (the control): crypto.subtle.decrypt answers only after `ms`, every other call unchanged.
function holdDecrypt(ms: number) {
  const real = globalThis.crypto;
  const subtle = new Proxy(real.subtle, {
    get(target, key) {
      const v = Reflect.get(target, key);
      if (key === 'decrypt') return async (...a: unknown[]) => { await new Promise<void>((ok) => setTimeout(ok, ms)); return (v as (...x: unknown[]) => unknown).apply(target, a); };
      return typeof v === 'function' ? v.bind(target) : v;
    },
  });
  const held = { subtle, getRandomValues: real.getRandomValues.bind(real), randomUUID: real.randomUUID.bind(real) };
  Object.defineProperty(globalThis, 'crypto', { configurable: true, value: held });
  return () => Object.defineProperty(globalThis, 'crypto', { configurable: true, value: real });
}

for (const held of [0, 100]) test(`a post past its timer is recorded with its write, and its answer arriving later says how late and what it was${held ? ` (decrypt held ${held} ms: the control)` : ''}`, (t) => withWebCrypto(async () => {
  const server = new FakeE2eServer('tok-d', 2, 'machine-d', 'delta');
  const c = createConnection();
  t.after(() => c.dispose());
  const socket = await handshake(c, server, 'ws://d.test/ws', 'tok-d');
  const before = diagLog.all().length;
  const post = c.call('hub_post', { id: 'cid-266-late', body: 'NEVER-RECORDED' }, 20);
  const req = await server.next(socket);
  await assert.rejects(post, { message: 'request timeout', outcome: 'unknown' });
  const rec = diagLog.all().at(-1)!;
  assert.equal(diagLog.all().length, before + 1);
  // The fixture's connection is the sealed (E2E) road: the record says what the SOCKET was at the write.
  assert.deepEqual([rec.why, rec.method, rec.postId, rec.sealed, rec.timeoutMs], ['timeout', 'hub_post', 'cid-266-late', true, 20]);
  assert.ok(rec.written && rec.timer && rec.timer.wall >= rec.written.wall, 'written, then its timer');
  assert.equal(rec.atWrite?.state, 1, 'the socket was open at the write');
  const sealed = await server.seal(JSON.stringify({ id: req.id, result: { duplicate: true, seq: 9 } }));
  const release = held ? holdDecrypt(held) : () => {};
  try {
    socket.binary(sealed);
    await untilLate(rec);
  } finally { release(); }
  assert.equal(rec.lateKind, 'duplicate', 'the late answer joined its record');
  assert.ok(rec.late && rec.late.wall >= 0);
  assert.ok(rec.inbound.frames >= 0 && !JSON.stringify(rec).includes('NEVER-RECORDED'));
}));

test('a recorder that throws never fails or delays a call (266-1 (4))', (t) => withWebCrypto(async () => {
  const server = new FakeE2eServer('tok-e', 2, 'machine-e', 'echo');
  const c = createConnection();
  t.after(() => c.dispose());
  const socket = await handshake(c, server, 'ws://e.test/ws', 'tok-e');
  const { add, changed, meta } = diagLog;
  const boom = () => { throw new Error('diag broke'); };
  Object.assign(diagLog, { add: boom, changed: boom, meta: boom });
  t.after(() => Object.assign(diagLog, { add, changed, meta }));
  const ok = c.call('hub_post', { id: 'cid-266-okay', body: 'x' });
  const req = await server.next(socket);
  socket.binary(await server.seal(JSON.stringify({ id: req.id, result: { seq: 1 } })));
  assert.deepEqual(await ok, { seq: 1 }, 'answered as before');
  const late = c.call('hub_post', { id: 'cid-266-thrw', body: 'x' }, 20);
  await server.next(socket);
  await assert.rejects(late, { message: 'request timeout', outcome: 'unknown' }, 'the timer rejects as before');
}));

// Ruling 266-3: validator-2's controls at 31a8f096 through the real connection, taken over as rows.
const byId = (id: string) => diagLog.all().filter((r) => r.postId === id);

test('(1) a written post whose socket closes 1011 has that code on its record', (t) => withWebCrypto(async () => {
  const server = new FakeE2eServer('tok-f', 2, 'machine-f', 'fox');
  const c = createConnection();
  t.after(() => c.dispose());
  const socket = await handshake(c, server, 'ws://f.test/ws', 'tok-f');
  const post = c.call('hub_post', { id: 'cid-266-1011' }, 1000);
  await server.next(socket);
  socket.close();
  socket.onclose!({ code: 1011, reason: 'fixture failure', wasClean: false });
  await assert.rejects(post, { outcome: 'unknown' });
  const [r] = byId('cid-266-1011');
  assert.equal(r?.why, 'unknown');
  assert.deepEqual([r?.closed?.how, r?.closed?.code], ['closed', 1011]);
}));

test('(2)(3) on the plain road: sealed false, and a text frame counted in UTF-16 code units, never encoded', async (t) => {
  const c = createConnection();
  t.after(() => c.dispose());
  const socket = await handshakePlain(c, 'ws://g.test/ws', 'tok-g');
  const post = c.call('hub_post', { id: 'cid-266-utf1' }, 200);
  for (let i = 0; i < 50 && !socket.texts().some((x: { method?: string }) => x.method === 'hub_post'); i++) await new Promise<void>((ok) => setImmediate(ok));
  const push = { method: 'fixture_push', params: { text: '中文🙂' } };
  socket.message(push);
  await assert.rejects(post, { message: 'request timeout' });
  const [r] = byId('cid-266-utf1');
  assert.equal(r?.sealed, false, 'the plain road');
  assert.deepEqual([r?.inbound.frames, r?.inbound.textUnits, r?.inbound.binaryBytes, r?.inbound.largestKind], [1, JSON.stringify(push).length, 0, 'text'], 'UTF-16 units of the frame as received');
});

test('(5) a post refused before any socket is recorded unsent: not connected', async (t) => {
  const c = createConnection();
  t.after(() => c.dispose());
  await assert.rejects(c.call('hub_post', { id: 'cid-266-nosk' }), { outcome: 'unsent' });
  const [r] = byId('cid-266-nosk');
  assert.deepEqual([r?.why, r?.refused], ['unsent', 'not-connected']);
});

test('a written post the app\'s own disconnect rejects says disconnected, and the next socket\'s post carries nothing of it', (t) => withWebCrypto(async () => {
  const server = new FakeE2eServer('tok-h', 2, 'machine-h', 'hotel');
  const c = createConnection();
  t.after(() => c.dispose());
  const socket = await handshake(c, server, 'ws://h.test/ws', 'tok-h');
  const post = c.call('hub_post', { id: 'cid-266-dsc1' }, 1000);
  await server.next(socket);
  c.disconnect();
  await assert.rejects(post, { outcome: 'unknown' });
  const [r] = byId('cid-266-dsc1');
  assert.deepEqual([r?.closed?.how, r?.closed?.code], ['disconnected', null], 'the app\'s own disconnect');
  assert.ok(r!.closed!.after.mono >= 0);
  // A post on the NEXT socket carries nothing of the previous one (validator-2's control).
  const server2 = new FakeE2eServer('tok-h', 2, 'machine-h', 'hotel');
  const again = await handshake(c, server2, 'ws://h.test/ws', 'tok-h');
  const next = c.call('hub_post', { id: 'cid-266-dsc2' }, 20);
  await server2.next(again);
  await assert.rejects(next, { message: 'request timeout' });
  assert.equal(byId('cid-266-dsc2')[0]?.closed, null, 'no close of the earlier socket');
}));

test('a forced disconnect (a frame that does not decrypt) tells the post it rejects: forced', (t) => withWebCrypto(async () => {
  const server = new FakeE2eServer('tok-i', 2, 'machine-i', 'india');
  const c = createConnection();
  t.after(() => c.dispose());
  const socket = await handshake(c, server, 'ws://i.test/ws', 'tok-i');
  const post = c.call('hub_post', { id: 'cid-266-frc1' }, 1000);
  await server.next(socket);
  socket.binary(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29]).buffer);
  await assert.rejects(post, { outcome: 'unknown' });
  const [r] = byId('cid-266-frc1');
  assert.deepEqual([r?.why, r?.closed?.how, r?.closed?.code], ['unknown', 'forced', null]);
}));
