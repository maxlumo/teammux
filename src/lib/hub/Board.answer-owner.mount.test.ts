import test from 'node:test';
import assert from 'node:assert/strict';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';

// Board #307: an answer of issue #1's own act (a save) that settles in the tick issue #2 is installed must not write
// #2's view; and what the page's one error line does with a detail's error at the next list poll. The real Board,
// mounted as App mounts it; a fake gateway whose reads and writes answer when a row releases them.
const compiled = compileMount(new URL('./Board.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function flush(app: App) { for (let i = 0; i < 10; i++) await app.flush(); }

type Held = { answer: (v?: unknown) => void; fail: (m: string) => void };
function gateway() {
  const head = (id: number) => ({ id, title: `issue ${id}`, body: `body ${id}`, status: 'todo', assignee: '', editable: true, created_by: 'human', created_at: 1, updated_at: 1, agreement: null, notes: [] });
  const held: { gets: (Held & { id: number })[]; saves: Held[] } = { gets: [], saves: [] };
  let hold = false;
  const knobs: { getFail: string; listFail: string; lists: number; deletes: number; listGate: Promise<void> | null } = { getFail: '', listFail: '', lists: 0, deletes: 0, listGate: null };
  const deferred = <T>(value: () => T) => {
    let ok!: (v: unknown) => void, no!: (e: Error) => void;
    const p = new Promise((a, b) => { ok = a; no = b; });
    return { p, h: { answer: (v?: unknown) => ok(v ?? value()), fail: (m: string) => no(new Error(m)) } };
  };
  return {
    held, head, knobs, holdOn: (on: boolean) => { hold = on; },
    boardGet: (_s: string, id: number) => { const d = deferred(() => head(id)); held.gets.push({ ...d.h, id }); if (knobs.getFail) d.h.fail(knobs.getFail); else if (!hold) d.h.answer(); return d.p; },
    boardSave: (_s: string, patch: { id: number }) => { const d = deferred(() => ({ id: patch.id, updated_at: 2 })); held.saves.push(d.h); return d.p; },
  };
}
async function mount(context: TestContext, gw: ReturnType<typeof gateway>, polls: (() => void)[], first: number | null = 1, back?: { fn?: () => boolean }) {
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true, createRequest: null, issueRequest: first ? { session: 'fixture', id: first, n: 1 } : null, onGoBack: (fn: () => boolean) => { if (back) back.fn = fn; } },
    setup: (w: any) => {
      w.Element.prototype.getAnimations = () => [];
      // The row owns the list poll's clock: Board's one 8 s poll is captured, the others run.
      const real = w.setInterval.bind(w);
      w.setInterval = (fn: () => void, ms: number) => (ms === 8000 ? (polls.push(fn), -polls.length) : real(fn, ms));
    },
    modules: [{
      getCaps: () => ['board_dispatch'], onCaps: () => undefined,
      projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'Fixture', path: '/w' }, live: true }] }),
      hubRooms: async () => ({ rooms: {} }),
      boardCounts: async () => ({ counts: { fixture: { todo: 2, doing: 0, review: 0, done: 0, total: 2 } } }),
      hubAgents: async () => ({ agents: [] }),
      boardList: async () => { gw.knobs.lists++; if (gw.knobs.listGate) await gw.knobs.listGate; if (gw.knobs.listFail) throw new Error(gw.knobs.listFail); return { issues: [{ ...gw.head(1), notes: 0 }, { ...gw.head(2), notes: 0 }] }; },
      boardGet: gw.boardGet, boardSave: gw.boardSave, boardDelete: async () => { gw.knobs.deletes++; return {}; },
    }],
  });
  await flush(app);
  return app;
}
const title = (app: App) => app.document.querySelector<HTMLInputElement>('.detail .d-title-input')?.value ?? null;
const error = (app: App) => app.document.querySelector('.err')?.textContent ?? '';
async function editAndSave(app: App) {
  const input = app.document.querySelector<HTMLInputElement>('.d-title-input')!;
  input.value = 'issue 1 edited'; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await flush(app);
  app.document.querySelector<HTMLElement>('.detail [aria-label="Save"]')!.click(); await flush(app);
}

