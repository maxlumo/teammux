#!/usr/bin/env node
// `node scripts/isolated.mjs -- <command…>` — run a test command where it
// CANNOT reach this host's live gateway (board #503).
//
// The incident (orchestrator, 2026-11-02, read from the live journal): every
// full gate left 3 loopback "Auth failed … invalid proof" lines on the LIVE
// gateway, bursts at 07:11 … 13:17. A test reached the real service. Two such
// runs within a minute spend 6 of the 5-attempt lockout on 127.0.0.1.
//
// Two interim recipes failed and are why this file looks the way it does:
//   - `unshare --map-current-user -n` (13:25): inside it, every root-owned
//     ancestor (/, /tmp, /local) stats as the overflow uid 65534, so
//     `safe_fs::trusted` refuses every state.db, and `ip link set lo up` is
//     not permitted (kiro, measured 13:26). A user namespace cannot show real
//     root, and the trust check is NOT relaxed for tests.
//   - `docker run --network none` with the whole real HOME mounted (13:26):
//     TCP is gone, but the live gateway's Unix socket
//     (<config>/sock/gateway.sock), its config, token, state.db and every
//     agent home are reachable by PATH, no network needed (reviewer, 13:29).
//
// So the boundary is a container with NO network AND none of the real HOME:
//   - `--network none`: only a loopback that holds nothing;
//   - the host's system dirs and toolchain READ-ONLY (real root ownership, so
//     the trust check sees what it sees on the host);
//   - writable: only the worktree under test (its target dir and
//     node_modules live there), its own git dir, and a private /tmp;
//   - `--ro <dir>` (board #143) adds a directory READ-ONLY at its own path,
//     nothing writable (check:mac's prepared sets);
//   - HOME, XDG_*, CARGO_HOME and TMPDIR inside the private /tmp; no TMM_*,
//     TOKEN or TMUX* variable crosses (the container starts from an empty env);
//   - a SELF-CHECK runs first and refuses to start the command if the real
//     HOME, the real config dir or its gateway socket is visible, if any
//     forbidden variable is set, or if 127.0.0.1:9899 or an outside address
//     answers. It probes TCP only; it never opens the live socket.
import { spawn, spawnSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { closeSync, existsSync, lstatSync, mkdirSync, openSync, readdirSync, readFileSync, readlinkSync, realpathSync, renameSync, rmSync, statSync, symlinkSync, writeFileSync, writeSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { projectDocument } from './pnpm-lock.mjs';

export const IMAGE = 'tmm-hostfs:empty';

/** The host paths the run must never see: the real HOME (by its name and by
 * what it resolves to), the app's real config dir and its gateway socket.
 * A HOME that is an ANCESTOR of the worktree exists inside as an empty
 * directory docker made for the mount, so for it the check names what a
 * real HOME holds instead (its config, data, credentials and toolchain). */
export function forbiddenPaths({ home = homedir(), env = process.env, worktree = '' } = {}) {
  const homes = new Set([home]);
  try { homes.add(realpathSync(home)); } catch { /* absent: nothing to add */ }
  const paths = new Set();
  for (const h of homes) {
    if (worktree === h || worktree.startsWith(`${h}/`)) {
      for (const child of ['.config', '.local', '.ssh', '.kiro', '.cargo', '.rustup', '.aws']) paths.add(join(h, child));
    } else {
      paths.add(h);
    }
  }
  const xdg = env.XDG_CONFIG_HOME || join(home, '.config');
  // Both names of the config root: a fresh install uses teammux, one from
  // before the rename keeps tmux-mobile (config::config_dir), as this host's does.
  for (const root of ['teammux', 'tmux-mobile']) {
    paths.add(join(xdg, root));
    paths.add(join(xdg, root, 'sock', 'gateway.sock'));
  }
  return [...paths];
}

/** The script the container runs: the self-check, then the command. In
 * order: the host paths that must be absent, the variables that must not
 * cross, every ancestor of the worktree holding nothing but the path down
 * (`chain`: [dir, allowed names]), the private HOME's setup (each step that
 * fails refuses), and only then the TCP probes, which therefore never run on
 * a host where an earlier check refuses. */
export function selfCheck(forbidden, chain = [], node = SYSTEM_NODE) {
  const lines = [
    'set -u',
    'fail() { echo "[isolated] REFUSED: $1" >&2; exit 97; }',
    ...forbidden.map((p) => `[ -e ${sq(p)} ] && fail ${sq(`a host path is visible: ${p}`)}`),
    'env | grep -E "^(TMM_|TOKEN=|TMUX|GIT_DIR=|GIT_WORK_TREE=|GIT_COMMON_DIR=|GIT_INDEX_FILE=)" >/dev/null && fail "a forbidden variable is set"',
    // Along the worktree's path, nothing of the host but the way down: a
    // checkout's .tmm/ (agent homes, uploads, teams) or another agent's
    // worktree beside this one is never visible.
    // Board #503 P2 (reviewer, on d16b9ca0): a structured walk, not `ls`
    // word-splitting, and a directory that cannot be listed refuses.
    'shopt -s nullglob dotglob',
    ...chain.map(([dir, allowed]) => `{ [ -r ${sq(dir)} ] && [ -x ${sq(dir)} ]; } || fail ${sq(`${dir} cannot be listed`)}; for p in ${sq(dir)}/*; do e="\${p##*/}"; case "$e" in ${allowed.map(sq).join('|')}) ;; *) fail ${sq(`more than the way down is visible in ${dir}: `)}"$e";; esac; done`),
    'mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$CARGO_HOME" || fail "the private HOME could not be made"',
    // An empty HOME makes zsh (a tmux pane's shell here) open its new-user
    // wizard, which swallows the first typed command (measured, 2026-11-02:
    // a_session_is_adopted_at_the_directory_it_was_made_in timed out on it).
    ': > "$HOME/.zshrc" || fail "the private .zshrc could not be written"',
    // A node outside the system mounts (board #9): only node (and pnpm, #33)
    // of its read-only prefix go on PATH, never the prefix's other globals.
    ...(node.links ? [`mkdir -p ${NODE_BIN} || fail "the node links could not be made"`,
      ...node.links.map(([b, at]) => `ln -sfn ${sq(at)} ${NODE_BIN}/${b} || fail ${sq(`the node link ${b} could not be made`)}`)] : []),
    'for d in bin registry git; do if [ -e "/opt/cargo/$d" ]; then ln -sfn "/opt/cargo/$d" "$CARGO_HOME/$d" || fail "the toolchain link $d could not be made"; fi; done',
    '(exec 3<>/dev/tcp/127.0.0.1/9899) 2>/dev/null && fail "127.0.0.1:9899 answers"',
    '(exec 3<>/dev/tcp/1.1.1.1/443) 2>/dev/null && fail "an outside address answers"',
    'echo "[isolated] self-check passed: no network, no host HOME, no live socket" >&2',
    'export ISOLATED_RUNNER=1',
    ...withTripwire(node.bin),
  ];
  return lines.join('\n');
}

/** The tripwire around the command (`"$@"`): its start, the command, and
 * the verdict. Needs `fail` defined; exported so its behaviour rows can run
 * it alone on a test port (`TRIPWIRE_PORT`, `TRIPWIRE_BASE`). */
export function withTripwire(nodeBin = SYSTEM_NODE.bin) {
  return [
    // The TRIPWIRE (board #503): 127.0.0.1:9899, the default port a live
    // gateway holds on a real host, is held here by a listener that reads
    // NO peer bytes (reviewer P1-B on 586c6fbb): on accept it counts, stamps
    // the time, writes the record and destroys the socket, synchronously,
    // before anything else (P1-A), so a connection that sends nothing, half
    // a head, or arrives at the very end is still counted. The end is
    // cooperative and bounded: the shell asks it to stop (SIGUSR1), it
    // drains what is pending, writes a FINAL record marked ok and exits 0.
    // Anything else fails closed: a listener that cannot start, died, did
    // not stop, ended non-zero, a record that cannot be read, or one with no
    // final marker is 97; any counted connection is 98. Only the count and
    // the times are printed.
    'tw=${TRIPWIRE_BASE:-/tmp/.isolated-tripwire}; rm -f "$tw.count" "$tw.ready"',
    `${sq(nodeBin)} -e ${sq(TRIPWIRE)} "$tw" "\${TRIPWIRE_PORT:-9899}" & twpid=$!`,
    'for _ in $(seq 100); do [ -e "$tw.ready" ] && break; kill -0 "$twpid" 2>/dev/null || break; sleep 0.05; done',
    '[ -e "$tw.ready" ] || fail "the default-port tripwire could not start"',
    // NOT exec: bash stays PID 1 and reaps every orphan a killed process
    // tree leaves (docker's --init cannot be used, its /sbin/docker-init
    // mount lands on the read-only /usr/sbin). With the command as PID 1 the
    // orphans stayed zombies and two process-tree tests read them as alive
    // (measured, 2026-11-02).
    '"$@"',
    'rc=$?',
    'trip() { echo "[isolated] TRIPWIRE: $1 connection(s) to the default port 127.0.0.1:${TRIPWIRE_PORT:-9899} during the run (a test dials where a live gateway listens), at: $2" >&2; exit 98; }',
    'record() { [ -r "$tw.count" ] || return 1; IFS=" " read -r tw_ok tw_n tw_times < "$tw.count" || return 1; }',
    'alive=1; kill -0 "$twpid" 2>/dev/null || alive=0',
    '[ "$alive" = 1 ] && kill -USR1 "$twpid" 2>/dev/null',
    'for _ in $(seq 100); do kill -0 "$twpid" 2>/dev/null || break; sleep 0.05; done',
    'if kill -0 "$twpid" 2>/dev/null; then kill -9 "$twpid" 2>/dev/null; wait "$twpid" 2>/dev/null; record && [ "${tw_n:-0}" -gt 0 ] && trip "$tw_n" "$tw_times"; fail "the tripwire did not stop"; fi',
    'wait "$twpid"; twrc=$?',
    'record || fail "the tripwire record cannot be read"',
    '[ "${tw_n:-0}" -gt 0 ] 2>/dev/null && trip "$tw_n" "$tw_times"',
    '[ "$alive" = 1 ] || fail "the tripwire died during the run"',
    '[ "$twrc" = 0 ] || fail "the tripwire ended with status $twrc"',
    '[ "$tw_ok" = ok ] || fail "the tripwire record has no final marker"',
    'exit $rc',
  ];
}

/** The tripwire's listener (reviewer P1-A/P1-B on 586c6fbb): it never reads
 * a peer byte. Each accept, synchronously and first: count, time, rewrite
 * the record `<ok|run> <count> <times>`, destroy the socket. SIGUSR1: stop
 * accepting, let what is pending drain, write the final `ok` record, exit 0.
 * A write that fails exits 3; a listen error exits 2. */
const TRIPWIRE = [
  'const net = require("net"), fs = require("fs"), base = process.argv[1], port = Number(process.argv[2]);',
  'let n = 0; const times = [];',
  'const write = (mark) => { try { fs.writeFileSync(base + ".count", `${mark} ${n} ${times.join(",") || "-"}\\n`); } catch { process.exit(3); } };',
  'const srv = new net.Server({ pauseOnConnect: true }, (s) => { n += 1; times.push(new Date().toISOString()); write("run"); s.destroy(); });',
  'srv.on("error", () => process.exit(2));',
  'srv.listen(port, "127.0.0.1", () => { write("run"); try { fs.writeFileSync(base + ".ready", ""); } catch { process.exit(3); } });',
  'process.on("SIGUSR1", () => setTimeout(() => srv.close(() => { write("ok"); process.exit(0); }), 200));',
].join('\n');

function sq(s) {
  return `'${String(s).replace(/'/g, `'\\''`)}'`;
}

/** The container's whole environment, built from nothing: the ONE place its names come from
 * (dockerArgs sets it; meta.json records its keys, never its values, board #119 F4). */
export function containerEnv({ node = SYSTEM_NODE, run = null, jobs = '2' } = {}) {
  return {
    HOME: '/tmp/home', XDG_CONFIG_HOME: '/tmp/home/.config', XDG_DATA_HOME: '/tmp/home/.local/share',
    XDG_STATE_HOME: '/tmp/home/.local/state', TMPDIR: '/tmp', CARGO_HOME: '/tmp/cargo-home',
    RUSTUP_HOME: '/opt/rustup', PATH: `${node.links ? `${NODE_BIN}:` : ''}/tmp/cargo-home/bin:/usr/local/bin:/usr/bin:/bin`, LANG: 'C.UTF-8',
    // Two jobs unless the caller said otherwise (testing.md § Host capacity; `cargoJobs`).
    CARGO_BUILD_JOBS: jobs,
    ...(run ? { ISOLATED_RUN_ID: run.id, ISOLATED_RUN_DIR: run.dir } : {}),
  };
}

/** The `docker run` argv for `command` on `worktree`. Pure, for the test. */
export function dockerArgs({ worktree, gitDirs, uid, gid, home = homedir(), forbidden, chain = [], command, node = SYSTEM_NODE, readOnly = [], run = null, jobs = '2', limitMin = LIMIT_MIN }) {
  const ro = (p, at = p) => ['-v', `${p}:${at}:ro`];
  const rw = (p) => ['-v', `${p}:${p}`];
  const args = [
    'run', '--rm', '--network', 'none', '--user', `${uid}:${gid}`,
    // Board #119: named and labelled by its run, so `docker ps` alone says whose run it is.
    ...(run ? ['--name', run.name, '--label', `teammux.run=${run.id}`, '--label', `teammux.worktree=${worktree}`] : []),
    '--tmpfs', '/tmp:rw,exec,mode=1777,size=16g',
    ...['/usr', '/lib', '/lib64', '/bin', '/sbin', '/etc'].flatMap((p) => ro(p)),
    ...ro(join(home, '.cargo', 'bin'), '/opt/cargo/bin'),
    ...ro(join(home, '.cargo', 'registry'), '/opt/cargo/registry'),
    ...ro(join(home, '.rustup'), '/opt/rustup'),
    ...node.mounts.flatMap(([src, at]) => ro(src, at)),
  ];
  // The repository's shared git dir read-only, this worktree's own git dir
  // (index, HEAD) writable on top of it, and the worktree itself.
  if (gitDirs.common) args.push(...ro(gitDirs.common));
  if (gitDirs.own && gitDirs.own !== gitDirs.common) args.push(...rw(gitDirs.own));
  args.push(...rw(worktree));
  // `--ro <dir>` (board #143: check:mac's prepared sets): last, so one inside
  // the worktree is read-only over the writable worktree mount.
  for (const p of readOnly) args.push(...ro(p));
  for (const [k, v] of Object.entries(containerEnv({ node, run, jobs }))) args.push('-e', `${k}=${v}`);
  args.push('-w', worktree, IMAGE, ...underDeadline(limitMin, ['/usr/bin/bash', '-c', selfCheck(forbidden, chain, node), 'isolated', ...command]));
  return args;
}

/** Why the runner refuses to start, before any docker call. */
export class Refusal extends Error {}

/** The system dirs every run mounts read-only at their own path. */
const SYSTEM_DIRS = ['/usr', '/lib', '/lib64', '/bin', '/sbin'];
const SYSTEM_NODE = { bin: '/usr/bin/node', mounts: [], links: null };
/** Where a node outside the system dirs is mounted: a neutral path, never
 * its real one, because a real path under HOME (~/.local) is exactly what
 * the self-check refuses to see (validator, #8, 2026-11-05). */
const NODE_AT = '/opt/node';
const PNPM_AT = '/opt/pnpm';
const NODE_BIN = '/tmp/node-bin';

/** The dirs of the container PATH a system node can sit in, in PATH order
 * (`/tmp/cargo-home/bin` holds only cargo's own tools). */
const PATH_DIRS = ['/usr/local/bin', '/usr/bin', '/bin'];

/** The real path of the node the container's PATH picks, read on the host
 * (the system dirs are mounted at their own paths), or null. */
function pathNodeOnHost() {
  for (const d of PATH_DIRS) {
    try { return realpathSync(join(d, 'node')); } catch { /* not in this dir */ }
  }
  return null;
}

/** The pnpm the host's PATH finds, by its real path, or null (board #33). */
function pnpmOnHost() {
  for (const d of (process.env.PATH ?? '').split(':').filter(Boolean)) {
    try { const p = realpathSync(join(d, 'pnpm')); if (statSync(p).isFile()) return p; } catch { /* not in this dir */ }
  }
  return null;
}

/** The node the container runs (board #9), from `execPath`, the RUNNING
 * node's real path; every node the command starts (`pnpm`, `env node`) and
 * the tripwire are that node.
 * - Under a system dir it is visible at its own path. When it is also the
 *   node the container's PATH picks (`pathNode`), nothing is added. When it
 *   is not (reviewer, round 2: `/usr/local/node-v26/bin/node` is visible but
 *   off PATH, or PATH finds another node first), it is linked first on PATH.
 * - Elsewhere an ALLOWLIST is mounted read-only under /opt/node, never the
 *   install prefix (validator-2, round 1): the binary itself.
 * - pnpm (board #33, the one package manager; npm and npx are no longer
 *   linked): the pnpm the host's PATH finds, by its real path. Under a system
 *   dir it is linked at its own path; elsewhere exactly its binary and the
 *   `dist/` beside it are mounted read-only under /opt/pnpm (measured, pnpm
 *   12.16.1 here: ~/.local/share/pnpm-app/{pnpm,dist}), never the directory
 *   holding them, and linked first on PATH. With no pnpm on the host, nothing.
 * A path docker's `-v` cannot carry (`:` or `,`) or a file that is not a
 * regular file refuses before any mount, naming the path and the fix. */
export function nodeRuntime({ execPath, pathNode = pathNodeOnHost, pnpm = pnpmOnHost }) {
  const holds = (outer, inner) => inner === outer || inner.startsWith(`${outer}/`);
  const visible = (p) => SYSTEM_DIRS.some((d) => holds(d, p));
  const mountable = (p, fix) => {
    const refuse = (why) => { throw new Refusal(`${p} cannot be mounted: ${why}; ${fix}`); };
    if (/[:,]/u.test(p)) refuse('its path holds `:` or `,`, which a docker volume cannot carry');
    let st;
    try { st = statSync(p); } catch { st = null; }
    if (!st?.isFile()) refuse('it is not a regular file');
  };
  const mounts = [];
  const links = [];
  let bin = execPath;
  if (!visible(execPath)) {
    mountable(execPath, 'install node under /usr (for example /usr/bin/node), or at a path without `:` or `,`, then run the runner with that node');
    bin = `${NODE_AT}/bin/node`;
    mounts.push([execPath, bin]);
  }
  if (!(visible(execPath) && pathNode() === execPath)) links.push(['node', bin]);
  const pm = pnpm();
  if (pm) {
    if (visible(pm)) links.push(['pnpm', pm]);
    else {
      mountable(pm, 'install pnpm under /usr, or at a path without `:` or `,`');
      mounts.push([pm, `${PNPM_AT}/pnpm`]);
      const dist = join(dirname(pm), 'dist');
      let isDir = false;
      try { isDir = statSync(dist).isDirectory(); } catch { /* no dist beside it */ }
      if (isDir && !/[:,]/u.test(dist)) mounts.push([dist, `${PNPM_AT}/dist`]);
      links.push(['pnpm', `${PNPM_AT}/pnpm`]);
    }
  }
  return { bin, mounts, links: links.length ? links : null };
}

const GIT_OVERRIDES = ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_COMMON_DIR', 'GIT_INDEX_FILE'];

/** The target the runner may bind, checked BEFORE any docker or image call
 * (reviewer P1-A on 74738836): it must be a LINKED git worktree of a
 * repository, never the main or launch checkout (own git dir == common dir),
 * never HOME or a parent of HOME or of the main checkout, never a tree that
 * holds `.tmm/` (agent homes, uploads, teams), and no inherited GIT_* may
 * redirect which repository is bound. Returns the paths, all real. */
export function target({ cwd = process.cwd(), env = process.env, home = homedir() } = {}) {
  for (const k of GIT_OVERRIDES) if (env[k]) throw new Refusal(`${k} is set; unset it, the runner binds only the worktree it starts in`);
  const clean = Object.fromEntries(Object.entries(env).filter(([k]) => !k.startsWith('GIT_')));
  const g = (...a) => {
    const r = spawnSync('git', a, { cwd, env: clean, encoding: 'utf8' });
    if (r.status !== 0) throw new Refusal(`not inside a git worktree (${r.stderr.trim()})`);
    return r.stdout.trim();
  };
  const worktree = realpathSync(g('rev-parse', '--show-toplevel'));
  const common = realpathSync(resolve(cwd, g('rev-parse', '--git-common-dir')));
  const own = realpathSync(resolve(cwd, g('rev-parse', '--git-dir')));
  if (own === common) throw new Refusal(`${worktree} is a main checkout (its git dir is the repository's own); run from a linked worktree (git worktree add)`);
  if (basename(common) !== '.git') throw new Refusal(`the repository's git dir ${common} is not <checkout>/.git; refusing an unknown layout`);
  const main = dirname(common);
  let h = home;
  try { h = realpathSync(home); } catch { /* compare the name as given */ }
  const within = (inner, outer) => inner === outer || inner.startsWith(`${outer}/`);
  if (within(h, worktree)) throw new Refusal(`${worktree} is HOME or holds it`);
  if (within(main, worktree)) throw new Refusal(`${worktree} holds the main checkout ${main}`);
  if (existsSync(join(worktree, '.tmm'))) throw new Refusal(`${worktree} holds .tmm/ (agent homes, uploads, teams): never bound into a run`);
  return { worktree, common, own, main };
}

/** The ancestors of `worktree` and the names each may show inside the
 * container: only the next component down, plus `.git` in the main
 * checkout (the shared git dir is mounted there). Nothing else of the host
 * along the path, not the checkout's `.tmm/`, not another worktree. */
export function ancestry(worktree, main) {
  const out = [];
  let child = worktree;
  for (let dir = dirname(worktree); ; dir = dirname(dir)) {
    const allowed = [basename(child)];
    if (dir === main) allowed.push('.git');
    out.push([dir, allowed]);
    if (dir === '/' || dir === dirname(dir)) break;
    child = dir;
  }
  // `/` itself holds the system mounts; it is checked by what must be absent.
  return out.filter(([dir]) => dir !== '/');
}

/** The empty image the container starts from (`docker import` of an empty
 * tar): everything it runs comes from the read-only host mounts. */
function ensureImage() {
  if (spawnSync('docker', ['image', 'inspect', IMAGE], { stdio: 'ignore' }).status === 0) return;
  const r = spawnSync('bash', ['-c', `tar cf - --files-from /dev/null | docker import - ${IMAGE}`], { stdio: 'inherit' });
  if (r.status !== 0) throw new Error(`could not create ${IMAGE}`);
}

/** The pnpm install processes running in `worktree` right now (board #514;
 * pnpm since #33): a process whose cwd is the worktree and whose argv has a
 * `pnpm` word (bare or a path ending in `/pnpm`) followed by `install`, `i`
 * or `add`. pnpm 12.16.1 is a native binary; its argv is plain words,
 * measured: `pnpm install --frozen-lockfile`. It writes
 * `node_modules/.modules.yaml` BEFORE it runs the root scripts, which is why
 * this scan is needed beside the marker. A shell string like
 * `sh -c "pnpm install"` is one element and is not matched. Read from /proc;
 * a process that ends meanwhile, or one this user cannot read, is skipped;
 * the raw cmdline is never printed. */
export function pnpmInstallsIn(worktree, proc = '/proc') {
  const found = [];
  let pids = [];
  try { pids = readdirSync(proc).filter((n) => /^\d+$/.test(n)); } catch { return found; }
  for (const pid of pids) {
    let cwd, argv;
    try {
      cwd = readlinkSync(join(proc, pid, 'cwd'));
      argv = readFileSync(join(proc, pid, 'cmdline'), 'latin1').split('\0').filter(Boolean);
    } catch { continue; }
    if (cwd !== worktree) continue;
    const at = argv.findIndex((a) => /(^|\/)pnpm$/.test(a));
    if (at !== -1 && ['install', 'i', 'add'].includes(argv[at + 1])) found.push(Number(pid));
  }
  return found;
}

/** A lock rewritten with the content pnpm already installed (`pnpm install
 * --lockfile-only`) is newer than the marker, and `pnpm install
 * --frozen-lockfile` then skips the work and leaves the marker as it was:
 * pnpm's own record of the install, node_modules/.pnpm/lock.yaml, equal to
 * the lock's project document, says the tree is the lock's (#33). */
function installedIsLocked(worktree) {
  try {
    return readFileSync(join(worktree, 'node_modules', '.pnpm', 'lock.yaml'), 'utf8')
      === projectDocument(readFileSync(join(worktree, 'pnpm-lock.yaml'), 'utf8'));
  } catch { return false; }
}

/** Why the worktree's install is not complete, or null (board #514; pnpm
 * since #33). A start-time preflight, NOT mutual exclusion for the whole run:
 * an install that starts after the scan, or one this user cannot read in
 * /proc, is not seen, so `pnpm install --frozen-lockfile` still runs alone
 * and the test run starts after it exits. Refused: a pnpm install still
 * running in the worktree (pnpm writes `node_modules/.modules.yaml`, then
 * still runs the root scripts); a marker that is missing or not a regular
 * file; a marker older than `pnpm-lock.yaml` whose project document is not
 * what pnpm recorded as installed (a conservative staleness test,
 * not proof the contents match); and a `pnpm-lock.yaml` that cannot be
 * stat'ed for any reason but absence. A worktree with no package.json has
 * nothing to install. One rule for every command: this is a workspace policy
 * with a named fix, not a guess at which command needs node_modules
 * (`test:rust` does not). A test run on a half-written node_modules gave a
 * partial red run (validator, #511: 2978 tests, 20 fails, "Cannot find
 * package …/jsdom"). */
export function installRefusal({ worktree, installs = pnpmInstallsIn }) {
  if (!existsSync(join(worktree, 'package.json'))) return null;
  const fix = `run \`pnpm install --frozen-lockfile\` alone in ${worktree}, wait for it to exit, then retry`;
  const running = installs(worktree);
  if (running.length) return `a pnpm install is still running in ${worktree} (pid ${running.join(', ')}); wait for it to exit, then retry`;
  const marker = join(worktree, 'node_modules', '.modules.yaml');
  let m;
  try { m = statSync(marker); } catch { return `node_modules is missing or its install did not finish (no node_modules/.modules.yaml); ${fix}`; }
  if (!m.isFile()) return `node_modules/.modules.yaml is not a regular file; ${fix}`;
  let lock;
  try { lock = statSync(join(worktree, 'pnpm-lock.yaml')); } catch (e) {
    if (e?.code === 'ENOENT') return null;
    return `pnpm-lock.yaml cannot be read (${e?.code ?? 'error'}), so the install cannot be judged; fix it, then retry`;
  }
  if (m.mtimeMs < lock.mtimeMs && !installedIsLocked(worktree)) return `node_modules is older than pnpm-lock.yaml (its .modules.yaml predates the lock); ${fix}`;
  return null;
}

/** The runner's own options, before its `--`: only `--ro <dir>` (repeatable;
 * an existing absolute directory docker -v can carry), mounted read-only. ONE
 * identity (board #143 round 1, validator-2 F1): the door resolves the path to
 * its REAL path once, and only that is checked (`roRefusal`), mounted, at that
 * same path, and printed. Docker binds what a name resolves to, so checking the
 * name let an alias to a protected directory through, and read-only does not
 * stop a connect() to a Unix socket in it. A path that does not resolve (absent,
 * a dangling link, a loop) refuses. With no `--`, every word is the command.
 * `--limit <minutes>` (board #183) replaces the default wall-clock limit, LIMIT_MIN. */
export function parseArgs(argv) {
  const at = argv.indexOf('--');
  if (at === -1) return { readOnly: [], command: argv, limitMin: LIMIT_MIN };
  const readOnly = [];
  let limitMin = LIMIT_MIN;
  const own = argv.slice(0, at);
  for (let i = 0; i < own.length; i += 1) {
    if (own[i] === '--limit') {
      const n = own[i + 1];
      i += 1;
      // Digits only, then a range check on the value: a 400-digit string parses to Infinity, which
      // would disable the deadline (validator, #183 note 9).
      if (!/^[1-9]\d{0,3}$/u.test(n ?? '') || Number(n) > LIMIT_MAX_MIN) throw new Refusal(`--limit needs whole minutes from 1 to ${LIMIT_MAX_MIN}: ${n ?? '(none)'}`);
      limitMin = Number(n);
      continue;
    }
    if (own[i] !== '--ro') throw new Refusal(`unknown option ${own[i]} before --; the runner's options are --ro <dir> and --limit <minutes>`);
    const dir = own[i + 1];
    i += 1;
    if (!dir || !dir.startsWith('/')) throw new Refusal(`--ro needs an absolute directory: ${dir ?? '(none)'}`);
    let real;
    try { real = realpathSync(dir); } catch (e) { throw new Refusal(`--ro ${dir} cannot be resolved to a real path (${e?.code ?? e})`); }
    const named = real === dir ? dir : `${dir} (real path ${real})`;
    if (/[:,]/u.test(real)) throw new Refusal(`--ro ${named}: docker -v cannot carry ':' or ','`);
    if (!statSync(real).isDirectory()) throw new Refusal(`--ro ${named} is not a directory`);
    readOnly.push(real);
  }
  return { readOnly, command: argv.slice(at + 1), limitMin };
}

/** Board #183 (reviewer's #163 retro, item 4): five containers sat 25-55 min past their last row,
 * a fixture child holding the test's stdio, and nothing in the runner noticed. Two guards, both
 * read off the output the runner tees anyway.
 * - THE ROWS FINISHED: a test runner's FINAL summary line arms it (node --test's `duration_ms`
 *   line, spec or TAP; libtest's `test result:`, one per binary); any later non-blank line on
 *   either stream disarms it. cargo prints `Running <next>` as soon as a binary exits, so a
 *   summary that stays armed past GRACE_MS means its own process did not exit. Then the runner
 *   says so on its stderr and in output.log (never the teed stdout, never the exit code), again
 *   every REPEAT_MS. A command with no rows never arms it.
 * - THE LIMIT: past `--limit` minutes (LIMIT_MIN by default) the container is killed and the run
 *   exits LIMIT_EXIT, after checking no container with the run's label is left.
 * GRACE_MS and REPEAT_MS are chosen by hand (2026-12-03, unmeasured); LIMIT_MIN is 1.9 x the
 * longest of 1006 measured runs on this host (full test:rust, 954 s). */
export const LIMIT_MIN = 30;
export const LIMIT_EXIT = 124;
export const LIMIT_MAX_MIN = 1440;
/** The in-container backstop (ruling 183-2): the container's first process is GNU timeout, firing
 * DEADLINE_MARGIN_S after the runner's own limit, then KILL DEADLINE_KILL_S later; when it exits, the
 * container and everything in it end, and the daemon removes it, runner or no runner. The margin
 * outlasts the runner's bounded path (docker kill 10 s + the check 10 s + the reap 15 s + its
 * close 5 s + the 1 s tick). Chosen by hand on 2026-12-03, unmeasured. */
export const DEADLINE_MARGIN_S = 60;
export const DEADLINE_KILL_S = 10;
/** The container's first process stays bash (it reaps the orphans a run leaves, which timeout,
 * waiting only for its own child, would not): it runs the command under GNU timeout in the
 * FOREGROUND, so the command's signals, stdio and exit status are as before, and exits with
 * timeout's status (not exec'd: the trailing `exit` keeps bash as the first process). Whether the
 * backstop fired is decided by the RUNNER's clock, never by the command's output (reviewer, #183
 * note 12): see `runRecorded`. */
export function deadlineArgv(seconds, argv) {
  return ['/usr/bin/bash', '-c', `/usr/bin/timeout --kill-after=${DEADLINE_KILL_S}s "$1s" "\${@:2}"; rc=$?; exit "$rc"`, 'deadline', String(seconds), ...argv];
}
export function underDeadline(limitMin, argv) {
  return deadlineArgv(limitMin * 60 + DEADLINE_MARGIN_S, argv);
}
export const GRACE_MS = 120_000;
export const REPEAT_MS = 300_000;
/** How long a command may outlive the limit's stop before the runner kills it (chosen by hand on
 * 2026-12-03, unmeasured: `docker run` returns within a second of a kill on this host). */
export const REAP_MS = 15_000;
/** After the reap, how long its streams may take to close before the run is finalised anyway. */
export const CLOSE_MS = 5_000;
const SUMMARY = [/^ℹ duration_ms \d/u, /^# duration_ms \d/u, /^test result: (ok|FAILED)\. /u];

/** The two guards as one pure state, driven by output lines and clock ticks (ms). `tick` answers
 * what is due now: `say` (whole minutes since the rows finished) and/or `limit`. */
export function rowsWatch({ start, graceMs = GRACE_MS, repeatMs = REPEAT_MS, limitMs }) {
  let armed = null, next = null, limited = false;
  return {
    line(text, at) {
      // eslint-disable-next-line no-control-regex
      const plain = text.replace(/\x1b\[[0-9;]*m/gu, '').trim();
      if (SUMMARY.some((r) => r.test(plain))) { armed = at; next = at + graceMs; }
      else if (plain !== '') { armed = null; next = null; }
    },
    tick(at) {
      const due = {};
      if (armed !== null && at >= next) { due.say = Math.floor((at - armed) / 60_000); next += repeatMs; }
      if (!limited && at - start >= limitMs) { limited = true; due.limit = true; }
      return due;
    },
    rowsFinished: () => armed,
  };
}

/** A prepared set's receipt (board #143 round 2, reviewer note 27): `--ro` is NOT a general mount.
 * The prepare writes this file inside the stage before the rename, `{ kind, key }` with `key` the
 * set's own name; the door mounts only a directory whose receipt names it. The self-check's list
 * was written for a runner that mounted nothing of the host: it does not name the places where
 * this user's live sockets sit outside the home (/tmp/tmux-<uid>, /run/user/<uid>), and read-only
 * does not stop a connect. An ACCIDENT guard of #137's kind: a receipt forged on purpose is no
 * barrier, as whoever forges it can start docker himself. */
export const RECEIPT = '.teammux-prepared-set';

/** Why a REAL directory is not a prepared set, or null. */
export function receiptRefusal(real) {
  const name = basename(real);
  let r = null;
  try { r = JSON.parse(readFileSync(join(real, RECEIPT), 'utf8')); } catch { r = null; }
  if (!r || typeof r.kind !== 'string' || typeof r.key !== 'string') {
    return `${real} has no prepared-set receipt (${RECEIPT}); --ro mounts only a set the prepare made: run pnpm run check:mac`;
  }
  if (r.key !== name) return `${real}: its receipt is for ${r.key}, not ${name}; --ro mounts only a set the prepare made: run pnpm run check:mac`;
  return null;
}

/** Why a REAL path may not be mounted, or null. The lists are the ones the
 * container's self-check is built from, so a mount is refused here, before
 * docker, exactly where the self-check would see it: inside or containing a
 * forbidden path (the home's protected entries, the app's config and socket
 * dirs, the checkout's .tmm), containing an ancestor of the worktree ('/'
 * included), or inside an ancestor beside the way down (another project,
 * another worktree, the checkout's own files). Inside this worktree is fine. */
export function roRefusal(real, { forbidden, chain, worktree }) {
  const within = (p, dir) => p === dir || p.startsWith(dir === '/' ? '/' : `${dir}/`);
  if (real === '/') return `${real} is the root`;
  for (const f of forbidden) {
    if (within(real, f)) return `${real} is inside ${f}, which the runner hides`;
    if (within(f, real)) return `${real} contains ${f}, which the runner hides`;
  }
  if (within(real, worktree)) return null;
  for (const [dir, allowed] of chain) {
    if (within(dir, real)) return `${real} contains ${dir}, an ancestor of the worktree`;
    if (within(real, dir)) {
      const name = real.slice(dir.length + 1).split('/')[0];
      if (!allowed.includes(name)) return `${real} is beside the way down in ${dir} (${name}), which the runner hides`;
    }
  }
  return null;
}

// ── Board #119: every run writes its evidence under its own run id ──────────
// The incident (reviewer's retro on #117, note 51): the only log of a failing
// restore_run::l10 run was a file the caller redirected to, and the next run's
// redirect overwrote it; the cause could never be established. So the runner
// itself keeps each run's evidence, in a directory nobody reuses.

/** `<UTC second>-<8 hex>`: two runs in the same second get two ids. */
export function newRunId({ now = new Date(), bytes = randomBytes(4) } = {}) {
  return `${now.toISOString().replace(/[-:]/gu, '').replace(/\.\d+Z$/u, 'Z')}-${Buffer.from(bytes).toString('hex')}`;
}

/** `iso-<worktree dir>-<run id>`, the worktree part reduced to docker's name characters. */
export function containerName(worktree, runId) {
  const w = basename(worktree).replace(/[^a-zA-Z0-9_.-]/gu, '-').replace(/^[^a-zA-Z0-9]+/u, '') || 'worktree';
  return `iso-${w}-${runId}`;
}

/** The cargo job count inside the runner: the caller's CARGO_BUILD_JOBS when it is a count (1 to
 * 9999), 2 when unset; anything else refuses (its value is not printed). */
export function cargoJobs(env = process.env) {
  const v = env.CARGO_BUILD_JOBS;
  if (v === undefined) return '2';
  if (!/^[1-9][0-9]{0,3}$/u.test(v)) throw new Refusal('CARGO_BUILD_JOBS is set but is not a job count (1 to 9999); unset it for the default of 2');
  return v;
}

/** A `latest` the runner made: a link whose target has the run-id shape newRunId makes, a sibling
 * `<UTC stamp>-<8 hex>` (the run's dir may since have been removed by hand). A link to any other
 * name (`latest -> previous.log`) is not the runner's (leader, #119 note 15). */
const RUN_ID_SHAPE = /^\d{8}T\d{6}Z-[0-9a-f]{8}$/u;
const ownLink = (target) => typeof target === 'string' && RUN_ID_SHAPE.test(target);

/** `<worktree>/temp/runs/<runId>/`, made EXCLUSIVELY, and `latest` pointed at it. ONE identity for
 * the runs directory (board #119 F2, #143's ruling 22 applied to this writer): the worktree is
 * resolved once; `temp` and `temp/runs`, where they exist, must BE those directories inside it
 * (not a link elsewhere), checked before any write; every write uses the resolved path. `latest`
 * is replaced only when it is absent or the runner's own link (F1); anything else there refuses,
 * untouched. An existing or unmakeable run dir refuses: no run without its evidence. */
export function makeRunDir(worktree, runId) {
  let wt;
  try { wt = realpathSync(worktree); } catch (e) { throw new Refusal(`the worktree ${worktree} cannot be resolved (${e?.code ?? e}); no run without its evidence`); }
  const temp = join(wt, 'temp'), runs = join(temp, 'runs'), latest = join(runs, 'latest');
  for (const p of [temp, runs]) {
    let st = null;
    try { st = lstatSync(p); } catch { /* absent: made below, inside wt */ }
    if (st && (!st.isDirectory() || realpathSync(p) !== p)) throw new Refusal(`${p} resolves outside the worktree or is not a directory; the run's evidence stays inside ${wt}: nothing written`);
  }
  let link = null;
  try { const st = lstatSync(latest); link = st.isSymbolicLink() ? readlinkSync(latest) : ''; } catch { /* absent */ }
  if (link !== null && !ownLink(link)) throw new Refusal(`${latest} exists and latest is not the runner's own link; move it away (nothing was written)`);
  const dir = join(runs, runId);
  try {
    if (!existsSync(temp)) mkdirSync(temp);
    if (!existsSync(runs)) mkdirSync(runs);
    if (realpathSync(runs) !== runs) throw Object.assign(new Error('moved'), { code: 'ESCAPED' });
    mkdirSync(dir);
  } catch (e) {
    throw new Refusal(`the run directory ${dir} cannot be made (${e?.code ?? e}); no run without its evidence`);
  }
  const tmp = join(runs, `.latest-${runId}`);
  try {
    symlinkSync(runId, tmp);
    renameSync(tmp, latest);
  } catch (e) {
    rmSync(tmp, { force: true });
    throw new Refusal(`${latest} could not be pointed at ${runId} (${e?.code ?? e}); it must be the runner's own link`);
  }
  return dir;
}

const writeMeta = (dir, meta) => {
  const tmp = join(dir, '.meta.json.tmp');
  writeFileSync(tmp, `${JSON.stringify(meta, null, 2)}\n`);
  renameSync(tmp, join(dir, 'meta.json'));
};

/** Run `cmd args` with its stdout and stderr TEED: each chunk goes to the caller's own stream
 * (so a redirect or a pipe sees what it always saw) and, in arrival order, to ONE file,
 * `<dir>/output.log` (the run as a terminal would have shown it; which stream a line came from is
 * not kept). `meta.json` is written before the start (`finished: false`) and again at the end
 * with the exit; a run killed in between keeps its partial log and says it did not finish. The
 * caller's `meta` holds NAMES only (the environment's names, never its values). Resolves to the
 * command's exit code. `log` lets the caller write its own lines (the runner's) into the file.
 * `watch` (board #183) adds the two guards: `{ limitMin, stop, name, graceMs?, repeatMs?, reapMs?, clock? }`.
 * `stop()` ends the run at the limit and returns `{ removed, says }` (removed: CONFIRMED that no
 * container is left). `clock` is `{ now(), every(ms, fn) -> cancel }`, injected by a test so no row
 * waits real minutes. The deadline bounds the RUNNER too (reviewer, #183 note 6): a command that
 * has not exited `reapMs` after the stop (a docker client still attached to a container the stop
 * could not remove) is killed and the run is finalised once, with LIMIT_EXIT. */
export function runRecorded(cmd, args, { dir, meta = {}, out = process.stdout, err = process.stderr, log = null, watch = null } = {}) {
  const fd = log ?? openSync(join(dir, 'output.log'), 'wx');
  const clock = watch?.clock ?? { now: Date.now, every: (ms, fn) => { const t = setInterval(fn, ms); return () => clearInterval(t); } };
  const startedAt = clock.now();
  const started = { ...meta, ...(watch ? { limit_min: watch.limitMin } : {}), start: new Date(startedAt).toISOString(), finished: false };
  writeMeta(dir, started);
  let ended = false;
  const say = (line) => { if (ended) return; writeSync(fd, `${line}\n`); err.write(`${line}\n`); };
  return new Promise((done) => {
    const child = spawn(cmd, args, { stdio: ['inherit', 'pipe', 'pipe'] });
    const rows = watch ? rowsWatch({ start: startedAt, graceMs: watch.graceMs, repeatMs: watch.repeatMs, limitMs: watch.limitMin * 60_000 }) : null;
    // Each stream cut into lines for the watch; a line split across chunks is joined first.
    const lines = (rest = '') => (b) => { if (!rows) return; const parts = (rest + b.toString('utf8')).split('\n'); rest = parts.pop(); for (const l of parts) rows.line(l, clock.now()); };
    const [outLines, errLines] = [lines(), lines()];
    // The evidence first, then the caller's stream: what a caller has seen is already in the log.
    // After the run is finalised (a reaped client), late bytes are dropped: the log is closed.
    child.stdout.on('data', (b) => { if (ended) return; writeSync(fd, b); out.write(b); outLines(b); });
    child.stderr.on('data', (b) => { if (ended) return; writeSync(fd, b); err.write(b); errLines(b); });
    let limit = null; // { at, finished, removed, says, reaped, killed, alreadyExited }
    let exited = null; // the child's own 'exit' event: { code, signal }
    const cancel = rows ? clock.every(1000, () => {
      const now = clock.now();
      const due = rows.tick(now);
      if (due.say !== undefined) say(`[isolated] the rows finished ${due.say} minutes ago and the process is still up (container ${watch.name ?? 'none'})`);
      if (due.limit) {
        let r;
        try { r = watch.stop(); } catch (e) { r = { removed: false, says: `the stop failed (${e?.message ?? e})` }; }
        // The reap's clock starts when the stop RETURNS, so '15 s after the stop' is what happened
        // however long the cleanup took (validator, #183 note 32).
        limit = { at: now, stopped: clock.now(), finished: rows.rowsFinished(), removed: r.removed === true, says: r.says, reaped: false };
      } else if (limit && !limit.reaped && now - limit.stopped >= (watch.reapMs ?? REAP_MS)) {
        // The client outlived the stop: end it, then let its streams close so the LIMIT line comes
        // after its last byte; past CLOSE_MS more the run is finalised anyway.
        // Only what is OBSERVED is said (ruling 183-5): a client that already exited (its pipes held
        // by a process it left) is not killed, and the kill's own answer is recorded.
        limit.reaped = now;
        if (exited) limit.alreadyExited = true;
        else { try { limit.killed = child.kill('SIGKILL'); } catch { limit.killed = false; } }
      } else if (limit?.reaped && now - limit.reaped >= CLOSE_MS) {
        end(exited?.code ?? null, exited?.signal ?? null); // a signal only as the child's own exit reported it
      }
    }) : () => {};
    const end = (code, signal, error) => {
      if (ended) return; // a failed spawn emits 'error' and then 'close': one finalisation (board #119 F3)
      cancel();
      const finished = limit ? limit.finished : rows?.rowsFinished() ?? null;
      // The backstop ended it: by the runner's own clock the command closed at or after its time,
      // with timeout's status (124, or 137 after the KILL). A command's own 124 before then, or its
      // own words on stderr, is an ordinary exit.
      const deadline = !limit && rows !== null && clock.now() - startedAt >= watch.limitMin * 60_000 + DEADLINE_MARGIN_S * 1000 && (code === 124 || code === 137);
      const exit = limit || deadline ? LIMIT_EXIT : code ?? 1;
      if (limit) {
        // Written at the finalisation, after the command's own output: the run's LAST line.
        const seen = limit.finished === null ? 'no test summary was its last output' : `the rows had finished ${Math.floor((limit.at - limit.finished) / 60_000)} minutes ago`;
        const after = `${Math.round((watch.reapMs ?? REAP_MS) / 1000)} s after the stop`;
        const client = !limit.reaped ? ''
          : limit.alreadyExited ? `; the docker client had exited, but a process it left still held its pipes ${after}; the runner released them`
          : limit.killed ? `; the docker client had not exited ${after} and was killed`
          : `; the docker client had not exited ${after}, and the kill did not succeed; the runner released its pipes`;
        say(`[isolated] LIMIT: the run reached its limit of ${watch.limitMin} min; ${seen}; ${limit.says}${client}`);
      } else if (deadline) {
        say(`[isolated] LIMIT: the in-container deadline (${watch.limitMin} min + ${DEADLINE_MARGIN_S} s) ended the command before the runner's own limit did (exit ${code})`);
      }
      ended = true;
      // Let go of the command's pipes: a descendant that still holds their write ends must not keep
      // this process (and its heavy-slot) alive after the run is finalised (reviewer, #183 note 19).
      child.stdout?.destroy();
      child.stderr?.destroy();
      closeSync(fd);
      writeMeta(dir, {
        ...started, end: new Date(clock.now()).toISOString(), finished: true, exit,
        ...(rows ? { rows_finished: finished === null ? null : new Date(finished).toISOString() } : {}),
        ...(limit ? { ended_by: 'limit', container_check: limit.says, container_removed: limit.removed, client_killed: limit.killed === true } : deadline ? { ended_by: 'deadline' } : {}),
        ...(signal ? { signal } : {}), ...(error ? { error } : {}),
      });
      done(exit);
    };
    child.on('error', (e) => end(null, null, e.message));
    child.on('exit', (code, signal) => { exited = { code, signal }; });
    child.on('close', (code, signal) => end(code, signal));
  });
}

/** The limit's stop for a docker run (board #183): kill the container by name (it was started with
 * --rm, so docker removes it), then check that no container with the run's label is left. Every
 * docker call is bounded (DOCKER_CALL_MS): a hung daemon is a failed check, never a removal.
 * `removed` is true only when a check that SUCCEEDED listed nothing. */
export const DOCKER_CALL_MS = 10_000;
/** A docker call bounded for real: past `ms` the helper is SIGKILLed (spawnSync's default TERM can
 * be ignored, and is then waited for; reviewer, #183 note 19). */
export const boundedCall = (cmd) => (a, ms) => spawnSync(cmd, a, { encoding: 'utf8', timeout: ms, killSignal: 'SIGKILL' });
export function stopContainer(run, docker = boundedCall('docker'), pause = () => spawnSync('sleep', ['0.2']), now = Date.now) {
  const why = (r) => (r.error ? r.error.code ?? r.error.message : (r.stderr ?? '').trim() || `exit ${r.status}`);
  const killed = docker(['kill', run.name], DOCKER_CALL_MS);
  const killedSays = killed.status === 0 && !killed.error ? `docker kill ${run.name}` : `docker kill ${run.name} failed (${why(killed)})`;
  // `docker kill` returns once the signal is sent; --rm's removal follows. Re-read for at most
  // CHECK_MS in total; exactly one of three answers, never "gone" for a check that failed.
  const until = now() + CHECK_MS;
  let ids = null;
  for (;;) {
    // ONE clock read decides each re-read (reviewer, #183 note 39): what is left of CHECK_MS. None
    // left, no call, and the answer is the last read's; otherwise the call gets exactly that, and a
    // timed-out call is SIGKILLed.
    const budget = until - now();
    if (budget <= 0) {
      return ids ? { removed: false, says: `${killedSays}; LEFT ${ids.join(' ')} (labelled teammux.run=${run.id})` }
        : { removed: false, says: `${killedSays}; the check could not be made within its ${CHECK_MS} ms budget` };
    }
    const left = docker(['ps', '-a', '-q', '--filter', `label=teammux.run=${run.id}`], budget);
    if (left.status !== 0 || left.error) return { removed: false, says: `${killedSays}; the check could not be made (${why(left)})` };
    ids = left.stdout.trim().split('\n').filter(Boolean);
    if (ids.length === 0) return { removed: true, says: `${killedSays}; the container is confirmed gone (no container labelled teammux.run=${run.id})` };
    pause();
  }
}
export const CHECK_MS = 10_000;

export async function main(argv = process.argv.slice(2)) {
  let parsed;
  try { parsed = parseArgs(argv); } catch (e) {
    if (!(e instanceof Refusal)) throw e;
    console.error(`[isolated] REFUSED before docker: ${e.message}`);
    return 2;
  }
  const { command, readOnly, limitMin } = parsed;
  if (command.length === 0) {
    console.error('usage: node scripts/isolated.mjs [--ro <dir>]… [--limit <minutes>] -- <command…>   (run from the worktree under test)');
    return 2;
  }
  let t;
  try {
    t = target();
  } catch (e) {
    if (!(e instanceof Refusal)) throw e;
    console.error(`[isolated] REFUSED before docker: ${e.message}`);
    return 97;
  }
  const { worktree, common, own, main: checkout } = t;
  const install = installRefusal({ worktree });
  if (install) {
    console.error(`[isolated] REFUSED before docker: ${install}`);
    return 97;
  }
  const home = homedir();
  for (const p of [join(home, '.cargo', 'bin'), join(home, '.rustup')]) {
    if (!existsSync(p)) { console.error(`[isolated] missing toolchain dir ${p}`); return 2; }
  }
  const forbidden = [
    ...forbiddenPaths({ home, worktree }),
    ...['.tmm', '.tmm/agents', '.tmm/uploads', '.tmm/teams'].map((p) => join(checkout, p)),
  ];
  const chain = ancestry(worktree, checkout);
  // Each --ro, by its real path, against the self-check's own lists, also by real path.
  const realOf = (p) => { try { return realpathSync(p); } catch { return p; } };
  const hidden = [...new Set([...forbidden, ...forbidden.map(realOf)])];
  for (const dir of readOnly) {
    const why = roRefusal(dir, { forbidden: hidden, chain, worktree }) ?? receiptRefusal(dir);
    if (why) { console.error(`[isolated] REFUSED before docker: --ro ${why}`); return 97; }
  }
  let node, jobs;
  try {
    node = nodeRuntime({ execPath: realpathSync(process.execPath) });
    jobs = cargoJobs();
  } catch (e) {
    if (!(e instanceof Refusal)) throw e;
    console.error(`[isolated] REFUSED before docker: ${e.message}`);
    return 97;
  }
  // The run's own directory, last of the doors and before docker: no run without its evidence.
  const id = newRunId();
  let dir;
  try { dir = makeRunDir(worktree, id); } catch (e) {
    if (!(e instanceof Refusal)) throw e;
    console.error(`[isolated] REFUSED before docker: ${e.message}`);
    return 97;
  }
  const run = { id, dir, name: containerName(worktree, id) };
  ensureImage();
  const args = dockerArgs({
    worktree, gitDirs: { common, own }, uid: process.getuid(), gid: process.getgid(), home,
    forbidden, chain, command, node, readOnly, run, jobs, limitMin,
  });
  const log = openSync(join(dir, 'output.log'), 'wx');
  const say = (line) => { writeSync(log, `${line}\n`); process.stderr.write(`${line}\n`); };
  say(`[isolated] ${worktree}: --network none, private HOME/XDG/TMPDIR, only the worktree writable${readOnly.length ? `; read-only: ${readOnly.join(', ')}` : ''}`);
  say(`[isolated] run ${id}: container ${run.name}, evidence in ${dir}`);
  const git = (...a) => spawnSync('git', a, { cwd: worktree, encoding: 'utf8' });
  let load = null;
  try { load = readFileSync('/proc/loadavg', 'utf8').split(' ').slice(0, 3).join(' '); } catch { /* not Linux */ }
  return runRecorded('docker', args, {
    dir, log, watch: { limitMin, name: run.name, stop: () => stopContainer(run) },
    meta: {
      run: id, container: run.name, worktree,
      head: git('rev-parse', 'HEAD').stdout?.trim() || null,
      dirty: (git('status', '--porcelain').stdout ?? '').trim() !== '',
      command, readOnly, env: Object.keys(containerEnv({ node, run, jobs })), load,
    },
  });
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname)) {
  main().then((code) => { process.exitCode = code; });
}
