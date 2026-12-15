// Board #302: the client's breaker on a socket that stays OPEN. Acceptance 1: after a SILENT drop (no frame arrives),
// the client closes the dead socket while the Hub's own polls keep a request pending, as it already does when nothing
// is pending. Acceptance 3: a slow but LIVE link is not torn down (frames still arriving; a call that declared a long
// timer still pending). The real connection over the fixture's fake socket (the plain road), the Hub's three polls
// through the real `single` and `poll` at the Hub's periods (Hub.svelte: roster 5 s, activity 5 s, log 10 s: loadFeed
// reads hub_log), and a clock the row owns. The owner's paste (#266's diagnostic, 12-14 22:36): 33 s and then 46 s
// without one inbound frame, the socket still OPEN.
import test from 'node:test';
import assert from 'node:assert/strict';
import { FakeE2eServer, MockWebSocket, handshake, handshakePlain, installDoubles, withWebCrypto } from './connection.fixture.ts';

installDoubles();
const { createConnection } = await import('./connection.ts');
const { single, poll } = await import('./poll.ts');
const { createReconnectMachine } = await import('../app/reconnect.ts');

// The owned clock moves in steps; between steps every continuation the step released runs (no timer of its own).
const STEP_MS = 100;
const PASTE_SILENCE_MS = 46_000;
const drain = async () => { for (let i = 0; i < 50; i++) await Promise.resolve(); };

type Rig = { c: ReturnType<typeof createConnection>; socket: MockWebSocket; told: () => boolean; tick: (ms: number) => void };

async function rig(t: import('node:test').TestContext, polls: boolean): Promise<Rig> {
  t.mock.timers.enable({ apis: ['setTimeout', 'setInterval', 'Date'], now: 0 });
  const c = createConnection();
  t.after(() => c.dispose());
  let told = false;
  c.setOnDisconnect(() => { told = true; });
  const socket = await handshakePlain(c, 'ws://silent.test/ws', 'tok');
  const read = (method: string) => single(() => c.call(method));
  const stops = polls ? [poll(read('hub_agents').tick, 5000), poll(read('hub_activity').tick, 5000), poll(read('hub_log').tick, 10000)] : [];
  t.after(() => stops.forEach((stop) => stop()));
  return { c, socket, told: () => told, tick: (ms) => t.mock.timers.tick(ms) };
}

/** Move the owned clock by `ms` (or until `done`: by default the socket is closed), running `each` before every step. */
async function run(r: Rig, ms: number, each: (at: number) => void = () => {}, done: () => boolean = () => r.socket.closed > 0) {
  for (let at = 0; at < ms && !done(); at += STEP_MS) {
    each(at);
    r.tick(STEP_MS);
    await drain();
  }
}

/** The request ids the socket received for `method`, in wire order. */
const idsOf = (socket: MockWebSocket, method: string) => socket.texts().filter((q) => q.method === method).map((q) => q.id as number);

for (const polls of [true, false]) test(`a socket silent for the paste's 46 s is closed by the client${polls ? ' while the Hub polls' : ' (the control: no request pending)'}`, async (t) => {
  const r = await rig(t, polls);
  // From here on nothing arrives: the path is dead and the socket says OPEN.
  await run(r, PASTE_SILENCE_MS);
  assert.equal(r.socket.closed, 1, 'the client closed the silent socket');
  assert.equal(r.told(), true, 'and asked for recovery');
});

test('frames still arriving while the polls expire: the link is slow, not dead, and is kept', async (t) => {
  const r = await rig(t, true);
  // A push every 2 s (a pane's output); no request is ever answered.
  await run(r, PASTE_SILENCE_MS, (at) => { if (at % 2000 === 0) r.socket.message({ method: 'pane_output', params: { target: 'unwatched:0.0', content: '' } }); });
  assert.equal(r.socket.closed, 0, 'not closed');
  assert.equal(r.told(), false);
});

test('a call that declared a long timer still pending while small calls expire in silence: kept, its answer arrives and a later call is answered', async (t) => {
  const r = await rig(t, true);
  const piece = r.c.call<{ ok: boolean }>('fs_download_range', { path: '/big' }, 30_000);
  // Past the silence threshold and three expiries, the long call still inside its own timer.
  await run(r, 25_000);
  assert.equal(r.socket.closed, 0, 'not closed while the declared long call pends');
  const [id] = idsOf(r.socket, 'fs_download_range');
  r.socket.message({ id, result: { ok: true } });
  assert.deepEqual(await piece, { ok: true }, 'its answer arrives');
  const later = r.c.call<string>('hub_agents');
  await drain();
  r.socket.message({ id: idsOf(r.socket, 'hub_agents').at(-1), result: 'answered' });
  assert.equal(await later, 'answered', 'and a later call is answered on the same socket');
  assert.equal(r.socket.closed, 0);
});

