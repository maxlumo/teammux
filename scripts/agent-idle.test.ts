// Board #291 (ruling 291-1): the ONE reader of an agent's state under docker/live (agent_state, and idle, state_is,
// state_wait, state_said on it), run as the file holds it over a stand-in tmm, inert: no gateway, no key, no tmux.
// The clock is the row's (rulings 285-7, 285-8): SECONDS is unset, then set, so it is a plain variable, and the
// stand-in sleep steps it; no real second passes.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
const file = readFileSync(join(repoRoot, 'docker/live/agent-idle.sh'), 'utf8');
/** One one-line function of the file as it stands. */
const fn = (text: string, name: string) => {
  const one = text.split('\n').find((l) => l.startsWith(`  ${name}() {`));
  assert.ok(one?.trimEnd().endsWith('}'), name);
  return one;
};
const NAMES = ['agent_state', 'state_is', 'idle', 'state_wait', 'state_said', 'gpane', 'settled_screen', 'agent_ready', 'screen_class', 'ready_said'];
const defsOf = (text: string) => NAMES.map((n) => fn(text, n)).join('\n');

/** An agent list answer: `panes` (null: the field missing) and the agents. */
const answer = (agents: [string, string][], panes: string | null = 'ok') => JSON.stringify({ ...(panes === null ? {} : { panes }), agents: agents.map(([name, state]) => ({ name, state })) });

/** Runs `script` after the functions, over a stand-in tmm that answers, one poll after another, from `answers`
 * (the last repeats): a JSON text, or `exit N <text>` to end N after printing it. Each sleep steps SECONDS by 400. */
function run(defs: string, answers: string[], script: string, node?: string) {
  const dir = mkdtempSync(join(tmpdir(), 'idle291-'));
  try {
    answers.forEach((a, i) => writeFileSync(join(dir, `a${i}`), a));
    writeFileSync(join(dir, 'n'), '0');
    const tmm = join(dir, 'tmm');
    writeFileSync(tmm, `#!/bin/bash\nk=$(cat ${dir}/n); echo $((k + 1)) > ${dir}/n\nf=${dir}/a$k; [ -e "$f" ] || f=${dir}/a${answers.length - 1}\nt=$(cat "$f")\ncase $t in "exit "*) c=\${t#exit }; printf '%s' "\${c#* }"; exit "\${c%% *}" ;; esac\nprintf '%s' "$t"\n`);
    chmodSync(tmm, 0o755);
    // A plant of the parser itself (ruling 291-2 (2)): a node that prints `node` and then ends 73.
    if (node !== undefined) { writeFileSync(join(dir, 'node'), `#!/bin/bash\nprintf '%s' '${node}'\nexit 73\n`); chmodSync(join(dir, 'node'), 0o755); }
    const r = spawnSync('bash', ['-c', `set -euo pipefail\nunset SECONDS; SECONDS=0\nsleep() { SECONDS=$((SECONDS + 400)); }\n${defs}\n${script}\necho "polls $(cat ${dir}/n)"`], { encoding: 'utf8', env: { PATH: `${dir}:${process.env.PATH ?? ''}` } });
    return r.stdout.trim();
  } finally { rmSync(dir, { recursive: true, force: true }); }
}
const once = (defs: string, a: string[]) => run(defs, a, 'r=0; idle lomp || r=$?; echo "$r $(state_said idle)"');

// Each a list answer, what idle answers for lomp, and what the poll is said as.
const CASES: [string, string[], string][] = [
  ['idle', [answer([['lomp', 'idle']])], '0 idle'],
  ['running', [answer([['lomp', 'running']])], '1 not idle: running'],
  ['a name that ENDS with the bound one, idle, while it runs', [answer([['alias-lomp', 'idle'], ['lomp', 'running']])], '1 not idle: running'],
  ['a name that BEGINS with the bound one, idle, while it runs', [answer([['lomp2', 'idle'], ['lomp', 'running']])], '1 not idle: running'],
  ['panes failed, the row idle', [answer([['lomp', 'idle']], 'failed')], '2 its state could not be read'],
  ['panes absent, the row idle', [answer([['lomp', 'idle']], 'absent')], '2 its state could not be read'],
  ['panes MISSING, the row idle', [answer([['lomp', 'idle']], null)], '2 its state could not be read'],
  ['a duplicate exact name', [answer([['lomp', 'idle'], ['lomp', 'idle']])], '2 its state could not be read'],
  ['the agent absent', [answer([['lomp2', 'idle']])], '2 its state could not be read'],
  ['a state word the product does not name', [answer([['lomp', 'asleep']])], '2 its state could not be read'],
  ['the CLI ending 1 after valid-looking output', [`exit 1 ${answer([['lomp', 'idle']])}`], '2 its state could not be read'],
  ['not JSON', ['lomp [pi] idle'], '2 its state could not be read'],
];

