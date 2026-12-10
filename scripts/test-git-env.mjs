// Board #253 (ruling 253-2): imported FIRST by every test process, so nothing in it, the test's own git calls in any
// spelling, a production module it calls or a script it starts, inherits a variable that points git at another
// repository or reads the person's git config. The suite's entry loads it for every file (`--import`, test-node.mjs),
// and each test file that launches git imports it too, so a direct `node --test <file>` is covered. Counted by
// scripts/test-git.test.ts.
import { forTests } from './git-env.mjs';

forTests(process.env);
