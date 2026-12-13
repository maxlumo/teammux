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
    r=0; await 120 "$w ready" room agent_ready "$w" || r=$?
    if [ $r != 0 ]; then not_measured "$b" "$(gone $r room not-ready)"; tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    control_line "$b" "$w"
    if [ "$CTRL" != reached ]; then tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    # The pane read, printed after the control line (ruling 281-5): pi and omp only; it decides nothing.
    pane_note "$w" "$b" "after its control line"
    picker=no; case $b in codex|omp|pi) picker=yes ;; esac
    # The cells: 8192 for the one-line shape only (ruling 279-3 (6)), then 1500, 16384 and 65536 in both shapes.
    for cell in "1500 one" "1500 many" "8192 one" "16384 one" "16384 many" "65536 one" "65536 many"; do
      product_cell "$b" "$w" "${cell% *}" "${cell#* }" "$picker"
      [ "$CELL" = next ] || break
    done
    tmm agent remove "$w" --project live >/dev/null || true
  done
  ok "not measured (listed): kiro (its real CLI needs the owner's key, ask 39382), kimi and grok (not installed); under C a cut there, if one exists, is reported unconfirmed for a line that partly arrived"
  ok "not measured (said): a line pasted while a CLI starts, in a picker, or busy; every verdict above is for an idle, ready CLI"
  rc=0; result=$(node /work/le/long-echo.mjs end "$cells") || rc=1
  echo "live-check: long-echo: $result"
  exit $rc
