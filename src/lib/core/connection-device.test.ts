import '../../../scripts/test-preload.mjs'; // first: the host refusal before any body (board #282)
import test from 'node:test';
import assert from 'node:assert/strict';
import { MockWebSocket, installDoubles, realCrypto, until } from './connection.fixture.ts';
// The gateway double plays the gateway's side with the SAME committed module (board #236).
import { gatewayDouble, newKeypair } from '../../../scripts/noise-double.mjs';

installDoubles();
// A non-secure origin's crypto: no Web Crypto, only the randomness the module draws from.
Object.defineProperty(globalThis, 'crypto', { configurable: true, value: { subtle: null, getRandomValues: realCrypto.getRandomValues.bind(realCrypto) } });
const { createConnection } = await import('./connection.ts');

const URL_A = 'ws://gateway.test/ws';
const hex = (b: Uint8Array) => Buffer.from(b).toString('hex');

/** Wire a dial's MockWebSocket to a gateway double: every frame the client sends is answered. */
function pump(socket: MockWebSocket, double: ReturnType<typeof gatewayDouble>) {
  let at = 0;
  const step = () => {
    while (at < socket.sent.length) {
      const frame = socket.sent[at++];
      const out = double.receive(typeof frame === 'string' ? frame : new Uint8Array(frame as ArrayBuffer | Uint8Array));
      for (const f of out.send) {
        if (typeof f === 'string') socket.onmessage?.({ data: f });
        else socket.onmessage?.({ data: (f as Uint8Array).slice().buffer });
      }
      // A real close event follows the frames the client is still handling.
      if (out.close) setTimeout(() => { socket.readyState = MockWebSocket.CLOSED; socket.onclose?.({ code: 1000, reason: '', wasClean: true }); }, 20);
    }
  };
  const real = socket.send.bind(socket);
  socket.send = (d: unknown) => { real(d); queueMicrotask(step); };
}

function dial(double: ReturnType<typeof gatewayDouble>, device: { key: Uint8Array; pinned: Uint8Array }) {
  const conn = createConnection();
  const login = conn.connect(URL_A, '', 5000, device);
  const socket = MockWebSocket.instances.at(-1)!;
  pump(socket, double);
  socket.readyState = MockWebSocket.OPEN;
  socket.onmessage?.({ data: double.greeting });
  return { conn, login, socket };
}

test('the web client logs in on the device road and every frame after it is a framed Noise message', async (t) => {
  const s = newKeypair();
  const d = newKeypair();
  const double = gatewayDouble({ s, devices: new Set([hex(d.public)]) });
  const { conn, login, socket } = dial(double, { key: d.private, pinned: s.public });
  t.after(() => conn.dispose());
  assert.equal(await login, 'm-double');
  const first = JSON.parse(socket.sent[0] as string);
  assert.equal(first.method, 'auth');
  assert.equal(first.params.kind, 'device', 'the device kind, and no token anywhere');
  assert.ok(!('token' in first.params) && !('proof' in first.params));
  assert.ok(socket.sent.slice(1).every((f) => f instanceof Uint8Array), 'the confirmation and every request are binary');
  assert.equal(conn.isSealed(), true, 'a device session is sealed');
  // The framing's sizes (ruling 236-3 (a)), both ways: nothing, one full chunk and one more, a megabyte.
  for (const n of [0, 65_519, 1 << 20]) {
    assert.equal((await conn.call('sized', { n })).length, n, `${n} bytes from the gateway`);
    const data = 'y'.repeat(n);
    assert.equal(await conn.call('echo', { data }), data, `${n} bytes to the gateway and back`);
  }
  const many = await Promise.all(Array.from({ length: 20 }, () => conn.call('ping')));
  assert.deepEqual(many, Array(20).fill('pong'), 'twenty at once, each opened in order');
});

test('a wrong pinned key fails at message 2 with the one sentence, and an unknown device is refused', async () => {
  const s = newKeypair();
  const d = newKeypair();
  const other = newKeypair();
  const known = gatewayDouble({ s, devices: new Set([hex(d.public)]) });
  // The client pins another key: the gateway cannot read message 1 and refuses.
  const wrong = dial(known, { key: d.private, pinned: other.public });
  await assert.rejects(wrong.login, /device login refused|refused/u);
  wrong.conn.dispose();
  // An unknown device: refused at message 1.
  const unknown = dial(gatewayDouble({ s, devices: new Set() }), { key: d.private, pinned: s.public });
  await assert.rejects(unknown.login, /refused/u);
  unknown.conn.dispose();
  // A message 2 that does not read under the pinned S: the address answers as another gateway.
  const real = gatewayDouble({ s, devices: new Set([hex(d.public)]) });
  const conn = createConnection();
  const login = conn.connect(URL_A, '', 5000, { key: d.private, pinned: s.public });
  const socket = MockWebSocket.instances.at(-1)!;
  socket.readyState = MockWebSocket.OPEN;
  socket.onmessage?.({ data: real.greeting });
  await until(() => socket.sent.length === 1);
  socket.onmessage?.({ data: JSON.stringify({ noise: hex(other.public) + '00'.repeat(32) }) });
  await assert.rejects(login, /answers as another gateway, or that gateway's key changed/u);
  assert.equal(socket.sent.length, 1, 'no confirmation is sent');
  conn.dispose();
});

// Ruling 236-8 (3): on the device road a text frame after the login ends the session, by name.
test('on the device road a text frame after the login ends the session', async (t) => {
  const s = newKeypair();
  const d = newKeypair();
  const { conn, login, socket } = dial(gatewayDouble({ s, devices: new Set([hex(d.public)]) }), { key: d.private, pinned: s.public });
  t.after(() => conn.dispose());
  await login;
  const ended: string[] = [];
  conn.setOnDisconnect(() => ended.push('ended'));
  socket.onmessage?.({ data: JSON.stringify({ method: 'pane_output', params: { target: 'x:0.0', content: 'plain' } }) });
  await until(() => !conn.isConnected());
  assert.deepEqual(ended, ['ended'], 'the session ended');
  assert.ok(socket.closed >= 1, 'and its socket was closed');
});

test('without a device key the client never takes the device road', async () => {
  const s = newKeypair();
  const double = gatewayDouble({ s, devices: new Set() });
  const conn = createConnection();
  const login = conn.connect(URL_A, 'tok', 2000);
  login.catch(() => {});
  const socket = MockWebSocket.instances.at(-1)!;
  socket.readyState = MockWebSocket.OPEN;
  socket.onmessage?.({ data: double.greeting });
  await until(() => socket.sent.length === 1);
  assert.equal(JSON.parse(socket.sent[0] as string).params.kind, undefined, 'the token road, as before #240');
  conn.dispose();
});
