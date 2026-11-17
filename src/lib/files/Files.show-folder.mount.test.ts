// Board #151 (owner, 2026-11-17 05:29): the preview's "Show in folder" takes the file browser to
// the folder the file lives in, with its row marked by the app's one jump mark (.jump-hit). In a
// single pane the preview closes once the listing succeeded; in the split it stays. Back returns
// to where the person was. The answer belongs to the tap (testing.md's door table).
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./Files.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function settle(app: App) { for (let i = 0; i < 12; i++) await app.flush(); }

const FILE = '/elsewhere/deep/notes.md';
const entry = (path: string, type = 'file') => ({ name: path.split('/').pop(), path, type, size: 10, modified: 0 });
const LISTS: Record<string, unknown[]> = {
  '/fixture': [entry('/fixture/sub', 'dir'), entry('/fixture/README.md')],
  '/fixture/sub': [entry('/fixture/sub/x.md')],
  '/elsewhere/deep': [entry('/elsewhere/deep/.secret.md'), entry('/elsewhere/deep/a.md'), entry(FILE), entry('/elsewhere/deep/z.md')],
};
const armed = { on: false };
function rpc(listed: string[], gate?: Promise<void>, fail = false) {
  return {
    getCaps: () => [], onCaps: () => () => {},
    fsCwd: async () => ({ path: '/fixture' }),
    fsList: async (path: string, showHidden = false) => {
      listed.push(path);
      if (path === '/elsewhere/deep' && armed.on) { if (gate) await gate; if (fail) throw new Error('Permission denied (os error 13)'); }
      return { path, entries: (LISTS[path] ?? []).filter((e: any) => showHidden || !e.name.startsWith('.')) };
    },
    fsStat: async (path: string) => ({ path, type: 'file', is_text: true, writable: true, readable: true, size: 10, mime_hint: 'text/markdown' }),
    fsRead: async (path: string) => ({ content: `# ${path}` }),
    projectList: async () => ({ projects: [] }),
    getBookmarks: async () => ({ bookmarks: [] }), getPrefs: async () => ({ recentFiles: [{ path: FILE, name: 'notes.md' }] }),
    saveBookmarks: async () => ({}), setPref: async () => ({}),
    gitCmd: async () => ({ code: 0, stdout: '.git' }),
  };
}
const name = (app: App) => app.document.querySelector('.preview-name')?.textContent ?? '';
const control = (app: App) => app.document.querySelector<HTMLButtonElement>('button[aria-label="Show in folder"]');
const marked = (app: App) => [...app.document.querySelectorAll('.file-row.jump-hit .file-name')].map((e) => e.textContent);
const crumbs = (app: App) => app.document.querySelector('.bc-scroll')?.textContent ?? '';
const chain: { back: () => boolean } = { back: () => false };
async function mount(context: any, listed: string[], opts: { split?: boolean; gate?: Promise<void>; fail?: boolean; phone?: boolean } = {}) {
  armed.on = false;
  return (await compiled).mount(context, {
    props: { visible: true, session: 'fixture', navRequest: null, singlePane: !opts.split, onGoBack: (fn: () => boolean) => { chain.back = fn; } },
    setup(window) { if (opts.split) window.localStorage.setItem('tmux_layout_mode', 'desktop'); if (opts.phone) window.localStorage.setItem('tmux_layout_mode', 'mobile'); window.Element.prototype.scrollIntoView = () => {}; },
    modules: [rpc(listed, opts.gate, opts.fail)], pendingImports: ['highlight.js/'],
  });
}
/** Open the file as a chat reference does; only the control's own listing is held or fails after it. */
async function openRef(app: App) { await app.setProps({ navRequest: { file: FILE, n: 1 } }); await settle(app); assert.equal(name(app), 'notes.md'); armed.on = true; }

test('single pane: the preview closes once the folder is listed, the files row is marked, Back returns to its preview', async (context) => {
  const listed: string[] = [];
  const app = await mount(context, listed);
  try {
    await settle(app); await openRef(app);
    assert.ok(control(app), 'the control is in the preview head');
    control(app)!.click(); await settle(app);
    assert.equal(listed.at(-1), '/elsewhere/deep');
    assert.equal(app.document.querySelector('.preview-name'), null, 'the list shows');
    assert.match(crumbs(app), /deep/u);
    assert.deepEqual(marked(app), ['notes.md'], 'the file is marked, its neighbours are not');
    assert.equal(chain.back(), true, 'Back is taken by Files'); await settle(app);
    assert.equal(name(app), 'notes.md', 'Back: the same files preview');
  } finally { await app.close(); }
});

