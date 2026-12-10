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

// Board #250: the gateway's device notices on the same ONE bar, STANDING, after the loss and before the
// install offer. Dismiss only where the server says this session is an admin and the notice is not about it.
type Dev = { notices: Record<string, unknown>[]; devices?: Record<string, unknown>[]; you?: Record<string, unknown> };
function devRuntime(calls: string[], state: { loss: ReturnType<typeof lossOf> | null; dev: Dev }, caps: string[] | undefined = ['devices'], push?: (fn: () => void) => void) {
  return () => ({
    api: {
      projectRestore: async () => ({}),
      restoreLoss: async () => { calls.push('loss'); return { loss: state.loss }; },
      devicesList: async () => { calls.push('devices'); return state.dev as unknown as Record<string, unknown>; },
      devicesDismiss: async (upto: number) => { calls.push(`dismiss:${upto}`); state.dev = { ...state.dev, notices: state.dev.notices.map((n) => ((n.id as number) <= upto ? { ...n, dismissed_at: 1 } : n)) }; return {}; },
    },
    connection: { getCaps: () => caps, addDevicesChangedListener: (fn: () => void) => push?.(fn), removeDevicesChangedListener: () => {} },
  });
}
const enrolled = (id: number, device = 'd1') => ({ id, at: 1_765_000_000, kind: 'enrolled', device, by: 'host', dismissed_at: null });
const laptop = [{ id: 'd1', name: 'laptop' }, { id: 'd2', name: 'phone' }];

test('a device notice alone is ONE standing alert; a token session gets the host line and no button (#250)', async (context) => {
  const calls: string[] = [];
  const state = { loss: null, dev: { notices: [enrolled(5)], devices: laptop, you: { admin: false, device: null } } };
  const app = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime(calls, state) }, modules: [] });
  try {
    await flush(app);
    const bars = app.document.querySelectorAll('.notice-bar');
    assert.equal(bars.length, 1, 'one bar');
    assert.equal(bars[0]!.getAttribute('role'), 'alert');
    assert.ok(bars[0]!.classList.contains('standing'), 'a device notice is standing');
    const text = bars[0]!.textContent ?? '';
    assert.match(text, /laptop was added by the host/u);
    assert.match(text, /Dismiss it on the gateway host: tmm gateway devices dismiss/u);
    assert.doesNotMatch(text, /[\u2019']/u, 'no apostrophe: a CJK fallback face draws it full width (leader on 58f90099)');
    assert.equal(bars[0]!.querySelectorAll('button').length, 0, 'no Dismiss for a session that may not dismiss');
  } finally { await app.close(); }
});

test('the loss wins over a device notice, and several device notices say +N (#250)', async (context) => {
  const calls: string[] = [];
  const state: { loss: ReturnType<typeof lossOf> | null; dev: Dev } = { loss: lossOf(2, 'alpha'), dev: { notices: [enrolled(6, 'd2'), enrolled(5)], devices: laptop, you: { admin: false } } };
  const app = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime(calls, state) }, modules: [] });
  try {
    await flush(app);
    assert.equal(app.document.querySelectorAll('.notice-bar').length, 1, 'never two bars');
    assert.ok(app.document.querySelector('[data-server-loss]'), 'the loss is the one shown');
    assert.equal(app.document.querySelector('[data-device-notice]'), null);
  } finally { await app.close(); }
  state.loss = null;
  const again = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime(calls, state) }, modules: [] });
  try {
    await flush(again);
    const bar = again.document.querySelector('[data-device-notice]')!;
    assert.match(bar.textContent ?? '', /phone was added by the host/u, 'the newest notice');
    assert.match(bar.textContent ?? '', /\+1 more/u);
  } finally { await again.close(); }
});

test('an admin dismisses up to the shown notice; a notice about the asking device offers no Dismiss (#250)', async (context) => {
  const calls: string[] = [];
  const state = { loss: null, dev: { notices: [enrolled(7, 'd2'), enrolled(5)] as Record<string, unknown>[], devices: laptop, you: { admin: true, device: null } as Record<string, unknown> } };
  const app = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime(calls, state) }, modules: [] });
  try {
    await flush(app);
    const button = app.document.querySelector<HTMLButtonElement>('[data-device-notice] ~ .loss-actions button')!;
    assert.ok(button, 'an admin gets Dismiss');
    button.click(); await flush(app);
    assert.deepEqual(calls.filter((c) => c !== 'loss'), ['devices', 'dismiss:7', 'devices'], 'dismiss up to the newest shown, then read again');
    assert.equal(app.document.querySelector('[data-device-notice]'), null, 'nothing left to show');
  } finally { await app.close(); }
  const subject = { loss: null, dev: { notices: [enrolled(8, 'd2')], devices: laptop, you: { admin: true, device: 'd2' } } };
  const own = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime([], subject) }, modules: [] });
  try {
    await flush(own);
    assert.equal(own.document.querySelectorAll('.notice-bar button').length, 0, 'never the device the notice is about');
    assert.match(own.document.querySelector('[data-device-notice]')!.textContent ?? '', /tmm gateway devices dismiss/u);
  } finally { await own.close(); }
});

