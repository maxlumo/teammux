// Board #265: ONE function for a file's bytes (file-bytes.ts). The road is chosen BY RULE before it is chosen by
// failure (ruling 265-2): a sealed socket never sends a request for a preview's body to a plaintext door; otherwise
// the door first, the pieces when it does not answer, never when it refuses.
import test from 'node:test';
import assert from 'node:assert/strict';
import { CEILING, createLane, DoorRefused, FIRST_BYTE_MS, Left, LOWEST_RATE, PIECE, PIECE_WAIT_MS, previewBytes, previewRoad, readPieces, type FileBytesDeps } from './file-bytes.ts';

/** A read nobody leaves: the test's own lifetime. */
const always = () => true;
const b64 = (bytes: Uint8Array) => Buffer.from(bytes).toString('base64');
/** Bytes deflate cannot shorten (an xorshift stream), as a picture's or a PDF's. */
const file = (n: number) => { let x = 0x2545f491; return Uint8Array.from({ length: n }, () => { x ^= x << 13; x ^= x >>> 17; x ^= x << 5; return x & 0xff; }); };

/** A gateway: its door answers `door` (a Response, a thrown error, or 'hang'); its pieces read `bytes`. */
function rig({ sealed = false, url = 'http://gw:9899/dl?path=a&sig=s', door = 'ok' as 'ok' | 'hang' | Error | number, bytes = file(10), changeAt = -1 } = {}) {
  let fetched!: () => void;
  const firstFetch = new Promise<void>((ok) => { fetched = ok; });
  const seen = { fetches: [] as { url: string; init: RequestInit }[], pieces: [] as { offset: number; length: number; revision?: string; sealed: boolean }[], signed: 0, aborted: 0 };
  let timers: (() => void)[] = [];
  const deps: FileBytesDeps = {
    isSealed: () => sealed, lane: createLane(),
    doorUrl: async () => { seen.signed++; return { url, name: 'a.png' }; },
    range: async (_path, offset, length, revision, isSealed) => {
      seen.pieces.push({ offset, length, revision, sealed: isSealed });
      if (seen.pieces.length - 1 === changeAt) throw new Error('the file changed while it was read');
      const data = b64(bytes.subarray(offset, offset + length));
      return { data, offset, size: bytes.length, revision: 'v1', name: 'a.png' };
    },
    fetch: (async (u: string, init: RequestInit) => {
      seen.fetches.push({ url: u, init });
      fetched();
      init.signal?.addEventListener('abort', () => { seen.aborted++; });
      if (door === 'hang') return new Promise((_, rej) => init.signal?.addEventListener('abort', () => rej(new DOMException('aborted', 'AbortError'))));
      if (door instanceof Error) throw door;
      if (typeof door === 'number') return new Response('no', { status: door });
      return new Response(bytes, { status: 200 });
    }) as typeof fetch,
    setTimer: (fn) => { timers.push(fn); return timers.length; },
    clearTimer: () => { timers = []; },
  };
  return { deps, seen, firstFetch, fireTimers: () => { for (const t of timers.splice(0)) t(); } };
}

test('the rule: sealed and a plaintext door take the pieces; an https door or an unsealed socket the door', () => {
  assert.equal(previewRoad(true, 'http://gw/dl?x'), 'pieces');
  assert.equal(previewRoad(true, 'https://gw/dl?x'), 'door');
  assert.equal(previewRoad(false, 'http://gw/dl?x'), 'door');
});

test('a sealed socket with a plaintext door: ZERO requests to the door, the bytes by sealed pieces (ruling 265-2, note 15)', async () => {
  const r = rig({ sealed: true, bytes: file(2 * PIECE + 5) });
  const got = await previewBytes(r.deps, '/a.png', always);
  assert.equal(r.seen.fetches.length, 0, 'no HTTP request for the body');
  assert.equal(got.road, 'pieces');
  assert.equal(got.data, b64(file(2 * PIECE + 5)), 'the pieces concatenate into the file');
  assert.deepEqual(r.seen.pieces.map((p) => [p.offset, p.length, p.revision, p.sealed]), [[0, PIECE, undefined, true], [PIECE, PIECE, 'v1', true], [2 * PIECE, PIECE, 'v1', true]], 'one constant piece');
});

