  # Board #285 (ruling 285-6 (a)): the readers, the comparator and the print lines of long-echo, moved out of
  # long-echo.sh byte for byte; long-echo.sh reads this file where they were.
  ok() { echo "live-check: long-echo: $1"; }; bad() { echo "live-check: long-echo: FAIL ($1)"; rc=1; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  # EVERY reader of the store or the room (rulings 285-3 (2), 285-4) answers its OWN status, apart from its payload, and
  # nothing is carried in a flag: 0 read and the fact holds, 1 read and it does not, 2 the read failed. `num` takes a
  # reader's output only when it succeeded and printed a count. The readers: pending, owed, warned, the point before a
  # send, idle's agent list, the tap's count, and the verdict's rows (caught in the comparator).
  num() { local v; v=$("$@") || return 2; case $v in ''|*[!0-9]*) return 2 ;; esac; NUM=$v; }
  settled() { num pending "$1" || return 2; [ "$NUM" = 0 ]; }
  # idle <agent>: the product's structured answer (tmm agent list's JSON), the agent's NAME compared exactly (ruling
  # 285-16 (3): a pattern over the printed list matched another agent's name suffix): 0 its state is idle, 1 it is
  # another of the product's five states (telemetry's derive: running, waiting, idle; projects/exited.rs: starting,
  # exited; a row in scripts/long-echo.test.ts holds this list equal to the product's), 2 the read failed, the
  # answer is not the list, the product says its own observation is not conclusive (hub_rpc.rs roster_with: 'panes'
  # is 'ok' only then; 'failed' or 'absent' means its rows are no reading), the agent is not in it exactly once, or its
  # state is no word of the four.
  idle() { local l; l=$(tmm agent list --project live --output json) || return 2; node -e 'let j; let a; try { j = JSON.parse(require("node:fs").readFileSync(0, "utf8")); a = j.agents; } catch { process.exit(2); } if (j === null || typeof j !== "object" || j.panes !== "ok") process.exit(2); const m = Array.isArray(a) ? a.filter((x) => x !== null && typeof x === "object" && x.name === process.argv[1]) : []; if (m.length !== 1 || !["running", "waiting", "idle", "starting", "exited"].includes(m[0].state)) process.exit(2); process.exit(m[0].state === "idle" ? 0 : 1);' "$1" <<<"$l"; }
  gpane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$1" '$2==w{print $1; exit}'; }
  settled_screen() { local a b; a=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); sleep 1; b=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); [ -n "$a" ] && [ "$a" = "$b" ]; }
  ready() { idle "$1" || return $?; [ ! -e "/work/live/.tmm/agents/$1/starting" ] && settled_screen "$1"; }
  # await <seconds> <what> <store|room|tap> <poll...> (ruling 285-4 (2)): 0 when a poll found the fact; at the deadline the
  # status of the LAST poll: 1 it read and found nothing, 2 its read failed. A failed poll that a later poll replaced is
  # neither an outcome nor a reason: it is counted in again_store, again_room or again_tap, which the cell's line says.
  again_store=0; again_room=0
  await() {
    local t=$1 what=$2 kind=$3 r; shift 3; local end=$((SECONDS + t))
    while :; do
      r=0; "$@" || r=$?
      [ $r = 0 ] && return 0
      [ $SECONDS -ge $end ] && { say "timed out after ${t}s: $what"; return $r; }
      if [ $r = 2 ]; then case $kind in store) again_store=$((again_store + 1)) ;; tap) again_tap=$((${again_tap:-0} + 1)) ;; *) again_room=$((again_room + 1)) ;; esac; fi
      sleep 0.5
    done
  }
  again() { local s=""; [ $again_store = 0 ] || s="$s; store reads asked again $again_store"; [ $again_room = 0 ] || s="$s; room reads asked again $again_room"; [ "${again_tap:-0}" = 0 ] || s="$s; tap reads asked again $again_tap"; printf '%s' "$s"; }
  # THE ONE PLACE that prints a line of a backend's turn or of a cell (ruling 285-5): measured, not measured or timed
  # out, each carries this stage's count of failed polls that a later poll replaced (285-4 (4)).
  say() { ok "$1$(again)"; }
  # Idle again, or not at its deadline: every verdict is for an idle, ready CLI, so a CLI still busy stops its backend.
  pace_secs=300
  pace() { await "$pace_secs" "$1 idle" room idle "$1"; }
  # A reader's status as a word for a cell's line: 'room' or 'store' when its read failed, else the fact's own word.
  gone() { if [ "$1" = 2 ]; then echo "the $2 could not be read"; else echo "$3"; fi; }
  # A pane is ONE word of a closed set, never its text (ruling 258-3 (P2)), as in ctx-echo.
  pane_class() { if grep -qiE 'api key|apikeyhelper|missing environment variable|not set in the login'; then echo no-credential; else echo no-echo; fi; }
  # The store, read only, per LINE (its marker): a row of an earlier line still pending must not answer for this one.
  owed() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ? AND instr(line, ?) > 0").get(process.argv[2],process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  line_settled() { num owed "$1" "$2" || return 2; [ "$NUM" = 0 ]; }
  warned() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND substr(text, 1, length(?)) = ? AND instr(text, ?) > 0").get(process.argv[2],"warn",process.argv[3],process.argv[3],process.argv[4]).n)' "$cfg/state.db" "$1" "$2" "$3"; }
  reported_as() { num warned "$1" "$2" "$3" || return 2; [ "$NUM" != 0 ]; }
  # Board #285, ruling 285-11 (1) as made exact: 'idle after its prompt' is an ORDERED FACT IN THE STORE, never the
  # room's word (the product persists a row before it sets the window's live state the room's idle is derived from).
  # The line's prompt row: a prompt row of the window newer than the point whose stored text is of the line by the
  # comparator's one predicate, its marker or its cell's tag (ruling 285-15 (1); the text is the prompt cut at 1,024
  # characters, the marker at its head). A turn's END, recognised POSITIVELY by the
  # three words the product writes (ruling 285-11 (1), note 218): a 'notif' row of the window whose text is completed
  # (telemetry.rs notification()), failed (record_provider_failure) or interrupted (record_interrupt); a notice of any
  # other text is not an end. THE WINDOW'S NEWEST TURN FACT decides (ruling 285-12 (1)): the comparator's turnWord, the
  # ONE definition, which its verdict mode also reads inside the witness's own read transaction (ruling 285-13 (1)).
  prompt_rows() { node --no-warnings /work/le/long-echo.mjs rows "$cfg/state.db" "$1" "$2" "$3"; }
  prompt_row() { num prompt_rows "$1" "$2" "$3" || return 2; [ "$NUM" != 0 ]; }
  turn_end_word() { node /work/le/long-echo.mjs turn "$cfg/state.db" "$1" "$2" "$3"; }
  # turn_ended <win> <since> <marker>: 0 the window's newest turn fact is an end newer than the line's prompt row (END
  # its word), 1 it is not ('not ended'), 2 the read failed. The word is one of the three or the read is not taken.
  turn_ended() { local v; v=$(turn_end_word "$1" "$2" "$3") || return 2; case $v in completed|failed|interrupted) END=$v; return 0 ;; "") END="not ended"; return 1 ;; *) return 2 ;; esac; }
  # A poll of several reads (the reviewer's precision on 285-4): one read that gave the outcome ends it; else, when any
  # of its reads failed, the poll is not read (2), since the outcome could have been in that read; else nothing (1).
  # A read of the poll that failed before the one that gave the outcome was asked again: counted (285-4 (2) (a)).
  said() { local a=0 b=0; reported_as "$1" unconfirmed "$2" || a=$?; [ $a = 0 ] && return 0; reported_as "$1" undelivered "$2" || b=$?; if [ $b = 0 ]; then [ $a != 2 ] || again_store=$((again_store + 1)); return 0; fi; [ $a = 2 ] || [ $b = 2 ] && return 2; return 1; }
  # Settled, or said (unconfirmed, or undelivered: the door could not type it), whichever comes first.
  done_or_said() { local a=0 b=0; line_settled "$1" "$2" || a=$?; [ $a = 0 ] && return 0; said "$1" "$2" || b=$?; if [ $b = 0 ]; then [ $a != 2 ] || again_store=$((again_store + 1)); return 0; fi; [ $a = 2 ] || [ $b = 2 ] && return 2; return 1; }
  # One fact of a cell's line, from a read made for it (285-4 (3)): FACT yes or no, or 2 when its read failed.
  fact() { local r=0; "$@" || r=$?; [ $r = 2 ] && return 2; if [ $r = 0 ]; then FACT=yes; else FACT=no; fi; }
  point() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT coalesce(max(id), 0) AS n FROM activity").get().n)' "$cfg/state.db"; }
  helper="$cfg/agent-notifications/tmux-mobile-agent-notify"
  tap=/work/le-tap; mkdir -p "$tap" /work/le
  tapped() { grep -q '# long-echo tap$' "$helper"; }
  put_tap() {
    tapped && return 0
    # The path enters the helper in double quotes and sed's replacement raw: a character either would read is refused.
    case "$tap" in *[\|\&\\\"\$\`]*|*$'\n'*) echo "live-check: long-echo: the tap's path holds a character it does not support"; return 1 ;; esac
    # shellcheck disable=SC2016 # the line is the helper's own text, expanded when the helper runs
    sed -i 's|^IFS= read -r payload \|\| true$|&\n[ -n "$payload" ] \&\& printf "%s\\n" "$payload" > "'"$tap"'"/"$now-$$".json # long-echo tap|' "$helper"
    tapped
  }
  # The comparator: the hook's prompt as the product reads it (agent_notifications::prompt_text: a string, or the text
  # parts joined by newlines) against the body as the product types it ('@' as U+FF20 into codex, omp and pi) after its
  # stamp. A prompt's line is known BY CONSTRUCTION (ruling 279-3 (9)): every cell's filler words carry that cell's own
  # tag (t<NN>n<NNNNN>), so a tapped prompt is a piece of THIS line (its marker or its tag), a prompt of ANOTHER cell's
  # line (another tag: a late arrival), or a prompt with no word of the check (a CLI's placeholder, a person). The cells'
  # results go to a file, and the run's end is decided from it by the same module ('end'), so the decision is testable.
  cat > /work/le/long-echo.mjs <<'JS'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
const canon = (s) => s.replace(/\s/gu, '').replaceAll('\uff20', '@');
// The shapes this tool reads, and no others (ruling 279-4 (c), FAIL CLOSED): a payload with no 'prompt' is no prompt
// (a Stop, a notification); a string prompt is its text; an array of parts each an object whose type is absent or
// 'text' with a string text is those texts joined by newlines (empty: no prompt, as the product's prompt_text). ANY
// other prompt, or a file that is not JSON, is UNREADABLE: its cell is not measured.
const UNREADABLE = Symbol('unreadable');
const promptOf = (p) => {
  if (p === null || typeof p !== 'object' || Array.isArray(p)) return UNREADABLE;
  if (!Object.hasOwn(p, 'prompt')) return null;
  const v = p.prompt;
  if (typeof v === 'string') return v;
  if (!Array.isArray(v) || !v.every((x) => x !== null && typeof x === 'object' && (!Object.hasOwn(x, 'type') || x.type === 'text') && typeof x.text === 'string')) return UNREADABLE;
  const t = v.map((x) => x.text).join('\n');
  return t === '' ? null : t;
};
const head = /^\[tmm chat \d{4}-\d\d-\d\d \d\d:\d\d( ctx \d{1,3}%)?\] [^:\n]+: /u;
// No word boundary: a composer that drops a break glues two words (t07n00001t07n00002), and each is still read.
const ANY_TAG = /t(\d\d)n\d{5}|LE279-[a-z]+-\d+-[a-z]+-t(\d\d)/gu;
const tagsOf = (t) => new Set([...t.matchAll(ANY_TAG)].map((m) => m[1] ?? m[2]));
const nums = (t, tag) => [...t.matchAll(new RegExp(`t${tag}n(\\d{5})`, 'gu'))].map((m) => Number(m[1]));
/** THE ONE PREDICATE for 'a prompt of this line' (ruling 285-15 (1)): its marker or its cell's tag; the tag is the two
 * digits the marker ends with when it is not given. The verdict's own prompts, the tap's 'line' mode, the product's
 * prompt row and the turn's line row all ask it. */
const ofLine = (t, marker, tag = /-t(\d\d)$/u.exec(marker)?.[1]) => t.includes(marker) || tagsOf(t).has(tag);
const after = (t) => { const s = t.trimStart(); const m = head.exec(s); return m ? s.slice(m[0].length) : null; };
/** One prompt that is this line's only piece, against the body. A TOOL-TYPED line (ruling 285-6 (6)) has no stamp: its
 * expected text is exactly the bytes the tool sent, so nothing is taken off its head (`stamped` false). */
function one(t, body, tag, stamped = true) {
  const cb = canon(body);
  const rest = stamped ? after(t) : t.trimStart();
  if (rest === null) {
    const at = canon(t).indexOf(cb);
    return at < 0 ? 'other no-stamp' : `other wrapped before ${at} after ${canon(t).length - at - cb.length}`;
  }
  if (rest === body) return t !== t.trimStart() ? 'whole canon leading-blank' : 'whole';
  const cr = canon(rest);
  if (cr === cb) {
    if (rest.replace(/\r\n?/gu, '\n') === body) return 'whole canon line-ends';
    if (rest.replace(/\s+$/u, '') === body.replace(/\s+$/u, '')) return 'whole canon trailing-blank';
    if (rest.split('\n').length !== body.split('\n').length) return 'whole canon wrapped-newline';
    return 'whole canon other-whitespace';
  }
  const n = nums(rest, tag);
  if (cb.startsWith(cr)) return `prefix ${cr.length} of ${cb.length} last word ${n.length ? Math.max(...n) : 0}`;
  if (cb.endsWith(cr)) return 'other suffix';
  if (cb.includes(cr)) return 'other inside';
  if (cr.includes(cb)) return 'other longer';
  return 'other different';
}
/** THE judge of one line's prompts (one or more), whoever calls it: a cell for its own prompts, and the late prompts
 * of one earlier cell together (ruling 285-3 (4): a late repeat is a repeat). */
function judge(own, body, tag, stamped = true) {
  if (own.length === 1) return one(own[0], body, tag, stamped);
  const each = own.map((t) => one(t, body, tag, stamped));
  if (each.every((x) => x.startsWith('whole'))) return `whole ${own.length} times`;
  // A split: DIFFERENT parts of this line, in order, that together are the line (the first after its stamp).
  const ranges = own.map((t) => { const n = nums(t, tag); return n.length ? [Math.min(...n), Math.max(...n)] : null; });
  const apart = ranges.every((r, i) => r && (i === 0 || r[0] > ranges[i - 1][1]));
  const joined = canon(((stamped ? after(own[0]) : null) ?? own[0]) + own.slice(1).join(''));
  return apart && joined === canon(body) ? `split ${own.length} words ${ranges.map((r) => `${r[0]} to ${r[1]}`).join(' ')}` : `other ${own.length} prompts hold its words`;
}
/** The verdict of one cell: its own word, then the prompts of other lines and the stray ones, each its own count, then
 * the late prompts of each EARLIER cell judged together against THAT cell's line (285-2 (5), 285-3 (4)): 'late cell
 * <n> <word>'; a tag no line of this run carries is 'late cell <n> other unknown-cell'. `lines`: the run's lines, by tag:
 * a product-typed line as its text, a tool-typed one as { tool: <its bytes> } (judged with no stamp). */
const lineOf = (v) => (typeof v === 'string' ? [v, true] : [v.tool, false]);
export function verdict(prompts, body, marker, tag, lines = new Map(), stamped = true) {
  const own = prompts.filter((t) => ofLine(t, marker, tag));
  const others = prompts.filter((t) => !own.includes(t) && tagsOf(t).size > 0);
  const foreign = others.length;
  const stray = prompts.length - own.length - foreign;
  // About the TAP, not the hook (ruling 279-5 (c)): whether a prompt reached the hook in a reported cell is not established.
  const v = own.length > 0 ? judge(own, body, tag, stamped) : stray === 0 ? 'the tap holds no prompt' : `the tap holds ${stray} prompts without the line`;
  const groups = new Map();
  for (const t of others) for (const x of tagsOf(t)) if (x !== tag) groups.set(x, [...(groups.get(x) ?? []), t]);
  const late = [...groups].sort(([x], [y]) => Number(x) - Number(y)).map(([x, g]) => {
    if (!lines.has(x)) return `late cell ${Number(x)} other unknown-cell`;
    const [text, st] = lineOf(lines.get(x));
    return `late cell ${Number(x)} ${judge(g, text, x, st)}`;
  });
  return `${v}; prompts of another line ${foreign}; prompts without a word of the check ${stray}${late.map((l) => `; ${l}`).join('')}`;
}
/** A PROMPT, for this tool, is what the product hands its receipt (ruling 285-3 (1)): a payload of the backend's
 * prompt-submit event (the product's own rule per backend, agent_notifications' is_user_prompt_submit: dsh exactly
 * 'UserPromptSubmit', the others that name in any case) whose prompt is not blank. ONE function; the verdict and the
 * witness both call it. Any other event's text is counted on its own and never judged as a line's echo. */
const submits = (backend, e) => (backend === 'dsh' ? e === 'UserPromptSubmit' : typeof e === 'string' && e.toLowerCase() === 'userpromptsubmit');
const textOf = (p) => { const t = promptOf(p); return typeof t === 'string' && t.trim() !== '' ? t : null; };
const promptPayload = (backend, p) => (submits(backend, p.hook_event_name) ? textOf(p) : null);
/** The tapped prompts (by promptPayload), in order, the payloads, how many other events carry text, and how many tapped
 * payloads the tool could not read (of any event). */
const tapped = (dir, backend) => {
  let unreadable = 0;
  const payloads = [];
  const prompts = readdirSync(dir).filter((f) => f.endsWith('.json')).sort().flatMap((f) => {
    let p; let t;
    // Bytes that are not UTF-8 are unreadable too: a lenient decode would turn them into U+FFFD and a prompt.
    try { p = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(readFileSync(`${dir}/${f}`))); t = promptOf(p); } catch { t = UNREADABLE; }
    if (t === UNREADABLE) { unreadable += 1; return []; }
    payloads.push(p);
    const prompt = promptPayload(backend, p);
    return prompt === null ? [] : [prompt];
  });
  const otherText = payloads.filter((p) => promptPayload(backend, p) === null && textOf(p) !== null).length;
  return { prompts, payloads, otherText, unreadable };
};
/** The tap's copy for one cell (ruling 285-2 (1), FAIL CLOSED): every payload the tap holds is copied, and the copy
 * holds exactly the tap's names, or the cell is not measured. An empty tap is the one empty copy. */
