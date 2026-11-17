import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

// Board #112 (leader note 4): a project page's button or form PROPOSES a message to an agent,
// always confirmed with its exact text and every recipient. Mounted in the Board as App and the
// Hub drawer mount it. jsdom loads no srcdoc: the prepared document's body is put into the frame
// and its load event fired, as the #111 tests do; the activation is the frame's hash, as a click
// on the rewritten element makes it (measured in Chromium and WebKit in the rig).
const compiled = compileMount(new URL('./Board.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function flush(app: App) { for (let i = 0; i < 10; i++) await app.flush(); }

const counts = { todo: 1, doing: 0, review: 0, done: 0, total: 1 };
const dash = (rev = 1) => ({
  session: 'fixture', asks: [], board: { counts, oldest_doing: null }, agents: [], stopped: 0, finished: [],
  labels: [{ agent: 'dev', label: 'robin', aliases: [] }], generated_at: 1, page: { rev, by: 'dev', at: 1_000 },
});
const PAGE = '<form><input name=mix value="4"><textarea name=note></textarea>'
  + '<button data-tmm-send="@robin approve the mix">Approve</button></form>'
  + '<a data-tmm-send="@stranger go">Stranger</a><a href="tmm:issue/1">issue one</a>';
const loaded = (rev: number, html = PAGE) => ({
  rev, by: 'dev', at: 1_000, html, dir: `/w/.tmm/dashboard/${rev}`, base: `/dl/s/9999999999/1.2/sig/L3c/.tmm/dashboard/${rev}/`,
  scope: { url: `http://gw.test/dl/s/9999999999/1.2/sig/L3c/.tmm/dashboard/${rev}/`, prefix: 'http://gw.test/dl/s/' },
});
const issue = { id: 1, title: 'one', body: '', status: 'todo', assignee: '', created_by: 'human', notes: [] };

// The login's capabilities, as the server scope observes them (Board's `onCaps`): a door may take
// page_actions away, a reconnect to a server without it (round 2, F8).
const ALL_CAPS = ['board_dispatch', 'dashboard', 'dashboard_page', 'page_actions'];
let capsNow = ALL_CAPS;
let capsChanged: ((caps: string[]) => void) | null = null;
function rpc(extra: Record<string, (...args: any[]) => unknown> = {}) {
  capsNow = ALL_CAPS; capsChanged = null;
  return {
    getCaps: () => capsNow, onCaps: (fn: (caps: string[]) => void) => { capsChanged = fn; },
    addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
    projectList: async () => ({ projects: ['fixture', 'other'].map((s) => ({ project: { id: s, session: s, name: s, room: `proj:${s}` }, live: true })) }),
    hubRooms: async () => ({ rooms: {} }), boardCounts: async () => ({ counts: { fixture: counts, other: counts } }), askCounts: async () => ({ counts: {} }),
    hubAgents: async () => ({ agents: [{ name: 'dev', managed: true }, { name: 'qa', managed: true }], labels: [{ agent: 'dev', label: 'robin', aliases: [] }] }),
    boardList: async () => ({ issues: [issue] }), boardGet: async () => issue,
    dashboard: async () => dash(), hubLog: async () => ({ messages: [], has_more: false }), hubUnread: async () => ({ rooms: {}, marks: {} }),
    pageLoad: async (_s: string, rev?: number) => loaded(rev ?? 1),
    hubPost: async () => ({}),
    ...extra,
  };
}
const setup = () => (w: any) => {
  w.Element.prototype.getAnimations = () => [];
  // jsdom keeps no joint history for a frame: its back is what Chromium and WebKit measured
  // (#111 note 19): the frame's fragment entry is popped, the frame's hash returns.
  w.history.back = () => { for (const f of w.document.querySelectorAll('iframe')) { const d = f.contentDocument; if (d?.location.hash.startsWith('#tmm-link-')) f.contentWindow.location.hash = ''; } };
};
const frame = (app: App) => app.document.querySelector<HTMLIFrameElement>('.page-frame')!;
/** The prepared document into the frame, then its load: what a real frame does with the srcdoc. */
function inject(app: App) {
  const f = frame(app);
  const prepared = new app.window.DOMParser().parseFromString(f.getAttribute('srcdoc')!, 'text/html');
  f.contentDocument!.body.innerHTML = prepared.body.innerHTML;
  f.dispatchEvent(new app.window.Event('load'));
  return f.contentDocument!;
}
/** A click on action k (or on the link whose table entry is `href`): the frame's hash moves to its fragment. */
async function activate(app: App, which: { act: number } | { href: string }) {
  const d = frame(app).contentDocument!;
  const el = 'act' in which ? d.querySelector(`[data-tmm-act="${which.act}"]`)! : [...d.querySelectorAll('a')].find((a) => a.textContent === which.href)!;
  frame(app).contentWindow!.location.hash = new URL(el.getAttribute('href')!).hash;
  await app.advance(600); await flush(app);
}
const dialog = (app: App) => [...app.document.querySelectorAll('.dlg')].find((d) => d.querySelector('.dlg-detail'));
const lines = (app: App) => [...app.document.querySelectorAll('.page-sec .page-meta')].map((e) => e.textContent ?? '');
const sendBtn = (app: App) => [...dialog(app)!.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].at(-1)!;
const pick = async (app: App, name: string) => { [...app.document.querySelectorAll<HTMLElement>('.proj-row, .side-row')].find((r) => r.textContent?.includes(name))!.click(); await flush(app); };

test('an action shows the exact text and every recipient; Send posts it once and acknowledges only what it sent (#112, round 3 R1)', async (context) => {
  const posts: [string, string][] = [];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ hubPost: async (s: string, b: string) => { posts.push([s, b]); return {}; } })] });
  try {
    await flush(app);
    const d = inject(app);
    (d.querySelector('[name=mix]') as HTMLInputElement).value = '5';
    (d.querySelector('[name=note]') as HTMLTextAreaElement).value = 'louder, tell @qa';
    await activate(app, { act: 0 });
    const dlg = dialog(app)!;
    assert.ok(dlg, 'the app\u2019s one confirm, outside the frame');
    assert.equal(dlg.querySelector('.dlg-note')?.textContent, 'To @robin, @qa', 'every recipient the post reaches, the field\u2019s @qa included, by label');
    assert.equal(dlg.querySelector('.dlg-detail')?.textContent, '@robin approve the mix\nmix: 5\nnote: louder, tell @qa', 'the exact text, verbatim');
    assert.equal(posts.length, 0, 'nothing is sent before Send');
    // The fields typed after the gesture cannot change what is sent.
    (d.querySelector('[name=mix]') as HTMLInputElement).value = '9';
    sendBtn(app).click(); await flush(app);
    assert.deepEqual(posts, [['fixture', '@robin approve the mix\nmix: 5\nnote: louder, tell @qa']]);
    assert.equal(dialog(app), undefined, 'closed after the send');
    // Round 3 (reviewer R4): the result line names recipients as the dialog did, by label.
    // Old: 'Sent to @dev, @qa.'.
    assert.ok(lines(app).includes('Sent to @robin, @qa.'), JSON.stringify(lines(app)));
    // Round 3 (reviewer R1): a Send acknowledges exactly what it sent. Old: 'the snapshot moved
    // to what was on the page at the send, so leaving asks nothing', which made mix: 9 (typed
    // after the gesture, never sent) clean and lost it. New: mix is still an edit, so leaving asks.
    await pick(app, 'other');
    assert.ok((app.document.body.textContent ?? '').includes('What you typed in the project page will be lost'), 'the unsent edit is asked about');
  } finally { await app.close(); }
});

