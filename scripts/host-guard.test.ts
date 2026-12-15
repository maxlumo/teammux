import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// Board #282 (ruling 282-1 with its amendments, notes 23, 25, 27): a test started on the host outside the isolated
// runner refuses by name before any body runs. The preload (scripts/test-preload.mjs) asks the ONE guard
// (isolation-guard.mjs) first; every file of the class (test-class.mjs) loads it as its first statement, so a DIRECT
// run of one meets it. A host run is staged here, inside the runner, by a child whose environment drops ONLY the
// runner's variable (the container's /.dockerenv still exists), and node's own test context variable, so the child
// is a runner of its own as a typed command is.
//   (a) the class through its predicate, on text fixtures, each arm failing alone, then over the real tree;
//   (b) a direct `node --test <file>`: the refusal's line, NO body mark, node's own test:fail event for that file
//       carrying the child's status 96 (the outer runner ends with 1: it is never what is read); once more through a
//       harness the fixture imports; and with the variable intact the body ran;
//   (c) a plain `node <file>`: status 96, the refusal naming the plain form, no mark;
//   (d) the words, for the three shapes (a child of the runner, the runner without isolation, plain node);
//   (e) the preload's ORDER, from its source: the refusal is its first statement after its imports, #253's drop
//       after it, and its imports do nothing at load. The behavioural rows cannot tell that order apart (the drop only
//       changes the environment of a child that is ending), so this row alone kills that mutant.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';
import test from 'node:test';
import ts from 'typescript';
import { REPO, harnessCandidates, isHarness, inClass, missingPreload, testFiles } from './test-class.mjs';
import { typedWords } from './test-preload.mjs';
import { REFUSED } from './isolation-guard.mjs';

const PRELOAD = join(REPO, 'scripts/test-preload.mjs');
const read = (f: string) => readFileSync(join(REPO, f), 'utf8');

test('the class: a scripts/ test file, a src file with a road to a process or a scripts module, and a test harness each need the preload first; a pure src file and a stand-in do not (#282 (4)(a))', () => {
  const pre = (f: string) => `import '${relative(join(REPO, f, '..'), PRELOAD).replace(/^(?!\.)/u, './')}';\n`;
  const body = "import test from 'node:test';\n";
  const cases: [string, string, boolean][] = [
    ['scripts/x.test.ts', body, true],
    ['src/lib/x/a.test.ts', `import { spawnSync } from 'node:child_process';\n${body}`, true],
    ['src/lib/x/b.test.ts', `import { y } from '../../../scripts/y.mjs';\n${body}`, true],
    ['src/lib/x/c.test.ts', `import { z } from './z.ts';\n${body}`, false],
    ['src/lib/test/h.ts', "import { JSDOM } from 'jsdom';\n", true],
    ['src/lib/test/v.ts', "import { build } from 'vite';\n", true],
    ['src/lib/test/stand-in.ts', 'export const x = 1;\n', false],
    ['src/lib/test/dq.ts', 'import { build } from "vite";\n', true],
    ['src/lib/test/bare.ts', "import 'jsdom';\n", true],
    ['src/lib/test/type.ts', "import type { DOMWindow } from 'jsdom';\n", true],
    ['src/lib/test/again.ts', "export { build } from 'vite';\n", true],
    ['src/lib/test/late.ts', "export async function f() { return (await import('jsdom')).JSDOM; }\n", true],
    ['src/lib/test/late-dq.ts', 'export const g = () => import("vite");\n', true],
    ['src/lib/test/note.ts', "// from 'vite'\nexport const y = 2;\n", false],
    ['src/lib/test/text.ts', "export const z = \"from 'jsdom'\";\n", false],
    ['src/lib/test/other.ts', "export const h = () => import('./x.ts');\n", false],
  ];
  for (const [f, text, needs] of cases) {
    assert.deepEqual(missingPreload([[f, text]]), needs ? [f] : [], `${f} without the preload: ${needs ? 'red by name' : 'outside the class'}`);
    if (needs) assert.deepEqual(missingPreload([[f, pre(f) + text]]), [], `${f} with the preload first: green`);
  }
  assert.ok(!isHarness('src/lib/test/h.test.ts', "import { JSDOM } from 'jsdom';\n"), 'a TEST file importing jsdom is not a harness (it is a test file, judged by the class)');
});

