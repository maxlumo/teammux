import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// Board #232: the release command's pure parts, and the rules ruling 232-1/232-2 put on it. The builds themselves
// (Docker on Linux, cargo on a Mac) are measured on the issue, not run here.
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { crc32, deflateRawSync, gunzipSync, gzipSync } from 'node:zlib';
import { MODULE_PATHS } from './noise-wasm.mjs';

// A Linux asset's module record that the commit's manifest agrees with (board #247), for the directory fixtures.
const dirManifest = { image: 'rust@sha256:'.padEnd(76, '2'), rustc: 'rustc 1.99.1', wasmBindgen: 'wasm-bindgen 0.2.130' };
const dirProof = { rebuilt: true, ...dirManifest, paths: MODULE_PATHS };
import { ASSETS, LINUX_ASSETS, archiveProblems, assetFor, dirProblems, ENTRIES, GZIP_HEADER, leaks, packTar, tarBytes, refusals, releaseProblems, releaseTag, RELEASE_LINE, sourceTime, stampGuide, sumsText } from './release.mjs';

const guide = readFileSync('INSTALL.md', 'utf8');
const script = readFileSync('scripts/release.mjs', 'utf8');

test('the release tag is the version, the commit date and its short hash (ruling 232-1, Q4)', () => {
  assert.equal(releaseTag('2.0.0', '2026-12-09T11:44:22+00:00', '5d12acb5'), 'v2.0.0-r20261209.5d12acb5');
  assert.equal(releaseTag('2.0.0', '2026-12-09T23:30:00-02:00', 'abcdef12'), 'v2.0.0-r20261210.abcdef12', 'the UTC date');
  assert.equal(sourceTime('2026-12-09T11:44:22+00:00'), '2026-12-09 11:44', 'build.rs\u2019s SOURCE_TIME form');
});

test('an asset exists for Linux x86_64, Linux aarch64 and arm64 macOS only (ruling 232-1, Q1)', () => {
  assert.equal(assetFor('Linux', 'x86_64'), 'tmm-linux-x86_64.tar.gz');
  assert.equal(assetFor('Linux', 'aarch64'), 'tmm-linux-aarch64.tar.gz');
  assert.equal(assetFor('Darwin', 'arm64'), 'tmm-macos-arm64.tar.gz');
  assert.equal(assetFor('Darwin', 'x86_64'), null, 'an Intel Mac takes the source road');
  // The guide's step 1 names the same three, for the same uname answers.
  for (const [sm, a] of [['Linux x86_64', 'tmm-linux-x86_64.tar.gz'], ['Linux aarch64', 'tmm-linux-aarch64.tar.gz'], ['Darwin arm64', 'tmm-macos-arm64.tar.gz']]) {
    assert.ok(guide.includes(`"${sm}") asset=${a};;`), sm);
  }
});

test('stamping changes exactly the one release line, and only an empty one (ruling 232-2 (1))', () => {
  assert.equal(RELEASE_LINE.exec(guide)?.[1], '', 'empty in the repository');
  const base = 'https://github.com/maxlumo/teammux/releases/download/v2.0.0-r20261209.5d12acb5';
  const stamped = stampGuide(guide, base);
  const a = guide.split('\n'), b = stamped.split('\n');
  assert.equal(a.length, b.length);
  const changed = a.map((l, i) => (l === b[i] ? -1 : i)).filter((i) => i >= 0);
  assert.equal(changed.length, 1, 'one line');
  assert.match(b[changed[0]!]!, new RegExp(`^release_base='${base.replaceAll('.', '\\.')}'   # THE RELEASE LINE: `, 'u'));
  assert.throws(() => stampGuide(stamped, base), /must be empty/u, 'never stamped twice');
  assert.throws(() => stampGuide(`${guide}\n${guide}`, base), /exactly one release line, it holds 2/u);
  assert.throws(() => stampGuide(guide, "x'; rm -rf ~; '"), /not a download address/u, 'a base cannot break out of the quotes');
  assert.doesNotMatch(guide, /releases\/latest\/download\/(?!INSTALL\.md)/u, 'nothing but the guide itself is fetched from latest');
});

test('SHA256SUMS is written as sha256sum -c reads it, sorted', () => {
  assert.equal(sumsText({ 'b.tar.gz': 'bb', 'INSTALL.md': 'aa' }), 'aa  INSTALL.md\nbb  b.tar.gz\n');
});

test('a binary holding the host\u2019s home, user path or token is named by WHAT it holds, never its value', () => {
  const bin = Buffer.from('xx/home/alice/.cargo/registry/src yy secret-123 zz');
  assert.deepEqual(leaks(bin, [{ name: 'home', value: '/home/alice' }, { name: 'the token', value: 'secret-123' }, { name: 'none', value: '/Users/alice/' }, { name: 'empty', value: '' }]), ['home', 'the token']);
});