export function snapshot(from, to) {
  try {
    const names = readdirSync(from).filter((f) => f.endsWith('.json')).sort();
    mkdirSync(to, { recursive: true });
    for (const n of names) copyFileSync(`${from}/${n}`, `${to}/${n}`);
    const have = readdirSync(to).filter((f) => f.endsWith('.json')).sort();
    return have.length === names.length && have.every((n, i) => n === names[i]) ? 'ok' : 'not-measured snapshot';
  } catch {
    return 'not-measured snapshot';
  }
}
// THE WITNESS (ruling 285-2 (3)), a BOUNDED CROSS-CHECK that the tap saw what the product saw: the tapped payloads the
// product turns into a prompt row (its prompt-submit event, by the backends' own rules: dsh exactly 'UserPromptSubmit',
// the others that name in any case; a prompt not blank) against the window's prompt rows since the cell's send. Rows of
// ours and of a person store the prompt cut at 1,024 characters (and an ellipsis), so they are compared by that text,
// as a multiset; a row the CLI submitted itself stores the backend's rendering, so those are compared by COUNT. A
// mismatch either way disproves that the tap saw what the product saw; a match does NOT establish identity (two
// prompts equal in their first 1,024 characters are one to it).
const cut = (t) => { const c = [...t]; return c.length > 1024 ? `${c.slice(0, 1024).join('')}\u2026` : t; };
export function witness(payloads, rows, backend) {
  const tap = payloads.map((p) => promptPayload(backend, p)).filter((t) => t !== null).map((t) => canon(cut(t)));
  const ours = rows.filter((r) => r.via !== 'cli');
  const cli = rows.length - ours.length;
  const left = [...tap];
  for (const r of ours) {
    const at = left.indexOf(canon(r.text));
    if (at < 0) return `not-measured witness: a prompt row the tap does not hold, of ${rows.length} rows and ${tap.length} tapped prompts`;
    left.splice(at, 1);
  }
  if (left.length !== cli) return `not-measured witness: ${left.length} tapped prompts for ${cli} rows the CLI submitted itself, of ${rows.length} rows`;
  return `the bounded cross-check agrees: texts ${ours.length}, the CLI's own by count ${cli}`;
}
/** A cell's line from its tap: not measured when any payload could not be read, else the verdict. */
// THE AGREEMENT of the tap and the product's outcome for the row, both read after the final pace (ruling 279-5 (b)):
// whole and settled is the measured good case; whole and NOT settled is the forward side failing (its own word, the run
// fails); no prompt of the line in the tap and SETTLED is not measured (the tap missed what the receipt saw); no prompt
// of the line and REPORTED is counted, resting on the product's report (main's receipt settles any echo that holds the
// line or is held in it, so a report says it was handed neither). <outcome>: settled | reported | both | none.
export function cell(dir, body, marker, tag, outcome, backend, lines = new Map(), rows = null) {
  const { prompts, payloads, otherText, unreadable } = tapped(dir, backend);
  if (unreadable > 0) return `not-measured unreadable ${unreadable} payloads`;
  const w = rows ? witness(payloads, rows, backend) : null;
  if (w?.startsWith('not-measured')) return w;
  // A TOOL-TYPED cell (outcome 'tool', ruling 285-6 (6)): no stamp, no delivery row, no settled column; what its tap
  // holds is its fact, the empty tap included ('whole in the tap; idle at the pace' is the driver's to say).
  const tool = outcome === 'tool';
  const v = `${verdict(prompts, body, marker, tag, lines, !tool)}${otherText ? `; other events with text ${otherText}` : ''}${w ? `; ${w}` : ''}`;
  if (tool) return v;
  const word = v.split(';')[0];
  const settled = outcome === 'settled' || outcome === 'both';
  if (word.startsWith('the tap holds')) {
    if (settled) return 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line';
    if (outcome !== 'reported') return 'not-measured no-outcome';
  } else if (word.startsWith('whole') && !settled) return v.replace(word, `${word} not settled`);
  return v;
}
/** The run's end from the cells' file (one line each: 'backend <b>', 'cell <b> <verdict...>', 'not-measured <b> <why>'):
 * FAIL on any prefix, split, other, whole twice or more, not measured, or a backend with no whole cell; else PASS.
 * The counts are said either way, the cells whose tap holds no prompt of the line by their two words. */