for (const end of ['completion', 'failure'] as const) {
  test(`#307: a save of #1 in flight holds a request to open #2 until the save's ${end} has landed on #1`, async (context) => {
    // Measured on main: acceptance 1's order (#2 installed in the tick #1's save settles) is not reachable through the
    // landing, because a landing waits while a request runs (Board.svelte \`if (submitting) return;\`).
    const gets: number[] = [];
    const gw = gateway(); const polls: (() => void)[] = [];
    const get = gw.boardGet; gw.boardGet = (s, id) => { gets.push(id); return get(s, id); };
    const app = await mount(context, gw, polls);
    try {
      assert.equal(title(app), 'issue 1', 'control: #1 is open');
      await editAndSave(app);
      const save = gw.held.saves.at(-1)!;
      assert.ok(save, 'control: the save is in flight');
      await app.setProps({ issueRequest: { session: 'fixture', id: 2, n: 2 } }); await flush(app);
      assert.ok(!gets.includes(2), `no read of #2 starts while #1's save runs (reads: ${JSON.stringify(gets)})`);
      if (end === 'completion') save.answer(); else save.fail('SAVE OF 1 FAILED');
      await flush(app);
      if (end === 'completion') {
        assert.ok(gets.includes(2), 'once it has landed, the held request opens #2');
        assert.equal(title(app), 'issue 2', '#2 is shown');
      } else {
        // A failed save keeps the draft dirty, so the held request asks the discard question first, on #1.
        assert.ok(!gets.includes(2), 'a failed save keeps #1: #2 is not read');
        assert.equal(title(app), 'issue 1 edited', "#1's draft stays");
        assert.match(error(app), /SAVE OF 1 FAILED/u, "#1's error, under #1");
        assert.ok(app.document.querySelector('.dlg-actions'), 'the discard question is asked');
      }
    } finally { await app.close(); }
  });
}

test("#307 (the leader's note 1): a failed save's error, then one successful list read: is the error still shown?", async (context) => {
  const gw = gateway(); const polls: (() => void)[] = [];
  const app = await mount(context, gw, polls);
  try {
    await editAndSave(app);
    gw.held.saves.at(-1)!.fail('SAVE FAILED'); await flush(app);
    assert.match(error(app), /SAVE FAILED/u, 'control: the save failed and says so');
    assert.ok(polls.length > 0, 'control: the list poll is captured');
    for (const tick of polls) tick();
    await flush(app);
    assert.match(error(app), /SAVE FAILED/u, 'the save error is still shown after one successful list read');
  } finally { await app.close(); }
});

const poll = async (app: App, polls: (() => void)[]) => { for (const tick of polls) tick(); await flush(app); };
/** An ACT's error with #1's draft clean: an open of #2 that fails while #1 stays shown. */
const failedOpen = async (app: App, gw: ReturnType<typeof gateway>) => {
  gw.knobs.getFail = 'OPEN FAILED';
  await app.setProps({ issueRequest: { session: 'fixture', id: 2, n: 5 } }); await flush(app);
  gw.knobs.getFail = '';
  assert.equal(title(app), 'issue 1', 'control: #1 stays shown');
};
const showAgain = async (app: App) => { await app.setProps({ visible: false }); await flush(app); await app.setProps({ visible: true }); await flush(app); };

test('#307: a list failure with no detail error is shown, and the list\u2019s next success clears it', async (context) => {
  const gw = gateway(); const polls: (() => void)[] = [];
  const app = await mount(context, gw, polls, null);
  try {
    gw.knobs.listFail = 'LIST FAILED'; await poll(app, polls);
    assert.match(error(app), /LIST FAILED/u);
    gw.knobs.listFail = ''; await poll(app, polls);
    assert.equal(error(app), '', 'cleared by its own success');
  } finally { await app.close(); }
});

