  # Board #285, step B (ruling 285-6 as amended, 285-9): the parts of the two measuring checks long-echo-ends and
  # long-echo-roads that long-echo.sh does not have. It is sourced AFTER long-echo-lib.sh (the readers, the comparator
  # and the print lines are that file's) and adds functions only; the checks' bodies come with their wiring.
  #
  # THE TOOL-TYPED MODE (ruling 285-6 (5), (6)): a line the TOOL types into the agent's pane through the product's own
  # RPCs over the rig's loopback WebSocket (as asks does): the paste by paste_text, or the same bytes by send_keys with
  # the literal flag in stretches of at most 16,000 bytes; then the product's 200 ms beat and one Enter by send_keys
  # (the named key). Only the split points, the beat and the Enter are the tool's. The line carries NO stamp: it is the
  # cell's own tagged filler, a person's prompt to the product, so the comparator's expected text is exactly the bytes
  # sent ('<marker>.tool'), the cell has no delivery row and no settled column, and its words are the one judge's and
  # 'its turn after the prompt: completed | failed | interrupted | not ended at the final read', read in the store. Its
  # witness rows are 'via: local' (measured by long_echo_store_tests). Never 'product delivery'.
  # The program that types: one connection, one closed answer line (typed paste | typed keys <N> | typed enter |
  # refused <step> of <steps> | one of the three places it STOPPED), never a text the product or the pane gave. Where
  # it stopped (ruling 285-15 (3) with its two precisions) follows from two things it keeps: the steps whose replies it
  # READ, and whether a request is OUTSTANDING (written on the open socket, its reply not yet read; 'written' is the
  # socket's send returning, a local observation, never the peer's receipt): 'unreachable before any request' (exit 2:
  # nothing was written, so no key can have been pressed), 'no reply to step S of T' (exit 3: S was written and not
  # acknowledged, S - 1 were), 'stopped after R of T steps, none outstanding' (exit 4: R >= 1 were acknowledged, the
  # rest never written), 'no recognised reply to step S of T' (exit 5: an answer came for S, in neither of the
  # product's two forms, ruling 285-16 (1)). T counts the road's requests, the beat not among them.
  cat > /work/le/type.mjs <<'JS'
import { readFileSync } from 'node:fs';
const [road, cfg, target, file, limitSecs] = process.argv.slice(2);
const STRETCH = 16000;
const BEAT_MS = 200;
// How long the program waits for the gateway in all: the caller's figure in seconds (tool_type passes type_secs), never
// the environment's.
const LIMIT_MS = Number(limitSecs) > 0 ? Number(limitSecs) * 1000 : 60000;
const say = (line, code) => { process.stdout.write(`${line}\n`); process.exit(code); };
const before = 'unreachable before any request';

