// Board #148 round 2 HOLD (validator-2 note 35, ruled 36): validator-2's rows, committed as the table
// (paths adjusted only): a retired job starts nothing more; a job's waiting is its entry's, for every host.
// Board #148 (builder's #147 note 4, measured on main 00ff58c6 in a mount and in real Chromium): an
// unsaved issue edit in the Hub drawer's board was lost when the drawer was unmounted under the
// person (the window narrowed past its fit, a fold). The working copy now lives in the server's
// state (hub/board-drafts.svelte.ts): an unmount keeps it, a remount shows it unsaved, Save, Create,
// a posted note and a confirmed Discard clear it, and two instances never overwrite newer text.
import test from 'node:test';
import assert from 'node:assert/strict';
import type { TestContext } from 'node:test';
import { readFile } from 'node:fs/promises';
import ts from 'typescript';
import { compileMount } from '../test/mount.ts';
import { uploadChannel } from '../test/upload-channel.ts';

const pair = compileMount(new URL('./BoardPair.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type Issue = { id: number; title: string; body: string; status: string; assignee: string; editable: boolean; created_at: number; updated_at: number; notes: unknown[] };
const fresh = (): Issue[] => [{ id: 1, title: 'Keep this issue', body: 'Body', status: 'todo', assignee: '', editable: true, created_at: 100, updated_at: 100, notes: [] }];

type Hold = { ignore?: Promise<void>; save?: Promise<void>; note?: Promise<void>; create?: Promise<void>; mkdir?: Promise<void>; stat?: Promise<void> | ((n: number) => Promise<void> | void); bitmap?: Promise<void>; encode?: Promise<void>; upload?: Promise<void> | ((path: string) => Promise<void> | void); commit?: (path: string) => Promise<void> | void; limit?: number; ignored?: boolean; raced?: boolean; offline?: true; dropAfterIgnore?: true };
async function mount(context: TestContext, props: Record<string, unknown> = {}, hold?: Hold) {
  const issues = fresh();
  // #160: `trace` is the job's whole sequence, in call order: every request it starts (mkdir, stat,
  // begin, each PUT, the commit that lands, an abort) and its two local steps (bitmap, encode) as
  // reached-witnesses. A destination is named by its role: `gitignore`, or `image1`, `image2`… in the
  // order they were first begun.
  const calls = { saves: [] as any[], notes: [] as any[], revoked: [] as string[], entered: [] as string[], trace: [] as string[] };
  const names = new Map<string, string>();
  const role = (path: string) => {
    if (path.endsWith('/.gitignore')) return 'gitignore';
    if (!names.has(path)) names.set(path, `image${names.size + 1}`);
    return names.get(path)!;
  };
  let guard: { ask: (action: () => void) => void; dirty: () => boolean } | null = null;
  // `raced`: another writer (not this job, so untraced) lands the .gitignore while this job's begin is refused.
  const ch = uploadChannel((path) => (path.endsWith('/.gitignore') ? (hold?.raced ? Promise.resolve(hold.ignore).catch((e) => { land({ path, data: Buffer.from('*\n').toString('base64') }); throw e; }) : hold?.ignore) : typeof hold?.upload === 'function' ? hold.upload(path) : hold?.upload),
    (path) => hold?.commit?.(path));
  // A commit is traced where it LANDS (an aborted PUT never reaches it).
  const land = ch.committed.push.bind(ch.committed);
  ch.committed.push = (...c) => { for (const x of c) { calls.trace.push(`commit:${role(x.path)}`); if (hold?.dropAfterIgnore && x.path.endsWith('/.gitignore')) net.online = false; } return land(...c); };
  if (hold?.ignored) land({ path: '/work/fixture/.tmm/uploads/.gitignore', data: Buffer.from('*\n').toString('base64') });
  let stats = 0;
  let thumbs = 0, pasted = false;
  // #184: the connection's login, as the board reads it (getCaps / whenCaps). `offline`: the socket is down at
  // the paste, so every RPC fails at once with call()'s 'not connected' until `back()` logs it in again.
  const caps = ['board_dispatch', 'board_agreement'];
  const net = { online: !hold?.offline, waiters: new Set<(c: string[]) => void>() };
  const back = () => { net.online = true; for (const w of net.waiters) w(caps); net.waiters.clear(); };
  const down = <A extends unknown[], R>(fn: (...a: A) => Promise<R>) => (...a: A): Promise<R> => (net.online ? fn(...a) : Promise.reject(Object.assign(new Error('not connected'), { code: 'DISCONNECTED' })));
  const app = await (await pair).mount(context, {
    props: { tab: false, drawer: true, tabVisible: true, drawerVisible: true, createRequest: null, onCloseGuard: (g: typeof guard) => { guard = g; }, ...props },
    setup(window) {
      window.Element.prototype.getAnimations = () => [];
      if (hold?.limit) window.localStorage.setItem('tmux_transfer_limit', String(hold.limit));
      const w = window as any;
      w.createImageBitmap = async () => { calls.entered.push('bitmap'); calls.trace.push('bitmap'); await hold?.bitmap; return { width: 10, height: 10, close() {} }; };
      w.HTMLCanvasElement.prototype.getContext = () => ({ drawImage() {} });
      // A rejected `encode` hold is the encoder's failure: toBlob answers null, which encodeImage throws on.
      w.HTMLCanvasElement.prototype.toBlob = function (cb: (b: Blob | null) => void) { calls.entered.push('encode'); calls.trace.push('encode'); Promise.resolve(hold?.encode).then(() => cb(new w.Blob(['img'], { type: 'image/webp' })), () => cb(null)); };
      // The stage's last act, host.focus() (#160 review P2): a witness too, once a paste has started a job.
      const focus = w.HTMLTextAreaElement.prototype.focus;
      w.HTMLTextAreaElement.prototype.focus = function (this: HTMLTextAreaElement, ...a: unknown[]) { if (pasted) calls.trace.push('focus'); return focus.apply(this, a); };
      w.URL.createObjectURL = () => `blob:thumb-${++thumbs}`;
      w.URL.revokeObjectURL = (u: string) => { calls.revoked.push(u); };
      w.fetch = (url: string, init: RequestInit) => { calls.trace.push(`put:${role(ch.destOf(url))}`); return ch.fetch(url, init); };
    },
    modules: [{
      getCaps: () => (net.online ? caps : undefined), onCaps: () => undefined,
      whenCaps: (ms = 5000) => (net.online ? Promise.resolve(caps) : new Promise((resolve, reject) => {
        const done = (c: string[]) => { clearTimeout(timer); resolve(c); };
        const timer = setTimeout(() => { net.waiters.delete(done); reject(new Error('the server has not answered its login')); }, ms);
        net.waiters.add(done);
      })),
      projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'Fixture', path: '/work/fixture' }, live: true }] }),
      hubRooms: async () => ({ rooms: {} }),
      boardCounts: async () => ({ counts: { fixture: { todo: issues.length, doing: 0, review: 0, done: 0, total: issues.length } } }),
      hubAgents: async () => ({ agents: [] }),
      boardList: async () => ({ issues }),
      boardGet: async (_s: string, id: number) => ({ ...issues.find((i) => i.id === id)! }),
      boardSave: async (_s: string, patch: any) => { calls.saves.push(patch); await (patch.id == null ? hold?.create : hold?.save); const i = issues.find((x) => x.id === patch.id); if (i) Object.assign(i, patch); return { id: patch.id ?? 9 }; },
      boardNote: async (_s: string, id: number, body: string) => { calls.notes.push({ id, body }); await hold?.note; return {}; },
      boardDelete: async () => ({}),
      fsMkdir: down(async () => { calls.entered.push('mkdir'); calls.trace.push('mkdir'); await hold?.mkdir; return {}; }),
      ...ch.rpc,
      fsUploadBegin: down((p: string, size: number) => { calls.trace.push(`begin:${role(p)}`); return ch.rpc.fsUploadBegin(p, size); }),
      fsUploadResume: down((id: string) => { calls.trace.push(`resume:${id}`); return ch.rpc.fsUploadResume(id); }),
      fsUploadAbort: down((id: string) => { calls.trace.push(`abort:${role(ch.destOf(id))}`); return ch.rpc.fsUploadAbort(id); }),
      fsStat: down(async (p: string) => {
        calls.entered.push('stat'); calls.trace.push(`stat:${role(p)}`);
        const n = ++stats; await (typeof hold?.stat === 'function' ? hold.stat(n) : hold?.stat); return ch.rpc.fsStat(p);
      }),
    }],
  });
  const flush = async () => { for (let i = 0; i < 12; i++) await app.flush(); };
  await flush();
  const q = <E extends Element>(host: 'tab' | 'drawer', sel: string) => app.document.querySelector<E>(`.${host}-host ${sel}`);
  const type = async (el: HTMLInputElement | HTMLTextAreaElement | null, v: string) => {
    assert.ok(el, 'the field is on screen');
    el.value = v; el.dispatchEvent(new app.window.Event('input', { bubbles: true })); await flush();
  };
  const paste = async (target: HTMLElement, many: boolean | 'file' = false) => {
    const file = new app.window.File(['raw'], 'shot.png', { type: 'image/png' });
    const event = new app.window.Event('paste', { bubbles: true, cancelable: true }) as any;
    const next = many === 'file' ? new app.window.File(['notes'], 'notes.txt', { type: 'text/plain' }) : new app.window.File(['raw'], 'second.png', { type: 'image/png' });
    const list = many ? [file, next] : [file];
    event.clipboardData = { items: list.map(f => ({ kind: 'file', getAsFile: () => f })), files: list, getData: () => '' };
    pasted = true; target.dispatchEvent(event); await flush();
  };
  const set = async (p: Record<string, unknown>) => { await app.setProps(p); await flush(); };
  /** The drawer stops being drawn (the window narrowed past its fit, a fold) and comes back. */
  const dropDrawer = async () => { await set({ drawer: false }); await set({ drawer: true }); };
  const openNew = async (n = 1) => set({ createRequest: { n } });
  const openCard = async (host: 'tab' | 'drawer') => { q<HTMLButtonElement>(host, '.card')!.click(); await flush(); };
  return { ...app, channel: ch, issues, calls, flush, q, type, paste, set, dropDrawer, openNew, openCard, guard: () => guard, back };
}
const val = (el: Element | null) => (el as HTMLInputElement | HTMLTextAreaElement | null)?.value;
const dialog = (app: { document: Document }) => app.document.querySelector('[role=alertdialog]');
const confirmBtn = (app: { document: Document }, last: boolean) => app.document.querySelector<HTMLButtonElement>(`[role=alertdialog] .dlg-actions button:${last ? 'last' : 'first'}-child`)!;


