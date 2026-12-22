// Board #281 (delivery C, step 1, a move): the live rig's rows of #281 (the image the run uses, the tree it was
// built from, the pins, the pane read and its printed line, pi-start's readers, codex-limit's turns), moved out of
// live-docker.test.ts whole and in order. The runner's table row (284-1 (2)) stays there.
import './test-preload.mjs'; // first: no inherited GIT_ variable reaches this file's git (board #253)
import assert from 'node:assert/strict';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { spawn as spawnChild, spawnSync } from 'node:child_process';
import { TREE_STATUS, commitWord, imageOf, treeWord } from './live-docker.mjs';
import { liveRunArgs, lineFilter, prefixOf, scriptsOf, sharedState, vocabulary } from './live-docker.mjs';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
// The runner's filter over the given chunks, for one check's prefix and vocabulary (live-docker.test.ts's run, its
// defaults dropped: every row here names both).
const run = (chunks: string[], prefix: string[], vocab: ReturnType<typeof vocabulary>, state = sharedState()) => {
  const out: string[] = [];
  const f = lineFilter({ prefix, vocab, emit: (t: string) => out.push(t), state });
  for (const c of chunks) f.push(c);
  f.end();
  return { text: out.join(''), counts: f.counts };
};

// ---- Board #281 (ruling 281-1, delivery B): the image the run uses, the tree it was built from, the pins. ----

