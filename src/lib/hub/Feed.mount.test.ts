import test from 'node:test';
import type { TestContext } from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { feedBlocks } from './hub.ts';

// Board #295 (validator P1): a run riding in its reply's bubble is part of
// the card, but reading it is not a tap on the message. A click on its head,
// a row, or "show all" must never open (or close) the message's action row.
const compiled = compileMount(new URL('./Feed.svelte', import.meta.url), []);

test('clicks inside a reply\u2019s run never reach the bubble; the bubble itself still opens its row (#295)', async (context) => {
  const tool = (ts: number, text: string) => ({ id: ts, ts, window: 'dev', kind: 'tool' as const, tool: 'Read', text });
  const blocks = feedBlocks([{ id: 'r', ts: 100, from: 'dev', body: 'fixed it' }],
    Array.from({ length: 8 }, (_, i) => tool(10 + i, `f${i}.rs`)), 'tools', (n) => n);
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'], stepsRows: 3,
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [],
  });
  try {
    const q = (s: string) => app.document.querySelector<HTMLElement>(s);
    const acts = () => app.document.querySelectorAll('.m-acts').length;
    for (let i = 0; i < 4; i++) await app.flush();
    q('.bubble .steps .s-head')!.click(); await app.flush();
    assert.ok(q('.bubble .steps.open'), 'the head unfolds the run');
    assert.equal(acts(), 0, 'the head is not a tap on the message');
    q('.bubble .steps .step')!.click(); await app.flush();
    assert.equal(acts(), 0, 'a row is not a tap on the message');
    q('.bubble .steps .s-all')!.click(); await app.flush();
    assert.equal(acts(), 0, '"show all" is not a tap on the message');
    q('.bubble .m-body')!.click(); await app.flush();
    assert.equal(acts(), 1, 'the words still open the action row');
  } finally { await app.close(); }
});

// Board #475 (owner 2026-10-28: "在工具调用栏里出现的路径，也支持直接点击预览"): a path in a tool call's
// argument is a path link of the SAME kind as one in a message: one recogniser, one href, one route.
test('a path in a tool row opens the Files preview through the same route as a path in a message (#475)', async (context) => {
  const tool = (ts: number, text: string) => ({ id: ts, ts, window: 'dev', kind: 'tool' as const, tool: 'Read', text });
  const blocks = feedBlocks([{ id: 'r', ts: 100, from: 'dev', body: 'see /a/b/notes.md when you can' }],
    [tool(10, '/a/b/notes.md'), tool(11, 'cd /a/b && wc -l w/uki.js 2>/dev/null'), tool(12, 'echo hi'), tool(13, 'curl https://example.com/x/y.js')], 'tools', (n) => n);
  const asked: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'], stepsRows: 8, onpath: (p: string) => asked.push(p),
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [],
  });
  try {
    const q = (s: string) => app.document.querySelector<HTMLElement>(s);
    const qa = (s: string) => [...app.document.querySelectorAll<HTMLAnchorElement>(s)];
    for (let i = 0; i < 4; i++) await app.flush();
    q('.bubble .steps .s-head')!.click(); await app.flush();
    assert.ok(q('.bubble .steps.open'), 'the run is open');
    const rows = qa('.bubble .steps .step');
    assert.equal(rows.length, 4);

    // the words stay words: a command, a redirect, a URL
    assert.deepEqual(qa('.bubble .steps .st-text a').map((a) => a.textContent), ['/a/b/notes.md', '/a/b', 'w/uki.js'], 'only the paths are links; 2>/dev/null and the URL are not');
    assert.equal(rows[2]!.querySelector('a'), null, 'a line with no path has no link');
    assert.equal(rows[3]!.querySelector('a'), null, 'a URL is not read as a path');
    assert.equal(rows[1]!.querySelector('.st-text')!.textContent, 'cd /a/b && wc -l w/uki.js 2>/dev/null', 'the row\u2019s text is unchanged');
    for (const a of qa('.bubble .steps .st-text a')) assert.ok(a.tabIndex >= 0, 'reachable from the keyboard');

    // a path in the message body, then the same path in a tool row: the same payload to the same router
    q('.bubble .m-body a')!.click(); await app.flush();
    qa('.bubble .steps .st-text a')[0]!.click(); await app.flush();
    assert.deepEqual(asked, ['/a/b/notes.md', '/a/b/notes.md'], 'the row routes exactly like the body');
    qa('.bubble .steps .st-text a')[1]!.click(); qa('.bubble .steps .st-text a')[2]!.click(); await app.flush();
    assert.deepEqual(asked.slice(2), ['/a/b', 'w/uki.js'], 'a directory and a workspace file, as written');

    // the click was the path\u2019s, not the message\u2019s: no action row opened, and a click on plain words does nothing new
    assert.equal(app.document.querySelectorAll('.m-acts').length, 0, 'a path in a row is not a tap on the message');
    rows[2]!.click(); await app.flush();
    assert.equal(asked.length, 4);
    assert.equal(app.document.querySelectorAll('.m-acts').length, 0);

    // a middle click routes too, as it does in a message
    qa('.bubble .steps .st-text a')[0]!.dispatchEvent(new app.window.MouseEvent('auxclick', { bubbles: true, cancelable: true, button: 1 }));
    await app.flush();
    assert.equal(asked.length, 5);
  } finally { await app.close(); }
});

