import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { compileMount } from '../test/mount.ts';

// Board #252 (the owner, 13:39: a refresh button that loads the embedded page again). The header's ONE refresh
// control and the newer-page line's button call the one refresh(): the newest revision is read again and the
// frame rebuilt. Every load here answers a scope that CHANGES per call, as the server's does (ruling 252-2 (2):
// page_load mints the current revision's cap from the clock), so a rebuild is observable. The mount's origin is
// https://mount.test and the scope's http://gw.test: the page is prepared across origins (#249) on every load.
const compiled = compileMount(new URL('./Board.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function flush(app: App) { for (let i = 0; i < 10; i++) await app.flush(); }

const counts = { todo: 1, doing: 0, review: 0, done: 0, total: 1 };
const head = (rev: number, by: string) => ({ rev, by, at: 1_000 });
const dash = (page: unknown) => ({ session: 'fixture', asks: [], board: { counts, oldest_doing: null }, agents: [], stopped: 0, finished: [], labels: [], generated_at: 1, page });
let mint = 0;
const loaded = (rev: number, by: string, html = `<h1>rev ${rev}</h1><img id="pic" src="pic.png">`) => {
  const exp = 1_800_000_000 + ++mint;
  return { rev, by, at: 1_000, html, dir: `/w/.tmm/dashboard/${rev}`, base: `/dl/s/${exp}/1.2/sig/L3c/.tmm/dashboard/${rev}/`,
    scope: { url: `http://gw.test/dl/s/${exp}/1.2/sig/L3c/.tmm/dashboard/${rev}/`, prefix: 'http://gw.test/dl/s/' } };
};
const setup = () => (w: { Element: { prototype: object } }) => { (w.Element.prototype as unknown as { getAnimations: () => [] }).getAnimations = () => []; };
const frame = (app: App) => app.document.querySelector<HTMLIFrameElement>('.page-frame')!;
const control = (app: App) => app.document.querySelector<HTMLButtonElement>('.pp-head button')!;
const lineButton = (app: App) => [...app.document.querySelectorAll<HTMLButtonElement>('.page-line button')].find((b) => b.textContent?.trim() === 'Refresh');
const picSrc = (app: App) => /<img id="pic" src="([^"]+)"/u.exec(frame(app).getAttribute('srcdoc')!)?.[1] ?? '';
const type = (app: App) => {
  const f = frame(app);
  f.contentDocument!.body.innerHTML = '<textarea id=t></textarea>';
  f.dispatchEvent(new app.window.Event('load'));
  (f.contentDocument!.getElementById('t') as HTMLTextAreaElement).value = 'typed';
};
const button = (app: App, label: string) => [...app.document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === label);

function rpc(pageLoad: () => unknown, read: () => unknown) {
  return {
    getCaps: () => ['board_dispatch', 'dashboard', 'dashboard_page'], onCaps: () => undefined,
    addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
    projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'fixture', room: 'proj:fixture' }, live: true }] }),
    hubRooms: async () => ({ rooms: {} }), boardCounts: async () => ({ counts: { fixture: counts } }), askCounts: async () => ({ counts: {} }),
    hubAgents: async () => ({ agents: [] }), boardList: async () => ({ issues: [] }), hubLog: async () => ({ messages: [], has_more: false }),
    hubUnread: async () => ({ rooms: {}, marks: {} }), dashboard: async () => read(), pageLoad,
  };
}

test('the header\u2019s refresh control reads the current revision again and rebuilds the frame under the new cap, across origins', async (context) => {
  let loads = 0;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc(async () => { loads++; return loaded(1, 'dev'); }, () => dash(head(1, 'dev')))] });
  try {
    await flush(app);
    assert.equal(loads, 1);
    assert.equal(app.document.querySelector('.page-line'), null, 'a current page: no newer-page line');
    assert.equal(app.document.querySelectorAll('.pp-head button').length, 1, 'ONE control in the header');
    assert.equal(control(app).getAttribute('aria-label'), 'Refresh');
    // ONE function, two entries (ruling 252-1 (1)): the header's control and the newer-page line's button.
    const source = readFileSync(new URL('./ProjectPage.svelte', import.meta.url), 'utf8');
    assert.equal(source.match(/onclick=\{refresh\}/gu)?.length, 2, 'both entries call refresh()');
    const before = picSrc(app);
    assert.match(before, /^http:\/\/gw\.test\/dl\/s\/\d+\/.*\/pic\.png$/u, 'prepared across origins: the reference is an absolute door URL');
    const f = frame(app);
    control(app).click(); await flush(app);
    assert.equal(loads, 2, 'the gateway is asked again');
    assert.notEqual(picSrc(app), before, 'the frame is rebuilt under the new cap: every reference is a new URL');
    assert.match(picSrc(app), /^http:\/\/gw\.test\/dl\/s\/\d+\/.*\/pic\.png$/u);
    assert.equal(frame(app), f, 'in the same frame');
  } finally { await app.close(); }
});

