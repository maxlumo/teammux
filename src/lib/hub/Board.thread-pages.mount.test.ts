import test from 'node:test';
import assert from 'node:assert/strict';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';

// Board #269 row 2 (ruling 269-4 as amended in note 59): the Board reads an issue's thread in pages and holds ONE
// run of note numbers. The real Board, mounted as App mounts it; a fake gateway that pages a thread of `count`
// notes, PAGE notes a page, and answers either at once or when a test releases it.
const compiled = compileMount(new URL('./Board.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function flush(app: App) { for (let i = 0; i < 10; i++) await app.flush(); }

const PAGE = 3;
const note = (n: number) => ({ n, author: 'dev', body: `note ${n}`, at: n });
const range = (from: number, to: number) => Array.from({ length: Math.max(0, to - from + 1) }, (_, i) => from + i);
type Ask = { id: number; before?: number; view?: boolean; answer: (over?: Record<string, unknown>) => void; fail: (msg: string) => void };

function gateway() {
  const threads: Record<number, number> = { 1: 10, 2: 4 };
  const asks: Ask[] = [];
  const lists: { n: number; fail: string; gate: Promise<void> | null } = { n: 0, fail: '', gate: null };
  let hold = false;
  const head = (id: number) => ({ id, title: `issue ${id}`, body: `body ${id}`, status: 'todo', assignee: '', editable: true, created_by: 'human', created_at: 1, updated_at: 1, agreement: null as unknown });
  const answerFor = (id: number, page?: { before?: number }) => {
    const count = threads[id]!;
    if (!page) return { ...head(id), notes: range(1, count).map(note) };
    if (page.before) return { notes: range(Math.max(1, page.before - PAGE), page.before - 1).map(note) };
    return { ...head(id), notes: range(Math.max(1, count - PAGE + 1), count).map(note) };
  };
  const boardGet = (_s: string, id: number, page?: { before?: number }) => new Promise((ok, no) => {
    const answer = answerFor(id, page);
    const ask: Ask = { id, before: page?.before, view: !!page, answer: (over = {}) => ok({ ...answer, ...over }), fail: (msg) => no(new Error(msg)) };
    asks.push(ask);
    if (!hold) ask.answer();
  });
  const boardNote = async (_s: string, id: number) => { threads[id]! += 1; return {}; };
  return { threads, asks, lists, boardGet, boardNote, saveHold: null as Promise<void> | null, saveOk: false, holdOn: (on: boolean) => { hold = on; }, head };
}

async function mount(context: TestContext, gw: ReturnType<typeof gateway>, id = 1) {
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true, issueRequest: { session: 'fixture', id, n: 1 } },
    setup: (w: any) => { w.Element.prototype.getAnimations = () => []; },
    modules: [{
      getCaps: () => ['board_dispatch'], onCaps: () => undefined,
      projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'Fixture', path: '/w' }, live: true }] }),
      hubRooms: async () => ({ rooms: {} }),
      boardCounts: async () => ({ counts: { fixture: { todo: 2, doing: 0, review: 0, done: 0, total: 2 } } }),
      hubAgents: async () => ({ agents: [] }),
      boardList: async () => { gw.lists.n++; if (gw.lists.gate) await gw.lists.gate; if (gw.lists.fail) throw new Error(gw.lists.fail); return { issues: [{ ...gw.head(1), notes: 0 }, { ...gw.head(2), notes: 0 }] }; },
      boardGet: gw.boardGet, boardNote: gw.boardNote, boardSave: async (_s: string, patch: { id: number }) => { if (gw.saveHold) await gw.saveHold; if (gw.saveOk) return { id: patch.id, updated_at: 2 }; throw new Error('SAVE FAILED'); },
    }],
  });
  await flush(app);
  return app;
}

const run = (app: App) => [...app.document.querySelectorAll('.notes .note .n-text')].map((el) => Number(el.textContent!.replace('note ', '')));
const control = (app: App) => app.document.querySelector('.notes .older-hint')?.textContent ?? null;
const pressEarlier = async (app: App) => { app.document.querySelector<HTMLElement>('.notes .older-more')!.click(); await flush(app); };
const refetch = async (app: App) => { await app.setProps({ visible: false }); await flush(app); await app.setProps({ visible: true }); await flush(app); };
const error = (app: App) => app.document.querySelector('.err')?.textContent ?? '';
/** A refetch with the Board eligible throughout: a note posted through the composer (the thread grows by one) and the
 * refetch that follows it; with the gateway held, the caller answers the refetch. */
