// Board #258 (c), rulings 258-K1, K2, K3: the kiro-ctx check run INERT on kiro-v3's road (stand-in tmm, kiro-cli, tmux
// and ps first on PATH, a fixture store; nothing real is reached: no gateway, no tmux server, no key), its export's
// grammar, and every door of the runner that selects by the check's name.
import './test-git-env.mjs'; // first: no inherited GIT_ variable reaches this file's git (board #253)
import assert from 'node:assert/strict';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { spawn, spawnSync } from 'node:child_process';
import test from 'node:test';
import { CTX_TEMPLATES, FIELDS, TEMPLATES, grammar, stepNames } from '../docker/live/kiro-export.mjs';
import { KEYED_KIRO, liveRunArgs, lineFilter, needOf, positions, preflightOf, prefixOf, scriptsOf, sharedState, stageOf, vocabulary } from './live-docker.mjs';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
const KV3 = join(repoRoot, 'docker/live/kiro-v3.sh');
const KCTX = join(repoRoot, 'docker/live/kiro-ctx.sh');
const AGENT_IDLE = join(repoRoot, 'docker/live/agent-idle.sh');
const EXPORT = join(repoRoot, 'docker/live/kiro-export.mjs');

// The stand-ins. Each records its call and the step it ran in. Per agent <a> (kc3, kc2), by environment:
//   KCTX_PS_<a>      the engine its kiro-cli chat process names (v2, v3, none, two: one child each of v2 and v3)
//   KCTX_LAUNCH_<a>  the engine of its recorded launch line
//   KCTX_ECHO_<a>    what its prompt hook records for the post: exact, changed-mid, changed-start, none, two, warn
//   KCTX_SETTLE_<a>  gone (no delivery row left) or stay
//   KCTX_REPORT      the agent the room holds an unconfirmed report for
//   KCTX_FAIL        spawn-<a>, ready-<a>, post-<a>, log (every room read fails), nodb-<a> (the store is gone after the post)
//   KCTX_WRAP=1      the chat process is a wrapper with no engine flag, its child names the engine
//   KCTX_BADVER=1    kiro-cli --version prints no version
//   KCTX_NOPROJECT=1 the post removes the live project's row (the session cannot be read)
//   KCTX_VERFAIL     kiro-cli --version fails (exit 1) once a pane exists: err, a number in its words on stderr; out,
//                    a version on stdout
// Every post also writes two delivery rows the product's pending does not count (a held one; another session's).
const STAND_INS: Record<string, string> = {
  tmm: `#!/bin/bash
a="$*"; echo "\${KV3_STEP:-unset} tmm \${a//$'\n'/ }" >>"$KV3_ACTIONS"
db="$HOME/.config/teammux/state.db"
dflt() { [ "$1" = kc2 ] && echo v2 || echo v3; }
case "$1" in
  spawn) a=$2; [ "\${KCTX_FAIL:-}" = "spawn-$a" ] && exit 3; echo "$a" >>"$KV3_PANES"
    v="KCTX_LAUNCH_$a"; mkdir -p "$KV3_WS/.tmm/agents/$a"; printf '{"cmd":"kiro-cli chat --%s --trust-all-tools"}' "\${!v:-$(dflt "$a")}" >"$KV3_WS/.tmm/agents/$a/launch.json" ;;
  agent) [ "$2" = list ] && { printf '{"panes":"ok","agents":['; s=""; while read -r a; do st=idle; [ "\${KCTX_FAIL:-}" = "ready-$a" ] && st=running; printf '%s{"name":"%s","state":"%s"}' "$s" "$a" "$st"; s=,; done < <(cat "$KV3_PANES" 2>/dev/null); printf ']}\\n'; } ;;
  send) body=$4; a=\${body#@}; a=\${a%% *}; [ "\${KCTX_FAIL:-}" = "post-$a" ] && exit 3
    e="KCTX_ECHO_$a"; s="KCTX_SETTLE_$a"
    "$KCTX_PY" - "$db" "$a" "$body" "\${!e:-exact}" "\${!s:-gone}" <<'PY'
import sqlite3, sys
db, a, body, mode, settle = sys.argv[1:]
typed = "[tmm chat 2026-12-14 09:00] human: " + body.replace("@", "\\uff20")
if mode == "changed-mid": typed = typed.replace("ctx 47%", "ctx 0%", 1)
if mode == "changed-start": typed = typed.replace("\\n[tmm chat", " [tmm chat", 1)
c = sqlite3.connect(db)
import os
if os.environ.get("KCTX_NOPROJECT"): c.execute("DELETE FROM projects")
rows = {"exact": 1, "changed-mid": 1, "changed-start": 1, "two": 2}.get(mode, 0)
for _ in range(rows): c.execute("INSERT INTO activity (win, kind, text) VALUES (?, 'prompt', ?)", (a, typed))
if mode == "warn": c.execute("INSERT INTO activity (win, kind, text) VALUES (?, 'warn', ?)", (a, "undelivered (x): " + body[:40]))
if settle == "stay": c.execute("INSERT INTO deliveries (session, win, held) VALUES ('live-s', ?, 0)", (a,))
# Rows outside the product's pending (a held row; another session's row): never counted.
c.execute("INSERT INTO deliveries (session, win, held) VALUES ('live-s', ?, 1)", (a,))
c.execute("INSERT INTO deliveries (session, win, held) VALUES ('other-s', ?, 0)", (a,))
c.commit()
PY
    [ "\${KCTX_FAIL:-}" = "nodb-$a" ] && rm -f "$db" ;;
  log) [ "\${KCTX_FAIL:-}" = log ] && exit 5; echo '[t] human: hello'; [ -n "\${KCTX_REPORT:-}" ] && echo "[t] tmm: [tmm] unconfirmed \${KCTX_REPORT} x" ;;
esac
exit 0
`,
  'kiro-cli': `#!/bin/bash
echo "\${KV3_STEP:-unset} kiro-cli $*" >>"$KV3_ACTIONS"
[ -n "\${KCTX_BADVER:-}" ] && { echo 'kiro-cli unknown'; exit 0; }
[ "\${KCTX_VERFAIL:-}" = err ] && [ -f "$KV3_PANES" ] && { echo 'version command failed: status 125' >&2; exit 1; }
[ "\${KCTX_VERFAIL:-}" = out ] && [ -f "$KV3_PANES" ] && { echo 'kiro-cli 3.10.1'; exit 1; }
echo 'kiro-cli 3.10.1'
`,
  tmux: `#!/bin/bash
echo "\${KV3_STEP:-unset} tmux $1" >>"$KV3_ACTIONS"
case "$1" in
  list-panes) w=""; [[ $* =~ window_name\\},([A-Za-z0-9_-]+) ]] && w=\${BASH_REMATCH[1]}; echo '%0 0'; [ -f "$KV3_PANES" ] && awk -v w="$w" '{print "%" NR " " ($1 == w ? 1 : 0)}' "$KV3_PANES" ;;
  capture-pane) echo 'kiro ready' ;;
  display) [[ $* =~ -t\\ %([0-9]+) ]] && echo $((4000 + BASH_REMATCH[1])) ;;
esac
exit 0
`,
  ps: `#!/bin/bash
n=0
while read -r a; do n=$((n + 1)); v="KCTX_PS_$a"; e=\${!v:-$([ "$a" = kc2 ] && echo v2 || echo v3)}
  echo "$((4000 + n)) 1 1 1 bash /work/live/.tmm/agents/$a/launch-$a.sh"
  case $e in
    none) echo "$((5000 + n)) $((4000 + n)) 1 1 /x/kiro-cli chat --trust-all-tools" ;;
    two) echo "$((5000 + n)) $((4000 + n)) 1 1 /x/kiro-cli chat --v2"; echo "$((6000 + n)) $((4000 + n)) 1 1 /x/kiro-cli chat --v3" ;;
    *) if [ -n "\${KCTX_WRAP:-}" ]; then echo "$((5000 + n)) $((4000 + n)) 1 1 /x/kiro-cli chat"; echo "$((6000 + n)) $((5000 + n)) 1 1 /x/kiro-cli-chat chat --$e"
       else echo "$((5000 + n)) $((4000 + n)) 1 1 /x/kiro-cli chat --$e --trust-all-tools"; fi ;;
  esac
done < <(cat "$KV3_PANES" 2>/dev/null)
echo "9 1 1 1 /x/kiro-cli chat --v2 (another tree)"
`,
};