// Ruling 302-1 (3): the bound is a DEFINITION (the client closes at the first instant a third consecutive expiry falls
// at or after 10 s of inbound silence, no declared long call pending) and a GENERATED figure. Generated over the two
// things that place the last frame against the Hub's poll schedule: the instant the path dies, swept across one whole
// poll cycle (10 s, the longest period), and each answer's delay on the live link before it, swept below the short
// timer (validator-2's phase, #302 note 8: three reads written 3 s after the last frame expire together before 10 s of
// silence, the count is reset, and the close comes a cycle later). Every case must close; the latest close after the
// last frame is the figure the doc states.
const CYCLE_MS = 10_000;
// The delay in the clock's own step; the instant in steps of 500 ms, which crosses every poll tick (multiples of 5 s).
const PHASE_STEP_MS = 500;
const SHORT_TIMER_MS = 6000;
const HUB_LATEST_CLOSE_MS = 19_900;
test('every placement of a silent drop under the Hub polls closes, and the latest close is the stated figure', async (t) => {
  const closes: number[] = [];
  for (let lag = 0; lag < SHORT_TIMER_MS; lag += STEP_MS) for (let phase = 0; phase < CYCLE_MS; phase += PHASE_STEP_MS) {
    const r = await rig(t, true);
    const dies = CYCLE_MS + phase;
    // Live until the path dies: each read answered `lag` after it is on the wire; an answer due after that is lost.
    // Only the calls written after the login are answered: the login's own request (no id) was answered by it
    // (validator-2, #302 note 20: answering it again made a frame no server sends).
    let seen = r.socket.texts().length, lastFrame = Date.now();
    const due: { id: number; at: number }[] = [];
    await run(r, dies + 3 * CYCLE_MS, () => {
      const now = Date.now();
      for (const q of r.socket.texts().slice(seen)) if (q.id != null) due.push({ id: q.id, at: now + lag });
      seen = r.socket.texts().length;
      while (due[0] && due[0].at <= now && now < dies) { r.socket.message({ id: due.shift()!.id, result: null }); lastFrame = now; }
    });
    assert.equal(r.socket.closed, 1, `the path dying at ${dies} ms with answers ${lag} ms late closed`);
    closes.push(Date.now() - lastFrame);
    r.c.dispose();
    t.mock.timers.reset();
  }
  const latest = Math.max(...closes);
  t.diagnostic(`latest close after the last frame: ${latest} ms (earliest ${Math.min(...closes)} ms, ${closes.length} cases)`);
  assert.equal(latest, HUB_LATEST_CLOSE_MS);
});

// Ruling 302-1 (4): recovery as its four edges, through the existing reconnect machine, on a path that is still dead
// for the first dial and back for the second: the close, the recovery request, the first dial, the first answered call.
test('after the close: recovery is asked, the first dial fails on the dead path, the second logs in, and a call is answered; the post in flight is unknown and its send again writes the same id once', async (t) => {
  const r = await rig(t, true);
  const url = 'ws://silent.test/ws';
  const edges: Partial<Record<string, number>> = {};
  const mark = (edge: string) => { edges[edge] ??= Date.now(); };
  const machine = createReconnectMachine({
    connect: (address, token, timeoutMs) => r.c.connect(address, token, timeoutMs),
    isAddressViable: () => true, noteAddressUnreachable: () => {}, classifyAddress: () => 2, addressLabels: ['LAN', 'Tailscale', 'WAN'],
    target: () => ({ address: url, token: 'tok', machineId: 'machine', alternates: [] }),
    onStateChange: () => {}, onSuccess: () => mark('logged in'), onGiveUp: () => mark('gave up'),
  });
  t.after(() => machine.cancel());
  const first = r.socket;
  r.c.setOnDisconnect(() => { if (first.closed) mark('closed'); mark('recovery asked'); machine.start(); });
  let answered = 0;
  // A post written into the dead socket and still inside its timer when the breaker closes it.
  let post: Promise<unknown> | undefined;
  await run(r, 3 * PASTE_SILENCE_MS, () => {
    if (!post && Date.now() >= 12_000) post = r.c.call('hub_post', { id: 'cid-302', body: 'B' }).catch((e: unknown) => e);
    if (first.closed) mark('closed');
    const dials = MockWebSocket.instances.slice(MockWebSocket.instances.indexOf(first) + 1);
    if (dials[0]) mark('first dial');
    const live = dials[1];
    if (!live) return;
    if (live.readyState === MockWebSocket.CONNECTING) {
      // The path is back: the plain login, as handshakePlain does it.
      live.readyState = MockWebSocket.OPEN;
      live.message({ server_nonce: '00'.repeat(16) });
      live.message({ result: { authenticated: true, machine_id: 'machine', hostname: 'machine.host' } });
      return;
    }
    const asked = live.texts().filter((q) => q.id != null);
    for (const q of asked.slice(answered)) { live.message({ id: q.id, result: null }); mark('first answered call'); }
    answered = asked.length;
  }, () => 'first answered call' in edges);
  t.diagnostic(`edges on the owned clock: ${JSON.stringify(edges)}`);
  assert.deepEqual(Object.keys(edges), ['closed', 'recovery asked', 'first dial', 'logged in', 'first answered call'], 'each edge, in this order');
  const at = (edge: string) => edges[edge] ?? Number.NaN;
  assert.ok(at('recovery asked') === at('closed') && at('first dial') >= at('recovery asked') && at('first answered call') >= at('logged in'));
  const [dead, live] = MockWebSocket.instances.slice(MockWebSocket.instances.indexOf(first) + 1);
  assert.ok(dead && live && MockWebSocket.instances.at(-1) === live, 'two dials: the dead one and the live one');
  assert.deepEqual(await post, Object.assign(new Error('3 consecutive RPC timeouts'), { code: 'DISCONNECTED', outcome: 'unknown' }), 'written, so its outcome is unknown');
  // The person's send again (#257: nothing resends by itself) goes out on the new socket under the same id, once.
  const again = r.c.call('hub_post', { id: 'cid-302', body: 'B' });
  await drain();
  const posts = (socket: MockWebSocket) => socket.texts().filter((q) => q.method === 'hub_post' && q.params.id === 'cid-302');
  assert.deepEqual([posts(first).length, posts(live).length], [1, 1], 'one write on each socket');
  live.message({ id: posts(live)[0]?.id, result: { seq: 1 } });
  assert.deepEqual(await again, { seq: 1 });
});

