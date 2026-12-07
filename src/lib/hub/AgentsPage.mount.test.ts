// Bound to one server's scope, as App's provider binds it (board #335 ②b-3):
// its RPCs and its backend catalog are that scope's.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./AgentsPage.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
let hosted: ReturnType<typeof compileMount> | undefined;
function hostFixture() {
  return hosted ??= compileMount(new URL('./AgentsPage.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
}
const alpha = { name: 'alpha', backend: 'codex', model: '', effort: '', system: 'Original',
  skills: '["missing-skill"]', mcp: '["missing-server",{"name":"inline","expanded":true}]' };
function rpc(extra: Record<string, (...args: any[]) => unknown> = {}) {
  return {
    registryList: async () => ({ agents: [alpha, { ...alpha, name: 'beta' }] }),
    teamsList: async () => ({ teams: [] }),
    skillsList: async () => ({ skills: [] }),
    mcpList: async () => ({ mcp: [] }),
    modelsList: async () => ({ models: [] }),
    // The login answer's caps (board #492): unanswered unless a test says.
    getCaps: () => undefined, onCaps: () => {},
    ...extra,
  };
}
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
function command(app: App, name: string) {
  const button = app.document.querySelector<HTMLButtonElement>(`[aria-label="${name}"]`);
  assert.ok(button, name);
  return button;
}
async function openAgent(app: App, name = 'alpha') {
  for (let i = 0; i < 12 && !app.document.querySelector('.r-name'); i++) await app.flush();
  const row = [...app.document.querySelectorAll<HTMLButtonElement>('.side-row')]
    .find(button => button.querySelector('.r-name')?.textContent === name);
  assert.ok(row, name); row.click(); await app.flush();
}
async function text(app: App, value: string) {
  const field = app.document.querySelector<HTMLTextAreaElement>('.editor textarea')!;
  field.value = value;
  field.dispatchEvent(new app.window.Event('input', { bubbles: true }));
  await app.flush();
}

test('Agent Save is disabled for an unchanged definition (#156)', async context => {
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc()] });
  try {
    await openAgent(app);
    assert.equal(command(app, 'Save').disabled, true);
  } finally { await app.close(); }
});

test('Agent Cancel protects the draft, and Keep editing preserves its text (#156)', async context => {
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc()] });
  try {
    await openAgent(app);
    await text(app, 'Unsaved draft');
    command(app, 'Cancel').click(); await app.flush();
    assert.ok(app.document.querySelector('[role=alertdialog]'), 'cancel cannot silently discard');
    command(app, 'Keep editing').click(); await app.flush();
    assert.equal(app.document.querySelector('textarea')?.value, 'Unsaved draft');
    command(app, 'Cancel').click(); await app.flush();
    command(app, 'Discard').click(); await app.flush();
    assert.equal(app.document.querySelector('.editor'), null);
  } finally { await app.close(); }
});

test('Agent Save freezes one payload, blocks duplicates and retains a failed draft for retry (#156)', async context => {
  const writes: any[] = [];
  let reject!: (reason: Error) => void;
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents' },
    modules: [rpc({ registrySave: value => { writes.push(value); return new Promise((_, no) => reject = no); } })],
  });
  try {
    await openAgent(app); await text(app, 'Edited');
    command(app, 'Save').click(); command(app, 'Save').click(); await app.flush();
    assert.equal(writes.length, 1, 'one in-flight write');
    assert.equal(command(app, 'Save').getAttribute('aria-busy'), 'true');
    assert.equal(app.document.querySelector('textarea')?.matches(':disabled'), true, 'submitted fields are locked');
    command(app, 'Cancel').click(); await app.flush();
    assert.ok(app.document.querySelector('.editor'), 'pending exit does not drop the submitted draft');
    assert.equal(writes[0].name, 'alpha');
    assert.equal(writes[0].skills, alpha.skills);
    assert.equal(writes[0].mcp, alpha.mcp);
    reject(new Error('Save failed')); await app.flush();
    assert.equal(app.document.querySelector('textarea')?.value, 'Edited');
    assert.equal(command(app, 'Save').disabled, false);
    assert.match(app.document.querySelector('.err')?.textContent ?? '', /Save failed/);
  } finally { await app.close(); }
});

test('the embedding host uses the same discard guard, including a request held during Save (#156)', async context => {
  let leave!: (action: () => void) => void;
  let finish!: () => void;
  let exits = 0;
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents', onGuardExit: (guard: typeof leave) => { leave = guard; } },
    modules: [rpc({ registrySave: () => new Promise<void>(yes => finish = yes) })],
  });
  try {
    await openAgent(app); await text(app, 'Changed');
    leave(() => exits++); await app.flush();
    assert.equal(exits, 0);
    command(app, 'Keep editing').click(); await app.flush();
    command(app, 'Save').click(); await app.flush();
    leave(() => exits++); await app.flush();
    assert.equal(exits, 0);
    finish();
    for (let i = 0; i < 6; i++) await app.flush();
    assert.equal(exits, 1, 'a held host request is not silently lost');
    assert.equal(app.document.querySelector('.editor'), null);
  } finally { await app.close(); }
});

test('Back covers global instructions and a failed read cannot enable Save (#156)', async context => {
  let back!: () => boolean;
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents', onGoBack: (fn: typeof back) => { back = fn; } },
    modules: [rpc({ globalPromptGet: async () => { throw new Error('Read failed'); } })],
  });
  try {
    app.document.querySelector<HTMLElement>('.ava.global')!.closest('button')!.click();
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(command(app, 'Save').disabled, true);
    assert.match(app.document.querySelector('.err')?.textContent ?? '', /Read failed/);
    assert.equal(back(), true); await app.flush();
    assert.equal(app.document.querySelector('.editor'), null);
  } finally { await app.close(); }
});

test('a late global read cannot overwrite a newer opening of the same document (#156)', async context => {
  const reads: ((value: unknown) => void)[] = [];
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents' },
    modules: [rpc({ globalPromptGet: () => new Promise(yes => reads.push(yes)) })],
  });
  try {
    const open = () => app.document.querySelector<HTMLElement>('.ava.global')!.closest('button')!.click();
    open(); await app.flush();
    command(app, 'Cancel').click(); await app.flush();
    open(); await app.flush();
    reads[1]!({ text: 'New snapshot', path: '/config/AGENTS.md', max_bytes: 4096 });
    await app.flush();
    reads[0]!({ text: 'Old snapshot', path: '/config/AGENTS.md', max_bytes: 4096 });
    await app.flush();
    assert.equal(app.document.querySelector('textarea')?.value, 'New snapshot');
    assert.equal(command(app, 'Save').disabled, true);
  } finally { await app.close(); }
});

test('Ctrl/Cmd Enter shares Save, ignores IME and blocks repeated submission (#156)', async context => {
  let writes = 0;
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents' },
    modules: [rpc({ registrySave: () => { writes++; return new Promise(() => {}); } })],
  });
  try {
    await openAgent(app); await text(app, 'Changed');
    const field = app.document.querySelector('textarea')!;
    for (const ime of [{ isComposing: true }, { keyCode: 229 }]) {
      field.dispatchEvent(new app.window.KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true, ...ime }));
    }
    assert.equal(writes, 0);
    for (const modifier of [{ ctrlKey: true }, { metaKey: true }]) {
      field.dispatchEvent(new app.window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true, ...modifier }));
    }
    await app.flush();
    assert.equal(writes, 1);
  } finally { await app.close(); }
});

test('an invalid MCP draft disables Save without discarding its JSON (#156)', async context => {
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'mcp' },
    modules: [rpc({ mcpList: async () => ({ mcp: [{ name: 'files', def: '{"command":"test"}' }] }) })],
  });
  try {
    await openAgent(app, 'files');
    assert.equal(command(app, 'Save').disabled, true);
    await text(app, '{');
    assert.equal(command(app, 'Save').disabled, true);
    command(app, 'Cancel').click(); await app.flush();
    assert.ok(app.document.querySelector('[role=alertdialog]'));
    command(app, 'Keep editing').click(); await app.flush();
    assert.equal(app.document.querySelector('textarea')?.value, '{');
  } finally { await app.close(); }
});

test('a successful unnamed Skill import returns to its list, not another editor (#156)', async context => {
  const imports: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'skills' },
    modules: [rpc({ skillsImport: async (source: string) => { imports.push(source); return { imported: ['imported'], skipped: [] }; } })],
  });
  try {
    app.document.querySelector<HTMLButtonElement>('.side-row.add')!.click(); await app.flush();
    const source = app.document.querySelectorAll<HTMLInputElement>('.editor input')[1]!;
    source.value = '/fixture';
    source.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
    command(app, 'Import').click();
    for (let i = 0; i < 6; i++) await app.flush();
    assert.deepEqual(imports, ['/fixture']);
    assert.equal(app.document.querySelector('.editor'), null);
  } finally { await app.close(); }
});

test('a hidden page retains its draft and a held deep link opens only after the captured save (#156)', async context => {
  const fixture = await hostFixture();
  let controls!: { show: (value: boolean) => void; edit: (name: string) => void };
  let finish!: () => void;
  let finishReload!: (value: unknown) => void;
  let reads = 0;
  const writes: any[] = [];
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value },
    modules: [rpc({
      registryList: () => ++reads === 1 ? Promise.resolve({ agents: [alpha, { ...alpha, name: 'beta' }] })
        : new Promise(yes => finishReload = yes),
      registrySave: value => { writes.push(value); return new Promise<void>(yes => finish = yes); },
    })],
  });
  try {
    await openAgent(app); await text(app, 'Persist across tabs');
    controls.show(false); await app.flush();
    controls.show(true); await app.flush();
    assert.equal(app.document.querySelector('textarea')?.value, 'Persist across tabs');
    command(app, 'Save').click(); await app.flush();
    controls.edit('beta'); await app.flush();
    assert.equal(app.document.querySelector('.mid h1')?.textContent, 'alpha');
    finish();
    for (let i = 0; i < 5; i++) await app.flush();
    assert.equal(writes[0].name, 'alpha', 'target captured at activation');
    assert.equal(app.document.querySelector('.mid h1')?.textContent, 'beta');
    finishReload({ agents: [alpha, { ...alpha, name: 'beta' }] });
    for (let i = 0; i < 5; i++) await app.flush();
    assert.equal(app.document.querySelector('.mid h1')?.textContent, 'beta', 'late catalog refresh does not close the newer editor');
    assert.equal(app.document.querySelector('textarea')?.value, 'Original');
  } finally { await app.close(); }
});

test('the input mode is offered only where the server says the backend switches, and saves steer (#245)', async context => {
  const fixture = await hostFixture();
  const served = (name: string, input_modes: boolean) => ({ name, icon: `/assets/${name}.svg`, color: `--backend-${name}`, efforts: [], input_modes });
  const writes: any[] = [];
  const app = await fixture.mount(context, {
    props: { ready: () => {}, backends: [served('kiro', true), served('codex', true), served('claude', false)] },
    modules: [rpc({
      registryList: async () => ({ agents: [alpha, { ...alpha, name: 'cc', backend: 'claude' }] }),
      registrySave: async (value: unknown) => { writes.push(value); },
    })],
  });
  const field = () => app.document.querySelector<HTMLButtonElement>('[aria-label="While busy"]');
  try {
    await openAgent(app, 'cc');
    assert.equal(field(), null, 'claude: no switch, no field');
    command(app, 'Cancel').click(); await app.flush();
    await openAgent(app, 'alpha');
    assert.equal(field()?.querySelector('.sel-value')?.textContent, 'Queue', 'queue is the default');
    const steerHint = () => [...app.document.querySelectorAll('.editor .hint')].find(h => /wrong sender/u.test(h.textContent ?? ''));
    assert.equal(steerHint(), undefined, 'no warning while queued');
    field()!.click(); await app.flush();
    [...app.document.querySelectorAll<HTMLButtonElement>('[role=option]')].find(o => o.textContent?.trim() === 'Steer')!.click();
    await app.flush();
    assert.match(steerHint()?.textContent ?? '', /no delivery receipt.*wrong sender/u, 'steer says what it costs');
    command(app, 'Save').click();
    for (let i = 0; i < 5 && !writes.length; i++) await app.flush();
    assert.equal(writes[0]?.input_mode, 'steer');
  } finally { await app.close(); }
});

