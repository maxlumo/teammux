// Board #292 (ruling 292-1): THE INVENTORY of every tmux target under docker/live: each -t target of a tmux call (the
// plain `tmux`, `command tmux` and the #220 checks' `T` forms), by verb and by the class of what it comes from. It is
// LEXICAL (a text parse, nothing run): a target built some other way (eval, an array) is not seen, and a binding is
// judged by its own line, never by control flow. Its classes:
// - session-exact: tmux's exact session form '=live:' (the one stated exception to ids, development.md § live rig);
//   session: a bare session name (tmux resolves it by exact name, then prefix, then pattern);
// - by-name: 'live:<name>' (tmux's own resolution, prefix and pattern included);
// - lookup-in-argument: a $( ) inside the target (gpane, a local pane()/pid(), or an inline list-panes);
// - argument: "$1" (the caller's);
// - variable: the NEAREST preceding assignment of the variable in its file decides: 'gpane-checked' when it is a gpane
//   binding whose failure branch on that line LEAVES ('|| return', '|| exit', or '|| {' ... return, exit, continue or
//   break later on the line), a use chained by && on the binding's own line, or an 'if v=$(gpane' / 'if ! v=$(gpane' test ('|| true' and '|| :' are not checks; which
//   branch of the if uses it is NOT read); 'local' or 'inline' lookups with a [ -n ] test on their line or the next
//   ('empty-checked': the first of two taken) or with none ('unchecked'); so a checked binding overwritten before its
//   use is no longer checked. 'stale' (ruling 292-1 (C)): a line that ends or restarts what an id names (kill-server,
//   tmm project restore --run, tmm agent restart, a relaunch call) lies between the binding and the use: an id names a
//   pane only while its server lives. Lexical, so a loop that restarts AFTER a use in its own body is not seen.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
const liveDir = join(repoRoot, 'docker/live');

/** One shell word starting at s[i]: quotes, and $( ) nested inside them. */
function word(s: string, i: number) {
  let j = i;
  let depth = 0;
  let q = '';
  while (j < s.length) {
    const c = s[j];
    if (q === "'") { if (c === "'") q = ''; j++; continue; }
    if (c === '\\') { j += 2; continue; }
    if (c === '$' && s[j + 1] === '(') { depth++; j += 2; continue; }
    if (depth > 0) {
      if (c === '(') depth++;
      else if (c === ')') depth--;
      else if (c === "'") { const k = s.indexOf("'", j + 1); j = k < 0 ? s.length : k + 1; continue; }
      j++;
      continue;
    }
    if (q === '"') { if (c === '"') q = ''; j++; continue; }
    if (c === '"' || c === "'") { q = c; j++; continue; }
    if (/[\s;|&)]/u.test(c)) break;
    j++;
  }
  return s.slice(i, j);
}