test('refused on the assembled text: a line under the header, no dialog, nothing sent (#112)', async (context) => {
  const posts: string[] = [];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ hubPost: async (_s: string, b: string) => { posts.push(b); return {}; } })] });
  try {
    await flush(app);
    inject(app);
    await activate(app, { act: 1 });
    assert.equal(dialog(app), undefined);
    assert.ok(lines(app).some((l) => l.includes('Not sent: the page names stranger')), JSON.stringify(lines(app)));
    const d = frame(app).contentDocument!;
    (d.querySelector('[name=note]') as HTMLTextAreaElement).value = 'and @nobody';
    await activate(app, { act: 0 });
    assert.equal(dialog(app), undefined);
    assert.ok(lines(app).some((l) => l.includes('also names @nobody')), JSON.stringify(lines(app)));
    assert.equal(posts.length, 0);
  } finally { await app.close(); }
});

test('one at a time, and the dialog closes unsent when its owner goes (#112, owned operation)', async (context) => {
  const posts: string[] = [];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
    hubPost: async (_s: string, b: string) => { posts.push(b); return {}; },
  })] });
  try {
    await flush(app);
    inject(app);
    await activate(app, { act: 0 });
    assert.ok(dialog(app));
    const text = dialog(app)!.querySelector('.dlg-detail')!.textContent;
    (frame(app).contentDocument!.querySelector('[name=mix]') as HTMLInputElement).value = '7';
    await activate(app, { act: 0 });
    assert.equal(app.document.querySelectorAll('.dlg-detail').length, 1, 'one confirm');
    assert.equal(dialog(app)!.querySelector('.dlg-detail')!.textContent, text, 'a second activation while the confirm stands is dropped: its envelope stays');

    // The host hidden (another tab, the drawer closed): closed, and coming back revives nothing.
    await app.setProps({ visible: false }); await flush(app);
    assert.equal(dialog(app), undefined, 'hidden: closed without sending');
    await app.setProps({ visible: true }); await flush(app);
    assert.equal(dialog(app), undefined, 'away and back: still closed');
    // A project switch closes it too (nothing edited, so the Board's guard does not ask first).
    (frame(app).contentDocument!.querySelector('[name=mix]') as HTMLInputElement).value = '4';
    await app.advance(1100); await flush(app); // the page clock reads the page as unedited
    await activate(app, { act: 0 });
    assert.ok(dialog(app), 'control: a new gesture opens a new confirm');
    await app.setProps({ session: 'other' }); await flush(app);
    assert.equal(dialog(app), undefined, 'another project: closed without sending');
    assert.equal(posts.length, 0);
  } finally { await app.close(); }
});

