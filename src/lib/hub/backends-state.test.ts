// Board #203 (Backends slice 2): the page reads each backend's state, its
// basis, whether it counts and its one next step AS THE SERVER SENDS THEM
// (#202's RPC shape note). Inputs are #202's example payloads, copied as
// literals; nothing here derives a state.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFiles, readSummary, rowState, stateDot, stateWordKey } from './backends-view.ts';

// #202 example A (half server, claude).
const claude = {
  name: 'claude', program: 'claude',
  installed: { state: 'present', version: '2.1.319', path: '/usr/local/bin/claude', reason: null },
  set_up: { state: 'missing', reason: 'not_signed_in', basis: 'cli', via: null, missing: [] },
  answers: { state: 'unknown', reason: 'first_run', count: null },
  state: 'sign_in', counted: false, basis: { kind: 'signed_out', code: 'not_signed_in' },
  next: { action: 'sign_in', line: 'claude auth login', steps: null, install: null },
  files: [{ path: '~/.claude/settings.json', present: false, may_hold_secret: true }, { path: '~/.claude/.credentials.json', present: false, may_hold_secret: true }],
  vars: [],
};
// #202 example B (this host, pi with a recorded answer).
const piAnswered = {
  name: 'pi', program: 'pi',
  installed: { state: 'present', version: '1.7.0', path: '/home/ubuntu/.local/bin/pi', reason: null },
  set_up: { state: 'unknown', reason: 'credential_store_unverified', basis: 'presence', via: 'provider config present', missing: [] },
  answers: { state: 'unknown', reason: 'first_run', count: null },
  state: 'answered', counted: true, basis: { kind: 'answered', at: 1796638020, agent: 'leader' },
  next: { action: 'new_agent', line: null, steps: null, install: null },
  files: [{ path: '~/.pi/agent/models.json', present: true, may_hold_secret: true }, { path: '~/.pi/agent/auth.json', present: true, may_hold_secret: true }],
  vars: [],
};
// #202 example C (half server, pi with no sign-in found).
const piSteps = {
  name: 'pi', state: 'sign_in', counted: false, basis: { kind: 'none_found', via: 'no provider config' },
  next: { action: 'sign_in', line: 'pi', steps: [{ step: 'run_line' }, { step: 'type', text: '/login' }, { step: 'return' }], install: null },
};
// #202 example D (empty server, grok).
const grok = {
  name: 'grok', state: 'install', counted: false, basis: { kind: 'reason', code: 'not_found' },
  next: {
    action: 'install', line: 'curl -fsSL https://x.ai/cli/install.sh | bash', steps: null,
    install: { dir: '~/.grok/bin', url: 'https://x.ai/cli', measured: { os: 'linux', arch: 'x86_64', distro: 'debian trixie', date: '2026-12-07', version: '1.0.104' }, here: true },
  },
};

test('a row is read as the server sent it: state, counted, basis and next (#203 acceptance 4)', () => {
  assert.deepEqual(rowState(claude), {
    state: 'sign_in', counted: false, basis: { kind: 'signed_out', code: 'not_signed_in' },
    next: { action: 'sign_in', line: 'claude auth login', steps: null, install: null }, unreadable: false,
  });
  assert.deepEqual(rowState(piAnswered), {
    state: 'answered', counted: true, basis: { kind: 'answered', at: 1796638020, agent: 'leader' },
    next: { action: 'new_agent', line: null, steps: null, install: null }, unreadable: false,
  });
  assert.deepEqual(rowState(piSteps)?.next.steps, [{ step: 'run_line' }, { step: 'type', text: '/login' }, { step: 'return' }]);
  assert.deepEqual(rowState(grok)?.next.install, { dir: '~/.grok/bin', url: 'https://x.ai/cli', here: true, measured: { os: 'linux', version: '1.0.104', date: '2026-12-07' } }, 'the fields the card says');
  assert.equal(rowState(grok)?.unreadable, false);
});

test('a row from an older server has no state: null, and the page keeps today\u2019s rendering', () => {
  const { state: _s, counted: _c, basis: _b, next: _n, files: _f, vars: _v, ...old } = claude;
  assert.equal(rowState(old), null);
});

