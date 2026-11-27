import test from 'node:test';
import assert from 'node:assert/strict';
import { uploadFile, UploadCancelled, UploadFailed, type UploadApi } from './http-upload.ts';
import { createTransferSlots } from './transfer-slots.ts';

// A fake gateway with the server's rules (src-tauri/src/server/upload.rs):
// only the next offset is accepted, a 409 names where to resume, the last
// byte commits with 201. `faults` lets a test cut the connection.
function gateway(size: number, opts: { chunk?: number } = {}) {
  const chunk = opts.chunk ?? 4;
  const g = {
    bytes: [] as number[],
    received: 0,
    committed: false,
    aborted: false,
    urlSerial: 0,
    begins: 0,
    puts: [] as { offset: number; len: number }[],
    /** Called before each PUT is answered; return 'drop' to fail it as a network error
     * after keeping `keep` of its bytes, as a cut body does on the server. */
    fault: null as null | ((n: number) => { drop: true; keep: number } | null),
    api: null as unknown as UploadApi,
    fetch: null as unknown as typeof fetch,
  };
  g.api = {
    begin: async (_path, s) => { assert.equal(s, size); g.begins += 1; return { id: 'u1', url: `http://gw/up/u1?v=${g.urlSerial++}`, chunk, received: 0 }; },
    resume: async (id) => {
      assert.equal(id, 'u1');
      // The server's receipt (reviewer P1-R1): a committed upload answers done.
      if (g.committed) return { url: '', received: size, done: true };
      return { url: `http://gw/up/u1?v=${g.urlSerial++}`, received: g.received };
    },
    abort: async () => { g.aborted = true; g.bytes = []; return { ok: true }; },
  };
  g.fetch = (async (url: string, init: RequestInit) => {
    assert.equal(init.method, 'PUT');
    if (g.aborted) return new Response(null, { status: 403 });
    const offset = Number((init.headers as Record<string, string>)['Upload-Offset']);
    const body = new Uint8Array(await new Response(init.body as BodyInit).arrayBuffer());
    g.puts.push({ offset, len: body.length });
    const f = g.fault?.(g.puts.length);
    if (f) {
      if (offset === g.received) { g.bytes.push(...body.slice(0, f.keep)); g.received += f.keep; }
      if (g.received === size) g.committed = true; // the commit happened; only the answer is lost
      throw new TypeError('Failed to fetch');
    }
    if (offset !== g.received) return new Response(null, { status: 409, headers: { 'Upload-Offset': String(g.received) } });
    g.bytes.push(...body);
    g.received += body.length;
    if (g.received === size) g.committed = true;
    return new Response(null, { status: g.committed ? 201 : 204, headers: { 'Upload-Offset': String(g.received) } });
  }) as unknown as typeof fetch;
  return g;
}

const file = (n: number) => Uint8Array.from({ length: n }, (_, i) => i % 251);
const sourceOf = (bytes: Uint8Array) => async (start: number, end: number) => bytes.slice(start, end);
const noSleep = async () => {};

test('the file goes in chunks, and progress moves by the bytes the server holds', async () => {
  const src = file(10);
  const g = gateway(10);
  const seen: [number, number][] = [];
  await uploadFile({ dest: '/w/a.bin', size: 10, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep,
    onProgress: (sent, total) => seen.push([sent, total]) });
  assert.deepEqual(g.puts, [{ offset: 0, len: 4 }, { offset: 4, len: 4 }, { offset: 8, len: 2 }]);
  assert.deepEqual(seen, [[0, 10], [4, 10], [8, 10], [10, 10]]);
  assert.ok(g.committed);
  assert.deepEqual(g.bytes, [...src]);
});