test('a Send in flight when its owner goes has been sent once: its result is dropped and nothing is sent again (#112)', async (context) => {
  const posts: string[] = [];
  let release!: (v: unknown) => void;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
    hubPost: (_s: string, b: string) => { posts.push(b); return new Promise((ok) => { release = ok; }); },
  })] });
  try {
    await flush(app);
    inject(app);
    await activate(app, { act: 0 });
    sendBtn(app).click(); await flush(app);
    sendBtn(app).click(); await flush(app);
    assert.equal(posts.length, 1, 'a second Send while in flight sends nothing');
    await app.setProps({ visible: false }); await flush(app);
    release({}); await flush(app);
    await app.setProps({ visible: true }); await flush(app);
    assert.equal(dialog(app), undefined);
    assert.ok(!lines(app).some((l) => l.startsWith('Sent')), 'the result of a retired send is dropped');
    assert.equal(posts.length, 1, 'and it is never sent again');
  } finally { await app.close(); }
});

test('a failed Send keeps the confirm with its error; Send again posts once more (#112)', async (context) => {
  let n = 0;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
    hubPost: async () => { n++; if (n === 1) throw new Error('socket closed'); return {}; },
  })] });
  try {
    await flush(app);
    inject(app);
    await activate(app, { act: 0 });
    sendBtn(app).click(); await flush(app);
    assert.match(dialog(app)?.querySelector('.dlg-error')?.textContent ?? '', /socket closed/u);
    sendBtn(app).click(); await flush(app);
    assert.equal(n, 2);
    assert.equal(dialog(app), undefined);
  } finally { await app.close(); }
});

test('a tmm:issue/N link opens that issue in this host\u2019s Board (#112)', async (context) => {
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc()] });
  try {
    await flush(app);
    inject(app);
    await activate(app, { href: 'issue one' });
    assert.match(app.document.querySelector('.detail')?.textContent ?? '', /#1/u, 'the issue opened');
  } finally { await app.close(); }
});

// The kept fields across the drawer's unmount are Hub.drawer-board.mount's #112 rows: each mount here
// is its own module realm, so only one mount can show a remount.

