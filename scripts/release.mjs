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
// (the team the guide saves with 'tmm teams save --file'); beside them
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
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { homedir, userInfo } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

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

function pack(src, dir, asset, binary) {
  const stage = join(dir, `.stage-${asset}`);
  mkdirSync(join(stage, 'teams'), { recursive: true });
  copyFileSync(binary, join(stage, 'tmm'));
  copyFileSync(join(src, 'LICENSE'), join(stage, 'LICENSE'));
  copyFileSync(join(src, 'assets/teams/dev.json'), join(stage, 'teams/dev.json'));
  run('tar', ['-czf', join(dir, asset), '-C', stage, 'tmm', 'LICENSE', 'teams/dev.json']);
  run('rm', ['-rf', stage]);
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

/** The assets the guide can ask for (step 1's case), and what a published release holds. */
export const ASSETS = ['tmm-linux-x86_64.tar.gz', 'tmm-linux-aarch64.tar.gz', 'tmm-macos-arm64.tar.gz'];

/**
 * What stands between this release directory and publishing (ruling 232-6 (2)), as pure facts: `files` maps each
 * file name in the directory to its SHA-256, `identities` maps an asset to its identity file, `sums` is SHA256SUMS'
 * text, `guide` the stamped INSTALL.md. [] when it may be published. `sumsOnly` (`--sums`, before SHA256SUMS is
 * written) checks only that every asset present belongs to this release.
 */
export function releaseProblems({ tag, commit, manifest, files, identities, sums, guide, committedGuide = null, names = null, sumsOnly = false }) {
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

/** The facts releaseProblems reads, from the directory on disk. */
function factsOf(dir) {
  const read = (f) => (existsSync(join(dir, f)) ? readFileSync(join(dir, f), 'utf8') : null);
  const names = existsSync(dir) ? readdirSync(dir) : [];
  const files = Object.fromEntries(names.filter((f) => f.endsWith('.tar.gz') || f === 'INSTALL.md').map((f) => [f, sha256(join(dir, f))]));
  const identities = Object.fromEntries(names.filter((f) => f.endsWith('.tar.gz')).filter((f) => read(`${f}.json`)).map((f) => [f, JSON.parse(read(`${f}.json`))]));
  return { manifest: read('manifest.json') ? JSON.parse(read('manifest.json')) : null, files, identities, sums: read('SHA256SUMS'), guide: read('INSTALL.md'), names };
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
    const problems = releaseProblems({ tag, commit, ...factsOf(dir), committedGuide: spawnSync('git', ['show', 'HEAD:INSTALL.md'], { cwd: root, encoding: 'utf8' }).stdout, sumsOnly }); // untrimmed: byte for byte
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
  mkdirSync(dir, { recursive: true });
  mkdirSync(work, { recursive: true });
  console.log(`[release] commit ${commit} (${sha8}), tag ${tag}, base ${stampBase}${local ? ' (a LOCAL test release: never publish it)' : ''}`);
  // The commit itself, built from a copy under temp/release (the web UI's dist/ and every build output stay there).
  const src = join(work, 'src');
  run('rm', ['-rf', src]);
  mkdirSync(src, { recursive: true });
  run('sh', ['-c', `git archive --format=tar HEAD | tar -x -C '${src}'`]);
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
    pack(src, dir, asset, binary);
    // Every asset this host built is started once (scripts/release-smoke.sh): aarch64 under qemu-user (232-6 (4)).
    smoke(dir, asset, work);
    ran[asset] = asset === assetFor('Linux', 'aarch64') ? 'started under emulation (qemu-user), not on arm hardware' : 'started natively';
    writeIdentity(dir, asset, { tag, commit, local, smoke: ran[asset], built_on: process.platform, builder: image ?? run('rustc', ['--version'], { capture: true }) });
  }
  writeFileSync(join(dir, 'INSTALL.md'), stampGuide(readFileSync(join(src, 'INSTALL.md'), 'utf8'), stampBase));
  const sums = writeSums(dir, { tag, commit, version, base: stampBase, local, source_time: env.SOURCE_TIME });
  for (const [n, h] of Object.entries(sums)) console.log(`${h}  ${n}`);
  for (const [a, how] of Object.entries(ran)) console.log(`[release] ${a}: ${how}`);
  console.log(`[release] ${dir}: nothing is published; the leader publishes (docs/conventions/development.md \u00a7 Publishing a release)`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
