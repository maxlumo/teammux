// Board #134 (leader note 2): chat and board attachments go through the one transfer limiter, and the wait
// is TRUTHFUL: while an attachment waits for a slot the stager says waiting (the composer names its attach
// button 'Waiting for a transfer slot'), no upload session is begun, and Send stays gated (attaching).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./AttachStager.test.svelte', import.meta.url), []);

test('an attachment waits for a transfer slot as waiting, begins nothing, and uploads once a slot frees (#134)', async (context) => {
  const app = await (await compiled).mount(context, { modules: [], setup(w) {
    w.localStorage.setItem('tmux_transfer_limit', '1');
    (w as any).fetch = async () => new Response(null, { status: 201, headers: { 'Upload-Offset': '3' } });
  } });
  const att = (app.window as any).__att;
  const read = (sel: string) => app.document.querySelector(sel)!.textContent;
  const held = await att.slots.acquire();
  const file = new app.window.File(['abc'], 'notes.txt', { type: 'text/plain' });
  const staged = att.stager.stage([file]);
  for (let i = 0; i < 10 && read('.waiting') !== 'waiting'; i++) await app.flush();
  assert.equal(read('.waiting'), 'waiting', 'the composer can say Waiting');
  assert.equal(read('.attaching'), 'attaching', 'Send stays gated while it waits');
  assert.deepEqual([...att.log], [], 'no upload session is begun while it waits');
  held();
  await staged;
  for (let i = 0; i < 5; i++) await app.flush();
  assert.equal(att.log.length, 1, 'one session, begun after the slot');
  assert.match(att.log[0], /^begin .*notes\.txt$/u);
  assert.equal(read('.waiting'), 'not-waiting');
  assert.equal(read('.attaching'), 'idle');
  assert.equal(att.text, '[file:1]', 'the attachment landed in the text');
  await app.close();
});

test('an attachment of a room left behind (clear) does not make the new composer say waiting (#134, validator)', async (context) => {
  const app = await (await compiled).mount(context, { modules: [], setup(w) {
    w.localStorage.setItem('tmux_transfer_limit', '1');
    (w as any).fetch = async () => new Response(null, { status: 201, headers: { 'Upload-Offset': '3' } });
  } });
  const att = (app.window as any).__att;
  const read = (sel: string) => app.document.querySelector(sel)!.textContent;
  const held = await att.slots.acquire();
  const staged = att.stager.stage([new app.window.File(['abc'], 'old.txt', { type: 'text/plain' })]);
  for (let i = 0; i < 10 && read('.waiting') !== 'waiting'; i++) await app.flush();
  assert.equal(read('.waiting'), 'waiting');
  att.stager.clear(); // a project switch: the composer on screen is a new set
  for (let i = 0; i < 5; i++) await app.flush();
  assert.equal(read('.waiting'), 'not-waiting', 'the old room\'s wait is not this composer\'s');
  assert.equal(read('.attaching'), 'idle');
  held();
  await staged;
  for (let i = 0; i < 5; i++) await app.flush();
  assert.equal(att.text, '', 'and the stale job wrote nothing into the new set');
  await app.close();
});

test('a stage job whose .gitignore stat answers after clear() books its wait to ITS generation (#134, validator)', async (context) => {
  // The stat of the uploads dir's .gitignore is held across a project switch; it then answers 'missing',
  // the job writes the 2-byte file, and that upload waits for a slot: the new composer must not say so.
  const app = await (await compiled).mount(context, { modules: [], setup(w) {
    w.localStorage.setItem('tmux_transfer_limit', '1');
    (w as any).fetch = async () => new Response(null, { status: 201, headers: { 'Upload-Offset': '2' } });
  } });
  const att = (app.window as any).__att;
  const read = (sel: string) => app.document.querySelector(sel)!.textContent;
  const held = await att.slots.acquire();
  att.holdGitignore();
  const staged = att.stager.stage([new app.window.File(['abc'], 'old.txt', { type: 'text/plain' })]);
  for (let i = 0; i < 5; i++) await app.flush();
  att.stager.clear();
  att.answer();
  for (let i = 0; i < 10; i++) await app.flush();
  assert.equal(att.slots.waiting, 0, 'the stale job queued nothing: its completion is a no-op');
  assert.deepEqual([...att.log], [], 'and began no upload');
  assert.equal(read('.waiting'), 'not-waiting', 'and the new composer does not say it waits');
  assert.equal(read('.attaching'), 'idle');
  held();
  await staged;
  await app.close();
});

