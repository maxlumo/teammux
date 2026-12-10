import './test-git-env.mjs'; // first: no inherited GIT_ variable reaches this file's git (board #253)
import assert from 'node:assert/strict';
import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';

// Board #163: the host-capacity rule (testing.md § Host capacity) is kept by scripts/heavy-slot.
// Every row runs the real script against a PRIVATE lock directory, a fixture load file and fake
// commands, so no row can touch the host's real slots. HEAVY_SLOT_BIN runs the same rows against
// another copy of the wrapper (the red evidence against temp/ops/heavy-slot).
const BIN = resolve(process.env.HEAVY_SLOT_BIN ?? new URL('./heavy-slot', import.meta.url).pathname);
const POLL = 0.05;
/** How long a row watches for something that must NOT happen: 20 polls. */
const QUIET_MS = 1000;

type Rig = { dir: string; log: string; env: NodeJS.ProcessEnv; procs: ChildProcess[] };

function rig(): Rig {
  const dir = mkdtempSync(join(tmpdir(), 'heavy-slot-'));
  mkdirSync(join(dir, 'locks'));
  mkdirSync(join(dir, 'bin'));
  writeFileSync(join(dir, 'loadavg'), '1.00 1.00 1.00 1/100 1\n');
  // The job: says it started, holds until its release file exists, says it ended, exits CODE.
  writeFileSync(join(dir, 'bin', 'job'), `#!/bin/sh
echo "start $1" >> "$RIG/log"
while [ ! -e "$RIG/release-$1" ] && [ -e "$RIG/alive" ]; do sleep ${POLL}; done
echo "end $1" >> "$RIG/log"
exit "\${2:-0}"
`);
  chmodSync(join(dir, 'bin', 'job'), 0o755);
  writeFileSync(join(dir, 'log'), '');
  writeFileSync(join(dir, 'alive'), ''); // every fixture loop ends once this is gone (done())
  const env = {
    PATH: `${join(dir, 'bin')}:${process.env.PATH}`, RIG: dir,
    HEAVY_SLOT_DIR: join(dir, 'locks'), HEAVY_SLOT_POLL: String(POLL), HEAVY_SLOT_LOADAVG: join(dir, 'loadavg'),
  };
  return { dir, log: join(dir, 'log'), env, procs: [] };
}

function run(r: Rig, label: string, flags: string[] = [], code = 0, cmd: string[] = ['job', label, String(code)]): ChildProcess {
  const p = spawn(BIN, [...flags, '--name', label, '--', ...cmd], { env: { ...r.env, LABEL: label }, stdio: ['ignore', 'ignore', 'pipe'] });
  p.stderr!.setEncoding('utf8');
  let err = '';
  p.stderr!.on('data', (d: string) => { err += d; });
  (p as ChildProcess & { err: () => string }).err = () => err;
  r.procs.push(p);
  return p;
}
const lines = (r: Rig) => readFileSync(r.log, 'utf8').split('\n').filter(Boolean);
const started = (r: Rig, label: string) => lines(r).includes(`start ${label}`);
const release = (r: Rig, label: string) => writeFileSync(join(r.dir, `release-${label}`), '');
const exited = (p: ChildProcess) => new Promise<number | null>((ok) => p.exitCode !== null || p.signalCode !== null ? ok(p.exitCode) : p.once('exit', (c) => ok(c)));

/** Wait until `what` holds; the poll is the only clock these rows have (a lock has no event). */
async function until(what: () => boolean, why: string, ms = 10_000) {
  const end = Date.now() + ms;
  while (!what()) {
    if (Date.now() > end) throw new Error(`timed out: ${why}`);
    await new Promise((ok) => setTimeout(ok, 20));
  }
}
/** Watch for QUIET_MS that `what` stays false. */
async function never(what: () => boolean, why: string) {
  const end = Date.now() + QUIET_MS;
  while (Date.now() < end) {
    assert.equal(what(), false, why);
    await new Promise((ok) => setTimeout(ok, 20));
  }
}
/** End a row: every fixture loop polls `$RIG/alive` and ends once it is gone, so removing it
 * ends the jobs and fake clients a row left running, a killed wrapper's orphans included; the
 * row then waits for its own children, and for the orphans to let go of the test's stdio. */
