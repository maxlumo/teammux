# live-check's kiro-ctx check (board #258 (c), rulings 258-K1, K2, K3), SOURCED by kiro-v3.sh, whose road it runs on
# whole: the staged kiro-cli, the key in an UNEXPORTED shell variable, the keyed CHILD, every action one `step` (the
# first failed step stops the run), and the export of a closed report beside the tripwire (kiro-export.mjs, its
# kiro-ctx templates). Nothing of a pane, a hook payload or a file kiro wrote leaves: only words of a closed set.
#
# THE QUESTION: does the REAL kiro-cli's prompt hook give back a typed line holding the context field
# '[tmm chat <stamp> ctx 47%]' unchanged, on V3 and on V2? One agent per engine (kc3 on V3, the rig's own door; kc2 on
# V2, the door moved as #226 moves it), ONE message each carrying the field twice (mid-line, and at the start of the
# message's second line), so ONE model turn each. Both placements ride that ONE message, so a kiro that re-wraps a
# pasted line end is measured-changed with no word for which placement (258-K1 (1)). The hook's prompt row is read from the store by its marker and
# judged by agent-idle.sh's exact() and lead_field(), ctx-echo's own judges.
# THE ENGINE IS OBSERVED (258-K3 (a)): kiro_facts.py's engine word of the kiro-cli chat process in the agent pane's
# process tree, and beside it the word of the product's recorded launch line (launch.json's cmd); the ps step fails,
# before the turn is spent, unless both are the engine asked.
# THE WAIT is not a step that fails (258-K3 (C)): after the post it polls until the first of: the window has no
# delivery row left (the echo's receipt), the room holds an unconfirmed report for the agent, or the bound.
# THE BOUND, 185 s: the turn's own allowance, 120 s (a one-word answer; ctx-echo allows each line 120 s), plus the
# product's report clock, 45 s, which runs from the turn's END (telemetry.rs DELIVERY_ACK_SECS), plus the sweep's tick,
# 20 s (capture.rs CAPTURE_INTERVAL, which runs report_all_unconfirmed).
kctx_bound=${KCTX_BOUND:-185}
kctx_db="$HOME/.config/teammux/state.db"

