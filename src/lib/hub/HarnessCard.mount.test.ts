// Board #214 (ruling 214-1): a harness card's next step leads with the key the app can take. The card and its
// Settings block read ONE "this login can save here" (the block's door), the card's Set opens the block's own
// dialog, and the CLI's own way stays under it as "Or". Rows are #202/#207 payloads as literals.
import test from 'node:test';
import assert from 'node:assert/strict';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./HarnessCard.test.svelte', import.meta.url), []);
const facts = { installed: { state: 'present', version: '0.2.0-rc.2', path: '/usr/local/bin/dsh', reason: null }, answers: { state: 'unknown', reason: 'first_run', count: null } };
const settings = (name: string, set: boolean, withheld: unknown = null) => ({ revision: 2, names: [{ name, set, bound_to: 'x' }], withheld, beside: null });
const DSH = {
  name: 'dsh', program: 'dsh', ...facts, set_up: { state: 'missing', reason: 'env_unset', basis: 'presence', via: null, missing: ['DEEPSEEK_API_KEY'] },
  state: 'set_key', counted: false, basis: { kind: 'env_missing', names: ['DEEPSEEK_API_KEY'] },
  next: { action: 'set_key', line: null, install: null, steps: [{ step: 'add_to_login_shell', name: 'DEEPSEEK_API_KEY' }, { step: 'return' }],
    app: { names: ['DEEPSEEK_API_KEY'], cli: 'tmm agent backends set dsh DEEPSEEK_API_KEY' } },
  files: [], vars: [{ name: 'DEEPSEEK_API_KEY', set: false }], settings: settings('DEEPSEEK_API_KEY', false),
};
const KIRO = {
  name: 'kiro', program: 'kiro-cli', ...facts, set_up: { state: 'unknown', reason: 'test_only', basis: 'presence', via: null, missing: [] },
  state: 'sign_in', counted: false, basis: { kind: 'tested', at: 1796700000, signed_in: false, code: 'not_signed_in' },
  next: { action: 'sign_in', line: 'kiro-cli login --use-device-flow', steps: null, install: null,
    app: { names: ['KIRO_API_KEY'], cli: 'tmm agent backends set kiro KIRO_API_KEY' } },
  files: [], vars: [], settings: settings('KIRO_API_KEY', false),
};
// Withheld: the server sends no app step, so the person's environment leads as before.
const DSH_WITHHELD = { ...DSH, next: { ...DSH.next, app: null }, settings: settings('DEEPSEEK_API_KEY', true, { code: 'env_base_url', detail: 'DEEPSEEK_BASE_URL' }) };

type Listing = 'ok' | 'pending' | 'failed' | 'empty';
function server(row: { name: string }, sealed: boolean, listing: Listing = 'ok') {
  const state = { sealed, caps: ['backend_settings', 'backends_check'] as string[] | undefined, listing, rows: [row] as unknown[], listRevision: 2, listSet: false };
  const capsListeners: ((c: string[] | undefined) => void)[] = [];
  const saves: unknown[][] = [];
  let checks = 0;
  const keyName = (row as unknown as { settings: { names: { name: string }[] } }).settings.names[0]!.name;
  const list = () => ({ backend: row.name, revision: state.listRevision, destination: `${row.name}-dest`, running_old: 0,
    names: [{ name: keyName, kind: 'secret', set: state.listSet, bound_to: `${row.name}-dest`, set_at: state.listSet ? 1 : null }] });
  const runtime = {
    id: 'a',
    connection: { getCaps: () => state.caps, onCaps: (cb: (c: string[] | undefined) => void) => { capsListeners.push(cb); return () => {}; }, isSealed: () => state.sealed },
    api: {
      backendsCheck: async () => { const r = state.rows[Math.min(checks, state.rows.length - 1)]; checks++; return { backends: Array.isArray(r) ? r : [r], scope: 'default', baseline: null }; },
      backendSettingsList: () => state.listing === 'pending' ? new Promise(() => {}) : state.listing === 'failed' ? Promise.reject(new Error('store busy')) : state.listing === 'empty' ? Promise.reject(new Error('')) : Promise.resolve(list()),
      backendSettingsSave: async (...args: unknown[]) => { saves.push(args); return list(); },
    },
  };
  return { runtime, saves, state, checks: () => checks, relogin: (isSealed: boolean) => { state.sealed = isSealed; capsListeners.forEach((cb) => cb(state.caps)); } };
}

