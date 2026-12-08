// Board #203 (Backends slice 2): the section shows the SERVER's state, its
// basis and the one next step, on the front page (summary + Next steps), in a
// harness editor's card, and above the phone's rows. Rows are #202's example
// payloads as literals; the page derives nothing.
import test from 'node:test';
import assert from 'node:assert/strict';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./BackendsSection.svelte', import.meta.url), []);

const facts = (version: string | null) => ({
  installed: version ? { state: 'present', version, path: '/usr/local/bin/x', reason: null } : { state: 'missing', version: null, path: null, reason: 'not_found' },
  set_up: { state: 'unknown', reason: 'first_run', basis: 'presence', via: null, missing: [] },
  answers: { state: 'unknown', reason: 'first_run', count: null },
});
// #202 example A.
const CLAUDE = {
  name: 'claude', program: 'claude', ...facts('2.1.319'),
  set_up: { state: 'missing', reason: 'not_signed_in', basis: 'cli', via: null, missing: [] },
  state: 'sign_in', counted: false, basis: { kind: 'signed_out', code: 'not_signed_in' },
  next: { action: 'sign_in', line: 'claude auth login', steps: null, install: null },
  files: [{ path: '~/.claude/settings.json', present: false, may_hold_secret: true }, { path: '~/.claude/.credentials.json', present: true, may_hold_secret: true }],
  vars: [{ name: 'ANTHROPIC_API_KEY', set: false }],
};
// #202 example C.
const PI = {
  name: 'pi', program: 'pi', ...facts('1.5.0'),
  state: 'sign_in', counted: false, basis: { kind: 'none_found', via: 'no provider config' },
  next: { action: 'sign_in', line: 'pi', steps: [{ step: 'run_line' }, { step: 'type', text: '/login' }, { step: 'return' }], install: null },
  files: [], vars: [],
};
// #202 example D.
const GROK = {
  name: 'grok', program: 'grok', ...facts(null),
  state: 'install', counted: false, basis: { kind: 'reason', code: 'not_found' },
  next: { action: 'install', line: 'curl -fsSL https://x.ai/cli/install.sh | bash', steps: null,
    install: { dir: '~/.grok/bin', url: 'https://x.ai/cli', measured: { os: 'linux', arch: 'x86_64', distro: 'debian trixie', date: '2026-12-07', version: '1.0.104' }, here: true } },
  files: [], vars: [],
};
// #202 shape addition (3).
const DSH = {
  name: 'dsh', program: 'dsh', ...facts('0.2.0-rc.2'),
  state: 'set_key', counted: false, basis: { kind: 'env_missing', names: ['DEEPSEEK_API_KEY'] },
  next: { action: 'set_key', line: null, steps: [{ step: 'add_to_login_shell', name: 'DEEPSEEK_API_KEY' }, { step: 'return' }], install: null },
  files: [], vars: [{ name: 'DEEPSEEK_API_KEY', set: false }],
};
const KIRO = {
  name: 'kiro', program: 'kiro-cli', ...facts('3.8.1'),
  set_up: { state: 'unknown', reason: 'test_only', basis: 'presence', via: null, missing: [] },
  answers: { state: 'unknown', reason: 'test_only', count: null },
  state: 'test', counted: false, basis: { kind: 'reason', code: 'test_only' },
  next: { action: 'test', line: null, steps: null, install: null }, files: [], vars: [],
};
// #202 example B (answered at 1796638020 s).
const PI_ANSWERED = {
  ...PI, ...facts('1.7.0'), state: 'answered', counted: true, basis: { kind: 'answered', at: 1796638020, agent: 'leader' },
  next: { action: 'new_agent', line: null, steps: null, install: null },
};
const OMP = {
  name: 'omp', program: 'omp', ...facts('18.22.2'),
  state: 'unverified', counted: false, basis: { kind: 'unverified', via: 'credential store present', code: null },
  next: { action: 'new_agent', line: null, steps: null, install: null }, files: [], vars: [],
};
const CODEX = {
  name: 'codex', program: 'codex', ...facts('0.166.0'),
  set_up: { state: 'present', reason: null, basis: 'presence', via: 'auth.json', missing: [] },
  state: 'ready', counted: true, basis: { kind: 'credential', via: 'auth.json' },
  next: { action: 'new_agent', line: null, steps: null, install: null }, files: [], vars: [],
};
// Row 7: installed, but the login-shell probe gave no answer (a check that
// found NOTHING is the Refresh's own failure, BackendsSection.mount.test.ts).
const CHECK = {
  name: 'kimi', program: 'kimi', ...facts('2.9.0'),
  set_up: { state: 'unknown', reason: 'probe_timeout' }, answers: { state: 'unknown', reason: 'first_run' },
  state: 'check', counted: false, basis: { kind: 'reason', code: 'probe_timeout' },
  next: { action: 'refresh', line: null, steps: null, install: null }, files: [], vars: [],
};
const HALF_SUMMARY = { ready: 0, total: 8, unverified: [], next: [{ state: 'sign_in', names: ['claude', 'pi'] }, { state: 'set_key', names: ['dsh'] }, { state: 'install', names: ['grok'] }] };
const answer = (backends: object[], summary: object | null = null) => ({ backends, scope: 'default', baseline: null, ...(summary ? { summary } : {}) });

