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
  # THE ONE BOUNDED tmm READ (board #293, ruling 293-1 and its precisions): tmm_read <bound> <tmm arguments...> runs
  # ONE tmm read as a child under timeout's KILL form for <bound> seconds (a real limit), its output into a FILE made
  # for this call alone and removed on every path, opened by the reader itself on a descriptor BEFORE the child starts
  # (its own statement: a file that cannot be opened is 6, no child runs and no end code is said), the child writing to
  # that descriptor; never a substitution or a pipe, which a process the child left
  # could hold open past the bound: ruling 285-34's form), and reads the file once after the child ENDED. Its FIRST
  # statement empties OUT and TMM_END; the bytes reach OUT only after the child ended with success. Answers: 0 read
  # (OUT its output), 2 not read: the child ended non-zero, whatever it printed (TMM_END its code, for the sentence's
  # figure only: no cause is named from a code, so whether the bound ended it is never said), 4 its bound was refused
  # (one to four digits, not zero) and nothing was asked, 6 its file could not be made or read. tmm_said <code> <bound>
  # <what> <end> words a code that is not 0, with the bound the call was given and the end code its caller took into a
  # local beside the code, in the call's one form ('r=0; tmm_read ... || r=$?; e=$TMM_END'), so a later read of the
  # kind cannot change the figure.
  # THE ONE READ OF THE ROOM: room_has <bound> <limit> [-F] <pattern>: tmm_read of 'log --project live --limit
  # <limit>', then the site's own pattern, basic or fixed (-F) as the site wrote it, matched over those bytes (a
  # here-string of a finished read: no pipe from tmm log). Its FIRST statement empties ROOM, MATCH and COUNT. Answers:
  # 0 seen (ROOM the log, MATCH the matching lines, COUNT their number), 1 read and not seen (MATCH empty, COUNT 0; a
  # caller decides on the CODE, and reads COUNT only on 0 or 1), 2, 4 and 6 tmm_read's, 4 also a limit or an EMPTY
  # pattern refused (an empty pattern matches every line, even of an empty room), 5 the room was read
  # and its match failed (grep's own error). A count is a count only of a log that was read and matched.
  # Both run in the caller's shell, never in a substitution or a pipeline (their slots would be set in a child and
  # lost), and their caller takes the code first, 'r=0; room_has ... || r=$?', then decides on r (ruling 293-1 (1)); room_said
  # <code> <bound> <end> words the room's codes.
  # tmm_secs: the bound on one tmm read, 30 s, above the sum of tmm's own configured limits, 22 s (its connect, 2 s,
  # its auth reply and its method's reply, 10 s each: CONNECT_TIMEOUT and RPC_TIMEOUT in src-tauri/src/bin/tmm.rs; a
  # sum of figures, not a measured maximum): the effective KILL bound is what limits the read.
  tmm_secs=30
  tmm_read() { OUT=""; TMM_END=""; local b=${1-} o fd r=0; [[ $b =~ ^[1-9][0-9]{0,3}$ ]] || return 4; shift; o=$(mktemp 2>/dev/null) || return 6; { exec {fd}>"$o"; } 2>/dev/null || { rm -f -- "$o" 2>/dev/null; return 6; }; timeout -s KILL "${b}s" tmm "$@" >&"$fd" 2>/dev/null </dev/null || r=$?; exec {fd}>&-; if [ $r != 0 ]; then rm -f "$o"; TMM_END=$r; return 2; fi; OUT=$(<"$o") || { OUT=""; rm -f "$o"; return 6; }; rm -f "$o"; return 0; }
  tmm_said() { case $1 in 2) echo "$3 was not read: it ended with ${4:-no code}; its bound ${2:-not given} s" ;; 4) echo "$3 was not asked: its read was refused" ;; 6) echo "$3 was not read: its output file could not be made or read" ;; *) echo "$3 was not read" ;; esac; }
  room_has() { ROOM=""; MATCH=""; COUNT=""; local b=${1-} n=${2-} f="" r=0 m; [[ $n =~ ^[1-9][0-9]{0,3}$ ]] || { OUT=""; TMM_END=""; return 4; }; shift $(($# < 2 ? $# : 2)); [ "${1-}" = -F ] && { f=-F; shift; }; [ $# = 1 ] && [ -n "$1" ] || { OUT=""; TMM_END=""; return 4; }; tmm_read "$b" log --project live --limit "$n" || return $?; m=$(grep $f -e "$1" <<<"$OUT") || r=$?; case $r in 0) COUNT=$(grep -c '' <<<"$m") || { COUNT=""; return 5; }; ROOM=$OUT; MATCH=$m; return 0 ;; 1) ROOM=$OUT; COUNT=0; return 1 ;; *) return 5 ;; esac; }
  room_said() { if [ "$1" = 5 ]; then echo "the room was read and its match failed"; else tmm_said "$1" "${2-}" "the room" "${3-}"; fi; }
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
  # captures are of the agent's OWN pane, resolved ONCE per poll by gpane: a pane not identified is gpane's word (pane_said),
  # never tmux's current pane by an empty target; gpane's codes stop here: it answers 1). READY_AT
  # says which of the three the last poll looked at last; 0 ready, 1 not, 2 the state could not be read.
  # gpane <name> [<socket>]: the ONE pane id (%N) of the window with exactly that name in the rig's one session, live,
  # on the caller's socket (none: the default server), by tmux's OWN comparison (ruling 292-2): one list of every pane,
  # each row its id, a blank and tmux's answer to 'session name EQUAL live AND window name EQUAL <name>'; no name is
  # ever printed or parsed here, so no name can forge a row. The format text is exactly the one validator-2 measured
  # on tmux 3.2a and 3.5a (board #292 note 23); an edit of it is measured again on both before it lands. The asked
  # name is held to ASCII letters, digits, '-' and '_' (the rig's rule, a subset of the product's) before any call.
  # Answers: 0 and the id (exactly one row says 1); 1 its pane was not found (every row read and said 0); 2 the list
  # could not be read (it ended non-zero, whatever it printed, or gave no row or a row that is not '%N 0' or '%N 1';
  # every line the shell reads from the call's output is checked, the end included: a final dot keeps the shell from
  # dropping trailing line ends, so an empty row at the end makes the list not read too; NAMED LIMIT: the substitution
  # drops a NUL byte, so a row holding one is not seen as malformed; tmux prints each row as a C string, which
  # cannot hold one, read from its source); 3 the name did not identify exactly one pane; 4 the name was refused, nothing asked; 5 a socket
  # argument given EMPTY, nothing asked (never the default server). pane_said <code> words it.
  gpane() { local LC_ALL=C l r id="" n=0; [[ $1 =~ ^[A-Za-z0-9_-]+$ ]] || return 4; [ $# -lt 2 ] || [ -n "$2" ] || return 5; l=$(tmux ${2:+-S "$2"} list-panes -a -F "#{pane_id} #{&&:#{==:#{session_name},live},#{==:#{window_name},$1}}" 2>/dev/null; r=$?; printf .; exit $r) || return 2; l=${l%.}; [[ $l == *$'\n' ]] || return 2; l=${l%$'\n'}; while IFS= read -r r; do [[ $r =~ ^(%[0-9]+)\ ([01])$ ]] || return 2; [ "${BASH_REMATCH[2]}" = 1 ] && { id=${BASH_REMATCH[1]}; n=$((n + 1)); }; done <<<"$l"; [ $n = 1 ] && { printf '%s' "$id"; return 0; }; [ $n = 0 ] && return 1; return 3; }
  pane_said() { case $1 in 1) echo "its pane was not found" ;; 2) echo "the pane list could not be read" ;; 3) echo "its name did not identify exactly one pane" ;; 4) echo "its name was refused before any lookup" ;; 5) echo "its socket was given empty, nothing was asked" ;; *) echo "its pane was not looked up" ;; esac; }
  # THE ONE CAPTURE (ruling 292-6): capture_at [--socket <path>] <id> [capture flags] captures pane <id>, already
  # checked by its caller, into the fixed slot SCREEN and says the read in SCREEN_AT. It runs in the caller's shell
  # (never inside a substitution or a pipeline: its slot would be set in a child and lost). Its FIRST statement clears
  # the slot and assigns the word, on every path; the bytes reach SCREEN only after the capture ended with success.
  # '--socket' is its own word (tmux's own '-S' there is the history start) and must carry a path; an empty one is
  # refused and nothing is asked. The id must have a pane id's form (%N): an empty one or a name (which tmux would
  # resolve by its own prefix and pattern rules) asks nothing. Answers 0 (SCREEN_AT 'read'), 5 (the empty socket),
  # 6 (the capture ended non-zero) or 7 (no pane id).
  capture_at() { SCREEN=""; SCREEN_AT=$(screen_said 6); local sock="" s; if [ "${1-}" = --socket ]; then [ -n "${2-}" ] || { SCREEN_AT=$(screen_said 5); return 5; }; sock=$2; shift 2; fi; [[ ${1-} =~ ^%[0-9]+$ ]] || { SCREEN_AT=$(screen_said 7); return 7; }; local id=$1; shift; s=$(tmux ${sock:+-S "$sock"} capture-pane -p "$@" -t "$id" 2>/dev/null) || return 6; SCREEN=$s; SCREEN_AT=read; }
  # THE ONE NAMED READER: screen_at [--socket <path>] <name> [capture flags]: the window's one pane by gpane (on that
  # socket; none: the default server), looked up ONCE, then capture_at of that id on the same socket. '--socket' is
  # capture_at's own word and must carry a path: an empty or missing one is refused (5) and nothing is asked. A pane
  # not identified captures nothing: SCREEN empty, SCREEN_AT gpane's word, its code returned (1 to 5). Same shell
  # rules as capture_at.
  screen_at() { SCREEN=""; SCREEN_AT=$(screen_said 6); local sock="" p r; if [ "${1-}" = --socket ]; then [ -n "${2-}" ] || { SCREEN_AT=$(screen_said 5); return 5; }; sock=$2; shift 2; fi; p=$(gpane "${1-}" ${sock:+"$sock"}) || { r=$?; SCREEN_AT=$(screen_said "$r"); return "$r"; }; shift; capture_at ${sock:+--socket "$sock"} "$p" "$@"; }
  # THE ONE DISPLAY READER inside a printed message (ruling 292-9, B2c; 292-12 (2); 292-13; 292-14): screen_tail <n>
  # [--socket <path>] <name> [capture flags] prints the last <n> non-blank lines of ONE screen_at read, JOINED for one
  # message (each line followed by '|', no line end); else ONE word of why, '(...)|': '(its screen read, blank)' when
  # the read selected no non-blank line, '(<the read's word>)' when it was not read, '(its line count was refused,
  # nothing was asked)' for a count that is not one to four digits and not zero (refused before any read), '(its
  # screen was read and could not be shown)' when the selection or the trim failed. The selection and the trim are two
  # steps, each status read apart: 'blank' comes only from a selection that chose nothing. It decides nothing and
  # always answers 0. Its calls are written '$(screen_tail <count> [--socket "$S"] <name word>)' inside a printed
  # message; a row in scripts/live-targets.test.ts COUNTS them in the raw text (ruling 292-17): it proves no form.
  screen_tail() { local n=${1-} t r=0; shift $(($# > 0)); [[ $n =~ ^[1-9][0-9]{0,3}$ ]] || { printf '%s|' "(its line count was refused, nothing was asked)"; return 0; }; screen_at "$@" || { printf '%s|' "($SCREEN_AT)"; return 0; }; t=$(grep -v '^[[:space:]]*$' <<<"$SCREEN") || r=$?; [ "$r" = 1 ] && { printf '%s|' "(its screen read, blank)"; return 0; }; [ "$r" = 0 ] || { printf '%s|' "(its screen was read and could not be shown)"; return 0; }; t=$(tail -n "$n" <<<"$t" 2>/dev/null) || { printf '%s|' "(its screen was read and could not be shown)"; return 0; }; while IFS= read -r r; do printf '%s|' "$r"; done <<<"$t"; return 0; }
  # THE FACT OF A SCREEN A CHECK DOES NOT PRINT (ruling 292-13 with its precision: a pane's screen dumped without the
  # prefix is withheld from every run): ONE line with the check's own prefix, '<what>: read, <N> non-blank lines, not
  # shown' (N its own token), '<what>: not read: <the word>', or '<what>: read, its lines could not be counted'.
  # <what> is the caller's own words: the line names no window (a name composed at run time is cut by the runner's
  # filter; the pane note's rule, 281-5). Each answers 0 and decides nothing.
  # text_fact <what> <text>: of a screen already read into <text>. slot_fact <what>: of the slot's last read (SCREEN and
  # SCREEN_AT, as capture_at or screen_at left them). screen_fact <what> [--socket <path>] <name> [capture flags]: ONE
  # screen_at read, then its slot's fact.
  text_fact() { local c r=0; c=$(grep -c -v '^[[:space:]]*$' <<<"${2-}") || r=$?; if [ "$r" -gt 1 ] || ! [[ $c =~ ^[0-9]+$ ]]; then echo "live-check: $check: $1: read, its lines could not be counted"; else echo "live-check: $check: $1: read, $c non-blank lines, not shown"; fi; return 0; }
  slot_fact() { if [ "${SCREEN_AT:-}" = read ]; then text_fact "$1" "$SCREEN"; else echo "live-check: $check: $1: not read: ${SCREEN_AT:-its screen was not read}"; fi; return 0; }
  screen_fact() { local what=${1-}; shift $(($# > 0)); screen_at "$@" || SCREEN=""; slot_fact "$what"; }
  # screen_said <code>: the ONE sayer of a screen read's outcome: 6 'its screen could not be read', 7 'it was given no
  # pane id, nothing was asked', 1 to 5 gpane's word.
  screen_said() { case $1 in 6) echo "its screen could not be read" ;; 7) echo "it was given no pane id, nothing was asked" ;; *) pane_said "$1" ;; esac; }
  # screen_word: what the LAST read said, for a wait's FAIL line: its word, or 'its screen read, the awaited text not
  # on it' when it was read (a poll that read the screen and did not find what it waits for).
  # wait_said <seconds> <absence>: a wait's FAIL sentence chosen by what its LAST poll read: <absence> (the text not
  # on a screen that WAS read), else 'timed out after <seconds> s: <the read's word>': never an absence it did not read.
  wait_said() { if [ "${SCREEN_AT:-}" = read ]; then echo "$2"; else echo "timed out after $1 s: ${SCREEN_AT:-its screen was not read}"; fi; }
  screen_word() { if [ "${SCREEN_AT:-}" = read ]; then echo "its screen read, the awaited text not on it"; else echo "${SCREEN_AT:-its screen was not read}"; fi; }
  settled_screen() { local p a b; p=$(gpane "$1") || { READY_AT=pane$?; return 1; }; a=$(tmux capture-pane -p -t "$p" 2>/dev/null) || { READY_AT=noscreen; return 1; }; sleep 1; b=$(tmux capture-pane -p -t "$p" 2>/dev/null) || { READY_AT=noscreen; return 1; }; [ -n "$a" ] && [ "$a" = "$b" ]; }
  agent_ready() { READY_AT=state; idle "$1" || return $?; READY_AT=mark; [ ! -e "/work/live/.tmm/agents/$1/starting" ] || return 1; READY_AT=screen; settled_screen "$1"; }
  # screen_class <agent>: the caller's pane_class word for the agent's own screen, read through the one checked pane
  # id and a capture that succeeded; else gpane's word (pane_said) or 'its screen could not be read' (ruling 291-5).
  screen_class() { local p s; p=$(gpane "$1") || { pane_said $?; return 0; }; s=$(tmux capture-pane -p -t "$p" 2>/dev/null) || { screen_said 6; return 0; }; printf '%s\n' "$s" | pane_class; }
  # pane_cmd <name>: the command the window's ONE pane runs (gpane, the default server), printed with 0 only when its
  # read ended with success and said something; else the read's word (gpane's, or 'its command could not be read')
  # and non-zero. A caller decides on the command only through this status (board #292 B2b), never on its text alone.
  pane_cmd() { local p r c; p=$(gpane "$1") || { r=$?; pane_said "$r"; return "$r"; }; c=$(tmux display-message -p -t "$p" '#{pane_current_command}' 2>/dev/null) && [ -n "$c" ] || { echo "its command could not be read"; return 6; }; printf '%s' "$c"; }
  # ready_said: what the last poll of agent_ready looked at last (READY_AT: state, mark, screen, pane1 to pane4 when
  # its pane was not identified (gpane's code, said by pane_said), or noscreen when a capture of the screen failed: a screen not read is not an unsettled one).
  ready_said() { case ${READY_AT:-state} in mark) echo "idle, its start mark still present" ;; screen) echo "idle, its screen not settled" ;; noscreen) echo "idle, $(screen_said 6)" ;; pane[1-5]) echo "idle, $(screen_said "${READY_AT#pane}")" ;; *) state_said idle ;; esac; }
  # state_said <word>: what the LAST poll read, by name: '<word>', 'not <word>: <the product's word>', or 'its state
  # could not be read'; never a second read.
  state_said() { if [ -z "${STATE:-}" ]; then echo "its state could not be read"; elif [ "$STATE" = "$1" ]; then echo "$1"; else echo "not $1: $STATE"; fi; }
  # THE TWO JUDGES of a hook's prompt text against a typed line (board #258): ctx-echo's and kiro-ctx's one definition,
  # moved here unchanged from live-check.sh's ctx-echo block (ruling 258-K1 (5)).
  # Byte for byte: everything after the stamp's sender is the body AS TYPED ($2), and it holds the
  # field segment ($3) exactly. As typed: into a CLI whose '@' opens a file picker (codex, omp, pi:
  # Backend::at_opens_picker) the product types every '@' as U+FF20 ($4 = picker), so that is the
  # text the hook must return; the field holds no '@'. The stamp the product types before the body may carry
  # the product's OWN field (a backend that answers echoes_context_field, with a reading): that is allowed, and
  # lead_field says which, as a word: the field at the very start of a prompt, measured when it is there.
  # exact_word prints its answer, exact or not-exact, and ends 0 (ruling 258-K6: a judge answers in words, so a judge
  # that did not answer is never read as 'not exact'); exact() is the boolean of that word, ctx-echo's form unchanged:
  # the status of its substitution is NOT taken, by design, so ctx-echo's own 'changed' can still rest on a judge that
  # did not run (carried to ctx-echo, not built here).
  exact_word() { node --no-warnings -e 'const [e, sent, seg, picker] = process.argv.slice(1); const t = JSON.parse(e); const body = picker === "picker" ? sent.replaceAll("@", "\uff20") : sent; const head = t.slice(0, t.length - body.length); process.stdout.write(t.endsWith(body) && t.includes(seg) && /^\[tmm chat \d{4}-\d\d-\d\d \d\d:\d\d( ctx \d{1,3}%)?\] [^:\n]+: $/u.test(head) ? "exact" : "not-exact")' "$1" "$2" "$3" "$4"; }
  exact() { local w; w=$(exact_word "$@") || return 1; [ "$w" = exact ]; }
  lead_field() { node --no-warnings -e 'process.stdout.write(/^\[tmm chat [^\]\n]* ctx \d{1,3}%\] /u.test(JSON.parse(process.argv[1])) ? "present" : "absent")' "$1"; }
