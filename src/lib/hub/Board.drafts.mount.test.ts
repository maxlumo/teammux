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

async function mount(context: TestContext, props: Record<string, unknown> = {}, hold?: { save?: Promise<void>; note?: Promise<void>; create?: Promise<void>; upload?: Promise<void>; read?: () => Promise<void> | undefined }) {
  const issues = fresh();
  const calls = { saves: [] as any[], notes: [] as any[], revoked: [] as string[] };
  let guard: { ask: (action: () => void) => void; dirty: () => boolean } | null = null;
  const ch = uploadChannel((path) => (path.endsWith('/.gitignore') ? undefined : hold?.upload));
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
      getCaps: () => ['board_dispatch'], onCaps: () => undefined,
      projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'Fixture', path: '/work/fixture' }, live: true }] }),
      hubRooms: async () => ({ rooms: {} }),
      boardCounts: async () => ({ counts: { fixture: { todo: issues.length, doing: 0, review: 0, done: 0, total: issues.length } } }),
      hubAgents: async () => ({ agents: [] }),
      boardList: async () => ({ issues }),
      // A read answers the server's text as it was WHEN ASKED (a reply delayed in transit).
      boardGet: async (_s: string, id: number) => { const snap = { ...issues.find((i) => i.id === id)! }; await hold?.read?.(); return snap; },
      boardSave: async (_s: string, patch: any) => { calls.saves.push(patch); await (patch.id == null ? hold?.create : hold?.save); const i = issues.find((x) => x.id === patch.id); if (i) Object.assign(i, patch, { updated_at: i.updated_at + 1 }); return { id: patch.id ?? 9 }; },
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
  const paste = async (target: HTMLElement) => {
    const file = new app.window.File(['raw'], 'shot.png', { type: 'image/png' });
    const event = new app.window.Event('paste', { bubbles: true, cancelable: true }) as any;
    event.clipboardData = { items: [{ kind: 'file', getAsFile: () => file }], files: [file], getData: () => '' };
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

test('a new issue typed in the drawer survives the drawer being dropped and drawn again, unsaved', async (context) => {
  const app = await mount(context);
  try {
    await app.openNew();
    await app.type(app.q('drawer', 'textarea.n-title'), 'A new title');
    await app.type(app.q('drawer', '.d-body-edit.fill'), 'A new body');
    await app.dropDrawer();
    assert.equal(val(app.q('drawer', 'textarea.n-title')), 'A new title', 'the form is back with its title');
    assert.equal(val(app.q('drawer', '.d-body-edit.fill')), 'A new body');
    assert.equal(app.guard()?.dirty(), true, 'and it is unsaved: the close guard knows');
  } finally { await app.close(); }
});

test('an edit of an issue and a note being written survive the drawer being dropped and drawn again', async (context) => {
  const app = await mount(context);
  try {
    await app.openCard('drawer');
    await app.type(app.q('drawer', '.d-title-input'), 'Edited title');
    await app.type(app.q('drawer', 'textarea.note-input'), 'A note');
    await app.dropDrawer();
    assert.equal(val(app.q('drawer', '.d-title-input')), 'Edited title', 'the issue is open again, edited');
    assert.equal(val(app.q('drawer', 'textarea.note-input')), 'A note', 'with its note');
  } finally { await app.close(); }
});

test('a settled pasted image stays with the draft and its thumbnail is not revoked by the unmount', async (context) => {
  const app = await mount(context);
  try {
    await app.openNew();
    const body = app.q<HTMLTextAreaElement>('drawer', '.d-body-edit.fill')!;
    await app.type(body, 'See ');
    await app.paste(body);
    assert.equal(val(app.q('drawer', '.d-body-edit.fill')), 'See [img:1]');
    await app.dropDrawer();
    assert.equal(val(app.q('drawer', '.d-body-edit.fill')), 'See [img:1]', 'the token is back');
    assert.ok(app.q('drawer', '.pend-thumb img'), 'and its chip');
    assert.deepEqual(app.calls.revoked, [], 'the kept thumbnail was not revoked');
  } finally { await app.close(); }
});

test('the drawer dropped (a fold): New issue on the Board tab shows the drawer\'s typed text', async (context) => {
  const app = await mount(context);
  try {
    await app.openNew();
    await app.type(app.q('drawer', 'textarea.n-title'), 'Typed in the drawer');
    await app.set({ drawer: false, tab: true });
    app.q<HTMLButtonElement>('tab', '[aria-label="New issue"]')!.click(); await app.flush(); await app.flush();
    assert.equal(val(app.q('tab', 'textarea.n-title')), 'Typed in the drawer');
  } finally { await app.close(); }
});

test('two instances: the shown one writes; the other, shown again, takes the newer text', async (context) => {
  const app = await mount(context, { tab: true, tabVisible: true, drawerVisible: false });
  try {
    await app.openCard('tab');
    await app.type(app.q('tab', '.d-title-input'), 'From the tab');
    await app.set({ drawerVisible: true, tabVisible: false });
    await app.openCard('drawer');
    assert.equal(val(app.q('drawer', '.d-title-input')), 'From the tab', 'the drawer opens the same issue with the tab\'s text');
    await app.type(app.q('drawer', '.d-title-input'), 'From the drawer');
    await app.set({ drawerVisible: false, tabVisible: true });
    assert.equal(val(app.q('tab', '.d-title-input')), 'From the drawer', 'the tab, shown again, takes the newer text');
  } finally { await app.close(); }
});

// The clears matter where the instance that saved, posted or created is GONE when it settles (the
// drawer dropped meanwhile): a live, shown instance also writes its own clean state.
const gate = () => { let release: () => void = () => {}; const p = new Promise<void>((r) => { release = r; }); return { p, release: () => release() }; };

test('a Save that settles after the drawer was dropped clears the kept edit', async (context) => {
  const g = gate();
  const app = await mount(context, {}, { save: g.p });
  try {
    await app.openCard('drawer');
    await app.type(app.q('drawer', '.d-title-input'), 'Saved title');
    app.q<HTMLButtonElement>('drawer', '.detail .icon-btn.go')!.click(); await app.flush();
    await app.set({ drawer: false });
    g.release(); await app.flush();
    await app.set({ drawer: true });
    await app.openCard('drawer');
    assert.equal(val(app.q('drawer', '.d-title-input')), 'Saved title', 'the server\'s text');
    assert.equal(app.guard()?.dirty(), false, 'nothing unsaved is left');
  } finally { g.release(); await app.close(); }
});

test('a note posted, and an issue created, that settle after the drawer was dropped clear their kept copies', async (context) => {
  const n = gate(), c = gate();
  const app = await mount(context, {}, { note: n.p, create: c.p });
  try {
    await app.openCard('drawer');
    await app.type(app.q('drawer', 'textarea.note-input'), 'Posted note');
    app.q<HTMLTextAreaElement>('drawer', 'textarea.note-input')!.dispatchEvent(new app.window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await app.flush();
    await app.set({ drawer: false }); n.release(); await app.flush(); await app.set({ drawer: true });
    await app.openCard('drawer');
    assert.equal(val(app.q('drawer', 'textarea.note-input')), '', 'the posted note does not come back');
    app.q<HTMLButtonElement>('drawer', '.detail .icon-btn:first-child, [aria-label="Back"]')?.click(); await app.flush();
    await app.openNew(1);
    await app.type(app.q('drawer', 'textarea.n-title'), 'Created');
    app.q<HTMLButtonElement>('drawer', '.detail .icon-btn.go')!.click(); await app.flush();
    await app.set({ drawer: false }); c.release(); await app.flush(); await app.set({ drawer: true }); await app.openNew(2);
    assert.equal(val(app.q('drawer', 'textarea.n-title')), '', 'the created issue does not come back as a draft');
  } finally { n.release(); c.release(); await app.close(); }
});

// Leader's condition 1 (note 4): composes with #147's close guard. An explicit close ASKS; Discard
// clears the kept copy too; only an involuntary unmount keeps silently.
test('an explicit close of the drawer asks: Keep keeps, Discard clears the kept copy', async (context) => {
  const app = await mount(context);
  try {
    await app.openNew();
    await app.type(app.q('drawer', 'textarea.n-title'), 'Unsaved');
    let closed = 0;
    app.guard()!.ask(() => { closed++; }); await app.flush();
    assert.ok(dialog(app), 'the close asks');
    confirmBtn(app, false).click(); await app.flush();
    assert.equal(closed, 0, 'Keep editing keeps the drawer');
    app.guard()!.ask(() => { closed++; void app.setProps({ drawer: false }); }); await app.flush();
    confirmBtn(app, true).click(); await app.flush();
    assert.equal(closed, 1, 'Discard closes the drawer');
    await app.set({ drawer: true });
    await app.openNew(2);
    assert.equal(val(app.q('drawer', 'textarea.n-title')), '', 'the discarded text does not come back');
  } finally { await app.close(); }
});

// Leader's condition 2 (note 4): the server's text of a parked issue changed. #11's rule applies, not
// a new behaviour: a field the person did not touch follows the server; a touched one keeps the text.
test('a parked edit whose issue changed on the server comes back on the server\'s text, #11\'s three-way rebase', async (context) => {
  const app = await mount(context);
  try {
    await app.openCard('drawer');
    await app.type(app.q('drawer', '.d-title-input'), 'My title');
    await app.set({ drawer: false });
    Object.assign(app.issues[0]!, { title: 'Server title', body: 'Server body', updated_at: app.issues[0]!.updated_at + 1 }); // a newer server version
    await app.set({ drawer: true });
    assert.equal(val(app.q('drawer', '.d-title-input')), 'My title', 'the touched title keeps the person\'s text');
    assert.equal(val(app.q('drawer', '.d-body-edit')), 'Server body', 'the untouched body follows the server');
  } finally { await app.close(); }
});

// Ruling 20 (it replaces ruling 4's Q1): an upload is the store's job, so a drawer unmount does not
// cut it; it finishes into the record and the editor shown next has the image and its token.
test('an image still uploading when the drawer is dropped finishes into the record', async (context) => {
  const g = gate();
  const app = await mount(context, {}, { upload: g.p });
  try {
    await app.openNew();
    const body = app.q<HTMLTextAreaElement>('drawer', '.d-body-edit.fill')!;
    await app.type(body, 'Typed');
    await app.paste(body);
    await app.set({ drawer: false });
    g.release(); await app.flush();
    await app.set({ drawer: true });
    assert.equal(val(app.q('drawer', '.d-body-edit.fill')), 'Typed [img:1]', 'the token, written when the job finished');
    assert.ok(app.q('drawer', '.pend-thumb img'), 'and its image');
  } finally { g.release(); await app.close(); }
});

test('a delete closes the editor and its record goes', async (context) => {
  const app = await mount(context);
  try {
    await app.openCard('drawer');
    await app.type(app.q('drawer', '.d-title-input'), 'Edited, then deleted');
    app.q<HTMLButtonElement>('drawer', '[aria-label="Delete issue"]')!.click(); await app.flush();
    confirmBtn(app, true).click(); await app.flush();
    assert.equal(app.q('drawer', '.d-title-input'), null, 'the editor closed');
    await app.dropDrawer();
    assert.equal(app.q('drawer', '.d-title-input'), null, 'and nothing comes back on a remount');
  } finally { await app.close(); }
});

// Ruling 21: a delete in one instance closes a MOUNTED twin's editor of that issue in the same tick.
test('a delete in one instance closes the mounted twin\'s editor of that issue', async (context) => {
  const app = await mount(context, { tab: true });
  try {
    await app.openCard('tab');
    await app.openCard('drawer');
    await app.type(app.q('drawer', '.d-title-input'), 'Shared edit');
    assert.equal(val(app.q('tab', '.d-title-input')), 'Shared edit', 'one record: the tab shows the drawer\'s typing');
    app.q<HTMLButtonElement>('drawer', '[aria-label="Delete issue"]')!.click(); await app.flush();
    confirmBtn(app, true).click(); await app.flush();
    assert.equal(app.q('tab', '.d-title-input'), null, 'the tab\'s editor of the deleted issue closed');
  } finally { await app.close(); }
});

// Ruling 20: the base moves only forward, by the server's updated_at. A read of the issue begun
// before a Save in the OTHER instance, answered after it, does not undo the saved base or the draft.
test('a read begun before a Save in the twin, answered after it, does not undo the saved text', async (context) => {
  const g = gate();
  let holdNext = false;
  const app = await mount(context, { tab: true }, { read: () => (holdNext ? (holdNext = false, g.p) : undefined) });
  try {
    await app.openCard('tab');
    await app.openCard('drawer');
    // The tab asks again (an open of the same issue after a remount): its read is held in transit.
    holdNext = true;
    await app.set({ tab: false }); await app.set({ tab: true });
    await app.openCard('tab');
    assert.equal(holdNext, false, 'control: the tab\'s read is the held one');
    await app.type(app.q('drawer', '.d-title-input'), 'Saved in the drawer');
    app.q<HTMLButtonElement>('drawer', '.detail .icon-btn.go')!.click(); await app.flush();
    assert.equal(app.calls.saves.at(-1)?.title, 'Saved in the drawer');
    g.release(); await app.flush();
    // The tab's editor, opened by the held read, shows the ONE record: no newer read since.
    assert.equal(val(app.q('tab', '.d-title-input')), 'Saved in the drawer', 'the stale answer did not move the base (or the draft) back');
  } finally { g.release(); await app.close(); }
});
