// Board #321 (owner 2026-10-09: "左侧大侧边栏的灰色 icon 图标…拐折处的那一点比较
// 亮"): a translucent ink composites once PER drawn element, so wherever two
// strokes of one icon overlap the overlap is brighter. Ink tokens are opaque;
// --text3 is the old translucent ink composited on --bg, so its rest colour is
// unchanged where it was always seen.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const css = await readFile(new URL('../../app.css', import.meta.url), 'utf8');
const hex = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const over = (ink: number[], a: number, bg: number[]) => ink.map((c, i) => Math.round(bg[i]! + a * (c - bg[i]!)));

test('ink tokens are opaque in both themes, so overlapping strokes cannot double (#321)', () => {
  // Every theme block, the #176 style blocks included (html[data-theme…][data-style…]); each
  // selector lists its .theme-look twin (#189, a theme card wears its look's own block).
  const blocks = [...css.matchAll(/^html\[data-theme="(dark|light)"\](\[data-style="(\w+)"\])?(?:, \.theme-look[^{]*)? \{([^}]*)\}/gmu)]
    .map(([, mode, , style, body]) => ({ id: `${mode}/${style ?? 'brand'}`, body: body! }));
  const get = (body: string, name: string) => body.match(new RegExp(`${name}: ([^;]+);`, 'u'))?.[1];
  assert.deepEqual(blocks.filter((b) => get(b.body, '--bg')).map((b) => b.id), ['dark/brand', 'light/brand', 'dark/black', 'light/paper'],
    'the two brand blocks and the two #176 styles declare a canvas');
  for (const b of blocks) {
    for (const n of ['--text', '--text2', '--text3']) {
      const ink = get(b.body, n);
      if (ink) assert.match(ink, /^#[0-9a-f]{6}$/u, `${b.id} ${n}: ${ink} must be an opaque hex`);
    }
  }
  // The values are the retired rgba inks over each theme's canvas.
  const at = (id: string) => blocks.find((b) => b.id === id)!.body;
  const dark = at('dark/brand'), light = at('light/brand');
  assert.deepEqual(hex(get(dark, '--text3')!), over([226, 232, 240], 0.45, hex(get(dark, '--bg')!)), 'dark: rgba(226,232,240,.45) on --bg');
  assert.deepEqual(hex(get(light, '--text3')!), over([26, 26, 46], 0.35, hex(get(light, '--bg')!)), 'light: rgba(26,26,46,.35) on --bg');
  // Pure black keeps brand dark's --text3 (#176): the composite on #000 fell below brand's contrast on
  // the lifted bubble, so the style declares no ink of its own.
  assert.equal(get(at('dark/black'), '--text3'), undefined);
  // Paper's --text3 is darkened to at least brand light's contrast (leader, #176 ruling R2), so it is
  // not the composite; design-language.md § Colour has the measured pair.
});