const postNote = async (app: App) => {
  const box = app.document.querySelector<HTMLTextAreaElement>('.note-input')!;
  box.value = 'posted'; box.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  app.document.querySelector<HTMLButtonElement>('.note-add .icon-btn.go')!.click(); await flush(app);
};
const openActs = async (app: App, n: number) => {
  const el = [...app.document.querySelectorAll('.notes .note')].find((x) => x.querySelector('.n-text')!.textContent === `note ${n}`)!;
  el.querySelector<HTMLElement>('.n-at')!.click(); await flush(app);
};
const actsOn = (app: App) => app.document.querySelector('.notes .m-acts')?.closest('.note')?.querySelector('.n-text')?.textContent ?? null;

test('#269 row 2: an open reads the newest page, and the control walks to note 1 with every number once, in order', async (context) => {
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    assert.deepEqual(run(app), [8, 9, 10], 'the newest page');
    assert.deepEqual(gw.asks.map((a) => [a.view, a.before]), [[true, undefined]], 'the open asks for pages');
    assert.equal(control(app), 'Load earlier notes');
    while (app.document.querySelector('.notes .older-more')) await pressEarlier(app);
    assert.deepEqual(run(app), range(1, 10), 'the whole thread, each number once');
    assert.deepEqual(gw.asks.slice(1).map((a) => a.before), [8, 5, 2], 'each read asks below the lowest number held');
    assert.equal(control(app), null, 'note 1 is held: no control');
  } finally { await app.close(); }
});

test('#269 row 2: a refetch that touches the run is merged, and the next press lands below its lowest number', async (context) => {
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    await pressEarlier(app);
    assert.deepEqual(run(app), range(5, 10), 'control: an earlier page is held');
    gw.threads[1] = 11;
    await postNote(app);
    assert.deepEqual(run(app), range(5, 12), 'merged: the earlier notes stay, the new ones join');
    await pressEarlier(app);
    assert.equal(gw.asks.at(-1)!.before, 5, 'the next read asks below 5');
    assert.deepEqual(run(app), range(2, 12), 'and its notes land');
  } finally { await app.close(); }
});

test('#269 row 2: away and back, then a press: the earlier notes land (ruling 269-6 (1) (a))', async (context) => {
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    await refetch(app);
    assert.deepEqual(run(app), [8, 9, 10], 'control: shown again');
    await pressEarlier(app);
    assert.deepEqual(run(app), range(5, 10), 'the press after the edge lands');
    assert.equal(error(app), '');
  } finally { await app.close(); }
});

test('#269 row 2: a press, then away and back before its answer: dropped, silently (ruling 269-6 (1) (b))', async (context) => {
  // Mutant: the press's token check removed (owns(ctx) and the shown issue only): the pre-edge answer lands.
  for (const outcome of ['answer', 'fail'] as const) {
    const gw = gateway();
    const app = await mount(context, gw);
    try {
      gw.holdOn(true);
      await pressEarlier(app);
      const older = gw.asks.at(-1)!;
      await app.setProps({ visible: false }); await flush(app);
      await app.setProps({ visible: true }); await flush(app);
      gw.asks.at(-1)!.answer(); await flush(app);
      if (outcome === 'answer') older.answer(); else older.fail('LATE');
      await flush(app);
      assert.deepEqual(run(app), [8, 9, 10], `the pre-edge ${outcome} adds nothing`);
      assert.equal(error(app), '', `and says nothing (${outcome})`);
    } finally { await app.close(); }
  }
});
test('#269 row 2: a refetch wholly above the run replaces it; two refetches answered in reverse order keep the later one', async (context) => {
  // Mutant: the direction check removed from withNewest (any page that does not touch replaces): the run goes
  // back to 10..12 and the newest notes vanish.
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    // One show-again refetch and one after a posted note, under ONE ownership token (no second hide), so the
    // drop below is the direction check's (validator-2, note 96).
    gw.holdOn(true);
    gw.threads[1] = 12;
    await refetch(app);
    const early = gw.asks.at(-1)!;
    gw.threads[1] = 19;
    await postNote(app);
    const late = gw.asks.at(-1)!;
    assert.notEqual(early, late, 'control: two refetches are in flight');
    late.answer(); await flush(app);
    assert.deepEqual(run(app), [18, 19, 20], 'forward: the run is the newest page');
    assert.equal(control(app), 'Load earlier notes', 'and the earlier notes are reached by the control');
    early.answer(); await flush(app);
    assert.deepEqual(run(app), [18, 19, 20], 'the earlier answer lies wholly below: stale, dropped');
    assert.equal(error(app), '', 'silently');
  } finally { await app.close(); }
});

