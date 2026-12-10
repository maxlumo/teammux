#!/usr/bin/env node
// `pnpm run noise:wasm [-- --check]` (board #236, ruling 236-1): the ONE door to the clients' Noise
// module, src/lib/core/noise/ (the SAME snow the gateway runs, compiled to WebAssembly by the
// wrapper crate crates/noise-wasm). The module is a COMMITTED artefact, so no build of the UI needs a
// Rust toolchain (not this host, the Mac, the gates' containers, Android, INSTALL.md or the release).
//
//   (no flag)  rebuild it in docker/noise-wasm's image (rust by digest, the wasm32 target and
//              wasm-bindgen-cli at the pinned version, --locked) and write the four files and
//              src/lib/core/noise/manifest.json (every input's and output's sha256, the image, rustc
//              and wasm-bindgen as the container reported them);
//   --check    rebuild it the same way into a scratch directory and compare BYTES with the committed
//              files; exit 1 on any difference or on a toolchain other than the manifest's. It writes
//              nothing that git tracks. A REQUIRED gate of every change to the artefact, its
//              manifest, the wrapper crate or its lockfile (docs/conventions/development.md).
//
// Both need docker and the network (the image's base and crates.io); the build runs in the container
// only, as the host's own user, with a private CARGO_HOME under temp/noise-wasm/ (or
// $TEAMMUX_NOISE_CARGO). `offline()` is the check `pnpm test` runs (noise-wasm.test.ts): the
// artefact is the manifest's, and so is every input.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const DOCKERFILE = 'docker/noise-wasm/Dockerfile';
export const CRATE = 'crates/noise-wasm';
export const OUT = 'src/lib/core/noise';
export const MANIFEST = `${OUT}/manifest.json`;
/** The shared framing crate (ruling 236-3 (a)), a path dependency of the wrapper. */
export const FRAME = 'crates/noise-frame';
/** What the module is made from. */
export const INPUTS = [DOCKERFILE, `${CRATE}/Cargo.toml`, `${CRATE}/Cargo.lock`, `${CRATE}/src/lib.rs`, `${FRAME}/Cargo.toml`, `${FRAME}/src/lib.rs`];
/** What a release's rebuild covered, as its identity records it (board #247): the inputs and the output directory. */
export const MODULE_PATHS = [...INPUTS, OUT];
/** The WATCHED paths (board #247, ruling 247-2): a change under any of them means the rebuild check runs (the
 * leader's merge gate, the verifier). Wider than INPUTS on purpose: the script holds the build line, and a file
 * cargo or the Dockerfile picks up by its presence (a build.rs, a .cargo/config.toml) lies under a directory here
 * without being an input the manifest hashes. development.md § Release binaries lists exactly these; a row ties
 * them. */
export const WATCHED = ['crates/noise-wasm/', 'crates/noise-frame/', 'docker/noise-wasm/', `${OUT}/`, 'scripts/noise-wasm.mjs'];
/** What wasm-bindgen writes, all committed. */
export const OUTPUTS = ['noisewasm_bg.wasm', 'noisewasm.js', 'noisewasm.d.ts', 'noisewasm_bg.wasm.d.ts'];

const sha = (file) => createHash('sha256').update(readFileSync(file)).digest('hex');

/** The manifest's own note, compared like every other field it declares (ruling 236-8 (2)). */
export const NOTE = 'board #236: written by pnpm run noise:wasm; checked offline by scripts/noise-wasm.test.ts and by pnpm run noise:wasm -- --check';
/** The fields a manifest holds, exactly: each is compared by the offline check or by --check. */
export const FIELDS = ['image', 'inputs', 'note', 'outputs', 'rustc', 'wasmBindgen'];

/** The image the Dockerfile pins (its FROM, by digest). */
export function pinnedImage(at = root) {
  return /^FROM (\S+@sha256:[0-9a-f]{64})$/mu.exec(readFileSync(join(at, DOCKERFILE), 'utf8'))?.[1] ?? null;
}