test('a saved steer survives a missing capability list, and a late list reveals the field (#245, validator 19:33)', async context => {
  const fixture = await hostFixture();
  const served = (name: string, input_modes: boolean) => ({ name, icon: `/assets/${name}.svg`, color: `--backend-${name}`, efforts: [], input_modes });
  const writes: any[] = [];
  let controls!: { serve: (list: unknown) => void };
  const app = await fixture.mount(context, {
    // No backends_list yet (fetch pending, failed, or an older server).
    props: { ready: (value: typeof controls) => controls = value, backends: null },
    modules: [rpc({
      registryList: async () => ({ agents: [{ ...alpha, backend: 'kiro', input_mode: 'steer' }, { ...alpha, name: 'q', backend: 'kiro', input_mode: 'queue' }] }),
      registrySave: async (value: unknown) => { writes.push(value); },
    })],
  });
  const field = () => app.document.querySelector<HTMLButtonElement>('[aria-label="While busy"]');
  try {
    await openAgent(app, 'alpha');
    assert.equal(field()?.querySelector('.sel-value')?.textContent, 'Steer', 'a saved steer is shown even with no list');
    await text(app, 'Edited while the list is missing');
    command(app, 'Save').click();
    for (let i = 0; i < 5 && !writes.length; i++) await app.flush();
    assert.equal(writes[0]?.input_mode, 'steer', 'an unchanged backend keeps its steer');
    for (let i = 0; i < 5; i++) await app.flush();
    await openAgent(app, 'q');
    assert.equal(field(), null, 'queue on an unknown capability: no field yet');
    controls.serve([served('kiro', true), served('claude', false)]);
    await app.flush();
    assert.equal(field()?.querySelector('.sel-value')?.textContent, 'Queue', 'the late list reveals the field in the open editor');
    // With the list known, an explicit move to a backend without the switch
    // resets a steer draft (the one place the editor changes it).
    field()!.click(); await app.flush();
    [...app.document.querySelectorAll<HTMLButtonElement>('[role=option]')].find(o => o.textContent?.trim() === 'Steer')!.click();
    await app.flush();
    app.document.querySelector<HTMLButtonElement>('[aria-label="Backend"]')!.click(); await app.flush();
    [...app.document.querySelectorAll<HTMLButtonElement>('[role=option]')].find(o => o.textContent?.trim() === 'claude')!.click();
    await app.flush();
    assert.equal(field(), null, 'claude: the field goes with the switch');
    command(app, 'Save').click();
    for (let i = 0; i < 5 && writes.length < 2; i++) await app.flush();
    assert.deepEqual([writes[1]?.backend, writes[1]?.input_mode], ['claude', 'queue']);
  } finally { await app.close(); }
});

test('Team disclosure is not an edit; its actual role uses the guarded Save (#156)', async context => {
  const writes: any[] = [];
  const team = { name: 'squad', description: 'Rules', members: JSON.stringify([
    { name: 'dev', base: 'alpha', role: 'Implement' }, { name: 'reviewer', base: 'beta', role: 'Review' },
  ]) };
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'teams' },
    modules: [rpc({ teamsList: async () => ({ teams: [team] }), teamsSave: async value => { writes.push(value); return {}; } })],
  });
  try {
    await openAgent(app, 'squad');
    assert.equal(command(app, 'Save').disabled, true);
    app.document.querySelectorAll<HTMLButtonElement>('.member-summary')[1]!.click(); await app.flush();
    assert.equal(command(app, 'Save').disabled, true, 'folding does not mutate the payload');
    const role = app.document.querySelector<HTMLTextAreaElement>('.member-body textarea')!;
    role.value = 'Review carefully';
    role.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
    command(app, 'Save').click(); command(app, 'Save').click();
    for (let i = 0; i < 5; i++) await app.flush();
    assert.equal(writes.length, 1);
    assert.equal(JSON.parse(writes[0].members)[1].role, 'Review carefully');
    assert.equal(app.document.querySelector('.editor'), null);
  } finally { await app.close(); }
});

// Board #155: the team changed since the editor read it. The save names the rev it read; the
// server refuses a stale one with the team now; the form stays open, keeps the person's edit and
// takes what changed underneath (the rules text, a member's model, a member added), and the
// second save goes on the new rev. A team from an older server (no rev) saves as before.
test('a stale team save keeps the edit, rebases it over the newer team and saves on its rev (#155)', async context => {
  const writes: any[] = [];
  const members = (extra: object[] = [], model = '') => JSON.stringify([
    { name: 'dev', base: 'alpha', role: 'Implement', model }, { name: 'reviewer', base: 'beta', role: 'Review' }, ...extra]);
  const team = { name: 'squad', description: 'Rules', members: members(), rev: 'r1' };
  const current = { name: 'squad', description: 'Rules v2', members: members([{ name: 'scout', base: 'alpha', role: 'Scout' }], 'm9'), rev: 'r2' };
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'teams' },
    modules: [rpc({ teamsList: async () => ({ teams: [team] }), teamsSave: async (value: any) => {
      writes.push(value);
      if (writes.length === 1) throw Object.assign(new Error('team changed since it was read'), { code: -32012, data: { current } });
      return { rev: 'r3' };
    } })],
  });
  try {
    await openAgent(app, 'squad');
    app.document.querySelectorAll<HTMLButtonElement>('.member-summary')[1]!.click(); await app.flush();
    const role = app.document.querySelector<HTMLTextAreaElement>('.member-body textarea')!;
    role.value = 'Review carefully';
    role.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
    command(app, 'Save').click();
    for (let i = 0; i < 5; i++) await app.flush();
    assert.equal(writes[0].base, 'r1', 'the save names the rev it read');
    assert.ok(app.document.querySelector('.editor'), 'the form stays open');
    assert.match(app.document.querySelector('.editor [role=alert]')?.textContent ?? '', /changed since you opened it/u);
    assert.equal(app.document.querySelector<HTMLTextAreaElement>('.editor textarea')!.value, 'Rules v2', 'the newer rules text, untouched by the person');
    assert.equal(command(app, 'Save').disabled, false, 'the person\u2019s edit is still unsaved');
    command(app, 'Save').click();
    for (let i = 0; i < 5; i++) await app.flush();
    assert.equal(writes.length, 2);
    const saved = JSON.parse(writes[1].members);
    assert.deepEqual([writes[1].base, writes[1].description], ['r2', 'Rules v2']);
    assert.deepEqual(saved.map((m: any) => [m.name, m.role, m.model]), [['dev', 'Implement', 'm9'], ['reviewer', 'Review carefully', ''], ['scout', 'Scout', '']],
      'their model and their new member, and my role');
    assert.equal(app.document.querySelector('.editor'), null, 'saved and closed');
  } finally { await app.close(); }
});

// Board #178: the cap is the server's `agent_cap` (16 by default), not a number in the editor.
// A team of eight still offers Add member, the counter is the bare count, and a save the
// server refuses shows the server's own words where every save error shows.
test('the team editor has no cap of its own: a ninth member is added and the server judges the save (#178)', async context => {
  const writes: any[] = [];
  const refusal = 'a team may have at most 8 members (agent_cap 8 in config.toml), got 9';
  const team = { name: 'squad', description: 'Rules', members: JSON.stringify(
    Array.from({ length: 8 }, (_, i) => ({ name: `m${i}`, base: 'alpha', role: 'r' }))) };
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'teams' },
    modules: [rpc({ teamsList: async () => ({ teams: [team] }), teamsSave: async (value: any) => { writes.push(value); throw new Error(refusal); } })],
  });
  try {
    await openAgent(app, 'squad');
    assert.equal(app.document.querySelector('.members-count')?.textContent, '8');
    command(app, 'Add member').click(); await app.flush();
    assert.equal(app.document.querySelectorAll('.member').length, 9);
    assert.equal(app.document.querySelector('.members-count')?.textContent, '9');
    assert.ok(app.document.querySelector('[aria-label="Add member"]'), 'still offered: the server holds the cap');
    const name = [...app.document.querySelectorAll<HTMLInputElement>('.member.open input.config-input')].find(i => i.placeholder === 'dev')!;
    name.value = 'm8'; name.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
    command(app, 'Save').click();
    for (let i = 0; i < 5; i++) await app.flush();
    assert.equal(JSON.parse(writes[0].members).length, 9);
    assert.ok(app.document.querySelector('.editor'), 'the refused form stays open');
    assert.match(app.document.querySelector('.editor [role=alert]')?.textContent ?? '', /agent_cap 8 in config\.toml/u);
  } finally { await app.close(); }
});

test('a team read from a server without revs saves with no base, as before (#155)', async context => {
  const writes: any[] = [];
  const team = { name: 'squad', description: 'Rules', members: JSON.stringify([{ name: 'dev', base: 'alpha', role: 'Implement' }]) };
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'teams' },
    modules: [rpc({ teamsList: async () => ({ teams: [team] }), teamsSave: async (value: any) => { writes.push(value); return {}; } })],
  });
  try {
    await openAgent(app, 'squad');
    const rules = app.document.querySelector<HTMLTextAreaElement>('.editor textarea')!;
    rules.value = 'Rules 2'; rules.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
    command(app, 'Save').click();
    for (let i = 0; i < 5; i++) await app.flush();
    assert.equal(writes.length, 1);
    assert.equal(Object.hasOwn(writes[0], 'base'), false);
  } finally { await app.close(); }
});

// Owner #336: "在启动 Agent 的时候如果是 kiro 默认就给我使用 steer 模式吧". A NEW
// draft starts in the mode the server names for its backend, and an explicit
// backend pick takes that backend's default. A STORED definition is opened
// with the mode it was saved with (the #245 tests above: a stored queue kiro
// shows Queue).
test('a new kiro agent or bare kiro member starts in steer, and a backend pick takes its default (#336)', async context => {
  const fixture = await hostFixture();
  const served = (name: string, input_modes: boolean, default_input_mode?: 'steer') =>
    ({ name, icon: `/assets/${name}.svg`, color: `--backend-${name}`, efforts: [], input_modes, ...(default_input_mode ? { default_input_mode } : {}) });
  const writes: any[] = [];
  const teamWrites: any[] = [];
  const team = { name: 'squad', description: '', members: JSON.stringify([{ name: 'dev', base: 'alpha', role: 'Implement' }]) };
  let controls!: { section: (value: string) => void };
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value, backends: [served('kiro', true, 'steer'), served('codex', true), served('claude', false)] },
    modules: [rpc({
      registrySave: async (value: unknown) => { writes.push(value); },
      teamsList: async () => ({ teams: [team] }),
      teamsSave: async (value: any) => { teamWrites.push(value); return {}; },
    })],
  });
  const mode = (root: ParentNode = app.document) => root.querySelector<HTMLButtonElement>('[aria-label="While busy"]')?.querySelector('.sel-value')?.textContent ?? null;
  const pick = async (label: string, option: string, root: ParentNode = app.document) => {
    root.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)!.click(); await app.flush();
    [...app.document.querySelectorAll<HTMLButtonElement>('[role=option]')].find(o => o.textContent?.trim() === option)!.click();
    await app.flush();
  };
  try {
    for (let i = 0; i < 12 && !app.document.querySelector('.side-row.add'); i++) await app.flush();
    app.document.querySelector<HTMLButtonElement>('.side-row.add')!.click(); await app.flush();
    assert.equal(mode(), 'Steer', 'a new agent on the default backend (kiro) starts in steer');
    await pick('Backend', 'codex');
    assert.equal(mode(), 'Queue', 'codex can switch, but its default is queue');
    await pick('Backend', 'claude');
    assert.equal(mode(), null, 'claude: no switch, no field');
    await pick('Backend', 'kiro');
    assert.equal(mode(), 'Steer', 'back on kiro: its default again');
    const name = app.document.querySelector<HTMLInputElement>('.editor input[placeholder="reviewer"]')!;
    name.value = 'fresh';
    name.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
    command(app, 'Save').click();
    for (let i = 0; i < 5 && !writes.length; i++) await app.flush();
    assert.deepEqual([writes[0]?.backend, writes[0]?.input_mode], ['kiro', 'steer'], 'and it saves steer');

    for (let i = 0; i < 5; i++) await app.flush();
    controls.section('teams'); await app.flush();
    await openAgent(app, 'squad');
    const member = () => app.document.querySelectorAll<HTMLElement>('.member')[0]!;
    await pick('Member source', 'Bare coding agent', member());
    assert.equal(mode(member()), 'Steer', 'a member turned into a new bare kiro starts in steer');
    command(app, 'Save').click();
    for (let i = 0; i < 5 && !teamWrites.length; i++) await app.flush();
    const members = JSON.parse(teamWrites[0].members);
    assert.deepEqual([members[0].agent?.backend, members[0].agent?.input_mode], ['kiro', 'steer']);
  } finally { await app.close(); }
});

