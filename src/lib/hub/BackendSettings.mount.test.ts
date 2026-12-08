// Board #207: a harness card's Settings block. Write-only rows (Set / Not set, never a value), Set and Replace
// through ui/Dialog with one masked input, Remove through ui/ConfirmDialog, each write typed for the revision
// and destination it was read on, the one Refresh after a save, and the server's withheld reason.
import test from 'node:test';
import assert from 'node:assert/strict';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./BackendSettings.svelte', import.meta.url), []);
const KEY = 'sk-SENTINEL-207-ui';
/** The server's readiness row of a backend that takes settings. */
const ROW = { name: 'dsh', settings: { revision: 0, names: [], withheld: null, beside: null }, vars: [] };

type List = { backend: string; revision: number; destination: string; running_old: number; names: { name: string; kind: 'secret'; set: boolean; bound_to: string; set_at: number | null }[] };
const list = (set: boolean, revision: number, running_old = 0): List => ({
  backend: 'dsh', revision, destination: 'deepseek-official (built-in endpoint)', running_old,
  names: [{ name: 'DEEPSEEK_API_KEY', kind: 'secret', set, bound_to: 'deepseek-official (built-in endpoint)', set_at: set ? 1 : null }],
});

function server(first: List, caps: string[] | undefined = ['backend_settings'], sealed = true) {
  const saves: unknown[][] = [];
  const capsListeners: ((c: string[] | undefined) => void)[] = [];
  const state = { sealed };
  let next: List | Error = first;
  const runtime = {
    id: 'a',
    connection: { getCaps: () => caps, onCaps: (cb: (c: string[] | undefined) => void) => { capsListeners.push(cb); return () => {}; }, isSealed: () => state.sealed },
    api: {
      backendSettingsList: async () => first,
      backendSettingsSave: async (...args: unknown[]) => { saves.push(args); if (next instanceof Error) throw next; first = next; return next; },
    },
  };
  return { runtime, saves, answer: (v: List | Error) => { next = v; }, relogin: (c: string[] | undefined, isSealed: boolean) => { state.sealed = isSealed; capsListeners.forEach((cb) => cb(c)); } };
}

async function mount(context: TestContext, props: Record<string, unknown>) {
  const app = await (await compiled).mount(context, { props, modules: [] });
  const flush = async () => { for (let i = 0; i < 6; i++) await app.flush(); };
  await flush();
  const buttons = () => [...app.document.querySelectorAll('button')].map((b) => b.getAttribute('aria-label') ?? b.textContent?.trim());
  const click = async (label: string) => {
    const b = [...app.document.querySelectorAll<HTMLButtonElement>('button')].find((x) => (x.getAttribute('aria-label') ?? x.textContent?.trim()) === label);
    assert.ok(b, `a ${label} button: ${buttons().join(', ')}`);
    b!.click(); await flush();
  };
  return { ...app, flush, buttons, click, text: () => app.document.body.textContent ?? '' };
}

test('not set: Set opens a masked dialog, the save names the revision and destination, and the value is never shown', async (context) => {
  const s = server(list(false, 0));
  let refreshed = 0;
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: ROW, onSaved: () => { refreshed++; } });
  assert.match(app.text(), /Settings/u);
  assert.match(app.text(), /DEEPSEEK_API_KEY/u);
  assert.match(app.text(), /Not set/u);
  await app.click('Set');
  const input = app.document.querySelector<HTMLInputElement>('input.config-input')!;
  assert.equal(input.type, 'password', 'masked');
  assert.match(app.text(), /It is kept on this server and only given to dsh's agents\. It is never shown again\./u);
  input.value = KEY; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  s.answer(list(true, 1, 2));
  // (a single running agent reads 'agent keeps … it restarts', the frames' fault at 1 on e5fd7325)
  const dialogSet = [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!;
  dialogSet.click(); await app.flush(); await app.flush(); await app.flush();
  assert.deepEqual(JSON.parse(JSON.stringify(s.saves)), [['dsh', 0, 'deepseek-official (built-in endpoint)', [{ name: 'DEEPSEEK_API_KEY', value: KEY }]]]);
  assert.equal(refreshed, 1, 'the card runs its one Refresh');
  assert.equal(app.document.querySelector('input.config-input'), null, 'the dialog closed');
  assert.ok(!app.document.body.innerHTML.includes(KEY), 'the value is nowhere on the page');
  assert.match(app.text(), /Saved\. 2 running dsh agents keep the old setting until they restart\./u);
  s.answer(list(true, 2, 1));
  await app.click('Replace');
  const again = app.document.querySelector<HTMLInputElement>('input.config-input')!;
  again.value = KEY; again.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!.click();
  await app.flush(); await app.flush(); await app.flush();
  assert.match(app.text(), /Saved\. 1 running dsh agent keeps the old setting until it restarts\./u);
  assert.deepEqual(app.buttons().filter((b) => b === 'Replace' || b === 'Remove'), ['Replace', 'Remove']);
});