test('a sealed socket with an https door that redirects: the fetch refuses any redirect, so no body is fetched in clear, and the pieces serve it', async () => {
  const r = rig({ sealed: true, url: 'https://gw/dl?x', door: new TypeError('Failed to fetch (redirect)') });
  const got = await previewBytes(r.deps, '/a.png', always);
  assert.equal(r.seen.fetches.length, 1);
  assert.equal(r.seen.fetches[0]!.init.redirect, 'error', 'a redirect is an error, never followed');
  assert.equal(got.road, 'pieces');
  assert.equal(r.seen.pieces[0]!.sealed, true);
});

test('unsealed: the door first, its bytes as base64, no pieces', async () => {
  const r = rig();
  const got = await previewBytes(r.deps, '/a.png', always);
  assert.equal(got.road, 'door');
  assert.equal(got.data, b64(file(10)));
  assert.equal(r.seen.pieces.length, 0);
});

test('the door does not answer: a network failure, or no response within FIRST_BYTE_MS (aborted first): the pieces', async () => {
  const failed = rig({ door: new TypeError('Failed to fetch') });
  assert.equal((await previewBytes(failed.deps, '/a.png', always)).road, 'pieces');
  const slow = rig({ door: 'hang' });
  const p = previewBytes(slow.deps, '/a.png', always);
  await slow.firstFetch; // the door's request is out and its first-byte timer armed: the fact, not a clock
  assert.equal(slow.seen.pieces.length, 0, `nothing on the other road before ${FIRST_BYTE_MS} ms`);
  slow.fireTimers();
  const got = await p;
  assert.equal(got.road, 'pieces');
  assert.equal(slow.seen.aborted, 1, 'the door\'s request was aborted before the pieces started');
});

test('the door REFUSES: its word is shown, never the other road; a 403 gets one fresh signature first', async () => {
  for (const status of [404, 416]) {
    const r = rig({ door: status });
    await assert.rejects(previewBytes(r.deps, '/a.png', always), (e: unknown) => e instanceof DoorRefused && e.status === status);
    assert.equal(r.seen.pieces.length, 0, `${status}: no pieces`);
    assert.equal(r.seen.signed, 1);
  }
  const r = rig({ door: 403 });
  await assert.rejects(previewBytes(r.deps, '/a.png', always), (e: unknown) => e instanceof DoorRefused && e.status === 403);
  assert.equal(r.seen.signed, 2, 'signed again once');
  assert.equal(r.seen.fetches.length, 2);
  assert.equal(r.seen.pieces.length, 0);
});

test('a file that changes between pieces is refused by name, never stitched', async () => {
  const r = rig({ sealed: true, bytes: file(PIECE + 1), changeAt: 1 });
  await assert.rejects(previewBytes(r.deps, '/a.png', always), /the file changed while it was read/u);
});

test('ONE piece in flight across every transfer: two reads at once alternate, never overlap', async () => {
  const bytes = file(3 * PIECE);
  // Each piece is held until the test lets it go: while one is held, no other piece may have been asked for.
  const held: { path: string; release: () => void }[] = [];
  const deps: FileBytesDeps = {
    isSealed: () => true, doorUrl: async () => ({ url: 'http://gw/dl' }), lane: createLane(),
    range: (path, offset, length) => new Promise((ok) => held.push({ path, release: () => ok({ data: b64(bytes.subarray(offset, offset + length)), offset, size: bytes.length, revision: 'v', name: 'x' }) })),
  };
  const turn = () => new Promise<void>((ok) => setImmediate(ok)); // one turn of the event loop, no clock
  const reads = Promise.all([readPieces(deps, '/a', always), readPieces(deps, '/b', always)]);
  const order: string[] = [];
  for (let released = 0; held.length || released < 2; released++) {
    if (released > 40) break;
    for (let i = 0; i < 50 && !held.length; i++) await turn();
    assert.equal(held.length, 1, `exactly one piece asked for at a time (after ${released} released)`);
    const h = held.shift()!;
    order.push(h.path);
    h.release();
    for (let i = 0; i < 5; i++) await turn();
    assert.ok(held.length <= 1, 'never two pieces at once');
  }
  const [a, b] = await reads;
  for (let i = 0; i + 1 < order.length && i < 8; i += 2) assert.deepEqual(order.slice(i, i + 2), ['/a', '/b'], 'the two reads alternate on the one lane');
  assert.equal(a.data, b64(bytes));
  assert.equal(b.data, b64(bytes));
});