test('#269 row 2: an earlier read in flight across a replace is dropped by the run rule, silently; the control is idle again', async (context) => {
  // The Board stays eligible throughout (ruling 269-6 (1) (c)): the replace comes from a posted note's refetch, so
  // the drop is the run rule's (withEarlier null), not the token's.
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    gw.holdOn(true);
    await pressEarlier(app);
    const older = gw.asks.at(-1)!;
    assert.equal(control(app), 'Loading earlier notes…', 'control: the read is running');
    gw.threads[1] = 19;
    await postNote(app);
    gw.asks.at(-1)!.answer(); await flush(app);
    assert.deepEqual(run(app), [18, 19, 20], 'control: the run moved, with no hide');
    older.answer(); await flush(app);
    assert.deepEqual(run(app), [18, 19, 20], 'nothing added');
    assert.equal(error(app), '', 'no error: it did not fail');
    assert.equal(control(app), 'Load earlier notes', 'the control is back at its idle label');
    gw.holdOn(false);
    await pressEarlier(app);
    assert.equal(gw.asks.at(-1)!.before, 18, 'a second press asks from the new run');
    assert.deepEqual(run(app), range(15, 20), 'and lands');
  } finally { await app.close(); }
});
test('#269 row 2: an earlier read in flight across a reopen of the same issue, or another issue, writes nothing', async (context) => {
  // Mutant: the press's token check removed: the reopen's run takes 5..7 from the old read.
  for (const target of [1, 2]) for (const outcome of ['answer', 'fail'] as const) {
    const gw = gateway();
    const app = await mount(context, gw);
    try {
      gw.holdOn(true);
      await pressEarlier(app);
      const older = gw.asks.at(-1)!;
      await app.setProps({ issueRequest: { session: 'fixture', id: target, n: 2 } }); await flush(app);
      gw.asks.at(-1)!.answer(); await flush(app);
      const opened = target === 1 ? [8, 9, 10] : [2, 3, 4];
      assert.deepEqual(run(app), opened, `control: #${target} is open again`);
      if (outcome === 'answer') older.answer(); else older.fail('LATE');
      await flush(app);
      assert.deepEqual(run(app), opened, `the old open's ${outcome} adds nothing to #${target}`);
      assert.equal(error(app), '', `and says nothing (${outcome})`);
    } finally { await app.close(); }
  }
});

test('#269 row 2: a press while another issue\u2019s open is in flight never cancels it, and writes nothing once that issue is shown', async (context) => {
  // Ruling 269-6 (1) as precised in notes 75 and 77. Mutants: the press minting a token (begin) cancels #2's open;
  // the shown-issue check removed writes #1's notes into #2.
  for (const first of ['earlier', 'open', 'together'] as const) {
    const gw = gateway();
    const app = await mount(context, gw);
    try {
      gw.holdOn(true);
      await app.setProps({ issueRequest: { session: 'fixture', id: 2, n: 2 } }); await flush(app);
      const open2 = gw.asks.at(-1)!;
      await pressEarlier(app);
      const older = gw.asks.at(-1)!;
      assert.equal(older.id, 1, 'control: the press is on #1, #2 still pending');
      if (first === 'earlier') {
        older.answer(); await flush(app);
        assert.deepEqual(run(app), range(5, 10), 'answered while #1 is shown: it lands on #1');
        open2.answer(); await flush(app);
      } else if (first === 'open') {
        open2.answer(); await flush(app);
        older.answer(); await flush(app);
      } else {
        // In one tick: #2 is installed before the effect that bumps the operation's generation has run.
        open2.answer(); older.answer(); await flush(app);
      }
      assert.match(app.document.querySelector<HTMLInputElement>('.d-title-input')!.value, /issue 2/u, '#2 opened: its open was not cancelled');
      assert.deepEqual(run(app), [2, 3, 4], "#2's thread holds none of #1's notes");
    } finally { await app.close(); }
  }
});