test('a stale dialog is refused: the server\u2019s words, the value cleared, nothing on the page', async (context) => {
  const s = server(list(true, 3));
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: ROW });
  await app.click('Replace');
  const input = app.document.querySelector<HTMLInputElement>('input.config-input')!;
  input.value = KEY; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  s.answer(new Error('the settings changed since you opened this; enter the key again'));
  [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!.click();
  await app.flush(); await app.flush(); await app.flush();
  assert.match(app.text(), /enter the key again/u);
  assert.equal(app.document.querySelector('input.config-input'), null, 'the dialog closes and the typed key is dropped (ruling 207-6)');
  assert.ok(!app.document.body.innerHTML.includes(KEY));
});

test('Remove asks first, then removes as one revision', async (context) => {
  const s = server(list(true, 4));
  let refreshed = 0;
  // The card's row at the list's revision (a row behind it would ask one re-read of its own, #214 round 1).
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: { ...ROW, settings: { ...ROW.settings, revision: 4 } }, onSaved: () => { refreshed++; } });
  await app.click('Remove');
  assert.match(app.text(), /Remove DEEPSEEK_API_KEY for dsh\?/u);
  assert.match(app.text(), /Running agents keep it until they restart\./u);
  assert.equal(s.saves.length, 0, 'nothing before the confirmation');
  s.answer(list(false, 5));
  const confirm = [...app.document.querySelectorAll<HTMLButtonElement>('[role="alertdialog"] button')].pop()!;
  confirm.click(); await app.flush(); await app.flush(); await app.flush();
  assert.deepEqual(JSON.parse(JSON.stringify(s.saves)), [['dsh', 4, 'deepseek-official (built-in endpoint)', [{ name: 'DEEPSEEK_API_KEY', remove: true }]]]);
  assert.equal(refreshed, 1);
  assert.match(app.text(), /Not set/u);
});

test('the server\u2019s plan says why the key is withheld, and the dsh pane note is there', async (context) => {
  const s = server(list(true, 1));
  const row = { name: 'dsh', settings: { revision: 1, withheld: { code: 'env_base_url', detail: 'DEEPSEEK_BASE_URL' }, beside: null }, vars: [{ name: 'DEEPSEEK_API_KEY', set: true }] };
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row });
  assert.match(app.text(), /Not given to dsh: DEEPSEEK_BASE_URL in the login shell sends it to another endpoint/u);
  assert.match(app.text(), /Overrides the login shell's DEEPSEEK_API_KEY\./u);
  assert.match(app.text(), /a command typed in that shell can read the key/u);
});

test('an older server (no backend_settings cap, and its row carries no settings) shows no block and asks nothing', async (context) => {
  const s = server(list(false, 0), ['backends_check']);
  let listed = 0;
  s.runtime.api.backendSettingsList = async () => { listed++; return list(false, 0); };
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: { name: 'dsh', vars: [] } });
  assert.doesNotMatch(app.text(), /Settings/u);
  assert.equal(listed, 0);
});

test('a backend whose row carries no settings (codex, ruling 207-2) shows no block and asks nothing', async (context) => {
  const s = server(list(false, 0));
  let listed = 0;
  s.runtime.api.backendSettingsList = async () => { listed++; return list(false, 0); };
  const app = await mount(context, { runtime: s.runtime, backend: 'codex', row: { name: 'codex', vars: [] } });
  assert.doesNotMatch(app.text(), /Settings/u);
  assert.equal(listed, 0);
});

