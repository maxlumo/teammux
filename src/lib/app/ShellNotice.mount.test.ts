import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

// Board #211 (rulings 211-4, 211-8, 211-9, 211-11): the app shell's ONE bar. A standing loss (the
// restore's own door, read as a READ: `project_restore {loss}`) is a STANDING alert bar naming
// every project; Restore opens a confirm PINNED to the server, the loss and its names; any change
// closes it and sends nothing; the run carries the pinned loss; Dismiss sends `dismiss`; never two
// bars. No timer: read at connect and on the server's own `[tmm]` line.
const compiled = compileMount(new URL('./ShellNotice.svelte', import.meta.url), []);
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function flush(app: App) { for (let i = 0; i < 10; i++) await app.flush(); }

const lossOf = (gen: number, ...names: string[]) => ({ at: 1_765_000_000, gen, projects: names.map((name) => ({ name, windows: 1, agents: [] })) });
type Server = { read: () => Promise<Record<string, unknown>>; act: (a: string, g?: number, n?: string[]) => Promise<Record<string, unknown>> };
function server(tag: string, calls: string[], current: () => ReturnType<typeof lossOf> | null): Server {
  return {
    read: async () => { calls.push(`${tag}:loss`); return { loss: current() }; },
    act: async (a, g, n?: string[]) => { calls.push(`${tag}:${a}:${g}${n ? `:${n.join('+')}` : ''}`); return {}; },
  };
}
type Listen = ((m: { from?: string; body?: string }) => void) | null;
const props = (s: () => Server, extra: { listen?: (fn: Listen) => () => void } = {}) => ({
  connected: true, server: 'A',
  runtime: () => ({ api: { projectRestore: s().act, restoreLoss: s().read }, connection: extra.listen ? { addTeamMessageListener: (fn: Listen) => { extra.listen!(fn); }, removeTeamMessageListener: () => {} } : undefined }),
});
const confirmButton = (app: App) => [...app.document.querySelectorAll<HTMLButtonElement>('[role=alertdialog] .dlg-actions button')].at(-1)!;

test('a standing loss is ONE alert bar at the top naming every project; Restore → Confirm sends one run carrying the pinned loss (#211)', async (context) => {
  const calls: string[] = [];
  let current: ReturnType<typeof lossOf> | null = lossOf(7, 'alpha', 'beta');
  const a = server('A', calls, () => current);
  const act = a.act;
  a.act = async (x, g, n) => { const r = await act(x, g, n); if (x === 'run') current = null; return r; };
  const app = await (await compiled).mount(context, { props: props(() => a), modules: [] });
  try {
    await flush(app);
    const d = app.document;
    const bars = d.querySelectorAll('.notice-bar');
    assert.equal(bars.length, 1, 'one bar');
    assert.equal(bars[0]!.getAttribute('role'), 'alert', 'a loss is an alert');
    assert.ok(bars[0]!.classList.contains('standing'), 'a notice that stays takes the standing place (the top)');
    assert.match(bars[0]!.textContent ?? '', /alpha, beta/u);
    assert.equal(d.querySelector('.install-banner'), null, 'the install offer is held back while the loss shows');
    bars[0]!.querySelector<HTMLButtonElement>('button')!.click(); await flush(app);
    assert.match(d.querySelector('[role=alertdialog]')!.textContent ?? '', /alpha, beta/u, 'the confirm names every project');
    assert.deepEqual(calls, ['A:loss'], 'nothing sent before the confirm');
    confirmButton(app).click(); await flush(app);
    assert.deepEqual(calls, ['A:loss', 'A:run:7:alpha+beta', 'A:loss'], 'one run, carrying the loss and the names it was confirmed for');
    assert.equal(d.querySelector('[data-server-loss]'), null, 'the bar is gone once the loss is cleared');
  } finally { await app.close(); }
});

test('Dismiss sends dismiss with no confirm (#211)', async (context) => {
  const calls: string[] = [];
  const a = server('A', calls, () => (calls.some((c) => c.startsWith('A:dismiss')) ? null : lossOf(3, 'alpha')));
  const app = await (await compiled).mount(context, { props: props(() => a), modules: [] });
  try {
    await flush(app);
    app.document.querySelectorAll<HTMLButtonElement>('.notice-bar button')[1]!.click(); await flush(app);
    assert.deepEqual(calls, ['A:loss', 'A:dismiss:3', 'A:loss']);
    assert.equal(app.document.querySelector('[role=alertdialog]'), null);
  } finally { await app.close(); }
});