test("#307: a list failure while an act's error stands: the act's is shown, the list's appears when it is cleared", async (context) => {
  // Mutant: the line showing the read's error over the act's.
  const gw = gateway(); const polls: (() => void)[] = []; const back: { fn?: () => boolean } = {};
  const app = await mount(context, gw, polls, 1, back);
  try {
    await failedOpen(app, gw);
    assert.match(error(app), /OPEN FAILED/u, "control: the act's error");
    gw.knobs.listFail = 'LIST FAILED'; await poll(app, polls);
    assert.match(error(app), /OPEN FAILED/u, "the act's error is the one shown");
    back.fn!(); await flush(app);
    assert.match(error(app), /LIST FAILED/u, "back on the list: the act's is gone and the read's shows");
  } finally { await app.close(); }
});

test("#307 (ruling 307-2): after a failed save, an automatic refetch neither clears its error at its start nor on its success", async (context) => {
  // validator-2's sequence (note 8). Mutant: the refetch's success clearing the act's field.
  const gw = gateway(); const polls: (() => void)[] = []; const back: { fn?: () => boolean } = {};
  const app = await mount(context, gw, polls, 1, back);
  try {
    await editAndSave(app);
    gw.held.saves.at(-1)!.fail('SAVE FAILED'); await flush(app);
    gw.holdOn(true);
    await showAgain(app);
    const refetch = gw.held.gets.at(-1)!;
    assert.match(error(app), /SAVE FAILED/u, 'while the shown-again refetch is held');
    refetch.answer(); await flush(app);
    assert.match(error(app), /SAVE FAILED/u, 'after it succeeds');
    app.document.querySelector<HTMLElement>('.detail [aria-label="Save"]')!.click(); await flush(app);
    assert.equal(error(app), '', 'gone at the start of the person\u2019s next act (the save held)');
    gw.held.saves.at(-1)!.fail('SAVE FAILED AGAIN'); await flush(app);
    back.fn!(); await flush(app);
    app.document.querySelector<HTMLElement>('.dlg-actions button:last-child')?.click(); await flush(app);
    assert.equal(error(app), '', 'and on leaving the detail');
  } finally { await app.close(); }
});

test("#307 (ruling 307-2 as corrected): a failed automatic refetch's error survives its own follow-up list read and goes at the next successful refetch", async (context) => {
  // validator-2's sequence (note 14 (ii)), NO list read held. Mutant: the list's success clearing the refetch's error.
  const gw = gateway(); const polls: (() => void)[] = [];
  const app = await mount(context, gw, polls, 1);
  try {
    const lists = gw.knobs.lists;
    gw.knobs.getFail = 'REFETCH FAILED'; await showAgain(app); gw.knobs.getFail = '';
    assert.ok(gw.knobs.lists > lists, 'control: its own follow-up list read ran and succeeded');
    assert.match(error(app), /REFETCH FAILED/u, 'still shown after it');
    await poll(app, polls);
    assert.match(error(app), /REFETCH FAILED/u, 'and after a list poll');
    await showAgain(app);
    assert.equal(error(app), '', 'gone at the next successful refetch');
  } finally { await app.close(); }
});

// One test per exit (note 21 (1)), so each can go red by itself. Mutant: the exit clear removed (errs.left()).
for (const exit of ['back', 'create', 'delete', 'twin'] as const) {
  test(`#307: on the exit '${exit}' the act's and the detail read's errors go and the list's stays`, async (context) => {
    const gw = gateway(); const polls: (() => void)[] = []; const back: { fn?: () => boolean } = {};
    const app = await mount(context, gw, polls, 1, back);
    try {
      gw.knobs.getFail = 'REFETCH FAILED'; await showAgain(app); gw.knobs.getFail = '';
      gw.knobs.listFail = 'LIST FAILED'; await poll(app, polls);
      await failedOpen(app, gw);
      assert.match(error(app), /OPEN FAILED/u, 'control: the act\u2019s error over the detail read\u2019s and the list\u2019s');
      if (exit === 'back') back.fn!();
      else if (exit === 'create') await app.setProps({ createRequest: { n: 1 } });
      else if (exit === 'twin') (app.window as unknown as { __serverState: { board: { deleted(s: string, id: number): void } } }).__serverState.board.deleted('fixture', 1);
      else {
        app.document.querySelector<HTMLElement>('.detail [aria-label="Delete issue"]')!.click(); await flush(app);
        app.document.querySelector<HTMLElement>('.dlg-actions button:last-child')!.click();
      }
      await flush(app);
      if (exit === 'delete') assert.equal(gw.knobs.deletes, 1, 'control: deleted');
      assert.equal(title(app), null, `control: the detail is left (${exit})`);
      assert.match(error(app), /LIST FAILED/u, `the act's and the detail read's are gone; the list's stays (${exit})`);
    } finally { await app.close(); }
  });
}

