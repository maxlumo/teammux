// Board #148, the review's P2-R1 (reviewer note 51; leader's second bounded fix): the base of an
// issue's working copy moves FORWARD ONLY, by the server's time, for every way it moves. A Save's
// answer carries the `updated_at` it wrote; a LATE answer of an older Save (its sender unmounted
// meanwhile, a twin saving newer text) must not move the shared base back. Server time orders,
// never the client's send order (ruling 20).
import test from 'node:test';
import assert from 'node:assert/strict';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';
import { uploadChannel } from '../test/upload-channel.ts';

const pair = compileMount(new URL('./BoardPair.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type Issue = { id: number; title: string; body: string; status: string; assignee: string; editable: boolean; created_at: number; updated_at: number; notes: unknown[] };
const gate = () => { let release: () => void = () => {}; let fail: (e: Error) => void = () => {}; const p = new Promise<void>((r, j) => { release = r; fail = j; }); return { p, release: () => release(), fail: (e: Error) => fail(e) }; };

/** `saves[n]` holds the n-th Save's ANSWER (the server commits at the call, with the next second,
 * and answers when its gate opens); `stamp: false` is a server that answers no `updated_at`. */
async function mount(context: TestContext, saves: Array<ReturnType<typeof gate> | undefined>, { stamp = true } = {}) {
  const issues: Issue[] = [{ id: 1, title: 'Keep this issue', body: 'Body', status: 'todo', assignee: '', editable: true, created_at: 100, updated_at: 100, notes: [] }];
  const calls = { saves: [] as any[] };
  const ch = uploadChannel(() => undefined);
  const app = await (await pair).mount(context, {
    props: { tab: true, drawer: true, tabVisible: true, drawerVisible: true, createRequest: null },
    setup(window) { window.Element.prototype.getAnimations = () => []; (window as any).fetch = ch.fetch; },
    modules: [{
      getCaps: () => ['board_dispatch'], onCaps: () => undefined,
      projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'Fixture', path: '/work/fixture' }, live: true }] }),
      hubRooms: async () => ({ rooms: {} }),
      boardCounts: async () => ({ counts: { fixture: { todo: 1, doing: 0, review: 0, done: 0, total: 1 } } }),
      hubAgents: async () => ({ agents: [] }),
      boardList: async () => ({ issues }),
      boardGet: async (_s: string, id: number) => ({ ...issues.find((i) => i.id === id)! }),
      boardSave: async (_s: string, patch: any) => {
        const n = calls.saves.push(patch) - 1;
        const i = issues.find((x) => x.id === patch.id)!;
        const { id: _id, dispatch: _d, ...fields } = patch;
        Object.assign(i, fields, { updated_at: i.updated_at + 1 });
        const at = i.updated_at;
        await saves[n]?.p;
        return stamp ? { ok: true, id: patch.id, updated_at: at } : { ok: true, id: patch.id };
      },
      boardNote: async () => ({}),
      boardDelete: async () => ({}),
      fsMkdir: async () => ({}),
      ...ch.rpc,
    }],
  });
  const flush = async () => { for (let i = 0; i < 12; i++) await app.flush(); };
  await flush();
  const q = <E extends Element>(host: 'tab' | 'drawer', sel: string) => app.document.querySelector<E>(`.${host}-host ${sel}`);
  const type = async (host: 'tab' | 'drawer', v: string) => {
    const el = q<HTMLInputElement>(host, '.d-title-input');
    assert.ok(el, `${host}: the title field is on screen`);
    el.value = v; el.dispatchEvent(new app.window.Event('input', { bubbles: true })); await flush();
  };
  const save = async (host: 'tab' | 'drawer') => { q<HTMLButtonElement>(host, '.detail .icon-btn.go')!.click(); await flush(); };
  const set = async (p: Record<string, unknown>) => { await app.setProps(p); await flush(); };
  const openCard = async (host: 'tab' | 'drawer') => { q<HTMLButtonElement>(host, '.card')!.click(); await flush(); };
  /** What the host's editor shows: a successful Save goes back to the list, so the card is opened
   * again (a real read of the issue, as the person would make it). */
  const title = async (host: 'tab' | 'drawer') => {
    if (!q(host, '.d-title-input')) await openCard(host);
    return q<HTMLInputElement>(host, '.d-title-input')?.value;
  };
  /** Does the host's open editor hold unsaved work? Back asks only then (Keep answers it). */
  const unsaved = async (host: 'tab' | 'drawer') => {
    if (!q(host, '.d-title-input')) await openCard(host);
    q<HTMLButtonElement>(host, '[aria-label="Back"]')!.click(); await flush();
    const asked = app.document.querySelector('[role=alertdialog]');
    if (asked) { app.document.querySelector<HTMLButtonElement>('[role=alertdialog] .dlg-actions button:first-child')!.click(); await flush(); }
    return !!asked;
  };
  return { ...app, issues, calls, flush, q, type, save, set, openCard, title, unsaved };
}