test('a dropped connection resumes from what the server kept and completes', async () => {
  const src = file(10);
  const g = gateway(10);
  g.fault = (n) => (n === 2 ? { drop: true, keep: 1 } : null); // the second chunk dies after 1 byte
  const seen: number[] = [];
  await uploadFile({ dest: '/w/a.bin', size: 10, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep,
    onProgress: (sent) => seen.push(sent) });
  assert.deepEqual(g.puts.map((p) => p.offset), [0, 4, 5, 9], 'resumed at the 5th byte, not from zero');
  assert.deepEqual(seen, [0, 4, 5, 9, 10], 'progress never goes back');
  assert.ok(g.committed);
  assert.deepEqual(g.bytes, [...src]);
  assert.equal(g.urlSerial, 2, 'the resume minted a fresh URL');
});

test('a 409 moves to the offset the server names', async () => {
  const src = file(6);
  const g = gateway(6);
  g.received = 0;
  let first = true;
  const fetch409 = (async (url: string, init: RequestInit) => {
    if (first) { first = false; g.bytes.push(...src.slice(0, 4)); g.received = 4; } // an earlier PUT the client never heard back from
    return g.fetch(url, init);
  }) as unknown as typeof fetch;
  await uploadFile({ dest: '/w/a', size: 6, source: sourceOf(src), api: g.api, fetch: fetch409, sleep: noSleep });
  assert.deepEqual(g.puts.map((p) => p.offset), [0, 4]);
  assert.deepEqual(g.bytes, [...src]);
});

test('repeated failures with no progress fail naming the reason, and a retry resumes the same upload', async () => {
  const src = file(8);
  const g = gateway(8);
  g.fault = (n) => (n >= 2 ? { drop: true, keep: 0 } : null);
  const err = await uploadFile({ dest: '/w/a', size: 8, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep, maxStalls: 3 })
    .then(() => null, (e) => e);
  assert.ok(err instanceof UploadFailed, String(err));
  assert.equal(err.id, 'u1');
  assert.match(err.message, /Failed to fetch/);
  assert.equal(g.received, 4);
  g.fault = null;
  await uploadFile({ dest: '/w/a', size: 8, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep, resumeId: err.id });
  assert.ok(g.committed);
  assert.deepEqual(g.bytes, [...src]);
});

test('cancel stops sending and aborts the upload on the server', async () => {
  const src = file(12);
  const g = gateway(12);
  const ctl = new AbortController();
  const err = await uploadFile({ dest: '/w/a', size: 12, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep,
    signal: ctl.signal, onProgress: (sent) => { if (sent === 4) ctl.abort(); } }).then(() => null, (e) => e);
  assert.ok(err instanceof UploadCancelled, String(err));
  assert.ok(g.aborted, 'the server was told, so it removes the part file');
  assert.equal(g.puts.length, 1, 'no chunk after the cancel');
  assert.ok(!g.committed);
});

test('an empty file is done at begin', async () => {
  let fetched = false;
  const api: UploadApi = {
    begin: async () => ({ id: 'e', url: '', chunk: 4, received: 0, done: true }),
    resume: async () => { throw new Error('no'); }, abort: async () => ({}),
  };
  const seen: number[] = [];
  await uploadFile({ dest: '/w/e', size: 0, source: async () => new Uint8Array(), api,
    fetch: (async () => { fetched = true; }) as unknown as typeof fetch, onProgress: (s, t) => seen.push(s, t) });
  assert.equal(fetched, false);
  assert.deepEqual(seen, [0, 0]);
});

test('a committed last chunk whose answer is lost resumes to done: no re-send, no new begin (reviewer P1-R1)', async () => {
  const src = file(8);
  const g = gateway(8);
  g.fault = (n) => (n === 2 ? { drop: true, keep: 4 } : null); // the last chunk lands and commits; its 201 is lost
  const seen: number[] = [];
  await uploadFile({ dest: '/w/a', size: 8, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep, onProgress: (sent) => seen.push(sent) });
  assert.ok(g.committed);
  assert.deepEqual(g.bytes, [...src]);
  assert.equal(g.puts.length, 2, 'nothing is sent again');
  assert.equal(g.begins, 1, 'and nothing begins again');
  assert.equal(seen.at(-1), 8, 'the line ends complete');
});

