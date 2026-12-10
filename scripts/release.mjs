#!/usr/bin/env node
// `pnpm run release` (board #232): build the release assets of THIS commit into
// <checkout>/temp/release/<tag>/, print the commit, the tag and every asset's
// SHA-256, and publish nothing. Publishing (the tag, the GitHub release, its
// assets) is the leader's separate step, in docs/conventions/development.md.
//
// One command, run where it is:
//   - on Linux it builds tmm for x86_64 and aarch64 Linux as MUSL STATIC
//     binaries (no glibc floor: measured on debian:9, centos:7, alpine) inside
//     a container built from docker/release/Dockerfile (rust pinned by
//     digest, zig and cargo-zigbuild by version), as the host's own user;
//   - on a Mac it builds tmm for arm64 macOS with the cargo that is there.
// Both build a copy of the commit (`git archive HEAD` into temp/release/work/src,
// the checkout's node_modules linked in) and write only under
// <checkout>/temp/release (that copy and its web UI build, the target dir, a
// private CARGO_HOME, the zig cache, the assets), and stamp the build with SOURCE_COMMIT and
// SOURCE_TIME (the commit and its commit time, board #368), so the stamp says
// the commit and two builds of one commit stamp the same minute.
//
// Each asset is tmm-<os>-<arch>.tar.gz holding tmm, LICENSE and teams/dev.json
// (the team the guide saves with 'tmm teams save --file'), written by packTar
// (no host tar: owner 0:0 unnamed, the commit's time, nothing else, in one gzip
// member the script frames) and accepted by archiveProblems at build, --sums and
// --check only if its tar bytes ARE that archive (rulings 232-10, 232-12); beside them
// INSTALL.md with its ONE release line stamped with this release's own
// download address (ruling 232-2: never 'latest', never an environment
// variable), SHA256SUMS over every asset in the directory, and manifest.json.
// A second host's asset (the Mac's) is copied into the same directory WITH its
// identity file (<asset>.json) and `pnpm run release -- --sums` writes
// SHA256SUMS and the manifest again.
//
// It refuses: a dirty tree; a commit that is not on origin/main (unless
// --base names a non-GitHub address: a LOCAL test release, written under
// temp/release/local/ and never published); a binary holding this host's
// home, user path or checkout path (the check that --remap-path-prefix
// worked; no secret is read). Every asset it built is started once by
// scripts/release-smoke.sh (aarch64 under qemu-user, said as emulation).
// `--check` is the last step before publishing (ruling 232-6 (2)): it exits
// non-zero unless the tree is clean and on origin/main, the release is not
// local, INSTALL.md is stamped for this tag, every asset the guide can ask for
// is present and listed in SHA256SUMS with its hash, and each asset's identity
// file names this commit and tag. `--sums` obeys the same refusals.
// The Noise module (board #247): on Linux, on the ONE extracted copy of the commit the assets are built from and
// BEFORE anything is built, it rebuilds the clients' committed WebAssembly module in its pinned image and compares
// it byte for byte (noise-wasm.mjs rebuildCheck), and refuses on a difference or when docker cannot run it; the
// Linux assets' identity files record that it passed (image, rustc, wasm-bindgen, paths). A Mac build cannot run
// it (no docker) and says so; `--check` refuses unless a LINUX asset's own record of this release agrees, field by
// present field, with the commit's own manifest (moduleProblems; a Mac record must say rebuilt: false). `--sums`
// reads nothing of the module. The script that runs the check is the checkout's own, as the whole release is.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { crc32, deflateRawSync, inflateRawSync } from 'node:zlib';
import { homedir, userInfo } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { MANIFEST, MODULE_PATHS, rebuildCheck } from './noise-wasm.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const REPO_RELEASES = 'https://github.com/maxlumo/teammux/releases/download';
/** The one line of INSTALL.md a release stamps (ruling 232-2). */
export const RELEASE_LINE = /^release_base='([^']*)'(   # THE RELEASE LINE: .*)$/mu;

/** The asset for an OS and architecture as `uname -s` / `uname -m` say them; null: none is published. */
export function assetFor(os, arch) {
  const name = { 'Linux x86_64': 'tmm-linux-x86_64', 'Linux aarch64': 'tmm-linux-aarch64', 'Darwin arm64': 'tmm-macos-arm64' }[`${os} ${arch}`];
  return name ? `${name}.tar.gz` : null;
}

/** The release tag: the version (it stays 2.0.0), the commit's UTC date and its short hash. */
export function releaseTag(version, commitIso, sha8) {
  return `v${version}-r${new Date(commitIso).toISOString().slice(0, 10).replaceAll('-', '')}.${sha8}`;
}