# kctx_body <agent>: the message (KCTX_BODY) and its two field segments (KCTX_SEG1 mid-line, KCTX_SEG2 the second
# line's start, its line end included), with the run's stamp.
kctx_body() {
  local m="CTX-ECHO-258-$1"
  KCTX_SEG1="[tmm chat $kctx_stamp ctx 47%] human: $m-mid"
  KCTX_SEG2=$'\n'"[tmm chat $kctx_stamp ctx 47%] human: $m-start reply with the single word ok"
  KCTX_BODY="@$1 $KCTX_SEG1 first line$KCTX_SEG2"
}
# THE ONE READER (ruling 258-K5 (1)): the ONLY way this check takes a fact from a child it starts itself (python3,
# node, kiro-cli; the road's existing readers, agent-idle.sh's and kv3_ps's chain, stay as they are). kctx_run <name>
# <command...> runs the command with its stdout to r/<name>.out, its stderr to r/<name>.err and its exit status to
# r/<name>.st, and answers that status. kctx_put <name> <word> records a word the check itself decided, status 0.
# kctx_st <name>: the recorded status (digits), absent (never run) or unreadable. kctx_val <name> <set> answers the
# payload ONLY when the status is 0 and the payload is one line matching the closed set whole; absent when it was not
# run; unreadable otherwise. kctx_lines <name> <array>: the payload's lines into the array, 0 only when the status is
# 0 and the file was read. A fact line is built from these alone.
kctx_run() { local n=$1 r=0; shift; "$@" >"$out/r/$n.out" 2>"$out/r/$n.err" || r=$?; printf '%s\n' "$r" >"$out/r/$n.st" || return 1; return "$r"; }
kctx_put() { printf '%s\n' "$2" >"$out/r/$1.out" && printf '0\n' >"$out/r/$1.st"; }
kctx_st() { local s=""; [ -e "$out/r/$1.st" ] || { echo absent; return 0; }; { read -r s <"$out/r/$1.st"; } 2>/dev/null || s=""; if [[ $s =~ ^[0-9]+$ ]]; then echo "$s"; else echo unreadable; fi; }
kctx_val() { local s L=(); s=$(kctx_st "$1"); [ "$s" = absent ] && { echo absent; return 0; }; [ "$s" = 0 ] || { echo unreadable; return 0; }; { mapfile -t L <"$out/r/$1.out"; } 2>/dev/null || { echo unreadable; return 0; }; if [ ${#L[@]} = 1 ] && [[ ${L[0]} =~ ^($2)$ ]]; then echo "${L[0]}"; else echo unreadable; fi; }
kctx_lines() { [ "$(kctx_st "$1")" = 0 ] || return 1; { mapfile -t "$2" <"$out/r/$1.out"; } 2>/dev/null; }
# Actions, each called only by `step`.
kctx_spawn() { kv3_to "registry-$1.txt" tmm registry save --name "$1" --backend kiro --system "Live check agent. Do exactly what you are asked." && kv3_to "spawn-$1.txt" tmm spawn "$1" --project live; }
kctx_ready() { local end=$((SECONDS + ${KCTX_READY:-120})); until agent_ready "$1"; do [ $SECONDS -ge $end ] && return 1; sleep "${KV3_POLL:-2}"; done; }
kctx_engines='v2|v3|none|unreadable|absent'
# kctx_ps <agent> <engine asked>: the pane's tree (kv3_ps), then the two engine words by the reader; fails unless both
# are the one asked (a parser that ended non-zero is unreadable, whatever it printed).
kctx_ps() {
  kv3_ps "$1" || return 1
  kctx_run "engine-$1" python3 "$kv3_lib/kiro_facts.py" observed "$out/pane-pid-$1.txt" "$out/ps-$1.txt"
  kctx_run "launch-$1" python3 "$kv3_lib/kiro_facts.py" launch "$ws/.tmm/agents/$1/launch.json"
  [ "$(kctx_val "engine-$1" "$kctx_engines")" = "$2" ] && [ "$(kctx_val "launch-$1" "$kctx_engines")" = "$2" ]
}
# The post types the body built here; the facts judge the SAME body, rebuilt by kctx_body (one source, 258-K5 (2)).
kctx_post() { kctx_body "$1"; kv3_to "post-$1.txt" tmm send --project live "$KCTX_BODY"; }
# kctx_pending <agent> <name>: the agent's PENDING delivery rows, counted by the reader under <name>, by the PRODUCT's
# own definition (store/activity.rs pending_deliveries: this session, this window, held = 0); the session is the live
# project's, read from the projects table, exactly one non-empty row or the read fails.
kctx_pending() { kctx_run "$2" python3 -c 'import sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
s = db.execute("SELECT session FROM projects WHERE name = ?", ("live",)).fetchall()
if len(s) != 1 or not s[0][0]: sys.exit(1)
print(db.execute("SELECT count(*) FROM deliveries WHERE session = ? AND win = ? AND held = 0", (s[0][0], sys.argv[2])).fetchone()[0])' "$kctx_db" "$1"; }
# kctx_wait <agent>: the poll (never fails); its last poll's word, recorded: row-gone, report or bound.
kctx_wait() {
  local end=$((SECONDS + kctx_bound)) r
  while :; do
    kctx_pending "$1" "poll-$1"; [ "$(kctx_val "poll-$1" '[0-9]+')" = 0 ] && { kctx_put "wait-$1" row-gone; return 0; }
    r=0; room_has "$tmm_secs" 80 -F "[tmm] unconfirmed $1 " || r=$?
    [ "$r" = 0 ] && { kctx_put "wait-$1" report; return 0; }
    [ $SECONDS -ge $end ] && { kctx_put "wait-$1" bound; return 0; }
    sleep "${KV3_POLL:-2}"
  done
}
# kctx_version <when>: the binary's version read by the reader (stdout alone, its status apart); never fails.
# kctx_ver <when> words it: absent when not read; unreadable on any status but 0 or no version in the text.
kctx_version() { kctx_run "version-$1" kiro-cli --version; return 0; }
kctx_vre='[0-9]{1,3}([.][0-9]{1,3}){0,2}'
kctx_ver() {
  local s
  s=$(kctx_st "version-$1"); [ "$s" = absent ] && { echo absent; return 0; }; [ "$s" = 0 ] || { echo unreadable; return 0; }
  kctx_run "vparse-$1" python3 "$kv3_lib/kiro_facts.py" version "$out/r/version-$1.out"
  kctx_val "vparse-$1" "$kctx_vre|unreadable|absent"
}
# The run's FIRST version read FAILS its step unless it gives a version (258-K5 (3)): nothing is spawned, nothing posted.
kctx_version_first() { kctx_version before; [[ $(kctx_ver before) =~ ^[0-9] ]]; }
# kctx_room <agent>: the room's one read for the agent, right after its own wait (agent-idle.sh's room_has), so a
# later agent's failed step cannot take it: found, none or not-read; never fails.
kctx_room() {
  local r=0
  room_has "$tmm_secs" 80 -F "[tmm] unconfirmed $1 " || r=$?
  case $r in 0) kctx_put "unconfirmed-$1" found ;; 1) kctx_put "unconfirmed-$1" none ;; *) kctx_put "unconfirmed-$1" not-read ;; esac
  return 0
}

# kctx_status <step name>: ok, failed, not-run, absent (no line) or unreadable, from the report's own step lines (a
# builtin read of the report this shell wrote, no child).
kctx_status() { local l w=absent; { while IFS= read -r l; do if [[ $l =~ ^step\ [0-9]+\ $1\ (.*)$ ]]; then w=${BASH_REMATCH[1]}; fi; done <"$out/report.grammar"; } 2>/dev/null || { echo unreadable; return 0; }; case $w in absent) echo absent ;; ok) echo ok ;; "not run") echo not-run ;; *) echo failed ;; esac; }

