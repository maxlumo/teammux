#!/usr/bin/env node
// Preflight for dev/build commands. Three jobs:
//
// 1. Development preflights fail FAST when the requested ports are already
//    taken, and say exactly who owns them. `web` checks 5173, `server` checks
//    9899, and `dev` checks the complete stack. Without this, a second Vite
//    process can nuke the dep cache (<checkout>/.vite since #464; it used to be
//    node_modules/.vite, shared by symlink with every worktree) before it loses
//    the port race (the "blank white page"), while a duplicate backend wastes a
//    build first. This guards the SAME port only. The cache being per checkout
//    isolates one checkout from another (a worktree's Vite no longer touches
//    the launch checkout's); it does NOT make a second Vite in the SAME
//    checkout safe on another port: both optimizers still share its .vite.
//
// 2. `preflight android-apk`: after `tauri android build`, re-point the
//    machine-local gradle build symlink (`app/build`) at THIS checkout's
//    output, when it is a symlink. Where a build dir is relocated into
//    ~/.cache/builds/gradle-builds/<dirname>-<md5(abs path)[:12]>/ the slug is
//    a pure function of the gradle root path, so we can compute the right
//    answer instead of guessing. On this host (measured 2026-10-15) nothing
//    relocates it any more — no global gradle init script exists, an earlier
//    version of this comment named `~/.gradle/init.d/00-build-dir.gradle.kts`
//    — the only relocation is the launch checkout's hand-made `app/build`
//    symlink (dated 2026-08-18), and a fresh git worktree builds in-tree: a
//    real `app/build` directory, left alone here. The postflight then only
//    insists that the APK exists at the in-project path; an `-unsigned` one
//    there is reported as the missing signing key it is (board #17).
//    A signed APK is then KEPT: copied to this checkout's gitignored
//    `temp/android/app-universal-release-<commit>[-dirty].apk`, and
//    `temp/android/latest.apk` is re-pointed at that copy (owner, 2026-11-09:
//    "能不能有软链接永远指向最新的"). gradle overwrites one fixed path per
//    build, so without the copy the previous APK is gone and nothing says
//    which commit the current one came from.
//
//    Two ways the symlink goes wrong, and the second one is the nasty one:
//    - DANGLING (cache pruned, or the path canonicalizes differently under the
//      zfs-boost overlay): the documented APK path 404s even though the build
//      SUCCEEDED. Loud, easy to spot.
//    - STALE BUT VALID: it points at another checkout's build dir — the same
//      repo cloned at a second path hashes to a different slug. Then a green
//      build silently serves that other tree's older APK, with a plausible
//      timestamp and everything. Hit for real on 2026-08-05: this checkout's
//      link had pointed at /Users/clawd/work/project/260226_tmux_mobile's
//      output since Jul 22, so a fresh build "produced" a day-old APK.
//    Healing only the dangling case is therefore not enough, and picking the
//    newest APK across all android-* dirs is exactly how you land on the wrong
//    checkout. Compute, compare, re-point.
//
// 3. `preflight android-env`: before `tauri android build`, refuse to start
//    unless the SDK tauri will use holds an NDK — without one tauri stops at
//    an interactive NDK prompt (board #460; see that mode below), and unless
//    the fullscreen wrapper covers every method the locked wry's chrome
//    client overrides (board #454, scripts/wry-chrome-client.mjs).
//
// Zero dependencies; runs everywhere node does.
import { execSync, spawnSync } from 'node:child_process';
import { existsSync, readlinkSync, realpathSync, unlinkSync, symlinkSync, readdirSync, statSync, lstatSync, copyFileSync, mkdirSync, renameSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { DEV_WEB_PORT, devServerPort } from './dev-ports.mjs';
import { checkChromeClient } from './wry-chrome-client.mjs';
import { cargoTargetDir, lockedCommand, withTargetDir } from './target-lock.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const mode = process.argv[2] || 'dev';

function whoOwnsPort(port) {
  try {
    const out = execSync(`lsof -nP -iTCP:${port} -sTCP:LISTEN`, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
    const line = out.trim().split('\n')[1];
    if (!line) return null;
    const [cmd, pid] = line.split(/\s+/);
    return { cmd, pid };
  } catch {
    return null; // lsof exits non-zero when nothing listens — that's the good case
  }
}

const serverPort = devServerPort();
const devPorts = {
  web: [[DEV_WEB_PORT, 'vite dev server']],
  server: [[serverPort, 'TeamMux WS server']],
  dev: [[DEV_WEB_PORT, 'vite dev server'], [serverPort, 'TeamMux WS server']],
};

if (mode in devPorts) {
  const conflicts = [];
  for (const [port, what] of devPorts[mode]) {
    const owner = whoOwnsPort(port);
    if (owner) conflicts.push({ port, what, ...owner });
  }
  if (conflicts.length) {
    const scope = mode === 'dev' ? 'dev stack' : `${mode} dev service`;
    console.error(`\n✋ ${scope} already running — refusing to start a duplicate.\n`);
    for (const c of conflicts) {
      console.error(`   port ${c.port} (${c.what}) is held by ${c.cmd} (pid ${c.pid})`);
    }
    console.error('\n   Reuse the running instance, or stop it first:');
    console.error(`   kill ${conflicts.map(c => c.pid).join(' ')}\n`);
    console.error('   (Starting a second Vite instance corrupts the dependency cache;');
    console.error('   a second backend would only fail after doing build work.)\n');
    process.exit(1);
  }
  process.exit(0);
}

/** Where a relocated `:app` build dir lands for this checkout (the cache dir
 *  the launch checkout's `app/build` symlink points into). The slug is
 *  "<dirname>-<md5(abs path of the GRADLE ROOT)[:12]>", and the `:app`
 *  subproject lands in `app/`. The root here is src-tauri/gen/android, NOT the
 *  repo root. No init script produces it on this host any more (2026-10-15). */
function expectedAppBuildDir(androidRoot) {
  const hash = createHash('md5').update(androidRoot).digest('hex').slice(0, 12);
  const slug = `${basename(androidRoot)}-${hash}`;
  return join(process.env.HOME || '', '.cache/builds/gradle-builds', slug, 'app');
}

/** Fallback for when the computed slug has no APK — the overlay case where
 *  gradle saw a different absolute path than we do. Newest APK wins, which is a
 *  guess: it can pick another checkout, so it is only ever a last resort. */
function newestAppBuildDir(apkRel) {
  const cache = join(process.env.HOME || '', '.cache/builds/gradle-builds');
  try {
    return readdirSync(cache)
      .filter(d => d.startsWith('android-'))
      .map(d => join(cache, d, 'app'))
      .filter(d => existsSync(join(d, apkRel)))
      .sort((a, b) => statSync(join(b, apkRel)).mtimeMs - statSync(join(a, apkRel)).mtimeMs)[0] || null;
  } catch {
    return null;
  }
}

/** `<short sha>` of this checkout's HEAD, `-dirty` appended when a tracked
 *  file is modified; null when `root` is not a git checkout (then nothing is
 *  kept: a name that does not say the commit is worth nothing). */
function buildLabel() {
  const git = (args) => spawnSync('git', ['-C', root, ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
  const head = git(['rev-parse', '--short=8', 'HEAD']);
  if (head.status !== 0) return null;
  const dirty = git(['status', '--porcelain', '--untracked-files=no']);
  return head.stdout.trim() + (dirty.status === 0 && dirty.stdout.trim() ? '-dirty' : '');
}

/** Copy the signed APK to `temp/android/app-universal-release-<label>.apk` and
 *  point `temp/android/latest.apk` (a relative symlink, replaced atomically) at
 *  it. Returns both paths, or null when there is no label. */
function keepApk(apk) {
  const label = buildLabel();
  if (!label) return null;
  const dir = join(root, 'temp/android');
  mkdirSync(dir, { recursive: true });
  const name = `app-universal-release-${label}.apk`;
  copyFileSync(apk, join(dir, name));
  const latest = join(dir, 'latest.apk');
  const tmp = join(dir, `.latest.apk.${process.pid}`);
  symlinkSync(name, tmp);
  renameSync(tmp, latest);
  return { copy: join(dir, name), latest };
}

if (mode === 'android-apk') {
  const androidRoot = join(root, 'src-tauri/gen/android');
  const link = join(androidRoot, 'app/build');
  const apkRel = 'outputs/apk/universal/release/app-universal-release.apk';
  try {
    const info = (() => { try { return lstatSync(link); } catch { return null; } })();
    // A real directory means this machine opted out of the redirect
    // (.gradle-local-build) — gradle really did build in-tree. Not ours to touch.
    if (!info || info.isSymbolicLink()) {
      const want = expectedAppBuildDir(androidRoot);
      const have = info ? readlinkSync(link).replace(/\/+$/, '') : null;
      const target = existsSync(join(want, apkRel)) ? want : newestAppBuildDir(apkRel);
      if (target && target !== have) {
        const why = have === null ? 'missing'
          : existsSync(have) ? 'STALE — it pointed at another checkout, so this build would have served ITS older APK'
          : 'dangling';
        if (info) unlinkSync(link);
        symlinkSync(target + '/', link);
        console.error(`🔗 gradle build symlink re-pointed (${why})`);
        if (have) console.error(`   was:  ${have}`);
        console.error(`   now:  ${target}`);
      }
    }
    const apk = join(link, apkRel);
    if (existsSync(apk)) {
      console.error(`📦 APK: ${apk}`);
      const kept = keepApk(apk);
      if (kept) {
        console.error(`📦 kept: ${kept.copy}`);
        console.error(`   latest: ${kept.latest} -> ${basename(kept.copy)}`);
      }
      process.exit(0);
    }
    // Board #17: gradle names a release APK it could not sign
    // `-unsigned` (no storeFile in key.properties, app/build.gradle.kts). That
    // is a missing key, not a redirect, and still not a release.
    const unsigned = apk.replace(/\.apk$/u, '-unsigned.apk');
    if (existsSync(unsigned)) {
      const absent = ['key.properties', 'keystore.jks'].map(f => join(androidRoot, f)).filter(f => !existsSync(f));
      console.error(`⚠️  the APK is unsigned: ${unsigned}`);
      console.error(absent.length ? `   missing: ${absent.join(', ')}`
        : `   ${join(androidRoot, 'key.properties')} and ${join(androidRoot, 'keystore.jks')} both exist: the APK predates them or gradle did not use them. Rebuild; if it is still unsigned, check storeFile in key.properties.`);
      console.error('   see docs/conventions/development.md § Android signing (a worktree symlinks both from the launch checkout).');
      process.exit(1);
    }
    console.error(`⚠️  build reported success but no APK at ${apk} — check the gradle build dir redirect (scripts/preflight.mjs).`);
    process.exit(1);
  } catch (e) {
    console.error(`⚠️  android-apk postflight failed: ${e.message}`);
    process.exit(1);
  }
}

/** The SDK and NDK tauri builds with, and what is wrong with them. */
function androidNdk() {
  // Board #460, measured with tauri-cli 2.10.0 (validator) and 2.11.1 (the
  // version build:android runs here): tauri takes the SDK from ANDROID_HOME,
  // else ANDROID_SDK_ROOT, else an auto-detected one, and the NDK from that
  // SDK's ndk/<version>/ — NDK_HOME does not decide it. With no ndk/<version>
  // there it ASKS whether to install the command line tools, a prompt nobody
  // answers under a tmm task (it hung for an hour on 2026-10-23: with
  // ANDROID_HOME unset the auto-detect picked this host's empty ~/Android/Sdk).
  // Which NDK: tauri takes the directory under ndk/ whose NAME sorts last as
  // a string — not the highest version, not by source.properties (measured
  // with 2.11.1: of 9.0.0 and 10.0.0 it uses 9.0.0; of a directory with
  // source.properties and an empty one named after it, the empty one, and
  // then fails loudly on the missing file instead of prompting). So the build
  // refuses to start unless the SDK is NAMED and the NDK tauri will pick
  // holds source.properties (the first file tauri reads). This checks
  // presence, not a complete NDK. NDK_HOME is optional; if set it must be
  // that NDK, compared through symlinks, since anything else names a
  // toolchain the build does not use. Nothing here sets or guesses a variable.
  const isDir = (p) => { try { return statSync(p).isDirectory(); } catch { return false; } };
  const isFile = (p) => { try { return statSync(p).isFile(); } catch { return false; } };
  const real = (p) => { try { return realpathSync(p); } catch { return null; } };
  const sdkVar = process.env.ANDROID_HOME ? 'ANDROID_HOME' : process.env.ANDROID_SDK_ROOT ? 'ANDROID_SDK_ROOT' : null;
  const sdk = sdkVar ? process.env[sdkVar] : '';
  const ndkHome = process.env.NDK_HOME || '';
  const ndkDir = sdk ? join(sdk, 'ndk') : '';
  // Byte order, as tauri (Rust) compares names.
  const names = sdk && isDir(ndkDir)
    ? (() => { try { return readdirSync(ndkDir).filter((d) => isDir(join(ndkDir, d))).sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b))); } catch { return []; } })()
    : [];
  const picked = names.length ? join(ndkDir, names.at(-1)) : '';
  const problems = [];
  if (!sdkVar) problems.push('ANDROID_HOME is not set — tauri would auto-detect an SDK, and stop at its NDK prompt if that one has no ndk/');
  else if (!isDir(sdk)) problems.push(`${sdkVar}=${sdk} is not a directory`);
  else if (!picked) problems.push(`${sdkVar}=${sdk} holds no NDK: no ${ndkDir}/<version>/`);
  else if (!isFile(join(picked, 'source.properties'))) problems.push(`${picked} — the NDK tauri would use (the name under ${ndkDir} that sorts last) — has no source.properties`);
  else if (ndkHome && real(ndkHome) !== real(picked)) {
    problems.push(`NDK_HOME=${ndkHome} is not ${picked}, the NDK tauri builds with (the name under ${ndkDir} that sorts last); unset NDK_HOME or name that one`);
  }
  return { problems, names, ndkDir, picked };
}

if (mode === 'android-env') {
  const { problems, names, ndkDir, picked } = androidNdk();
  if (problems.length) {
    console.error('\n✋ build:android needs an Android SDK that holds an NDK — refusing to start (tauri would stop at an interactive NDK prompt).\n');
    for (const p of problems) console.error(`   ${p}`);
    if (names.length) console.error(`\n   Under ${ndkDir}: ${names.join(', ')} — tauri uses ${picked}`);
    console.error('\n   See docs/conventions/development.md § Build targets (Android).\n');
    process.exit(1);
  }
  // Board #454: the fullscreen wrapper must forward every method the locked
  // wry's chrome client overrides (scripts/wry-chrome-client.mjs).
  const chrome = checkChromeClient(root);
  if (chrome.length === 0) process.exit(0);
  console.error('\n✋ build:android: the fullscreen chrome-client wrapper does not cover wry\'s chrome client — refusing to start.\n');
  for (const p of chrome) console.error(`   ${p}`);
  console.error('\n   See docs/design-docs/features/android-platform.md § Element fullscreen.\n');
  process.exit(1);
}

if (mode === 'android-check') {
  // Board #32 (incident 2026-11-05 17:05): main compiled on the desktop but
  // not for the phone. Code merged that day reached the desktop-only
  // `projects` module and a desktop-gated import from shared files, and
  // nothing in the gate compiled the mobile target, so it surfaced only when
  // the owner built the APK. This compiles the Rust lib for the APK's target
  // with the C toolchain of the NDK tauri would pick (the same guard as
  // build:android), so a leak is caught before merge. It needs only the NDK:
  // no emulator, no device, no gradle. minSdk 24 is
  // gen/android/app/build.gradle.kts's.
  const { problems, picked } = androidNdk();
  if (problems.length) {
    console.error('\n✋ check:android needs the Android SDK and NDK that build:android uses — refusing to start.\n');
    for (const p of problems) console.error(`   ${p}`);
    console.error('\n   See docs/conventions/development.md § Build targets (Android).\n');
    process.exit(1);
  }
  const host = process.platform === 'darwin' ? 'darwin-x86_64' : 'linux-x86_64';
  const bin = join(picked, 'toolchains', 'llvm', 'prebuilt', host, 'bin');
  // Under the target directory's lock (board #35): beside a running
  // test:rust it refuses instead of rebuilding under its test binaries.
  // The directory is the one cargo will write to (round 2), and cargo is
  // handed exactly it; started from the repo root, as test:rust is.
  const checkArgs = ['check', '--offline', '--locked', '--manifest-path', join(root, 'src-tauri', 'Cargo.toml'), '--lib', '--target', 'aarch64-linux-android'];
  const target = cargoTargetDir({ args: checkArgs, env: process.env, root });
  if (target.why) { console.error(`check:android: ${target.why}`); process.exit(1); }
  const [cmd, args] = lockedCommand(target.dir, 'check:android', 'cargo', withTargetDir(checkArgs, target.dir));
  const r = spawnSync(cmd, args, {
    cwd: root,
    stdio: 'inherit',
    env: { ...process.env, CC_aarch64_linux_android: join(bin, 'aarch64-linux-android24-clang'), AR_aarch64_linux_android: join(bin, 'llvm-ar') },
  });
  if (r.error) { console.error(`check:android: ${cmd}: ${r.error.message}`); process.exit(1); }
  process.exit(r.status ?? 1);
}

console.error(`unknown preflight mode: ${mode}`);
process.exit(1);
