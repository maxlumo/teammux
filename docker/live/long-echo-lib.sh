  # EVERY FIGURE at the top of this file and of long-echo-b.sh is EXPORTED WHERE IT IS DEFINED (#285 step B (5), ruling
  # 285-26 (1)): run_cell's child is a new shell that reads only what is exported, so no figure is defined without it
  # (a source row holds the rule; a row runs the real child on every road with no export added).
  # Board #285 (ruling 285-6 (a)): the readers, the comparator and the print lines of long-echo, moved out of
  # long-echo.sh byte for byte; long-echo.sh reads this file where they were.
  # The check's own prefix (#285 step B (5)): the filter passes only lines that begin with the check's own.
  ok() { echo "live-check: $check: $1"; }; bad() { echo "live-check: $check: FAIL ($1)"; rc=1; }
  # EVERY reader of the store or the room (rulings 285-3 (2), 285-4) answers its OWN status, apart from its payload, and
  # nothing is carried in a flag: 0 read and the fact holds, 1 read and it does not, 2 the read failed. `num` takes a
  # reader's output only when it succeeded and printed a count. The readers: the point before a send, the message's
  # outcome (outcome_of), idle's agent list, the tap's count, and the verdict's facts (caught in the comparator).
  num() { local v; v=$("$@") || return 2; case $v in ''|*[!0-9]*) return 2 ;; esac; NUM=$v; }
  # await <seconds> <what> <store|room|tap> <poll...> (ruling 285-4 (2)): 0 when a poll found the fact; at the deadline the
  # status of the LAST poll: 1 it read and found nothing, 2 its read failed. A failed poll that a later poll replaced is
  # neither an outcome nor a reason: it is counted in again_store, again_room or again_tap, which the cell's line says.
  export again_store=0 again_room=0
  await() {
    local t=$1 what=$2 kind=$3 r; shift 3; local end=$((SECONDS + t))
    while :; do
      r=0; "$@" || r=$?
      [ $r = 0 ] && return 0
      [ $SECONDS -ge $end ] && { say "timed out after ${t} s: $what"; return $r; }
      if [ $r = 2 ]; then case $kind in store) again_store=$((again_store + 1)) ;; tap) again_tap=$((${again_tap:-0} + 1)) ;; *) again_room=$((again_room + 1)) ;; esac; fi
      sleep 0.5
    done
  }
  again() { local s=""; [ $again_store = 0 ] || s="$s; store reads asked again $again_store"; [ $again_room = 0 ] || s="$s; room reads asked again $again_room"; [ "${again_tap:-0}" = 0 ] || s="$s; tap reads asked again $again_tap"; printf '%s' "$s"; }
  # THE ONE PLACE that prints a line of a backend's turn or of a cell (ruling 285-5): measured, not measured or timed
  # out, each carries this stage's count of failed polls that a later poll replaced (285-4 (4)).
  say() { ok "$1$(again)"; }
  # Idle again, or not at its deadline: every verdict is for an idle, ready CLI, so a CLI still busy stops its backend.
  export pace_secs=300
  pace() { await "$pace_secs" "$1 idle" room idle "$1"; }
  # A reader's status as a word for a cell's line: 'room' or 'store' when its read failed, else the fact's own word.
  gone() { if [ "$1" = 2 ]; then echo "the $2 could not be read"; else echo "$3"; fi; }
  # A pane is ONE word of a closed set, never its text (ruling 258-3 (P2)), as in ctx-echo.
  pane_class() { if grep -qiE 'api key|apikeyhelper|missing environment variable|not set in the login'; then echo no-credential; else echo no-echo; fi; }
  # Board #285, ruling 285-11 (1) as made exact: 'idle after its prompt' is an ORDERED FACT IN THE STORE, never the
  # room's word (the product persists a row before it sets the window's live state the room's idle is derived from).
  # The line's prompt row: a prompt row of the window newer than the point whose stored text is of the line by the
  # comparator's one predicate, its marker or its cell's tag (ruling 285-15 (1); the text is the prompt cut at 1,024
  # characters, the marker at its head). A turn's END, recognised POSITIVELY by the
  # three words the product writes (ruling 285-11 (1), note 218): a 'notif' row of the window whose text is completed
  # (telemetry.rs notification()), failed (record_provider_failure) or interrupted (record_interrupt); a notice of any
  # other text is not an end. THE WINDOW'S NEWEST TURN FACT decides (ruling 285-12 (1)): the comparator's turnWord, the
  # ONE definition, which its verdict mode also reads inside the witness's own read transaction (ruling 285-13 (1)).
  prompt_rows() { node --no-warnings /work/le/long-echo.mjs rows "$cfg/state.db" "$session" "$1" "$2" "$3"; }
  prompt_row() { num prompt_rows "$1" "$2" "$3" || return 2; [ "$NUM" != 0 ]; }
  turn_end_word() { node /work/le/long-echo.mjs turn "$cfg/state.db" "$session" "$1" "$2" "$3"; }
  # Board #285, ruling 285-17: a product-typed line's facts in the store are of ITS MESSAGE, read by the id the post
  # answered (post), never decided from an absence. outcome_of <win> <since> <message id> <marker>: 0 an OUTCOME (its
  # exact receipt or a report of it; LAST says which: receipt | report), 1 none yet (LAST: pending, a pending row and no
  # outcome; none, no fact of the message), 2 the read failed. One read transaction, the comparator's storeFacts.
  outcome_of() { local v; v=$(node /work/le/long-echo.mjs outcome "$cfg/state.db" "$session" "$1" "$2" "$3" "$4") || return 2; case $v in receipt|report) LAST=$v; return 0 ;; pending|none) LAST=$v; return 1 ;; *) return 2 ;; esac; }
  # post <agent> <file>: the line posted to the agent through the room; MSG the message id from the post's OWN answer
  # (ruling 285-17 (1): the command ended with success, its whole stdout parses, and it holds a non-empty id string;
  # stderr is not read). 2 when the body could not be read or is empty: then NOTHING is posted (a line that is not the
  # cell's is never sent); 3 when the post failed; 1 when its answer gave no id.
  post() { local body out; body=$(cat "$2") || return 2; [ -n "$body" ] || return 2; out=$(tmm send --project live --output json "@$1 $body" 2>/dev/null) || return 3; MSG=$(node -e 'let j; try { j = JSON.parse(require("node:fs").readFileSync(0, "utf8")); } catch { process.exit(1); } if (j === null || typeof j !== "object" || typeof j.id !== "string" || j.id === "") process.exit(1); process.stdout.write(j.id);' <<<"$out") || return 1; }
  # post's status as the cell's words (ruling 285-19 (3)), each apart: the body not read (nothing posted), the post
  # failed, the post answered no id.
  posted() { case $1 in 2) echo "the body could not be read, so nothing was posted" ;; 3) echo "the post failed" ;; *) echo "the post answered no id" ;; esac; }
  # The live project's session, the scope of every fact of the store (the rows are the session's and the window's).
  live_session() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});const r=d.prepare("SELECT session FROM projects WHERE name = ?").all("live");if(r.length!==1||!r[0].session)process.exit(1);process.stdout.write(r[0].session)' "$cfg/state.db"; }
  # turn_ended <win> <since> <marker>: 0 the window's newest turn fact is an end newer than the line's prompt row (END
  # its word), 1 it is not ('not ended'), 2 the read failed. The word is one of the three or the read is not taken.
  turn_ended() { local v; v=$(turn_end_word "$1" "$2" "$3") || return 2; case $v in completed|failed|interrupted) END=$v; return 0 ;; "") END="not ended"; return 1 ;; *) return 2 ;; esac; }
  point() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT coalesce(max(id), 0) AS n FROM activity").get().n)' "$cfg/state.db"; }
  export helper="$cfg/agent-notifications/tmux-mobile-agent-notify"
  export tap=/work/le-tap; mkdir -p "$tap" /work/le
  tapped() { grep -q '# long-echo tap$' "$helper"; }
  put_tap() {
    tapped && return 0
    # The path enters the helper in double quotes and sed's replacement raw: a character either would read is refused.
    case "$tap" in *[\|\&\\\"\$\`]*|*$'\n'*) bad "the tap's path holds a character it does not support"; return 1 ;; esac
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
/** An activity row's delivery refs by the product's own contract (telemetry.rs delivery_refs, ruling 285-17 (4)):
 * exactly '' is no refs (the writer's spelling of none); anything else must decode as the JSON array of DeliveryRef (an
 * object with an integer id, a string msg when present, an integer behind when present; other members are ignored, as
 * serde ignores them); what does not is UNREAD (null), never 'no refs'. */
export function refsOf(text) {
  if (text === '') return [];
  let v;
  try { v = JSON.parse(text); } catch { return null; }
  const one = (r) => r !== null && typeof r === 'object' && !Array.isArray(r) && Number.isSafeInteger(r.id)
    && (!Object.hasOwn(r, 'msg') || typeof r.msg === 'string') && (!Object.hasOwn(r, 'behind') || Number.isSafeInteger(r.behind));
  return Array.isArray(v) && v.every(one) ? v : null;
}
// The product's feed row for an undelivered line (telemetry.rs: 'undelivered (<reason>): <the line, cut at 160>'),
// matched from the row's START through its closing bracket; the size sentence is WriteFailed::TooLong's own text.
const UNDELIVERED = /^undelivered \((.*?)\): /su;
const SIZE = /^too long to type as one line: its command is (\d+) bytes; the limit is (\d+)$/u;
/** The marker as a whole token: another cell's marker that begins with it is not it. */
const holds = (t, marker) => /^[A-Za-z0-9-]+$/u.test(marker) && new RegExp(`(^|[^A-Za-z0-9-])${marker}($|[^A-Za-z0-9-])`, 'u').test(t);
/** THE FOUR FACTS of one message (ruling 285-17 (3), (4), note 338), read on `conn` inside the caller's ONE read
 * transaction, all of the session's window since the point: P a pending row of the message id; R its exact receipt (a
 * prompt row whose refs hold a ref with msg EQUAL to the id); U an unconfirmed report (a warn row 'unconfirmed: ...'
 * whose refs hold the id); D the undelivered report, tied BY MARKER (the feed row carries no refs: a named limit):
 * none | size (its two figures) | other. A row whose refs do not decode makes the facts UNREAD. */
export function storeFacts(conn, session, win, since, msg, marker) {
  const pending = conn.prepare('SELECT count(*) AS n FROM deliveries WHERE session = ? AND win = ? AND msg_id = ?').get(session, win, msg).n > 0;
  const rows = conn.prepare("SELECT kind, text, deliveries FROM activity WHERE session = ? AND win = ? AND id > ? AND kind IN ('prompt', 'warn') ORDER BY id").all(session, win, since);
  const f = { pending, receipt: false, unconfirmed: false, undelivered: { kind: 'none' } };
  for (const r of rows) {
    const refs = refsOf(r.deliveries);
    if (refs === null) return { unread: 'the delivery refs of a row' };
    const ours = refs.some((x) => x.msg === msg);
    if (r.kind === 'prompt') { f.receipt ||= ours; continue; }
    if (r.text.startsWith('unconfirmed: ') && ours) f.unconfirmed = true;
    const u = UNDELIVERED.exec(r.text);
    if (u && holds(r.text.slice(u[0].length), marker)) {
      const z = SIZE.exec(u[1]);
      if (z) f.undelivered = { kind: 'size', n: z[1], l: z[2] };
      else if (f.undelivered.kind === 'none') f.undelivered = { kind: 'other' };
    }
  }
  return f;
}
const yn = (x) => (x ? 'yes' : 'no');
/** The four facts as printed, apart, before the word. */
export const factsLine = (f) => `pending ${yn(f.pending)}; receipt ${yn(f.receipt)}; unconfirmed ${yn(f.unconfirmed)}; undelivered ${f.undelivered.kind === 'size' ? `door refused ${f.undelivered.n} ${f.undelivered.l}` : f.undelivered.kind === 'other' ? 'another reason' : 'none'}`;
/** THE SETTLEMENT WORD, a total table over the four facts (ruling 285-17 (6) as confirmed, notes 344, 346): the
 * conflicts that hold, each by name in a fixed order, or the word and whether it is measured. */
export function settlement(f) {
  const size = f.undelivered.kind === 'size'; const und = f.undelivered.kind !== 'none';
  const conflicts = [
    f.pending && f.receipt && 'a pending row beside a receipt',
    f.pending && und && 'a pending row beside an undelivered report',
    f.receipt && und && 'a receipt and an undelivered report',
    f.unconfirmed && size && 'an unconfirmed report beside a size refusal',
  ].filter(Boolean);
  if (conflicts.length > 0) return { conflicts, word: null, measured: false };
  const door = size ? `door refused: its command is ${f.undelivered.n} bytes; the limit ${f.undelivered.l}` : '';
  const word = f.receipt ? (f.unconfirmed ? 'receipt read; reported unconfirmed beside it (a late echo)' : 'receipt read')
    : f.pending ? (f.unconfirmed ? 'reported unconfirmed, its row still pending' : 'a pending row and no outcome')
      : f.unconfirmed ? (und ? 'reported unconfirmed and undelivered: another reason (no order inferred)' : 'reported unconfirmed; no pending row')
        : size ? door : und ? 'reported undelivered: another reason' : 'no pending row, no receipt, no report';
  return { conflicts, word, measured: !['a pending row and no outcome', 'no pending row, no receipt, no report'].includes(word) };
}
/** A cell's line from its tap and, for a product-typed line, the four store facts of its message (ruling 285-17 (7)):
 * not measured when a payload could not be read or the witness disagrees. PRECEDENCE, written once: an unread fact; then
 * EVERY conflict that holds, named, the store's and the tap's ('refused and the tap holds a prompt of the line': a size
 * refusal with a prompt of the line in the tap, whether or not a receipt exists), with the facts; then a not-measured
 * store word; then, with the RECEIPT, the judge's word stands ('whole' is settled) and a tap with no prompt of the line
 * is 'tap-missed: receipt read and the tap holds no prompt of its line'; without it, a whole word is '<word> not
 * settled' (it fails the end, 285-2 (4)) and the tap's other words stay. `store`: 'tool' for a tool-typed line (no store
 * word), else the facts. */
export function cell(dir, body, marker, tag, store, backend, lines = new Map(), rows = null) {
  const { prompts, payloads, otherText, unreadable } = tapped(dir, backend);
  // The tap's own unread state is FIRST, by name (note 389 (B)): the tap's conflict cannot be decided either way; the
  // store's four facts are printed beside it, so a size refusal read in the store is not lost from the line.
  if (unreadable > 0) return `not-measured unreadable ${unreadable} payloads${store !== 'tool' && !store.unread ? `; ${factsLine(store)}` : ''}`;
  const w = rows ? witness(payloads, rows, backend) : null;
  const unwitnessed = w?.startsWith('not-measured') ?? false;
  // A TOOL-TYPED cell (ruling 285-6 (6)): no stamp, no delivery row, no store word; what its tap holds is its fact.
  const tool = store === 'tool';
  const v = `${verdict(prompts, body, marker, tag, lines, !tool)}${otherText ? `; other events with text ${otherText}` : ''}${w ? `; ${w}` : ''}`;
  if (tool) return unwitnessed ? w : v;
  if (store.unread) return `not-measured the store could not be read: ${store.unread}`;
  const s = settlement(store); const facts = factsLine(store);
  const word = v.split(';')[0];
  const inTap = !word.startsWith('the tap holds');
  const names = [...s.conflicts, ...(store.undelivered.kind === 'size' && inTap ? ['refused and the tap holds a prompt of the line'] : [])];
  // Every conflict is named before anything else that is not measured, a witness that disagrees included (ruling 285-19
  // (1)): both facts are printed, the tap's whole verdict (its judge's word, the witness's words) and the store's facts.
  if (names.length > 0) return `not-measured conflict: ${names.join(' and ')}; ${v}; ${facts}`;
  // A disagreeing witness with no conflict: its sentence, the four facts beside it (ruling 285-20 (2)).
  if (unwitnessed) return `${w}; ${facts}`;
  if (!s.measured) return `not-measured ${s.word}; ${facts}`;
  if (store.receipt) return inTap ? `${v}; ${facts}; ${s.word}` : `not-measured tap-missed: receipt read and the tap holds no prompt of its line; ${facts}`;
  return `${word.startsWith('whole') ? v.replace(word, `${word} not settled`) : v}; ${facts}; ${s.word}`;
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
  // A size refusal is a MEASURED product outcome (ruling 285-17 (8)): counted under its own word; it fails nothing.
  const refused = lines.filter((l) => l.startsWith('cell ') && l.includes('; door refused: its command is ')).length;
  // A whole cell is whole AND settled (ruling 285-2 (4)): 'whole canon … not settled' is not one.
  const empty = backends.filter((b) => !cells.some((x) => x.b === b && (x.v === 'whole' || (x.v.startsWith('whole canon') && !x.v.endsWith(' not settled'))))).length;
  // A late prompt's own verdict (285-2 (5)) counts as any cell's would: only 'whole' passes.
  const lates = lines.filter((l) => l.startsWith('cell ')).flatMap((l) => l.split('; ').filter((x) => x.startsWith('late cell ')).map((x) => x.split(' ').slice(3).join(' ')));
  const lateBad = lates.filter((w) => !w.startsWith('whole') || /^whole \d+ times/u.test(w)).length;
  const fail = c.prefix + c.split + c.other + c.twice + c.unsettled + not + empty + lateBad > 0;
  return { fail, line: `${fail ? 'FAIL' : 'PASS'}: cells ${cells.length}: whole ${c.whole}, whole canon ${c.canon}, whole twice or more ${c.twice}, prefix ${c.prefix}, split ${c.split}, other ${c.other}, whole not settled ${c.unsettled}, the tap holds no prompt ${c.none}, the tap holds prompts without the line ${c.without}, door refused ${refused}; late prompts ${lates.length}, of which not whole ${lateBad}; not measured ${not}, of which a tap the tool could not read ${unreadable}; backends with no whole cell ${empty}` };
}
/** STEP B's CLOSE (rulings 285-21 (1), 285-23 (1)(a), 285-24 (A)): EVERY line of the cells' file parsed WHOLE against
 * a closed form; ANY line that is none of them fails the close, an EMPTY line included (only the file's own last line
 * ending is not a line). The forms: 'plan <N> <backend> <length> <one|many> <product|under|paste|keys> <yes|no>'; 'skip
 * <why>'; 'late <N>'; 'ledger <N> start|done|not-started'; 'ledger <N> claim <K> <measured|not-measured> <K>
 * <finished|code-R>'; 'cell <backend> <rest>' and 'not-measured <backend> <rest>' (a non-empty rest, never parsed);
 * 'enter <backend> <NN> <none|late|typed|unmeasured>'. THEN ONE BOUND, called that: per backend, the number of
 * first-attempt records (measured or not measured) EQUALS the number of planned cells. Each line acts alone, with no
 * order and no state: a not-measured record fails the run; a claim whose end is not 'finished' fails it by name ('cell
 * N ended with exit R', note 469); a late write fails it; a second skip of one reason fails it; a not-started line is
 * counted; plan, cell and enter lines are counted; start and done are admitted. NOT CHECKED (the cap, ruling 285-24 (A)): the order of records,
 * duplicates of a ledger claim, whether a flagged cell has its decision (the decision's own printed line is its
 * evidence). */
const FORMS = [
  /^plan [1-9]\d* [a-z]+ [1-9]\d* (one|many) (product|under|paste|keys) (yes|no)$/u,
  /^skip \S.*$/u,
  /^late \S+$/u,
  /^ledger [1-9]\d* (start|done|not-started)$/u,
  /^ledger [1-9]\d* claim \d+ (measured|not-measured) \d+ (finished|code-\d+)$/u,
  /^(cell|not-measured) [a-z]+ \S.*$/u,
  /^enter [a-z]+ \d\d (none|late|typed|unmeasured)$/u,
];
export function close(text) {
  const bad = [];
  const lines = text.endsWith('\n') ? text.slice(0, -1).split('\n') : text.split('\n');
  const planned = new Map(); const firsts = new Map(); const skips = [];
  let measured = 0; let not = 0; let decisions = 0; let unstarted = 0;
  for (const l of text === '' ? [] : lines) {
    if (!FORMS.some((re) => re.test(l))) { bad.push(`an invalid line ${JSON.stringify(l.slice(0, 60))}`); continue; }
    const w = l.split(' ');
    if (w[0] === 'plan') planned.set(w[2], (planned.get(w[2]) ?? 0) + 1);
    else if (w[0] === 'skip') { if (skips.includes(l)) bad.push('a skip declared twice'); skips.push(l); }
    else if (w[0] === 'late') bad.push(`cell ${w[1]} wrote records after its frame was closed`);
    else if (w[0] === 'cell' || w[0] === 'not-measured') { firsts.set(w[1], (firsts.get(w[1]) ?? 0) + 1); if (w[0] === 'cell') measured += 1; else not += 1; }
    else if (w[0] === 'enter') decisions += 1;
    else if (w[2] === 'not-started') unstarted += 1;
    else if (w[2] === 'claim' && w[6] !== 'finished') bad.push(`cell ${w[1]} ended with exit ${w[6].slice(5)}`);
  }
  for (const b of new Set([...planned.keys(), ...firsts.keys()])) {
    const p = planned.get(b) ?? 0; const f = firsts.get(b) ?? 0;
    if (p !== f) bad.push(`the bound: ${b} has ${f} first-attempt records for ${p} planned cells`);
  }
  const P = [...planned.values()].reduce((x, y) => x + y, 0);
  const fail = bad.length > 0 || not > 0 || P === 0;
  return { fail, bad, line: `${fail ? 'FAIL' : 'PASS'}: planned ${P}, not started by the budget ${unstarted}, first-attempt records ${measured + not} (measured ${measured}, not measured ${not}), skipped by design ${skips.length}, extra Enter decision lines ${decisions}; the bound: per backend the first-attempt records equal the planned cells; not checked: their order, duplicate ledger claims, a flagged cell's decision${bad.length ? `; the ledger: ${bad.join('; ')}` : ''}` };
}
/** The window's prompt rows since the point that are of the line by the one predicate, oldest first. */
export function promptRows(conn, session, win, since, marker) {
  return conn.prepare("SELECT id, text FROM activity WHERE session = ? AND win = ? AND kind = 'prompt' AND id > ? ORDER BY id").all(session, win, since).filter((r) => typeof r.text === 'string' && ofLine(r.text, marker));
}
/** The window's NEWEST turn fact (ruling 285-12 (1)), read on an open connection `conn` (inside the caller's read
 * transaction when it has one): the word of an end (completed, failed, interrupted) when the newest of the window's
 * prompt rows and end rows since the point is that end and it is newer than the line's prompt row (the first prompt row
 * since the point holding the marker); '' when it is not; null when the store holds no prompt row of the line. */
export function turnWord(conn, session, win, since, marker) {
  const line = promptRows(conn, session, win, since, marker)[0]?.id ?? null;
  if (line === null) return null;
  const last = conn.prepare("SELECT id, kind, text FROM activity WHERE session = ? AND win = ? AND id > ? AND (kind = 'prompt' OR (kind = 'notif' AND text IN ('completed', 'failed', 'interrupted'))) ORDER BY id DESC LIMIT 1").get(session, win, since);
  return last && last.kind === 'notif' && last.id > line ? last.text : '';
}
const [mode, a, b, c, d] = process.argv.slice(2);
if (mode === 'body') {
  // body <marker> <tag> <length> <shape>: exactly <length> characters of body (the address and the stamp come on top;
  // the last word may be cut), numbered words carrying the cell's tag, ~100 characters a line for 'many'. A length
  // below the marker's is refused by name (#285, ruling 285-43 (5)): the body always holds its marker whole.
  if (!(Number(c) >= a.length)) { process.stderr.write(`the length ${c} is below the marker's ${a.length}\n`); process.exit(2); }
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
  const [outcome, db, win, since, backend, session] = process.argv.slice(7);
  const dir = b.slice(0, b.lastIndexOf('/'));
  // A tool-typed cell's line is its '<marker>.tool' file: the bytes the tool sent, judged with no stamp.
  const lines = new Map(readdirSync(dir).flatMap((f) => {
    const m = /-t(\d\d)\.(line|tool)$/u.exec(f);
    if (!m) return [];
    const text = readFileSync(`${dir}/${f}`, 'utf8');
    return [[m[1], m[2] === 'tool' ? { tool: text } : text]];
  }));
  // A store that cannot be read is a cell not measured, by name (ruling 285-3 (2)), never a bare end.
  // A product-typed cell (outcome 'msg:<id>', ruling 285-17 (3)): the four facts of its message are read in the SAME
  // transaction as the witness's rows, so the cell's words are one snapshot's.
  let rows; let turn = null; let store = 'tool';
  try {
    const { DatabaseSync } = await import('node:sqlite');
    const conn = new DatabaseSync(db, { readOnly: true });
    conn.exec('BEGIN');
    // EVERY read of the activity table is of the SESSION and the window (ruling 285-19 (2), note 389): another
    // session's window of the same name is not this cell's. No verdict is asked without a session.
    if (!session) throw new Error('no session');
    rows = conn.prepare("SELECT text, via FROM activity WHERE session = ? AND win = ? AND kind = 'prompt' AND id > ? ORDER BY id").all(session, win, Number(since));
    if (outcome === 'tool') turn = turnWord(conn, session, win, Number(since), c);
    else if (outcome.startsWith('msg:') && outcome.length > 4 && session) {
      try { store = storeFacts(conn, session, win, Number(since), outcome.slice(4), c); } catch { store = { unread: 'the facts of the message' }; }
    } else store = { unread: 'no message id was given' };
    conn.exec('COMMIT');
  } catch {
    rows = null;
  }
  const v = rows ? cell(a, readFileSync(b, 'utf8'), c, d, store, backend, lines, rows) : 'not-measured witness: the prompt rows could not be read';
  process.stdout.write(turn === null || v.startsWith('not-measured') ? v : `${v}; its turn after the prompt: ${turn || 'not ended at the final read'}`);
} else if (mode === 'turn') {
  // turn <state.db> <session> <window> <since> <marker>: the word turnWord gives, '' for none (the shell's turn_ended reads it).
  const { DatabaseSync } = await import('node:sqlite');
  process.stdout.write(`${turnWord(new DatabaseSync(a, { readOnly: true }), b, c, Number(d), process.argv[7]) ?? ''}\n`);
} else if (mode === 'outcome') {
  // outcome <state.db> <session> <window> <since> <message id> <marker>: 'receipt' | 'report' (an outcome), 'pending'
  // | 'none' (none yet), 'unread' (ruling 285-17 (2): one wait ends only on an outcome; an absence never ends it).
  const [id, mk] = process.argv.slice(7);
  let f;
  try {
    const { DatabaseSync } = await import('node:sqlite');
    const conn = new DatabaseSync(a, { readOnly: true });
    conn.exec('BEGIN'); f = storeFacts(conn, b, c, Number(d), id, mk); conn.exec('COMMIT');
  } catch { f = { unread: 'the store' }; }
  process.stdout.write(`${f.unread ? 'unread' : f.receipt ? 'receipt' : f.unconfirmed || f.undelivered.kind !== 'none' ? 'report' : f.pending ? 'pending' : 'none'}\n`);
} else if (mode === 'rows') {
  // rows <state.db> <session> <window> <since> <marker>: how many of the window's prompt rows since the point are of the line.
  const { DatabaseSync } = await import('node:sqlite');
  process.stdout.write(`${promptRows(new DatabaseSync(a, { readOnly: true }), b, c, Number(d), process.argv[7]).length}\n`);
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
} else if (mode === 'close') {
  const r = close(readFileSync(a, 'utf8'));
  process.stdout.write(`${r.line}\n`);
  process.exit(r.fail ? 1 : 0);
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
    ['backend a\ncell a whole; x\ncell a the tap holds no prompt; x; late cell 1 whole 2 times\n', true],
    ['backend a\ncell a whole; x\ncell a the tap holds no prompt; x; door refused: its command is 16400 bytes; the limit 16364\n', false],
    ['backend a\ncell a whole; x\nnot-measured a conflict: refused and the tap holds a prompt of the line; x\n', true], ['backend a\ncell a whole; x\nnot-measured a the store could not be read in its 1500 one line\n', true],
  ];
  for (const [text, fail] of ends) if (end(text).fail !== fail) { bad += 1; process.stdout.write(`end ${fail ? 'FAIL' : 'PASS'} differs\n`); }
  // Ruling 285-2 (4): an unsettled whole canon is no whole cell of its backend.
  if (!end('backend a\ncell a whole canon line-ends not settled; x\n').line.endsWith('backends with no whole cell 1')) { bad += 1; process.stdout.write('end no whole cell differs\n'); }
  if (!end('backend a\ncell a whole; x\ncell a the tap holds no prompt; x; door refused: its command is 16400 bytes; the limit 16364\n').line.includes('door refused 1; ')) { bad += 1; process.stdout.write('end door refused count differs\n'); }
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
  // Ruling 285-17: a product-typed cell's store is the four facts of its message. R its receipt; RU the receipt with an
  // unconfirmed report (a late echo); U a report with the row still pending; Z no fact at all; S the size refusal.
  const F = (pending, receipt, unconfirmed, kind = 'none') => ({ pending, receipt, unconfirmed, undelivered: kind === 'size' ? { kind, n: '16400', l: '16364' } : { kind } });
  const R = F(false, true, false); const RU = F(false, true, true); const U = F(true, false, true); const Z = F(false, false, false); const S = F(false, false, false, 'size');
  const said = (w, f) => `${w}; ${factsLine(f)}; ${settlement(f).word}`;
  const missed = (f) => `not-measured tap-missed: receipt read and the tap holds no prompt of its line; ${factsLine(f)}`;
  // Ruling 279-4 (b), (c): a tap file the tool cannot read makes its cell not measured, whatever else the tap holds.
  const taps = [
    [['{"prompt": "x" sk-INERT279'], `not-measured unreadable 1 payloads; ${factsLine(R)}`],
    [[JSON.stringify({ prompt: [{ type: null, text: 'x' }] })], `not-measured unreadable 1 payloads; ${factsLine(R)}`],
    [[JSON.stringify({ prompt: [{ type: 7, text: 'x' }] })], `not-measured unreadable 1 payloads; ${factsLine(R)}`],
    [[JSON.stringify({ prompt: null })], `not-measured unreadable 1 payloads; ${factsLine(R)}`],
    [[JSON.stringify({ prompt: { text: 'x' } }), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], `not-measured unreadable 1 payloads; ${factsLine(R)}`],
    [[JSON.stringify({ hook_event_name: 'Stop' }), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: [{ type: 'text', text: `${s}${body}` }] })], said(tail('whole'), R)],
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: [{ text: `${s}${body}` }] })], said(tail('whole'), R)],
    [[Buffer.from([0x7b, 0x22, 0x70, 0x72, 0x6f, 0x6d, 0x70, 0x74, 0x22, 0x3a, 0x22, 0xff, 0x22, 0x7d])], `not-measured unreadable 1 payloads; ${factsLine(R)}`],
    // The tap beside the store (ruling 285-17 (7)), each row of step A's table named with what replaces it: settled ->
    // the receipt R; both -> the receipt with an unconfirmed report RU (a late echo); reported -> U; none -> Z.
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], said(tail('whole'), R), R], [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], said(tail('whole'), RU), RU],
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], said(tail('whole not settled'), U), U],
    [[], missed(R), R], [[JSON.stringify({ hook_event_name: 'Stop' })], missed(RU), RU],
    [[], said(tail('the tap holds no prompt'), U), U], [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: 'a person typed this' })], said(tail('the tap holds 1 prompts without the line').replace('check 0', 'check 1'), U), U],
    [[], `not-measured no pending row, no receipt, no report; ${factsLine(Z)}`, Z],
    // The size refusal: measured beside a tap with no prompt of the line; a conflict by name beside one that holds it,
    // with any store conflict beside it (ruling 285-17 (7), note 346).
    [[], said(tail('the tap holds no prompt'), S), S],
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], `not-measured conflict: refused and the tap holds a prompt of the line; ${tail('whole')}; ${factsLine(S)}`, S],
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` })], `not-measured conflict: a receipt and an undelivered report and refused and the tap holds a prompt of the line; ${tail('whole')}; ${factsLine(F(false, true, false, 'size'))}`, F(false, true, false, 'size')],
    [[], `not-measured the store could not be read: the delivery refs of a row`, { unread: 'the delivery refs of a row' }],
    // Ruling 285-3 (1): the line in a Stop payload only is no prompt (the product never hands it to the receipt), counted
    // on its own; beside the same line in a submit payload, the submit is whole and the Stop is counted.
    [[JSON.stringify({ hook_event_name: 'Stop', prompt: `${s}${body}` })], said(`${tail('the tap holds no prompt')}; other events with text 1`, U), U],
    [[JSON.stringify({ hook_event_name: 'Stop', prompt: `${s}${body}` })], missed(R), R],
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: `${s}${body}` }), JSON.stringify({ hook_event_name: 'Stop', prompt: `${s}${body}` })], said(`${tail('whole')}; other events with text 1`, R), R],
    // Ruling 285-3 (4): one earlier cell's whole line arriving twice during a later cell is a repeat.
    [[JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: late }), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt: late })], said('the tap holds no prompt; prompts of another line 2; prompts without a word of the check 0; late cell 6 whole 2 times', U), U],
  ];
  {
    const d = mkdtempSync(`${tmpdir()}/le285-`);
    writeFileSync(`${d}/0.json`, JSON.stringify(sub(`${s}${body}`)));
    const agrees = cell(d, body, 'LE279-self-test-1-one-t07', '07', R, 'codex', lines, [{ text: `${s}${body}`, via: 'app' }]);
    const differs = cell(d, body, 'LE279-self-test-1-one-t07', '07', R, 'codex', lines, []);
    const shadowed = cell(d, body, 'LE279-self-test-1-one-t07', '07', S, 'codex', lines, []);
    rmSync(d, { recursive: true, force: true });
    if (agrees !== said(`${tail('whole')}; the bounded cross-check agrees: texts 1, the CLI's own by count 0`, R)) { bad += 1; process.stdout.write('cell witness agrees differs\n'); }
    if (differs !== `not-measured witness: 1 tapped prompts for 0 rows the CLI submitted itself, of 0 rows; ${factsLine(R)}`) { bad += 1; process.stdout.write('cell witness differs differs\n'); }
    // Ruling 285-19 (1): a witness that disagrees never shadows a conflict: the size refusal beside a prompt of the line
    // is named, with the tap's whole verdict (the judge's word and the witness's words) and the store's facts.
    if (shadowed !== `not-measured conflict: refused and the tap holds a prompt of the line; ${tail('whole')}; not-measured witness: 1 tapped prompts for 0 rows the CLI submitted itself, of 0 rows; ${factsLine(S)}`) { bad += 1; process.stdout.write('cell conflict beside the witness differs\n'); }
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
  for (const [files, want, store = R] of taps) {
    const d = mkdtempSync(`${tmpdir()}/le279-`);
    files.forEach((f, i) => writeFileSync(`${d}/${i}.json`, f));
    const got = cell(d, body, 'LE279-self-test-1-one-t07', '07', store, 'codex', lines);
    rmSync(d, { recursive: true, force: true });
    if (got !== want || /INERT|sk-/u.test(got)) { bad += 1; process.stdout.write(`tap ${want} differs\n`); }
  }
  process.stdout.write(bad ? `self-test ${bad} differ\n` : 'self-test ok\n');
  process.exit(bad ? 1 : 0);
}
JS
  # control_line <backend> <agent>: the agent's control line, on a ready agent (board #285 step B (5), out of
  # long-echo.sh's backend loop, ruling 285-25 (1)): the tap put, the live project's session read, the line posted,
  # its exact receipt, the pace, the tap's count. CTRL says how it ended: 'reached' (its measured line printed), else
  # 'lost' (its not-measured record written); the agent is then removed by the caller. It is run on its own line, never
  # inside if or ||, so the check's set -e holds in it as it did in the loop; it ends 0.
  control_line() {
    local b=$1 w=$2 r
    CTRL=lost
    put_tap || { not_measured "$b" no-tap; return 0; }
    rm -f "$tap"/*.json
    # The scope of the store's facts (ruling 285-17 (4)): the live project's session, read once a backend.
    session=$(live_session) || { not_measured "$b" "the live project's session could not be read"; return 0; }
    num point || { not_measured "$b" "the store could not be read before its control line"; return 0; }
    since=$NUM
    # The control line takes the cells' road (ruling 285-17 (1)): the message id from the post's own answer, then its
    # exact receipt; a report of it, or no outcome, is not 'reached'.
    printf 'LE279-CTRL-%s reply with the single word ok' "$b" > /work/le/ctl
    r=0; post "$w" /work/le/ctl || r=$?
    if [ $r != 0 ]; then not_measured "$b" "$(posted $r) for its control line"; return 0; fi
    LAST=""; r=0; await "$control_secs" "$w's control line's receipt" store outcome_of "$w" "$since" "$MSG" "LE279-CTRL-$b" || r=$?
    if [ $r != 0 ] || [ "$LAST" != receipt ]; then
      if [ $r = 2 ]; then not_measured "$b" "the store could not be read"; elif [ $r = 0 ]; then not_measured "$b" "the control line was reported, with no receipt"; else not_measured "$b" "$(screen_class "$w")"; fi
      return 0
    fi
    r=0; pace "$w" || r=$?
    if [ $r != 0 ]; then not_measured "$b" "$(gone $r room not-idle)"; return 0; fi
    # The tap's count is a reader too: one it could not take is not 'reached'.
    r=0; num node /work/le/long-echo.mjs count "$tap" "LE279-CTRL-$b" "$b" || r=$?
    if [ $r != 0 ] || [ "$NUM" = 0 ]; then
      not_measured "$b" "$(gone $r tap no-tap)"; return 0
    fi
    verdict_line "$b" "measured, the control line reached the tap"
    CTRL=reached
  }
  # product_cell <backend> <agent> <length> <one|many> <picker yes|no>: ONE product-typed cell on the agent (out of
  # long-echo.sh's cell loop, ruling 285-25 (1)): the body made, posted through the room, ONE wait on an outcome of its
  # message, the pace, the tap first and then the facts in the verdict's one read transaction. CELL says what the caller
  # does next: 'next' (the next cell; a not-measured record of this one may stand), or 'end' (the backend ends: its
  # agent is no longer known to be idle, its tap, or its post). Run on its own line, as control_line.
  # The wait of a product-typed cell for an outcome of its message, and the control line's for its receipt:
  # figures named here (long-echo's own).
  export outcome_secs=400
  export control_secs=120
  product_cell() {
    local b=$1 w=$2 picker=$5 r
    CELL=next
    # This stage's counts start at the TOP of the cell, before anything that can end it (the reviewer's (i), 285-5).
    again_store=0; again_room=0
    # The first attempt's facts the extra Enter reads (step B (5)): where its record starts in the cells' file, the
    # room's pace (2 until read), the clock at the post's answer.
    RECORD_AT=$(wc -c < "$cells"); IDLE=2; SENT=""
    len=$3; shape=$4; n=$((n + 1)); tag=$(printf '%02d' "$n")
    marker="LE279-$b-$len-$shape-t$tag"
    node /work/le/long-echo.mjs body "$marker" "$tag" "$len" "$shape" > "/work/le/$marker.sent"
    real=$(node -e 'process.stdout.write(String([...require("node:fs").readFileSync(process.argv[1], "utf8")].length))' "/work/le/$marker.sent") || { not_measured "$b" "the body could not be read in its $len $shape line"; return 0; }
    # The body as the product types it: the address and the body, '@' as U+FF20 where it opens a picker.
    { printf '@%s ' "$w"; cat "/work/le/$marker.sent"; } > "/work/le/$marker.line"
    if [ $picker = yes ]; then sed -i 's/@/\xef\xbc\xa0/g' "/work/le/$marker.line"; fi
    tapped || { not_measured "$b" "no-tap before its $len $shape line"; CELL=end; return 0; }
    rm -f "$tap"/*.json
    # The witness reads the window's prompt rows written after this point (285-2 (3)).
    num point || { not_measured "$b" "the store could not be read before its $len $shape line"; return 0; }
    since=$NUM
    r=0; post "$w" "/work/le/$marker.sent" || r=$?
    if [ $r != 0 ]; then not_measured "$b" "$(posted $r) for its $len $shape line"; CELL=end; return 0; fi
    SENT=$SECONDS
    # ONE wait, ending only on an OUTCOME of this message (ruling 285-17 (2)): its exact receipt or a report of it; a
    # pending row keeps it waiting and an absence never ends it. At its deadline the last read names what there was.
    LAST=""; r=0; await "$outcome_secs" "$w's $len $shape line's receipt or report" store outcome_of "$w" "$since" "$MSG" "$marker" || r=$?
    if [ $r != 0 ]; then
      case $r:$LAST in 2:*) r="the store could not be read" ;; *:pending) r="a pending row and no outcome" ;; *) r="no fact of the message in the store" ;; esac
      not_measured "$b" "$r after its $len $shape line"; CELL=end; return 0
    fi
    # The pace after a cell decides what the NEXT cell is typed into (279-3 (11)): a CLI still busy ends its backend.
    r=0; pace "$w" || r=$?
    if [ $r != 0 ]; then not_measured "$b" "$(gone $r room not-idle) after its $len $shape line"; CELL=end; return 0; fi
    IDLE=0
    tapped || { not_measured "$b" "no-tap after its $len $shape line"; CELL=end; return 0; }
    # Both after the final pace, the TAP FIRST (a copy), then the store's facts of the message in ONE read transaction
    # with the witness (ruling 285-17 (3)): a prompt that lands between them can only make the cell not measured or
    # a FAIL, never a pass. The copy fails closed (285-2 (1)): it holds exactly the tap's payloads, or not measured.
    snap="/work/le/$marker.tap"
    [ "$(node /work/le/long-echo.mjs snapshot "$tap" "$snap")" = ok ] || { not_measured "$b" "snapshot in its $len $shape line"; return 0; }
    v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.line" "$marker" "$tag" "msg:$MSG" "$cfg/state.db" "$w" "$since" "$b" "$session") || { not_measured "$b" "the comparator failed in its $len $shape line"; return 0; }
    case "$v" in not-measured\ *) not_measured "$b" "${v#not-measured } in its $len $shape line"; return 0 ;; esac
    echo "cell $b $v" >> "$cells"
    say "$b $len $shape: body $real characters: $v"
  }
  # Every 'not measured', at any level, is a line of the cells' file, and the end fails on it (ruling 279-3 (3)).
  # The count of failed polls a later poll replaced (285-4 (4)) is on EVERY printed line of a stage, a not-measured one
  # too, where it is printed; the cells' file, which the end parses, keeps the word alone.
  not_measured() { echo "not-measured $1 $2" >> "$cells"; verdict_line "$1" "not-measured $2"; }
  # The line names the BACKEND ALONE (#285 step B (5), ruling 285-29): no version command is run for it. A run's versions
  # are the image's pins at its commit (281-5) and, for pi and omp, the pane read's printed line.
  verdict_line() { say "$1: $2"; }
