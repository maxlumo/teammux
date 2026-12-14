// THE export of live-check's kiro-v3 check (board #226, rulings 226-10 (B) and 226-11 (B)): NO RAW BYTE LEAVES.
//
//   KIRO_KEY=<the key> node kiro-export.mjs <staging dir> <kiro-v3.sh>
//
// What is exported is the rig's own REPORT (<staging dir>/report.grammar), and only when EVERY line of it is one of
// the closed templates below, whose values come from closed sets (a step name from the step list in kiro-v3.sh; ok,
// FAILED with its kind, or not run; digits; v2, v3, none or absent; a version; yes, no or unreadable; an expected
// answer word or 'other'). Any other line refuses the WHOLE export. Nothing of a pane, a hook payload, a file kiro
// wrote or a tool's output is ever written to stdout.
//
// THE TRIPWIRE (226-11 (B), the reviewer's form, note 56): the key is read ONCE from the environment by name and
// deleted from it; it must be 12 or more bytes, each printable ASCII (0x21-0x7E). Every staged file's bytes and
// every staged name are counted for the whole key and every 12-character window of it, over three forms: the RAW
// bytes; the bytes with only an escape sequence's introducer and final byte removed (never its payload) and then
// every byte outside 0x21-0x7E removed; and the bytes with whole CSI sequences removed and then every byte outside
// 0x21-0x7E. Its controls, built from the key in memory, must each count. The report as built for sending is counted
// too (ruling 226-12 (2)). A hit is a finding (kiro or a tool printed the key): ONLY the count's line goes out, never
// the report, and the exit is non-zero. An entry that is not a directory or a regular file, or that cannot be read,
// makes the count 'unreadable', and likewise only that line goes out.
import { lstatSync, readdirSync, readFileSync, writeSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const say = (text) => { const b = Buffer.from(text); for (let off = 0; off < b.length;) off += writeSync(1, b, off, b.length - off); };
// The check whose report this is (board #258): kiro-ctx when its step script is kiro-ctx.sh, else kiro-v3.
let check = 'kiro-v3';
const refuse = (why) => { say(`live-check: ${check}: FAIL: ${why}: nothing is exported\n`); process.exit(1); };

const PRINTABLE = /[^\x21-\x7e]/gu;
/** The three forms the tripwire counts (latin1: one character per byte, nothing decoded away). */
export function forms(bytes) {
  const raw = Buffer.from(bytes).toString('latin1');
  const between = raw
    .replace(/\x1b\[([0-?]*[ -/]*)[@-~]/gu, '$1') // CSI: introducer and final byte go, the parameters stay
    .replace(/\x1b\]/gu, '') // OSC: the introducer goes; its payload stays; BEL or ESC \ go with the bytes below
    .replace(/\x1b[@-Z\\-_]/gu, '') // any other two-byte escape
    .replace(PRINTABLE, '');
  const wholeCsi = raw.replace(/\x1b\[[0-?]*[ -/]*[@-~]/gu, '').replace(PRINTABLE, '');
  return [raw, between, wholeCsi];
}

/** The needles: the whole key and every 12-character window of it. */
export function needles(key) {
  const out = new Set([key]);
  for (let i = 0; i + 12 <= key.length; i++) out.add(key.slice(i, i + 12));
  return [...out];
}

/** How many times any needle occurs in any form of `bytes`. */
export function count(bytes, ns) {
  let n = 0;
  for (const text of forms(bytes)) for (const s of ns) for (let at = text.indexOf(s); at !== -1; at = text.indexOf(s, at + 1)) n++;
  return n;
}

/** The controls, built from the key in memory: each must count at least 1. */
export function controls(key) {
  const every11 = (sep) => key.match(/.{1,11}/gu).join(sep);
  const out = [
    `${key}\n`, `\x1b]0;${key}\x07`, `\x1b]2;${key}\x1b\\`, every11('\n'), every11('\u00a0'), every11('\u2502'), every11('\x1b[0m'),
    every11(' \x07'), `\x1b[2m${key.slice(0, 6)}\x1b[0m${key.slice(6)}`, key.slice(0, 12), key.slice(-12),
  ].map((t) => Buffer.from(t, 'utf8'));
  for (let p = 1; p < key.length; p++) out.push(Buffer.from(`${'x'.repeat(Math.max(0, 44 - p))}${key.slice(0, p)}\n${key.slice(p)}\n`));
  return out;
}

/** The step names: each `step <name>` of the step list, at the start of a line or after `&& `. */
export function stepNames(script) {
  return [...script.matchAll(/(?:^|&& )[ \t]*step ([a-z0-9][a-z0-9-]{0,40}) /gmu)].map((m) => m[1]);
}

/** The fields a template may hold that are NOT enumerated by the rig (data read from a run), each with the longest
 * value it can match (ruling 226-12 (3): every one is under 12 characters, so no field can carry a 12-character
 * window of a key; a row computes it from this table and the templates, never by eye). */
export const FIELDS = {
  num3: { re: '\\d{1,3}', max: 3 },
  num6: { re: '\\d{1,6}', max: 6 },
  version: { re: '\\d{1,3}(?:\\.\\d{1,3}){0,2}', max: 11 },
};

/** The step line, one template both checks' lists hold. */
const STEP = 'step {num3} {name} (?:ok|not run|FAILED (?:exit {num3}|prompt-before {agent}|prompt-after {agent}|no-pane {agent}|two-panes {agent}|refused-name {agent}|capture-failed {agent}|list-failed|no-answer|poll-exit {num3}))';

/** The templates: enumerated words and groups, and `{field}` placeholders from FIELDS; `{name}` is a step name of
 * the step list and `{agent}`, `{moment}` are the rig's own words. */
export const TEMPLATES = [
  'mode (?:turns|no-turns)',
  STEP,
  'kiro-place (?:before|after) (?:dot-kiro|share-kiro-cli|config-kiro|aws) (?:present|absent)',
  'kiro-version (?:before|after-lk3|after) (?:{version}|unreadable|absent)',
  'step1-answer (?:ok|other|absent)',
  'line-engine (?:lk3|lk2-{moment}) (?:v2|v3|none|absent|unreadable)',
  'home-key lk2-{moment} (?:v2|v3|absent|no-file|unreadable|other)',
  'answer (?:lk3-ready|lk3-tool|lk2-noted|lk2-kept|lk2-moved) (?:ready-226|done-226|noted|heron-226|heron-226-again|none-226|other|absent)',
  'room-lines moved-lk2 {num3}',
  'activity (?:prompt|tool|stop|other) {num6}',
  'tool-ran lk3 (?:yes|no|unreadable)',
  'state {agent} (?:running|waiting|idle|starting|exited|could not be read)',
];

/** kiro-ctx's templates (board #258, rulings 258-K1 to K3): the step lines as kiro-v3's, then per agent its facts and
 * ONE verdict of the closed set, in the order kiro-ctx.sh decides it. `{agent}` is kc3 or kc2. */
export const CTX_TEMPLATES = [
  STEP,
  'kiro-cli binary version (?:before|after-kc3|after-kc2) (?:{version}|unreadable|absent)',
  'ctx {agent} engine asked (?:v2|v3) observed (?:v2|v3|none|unreadable|absent) launch line (?:v2|v3|none|unreadable|absent)',
  'ctx {agent} wait ended (?:row-gone|report|bound|not-run|unreadable)',
  'raw staging FAILED',
  'ctx {agent} store (?:read|not-read)',
  'ctx {agent} hook row (?:found|absent|more-than-one)',
  'ctx {agent} delivery row (?:gone|still-there)',
  'ctx {agent} body (?:exact|changed|not-judged)',
  'ctx {agent} product field at the prompt start (?:present|absent|unreadable)',
  'ctx {agent} no-echo: whether the hook fired is not shown by this run',
  'ctx {agent} unconfirmed report (?:found|none|not-read)',
  'ctx {agent} (?:measured-unchanged|measured-changed|measured-reported-unconfirmed|not-measured:(?:not-run|did-not-start|the-engine-was-not-the-one-asked|the-engine-could-not-be-read|the-line-was-not-sent|the-store-could-not-be-read|no-echo|more-than-one-row|the-body-was-not-judged|the-room-could-not-be-read|the-turn-did-not-settle))',
];

/** THE GRAMMAR: one regex per template; a line is in the grammar when one of them matches it whole. `ctx`: kiro-ctx's
 * templates and agents, else kiro-v3's. */
export function grammar(names, ctx = false) {
  const words = { name: `(?:${[...new Set(names)].join('|')})`, agent: ctx ? '(?:kc2|kc3)' : '(?:lk2|lk3)', moment: '(?:1-v2-spawned|2-door-v3-restarted|3-moved-v3)' };
  return (ctx ? CTX_TEMPLATES : TEMPLATES).map((t) => new RegExp(`^${t.replace(/\{(\w+)\}/gu, (_, f) => FIELDS[f]?.re ?? words[f])}$`, 'u'));
}

const NAME = /^[A-Za-z0-9._-]+$/u;

/** The tripwire over every staged entry: a count, or null when an entry could not be counted. */
function tripwire(dir, ns) {
  let n = 0, whole = true;
  const walk = (d) => {
    let names;
    try { names = readdirSync(d); } catch { whole = false; return; }
    for (const name of names) {
      n += count(Buffer.from(name, 'utf8'), ns);
      if (!NAME.test(name)) whole = false;
      const path = join(d, name);
      let st;
      try { st = lstatSync(path); } catch { whole = false; continue; }
      if (st.isDirectory()) walk(path);
      else if (st.isFile()) { try { n += count(readFileSync(path), ns); } catch { whole = false; } }
      else whole = false;
    }
  };
  walk(dir);
  return { n, whole };
}

function main(dir, script) {
  const ctx = basename(script) === 'kiro-ctx.sh';
  if (ctx) check = 'kiro-ctx';
  const key = process.env.KIRO_KEY ?? '';
  delete process.env.KIRO_KEY;
  if (Buffer.byteLength(key, 'utf8') < 12 || /[^\x21-\x7e]/u.test(key)) refuse('the key is shorter than 12 bytes or holds a byte outside printable ASCII');
  const ns = needles(key);
  if (!controls(key).every((c) => count(c, ns) > 0)) refuse('a control of the tripwire counted 0');
  let lines;
  try { lines = readFileSync(join(dir, 'report.grammar'), 'latin1').split('\n'); } catch { refuse('the report could not be read'); }
  if (lines.at(-1) === '') lines.pop();
  let names;
  try { names = stepNames(readFileSync(script, 'utf8')); } catch { refuse('the step list could not be read'); }
  const g = grammar(names, ctx);
  if (!lines.length || !lines.every((l) => g.some((r) => r.test(l)))) refuse('the report holds a line outside its grammar');
  // Ruling 226-12 (2): fail closed on THE EXACT BYTES it would send: the staged files and names, and the report as
  // built for sending; on any hit (or an entry it could not count) only the count's line goes out.
  const body = Buffer.from(`${lines.join('\n')}\n`);
  const { n, whole } = tripwire(dir, ns);
  const sent = count(body, ns);
  if (!whole || n + sent !== 0) { say(whole ? `tripwire ${n + sent}\n` : 'tripwire unreadable\n'); process.exit(1); }
  say(`${body}tripwire 0\n`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try { main(process.argv[2] ?? '', process.argv[3] ?? ''); } catch { refuse('the export failed'); }
}