test("#307 (note 21 (3)): a locked act's start clears the previous act's error (begin)", async (context) => {
  // Mutant: errs.start() not clearing the act's error.
  const gw = gateway(); const polls: (() => void)[] = [];
  const app = await mount(context, gw, polls, 1);
  try {
    await failedOpen(app, gw);
    assert.match(error(app), /OPEN FAILED/u, 'control');
    await editAndSave(app);
    assert.ok(gw.held.saves.at(-1), 'control: the save is in flight');
    assert.equal(error(app), '', 'gone at the save\u2019s start');
  } finally { await app.close(); }
});

for (const first of ['older', 'later', 'success'] as const) {
  test(`#307 (note 24): an open older than a save, order '${first}': the later act's error stands, else the older's is said`, async (context) => {
    // Mutants, each measured on the committed tree: 'later' is red with the comparison removed (any failure writes);
    // 'older' and 'success' are red with only the latest-started allowed to write (seq === latest).
    const gw = gateway(); const polls: (() => void)[] = [];
    const app = await mount(context, gw, polls, 1);
    try {
      gw.holdOn(true);
      await app.setProps({ issueRequest: { session: 'fixture', id: 2, n: 2 } }); await flush(app);
      const open2 = gw.held.gets.at(-1)!;
      await editAndSave(app);
      const save = gw.held.saves.at(-1)!;
      if (first === 'older') { open2.fail('OPEN FAILED'); await flush(app); assert.match(error(app), /OPEN FAILED/u, 'the older fails first, no later error stands: it is said'); save.fail('SAVE FAILED'); }
      else if (first === 'later') { save.fail('SAVE FAILED'); await flush(app); open2.fail('OPEN FAILED'); }
      else { save.answer(); await flush(app); open2.fail('OPEN FAILED'); }
      await flush(app);
      if (first === 'success') assert.match(error(app), /OPEN FAILED/u, 'the later act succeeded: the line was free, the older failure is said');
      else assert.match(error(app), /SAVE FAILED/u, 'the later-started act\u2019s error stands');
    } finally { await app.close(); }
  });
}

test('#307: a failed open from the list survives a list poll, and is gone at the start of the next act and after a project switch', async (context) => {
  for (const next of ['act', 'switch'] as const) {
    const gw = gateway(); const polls: (() => void)[] = [];
    const app = await mount(context, gw, polls, null);
    try {
      gw.knobs.getFail = 'OPEN FAILED';
      await app.setProps({ issueRequest: { session: 'fixture', id: 1, n: 2 } }); await flush(app);
      assert.match(error(app), /OPEN FAILED/u, 'control: no issue shown, the open failed');
      await poll(app, polls);
      assert.match(error(app), /OPEN FAILED/u, 'a successful list poll leaves it');
      gw.holdOn(true); gw.knobs.getFail = '';
      if (next === 'act') await app.setProps({ issueRequest: { session: 'fixture', id: 2, n: 3 } });
      else await app.setProps({ session: 'other' });
      await flush(app);
      assert.equal(error(app), '', next === 'act' ? 'the next open starts: gone (its answer still held)' : 'a project switch: gone');
    } finally { await app.close(); }
  }
});