test('#269 row 2: an action row closes when its note leaves the run, stays across a prepend, and a note loaded again comes back closed', async (context) => {
  // Ruling 269-6 (2). Mutant: actsHeld always true (the action state kept by number across a replace).
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    await openActs(app, 9);
    assert.equal(actsOn(app), 'note 9', 'control: the action row is open');
    await pressEarlier(app);
    assert.equal(actsOn(app), 'note 9', 'a prepend keeps it: the note is held');
    gw.threads[1] = 19;
    await postNote(app);
    assert.deepEqual(run(app), [18, 19, 20], 'control: replaced with the Board shown');
    while (!run(app).includes(9)) await pressEarlier(app);
    assert.equal(actsOn(app), null, 'note 9 is back and its actions are closed');
  } finally { await app.close(); }
});
test('#269 row 2: a failed earlier read says its error and leaves the run as it was', async (context) => {
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    gw.holdOn(true);
    await pressEarlier(app);
    gw.asks.at(-1)!.fail('READ FAILED'); await flush(app);
    assert.match(error(app), /READ FAILED/u);
    assert.deepEqual(run(app), [8, 9, 10]);
    assert.equal(control(app), 'Load earlier notes', 'the person may press again');
  } finally { await app.close(); }
});

test('#269 row 2: a notes read never changes a head field, the draft or the composer', async (context) => {
  // Mutant: the head written from a notes answer (sel = threadOf(page, sel.notes)): the title and body are gone.
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    const title = app.document.querySelector<HTMLInputElement>('.d-title-input')!;
    title.value = 'MY DRAFT'; title.dispatchEvent(new app.window.Event('input', { bubbles: true }));
    const composer = app.document.querySelector<HTMLTextAreaElement>('.note-input')!;
    composer.value = 'my reply'; composer.dispatchEvent(new app.window.Event('input', { bubbles: true }));
    await flush(app);
    const body = app.document.querySelector<HTMLTextAreaElement>('.d-body-edit')!.value;
    await pressEarlier(app);
    assert.deepEqual(run(app), range(5, 10), 'control: the notes landed');
    assert.equal(app.document.querySelector<HTMLInputElement>('.d-title-input')!.value, 'MY DRAFT');
    assert.equal(app.document.querySelector<HTMLTextAreaElement>('.d-body-edit')!.value, body);
    assert.equal(body, 'body 1', 'control: the head is shown');
    assert.equal(app.document.querySelector<HTMLTextAreaElement>('.note-input')!.value, 'my reply');
  } finally { await app.close(); }
});

test('#269 row 2: the current agreement named by the head is shown before its note is in the run', async (context) => {
  const gw = gateway();
  const agreement = { n: 2, author: 'lead', body: 'THE AGREEMENT', at: 2 };
  const get = gw.boardGet;
  gw.boardGet = (s, id, page) => get(s, id, page).then((a: any) => (a.title ? { ...a, agreement } : a));
  const app = await mount(context, gw);
  try {
    assert.ok(!run(app).includes(2), 'control: note 2 is not held');
    assert.match(app.document.querySelector('.detail')!.textContent!, /THE AGREEMENT/u, 'the head carries it');
  } finally { await app.close(); }
});

test('#269 row 2: an older gateway answers the whole thread, without numbers, and the Board shows it as before', async (context) => {
  const gw = gateway();
  gw.boardGet = async (_s, id) => ({ ...gw.head(id), notes: range(1, 4).map((n) => ({ author: 'dev', body: `note ${n}`, at: n })) });
  const app = await mount(context, gw);
  try {
    assert.deepEqual(run(app), [1, 2, 3, 4]);
    assert.equal(control(app), null, 'the run starts at 1: no control');
  } finally { await app.close(); }
});

