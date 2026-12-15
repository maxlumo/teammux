import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// Board #293 D1 (ruling 293-1 and its precisions, the contract of note 29): THE ONE BOUNDED tmm READ (tmm_read), THE
// ONE READ OF THE ROOM (room_has) and their sayers, run as docker/live/agent-idle.sh holds them over a stand-in tmm,
// inert (no gateway, no key, no tmux); then EVERY changed site's own lines, cut from live-check.sh as they stand, run
// three times (the reader answering read-and-seen, read-and-not-seen, not read) with three different outcomes.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
const idle = readFileSync(join(repoRoot, 'docker/live/agent-idle.sh'), 'utf8');
const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
/** One one-line function of agent-idle.sh as it stands. */
const fn = (name: string) => {
  const one = idle.split('\n').find((l) => l.startsWith(`  ${name}() {`));
  assert.ok(one?.trimEnd().endsWith('}'), name);
  return one;
};
const defs = ['tmm_read', 'tmm_said', 'room_has', 'room_said', 'text_fact'].map(fn).join('\n');
const tmmSecs = /^ {2}tmm_secs=(\d+)$/mu.exec(idle)?.[1];
const LOG = '[12-13 21:00] human: hello\n[12-13 21:01] [tmm] unconfirmed lpi: typed, no prompt\n[12-13 21:02] lpi: done';

/** Runs `script` after the functions, `tmm_secs` as the file sets it, over a stand-in tmm whose body is `tmm` (its
 * calls counted in the file `calls`); `stubs` adds stand-ins of other tools (name to body) ahead of PATH. */
