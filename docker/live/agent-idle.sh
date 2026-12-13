  # The ONE reader of an agent's state (ruling 285-16 (3), first in long-echo-lib.sh); live-check.sh reads this file
  # once, before any check, so every check and every file it reads calls it.
  # idle <agent>: the product's structured answer (tmm agent list's JSON), the agent's NAME compared exactly (ruling
  # 285-16 (3): a pattern over the printed list matched another agent's name suffix): 0 its state is idle, 1 it is
  # another of the product's five states (telemetry's derive: running, waiting, idle; projects/exited.rs: starting,
  # exited; a row in scripts/long-echo.test.ts holds this list equal to the product's), 2 the read failed, the
  # answer is not the list, the product says its own observation is not conclusive (hub_rpc.rs roster_with: 'panes'
  # is 'ok' only then; 'failed' or 'absent' means its rows are no reading), the agent is not in it exactly once, or its
  # state is no word of the five.
  # agent_state <agent>: the ONE parser of that answer (ruling 291-1 (2)): prints the agent's state word and answers 0
  # when it is a reading as above; anything else ends 2 and prints nothing (a parser that printed a word and then
  # ended non-zero included: its bytes are dropped). Every read of an agent's state under
  # docker/live goes through it (a row in scripts/agent-idle.test.ts holds that).
  agent_state() { local l w; l=$(tmm agent list --project live --output json) || return 2; w=$(node -e 'let j; let a; try { j = JSON.parse(require("node:fs").readFileSync(0, "utf8")); a = j.agents; } catch { process.exit(2); } if (j === null || typeof j !== "object" || j.panes !== "ok") process.exit(2); const m = Array.isArray(a) ? a.filter((x) => x !== null && typeof x === "object" && x.name === process.argv[1]) : []; if (m.length !== 1 || !["running", "waiting", "idle", "starting", "exited"].includes(m[0].state)) process.exit(2); process.stdout.write(m[0].state);' "$1" <<<"$l") || return 2; [ -n "$w" ] || return 2; printf '%s' "$w"; }
  # state_is <agent> <word>: ONE poll: 0 the agent's state is <word>, 1 another of the five, 2 no reading; STATE holds
  # that poll's word ('' for no reading), so a wait's end can say what its LAST poll read.
  state_is() { STATE=$(agent_state "$1") || STATE=""; [ -n "$STATE" ] || return 2; [ "$STATE" = "$2" ]; }
  idle() { state_is "$1" idle; }
  # state_wait <agent> <word> <seconds> <poll>: polls state_is until it answers 0 or the deadline has passed; answers
  # the LAST poll's 0, 1 or 2 (a wait that cannot carry a 2 to its caller reads a failed list as 'not yet').
  state_wait() { local end=$((SECONDS + $3)) r; while :; do r=0; state_is "$1" "$2" || r=$?; [ $r = 0 ] && return 0; [ $SECONDS -ge $end ] && return $r; sleep "$4"; done; }
  # agent_ready <agent>: ready to be typed into (a name of its own: three checks have a ready() of another fact): idle (agent_state), its start released (no start mark: the backend's own
  # ready edge where it has one), and its screen settled: two captures 1 s apart, BOTH ending with success and equal
  # (ruling 291-4 (2): a capture that ends non-zero is no reading, its bytes dropped, never a settled screen; both
  # captures are of the agent's OWN pane, resolved ONCE per poll by gpane: no pane found is 'its pane was not found',
  # never tmux's current pane by an empty target). READY_AT
  # says which of the three the last poll looked at last; 0 ready, 1 not, 2 the state could not be read.
  # gpane <name>: the ONE pane id (%N) of the window with exactly that name, or a failure (ruling 291-5): the list
  # failing (its bytes dropped), no such window, or two; never an empty answer with success.
  gpane() { local l p; l=$(tmux list-panes -a -F '#{pane_id} #{window_name}' 2>/dev/null) || return 1; p=$(printf '%s\n' "$l" | awk -v w="$1" '$2==w{print $1; n++} END{exit n==1?0:1}') || return 1; [[ $p =~ ^%[0-9]+$ ]] || return 1; printf '%s' "$p"; }
  settled_screen() { local p a b; p=$(gpane "$1") || { READY_AT=nopane; return 1; }; a=$(tmux capture-pane -p -t "$p" 2>/dev/null) || { READY_AT=noscreen; return 1; }; sleep 1; b=$(tmux capture-pane -p -t "$p" 2>/dev/null) || { READY_AT=noscreen; return 1; }; [ -n "$a" ] && [ "$a" = "$b" ]; }
  agent_ready() { READY_AT=state; idle "$1" || return $?; READY_AT=mark; [ ! -e "/work/live/.tmm/agents/$1/starting" ] || return 1; READY_AT=screen; settled_screen "$1"; }
  # screen_class <agent>: the caller's pane_class word for the agent's own screen, read through the one checked pane
  # id and a capture that succeeded; else 'its pane was not found' or 'its screen could not be read' (ruling 291-5).
  screen_class() { local p s; p=$(gpane "$1") || { echo "its pane was not found"; return 0; }; s=$(tmux capture-pane -p -t "$p" 2>/dev/null) || { echo "its screen could not be read"; return 0; }; printf '%s\n' "$s" | pane_class; }
  # ready_said: what the last poll of agent_ready looked at last (READY_AT: state, mark, screen, nopane when its pane
  # was not found, or noscreen when a capture of the screen failed: a screen not read is not an unsettled one).
  ready_said() { case ${READY_AT:-state} in mark) echo "idle, its start mark still present" ;; screen) echo "idle, its screen not settled" ;; noscreen) echo "idle, its screen could not be read" ;; nopane) echo "idle, its pane was not found" ;; *) state_said idle ;; esac; }
  # state_said <word>: what the LAST poll read, by name: '<word>', 'not <word>: <the product's word>', or 'its state
  # could not be read'; never a second read.
  state_said() { if [ -z "${STATE:-}" ]; then echo "its state could not be read"; elif [ "$STATE" = "$1" ]; then echo "$1"; else echo "not $1: $STATE"; fi; }