test('split: the list moves and marks the file, and the preview stays', async (context) => {
  const listed: string[] = [];
  const app = await mount(context, listed, { split: true });
  try {
    await settle(app); await openRef(app);
    assert.ok(app.document.querySelector('.files-left'), 'the split shows the list beside the preview');
    control(app)!.click(); await settle(app);
    assert.match(crumbs(app), /deep/u);
    assert.deepEqual(marked(app), ['notes.md']);
    assert.equal(name(app), 'notes.md', 'the preview stays');
  } finally { await app.close(); }
});

test('the mark is the jump mark, and it goes after its time', async (context) => {
  const listed: string[] = [];
  const app = await mount(context, listed, { split: true });
  try {
    await settle(app); await openRef(app);
    control(app)!.click(); await settle(app);
    assert.deepEqual(marked(app), ['notes.md']);
    await app.advance(1600); await settle(app);
    assert.deepEqual(marked(app), []);
  } finally { await app.close(); }
});

test('a folder that cannot be listed says so, and the preview is not lost', async (context) => {
  const listed: string[] = [];
  const app = await mount(context, listed, { fail: true });
  try {
    await settle(app); await openRef(app);
    control(app)!.click(); await settle(app);
    assert.match(app.document.querySelector('.error')?.textContent ?? '', /Permission denied/u);
    assert.equal(name(app), 'notes.md');
  } finally { await app.close(); }
});

test('an unsaved edit asks first: Keep editing keeps it and moves nothing, Discard goes', async (context) => {
  const listed: string[] = [];
  const app = await mount(context, listed);
  try {
    await settle(app); await openRef(app);
    app.document.querySelector<HTMLButtonElement>('button[aria-label="Edit"]')!.click(); await settle(app);
    const area = app.document.querySelector<HTMLTextAreaElement>('.editor-layer textarea')!;
    area.value = 'changed'; area.dispatchEvent(new app.window.Event('input', { bubbles: true })); await settle(app);
    const before = listed.length;
    control(app)!.click(); await settle(app);
    assert.ok(app.document.querySelector('[role=alertdialog]'), 'the editors own discard confirm');
    assert.equal(listed.length, before, 'nothing is listed while it asks');
    app.document.querySelector<HTMLButtonElement>('.dlg-actions button:first-child')!.click(); await settle(app);
    assert.equal(area.isConnected && area.value, 'changed', 'Keep editing keeps the text');
    control(app)!.click(); await settle(app);
    app.document.querySelector<HTMLButtonElement>('.dlg-actions button:last-child')!.click(); await settle(app);
    assert.deepEqual(marked(app), ['notes.md']);
  } finally { await app.close(); }
});