async function done(r: Rig) {
  rmSync(join(r.dir, 'alive'), { force: true });
  for (const p of r.procs) if (p.exitCode === null && p.signalCode === null) p.kill('SIGKILL');
  await Promise.all(r.procs.map(exited));
  await until(() => spawnSync('pgrep', ['-f', 'docker run --name iso-']).status !== 0 && spawnSync('pgrep', ['-f', `${r.dir}/bin/job`]).status !== 0, 'the row\'s fixture processes ended');
  rmSync(r.dir, { recursive: true, force: true });
}
/** A PATH shim for `tool` that holds the caller labelled `label` at `when` until `let-<label>`
 * exists (validator-2's probe gates, #163 note 10): the real tool runs after. */
function gate(r: Rig, tool: string, label: string, when = 'true') {
  const real = spawnSync('sh', ['-c', `command -v ${tool}`], { encoding: 'utf8', env: process.env }).stdout.trim();
  writeFileSync(join(r.dir, 'bin', tool), `#!/bin/sh
if [ "\${LABEL:-}" = ${label} ] && ${when} && [ ! -e "$RIG/let-${label}" ]; then
  : > "$RIG/gated-${label}"
  while [ ! -e "$RIG/let-${label}" ] && [ -e "$RIG/alive" ]; do ${spawnSync('sh', ['-c', 'command -v sleep'], { encoding: 'utf8' }).stdout.trim()} ${POLL}; done
fi
exec ${real} "$@"
`);
  chmodSync(join(r.dir, 'bin', tool), 0o755);
}
const gated = (r: Rig, label: string) => existsSync(join(r.dir, `gated-${label}`));
const open = (r: Rig, label: string) => writeFileSync(join(r.dir, `let-${label}`), '');
const status = (r: Rig) => spawnSync(BIN, ['--status'], { env: r.env, encoding: 'utf8' }).stdout;

test('R1: two holders run, a third waits until one ends', async () => {
  const r = rig();
  try {
    run(r, 'a'); run(r, 'b');
    await until(() => started(r, 'a') && started(r, 'b'), 'a and b start');
    run(r, 'c');
    await never(() => started(r, 'c'), 'a third run waits while two hold the slots');
    release(r, 'a');
    await until(() => started(r, 'c'), 'c starts when a ends');
  } finally { await done(r); }
});

test('R2: node suites run one at a time, and a waiting node suite holds no slot', async () => {
  const r = rig();
  try {
    run(r, 'n1', ['--node']);
    await until(() => started(r, 'n1'), 'n1 starts');
    run(r, 'n2', ['--node']);
    await never(() => started(r, 'n2'), 'n2 waits for the node lock');
    run(r, 'o');
    await until(() => started(r, 'o'), 'the second slot is still free for an ordinary run');
    release(r, 'o');
    release(r, 'n1');
    await until(() => started(r, 'n2'), 'n2 starts after n1');
  } finally { await done(r); }
});

// The priority rule in both directions (leader ruling 1 on #163): with A waiting and one slot
// free, the first ordinary start runs and the second waits; when the running ordinaries end, A
// gets both before the queued one; A waits at most for the runs already going plus one.
test('R3/R4: a waiting alone caller holds nothing, lets ONE ordinary run use the free slot, and goes before the rest', async () => {
  const r = rig();
  try {
    run(r, 'r1');
    await until(() => started(r, 'r1'), 'r1 starts');
    run(r, 'A', ['--alone']);
    await until(() => existsSync(join(r.env.HEAVY_SLOT_DIR!, 'alone.holder')), 'A is waiting');
    assert.match(status(r), /^slot-2: free$/mu, 'a waiting alone caller holds no slot');
    run(r, 'o1');
    await until(() => started(r, 'o1'), 'the first ordinary start uses the free slot');
    run(r, 'o2');
    await never(() => started(r, 'o2') || started(r, 'A'), 'the second ordinary waits; A waits for both');
    release(r, 'r1');
    await never(() => started(r, 'o2') || started(r, 'A'), 'r1 ended: slot 1 is free, but o2 has no overtake left and A needs both');
    release(r, 'o1');
    await until(() => started(r, 'A'), 'A runs the moment both are free');
    await never(() => started(r, 'o2'), 'o2 waits behind the alone window');
    release(r, 'A');
    await until(() => started(r, 'o2'), 'o2 runs after A');
    assert.deepEqual(lines(r).filter((l) => l.startsWith('start')), ['start r1', 'start o1', 'start A', 'start o2']);
  } finally { await done(r); }
});

