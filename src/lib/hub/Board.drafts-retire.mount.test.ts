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
import { compileMount } from '../test/mount.ts';
import { uploadChannel } from '../test/upload-channel.ts';

const pair = compileMount(new URL('./BoardPair.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type Issue = { id: number; title: string; body: string; status: string; assignee: string; editable: boolean; created_at: number; updated_at: number; notes: unknown[] };
const fresh = (): Issue[] => [{ id: 1, title: 'Keep this issue', body: 'Body', status: 'todo', assignee: '', editable: true, created_at: 100, updated_at: 100, notes: [] }];

async function mount(context: TestContext, props: Record<string, unknown> = {}, hold?: { ignore?: Promise<void>; save?: Promise<void>; note?: Promise<void>; create?: Promise<void>; mkdir?: Promise<void>; stat?: Promise<void>; bitmap?: Promise<void>; encode?: Promise<void>; upload?: Promise<void> | ((path: string) => Promise<void> | void); commit?: (path: string) => Promise<void> | void; limit?: number }) {
  const issues = fresh();
  const calls = { saves: [] as any[], notes: [] as any[], revoked: [] as string[], entered: [] as string[] };
  let guard: { ask: (action: () => void) => void; dirty: () => boolean } | null = null;
  const ch = uploadChannel((path) => (path.endsWith('/.gitignore') ? hold?.ignore : typeof hold?.upload === 'function' ? hold.upload(path) : hold?.upload), (path) => hold?.commit?.(path));
  let thumbs = 0;
  const app = await (await pair).mount(context, {
    props: { tab: false, drawer: true, tabVisible: true, drawerVisible: true, createRequest: null, onCloseGuard: (g: typeof guard) => { guard = g; }, ...props },
    setup(window) {
      window.Element.prototype.getAnimations = () => [];
      if (hold?.limit) window.localStorage.setItem('tmux_transfer_limit', String(hold.limit));
      const w = window as any;
      w.createImageBitmap = async () => { calls.entered.push('bitmap'); await hold?.bitmap; return { width: 10, height: 10, close() {} }; };
      w.HTMLCanvasElement.prototype.getContext = () => ({ drawImage() {} });
      w.HTMLCanvasElement.prototype.toBlob = function (cb: (b: Blob) => void) { calls.entered.push('encode'); Promise.resolve(hold?.encode).then(() => cb(new w.Blob(['img'], { type: 'image/webp' }))); };
      w.URL.createObjectURL = () => `blob:thumb-${++thumbs}`;
      w.URL.revokeObjectURL = (u: string) => { calls.revoked.push(u); };
      w.fetch = ch.fetch;
    },
    modules: [{
      getCaps: () => ['board_dispatch', 'board_agreement'], onCaps: () => undefined,
      projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'Fixture', path: '/work/fixture' }, live: true }] }),
      hubRooms: async () => ({ rooms: {} }),
      boardCounts: async () => ({ counts: { fixture: { todo: issues.length, doing: 0, review: 0, done: 0, total: issues.length } } }),
      hubAgents: async () => ({ agents: [] }),
      boardList: async () => ({ issues }),
      boardGet: async (_s: string, id: number) => ({ ...issues.find((i) => i.id === id)! }),
      boardSave: async (_s: string, patch: any) => { calls.saves.push(patch); await (patch.id == null ? hold?.create : hold?.save); const i = issues.find((x) => x.id === patch.id); if (i) Object.assign(i, patch); return { id: patch.id ?? 9 }; },
      boardNote: async (_s: string, id: number, body: string) => { calls.notes.push({ id, body }); await hold?.note; return {}; },
      boardDelete: async () => ({}),
      fsMkdir: async () => { calls.entered.push('mkdir'); await hold?.mkdir; return {}; },
      ...ch.rpc,
      fsStat: async (p: string) => { calls.entered.push('stat'); await hold?.stat; return ch.rpc.fsStat(p); },
    }],
  });
  const flush = async () => { for (let i = 0; i < 12; i++) await app.flush(); };
  await flush();
  const q = <E extends Element>(host: 'tab' | 'drawer', sel: string) => app.document.querySelector<E>(`.${host}-host ${sel}`);
  const type = async (el: HTMLInputElement | HTMLTextAreaElement | null, v: string) => {
    assert.ok(el, 'the field is on screen');
    el.value = v; el.dispatchEvent(new app.window.Event('input', { bubbles: true })); await flush();
  };
  const paste = async (target: HTMLElement, many = false) => {
    const file = new app.window.File(['raw'], 'shot.png', { type: 'image/png' });
    const event = new app.window.Event('paste', { bubbles: true, cancelable: true }) as any;
    const list = many ? [file, new app.window.File(['raw'], 'second.png', { type: 'image/png' })] : [file];
    event.clipboardData = { items: list.map(f => ({ kind: 'file', getAsFile: () => f })), files: list, getData: () => '' };
    target.dispatchEvent(event); await flush();
  };
  const set = async (p: Record<string, unknown>) => { await app.setProps(p); await flush(); };
  /** The drawer stops being drawn (the window narrowed past its fit, a fold) and comes back. */
  const dropDrawer = async () => { await set({ drawer: false }); await set({ drawer: true }); };
  const openNew = async (n = 1) => set({ createRequest: { n } });
  const openCard = async (host: 'tab' | 'drawer') => { q<HTMLButtonElement>(host, '.card')!.click(); await flush(); };
  return { ...app, channel: ch, issues, calls, flush, q, type, paste, set, dropDrawer, openNew, openCard, guard: () => guard };
}
const val = (el: Element | null) => (el as HTMLInputElement | HTMLTextAreaElement | null)?.value;
const dialog = (app: { document: Document }) => app.document.querySelector('[role=alertdialog]');
const confirmBtn = (app: { document: Document }, last: boolean) => app.document.querySelector<HTMLButtonElement>(`[role=alertdialog] .dlg-actions button:${last ? 'last' : 'first'}-child`)!;


