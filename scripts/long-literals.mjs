// Board #251 (the owner, 2026-12-10 10:36: "测试里不准出现长字面量"): a test holds no long hex or base64 literal;
// it MAKES the value at run time. This is the count ratchet over every tracked text file, in the sleep pin's form
// (src-tauri/src/sleep_pin_tests.rs): counted by file, a rise fails by name, a fall fails until its row is lowered,
// so the baseline only shrinks. The rule is the intent (testing.md § No long literal in a test); the pattern is
// only what a scan can see. NAMED LIMITS: a literal split across concatenated strings, decoded from a shorter
// form by a call, or written unquoted, is the same literal and this scan does not see it; the reviewer reads for
// those. The ONE exemption (the owner, 2026-12-11 09:40, answer EXEMPT to ask #33480; board #272) is EXEMPT below:
// the lockfiles' checksum lines and the Noise manifest's hash fields, each a whole line of one shape in one file.
// The row guards against FORGETTING in this repository as git presents it (its index, replacement off, UTF-8
// names, the repository at cwd whatever GIT_DIR and its kin say); a repository arranged to answer differently
// (grafts, alternates configured in it, another git first on PATH, a clean/smudge or textconv filter) is a named
// limit (ruling 251-5).
import { spawnSync } from 'node:child_process';
import { withoutRedirects } from './git-env.mjs';

/** THE pattern, stated once (ruling 251-3 (1)): a UNION, never narrower than the push scan's own
 * (temp/ops/push-main.sh, line 13, `l=`), between single, double or backtick quotes:
 *   (a) a hex run of 40 or more;
 *   (b) the OLD base64 class `[A-Za-z0-9+/]{48,}` with its padding, with no condition, as the push scan has it;
 *   (c) the URL-safe class `[A-Za-z0-9_-]{48,}` (base64url, this project's spelling for codes and keys) holding a
 *       digit, an upper-case and a lower-case letter. NAMED LIMIT, (c) only: a URL-safe run lacking one of the
 *       three is taken for a name, since quoted snake_case and kebab-case names are of that class (measured on
 *       #251: 600+ in this tree without the condition).
 * PCRE syntax (the look-aheads), so a shell reads it with `grep -P`, never `grep -E`. */
const Q = "['\"`]";
const URLSAFE = '[A-Za-z0-9_-]';
export const PATTERN = `${Q}[A-Fa-f0-9]{40,}${Q}|${Q}[A-Za-z0-9+/]{48,}={0,2}${Q}|${Q}(?=${URLSAFE}*[0-9])(?=${URLSAFE}*[A-Z])(?=${URLSAFE}*[a-z])${URLSAFE}{48,}${Q}`;

/** The values not counted (the owner, 2026-12-11 09:40: "扫描固定豁免这两类：Cargo.lock 的 checksum 行，和这一个
 * manifest.json 的哈希字段；其他位置照旧拦"): by exact path, on a WHOLE line of the shape (no other text on it),
 * the 64-hex value only (`hash`); the rest of that line is counted (validator, #272: a long field NAME on an exempt
 * line is another literal). The manifest's indent is spaces, as noise:wasm writes it (ruling 272-1: the two
 * languages' \s differ). The same line in any other file, and any other literal in these, is counted. The push scan keeps its own copy
 * (temp/ops/push-filter.py), independent on purpose; the two are compared at review, not shared. */
export const EXEMPT = [
  { path: 'src-tauri/Cargo.lock', line: /^checksum = "(?<hash>[0-9a-f]{64})"$/du },
  { path: 'crates/noise-wasm/Cargo.lock', line: /^checksum = "(?<hash>[0-9a-f]{64})"$/du },
  { path: 'src/lib/core/noise/manifest.json', line: /^ +"[A-Za-z0-9_./-]+": "(?<hash>[0-9a-f]{64})",?$/du },
];

/** file → its count today, recounted with the union PATTERN (ruling 251-3 (1)). Every row equals that file's count
 * on origin/main (f338f933) when the rule came. Lower a row when a literal goes; never raise one; a file not listed
 * holds none. */
export const BASELINE = new Map([
  ['assets/icon.svg', 1],
  ['public/assets/icon.svg', 1],
  ['scripts/mac-check.test.ts', 6],
  ['scripts/scratch-env.test.ts', 5],
  ['scripts/wry-chrome-client.test.ts', 4],
  ['src-tauri/src/agent_notifications.rs', 1],
  ['src-tauri/src/backends/shared.rs', 2],
  ['src-tauri/src/projects/managed.rs', 7],
  ['src-tauri/src/server/download.rs', 1],
  ['src-tauri/src/server/wire.rs', 4],
  ['src/lib/core/qr.test.ts', 1],
  ['src/lib/core/ws.test.ts', 4],
]);

// The ratchet's git calls answer for the repository at `cwd` (ruling 251-5, amended): the redirect variables are
// removed through the ONE list (git-env.mjs, board #253). The isolated runner sets none of them (measured: `env`
// inside it holds no GIT_ variable), so none is kept.
const gitEnv = () => withoutRedirects();