type Wait = { test?: string; resolve: (v: unknown) => void };
function server() {
  const waits: Wait[] = [];
  const runtime = { id: 'a', api: { backendsCheck: (test?: string) => new Promise((resolve) => { waits.push({ test, resolve }); }) } };
  return { runtime, waits, calls: () => waits.map((w) => w.test ?? 'refresh') };
}

async function mount(context: TestContext, props: Record<string, unknown>) {
  const copiedLines: string[] = [];
  const app = await (await compiled).mount(context, {
    props, modules: [],
    setup(window) {
      Object.defineProperty(window.navigator, 'clipboard', { configurable: true, value: { writeText: async (s: string) => { copiedLines.push(s); } } });
    },
  });
  const flush = async () => { for (let i = 0; i < 6; i++) await app.flush(); };
  const card = (name: string) => app.document.querySelector<HTMLElement>(`section.b-card[aria-label="${name}"]`);
  const step = (name: string) => app.document.querySelector<HTMLElement>(`.b-step[aria-label="${name}"]`);
  const labels = (el: Element | null) => [...(el?.querySelectorAll('button') ?? [])].map((b) => b.getAttribute('aria-label') ?? b.textContent?.trim());
  return { ...app, flush, card, step, labels, copiedLines, text: () => app.document.body.textContent ?? '' };
}

async function cardFor(context: TestContext, row: object, extra: Record<string, unknown> = {}) {
  const s = server();
  const name = (row as { name: string }).name;
  const app = await mount(context, { runtime: s.runtime, active: true, cap: 'present', head: false, only: name, ...extra });
  s.waits[0]!.resolve(answer([row])); await app.flush();
  return { app, s, card: app.card(name)! };
}

test('front page: the server\u2019s summary, then Next steps in its order, each with its line and the one action (#203 acceptance 1)', async (context) => {
  const s = server();
  const app = await mount(context, { runtime: s.runtime, active: true, cap: 'present' });
  s.waits[0]!.resolve(answer([CLAUDE, PI, DSH, GROK, CODEX], HALF_SUMMARY)); await app.flush();
  assert.match(app.text(), /0 of 8 ready/u, 'the server\u2019s count, not one the page made');
  const steps = [...app.document.querySelectorAll('.b-step')].map((e) => e.getAttribute('aria-label'));
  assert.deepEqual(steps, ['claude', 'pi', 'dsh', 'grok'], 'the summary\u2019s order; codex is ready, so not a step');
  assert.match(app.step('claude')!.textContent!, /claude is installed but not signed in\./u);
  assert.equal(app.step('claude')!.querySelector('.b-line')?.textContent, 'claude auth login');
  assert.deepEqual(app.labels(app.step('claude')), ['Copy'], 'until the terminal action exists, the step is Copy');
  app.step('claude')!.querySelector('button')!.click(); await app.flush();
  assert.deepEqual(app.copiedLines, ['claude auth login']);
  assert.deepEqual(app.labels(app.step('claude')), ['Copied']);
  assert.equal(app.document.querySelector('section.backend'), null, 'the per-backend fact list is the card\u2019s Details now');
});

