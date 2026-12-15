import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// Board #282 D2 (ruling 282-1 (7) to (9)): cargo's runner for this host triple. An executable whose PARENT DIRECTORY is
// named deps is a test harness, refused outside the isolated runner through the ONE guard with nothing started; every
// other executable runs unchanged. Staged here, inside the runner, over a stand-in executable that leaves a mark: a
// child whose environment drops ONLY the runner's variable is a host run (the container's /.dockerenv still exists).
// The suite starts no cargo: cargo's own behaviour with this config is the verifier's measurement (ruling (10)).
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { REPO } from './test-class.mjs';
import { OVERRIDE, OVERRIDE_VALUE, REFUSED } from './isolation-guard.mjs';
import { targetDirConflict } from './gateway-update.mjs';

const RUNNER = join(REPO, 'scripts/cargo-runner.sh');
const env = (host: boolean) => { const e = { ...process.env }; if (host) delete e.ISOLATED_RUNNER; return e; };

/** A stand-in executable at `<dir>/<layout>`: it writes the arguments it was started with to `mark`. */
function standIn(dir: string, layout: string) {
  const exe = join(dir, layout);
  mkdirSync(join(exe, '..'), { recursive: true });
  writeFileSync(exe, '#!/bin/sh\nmark="$1"; shift; printf "%s\\n" "$@" > "$mark"\n');
  chmodSync(exe, 0o755);
  return exe;
}

test('a harness (its parent directory named deps), in every target shape, is refused by name with 96 and not started; with the variable kept it runs with its arguments; any other executable runs unchanged (#282 (8))', () => {
  const dir = mkdtempSync(join(tmpdir(), 'tmm-282-runner-'));
  try {
    const shapes = ['target/debug/deps/server-0a1b', 'custom-target/debug/deps/t-2c3d', 'target/x86_64-unknown-linux-gnu/debug/deps/t-4e5f'];
    for (const [i, layout] of shapes.entries()) {
      const exe = standIn(dir, layout), mark = join(dir, `mark-${i}`);
      const host = spawnSync(RUNNER, [exe, mark, 'a_row'], { env: env(true), encoding: 'utf8' });
      assert.equal(host.status, REFUSED, `${layout}: the runner ends with the guard's status`);
      assert.equal(host.stderr.trim(), [
        `refused: \`${exe} ${mark} a_row\` runs tests, and tests run only inside the isolated runner (owner, 2026-11-06: no test on this host).`,
        '  use: node scripts/isolated.mjs -- pnpm run test:rust',
        `  a person at this terminal who means to run it here, and only a person: set ${OVERRIDE}=${OVERRIDE_VALUE} on the command they typed`,
      ].join('\n'), `${layout}: the refusal as the person reads it: what cargo handed the runner, the test:rust door, and the override echoing no command`);
      assert.ok(!existsSync(mark), `${layout}: the harness was not started`);
      const inside = spawnSync(RUNNER, [exe, mark, 'a_row'], { env: env(false), encoding: 'utf8' });
      assert.equal(inside.status, 0, `${layout}: inside the runner it runs`);
      assert.equal(readFileSync(mark, 'utf8'), 'a_row\n', `${layout}: with its arguments unchanged`);
    }
    // A PATH that holds node and nothing else (no dirname, no basename): the class is still read, the harness refused.
    const bare = standIn(dir, 'bare/debug/deps/t-6a7b'), bareMark = join(dir, 'mark-bare');
    const onlyNode = join(dir, 'only-node');
    mkdirSync(onlyNode);
    symlinkSync(process.execPath, join(onlyNode, 'node'));
    const nodeOnly = spawnSync(RUNNER, [bare, bareMark], { env: { ...env(true), PATH: onlyNode }, encoding: 'utf8' });
    assert.equal(nodeOnly.status, REFUSED, 'a PATH with node alone: refused by the guard, 96');
    assert.ok(!existsSync(bareMark), 'a PATH with node alone: the harness was not started');
    const app = standIn(dir, 'target/debug/server'), mark = join(dir, 'mark-app');
    const run = spawnSync(RUNNER, [app, mark, '--flag'], { env: env(true), encoding: 'utf8' });
    assert.equal(run.status, 0, "cargo run's binary (another parent) passes through on a host run");
    assert.equal(readFileSync(mark, 'utf8'), '--flag\n', 'unchanged');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the config holds exactly one table and one key, the runner for this host triple, and the script is executable (#282 (8))', () => {
  const lines = readFileSync(join(REPO, '.cargo/config.toml'), 'utf8').split('\n').map((l) => l.trim()).filter((l) => l && !l.startsWith('#'));
  assert.deepEqual(lines, ['[target.x86_64-unknown-linux-gnu]', 'runner = "scripts/cargo-runner.sh"']);
  assert.ok(statSync(RUNNER).mode & 0o111, 'executable in the tree, as checked out');
});

test('before the line that asks the guard, the runner runs no command: no command substitution in either form and no pipe (#282, ruling 282-2 with note 70)', () => {
  const code = readFileSync(RUNNER, 'utf8').split('\n').filter((l) => !/^\s*#/u.test(l));
  const guard = code.findIndex((l) => l.includes('isolation-guard.mjs'));
  assert.ok(guard > 0, 'the guard is asked');
  assert.deepEqual(code.slice(0, guard).filter((l) => /\$\(|`|\|/u.test(l)), [], 'the class comes from the shell\'s own expansion');
  assert.ok(!/\$\(|`/u.test(code[guard]), "the guard's own path too");
});

test("the two readers of a .cargo directory do not stop on the new file: gateway-update's target-dir check, and target-lock, which reads cargo's metadata, not the file (#282 (8))", () => {
  const clean = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('CARGO_') && !/TMM_BIN/u.test(k)));
  const home = mkdtempSync(join(tmpdir(), 'tmm-282-home-'));
  try {
    assert.equal(targetDirConflict({ ...clean, HOME: home }, REPO), null, 'gateway-update sees no target-dir or target key in it');
  } finally { rmSync(home, { recursive: true, force: true }); }
  assert.ok(!/['"`]\.cargo/u.test(readFileSync(join(REPO, 'scripts/target-lock.mjs'), 'utf8')), 'target-lock opens no .cargo path (it asks cargo metadata)');
});

test('the crate declares no example target and has no examples directory: the runner does not cover an example\'s tests (#282 (9), a named limit kept empty)', () => {
  assert.ok(!/^\s*\[\[example\]\]/mu.test(readFileSync(join(REPO, 'src-tauri/Cargo.toml'), 'utf8')), 'no [[example]] table');
  assert.ok(!existsSync(join(REPO, 'src-tauri/examples')), 'no examples directory for cargo to discover');
});
