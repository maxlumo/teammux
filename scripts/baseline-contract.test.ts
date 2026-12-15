import './test-preload.mjs'; // first: no inherited GIT_ variable reaches this file's git (board #253)
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

// Board #159 B0: the cross-version check of the sleep pin's BASELINE (testing.md § the ratchet).
// The pin compares the source with the table of the SAME version, so a change that edits both
// passes it: #142 round 1 raised the pin's own row from 2 to 3 that way, and only the verifier's
// script saw it. Each row here is a scratch git repository with a minimal table.
const SCRIPT = resolve(dirname(fileURLToPath(import.meta.url)), 'baseline-contract.mjs');
const PIN = 'src-tauri/src/sleep_pin_tests.rs';
const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '..');

type Rows = [string, number, string][];
const table = (rows: Rows) => `//! the pin\nconst BASELINE: &[(&str, usize, &str)] = &[\n${rows.map(([f, n, l]) => `    ("${f}", ${n}, "${l}"),\n`).join('')}];\n\nfn word() -> String { String::new() }\n`;

// Board #231: the skip pin is required at the tip, so every fixture repository carries one (an empty
// table) unless a row stages its absence.
const SKIP_PIN = 'src-tauri/src/skip_pin_tests.rs';
function repo(withSkipPin = true) {
  const dir = mkdtempSync(join(tmpdir(), 'baseline-contract-'));
  const git = (...a: string[]) => {
    const r = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...a], { cwd: dir, encoding: 'utf8' });
    assert.equal(r.status, 0, r.stderr);
    return r.stdout.trim();
  };
  git('init', '-q');
  const put = (path: string, text: string) => { mkdirSync(dirname(join(dir, path)), { recursive: true }); writeFileSync(join(dir, path), text); };
  const commit = (msg: string) => { git('add', '-A'); git('commit', '-q', '--allow-empty', '-m', msg); return git('rev-parse', 'HEAD'); };
  const check = (...args: string[]) => spawnSync(process.execPath, [SCRIPT, ...args], { cwd: dir, encoding: 'utf8' });
  if (withSkipPin) put(SKIP_PIN, table([]));
  return { dir, put, commit, check, done: () => rmSync(dir, { recursive: true, force: true }) };
}
const BASE: Rows = [['src/a.rs', 5, 'test'], ['src/b.rs', 2, 'production'], ['src/sleep_pin_tests.rs', 2, 'test']];

/** A base with BASE, a tip with `tip` (committed, or left in the working tree when `worktree`). */
function judge(tip: Rows | string, worktree = false) {
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    const base = r.commit('base');
    r.put(PIN, typeof tip === 'string' ? tip : table(tip));
    const out = worktree ? r.check(base) : r.check(base, r.commit('tip'));
    return { status: out.status, text: out.stdout + out.stderr };
  } finally { r.done(); }
}

test('an unchanged, a lowered and a removed row are accepted (exit 0)', () => {
  assert.equal(judge(BASE).status, 0);
  const lowered = judge([['src/a.rs', 3, 'test'], BASE[1], BASE[2]]);
  assert.equal(lowered.status, 0, lowered.text);
  assert.match(lowered.text, /^lowered src\/a\.rs: 5 -> 3$/mu);
  const removed = judge([BASE[0], BASE[2]]);
  assert.equal(removed.status, 0, removed.text);
  assert.match(removed.text, /^removed src\/b\.rs: 2 -> 0$/mu);
  assert.match(removed.text, /^total: 9 -> 7$/mu);
});

test('an existing row that rises breaks the contract (exit 1), named with both counts', () => {
  const r = judge([['src/a.rs', 6, 'test'], BASE[1], BASE[2]]);
  assert.equal(r.status, 1, r.text);
  assert.match(r.text, /^ROSE src\/a\.rs: 5 -> 6$/mu);
});

// #142 round 1: the pin's own row went from 2 to 3, its source edited in the same change, so the
// pin (source vs. its own table) passed. Two versions of the table catch it.
test('the #142 round-1 incident: the pin\'s own row 2 -> 3 is a rise', () => {
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    const base = r.commit('base');
    r.put(PIN, table([BASE[0], BASE[1], ['src/sleep_pin_tests.rs', 3, 'test']]) + '\n// one more sleep line in the pin itself\n');
    const out = r.check(base, r.commit('round 1'));
    assert.equal(out.status, 1, out.stdout + out.stderr);
    assert.match(out.stdout, /^ROSE src\/sleep_pin_tests\.rs: 2 -> 3$/mu);
  } finally { r.done(); }
});
// The same incident on this repository's own history was a row of its own until board #230:
// #142's base 8824a82c and its round-1 tip 39ed81db (validator-2's temp/142/baseline-contract.py
// found it then), where the script printed `ROSE src/sleep_pin_tests.rs: 2 -> 3` and
// `total: 382 -> 377`, exit 1: a row rose although the TOTAL FELL. Git's automatic gc pruned
// both commits on 2026-12-09 (unreachable since the 12-03 history rewrite); no clone or bundle
// holds them and boards #142 and #159 record only those figures, not the two tables, so the
// row could only skip. It was removed (ruling 230-1). Its shape, a rise caught while the total
// FELL, is held by the next row on a staged table; only the real tables' figures are a record.