/** The commit time as build.rs takes SOURCE_TIME: `YYYY-MM-DD HH:MM`, UTC. */
export function sourceTime(commitIso) {
  return new Date(commitIso).toISOString().slice(0, 16).replace('T', ' ');
}

/** INSTALL.md with its release line set to `base`: exactly that one line changes; anything else is refused. */
export function stampGuide(text, base) {
  const lines = [...text.matchAll(new RegExp(RELEASE_LINE.source, 'gmu'))];
  if (lines.length !== 1) throw new Error(`INSTALL.md must hold exactly one release line, it holds ${lines.length}`);
  if (lines[0][1] !== '') throw new Error('the repository\u2019s INSTALL.md has a stamped release line; it must be empty');
  if (!/^https?:\/\/[^\s'"]+$/u.test(base)) throw new Error(`not a download address: ${base}`);
  return text.replace(RELEASE_LINE, (_line, _old, tail) => `release_base='${base}'${tail}`);
}

/** SHA256SUMS as sha256sum writes it: `<hex>  <name>`, sorted by name. */
export function sumsText(sums) {
  return Object.keys(sums).sort().map((n) => `${sums[n]}  ${n}\n`).join('');
}

/** Which of `needles` the bytes hold, named by what each is (never by its value). */
export function leaks(bytes, needles) {
  return needles.filter((n) => n.value && bytes.includes(Buffer.from(n.value))).map((n) => n.name);
}

/** Why this tree may not be released, from its git answers; [] when it may. */
export function refusals({ dirty, onOriginMain, local }) {
  const why = [];
  if (dirty) why.push('the tree has uncommitted changes (git status --porcelain is not empty)');
  if (!onOriginMain && !local) why.push('the commit is not on origin/main (only a --base test release may be built from it)');
  return why;
}

const sha256 = (file) => createHash('sha256').update(readFileSync(file)).digest('hex');
function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { cwd: root, stdio: opts.capture ? ['ignore', 'pipe', 'inherit'] : 'inherit', encoding: 'utf8', ...opts });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(' ')} exited ${r.status ?? r.signal}`);
  return (r.stdout ?? '').trim();
}
const git = (...a) => run('git', a, { capture: true });

/** What every asset holds, in this order, with these modes (ruling 232-10). */
export const ENTRIES = [['tmm', 0o755], ['LICENSE', 0o644], ['teams/dev.json', 0o644]];

/** One POSIX ustar header: owner 0:0 with no names, the given time, a regular file. */
function ustarHeader(name, mode, size, mtime) {
  const h = Buffer.alloc(512);
  const put = (at, len, text) => h.write(text, at, len, 'utf8');
  const octal = (at, len, n) => put(at, len, `${n.toString(8).padStart(len - 1, '0')}\0`);
  if (Buffer.byteLength(name) > 100) throw new Error(`${name}: a name over 100 bytes`);
  put(0, 100, name);
  octal(100, 8, mode); octal(108, 8, 0); octal(116, 8, 0); octal(124, 12, size); octal(136, 12, mtime);
  put(148, 8, '        ');
  put(156, 1, '0');
  put(257, 6, 'ustar\0'); put(263, 2, '00');
  octal(329, 8, 0); octal(337, 8, 0);
  let sum = 0;
  for (const b of h) sum += b;
  put(148, 8, `${sum.toString(8).padStart(6, '0')}\0 `);
  return h;
}

/** The uncompressed archive of `files` (each entry's name to its bytes) at `mtime`: POSIX ustar, the three ENTRIES in
 * order, owner 0:0 with empty names, every time the commit's, no extended header, then the two end blocks. The ONE
 * canonical form: the reader accepts an asset only if its tar bytes equal this (ruling 232-12). */
export function tarBytes(files, mtime) {
  const parts = [];
  for (const [name, mode] of ENTRIES) {
    const body = files[name];
    parts.push(ustarHeader(name, mode, body.length, mtime), body, Buffer.alloc((512 - (body.length % 512)) % 512));
  }
  parts.push(Buffer.alloc(1024));
  return Buffer.concat(parts);
}

/** The gzip header the pack writes, fixed: deflate, no flag (no name, comment or extra), time 0, XFL 2 (level 9),
 * OS 3 (Unix). Written here rather than by zlib's gzip, so it is the same ten bytes on every host. */
export const GZIP_HEADER = Buffer.from([0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 3]);

/**
 * The asset's bytes (rulings 232-10, 232-12): written here, not by the host's tar, so both roads (GNU tar in
 * Linux, bsdtar on the Mac) give the same container: tarBytes, in ONE gzip member framed here (GZIP_HEADER, zlib's
 * raw deflate stream, the CRC-32 and the length) with nothing after it.
 */
export function packTar(files, mtime) {
  const tar = tarBytes(files, mtime);
  const trailer = Buffer.alloc(8);
  trailer.writeUInt32LE(crc32(tar), 0);
  trailer.writeUInt32LE(tar.length % 2 ** 32, 4);
  return Buffer.concat([GZIP_HEADER, deflateRawSync(tar, { level: 9 }), trailer]);
}

/**
 * Why `gz` is not an asset as packTar writes it; [] when it is. The decision is an EQUALITY (ruling 232-12): the
 * file is exactly one gzip member (GZIP_HEADER, one deflate stream, its trailer, nothing after), and its
 * decompressed bytes equal tarBytes of the three files found inside, at the commit's time, as a whole buffer, so no
 * byte anywhere (a field's slack after its NUL, padding, a header or data after the end blocks, a missing end
 * block, a second member) can differ and pass. The compressed stream itself is not compared: another host's zlib
 * may compress the same bytes differently. The field reader below decides nothing; it only says WHAT differs.
 */
export function archiveProblems(gz, mtime) {
  if (gz.length < 18 || gz[0] !== 0x1f || gz[1] !== 0x8b || gz[2] !== 8) return ['not a gzip file'];
  const p = [];
  if (!gz.subarray(0, 10).equals(GZIP_HEADER)) {
    const flags = gz[3];
    if (flags & 0x08) p.push('the gzip header stores a file name');
    if (flags & 0x10) p.push('the gzip header stores a comment');
    if (flags & 0x04) p.push('the gzip header has an extra field');
    if (gz.readUInt32LE(4) !== 0) p.push(`the gzip header's time is ${gz.readUInt32LE(4)}, not 0`);
    p.push(`the gzip header is ${gz.subarray(0, 10).toString('hex')}, not the pack's ${GZIP_HEADER.toString('hex')}`);
    if (flags !== 0) return p; // the stream's start is not known past optional fields
  }
  // Where the one deflate stream ends: inflateRaw stops at the stream's last block and reports how many input
  // bytes it consumed (engine.bytesWritten; measured on node 26: trailing bytes or a second member are not read).
  let tar, used;
  try { const r = inflateRawSync(gz.subarray(10), { info: true }); tar = r.buffer; used = r.engine.bytesWritten; } catch (e) { return [...p, `it does not unzip: ${e.message}`]; }
  const end = 10 + used + 8;
  if (end > gz.length) return [...p, 'the gzip trailer is cut off'];
  if (gz.readUInt32LE(10 + used) !== crc32(tar) || gz.readUInt32LE(14 + used) !== tar.length % 2 ** 32) p.push("the gzip trailer's CRC-32 or length does not match its contents");
  if (end !== gz.length) p.push(`${gz.length - end} bytes follow the gzip member (a second member or anything else)`);
  // The field reader: what the archive holds, for the message, and the three files' contents for the equality.
  const field = (h, at, len) => h.subarray(at, at + len).toString('utf8').replace(/\0[\s\S]*$/u, '');
  const num = (h, at, len) => (h[at] & 0x80 ? NaN : parseInt(field(h, at, len).trim() || '0', 8));
  const seen = [];
  const found = {};
  let at = 0, ended = false;
  while (at + 512 <= tar.length) {
    const h = tar.subarray(at, at + 512);
    if (h.every((b) => b === 0)) { ended = true; break; }
    let sum = 0;
    for (let i = 0; i < 512; i++) sum += i >= 148 && i < 156 ? 32 : h[i];
    const name = [field(h, 345, 155), field(h, 0, 100)].filter(Boolean).join('/');
    const at_ = `entry ${seen.length + 1} (${JSON.stringify(name)})`;
    if (num(h, 148, 8) !== sum) { p.push(`${at_}: its header checksum is wrong`); break; }
    if (h.subarray(257, 265).toString('latin1') !== 'ustar\x0000') p.push(`${at_}: not a POSIX ustar header`);
    const type = String.fromCharCode(h[156] || 0x30);
    if (type === 'x' || type === 'g') p.push(`${at_}: a pax extended header (it carries attributes or long names)`);
    else if (type === 'L' || type === 'K') p.push(`${at_}: a GNU long-name header`);
    else if (type !== '0') p.push(`${at_}: not a regular file (type ${JSON.stringify(type)})`);
    if (name.startsWith('/') || name.split('/').includes('..')) p.push(`${at_}: an absolute path or one with '..'`);
    if (name.split('/').pop().startsWith('._')) p.push(`${at_}: an AppleDouble file (a Mac's extended attributes)`);
    if (num(h, 108, 8) !== 0 || num(h, 116, 8) !== 0) p.push(`${at_}: owner ${num(h, 108, 8)}:${num(h, 116, 8)}, not 0:0`);
    if (field(h, 265, 32) || field(h, 297, 32)) p.push(`${at_}: it names its owner (${field(h, 265, 32)}/${field(h, 297, 32)})`);
    if (num(h, 136, 12) !== mtime) p.push(`${at_}: its time is ${num(h, 136, 12)}, not the commit's ${mtime}`);
    seen.push([name, num(h, 100, 8) & 0o7777]);
    const size = num(h, 124, 12);
    if (!Number.isFinite(size)) { p.push(`${at_}: a size this reader does not take`); break; }
    if (!(name in found)) found[name] = tar.subarray(at + 512, at + 512 + size);
    at += 512 + Math.ceil(size / 512) * 512;
  }
  if (!ended) p.push('the archive does not end with its end blocks');
  const want = ENTRIES.map(([n, m]) => `${n} ${m.toString(8)}`).join(', ');
  const got = seen.map(([n, m]) => `${n} ${m.toString(8)}`).join(', ');
  if (got !== want) p.push(`it holds ${got || 'nothing'}, not exactly ${want}`);
  // THE decision: byte for byte the canonical archive of what it holds.
  const canonical = ENTRIES.every(([n]) => found[n]) ? tarBytes(found, mtime) : null;
  if (!canonical || !canonical.equals(tar)) {
    const first = canonical ? [...tar].findIndex((b, i) => b !== canonical[i]) : -1;
    const where = !canonical ? 'it lacks one of the three files'
      : first === -1 ? `it is ${tar.length - canonical.length > 0 ? `${tar.length - canonical.length} bytes longer` : `${canonical.length - tar.length} bytes shorter`}`
      : `the first differing byte is at offset ${first}`;
    p.push(`its tar bytes are not the canonical archive of its three files at the commit's time (${where})`);
  }
  return p;
}

