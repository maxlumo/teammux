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
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, readlinkSync, realpathSync, statSync } from 'node:fs';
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

/** The `docker run` argv for `command` on `worktree`. Pure, for the test. */
export function dockerArgs({ worktree, gitDirs, uid, gid, home = homedir(), forbidden, chain = [], command, node = SYSTEM_NODE, readOnly = [] }) {
  const ro = (p, at = p) => ['-v', `${p}:${at}:ro`];
  const rw = (p) => ['-v', `${p}:${p}`];
  const args = [
    'run', '--rm', '--network', 'none', '--user', `${uid}:${gid}`,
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
  const env = {
    HOME: '/tmp/home', XDG_CONFIG_HOME: '/tmp/home/.config', XDG_DATA_HOME: '/tmp/home/.local/share',
    XDG_STATE_HOME: '/tmp/home/.local/state', TMPDIR: '/tmp', CARGO_HOME: '/tmp/cargo-home',
    RUSTUP_HOME: '/opt/rustup', PATH: `${node.links ? `${NODE_BIN}:` : ''}/tmp/cargo-home/bin:/usr/local/bin:/usr/bin:/bin`, LANG: 'C.UTF-8',
  };
  for (const [k, v] of Object.entries(env)) args.push('-e', `${k}=${v}`);
  args.push('-w', worktree, IMAGE, '/usr/bin/bash', '-c', selfCheck(forbidden, chain, node), 'isolated', ...command);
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
 * a dangling link, a loop) refuses. With no `--`, every word is the command. */
export function parseArgs(argv) {
  const at = argv.indexOf('--');
  if (at === -1) return { readOnly: [], command: argv };
  const readOnly = [];
  const own = argv.slice(0, at);
  for (let i = 0; i < own.length; i += 1) {
    if (own[i] !== '--ro') throw new Refusal(`unknown option ${own[i]} before --; the runner's only option is --ro <dir>`);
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
  return { readOnly, command: argv.slice(at + 1) };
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

export function main(argv = process.argv.slice(2)) {
  let parsed;
  try { parsed = parseArgs(argv); } catch (e) {
    if (!(e instanceof Refusal)) throw e;
    console.error(`[isolated] REFUSED before docker: ${e.message}`);
    return 2;
  }
  const { command, readOnly } = parsed;
  if (command.length === 0) {
    console.error('usage: node scripts/isolated.mjs [--ro <dir>]… -- <command…>   (run from the worktree under test)');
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
  let node;
  try {
    node = nodeRuntime({ execPath: realpathSync(process.execPath) });
  } catch (e) {
    if (!(e instanceof Refusal)) throw e;
    console.error(`[isolated] REFUSED before docker: ${e.message}`);
    return 97;
  }
  ensureImage();
  const args = dockerArgs({
    worktree, gitDirs: { common, own }, uid: process.getuid(), gid: process.getgid(), home,
    forbidden, chain, command, node, readOnly,
  });
  console.error(`[isolated] ${worktree}: --network none, private HOME/XDG/TMPDIR, only the worktree writable${readOnly.length ? `; read-only: ${readOnly.join(', ')}` : ''}`);
  const r = spawnSync('docker', args, { stdio: 'inherit' });
  return r.status ?? 1;
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname)) {
  process.exitCode = main();
}