/** The offline check: problems, [] when the artefact and every input are the manifest's. */
export function offline(at = root) {
  const problems = [];
  const m = JSON.parse(readFileSync(join(at, MANIFEST), 'utf8'));
  for (const f of INPUTS) {
    if (!existsSync(join(at, f))) problems.push(`${f}: missing`);
    else if (m.inputs?.[f] !== sha(join(at, f))) problems.push(`${f}: changed since the module was built (run pnpm run noise:wasm)`);
  }
  for (const f of OUTPUTS) {
    const p = join(at, OUT, f);
    if (!existsSync(p)) problems.push(`${OUT}/${f}: missing`);
    else if (m.outputs?.[f] !== sha(p)) problems.push(`${OUT}/${f}: not the manifest's bytes`);
  }
  if (Object.keys(m.inputs ?? {}).sort().join() !== [...INPUTS].sort().join()) problems.push('manifest: its inputs are not exactly INPUTS');
  if (Object.keys(m.outputs ?? {}).sort().join() !== [...OUTPUTS].sort().join()) problems.push('manifest: its outputs are not exactly OUTPUTS');
  // Ruling 236-8 (2): a declared value nothing compares may not exist. Offline: the fields are exactly
  // FIELDS, the note is NOTE, the image is the Dockerfile's pin; --check compares rustc, wasm-bindgen
  // and the image the rebuild ran in.
  if (Object.keys(m).sort().join() !== [...FIELDS].sort().join()) problems.push(`manifest: its fields are not exactly ${FIELDS.join(', ')}`);
  if (m.note !== NOTE) problems.push('manifest: its note is not the one noise:wasm writes');
  const pin = pinnedImage(at);
  if (!pin) problems.push(`${DOCKERFILE}: its FROM is not an image pinned by digest`);
  else if (m.image !== pin) problems.push(`manifest: its image "${m.image}" is not the one ${DOCKERFILE} pins ("${pin}")`);
  return problems;
}

function run(cmd, args) {
  const r = spawnSync(cmd, args, { stdio: ['ignore', 'pipe', 'inherit'], encoding: 'utf8' });
  if (r.status !== 0) throw new Error(`${cmd} ${args[0]} failed (${r.status ?? r.signal})`);
  return r.stdout;
}

/** Build the module of the tree at `at` in the pinned image into a fresh scratch directory under `root`'s
 * temp/; its path and the toolchain. */