test('#269 row 2: a refetch writes only into the issue it was asked for, under the ownership of its ask (validator-2, note 90)', async (context) => {
  // Ruling 269-7 (1). Red on c542369c (its guard was owns(ctx) alone; validator-2's run 20261215T060848Z-525303cd).
  // Mutants of `shows`: the token check removed (the reopen takes the retired refetch's notes, head or error; and in
  // 'together' #2's open retires #1's token first, so that order is the token's); the shown-issue check removed: the
  // 'same-token' order, where #1's refetch begins AFTER #2's open began (one token), #2 then installed in the tick #1's
  // answer lands (validator-2, note 105). The reopen orders hold the list read a retired refetch may start (ruling
  // 269-8): the retired read's own error is not written (mutant: its failure guard back to owns(ctx)); the list's
  // own failure is shown as the list's.
  for (const order of ['together', 'same-token', 'reopen', 'reopen-fail'] as const) {
    const gw = gateway();
    const app = await mount(context, gw);
    try {
      gw.holdOn(true);
      gw.threads[1] = 12;
      if (order === 'same-token') {
        await app.setProps({ issueRequest: { session: 'fixture', id: 2, n: 2 } }); await flush(app);
        const open = gw.asks.at(-1)!;
        await postNote(app);
        const stale = gw.asks.at(-1)!;
        assert.deepEqual([open.id, stale.id], [2, 1], 'control: #2 opening, then #1\u2019s refetch after a note, one token');
        open.answer(); stale.answer(); await flush(app);
        assert.match(app.document.querySelector<HTMLInputElement>('.d-title-input')!.value, /issue 2/u, "#2's head stays");
        assert.deepEqual(run(app), [2, 3, 4], "#2's thread holds none of #1's notes");
        assert.equal(error(app), '');
        continue;
      }
      await refetch(app);
      const stale = gw.asks.at(-1)!;
      assert.equal(stale.id, 1, 'control: #1\u2019s shown-again refetch is in flight');
      if (order !== 'together') gw.threads[1] = 14;
      await app.setProps({ issueRequest: { session: 'fixture', id: order === 'together' ? 2 : 1, n: 2 } }); await flush(app);
      const open = gw.asks.at(-1)!;
      if (order === 'together') {
        // #2 is installed in the tick #1's refetch answers, before the effect that bumps the generation runs.
        open.answer(); stale.answer(); await flush(app);
        assert.match(app.document.querySelector<HTMLInputElement>('.d-title-input')!.value, /issue 2/u, "#2's head stays");
        assert.deepEqual(run(app), [2, 3, 4], "#2's thread holds none of #1's notes");
      } else {
        open.answer(); await flush(app);
        assert.deepEqual(run(app), [12, 13, 14], 'control: the reopen shows the newest page');
        // The list read the retired refetch may start (ruling 269-8 (1)) is HELD, so nothing clears the error line
        // before it is read: the retired read's own error would be seen (mutant: its failure guard back to owns(ctx)).
        const lists = gw.lists.n;
        let releaseList!: () => void;
        gw.lists.gate = new Promise((r) => { releaseList = r; });
        gw.lists.fail = 'LIST FAILED';
        if (order === 'reopen') stale.answer({ created_by: 'stalewriter' }); else stale.fail('STALE');
        await flush(app);
        assert.equal(error(app), '', `the retired refetch's own ${order === 'reopen' ? 'answer' : 'failure'} writes no error`);
        // Ruling 269-8 (1), the ruled outcome: a retired refetch that FAILED goes on to its last line and starts ONE list
        // read, the project's own (a retired answer returns before it: none); when THAT read fails, its error is the
        // list's, in the page's one error line, as on main whenever the list fails.
        assert.equal(gw.lists.n - lists, order === 'reopen' ? 0 : 1, 'list reads started by the retired refetch');
        releaseList(); await flush(app);
        if (order === 'reopen-fail') assert.match(error(app), /LIST FAILED/u, "the list's own failure, in its own name");
        else assert.equal(error(app), '');
        assert.deepEqual(run(app), [12, 13, 14], `the retired refetch's ${order === 'reopen' ? 'answer' : 'failure'} adds nothing to the reopen`);
        // The head as the issue shows it (the opener's name); the draft's rebase runs before the guard by #148's rule.
        assert.ok(!app.document.querySelector('.detail')!.textContent!.includes('stalewriter'), 'nor its head');
      }
      if (order === 'together') assert.equal(error(app), '');
    } finally { await app.close(); }
  }
});