/** archiveProblems for every asset in `dir`, each named. */
function assetProblems(dir, mtime) {
  return readdirSync(dir).filter((f) => f.endsWith('.tar.gz')).flatMap((f) => archiveProblems(readFileSync(join(dir, f)), mtime).map((w) => `${f}: ${w}`));
}

function pack(src, dir, asset, binary, mtime) {
  const files = { tmm: readFileSync(binary), LICENSE: readFileSync(join(src, 'LICENSE')), 'teams/dev.json': readFileSync(join(src, 'assets/teams/dev.json')) };
  writeFileSync(join(dir, asset), packTar(files, mtime));
}

/** Each asset's identity, written beside it and copied with it from another host: which release it belongs to. */
function writeIdentity(dir, asset, id) {
  writeFileSync(join(dir, `${asset}.json`), `${JSON.stringify({ asset, ...id, sha256: sha256(join(dir, asset)) }, null, 2)}\n`);
}

function buildLinux(src, work, env, flags) {
  const image = `tmm-release:${createHash('sha256').update(readFileSync(join(root, 'docker/release/Dockerfile'))).digest('hex').slice(0, 12)}`;
  if (spawnSync('docker', ['image', 'inspect', image], { stdio: 'ignore' }).status !== 0) run('docker', ['build', '-t', image, join(root, 'docker/release')]);
  const out = {};
  for (const [target, arch] of [['x86_64-unknown-linux-musl', 'x86_64'], ['aarch64-unknown-linux-musl', 'aarch64']]) {
    run('docker', ['run', '--rm', '--user', `${process.getuid()}:${process.getgid()}`,
      '-v', `${root}:${root}:ro`, '-v', `${work}:${work}`, '-w', join(src, 'src-tauri'),
      '-e', 'HOME=/tmp', '-e', `CARGO_HOME=${join(work, 'cargo-home')}`, '-e', `CARGO_TARGET_DIR=${join(work, 'target')}`,
      '-e', `ZIG_GLOBAL_CACHE_DIR=${join(work, 'zig-cache')}`, '-e', `SOURCE_COMMIT=${env.SOURCE_COMMIT}`, '-e', `SOURCE_TIME=${env.SOURCE_TIME}`,
      '-e', `RUSTFLAGS=${flags}`, image,
      'cargo', 'zigbuild', '--locked', '--release', '--no-default-features', '--features', 'embed-ui', '--bin', 'tmm', '--target', target]);
    out[assetFor('Linux', arch)] = join(work, 'target', target, 'release/tmm');
  }
  return { out, image };
}