// Reviewer P2 on 99e233c3: the default is where a NEW draft STARTS. A mode
// the person picked, or a stored one, is not moved to a default by a backend
// pick or by a backend list that lands late; only a steer the picked backend
// cannot carry becomes queue (the #245 rule above).
test('a picked or stored mode survives a backend pick, and a late list moves only an untouched new draft (#336)', async context => {
  const fixture = await hostFixture();
  const served = (name: string, input_modes: boolean, default_input_mode?: 'steer') =>
    ({ name, icon: `/assets/${name}.svg`, color: `--backend-${name}`, efforts: [], input_modes, ...(default_input_mode ? { default_input_mode } : {}) });
  const list = [served('kiro', true, 'steer'), served('codex', true), served('claude', false)];
  let controls!: { serve: (value: unknown) => void };
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value, backends: null },
    modules: [rpc({ registryList: async () => ({ agents: [alpha, { ...alpha, name: 'ks', backend: 'kiro', input_mode: 'steer' }] }) })],
  });
  const mode = () => app.document.querySelector('[aria-label="While busy"] .sel-value')?.textContent ?? null;
  const pick = async (label: string, option: string) => {
    app.document.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)!.click(); await app.flush();
    [...app.document.querySelectorAll<HTMLButtonElement>('[role=option]')].find(o => o.textContent?.trim() === option)!.click();
    await app.flush();
  };
  const newAgent = async () => { app.document.querySelector<HTMLButtonElement>('.side-row.add')!.click(); await app.flush(); };
  try {
    for (let i = 0; i < 12 && !app.document.querySelector('.side-row.add'); i++) await app.flush();
    await newAgent();
    assert.equal(mode(), null, 'no list yet: a queue draft shows no field');
    controls.serve(list); await app.flush();
    assert.equal(mode(), 'Steer', 'the late list gives the untouched new kiro its default');
    command(app, 'Cancel').click(); await app.flush();
    assert.equal(app.document.querySelector('[role=alertdialog]'), null, 'following the default is not an edit: no discard prompt');

    await newAgent();
    await pick('While busy', 'Queue');
    await pick('Backend', 'codex');
    assert.equal(mode(), 'Queue', 'a picked queue stays queue on codex');
    await pick('Backend', 'kiro');
    assert.equal(mode(), 'Queue', 'and on kiro: the pick is not replaced by the default');
    controls.serve(list); await app.flush();
    assert.equal(mode(), 'Queue', 'nor by a list that lands again');
    command(app, 'Cancel').click(); await app.flush();
    command(app, 'Discard').click(); await app.flush();

    await openAgent(app, 'alpha');
    assert.equal(mode(), 'Queue', 'a stored codex def (no mode = queue)');
    await pick('Backend', 'kiro');
    assert.equal(mode(), 'Queue', 'moved to kiro, it keeps its stored queue');
    command(app, 'Cancel').click(); await app.flush();
    command(app, 'Discard').click(); await app.flush();
    await openAgent(app, 'ks');
    await pick('Backend', 'codex');
    assert.equal(mode(), 'Steer', 'a stored kiro steer moved to codex keeps steer: codex carries it');
  } finally { await app.close(); }
});

test('a server that names no default keeps a new draft at queue (#336)', async context => {
  const fixture = await hostFixture();
  const app = await fixture.mount(context, {
    // An older server: input_modes, but no default_input_mode.
    props: { ready: () => {}, backends: [{ name: 'kiro', icon: '/assets/kiro.svg', color: '--backend-kiro', efforts: [], input_modes: true }] },
    modules: [rpc()],
  });
  try {
    for (let i = 0; i < 12 && !app.document.querySelector('.side-row.add'); i++) await app.flush();
    app.document.querySelector<HTMLButtonElement>('.side-row.add')!.click(); await app.flush();
    assert.equal(app.document.querySelector('[aria-label="While busy"] .sel-value')?.textContent, 'Queue');
  } finally { await app.close(); }
});

test('a team\'s bare member takes the same input-mode field (#245)', async context => {
  const fixture = await hostFixture();
  const served = (name: string, input_modes: boolean) => ({ name, icon: `/assets/${name}.svg`, color: `--backend-${name}`, efforts: [], input_modes });
  const writes: any[] = [];
  const team = { name: 'squad', description: '', members: JSON.stringify([
    { name: 'dev', base: 'alpha', role: 'Implement' },
    { name: 'raw', base: '', role: 'Raw', agent: { name: 'raw', backend: 'kiro', model: '', effort: '', input_mode: 'queue', system: 'Bare.', skills: '[]', mcp: '[]' } },
  ]) };
  let controls!: { section: (value: string) => void };
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value, backends: [served('kiro', true), served('codex', true), served('claude', false)] },
    modules: [rpc({ teamsList: async () => ({ teams: [team] }), teamsSave: async (value: any) => { writes.push(value); return {}; } })],
  });
  try {
    controls.section('teams'); await app.flush();
    await openAgent(app, 'squad');
    const bareField = () => app.document.querySelectorAll<HTMLElement>('.member')[1]?.querySelector<HTMLButtonElement>('[aria-label="While busy"]');
    app.document.querySelectorAll<HTMLButtonElement>('.member-summary')[1]!.click(); await app.flush();
    assert.ok(bareField(), 'the bare member has the field');
    bareField()!.click(); await app.flush();
    [...app.document.querySelectorAll<HTMLButtonElement>('[role=option]')].find(o => o.textContent?.trim() === 'Steer')!.click();
    await app.flush();
    assert.ok([...app.document.querySelectorAll('.editor .hint')].some(h => /wrong sender/u.test(h.textContent ?? '')), 'the same cost hint');
    command(app, 'Save').click();
    for (let i = 0; i < 5 && !writes.length; i++) await app.flush();
    const members = JSON.parse(writes[0].members);
    assert.equal(members[1].agent.input_mode, 'steer', 'the bare member saves steer');
    assert.equal(members[0].agent, null, 'the derived member carries no definition of its own');
    assert.equal(members[0].input_mode, '', 'an untouched derived member inherits');
  } finally { await app.close(); }
});

test('a member derived from a registry agent overrides its input mode, or inherits it (#254)', async context => {
  // Owner 2026-09-28: "team 内的 agent … 应该需要能单独配置". The same field, with
  // an "inherit (<base's mode>)" default, only where the BASE's backend switches.
  const fixture = await hostFixture();
  const served = (name: string, input_modes: boolean) => ({ name, icon: `/assets/${name}.svg`, color: `--backend-${name}`, efforts: [], input_modes });
  const writes: any[] = [];
  const team = { name: 'squad', description: '', members: JSON.stringify([
    { name: 'dev', base: 'kb', role: 'Implement' },
    { name: 'cc', base: 'cb', role: 'Review' },
  ]) };
  let controls!: { section: (value: string) => void };
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value, backends: [served('kiro', true), served('claude', false)] },
    modules: [rpc({
      registryList: async () => ({ agents: [{ ...alpha, name: 'kb', backend: 'kiro', input_mode: 'steer' }, { ...alpha, name: 'cb', backend: 'claude' }] }),
      teamsList: async () => ({ teams: [team] }),
      teamsSave: async (value: any) => { writes.push(value); return {}; },
    })],
  });
  try {
    controls.section('teams'); await app.flush();
    await openAgent(app, 'squad');
    const body = (i: number) => app.document.querySelectorAll<HTMLElement>('.member')[i];
    const field = (i: number) => body(i)?.querySelector<HTMLButtonElement>('[aria-label="While busy"]');
    assert.equal(field(0)?.querySelector('.sel-value')?.textContent, 'same as base (Steer)', 'empty inherits, and says what it inherits');
    assert.ok([...body(0)!.querySelectorAll('.hint')].some(h => /wrong sender/u.test(h.textContent ?? '')), 'an inherited steer still says what it costs');
    app.document.querySelectorAll<HTMLButtonElement>('.member-summary')[1]!.click(); await app.flush();
    assert.equal(field(1), null, 'a claude base cannot switch: no field');
    app.document.querySelectorAll<HTMLButtonElement>('.member-summary')[0]!.click(); await app.flush(); // one open at a time
    field(0)!.click(); await app.flush();
    [...app.document.querySelectorAll<HTMLButtonElement>('[role=option]')].find(o => o.textContent?.trim() === 'Queue')!.click();
    await app.flush();
    command(app, 'Save').click();
    for (let i = 0; i < 5 && !writes.length; i++) await app.flush();
    const members = JSON.parse(writes[0].members);
    assert.deepEqual([members[0].input_mode, members[1].input_mode], ['queue', ''], 'the override is saved; the claude member stays inherit');
    assert.equal(members[0].agent, null, 'still a derived member');
  } finally { await app.close(); }
});

test('Escape enters the same dirty-exit guard after the Select has dismissed itself (#156)', async context => {
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc()] });
  try {
    await openAgent(app); await text(app, 'Unsaved');
    const select = app.document.querySelector<HTMLButtonElement>('.sel-trigger')!;
    select.click(); await app.flush();
    const escape = () => select.dispatchEvent(new app.window.KeyboardEvent('keydown', {
      key: 'Escape', bubbles: true, cancelable: true,
    }));
    escape(); await app.flush();
    assert.equal(app.document.querySelector('[role=listbox]'), null);
    assert.equal(app.document.querySelector('[role=alertdialog]'), null, 'first Escape belongs to the Select');
    escape(); await app.flush();
    assert.ok(app.document.querySelector('[role=alertdialog]'), 'second Escape protects the draft');
  } finally { await app.close(); }
});

test('Skill refresh invalidates older same-path file and file-list replies (#156)', async context => {
  const files: ((value: unknown) => void)[] = [], lists: ((value: unknown) => void)[] = [];
  const skill = { name: 'docs', source: '/fixture/docs', description: 'Documentation' };
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'skills' },
    modules: [rpc({
      skillsList: async () => ({ skills: [skill] }),
      skillsRefresh: async () => ({}),
      skillsFiles: () => new Promise(yes => lists.push(yes)),
      skillsFile: () => new Promise(yes => files.push(yes)),
    })],
  });
  try {
    await openAgent(app, 'docs');
    command(app, 'Refresh').click();
    for (let i = 0; i < 5; i++) await app.flush();
    lists[1]!({ files: [{ path: 'SKILL.md', size: 200 }, { path: 'new.txt', size: 10 }] });
    files[1]!({ content: 'New documentation' });
    await app.flush();
    files[0]!({ content: 'Old documentation' });
    lists[0]!({ files: [{ path: 'SKILL.md', size: 100 }] });
    await app.flush();
    assert.match(app.document.querySelector('.md-doc')?.textContent ?? '', /New documentation/);
    assert.equal(app.document.querySelectorAll('.file-row').length, 2);
  } finally { await app.close(); }
});

test('compact configuration confirmations use the existing sheet form (#156)', async context => {
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents' }, modules: [rpc()],
    setup(window) {
      const match = window.matchMedia;
      window.matchMedia = query => Object.assign(match(query), { matches: query === '(max-width: 760px)' });
    },
  });
  try {
    await openAgent(app); await text(app, 'Unsaved');
    command(app, 'Cancel').click(); await app.flush();
    assert.ok(app.document.querySelector('[role=alertdialog]')?.classList.contains('sheet'));
  } finally { await app.close(); }
});

test('a built-in Skill description is readable without an edit affordance (#156)', async context => {
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'skills' },
    modules: [rpc({
      skillsList: async () => ({ skills: [{ name: 'builtin', source: 'builtin', description: 'Read-only description' }] }),
      skillsFiles: async () => ({ files: [] }), skillsFile: async () => ({ content: '' }),
    })],
  });
  try {
    await openAgent(app, 'builtin');
    assert.equal(app.document.querySelector('.desc-view'), null);
    assert.equal(app.document.querySelector('.desc-readonly')?.textContent, 'Read-only description');
    assert.equal(command(app, 'Save').disabled, true);
  } finally { await app.close(); }
});

// #167, 2026-09-12: baseline errors were already visible in the modal note.
// Separate alert/error ownership while preserving busy/Back and retry behavior.
for (const kind of ['agent', 'team', 'skill', 'mcp'] as const) {
  test(`${kind} deletion preserves busy Back and retry with a separate modal alert (#167)`, async context => {
    const names = { agent: 'alpha', team: 'squad', skill: 'docs', mcp: 'files' };
    const section = { agent: 'agents', team: 'teams', skill: 'skills', mcp: 'mcp' }[kind];
    const deletes = { agent: 'registryDelete', team: 'teamsDelete', skill: 'skillsDelete', mcp: 'mcpDelete' };
    const calls: string[] = [];
    let back!: () => boolean, reject!: (error: Error) => void;
    const app = await (await compiled).mount(context, {
      props: { visible: true, section, onGoBack: (value: typeof back) => back = value },
      modules: [rpc({
        teamsList: async () => ({ teams: [{ name: 'squad', description: '', members: '[{"name":"dev","base":"alpha"}]' }] }),
        skillsList: async () => ({ skills: [{ name: 'docs', source: '/fixture', description: '' }] }),
        skillsFiles: async () => ({ files: [] }), skillsFile: async () => ({ content: '' }),
        mcpList: async () => ({ mcp: [{ name: 'files', def: '{"command":"test"}' }] }),
        [deletes[kind]]: (name: string) => { calls.push(name); return new Promise((_, no) => reject = no); },
      })],
    });
    try {
      await openAgent(app, names[kind]);
      command(app, 'Delete').click(); await app.flush();
      const confirm = () => app.document.querySelector<HTMLButtonElement>('.dlg-actions button:last-child')!;
      confirm().click(); confirm().click(); await app.flush();
      assert.equal(back(), true, 'busy Back is consumed');
      app.document.querySelector<HTMLElement>('.dlg-backdrop')!.click();
      const escape = new app.window.KeyboardEvent('keydown', { key: 'Escape', cancelable: true });
      app.window.dispatchEvent(escape); await app.flush();
      assert.equal(escape.defaultPrevented, true);
      assert.equal(app.document.querySelector('[role=alertdialog]')?.getAttribute('aria-busy'), 'true');
      assert.deepEqual(calls, [names[kind]]);
      reject(new Error('Deletion refused')); await app.flush();
      assert.ok(app.document.querySelector('[role=alertdialog]'), 'existing retry guard stays intact');
      assert.match(app.document.querySelector('[role=alertdialog] [role=alert]')?.textContent ?? '', /Deletion refused/);
      assert.doesNotMatch(app.document.querySelector('.dlg-note')?.textContent ?? '', /Deletion refused/);
      assert.equal(confirm().disabled, false);
      confirm().click(); await app.flush();
      assert.deepEqual(calls, [names[kind], names[kind]]);
      assert.equal(app.document.querySelector('[role=alertdialog] [role=alert]'), null);
    } finally { await app.close(); }
  });
}

