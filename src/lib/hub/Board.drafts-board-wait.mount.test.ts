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

const pair = compileMount(new URL('./BoardWaitPair.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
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
      window.localStorage.setItem('tmux_transfer_limit','1');
      window.localStorage.setItem('tmux_locale','en');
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


test('real Board twin renders Waiting for its one store-owned queued upload',async context=>{
 const app=await mount(context);const held=await(app.window as any).__slots.acquire();try{
  await app.openNew();await app.type(app.q('drawer','textarea.n-title'),'Shared pending upload');await app.paste(app.q<HTMLTextAreaElement>('drawer','.d-body-edit.fill')!);
  assert.equal((app.window as any).__slots.waiting,1,'real app limiter has the queued job');
  // #182: said ONCE, on the file's chip; the attach button stays 'Attach file', pending and closed.
  assert.equal(app.q('drawer','.pend-chip.uploading .pend-why')?.textContent,'Waiting for a transfer slot','starting Board says Waiting on the chip');
  const wait=app.q<HTMLButtonElement>('drawer','.attach-line button');assert.ok(wait);assert.equal(wait.getAttribute('aria-label'),'Attach file');assert.equal(wait.disabled,true);
  await app.set({tab:true});app.q<HTMLButtonElement>('tab','[aria-label="New issue"]')!.click();await app.flush();
  assert.equal(app.document.querySelectorAll('.tab-host .pend-chip.uploading').length,1,'twin sees the SAME upload job');
  assert.equal(app.q('tab','.pend-chip.uploading .pend-why')?.textContent,'Waiting for a transfer slot','twin must report the actual waiting state of that shared job');
 }finally{held();await app.flush();await app.close();}
});