function buildMac(src, work, env, flags) {
  const target = 'aarch64-apple-darwin';
  run('cargo', ['build', '--locked', '--release', '--no-default-features', '--features', 'embed-ui', '--bin', 'tmm', '--target', target,
    '--manifest-path', join(src, 'src-tauri/Cargo.toml')],
  { env: { ...process.env, ...env, CARGO_HOME: join(work, 'cargo-home'), CARGO_TARGET_DIR: join(work, 'target'), RUSTFLAGS: flags } });
  return { out: { [assetFor('Darwin', 'arm64')]: join(work, 'target', target, 'release/tmm') }, image: null };
}

/** Board #247: the module check of `pnpm run release`, before it builds anything. On Linux: docker must run, and
 * the rebuild in the pinned image must give the committed module's bytes (noise-wasm.mjs rebuildCheck), else the
 * release is refused by name; the record says it passed. On a Mac (no docker in its native build): said, and
 * recorded as not rebuilt; the Linux build of the same commit is the check. */
function moduleCheck(src) {
  if (process.platform === 'darwin') {
    console.log(`[release] the Noise module was NOT rebuilt on this host (the Mac's native build has no docker); the Linux build of the same commit is the check, and its identity files record it`);
    return { rebuilt: false, why: 'not rebuilt on macOS (no docker); the Linux build of the same commit is the check' };
  }
  if (spawnSync('docker', ['version'], { stdio: 'ignore' }).status !== 0) {
    console.error('[release] REFUSED: the Noise module cannot be checked here: docker does not run, and a Linux asset is never built without the check (pnpm run noise:wasm -- --check needs it)');
    process.exit(2);
  }
  let m;
  try { m = rebuildCheck(src); } catch (e) {
    console.error(`[release] REFUSED: the Noise module's rebuild did not run: ${e.message}`);
    process.exit(2);
  }
  if (m.problems.length) {
    for (const p of m.problems) console.error(`[release] REFUSED: the Noise module: ${p}`);
    console.error(`[release] REFUSED: the committed Noise module is not this commit's source (paths: ${MODULE_PATHS.join(', ')})`);
    process.exit(2);
  }
  console.log(`[release] the Noise module is this commit's source, byte for byte (rebuilt in ${m.image}; ${m.rustc}; ${m.wasmBindgen})`);
  return { rebuilt: true, image: m.image, rustc: m.rustc, wasmBindgen: m.wasmBindgen, paths: MODULE_PATHS };
}

