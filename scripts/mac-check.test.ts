import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// Board #143: `pnpm run check:mac`. The prepared sets are keyed by what they
// were made from and published by one rename, so a shared copy is never stale
// and two preparers never leave half a set. Expected values come from literals
// (the channel manifest of 1.99.1, `sha256sum` of a literal lock), not from
// the code under test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  DIR_ENV, FEATURE_SETS, RECEIPT, Refusal, STAND_IN_CC, SYSROOT, TARGET, checkArgs, ensureSet, insideEnv, plan, prepare, rustcIdentity, setsRoot, stdArchive, stdKey, vendorKey,
} from './mac-check.mjs';

const RUSTC_VV = `rustc 1.99.1 (58cf8f9c3 2026-10-13)
binary: rustc
commit-hash: 58cf8f9c35b355199727627d07ae34a4e2846d67
commit-date: 2026-10-13
host: x86_64-unknown-linux-gnu
release: 1.99.1
LLVM version: 21.1.2
`;
const ID = { release: '1.99.1', commit: '58cf8f9c35b355199727627d07ae34a4e2846d67', host: 'x86_64-unknown-linux-gnu' };

const MANIFEST = `manifest-version = "2"
date = "2026-10-15"
[pkg.rust]
version = "1.99.1 (58cf8f9c3 2026-10-13)"
git_commit_hash = "58cf8f9c35b355199727627d07ae34a4e2846d67"
[pkg.rust-std.target.aarch64-apple-darwin]
available = true
url = "https://static.rust-lang.org/dist/2026-10-15/rust-std-1.99.1-aarch64-apple-darwin.tar.gz"
hash = "c124006d63885ba1029aca49efd59e93be6b2b171c379318ff94a00ef5eba664"
xz_url = "https://static.rust-lang.org/dist/2026-10-15/rust-std-1.99.1-aarch64-apple-darwin.tar.xz"
xz_hash = "fe79d6ab5a0321de26463999d8c112b8ad3eafbcbcf822d66a2300b45dde1031"
[pkg.rust-std.target.aarch64-apple-ios]
available = true
xz_url = "https://example.invalid/ios.tar.xz"
xz_hash = "0000000000000000000000000000000000000000000000000000000000000000"
`;

test('the key: rustc release and commit for the std, the Cargo.lock bytes for the crates', () => {
  assert.deepEqual(rustcIdentity(RUSTC_VV), ID);
  assert.equal(stdKey(ID), 'std2-1.99.1-58cf8f9c3-aarch64-apple-darwin', 'the 2 is the set format: sets from before receipts are another name, never reused');
  assert.notEqual(stdKey({ ...ID, commit: '1234567890abcdef' }), stdKey(ID), 'another rustc build is another key');
  // printf 'version = 4\n' | sha256sum → 083791b01c1a67ae…; the key is its first 16 hex digits.
  assert.equal(vendorKey('version = 4\n'), 'vendor2-083791b01c1a67ae');
  assert.notEqual(vendorKey('version = 4\n'), vendorKey('version = 4\n# one more line\n'), 'another lock is another key');
  assert.throws(() => rustcIdentity('rustc 1.99.1\n'), Refusal, 'a rustc that does not name itself refuses');
  assert.throws(() => stdKey({ ...ID, release: '1.100.0-nightly' }), /not a stable release/u);
});