// The owned operation's first await is the roster read before the dialog: each door while it is
// held, then its answer lands (testing.md § the door table; leader note 4 (4)).
for (const [door, act] of [
  ['the host hidden', async (app: App) => { await app.setProps({ visible: false }); await flush(app); await app.setProps({ visible: true }); await flush(app); }],
  ['another project', async (app: App) => { await app.setProps({ session: 'other' }); await flush(app); }],
] as const) {
  test(`the roster read before the dialog: ${door} while it is held retires the gesture (#112)`, async (context) => {
    let release!: (v: unknown) => void;
    let held = false;
    const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
      hubAgents: () => (held ? new Promise((ok) => { release = ok; }) : Promise.resolve({ agents: [{ name: 'dev', managed: true }], labels: [] })),
    })] });
    try {
      await flush(app);
      inject(app);
      held = true;
      await activate(app, { act: 0 });
      assert.ok(release, 'control: the roster read is held');
      await act(app);
      release({ agents: [{ name: 'dev', managed: true }], labels: [{ agent: 'dev', label: 'robin', aliases: [] }] }); await flush(app);
      assert.equal(dialog(app), undefined, 'no dialog for a retired gesture');
      assert.ok(!lines(app).some((l) => l.startsWith('Not sent') || l.startsWith('The action')), 'and no line');
    } finally { await app.close(); }
  });
}

test('a newer gesture while the first roster read is held: only the newer one opens a dialog (#112)', async (context) => {
  const releases: ((v: unknown) => void)[] = [];
  let held = false;
  const roster = { agents: [{ name: 'dev', managed: true }], labels: [{ agent: 'dev', label: 'robin', aliases: [] }] };
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
    hubAgents: () => (held ? new Promise((ok) => { releases.push(ok); }) : Promise.resolve(roster)),
  })] });
  try {
    await flush(app);
    const d = inject(app);
    held = true;
    (d.querySelector('[name=mix]') as HTMLInputElement).value = 'first';
    await activate(app, { act: 0 });
    (d.querySelector('[name=mix]') as HTMLInputElement).value = 'second';
    await activate(app, { act: 0 });
    assert.equal(releases.length, 2, 'control: two gestures, two held reads');
    releases[1]!(roster); await flush(app);
    releases[0]!(roster); await flush(app);
    assert.equal(app.document.querySelectorAll('.dlg-detail').length, 1);
    assert.match(dialog(app)!.querySelector('.dlg-detail')!.textContent ?? '', /mix: second/u, 'the newer gesture\u2019s envelope, never the older one');
  } finally { await app.close(); }
});

// ── Round 1 (validator note 14, leader note 15) ──
// F1: the action is OWNED FROM THE GESTURE: its token is minted when the watcher first sees the
// activation, before the history step. A host that goes before the activation is routed retires it,
// whether or not it comes back first (validator's probe, both directions).
for (const back of [false, true]) test(`a click seen before the host went never proposes or sends${back ? ', even when the host came back before the route' : ''} (#112 F1)`, async (context) => {
  const posts: string[] = [];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ hubPost: async (_s: string, b: string) => { posts.push(b); return {}; } })] });
  try {
    await flush(app);
    const d = inject(app);
    frame(app).contentWindow!.location.hash = new URL(d.querySelector('[data-tmm-act="0"]')!.getAttribute('href')!).hash;
    await app.advance(50); // the watcher has seen it; its history step is pending
    await app.setProps({ visible: false }); await flush(app);
    if (back) { await app.setProps({ visible: true }); await flush(app); }
    await app.advance(600); await flush(app);
    if (dialog(app)) { sendBtn(app).click(); await flush(app); }
    assert.equal(dialog(app), undefined, 'no late dialog');
    assert.equal(posts.length, 0, 'nothing sent');
  } finally { await app.close(); }
});

