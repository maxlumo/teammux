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
    ctl="LE279-CTRL-$b reply with the single word ok"
    tmm send --project live "@$w $ctl" >/dev/null
    r=0; await 120 "$w's control line settled" store settled "$w" || r=$?
    if [ $r != 0 ]; then
      if [ $r = 2 ]; then not_measured "$b" "the store could not be read"; else not_measured "$b" "$(tmux capture-pane -p -t "$(gpane "$w")" 2>/dev/null | pane_class)"; fi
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
      tmm send --project live "@$w $(cat "/work/le/$marker.sent")" >/dev/null
      # Neither at the deadline: the product has said nothing about the row, so nothing is known of the hook (279-4 (a)).
      r=0; await 400 "$w's $len $shape line settled or reported" store done_or_said "$w" "$marker" || r=$?
      if [ $r != 0 ]; then not_measured "$b" "$(gone $r store no-outcome) after its $len $shape line"; break; fi
      # The pace after a cell decides what the NEXT cell is typed into (279-3 (11)): a CLI still busy ends its backend.
      r=0; pace "$w" || r=$?
      if [ $r != 0 ]; then not_measured "$b" "$(gone $r room not-idle) after its $len $shape line"; break; fi
      tapped || { not_measured "$b" "no-tap after its $len $shape line"; break; }
      # Both facts after the final pace, the TAP FIRST (a copy), then the product's outcome for the row (279-5 (b)): a
      # prompt that lands between the two reads can only make the cell not measured or a FAIL, never a pass.
      # The copy fails closed (285-2 (1)): it holds exactly the tap's payloads, or the cell is not measured.
      snap="/work/le/$marker.tap"
      [ "$(node /work/le/long-echo.mjs snapshot "$tap" "$snap")" = ok ] || { not_measured "$b" "snapshot in its $len $shape line"; continue; }
      # Each printed fact rests on its own read, made anew here (285-4 (3)); a failed one: the cell is not measured.
      fact line_settled "$w" "$marker" || { not_measured "$b" "the store could not be read in its $len $shape line"; continue; }; got=$FACT
      fact reported_as "$w" unconfirmed "$marker" || { not_measured "$b" "the store could not be read in its $len $shape line"; continue; }; rep=$FACT
      fact reported_as "$w" undelivered "$marker" || { not_measured "$b" "the store could not be read in its $len $shape line"; continue; }; und=$FACT
      outcome=none; [ $rep = yes ] || [ $und = yes ] && outcome=reported
      [ $got = yes ] && { [ $outcome = reported ] && outcome=both || outcome=settled; }
      v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.line" "$marker" "$tag" "$outcome" "$cfg/state.db" "$w" "$since" "$b") || { not_measured "$b" "the comparator failed in its $len $shape line"; continue; }
      case "$v" in not-measured\ *) not_measured "$b" "${v#not-measured } in its $len $shape line"; continue ;; esac
      echo "cell $b $v" >> "$cells"
      say "$b $len $shape: body $real characters: $v; settled $got; unconfirmed report $rep; undelivered $und"
    done
    tmm agent remove "$w" --project live >/dev/null || true
  done
  ok "not measured (listed): kiro (its real CLI needs the owner's key, ask 39382), kimi and grok (not installed); under C a cut there, if one exists, is reported unconfirmed for a line that partly arrived"
  ok "not measured (said): a line pasted while a CLI starts, in a picker, or busy; every verdict above is for an idle, ready CLI"
  rc=0; result=$(node /work/le/long-echo.mjs end "$cells") || rc=1
  echo "live-check: long-echo: $result"
  exit $rc