// Board #100 (owner 2026-11-09: "这里的有中文的文件路径，好像有问题"): a path with CJK letters
// INSIDE it is one link over the whole path, in a tool row and in a message, and it opens that file.
// A .png reference in a message renders its picture through the server scope (ChatImage), so this
// fixture runs under one, with a transport that answers nothing.
const scoped = compileMount(new URL('./Feed.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
test('a path with a CJK file name is one link, in a tool row and in a message, and opens that file (#100)', async (context) => {
  const path = '/tmp/fontctl-preview-f6u3hm48/乐米月萤宋-preview.png';
  const tool = (ts: number, text: string) => ({ id: ts, ts, window: 'pi-2', kind: 'tool' as const, tool: 'Read', text });
  const blocks = feedBlocks([{ id: 'r', ts: 100, from: 'pi-2', body: `预览在 ${path}，看一下` }], [tool(10, path)], 'tools', (n) => n);
  const asked: string[] = [];
  const app = await (await scoped).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['pi-2'], stepsRows: 8, onpath: (p: string) => asked.push(p),
      agents: [{ name: 'pi-2', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [{ getCaps: () => [], onCaps: () => {}, fsDownloadHttp: () => new Promise(() => {}) }],
  });
  try {
    const q = (s: string) => app.document.querySelector<HTMLElement>(s);
    for (let i = 0; i < 4; i++) await app.flush();
    q('.bubble .steps .s-head')!.click(); await app.flush();
    const rowLinks = [...app.document.querySelectorAll<HTMLAnchorElement>('.bubble .steps .st-text a')];
    assert.deepEqual(rowLinks.map((a) => a.textContent), [path], 'the tool row links the whole path');
    const bodyLinks = [...app.document.querySelectorAll<HTMLAnchorElement>('.bubble .m-body a')];
    assert.deepEqual(bodyLinks.map((a) => a.textContent), [path], 'the message links the whole path, not the trailing prose');
    bodyLinks[0]!.click(); rowLinks[0]!.click(); await app.flush();
    assert.deepEqual(asked, [path, path], 'both open that file, not its directory');
  } finally { await app.close(); }
});

// A standalone tool group has no message bubble around it, so the lane's own listeners are the ONLY door: this is
// the row that fails when the lane drops its auxclick (the attached run above is caught by the bubble's listener).
test('a path in a standalone tool group routes on click and on middle click, once each, and prevents the default (#475)', async (context) => {
  const tool = (ts: number, text: string) => ({ id: ts, ts, window: 'dev', kind: 'tool' as const, tool: 'Read', text });
  const blocks = feedBlocks([], [tool(10, '/a/b/notes.md'), tool(11, 'cd /a/b && wc -l w/uki.js')], 'tools', (n) => n);
  const asked: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'], stepsRows: 8, onpath: (p: string) => asked.push(p),
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [],
  });
  try {
    const q = (s: string) => app.document.querySelector<HTMLElement>(s);
    const links = () => [...app.document.querySelectorAll<HTMLAnchorElement>('.steps .st-text a')];
    for (let i = 0; i < 4; i++) await app.flush();
    q('.steps .s-head')!.click(); await app.flush();
    assert.ok(q('.msg > .bubble > .steps.open'), 'a bubble of its own, open');
    assert.ok(!q('.bubble.md'), 'no message bubble (and so no message-level listener) around the lane');
    assert.equal(links().length, 3);

    links()[0]!.click(); await app.flush();
    assert.deepEqual(asked, ['/a/b/notes.md'], 'one click, one route');
    const mid = new app.window.MouseEvent('auxclick', { bubbles: true, cancelable: true, button: 1 });
    links()[1]!.dispatchEvent(mid); await app.flush();
    assert.deepEqual(asked, ['/a/b/notes.md', '/a/b'], 'one middle click, one route');
    assert.equal(mid.defaultPrevented, true, 'and the browser\u2019s own middle-click default is cancelled');
    const right = new app.window.MouseEvent('auxclick', { bubbles: true, cancelable: true, button: 2 });
    links()[2]!.dispatchEvent(right); await app.flush();
    assert.equal(asked.length, 2, 'only the middle button, as in a message');
    assert.equal(right.defaultPrevented, false);
  } finally { await app.close(); }
});