test('a Retry of an upload that had committed resolves at once (reviewer P1-R1)', async () => {
  const src = file(4);
  const g = gateway(4);
  g.fault = () => ({ drop: true, keep: 4 });
  // Committed on the first PUT, then every answer lost until the budget ends:
  // the stall path asks resume, which says done.
  await uploadFile({ dest: '/w/a', size: 4, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep });
  const puts = g.puts.length;
  await uploadFile({ dest: '/w/a', size: 4, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep, resumeId: 'u1' });
  assert.equal(g.puts.length, puts, 'the retry sends nothing');
  assert.equal(g.begins, 1);
});

test('a 409 that names the same offset again is a stall: bounded, backed off, then UploadFailed (reviewer P2-R2)', async () => {
  const src = file(8);
  const g = gateway(8);
  let puts = 0;
  const sleeps: number[] = [];
  // The server's answer when the part's name is no longer the file begin
  // created: 409 naming where it stands, which never moves.
  const stuck = (async () => { puts += 1; return new Response(null, { status: 409, headers: { 'Upload-Offset': '0' } }); }) as unknown as typeof fetch;
  const err = await uploadFile({ dest: '/w/a', size: 8, source: sourceOf(src), api: g.api, fetch: stuck,
    sleep: async (ms) => { sleeps.push(ms); }, maxStalls: 3 }).then(() => null, (e) => e);
  assert.ok(err instanceof UploadFailed, String(err));
  assert.match(err.message, /409/);
  assert.equal(puts, 3, 'one request per attempt, never a loop');
  assert.equal(sleeps.length, 2, 'with the retry delay between attempts');
});

test('every byte held is not done: only the server s 201 or done is (reviewer P1-R1, no inference from the count)', async () => {
  const src = file(4);
  let puts = 0;
  const api: UploadApi = {
    begin: async () => ({ id: 'u1', url: 'http://gw/up/u1', chunk: 4, received: 0 }),
    // The server holds all four bytes but has not committed them.
    resume: async () => ({ url: 'http://gw/up/u1', received: 4 }),
    abort: async () => ({}),
  };
  const lost = (async () => { puts += 1; throw new TypeError('Failed to fetch'); }) as unknown as typeof fetch;
  const err = await uploadFile({ dest: '/w/a', size: 4, source: sourceOf(src), api, fetch: lost, sleep: noSleep, maxStalls: 3 })
    .then(() => null, (e) => e);
  assert.ok(err instanceof UploadFailed, `not reported done: ${String(err)}`);
  assert.equal(err.id, 'u1', 'and a Retry can still ask the same upload');
  assert.equal(puts, 1, 'the bytes are not sent again');
});

// Board #134 (leader note 2): an upload holds a transfer slot from BEFORE its session is begun (the session
// and its signed URL expire) until it ends, whichever way.
test('an upload waits for a slot before it begins a session, and frees the slot when it ends', async () => {
  const src = file(10);
  const g = gateway(10);
  const slots = createTransferSlots(1);
  const held = await slots.acquire();
  let waited = 0;
  const run = uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(src), api: g.api, fetch: g.fetch, sleep: noSleep, slots, onWaiting: () => { waited += 1; } });
  await new Promise((r) => setImmediate(r));
  assert.equal(waited, 1, 'told it waits');
  assert.equal(g.begins, 0, 'no session while it waits');
  held();
  await run;
  assert.equal(g.begins, 1);
  assert.equal(g.committed, true);
  assert.equal(slots.running, 0, 'the slot is free again');
});