const secretKey = () => randomBytes(30).toString('base64url');
const leaks = (text: string, key: string) => [key, ...Array.from({ length: Math.max(0, key.length - 11) }, (_, i) => key.slice(i, i + 12))].some((w) => text.includes(w));

// The wrapper stands for the stand-ins (tmm, kiro-cli, tmux, ps), python3 and node: each goes through ONE wrapper first
// on PATH; date, mkdir, cp, sed and grep run as themselves and have no case (258-K5 (4)): it records the call's STEP and its
// SITE (the tool and its first three arguments, each a base name if a path (no blank in it), cut at its first line end and to 40
// characters), runs the stand-in or the real binary, and, when KCTX_BREAK names that site, ends 1 after the genuine
// output. The stand-ins call the real python3 by its own path, so only the check's own calls are recorded.
const REAL_PY = spawnSync('bash', ['-c', 'command -v python3'], { encoding: 'utf8' }).stdout.trim();
const wrapper = (impl: string) => `#!/bin/bash
k=\${0##*/}; for a in "\${@:1:3}"; do a=\${a%%$'\\n'*}; case $a in *' '*) ;; */*) a=\${a##*/} ;; esac; k="$k \${a:0:40}"; done
printf '%s\\t%s\\n' "\${KV3_STEP:-}" "$k" >>"$KCTX_CALLS"
"${impl}" "$@"; r=$?
[ -n "\${KCTX_BREAK:-}" ] && [ "$k" = "$KCTX_BREAK" ] && exit 1
exit $r
`;