/** The assets the guide can ask for (step 1's case), and what a published release holds. */
export const ASSETS = ['tmm-linux-x86_64.tar.gz', 'tmm-linux-aarch64.tar.gz', 'tmm-macos-arm64.tar.gz'];
/** The assets a Linux build makes, and so the only ones whose record can prove the module check (board #247). */
export const LINUX_ASSETS = [assetFor('Linux', 'x86_64'), assetFor('Linux', 'aarch64')];

/**
 * What stands between this release directory and publishing (ruling 232-6 (2)), as pure facts: `files` maps each
 * file name in the directory to its SHA-256, `identities` maps an asset to its identity file, `sums` is SHA256SUMS'
 * text, `guide` the stamped INSTALL.md. [] when it may be published. `sumsOnly` (`--sums`, before SHA256SUMS is
 * written) checks only that every asset present belongs to this release.
 */
export function releaseProblems({ tag, commit, manifest, files, identities, sums, guide, committedGuide = null, names = null, sumsOnly = false, moduleManifest = null }) {
  const p = [];
  // Exactly what a release holds, nothing else (ruling 232-8 (2)): what --check passes is what is uploaded.
  const allowed = new Set([...ASSETS, ...ASSETS.map((a) => `${a}.json`), 'INSTALL.md', 'SHA256SUMS', 'manifest.json']);
  for (const n of names ?? []) if (!allowed.has(n)) p.push(`${n} is not part of a release: remove it`);
  if (!manifest) return [`no manifest.json: this directory holds no release of ${tag}`];
  if (manifest.tag !== tag || manifest.commit !== commit) p.push(`the manifest is ${manifest.tag} at ${manifest.commit}, this checkout is ${tag} at ${commit}`);
  if (manifest.local) p.push('the manifest says local: a --base test release is never published');
  for (const a of Object.keys(files).filter((f) => f.endsWith('.tar.gz'))) {
    const id = identities[a];
    if (!id) p.push(`${a} has no identity file (${a}.json): which release it belongs to is not known`);
    else if (id.tag !== tag || id.commit !== commit) p.push(`${a} belongs to ${id.tag} at ${id.commit}`);
    else if (id.sha256 !== files[a]) p.push(`${a} is not the file its identity names`);
    else if (id.local) p.push(`${a} was built as a local test release`);
  }
  if (sumsOnly) return p;
  p.push(...moduleProblems({ tag, commit, identities, moduleManifest }));
  const line = RELEASE_LINE.exec(guide ?? '')?.[1];
  if (line !== `${REPO_RELEASES}/${tag}`) p.push(`INSTALL.md's release line is '${line ?? 'missing'}', not ${REPO_RELEASES}/${tag}`);
  // Byte for byte the commit's guide with only that line stamped (ruling 232-9's addition): a hand edit is refused.
  else if (committedGuide !== null && guide !== stampGuide(committedGuide, `${REPO_RELEASES}/${tag}`)) p.push("INSTALL.md is not the commit's guide stamped for this tag: it was changed after the stamp");
  const rows = (sums ?? '').split('\n').filter(Boolean).map((l) => /^([0-9a-f]{64})  (\S+)$/u.exec(l));
  if (rows.some((r) => !r)) p.push('SHA256SUMS has a line that is not "<sha256>  <name>"');
  const listed = {};
  for (const [, hash, name] of rows.filter(Boolean)) {
    if (name in listed) { p.push(`${name} appears in SHA256SUMS more than once`); continue; }
    if (![...ASSETS, 'INSTALL.md'].includes(name)) p.push(`SHA256SUMS names ${name}, which is not a release asset`);
    listed[name] = hash;
  }
  for (const f of [...ASSETS, 'INSTALL.md']) {
    if (!files[f]) p.push(`${f} is missing`);
    else if (listed[f] !== files[f]) p.push(`${f} is ${listed[f] ? 'listed in SHA256SUMS with another hash' : 'not listed in SHA256SUMS'}`);
  }
  return p;
}