test('the command refuses a dirty tree and a commit off origin/main, but builds a local test release (ruling 232-1 (C))', () => {
  assert.deepEqual(refusals({ dirty: false, onOriginMain: true, local: false }), []);
  assert.equal(refusals({ dirty: true, onOriginMain: true, local: false }).length, 1);
  assert.match(refusals({ dirty: false, onOriginMain: false, local: false })[0]!, /not on origin\/main/u);
  assert.deepEqual(refusals({ dirty: false, onOriginMain: false, local: true }), [], 'a --base test release');
  assert.equal(refusals({ dirty: true, onOriginMain: false, local: true }).length, 1, 'never a dirty tree');
});

test('the command publishes nothing, writes under temp/release, and pins its builder (ruling 232-1 (C), 232-2)', () => {
  assert.doesNotMatch(script, /gh release|gh api|git push|git tag /u, 'no publishing call');
  assert.match(script, /join\(root, 'temp\/release'/u);
  assert.match(script, /SOURCE_COMMIT: sha8, SOURCE_TIME: sourceTime\(commitIso\)/u, 'the stamp is the commit');
  assert.match(script, /--remap-path-prefix=\$\{root\}=\/src/u);
  assert.doesNotMatch(script, /process\.env\.(?!XDG_CONFIG_HOME)[A-Z_]*BASE/u, 'no environment variable picks the base');
  const docker = readFileSync('docker/release/Dockerfile', 'utf8');
  assert.match(docker, /^FROM rust@sha256:[0-9a-f]{64}$/mu, 'the image by digest');
  assert.match(docker, /ziglang==[0-9.]+ cargo-zigbuild==[0-9.]+/u, 'zig by version');
  assert.match(script, /'--no-default-features', '--features', 'embed-ui', '--bin', 'tmm'/u, 'one binary, the web UI inside');
});

test('a base holding $& is stamped literally (ruling 232-5 (4))', () => {
  const base = 'http://127.0.0.1:8765/a$&b$1c';
  assert.equal(RELEASE_LINE.exec(stampGuide(guide, base))?.[1], base);
});

test('the release command reads no secret: no config file, no token (ruling 232-6 (1))', () => {
  assert.doesNotMatch(script, /config\.toml|token/iu);
  assert.match(script, /No secret is read./u);
});

test('a local test release has its own directory, never the one published (ruling 232-6 (2))', () => {
  assert.match(script, /join\(root, 'temp\/release', \.\.\.\(local \? \['local', tag\] : \[tag\]\)\)/u);
});

// Ruling 232-6 (2) and 232-5 (4): --check before publishing, --sums after a second host's asset; a row per refusal.
test('--check refuses each thing that must not be published, and passes a whole release', () => {
  const tag = 'v2.0.0-r20261209.5d12acb5', commit = '5d12acb5'.padEnd(40, '0');
  const base = 'https://github.com/maxlumo/teammux/releases/download';
  const h = (c: string) => c.repeat(64);
  const files: Record<string, string> = { 'tmm-linux-x86_64.tar.gz': h('a'), 'tmm-linux-aarch64.tar.gz': h('b'), 'tmm-macos-arm64.tar.gz': h('c'), 'INSTALL.md': h('d') };
  // Board #247: a Linux asset's identity records the module check that build ran; the Mac's says it could not.
  const mm = { image: 'rust@sha256:'.padEnd(76, '0'), rustc: 'rustc 1.99.1', wasmBindgen: 'wasm-bindgen 0.2.130' };
  const rebuilt = { rebuilt: true, ...mm, paths: MODULE_PATHS };
  const id = (a: string, extra = {}) => ({ asset: a, tag, commit, sha256: files[a], local: false, built_on: a.includes('linux') ? 'linux' : 'darwin', module: a.includes('linux') ? rebuilt : { rebuilt: false, why: 'macOS' }, ...extra });
  const good = () => ({
    tag, commit, manifest: { tag, commit, local: false },
    files: { ...files },
    identities: Object.fromEntries(ASSETS.map((a) => [a, id(a)])) as Record<string, ReturnType<typeof id>>,
    sums: sumsText(files),
    guide: stampGuide(guide, `${base}/${tag}`),
    moduleManifest: mm,
  });
  assert.deepEqual(releaseProblems(good()), [], 'a whole release');
  const one = (change: (f: ReturnType<typeof good>) => void, words: RegExp) => {
    const f = good(); change(f);
    const p = releaseProblems(f);
    assert.equal(p.length, 1, p.join('\n'));
    assert.match(p[0]!, words);
  };
  one((f) => { f.manifest.local = true; }, /local: a --base test release is never published/u);
  one((f) => { f.manifest.commit = 'f'.repeat(40); }, /the manifest is .* this checkout is/u);
  one((f) => { f.guide = stampGuide(guide, `http://127.0.0.1:8765/${tag}`); }, /release line is 'http:\/\/127\.0\.0\.1:8765\//u);
  one((f) => { delete f.files['tmm-macos-arm64.tar.gz']; delete f.identities['tmm-macos-arm64.tar.gz']; }, /^tmm-macos-arm64\.tar\.gz is missing$/u);
  one((f) => { f.sums = sumsText({ ...files, 'tmm-linux-aarch64.tar.gz': h('e') }); }, /listed in SHA256SUMS with another hash/u);
  one((f) => { f.sums = sumsText({ 'INSTALL.md': h('d'), 'tmm-linux-x86_64.tar.gz': h('a'), 'tmm-macos-arm64.tar.gz': h('c') }); }, /tmm-linux-aarch64\.tar\.gz is not listed in SHA256SUMS/u);
  one((f) => { f.identities['tmm-macos-arm64.tar.gz'] = id('tmm-macos-arm64.tar.gz', { commit: 'e'.repeat(40) }); }, /tmm-macos-arm64\.tar\.gz belongs to/u);
  one((f) => { delete f.identities['tmm-macos-arm64.tar.gz']; }, /has no identity file/u);
  one((f) => { f.identities['tmm-linux-x86_64.tar.gz'] = id('tmm-linux-x86_64.tar.gz', { sha256: h('9') }); }, /is not the file its identity names/u);
  assert.deepEqual(releaseProblems({ ...good(), manifest: null }), [`no manifest.json: this directory holds no release of ${tag}`]);
  // Board #247 (rulings 247-1 (2), 247-3): each record shape that must not pass, refused by name.
  const allProblems = (f: ReturnType<typeof good>) => releaseProblems(f).join('\n');
  const linuxBoth = (f: ReturnType<typeof good>, extra: Record<string, unknown>) => { for (const a of LINUX_ASSETS) f.identities[a] = id(a, extra); };
  const refuses = (change: (f: ReturnType<typeof good>) => void, words: RegExp, what: string) => { const f = good(); change(f); assert.match(allProblems(f), words, what); };
  refuses((f) => { for (const a of LINUX_ASSETS) delete f.identities[a]; delete f.files['tmm-linux-x86_64.tar.gz']; delete f.files['tmm-linux-aarch64.tar.gz']; }, /no Linux asset's identity records the Noise module rebuilt/u, 'no Linux record');
  refuses((f) => linuxBoth(f, { module: { rebuilt: false } }), /tmm-linux-x86_64\.tar\.gz's identity does not record the Noise module rebuilt/u, 'Linux says false');
  // Validator note 8's three shapes: the Mac record alone claims it; a Linux boolean only; a contradictory image, no paths.
  refuses((f) => { linuxBoth(f, { module: { rebuilt: false } }); f.identities['tmm-macos-arm64.tar.gz'] = id('tmm-macos-arm64.tar.gz', { module: rebuilt }); }, /tmm-macos-arm64\.tar\.gz's identity must record module\.rebuilt as false/u, 'Mac claims');
  refuses((f) => linuxBoth(f, { module: { rebuilt: true } }), /records no module image[\s\S]*records no module rustc[\s\S]*records no module wasmBindgen[\s\S]*records no module paths/u, 'boolean only');
  refuses((f) => linuxBoth(f, { module: { ...rebuilt, image: 'rust@sha256:'.padEnd(76, '1'), paths: [] } }), /records module image "rust@sha256:1+", the commit's manifest[\s\S]*records no module paths/u, 'contradictory');
  // Ruling 247-3 (1): a Mac record whose rebuilt is absent or a string; a Linux sidecar that says it is the Mac's.
  refuses((f) => { f.identities['tmm-macos-arm64.tar.gz'] = id('tmm-macos-arm64.tar.gz', { module: {} }); }, /must record module\.rebuilt as false .* it holds nothing/u, 'Mac absent');
  refuses((f) => { f.identities['tmm-macos-arm64.tar.gz'] = id('tmm-macos-arm64.tar.gz', { module: { rebuilt: 'false' } }); }, /it holds "false"/u, 'Mac string');
  refuses((f) => { f.identities['tmm-linux-x86_64.tar.gz'] = id('tmm-linux-x86_64.tar.gz', { asset: 'tmm-macos-arm64.tar.gz' }); }, /tmm-linux-x86_64\.tar\.gz's identity is not that Linux asset's own/u, 'wrong asset');
  refuses((f) => { f.identities['tmm-linux-x86_64.tar.gz'] = id('tmm-linux-x86_64.tar.gz', { built_on: 'darwin' }); }, /is not that Linux asset's own/u, 'built elsewhere');
  // Two Linux records must agree.
  refuses((f) => { f.identities['tmm-linux-aarch64.tar.gz'] = id('tmm-linux-aarch64.tar.gz', { module: { ...rebuilt, rustc: 'rustc 1.98.0' } }); }, /^tmm-linux-aarch64\.tar\.gz's identity records module rustc "rustc 1\.98\.0", the commit's manifest "rustc 1\.99\.1"$/mu, 'disagree');
  // Ruling 247-3 (2): nothing passes because two things could not be read: manifest '{}' with empty receipts.
  refuses((f) => { Object.assign(f, { moduleManifest: {} }); linuxBoth(f, { module: { rebuilt: true } }); }, /declares no image[\s\S]*declares no rustc[\s\S]*declares no wasmBindgen/u, 'empty manifest');
  for (const field of ['image', 'rustc', 'wasmBindgen', 'paths']) {
    refuses((f) => { const m: Record<string, unknown> = { ...rebuilt }; delete m[field]; linuxBoth(f, { module: m }); }, new RegExp(`records no module ${field}`, 'u'), `no ${field}`);
  }
  // An unreadable manifest is a refusal by name.
  refuses((f) => { Object.assign(f, { moduleManifest: { error: 'it does not parse (Unexpected end of JSON input)' } }); }, /module manifest \(src\/lib\/core\/noise\/manifest\.json\) cannot be read: it does not parse/u, 'malformed');
  refuses((f) => { Object.assign(f, { moduleManifest: null }); }, /cannot be read: absent/u, 'absent');
  // Ruling 232-8 (2), validator note 30: an extra file in the directory, and duplicate rows with conflicting hashes.
  const all = [...ASSETS, ...ASSETS.map((a) => `${a}.json`), 'INSTALL.md', 'SHA256SUMS', 'manifest.json'];
  assert.deepEqual(releaseProblems({ ...good(), names: all }), [], 'exactly a release');
  one((f) => { Object.assign(f, { names: [...all, 'notes.txt'] }); }, /^notes\.txt is not part of a release: remove it$/u);
  one((f) => { f.sums = `${sumsText(files)}${h('f')}  tmm-linux-x86_64.tar.gz\n`; }, /^tmm-linux-x86_64\.tar\.gz appears in SHA256SUMS more than once$/u);
  one((f) => { f.sums = `${sumsText(files)}${h('f')}  extra.bin\n`; }, /^SHA256SUMS names extra\.bin, which is not a release asset$/u);
  one((f) => { f.sums = `${sumsText(files)}garbage\n`; }, /is not "<sha256>  <name>"/u);
  // Ruling 232-9's addition: the stamped guide is the commit's, byte for byte, but for the line.
  assert.deepEqual(releaseProblems({ ...good(), committedGuide: guide }), [], 'the commit\u2019s guide stamped');
  one((f) => { Object.assign(f, { committedGuide: guide }); f.guide = f.guide!.replace('Copy the block as it stands', 'Copy the block'); }, /^INSTALL\.md is not the commit's guide stamped for this tag/u);
  // --sums (before SHA256SUMS is written) checks the assets' identity only.
  const sumsOnly = { ...good(), sums: null, guide: null, sumsOnly: true };
  assert.deepEqual(releaseProblems(sumsOnly), []);
  sumsOnly.identities['tmm-linux-aarch64.tar.gz'] = id('tmm-linux-aarch64.tar.gz', { tag: 'v2.0.0-r20261208.00000000' });
  assert.match(releaseProblems(sumsOnly).join(), /belongs to v2\.0\.0-r20261208\.00000000/u);
  // Both modes obey the build's refusals first.
  assert.match(script, /const why = refusals\(\{[\s\S]*?\}\);\n {2}if \(why\.length\) \{[^\n]*\}\n {2}if \(argv\.includes\('--sums'\) \|\| argv\.includes\('--check'\)\) \{/u);
});

test('every asset this host built is started once, aarch64 under qemu-user in a pinned image (ruling 232-6 (4))', () => {
  assert.match(script, /smoke\(dir, asset, work\);/u);
  assert.match(script, /'started under emulation \(qemu-user\), not on arm hardware'/u);
  const smoke = readFileSync('docker/release/smoke.Dockerfile', 'utf8');
  assert.match(smoke, /^FROM debian@sha256:[0-9a-f]{64}$/mu);
  assert.match(smoke, /apt-get install -y --no-install-recommends qemu-user/u);
  const sh = readFileSync('scripts/release-smoke.sh', 'utf8');
  assert.match(sh, /^env -i HOME="\$d" PATH=\S+ TMUX_TMPDIR="\$d" XDG_CONFIG_HOME="\$d\/config" \$R "\$d\/tmm" gateway start --service >"\$d\/gateway\.log" 2>&1 & pid=\$!$/mu, 'env execs tmm: $! is the gateway; every value quoted');
  assert.match(sh, /grep -q '\^gateway   not running' \|\| \{ echo "SMOKE FAILED: the port still answers"/u, 'the port proved free');
  assert.doesNotMatch(sh, /\$E\b/u, 'no unquoted environment string (a path with a space, 232-8 (3))');
  assert.match(sh, /\[ ! -e "\$d" \] \|\| \{ echo "SMOKE FAILED: \$d is still there"; exit 1; \}\necho SMOKE_OK$/mu, 'OK only after both');
});

// Ruling 232-10: the container itself. A commit time (2026-12-09 19:06:00 UTC) and three small files.
const T = 1796843160;
const FILES = { tmm: Buffer.from('#!/bin/sh\necho tmm\n'), LICENSE: Buffer.from('MIT\n'), 'teams/dev.json': Buffer.from('{"name":"dev"}\n') };
/** The tar inside `gz` with header `n` (0-based) changed by `edit`, its checksum recomputed: a header another tar wrote. */
function patched(gz: Buffer, n: number, edit: (h: Buffer) => void, gzipOpts = {}) {
  const tar = Buffer.from(gunzipSync(gz));
  let at = 0;
  for (let i = 0; i < n; i++) at += 512 + Math.ceil(parseInt(tar.subarray(at + 124, at + 135).toString(), 8) / 512) * 512;
  const h = tar.subarray(at, at + 512);
  edit(h);
  h.fill(32, 148, 156);
  let sum = 0;
  for (const b of h) sum += b;
  h.write(`${sum.toString(8).padStart(6, '0')}\0 `, 148, 8, 'latin1');
  return gzipSync(tar, gzipOpts);
}
const field = (h: Buffer, at: number, len: number, text: string) => { h.fill(0, at, at + len); h.write(text, at, len, 'latin1'); };

test('the pack writes the three entries, owner 0:0 with no names, the commit\u2019s time, gzip with no name and time 0 (ruling 232-10; a Linux-runner row: GNU tar)', () => {
  const gz = packTar(FILES, T);
  assert.deepEqual(archiveProblems(gz, T), []);
  assert.equal(gz[3] & 0x08, 0, 'no stored file name');
  assert.equal(gz.readUInt32LE(4), 0, 'gzip time 0');
  assert.deepEqual(ENTRIES.map(([n]) => n), ['tmm', 'LICENSE', 'teams/dev.json']);
  // A LINUX-RUNNER row (GNU tar's flags; a Mac's bsdtar has none of them): another reader, GNU tar, sees the same: numeric owner 0/0, the time, the order; and unpacks the same bytes.
  const d = mkdtempSync(join(tmpdir(), 'release-tar-'));
  try {
    writeFileSync(join(d, 'a.tar.gz'), gz);
    const list = spawnSync('tar', ['-tvzf', join(d, 'a.tar.gz'), '--numeric-owner', '--full-time', '--utc'], { encoding: 'utf8' });
    assert.equal(list.status, 0, list.stderr);
    assert.deepEqual(list.stdout.trim().split('\n').map((l) => l.replace(/ +/gu, ' ')), [
      '-rwxr-xr-x 0/0 19 2026-12-09 19:06:00 tmm',
      '-rw-r--r-- 0/0 4 2026-12-09 19:06:00 LICENSE',
      '-rw-r--r-- 0/0 15 2026-12-09 19:06:00 teams/dev.json',
    ]);
    mkdirSync(join(d, 'x'));
    assert.equal(spawnSync('tar', ['-xzf', join(d, 'a.tar.gz'), '-C', join(d, 'x')]).status, 0);
    for (const [n, b] of Object.entries(FILES)) assert.deepEqual(readFileSync(join(d, 'x', n)), b, n);
    // What GNU tar writes by default (its own format, the building account) is refused by name.
    const own = spawnSync('tar', ['-czf', join(d, 'own.tar.gz'), '-C', join(d, 'x'), 'tmm', 'LICENSE', 'teams/dev.json']);
    assert.equal(own.status, 0);
    const why = archiveProblems(readFileSync(join(d, 'own.tar.gz')), T).join('; ');
    assert.match(why, /not a POSIX ustar header/u);
    assert.match(why, /it names its owner \(\S+\/\S+\)|owner \d+:\d+, not 0:0/u, 'the building account');
  } finally { rmSync(d, { recursive: true, force: true }); }
});

test('the reader refuses each thing a published tarball must not carry, by name (ruling 232-10 and its additions)', () => {
  const gz = packTar(FILES, T);
  const cases: [string, Buffer, RegExp][] = [
    ['an owner id', patched(gz, 0, (h) => field(h, 108, 8, '0001750')), /owner 1000:0, not 0:0/u],
    ['an owner name', patched(gz, 1, (h) => field(h, 265, 32, 'ubuntu')), /names its owner \(ubuntu\/\)/u],
    ['a group name', patched(gz, 2, (h) => field(h, 297, 32, 'staff')), /names its owner \(\/staff\)/u],
    ['another time', patched(gz, 0, (h) => field(h, 136, 12, (T + 60).toString(8))), /its time is \d+, not the commit's/u],
    ['a symlink', patched(gz, 0, (h) => field(h, 156, 1, '2')), /not a regular file \(type "2"\)/u],
    ['a hard link', patched(gz, 1, (h) => field(h, 156, 1, '1')), /not a regular file \(type "1"\)/u],
    ['a device', patched(gz, 1, (h) => field(h, 156, 1, '3')), /not a regular file \(type "3"\)/u],
    ['a directory', patched(gz, 1, (h) => field(h, 156, 1, '5')), /not a regular file \(type "5"\)/u],
    ['a pax header', patched(gz, 0, (h) => field(h, 156, 1, 'x')), /a pax extended header/u],
    ['a global pax header', patched(gz, 0, (h) => field(h, 156, 1, 'g')), /a pax extended header/u],
    ['a GNU long name', patched(gz, 0, (h) => field(h, 156, 1, 'L')), /a GNU long-name header/u],
    ['an absolute path', patched(gz, 0, (h) => field(h, 0, 100, '/tmm')), /an absolute path or one with '\.\.'/u],
    ['a .. path', patched(gz, 2, (h) => field(h, 0, 100, '../teams/dev.json')), /an absolute path or one with '\.\.'/u],
    ['an AppleDouble file', patched(gz, 1, (h) => field(h, 0, 100, '._LICENSE')), /an AppleDouble file/u],
    ['a GNU magic', patched(gz, 0, (h) => field(h, 257, 8, 'ustar  ')), /not a POSIX ustar header/u],
    ['another mode', patched(gz, 0, (h) => field(h, 100, 8, '0000644')), /it holds tmm 644, LICENSE 644/u],
    ['another order', patched(patched(gz, 0, (h) => field(h, 0, 100, 'LICENSE')), 1, (h) => field(h, 0, 100, 'tmm')), /not exactly tmm 755, LICENSE 644, teams\/dev\.json 644/u],
  ];
  for (const [what, bad, why] of cases) assert.match(archiveProblems(bad, T).join('; '), why, what);
  // The gzip header: a stored name (gzip run on a file writes one) and a time.
  const named = Buffer.from(gz);
  const withName = Buffer.concat([named.subarray(0, 3), Buffer.from([named[3] | 0x08]), named.subarray(4, 10), Buffer.from('tmm.tar\0'), named.subarray(10)]);
  assert.match(archiveProblems(withName, T).join('; '), /the gzip header stores a file name/u);
  const timed = Buffer.from(gz);
  timed.writeUInt32LE(T, 4);
  assert.match(archiveProblems(timed, T).join('; '), /the gzip header's time is \d+, not 0/u);
  assert.deepEqual(archiveProblems(Buffer.from('not gzip'), T), ['not a gzip file']);
  // A fourth entry, as the Mac's six were: refused.
  const tar = gunzipSync(gz);
  const extra = Buffer.concat([tar.subarray(0, tar.length - 1024), gunzipSync(packTar(FILES, T)).subarray(0, 1024), Buffer.alloc(1024)]);
  assert.match(archiveProblems(gzipSync(extra), T).join('; '), /it holds tmm 755, LICENSE 644, teams\/dev\.json 644, tmm 755, not exactly/u);
});

test('the reader runs at build, --sums and --check, and the host\u2019s tar no longer packs (ruling 232-10)', () => {
  assert.doesNotMatch(script, /run\('tar'/u, 'no tar of the host writes an asset');
  assert.match(script, /pack\(src, dir, asset, binary, mtime\);\n\s+const bad = archiveProblems\(/u, 'after each pack');
  assert.match(script, /\.\.\.\(existsSync\(dir\) \? assetProblems\(dir, mtime\) : \[\]\)/u, 'in dirProblems');
  assert.match(script, /const problems = dirProblems\(\{ dir, tag, commit, mtime,[^\n]*sumsOnly \}\);/u, '--sums and --check decide by dirProblems');
});

// Ruling 232-12: the decision is an EQUALITY. A tar with `edit` applied to its bytes, framed as the pack frames it
// (so only the tar differs), and gzip containers the pack never writes.
const frame = (tar: Buffer) => { const t = Buffer.alloc(8); t.writeUInt32LE(crc32(tar), 0); t.writeUInt32LE(tar.length, 4); return Buffer.concat([GZIP_HEADER, deflateRawSync(tar), t]); };
const tarOf = (edit: (t: Buffer) => Buffer) => frame(edit(Buffer.from(tarBytes(FILES, T))));
const at = (n: number) => { const t = tarBytes(FILES, T); let o = 0; for (let i = 0; i < n; i++) o += 512 + Math.ceil(parseInt(t.subarray(o + 124, o + 135).toString(), 8) / 512) * 512; return o; };

test('the pack is one gzip member the script frames itself: fixed header, one raw deflate stream, its trailer (ruling 232-12)', () => {
  const gz = packTar(FILES, T);
  assert.equal(gz.subarray(0, 10).toString('hex'), '1f8b0800000000000203', 'no flag, time 0, XFL 2, OS 3: written by the script');
  assert.deepEqual(gunzipSync(gz), tarBytes(FILES, T), 'any gunzip reads it');
  assert.deepEqual(archiveProblems(gz, T), []);
  // Node's gunzip (node 26, measured here) JOINS a second member and THROWS on trailing bytes that are not gzip: it
  // does not by itself enforce one member and nothing after it, so it may not decide.
  const second = Buffer.concat([gz, gzipSync(Buffer.from('more'))]);
  assert.equal(gunzipSync(second).length, tarBytes(FILES, T).length + 4, 'gunzip joins the second member');
  const junk = Buffer.concat([gz, Buffer.from('ubuntu')]);
  assert.throws(() => gunzipSync(junk));
  assert.match(archiveProblems(second, T).join('; '), /\d+ bytes follow the gzip member/u);
  assert.match(archiveProblems(junk, T).join('; '), /^6 bytes follow the gzip member/u);
  // zlib's own gzip header (its level and OS bytes), a wrong trailer, a cut trailer.
  assert.match(archiveProblems(gzipSync(tarBytes(FILES, T)), T).join('; '), /the gzip header is 1f8b08000000000000\w\w, not the pack's 1f8b0800000000000203/u);
  const bad = Buffer.from(gz); bad.writeUInt32LE(0, bad.length - 8);
  assert.match(archiveProblems(bad, T).join('; '), /CRC-32 or length does not match/u);
  assert.match(archiveProblems(gz.subarray(0, gz.length - 3), T).join('; '), /the gzip trailer is cut off/u);
});

test('an asset is accepted only if its tar bytes ARE the canonical archive of its three files (ruling 232-12, validator note 66)', () => {
  const refused = (gz: Buffer, what: string) => assert.match(archiveProblems(gz, T).join('; '), /its tar bytes are not the canonical archive/u, what);
  const end = tarBytes(FILES, T).length;
  // Validator's five controls.
  refused(tarOf((t) => t.subarray(0, end - 512)), 'a missing second end block');
  refused(tarOf((t) => { t.write('ubuntu', at(0) + 265 + 1, 'latin1'); const h = t.subarray(at(0), at(0) + 512); h.fill(32, 148, 156); let s = 0; for (const b of h) s += b; h.write(`${s.toString(8).padStart(6, '0')}\0 `, 148, 8, 'latin1'); return t; }), 'an owner slot with bytes after its NUL');
  refused(tarOf((t) => Buffer.concat([t, Buffer.from('user=ubuntu\n')])), 'bytes after the end blocks');
  const named = gzipSync(Buffer.from('x')); // a second member with a stored name
  const withName = Buffer.concat([named.subarray(0, 3), Buffer.from([8]), named.subarray(4, 10), Buffer.from('host.txt\0'), named.subarray(10)]);
  assert.match(archiveProblems(Buffer.concat([packTar(FILES, T), withName]), T).join('; '), /bytes follow the gzip member/u, 'a second gzip member with a stored name');
  refused(tarOf((t) => Buffer.concat([t, t.subarray(0, 1024), Buffer.alloc(1024)])), 'a fourth header after the end blocks');
  // The places the reviewer named (note 68): the link-name field, a device field, the header's last bytes, a body's padding.
  for (const [what, off] of [['link name', 157], ['device', 329], ['last bytes', 500]] as const) {
    refused(tarOf((t) => { t[at(1) + off] = 0x41; const h = t.subarray(at(1), at(1) + 512); h.fill(32, 148, 156); let s = 0; for (const b of h) s += b; h.write(`${s.toString(8).padStart(6, '0')}\0 `, 148, 8, 'latin1'); return t; }), what);
  }
  refused(tarOf((t) => { t[at(1) - 1] = 0x41; return t; }), "a body's padding");
});

test('--sums and --check refuse each of validator\u2019s controls in a release directory (ruling 232-12)', () => {
  const tag = 'v2.0.0-r20261209.5d12acb5', commit = '5d12acb5'.padEnd(40, '0');
  const d = mkdtempSync(join(tmpdir(), 'release-dir-'));
  try {
    const hash = (b: Buffer) => createHash('sha256').update(b).digest('hex');
    const write = (assets: Record<string, Buffer>) => {
      const sums: Record<string, string> = {};
      for (const [a, b] of Object.entries(assets)) { writeFileSync(join(d, a), b); sums[a] = hash(b); writeFileSync(join(d, `${a}.json`), JSON.stringify({ asset: a, tag, commit, sha256: sums[a], local: false, built_on: a.includes('linux') ? 'linux' : 'darwin', module: a.includes('linux') ? dirProof : { rebuilt: false } })); }
      const stamped = stampGuide(guide, `https://github.com/maxlumo/teammux/releases/download/${tag}`);
      writeFileSync(join(d, 'INSTALL.md'), stamped); sums['INSTALL.md'] = hash(Buffer.from(stamped));
      writeFileSync(join(d, 'SHA256SUMS'), sumsText(sums));
      writeFileSync(join(d, 'manifest.json'), JSON.stringify({ tag, commit, local: false }));
    };
    const good = packTar(FILES, T);
    const both = (what: string, expect: RegExp | null) => {
      for (const sumsOnly of [true, false]) {
        const p = dirProblems({ dir: d, tag, commit, mtime: T, committedGuide: guide, sumsOnly, moduleManifest: dirManifest }).join('; ');
        if (expect) assert.match(p, expect, `${what} at ${sumsOnly ? '--sums' : '--check'}`);
        else assert.equal(p, '', `${what} at ${sumsOnly ? '--sums' : '--check'}`);
      }
    };
    write(Object.fromEntries(ASSETS.map((a) => [a, good])));
    both('a whole release', null);
    const controls: [string, Buffer][] = [
      ['a missing second end block', tarOf((t) => t.subarray(0, t.length - 512))],
      ['bytes after the end blocks', tarOf((t) => Buffer.concat([t, Buffer.from('user=ubuntu\n')]))],
      ['a fourth header after the end blocks', tarOf((t) => Buffer.concat([t, t.subarray(0, 1024), Buffer.alloc(1024)]))],
      ['a second gzip member', Buffer.concat([good, gzipSync(Buffer.from('host'))])],
      ['trailing bytes', Buffer.concat([good, Buffer.from('ubuntu')])],
    ];
    for (const [what, bad] of controls) {
      write({ ...Object.fromEntries(ASSETS.map((a) => [a, good])), 'tmm-linux-x86_64.tar.gz': bad });
      both(what, /^tmm-linux-x86_64\.tar\.gz: /mu);
    }
  } finally { rmSync(d, { recursive: true, force: true }); }
});

// Board #247: the module check comes BEFORE anything is built, and the release reads the ONE list of the module's
// paths from noise-wasm.mjs (it spells none of its own).
test('the release checks the Noise module before it builds anything, from the one list of its paths', () => {
  const at = (needle: string) => { const i = script.indexOf(needle); assert.ok(i > 0, needle); return i; };
  assert.match(script, /^import \{ MANIFEST, MODULE_PATHS, rebuildCheck \} from '\.\/noise-wasm\.mjs';$/mu);
  // Ruling 247-1 (1): ONE extracted copy; the check reads it (never the checkout), after the extraction and before
  // the release directory, the web UI and any asset.
  assert.ok(at("git archive --format=tar HEAD | tar -x -C") < at('const module = moduleCheck(src);'), 'after the extraction');
  assert.ok(at('const module = moduleCheck(src);') < at("mkdirSync(dir, { recursive: true });"), 'before the release directory is made');
  assert.ok(at('const module = moduleCheck(src);') < at("run(join(src, 'node_modules/.bin/vite')"), 'before the web UI is built');
  assert.match(script, /try \{ m = rebuildCheck\(src\); \}/u, 'the rebuild reads the copy');
  assert.doesNotMatch(script, /rebuildCheck\(root\)/u);
  assert.doesNotMatch(script, /crates\/noise-wasm|src\/lib\/core\/noise['/]/u, 'no path list of its own');
  assert.match(script, /builder: image \?\? run\('rustc', \['--version'\], \{ capture: true \}\), module \}\);/u, 'every identity records it');
});

// Ruling 247-3 (3): --sums reads nothing of the module (as before #247); --check reads it and refuses by name.
test('--sums never reads the module manifest; --check reads it from HEAD and never throws on it', () => {
  const at = (needle: string) => { const i = script.indexOf(needle); assert.ok(i > 0, needle); return i; };
  assert.ok(at('if (!sumsOnly) {') < at('git\', [\'show\', `HEAD:${MANIFEST}`]'), 'the read is inside the --check branch');
  assert.match(script, /try \{ moduleManifest = shown\.status === 0 \? JSON\.parse\(shown\.stdout\) : \{ error: 'git show could not read it' \}; \} catch \(e\) \{ moduleManifest = \{ error: `it does not parse \(\$\{e\.message\}\)` \}; \}/u);
});