function setup(key: string, extra: Record<string, string>) {
  const t = mkdtempSync(join(tmpdir(), 'kctx-'));
  const bin = join(t, 'bin'), impl = join(t, 'impl'), cfg = join(t, 'home/.config/teammux');
  mkdirSync(bin); mkdirSync(impl); mkdirSync(cfg, { recursive: true });
  for (const [name, body] of Object.entries(STAND_INS)) { writeFileSync(join(impl, name), body); chmodSync(join(impl, name), 0o755); }
  for (const [name, real] of [...Object.keys(STAND_INS).map((n) => [n, join(impl, n)]), ['python3', REAL_PY], ['node', process.execPath]]) { writeFileSync(join(bin, name), wrapper(real)); chmodSync(join(bin, name), 0o755); }
  writeFileSync(join(cfg, 'config.toml'), 'kiro_engine = "v3"\n');
  const made = spawnSync(REAL_PY, ['-c', 'import sqlite3, sys; c = sqlite3.connect(sys.argv[1]); c.execute("CREATE TABLE activity (id INTEGER PRIMARY KEY, win TEXT, kind TEXT, text TEXT)"); c.execute("CREATE TABLE deliveries (id INTEGER PRIMARY KEY, session TEXT, win TEXT, held INTEGER)"); c.execute("CREATE TABLE projects (name TEXT, session TEXT)"); c.execute("INSERT INTO projects VALUES (\'live\', \'live-s\')"); c.commit()', join(cfg, 'state.db')]);
  assert.equal(made.status, 0, 'the fixture store');
  const env = { PATH: `${bin}:/usr/bin:/bin`, HOME: join(t, 'home'), K: key, cfg, KCTX_PY: REAL_PY, KV3_OUT: join(t, 'out'), KV3_WS: join(t, 'ws'), KV3_POLL: '0.1', KCTX_READY: '2', KCTX_BOUND: '1', KV3_ACTIONS: join(t, 'actions.log'), KV3_PANES: join(t, 'panes'), KCTX_CALLS: join(t, 'calls.log'), ...extra };
  const args = ['-c', 'set -euo pipefail; check=kiro-ctx; KIRO_KEY=$K; unset K; start_gateway() { :; }; . "$1"; . "$0"', KV3, AGENT_IDLE];
  const finish = (r: { status: number | null; stdout: string; stderr: string }) => {
    const read = (f: string) => (existsSync(f) ? readFileSync(f, 'utf8') : '');
    const result = { status: r.status, stdout: r.stdout, stderr: r.stderr, lines: r.stdout.trim().split('\n'), actions: read(env.KV3_ACTIONS).trim().split('\n').filter(Boolean), calls: read(env.KCTX_CALLS).trim().split('\n').filter(Boolean).map((l) => { const [step, site] = l.split('\t'); return { step, site }; }) };
    rmSync(t, { recursive: true, force: true });
    return result;
  };
  return { env, args, finish };
}
function inert(key: string, extra: Record<string, string> = {}) {
  const { env, args, finish } = setup(key, extra);
  return finish(spawnSync('bash', args, { env, encoding: 'utf8' }));
}
function inertAsync(key: string, extra: Record<string, string>): Promise<ReturnType<typeof inert>> {
  const { env, args, finish } = setup(key, extra);
  return new Promise((done) => {
    const c = spawn('bash', args, { env });
    let stdout = '', stderr = '';
    c.stdout.on('data', (d) => { stdout += d; }); c.stderr.on('data', (d) => { stderr += d; });
    c.on('close', (status) => done(finish({ status, stdout, stderr })));
  });
}
const GRAMMAR = grammar(stepNames(readFileSync(KCTX, 'utf8')), true);
const inGrammar = (l: string) => GRAMMAR.some((r: RegExp) => r.test(l)) || /^tripwire (\d+|unreadable)$/u.test(l);
const FAIL_LINE = 'live-check: kiro-ctx: FAIL: a step failed (its line is in the report)';
const sends = (actions: string[]) => actions.filter((a) => / tmm send /u.test(a));

