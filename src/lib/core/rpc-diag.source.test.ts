// Board #266 (rulings 266-1 (2), 266-2): the diagnostic holds no content. Its record's type has no free string field
// but the method, the post's id and the build, and its writer reads nothing of a call's parameters but a post's id.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const source = await readFile(new URL('./rpc-diag.ts', import.meta.url), 'utf8');
const code = source.replace(/\/\*[\s\S]*?\*\//gu, '').replace(/\/\/.*$/gmu, '');

test('the record\'s string fields are the method, the post id, the build and enums only', () => {
  const type = code.slice(code.indexOf('export type DiagRecord = {'), code.indexOf('\n};', code.indexOf('export type DiagRecord = {')));
  const strings = [...type.matchAll(/(\w+)\??: string\b/gu)].map((m) => m[1]);
  assert.deepEqual(strings.sort(), ['build', 'effective', 'method', 'method', 'postId', 'type'], 'free strings: the methods, the id, the build, the link\'s own words');
  for (const enumField of ['why', 'refused', 'largestKind', 'lateKind', 'chip']) assert.match(type, new RegExp(`${enumField}: '`, 'u'), `${enumField} is an enum`);
  assert.match(type, /platform: Platform;/u);
  assert.match(code, /export type Platform = 'android' \| 'mac' \| 'desktop' \| 'browser';/u, 'the platform is an enum');
  // The control: a field holding a text would be found.
  assert.equal([...'  body: string;\n'.matchAll(/(\w+)\??: string\b/gu)].length, 1);
});

test('the writer reads no body, text, path or token, and of a call\'s parameters only a post\'s id', () => {
  assert.deepEqual([...new Set([...code.matchAll(/params\??\.(\w+)/gu)].map((m) => m[1]))], ['id'], 'params.id only');
  assert.doesNotMatch(code, /params\[/u);
  for (const word of ['body', 'path', 'token', 'room', 'agent', 'session']) assert.doesNotMatch(code, new RegExp(`\\.${word}\\b|\\b${word}:`, 'u'), word);
  assert.doesNotMatch(code, /\.text\b/u, 'no text of anything is read');
});

test('one localStorage key of its own, and the copy is one JSON object a line', () => {
  assert.match(code, /export const DIAG_KEY = 'tmm\.rpcDiag';/u);
  assert.equal((code.match(/localStorage/gu) ?? []).length, 2, 'read and written in one place each');
  assert.match(code, /\.map\(\(r\) => JSON\.stringify\(r\)\)\.join\('\\n'\)/u);
});

test('every caller of rejectAllPending says how the socket ended (266-4 (1)): four callers, each with the argument', async () => {
  const conn = await readFile(new URL('./connection.ts', import.meta.url), 'utf8');
  const calls = [...conn.matchAll(/(?<!function )rejectAllPending\((.*)\);$/gmu)].map((m) => m[1]!);
  assert.equal(calls.length, 4, 'the superseded connect, the close event, disconnect(), the forced disconnect');
  for (const args of calls) assert.match(args, /, \{ how: '(closed|replaced|disconnected|forced)'/u, args);
  assert.match(conn, /function rejectAllPending\(reason: string, ended: Ended\)/u, 'required, no default');
  assert.doesNotMatch(code, /lastClose/u, 'the tracker keeps no last close');
});