const gate = () => { let release = () => {}; const p = new Promise<void>((r) => { release = r; }); return { p, release }; };


// Board #160 (reviewer's retrospective of #148, notes 35-49): the WHOLE job-owned sequence, not only the
// last upload. Each row holds one answer the job awaits, retires the job while it is out (its chip
// removed, or its draft discarded), then releases it. `at` is the exact trace when the job is retired (the
// boundary was REACHED, nothing past it started); `after` is the exact trace once the answer is in. The
// rule it pins (testing.md § The retirement table): no SUBSEQUENT own request. A request already in
// flight completes (step() is check-then-act); a transfer already begun runs as #158 cancels it
// (ruling 45). This table does not prove cancellation.
// Each row names the step() site in attachments.svelte.ts whose guard decides it (`site`); the source pin
// below lists every site, and the negative controls (board #160 evidence) removed each in turn.
const head = ['mkdir', 'stat:gitignore', 'begin:gitignore', 'put:gitignore', 'commit:gitignore'];
// `site`: the step() whose guard decides the row; null where the answer is a failure that writes nothing
// and starts nothing (the job settles a retired entry), so no guard is involved.
// `ends`: the stage ENDS at this answer (it returns before its file loop), so it never reaches its last act,
// host.focus(); every other row's stage runs to its end and focuses the field it was staged from, which a
// removed chip leaves on screen and a Discard does not (#160 review P2).
type Row = { name: string; site: string | null; ends?: true; hold: () => { hold: Hold; release: () => void; second?: boolean | 'file' }; at: string[]; after: string[] };
const held = (key: keyof Hold, error?: string) => () => {
  const g = gate();
  const p = error ? g.p.then(() => { throw new Error(error); }) : g.p;
  p.catch(() => {});
  return { hold: { [key]: p } as Hold, release: g.release };
};
const rows: Row[] = [
  // #184: the socket was down at the paste; the job waits for the login, and is retired while it waits.
  // Its mkdir step's guard decides: nothing at all is sent, before or after the login comes back.
  // Retired during the wait: the stage's own signal ends the wait at once (the chat rows assert the stage ends
  // before the login), and nothing is sent when the login comes back.
  { name: 'the connection logs in again', site: 'targetStager: online', ends: true, hold: () => ({ hold: { offline: true }, release: () => {} }), at: [], after: [] },
  // SUCCESS answers.
  { name: 'mkdir answers (the guard between mkdir and the first stat)', site: 'ignoreSelf: first stat', ends: true, hold: held('mkdir'), at: ['mkdir'], after: ['mkdir'] },
  { name: 'the .gitignore stat answers missing', site: 'ignoreSelf: put', hold: () => { const g = gate(); return { hold: { stat: (n) => (n === 1 ? g.p : undefined) }, release: g.release }; }, at: ['mkdir', 'stat:gitignore'], after: ['mkdir', 'stat:gitignore'] },
  { name: 'the .gitignore stat answers present', site: 'targetStager: encode', hold: () => { const g = gate(); return { hold: { ignored: true, stat: (n) => (n === 1 ? g.p : undefined) }, release: g.release }; }, at: ['mkdir', 'stat:gitignore'], after: ['mkdir', 'stat:gitignore'] },
  { name: 'the .gitignore begin answers', site: 'targetStager: encode', hold: held('ignore'), at: ['mkdir', 'stat:gitignore', 'begin:gitignore'], after: head },
  { name: 'the .gitignore commit answers', site: 'targetStager: encode', hold: () => { const g = gate(); return { hold: { commit: (path) => (path.endsWith('/.gitignore') ? g.p : undefined) }, release: g.release }; }, at: head.slice(0, 4), after: head },
  // bitmap → encode is ONE local step (encodeImage): its second half runs, no request follows.
  { name: 'the bitmap decodes', site: 'targetStager: put', hold: held('bitmap'), at: [...head, 'bitmap'], after: [...head, 'bitmap', 'encode'] },
  { name: 'the encoder answers', site: 'targetStager: put', hold: held('encode'), at: [...head, 'bitmap', 'encode'], after: [...head, 'bitmap', 'encode'] },
  { name: 'the second file\u2019s turn comes (the loop-top guard)', site: 'targetStager: encode', hold: () => { const g = gate(); return { second: true, hold: { commit: (path) => (path.endsWith('/.gitignore') ? undefined : g.p) }, release: g.release }; },
    at: [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1'], after: [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1', 'commit:image1'] },
  { name: 'the second file’s turn comes (a non-image)', site: 'targetStager: file put', hold: () => { const g = gate(); return { second: 'file', hold: { commit: (path) => (path.endsWith('/.gitignore') ? undefined : g.p) }, release: g.release }; },
    at: [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1'], after: [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1', 'commit:image1'] },
  // ERROR answers.
  { name: 'mkdir refuses', site: 'ignoreSelf: first stat', ends: true, hold: held('mkdir', 'Permission denied: mkdir'), at: ['mkdir'], after: ['mkdir'] },
  { name: 'the .gitignore begin refuses (no recovery stat)', site: 'ignoreSelf: recovery stat', hold: held('ignore', 'Permission denied: upload destination'), at: ['mkdir', 'stat:gitignore', 'begin:gitignore'], after: ['mkdir', 'stat:gitignore', 'begin:gitignore'] },
  // A refusal while another writer lands the file: the recovery stat finds it, and the job goes on.
  { name: 'the recovery stat answers present', site: 'targetStager: encode', hold: () => {
    const g = gate(), refusal = Promise.reject(new Error('Permission denied: upload destination')); refusal.catch(() => {});
    return { hold: { ignore: refusal, raced: true, stat: (n) => (n === 2 ? g.p : undefined) }, release: g.release };
  }, at: ['mkdir', 'stat:gitignore', 'begin:gitignore', 'stat:gitignore'], after: ['mkdir', 'stat:gitignore', 'begin:gitignore', 'stat:gitignore'] },
  { name: 'the recovery stat answers missing', site: null, ends: true, hold: () => {
    const g = gate(), refusal = Promise.reject(new Error('Permission denied: upload destination')); refusal.catch(() => {});
    return { hold: { ignore: refusal, stat: (n) => (n === 2 ? g.p : undefined) }, release: g.release };
  }, at: ['mkdir', 'stat:gitignore', 'begin:gitignore', 'stat:gitignore'], after: ['mkdir', 'stat:gitignore', 'begin:gitignore', 'stat:gitignore'] },
  // A webp failure falls back to jpeg inside the same local step (encodeImage): a second encode, no request.
  { name: 'the encoder fails', site: null, hold: held('encode', 'encode'), at: [...head, 'bitmap', 'encode'], after: [...head, 'bitmap', 'encode', 'encode'] },
];
const fieldOf = (kind: string) => (kind === 'new' ? '.d-body-edit.fill' : kind === 'body' ? '.d-body-edit' : 'textarea.note-input');
for (const row of rows) for (const kind of ['new', 'body', 'note']) for (const action of ['remove', 'discard']) test(`#160 retired when ${row.name}: ${kind}/${action}: no subsequent own request`, async (context) => {
  const { hold, release, second } = row.hold();
  const app = await mount(context, {}, hold);
  try {
    if (kind === 'new') { await app.openNew(); await app.type(app.q('drawer', 'textarea.n-title'), 'Retirement trace'); } else await app.openCard('drawer');
    await app.paste(app.q<HTMLTextAreaElement>('drawer', fieldOf(kind))!, second);
    const chips = app.document.querySelectorAll<HTMLButtonElement>('.drawer-host .pend-x');
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length, second ? 2 : 1, 'the job is actually pending');
    assert.deepEqual([...app.calls.trace], row.at, 'at retirement: the boundary was reached, nothing past it started');
    // A second file's row retires THAT job by its chip; Discard retires both (the first's PUT is then #158's cancel).
    if (action === 'remove') { chips[second ? 1 : 0]!.click(); await app.flush(); }
    else { app.q<HTMLButtonElement>('drawer', '[aria-label="' + (kind === 'new' ? 'Cancel' : 'Back') + '"]')!.click(); await app.flush(); confirmBtn(app, true).click(); await app.flush(); }
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length, second && action === 'remove' ? 1 : 0, 'the entry left before its answer');
    release(); app.back(); for (let i = 0; i < 4; i++) await app.flush();
    const after = [...(second && action === 'discard' ? [...row.at, 'abort:image1'] : row.after), ...(action === 'remove' && !row.ends ? ['focus'] : [])];
    assert.deepEqual([...app.calls.trace], after, 'after the answer: no subsequent own request');
  } finally { release(); await app.close(); }
});

