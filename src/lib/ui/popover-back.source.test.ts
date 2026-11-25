import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

// Board #157 (leader's ruling 1, R1): ui/popover-back.ts is the ONE mechanism by which the phone's
// Back closes a popover. Before it, Files and Hub each put their own menu into their Back chain
// and every other caller did not, so Back peeled the page under an open menu. A caller that
// registers its ContextMenu or Select again would be the second mechanism, so this pin reads every
// page's Back registrations (a goBack callback body, a backLayers.register line) and requires that
// none names a ContextMenu's open state or close function, or either component.
const src = fileURLToPath(new URL('../..', import.meta.url));
const ui = (name: string) => readFileSync(new URL(`./${name}`, import.meta.url), 'utf8');

function svelteFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return svelteFiles(path);
    return name.endsWith('.svelte') && !name.endsWith('.test.svelte') ? [path] : [];
  });
}

/** The text of every Back registration: each `onGoBack?.(() => { … })` / `onGoBack(() => { … })`
 * body, brace-matched, and each `backLayers.register(` line. */
function backBodies(source: string): string[] {
  const out: string[] = [];
  for (const m of source.matchAll(/onGoBack\??\.?\(\s*\(\)\s*=>\s*\{/gu)) {
    let depth = 0, i = m.index! + m[0].length - 1;
    for (; i < source.length; i++) {
      if (source[i] === '{') depth++;
      else if (source[i] === '}' && --depth === 0) break;
    }
    out.push(source.slice(m.index!, i + 1));
  }
  for (const m of source.matchAll(/backLayers\.register\([^\n]*/gu)) out.push(m[0]);
  return out;
}

/** The identifiers a ContextMenu's caller opens and closes it with: `at={x…}` and `oncancel={y}`. */
function menuNames(source: string): string[] {
  const names: string[] = [];
  for (const m of source.matchAll(/<ContextMenu\b[^>]*>/gu)) {
    const at = /\bat=\{\s*([A-Za-z_$][\w$]*)/u.exec(m[0])?.[1];
    const cancel = /\boncancel=\{\s*(?:\(\)\s*=>\s*)?([A-Za-z_$][\w$]*)/u.exec(m[0])?.[1];
    for (const n of [at, cancel]) if (n && n !== 'null') names.push(n);
  }
  return names;
}

test('no page registers a ContextMenu or a Select with a Back chain: the popovers own that layer (#157)', () => {
  const files = [...svelteFiles(src), fileURLToPath(new URL('../../App.svelte', import.meta.url))];
  let bodies = 0;
  for (const file of files) {
    const source = readFileSync(file, 'utf8');
    const names = menuNames(source);
    for (const body of backBodies(source)) {
      bodies++;
      assert.doesNotMatch(body, /\b(ContextMenu|Select|contextMenu)\b/u, `${relative(src, file)}: a Back chain names a popover`);
      for (const name of names) {
        assert.doesNotMatch(body, new RegExp(`\\b${name.replace(/\$/gu, '\\$')}\\b`, 'u'),
          `${relative(src, file)}: a Back chain closes the ContextMenu opened by ${name}; ui/popover-back.ts does that`);
      }
    }
  }
  assert.ok(bodies >= 5, `the pin found the Back registrations (${bodies})`);
  assert.doesNotMatch(readFileSync(fileURLToPath(new URL('../hub/hub-back.ts', import.meta.url)), 'utf8'), /contextMenu/u);
});

test('the two popover components register once each, in their dismiss effect, and App asks right after own-back', () => {
  for (const name of ['ContextMenu.svelte', 'Select.svelte']) {
    const source = ui(name);
    assert.equal(source.match(/openPopover\(/gu)?.length, 1, `${name}: one registration`);
    assert.match(source, /unback\(\);/u, `${name}: the effect's cleanup removes it`);
  }
  const app = readFileSync(fileURLToPath(new URL('../../App.svelte', import.meta.url)), 'utf8');
  const own = app.indexOf('if (takeOwnBack()) return;');
  const pop = app.indexOf('if (closeTopPopover(document)) { navPush(); return; }');
  const scan = app.indexOf('if (scanOp) { scans.end(); navPush(); return; }');
  assert.ok(own > 0 && own < pop && pop < scan, 'own-back, then the popover, then the shell dialogs');
});