/** The row above `row` ends where `row` starts (#301 ruling 301-12): the sticky row's natural top is read from its
 * previous in-flow sibling, so a stubbed natural top is stated there too (jsdom lays nothing out). */
function flowAbove(row: HTMLElement, top: number) {
  const prev = row.previousElementSibling as HTMLElement;
  Object.defineProperty(prev, 'offsetTop', { get: () => top, configurable: true });
  Object.defineProperty(prev, 'offsetHeight', { get: () => 0, configurable: true });
}

// Board #304 (owner 2026-10-03: "双击钉住的用户消息 可以跳到那个消息的位置"):
// a HELD user bubble, double-clicked (mouse) or double-tapped (touch, the
// terminal's createDoubleTapDetector), jumps the feed to the message's natural
// position. It neither expands nor unpins it; a single tap still opens the row.
test('double-click / double-tap on the held user bubble jumps to its natural position (#304)', async (context) => {
  const blocks = feedBlocks([
    { id: 'a', ts: 100, from: 'dev', body: 'earlier reply' },
    { id: 'q', ts: 200, from: 'human', body: 'the question' },
    { id: 'b', ts: 300, from: 'dev', body: 'later reply' },
  ], [], 'chat', (n) => n);
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'],
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [],
  });
  try {
    const q = (s: string) => app.document.querySelector<HTMLElement>(s);
    const frames = async () => { for (let i = 0; i < 4; i++) { await app.advance(20); await app.flush(); } };
    await frames();
    const feed = q('.feed')!;
    Object.defineProperty(feed, 'scrollHeight', { get: () => 3000, configurable: true });
    Object.defineProperty(feed, 'clientHeight', { get: () => 500, configurable: true });
    const ask = q('[data-ask]')!;
    Object.defineProperty(ask, 'offsetTop', { get: () => 2000, configurable: true });
    Object.defineProperty(ask, 'offsetHeight', { get: () => 60, configurable: true });
    flowAbove(ask, 2000);
    // Read upward from below: the question is caught at the bottom edge.
    const scrollTo = async (top: number) => { feed.scrollTop = top; feed.dispatchEvent(new app.window.Event('scroll')); await frames(); };
    await scrollTo(1200); await scrollTo(800); await scrollTo(400);
    assert.ok(q('.msg.held.ask-bottom'), 'the question is held at the bottom edge');
    const bubble = q('.msg.held .bubble')!;
    bubble.click(); await app.flush();
    assert.equal(app.document.querySelectorAll('.m-acts').length, 1, 'a single tap on a held bubble still opens its row');
    bubble.click(); await app.flush();
    bubble.dispatchEvent(new app.window.MouseEvent('dblclick', { bubbles: true }));
    await frames();
    assert.equal(feed.scrollTop, 1992, 'double-click lands on the natural position (8px above)');
    assert.ok(!q('.m-unfold[aria-expanded="true"]'), 'nothing was expanded');
    assert.equal(app.document.querySelectorAll('.m-acts').length, 0, 'no action row is left open');
    // Touch: two quick taps through the shared detector.
    await scrollTo(800); await scrollTo(400);
    const held = q('.msg.held .bubble')!;
    const tap = (t: number) => {
      const e = new app.window.MouseEvent('pointerup', { bubbles: true, clientX: 50, clientY: 50 });
      Object.defineProperty(e, 'pointerType', { value: 'touch' });
      Object.defineProperty(e, 'timeStamp', { value: t });
      held.dispatchEvent(e);
      held.click();
    };
    tap(1000); await app.flush();
    tap(1150); await frames();
    assert.equal(feed.scrollTop, 1992, 'a double-tap lands on the same position');
    assert.equal(app.document.querySelectorAll('.m-acts').length, 0, 'the pair\u2019s second click does not reopen the row');
  } finally { await app.close(); }
});

