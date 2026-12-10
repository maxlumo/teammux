// Board #253: a test's own git calls never write to the repository an inherited GIT_DIR names. Git sets GIT_DIR and
// GIT_INDEX_FILE for anything run from a hook or `rebase --exec`; a fixture's `git init`, `git commit` or a module's
// `git checkout -- <files>` then acts on the repository and the work tree the variables name (measured on #253: 5 of
// 409 test files changed a scratch repository named by GIT_DIR, 3 more read it). Ruling 253-2: every test PROCESS
// drops the variables once, at load (scripts/test-git-env.mjs): the suite's entry imports it for every file, and each
// test file that launches git imports it too.
//   (4) the table: test files that launch git WITHOUT that import, so a new one is a diff;
//   (5) the witness, which does not depend on the spelling the table catches: every test file whose text holds the
//       word git runs as a child the way the suite runs it, with GIT_DIR, GIT_INDEX_FILE and GIT_WORK_TREE naming a
//       scratch repository this row created; the child passes and the scratch repository, .git AND work tree, is
//       byte-identical afterwards.
import './test-git-env.mjs';
import assert from 'node:assert/strict';
import { chmodSync, globSync, mkdtempSync, readFileSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { GLOBS, IMPORTS, nodeTestArgs } from './test-node.mjs';
import { snapshot } from './scratch-snapshot.mjs';
import ts from 'typescript';

const REPO = fileURLToPath(new URL('..', import.meta.url));
// The witness's own file, left out of its set BY ITS PATH (it holds the word git, and would start itself).
const SELF = relative(REPO, fileURLToPath(import.meta.url));
/** Code without its comments: block comments, then whole comment lines (so a commented-out import is no import). */
const code = (text: string) => text.replace(/\/\*[\s\S]*?\*\//gu, '').split('\n').filter((l) => !/^\s*\/\//u.test(l)).join('\n');

/** The file's FIRST STATEMENT, as the TypeScript parser reads it, is the drop's import (ruling 253-4 (2), 253-6
 * (a)): text inside a comment or a template is no statement, and any other statement first (another import, a
 * re-export, code) leaves the file unprotected. */
export const importsFirst = (text: string, file = SELF) => {
  const first = ts.createSourceFile('t.ts', text, ts.ScriptTarget.Latest, false, ts.ScriptKind.TS).statements[0];
  if (!first || !ts.isImportDeclaration(first) || first.importClause || !ts.isStringLiteral(first.moduleSpecifier)) return false;
  // RELATIVE only (ruling 253-7 (1)): a bare 'test-git-env.mjs' is a package to node, never this file.
  if (!/^\.\.?\//u.test(first.moduleSpecifier.text)) return false;
  // The RESOLVED path, so a test file anywhere in the tree names the one module by its own relative spelling.
  return resolve(REPO, dirname(file), first.moduleSpecifier.text) === resolve(REPO, 'scripts/test-git-env.mjs');
};
const LAUNCHERS = ['spawnSync', 'execFileSync', 'spawn', 'execFile', 'execSync', 'exec'];
const testFiles = () => GLOBS.flatMap((g) => globSync(g, { cwd: REPO })).sort();

/** The git launches in `text`: a child_process launcher (or a name it is imported as) called with the literal git as
 * its first argument ('git', "git", `git …`). Comment lines are not code. */
export function launches(text: string): number {
  const body = code(text);
  const names = new Set(LAUNCHERS);
  for (const m of body.matchAll(/import\s*\{([^}]*)\}\s*from\s*['"](?:node:)?child_process['"]/gu)) {
    for (const part of m[1].split(',')) { const as = part.match(/\b(\w+)\s+as\s+(\w+)/u); if (as && LAUNCHERS.includes(as[1])) names.add(as[2]); }
  }
  const call = new RegExp(`(?<![\\w.])(?:${[...names].join('|')})\\s*\\(\\s*(?:'git'|"git"|\`git[\\s\`])`, 'gu');
  return [...body.matchAll(call)].length;
}

// THE TABLE: every test file that launches git WITHOUT importing test-git-env.mjs, and how many launches. Empty.
const WITHOUT_IMPORT: Record<string, number> = {};

test('every test file that launches git imports test-git-env.mjs first, counted by file (#253, ruling 253-2 (4))', () => {
  const found: Record<string, number> = {};
  let launching = 0;
  for (const f of testFiles()) {
    const text = readFileSync(join(REPO, f), 'utf8');
    const n = launches(text);
    if (n) launching++;
    if (n && !importsFirst(text, f)) found[f] = n;
  }
  assert.deepEqual(found, WITHOUT_IMPORT, 'a test file that launches git imports ./test-git-env.mjs FIRST; a new one without it is a diff of this table');
  assert.ok(testFiles().length > 300 && launching >= 9, 'the scan sees the suite and the files that launch git');
});

test('the suite\'s entry loads test-git-env.mjs into every test process (#253, ruling 253-2 (2))', () => {
  assert.deepEqual(IMPORTS, ['--import', new URL('./test-git-env.mjs', import.meta.url).href]);
  assert.deepEqual(nodeTestArgs([]).slice(0, 3), ['--test', ...IMPORTS], 'before any argument and every glob');
  assert.ok(Object.keys(process.env).every((k) => !k.startsWith('GIT_') || k === 'GIT_CONFIG_GLOBAL' || k === 'GIT_CONFIG_SYSTEM'), 'this process holds no other GIT_ variable');
});

test('the count sees a launch in every spelling it claims, renamed imports included, and no comment (#253 (4), its controls)', () => {
  const q = "'";
  const L = (name: string, arg: string) => `${name}(${arg}, ['init'])`;
  assert.equal(launches(L('spawnSync', `${q}git${q}`)), 1, 'spawnSync with a quoted git');
  assert.equal(launches(L('execFileSync', '"git"')), 1, 'execFileSync with a double-quoted git');
  assert.equal(launches('execSync(`git init`)'), 1, 'execSync with a template string');
  assert.equal(launches(`import { spawnSync as run } from 'node:child_process';\n${L('run', `${q}git${q}`)}`), 1, 'a renamed import is counted');
  assert.equal(launches(`// ${L('spawnSync', `${q}git${q}`)}\n/* ${L('spawn', `${q}git${q}`)} */`), 0, 'comments are not code');
  assert.equal(launches(`${L('spawnSync', `${q}gitk${q}`)}\nobj.${L('spawn', `${q}git${q}`)}`), 0, 'another program, a method of another object');
});

test('the import counts only when the parser reads it as the file\'s first statement (#253, rulings 253-4 (2), 253-6 (a), its controls)', () => {
  const drop = "import './test-git-env.mjs';";
  const other = "import assert from 'node:assert/strict';";
  assert.ok(importsFirst(`// a comment\n${drop}\n${other}`), 'first, after a comment');
  assert.ok(importsFirst(`  ${drop}\n${other}`), 'first, indented: still the first statement');
  assert.ok(!importsFirst(`/*\n${drop}\n*/\n${other}`), 'inside a block comment: no statement');
  assert.ok(!importsFirst(`// ${drop}\n${other}`), 'a commented-out line: no statement');
  assert.ok(!importsFirst(`const t = \`\n${drop}\n\`;\n${other}`), 'inside a template: no statement');
  assert.ok(!importsFirst(`  ${other}\n${drop}`), 'an indented import before it: too late');
  assert.ok(!importsFirst(`export { x } from './x.mjs';\n${drop}`), 'a re-export before it: too late');
  assert.ok(!importsFirst(`const x = 1;\n${drop}`), 'any other first statement: too late');
  assert.ok(importsFirst("import '../../../scripts/test-git-env.mjs';", 'src/lib/hub/x.test.ts'), 'a file outside scripts/ by its own relative path');
  assert.ok(!importsFirst(drop, 'src/lib/hub/x.test.ts'), 'the same spelling from another directory is another module');
  assert.ok(!importsFirst("import 'test-git-env.mjs';", 'scripts/x.test.ts'), 'a bare specifier is a package, not this module');
});

test('the snapshot sees what lstat sees: a file turned into a link, an added link, a changed mode (#253, ruling 253-4 (3), its controls)', () => {
  const dir = mkdtempSync(join(tmpdir(), 'tmm-253-snap-'));
  try {
    writeFileSync(join(dir, 'a.txt'), 'a\n'); writeFileSync(join(dir, 'b.txt'), 'b\n');
    const base = snapshot(dir);
    assert.deepEqual(snapshot(dir), base, 'the same tree, the same snapshot');
    unlinkSync(join(dir, 'a.txt')); symlinkSync('b.txt', join(dir, 'a.txt'));
    assert.notDeepEqual(snapshot(dir), base, 'a file turned into a link (to the same bytes) is seen');
    unlinkSync(join(dir, 'a.txt')); writeFileSync(join(dir, 'a.txt'), 'a\n');
    assert.deepEqual(snapshot(dir), base, 'and put back');
    symlinkSync('a.txt', join(dir, 'c.txt'));
    assert.notDeepEqual(snapshot(dir), base, 'an added link is seen');
    unlinkSync(join(dir, 'c.txt'));
    chmodSync(join(dir, 'b.txt'), 0o755);
    assert.notDeepEqual(snapshot(dir), base, 'a changed mode is seen');
    chmodSync(join(dir, 'b.txt'), 0o644);
    // One link whose target holds a newline and a second entry's text, against two links: never the same snapshot.
    const one = mkdtempSync(join(tmpdir(), 'tmm-253-snap1-')), two = mkdtempSync(join(tmpdir(), 'tmm-253-snap2-'));
    try {
      symlinkSync('x\ny link 777 -> z', join(one, 'l'));
      symlinkSync('x', join(two, 'l')); symlinkSync('z', join(two, 'y'));
      assert.notDeepEqual(snapshot(one), snapshot(two), 'a newline in a link target is not a second entry');
      assert.equal(snapshot(one).length, 1);
      // Two link targets that differ only in bytes that are not UTF-8 (ruling 253-7 (2)): two snapshots.
      rmSync(join(two, 'y')); rmSync(join(one, 'l')); rmSync(join(two, 'l'));
      symlinkSync(Buffer.from([0x78, 0xff]), Buffer.from(join(one, 'l')));
      symlinkSync(Buffer.from([0x78, 0xfe]), Buffer.from(join(two, 'l')));
      assert.notDeepEqual(snapshot(one), snapshot(two), 'raw bytes in a link target are kept');
    } finally { rmSync(one, { recursive: true, force: true }); rmSync(two, { recursive: true, force: true }); }
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

/** A scratch repository created by this row in its own temporary directory: a commit holding files with the names
 * the fixtures use, then those files left MODIFIED and one left untracked, so a checkout, an add or a commit into the
 * named work tree changes what the snapshot sees. */
function scratch(): string {
  const dir = mkdtempSync(join(tmpdir(), 'tmm-253-scratch-'));
  const names = ['lib.mjs', 'new.mjs', 'kept.ts', 'gone.ts', 'e.ts', 'tracked.txt'];
  for (const n of names) writeFileSync(join(dir, n), `committed ${n}\n`);
  const env = { ...process.env };
  for (const a of [['init', '-q', '-b', 'base'], ['add', '.'], ['-c', 'user.name=s', '-c', 'user.email=s@s', 'commit', '-q', '-m', 'seed']]) {
    assert.equal(spawnSync('git', a, { cwd: dir, env }).status, 0, `scratch: git ${a.join(' ')}`);
  }
  for (const n of names) writeFileSync(join(dir, n), `modified ${n}\n`);
  writeFileSync(join(dir, 'untracked.txt'), 'untracked\n');
  return dir;
}

/** `files` as a child node --test, with `imports` (the suite's, or none), and the three redirect variables naming
 * `dir`: its exit status, its counts and its failing rows by title. Counts and titles come ONLY from node's own test
 * events, through scripts/test-events.mjs into a file (ruling 253-6 (d)); the child's stdout is never read. */
function underRedirects(dir: string, files: string[], { cwd = REPO, imports = IMPORTS } = {}) {
  const env = { ...process.env, GIT_DIR: join(dir, '.git'), GIT_INDEX_FILE: join(dir, '.git', 'index'), GIT_WORK_TREE: dir };
  delete env.GIT_CONFIG_GLOBAL; delete env.GIT_CONFIG_SYSTEM; // the child starts from what a hook would hand it
  delete env.NODE_TEST_CONTEXT;
  const out = mkdtempSync(join(tmpdir(), 'tmm-253-events-'));
  try {
    const at = join(out, 'events.jsonl');
    const reporter = new URL('./test-events.mjs', import.meta.url).href;
    const r = spawnSync(process.execPath, ['--test', ...imports, '--test-concurrency=4', `--test-reporter=${reporter}`, `--test-reporter-destination=${at}`, ...files], { cwd, env, encoding: 'utf8', maxBuffer: 256 << 20 });
    const events = readFileSync(at, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
    const counts = events.find((e) => e.type === 'summary')?.counts;
    const failed = events.filter((e) => e.type === 'fail').map((e) => `${e.file ? relative(cwd, e.file) : '?'}: ${e.name}`);
    return { status: r.status, pass: counts?.passed ?? -1, fail: counts?.failed ?? -1, failed: [...new Set(failed)] };
  } finally { rmSync(out, { recursive: true, force: true }); }
}

// THE SET (ruling 253-3 (1)): every test file that holds the word git AND imports child_process or a scripts .mjs
// module (a road to a process or to production git), minus this file (it would start itself) and heavy-slot.test.ts,
// left out BY NAME: 20 s of its own, and its one git call is an init in a temporary directory, under the import and
// in the table above. The 22 UI tests that mention git run in jsdom and start no process (a named limit). The whole
// suite, file by file, is the handoff's proof instead: scripts/test-git-rig.sh (testing.md).
const LEFT_OUT = new Set([SELF, 'scripts/heavy-slot.test.ts']);
const ROAD = /child_process|from '\.\/[^']+\.mjs'|from '(?:\.\.\/)+scripts\/[^']+\.mjs'/u;
const KNOWN_WRITERS = ['scripts/baseline-contract.test.ts', 'scripts/doc-adjacency.test.ts', 'scripts/long-literals.test.ts', 'scripts/negative-controls.test.ts', 'scripts/preflight.test.ts'];

test('under GIT_DIR, GIT_INDEX_FILE and GIT_WORK_TREE naming a scratch repository, every test file that holds the word git passes and the scratch repository, .git and work tree, is byte-identical (#253, rulings 253-2 (5), 253-3 (1))', (t) => {
  const files = testFiles().filter((f) => !LEFT_OUT.has(f)).filter((f) => { const text = readFileSync(join(REPO, f), 'utf8'); return /\bgit\b/u.test(text) && ROAD.test(text); });
  t.diagnostic(`the set: ${files.length} files`);
  assert.ok(files.length > 0 && KNOWN_WRITERS.every((f) => files.includes(f)), 'the derived set holds the five files that wrote to it on main');
  const dir = scratch();
  try {
    t.diagnostic(`scratch repository: ${dir}`);
    const before = snapshot(dir);
    const started = Date.now();
    // WITHOUT the entry's --import (the reviewer, #253 note 10): each file carries its own protection, the road a
    // direct `node --test <file>` takes; the suite's entry is held by its own row above.
    const r = underRedirects(dir, files, { imports: [] });
    t.diagnostic(`${files.length} files, ${r.pass} passed, ${r.fail} failed, in ${((Date.now() - started) / 1000).toFixed(1)} s`);
    for (const name of r.failed) t.diagnostic(`failed under the variables: ${name}`);
    assert.ok(r.pass > 0 && r.fail === 0 && r.status === 0, 'the child ran and passed under the variables');
    assert.deepEqual(snapshot(dir), before, 'the scratch repository is byte-identical, .git and work tree');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the witness can see: without the import, a raw commit and a work-tree checkout each change the scratch repository (#253 (5), its controls)', () => {
  const launcher = ['spawn', 'Sync'].join('');
  const plant = (body: string) => [
    `import { ${launcher} } from 'node:child_process';`, `import { mkdtempSync } from 'node:fs';`, `import { tmpdir } from 'node:os';`, `import { join } from 'node:path';`,
    `const d = mkdtempSync(join(tmpdir(), 'tmm-253-raw-'));`, body, '',
  ].join('\n');
  for (const [why, body] of [
    ['a raw commit', `${launcher}('${'git'}', ['-c', 'user.name=r', '-c', 'user.email=r@r', 'commit', '-q', '--allow-empty', '-m', 'raw'], { cwd: d });`],
    ['a work-tree checkout', `${launcher}('${'git'}', ['checkout', '--', 'lib.mjs'], { cwd: d });`],
  ]) {
    const dir = scratch();
    const at = mkdtempSync(join(tmpdir(), 'tmm-253-plant-'));
    try {
      writeFileSync(join(at, 'raw.test.mjs'), plant(body));
      const before = snapshot(dir);
      underRedirects(dir, ['raw.test.mjs'], { cwd: at, imports: [] });
      assert.notDeepEqual(snapshot(dir), before, `${why} under the variables changes the scratch repository`);
    } finally { rmSync(dir, { recursive: true, force: true }); rmSync(at, { recursive: true, force: true }); }
  }
});

test('a red witness names the failing row from node\'s test events, and never a line the child printed (#253, ruling 253-6 (d), its control)', () => {
  const dir = scratch();
  const at = mkdtempSync(join(tmpdir(), 'tmm-253-red-'));
  try {
    writeFileSync(join(at, 'red.test.mjs'), [
      "import test from 'node:test';",
      "test('a row that passes and prints', () => { console.log('\u2716 a printed line that is no row'); });",
      "test('the planted failing row', () => { throw new Error('planted'); });", '',
    ].join('\n'));
    const r = underRedirects(dir, ['red.test.mjs'], { cwd: at, imports: [] });
    assert.notEqual(r.status, 0, 'the child fails');
    assert.deepEqual([r.pass, r.fail], [1, 1], 'the counts are the events\' counts');
    assert.deepEqual(r.failed, ['red.test.mjs: the planted failing row'], 'the failing row is named, and the printed line is not');
  } finally { rmSync(dir, { recursive: true, force: true }); rmSync(at, { recursive: true, force: true }); }
});