test('a completed deletion releases the editor before a failed refresh and cannot clear a newer deletion (#167)', async context => {
  const reads: ((error: Error) => void)[] = [];
  const writes: string[] = [];
  let initial = true, finishBeta!: () => void;
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents' },
    modules: [rpc({
      registryList: () => {
        if (initial) { initial = false; return Promise.resolve({ agents: [alpha, { ...alpha, name: 'beta' }] }); }
        return new Promise((_, no) => reads.push(no));
      },
      registryDelete: name => {
        writes.push(name);
        return name === 'alpha' ? Promise.resolve() : new Promise<void>(yes => finishBeta = yes);
      },
    })],
  });
  try {
    await openAgent(app);
    command(app, 'Delete').click(); await app.flush();
    app.document.querySelector<HTMLButtonElement>('.dlg-actions button:last-child')!.click();
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(app.document.querySelector('[role=alertdialog]'), null);
    await openAgent(app, 'beta');
    assert.equal(app.document.querySelector('.mid h1')?.textContent, 'beta', 'catalog refresh is not a pending mutation');
    command(app, 'Delete').click(); await app.flush();
    app.document.querySelector<HTMLButtonElement>('.dlg-actions button:last-child')!.click(); await app.flush();
    reads[0]!(new Error('Catalog unavailable'));
    for (let i = 0; i < 6; i++) await app.flush();
    assert.equal(app.document.querySelector('[role=alertdialog]')?.getAttribute('aria-busy'), 'true',
      'old refresh cleanup cannot clear the new mutation busy state');
    assert.deepEqual(writes, ['alpha', 'beta']);
    finishBeta();
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(app.document.querySelector('[role=alertdialog]'), null);
  } finally { await app.close(); }
});

test('a committed host section change invalidates old delete completion and cleanup (#167)', async context => {
  const fixture = await hostFixture();
  let controls!: { section: (value: string) => void };
  let rejectOld!: (error: Error) => void, rejectNew!: (error: Error) => void;
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value },
    modules: [rpc({
      teamsList: async () => ({ teams: [{ name: 'squad', description: '', members: '[{"name":"dev","base":"alpha"}]' }] }),
      registryDelete: () => new Promise((_, no) => rejectOld = no),
      teamsDelete: () => new Promise((_, no) => rejectNew = no),
    })],
  });
  try {
    await openAgent(app);
    command(app, 'Delete').click(); await app.flush();
    app.document.querySelector<HTMLButtonElement>('.dlg-actions button:last-child')!.click(); await app.flush();
    controls.section('teams'); await app.flush();
    assert.equal(app.document.querySelector('[role=alertdialog]'), null, 'the host committed a different view');
    await openAgent(app, 'squad');
    command(app, 'Delete').click(); await app.flush();
    app.document.querySelector<HTMLButtonElement>('.dlg-actions button:last-child')!.click(); await app.flush();
    rejectOld(new Error('Old rejection')); await app.flush();
    assert.equal(app.document.querySelector('[role=alertdialog]')?.getAttribute('aria-busy'), 'true');
    assert.equal(app.document.querySelector('[role=alertdialog] [role=alert]'), null);
    rejectNew(new Error('Current rejection')); await app.flush();
    assert.match(app.document.querySelector('[role=alertdialog] [role=alert]')?.textContent ?? '', /Current rejection/);
  } finally { await app.close(); }
});

test('a save the server could not apply to running agents is said on the page, and is not undone (#411)', async context => {
  for (const props of [{ visible: true }, { visible: true, section: 'agents' }]) {
    const writes: any[] = [];
    const app = await (await compiled).mount(context, {
      props,
      modules: [rpc({
        registrySave: async (value: unknown) => {
          writes.push(value);
          return { ok: true, name: 'alpha', unapplied: [
            { project: '/work/tmux-mobile', window: 'dsh-1', definition: 'alpha', kind: 'failed', error: 'permission denied' },
            { project: '/work/other', window: 'dsh-2', definition: '', kind: 'unknown', error: 'its recipe is not readable' },
          ] };
        },
      })],
    });
    try {
      await openAgent(app); await text(app, 'Edited persona');
      command(app, 'Save').click();
      for (let i = 0; i < 8 && !app.document.querySelector('[role=alert]'); i++) await app.flush();
      assert.equal(writes.length, 1, 'the save went through');
      assert.equal(app.document.querySelector('.editor'), null, 'the editor closed: the declaration is saved, not rolled back');
      const alert = app.document.querySelector('[role=alert]')?.textContent ?? '';
      assert.match(alert, /Saved, but running agents still use the old settings/u, JSON.stringify(props));
      assert.match(alert, /dsh-1 \(tmux-mobile\): permission denied/u, 'it names the window, its project and the reason');
      const [failed = '', unconfirmed = ''] = alert.split('application not confirmed');
      assert.ok(!failed.includes('dsh-2') && unconfirmed.includes('dsh-2 (other): its recipe is not readable') && !unconfirmed.includes('dsh-1'), 'a home that could not be confirmed is not claimed to run the old settings');
    } finally { await app.close(); }
  }
});

// Board #90 round 2 (reviewer note 19, orchestrator note 21): a harness
// default saved from Backends returns to Backends, and the #411 outcome is
// said there, in the one alert, on the desktop page and on a compact section.
test('a harness default saved from Backends says there what running agents did not apply (#411, #90 round 2)', async context => {
  for (const layout of ['desktop', 'reduced', 'compact'] as const) {
    let unapplied = true;
    const app = await (await compiled).mount(context, {
      props: layout === 'compact' ? { visible: true, section: 'backends' } : { visible: true },
      modules: [rpc({
        registryList: async () => ({ agents: listed }),
        registrySave: async () => (unapplied ? { ok: true, name: 'kiro', unapplied: [
          { project: '/work/teammux', window: 'kiro-1', definition: 'kiro', kind: 'failed', error: 'permission denied' },
          { project: '/work/other', window: 'kiro-2', definition: '', kind: 'unknown', error: 'its recipe is not readable' },
        ] } : { ok: true, name: 'kiro' }),
      })],
      setup(window) {
        // Reduced (round 3, validator note 27): an 850px desktop page, under
        // sidebar + rows + editor (960), so the main column is hidden once the
        // editor closes and the rows column is the return surface.
        if (layout === 'reduced') Object.defineProperty(window.HTMLElement.prototype, 'clientWidth', { configurable: true, get() { return this.classList?.contains('agents-root') ? 850 : 0; } });
        if (layout !== 'compact') { window.localStorage.setItem('tmux_agents_cat', 'backends'); return; }
        const match = window.matchMedia;
        window.matchMedia = query => Object.assign(match(query), { matches: query === '(max-width: 760px)' });
      },
    });
    try {
      for (const round of [1, 2]) {
        unapplied = round === 1;
        await listedRows(app, true);
        harnessRow(app, 'kiro').click(); await app.flush();
        await text(app, `Edited persona ${round}`);
        command(app, 'Save').click();
        for (let i = 0; i < 10; i++) await app.flush();
        assert.equal(app.document.querySelector('.editor'), null, `${layout}: the editor closed, nothing rolled back`);
        assert.ok(harnessRow(app, 'kiro'), `${layout}: back on the harness rows`);
        // The visible return surface (reviewer note 22): the desktop page's
        // main column; on a compact section the rows list (the sidebar), since
        // .mid is hidden there once the editor closes, so .mid holds none.
        if (layout === 'reduced') assert.ok(app.document.querySelector('.agents-root.reduced'), 'the pane is reduced');
        const shown = { desktop: 'main.mid [role=alert]', reduced: '.cat-rows [role=alert]', compact: '.sidebar [role=alert]' }[layout];
        const alert = app.document.querySelector(shown)?.textContent ?? '';
        if (layout !== 'desktop') assert.equal(app.document.querySelector('main.mid [role=alert]'), null, `${layout}: no copy in the hidden column`);
        else assert.equal(app.document.querySelector('.cat-rows [role=alert]'), null, 'one alert on the desktop page');
        if (round === 1) {
          assert.match(alert, /Saved, but running agents still use the old settings/u, layout);
          assert.match(alert, /kiro-1 \(teammux\): permission denied/u, 'names the window, its project and the reason');
          assert.match(alert, /application not confirmed[\s\S]*kiro-2 \(other\): its recipe is not readable/u, 'unconfirmed is told apart');
        } else {
          assert.equal(alert, '', `${layout}: a save every running agent took stays quiet`);
        }
      }
    } finally { await app.close(); }
  }
});

test('a save every running agent took shows no alert (#411)', async context => {
  const app = await (await compiled).mount(context, {
    props: { visible: true },
    modules: [rpc({ registrySave: async () => ({ ok: true, name: 'alpha' }) })],
  });
  try {
    await openAgent(app); await text(app, 'Edited persona');
    command(app, 'Save').click();
    for (let i = 0; i < 8; i++) await app.flush();
    assert.equal(app.document.querySelector('.editor'), null);
    assert.equal(app.document.querySelector('[role=alert]'), null);
  } finally { await app.close(); }
});

test('a refused definition list says why where its rows would be, and opens nothing to save (#451 delta 2)', async context => {
  const writes: unknown[] = [];
  const reason = "agent 'old': its stored mcp is not valid JSON of the expected shape, so no agent definition is listed";
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents' },
    modules: [rpc({ registryList: async () => { throw Object.assign(new Error(reason), { code: -32603 }); }, registrySave: (v: unknown) => { writes.push(v); return Promise.resolve({}); } })],
  });
  try {
    for (let i = 0; i < 12 && !app.document.querySelector('[role=alert]'); i++) await app.flush();
    assert.equal(app.document.querySelector('[role=alert]')?.textContent, reason);
    const rows = [...app.document.querySelectorAll('.side-row .r-name')].map(n => n.textContent);
    assert.ok(!rows.includes('alpha') && !rows.includes('old'), `no definition row: ${rows}`);
    assert.equal(app.document.querySelector('.editor'), null, 'no draft opens');
    assert.deepEqual(writes, [], 'and nothing can be saved from it');
  } finally { await app.close(); }
});

test('an inline MCP server the editor does not show goes back with its "<set>" markers, byte for byte (#451)', async context => {
  const writes: any[] = [];
  const masked = { ...alpha, mcp: '["files",{"name":"inline","command":"c","env":{"KIRO_API_KEY":"<set>"},"headers":{"Authorization":"<set>"}}]' };
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents' },
    modules: [rpc({ registryList: async () => ({ agents: [masked] }), registrySave: (v: unknown) => { writes.push(v); return Promise.resolve({}); } })],
  });
  try {
    await openAgent(app); await text(app, 'Only the persona changed');
    command(app, 'Save').click(); await app.flush();
    assert.equal(writes.length, 1);
    assert.equal(writes[0].system, 'Only the persona changed');
    assert.equal(writes[0].mcp, masked.mcp, 'the server restores each marker from the stored row');
  } finally { await app.close(); }
});

// Reviewer P1-B on #451: a list read BEFORE the refusal must not stay saveable — its old
// "[]" carries no marker, and a marker-free save is the repair path, so it would overwrite
// the field the server just refused to list. Closed or open, nothing of that kind saves.
for (const open of [false, true]) {
  test(`a list refused after a good read closes ${open ? 'the open draft' : 'its cached rows'} to saving, keeping the text (#451 P1-B)`, async context => {
    const fixture = await hostFixture();
    let controls!: { show: (value: boolean) => void };
    let reads = 0;
    const writes: unknown[] = [];
    const reason = "agent 'alpha': its stored mcp is not valid JSON of the expected shape, so no agent definition is listed";
    const app = await fixture.mount(context, {
      props: { ready: (value: typeof controls) => controls = value },
      modules: [rpc({
        registryList: async () => {
          if (++reads === 1) return { agents: [alpha] };
          throw Object.assign(new Error(reason), { code: -32603 });
        },
        registrySave: (v: unknown) => { writes.push(v); return Promise.resolve({}); },
      })],
    });
    try {
      if (open) { await openAgent(app); await text(app, 'Only the persona changed'); }
      else for (let i = 0; i < 12 && !app.document.querySelector('.r-name'); i++) await app.flush();
      controls.show(false); await app.flush();
      controls.show(true);
      for (let i = 0; i < 8; i++) await app.flush();
      assert.equal(reads, 2, 'the page read the list again');
      const rows = [...app.document.querySelectorAll('.side-row .r-name')].map(n => n.textContent);
      assert.ok(!rows.includes('alpha'), `the cached row is not offered: ${rows}`);
      if (open) {
        assert.equal(app.document.querySelector('textarea')?.value, 'Only the persona changed', 'the draft text is kept');
        assert.equal(command(app, 'Save').disabled, true, 'but it cannot be saved');
        assert.match(app.document.querySelector('.editor .err')?.textContent ?? '', /not valid JSON/u, 'and it says why');
        command(app, 'Save').click(); await app.flush();
      } else {
        assert.equal(app.document.querySelector('.editor'), null, 'no editor can be opened from it');
      }
      assert.deepEqual(writes, [], 'nothing was saved');
    } finally { await app.close(); }
  });
}