test('an upload cancelled while it waits throws UploadCancelled and never begins', async () => {
  const g = gateway(10);
  const slots = createTransferSlots(1);
  await slots.acquire();
  const control = new AbortController();
  const run = uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, signal: control.signal });
  control.abort();
  await assert.rejects(run, UploadCancelled);
  assert.equal(g.begins, 0);
  assert.equal(slots.waiting, 0);
});

test('a failed upload frees its slot', async () => {
  const g = gateway(10);
  g.fault = () => ({ drop: true, keep: 0 });
  const slots = createTransferSlots(1);
  await assert.rejects(uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, maxStalls: 2 }), UploadFailed);
  assert.equal(slots.running, 0);
});

// Reviewer #134 R1 (validator's probe, note 25; leader note 28): Cancel has one meaning for uploads. A
// WAITING Retry of an existing server session is cancelled by aborting that session, as a running Cancel
// does; it is never resumed. A fresh waiting upload has no session and aborts nothing (test above).
test('Cancel on a waiting Retry aborts its existing session and never resumes it', async () => {
  const slots = createTransferSlots(1);
  const held = await slots.acquire();
  const control = new AbortController();
  const calls: string[] = [];
  const api: UploadApi = {
    begin: async () => { calls.push('begin'); throw new Error('unexpected'); },
    resume: async (id) => { calls.push(`resume ${id}`); return { url: 'http://g/up/x', received: 3 }; },
    abort: async (id) => { calls.push(`abort ${id}`); return {}; },
  };
  const run = uploadFile({ dest: '/d/a.txt', size: 10, source: async () => new Blob(['abc']), api, resumeId: 'kept-session', slots, signal: control.signal });
  assert.equal(slots.waiting, 1);
  control.abort();
  await assert.rejects(run, UploadCancelled);
  held();
  assert.deepEqual(calls, ['abort kept-session']);
});

// Board #184: an upload whose connection is down waits for the login (`online`, whenOnline) BEFORE it holds
// a transfer slot or begins; a cancel during that wait is UploadCancelled; a wait that fails is its error.
const loginGate = () => {
  let up!: () => void, down!: (e: Error) => void;
  const wait = new Promise<void>((resolve, reject) => { up = resolve; down = reject; });
  return { up, down, online: (signal?: AbortSignal, onWaiting?: () => void) => {
    onWaiting?.();
    return new Promise<void>((resolve, reject) => {
      signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')), { once: true });
      wait.then(resolve, reject);
    });
  } };
};
test('#184: an upload waits for the connection before it holds a slot or begins, then runs', async () => {
  const g = gateway(10), slots = createTransferSlots(1), login = loginGate();
  let told = 0;
  const run = uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, online: login.online, onWaitingConnection: () => { told += 1; } });
  await new Promise((r) => setImmediate(r));
  assert.equal(told, 1, 'told it waits for the connection');
  assert.equal(slots.running, 0, 'no slot is held while offline');
  assert.equal(g.begins, 0, 'nothing begun');
  login.up();
  await run;
  assert.equal(g.committed, true);
  assert.equal(slots.running, 0);
});
test('#184: a cancel during the connection wait is UploadCancelled, and nothing is begun', async () => {
  const g = gateway(10), slots = createTransferSlots(1), login = loginGate(), control = new AbortController();
  const run = uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, signal: control.signal, online: login.online });
  control.abort();
  await assert.rejects(run, UploadCancelled);
  assert.equal(g.begins, 0);
  assert.equal(slots.running, 0);
});
test('#184: a connection that does not come back fails the upload with its error, and nothing is begun', async () => {
  const g = gateway(10), slots = createTransferSlots(1), login = loginGate();
  const run = uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, online: login.online });
  login.down(Object.assign(new Error('not connected'), { code: 'DISCONNECTED' }));
  await assert.rejects(run, /not connected/u);
  assert.equal(g.begins, 0);
});
test('#184 (validator-2 note 13): a login and a cancel in the same turn: UploadCancelled, and no begin or abort is sent', async () => {
  const { whenOnline } = await import('../core/login-caps.ts');
  let login!: (c: string[]) => void;
  const client = { getCaps: () => undefined, whenCaps: () => new Promise<string[]>((r) => { login = r; }) };
  const g = gateway(10), slots = createTransferSlots(1), control = new AbortController();
  const run = uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, signal: control.signal,
    online: (signal, onWaiting) => whenOnline(client, signal, onWaiting) });
  login([]); control.abort();
  await assert.rejects(run, UploadCancelled);
  assert.equal(g.begins, 0, 'no begin');
  assert.equal(g.aborted, false, 'no abort either: nothing was begun');
  assert.equal(slots.running, 0);
});
test('#184 (validator-2 note 19): a cancel in the microtask after the wait returned: UploadCancelled, no begin', async () => {
  const g = gateway(10), slots = createTransferSlots(1), control = new AbortController();
  // The wait resolves; the cancel lands one microtask later, after the helper's own check, before uploadFile resumes.
  const online = () => { const done = Promise.resolve(); void done.then(() => control.abort()); return done; };
  const run = uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, signal: control.signal, online });
  await assert.rejects(run, UploadCancelled);
  assert.equal(g.begins, 0, 'no begin');
  assert.equal(g.aborted, false, 'no abort');
  assert.equal(slots.running, 0);
});

