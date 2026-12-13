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
// binding, tmux's exact session form, or the caller's argument (B2a: capture_at's id, its caller's checked id).
// Literals from the parse's own output.
test('#292: every tmux target under docker/live, by verb and class (final; B2a: the primitive)', () => {
  assert.deepEqual(table(liveRows()), {
    'capture-pane': { argument: 1, 'variable:gpane-checked': 20 },
    display: { 'variable:gpane-checked': 1 },
    'display-message': { argument: 1, 'variable:gpane-checked': 11 },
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
    ['omp-tools tools', fnOf(omp, 'tools'), 'tools'],
  ];
  for (const [name, defs, script] of cases) {
    assert.ok(acts(defs, FOUND, script).n > 0, `${name}: a found pane is acted on (the log counts)`);
    for (const [plant, panes] of PLANTS) assert.equal(acts(defs, panes, script).n, 0, `${name}: ${plant}: no acting call`);
  }
  // Mutants: the binding's failure branch not leaving (as '|| true'): the same plant then types or resizes.
  const MUTANTS: [string, string, string, string][] = [
    ['omp-tools tools', fnOf(omp, 'tools'), 'pn=$(gpane lomp) || { echo "live-check: omp-tools: FAIL (/tools: $(pane_said $?))" >&2; return 1; }', 'pn=$(gpane lomp) || true'],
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

// Ruling 292-3 (2): any non-zero end of omp-tools' tools() has a FAIL line saying what ended and its code (no cause);
// the caller's two lines run over a stand-in tools (mutant: '|| rc=1', which fails the check with no line).
test('#292: omp-tools says a non-zero end of /tools by its code', () => {
  const live = readFileSync(join(liveDir, 'live-check.sh'), 'utf8');
  const lines = live.split('\n').filter((l) => /^ {2}(off|on)=\$\(tools\) /u.test(l));
  assert.equal(lines.length, 2, 'the two calls');
  for (const line of lines) {
    const run = (body: string, code: string) => spawnSync('bash', ['-c', `set -euo pipefail\nrc=0; printf() { :; }\ntools() { ${code}; }\n${body}\necho "rc=$rc"`], { encoding: 'utf8' }).stdout;
    const w = /^ {2}(off|on)=/u.exec(line)![1];
    assert.equal(run(line, 'echo read; return 5'), `live-check: omp-tools: FAIL (/tools with the switch ${w} ended 5)\nlive-check: omp-tools: /tools with the switch ${w}: \nrc=1\n`, `${w}: ended 5`);
    assert.equal(run(line, 'echo read'), `live-check: omp-tools: /tools with the switch ${w}: \nrc=0\n`, `${w}: ended 0`);
    assert.doesNotMatch(run(line.replace(/\|\| \{[^}]*\}/u, '|| rc=1'), 'return 5'), /FAIL/u, `mutant of ${w}: no line`);
  }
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
    ['pi-start\'s history count', lineOf('lines=$(screen_of "$w" -S - | wc -l)'), ''],
    ['pi-paste\'s shot', lineOf('shot() { echo "live-check: pi-paste: --- screen: $1"'), 'shot "x"'],
    ['page\'s dump', lineOf('echo "live-check: page: --- $w pane:"'), ''],
    ['write-guard\'s last lines', lineOf('echo "live-check: write-guard: --- $w\'s last lines:"'), ''],
    ['dsh-tools after no answer', lineOf('FAIL (no answer)"; rc=1; screen_of ld87'), ''],
  ];
  for (const [name, line, call] of SITES) {
    const script = (l: string) => `set -e; ${stubs}\n${l}\n${call}\necho went-on`;
    assert.match(acts(defs, "echo '%1 0'", script(line)).out, /went-on/u, `${name}: the check goes on`);
    const bare = line.replace(/ \|\| (true|lines="")(;|$)/u, '$2');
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

// Ruling 292-5 (4): reads that feed ONE printed fact or ONE verdict come from ONE capture. codex-provider's project
// layer block, as it stands in the file, over a stand-in whose list answers %7 and then %8 (a window remade between
// two lookups): every capture is of %7, and the verdict quotes that capture's text. Mutant: the two lookups of B1.
test('#292: one verdict and the text it quotes come from one capture of one pane', () => {
  const live = readFileSync(join(liveDir, 'live-check.sh'), 'utf8');
  const at = live.indexOf('  shown=$(screen_of lcodex -S -200) || shown=""');
  assert.ok(at > 0, 'the block');
  const block = live.slice(at, live.indexOf('\n  fi\n', at) + 5);
  const defs = fnOf(idle, 'screen_of');
  const run = (text: string) => {
    const dir = mkdtempSync(join(tmpdir(), 'one292-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\n[ "$1" = -S ] && shift 2\ncase $1 in list-panes) k=$(cat ${dir}/k 2>/dev/null || echo 7); echo $((k + 1)) > ${dir}/k; echo "%$k 1" ;; capture-pane) echo "$*" >> ${dir}/asked; case "$*" in *%7) echo 'thread/resume failed: on seven' ;; *) echo 'thread/resume failed: on EIGHT' ;; esac ;; esac\n`);
      chmodSync(join(dir, 'tmux'), 0o755);
      const r = spawnSync('bash', ['-c', `set -euo pipefail\n${lookup}\n${defs}\npane_cmd() { echo codex; }\n${text}`], { encoding: 'utf8', env: { ...process.env, PATH: `${dir}:${process.env.PATH}` } });
      return { out: r.stdout, asked: readFileSync(join(dir, 'asked'), 'utf8').trim().split('\n') };
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  const r = run(block);
  assert.deepEqual(r.asked, ['capture-pane -p -S -200 -t %7'], 'one capture, of the first pane');
  assert.equal(r.out, 'live-check: codex-provider: MEASURED project layer: honoured (codex refused the resume: thread/resume failed: on seven)\n');
  const two = 'if screen_of lcodex -S -200 | grep -q \'thread/resume failed\'; then\n    echo "live-check: codex-provider: MEASURED project layer: honoured (codex refused the resume: $(screen_of lcodex -S -200 | grep -m1 \'thread/resume failed\'))"\n  else\n    echo "live-check: codex-provider: MEASURED project layer: not honoured for the provider (resumed; pane runs $(pane_cmd))"\n  fi\n';
  assert.match(run(two).out, /on EIGHT/u, 'mutant: two lookups quote another pane\'s text');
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
// The literals on this tree (delivery B2a): the readers stand only in conditions or as a function's last command;
// the unread classes are B2b's to bring to 0.
test('#292: how every read under docker/live takes its status (delivery B2a)', () => {
  assert.deepEqual(statusTable(), STATUS_B2A);
  for (const f of readdirSync(liveDir).filter((x) => x.endsWith('.sh')).sort()) for (const r of statusRows(f, readFileSync(join(liveDir, f), 'utf8'))) {
    if (r.what === 'screen_at' || r.what === 'capture_at') assert.ok(['condition', 'returned'].includes(r.cls), `${r.file}:${r.line} ${r.what}: ${r.cls}`);
  }
});
const STATUS_B2A = {
  'capture-pane': { primitive: 1, returned: 1, 'assigned-read': 5, condition: 1, pipeline: 10, 'or-true': 3 },
  capture_at: { returned: 1, condition: 1 },
  display: { condition: 1 },
  'display-message': { 'assigned-read': 8, 'assigned-unread': 3, 'in-substitution': 2, returned: 1 },
  screen_at: { condition: 8 },
  screen_of: { 'in-substitution': 9, pipeline: 12 },
};