# kctx_facts <agent> <engine asked>: the agent's grammar lines and its verdict, from the reader's records alone.
kctx_facts() {
  local a=$1 want=$2 eo el v w un="" n="" pend="" verdict="" store=not-read body="" field="" ROWS=()
  eo=$(kctx_val "engine-$a" "$kctx_engines"); el=$(kctx_val "launch-$a" "$kctx_engines")
  rep "ctx $a engine asked $want observed $eo launch line $el"
  v=$(kctx_ver "after-$a")
  rep "kiro-cli binary version after-$a $v"
  w=$(kctx_val "wait-$a" 'row-gone|report|bound'); case $w in absent) w=not-run ;; esac
  rep "ctx $a wait ended $w"
  if [ "$(kctx_status "post-$a")" = ok ]; then
    kctx_run "rows-$a" python3 -c 'import json, sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
for (t,) in db.execute("SELECT text FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0 ORDER BY id", (sys.argv[2], "prompt", sys.argv[3])): print(json.dumps(t))' "$kctx_db" "$a" "CTX-ECHO-258-$a"
    kctx_pending "$a" "pending-$a"; pend=$(kctx_val "pending-$a" '[0-9]+')
    if kctx_lines "rows-$a" ROWS && [[ $pend =~ ^[0-9]+$ ]]; then store=read; n=${#ROWS[@]}; fi
    rep "ctx $a store $store"
    if [ $store = read ]; then
      case $n in 0) rep "ctx $a hook row absent" ;; 1) rep "ctx $a hook row found" ;; *) rep "ctx $a hook row more-than-one" ;; esac
      if [ "$pend" = 0 ]; then rep "ctx $a delivery row gone"; else rep "ctx $a delivery row still-there"; fi
      if [ "$n" = 1 ]; then
        kctx_body "$a"
        # The judge answers in words through the one reader (258-K6): a judge that gave no word is not-judged.
        kctx_run "exact1-$a" exact_word "${ROWS[0]}" "$KCTX_BODY" "$KCTX_SEG1" picker
        kctx_run "exact2-$a" exact_word "${ROWS[0]}" "$KCTX_BODY" "$KCTX_SEG2" picker
        case "$(kctx_val "exact1-$a" 'exact|not-exact')/$(kctx_val "exact2-$a" 'exact|not-exact')" in exact/exact) body=exact ;; *unreadable*|*absent*) body=not-judged ;; *) body=changed ;; esac
        kctx_run "lead-$a" lead_field "${ROWS[0]}"; field=$(kctx_val "lead-$a" 'present|absent')
        rep "ctx $a body $body"
        rep "ctx $a product field at the prompt start $field"
      fi
      [ "$n" = 0 ] && rep "ctx $a no-echo: whether the hook fired is not shown by this run"
    fi
    un=$(kctx_val "unconfirmed-$a" 'found|none|not-read'); case $un in found|none) ;; *) un=not-read ;; esac
    rep "ctx $a unconfirmed report $un"
  fi
  # THE VERDICT (258-K3 (D), K4, K5): the first that applies, never replaced.
  local sp rd pst po
  sp=$(kctx_status "spawn-$a"); rd=$(kctx_status "ready-$a"); pst=$(kctx_status "ps-$a"); po=$(kctx_status "post-$a")
  if [ "$sp" != ok ] && [ "$sp" != failed ]; then verdict=not-measured:not-run
  elif [ "$sp" = failed ] || [ "$rd" = failed ]; then verdict=not-measured:did-not-start
  # Not the one asked ONLY when both readings agree on the same wrong word; any disagreement is not a reading (258-K4 (1)).
  elif [ "$pst" != ok ] && [ "$eo" = "$el" ] && [ "$eo" != "$want" ] && [[ $eo =~ ^(v2|v3|none)$ ]]; then verdict=not-measured:the-engine-was-not-the-one-asked
  elif [ "$pst" != ok ]; then verdict=not-measured:the-engine-could-not-be-read
  elif [ "$po" != ok ]; then verdict=not-measured:the-line-was-not-sent
  # The binary's version is read after the turn, so it decides only once a line was sent.
  elif [[ ! $v =~ ^[0-9] ]]; then verdict=not-measured:the-engine-could-not-be-read
  elif [ $store != read ]; then verdict=not-measured:the-store-could-not-be-read
  elif [ "$n" = 0 ]; then verdict=not-measured:no-echo
  elif [ "$n" != 1 ]; then verdict=not-measured:more-than-one-row
  elif [ $body = not-judged ]; then verdict=not-measured:the-body-was-not-judged
  elif [ "$un" = not-read ]; then verdict=not-measured:the-room-could-not-be-read
  elif [ $body = changed ]; then verdict=measured-changed
  elif [ "$un" = found ]; then verdict=measured-reported-unconfirmed
  elif [ "$pend" = 0 ]; then verdict=measured-unchanged
  else verdict=not-measured:the-turn-did-not-settle
  fi
  rep "ctx $a $verdict"
}