// F1 + S1: Refresh (with its Discard) is the person's newer intent: a held roster read of an
// action begun before it ends in nothing (validator's probe).
test('Refresh and its Discard retire a pending action: its late roster answer opens no dialog (#112 S1)', async (context) => {
  let release!: (v: unknown) => void;
  let hold = false;
  let rev = 1;
  const roster = { agents: [{ name: 'dev', managed: true }], labels: [{ agent: 'dev', label: 'robin', aliases: [] }] };
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
    hubAgents: () => (hold ? new Promise((ok) => { release = ok; }) : Promise.resolve(roster)), dashboard: async () => dash(rev), pageLoad: async () => loaded(rev),
  })] });
  try {
    await flush(app);
    const d = inject(app);
    (d.querySelector('[name=mix]') as HTMLInputElement).value = '7';
    hold = true;
    await activate(app, { act: 0 });
    assert.ok(release, 'control: the roster read is held');
    const late = release;
    rev = 2;
    await app.advance(20000); await flush(app);
    app.document.querySelector<HTMLButtonElement>('.page-refresh')!.click(); await flush(app);
    [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].at(-1)!.click(); await flush(app);
    late(roster); await flush(app);
    assert.equal(dialog(app), undefined, 'Refresh is a newer intent than the old action');
  } finally { await app.close(); }
});

// F4: the post carries the confirmed set; a server that reaches another set now sends nothing and
// names it; the dialog shows the new set to confirm again.
test('the confirmed recipients travel with the post; a changed set is confirmed again (#112 F4)', async (context) => {
  const calls: unknown[][] = [];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
    hubPost: async (...args: unknown[]) => { calls.push(args); return calls.length === 1 ? { recipients_changed: ['dev', 'qa'] } : { seq: 9 }; },
  })] });
  try {
    await flush(app);
    inject(app);
    await activate(app, { act: 0 });
    assert.equal(dialog(app)!.querySelector('.dlg-note')?.textContent, 'To @robin');
    sendBtn(app).click(); await flush(app);
    assert.equal(JSON.stringify(calls[0]), JSON.stringify(['fixture', '@robin approve the mix\nmix: 4\nnote: ', 'human', null, ['dev']]), 'the text and the set the person confirmed');
    assert.equal(dialog(app)!.querySelector('.dlg-note')?.textContent, 'To @robin, @qa', 'the set the server would reach now');
    assert.match(dialog(app)!.querySelector('.dlg-error')?.textContent ?? '', /nothing was sent/u);
    sendBtn(app).click(); await flush(app);
    assert.equal(JSON.stringify(calls[1]![4]), '["dev","qa"]', 'confirmed again: the new set');
    assert.equal(dialog(app), undefined);
  } finally { await app.close(); }
});

// F6: the line is what hub_post answered: who was not reached and why; 'Sent' only for those reached.
test('an offline answer is said, never as Sent (#112 F6)', async (context) => {
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ hubPost: async () => ({ seq: 3, offline: [{ name: 'dev', why: 'stopped' }] }) })] });
  try {
    await flush(app);
    inject(app);
    await activate(app, { act: 0 });
    sendBtn(app).click(); await flush(app);
    assert.ok(!lines(app).some((l) => l.includes('Sent')), JSON.stringify(lines(app)));
    // Round 3 (R4): by label, as the dialog names it (old: '@dev was not reached (stopped).').
    assert.ok(lines(app).includes('@robin was not reached (stopped).'), JSON.stringify(lines(app)));
  } finally { await app.close(); }
});

test('an older server (no page_actions) is offered no action: the button stays inert (#112 F4)', async (context) => {
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ getCaps: () => ['board_dispatch', 'dashboard', 'dashboard_page'] })] });
  try {
    await flush(app);
    const d = inject(app);
    assert.equal(d.querySelectorAll('[data-tmm-act]').length, 0);
    assert.ok(d.querySelector('button'), 'the page\u2019s own button, inert');
  } finally { await app.close(); }
});

// Round 3 (reviewer R1): a Send acknowledges exactly what it sent: the controls whose lines
// entered the envelope, at their states at the gesture. Another form's edit, a field typed while
// the roster was read, and a newer revision adopted during preparation all stay unsent edits.
const TWO_FORMS = '<form><input name=mix value="4"><button data-tmm-send="@robin approve the mix">Approve</button></form>'
  + '<form><input name=other value="a"><button data-tmm-send="@robin other">Other</button></form>';