/** The fields a module record and the commit's manifest must both hold (ruling 247-3 (2)). */
const MODULE_FIELDS = ['image', 'rustc', 'wasmBindgen'];
const named = (v) => (typeof v === 'string' && v !== '');

/**
 * Board #247 (rulings 247-1 (2), 247-3): what `--check` refuses about the Noise module's records, each by name.
 * The proof is a LINUX asset's own record (its `asset` the file it sits beside, built on linux) of this tag and
 * commit, `rebuilt: true`, whose image, rustc and wasmBindgen are PRESENT non-empty strings equal to the commit's
 * own manifest's (also present, non-empty), and whose `paths` are exactly MODULE_PATHS; every Linux record present
 * must be such a proof; a Mac record must hold `rebuilt` as the boolean false. Nothing passes because two things
 * could not be read. `moduleManifest` is the commit's manifest, or `{ error }` when it cannot be read or parsed.
 */
export function moduleProblems({ tag, commit, identities, moduleManifest }) {
  const p = [];
  if (!moduleManifest || typeof moduleManifest !== 'object' || moduleManifest.error) {
    return [`the commit's module manifest (${MANIFEST}) cannot be read: ${moduleManifest?.error ?? 'absent'}`];
  }
  for (const f of MODULE_FIELDS) if (!named(moduleManifest[f])) p.push(`the commit's module manifest declares no ${f}`);
  for (const a of ASSETS.filter((x) => !LINUX_ASSETS.includes(x) && identities[x])) {
    if (identities[a].module?.rebuilt !== false) p.push(`${a}'s identity must record module.rebuilt as false (a Mac build cannot run the check); it holds ${JSON.stringify(identities[a].module?.rebuilt) ?? 'nothing'}`);
  }
  if (p.length) return p;
  const wrong = (a, id) => {
    const w = [];
    if (id.asset !== a || id.built_on !== 'linux') w.push(`${a}'s identity is not that Linux asset's own (asset ${JSON.stringify(id.asset)}, built on ${JSON.stringify(id.built_on)})`);
    if (id.tag !== tag || id.commit !== commit) w.push(`${a}'s identity is not of ${tag} at ${commit}`);
    if (id.module?.rebuilt !== true) w.push(`${a}'s identity does not record the Noise module rebuilt`);
    for (const f of MODULE_FIELDS) {
      if (!named(id.module?.[f])) w.push(`${a}'s identity records no module ${f}`);
      else if (id.module[f] !== moduleManifest[f]) w.push(`${a}'s identity records module ${f} "${id.module[f]}", the commit's manifest "${moduleManifest[f]}"`);
    }
    if (!Array.isArray(id.module?.paths) || !id.module.paths.length) w.push(`${a}'s identity records no module paths`);
    else if (JSON.stringify(id.module.paths) !== JSON.stringify(MODULE_PATHS)) w.push(`${a}'s identity records other module paths than the release's`);
    return w;
  };
  const linux = LINUX_ASSETS.filter((a) => identities[a]);
  if (!linux.length) return [`no Linux asset's identity records the Noise module rebuilt byte for byte for ${commit}: build the Linux assets of this commit with pnpm run release (it runs the check)`];
  for (const a of linux) p.push(...wrong(a, identities[a]));
  return p;
}