test('every file of the class and every test harness in the tree loads the preload as its first statement (#282 (3))', (t) => {
  const tests = testFiles().map((f) => [f, read(f)] as [string, string]);
  const harnesses = harnessCandidates().map((f) => [f, read(f)] as [string, string]).filter(([f, text]) => isHarness(f, text));
  const klass = tests.filter(([f, text]) => inClass(f, text));
  t.diagnostic(`the class: ${klass.length} test files (${klass.filter(([f]) => !f.startsWith('scripts/')).length} outside scripts/); harnesses: ${harnesses.map(([f]) => f).join(', ')}`);
  assert.deepEqual(missingPreload([...tests, ...harnesses]), [], 'each listed file needs the preload as its first statement');
  assert.ok(tests.length > 300 && klass.length >= 41 && harnesses.length >= 2, 'the scan sees the suite, the class and the harnesses');
});

/** A fixture in a private directory: its first statement is `head` (the preload, or a harness), its body leaves a mark. */
function fixture(head: string) {
  const dir = mkdtempSync(join(tmpdir(), 'tmm-282-'));
  const mark = join(dir, 'mark');
  const file = join(dir, 'fixture.test.mjs');
  writeFileSync(file, `import '${head}';\nimport { writeFileSync } from 'node:fs';\nimport test from 'node:test';\ntest('the body', () => { writeFileSync(${JSON.stringify(mark)}, 'ran'); });\n`);
  return { dir, mark, file, done: () => rmSync(dir, { recursive: true, force: true }) };
}
/** The child's environment: the runner's variable dropped (or kept), node's own test context always dropped. */
function childEnv(host: boolean) {
  const env = { ...process.env };
  delete env.NODE_TEST_CONTEXT;
  if (host) delete env.ISOLATED_RUNNER;
  return env;
}
/** `node --test <file>` with node's events written by scripts/test-events.mjs to a file this row owns. */
function nodeTest(file: string, host: boolean) {
  const events = join(file, '..', 'events.jsonl');
  // Two reporters: node's events to the row's file, and the spec reporter to stdout, which carries the child's stderr.
  const r = spawnSync(process.execPath, ['--test', `--test-reporter=${new URL('./test-events.mjs', import.meta.url).href}`, `--test-reporter-destination=${events}`,
    '--test-reporter=spec', '--test-reporter-destination=stdout', file], { cwd: REPO, env: childEnv(host), encoding: 'utf8' });
  const lines = existsSync(events) ? readFileSync(events, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) : [];
  return { r, fails: lines.filter((e) => e.type === 'fail') };
}
const refusalLine = (words: string) => `refused: \`${words}\` runs tests, and tests run only inside the isolated runner`;

for (const [what, head] of [['the preload', PRELOAD], ['a test harness (src/lib/test/mount.ts)', join(REPO, 'src/lib/test/mount.ts')]] as const) {
  test(`a direct node --test of a file whose first import is ${what}: refused by name with status 96 and no body; with the runner's variable kept the body runs (#282 (4)(b))`, () => {
    const fx = fixture(head);
    try {
      const host = nodeTest(fx.file, true);
      assert.ok(host.r.stderr.includes(refusalLine(`node --test ${relative(REPO, fx.file)}`)) || host.r.stdout.includes(refusalLine(`node --test ${relative(REPO, fx.file)}`)), 'the refusal names the test form');
      assert.ok(!existsSync(fx.mark), 'no body ran');
      assert.deepEqual(host.fails.filter((e) => e.file === fx.file).map((e) => e.exitCode), [REFUSED], "node's own test:fail event for that file carries the child's status 96");
      const inside = nodeTest(fx.file, false);
      assert.equal(inside.r.status, 0, 'inside the runner the file runs');
      assert.equal(readFileSync(fx.mark, 'utf8'), 'ran', 'the body ran');
    } finally { fx.done(); }
  });
}