test('#291: agent_state reads the exact agent from the structured list only; idle and state_said answer by that one read', () => {
  const defs = defsOf(file);
  for (const [label, a, want] of CASES) assert.equal(once(defs, a), `${want}\npolls 1`, label);
  assert.equal(run(defs, [answer([['lomp', 'waiting']])], 'agent_state lomp; echo'), 'waiting\npolls 1', 'agent_state prints the word');
  assert.equal(run(defs, [answer([['lomp', 'running']])], 'r=0; state_is lomp running || r=$?; echo "$r $(state_said running)"'), '0 running\npolls 1', 'state_is for another word');
  // Ruling 291-2 (2): 0 with exactly one word, or 2 with none, whatever the parser itself ended with.
  const good = [answer([['lomp', 'idle']])];
  const planted = (node: string) => run(defs, good, 'r=0; w=$(agent_state lomp) || r=$?; echo "$r [$w]"', node);
  assert.equal(planted('idle'), '2 []\npolls 1', 'a parser that printed idle and then ended 73: 2, its bytes dropped');
  assert.equal(planted(''), '2 []\npolls 1', 'a silent parser that ended 73: 2');
  assert.equal(run(defs, good, 'r=0; w=$(agent_state lomp) || r=$?; echo "$r [$w]"'), '0 [idle]\npolls 1', 'the real parser: 0 and one word');
});

// Ruling 291-2 (3): a ready() wait says the last thing its last poll looked at.
test('#291: ready_said names what the last poll of ready() looked at last', () => {
  const defs = defsOf(file);
  const said = (at: string, a: string[]) => run(defs, a, `idle lomp || true; ${at}; ready_said`).split('\n')[0];
  assert.equal(said('READY_AT=state', [answer([['lomp', 'running']])]), 'not idle: running');
  assert.equal(said('READY_AT=state', ['exit 1 x']), 'its state could not be read');
  assert.equal(said('READY_AT=mark', [answer([['lomp', 'idle']])]), 'idle, its start mark still present');
  assert.equal(said('READY_AT=screen', [answer([['lomp', 'idle']])]), 'idle, its screen not settled');
});

test('#291: state_wait answers its LAST poll, and state_said says that poll, never a second read (the clock is the row\'s)', () => {
  const defs = defsOf(file);
  const wait = (a: string[], secs: number) => run(defs, a, `r=0; state_wait lomp idle ${secs} 2 || r=$?; echo "$r $(state_said idle)"`);
  const ok = answer([['lomp', 'idle']]); const busy = answer([['lomp', 'running']]); const bad = 'exit 1 x';
  assert.equal(wait([bad, ok], 1000), '0 idle\npolls 2', 'a failed read, then idle: the wait ends idle');
  assert.equal(wait([ok], 0), '0 idle\npolls 1', 'idle at once');
  assert.equal(wait([busy, bad], 400), '2 its state could not be read\npolls 2', 'known, then failed at the deadline: the deadline says the failure');
  assert.equal(wait([bad, busy], 400), '1 not idle: running\npolls 2', 'failed, then known at the deadline: the deadline says the word');
  assert.equal(wait([busy], 1000), '1 not idle: running\npolls 4', 'four polls at 0, 400, 800, 1200 s on the stepped clock');
  // The clock form's own control (rulings 285-7, 285-8): an ordinary SECONDS keeps a letter; bash's special one does not.
  assert.equal(spawnSync('bash', ['-c', 'unset SECONDS; SECONDS=x; echo "$SECONDS"'], { encoding: 'utf8' }).stdout, 'x\n');
});