/** The facts releaseProblems reads, from the directory on disk. */
function factsOf(dir) {
  const read = (f) => (existsSync(join(dir, f)) ? readFileSync(join(dir, f), 'utf8') : null);
  const names = existsSync(dir) ? readdirSync(dir) : [];
  const files = Object.fromEntries(names.filter((f) => f.endsWith('.tar.gz') || f === 'INSTALL.md').map((f) => [f, sha256(join(dir, f))]));
  const identities = Object.fromEntries(names.filter((f) => f.endsWith('.tar.gz')).filter((f) => read(`${f}.json`)).map((f) => [f, JSON.parse(read(`${f}.json`))]));
  return { manifest: read('manifest.json') ? JSON.parse(read('manifest.json')) : null, files, identities, sums: read('SHA256SUMS'), guide: read('INSTALL.md'), names };
}

/** What --sums (`sumsOnly`) and --check refuse in the release directory `dir`: releaseProblems over its files, and
 * every asset's own bytes (archiveProblems). [] when it may go on. */
export function dirProblems({ dir, tag, commit, mtime, committedGuide, sumsOnly, moduleManifest = null }) {
  return [...releaseProblems({ tag, commit, ...factsOf(dir), committedGuide, sumsOnly, moduleManifest }), ...(existsSync(dir) ? assetProblems(dir, mtime) : [])];
}

/** SHA256SUMS and the manifest over every asset now in `dir`. */
function writeSums(dir, manifest) {
  const sums = {};
  for (const f of readdirSync(dir).filter((f) => f.endsWith('.tar.gz') || f === 'INSTALL.md')) sums[f] = sha256(join(dir, f));
  writeFileSync(join(dir, 'SHA256SUMS'), sumsText(sums));
  const old = existsSync(join(dir, 'manifest.json')) ? JSON.parse(readFileSync(join(dir, 'manifest.json'), 'utf8')) : {};
  writeFileSync(join(dir, 'manifest.json'), `${JSON.stringify({ ...old, ...manifest, assets: sums }, null, 2)}\n`);
  return sums;
}

function smoke(dir, asset, work) {
  const script = join(root, 'scripts/release-smoke.sh');
  if (process.platform === 'darwin') return run('sh', [script, join(dir, asset)], { env: { ...process.env, TMPDIR: work } });
  const linux = createHash('sha256').update(readFileSync(join(root, 'docker/release/smoke.Dockerfile'))).digest('hex').slice(0, 12);
  const image = `tmm-release-smoke:${linux}`;
  if (spawnSync('docker', ['image', 'inspect', image], { stdio: 'ignore' }).status !== 0) {
    run('docker', ['build', '-t', image, '-f', join(root, 'docker/release/smoke.Dockerfile'), join(root, 'docker/release')]);
  }
  const runner = asset === assetFor('Linux', 'aarch64') ? ['-e', 'TMM_SMOKE_RUNNER=qemu-aarch64'] : [];
  run('docker', ['run', '--rm', '--network', 'none', ...runner, '-v', `${join(dir, asset)}:/asset.tar.gz:ro`, '-v', `${script}:/smoke.sh:ro`, image, 'sh', '/smoke.sh', '/asset.tar.gz']);
}