const asks = (app: App) => (app.document.body.textContent ?? '').includes('What you typed in the project page will be lost');
test('two forms edited, one sent: the other form\u2019s edit is still asked about (#112 R1)', async (context) => {
  const posts: string[] = [];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ pageLoad: async (_s: string, rev?: number) => loaded(rev ?? 1, TWO_FORMS), hubPost: async (_s: string, b: string) => { posts.push(b); return {}; } })] });
  try {
    await flush(app);
    const d = inject(app);
    (d.querySelector('[name=mix]') as HTMLInputElement).value = '5';
    (d.querySelector('[name=other]') as HTMLInputElement).value = 'b';
    await activate(app, { act: 0 });
    sendBtn(app).click(); await flush(app);
    assert.deepEqual(posts, ['@robin approve the mix\nmix: 5']);
    await pick(app, 'other');
    assert.ok(asks(app), 'the unsent form is still an edit');
  } finally { await app.close(); }
});
test('only the sent form edited: after Send the page is clean and leaving asks nothing (#112 R1, control)', async (context) => {
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ pageLoad: async (_s: string, rev?: number) => loaded(rev ?? 1, TWO_FORMS) })] });
  try {
    await flush(app);
    const d = inject(app);
    (d.querySelector('[name=mix]') as HTMLInputElement).value = '5';
    await activate(app, { act: 0 });
    sendBtn(app).click(); await flush(app);
    await pick(app, 'other');
    assert.ok(!asks(app), 'what was sent is acknowledged');
  } finally { await app.close(); }
});
test('a field typed while the roster was read is still an edit after Send (#112 R1)', async (context) => {
  let release: (() => void) | null = null;
  const roster = { agents: [{ name: 'dev', managed: true }], labels: [{ agent: 'dev', label: 'robin', aliases: [] }] };
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ pageLoad: async (_s: string, rev?: number) => loaded(rev ?? 1, TWO_FORMS), hubAgents: () => new Promise((ok) => { release = () => ok(roster); }) })] });
  try {
    await flush(app);
    const d = inject(app);
    await activate(app, { act: 0 });
    assert.ok(release, 'control: the roster read is held');
    (d.querySelector('[name=mix]') as HTMLInputElement).value = '6'; // after the gesture froze mix: 4
    (release as (() => void) | null)!(); await flush(app);
    sendBtn(app).click(); await flush(app);
    await pick(app, 'other');
    assert.ok(asks(app), 'mix: 6 was not sent, so it is still an edit');
  } finally { await app.close(); }
});

// Board #162 (reviewer R5 on #112): a Send acknowledges the sent form's whole state, its unchecked
// boxes and radios too (they give no line, but their state is part of what the form said). Before,
// only the controls with a line were acknowledged: the radio left unchecked kept its load-time
// "checked", so the page stayed edited after the Send, asked on leaving and held a newer revision.
const CHOICES = '<form><label><input type=radio name=pick value=A checked>A</label><label><input type=radio name=pick value=B>B</label>'
  + '<label><input type=checkbox name=urgent value=yes checked>urgent</label>'
  + '<button data-tmm-send="@robin choose">Choose</button></form>';
for (const [what, change, line] of [
  ['a radio group changed A to B', (d: Document) => { (d.querySelector('[name=pick][value=B]') as HTMLInputElement).checked = true; }, '@robin choose\npick: B\nurgent: yes'],
  ['a box unticked', (d: Document) => { (d.querySelector('[name=urgent]') as HTMLInputElement).checked = false; }, '@robin choose\npick: A'],
] as const) test(`${what}, sent: the page is clean, leaving asks nothing and a newer revision is adopted (#162)`, async (context) => {
  const posts: string[] = [];
  let rev = 1;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
    dashboard: async () => dash(rev), pageLoad: async (_s: string, want?: number) => loaded(want ?? rev, CHOICES),
    hubPost: async (_s: string, b: string) => { posts.push(b); return {}; },
  })] });
  try {
    await flush(app);
    change(inject(app));
    await activate(app, { act: 0 });
    sendBtn(app).click(); await flush(app);
    assert.deepEqual(posts, [line], 'control: the lines keep their checked filter');
    rev = 2; await app.advance(20000); await flush(app);
    assert.equal(app.document.querySelector('.page-refresh'), null, 'the newer revision is adopted, not held behind an edit');
    await pick(app, 'other');
    assert.ok(!asks(app), 'what was sent is acknowledged, unchecked controls included');
  } finally { await app.close(); }
});

