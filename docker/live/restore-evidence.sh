  own_tmux
  pi_user
  omp_user
  say() { echo "live-check: restore-evidence: $*"; }
  inbox="$cfg/agent-notifications/inbox"
  # Every pane of this check is found by the ONE lookup (agent-idle.sh's gpane, board #292) on this check's own socket,
  # "$S", and its id is used only through T or tmux -S "${S:?}" on that socket. An id names a pane only while its
  # server lives: after a restart, a relaunch or an ended window it is looked up again, never reused.
  wait_idle() { state_wait "$1" idle "${2:-180}" 2; }
  answered() { local end=$((SECONDS + 240)); until tmm log --project live --limit 60 | grep -q "] $1: $2" || [ $SECONDS -ge $end ]; do sleep 2; done; tmm log --project live --limit 60 | grep -q "] $1: $2"; }
  slot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT agent_session_id AS id FROM slots WHERE window_name=?").get(process.argv[2])?.id ?? "")' "$cfg/state.db" "$1"; }
  # Board #280 (ruling 280-1 (1)): the slot's id is read on FACTS, never after a fixed pause. Before a restart: the slot
  # holds an id at all (omp records its id after its first turn's answer reaches the room, measured: without this wait
  # its restart wrote '--continue'). After it: the slot holds the very id the launch line resumes.
  slot_holds() { local end=$((SECONDS + 180)); until [ -n "$(slot "$1")" ] || [ $SECONDS -ge $end ]; do sleep 2; done; [ -n "$(slot "$1")" ]; }
  # THE RESUME JUDGE (rulings 280-1 (2), 280-3 (1), note 26): one function over ONE argument list, the CLI's own. A
  # resume means what the PRODUCT means, per backend: the flag its file writes (omp and claude --resume, pi --session-id,
  # each exact_line) followed by the id; for codex the product's codex::argv_resumes: the pair 'resume', id, adjacent,
  # anywhere. A continue flag is the file's own (--continue; codex resume --last). Closed words: 'continue' (with or
  # without a resume), 'resume of the recorded id' (the operand equal WHOLE to $2), 'resume of another id', and, for
  # the flag forms, 'two resume flags' and 'a resume flag with no id'; 'none'. NAMED LIMIT shared with the product:
  # codex's bare word resume as another option's operand is read as codex's subcommand, as argv_resumes reads it.
  args_form() {
    local b=$1 id=$2 i flags=0 cont=0 op="" t f; shift 2
    local -a a=("$@")
    case "$b" in omp|claude) f=--resume ;; pi) f=--session-id ;; codex) f=resume ;; esac
    for t in "${a[@]}"; do [ "$t" = --continue ] || { [ "$b" = codex ] && [ "$t" = --last ]; } && cont=1; done
    [ "$cont" = 1 ] && { echo "continue"; return; }
    if [ "$b" = codex ]; then
      local other=0
      for ((i = 0; i + 1 < ${#a[@]}; i++)); do
        [ "${a[i]}" = resume ] || continue
        [ "${a[i + 1]}" = "$id" ] && { echo "resume of the recorded id"; return; }
        other=1
      done
      [ "$other" = 1 ] || { [ ${#a[@]} -gt 0 ] && [ "${a[${#a[@]} - 1]}" = resume ]; } && { echo "resume of another id"; return; }
      echo "none"; return
    fi
    for ((i = 0; i < ${#a[@]}; i++)); do
      [ "${a[i]}" = "$f" ] || continue
      flags=$((flags + 1)); op=""
      if ((i + 1 < ${#a[@]})) && [[ ${a[i + 1]} != -* ]]; then op=${a[i + 1]}; fi
    done
    if [ "$flags" -ge 2 ]; then echo "two resume flags"
    elif [ "$flags" = 0 ]; then echo "none"
    elif [ -z "$op" ]; then echo "a resume flag with no id"
    elif [ "$op" = "$id" ]; then echo "resume of the recorded id"
    else echo "resume of another id"; fi
  }
  # The CLI's own ARGUMENT LIST, NUL-separated (280-3 (1); the reviewer's note 25 (2), (3); notes 26, 31). From a PROCESS,
  # its argv as the kernel split it, WHICH PROCESS COUNTS said per backend: codex by the product's own program test
  # (codex.rs argv_resumes: the program named codex, or node with codex.js second); omp by the version read's test (the
  # script it runs lies under the @oh-my-pi/pi-coding-agent package); claude, its program named claude (READ inertly on
  # #280: a real claude in the image, no network, no credential, SHOWS its arguments, 'claude --append-system-prompt
  # zz-probe'). Not the CLI: exit 1. pi's process title overwrites its argv, so pi is not judged from its arguments
  # (ruling 280-4 (1) as replaced).
  args_after() { # $1 backend, $2 'process' (argv on stdin, NUL-separated)
    python3 -c '
import os, sys
b, src = sys.argv[1], sys.argv[2]
names = {b, b + ".js"}
if src == "process":
    a = sys.stdin.buffer.read().decode("utf-8", "surrogateescape").split("\0")
    base = [os.path.basename(t) for t in a[:2]] + ["", ""]
    def under(path, pkg):
        d = os.path.dirname(os.path.realpath(path))
        while d not in ("/", ""):
            try:
                import json
                if json.load(open(os.path.join(d, "package.json"))).get("name") == pkg: return True
            except (OSError, ValueError): pass
            d = os.path.dirname(d)
        return False
    if b == "codex" and base[0] == "codex": out = a[1:]
    elif b == "codex" and base[0] == "node" and base[1] == "codex.js": out = a[2:]
    elif b == "claude" and base[0] == "claude": out = a[1:]
    elif b == "omp" and len(a) > 1 and under(a[1], "@oh-my-pi/pi-coding-agent"): out = a[2:]
    else: sys.exit(1)
else:
    sys.exit(1)
sys.stdout.buffer.write("\0".join(out).encode("utf-8", "surrogateescape"))' "$@"
  }
  # args_after's list into the array ARGS (bash variables cannot hold a NUL, so the list goes through a file); its exit.
  args_into() {
    local f rc; f=$(mktemp); args_after "$@" > "$f"; rc=$?
    ARGS=(); [ $rc = 0 ] && mapfile -d '' ARGS < "$f"; rm -f "$f"; return $rc
  }
  # pi is NOT judged from its arguments (ruling 280-4 (1) as replaced, note 57): its process title hides them, and a
  # judge of its launch LINE read shell text in a decoded form three ways wrong. pi's resume is established by its
  # own two SessionStart verdicts below, TOGETHER (note 61): relaunched on the recorded id its SessionStart names that
  # id; relaunched on an id its home does not hold it names ANOTHER. Neither alone: a pi with a continue flag also
  # names the recorded id when that conversation is its newest, and the unknown-id relaunch is what excludes it.
  # THE CHECK'S OWN SUBSTITUTION (280-4 (1b), notes 59, 61), for every backend: the frozen id's WHOLE-WORD occurrences
  # in the launch script (bounded by the text's start or end or a character that cannot be part of an id, one rule for
  # the count and the replacement) must number EXACTLY ONE (measured on #280: every backend's real launch script, in
  # both cells, held it once), and that one occurrence, and only it, is replaced by the new id; zero or more: exit 1.
  # Prints the count.
  subst_id() { # $1 script, $2 the frozen id, $3 the new id, $4 the output file
    python3 -c '
import re, sys
src, rid, new, out = sys.argv[1:5]
text = open(src).read()
word = re.compile(r"(?<![A-Za-z0-9._-])" + re.escape(rid) + r"(?![A-Za-z0-9._-])")
n = len(word.findall(text)) if rid else 0
print(n)
if n != 1: sys.exit(1)
open(out, "w").write(word.sub(lambda m: new, text))' "$@"
  }

  # The judge's word for backend $2 in window $1 against the frozen id $3, with its source: from the launch line (pi), or
  # from EVERY process of the pane's foreground group that is the CLI, each judged alone; they must agree (codex runs a
  # node wrapper and its native program, each with the same arguments), and none found is its own word.
  judge() {
    local n=$1 b=$2 id=$3 p ppid tp q rc words="" w
    if [ "$b" = pi ]; then echo "not judged from its arguments: the process hides them"; return; fi
    p=$(gpane "$n" "$S") || { echo "from the process: $(pane_said $?)"; return; }; ppid=$(T display-message -p -t "$p" '#{pane_pid}' 2>/dev/null) && [[ $ppid =~ ^[1-9][0-9]*$ ]] || { echo "from the process: its pane's pid could not be read"; return; }; tp=$(ps -o tpgid= -p "$ppid" | tr -d ' ')
    for q in $(ps -axo pid=,pgid= | awk -v g="$tp" '$2==g{print $1}'); do
      args_into "$b" process < <(head -c -1 "/proc/$q/cmdline" 2>/dev/null) || continue
      w=$(args_form "$b" "$id" "${ARGS[@]}")
      [ -z "$words" ] && words=$w || { [ "$words" = "$w" ] || words="its processes disagree"; }
    done
    echo "from the process: ${words:-the arguments could not be read}"
  }
  # Its self-test, first, GENERATED over argument lists (280-3 (1)): every backend's resume forms x the operand (the id,
  # another, one that begins like it, one it begins like, none) x continue (without, each of its forms) x the number of
  # resume flags (0, 1, 2) x an unrelated word 'resume' as another option's operand (absent, present); the expected word
  # made by construction from the cell's own parts. Each class is counted and none is zero; then lines through the
  # text source's own generated table, and argv lists through the per-backend program test. LIMIT, named and shared
  # with the product's codex::argv_resumes: codex's bare word resume as another option's operand reads as its
  # subcommand, so a stray one followed by the real pair is a resume of the recorded id, as the product reads it.
  form_selftest() {
    local bad=0 total=0 b rf cf op k u got want id=ab-1 w; local -A seen=()
    local -A RF=([omp]=--resume [claude]=--resume [codex]=resume [pi]=--session-id)
    local -A CF=([omp]=--continue [claude]=--continue [codex]=--last [pi]=--continue)
    for b in omp claude codex pi; do rf=${RF[$b]}; for op in ab-1 ab-2 ab-12 ab- NONE; do
      for cf in NONE "${CF[$b]}"; do for k in 0 1 2; do for u in 0 1; do
        local -a a=(-x)
        [ "$u" = 1 ] && a+=(--append resume)
        [ "$k" -ge 1 ] && { a+=("$rf"); [ "$op" != NONE ] && a+=("$op"); }
        [ "$k" = 2 ] && a+=("$rf" "$id")
        [ "$cf" != NONE ] && a+=("$cf")
        a+=(--tail)
        # The expected word, from the cell's parts.
        if [ "$cf" != NONE ]; then want="continue"
        elif [ "$b" = codex ]; then
          if { [ "$k" -ge 1 ] && [ "$op" = "$id" ]; } || [ "$k" = 2 ]; then want="resume of the recorded id"
          elif [ "$k" -ge 1 ] || [ "$u" = 1 ]; then want="resume of another id"
          else want="none"; fi
        elif [ "$k" = 2 ]; then want="two resume flags"
        elif [ "$k" = 0 ]; then want="none"
        elif [ "$op" = NONE ]; then want="a resume flag with no id"
        elif [ "$op" = "$id" ]; then want="resume of the recorded id"
        else want="resume of another id"; fi
        got=$(args_form "$b" "$id" "${a[@]}")
        total=$((total + 1)); seen[$want]=$(( ${seen[$want]:-0} + 1 ))
        [ "$got" = "$want" ] || { say "FAIL: judge self-test: $b ${a[*]} judged '$got', not '$want'"; bad=1; }
      done; done; done
    done; done
    for w in "continue" "two resume flags" "none" "a resume flag with no id" "resume of the recorded id" "resume of another id"; do
      [ "${seen[$w]:-0}" -gt 0 ] || { say "FAIL: judge self-test: no cell for '$w'"; bad=1; }
    done
    [ "$total" = 240 ] || { say "FAIL: judge self-test: $total cells, not 240"; bad=1; }
    # The check's own substitution (280-4 (1b)): inert cells, each over a made script.
    local sf sd2 c line2 cnt
    sf=$(mktemp); sd2=$(mktemp)
    while IFS='|' read -r line2 want; do
      printf '# x\n%s\n' "$line2" > "$sf"
      if cnt=$(subst_id "$sf" "$id" new-9 "$sd2"); then got="$cnt: $(sed -n 2p "$sd2")"; else got="${cnt:-0}: none"; fi
      [ "$got" = "$want" ] || { say "FAIL: substitution self-test: '$line2' gave '$got', not '$want'"; bad=1; }
    done <<'SUBST'
command pi --session-id ab-1 --x ab-12|1: command pi --session-id new-9 --x ab-12
command pi --x ab-12|0: none
command pi --session-id xab-1|0: none
command pi --session-id ab-1.x|0: none
command pi --session-id ab-1 --log ab-1|2: none
command codex resume 'ab-1' -c a=b|1: command codex resume 'new-9' -c a=b
SUBST
    rm -f "$sf" "$sd2"
    # And the PROCESS source, its per-backend program test (note 31), over argv lists split at '|'; OMPCLI is a script
    # under an inert package of omp's name, made here, so the cases need no installed omp.
    local pkg; pkg=$(mktemp -d); mkdir -p "$pkg/dist"; echo '{"name": "@oh-my-pi/pi-coding-agent"}' > "$pkg/package.json"; : > "$pkg/dist/cli.js"
    while IFS='|' read -r b want rest; do
      rest=${rest//OMPCLI/$pkg/dist/cli.js}
      if args_into "$b" process < <(printf '%s' "$rest" | tr '|' '\0'); then got=$(args_form "$b" "$id" "${ARGS[@]}"); else got="not the CLI"; fi
      [ "$got" = "$want" ] || { say "FAIL: judge self-test: $b argv '$rest' judged '$got', not '$want'"; bad=1; }
    done <<'ARGV'
codex|resume of the recorded id|/x/vendor/bin/codex|resume|ab-1|--no-daemon
codex|resume of the recorded id|node|/x/bin/codex.js|resume|ab-1
codex|not the CLI|node|/x/bin/other.js|resume|ab-1
codex|continue|/x/codex|resume|--last
claude|resume of the recorded id|claude|--append-system-prompt|x|--resume|ab-1
claude|not the CLI|/usr/bin/env|claude|--resume|ab-1
omp|resume of the recorded id|bun|OMPCLI|--resume|ab-1
omp|not the CLI|bun|/nonexistent/omp|--resume|ab-1
ARGV
    rm -rf "$pkg"
    return $bad
  }
  # The pane is back at its shell (280-3 (5)): the pane's own shell IS the foreground process group of its terminal,
  # the fact the product reads for 'takes typed text'; 'no omp found' is not that fact.
  # TWO facts (ruling 280-3 (R5) as amended, note 30): (i) the pane's own process is STILL the pane's shell, by its
  # executable (the image's one shell, tmux's default-shell resolved; never a name a program can set), and (ii) its
  # terminal's foreground group is that process's own group.
  # A pane that no longer exists is its own word, 'the pane is gone', never a pass (note 33); a pane the lookup could
  # not identify otherwise is gpane's word (board #292).
  shell_state() {
    local p ppid r; p=$(gpane "$1" "$S") || { r=$?; if [ "$r" = 1 ]; then echo "the pane is gone"; else pane_said "$r"; fi; return; }
    # The pid first, its status read and held to digits (board #292 B2b: a read that printed a pid and ended non-zero
    # said 'the shell'); a pid that was read and has no process is a pane that is gone.
    ppid=$(T display-message -p -t "$p" '#{pane_pid}' 2>/dev/null) && [[ $ppid =~ ^[1-9][0-9]*$ ]] || { echo "its pane's pid could not be read"; return; }
    [ -e "/proc/$ppid" ] || { echo "the pane is gone"; return; }
    # Both paths READ, non-empty and absolute, before they are compared (280-4 (2); the reviewer's note 52 (b)).
    # Each read's own status is taken (board #292 B2b round 1: the option read printed a path and ended 73, and the
    # shell was still named); a read that failed is the same word as one that answered nothing.
    local exe sh dsh; exe=$(readlink "/proc/$ppid/exe" 2>/dev/null) || exe=""
    dsh=$(T show -gv default-shell 2>/dev/null) && sh=$(readlink -f "$dsh" 2>/dev/null) || sh=""
    [[ $exe == /* ]] && [[ $sh == /* ]] || { echo "the shell could not be read"; return; }
    [ "$exe" = "$sh" ] || { echo "the pane's process is not its shell"; return; }
    # Nothing is compared that was not read (280-4 (2)): both numbers, non-empty and numeric, first.
    local fg own; fg=$(ps -o tpgid= -p "$ppid" 2>/dev/null | tr -d ' '); own=$(ps -o pgid= -p "$ppid" 2>/dev/null | tr -d ' ')
    [[ $fg =~ ^[0-9]+$ ]] && [[ $own =~ ^[0-9]+$ ]] || { echo "the foreground could not be read"; return; }
    [ "$fg" = "$own" ] || { echo "another program holds the foreground"; return; }
    echo "the shell"
  }
  # Its inert controls, on REAL private panes of this check's own server: the shell at its prompt passes; another
  # program in the foreground fails by (ii); the shell replaced by 'exec' of another program fails by (i); a pane closed
  # before the verdict is gone.
  shell_selftest() {
    local bad=0 w got want p r
    local fg ex gone
    for w in st-prompt st-fg st-exec st-gone; do T new-window -d -t '=live:' -n "$w"; done
    fg=$(gpane st-fg "$S") || { say "FAIL: shell self-test: st-fg: $(pane_said $?)"; return 1; }
    ex=$(gpane st-exec "$S") || { say "FAIL: shell self-test: st-exec: $(pane_said $?)"; return 1; }
    gone=$(gpane st-gone "$S") || { say "FAIL: shell self-test: st-gone: $(pane_said $?)"; return 1; }
    T send-keys -t "$fg" 'sleep 300' Enter; T send-keys -t "$ex" 'exec sleep 300' Enter
    tmux -S "${S:?}" kill-window -t "$gone" || { say "FAIL: shell self-test: st-gone was found and could not be ended"; return 1; }
    local end=$((SECONDS + 20))
    # The wait ends on the words the rows below expect, never on 'not the shell' (a pid not read is not the shell either).
    until [ "$(shell_state st-fg)" = "another program holds the foreground" ] && [ "$(shell_state st-exec)" = "the pane's process is not its shell" ] || [ $SECONDS -ge $end ]; do sleep 0.5; done
    while IFS='|' read -r w want; do
      got=$(shell_state "$w"); [ "$got" = "$want" ] || { say "FAIL: shell self-test: $w is '$got', not '$want'"; bad=1; }
    done <<'CTL'
st-prompt|the shell
st-fg|another program holds the foreground
st-exec|the pane's process is not its shell
st-gone|the pane is gone
CTL
    # And a read that returns nothing: ps answering nothing for the prompt pane's process.
    got=$(ps() { :; }; shell_state st-prompt); [ "$got" = "the foreground could not be read" ] || { say "FAIL: shell self-test: an unread foreground is '$got'"; bad=1; }
    for w in st-prompt st-fg st-exec; do
      if p=$(gpane "$w" "$S"); then
        tmux -S "${S:?}" kill-window -t "$p" || { say "FAIL: shell self-test: $w was found and could not be ended"; bad=1; }
      elif r=$?; [ "$r" != 1 ]; then say "FAIL: shell self-test: $w not ended: $(pane_said "$r")"; bad=1; fi
    done
    return $bad
  }

  # The pane read, printed beside the image's pin, never a verdict (live-check.sh's pane_note, board #281): read in
  # this check's own socket.
  # A pane not identified, or a pid read that failed, gives the note an empty pid: its line then says the read was
  # not made (never an end of the check under set -e).
  pane_read() { local p pid=""; if p=$(gpane "$1" "$S"); then pid=$(T display-message -p -t "$p" '#{pane_pid}' 2>/dev/null) || pid=""; fi; pane_note "$1" "$2" "$3" "$pid"; }
  gw_stop() { pkill -x server || true; for _ in $(seq 1 50); do pgrep -x server >/dev/null || break; sleep 0.2; done; ! pgrep -x server >/dev/null; }
  gw_start() { server >>"$HOME/server.log" 2>&1 & for _ in $(seq 1 100); do tmm project list >/dev/null 2>&1 && return 0; sleep 0.2; done; return 1; }
  screen() { local p; p=$(gpane "$1" "$S") || { pane_said $?; return 0; }; T capture-pane -p -t "$p" 2>/dev/null | grep -v '^\s*$' | tail -"${2:-4}" | tr '\n' '|'; }
  # Every envelope in the inbox for this launch's pane, one line each: what it is, judged by nobody.
  envelopes() { node --no-warnings -e '
    const fs=require("fs"),path=require("path");const [dir,pane,rec,launch]=process.argv.slice(1);
    for (const f of fs.readdirSync(dir).filter(n=>n.endsWith(".json")).sort()) {
      let e; try { e=JSON.parse(fs.readFileSync(path.join(dir,f),"utf8")); } catch (x) { console.log(`live-check: restore-evidence:   ${f}: unreadable (${x.message})`); continue; }
      const p=e.payload||{}; const sid=p.session_id??p.sessionId??"";
      console.log(`live-check: restore-evidence:   ${f}: pane=${e.pane_id}${e.pane_id===pane?"(this)":"(other)"} backend=${e.backend} event=${p.hook_event_name??p.type??"?"} source=${p.source??"-"} session_id=${sid||"-"} ${sid? (sid===rec?"(= recorded)":"(NOT recorded)") : ""} launch=${e.launch===launch?"this":(e.launch?"other":"none")} keys=${Object.keys(p).join(",")}`);
    }' "$inbox" "$1" "$2" "$3"; }
  files() { find "/work/live/.tmm/agents/$1" -newer "$2" -type f \( -name '*.jsonl' -o -name '*.json' \) 2>/dev/null | grep -v -e '/hooks' -e 'launch' | sed "s|/work/live/.tmm/agents/$1/||" | head -8 | tr '\n' ' '; }
  # One relaunch of $n's launch script with the conversation id $2, under a fresh TMM_LAUNCH.
  relaunch() {
    local n=$1 id=$2 label=$3 H="/work/live/.tmm/agents/$1" L mark p end r
    L=$(cat /proc/sys/kernel/random/uuid); mark=$(mktemp); sleep 1
    local cnt; cnt=$(subst_id "$H/launch-$n.sh" "$rec" "$id" "$H/relaunch-$n.sh") || { fail "$B $label: the launch line does not hold the recorded id exactly once ($cnt)"; return; }
    say "$B $label: the launch line holds the recorded id once; it is replaced"
    # The old window is ended by its id; a lookup that could not decide leaves it and this relaunch does not start (a
    # second window of the name would follow).
    if p=$(gpane "$n" "$S"); then
      tmux -S "${S:?}" kill-window -t "$p" || { fail "$B $label: its old window was found and could not be ended"; return; }
    elif r=$?; [ "$r" != 1 ]; then fail "$B $label: its old window: $(pane_said "$r")"; return; fi
    rm -f "$inbox"/*.json
    T new-window -d -t '=live:' -n "$n" -c /work/live
    p=$(gpane "$n" "$S") || { fail "$B $label: its new window: $(pane_said $?)"; return; }
    # codex: wide enough that the title item shows whole, so the frame proves the thread is titled.
    if [ "$B" = codex ]; then T resize-window -t "$p" -x 220 -y 50; fi
    T send-keys -t "$p" "export TMM_LAUNCH=$L; . $H/relaunch-$n.sh" Enter
    # Every DISTINCT frame for 60 s (ruling 220-1 (2): codex's ready proof is read from them,
    # by the product's own rule, in a unit row over these frames).
    local last="" f t0=$SECONDS k=0
    end=$((SECONDS + 60)); while [ $SECONDS -lt $end ]; do
      f=$(T capture-pane -p -t "$p" 2>/dev/null || true)
      if [ "$f" != "$last" ] && [ "$B" != claude ] && [ "$B" != pi ]; then
        k=$((k + 1)); say "$B $label: frame $k at +$((SECONDS - t0)) s:"
        printf '%s\n' "$f" | sed 's/^/live-check: restore-evidence:   | /'
        last=$f
      fi
      sleep 0.5
    done
    say "$B $label: PATH version $($B --version 2>&1 | head -1); launch=$L pane=$p screen: $(screen "$n" 6)"
    # The verdict's screen: ONE capture of the bound id on this check's socket (board #292 B2b); not read, the verdicts
    # that read it say so (below), never decide on an empty or partial screen.
    local env shot shot_at; env=$(envelopes "$p" "$rec" "$L"); capture_at --socket "$S" "$p" -J && shot=$SCREEN || shot=""; shot_at=$SCREEN_AT
    say "$B $label: envelopes (gateway stopped, raw):"; [ -n "$env" ] && printf '%s\n' "$env"
    say "$B $label: files written since the relaunch: $(files "$n" "$mark")"
    rm -f "$mark"
    # The verdict (ruling 220-2): what the product's release evidence rests on, per backend.
    local mine; mine=$(printf '%s\n' "$env" | grep -c "pane=$p(this)" || true)
    if [ "$shot_at" != read ] && { [ "$B" = codex ] || [ "$B" = omp ]; }; then fail "$B $label: its verdict's screen: $shot_at"; return; fi
    case "$B:$4" in
      claude:rec) printf '%s\n' "$env" | grep -q "event=SessionStart source=resume session_id=$rec (= recorded) launch=this" && pass "claude resumed: SessionStart resume with the recorded id" || fail "claude resumed: no SessionStart resume naming $rec" ;;
      pi:rec) printf '%s\n' "$env" | grep -q "event=SessionStart source=[a-z]* session_id=$rec (= recorded) launch=this" && pass "pi resumed: SessionStart with the recorded id" || fail "pi resumed: no SessionStart naming $rec" ;;
      pi:unknown) printf '%s\n' "$env" | grep -q "event=SessionStart source=[a-z]* session_id=.* (NOT recorded) launch=this" && pass "pi on an unknown id: SessionStart with ANOTHER id (why the id is the evidence)" || fail "pi on an unknown id: no SessionStart with another id" ;;
      codex:rec) # Rulings 220-8 to 220-11: a process of the pane terminal's foreground group whose own
        # whole argv is codex with `resume <recorded id>`, the ready screen, on a TITLED thread.
        local ppid tp fgargs
        ppid=$(T display-message -p -t "$p" '#{pane_pid}' 2>/dev/null) && [[ $ppid =~ ^[1-9][0-9]*$ ]] || { fail "codex resumed: its pane's pid could not be read"; return; }
        tp=$(ps -o tpgid= -p "$ppid" | tr -d ' ')
        fgargs=$(ps -axo pid=,pgid= | awk -v g="$tp" '$2==g{print $1}' | while read -r q; do tr '\0' ' ' < "/proc/$q/cmdline" 2>/dev/null; echo; done)
        say "codex resumed: foreground group $tp: $(printf '%s' "$fgargs" | tr '\n' '|' | cut -c1-400)"
        foot=$(printf '%s\n' "$shot" | grep -v '^\s*$' | tail -2 | head -1)
        [[ $shot == *"Ask Codex to do anything"* ]] && [[ $foot == *"Live Titled 220"* ]] && printf '%s\n' "$fgargs" | grep -qE "(^|/)codex(\.js)? .*resume $rec( |$)" && pass "codex resumed on a titled thread: its foreground codex runs resume $rec, ready screen ($foot)" || fail "codex resumed: no foreground codex resuming $rec, no ready screen, or not titled: $foot" ;;
      codex:unknown) [ "$mine" = 0 ] && [[ $shot == *"No saved session found"* ]] && [[ $shot != *"Ask Codex to do anything"* ]] && pass "codex refuses an unknown id: the shell, never ready" || fail "codex did not refuse an unknown id" ;;
      # Board #280 (280-1 (3)): omp's OWN sentence naming the id passed (the shell's 'command not found' is not it), the
      # pane back at the shell (no omp in its foreground) and no envelope.
      omp:unknown) local st; st=$(shell_state "$n") # ONE sample, judged and quoted; each fact failed by its own name
        if [[ $shot != *"Session \"$id\" not found"* ]]; then fail "omp did not refuse an unknown id with its own sentence (the pane: $st)"
        elif [ "$mine" != 0 ]; then fail "omp refused an unknown id with its own sentence, and an envelope was written for this pane ($mine)"
        elif [ "$st" = "the shell" ]; then pass "omp refuses an unknown id: its own 'Session not found' naming it, the shell, no envelope"
        else fail "omp refused an unknown id with its own sentence; the pane is not shown back at its shell: $st"; fi ;;
      omp:rec) local j; j=$(judge "$n" omp "$rec")
        omp_resumed "$j" "$shot" && pass "omp resumed: its foreground omp's arguments resume the recorded id, no refusal" || fail "omp resumed: $j" ;;
    esac
  }
  # The id frozen before the restart: the slot read once more, and only a non-empty answer is an id (280-4 (2)).
  frozen() { local r; r=$(slot "$1"); [ -n "$r" ] || return 1; printf '%s\n' "$r"; }
  # omp resumed: its foreground omp's arguments resume the recorded id, on a screen that was read and holds no
  # refusal (280-4 (2) (d)).
  omp_resumed() { [ "$1" = "from the process: resume of the recorded id" ] && [ -n "$2" ] && [[ $2 != *"not found"* ]]; }
  # Inert controls for the three reads that must have been made (leader, after the round-2 run): the executable read
  # answering nothing, a frozen id that cannot be read, omp's 'no refusal' on a screen that was not read.
  reads_selftest() {
    local bad=0 got p
    T new-window -d -t '=live:' -n st-read
    got=$(readlink() { :; }; shell_state st-read); [ "$got" = "the shell could not be read" ] || { say "FAIL: reads self-test: an unread executable is '$got'"; bad=1; }
    if p=$(gpane st-read "$S"); then
      tmux -S "${S:?}" kill-window -t "$p" || { say "FAIL: reads self-test: st-read was found and could not be ended"; bad=1; }
    else say "FAIL: reads self-test: st-read: $(pane_said $?)"; bad=1; fi
    (slot() { :; }; frozen any) && { say "FAIL: reads self-test: an empty slot read was taken for an id"; bad=1; }
    (slot() { echo ab-1; }; [ "$(frozen any)" = ab-1 ]) || { say "FAIL: reads self-test: a read id was not frozen"; bad=1; }
    omp_resumed "from the process: resume of the recorded id" "" && { say "FAIL: reads self-test: an unread screen was taken for no refusal"; bad=1; }
    omp_resumed "from the process: resume of the recorded id" 'Session "ab-1" not found' && { say "FAIL: reads self-test: a refusal was taken for a resume"; bad=1; }
    omp_resumed "from the process: resume of the recorded id" "> omp ready" || { say "FAIL: reads self-test: a read screen with no refusal was not a resume"; bad=1; }
    return $bad
  }
  verdict=0; pass() { say "PASS: $*"; }; fail() { say "FAIL: $*"; verdict=1; }
  form_selftest || { say FAIL; exit 1; }
  shell_selftest || { say FAIL; exit 1; }
  reads_selftest || { say FAIL; exit 1; }
  say "gateway: $(tmm gateway status 2>&1 | grep -m1 build)"
  measure() { local cell=$1; shift; for B in "$@"; do
    n="${cell}${B:0:2}"
    if [ "$B" = claude ] && [ -z "${ANTHROPIC_API_KEY:-}${ANTHROPIC_AUTH_TOKEN:-}" ] && ! grep -q apiKeyHelper "$HOME/.claude/settings.json" 2>/dev/null; then say "claude: skipped: no claude credentials"; continue; fi
    case "$B" in pi) model="--model ust/claude-haiku-5-5 --effort low" ;; *) model="" ;; esac
    tmm registry save --name "$n" --backend "$B" $model --system "Live check agent. Answer in one short line." >/dev/null
    tmm spawn "$n" --project live >/dev/null
    wait_idle "$n" 180 || say "$B: after its spawn: $(state_said idle): $(screen "$n" 5)"
    tmm send --project live "@$n reply with the single word one-220" >/dev/null
    # The answer FENCES the restart (280-4 (3)): a fact of its own, read before the id; without it nothing is restarted.
    answered "$n" one-220 || { fail "$B: no answer before the restart"; continue; }
    say "$B: turn answered"
    if [ "$B" = codex ]; then
      # A TITLED thread (ruling 220-6, validator-2's /rename): its footer's title item then shows the title.
      p=$(gpane "$n" "$S") || { fail "codex: before /rename: $(pane_said $?)"; continue; }
      T resize-window -t "$p" -x 220 -y 50
      tmm send --project live "@$n /rename Live Titled 220" >/dev/null
      # The wait's last poll is the one capture its line quotes (ruling 292-6 (5)); a read that failed says so.
      t_end=$((SECONDS + 60)); until { capture_at --socket "$S" "$p" && grep -q 'Live Titled 220' <<<"$SCREEN"; } || [ $SECONDS -ge $t_end ]; do sleep 1; done
      # Only the poll that SAW the title announces it; otherwise the line says what the last poll read (advisory).
      if [ "$SCREEN_AT" = read ] && grep -q 'Live Titled 220' <<<"$SCREEN"; then say "codex: titled: $(printf '%s\n' "$SCREEN" | grep -v '^\s*$' | tail -2 | head -1)"
      elif [ "$SCREEN_AT" = read ]; then say "codex: the title was not seen on its screen in 60 s"
      else say "codex: the title was not seen: $SCREEN_AT"; fi
    fi
    pane_read "$n" "$B" "at its first launch"
    slot_holds "$n" || { fail "$B: the slot holds no id before the restart, nothing to resume"; continue; }
    # The id is FROZEN before the restart (280-3 (2)): after it the CLI must resume THAT id, and a slot whose id changed
    # across the restart is a FAIL by name whatever the CLI resumed.
    rec=$(frozen "$n") || { fail "$B: the frozen id could not be read"; continue; }
    tmm agent restart "$n" --project live >/dev/null
    wait_idle "$n" 180 || say "$B: after the restart: $(state_said idle): $(screen "$n" 5)"
    pane_read "$n" "$B" "after the restart"
    verdict_of=""; t_end=$((SECONDS + 60))
    until verdict_of=$(judge "$n" "$B" "$rec"); [ "$B" = pi ] || [ "$verdict_of" = "from the process: resume of the recorded id" ] || [ $SECONDS -ge $t_end ]; do sleep 2; done
    say "$B: the restarted CLI's arguments, $verdict_of"
    now=$(slot "$n"); [ "$now" = "$rec" ] || { fail "$B: the slot's id changed across the restart"; continue; }
    [ "$B" = pi ] || [ "$verdict_of" = "from the process: resume of the recorded id" ] || { fail "$B: not a resume of the recorded id ($verdict_of)"; continue; }
    gw_stop || say "the gateway did not stop"
    relaunch "$n" "$rec" "resume on the recorded id" rec
    relaunch "$n" "$(cat /proc/sys/kernel/random/uuid)" "resume on an id its home does not hold" unknown
    if p=$(gpane "$n" "$S"); then
      tmux -S "${S:?}" kill-window -t "$p" || say "$B: its window was found and could not be ended"
    elif r=$?; [ "$r" != 1 ]; then say "$B: its window not ended: $(pane_said "$r")"; fi
    gw_start || say "the gateway did not start"
  done; }
  measure r claude codex pi omp
  [ "$verdict" = 0 ] && echo "live-check: restore-evidence: PASS" || echo "live-check: restore-evidence: FAIL"
  exit "$verdict"
