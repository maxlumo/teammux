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
  const args = ['run', '--rm', '--init', '--name', `tmm-live-${process.pid}`];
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
  args.push(image, check);
  return { args, missing: need.filter((n) => !set(n)) };
}

/** What each check needs to run its turns (the in-container script skips a turn without them). */
const NEED = { 'kiro-v3': ['KIRO_API_KEY'], 'kiro-help': [], smoke: [], 'codex-models': [], 'codex-provider': [], 'codex-start': [], 'write-guard': [], 'ctx-echo': [], pi: [], 'pi-tools': [], asks: [], 'pi-paste': [], 'pi-start': [], 'dsh-tools': [], 'omp-tools': [], 'omp-resume': ['UST_API_KEY'], 'restore-evidence': ['UST_API_KEY'], 'restore-pi': ['UST_API_KEY'], 'codex-limit': [], 'codex-picker': [], page: [] };

async function main(args) {
  const { spawnSync } = await import('node:child_process');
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
      // Ruling 226-11 (B): kiro-v3's real help comes from a run of its own with no key in it, first.
      if (check === 'kiro-v3') {
        console.log('[live] kiro-help: the staged kiro-cli\'s --version and chat --help, in a container with no credential and no network');
        code = spawnSync('docker', liveRunArgs({ image, env: process.env, check: 'kiro-help', stage }).args, { stdio: 'inherit' }).status === 0 ? 0 : 1;
      }
      if (code === 0) code = spawnSync('docker', runArgs, { stdio: 'inherit' }).status === 0 ? 0 : 1;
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