test('a newer revision adopted during preparation: nothing of it is marked clean by the Send (#112 R1)', async (context) => {
  const posts: string[] = [];
  let release: (() => void) | null = null;
  let rev = 1;
  const roster = { agents: [{ name: 'dev', managed: true }], labels: [{ agent: 'dev', label: 'robin', aliases: [] }] };
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
    dashboard: async () => dash(rev), pageLoad: async (_s: string, want?: number) => loaded(want ?? rev, TWO_FORMS),
    hubAgents: () => new Promise((ok) => { release = () => ok(roster); }),
    hubPost: async (_s: string, b: string) => { posts.push(b); return {}; },
  })] });
  try {
    await flush(app);
    inject(app);
    await activate(app, { act: 0 });
    assert.ok(release, 'control: the roster read is held');
    rev = 2; await app.advance(20000); await flush(app); // the page is clean: the newer revision is adopted
    const d2 = inject(app);
    assert.equal(app.document.querySelector('.page-refresh'), null, 'control: adopted, not offered');
    (d2.querySelector('[name=mix]') as HTMLInputElement).value = '7';
    (release as (() => void) | null)!(); await flush(app);
    assert.ok(dialog(app), 'control: the action, frozen at the gesture on revision 1, is confirmed');
    sendBtn(app).click(); await flush(app);
    assert.deepEqual(posts, ['@robin approve the mix\nmix: 4'], 'what the gesture froze');
    await pick(app, 'other');
    assert.ok(asks(app), 'the edit in the new revision is still an edit');
  } finally { await app.close(); }
});

// Round 2 (validator's HOLD at 7124e1f0, F8): a page loaded while the server had page_actions, then a
// reconnect to one without it. At the gesture and at Send the capability is read live: nothing is
// posted, no dialog, and the line says the server cannot confirm recipients.
for (const when of ['before the gesture', 'with the confirm open'] as const) test(`the server losing page_actions ${when}: nothing posted, the line says why (#112 F8)`, async (context) => {
  const posts: string[] = [];
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({ hubPost: async (_s: string, b: string) => { posts.push(b); return { seq: 1 }; } })] });
  const lose = async () => { capsNow = ['board_dispatch', 'dashboard', 'dashboard_page']; capsChanged!(capsNow); await flush(app); };
  try {
    await flush(app);
    inject(app);
    if (when === 'before the gesture') await lose();
    await activate(app, { act: 0 });
    if (when === 'with the confirm open') { assert.ok(dialog(app), 'control: the confirm'); await lose(); if (dialog(app)) { sendBtn(app).click(); await flush(app); } }
    assert.deepEqual(posts, [], 'nothing posted');
    assert.equal(dialog(app), undefined, 'no dialog');
    assert.ok(lines(app).some((l) => /cannot confirm who an action reaches/u.test(l)), JSON.stringify(lines(app)));
  } finally { await app.close(); }
});