// The script's first rule, 'a row that rises breaks the contract WHATEVER THE TOTAL' (#142's own
// incident: the total fell while the pin's row rose). Every other rise row raises the total too,
// so this is the one row that tells a rise from a rising total (board #230).
test('a row that rises breaks the contract while the total falls (exit 1)', () => {
  const r = judge([['src/a.rs', 3, 'test'], BASE[1], ['src/sleep_pin_tests.rs', 3, 'test']]);
  assert.equal(r.status, 1, r.text);
  assert.match(r.text, /^ROSE src\/sleep_pin_tests\.rs: 2 -> 3$/mu);
  assert.match(r.text, /^lowered src\/a\.rs: 5 -> 3$/mu);
  assert.match(r.text, /^total: 9 -> 8$/mu);
  assert.match(r.text, /^BROKEN: the baseline rose between /mu);
  assert.doesNotMatch(r.text, /TOTAL ROSE/u);
});

test('a move is accepted only with the sum conserved: a new row must be paid by lowerings', () => {
  const move = judge([['src/a.rs', 2, 'test'], BASE[1], BASE[2], ['src/a_tests.rs', 3, 'test']]);
  assert.equal(move.status, 0, move.text);
  assert.match(move.text, /^new src\/a_tests\.rs: 3$/mu);
  assert.match(move.text, /^total: 9 -> 9$/mu);
  const unpaid = judge([...BASE, ['src/c.rs', 1, 'test']]);
  assert.equal(unpaid.status, 1, unpaid.text);
  assert.match(unpaid.text, /^TOTAL ROSE: 9 -> 10 \(new rows 1, lowered 0\)$/mu);
  const short = judge([['src/a.rs', 4, 'test'], BASE[1], BASE[2], ['src/a_tests.rs', 3, 'test']]);
  assert.equal(short.status, 1, short.text);
  assert.match(short.text, /^TOTAL ROSE: 9 -> 11 \(new rows 3, lowered 1\)$/mu);
});

test('the tip may be the working tree', () => {
  const r = judge([['src/a.rs', 7, 'test'], BASE[1], BASE[2]], true);
  assert.equal(r.status, 1, r.text);
  assert.match(r.text, /^ROSE src\/a\.rs: 5 -> 7$/mu);
});

// Ruling B5c-1 (#159 note 180): a table whose start and end are both present with zero rows is a
// stated fact, every row removed, not a table the script cannot read; a missing or unterminated
// table stays exit 2.
test('an empty table (start and end, zero rows) is every row removed (exit 0)', () => {
  const r = judge([]);
  assert.equal(r.status, 0, r.text);
  assert.match(r.text, /^removed src\/a\.rs: 5 -> 0$/mu);
  assert.match(r.text, /^all rows removed, total 9 -> 0$/mu);
  assert.match(r.text, /^ok: the baseline did not rise/mu);
  const r2 = repo();
  try {
    r2.put(PIN, table([]));
    const base = r2.commit('base');
    const again = r2.check(base, r2.commit('tip'));
    assert.equal(again.status, 0, again.stdout + again.stderr);
    assert.match(again.stdout, /^total: 0 -> 0$/mu, 'empty to empty removes nothing');
  } finally { r2.done(); }
});

test('what it cannot read it refuses (exit 2), never a pass', () => {
  const cases: [string, RegExp][] = [
    ['//! no table here\n', /no BASELINE table/u],
    ['const BASELINE: &[(&str, usize, &str)] = &[\n    ("src/a.rs", 5, "test"),\n    ("src/b.rs", five, "test"),\n];\n', /line 3 of src-tauri\/src\/sleep_pin_tests\.rs is not a \("path", count, "label"\) row/u],
    ['const BASELINE: &[(&str, usize, &str)] = &[\n    ("src/a.rs", 5, "test"),\n    ("src/a.rs", 1, "test"),\n];\n', /src\/a\.rs is listed twice/u],
    ['const BASELINE: &[(&str, usize, &str)] = &[\n    ("src/a.rs", 5, "test"),\n', /the BASELINE table has no end/u],
  ];
  for (const [text, why] of cases) {
    const r = judge(text);
    assert.equal(r.status, 2, `${why}: ${r.text}`);
    assert.match(r.text, why);
    assert.match(r.text, /cannot tell/u);
  }
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    r.commit('base');
    const bad = r.check('no-such-ref');
    assert.equal(bad.status, 2, bad.stdout + bad.stderr);
    assert.match(bad.stderr, /cannot read src-tauri\/src\/sleep_pin_tests\.rs at no-such-ref/u);
    assert.equal(r.check().status, 2, 'a base is required');
    const nogit = spawnSync(process.execPath, [SCRIPT, 'HEAD'], { cwd: r.dir, encoding: 'utf8', env: { ...process.env, PATH: '/nonexistent' } });
    assert.equal(nogit.status, 2, nogit.stdout + nogit.stderr);
    assert.match(nogit.stderr, /cannot tell: git cannot run/u);
  } finally { r.done(); }
});