test('an unknown state or shape is Can\u2019t check, never guessed (#203 acceptance 4)', () => {
  const cant = (row: object, why: string) => {
    const got = rowState(row);
    assert.equal(got?.state, 'check', why);
    assert.equal(got?.unreadable, true, why);
    assert.equal(got?.counted, false, why);
    assert.equal(got?.next.line, null, `${why}: no line is offered from an unread row`);
  };
  cant({ ...claude, state: 'blessed' }, 'a state from a newer server');
  cant({ ...claude, state: 7 }, 'a state that is not a word');
  cant({ ...claude, counted: 'yes' }, 'counted not a boolean');
  cant({ ...claude, basis: { kind: 'vibes' } }, 'an unknown basis kind');
  cant({ ...claude, basis: null }, 'no basis');
  cant({ ...claude, next: { ...claude.next, action: 'pray' } }, 'an unknown action');
  cant({ ...claude, next: { ...claude.next, line: 42 } }, 'a line that is not text');
  cant({ ...claude, next: undefined }, 'no next');
  cant({ ...piSteps, next: { ...piSteps.next, steps: [{ step: 'dance' }] } }, 'an unknown step code');
  cant({ ...piSteps, next: { ...piSteps.next, steps: [{ step: 'type' }] } }, 'a type step without its text');
  cant({ ...grok, next: { ...grok.next, install: { url: 'https://x.ai/cli', here: 'maybe' } } }, 'an install without a here');
});

test('the row words and dots are one table: ready and answered read Ready; actions are amber; undecided is neutral', () => {
  const words = ['ready', 'answered', 'sign_in', 'set_key', 'install', 'test', 'check', 'unverified'].map(stateWordKey);
  assert.deepEqual(words, ['backendsStateReady', 'backendsStateReady', 'backendsStateSignIn', 'backendsStateNeedsKey', 'backendsStateInstall', 'backendsStateTest', 'backendsStateCheck', 'backendsStateUnverified']);
  assert.deepEqual(['ready', 'answered', 'sign_in', 'set_key', 'install', 'test', 'check', 'unverified'].map(stateDot),
    ['idle', 'idle', 'waiting', 'waiting', 'waiting', 'waiting', 'shell', 'shell']);
});

test('the summary is the server\u2019s; an unreadable one is none, the page never counts (#203 acceptance 1)', () => {
  // #202's half-server summary.
  const half = { ready: 0, total: 8, unverified: [], next: [{ state: 'sign_in', names: ['claude', 'codex', 'omp', 'pi'] }, { state: 'set_key', names: ['dsh'] }, { state: 'install', names: ['kiro', 'grok', 'kimi'] }] };
  assert.deepEqual(readSummary({ backends: [], summary: half }), half);
  assert.equal(readSummary({ backends: [] }), null, 'an older server sends none');
  assert.equal(readSummary({ backends: [], summary: { ...half, ready: '0' } }), null);
  assert.equal(readSummary({ backends: [], summary: { ...half, unverified: 'omp' } }), null);
  assert.equal(readSummary({ backends: [], summary: { ...half, next: [{ state: 'pray', names: ['x'] }] } }), null);
});

test('files and variables are path or name and presence only; a malformed entry is dropped', () => {
  assert.deepEqual(readFiles(claude), {
    files: [{ path: '~/.claude/settings.json', present: false }, { path: '~/.claude/.credentials.json', present: false }],
    vars: [],
  });
  assert.deepEqual(readFiles({ files: [{ path: '~/.codex/auth.json', present: null, may_hold_secret: true }, { present: true }, null], vars: [{ name: 'OPENAI_API_KEY', set: false }, { name: 3 }] }), {
    files: [{ path: '~/.codex/auth.json', present: null }],
    vars: [{ name: 'OPENAI_API_KEY', set: false }],
  });
  assert.deepEqual(readFiles({}), { files: [], vars: [] });
  // A value never rides along, whatever else the entry carries.
  assert.deepEqual(readFiles({ files: [{ path: '~/.env', present: true, value: 'sk-SENTINEL' }], vars: [{ name: 'K', set: true, value: 'sk-SENTINEL' }] }),
    { files: [{ path: '~/.env', present: true }], vars: [{ name: 'K', set: true }] });
});