test('R5: two alone callers run one after the other and never deadlock', async () => {
  const r = rig();
  try {
    run(r, 'A1', ['--alone']); run(r, 'A2', ['--alone']);
    await until(() => started(r, 'A1') || started(r, 'A2'), 'one alone window starts');
    const [first, second] = started(r, 'A1') ? ['A1', 'A2'] : ['A2', 'A1'];
    await never(() => started(r, second), 'the other waits');
    release(r, first);
    await until(() => started(r, second), 'then the other runs');
  } finally { await done(r); }
});

test('R7: the command\'s exit code is the wrapper\'s', async () => {
  const r = rig();
  try {
    for (const code of [0, 3, 130]) {
      release(r, `x${code}`);
      assert.equal(await exited(run(r, `x${code}`, [], code)), code);
    }
  } finally { await done(r); }
});

test('R7: a killed wrapper\'s command keeps its slot until it ends', async () => {
  const r = rig();
  try {
    const w = run(r, 'k');
    await until(() => started(r, 'k'), 'k starts');
    w.kill('SIGKILL');
    await exited(w);
    run(r, 'y'); run(r, 'z');
    await until(() => started(r, 'y') || started(r, 'z'), 'one of y and z takes the other slot');
    await never(() => started(r, 'y') && started(r, 'z'), 'the killed wrapper\'s job still holds its slot');
    release(r, 'k');
    await until(() => started(r, 'y') && started(r, 'z'), 'the slot frees when k\'s job ends');
  } finally { await done(r); }
});

test('R8: a timed run waits for the load, a --build does not, and the wait is bounded', async () => {
  const r = rig();
  try {
    writeFileSync(join(r.dir, 'loadavg'), '30.00 30.00 30.00 1/100 1\n');
    run(r, 'timed');
    run(r, 'build', ['--build']);
    await until(() => started(r, 'build'), 'a build does not wait for the load');
    await never(() => started(r, 'timed'), 'a timed run waits while the load is above 24');
    writeFileSync(join(r.dir, 'loadavg'), '2.00 2.00 2.00 1/100 1\n');
    await until(() => started(r, 'timed'), 'the timed run starts when the load falls');
    release(r, 'timed'); release(r, 'build');
    writeFileSync(join(r.dir, 'loadavg'), '30.00 30.00 30.00 1/100 1\n');
    const capped = run(r, 'capped');
    r.env.HEAVY_SLOT_LOAD_WAIT_MAX = '0.2';
    const bounded = run(r, 'bounded');
    await until(() => started(r, 'bounded'), 'a capped wait runs anyway');
    release(r, 'bounded');
    await exited(bounded);
    assert.match((bounded as ChildProcess & { err: () => string }).err(), /the load is still 30\.00 after 0\.2s: running anyway/u);
    capped.kill('SIGKILL');
  } finally { await done(r); }
});

