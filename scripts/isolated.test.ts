// Board #503: the isolated runner. The docker argv is pinned here because
// each rule in it is an incident (see isolated.mjs): no network, none of the
// real HOME, an empty env, only the worktree writable, and a self-check that
// refuses to start when any of that does not hold.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { chmodSync, existsSync, lstatSync, mkdtempSync, mkdirSync, readdirSync, readFileSync, readlinkSync, realpathSync, rmSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { IMAGE, ancestry, cargoJobs, containerEnv, containerName, dockerArgs, forbiddenPaths, installRefusal, makeRunDir, newRunId, nodeRuntime, parseArgs, pnpmInstallsIn, RECEIPT, receiptRefusal, Refusal, roRefusal, runRecorded, selfCheck, target, withTripwire } from './isolated.mjs';

const home = '/local/home/u';
const worktree = '/local/home/u/work/repo/worktree/a-1';
const args = () => dockerArgs({
  worktree, gitDirs: { common: '/local/home/u/work/repo/.git', own: '/local/home/u/work/repo/.git/worktrees/a-1' },
  uid: 1000, gid: 100, home, forbidden: forbiddenPaths({ home, env: {}, worktree }), command: ['pnpm', 'test'],
});

test('the container has no network and runs as the caller; the self-check shell stays PID 1 to reap', () => {
  const a = args();
  assert.deepEqual(a.slice(0, 6), ['run', '--rm', '--network', 'none', '--user', '1000:100']);
  // The command runs as a CHILD of the self-check shell, never exec'd over
  // it: as PID 1 the command left a killed tree's orphans as zombies, and the
  // process-tree tests read them as alive (measured, 2026-11-02).
  assert.ok(!selfCheck([]).includes('exec "$@"'));
});

test('no mount exposes the real HOME: only the worktree and its git dirs are writable', () => {
  const a = args();
  const mounts = a.flatMap((x, i) => (a[i - 1] === '-v' ? [x] : []));
  const writable = mounts.filter((m) => !m.endsWith(':ro'));
  assert.deepEqual(writable.sort(), [`${worktree}:${worktree}`, '/local/home/u/work/repo/.git/worktrees/a-1:/local/home/u/work/repo/.git/worktrees/a-1'].sort());
  for (const m of mounts) {
    const src = m.split(':')[0];
    assert.notEqual(src, home, 'the HOME itself is never mounted');
    if (src.startsWith(`${home}/`)) {
      assert.ok(src.startsWith(`${home}/work/`) || /\/\.(cargo\/(bin|registry)|rustup)$/.test(src), `only the repo and the read-only toolchain under HOME: ${m}`);
    }
  }
  assert.ok(mounts.filter((m) => /\.(cargo|rustup)/.test(m)).every((m) => m.endsWith(':ro')), 'the toolchain is read-only');
});

test('a --ro directory is mounted read-only at its own path, after the worktree, and adds nothing writable (board #143)', () => {
  const a = dockerArgs({
    worktree, gitDirs: { common: '/local/home/u/work/repo/.git', own: '/local/home/u/work/repo/.git/worktrees/a-1' },
    uid: 1000, gid: 100, home, forbidden: [], command: ['true'], readOnly: ['/opt/cache/std-x', `${worktree}/temp/mac-check/vendor-y`],
  });
  const mounts = a.flatMap((x, i) => (a[i - 1] === '-v' ? [x] : []));
  assert.deepEqual(mounts.slice(-2), ['/opt/cache/std-x:/opt/cache/std-x:ro', `${worktree}/temp/mac-check/vendor-y:${worktree}/temp/mac-check/vendor-y:ro`],
    'last, so a set inside the worktree is read-only over the writable worktree');
  assert.equal(mounts.filter((m) => !m.endsWith(':ro')).length, 2, 'still only the worktree and its git dir are writable');
});