test('#307: a failed create whose form is then closed: its error is gone on the close', async (context) => {
  const gw = gateway(); const polls: (() => void)[] = []; const back: { fn?: () => boolean } = {};
  const app = await mount(context, gw, polls, null, back);
  try {
    await app.setProps({ createRequest: { n: 1 } }); await flush(app);
    const t = app.document.querySelector<HTMLTextAreaElement>('.n-title')!;
    t.value = 'new one'; t.dispatchEvent(new app.window.Event('input', { bubbles: true })); await flush(app);
    app.document.querySelector<HTMLElement>('.n-title')!.dispatchEvent(new app.window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await flush(app);
    gw.held.saves.at(-1)!.fail('CREATE FAILED'); await flush(app);
    assert.match(error(app), /CREATE FAILED/u, 'control: the create failed, the form stays');
    await poll(app, polls);
    assert.match(error(app), /CREATE FAILED/u, 'a successful list poll leaves it');
    back.fn!(); await flush(app);
    app.document.querySelector<HTMLElement>('.dlg-actions button:last-child')?.click(); await flush(app);
    assert.equal(error(app), '', 'the form closed: gone');
  } finally { await app.close(); }
});

for (const end of ['completion', 'failure'] as const) test(`#307 (note 21 (6)): #2's open already pending, then #1's save; both answered in one tick (${end}): #2 stays open with no error of #1's`, async (context) => {
  const gw = gateway(); const polls: (() => void)[] = [];
  const app = await mount(context, gw, polls, 1);
  try {
    gw.holdOn(true);
    await app.setProps({ issueRequest: { session: 'fixture', id: 2, n: 2 } }); await flush(app);
    const open2 = gw.held.gets.at(-1)!;
    assert.equal(open2.id, 2, 'control: #2 is opening');
    await editAndSave(app);
    const save = gw.held.saves.at(-1)!;
    assert.ok(save, 'control: #1\u2019s save started while #2\u2019s open was pending');
    open2.answer(); if (end === 'completion') save.answer(); else save.fail('SAVE OF 1 FAILED');
    await flush(app);
    assert.equal(title(app), 'issue 2', "#2's detail stays open");
    assert.ok(!error(app).includes('SAVE OF 1 FAILED'), `no error of #1's save under #2 (${JSON.stringify(error(app))})`);
  } finally { await app.close(); }
});

test("#307 (note 21 (5)): a successful open of the same issue is a fresh read of it: the detail read's error goes", async (context) => {
  // Mutant: the open's success not clearing the detail read's error.
  const gw = gateway(); const polls: (() => void)[] = [];
  const app = await mount(context, gw, polls, 1);
  try {
    gw.knobs.getFail = 'REFETCH FAILED'; await showAgain(app); gw.knobs.getFail = '';
    assert.match(error(app), /REFETCH FAILED/u, 'control: the detail read failed');
    await app.setProps({ issueRequest: { session: 'fixture', id: 1, n: 7 } }); await flush(app);
    assert.equal(title(app), 'issue 1', 'control: the same issue, opened again');
    assert.equal(error(app), '', 'its fresh read clears the detail read\u2019s error');
  } finally { await app.close(); }
});

test("#307 (notes 35, 39): a NAMED LIMIT pinned: the save answered first and an older open failing in the same tick is not shown", async (context) => {
  // Not a wish: main's behaviour, measured on both trees (validator-2 note 31), named in board.md § The error line
  // shows one act's error. The exit's clear is an effect, one flush after the line that leaves the detail, so a
  // failure landing in that tick is written and cleared. This row is here so a change of the exit's timing is SEEN.
  const gw = gateway(); const polls: (() => void)[] = [];
  const app = await mount(context, gw, polls, 1);
  try {
    gw.holdOn(true);
    await app.setProps({ issueRequest: { session: 'fixture', id: 2, n: 2 } }); await flush(app);
    const open2 = gw.held.gets.at(-1)!;
    await editAndSave(app);
    const save = gw.held.saves.at(-1)!;
    save.answer(); open2.fail('OPEN FAILED'); await flush(app);
    assert.equal(title(app), null, 'control: the save\u2019s completion left the detail');
    assert.equal(error(app), '', 'the older open\u2019s same-tick failure is not shown (the named limit)');
  } finally { await app.close(); }
});