export function end(text) {
  const lines = text.split('\n').filter(Boolean);
  const backends = lines.filter((l) => l.startsWith('backend ')).map((l) => l.split(' ')[1]);
  const cells = lines.filter((l) => l.startsWith('cell ')).map((l) => { const [, b, ...v] = l.split(' '); return { b, v: v.join(' ').split(';')[0] }; });
  const not = lines.filter((l) => l.startsWith('not-measured ')).length;
  const unreadable = lines.filter((l) => l.startsWith('not-measured ') && l.includes(' unreadable ')).length;
  const count = (p) => cells.filter((c) => p(c.v)).length;
  const c = {
    whole: count((v) => v === 'whole'), canon: count((v) => v.startsWith('whole canon') && !v.endsWith(' not settled')), twice: count((v) => /^whole \d+ times/u.test(v)),
    prefix: count((v) => v.startsWith('prefix')), split: count((v) => v.startsWith('split')), other: count((v) => v.startsWith('other')),
    none: count((v) => v === 'the tap holds no prompt'), without: count((v) => /^the tap holds \d+ prompts without the line$/u.test(v)),
    unsettled: count((v) => v.endsWith(' not settled')),
  };
  // A whole cell is whole AND settled (ruling 285-2 (4)): 'whole canon … not settled' is not one.
  const empty = backends.filter((b) => !cells.some((x) => x.b === b && (x.v === 'whole' || (x.v.startsWith('whole canon') && !x.v.endsWith(' not settled'))))).length;
  // A late prompt's own verdict (285-2 (5)) counts as any cell's would: only 'whole' passes.
  const lates = lines.filter((l) => l.startsWith('cell ')).flatMap((l) => l.split('; ').filter((x) => x.startsWith('late cell ')).map((x) => x.split(' ').slice(3).join(' ')));
  const lateBad = lates.filter((w) => !w.startsWith('whole') || /^whole \d+ times/u.test(w)).length;
  const fail = c.prefix + c.split + c.other + c.twice + c.unsettled + not + empty + lateBad > 0;
  return { fail, line: `${fail ? 'FAIL' : 'PASS'}: cells ${cells.length}: whole ${c.whole}, whole canon ${c.canon}, whole twice or more ${c.twice}, prefix ${c.prefix}, split ${c.split}, other ${c.other}, whole not settled ${c.unsettled}, the tap holds no prompt ${c.none}, the tap holds prompts without the line ${c.without}; late prompts ${lates.length}, of which not whole ${lateBad}; not measured ${not}, of which a tap the tool could not read ${unreadable}; backends with no whole cell ${empty}` };
}
/** The window's prompt rows since the point that are of the line by the one predicate, oldest first. */
export function promptRows(conn, win, since, marker) {
  return conn.prepare("SELECT id, text FROM activity WHERE win = ? AND kind = 'prompt' AND id > ? ORDER BY id").all(win, since).filter((r) => typeof r.text === 'string' && ofLine(r.text, marker));
}
/** The window's NEWEST turn fact (ruling 285-12 (1)), read on an open connection `conn` (inside the caller's read
 * transaction when it has one): the word of an end (completed, failed, interrupted) when the newest of the window's
 * prompt rows and end rows since the point is that end and it is newer than the line's prompt row (the first prompt row
 * since the point holding the marker); '' when it is not; null when the store holds no prompt row of the line. */