test('while it loads the control is pending and starts no second load; a failed refresh keeps the page and says so', async (context) => {
  let loads = 0, answer!: (v: unknown) => void, fail = false;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc(() => {
    loads++;
    if (loads === 1) return Promise.resolve(loaded(1, 'dev'));
    if (fail) return Promise.reject(new Error('the gateway did not answer'));
    return new Promise((ok) => { answer = ok; });
  }, () => dash(head(1, 'dev')))] });
  try {
    await flush(app);
    control(app).click(); await flush(app);
    assert.equal(loads, 2);
    assert.equal(control(app).disabled, true, 'pending: disabled');
    assert.equal(control(app).getAttribute('aria-busy'), 'true');
    control(app).click(); await flush(app);
    assert.equal(loads, 2, 'no second load while one runs');
    answer(loaded(1, 'dev')); await flush(app);
    assert.equal(control(app).disabled, false, 'done: the control is back');
    const shown = frame(app).getAttribute('srcdoc');
    fail = true;
    control(app).click(); await flush(app);
    assert.equal(loads, 3);
    assert.match(app.document.querySelector('.page-sec')!.textContent ?? '', /The page could not be loaded: the gateway did not answer/u, 'the failure in the existing place');
    assert.equal(frame(app).getAttribute('srcdoc'), shown, 'the shown page stays');
  } finally { await app.close(); }
});

test('with a field edited the refresh asks the discard question; Keep editing leaves everything, Discard loads', async (context) => {
  let loads = 0;
  const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc(async () => { loads++; return loaded(1, 'dev'); }, () => dash(head(1, 'dev')))] });
  try {
    await flush(app);
    type(app);
    const shown = frame(app).getAttribute('srcdoc');
    control(app).click(); await flush(app);
    assert.match(app.document.body.textContent ?? '', /What you typed in the project page will be lost\./u, 'the page\u2019s own guard');
    assert.equal(loads, 1, 'nothing loaded before the answer');
    button(app, 'Keep editing')!.click(); await flush(app);
    assert.equal(loads, 1);
    assert.equal(frame(app).getAttribute('srcdoc'), shown, 'declined: everything as it was');
    assert.equal((frame(app).contentDocument!.getElementById('t') as HTMLTextAreaElement).value, 'typed');
    control(app).click(); await flush(app);
    button(app, 'Discard')!.click(); await flush(app);
    assert.equal(loads, 2, 'discarded: the page loads');
    assert.notEqual(frame(app).getAttribute('srcdoc'), shown);
  } finally { await app.close(); }
});

for (const entry of ['header', 'newer-page line'] as const) {
  test(`an untouched press is not a confirmation: a field typed during the load keeps the page (${entry}; ruling 252-2 (1))`, async (context) => {
    let loads = 0, answer!: (v: unknown) => void, read: unknown = dash(head(1, 'dev'));
    const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc(() => {
      loads++;
      return loads === 1 ? Promise.resolve(loaded(1, 'dev')) : new Promise((ok) => { answer = ok; });
    }, () => read)] });
    try {
      await flush(app);
      if (entry === 'newer-page line') {
        // A newer revision while a field is edited: offered, with its button; the field is then cleared, so the
        // press is an untouched one.
        type(app);
        read = dash(head(2, 'qa'));
        await app.advance(20_000); await flush(app);
        assert.ok(lineButton(app), 'the newer-page line keeps its button (ruling 252-1 (1))');
        // Cleared with no clock tick between, so the adoption's own poll does not start a load: the press is.
        (frame(app).contentDocument!.getElementById('t') as HTMLTextAreaElement).value = '';
      }
      const shown = frame(app).getAttribute('srcdoc');
      (entry === 'header' ? control(app) : lineButton(app)!).click(); await flush(app);
      assert.equal(loads, 2, 'pressed untouched: the load runs at once, no question');
      type(app);
      answer(entry === 'header' ? loaded(1, 'dev') : loaded(2, 'qa')); await flush(app);
      assert.equal(frame(app).getAttribute('srcdoc'), shown, 'the typed page stays');
      assert.equal((frame(app).contentDocument!.getElementById('t') as HTMLTextAreaElement).value, 'typed');
      (entry === 'header' ? control(app) : lineButton(app) ?? control(app)).click(); await flush(app);
      assert.match(app.document.body.textContent ?? '', /What you typed in the project page will be lost\./u, 'a second press asks the question');
    } finally { await app.close(); }
  });
}

for (const entry of ['header', 'newer-page line'] as const) {
  test(`media playing in the page does not stop a press: the frame is rebuilt (${entry}; the reviewer's P1 on dfebb159)`, async (context) => {
    let loads = 0, read: unknown = dash(head(1, 'dev'));
    const app = await (await compiled).mount(context, { props: { session: 'fixture', visible: true }, setup: setup(), modules: [rpc(async () => { loads++; return loads === 1 ? loaded(1, 'dev') : loaded(entry === 'header' ? 1 : 2, entry === 'header' ? 'dev' : 'qa'); }, () => read)] });
    try {
      await flush(app);
      // A video playing in the page (the kept document, as the app reads it): busy for an adoption.
      const f = frame(app);
      const d = f.contentDocument!;
      const video = d.createElement('video');
      Object.defineProperty(video, 'paused', { value: false }); Object.defineProperty(video, 'ended', { value: false });
      d.body.append(video);
      if (entry === 'newer-page line') {
        read = dash(head(2, 'qa'));
        await app.advance(20_000); await flush(app);
        assert.ok(lineButton(app), 'playing media: the newer revision is offered, not adopted');
      }
      const shown = f.getAttribute('srcdoc');
      (entry === 'header' ? control(app) : lineButton(app)!).click(); await flush(app);
      assert.doesNotMatch(app.document.body.textContent ?? '', /What you typed in the project page will be lost\./u, 'nothing was typed: no question');
      assert.notEqual(f.getAttribute('srcdoc'), shown, 'the press rebuilt the frame');
      if (entry === 'newer-page line') assert.match(f.getAttribute('srcdoc')!, /<h1>rev 2<\/h1>/u, 'the newer revision is adopted');
    } finally { await app.close(); }
  });
}