test('the runner\'s own options come before its --: --ro takes an absolute, mountable, existing directory', () => {
  const dir = mkdtempSync(join(tmpdir(), 'iso-ro-'));
  try {
    assert.deepEqual(parseArgs(['--', 'pnpm', 'test']), { readOnly: [], command: ['pnpm', 'test'] });
    assert.deepEqual(parseArgs(['--ro', dir, '--', 'node', '--ro', 'x']), { readOnly: [dir], command: ['node', '--ro', 'x'] }, 'after -- everything is the command');
    assert.deepEqual(parseArgs(['pnpm', 'test']), { readOnly: [], command: ['pnpm', 'test'] }, 'no -- : all of it is the command, as before');
    for (const bad of [['--ro', 'rel', '--', 'x'], ['--ro', join(dir, 'absent'), '--', 'x'], ['--ro', '/a:b', '--', 'x'], ['--ro', '--', 'x'], ['--rw', dir, '--', 'x']]) {
      assert.throws(() => parseArgs(bad), Refusal, bad.join(' '));
    }
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('--ro has ONE identity: the door resolves the real path once; an alias, a loop and a dangling link (board #143 round 1)', () => {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'iso-ro-real-')));
  try {
    const real = join(dir, 'real'); mkdirSync(real);
    symlinkSync(real, join(dir, 'alias'));
    assert.deepEqual(parseArgs(['--ro', join(dir, 'alias'), '--', 'x']).readOnly, [real], 'an alias is the directory it resolves to: that is what is checked and mounted');
    symlinkSync(join(dir, 'loop-b'), join(dir, 'loop-a')); symlinkSync(join(dir, 'loop-a'), join(dir, 'loop-b'));
    symlinkSync(join(dir, 'gone'), join(dir, 'dangling'));
    for (const bad of ['loop-a', 'dangling']) assert.throws(() => parseArgs(['--ro', join(dir, bad), '--', 'x']), /cannot be resolved/u, bad);
    writeFileSync(join(dir, 'file'), '');
    symlinkSync(join(dir, 'file'), join(dir, 'to-file'));
    assert.throws(() => parseArgs(['--ro', join(dir, 'to-file'), '--', 'x']), /is not a directory/u);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('--ro refuses, before docker, a real path inside or containing what the self-check hides, by the self-check\'s own lists', () => {
  const forbidden = [...forbiddenPaths({ home, env: {}, worktree }), '/local/home/u/work/repo/.tmm'];
  const chain = ancestry(worktree, '/local/home/u/work/repo');
  const verdict = (p: string) => roRefusal(p, { forbidden, chain, worktree });
  // Inside a protected location (validator-2's case: an alias that resolves into the home's protected set).
  assert.match(verdict('/local/home/u/.ssh')!, /\/local\/home\/u\/\.ssh/u);
  assert.match(verdict('/local/home/u/.config/teammux/sock')!, /\.config/u);
  assert.match(verdict('/local/home/u/work/repo/.tmm/agents')!, /\.tmm/u);
  // Containing one: the home itself, an ancestor of the checkout, '/'.
  assert.match(verdict('/local/home/u')!, /contains|ancestor/u);
  assert.match(verdict('/local/home')!, /contains|ancestor/u);
  assert.match(verdict('/local')!, /contains|ancestor/u);
  assert.match(verdict('/')!, /\//u);
  // Beside the way down: another project, another worktree, the checkout's own files.
  assert.match(verdict('/local/home/u/work/other-project')!, /beside the way down/u);
  assert.match(verdict('/local/home/u/work/repo/worktree/b-2')!, /beside the way down/u);
  assert.match(verdict('/local/home/u/work/repo/src')!, /beside the way down/u);
  // Allowed: inside this worktree (the default sets), and a place the runner does not hide (the shared override).
  assert.equal(verdict(`${worktree}/temp/mac-check/vendor-x`), null);
  assert.equal(verdict('/opt/cache/mac-check/std-x'), null);
  assert.equal(verdict('/local/home/u/work/repo/.git'), null, 'the shared git dir the runner already mounts read-only');
});

test('--ro mounts only a PREPARED set: its receipt names it; a socket dir, another name, a malformed receipt refuse (board #143 round 2)', () => {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'iso-ro-receipt-')));
  try {
    assert.equal(RECEIPT, '.teammux-prepared-set');
    const set = join(dir, 'vendor2-abc'); mkdirSync(set);
    writeFileSync(join(set, RECEIPT), JSON.stringify({ kind: 'vendor', key: 'vendor2-abc' }));
    assert.equal(receiptRefusal(set), null);
    // Shapes of live-socket directories outside the home, on owned fixtures: no receipt.
    for (const shape of ['tmp/tmux-1000', 'run/user/1000']) {
      const d = join(dir, shape); mkdirSync(d, { recursive: true });
      assert.match(receiptRefusal(d)!, /no prepared-set receipt.*pnpm run check:mac/su, shape);
    }
    const other = join(dir, 'std2-x'); mkdirSync(other);
    writeFileSync(join(other, RECEIPT), JSON.stringify({ kind: 'vendor', key: 'vendor2-abc' }));
    assert.match(receiptRefusal(other)!, /is for vendor2-abc, not std2-x/u, 'a receipt copied from another set');
    const junk = join(dir, 'vendor2-junk'); mkdirSync(junk);
    writeFileSync(join(junk, RECEIPT), '{not json');
    assert.match(receiptRefusal(junk)!, /no prepared-set receipt/u);
    const nokind = join(dir, 'vendor2-nokind'); mkdirSync(nokind);
    writeFileSync(join(nokind, RECEIPT), JSON.stringify({ key: 'vendor2-nokind' }));
    assert.match(receiptRefusal(nokind)!, /no prepared-set receipt/u);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the environment is built from nothing: HOME, XDG and CARGO_HOME are private, no TMM_/TOKEN/TMUX', () => {
  const a = args();
  const env = a.flatMap((x, i) => (a[i - 1] === '-e' ? [x] : []));
  const keys = env.map((e) => e.split('=')[0]);
  assert.ok(!keys.some((k) => /^(TMM_|TOKEN$|TMUX)/.test(k)), keys.join(' '));
  for (const k of ['HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'TMPDIR', 'CARGO_HOME']) {
    const v = env.find((e) => e.startsWith(`${k}=`));
    assert.ok(v && v.split('=')[1].startsWith('/tmp'), `${k} is under the private /tmp: ${v}`);
  }
  assert.ok(!a.includes('--env-file'), 'no env file crosses either');
});

test('a HOME above the worktree is checked by what it holds; another HOME by itself; plus the live config and socket', () => {
  const f = forbiddenPaths({ home, env: {}, worktree });
  for (const p of ['.config', '.ssh', '.kiro', '.cargo', '.rustup']) assert.ok(f.includes(`${home}/${p}`), p);
  assert.ok(f.includes(`${home}/.config/tmux-mobile/sock/gateway.sock`));
  assert.ok(f.includes(`${home}/.config/teammux/sock/gateway.sock`), 'both names of the config root');
  assert.ok(!f.includes(home), 'docker creates the ancestor itself, empty');
  assert.ok(forbiddenPaths({ home: '/elsewhere/h', env: {}, worktree }).includes('/elsewhere/h'));
  assert.ok(forbiddenPaths({ home, env: { XDG_CONFIG_HOME: '/x/cfg' }, worktree }).includes('/x/cfg/tmux-mobile/sock/gateway.sock'));
});

/** Run the self-check in a plain bash on this host (no docker), with a
 * private HOME. The forbidden list names paths of a scratch dir. */
function runCheck(forbidden: string[], extraEnv: Record<string, string> = {}) {
  const t = mkdtempSync(join(tmpdir(), 'tmm-isolated-test-'));
  const env = { PATH: '/usr/bin:/bin', HOME: join(t, 'h'), XDG_CONFIG_HOME: join(t, 'h/c'), XDG_DATA_HOME: join(t, 'h/d'), XDG_STATE_HOME: join(t, 'h/s'), CARGO_HOME: join(t, 'ch'), ...extraEnv };
  const r = spawnSync('bash', ['-c', selfCheck(forbidden), 'isolated', 'echo', 'RAN'], { env, encoding: 'utf8' });
  return { t, r };
}

test('the self-check refuses a visible host path and a forbidden variable before any probe or command', () => {
  const visible = mkdtempSync(join(tmpdir(), 'tmm-isolated-seen-'));
  mkdirSync(join(visible, 'sock'), { recursive: true });
  try {
    const seen = runCheck([join(visible, 'sock')]);
    assert.equal(seen.r.status, 97, seen.r.stderr);
    assert.match(seen.r.stderr, /REFUSED: a host path is visible/);
    assert.ok(!seen.r.stdout.includes('RAN'), 'the command never ran');
    const tmm = runCheck([join(visible, 'absent')], { TMM_SERVER: 'ws://x' });
    assert.equal(tmm.r.status, 97);
    assert.match(tmm.r.stderr, /forbidden variable/);
    for (const x of [seen, tmm]) rmSync(x.t, { recursive: true, force: true });
  } finally {
    rmSync(visible, { recursive: true, force: true });
  }
});

test('the self-check probes TCP only and never opens the live socket path', () => {
  const s = selfCheck(['/h/.config/tmux-mobile/sock/gateway.sock']);
  assert.match(s, /\/dev\/tcp\/127\.0\.0\.1\/9899/);
  assert.ok(!/(nc|socat|curl)\b.*gateway\.sock/.test(s) && !s.includes('-U '), 'the socket is only tested with [ -e ]');
});

// ---- reviewer P1-A / P2-B on 74738836: the target, the path down, the setup ----
// Sentinel repos only, in a scratch dir: no real checkout is read or bound,
// and no check below reaches the TCP probes (each refuses before them).

function sentinel() {
  const t = mkdtempSync(join(tmpdir(), 'tmm-isolated-repo-'));
  const main = join(t, 'proj');
  mkdirSync(main);
  const g = (cwd: string, ...a: string[]) => {
    const r = spawnSync('git', a, { cwd, encoding: 'utf8', env: { PATH: '/usr/bin:/bin', HOME: t, GIT_CONFIG_NOSYSTEM: '1' } });
    assert.equal(r.status, 0, r.stderr);
  };
  g(main, 'init', '-q', '-b', 'main');
  g(main, '-c', 'user.email=t@t', '-c', 'user.name=t', 'commit', '-q', '--allow-empty', '-m', 'root');
  g(main, 'worktree', 'add', '-q', '-b', 'w', join(main, 'worktree', 'a-1'));
  return { t, main, linked: join(main, 'worktree', 'a-1') };
}

test('the main checkout (own git dir == common dir) is refused before any docker call', () => {
  const s = sentinel();
  try {
    assert.throws(() => target({ cwd: s.main, env: {}, home: '/nonexistent-home' }), (e: Error) => e instanceof Refusal && /main checkout/.test(e.message));
    const ok = target({ cwd: s.linked, env: {}, home: '/nonexistent-home' });
    assert.equal(ok.worktree, realpathSync(s.linked));
    assert.equal(ok.main, realpathSync(s.main));
  } finally {
    rmSync(s.t, { recursive: true, force: true });
  }
});

test('an inherited GIT_* override, a worktree holding .tmm/, and a HOME inside the target are refused', () => {
  const s = sentinel();
  try {
    for (const k of ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_COMMON_DIR', 'GIT_INDEX_FILE']) {
      assert.throws(() => target({ cwd: s.linked, env: { [k]: join(s.main, '.git') }, home: '/nonexistent-home' }), (e: Error) => e instanceof Refusal && e.message.startsWith(k));
    }
    mkdirSync(join(s.linked, '.tmm', 'agents'), { recursive: true });
    assert.throws(() => target({ cwd: s.linked, env: {}, home: '/nonexistent-home' }), (e: Error) => e instanceof Refusal && /\.tmm/.test(e.message));
    rmSync(join(s.linked, '.tmm'), { recursive: true });
    assert.throws(() => target({ cwd: s.linked, env: {}, home: join(s.linked, 'h') }), (e: Error) => e instanceof Refusal && /HOME/.test(e.message));
  } finally {
    rmSync(s.t, { recursive: true, force: true });
  }
});

test('along the path down only the next component is allowed, plus .git in the main checkout', () => {
  const chain = ancestry('/r/proj/worktree/a-1', '/r/proj');
  assert.deepEqual(chain, [['/r/proj/worktree', ['a-1']], ['/r/proj', ['worktree', '.git']], ['/r', ['proj']]]);
});

test('a checkout .tmm/ or another worktree beside the target is refused inside, before any probe', () => {
  const t = mkdtempSync(join(tmpdir(), 'tmm-isolated-chain-'));
  try {
    const main = join(t, 'proj');
    mkdirSync(join(main, 'worktree', 'a-1'), { recursive: true });
    mkdirSync(join(main, '.git'));
    const chain = ancestry(join(main, 'worktree', 'a-1'), main).filter(([d]) => d.startsWith(main));
    const clean = runCheckChain(t, chain);
    assert.match(clean.r.stderr, /the private HOME could not be made/, 'a clean path passes the chain step and stops at the setup');
    mkdirSync(join(main, '.tmm', 'agents'), { recursive: true });
    const tmm = runCheckChain(t, chain);
    assert.equal(tmm.r.status, 97, tmm.r.stderr);
    assert.match(tmm.r.stderr, /more than the way down is visible in .*proj: \.tmm/);
    assert.ok(!tmm.r.stdout.includes('RAN') && !tmm.r.stderr.includes('passed'));
    rmSync(join(main, '.tmm'), { recursive: true });
    mkdirSync(join(main, 'worktree', 'b-2'));
    const other = runCheckChain(t, chain);
    assert.equal(other.r.status, 97);
    assert.match(other.r.stderr, /worktree: b-2/);
  } finally {
    rmSync(t, { recursive: true, force: true });
  }
});

test('the path-down walk refuses a name with a space, a lone *, and an ancestor that cannot be read', () => {
  const t = mkdtempSync(join(tmpdir(), 'tmm-isolated-walk-'));
  try {
    const main = join(t, 'proj');
    mkdirSync(join(main, 'worktree', 'a-1'), { recursive: true });
    mkdirSync(join(main, '.git'));
    const chain = ancestry(join(main, 'worktree', 'a-1'), main).filter(([d]) => d.startsWith(main));
    mkdirSync(join(main, 'two words'));
    const spaced = runCheckChain(t, chain);
    assert.equal(spaced.r.status, 97, spaced.r.stderr);
    assert.match(spaced.r.stderr, /visible in .*proj: two words$/m, 'the whole name, not two words');
    rmSync(join(main, 'two words'), { recursive: true });
    mkdirSync(join(main, 'worktree', '*'));
    const star = runCheckChain(t, chain);
    assert.equal(star.r.status, 97, star.r.stderr);
    assert.match(star.r.stderr, /visible in .*worktree: \*$/m, 'a lone * is a name, never a glob');
    rmSync(join(main, 'worktree', '*'), { recursive: true });
    chmodSync(join(main, 'worktree'), 0o300);
    const unreadable = runCheckChain(t, chain);
    chmodSync(join(main, 'worktree'), 0o755);
    assert.equal(unreadable.r.status, 97, unreadable.r.stderr);
    assert.match(unreadable.r.stderr, /worktree cannot be listed/, 'an unreadable ancestor refuses, never reads as empty');
    for (const r of [spaced, star, unreadable]) assert.ok(!r.r.stdout.includes('RAN') && !r.r.stderr.includes('passed'));
  } finally {
    rmSync(t, { recursive: true, force: true });
  }
});

/** The self-check with only `chain` and a HOME that cannot be made, so a
 * clean chain stops at the setup step (97, "could not be made") and never
 * reaches the TCP probes on this host. */
function runCheckChain(t: string, chain: [string, string[]][]) {
  const env = { PATH: '/usr/bin:/bin', HOME: '/proc/self/no-home', XDG_CONFIG_HOME: '/proc/self/no-home/c', XDG_DATA_HOME: '/proc/self/no-home/d', XDG_STATE_HOME: '/proc/self/no-home/s', CARGO_HOME: join(t, 'ch') };
  return { r: spawnSync('bash', ['-c', selfCheck([], chain), 'isolated', 'echo', 'RAN'], { env, encoding: 'utf8' }) };
}

test('a setup step that fails refuses: the command does not run and "passed" is never printed', () => {
  const r = spawnSync('bash', ['-c', selfCheck([]), 'isolated', 'echo', 'RAN'], {
    env: { PATH: '/usr/bin:/bin', HOME: '/proc/self/no-home', XDG_CONFIG_HOME: '/proc/self/no-home/c', XDG_DATA_HOME: '/proc/self/no-home/d', XDG_STATE_HOME: '/proc/self/no-home/s', CARGO_HOME: '/proc/self/no-home/ch' },
    encoding: 'utf8',
  });
  assert.equal(r.status, 97, r.stderr);
  assert.match(r.stderr, /the private HOME could not be made/);
  assert.ok(!r.stdout.includes('RAN'), 'the command never ran');
  assert.ok(!r.stderr.includes('self-check passed'));
});

test('the TCP probes come after every refusal that can be tested on a host', () => {
  const s = selfCheck(['/x'], [['/r', ['a']]]);
  const probe = s.indexOf('/dev/tcp/');
  for (const step of ['[ -e', 'forbidden variable', 'more than the way down', 'could not be made', '.zshrc could not', 'toolchain link']) {
    assert.ok(s.indexOf(step) !== -1 && s.indexOf(step) < probe, `${step} is checked before the probes`);
  }
});

// ---- board #503: the default-port tripwire (reviewer P1-A/P1-B on 586c6fbb) ----
// The pins say where it sits and what it never does; the behaviour rows run
// it for real, ONLY inside the accepted isolated runner (ISOLATED_RUNNER=1,
// exported after the self-check), on a test port beside the run's own
// tripwire, never on a host where a live gateway listens.
test('the tripwire sits between "passed" and the verdict and reads no peer bytes', () => {
  const s = selfCheck([]);
  const passed = s.indexOf('self-check passed');
  const start = s.indexOf("'/usr/bin/node' -e");
  const run = s.indexOf('"$@"');
  const verdict = s.indexOf('exit 98');
  assert.ok(passed < start && start < run && run < verdict, 'passed, the tripwire, the command, the verdict');
  assert.match(s, /pauseOnConnect: true/, 'an accepted socket is never read');
  assert.ok(!/on\("data"|\.read\(|toString\("latin1"\)|head/.test(s.slice(start, run)), 'no peer bytes, no head');
  assert.ok(!s.includes('exec "$@"'));
});

const inside = process.env.ISOLATED_RUNNER === '1';

/** Run `body` (bash) as the command inside the tripwire, on a test port. */
function tripped(body: string) {
  const t = mkdtempSync(join(tmpdir(), 'tmm-tripwire-'));
  const port = String(20000 + Math.floor(Math.random() * 20000));
  // The node running this test (board #9): /usr/bin/node only where it is.
  const script = ['fail() { echo "[isolated] REFUSED: $1" >&2; exit 97; }', ...withTripwire(realpathSync(process.execPath))].join('\n');
  const r = spawnSync('bash', ['-c', script, 'isolated', 'bash', '-c', body], {
    env: { PATH: '/usr/bin:/bin', TRIPWIRE_PORT: port, TRIPWIRE_BASE: join(t, 'tw'), TW_DIR: t },
    encoding: 'utf8', timeout: 30_000,
  });
  rmSync(t, { recursive: true, force: true });
  return { r, port };
}

const dial = (send: string) => `exec 3<>/dev/tcp/127.0.0.1/$TRIPWIRE_PORT; ${send}`;

test('a clean command keeps its own status', { skip: !inside }, () => {
  assert.equal(tripped('exit 0').r.status, 0);
  assert.equal(tripped('exit 7').r.status, 7);
});

test('a connection that sends nothing, half a head, or comes at the very end is counted', { skip: !inside }, () => {
  for (const [name, body] of [
    ['held with no data', dial('sleep 0.3')],
    ['half a head as the command exits', dial('printf "GET / HTTP/1.1\\r\\nHost: x" >&3')],
    ['at the very end', dial(':')],
  ] as const) {
    const { r } = tripped(body);
    assert.equal(r.status, 98, `${name}: ${r.stderr}`);
    assert.match(r.stderr, /TRIPWIRE: 1 connection\(s\)/, name);
  }
});

test('no peer byte reaches the output: credentials, cookies, signed paths and binary payloads', { skip: !inside }, () => {
  const sentinels = ['Bearer-SENTINEL-1', 'cookie-SENTINEL-2', 'token=SENTINEL-3', '/signed/SENTINEL-4'];
  const body = dial(`printf "GET /signed/SENTINEL-4?token=SENTINEL-3 HTTP/1.1\\r\\nAuthorization: Bearer-SENTINEL-1\\r\\nCookie: cookie-SENTINEL-2\\r\\n\\r\\n\\x00\\xffraw" >&3; sleep 0.2`);
  const { r } = tripped(body);
  assert.equal(r.status, 98, r.stderr);
  for (const s of sentinels) assert.ok(!r.stderr.includes(s) && !r.stdout.includes(s), `${s} is never printed`);
});

test('a listener that dies, or cannot write its record, fails closed', { skip: !inside }, () => {
  const died = tripped('kill -9 $(pgrep -f "$TW_DIR/tw") 2>/dev/null; sleep 0.2');
  assert.equal(died.r.status, 97, died.r.stderr);
  assert.match(died.r.stderr, /tripwire died|record cannot be read|did not stop|ended with status/);
  const unwritable = tripped(`chmod 0400 "$TW_DIR/tw.count"; ${dial('sleep 0.3')}`);
  assert.equal(unwritable.r.status, 97, unwritable.r.stderr);
  assert.match(unwritable.r.stderr, /tripwire died|ended with status/, 'a failed record write fails closed');
  const quiet = tripped(`chmod 0400 "$TW_DIR/tw.count"; sleep 0.2`);
  assert.equal(quiet.r.status, 97, `a final record that cannot be written is never a clean run: ${quiet.r.stderr}`);
});

// ---- board #514: refuse while the worktree's install is incomplete ----
// pnpm since board #33. Sentinel directories only; the process scan is
// injected, except the rows that read the real /proc: stand-ins in argv
// shape, and a REAL `pnpm install --frozen-lockfile` held in its root
// install script by a sentinel file.

function installTree(opts: { pkg?: boolean; marker?: boolean; markerOlder?: boolean }) {
  const t = realpathSync(mkdtempSync(join(tmpdir(), 'tmm-isolated-install-')));
  if (opts.pkg !== false) writeFileSync(join(t, 'package.json'), '{}');
  writeFileSync(join(t, 'pnpm-lock.yaml'), "lockfileVersion: '9.0'\n");
  if (opts.marker !== false) {
    mkdirSync(join(t, 'node_modules'));
    writeFileSync(join(t, 'node_modules', '.modules.yaml'), '{}');
    if (opts.markerOlder) utimesSync(join(t, 'node_modules', '.modules.yaml'), new Date(1000), new Date(1000));
  }
  return t;
}
const none = () => [];

test('a complete install runs; a missing marker, a stale marker and a running install each refuse', () => {
  const ok = installTree({});
  const missing = installTree({ marker: false });
  const stale = installTree({ markerOlder: true });
  const nopkg = installTree({ pkg: false, marker: false });
  try {
    assert.equal(installRefusal({ worktree: ok, installs: none }), null, 'a complete install is never refused');
    assert.equal(installRefusal({ worktree: nopkg, installs: none }), null, 'nothing to install, nothing refused');
    const fix = `run \`pnpm install --frozen-lockfile\` alone in ${missing}, wait for it to exit, then retry`;
    assert.equal(installRefusal({ worktree: missing, installs: none }), `node_modules is missing or its install did not finish (no node_modules/.modules.yaml); ${fix}`, 'the refusal names the worktree and the fix');
    assert.match(installRefusal({ worktree: stale, installs: none }) ?? '', /older than pnpm-lock\.yaml.*run `pnpm install --frozen-lockfile` alone in /);
    assert.equal(installRefusal({ worktree: ok, installs: () => [4242] }), `a pnpm install is still running in ${ok} (pid 4242); wait for it to exit, then retry`, 'a running install refuses even beside a marker');
  } finally {
    for (const d of [ok, missing, stale, nopkg]) rmSync(d, { recursive: true, force: true });
  }
});

// Measured with pnpm 12.16.1 (#33): `pnpm install --lockfile-only` rewrote the
// lock with the same content, and the named fix, `pnpm install
// --frozen-lockfile`, answered "Lockfile is up to date" without touching
// node_modules/.modules.yaml, so the refusal sent its reader round in a loop.
// pnpm's record of what it installed, node_modules/.pnpm/lock.yaml, is the
// lock's project document byte for byte; equal means the tree is the lock's.
test('a marker older than a lock whose content pnpm already installed runs; one whose content differs still refuses', () => {
  const project = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    dependencies:\n      marked:\n        specifier: 17.0.3\n        version: 17.0.3\n";
  const lock = `---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    packageManagerDependencies:\n      pnpm:\n        specifier: 12.16.1\n        version: 12.16.1\n\n---\n${project}`;
  const same = installTree({ markerOlder: true });
  const differs = installTree({ markerOlder: true });
  try {
    for (const t of [same, differs]) { writeFileSync(join(t, 'pnpm-lock.yaml'), lock); mkdirSync(join(t, 'node_modules', '.pnpm')); }
    writeFileSync(join(same, 'node_modules', '.pnpm', 'lock.yaml'), project);
    writeFileSync(join(differs, 'node_modules', '.pnpm', 'lock.yaml'), project.replaceAll('17.0.3', '17.0.2'));
    assert.equal(installRefusal({ worktree: same, installs: none }), null, 'what pnpm installed is what the lock says');
    assert.match(installRefusal({ worktree: differs, installs: none }) ?? '', /older than pnpm-lock\.yaml/);
  } finally {
    for (const d of [same, differs]) rmSync(d, { recursive: true, force: true });
  }
});

test('a marker that is not a regular file refuses; an unreadable lock refuses, an absent one does not', () => {
  const dirMarker = installTree({ marker: false });
  const badLock = installTree({});
  const noLock = installTree({});
  try {
    mkdirSync(join(dirMarker, 'node_modules', '.modules.yaml'), { recursive: true });
    assert.match(installRefusal({ worktree: dirMarker, installs: none }) ?? '', /^node_modules\/\.modules\.yaml is not a regular file; run `pnpm install --frozen-lockfile` alone in /);
    // A self-loop symlink: stat fails with ELOOP, not ENOENT, whoever runs it.
    rmSync(join(badLock, 'pnpm-lock.yaml'));
    symlinkSync('pnpm-lock.yaml', join(badLock, 'pnpm-lock.yaml'));
    assert.equal(installRefusal({ worktree: badLock, installs: none }), 'pnpm-lock.yaml cannot be read (ELOOP), so the install cannot be judged; fix it, then retry');
    rmSync(join(noLock, 'pnpm-lock.yaml'));
    assert.equal(installRefusal({ worktree: noLock, installs: none }), null, 'no lock: no staleness to judge');
  } finally {
    for (const d of [dirMarker, badLock, noLock]) rmSync(d, { recursive: true, force: true });
  }
});

// Each stand-in leads its own process group: kill the group, its children too.
function killGroup(pid: number | undefined) { try { process.kill(-pid!, 'SIGKILL'); } catch { /* already gone */ } }
function waitFor(cond: () => boolean, ms: number) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline && !cond()) spawnSync('sleep', ['0.05']);
  return cond();
}

test('the process scan finds a pnpm install by its cwd and argv words, and nothing else', () => {
  const t = realpathSync(mkdtempSync(join(tmpdir(), 'tmm-isolated-pnpm-')));
  const other = realpathSync(mkdtempSync(join(tmpdir(), 'tmm-isolated-other-')));
  // pnpm 12.16.1's argv, measured: `pnpm install --frozen-lockfile`, one
  // element per word. The stand-in is a script NAMED pnpm, so its argv is
  // `bash …/pnpm install --frozen-lockfile`: a path ending in /pnpm, then the verb.
  const bin = realpathSync(mkdtempSync(join(tmpdir(), 'tmm-isolated-bin-')));
  writeFileSync(join(bin, 'pnpm'), '#!/bin/bash\nsleep 30\n', { mode: 0o755 });
  const stand = join(bin, 'pnpm');
  const install = (cwd: string, verb = 'install') => spawn(stand, [verb, '--frozen-lockfile'], { cwd, stdio: 'ignore', detached: true });
  const pathed = (cwd: string) => spawn(stand, ['i'], { cwd, stdio: 'ignore', detached: true });
  // `pnpm test` is not an install; nor is a shell string that reads `pnpm install`.
  const run = (cwd: string) => spawn(stand, ['test'], { cwd, stdio: 'ignore', detached: true });
  const shell = (cwd: string) => spawn('bash', ['-c', "exec -a sh bash -c 'sleep 30; :' 'pnpm install'"], { cwd, stdio: 'ignore', detached: true });
  const procs = [install(t), pathed(t), install(t, 'add'), run(t), shell(t), install(other)];
  const [here, path, added, notInstall, sh, there] = procs;
  try {
    let found: number[] = [];
    waitFor(() => [here, path, added].every((p) => (found = pnpmInstallsIn(t)).includes(p.pid!)), 5000);
    for (const p of [here, path, added]) assert.ok(found.includes(p.pid!), `found: ${found}`);
    assert.ok(!found.includes(notInstall.pid!), 'pnpm test is not an install');
    assert.ok(!found.includes(sh.pid!), 'a shell string that mentions pnpm install is not an install');
    assert.ok(!found.includes(there.pid!), 'another worktree\'s install is not this one\'s');
    assert.deepEqual(pnpmInstallsIn(join(t, 'nope')), [], 'a directory with no install has none');
  } finally {
    for (const c of procs) killGroup(c.pid);
    for (const d of [t, other, bin]) rmSync(d, { recursive: true, force: true });
  }
});

test('a REAL pnpm install is refused while its root scripts run after the marker, and passes once it exits', () => {
  const t = realpathSync(mkdtempSync(join(tmpdir(), 'tmm-isolated-realpnpm-')));
  const other = realpathSync(mkdtempSync(join(tmpdir(), 'tmm-isolated-other-')));
  // A local file: dependency gives pnpm a node_modules to write (offline, a
  // private store); the root install script holds pnpm until `go` appears.
  mkdirSync(join(t, 'dep'));
  writeFileSync(join(t, 'dep', 'package.json'), '{"name":"dep","version":"1.0.0"}');
  writeFileSync(join(t, 'package.json'), JSON.stringify({ name: 'sentinel', version: '1.0.0', private: true, dependencies: { dep: 'file:./dep' }, scripts: { install: 'while [ ! -e go ]; do sleep 0.1; done' } }));
  const env = { ...process.env, npm_config_store_dir: join(t, '.store'), npm_config_cache_dir: join(t, '.cache'), npm_config_offline: 'true' };
  const lock = spawnSync('pnpm', ['install', '--lockfile-only', '--ignore-scripts'], { cwd: t, env, stdio: 'ignore' });
  assert.equal(lock.status, 0, 'the sentinel lockfile is written');
  utimesSync(join(t, 'pnpm-lock.yaml'), new Date(1000), new Date(1000));
  const pnpm = spawn('pnpm', ['install', '--frozen-lockfile'], { cwd: t, env, stdio: 'ignore', detached: true });
  let exited = false;
  pnpm.on('exit', () => { exited = true; });
  const marker = join(t, 'node_modules', '.modules.yaml');
  try {
    assert.ok(waitFor(() => existsSync(marker) && existsSync(join(t, 'node_modules', 'dep')) && pnpmInstallsIn(t).length > 0, 30000), 'pnpm wrote the marker and is still running');
    assert.match(installRefusal({ worktree: t }) ?? '', /^a pnpm install is still running in /, 'the marker exists, pnpm runs its root script: refused');
    assert.equal(pnpmInstallsIn(other).length, 0, 'another cwd sees no install');
    writeFileSync(join(t, 'go'), '');
    assert.ok(waitFor(() => pnpmInstallsIn(t).length === 0, 30000), 'pnpm exits once the sentinel is there');
    assert.equal(installRefusal({ worktree: t }), null, 'after pnpm exits, the run goes ahead');
  } finally {
    if (!exited) killGroup(pnpm.pid);
    rmSync(t, { recursive: true, force: true }); rmSync(other, { recursive: true, force: true });
  }
});

test('the install check runs before any docker call, after the target check', () => {
  const src = readFileSync(new URL('./isolated.mjs', import.meta.url), 'utf8');
  const body = src.slice(src.indexOf('export async function main('));
  const at = (s: string) => body.indexOf(s);
  assert.ok(at('target()') < at('installRefusal(') && at('installRefusal(') < at('makeRunDir(') && at('makeRunDir(') < at('ensureImage()') && at('ensureImage()') < at("runRecorded('docker'"), 'and the run dir before docker: no run without its evidence (#119)');
});

// Board #9: the runner needs node (the tripwire, and npm/node for the
// command) and resolves it from the RUNNING process, never a guessed path.
// Measured 2026-11-05 on a host whose node is ~/.local/share/node/bin/node:
// the hardcoded `/usr/bin/node` tripwire could not start (exit 97, under 3 s),
// so the runner could not start there while node lived outside /usr.
const envOf = (a: string[]) => Object.fromEntries(a.flatMap((x, i) => (a[i - 1] === '-e' ? [x.split(/=(.*)/s).slice(0, 2)] : [])));
const mountsOf = (a: string[]) => a.flatMap((x, i) => (a[i - 1] === '-v' ? [x] : []));
const forbidden = forbiddenPaths({ home, env: {}, worktree });
// `pathNode` stands in for the node the container's PATH would pick (the
// real one reads /usr/local/bin, /usr/bin and /bin on the host running the
// test); null when PATH has none.
// `pnpm` stands in for the pnpm the host's PATH finds (board #33); null here,
// so the node rows see node alone.
const argsWith = (execPath: string, pathNode: string | null = null, pnpm: string | null = null) => dockerArgs({
  worktree, gitDirs: { common: '/local/home/u/work/repo/.git', own: '/local/home/u/work/repo/.git/worktrees/a-1' },
  uid: 1000, gid: 100, home, forbidden, command: ['pnpm', 'test'],
  node: nodeRuntime({ execPath, pathNode: () => pathNode, pnpm: () => pnpm }),
});

test('the node PATH already picks adds nothing: no mount, the same PATH, the tripwire runs that node', () => {
  const a = argsWith('/usr/bin/node', '/usr/bin/node');
  assert.deepEqual(mountsOf(a), mountsOf(args()), 'the mount list is unchanged');
  assert.equal(envOf(a).PATH, '/tmp/cargo-home/bin:/usr/local/bin:/usr/bin:/bin');
  const s = a[a.indexOf('-c') + 1];
  assert.ok(s.includes("'/usr/bin/node' -e"), 'the tripwire runs /usr/bin/node, quoted');
  assert.ok(!s.includes('/tmp/node-bin'), 'no node links are made');
  assert.deepEqual(a, args(), 'the whole argv is the default');
  const local = argsWith('/usr/local/bin/node', '/usr/local/bin/node');
  assert.ok(local[local.indexOf('-c') + 1].includes("'/usr/local/bin/node' -e"));
  assert.equal(envOf(local).PATH, '/tmp/cargo-home/bin:/usr/local/bin:/usr/bin:/bin');
});

// Reviewer, #9 @82de46b8: visible is not the same as on PATH.
test('a visible node PATH would not pick is linked first on PATH, with nothing mounted', () => {
  for (const [execPath, pathNode] of [['/usr/local/node-v26/bin/node', null], ['/usr/bin/node', '/usr/local/bin/node']] as const) {
    const a = argsWith(execPath, pathNode);
    assert.deepEqual(mountsOf(a), mountsOf(args()), `${execPath}: visible already, nothing mounted`);
    assert.equal(envOf(a).PATH, '/tmp/node-bin:/tmp/cargo-home/bin:/usr/local/bin:/usr/bin:/bin', execPath);
    const s = a[a.indexOf('-c') + 1];
    assert.ok(s.includes(`'${execPath}' /tmp/node-bin/node`), `${execPath}: \`node\` on PATH is the running node`);
    assert.ok(s.includes(`'${execPath}' -e`), 'and the tripwire runs it');
  }
});

test('the tripwire quotes the node path: a system install with a space runs', () => {
  const a = argsWith('/usr/my node/bin/node', null);
  const s = a[a.indexOf('-c') + 1];
  assert.ok(s.includes("'/usr/my node/bin/node' -e"), 'one shell word');
  const script = ['fail() { echo "[isolated] REFUSED: $1" >&2; exit 97; }', ...withTripwire('/usr/my node/bin/node')].join('\n');
  const r = spawnSync('bash', ['-n', '-c', script], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
});

/** A node install on disk, `<prefix>/bin/node`, inside a dir that also holds
 * a SECRET sibling, as ~/.local/share or ~/.ssh would (validator-2, #9 round
 * 1). npm beside it is never mounted since board #33: pnpm is the one
 * package manager. */
function install(parentName: string) {
  const t = realpathSync(mkdtempSync(join(tmpdir(), 'tmm-node-')));
  const prefix = join(t, parentName, 'x');
  mkdirSync(join(prefix, 'bin'), { recursive: true });
  writeFileSync(join(prefix, 'bin', 'node'), '');
  mkdirSync(join(prefix, 'lib', 'node_modules', 'npm', 'bin'), { recursive: true });
  writeFileSync(join(prefix, 'lib', 'node_modules', 'npm', 'package.json'), '{"name":"npm"}');
  writeFileSync(join(t, parentName, 'SECRET'), 'never mounted');
  return { t, prefix, execPath: join(prefix, 'bin', 'node') };
}

test('a node elsewhere mounts ONLY its binary, read-only, at /opt/node; npm beside it is not mounted (board #33)', () => {
  for (const parent of ['.local/share', '.ssh', '.aws', '.config/teammux', '.tmm/agents/a']) {
    const { t, prefix, execPath } = install(parent);
    const a = argsWith(execPath);
    const before = mountsOf(args());
    const added = mountsOf(a).filter((m) => !before.includes(m));
    assert.deepEqual(added, [`${prefix}/bin/node:/opt/node/bin/node:ro`], `${parent}: the binary only, never the prefix, its parent or npm`);
    assert.ok(!mountsOf(a).some((m) => [prefix, join(t, parent)].includes(m.split(':')[0])), `${parent}: the dir holding SECRET is not mounted`);
    assert.deepEqual(mountsOf(a).filter((m) => !m.endsWith(':ro')).sort(), mountsOf(args()).filter((m) => !m.endsWith(':ro')).sort(), 'nothing new is writable');
    assert.deepEqual(a.slice(0, 6), args().slice(0, 6), 'network and user unchanged');
    assert.equal(envOf(a).PATH, '/tmp/node-bin:/tmp/cargo-home/bin:/usr/local/bin:/usr/bin:/bin');
    const s = a[a.indexOf('-c') + 1];
    assert.ok(s.includes("'/opt/node/bin/node' -e"), 'the tripwire runs the mounted node, quoted');
    assert.ok(s.includes("'/opt/node/bin/node' /tmp/node-bin/node"), 'node is linked');
    assert.ok(!s.includes('/tmp/node-bin/npm') && !s.includes('/tmp/node-bin/npx'), 'npm and npx are not linked');
    assert.ok(s.indexOf('/tmp/node-bin') < s.indexOf('self-check passed'), 'the links are made in the setup, before the probes');
    assert.ok(s.indexOf('/tmp/node-bin') > s.indexOf('a host path is visible'), 'and after the host-path refusals');
    rmSync(t, { recursive: true, force: true });
  }
});

// Board #33: pnpm is the package manager. On this host it is ONE native
// binary, ~/.local/share/pnpm-app/pnpm, with `dist/` beside it (measured,
// pnpm 12.16.1). Like node's binary (#9), exactly those two are mounted
// read-only, never the directory holding them.
function pnpmInstall(parentName: string, { dist = true } = {}) {
  const t = realpathSync(mkdtempSync(join(tmpdir(), 'tmm-pnpm-')));
  const app = join(t, parentName, 'pnpm-app');
  mkdirSync(app, { recursive: true });
  writeFileSync(join(app, 'pnpm'), '');
  if (dist) mkdirSync(join(app, 'dist'));
  writeFileSync(join(t, parentName, 'SECRET'), 'never mounted');
  return { t, app, bin: join(app, 'pnpm') };
}

test('a pnpm elsewhere mounts ONLY its binary and its dist, read-only, at /opt/pnpm, and is linked on PATH (board #33)', () => {
  for (const parent of ['.local/share', '.ssh', '.config/teammux']) {
    const { t, app, bin } = pnpmInstall(parent);
    const a = argsWith('/usr/bin/node', '/usr/bin/node', bin);
    const added = mountsOf(a).filter((m) => !mountsOf(args()).includes(m));
    assert.deepEqual(added, [`${app}/pnpm:/opt/pnpm/pnpm:ro`, `${app}/dist:/opt/pnpm/dist:ro`], `${parent}: the binary and dist only`);
    assert.ok(!mountsOf(a).some((m) => [app, join(t, parent)].includes(m.split(':')[0])), `${parent}: the dir holding SECRET is not mounted`);
    assert.equal(envOf(a).PATH, '/tmp/node-bin:/tmp/cargo-home/bin:/usr/local/bin:/usr/bin:/bin', 'linked first on PATH, even when node needs no link');
    const s = a[a.indexOf('-c') + 1];
    assert.ok(s.includes("'/opt/pnpm/pnpm' /tmp/node-bin/pnpm"), 'pnpm is linked to the mounted binary');
    assert.ok(!s.includes('/tmp/node-bin/node'), 'node, already on PATH, gets no link');
    assert.ok(s.includes("'/usr/bin/node' -e"), 'the tripwire still runs node');
    rmSync(t, { recursive: true, force: true });
  }
  const { t, app, bin } = pnpmInstall('.local/share', { dist: false });
  assert.deepEqual(mountsOf(argsWith('/usr/bin/node', '/usr/bin/node', bin)).filter((m) => !mountsOf(args()).includes(m)), [`${app}/pnpm:/opt/pnpm/pnpm:ro`], 'no dist: the binary alone');
  rmSync(t, { recursive: true, force: true });
});

test('a pnpm under a system dir is linked at its own path with nothing mounted; no pnpm links nothing', () => {
  const a = argsWith('/usr/bin/node', '/usr/bin/node', '/usr/lib/pnpm/pnpm');
  assert.deepEqual(mountsOf(a), mountsOf(args()));
  assert.ok(a[a.indexOf('-c') + 1].includes("'/usr/lib/pnpm/pnpm' /tmp/node-bin/pnpm"));
  assert.deepEqual(argsWith('/usr/bin/node', '/usr/bin/node', null), args(), 'with no pnpm on the host, the default argv');
});

test('a pnpm that cannot be mounted refuses, naming the path', () => {
  for (const [bin, why] of [['/local/home/u/odd:dir/pnpm', /`:` or `,`/], ['/local/home/u/no-such-pnpm', /not a regular file/]] as const) {
    assert.throws(() => nodeRuntime({ execPath: '/usr/bin/node', pathNode: () => '/usr/bin/node', pnpm: () => bin }),
      (e: unknown) => e instanceof Refusal && why.test(e.message) && e.message.includes(bin));
  }
});

test('a node that cannot be mounted refuses, naming the path and the fix', () => {
  const refuses = (execPath: string, what: RegExp) => assert.throws(
    () => nodeRuntime({ execPath }),
    (e: unknown) => e instanceof Refusal && what.test(e.message) && e.message.includes(execPath) && /install node/.test(e.message),
  );
  refuses('/local/home/u/odd:dir/bin/node', /`:` or `,`/);
  refuses('/local/home/u/odd,dir/bin/node', /`:` or `,`/);
  refuses('/local/home/u/no-such-node', /not a regular file/);
});

test('the runner resolves node from the running process, and refuses before any docker call', () => {
  const src = readFileSync(new URL('./isolated.mjs', import.meta.url), 'utf8');
  const body = src.slice(src.indexOf('export async function main('));
  assert.ok(body.indexOf('installRefusal(') < body.indexOf('nodeRuntime(') && body.indexOf('nodeRuntime(') < body.indexOf('ensureImage()'));
  assert.match(src, /nodeRuntime\(\{ execPath: realpathSync\(process\.execPath\) \}\)/);
  assert.match(src, /pnpm = pnpmOnHost/, 'pnpm comes from the host PATH unless a test names one');
  assert.ok(!/^\s*['`]\/usr\/bin\/node -e/m.test(src), 'no hardcoded tripwire node');
});

// ── Board #119: every run writes its evidence under its own run id ──
const [ID1, ID2, ID3] = ['20261117T214401Z-00000001', '20261117T214402Z-00000002', '20261117T214403Z-00000003'];

test('a run id is the UTC second plus random hex: two runs in one second get two ids', () => {
  const now = new Date('2026-11-17T21:44:05.123Z');
  const a = newRunId({ now, bytes: Buffer.from([0xde, 0xad, 0xbe, 0xef]) });
  assert.equal(a, '20261117T214405Z-deadbeef');
  assert.notEqual(newRunId({ now }), newRunId({ now }), 'the same second, two ids');
  assert.match(newRunId(), /^\d{8}T\d{6}Z-[0-9a-f]{8}$/u);
});

test('the container is named and labelled by its run, the worktree part reduced to docker\'s characters', () => {
  assert.equal(containerName('/w/repo/worktree/builder-2-119', '20261117T214405Z-deadbeef'), 'iso-builder-2-119-20261117T214405Z-deadbeef');
  assert.equal(containerName('/w/r/my worktree+x', 'ID'), 'iso-my-worktree-x-ID');
  assert.equal(containerName('/w/r/.hidden', 'ID'), 'iso-hidden-ID', 'a name starts with a letter or digit');
  const a = dockerArgs({
    worktree, gitDirs: { common: '/local/home/u/work/repo/.git', own: '/local/home/u/work/repo/.git/worktrees/a-1' },
    uid: 1000, gid: 100, home, forbidden: [], command: ['true'],
    run: { id: 'RID', dir: `${worktree}/temp/runs/RID`, name: 'iso-a-1-RID' }, jobs: '2',
  });
  assert.deepEqual(a.slice(a.indexOf('--name'), a.indexOf('--name') + 6), ['--name', 'iso-a-1-RID', '--label', 'teammux.run=RID', '--label', `teammux.worktree=${worktree}`]);
  const env = envOf(a);
  assert.equal(env.ISOLATED_RUN_ID, 'RID');
  assert.equal(env.ISOLATED_RUN_DIR, `${worktree}/temp/runs/RID`);
  assert.equal(env.CARGO_BUILD_JOBS, '2');
});

test('cargo runs with two jobs inside the runner unless the caller says otherwise; a value that is not a count refuses', () => {
  assert.equal(cargoJobs({}), '2');
  assert.equal(cargoJobs({ CARGO_BUILD_JOBS: '6' }), '6');
  for (const bad of ['', '0', '-1', 'all', '2; rm', '1e3', '99999']) assert.throws(() => cargoJobs({ CARGO_BUILD_JOBS: bad }), Refusal, JSON.stringify(bad));
});

test('no run without its evidence: the run dir is made exclusively, an existing or unmakeable one refuses; latest is a link swapped to the newest', () => {
  const wt = realpathSync(mkdtempSync(join(tmpdir(), 'iso-runs-')));
  try {
    const one = makeRunDir(wt, ID1);
    assert.equal(one, join(wt, 'temp', 'runs', ID1));
    writeFileSync(join(one, 'output.log'), 'first run');
    assert.throws(() => makeRunDir(wt, ID1), /cannot be made.*EEXIST/su, 'an existing run dir is never reused');
    assert.equal(readlinkSync(join(wt, 'temp', 'runs', 'latest')), ID1);
    makeRunDir(wt, ID2);
    assert.equal(readlinkSync(join(wt, 'temp', 'runs', 'latest')), ID2, 'latest moves');
    assert.ok(lstatSync(join(wt, 'temp', 'runs', 'latest')).isSymbolicLink(), 'latest is a link, never a file');
    assert.equal(readFileSync(join(one, 'output.log'), 'utf8'), 'first run', 'the earlier run is untouched');
    chmodSync(join(wt, 'temp', 'runs'), 0o555);
    try { assert.throws(() => makeRunDir(wt, ID3), /cannot be made.*EACCES/su); } finally { chmodSync(join(wt, 'temp', 'runs'), 0o755); }
  } finally { rmSync(wt, { recursive: true, force: true }); }
});

test('a recorded run: the caller sees the same bytes and exit code; output.log holds both streams in arrival order; meta.json holds names, never values', async () => {
  const wt = realpathSync(mkdtempSync(join(tmpdir(), 'iso-rec-')));
  try {
    const dir = makeRunDir(wt, 'R');
    const out: Buffer[] = []; const err: Buffer[] = [];
    const sink = (to: Buffer[]) => ({ write: (b: Buffer) => { to.push(Buffer.from(b)); return true; } });
    const script = "process.stdout.write('one\\n'); setTimeout(() => { process.stderr.write('two\\n'); setTimeout(() => { process.stdout.write('three\\n'); process.exit(3); }, 30); }, 30);";
    const r = await runRecorded(process.execPath, ['-e', script], {
      dir, out: sink(out), err: sink(err),
      meta: { run: 'R', command: ['node', '-e', '…'], env: ['HOME', 'CARGO_BUILD_JOBS'] },
    });
    assert.equal(r, 3, 'the exit code is the command\'s');
    assert.equal(Buffer.concat(out).toString(), 'one\nthree\n');
    assert.equal(Buffer.concat(err).toString(), 'two\n');
    assert.equal(readFileSync(join(dir, 'output.log'), 'utf8'), 'one\ntwo\nthree\n', 'one file, in arrival order');
    const meta = JSON.parse(readFileSync(join(dir, 'meta.json'), 'utf8'));
    assert.equal(meta.finished, true);
    assert.equal(meta.exit, 3);
    assert.deepEqual(meta.env, ['HOME', 'CARGO_BUILD_JOBS'], 'names only');
    assert.ok(meta.start && meta.end);
  } finally { rmSync(wt, { recursive: true, force: true }); }
});

test('a killed run keeps its partial log, its meta says not finished, and the next run does not touch it', async () => {
  const wt = realpathSync(mkdtempSync(join(tmpdir(), 'iso-kill-')));
  try {
    const runner = `
      import { makeRunDir, runRecorded } from ${JSON.stringify(new URL('./isolated.mjs', import.meta.url).href)};
      const dir = makeRunDir(${JSON.stringify(wt)}, '20261117T000001Z-0000aaaa');
      await runRecorded(process.execPath, ['-e', "console.log('partial'); setInterval(() => {}, 1000)"], { dir, meta: { run: 'KILLED' } });`;
    const child = spawn(process.execPath, ['--input-type=module', '-e', runner], { stdio: ['ignore', 'pipe', 'inherit'] });
    await new Promise<void>((done) => child.stdout!.on('data', (b) => { if (String(b).includes('partial')) done(); }));
    process.kill(child.pid!, 'SIGKILL');
    await new Promise((done) => child.on('exit', done));
    const dir = join(wt, 'temp', 'runs', '20261117T000001Z-0000aaaa');
    assert.equal(readFileSync(join(dir, 'output.log'), 'utf8'), 'partial\n', 'the partial log stays');
    const meta = JSON.parse(readFileSync(join(dir, 'meta.json'), 'utf8'));
    assert.equal(meta.finished, false);
    assert.equal(meta.exit, undefined, 'no exit: it did not finish');
    makeRunDir(wt, '20261117T000002Z-0000bbbb');
    assert.equal(readFileSync(join(dir, 'output.log'), 'utf8'), 'partial\n', 'the next run does not touch it');
  } finally { rmSync(wt, { recursive: true, force: true }); }
});

// ── #119 round 1 (validator note 12, ruled note 13): the host-side writer replaces only what it made ──

test('F1: a temp/runs/latest that is not the runner\'s own link refuses before anything is written, and is left as it was', () => {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'iso-latest-')));
  try {
    const wt = join(root, 'worktree'), runs = join(wt, 'temp', 'runs');
    mkdirSync(runs, { recursive: true });
    writeFileSync(join(runs, 'latest'), 'FIRST-FAILURE-EVIDENCE\n');
    assert.throws(() => makeRunDir(wt, ID1), /latest is not the runner's own link/u);
    assert.equal(readFileSync(join(runs, 'latest'), 'utf8'), 'FIRST-FAILURE-EVIDENCE\n', 'the caller\'s file survives');
    assert.deepEqual(readdirSync(runs), ['latest'], 'and no run dir was made');
    rmSync(join(runs, 'latest'));
    symlinkSync('/etc', join(runs, 'latest'));
    assert.throws(() => makeRunDir(wt, ID1), /latest is not the runner's own link/u, 'a link the runner did not make');
    assert.equal(readlinkSync(join(runs, 'latest')), '/etc');
    rmSync(join(runs, 'latest'));
    symlinkSync('previous.log', join(runs, 'latest'));
    writeFileSync(join(runs, 'previous.log'), 'CALLER-LOG\n');
    assert.throws(() => makeRunDir(wt, 'R1'), /latest is not the runner's own link/u, 'a link to a sibling that is not a run id (leader note 15)');
    assert.equal(readlinkSync(join(runs, 'latest')), 'previous.log');
    assert.equal(readFileSync(join(runs, 'previous.log'), 'utf8'), 'CALLER-LOG\n');
    rmSync(join(runs, 'latest')); rmSync(join(runs, 'previous.log'));
    symlinkSync('20261117T214405Z-deadbeef', join(runs, 'latest'));
    makeRunDir(wt, '20261117T214406Z-cafebabe');
    assert.equal(readlinkSync(join(runs, 'latest')), '20261117T214406Z-cafebabe', 'its own link is swapped');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('F2: a temp or temp/runs that resolves outside the worktree refuses before any write; nothing appears outside', () => {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'iso-alias-')));
  try {
    for (const alias of ['temp', 'temp/runs']) {
      const wt = join(root, `wt-${alias.replace('/', '-')}`), other = join(root, `outside-${alias.replace('/', '-')}`);
      mkdirSync(wt); mkdirSync(other);
      if (alias === 'temp/runs') mkdirSync(join(wt, 'temp'));
      symlinkSync(other, join(wt, alias));
      assert.throws(() => makeRunDir(wt, ID1), /resolves outside the worktree/u, alias);
      assert.deepEqual(readdirSync(other), [], `${alias}: nothing written outside`);
    }
    // A worktree reached through an alias of its own is fine: the identity is the real path.
    const real = join(root, 'real-wt'); mkdirSync(real); symlinkSync(real, join(root, 'wt-alias'));
    assert.equal(makeRunDir(join(root, 'wt-alias'), 'R2'), join(real, 'temp', 'runs', 'R2'));
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('F3: a failed spawn finishes once, as a failed run with its reason in meta.json, and no EBADF escapes', () => {
  const wt = realpathSync(mkdtempSync(join(tmpdir(), 'iso-spawn-')));
  try {
    const script = `import { makeRunDir, runRecorded } from ${JSON.stringify(new URL('./isolated.mjs', import.meta.url).href)};
      const dir = makeRunDir(${JSON.stringify(wt)}, 'MISSING');
      const rc = await runRecorded('/definitely-not-a-program-119', [], { dir });
      console.log('SETTLED', rc);`;
    const r = spawnSync(process.execPath, ['--input-type=module', '-e', script], { encoding: 'utf8' });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /SETTLED 1/u);
    assert.doesNotMatch(r.stderr, /EBADF/u);
    const meta = JSON.parse(readFileSync(join(wt, 'temp', 'runs', 'MISSING', 'meta.json'), 'utf8'));
    assert.equal(meta.finished, true);
    assert.equal(meta.exit, 1);
    assert.match(meta.error, /ENOENT/u, 'the reason');
  } finally { rmSync(wt, { recursive: true, force: true }); }
});

test('F4: the env names recorded are the names the runner set, never a token of the command', () => {
  const names = Object.keys(containerEnv({ run: { id: 'R', dir: '/w/temp/runs/R', name: 'iso-w-R' }, jobs: '2' }));
  assert.deepEqual(names, ['HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'TMPDIR', 'CARGO_HOME', 'RUSTUP_HOME', 'PATH', 'LANG', 'CARGO_BUILD_JOBS', 'ISOLATED_RUN_ID', 'ISOLATED_RUN_DIR']);
  // dockerArgs sets exactly that environment; a command's own '-e' is not one of them.
  const a = dockerArgs({ worktree, gitDirs: {}, uid: 1, gid: 1, home, forbidden: [], command: ['node', '-e', 'const fs = 1'], run: { id: 'R', dir: '/w/temp/runs/R', name: 'iso-w-R' }, jobs: '2' });
  const before = a.slice(0, a.indexOf(IMAGE));
  assert.deepEqual(before.flatMap((x, i) => (before[i - 1] === '-e' ? [x.split('=')[0]] : [])), names);
  const src = readFileSync(new URL('./isolated.mjs', import.meta.url), 'utf8');
  assert.match(src, /env: Object\.keys\(containerEnv\(/u, 'meta.json takes the names from the built environment');
});
