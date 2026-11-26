// Board #179 (owner, 2026-11-26 03:38: "文件浏览页面，在预览文件的时候，目录列表是不是也可以做成可以隐藏的"):
// beside an open view the desktop directory list hides and returns through ONE
// control, Files's own remembered state (tmux_files_list_hidden), and
// `listShown` follows it: the server door, the SideHandle, the status strip.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./Files.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
const entries = [
  { name: 'AGENTS.md', path: '/fixture/AGENTS.md', type: 'file', size: 1200 },
  { name: 'next.md', path: '/fixture/next.md', type: 'file', size: 100 },
];
function rpc() {
  return {
    fsCwd: async () => ({ path: '/fixture' }),
    fsList: async () => ({ path: '/fixture', entries }),
    fsStat: async (path: string) => ({ path, is_text: true, writable: true, readable: true, size: 100, mime_hint: 'text/markdown' }),
    fsRead: async () => ({ content: '# Rules' }),
    projectList: async () => ({ projects: [] }),
    getBookmarks: async () => ({ bookmarks: [] }), getPrefs: async () => ({}),
    saveBookmarks: async () => ({}), setPref: async () => ({}),
    gitCmd: async () => ({ code: 0, stdout: '.git' }),
  };
}
const KEY = 'tmux_files_list_hidden';
type Opts = { width?: number; stored?: Record<string, string>; props?: Record<string, unknown> };
async function mount(context: any, { width = 1280, stored = {}, props = {} }: Opts = {}) {
  const writes: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { visible: true, session: 'fixture', onServers: () => {}, ...props }, modules: [rpc()],
    setup(w: any) {
      Object.defineProperty(w, 'innerWidth', { configurable: true, writable: true, value: width });
      for (const [k, v] of Object.entries(stored)) w.localStorage.setItem(k, v);
      const proto = w.Storage.prototype, set = proto.setItem, remove = proto.removeItem;
      proto.setItem = function (this: Storage, k: string, v: string) { if (k === KEY) writes.push(v); return set.call(this, k, v); };
      proto.removeItem = function (this: Storage, k: string) { if (k === KEY) writes.push('(removed)'); return remove.call(this, k); };
    },
  });
  await app.setScope({ eligible: true, tag: 'alpha' });
  await settle(app);
  return { app, writes };
}
type App = Awaited<ReturnType<typeof mount>>['app'];
async function settle(app: App) { for (let i = 0; i < 8; i++) await app.advance(50); }
const toggles = (app: App) => app.document.querySelectorAll<HTMLButtonElement>('.files-list-toggle button');
const theToggle = (app: App) => { const all = toggles(app); assert.equal(all.length, 1, 'ONE toggle beside a view'); return all[0]!; };
async function open(app: App, name: string) {
  [...app.document.querySelectorAll<HTMLButtonElement>('.file-row .file-main')].find((b) => (b.textContent ?? '').includes(name))!.click();
  await settle(app);
}

test('#179: beside a preview the one toggle hides the list, the view head takes the door, and the same toggle brings it back', async (context) => {
  const { app, writes } = await mount(context);
  try {
    const split = () => app.document.querySelector<HTMLElement>('.files-split')!;
    assert.equal(toggles(app).length, 0, 'the list view has no toggle: the list view IS the list');
    await open(app, 'AGENTS.md');
    assert.ok(split().classList.contains('preview-open'));
    assert.equal(toggles(app).length, 1, 'ONE toggle beside a view');
    let toggle = theToggle(app);
    assert.equal(toggle.getAttribute('aria-expanded'), 'true');
    assert.equal(toggle.getAttribute('aria-label'), 'Hide file list');
    assert.ok(app.document.querySelector('.files-left .bc-path-row .server-door'), 'shown: the list path row has the door');
    assert.equal(app.document.querySelectorAll('.files-right .server-door').length, 0);
    assert.ok(app.document.querySelector('.files-left .side-handle'), 'shown: the list is resizable');

    toggle.click(); await settle(app);
    toggle = theToggle(app);
    assert.equal(toggles(app).length, 1);
    assert.equal(toggle.getAttribute('aria-expanded'), 'false');
    assert.equal(toggle.getAttribute('aria-label'), 'Show file list');
    assert.ok(split().classList.contains('list-hidden'), 'the split declares the hidden rest state');
    const left: any = app.document.querySelector('.files-left');
    assert.ok(left.hasAttribute('inert') || left.inert === true, 'hidden: the list is out of reach (not focusable)');
    assert.equal(app.document.querySelectorAll('.files-left .side-handle').length, 0, 'hidden: no SideHandle');
    assert.equal(app.document.querySelectorAll('.files-right .server-door').length, 1, 'one reachable door (the inert list keeps its own, as below 900)');
    assert.ok(app.document.querySelector('.files-right .preview-header .server-door'), 'hidden: the preview header carries the door');
    assert.ok(app.document.querySelector('.files')?.classList.contains('strip-over'), 'hidden: the status strip is over the view');
    assert.deepEqual(writes, ['1'], 'one write per toggle');

    toggle.click(); await settle(app);
    assert.equal(theToggle(app).getAttribute('aria-expanded'), 'true');
    assert.ok(!split().classList.contains('list-hidden'));
    assert.ok(app.document.querySelector('.files-left .bc-path-row .server-door'), 'shown again: the door is back on the path row');
    assert.ok(app.document.querySelector('.files-left .side-handle'));
    assert.ok(!app.document.querySelector('.files')?.classList.contains('strip-over'));
    assert.deepEqual(writes, ['1', '(removed)'], 'one write per toggle');
  } finally { await app.close(); }
});

test('#179: the hidden state is remembered, survives a view change, and the list view still shows the list', async (context) => {
  const { app, writes } = await mount(context, { stored: { [KEY]: '1' } });
  try {
    const split = () => app.document.querySelector<HTMLElement>('.files-split')!;
    assert.ok(!split().classList.contains('list-hidden'), 'the list view ignores the preference');
    await open(app, 'AGENTS.md');
    assert.ok(split().classList.contains('list-hidden'), 'stored: the preview opens with the list hidden');
    assert.equal(theToggle(app).getAttribute('aria-expanded'), 'false');
    const history = app.window.history.length;
    app.document.querySelector<HTMLButtonElement>('button[aria-label="File information"]')!.click(); await settle(app);
    assert.ok(split().classList.contains('list-hidden'), 'preview → info keeps it hidden');
    assert.ok(app.document.querySelector('.files-right .server-door'), 'the info head carries the door');
    theToggle(app).click(); await settle(app);
    theToggle(app).click(); await settle(app);
    assert.ok(app.window.history.length <= history + 1, 'a toggle is not a navigation');
    assert.deepEqual(writes, ['(removed)', '1']);
  } finally { await app.close(); }
});

test('#179: no toggle below 900 (forced desktop), on the phone, or in the single-pane drawer', async (context) => {
  for (const opts of [
    { width: 717, stored: { tmux_layout_mode: 'desktop' } },
    { width: 390, stored: { tmux_layout_mode: 'mobile' } },
    { width: 1280, props: { singlePane: true } },
  ] as Opts[]) {
    const { app } = await mount(context, opts);
    try {
      await open(app, 'AGENTS.md');
      assert.ok(app.document.querySelector('.preview-header'), `${JSON.stringify(opts)}: a preview is open`);
      assert.equal(toggles(app).length, 0, `${JSON.stringify(opts)}: no toggle`);
    } finally { await app.close(); }
  }
});