// Board #298: a run its reply has not ended is the reply's shape without
// words — head outside, bubble, the same lane — open only while it runs.
test('a standalone run is an agent bubble holding the lane; it is open while running, folded once stopped (#298)', async (context) => {
  const tool = (ts: number, text: string) => ({ id: ts, ts, window: 'dev', kind: 'tool' as const, tool: 'Read', text });
  const blocks = feedBlocks([], [tool(10, 'a.rs'), tool(11, 'b.rs')], 'tools', (n) => n);
  const mount = async (state: string) => (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'], stepsRows: 3,
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'codex', state, model: 'gpt-6' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [],
  });
  const running = await mount('running');
  try {
    for (let i = 0; i < 4; i++) await running.flush();
    const q = (s: string) => running.document.querySelector<HTMLElement>(s);
    assert.equal(q('.msg > .m-head .m-who')?.textContent, 'dev', 'the name heads it from outside, as on a reply');
    assert.ok(q('.msg > .bubble > .steps.open .s-live'), 'inside an agent bubble, open, pulsing while it runs');
    assert.ok(!q('.m-body'), 'and no words');
  } finally { await running.close(); }
  const idle = await mount('idle');
  try {
    for (let i = 0; i < 4; i++) await idle.flush();
    const q = (s: string) => idle.document.querySelector<HTMLElement>(s);
    assert.ok(q('.msg > .bubble > .steps:not(.open) .chev'), 'a stopped run folds like a carried one');
    q('.steps .s-head')!.click(); await idle.flush();
    assert.ok(q('.steps.open'), 'and opens on its head');
  } finally { await idle.close(); }
});

// Board #331: one sender's consecutive bubbles show the name once; each
// bubble keeps its own time and action row.
test('a run of one sender shows its header once; every bubble keeps its own actions (#331)', async (context) => {
  const t0 = new Date(2026, 9, 9, 12, 0).getTime();
  const blocks = feedBlocks([
    { id: 'a', ts: t0, from: 'dev', body: 'one' },
    { id: 'b', ts: t0 + 1_000, from: 'dev', body: 'two' },
    { id: 'c', ts: t0 + 2_000, from: 'dev', body: 'three' },
    { id: 'd', ts: t0 + 3_000, from: 'qa', body: 'mine now' },
    { id: 'e', ts: t0 + 4_000, from: 'dev', body: 'back' },
  ], [], 'chat', (n) => n);
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev', 'qa'],
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }, { name: 'qa', window: 1, managed: true, agent: 'codex', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [],
  });
  try {
    for (let i = 0; i < 4; i++) await app.flush();
    const msgs = [...app.document.querySelectorAll<HTMLElement>('.msg')];
    assert.deepEqual(msgs.map((m) => m.dataset.msg), ['a', 'b', 'c', 'd', 'e']);
    assert.deepEqual(msgs.map((m) => m.querySelector('.m-who')?.textContent ?? ''), ['dev', '', '', 'qa', 'dev'], 'the name once per run');
    assert.deepEqual(msgs.map((m) => m.classList.contains('cont')), [false, true, true, false, false]);
    assert.ok(msgs.every((m) => m.querySelector('.m-meta, .bubble')), 'every bubble is still a bubble');
    msgs[2]!.querySelector<HTMLElement>('.m-body')!.click(); await app.flush();
    assert.equal(app.document.querySelectorAll('.m-acts').length, 1, 'a continued bubble opens its own action row');
  } finally { await app.close(); }
});