test('front page: "Not verified" names the server\u2019s list, never counted', async (context) => {
  const s = server();
  const app = await mount(context, { runtime: s.runtime, active: true, cap: 'present' });
  s.waits[0]!.resolve(answer([OMP, CODEX, KIRO], { ready: 1, total: 3, unverified: ['omp'], next: [{ state: 'test', names: ['kiro'] }] })); await app.flush();
  assert.match(app.text(), /1 of 3 ready/u);
  assert.match(app.text(), /Not verified: omp/u);
  assert.deepEqual(app.labels(app.step('kiro')), ['Test'], 'a Test step is the Test button');
  app.step('kiro')!.querySelector('button')!.click(); await app.flush();
  assert.deepEqual(s.calls(), ['refresh', 'kiro'], 'a Test only on its click');
});

test('card, signed out: the sentence with its basis, the line, ONE primary Copy, the files and variables by presence only', async (context) => {
  const { app, card } = await cardFor(context, CLAUDE);
  assert.match(card.querySelector('.b-say')!.textContent!, /claude is installed but not signed in\./u);
  assert.match(card.textContent!, /not signed in/u, 'the basis: the CLI\u2019s own answer');
  assert.equal(card.querySelector('.b-line')?.textContent, 'claude auth login');
  const primary = [...card.querySelectorAll('button')].filter((b) => b.classList.contains('primary') || b.className.includes('primary'));
  assert.equal(primary.length, 1, 'one primary action');
  assert.match(card.textContent!, /may hold a secret, not opened here/u);
  const list = [...card.querySelectorAll('.b-list li')].map((li) => li.textContent);
  assert.deepEqual(list, ['~/.claude/settings.json · absent', '~/.claude/.credentials.json · present', 'ANTHROPIC_API_KEY · not set']);
  assert.equal(card.querySelector('.b-reads a, .b-reads button'), null, 'nothing in the list opens anything');
  const details = card.querySelector<HTMLDetailsElement>('details.fold')!;
  assert.equal(details.open, false, 'the three facts fold under Details');
  assert.match(details.querySelector('summary')!.textContent!, /Details · 2\.1\.319/u);
  assert.ok(details.querySelector('.fact'), 'the facts are inside the fold');
  void app;
});

test('card, more than one command: numbered steps, and only the executable line is offered', async (context) => {
  const { card } = await cardFor(context, PI);
  assert.match(card.querySelector('.b-say')!.textContent!, /pi is installed; no sign-in found\./u);
  assert.equal(card.querySelector('.b-line')?.textContent, 'pi');
  assert.deepEqual([...card.querySelectorAll('.b-steps li')].map((li) => li.textContent), [
    'Run the line above in a terminal on this server.', 'Type /login there.', 'Come back here; the page checks again when you return.',
  ]);
});

test('card, install: where it was measured, and its line', async (context) => {
  const here = await cardFor(context, GROK);
  assert.match(here.card.textContent!, /grok is not installed on this server\./u);
  assert.match(here.card.textContent!, /Measured on Linux \(1\.0\.104, 2026-12-07\)\. Installs into ~\/\.grok\/bin\./u);
  assert.equal(here.card.querySelector('.b-line')?.textContent, 'curl -fsSL https://x.ai/cli/install.sh | bash');
});