async function mount(context: TestContext, row: { name: string }, sealed: boolean, listing: Listing = 'ok', before: (s: ReturnType<typeof server>) => void = () => {}) {
  const s = server(row, sealed, listing);
  before(s);
  const app = await (await compiled).mount(context, {
    props: { runtime: s.runtime, backend: row.name }, modules: [],
    setup(window) { Object.defineProperty(window.navigator, 'clipboard', { configurable: true, value: { writeText: async () => {} } }); },
  });
  const flush = async () => { for (let i = 0; i < 10; i++) await app.flush(); };
  await flush();
  const card = () => app.document.querySelector<HTMLElement>(`section.b-card[aria-label="${row.name}"]`)!;
  const block = () => app.document.querySelector<HTMLElement>('section.b-settings');
  const btn = (el: Element | null, label: string) => [...(el?.querySelectorAll<HTMLButtonElement>('button') ?? [])].find((b) => (b.getAttribute('aria-label') ?? b.textContent?.trim()) === label) ?? null;
  return { ...app, s, flush, card, block, btn, dialog: () => app.document.querySelector<HTMLInputElement>('input.config-input') };
}

test('(a) a login that can save: the card leads with Set here, which opens the block\u2019s own pinned dialog; the shell way follows as Or', async (context) => {
  const app = await mount(context, DSH, true);
  const card = app.card();
  assert.match(card.textContent!, /Set DEEPSEEK_API_KEY, the API key dsh reads, here\. The app gives it only to dsh's managed agents\./u);
  assert.match(card.textContent!, /Or:\s*In a terminal on this server/u);
  assert.ok([...card.querySelectorAll('.b-line')].some((c) => c.textContent === 'export DEEPSEEK_API_KEY='), 'the shell line is still there');
  assert.ok(card.textContent!.indexOf('Set DEEPSEEK_API_KEY,') < card.textContent!.indexOf('Or:'), 'set here leads');
  const set = app.btn(card, 'Set DEEPSEEK_API_KEY')!;
  assert.ok(set && !set.disabled);
  set.click(); await app.flush();
  const input = app.dialog()!;
  assert.equal(input.type, 'password', 'the block\u2019s masked dialog');
  input.value = 'k'; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!.click(); await app.flush();
  assert.deepEqual(JSON.parse(JSON.stringify(app.s.saves)), [['dsh', 2, 'dsh-dest', [{ name: 'DEEPSEEK_API_KEY', value: 'k' }]]], 'pinned to the revision and destination the block read (207-6)');
});

test('(b) one value: on a plain login neither the card nor the block offers Set; when the login can save, both do', async (context) => {
  const app = await mount(context, DSH, false);
  assert.equal(app.btn(app.card(), 'Set DEEPSEEK_API_KEY'), null, 'no dead button on the card');
  assert.match(app.card().textContent!, /To set DEEPSEEK_API_KEY in the app, connect over an encrypted connection\. Or run this on the server:/u);
  assert.ok([...app.card().querySelectorAll('.b-line')].some((c) => c.textContent === 'tmm agent backends set dsh DEEPSEEK_API_KEY'));
  assert.ok(app.btn(app.card(), 'Copy'), 'the line is copied');
  assert.equal(app.btn(app.block(), 'Set')?.disabled, true, 'the block\u2019s Set is not offered either');
  app.s.relogin(true); await app.flush();
  assert.ok(app.btn(app.card(), 'Set DEEPSEEK_API_KEY'), 'the card follows the same value');
  assert.equal(app.btn(app.block(), 'Set')?.disabled, false, 'and so does the block');
  app.s.relogin(false); await app.flush();
  assert.equal(app.btn(app.card(), 'Set DEEPSEEK_API_KEY'), null);
  assert.equal(app.btn(app.block(), 'Set')?.disabled, true);
});

test('a dialog opened from the card closes on a login change, like one opened in the block (207-6)', async (context) => {
  const app = await mount(context, DSH, true);
  app.btn(app.card(), 'Set DEEPSEEK_API_KEY')!.click(); await app.flush();
  const input = app.dialog()!;
  input.value = 'typed'; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  app.s.relogin(true); await app.flush();
  assert.equal(app.dialog(), null, 'closed, its draft dropped');
  assert.match(app.document.body.textContent!, /The connection changed while the dialog was open, so nothing was sent/u);
  assert.equal(app.s.saves.length, 0);
});

test('kiro: the app key leads without presuming one, and its own login sits right under it, unfolded', async (context) => {
  const app = await mount(context, KIRO, true);
  const card = app.card();
  assert.match(card.textContent!, /Set KIRO_API_KEY, the API key kiro reads, here\./u);
  assert.match(card.textContent!, /Or sign in with kiro's own login:/u);
  const login = [...card.querySelectorAll('.b-line')].find((c) => c.textContent === 'kiro-cli login --use-device-flow');
  assert.ok(login && !login.closest('details'), 'the login line is shown, not folded');
  assert.ok(app.btn(card, 'Set KIRO_API_KEY'));
});

test('(c) withheld: the person\u2019s environment leads, as before, and no Set step is offered on the card', async (context) => {
  const app = await mount(context, DSH_WITHHELD, true);
  const card = app.card();
  assert.equal(app.btn(card, 'Set DEEPSEEK_API_KEY'), null);
  assert.doesNotMatch(card.textContent!, /Or:\s*In a terminal on this server/u);
  assert.match(card.textContent!, /add the line below with your key to your login shell's startup file/u);
  assert.ok(app.btn(card, 'Copy'));
});

// Ruling 214-2 (1): on an encrypted login whose settings list has not answered, or failed, whether it can save is
// NOT known: the card keeps today's step and never says "connect with encryption" (the person already has).
for (const listing of ['pending', 'failed'] as const) {
  test(`a sealed login whose settings list is ${listing}: today's step, no encryption sentence, no Set`, async (context) => {
    const app = await mount(context, DSH, true, listing);
    const card = app.card();
    assert.doesNotMatch(card.textContent!, /encrypted connection/u);
    assert.equal(app.btn(card, 'Set DEEPSEEK_API_KEY'), null);
    assert.match(card.textContent!, /add the line below with your key to your login shell's startup file/u, 'today\u2019s step');
    if (listing === 'failed') assert.match(app.document.body.textContent!, /store busy/u, 'the block says its own error');
  });
}

// Ruling 214-3 (3), validator's sequence (note 10): readiness at revision 2 says unset, the list at revision 3 says
// set. The card offers no Set, nothing is dispatched, readiness is read once more for the newer revision, and the
// lead then follows the re-read (here: set in the app, so no key step at all).
test('the card never offers Set over a list that says the key is set; it re-reads readiness once (#214 round 1)', async (context) => {
  const SET_ROW = { ...DSH, set_up: { state: 'present', basis: 'app', via: 'DEEPSEEK_API_KEY', missing: [], reason: null }, state: 'ready', counted: true,
    basis: { kind: 'app', via: 'DEEPSEEK_API_KEY' }, next: { action: 'new_agent', line: null, steps: null, install: null }, settings: { ...settings('DEEPSEEK_API_KEY', true), revision: 3 } };
  const app = await mount(context, DSH, true, 'ok', (s) => { s.state.listRevision = 3; s.state.listSet = true; s.state.rows = [DSH, SET_ROW]; });
  assert.equal(app.btn(app.card(), 'Set DEEPSEEK_API_KEY'), null, 'no Set on the card');
  assert.ok(app.btn(app.block(), 'Replace'), 'the block offers Replace');
  assert.equal(app.s.saves.length, 0, 'nothing dispatched');
  assert.equal(app.s.checks(), 2, 'readiness read once more, for the newer revision');
  assert.match(app.card().textContent!, /dsh is ready \(set in the app: DEEPSEEK_API_KEY\)|ready/u);
  assert.doesNotMatch(app.card().textContent!, /Set DEEPSEEK_API_KEY, the API key/u, 'the lead follows the re-read');
  await app.flush(); await app.flush();
  assert.equal(app.s.checks(), 2, 'once, no loop');
});

// Ruling 214-3 (4): "not known" covers a re-read at a same-cap relogin too, pending and failed.
for (const listing of ['pending', 'failed'] as const) {
  test(`a same-cap relogin whose list re-read is ${listing}: no Set, no encryption sentence${listing === 'failed' ? ', the block says the error' : ''}`, async (context) => {
    const app = await mount(context, DSH, true);
    assert.ok(app.btn(app.card(), 'Set DEEPSEEK_API_KEY'), 'offered before');
    app.s.state.listing = listing;
    app.s.relogin(true); await app.flush();
    assert.equal(app.btn(app.card(), 'Set DEEPSEEK_API_KEY'), null);
    assert.doesNotMatch(app.card().textContent!, /encrypted connection/u);
    assert.equal(app.btn(app.block(), 'Set')?.disabled, true, 'the block offers no Set either');
    if (listing === 'failed') assert.match(app.block()!.textContent!, /store busy/u);
  });
}

// Ruling 214-5 (1), validator note 22: EVERY list read makes the save state "not known" until it answers well. The two
// sites the first round missed: a dialog closed by a newer readiness revision, and a dialog closed after a refused write.
for (const site of ['newer readiness revision', 'refused write'] as const) {
  for (const outcome of ['pending', 'failed'] as const) {
    test(`after a dialog is closed by a ${site}, the list read ${outcome}: no Set on the card or in the block${outcome === 'failed' ? ', the error is said' : ''}`, async (context) => {
      const NEWER = { ...DSH, settings: { ...settings('DEEPSEEK_API_KEY', false), revision: 3 } };
      const app = await mount(context, DSH, true, 'ok', (s) => { s.state.rows = [DSH, NEWER]; });
      app.btn(app.card(), 'Set DEEPSEEK_API_KEY')!.click(); await app.flush();
      assert.ok(app.dialog(), 'the dialog is open');
      app.s.state.listing = outcome;
      if (site === 'refused write') {
        app.s.runtime.api.backendSettingsSave = async () => { throw new Error('the settings changed since you opened this; enter the key again'); };
        const input = app.dialog()!;
        input.value = 'k'; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
        [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!.click(); await app.flush();
      } else {
        // The card's Refresh now says revision 3: the open dialog (pinned at 2) closes and the list is read again.
        app.btn(app.document.body, 'Refresh')!.click(); await app.flush();
      }
      assert.equal(app.dialog(), null, 'the dialog closed');
      assert.equal(app.btn(app.card(), 'Set DEEPSEEK_API_KEY'), null, 'no Set on the card');
      assert.equal(app.btn(app.block(), 'Set')?.disabled, true, 'no Set in the block');
      if (outcome === 'failed') assert.match(app.block()!.textContent!, /store busy/u);
    });
  }
}

// Ruling 214-5 (2): the re-read marker is per backend. Each backend's row at revision 0, its own list at revision 1:
// dsh asks one Refresh, and so does kiro after the switch.
test('a newer list asks its Refresh on each backend, not once for the component (#214 round 2)', async (context) => {
  const s = server(DSH, true);
  s.state.listRevision = 1;
  const DSH0 = { ...DSH, settings: { ...settings('DEEPSEEK_API_KEY', false), revision: 0 } };
  const KIRO0 = { ...KIRO, settings: { ...settings('KIRO_API_KEY', false), revision: 0 } };
  // One readiness report holds both rows, as the page's does; the editor moves from dsh's card to kiro's.
  s.state.rows = [[DSH0, KIRO0]];
  const app = await (await compiled).mount(context, { props: { runtime: s.runtime, backend: 'dsh' }, modules: [] });
  for (let i = 0; i < 10; i++) await app.flush();
  assert.equal(s.checks(), 2, 'dsh: the first Refresh and one re-read');
  await app.setProps({ backend: 'kiro' });
  for (let i = 0; i < 10; i++) await app.flush();
  assert.equal(s.checks(), 3, 'kiro asked its own re-read for its list at the same revision number');
});

// Validator note 34: a rejected read whose error has no text is still a failure: no Set comes back over the old list,
// and the block says the read failed in its own words.
for (const site of ['newer readiness revision', 'refused write'] as const) {
  test(`a read rejected with an empty error after a ${site}: still not known, and said`, async (context) => {
    const NEWER = { ...DSH, settings: { ...settings('DEEPSEEK_API_KEY', false), revision: 3 } };
    const app = await mount(context, DSH, true, 'ok', (s) => { s.state.rows = [DSH, NEWER]; });
    app.btn(app.card(), 'Set DEEPSEEK_API_KEY')!.click(); await app.flush();
    app.s.state.listing = 'empty';
    if (site === 'refused write') {
      app.s.runtime.api.backendSettingsSave = async () => { throw new Error('refused'); };
      const input = app.dialog()!;
      input.value = 'k'; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
      [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!.click(); await app.flush();
    } else {
      app.btn(app.document.body, 'Refresh')!.click(); await app.flush();
    }
    assert.equal(app.btn(app.card(), 'Set DEEPSEEK_API_KEY'), null);
    assert.equal(app.btn(app.block(), 'Set')?.disabled, true);
    assert.match(app.block()!.textContent!, /The settings could not be read from the server\./u);
  });
}