// Board #372 (owner 2026-10-14: a long or picture-bearing human message that
// is scrolled to expanded in full and flashed; "scrolled to, keep it folded").
// The cause was `.msg.held .shots { display: none }`: a held bubble was 112px,
// the same message in flow 322px. Now the picture is behind the fold in EVERY
// state, so what the bubble holds does not depend on the pin. jsdom has no
// layout, so what is pinned is the CONTENT (identical held or not, no strip
// for the pin to hide) and the explicit unfold being the only way it grows;
// the pixels are the real browser's (the measurements on #372).
// (Bound to one server's scope: the strip's ChatImage signs through the scope's API.)
const compiledScoped = compileMount(new URL('./Feed.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
test('a folded picture message has the same content held and in flow; only Expand brings the strip (#372)', async (context) => {
  const blocks = feedBlocks([
    { id: 'a', ts: 100, from: 'dev', body: 'earlier reply' },
    { id: 'q', ts: 200, from: 'human', body: 'what is this?\n![](/work/fixture/.tmm/uploads/a-12345678.webp)' },
    { id: 'b', ts: 300, from: 'dev', body: 'later reply' },
  ], [], 'chat', (n) => n);
  const app = await (await compiledScoped).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'],
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [{ fsDownloadHttp: async (path: string) => ({ url: `https://dl.test/?p=${encodeURIComponent(path)}` }) }],
  });
  try {
    const q = (s: string) => app.document.querySelector<HTMLElement>(s);
    const frames = async () => { for (let i = 0; i < 4; i++) { await app.advance(20); await app.flush(); } };
    await frames();
    const feed = q('.feed')!;
    Object.defineProperty(feed, 'scrollHeight', { get: () => 3000, configurable: true });
    Object.defineProperty(feed, 'clientHeight', { get: () => 500, configurable: true });
    const ask = q('[data-ask]')!;
    Object.defineProperty(ask, 'offsetTop', { get: () => 2000, configurable: true });
    Object.defineProperty(ask, 'offsetHeight', { get: () => 60, configurable: true });
    flowAbove(ask, 2000);
    const scrollTo = async (top: number) => { feed.scrollTop = top; feed.dispatchEvent(new app.window.Event('scroll')); await frames(); };
    const content = () => q('[data-ask] .bubble')!.innerHTML;
    const inFlow = content();
    assert.ok(!q('[data-ask].held'), 'in flow: not held');
    assert.equal(q('[data-ask] .shots'), null, 'the picture is behind the fold');
    assert.equal(q('[data-ask] .m-imgs')?.textContent, '[Image]', 'and the bubble says it is there');
    assert.ok(q('[data-ask] .m-unfold'), 'with the control that opens it');
    await scrollTo(1200); await scrollTo(800); await scrollTo(400);
    assert.ok(q('.msg.held.ask-bottom'), 'now the question is held at the bottom edge');
    assert.equal(content(), inFlow, 'held or in flow the bubble holds exactly the same content: nothing for the pin to hide or reveal');
    // The one way it grows: the reader's Expand. It unpins the message and brings the strip.
    q('.msg.held .m-unfold')!.click(); await frames();
    assert.ok(q('[data-ask] .shots'), 'Expand shows the strip');
    assert.equal(q('[data-ask] .m-imgs'), null, 'and the marker line goes');
    assert.ok(!q('.msg.held'), 'an expanded message is never pinned');
  } finally { await app.close(); }
});