test('card, install on a server it was not measured for: the vendor\u2019s page, no landing directory', async (context) => {
  const mac = await cardFor(context, { ...GROK, next: { ...GROK.next, install: { ...GROK.next.install, dir: null, here: false } } });
  assert.match(mac.card.textContent!, /Not measured on macOS: see the vendor's page\./u);
  assert.match(mac.card.textContent!, /https:\/\/x\.ai\/cli/u);
  assert.doesNotMatch(mac.card.textContent!, /~\/\.grok\/bin|Measured on Linux/u, 'never a Linux path as if universal');
});

test('card, a key: the steps, the export line with no value, Copy (D2 A until slice 4)', async (context) => {
  const { app, card } = await cardFor(context, DSH);
  assert.match(card.querySelector('.b-say')!.textContent!, /dsh needs DEEPSEEK_API_KEY set on this server\./u);
  assert.equal(card.querySelector('.b-steps .b-line')?.textContent, 'export DEEPSEEK_API_KEY=');
  card.querySelector<HTMLButtonElement>('.b-act button')!.click(); await app.flush();
  assert.deepEqual(app.copiedLines, ['export DEEPSEEK_API_KEY='], 'the line, never a value');
  assert.deepEqual([...card.querySelectorAll('.b-list li')].map((li) => li.textContent), ['DEEPSEEK_API_KEY · not set']);
});

test('card, test: the action is the Test button', async (context) => {
  const kiro = await cardFor(context, KIRO);
  assert.match(kiro.card.textContent!, /kiro is installed\. Only a Test can tell whether it is signed in\./u);
  assert.deepEqual(kiro.app.labels(kiro.card.querySelector('.b-act')), ['Test']);
});

test('card, can\u2019t check: no line; its action is the Refresh above it', async (context) => {
  const check = await cardFor(context, CHECK);
  assert.match(check.card.textContent!, /This server could not check kimi \(/u);
  assert.equal(check.card.querySelector('.b-act button'), null);
});

test('card, answered: dated, by agent, and New agent opens one on that backend', async (context) => {
  const opened: string[] = [];
  const pi = await cardFor(context, PI_ANSWERED, { onNewAgent: (b: string) => opened.push(b) });
  assert.match(pi.card.querySelector('.b-say')!.textContent!, /pi last answered at .+ on this server \(agent leader\)\./u);
  pi.card.querySelector<HTMLButtonElement>('.b-act button')!.click();
  assert.deepEqual(opened, ['pi']);
});

test('card, ready on a credential', async (context) => {
  const codex = await cardFor(context, CODEX, { onNewAgent: () => {} });
  assert.match(codex.card.textContent!, /codex is ready \(credential: auth\.json\)\./u);
  assert.deepEqual(codex.app.labels(codex.card.querySelector('.b-act')), ['New agent']);
});

test('card, not verified: says why and that its first answer will tell', async (context) => {
  const omp = await cardFor(context, OMP, { onNewAgent: () => {} });
  assert.match(omp.card.textContent!, /omp is installed; its sign-in is not verified \(credential store present\)\. Its first answer will tell\./u);
});

test('a state or shape the page cannot read is Can\u2019t check, with no line offered (#203 acceptance 4)', async (context) => {
  const { card } = await cardFor(context, { ...CLAUDE, state: 'blessed' });
  assert.match(card.textContent!, /This page cannot read what the server said about claude/u);
  assert.equal(card.querySelector('.b-line'), null);
  assert.equal(card.querySelector('.b-act button'), null);
});

test('an older server (no state on its rows): the section renders exactly what it did before', async (context) => {
  const { state: _s, counted: _c, basis: _b, next: _n, files: _f, vars: _v, ...old } = CLAUDE;
  const s = server();
  const app = await mount(context, { runtime: s.runtime, active: true, cap: 'present' });
  s.waits[0]!.resolve(answer([old])); await app.flush();
  assert.ok(app.document.querySelector('section.backend[aria-label="claude"] .fact'), 'today\u2019s row of facts');
  assert.equal(app.document.querySelector('.b-card, .b-step, .b-sum'), null);
});

test('summary mode: the server\u2019s summary above the rows, and that visit\u2019s one Refresh', async (context) => {
  const s = server();
  const app = await mount(context, { runtime: s.runtime, active: true, cap: 'present', summary: true });
  assert.deepEqual(s.calls(), ['refresh']);
  assert.match(app.text(), /Checking/u);
  s.waits[0]!.resolve(answer([CLAUDE, GROK], HALF_SUMMARY)); await app.flush();
  assert.match(app.text(), /0 of 8 ready/u);
  assert.match(app.text(), /Checked at \d\d:\d\d/u, 'when it was checked, as on the desktop (ruling 203-2 (4))');
  const again = app.document.querySelector<HTMLButtonElement>('.b-summary [aria-label="Refresh"]')!;
  again.click(); await app.flush();
  assert.deepEqual(s.calls(), ['refresh', 'refresh'], 'and a way to check again there');
  assert.equal(app.document.querySelector('.b-step, .b-card, .fact'), null, 'no Next steps list here: each row\u2019s word is the step');
});

test('a Test answer\u2019s own row carries the state the card shows (#202 shape addition 1)', async (context) => {
  const { app, s, card } = await cardFor(context, KIRO);
  card.querySelector<HTMLButtonElement>('.b-act button')!.click(); await app.flush();
  const row = { ...KIRO, state: 'sign_in', basis: { kind: 'signed_out', code: 'not_signed_in' }, next: { action: 'sign_in', line: 'kiro-cli login', steps: null, install: null } };
  s.waits[1]!.resolve({ test: { name: 'kiro', set_up: { state: 'missing', reason: 'not_signed_in', basis: 'cli', via: null, missing: [] }, answers: { state: 'unknown', reason: 'test_only', count: null }, row } });
  await app.flush();
  assert.match(app.card('kiro')!.querySelector('.b-say')!.textContent!, /kiro is installed but not signed in\./u);
  assert.equal(app.card('kiro')!.querySelector('.b-line')?.textContent, 'kiro-cli login');
  assert.deepEqual(s.calls(), ['refresh', 'kiro', 'refresh'], 'then ONE Refresh, which reads the kept Test and never runs one');
});

// #203 review HOLD (reviewer 15:27, 9cd30864): the server keeps the Test (ruling 202-3), so its next
// Refresh is the whole truth: a kept Ready never outlives a later Install, and the count follows.
const READY_ROW = { ...KIRO, state: 'ready', counted: true, basis: { kind: 'tested', at: 1796638020, signed_in: true, via: 'builder_id', models: 24 }, next: { action: 'new_agent', line: null, steps: null, install: null } };
const SIGNED_IN = { name: 'kiro', set_up: { state: 'present', reason: null, basis: 'cli', via: 'builder_id', missing: [] }, answers: { state: 'yes', reason: null, count: 24 }, row: READY_ROW };

test('a Test said Ready, then the server says Install: the card says Install, nothing of the Test is kept', async (context) => {
  const { app, s } = await cardFor(context, KIRO, { onNewAgent: () => {} });
  app.card('kiro')!.querySelector<HTMLButtonElement>('.b-act button')!.click(); await app.flush();
  s.waits[1]!.resolve({ test: SIGNED_IN }); await app.flush();
  assert.match(app.card('kiro')!.querySelector('.b-say')!.textContent!, /kiro is ready/u, 'the Test row at once');
  // kiro was removed meanwhile; the answers reason stays test_only, as the server sends it for kiro.
  s.waits[2]!.resolve(answer([{ ...GROK, name: 'kiro', program: 'kiro-cli', answers: { state: 'unknown', reason: 'test_only', count: null } }])); await app.flush();
  assert.match(app.card('kiro')!.querySelector('.b-say')!.textContent!, /kiro is not installed on this server\./u, 'the Refresh is the truth');
  assert.equal(app.card('kiro')!.querySelector('.b-act button')?.textContent?.trim(), 'Copy', 'and its action, not New agent');
});

test('a Test said Ready, then a later Refresh says Test again: the card says Test', async (context) => {
  const { app, s } = await cardFor(context, KIRO, { onNewAgent: () => {} });
  app.card('kiro')!.querySelector<HTMLButtonElement>('.b-act button')!.click(); await app.flush();
  s.waits[1]!.resolve({ test: SIGNED_IN }); await app.flush();
  s.waits[2]!.resolve(answer([READY_ROW])); await app.flush();
  assert.match(app.card('kiro')!.querySelector('.b-say')!.textContent!, /kiro is ready/u);
  app.document.querySelector<HTMLButtonElement>('[aria-label="Refresh"]')!.click(); await app.flush();
  s.waits[3]!.resolve(answer([KIRO])); await app.flush();
  assert.match(app.card('kiro')!.querySelector('.b-say')!.textContent!, /Only a Test can tell/u, 'the server forgot it (a restart): so does the page');
});

test('front page: after a Test the count and Next steps are the server\u2019s next answer, never a stale one', async (context) => {
  const s = server();
  const app = await mount(context, { runtime: s.runtime, active: true, cap: 'present' });
  s.waits[0]!.resolve(answer([KIRO, CODEX], { ready: 1, total: 2, unverified: [], next: [{ state: 'test', names: ['kiro'] }] })); await app.flush();
  assert.match(app.text(), /1 of 2 ready/u);
  app.step('kiro')!.querySelector('button')!.click(); await app.flush();
  s.waits[1]!.resolve({ test: SIGNED_IN }); await app.flush();
  assert.deepEqual(s.calls(), ['refresh', 'kiro', 'refresh']);
  s.waits[2]!.resolve(answer([READY_ROW, CODEX], { ready: 2, total: 2, unverified: [], next: [] })); await app.flush();
  assert.match(app.text(), /2 of 2 ready/u, 'the count follows the server');
  assert.equal(app.step('kiro'), null, 'and kiro is no longer a step');
});

const KEPT = { kind: 'tested', at: 1796638020, signed_in: true, via: 'builder_id', models: 24 };
test('a kept Test that said signed in reads as a dated basis on the card (#202 ruling 202-3)', async (context) => {
  const ready = { ...KIRO, state: 'ready', counted: true, basis: KEPT, next: { action: 'new_agent', line: null, steps: null, install: null } };
  const { card } = await cardFor(context, ready, { onNewAgent: () => {} });
  assert.match(card.querySelector('.b-say')!.textContent!, /kiro is ready \(tested .+: signed in per the CLI \(builder_id\)\)\./u);
});

test('a kept Test that said not signed in is sign in, dated (#202 ruling 202-3)', async (context) => {
  const out = { ...KIRO, state: 'sign_in', basis: { kind: 'tested', at: 1796638020, signed_in: false, code: 'not_signed_in' }, next: { action: 'sign_in', line: 'kiro-cli login', steps: null, install: null } };
  const { card } = await cardFor(context, out);
  assert.match(card.textContent!, /kiro is installed but not signed in\..*Tested .+: not signed in\./su);
});

test('a Test\u2019s row gives the state only: the Refresh row\u2019s version, files and vars stay (#202 ruling 202-9)', async (context) => {
  const kiro = { ...KIRO, files: [{ path: '~/.kiro/settings/cli.json', present: true, may_hold_secret: true }], vars: [{ name: 'KIRO_X', set: false }] };
  const { app, s, card } = await cardFor(context, kiro, { onNewAgent: () => {} });
  card.querySelector<HTMLButtonElement>('.b-act button')!.click(); await app.flush();
  // An immediate Test answer: test.row with no files, no vars and a null version.
  const { files: _f, vars: _v, ...bare } = kiro;
  const row = { ...bare, installed: { ...kiro.installed, version: null }, state: 'ready', counted: true, basis: KEPT, next: { action: 'new_agent', line: null, steps: null, install: null } };
  s.waits[1]!.resolve({ test: { name: 'kiro', set_up: { state: 'present', reason: null, basis: 'cli', via: 'builder_id', missing: [] }, answers: { state: 'yes', reason: null, count: 24 }, row } });
  await app.flush();
  const after = app.card('kiro')!;
  assert.match(after.querySelector('.b-say')!.textContent!, /kiro is ready \(tested /u, 'the state is the Test row\u2019s');
  assert.deepEqual([...after.querySelectorAll('.b-list li')].map((li) => li.textContent), ['~/.kiro/settings/cli.json · present', 'KIRO_X · not set'], 'files and vars are the Refresh row\u2019s');
  assert.match(after.querySelector('details.fold summary')!.textContent!, /Details · 3\.8\.1/u, 'and so is the version');
});

test('the follow-up Refresh fails: the Test\u2019s row stays and the failure is said; exactly one follow-up (ruling 203-3)', async (context) => {
  const { app, s } = await cardFor(context, KIRO, { onNewAgent: () => {} });
  app.card('kiro')!.querySelector<HTMLButtonElement>('.b-act button')!.click(); await app.flush();
  s.waits[1]!.resolve({ test: SIGNED_IN }); await app.flush();
  // The server's own failure answer: not a result.
  s.waits[2]!.resolve({ error: 'check_failed' }); await app.flush();
  assert.match(app.card('kiro')!.querySelector('.b-say')!.textContent!, /kiro is ready/u, 'the Test\u2019s row stays');
  assert.match(app.document.querySelector('.b-status')!.textContent!, /Could not check now/u, 'and the failure is said');
  await app.advance(60_000);
  assert.deepEqual(s.calls(), ['refresh', 'kiro', 'refresh'], 'one follow-up, never a second');
});

test('an inherited key as the state is Can\u2019t check with only Refresh: no line, no Copy (ruling 203-4)', async (context) => {
  const { app, card } = await cardFor(context, { ...CLAUDE, state: 'constructor' });
  assert.match(card.textContent!, /This page cannot read what the server said about claude/u);
  assert.equal(card.querySelector('.b-line, .b-steps'), null, 'no guessed line');
  assert.equal(card.querySelector('.b-act button'), null, 'no action of its own');
  assert.ok(app.document.querySelector('[aria-label="Refresh"]'), 'the one action is the Refresh above it');
});

// Ruling 214-2 (2): the FRONT PAGE has no Settings block; where the app can take the key its step points at the
// card in words, and the shell way follows as "Or:".
test('front page: a key the app can take is said first, pointing at the backend\u2019s card (#214)', async (context) => {
  const s = server();
  const app = await mount(context, { runtime: s.runtime, active: true, cap: 'present' });
  const dshApp = { ...DSH, next: { ...DSH.next, app: { names: ['DEEPSEEK_API_KEY'], cli: 'tmm agent backends set dsh DEEPSEEK_API_KEY' } } };
  s.waits[0]!.resolve(answer([dshApp, CLAUDE], { ready: 0, total: 2, unverified: [], next: [{ state: 'sign_in', names: ['claude'] }, { state: 'set_key', names: ['dsh'] }] })); await app.flush();
  const text = app.step('dsh')!.textContent!;
  assert.match(text, /Open dsh's card to set DEEPSEEK_API_KEY in the app\.\s*Or:/u);
  assert.ok(text.indexOf("Open dsh's card") < text.indexOf('login shell'), 'the app leads, the shell file follows');
  assert.doesNotMatch(text, /encrypted connection/u, 'no door here, so no cause is named');
  assert.doesNotMatch(app.step('claude')!.textContent!, /card to set/u, 'a backend without next.app keeps its step');
});
