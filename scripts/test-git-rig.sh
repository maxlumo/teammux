#!/usr/bin/env bash
# Board #253 (ruling 253-3 (2)): the acceptance proof on a handed-off sha, ONCE, not in the suite. Every test file of
# the suite runs one by one under GIT_DIR, GIT_INDEX_FILE and GIT_WORK_TREE naming a scratch repository this script
# creates (printed on its own line); every file must exit 0, and the scratch repository, .git AND work tree, must be
# byte-identical at the end. Each file runs the way the suite runs it (node --test with test-node.mjs's --import).
#   ./scripts/heavy-slot --node -- node scripts/isolated.mjs -- bash scripts/test-git-rig.sh
# It refuses outside the isolated runner: the variables are set inside its own shell only.
set -u
{ [ "${ISOLATED_RUNNER:-}" = 1 ] && [ -f /.dockerenv ]; } || { echo "test-git-rig: refused: run it inside node scripts/isolated.mjs"; exit 97; }
shopt -s globstar nullglob
# Ruling 253-4 (4): the rig's OWN git calls (the scratch's setup) run with every inherited GIT_ variable gone, as a
# test process does, BEFORE the first one: a GIT_DIR handed to the rig is never written.
while IFS= read -r v; do unset "$v"; done < <(compgen -e | grep '^GIT_')
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
S=$(mktemp -d /tmp/test-git-rig-scratch.XXXXXX)
[ -n "$S" ] && [ -d "$S" ] || { echo "test-git-rig: FAIL: mktemp gave no directory for test-git-rig-scratch"; exit 2; }
echo "test-git-rig: SCRATCH REPOSITORY: $S"
for n in lib.mjs new.mjs kept.ts gone.ts e.ts tracked.txt; do echo "committed $n" >"$S/$n"; done
git -C "$S" init -q -b base && git -C "$S" add . && git -C "$S" -c user.name=rig -c user.email=rig@rig commit -q -m seed || exit 2
for n in lib.mjs new.mjs kept.ts gone.ts e.ts tracked.txt; do echo "modified $n" >"$S/$n"; done
echo untracked >"$S/untracked.txt"
# THE snapshot (scratch-snapshot.mjs, shared with the in-suite witness): path, type, mode, bytes or link target.
snap() { node scripts/scratch-snapshot.mjs "$S"; }
R=$(mktemp -d /tmp/test-git-rig-snap.XXXXXX)
[ -n "$R" ] && [ -d "$R" ] || { echo "test-git-rig: FAIL: mktemp gave no directory for test-git-rig-snap"; exit 2; }
snap >"$R/before.json"
before=$(cat "$R/before.json")
# A rig that found nothing passes nothing (the reviewer, #253): an empty first snapshot or too few test files fail by name.
[ -n "$before" ] || { echo "test-git-rig: FAIL: the scratch repository's first snapshot is empty (scripts/scratch-snapshot.mjs not run from the repository root?)"; exit 2; }
files=(src/**/*.test.js src/**/*.test.ts scripts/**/*.test.js scripts/**/*.test.ts)
[ "${#files[@]}" -ge 300 ] || { echo "test-git-rig: FAIL: found ${#files[@]} test files, fewer than 300: run it from the repository root"; exit 2; }
import=$(node -e 'import("./scripts/test-node.mjs").then((m) => console.log(m.IMPORTS[1]))')
export GIT_DIR="$S/.git" GIT_INDEX_FILE="$S/.git/index" GIT_WORK_TREE="$S"
failed=0 n=0 start=$SECONDS
for f in "${files[@]}"; do
  n=$((n + 1))
  node --test --import "$import" "$f" >/dev/null 2>&1 || { failed=$((failed + 1)); echo "test-git-rig: FAILED under the variables: $f"; }
done
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE
snap >"$R/after.json"
# Compared as PARSED values (ruling 253-6 (b)), never as two strings.
if node -e 'const fs = require("node:fs"), [a, b] = process.argv.slice(1).map((f) => JSON.parse(fs.readFileSync(f, "utf8"))); process.exit(require("node:util").isDeepStrictEqual(a, b) ? 0 : 1)' "$R/before.json" "$R/after.json"; then same=yes; else same=NO; fi
rm -rf "$R"
echo "test-git-rig: $n files, $failed failed, scratch byte-identical: $same, $((SECONDS - start)) s"
[ "$failed" = 0 ] && [ "$same" = yes ]
