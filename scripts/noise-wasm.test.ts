import './test-preload.mjs'; // first: the host refusal before any body (board #282)
import test from 'node:test';
import assert from 'node:assert/strict';
import { cpSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DOCKERFILE, INPUTS, MANIFEST, MODULE_PATHS, OUT, OUTPUTS, WATCHED, offline, pinnedImage } from './noise-wasm.mjs';

// Board #236 (ruling 236-1 (1)): the OFFLINE check, run by pnpm test: the committed module is the
// manifest's, byte for byte, and so is every input. The REBUILD check (pnpm run noise:wasm -- --check)
// needs docker and the network and is a gate of its own.
test('the committed Noise module and every input are the manifest\u2019s', () => {
  assert.deepEqual(offline(), []);
});

/** A scratch copy of exactly the files the check reads. */
function copy() {
  const at = mkdtempSync(join(tmpdir(), 'noise-wasm-'));
  for (const f of new Set([...INPUTS, DOCKERFILE, MANIFEST, ...OUTPUTS.map((o) => `${OUT}/${o}`)])) cpSync(f, join(at, f), { recursive: true });
  return at;
}

test('a source change without a rebuild, or a changed module, fails by name', () => {
  const a = copy();
  writeFileSync(join(a, 'crates/noise-wasm/src/lib.rs'), `${readFileSync(join(a, 'crates/noise-wasm/src/lib.rs'), 'utf8')}\n// an edit\n`);
  assert.deepEqual(offline(a), ['crates/noise-wasm/src/lib.rs: changed since the module was built (run pnpm run noise:wasm)']);
  const b = copy();
  const wasm = readFileSync(join(b, OUT, 'noisewasm_bg.wasm'));
  wasm[1000] ^= 1;
  writeFileSync(join(b, OUT, 'noisewasm_bg.wasm'), wasm);
  assert.deepEqual(offline(b), [`${OUT}/noisewasm_bg.wasm: not the manifest's bytes`]);
});

// Ruling 236-8 (2): a declared value nothing compares may not exist. Offline: the fields are exactly
// the six, the note is noise:wasm's, the image is the Dockerfile's pin by digest. (--check compares
// rustc, wasm-bindgen and the image the rebuild RAN in; validator-2's control changes each alone.)
test('every field the manifest declares is compared: one changed alone fails by name', () => {
  const pin = pinnedImage();
  assert.match(pin ?? '', /^rust@sha256:[0-9a-f]{64}$/u, 'the Dockerfile pins its image by digest');
  assert.equal(JSON.parse(readFileSync(MANIFEST, 'utf8')).image, pin);
  const edit = (change: (m: any) => void) => {
    const at = copy();
    const m = JSON.parse(readFileSync(join(at, MANIFEST), 'utf8'));
    change(m);
    writeFileSync(join(at, MANIFEST), JSON.stringify(m));
    return offline(at);
  };
  assert.deepEqual(edit((m) => { m.image = 'rust@sha256:' + '0'.repeat(64); }), [`manifest: its image "rust@sha256:${'0'.repeat(64)}" is not the one docker/noise-wasm/Dockerfile pins ("${pin}")`]);
  assert.deepEqual(edit((m) => { m.note = 'x'; }), ['manifest: its note is not the one noise:wasm writes']);
  assert.deepEqual(edit((m) => { m.extra = 1; }), ['manifest: its fields are not exactly image, inputs, note, outputs, rustc, wasmBindgen']);
  assert.deepEqual(edit((m) => { delete m.rustc; }), ['manifest: its fields are not exactly image, inputs, note, outputs, rustc, wasmBindgen']);
  // The Dockerfile's pin changed without a rebuild: the input's hash and the image both say so.
  const at = copy();
  writeFileSync(join(at, DOCKERFILE), readFileSync(join(at, DOCKERFILE), 'utf8').replace(/sha256:[0-9a-f]{64}/u, `sha256:${'1'.repeat(64)}`));
  assert.deepEqual(offline(at), [`${DOCKERFILE}: changed since the module was built (run pnpm run noise:wasm)`, `manifest: its image "${pin}" is not the one ${DOCKERFILE} pins ("rust@sha256:${'1'.repeat(64)}")`]);
});