function build(at = root) {
  const tag = `tmm-noise-wasm:${sha(join(at, DOCKERFILE)).slice(0, 12)}`;
  if (spawnSync('docker', ['image', 'inspect', tag], { stdio: 'ignore' }).status !== 0) {
    const b = spawnSync('docker', ['build', '-t', tag, join(at, 'docker/noise-wasm')], { stdio: 'inherit' });
    if (b.status !== 0) throw new Error('docker build failed');
  }
  const scratchRoot = join(root, 'temp/noise-wasm');
  mkdirSync(scratchRoot, { recursive: true });
  const out = mkdtempSync(join(scratchRoot, 'run-'));
  const cargo = process.env.TEAMMUX_NOISE_CARGO || join(scratchRoot, 'cargo');
  mkdirSync(cargo, { recursive: true });
  // The image the build RUNS in, read from docker (ruling 236-8 (2)): the container is started by the
  // image's ID, and that image's layers must begin with the layers of the base pinned by digest (docker
  // verified that digest when it pulled the base). Then `image` is the pin; otherwise it says what ran.
  const inspect = (ref, format) => spawnSync('docker', ['image', 'inspect', '--format', format, ref], { encoding: 'utf8' });
  const id = inspect(tag, '{{.Id}}').stdout.trim();
  const pin = pinnedImage(at);
  const base = pin ? inspect(pin, '{{json .RepoDigests}} {{json .RootFS.Layers}}') : { status: 1, stdout: '' };
  const [digests, baseLayers] = base.status === 0 ? base.stdout.trim().split(' ').map((j) => JSON.parse(j)) : [[], null];
  const layers = JSON.parse(inspect(id, '{{json .RootFS.Layers}}').stdout || 'null');
  const fromPin = !!pin && digests.includes(pin.replace(/^[^@]*\//u, '')) && Array.isArray(baseLayers) && Array.isArray(layers) && baseLayers.every((l, i) => layers[i] === l);
  const image = fromPin ? pin : `${id} (not shown to be built from ${pin ?? 'a pinned image'})`;
  const said = run('docker', ['run', '--rm', '--user', `${process.getuid()}:${process.getgid()}`,
    '-v', `${join(at, CRATE)}:/crates/noise-wasm:ro`, '-v', `${join(at, FRAME)}:/crates/noise-frame:ro`, '-v', `${out}:/out`, '-v', `${cargo}:/cargo`, '-e', 'CARGO_HOME=/cargo', id, 'sh', '-c',
    'set -e; rustc --version; wasm-bindgen --version; cargo build -q --locked --release --target wasm32-unknown-unknown --manifest-path /crates/noise-wasm/Cargo.toml --target-dir /out/target; wasm-bindgen --target web --out-dir /out/pkg /out/target/wasm32-unknown-unknown/release/noisewasm.wasm']);
  const [rustc, wasmBindgen] = said.trim().split('\n');
  return { pkg: join(out, 'pkg'), rustc, wasmBindgen, image };
}

/** The rebuild check of the tree at `at` (`--check`, and `pnpm run release` before it builds anything, board
 * #247): rebuild in the pinned image and compare BYTES with the committed files, the toolchain and image with the
 * manifest's, and the offline check. `problems` is [] when the committed module is this source's. */
export function rebuildCheck(at = root) {
  let m;
  // A manifest that cannot be read or parsed is a problem by name, never an exception (ruling 247-3 (3)).
  try { m = JSON.parse(readFileSync(join(at, MANIFEST), 'utf8')); } catch (e) {
    return { problems: [`${MANIFEST}: cannot be read or parsed (${e.message})`], rustc: null, wasmBindgen: null, image: null };
  }
  const b = build(at);
  const bad = [];
  if (b.rustc !== m.rustc) bad.push(`rustc: built with "${b.rustc}", the manifest says "${m.rustc}"`);
  if (b.wasmBindgen !== m.wasmBindgen) bad.push(`wasm-bindgen: built with "${b.wasmBindgen}", the manifest says "${m.wasmBindgen}"`);
  if (b.image !== m.image) bad.push(`image: built in "${b.image}", the manifest says "${m.image}"`);
  for (const f of OUTPUTS) {
    if (!readFileSync(join(b.pkg, f)).equals(readFileSync(join(at, OUT, f)))) bad.push(`${OUT}/${f}: the rebuild's bytes differ`);
  }
  bad.push(...offline(at));
  return { problems: bad, rustc: b.rustc, wasmBindgen: b.wasmBindgen, image: b.image };
}

function main(argv) {
  const check = argv.includes('--check');
  if (check) {
    const b = rebuildCheck();
    const bad = b.problems;
    for (const l of bad) console.log(`noise:wasm --check: FAIL ${l}`);
    console.log(bad.length ? 'noise:wasm --check: FAILED' : `noise:wasm --check: the committed module is this source's, byte for byte (${b.rustc}; ${b.wasmBindgen})`);
    return bad.length ? 1 : 0;
  }
  const b = build();
  mkdirSync(join(root, OUT), { recursive: true });
  for (const f of OUTPUTS) copyFileSync(join(b.pkg, f), join(root, OUT, f));
  const manifest = {
    note: NOTE,
    image: b.image, rustc: b.rustc, wasmBindgen: b.wasmBindgen,
    inputs: Object.fromEntries(INPUTS.map((f) => [f, sha(join(root, f))])),
    outputs: Object.fromEntries(OUTPUTS.map((f) => [f, sha(join(root, OUT, f))])),
  };
  writeFileSync(join(root, MANIFEST), `${JSON.stringify(manifest, null, 2)}\n`);
  for (const [f, h] of Object.entries(manifest.outputs)) console.log(`noise:wasm: ${OUT}/${f} ${h}`);
  return 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try { process.exitCode = main(process.argv.slice(2)); } catch (e) { console.log(`noise:wasm: FAILED ${e.message}`); process.exitCode = 1; }
}
