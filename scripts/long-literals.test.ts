// Board #251: the long-literal ratchet (scripts/long-literals.mjs), on synthetic counts and on this tree.
import './test-git-env.mjs'; // first: no inherited GIT_ variable reaches this file's git (board #253)
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { BASELINE, EXEMPT, PATTERN, countLiterals, judge } from './long-literals.mjs';

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '..');

test('this tree holds no long literal beyond its baseline, by file', () => {
  assert.deepEqual(judge(countLiterals(REPO)), []);
});

test('the ratchet fails by name both ways and for a new file', () => {
  const base = { 'a.ts': 2 };
  assert.deepEqual(judge({ 'a.ts': 2 }, base), []);
  assert.match(judge({ 'a.ts': 3 }, base).join('\n'), /^a\.ts: 3 long literal\(s\), the baseline allows 2/u);
  assert.match(judge({ 'a.ts': 1 }, base).join('\n'), /^a\.ts: 1 long literal\(s\), fewer than its row's 2: lower the row/u);
  assert.match(judge({}, base).join('\n'), /^a\.ts: 0 long literal/u, 'a file whose literals are all gone keeps no row');
  assert.match(judge({ 'a.ts': 2, 'b.rs': 1 }, base).join('\n'), /^b\.rs: 1 long literal\(s\), the baseline allows 0/u);
});

test('the count is the pattern over tracked text files only, by their whole names, as git reads them', () => {
  const dir = mkdtempSync(join(tmpdir(), 'long-literals-'));
  try {
    const git = (...a: string[]) => assert.equal(spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...a], { cwd: dir }).status, 0);
    git('init', '-q');
    // The values are made here.
    const hex40 = 'ab'.repeat(20), hex39 = hex40.slice(1);
    const b64 = Buffer.from(Array.from({ length: 36 }, (_, i) => i * 7)).toString('base64');
    const plain = Buffer.alloc(36, 7).toString('base64'); // legal base64 with no digit: the OLD class counts it
    assert.ok(b64.length === 48 && plain.length === 48 && !/[0-9]/u.test(plain));
    const b64url = Buffer.from(Array.from({ length: 36 }, (_, i) => 255 - i * 3)).toString('base64url');
    assert.ok(/[-_]/u.test(b64url) && /[0-9]/u.test(b64url) && /[A-Z]/u.test(b64url) && /[a-z]/u.test(b64url));
    const name = 'a_published_vector_with_nothing_to_check_fails_by_name'; // a URL-safe run with no digit: a name
    writeFileSync(join(dir, 'a.ts'), `"${hex40}"\n'${hex39}'\n'${b64}' x "${hex40}"\n\`${hex40}\`\n'${plain}'\n'${b64url}'\n'${name}'\n"${name.replaceAll('_', '-')}"\n`);
    writeFileSync(join(dir, 'bin.dat'), Buffer.concat([Buffer.from([0, 1, 2]), Buffer.from(`"${hex40}"`)]));
    writeFileSync(join(dir, 'untracked.ts'), `"${hex40}"\n`);
    // File names as git holds them (validator, #251): a colon, a space, both quotes, a newline, and names a plain
    // object inherits.
    const odd = ['a:b.js', 'a b.js', 'a"b\'.js', 'new\nline.js', 'constructor', '__proto__', 'toString'];
    for (const f of odd) writeFileSync(join(dir, f), `'${hex40}'\n`);
    // A tracked symlink is its link text, never its target; its untracked target holds a literal.
    writeFileSync(join(dir, 'target.txt'), `'${hex40}'\n`);
    symlinkSync('target.txt', join(dir, 'link'));
    git('add', 'a.ts', 'bin.dat', 'link', ...odd);
    // An UNSTAGED edit is not counted until staged (ruling 251-4): the index blob is what is read.
    writeFileSync(join(dir, 'a.ts'), 'nothing here\n');
    const counted = countLiterals(dir);
    assert.ok(counted instanceof Map);
    assert.deepEqual([...counted].sort(), [['a.ts', 6], ...odd.map((f) => [f, 1])].sort(), 'three hex, the two base64, one base64url; the 39, the names, the binary, the untracked file and the link\'s target are not counted; each odd name is its own file');
    assert.deepEqual(judge(counted, new Map([['a.ts', 6], ...odd.map((f): [string, number] => [f, 1])])), [], 'inherited names are counts like any other');
    assert.match(judge(new Map(), { constructor: 1 }).join('\n'), /^constructor: 0 long literal/u);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

// Board #272 (the owner's answer EXEMPT to ask #33480, 2026-12-11 09:40): a lockfile's checksum line and the Noise
// manifest's hash field are not counted, in those three files only, as a whole line of that shape only.
test('the exemption is three files and one whole-line shape each; the same line elsewhere and any other literal there are counted', () => {
  const dir = mkdtempSync(join(tmpdir(), 'long-literals-exempt-'));
  try {
    const git = (...a: string[]) => assert.equal(spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...a], { cwd: dir }).status, 0);
    git('init', '-q');
    const hex64 = 'c3'.repeat(32), hex40 = 'ab'.repeat(20);
    const checksum = `checksum = "${hex64}"`, field = `    "noisewasm.js": "${hex64}",`;
    const put = (f: string, text: string) => { mkdirSync(join(dir, dirname(f)), { recursive: true }); writeFileSync(join(dir, f), text); };
    // In each lockfile: the exempt line, the same value in another shape, and another literal.
    for (const lock of ['src-tauri/Cargo.lock', 'crates/noise-wasm/Cargo.lock']) put(lock, `[[package]]\n${checksum}\n  ${checksum}\nchecksum = "${hex64}" # x\nsource = "${hex40}"\n`);
    // A long NAME on an exempt line is another literal (validator, #272): only the hash value is exempt.
    const longName = 'Ab1'.repeat(16);
    // A name equal to the hash is a literal too: the value is found by its position, never by its text. The indent
    // is spaces (ruling 272-1): a tab-indented field is counted.
    put('src/lib/core/noise/manifest.json', `{\n  "inputs": {\n${field}\n    "short": "${hex40}",\n    "list": ["${hex64}"],\n    "${hex64}",\n    "${longName}": "${hex64}",\n    "${hex64}": "${hex64}",\n\t"tabbed.js": "${hex64}"\n  }\n}\n`);
    // The same exempt lines anywhere else: a test file, a lockfile at another path, a manifest of another name.
    put('scripts/x.test.ts', `${checksum}\n`);
    put('other/Cargo.lock', `${checksum}\n`);
    put('src/lib/core/noise/manifest2.json', `${field}\n`);
    git('add', '.');
    assert.deepEqual([...countLiterals(dir)].sort(), [
      ['crates/noise-wasm/Cargo.lock', 3], ['other/Cargo.lock', 1], ['scripts/x.test.ts', 1],
      ['src-tauri/Cargo.lock', 3], ['src/lib/core/noise/manifest.json', 6], ['src/lib/core/noise/manifest2.json', 1],
    ], 'only the whole exempt line in its own file is not counted');
    assert.match(judge(countLiterals(dir), new Map()).join('\n'), /^scripts\/x\.test\.ts: 1 long literal\(s\), the baseline allows 0/mu, 'a checksum line in a test file fails by name');
    assert.deepEqual(EXEMPT.map((e) => e.path), ['src-tauri/Cargo.lock', 'crates/noise-wasm/Cargo.lock', 'src/lib/core/noise/manifest.json'], 'ONE list of three');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the pattern is never narrower than the push scan\'s old one (ruling 251-3 (1))', () => {
  const OLD = new RegExp(String.raw`['"][A-Fa-f0-9]{40,}['"]|['"][A-Za-z0-9+/]{48,}={0,2}['"]`, 'u');
  const NEW = new RegExp(PATTERN, 'u');
  // Runs over the old class, generated: every alphabet subset (digits, upper, lower, + and /), lengths 40 to 60,
  // padding 0 to 2, each quote; whatever the old expression matches, the new one matches.
  const parts = ['0123456789', 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz', '+/', 'abcdef0123456789'];
  let seen = 0;
  for (let mask = 1; mask < 1 << parts.length; mask++) {
    const alphabet = parts.filter((_, i) => mask & (1 << i)).join('');
    for (let len = 40; len <= 60; len += 4) for (let pad = 0; pad <= 2; pad++) for (const q of ['"', "'"]) {
      const run = Array.from({ length: len }, (_, i) => alphabet[(i * 7 + mask) % alphabet.length]).join('') + '='.repeat(pad);
      const text = `${q}${run}${q}`;
      if (OLD.test(text)) { seen++; assert.ok(NEW.test(text), text); }
    }
  }
  assert.ok(seen > 300, `${seen} runs the old expression matches`);
  assert.ok(NEW.test('`' + 'ab'.repeat(20) + '`') && !OLD.test('`' + 'ab'.repeat(20) + '`'), 'backtick quotes are seen too');
  assert.ok([...BASELINE.values()].every((n) => Number.isInteger(n) && n > 0));
});

test('the count reads the index blob, never the directory (ruling 251-4)', () => {
  const dir = mkdtempSync(join(tmpdir(), 'long-literals-blob-'));
  try {
    const run = (...a: string[]) => { const r = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...a], { cwd: dir, encoding: 'utf8' }); assert.equal(r.status, 0, r.stderr); return r.stdout.trim(); };
    run('init', '-q');
    const lit = `'${'cd'.repeat(20)}'\n`;
    // An overlay under a clean status: the committed file holds a literal, the directory a file without one,
    // hidden by skip-worktree.
    writeFileSync(join(dir, 'kept.ts'), lit);
    run('add', 'kept.ts'); run('commit', '-qm', 'one');
    run('update-index', '--skip-worktree', 'kept.ts');
    writeFileSync(join(dir, 'kept.ts'), 'no literal\n');
    assert.equal(run('status', '--porcelain'), '', 'the status is clean');
    // core.symlinks=false: a symlink is checked out as a regular file; its tracked blob, the link text, holds a
    // literal, the regular file in the directory does not.
    run('config', 'core.symlinks', 'false');
    const oid = spawnSync('git', ['hash-object', '-w', '--stdin'], { cwd: dir, input: lit.trim() }).stdout.toString().trim();
    run('update-index', '--add', '--cacheinfo', `120000,${oid},link`);
    writeFileSync(join(dir, 'link'), 'no literal\n');
    assert.deepEqual([...countLiterals(dir)].sort(), [['kept.ts', 1], ['link', 1]]);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('an unmerged path fails by name, never counted once per stage (ruling 251-4)', () => {
  const dir = mkdtempSync(join(tmpdir(), 'long-literals-unmerged-'));
  try {
    const run = (...a: string[]) => spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...a], { cwd: dir, encoding: 'utf8' });
    run('init', '-q', '-b', 'one');
    writeFileSync(join(dir, 'c.ts'), `'${'ef'.repeat(20)}'\n`); run('add', 'c.ts'); run('commit', '-qm', 'base');
    run('checkout', '-qb', 'two'); writeFileSync(join(dir, 'c.ts'), `'${'ab'.repeat(20)}'\n`); run('commit', '-qam', 'two');
    run('checkout', '-q', 'one'); writeFileSync(join(dir, 'c.ts'), `'${'cd'.repeat(20)}'\n`); run('commit', '-qam', 'one');
    assert.notEqual(run('merge', 'two').status, 0, 'the merge conflicts');
    assert.throws(() => countLiterals(dir), { message: 'c.ts is unmerged: the count needs a merged index' });
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the count reads THE staged object, and never merges two byte names (validator, #251 note 36)', () => {
  const dir = mkdtempSync(join(tmpdir(), 'long-literals-identity-'));
  try {
    const run = (...a: string[]) => { const r = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...a], { cwd: dir, encoding: 'utf8' }); assert.equal(r.status, 0, r.stderr); return r.stdout.trim(); };
    run('init', '-q');
    writeFileSync(join(dir, 'r.ts'), `'${'ab'.repeat(20)}'\n`);
    run('add', 'r.ts');
    const staged = run('ls-files', '-s', 'r.ts').split(' ')[1]!;
    const other = spawnSync('git', ['hash-object', '-w', '--stdin'], { cwd: dir, input: 'no literal\n' }).stdout.toString().trim();
    run('replace', staged, other);
    assert.deepEqual([...countLiterals(dir)], [['r.ts', 1]], 'a replacement ref changes nothing');
    // Two names that are distinct bytes and not UTF-8 decode to the same lossy text: refused by name.
    const blob = spawnSync('git', ['hash-object', '-w', '--stdin'], { cwd: dir, input: 'x\n' }).stdout.toString().trim();
    for (const name of [Buffer.from([0x61, 0xff]), Buffer.from([0x61, 0xfe])]) {
      const r = spawnSync('git', ['update-index', '--add', '--index-info'], { cwd: dir, input: Buffer.concat([Buffer.from(`100644 ${blob}\t`), name, Buffer.from('\n')]) });
      assert.equal(r.status, 0, String(r.stderr));
    }
    assert.throws(() => countLiterals(dir), { message: /^a\\xf[ef] is not a UTF-8 path: the count cannot name it$/u });
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the count is the repository at cwd, whatever GIT_DIR and its kin say (ruling 251-5, amended)', () => {
  const dir = mkdtempSync(join(tmpdir(), 'long-literals-env-'));
  const empty = mkdtempSync(join(tmpdir(), 'long-literals-empty-'));
  const kept = Object.fromEntries(['GIT_DIR', 'GIT_INDEX_FILE', 'GIT_WORK_TREE', 'GIT_OBJECT_DIRECTORY'].map((k) => [k, process.env[k]]));
  try {
    // The fixture is built BEFORE the environment is pointed elsewhere, with the variables cleared for its own calls.
    const clean = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('GIT_')));
    const run = (cwd: string, ...a: string[]) => assert.equal(spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...a], { cwd, env: clean }).status, 0);
    run(dir, 'init', '-q');
    writeFileSync(join(dir, 'e.ts'), `'${'ab'.repeat(20)}'\n`);
    run(dir, 'add', 'e.ts');
    run(empty, 'init', '-q');
    const before = [...countLiterals(dir)];
    assert.deepEqual(before, [['e.ts', 1]]);
    process.env.GIT_DIR = join(empty, '.git');
    process.env.GIT_INDEX_FILE = join(empty, '.git', 'index');
    process.env.GIT_WORK_TREE = empty;
    process.env.GIT_OBJECT_DIRECTORY = join(empty, '.git', 'objects');
    assert.deepEqual([...countLiterals(dir)], before, 'the same count with the variables pointing at an empty repository');
  } finally {
    for (const [k, v] of Object.entries(kept)) { if (v === undefined) delete process.env[k]; else process.env[k] = v; }
    rmSync(dir, { recursive: true, force: true }); rmSync(empty, { recursive: true, force: true });
  }
});