test('the std archive is the manifest\'s xz entry for the Apple target, and the manifest must be this rustc\'s', () => {
  assert.deepEqual(stdArchive(MANIFEST, ID), {
    url: 'https://static.rust-lang.org/dist/2026-10-15/rust-std-1.99.1-aarch64-apple-darwin.tar.xz',
    sha256: 'fe79d6ab5a0321de26463999d8c112b8ad3eafbcbcf822d66a2300b45dde1031',
  });
  assert.throws(() => stdArchive(MANIFEST, { ...ID, commit: 'ffffffffff' }), /not this rustc/u);
  assert.throws(() => stdArchive(MANIFEST.replace('[pkg.rust-std.target.aarch64-apple-darwin]\navailable = true', '[pkg.rust-std.target.aarch64-apple-darwin]\navailable = false'), ID), /not available/u);
  assert.throws(() => stdArchive(MANIFEST.replace(/^xz_hash = "fe79.*$/mu, 'xz_hash = "short"'), ID), /no sha256/u);
});

test('where the sets live: <checkout>/temp/mac-check, or the ONE override, absolute and mountable', () => {
  assert.equal(setsRoot({ env: {}, checkout: '/w/repo' }), '/w/repo/temp/mac-check');
  assert.equal(DIR_ENV, 'TEAMMUX_MAC_CHECK_DIR');
  assert.equal(setsRoot({ env: { [DIR_ENV]: '/opt/cache/mac-check/' }, checkout: '/w/repo' }), '/opt/cache/mac-check');
  for (const bad of ['', 'relative/dir', '/a:b', '/a,b', '/a"b']) {
    assert.throws(() => setsRoot({ env: { [DIR_ENV]: bad }, checkout: '/w/repo' }), Refusal, `refused: ${JSON.stringify(bad)}`);
  }
});

test('the prepare decision: a published set is used as it is, a missing one is prepared, nothing else', () => {
  const root = mkdtempSync(join(tmpdir(), 'mac-check-plan-'));
  try {
    mkdirSync(join(root, 'std-a'));
    mkdirSync(join(root, '.stage-vendor-b-x1'), { recursive: true });
    assert.deepEqual(plan(root, ['std-a', 'vendor-b']), [
      { key: 'std-a', dir: join(root, 'std-a'), action: 'use' },
      { key: 'vendor-b', dir: join(root, 'vendor-b'), action: 'prepare' },
    ], 'a stage left by a killed preparer is not a set');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('a set is filled beside its name and renamed in; two racing preparers end with one complete set', async () => {
  const root = mkdtempSync(join(tmpdir(), 'mac-check-race-'));
  try {
    let releaseFirst!: () => void;
    const firstMayFinish = new Promise<void>((r) => { releaseFirst = r; });
    const first = ensureSet(root, 'set-k', 'test', async (stage: string) => {
      writeFileSync(join(stage, 'part-1'), 'first');
      assert.ok(!existsSync(join(root, 'set-k')), 'nothing is under the final name while a set is filled');
      assert.ok(!existsSync(join(stage, RECEIPT)), 'the receipt comes after the fill');
      await firstMayFinish;
      writeFileSync(join(stage, 'part-2'), 'first');
    });
    const second = await ensureSet(root, 'set-k', 'test', async (stage: string) => {
      writeFileSync(join(stage, 'part-1'), 'second');
      writeFileSync(join(stage, 'part-2'), 'second');
    });
    releaseFirst();
    const firstResult = await first;
    assert.equal(second.outcome, 'published');
    assert.equal(firstResult.outcome, 'kept', 'the later finisher keeps the published set and drops its own');
    assert.deepEqual(readdirSync(root), ['set-k'], 'no stage is left behind');
    assert.deepEqual(['part-1', 'part-2'].map((f) => readFileSync(join(root, 'set-k', f), 'utf8')), ['second', 'second'], 'the set is one preparer\'s, whole');
    // The receipt the runner's door requires (board #143 round 2): written in the stage before the rename.
    assert.deepEqual(JSON.parse(readFileSync(join(root, 'set-k', RECEIPT), 'utf8')), { kind: 'test', key: 'set-k' });
    const used = await ensureSet(root, 'set-k', 'test', async () => { throw new Error('a published set is never filled again'); });
    assert.equal(used.outcome, 'used');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('a fill that fails publishes nothing and leaves no stage', async () => {
  const root = mkdtempSync(join(tmpdir(), 'mac-check-fail-'));
  try {
    await assert.rejects(ensureSet(root, 'set-k', 'test', async (stage: string) => {
      writeFileSync(join(stage, 'half'), 'x');
      throw new Refusal('the download failed');
    }), /the download failed/u);
    assert.deepEqual(readdirSync(root), []);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('the check: both feature sets, tests included, offline, locked, two jobs, the vendored crates and nothing else', () => {
  assert.deepEqual(FEATURE_SETS.map((f) => f.args), [[], ['--no-default-features']]);
  const a = checkArgs({ manifest: '/w/src-tauri/Cargo.toml', vendor: '/c/vendor-x/crates', features: ['--no-default-features'] });
  assert.deepEqual(a, [
    'check', '--offline', '--locked', '--jobs', '2', '--manifest-path', '/w/src-tauri/Cargo.toml', '--tests', '--target', 'aarch64-apple-darwin',
    '--config', 'source.crates-io.replace-with="mac-check-vendor"', '--config', 'source.mac-check-vendor.directory="/c/vendor-x/crates"',
    '--no-default-features',
  ]);
  assert.equal(TARGET, 'aarch64-apple-darwin');
});

test('the environment: the Apple std by sysroot for target crates only, the stand-in compiler for the target only', () => {
  const env = insideEnv({ env: { PATH: '/bin', RUSTFLAGS: '-D warnings', CARGO_ENCODED_RUSTFLAGS: 'x', CC: '/usr/bin/gcc' }, sysroot: '/tmp/s' });
  assert.equal(env.CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS, '--sysroot /tmp/s');
  assert.ok(!('RUSTFLAGS' in env) && !('CARGO_ENCODED_RUSTFLAGS' in env), 'a global RUSTFLAGS would override the target\'s, and reach host build scripts');
  assert.equal(env.CC, '/usr/bin/gcc', 'host build scripts keep the host compiler');
  for (const k of ['CC_aarch64_apple_darwin', 'CXX_aarch64_apple_darwin', 'AR_aarch64_apple_darwin']) assert.equal(env[k], STAND_IN_CC);
  assert.equal(env.PATH, '/bin');
  // The flag is in cargo's fingerprint: a sysroot path that changed every run rebuilt every Apple
  // crate on a warm run (measured on #143: 284 crates, 85 s), so the path is one fixed name in the
  // container's private /tmp.
  assert.equal(SYSROOT, '/tmp/mac-check-sysroot');
});

test('the stand-in compiler compiles nothing and makes each named output, empty', () => {
  const dir = mkdtempSync(join(tmpdir(), 'mac-check-cc-'));
  try {
    writeFileSync(join(dir, 'a.c'), 'this is not C');
    const cc = spawnSync(STAND_IN_CC, ['-arch', 'arm64', '-mmacosx-version-min=11.0', '-c', join(dir, 'a.c'), '-o', join(dir, 'a.o')]);
    assert.equal(cc.status, 0);
    assert.equal(statSync(join(dir, 'a.o')).size, 0);
    const ar = spawnSync(STAND_IN_CC, ['cq', join(dir, 'liba.a'), join(dir, 'a.o')]);
    assert.equal(ar.status, 0);
    assert.equal(statSync(join(dir, 'liba.a')).size, 0);
    assert.match(readFileSync(STAND_IN_CC, 'utf8'), /STAND-IN/u, 'the file says what it is');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('a missing std with no network refuses, naming the set and the URL; an archive whose sha256 differs is refused; neither publishes', async () => {
  const checkout = mkdtempSync(join(tmpdir(), 'mac-check-prep-'));
  try {
    mkdirSync(join(checkout, 'src-tauri'));
    writeFileSync(join(checkout, 'src-tauri', 'Cargo.lock'), 'version = 4\n');
    const env = { [DIR_ENV]: join(checkout, 'sets') };
    const quiet = () => {};
    const offline = async () => { throw Object.assign(new TypeError('fetch failed'), { cause: { code: 'ENOTFOUND' } }); };
    await assert.rejects(prepare({ env, checkout, log: quiet, fetchImpl: offline, rustc: () => RUSTC_VV }), (e: Error) => {
      assert.ok(e instanceof Refusal);
      assert.match(e.message, /the Apple std for rustc 1\.99\.1 is not prepared/u);
      assert.match(e.message, /https:\/\/static\.rust-lang\.org\/dist\/channel-rust-1\.99\.1\.toml could not be fetched \(ENOTFOUND\)/u);
      return true;
    });
    const wrongArchive = async (url: string) => new Response(url.endsWith('.toml') ? MANIFEST : 'not the archive');
    await assert.rejects(prepare({ env, checkout, log: quiet, fetchImpl: wrongArchive, rustc: () => RUSTC_VV }), (e: Error) => {
      assert.ok(e instanceof Refusal);
      assert.match(e.message, /rust-std-1\.99\.1-aarch64-apple-darwin\.tar\.xz: sha256 \S+ is not the manifest's fe79d6ab5a0321de26463999d8c112b8ad3eafbcbcf822d66a2300b45dde1031/u);
      return true;
    });
    assert.deepEqual(readdirSync(join(checkout, 'sets')), [], 'nothing published, no stage left');
  } finally { rmSync(checkout, { recursive: true, force: true }); }
});
