import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

// Board #249, ruling 249-3 (the reviewer's P2-1): across origins a page with author CSS is prepared after an
// await (the CSS rewriter's lazy load). The header and the frame change together, after that await: an edit begun
// while the newer revision is being prepared keeps the page on screen and its header (validator F2's rule), and
// the newer one is offered. (A second load cannot start meanwhile: `load` runs one at a time.) The mount's origin
// is https://mount.test and the scope's http://gw.test, so the page is prepared across origins; the rewriter's
// load is held by the test (preview-css-load.ts mocked).
const compiled = compileMount(new URL('./Board.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url), new URL('../files/preview-css-load.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function flush(app: App) { for (let i = 0; i < 10; i++) await app.flush(); }

const counts = { todo: 1, doing: 0, review: 0, done: 0, total: 1 };
const head = (rev: number, by: string) => ({ rev, by, at: 1_000 });
const dash = (page: unknown) => ({
  session: 'fixture', asks: [], board: { counts, oldest_doing: null }, agents: [], stopped: 0, finished: [],
  labels: [], generated_at: 1, page,
});
const loaded = (rev: number, html: string, by: string) => ({
  rev, by, at: 1_000, html, dir: `/w/.tmm/dashboard/${rev}`, base: `/dl/s/9999999999/1.2/sig/L3c/.tmm/dashboard/${rev}/`,
  scope: { url: `http://gw.test/dl/s/9999999999/1.2/sig/L3c/.tmm/dashboard/${rev}/`, prefix: 'http://gw.test/dl/s/' },
});
const setup = () => (w: { Element: { prototype: object } }) => {
  (w.Element.prototype as unknown as { getAnimations: () => [] }).getAnimations = () => [];
};
const frame = (app: App) => app.document.querySelector<HTMLIFrameElement>('.page-frame');
const heading = (app: App) => app.document.querySelector('.page-sec > h2')?.textContent ?? '';

test('an edit begun while a newer revision is being prepared keeps the page and its header at ONE revision (ruling 249-3)', async (context) => {
  let read: unknown = dash(head(1, 'dev')), loads = 0, css!: (v: unknown) => void;
  const pages = [loaded(1, '<h1>rev 1</h1>', 'dev'), loaded(2, '<style>h1{background:url(b.png)}</style><h1>rev 2</h1>', 'qa')];
  const ws = {
    getCaps: () => ['board_dispatch', 'dashboard', 'dashboard_page'], onCaps: () => undefined,
    addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
    projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'fixture', room: 'proj:fixture' }, live: true }] }),
    hubRooms: async () => ({ rooms: {} }), boardCounts: async () => ({ counts: { fixture: counts } }), askCounts: async () => ({ counts: {} }),
    hubAgents: async () => ({ agents: [] }), boardList: async () => ({ issues: [] }), hubLog: async () => ({ messages: [], has_more: false }),
    hubUnread: async () => ({ rooms: {}, marks: {} }), dashboard: async () => read,
    pageLoad: async () => pages[loads++],
  };
  // A thenable, not a Promise: the mount harness clones a Promise's answer as JSON, which drops a function.
  const held = { loadCssRewriter: () => ({ then: (ok: (v: unknown) => void) => { css = ok; } }) };
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [ws, held] });
  try {
    await flush(app);
    const f = frame(app)!;
    assert.ok(f.getAttribute('srcdoc')!.includes('<h1>rev 1</h1>'));
    assert.match(heading(app), /by dev/u);
    // Revision 2 carries author CSS: its preparation waits for the rewriter.
    read = dash(head(2, 'qa'));
    await app.advance(20_000); await flush(app);
    assert.equal(loads, 2, 'revision 2 was read and is being prepared');
    assert.match(heading(app), /by dev/u, 'nothing of revision 2 is shown before its frame is ready');
    // The person starts typing in the page on screen; then the preparation ends.
    f.contentDocument!.body.innerHTML = '<textarea id=t></textarea>';
    f.dispatchEvent(new app.window.Event('load'));
    (f.contentDocument!.getElementById('t') as HTMLTextAreaElement).value = 'typed';
    css((text: string) => text); await flush(app);
    assert.ok(f.getAttribute('srcdoc')!.includes('<h1>rev 1</h1>'), 'the typed page stays');
    assert.match(heading(app), /by dev/u, 'the header names the revision in the frame');
    assert.doesNotMatch(app.document.querySelector('.page-sec')?.textContent ?? '', /could not be loaded/u, 'the preparation ended without an error');
    await app.advance(1000); await flush(app);
    assert.match(app.document.querySelector('.page-line')?.textContent ?? '', /A newer page by qa is waiting\./u, 'offered instead');
  } finally { await app.close(); }
});