test('put takes the stage job\'s generation and has no default: a missing one is a type error, not the live value (#134)', async () => {
  const src = await readFile(new URL('./attachments.svelte.ts', import.meta.url), 'utf8');
  // #148: an optional watch reports the job's own slot wait to its entry; the generation stays required.
  // #158: and the job's cancel signal, required too (undefined only where no job's retirement may cancel).
  assert.match(src, /const put = async \(dest: string, blob: Blob, gen: number, signal: AbortSignal \| undefined, watch\?: JobWatch\) =>/u);
  assert.doesNotMatch(src, /gen: number = attachGen/u, 'no live-generation default');
  assert.match(src, /await ignoreSelf\(`\$\{ws\}\/\.tmm\/uploads\/\.gitignore`, gen\);/u, 'the gen goes through ignoreSelf');
  // #160: a store-owned job's put (and the .gitignore's) is the request of a step(): `() => put(`.
  const calls = src.split('\n').filter((line) => /(?:await |=> )put\(/u.test(line));
  assert.equal(calls.length, 5, 'the three uploads: .gitignore, an image, a file; and the store-owned set\'s image and file (#148)');
  for (const line of calls) assert.match(line, /, gen, [^,]+(?:, watch)?\)/u, `every put names its job's generation: ${line.trim()}`);
  for (const line of calls) assert.match(line, /, gen, [^,]+(?:, watch)?\)(?:\) === RETIRED\) (?:return|continue))?;\s*$/u, `every put passes its gen: ${line.trim()}`);
});