test('an empty file is one empty piece', async () => {
  const r = rig({ sealed: true, bytes: new Uint8Array(0) });
  const got = await previewBytes(r.deps, '/a.png', always);
  assert.equal(got.data, '');
  assert.equal(r.seen.pieces.length, 1);
});

test('over the gateway\'s ceiling (50 MB): the door\'s preview is refused by name from its headers, before the body, and never falls back', async () => {
  const r = rig();
  r.deps.fetch = (async (_u: string, init: RequestInit) => {
    r.seen.fetches.push({ url: _u, init });
    init.signal?.addEventListener('abort', () => { r.seen.aborted++; });
    return new Response(new ReadableStream({ pull: () => assert.fail('the body is never read') }), { status: 200, headers: { 'content-length': String(CEILING + 1) } });
  }) as typeof fetch;
  await assert.rejects(previewBytes(r.deps, '/huge.png', always), new RegExp(`File too large: ${CEILING + 1} bytes \\(max ${CEILING}\\)`, 'u'));
  assert.equal(r.seen.aborted, 1, 'the door\'s request ended');
  assert.equal(r.seen.pieces.length, 0, 'never the other road');
});

test('a door that stops sending mid-body is a FAILURE, said, not a reason for the other road', async () => {
  const r = rig();
  let stallTimer: (() => void) | null = null;
  r.deps.setTimer = (fn, ms) => { if (ms !== FIRST_BYTE_MS) stallTimer = fn; return 1; };
  r.deps.fetch = (async () => new Response(new ReadableStream({ start(c) { c.enqueue(new Uint8Array([1, 2])); } }), { status: 200 })) as typeof fetch;
  const p = previewBytes(r.deps, '/a.png', always);
  for (let i = 0; i < 50 && !stallTimer; i++) await new Promise<void>((ok) => setImmediate(ok));
  for (let i = 0; i < 50; i++) { await new Promise<void>((ok) => setImmediate(ok)); }
  assert.ok(stallTimer, 'the body is read under a stall watchdog');
  stallTimer!();
  await assert.rejects(p, /the download door stopped sending/u);
  assert.equal(r.seen.pieces.length, 0);
});

test('a preview the person left stops its read: no further piece is asked for', async () => {
  const r = rig({ sealed: true, bytes: file(3 * PIECE) });
  let wanted = true;
  const range = r.deps.range;
  r.deps.range = async (...a) => { const p = await range(...a); wanted = false; return p; };
  await assert.rejects(previewBytes(r.deps, '/a.png', () => wanted), (e: unknown) => e instanceof Left);
  assert.equal(r.seen.pieces.length, 1, 'the read stopped after the piece in flight');
});

