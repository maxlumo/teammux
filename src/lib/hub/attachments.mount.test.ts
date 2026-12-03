// Board #134 (leader note 2): chat and board attachments go through the one transfer limiter, and the wait
// is TRUTHFUL: while an attachment waits for a slot its chip says 'Waiting for a transfer slot' (#182: the
// one place; the attach button stays 'Attach'), no upload session is begun, and Send stays gated (attaching).
import test from 'node:test';
import type { TestContext } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { compileMount } from '../test/mount.ts';
import { uploadChannel } from '../test/upload-channel.ts';

const compiled = compileMount(new URL('./AttachStager.test.svelte', import.meta.url), []);

test('an attachment waits for a transfer slot as waiting, begins nothing, and uploads once a slot frees (#134)', async (context) => {
  const app = await (await compiled).mount(context, { modules: [], setup(w) {
    w.localStorage.setItem('tmux_transfer_limit', '1');
    (w as any).fetch = async () => new Response(null, { status: 201, headers: { 'Upload-Offset': '3' } });
  } });
  const att = (app.window as any).__att;
  const read = (sel: string) => app.document.querySelector(sel)!.textContent;
  const why = () => app.document.querySelector('.pend-chip.uploading .pend-why')?.textContent; // #182: the chip says it
  const held = await att.slots.acquire();
  const file = new app.window.File(['abc'], 'notes.txt', { type: 'text/plain' });
  const staged = att.stager.stage([file]);
  for (let i = 0; i < 10 && why() !== 'Waiting for a transfer slot'; i++) await app.flush();
  assert.equal(why(), 'Waiting for a transfer slot', 'the file\u2019s chip says Waiting (#182: the one place)');
  assert.equal(read('.attaching'), 'attaching', 'Send stays gated while it waits');
  assert.deepEqual([...att.log], [], 'no upload session is begun while it waits');
  held();
  await staged;
  for (let i = 0; i < 5; i++) await app.flush();
  assert.equal(att.log.length, 1, 'one session, begun after the slot');
  assert.match(att.log[0], /^begin .*notes\.txt$/u);
  assert.equal(why(), undefined);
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
  const why = () => app.document.querySelector('.pend-chip.uploading .pend-why')?.textContent; // #182: the chip says it
  const held = await att.slots.acquire();
  const staged = att.stager.stage([new app.window.File(['abc'], 'old.txt', { type: 'text/plain' })]);
  for (let i = 0; i < 10 && why() !== 'Waiting for a transfer slot'; i++) await app.flush();
  assert.equal(why(), 'Waiting for a transfer slot');
  att.stager.clear(); // a project switch: the composer on screen is a new set
  for (let i = 0; i < 5; i++) await app.flush();
  assert.equal(why(), undefined, 'the old room\'s wait is not this composer\'s');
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
  const why = () => app.document.querySelector('.pend-chip.uploading .pend-why')?.textContent; // #182: the chip says it
  const held = await att.slots.acquire();
  att.holdGitignore();
  const staged = att.stager.stage([new app.window.File(['abc'], 'old.txt', { type: 'text/plain' })]);
  for (let i = 0; i < 5; i++) await app.flush();
  att.stager.clear();
  att.answer();
  for (let i = 0; i < 10; i++) await app.flush();
  assert.equal(att.slots.waiting, 0, 'the stale job queued nothing: its completion is a no-op');
  assert.deepEqual([...att.log], [], 'and began no upload');
  assert.equal(why(), undefined, 'and the new composer does not say it waits');
  assert.equal(read('.attaching'), 'idle');
  held();
  await staged;
  await app.close();
});