test('kiro-ctx inert, clean: both engines measured-unchanged, every line in the grammar, no raw byte, the tripwire 0 (258-K1)', () => {
  const key = secretKey();
  const r = inert(key);
  assert.equal(r.status, 0, r.stdout);
  assert.deepEqual(r.lines.filter((l) => !inGrammar(l)), [], 'every exported line is a grammar line');
  for (const l of ['kiro-cli binary version before 3.10.1', 'kiro-cli binary version after-kc3 3.10.1', 'kiro-cli binary version after-kc2 3.10.1',
    'ctx kc3 engine asked v3 observed v3 launch line v3', 'ctx kc2 engine asked v2 observed v2 launch line v2', 'ctx kc3 wait ended row-gone',
    'ctx kc3 store read', 'ctx kc3 hook row found', 'ctx kc3 delivery row gone', 'ctx kc3 body exact', 'ctx kc3 product field at the prompt start absent',
    'ctx kc3 unconfirmed report none', 'ctx kc3 measured-unchanged', 'ctx kc2 body exact', 'ctx kc2 measured-unchanged']) assert.ok(r.lines.includes(l), `${l}\n${r.stdout}`);
  assert.equal(r.lines.at(-1), 'tripwire 0');
  assert.ok(!r.stdout.includes('kiro ready') && !r.stdout.includes('CTX-ECHO') && !r.stdout.includes('kiro-cli chat') && !leaks(r.stdout, key), 'no pane, no typed or hook text, no argv, no piece of the key');
  assert.equal(r.stderr, '');
  assert.deepEqual(r.actions.filter((l) => !/^\d+ /u.test(l)), [], 'no tmm, kiro-cli or tmux call outside a step');
  assert.equal(sends(r.actions).length, 2, 'two posts: one model turn per engine');
});