test('#269 row 2: an eligibility edge with the Board still shown drops the refetch in flight and reads again (note 98)', async (context) => {
  // Mutant: the re-read on return watching visible alone: nothing reads again and the posted note is not shown.
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    gw.holdOn(true);
    gw.threads[1] = 10;
    await postNote(app);
    const inFlight = gw.asks.at(-1)!;
    await app.setScope({ eligible: false }); await app.setScope({ eligible: true }); await flush(app);
    const again = gw.asks.at(-1)!;
    assert.notEqual(again, inFlight, 'a new read started when eligibility rose');
    inFlight.answer({ created_by: 'stalewriter' }); await flush(app);
    assert.ok(!app.document.querySelector('.detail')!.textContent!.includes('stalewriter'), 'the read retired by the edge writes nothing');
    again.answer(); await flush(app);
    assert.deepEqual(run(app), range(8, 11), 'the new read lands: the posted note 11 is shown');
  } finally { await app.close(); }
});

const editSave = async (app: App) => {
  const input = app.document.querySelector<HTMLInputElement>('.d-title-input')!;
  input.value = 'edited'; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await flush(app);
  app.document.querySelector<HTMLElement>('.detail [aria-label="Save"]')!.click(); await flush(app);
};

for (const first of ['older', 'later', 'success'] as const) {
  test(`#307 (note 24): an earlier-notes press older than a save, order '${first}': the later act's error stands, else the older's is said`, async (context) => {
    // Mutants, each measured on the committed tree: 'later' is red with the comparison removed (any failure writes);
    // 'older' and 'success' are red with only the latest-started allowed to write (seq === latest).
    const gw = gateway();
    const app = await mount(context, gw);
    try {
      gw.holdOn(true);
      await pressEarlier(app);
      const older = gw.asks.at(-1)!;
      let releaseSave!: () => void;
      gw.saveHold = new Promise((r) => { releaseSave = r; });
      if (first === 'success') {
        // A note draft keeps the detail open after a successful save (it refetches instead of closing).
        gw.saveOk = true;
        const box = app.document.querySelector<HTMLTextAreaElement>('.note-input')!;
        box.value = 'a reply'; box.dispatchEvent(new app.window.Event('input', { bubbles: true })); await flush(app);
      }
      await editSave(app);
      if (first === 'older') { older.fail('EARLIER FAILED'); await flush(app); assert.match(error(app), /EARLIER FAILED/u, 'the older fails first, no later error stands: it is said'); releaseSave(); }
      else if (first === 'later') { releaseSave(); await flush(app); older.fail('EARLIER FAILED'); }
      else { releaseSave(); await flush(app); gw.asks.at(-1)!.answer(); await flush(app); older.fail('EARLIER FAILED'); }
      await flush(app);
      if (first === 'success') assert.match(error(app), /EARLIER FAILED/u, 'the later act succeeded: the line was free, the older failure is said');
      else assert.match(error(app), /SAVE FAILED/u, 'the later-started act\u2019s error stands');
      assert.equal(control(app), 'Load earlier notes', 'the older press is idle again');
    } finally { await app.close(); }
  });
}

test("#307 (note 21 (3)): an earlier-notes press's start clears the previous act's error", async (context) => {
  // Mutant: errs.start() not clearing the act's error.
  const gw = gateway();
  const app = await mount(context, gw);
  try {
    await editSave(app);
    assert.match(error(app), /SAVE FAILED/u, 'control');
    gw.holdOn(true);
    await pressEarlier(app);
    assert.equal(error(app), '', 'gone at the press\u2019s start');
  } finally { await app.close(); }
});