test('a timed-out list read is not a refusal: the last rows stay editable (#451 P1-B)', async context => {
  const fixture = await hostFixture();
  let controls!: { show: (value: boolean) => void };
  let reads = 0;
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value },
    modules: [rpc({ registryList: async () => { if (++reads === 1) return { agents: [alpha] }; throw new Error('RPC timeout'); } })],
  });
  try {
    for (let i = 0; i < 12 && !app.document.querySelector('.r-name'); i++) await app.flush();
    controls.show(false); await app.flush();
    controls.show(true);
    for (let i = 0; i < 8; i++) await app.flush();
    assert.equal(reads, 2);
    assert.equal(app.document.querySelector('[role=alert]'), null, 'no refusal is shown');
    await openAgent(app);
    assert.ok(app.document.querySelector('.editor'), 'the last list is still there to edit');
  } finally { await app.close(); }
});

// Reviewer P1-B residual on #451: list answers are ordered by request, per kind. Read 1 lands;
// read 2 is HELD; read 3 answers at once; then read 2 is released. Only the newest read may
// publish rows, a refusal or a recovery.
async function heldReads(context: any, second: 'success' | 'refusal', third: 'success' | 'refusal') {
  const fixture = await hostFixture();
  let controls!: { show: (value: boolean) => void };
  let reads = 0;
  let release!: () => void;
  const writes: unknown[] = [];
  const reason = "agent 'alpha': its stored mcp is not valid JSON of the expected shape, so no agent definition is listed";
  const refused = () => Object.assign(new Error(reason), { code: -32603 });
  const answer = (kind: 'success' | 'refusal') => kind === 'success' ? Promise.resolve({ agents: [alpha] }) : Promise.reject(refused());
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value },
    modules: [rpc({
      registryList: () => {
        const n = ++reads;
        if (n === 1) return Promise.resolve({ agents: [alpha] });
        if (n === 2) return new Promise((yes, no) => { release = () => second === 'success' ? yes({ agents: [alpha] }) : no(refused()); });
        return answer(third);
      },
      registrySave: (v: unknown) => { writes.push(v); return Promise.resolve({}); },
    })],
  });
  const settle = async () => { for (let i = 0; i < 8; i++) await app.flush(); };
  const again = async () => { controls.show(false); await app.flush(); controls.show(true); await settle(); };
  for (let i = 0; i < 12 && !app.document.querySelector('.r-name'); i++) await app.flush();
  await again(); // read 2, held
  await again(); // read 3, answered
  release(); await settle();
  const offered = () => [...app.document.querySelectorAll('.side-row .r-name')].some(n => n.textContent === 'alpha');
  return { app, reads: () => reads, writes, offered };
}

test('an older success held in flight does not lift a newer refusal (#451 P1-B residual)', async context => {
  const { app, reads, writes, offered } = await heldReads(context, 'success', 'refusal');
  try {
    assert.equal(reads(), 3);
    assert.equal(offered(), false, 'the rows stay closed after the late success');
    assert.match(app.document.querySelector('[role=alert]')?.textContent ?? '', /not valid JSON/u, 'and the refusal stays said');
    assert.equal(app.document.querySelector('.editor'), null);
    assert.deepEqual(writes, [], 'no payload');
  } finally { await app.close(); }
});

test('an older refusal held in flight does not close a newer success (#451 P1-B residual)', async context => {
  const { app, reads, offered } = await heldReads(context, 'refusal', 'success');
  try {
    assert.equal(reads(), 3);
    assert.equal(offered(), true, 'the newest read lists the rows');
    assert.equal(app.document.querySelector('[role=alert]'), null, 'and no stale refusal covers them');
    await openAgent(app);
    assert.ok(app.document.querySelector('.editor'));
  } finally { await app.close(); }
});

test('a new successful read after a refusal reopens the kind, and clears only the refusal it left (#451 P1-B residual)', async context => {
  const fixture = await hostFixture();
  let controls!: { show: (value: boolean) => void };
  let reads = 0;
  const reason = "agent 'alpha': its stored mcp is not valid JSON of the expected shape, so no agent definition is listed";
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value },
    modules: [rpc({ registryList: async () => {
      if (++reads === 2) throw Object.assign(new Error(reason), { code: -32603 });
      return { agents: [alpha] };
    } })],
  });
  try {
    await openAgent(app); await text(app, 'Kept through the refusal');
    const again = async () => { controls.show(false); await app.flush(); controls.show(true); for (let i = 0; i < 8; i++) await app.flush(); };
    await again();
    assert.equal(command(app, 'Save').disabled, true);
    assert.match(app.document.querySelector('.editor .err')?.textContent ?? '', /not valid JSON/u);
    await again();
    assert.equal(reads, 3);
    assert.equal(app.document.querySelector('textarea')?.value, 'Kept through the refusal');
    assert.equal(command(app, 'Save').disabled, false, 'the draft can be saved again');
    assert.equal(app.document.querySelector('.editor .err'), null, 'the refusal it showed is gone');
  } finally { await app.close(); }
});

// Board #7 (owner 2026-11-05 05:43): harness defaults, the one divider, then
// custom agents; an agent whose harness this server cannot run is greyed,
// says why in words, and still opens. Grouping and availability are the
// server's (registry_list); this pins how the page shows them.
const listed = [
  { ...alpha, name: 'kiro', backend: 'kiro', group: 'default', availability: { state: 'available' } },
  { ...alpha, name: 'grok', backend: 'grok', group: 'default', availability: { state: 'unavailable', reason: 'not_found', missing: [] } },
  { ...alpha, name: 'dsh', backend: 'dsh', group: 'default', availability: { state: 'unavailable', reason: 'not_found', missing: [] } },
  { ...alpha, name: 'pentester', backend: 'kiro', group: 'custom', availability: { state: 'available' } },
];
// ── Backends (board #492 phase 2): the category, the phone section, and the
// one shown-predicate over the server's `backends_check` cap. ──────────────
const KIRO_ROW = {
  name: 'kiro', program: 'kiro-cli',
  installed: { state: 'present', path: '/home/u/.local/bin/kiro-cli', version: '1.2.3', reason: null },
  set_up: { state: 'unknown', basis: 'presence', via: null, missing: [], reason: 'test_only' },
  answers: { state: 'unknown', count: null, reason: 'test_only' },
};
/** A server whose login caps a test can change (a reconnect, another server). */
function capsServer(initial: string[] | undefined) {
  let now = initial;
  const watchers: ((caps: string[] | undefined) => void)[] = [];
  const checks: string[] = [];
  const modules = rpc({
    registryList: async () => ({ agents: listed }),
    getCaps: () => now,
    onCaps: (cb: (caps: string[] | undefined) => void) => { watchers.push(cb); },
    backendsCheck: async (test?: string) => { checks.push(test ?? 'refresh'); return { backends: [KIRO_ROW], scope: 'default', baseline: null }; },
  });
  const set = async (app: App, caps: string[] | undefined) => {
    now = caps;
    for (const w of watchers) w(caps);
    for (let i = 0; i < 6; i++) await app.flush();
  };
  return { modules, set, checks };
}
const categories = (app: App) => [...app.document.querySelectorAll('.sidebar .side-row .r-name')].map((n) => n.textContent);
const settle = async (app: App) => { for (let i = 0; i < 8; i++) await app.flush(); };
const harnessNames = (app: App) => [...app.document.querySelectorAll('.side-row.harness .r-name')].map((n) => n.textContent);
const harnessRow = (app: App, name: string) => [...app.document.querySelectorAll<HTMLButtonElement>('.side-row.harness')].find((r) => r.querySelector('.r-name')?.textContent === name)!;

test('desktop: Backends is a category on every server; the check runs only where announced, one Refresh on entry (#492, #90)', async context => {
  const old = capsServer([]);
  let app = await (await compiled).mount(context, { props: { visible: true }, modules: [old.modules] });
  try {
    await settle(app);
    assert.deepEqual(categories(app).slice(-2), ['MCP servers', 'Backends'], 'board #90: the harness defaults\u2019 page is there on any server');
    const row = [...app.document.querySelectorAll<HTMLButtonElement>('.sidebar .side-row')].find((b) => b.textContent?.includes('Backends'))!;
    row.click(); await settle(app);
    assert.deepEqual(old.checks, [], 'a server known to lack the check is never asked');
    assert.ok(harnessNames(app).includes('kiro'), 'its rows are the harness defaults');
    assert.match(app.document.querySelector('main.mid')?.textContent ?? '', /cannot check whether the CLIs are ready/u, 'and the check says it is not there');
  } finally { await app.close(); }
  const current = capsServer(['mcp_masked', 'backends_check']);
  app = await (await compiled).mount(context, { props: { visible: true }, modules: [current.modules] });
  try {
    await settle(app);
    assert.deepEqual(current.checks, [], 'the page\u2019s mount runs no check');
    const row = [...app.document.querySelectorAll<HTMLButtonElement>('.sidebar .side-row')].find((b) => b.textContent?.includes('Backends'))!;
    row.click(); await settle(app);
    assert.deepEqual(current.checks, ['refresh'], 'entering the category runs its one Refresh');
    assert.ok(app.document.querySelector('.cat-rows .side-row.harness'), 'board #90: a roster column of harness rows');
    assert.match(app.document.querySelector('main.mid')?.textContent ?? '', /kiro[\s\S]*1\.2\.3/u, 'and the check is the main column\u2019s front page');
    row.click(); await settle(app);
    assert.deepEqual(current.checks, ['refresh'], 'choosing the open category again is not a new entry');
  } finally { await app.close(); }
});

test('a stored Backends category stays on any server, and a reconnect keeps its results (#492 P1-B, #90)', async context => {
  const old = capsServer([]);
  let app = await (await compiled).mount(context, {
    props: { visible: true }, modules: [old.modules],
    setup(window) { window.localStorage.setItem('tmux_agents_cat', 'backends'); },
  });
  try {
    await settle(app);
    assert.equal(app.document.querySelector('.sidebar .side-row.open .r-name')?.textContent, 'Backends', 'no fallback since #90');
    assert.deepEqual(old.checks, []);
  } finally { await app.close(); }
  const s = capsServer(['backends_check']);
  app = await (await compiled).mount(context, {
    props: { visible: true }, modules: [s.modules],
    setup(window) { window.localStorage.setItem('tmux_agents_cat', 'backends'); },
  });
  try {
    await settle(app);
    assert.deepEqual(s.checks, ['refresh'], 'a stored category on screen is an entry');
    await s.set(app, undefined);
    assert.ok(categories(app).includes('Backends'), 'a reconnect keeps the category');
    assert.match(app.document.querySelector('.backends')?.textContent ?? '', /Waiting for the connection to check\.[\s\S]*kiro[\s\S]*1\.2\.3/u,
      'and its last results, said to be waiting');
    await s.set(app, ['backends_check']);
    assert.deepEqual(s.checks, ['refresh'], 'and nothing re-runs by itself');
    await s.set(app, []);
    assert.ok(categories(app).includes('Backends'), 'known to lack the check: the category stays');
    assert.equal(app.document.querySelector('.sidebar .side-row.open .r-name')?.textContent, 'Backends');
  } finally { await app.close(); }
});

// Board #203 (ruling 203-1) changed this row: the phone's rows carry the
// server's summary and each row's state word, so their entry runs its ONE
// Refresh (before, #90: nothing ran until a harness opened). Opening a
// harness is a new entry with its own one Refresh.
test('phone: the Backends section lists one row per harness; the rows and a harness each run one Refresh at entry (#492, #90, #203)', async context => {
  const s = capsServer(['backends_check']);
  const app = await (await compiled).mount(context, {
    props: { visible: false, section: 'backends' }, modules: [s.modules],
    setup(window) {
      const match = window.matchMedia;
      window.matchMedia = query => Object.assign(match(query), { matches: query === '(max-width: 760px)' });
    },
  });
  try {
    await settle(app);
    await app.setProps({ visible: true }); await settle(app);
    assert.deepEqual(s.checks, ['refresh'], 'the rows\u2019 entry is one Refresh (#203)');
    assert.deepEqual(harnessNames(app), ['kiro', 'claude', 'codex', 'grok', 'omp'], 'one row per backend, in the served order');
    harnessRow(app, 'kiro').click(); await settle(app);
    assert.deepEqual(s.checks, ['refresh', 'refresh'], 'opening a harness is one more entry, never two sections at once');
    assert.equal(app.document.querySelector('.editor .fact-path')?.textContent, '/home/u/.local/bin/kiro-cli', 'its facts, path selectable, inside its editor');
    assert.equal(app.document.querySelector<HTMLButtonElement>('.editor [aria-label="Backend"]')!.disabled, true, 'its backend stays fixed (#84)');
  } finally { await app.close(); }
});