# THE CHILD's body for kiro-ctx (kiro-v3.sh runs it in place of kv3_main). Its status says whether a step failed.
kctx_main() {
kctx_stamp=$(date '+%Y-%m-%d %H:%M')
mkdir -p "$out/r"
step start-gateway - - 0 -- start_gateway
step backends-set - - 0 -- kv3_set_key
step versions-before - - 0 -- kctx_version_first
# THE STEP LIST (the export's grammar takes its step names from it). kc3: the rig's door is v3.
step spawn-kc3 kc3 - 0 -- kctx_spawn kc3
step ready-kc3 kc3 - 0 -- kctx_ready kc3
step ps-kc3 kc3 - 0 -- kctx_ps kc3 v3
step post-kc3 kc3 - 0 -- kctx_post kc3
step wait-kc3 - - 0 -- kctx_wait kc3
step room-kc3 - - 0 -- kctx_room kc3
step versions-after-kc3 - - 0 -- kctx_version after-kc3
# kc2: the door to v2 for its spawn (#226's door).
step door-v2 - - 0 -- kv3_door v3 v2
step spawn-kc2 kc2 - 0 -- kctx_spawn kc2
step ready-kc2 kc2 - 0 -- kctx_ready kc2
step ps-kc2 kc2 - 0 -- kctx_ps kc2 v2
step post-kc2 kc2 - 0 -- kctx_post kc2
step wait-kc2 - - 0 -- kctx_wait kc2
step room-kc2 - - 0 -- kctx_room kc2
step versions-after-kc2 - - 0 -- kctx_version after-kc2
# Pure reads, after the steps, whatever happened: the raw files for the tripwire, then the FACTS.
# The raw dump for the tripwire is read by no fact, but its failure fails the run: the count would miss its bytes.
kv3_raw; [ "$kv3_raw_st" = 0 ] || { kv3_failed="the raw staging"; rep "raw staging FAILED"; }
rep "kiro-cli binary version before $(kctx_ver before)"
kctx_facts kc3 v3
kctx_facts kc2 v2
[ -z "$kv3_failed" ]
}
