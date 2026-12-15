import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// The brand files at the repository's head (board #197; design-language.md § the brand's own colours).
// They are generated; these rows pin what the owner asked of them, so a hand edit or a regeneration
// that loses one of them fails here.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const root = new URL('../', import.meta.url);
const read = (path: string) => readFile(new URL(path, root), 'utf8');
const outline = (svg: string) => (svg.match(/\sd="([^"]+)"/u)?.[1] ?? '').replace(/\s+/gu, ' ').trim();

const still = await read('assets/icon.svg');
const marks = { dark: await read('assets/icon-animated.svg'), light: await read('assets/icon-animated-light.svg') };

for (const [mode, svg] of Object.entries(marks)) {
  test(`the animated mark (${mode}) draws the mark itself: its outline is assets/icon.svg's`, () => {
    const glyph = (svg.match(/<path id="glyph" d="([^"]+)"/u)?.[1] ?? '').replace(/\s+/gu, ' ').trim();
    assert.ok(glyph.length > 1000, 'the outline is there');
    assert.equal(glyph, outline(still), 'the shape the line uncovers and settles into is the still mark, byte for byte');
    assert.match(svg, /<use id="fill" href="#glyph"/u, 'the resting shape is that outline');
    assert.match(svg, /<use id="guide" href="#glyph"/u, 'and so is the faint guide');
    assert.equal(svg.match(/<clipPath id="c\d+">/gu)?.length, 4, 'the four pieces of the mark, each the clip of its own strokes');
  });

  test(`the animated mark (${mode}) has no pen dot and closes by its own line (owner, 2026-12-08)`, () => {
    assert.doesNotMatch(svg, /<circle|offset-path/u, 'no dot leads the line');
    assert.match(svg, /stroke-linecap="butt"/u, 'the front of the line is flat');
    const strokes = svg.match(/<path id="p\d+" pathLength="100" stroke-dasharray="100 300" stroke-dashoffset="101"/gu) ?? [];
    assert.ok(strokes.length >= 5, `the line is drawn in strokes: ${strokes.length}`);
    for (let k = 0; k < strokes.length; k++) {
      assert.match(svg, new RegExp(`@keyframes d${k}\\{[^}]*\\}[^@]*38\\.46%,100%\\{stroke-dashoffset:0\\}`, 'u'), `stroke ${k} is whole when the line arrives`);
    }
    // the resting shape is opaque before the drawn line leaves: no dim moment, no gap filled afterwards
    assert.match(svg, /@keyframes fillin\{0%,38\.46%\{opacity:0\}42%\{opacity:1\}/u);
    assert.match(svg, /@keyframes pen\{0%,42%\{opacity:1\}47\.1%,100%\{opacity:0\}\}/u);
  });

  test(`the animated mark (${mode}) rests under reduced motion`, () => {
    assert.match(svg, /@media \(prefers-reduced-motion:reduce\)\{[^}]*animation:none\}#guide,#pen\{opacity:0\}#fill\{opacity:1\}\}/u);
  });
}

test('the two marks differ only in their paint: the sheen for a dark page, ink for a light one', () => {
  assert.match(marks.dark, /<linearGradient id="brand"/u);
  assert.match(marks.dark, /stroke="url\(#brand\)"/u);
  assert.doesNotMatch(marks.light, /linearGradient|drop-shadow/u, 'no sheen and no glow on a light page');
  assert.match(marks.light, /stroke="#0b0b0c"/u);
  const shape = (svg: string) => [...svg.matchAll(/<path id="p\d+"[^>]* d="([^"]+)"/gu)].map((m) => m[1]).join('|');
  assert.equal(shape(marks.dark), shape(marks.light), 'the same strokes');
});

test('the wordmark is outlines, in both paints', async () => {
  for (const [file, team, mux] of [['assets/logo.svg', '#ebe7e0', 'url(#sheen)'], ['assets/logo-light.svg', '#0b0b0c', '#7a5c2e']] as const) {
    const svg = await read(file);
    assert.doesNotMatch(svg, /<text|font-family/u, `${file}: no font has to load`);
    assert.match(svg, /<title>TeamMux/u);
    assert.deepEqual([...svg.matchAll(/<path fill="([^"]+)"/gu)].map((m) => m[1]), [team, mux], `${file}: Team, then Mux`);
  }
});

test('the README head shows the animated mark over the wordmark, each by the page\'s colour scheme', async () => {
  const head = (await read('README.md')).split('\n').slice(0, 12).join('\n');
  assert.match(head, /<source media="\(prefers-color-scheme: dark\)" srcset="assets\/icon-animated\.svg">\s*<img src="assets\/icon-animated-light\.svg" width="128" alt="">/u);
  assert.match(head, /<source media="\(prefers-color-scheme: dark\)" srcset="assets\/logo\.svg">\s*<img src="assets\/logo-light\.svg" width="220" alt="TeamMux">/u);
});