export function turnWord(conn, win, since, marker) {
  const line = promptRows(conn, win, since, marker)[0]?.id ?? null;
  if (line === null) return null;
  const last = conn.prepare("SELECT id, kind, text FROM activity WHERE win = ? AND id > ? AND (kind = 'prompt' OR (kind = 'notif' AND text IN ('completed', 'failed', 'interrupted'))) ORDER BY id DESC LIMIT 1").get(win, since);
  return last && last.kind === 'notif' && last.id > line ? last.text : '';
}
const [mode, a, b, c, d] = process.argv.slice(2);
if (mode === 'body') {
  // body <marker> <tag> <length> <shape>: exactly <length> characters of body (the address and the stamp come on top;
  // the last word may be cut), numbered words carrying the cell's tag, ~100 characters a line for 'many'.
  const len = Number(c); let out = `${a} reply with the single word ok; the rest is numbered filler:`; let k = 0; let col = out.length;
  while (out.length < len) { k += 1; const w = `t${b}n${String(k).padStart(5, '0')}`; const sep = d === 'many' && col > 90 ? '\n' : ' '; col = sep === '\n' ? w.length : col + 1 + w.length; out += sep + w; }
  process.stdout.write(out.slice(0, len));
} else if (mode === 'verdict') {
  // verdict <tap dir> <body file> <marker> <tag> <outcome> <state.db> <window> <since> <backend>: the run's
  // lines so far are the '<marker>.line' and '<marker>.tool' files beside the body file, by the tag their marker ends
  // with. For a tool-typed cell (outcome 'tool') the line also says its turn's end (ruling 285-13 (1)): the witness's
  // prompt rows and the window's newest turn fact are read in ONE read transaction of one connection, so the two
  // cannot disagree about which rows existed; 'not ended at the final read' says what that one snapshot shows and
  // claims no duration (ruling 285-14): how long the cell looked is said only by its wait's own 'timed out' line.
  const [outcome, db, win, since, backend] = process.argv.slice(7);
  const dir = b.slice(0, b.lastIndexOf('/'));
  // A tool-typed cell's line is its '<marker>.tool' file: the bytes the tool sent, judged with no stamp.
  const lines = new Map(readdirSync(dir).flatMap((f) => {
    const m = /-t(\d\d)\.(line|tool)$/u.exec(f);
    if (!m) return [];
    const text = readFileSync(`${dir}/${f}`, 'utf8');
    return [[m[1], m[2] === 'tool' ? { tool: text } : text]];
  }));
  // A store that cannot be read is a cell not measured, by name (ruling 285-3 (2)), never a bare end.
  let rows; let turn = null;
  try {
    const { DatabaseSync } = await import('node:sqlite');
    const conn = new DatabaseSync(db, { readOnly: true });
    conn.exec('BEGIN');
    rows = conn.prepare("SELECT text, via FROM activity WHERE win = ? AND kind = 'prompt' AND id > ? ORDER BY id").all(win, Number(since));
    if (outcome === 'tool') turn = turnWord(conn, win, Number(since), c);
    conn.exec('COMMIT');
  } catch {
    rows = null;
  }
  const v = rows ? cell(a, readFileSync(b, 'utf8'), c, d, outcome, backend, lines, rows) : 'not-measured witness: the prompt rows could not be read';
  process.stdout.write(turn === null || v.startsWith('not-measured') ? v : `${v}; its turn after the prompt: ${turn || 'not ended at the final read'}`);
} else if (mode === 'turn') {
  // turn <state.db> <window> <since> <marker>: the word turnWord gives, '' for none (the shell's turn_ended reads it).
  const { DatabaseSync } = await import('node:sqlite');
  process.stdout.write(`${turnWord(new DatabaseSync(a, { readOnly: true }), b, Number(c), d) ?? ''}\n`);
} else if (mode === 'rows') {
  // rows <state.db> <window> <since> <marker>: how many of the window's prompt rows since the point are of the line.
  const { DatabaseSync } = await import('node:sqlite');
  process.stdout.write(`${promptRows(new DatabaseSync(a, { readOnly: true }), b, Number(c), d).length}\n`);
} else if (mode === 'line') {
  // line <tap dir> <marker> <tag> <backend>: 'yes' when the tap holds a prompt of the line by the one predicate, 'no N'
  // when it holds none (N: its prompts of anything else, ruling 285-16 (2)), 'unreadable N' when a payload could not be
  // read (ruling 285-15 (1): never 'no'); a tap that cannot be listed ends the program non-zero.
  const t = tapped(a, d);
  process.stdout.write(t.unreadable > 0 ? `unreadable ${t.unreadable}\n` : t.prompts.some((p) => ofLine(p, b, c)) ? 'yes\n' : `no ${t.prompts.length}\n`);
} else if (mode === 'snapshot') {
  process.stdout.write(snapshot(a, b));
} else if (mode === 'count') {
  // count <tap dir> <text> <backend>
  process.stdout.write(String(tapped(a, c).prompts.filter((t) => t.includes(b)).length));
} else if (mode === 'end') {
  const r = end(readFileSync(a, 'utf8'));
  process.stdout.write(`${r.line}\n`);
  process.exit(r.fail ? 1 : 0);
} else if (mode === 'self-test') {
  // Inert cases, one per verdict word and each control of ruling 279-3 (8); none of their text may reach the output (a
  // credential-shaped fragment in each).
  const body = 'LE279-self-test-1-one-t07 x sk-INERT279 t07n00001 t07n00002\nt07n00003 t07n00004';
  const late = '[tmm chat 2026-12-12 06:29] human: LE279-self-test-1-one-t06 t06n00001 t06n00002';
  const s = '[tmm chat 2026-12-12 06:30] human: ';
  const tail = (v) => `${v}; prompts of another line 0; prompts without a word of the check 0`;
  const cases = [
    [[`${s}${body}`], tail('whole')], [[`${s}${body}  `], tail('whole canon trailing-blank')], [[`${s}${body.replace('\n', '\r\n')}`], tail('whole canon line-ends')],
    [[`${s}${body.replace('\n', ' ')}`], tail('whole canon wrapped-newline')], [[`\n${s}${body}`], tail('whole canon leading-blank')],
    [[`${s}${body.slice(0, 56)}`], tail('prefix 52 of 73 last word 1')],
    [[`${s}${body.slice(0, 49)}`, body.slice(49)], tail('split 2 words 1 to 1 2 to 4')],
    [[`${s}${body}`, `${s}${body}`], tail('whole 2 times')],
    [[`${s}${body}`, late], 'whole; prompts of another line 1; prompts without a word of the check 0; late cell 6 whole'],
    [[late], 'the tap holds no prompt; prompts of another line 1; prompts without a word of the check 0; late cell 6 whole'],
    // Ruling 285-2 (5): a late prompt is judged against its OWN cell's line; a tag no line carries is its own word.
    [[late.slice(0, -10)], 'the tap holds no prompt; prompts of another line 1; prompts without a word of the check 0; late cell 6 prefix 34 of 43 last word 1'],
    [['[tmm chat 2026-12-12 06:29] human: t05n00001'], 'the tap holds no prompt; prompts of another line 1; prompts without a word of the check 0; late cell 5 other unknown-cell'],
    [['[Pasted text #1 +40 lines]'], tail('the tap holds 1 prompts without the line').replace('check 0', 'check 1')], [[], tail('the tap holds no prompt')],
    [[`${s}x ${body.slice(30)}`], tail('other different')], [[`${s}${body.slice(30)}`], tail('other suffix')], [[body.slice(30)], tail('other no-stamp')],
    [[`<user_query>${s}${body}</user_query>`], tail('other wrapped before 42 after 13')], [[`${s}${body.slice(5, 60)}`], tail('other inside')],
    [[`${s}${body} and more`], tail('other longer')], [[`${s}${body}`, 't07n00002 again'], tail('other 2 prompts hold its words')],
  ];
  let bad = 0;
  const lines = new Map([['06', late.slice(s.length)]]);
  for (const [prompts, want] of cases) { const got = verdict(prompts, body, 'LE279-self-test-1-one-t07', '07', lines); if (got !== want || /INERT|sk-/u.test(got)) { bad += 1; process.stdout.write(`case ${want} differs\n`); } }
  const ends = [
    ['backend a\ncell a whole; x\ncell a the tap holds no prompt; x\n', false], ['backend a\nbackend b\ncell a whole; x\nnot-measured b no-tap\n', true],
    ['backend a\ncell a whole; x\ncell a whole not settled; x\n', true], ['backend a\ncell a whole canon line-ends not settled; x\n', true],
    ['backend a\nbackend b\ncell a whole; x\ncell b the tap holds no prompt; x\n', true], ['backend a\ncell a whole 2 times; x\ncell a whole; x\n', true],
    ['backend a\ncell a prefix 3 of 9 last word 0; x\ncell a whole; x\n', true], ['backend a\ncell a whole canon line-ends; x\n', false],
    ['backend a\ncell a whole; x\nnot-measured a unreadable 1 payloads in its 1500 one line\n', true], ['backend a\ncell a whole; x\nnot-measured a no-outcome after its 8192 one line\n', true],
    ['backend a\ncell a whole; x; late cell 6 whole\n', false], ['backend a\ncell a whole; x; late cell 6 prefix 3 of 9 last word 0\n', true],
    ['backend a\ncell a whole; x; late cell 6 other unknown-cell\n', true], ['backend a\ncell a whole; x\nnot-measured a snapshot in its 1500 one line\n', true],
    ['backend a\ncell a whole; x\ncell a the tap holds no prompt; x; late cell 1 whole 2 times\n', true], ['backend a\ncell a whole; x\nnot-measured a the store could not be read in its 1500 one line\n', true],
  ];
  for (const [text, fail] of ends) if (end(text).fail !== fail) { bad += 1; process.stdout.write(`end ${fail ? 'FAIL' : 'PASS'} differs\n`); }
  // Ruling 285-2 (4): an unsettled whole canon is no whole cell of its backend.
  if (!end('backend a\ncell a whole canon line-ends not settled; x\n').line.endsWith('backends with no whole cell 1')) { bad += 1; process.stdout.write('end no whole cell differs\n'); }
  if (!end('backend a\ncell a whole; x; late cell 6 prefix 3 of 9 last word 0\n').line.includes('late prompts 1, of which not whole 1')) { bad += 1; process.stdout.write('end late count differs\n'); }
  // Ruling 285-2 (1): the copy fails closed: a payload it cannot copy, a tap it cannot read, a copy that holds another file.
  const snaps = [[[], [], 'ok'], [['a.json', 'b.json'], [], 'ok'], [['x.json/'], [], 'not-measured snapshot'], [null, [], 'not-measured snapshot'], [['a.json'], ['old.json'], 'not-measured snapshot']];
  for (const [from, there, want] of snaps) {
    const d = mkdtempSync(`${tmpdir()}/le285-`);
    if (from) { mkdirSync(`${d}/tap`); for (const f of from) { if (f.endsWith('/')) mkdirSync(`${d}/tap/${f}`); else writeFileSync(`${d}/tap/${f}`, '{}'); } }
    mkdirSync(`${d}/to`); for (const f of there) writeFileSync(`${d}/to/${f}`, '{}');
    const got = snapshot(`${d}/tap`, `${d}/to`);
    rmSync(d, { recursive: true, force: true });
    if (got !== want) { bad += 1; process.stdout.write(`snapshot ${want} differs\n`); }
  }
  // Ruling 285-2 (3): the witness, a bounded cross-check, both directions and the CLI's own rows by count.
  const sub = (prompt, e = 'UserPromptSubmit') => ({ hook_event_name: e, prompt });
  const longer = `${s}${'w '.repeat(700)}`;
  const witnesses = [
    [[sub('p one')], [{ text: 'p one', via: 'app' }], 'codex', 'the bounded cross-check agrees: texts 1, the CLI\'s own by count 0'],
    [[sub('p one', 'userpromptsubmit')], [{ text: 'p one', via: 'local' }], 'claude', 'the bounded cross-check agrees: texts 1, the CLI\'s own by count 0'],
    [[sub('p one', 'userpromptsubmit')], [{ text: 'p one', via: 'app' }], 'dsh', 'not-measured witness: a prompt row the tap does not hold, of 1 rows and 0 tapped prompts'],
    [[sub('p one')], [], 'codex', 'not-measured witness: 1 tapped prompts for 0 rows the CLI submitted itself, of 0 rows'],
    [[sub('a background notice')], [{ text: 'its own rendering', via: 'cli' }], 'claude', 'the bounded cross-check agrees: texts 0, the CLI\'s own by count 1'],
    [[sub(longer)], [{ text: `${[...longer].slice(0, 1024).join('')}\u2026`, via: 'app' }], 'codex', 'the bounded cross-check agrees: texts 1, the CLI\'s own by count 0'],
    [[sub('p one'), { hook_event_name: 'Stop' }, sub('   ')], [{ text: 'p one', via: 'app' }], 'omp', 'the bounded cross-check agrees: texts 1, the CLI\'s own by count 0'],
    [[sub('p one')], [{ text: 'p two', via: 'app' }], 'pi', 'not-measured witness: a prompt row the tap does not hold, of 1 rows and 1 tapped prompts'],
  ];
  for (const [payloads, rows, backend, want] of witnesses) { const got = witness(payloads, rows, backend); if (got !== want) { bad += 1; process.stdout.write(`witness ${want} differs\n`); } }
  // Ruling 279-4 (b), (c): a tap file the tool cannot read makes its cell not measured, whatever else the tap holds.
  const taps = [
    [['{"prompt": "x" sk-INERT279'], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: [{ type: null, text: 'x' }] })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: [{ type: 7, text: 'x' }] })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: null })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: { text: 'x' } }), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ hook_event_name: 'Stop' }), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: [{ type: 'text', text: `${s}${body}` }] })], tail('whole')],
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: [{ text: `${s}${body}` }] })], tail('whole')],
    [[Buffer.from([0x7b, 0x22, 0x70, 0x72, 0x6f, 0x6d, 0x70, 0x74, 0x22, 0x3a, 0x22, 0xff, 0x22, 0x7d])], 'not-measured unreadable 1 payloads'],
    // The table of four (279-5 (b)), and the outcome the wait cannot have left (none).
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], tail('whole'), 'settled'], [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], tail('whole'), 'both'],
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], tail('whole not settled'), 'reported'],
    [[], 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line', 'settled'],
    [[JSON.stringify({ hook_event_name: 'Stop' })], 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line', 'both'],
    [[], tail('the tap holds no prompt'), 'reported'], [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: 'a person typed this' })], tail('the tap holds 1 prompts without the line').replace('check 0', 'check 1'), 'reported'],
    [[], 'not-measured no-outcome', 'none'],
    // Ruling 285-3 (1): the line in a Stop payload only is no prompt (the product never hands it to the receipt), counted
    // on its own; beside the same line in a submit payload, the submit is whole and the Stop is counted.
    [[JSON.stringify({ hook_event_name: 'Stop', prompt: `${s}${body}` })], `${tail('the tap holds no prompt')}; other events with text 1`, 'reported'],
    [[JSON.stringify({ hook_event_name: 'Stop', prompt: `${s}${body}` })], 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line', 'settled'],
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` }), JSON.stringify({ hook_event_name: 'Stop', prompt: `${s}${body}` })], `${tail('whole')}; other events with text 1`, 'settled'],
    // Ruling 285-3 (4): one earlier cell's whole line arriving twice during a later cell is a repeat.
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: late }), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: late })], 'the tap holds no prompt; prompts of another line 2; prompts without a word of the check 0; late cell 6 whole 2 times', 'reported'],
  ];
  {
    const d = mkdtempSync(`${tmpdir()}/le285-`);
    writeFileSync(`${d}/0.json`, JSON.stringify(sub(`${s}${body}`)));
    const agrees = cell(d, body, 'LE279-self-test-1-one-t07', '07', 'settled', 'codex', lines, [{ text: `${s}${body}`, via: 'app' }]);
    const differs = cell(d, body, 'LE279-self-test-1-one-t07', '07', 'settled', 'codex', lines, []);
    rmSync(d, { recursive: true, force: true });
    if (agrees !== `${tail('whole')}; the bounded cross-check agrees: texts 1, the CLI's own by count 0`) { bad += 1; process.stdout.write('cell witness agrees differs\n'); }
    if (differs !== 'not-measured witness: 1 tapped prompts for 0 rows the CLI submitted itself, of 0 rows') { bad += 1; process.stdout.write('cell witness differs differs\n'); }
  }
  // Ruling 285-6 (6): a TOOL-TYPED cell, judged with no stamp against the bytes the tool sent; no settled column, and
  // an empty tap is its fact, never 'no-outcome'; a late tool line is judged with no stamp too.
  {
    const lateTool = 'LE279-self-test-1-one-t06 t06n00001 t06n00002';
    const toolLines = new Map([['06', { tool: lateTool }]]);
    const tools = [
      // A difference the judge forgives is SAID (ruling 285-11 (3)): a leading blank on a tool line is its own word.
      [[body], tail('whole')], [[`${body}  `], tail('whole canon trailing-blank')], [[`\n ${body}`], tail('whole canon leading-blank')], [[`${s}${body}`], tail('other longer')],
      [[body.slice(0, 50)], tail('prefix 46 of 73 last word 1')], [[], tail('the tap holds no prompt')],
      [[lateTool], 'the tap holds no prompt; prompts of another line 1; prompts without a word of the check 0; late cell 6 whole'],
      [[`${s}${lateTool}`], 'the tap holds no prompt; prompts of another line 1; prompts without a word of the check 0; late cell 6 other longer'],
    ];
    for (const [prompts, want] of tools) {
      const d = mkdtempSync(`${tmpdir()}/le285-`);
      prompts.forEach((p, i) => writeFileSync(`${d}/${i}.json`, JSON.stringify(sub(p))));
      const got = cell(d, body, 'LE279-self-test-1-one-t07', '07', 'tool', 'codex', toolLines);
      rmSync(d, { recursive: true, force: true });
      if (got !== want || /INERT|sk-/u.test(got)) { bad += 1; process.stdout.write(`tool ${want} differs\n`); }
    }
  }
  for (const [files, want, outcome = 'settled'] of taps) {
    const d = mkdtempSync(`${tmpdir()}/le279-`);
    files.forEach((f, i) => writeFileSync(`${d}/${i}.json`, f));
    const got = cell(d, body, 'LE279-self-test-1-one-t07', '07', outcome, 'codex', lines);
    rmSync(d, { recursive: true, force: true });
    if (got !== want || /INERT|sk-/u.test(got)) { bad += 1; process.stdout.write(`tap ${want} differs\n`); }
  }
  process.stdout.write(bad ? `self-test ${bad} differ\n` : 'self-test ok\n');
  process.exit(bad ? 1 : 0);
}
JS
  # Every 'not measured', at any level, is a line of the cells' file, and the end fails on it (ruling 279-3 (3)).
  # The count of failed polls a later poll replaced (285-4 (4)) is on EVERY printed line of a stage, a not-measured one
  # too, where it is printed; the cells' file, which the end parses, keeps the word alone.
  not_measured() { echo "not-measured $1 $2" >> "$cells"; verdict_line "$1" "not-measured $2"; }
  verdict_line() { say "$1 ($($1 --version 2>&1 | head -1)): $2"; }