// Board #203: the rows end with the SERVER's state word, the phone shows its
// summary above them, and a harness editor leads with its one card; persona,
// skills and MCP fold under one line. Rows from #202's shape note.
const STATED = [
  { ...KIRO_ROW, state: 'test', counted: false, basis: { kind: 'reason', code: 'test_only' }, next: { action: 'test', line: null, steps: null, install: null }, files: [], vars: [] },
  { name: 'grok', program: 'grok', installed: { state: 'missing', path: null, version: null, reason: 'not_found' }, set_up: { state: 'present', basis: 'presence', via: 'auth.json', missing: [], reason: null }, answers: { state: 'unknown', count: null, reason: 'first_run' },
    state: 'install', counted: false, basis: { kind: 'reason', code: 'not_found' }, next: { action: 'install', line: 'curl -fsSL https://x.ai/cli/install.sh | bash', steps: null, install: null }, files: [], vars: [] },
];
function statedServer() {
  const checks: string[] = [];
  const modules = rpc({
    registryList: async () => ({ agents: listed }),
    getCaps: () => ['backends_check'], onCaps: () => {},
    backendsCheck: async (test?: string) => { checks.push(test ?? 'refresh'); return { backends: STATED, scope: 'default', baseline: null, summary: { ready: 0, total: 2, unverified: [], next: [{ state: 'test', names: ['kiro'] }, { state: 'install', names: ['grok'] }] } }; },
  });
  return { modules, checks };
}
const phone = (window: { matchMedia: (q: string) => MediaQueryList }) => {
  const match = window.matchMedia;
  window.matchMedia = (query: string) => Object.assign(match(query), { matches: query === '(max-width: 760px)' });
};

test('phone: the rows end with the server\u2019s state word and the summary sits above them (#203)', async context => {
  const s = statedServer();
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'backends' }, modules: [s.modules], setup: phone as never });
  try {
    await settle(app);
    assert.deepEqual(s.checks, ['refresh']);
    assert.match(app.document.querySelector('.b-summary')?.textContent ?? '', /0 of 2 ready/u);
    const word = (name: string) => harnessRow(app, name).querySelector('.h-word')?.textContent;
    assert.deepEqual([word('kiro'), word('grok')], ['Test', 'Install']);
    assert.equal(harnessRow(app, 'claude').querySelector('.h-word'), null, 'a backend the answer does not name says nothing');
    assert.equal(app.document.querySelector('.b-step'), null, 'no Next steps list on the phone');
  } finally { await app.close(); }
});

test('a harness editor leads with its card, then the model fields; persona, skills and MCP fold (#203)', async context => {
  const s = statedServer();
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'backends' }, modules: [s.modules], setup: phone as never });
  try {
    await settle(app);
    harnessRow(app, 'grok').click(); await settle(app);
    const editor = app.document.querySelector('.editor')!;
    const card = editor.querySelector('section.b-card[aria-label="grok"]');
    assert.ok(card, 'the card');
    assert.match(card!.textContent!, /grok is not installed on this server\./u);
    const order = [...editor.querySelectorAll('section.b-card, input[aria-label="Model"], details.fold')].map((e) => e.matches('section.b-card') ? 'card' : e.matches('details') ? 'fold' : 'model');
    assert.deepEqual(order, ['card', 'fold', 'model', 'fold'], 'the card (its Details fold inside it), the model, then the one fold');
    const more = [...editor.querySelectorAll<HTMLDetailsElement>('details.fold')].at(-1)!;
    assert.match(more.querySelector('summary')!.textContent!, /Persona, skills, MCP servers/u);
    assert.equal(more.open, false);
    assert.ok(more.querySelector('textarea'), 'the persona is inside the fold');
  } finally { await app.close(); }
});

test('a custom agent\u2019s editor has no card and no fold (#203)', async context => {
  const s = statedServer();
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [s.modules] });
  try {
    await openAgent(app, 'pentester');
    assert.equal(app.document.querySelector('.editor .b-card, .editor details.fold'), null);
    assert.ok(app.document.querySelector('.editor textarea'), 'its persona stays in the open');
  } finally { await app.close(); }
});

// Board #511 P3: the model field's label, Retry and request scoping.
const modelField = (app: App) => app.document.querySelector<HTMLInputElement>('.editor input[aria-label="Model"]')!;
const hints = (app: App) => [...app.document.querySelectorAll('.editor .hint')].map((p) => p.textContent ?? '');
const answer = (extra: Record<string, unknown> = {}) => ({ backend: 'codex', models: ['m1', 'm2'], kind: 'authoritative', complete: true,
  list_reason: null, default: 'gpt-base', default_reason: null, ...extra });

test('the empty model field wears the baseline default, and a stored model is never replaced by it (#511)', async context => {
  const stored = { ...alpha, name: 'beta', model: 'my-pin' };
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({
    registryList: async () => ({ agents: [alpha, stored] }),
    modelsList: async () => answer(),
  })] });
  try {
    await openAgent(app);
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(modelField(app).value, '', 'the field stays empty');
    assert.equal(modelField(app).placeholder, 'default: gpt-base', 'only the label says the default');
    await openAgent(app, 'beta');
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(modelField(app).value, 'my-pin', 'a stored model is kept as stored');
  } finally { await app.close(); }
});

test('a failed model list offers Retry, a list that does not exist does not (#511)', async context => {
  let calls = 0;
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({
    modelsList: async () => { calls++; if (calls === 1) throw new Error('lost'); return answer(); },
  })] });
  try {
    await openAgent(app);
    for (let i = 0; i < 4; i++) await app.flush();
    assert.ok(hints(app).some((h) => h.includes('could not be read')), `failure said: ${hints(app)}`);
    assert.equal(modelField(app).placeholder, 'default unknown', 'a failure is not an empty catalogue with a default');
    command(app, 'Retry').click();
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(calls, 2, 'Retry asked again');
    assert.ok(!hints(app).some((h) => h.includes('could not be read')), 'and the failure is gone');
    assert.equal(modelField(app).placeholder, 'default: gpt-base');
  } finally { await app.close(); }

  const none = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({
    modelsList: async () => answer({ models: null, kind: null, list_reason: 'not_listed', default: 'deepseek-flash' }),
  })] });
  try {
    await openAgent(none);
    for (let i = 0; i < 4; i++) await none.flush();
    assert.equal(none.document.querySelector('.editor [aria-label="Retry"]'), null, 'no list is a fact: no Retry');
    assert.equal(modelField(none).placeholder, 'default: deepseek-flash', 'the default survives without a list');
  } finally { await none.close(); }

  const old = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({
    modelsList: async () => ({ backend: 'codex', models: ['m1'] }),
  })] });
  try {
    await openAgent(old);
    for (let i = 0; i < 4; i++) await old.flush();
    assert.equal(modelField(old).placeholder, 'backend default', 'an older server: the generic label');
    assert.equal(old.document.querySelector('.editor [aria-label="Retry"]'), null);
  } finally { await old.close(); }
});

test('a late answer after switching backend lands on its own backend, never on the one shown (#511)', async context => {
  const pending: Record<string, (r: unknown) => void> = {};
  const kiroDef = { ...alpha, name: 'beta', backend: 'kiro' };
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({
    registryList: async () => ({ agents: [alpha, kiroDef] }),
    modelsList: (backend: string) => new Promise((resolve) => { pending[backend] = resolve; }),
  })] });
  try {
    await openAgent(app);            // codex: asked, unanswered
    await openAgent(app, 'beta');    // kiro: asked, unanswered
    for (let i = 0; i < 4; i++) await app.flush();
    pending.codex!(answer({ default: 'codex-base' }));   // the late answer
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(modelField(app).placeholder, 'backend default', 'codex\'s answer does not paint kiro\'s field');
    pending.kiro!(answer({ backend: 'kiro', default: null, default_reason: 'not_derivable' }));
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(modelField(app).placeholder, 'backend default', 'kiro has no derivable default');
    await openAgent(app);
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(modelField(app).placeholder, 'default: codex-base', 'and codex kept its own answer');
  } finally { await app.close(); }
});

// P3 review P1-A: a default that could not be read is its own failure beside a
// good list, with Retry, and never the generic "backend default".
test('a default that could not be read beside a good list says so and offers Retry (#511)', async context => {
  let calls = 0;
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({
    modelsList: async () => { calls++; return calls === 1 ? answer({ default: null, default_reason: 'unreadable' }) : answer(); },
  })] });
  try {
    await openAgent(app);
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(modelField(app).placeholder, 'default unknown');
    assert.ok(hints(app).some((h) => h.includes('default model this server would start')), `the default's failure: ${hints(app)}`);
    assert.ok(!hints(app).some((h) => h.includes('model list could not be read')), 'the list itself is fine');
    command(app, 'Retry').click();
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(calls, 2, 'Retry asked again');
    assert.equal(modelField(app).placeholder, 'default: gpt-base');
    assert.equal(app.document.querySelector('.editor [aria-label="Retry"]'), null);
  } finally { await app.close(); }
});

// P3 review P2-C: a new visit to the editor reads the default afresh; it is
// never kept as a startup fact for the page's life.
test('a new editor visit reads the models afresh, and the field stays empty (#511)', async context => {
  let baseline = 'first';
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({
    modelsList: async () => answer({ default: baseline }),
  })] });
  try {
    await openAgent(app);
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(modelField(app).placeholder, 'default: first');
    baseline = 'second';
    await openAgent(app, 'beta');
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(modelField(app).placeholder, 'default: second', 'the next visit asked again');
    assert.equal(modelField(app).value, '', 'and the label is never written into the field');
  } finally { await app.close(); }
});

// P3 review P1-B: a team member's model field gets the same notes and Retry.
// A derived member's empty field inherits its BASE definition, so it never
// wears the backend's baseline and the default's failure is not its fact.
test('team members show a failed or cut model list with Retry, and a derived member still inherits (#511)', async context => {
  const team = { name: 'squad', description: '', members: JSON.stringify([
    { name: 'raw', base: '', role: 'Raw', agent: { name: 'raw', backend: 'kiro', model: '', effort: '', input_mode: 'queue', system: 'Bare.', skills: '[]', mcp: '[]' } },
    { name: 'dev', base: 'alpha', role: 'Implement', model: 'pinned' },
    { name: 'rev', base: 'alpha', role: 'Review' },
  ]) };
  const calls: Record<string, number> = {};
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'teams' }, modules: [rpc({
    teamsList: async () => ({ teams: [team] }),
    modelsList: async (backend: string) => {
      calls[backend] = (calls[backend] ?? 0) + 1;
      if (calls[backend] === 1) throw new Error('lost');
      return backend === 'kiro'
        ? answer({ backend, kind: 'suggestions', complete: false, list_reason: 'overflow', default: 'k-base' })
        : answer({ backend, default: null, default_reason: 'unreadable' });
    },
  })] });
  const body = (i: number) => app.document.querySelectorAll<HTMLElement>('.member')[i]!;
  const notes = (i: number) => [...body(i).querySelectorAll('.hint')].map((h) => h.textContent ?? '');
  const field = (i: number) => body(i).querySelector<HTMLInputElement>('input[aria-label="Model"]')!;
  const open = async (i: number) => { app.document.querySelectorAll<HTMLButtonElement>('.member-summary')[i]!.click(); await app.flush(); };
  try {
    await openAgent(app, 'squad');
    for (let i = 0; i < 4; i++) await app.flush();
    // The bare member: both facts failed with the call.
    assert.ok(notes(0).some((h) => h.includes('model list could not be read')), `bare failure: ${notes(0)}`);
    assert.equal(field(0).placeholder, 'default unknown');
    body(0).querySelector<HTMLButtonElement>('[aria-label="Retry"]')!.click();
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(calls.kiro, 2, 'Retry asked again');
    assert.ok(notes(0).some((h) => h.includes('Only part of the declared models')), `cut list said: ${notes(0)}`);
    assert.equal(field(0).placeholder, 'default: k-base');
    // The derived members: the same list failure and Retry, but the field inherits.
    await open(1);
    assert.ok(notes(1).some((h) => h.includes('model list could not be read')), `derived failure: ${notes(1)}`);
    assert.equal(field(1).value, 'pinned', 'a stored override is kept');
    body(1).querySelector<HTMLButtonElement>('[aria-label="Retry"]')!.click();
    for (let i = 0; i < 4; i++) await app.flush();
    assert.equal(calls.codex, 2);
    assert.deepEqual(notes(1).filter((h) => h.includes('could not be read')), [], 'the backend default is not a derived member\'s fact');
    assert.equal(body(1).querySelector('[aria-label="Retry"]'), null);
    await open(2);
    assert.equal(field(2).value, '', 'an empty override stays empty');
    assert.equal(field(2).placeholder, 'same as base', 'and inherits its base, never the backend default');
  } finally { await app.close(); }
});