// Board #467: the feed follows its OWN size. Whatever shrinks its box (the
// composer growing under it, a chip row, the keyboard), its ResizeObserver
// runs the reading transaction, and a follower re-takes the tail — the one
// mechanism since Hub's shell-height notification was deleted.
test('a follower whose feed box shrinks re-takes the tail through the feed\u2019s own ResizeObserver; an unchanged size writes nothing (#467)', async (context) => {
  const blocks = feedBlocks([
    { id: 'a', ts: 100, from: 'dev', body: 'one' },
    { id: 'q', ts: 200, from: 'human', body: 'two' },
    { id: 'b', ts: 300, from: 'dev', body: 'three' },
  ], [], 'chat', (n) => n);
  const observed: { el: Element; cb: () => void }[] = [];
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'],
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(window: any) {
      window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null;
      window.ResizeObserver = class {
        cb: () => void;
        constructor(cb: () => void) { this.cb = cb; }
        observe(el: Element) { observed.push({ el, cb: this.cb }); }
        unobserve() {} disconnect() {}
      };
    },
    modules: [],
  });
  try {
    const frames = async () => { for (let i = 0; i < 4; i++) { await app.advance(20); await app.flush(); } };
    await frames();
    const feed = app.document.querySelector<HTMLElement>('.feed')!;
    let height = 500;
    Object.defineProperty(feed, 'scrollHeight', { get: () => 3000, configurable: true });
    Object.defineProperty(feed, 'clientHeight', { get: () => height, configurable: true });
    Object.defineProperty(feed, 'clientWidth', { get: () => 390, configurable: true });
    const resize = async () => { for (const o of observed) if (o.el === feed) o.cb(); await frames(); };
    assert.ok(observed.some((o) => o.el === feed), 'the feed observes its own box');
    // At the tail, and the reading size recorded.
    feed.scrollTop = 2500; feed.dispatchEvent(new app.window.Event('scroll')); await frames();
    await resize();
    feed.scrollTop = 2500;
    await resize();
    assert.equal(feed.scrollTop, 2500, 'the same size again: no tail write');
    // The composer grows under the feed: the box is 100px shorter.
    height = 400;
    await resize();
    assert.equal(feed.scrollTop, 3000, 'the follower is back at the tail, by the feed\u2019s own observer');
  } finally { await app.close(); }
});

// Board #496 (owner 2026-11-02: "如果我引用了某一条消息…被盯住的那条消息不是会
// 折叠吗？但引用的那个部分它没有折叠…引用的部分在折叠状态下留一行就行"). The
// quote is behind the same fold as the body: one line of the same budget,
// ellipsised by CSS, whole once unfolded. jsdom has no layout, so this pins
// the CONTENT and the class; the one-line pixels are the browser's.
const LONG_EXCERPT = `${'the quoted line runs on and on '.repeat(14)}end`;
const quoted = (excerpt: string, body: string) => `[re alice 10:41: 「${excerpt}」] ${body}`;
async function mountFeed(context: TestContext, msgs: { id: string; ts: number; from: string; body: string }[]) {
  const blocks = feedBlocks(msgs, [], 'chat', (n) => n);
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'],
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [],
  });
  const frames = async () => { for (let i = 0; i < 4; i++) { await app.advance(20); await app.flush(); } };
  await frames();
  return { app, frames, q: (s: string) => app.document.querySelector<HTMLElement>(s) };
}

test('a short message under a long quote folds: the quote is one ellipsised line until Expand (#496)', async (context) => {
  const { app, frames, q } = await mountFeed(context, [
    { id: 'a', ts: 100, from: 'dev', body: 'earlier reply' },
    { id: 'q', ts: 200, from: 'human', body: quoted(LONG_EXCERPT, 'ok?') },
  ]);
  try {
    const quote = () => q('[data-ask] .m-quote')!;
    assert.ok(q('[data-ask] .m-unfold'), 'a short body under a long quote is foldable');
    assert.ok(quote().classList.contains('folded'), 'folded, the quote is the one-line form');
    assert.ok(quote().textContent!.includes('end'), 'the text is all there; CSS cuts what does not fit');
    q('[data-ask] .m-unfold')!.click(); await frames();
    assert.ok(!quote().classList.contains('folded'), 'Expand shows the quote whole');
    q('[data-ask] .m-unfold')!.click(); await frames();
    assert.ok(quote().classList.contains('folded'), 'and folding again brings the one line back');
  } finally { await app.close(); }
});