test('a theme switched while a newer revision is being prepared: the shown revision carries the theme now in force (ruling 249-5)', async (context) => {
  let read: unknown = dash(head(1, 'dev')), loads = 0, css!: (v: unknown) => void;
  const pages = [loaded(1, '<h1>rev 1</h1>', 'dev'), loaded(2, '<style>h1{background:url(b.png)}</style><h1>rev 2</h1>', 'qa')];
  const ws = {
    getCaps: () => ['board_dispatch', 'dashboard', 'dashboard_page'], onCaps: () => undefined,
    addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
    projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'fixture', room: 'proj:fixture' }, live: true }] }),
    hubRooms: async () => ({ rooms: {} }), boardCounts: async () => ({ counts: { fixture: counts } }), askCounts: async () => ({ counts: {} }),
    hubAgents: async () => ({ agents: [] }), boardList: async () => ({ issues: [] }), hubLog: async () => ({ messages: [], has_more: false }),
    hubUnread: async () => ({ rooms: {}, marks: {} }), dashboard: async () => read,
    pageLoad: async () => pages[loads++],
  };
  // A thenable, not a Promise: the mount harness clones a Promise's answer as JSON, which drops a function.
  const held = { loadCssRewriter: () => ({ then: (ok: (v: unknown) => void) => { css = ok; } }) };
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [ws, held] });
  const base = (d: Document) => d.head?.querySelector('style[data-tmm-base]')?.textContent ?? '';
  try {
    app.document.documentElement.setAttribute('data-theme', 'dark'); await flush(app);
    const f = frame(app)!;
    // Revision 2 is prepared under the dark theme (load() reads the sheet before its await) and held.
    read = dash(head(2, 'qa'));
    await app.advance(20_000); await flush(app);
    assert.equal(loads, 2, 'revision 2 is being prepared');
    assert.match(f.getAttribute('srcdoc')!, /<h1>rev 1<\/h1>/u);
    // The person switches to the light theme; then the preparation ends.
    app.document.documentElement.setAttribute('data-theme', 'light'); await flush(app);
    css((text: string) => text); await flush(app);
    const srcdoc = f.getAttribute('srcdoc')!;
    assert.ok(srcdoc.includes('<h1>rev 2</h1>'), 'revision 2 is shown');
    assert.match(srcdoc, /color-scheme:dark !important/u, 'its prepared sheet is the dark one (the capture before the await)');
    // jsdom loads no srcdoc: the frame's new document is written as the browser would parse it, then loaded.
    const d = f.contentDocument!;
    d.open(); d.write(srcdoc); d.close();
    f.dispatchEvent(new app.window.Event('load')); await flush(app);
    assert.match(base(f.contentDocument!), /color-scheme:light !important/u, 'the shown document carries the theme now in force');
  } finally { await app.close(); }
});

test('the page-actions capability changed during a preparation: the shown revision is prepared with the one in force (ruling 249-5, note 30)', async (context) => {
  let read: unknown = dash(head(1, 'dev')), loads = 0, css!: (v: unknown) => void, caps = ['board_dispatch', 'dashboard', 'dashboard_page', 'page_actions'];
  let capsChanged: ((c: string[]) => void) | null = null;
  const action = '<button data-tmm-send="@dev go">Go</button>';
  const pages = [loaded(1, `<h1>rev 1</h1>${action}`, 'dev'), loaded(2, `<style>h1{background:url(b.png)}</style><h1>rev 2</h1>${action}`, 'qa')];
  const ws = {
    getCaps: () => caps, onCaps: (fn: (c: string[]) => void) => { capsChanged = fn; },
    addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
    projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'fixture', room: 'proj:fixture' }, live: true }] }),
    hubRooms: async () => ({ rooms: {} }), boardCounts: async () => ({ counts: { fixture: counts } }), askCounts: async () => ({ counts: {} }),
    hubAgents: async () => ({ agents: [] }), boardList: async () => ({ issues: [] }), hubLog: async () => ({ messages: [], has_more: false }),
    hubUnread: async () => ({ rooms: {}, marks: {} }), dashboard: async () => read,
    pageLoad: async () => pages[loads++],
  };
  const held = { loadCssRewriter: () => ({ then: (ok: (v: unknown) => void) => { css = ok; } }) };
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [ws, held] });
  const acting = () => /data-tmm-act="0"/u.test(frame(app)!.getAttribute('srcdoc')!);
  try {
    await flush(app);
    assert.ok(acting(), 'revision 1 is prepared with its action live');
    read = dash(head(2, 'qa'));
    await app.advance(20_000); await flush(app);
    assert.equal(loads, 2, 'revision 2 is being prepared, with the action live');
    // A reconnect to a door without page_actions, during the wait.
    caps = ['board_dispatch', 'dashboard', 'dashboard_page'];
    capsChanged!(caps); await flush(app);
    const first = css;
    first((text: string) => text); await flush(app);
    assert.notEqual(css, first, 'the page is prepared a second time (the rewriter asked for again)');
    assert.ok(frame(app)!.getAttribute('srcdoc')!.includes('<h1>rev 1</h1>'), 'nothing shown from the stale preparation');
    css((text: string) => text); await flush(app);
    const srcdoc = frame(app)!.getAttribute('srcdoc')!;
    assert.ok(srcdoc.includes('<h1>rev 2</h1>'), 'revision 2 is shown');
    assert.ok(!acting(), 'prepared again without the action the capability no longer allows');
  } finally { await app.close(); }
});