test('the cfg(test) statics in production files are reported for both versions', () => {
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    r.put('src-tauri/src/x.rs', 'fn a() {}\n#[cfg(test)]\nstatic ONE: u8 = 1;\n');
    r.put('src-tauri/src/y_tests.rs', '#[cfg(test)]\nstatic NOT_PRODUCTION: u8 = 1;\n');
    const base = r.commit('base');
    r.put('src-tauri/src/z.rs', '#[cfg(test)]\n\nthread_local! {\n    static T: u8 = 0;\n}\n#[cfg(test)]\npub(crate) static P: u8 = 0;\n#[cfg(test)]\nmod tests {}\n');
    const out = r.check(base, r.commit('tip'));
    assert.equal(out.status, 0, out.stdout + out.stderr);
    assert.match(out.stdout, /^cfg\(test\) statics in production files: base 1, tip 3 \(\+2\)$/mu);
  } finally { r.done(); }
});

test('on this repository: HEAD against its own working tree keeps the contract', () => {
  const out = spawnSync(process.execPath, [SCRIPT, 'HEAD'], { cwd: REPO, encoding: 'utf8' });
  assert.equal(out.status, 0, out.stdout + out.stderr);
  assert.match(out.stdout, /^total: \d+ -> \d+$/mu);
  assert.match(out.stdout, /^cfg\(test\) statics in production files: base \d+, tip \d+/mu);
});

// Reviewer and validator-2 on afd69bd4 (#159 notes 12-13): three ways it said less than it saw.
test('run from a path with a space, a non-ASCII name or a symlink, it still judges (never a silent 0)', () => {
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    const base = r.commit('base');
    r.put(PIN, table([['src/a.rs', 6, 'test'], BASE[1], BASE[2]]));
    const tip = r.commit('tip');
    const odd = join(r.dir, 'a dir é');
    mkdirSync(odd);
    copyFileSync(SCRIPT, join(odd, 'baseline-contract.mjs'));
    symlinkSync(SCRIPT, join(r.dir, 'link.mjs'));
    for (const entry of [join(odd, 'baseline-contract.mjs'), join(r.dir, 'link.mjs')]) {
      const out = spawnSync(process.execPath, [entry, base, tip], { cwd: r.dir, encoding: 'utf8' });
      assert.equal(out.status, 1, `${entry}: ${out.stdout}${out.stderr}`);
      assert.match(out.stdout, /^ROSE src\/a\.rs: 5 -> 6$/mu);
    }
  } finally { r.done(); }
});

test('counts are compared exactly: a rise past 2^53 is a rise', () => {
  const row = (n: string) => table(BASE).replace('("src/a.rs", 5, "test")', `("src/a.rs", ${n}, "test")`);
  const r = repo();
  try {
    r.put(PIN, row('9007199254740992'));
    const base = r.commit('base');
    r.put(PIN, row('9007199254740993')); // not a JS number: Number() rounds it to the base's count
    const out = r.check(base, r.commit('tip'));
    assert.equal(out.status, 1, out.stdout + out.stderr);
    assert.match(out.stdout, /^ROSE src\/a\.rs: 9007199254740992 -> 9007199254740993$/mu);
  } finally { r.done(); }
});

test('the working tree\'s statics include a file not yet added', () => {
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    r.put('.gitignore', 'src-tauri/src/ignored.rs\n');
    const base = r.commit('base');
    r.put('src-tauri/src/new.rs', '#[cfg(test)]\nstatic NEW: u8 = 0;\n');
    r.put('src-tauri/src/ignored.rs', '#[cfg(test)]\nstatic IGNORED: u8 = 0;\n');
    const out = r.check(base);
    assert.equal(out.status, 0, out.stdout + out.stderr);
    assert.match(out.stdout, /^cfg\(test\) statics in production files: base 0, tip 1 \(\+1\)$/mu);
  } finally { r.done(); }
});