test('a quote takes one line of the fold budget: a body that fits alone folds under a quote (#496)', async (context) => {
  // Find the longest body of short lines that does NOT fold on its own.
  let fits = 0;
  for (let n = 1; n <= 12; n++) {
    const body = Array.from({ length: n }, (_, i) => `line ${i + 1}`).join('\n\n');
    const { app, q } = await mountFeed(context, [{ id: 'q', ts: 200, from: 'human', body }]);
    const folds = !!q('[data-ask] .m-unfold');
    await app.close();
    if (folds) break;
    fits = n;
  }
  assert.ok(fits >= 2 && fits < 12, `the budget is found: ${fits} lines fit`);
  const body = Array.from({ length: fits }, (_, i) => `line ${i + 1}`).join('\n\n');
  const { app, q } = await mountFeed(context, [{ id: 'q', ts: 200, from: 'human', body: quoted('short', body) }]);
  try {
    assert.ok(q('[data-ask] .m-unfold'), `${fits} lines fit alone; under a one-line quote they fold`);
    assert.ok(q('[data-ask] .m-quote.folded'));
    assert.ok(!q('[data-ask] .bubble')!.textContent!.includes(`line ${fits}`), 'the body gave up its last line to the quote');
  } finally { await app.close(); }
});

test('a folded quoted message holds the same content held and in flow (#496, #372)', async (context) => {
  const { app, frames, q } = await mountFeed(context, [
    { id: 'a', ts: 100, from: 'dev', body: 'earlier reply' },
    { id: 'q', ts: 200, from: 'human', body: quoted(LONG_EXCERPT, 'ok?') },
    { id: 'b', ts: 300, from: 'dev', body: 'later reply' },
  ]);
  try {
    const feed = q('.feed')!;
    Object.defineProperty(feed, 'scrollHeight', { get: () => 3000, configurable: true });
    Object.defineProperty(feed, 'clientHeight', { get: () => 500, configurable: true });
    const ask = q('[data-ask]')!;
    Object.defineProperty(ask, 'offsetTop', { get: () => 2000, configurable: true });
    Object.defineProperty(ask, 'offsetHeight', { get: () => 60, configurable: true });
    flowAbove(ask, 2000);
    const scrollTo = async (top: number) => { feed.scrollTop = top; feed.dispatchEvent(new app.window.Event('scroll')); await frames(); };
    const content = () => q('[data-ask] .bubble')!.innerHTML;
    const inFlow = content();
    assert.ok(!q('[data-ask].held'));
    await scrollTo(1200); await scrollTo(800); await scrollTo(400);
    assert.ok(q('.msg.held'), 'now held');
    assert.equal(content(), inFlow, 'the quote and body are the same held or in flow');
  } finally { await app.close(); }
});

test('an agent s quoted message still renders in full (#496 scope)', async (context) => {
  const { app, q } = await mountFeed(context, [
    { id: 'q', ts: 200, from: 'human', body: 'ask' },
    { id: 'r', ts: 300, from: 'dev', body: quoted(LONG_EXCERPT, 'answer') },
  ]);
  try {
    const quote = [...app.document.querySelectorAll<HTMLElement>('.m-quote')].at(-1)!;
    assert.ok(!quote.classList.contains('folded'), 'an agent message is not folded');
    assert.equal(quote.closest('.msg')!.querySelector('.m-unfold'), null);
  } finally { await app.close(); }
});

// Board #509: a /command typed into two windows that share a name is recorded
// `[tmm] /compact → omp, omp` (hub_command names each window it typed into).
// The bubble's recipient list was keyed by the bare name.
test('a command bubble naming the same window name twice renders both recipients (#509)', async (context) => {
  const blocks = feedBlocks([{ id: 'c', ts: 100, from: 'human', body: '[tmm] /compact → omp, omp' }], [], 'tools', (n) => n);
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['omp'], stepsRows: 3,
      agents: [{ name: 'omp', window: 0, managed: true, agent: 'omp', state: 'idle' }, { name: 'omp', window: 1, managed: true, agent: 'omp', state: 'idle' }] },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [],
  });
  try {
    for (let i = 0; i < 4; i++) await app.flush();
    const to = [...app.document.querySelectorAll('.m-to')].map((el) => el.textContent);
    assert.deepEqual(to, ['@omp', '@omp']);
  } finally { await app.close(); }
});