function run(tmm: string, script: string, stubs: Record<string, string> = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'room293-'));
  try {
    writeFileSync(join(dir, 'log'), LOG);
    writeFileSync(join(dir, 'tmm'), `#!/bin/bash\necho x >> ${dir}/calls\n${tmm}\n`);
    chmodSync(join(dir, 'tmm'), 0o755);
    for (const [n, body] of Object.entries(stubs)) { writeFileSync(join(dir, n), `#!/bin/bash\n${body}\n`); chmodSync(join(dir, n), 0o755); }
    const t0 = Date.now();
    const r = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=asks\ntmm_secs=${tmmSecs}\n${defs}\n${script}\necho "calls $(cat ${dir}/calls 2>/dev/null | wc -l)"`], { encoding: 'utf8', timeout: 60_000, env: { PATH: `${dir}:${process.env.PATH ?? ''}`, D: dir } });
    return { out: r.stdout.trim(), secs: Math.floor((Date.now() - t0) / 1000), status: r.status };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}
const ONE = (args: string) => `r=0; room_has ${args} || r=$?; e=$TMM_END; echo "r=$r count=[$COUNT] match=[$MATCH] room=[\${#ROOM}] said=[$(room_said "$r" ${args.split(' ')[0]} "$e")]"`;

test('#293 D1: the bound is a stated figure with its reason', () => {
  assert.equal(tmmSecs, '30');
  assert.match(idle, /22 s \(its connect, 2 s,\n {2}# its auth reply and its method's reply, 10 s each: CONNECT_TIMEOUT and RPC_TIMEOUT in src-tauri\/src\/bin\/tmm\.rs/u);
});

test('#293 D1: room_has answers seen, read and not seen, and not read, each by its code, its slots set only on a read', () => {
  const seen = run('cat "$D/log"', ONE('30 80 "\\[tmm\\] unconfirmed lpi"'));
  assert.match(seen.out, /^r=0 count=\[1\] match=\[\[12-13 21:01\] \[tmm\] unconfirmed lpi: typed, no prompt\] room=\[\d+\] said=/u);
  const none = run('cat "$D/log"', ONE('30 80 "\\[tmm\\] unconfirmed lpx"'));
  assert.match(none.out, /^r=1 count=\[0\] match=\[\] room=\[\d+\] /u, 'read, no match: COUNT 0, the code 1');
  // A CLI that PRINTED the matching line and then ended 3: no reading, nothing of its bytes kept.
  const failed = run('cat "$D/log"; exit 3', ONE('30 80 "\\[tmm\\] unconfirmed lpi"'));
  assert.equal(failed.out.split('\n')[0], 'r=2 count=[] match=[] room=[0] said=[the room was not read: it ended with 3; its bound 30 s]');
  const fixed = run('printf "%s\\n" "x] lomp: [tmm] restarted lomp: fresh"', ONE('30 40 -F "] lomp: [tmm] restarted lomp"'));
  assert.match(fixed.out, /^r=0 count=\[1\] match=\[x\] lomp: \[tmm\] restarted lomp: fresh\]/u, '-F matches the text as written');
});

test('#293 D1: tmm_read keeps a child\'s bytes only when it ended with success', () => {
  const R = 'r=0; tmm_read 30 ask list --project live || r=$?; e=$TMM_END; echo "r=$r out=[$OUT] said=[$(tmm_said "$r" 30 "the ask list" "$e")]"';
  assert.match(run('printf "one\\ntwo\\n"', R).out, /^r=0 out=\[one\ntwo\] /u);
  assert.match(run('printf "one\\ntwo\\n"; exit 3', R).out, /^r=2 out=\[\] said=\[the ask list was not read: it ended with 3; its bound 30 s\]/u);
});

test('#293 D1: a refused argument or an unmade file asks nothing; a failed match is its own code', () => {
  for (const args of ['30 0 "x"', '0 80 "x"', '30 12345 "x"', '30 80', '30 80 a b', '30 80 ""', '30 80 -F ""']) {
    const r = run('cat "$D/log"', ONE(args));
    assert.match(r.out, /^r=4 count=\[\] match=\[\] room=\[0\] said=\[the room was not asked: its read was refused\]\ncalls 0$/u, args);
  }
  const nofile = run('cat "$D/log"', ONE('30 80 "lpi"'), { mktemp: 'exit 1' });
  assert.match(nofile.out, /^r=6 count=\[\] .*said=\[the room was not read: its output file could not be made or read\]\ncalls 0$/u);
  // mktemp answers a path that cannot be opened for writing (a directory): 6, and the child never runs.
  const unopened = run('cat "$D/log"', `mkdir "$D/adir"; ${ONE('30 80 "lpi"')}`, { mktemp: 'echo "$D/adir"' });
  assert.match(unopened.out, /^r=6 count=\[\] .*said=\[the room was not read: its output file could not be made or read\]\ncalls 0$/u);
  // The READ BACK has its own failure: the stand-in child removes its output file and ends 0.
  const unread = run('f=$(readlink /proc/$$/fd/1); cat "$D/log"; rm -f "$f"', ONE('30 80 "lpi"'));
  assert.match(unread.out, /^r=6 count=\[\] match=\[\] room=\[0\] said=\[the room was not read: its output file could not be made or read\]\ncalls 1$/u);
  const nomatch = run('cat "$D/log"', ONE('30 80 "lpi"'), { grep: 'exit 2' });
  assert.match(nomatch.out, /^r=5 count=\[\] match=\[\] room=\[0\] said=\[the room was read and its match failed\]/u);
});

test('#293 D1: a failed read after a good one leaves nothing of the first; two reads keep each one\'s whole sentence', () => {
  const twice = run('k=$(cat "$D/calls" | wc -l); [ "$k" = 1 ] && { cat "$D/log"; exit 0; }; cat "$D/log"; exit 7', `${ONE('30 80 "lpi"')}\n${ONE('30 80 "lpi"')}`);
  assert.match(twice.out, /^r=0 count=\[2\] match=\[\[12-13 21:01\] \[tmm\] unconfirmed lpi[\s\S]*\nr=2 count=\[\] match=\[\] room=\[0\] said=\[the room was not read: it ended with 7; its bound 30 s\]\ncalls 2$/u);
  // The first FAILS (ends 7), the second reads: the first's sentence, said after both, keeps its own figure.
  const order = run('k=$(cat "$D/calls" | wc -l); [ "$k" = 1 ] && exit 7; cat "$D/log"', 'r1=0; room_has 30 80 "lpi" || r1=$?; e1=$TMM_END; r2=0; room_has 30 80 "lpi" || r2=$?; e2=$TMM_END; echo "first: $(room_said "$r1" 30 "$e1")"; echo "second: $r2"');
  assert.match(order.out, /^first: the room was not read: it ended with 7; its bound 30 s\nsecond: 0\n/u);
});

test('#293 D1: the bound is effective: a child that ignores TERM and leaves a holder of its output is ended; a child ending with the bounding tool\'s code is said with no cause', () => {
  // The holder leaves the bounding tool's process group (setsid), so the tool's group signal does not reach it: it
  // keeps the child's output open for 20 s after the child was ended. The reader did not wait for it when the holder
  // is STILL ALIVE as the reader returns (no clock in the assertion).
  const stall = run('trap "" TERM; setsid sh -c \'echo $$ > "$D/holder"; exec sleep 20\' & sleep 20', `${ONE('2 80 "lpi"')}\nif [ -s "$D/holder" ]; then h=$(cat "$D/holder"); if kill -0 "$h" 2>/dev/null; then echo "holder alive"; kill "$h"; else echo "holder gone"; fi; else echo "no holder started"; fi`);
  assert.match(stall.out, /^r=2 count=\[\] match=\[\] room=\[0\] said=\[the room was not read: it ended with 137; its bound 2 s\]\nholder alive\n/u);
  const own = run('exit 124', ONE('30 80 "lpi"'));
  assert.match(own.out, /^r=2 .*said=\[the room was not read: it ended with 124; its bound 30 s\]/u, 'no cause named from the code');
});

// THE SITES: every line of live-check.sh that calls a reader of this delivery, with the lines after it that decide on
// its code, run with the reader standing in for each of its answers. Each entry: the site's first line (a fragment
// of it), what it prints for the codes 0, 1 and not read (2 for room_has; 2 and 6 for tmm_read).
const READ_LINE = /(room_has|tmm_read) "\$tmm_secs"/u;
const SITES: [string, string, string, string][] = [
  ['ask list --project live --output json', 'went on', '', 'FAIL (the ask list was not read: it ended with 7; its bound 30 s)'],
  ['ask list --project live --all', 'live-check: asks: the ask list with --all: read, 2 non-blank lines, not shown', '', 'live-check: asks: the ask list with --all was not read: it ended with 7; its bound 30 s'],
  ['80 "\\[tmm\\] unconfirmed $w" || rh=$?; re=$TMM_END; case $rh in 0) bad "$w: unconfirmed" ;; 1) ;; *) bad "$w: unconfirmed reports not judged', 'BAD lpi: unconfirmed', 'went on', 'BAD lpi: unconfirmed reports not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['200 \'\\[tmm\\] unconfirmed lpi\' || rh=$?; re=$TMM_END; case $rh in 1) ok "busy', 'BAD busy: 1 unconfirmed reports', 'OK busy: no unconfirmed report', 'BAD busy: unconfirmed reports not counted: the room was not read: it ended with 7; its bound 30 s'],
  ['200 \'\\[tmm\\] unconfirmed lpi\' || rh=$?; re=$TMM_END; case $rh in 1) ok "idle', 'BAD idle: 1 unconfirmed reports', 'OK idle: no unconfirmed report', 'BAD idle: unconfirmed reports not counted: the room was not read: it ended with 7; its bound 30 s'],
  ['40 -F "] lomp: done-177"', 'OK the window\'s final is posted', 'BAD no \'lomp: done-177\' in the room', 'BAD the window\'s final not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['40 -F "] lomp: sub-done-177"', 'BAD the sub-agent\'s final was posted as lomp\'s reply', 'OK no sub-agent final in the room', 'BAD the sub-agent\'s final not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['resumed its newest conversation', 'OK room: x] lomp: [tmm] restarted lomp: resumed its newest conversation 01a2abcd: 01a20000 is not in its home', 'BAD the room did not say it resumed the newest, by its id', 'BAD the room\'s restart line not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['which holds none for this directory', 'OK room: x] lomp: [tmm] restarted lomp: fresh conversation: 01a20000 is not in its home, which holds none for this directory', 'BAD the room did not say fresh for this directory', 'BAD the room\'s restart line not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['cross-provider restart line', 'live-check: codex-provider: cross-provider restart line: x [tmm] restarted lcodex: fresh conversation: its chat was started on p and codex is now on p2', 'live-check: codex-provider: FAIL (the room did not say why)', 'live-check: codex-provider: FAIL (the cross-provider restart line not judged: the room was not read: it ended with 7; its bound 30 s)'],
  ['agreeing project and home restart line', 'live-check: codex-provider: agreeing project and home restart line: x [tmm] restarted lcodex: fresh conversation: its chat was started on p2 and codex is now on p', 'live-check: codex-provider: FAIL (agreeing layers: no fresh start with its reason)', 'live-check: codex-provider: FAIL (the agreeing project and home restart line not judged: the room was not read: it ended with 7; its bound 30 s)'],
  ['bad "$b: unconfirmed"', 'BAD codex: unconfirmed', 'went on', 'BAD codex: unconfirmed reports not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['80 "undelivered"', 'BAD codex: undelivered: x undelivered (too long): y', 'went on', 'BAD codex: undelivered reports not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['bad "codex steer: unconfirmed"', 'BAD codex steer: unconfirmed', 'went on', 'BAD codex steer: unconfirmed reports not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['ok "$b: an unconfirmed report"; ', 'OK codex: an unconfirmed report', 'verdict yes', 'OK codex: unconfirmed reports not judged: the room was not read: it ended with 7; its bound 30 s'],
  ['] lcodex: picked\'', 'live-check: codex-picker: FAIL (answered under the picker)', 'went on', 'live-check: codex-picker: FAIL (whether it answered under the picker not judged: the room was not read: it ended with 7; its bound 30 s)'],
  ['\'single word picked\'', 'went on', 'live-check: codex-picker: FAIL (the line is in the room 0 times)', 'live-check: codex-picker: FAIL (the line in the room not counted: the room was not read: it ended with 7; its bound 30 s)'],
  ['] lcodex: toggled\'', 'live-check: codex-picker: FAIL (answered under /experimental)', 'went on', 'live-check: codex-picker: FAIL (whether it answered under /experimental not judged: the room was not read: it ended with 7; its bound 30 s)'],
  ['\'single word toggled\'', 'went on', 'live-check: codex-picker: FAIL (the toggled line is in the room 0 times)', 'live-check: codex-picker: FAIL (the toggled line in the room not counted: the room was not read: it ended with 7; its bound 30 s)'],
];
/** What a site's MATCH holds on a seen read: a line its own case accepts (written here, from the site's sentence). */
const MATCHES: Record<string, string> = {
  'resumed its newest conversation': 'x] lomp: [tmm] restarted lomp: resumed its newest conversation 01a2abcd: 01a20000 is not in its home',
  'which holds none for this directory': 'x] lomp: [tmm] restarted lomp: fresh conversation: 01a20000 is not in its home, which holds none for this directory',
  'cross-provider restart line': 'x [tmm] restarted lcodex: fresh conversation: its chat was started on p and codex is now on p2',
  'agreeing project and home restart line': 'x [tmm] restarted lcodex: fresh conversation: its chat was started on p2 and codex is now on p',
  '80 "undelivered"': 'x undelivered (too long): y',
};
/** The site's lines: the reader's line, and the lines after it that decide on its code. */
function siteAt(lines: string[], k: number) {
  const out = [lines[k]];
  for (let j = k + 1; j < lines.length && /^\s*(case \$rh in|\[ \$rh = 0 \]|list=\$OUT|if \[ \$rh = 0 \]|case \$verdict in)/u.test(lines[j]); j++) out.push(lines[j]);
  return out.join('\n');
}
function siteRun(code: string, k: number, match: string, before = 'yes') {
  const reader = `room_has() { ROOM=""; MATCH=""; COUNT=""; OUT=""; TMM_END=""; case ${k} in 0) ROOM=log; MATCH=${JSON.stringify(match)}; COUNT=1; return 0 ;; 1) ROOM=log; COUNT=0; return 1 ;; *) TMM_END=7; return ${k} ;; esac; }; tmm_read() { OUT=""; TMM_END=""; case ${k} in 0) OUT=$(printf 'one\\n\\ntwo\\n'); return 0 ;; 1) return 1 ;; *) TMM_END=7; return ${k} ;; esac; }`;
  const stubs = `ok() { echo "OK $*"; }; bad() { echo "BAD $*"; rc=1; }; verdict_line() { echo "VERDICT $*"; }; rc=0; w=lpi; b=codex; provider=p; own=01a2abcdef; verdict=${before}`;
  const said = ['tmm_said', 'room_said', 'text_fact'].map(fn).join('\n');
  const body = code.replace(/(^|\n)\s+/gu, '$1');
  const r = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=asks\ntmm_secs=30\n${said}\n${stubs}\n${reader}\n${body}\necho "went on"\necho "verdict $verdict"`], { encoding: 'utf8' });
  return `${r.stdout}${r.stderr}`.trim();
}
test('#293 D1: every changed site decides on its reader\'s code: three answers, three outcomes, the not-read one by its word', () => {
  const lines = live.split('\n');
  const sites = lines.flatMap((l, k) => (READ_LINE.test(l) ? [k] : []));
  assert.equal(sites.length, 22, 'the sites of this delivery: one more or one less turns this red');
  let checked = 0;
  for (const k of sites) {
    const code = siteAt(lines, k);
    const hits = SITES.filter(([frag]) => code.includes(frag));
    const entry = hits.length ? hits[hits.length - 1] : undefined;
    assert.ok(entry, `live-check.sh:${k + 1}: a site with no row: ${lines[k].trim().slice(0, 100)}`);
    const [frag, seen, none, unread] = entry;
    const match = Object.entries(MATCHES).find(([f]) => frag.includes(f) || code.includes(f))?.[1] ?? 'x [tmm] unconfirmed lpi: y';
    const isTmmRead = /tmm_read "\$tmm_secs"/u.test(code);
    const answers = isTmmRead ? [0, 2, 6] : [0, 1, 2];
    const outs = answers.map((a) => siteRun(code, a, match));
    assert.equal(new Set(outs).size, 3, `live-check.sh:${k + 1}: three answers give three outcomes:\n${outs.join('\n---\n')}`);
    assert.ok(outs[0].includes(seen), `live-check.sh:${k + 1}: read and seen: ${seen}\n${outs[0]}`);
    if (!isTmmRead) assert.ok(none === '' || outs[1].includes(none), `live-check.sh:${k + 1}: read and not seen: ${none}\n${outs[1]}`);
    assert.ok(outs[isTmmRead ? 1 : 2].includes(unread), `live-check.sh:${k + 1}: not read: ${unread}\n${outs[isTmmRead ? 1 : 2]}`);
    if (isTmmRead) assert.match(outs[2], /its output file could not be made or read/u, `live-check.sh:${k + 1}: no file`);
    // The verdict line for the three answers, from both states before the site (nothing changed yet; an earlier
    // line already changed it): an unread room is its own state whatever came before.
    const verdictOf = (o: string) => o.split('\n').find((l) => l.startsWith('VERDICT'));
    if (code.includes('case $verdict in')) {
      assert.deepEqual(outs.map(verdictOf), ['VERDICT codex measured-changed', 'VERDICT codex measured-unchanged', 'VERDICT codex not-measured:the-room-could-not-be-read'], `live-check.sh:${k + 1}: the verdict line for the three answers`);
      assert.deepEqual(answers.map((a) => verdictOf(siteRun(code, a, match, 'changed'))), ['VERDICT codex measured-changed', 'VERDICT codex measured-changed', 'VERDICT codex not-measured:the-room-could-not-be-read'], `live-check.sh:${k + 1}: after an earlier change`);
      // An earlier line that could not read its fact (planted): the first thing not read is the word, never replaced.
      assert.deepEqual(answers.map((a) => verdictOf(siteRun(code, a, match, 'unread:the-store-could-not-be-read'))), Array(3).fill('VERDICT codex not-measured:the-store-could-not-be-read'), `live-check.sh:${k + 1}: after an earlier unread fact`);
    }
    checked++;
  }
  assert.equal(checked, 22);
});

