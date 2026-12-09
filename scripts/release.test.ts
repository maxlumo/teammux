// Board #232: the release command's pure parts, and the rules ruling 232-1/232-2 put on it. The builds themselves
// (Docker on Linux, cargo on a Mac) are measured on the issue, not run here.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ASSETS, assetFor, leaks, refusals, releaseProblems, releaseTag, RELEASE_LINE, sourceTime, stampGuide, sumsText } from './release.mjs';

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
  const id = (a: string, extra = {}) => ({ asset: a, tag, commit, sha256: files[a], local: false, ...extra });
  const good = () => ({
    tag, commit, manifest: { tag, commit, local: false },
    files: { ...files },
    identities: Object.fromEntries(ASSETS.map((a) => [a, id(a)])) as Record<string, ReturnType<typeof id>>,
    sums: sumsText(files),
    guide: stampGuide(guide, `${base}/${tag}`),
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