// 281-1 (b): the tree's word, decided positively, by the runner's own command on real scratch repositories.
test('281-1 (b) the tree the build reads is clean, dirty or could not be read: never an empty read as clean', () => {
  const root = mkdtempSync(join(tmpdir(), 'tree281-'));
  try {
    const repo = join(root, 'repo');
    mkdirSync(join(repo, 'public'), { recursive: true });
    const g = (...a: string[]) => spawnSync('git', a, { cwd: repo, encoding: 'utf8' });
    assert.equal(g('init', '-q').status, 0);
    writeFileSync(join(repo, 'public', 'kept.txt'), 'x\n');
    g('add', '.'); assert.equal(g('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-qm', 'one').status, 0);
    assert.equal(treeWord(g(...TREE_STATUS)), 'clean', 'a clean scratch repository');
    writeFileSync(join(repo, 'public', 'example.txt'), 'untracked\n');
    assert.equal(treeWord(g(...TREE_STATUS)), 'dirty', 'an untracked file under a copied directory');
    g('config', 'status.showUntrackedFiles', 'no');
    assert.equal(treeWord(g(...TREE_STATUS)), 'dirty', 'the mode on the command wins over the config');
    assert.equal(treeWord(g('status', '--porcelain')), 'clean', 'the control: without it the config hides the file');
    const outside = join(root, 'not-a-repo'); mkdirSync(outside);
    const none = spawnSync('git', TREE_STATUS, { cwd: outside, encoding: 'utf8', env: { ...process.env, GIT_CEILING_DIRECTORIES: root } });
    assert.notEqual(none.status, 0); assert.equal(none.stdout, '', 'a git that answers non-zero with no output');
    assert.equal(treeWord(none), 'the tree\'s state could not be read');
    assert.equal(treeWord(spawnSync(join(root, 'no-git-here'), TREE_STATUS, { encoding: 'utf8' })), 'the tree\'s state could not be read', 'a git that could not be started');
    assert.equal(commitWord({ SOURCE_TIME: 't' }), 'the commit could not be read');
    assert.equal(commitWord({ SOURCE_COMMIT: 'abcdef12' }), 'commit abcdef12');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

// 281-1 (3): the run's image IS the string the build's id file held, made here at run time (no 64-hex literal).
test('281-1 (3) the run uses the image id the build wrote, its form checked first', () => {
  const id = `sha256:${randomBytes(32).toString('hex')}`;
  assert.equal(imageOf(id), id);
  const { args } = liveRunArgs({ image: imageOf(id), env: { UST_API_KEY: 'x' }, check: 'smoke' });
  const at = args.indexOf(id);
  assert.ok(at > 0 && args.indexOf(id, at + 1) < 0, 'the id is the one image argument');
  assert.equal(args.at(-1), 'smoke', 'the check is the last argument');
  for (const bad of ['', `${id}\n`, ` ${id}`, id.slice(0, -1), id.toUpperCase(), id.replace('sha256', 'sha512'), `tmm-live:${id.slice(7, 15)}`]) assert.equal(imageOf(bad), null, JSON.stringify(bad.slice(0, 12)));
  const src = readFileSync(join(repoRoot, 'scripts/live-docker.mjs'), 'utf8');
  assert.doesNotMatch(src, /tmm-live:local/u, 'no shared tag runs');
  assert.match(src, /'--iidfile', join\(ids, 'id'\), '\.'\]/u, 'the build writes the id into the runner\'s own directory, and tags nothing (281-2 (5))');
  assert.doesNotMatch(src, /'-t',/u, 'no tag: an old image is dangling, and a plain prune removes it');
  const read = src.indexOf('imageOf(readFileSync'); const branch = src.indexOf('if (code === 0) {', read);
  assert.ok(read > 0 && branch > read && src.indexOf('liveRunArgs({ image, env: process.env, need:') > branch, 'the run\'s arguments are built only once the id was read');
  assert.match(src, /image = imageOf\(readFileSync\(join\(ids, 'id'\), 'utf8'\)\)[^\n]*finally \{ rmSync\(ids, \{ recursive: true, force: true \}\); \}/u, 'read once, removed on every road');
});

// 281-1 (2): pi's and omp's versions are declared ONCE in the Dockerfile, used by the install line, exported to the
// image; no script holds a version of either.
test('281-1 (2) the pins: one build argument each, the install line uses it, the image exports it', () => {
  const docker = readFileSync(join(repoRoot, 'docker/validator/Dockerfile'), 'utf8');
  const live = docker.slice(docker.indexOf('FROM node:22-trixie-slim AS live'));
  for (const [arg, pkg, env] of [['PI_VERSION', '@earendil-works/pi-coding-agent', 'TMM_LIVE_PI_VERSION'], ['OMP_VERSION', '@oh-my-pi/pi-coding-agent', 'TMM_LIVE_OMP_VERSION']]) {
    assert.equal((live.match(new RegExp(`^ARG ${arg}=[0-9][0-9A-Za-z.-]*$`, 'gmu')) ?? []).length, 1, `${arg} declared once`);
    assert.ok(live.includes(` ${pkg}@\${${arg}} `), `the install line uses ${arg}`);
    assert.equal((live.match(new RegExp(`${pkg}@`, 'gu')) ?? []).length, 1, `${pkg} installed once`);
    assert.match(live, new RegExp(`^ENV [^#]*\\b${env}=\\$${arg}\\b`, 'msu'), `${env} exported`);
  }
  for (const f of scriptsOf('smoke')) assert.doesNotMatch(readFileSync(join(repoRoot, f), 'utf8'), /pi-coding-agent@|npm install/u, `${f} installs no CLI`);
});

// THE VERSION READ (281-1 (4); rulings 281-2 (1), (8), 281-3, 281-4 with notes 97, 98) on REAL private processes and
// inert packages, through pane_answer's own program ('--pids' gives it the processes a pane's foreground group would):
// who is the CLI (the image's interpreter by its resolved path; the script position's three classes; pi's title and
// its own '_'), whose package (the nearest named manifest, parsed, a regular file only), and the one closed answer.
test('281-4 the version is read only from the CLI\'s own process and package, as one closed answer', async () => {
  const text = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const fn = (name: string) => { const at = text.indexOf(`\n${name}() {`); assert.ok(at >= 0, name); return text.slice(at + 1, text.indexOf('\n}\n', at) + 2); };
  const defs = ['pane_answer', 'pane_note'].map(fn).join('\n');
  const root = mkdtempSync(join(tmpdir(), 'ver281-'));
  const kids: ReturnType<typeof spawnChild>[] = [];
  const PATH = `${dirname(process.execPath)}:${process.env.PATH ?? ''}`;
  try {
    const PI = '@earendil-works/pi-coding-agent';
    // A package directory (under node_modules) holding dist/cli.js, with a manifest of the given text.
    // The stand-ins' script says it runs (281-5: a fact, not a clock): with RAN set it writes that file once loaded.
    const STAND = 'if (process.env.RAN) require("fs").writeFileSync(process.env.RAN, "");\nsetInterval(() => {}, 1000);\n';
    const pkgAt = (dir: string, manifest: string, script = STAND) => {
      mkdirSync(join(dir, 'dist'), { recursive: true }); writeFileSync(join(dir, 'package.json'), manifest); writeFileSync(join(dir, 'dist', 'cli.js'), script); return join(dir, 'dist', 'cli.js');
    };
    const piPkg = (where: string, version: string) => pkgAt(join(root, where, 'node_modules', '@earendil-works', 'pi-coding-agent'), JSON.stringify({ name: PI, version }));
    const cli = piPkg('a', '9.8.7');
    const start = (cmd: string, args: string[], opts: { env?: Record<string, string>; cwd?: string; stdin?: boolean } = {}) => {
      const k = spawnChild(cmd, args, { cwd: opts.cwd, stdio: [opts.stdin ? 'pipe' : 'ignore', 'ignore', 'ignore'], env: { PATH, ...(opts.env ?? {}) } }); kids.push(k); return k.pid as number;
    };
    const node = (args: string[], opts = {}) => start(process.execPath, args, opts);
    const answer = (pids: number[], pin = '9.8.7', backend = 'pi') => spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_answer ${backend} ${pin} --pids ${pids.join(' ')}`], { encoding: 'utf8', timeout: 20_000, env: { PATH } });
    const word = (pids: number[], pin?: string) => { const r = answer(pids, pin); assert.equal(r.status, 0, r.stderr); return r.stdout; };
    // The titled stand-ins are read only once the kernel shows their title (a fact, polled with a deadline).
    const titledJs = join(root, 'titled.js'); writeFileSync(titledJs, 'process.title = "pi"; setInterval(() => {}, 1000);\n');
    const shown = (pid: number) => { try { const v = readFileSync(`/proc/${pid}/cmdline`, 'latin1').split('\0'); return v[0] === 'pi' && v.slice(1).every((x) => x === ''); } catch { return false; } };
    const titled = async (env: Record<string, string>) => {
      const pid = node([titledJs], { env });
      for (const end = Date.now() + 10_000; !shown(pid) && Date.now() < end;) await new Promise((r) => setTimeout(r, 50));
      assert.ok(shown(pid), 'each titled stand-in shows exactly the title before it is read');
      return pid;
    };
    const other = join(root, 'other.js'); writeFileSync(other, 'setInterval(() => {}, 1000);\n');
    const sleeper = join(root, 'sleeper.sh'); writeFileSync(sleeper, 'sleep 30\n');
    // An ELF of another content under the name node (a copy of bash), running a pi package's script, which bash runs.
    mkdirSync(join(root, 'fake')); copyFileSync(spawnSync('bash', ['-c', 'command -v bash'], { encoding: 'utf8' }).stdout.trim(), join(root, 'fake', 'node')); chmodSync(join(root, 'fake', 'node'), 0o755);
    const bashScript = pkgAt(join(root, 'b', 'node_modules', '@earendil-works', 'pi-coding-agent'), JSON.stringify({ name: PI, version: '9.8.7' }), 'sleep 30\n');
    const elsewhere = join(root, 'elsewhere'); mkdirSync(join(elsewhere, 'dist'), { recursive: true }); writeFileSync(join(elsewhere, 'dist', 'cli.js'), 'setInterval(() => {}, 1000);\n');
    const pkgDir = dirname(dirname(cli));
    const CELLS: [string, () => number | Promise<number>, string][] = [
      ['the real CLI shape: the image\'s node running the package\'s absolute script', () => node([cli]), 'pin ["9.8.7"]'],
      ['bash with the package\'s path as a later argument', () => start('bash', ['-c', 'sleep 30', 'x', cli]), 'none []'],
      ['bash running another script, the package\'s path as its third argument (validator-2)', () => start('bash', [sleeper, cli]), 'none []'],
      ['node running a script in no package, the package\'s path after it', () => node([other, cli]), 'none []'],
      ['another program under the name node, pi\'s script as its second word (281-4 (7))', () => start(join(root, 'fake', 'node'), [bashScript]), 'none []'],
      ['node titled as pi, its own underscore the package\'s absolute script', () => titled({ _: cli }), 'pin ["9.8.7"]'],
      ['node titled as pi, its own underscore the interpreter, as a shell would set it', () => titled({ _: process.execPath }), 'none []'],
      ['node titled as pi, its own underscore RELATIVE (281-4 (5))', () => titled({ _: 'dist/cli.js' }), 'relative []'],
      ['node with an option in the script position, its underscore in the package (281-4 (6))', () => node(['-e', 'setInterval(() => {}, 1000)'], { env: { _: cli } }), 'none []'],
      ['node with no argument at all, its underscore in the package', () => node([], { env: { _: cli }, stdin: true }), 'none []'],
      ['a bare relative script, run in another directory (validator-2, note 91)', () => node(['dist/cli.js'], { cwd: elsewhere }), 'relative []'],
      ['a ./ relative script run inside pi\'s package', () => node(['./dist/cli.js'], { cwd: pkgDir }), 'relative []'],
      ['a bare relative entry run inside pi\'s package', () => node(['dist/cli.js'], { cwd: pkgDir }), 'relative []'],
    ];
    for (const [label, make, want] of CELLS) { const pid = await make(); assert.equal(word([pid]), `${want}\n`, label); }
    // Whose package: each a real node process running a script under the arranged manifests.
    // node itself reads the manifests of the script it starts, so each process starts under a GOOD manifest and the
    // arrangement under test is made once it runs (its /proc entry is there): what the read meets is the arrangement.
    let ranN = 0;
    const loaded = async (script: string) => {
      const ran = join(root, `ran-${ranN++}`); const pid = node([script], { env: { RAN: ran } });
      for (const end = Date.now() + 10_000; !existsSync(ran) && Date.now() < end;) await new Promise((r) => setTimeout(r, 50));
      assert.ok(existsSync(ran), 'the stand-in says it runs (its manifests read)');
      return pid;
    };
    const at = async (dir: string, manifest: string, between?: (distDir: string) => void) => {
      const s = pkgAt(dir, JSON.stringify({ name: PI, version: '9.8.7' })); const pid = await loaded(s);
      writeFileSync(join(dir, 'package.json'), manifest); if (between) between(dirname(s));
      return word([pid]);
    };
    const g = (tag: string) => join(root, `g-${tag}`, 'node_modules', '@earendil-works', 'pi-coding-agent');
    const good = JSON.stringify({ name: PI, version: '9.8.7' });
    assert.equal(await at(join(pkgDir, 'node_modules', 'helper'), '{"name": "helper", "version": "1.0.0"}'), 'none []\n', 'a package nested inside pi\'s is its own');
    assert.equal(await at(join(pkgDir, 'node_modules', '@x', 'y'), '{"name": "@x/y", "version": "1.0.0"}'), 'none []\n', 'a scoped nested package is its own');
    assert.equal(await at(join(root, 'c', 'node_modules', 'other'), JSON.stringify({ name: 'other', version: '1.0.0', helper: { name: PI } })), 'none []\n', 'pi\'s name only in a nested field');
    assert.equal(await at(g('misnamed'), JSON.stringify({ name: 'other', helper: { name: PI }, version: '9.8.7' })), 'none []\n', 'pi\'s directory whose manifest names another');
    for (const [tag, json] of [['unparsable', '{"name": '], ['noversion', JSON.stringify({ name: PI })], ['numversion', JSON.stringify({ name: PI, version: 1 })], ['list', '[]'], ['null', 'null'], ['namenull', '{"name": null}'], ['name7', '{"name": 7}']]) {
      assert.equal(await at(g(tag), json), 'unreadable []\n', tag);
    }
    const put = (json: string) => (d: string) => writeFileSync(join(d, 'package.json'), json);
    assert.equal(await at(g('marker'), good, put('{"type": "module"}')), 'pin ["9.8.7"]\n', 'a nameless marker between is walked past');
    assert.equal(await at(g('inner'), good, put('{"name": "inner", "version": "1.0.0"}')), 'none []\n', 'a named other package between stops the walk');
    assert.equal(await at(g('badmarker'), good, put('{"type": ')), 'unreadable []\n', 'an unparsable file between');
    assert.equal(await at(g('dangling'), good, (d) => symlinkSync(join(root, 'no-such-file'), join(d, 'package.json'))), 'unreadable []\n', 'a link to nothing between');
    assert.equal(await at(g('selflink'), good, (d) => symlinkSync(join(d, 'package.json'), join(d, 'package.json'))), 'unreadable []\n', 'a link to itself between (ELOOP)');
    assert.equal(await at(g('dir'), good, (d) => mkdirSync(join(d, 'package.json'))), 'unreadable []\n', 'a directory named package.json');
    // A FIFO, and a link to one, are never opened: the read RETURNS (the spawn's 20 s deadline fails the row by name).
    assert.equal(await at(g('fifo'), good, (d) => assert.equal(spawnSync('mkfifo', [join(d, 'package.json')]).status, 0)), 'unreadable []\n', 'a FIFO named package.json');
    assert.equal(await at(g('fifolink'), good, (d) => { assert.equal(spawnSync('mkfifo', [join(root, 'a-fifo')]).status, 0); symlinkSync(join(root, 'a-fifo'), join(d, 'package.json')); }), 'unreadable []\n', 'a link to a FIFO');
    // A script removed after its start (281-4 (8)).
    const gone = piPkg('gone', '9.8.7'); const goneCopy = join(dirname(gone), 'run.js'); copyFileSync(gone, goneCopy);
    const goneP = await loaded(goneCopy); rmSync(goneCopy);
    assert.equal(word([goneP]), 'unreadable []\n', 'a script that cannot be resolved');
    // An absolute path holding a line break is a value, read whole (one program; nothing is framed by lines).
    const lf = piPkg('l\nf', '9.8.7');
    assert.equal(word([node([lf]), node([cli])]), 'pin ["9.8.7"]\n', 'a line break in a path changes no answer');
    // Agreement and the protocol's words as versions (281-4 (4)): compared whole, never taken for a word.
    const v6 = piPkg('v6', '9.8.6');
    assert.equal(word([node([cli]), node([cli])]), 'pin ["9.8.7"]\n', 'two processes of the pin');
    assert.equal(word([node([cli]), node([v6])]), 'several ["9.8.7","9.8.6"]\n', 'two versions');
    for (const v of ['none', 'unreadable', 'several', 'pin', 'other']) assert.equal(word([node([cli]), node([piPkg(`w-${v}`, v)])]), `several ["9.8.7","${v}"]\n`, `a version spelt '${v}' beside the pin`);
    assert.equal(word([node([piPkg('w-alone', 'pin')])], 'pin'), 'pin ["pin"]\n', 'compared whole with the pin, whatever it spells');
    const brokenS = pkgAt(g('broken'), JSON.stringify({ name: PI, version: '9.8.7' })); const brokenP = await loaded(brokenS);
    writeFileSync(join(g('broken'), 'package.json'), '{"name": ');
    assert.equal(word([node([cli]), brokenP]), 'unreadable ["9.8.7"]\n', 'an unreadable peer is never outvoted');
    assert.equal(word([node(['dist/cli.js'], { cwd: elsewhere }), node([cli])]), 'relative ["9.8.7"]\n', 'nor a relative one');
    assert.equal(word([]), 'none []\n', 'no process');
    assert.equal(answer([node([cli])], '9.8.7', 'omp').stdout, 'none []\n', 'a node process is not omp (bun is its interpreter)');
    // pane_note (ruling 281-5, the cap applied): ONE printed line of what the read answered and the pin, and success
    // whatever the answer, a failed read included: no check's exit depends on it.
    const pin = { TMM_LIVE_PI_VERSION: '9.8.7' };
    const note = (ans: string, env: Record<string, string>) => spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_answer() { echo '${ans}'; }\npane_note ag pi "after x" 4242\necho "rc $?"`], { encoding: 'utf8', env: { PATH, ...env } });
    for (const [ans, shown] of [['pin ["9.8.7"]', 'pin ["9.8.7"]'], ['other ["9.8.6"]', 'other ["9.8.6"]'], ['several ["9.8.7","9.8.6"]', 'several ["9.8.7", "9.8.6"]'], ['unreadable []', 'unreadable []'], ['relative []', 'relative []'], ['none []', 'none []']]) {
      const r = note(ans, pin);
      assert.equal(r.status, 0, ans);
      assert.deepEqual(r.stdout.trim().split('\n'), [`live-check: vt: pi after x: pane read, not a verdict: ${shown}; the pin 9.8.7`, 'rc 0'], ans);
    }
    // 281-5, note 139: the blank goes only BETWEEN the list's items, never inside a version (a quote in a JSON string is
    // escaped, so '","' is only ever a separator).
    assert.equal(note('several ["a\\",\\"b","c"]', pin).stdout.split('\n')[0], 'live-check: vt: pi after x: pane read, not a verdict: several ["a\\",\\"b", "c"]; the pin 9.8.7');
    const nopin = note('pin ["9.8.7"]', {});
    assert.equal(nopin.status, 1, 'an image that names no pin ENDS the check (281-5 (f)), whoever calls it');
    assert.deepEqual(nopin.stdout.trim().split('\n'), ['live-check: vt: FAIL (ag: the image names no pi version)']);
    const failing = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_answer() { return 3; }\npane_note ag pi "after x" 4242\necho "rc $?"`], { encoding: 'utf8', env: { PATH, ...pin } });
    assert.deepEqual(failing.stdout.trim().split('\n'), ['live-check: vt: pi after x: pane read, not a verdict: unreadable []; the pin 9.8.7', 'rc 0'], 'a read that itself fails changes no exit');
    assert.doesNotMatch(text.slice(text.indexOf('\npane_note() {'), text.indexOf('\n}\n', text.indexOf('\npane_note() {'))), /\b(proves|verified|runs)\b/u, 'the line says what the read found, never what the pane ran');
    assert.equal(spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_note ag codex "after x" 1\necho "rc $?"`], { encoding: 'utf8', env: { PATH } }).stdout, 'rc 0\n', 'codex: nothing read, nothing printed');
    // A BARE call under set -euo pipefail, the real read, a failing tmux: its line, then the check goes on.
    const bare = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\ntmux() { return 1; }\npane_note ag pi "after x"\necho after`], { encoding: 'utf8', env: { PATH, ...pin } });
    assert.equal(bare.status, 0);
    assert.deepEqual(bare.stdout.trim().split('\n'), ['live-check: vt: pi after x: pane read, not a verdict: none []; the pin 9.8.7', 'after']);
  } finally {
    for (const k of kids) k.kill('SIGKILL');
    rmSync(root, { recursive: true, force: true });
  }
  // Every pi and omp check reads it, after a named fact; the #220 checks pass their own socket's pid. ALL FIFTEEN
  // (ruling 281-2 (4)): long-echo reads once per backend, in its loop, after the control line reached the tap (#281 C).
  const READS = [['pi', 2], ['pi-tools', 1], ['asks', 1], ['pi-paste', 1], ['pi-start', 2], ['page', 1], ['write-guard', 1], ['omp-tools', 2], ['omp-resume', 2], ['restore-pi', 2], ['team-fork', 1], ['pi-new', 2], ['ctx-echo', 1]] as const;
  for (const [check, n] of READS) {
    const at = text.indexOf(`if [ "$check" = ${check} ]; then`);
    const block = text.slice(at, text.indexOf('\nfi\n', at));
    assert.equal((block.match(/\bpane_note /gu) ?? []).length, n, check);
    assert.doesNotMatch(block, /pane_note [^\n]*\|\|/u, `${check}: the read's line decides nothing`);
  }
  const ev = readFileSync(join(repoRoot, 'docker/live/restore-evidence.sh'), 'utf8');
  // Board #292: its pane by the ONE lookup on its own socket; a pane not identified, or a failed pid read, gives no pid.
  assert.match(ev, /pane_read\(\) \{ local p pid=""; if p=\$\(gpane "\$1" "\$S"\); then pid=\$\(T display-message -p -t "\$p" '#\{pane_pid\}' 2>\/dev\/null\) \|\| pid=""; fi; pane_note "\$1" "\$2" "\$3" "\$pid"; \}/u, 'the #220 wrapper reads in its own socket');
  assert.doesNotMatch(ev, /pane_proves/u, 'the wrapper no longer says proves');
  const le = readFileSync(join(repoRoot, 'docker/live/long-echo.sh'), 'utf8');
  assert.deepEqual(le.match(/^ *pane_note [^\n]*$/gmu)?.map((l) => l.trim()), ['pane_note "$w" "$b" "after its control line"'], 'long-echo: one read, bare');
  assert.ok(le.indexOf('pane_note ') > le.indexOf('verdict_line "$b" "measured, the control line reached the tap"') && le.indexOf('pane_note ') < le.indexOf('for cell in '), 'long-echo: after the control line reached the tap, before the cells');
  assert.equal(READS.length + 2, 15, 'thirteen blocks in live-check.sh, restore-evidence and long-echo: fifteen');
  for (const f of ['docker/live/live-check.sh', 'docker/live/restore-evidence.sh']) assert.doesNotMatch(readFileSync(join(repoRoot, f), 'utf8'), /cell2|want_pi|want_omp/u, `${f}: cell 2 is gone`);
});

