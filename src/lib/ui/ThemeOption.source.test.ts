import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

// ui/ThemeOption (board #189, owner 2026-11-30): a theme option is SHOWN, not named.
// design-language.md § The theme choice holds the rule; this pins its mechanical form.
const SRC = new URL('../../', import.meta.url); // src/
const source = await readFile(new URL('lib/ui/ThemeOption.svelte', SRC), 'utf8');
const style = source.match(/<style>([\s\S]*)<\/style>/u)?.[1] ?? '';
const css = await readFile(new URL('app.css', SRC), 'utf8');
const prefs = await readFile(new URL('lib/app/Preferences.svelte', SRC), 'utf8');

/** The tokens a miniature may paint with: each is declared IN the theme blocks, so a
 *  `.theme-look` re-declares it for its own look. A :root token (--bubble-in, say) is
 *  computed on html and would inherit the PAGE's look into every card. */
const LOOK_TOKENS = ['--bg', '--hub-tab-frame', '--border', '--surface2', '--text3', '--accent'];

test('one component is every theme choice: mode, light style, dark style and accent', () => {
  const uses = [...prefs.matchAll(/<ThemeOption value=\{themeChoice\.(\w+)\}/gu)].map((m) => m[1]);
  assert.deepEqual(uses, ['mode', 'light', 'dark', 'accent']);
  assert.doesNotMatch(prefs, /<Segmented value=\{themeChoice/u, 'no theme choice is a Segmented row any more');
});

test('a radiogroup of radios, one tab stop, keyed by the arrows, Home and End', () => {
  assert.match(source, /<div class="theme-options" role="radiogroup" tabindex="-1" aria-label=\{ariaLabel\}/u);
  assert.match(source, /role="radio" aria-checked=\{checked\} tabindex=\{checked \|\| \(i === 0 && !chosen\) \? 0 : -1\}/u, 'roving tabindex');
  assert.match(source, /<span class="mini" aria-hidden="true">/u, 'the miniature is decoration; the label names the card');
  for (const key of ['ArrowRight', 'ArrowDown', 'ArrowLeft', 'ArrowUp', "'Home'", "'End'"]) assert.ok(source.includes(key), key);
});

test('tokens only: no literal colour, no raw px but the hairline', () => {
  const bare = style.replace(/\/\*[\s\S]*?\*\//gu, '').replace(/@media \(max-width: 760px\)/u, ''); // the compact breakpoint
  assert.doesNotMatch(bare, /#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(|\b(white|black)\b/iu, 'no literal colour');
  const px = [...bare.matchAll(/(?<![\w-])(\d+(?:\.\d+)?)px/gu)].map((m) => m[0]);
  assert.deepEqual([...new Set(px)], ['1px'], 'only the 1px hairline is raw; every size is a token');
  for (const token of ['--theme-option-w', '--theme-option-h', '--theme-option-gap', '--theme-option-ring', '--theme-option-micro']) {
    assert.match(css, new RegExp(`${token}: \\d+px;`, 'u'), `${token} is defined once in app.css`);
  }
});

test('each card paints with the tokens of its OWN look (acceptance 5)', () => {
  // The look's attributes sit on .theme-look, never on the button: the chosen ring stays the page's.
  assert.match(source, /<span class="theme-look" data-theme=\{l\.theme\} data-style=\{l\.style === 'brand' \? undefined : l\.style\}\s+data-accent=\{l\.accent === 'cyan' \? undefined : l\.accent\}>/u);
  // Every rule drawn INSIDE a look reads only the look tokens.
  const inside = ['.theme-look', '.bar', '.title', '.bubble', '.line', '.sent'];
  for (const m of style.matchAll(/([^{}]+)\{([^}]*)\}/gu)) {
    const selector = m[1]!.replace(/\/\*[\s\S]*?\*\//gu, '').trim();
    if (!inside.some((s) => selector.split(/[\s,+>]+/u).includes(s) || selector.startsWith(s))) continue;
    for (const v of m[2]!.matchAll(/var\((--[\w-]+)\)/gu)) {
      if (v[1]!.startsWith('--theme-option-')) continue; // geometry, theme-independent
      assert.ok(LOOK_TOKENS.includes(v[1]!), `${selector} paints with ${v[1]}, not a look token`);
    }
  }
  // Each look token is declared in BOTH base blocks, and those blocks also match a card.
  for (const theme of ['dark', 'light']) {
    const head = `html[data-theme="${theme}"], .theme-look[data-theme="${theme}"] {`;
    const start = css.indexOf(head);
    assert.ok(start >= 0, `the ${theme} base block is a selector list with its .theme-look twin`);
    const block = css.slice(start, css.indexOf('\n}', start));
    for (const token of LOOK_TOKENS) assert.match(block, new RegExp(`${token}:`, 'u'), `${theme} declares ${token}`);
  }
});

test('every theme block of app.css also matches a card, so a new style or accent is one block', () => {
  // A theme block's head is the attributes alone; a rule for something INSIDE the page under one style
  // (board #260: the drawer's edge under pure black, `html[…] .side-sheet…`) is not a block a card wears.
  const heads = [...css.matchAll(/^(html\[data-theme[^{]*)\{/gmu)].map((m) => m[1]!.trim())
    .filter((head) => /^html(\[[^\]]+\])+$/u.test(head.split(/,\s*/u)[0]!));
  assert.ok(heads.length >= 14, `found ${heads.length} theme blocks`);
  for (const head of heads) {
    const [page, card, ...rest] = head.split(/,\s*/u);
    assert.equal(rest.length, 0, head);
    assert.equal(card, `.theme-look${page!.slice('html'.length)}`, `${head}: the card twin names the same attributes`);
  }
});