test('no timer: the bar is read at connect and again only on the server\u2019s own [tmm] line (#211, ruling 211-9 (C))', async (context) => {
  const calls: string[] = [];
  let current: ReturnType<typeof lossOf> | null = null;
  const a = server('A', calls, () => current);
  let push: ((m: { from?: string; body?: string }) => void) | null = null;
  const app = await (await compiled).mount(context, { props: props(() => a, { listen: (fn: typeof push) => { push = fn; return () => { push = null; }; } }), modules: [] });
  try {
    await flush(app);
    assert.deepEqual(calls, ['A:loss']);
    await flush(app); await flush(app);
    assert.deepEqual(calls, ['A:loss'], 'nothing more without a line');
    push!({ from: 'alice', body: 'hello' }); await flush(app);
    assert.deepEqual(calls, ['A:loss'], 'an agent\u2019s line reads nothing');
    current = lossOf(1, 'alpha');
    push!({ from: 'tmm', body: '[tmm] tmux server lost at 12:35 (this boot): alpha' }); await flush(app);
    assert.deepEqual(calls, ['A:loss', 'A:loss']);
    assert.ok(app.document.querySelector('[data-server-loss]'), 'the server\u2019s line brought the bar');
  } finally { await app.close(); }
});

test('a late answer from the server the app has left never replaces the bound server\u2019s notice (#211, ruling 211-8)', async (context) => {
  // validator-2's trace on 7eb4924b: A's answer arrived after the switch to B, and the bar and
  // the confirm named A's projects while Restore ran on B.
  const calls: string[] = [];
  let releaseA: () => void = () => {};
  const a: Server = { read: () => new Promise((r) => { releaseA = () => r({ loss: lossOf(1, 'project-alpha') }); }), act: async () => ({}) };
  const b = server('B', calls, () => lossOf(2, 'project-beta'));
  let bound = a;
  const app = await (await compiled).mount(context, { props: props(() => bound), modules: [] });
  try {
    await flush(app);
    bound = b;
    await app.setProps({ server: 'B' });
    await flush(app);
    releaseA(); await flush(app);
    const bar = app.document.querySelector('[data-server-loss]');
    assert.ok(bar, 'B\u2019s notice shows');
    assert.match(bar!.textContent ?? '', /project-beta/u, 'and A\u2019s late answer did not replace it');
    assert.doesNotMatch(bar!.textContent ?? '', /project-alpha/u);
  } finally { await app.close(); }
});

test('a switch with A\u2019s confirm open closes it at once, and Confirm never runs on B (#211, validator-2 on 84b167bc)', async (context) => {
  const calls: string[] = [];
  const a = server('A', calls, () => lossOf(1, 'project-alpha'));
  let releaseB: () => void = () => {};
  const b: Server = { read: () => { calls.push('B:loss'); return new Promise((r) => { releaseB = () => r({ loss: null }); }); }, act: async (x, g) => { calls.push(`B:${x}:${g}`); return {}; } };
  let bound = a;
  const app = await (await compiled).mount(context, { props: props(() => bound), modules: [] });
  try {
    await flush(app);
    app.document.querySelector<HTMLButtonElement>('.notice-bar button')!.click(); await flush(app);
    const confirm = confirmButton(app);
    bound = b;
    await app.setProps({ server: 'B' });
    await flush(app);
    assert.equal(app.document.querySelector('[data-server-loss]'), null, 'A\u2019s notice left with the switch');
    assert.equal(app.document.querySelector('[role=alertdialog]'), null, 'and its confirm closed');
    confirm.click(); await flush(app);
    releaseB(); await flush(app);
    assert.deepEqual(calls.filter((c) => c.includes(':run')), [], 'no run on either server');
  } finally { await app.close(); }
});