// 281-5 (e), note 125: the pane read's printed line, BUILT FROM THE CALL SITES, passes the runner's filter WHOLE for
// its check: every call of pane_note in live-check.sh and long-echo.sh (and of restore-evidence's wrapper), counted
// from the files, with that call's own backend and phrase as written there (a call whose arguments are not literal
// words fails by name), for each of the six answers, the versions as printed and both pins. The line names the
// backend, never an agent.
test('281-5 (e) every pane read line, from its own call site, is admitted whole by the filter for its check', () => {
  const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const ev = readFileSync(join(repoRoot, 'docker/live/restore-evidence.sh'), 'utf8');
  const sites: { check: string; backend: string; phrase: string }[] = [];
  const starts = [...live.matchAll(/^if \[ "\$check" = ([a-z0-9-]+) \]; then$/gmu)].map((m) => ({ at: m.index ?? 0, check: m[1] }));
  const checkAt = (i: number) => [...starts].reverse().find((x) => x.at < i)?.check ?? '';
  const def = live.indexOf('\npane_note() {');
  let calls = 0;
  for (const m of live.matchAll(/\bpane_note ([^\n;]*)/gu)) {
    if ((m.index ?? 0) === def + 1) continue;
    const at = m.index ?? 0;
    // Note 127: the PHRASE must be a literal at the call; the backend is the literal where one is written, and where it
    // is a variable the line is built for both pi and omp (the function prints only for those two).
    const args = /^"?\$?[A-Za-z0-9_]+"? (pi|omp|"\$[A-Za-z_]+") "([^"$`\\]+)"( "\$\((?:p=\$\(gpane "\$n" "\$S"\) && q=\$\()?T display-message [^\n]*)?\s*$/u.exec(m[1]);
    assert.ok(args, `a call whose phrase is not a literal (or whose backend is neither a literal nor a variable): ${m[0]}`);
    calls++;
    for (const backend of args[1].startsWith('"') ? ['pi', 'omp'] : [args[1]]) sites.push({ check: checkAt(at), backend, phrase: args[2] });
  }
  assert.equal(calls, 19, 'every call of pane_note in live-check.sh counted');
  assert.equal((ev.match(/\bpane_note /gu) ?? []).length, 1, 'one call in the wrapper');
  const wrapped = [...ev.matchAll(/\bpane_read "\$n" "\$B" "([^"$`\\]+)"/gu)].map((m) => m[1]);
  assert.equal((ev.match(/\bpane_read /gu) ?? []).length, 2, 'the wrapper\'s two callers, and no other');
  assert.deepEqual(wrapped, ['at its first launch', 'after the restart']);
  for (const phrase of wrapped) for (const backend of ['pi', 'omp']) sites.push({ check: 'restore-evidence', backend, phrase });
  // long-echo's body is its own file: its one call, the backend its loop's variable (#281 C).
  const le = [...readFileSync(join(repoRoot, 'docker/live/long-echo.sh'), 'utf8').matchAll(/\bpane_note ([^\n;]*)/gu)].map((m) => /^"\$w" "\$b" "([^"$`\\]+)"\s*$/u.exec(m[1]));
  assert.equal(le.length, 1, 'one call in long-echo.sh');
  assert.ok(le[0], 'long-echo\'s phrase is a literal and its backend the loop\'s');
  for (const backend of ['pi', 'omp']) sites.push({ check: 'long-echo', backend, phrase: le[0][1] });
  assert.deepEqual([...new Set(sites.map((x) => x.check))].sort(), ['asks', 'ctx-echo', 'long-echo', 'omp-resume', 'omp-tools', 'page', 'pi', 'pi-new', 'pi-paste', 'pi-start', 'pi-tools', 'restore-evidence', 'restore-pi', 'team-fork', 'write-guard']);
  // The tail as pane_note PRINTS it (its own blank between versions), for each answer as pane_answer gives it, made
  // once by the real function; every site's line is then that site's backend and phrase with that tail.
  const defs = ['pane_note'].map((name) => { const at = live.indexOf(`\n${name}() {`); return live.slice(at + 1, live.indexOf('\n}\n', at) + 2); }).join('\n');
  const VERSIONS = ['[]', '["1.7.0"]', '["1.5.0"]', '["18.22.2"]', '["18.15.0"]', '["1.7.0","1.5.0"]', '["18.22.2","18.15.0"]', '["1.7.0","1.5.0","1.6.0"]'];
  const tails: string[] = [];
  for (const word of ['pin', 'other', 'several', 'none', 'unreadable', 'relative']) for (const versions of VERSIONS) for (const pin of ['1.7.0', '18.22.2']) {
    const r = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_answer() { printf '%s\\n' "$ANS"; }\npane_note ag pi "after x" 1`], { encoding: 'utf8', env: { PATH: process.env.PATH ?? '', TMM_LIVE_PI_VERSION: pin, ANS: `${word} ${versions}` } });
    const line = r.stdout.trim();
    const head = 'live-check: vt: pi after x: ';
    assert.ok(line.startsWith(head), line);
    tails.push(line.slice(head.length));
  }
  assert.ok(tails.includes('pane read, not a verdict: several ["18.22.2", "18.15.0"]; the pin 18.22.2'), 'two omp versions are two tokens');
  for (const { check, backend, phrase } of sites) {
    const vocab = vocabulary(scriptsOf(check).map((f) => readFileSync(join(repoRoot, f), 'utf8')));
    for (const tail of tails) {
      const line = `live-check: ${check}: ${backend} ${phrase}: ${tail}\n`;
      assert.equal(run([line], prefixOf(check), vocab).text, line, `${check}: ${line.trim()}`);
    }
  }
  // NAMED LIMIT of the filter, held as cut: a SINGLE version of more than eight digits is one token over the bound.
  const vocab = vocabulary(scriptsOf('pi').map((f) => readFileSync(join(repoRoot, f), 'utf8')));
  assert.equal(run(['live-check: pi: pi after its first answer: pane read, not a verdict: other ["123456.789"]; the pin 1.7.0\n'], prefixOf('pi'), vocab).text, 'live-check: pi: pi after its first answer: pane read, not a verdict: other … the pin 1.7.0\n', 'the token with the list\'s semicolon is cut whole');
});