async function listedRows(app: App, harness: boolean, scope = '') {
  const sel = harness ? '.side-row.harness' : `${scope} .side-row:not(.add):not(.harness)`.trim();
  for (let i = 0; i < 12 && !app.document.querySelector(sel); i++) await app.flush();
  return [...app.document.querySelectorAll(sel)].map((r) => r.querySelector('.r-name')?.textContent);
}
for (const layout of ['desktop', 'compact'] as const) {
  test(`the Agents list is the custom agents; Backends is one row per harness, greying an unusable one in words (${layout}, #7, #90)`, async context => {
    const compact = layout === 'compact';
    const mount = (section: string | null, cat = 'agents') => compiled.then((c) => c.mount(context, {
      props: section ? { visible: true, section } : { visible: true },
      modules: [rpc({ registryList: async () => ({ agents: listed }) })],
      setup(window) {
        if (!compact) { window.localStorage.setItem('tmux_agents_cat', cat); return; }
        const match = window.matchMedia;
        window.matchMedia = query => Object.assign(match(query), { matches: query === '(max-width: 760px)' });
      },
    }));
    let app = await mount(compact ? 'agents' : null);
    try {
      assert.deepEqual(await listedRows(app, false, compact ? '.sidebar' : '.cat-rows'), compact ? ['Instructions for every agent', 'pentester'] : ['pentester'], 'custom agents only');
      assert.equal(app.document.querySelector('.side-h'), null, 'no group headings');
      if (!compact) assert.match(app.document.querySelector('.sidebar .side-row.open')?.textContent ?? '', /Agents\s*1/u, 'the count counts custom agents');
    } finally { await app.close(); }
    app = await mount(compact ? 'backends' : null, 'backends');
    try {
      assert.deepEqual(await listedRows(app, true), ['kiro', 'claude', 'codex', 'grok', 'omp']);
      // Board #84: greyed in its row, ONE line high; the reason in words as
      // the row's title and in its editor (#7: not colour alone).
      const grok = harnessRow(app, 'grok');
      assert.ok(grok.classList.contains('unavailable'));
      assert.equal(grok.querySelector('.r-sub'), null, 'no second line');
      assert.equal(grok.title, 'Unavailable: grok not on the managed PATH', 'the reason in words, not colour alone');
      assert.ok(!harnessRow(app, 'kiro').classList.contains('unavailable'));
      assert.equal(harnessRow(app, 'kiro').title, '', 'an available row carries no reason');
      assert.equal(harnessRow(app, 'codex').disabled, true, 'a backend with no default definition has nothing to open');
      assert.equal(harnessRow(app, 'codex').title, 'This server has no default definition for this harness.');
      const dot = (r: HTMLElement) => (r.querySelector('.h-dot') as HTMLElement).style.background;
      assert.notEqual(dot(grok), dot(harnessRow(app, 'kiro')), 'the one dot language tells them apart too');
      grok.click(); await app.flush();
      assert.ok(app.document.querySelector('.editor'), 'an unavailable definition still opens');
      assert.ok([...app.document.querySelectorAll('.editor .hint')].some((h) => h.textContent?.trim() === 'Unavailable: grok not on the managed PATH'), 'the editor says why');
    } finally { await app.close(); }
  });
}

// Board #84 (owner 2026-11-08 16:04): a harness default keeps its backend.
// Its editor shows the backend greyed (the server refuses a change too);
// a custom agent's backend stays a choice.
test('a harness default shows its backend greyed; a custom agent keeps the choice (#84)', async context => {
  const backend = (app: App) => app.document.querySelector<HTMLButtonElement>('.editor [aria-label="Backend"]')!;
  let app = await (await compiled).mount(context, { props: { visible: true, section: 'backends' }, modules: [rpc({ registryList: async () => ({ agents: listed }) })] });
  try {
    await listedRows(app, true);
    harnessRow(app, 'kiro').click(); await app.flush();
    assert.equal(backend(app).disabled, true, 'a harness default stays on its backend');
    assert.match(backend(app).textContent ?? '', /kiro/u, 'and shows it');
    assert.equal(app.document.querySelector<HTMLInputElement>('.editor input.config-input')!.readOnly, true, 'name read-only as before');
  } finally { await app.close(); }
  app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({ registryList: async () => ({ agents: listed }) })] });
  try {
    await openAgent(app, 'pentester');
    assert.equal(backend(app).disabled, false, 'a custom agent can move');
  } finally { await app.close(); }
});

// Board #90 round 1 (validator note 6, orchestrator note 9): a harness opened
// from Backends keeps Backends as its category, the person's return
// destination; a custom agent opens in Agents.
test('desktop: a harness opened from Backends stays in Backends, and Cancel returns to its rows (#90 round 1)', async context => {
  const app = await (await compiled).mount(context, {
    props: { visible: true }, modules: [rpc({ registryList: async () => ({ agents: listed }) })],
    setup(window) { window.localStorage.setItem('tmux_agents_cat', 'backends'); },
  });
  try {
    await listedRows(app, true);
    harnessRow(app, 'grok').click(); await app.flush();
    assert.equal(app.document.querySelector('.editor [aria-label="Backend"]')?.hasAttribute('disabled'), true, 'its backend is fixed');
    assert.equal(app.document.querySelector('.sidebar .side-row.open .r-name')?.textContent, 'Backends', 'the category stays Backends');
    assert.deepEqual(await listedRows(app, true), ['kiro', 'claude', 'codex', 'grok', 'omp'], 'the roster stays the harness rows');
    assert.equal(app.window.localStorage.getItem('tmux_agents_cat'), 'backends', 'and is stored so');
    command(app, 'Cancel').click(); await app.flush();
    assert.equal(app.document.querySelector('.editor'), null);
    assert.equal(app.document.querySelector('.sidebar .side-row.open .r-name')?.textContent, 'Backends', 'back where it came from');
  } finally { await app.close(); }
});

// Board #90 round 1 (validator note 7, orchestrator note 10): an older server
// that names no group is read by the server's own rule, a definition named
// after its backend; its harness opens with the backend fixed and is not in
// the Agents list.
test('an older server without groups: its harness defaults are the Backends rows, fixed, and not in Agents (#90 round 1)', async context => {
  const flat = listed.map(({ group: _g, ...d }) => d);
  let app = await (await compiled).mount(context, { props: { visible: true, section: 'backends' }, modules: [rpc({ registryList: async () => ({ agents: flat }) })] });
  try {
    await listedRows(app, true);
    harnessRow(app, 'grok').click(); await app.flush();
    assert.equal(app.document.querySelector<HTMLButtonElement>('.editor [aria-label="Backend"]')!.disabled, true, 'its backend is fixed');
  } finally { await app.close(); }
  app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({ registryList: async () => ({ agents: flat }) })] });
  try {
    assert.deepEqual(await listedRows(app, false, '.sidebar'), ['Instructions for every agent', 'pentester'], 'the Agents list leaves the defaults out');
  } finally { await app.close(); }
});

// Board #84 round 1 (reviewer note 9, orchestrator ruling note 11): the
// editor's reason is a statement about the LISTED definition's backend, read
// from the listed row, never from the draft. A custom agent moved to another
// backend shows none until saved and re-listed; a report that lands while
// the editor is open shows it without reopening.
test('the editor says why only for the listed backend, and follows the list (#84 round 1)', async context => {
  const grokker = { ...alpha, name: 'grokker', backend: 'grok', group: 'custom', availability: { state: 'unavailable', reason: 'not_found', missing: [] } };
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc({ registryList: async () => ({ agents: [...listed, grokker] }) })] });
  try {
    await listedRows(app, false);
    const row = (name: string) => [...app.document.querySelectorAll<HTMLButtonElement>('.side-row')].find((r) => r.querySelector('.r-name')?.textContent === name)!;
    const why = () => [...app.document.querySelectorAll('.editor .hint')].map((h) => h.textContent?.trim()).filter((h) => h?.startsWith('Unavailable'));
    const pick = async (b: string) => {
      app.document.querySelector<HTMLButtonElement>('.editor [aria-label="Backend"]')!.click(); await app.flush();
      [...app.document.querySelectorAll<HTMLButtonElement>('[role=option]')].find((o) => o.textContent?.trim() === b)!.click(); await app.flush();
    };
    row('grokker').click(); await app.flush();
    assert.deepEqual(why(), ['Unavailable: grok not on the managed PATH']);
    await pick('kiro');
    assert.deepEqual(why(), [], 'kiro is not what the server found unusable');
    await pick('grok');
    assert.deepEqual(why(), ['Unavailable: grok not on the managed PATH'], 'back on the listed backend');
  } finally { await app.close(); }
});

test('a report that lands while an editor is open shows its reason there (#84 round 1)', async context => {
  let landed = false;
  let release!: () => void;
  const unknown = listed.map((d) => ({ ...d, availability: { state: 'unknown' } }));
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'backends' },
    modules: [rpc({
      registryList: async () => ({ agents: landed ? listed : unknown }),
      backendsCheck: () => new Promise<void>((ok) => { release = () => { landed = true; ok(); }; }),
    })],
  });
  try {
    await listedRows(app, true);
    const grok = () => harnessRow(app, 'grok');
    const why = () => [...app.document.querySelectorAll('.editor .hint')].map((h) => h.textContent?.trim()).filter((h) => h?.startsWith('Unavailable'));
    grok().click(); await app.flush();
    assert.deepEqual(why(), [], 'unknown says nothing');
    release();
    for (let i = 0; i < 12 && !grok().classList.contains('unavailable'); i++) await app.flush();
    assert.deepEqual(why(), ['Unavailable: grok not on the managed PATH'], 'the open editor follows the re-list');
  } finally { await app.close(); }
});

test('an older server names no group: the flat list stays, with no headings (#7)', async context => {
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'agents' }, modules: [rpc()] });
  try {
    await openAgent(app);
    assert.equal(app.document.querySelector('.side-h'), null, 'no headings');
  } finally { await app.close(); }
});

// Board #7 round 2 (reviewer 08:57, orchestrator D2: "the page updates when it
// lands"): an Agents page opened on a server that has not checked yet reads
// every agent as unknown, waits for the server's ONE in-flight check
// (backends_check {first}), and greys by itself when it lands: no reload, no
// visibility change, no second probe.
test('an open Agents page greys an unusable harness when the first background check lands, by itself (#7 round 2)', async context => {
  let landed = false;
  let release!: () => void;
  const firstCalls: unknown[] = [];
  let lists = 0;
  const unknown = listed.map((d) => ({ ...d, availability: { state: 'unknown' } }));
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'backends' },
    modules: [rpc({
      registryList: async () => { lists++; return { agents: landed ? listed : unknown }; },
      backendsCheck: (...args: unknown[]) => { firstCalls.push(args); return new Promise<void>((ok) => { release = () => { landed = true; ok(); }; }); },
    })],
  });
  try {
    const grok = () => [...app.document.querySelectorAll<HTMLButtonElement>('.side-row.harness')].find((r) => r.querySelector('.r-name')?.textContent === 'grok');
    for (let i = 0; i < 12 && !grok(); i++) await app.flush();
    assert.ok(grok(), 'the harness rows are shown');
    assert.ok(!grok()!.classList.contains('unavailable'), 'unknown greys nothing');
    assert.equal(firstCalls.length, 1, 'the page waits for the one check');
    assert.equal(JSON.stringify(firstCalls[0]), '[{"first":true}]', 'through backends_check {first}');
    const before = lists;
    release();
    for (let i = 0; i < 12 && !grok()?.classList.contains('unavailable'); i++) await app.flush();
    assert.ok(grok()!.classList.contains('unavailable'), 'greyed when the check lands, with nothing else happening');
    assert.equal(lists, before + 1, 'one re-list');
    assert.equal(firstCalls.length, 1, 'and no second wait');
  } finally { await app.close(); }
});

test('a page whose list is already decided waits for nothing (#7 round 2)', async context => {
  let firstCalls = 0;
  const app = await (await compiled).mount(context, {
    props: { visible: true, section: 'agents' },
    modules: [rpc({ registryList: async () => ({ agents: listed }), backendsCheck: async () => { firstCalls++; } })],
  });
  try {
    await listedRows(app, false);
    await app.flush();
    assert.equal(firstCalls, 0);
  } finally { await app.close(); }
});

test('omp’s own tools are one switch, shown only for omp, off by default, saved when turned on (#72)', async context => {
  const fixture = await hostFixture();
  const served = (name: string) => ({ name, icon: `/assets/${name}.svg`, color: `--backend-${name}`, efforts: [], input_modes: false });
  const writes: any[] = [];
  const app = await fixture.mount(context, {
    props: { ready: () => {}, backends: [served('omp'), served('claude')] },
    modules: [rpc({
      registryList: async () => ({ agents: [{ ...alpha, name: 'om', backend: 'omp' }, { ...alpha, name: 'cc', backend: 'claude' }] }),
      registrySave: async (value: unknown) => { writes.push(value); },
      getCaps: () => ['mcp_masked', 'omp_tools'],
    })],
  });
  const sw = () => app.document.querySelector<HTMLButtonElement>('[role=switch][aria-label^="omp’s own tools"]');
  try {
    await openAgent(app, 'cc');
    assert.equal(sw(), null, 'claude: no switch');
    command(app, 'Cancel').click(); await app.flush();
    await openAgent(app, 'om');
    assert.equal(sw()?.getAttribute('aria-checked'), 'false', 'off by default');
    sw()!.click(); await app.flush();
    assert.equal(sw()?.getAttribute('aria-checked'), 'true');
    command(app, 'Save').click();
    for (let i = 0; i < 5 && !writes.length; i++) await app.flush();
    assert.equal(writes[0]?.omp_tools, true);
  } finally { await app.close(); }
});

test('a server that does not keep omp\u2019s own-tools switch is not offered it, and says to update (#72 R1)', async context => {
  const fixture = await hostFixture();
  const app = await fixture.mount(context, {
    props: { ready: () => {}, backends: [{ name: 'omp', icon: '/assets/omp.svg', color: '--backend-omp', efforts: [], input_modes: false }] },
    modules: [rpc({ registryList: async () => ({ agents: [{ ...alpha, name: 'om', backend: 'omp' }] }), getCaps: () => ['mcp_masked'] })],
  });
  try {
    await openAgent(app, 'om');
    assert.equal(app.document.querySelector('[role=switch][aria-label^="omp\u2019s own tools"]'), null, 'no switch the server would drop');
    assert.ok([...app.document.querySelectorAll('.editor .hint')].some(h => /older than the app.*omp\u2019s own tools/u.test(h.textContent ?? '')), 'it says why');
  } finally { await app.close(); }
});

