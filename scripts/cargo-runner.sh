#!/bin/sh
# Board #282 (ruling 282-1 (7)): cargo's runner for this host triple (.cargo/config.toml). An executable whose PARENT
# DIRECTORY is named deps is a test harness (cargo puts test and bench binaries there; nothing about what is above it
# is read): it asks the ONE guard (isolation-guard.mjs, beside this script) and, refused, ends with that status having
# started nothing. Every other executable (cargo run's) is run unchanged. The marker and the override live only in the
# guard; this script holds no copy of either. Named limits (testing.md § the isolated runner): a doubled separator right
# before the file's name gives an empty word and passes through (cargo hands exactly one separator after deps, measured
# in three target shapes, validator #282 note 71; only a person typing this script by hand could, and a harness typed by
# hand is already a named limit); with no slash in this script's own name the guard's module is not found and the run
# ends non-zero with nothing started (cargo hands an absolute path); with no node on PATH the same (127).
# The parent's name and this script's directory by the shell's own expansion: no program on PATH decides the class
# (validator's measurement, #282 note 67: a PATH without dirname and basename let a harness through).
exe_dir=${1%/*}
case "${exe_dir##*/}" in
  deps) node "${0%/*}/isolation-guard.mjs" --use pnpm run test:rust -- "$@" || exit $? ;;
esac
exec "$@"