/** The bytes cut in stretches of at most STRETCH bytes, never inside a character. */
const stretches = (buf) => {
  const out = [];
  for (let at = 0; at < buf.length;) {
    let end = Math.min(at + STRETCH, buf.length);
    while (end < buf.length && (buf[end] & 0xc0) === 0x80) end -= 1;
    out.push(buf.subarray(at, end).toString('utf8'));
    at = end;
  }
  return out;
};
// 'plan <file>': the number of stretches the keys road cuts the file into, by the SAME function it types with, and no
// connection (ruling 285-12 (3): the cell compares the typed answer with it, never with arithmetic of its own).
if (road === 'plan') {
  let bytes;
  try { bytes = readFileSync(process.argv[3]); } catch { say(before, 2); }
  say(String(stretches(bytes).length), 0);
}
let conf;
try { conf = readFileSync(`${cfg}/config.toml`, 'utf8'); } catch { say(before, 2); }
const port = /^port\s*=\s*(\d+)\s*$/mu.exec(conf)?.[1];
const token = /^token\s*=\s*"([^"\n]*)"\s*$/mu.exec(conf)?.[1];
if (!port || Number(port) < 1 || Number(port) > 65535 || token === undefined || !/^%\d+$/u.test(target ?? '')) say(before, 2);
const enter = ['send_keys', { target, keys: 'Enter' }];
let steps; let done;
if (road === 'enter') { steps = [enter]; done = 'typed enter'; } else {
  let bytes;
  try { bytes = readFileSync(file); } catch { say(before, 2); }
  if (road === 'paste') { steps = [['paste_text', { target, text: bytes.toString('utf8') }], 'beat', enter]; done = 'typed paste'; } else if (road === 'keys') {
    const parts = stretches(bytes);
    steps = [...parts.map((keys) => ['send_keys', { target, keys, literal: true }]), 'beat', enter];
    done = `typed keys ${parts.length}`;
  } else say(before, 2);
}
const calls = steps.filter((s) => s !== 'beat').length;
// read: the steps whose replies were read; outstanding: the step whose request is written and not yet answered (0 none).
let read = 0; let outstanding = 0;
/** Where the program stopped, from the two facts alone. */
const stopped = () => {
  if (outstanding > 0) say(`no reply to step ${outstanding} of ${calls}`, 3);
  if (read === 0) say(before, 2);
  say(`stopped after ${read} of ${calls} steps, none outstanding`, 4);
};
// Every way the program can end before a request is ONE line (ruling 285-16 (1)): a port the constructor refuses too.
let ws;
try { ws = new WebSocket(`ws://127.0.0.1:${port}/`); } catch { say(before, 2); }
setTimeout(stopped, LIMIT_MS);
let authed = false; let at = 0;
const next = () => {
  if (at === steps.length) { ws.close(); say(done, 0); }
  const s = steps[at++];
  if (s === 'beat') { setTimeout(next, BEAT_MS); return; }
  if (ws.readyState !== WebSocket.OPEN) stopped();
  ws.send(JSON.stringify({ id: read + 1, method: s[0], params: s[1] }));
  outstanding = read + 1;
};
ws.onerror = stopped;
ws.onclose = stopped;
// A reply is RECOGNISED only in the product's own two forms (rpc.rs's Response: the handlers answer { ok: true }, or an
// error by ErrorInfo): for the outstanding step, its id with result { ok: true } and no error (acknowledged), or its id
// with error { code: <integer>, message: <string> } and no result (a refusal). A push (id null with a method) is not a
// reply. EVERY OTHER frame while a step is outstanding (another shape, an empty result, null, a non-object, unparseable,
// another id) leaves the step outstanding and its outcome unknown: 'no recognised reply to step S of T' (exit 5).
const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
const unrecognised = () => { if (outstanding > 0) say(`no recognised reply to step ${outstanding} of ${calls}`, 5); stopped(); };
ws.onmessage = (e) => {
  let m;
  try { m = JSON.parse(e.data); } catch { unrecognised(); }
  if (!isObject(m)) unrecognised();
  if (!authed && m.id === undefined) { ws.send(JSON.stringify({ id: 0, method: 'auth', params: { token } })); return; }
  if (!authed) { if (m.id === 0 && m.result?.authenticated === true) { authed = true; next(); return; } stopped(); }
  if (m.id === null && typeof m.method === 'string') return;
  if (outstanding === 0) return;
  if (m.id !== outstanding) unrecognised();
  const ok = isObject(m.result) && m.result.ok === true && !Object.hasOwn(m, 'error');
  const refused = isObject(m.error) && Number.isInteger(m.error.code) && typeof m.error.message === 'string' && !Object.hasOwn(m, 'result');
  if (refused) say(`refused ${outstanding} of ${calls}`, 1);
  if (!ok) unrecognised();
  read = outstanding; outstanding = 0;
  next();
};
JS
  # tool_type <paste|keys|enter> <%pane> [<file>]: 0 typed, 1 the product refused a step, 2 nothing was written, 3 a
  # step was written and its reply not read, 4 the program stopped between steps, 5 a step's answer was not one of the
  # product's two forms, 6 the program ended without its line.
  # TYPED is the program's one line. It is evidence ONLY in the form for the road that was ASKED (ruling 285-12 (3)),
  # with T the asked road's steps (paste 2, keys N + 1 with N what the program's own plan gives for the same body,
  # PLANNED, enter 1): paste 'typed paste', keys 'typed keys N', enter 'typed enter', each with exit 0; 'refused S of T'
  # with exit 1 and 1 <= S <= T; 'unreachable before any request' with exit 2; 'no reply to step S of T' with exit 3 and
  # 1 <= S <= T; 'stopped after R of T steps, none outstanding' with exit 4 and 1 <= R < T (ruling 285-15 (3)); 'no
  # recognised reply to step S of T' with exit 5 and 1 <= S <= T (ruling 285-16 (1)). Every other pair of line and exit,
  # another road's form included, is 6, said 'the typing program ended without its line
  # (exit N)' (ruling 285-11 (2)), never a refusal and never 'nothing was written'.
  tool_type() {
    local r=0 line t
    PLANNED=0
    case $1 in
      paste) t=2 ;;
      enter) t=1 ;;
      keys)
        PLANNED=$(node /work/le/type.mjs plan "${3:-}") || PLANNED=x
        [[ $PLANNED =~ ^[1-9][0-9]*$ ]] || { TYPED="the typing program could not plan the line"; return 6; }
        t=$((PLANNED + 1)) ;;
      *) TYPED="the typing program ended without its line (exit 2)"; return 6 ;;
    esac
    line=$(node /work/le/type.mjs "$1" "$cfg" "$2" "${3:-}" "$type_secs") || r=$?
    TYPED=$line
    case "$1:$r:$line" in
      "paste:0:typed paste"|"enter:0:typed enter"|"keys:0:typed keys $PLANNED") return 0 ;;
      *":2:unreachable before any request") return 2 ;;
    esac
    if [ $r = 1 ] && [[ $line =~ ^refused\ ([1-9][0-9]*)\ of\ ([1-9][0-9]*)$ ]] && [ "${BASH_REMATCH[2]}" = "$t" ] && [ "${BASH_REMATCH[1]}" -le "$t" ]; then return 1; fi
    if [ $r = 3 ] && [[ $line =~ ^no\ reply\ to\ step\ ([1-9][0-9]*)\ of\ ([1-9][0-9]*)$ ]] && [ "${BASH_REMATCH[2]}" = "$t" ] && [ "${BASH_REMATCH[1]}" -le "$t" ]; then return 3; fi
    if [ $r = 4 ] && [[ $line =~ ^stopped\ after\ ([1-9][0-9]*)\ of\ ([1-9][0-9]*)\ steps,\ none\ outstanding$ ]] && [ "${BASH_REMATCH[2]}" = "$t" ] && [ "${BASH_REMATCH[1]}" -lt "$t" ]; then return 4; fi
    if [ $r = 5 ] && [[ $line =~ ^no\ recognised\ reply\ to\ step\ ([1-9][0-9]*)\ of\ ([1-9][0-9]*)$ ]] && [ "${BASH_REMATCH[2]}" = "$t" ] && [ "${BASH_REMATCH[1]}" -le "$t" ]; then return 5; fi
    TYPED="the typing program ended without its line (exit $r)"; return 6
  }
  # The road's words (ruling 285-6 (5)), from the REQUEST (ruling 285-12 (3)) and its plan's count, never the line.
  road_words() { case $1 in paste) echo "terminal paste + tool Enter" ;; keys) echo "keys in $2 commands + tool Enter" ;; esac; }
  # The pinned pane is still the bound agent's and in no mode: 0 yes, 1 no, 2 it could not be read.
  pane_fit() { local l; l=$(tmux display-message -p -t "$1" '#{window_name} #{pane_in_mode}' 2>/dev/null) || return 2; [ -n "$l" ] || return 2; [ "$l" = "$2 0" ]; }
  # seen <marker> <tag> <backend>: a prompt of the line in the tap by the comparator's one predicate (ruling 285-15
  # (1)): 0 yes, 1 no, 2 the tap could not be read (a payload it cannot read included: never 'no').
  # OTHERS is the read's count of prompts not of the line, when it answered no.
  seen() { local v; v=$(node /work/le/long-echo.mjs line "$tap" "$1" "$2" "$3") || return 2; case $v in yes) return 0 ;; "no "[0-9]*) OTHERS=${v#no }; return 1 ;; *) return 2 ;; esac; }
  # How long a tool-typed line's first attempt waits for its prompt in the tap: a STATED figure, the product's own
  # unconfirmed window (45 s) and 15 s for the hook's write; no report ends it, since the product owes the line nothing.
  first_secs=60
  # How long the typing program waits for the gateway in all, passed to it as an argument: a STATED figure.
  type_secs=60
  # How long a cell LOOKS for its turn's end after the prompt (ruling 285-13 (1)): a STATED figure, twice the first
  # attempt's wait. Nothing rests on it (every cell runs on a fresh agent), and the word on the line is the final read's
  # (ruling 285-14: 'not ended at the final read' claims no duration); this figure is said only by the wait's own
  # 'timed out after N s' line, when the wait really ran to its deadline. A turn still running when its agent is
  # removed is the product's to handle and says nothing about the cell.
  turn_secs=120
  # tool_cell <backend> <agent> <%pane> <length> <paste|keys>: ONE tool-typed cell on an idle, ready agent whose pane
  # was pinned at its spawn. Its line, printed through say, is the first attempt's record; its line in the cells' file
  # is what the end reads. IT DECIDES NOTHING ABOUT THE AGENT (ruling 285-13 (1)): in step B's checks every cell runs on
  # a fresh agent, whatever this one gave, so the function returns 0 on every road. The turn's end and the room's word
  # are PRINTED FACTS: the turn's word is the verdict mode's, read with the witness's rows in one read transaction; the
  # wait before it only bounds how long the cell looks.
  tool_cell() {
    local b=$1 w=$2 p=$3 len=$4 road=$5 r words after v snap real
    again_store=0; again_room=0; again_tap=0
    # The first attempt's facts the extra Enter reads (extra_enter), set afresh for every cell before anything can end
    # it: where its record starts in the cells' file, the room's pace (2 until read), the clock at the typing reply.
    RECORD_AT=$(wc -c < "$cells"); IDLE=2; SENT=""
    n=$((n + 1)); tag=$(printf '%02d' "$n")
    marker="LE279-$b-$len-$road-t$tag"
    node /work/le/long-echo.mjs body "$marker" "$tag" "$len" one > "/work/le/$marker.tool" || { not_measured "$b" "the body could not be made in its $len $road line"; return 0; }
    real=$(node -e 'process.stdout.write(String([...require("node:fs").readFileSync(process.argv[1], "utf8")].length))' "/work/le/$marker.tool") || { not_measured "$b" "the body could not be read in its $len $road line"; return 0; }
    tapped || { not_measured "$b" "no-tap before its $len $road line"; return 0; }
    rm -f "$tap"/*.json
    num point || { not_measured "$b" "the store could not be read before its $len $road line"; return 0; }
    since=$NUM
    r=0; pane_fit "$p" "$w" || r=$?
    [ $r = 0 ] || { not_measured "$b" "$(gone $r pane not-bound-or-in-a-mode) before its $len $road line"; return 0; }
    r=0; tool_type "$road" "$p" "/work/le/$marker.tool" || r=$?
    [ $r = 0 ] || { not_measured "$b" "$TYPED in its $len $road line"; return 0; }
    SENT=$SECONDS
    words=$(road_words "$road" "$PLANNED")
    r=0; await "$first_secs" "$w's $len $road line in the tap" tap seen "$marker" "$tag" "$b" || r=$?
    [ $r = 2 ] && { not_measured "$b" "the tap could not be read after its $len $road line"; return 0; }
    if [ $r = 0 ]; then
      # A prompt in the tap: the product's own prompt row of the line, then a look, bounded by turn_secs, for its turn's
      # end; the word printed is the verdict mode's below. The room's word is read once and printed beside it.
      r=0; await "$first_secs" "$w's $len $road line's prompt row" store prompt_row "$w" "$since" "$marker" || r=$?
      [ $r = 0 ] || { not_measured "$b" "$(gone $r store "the product recorded no prompt of the line") after its $len $road line"; return 0; }
      await "$turn_secs" "$w's turn's end after its $len $road line" store turn_ended "$w" "$since" "$marker" || true
      r=0; idle "$w" || r=$?
      case $r in 0) after="the room said idle" ;; 1) after="the room said not idle" ;; *) after="the room could not be read" ;; esac
    else
      # No prompt of the line: nothing in the store can show a turn; the room's pace, as for every cell before it.
      r=0; pace "$w" || r=$?
      [ $r = 2 ] && { not_measured "$b" "the room could not be read after its $len $road line"; return 0; }
      IDLE=$r; after="idle at the pace yes"; [ $r = 0 ] || after="idle at the pace no"
    fi
    tapped || { not_measured "$b" "no-tap after its $len $road line"; return 0; }
    snap="/work/le/$marker.tap"
    [ "$(node /work/le/long-echo.mjs snapshot "$tap" "$snap")" = ok ] || { not_measured "$b" "snapshot in its $len $road line"; return 0; }
    v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.tool" "$marker" "$tag" tool "$cfg/state.db" "$w" "$since" "$b" "$session") || { not_measured "$b" "the comparator failed in its $len $road line"; return 0; }
    case "$v" in not-measured\ *) not_measured "$b" "${v#not-measured } in its $len $road line"; return 0 ;; esac
    echo "cell $b $v" >> "$cells"
    say "$b $len $words: body $real characters: $v; $after"
  }
  # THE EXTRA ENTER (ruling 285-6 (1) as amended, (f), (g); ruling 285-15 with its two precisions): a separate,
  # budgeted DIAGNOSTIC after a tool-typed cell, never a rescue and never a verdict. It decides only whether a bisect is
  # worth its cells, and returns nothing a caller acts on (the cell's agent is removed after it, as every agent).
  # THE FIRST ATTEMPT'S RECORD IS SEALED: its line is printed and its line in the cells' file written before anything is
  # pressed, and nothing here writes either again; this adds its own line and its own cells'-file line ('enter <backend>
  # <tag> none|late|receipt|unmeasured'). ELIGIBLE, said positively: the first attempt's record is a judged cell whose
  # tap holds no prompt of the line by the one predicate (a tagged fragment is a prompt of the line; an unread or refused
  # attempt is a not-measured record), the agent was idle at the pace, and the pinned pane is still the bound agent's
  # and in no mode. Else 'no extra Enter: <the reason by name>' and no key. An eligible cell: a QUIET window of T, no key;
  # then, right before the one key, each a fresh read, in this order: the pane, the room (idle), LAST the tap; a failed
  # or contrary read arms nothing. These are observations in that order: the line never claims that nothing arrived
  # between the last read and the key. Then ONE Enter by the typing program and a second window of T. After a sight in
  # either window the time of the read that saw it is kept, the product's prompt row of the line is awaited (bounded,
  # store), and only then the verdict mode is asked; its word is passed through as what it is. EVERY FIGURE NAMES THE
  # EDGE IT WAS READ AT (the shell's clock at an RPC reply it saw, never a key or an arrival): Q is the quiet window's
  # LAST SUCCESSFUL poll that found no prompt OF THE LINE (another prompt may be there), 'since the first typing reply';
  # 'first seen N s' is the read that saw it; 'no prompt of the line arrived within T' only when the second window's wait
  # ran to its deadline.
  enter_secs=60
  # Said once per run, before its first cell.
  enter_terms() { say "the extra Enter's window T is ${enter_secs} s (a guess: no run has printed a late arrival's delay yet); 0.5 s between polls of the tap; each figure is the shell's clock at a read, counted from the reply of an RPC it saw (the first typing reply, the extra Enter reply), never from a key or an arrival"; }
  # One poll of a window: seen, keeping the clock at its last successful no-prompt read (QUIET_AT) and at the read that
  # saw a prompt of the line (SEEN_AT).
  look() { local r=0; seen "$marker" "$tag" "$1" || r=$?; case $r in 0) SEEN_AT=$SECONDS ;; 1) QUIET_AT=$SECONDS; QUIET_OTHERS=$OTHERS ;; esac; return $r; }
  # Beside a figure from a read that found no prompt of the line: the other prompts it saw, when there were any.
  others() { [ "${QUIET_OTHERS:-0}" = 0 ] || printf '; other prompts in the tap %s' "$QUIET_OTHERS"; }
  # After a sight: the product's prompt row of the line, then the verdict mode's word as what it is (ruling 285-15 (4)),
  # in JUDGED. It runs in the driver's own shell (its wait's lines and counts are the cell's).
  sighted() {
    local b=$1 w=$2 r v snap="/work/le/$marker.$3"
    r=0; await "$first_secs" "$w's prompt row of the line after the sight in the $3 window" store prompt_row "$w" "$SINCE" "$marker" || r=$?
    case $r in 0) ;; 1) JUDGED="the product recorded no prompt of the line"; return 0 ;; *) JUDGED="the store could not be read for the product's prompt row of the line"; return 0 ;; esac
    [ "$(node /work/le/long-echo.mjs snapshot "$tap" "$snap")" = ok ] || { JUDGED="not judged: the tap's snapshot failed"; return 0; }
    v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.tool" "$marker" "$tag" tool "$cfg/state.db" "$w" "$SINCE" "$b" "$session") || { JUDGED="not judged: the comparator failed"; return 0; }
    case "$v" in not-measured\ *) JUDGED="not judged: ${v#not-measured }" ;; *) JUDGED=${v%%;*} ;; esac
  }
  # extra_enter <backend> <agent> <%pane> <length> <road>, right after tool_cell for the same cell.
  extra_enter() {
    local b=$1 w=$2 p=$3 len=$4 road=$5 rec why="" r head="$1 $4 $5" quiet word
    # Its own record (ruling 285-16 (5)): the asked-again counts start at zero here, never the first attempt's.
    again_store=0; again_room=0; again_tap=0
    SINCE=$since; SEEN_AT=""; QUIET_AT=""; QUIET_OTHERS=0
    rec=$(tail -c +$((RECORD_AT + 1)) "$cells")
    case "$rec" in
      "cell $b "*) case "${rec#cell "$b" }" in
          "the tap holds no prompt;"*|"the tap holds "*" prompts without the line;"*) ;;
          *) why="the tap holds a prompt of the line" ;;
        esac ;;
      "not-measured $b "*) why="the first attempt was not measured: ${rec#not-measured "$b" }" ;;
      *) why="the first attempt left no record" ;;
    esac
    [ -n "$why" ] || case $IDLE in 0) ;; 1) why="the agent was not idle at the pace" ;; *) why="the agent's idle could not be read" ;; esac
    if [ -z "$why" ]; then r=0; pane_fit "$p" "$w" || r=$?; case $r in 0) ;; 1) why="the pane is not the agent's or is in a mode" ;; *) why="the pane could not be read" ;; esac; fi
    if [ -n "$why" ]; then echo "enter $b $tag none" >> "$cells"; say "$head: no extra Enter: $why"; return 0; fi
    # The quiet window: no key.
    r=0; await "$enter_secs" "$w's $len $road line, no key" tap look "$b" || r=$?
    [ $r = 2 ] && { echo "enter $b $tag none" >> "$cells"; say "$head: no extra Enter: the tap could not be read in the quiet window"; return 0; }
    if [ $r = 1 ]; then
      quiet="no prompt of the line in the tap $((QUIET_AT - SENT)) s since the first typing reply$(others)"
      # Right before the one key, in this order: the pane, the room, LAST the tap.
      r=0; pane_fit "$p" "$w" || r=$?
      case $r in 0) ;; 1) why="the pane is not the agent's or is in a mode after the quiet window" ;; *) why="the pane could not be read after the quiet window" ;; esac
      if [ -z "$why" ]; then r=0; idle "$w" || r=$?; case $r in 0) ;; 1) why="the agent was not idle before the Enter" ;; *) why="the agent's idle could not be read before the Enter" ;; esac; fi
      if [ -z "$why" ]; then r=0; look "$b" || r=$?; case $r in 0) ;; 1) r=1 ;; *) why="the tap could not be read before the Enter" ;; esac; else r=1; fi
      if [ -n "$why" ]; then echo "enter $b $tag none" >> "$cells"; say "$head: no extra Enter: $why; $quiet"; return 0; fi
    fi
    if [ $r = 0 ]; then
      word="a prompt of the line first seen $((SEEN_AT - SENT)) s since the first typing reply, with no key"
      sighted "$b" "$w" quiet
      echo "enter $b $tag late" >> "$cells"
      say "$head: no extra Enter: $word: $JUDGED"
      return 0
    fi
    r=0; tool_type enter "$p" || r=$?
    case $r in
      0) ;;
      2) echo "enter $b $tag none" >> "$cells"; say "$head: no extra Enter: the door was not reached; $quiet"; return 0 ;;
      *) echo "enter $b $tag unmeasured" >> "$cells"; say "$head: extra Enter attempted; its outcome not measured: $TYPED; $quiet"; return 0 ;;
    esac
    local t0=$SECONDS
    r=0; await "$enter_secs" "$w's $len $road line after the extra Enter" tap look "$b" || r=$?
    case $r in
      0) word="first seen $((SEEN_AT - t0)) s since the extra Enter reply"; sighted "$b" "$w" enter; word="$word: $JUDGED" ;;
      1) word="no prompt of the line arrived within T$(others)" ;;
      *) word="the tap could not be read after the Enter" ;;
    esac
    echo "enter $b $tag receipt" >> "$cells"
    say "$head: extra Enter: receipt read; $quiet; $word"
  }