// Each row: its environment, and the exact lines it must print (mutant named in the row's label).
const ROWS: [string, Record<string, string>, string[], boolean][] = [
  ['the field at a LINE START changed (mutant: the body taken as exact without the judge)', { KCTX_ECHO_kc3: 'changed-start' }, ['ctx kc3 body changed', 'ctx kc3 measured-changed', 'ctx kc2 measured-unchanged'], true],
  ['the mid-line field changed', { KCTX_ECHO_kc3: 'changed-mid' }, ['ctx kc3 body changed', 'ctx kc3 measured-changed'], true],
  ['no prompt row and no report at the bound: no-echo, and the second engine is still measured (K3)', { KCTX_ECHO_kc3: 'none', KCTX_SETTLE_kc3: 'stay' }, ['ctx kc3 wait ended bound', 'ctx kc3 hook row absent', 'ctx kc3 no-echo: whether the hook fired is not shown by this run', 'ctx kc3 not-measured:no-echo', 'ctx kc2 measured-unchanged'], true],
  ['a warn-only row and no hook: no-echo, never a fired hook (K2 (2))', { KCTX_ECHO_kc2: 'warn', KCTX_SETTLE_kc2: 'stay' }, ['ctx kc2 hook row absent', 'ctx kc2 no-echo: whether the hook fired is not shown by this run', 'ctx kc2 not-measured:no-echo'], true],
  ['two prompt rows', { KCTX_ECHO_kc3: 'two' }, ['ctx kc3 hook row more-than-one', 'ctx kc3 not-measured:more-than-one-row'], true],
  ['exact and a report in the room', { KCTX_SETTLE_kc3: 'stay', KCTX_REPORT: 'kc3' }, ['ctx kc3 wait ended report', 'ctx kc3 unconfirmed report found', 'ctx kc3 measured-reported-unconfirmed'], true],
  ['exact, no report, the row still there at the bound', { KCTX_SETTLE_kc3: 'stay' }, ['ctx kc3 delivery row still-there', 'ctx kc3 not-measured:the-turn-did-not-settle', 'ctx kc2 measured-unchanged'], true],
  ['the room could not be read', { KCTX_FAIL: 'log' }, ['ctx kc3 unconfirmed report not-read', 'ctx kc3 not-measured:the-room-could-not-be-read'], true],
  ['the store gone after the post: not read, and the raw dump for the tripwire fails the run', { KCTX_FAIL: 'nodb-kc3' }, ['ctx kc3 store not-read', 'ctx kc3 not-measured:the-store-could-not-be-read', 'raw staging FAILED'], false],
  ['the binary version unreadable BEFORE the run: its step fails, nothing spawned, nothing posted (258-K5 (3))', { KCTX_BADVER: '1' }, ['step 3 versions-before FAILED exit 1', 'kiro-cli binary version before unreadable', 'ctx kc3 not-measured:not-run', 'ctx kc2 not-measured:not-run'], false],
  ['a wrapper with no flag over the chat process that names v3', { KCTX_WRAP: '1' }, ['ctx kc3 engine asked v3 observed v3 launch line v3', 'ctx kc3 measured-unchanged', 'ctx kc2 measured-unchanged'], true],
  // The engine pairs (258-K4 (1), the reviewer's table): the same wrong word twice is not the one asked; any other pair
  // is not a reading. A ps refusal spends no turn.
  ['kc3 on v2 by both readings: refused at its ps step, no turn spent, kc2 not run', { KCTX_PS_kc3: 'v2', KCTX_LAUNCH_kc3: 'v2' }, ['ctx kc3 engine asked v3 observed v2 launch line v2', 'ctx kc3 not-measured:the-engine-was-not-the-one-asked', 'ctx kc2 not-measured:not-run'], false],
  ['kc3 on none by both readings', { KCTX_PS_kc3: 'none', KCTX_LAUNCH_kc3: 'none' }, ['ctx kc3 engine asked v3 observed none launch line none', 'ctx kc3 not-measured:the-engine-was-not-the-one-asked'], false],
  ['kc3 observed v2, its launch line right (mutant: the agreement condition dropped)', { KCTX_PS_kc3: 'v2' }, ['ctx kc3 engine asked v3 observed v2 launch line v3', 'ctx kc3 not-measured:the-engine-could-not-be-read'], false],
  ['kc3 observed none, its launch line right', { KCTX_PS_kc3: 'none' }, ['ctx kc3 engine asked v3 observed none launch line v3', 'ctx kc3 not-measured:the-engine-could-not-be-read'], false],
  ['kc2 observed none, its launch line right', { KCTX_PS_kc2: 'none' }, ['ctx kc2 engine asked v2 observed none launch line v2', 'ctx kc2 not-measured:the-engine-could-not-be-read', 'ctx kc3 measured-unchanged'], false],
  ['the version command fails after the turn, a number in its error on stderr (the case the validator measured)', { KCTX_VERFAIL: 'err' }, ['kiro-cli binary version before 3.10.1', 'kiro-cli binary version after-kc3 unreadable', 'ctx kc3 not-measured:the-engine-could-not-be-read', 'ctx kc2 not-measured:the-engine-could-not-be-read'], true],
  ['the version command fails after the turn, a version on its stdout (mutant: its status not read)', { KCTX_VERFAIL: 'out' }, ['kiro-cli binary version before 3.10.1', 'kiro-cli binary version after-kc3 unreadable', 'ctx kc3 not-measured:the-engine-could-not-be-read', 'ctx kc2 not-measured:the-engine-could-not-be-read'], true],
  ['no project row: the pending count is not read, never 0', { KCTX_NOPROJECT: '1' }, ['ctx kc3 wait ended bound', 'ctx kc3 store not-read', 'ctx kc3 not-measured:the-store-could-not-be-read'], true],
  ['two engines in the tree: unreadable', { KCTX_PS_kc3: 'two' }, ['ctx kc3 engine asked v3 observed unreadable launch line v3', 'ctx kc3 not-measured:the-engine-could-not-be-read'], false],
  ['the launch line disagrees with the process', { KCTX_LAUNCH_kc3: 'v2' }, ['ctx kc3 engine asked v3 observed v3 launch line v2', 'ctx kc3 not-measured:the-engine-could-not-be-read'], false],
  ['the post failed', { KCTX_FAIL: 'post-kc3' }, ['ctx kc3 not-measured:the-line-was-not-sent', 'ctx kc2 not-measured:not-run'], false],
  ['the spawn failed', { KCTX_FAIL: 'spawn-kc3' }, ['ctx kc3 not-measured:did-not-start', 'ctx kc2 not-measured:not-run'], false],
  ['the ready wait failed', { KCTX_FAIL: 'ready-kc2' }, ['ctx kc3 measured-unchanged', 'ctx kc2 not-measured:did-not-start'], false],
];