test('on a connection without encryption (ruling 207-4) the block says so and offers no write', async (context) => {
  const s = server(list(true, 2), ['backend_settings'], false);
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: ROW });
  assert.match(app.text(), /This connection is not encrypted, so a key is not set over it\./u);
  const disabled = [...app.document.querySelectorAll<HTMLButtonElement>('button')].filter((b) => ['Replace', 'Remove'].includes(b.getAttribute('aria-label') ?? b.textContent?.trim() ?? ''));
  assert.equal(disabled.length, 2);
  assert.ok(disabled.every((b) => b.disabled), 'Replace and Remove are disabled');
  disabled[0]!.click(); await app.flush();
  assert.equal(app.document.querySelector('input.config-input'), null, 'no dialog takes input');
  assert.equal(s.saves.length, 0);
});

test('a downgrade while the dialog is open closes it, drops the draft, and sends nothing (reviewer on d00ad88f)', async (context) => {
  const s = server(list(true, 3));
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: ROW });
  await app.click('Replace');
  const input = app.document.querySelector<HTMLInputElement>('input.config-input')!;
  input.value = KEY; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  s.relogin(['backend_settings'], false); await app.flush(); await app.flush();
  assert.equal(app.document.querySelector('input.config-input'), null, 'the dialog closed');
  assert.match(app.text(), /The connection changed while the dialog was open, so nothing was sent/u);
  assert.equal(s.saves.length, 0);
  assert.ok(!app.document.body.innerHTML.includes(KEY));
  // Back on an encrypted login, the next dialog names the revision it was opened on, not one read later.
  s.relogin(['backend_settings'], true); await app.flush();
  await app.click('Replace');
  s.answer(list(true, 4));
  const again = app.document.querySelector<HTMLInputElement>('input.config-input')!;
  again.value = 'x'; again.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!.click();
  await app.flush(); await app.flush(); await app.flush();
  assert.deepEqual(JSON.parse(JSON.stringify(s.saves)), [['dsh', 3, 'deepseek-official (built-in endpoint)', [{ name: 'DEEPSEEK_API_KEY', value: 'x' }]]]);
});

test('a plain login to a server that takes settings: the heading and why, no rows, nothing asked (ruling 207-8)', async (context) => {
  const s = server(list(false, 0), ['backends_check'], false);
  let listed = 0;
  s.runtime.api.backendSettingsList = async () => { listed++; return list(false, 0); };
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: ROW });
  assert.match(app.text(), /Settings/u);
  assert.match(app.text(), /This connection is not encrypted, so a key is not set over it\./u);
  assert.doesNotMatch(app.text(), /DEEPSEEK_API_KEY/u, 'no rows');
  assert.equal(app.document.querySelectorAll('section.b-settings button').length, 0);
  assert.equal(listed, 0, 'no list call');
});

test('a newer revision learned on the same login closes an open dialog; a save cut by a disconnect is said to be unknown (reviewer on 130ad7f3)', async (context) => {
  const s = server(list(true, 3));
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: ROW });
  await app.click('Replace');
  const input = app.document.querySelector<HTMLInputElement>('input.config-input')!;
  input.value = KEY; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  // The card's Refresh brings a row at revision 4 (another client saved): the dialog closes.
  app.setProps({ row: { ...ROW, settings: { ...ROW.settings, revision: 4 } } }); await app.flush(); await app.flush();
  assert.equal(app.document.querySelector('input.config-input'), null);
  assert.match(app.text(), /The settings changed while the dialog was open/u);
  assert.equal(s.saves.length, 0);
  // An older row (a Refresh not yet run after our own save) does not close a newer dialog.
  app.setProps({ row: { ...ROW, settings: { ...ROW.settings, revision: 1 } } }); await app.flush();
  await app.click('Replace');
  assert.ok(app.document.querySelector('input.config-input'), 'a dialog at the list revision stays open beside an older row');
  // A save that was sent when the connection changes: its outcome is unknown, never "nothing was sent".
  let release: (v: List) => void = () => {};
  s.runtime.api.backendSettingsSave = (...args: unknown[]) => { s.saves.push(args); return new Promise<List>((r) => { release = r; }); };
  const again = app.document.querySelector<HTMLInputElement>('input.config-input')!;
  again.value = 'y'; again.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!.click(); await app.flush();
  s.relogin(['backend_settings'], true); await app.flush(); await app.flush();
  assert.match(app.text(), /whether it was saved is not known/u);
  assert.doesNotMatch(app.text(), /nothing was sent/u);
  release(list(true, 5));
});