test('--status lists a runner container no slot holder covers, and not one that is covered', async () => {
  const r = rig();
  try {
    writeFileSync(join(r.dir, 'bin', 'docker'), '#!/bin/sh\n[ "$1" = ps ] && printf "iso-covered-1\\niso-bare-2\\nunrelated\\n"\n');
    chmodSync(join(r.dir, 'bin', 'docker'), 0o755);
    // Stand-ins for the runner's `docker run --name <container>` client processes.
    const client = (name: string) => `sh -c 'while [ ! -e "$RIG/release-x" ] && [ -e "$RIG/alive" ]; do sleep ${POLL}; done; :' docker run --name ${name}`;
    const covered = spawn(BIN, ['--name', 'cov', '--', 'sh', '-c', client('iso-covered-1')], { env: r.env, stdio: 'ignore' }); // wrapper → sh → the client
    const bare = spawn('sh', ['-c', client('iso-bare-2')], { env: r.env, stdio: 'ignore' });
    r.procs.push(covered, bare);
    await until(() => /slot-1: HELD/u.test(status(r)) && spawnSync('pgrep', ['-f', 'iso-bare-2']).status === 0, 'both clients run');
    const s = status(r);
    assert.match(s, /^runner containers without a slot:\n {2}iso-bare-2$/mu, s);
    assert.doesNotMatch(s.slice(s.indexOf('runner containers')), /iso-covered-1|unrelated/u, s);
    writeFileSync(join(r.dir, 'bin', 'docker'), '#!/bin/sh\nexit 1\n');
    assert.match(status(r), /^runner containers: docker not readable$/mu);
  } finally { await done(r); }
});

// Reviewer P2-b on 50783861: a run on any lock directory but the repository's says so on the
// line that becomes evidence, and in --status; on the repository's own, neither says anything.
test('a lock directory other than the repository\'s is named in the start line and --status', async () => {
  const r = rig();
  try {
    const x = run(r, 'w');
    release(r, 'w');
    assert.equal(await exited(x), 0);
    const dir = r.env.HEAVY_SLOT_DIR!;
    assert.match((x as ChildProcess & { err: () => string }).err(), new RegExp(`slot 1 for: w .*\\(locks: ${dir}, HEAVY_SLOT_DIR, not the repository's\\)$`, 'mu'));
    assert.match(status(r), new RegExp(`^locks: ${dir} \\(HEAVY_SLOT_DIR, not the repository's\\)$`, 'mu'));
    const repo = join(r.dir, 'repo');
    mkdirSync(repo);
    spawnSync('git', ['init', '-q', repo]);
    const own = { ...r.env, HEAVY_SLOT_DIR: '' };
    release(r, 'v');
    const v = spawnSync(BIN, ['--name', 'v', '--', 'job', 'v'], { env: own, cwd: repo, encoding: 'utf8' });
    assert.equal(v.status, 0, v.stderr);
    assert.match(v.stderr, /slot 1 for: v .*load [\d. ]+$/mu, 'the repository\'s own directory adds nothing');
    assert.ok(existsSync(join(repo, '.git', 'heavy-slot', 'slot-1.lock')), 'the default is <git-common-dir>/heavy-slot');
    assert.doesNotMatch(spawnSync(BIN, ['--status'], { env: own, cwd: repo, encoding: 'utf8' }).stdout, /^locks:/mu);
  } finally { await done(r); }
});

// Validator-2's three probe sequences on 50783861 (#163 note 10), replayed as rows.

test('an --alone --node caller never waits on a node suite that its own alone lock bars', async () => {
  const r = rig();
  try {
    gate(r, 'flock', 'N', '[ "$*" = 3 ]'); // N holds the node lock and stops before its first slot decision
    run(r, 'N', ['--node']);
    await until(() => gated(r, 'N'), 'N holds node.lock, before its slot decision');
    const a = run(r, 'A', ['--alone', '--node']);
    await until(() => (a as ChildProcess & { err: () => string }).err().includes('waiting for the node-suite lock'), 'A waits for the node lock');
    run(r, 'O');
    await until(() => started(r, 'O'), 'an ordinary run starts');
    release(r, 'O');
    open(r, 'N');
    await until(() => started(r, 'N'), 'N decides and runs: nothing bars it');
    release(r, 'N');
    await until(() => started(r, 'A'), 'then A, with node, alone and both slots');
  } finally { await done(r); }
});

test('an unobtainable queue.lock stops the wrapper before anything runs', async () => {
  const r = rig();
  try {
    mkdirSync(join(r.env.HEAVY_SLOT_DIR!, 'queue.lock'));
    const w = run(r, 'W');
    release(r, 'W');
    assert.equal(await exited(w), 97);
    assert.equal(started(r, 'W'), false, 'no command ran without the mutex');
    assert.match((w as ChildProcess & { err: () => string }).err(), /cannot open .*queue\.lock: nothing was started/u);
    assert.match(status(r), /^slot-1: free\nslot-2: free$/mu, 'no slot was taken');
  } finally { await done(r); }
});