for (const [label, env, want, passes] of ROWS) {
  test(`kiro-ctx inert: ${label}`, () => {
    const key = secretKey();
    const r = inert(key, env);
    for (const l of want) assert.ok(r.lines.includes(l), `${l}\n${r.stdout}`);
    for (const a of ['kc3', 'kc2']) assert.equal(r.lines.filter((l) => new RegExp(`^ctx ${a} (measured-|not-measured:)`, 'u').test(l)).length, 1, `${a}: one verdict`);
    assert.deepEqual(r.lines.filter((l) => !inGrammar(l) && l !== FAIL_LINE), [], 'grammar lines and the fixed sentence only');
    assert.equal(r.lines.at(-1), passes ? 'tripwire 0' : FAIL_LINE);
    assert.equal(r.status === 0, passes, `exit ${r.status}: a failed step, and only a failed step, ends non-zero`);
    assert.ok(!leaks(r.stdout, key) && r.stderr === '', 'no piece of the key, nothing on stderr');
    if (env.KCTX_PS_kc3 || env.KCTX_BADVER) assert.deepEqual(sends(r.actions), [], 'a refused engine, or no version before the run, spends no turn');
    if (/no-echo/u.test(want.join())) assert.ok(!r.lines.some((l) => /hook row found/u.test(l) && l.startsWith(`ctx ${env.KCTX_ECHO_kc3 ? 'kc3' : 'kc2'} `)), 'no hook is claimed');
  });
}