const gate = () => { let release = () => {}; const p = new Promise<void>((r) => { release = r; }); return { p, release }; };


for (const door of ['mkdir','stat','bitmap','encode'])for(const kind of ['new','body','note'])for(const action of ['remove','discard'])test('retired upload at '+door+' answer starts no later upload: '+kind+'/'+action,async context=>{
 const g=gate(),app=await mount(context,{}, {[door]:g.p});try{
  if(kind==='new'){await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Early retirement');}else await app.openCard('drawer');
  const field=kind==='new'?'.d-body-edit.fill':kind==='body'?'.d-body-edit':'textarea.note-input';await app.paste(app.q<HTMLTextAreaElement>('drawer',field)!);
  assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length,1,'job is actually pending');
  assert.ok(app.calls.entered.includes(door),'the deferred boundary was REACHED before retirement');
  assert.equal(app.channel.begun.filter(p=>!p.endsWith('/.gitignore')).length,0,'control: no image upload begun');
  if(action==='remove'){app.q<HTMLButtonElement>('drawer','.pend-x')!.click();await app.flush();}else{app.q<HTMLButtonElement>('drawer','[aria-label="'+(kind==='new'?'Cancel':'Back')+'"]')!.click();await app.flush();confirmBtn(app,true).click();await app.flush();}
  g.release();await app.flush();
  assert.equal(app.channel.begun.filter(p=>!p.endsWith('/.gitignore')).length,0,'ruling33: retired job starts no later upload after current answer');
 }finally{g.release();await app.close();}
});

// validator-2's retired-error rows (#148 round 3, note 41; leader's bounded fix past the cap).
// A server's legal begin refusal (permissions, a destination replaced by a directory,
// or a failed RPC) reaches ignoreSelf's recovery stat. Retirement must gate it too.
for (const kind of ['new','body','note']) for (const action of ['remove','discard']) test('retired gitignore begin ERROR starts no recovery stat: '+kind+'/'+action, async context => {
 const g=gate();
 const refusal=g.p.then(()=>{throw new Error('Permission denied: upload destination');});
 const app=await mount(context,{}, {ignore:refusal});
 try {
  if(kind==='new'){await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Error boundary');}else await app.openCard('drawer');
  const field=kind==='new'?'.d-body-edit.fill':kind==='body'?'.d-body-edit':'textarea.note-input';
  await app.paste(app.q<HTMLTextAreaElement>('drawer',field)!);
  assert.equal(app.channel.begun.length,1,'begin request positively reached');
  assert.ok(app.channel.begun[0]?.endsWith('/.gitignore'),'the existing request is the ignore file');
  assert.equal(app.calls.entered.filter(x=>x==='stat').length,1,'only the first stat was requested');
  assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length,1);
  if(action==='remove'){app.q<HTMLButtonElement>('drawer','.pend-x')!.click();await app.flush();}
  else {app.q<HTMLButtonElement>('drawer','[aria-label="'+(kind==='new'?'Cancel':'Back')+'"]')!.click();await app.flush();confirmBtn(app,true).click();await app.flush();}
  assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length,0,'entry actually retired before answer');
  g.release();await app.flush();
  assert.equal(app.calls.entered.filter(x=>x==='stat').length,1,'retired job must not request fallback stat after error answer');
  assert.equal(app.channel.begun.length,1,'no later upload request');
 } finally {g.release();await app.close();}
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