test('the lane follows the piece call\'s own promise: the next piece starts only when it settled (its answer or its timer)', async () => {
  const asked: string[] = [];
  let settleA!: (fail: boolean) => void;
  const bytes = file(PIECE * 2);
  const deps: FileBytesDeps = {
    isSealed: () => true, doorUrl: async () => ({ url: 'http://gw/dl' }), lane: createLane(),
    range: (p, offset, length) => {
      asked.push(`range ${p}`);
      const piece = { data: b64(bytes.subarray(offset, offset + length)), offset, size: bytes.length, revision: 'v', name: 'x' };
      return p === '/a' && asked.length === 1 ? new Promise((ok, no) => { settleA = (fail) => (fail ? no(new Error('request timeout')) : ok(piece)); }) : Promise.resolve(piece);
    },
  };
  const a = readPieces(deps, '/a', always);
  const b = readPieces(deps, '/b', always);
  const turn = () => new Promise<void>((ok) => setImmediate(ok));
  for (let i = 0; i < 50 && !settleA; i++) await turn();
  for (let i = 0; i < 20; i++) await turn();
  assert.deepEqual(asked, ['range /a'], 'while /a\'s call is unsettled, nothing else is on the wire');
  settleA(true); // its own timer
  await assert.rejects(a, /a piece of the file was not read: request timeout/u);
  assert.equal((await b).data, b64(bytes));
  assert.equal(asked[1], 'range /b', 'the next piece only after the call settled');
});

test('an empty piece before the end is refused, never a short file (reviewer note 42)', async () => {
  const deps: FileBytesDeps = {
    isSealed: () => true, doorUrl: async () => ({ url: 'http://gw/dl' }), lane: createLane(),
    range: async (_p, offset) => ({ data: offset ? '' : b64(file(PIECE)), offset, size: 2 * PIECE, revision: 'v', name: 'x' }),
  };
  await assert.rejects(readPieces(deps, '/x', always), /the file changed while it was read/u);
});

test('the piece is one constant from the lowest supported rate: 128,000 B on the wire, 5 s at 25 KiB/s, inside the 6 s timer', () => {
  const wire = Math.ceil(PIECE / 3) * 4;
  assert.equal(PIECE % 3, 0, 'the pieces concatenate as base64');
  assert.equal(wire, 128_000);
  assert.equal(wire / LOWEST_RATE * 1000, PIECE_WAIT_MS);
  assert.ok(PIECE_WAIT_MS < 6000, 'inside the client\'s 6 s');
  assert.ok(wire / (250 * 1024) < 1, 'within 1 s at 250 KiB/s');
  assert.equal(Math.ceil(8 * 1024 * 1024 / PIECE), 88, 'the cost: an 8 MiB file is 88 pieces');
});

test('a preview left while it waited for the lane sends nothing (validator note 39 (1))', async () => {
  const asked: string[] = [];
  let releaseA!: () => void;
  let wantedB = true;
  const piece = (offset: number) => ({ data: b64(file(10)), offset, size: 10, revision: 'v', name: 'x' });
  const deps: FileBytesDeps = {
    isSealed: () => true, doorUrl: async () => ({ url: 'http://gw/dl' }), lane: createLane(),
    range: (p, offset) => { asked.push(p); return p === '/a' ? new Promise((ok) => { releaseA = () => ok(piece(offset)); }) : Promise.resolve(piece(offset)); },
  };
  const a = readPieces(deps, '/a', always);
  const b = readPieces(deps, '/b', () => wantedB, true);
  const turn = () => new Promise<void>((ok) => setImmediate(ok));
  for (let i = 0; i < 50 && !asked.length; i++) await turn();
  wantedB = false; // left while queued behind /a
  releaseA();
  await a;
  await assert.rejects(b, (e: unknown) => e instanceof Left);
  assert.deepEqual(asked, ['/a'], 'the left preview\'s piece was never asked for');
});

test('a preview left while its door URL is being signed sends nothing to either road (validator note 56)', async () => {
  for (const sealed of [false, true]) {
    const r = rig({ sealed });
    let wanted = true;
    const sign = r.deps.doorUrl;
    r.deps.doorUrl = async (path) => { const u = await sign(path); wanted = false; return u; };
    await assert.rejects(previewBytes(r.deps, '/a.png', () => wanted), (e: unknown) => e instanceof Left);
    assert.equal(r.seen.fetches.length, 0, `sealed=${sealed}: zero door requests`);
    assert.equal(r.seen.pieces.length, 0, `sealed=${sealed}: zero pieces`);
  }
});