// 281-1 (5): pi-start's two readers decode UTF-8 across chunks; an answer that cannot be parsed fails by name, once.
test('281-1 (5) pi-start reads UTF-8 across chunks and fails by name on a log it cannot parse', () => {
  const text = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const at = text.indexOf('if [ "$check" = pi-start ]; then');
  const block = text.slice(at, text.indexOf('\nfi\n', at));
  const line = (name: string) => block.split('\n').find((l) => l.startsWith(`  ${name}() {`)) ?? '';
  assert.match(line('users'), /process\.stdin\.setEncoding\("utf8"\)/u);
  const start = block.indexOf('  answered() {');
  const answered = block.slice(start, block.indexOf('\n  }\n', start) + 4);
  assert.match(answered, /process\.stdin\.setEncoding\("utf8"\)/u);
  const run = (log: string) => spawnSync('bash', ['-c', `rc=0\nbad() { echo "FAIL ($1)"; rc=1; }\ntmm() { printf '%s' "$LOG"; }\n${answered}\nanswered ps1 start1; echo "a $?"; answered ps1 start1; echo "b $? rc $rc"`], { encoding: 'utf8', env: { PATH: process.env.PATH ?? '', LOG: log } });
  // A U+FF20 cut across the pipe's chunks is the #278 case; here the reader is fed whole, and the decoding is pinned above.
  assert.equal(run(JSON.stringify([{ from: 'ps1', body: '\uff20human start1' }])).stdout, 'a 0\nb 0 rc 0\n');
  assert.equal(run(JSON.stringify([{ from: 'ps1', body: 'other' }])).stdout, 'a 1\nb 1 rc 0\n', 'not yet is not a failure');
  assert.equal(run('{"messages": [').stdout, 'FAIL (the room\'s log could not be parsed as JSON while waiting for ps1)\na 1\nb 1 rc 1\n', 'said once, and the check fails');
  // Ruling 281-2 (2): valid JSON of another shape is the same once-only named FAIL; an empty list is 'not yet'.
  const SHAPE = 'FAIL (the room\'s log is not a list of messages with a string from and body, while waiting for ps1)\na 1\nb 1 rc 1\n';
  for (const log of ['null', '7', '"x"', '{}', '{"messages":{}}', '{"messages":null}', '[1]', '[null]', '[[]]', '[{}]', '[{"from":"ps1"}]', '[{"from":"ps1","body":7}]', '[{"from":1,"body":"start1"}]', '{"messages":[{"from":"ps1","body":null}]}']) {
    assert.equal(run(log).stdout, SHAPE, log);
  }
  for (const log of ['[]', '{"messages":[]}', '{"messages":[{"from":"x","body":"y"}],"has_more":false}']) assert.equal(run(log).stdout, 'a 1\nb 1 rc 0\n', `${log}: not yet`);
  assert.equal(run(JSON.stringify({ messages: [{ from: 'ps1', body: 'start1', seq: 1 }] })).stdout, 'a 0\nb 0 rc 0\n', 'the product\'s own shape');
  // users() (ruling 281-2 (2), the same question): a session line that is valid JSON but not an object is said, never a
  // crash that reads as no user message; content of another shape is said too.
  const users = line('users');
  const sess = join(tmpdir(), `users281-${randomBytes(4).toString('hex')}`);
  try {
    mkdirSync(join(sess, 'live/.tmm/agents/ps1/sessions/s'), { recursive: true });
    const read = (lines: string[]) => {
      writeFileSync(join(sess, 'live/.tmm/agents/ps1/sessions/s/a.jsonl'), `${lines.join('\n')}\n`);
      const src = users.replace('/work/live/', `${sess}/live/`);
      return spawnSync('bash', ['-c', `${src}\nusers ps1`], { encoding: 'utf8', env: { PATH: process.env.PATH ?? '' } }).stdout;
    };
    const msg = (c: unknown) => JSON.stringify({ type: 'message', message: { role: 'user', content: c } });
    assert.equal(read([msg('hi'), msg([{ type: 'text', text: 'a' }, { type: 'image' }, { type: 'text', text: 'b' }])]), '"hi"\n"ab"\n');
    assert.equal(read(['null', '7', msg('ok')]), '"(a session line that is not a JSON object)"\n"(a session line that is not a JSON object)"\n"ok"\n');
    assert.equal(read([msg(7)]), '"(a user message whose content is neither text nor a list)"\n');
    assert.equal(read([JSON.stringify({ type: 'message', message: null }), msg('ok')]), '"ok"\n', 'a message that is not an object is no user message');
    assert.equal(read(['{"type":"mess', msg('ok')]), '"ok"\n', 'a line cut by a write in progress is skipped, as before');
  } finally { rmSync(sess, { recursive: true, force: true }); }
});