// #161 replaces #134's 'put takes the stage job's generation' pin: the generation is gone whole. A job's
// wait is its ENTRY's (`watch` marks it), and `waiting` reads the record on screen, so a job of a cleared
// set (another epoch's record) cannot make the new composer say waiting.
test('put has no generation: a job\'s wait is its entry\'s, read from the record on screen (#134, #161)', async () => {
  const src = await readFile(new URL('./attachments.svelte.ts', import.meta.url), 'utf8');
  assert.match(src, /const put = async \(dest: string, blob: Blob, signal: AbortSignal \| undefined, watch\?: JobWatch\) =>/u);
  assert.doesNotMatch(src, /attachGen|jobGens|waitingGens|genNow/u, 'no generation family');
  // #184: and what for, 'connection' or a slot, on the entry; #182: said once, on its chip (no stager-wide getter).
  assert.doesNotMatch(src, /get waiting\(\)/u);
  const calls = src.split('\n').filter((line) => /(?:await |=> )put\(/u.test(line));
  assert.equal(calls.length, 3, 'the .gitignore, an image, a file: one pipeline');
  for (const line of calls) assert.match(line, /put\(path, [^,]+, (?:undefined|cancels\.get\(j\.key\)!\.signal), watch\)/u, `every put names its signal and its watch: ${line.trim()}`);
});

test('every upload a stager starts carries its job\'s cancel (#158 ruling 1, R1)', async () => {
  const src = await readFile(new URL('./attachments.svelte.ts', import.meta.url), 'utf8');
  // The one call into the transfer layer passes the signal it was given.
  const uploads = src.split('\n').filter((line) => /uploadFile\(/u.test(line) && !/^\s*(?:\/\/|\*)/u.test(line) && !/^import /u.test(line));
  assert.equal(uploads.length, 1, 'one call into the transfer layer');
  assert.match(uploads[0]!, /uploadFile\(\{[^}]*\bsignal,/u, 'it carries the signal');
  // Each stager's file uploads pass their job's own signal; only the uploads dir's .gitignore passes none.
  const calls = src.split('\n').filter((line) => /(?:await |=> )put\(/u.test(line));
  assert.deepEqual(calls.map((l) => /put\(path, [^,]+, (undefined|cancels\.get\(j\.key\)!\.signal)\b/u.exec(l)?.[1]), ['undefined', 'cancels.get(j.key)!.signal', 'cancels.get(j.key)!.signal']);
  assert.match(calls[0]!, /new Blob\(\['\*\\n'\]\)/u, 'the one without a cancel is the .gitignore');
  // Where each job is retired: the chat's clear() aborts its in-flight jobs; the board store's drop() runs the cancel.
  // #161: the chat's clear() resets its record, whose one departure runs each job's cancel, as the store's drop does.
  assert.match(src, /clear\(\) \{ own\.reset\?\.\(\); \},/u);
  assert.match(src, /const drop = \(lost: Attachment\[\]\) => \{ for \(const a of lost\) \{ if \(a\.thumb\) URL\.revokeObjectURL\(a\.thumb\); cancels\.get\(a\.key\)\?\.\(\); cancels\.delete\(a\.key\); \} \};/u);
  const drafts = await readFile(new URL('./board-drafts.svelte.ts', import.meta.url), 'utf8');
  assert.match(drafts, /const drop = \(lost: Attachment\[\]\) => \{ for \(const a of lost\) \{ if \(a\.thumb\) revoke\(a\.thumb\); cancels\.get\(a\.key\)\?\.\(\); cancels\.delete\(a\.key\); \} \};/u);
  assert.equal([...drafts.matchAll(/cancels\.get\(/gu)].length, 1, 'one place runs a cancel');
});

// Board #158 (A1 measured on main e5f6b42d: a room left behind still uploaded its waiting and running
// attachments): clear() retires the chat's in-flight uploads (since #182 so does an uploading chip's ✕, the
// retirement table below), and it cancels the job through uploadFile's signal.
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

// Board #161: the chat composer's retirement table, on the one pipeline (#160's table, the chat host). The
// chat retires a job two ways, both through the record's one departure: clear() (a project switch) and, since
// #182, the uploading chip's ✕. Same trace vocabulary as Board.drafts-retire: every request the job starts and
// its local steps, in order; `at` the exact trace when the retirement runs, `after`
// the exact trace once the held answer is in: no SUBSEQUENT own request. D4 (ruling 1): the recovery stat
// is now gated for the chat too ('the .gitignore begin refuses'), red on main; a running PUT is aborted
// (unchanged since #158).
type ChatHold = { offline?: true; mkdir?: Promise<void>; stat?: (n: number) => Promise<void> | void; ignore?: Promise<void>; raced?: boolean; bitmap?: Promise<void>; encode?: Promise<void>; commit?: (path: string) => Promise<void> | void };
const gate = () => { let release = () => {}; const p = new Promise<void>((r) => { release = r; }); return { p, release }; };
async function chat(context: TestContext, hold: ChatHold) {
  const trace: string[] = [];
  const names = new Map<string, string>();
  const role = (path: string) => { if (path.endsWith('/.gitignore')) return 'gitignore'; if (!names.has(path)) names.set(path, `image${names.size + 1}`); return names.get(path)!; };
  const ch = uploadChannel((path) => (path.endsWith('/.gitignore') ? (hold.raced ? Promise.resolve(hold.ignore).catch((e) => { land({ path, data: Buffer.from('*\n').toString('base64') }); throw e; }) : hold.ignore) : undefined), (path) => hold.commit?.(path));
  const land = ch.committed.push.bind(ch.committed);
  ch.committed.push = (...c) => { for (const x of c) trace.push(`commit:${role(x.path)}`); return land(...c); };
  let stats = 0;
  // #184: the connection's login; `offline`: the socket is down, every RPC fails at once as call() does.
  const net = { online: !hold.offline, waiters: new Set<(c: string[]) => void>() };
  const back = () => { net.online = true; for (const w of net.waiters) w([]); net.waiters.clear(); };
  const down = <A extends unknown[], R>(fn: (...a: A) => Promise<R>) => (...a: A): Promise<R> => (net.online ? fn(...a) : Promise.reject(Object.assign(new Error('not connected'), { code: 'DISCONNECTED' })));
  const app = await (await compiled).mount(context, { modules: [], setup(w: any) {
    w.__attConn = {
      getCaps: () => (net.online ? [] : undefined),
      whenCaps: (ms = 5000) => (net.online ? Promise.resolve([]) : new Promise((resolve, reject) => {
        const done = (c: string[]) => { clearTimeout(timer); resolve(c); };
        const timer = setTimeout(() => { net.waiters.delete(done); reject(new Error('the server has not answered its login')); }, ms);
        net.waiters.add(done);
      })),
    };
    w.__attApi = {
      fsMkdir: down(async () => { trace.push('mkdir'); await hold.mkdir; return {}; }),
      fsStat: down(async (p: string) => { trace.push(`stat:${role(p)}`); const n = ++stats; await hold.stat?.(n); return ch.rpc.fsStat(p); }),
      fsUploadBegin: down((p: string, size: number) => { trace.push(`begin:${role(p)}`); return ch.rpc.fsUploadBegin(p, size); }),
      fsUploadResume: down((id: string) => { trace.push(`resume:${id}`); return ch.rpc.fsUploadResume(id); }),
      fsUploadAbort: down((id: string) => { trace.push(`abort:${role(ch.destOf(id))}`); return ch.rpc.fsUploadAbort(id); }),
    };
    w.fetch = (url: string, init: RequestInit) => { trace.push(`put:${role(ch.destOf(url))}`); return ch.fetch(url, init); };
    w.createImageBitmap = async () => { trace.push('bitmap'); await hold.bitmap; return { width: 10, height: 10, close() {} }; };
    w.HTMLCanvasElement.prototype.getContext = () => ({ drawImage() {} });
    w.HTMLCanvasElement.prototype.toBlob = function (cb: (b: Blob | null) => void) { trace.push('encode'); Promise.resolve(hold.encode).then(() => cb(new w.Blob(['img'], { type: 'image/webp' })), () => cb(null)); };
    w.URL.createObjectURL = () => 'blob:thumb';
    w.URL.revokeObjectURL = () => {};
  } });
  const att = (app.window as any).__att;
  const image = (name: string) => new app.window.File(['raw'], name, { type: 'image/png' });
  return { app, att, trace, image, back, flush: async () => { for (let i = 0; i < 12; i++) await app.flush(); } };
}
const head = ['mkdir', 'stat:gitignore', 'begin:gitignore', 'put:gitignore', 'commit:gitignore'];
const refused = () => { const r = Promise.reject(new Error('Permission denied: upload destination')); r.catch(() => {}); return r; };
const chatRows: { name: string; second?: true; hold: () => { hold: ChatHold; release: () => void }; at: string[]; after: string[] }[] = [
  // #184: the socket was down at the paste: cleared while it waits for the login, nothing is ever sent.
  { name: 'the connection logs in again', hold: () => ({ hold: { offline: true }, release: () => {} }), at: [], after: [] },
  { name: 'mkdir answers', hold: () => { const g = gate(); return { hold: { mkdir: g.p }, release: g.release }; }, at: ['mkdir'], after: ['mkdir'] },
  { name: 'mkdir refuses', hold: () => { const g = gate(), p = g.p.then(() => { throw new Error('Permission denied: mkdir'); }); p.catch(() => {}); return { hold: { mkdir: p }, release: g.release }; }, at: ['mkdir'], after: ['mkdir'] },
  { name: 'the .gitignore stat answers missing', hold: () => { const g = gate(); return { hold: { stat: (n) => (n === 1 ? g.p : undefined) }, release: g.release }; }, at: ['mkdir', 'stat:gitignore'], after: ['mkdir', 'stat:gitignore'] },
  { name: 'the .gitignore begin answers', hold: () => { const g = gate(); return { hold: { ignore: g.p }, release: g.release }; }, at: ['mkdir', 'stat:gitignore', 'begin:gitignore'], after: head },
  { name: 'the .gitignore begin refuses (no recovery stat: D4)', hold: () => { const g = gate(), p = g.p.then(() => { throw new Error('Permission denied: upload destination'); }); p.catch(() => {}); return { hold: { ignore: p }, release: g.release }; },
    at: ['mkdir', 'stat:gitignore', 'begin:gitignore'], after: ['mkdir', 'stat:gitignore', 'begin:gitignore'] },
  { name: 'the recovery stat answers present', hold: () => { const g = gate(); return { hold: { ignore: refused(), raced: true, stat: (n) => (n === 2 ? g.p : undefined) }, release: g.release }; },
    at: ['mkdir', 'stat:gitignore', 'begin:gitignore', 'stat:gitignore'], after: ['mkdir', 'stat:gitignore', 'begin:gitignore', 'stat:gitignore'] },
  { name: 'the .gitignore commit answers', hold: () => { const g = gate(); return { hold: { commit: (p) => (p.endsWith('/.gitignore') ? g.p : undefined) }, release: g.release }; }, at: head.slice(0, 4), after: head },
  { name: 'the bitmap decodes', hold: () => { const g = gate(); return { hold: { bitmap: g.p }, release: g.release }; }, at: [...head, 'bitmap'], after: [...head, 'bitmap', 'encode'] },
  { name: 'the encoder answers', hold: () => { const g = gate(); return { hold: { encode: g.p }, release: g.release }; }, at: [...head, 'bitmap', 'encode'], after: [...head, 'bitmap', 'encode'] },
  // The reviewer's row (note 5), the pin of an existing behaviour (#158, ruling 1 second amendment): a running PUT is aborted, nothing lands.
  { name: 'the image PUT is running', hold: () => { const g = gate(); return { hold: { commit: (p) => (p.endsWith('/.gitignore') ? undefined : g.p) }, release: g.release }; },
    at: [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1'], after: [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1', 'abort:image1'] },
  { name: 'the second image\u2019s turn comes', second: true, hold: () => { const g = gate(); return { hold: { commit: (p) => (p.endsWith('/.gitignore') ? undefined : g.p) }, release: g.release }; },
    at: [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1'], after: [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1', 'abort:image1'] },
];
// #182 (owner 2026-12-03): the chat shows a file in flight as the board does, an uploading chip named after
// it, and its ✕ retires the job through the record's one departure (#158): the same trace as a clear().
for (const action of ['clear', 'remove'] as const) for (const row of chatRows) test(`#161 chat: ${action === 'clear' ? 'cleared' : 'its chip removed'} when ${row.name}: no subsequent own request`, async (context) => {
  const { hold, release } = row.hold();
  const { app, att, trace, image, flush, back } = await chat(context, hold);
  try {
    const staged = att.stager.stage(row.second ? [image('a.png'), image('b.png')] : [image('a.png')]);
    await flush();
    assert.equal(att.stager.attaching, true, 'the job is actually in flight');
    const chips = [...app.document.querySelectorAll('.pend-chip.uploading')];
    assert.deepEqual(chips.map((c) => c.querySelector('.pend-name')?.textContent), row.second ? ['a.png', 'b.png'] : ['a.png'], 'each file in flight is an uploading chip, named after it (#182)');
    if (row.name === 'the connection logs in again') assert.equal(chips[0]!.querySelector('.pend-why')?.textContent, 'Waiting for the connection', 'the chip says what it waits for');
    assert.deepEqual([...trace], row.at, `at the ${action}: the boundary was reached, nothing past it started`);
    if (action === 'clear') att.stager.clear();
    else for (const x of [...app.document.querySelectorAll<HTMLButtonElement>('.pend-chip.uploading .pend-x')].reverse()) x.click();
    await flush();
    assert.equal(app.document.querySelectorAll('.pend-chip').length, 0, 'no chip left');
    assert.equal(att.stager.attaching, false, 'cleared: nothing in flight on screen');
    release(); back(); await staged; await flush();
    assert.deepEqual([...trace], row.after, 'after the answer: no subsequent own request');
    assert.equal(att.text, '', 'no token was written');
    assert.equal(att.stager.pending.length, 0, 'and no chip');
  } finally { release(); await app.close(); }
});
test('#161 chat live control: two images run the whole sequence and land as two chips, numbered in order', async (context) => {
  const { app, att, trace, image, flush } = await chat(context, {});
  try {
    await att.stager.stage([image('a.png'), image('b.png')]); await flush();
    assert.deepEqual([...trace], [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1', 'commit:image1', 'bitmap', 'encode', 'begin:image2', 'put:image2', 'commit:image2']);
    assert.deepEqual([...att.stager.pending].map((a: { n: number }) => a.n), [1, 2]);
    assert.equal(att.text, '[img:1] [img:2]');
  } finally { await app.close(); }
});

// Board #184: the chat host of the same wait.
test('#184 chat: an image staged while the socket is down waits for the connection, says so, and lands once it logs in', async (context) => {
  const { app, att, trace, image, flush, back } = await chat(context, { offline: true });
  try {
    const staged = att.stager.stage([image('a.png')]); await flush();
    assert.deepEqual([...trace], [], 'nothing is sent while the socket is down');
    assert.equal(app.document.querySelector('.pend-chip.uploading .pend-why')?.textContent, 'Waiting for the connection', 'the chip says it waits for the connection');
    assert.equal(att.stager.attaching, true, 'Send stays closed');
    await app.advance(2000); back(); await staged; await flush();
    assert.deepEqual([...trace], [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1', 'commit:image1']);
    assert.equal(att.text, '[img:1]', 'it landed');
    assert.equal(app.document.querySelector('.pend-chip.uploading'), null, 'and the chip became the image');
  } finally { back(); await app.close(); }
});
test('#184 chat: a socket that does not log in within the bound fails as today, with \u2018not connected\u2019', async (context) => {
  const { app, att, trace, image, flush, back } = await chat(context, { offline: true });
  try {
    const staged = att.stager.stage([image('a.png')]); await flush();
    await app.advance(14900); await flush();
    assert.equal(att.stager.failed, false, 'still waiting just before the bound');
    await app.advance(200); await staged; await flush();
    assert.equal(att.stager.failed, true, 'failed at the bound');
    assert.match([...att.stager.pending][0]?.error ?? '', /not connected/u);
    assert.deepEqual([...trace], [], 'and nothing was sent');
  } finally { back(); await app.close(); }
});

test('#184 chat: clear() during the wait ends the stage at once, before any login, and nothing is sent after it', async (context) => {
  const { att, trace, image, flush, back, app } = await chat(context, { offline: true });
  try {
    let ended = false;
    const staged = att.stager.stage([image('a.png')]).then(() => { ended = true; });
    await flush();
    assert.equal(ended, false, 'control: the stage waits for the connection');
    att.stager.clear(); await flush();
    assert.equal(ended, true, 'the cancel ended the wait: the stage is over without a login');
    back(); await staged; await flush();
    assert.deepEqual([...trace], []);
  } finally { back(); await app.close(); }
});