/** The count by file of PATTERN's matches in the tracked text files of the repository at `cwd`, as a Map (a
 * file named `constructor` or `__proto__` is a name like any other; ruling 251-3 (2)). What is read is the INDEX
 * BLOB of each path (ruling 251-4): its oid from `git ls-files -z -s` (NUL-separated, whole names), its bytes from
 * one `git cat-file --batch`, every git call with `--no-replace-objects` (ruling 251-5), cut by each header's byte size, each header's oid checked
 * against the staged one. A path that is not UTF-8 fails by name. So a symlink is its link text whatever
 * `core.symlinks` checked out, a file under skip-worktree or assume-unchanged is what git holds, and an UNSTAGED
 * edit is not counted until it is staged. A submodule (160000) is skipped; an UNMERGED path (a stage other than
 * 0) fails by name, never counted once per stage; a blob with a NUL in its first 8000 bytes is binary (git's own test) and skipped. */
export function countLiterals(cwd) {
  const env = gitEnv();
  const r = spawnSync('git', ['--no-replace-objects', 'ls-files', '-z', '-s'], { cwd, env, maxBuffer: 64 << 20 });
  if (r.status !== 0) throw new Error(`git ls-files failed (${r.status}): ${String(r.stderr).trim()}`);
  const blobs = new Map(); // path -> [stage, oid]
  // Names are decoded STRICTLY: two distinct byte names must never collapse into one row (validator, #251), so a
  // path that is not UTF-8 fails by name (its bytes in hex) instead of being read lossily.
  const utf8 = new TextDecoder('utf-8', { fatal: true });
  for (const raw of splitNul(r.stdout)) {
    let entry;
    try { entry = utf8.decode(raw); } catch { throw new Error(`${escaped(raw.subarray(raw.indexOf(0x09) + 1))} is not a UTF-8 path: the count cannot name it`); }
    const [meta, file] = [entry.slice(0, entry.indexOf('\t')), entry.slice(entry.indexOf('\t') + 1)];
    const [mode, oid, stage] = meta.split(' ');
    if (stage !== '0') throw new Error(`${file} is unmerged: the count needs a merged index`);
    if (mode === '160000') continue;
    blobs.set(file, [stage, oid]);
  }
  const files = [...blobs.keys()];
  // --no-replace-objects: the bytes of THE staged oid, never what a replacement ref puts in its place (validator,
  // #251: a `git replace` made the count read other bytes).
  const batch = spawnSync('git', ['--no-replace-objects', 'cat-file', '--batch'], { cwd, env, input: files.map((f) => blobs.get(f)[1]).join('\n') + '\n', maxBuffer: 1 << 30 });
  if (batch.status !== 0) throw new Error(`git cat-file failed (${batch.status}): ${String(batch.stderr).trim()}`);
  const buf = batch.stdout;
  const re = new RegExp(PATTERN, 'gu');
  const out = new Map();
  let at = 0;
  for (const file of files) {
    const nl = buf.indexOf(0x0a, at);
    const [got, type, size] = buf.subarray(at, nl).toString('utf8').split(' ');
    if (type === undefined || size === undefined || got !== blobs.get(file)[1]) throw new Error(`git cat-file: no blob ${blobs.get(file)[1]} for ${JSON.stringify(file)}`);
    const bytes = buf.subarray(nl + 1, nl + 1 + Number(size));
    at = nl + 1 + Number(size) + 1;
    if (type !== 'blob' || bytes.subarray(0, 8000).includes(0)) continue;
    const exempt = EXEMPT.find((e) => e.path === file)?.line;
    // On an exempt line only the hash's own characters go (by its position), so the rest of the line is counted.
    const unhashed = (l) => { const at = exempt.exec(l)?.indices?.groups?.hash; return at ? l.slice(0, at[0]) + l.slice(at[1]) : l; };
    const text = exempt ? bytes.toString('utf8').split('\n').map(unhashed).join('\n') : bytes.toString('utf8');
    const n = text.match(re)?.length ?? 0;
    if (n) out.set(file, n);
  }
  return out;
}

/** A path's bytes shown escaped: printable ASCII as it is, every other byte as \\xNN. */
const escaped = (b) => [...b].map((c) => (c >= 0x20 && c < 0x7f && c !== 0x5c ? String.fromCharCode(c) : `\\x${c.toString(16).padStart(2, '0')}`)).join('');

/** The NUL-terminated records of `buf`, as bytes. */
function splitNul(buf) {
  const out = [];
  for (let at = 0; at < buf.length;) {
    const end = buf.indexOf(0, at);
    if (end < 0) { out.push(buf.subarray(at)); break; }
    if (end > at) out.push(buf.subarray(at, end));
    at = end + 1;
  }
  return out;
}

/** Every way `counts` differs from `baseline`, each by file, in one sentence. Both are read as maps of their
 * OWN entries (a Map, or an object's own properties), so no inherited name is ever a count. */
export function judge(counts, baseline = BASELINE) {
  const asMap = (m) => (m instanceof Map ? m : new Map(Object.entries(m)));
  const now = asMap(counts), then = asMap(baseline);
  const why = [];
  for (const f of [...new Set([...now.keys(), ...then.keys()])].sort()) {
    const n = now.get(f) ?? 0, t = then.get(f) ?? 0;
    if (n > t) why.push(`${f}: ${n} long literal(s), the baseline allows ${t}: make the value at run time (testing.md § No long literal in a test)`);
    else if (n < t) why.push(`${f}: ${n} long literal(s), fewer than its row's ${t}: lower the row in scripts/long-literals.mjs`);
  }
  return why;
}