// The door table (testing.md § the next async operation; validator-2 note 10, ruled note 13): the
// reveal is minted for Files' owner at the TAP. Every door × both waits (Files' own unsaved-edit
// confirm, then the listing), for a late listing AND a late error: nothing is listed after a
// retired confirm, a retired listing shows, marks and says nothing. While the confirm is up the
// dialog is modal, so only owner changes and unmount can happen under it.
type Door = { name: string; go: (app: App) => Promise<void>; intent?: boolean };
const DOORS: Door[] = [
  { name: 'unmount', go: async (app) => { await app.unmount(); } },
  { name: 'a session change', go: async (app) => { await app.setProps({ session: 'other' }); } },
  { name: 'the scope going away', go: async (app) => { await app.setScope({ eligible: false }); } },
  { name: 'the scope away and back', go: async (app) => { await app.setScope({ eligible: false }); await settle(app); await app.setScope({ eligible: true }); } },
  { name: 'another file opened', intent: true, go: async (app) => { await app.setProps({ navRequest: { file: '/fixture/README.md', n: 2 } }); } },
  { name: 'a folder navigation', intent: true, go: async (app) => { await app.setProps({ navRequest: { path: '/fixture', n: 2 } }); } },
  { name: 'Back', intent: true, go: async () => { chain.back(); } },
  { name: 'Show in folder again', intent: true, go: async (app) => { control(app)?.click(); } },
];
for (const door of DOORS) for (const late of ['listing', 'error'] as const) {
  test(`listing held, then ${door.name}: the late ${late} shows, marks and says nothing`, async (context) => {
    let release: () => void = () => {};
    const gate = new Promise<void>((r) => { release = r; });
    const listed: string[] = [];
    const app = await mount(context, listed, { gate, fail: late === 'error' });
    try {
      await settle(app); await openRef(app);
      control(app)!.click(); await settle(app);
      assert.equal(listed.at(-1), '/elsewhere/deep', 'the listing is asked and held');
      await door.go(app); await settle(app);
      if (door.name === 'unmount') { release(); await settle(app); return; }
      const before = { shown: name(app), crumbs: crumbs(app), listed: listed.length };
      if (door.name === 'Show in folder again') {
        release(); await settle(app);
        if (late === 'listing') assert.deepEqual(marked(app), ['notes.md'], 'the newer tap lands');
        else assert.equal(app.document.querySelectorAll('.error').length, 1, 'the newer tap says its own error, once');
        return;
      }
      release(); await settle(app);
      assert.equal(name(app), before.shown, `${door.name}: what is shown stays`);
      assert.equal(crumbs(app), before.crumbs, `${door.name}: the list did not move`);
      assert.deepEqual(marked(app), [], `${door.name}: nothing marked`);
      assert.doesNotMatch(app.document.querySelector('.error')?.textContent ?? '', /Permission denied/u, `${door.name}: no stale error`);
    } finally { release(); await app.close(); }
  });
}
for (const door of DOORS.filter((d) => !d.intent)) {
  test(`unsaved-edit confirm up, then ${door.name}: Discard afterwards lists nothing`, async (context) => {
    const listed: string[] = [];
    const app = await mount(context, listed);
    try {
      await settle(app); await openRef(app);
      app.document.querySelector<HTMLButtonElement>('button[aria-label="Edit"]')!.click(); await settle(app);
      const area = app.document.querySelector<HTMLTextAreaElement>('.editor-layer textarea')!;
      area.value = 'changed'; area.dispatchEvent(new app.window.Event('input', { bubbles: true })); await settle(app);
      const before = listed.length;
      control(app)!.click(); await settle(app);
      assert.ok(app.document.querySelector('[role=alertdialog]'), 'the confirm is up');
      await door.go(app); await settle(app);
      if (door.name === 'unmount') return;
      app.document.querySelector<HTMLButtonElement>('[role=alertdialog] .dlg-actions button:last-child')?.click(); await settle(app);
      assert.equal(listed.slice(before).includes('/elsewhere/deep'), false, `${door.name}: the retired reveal never lists`);
      assert.deepEqual(marked(app), []);
    } finally { await app.close(); }
  });
}
// The request that arrives WITH its new owner is not retired, in both orders: the owner settles
// first, or the tap comes before the owner's effect has run.
for (const order of ['owner settled first', 'tap before the owner effect'] as const) {
  test(`a fresh tap with the scope just back lands (${order})`, async (context) => {
    const listed: string[] = [];
    const app = await mount(context, listed, { split: true });
    try {
      await settle(app); await openRef(app);
      await app.setScope({ eligible: false }); await settle(app);
      if (order === 'owner settled first') { await app.setScope({ eligible: true }); control(app)!.click(); }
      else { const back = app.setScope({ eligible: true }); control(app)!.click(); await back; }
      await settle(app);
      assert.deepEqual(marked(app), ['notes.md']);
    } finally { await app.close(); }
  });
}

// Validator-2 note 10 R2 (ruled note 13): a hidden target is in no listing while hidden files are
// off; the reveal turns the browser's one "show hidden files" setting on, visibly, then marks.
for (const split of [false, true]) test(`a hidden file is listed and marked: the show-hidden setting turns on (${split ? 'split' : 'single pane'})`, async (context) => {
  const listed: string[] = [];
  const app = await mount(context, listed, { split });
  try {
    await settle(app);
    await app.setProps({ navRequest: { file: '/elsewhere/deep/.secret.md', n: 1 } }); await settle(app);
    assert.equal(name(app), '.secret.md');
    control(app)!.click(); await settle(app);
    assert.deepEqual(marked(app), ['.secret.md']);
    const toggle = app.document.querySelector('button[aria-label="Show hidden files"]');
    assert.equal(toggle?.getAttribute('aria-pressed'), 'true', 'the setting shows it is on, so the person sees why and can turn it off');
  } finally { await app.close(); }
});

test('a visible file leaves the show-hidden setting as it was', async (context) => {
  const listed: string[] = [];
  const app = await mount(context, listed, { split: true });
  try {
    await settle(app); await openRef(app);
    control(app)!.click(); await settle(app);
    assert.equal(app.document.querySelector('button[aria-label="Show hidden files"]')?.getAttribute('aria-pressed'), 'false');
    assert.deepEqual([...app.document.querySelectorAll('.file-row .file-name')].map((e) => e.textContent), ['a.md', 'notes.md', 'z.md']);
  } finally { await app.close(); }
});

