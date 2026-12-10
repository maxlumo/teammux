// What git takes from the environment, in TWO rules, each where it fits (board #251 ruling 251-5, board #253 rulings
// 253-1 and 253-2). Git sets GIT_DIR and GIT_INDEX_FILE itself for anything run from a hook or `rebase --exec`; under
// them a `git init`, `git commit` or `git checkout -- <files>` in a temporary directory acts on the repository and the
// work tree the variables name (measured on #253: 5 of 409 test files changed a scratch repository named by GIT_DIR,
// and negative-controls' module reverts files in the named work tree). No side effect here: the ratchet imports it.
import { devNull } from 'node:os';

/** THE RATCHET'S rule (long-literals.mjs reads the person's repository and changes as little as possible): the
 * variables that point git at another repository, index, work tree or object store. */
export const REDIRECTS = ['GIT_DIR', 'GIT_INDEX_FILE', 'GIT_WORK_TREE', 'GIT_COMMON_DIR', 'GIT_OBJECT_DIRECTORY', 'GIT_ALTERNATE_OBJECT_DIRECTORIES', 'GIT_NAMESPACE'];

/** `env` without REDIRECTS (a copy; `env` is not changed). */
export function withoutRedirects(env = process.env) {
  return Object.fromEntries(Object.entries(env).filter(([k]) => !REDIRECTS.includes(k)));
}

/** THE TESTS' rule (a fixture owns its repository entirely, the convention isolated.mjs's target() and #251's own row
 * already keep): EVERY variable whose name starts with GIT_ is removed from `env`, IN PLACE, and the global and system
 * config are the null device, so a fixture's commit does not read the person's signing, hooks path or identity (a
 * test does not read the machine it runs on). Called once per test process by test-git-env.mjs. */
export function forTests(env = process.env) {
  for (const k of Object.keys(env)) if (k.startsWith('GIT_')) delete env[k];
  env.GIT_CONFIG_GLOBAL = devNull;
  env.GIT_CONFIG_SYSTEM = devNull;
  return env;
}
