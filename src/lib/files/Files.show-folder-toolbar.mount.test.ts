// Board #151, the list toolbar's view doors (own file: these rows replace core/native.ts too, so the
// Downloads door's own read can be held through a simulated shell's invokeNative).
// Board #151 (owner, 2026-11-17 05:29): the preview's "Show in folder" takes the file browser to
// the folder the file lives in, with its row marked by the app's one jump mark (.jump-hit). In a
// single pane the preview closes once the listing succeeded; in the split it stays. Back returns
// to where the person was. The answer belongs to the tap (testing.md's door table).
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./Files.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url), new URL('../core/native.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function settle(app: App) { for (let i = 0; i < 12; i++) await app.flush(); }

const FILE = '/elsewhere/deep/notes.md';
const entry = (path: string, type = 'file') => ({ name: path.split('/').pop(), path, type, size: 10, modified: 0 });
const LISTS: Record<string, unknown[]> = {
  '/fixture': [entry('/fixture/README.md')],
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

// Validator-2's round-2 HOLD (note 37, ruled note 38): a door retires the reveal as its FIRST
// statement, before any await of its own. The list toolbar's Git and Downloads views (split, where
// the toolbar shows beside the preview), for a late listing and a late error; Downloads with its
// own read held (download_list_parts through the shell's invokeNative, a simulated shell).
for (const door of ['Git', 'Downloads'] as const) for (const late of ['listing', 'error'] as const) {
  test(`listing held, then the toolbar's ${door} view (its own read held): the late ${late} shows, marks and says nothing`, async (context) => {
    let release: () => void = () => {}, releaseRead: () => void = () => {};
    const gate = new Promise<void>((r) => { release = r; });
    const read = new Promise<unknown[]>((r) => { releaseRead = () => r([]); });
    let asked = false;
    const listed: string[] = [];
    armed.on = false;
    const app = await (await compiled).mount(context, {
      props: { visible: true, session: 'fixture', navRequest: null, singlePane: false, onGoBack: (fn: () => boolean) => { chain.back = fn; } },
      setup(window) { window.localStorage.setItem('tmux_layout_mode', 'desktop'); window.Element.prototype.scrollIntoView = () => {}; if (door === 'Downloads') Object.assign(window, { __TAURI_INTERNALS__: {} }); },
      modules: [rpc(listed, gate, late === 'error'), { invokeNative: (cmd: string) => { if (cmd === 'download_list_parts') { asked = true; return read; } return Promise.resolve(null); } }],
      pendingImports: ['highlight.js/', '@tauri-apps/'],
    });
    try {
      await settle(app); await openRef(app);
      control(app)!.click(); await settle(app);
      assert.equal(listed.at(-1), '/elsewhere/deep', 'the reveal is asked and held');
      app.document.querySelector<HTMLButtonElement>(`.toolbar button[aria-label="${door}"]`)!.click(); await settle(app);
      if (door === 'Downloads') assert.equal(asked, true, 'the Downloads read is asked and held');
      const before = { preview: name(app), cwd: crumbs(app), marked: marked(app) };
      release(); await settle(app);
      assert.deepEqual({ preview: name(app), cwd: crumbs(app), marked: marked(app) }, before, `${door}: the late ${late} changed nothing`);
      assert.doesNotMatch(app.document.querySelector('.error')?.textContent ?? '', /Permission denied/u, 'no stale error');
    } finally { release(); releaseRead(); await settle(app); await app.close(); }
  });
}