test('a preview left at the door\'s headers, or during the 403\'s fresh signature, asks nothing more (validator note 56)', async () => {
  const atHeaders = rig({ door: new TypeError('Failed to fetch') });
  let wanted = true;
  const fetchOnce = atHeaders.deps.fetch!;
  atHeaders.deps.fetch = (async (u: string, init: RequestInit) => { wanted = false; return fetchOnce(u, init); }) as typeof fetch;
  await assert.rejects(previewBytes(atHeaders.deps, '/a.png', () => wanted), (e: unknown) => e instanceof Left);
  assert.equal(atHeaders.seen.pieces.length, 0, 'the failed door does not start the pieces for a left preview');

  const refused = rig({ door: 403 });
  let wanted2 = true;
  const sign = refused.deps.doorUrl;
  refused.deps.doorUrl = async (path) => { const u = await sign(path); if (refused.seen.signed === 2) wanted2 = false; return u; };
  await assert.rejects(previewBytes(refused.deps, '/a.png', () => wanted2), (e: unknown) => e instanceof Left);
  assert.equal(refused.seen.fetches.length, 1, 'no second door request after the re-sign');
  assert.equal(refused.seen.pieces.length, 0);
});

test('the lane is one per connection (reviewer note 57): two reads on two connections do not wait; two on one take turns', async () => {
  const held: string[] = [];
  const pieced = (name: string, lane: FileBytesDeps['lane']): FileBytesDeps => ({
    isSealed: () => true, doorUrl: async () => ({ url: 'http://gw/dl' }), lane,
    range: (p) => { held.push(`${name}${p}`); return new Promise(() => {}); }, // a piece that never answers (a stalled gateway)
  });
  const turn = () => new Promise<void>((ok) => setImmediate(ok));
  const a = pieced('A', createLane()), b = pieced('B', createLane());
  void readPieces(a, '/x', always); void readPieces(a, '/y', always); void readPieces(b, '/z', always);
  for (let i = 0; i < 20; i++) await turn();
  assert.deepEqual(held.sort(), ['A/x', 'B/z'], 'B is not held behind A\'s stalled piece; A\'s second read waits for its first');
});

test('a preview left during its LAST piece returns as left, never as bytes (validator note 70)', async () => {
  const r = rig({ sealed: true, bytes: file(10) });
  let wanted = true;
  const range = r.deps.range;
  r.deps.range = async (...a) => { const p = await range(...a); wanted = false; return p; };
  await assert.rejects(previewBytes(r.deps, '/a.png', () => wanted), (e: unknown) => e instanceof Left);
  assert.equal(r.seen.pieces.length, 1);
});

test('a preview left after a successful door response\'s headers reads no body (reviewer note on 8b7c40fb)', async () => {
  const r = rig();
  let wanted = true;
  r.deps.fetch = (async (_u: string, init: RequestInit) => {
    init.signal?.addEventListener('abort', () => { r.seen.aborted++; });
    wanted = false;
    return new Response(new ReadableStream({ pull: () => assert.fail('the body is never read') }), { status: 200 });
  }) as typeof fetch;
  await assert.rejects(previewBytes(r.deps, '/a.png', () => wanted), (e: unknown) => e instanceof Left);
  assert.equal(r.seen.aborted, 1, 'the door\'s request ended');
  assert.equal(r.seen.pieces.length, 0);
});

test('a preview left before the door\'s end of body returns as left, never as bytes (validator note 70)', async () => {
  const r = rig();
  let wanted = true, pulls = 0;
  r.deps.fetch = (async () => new Response(new ReadableStream({
    pull(c) { if (pulls++ === 0) c.enqueue(new Uint8Array([1, 2])); else { wanted = false; c.close(); } },
  }, { highWaterMark: 0 }), { status: 200 })) as typeof fetch; // pulled only when read: the leave lands at the end
  await assert.rejects(previewBytes(r.deps, '/a.png', () => wanted), (e: unknown) => e instanceof Left);
  assert.equal(r.seen.pieces.length, 0);
});
