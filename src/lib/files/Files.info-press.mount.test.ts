// Board #125 (F3): on a touch screen a file entry's long-press menu carries the entry's hover card
// at its head (Files' own ContextMenu), and a recent file with no menu shows its card alone in
// App's one popup. Neither row's tap fires (nothing is opened).
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { coarse, holdAndRelease, popupText } from '../test/press.ts';

const compiled = compileMount(new URL('./Files.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true, hoverCard: true });
const stats: string[] = [];
const rpc = {
  fsCwd: async () => ({ path: '/fixture' }),
  fsList: async () => ({ path: '/fixture', entries: [{ name: 'AGENTS.md', path: '/fixture/AGENTS.md', type: 'file', size: 2048 }] }),
  fsStat: async (path: string) => { stats.push(path); return { path, is_text: true, writable: true, readable: true, size: 100, mime_hint: 'text/markdown' }; },
  fsRead: async () => ({ content: '# Rules' }),
  projectList: async () => ({ projects: [] }),
  getBookmarks: async () => ({ bookmarks: [] }), getPrefs: async () => ({ recentFiles: [{ path: '/fixture/deep/next.md', name: 'next.md' }] }),
  saveBookmarks: async () => ({}), setPref: async () => ({}),
  gitCmd: async () => ({ code: 0, stdout: '.git' }),
};

test('a long-pressed file entry opens its menu headed by its card; a recent file shows its card alone; nothing opens (#125)', async (context) => {
  const app = await (await compiled).mount(context, {
    props: { visible: true, session: 'fixture' },
    setup: coarse((w) => w.localStorage.setItem('tmux_locale', 'en')),
    modules: [rpc], pendingImports: ['highlight.js/'],
  });
  const settle = async () => { for (let i = 0; i < 8; i++) await app.flush(); };
  try {
    await settle();
    const menu = popupText(await holdAndRelease(app, app.document.querySelector('.file-row')!, app.document.querySelector('.file-row .file-main')!));
    await settle();
    assert.equal(menu.info, 'Type file Size 2.0 KB', 'the entry\u2019s card');
    assert.equal(menu.solo, false); assert.ok(menu.items > 0, 'its verbs under the card');
    assert.deepEqual(stats, [], 'the entry\u2019s tap (open it) did not fire');
    app.document.body.dispatchEvent(new app.window.Event('pointerdown', { bubbles: true })); await settle();
    app.document.querySelector<HTMLButtonElement>('button[aria-label="Recent files"]')!.click(); await settle();
    const recent = [...app.document.querySelectorAll('.bookmarks-panel .bm-path')].find((b) => b.textContent?.includes('next.md'))!;
    const card = popupText(await holdAndRelease(app, recent));
    await settle();
    assert.deepEqual(card, { who: 'next.md', info: '/fixture/deep/next.md', solo: true, items: 0, role: 'dialog', name: 'next.md' });
    assert.deepEqual(stats, [], 'the recent file\u2019s tap (open it) did not fire');
  } finally { await app.close(); }
});
