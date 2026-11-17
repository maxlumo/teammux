#!/usr/bin/env node
// `pnpm run check:mac` (board #143): the Rust code, tests included, compiles
// for the Apple target (aarch64-apple-darwin), checked inside the isolated
// runner with no network. The incident: #136's test helper called pipe2,
// which macOS does not have; the gates compiled only Linux and Android, and
// validator-2 found it by cross-checking by hand (note 21, F2).
//
// Two steps, one command:
//   1. on the HOST, prepare what is missing (a download, no build, no test):
//      the Apple std (rust-std for this rustc, its sha256 checked against the
//      channel manifest) and the crate sources for this Cargo.lock
//      (`cargo vendor`, all platforms: the host's crate cache lacks the
//      mac-only crates). Never `rustup target add`, never a write under
//      ~/.rustup or ~/.cargo: vendor's downloads go to a private CARGO_HOME
//      beside the stage, removed after.
//   2. in `scripts/isolated.mjs`, offline, both prepared sets mounted
//      read-only: `cargo check --tests --target aarch64-apple-darwin` for the
//      default features (the Mac app) and for --no-default-features (the
//      server and tmm), with the std passed as a --sysroot for target crates
//      only and the C compiler of the target replaced by a stand-in
//      (scripts/mac-check-stand-in-cc.sh), because check never links.
//
// The sets live in <checkout>/temp/mac-check/, or in TEAMMUX_MAC_CHECK_DIR
// (one copy for every worktree of a host). A set is named by what it was made
// from (std: rustc release + commit; vendor: the Cargo.lock bytes), filled
// beside its name and renamed in, and never changed afterwards, so a shared
// copy is never stale and two preparers racing end with one whole set.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, renameSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs';
import { basename, dirname, isAbsolute, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { insideRunner } from './isolation-guard.mjs';
import { RECEIPT } from './isolated.mjs';
import { cargoTargetDir, lockedCommand, withTargetDir } from './target-lock.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export const TARGET = 'aarch64-apple-darwin';
export const DIR_ENV = 'TEAMMUX_MAC_CHECK_DIR';
export const STAND_IN_CC = join(root, 'scripts', 'mac-check-stand-in-cc.sh');
/** The sysroot the runner assembles, one fixed path in its private /tmp: `--sysroot` is in cargo's
 * fingerprint, so a path that changed every run rebuilt every Apple crate on a warm run. */
export const SYSROOT = '/tmp/mac-check-sysroot';
/** Both are shipped from this code: the Mac app, and the server + tmm a Mac host runs. */
export const FEATURE_SETS = [
  { name: 'default features (the Mac app)', args: [] },
  { name: '--no-default-features (the server and tmm)', args: ['--no-default-features'] },
];

export class Refusal extends Error {}
/** The runner's receipt file (scripts/isolated.mjs): the door mounts only a set that carries it. */
export { RECEIPT };
/** The set format, in every set's name: 2 since sets carry a receipt (board #143 round 2). A set
 * from before has another name: it is never used and never written into; remove it by hand. */
export const SET_FORMAT = 2;

/** `rustc -vV` → its release, commit and host. */
export function rustcIdentity(text) {
  const field = (k) => text.match(new RegExp(`^${k}: (\\S+)\\s*$`, 'mu'))?.[1];
  const release = field('release');
  const commit = field('commit-hash');
  const host = field('host');
  if (!release || !commit || !host) throw new Refusal('rustc -vV did not name its release, commit-hash and host');
  return { release, commit, host };
}

/** The std set's name: this rustc exactly. Only a stable release has a
 * channel-rust-<release>.toml to fetch the std from. */
export function stdKey({ release, commit }) {
  if (!/^\d+\.\d+\.\d+$/u.test(release)) throw new Refusal(`rustc ${release} is not a stable release; the Apple std is fetched from channel-rust-<release>.toml, which only stable releases have`);
  return `std${SET_FORMAT}-${release}-${commit.slice(0, 9)}-${TARGET}`;
}

/** The crate set's name: the Cargo.lock bytes. */
export function vendorKey(lock) {
  return `vendor${SET_FORMAT}-${createHash('sha256').update(lock).digest('hex').slice(0, 16)}`;
}

/** Where the sets live. The override must be absolute and mountable
 * (docker -v cannot carry `:` or `,`; a `"` would break the cargo --config). */
export function setsRoot({ env = process.env, checkout = root } = {}) {
  const v = env[DIR_ENV];
  if (v === undefined) return join(checkout, 'temp', 'mac-check');
  if (!isAbsolute(v) || /[:,"\\]/u.test(v)) throw new Refusal(`${DIR_ENV} must be an absolute path with no ':', ',', '"' or '\\': ${JSON.stringify(v)}`);
  return resolve(v);
}

/** The manifest's xz archive of the Apple std, after checking the manifest
 * is this rustc's (release and commit). */
export function stdArchive(manifest, { release, commit }) {
  const section = (name) => {
    const head = new RegExp(`^\\[${name.replace(/[.]/gu, '\\.')}\\]$`, 'mu').exec(manifest);
    if (!head) return null;
    const rest = manifest.slice(head.index + head[0].length);
    const end = rest.search(/^\[/mu);
    return end === -1 ? rest : rest.slice(0, end);
  };
  const value = (s, k) => s?.match(new RegExp(`^${k} = "([^"]*)"$`, 'mu'))?.[1] ?? null;
  const version = value(section('pkg.rust'), 'version');
  if (!version || !version.startsWith(`${release} (${commit.slice(0, 9)} `)) {
    throw new Refusal(`the channel manifest is not this rustc's: it names ${JSON.stringify(version)}, this rustc is ${release} (${commit.slice(0, 9)})`);
  }
  const std = section(`pkg.rust-std.target.${TARGET}`);
  if (!std || !/^available = true$/mu.test(std)) throw new Refusal(`the channel manifest says rust-std for ${TARGET} is not available`);
  const url = value(std, 'xz_url');
  const sha256 = value(std, 'xz_hash');
  if (!url || !/^[0-9a-f]{64}$/u.test(sha256 ?? '')) throw new Refusal(`the channel manifest gives no sha256 for rust-std ${TARGET}`);
  return { url, sha256 };
}

const isDir = (p) => { try { return statSync(p).isDirectory(); } catch { return false; } };

/** For each key: use the published set, or prepare it. A `.stage-*` left by
 * a killed preparer is not a set. */
export function plan(setsDir, keys) {
  return keys.map((key) => ({ key, dir: join(setsDir, key), action: isDir(join(setsDir, key)) ? 'use' : 'prepare' }));
}

/** The set `key` under `setsDir`: used as published, or filled by `fill`
 * in a fresh stage beside it and renamed in. A rename onto a published set
 * fails (ENOTEMPTY/EEXIST); that preparer keeps the published one and drops
 * its own. A failing fill publishes nothing. Never writes into a set. */
export async function ensureSet(setsDir, key, kind, fill) {
  const dir = join(setsDir, key);
  if (isDir(dir)) return { dir, outcome: 'used' };
  mkdirSync(setsDir, { recursive: true });
  const stage = mkdtempSync(join(setsDir, `.stage-${key}-`));
  try {
    await fill(stage);
    // The receipt the runner's door requires, inside the stage, before the rename.
    writeFileSync(join(stage, RECEIPT), JSON.stringify({ kind, key }));
    try {
      renameSync(stage, dir);
      return { dir, outcome: 'published' };
    } catch (e) {
      if ((e?.code === 'ENOTEMPTY' || e?.code === 'EEXIST') && isDir(dir)) return { dir, outcome: 'kept' };
      throw e;
    }
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}

const sha256 = (buf) => createHash('sha256').update(buf).digest('hex');

async function download(url, what, fetchImpl) {
  let r;
  try { r = await fetchImpl(url); } catch (e) {
    throw new Refusal(`${what} is not prepared and ${url} could not be fetched (${e?.cause?.code ?? e?.message ?? e}); run check:mac once on a host with network, or set ${DIR_ENV} to a directory that holds it`);
  }
  if (!r.ok) throw new Refusal(`${what} is not prepared and ${url} answered ${r.status}`);
  return Buffer.from(await r.arrayBuffer());
}

/** The std set: `<stage>/rustlib/aarch64-apple-darwin/`, from the archive
 * whose sha256 the manifest gives. */
async function fillStd(stage, id, fetchImpl) {
  const what = `the Apple std for rustc ${id.release}`;
  const manifestUrl = `https://static.rust-lang.org/dist/channel-rust-${id.release}.toml`;
  const { url, sha256: want } = stdArchive((await download(manifestUrl, what, fetchImpl)).toString('utf8'), id);
  const archive = await download(url, what, fetchImpl);
  const got = sha256(archive);
  if (got !== want) throw new Refusal(`${basename(url)}: sha256 ${got} is not the manifest's ${want}`);
  const file = join(stage, basename(url));
  writeFileSync(file, archive);
  const top = basename(url).replace(/\.tar\.xz$/u, '');
  const r = spawnSync('tar', ['-xJf', file, '-C', stage, '--strip-components=3', `${top}/rust-std-${TARGET}/lib/rustlib/${TARGET}`], { stdio: 'inherit' });
  rmSync(file, { force: true });
  if (r.status !== 0) throw new Refusal(`${basename(url)} could not be unpacked (tar exit ${r.status})`);
  if (!isDir(join(stage, 'rustlib', TARGET, 'lib'))) throw new Refusal(`${basename(url)} holds no rustlib/${TARGET}/lib`);
}

/** The crate set: `<stage>/crates/`, `cargo vendor --locked` of this lock,
 * its downloads in a private CARGO_HOME beside the stage. */
async function fillVendor(stage, checkout, key) {
  const home = `${stage}-cargo-home`;
  try {
    const r = spawnSync('cargo', ['vendor', '--locked', '--manifest-path', join(checkout, 'src-tauri', 'Cargo.toml'), join(stage, 'crates')], {
      cwd: checkout, env: { ...process.env, CARGO_HOME: home }, stdio: ['ignore', 'ignore', 'inherit'],
    });
    if (r.status !== 0) throw new Refusal(`the crates for this Cargo.lock are not prepared and cargo vendor failed (exit ${r.status}); it needs the network once`);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
  if (vendorKey(readFileSync(join(checkout, 'src-tauri', 'Cargo.lock'))) !== key) throw new Refusal('Cargo.lock changed while its crates were vendored; run again');
}

function rustcVV() {
  const vv = spawnSync('rustc', ['-vV'], { encoding: 'utf8' });
  if (vv.status !== 0) throw new Refusal(`rustc -vV failed (exit ${vv.status})`);
  return vv.stdout;
}

/** The host step: both sets, used or prepared. */
export async function prepare({ env = process.env, checkout = root, log = console.error, fetchImpl = fetch, rustc = rustcVV } = {}) {
  const setsDir = setsRoot({ env, checkout });
  const id = rustcIdentity(rustc());
  const keys = [stdKey(id), vendorKey(readFileSync(join(checkout, 'src-tauri', 'Cargo.lock')))];
  for (const p of plan(setsDir, keys)) log(`[check:mac] ${p.action === 'use' ? 'using' : 'preparing'} ${p.dir}`);
  const std = await ensureSet(setsDir, keys[0], 'std', (stage) => fillStd(stage, id, fetchImpl));
  const vendor = await ensureSet(setsDir, keys[1], 'vendor', (stage) => fillVendor(stage, checkout, keys[1]));
  return { std: std.dir, vendor: vendor.dir };
}

/** cargo's argv for one feature set. Two jobs: a build with no assertions runs with at most two
 * (testing.md § Host capacity; #143's first cold run took every core beside a timed suite). */
export function checkArgs({ manifest, vendor, features }) {
  return [
    'check', '--offline', '--locked', '--jobs', '2', '--manifest-path', manifest, '--tests', '--target', TARGET,
    '--config', 'source.crates-io.replace-with="mac-check-vendor"', '--config', `source.mac-check-vendor.directory=${JSON.stringify(vendor)}`,
    ...features,
  ];
}

/** cargo's env: the Apple std by --sysroot for TARGET crates only (a global
 * RUSTFLAGS would win over it and reach host build scripts, so it is
 * dropped), the stand-in compiler for TARGET only. */
export function insideEnv({ env, sysroot }) {
  const out = { ...env };
  delete out.RUSTFLAGS;
  delete out.CARGO_ENCODED_RUSTFLAGS;
  const t = TARGET.replaceAll('-', '_');
  return {
    ...out,
    [`CARGO_TARGET_${t.toUpperCase()}_RUSTFLAGS`]: `--sysroot ${sysroot}`,
    [`CC_${t}`]: STAND_IN_CC, [`CXX_${t}`]: STAND_IN_CC, [`AR_${t}`]: STAND_IN_CC,
  };
}

/** The runner step: a sysroot in /tmp (this toolchain's host rustlib + the
 * prepared Apple one, both linked), then both feature sets, each under the
 * target directory's lock. Every set runs; any failure fails the whole. */
function inside(stdDir, vendorDir) {
  if (!insideRunner()) {
    console.error('[check:mac] REFUSED: the check step runs only inside scripts/isolated.mjs; run `pnpm run check:mac`');
    return 96;
  }
  for (const [p, what] of [[join(stdDir, 'rustlib', TARGET, 'lib'), 'the Apple std'], [vendorDir, 'the vendored crates']]) {
    if (!isDir(p)) { console.error(`[check:mac] REFUSED: ${what} is not at ${p}`); return 97; }
  }
  const vv = spawnSync('rustc', ['-vV'], { encoding: 'utf8' });
  const { host } = rustcIdentity(vv.stdout ?? '');
  const hostRoot = spawnSync('rustc', ['--print', 'sysroot'], { encoding: 'utf8' }).stdout.trim();
  const sysroot = SYSROOT;
  rmSync(sysroot, { recursive: true, force: true });
  mkdirSync(join(sysroot, 'lib', 'rustlib'), { recursive: true });
  symlinkSync(join(hostRoot, 'lib', 'rustlib', host), join(sysroot, 'lib', 'rustlib', host));
  symlinkSync(join(stdDir, 'rustlib', TARGET), join(sysroot, 'lib', 'rustlib', TARGET));
  const env = insideEnv({ env: process.env, sysroot });
  const manifest = join(root, 'src-tauri', 'Cargo.toml');
  let failed = 0;
  for (const set of FEATURE_SETS) {
    const args = checkArgs({ manifest, vendor: vendorDir, features: set.args });
    const target = cargoTargetDir({ args, env, root });
    if (target.why) { console.error(`[check:mac] ${target.why}`); return 1; }
    const [cmd, argv] = lockedCommand(target.dir, 'check:mac', 'cargo', withTargetDir(args, target.dir));
    const start = Date.now();
    const r = spawnSync(cmd, argv, { cwd: root, stdio: 'inherit', env });
    const status = r.status ?? 1;
    console.error(`[check:mac] ${set.name}: exit ${status} in ${Math.round((Date.now() - start) / 1000)} s`);
    if (status !== 0) failed = status;
  }
  console.error(failed ? '[check:mac] FAILED' : `[check:mac] the Rust code, tests included, compiles for ${TARGET} with both feature sets`);
  return failed;
}

async function main(argv) {
  if (argv[0] === 'inside') return inside(argv[1], argv[2]);
  let sets;
  try {
    sets = await prepare();
  } catch (e) {
    if (!(e instanceof Refusal)) throw e;
    console.error(`[check:mac] REFUSED: ${e.message}`);
    return 1;
  }
  // The runner mounts each --ro at its REAL path (board #143 round 1), so the check inside is
  // handed the same real paths: an alias in TEAMMUX_MAC_CHECK_DIR names nothing in the container.
  const std = realpathSync(sets.std), vendor = realpathSync(sets.vendor);
  const r = spawnSync(process.execPath, [
    join(root, 'scripts', 'isolated.mjs'), '--ro', std, '--ro', vendor, '--',
    'node', 'scripts/mac-check.mjs', 'inside', std, join(vendor, 'crates'),
  ], { cwd: root, stdio: 'inherit' });
  return r.status ?? 1;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = await main(process.argv.slice(2));
}