/** A line that ends or restarts what a bound id names. */
const RESET = /\bkill-server\b|\btmm project restore --run\b|\btmm agent restart\b|(?:^|[;&|]\s*|^\s*)relaunch "/u;
/** The class of target `w` on line k of `lines`. */
function classify(w: string, lines: string[], k: number) {
  if (/^(['"])=live:\1$/u.test(w)) return 'session-exact';
  if (w === 'live') return 'session';
  if (/^"?live:/u.test(w)) return 'by-name';
  if (w.includes('$(')) {
    if (/\$\(gpane\b/u.test(w)) return 'lookup-in-argument:gpane';
    if (/\$\((pane|pid)\b/u.test(w)) return 'lookup-in-argument:local';
    return 'lookup-in-argument:inline';
  }
  if (w === '"$1"') return 'argument';
  const v = /^"\$\{?(\w+)\}?"$/u.exec(w);
  if (!v) return `other:${w}`;
  const name = v[1];
  const asg = new RegExp(`(?:^|[\\s;(!])${name}=`, 'u');
  for (let j = k; j >= 0; j--) {
    const l = lines[j];
    if (/^\s*#/u.test(l)) continue;
    if (!asg.test(l)) { if (j < k && RESET.test(l)) return 'variable:stale'; continue; }
    // On the use's own line only an assignment BEFORE the call counts.
    const from = l.search(asg);
    const rest = l.slice(from);
    if (j === k && !rest.includes(`$${name}`)) continue;
    if (new RegExp(`\\bif !? ?${name}=\\$\\(gpane\\b`, 'u').test(l)) return 'variable:gpane-checked';
    if (new RegExp(`^.?${name}=\\$\\(gpane\\b`, 'u').test(rest)) {
      // A use chained by && on the binding's own line runs only on success.
      if (j === k && new RegExp(`^[^;]*?\\)\\s*&&[^;]*\\$${name}\\b`, 'u').test(rest)) return 'variable:gpane-checked';
      const branch = /^[^;]*?\)\s*\|\|\s*(.*)$/u.exec(rest);
      const leaves = branch && (/^(return|exit)\b/u.test(branch[1]) || /^\{.*\b(return|exit|continue|break)\b/u.test(branch[1]));
      return leaves ? 'variable:gpane-checked' : 'variable:gpane-unchecked';
    }
    // The primitive's own id is its caller's checked argument (capture_at's 'local id=$1').
    if (new RegExp(`^.?${name}=\\$1(;|\\s|$)`, 'u').test(rest)) return 'argument';
    const src = new RegExp(`^.?${name}=\\$\\((pane|pid)\\b`, 'u').test(rest) ? 'local' : 'inline';
    const empty = new RegExp(`\\[ -n "\\$${name}" \\]`, 'u').test(`${l}\n${lines[j + 1] ?? ''}`);
    return empty ? `variable:${src}-empty-checked` : `variable:${src}-unchecked`;
  }
  return `variable:no-assignment(${name})`;
}

type Row = { file: string; line: number; verb: string; target: string; cls: string };
/** Every -t target of a tmux call in `text` (comment lines skipped). */
export function targets(file: string, text: string): Row[] {
  const lines = text.split('\n');
  const rows: Row[] = [];
  lines.forEach((l, k) => {
    if (/^\s*#/u.test(l)) return;
    const re = /(?:\bcommand tmux|\btmux|(?<![\w$-])T)\s+(?:-S\s+"[^"]*"\s+|\$\{sock:\+-S "\$sock"\}\s+)?([a-z][a-z-]+)/gu;
    let m: RegExpExecArray | null;
    while ((m = re.exec(l))) {
      const rest = l.slice(m.index + m[0].length);
      const t = /^((?:[^;|&"']|"[^"]*"|'[^']*')*?)\s-t\s+/u.exec(rest);
      if (!t) continue;
      const target = word(rest, t[0].length);
      rows.push({ file, line: k + 1, verb: m[1], target, cls: classify(target, lines, k) });
    }
  });
  return rows;
}
/** verb -> class -> count. */
const table = (rows: Row[]) => {
  const t: Record<string, Record<string, number>> = {};
  for (const r of rows) { t[r.verb] ??= {}; t[r.verb][r.cls] = (t[r.verb][r.cls] ?? 0) + 1; }
  return t;
};
const liveRows = () => readdirSync(liveDir).filter((f) => f.endsWith('.sh')).sort().flatMap((f) => targets(f, readFileSync(join(liveDir, f), 'utf8')));

test('#292: the inventory classes a checked binding, and turns a binding followed by || true or one overwritten unchecked', () => {
  const cls = (text: string) => targets('plant.sh', text).map((r) => r.cls);
  assert.deepEqual(cls('pn=$(gpane lomp) || { say "FAIL: $(pane_said $?)"; return 1; }\ntmux send-keys -t "$pn" Enter'), ['variable:gpane-checked']);
  assert.deepEqual(cls('if ! pn=$(gpane lomp); then bad x\nelse tmux capture-pane -p -t "$pn"; fi'), ['variable:gpane-checked']);
  assert.deepEqual(cls('pn=$(gpane lomp) || true\ntmux send-keys -t "$pn" Enter'), ['variable:gpane-unchecked'], 'a binding followed by || true');
  assert.deepEqual(cls('pn=$(gpane lomp) || :\ntmux send-keys -t "$pn" Enter'), ['variable:gpane-unchecked'], 'a binding followed by || :');
  assert.deepEqual(cls('pn=$(gpane lomp) || { exit 1; }\npn=$(other)\ntmux send-keys -t "$pn" Enter'), ['variable:inline-unchecked'], 'a checked binding overwritten');
  assert.deepEqual(cls('if pn=$(gpane lomp "$S"); then\n  tmux -S "${S:?}" kill-window -t "$pn"\nfi'), ['variable:gpane-checked']);
  assert.deepEqual(cls('pn=$(gpane lomp) && tmux send-keys -t "$pn" Enter'), ['variable:gpane-checked'], 'a use chained by && on the binding line');
  assert.deepEqual(cls('pn=$(gpane lomp); tmux send-keys -t "$pn" Enter'), ['variable:gpane-unchecked'], 'a use after ; is not chained');
  assert.deepEqual(cls('pn=$(gpane lomp) || exit 1\ntmm agent restart lomp --project live\ntmux send-keys -t "$pn" Enter'), ['variable:stale'], 'an id used after a restart of what it names');
  assert.deepEqual(cls('pn=$(gpane lomp) || exit 1\ntmux -S "${S:?}" kill-server\npn=$(gpane lomp) || exit 1\ntmux send-keys -t "$pn" Enter'), ['variable:gpane-checked'], 'looked up again after the server ended');
  assert.deepEqual(cls("T new-window -d -t live -n x; T new-window -d -t '=live:' -n y; tmux -S \"${S:?}\" kill-window -t \"live:x\""), ['session', 'session-exact', 'by-name']);
});

// The inventory on the tree as it stands: #292's FINAL state (since delivery B1): every target is a checked gpane
// binding, tmux's exact session form, or the caller's argument (B2a: capture_at's id, its caller's checked id; B2b:
// seven captures and one pid read moved onto capture_at, screen_at and pane_cmd). Literals from the parse's own output.
test('#292: every tmux target under docker/live, by verb and class (final; B2a: the primitive)', () => {
  assert.deepEqual(table(liveRows()), {
    'capture-pane': { argument: 1, 'variable:gpane-checked': 13 },
    display: { 'variable:gpane-checked': 1 },
    'display-message': { argument: 1, 'variable:gpane-checked': 10 },
    'kill-window': { 'variable:gpane-checked': 5 },
    'new-window': { 'session-exact': 4 },
    'resize-window': { 'variable:gpane-checked': 3 },
    'send-keys': { 'variable:gpane-checked': 19 },
  });
  for (const r of liveRows()) assert.ok(['variable:gpane-checked', 'session-exact', 'argument'].includes(r.cls), `${r.file}:${r.line} ${r.verb} -t ${r.target}: ${r.cls}`);
});

// ONE lookup (ruling 292-1): list-panes appears under docker/live only in gpane's body and in omp-tools' dump of the
// whole list for a person (it names no pane); no local pane() or pid() lookup is left.
test('#292: the one lookup is the only reader of the pane list', () => {
  const lines: string[] = [];
  for (const f of readdirSync(liveDir).filter((x) => x.endsWith('.sh')).sort()) {
    readFileSync(join(liveDir, f), 'utf8').split('\n').forEach((l, i) => {
      if (/^\s*#/u.test(l)) return;
      if (/list-panes/u.test(l)) lines.push(`${f} ${/^\s*gpane\(\) \{/u.test(l) ? 'gpane' : /panes: \$\(tmux list-panes -a -F '#\{pane_id\} #\{window_name\} #\{pane_current_command\}' \| tr/u.test(l) ? 'the dump' : `${i + 1}: ${l.trim()}`}`);
      assert.doesNotMatch(l, /^\s*(pane|pid)\(\) \{/u, `${f}:${i + 1}: a local lookup`);
    });
  }
  assert.deepEqual(lines, ['agent-idle.sh gpane', 'live-check.sh the dump']);
});

// Every ACTING verb (one that types, resizes or ends) takes only a checked pane id (ruling 292-1 (c)).
test('#292: every send-keys, resize-window and kill-window target is a checked gpane binding', () => {
  for (const r of liveRows().filter((x) => ['send-keys', 'resize-window', 'kill-window'].includes(x.verb))) {
    assert.equal(r.cls, 'variable:gpane-checked', `${r.file}:${r.line} ${r.verb} -t ${r.target}`);
  }
});

// RULING 292-1: the ACTING functions issue NO send-keys, resize-window or kill-window when the lookup did not answer
// one pane. Each function is taken from its file as it stands and run over a stand-in tmux that answers the pane list
// with the plant (tmux's verdict rows: the comparing itself is tmux's, measured on the issue) and logs every other
// call; a found pane is the control that the log counts at all.
const PLANTS: [string, string][] = [
  ['not found (every row said 0)', "echo '%1 0'"],
  ['the list could not be read', "echo '%1 1'; exit 1"],
  ['not exactly one pane', "echo '%1 1'; echo '%2 1'"],
  ['a valid row then an empty row at the end (ruling 292-3 (5))', "echo '%1 1'; echo"],
];
const FOUND = "echo '%1 1'";
/** The function `name` of `text`: its one line, or its lines up to the closing brace at its own indent. */
function fnOf(text: string, name: string) {
  const lines = text.split('\n');
  const at = lines.findIndex((l) => new RegExp(`^\\s*${name}\\(\\) \\{`, 'u').test(l));
  assert.ok(at >= 0, name);
  if (lines[at].trimEnd().endsWith('}')) return lines[at];
  const indent = /^\s*/u.exec(lines[at])![0];
  const end = lines.findIndex((l, i) => i > at && l === `${indent}}`);
  assert.ok(end > at, `${name}: its closing brace`);
  return lines.slice(at, end + 1).join('\n');
}
const idle = readFileSync(join(liveDir, 'agent-idle.sh'), 'utf8');
const lookup = ['gpane', 'pane_said'].map((n) => fnOf(idle, n)).join('\n');
/** The one lookup, the one capture and its reader, the sayer and pane_cmd, as agent-idle.sh holds them. */
const readers = ['gpane', 'pane_said', 'screen_said', 'capture_at', 'screen_at', 'pane_cmd'].map((n) => fnOf(idle, n)).join('\n');
/** Runs `script` after `defs` over the stand-in tmux; answers the acting calls the stand-in logged. */
function acts(defs: string, panes: string, script: string, extra = '') {
  const dir = mkdtempSync(join(tmpdir(), 'act292-'));
  try {
    writeFileSync(join(dir, 'tmux'), `#!/bin/bash\n[ "$1" = -S ] && shift 2\ncase $1 in list-panes) ${panes} ;; ${extra} *) echo "$1" >> ${dir}/log ;; esac\n`);
    writeFileSync(join(dir, 'tmm'), '#!/bin/bash\nexit 0\n');
    for (const f of ['tmux', 'tmm']) chmodSync(join(dir, f), 0o755);
    const r = spawnSync('bash', ['-c', `set -uo pipefail\nunset SECONDS; SECONDS=0\nsleep() { SECONDS=$((SECONDS + 400)); }\nS=${dir}/sock; T() { command tmux -S "$S" "$@"; }\nsay() { echo "say: $*"; }; fail() { echo "fail: $*"; }\n${lookup}\n${defs}\n${script}`], { encoding: 'utf8', env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, HOME: dir, TMPDIR: dir } });
    let log: string[] = [];
    try { log = readFileSync(join(dir, 'log'), 'utf8').trim().split('\n'); } catch { log = []; }
    return { n: log.filter((v) => ['send-keys', 'resize-window', 'kill-window'].includes(v)).length, out: r.stdout + r.stderr };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}
test('#292: no key, resize or kill is issued by an acting function when the lookup did not answer one pane', () => {
  const re = readFileSync(join(liveDir, 'restore-evidence.sh'), 'utf8');
  const kv3 = readFileSync(join(liveDir, 'kiro-v3.sh'), 'utf8');
  const live = readFileSync(join(liveDir, 'live-check.sh'), 'utf8');
  const omp = live.slice(live.indexOf('if [ "$check" = omp-tools ]; then'));
  const cases: [string, string, string][] = [
    ['restore-evidence shell_selftest', ['shell_state', 'shell_selftest'].map((n) => fnOf(re, n)).join('\n'), 'shell_selftest'],
    ['restore-evidence relaunch', fnOf(re, 'relaunch').replace(/\n/u, '\n    subst_id() { echo 1; }; files() { :; }; envelopes() { :; }; screen() { :; }\n'), 'inbox=$TMPDIR; B=codex; rec=r1; relaunch rco r2 "a relaunch" rec'],
    ['restore-evidence reads_selftest', ['shell_state', 'frozen', 'omp_resumed', 'reads_selftest'].map((n) => fnOf(re, n)).join('\n'), 'slot() { :; }; reads_selftest'],
    ['kiro-v3 kv3_resize', ['kv3_pane', 'kv3_resize'].map((n) => fnOf(kv3, n)).join('\n'), 'kv3_resize 120'],
    ['omp-tools tools', `${readers}\n${fnOf(omp, 'tools')}`, 'tools'],
  ];
  for (const [name, defs, script] of cases) {
    assert.ok(acts(defs, FOUND, script).n > 0, `${name}: a found pane is acted on (the log counts)`);
    for (const [plant, panes] of PLANTS) assert.equal(acts(defs, panes, script).n, 0, `${name}: ${plant}: no acting call`);
  }
  // Mutants: the binding's failure branch not leaving (as '|| true'): the same plant then types or resizes.
  const MUTANTS: [string, string, string, string][] = [
    ['omp-tools tools', `${readers}\n${fnOf(omp, 'tools')}`, 'pn=$(gpane lomp) || { pane_said $?; return 1; }', 'pn=$(gpane lomp) || true'],
    ['restore-evidence relaunch', fnOf(re, 'relaunch'), 'p=$(gpane "$n" "$S") || { fail "$B $label: its new window: $(pane_said $?)"; return; }', 'p=$(gpane "$n" "$S") || true'],
    ['kiro-v3 kv3_resize', ['kv3_pane', 'kv3_resize'].map((n) => fnOf(kv3, n)).join('\n'), 'kv3_resize() { kv3_pane lk3 && tmux', 'kv3_resize() { kv3_pane lk3; tmux'],
  ];
  for (const [name, defs, from, to] of MUTANTS) {
    assert.ok(defs.includes(from), `${name}: the mutant's text`);
    const script = cases.find((c) => c[0] === name)![2];
    assert.ok(acts(defs.replace(from, to), PLANTS[0][1], script.replace('relaunch rco', 'subst_id() { echo 1; }; relaunch rco')).n > 0, `mutant of ${name}: an unchecked binding acts on a pane not found`);
  }
  // A refused name (gpane's 4) where the name is the caller's argument.
  assert.equal(acts(fnOf(re, 'relaunch'), FOUND, 'inbox=$TMPDIR; B=codex; rec=r1; subst_id() { echo 1; }; relaunch "r co" r2 "a relaunch" rec').n, 0, 'relaunch: a refused name: no acting call');
  // codex-picker's block: its binding exits before the first key (an inline block, held by its text).
  const picker = live.slice(live.indexOf('if [ "$check" = codex-picker ]; then'));
  const bind = picker.indexOf('pane=$(gpane lcodex) || { echo "live-check: codex-picker: FAIL (lcodex: $(pane_said $?))"; exit 1; }');
  assert.ok(bind > 0 && bind < picker.indexOf('send-keys'), 'codex-picker binds lcodex, or exits, before its first key');
});

// The reviewer's read of A (P2): restore-evidence's pane_read runs as a statement under the check's set -e; a pid read
// that fails after the pane was found gives the note an empty pid and the check goes on (mutant: the && form, which
// ends the check with no line).
test('#292: pane_read survives a failed pid read under set -e, and says no pid', () => {
  const re = readFileSync(join(liveDir, 'restore-evidence.sh'), 'utf8');
  const defs = fnOf(re, 'pane_read');
  // Measured by validator-2: the read printed a pid and ended 73; the partial pid is dropped, the note still printed.
  const failing = 'display-message) echo 123; exit 73 ;;';
  const script = 'set -e; pane_note() { echo "note [$4]"; }; pane_read rpi pi "after the restart"; echo "went on"';
  assert.match(acts(defs, FOUND, script, failing).out, /^note \[\]\nwent on\n$/u, 'the pid read failed: an empty pid, and the check goes on');
  assert.match(acts(defs, FOUND, script, "display-message) echo 4242 ;;").out, /^note \[4242\]\nwent on\n$/u, 'the pid read');
  assert.match(acts(defs, "echo '%1 0'", script, failing).out, /^note \[\]\nwent on\n$/u, 'no pane: an empty pid');
  const from = 'if p=$(gpane "$1" "$S"); then pid=$(T display-message -p -t "$p" \'#{pane_pid}\' 2>/dev/null) || pid=""; fi;';
  assert.ok(defs.includes(from), 'the mutant\'s text');
  const mutant = defs.replace(from, 'p=$(gpane "$1" "$S") && pid=$(T display-message -p -t "$p" \'#{pane_pid}\' 2>/dev/null);');
  assert.doesNotMatch(acts(mutant, FOUND, script, failing).out, /went on/u, 'mutant: the && form ends the check with no line');
});

// Ruling 292-5 (1): a display read whose pane was not identified does not end the check: each site's line AS IT
// STANDS IN THE FILE, under the check's set -euo pipefail, with the pane not found, goes on to its next line (B2 gives
// it its word). Mutant: the bare form, which ends the check there with no line.
test('#292: a display read of a pane not identified is taken at its site, and the check goes on', () => {
  const live = readFileSync(join(liveDir, 'live-check.sh'), 'utf8').split('\n');
  const lineOf = (marker: string) => {
    const hits = live.filter((l) => l.includes(marker));
    assert.equal(hits.length, 1, marker);
    return hits[0].trim();
  };
  const defs = fnOf(idle, 'screen_of');
  const stubs = 'ok() { echo "ok: $*"; }; bad() { echo "bad: $*"; rc=1; }; rc=0; w=ps1; timeout() { return 1; }';
  const SITES: [string, string, string][] = [
    ['pi-start\'s screen dump', lineOf('echo "live-check: pi-start: --- $w\'s screen:"'), ''],
    ['pi-paste\'s shot', lineOf('shot() { echo "live-check: pi-paste: --- screen: $1"'), 'shot "x"'],
    ['page\'s dump', lineOf('echo "live-check: page: --- $w pane:"'), ''],
    ['write-guard\'s last lines', lineOf('echo "live-check: write-guard: --- $w\'s last lines:"'), ''],
    ['dsh-tools after no answer', lineOf('FAIL (no answer)"; rc=1; screen_of ld87'), ''],
  ];
  for (const [name, line, call] of SITES) {
    const script = (l: string) => `set -e; ${stubs}\n${l}\n${call}\necho went-on`;
    assert.match(acts(defs, "echo '%1 0'", script(line)).out, /went-on/u, `${name}: the check goes on`);
    const bare = line.replace(/ \|\| true(;|$)/u, '$1');
    assert.notEqual(bare, line, `${name}: the mutant's text`);
    assert.doesNotMatch(acts(defs, "echo '%1 0'", script(bare)).out, /went-on/u, `mutant of ${name}: the bare form ends the check`);
  }
});

// Ruling 292-5 (2): the three new pid reads take the value first, read its status, and DROP it on failure, whatever
// the read printed (validator-2's measured precision on pane_read): pane_note's own lookup and restore-pi's two.
test('#292: a pid read that failed is dropped, whatever it printed', () => {
  const live = readFileSync(join(liveDir, 'live-check.sh'), 'utf8');
  const failing = 'display-message) echo 123; exit 73 ;;';
  const good = 'display-message) echo 4242 ;;';
  const note = fnOf(live, 'pane_note');
  const script = 'TMM_LIVE_PI_VERSION=1.7.0; check=pi; pane_answer() { echo "answer $*" >&2; echo "pin []"; }; pane_note lpi pi "after x"';
  assert.match(acts(note, FOUND, script, failing).out, /answer pi 1\.7\.0 --group 0\n/u, 'pane_note: a failed read gives no pid');
  assert.match(acts(note, FOUND, script, good).out, /answer pi 1\.7\.0 --group 4242\n/u, 'pane_note: the pid read');
  const old = note.replace(/if \[ \$# -lt 4 \]; then ppid=""; if p=\$\(gpane "\$n"\); then ppid=\$\(tmux display-message -p -t "\$p" '#\{pane_pid\}' 2>\/dev\/null\) \|\| ppid=""; fi; fi/u, '[ $# -ge 4 ] || ppid=$(p=$(gpane "$n") && tmux display-message -p -t "$p" \'#{pane_pid}\' 2>/dev/null || true)');
  assert.notEqual(old, note, 'the mutant\'s text');
  assert.match(acts(old, FOUND, script, failing).out, /--group 123\n/u, 'mutant: the old form keeps what the failed read printed');
  const subs = [...live.matchAll(/"\$\(p=\$\(gpane "\$n" "\$S"\) && q=\$\(T display-message -p -t "\$p" '#\{pane_pid\}' 2>\/dev\/null\) && printf '%s' "\$q"\)"/gu)].map((m) => m[0]);
  assert.equal(subs.length, 2, 'restore-pi\'s two pid reads');
  for (const sub of subs) {
    const run = (text: string, extra: string) => acts('', FOUND, `n=rpi; x=${text}; echo "[$x]"`, extra).out.trim();
    assert.equal(run(sub, failing), '[]', 'restore-pi: a failed read gives no pid');
    assert.equal(run(sub, good), '[4242]', 'restore-pi: the pid read');
    assert.equal(run('"$(p=$(gpane "$n" "$S") && T display-message -p -t "$p" \'#{pane_pid}\' 2>/dev/null)"', failing), '[123]', 'mutant: the old form keeps it');
  }
});

// Ruling 292-5 (4), 292-6 (4): reads that feed ONE printed fact or ONE verdict come from ONE capture, and codex-provider's
// MEASURED line has three outcomes. The project layer block, as it stands in the file, over a stand-in whose list
// answers %7 and then %8 (a window remade between two lookups): the capture is of %7 and the verdict quotes that
// capture's text; a capture that ended non-zero is 'not measured' with its word. Mutant: the two lookups of B1.
test('#292: one verdict and the text it quotes come from one capture of one pane; the MEASURED line has three outcomes', () => {
  const live = readFileSync(join(liveDir, 'live-check.sh'), 'utf8');
  const at = live.indexOf('  if ! screen_at lcodex -S -200; then');
  assert.ok(at > 0, 'the block');
  const block = live.slice(at, live.indexOf('\n  fi\n', at) + 5);
  const run = (text: string, capture: string) => {
    const dir = mkdtempSync(join(tmpdir(), 'one292-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\n[ "$1" = -S ] && shift 2\ncase $1 in list-panes) k=$(cat ${dir}/k 2>/dev/null || echo 7); echo $((k + 1)) > ${dir}/k; echo "%$k 1" ;; display-message) echo codex ;; capture-pane) echo "$*" >> ${dir}/asked; ${capture} ;; esac\n`);
      chmodSync(join(dir, 'tmux'), 0o755);
      const r = spawnSync('bash', ['-c', `set -euo pipefail\n${readers}\nscreen_of() { local p; p=$(gpane "$1") || return 1; shift; tmux capture-pane -p "$@" -t "$p"; }\n${text}`], { encoding: 'utf8', env: { ...process.env, PATH: `${dir}:${process.env.PATH}` } });
      let asked: string[] = [];
      try { asked = readFileSync(join(dir, 'asked'), 'utf8').trim().split('\n'); } catch { asked = []; }
      return { out: r.stdout, asked };
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  const byPane = `case "$*" in *%7) echo 'thread/resume failed: on seven' ;; *) echo 'thread/resume failed: on EIGHT' ;; esac`;
  const r = run(block, byPane);
  assert.deepEqual(r.asked, ['capture-pane -p -S -200 -t %7'], 'one capture, of the first pane');
  assert.equal(r.out, 'live-check: codex-provider: MEASURED project layer: honoured (codex refused the resume: thread/resume failed: on seven)\n');
  assert.equal(run(block, "echo 'codex is ready'").out, 'live-check: codex-provider: MEASURED project layer: not honoured for the provider (resumed; pane runs codex)\n', 'read, the refusal not on it');
  assert.equal(run(block, "printf 'thread/resume failed: part'; exit 73").out, 'live-check: codex-provider: MEASURED project layer: not measured: its screen could not be read\n', 'not read: not measured, never honoured from the partial bytes');
  const two = 'if screen_of lcodex -S -200 | grep -q \'thread/resume failed\'; then\n    echo "live-check: codex-provider: MEASURED project layer: honoured (codex refused the resume: $(screen_of lcodex -S -200 | grep -m1 \'thread/resume failed\'))"\n  else\n    echo "live-check: codex-provider: MEASURED project layer: not honoured for the provider (resumed; pane runs $(pane_cmd lcodex))"\n  fi\n';
  assert.match(run(two, byPane).out, /on EIGHT/u, 'mutant: two lookups quote another pane\'s text');
  assert.match(run(two, "printf 'x'; exit 73").out, /not honoured/u, 'mutant: B1\'s form says not honoured of a screen it did not read');
});

// RULING 292-6 (1): HOW EACH READ'S STATUS IS TAKEN, for every capture-pane, display-message and reader call
// (screen_at, capture_at, screen_of) under docker/live, by its line's text: LEXICAL (a call's role in a longer
// control flow is not read). Classes: 'primitive' (capture_at's own capture); 'condition' (inside if, until, while or
// an && / || chain); 'returned' (the last command of a one-line function, its status its caller's); 'assigned-read'
// (v=$(read) then || or &&, or inside an if); 'assigned-unread' (v=$(read) with nothing after); 'or-true' (its
// status thrown away); 'pipeline' (it heads a pipe: its status lost to the pipe's); 'in-substitution' (inside an
// argument's $( )); 'bare' (a statement alone).
function statusRows(file: string, text: string) {
  const rows: { file: string; line: number; what: string; cls: string }[] = [];
  text.split('\n').forEach((l, k) => {
    if (/^\s*#/.test(l)) return;
    const re = /(?:\b(?:command tmux|tmux)|(?<![\w$-])T)\s+(?:-S\s+"[^"]*"\s+|\$\{sock:\+-S "\$sock"\}\s+)?(capture-pane|display-message|display)\b|(?<![\w-])(screen_at|capture_at|screen_of)(?=\s)/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(l))) {
      const what = m[1] ?? m[2];
      if (/^\s*(screen_at|capture_at|screen_of)\(\) \{/.test(l) && m[2] && l.trimStart().startsWith(`${m[2]}()`)) continue; // a definition's own name
      const before = l.slice(0, m.index);
      const after = l.slice(m.index + m[0].length);
      // the command's own end: the first unquoted ; | & or ) at depth 0
      let depth = 0, q = '', end = after.length;
      for (let i = 0; i < after.length; i++) {
        const c = after[i];
        if (q) { if (c === q) q = ''; continue; }
        if (c === '"' || c === "'") { q = c; continue; }
        if (c === '$' && after[i + 1] === '(') { depth++; i++; continue; }
        if (c === '(') { depth++; continue; }
        if (c === ')') { if (depth === 0) { end = i; break; } depth--; continue; }
        if (depth === 0 && /[;|&\n]/.test(c)) { end = i; break; }
      }
      const tail = after.slice(end);
      // open substitutions before the call
      let open = 0; for (let i = 0; i < before.length; i++) { if (before[i] === '$' && before[i + 1] === '(') { open++; i++; } else if (before[i] === ')') open = Math.max(0, open - 1); }
      const inDef = /^\s*capture_at\(\) \{/.test(l) ? 'primitive' : null;
      let cls: string;
      if (inDef && !m[2]) cls = 'primitive';
      else if (open > 0 && m[2]) cls = 'in-substitution';
      else if (open > 0) {
        // inside a substitution: assigned whole (v=$(cmd)) and checked, or an argument's
                const closeTail = tail.replace(/^\s*2>\/dev\/null\s*/, '');
        if (/\w=\$\($/.test(before.replace(/\s+$/, '')) && /^\|\|\s*(true|:)\s*\)/.test(closeTail)) cls = 'or-true';
        else if (/\w=\$\($/.test(before.replace(/\s+$/, '')) && /^\)/.test(closeTail)) {
          const t2 = closeTail.slice(1);
          if (/^\s*\|\|\s*(true|:)\b/.test(t2)) cls = 'or-true';
          else if (/^\s*(\|\||&&)/.test(t2) || /(^|[;\s])(if|elif|until|while)\s+(! )?\w+=\$\($/.test(before.replace(/\s+$/, ''))) cls = 'assigned-read';
          else cls = 'assigned-unread';
        } else if (/^\s*\|(?!\|)/.test(tail)) cls = 'pipeline';
        else cls = 'in-substitution';
      } else if (/^\s*\|(?!\|)/.test(tail)) cls = 'pipeline';
      else if (/^\s*\|\|\s*(true|:)\b/.test(tail)) cls = 'or-true';
      else if (/(^|[;{\s])(if|elif|until|while|!)\s*\{?\s*$/.test(before) || /(&&|\|\|)\s*$/.test(before) || /^\s*(&&|\|\|)/.test(tail)) cls = 'condition';
      else if (/^\s*\w+\(\) \{.*$/.test(before) && /^\s*;?\s*\}\s*$/.test(tail)) cls = 'returned';
      else cls = 'bare';
      rows.push({ file, line: k + 1, what, cls });
    }
  });
  return rows;
}

const statusTable = () => {
  const t: Record<string, Record<string, number>> = {};
  for (const f of readdirSync(liveDir).filter((x) => x.endsWith('.sh')).sort()) for (const r of statusRows(f, readFileSync(join(liveDir, f), 'utf8'))) { t[r.what] ??= {}; t[r.what][r.cls] = (t[r.what][r.cls] ?? 0) + 1; }
  return t;
};
test('#292: the status inventory classes each form, and its plants', () => {
  const c = (line: string) => statusRows('plant.sh', line).map((r) => `${r.what} ${r.cls}`);
  assert.deepEqual(c('  x=$(screen_at lomp)'), ['screen_at in-substitution']);
  assert.deepEqual(c('  screen_at lomp | grep -q x'), ['screen_at pipeline']);
  assert.deepEqual(c('  screen_at lomp'), ['screen_at bare']);
  assert.deepEqual(c('  screen_at lomp && grep -q x <<<"$SCREEN"'), ['screen_at condition']);
  assert.deepEqual(c('  until capture_at --socket "$S" "$p" || [ 1 ]; do :; done'), ['capture_at condition']);
  assert.deepEqual(c('  tmux capture-pane -p -t "$p" | grep -q x'), ['capture-pane pipeline']);
  assert.deepEqual(c('  s=$(tmux capture-pane -p -t "$p" 2>/dev/null) || return 1'), ['capture-pane assigned-read']);
  assert.deepEqual(c('  s=$(T capture-pane -p -t "$p" 2>/dev/null || true)'), ['capture-pane or-true']);
  assert.deepEqual(c('  s=$(tmux capture-pane -p -t "$p")'), ['capture-pane assigned-unread']);
  assert.deepEqual(c('  echo "pid $(tmux display-message -p -t "$p" x)"'), ['display-message in-substitution']);
});
// The literals on this tree (delivery B2b): the readers stand only in conditions or as a function's last command;
// display-message's unread classes are 0; the rest (the display reads, screen_of) are B2c's to bring to 0.
test('#292: how every read under docker/live takes its status (delivery B2b)', () => {
  assert.deepEqual(statusTable(), STATUS_B2B);
  for (const f of readdirSync(liveDir).filter((x) => x.endsWith('.sh')).sort()) for (const r of statusRows(f, readFileSync(join(liveDir, f), 'utf8'))) {
    if (r.what === 'screen_at' || r.what === 'capture_at') assert.ok(['condition', 'returned'].includes(r.cls), `${r.file}:${r.line} ${r.what}: ${r.cls}`);
  }
});
const STATUS_B2B = {
  'capture-pane': { returned: 1, primitive: 1, 'assigned-read': 5, condition: 1, pipeline: 5, 'or-true': 1 },
  capture_at: { returned: 1, condition: 4 },
  'display-message': { 'assigned-read': 13 },
  display: { condition: 1 },
  screen_at: { condition: 18 },
  screen_of: { pipeline: 8, 'in-substitution': 2 },
};

// RULING 292-9 (f), precisions note 165, cut by 292-10 and sized by 292-11: THE WRAPPER INVENTORY, A LEXICAL RATCHET
// over the scripts AS THEY ARE WRITTEN TODAY. It lists the functions defined in the one form it reads ('name() {'
// where a command starts) whose body holds a tmux READ (the named verbs below; a verb after tmux or the socket wrapper
// that is in neither set fails its own row) or calls such a function, to a fixed point; a name passed to a RECEIVER
// (until_ok's command, run_cell's unit) is a call whose status the receiver tests. It classes each call WHERE THE CALL
// STANDS: printed (a statement's output, or a substitution inside a printer's argument, alone or through the display
// stages); status-tested (a condition, an assignment followed by || or &&, a receiver's argument); compared-whole (an
// equality '=' with one non-empty quoted sentence); 'assigned:<variable>' and 'compared:<variable>' (an equality with
// a variable), listed in ASSIGNED with a word written BY HAND; any other form of the calls it reads is 'other', held at
// 0. It turns red when a listed site changes or a plain regression of the planted kinds appears.
// WHAT IT IS NOT, each named (ruling 292-11): it does not prove that no function is defined in a form it does not read
// (the keyword form, a blank before '()' or none before '{' fails by name; a definition continued over a line end is
// not seen); it does not see an OUTER command deciding on a text it classed as printed (a print handed to a quiet
// match); it does not judge whether an alternative after a failed call can itself fail ('|| { :; }' counts as tested);
// it does not see which side of an equality passes ('[ "$(w)" = "bash" ] && FAIL' is compared-whole and passes on an
// unread word; the reviewer's note 185): so the compared-whole sites join the hand column (today the two of
// restore-evidence.sh 239, the self-test's wait, where equality is what it waits for); it does not see a call built at
// run time (eval, a 'bash -c' string), a wrapper passed through a variable (said=screen_word), or a consumer of an
// assigned output (the hand column). What holds each site is its own row below, on the line as it stands; this
// inventory is the tripwire for the next change.
const READ_VERBS = ['capture-pane', 'display-message', 'display', 'list-panes', 'list-windows', 'show', 'has-session'];
const ACT_VERBS = ['send-keys', 'resize-window', 'kill-window', 'kill-server', 'new-window', 'new-session'];
const RECEIVERS: Record<string, number> = { until_ok: 3, run_cell: 2 }; // the argument (1-based) that is a command name
const PRINTERS = ['echo', 'printf', 'say', 'ok', 'bad', 'fail', 'pass', 'pane_note', 'verdict_line', 'not_measured'];
const KEYWORDS = new Set(['if', 'elif', 'then', 'else', 'while', 'until', 'do', '!', 'time', '{', 'local']);

type Cmd = { at: number; word: string; subst: number | null };
/** The text with comment lines, heredoc bodies and single-quoted spans blanked (same length, so offsets hold). */
function code(text: string) {
  const out = text.split('');
  const blank = (a: number, b: number) => { for (let k = a; k < b; k++) if (out[k] !== '\n') out[k] = ' '; };
  const stack: string[] = []; // 'dq', 'sub', 'par'
  const heredocs: string[] = [];
  let i = 0, lineStart = true;
  while (i < text.length) {
    const c = text[i];
    const top = stack[stack.length - 1];
    if (lineStart && stack.length === 0) {
      const e = text.indexOf('\n', i); const line = text.slice(i, e < 0 ? text.length : e);
      lineStart = false;
      if (/^\s*#/u.test(line)) { blank(i, i + line.length); i += line.length; continue; }
    }
    if (c === '\n') {
      lineStart = true; i++;
      if (top !== 'dq') while (heredocs.length) {
        const term = heredocs.shift()!;
        while (i < text.length) { const e = text.indexOf('\n', i); const l = text.slice(i, e < 0 ? text.length : e); const end = e < 0 ? text.length : e + 1; blank(i, end); i = end; if (l.trim() === term) break; }
      }
      continue;
    }
    if (c === '\\') { i += 2; continue; }
    if (top === 'dq') {
      if (c === '"') stack.pop();
      else if (c === '$' && text[i + 1] === '(') { stack.push('sub'); i += 2; continue; }
      i++; continue;
    }
    if (c === "'") { const k = text.indexOf("'", i + 1); const e = k < 0 ? text.length : k; blank(i + 1, e); i = e + 1; continue; }
    if (c === '"') { stack.push('dq'); i++; continue; }
    if (c === '$' && text[i + 1] === '(') { stack.push('sub'); i += 2; continue; }
    if (c === '(') { stack.push('par'); i++; continue; }
    if (c === ')') { if (top === 'sub' || top === 'par') stack.pop(); i++; continue; }
    if (c === '<' && text[i + 1] === '<' && text[i + 2] !== '<') {
      const m = /^<<-?\s*(['"]?)(\w+)\1/u.exec(text.slice(i));
      if (m) { heredocs.push(m[2]); i += m[0].length; continue; }
    }
    if (c === '#' && (i === 0 || /\s/u.test(text[i - 1]))) { const e = text.indexOf('\n', i); blank(i, e < 0 ? text.length : e); i = e < 0 ? text.length : e; continue; }
    i++;
  }
  return out.join('');
}

/** Every word in command position of `s` (code() applied), with the offset of the $( that holds it, if any. */
function commands(s: string): Cmd[] {
  const cmds: Cmd[] = [];
  const stack: { kind: 'sub' | 'par' | 'dq'; at: number }[] = [];
  let pos = true, i = 0, cases = 0, pattern = false, expectIn = false;
  const subst = () => { for (let k = stack.length - 1; k >= 0; k--) if (stack[k].kind === 'sub') return stack[k].at; return null; };
  while (i < s.length) {
    const top = stack[stack.length - 1];
    const c = s[i];
    if (c === '\\') { i += 2; continue; }
    if (top?.kind === 'dq') {
      if (c === '"') { stack.pop(); i++; continue; }
      if (c === '$' && s[i + 1] === '(' && s[i + 2] !== '(') { stack.push({ kind: 'sub', at: i }); i += 2; pos = true; continue; }
      i++; continue;
    }
    if (cases > 0 && pattern && !/\s/u.test(c)) { // a case pattern, up to its unquoted ')'
      if (c === 'e' && /^esac\b/u.test(s.slice(i))) { cases--; pattern = false; i += 4; pos = false; continue; }
      let k = i, q = '';
      for (; k < s.length; k++) { const ch = s[k]; if (q) { if (ch === q) q = ''; continue; } if (ch === '"' || ch === "'") { q = ch; continue; } if (ch === ')') break; }
      i = k + 1; pattern = false; pos = true; continue;
    }
    if (c === '"') { stack.push({ kind: 'dq', at: i }); pos = false; i++; continue; }
    if (c === "'") { const k = s.indexOf("'", i + 1); i = k < 0 ? s.length : k + 1; pos = false; continue; }
    if (c === '$' && s[i + 1] === '(' && s[i + 2] === '(') { const k = s.indexOf('))', i); i = k < 0 ? s.length : k + 2; pos = false; continue; }
    if (c === '$' && s[i + 1] === '(') { stack.push({ kind: 'sub', at: i }); i += 2; pos = true; continue; }
    if (c === '(') { stack.push({ kind: 'par', at: i }); i++; pos = true; continue; }
    if (c === ')') { stack.pop(); i++; pos = false; continue; }
    if (c === ';' && s[i + 1] === ';') { i += 2; pos = true; if (cases > 0) pattern = true; continue; }
    if (/[;&|\n{}]/u.test(c)) { i++; pos = true; continue; }
    if (/\s/u.test(c)) { i++; continue; }
    // a word
    let j = i; while (j < s.length && !/[\s;&|()<>"'`]/u.test(s[j]) && !(s[j] === '$' && s[j + 1] === '(')) j++;
    if (j === i) { i++; continue; }
    const w = s.slice(i, j);
    if (w === 'esac') { cases = Math.max(0, cases - 1); i = j; pos = false; continue; }
    if (w === 'case') { cases++; expectIn = true; i = j; pos = false; continue; }
    if (expectIn && w === 'in') { expectIn = false; pattern = true; i = j; continue; }
    if (pos) {
      if (/^\w+(\[[^\]]*\])?\+?=/u.test(w)) { /* an assignment prefix: still command position after it */ i = j; continue; }
      cmds.push({ at: i, word: w, subst: subst() });
      pos = KEYWORDS.has(w) || w === 'then' || w === 'do';
      if (w === 'function') pos = true;
    }
    i = j;
  }
  return cmds;
}

type Def = { file: string; name: string; at: number; body: string };
/** Every function definition, 'name() {' to its closing brace (its one line, or the brace at its indent). */
function defs(file: string, text: string): Def[] {
  const out: Def[] = [];
  // ONE form only, 'name() {' where a command starts: a line's start, after '; ' or an opening '(' or '$(' (ruling
  // 292-10 (3a), sized by 292-11): the keyword form and the other one-line spellings fail their row by name; a
  // definition continued over a line end is not seen.
  for (const m of text.matchAll(/(^|\n|; |\$?\()([ \t]*)([A-Za-z_]\w*)\(\) \{/gu)) {
    const at = m.index! + m[1].length;
    const open = m.index! + m[0].length - 1;
    out.push({ file, name: m[3], at, body: text.slice(at, braceEnd(text, open) + 1) });
  }
  return out;
}
/** The closing brace of the group opened at s[i] (code() applied: quotes are skipped, ${ } balanced). */
function braceEnd(s: string, i: number) {
  let depth = 0, q = '';
  for (let k = i; k < s.length; k++) {
    const ch = s[k];
    if (ch === '\\') { k++; continue; }
    if (q) { if (ch === q) q = ''; continue; }
    if (ch === '"' || ch === "'") { q = ch; continue; }
    if (ch === '{') depth++;
    else if (ch === '}') { depth--; if (depth === 0) return k; }
  }
  return s.length - 1;
}

/** Every tmux verb in command position of `s` (code() applied): after tmux, 'command tmux' or the socket wrapper T. */
function tmuxVerbs(s: string) {
  const out: { at: number; verb: string }[] = [];
  for (const c of commands(s)) {
    if (c.word !== 'tmux' && c.word !== 'T' && !(c.word === 'command' && /^command\s+tmux\b/u.test(s.slice(c.at)))) continue;
    const m = /^(?:command\s+)?(?:tmux|T)\s+(?:-S\s+(?:"[^"]*"|\S+)\s+|\$\{\w+:\+-S "\$\w+"\}\s+)?([a-z][a-z-]*)/u.exec(s.slice(c.at));
    if (m) out.push({ at: c.at, verb: m[1] });
  }
  return out;
}
/** The wrapper set: every function whose body holds a tmux read, or calls a wrapper, to a fixed point. */
function wrappers(all: { file: string; text: string }[]) {
  const ds = all.flatMap(({ file, text }) => defs(file, code(text)));
  const set = new Set<string>();
  for (const d of ds) if (tmuxVerbs(d.body.slice(d.body.indexOf('{') + 1)).some((v) => READ_VERBS.includes(v.verb))) set.add(d.name);
  for (let grew = true; grew;) {
    grew = false;
    for (const d of ds) {
      if (set.has(d.name)) continue;
      const calls = commands(d.body.slice(d.body.indexOf('{') + 1)).map((c) => c.word);
      const by = calls.find((w) => set.has(w)) ?? receiverArgs(d.body).find((w) => set.has(w));
      if (by) { set.add(d.name); grew = true; }
    }
  }
  return set;
}
/** The names passed to a receiver (until_ok's command, run_cell's unit) in `s`. */
function receiverArgs(s: string) {
  const out: string[] = [];
  for (const [r, n] of Object.entries(RECEIVERS)) {
    for (const m of s.matchAll(new RegExp(`(?:^|[\\s;&|({])${r}\\s+((?:(?:"[^"]*"|'[^']*'|\\S+)\\s+){${n - 1}})([A-Za-z_]\\w*)`, 'gu'))) out.push(m[2]);
  }
  return out;
}

/** Every call of a wrapper and how its TEXT is consumed. */
function consumers(file: string, text: string, set: Set<string>) {
  const s = code(text);
  const rows: { file: string; line: number; name: string; cls: string }[] = [];
  const lineOf = (o: number) => s.slice(0, o).split('\n').length;
  for (const c of commands(s)) {
    if (!set.has(c.word)) continue;
    if (new RegExp(`^${c.word}\\(\\) \\{`, 'u').test(s.slice(c.at))) continue; // a definition
    rows.push({ file, line: lineOf(c.at), name: c.word, cls: classOf(s, c) });
  }
  // a name passed to a receiver: its status is the receiver's test
  s.split('\n').forEach((l, k) => { for (const w of receiverArgs(l)) if (set.has(w)) rows.push({ file, line: k + 1, name: w, cls: 'status-tested' }); });
  return rows;
}

/** The end of the simple command starting at i (an unquoted ; | & or ) at its depth, or a line end). */
function cmdEnd(s: string, i: number) {
  let depth = 0, q = '';
  for (let k = i; k < s.length; k++) {
    const ch = s[k];
    if (ch === '\\') { k++; continue; }
    if (q) { if (ch === q) q = ''; continue; }
    if (ch === '"' || ch === "'") { q = ch; continue; }
    if (ch === '(') { depth++; continue; }
    if (ch === ')') { if (depth === 0) return k; depth--; continue; }
    if (depth === 0 && /[;|&\n]/u.test(ch)) return k;
  }
  return s.length;
}
/** The pipeline that starts at i: its end and its stages after the first. */
function pipeline(s: string, i: number) {
  let e = cmdEnd(s, i);
  const stages: string[] = [];
  while (s[e] === '|' && s[e + 1] !== '|') { const st = e + 1; const ne = cmdEnd(s, st); stages.push(s.slice(st, ne).trim()); e = ne; }
  return { end: e, stages };
}
/** The closed list of display stages (ruling 292-10, addition): sed, tr, cut, tail, head, sort, and a grep that is not
 * quiet (a filter or a count whose output is printed). Any other stage makes the call 'other'. */
const DISPLAY_STAGES = ['sed', 'tr', 'cut', 'tail', 'head', 'sort', 'grep (not -q)'];
const isDisplay = (stage: string) => /^(sed|tr|cut|tail|head|sort)\b/u.test(stage) || (/^grep\b/u.test(stage) && !/\s-[a-zA-Z]*q/u.test(stage));
/** How a wrapper's text is consumed AT THE CALL, stated by what is ALLOWED (ruling 292-10 (3b) and its addition):
 * 'status-tested' only for a call that heads no pipeline and has no always-true alternative; 'compared-whole' only
 * with a non-empty quoted literal; 'printed' only alone or through display stages; 'assigned:<v>' and
 * 'compared:<v>' (equality with a variable) go to the hand column; everything else is 'other', held at 0. */
function classOf(s: string, c: Cmd): string {
  const p = pipeline(s, c.at);
  const piped = p.stages.length > 0;
  const shown = p.stages.every(isDisplay);
  const after = s.slice(p.end).replace(/^[ \t]*/u, '');
  const lineStart = s.lastIndexOf('\n', c.at) + 1;
  const swallowed = (t: string) => /^\|\|\s*(true|:)(\s|;|$|\))/u.test(t.replace(/^\s*(2>\/dev\/null\s*)?/u, ''));
  if (c.subst === null) {
    const before = s.slice(lineStart, c.at);
    const cond = /(^|[\s;{(])(if|elif|while|until|!)\s+$/u.test(before) || /(&&|\|\|)\s*$/u.test(before) || /^(&&|\|\|)/u.test(after);
    if (swallowed(after) && !/(^|[\s;{(])(if|elif|while|until|!)\s+$/u.test(before) && !/(&&|\|\|)\s*$/u.test(before)) return shown ? 'printed' : 'other'; // a display whose status is let go
    if (cond) return !piped && !swallowed(after) ? 'status-tested' : 'other';
    return shown ? 'printed' : 'other';
  }
  const open = c.subst;
  const close = matchParen(s, open + 2);
  const pre = s.slice(lineStart, open);
  const post = s.slice(close + 1);
  const inner = s.slice(p.end, close).trim(); // what follows the call's pipeline inside its substitution
  if (inner && !/^(\|\|\s*(true|:)\s*)?$/u.test(inner)) return 'other';
  if (swallowed(inner)) return 'other';
  const asg = /(?:^|[\s;{(!]|local\s+)(\w+)=$/u.exec(pre);
  if (asg) {
    if (piped && !shown) return 'other';
    if (swallowed(post)) return 'other';
    if (/^\s*(\|\||&&)/u.test(post) || /^\s*;?\s*(then|do)\b/u.test(post)) return piped ? 'other' : 'status-tested';
    return `assigned:${asg[1]}`;
  }
  if (piped && !shown) return 'other';
  const test = /(\[\[?)\s+[^[\]]*$/u.exec(pre);
  if (test) {
    if (/^"?\s+==?\s+"([^"$*?[\]]+)"\s+\]\]?/u.test(post) || /"([^"$*?[\]]+)"\s+==?\s+"?$/u.test(pre)) return piped ? 'other' : 'compared-whole';
    const v = /^"?\s+==?\s+"\$\{?(\w+)\}?"\s+\]\]?/u.exec(post) ?? /"\$\{?(\w+)\}?"\s+==?\s+"?$/u.exec(pre);
    return v && !piped ? `compared:${v[1]}` : 'other';
  }
  if (PRINTERS.includes(headAt(s, lineStart, open))) return 'printed';
  return 'other';
}
/** The command word of the simple command that holds offset `open` (scanned from the line's start). */
function headAt(s: string, from: number, open: number) {
  // frames: the start of the current command at each $( ) or ( ) depth; quote: the quote state inside that frame
  const frames: { start: number; dq: boolean }[] = [{ start: from, dq: false }];
  for (let k = from; k < open; k++) {
    const ch = s[k];
    const f = frames[frames.length - 1];
    if (ch === '\\') { k++; continue; }
    if (f.dq) {
      if (ch === '"') f.dq = false;
      else if (ch === '$' && s[k + 1] === '(') { frames.push({ start: k + 2, dq: false }); k++; }
      continue;
    }
    if (ch === "'") { const e = s.indexOf("'", k + 1); k = e < 0 ? open : e; continue; }
    if (ch === '"') { f.dq = true; continue; }
    if (ch === '$' && s[k + 1] === '(') { frames.push({ start: k + 2, dq: false }); k++; continue; }
    if (ch === '(') { frames.push({ start: k + 1, dq: false }); continue; }
    if (ch === ')') { if (frames.length > 1) frames.pop(); continue; }
    if (/[;|&]/u.test(ch)) f.start = k + 1;
  }
  const words = s.slice(frames[frames.length - 1].start, open).trim().split(/\s+/u);
  return words.find((w) => !KEYWORDS.has(w) && !/^\w+=/u.test(w)) ?? '';
}
function matchParen(s: string, i: number) {
  let depth = 0, q = '';
  for (let k = i; k < s.length; k++) {
    const ch = s[k];
    if (ch === '\\') { k++; continue; }
    if (q === "'") { if (ch === "'") q = ''; continue; }
    if (ch === '$' && s[k + 1] === '(') { depth++; k++; continue; }
    if (q === '"') { if (ch === '"') q = ''; continue; }
    if (ch === '"') { q = '"'; continue; }
    if (ch === "'") { q = "'"; continue; }
    if (ch === '(') depth++;
    else if (ch === ')') { if (depth === 0) return k; depth--; }
  }
  return s.length;
}


const liveTexts = () => readdirSync(liveDir).filter((f) => f.endsWith('.sh')).sort().map((file) => ({ file, text: readFileSync(join(liveDir, file), 'utf8') }));
const callTable = (all: { file: string; text: string }[]) => {
  const set = wrappers(all);
  const rows = all.flatMap(({ file, text }) => consumers(file, text, set));
  const t: Record<string, number> = {};
  for (const r of rows) t[r.cls] = (t[r.cls] ?? 0) + 1;
  return { set, rows, t };
};
test('#292 B2b: the wrappers it reads are derived, and no call it reads decides on a wrapper\'s text where the call stands', () => {
  const { set, rows, t } = callTable(liveTexts());
  assert.equal(set.size, WRAPPERS, 'the wrappers the parse derived: a parse that stops early is seen from below');
  for (const n of ['gpane', 'capture_at', 'screen_at', 'pane_cmd', 'shell_state', 'judge', 'foot', 'tools', 'fresh', 'pane_fit']) assert.ok(set.has(n), n);
  assert.deepEqual(rows.filter((r) => r.cls === 'other').map((r) => `${r.file}:${r.line} ${r.name}`), [], 'no call the inventory reads is in the class other where it stands (an outer command is not seen)');
  assert.deepEqual(t, WRAPPER_CALLS);
  // Every assigned output, by the parse; the word beside each is a person's (below).
  assert.deepEqual(rows.filter((r) => /^(assigned|compared)[:-]/u.test(r.cls)).map((r) => `${r.file}:${r.line} ${r.name} ${r.cls}`), ASSIGNED.map((a) => a[0]), 'the hand column: a site added, moved or removed; read it again');
});
// Ruling 292-10 (3a), as amended by 292-11: a definition in the keyword form, or spelled on one line other than the one
// form the parse reads, fails here by name; other spellings (a definition continued over a line end) are not seen.
const otherForms = (text: string) => code(text).split('\n').flatMap((l, i) => {
  // every definition-shaped text on the line: the keyword form, or a name and '()'
  const all = [...l.matchAll(/\bfunction\s+[\w-]+|[A-Za-z_][\w-]*\s*\(\s*\)/gu)].length;
  const one = [...l.matchAll(/(?:^\s*|; |\$?\()[A-Za-z_]\w*\(\) \{/gu)].length;
  return all === one ? [] : [i + 1];
});
test('#292 B2b: no one-line definition under docker/live is in a form the inventory does not read (a continued one is not seen)', () => {
  for (const { file, text } of liveTexts()) assert.deepEqual(otherForms(text).map((n) => `${file}:${n}`), [], `${file}: a one-line definition in a form the inventory does not read`);
  for (const plant of ['function cr () { T list-windows; }', 'function cr { T list-windows; }', 'cr(){ T list-windows; }', 'cr () { T list-windows; }', 'x=1 && cr() { T list-windows; }']) assert.deepEqual(otherForms(`ok() { :; }\n${plant}`), [2], `plant: ${plant}`);
});
test('#292 B2b: every verb after tmux or the socket wrapper is a named read or a named act', () => {
  for (const { file, text } of liveTexts()) {
    const s = code(text);
    for (const v of tmuxVerbs(s)) assert.ok(READ_VERBS.includes(v.verb) || ACT_VERBS.includes(v.verb), `${file}:${s.slice(0, v.at).split('\n').length}: tmux ${v.verb} is in neither set`);
  }
  const plant = tmuxVerbs(code('x=$(T show-buffer)\ntmux -S "$S" list-panes -a\necho "no tmux server here"')).map((v) => v.verb);
  assert.deepEqual(plant, ['show-buffer', 'list-panes'], 'a verb the sets do not name is seen; prose is not a call');
});
test('#292 B2b: the wrapper inventory classes each consumer, with its plants', () => {
  const head = 'r() { tmux display-message -p -t "$1" "#{pane_pid}"; }\nw() { r "$1"; }\n';
  const c = (body: string) => { const all = [{ file: 'plant.sh', text: head + body }]; const set = wrappers(all); return consumers('plant.sh', all[0].text, set).filter((x) => x.line > 2).map((x) => `${x.name} ${x.cls}`); };
  assert.deepEqual(c('x=$(w a) || exit 1'), ['w status-tested'], 'derived through a caller (the fixed point), its status tested');
  assert.deepEqual(c('echo "pid: $(w a)"'), ['w printed']);
  assert.deepEqual(c('case "$(w a)" in 1*) bad x ;; esac'), ['w other'], 'a case on a wrapper\'s text');
  assert.deepEqual(c('[ "$(w a)" != "the shell" ]'), ['w other'], "'!=' passes on any other text, an unread word included");
  assert.deepEqual(c('[ "$(w a)" = "the shell" ] && ok y'), ['w compared-whole']);
  assert.deepEqual(c('x=$(w a); [ -n "$x" ] && ok y'), ['w assigned:x'], 'an assigned output: its own class, its consumer read by hand');
  assert.deepEqual(c('local x; x=$(w a)'), ['w assigned:x']);
  // The reviewer's four shapes (note 176), each outside the allowed classes.
  assert.deepEqual(c('x=$(w a) || true'), ['w other'], 'a swallowed status is not a tested one');
  assert.deepEqual(c('x=$(w a) || :'), ['w other']);
  assert.deepEqual(c('[ "$(w a)" = "" ] && ok y'), ['w other'], 'equality with the empty sentence is an emptiness test');
  assert.deepEqual(c('if w a | awk \'{print}\'; then ok y; fi'), ['w other'], 'heading a pipeline in a condition: the status is a later stage\'s');
  assert.deepEqual(c('if w a | wc -l; then ok y; fi'), ['w other']);
  assert.deepEqual(c('w a | node -e 1'), ['w other'], 'a stage not on the display list');
  assert.deepEqual(c('[ "$(w a)" = "$other" ] && ok y'), ['w compared:other'], 'equality with a variable: the hand column');
  assert.deepEqual(c('echo "n: $(w a | grep -c x)"'), ['w printed'], 'a printed count through a display stage');
  assert.deepEqual(c('if w a | grep -q 1; then ok y; fi'), ['w other'], 'a quiet match on its text');
  assert.deepEqual(c('w a | grep -v "^$" | tail -3 | sed "s/^/  /"'), ['w printed'], 'a display through filters');
  assert.deepEqual(c('until_ok 30 "its pid" w a || true'), ['w status-tested'], 'a name passed to a receiver');
  assert.deepEqual(c('w a'), ['w printed'], 'a statement: its output is printed');
  // The sites ruling 292-9 named, put back as they stood on main: each is found.
  const live = readFileSync(join(liveDir, 'live-check.sh'), 'utf8');
  const re = readFileSync(join(liveDir, 'restore-evidence.sh'), 'utf8');
  const back = (file: string, text: string, from: string, to: string) => {
    assert.ok(text.includes(from), `${file}: the mutant's text`);
    const all = liveTexts().map((x) => (x.file === file ? { file, text: text.replace(from, to) } : x));
    return callTable(all).rows.filter((r) => /other/u.test(r.cls)).map((r) => r.name);
  };
  assert.deepEqual(back('live-check.sh', live, '  if c=$(pane_cmd lcodex); then case "$c" in bash|zsh|sh|dash) echo "live-check: codex-provider: FAIL (agreeing layers', '  case "$(pane_cmd lcodex)" in bash|zsh|sh|dash) echo "live-check: codex-provider: FAIL (agreeing layers'), ['pane_cmd'], 'mutant: pane_cmd decided on by a case');
  assert.deepEqual(back('live-check.sh', live, '  ok "footer: $(foot)"', '  case "$(foot)" in *"high"*) ;; *) bad "no high" ;; esac'), ['foot'], 'mutant: the footer judged by a case on foot()');
  assert.deepEqual(back('restore-evidence.sh', re, 'until [ "$(shell_state st-fg)" = "another program holds the foreground" ]', 'until [ "$(shell_state st-fg)" != "the shell" ]'), ['shell_state'], 'mutant: the self-test\'s wait on not the shell');
});
// The number of wrappers the parse derived on this tree (its own output).
const WRAPPERS = 47;
// The literals on this tree (delivery B2b), from the parse's own output; no deciding class.
const WRAPPER_CALLS = { 'status-tested': 89, printed: 105, 'compared-whole': 2, 'assigned:got': 3, 'assigned:st': 1, 'assigned:j': 1, 'assigned:verdict_of': 1 };
// Every output of a wrapper ASSIGNED outside a status test: '<file>:<line> <wrapper> <variable>' from the parse, and
// beside it ONE word for how the variable is then consumed, WRITTEN BY A PERSON who read the site on this sha (the
// parse does not follow a variable, ruling 292-10 (3c)). This list turns red when such a site is added, moved or
// removed, so that a person reads it again.
// Read by builder-2 on the round-1 sha of B2b. 'equality': the variable decides only by '=' with one whole sentence
// (a literal, or the CTL table's literal row), and is otherwise printed.
const ASSIGNED: [string, string][] = [
  // Ruling 292-11 (note 187): the compared-whole sites too, since the row cannot see which side of an equality passes.
  // 'awaited': equality is what the self-test's wait waits for (an unread word keeps it waiting to its deadline).
  ['restore-evidence.sh:239 shell_state compared-whole', 'awaited'],
  ['restore-evidence.sh:239 shell_state compared-whole', 'awaited'],
  ['restore-evidence.sh:241 shell_state assigned:got', 'equality'], // [ "$got" = "$want" ], $want a CTL row
  ['restore-evidence.sh:249 shell_state assigned:got', 'equality'],
  ['restore-evidence.sh:330 shell_state assigned:st', 'equality'], // [ "$st" = "the shell" ], else printed in its FAIL
  ['restore-evidence.sh:335 judge assigned:j', 'equality'], // omp_resumed's [ "$1" = "from the process: ..." ], printed
  ['restore-evidence.sh:349 shell_state assigned:got', 'equality'],
  ['restore-evidence.sh:397 judge assigned:verdict_of', 'equality'], // both tests '=' its sentence (397, 400), printed
];

// RULING 292-9 B2b: THE READS THAT DECIDE, each site's lines AS THEY STAND IN THE FILE over a stand-in tmux. Its
// `capture` is shell code run for the Nth capture-pane call ($k), its `display` for display-message, its `keys` for
// send-keys; it counts captures and logs every key. A read either succeeds or prints part of an answer and ends 73.
const live = () => readFileSync(join(liveDir, 'live-check.sh'), 'utf8');
const evidence = () => readFileSync(join(liveDir, 'restore-evidence.sh'), 'utf8');
/** The lines of `text` from the one line that starts with `first` through the one that starts with `last`. */
function span(text: string, first: string, last = first) {
  const lines = text.split('\n');
  const a = lines.findIndex((l) => l.startsWith(first));
  const b = lines.findIndex((l, i) => i >= a && l.startsWith(last));
  assert.ok(a >= 0 && b >= a, `${first} .. ${last}`);
  assert.equal(lines.filter((l) => l.startsWith(first)).length, 1, `${first}: one line`);
  return lines.slice(a, b + 1).join('\n');
}
const FAILED = "printf 'part'; exit 73";
function site(script: string, { capture = 'echo screen', display = 'echo 4242', keys = 'exit 0', panes = FOUND, defs = '', show = 'exit 0', tmm = 'exit 0' } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'b2b292-'));
  try {
    writeFileSync(join(dir, 'tmux'), `#!/bin/bash\n[ "$1" = -S ] && shift 2\ncase $1 in list-panes) ${panes} ;; capture-pane) k=$(cat ${dir}/k 2>/dev/null || echo 0); k=$((k + 1)); echo $k > ${dir}/k; ${capture} ;; display-message) ${display} ;; show) ${show} ;; send-keys) echo "$*" >> ${dir}/keys; ${keys} ;; esac\n`);
    writeFileSync(join(dir, 'tmm'), `#!/bin/bash\n${tmm}\n`);
    for (const f of ['tmux', 'tmm']) chmodSync(join(dir, f), 0o755);
    const r = spawnSync('bash', ['-c', `set -euo pipefail\nunset SECONDS; SECONDS=0\nsleep() { SECONDS=$((SECONDS + 400)); }\nS=${dir}/sock; T() { command tmux -S "$S" "$@"; }\nrc=0; ok() { echo "ok: $*"; }; bad() { echo "bad: $*"; rc=1; }; say() { echo "say: $*"; }; fail() { echo "fail: $*"; }; pass() { echo "pass: $*"; }\n${readers}\n${defs}\n${script}\necho "rc=$rc"`], { encoding: 'utf8', env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, HOME: dir, TMPDIR: dir } });
    const read = (f: string) => { try { return readFileSync(join(dir, f), 'utf8').trim(); } catch { return ''; } };
    return { out: r.stdout.trim(), err: r.stderr.trim(), captures: Number(read('k') || 0), keys: read('keys') ? read('keys').split('\n') : [] };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}
/** The Nth capture answers `answers[N-1]` (the last repeats). */
const nth = (...answers: string[]) => `case $k in ${answers.map((a, i) => `${i + 1}) ${a} ;;`).join(' ')} *) ${answers[answers.length - 1]} ;; esac`;

test('#292 B2b: asks: the retry is judged from two reads that succeeded, the second feeding its count and the alpha test', () => {
  const before = span(live(), "  screen_at lask -S -200 && typed=$(grep -c 'B · beta — live-106'");
  const after = span(live(), "  screen_at lask -S -200 && typed2=", '  else echo "live-check: asks: FAIL (the retry typed something)"');
  const run = (...answers: string[]) => site(`${before}\n${after}`, { capture: nth(...answers) });
  const b = "printf 'B · beta — live-106\\n'";
  assert.deepEqual(run(b, b), { out: 'live-check: asks: the retry typed nothing (answer lines in the pane: 1)\nrc=0', err: '', captures: 2, keys: [] }, 'both read, equal, no alpha: TWO captures');
  assert.equal(run(b, "printf 'B · beta — live-106\\nA · alpha — live-106\\n'").out, 'live-check: asks: FAIL (the retry typed something)\nrc=1', 'alpha on the second screen');
  assert.equal(run(FAILED, b).out, "live-check: asks: FAIL (the retry's effect not measured: the read before it: its screen could not be read)\nrc=1");
  assert.equal(run(b, FAILED).out, "live-check: asks: FAIL (the retry's effect not measured: the read after it: its screen could not be read)\nrc=1", 'never \'typed nothing\' from a read that failed');
  // Mutant: main's form, three captures, passes on a failed read of both.
  const old = "  typed=$(screen_of lask -S -200 | grep -c 'B · beta — live-106' || true)\n  typed2=$(screen_of lask -S -200 | grep -c 'B · beta — live-106' || true)\n  [ \"$typed\" = \"$typed2\" ] && ! screen_of lask -S -200 | grep -q 'A · alpha — live-106' && echo \"live-check: asks: the retry typed nothing (answer lines in the pane: $typed2)\" || { echo \"live-check: asks: FAIL (the retry typed something)\"; rc=1; }";
  assert.match(site(old, { capture: FAILED, defs: fnOf(idle, 'screen_of') }).out, /typed nothing/u, 'mutant: main\'s form says typed nothing of screens it did not read');
});

test('#292 B2b: the pi check\'s footer is quoted and judged from one read; an unread screen is said', () => {
  const text = span(live(), '  if screen_at lpi; then f=$(foot_of "$SCREEN")', '  else bad "the footer after /model and /thinking: $SCREEN_AT"; fi');
  const defs = fnOf(live(), 'foot_of');
  assert.deepEqual(site(text, { defs, capture: "echo ' 12%/200k claude-sonnet-5-5 • high'" }), { out: 'ok: footer after /model ust/claude-sonnet-5-5, /thinking high:  12%/200k claude-sonnet-5-5 • high\nrc=0', err: '', captures: 1, keys: [] });
  assert.equal(site(text, { defs, capture: "echo ' 12%/200k claude-haiku-5-5 • low'" }).out, 'ok: footer after /model ust/claude-sonnet-5-5, /thinking high:  12%/200k claude-haiku-5-5 • low\nbad: the footer does not show the switched model and level\nrc=1');
  assert.equal(site(text, { defs, capture: FAILED }).out, 'bad: the footer after /model and /thinking: its screen could not be read\nrc=1', 'never \'does not show the model\' of a screen not read');
  const foot = fnOf(span(live(), '  foot() { if screen_at lpi;'), 'foot');
  assert.equal(site('echo "[$(foot)]"', { defs: `${defs}\n${foot}`, capture: FAILED }).out, '[(its screen could not be read)]\nrc=0', 'foot() prints the word when it did not read');
});

test('#292 B2b: pi-start: the startup refusal is checked only on a read screen; the history counts come from one read', () => {
  const refusal = span(live(), '    if screen_at "$w" -S -200; then if grep -q \'Startup is still in progress\'').trim();
  const r = (capture: string) => site(`w=ps1\n${refusal}`, { capture }).out;
  assert.equal(r("echo 'pi ready'"), 'rc=0', 'read, no refusal');
  assert.equal(r("echo 'Startup is still in progress'"), 'bad: ps1: pi refused an Enter during startup\nrc=1');
  assert.equal(r(FAILED), 'bad: ps1: the startup refusal not checked: its screen could not be read\nrc=1', 'not read: never a pass');
  const counts = span(live(), '  if screen_at "$w" -S -; then n=0;');
  const c = (capture: string) => site(`w=ps10\n${counts}`, { capture });
  // The reviewer's worked example: 'a', a blank line, '[Extensions]', 'b' and two trailing blank lines: four lines
  // through its last non-empty one, one [Extensions] line.
  assert.deepEqual(c("printf 'a\\n\\n[Extensions]\\nb\\n\\n\\n'"), { out: 'ok: ps10: pane history after the restart: 4 lines through its last non-empty one; [Extensions] lines on it: 1\nrc=0', err: '', captures: 1, keys: [] }, 'ONE capture for both counts');
  assert.equal(c("printf '\\n\\n'").out, 'ok: ps10: pane history after the restart: 0 lines through its last non-empty one; [Extensions] lines on it: 0\nrc=0', 'a screen read and empty counts 0');
  assert.equal(c(FAILED).out, 'ok: ps10: pane history after the restart: its screen could not be read\nrc=0', 'not read: its word, the check goes on');
  assert.match(site(`w=ps10\n${counts.replace('n=0; [ -z "$SCREEN" ] || n=$(grep -c \'\' <<<"$SCREEN")', 'n=$(grep -c \'\' <<<"$SCREEN")')}`, { capture: "printf '\\n'" }).out, /: 1 lines/u, 'mutant: a here-string counts an empty slot as 1');
});

test('#292 B2b: codex-provider: the command printed is the command judged, and a resume failure is checked only on a read screen', () => {
  const one = span(live(), '  if c=$(pane_cmd lcodex); then echo "live-check: codex-provider: pane runs: $c"', '  else echo "live-check: codex-provider: FAIL (its command: $c)"; rc=1; fi');
  assert.equal(site(one, { display: 'echo codex' }).out, 'live-check: codex-provider: pane runs: codex\nrc=0');
  assert.equal(site(one, { display: 'echo bash' }).out, 'live-check: codex-provider: pane runs: bash\nlive-check: codex-provider: FAIL (a shell, not codex)\nrc=1');
  assert.equal(site(one, { display: 'echo bash; exit 73' }).out, 'live-check: codex-provider: FAIL (its command: its command could not be read)\nrc=1', 'a read that printed bash and ended 73: its word, never the shell');
  assert.equal(site(one, { panes: "echo '%1 0'" }).out, 'live-check: codex-provider: FAIL (its command: its pane was not found)\nrc=1');
  const agree = span(live(), '  if c=$(pane_cmd lcodex); then case "$c" in', '  else echo "live-check: codex-provider: FAIL (agreeing layers: its command: $c)"; rc=1; fi');
  assert.equal(site(agree, { display: 'exit 1' }).out, 'live-check: codex-provider: FAIL (agreeing layers: its command: its command could not be read)\nrc=1', 'main\'s case passed a read that failed');
  assert.equal(site(agree, { display: 'echo codex' }).out, 'rc=0');
  const resume = span(live(), '  if screen_at lcodex -S -200; then if grep -q \'thread/resume failed\'', '  else echo "live-check: codex-provider: FAIL (thread/resume failed not checked: $SCREEN_AT)"; rc=1; fi');
  assert.equal(site(resume, { capture: "echo 'codex ready'" }).out, 'rc=0');
  assert.equal(site(resume, { capture: "echo 'thread/resume failed: x'" }).out, 'live-check: codex-provider: FAIL (codex printed thread/resume failed)\nrc=1');
  assert.equal(site(resume, { capture: FAILED }).out, 'live-check: codex-provider: FAIL (thread/resume failed not checked: its screen could not be read)\nrc=1');
});

test('#292 B2b: codex-picker: each screen shown and the verdict after it are ONE capture; a screen not read is never \'answered\'', () => {
  const text = live();
  const shot = span(text, '  shot() { echo "live-check: codex-picker: --- screen: $1"');
  const pairs: [string, string, string, string][] = [
    ['/new during a conversation', '  [ "$SCREEN_AT" = read ] || { echo "live-check: codex-picker: FAIL (the /new picker', '  grep -q \'enter select\' <<<"$SCREEN" || {', "echo 'enter select'"],
    ['a delivery sent while the /new picker is open', '  if [ "$SCREEN_AT" != read ]; then echo "live-check: codex-picker: FAIL (the picker\'s state', '  elif grep -q \'enter select\' <<<"$SCREEN"', "echo 'enter select'"],
    ['/experimental opened', '  [ "$SCREEN_AT" = read ] || { echo "live-check: codex-picker: FAIL (the /experimental menu:', '  grep -q \'esc save/close\' <<<"$SCREEN" || {', "echo 'esc save/close'"],
    ['a delivery sent while /experimental is open', '  if [ "$SCREEN_AT" != read ]; then echo "live-check: codex-picker: FAIL (the /experimental menu\'s state', '  elif grep -q \'esc save/close\' <<<"$SCREEN"', "echo 'esc save/close'"],
  ];
  for (const [label, first, last, open] of pairs) {
    const verdict = span(text, first, last).replace(/exit 1; \}/gu, 'return 1; }');
    const run = (capture: string) => site(`pane=%1; shot "${label}"\nv() {\n${verdict}\n}; v || echo ended`, { defs: shot, capture });
    const seen = run(open);
    assert.equal(seen.captures, 1, `${label}: ONE capture for the screen shown and its verdict`);
    assert.doesNotMatch(seen.out, /FAIL/u, `${label}: open`);
    assert.match(run("echo 'a chat'").out, /FAIL \((no \/new picker|no \/experimental menu|the picker was answered|the \/experimental menu was answered)/u, `${label}: read, closed`);
    const unread = run(FAILED).out;
    assert.match(unread, /FAIL \([^)]*: its screen could not be read\)/u, `${label}: not read: its word`);
    assert.doesNotMatch(unread, /answered|no \/new picker|no \/experimental/u, `${label}: never a false cause`);
  }
});

test('#292 B2b: omp-tools: the list is whole only when every page was read and every key sent; else only the first reason', () => {
  const text = live();
  const omp = text.slice(text.indexOf('if [ "$check" = omp-tools ]; then'));
  const tools = fnOf(omp, 'tools');
  const page = `case $k in 1) printf '  │ │ read │ x\\n  │ │ plan │ y\\n' ;; 2) printf '  │ │ ask │ z\\n' ;; *) printf '  │ │ goal │ w\\n' ;; esac`;
  const run = (capture: string, keys = 'exit 0', defs = tools) => site('r=0; l=$(tools) || r=$?; echo "[$l] $r"', { defs, capture, keys });
  const whole = run(page);
  assert.equal(whole.out, '[ask\ngoal\nplan\nread] 0\nrc=0', 'every page read: the list, a page\'s first row included');
  assert.equal(whole.captures, 25);
  assert.equal(whole.keys.filter((x) => x.endsWith('PageDown')).length, 25, 'the same keys');
  assert.equal(whole.keys[whole.keys.length - 1], 'send-keys -t %1 Escape', 'then closed');
  const glued = tools.replace("pages+=$SCREEN$'\\n'", 'pages+=$SCREEN');
  assert.notEqual(glued, tools, 'the mutant\'s text');
  assert.doesNotMatch(run(page, 'exit 0', glued).out, /ask/u, 'mutant: pages joined without a line end lose a page\'s first row');
  const third = run(`case $k in 3) ${FAILED} ;; *) ${page} ;; esac`);
  assert.equal(third.out, '[page 3: its screen could not be read] 6\nrc=0', 'a page not read: ONLY its reason, and non-zero');
  assert.equal(third.captures, 3, 'the paging stops');
  assert.equal(third.keys[third.keys.length - 1], 'send-keys -t %1 Escape', 'the close is still tried');
  assert.equal(run(page, 'case "$*" in *PageDown) exit 1 ;; esac').out, '[page 1: its PageDown could not be sent] 6\nrc=0', 'a PageDown not sent: 25 captures of one page are not a list');
  assert.equal(run(page, 'exit 1').out, '[page 1: its PageDown could not be sent] 6\nrc=0', 'the close failing too: the FIRST reason');
  assert.equal(run(page, 'case "$*" in *Escape) exit 1 ;; esac').out, '[its Escape could not be sent] 6\nrc=0', 'the close alone failing');
  assert.equal(site('r=0; l=$(tools) || r=$?; echo "[$l] $r"', { defs: tools, panes: "echo '%1 0'" }).out, '[its pane was not found] 1\nrc=0');
  // validator-2's round-1 finding: /tools itself not sent (tmm ended 73): nothing after it is this request's list.
  const unsent = site('r=0; l=$(tools) || r=$?; echo "[$l] $r"', { defs: tools, capture: page, tmm: 'exit 73' });
  assert.deepEqual(unsent, { out: '[its /tools could not be sent] 6\nrc=0', err: '', captures: 0, keys: [] }, '/tools not sent: no page read, no key');
  // The callers: a list not read is said with its reason, and no verdict on it is printed.
  const off = span(omp, '  if off=$(tools); then', '  else rc=1; echo "live-check: omp-tools: FAIL (/tools with the switch off: the list was not read: $off)"; fi');
  const on = span(omp, '  if on=$(tools); then', '  else rc=1; echo "live-check: omp-tools: FAIL (/tools with the switch on: the list was not read: $on)"; fi');
  const has = fnOf(omp, 'has');
  for (const [w, lines] of [['off', off], ['on', on]]) {
    const unread = site(lines, { defs: `${tools}\n${has}`, capture: FAILED }).out;
    assert.equal(unread, `live-check: omp-tools: FAIL (/tools with the switch ${w}: the list was not read: page 1: its screen could not be read)\nrc=1`, `${w}: one FAIL with the reason, no verdict on the list`);
  }
  assert.equal(site(off, { defs: `${tools}\n${has}`, capture: page }).out, 'live-check: omp-tools: /tools with the switch off: ask goal plan read \nlive-check: omp-tools: FAIL (ask active with the switch off)\nlive-check: omp-tools: FAIL (goal active with the switch off)\nrc=1', 'a list read: its verdicts as before');
});

test('#292 B2b: restore-evidence: a pid read that failed or is not a number is said, never the shell', () => {
  const re = evidence();
  const st = fnOf(re, 'shell_state');
  const s1 = (display: string) => site('shell_state rpi', { defs: st, display }).out;
  assert.equal(s1('echo 1; exit 73'), "its pane's pid could not be read\nrc=0", 'printed a pid and ended 73 (validator-2\'s measurement)');
  assert.equal(s1('echo abc'), "its pane's pid could not be read\nrc=0", 'not a number');
  assert.equal(s1('exit 0'), "its pane's pid could not be read\nrc=0", 'ended 0 with nothing');
  // validator-2's round-1 finding: the default-shell option read printed a path and ended 73. The pane's process is
  // the row's own bash (its pid, exported for the stand-in); with the option read, the next fact is reached.
  const s2 = (show: string) => site('export ME=$$; shell_state rpi', { defs: st, display: 'echo $ME', show }).out;
  assert.equal(s2("echo /bin/bash; exit 73"), 'the shell could not be read\nrc=0', 'the option read failed: never the shell');
  assert.notEqual(s2("echo /bin/bash"), 'the shell could not be read\nrc=0', 'the option read: the shell is read');
  const old = st.replace(/ppid=\$\(T display-message -p -t "\$p" '#\{pane_pid\}' 2>\/dev\/null\) && \[\[ \$ppid =~ \^\[1-9\]\[0-9\]\*\$ \]\] \|\| \{ echo "its pane's pid could not be read"; return; \}\n\s*\[ -e "\/proc\/\$ppid" \] \|\| \{ echo "the pane is gone"; return; \}/u, 'ppid=$(T display-message -p -t "$p" \'#{pane_pid}\' 2>/dev/null); [ -n "$ppid" ] && [ -e "/proc/$ppid" ] || { echo "the pane is gone"; return; }');
  assert.notEqual(old, st, 'the mutant\'s text');
  assert.doesNotMatch(site('shell_state rpi', { defs: old, display: 'echo 1; exit 73' }).out, /pid could not be read/u, 'mutant: main\'s form goes on from the partial pid');
  const judge = fnOf(re, 'judge');
  assert.equal(site('judge rco codex r1', { defs: judge, display: 'echo 1; exit 73' }).out, "from the process: its pane's pid could not be read\nrc=0");
  // relaunch's verdict: its screen ONE capture of the bound id on the socket; not read, codex's and omp's arms say it.
  const verdict = span(re, '    local env shot shot_at; env=$(envelopes', '    esac');
  const v = (b: string, kind: string, opts: Parameters<typeof site>[1]) => site(`envelopes() { :; }; files() { :; }; mark=$TMPDIR/m; : > "$mark"\nshell_state() { echo x >> $TMPDIR/st; echo "the shell"; }\nv() { local n=$1 id=$2 label=$3 p=%1 L=l1; B=${b}\n${verdict}\n}; rec=r1; v rx r9 "a label" ${kind}; echo "shell_state reads: $(grep -c x $TMPDIR/st 2>/dev/null || echo 0)"`, opts).out;
  assert.equal(v('codex', 'rec', { capture: FAILED }), "say: codex a label: envelopes (gateway stopped, raw):\nsay: codex a label: files written since the relaunch: \nfail: codex a label: its verdict's screen: its screen could not be read\nshell_state reads: 0\nrc=0");
  assert.match(v('omp', 'unknown', { capture: FAILED }), /fail: omp a label: its verdict's screen: its screen could not be read/u, 'omp:unknown never decides on a screen not read');
  assert.match(v('codex', 'rec', { capture: "echo 'Ask Codex to do anything'", display: 'echo 1; exit 73' }), /fail: codex resumed: its pane's pid could not be read/u);
  assert.match(v('omp', 'unknown', { capture: "echo 'Session \"r9\" not found'" }), /pass: omp refuses an unknown id[^\n]*\nshell_state reads: 1\n/u, 'omp:unknown: ONE sample of the shell state, judged and quoted');
  // validator-2's round-1 finding: the refusal on the screen and the shell state unread: the unread fact is said,
  // never that the sentence was absent.
  const vs = (word: string, opts: Parameters<typeof site>[1]) => site(`envelopes() { :; }; files() { :; }; mark=$TMPDIR/m; : > "$mark"\nshell_state() { echo "${word}"; }\nv() { local n=$1 id=$2 label=$3 p=%1 L=l1; B=omp\n${verdict}\n}; rec=r1; v rx r9 "a label" unknown`, opts).out;
  assert.match(vs("its pane's pid could not be read", { capture: "echo 'Session \"r9\" not found'" }), /fail: omp refused an unknown id with its own sentence; the pane is not shown back at its shell: its pane's pid could not be read/u);
  assert.match(vs('the shell', { capture: "echo 'command not found'" }), /fail: omp did not refuse an unknown id with its own sentence \(the pane: the shell\)/u);
  assert.match(v('claude', 'rec', { capture: FAILED }), /fail: claude resumed: no SessionStart/u, 'claude decides on its envelopes, not the screen');
});

test('#292 B2b: own_tmux prints its server\'s pid only from a read that succeeded', () => {
  const text = span(live(), "  local pid; pid=$(T display-message -p '#{pid}'", '  echo "live-check: $check: the checks\' own tmux server: $S ($pid)"');
  const run = (display: string) => site(`f() {\n${text}\n}; check=x; f`, { display }).out.replace(/\/\S+\/sock/u, 'SOCK');
  assert.equal(run('echo 77'), "live-check: x: the checks' own tmux server: SOCK (77)\nrc=0");
  assert.equal(run('echo 77; exit 73'), "live-check: x: the checks' own tmux server: SOCK (its pid could not be read)\nrc=0");
});