// 281-1 (6): codex-limit's two codex turns each end with a FAIL line of their own (step, exit, seconds), with stand-in
// codex and inert homes; the clock only excludes.
test('281-1 (6) codex-limit: a turn that does not end with 0 is its own FAIL, never a bare end; the clock only excludes', () => {
  const text = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const fn = (name: string) => { const at = text.indexOf(`  ${name}() {`); assert.ok(at >= 0, name); return text.slice(at, text.indexOf('\n  }\n', at) + 4); };
  const defs = `${fn('step_failed')}\n${fn('honoured')}`;
  const root = mkdtempSync(join(tmpdir(), 'lim281-'));
  try {
    const home = join(root, 'home'); mkdirSync(join(home, '.codex'), { recursive: true }); writeFileSync(join(home, '.codex', 'config.toml'), 'x = 1\n');
    const bin = join(root, 'bin'); mkdirSync(bin);
    // The stand-in: exits with FIRST for a first turn, SECOND for a resume; prints one line; no network, no key.
    writeFileSync(join(bin, 'codex'), '#!/bin/bash\ncase " $* " in *" resume "*) echo again; exit "${SECOND:-0}" ;; *) echo ready; exit "${FIRST:-0}" ;; esac\n', { mode: 0o755 });
    const run = (env: Record<string, string>) => spawnSync('bash', ['-c', `set -euo pipefail\n${defs}\nhonoured`], { encoding: 'utf8', env: { PATH: `${bin}:${process.env.PATH ?? ''}`, HOME: home, TMPDIR: root, ...env } });
    const first = run({ FIRST: '124' });
    assert.equal(first.status, 1);
    // The seconds are bash's SECONDS, whole and read at two moments: a step can straddle a second (measured: 1 s once), so
    // the figure is matched as a number under the limit, never as a literal 0.
    const lines = first.stdout.trim().split('\n');
    assert.equal(lines.length, 2);
    for (const [i, lim] of [[0, '2000'], [1, 'none']] as const) assert.match(lines[i], new RegExp(`^live-check: codex-limit: FAIL \\(profile limit ${lim}, the first turn: exit 124 after [0-9] s; under the 240 s limit: not the limit\\)$`, 'u'));
    const second = run({ SECOND: '7' });
    assert.equal(second.status, 1);
    assert.match(second.stdout, /^live-check: codex-limit: FAIL \(profile limit 2000, the second turn: exit 7 after [0-9] s; under the 240 s limit: not the limit\)$/mu, 'the quoted assignment\'s status is its substitution\'s');
    assert.doesNotMatch(second.stdout, /compactions/u, 'no verdict on a turn that failed');
    const ok = run({});
    assert.match(ok.stdout, /^live-check: codex-limit: profile limit 2000: compactions 0; codex said: ready  \/ again $/mu);
    assert.match(ok.stdout, /FAIL \(the profile's limit was not taken\)/u, 'the stand-in compacts nothing: the existing verdict stands');
    const at = (secs: number) => spawnSync('bash', ['-c', `${fn('step_failed')}\nstep_failed 2000 "the first turn" 124 ${secs}`], { encoding: 'utf8' }).stdout.trim();
    assert.equal(at(239), 'live-check: codex-limit: FAIL (profile limit 2000, the first turn: exit 124 after 239 s; under the 240 s limit: not the limit)');
    assert.equal(at(240), 'live-check: codex-limit: FAIL (profile limit 2000, the first turn: exit 124 after 240 s; at or past the 240 s limit: the limit can have ended it)');
  } finally { rmSync(root, { recursive: true, force: true }); }
});