// S1 (validator note 14, leader note 15): the DOOR TABLE of the owned action (testing.md § Rules for
// the next async operation). Phases: 'settle' (seen, its history step pending, before any await),
// 'roster' (the roster read before the dialog held), 'send' (the post held). Doors: the host hidden,
// hidden and shown again, another project, another project and back, the server losing page_actions
// (round 2, F8), the section unmounted, Refresh with its Discard. Ends: the held step answers or
// fails. In every row nothing is sent after the door and no line or dialog speaks for the retired
// action. The server CHANGING (another api) and the same-update orders (a change TO the owner a
// token was minted for, either order first) are the owned-token helper's rows (core/
// owned-token.test.ts), bound to this section by ProjectPage.actions.source.test.ts.
type Door = (app: App) => Promise<void>;
const DOORS: [string, Door][] = [
  ['the host hidden', async (app) => { await app.setProps({ visible: false }); await flush(app); }],
  ['hidden and shown again', async (app) => { await app.setProps({ visible: false }); await flush(app); await app.setProps({ visible: true }); await flush(app); }],
  ['another project', async (app) => { await app.setProps({ session: 'other' }); await flush(app); assert.equal(app.document.querySelector('.page-head h1')?.textContent, 'other', 'control: the project switched'); }],
  ['another project and back', async (app) => { await app.setProps({ session: 'other' }); await flush(app); await app.setProps({ session: 'fixture' }); await flush(app); }],
  ['the server lost page_actions', async (app) => { capsNow = ['board_dispatch', 'dashboard', 'dashboard_page']; assert.ok(capsChanged, 'control: the scope observes the caps'); capsChanged!(capsNow); await flush(app); }],
  ['the section unmounted', async (app) => { await app.unmount(); }],
  ['Refresh, then Discard', async (app) => {
    app.document.querySelector<HTMLButtonElement>('.page-refresh')!.click(); await flush(app);
    const discard = [...app.document.querySelectorAll('.dlg')].find((d) => !d.querySelector('.dlg-detail'))?.querySelector<HTMLButtonElement>('.dlg-actions button:last-child');
    discard?.click(); await flush(app);
  }],
];
for (const phase of ['settle', 'roster', 'send'] as const) for (const [door, act] of DOORS) for (const end of phase === 'settle' ? ['answer'] as const : ['answer', 'error'] as const) {
  test(`door table: ${door} during ${phase}, late ${end} (#112 S1)`, async (context) => {
    const posts: string[] = [];
    let releaseRoster: ((ok: boolean) => void) | null = null, releaseSend: ((ok: boolean) => void) | null = null;
    let rev = 1;
    const roster = { agents: [{ name: 'dev', managed: true }], labels: [{ agent: 'dev', label: 'robin', aliases: [] }] };
    const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc({
      dashboard: async () => dash(rev), pageLoad: async (_s: string, want?: number) => loaded(want ?? rev),
      hubAgents: () => (phase === 'roster' ? new Promise((ok, no) => { releaseRoster = (y) => (y ? ok(roster) : no(new Error('roster down'))); }) : Promise.resolve(roster)),
      hubPost: (_s: string, b: string) => { posts.push(b); return phase === 'send' ? new Promise((ok, no) => { releaseSend = (y) => (y ? ok({ seq: 1 }) : no(new Error('socket closed'))); }) : Promise.resolve({ seq: 1 }); },
    })] });
    try {
      await flush(app);
      const d = inject(app);
      // An edit for the Refresh rows only (so Refresh asks Discard); elsewhere the page is clean, so the
      // Board's own discard question does not stand in front of a project switch.
      if (door.startsWith('Refresh')) { (d.querySelector('[name=mix]') as HTMLInputElement).value = '7'; rev = 2; await app.advance(20000); await flush(app); assert.ok(app.document.querySelector('.page-refresh'), 'control: a newer page offered'); }
      frame(app).contentWindow!.location.hash = new URL(d.querySelector('[data-tmm-act="0"]')!.getAttribute('href')!).hash;
      if (phase === 'settle') await app.advance(50);
      else { await app.advance(600); await flush(app); }
      if (phase === 'roster') assert.ok(releaseRoster, 'control: the roster read is held');
      if (phase === 'send') { assert.ok(dialog(app), 'control: the confirm'); sendBtn(app).click(); await flush(app); assert.ok(releaseSend, 'control: the post is held'); }
      const sentBefore = posts.length;
      await act(app);
      if (phase === 'settle') { await app.advance(600); await flush(app); }
      (releaseRoster as ((ok: boolean) => void) | null)?.(end === 'answer');
      (releaseSend as ((ok: boolean) => void) | null)?.(end === 'answer');
      await flush(app);
      if (dialog(app)) { sendBtn(app).click(); await flush(app); }
      assert.equal(posts.length, sentBefore, 'nothing sent after the door');
      assert.equal(dialog(app), undefined, 'no dialog for the retired action');
      assert.ok(!lines(app).some((l) => /^(Sent|Not sent|The action|@\S+ was not)/u.test(l)), `no line speaks for it: ${JSON.stringify(lines(app))}`);
    } finally { await app.close(); }
  });
}