test('a plain node <file> of such a file: status 96, the refusal naming the plain form, no body; with the variable kept the body runs (#282 (4)(c))', () => {
  const fx = fixture(PRELOAD);
  try {
    const r = spawnSync(process.execPath, [fx.file], { cwd: REPO, env: childEnv(true), encoding: 'utf8' });
    assert.equal(r.status, REFUSED, 'the process itself ends with 96');
    assert.ok(r.stderr.includes(refusalLine(`node ${relative(REPO, fx.file)}`)), 'the refusal names what was typed: the plain form');
    assert.ok(!existsSync(fx.mark), 'no body ran');
    const inside = spawnSync(process.execPath, [fx.file], { cwd: REPO, env: childEnv(false), encoding: 'utf8' });
    assert.equal(inside.status, 0, 'inside the runner the plain run ends with 0');
    assert.equal(readFileSync(fx.mark, 'utf8'), 'ran', 'and its body ran');
  } finally { fx.done(); }
});

test('the refused words name what was typed: a child of the runner, the runner without isolation, plain node (#282, note 27)', () => {
  const at = { argv: ['/usr/bin/node', '/r/scripts/x.test.ts'], cwd: '/r' };
  assert.deepEqual(typedWords({ ...at, execArgv: [], env: { NODE_TEST_CONTEXT: 'child-v8' } }), ['node', '--test', 'scripts/x.test.ts'], "a child of node's test runner");
  assert.deepEqual(typedWords({ ...at, execArgv: ['--test', '--test-isolation=none'], env: {} }), ['node', '--test', 'scripts/x.test.ts'], 'the runner without isolation: the flag, no variable');
  assert.deepEqual(typedWords({ ...at, execArgv: [], env: {} }), ['node', 'scripts/x.test.ts'], 'plain node');
  assert.deepEqual(typedWords({ argv: ['/usr/bin/node'], execArgv: [], env: {}, cwd: '/r' }), ['this test entry'], "no file: the guard's existing fallback");
});

test("the preload's order, from its source: the refusal first after its imports, #253's drop after it, and its imports do nothing at load (#282 (2), (4) the order mutant)", () => {
  const top = (f: string) => ts.createSourceFile(f, readFileSync(join(REPO, f), 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.JS).statements;
  const calls = top('scripts/test-preload.mjs').filter((s) => !ts.isImportDeclaration(s) && !ts.isFunctionDeclaration(s));
  assert.deepEqual(calls.map((s) => s.getText()), ['requireIsolated(typedWords());', 'forTests(process.env);'], 'after its imports: the refusal, then the drop, and nothing else');
  // Each of its own imports, at its top level: imports, declarations and constants, and in isolation-guard.mjs its own
  // `if (isMain)` entry; no statement that acts (an expression, another branch, a loop). NAMED LIMIT (note 34): a
  // variable statement passes whatever its initialiser does; neither module holds an acting one today.
  // Its own relative imports, read from its source (so this file names none of them).
  const own = top('scripts/test-preload.mjs').filter(ts.isImportDeclaration).map((s) => (s.moduleSpecifier as ts.StringLiteral).text).filter((m) => m.startsWith('./'));
  assert.equal(own.length, 2, 'the guard and the drop, each its own module');
  for (const f of own.map((m) => `scripts/${m.slice(2)}`)) {
    const acts = top(f).filter((s) => !ts.isImportDeclaration(s) && !ts.isFunctionDeclaration(s) && !ts.isVariableStatement(s)
      && !(ts.isIfStatement(s) && s.expression.getText() === 'isMain'));
    assert.deepEqual(acts.map((s) => s.getText().slice(0, 80)), [], `${f} does nothing at load`);
  }
});