test('with an alone caller waiting and BOTH slots free, an ordinary start does not take one', async () => {
  const r = rig();
  try {
    run(r, 'r1');
    await until(() => started(r, 'r1'), 'r1 starts');
    gate(r, 'sleep', 'A'); // A stops between two polls, holding neither slot
    run(r, 'A', ['--alone']);
    await until(() => gated(r, 'A'), 'A has registered and waits between polls');
    release(r, 'r1');
    await until(() => /^slot-1: free\nslot-2: free$/mu.test(status(r)), 'both slots are free');
    const o = run(r, 'o');
    await until(() => (o as ChildProcess & { err: () => string }).err().includes('an alone window waits and goes first'), 'o has made its first decision');
    assert.equal(started(r, 'o'), false, 'the overtake is only for a slot that would idle');
    open(r, 'A');
    await until(() => started(r, 'A'), 'A takes both at its next poll');
    await never(() => started(r, 'o'), 'o waits behind the alone window');
    release(r, 'A');
    await until(() => started(r, 'o'), 'o runs after A');
  } finally { await done(r); }
});

test('--status counts a killed wrapper\'s command as holding its slots (the kernel holds them)', async () => {
  const r = rig();
  try {
    writeFileSync(join(r.dir, 'bin', 'docker'), '#!/bin/sh\n[ "$1" = ps ] && printf "iso-kid-1\\n"\n');
    chmodSync(join(r.dir, 'bin', 'docker'), 0o755);
    const w = run(r, 'kid', ['--alone'], 0, ['sh', '-c', 'echo "start kid" >> "$RIG/log"; while [ ! -e "$RIG/release-kid" ] && [ -e "$RIG/alive" ]; do sleep 0.05; done; :', 'docker', 'run', '--name', 'iso-kid-1']);
    await until(() => started(r, 'kid'), 'the client runs under the wrapper');
    assert.match(status(r), /^runner containers without a slot: none$/mu);
    w.kill('SIGKILL');
    await exited(w);
    const s = status(r);
    assert.match(s, /^slot-1: HELD .*\nslot-2: HELD /mu, s);
    assert.match(s, /^runner containers without a slot: none$/mu, s);
  } finally { await done(r); }
});

// Validator-2's two probe sequences on 74b2d7d9 (#163 note 20), replayed as rows.

test('an ordinary whose slot frees the other one mid-decision gives it back to the waiting alone caller', async () => {
  const r = rig();
  try {
    run(r, 'r1');
    await until(() => started(r, 'r1'), 'r1 holds slot 1');
    run(r, 'A', ['--alone']);
    await until(() => existsSync(join(r.env.HEAVY_SLOT_DIR!, 'alone.holder')), 'A waits');
    gate(r, 'flock', 'O', '[ "$*" = "-n 9" ]'); // O has decided "one free" and stops just before its flock
    run(r, 'O');
    await until(() => gated(r, 'O'), 'O is between its check and its flock');
    release(r, 'r1');
    await until(() => lines(r).includes('end r1'), 'r1 leaves (no queue.lock needed)');
    open(r, 'O');
    await until(() => started(r, 'A'), 'A takes both slots');
    await never(() => started(r, 'O'), 'O gave the slot back and waits behind A');
    release(r, 'A');
    await until(() => started(r, 'O'), 'O runs after A');
    assert.deepEqual(lines(r).filter((l) => l.startsWith('start')), ['start r1', 'start A', 'start O']);
  } finally { await done(r); }
});

