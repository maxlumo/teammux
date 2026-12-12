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
  ok() { echo "live-check: long-echo: $1"; }; bad() { echo "live-check: long-echo: FAIL ($1)"; rc=1; }
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { ok "timed out after ${t}s: $what"; return 1; }; sleep 0.5; done; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  settled() { [ "$(pending "$1")" = 0 ]; }
  idle() { tmm agent list --project live | grep -q "$1 \[[a-z]*\] idle"; }
  gpane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$1" '$2==w{print $1; exit}'; }
  settled_screen() { local a b; a=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); sleep 1; b=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); [ -n "$a" ] && [ "$a" = "$b" ]; }
  ready() { idle "$1" && [ ! -e "/work/live/.tmm/agents/$1/starting" ] && settled_screen "$1"; }
  # Idle again, or false at its deadline: every verdict is for an idle, ready CLI, so a CLI still busy stops its backend.
  pace() { local end=$((SECONDS + 300)); until idle "$1"; do [ $SECONDS -ge $end ] && return 1; sleep 0.5; done; }
  # A pane is ONE word of a closed set, never its text (ruling 258-3 (P2)), as in ctx-echo.
  pane_class() { if grep -qiE 'api key|apikeyhelper|missing environment variable|not set in the login'; then echo no-credential; else echo no-echo; fi; }
  # The store, read only, per LINE (its marker): a row of an earlier line still pending must not answer for this one.
  owed() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ? AND instr(line, ?) > 0").get(process.argv[2],process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  line_settled() { [ "$(owed "$1" "$2")" = 0 ]; }
  warned() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND substr(text, 1, length(?)) = ? AND instr(text, ?) > 0").get(process.argv[2],"warn",process.argv[3],process.argv[3],process.argv[4]).n)' "$cfg/state.db" "$1" "$2" "$3"; }
  said() { [ "$(warned "$1" unconfirmed "$2")" != 0 ] || [ "$(warned "$1" undelivered "$2")" != 0 ]; }
  helper="$cfg/agent-notifications/tmux-mobile-agent-notify"
  tap=/work/le-tap; mkdir -p "$tap" /work/le
  tapped() { grep -q '# long-echo tap$' "$helper"; }
  put_tap() {
    tapped && return 0
    # shellcheck disable=SC2016 # the line is the helper's own text, expanded when the helper runs
    sed -i 's|^IFS= read -r payload \|\| true$|&\n[ -n "$payload" ] \&\& printf "%s\\n" "$payload" > /work/le-tap/"$now-$$".json # long-echo tap|' "$helper"
    tapped
  }
  # The comparator: the hook's prompt as the product reads it (agent_notifications::prompt_text: a string, or the text
  # parts joined by newlines) against the body as the product types it ('@' as U+FF20 into codex, omp and pi) after its
  # stamp. A prompt's line is known BY CONSTRUCTION (ruling 279-3 (9)): every cell's filler words carry that cell's own
  # tag (t<NN>n<NNNNN>), so a tapped prompt is a piece of THIS line (its marker or its tag), a prompt of ANOTHER cell's
  # line (another tag: a late arrival), or a prompt with no word of the check (a CLI's placeholder, a person). The cells'
  # results go to a file, and the run's end is decided from it by the same module ('end'), so the decision is testable.
  cat > /work/le/long-echo.mjs <<'JS'
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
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
const after = (t) => { const s = t.trimStart(); const m = head.exec(s); return m ? s.slice(m[0].length) : null; };
/** One prompt that is this line's only piece, against the body. */
function one(t, body, tag) {
  const cb = canon(body);
  const rest = after(t);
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
/** The verdict of one cell: its own word, then the prompts of other lines and the stray ones, each its own count. */
export function verdict(prompts, body, marker, tag) {
  const own = prompts.filter((t) => t.includes(marker) || tagsOf(t).has(tag));
  const foreign = prompts.filter((t) => !own.includes(t) && tagsOf(t).size > 0).length;
  const stray = prompts.length - own.length - foreign;
  let v;
  // About the TAP, not the hook (ruling 279-5 (c)): whether a prompt reached the hook in a reported cell is not established.
  if (own.length === 0) v = stray === 0 ? 'the tap holds no prompt' : `the tap holds ${stray} prompts without the line`;
  else if (own.length === 1) v = one(own[0], body, tag);
  else {
    const each = own.map((t) => one(t, body, tag));
    if (each.every((x) => x.startsWith('whole'))) v = `whole ${own.length} times`;
    else {
      // A split: DIFFERENT parts of this line, in order, that together are the line (the first after its stamp).
      const ranges = own.map((t) => { const n = nums(t, tag); return n.length ? [Math.min(...n), Math.max(...n)] : null; });
      const apart = ranges.every((r, i) => r && (i === 0 || r[0] > ranges[i - 1][1]));
      const joined = canon((after(own[0]) ?? own[0]) + own.slice(1).join(''));
      v = apart && joined === canon(body) ? `split ${own.length} words ${ranges.map((r) => `${r[0]} to ${r[1]}`).join(' ')}` : `other ${own.length} prompts hold its words`;
    }
  }
  return `${v}; prompts of another line ${foreign}; prompts without a word of the check ${stray}`;
}
/** The tapped prompts, in order, and how many tapped payloads the tool could not read. */
const tapped = (dir) => {
  let unreadable = 0;
  const prompts = readdirSync(dir).filter((f) => f.endsWith('.json')).sort().flatMap((f) => {
    let t;
    // Bytes that are not UTF-8 are unreadable too: a lenient decode would turn them into U+FFFD and a prompt.
    try { t = promptOf(JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(readFileSync(`${dir}/${f}`)))); } catch { t = UNREADABLE; }
    if (t === UNREADABLE) { unreadable += 1; return []; }
    return t === null ? [] : [t];
  });
  return { prompts, unreadable };
};
/** A cell's line from its tap: not measured when any payload could not be read, else the verdict. */
// THE AGREEMENT of the tap and the product's outcome for the row, both read after the final pace (ruling 279-5 (b)):
// whole and settled is the measured good case; whole and NOT settled is the forward side failing (its own word, the run
// fails); no prompt of the line in the tap and SETTLED is not measured (the tap missed what the receipt saw); no prompt
// of the line and REPORTED is counted, resting on the product's report (main's receipt settles any echo that holds the
// line or is held in it, so a report says it was handed neither). <outcome>: settled | reported | both | none.
export function cell(dir, body, marker, tag, outcome) {
  const { prompts, unreadable } = tapped(dir);
  if (unreadable > 0) return `not-measured unreadable ${unreadable} payloads`;
  const v = verdict(prompts, body, marker, tag);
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
  const empty = backends.filter((b) => !cells.some((x) => x.b === b && (x.v === 'whole' || x.v.startsWith('whole canon')))).length;
  const fail = c.prefix + c.split + c.other + c.twice + c.unsettled + not + empty > 0;
  return { fail, line: `${fail ? 'FAIL' : 'PASS'}: cells ${cells.length}: whole ${c.whole}, whole canon ${c.canon}, whole twice or more ${c.twice}, prefix ${c.prefix}, split ${c.split}, other ${c.other}, whole not settled ${c.unsettled}, the tap holds no prompt ${c.none}, the tap holds prompts without the line ${c.without}; not measured ${not}, of which a tap the tool could not read ${unreadable}; backends with no whole cell ${empty}` };
}
const [mode, a, b, c, d] = process.argv.slice(2);
if (mode === 'body') {
  // body <marker> <tag> <length> <shape>: exactly <length> characters of body (the address and the stamp come on top;
  // the last word may be cut), numbered words carrying the cell's tag, ~100 characters a line for 'many'.
  const len = Number(c); let out = `${a} reply with the single word ok; the rest is numbered filler:`; let k = 0; let col = out.length;
  while (out.length < len) { k += 1; const w = `t${b}n${String(k).padStart(5, '0')}`; const sep = d === 'many' && col > 90 ? '\n' : ' '; col = sep === '\n' ? w.length : col + 1 + w.length; out += sep + w; }
  process.stdout.write(out.slice(0, len));
} else if (mode === 'verdict') {
  // verdict <tap dir> <body file> <marker> <tag> <outcome>
  process.stdout.write(cell(a, readFileSync(b, 'utf8'), c, d, process.argv[7]));
} else if (mode === 'count') {
  process.stdout.write(String(tapped(a).prompts.filter((t) => t.includes(b)).length));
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
    [[`${s}${body}`, late], 'whole; prompts of another line 1; prompts without a word of the check 0'],
    [[late], 'the tap holds no prompt; prompts of another line 1; prompts without a word of the check 0'],
    [['[Pasted text #1 +40 lines]'], tail('the tap holds 1 prompts without the line').replace('check 0', 'check 1')], [[], tail('the tap holds no prompt')],
    [[`${s}x ${body.slice(30)}`], tail('other different')], [[`${s}${body.slice(30)}`], tail('other suffix')], [[body.slice(30)], tail('other no-stamp')],
    [[`<user_query>${s}${body}</user_query>`], tail('other wrapped before 42 after 13')], [[`${s}${body.slice(5, 60)}`], tail('other inside')],
    [[`${s}${body} and more`], tail('other longer')], [[`${s}${body}`, 't07n00002 again'], tail('other 2 prompts hold its words')],
  ];
  let bad = 0;
  for (const [prompts, want] of cases) { const got = verdict(prompts, body, 'LE279-self-test-1-one-t07', '07'); if (got !== want || /INERT|sk-/u.test(got)) { bad += 1; process.stdout.write(`case ${want} differs\n`); } }
  const ends = [
    ['backend a\ncell a whole; x\ncell a the tap holds no prompt; x\n', false], ['backend a\nbackend b\ncell a whole; x\nnot-measured b no-tap\n', true],
    ['backend a\ncell a whole; x\ncell a whole not settled; x\n', true], ['backend a\ncell a whole canon line-ends not settled; x\n', true],
    ['backend a\nbackend b\ncell a whole; x\ncell b the tap holds no prompt; x\n', true], ['backend a\ncell a whole 2 times; x\ncell a whole; x\n', true],
    ['backend a\ncell a prefix 3 of 9 last word 0; x\ncell a whole; x\n', true], ['backend a\ncell a whole canon line-ends; x\n', false],
    ['backend a\ncell a whole; x\nnot-measured a unreadable 1 payloads in its 1500 one line\n', true], ['backend a\ncell a whole; x\nnot-measured a no-outcome after its 8192 one line\n', true],
  ];
  for (const [text, fail] of ends) if (end(text).fail !== fail) { bad += 1; process.stdout.write(`end ${fail ? 'FAIL' : 'PASS'} differs\n`); }
  // Ruling 279-4 (b), (c): a tap file the tool cannot read makes its cell not measured, whatever else the tap holds.
  const taps = [
    [['{"prompt": "x" sk-INERT279'], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: [{ type: null, text: 'x' }] })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: [{ type: 7, text: 'x' }] })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: null })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: { text: 'x' } }), JSON.stringify({ prompt: `${s}${body}` })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ hook_event_name: 'Stop' }), JSON.stringify({ prompt: [{ type: 'text', text: `${s}${body}` }] })], tail('whole')],
    [[JSON.stringify({ prompt: [{ text: `${s}${body}` }] })], tail('whole')],
    [[Buffer.from([0x7b, 0x22, 0x70, 0x72, 0x6f, 0x6d, 0x70, 0x74, 0x22, 0x3a, 0x22, 0xff, 0x22, 0x7d])], 'not-measured unreadable 1 payloads'],
    // The table of four (279-5 (b)), and the outcome the wait cannot have left (none).
    [[JSON.stringify({ prompt: `${s}${body}` })], tail('whole'), 'settled'], [[JSON.stringify({ prompt: `${s}${body}` })], tail('whole'), 'both'],
    [[JSON.stringify({ prompt: `${s}${body}` })], tail('whole not settled'), 'reported'],
    [[], 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line', 'settled'],
    [[JSON.stringify({ hook_event_name: 'Stop' })], 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line', 'both'],
    [[], tail('the tap holds no prompt'), 'reported'], [[JSON.stringify({ prompt: 'a person typed this' })], tail('the tap holds 1 prompts without the line').replace('check 0', 'check 1'), 'reported'],
    [[], 'not-measured no-outcome', 'none'],
  ];
  for (const [files, want, outcome = 'settled'] of taps) {
    const d = mkdtempSync(`${tmpdir()}/le279-`);
    files.forEach((f, i) => writeFileSync(`${d}/${i}.json`, f));
    const got = cell(d, body, 'LE279-self-test-1-one-t07', '07', outcome);
    rmSync(d, { recursive: true, force: true });
    if (got !== want || /INERT|sk-/u.test(got)) { bad += 1; process.stdout.write(`tap ${want} differs\n`); }
  }
  process.stdout.write(bad ? `self-test ${bad} differ\n` : 'self-test ok\n');
  process.exit(bad ? 1 : 0);
}
JS
  case "$(node /work/le/long-echo.mjs self-test)" in
    "self-test ok") ok "self-test: every verdict word and the run's end come out of the comparator for their inert cases, with none of their text" ;;
    *) bad "the comparator's self-test"; exit 1 ;;
  esac
  cells=/work/le/cells; : > "$cells"
  # Every 'not measured', at any level, is a line of the cells' file, and the end fails on it (ruling 279-3 (3)).
  not_measured() { echo "not-measured $1 $2" >> "$cells"; verdict_line "$1" "not-measured $2"; }
  verdict_line() { ok "$1 ($($1 --version 2>&1 | head -1)): $2"; }
  n=0
  for b in codex claude pi omp dsh; do
    echo "backend $b" >> "$cells"
    w=le$b; extra=""; [ $b = pi ] && extra="--model ust/claude-haiku-5-5 --effort low"
    tmm registry save --name "$w" --backend "$b" $extra --system "Live check agent. Answer in one short line." >/dev/null
    if ! tmm spawn "$w" --project live >/dev/null 2>&1; then not_measured "$b" did-not-start; continue; fi
    if ! until_ok 120 "$w ready" ready "$w"; then not_measured "$b" not-ready; tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    put_tap || { not_measured "$b" no-tap; tmm agent remove "$w" --project live >/dev/null || true; continue; }
    rm -f "$tap"/*.json
    ctl="LE279-CTRL-$b reply with the single word ok"
    tmm send --project live "@$w $ctl" >/dev/null
    if ! until_ok 120 "$w's control line settled" settled "$w"; then
      not_measured "$b" "$(tmux capture-pane -p -t "$(gpane "$w")" 2>/dev/null | pane_class)"
      tmm agent remove "$w" --project live >/dev/null || true; continue
    fi
    if ! pace "$w"; then not_measured "$b" not-idle; tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    if [ "$(node /work/le/long-echo.mjs count "$tap" "LE279-CTRL-$b")" = 0 ]; then
      not_measured "$b" no-tap; tmm agent remove "$w" --project live >/dev/null || true; continue
    fi
    verdict_line "$b" "measured, the control line reached the tap"
    picker=no; case $b in codex|omp|pi) picker=yes ;; esac
    # The cells: 8192 for the one-line shape only (ruling 279-3 (6)), then 1500, 16384 and 65536 in both shapes.
    for cell in "1500 one" "1500 many" "8192 one" "16384 one" "16384 many" "65536 one" "65536 many"; do
      len=${cell% *}; shape=${cell#* }; n=$((n + 1)); tag=$(printf '%02d' "$n")
      marker="LE279-$b-$len-$shape-t$tag"
      node /work/le/long-echo.mjs body "$marker" "$tag" "$len" "$shape" > "/work/le/$marker.sent"
      real=$(node -e 'process.stdout.write(String([...require("node:fs").readFileSync(process.argv[1], "utf8")].length))' "/work/le/$marker.sent")
      # The body as the product types it: the address and the body, '@' as U+FF20 where it opens a picker.
      { printf '@%s ' "$w"; cat "/work/le/$marker.sent"; } > "/work/le/$marker.line"
      if [ $picker = yes ]; then sed -i 's/@/\xef\xbc\xa0/g' "/work/le/$marker.line"; fi
      tapped || { not_measured "$b" "no-tap before its $len $shape line"; break; }
      rm -f "$tap"/*.json
      tmm send --project live "@$w $(cat "/work/le/$marker.sent")" >/dev/null
      # Settled, or said (unconfirmed, or undelivered: the door could not type it), whichever comes first.
      done_or_said() { line_settled "$w" "$marker" || said "$w" "$marker"; }
      # Neither at the deadline: the product has said nothing about the row, so nothing is known of the hook (279-4 (a)).
      if ! until_ok 400 "$w's $len $shape line settled or reported" done_or_said; then not_measured "$b" "no-outcome after its $len $shape line"; break; fi
      # The pace after a cell decides what the NEXT cell is typed into (279-3 (11)): a CLI still busy ends its backend.
      if ! pace "$w"; then not_measured "$b" "not-idle after its $len $shape line"; break; fi
      tapped || { not_measured "$b" "no-tap after its $len $shape line"; break; }
      # Both facts after the final pace, the TAP FIRST (a copy), then the product's outcome for the row (279-5 (b)): a
      # prompt that lands between the two reads can only make the cell not measured or a FAIL, never a pass.
      snap="/work/le/$marker.tap"; mkdir -p "$snap"; cp "$tap"/*.json "$snap"/ 2>/dev/null || true
      got=no; line_settled "$w" "$marker" && got=yes
      rep=no; [ "$(warned "$w" unconfirmed "$marker")" != 0 ] && rep=yes
      und=no; [ "$(warned "$w" undelivered "$marker")" != 0 ] && und=yes
      outcome=none; [ $rep = yes ] || [ $und = yes ] && outcome=reported
      [ $got = yes ] && { [ $outcome = reported ] && outcome=both || outcome=settled; }
      v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.line" "$marker" "$tag" "$outcome")
      case "$v" in not-measured\ *) not_measured "$b" "${v#not-measured } in its $len $shape line"; continue ;; esac
      echo "cell $b $v" >> "$cells"
      ok "$b $len $shape: body $real characters: $v; settled $got; unconfirmed report $rep; undelivered $und"
    done
    tmm agent remove "$w" --project live >/dev/null || true
  done
  ok "not measured (listed): kiro (its real CLI needs the owner's key, ask 39382), kimi and grok (not installed); under C a cut there, if one exists, is reported unconfirmed for a line that partly arrived"
  ok "not measured (said): a line pasted while a CLI starts, in a picker, or busy; every verdict above is for an idle, ready CLI"
  rc=0; result=$(node /work/le/long-echo.mjs end "$cells") || rc=1
  echo "live-check: long-echo: $result"
  exit $rc