// Validator-2 on 1419269d (#159 note 19): git C-quotes a non-ASCII path in a newline listing.
test('the statics report reads non-ASCII paths, for the working tree and for a ref', () => {
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    r.put('src-tauri/src/目录/tracked.rs', '#[cfg(test)]\nstatic A: u8 = 0;\n');
    const base = r.commit('base');
    r.put('src-tauri/src/目录/新.rs', '#[cfg(test)]\nstatic B: u8 = 0;\n');
    const tree = r.check(base);
    assert.equal(tree.status, 0, tree.stdout + tree.stderr);
    assert.match(tree.stdout, /^cfg\(test\) statics in production files: base 1, tip 2 \(\+1\)$/mu);
    const ref = r.check(base, r.commit('tip'));
    assert.match(ref.stdout, /^cfg\(test\) statics in production files: base 1, tip 2 \(\+1\)$/mu);
  } finally { r.done(); }
});

// Board #231 (note 39 (b)): the contract reads a LIST of pins, the sleep pin's table and the
// printed-skip pin's, in the same form, each judged on its own.
test('two tables: a row that rises in the second while its total falls is red, by that pin', () => {
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    r.put(SKIP_PIN, table([['src/x.rs', 4, 'tmux guards'], ['src/y.rs', 3, 'tool guards']]));
    const base = r.commit('base');
    r.put(SKIP_PIN, table([['src/x.rs', 5, 'tmux guards'], ['src/y.rs', 1, 'tool guards']]));
    const out = r.check(base, r.commit('tip'));
    assert.equal(out.status, 1, out.stdout + out.stderr);
    assert.match(out.stdout, /^== src-tauri\/src\/skip_pin_tests\.rs\nROSE src\/x\.rs: 4 -> 5$/mu);
    assert.match(out.stdout, /^BROKEN in src-tauri\/src\/skip_pin_tests\.rs$/mu);
    assert.doesNotMatch(out.stdout, /^BROKEN in src-tauri\/src\/sleep_pin_tests\.rs$/mu, 'the sleep pin kept its table');
  } finally { r.done(); }
});

test('the skip pin absent at the base and present at the tip is its introduction, named (exit 0); gone at the tip is exit 2', () => {
  const r = repo(false);
  try {
    r.put(PIN, table(BASE));
    const base = r.commit('base');
    r.put(SKIP_PIN, table([['src/x.rs', 4, 'tmux guards']]));
    const tip = r.commit('tip');
    const added = r.check(base, tip);
    assert.equal(added.status, 0, added.stdout + added.stderr);
    assert.match(added.stdout, /^new pin src-tauri\/src\/skip_pin_tests\.rs \(introduced by #231\): 1 rows, total 4; its history starts at /mu);
    const gone = r.check(tip, base);
    assert.equal(gone.status, 2, gone.stdout + gone.stderr);
    assert.match(gone.stderr, /cannot tell: cannot read src-tauri\/src\/skip_pin_tests\.rs at /u);
  } finally { r.done(); }
});

// Ruling 231-2, note 46 (validator-2's measured regression, note 43): "nothing to judge" is never a
// success. The sleep pin is required at the base and the tip, as before #231.
test('neither pin present is cannot-tell (exit 2), never a pass', () => {
  const r = repo(false);
  try {
    r.put('README', 'no pin here\n');
    const base = r.commit('base');
    const out = r.check(base, r.commit('tip'));
    assert.equal(out.status, 2, out.stdout + out.stderr);
    assert.match(out.stderr, /cannot tell: cannot read src-tauri\/src\/sleep_pin_tests\.rs at /u);
  } finally { r.done(); }
});

test('the sleep pin missing at the tip is cannot-tell (exit 2)', () => {
  const r = repo();
  try {
    r.put(PIN, table(BASE));
    const base = r.commit('base');
    rmSync(join(r.dir, PIN));
    const out = r.check(base, r.commit('tip'));
    assert.equal(out.status, 2, out.stdout + out.stderr);
    assert.match(out.stderr, /cannot tell: cannot read src-tauri\/src\/sleep_pin_tests\.rs at /u);
  } finally { r.done(); }
});

test('the sleep pin missing at the base is cannot-tell (exit 2): only the skip pin has an introduction', () => {
  const r = repo();
  try {
    r.put('README', 'no sleep pin yet\n');
    const base = r.commit('base');
    r.put(PIN, table(BASE));
    const out = r.check(base, r.commit('tip'));
    assert.equal(out.status, 2, out.stdout + out.stderr);
    assert.match(out.stderr, /cannot tell: cannot read src-tauri\/src\/sleep_pin_tests\.rs at /u);
  } finally { r.done(); }
});