test('an inline omp member keeps its stored own-tools switch through an unrelated edit (#72 R1)', async context => {
  const fixture = await hostFixture();
  const writes: any[] = [];
  const team = { name: 'squad', description: '', members: JSON.stringify([
    { name: 'raw', base: '', role: 'Raw', agent: { name: 'raw', backend: 'omp', model: '', effort: '', input_mode: 'queue', omp_tools: true, system: 'Bare.', skills: '[]', mcp: '[]' } },
  ]) };
  let controls!: { section: (value: string) => void };
  const app = await fixture.mount(context, {
    props: { ready: (value: typeof controls) => controls = value, backends: [{ name: 'omp', icon: '/assets/omp.svg', color: '--backend-omp', efforts: [], input_modes: false }] },
    modules: [rpc({ teamsList: async () => ({ teams: [team] }), teamsSave: async (value: any) => { writes.push(value); return {}; }, getCaps: () => ['mcp_masked', 'omp_tools'] })],
  });
  try {
    controls.section('teams'); await app.flush();
    await openAgent(app, 'squad');
    assert.equal(app.document.querySelector('[role=switch][aria-label^="omp’s own tools"]')?.getAttribute('aria-checked'), 'true', 'the stored on is shown');
    const role = app.document.querySelector<HTMLInputElement | HTMLTextAreaElement>('.member [aria-label="Role"], .member textarea');
    assert.ok(role, 'a role field');
    role!.value = 'Raw, edited'; role!.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
    command(app, 'Save').click();
    for (let i = 0; i < 5 && !writes.length; i++) await app.flush();
    assert.equal(JSON.parse(writes[0].members)[0].agent.omp_tools, true, 'an unrelated edit never turns it off');
  } finally { await app.close(); }
});

// Board #124 (validator note 28, leader note 29): a fold or an unfold moves the Agents editor between its two
// hosts (the desktop page, Settings' guest on the phone). The working copy lives in the server's state, so the
// other host shows the same editor with the same draft, still dirty, and the guarded exit still governs it.
let hostsCompiled: ReturnType<typeof compileMount> | undefined;
const hostsFixture = () => hostsCompiled ??= compileMount(new URL('./AgentsHosts.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
const hosts = (app: App) => (app.window as unknown as { __hosts: { host: string; section: string } }).__hosts;
const shownEditor = (app: App) => {
  const host = [...app.document.querySelectorAll<HTMLElement>('.host-page, .host-settings')].find((h) => !h.hidden);
  return host?.querySelector<HTMLTextAreaElement>('.editor textarea') ?? null;
};
async function settleHosts(app: App) { for (let i = 0; i < 12; i++) await app.flush(); }
async function openIn(app: App, name: string) {
  await settleHosts(app);
  const host = [...app.document.querySelectorAll<HTMLElement>('.host-page, .host-settings')].find((h) => !h.hidden)!;
  const row = [...host.querySelectorAll<HTMLButtonElement>('.side-row')].find((b) => b.querySelector('.r-name')?.textContent === name);
  assert.ok(row, `${name} in the shown host`); row.click(); await settleHosts(app);
}
async function type(app: App, value: string) {
  const field = shownEditor(app)!;
  field.value = value; field.dispatchEvent(new app.window.Event('input', { bubbles: true }));
  await settleHosts(app);
}
const shownCommand = (app: App, name: string) => {
  const host = [...app.document.querySelectorAll<HTMLElement>('.host-page, .host-settings')].find((h) => !h.hidden)!;
  return host.querySelector<HTMLButtonElement>(`[aria-label="${name}"]`);
};

test('a fold keeps an unsaved agent definition: the phone\'s Settings shows it, still dirty (#124 note 28)', async context => {
  const app = await (await hostsFixture()).mount(context, { modules: [rpc()] });
  try {
    await openIn(app, 'alpha'); await type(app, 'UNSAVED-AGENT-124-SENTINEL');
    hosts(app).host = 'settings'; await settleHosts(app);
    assert.equal(app.document.querySelector('.host-page'), null, 'the desktop page is gone, as in App');
    assert.equal(shownEditor(app)?.value, 'UNSAVED-AGENT-124-SENTINEL', 'the same draft in the other host');
    assert.equal(shownCommand(app, 'Save')?.disabled, false, 'still dirty: Save is offered');
    shownCommand(app, 'Cancel')!.click(); await settleHosts(app);
    assert.ok(app.document.querySelector('.host-settings [role=alertdialog]'), 'the guarded exit still asks');
  } finally { await app.close(); }
});

test('an unfold keeps it too, and edits made after it are what the phone shows on the next fold (#124 note 28)', async context => {
  const app = await (await hostsFixture()).mount(context, { modules: [rpc()] });
  try {
    hosts(app).host = 'settings'; await settleHosts(app);
    await openIn(app, 'alpha'); await type(app, 'typed on the phone');
    hosts(app).host = 'page'; await settleHosts(app);
    assert.equal(shownEditor(app)?.value, 'typed on the phone', 'the desktop page shows the phone\'s draft');
    await type(app, 'then on the desktop');
    hosts(app).host = 'settings'; await settleHosts(app);
    assert.equal(shownEditor(app)?.value, 'then on the desktop', 'the kept guest adopts the newer draft, not its own stale copy');
    shownCommand(app, 'Cancel')!.click(); await settleHosts(app);
    shownCommand(app, 'Discard')!.click(); await settleHosts(app);
    assert.equal(shownEditor(app), null, 'discarded');
    hosts(app).host = 'page'; await settleHosts(app);
    assert.equal(shownEditor(app), null, 'a discard clears the draft for both hosts');
  } finally { await app.close(); }
});

// Board #124 round 2 (validator note 42, leader note 44): a host switch while the instructions for every agent
// are still being READ. The shared draft must not hand the new host a copy stuck at "loading": the host that
// adopts it restarts the read and completes it into the shared draft.
for (const [from, to] of [['page', 'settings'], ['settings', 'page']] as const) {
  test(`a switch ${from} -> ${to} while the global instructions are read finishes the read in the new host (#124 note 42)`, async context => {
    const replies: ((v: unknown) => void)[] = [];
    const app = await (await hostsFixture()).mount(context, { modules: [rpc({
      globalPromptGet: () => new Promise((yes) => { replies.push(yes); }),
    })] });
    try {
      if (from === 'settings') { hosts(app).host = 'settings'; await settleHosts(app); }
      await openIn(app, 'Instructions for every agent');
      assert.equal(replies.length, 1, 'the first read is in flight');
      hosts(app).host = to; await settleHosts(app);
      for (const r of replies) r({ text: 'BACKEND-GLOBAL-SLOW-124', path: '/c/AGENTS.md', max_bytes: 24576 });
      await settleHosts(app);
      assert.equal(shownEditor(app)?.value, 'BACKEND-GLOBAL-SLOW-124', 'the new host shows the text the server answered');
      assert.equal(shownEditor(app)?.disabled, false, 'and it is editable, not loading forever');
      assert.equal(shownCommand(app, 'Save')?.disabled, true, 'a fresh read is not a change');
    } finally { await app.close(); }
  });
}

test('a loaded, edited global instructions draft crosses a switch as typed, still dirty (#124 note 42 control)', async context => {
  const app = await (await hostsFixture()).mount(context, { modules: [rpc({
    globalPromptGet: async () => ({ text: 'stored', path: '/c/AGENTS.md', max_bytes: 24576 }),
  })] });
  try {
    await openIn(app, 'Instructions for every agent');
    assert.equal(shownEditor(app)?.value, 'stored');
    await type(app, 'stored, then edited');
    hosts(app).host = 'settings'; await settleHosts(app);
    assert.equal(shownEditor(app)?.value, 'stored, then edited');
    assert.equal(shownCommand(app, 'Save')?.disabled, false, 'still dirty');
  } finally { await app.close(); }
});

// Board #155 round 1 (validator note 12, leader note 13): what the team editor READ (the definition
// and its rev) is part of the one working copy, so it travels with the edits when a fold or an unfold
// moves the form to the other host. After a refusal there, an untouched field still follows the other
// writer; a transfer with no refusal changes nothing in the save.
const squad = { name: 'squad', description: 'D0', members: JSON.stringify([{ name: 'dev', base: 'alpha', role: 'R0' }]), rev: 'r1' };
const teamRpc = (teamsSave: (value: any) => unknown) => rpc({ teamsList: async () => ({ teams: [squad] }), getCaps: () => ['team_rev'], teamsSave });
const shownRole = (app: App) => [...app.document.querySelectorAll<HTMLElement>('.host-page, .host-settings')].find((h) => !h.hidden)!
  .querySelector<HTMLTextAreaElement>('.member-body textarea')!;
async function typeRole(app: App, value: string) {
  const field = shownRole(app); field.value = value; field.dispatchEvent(new app.window.Event('input', { bubbles: true }));
  await settleHosts(app);
}
for (const [from, to] of [['page', 'settings'], ['settings', 'page']] as const) {
  test(`a refusal after a ${from} -> ${to} transfer: the second save carries the other writer's untouched rules (#155)`, async context => {
    const writes: any[] = [];
    const current = { ...squad, description: 'D9-OTHER-WRITER', rev: 'r2' };
    const app = await (await hostsFixture()).mount(context, { modules: [teamRpc(async (value) => {
      writes.push(value);
      if (writes.length === 1) throw Object.assign(new Error('changed'), { code: -32012, data: { current } });
      return { rev: 'r3' };
    })] });
    try {
      hosts(app).section = 'teams';
      if (from === 'settings') { hosts(app).host = 'settings'; await settleHosts(app); } else await openIn(app, 'Teams');
      await openIn(app, 'squad'); await typeRole(app, 'MY-ROLE');
      hosts(app).host = to; await settleHosts(app);
      assert.equal(shownRole(app).value, 'MY-ROLE', 'my edit crossed hosts');
      shownCommand(app, 'Save')!.click(); await settleHosts(app);
      assert.equal(shownEditor(app)?.value, 'D9-OTHER-WRITER', 'the untouched rules follow the other writer');
      shownCommand(app, 'Save')!.click(); await settleHosts(app);
      assert.equal(writes.length, 2);
      assert.deepEqual([writes[1].base, writes[1].description, JSON.parse(writes[1].members)[0].role], ['r2', 'D9-OTHER-WRITER', 'MY-ROLE']);
    } finally { await app.close(); }
  });

  test(`a ${from} -> ${to} transfer with no refusal saves exactly what one host would (#155)`, async context => {
    const writes: any[] = [];
    const app = await (await hostsFixture()).mount(context, { modules: [teamRpc(async (value) => { writes.push(value); return { rev: 'r2' }; })] });
    try {
      hosts(app).section = 'teams';
      if (from === 'settings') { hosts(app).host = 'settings'; await settleHosts(app); } else await openIn(app, 'Teams');
      await openIn(app, 'squad'); await typeRole(app, 'MY-ROLE');
      hosts(app).host = to; await settleHosts(app);
      shownCommand(app, 'Save')!.click(); await settleHosts(app);
      assert.equal(writes.length, 1);
      assert.deepEqual([writes[0].base, writes[0].description, JSON.parse(writes[0].members)[0].role], ['r1', 'D0', 'MY-ROLE']);
      assert.equal(Object.hasOwn(writes[0], 'read'), false, 'the baseline is the form\u2019s, never part of the write');
    } finally { await app.close(); }
  });
}

// Leader ruling 11: the refusal NAMES what the next Save overwrites, and what it loaded, in the error slot.
async function refusedBanner(context: import('node:test').TestContext, current: object, edit: (app: App) => Promise<void>) {
  const app = await (await compiled).mount(context, { props: { visible: true, section: 'teams' },
    modules: [teamRpc(async () => { throw Object.assign(new Error('changed'), { code: -32012, data: { current: { ...squad, rev: 'r2', ...current } } }); })] });
  try {
    await openAgent(app, 'squad'); await edit(app);
    command(app, 'Save').click();
    for (let i = 0; i < 8; i++) await app.flush();
    return app.document.querySelector('.editor [role=alert]')?.textContent ?? '';
  } finally { await app.close(); }
}
const roleEdit = async (app: App) => {
  const field = app.document.querySelector<HTMLTextAreaElement>('.member-body textarea')!;
  field.value = 'MY-ROLE'; field.dispatchEvent(new app.window.Event('input', { bubbles: true })); await app.flush();
};
test('a conflict on the rules text is named as what the next Save overwrites (#155 ruling 11)', async context => {
  const banner = await refusedBanner(context, { description: 'THEIRS' }, (app) => text(app, 'MINE'));
  assert.match(banner, /Saving again overwrites their newer Team rules\./u);
});
test('a conflict on one member\u2019s model names that member and field (#155 ruling 11)', async context => {
  const banner = await refusedBanner(context, { members: JSON.stringify([{ name: 'dev', base: 'alpha', role: 'R0', model: 'm9' }]) }, roleEdit);
  assert.match(banner, /Saving again overwrites their newer @dev \(Model\)\./u);
});
test('an untouched change is listed as loaded, and no conflict says nothing is overwritten (#155 ruling 11)', async context => {
  const banner = await refusedBanner(context, { description: 'THEIRS' }, roleEdit);
  assert.match(banner, /Saving again overwrites nothing of theirs\./u);
  assert.match(banner, /Loaded: Team rules\./u);
});