// Ruling 302-1 (1), validator-2 #302 note 18: #257's outcomes AS THEY ARE on main, at the two queued boundaries. A call
// whose frame is still QUEUED (its encryption held, so nothing is written) rejects 'unknown' when its own TIMER expires
// (the send may still run), and 'unsent' when its socket CLOSES first (the write step checks the socket). The sealed
// road, its one encryption held at a gate this row opens.
function holdEncrypt() {
  const real = globalThis.crypto;
  let open = () => {};
  const gate = new Promise<void>((ok) => { open = ok; });
  const subtle = new Proxy(real.subtle, {
    get(target, key) {
      const v = Reflect.get(target, key);
      if (key === 'encrypt') return async (...a: unknown[]) => { await gate; return (v as (...x: unknown[]) => unknown).apply(target, a); };
      return typeof v === 'function' ? v.bind(target) : v;
    },
  });
  Object.defineProperty(globalThis, 'crypto', { configurable: true, value: { subtle, getRandomValues: real.getRandomValues.bind(real) } });
  return () => { open(); Object.defineProperty(globalThis, 'crypto', { configurable: true, value: real }); };
}

for (const end of ['its timer expires', 'its socket closes'] as const) test(`a queued call that was never written rejects as #257 says when ${end}`, (t) => withWebCrypto(async () => {
  const c = createConnection();
  t.after(() => c.dispose());
  const socket = await handshake(c, new FakeE2eServer('tok-q', 2, 'machine-q', 'q'), 'ws://queued.test/ws', 'tok-q');
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const written = socket.sent.length;
  const release = holdEncrypt();
  try {
    const post = c.call('hub_post', { id: 'cid-302-queued', body: 'Q' }).catch((e: unknown) => e as { outcome?: string });
    await drain();
    assert.equal(socket.sent.length, written, 'queued: nothing written');
    if (end === 'its timer expires') t.mock.timers.tick(6000);
    else socket.onclose?.({ code: 1006, reason: '', wasClean: false });
    assert.equal((await post).outcome, end === 'its timer expires' ? 'unknown' : 'unsent');
  } finally { release(); }
}));

// Its price, pinned (reviewer #302 note 17, ruling 302-1 (2)(i)): while a declared long call pends on a path that has
// died, the polls' expiries past the count and the threshold do not close the socket; at the long call's OWN expiry
// (its entry is deleted before the breaker reads the pending set) the socket is closed and recovery asked.
const PIECE_MS = 30_000;
test('the price: a declared long call on a dead path holds the breaker until its own expiry, which closes the socket', async (t) => {
  const r = await rig(t, true);
  const piece = r.c.call('fs_download_range', { path: '/big' }, PIECE_MS).catch((e: unknown) => e);
  await run(r, PIECE_MS - STEP_MS);
  assert.equal(r.socket.closed, 0, 'not closed while it pends, the polls expiring past the count and the threshold');
  await run(r, STEP_MS);
  assert.deepEqual([r.socket.closed, r.told()], [1, true], 'closed at its own expiry, recovery asked');
  assert.equal(((await piece) as { message?: string }).message, 'request timeout', 'the long call itself ended by its timer');
});
