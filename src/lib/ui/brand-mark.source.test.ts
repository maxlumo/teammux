// Board #176: the brand mark is ONE file drawn as a mask in --accent, and the theme tokens the terminal
// reads are opaque hex (terminal-theme.ts falls back to brand on anything else, silently).
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';

const root = new URL('../../../', import.meta.url);
const css = await readFile(new URL('src/app.css', root), 'utf8');
const app = await readFile(new URL('src/App.svelte', root), 'utf8');
const settings = await readFile(new URL('src/lib/app/Settings.svelte', root), 'utf8');

test('the mark is one file, assets/icon.svg, used as a mask painted with --accent', () => {
  const rule = css.match(/^\.brand-mark \{([^}]*)\}/mu)?.[1] ?? '';
  assert.match(rule, /background: var\(--accent\);/u);
  assert.match(rule, /-webkit-mask: url\(\/assets\/icon\.svg\) center \/ contain no-repeat;/u);
  assert.match(rule, /(?<!-webkit-)mask: url\(\/assets\/icon\.svg\) center \/ contain no-repeat;/u);
  for (const gone of ['icon-dark.svg', 'icon-light.svg']) {
    assert.equal(existsSync(new URL(`public/assets/${gone}`, root)), false, `${gone} is gone: one file`);
    assert.doesNotMatch(css + app + settings, new RegExp(gone.replace('.', '\\.'), 'u'), `nothing names ${gone}`);
  }
});

test('a glow is on a wrapper, never on the masked box, which would clip it (validator-2, #176 note 15)', () => {
  assert.doesNotMatch(css, /\.brand-mark[^{]*\{[^}]*filter/u, 'no filter on .brand-mark in app.css');
  assert.match(app, /<span class="logo" aria-hidden="true"><span class="brand-mark"><\/span><\/span>/u, 'the top bar wraps the mark');
  const logo = app.match(/\n {2}\.logo \{([^}]*)\}/u)?.[1] ?? '';
  assert.match(logo, /filter: drop-shadow\(0 0 6px color-mix\(in srgb, var\(--accent\) 40%, transparent\)\);/u, 'the wrapper glows');
  assert.match(settings, /<div class="icon"><span class="brand-mark" aria-hidden="true"><\/span><\/div>/u, 'the card glows on .icon around the mark');
  assert.doesNotMatch(app + settings, /class="[^"]*\bbrand-mark\b[^"]*\blogo\b|class="logo brand-mark/u, 'the wrapper and the mark are two boxes');
});

test('every --bg and --accent of the theme blocks is an opaque hex or a palette entry, and every palette entry is a hex (#176 P2-f)', () => {
  const blocks = [...css.matchAll(/^html\[data-theme="(dark|light)"\][^{]*\{([^}]*)\}/gmu)];
  assert.ok(blocks.length >= 10, `the theme blocks are read: ${blocks.length}`);
  for (const [head, , body] of blocks) {
    for (const m of body!.matchAll(/--(bg|accent): ([^;]+);/gu)) {
      assert.match(m[2]!, /^(#[0-9a-f]{6}|var\(--palette-(cyan|blue|violet|magenta)\))$/u, `${head.slice(0, 60)} --${m[1]}: ${m[2]}`);
    }
    for (const m of body!.matchAll(/--palette-\w+: ([^;]+);/gu)) assert.match(m[1]!, /^#[0-9a-f]{6}$/u, m[0]);
  }
});

test('each accent is stated once: the accent blocks read the palette, and the palette cyan is the brand accent', () => {
  for (const mode of ['dark', 'light']) {
    const brand = css.match(new RegExp(`^html\\[data-theme="${mode}"\\](?:, \\.theme-look[^{]*)? \\{[^}]*?--accent: (#[0-9a-f]{6});`, 'mu'))?.[1];
    const cyan = css.match(new RegExp(`^html\\[data-theme="${mode}"\\](?:, \\.theme-look[^{]*)? \\{ --palette-cyan: (#[0-9a-f]{6});`, 'mu'))?.[1];
    assert.ok(brand && cyan, mode);
    assert.equal(cyan, brand, `${mode}: the card of the default is the default accent`);
    for (const a of ['blue', 'violet', 'magenta']) {
      assert.match(css, new RegExp(`^html\\[data-theme="${mode}"\\]\\[data-accent="${a}"\\](?:, \\.theme-look[^{]*)? \\{ --accent: var\\(--palette-${a}\\);`, 'mu'), `${mode} ${a}`);
    }
  }
});
