// Board #112 (leader note 1, note 4 (3) and (6)): a page action in the Hub drawer's Dashboard,
// and what the person typed into the drawer's page surviving the drawer no longer being drawn
// (the window narrowed: drawer-fit hides it and its Board unmounts) and being drawn again. The
// real Hub wiring; the Hub's width is a controllable ResizeObserver (Hub.drawer-fit.mount's way).
import assert from 'node:assert/strict';
import test from 'node:test';
import { compileMount } from '../test/mount.ts';

let compilation: ReturnType<typeof compileMount> | undefined;
const compiledHub = () => compilation ??= compileMount(new URL('./Hub.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<ReturnType<typeof compiledHub>>['mount']>>;
async function flush(app: App, n = 12) { for (let i = 0; i < n; i++) await app.flush(); }

const counts = { todo: 1, doing: 0, review: 0, done: 0, total: 1 };
const issue = { id: 1, title: 'one', body: '', status: 'todo', assignee: '', created_by: 'human', notes: [] };
const PAGE = '<form><textarea name=note></textarea><button data-tmm-send="@alice take this">Send it</button></form>';
const page = (rev: number) => ({ rev, by: 'alice', at: 1000, html: PAGE, dir: `/fixture/.tmm/dashboard/${rev}`, base: `/dl/s/9999999999/1.2/sig/L2Y/.tmm/dashboard/${rev}/`, scope: { url: `http://gw.test/dl/s/9999999999/1.2/sig/L2Y/.tmm/dashboard/${rev}/`, prefix: 'http://gw.test/dl/s/' } });

async function mountHub(context: test.TestContext, over: Record<string, unknown> = {}) {
  const observers: { cb: (e: unknown[]) => void; els: Element[] }[] = [];
  let width = 1234;
  const projects = ['fixture', 'other'].map((s) => ({ project: { id: s, name: s, session: s, path: `/${s}`, room: `proj:${s}` }, live: true, slots: [] }));
  const app = await (await compiledHub()).mount(context, {
    props: { visible: true, mobile: false, openFilesTab: () => undefined },
    setup(window) {
      window.Element.prototype.getAnimations = () => [];
      window.HTMLCanvasElement.prototype.getContext = (() => null) as never;
      window.localStorage.setItem('tmux_hub_sidebar', '1');
      window.localStorage.setItem('tmux_drawer_dash_folded', '1'); // the status block folded above the page (#150)
      window.history.back = () => { for (const f of window.document.querySelectorAll('iframe')) { const d = (f as HTMLIFrameElement).contentDocument; if (d?.location.hash.startsWith('#tmm-link-')) (f as HTMLIFrameElement).contentWindow!.location.hash = ''; } };
      window.ResizeObserver = class { cb: (e: unknown[]) => void; els: Element[] = []; constructor(cb: (e: unknown[]) => void) { this.cb = cb; observers.push(this); } observe(el: Element) { this.els.push(el); this.cb([{ target: el, contentRect: { width, height: 700 } }]); } unobserve() {} disconnect() {} } as never;
    },
    modules: [{
      projectList: async () => ({ projects }), boardCounts: async () => ({ counts: { fixture: counts, other: counts } }), askCounts: async () => ({ counts: {} }),
      listSessionsWithPanes: async () => ({ panes: [] }), hubRooms: async () => ({ rooms: {}, states: {} }), hubUnread: async () => ({ rooms: {}, marks: {} }), hubRead: async () => ({ rooms: {} }),
      registryList: async () => ({ agents: [] }), teamsList: async () => ({ teams: [] }),
      hubAgents: async () => ({ agents: [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }] }),
      hubLog: async () => ({ messages: [], has_more: false }), hubActivity: async () => ({ events: [], has_more: false }),
      addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined, addAgentRenamedListener: () => undefined, removeAgentRenamedListener: () => undefined,
      getCaps: () => ['board_dispatch', 'spawn_join', 'agent_team', 'dashboard', 'dashboard_page', 'page_actions'], onCaps: () => undefined,
      boardList: async () => ({ issues: [issue] }), boardGet: async () => issue,
      dashboard: async (s: string) => ({ session: s, asks: [], board: { counts, oldest_doing: null }, agents: [], stopped: 0, finished: [], labels: [], generated_at: 1, page: { rev: 1, by: 'alice', at: 1000 } }),
      pageLoad: async (_s: string, rev?: number) => page(rev ?? 1),
      hubPost: async () => ({}),
      fsList: async () => ({ entries: [] }), fsCwd: async () => ({ path: '/fixture' }), getPrefs: async () => ({}), setPref: async () => ({}), getBookmarks: async () => ({ bookmarks: [] }), gitCmd: async () => ({ code: 1 }),
      ...over,
    }],
  });
  const resize = async (w: number) => { width = w; for (const o of observers) o.cb(o.els.map((target) => ({ target, contentRect: { width: w, height: 700 } }))); await flush(app); };
  await flush(app);
  for (let i = 0; i < 12 && !app.document.querySelector('.h1-text')?.textContent; i++) await app.flush();
  return { app, resize };
}
const headBtn = (app: App, label: string) => app.document.querySelector<HTMLButtonElement>(`.page-head [aria-label="${label}"]`)!;
const frame = (app: App) => app.document.querySelector<HTMLIFrameElement>('.drawer .page-frame');
function inject(app: App) {
  const f = frame(app)!;
  const prepared = new app.window.DOMParser().parseFromString(f.getAttribute('srcdoc')!, 'text/html');
  f.contentDocument!.body.innerHTML = prepared.body.innerHTML;
  f.dispatchEvent(new app.window.Event('load'));
  return f.contentDocument!;
}

test('the drawer\u2019s page: an action under the folded status block is confirmed and sent once (#112 (6))', { timeout: 60000 }, async (context) => {
  const posts: [string, string][] = [];
  const { app } = await mountHub(context, { hubPost: async (s: string, b: string) => { posts.push([s, b]); return {}; } });
  try {
    headBtn(app, 'Board').click(); await flush(app, 20);
    assert.equal(app.document.querySelector<HTMLDetailsElement>('.drawer details.dash-block')?.open, false, 'control: the status block is folded');
    const d = inject(app);
    (d.querySelector('[name=note]') as HTMLTextAreaElement).value = 'by Friday';
    frame(app)!.contentWindow!.location.hash = new URL(d.querySelector('[data-tmm-act="0"]')!.getAttribute('href')!).hash;
    await app.advance(600); await flush(app);
    const dlg = [...app.document.querySelectorAll('.dlg')].find((e) => e.querySelector('.dlg-detail'))!;
    assert.equal(dlg.querySelector('.dlg-note')?.textContent, 'To @alice');
    assert.equal(dlg.querySelector('.dlg-detail')?.textContent, '@alice take this\nnote: by Friday');
    [...dlg.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].at(-1)!.click(); await flush(app);
    assert.deepEqual(posts, [['fixture', '@alice take this\nnote: by Friday']]);
  } finally { await app.close(); }
});

test('a typed field in the drawer\u2019s page survives the drawer no longer being drawn, and comes back into the same revision (#112, leader note 1)', { timeout: 60000 }, async (context) => {
  const asked: (number | undefined)[] = [];
  const { app, resize } = await mountHub(context, { pageLoad: async (_s: string, rev?: number) => { asked.push(rev); return page(rev ?? 1); } });
  try {
    headBtn(app, 'Board').click(); await flush(app, 20);
    const d = inject(app);
    (d.querySelector('[name=note]') as HTMLTextAreaElement).value = 'half a thought';
    await app.advance(1100); await flush(app);
    await resize(600); // 600 - 324 < 320: not drawn beside the chat (#132)
    assert.equal(app.document.querySelector('.drawer .board-body'), null, 'control: narrowed, the drawer is not drawn and its board is gone');
    asked.length = 0;
    await resize(1234);
    assert.ok(frame(app), 'widened: the drawer\u2019s board and its page again');
    assert.deepEqual(asked, [1], 'the revision the text was typed into');
    const back = inject(app);
    assert.equal((back.querySelector('[name=note]') as HTMLTextAreaElement).value, 'half a thought', 'written back by name');
  } finally { await app.close(); }
});

test('the drawer\u2019s kept text never goes into another revision: gone, the newest loads and the page says so (#112 (3))', { timeout: 60000 }, async (context) => {
  let rev = 1;
  const { app, resize } = await mountHub(context, {
    dashboard: async (s: string) => ({ session: s, asks: [], board: { counts, oldest_doing: null }, agents: [], stopped: 0, finished: [], labels: [], generated_at: 1, page: { rev, by: 'alice', at: 1000 } }),
    pageLoad: async (_s: string, want?: number) => (want != null && want !== rev ? { gone: true } : page(rev)),
  });
  try {
    headBtn(app, 'Board').click(); await flush(app, 20);
    const d = inject(app);
    (d.querySelector('[name=note]') as HTMLTextAreaElement).value = 'gone soon';
    await app.advance(1100); await flush(app);
    await resize(600); // 600 - 324 < 320: not drawn beside the chat (#132)
    rev = 2; // republished, and revision 1 collected, while the drawer was not drawn
    await resize(1234);
    assert.match(app.document.querySelector('.drawer .page-sec')?.textContent ?? '', /The page you were filling in was replaced; what you typed could not be kept\./u);
    const now = inject(app);
    assert.equal((now.querySelector('[name=note]') as HTMLTextAreaElement).value, '', 'nothing written into revision 2');
  } finally { await app.close(); }
});

// F2 (validator note 14): the drawer torn down at once keeps the LATEST keystroke, read
// synchronously in the teardown, whether or not the page clock had read an older value.
for (const cached of [false, true]) test(`the drawer's unmount keeps the latest typed text${cached ? ' over what the page clock last read' : ''} (#112 F2)`, { timeout: 60000 }, async (context) => {
  const { app, resize } = await mountHub(context);
  try {
    headBtn(app, 'Board').click(); await flush(app, 20);
    const d = inject(app);
    const field = d.querySelector('[name=note]') as HTMLTextAreaElement;
    if (cached) { field.value = 'old value'; await app.advance(1100); await flush(app); }
    field.value = 'latest keystroke';
    await resize(600);
    assert.equal(frame(app), null, 'control: the drawer is torn down');
    await resize(1234);
    assert.equal((inject(app).querySelector('[name=note]') as HTMLTextAreaElement).value, 'latest keystroke');
  } finally { await app.close(); }
});