// Ruling 236-1 (2): ONE copy. The only WebAssembly under src/ is the Noise module.
test('the only wasm under src/ is the Noise module', () => {
  const found: string[] = [];
  const walk = (d: string) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else if (e.name.endsWith('.wasm')) found.push(p); } };
  walk('src');
  assert.deepEqual(found, [`${OUT}/noisewasm_bg.wasm`]);
});

// Ruling 236-1 (3): the wrapper crate is not part of the app's build: src-tauri does not depend on
// it, and the crate is its own workspace.
test('the app does not build the wrapper crate', () => {
  assert.doesNotMatch(readFileSync('src-tauri/Cargo.toml', 'utf8'), /noisewasm|noise-wasm/u);
  assert.match(readFileSync('crates/noise-wasm/Cargo.toml', 'utf8'), /^\[workspace\]$/mu);
});

// Ruling 236-1 (2): ONE loader. The module is imported by src/lib/core/noise.ts and by nothing else
// under src/ (the tests' gateway double, scripts/noise-double.mjs, is not product code).
test('the one loader imports the committed module and nothing else under src/ does', () => {
  const importers: string[] = [];
  const walk = (d: string) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else if (/\.(ts|js|svelte)$/u.test(e.name) && !p.startsWith(`${OUT}/`) && /noisewasm/u.test(readFileSync(p, 'utf8'))) importers.push(p); } };
  walk('src');
  assert.deepEqual(importers, ['src/lib/core/noise.ts']);
  assert.match(readFileSync('src/lib/core/noise.ts', 'utf8'), /^import init, \{ keypair, Side \} from '\.\/noise\/noisewasm\.js';$/mu);
});

// Ruling 236-1 (2): the gateway's snow and the wrapper's snow are the SAME: version, source and
// checksum, read from the two lockfiles.
test('the gateway and the clients lock the same snow', () => {
  const entry = (lock: string) => {
    const m = /\[\[package\]\]\nname = "snow"\nversion = "([^"]+)"\nsource = "([^"]+)"\nchecksum = "([0-9a-f]+)"/u.exec(readFileSync(lock, 'utf8'));
    assert.ok(m, `${lock} locks snow`);
    return m.slice(1);
  };
  const app = entry('src-tauri/Cargo.lock');
  assert.deepEqual(entry('crates/noise-wasm/Cargo.lock'), app);
  assert.equal(app[0], '0.10.3');
});

// Board #247 (ruling 247-2): two lists. WATCHED (what triggers the rebuild check) holds every input and the output
// directory, and the script; development.md's marked block lists exactly WATCHED.
test('every input and the output lie under a watched path, the script is watched, and development.md lists exactly WATCHED', () => {
  const under = (p: string) => WATCHED.some((w) => (w.endsWith('/') ? p.startsWith(w) || `${p}/` === w : p === w));
  for (const p of [...INPUTS, OUT]) assert.ok(under(p), `${p} lies under a watched path`);
  assert.ok(WATCHED.includes('scripts/noise-wasm.mjs'));
  assert.deepEqual(MODULE_PATHS, [...INPUTS, OUT]);
  const doc = readFileSync('docs/conventions/development.md', 'utf8');
  const block = /<!-- watched: scripts\/noise-wasm\.mjs WATCHED -->\n([\s\S]*?)\n<!-- \/watched -->/u.exec(doc)?.[1];
  assert.ok(block, 'the docs hold the marked list');
  assert.deepEqual(block.split('\n').map((l) => /^- `([^`]+)`$/u.exec(l)?.[1] ?? `not a path line: ${l}`), WATCHED);
});
