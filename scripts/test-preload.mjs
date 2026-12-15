// What every test process loads FIRST, with two duties, in this order:
// 1. Board #282 (ruling 282-1 (2)): the host refusal. A test runs only inside the isolated runner; started on the host
//    (a direct `node --test <file>`, or a plain `node <file>`), the process says so through the ONE guard
//    (isolation-guard.mjs: its marker, its override, its sentence) and exits before the file's own body is evaluated.
//    The words are what was typed: the test form when node's test runner made the process (its context variable, or
//    --test in the process's own flags under --test-isolation=none), else the plain form.
//    It comes first because the drop below is already an effect on the process.
// 2. Board #253 (ruling 253-2): nothing in the process, the test's own git calls in any spelling, a production module it
//    calls or a script it starts, inherits a variable that points git at another repository or reads the person's git
//    config.
// The suite's entry loads it for every file (`--import`, test-node.mjs), and every file of the class (a test file under
// scripts/, or one that reaches a process or a scripts module) imports it as its first statement, so a direct run of
// one meets it too. Neither import below does anything at load. Counted by scripts/test-git.test.ts and
// scripts/host-guard.test.ts.
import { relative } from 'node:path';
import { requireIsolated } from './isolation-guard.mjs';
import { forTests } from './git-env.mjs';

requireIsolated(typedWords());
forTests(process.env);

/** The command the person typed, as words, for the refusal (282-1, note 27): the TEST form when node's test runner
 * made the process (its context variable, or the exact --test among the process's own flags: --test-isolation=none
 * sets no variable), else the PLAIN form; a process with no file gets the guard's existing fallback. */
export function typedWords({ argv = process.argv, execArgv = process.execArgv, env = process.env, cwd = process.cwd() } = {}) {
  if (!argv[1]) return ['this test entry'];
  const test = !!env.NODE_TEST_CONTEXT || execArgv.includes('--test');
  return ['node', ...(test ? ['--test'] : []), relative(cwd, argv[1]) || argv[1]];
}