/** The drawer saves "Older" (held), the drawer is dropped, the tab saves "Newer" (its own gate). */
async function overlap(app: Awaited<ReturnType<typeof mount>>) {
  await app.openCard('drawer');
  await app.type('drawer', 'Older');
  await app.save('drawer');
  await app.set({ drawer: false });
  await app.openCard('tab');
  await app.type('tab', 'Newer');
  await app.save('tab');
  assert.deepEqual(app.calls.saves.map((p) => p.title), ['Older', 'Newer'], 'two saves were sent, in that order');
  assert.equal(app.issues[0]!.title, 'Newer', 'the server holds the newer text');
}

test('the OLDER Save answered LAST (its sender unmounted): the base stays on the newer, nothing reads unsaved', async (context) => {
  const older = gate(), newer = gate();
  const app = await mount(context, [older, newer]);
  try {
    await overlap(app);
    newer.release(); await app.flush();
    assert.equal(await app.title('tab'), 'Newer');
    older.release(); await app.flush();
    assert.equal(await app.title('tab'), 'Newer', 'the late answer of the older Save did not move the base back');
    assert.equal(await app.unsaved('tab'), false, 'and nothing reads unsaved');
  } finally { older.release(); newer.release(); await app.close(); }
});

test('the other order: the older answer first, then the newer: the base ends on the newer', async (context) => {
  const older = gate(), newer = gate();
  const app = await mount(context, [older, newer]);
  try {
    await overlap(app);
    older.release(); await app.flush();
    newer.release(); await app.flush();
    assert.equal(await app.title('tab'), 'Newer');
    assert.equal(await app.unsaved('tab'), false);
  } finally { older.release(); newer.release(); await app.close(); }
});

test('newer UNSAVED text in the field stays, still unsaved against the newer base', async (context) => {
  const older = gate(), newer = gate();
  const app = await mount(context, [older, newer]);
  try {
    await overlap(app);
    newer.release(); await app.flush();
    assert.equal(await app.title('tab'), 'Newer');
    await app.type('tab', 'Typed after the save');
    older.release(); await app.flush();
    assert.equal(await app.title('tab'), 'Typed after the save', 'the person\'s text is kept');
    assert.equal(await app.unsaved('tab'), true, 'still unsaved');
    // Against which base: a confirmed Discard returns to it.
    app.q<HTMLButtonElement>('tab', '[aria-label="Back"]')!.click(); await app.flush();
    app.document.querySelector<HTMLButtonElement>('[role=alertdialog] .dlg-actions button:last-child')!.click(); await app.flush();
    await app.openCard('tab');
    assert.equal(await app.title('tab'), 'Newer', 'the base is the newer save, not the older one');
  } finally { older.release(); newer.release(); await app.close(); }
});

test('the older Save FAILING instead moves nothing', async (context) => {
  const older = gate(), newer = gate();
  const app = await mount(context, [older, newer]);
  try {
    await overlap(app);
    newer.release(); await app.flush();
    older.fail(new Error('database is locked')); await app.flush();
    assert.equal(await app.title('tab'), 'Newer');
    assert.equal(await app.unsaved('tab'), false);
  } finally { older.release(); newer.release(); await app.close(); }
});

test('a plain single Save still moves the base to what it saved, with or without the server\'s time', async (context) => {
  for (const stamp of [true, false]) {
    const app = await mount(context, [], { stamp });
    try {
      await app.openCard('tab');
      await app.type('tab', 'Saved once');
      await app.save('tab');
      assert.equal(await app.title('tab'), 'Saved once', `stamp ${stamp}`);
      assert.equal(await app.unsaved('tab'), false, `stamp ${stamp}: clean after the save`);
    } finally { await app.close(); }
  }
});