test('the key and zsh steps of #202\u2019s shape addition are read; a Test carries its own row', async () => {
  // #202 shape addition (3): set_key and dsh without zsh have steps and no line.
  const dsh = { name: 'dsh', state: 'set_key', counted: false, basis: { kind: 'env_missing', names: ['DEEPSEEK_API_KEY'] },
    next: { action: 'set_key', line: null, steps: [{ step: 'add_to_login_shell', name: 'DEEPSEEK_API_KEY' }, { step: 'return' }], install: null } };
  assert.deepEqual(rowState(dsh)?.next.steps, [{ step: 'add_to_login_shell', name: 'DEEPSEEK_API_KEY' }, { step: 'return' }]);
  const zsh = { ...dsh, state: 'install', basis: { kind: 'reason', code: 'needs_zsh' }, next: { action: 'install', line: null, steps: [{ step: 'install_zsh' }, { step: 'return' }], install: null } };
  assert.equal(rowState(zsh)?.unreadable, false);
  assert.equal(rowState({ ...dsh, next: { ...dsh.next, steps: [{ step: 'add_to_login_shell' }] } })?.unreadable, true, 'a key step without its NAME');
  // #202 shape addition (1): test.row, decided again with the Test's facts.
  const { readTest } = await import('./backends-view.ts');
  const row = { name: 'kiro', state: 'sign_in', counted: false, basis: { kind: 'signed_out', code: 'not_signed_in' }, next: { action: 'sign_in', line: 'kiro-cli login', steps: null, install: null } };
  const answer = { test: { name: 'kiro', set_up: { state: 'missing', reason: 'not_signed_in' }, answers: { state: 'unknown', reason: 'test_only' }, row } };
  assert.deepEqual(readTest(answer, 'kiro')?.row, row);
  assert.equal('row' in (readTest({ test: { ...answer.test, row: undefined } }, 'kiro') ?? {}), false, 'no Refresh report yet: no row');
});

test('a kept Test is a dated basis (#202 ruling 202-3)', () => {
  const ready = { name: 'kiro', state: 'ready', counted: true, basis: { kind: 'tested', at: 1796638020, signed_in: true, via: 'builder_id', models: 24 }, next: { action: 'new_agent', line: null, steps: null, install: null } };
  assert.deepEqual(rowState(ready)?.basis, { kind: 'tested', at: 1796638020, signed_in: true, via: 'builder_id', models: 24, code: null });
  const out = { ...ready, state: 'sign_in', counted: false, basis: { kind: 'tested', at: 1796638020, signed_in: false, code: 'not_signed_in' } };
  assert.equal(rowState(out)?.unreadable, false);
  assert.equal(rowState({ ...ready, basis: { kind: 'tested', at: 'now', signed_in: true } })?.unreadable, true, 'an undated Test');
});

test('an inherited object key is unknown, never a known word (ruling 203-4)', async () => {
  const { reasonKey, hintKey, readSummary: sum } = await import('./backends-view.ts');
  for (const key of ['constructor', '__proto__', 'toString', 'hasOwnProperty']) {
    for (const [row, where] of [
      [{ ...claude, state: key }, 'as the state'],
      [{ ...claude, basis: { kind: key, code: 'x' } }, 'as the basis kind'],
      [{ ...claude, next: { ...claude.next, action: key } }, 'as the action'],
      [{ ...piSteps, next: { ...piSteps.next, steps: [{ step: key }] } }, 'as a step code'],
    ] as const) {
      const got = rowState(row);
      assert.deepEqual([got?.state, got?.unreadable, got?.next.line, got?.next.action], ['check', true, null, 'refresh'], `${key} ${where}: Can't check, only Refresh`);
    }
    assert.equal(stateWordKey(key), 'backendsStateCheck', `${key}: the Can't check word`);
    assert.equal(stateDot(key), 'shell');
    assert.equal(reasonKey(key), 'backendsReasonUnknown', `${key}: an unknown reason`);
    assert.equal(hintKey(key), null);
    assert.equal(sum({ summary: { ready: 0, total: 1, unverified: [], next: [{ state: key, names: ['x'] }] } }), null);
  }
  assert.equal(rowState({ ...claude, next: { ...claude.next, action: 'launch_rockets' } })?.unreadable, true, 'a known state with an unknown action');
});

// Board #214: `next.app`, the key the app can take, is read at the door; anything unreadable is no app step (the
// row keeps today's step), never an unreadable row.
test('a step\u2019s app key is read as sent, and a malformed one is dropped without spoiling the row (#214)', () => {
  const dsh = (app: unknown) => ({ ...claude, name: 'dsh', state: 'set_key', basis: { kind: 'env_missing', names: ['DEEPSEEK_API_KEY'] },
    next: { action: 'set_key', line: null, install: null, steps: [{ step: 'add_to_login_shell', name: 'DEEPSEEK_API_KEY' }, { step: 'return' }], app } });
  assert.deepEqual(rowState(dsh({ names: ['DEEPSEEK_API_KEY'], cli: 'tmm agent backends set dsh DEEPSEEK_API_KEY' }))?.next.app,
    { names: ['DEEPSEEK_API_KEY'], cli: 'tmm agent backends set dsh DEEPSEEK_API_KEY' });
  for (const bad of [null, undefined, {}, { names: [], cli: 'x' }, { names: ['A'], cli: '' }, { names: [1], cli: 'x' }, 'x']) {
    const r = rowState(dsh(bad));
    assert.equal(r?.unreadable, false, JSON.stringify(bad));
    assert.equal(r?.next.app, undefined, JSON.stringify(bad));
  }
});
