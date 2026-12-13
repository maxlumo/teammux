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
  # refused <step> of <steps> | unreachable), never a text the product or the pane gave.
  cat > /work/le/type.mjs <<'JS'
import { readFileSync } from 'node:fs';
const [road, cfg, target, file] = process.argv.slice(2);
const STRETCH = 16000;
const BEAT_MS = 200;
const say = (line, code) => { process.stdout.write(`${line}\n`); process.exit(code); };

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
  try { bytes = readFileSync(process.argv[3]); } catch { say('unreachable', 2); }
  say(String(stretches(bytes).length), 0);
}
let conf;
try { conf = readFileSync(`${cfg}/config.toml`, 'utf8'); } catch { say('unreachable', 2); }
const port = /^port\s*=\s*(\d+)\s*$/mu.exec(conf)?.[1];
const token = /^token\s*=\s*"([^"\n]*)"\s*$/mu.exec(conf)?.[1];
if (!port || token === undefined || !/^%\d+$/u.test(target ?? '')) say('unreachable', 2);
const enter = ['send_keys', { target, keys: 'Enter' }];
let steps; let done;
if (road === 'enter') { steps = [enter]; done = 'typed enter'; } else {
  let bytes;
  try { bytes = readFileSync(file); } catch { say('unreachable', 2); }
  if (road === 'paste') { steps = [['paste_text', { target, text: bytes.toString('utf8') }], 'beat', enter]; done = 'typed paste'; } else if (road === 'keys') {
    const parts = stretches(bytes);
    steps = [...parts.map((keys) => ['send_keys', { target, keys, literal: true }]), 'beat', enter];
    done = `typed keys ${parts.length}`;
  } else say('unreachable', 2);
}
const calls = steps.filter((s) => s !== 'beat').length;
const ws = new WebSocket(`ws://127.0.0.1:${port}/`);
const limit = setTimeout(() => say('unreachable', 2), 60000);
let authed = false; let at = 0; let call = 0;
const next = () => {
  if (at === steps.length) { clearTimeout(limit); ws.close(); say(done, 0); }
  const s = steps[at++];
  if (s === 'beat') { setTimeout(next, BEAT_MS); return; }
  call += 1;
  ws.send(JSON.stringify({ id: call, method: s[0], params: s[1] }));
};
ws.onerror = () => say('unreachable', 2);
ws.onmessage = (e) => {
  let m;
  try { m = JSON.parse(e.data); } catch { say('unreachable', 2); }
  if (!authed && m.id === undefined) { ws.send(JSON.stringify({ id: 0, method: 'auth', params: { token } })); return; }
  if (!authed) { if (m.id === 0 && m.result?.authenticated === true) { authed = true; next(); return; } say('unreachable', 2); }
  if (m.id !== call) return;
  if (m.result?.ok !== true) say(`refused ${call} of ${calls}`, 1);
  next();
};
JS
  # tool_type <paste|keys|enter> <%pane> [<file>]: 0 typed, 1 the product refused a step, 2 not typed. TYPED is the
  # program's one line. It is evidence ONLY in the form for the road that was ASKED (ruling 285-12 (3)): paste 'typed
  # paste', keys 'typed keys N' with N what the program's own plan gives for the same body (PLANNED), enter 'typed
  # enter', each with exit 0; a refusal 'refused S of T' with exit 1, 1 <= S <= T and T the asked road's steps (paste 2,
  # keys N + 1, enter 1); 'unreachable' with exit 2. Every other pair of line and exit, another road's success form
  # included, is 2, said 'the typing program ended without its line (exit N)' (ruling 285-11 (2)), never a refusal.
  tool_type() {
    local r=0 line t
    PLANNED=0
    case $1 in
      paste) t=2 ;;
      enter) t=1 ;;
      keys)
        PLANNED=$(node /work/le/type.mjs plan "${3:-}") || PLANNED=x
        [[ $PLANNED =~ ^[1-9][0-9]*$ ]] || { TYPED="the typing program could not plan the line"; return 2; }
        t=$((PLANNED + 1)) ;;
      *) TYPED="the typing program ended without its line (exit 2)"; return 2 ;;
    esac
    line=$(node /work/le/type.mjs "$1" "$cfg" "$2" "${3:-}") || r=$?
    TYPED=$line
    case "$1:$r:$line" in
      "paste:0:typed paste"|"enter:0:typed enter"|"keys:0:typed keys $PLANNED") return 0 ;;
      *":2:unreachable") return 2 ;;
    esac
    if [ $r = 1 ] && [[ $line =~ ^refused\ ([1-9][0-9]*)\ of\ ([1-9][0-9]*)$ ]] && [ "${BASH_REMATCH[2]}" = "$t" ] && [ "${BASH_REMATCH[1]}" -le "$t" ]; then return 1; fi
    TYPED="the typing program ended without its line (exit $r)"; return 2
  }
  # The road's words (ruling 285-6 (5)), from the REQUEST (ruling 285-12 (3)) and its plan's count, never the line.
  road_words() { case $1 in paste) echo "terminal paste + tool Enter" ;; keys) echo "keys in $2 commands + tool Enter" ;; esac; }
  # The pinned pane is still the bound agent's and in no mode: 0 yes, 1 no, 2 it could not be read.
  pane_fit() { local l; l=$(tmux display-message -p -t "$1" '#{window_name} #{pane_in_mode}' 2>/dev/null) || return 2; [ -n "$l" ] || return 2; [ "$l" = "$2 0" ]; }
  # A prompt of the line in the tap (by its marker): 0 yes, 1 no, 2 the tap could not be read.
  seen() { num node /work/le/long-echo.mjs count "$tap" "$1" "$2" || return 2; [ "$NUM" != 0 ]; }
  # How long a tool-typed line's first attempt waits for its prompt in the tap: a STATED figure, the product's own
  # unconfirmed window (45 s) and 15 s for the hook's write; no report ends it, since the product owes the line nothing.
  first_secs=60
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
    words=$(road_words "$road" "$PLANNED")
    r=0; await "$first_secs" "$w's $len $road line in the tap" tap seen "$marker" "$b" || r=$?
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
      after="idle at the pace yes"; [ $r = 0 ] || after="idle at the pace no"
    fi
    tapped || { not_measured "$b" "no-tap after its $len $road line"; return 0; }
    snap="/work/le/$marker.tap"
    [ "$(node /work/le/long-echo.mjs snapshot "$tap" "$snap")" = ok ] || { not_measured "$b" "snapshot in its $len $road line"; return 0; }
    v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.tool" "$marker" "$tag" tool "$cfg/state.db" "$w" "$since" "$b") || { not_measured "$b" "the comparator failed in its $len $road line"; return 0; }
    case "$v" in not-measured\ *) not_measured "$b" "${v#not-measured } in its $len $road line"; return 0 ;; esac
    echo "cell $b $v" >> "$cells"
    say "$b $len $words: body $real characters: $v; $after"
  }
