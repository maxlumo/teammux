  # Board #279 (ruling 279-1, M1): does any real CLI hand its prompt hook a CUT of a long line, or a line in pieces?
  # The receipt's truncation side exists for such a cut; by source no hook cuts. What is measured is the text the
  # RECEIPT receives: each CLI's hook payload as the helper reads it, tapped in this container's own copy of the helper
  # (one line after its read, writing the payload to $tap; the gateway rewrites the helper at a spawn, so the tap is
  # put after each spawn and checked before and after each line: 'no-tap' is never a pass). The comparison runs here
  # (long-echo.mjs below); what leaves is ONE verdict per backend, length and shape, each figure its own token, and
  # the receipt on main in words: never the line, the hook's text or a pane. Every verdict is for an IDLE, READY CLI.
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: long-echo: skipped: ~/.codex/config.toml not staged"; exit 2; }
  pi_user
  omp_user
  rc=0
  . /usr/local/lib/teammux-live/long-echo-lib.sh
  case "$(node /work/le/long-echo.mjs self-test)" in
    "self-test ok") ok "self-test: every verdict word and the run's end come out of the comparator for their inert cases, with none of their text" ;;
    *) bad "the comparator's self-test"; exit 1 ;;
  esac
  cells=/work/le/cells; : > "$cells"
  n=0
  for b in codex claude pi omp dsh; do
    # This backend's turn: its counts start before anything that can end it.
    again_store=0; again_room=0
    echo "backend $b" >> "$cells"
    w=le$b; extra=""; [ $b = pi ] && extra="--model ust/claude-haiku-5-5 --effort low"
    tmm registry save --name "$w" --backend "$b" $extra --system "Live check agent. Answer in one short line." >/dev/null
    if ! tmm spawn "$w" --project live >/dev/null 2>&1; then not_measured "$b" did-not-start; continue; fi
    r=0; await 120 "$w ready" room ready "$w" || r=$?
    if [ $r != 0 ]; then not_measured "$b" "$(gone $r room not-ready)"; tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    put_tap || { not_measured "$b" no-tap; tmm agent remove "$w" --project live >/dev/null || true; continue; }
    rm -f "$tap"/*.json
    # The scope of the store's facts (ruling 285-17 (4)): the live project's session, read once a backend.
    session=$(live_session) || { not_measured "$b" "the live project's session could not be read"; tmm agent remove "$w" --project live >/dev/null || true; continue; }
    num point || { not_measured "$b" "the store could not be read before its control line"; tmm agent remove "$w" --project live >/dev/null || true; continue; }
    since=$NUM
    # The control line takes the cells' road (ruling 285-17 (1)): the message id from the post's own answer, then its
    # exact receipt; a report of it, or no outcome, is not 'reached'.
    printf 'LE279-CTRL-%s reply with the single word ok' "$b" > /work/le/ctl
    r=0; post "$w" /work/le/ctl || r=$?
    if [ $r != 0 ]; then not_measured "$b" "$(posted $r) for its control line"; tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    LAST=""; r=0; await 120 "$w's control line's receipt" store outcome_of "$w" "$since" "$MSG" "LE279-CTRL-$b" || r=$?
    if [ $r != 0 ] || [ "$LAST" != receipt ]; then
      if [ $r = 2 ]; then not_measured "$b" "the store could not be read"; elif [ $r = 0 ]; then not_measured "$b" "the control line was reported, with no receipt"; else not_measured "$b" "$(tmux capture-pane -p -t "$(gpane "$w")" 2>/dev/null | pane_class)"; fi
      tmm agent remove "$w" --project live >/dev/null || true; continue
    fi
    r=0; pace "$w" || r=$?
    if [ $r != 0 ]; then not_measured "$b" "$(gone $r room not-idle)"; tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    # The tap's count is a reader too: one it could not take is not 'reached'.
    r=0; num node /work/le/long-echo.mjs count "$tap" "LE279-CTRL-$b" "$b" || r=$?
    if [ $r != 0 ] || [ "$NUM" = 0 ]; then
      not_measured "$b" "$(gone $r tap no-tap)"; tmm agent remove "$w" --project live >/dev/null || true; continue
    fi
    verdict_line "$b" "measured, the control line reached the tap"
    # The pane read, printed after the control line (ruling 281-5): pi and omp only; it decides nothing.
    pane_note "$w" "$b" "after its control line"
    picker=no; case $b in codex|omp|pi) picker=yes ;; esac
    # The cells: 8192 for the one-line shape only (ruling 279-3 (6)), then 1500, 16384 and 65536 in both shapes.
    for cell in "1500 one" "1500 many" "8192 one" "16384 one" "16384 many" "65536 one" "65536 many"; do
      # This stage's counts start at the TOP of the cell, before anything that can end it (the reviewer's (i), 285-5).
      again_store=0; again_room=0
      len=${cell% *}; shape=${cell#* }; n=$((n + 1)); tag=$(printf '%02d' "$n")
      marker="LE279-$b-$len-$shape-t$tag"
      node /work/le/long-echo.mjs body "$marker" "$tag" "$len" "$shape" > "/work/le/$marker.sent"
      real=$(node -e 'process.stdout.write(String([...require("node:fs").readFileSync(process.argv[1], "utf8")].length))' "/work/le/$marker.sent") || { not_measured "$b" "the body could not be read in its $len $shape line"; continue; }
      # The body as the product types it: the address and the body, '@' as U+FF20 where it opens a picker.
      { printf '@%s ' "$w"; cat "/work/le/$marker.sent"; } > "/work/le/$marker.line"
      if [ $picker = yes ]; then sed -i 's/@/\xef\xbc\xa0/g' "/work/le/$marker.line"; fi
      tapped || { not_measured "$b" "no-tap before its $len $shape line"; break; }
      rm -f "$tap"/*.json
      # The witness reads the window's prompt rows written after this point (285-2 (3)).
      num point || { not_measured "$b" "the store could not be read before its $len $shape line"; continue; }
      since=$NUM
      r=0; post "$w" "/work/le/$marker.sent" || r=$?
      if [ $r != 0 ]; then not_measured "$b" "$(posted $r) for its $len $shape line"; break; fi
      # ONE wait, ending only on an OUTCOME of this message (ruling 285-17 (2)): its exact receipt or a report of it; a
      # pending row keeps it waiting and an absence never ends it. At its deadline the last read names what there was.
      LAST=""; r=0; await 400 "$w's $len $shape line's receipt or report" store outcome_of "$w" "$since" "$MSG" "$marker" || r=$?
      if [ $r != 0 ]; then
        case $r:$LAST in 2:*) r="the store could not be read" ;; *:pending) r="a pending row and no outcome" ;; *) r="no fact of the message in the store" ;; esac
        not_measured "$b" "$r after its $len $shape line"; break
      fi
      # The pace after a cell decides what the NEXT cell is typed into (279-3 (11)): a CLI still busy ends its backend.
      r=0; pace "$w" || r=$?
      if [ $r != 0 ]; then not_measured "$b" "$(gone $r room not-idle) after its $len $shape line"; break; fi
      tapped || { not_measured "$b" "no-tap after its $len $shape line"; break; }
      # Both after the final pace, the TAP FIRST (a copy), then the store's facts of the message in ONE read transaction
      # with the witness (ruling 285-17 (3)): a prompt that lands between them can only make the cell not measured or
      # a FAIL, never a pass. The copy fails closed (285-2 (1)): it holds exactly the tap's payloads, or not measured.
      snap="/work/le/$marker.tap"
      [ "$(node /work/le/long-echo.mjs snapshot "$tap" "$snap")" = ok ] || { not_measured "$b" "snapshot in its $len $shape line"; continue; }
      v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.line" "$marker" "$tag" "msg:$MSG" "$cfg/state.db" "$w" "$since" "$b" "$session") || { not_measured "$b" "the comparator failed in its $len $shape line"; continue; }
      case "$v" in not-measured\ *) not_measured "$b" "${v#not-measured } in its $len $shape line"; continue ;; esac
      echo "cell $b $v" >> "$cells"
      say "$b $len $shape: body $real characters: $v"
    done
    tmm agent remove "$w" --project live >/dev/null || true
  done
  ok "not measured (listed): kiro (its real CLI needs the owner's key, ask 39382), kimi and grok (not installed); under C a cut there, if one exists, is reported unconfirmed for a line that partly arrived"
  ok "not measured (said): a line pasted while a CLI starts, in a picker, or busy; every verdict above is for an idle, ready CLI"
  rc=0; result=$(node /work/le/long-echo.mjs end "$cells") || rc=1
  echo "live-check: long-echo: $result"
  exit $rc