// The ask list's CONSUMER (validator-2's control): a list read with success is parsed with its own status; a list that
// cannot be parsed or has another shape is a FAIL by name, never an end with no line. The site's lines are cut from
// the reader's call through the absence test, and the parser is the file's own.
test('#293 D1: asks: the ask list is judged valid, absent or unusable, each by its own line', () => {
  const lines = live.split('\n');
  const a = lines.findIndex((l) => l.includes('tmm_read "$tmm_secs" ask list --project live --output json'));
  const b = lines.findIndex((l, i) => i > a && l.includes('[[ $seq =~ ^[0-9]+$ ]]'));
  // TWO CHANNELS (the reviewer's form, round 3): the parser's EXIT says which case it is (0 a record matched, its seq
  // printed; 3 the list was read and no record matched; anything else could not be used) and its output is only ever
  // the matched record's seq, held to digits in the shell; an empty or odd seq of a match is never the absence.
  assert.ok(a > 0 && b > a && b - a < 14, 'the site');
  const code = lines.slice(a, b + 1).map((l) => l.trim()).join('\n');
  const said = ['tmm_said'].map(fn).join('\n');
  const valid = JSON.stringify({ asks: [{ seq: 4, asker: 'lask', question: 'Live check 106: pick one', options: [{ key: 'A' }, { key: 'B' }], recommend: 'A' }] });
  const runWith = (out: string, consumer = '') => {
    const r = spawnSync('bash', ['-c', `set -euo pipefail\ntmm_secs=30\n${said}\ntmm_read() { OUT=${JSON.stringify(out)}; TMM_END=""; return 0; }\n${consumer}\n${code}\necho "seq $seq"`], { encoding: 'utf8' });
    return `${r.stdout.split('\n').filter((l) => !l.startsWith('live-check: asks: tmm ask list: ')).join('\n').trim()} | exit ${r.status}`;
  };
  assert.equal(runWith(valid), 'seq 4 | exit 0');
  assert.equal(runWith('{"asks": []}'), 'live-check: asks: FAIL (no open ask by lask with its options) | exit 1');
  // A record that does not match is not the ask, whatever else it holds: the absence is TRUE of such a list (ruling
  // 293-3 (c): the types of a record's other fields are not judged).
  assert.equal(runWith('{"asks": [{"asker": null}]}'), 'live-check: asks: FAIL (no open ask by lask with its options) | exit 1');
  // A consumer that ends with a code that is none of the three (a stand-in python3): could not be used, never the
  // absence.
  // The whole list is matched (validator-2's control on round 2): the ask in the SECOND place is found.
  const second = JSON.stringify({ asks: [{ seq: 2, asker: 'other', question: 'q', options: [], recommend: 'A' }, JSON.parse(valid).asks[0]] });
  assert.equal(runWith(second), 'seq 4 | exit 0');
  const unrelated = (n: number) => ({ seq: n, asker: 'other', question: 'q', options: [], recommend: 'A' });
  assert.equal(runWith(JSON.stringify({ asks: [unrelated(1), unrelated(2)] })), 'live-check: asks: FAIL (no open ask by lask with its options) | exit 1', 'two unrelated records');
  assert.equal(runWith(JSON.stringify({ asks: [JSON.parse(valid).asks[0], { ...JSON.parse(valid).asks[0], seq: 9 }] })), 'seq 4 | exit 0', 'two matching: the first');
  assert.equal(runWith(JSON.stringify({ asks: [JSON.parse(valid).asks[0], 5] })), 'live-check: asks: FAIL (the ask list was read and could not be used) | exit 1', 'an element that is not a record');
  for (const c of [1, 2, 4, 127, 141]) assert.equal(runWith(valid, `python3() { cat >/dev/null; return ${c}; }`), 'live-check: asks: FAIL (the ask list was read and could not be used) | exit 1', `code ${c}`);
  // Covered, each through the file's own consumer: no output, broken JSON, a top-level list, a top-level null, an
  // object without the key, the key holding null, an empty object, false, zero, an empty text; and a MATCHING record
  // whose seq is not digits (the one value the site uses afterwards, held where it is taken).
  const matching = (seq: unknown) => JSON.stringify({ asks: [{ seq, asker: 'lask', question: 'Live check 106: pick one', options: [{ key: 'A' }, { key: 'B' }], recommend: 'A' }] });
  for (const bad of ['', '{', '[]', 'null', '{"other": []}', '{"asks": null}', '{"asks": {}}', '{"asks": false}', '{"asks": 0}', '{"asks": ""}', '{"asks": 3}', matching(null), matching('4x'), matching(-1), matching(''), matching(' '), matching([4])]) assert.equal(runWith(bad), 'live-check: asks: FAIL (the ask list was read and could not be used) | exit 1', `'${bad}'`);
});