test('the device notice is read at connect and again on devices_changed; a server without the cap is never asked (#250)', async (context) => {
  const calls: string[] = [];
  let push: (() => void) | null = null;
  const state: { loss: null; dev: Dev } = { loss: null, dev: { notices: [], you: { admin: false } } };
  const app = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime(calls, state, ['devices'], (fn) => { push = fn; }) }, modules: [] });
  try {
    await flush(app);
    assert.equal(app.document.querySelector('[data-device-notice]'), null, 'no device notice on a gateway with none');
    assert.equal(app.document.querySelector('.notice-bar.standing'), null);
    state.dev = { notices: [enrolled(9)], devices: laptop, you: { admin: false } };
    push!(); await flush(app);
    assert.deepEqual(calls.filter((c) => c === 'devices'), ['devices', 'devices']);
    assert.ok(app.document.querySelector('[data-device-notice]'), 'the push re-read it');
  } finally { await app.close(); }
  const old: string[] = [];
  const older = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime(old, state, ['asks']) }, modules: [] });
  try {
    await flush(older);
    assert.ok(!old.includes('devices'), 'not asked');
    assert.equal(older.document.querySelector('[data-device-notice]'), null);
  } finally { await older.close(); }
});

test('a failed read keeps the standing device notice; only an answer changes it (#250, ruling 250-5 (2))', async (context) => {
  const calls: string[] = [];
  let push: (() => void) | null = null;
  let fail = false;
  const state = { loss: null, dev: { notices: [enrolled(4)], devices: laptop, you: { admin: false } } as Dev };
  const rt = devRuntime(calls, state, ['devices'], (fn) => { push = fn; });
  const runtime = () => { const r = rt(); return { ...r, api: { ...r.api, devicesList: async () => { calls.push('devices'); if (fail) throw new Error('read failed'); return state.dev as unknown as Record<string, unknown>; } } }; };
  const app = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime }, modules: [] });
  try {
    await flush(app);
    assert.ok(app.document.querySelector('[data-device-notice]'));
    fail = true;
    push!(); await flush(app);
    assert.ok(app.document.querySelector('[data-device-notice]'), 'a failed read did not take the notice away');
    fail = false; state.dev = { notices: [], you: { admin: false } };
    push!(); await flush(app);
    assert.equal(app.document.querySelector('[data-device-notice]'), null, 'an answer with none clears it');
  } finally { await app.close(); }
});

test('the most serious notice stands first, newest within a kind, and an older one says its day (#250, ruling 250-5 (3))', async (context) => {
  // The mount's clock stands at 1_800_000_000 s (test/mount.ts): that is 'today' for the component.
  const today = 1_800_000_000, old = today - 3 * 86_400;
  const state = { loss: null, dev: { notices: [enrolled(9), { id: 3, at: old, kind: 'reuse', device: 'd2', by: null, dismissed_at: null }, { id: 2, at: old, kind: 'revoked', device: 'd1', by: 'host', dismissed_at: null }], devices: laptop, you: { admin: false } } };
  const app = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime([], state) }, modules: [] });
  try {
    await flush(app);
    const text = app.document.querySelector('[data-device-notice]')!.textContent ?? '';
    assert.match(text, /phone was revoked: its key was used out of turn/u, 'a reuse stands before a newer enrolment');
    assert.match(text, /\+2 more/u);
  } finally { await app.close(); }
  // The time a notice carries says its day when it is not today; today's says the clock alone.
  const day = (at: number) => new Date(at * 1000).toLocaleDateString([], { month: 'short', day: 'numeric' });
  for (const [at, dated] of [[old, true], [today, false]] as Array<[number, boolean]>) {
    const one = { loss: null, dev: { notices: [{ ...enrolled(1), at }], devices: laptop, you: { admin: false } } };
    const m = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime([], one) }, modules: [] });
    try {
      await flush(m);
      assert.equal((m.document.querySelector('[data-device-notice]')!.textContent ?? '').includes(day(at)), dated, dated ? 'an older notice says its day' : 'today\u2019s says no day');
    } finally { await m.close(); }
  }
  const key = { loss: null, dev: { notices: [{ id: 1, at: old, kind: 'key_changed', device: null, by: null, dismissed_at: null }, { id: 5, at: old, kind: 'reuse', device: 'd2', by: null, dismissed_at: null }], devices: laptop, you: { admin: false } } };
  const second = await (await compiled).mount(context, { props: { connected: true, server: 'A', runtime: devRuntime([], key) }, modules: [] });
  try {
    await flush(second);
    assert.match(second.document.querySelector('[data-device-notice]')!.textContent ?? '', /The key of this gateway is not the one/u, 'the gateway key change stands before everything');
  } finally { await second.close(); }
});