// The table's source side (#160, leader ruling 1): every request a store-owned job awaits goes through
// `await step(`, and every step() site has a row above. A bare request added later fails HERE, not only
// in a row the next author may forget to write.
/** The awaits and request calls of ignoreSelf and targetStager, read by the TypeScript parser (#160 round
 * 1, validator-2 note 12: a regex missed `await host.api.fsList(…)` and `await host.api.fsStat?.(…)`). */
function stagerAwaits(src: string) {
  const file = ts.createSourceFile('attachments.svelte.ts', src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  let ignore: ts.Node | undefined, target: ts.Node | undefined;
  const find = (n: ts.Node) => {
    if (ts.isVariableDeclaration(n) && n.name.getText() === 'ignoreSelf' && n.initializer) ignore = n.initializer;
    if (ts.isFunctionDeclaration(n) && n.name?.text === 'targetStager') target = n;
    ts.forEachChild(n, find);
  };
  find(file);
  // The callee of a call, without `?.`, `!` or parentheses: `step`, `ignoreSelf`, `host.api.fsMkdir`…
  const callee = (e: ts.Expression): string => {
    while (ts.isParenthesizedExpression(e) || ts.isNonNullExpression(e) || ts.isAwaitExpression(e)) e = e.expression;
    return e.getText().replace(/\?\./gu, '.').replace(/!/gu, '');
  };
  const awaits: { body: string; awaited: string; line: string }[] = [];
  const requests: { body: string; call: string; inStep: boolean; line: string }[] = [];
  const isStepArg = (n: ts.Node) => {
    for (let p: ts.Node | undefined = n.parent; p; p = p.parent) {
      if (ts.isCallExpression(p) && callee(p.expression) === 'step' && p.arguments.some((a) => a.pos <= n.pos && n.end <= a.end)) return true;
      if (ts.isVariableDeclaration(p) && p.name.getText() === 'present') return true;
    }
    return false;
  };
  const lineOf = (n: ts.Node) => n.getText().split('\n')[0]!.trim();
  const walk = (body: string) => (n: ts.Node): void => {
    if (ts.isAwaitExpression(n)) {
      let e: ts.Expression = n.expression;
      while (ts.isParenthesizedExpression(e) || ts.isNonNullExpression(e)) e = e.expression;
      awaits.push({ body, awaited: ts.isCallExpression(e) ? `${callee(e.expression)}(` : e.getText(), line: lineOf(n) });
    }
    // A request: a server RPC (any `host.api.` member, or an fs*/upload callee) or a job step of its own.
    if (ts.isCallExpression(n)) {
      const c = callee(n.expression);
      if (/^host\.api\.|^(?:fs\w+|put|encodeImage|uploadFile|present)$/u.test(c)) requests.push({ body, call: c, inStep: isStepArg(n), line: lineOf(n) });
    }
    ts.forEachChild(n, walk(body));
  };
  if (ignore) walk('ignoreSelf')(ignore);
  if (target) walk('targetStager')(target);
  return { found: !!ignore && !!target, awaits, requests };
}

// The table's source side (#160, leader ruling 1): every await of a store-owned job is `await step(` (or on
// the allow-list with its reason), every request call is a step()'s argument, and every step() site has a
// row above. A bare request added later fails HERE, not only in a row the next author may forget to write.
test('#160: every awaited request of a store-owned job is a step(), and every step() site has a row', async () => {
  const src = await readFile(new URL('./attachments.svelte.ts', import.meta.url), 'utf8');
  const { found, awaits, requests } = stagerAwaits(src);
  assert.ok(found, 'both bodies found');
  const allowed: Record<string, string> = {
    'ignoreSelf(': 'a composite of steps: its own awaits are held to this same rule (the ignoreSelf body)',
  };
  // #161 (leader ruling 1): the chat runs this same pipeline now, and the allow-list did not grow.
  assert.deepEqual(Object.keys(allowed), ['ignoreSelf('], 'the allow-list is exactly the one composite');
  for (const a of awaits) assert.ok(a.awaited === 'step(' || allowed[a.awaited], `${a.body}: a bare await is not a step(): ${a.line}`);
  for (const r of requests) assert.ok(r.inStep, `${r.body}: a request outside step(): ${r.line}`);
  // The sites, in source order, each named by its request.
  const steps = awaits.filter((a) => a.awaited === 'step(');
  const label = (line: string) => /online\(stageGone\.signal/u.test(line) ? 'targetStager: online' : /fsMkdir/u.test(line) ? 'targetStager: mkdir' : /encodeImage/u.test(line) ? 'targetStager: encode'
    : /put\(path, encoded/u.test(line) ? 'targetStager: put' : /put\(path, j\.f/u.test(line) ? 'targetStager: file put' : /put\(path, new Blob/u.test(line) ? 'ignoreSelf: put' : /present/u.test(line) ? 'present' : `unknown: ${line}`;
  assert.deepEqual(steps.map((a) => `${a.body}/${label(a.line)}`), ['ignoreSelf/present', 'ignoreSelf/ignoreSelf: put', 'ignoreSelf/present', 'targetStager/targetStager: online', 'targetStager/targetStager: mkdir', 'targetStager/targetStager: encode', 'targetStager/targetStager: put', 'targetStager/targetStager: file put']);
  const all = ['ignoreSelf: first stat', 'ignoreSelf: put', 'ignoreSelf: recovery stat', 'targetStager: online', 'targetStager: mkdir', 'targetStager: encode', 'targetStager: put', 'targetStager: file put'];
  // Every site but one decides a row. The exception: nothing can retire a job before its FIRST step (since
  // #184 the wait for the connection; mkdir follows it and has its row), as the entries are added in the
  // same task, with no await before it.
  // #184: mkdir's guard joins the list, named (leader ruling on #161: a list does not grow silently). Only
  // MICROTASKS separate it from the end of the wait: a retirement is a task, so it either lands during the
  // wait (the stage's signal ends it: the 'connection logs in again' rows, and #184 chat 'clear() during
  // the wait' reddens without the signal) or after mkdir has started. Its removal reddens nothing, measured.
  const noRow: Record<string, string> = {
    'targetStager: online': 'no await precedes it: the job is born live in the same task',
    'targetStager: mkdir': 'only microtasks after the wait: a retirement ends the wait through the stage signal, or comes after mkdir started',
  };
  assert.deepEqual(Object.keys(noRow), ['targetStager: online', 'targetStager: mkdir'], 'the sites without a row, each with its reason');
  for (const site of all) assert.ok(noRow[site] || rows.some((r) => r.site === site), `the step() site '${site}' has a row`);
  for (const r of rows) assert.ok(r.site === null || all.includes(r.site), `row '${r.name}' names a real site`);
});

// The pin's own negative controls (validator-2 note 12): each bare form, added after mkdir, is caught.
test('#160: the pin catches a bare await of a member RPC, an optional-call RPC and a step closure', async () => {
  const src = await readFile(new URL('./attachments.svelte.ts', import.meta.url), 'utf8');
  const at = "if (await step(anyLive, () => host.api.fsMkdir(`${ws}/.tmm/uploads`)) === RETIRED) return;";
  assert.ok(src.includes(at), 'the mkdir step is where the mutants go');
  const bad = (src2: string) => { const { awaits, requests } = stagerAwaits(src2); return awaits.some((a) => a.awaited !== 'step(' && a.awaited !== 'ignoreSelf(') || requests.some((r) => !r.inStep); };
  assert.equal(bad(src), false, 'control: the source as committed passes');
  for (const mutant of ['await host.api.fsList(`${ws}/.tmm/uploads`);', 'await host.api.fsStat?.(`${ws}/.tmm/uploads`);', 'await present();', 'void host.api.fsStat(`${ws}`);']) {
    assert.equal(bad(src.replace(at, `${at}\n        ${mutant}`)), true, `caught: ${mutant}`);
  }
  const ignoreAt = 'const found = await step(live, present);';
  assert.equal(bad(src.replace(ignoreAt, 'const found = await present();')), true, 'caught in ignoreSelf: a bare first stat');
});

// The live controls: the same fixture with nothing retired runs the whole sequence, so each row's
// silence above is the guard's, not the fixture's.
test('#160 live control: two pasted images run the whole sequence, .gitignore missing and present', async (context) => {
  for (const ignored of [false, true]) {
    const app = await mount(context, {}, { ignored });
    try {
      await app.openNew(); await app.type(app.q('drawer', 'textarea.n-title'), 'Live');
      await app.paste(app.q<HTMLTextAreaElement>('drawer', '.d-body-edit.fill')!, true);
      await app.flush();
      const images = ['bitmap', 'encode', 'begin:image1', 'put:image1', 'commit:image1', 'bitmap', 'encode', 'begin:image2', 'put:image2', 'commit:image2'];
      assert.deepEqual(app.calls.trace, [...(ignored ? ['mkdir', 'stat:gitignore'] : head), ...images, 'focus']);
      assert.equal(app.document.querySelectorAll('.drawer-host .pend-x').length, 2, 'both landed');
    } finally { await app.close(); }
  }
});

test('live job still makes recovery stat after gitignore begin error', async context => {
 const g=gate();const refusal=g.p.then(()=>{throw new Error('Permission denied: upload destination');});
 const app=await mount(context,{}, {ignore:refusal});
 try {
  await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Live error control');
  await app.paste(app.q<HTMLTextAreaElement>('drawer','.d-body-edit.fill')!);
  assert.equal(app.channel.begun.length,1);g.release();await app.flush();
  assert.equal(app.calls.entered.filter(x=>x==='stat').length,2,'live recovery is meaningful');
  assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.err').length,1,'live failure is visible');
 } finally {g.release();await app.close();}
});

// Board #158 (A1 measured on main e5f6b42d: a removed chip's waiting or running upload still landed its file):
// a retired job's upload is CANCELLED through uploadFile's signal, at the store's one departure (drop). The
// real limiter holds one transfer (tmux_transfer_limit 1); the first image's commit is held, so it RUNS, and
// a second paste WAITS for its slot.
const images = (app: { channel: { begun: string[] } }) => app.channel.begun.filter((p) => !p.endsWith('/.gitignore'));
for (const kind of ['new', 'body', 'note']) for (const action of ['remove', 'discard']) for (const which of ['waiting', 'running'] as const) test(`#158: a ${which} upload whose job is retired (${kind}/${action}) is cancelled and lands nothing`, async (context) => {
  const commit = gate(), app = await mount(context, {}, { limit: 1, commit: (path) => (path.endsWith('/.gitignore') ? undefined : commit.p) });
  try {
    if (kind === 'new') { await app.openNew(); await app.type(app.q('drawer', 'textarea.n-title'), 'Cancel'); } else await app.openCard('drawer');
    const field = kind === 'new' ? '.d-body-edit.fill' : kind === 'body' ? '.d-body-edit' : 'textarea.note-input';
    await app.paste(app.q<HTMLTextAreaElement>('drawer', field)!);
    assert.equal(images(app).length, 1, 'control: the first upload runs (its commit is held)');
    await app.paste(app.q<HTMLTextAreaElement>('drawer', field)!);
    assert.equal(images(app).length, 1, 'control: the second waits for the slot, nothing begun');
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length, 2);
    const first = images(app)[0]!;
    if (action === 'remove') { app.document.querySelectorAll<HTMLButtonElement>('.drawer-host .pend-x')[which === 'running' ? 0 : 1]!.click(); await app.flush(); }
    else { app.q<HTMLButtonElement>('drawer', '[aria-label="' + (kind === 'new' ? 'Cancel' : 'Back') + '"]')!.click(); await app.flush(); confirmBtn(app, true).click(); await app.flush(); }
    await app.flush();
    const retiredRunning = which === 'running' || action === 'discard';
    const retiredWaiting = which === 'waiting' || action === 'discard';
    if (retiredRunning) {
      assert.equal(app.channel.signals.get(first)?.aborted, true, 'the running PUT was aborted');
      assert.deepEqual(app.channel.aborted, [first], 'its session was aborted, so the gateway removes the part');
    }
    commit.release(); await app.flush(); await app.flush();
    const landed = app.channel.committed.map((c) => c.path).filter((p) => !p.endsWith('/.gitignore'));
    if (retiredRunning) assert.ok(!landed.includes(first), 'the running file never committed');
    else assert.ok(landed.includes(first), 'control: the chip left alone still lands');
    if (retiredWaiting) assert.equal(images(app).length, 1, 'the waiting job never began a session');
    else { assert.equal(images(app).length, 2, 'the other chip of the same draft is untouched: it begins once the slot frees'); assert.equal(landed.length, 1, 'and lands'); }
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length, 0, 'nothing is left uploading');
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-x').length, action === 'discard' ? 0 : 1, 'the attachment left alone is there, done');
  } finally { commit.release(); await app.close(); }
});

test('#158: a chip whose upload already settled is removed without any cancel, and a new job gets the slot', async (context) => {
  const app = await mount(context, {}, { limit: 1 });
  try {
    await app.openNew(); await app.type(app.q('drawer', 'textarea.n-title'), 'Settled');
    await app.paste(app.q<HTMLTextAreaElement>('drawer', '.d-body-edit.fill')!);
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length, 0, 'control: it settled');
    app.q<HTMLButtonElement>('drawer', '.pend-x')!.click(); await app.flush();
    assert.deepEqual(app.channel.aborted, [], 'nothing to cancel');
    await app.paste(app.q<HTMLTextAreaElement>('drawer', '.d-body-edit.fill')!);
    assert.equal(images(app).length, 2, 'the slot was free for the next job');
  } finally { await app.close(); }
});

// Board #184 (owner, 2026-11-27 10:34: 'upload failed: not connected' after the picker sat open): a file
// pasted while the socket is down WAITS for the login (bounded, ONLINE_WAIT_MS) instead of failing at once.
test('#184 board: a paste while the socket is down waits for the connection, then lands once it logs in again', async (context) => {
  const app = await mount(context, {}, { offline: true });
  try {
    await app.openCard('drawer');
    await app.paste(app.q<HTMLTextAreaElement>('drawer', '.d-body-edit')!);
    assert.deepEqual([...app.calls.trace], [], 'nothing is sent while the socket is down');
    assert.equal(app.q('drawer', '.pend-chip.uploading .pend-why')?.textContent, 'Waiting for the connection', 'the chip says what it waits for');
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.err').length, 0, 'not failed');
    await app.advance(2000);
    app.back(); for (let i = 0; i < 4; i++) await app.flush();
    assert.deepEqual([...app.calls.trace], [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1', 'commit:image1', 'focus'], 'after the login: the whole sequence');
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length, 0);
    assert.match(app.q<HTMLTextAreaElement>('drawer', '.d-body-edit')!.value, /\[img:1\]/u, 'it landed');
  } finally { app.back(); await app.close(); }
});
test('#184 board: a socket that does not log in within the bound fails as today, with \u2018not connected\u2019', async (context) => {
  const app = await mount(context, {}, { offline: true });
  try {
    await app.openCard('drawer');
    await app.paste(app.q<HTMLTextAreaElement>('drawer', '.d-body-edit')!);
    await app.advance(14900);
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.err').length, 0, 'still waiting just before the bound');
    await app.advance(200); for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.err').length, 1, 'failed at the bound');
    assert.match(app.q('drawer', '.pend-chip.err .pend-why')?.textContent ?? '', /not connected/u);
    assert.deepEqual([...app.calls.trace], [], 'and nothing was sent');
  } finally { app.back(); await app.close(); }
});

// The reviewer's tip item (#184 note 3): the stagers' puts wait too, not only Files. The socket drops right
// after the .gitignore lands: the image's put waits for the login instead of failing, then lands.
test('#184 board: a socket that drops between the .gitignore and the image waits in the image\u2019s put, then lands', async (context) => {
  const app = await mount(context, {}, { dropAfterIgnore: true });
  try {
    await app.openCard('drawer');
    await app.paste(app.q<HTMLTextAreaElement>('drawer', '.d-body-edit')!);
    assert.deepEqual([...app.calls.trace], [...head, 'bitmap', 'encode'], 'the image is ready; its put has not begun');
    assert.equal(app.q('drawer', '.pend-chip.uploading .pend-why')?.textContent, 'Waiting for the connection');
    await app.advance(2000);
    app.back(); for (let i = 0; i < 4; i++) await app.flush();
    assert.deepEqual([...app.calls.trace], [...head, 'bitmap', 'encode', 'begin:image1', 'put:image1', 'commit:image1', 'focus']);
    assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.err').length, 0);
  } finally { app.back(); await app.close(); }
});
