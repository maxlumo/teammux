#!/usr/bin/env node
// `pnpm run test:live:docker` — the ONE place a live check with real agent CLIs runs (board #55).
//
// Owner, 2026-11-06 15:07: "Why did you change the system's configuration during development?
// These are things that are forever forbidden. If you want to test, open a virtual environment in
// Docker; do not test on this machine." That day's live checks on this host relinked
// ~/.local/bin/claude four times (scratch claudes at 08:00, 08:55, 09:11; a managed fork at 09:30)
// and rewrote ~/.codex/config.toml twice (14:00, 14:20) through a scratch codex home's symlink.
//
// This file holds the host side of the rig. Its proof that the host was left alone is a snapshot of
// an ALLOW-LIST of the user's config, credential and link paths taken before and after a run
// (orchestrator 15:15): not "everything minus exclusions", because the user's own CLIs write their
// sessions and history while the rig runs, and those would be false alarms. A missing path is
// recorded as absent; one that cannot be read throws, naming it (#48: unknown is not safe).
import { createHash } from 'node:crypto';
import { lstatSync, readdirSync, readFileSync, readlinkSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';
import { sourceRevisionEnv } from './e2e-docker.mjs';

/** The user's files a managed render links or reads, relative to HOME. ~/.codex's profile layers
 * (`*.config.toml`) and every link in ~/.local/bin are added from the directory itself. */
export const HOST_FILES = ['.codex/config.toml', '.codex/auth.json', '.codex/.env', '.claude/settings.json', '.claude.json', '.config/teammux/config.toml'];

/** What stands at `p`: `sha256:<hex>` for a file, `link → <target>` for a link (never followed),
 * `dir` for a directory, null when absent. Anything that cannot be read is pushed to `bad`. */
function stateOf(p, bad) {
  let st;
  try { st = lstatSync(p); } catch (e) {
    if (e.code === 'ENOENT') return null;
    bad.push(`${p}: ${e.code ?? e.message}`);
    return undefined;
  }
  try {
    if (st.isSymbolicLink()) return `link → ${readlinkSync(p)}`;
    if (st.isDirectory()) return 'dir';
    return `sha256:${createHash('sha256').update(readFileSync(p)).digest('hex')}`;
  } catch (e) {
    bad.push(`${p}: ${e.code ?? e.message}`);
    return undefined;
  }
}

/** Whether `p` is a link; one that cannot be lstat'ed (a listable but unsearchable dir, validator-2
 * on e03f402a) is pushed to `bad`, never taken for "not a link" (#48: unknown is not safe). */
const isLink = (p, bad) => { try { return lstatSync(p).isSymbolicLink(); } catch (e) { if (e.code !== 'ENOENT') bad.push(`${p}: ${e.code ?? e.message}`); return false; } };

/** The names in `dir` that `keep` accepts; [] when it is absent; pushed to `bad` when unreadable. */
function listed(dir, keep, bad) {
  try { return readdirSync(dir).filter(keep).sort(); } catch (e) {
    if (e.code !== 'ENOENT') bad.push(`${dir}: ${e.code ?? e.message}`);
    return [];
  }
}

/** The allow-list's state under `home`, keyed by absolute path. Throws, naming every path, when any
 * of it cannot be read. */
export function hostSnapshot(home) {
  const bad = [];
  const paths = [
    ...HOST_FILES,
    ...listed(join(home, '.codex'), (n) => n.endsWith('.config.toml'), bad).map((n) => `.codex/${n}`),
    // Every LINK in ~/.local/bin (orchestrator 15:15): a CLI's updater relinks there; the user's
    // own regular files there are theirs to install and change.
    ...listed(join(home, '.local', 'bin'), (n) => isLink(join(home, '.local', 'bin', n), bad), bad).map((n) => `.local/bin/${n}`),
    // Board #166: every model catalogue a staged codex config names (absolute ones; the others are
    // refused before docker by stagedCatalogues).
    ...catalogueRefs(home, bad).filter((r) => r.path).map((r) => r.path),
  ];
  const out = {};
  for (const rel of [...new Set(paths)]) {
    const p = isAbsolute(rel) ? rel : join(home, rel);
    out[p] = stateOf(p, bad);
  }
  if (bad.length) throw new Error(`the host's config cannot be read, so it cannot be proven unchanged:\n  ${bad.join('\n  ')}`);
  return out;
}

/** Every difference between two snapshots, one line per path, in path order. */
export function hostChanges(before, after) {
  const out = [];
  for (const p of [...new Set([...Object.keys(before), ...Object.keys(after)])].sort()) {
    const a = Object.hasOwn(before, p) ? before[p] : null;
    const b = Object.hasOwn(after, p) ? after[p] : null;
    if (a === b) continue;
    if (a === null) out.push(`${p} appeared`);
    else if (b === null) out.push(`${p} was removed`);
    else if (String(a).startsWith('link') || String(b).startsWith('link')) out.push(`${p} changed (${a} is now ${b})`);
    else out.push(`${p} changed`);
  }
  return out;
}

/** The environment names a live check may receive, and nothing else (AC2). The staged codex
 * config names its key by `env_key` (UST_API_KEY on this host), so that value comes from the
 * caller's environment; claude's come with its staged settings.json, or these names. Values are
 * never read by this script. */
export const CREDENTIAL_NAMES = [
  'UST_API_KEY',
  'ANTHROPIC_BASE_URL', 'ANTHROPIC_AUTH_TOKEN', 'ANTHROPIC_API_KEY', 'ANTHROPIC_MODEL',
  'ANTHROPIC_DEFAULT_OPUS_MODEL', 'ANTHROPIC_DEFAULT_SONNET_MODEL', 'ANTHROPIC_DEFAULT_HAIKU_MODEL', 'ANTHROPIC_DEFAULT_FABLE_MODEL',
];

/** Board #226 (ruling 226-4): the host's kiro-cli for the kiro-v3 check: `~/.local/bin/kiro-cli`, a regular file
 * (a link is refused, never followed), staged read-only as /stage/kiro/kiro-cli, its sha256 printed. Its data
 * directory (~/.local/share/kiro-cli, the login store) is never staged, listed or read. Absent: [] and the
 * in-container check fails by name. */
export function stagedKiro(home) {
  const src = join(home, '.local/bin/kiro-cli');
  let st;
  try { st = lstatSync(src); } catch (e) { if (e.code === 'ENOENT') return []; throw new Error(`${src}: ${e.code ?? e.message}`); }
  if (!st.isFile()) throw new Error(`${src} is not a regular file (a link or a directory); refusing to mount it`);
  console.log(`[live] kiro-cli staged read-only: ${src.replace(home, '~')}, sha256 ${createHash('sha256').update(readFileSync(src)).digest('hex')}`);
  return [{ src, dest: 'kiro/kiro-cli' }];
}

/** The credential files the CLIs inside the rig need, measured on this host (owner 15:26: copy or
 * map them from this system): codex's provider config (config.toml, its profile layers, and
 * auth.json/.env when present) and claude's settings.json (its env block and apiKeyHelper, which is
 * `printenv <NAME>` here, a command the image has). ~/.claude.json is NOT needed: a managed claude
 * has its own CLAUDE_CONFIG_DIR, and the render writes its onboarding state. Present regular files
 * only; a link is refused, never followed into a mount. */
export function stagedCredentials(home) {
  const want = [
    ['.codex/config.toml', 'codex/config.toml'], ['.codex/auth.json', 'codex/auth.json'], ['.codex/.env', 'codex/.env'],
    ...listed(join(home, '.codex'), (n) => n.endsWith('.config.toml'), []).map((n) => [`.codex/${n}`, `codex/${n}`]),
    ['.claude/settings.json', 'claude/settings.json'],
  ];
  const out = [];
  for (const [rel, dest] of want) {
    const src = join(home, rel);
    let st;
    try { st = lstatSync(src); } catch (e) { if (e.code === 'ENOENT') continue; throw new Error(`${src}: ${e.code ?? e.message}`); }
    if (!st.isFile()) throw new Error(`${src} is not a regular file (a link or a directory); refusing to mount it`);
    out.push({ src, dest });
  }
  return out;
}

/** The codex configs the rig stages (config.toml and its `*.config.toml` profile layers), relative
 * to HOME: the ones whose catalogue references are staged with them. */
const codexConfigs = (home, bad) => ['.codex/config.toml', ...listed(join(home, '.codex'), (n) => n.endsWith('.config.toml'), bad).map((n) => `.codex/${n}`)];

/** Board #166: every `model_catalog_json` a staged codex config names, ANYWHERE in the file (a table
 * cannot hide one; codex reads the top-level key), as `{ config, value, path, why }`: `path` is the
 * absolute file to stage, or null with `why` when the value is not one we stage. A value is a TOML
 * basic string without escapes or a literal string; a relative or `~` path is refused, because
 * codex's own resolution of those is not measured here and resolving them our way could stage a
 * different file than codex reads. A config that cannot be read is pushed to `bad`. */
export function catalogueRefs(home, bad = []) {
  const out = [];
  for (const rel of codexConfigs(home, bad)) {
    const config = join(home, rel);
    let text;
    try { if (!lstatSync(config).isFile()) continue; text = readFileSync(config, 'utf8'); } catch (e) {
      if (e.code !== 'ENOENT') bad.push(`${config}: ${e.code ?? e.message}`);
      continue;
    }
    for (const m of text.matchAll(/^[ \t]*model_catalog_json[ \t]*=[ \t]*(.*?)[ \t]*(?:#.*)?$/gmu)) {
      const raw = m[1];
      const str = raw.match(/^"([^"\\]*)"$/u)?.[1] ?? raw.match(/^'([^']*)'$/u)?.[1];
      if (str === undefined) out.push({ config, value: raw, path: null, why: 'its value is not one plain string' });
      else if (!isAbsolute(str)) out.push({ config, value: str, path: null, why: 'a relative or ~ path (codex resolves it, not this rig)' });
      else out.push({ config, value: str, path: str, why: null });
    }
  }
  return out;
}

/** The staged name of one catalogue: its path's SHA-256, 16 hex (one name per path; a path named by
 * two configs is staged once). */
export const catalogueName = (path) => `${createHash('sha256').update(path).digest('hex').slice(0, 16)}.json`;

/** Board #166: the catalogues to stage read-only with the codex configs, or a refusal naming the
 * config and the path: absent, a link, not a regular file, unreadable (read once here), relative,
 * or not one string. Called before docker builds or runs anything. */
export function stagedCatalogues(home) {
  const bad = [];
  const refs = catalogueRefs(home, bad);
  const refused = [...bad];
  const out = new Map();
  for (const r of refs) {
    if (!r.path) { refused.push(`${r.config} names model_catalog_json ${JSON.stringify(r.value)}: ${r.why}`); continue; }
    let st;
    try { st = lstatSync(r.path); } catch (e) { refused.push(`${r.config} names ${r.path}: ${e.code === 'ENOENT' ? 'absent' : (e.code ?? e.message)}`); continue; }
    if (!st.isFile()) { refused.push(`${r.config} names ${r.path}: not a regular file (a link, a directory or other)`); continue; }
    try { readFileSync(r.path); } catch (e) { refused.push(`${r.config} names ${r.path}: unreadable (${e.code ?? e.message})`); continue; }
    const had = out.get(r.path);
    out.set(r.path, { src: r.path, dest: `codex-catalog/${catalogueName(r.path)}`, configs: [...(had?.configs ?? []), r.config] });
  }
  if (refused.length) throw new Error(`a staged codex config names a model catalogue the rig cannot stage; refusing before docker:\n  ${refused.join('\n  ')}`);
  return [...out.values()];
}

/** Board #166 round 1: a source path docker's `--mount` record cannot carry literally. The CLI reads
 * the value as ONE CSV record (docker/cli opts/mount.go: encoding/csv, then each field split at its
 * first '=' and its value compared with its trimmed form). Measured on this host's docker (logged
 * worktree temp/166/mountgrammar, docker create + inspect): ',' and '"' fail to parse, a newline
 * mounts nothing (the record ends), trailing whitespace is refused; a space inside, '=', a tab
 * inside and "'" mount literally. Leading whitespace is the same trimmed-value check (not measured:
 * every staged path is absolute). So exactly ',', '"', CR, LF and leading or trailing whitespace
 * are refused; no quoting scheme (a refusal is the smaller, closed rule). Returns the reason, or
 * null. */
export function unmountable(path) {
  if (/[,"\r\n]/u.test(path)) return 'it holds a character docker\'s --mount record cannot carry (",", \'"\', a line break)';
  if (/^\s|\s$/u.test(path)) return 'it starts or ends with whitespace, which docker\'s --mount record trims';
  return null;
}

/** The one `--mount` argument for a staged file: read-only under /stage. Throws, naming the path (and
 * for a catalogue the configs that name it) and the reason, for a path the record cannot carry. */
export function mountArg({ src, dest, configs }) {
  const why = unmountable(src);
  if (why) throw new Error(`refusing before docker: ${src}${configs ? ` (named by ${configs.join(', ')})` : ''} cannot be mounted: ${why}`);
  return `type=bind,src=${src},dst=/stage/${dest},readonly`;
}

/** `docker run` arguments for one live check: `-e NAME` (name only: Docker copies the value from
 * this process's environment) for each allow-listed name that is set, nothing of the host mounted,
 * removed at exit. `missing`: the `need`ed names that are unset or empty. */
export function liveRunArgs({ image, env, need = [], check, stage = [], turns = false }) {
  const set = (n) => typeof env[n] === 'string' && env[n] !== '';
  // Board #283: the daemon keeps no copy of the container's output (its json log is the second sink).
  const args = ['run', '--rm', '--init', '--log-driver', 'none', '--name', `tmm-live-${process.pid}`];
  // Board #226: kiro-v3 gets ONLY its own key (by name) and none of the other CLIs' credentials; kiro-help (ruling
  // 226-11 (B)) gets NO credential at all and no network, so its raw output may be exported.
  const names = check === 'kiro-help' ? [] : check === 'kiro-v3' ? ['KIRO_API_KEY'] : CREDENTIAL_NAMES;
  for (const n of names) if (set(n)) args.push('-e', n);
  // Board #224: which names were passed (names only), so the entrypoint writes exactly those into its
  // own user's login profile, where a gateway-started tmux server (#210's login_env) finds them. The two
  // kiro checks keep #226's own arrangement, unchanged.
  const passed = names === CREDENTIAL_NAMES ? names.filter(set) : [];
  if (passed.length) args.push('-e', `TMM_LIVE_CREDENTIAL_NAMES=${passed.join(',')}`);
  if (check === 'kiro-help') args.push('--network', 'none');
  if (check === 'kiro-v3' && turns) args.push('-e', 'TMM_KIRO_TURNS=1');
  // Board #166 (ruling 1, one parser): the catalogues' (original path, staged name) pairs, as the
  // run's own argument. THIS script is the only reader of the configs' grammar; live-check.sh only
  // replaces these literal paths in its copies and fails if any assignment names anything else. A
  // variable the rig sets itself, by value: paths are not credentials, and it is no host file.
  const pairs = stage.filter((s) => s.dest.startsWith('codex-catalog/')).map((s) => [s.src, s.dest.slice('codex-catalog/'.length)]);
  if (pairs.length) args.push('-e', `TMM_LIVE_CATALOGUES=${JSON.stringify(pairs)}`);
  // Each staged file read-only under /stage; the entrypoint copies it into the container's HOME.
  for (const one of stage) args.push('--mount', mountArg(one));
  // Board #283 (ruling 283-4 (H)): the check runs under a HARD LIFETIME inside the container: coreutils' timeout as
  // the entry, TERM at the limit, KILL after the grace, so the entry script ends whatever it traps; the container ends
  // when its first process does, taking the gateway, tmux and the agents with it, and --rm removes it.
  args.push('--entrypoint', 'timeout', image, `--kill-after=${KILL_GRACE_S}s`, `${LIFETIME_S}s`, ENTRY, check);
  return { args, missing: need.filter((n) => !set(n)) };
}

/** Board #283 (rulings 283-1, 283-2): THE ONE FILTER at the one sink. Every byte a live container writes to its
 * stdout or stderr passes through it before it reaches this process's own output (the terminal, a log, a task's last
 * lines). It is a BOUND ON SECRETS in what is written, not a closed grammar: text made of the check script's own words
 * still passes in a pane's order, and a pane could forge a prefixed line, so the EXIT CODE is the verdict, never a
 * printed word. What passes: whole non-empty lines (`LINE_CAP`) that begin with the check being run's prefix (never a
 * line beginning `[live]`, which is the host's alone); the rest cut at blanks into tokens, each whole or not at all:
 * every character printable ASCII or one the script's own text holds, every word (a maximal run of [A-Za-z0-9]) a word
 * of the script's text or digits, and at most `NUMBER_DIGITS` digits in the whole token; a token that fails is shown
 * as `…`, and the filter writes one space between tokens. Everything else is withheld and counted. */
export const LINE_CAP = 4096;
/** The most digits one printed token holds: a date (2026-12-11, 8) and codex-limit's first bisection bound, 64 MiB =
 * 67108864 bytes (live-check.sh `hi=$((64 * 1024 * 1024))`, 8); a version, a time, a pid or a count holds fewer. */
export const NUMBER_DIGITS = 8;
const WORD = /[A-Za-z0-9]+/gu;
const HOST = '[live]';
export const CREDENTIALS_PREFIX = 'live-check: credentials for the login shell: ';

/** The vocabulary of a check: the words and the non-ASCII characters of the script text(s) it runs. `wordsToo`
 * false: characters only (kiro-help, whose container holds no key). */
export function vocabulary(texts, { wordsToo = true } = {}) {
  const words = new Set();
  const chars = new Set();
  for (const text of texts) {
    for (const w of text.match(WORD) ?? []) words.add(w);
    for (const c of text) if (c > '\x7e') chars.add(c);
  }
  return { words: wordsToo ? words : null, chars };
}

/** One token, judged whole: true when every character passes (printable ASCII but the blank, or one the script's
 * text holds) and, unless `words` is null, every word is the script's or digits, and the token's digits, all of
 * them, at most NUMBER_DIGITS. */
export function tokenPasses(token, { words, chars }) {
  for (const c of token) if (!((c > ' ' && c <= '\x7e') || chars.has(c))) return false;
  if (words === null) return true;
  for (const w of token.match(WORD) ?? []) if (!/^[0-9]+$/u.test(w) && !words.has(w)) return false;
  // Every digit of the token counts, those inside a word of the script too (validator-2: 'a1-a2-…' evaded it).
  return (token.match(/[0-9]/gu) ?? []).length <= NUMBER_DIGITS;
}

/** One whole line as it will be WRITTEN: `{ text, withheld }` (its prefix, then its tokens with one space between,
 * each failing token as `…`, and how many), or null when the line has no admitted prefix. `prefix`: the list a line
 * must begin with one of; null: none is required (kiro-v3, whose export writes its closed report's lines bare;
 * kiro-help). The final decision is `admit`'s, on this text. */
export function judgeLine(line, { prefix, vocab }) {
  const head = prefix === null ? '' : prefix.find((p) => line.startsWith(p));
  if (head === undefined) return null;
  let withheld = 0;
  const tokens = line.slice(head.length).split(/[ \t]+/u).filter(Boolean).map((t) => {
    if (tokenPasses(t, vocab)) return t;
    withheld++;
    return '…';
  });
  return { text: head + tokens.join(' '), withheld };
}

/** The state both of a container's streams share, in every mode: whether the credentials line was written, and
 * whether any other line was (ruling 283-3 (A): it is the run's first line, once). */
export function sharedState() {
  return { credentialsSeen: false, otherSeen: false };
}

/** THE ONE EMIT POINT (ruling 283-3 (A)): the FINAL text of a line, after every normalisation, is admitted or not
 * here and nowhere else: under the cap; not beginning with '[live]'; printable characters only (or the script's own);
 * one space between tokens, none leading or trailing; each token the script's words and digits with at most
 * NUMBER_DIGITS digits in it, or `…` (unless the vocabulary judges no words: kiro-help); a line beginning with the
 * credentials prefix only as the run's first line, once. True when it may be written; it records what was written. */
export function admit(text, { vocab, state }) {
  if (text.length > LINE_CAP || text.startsWith(HOST) || text === '') return false;
  if (/^ | $| {2}/u.test(text)) return false;
  const credentials = text.startsWith(CREDENTIALS_PREFIX);
  // Each token the script's or the filter's own `…`; tokenPasses also allows only printable or the script's characters.
  if (!text.split(' ').every((t) => t === '…' || tokenPasses(t, vocab))) return false;
  if (credentials && (state.credentialsSeen || state.otherSeen)) return false;
  if (credentials) state.credentialsSeen = true;
  else state.otherSeen = true;
  return true;
}

/** A stream's chunks assembled into whole lines (LF and CR both end one; an empty line is dropped, not counted),
 * each judged, then admitted or not at the one emit point; `emit` gets what is admitted. An unterminated last line
 * and an over-long one are withheld whole, never emitted in part. Counts the non-empty lines and the tokens it
 * withheld. */
export function lineFilter({ prefix, vocab, emit, state = sharedState() }) {
  let buf = '';
  let over = false;
  const counts = { lines: 0, tokens: 0 };
  // The one emit point: the final text admitted, and the line's end written here (the text holds no CR or LF).
  const emitLine = (text) => {
    if (!admit(text, { vocab, state })) return false;
    emit(`${text}\n`);
    return true;
  };
  const take = (line) => {
    const long = over;
    over = false;
    if (!long && line === '') return;
    const out = long || line.length > LINE_CAP ? null : judgeLine(line, { prefix, vocab });
    if (out === null || !emitLine(out.text)) counts.lines++;
    else counts.tokens += out.withheld;
  };
  return {
    counts,
    push(chunk) {
      buf += chunk;
      let at;
      while ((at = buf.search(/[\r\n]/u)) >= 0) {
        take(buf.slice(0, at));
        buf = buf.slice(at + 1);
      }
      if (buf.length > LINE_CAP) { over = true; buf = ''; }
    },
    end() {
      if (buf.length || over) counts.lines++;
      buf = '';
      over = false;
    },
  };
}

/** The script text(s) a check's container runs, the vocabulary its output is judged by: live-check.sh, and for
 * kiro-v3 its step script and its export program too (the export's closed report is written in their words). */
export function scriptsOf(check) {
  return check === 'kiro-v3' ? ['docker/live/live-check.sh', 'docker/live/kiro-v3.sh', 'docker/live/kiro-export.mjs'] : ['docker/live/live-check.sh'];
}

/** The prefixes a line must begin with to be considered: the check being run's own; for smoke, which is the script's
 * final block and names its two backends instead (`for b in codex claude; do … echo "live-check: $b: PASS …"`), those
 * two; and the entrypoint's credentials line (#224), once and first (`lineFilter`). kiro-v3 (its export program writes
 * the closed report's lines bare, `step 3 … ok`) and kiro-help (no key in its container: no credential, no network)
 * are judged without one (null). */
export const SMOKE_BACKENDS = ['codex', 'claude'];
export function prefixOf(check) {
  if (check === 'kiro-v3' || check === 'kiro-help') return null;
  const own = check === 'smoke' ? SMOKE_BACKENDS : [check];
  return [...own.map((c) => `live-check: ${c}: `), CREDENTIALS_PREFIX];
}

/** How long a helper (`docker kill`, the signal handler's kill) may take before it counts as no answer: docker's
 * own longest wait for a container to end is `docker stop`'s default grace, 10 s, after which it kills; neither helper
 * waits for anything at all, so an answer later than that is a daemon that is not answering. */
export const KILL_DEADLINE_MS = 10_000;
/** The image's own entry for the live target (docker/validator/Dockerfile: COPY … /usr/local/bin/live-check,
 * ENTRYPOINT ["live-check"]), named again here because timeout runs it (a source row holds the two equal). */
export const ENTRY = 'live-check';
/** The hard lifetime of every live container (283-4 (H)), DERIVED: the longest check measured on this host,
 * restore-evidence, took 1,287 s for the whole runner (#224, 2026-12-11, image build included); twice that, rounded
 * up to the next quarter hour: 2,700 s. kiro-v3 was not timed tonight; its steps carry their own deadlines. */
export const LIFETIME_S = 2700;
/** timeout's grace between its TERM and its KILL. */
export const KILL_GRACE_S = 30;
/** The docker CLIENT is a helper too (283-4 (S2)): past the lifetime, the grace and a margin it is ended. */
export const CLIENT_DEADLINE_MS = (LIFETIME_S + KILL_GRACE_S + 60) * 1000;

/** The exits that are not the check's own verdict (docker run's and coreutils timeout's references; the two share
 * 125, 126 and 127): said by the HOST in its own words, since the container's and docker's text are withheld. */
export const EXITS = {
  124: `the check passed its time limit of ${LIFETIME_S} s and was ended (TERM)`,
  125: 'docker, or the time limit\'s runner, failed before the check (the daemon, the arguments, or timeout itself)',
  126: 'the entry could not be invoked',
  127: 'the entry was not found (docker or timeout)',
  137: `the check passed its time limit of ${LIFETIME_S} s and was killed after ${KILL_GRACE_S} s more (KILL)`,
};

/** Run one helper docker command (`docker ps`, `docker kill`) with a lifetime the runner enforces (ruling 283-4
 * (S2)): it resolves `{ code, out }` once (`code` null when it could not be spawned, failed, or did not answer within
 * `deadlineMs`; `out` its stdout, read here and never written); at the deadline the helper is killed and no longer
 * referenced, so nothing it does can keep this process alive. */
export function helper(spawn, args, deadlineMs) {
  return new Promise((resolve) => {
    let settled = false;
    let proc = null;
    let out = '';
    const done = (code) => { if (settled) return; settled = true; clearTimeout(timer); resolve({ code, out }); };
    const timer = setTimeout(() => {
      try { proc?.kill('SIGKILL'); } catch { /* already gone */ }
      proc?.unref?.();
      done(null);
    }, deadlineMs);
    try {
      proc = spawn('docker', args, { stdio: ['ignore', 'pipe', 'ignore'] });
      proc.stdout?.setEncoding?.('utf8');
      proc.stdout?.on?.('data', (c) => { out += c; });
      proc.on('error', () => done(null));
      proc.on('close', (code) => done(typeof code === 'number' ? code : null));
    } catch { done(null); }
  });
}

/** Run docker with `args`, its stdout and stderr PIPED through the filter and nothing else: the one reader of the
 * container's output. FAIL CLOSED, one road for every way the filter can fail (an exception, a read error on either
 * pipe, a write error on this process's own output, docker's spawn error, an exception at the close): everything
 * after it is withheld and the answer is non-zero. AFTER THE CLIENT ENDS, FOR ANY REASON, the runner asks docker
 * whether the container it named still exists and acts on the answer (283-4 (S1)): gone is the only 'confirmed
 * ended'; exists: `docker kill` by its name and ask again; still exists, or no answer: one line naming it, non-zero.
 * Only a run in which docker never started asks nothing. Every helper has a deadline (S2). An unreadable vocabulary
 * runs nothing. Never a fall back to inherited output. Resolves the exit code, once. */
export function runFiltered({ args, check, repo, spawn, read = readFileSync, out = process.stdout, err = process.stderr, log = console.error, killDeadlineMs = KILL_DEADLINE_MS, clientDeadlineMs = CLIENT_DEADLINE_MS, filterOf = lineFilter }) {
  let vocab;
  try {
    // kiro-help's container holds no key (liveRunArgs: no name, no network), so its raw help may be exported
    // (226-11 (B)): only its lines and characters are judged, not its words.
    vocab = vocabulary(scriptsOf(check).map((f) => read(join(repo, f), 'utf8')), { wordsToo: check !== 'kiro-help' });
  } catch {
    log('[live] FAIL: the filter\'s vocabulary could not be read: docker was not run');
    return Promise.resolve(1);
  }
  return new Promise((resolve) => {
    const name = args[args.indexOf('--name') + 1];
    let broken = false;
    let ended = false;
    let child = null;
    let started = false;
    const fail = (why) => {
      if (broken || ended) return;
      broken = true;
      log(`[live] FAIL: the run failed (${why}): everything after it is withheld`);
      try { child?.kill('SIGKILL'); } catch { /* already gone */ }
    };
    // The one ending, once (ruling 283-4 (K)): a clean zero exit with no failure is the only end that asks nothing.
    // Every other end of a client that started withholds from then on, sends ONE best-effort 'docker kill' of the
    // exact name, answers non-zero, and says what it DID and the bound; it infers nothing about the container,
    // which cannot outlive its lifetime (H) whatever happens here.
    const end = async (code) => {
      if (ended) return;
      ended = true;
      const clean = !broken && code === 0;
      if (started && !clean) {
        // Also after a plain failed check, whose container has normally ended already: the answer is then non-zero
        // and means nothing about a fault (the reviewer's (K1)), so the line only says what was asked and answered.
        const { code: k } = await helper(spawn, ['kill', name], killDeadlineMs);
        const answer = k === null ? `no answer within ${killDeadlineMs / 1000} s` : `exit ${k}`;
        log(`[live] not a clean end: asked 'docker kill ${name}', docker answered ${answer}; the container cannot outlive its time limit of ${LIFETIME_S} s`);
      }
      resolve(clean ? 0 : 1);
    };
    try {
      child = spawn('docker', args, { stdio: ['ignore', 'pipe', 'pipe'] });
    } catch {
      log('[live] FAIL: docker could not be spawned; no container was started');
      end(1);
      return;
    }
    const prefix = prefixOf(check);
    const state = sharedState();
    for (const to of [out, err]) to.on?.('error', () => fail('a write to this process\'s output failed'));
    const streams = [[child.stdout, out], [child.stderr, err]].map(([from, to]) => {
      const f = filterOf({ prefix, vocab, state, emit: (t) => to.write(t) });
      from.setEncoding('utf8');
      from.on('data', (chunk) => { if (broken) return; try { f.push(chunk); } catch { fail('an exception in the filter'); } });
      from.on('error', () => fail('a read error on a pipe'));
      return f;
    });
    child.on('spawn', () => { started = true; });
    // The client's own lifetime (S2): past it, the same road, without waiting for a close that may never come.
    const clientTimer = setTimeout(() => {
      fail('the docker client outlived its deadline');
      child.unref?.();
      for (const st of [child.stdout, child.stderr]) { try { st.destroy?.(); } catch { /* already gone */ } }
      end(1);
    }, clientDeadlineMs);
    child.on('error', () => {
      if (!started) log('[live] FAIL: docker could not be spawned; no container was started');
      fail('docker\'s spawn failed');
      clearTimeout(clientTimer);
      end(1);
    });
    let closeSeen = false;
    child.on('close', (code) => {
      if (closeSeen) return;
      closeSeen = true;
      clearTimeout(clientTimer);
      try { for (const f of streams) f.end(); } catch { fail('an exception at the close'); }
      const lines = streams.reduce((n, f) => n + f.counts.lines, 0);
      const tokens = streams.reduce((n, f) => n + f.counts.tokens, 0);
      log(`[live] the filter withheld ${lines} non-empty line(s) and ${tokens} token(s) of the container's output`);
      if (Object.hasOwn(EXITS, code)) log(`[live] exit ${code}: ${EXITS[code]}`);
      if (code === null) log('[live] the docker client was ended by a signal');
      end(code ?? 1);
    });
  });
}

/** What each check needs to run its turns (the in-container script skips a turn without them). */
const NEED = { 'kiro-v3': ['KIRO_API_KEY'], 'kiro-help': [], smoke: [], 'codex-models': [], 'codex-provider': [], 'codex-start': [], 'write-guard': [], 'ctx-echo': [], 'long-echo': ['UST_API_KEY'], pi: [], 'pi-tools': [], asks: [], 'pi-paste': [], 'pi-start': [], 'dsh-tools': [], 'omp-tools': [], 'omp-resume': ['UST_API_KEY'], 'restore-evidence': ['UST_API_KEY'], 'restore-pi': ['UST_API_KEY'], 'codex-limit': [], 'codex-picker': [], page: [] };

async function main(args) {
  const { spawn, spawnSync } = await import('node:child_process');
  const { homedir } = await import('node:os');
  const { fileURLToPath } = await import('node:url');
  const check = args.find((a) => !a.startsWith('-')) ?? 'smoke';
  if (!Object.hasOwn(NEED, check)) { console.error(`[live] unknown check '${check}' (known: ${Object.keys(NEED).join(', ')})`); return 2; }
  const repo = fileURLToPath(new URL('..', import.meta.url));
  const home = homedir();
  const before = hostSnapshot(home);
  console.log(`[live] host snapshot: ${Object.keys(before).length} config, credential and link paths`);
  // Everything to stage, and every refusal (a file, or a path the mount record cannot carry), before
  // docker builds or runs anything (#166).
  // Board #226: kiro-v3 stages the host's kiro-cli binary alone (read-only; one ELF, never its data directory),
  // and no other CLI's credential file.
  const kiro = check === 'kiro-v3' || check === 'kiro-help';
  const stage = kiro ? stagedKiro(home) : [...stagedCredentials(home), ...stagedCatalogues(home)];
  const image = 'tmm-live:local';
  const { args: runArgs, missing } = liveRunArgs({ image, env: process.env, need: NEED[check], check, stage, turns: args.includes('--turns') });
  // The image's stamp (board #220, leader 16:33: rig evidence names its build): the checkout's
  // public revision as build args, the one rule e2e-docker uses (#368); it LABELS this checkout.
  const rev = sourceRevisionEnv({});
  const stamp = ['SOURCE_COMMIT', 'SOURCE_TIME'].filter((k) => rev[k]).flatMap((k) => ['--build-arg', `${k}=${rev[k]}`]);
  const built = spawnSync('docker', ['build', '-f', 'docker/validator/Dockerfile', '--target', 'live', ...stamp, '-t', image, '.'], { cwd: repo, stdio: 'inherit' });
  let code = built.status === 0 ? 0 : 1;
  if (code === 0) {
    console.log(`[live] staged read-only: ${stage.length ? stage.map((s) => s.src.replace(home, '~')).join(', ') : 'none'}`);
    const catalogues = stage.filter((s) => s.dest.startsWith('codex-catalog/'));
    console.log(`[live] staged codex catalogue: ${catalogues.length ? catalogues.map((s) => `${s.configs.map((c) => c.replace(home, '~')).join(' and ')} -> ${s.src.replace(home, '~')} (as ${s.dest})`).join('; ') : 'none named (codex lists its own)'}`);
    if (missing.length) { console.error(`[live] not set: ${missing.join(', ')}`); code = 2; } else {
      const passed = CREDENTIAL_NAMES.filter((n) => runArgs.includes(n));
      // Credentials by NAME only; TMM_LIVE_CATALOGUES carries paths, not secrets.
      console.log(`[live] credentials passed by name: ${passed.length ? passed.join(', ') : 'none'}`);
      // An interrupted runner (Ctrl-C, a task's stop) ends the container by name first: the client's death alone
      // would leave it running with the credentials until its check ended. A SIGKILL cannot be caught (named).
      const stop = (sig) => { spawnSync('docker', ['kill', `tmm-live-${process.pid}`], { stdio: 'ignore', timeout: KILL_DEADLINE_MS, killSignal: 'SIGKILL' }); process.exit(sig === 'SIGINT' ? 130 : sig === 'SIGHUP' ? 129 : 143); };
      process.once('SIGINT', stop);
      process.once('SIGTERM', stop);
      process.once('SIGHUP', stop);
      // Ruling 226-11 (B): kiro-v3's real help comes from a run of its own with no key in it, first.
      if (check === 'kiro-v3') {
        console.log('[live] kiro-help: the staged kiro-cli\'s --version and chat --help, in a container with no credential and no network');
        code = await runFiltered({ args: liveRunArgs({ image, env: process.env, check: 'kiro-help', stage }).args, check: 'kiro-help', repo, spawn });
      }
      if (code === 0) code = await runFiltered({ args: runArgs, check, repo, spawn });
    }
  } else console.error('[live] the image did not build');
  const changes = hostChanges(before, hostSnapshot(home));
  if (changes.length) {
    console.error(`[live] FAIL: the host's config changed during the run:\n  ${changes.join('\n  ')}`);
    return 1;
  }
  console.log(`[live] host config unchanged (${Object.keys(before).length} paths)`);
  console.log(code === 0 ? '[live] PASS' : '[live] FAIL');
  return code;
}

if (process.argv[1] && (await import('node:url')).fileURLToPath(import.meta.url) === process.argv[1]) {
  main(process.argv.slice(2)).then((c) => { process.exitCode = c; }, (e) => { console.error(`[live] ${e.message}`); process.exitCode = 2; });
}
