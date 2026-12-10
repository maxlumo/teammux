// Board #239 (G1, ruling 239-1 (b)): the probe's process end exists only in the gui build, is called only by the
// probe's dialog, and the dialog opens only from the About row. Removed with the probe after the gate.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

const root = new URL('../../../', import.meta.url).pathname;
function files(dir: string, keep: (f: string) => boolean): string[] {
  return readdirSync(join(root, dir)).flatMap((n) => {
    const p = join(dir, n);
    if (statSync(join(root, p)).isDirectory()) return n === 'target' || n === 'gen' ? [] : files(p, keep);
    return keep(p) ? [p] : [];
  });
}
const uses = (dir: string, word: string, keep: (f: string) => boolean) =>
  files(dir, keep).filter((f) => readFileSync(join(root, f), 'utf8').includes(word));

test('g1_probe_end is defined once, in the gui build only, and called only by the probe dialog', () => {
  assert.deepEqual(uses('src', 'g1_probe_end', (f) => !/\.test\.ts$/u.test(f) && /\.(ts|svelte)$/u.test(f)), ['src/lib/app/G1Probe.svelte']);
  assert.deepEqual(uses('src-tauri/src', 'g1_probe_end', (f) => f.endsWith('.rs')), ['src-tauri/src/lib.rs']);
  const lib = readFileSync(join(root, 'src-tauri/src/lib.rs'), 'utf8');
  assert.match(lib, /#\[cfg\(feature = "gui"\)\]\n#\[tauri::command\]\nfn g1_probe_end\(\) \{/u, 'gui only, no argument');
  assert.equal(lib.match(/g1_probe_end/gu)?.length, 2, 'its definition and the handler list, nothing else');
});

test('the probe opens only from the About row\'s long-press or right-click', () => {
  assert.deepEqual(uses('src', 'G1Probe', (f) => !/\.test\.ts$/u.test(f) && f !== 'src/lib/app/G1Probe.svelte' && /\.(ts|svelte)$/u.test(f)), ['src/lib/app/Preferences.svelte']);
  const prefs = readFileSync(join(root, 'src/lib/app/Preferences.svelte'), 'utf8');
  assert.equal(prefs.match(/g1Open = true/gu)?.length, 2, 'the long-press and the right-click, one line');
  assert.match(prefs, /use:longpress=\{\{ onlongpress: \(\) => \{ g1Open = true; \} \}\} oncontextmenu=\{\(e\) => \{ e\.preventDefault\(\); g1Open = true; \}\}><strong class="config-field-label">TeamMux<\/strong>/u);
});

test('ruling 239-3 (3): with the embedded gateway (in the app\'s own process) the dialog says, before a run, that ending the app ends it', () => {
  const dialog = readFileSync(join(root, 'src/lib/app/G1Probe.svelte'), 'utf8');
  assert.match(dialog, /const embedded = \$derived\(localServer\.mode\?\.mode === 'embedded'\);/u);
  assert.match(dialog, /\{#if embedded\}<p class="dlg-note" role="note">\{w\('embedded'\)\}<\/p>\{\/if\}/u);
  const lib = readFileSync(join(root, 'src-tauri/src/lib.rs'), 'utf8');
  assert.match(lib, /std::thread::spawn\(move \|\| \{\n\s+rt\.block_on\(async \{[\s\S]{0,800}gateway::start_ready\(cfg, Some\(tx\)\)/u, 'the embedded server is a thread of the app\'s process');
});

test('ruling 239-8 (S): the host\'s Back acts on the probe first, and during a run does nothing', () => {
  const prefs = readFileSync(join(root, 'src/lib/app/Preferences.svelte'), 'utf8');
  assert.match(prefs, /onGoBack\?\.\(\(\) => \{\n(?:\s*\/\/.*\n)*\s*if \(g1Open\) \{ if \(!g1Busy\) g1Open = false; return true; \}/u);
  assert.match(prefs, /<G1Probe bind:busy=\{g1Busy\}/u);
});