test('every upload a stager starts carries its job\'s cancel (#158 ruling 1, R1)', async () => {
  const src = await readFile(new URL('./attachments.svelte.ts', import.meta.url), 'utf8');
  // The one call into the transfer layer passes the signal it was given.
  const uploads = src.split('\n').filter((line) => /uploadFile\(/u.test(line) && !/^\s*(?:\/\/|\*)/u.test(line) && !/^import /u.test(line));
  assert.equal(uploads.length, 1, 'one call into the transfer layer');
  assert.match(uploads[0]!, /uploadFile\(\{[^}]*\bsignal,/u, 'it carries the signal');
  // Each stager's file uploads pass their job's own signal; only the uploads dir's .gitignore passes none.
  const calls = src.split('\n').filter((line) => /(?:await |=> )put\(/u.test(line));
  assert.deepEqual(calls.map((l) => /, gen, (undefined|job\.signal|cancels\.get\(j\.key\)!\.signal)\b/u.exec(l)?.[1]), ['undefined', 'job.signal', 'job.signal', 'cancels.get(j.key)!.signal', 'cancels.get(j.key)!.signal']);
  assert.match(calls[0]!, /new Blob\(\['\*\\n'\]\)/u, 'the one without a cancel is the .gitignore');
  // Where each job is retired: the chat's clear() aborts its in-flight jobs; the board store's drop() runs the cancel.
  assert.match(src, /clear\(\) \{\s*attachGen\+\+;[^\n]*\n\s*for \(const job of inFlight\) job\.abort\(\);/u);
  const drafts = await readFile(new URL('./board-drafts.svelte.ts', import.meta.url), 'utf8');
  assert.match(drafts, /const drop = \(lost: Attachment\[\]\) => \{ for \(const a of lost\) \{ if \(a\.thumb\) revoke\(a\.thumb\); cancels\.get\(a\.key\)\?\.\(\); cancels\.delete\(a\.key\); \} \};/u);
  assert.equal([...drafts.matchAll(/cancels\.get\(/gu)].length, 1, 'one place runs a cancel');
});

// Board #158 (A1 measured on main e5f6b42d: a room left behind still uploaded its waiting and running
// attachments): the chat's only retirement of an in-flight upload is clear() (a chat chip exists only once its
// file is up), and it cancels the job through uploadFile's signal.
/** Did `p` settle within a few turns? A cancel that does not reach the upload leaves it pending: red, not a hang. */
async function ended(app: { flush(): Promise<void> }, p: Promise<unknown>) {
  let done = false;
  p.then(() => { done = true; }, () => { done = true; });
  for (let i = 0; i < 20 && !done; i++) await app.flush();
  return done;
}
test('clear() cancels a WAITING upload: it gives up its place, never begins, and the next job gets the slot (#158)', async (context) => {
  const app = await (await compiled).mount(context, { modules: [], setup(w) {
    w.localStorage.setItem('tmux_transfer_limit', '1');
    (w as any).fetch = async () => new Response(null, { status: 201, headers: { 'Upload-Offset': '3' } });
  } });
  const att = (app.window as any).__att;
  const held = await att.slots.acquire();
  const staged = att.stager.stage([new app.window.File(['abc'], 'left.txt', { type: 'text/plain' })]);
  for (let i = 0; i < 10 && att.slots.waiting !== 1; i++) await app.flush();
  assert.equal(att.slots.waiting, 1, 'control: it waits in the real limiter');
  att.stager.clear();
  assert.equal(await ended(app, staged), true, 'the job ends');
  assert.equal(att.slots.waiting, 0, 'it left the line');
  held();
  for (let i = 0; i < 5; i++) await app.flush();
  assert.deepEqual([...att.log], [], 'no session was begun for it');
  await att.stager.stage([new app.window.File(['abc'], 'next.txt', { type: 'text/plain' })]);
  assert.deepEqual([...att.log], ['begin ' + att.log[0]?.split(' ')[1]], 'the next job got the slot');
  assert.match(att.log[0], /next\.txt$/u);
  await app.close();
});

test('clear() cancels a RUNNING upload: its request is aborted, its session is aborted, and it requests nothing more (#158)', async (context) => {
  const signals: AbortSignal[] = [];
  const app = await (await compiled).mount(context, { modules: [], setup(w) {
    w.localStorage.setItem('tmux_transfer_limit', '1');
    (w as any).fetch = (_url: string, init: RequestInit) => new Promise((_resolve, reject) => {
      const signal = init.signal!;
      signals.push(signal);
      signal.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
    });
  } });
  const att = (app.window as any).__att;
  const staged = att.stager.stage([new app.window.File(['abc'], 'running.txt', { type: 'text/plain' })]);
  for (let i = 0; i < 10 && !signals.length; i++) await app.flush();
  assert.equal(signals.length, 1, 'control: its PUT is in flight');
  assert.equal(att.slots.running, 1);
  att.stager.clear();
  assert.equal(await ended(app, staged), true, 'the job ends');
  assert.equal(signals[0]!.aborted, true, 'the PUT was aborted');
  assert.deepEqual([...att.log].map((l: string) => l.replace(/ .*running\.txt$/u, ' running.txt')), ['begin running.txt', 'abort u'], 'its session was aborted, so the gateway removes the part; nothing after');
  assert.equal(att.slots.running, 0, 'the slot is released');
  assert.equal(att.text, '');
  await app.close();
});

test('clear() leaves an upload that already finished alone: nothing to abort (#158)', async (context) => {
  const app = await (await compiled).mount(context, { modules: [], setup(w) {
    (w as any).fetch = async () => new Response(null, { status: 201, headers: { 'Upload-Offset': '3' } });
  } });
  const att = (app.window as any).__att;
  await att.stager.stage([new app.window.File(['abc'], 'done.txt', { type: 'text/plain' })]);
  att.stager.clear();
  for (let i = 0; i < 5; i++) await app.flush();
  assert.equal(att.log.length, 1);
  assert.match(att.log[0], /^begin .*done\.txt$/u, 'one begin, no abort');
  await app.close();
});
