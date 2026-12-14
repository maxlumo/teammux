  # Board #285, step B (ruling 285-6 as amended, 285-9): the parts of the two measuring checks long-echo-ends and
  # long-echo-roads that long-echo.sh does not have. It is sourced AFTER long-echo-lib.sh (the readers, the comparator
  # and the print lines are that file's) and adds functions; step_b, at its end, is both checks' body (live-check.sh calls it).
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
  export first_secs=60
  # How long the typing program waits for the gateway in all, passed to it as an argument: a STATED figure.
  export type_secs=60
  # How long a cell LOOKS for its turn's end after the prompt (ruling 285-13 (1)): a STATED figure, twice the first
  # attempt's wait. Nothing rests on it (every cell runs on a fresh agent), and the word on the line is the final read's
  # (ruling 285-14: 'not ended at the final read' claims no duration); this figure is said only by the wait's own
  # 'timed out after N s' line, when the wait really ran to its deadline. A turn still running when its agent is
  # removed is the product's to handle and says nothing about the cell.
  export turn_secs=120
  # tool_cell <backend> <agent> <%pane> <length> <paste|keys> <one|many>: ONE tool-typed cell on an idle, ready agent whose pane
  # was pinned at its spawn. Its line, printed through say, is the first attempt's record; its line in the cells' file
  # is what the end reads. IT DECIDES NOTHING ABOUT THE AGENT (ruling 285-13 (1)): in step B's checks every cell runs on
  # a fresh agent, whatever this one gave, so the function returns 0 on every road. The turn's end and the room's word
  # are PRINTED FACTS: the turn's word is the verdict mode's, read with the witness's rows in one read transaction; the
  # wait before it only bounds how long the cell looks.
  # THE SHAPE (ruling 285-40 (2) with its precisions): the plan's word is passed through to the body generator, and the
  # marker is the product cell's form ('LE279-<backend>-<length>-<shape>-t<tag>'), so a tool cell's body is byte for byte
  # the product cell's body of the same backend, length, shape and tag; the shape stands in the cell's printed head.
  tool_cell() {
    local b=$1 w=$2 p=$3 len=$4 road=$5 shape=$6 r words after v snap real
    again_store=0; again_room=0; again_tap=0
    # The first attempt's facts the extra Enter reads (extra_enter), set afresh for every cell before anything can end
    # it: where its record starts in the cells' file, the room's pace (2 until read), the clock at the typing reply.
    RECORD_AT=$(wc -c < "$cells"); IDLE=2; SENT=""
    n=$((n + 1)); tag=$(printf '%02d' "$n")
    marker="LE279-$b-$len-$shape-t$tag"
    node /work/le/long-echo.mjs body "$marker" "$tag" "$len" "$shape" > "/work/le/$marker.tool" || { not_measured "$b" "the body could not be made in its $len $shape $road line"; return 0; }
    real=$(node -e 'process.stdout.write(String([...require("node:fs").readFileSync(process.argv[1], "utf8")].length))' "/work/le/$marker.tool") || { not_measured "$b" "the body could not be read in its $len $shape $road line"; return 0; }
    tapped || { not_measured "$b" "no-tap before its $len $shape $road line"; return 0; }
    rm -f "$tap"/*.json
    num point || { not_measured "$b" "the store could not be read before its $len $shape $road line"; return 0; }
    since=$NUM
    r=0; pane_fit "$p" "$w" || r=$?
    [ $r = 0 ] || { not_measured "$b" "$(gone $r pane not-bound-or-in-a-mode) before its $len $shape $road line"; return 0; }
    r=0; tool_type "$road" "$p" "/work/le/$marker.tool" || r=$?
    [ $r = 0 ] || { not_measured "$b" "$TYPED in its $len $shape $road line"; return 0; }
    SENT=$SECONDS
    words=$(road_words "$road" "$PLANNED")
    r=0; await "$first_secs" "$w's $len $shape $road line in the tap" tap seen "$marker" "$tag" "$b" || r=$?
    [ $r = 2 ] && { not_measured "$b" "the tap could not be read after its $len $shape $road line"; return 0; }
    if [ $r = 0 ]; then
      # A prompt in the tap: the product's own prompt row of the line, then a look, bounded by turn_secs, for its turn's
      # end; the word printed is the verdict mode's below. The room's word is read once and printed beside it.
      r=0; await "$first_secs" "$w's $len $shape $road line's prompt row" store prompt_row "$w" "$since" "$marker" || r=$?
      [ $r = 0 ] || { not_measured "$b" "$(gone $r store "the product recorded no prompt of the line") after its $len $shape $road line"; return 0; }
      await "$turn_secs" "$w's turn's end after its $len $shape $road line" store turn_ended "$w" "$since" "$marker" || true
      r=0; idle "$w" || r=$?
      case $r in 0) after="the room said idle" ;; 1) after="the room said not idle" ;; *) after="the room could not be read" ;; esac
    else
      # No prompt of the line: nothing in the store can show a turn; the room's pace, as for every cell before it.
      r=0; pace "$w" || r=$?
      [ $r = 2 ] && { not_measured "$b" "the room could not be read after its $len $shape $road line"; return 0; }
      IDLE=$r; after="idle at the pace yes"; [ $r = 0 ] || after="idle at the pace no"
    fi
    tapped || { not_measured "$b" "no-tap after its $len $shape $road line"; return 0; }
    snap="/work/le/$marker.tap"
    [ "$(node /work/le/long-echo.mjs snapshot "$tap" "$snap")" = ok ] || { not_measured "$b" "snapshot in its $len $shape $road line"; return 0; }
    v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.tool" "$marker" "$tag" tool "$cfg/state.db" "$w" "$since" "$b" "$session") || { not_measured "$b" "the comparator failed in its $len $shape $road line"; return 0; }
    case "$v" in not-measured\ *) not_measured "$b" "${v#not-measured } in its $len $shape $road line"; return 0 ;; esac
    echo "cell $b $v" >> "$cells"
    say "$b $len $shape $words: body $real characters: $v; $after"
  }
  # THE EXTRA ENTER (ruling 285-6 (1) as amended, (f), (g); ruling 285-15 with its two precisions): a separate,
  # budgeted DIAGNOSTIC after a tool-typed cell, never a rescue and never a verdict. It decides only whether a bisect is
  # worth its cells, and returns nothing a caller acts on (the cell's agent is removed after it, as every agent).
  # THE FIRST ATTEMPT'S RECORD IS SEALED: its line is printed and its line in the cells' file written before anything is
  # pressed, and nothing here writes either again; this adds its own line and its own cells'-file line ('enter <backend>
  # <tag> none|late|typed|unmeasured'; 'typed' is the reply to the Enter's own key, never the product's receipt (#285, the ruling on run 1's record)). ELIGIBLE, said positively: the first attempt's record is a judged cell whose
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
  export enter_secs=60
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
    v=$(node /work/le/long-echo.mjs verdict "$snap" "$BODY_FILE" "$marker" "$tag" "$OUTCOME" "$cfg/state.db" "$w" "$SINCE" "$b" "$session") || { JUDGED="not judged: the comparator failed"; return 0; }
    case "$v" in not-measured\ *) JUDGED="not judged: ${v#not-measured }"; return 0 ;; esac
    JUDGED=${v%%;*}
    # A PRODUCT cell's line carries the verdict's four facts beside the word (ruling 285-39 (B)(i)), as that one read
    # transaction gave them; a line without them says so by name, never a fact it did not read.
    [ "$OUTCOME" != tool ] || return 0
    local re='; (pending (yes|no); receipt (yes|no); unconfirmed (yes|no); undelivered [^;]*)'
    if [[ $v =~ $re ]]; then JUDGED="$JUDGED; ${BASH_REMATCH[1]}"; else JUDGED="$JUDGED; the four facts not in the verdict's line"; fi
  }
  # extra_enter <backend> <agent> <%pane> <length> <shape [road]> <edge> <body file> <outcome>, right after the cell
  # (tool_cell: '<shape> <road>', 'the first typing reply', <marker>.tool, tool; product_cell: <shape>, "the post's
  # answer", <marker>.line, msg:<id>). ONE PREDICATE for every road (ruling 285-25): the record was read, the product did not refuse the line,
  # the tap holds no prompt of the line; a product cell's store word must be one of the two unconfirmed words, whole.
  extra_enter() {
    local b=$1 w=$2 p=$3 len=$4 road=$5 rec why="" r head="$1 $4 $5" quiet word st
    EDGE=$6; BODY_FILE=$7; OUTCOME=$8
    # Its own record (ruling 285-16 (5)): the asked-again counts start at zero here, never the first attempt's.
    again_store=0; again_room=0; again_tap=0
    SINCE=$since; SEEN_AT=""; QUIET_AT=""; QUIET_OTHERS=0
    rec=$(tail -c +$((RECORD_AT + 1)) "$cells")
    case "$rec" in
      "cell $b "*) case "${rec#cell "$b" }" in
          "the tap holds no prompt;"*|"the tap holds "*" prompts without the line;"*) ;;
          *) why="the tap holds a prompt of the line" ;;
        esac
        # The store's word of a product cell: its record's last segment after the four facts (none for a tool cell).
        if [ -z "$why" ] && [ "$OUTCOME" != tool ]; then
          st=${rec%$'\n'}
          case "$st" in
            *"; undelivered door refused "*) why="the product refused the line at its door" ;;
            *"; reported unconfirmed, its row still pending"|*"; reported unconfirmed; no pending row") ;;
            *"; undelivered "*) st=${st#*; undelivered }; why="the store said ${st#*; }" ;;
            *) why="the store's word could not be read" ;;
          esac
        fi ;;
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
      quiet="no prompt of the line in the tap $((QUIET_AT - SENT)) s since $EDGE$(others)"
      # Right before the one key, in this order: the pane, the room, LAST the tap.
      r=0; pane_fit "$p" "$w" || r=$?
      case $r in 0) ;; 1) why="the pane is not the agent's or is in a mode after the quiet window" ;; *) why="the pane could not be read after the quiet window" ;; esac
      if [ -z "$why" ]; then r=0; idle "$w" || r=$?; case $r in 0) ;; 1) why="the agent was not idle before the Enter" ;; *) why="the agent's idle could not be read before the Enter" ;; esac; fi
      if [ -z "$why" ]; then r=0; look "$b" || r=$?; case $r in 0) ;; 1) r=1 ;; *) why="the tap could not be read before the Enter" ;; esac; else r=1; fi
      if [ -n "$why" ]; then echo "enter $b $tag none" >> "$cells"; say "$head: no extra Enter: $why; $quiet"; return 0; fi
    fi
    if [ $r = 0 ]; then
      word="a prompt of the line first seen $((SEEN_AT - SENT)) s since $EDGE, with no key"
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
    echo "enter $b $tag typed" >> "$cells"
    say "$head: extra Enter typed, its reply read; $quiet; $word"
  }
  # THE LEDGER AND THE TIME BUDGET (ruling 285-21): every planned cell is declared once, as data, before the first
  # spawn ('plan <N> <backend> <length> <shape> <road> <flagged>', printed as 'ledger: planned N: ...'), the skips by
  # design once each ('skip <why>'); a cell runs only through run_cell, which frames the cell's records ('ledger <N>
  # start', the records, the child's 'ledger <N> done', one 'ledger <N> claim ...'; or start, its not-measured record,
  # 'ledger <N> not-started'), and the close (the comparator's 'close' mode, as cut by ruling 285-24) parses every line
  # and checks ONE bound. The existing record lines stay as they are: the ledger is additive (the reviewer's form, note
  # 427), and the end mode ignores its lines.
  # THE BUDGET'S CLOCK IS THE CONTAINER'S: the lifetime is the runner's one figure, passed by name
  # (TMM_LIVE_LIFETIME_S), read ONCE; the container's age (its first process, the runner's --init, PID 1, against the
  # kernel's monotonic clock) is read afresh at every admission. Every figure below is STATED, and the cell's bound is
  # ENFORCED: run_cell runs the whole cell under timeout, so its bound is a worst case (the kill grace beside it); what
  # ended a cell that did not finish is NOT said (ruling 285-24 (B)): its code and its limit are.
  export reserve_secs=120    # teardown and the summary, kept back from every start
  export kill_secs=5         # timeout's grace after TERM, before KILL
  export remove_secs=60      # the bounded removal of a cell's agent after it (the wiring's)
  export extra_secs=120      # what a cell's unit runs beside its waits: its spawn and its commands (the wiring's)
  # entry_age: MILLISECONDS since the container's first process started, from /proc/1/stat's start time (clock ticks
  # since boot) and /proc/uptime, the kernel's monotonic clock, in their own units, subtracted before any rounding
  # (ruling 285-23 (2)); fails when either cannot be read.
  entry_age() { node -e 'const f=require("node:fs");const s=f.readFileSync("/proc/1/stat","utf8");const t=Number(s.slice(s.lastIndexOf(")")+2).split(" ")[19]);const u=f.readFileSync("/proc/uptime","utf8").split(" ")[0];if(!/^\d+\.\d+$/u.test(u))process.exit(1);const k=Number(require("node:child_process").execFileSync("getconf",["CLK_TCK"],{encoding:"utf8"}));const [w,c]=u.split(".");const up=BigInt(w)*1000n+BigInt(c.padEnd(3,"0").slice(0,3));const st=BigInt(t)*1000n/BigInt(k);const a=up-st;if(a<0n)process.exit(1);process.stdout.write(String(a));'; }
  # budget_init: the lifetime (a whole number above the reserve, else FAIL and nothing starts) and the origin.
  budget_init() {
    local l=${TMM_LIVE_LIFETIME_S:-} a
    [[ $l =~ ^[1-9][0-9]*$ ]] && [ "$l" -gt "$reserve_secs" ] || { bad "the lifetime could not be read"; return 1; }
    a=$(entry_age) || { bad "the container's age could not be read"; return 1; }
    [[ $a =~ ^[0-9]+$ ]] || { bad "the container's age could not be read"; return 1; }
    LIFETIME=$l
    say "the budget: lifetime ${LIFETIME} s from the container's start; $((a / 1000)) s gone when the check began; a cell starts only if its bound, ${kill_secs} s of grace, $((remove_secs + kill_secs)) s for its agent's removal with its grace and ${reserve_secs} s for teardown and the summary fit what is left"
  }
  # Seconds left of the lifetime, by the container's ONE clock read afresh (ruling 285-22 (3): no wall clock that a
  # step could move backwards): LEFT, or 1 when the age could not be read.
  left() { local a; a=$(entry_age) || return 1; [[ $a =~ ^[0-9]+$ ]] || return 1; LEFT_MS=$((LIFETIME * 1000 - a)); LEFT=$((LEFT_MS / 1000)); }
  # bound_secs <road> <flagged>: the cell's enforced bound, the sum of the stated deadlines on its longest path: the
  # typing program's limit, the first attempt's wait, then the longer of (the prompt row's wait and the turn's end) and
  # the pace; with the extra Enter: the quiet window, the Enter's typing, the second window and the prompt row's wait;
  # and the unit's own allowance. The product-typed road (product, and the door's under-bound candidate, under): the
  # outcome's wait, the pace and the allowance. EVERY road adds the fresh agent's (fresh): its ready, its control line's
  # receipt and its pace.
  bound_secs() {
    local w after=$((first_secs + turn_secs))
    [ "$after" -ge "$pace_secs" ] || after=$pace_secs
    case $1 in paste|keys) w=$((type_secs + first_secs + after + extra_secs)) ;; product|under) w=$((outcome_secs + pace_secs + extra_secs)) ;; *) return 1 ;; esac
    [ "$2" = yes ] && w=$((w + enter_secs + type_secs + enter_secs + first_secs))
    echo "$((w + ready_secs + control_secs + pace_secs))"
  }
  # plan_cell <N> <backend> <length> <shape> <product|under|paste|keys> <yes|no>: cell N, its number its tag: the
  # number of its line in the check's whole plan, whichever part runs it (ruling 285-25, the parts' (ii)).
  # An under-bound cell's figure is the BOUND its candidate is sized under; its body's size is on the cell's own line.
  plan_cell() { local f=$3; [ "$5" != under ] || f="the bound $3 (its body sized at the cell)"; echo "plan $*" >> "$cells"; say "ledger: planned $1: $2 $f $4 $5$([ "$6" = yes ] && printf ', flagged for the extra Enter')"; }
  plan_skip() { echo "skip $*" >> "$cells"; say "ledger: skipped by design: $*"; }
  # run_cell <N> <function> [args...]: the planned cell N through <function> (its first attempt and, when flagged, its
  # extra Enter), in a child under timeout of its bound. Its records sit between 'ledger <N> start' and its closing
  # ledger lines, which state what the child appended and how it ENDED ('ledger <N> exit <R>': 0, or its own code);
  # the close checks the claims against the records themselves (ruling 285-22 (1)).
  run_cell() {
    local id=$1 fn=$2 b road flag w need r=0 rr=0 firsts enters cls got; shift 2
    got=$(grep "^plan $id " "$cells") || { bad "the ledger: no planned cell $id"; return 0; }
    read -r _ _ b _ _ road flag <<<"$got"
    echo "ledger $id start" >> "$cells"
    w=$(bound_secs "$road" "$flag") || { not_measured "$b" "not started: no bound is declared for its road $road"; echo "ledger $id not-started" >> "$cells"; return 0; }
    need=$((w + kill_secs + remove_secs + kill_secs + reserve_secs))
    left || { not_measured "$b" "not started: the container's age could not be read"; echo "ledger $id not-started" >> "$cells"; return 0; }
    if [ "$LEFT_MS" -lt $((need * 1000)) ]; then
      not_measured "$b" "not started: it needs $need s (its bound $w s, ${kill_secs} s of grace, $((remove_secs + kill_secs)) s for its agent's removal with its grace, ${reserve_secs} s kept back) and $LEFT s are left of the lifetime"
      echo "ledger $id not-started" >> "$cells"; return 0
    fi
    # The child writes into ITS OWN file (ruling 285-23 (1)): everything in it is this cell's, by construction; it is
    # framed into the cells' file when the child has ended, and removed; a write after that recreates it, and the close
    # names it ('late').
    local own="$cells.$id" end
    : > "$own"
    # The child gets the functions and the figures it reads; its tag is the plan number.
    export -f $(compgen -A function)
    # The figures are exported where they are defined (the lib's rule); these are live-check.sh's own names. The
    # session is the child's: control_line reads it in the cell.
    export check cfg
    # The child runs with the check's own shell options (the reviewer's (b)): a name it misses ends it by the shell's error.
    # The child writes its CLOSING record only after the cell's function returned with success (ruling 285-22 (2)).
    cells=$own n=$((id - 1)) timeout --kill-after="${kill_secs}s" "${w}s" bash -euo pipefail -c '"$@"; echo "ledger '"$id"' done" >> "$cells"' _ "$fn" "$@" || r=$?
    firsts=$(grep -c '^\(cell\|not-measured\) ' "$own" || true)
    enters=$(grep -c '^enter ' "$own" || true)
    # How the cell ENDED (ruling 285-24 (B): NO CAUSE IS PRINTED): finished only when the child ended with success AND
    # wrote its closing record; otherwise the line says two facts and no reading of them, its code and its limit, and its
    # claim line's end ('code-R') fails the close by name (the reviewer's note 469).
    if [ "$r" = 0 ] && grep -qx "ledger $id done" "$own"; then end=finished
    else end="code $r"; say "$b: cell $id ended with $r; its limit $w s"; fi
    cls=measured; grep -q '^not-measured ' "$own" && cls=not-measured
    cat "$own" >> "$cells"; rm -f "$own"
    # ONE claim line closes the frame: what the runner counted and how the cell ended.
    echo "ledger $id claim $firsts $cls $enters ${end/ /-}" >> "$cells"
    # THE REMOVAL (ruling 285-25 (4)): by the parent, exactly when the cell's child was launched (a killed child cannot
    # remove its agent), under its own timeout and grace. One that does not end 0 prints its code and its limit, no
    # cause; the run goes on, and its exit is the close's status OR this (REMOVAL_FAILED).
    timeout --kill-after="${kill_secs}s" "${remove_secs}s" tmm agent remove "$(agent_name "$b" "$id")" --project live >/dev/null 2>&1 || rr=$?
    [ "$rr" = 0 ] || { say "agent $(agent_name "$b" "$id"): its removal ended with $rr; its limit ${remove_secs} s"; REMOVAL_FAILED=1; }
  }
  # The fresh agent's name for plan cell N: one per cell, never reused in a run (the plan's numbers are distinct).
  agent_name() { printf 'le-%s-%02d' "$1" "$2"; }
  # close_run: the run's close: first every cell's own file that exists again (a write after its frame was closed) is
  # named in the cells' file as 'late <N>', then the comparator's close reads the whole file.
  close_run() { local f; for f in "$cells".*; do [ -e "$f" ] && echo "late ${f##*.}" >> "$cells"; done; node /work/le/long-echo.mjs close "$cells"; }
  # THE FRESH AGENT (rulings 285-13 (1), 285-25): every cell of step B's checks runs on its own agent, made inside
  # the cell's unit (run_cell's child) and removed by the parent after it. Its identity, positively: its managed home
  # ABSENT before the spawn and present after; ready by the one gate (agent_ready; its failure says the gate's word);
  # its control line's EXACT receipt (control_line, which also reads the live project's session for this cell); its
  # pane bound by the one lookup (gpane: zero or not; its reason is the one sayer's, pane_said). FRESH ok | lost; W its
  # name, P its pane.
  export ready_secs=120
  fresh() {
    local b=$1 h r
    FRESH=lost; W=$(agent_name "$b" "$2"); P=""
    again_store=0; again_room=0; again_tap=0
    h="/work/live/.tmm/agents/$W"
    [ ! -e "$h" ] || { not_measured "$b" "its home was there before its spawn"; return 0; }
    tmm registry save --name "$W" --backend "$b" --system "Live check agent. Answer in one short line." >/dev/null || { not_measured "$b" "its definition could not be saved"; return 0; }
    tmm spawn "$W" --project live >/dev/null 2>&1 || { not_measured "$b" did-not-start; return 0; }
    r=0; await "$ready_secs" "$W ready" room agent_ready "$W" || r=$?
    [ $r = 0 ] || { not_measured "$b" "not ready: $(ready_said)"; return 0; }
    [ -d "$h" ] || { not_measured "$b" "its home is not there after its spawn"; return 0; }
    control_line "$b" "$W"
    [ "$CTRL" = reached ] || return 0
    P=$(gpane "$W") || { r=$?; not_measured "$b" "$(pane_said "$r")"; return 0; }
    [ "$b" != codex ] || burst_line "$h"
    FRESH=ok
  }
  # Per codex agent (ruling 285-6 (1)), read from the launch script in its home, deciding nothing.
  burst_line() { local r=0 v; grep -qF 'tui.disable_paste_burst=true' "$1/launch-$W.sh" 2>/dev/null || r=$?; case $r in 0) v=yes ;; 1) v=no ;; *) v="could not be read" ;; esac; say "$W: the launch line holds the paste-burst switch: $v"; }
  # The screen fact (ruling 285-6, taken whole from validator): POSITIVE ONLY, read once after the cell through the one
  # pane id, a capture's own status before its bytes; no decision rests on it. Seen means a WHOLE token of THIS cell:
  # its marker, or a filler word t<tag>n<5 digits>, with no letter, digit or hyphen beside it (note 107's rule).
  viewport() {
    local s v
    if ! s=$(tmux capture-pane -p -t "$P" 2>/dev/null); then v="viewport unreadable"
    elif grep -qE "(^|[^A-Za-z0-9-])(${marker}|t${tag}n[0-9]{5})([^A-Za-z0-9-]|$)" <<<"$s"; then v="tag seen in final viewport"
    else v="not seen in final viewport"; fi
    say "$1: the screen: $v"
  }
  # THE DOOR'S UNDER-BOUND CANDIDATE (ruling 285-25; note 494): sized from the command's overhead MEASURED in the run of
  # 2026-12-13 (agent-status.md: the product's N minus the body's characters) and the terms that vary BY SOURCE
  # (tmux/write.rs: the guarded command holds the server pid, the pane id three times and the pane pid; the name stands
  # once in the typed line; context_field.rs: ' ctx N%' is 7 to 9 bytes and absent for dsh), each READ at the cell, and
  # a stated slack. It is a candidate below the bound, PREDICTED, never an edge: no threshold is established by it.
  export door_limit=16364
  export door_slack=16
  door_overhead() { case $1 in codex|claude) echo 269 ;; omp) echo 268 ;; dsh) echo 260 ;; *) return 1 ;; esac; }
  # A backend whose deliveries the product PASTES (backends/mod.rs Backend::pastes, the delivery door; a row holds this
  # set equal to it): its line rides no command of that size, so the door's size gate does not apply (#285, ruling
  # 285-43 (4)): the candidate is still sized as for keys, a reference only, and no command is predicted.
  pasted() { case $1 in codex|pi) return 0 ;; *) return 1 ;; esac; }
  under_size() {
    local b=$1 o f=9 spid ppid win nm pn pd
    o=$(door_overhead "$b") || return 1
    [ "$b" != dsh ] || f=0
    spid=$(tmux display-message -p '#{pid}' 2>/dev/null) && [[ $spid =~ ^[1-9][0-9]*$ ]] || return 1
    ppid=$(tmux display-message -p -t "$P" '#{pane_pid}' 2>/dev/null) && [[ $ppid =~ ^[1-9][0-9]*$ ]] || return 1
    win=$(tmux display-message -p -t "$P" '#{window_index}' 2>/dev/null) && [[ $win =~ ^[0-9]+$ ]] || return 1
    nm=$((${#W} - ${#b} - 2)); pn=$((3 * (${#P} - 2))); pd=$((${#spid} - 1 + ${#ppid} - 1))
    UNDER_LEN=$((door_limit - o - f - nm - pn - pd - door_slack))
    if pasted "$b"; then
      say "$b under-bound candidate: body $UNDER_LEN characters, sized as for keys (a reference only: $b's deliveries are pasted, so the size door does not apply and no command is predicted); read: the name ${#W} characters, the pane id $P, the server pid ${#spid} digits, the pane pid ${#ppid} digits, the window index $win"
      return 0
    fi
    say "$b under-bound candidate: body $UNDER_LEN characters; predicted command $((door_limit - door_slack)) bytes against the limit $door_limit (the overhead $o measured in the run of 2026-12-13; margins: the context field $f, the name $nm, the pane ids $pn, the pids $pd, the slack $door_slack); read: the name ${#W} characters, the pane id $P, the server pid ${#spid} digits, the pane pid ${#ppid} digits, the window index $win (not a term: the guard writes the pane id); a candidate below the bound: no threshold is established"
  }
  # THE omp HOME's PASTE THRESHOLD (board #285 C2, ruling 285-51 (5) with note 943): before an omp cell, ONE fact about
  # the fresh agent's home config.yml, by the key's NAME and a count, never the file's content, in three closed answers;
  # and whether the workspace holds omp's PROJECT layer file, which outranks the home. A fact of the file at this read:
  # that omp applied it rests on the cell's first-Enter prompt and receipt. It matches the line 'paste:' and the line
  # '  largeMenuThreshold: 0' ANYWHERE in the file, the key's name once, not the key UNDER paste (the renderer writes
  # no other shape). EVERY read's own status is taken (grep: 0 a match, 1 read and none, anything else NOT READ, a
  # directory of that name included, which still prints 0): 'does not hold' only of a file every read of which succeeded.
  omp_home_fact() {
    local f="/work/live/.tmm/agents/$W/config.yml" p="/work/live/.omp/config.yml" k=x st=0 a=0 c=0 word proj
    k=$(grep -c 'largeMenuThreshold' "$f" 2>/dev/null) || st=$?
    grep -qx 'paste:' "$f" 2>/dev/null || a=$?
    grep -qx '  largeMenuThreshold: 0' "$f" 2>/dev/null || c=$?
    if [ "$st" -gt 1 ] || [ "$a" -gt 1 ] || [ "$c" -gt 1 ] || ! [[ $k =~ ^[0-9]+$ ]]; then word="could not be read"
    elif [ "$k" = 1 ] && [ "$a" = 0 ] && [ "$c" = 0 ]; then word="holds paste.largeMenuThreshold once, the renderer's 0"
    else word="does not hold paste.largeMenuThreshold once at the renderer's 0"; fi
    if [ -e "$p" ]; then proj=present; elif [ -d /work/live ]; then proj=absent; else proj="could not be read"; fi
    say "$W: the home's config.yml $word; the workspace's .omp/config.yml $proj"
  }
  # cell_unit <backend> <length> <shape> <road> <flagged>: ONE planned cell, in run_cell's child: its fresh agent, the
  # cell by its road, its extra Enter when flagged (the one predicate decides; a decision line either way), the screen.
  # Every cell's decision and screen lines carry its shape (ruling 285-40, the last precisions (b)): one form.
  cell_unit() {
    local b=$1 len=$2 shape=$3 road=$4 flag=$5 picker=no
    case $b in codex|omp|pi) picker=yes ;; esac
    fresh "$b" "$((n + 1))"
    [ "$FRESH" = ok ] || return 0
    [ "$b" != omp ] || omp_home_fact
    case $road in
      product|under)
        if [ "$road" = under ]; then
          under_size "$b" || { not_measured "$b" "the under-bound candidate could not be sized: a width could not be read"; return 0; }
          len=$UNDER_LEN
        fi
        product_cell "$b" "$W" "$len" "$shape" "$picker"
        if [ "$flag" = yes ]; then extra_enter "$b" "$W" "$P" "$len" "$shape" "the post's answer" "/work/le/$marker.line" "msg:$MSG"; fi ;;
      *)
        tool_cell "$b" "$W" "$P" "$len" "$road" "$shape"
        if [ "$flag" = yes ]; then extra_enter "$b" "$W" "$P" "$len" "$shape $road" "the first typing reply" "/work/le/$marker.tool" tool; fi ;;
    esac
    viewport "$b $len $shape"
  }
  # step_b <plan function> <skip...>: THE CHECK. The part (TMM_LIVE_PART, the runner's second argument, by name) is read
  # ONCE, before anything starts: digits and one of the plan's parts, else the check ends by name. Only that part's cells
  # are planned and run; the close and a failed removal decide the exit.
  step_b() {
    local plan=$1 q p parts id=0 k=0 b len shape road flag part res r=0 sk; shift
    q=$($plan | awk 'END { print $6 }')
    p=${TMM_LIVE_PART:-}
    # The part is a CLOSED SET OF STRINGS (ruling 285-26 (2)): exactly one of the plan's own part words, never arithmetic.
    # Compared as a STRING to each of the plan's part words, so a part holding a line end is no part (the reviewer's read of round 1).
    parts=$($plan | awk '{ print $6 }'); local w ok=no
    for w in $parts; do [ "$w" != "$p" ] || ok=yes; done
    if [ "$ok" != yes ]; then bad "the part could not be read: one of 1 to $q is the runner's second argument"; exit 1; fi
    k=$($plan | awk -v p="$p" '$6 == p' | wc -l)
    say "part $p of $q: $k cells"
    [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: $check: skipped: ~/.codex/config.toml not staged"; exit 2; }
    omp_user
    case "$(node /work/le/long-echo.mjs self-test)" in
      "self-test ok") ok "self-test: every verdict word and the run's end come out of the comparator for their inert cases, with none of their text" ;;
      *) bad "the comparator's self-test"; exit 1 ;;
    esac
    cells=/work/le/cells; : > "$cells"
    budget_init || exit 1
    say "the CLI's own record is not read"
    enter_terms
    for sk in "$@"; do plan_skip "$sk"; done
    # The plan is read on its own descriptor, so nothing a cell runs can read its lines from standard input.
    # A MANY-line body by KEYS is refused where its plan line is read (ruling 285-40 (2) (b) with its two precisions):
    # keys type each line end as an Enter, several prompts and not one message; the run FAILS by name before any cell
    # of the part starts, whichever part holds the line.
    while read -r b len shape road flag part <&3; do id=$((id + 1)); [ "$shape $road" != "many keys" ] || { bad "the plan's line $id: a many-line body is typed by paste only, never by keys"; exit 1; }; if [ "$part" = "$p" ]; then plan_cell "$id" "$b" "$len" "$shape" "$road" "$flag"; fi; done 3< <($plan)
    id=0
    while read -r b len shape road flag part <&3; do id=$((id + 1)); if [ "$part" = "$p" ]; then run_cell "$id" cell_unit "$b" "$len" "$shape" "$road" "$flag"; fi; done 3< <($plan)
    res=$(close_run) || r=1
    echo "live-check: $check: $res"
    [ "${REMOVAL_FAILED:-0}" = 0 ] || r=1
    exit $r
  }
