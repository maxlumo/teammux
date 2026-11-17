#!/usr/bin/env bash
# STAND-IN C/C++ compiler and archiver for `pnpm run check:mac` (board #143).
# It compiles NOTHING. Each output it is asked for (`-o <file>`, or the
# archive an `ar`-style call names) is made, empty, and it exits 0.
#
# Why it exists: the Apple-target check is `cargo check`, which never links,
# so only the Rust code is checked. But the build scripts of the C crates in
# the graph (libsqlite3-sys bundled, aws-lc-sys) still run the target's C
# compiler, and this host has no Apple clang or SDK (gcc: "unrecognized
# command-line option '-arch'", measured on #143). This file stands in for
# them so the build scripts finish. C code is therefore NOT checked for the
# Apple target, nor is linking or running: those stay the owner's Mac build.
out=""
prev=""
for a in "$@"; do
  if [ "$prev" = "-o" ]; then out="$a"; fi
  case "$a" in
    *.a) if [ -z "$out" ]; then out="$a"; fi ;;
  esac
  prev="$a"
done
if [ -n "$out" ]; then : > "$out" || exit 1; fi
exit 0