function exported(report: string, script = KCTX) {
  const dir = mkdtempSync(join(tmpdir(), 'kctxx-'));
  try {
    writeFileSync(join(dir, 'report.grammar'), report);
    const r = spawnSync(process.execPath, [EXPORT, dir, script], { env: { KIRO_KEY: secretKey(), PATH: '/usr/bin:/bin' }, encoding: 'utf8' });
    return { status: r.status, out: r.stdout };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}

test('kiro-ctx export: its own templates only; a kiro-v3 line refuses it, and a kiro-ctx line refuses kiro-v3', () => {
  const ok = exported('step 1 start-gateway ok\nctx kc3 measured-unchanged\n');
  assert.equal(ok.status, 0, ok.out);
  assert.equal(ok.out, 'step 1 start-gateway ok\nctx kc3 measured-unchanged\ntripwire 0\n');
  for (const line of ['mode turns', 'ctx lk3 measured-unchanged', 'ctx kc3 measured-maybe', 'ctx kc3 body exact ', 'step 1 spawn-lk3 ok', 'ctx kc3 hook row found: [tmm chat']) {
    const r = exported(`${line}\n`);
    assert.equal(r.status, 1, line);
    assert.equal(r.out, 'live-check: kiro-ctx: FAIL: the report holds a line outside its grammar: nothing is exported\n', line);
  }
  const v3 = exported('ctx kc3 measured-unchanged\n', KV3);
  assert.equal(v3.out, 'live-check: kiro-v3: FAIL: the report holds a line outside its grammar: nothing is exported\n');
});

test('kiro-ctx export: no template holds an open pattern outside the fields, and every step name is the rig\'s own word (226-12 (3))', () => {
  for (const t of CTX_TEMPLATES) {
    const fields = [...t.matchAll(/\{(\w+)\}/gu)].map((m) => m[1]);
    assert.ok(fields.every((f) => f in FIELDS || ['name', 'agent'].includes(f)), t);
    assert.doesNotMatch(t.replace(/\{\w+\}/gu, ''), /[\\+*.[\]{}]/u, `${t}: no open pattern outside its fields`);
  }
  assert.equal(CTX_TEMPLATES[0], TEMPLATES[1], 'the step template is kiro-v3\'s');
  const names = stepNames(readFileSync(KCTX, 'utf8'));
  assert.equal(names.length, 18, names.join());
  assert.ok(names.every((n) => /^[a-z0-9-]+$/u.test(n)));
});

test('kiro-ctx runner doors, by what the runner itself computes: its need, its staging, its keyless preflight, its run argv, its vocabulary and prefix (258-K1 (4), K4 (5))', () => {
  assert.ok(KEYED_KIRO.has('kiro-ctx') && KEYED_KIRO.has('kiro-v3') && KEYED_KIRO.size === 2);
  const env = { KIRO_API_KEY: 'k', UST_API_KEY: 'u', ANTHROPIC_AUTH_TOKEN: 'a' };
  const home = mkdtempSync(join(tmpdir(), 'kctx-home-'));
  try {
    mkdirSync(join(home, '.local/bin'), { recursive: true }); writeFileSync(join(home, '.local/bin/kiro-cli'), 'ELF');
    mkdirSync(join(home, '.codex')); writeFileSync(join(home, '.codex/config.toml'), 'x = 1\n');
    for (const check of ['kiro-ctx', 'kiro-v3']) {
      assert.deepEqual(needOf(check), ['KIRO_API_KEY'], `${check}: its need`);
      const stage = stageOf(check, home);
      assert.deepEqual(stage, [{ src: join(home, '.local/bin/kiro-cli'), dest: 'kiro/kiro-cli' }], `${check}: the binary alone, no credential file`);
      const pre = preflightOf({ image: 'i', env, check, stage });
      // The keyless preflight's WHOLE argument list (258-K5 (5)): no variable, no network, the binary alone, kiro-help.
      assert.deepEqual(pre, ['run', '--rm', '--init', '--log-driver', 'none', '--name', `tmm-live-${process.pid}`, '--network', 'none',
        '--mount', `type=bind,src=${join(home, '.local/bin/kiro-cli')},dst=/stage/kiro/kiro-cli,readonly`, '--entrypoint', 'timeout', 'i', '--kill-after=30s', '2700s', 'live-check', 'kiro-help'], `${check}: the preflight`);
      const { args, missing } = liveRunArgs({ image: 'i', env, need: needOf(check), check, stage, turns: true });
      assert.deepEqual(missing, []);
      const vars = args.filter((a: string, i: number) => args[i - 1] === '-e');
      assert.deepEqual(vars, check === 'kiro-v3' ? ['KIRO_API_KEY', 'TMM_KIRO_TURNS=1'] : ['KIRO_API_KEY'], `${check}: the key alone by name (kiro-v3's turns switch its own)`);
      assert.ok(!args.some((a: string) => a.includes('=k')), 'never the value');
      // 258-K8 (2): the runner's printed names are the ones this call passed, the key's name for a keyed check.
      assert.deepEqual(liveRunArgs({ image: 'i', env, need: needOf(check), check, stage }).passed, ['KIRO_API_KEY'], `${check}: the names passed`);
      assert.equal(args.at(-1), check);
      assert.equal(prefixOf(check), null);
    }
    assert.equal(preflightOf({ image: 'i', env, check: 'ctx-echo', stage: [] }), null, 'no preflight for a general check');
    assert.deepEqual(liveRunArgs({ image: 'i', env, check: 'ctx-echo' }).passed, ['UST_API_KEY', 'ANTHROPIC_AUTH_TOKEN'], 'a general check: the set names of the general list, in its order');
    assert.deepEqual(liveRunArgs({ image: 'i', env, check: 'kiro-help' }).passed, [], 'kiro-help: none');
    assert.ok(stageOf('ctx-echo', home).some((s: { dest: string }) => s.dest.startsWith('codex/')), 'a general check stages the credential files');
  } finally { rmSync(home, { recursive: true, force: true }); }
  assert.equal(positions(['kiro-ctx']).refused, null, 'a known check');
  assert.deepEqual(scriptsOf('kiro-ctx').slice(-3), ['docker/live/kiro-v3.sh', 'docker/live/kiro-ctx.sh', 'docker/live/kiro-export.mjs']);
  assert.deepEqual(scriptsOf('kiro-v3').slice(-2), ['docker/live/kiro-v3.sh', 'docker/live/kiro-export.mjs']);
  const sh = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  assert.ok(sh.includes('if [ "$check" = kiro-v3 ] || [ "$check" = kiro-ctx ]; then\n'), 'the keyed bootstrap');
  const docker = readFileSync(join(repoRoot, 'docker/validator/Dockerfile'), 'utf8');
  assert.match(docker, /^COPY docker\/live\/kiro-ctx\.sh docker\/live\/kiro_facts\.py \/usr\/local\/lib\/teammux-live\/$/mu);
});

test('kiro-ctx records pass the RUNNER\'s filter whole (its prefix and vocabulary), not only the export', () => {
  const r = inert(secretKey(), { KCTX_ECHO_kc3: 'none', KCTX_SETTLE_kc3: 'stay' });
  const vocab = vocabulary(scriptsOf('kiro-ctx').map((f) => readFileSync(join(repoRoot, f), 'utf8')));
  const out: string[] = [];
  const f = lineFilter({ prefix: prefixOf('kiro-ctx'), vocab, emit: (t: string) => out.push(t), state: sharedState() });
  f.push(r.stdout); f.end();
  assert.equal(out.join(''), r.stdout, 'nothing withheld');
  assert.equal(f.counts.tokens, 0);
});


// 258-K5 (4) with its precisions (note 217): THE GENERATED ROW. From ONE clean inert run, every SITE the check started
// a tool at (the wrapper's record: the tool and its first three arguments) is a case; in its case EVERY occurrence of
// that site ends 1 after its genuine output. Asserted for each: (1) the report is not the clean run's; (2) no agent
// whose fact the site fed (the agent its own arguments name; else the agent of each step it ran in, a run-level step
// or the facts after the steps feeding both)
// carries ANY measured word, measured-changed included (258-K6 (3)); (3) if the site ran in one of an agent's own steps, or a
// run-level one, BEFORE that agent's post, no post is recorded for that agent.
// tmm's ACTS are steps whose failure already fails the step: not reads, not generated.
const ACTS = ['tmm agent backends', 'tmm registry save', 'tmm spawn', 'tmm send'];
// Exempt from clause (2) ALONE, by name, each with its reason (clauses (1) and (3) still hold):
const NOT_A_VERDICT_FACT: [string, string][] = [
  ['python3 - state.db', 'the raw dump for the tripwire: read by no fact; its failure fails the run (raw staging FAILED)'],
  ['node kiro-export.mjs out', 'the export, the sink: its failure ends the run non-zero with its FAIL line'],
  ['node --no-warnings -e process.stdout.write(/^\\[tmm chat [^\\]', "lead_field: its word is printed and decides no verdict"],
];
const RUN_LEVEL = new Set(['start-gateway', 'backends-set', 'versions-before', 'door-v2', 'out', '']);
test('258-K5 (4) THE GENERATED ROW: every read site of the clean run, failed at every occurrence after its genuine output, changes the report, credits no measured word to an agent it fed, and spends no post after it', async () => {
  const key = secretKey();
  const clean = inert(key);
  assert.equal(clean.status, 0, clean.stdout);
  const stepName = new Map<string, string>(clean.lines.flatMap((l) => { const m = /^step (\d+) (\S+) ok$/u.exec(l); return m ? [[m[1], m[2]] as [string, string]] : []; }));
  const postAt = { kc3: Number([...stepName].find(([, n]) => n === 'post-kc3')![0]), kc2: Number([...stepName].find(([, n]) => n === 'post-kc2')![0]) };
  const sites = new Map<string, string[]>();
  for (const c of clean.calls) sites.set(c.site, [...(sites.get(c.site) ?? []), c.step]);
  const cases = [...sites.keys()].filter((s) => !ACTS.some((a) => s.startsWith(a)));
  const exempt = (s: string) => NOT_A_VERDICT_FACT.some(([n]) => s.startsWith(n));
  console.log(`generated cases ${cases.length} (sites ${sites.size}, acts ${sites.size - cases.length}); exempt from clause 2: ${cases.filter(exempt).length}`);
  // The figure the clean run prints, pinned: a site that leaves the wrapper unseen changes it.
  assert.deepEqual([sites.size, sites.size - cases.length, cases.length, cases.filter(exempt).length], [26, 5, 21, 3], cases.join('\n'));
  for (const [n] of NOT_A_VERDICT_FACT) assert.ok(cases.some((s) => s.startsWith(n)), `the exemption names a site the run has: ${n}`);
  const agentsOf = (step: string) => { const n = stepName.get(step) ?? step; return RUN_LEVEL.has(n) ? ['kc3', 'kc2'] : ['kc3', 'kc2'].filter((a) => n.endsWith(`-${a}`)); };
  const results: [string, ReturnType<typeof inert>][] = [];
  for (let i = 0; i < cases.length; i += 4) results.push(...await Promise.all(cases.slice(i, i + 4).map(async (s) => [s, await inertAsync(key, { KCTX_BREAK: s })] as [string, ReturnType<typeof inert>])));
  // Every case is judged and every broken clause collected, so a mutant's count of red cases is printed whole.
  const red: string[] = [];
  const check = (ok: boolean, why: string) => { if (!ok) red.push(why); };
  for (const [site, r] of results) {
    const steps = sites.get(site)!;
    check(r.stdout !== clean.stdout || r.status !== clean.status, `${site}: (1) the report is the clean run's`);
    // A site whose own arguments name an agent (its file, its pane's file) feeds that agent alone.
    const named = ['kc3', 'kc2'].filter((x) => new RegExp(`\\b${x}\\b`, 'u').test(site));
    const fed = new Set(named.length ? named : steps.flatMap(agentsOf));
    if (!exempt(site)) for (const a of fed) check(!r.lines.some((l) => l.startsWith(`ctx ${a} measured-`)), `${site}: (2) ${a} credited a measured word`);
    for (const a of ['kc3', 'kc2'] as const) {
      const before = steps.some((st) => st !== 'out' && st !== '' && Number(st) < postAt[a] && agentsOf(st).includes(a));
      if (before) check(sends(r.actions).filter((x) => x.includes(`@${a} `)).length === 0, `${site}: (3) a post for ${a} after a failed read before it`);
    }
    check(!leaks(r.stdout, key) && r.stderr === '', `${site}: no key piece, nothing on stderr`);
  }
  const redCases = new Set(red.map((w) => w.slice(0, w.indexOf(': ('))));
  console.log(`generated cases red: ${redCases.size} of ${cases.length}`);
  assert.deepEqual(red, []);
});
