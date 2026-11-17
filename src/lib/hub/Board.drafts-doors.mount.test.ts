// Board #148 round 1 HOLD (validator-2 note 28, ruled 29): validator-2's door rows, committed as the
// table (paths adjusted only). Identity and lifetime: a record's epoch, a job's own entry, the
// paste-time caret of the live editor, keys as data, the store-owned stager's truthful waiting.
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

async function mount(context: TestContext, props: Record<string, unknown> = {}, hold?: { save?: Promise<void>; note?: Promise<void>; create?: Promise<void>; upload?: Promise<void> | ((path: string) => Promise<void> | void) }) {
  const issues = fresh();
  const calls = { saves: [] as any[], notes: [] as any[], revoked: [] as string[] };
  let guard: { ask: (action: () => void) => void; dirty: () => boolean } | null = null;
  const ch = uploadChannel((path) => (path.endsWith('/.gitignore') ? undefined : typeof hold?.upload === 'function' ? hold.upload(path) : hold?.upload));
  let thumbs = 0;
  const app = await (await pair).mount(context, {
    props: { tab: false, drawer: true, tabVisible: true, drawerVisible: true, createRequest: null, onCloseGuard: (g: typeof guard) => { guard = g; }, ...props },
    setup(window) {
      window.Element.prototype.getAnimations = () => [];
      const w = window as any;
      w.createImageBitmap = async () => ({ width: 10, height: 10, close() {} });
      w.HTMLCanvasElement.prototype.getContext = () => ({ drawImage() {} });
      w.HTMLCanvasElement.prototype.toBlob = function (cb: (b: Blob) => void) { cb(new w.Blob(['img'], { type: 'image/webp' })); };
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
      fsMkdir: async () => ({}),
      ...ch.rpc,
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
  return { ...app, issues, calls, flush, q, type, paste, set, dropDrawer, openNew, openCard, guard: () => guard };
}
const val = (el: Element | null) => (el as HTMLInputElement | HTMLTextAreaElement | null)?.value;
const dialog = (app: { document: Document }) => app.document.querySelector('[role=alertdialog]');
const confirmBtn = (app: { document: Document }, last: boolean) => app.document.querySelector<HTMLButtonElement>(`[role=alertdialog] .dlg-actions button:${last ? 'last' : 'first'}-child`)!;


const gate = () => { let release = () => {}; const p = new Promise<void>((r) => { release = r; }); return { p, release }; };

for (const kind of ['new','body','note']) test('an upload removed before landing never inserts a token: '+kind,async context=>{
 const g=gate(),app=await mount(context,{}, {upload:g.p});try{
  if(kind==='new'){await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Title');}else await app.openCard('drawer');
  const field=kind==='new'?'.d-body-edit.fill':kind==='body'?'.d-body-edit':'textarea.note-input';
  await app.type(app.q('drawer',field),'abCD');await app.paste(app.q<HTMLTextAreaElement>('drawer',field)!);
  assert.equal(app.document.querySelectorAll('.drawer-host .pend-chip.uploading').length,1);
  app.q<HTMLButtonElement>('drawer','.pend-x')!.click();await app.flush();g.release();await app.flush();
  assert.equal(val(app.q('drawer',field)),'abCD','removed job may not resurrect its token');assert.equal(app.document.querySelectorAll('.drawer-host .pend-thumb,.drawer-host .pend-chip').length,0);
 }finally{g.release();await app.close();}
});
for (const kind of ['new','body','note']) test('an upload discarded before landing never resurrects draft: '+kind,async context=>{
 const g=gate(),app=await mount(context,{}, {upload:g.p});try{
  if(kind==='new'){await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Discard me');}else await app.openCard('drawer');
  const field=kind==='new'?'.d-body-edit.fill':kind==='body'?'.d-body-edit':'textarea.note-input';
  await app.paste(app.q<HTMLTextAreaElement>('drawer',field)!);
  app.q<HTMLButtonElement>('drawer','[aria-label="'+(kind==='new'?'Cancel':'Back')+'"]')!.click();await app.flush();confirmBtn(app,true).click();await app.flush();
  g.release();await app.flush();if(kind==='new')await app.openNew(2);else await app.openCard('drawer');
  assert.equal(val(app.q('drawer',field)),kind==='body'?'Body':'','Discard must remain effective after job settles');assert.equal(app.document.querySelectorAll('.drawer-host .pend-thumb,.drawer-host .pend-chip').length,0);
 }finally{g.release();await app.close();}
});
for (const kind of ['new','body','note']) test('store-owned image lands at the shown editors caret: '+kind,async context=>{
 const app=await mount(context);try{
  if(kind==='new'){await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Caret');}else await app.openCard('drawer');
  const field=kind==='new'?'.d-body-edit.fill':kind==='body'?'.d-body-edit':'textarea.note-input',el=app.q<HTMLTextAreaElement>('drawer',field)!;
  await app.type(el,'abCD');el.setSelectionRange(2,2);await app.paste(el);
  assert.equal(val(app.q('drawer',field)),'ab [img:1]CD','same pipeline inserts at caret, not always the end');
 }finally{await app.close();}
});
test('late Create cannot clear a newly recreated form with matching revision number',async context=>{
 const g=gate(),app=await mount(context,{}, {create:g.p});try{
  await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Old send');app.q<HTMLButtonElement>('drawer','.detail .icon-btn.go')!.click();await app.flush();
  await app.set({drawer:false,tab:true});app.q<HTMLButtonElement>('tab','[aria-label="New issue"]')!.click();await app.flush();
  app.q<HTMLButtonElement>('tab','[aria-label="Cancel"]')!.click();await app.flush();confirmBtn(app,true).click();await app.flush();
  app.q<HTMLButtonElement>('tab','[aria-label="New issue"]')!.click();await app.flush();await app.type(app.q('tab','textarea.n-title'),'Future unsaved');
  g.release();await app.flush();assert.equal(val(app.q('tab','textarea.n-title')),'Future unsaved','revision counter on another record is not the sent record');
 }finally{g.release();await app.close();}
});
test('accepted same-second base residual does not lose unsaved note; strictly newer read catches up',async context=>{
 const app=await mount(context);try{
  await app.openCard('drawer');await app.type(app.q('drawer','.d-title-input'),'Saved');await app.type(app.q('drawer','textarea.note-input'),'Unsaved note');
  app.q<HTMLButtonElement>('drawer','.detail .icon-btn.go')!.click();await app.flush();
  await app.set({drawerVisible:false});app.issues[0]!.body='Same second update';await app.set({drawerVisible:true});
  assert.equal(val(app.q('drawer','.d-body-edit')),'Body','ruling20: equal timestamp after save is held');assert.equal(val(app.q('drawer','textarea.note-input')),'Unsaved note');
  await app.set({drawerVisible:false});app.issues[0]!.updated_at=101;await app.set({drawerVisible:true});assert.equal(val(app.q('drawer','.d-body-edit')),'Same second update');assert.equal(val(app.q('drawer','textarea.note-input')),'Unsaved note');
 }finally{await app.close();}
});

for (const session of ['constructor','__proto__','toString'])test('new draft supports valid project session name '+session,async context=>{
 const app=await mount(context,{session});try{
  await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Project text');
  assert.equal(app.q<HTMLButtonElement>('drawer','.detail .icon-btn.go')!.disabled,false,'typed project title is content');
  await app.dropDrawer();assert.equal(val(app.q('drawer','textarea.n-title')),'Project text','working copy of this project remains dirty and resumes');
 }finally{await app.close();}
});

for (const kind of ['new','body','note']) test('later caret movement cannot move a pending pasted image: '+kind,async context=>{
 const g=gate(),app=await mount(context,{}, {upload:g.p});try{
  if(kind==='new'){await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Caret');}else await app.openCard('drawer');
  const field=kind==='new'?'.d-body-edit.fill':kind==='body'?'.d-body-edit':'textarea.note-input',el=app.q<HTMLTextAreaElement>('drawer',field)!;
  await app.type(el,'abCD');el.setSelectionRange(2,2);await app.paste(el);el.setSelectionRange(4,4);g.release();await app.flush();
  assert.equal(val(app.q('drawer',field)),'ab [img:1]CD','keep paste-time insertion point while the same editor stays mounted');
 }finally{g.release();await app.close();}
});