test('another backend while a save is in flight: the dialog closes and the late answer lands nowhere (ruling 207-9 walk)', async (context) => {
  const s = server(list(true, 3));
  let release: (v: List) => void = () => {};
  s.runtime.api.backendSettingsSave = (...args: unknown[]) => { s.saves.push(args); return new Promise<List>((r) => { release = r; }); };
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: ROW });
  await app.click('Replace');
  const input = app.document.querySelector<HTMLInputElement>('input.config-input')!;
  input.value = 'z'; input.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
  [...app.document.querySelectorAll<HTMLButtonElement>('.dlg-actions button')].pop()!.click(); await app.flush();
  app.setProps({ backend: 'kiro' }); await app.flush(); await app.flush();
  assert.equal(app.document.querySelector('input.config-input'), null);
  release(list(true, 4)); await app.flush(); await app.flush();
  assert.doesNotMatch(app.text(), /Saved\./u, 'the dsh answer is not shown on the kiro card');
});

test('a newer revision on the same login closes an open Remove confirm too, and the list is read again (ruling 207-9 (a))', async (context) => {
  const s = server(list(true, 5));
  let listed = 0;
  const base = s.runtime.api.backendSettingsList;
  s.runtime.api.backendSettingsList = async () => { listed++; return base(); };
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: { ...ROW, settings: { ...ROW.settings, revision: 5 } } });
  const before = listed;
  await app.click('Remove');
  assert.ok(app.document.querySelector('[role="alertdialog"]'), 'the confirm is open');
  app.setProps({ row: { ...ROW, settings: { ...ROW.settings, revision: 6 } } }); await app.flush(); await app.flush();
  assert.equal(app.document.querySelector('[role="alertdialog"]'), null, 'the confirm closed');
  assert.match(app.text(), /The settings changed while the dialog was open/u);
  assert.equal(listed, before + 1, 'the list was read again');
  assert.equal(s.saves.length, 0);
});

// Limit 207-10 (board #214): the list read again after a login change belongs to the card it was asked for. A
// late answer for dsh, landing after the editor moved to kiro, must not show dsh's names on kiro's card.
test('a list re-read for one card that answers after another card opened is dropped (limit 207-10)', async (context) => {
  const s = server(list(false, 0));
  const pending: { backend: string; resolve: (v: List) => void }[] = [];
  const kiro: List = { backend: 'kiro', revision: 0, destination: 'kiro (built-in)', running_old: 0, names: [{ name: 'KIRO_API_KEY', kind: 'secret', set: false, bound_to: 'kiro (built-in)', set_at: null }] };
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: ROW });
  s.runtime.api.backendSettingsList = (backend?: unknown) => new Promise<List>((resolve) => { pending.push({ backend: String(backend), resolve }); });
  s.relogin(['backend_settings'], true); await app.flush();
  assert.deepEqual(pending.map((p) => p.backend), ['dsh'], 'the re-read is asked for dsh');
  app.setProps({ backend: 'kiro', row: { ...ROW, name: 'kiro' } }); await app.flush();
  pending.find((p) => p.backend === 'kiro')!.resolve(kiro); await app.flush(); await app.flush();
  assert.match(app.text(), /KIRO_API_KEY/u);
  pending.find((p) => p.backend === 'dsh')!.resolve(list(true, 9)); await app.flush(); await app.flush();
  assert.match(app.text(), /KIRO_API_KEY/u, 'kiro\u2019s rows stay');
  assert.doesNotMatch(app.text(), /DEEPSEEK_API_KEY/u, 'the late dsh answer lands nowhere');
});

// #214 round 1 (ruling 214-3 (3)): a list NEWER than the card's row asks the card's one Refresh, once per revision.
test('a list newer than the card\u2019s readiness row asks one Refresh, and not again for the same revision', async (context) => {
  const s = server(list(true, 3));
  let refreshed = 0;
  const app = await mount(context, { runtime: s.runtime, backend: 'dsh', row: { ...ROW, settings: { ...ROW.settings, revision: 2 } }, onSaved: () => { refreshed++; } });
  assert.equal(refreshed, 1);
  app.setProps({ row: { ...ROW, settings: { ...ROW.settings, revision: 2 }, vars: [] } }); await app.flush();
  assert.equal(refreshed, 1, 'no loop while the row is still behind');
  app.setProps({ row: { ...ROW, settings: { ...ROW.settings, revision: 3 } } }); await app.flush();
  assert.equal(refreshed, 1, 'caught up: nothing more');
});