test('--status: a client with a slot file merely OPEN holds no slot; one with no readable client is attribution unavailable', async () => {
  const r = rig();
  try {
    writeFileSync(join(r.dir, 'bin', 'docker'), '#!/bin/sh\n[ "$1" = ps ] && printf "iso-open-only-1\\niso-ghost-1\\n"\n');
    chmodSync(join(r.dir, 'bin', 'docker'), 0o755);
    const lock = join(r.env.HEAVY_SLOT_DIR!, 'slot-1.lock');
    const client = spawn('sh', ['-c', `exec 9>"${lock}"; echo "start open" >> "$RIG/log"; while [ -e "$RIG/alive" ]; do sleep ${POLL}; done; :`, 'docker', 'run', '--name', 'iso-open-only-1'], { env: r.env, stdio: 'ignore' });
    r.procs.push(client);
    await until(() => started(r, 'open'), 'the client has slot-1.lock open, no flock');
    const s = status(r);
    assert.match(s, /^slot-1: free$/mu, s);
    assert.match(s, /^runner containers without a slot:\n {2}iso-open-only-1$/mu, s);
    assert.match(s, /^runner container iso-ghost-1: attribution unavailable/mu, s);
  } finally { await done(r); }
});

// Validator-2 on 8ae838e0 (#163 note 27): A published its window while O1 was inside its slot
// decision, then reset the budget O1 had just counted, so two ordinaries passed. Publishing now
// happens under queue.lock: A appears only between decisions, and the runs going at that moment
// plus ONE start before it.
test('an alone window is published between slot decisions, never inside one', async () => {
  const r = rig();
  try {
    run(r, 'r1');
    await until(() => started(r, 'r1'), 'r1 holds slot 1');
    gate(r, 'flock', 'O1', '[ "$*" = "-n 9" ]');
    run(r, 'O1');
    await until(() => gated(r, 'O1'), 'O1 is inside its slot decision');
    run(r, 'A', ['--alone']);
    await never(() => existsSync(join(r.env.HEAVY_SLOT_DIR!, 'alone.holder')), 'A cannot publish while O1 decides');
    open(r, 'O1');
    await until(() => started(r, 'O1'), 'O1 takes slot 2: no alone window existed at its decision');
    await until(() => existsSync(join(r.env.HEAVY_SLOT_DIR!, 'alone.holder')), 'A publishes after O1\'s decision');
    release(r, 'r1');
    run(r, 'O2');
    await until(() => started(r, 'O2'), 'O2 is the one overtake: r1 and O1 were going when A published');
    run(r, 'O3');
    await never(() => started(r, 'O3') || started(r, 'A'), 'O3 waits behind A; A waits for O1 and O2');
    release(r, 'O1'); release(r, 'O2');
    await until(() => started(r, 'A'), 'A runs next');
    await never(() => started(r, 'O3'), 'O3 still behind A');
    release(r, 'A');
    await until(() => started(r, 'O3'), 'O3 after A');
    assert.deepEqual(lines(r).filter((l) => l.startsWith('start')), ['start r1', 'start O1', 'start O2', 'start A', 'start O3']);
  } finally { await done(r); }
});

// Validator-2's schedule (#163 note 30): the same registration, but O2 decides only after r1 and
// O1 have both released: A, already registered, takes both first.
test('a registered alone window goes before an ordinary that decides after the slots it waited for are free', async () => {
  const r = rig();
  try {
    run(r, 'r1');
    await until(() => started(r, 'r1'), 'r1 holds slot 1');
    gate(r, 'flock', 'O1', '[ "$*" = "-n 9" ]');
    run(r, 'O1');
    await until(() => gated(r, 'O1'), 'O1 is inside its slot decision');
    run(r, 'A', ['--alone']);
    await never(() => existsSync(join(r.env.HEAVY_SLOT_DIR!, 'alone.holder')), 'A cannot register while O1 holds queue.lock');
    open(r, 'O1');
    await until(() => started(r, 'O1') && existsSync(join(r.env.HEAVY_SLOT_DIR!, 'alone.holder')), 'O1 runs, then A registers');
    release(r, 'r1'); release(r, 'O1');
    await until(() => lines(r).includes('end r1') && lines(r).includes('end O1'), 'both have released');
    run(r, 'O2');
    await until(() => started(r, 'A'), 'A takes both');
    await never(() => started(r, 'O2'), 'O2 waits behind A');
    release(r, 'A');
    await until(() => started(r, 'O2'), 'O2 after A');
    assert.deepEqual(lines(r).filter((l) => l.startsWith('start')), ['start r1', 'start O1', 'start A', 'start O2']);
  } finally { await done(r); }
});