function main(argv) {
  const base = argv.includes('--base') ? argv[argv.indexOf('--base') + 1] : null;
  const sha8 = git('rev-parse', '--short=8', 'HEAD');
  const commit = git('rev-parse', 'HEAD');
  const commitIso = git('log', '-1', '--format=%cI', 'HEAD');
  const mtime = Number(git('log', '-1', '--format=%ct', 'HEAD'));
  const version = /^version = "([^"]+)"/mu.exec(readFileSync(join(root, 'src-tauri/Cargo.toml'), 'utf8'))[1];
  const tag = releaseTag(version, commitIso, sha8);
  const local = base !== null && !base.startsWith('https://github.com/');
  // A local test release has its own directory, so it can never be the one a publish step uploads (232-6 (2)).
  const dir = join(root, 'temp/release', ...(local ? ['local', tag] : [tag]));
  const why = refusals({
    dirty: git('status', '--porcelain') !== '',
    onOriginMain: spawnSync('git', ['merge-base', '--is-ancestor', 'HEAD', 'origin/main'], { cwd: root }).status === 0,
    local: local && !argv.includes('--check'),
  });
  if (why.length) { for (const w of why) console.error(`[release] REFUSED: ${w}`); process.exit(2); }
  if (argv.includes('--sums') || argv.includes('--check')) {
    const sumsOnly = argv.includes('--sums');
    // The commit's own module manifest, for --check only (ruling 247-3 (3): --sums reads nothing of the module, as
    // before #247); one that cannot be read or parsed is a refusal by name, never an exception.
    let moduleManifest = null;
    if (!sumsOnly) {
      const shown = spawnSync('git', ['show', `HEAD:${MANIFEST}`], { cwd: root, encoding: 'utf8' });
      try { moduleManifest = shown.status === 0 ? JSON.parse(shown.stdout) : { error: 'git show could not read it' }; } catch (e) { moduleManifest = { error: `it does not parse (${e.message})` }; }
    }
    const problems = dirProblems({ dir, tag, commit, mtime, moduleManifest, committedGuide: spawnSync('git', ['show', 'HEAD:INSTALL.md'], { cwd: root, encoding: 'utf8' }).stdout, sumsOnly }); // untrimmed: byte for byte
    if (problems.length) { for (const w of problems) console.error(`[release] REFUSED: ${w}`); process.exit(2); }
    if (sumsOnly) for (const [n, h] of Object.entries(writeSums(dir, {}))) console.log(`${h}  ${n}`);
    else {
      console.log(`[release] ${dir} may be published as ${tag}: clean, on origin/main, not local, its guide stamped for ${REPO_RELEASES}/${tag}, ${ASSETS.length} assets and INSTALL.md present and hashed, each of this commit, nothing else in it`);
      // The explicit upload list (ruling 232-8 (2)): the publish step names these files, never a glob.
      console.log(`[release] upload: ${[...ASSETS, 'INSTALL.md', 'SHA256SUMS'].map((f) => join(dir, f)).join(' ')}`);
    }
    return;
  }
  const stampBase = base ?? `${REPO_RELEASES}/${tag}`;
  const work = join(root, 'temp/release/work');
  mkdirSync(work, { recursive: true });
  // The commit itself, built from a copy under temp/release (the web UI's dist/ and every build output stay there).
  const src = join(work, 'src');
  run('rm', ['-rf', src]);
  mkdirSync(src, { recursive: true });
  run('sh', ['-c', `git archive --format=tar HEAD | tar -x -C '${src}'`]);
  // Board #247: the committed Noise module of THAT copy, the tree every asset is built from (validator note 7), is
  // its source's, checked BEFORE anything is built or the release directory is made.
  const module = moduleCheck(src);
  mkdirSync(dir, { recursive: true });
  console.log(`[release] commit ${commit} (${sha8}), tag ${tag}, base ${stampBase}${local ? ' (a LOCAL test release: never publish it)' : ''}`);
  run('ln', ['-s', join(root, 'node_modules'), join(src, 'node_modules')]);
  // package.json's `build` (vite build), run directly: pnpm would re-check the linked node_modules against the copy.
  run(join(src, 'node_modules/.bin/vite'), ['build'], { cwd: src });
  const env = { SOURCE_COMMIT: sha8, SOURCE_TIME: sourceTime(commitIso) };
  const flags = [`--remap-path-prefix=${join(work, 'cargo-home')}=/cargo`, `--remap-path-prefix=${root}=/src`, `--remap-path-prefix=${homedir()}=/home`].join(' ');
  const { out, image } = process.platform === 'darwin' ? buildMac(src, work, env, flags) : buildLinux(src, work, env, flags);
  const user = userInfo().username;
  // The host paths a remapped build must not hold (the check that --remap-path-prefix worked). No secret is read.
  const needles = [{ name: 'this host\u2019s home', value: homedir() }, { name: 'the checkout path', value: root },
    { name: 'a /home/<user> path', value: `/home/${user}/` }, { name: 'a /Users/<user> path', value: `/Users/${user}/` }];
  const ran = {};
  for (const [asset, binary] of Object.entries(out)) {
    const found = leaks(readFileSync(binary), needles);
    if (found.length) { console.error(`[release] REFUSED: ${binary} holds ${found.join(', ')}`); process.exit(3); }
    pack(src, dir, asset, binary, mtime);
    const bad = archiveProblems(readFileSync(join(dir, asset)), mtime);
    if (bad.length) { for (const w of bad) console.error(`[release] REFUSED: ${asset}: ${w}`); process.exit(3); }
    // Every asset this host built is started once (scripts/release-smoke.sh): aarch64 under qemu-user (232-6 (4)).
    smoke(dir, asset, work);
    ran[asset] = asset === assetFor('Linux', 'aarch64') ? 'started under emulation (qemu-user), not on arm hardware' : 'started natively';
    writeIdentity(dir, asset, { tag, commit, local, smoke: ran[asset], built_on: process.platform, builder: image ?? run('rustc', ['--version'], { capture: true }), module });
  }
  writeFileSync(join(dir, 'INSTALL.md'), stampGuide(readFileSync(join(src, 'INSTALL.md'), 'utf8'), stampBase));
  const sums = writeSums(dir, { tag, commit, version, base: stampBase, local, source_time: env.SOURCE_TIME });
  for (const [n, h] of Object.entries(sums)) console.log(`${h}  ${n}`);
  for (const [a, how] of Object.entries(ran)) console.log(`[release] ${a}: ${how}`);
  console.log(`[release] ${dir}: nothing is published; the leader publishes (docs/conventions/development.md \u00a7 Publishing a release)`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
