import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

// Board #112 round 2 (validator's HOLD at 7124e1f0, S1; leader note 22): the page action's doors
// that its mount table does not drive itself are the owned-token helper's rows
// (core/owned-token.test.ts: a newer operation; the owner becoming another, away and back staying
// dead; a change TO the owner a token was minted for, in either order; the host's end). These pins
// BIND ProjectPage to that helper, so the helper's rows are this section's rows.
const src = await readFile(new URL('./ProjectPage.svelte', import.meta.url), 'utf8');

test('the action\u2019s owner is the server, the project, the host shown and the server\u2019s capability (#112 S1, F8)', () => {
  assert.match(src, /const actOwner = \(\) => `\$\{apiId\(api\)\}\|\$\{session\}\|\$\{visible \? 'on' : 'off'\}\|\$\{actionsOn \? 'acts' : 'no-acts'\}`;/u);
  assert.match(src, /\$effect\(\(\) => \{ const now = actOwner\(\); untrack\(\(\) => \{ if \(acts\.own\(now\)\)/u, 'every owner change goes through own()');
  assert.match(src, /\$effect\(\(\) => \(\) => \{ ended = true; acts\.retire\(\); \}\);/u, 'the section\u2019s end retires it');
});

test('one mint, at the gesture; every step after an await asks the same token (#112 S1)', () => {
  assert.equal(src.match(/acts\.begin\(/gu)?.length, 1, 'one mint');
  assert.match(src, /pendingAct = \{ token: acts\.begin\(actOwner\(\)\),/u, 'minted at seen, for the owner now');
  const body = (name: string) => src.slice(src.indexOf(`async function ${name}(`), src.indexOf('\n  }\n', src.indexOf(`async function ${name}(`)));
  for (const fn of ['act', 'send']) {
    const b = body(fn);
    const awaits = b.split('await ').slice(1);
    assert.ok(awaits.length > 0, fn);
    for (const after of awaits) assert.match(after.split('\n').slice(0, 2).join('\n'), /acts\.live\(/u, `${fn}: the line after an await asks acts.live`);
  }
});

test('eligibility is read at the gesture and at Send (#112 F8)', () => {
  const seen = src.slice(src.indexOf('function seen('), src.indexOf('\n  }\n', src.indexOf('function seen(')));
  assert.match(seen, /if \(!actionsOn\) \{ acts\.retire\(\); pendingAct = null; actLine = t\('dashActNoCap'\); return; \}/u);
  const send = src.slice(src.indexOf('async function send('), src.indexOf('sending = true;', src.indexOf('async function send(')));
  assert.match(send, /if \(!actionsOn\) \{ acts\.retire\(\); closeProposal\(\); actLine = t\('dashActNoCap'\); return; \}/u);
});