// Validator-2 note 10 R3 (ruled note 13): in the split, Back after the reveal returns to the
// previous folder with the preview as it was.
test('split: Back after the reveal returns to the previous folder and keeps the preview', async (context) => {
  const listed: string[] = [];
  const app = await mount(context, listed, { split: true });
  try {
    await settle(app);
    app.document.querySelector<HTMLButtonElement>('button[aria-label="Recent files"]')!.click(); await settle(app);
    app.document.querySelector<HTMLButtonElement>('.bm-path')!.click(); await settle(app);
    assert.equal(name(app), 'notes.md');
    assert.match(crumbs(app), /fixture/u, 'a recent file opens without moving the list');
    control(app)!.click(); await settle(app);
    assert.match(crumbs(app), /deep/u);
    app.document.querySelector<HTMLButtonElement>('.bc-path-row button[aria-label="Back"]')!.click(); await settle(app);
    assert.match(crumbs(app), /fixture/u, 'Back: the previous folder');
    assert.equal(name(app), 'notes.md', 'and the preview as it was');
  } finally { await app.close(); }
});

// Validator-2's round-1 HOLD (note 25, ruled note 26): the person's newer intent IN THE PREVIEW
// retires the pending reveal at that moment: Edit (typed text intact, no question) and Info, each
// for a late listing and a late error (nothing painted into the newer view).
for (const late of ['listing', 'error'] as const) for (const intent of ['Edit', 'Info', 'Reading mode'] as const) {
  test(`listing held, then ${intent} in the preview: the late ${late} leaves the newer view alone`, async (context) => {
    let release: () => void = () => {};
    const gate = new Promise<void>((r) => { release = r; });
    const listed: string[] = [];
    const app = await mount(context, listed, { gate, fail: late === 'error', phone: intent === 'Reading mode' });
    try {
      await settle(app); await openRef(app);
      control(app)!.click(); await settle(app);
      assert.equal(listed.at(-1), '/elsewhere/deep', 'the reveal is asked and held');
      const label = intent === 'Info' ? 'File information' : intent;
      app.document.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!.click(); await settle(app);
      let area: HTMLTextAreaElement | null = null;
      if (intent === 'Edit') {
        area = app.document.querySelector<HTMLTextAreaElement>('.editor-layer textarea');
        area!.value = 'typed after the tap'; area!.dispatchEvent(new app.window.Event('input', { bubbles: true })); await settle(app);
      }
      const shown = app.document.querySelector('.files')?.innerHTML.length;
      release(); await settle(app);
      assert.deepEqual(marked(app), [], 'nothing marked');
      assert.doesNotMatch(app.document.querySelector('.error')?.textContent ?? '', /Permission denied/u, 'no stale error');
      assert.equal(app.document.querySelector('[role=alertdialog]'), null, 'nothing asked either');
      if (intent === 'Edit') assert.equal(area!.isConnected && area!.value, 'typed after the tap', 'the typed text is intact, in its editor');
      if (intent === 'Info') assert.match(app.document.body.textContent ?? '', /File information|Type/u, 'Info is still shown');
      if (intent === 'Reading mode') assert.equal(name(app), 'notes.md', 'the preview is still shown');
      void shown;
    } finally { release(); await app.close(); }
  });
}
// Forward has its own retire (fwdDir), so it has its own row (testing.md; #151 audit): a reveal held
// while the person steps Forward lands nothing.
test('listing held, then Forward: the late listing shows, marks and says nothing', async (context) => {
  let release: () => void = () => {};
  const gate = new Promise<void>((r) => { release = r; });
  const listed: string[] = [];
  const app = await mount(context, listed, { split: true, gate });
  try {
    await settle(app);
    [...app.document.querySelectorAll<HTMLButtonElement>('.file-row .file-main')].find((b) => b.textContent?.includes('sub'))!.click(); await settle(app);
    assert.match(crumbs(app), /sub/u);
    app.document.querySelector<HTMLButtonElement>('.bc-path-row button[aria-label="Back"]')!.click(); await settle(app);
    const forward = app.document.querySelector<HTMLButtonElement>('.bc-path-row button[aria-label="Forward"]')!;
    assert.equal(forward.disabled, false, 'a Forward step exists');
    app.document.querySelector<HTMLButtonElement>('button[aria-label="Recent files"]')!.click(); await settle(app);
    app.document.querySelector<HTMLButtonElement>('.bm-path')!.click(); await settle(app);
    assert.equal(name(app), 'notes.md');
    armed.on = true;
    control(app)!.click(); await settle(app);
    assert.equal(listed.at(-1), '/elsewhere/deep', 'the reveal is asked and held');
    forward.click(); await settle(app);
    assert.match(crumbs(app), /sub/u, 'Forward went forward');
    release(); await settle(app);
    assert.match(crumbs(app), /sub/u, 'the late listing did not move the list');
    assert.deepEqual(marked(app), []);
  } finally { release(); await app.close(); }
});