// Each mutant of the file's text, by name: some row above must turn red on it.
const MUTANTS: [string, string, string][] = [
  ['the name matched by its end', 'x.name === process.argv[1]', 'String(x.name).endsWith(process.argv[1])'],
  ['panes not read', 'j.panes !== "ok"', 'false'],
  ['any state word taken', '!["running", "waiting", "idle", "starting", "exited"].includes(m[0].state)', 'false'],
  ['the CLI\'s end ignored', 'l=$(tmm agent list --project live --output json) || return 2', 'l=$(tmm agent list --project live --output json || true)'],
  ['a duplicate taken', 'm.length !== 1', 'm.length < 1'],
  ['the wait answers its first poll', '[ $r = 0 ] && return 0; [ $SECONDS -ge $end ] && return $r;', 'return $r;'],
  ['the parser\'s own end passed through', '"$1" <<<"$l") || return 2;', '"$1" <<<"$l") || true;'],
];
test('#291: each mutant of the reader turns a row red', () => {
  for (const [name, from, to] of MUTANTS) {
    assert.ok(file.includes(from), `${name}: its text is in the file`);
    const defs = defsOf(file.replace(from, to));
    const red = CASES.some(([, a, want]) => once(defs, a) !== `${want}\npolls 1`) || run(defs, ['exit 1 x', answer([['lomp', 'idle']])], 'r=0; state_wait lomp idle 1000 2 || r=$?; echo $r') !== '0\npolls 2'
      || run(defs, [answer([['lomp', 'idle']])], 'r=0; w=$(agent_state lomp) || r=$?; echo "$r [$w]"', 'idle') !== '2 []\npolls 1';
    assert.ok(red, `mutant '${name}' is caught`);
  }
});