test('the confirm closes and sends nothing when the loss it names changes under it (#211, ruling 211-11)', async (context) => {
  const calls: string[] = [];
  let current = lossOf(1, 'alpha', 'beta');
  const a = server('A', calls, () => current);
  let push: ((m: { from?: string; body?: string }) => void) | null = null;
  const app = await (await compiled).mount(context, { props: props(() => a, { listen: (fn: typeof push) => { push = fn; return () => { push = null; }; } }), modules: [] });
  try {
    await flush(app);
    app.document.querySelector<HTMLButtonElement>('.notice-bar button')!.click(); await flush(app);
    const confirm = confirmButton(app);
    current = lossOf(2, 'alpha', 'beta', 'gamma');   // a second loss joined the standing one
    push!({ from: 'tmm', body: '[tmm] tmux server lost at 12:40 (this boot): alpha, beta, gamma' }); await flush(app);
    assert.equal(app.document.querySelector('[role=alertdialog]'), null, 'the confirm for the old loss closed');
    confirm.click(); await flush(app);
    assert.deepEqual(calls.filter((c) => c.includes(':run')), [], 'nothing was sent');
    assert.match(app.document.querySelector('[data-server-loss]')!.textContent ?? '', /gamma/u, 'the bar names the loss as it is now');
  } finally { await app.close(); }
});

test('the notice has no raw read path: its one read is the loader\u2019s task (#211, ruling 211-14)', async () => {
  const { readFile } = await import('node:fs/promises');
  const src = await readFile(new URL('./ShellNotice.svelte', import.meta.url), 'utf8');
  assert.match(src, /const loader = single\(readLoss, \(\) => server\);/u, 'one loader keyed by the bound server');
  assert.equal((src.match(/reader\(\)/gu) ?? []).length, 1, 'the read is called in one place');
  const task = src.slice(src.indexOf('async function readLoss()'), src.indexOf('const loader = single('));
  assert.ok(task.includes('reader()'), 'and that place is the loader\u2019s task');
  assert.doesNotMatch(src.replace(task, ''), /readLoss\(\)/u, 'nothing calls the task around the loader');
});

test('a run the server refuses because the list changed closes the confirm and the bar re-reads (#211, ruling 211-16)', async (context) => {
  // validator-2 on 2b1e4659: alpha was brought up elsewhere (no line, no timer), the confirm still said
  // 'alpha, beta'. Now the server refuses that label; the client closes the confirm and reads again.
  const calls: string[] = [];
  let current = lossOf(4, 'alpha', 'beta');
  const a: Server = {
    read: async () => { calls.push('A:loss'); return { loss: current }; },
    act: async (x, g, n) => { calls.push(`A:${x}:${g}:${(n ?? []).join('+')}`); throw new Error('what is still down changed since the confirm (beta); nothing was run'); },
  };
  const app = await (await compiled).mount(context, { props: props(() => a), modules: [] });
  try {
    await flush(app);
    app.document.querySelector<HTMLButtonElement>('.notice-bar button')!.click(); await flush(app);
    current = lossOf(4, 'beta');   // alpha came up elsewhere: same loss, a shorter list
    confirmButton(app).click(); await flush(app);
    assert.deepEqual(calls, ['A:loss', 'A:run:4:alpha+beta', 'A:loss'], 'the run carried the shown names; the refusal re-read');
    assert.equal(app.document.querySelector('[role=alertdialog]'), null, 'the stale confirm closed');
    assert.match(app.document.querySelector('[data-server-loss]')!.textContent ?? '', /beta/u);
    assert.doesNotMatch(app.document.querySelector('[data-server-loss]')!.textContent ?? '', /alpha/u, 'the bar names what is still down');
  } finally { await app.close(); }
});

test('the confirm\u2019s names travel as a list: a name holding a comma is one name (#211, validator-2 on 4b28d565)', async (context) => {
  const calls: string[][] = [];
  const a: Server = { read: async () => ({ loss: lossOf(13, 'Alpha, Inc.', 'beta') }), act: async (x, _g, n) => { calls.push([x, ...(n ?? [])]); return {}; } };
  const app = await (await compiled).mount(context, { props: props(() => a), modules: [] });
  try {
    await flush(app);
    app.document.querySelector<HTMLButtonElement>('.notice-bar button')!.click(); await flush(app);
    confirmButton(app).click(); await flush(app);
    assert.deepEqual(calls, [['run', 'Alpha, Inc.', 'beta']]);
  } finally { await app.close(); }
});
