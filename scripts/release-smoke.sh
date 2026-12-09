#!/bin/sh
# scripts/release-smoke.sh <tmm-*.tar.gz> (board #232): unpack a release asset into a private directory and run its
# tmm there: setup, a gateway on port 19899 of 127.0.0.1 (written into its private config), its status. Everything it
# touches is in that directory, with a clean environment (no TMUX, its own TMUX_TMPDIR, HOME and config root), so a
# live gateway and a live tmux server of the host are never reached. On exit the gateway it started is stopped BY ITS
# OWN PID (env execs tmm, so $! is tmm itself), the stop is confirmed, and the directory is removed.
# The release command runs it on Linux inside a container; on the Mac host natively (development.md).
set -eu
[ -f "${1:-}" ] || { echo "usage: $0 <tmm-*.tar.gz>"; exit 2; }
d=$(mktemp -d "${TMPDIR:-/tmp}/tmm-smoke.XXXXXX"); pid=
stop() {
  if [ -n "$pid" ] && kill "$pid" 2>/dev/null; then
    i=0; while kill -0 "$pid" 2>/dev/null; do i=$((i + 1)); [ "$i" -lt 40 ] || { echo "SMOKE: gateway $pid did not stop"; break; }; sleep 0.25; done
  fi
  rm -rf "$d"
}
trap stop EXIT
tar -xzf "$1" -C "$d"
# TMM_SMOKE_RUNNER: a program that runs the binary (qemu-aarch64 for the aarch64 asset, ruling 232-6 (4)).
R=${TMM_SMOKE_RUNNER:-}
# Each value quoted on its own: a private path may hold a space (validator, #232 note 30 (3)).
run() { env -i HOME="$d" PATH=/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin TMUX_TMPDIR="$d" XDG_CONFIG_HOME="$d/config" $R "$d/tmm" "$@"; }
run setup --host 127.0.0.1
# Its own port, in its own config (the file the service start reads), so a gateway of the host on 9899 is never asked.
c="$d/config/teammux/config.toml"; { echo 'port = 19899'; grep -v '^port *=' "$c"; } > "$c.new" && mv "$c.new" "$c"
grep -q '^port = 19899$' "$c" || { echo "SMOKE FAILED: the private config has no port line"; exit 1; }
# Not through run(): a backgrounded function is a subshell, and $! would be that shell, not the gateway.
env -i HOME="$d" PATH=/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin TMUX_TMPDIR="$d" XDG_CONFIG_HOME="$d/config" $R "$d/tmm" gateway start --service >"$d/gateway.log" 2>&1 & pid=$!
i=0
# The status is captured whole, then read: a reader that stops early (grep -q) would close tmm's stdout under it.
while st=$(run gateway status 2>&1); ! printf '%s\n' "$st" | grep -q '^gateway   answering'; do
  i=$((i + 1)); [ "$i" -lt 80 ] || { echo "SMOKE FAILED: no answer"; cat "$d/gateway.log"; exit 1; }; sleep 0.25
done
printf '%s\n' "$st" | grep -E '^(gateway|build|listen) '
test -f "$d/teams/dev.json" && test -f "$d/LICENSE"
comm=$(cat "/proc/$pid/comm" 2>/dev/null || ps -o comm= -p "$pid" 2>/dev/null)
[ "${comm##*/}" = "${R:-tmm}" ] || [ "${comm##*/}" = tmm ] || { echo "SMOKE FAILED: pid $pid is not the gateway (${comm:-gone})"; exit 1; }
# Stop it now, by that pid, and prove the port free and the directory gone before saying OK (ruling 232-5 (2)).
kill "$pid"; i=0; while kill -0 "$pid" 2>/dev/null; do i=$((i + 1)); [ "$i" -lt 40 ] || { echo "SMOKE FAILED: gateway $pid did not stop"; exit 1; }; sleep 0.25; done
st=$(run gateway status 2>&1) || true; printf '%s\n' "$st" | grep -q '^gateway   not running' || { echo "SMOKE FAILED: the port still answers"; printf '%s\n' "$st"; exit 1; }
pid=; rm -rf "$d"; [ ! -e "$d" ] || { echo "SMOKE FAILED: $d is still there"; exit 1; }
echo SMOKE_OK