// Ruling 291-1 (3): every read of an agent's state under docker/live goes through agent_state; the lines below are
// DISPLAY only (printed for a person, never read as a fact) and are named here by their text.
const DISPLAY = [
  'tmm agent list --project live | grep lpi || true',
  'tmm agent list --project live',
  'detail() { tmm agent list --project live 2>/dev/null | grep -E "(^|[^a-z0-9])$1 \\[" | head -1; }',
  'say "$cell: agents: $(tmm agent list --project live 2>&1 | tr \'\\n\' \'|\' | cut -c1-600)"',
  'step agent-list-start - - 0 -- kv3_to agent-list-start.txt tmm agent list --project live',
  'step agent-list-door-v3 - - 0 -- kv3_to agent-list-2-door-v3.txt tmm agent list --project live',
  'step agent-list-moved - - 0 -- kv3_to agent-list-3-moved-before-question.txt tmm agent list --project live',
  'kv3_list_end() { tmm agent list --project live >"$out/agent-list-end.txt" 2>&1 || return $?; local a s; for a in lk3 lk2; do s=$(agent_state "$a") || s="could not be read"; echo "$a $s"; done >"$out/states-end.txt"; }',
];
test('#291: no line under docker/live reads an agent\'s state but agent_state; one idle, defined once', () => {
  const dir = join(repoRoot, 'docker/live');
  const reads: string[] = []; const idles: string[] = [];
  for (const name of readdirSync(dir).filter((f) => f.endsWith('.sh')).sort()) {
    const text = readFileSync(join(dir, name), 'utf8');
    text.split('\n').forEach((l, i) => {
      if (/^\s*#/u.test(l)) return;
      if (l.includes('tmm agent list')) reads.push(`${name}:${i + 1}: ${l.trim()}`);
      if (/^\s*(idle|settled_screen|agent_ready|gpane)\(\) \{/u.test(l)) idles.push(`${name} ${l.trim().split('(')[0]}`);
      assert.doesNotMatch(l, /\\\[\[a-z\]\*\\\] (idle|running)|\\\[codex\\\] running|\\\[pi\\\] \\\(/u, `${name}:${i + 1}: a pattern over the printed list`);
    });
  }
  const structured = reads.filter((r) => r.includes('--output json'));
  assert.deepEqual(structured.map((r) => r.split(':')[0]), ['agent-idle.sh'], 'the one structured read is agent_state\'s');
  assert.ok(structured[0].includes('agent_state() {'), structured[0]);
  for (const r of reads.filter((x) => !x.includes('--output json'))) assert.ok(DISPLAY.includes(r.slice(r.indexOf(': ') + 2)), `not a named display line: ${r}`);
  assert.deepEqual(idles.sort(), ['agent-idle.sh agent_ready', 'agent-idle.sh gpane', 'agent-idle.sh idle', 'agent-idle.sh settled_screen'], 'idle, the screen read, agent_ready and gpane are each defined once');
  // Ruling 291-2 (1): a display line is one whose output nothing reads again. The saved lists (kiro-v3's agent-list-*
  // files) are read again ONLY by the export's tripwire count (kiro-export.mjs's count over every raw byte, never a
  // word of them): no other line names those files, and the report reads its states from states-end.txt.
  const kv3 = readFileSync(join(dir, 'kiro-v3.sh'), 'utf8');
  const names = [...kv3.matchAll(/agent-list-[a-z0-9-]+\.txt/gu)].map((m) => m[0]);
  for (const n of new Set(names)) assert.equal(names.filter((x) => x === n).length, 1, `${n}: written once, read by nothing in kiro-v3.sh`);
  assert.doesNotMatch(readFileSync(join(dir, 'kiro-export.mjs'), 'utf8'), /agent-list/u, 'the export names no saved list');
});

// Ruling 291-2 (1), note 36: the kiro report's state words are ONE closed list in its writer and its grammar, and it is
// agent_state's five states and 'could not be read'.
test('#291: the kiro report\'s state words are agent_state\'s five and could not be read, in writer and grammar alike', () => {
  const dir = join(repoRoot, 'docker/live');
  const kv3 = readFileSync(join(dir, 'kiro-v3.sh'), 'utf8');
  const exp = readFileSync(join(dir, 'kiro-export.mjs'), 'utf8');
  const five = /\[((?:"[a-z]+"(?:, )?)+)\]\.includes\(m\[0\]\.state\)/u.exec(fn(file, 'agent_state'))![1].split(', ').map((w) => w.slice(1, -1)).sort();
  const writer = /if st in \(((?:'[a-z]+'(?:, )?)+)\) else 'could not be read'/u.exec(kv3)![1].split(', ').map((w) => w.slice(1, -1)).sort();
  const grammar = /'state \{agent\} \(\?:([a-z |]+)\)'/u.exec(exp)![1].split('|').sort();
  assert.deepEqual(writer, five, 'the writer keeps exactly agent_state\'s five');
  assert.deepEqual(grammar, [...five, 'could not be read'].sort(), 'the grammar accepts the five and could not be read');
  assert.ok(kv3.includes('st = said.get(agent, "could not be read")') && kv3.includes('s=$(agent_state "$a") || s="could not be read"'), 'a missing or unread word is could not be read');
});

// Ruling 291-4 (2): a screen read that failed is UNREAD, whatever it printed. The ONE agent_ready and settled_screen
// (the file's own), over a stand-in tmux.
test('#291: agent_ready takes a screen as settled only from two successful equal captures; a failed capture is said apart', () => {
  for (const check of ['the file']) {
    const local = '';
    const ready = (tmux: string, panes = "echo '%1 lomp'") => {
      const dir = mkdtempSync(join(tmpdir(), 'scr291-'));
      try {
        writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) ${panes} ;; capture-pane) k=$(cat ${dir}/c 2>/dev/null || echo 0); echo $((k + 1)) > ${dir}/c; ${tmux} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
        return run(`${defsOf(file)}\n${local}`, [answer([['lomp', 'idle']])], `export PATH="${dir}:$PATH"; r=0; agent_ready lomp || r=$?; [ $r = 0 ] && echo 0 || echo "$r $(ready_said)"`).split('\n')[0];
      } finally { rmSync(dir, { recursive: true, force: true }); }
    };
    assert.equal(ready("echo 'kiro ready'"), '0', `${check}: two successful equal captures`);
    assert.equal(ready('echo "frame $k"'), '1 idle, its screen not settled', `${check}: two successful captures that differ`);
    assert.equal(ready("printf 'part'; exit 73"), '1 idle, its screen could not be read', `${check}: equal partial bytes, each capture ending 73`);
    assert.equal(ready('exit 73'), '1 idle, its screen could not be read', `${check}: no bytes, ending 73`);
    // validator-2, note 67: the agent's own pane, found first; any capture of another pane is no reading of it.
    assert.equal(ready("echo 'kiro ready'", "echo '%9 other'"), '1 idle, its pane was not found', `${check}: no pane of that window (an empty target would capture the current pane)`);
    assert.equal(ready("echo 'kiro ready'", 'exit 1'), '1 idle, its pane was not found', `${check}: the pane list could not be read`);
    assert.equal(ready("echo 'kiro ready'", "echo '%1 lomp'; exit 1"), '1 idle, its pane was not found', `${check}: the list ends 1 after a row that looks valid (its bytes dropped)`);
    assert.equal(ready("echo 'kiro ready'", "echo '%1 lomp'; echo '%2 lomp'"), '1 idle, its pane was not found', `${check}: the name twice`);
    assert.equal(ready("echo 'kiro ready'", "echo '%1 alias-lomp'"), '1 idle, its pane was not found', `${check}: only a window whose name ends with the agent's`);
    assert.equal(ready("echo 'kiro ready'", "echo 'x lomp'"), '1 idle, its pane was not found', `${check}: an id that is not %N`);
    // Ruling 291-4 (2), note 62: 2 ONLY when the agent's state could not be read; every other not-ready is 1.
    const dir0 = mkdtempSync(join(tmpdir(), 'scr291s-'));
    try {
      writeFileSync(join(dir0, 'tmux'), "#!/bin/bash\necho 'kiro ready'\n"); chmodSync(join(dir0, 'tmux'), 0o755);
      assert.equal(run(defsOf(file), ['exit 1 x'], `export PATH="${dir0}:$PATH"; r=0; agent_ready lomp || r=$?; echo "$r $(ready_said)"`).split('\n')[0], '2 its state could not be read', `${check}: the roster not read`);
      assert.equal(run(defsOf(file), [answer([['lomp', 'running']])], `export PATH="${dir0}:$PATH"; r=0; agent_ready lomp || r=$?; echo "$r $(ready_said)"`).split('\n')[0], '1 not idle: running', `${check}: not idle`);
    } finally { rmSync(dir0, { recursive: true, force: true }); }
    // Mutant: the capture's end not read (as at 7be80e0d).
    const old = defsOf(file.replaceAll(' 2>/dev/null) || { READY_AT=noscreen; return 1; }', ' 2>/dev/null)'));
    assert.notEqual(old, defsOf(file), `${check}: the mutant changes the text`);
    // Mutant: the pane not looked up first (as at 1dfef165): the empty target's capture answers for the agent.
    const noPane = defsOf(file.replace('p=$(gpane "$1") || { READY_AT=nopane; return 1; }; ', '').replaceAll('-t "$p"', '-t "$(gpane "$1")"'));
    assert.notEqual(noPane, defsOf(file), `${check}: the pane mutant changes the text`);
    const dirP = mkdtempSync(join(tmpdir(), 'scr291p-'));
    try {
      writeFileSync(join(dirP, 'tmux'), "#!/bin/bash\ncase $1 in list-panes) echo '%9 other' ;; capture-pane) echo 'kiro ready' ;; esac\n"); chmodSync(join(dirP, 'tmux'), 0o755);
      assert.equal(run(noPane, [answer([['lomp', 'idle']])], `export PATH="${dirP}:$PATH"; r=0; agent_ready lomp || r=$?; echo $r`).split('\n')[0], '0', `${check}: the pane mutant is ready on another pane (the row above catches it)`);
    } finally { rmSync(dirP, { recursive: true, force: true }); }
    const dir = mkdtempSync(join(tmpdir(), 'scr291m-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) echo '%1 lomp' ;; capture-pane) printf 'part'; exit 73 ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
      assert.equal(run(old, [answer([['lomp', 'idle']])], `export PATH="${dir}:$PATH"; r=0; agent_ready lomp || r=$?; echo $r`).split('\n')[0], '0', `${check}: the mutant takes failed captures as ready (the row above catches it)`);
    } finally { rmSync(dir, { recursive: true, force: true }); }
  }
});

// Ruling 291-4 (1): no call of a wait under docker/live leaves its status to end the check silently: every call of
// state_wait, wait_idle, ready and pace is under 'if', 'until' or 'until_ok', or followed by '||'; a turn's call of
// its wait prints its own sentence first (counted from the files).
test('#291: no wait is called bare', () => {
  const dir = join(repoRoot, 'docker/live');
  let calls = 0;
  for (const name of readdirSync(dir).filter((f) => f.endsWith('.sh')).sort()) {
    readFileSync(join(dir, name), 'utf8').split('\n').forEach((l, i) => {
      if (/^\s*#/u.test(l)) return;
      for (const m of l.matchAll(/(?:^|[;{&|(]\s*|\s)(state_wait|wait_idle) [^;}|]*/gu)) {
        // A definition: the name itself, or wait_idle's body that only hands its wait's status to its callers (counted there).
        if (l.slice(m.index!).trimStart().startsWith(`${m[1]}() {`) || /^\s*wait_idle\(\) \{ state_wait [^;]*; \}$/u.test(l)) continue;
        calls++;
        const after = l.slice(m.index! + m[0].length);
        const before = l.slice(0, m.index!);
        assert.ok(/^\s*\|\|/u.test(after) || /\b(if|until)\s*$/u.test(before), `${name}:${i + 1}: a bare wait: ${l.trim()}`);
      }
    });
  }
  assert.ok(calls >= 10, `the waits were found (${calls})`);
});

// Ruling 291-5: gpane answers ONE pane id (%N) or fails; the gate resolves it ONCE per poll and both captures are
// asked of that id (the stand-in tmux records each capture's own target).
test('#291: gpane answers one pane id or fails; both captures of a poll are of that one id', () => {
  const g = (panes: string) => {
    const dir = mkdtempSync(join(tmpdir(), 'gp291-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) ${panes} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
      return run(defsOf(file), [answer([])], `export PATH="${dir}:$PATH"; r=0; p=$(gpane lomp) || r=$?; echo "$r [$p]"`).split('\n')[0];
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  assert.equal(g("echo '%7 lomp'; echo '%8 other'"), '0 [%7]', 'one window of that name');
  assert.equal(g("echo '%8 other'"), '1 []', 'the name absent, one unrelated pane');
  assert.equal(g("echo '%7 lomp'; echo '%9 lomp'"), '1 []', 'the name twice');
  assert.equal(g("echo '%7 lomp'; exit 1"), '1 []', 'the list ends 1 after a row that looks valid');
  assert.equal(g("echo '%7 alias-lomp'; echo '%8 lomp2'"), '1 []', 'names that end or begin with it');
  assert.equal(g("echo 'x lomp'"), '1 []', 'an id that is not %N');
  const dir = mkdtempSync(join(tmpdir(), 'gp291c-'));
  try {
    writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) echo '%7 lomp' ;; capture-pane) echo "$*" >> ${dir}/asked; echo 'kiro ready' ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
    assert.equal(run(defsOf(file), [answer([['lomp', 'idle']])], `export PATH="${dir}:$PATH"; agent_ready lomp; echo $?`).split('\n')[0], '0');
    assert.deepEqual(readFileSync(join(dir, 'asked'), 'utf8').trim().split('\n'), ['capture-pane -p -t %7', 'capture-pane -p -t %7'], 'both captures asked of the one id');
  } finally { rmSync(dir, { recursive: true, force: true }); }
  // Mutants, each caught by a row above: two matches taken (the first), the list's end ignored.
  for (const [name, from, to, plant] of [['two matches taken (the count and the id form, its two guards)', 'END{exit n==1?0:1}\') || return 1; [[ $p =~ ^%[0-9]+$ ]] || return 1;', 'END{exit 0}\') || return 1;', "echo '%7 lomp'; echo '%9 lomp'"], ['the list\'s end ignored', "2>/dev/null) || return 1; p=", '2>/dev/null) || true; p=', "echo '%7 lomp'; exit 1"]] as const) {
    assert.ok(file.includes(from), name);
    const defs = defsOf(file.replace(from, to));
    const d = mkdtempSync(join(tmpdir(), 'gp291m-'));
    try {
      writeFileSync(join(d, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) ${plant} ;; esac\n`); chmodSync(join(d, 'tmux'), 0o755);
      assert.notEqual(run(defs, [answer([])], `export PATH="${d}:$PATH"; r=0; p=$(gpane lomp) || r=$?; echo "$r"`).split('\n')[0], '1', `mutant '${name}' answers success`);
    } finally { rmSync(d, { recursive: true, force: true }); }
  }
});

// Ruling 291-5 (d) and note 76: no tmux call under docker/live takes its target from gpane inside an argument; every
// caller binds the id first, and its capture's own status is read before its bytes.
test('#291: no tmux call takes a target from gpane inside an argument', () => {
  const dir = join(repoRoot, 'docker/live');
  let binds = 0;
  for (const name of readdirSync(dir).filter((f) => f.endsWith('.sh')).sort()) {
    readFileSync(join(dir, name), 'utf8').split('\n').forEach((l, i) => {
      if (/^\s*#/u.test(l)) return;
      assert.doesNotMatch(l, /-t "\$\(gpane/u, `${name}:${i + 1}: a target from gpane inside an argument`);
      assert.doesNotMatch(l, /capture-pane [^;]*-t "\$p"( 2>\/dev\/null)? \| ?pane_class/u, `${name}:${i + 1}: a capture piped on without its status`);
      binds += (l.match(/p=\$\(gpane "\$[0-9a-z]+"\)/gu) ?? []).length;
    });
  }
  assert.equal(binds, 4, 'the four bind the id first: settled_screen, screen_class (ctx-echo\'s and long-echo\'s control-line word), slash_answered, the /cost screen');
});

// Note 76 (validator-2, measured at 1dfef165): slash_answered reads its capture's own status before its bytes.
test('#291: slash_answered answers yes only from a capture that succeeded, of the one pane', () => {
  const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const at = live.indexOf('if [ "$check" = write-guard ]; then');
  const block = live.slice(at, live.indexOf('\nfi\n', at));
  const local = ['slash_counts', 'slash_answered'].map((n) => fn(block, n)).join('\n');
  const ask = (capture: string, panes = "echo '%7 gclaude'") => {
    const dir = mkdtempSync(join(tmpdir(), 'sl291-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) ${panes} ;; capture-pane) ${capture} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
      return run(`${defsOf(file)}\n${local}`, [answer([])], `export PATH="${dir}:$PATH"; r=0; slash_answered /cost gclaude || r=$?; echo $r`).split('\n')[0];
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  const cost = "printf '> /cost\\n  write ($0.1053)\\n'";
  assert.equal(ask(cost), '0', 'answered, on a capture that succeeded');
  assert.equal(ask(`${cost}; exit 73`), '1', 'the same bytes from a capture that ended 73: no');
  assert.equal(ask(cost, "echo '%9 other'"), '1', 'its pane not found: no capture, no');
});

test('#291: screen_class reads the word only from the one pane and a capture that succeeded', () => {
  const sc = (capture: string, panes = "echo '%7 lomp'") => {
    const dir = mkdtempSync(join(tmpdir(), 'sc291-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) ${panes} ;; capture-pane) ${capture} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
      return run(`${defsOf(file)}\npane_class() { grep -q 'API key' && echo no-credential || echo other; }`, [answer([])], `export PATH="${dir}:$PATH"; screen_class lomp`).split('\n')[0];
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  assert.equal(sc("echo 'No API key'"), 'no-credential', 'the caller\'s word for a screen read');
  assert.equal(sc("echo 'No API key'; exit 73"), 'its screen could not be read', 'the same bytes from a capture that ended 73');
  assert.equal(sc("echo 'No API key'", "echo '%9 other'"), 'its pane was not found', 'no pane of that name: no capture');
});
