// Board #243 (ruling 243-1): the link `tmm gateway rotate-token` prints is the app's own. Both builders read
// src-tauri/src/gateway/link-vectors.json: this row the app's, a Rust row tmm's.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { buildConnectionLink, parseConnectionLink } from './connection-link.ts';

const { vectors, refused, tmm_refused: tmmRefused } = JSON.parse(readFileSync(new URL('../../../src-tauri/src/gateway/link-vectors.json', import.meta.url), 'utf8'));

test('the app builds each vector\u2019s link, and reads it back to the same address, token and socket', () => {
  assert.ok(vectors.length >= 5);
  for (const v of vectors) {
    assert.equal(buildConnectionLink({ address: v.address, token: v.token, socket: v.socket }), v.link, v.address);
    const back = parseConnectionLink(v.link);
    assert.equal(back.kind, 'link', v.link);
    if (back.kind !== 'link') continue;
    assert.equal(back.link.address, v.address, `${v.link}: read back to the same address`);
    assert.equal(back.link.token, v.token, v.link);
    assert.equal(back.link.socket ?? '', v.socket, v.link);
  }
});

test('the app makes no link of each refused vector (tmm refuses the same, its Rust row)', () => {
  assert.ok(refused.length >= 8);
  for (const a of refused) assert.equal(buildConnectionLink({ address: a, token: 't', socket: '' }), null, a);
});

test('what tmm alone refuses, the app would take (tmm accepts only the canonical spelling, ruling 243-7)', () => {
  assert.ok(tmmRefused.length >= 6);
  for (const a of tmmRefused) assert.notEqual(buildConnectionLink({ address: a, token: 't', socket: '' }), null, a);
});
