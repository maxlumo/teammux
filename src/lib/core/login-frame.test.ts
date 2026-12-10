import test from 'node:test';
import assert from 'node:assert/strict';
import { chooseAuth, noisePrologue } from './login-frame.ts';

// Board #235: the vector shared with wire.rs (`the_greeting_and_its_prologue_match_the_shared_vector`):
// the same frame text gives the same 101 bytes (sha256 computed independently with Python's hashlib).
test('the prologue of the shared frame is the label and the frame, byte for byte', async () => {
  const frame = '{"auth":["token"],"e2e":2,"server_nonce":"00112233445566778899aabbccddeeff","version":1}';
  const p = noisePrologue(frame);
  assert.equal(p.length, 101);
  const sha = Buffer.from(await crypto.subtle.digest('SHA-256', p as BufferSource)).toString('hex');
  assert.equal(sha, '375a0de6321d8cd6a18b4fa28274d21626f82a501840b702fd4198c41a834109');
});

// Ruling 235-2: the five cases (a client offers only a kind the gateway listed) and the version.
test('a client offers only a kind the gateway listed, and never the token with a device key', () => {
  const withDevice = { server_nonce: '00', version: 1, auth: ['token', 'device', 'pair'] };
  const tokenOnly = { server_nonce: '00', version: 1, auth: ['token'] };
  const devicesOnly = { server_nonce: '00', version: 1, auth: ['device', 'pair'] };
  const older = { server_nonce: '00', e2e: 2 };
  assert.deepEqual(chooseAuth(tokenOnly, false), { kind: 'token' }, '1. no key, token listed');
  assert.deepEqual(chooseAuth(older, false), { kind: 'token' }, '2. no key, no auth list: ["token"]');
  assert.deepEqual(chooseAuth(devicesOnly, false), { kind: 'refused', reason: 'this gateway needs pairing, and this version of the app cannot pair yet: update it' }, '3. no key, token not listed');
  // Ruling 235-3: a message names only what exists in the same build; S2 has no pairing command.
  const pairing = chooseAuth(devicesOnly, false);
  assert.ok(pairing.kind === 'refused' && !/tmm|--pair|setup/.test(pairing.reason), 'the pairing refusal names no command');
  assert.deepEqual(chooseAuth(withDevice, true), { kind: 'device' }, '4. a key, device listed');
  for (const f of [tokenOnly, older]) {
    assert.deepEqual(chooseAuth(f, true), { kind: 'refused', reason: 'this gateway no longer offers the device login: it was downgraded or replaced' }, '5. a key, device not listed');
  }
});

test('a login version newer than this client stops before any proof; an absent version is 0', () => {
  assert.deepEqual(chooseAuth({ version: 2, auth: ['token'] }, false), { kind: 'refused', reason: 'this gateway speaks a newer login: update this app' });
  assert.deepEqual(chooseAuth({ version: 2, auth: ['device'] }, true), { kind: 'refused', reason: 'this gateway speaks a newer login: update this app' });
  assert.deepEqual(chooseAuth({ auth: ['token'] }, false), { kind: 'token' }, 'absent: 0, an older gateway');
  assert.deepEqual(chooseAuth({ version: 1, auth: ['token'] }, false), { kind: 'token' });
  // The ORDER (ruling 235-2): the version is checked first, so a too-new gateway that lists no
  // token gets the update message, not the pairing one.
  assert.deepEqual(chooseAuth({ version: 2, auth: ['device', 'pair'] }, false), { kind: 'refused', reason: 'this gateway speaks a newer login: update this app' });
});

// Ruling 235-4: only an ABSENT field takes the legacy reading. A present `auth` that is not a list
// of strings, or a present `version` that is not a non-negative integer, is a frame this client
// cannot read: it stops before any proof, with or without a device key. Order: validity, version, kind.
const UNREADABLE = { kind: 'refused', reason: "this gateway's login frame cannot be read: update this app" };
const UNREADABLE_FRAMES: Record<string, unknown>[] = [
  { auth: null }, { auth: 'token' }, { auth: {} }, { auth: ['token', 1] },
  { version: null, auth: ['token'] }, { version: '1', auth: ['token'] }, { version: -1, auth: ['token'] }, { version: 0.5, auth: ['token'] },
];
test('a present field that is not of its shape stops before any proof; only an absent one is legacy', () => {
  for (const f of UNREADABLE_FRAMES) {
    for (const key of [false, true]) assert.deepEqual(chooseAuth({ server_nonce: '00', ...f }, key), UNREADABLE, `${JSON.stringify(f)}, key ${key}`);
  }
  // The order: validity before the version, and before the kind.
  assert.deepEqual(chooseAuth({ version: 2, auth: null }, false), UNREADABLE, 'unreadable auth beside a newer version');
  assert.deepEqual(chooseAuth({ version: 'x', auth: ['device', 'pair'] }, false), UNREADABLE, 'unreadable version beside no token');
  // Absent fields are still the older gateway's frame; an empty list is a readable list.
  assert.deepEqual(chooseAuth({ server_nonce: '00' }, false), { kind: 'token' });
  assert.deepEqual(chooseAuth({ version: 0, auth: [] }, false).kind, 'refused');
  assert.notDeepEqual(chooseAuth({ version: 0, auth: [] }, false), UNREADABLE, 'an empty list is read, then refused for its kinds');
});

// Board #235: the hook in the login itself, read from source: the prologue is made from the first
// frame's text EXACTLY as received (event.data, never a re-serialised parse), before anything is
// derived, and the login asks the one rule.
test('the login keeps the first frame as received and asks chooseAuth', async () => {
  const { readFileSync } = await import('node:fs');
  const src = readFileSync(new URL('./connection.ts', import.meta.url), 'utf8');
  const step1 = src.slice(src.indexOf('if (!socket._authed && !serverNonce) {'), src.indexOf('serverNonce = nonce;'));
  assert.match(step1, /socket\._prologue = noisePrologue\(event\.data as string\);/u);
  // Board #236: with a device key when the dial was given one (S4, #240, keeps it).
  assert.match(step1, /const choice = chooseAuth\(data, !!device\);/u);
  assert.match(step1, /if \(choice\.kind === 'refused'\) \{ failDial\(/u);
});
