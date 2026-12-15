import './test-preload.mjs'; // first: the host refusal before any body (board #282)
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
const NAMES = ['agent_state', 'state_is', 'idle', 'state_wait', 'state_said', 'gpane', 'pane_said', 'screen_said', 'capture_at', 'screen_at', 'screen_tail', 'text_fact', 'slot_fact', 'screen_fact', 'wait_said', 'screen_word', 'settled_screen', 'agent_ready', 'screen_class', 'pane_cmd', 'ready_said'];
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
    const ready = (tmux: string, panes = "echo '%1 1'") => {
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
    // Board #292 (ruling 292-1 (D)): gpane's codes stop here; each not-identified pane is 1 with gpane's word.
    assert.equal(ready("echo 'kiro ready'", "echo '%9 0'"), '1 idle, its pane was not found', `${check}: no pane of that window (an empty target would capture the current pane)`);
    assert.equal(ready("echo 'kiro ready'", 'exit 1'), '1 idle, the pane list could not be read', `${check}: the pane list could not be read`);
    assert.equal(ready("echo 'kiro ready'", "echo '%1 1'; exit 1"), '1 idle, the pane list could not be read', `${check}: the list ends 1 after a row that looks valid (its bytes dropped)`);
    assert.equal(ready("echo 'kiro ready'", "echo '%1 1'; echo '%2 1'"), '1 idle, its name did not identify exactly one pane', `${check}: the name twice`);
    assert.equal(ready("echo 'kiro ready'", "echo 'x 1'"), '1 idle, the pane list could not be read', `${check}: an id that is not %N`);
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
    const noPane = defsOf(file.replace('p=$(gpane "$1") || { READY_AT=pane$?; return 1; }; ', '').replaceAll('-t "$p"', '-t "$(gpane "$1")"'));
    assert.notEqual(noPane, defsOf(file), `${check}: the pane mutant changes the text`);
    const dirP = mkdtempSync(join(tmpdir(), 'scr291p-'));
    try {
      writeFileSync(join(dirP, 'tmux'), "#!/bin/bash\ncase $1 in list-panes) echo '%9 0' ;; capture-pane) echo 'kiro ready' ;; esac\n"); chmodSync(join(dirP, 'tmux'), 0o755);
      assert.equal(run(noPane, [answer([['lomp', 'idle']])], `export PATH="${dirP}:$PATH"; r=0; agent_ready lomp || r=$?; echo $r`).split('\n')[0], '0', `${check}: the pane mutant is ready on another pane (the row above catches it)`);
    } finally { rmSync(dirP, { recursive: true, force: true }); }
    const dir = mkdtempSync(join(tmpdir(), 'scr291m-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) echo '%1 1' ;; capture-pane) printf 'part'; exit 73 ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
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

// Ruling 291-5, as rebuilt by board #292 (rulings 292-1, 292-2): gpane answers ONE pane id (%N) or a code; tmux does
// the comparing (its behaviour is validator-2's isolated measurement on tmux 3.2a and 3.5a, board #292 note 23, never a
// row here); these rows hold OUR lines over a stand-in tmux that prints the rows it is given and records its argv.
// The gate resolves the id ONCE per poll and both captures are asked of that id.
// THE MEASURED FORMAT TEXT for live/lomp (board #292 note 23, compared WHOLE: an edit of the expression turns this red
// and goes back to a measurement on both versions).
const MEASURED = '#{pane_id} #{&&:#{==:#{session_name},live},#{==:#{window_name},lomp}}';
const gp = (panes: string, script = 'r=0; p=$(gpane lomp) || r=$?; echo "$r [$p] $(pane_said $r)"', defs = defsOf(file)) => {
  const dir = mkdtempSync(join(tmpdir(), 'gp292-'));
  try {
    writeFileSync(join(dir, 'tmux'), `#!/bin/bash\nprintf '%s\\n' "$@" > ${dir}/argv\n[ "$1" = -S ] && shift 2\ncase $1 in list-panes) ${panes} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
    const out = run(defs, [answer([])], `export PATH="${dir}:$PATH"; ${script}`).split('\n')[0];
    let argv: string[] | null = null;
    try { argv = readFileSync(join(dir, 'argv'), 'utf8').replace(/\n$/u, '').split('\n'); } catch { argv = null; }
    return { out, argv };
  } finally { rmSync(dir, { recursive: true, force: true }); }
};
test('#291/#292: gpane answers one pane id or a code by tmux\'s own verdict rows; both captures of a poll are of that one id', () => {
  const g = (panes: string) => gp(panes).out;
  assert.equal(g("echo '%7 1'; echo '%8 0'"), '0 [%7] its pane was not looked up', 'exactly one row says 1');
  assert.equal(g("echo '%8 0'"), '1 [] its pane was not found', 'every row read and said 0, one unrelated pane');
  assert.equal(g("echo '%7 1'; echo '%9 1'"), '3 [] its name did not identify exactly one pane', 'two rows say 1 (the name twice, or a split window)');
  assert.equal(g("echo '%7 1'; exit 1"), '2 [] the pane list could not be read', 'the list ends 1 after a row that looks valid');
  assert.equal(g(':'), '2 [] the pane list could not be read', 'the list printed nothing and ended 0: no row is no reading');
  assert.equal(g("echo '%7 '"), '2 [] the pane list could not be read', 'a row with no verdict (a whole expression tmux could not expand, measured)');
  assert.equal(g("echo '%7 1'; echo 'x 0'"), '2 [] the pane list could not be read', 'a row whose id is not %N');
  assert.equal(g("echo '%7 1 lomp'"), '2 [] the pane list could not be read', 'a row with more than the verdict');
  assert.equal(g("echo '%7 2'"), '2 [] the pane list could not be read', 'a verdict that is not 0 or 1');
  // Ruling 292-3 (5), measured by validator-2: the list's bytes WHOLE, its end included.
  assert.equal(g("echo '%7 1'; echo"), '2 [] the pane list could not be read', 'a valid row, then an empty row at the end');
  assert.equal(g("echo '%7 1'; echo; echo"), '2 [] the pane list could not be read', 'a valid row, then two empty rows');
  assert.equal(g("echo '%8 0'; echo; echo '%7 1'"), '2 [] the pane list could not be read', 'an empty row between two');
  assert.equal(g("printf '%s' '%7 1'"), '2 [] the pane list could not be read', 'a last row with no line end');
  // The argv: the measured text WHOLE, as ONE argument; the caller's socket first when given, none otherwise.
  assert.deepEqual(gp("echo '%7 1'").argv, ['list-panes', '-a', '-F', MEASURED], 'the default server, the measured text');
  assert.deepEqual(gp("echo '%7 1'", 'p=$(gpane lomp /work/tmm-220/sock); echo "$p"').argv, ['-S', '/work/tmm-220/sock', 'list-panes', '-a', '-F', MEASURED], 'the caller\'s socket');
  // Ruling 292-3 (3): a socket argument given EMPTY is its own outcome, nothing asked, never the default server.
  const empty = gp("echo '%7 1'", 'r=0; p=$(gpane lomp "") || r=$?; echo "$r [$p] $(pane_said $r)"');
  assert.equal(empty.out, '5 [] its socket was given empty, nothing was asked', 'an empty socket argument');
  assert.equal(empty.argv, null, 'nothing asked for an empty socket argument');
  // The asked name, held before any call: refused names ask nothing (no argv recorded) and answer 4.
  for (const bad of ['lo mp', 'lomp}', 'lo,mp', '#{pane_id}', 'l\u00f6mp', '']) {
    const r = gp("echo '%7 1'", `r=0; p=$(gpane '${bad}') || r=$?; echo "$r [$p] $(pane_said $r)"`);
    assert.equal(r.out, '4 [] its name was refused before any lookup', `refused: '${bad}'`);
    assert.equal(r.argv, null, `nothing asked for '${bad}'`);
  }
  for (const ok of ['st-fg', 'ps10', 'le-codex-01', 'g_x', '07']) assert.equal(gp("echo '%7 1'", `p=$(gpane ${ok}); echo "$p"`).out, '%7', `accepted: ${ok}`);
  const dir = mkdtempSync(join(tmpdir(), 'gp291c-'));
  try {
    writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) echo '%7 1' ;; capture-pane) echo "$*" >> ${dir}/asked; echo 'kiro ready' ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
    assert.equal(run(defsOf(file), [answer([['lomp', 'idle']])], `export PATH="${dir}:$PATH"; agent_ready lomp; echo $?`).split('\n')[0], '0');
    assert.deepEqual(readFileSync(join(dir, 'asked'), 'utf8').trim().split('\n'), ['capture-pane -p -t %7', 'capture-pane -p -t %7'], 'both captures asked of the one id');
  } finally { rmSync(dir, { recursive: true, force: true }); }
  // Mutants, each caught by a row above (its name, the text it replaces, the plant, what the row wants).
  const MUTANTS: [string, string, string, string, string][] = [
    ['the first verdict 1 taken (the count not held)', '[ $n = 1 ] && { printf \'%s\' "$id"; return 0; }; [ $n = 0 ] && return 1; return 3;', '[ $n -ge 1 ] && { printf \'%s\' "$id"; return 0; }; return 1;', "echo '%7 1'; echo '%9 1'", '3'],
    ['the list\'s end ignored', 'printf .; exit $r) || return 2;', 'printf .; exit 0) || return 2;', "echo '%7 1'; exit 1", '2'],
    ['the bytes not checked whole (the substitution drops the end)', '; r=$?; printf .; exit $r) || return 2; l=${l%.}; [[ $l == *$\'\\n\' ]] || return 2; l=${l%$\'\\n\'};', ') || return 2;', "echo '%7 1'; echo", '2'],
    ['an empty socket taken as the default server', '[ $# -lt 2 ] || [ -n "$2" ] || return 5; ', '', "echo '%7 1'", '5'],
    ['a row with no verdict read as 0', '[[ $r =~ ^(%[0-9]+)\\ ([01])$ ]] || return 2;', '[[ $r =~ ^(%[0-9]+)\\ ?([01]?)$ ]] || return 2;', "echo '%7 '", '2'],
    ['the asked name not held', '[[ $1 =~ ^[A-Za-z0-9_-]+$ ]] || return 4;', '', "echo '%7 1'", '4'],
  ];
  for (const [name, from, to, plant, want] of MUTANTS) {
    assert.ok(file.includes(from), name);
    const script = name.startsWith('the asked') ? 'r=0; p=$(gpane \'lo mp\') || r=$?; echo "$r"' : name.startsWith('an empty socket') ? 'r=0; p=$(gpane lomp "") || r=$?; echo "$r"' : 'r=0; p=$(gpane lomp) || r=$?; echo "$r"';
    assert.equal(gp(plant, script).out, want, `the row for: ${name}`);
    assert.notEqual(gp(plant, script, defsOf(file.replace(from, to))).out, want, `mutant '${name}' passes its row`);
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
      binds += (l.match(/\bp=\$\(gpane "\$[0-9a-z]+"\)/gu) ?? []).length;
    });
  }
  assert.equal(binds, 5, 'the five bind the id first: settled_screen, screen_class (ctx-echo\'s and long-echo\'s control-line word), pane_cmd (#292 B2b), pane_note\'s pid (#292) and the /cost screen; screen_at binds its own with its socket word, and screen_of is gone (#292 B2c)');
});

// Note 76 (validator-2, measured at 1dfef165): slash_answered reads its capture's own status before its bytes.
test('#291: slash_answered answers yes only from a capture that succeeded, of the one pane', () => {
  const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const at = live.indexOf('if [ "$check" = write-guard ]; then');
  const block = live.slice(at, live.indexOf('\nfi\n', at));
  const local = ['slash_counts', 'slash_answered'].map((n) => fn(block, n)).join('\n');
  const ask = (capture: string, panes = "echo '%7 1'") => {
    const dir = mkdtempSync(join(tmpdir(), 'sl291-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) ${panes} ;; capture-pane) ${capture} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
      return run(`${defsOf(file)}\n${local}`, [answer([])], `export PATH="${dir}:$PATH"; r=0; slash_answered /cost gclaude || r=$?; echo $r`).split('\n')[0];
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  const cost = "printf '> /cost\\n  write ($0.1053)\\n'";
  assert.equal(ask(cost), '0', 'answered, on a capture that succeeded');
  // Board #292 B2a: slash_answered reads through screen_at, so a 'no' carries the read's own code: 6 the capture
  // ended non-zero, 1 its pane not found.
  assert.equal(ask(`${cost}; exit 73`), '6', 'the same bytes from a capture that ended 73: no');
  assert.equal(ask(cost, "echo '%9 0'"), '1', 'its pane not found: no capture, no');
});

test('#291: screen_class reads the word only from the one pane and a capture that succeeded', () => {
  const sc = (capture: string, panes = "echo '%7 1'") => {
    const dir = mkdtempSync(join(tmpdir(), 'sc291-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) ${panes} ;; capture-pane) ${capture} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
      return run(`${defsOf(file)}\npane_class() { grep -q 'API key' && echo no-credential || echo other; }`, [answer([])], `export PATH="${dir}:$PATH"; screen_class lomp`).split('\n')[0];
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  assert.equal(sc("echo 'No API key'"), 'no-credential', 'the caller\'s word for a screen read');
  assert.equal(sc("echo 'No API key'; exit 73"), 'its screen could not be read', 'the same bytes from a capture that ended 73');
  assert.equal(sc("echo 'No API key'", "echo '%9 0'"), 'its pane was not found', 'no pane of that name: no capture');
  assert.equal(sc("echo 'No API key'", 'exit 1'), 'the pane list could not be read', 'the list not read: gpane\'s word, no capture');
});

// Board #292 B2a (ruling 292-6 (2)): the ONE capture and the ONE named reader write a FIXED slot. Their first statement
// clears it and assigns the word on every path; a capture's bytes reach SCREEN only after it ended with success.
// The stand-in tmux records its argv; the slot starts stale ('old', 'read') so a path that leaves it shows.
const slotRun = (panes: string, capture: string, call: string, defs = defsOf(file)) => {
  const dir = mkdtempSync(join(tmpdir(), 'slot292-'));
  try {
    writeFileSync(join(dir, 'tmux'), `#!/bin/bash\nprintf '%s\\n' "$*" >> ${dir}/argv\n[ "$1" = -S ] && shift 2\ncase $1 in list-panes) ${panes} ;; capture-pane) ${capture} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
    const out = run(defs, [answer([])], `export PATH="${dir}:$PATH"; SCREEN=old; SCREEN_AT=read; r=0; ${call} || r=$?; echo "$r [$SCREEN] $SCREEN_AT"`).split('\n')[0];
    let argv: string[] = [];
    try { argv = readFileSync(join(dir, 'argv'), 'utf8').trim().split('\n'); } catch { argv = []; }
    return { out, argv };
  } finally { rmSync(dir, { recursive: true, force: true }); }
};
test('#292: capture_at and screen_at fill the fixed slot only from a capture that succeeded, and say every outcome', () => {
  assert.deepEqual(slotRun('', "echo 'kiro ready'", 'capture_at %7 -S -200'), { out: '0 [kiro ready] read', argv: ['capture-pane -p -S -200 -t %7'] }, "a read; '-S -200' is the history flag, the default server");
  assert.deepEqual(slotRun('', "echo 'kiro ready'", 'capture_at --socket /work/s %7'), { out: '0 [kiro ready] read', argv: ['-S /work/s capture-pane -p -t %7'] }, 'the socket only by --socket');
  assert.deepEqual(slotRun('', "echo 'kiro ready'", 'capture_at --socket "" %7'), { out: '5 [] its socket was given empty, nothing was asked', argv: [] }, 'an empty socket: nothing asked');
  assert.deepEqual(slotRun('', "printf 'part'; exit 73", 'capture_at %7').out, '6 [] its screen could not be read', 'a capture that printed bytes and ended 73: the slot empty');
  // The reviewer's read of B2a: the primitive asks nothing unless it was given a pane id's form.
  for (const bad of ['""', 'live:bare', 'lomp', '%', '%7x', '"%7 "']) assert.deepEqual(slotRun('', "echo 'kiro ready'", `capture_at ${bad}`), { out: '7 [] it was given no pane id, nothing was asked', argv: [] }, `no pane id: ${bad}`);
  assert.deepEqual(slotRun('', "echo 'kiro ready'", 'capture_at --socket /work/s live:bare'), { out: '7 [] it was given no pane id, nothing was asked', argv: [] }, 'a name after the socket');
  assert.deepEqual(slotRun("echo '%7 1'", "echo 'kiro ready'", 'screen_at lomp -S -60'), { out: '0 [kiro ready] read', argv: ['list-panes -a -F #{pane_id} #{&&:#{==:#{session_name},live},#{==:#{window_name},lomp}}', 'capture-pane -p -S -60 -t %7'] }, 'one lookup, then the capture of that id');
  assert.deepEqual(slotRun("echo '%7 0'", "echo 'kiro ready'", 'screen_at lomp').out, '1 [] its pane was not found', 'not found: nothing captured, the stale slot cleared');
  assert.deepEqual(slotRun("echo '%7 1'; exit 1", "echo 'kiro ready'", 'screen_at lomp').out, '2 [] the pane list could not be read');
  assert.deepEqual(slotRun("echo '%7 1'; echo '%8 1'", "echo 'kiro ready'", 'screen_at lomp').out, '3 [] its name did not identify exactly one pane');
  const idCheck = '[[ ${1-} =~ ^%[0-9]+$ ]] || { SCREEN_AT=$(screen_said 7); return 7; }; ';
  assert.ok(file.includes(idCheck), 'the id check');
  assert.equal(slotRun('', "echo 'kiro ready'", 'capture_at ""', defsOf(file.replace(idCheck, ''))).out, '0 [kiro ready] read', 'mutant: no id check reads whatever tmux picks');
  // Mutants: the bytes before the status; the word not assigned on a path.
  const early = 'local id=$1; shift; s=$(tmux ${sock:+-S "$sock"} capture-pane -p "$@" -t "$id" 2>/dev/null) || return 6; SCREEN=$s;';
  assert.ok(file.includes(early), 'the mutant\'s text');
  assert.equal(slotRun('', "printf 'part'; exit 73", 'capture_at %7', defsOf(file.replace(early, 'local id=$1; shift; SCREEN=$(tmux ${sock:+-S "$sock"} capture-pane -p "$@" -t "$id" 2>/dev/null) || return 6;'))).out.split(' ')[1], '[part]', 'mutant: the bytes before the status stay in the slot');
  const first = 'capture_at() { SCREEN=""; SCREEN_AT=$(screen_said 6); ';
  assert.ok(file.includes(first), 'the first statement');
  assert.equal(slotRun('', "echo x", 'capture_at --socket "" %7', defsOf(file.replace(first, 'capture_at() { '))).out, '5 [old] its socket was given empty, nothing was asked', 'mutant: the slot not cleared keeps a stale screen');
  // The two word variables say the same words through the same sayer.
  for (const code of ['1', '2', '3', '4', '5']) assert.equal(run(defsOf(file), [answer([])], `READY_AT=pane${code}; a=$(ready_said); b=$(screen_said ${code}); [ "$a" = "idle, $b" ] && echo same`).split('\n')[0], 'same', `pane${code}`);
  assert.equal(run(defsOf(file), [answer([])], 'READY_AT=noscreen; [ "$(ready_said)" = "idle, $(screen_said 6)" ] && echo same').split('\n')[0], 'same', 'noscreen');
});

// Ruling 292-9, B2c: screen_at's socket word (capture_at's own) and the ONE display reader, screen_tail.
test('#292 B2c: screen_at takes the socket as its own word; screen_tail prints a read screen\'s last lines, or one line of why', () => {
  // The socket: on both the lookup and the capture, one argv word even with a blank; empty or missing asks nothing.
  const sock = slotRun("echo '%7 1'", "echo 'kiro ready'", 'screen_at --socket "/work/a b" lomp -S -200');
  assert.deepEqual(sock, { out: '0 [kiro ready] read', argv: ['-S /work/a b list-panes -a -F #{pane_id} #{&&:#{==:#{session_name},live},#{==:#{window_name},lomp}}', '-S /work/a b capture-pane -p -S -200 -t %7'] }, 'the socket on both calls; capture\'s own -S still the history');
  for (const call of ['screen_at --socket "" lomp', 'screen_at --socket']) assert.deepEqual(slotRun("echo '%7 1'", "echo x", call), { out: '5 [] its socket was given empty, nothing was asked', argv: [] }, `${call}: nothing asked`);
  // screen_tail: its stdout and stderr apart (the display's lines; the one prefixed line when it is not made), and the
  // capture calls it made.
  const tail = (capture: string, call: string, panes = "echo '%7 1'") => {
    const dir = mkdtempSync(join(tmpdir(), 'tail292-'));
    try {
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\nprintf '%s\\n' "$*" >> ${dir}/argv\n[ "$1" = -S ] && shift 2\ncase $1 in list-panes) ${panes} ;; capture-pane) ${capture} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
      const r = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=pi-start\n${defsOf(file)}\n${call}\necho "end $?"`], { encoding: 'utf8', env: { PATH: `${dir}:${process.env.PATH ?? ''}` } });
      let argv: string[] = [];
      try { argv = readFileSync(join(dir, 'argv'), 'utf8').trim().split('\n'); } catch { argv = []; }
      return { out: r.stdout, err: r.stderr, captures: argv.filter((x) => x.includes('capture-pane')).length };
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  assert.deepEqual(tail("printf 'a\\n\\n  \\nb\\nc\\n\\n'", 'screen_tail 2 lomp'), { out: 'b|c|end 0\n', err: '', captures: 1 }, 'the last two non-blank lines, joined for one message');
  assert.deepEqual(tail("printf '\\n  \\n'", 'screen_tail 3 lomp'), { out: '(its screen read, blank)|end 0\n', err: '', captures: 1 }, 'a screen read and all blank: one line');
  assert.deepEqual(tail("printf 'part'; exit 73", 'screen_tail 3 lomp'), { out: '(its screen could not be read)|end 0\n', err: '', captures: 1 }, 'not read: its word, never the partial bytes');
  assert.deepEqual(tail('echo x', 'screen_tail 3 --socket /work/s lomp', "echo '%7 0'"), { out: '(its pane was not found)|end 0\n', err: '', captures: 0 }, 'the name after the socket word');
  // validator-2's round-1 finding: an all-digit count the trimming tool cannot use read a screen and said 'blank'.
  for (const n of ['0', '-1', 'x', '"3 "', '""', '10000', '99999999999999999999']) {
    assert.deepEqual(tail('echo screen', `screen_tail ${n} lomp`), { out: '(its line count was refused, nothing was asked)|end 0\n', err: '', captures: 0 }, `count ${n}: refused before any read`);
  }
  assert.equal(tail("printf 'a\\nb\\n'", 'screen_tail 9999 lomp').out, 'a|b|end 0\n', 'four digits: a count');
  // The trim's own status is read: a tail that fails is 'could not be shown', never blank.
  const broken = tail("printf 'a\\nb\\n'", 'tail() { return 1; }; screen_tail 2 lomp');
  assert.deepEqual(broken, { out: '(its screen was read and could not be shown)|end 0\n', err: '', captures: 1 }, 'the trim failed');
  // The selection apart from the trim: a selection that fails for another reason than choosing nothing is not blank.
  assert.equal(tail("printf 'a\\n'", 'grep() { return 2; }; screen_tail 2 lomp').out, '(its screen was read and could not be shown)|end 0\n', 'the selection failed');
  // The fact of a screen a check does not print: one prefixed line; a count of its own token; the word when not read.
  assert.deepEqual(tail("printf 'a\\n\\n b\\n'", 'screen_fact "the agent\'s screen" lomp -S -60'), { out: "live-check: pi-start: the agent's screen: read, 2 non-blank lines, not shown\nend 0\n", err: '', captures: 1 });
  assert.deepEqual(tail("printf 'part'; exit 73", 'screen_fact "the agent\'s screen" lomp'), { out: "live-check: pi-start: the agent's screen: not read: its screen could not be read\nend 0\n", err: '', captures: 1 }, 'not read: the word, never the partial bytes');
  assert.equal(tail("printf '\\n'", 'screen_fact "the agent\'s screen" lomp').out, "live-check: pi-start: the agent's screen: read, 0 non-blank lines, not shown\nend 0\n", 'a read screen with none');
  assert.equal(tail('echo x', 'text_fact "claude\'s screen" "$(printf \'a\\nb\\n\')"').out, "live-check: pi-start: claude's screen: read, 2 non-blank lines, not shown\nend 0\n");
  // It always answers 0 under the check's options, whatever the read did.
  for (const capture of ["echo x", "printf 'part'; exit 73"]) assert.match(tail(capture, 'screen_tail 3 lomp >/dev/null 2>&1; echo went-on').out, /went-on/u, 'it never ends the check');
});

// Ruling 292-6 (4), 291-7: a wait that reads a pane says on its FAIL line what its LAST poll read, in both directions
// (read then unread; unread then read), from codex-start's own until_ok and footer as they stand in the file. The
// clock is the row's: SECONDS steps 400 per sleep, so a 120 s wait polls once more after its first poll.
test('#292: a wait on a pane says what its last poll read, both ways', () => {
  const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const at = live.indexOf('if [ "$check" = codex-start ]; then');
  const block = live.slice(at, live.indexOf('\nfi\n', at));
  const local = ['until_ok', 'has_pane', 'footer'].map((n) => fn(block, n)).join('\n');
  const wait = (captures: string[], call = 'said=screen_word until_ok 120 "lc\'s footer" footer lc') => {
    const dir = mkdtempSync(join(tmpdir(), 'wait292-'));
    try {
      captures.forEach((c, i) => writeFileSync(join(dir, `c${i}`), c));
      writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) echo '%7 1' ;; capture-pane) k=$(cat ${dir}/k 2>/dev/null || echo 0); echo $((k + 1)) > ${dir}/k; f=${dir}/c$k; [ -e "$f" ] || f=${dir}/c${captures.length - 1}; bash "$f" ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
      return run(`${defsOf(file)}\nbad() { echo "FAIL ($*)"; }\n${local}`, [answer([])], `export PATH="${dir}:$PATH"; ${call} || echo ended`).split('\n').filter((l) => !l.startsWith('polls')).join('|');
    } finally { rmSync(dir, { recursive: true, force: true }); }
  };
  const read = "echo 'no footer yet'";
  const unread = "printf 'Context 5% used'; exit 73";
  assert.equal(wait([read, unread]), "FAIL (timed out after 120 s: lc's footer: its screen could not be read)|ended", 'read, then unread: the last poll\'s word');
  assert.equal(wait([unread, read]), "FAIL (timed out after 120 s: lc's footer: its screen read, the awaited text not on it)|ended", 'unread, then read');
  assert.equal(wait([unread, "echo 'Context 5% used'"]), '', 'unread, then the footer read: no FAIL, and no fact from the failed read');
  const pane = (panes: string) => { const dir = mkdtempSync(join(tmpdir(), 'hp292-')); try { writeFileSync(join(dir, 'tmux'), `#!/bin/bash\ncase $1 in list-panes) ${panes} ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755); return run(`${defsOf(file)}\nbad() { echo "FAIL ($*)"; }\n${local}`, [answer([])], `export PATH="${dir}:$PATH"; said=screen_word until_ok 30 "lc's pane" has_pane lc || echo ended`).split('\n')[0]; } finally { rmSync(dir, { recursive: true, force: true }); } };
  assert.equal(pane("echo '%7 0'"), "FAIL (timed out after 30 s: lc's pane: its pane was not found)");
  assert.equal(pane("echo '%7 1'; exit 1"), "FAIL (timed out after 30 s: lc's pane: the pane list could not be read)");
  // Mutant: a poll path that leaves the word unassigned prints an earlier wait's word.
  const stale = local.replace('footer() { screen_at "$1" && ', 'footer() { false && ');
  assert.notEqual(stale, local, 'the mutant\'s text');
  const dir = mkdtempSync(join(tmpdir(), 'wait292m-'));
  try {
    writeFileSync(join(dir, 'tmux'), '#!/bin/bash\nexit 0\n'); chmodSync(join(dir, 'tmux'), 0o755);
    assert.match(run(`${defsOf(file)}\nbad() { echo "FAIL ($*)"; }\n${stale}`, [answer([])], `export PATH="${dir}:$PATH"; SCREEN_AT="its pane was found"; said=screen_word until_ok 120 "lc's footer" footer lc || true`).split('\n')[0], /its pane was found/u, 'mutant: the earlier wait\'s word');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

// Ruling 292-7 (2), (3): a wait's FAIL line states an absence only when its LAST poll READ the screen; and only the
// poll that SAW the title announces it. The lines as they stand in the files, in both last-poll orders: the stand-in's
// capture answers one way until its last call and the other way at it (the ready loops poll 120 times and no more;
// the row's clock: the title wait polls twice).
const lastPoll = (defsText: string, script: string, before: string, last: string, at: number, count = false) => {
  const dir = mkdtempSync(join(tmpdir(), 'last292-'));
  try {
    writeFileSync(join(dir, 'tmux'), `#!/bin/bash\n[ "$1" = -S ] && shift 2\ncase $1 in list-panes) echo '%7 1' ;; capture-pane) k=$(cat ${dir}/k 2>/dev/null || echo 0); k=$((k + 1)); echo $k > ${dir}/k; if [ $k -ge ${at} ]; then ${last}; else ${before}; fi ;; esac\n`); chmodSync(join(dir, 'tmux'), 0o755);
    const out = run(`${defsOf(file)}\n${defsText}`, [answer([])], `export PATH="${dir}:$PATH"; ${script}`).split('\n').filter((l) => !l.startsWith('polls')).join('|');
    return count ? `${out}|captures ${readFileSync(join(dir, 'k'), 'utf8').trim()}` : out;
  } finally { rmSync(dir, { recursive: true, force: true }); }
};
test('#292: a wait states an absence only from a screen it read; only the poll that saw the title announces it', () => {
  const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8').split('\n');
  const read = "echo 'no marker here'";
  const unread = "printf 'part'; exit 73";
  for (const [check, name] of [['pi-tools', 'lpt'], ['asks', 'lask'], ['dsh-tools', 'ld87']]) {
    const i = live.findIndex((l) => l.startsWith(`  ready() { screen_at ${name} `));
    assert.ok(i > 0, check);
    const loop = live.slice(i + 1).findIndex((l) => l.startsWith('  seen=1; for _ in $(seq 1 120); do ready && { seen=0; break; }'));
    const text = [live[i], ...live.slice(i + 1, i + 2 + loop + 1)].filter((l) => !/^\s*#/u.test(l)).join('\n');
    const script = text.split('\n').slice(1).join('\n').replace(/; exit 1; \}$/u, '; echo "exit 1"; }');
    const absence = check === 'dsh-tools' ? 'no dsh prompt in 60 s' : "pi's footer never painted in 60 s";
    assert.match(lastPoll(text.split('\n')[0], script, unread, read, 120), new RegExp(`FAIL \\(${absence.replace(/[.']/gu, '.')}\\)`, 'u'), `${check}: the last poll read the screen: the absence`);
    assert.match(lastPoll(text.split('\n')[0], script, read, unread, 120), /FAIL \(timed out after 60 s: its screen could not be read\)/u, `${check}: the last poll did not read: no absence`);
    // validator-2's note 121: the FIRST poll sees it and the loop ends; no second poll may turn that into a FAIL.
    const seen = check === 'dsh-tools' ? "echo 'dsh ›'" : "echo '5%/200k'";
    const ok = lastPoll(text.split('\n')[0], script, seen, unread, 2, true);
    assert.match(ok, /is ready.*\|captures 1$/u, `${check}: the poll that saw it ends the wait, ONE capture, no second read`);
    assert.doesNotMatch(ok, /FAIL/u, `${check}: no FAIL after an early success`);
    const twice = script.replace(/^ {2}\[ "\$seen" = 0 \] && echo/mu, '  ready && echo');
    assert.notEqual(twice, script, `${check}: the mutant's text`);
    assert.match(lastPoll(text.split('\n')[0], twice, seen, unread, 2), /FAIL/u, `mutant of ${check}: a second poll after the loop turns an early success into a FAIL`);
  }
  const ev = readFileSync(join(repoRoot, 'docker/live/restore-evidence.sh'), 'utf8').split('\n');
  const t0 = ev.findIndex((l) => l.includes('t_end=$((SECONDS + 60)); until { capture_at --socket "$S" "$p"'));
  assert.ok(t0 > 0, 'the title wait');
  const end = ev.findIndex((l, j) => j > t0 && l.trim().startsWith('else say "codex: the title was not seen: $SCREEN_AT"; fi'));
  const title = ev.slice(t0, end + 1).filter((l) => !/^\s*#/u.test(l)).join('\n');
  const tscript = `S=/work/s; p=%7; say() { echo "say: $*"; }; ${title}`;
  const titled = "printf '  Live Titled 220\\nits last line\\n'";
  assert.equal(lastPoll('', tscript, read, titled, 2), 'say: codex: titled:   Live Titled 220', 'the poll that saw it announces it (its footer line, as the line always took it)');
  assert.equal(lastPoll('', tscript, unread, read, 2), 'say: codex: the title was not seen on its screen in 60 s', 'timed out on a read screen: not titled');
  assert.equal(lastPoll('', tscript, read, unread, 2), 'say: codex: the title was not seen: its screen could not be read', 'timed out on a failed read: its word');
  const old = title.replace(/if \[ "\$SCREEN_AT" = read \] && grep -q 'Live Titled 220' <<<"\$SCREEN"; then/u, 'if [ "$SCREEN_AT" = read ]; then');
  assert.notEqual(old, title, 'the mutant\'s text');
  assert.equal(lastPoll('', `S=/work/s; p=%7; say() { echo "say: $*"; }; ${old}`, unread, read, 2), 'say: codex: titled: no marker here', 'mutant: a timed-out read screen announced as titled');
});