// Board #185 (validator-2, 2026-11-27 11:46, measured on 0df8fce8 and ffe4ef84): the real FIFO limiter GRANTS the
// slot to a waiting upload when the holder releases; a cancel that lands before the waiter's continuation runs
// must still start nothing. The granted slot is given back first; a Retry aborts its known session (#134 R1).
test('#185: a cancel between the slot grant and the waiter\u2019s continuation begins nothing, and the slot goes to the next', async () => {
  const g = gateway(10), slots = createTransferSlots(1), control = new AbortController();
  const held = await slots.acquire();
  const run = uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, signal: control.signal });
  assert.equal(slots.waiting, 1, 'control: it waits in line');
  const next = slots.acquire();  // a third transfer, behind it
  held();                        // the grant: the slot is the waiter's now
  control.abort();               // ...and its job retires before its continuation runs
  await assert.rejects(run, UploadCancelled);
  assert.equal(g.begins, 0, 'no session begun');
  assert.equal(g.aborted, false, 'and none to abort');
  const release = await next;    // the slot went on to the next in line
  assert.equal(slots.running, 1); release(); assert.equal(slots.running, 0);
});
test('#185: the same handoff for a Retry aborts its known session once and never resumes it', async () => {
  const slots = createTransferSlots(1), control = new AbortController(), calls: string[] = [];
  const api: UploadApi = {
    begin: async () => { calls.push('begin'); throw new Error('unexpected'); },
    resume: async (id) => { calls.push(`resume ${id}`); return { url: 'http://g/up/x', received: 3 }; },
    abort: async (id) => { calls.push(`abort ${id}`); return {}; },
  };
  const held = await slots.acquire();
  const run = uploadFile({ dest: '/d/a.txt', size: 10, source: async () => new Blob(['abc']), api, resumeId: 'kept-session', slots, signal: control.signal });
  held(); control.abort();
  await assert.rejects(run, UploadCancelled);
  assert.deepEqual(calls, ['abort kept-session']);
  assert.equal(slots.running, 0, 'the granted slot was given back');
});
test('#185: an upload already cancelled when it is called, with a slot free, begins nothing', async () => {
  const g = gateway(10), slots = createTransferSlots(1), control = new AbortController();
  control.abort();
  await assert.rejects(uploadFile({ dest: '/d/a.bin', size: 10, source: sourceOf(file(10)), api: g.api, fetch: g.fetch, sleep: noSleep, slots, signal: control.signal }), UploadCancelled);
  assert.equal(g.begins, 0);
  assert.equal(g.aborted, false);
  assert.equal(slots.running, 0);
});
