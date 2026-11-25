// Source contract for the ONE segmented control (design-language.md §3,
// motion.md §1.14, board #86): the chosen option is marked by a pill that
// TRAVELS (ui/indicator.ts), so every segmented row in the app must be this
// component — a hand-rolled `.segmented` div would light its buttons up in
// place and drift from the dialect without anything failing.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const SRC = new URL('../', import.meta.url); // src/lib/
const source = await readFile(new URL('ui/Segmented.svelte', SRC), 'utf8');
const style = source.match(/<style>[\s\S]*<\/style>/u)?.[0] ?? '';

test('the pill is the atom and the action places it', () => {
  assert.match(source, /<div class="segmented" class:iconic class:swatched role="group"[^>]*use:slideIndicator=\{\{ key: value, active: '\.active' \}\}>/u,
    'the container carries the action keyed on the value');
  assert.match(source, /<span class="slide-pill control" aria-hidden="true"><\/span>/u, 'the shared compact paint variant is the first child');
  assert.match(source, /class="state-ctl" class:active=\{o\.value === value\} aria-pressed=\{o\.value === value\}/u,
    'each option is a .state-ctl (ink cross-fades) and announces its state');
  assert.match(style, /\.segmented \{\s*position: relative;/u, 'the container is the pill’s containing block');
  assert.match(style, /\.segmented button \{\s*position: relative; z-index: 1;/u, 'the buttons sit above the pill');
});

test('compact selection uses one neutral marker, not outlined boxes per choice (#161)', () => {
  const active = style.match(/\.segmented button\.active \{([^}]*)\}/u)?.[1] ?? '';
  // Owner-selected #160 replaces #155's group outline; action/geometry stay shared.
  assert.match(active, /font-weight: 600/u, 'a text-weight cue survives loss of color');
  assert.match(style, /\.segmented::before \{[^}]*background: var\(--control-surface\)/u, 'one quiet inset track');
  assert.doesNotMatch(style, /var\(--control-border\)/u);
  assert.match(style, /\.segmented button \{[^}]*border: 0/u, 'no separate option frames');
  assert.doesNotMatch(active, /background/u, 'no background of its own — that would be a second highlight');
  // The atom's look (compact surface and glide) lives in app.css, not here.
  assert.doesNotMatch(style, /\.slide-pill/u);
});

test('equal segments expose their actual max-content width to compact row wrapping (#162)', () => {
  // A flex group's sum of unequal label widths underestimates the equal
  // rendered tracks. Native grid sizing accounts for the longest option.
  const group = style.match(/\.segmented \{([^}]+)\}/u)?.[1] ?? '';
  assert.match(group, /display: grid/u);
  assert.match(group, /grid-auto-flow: column/u);
  assert.match(group, /grid-auto-columns: 1fr/u);
});

test('Preferences spells every segmented row through the component', async () => {
  const prefs = await readFile(new URL('app/Preferences.svelte', SRC), 'utf8');
  const markup = prefs.replace(/<style>[\s\S]*<\/style>/u, '');
  assert.doesNotMatch(markup, /class="segmented/u, 'no hand-rolled .segmented markup');
  assert.match(markup, /import Segmented from '\.\.\/ui\/Segmented\.svelte'/u);
  const uses = markup.match(/<Segmented\b/gu) ?? [];
  // #156: boolean preferences deliberately move to Switch, not a second
  // segmented implementation. Only the five multi-choice preferences remain.
  assert.ok(uses.length >= 5, `theme, language, layout, feed level, notify level — got ${uses.length}`);
  assert.match(markup, /<Switch checked=\{notifyOn\}/u);
  assert.doesNotMatch(prefs, /\.segmented/u, 'the dialect’s CSS moved with it');
});

test('an icon option draws a glyph and keeps its words as the accessible name (#326)', () => {
  // The scratch panel's two edges are icons ("你用两个小图标去做状态切换"), and
  // that is a MODE of the one segmented control, not two hand-rolled buttons:
  // same travelling pill, same aria-pressed, same disabled contract.
  assert.match(source, /options: \{ value: T; label: string; icon\?: string; swatch\?: string \}\[\];/u, 'the icon is part of the option');
  assert.match(source, /const iconic = \$derived\(options\.every\(\(o\) => !!o\.icon\)\);/u,
    'a row is iconic only when EVERY option is — the pill cannot travel between cells of two shapes');
  assert.match(source, /aria-label=\{iconic \? o\.label : undefined\}/u, 'the label becomes the accessible name');
  assert.match(source, /\{#if iconic\}<Icon name=\{o\.icon \?\? ''\} size=\{14\} \/>\{:else\}\{#if swatched\}[^]*?\{\/if\}\{o\.label\}\{\/if\}/u,
    'and the whole row follows one verdict, so a mixed row cannot render half-iconic');
  // An icon-only control needs a NAME on hover, and the app has exactly one
  // way to give it: the shared hover card (design-language §3 — a native
  // `title` next to it would be a second tooltip species).
  assert.match(source, /use:hoverInfo=\{iconic \? \(\) => \(\{ title: o\.label \}\) : null\}/u);
  assert.doesNotMatch(source, /title=/u, 'no native title beside the shared hover card');
  // Icon cells are square and wear the icon-only ink families; the text rows
  // keep their own padding and size untouched.
  // #172: the square floor moved here from every option; a text cell's minimum is its text.
  assert.match(style, /\.segmented\.iconic button \{ display: grid; place-items: center; padding: 0; color: var\(--text2\); min-width: var\(--control-height\); \}/u);
  assert.match(style, /\.segmented\.iconic button\.active \{ color: var\(--text\); \}/u);
  // #172 moved the block padding from 0 to 4px so a wrapped label keeps off the
  // edges; one line still fills --control-height. The inline 8px is unchanged.
  assert.match(style, /\.segmented button \{[^}]*padding: 4px 8px/u, 'the text dialect keeps its 8px inline padding');
});

test('a cell is never narrower than its text, and the text never leaves it (#172)', async () => {
  // The owner's frame (2026-11-20): "To me + progress" ran 34px past its cell.
  // An explicit min-width on the option replaced the grid's content minimum,
  // so a 1fr track shrank under nowrap text. Fail closed on each half.
  const button = style.match(/\.segmented button \{([^}]+)\}/u)?.[1] ?? '';
  assert.doesNotMatch(button, /(?<![-\w])min-width:/u, 'no fixed minimum in place of the content minimum');
  assert.doesNotMatch(style, /white-space: nowrap/u, 'a label that cannot fit wraps inside its cell');
  assert.match(button, /overflow-wrap: anywhere/u, 'a word wider than its cell breaks inside it and counts in min-content');
  assert.match(button, /min-height: var\(--control-height\)/u, 'one line keeps the control height');
  assert.doesNotMatch(button, /(?<![-\w])height:/u, 'a wrapped label grows the cell');
  const group = style.match(/\.segmented \{([^}]+)\}/u)?.[1] ?? '';
  assert.match(group, /height: max-content; min-height: var\(--control-height\)/u, 'content height, never stretched by a parent row');
  // Icon cells keep their square floor: a glyph has no text to size them.
  assert.match(style, /\.segmented\.iconic button \{[^}]*min-width: var\(--control-height\)/u);
});

test('a cell does not change width when the selection moves: both weights are budgeted (#172)', () => {
  // Measured: 'To me + progress' is 113px at 400 and 110px at 600, 'Finished'
  // 53px and 55px. A budget for the bold form alone still moved cells by 3px.
  assert.match(source, /data-label=\{iconic \? undefined : o\.label\}/u, 'the label rides on the button for the budget');
  const budget = style.match(/\.segmented:not\(\.iconic\) button::before, \.segmented:not\(\.iconic\) button::after \{([^}]+)\}/u)?.[1] ?? '';
  // The plain form first: an engine that does not parse `/ ""` keeps it.
  assert.match(budget, /content: attr\(data-label\); content: attr\(data-label\) \/ "";/u);
  assert.match(budget, /display: block; height: 0; overflow: hidden; visibility: hidden;/u, 'laid out, never seen or announced');
  // The budget's weights ARE the two cue weights (review P2): the chosen weight is
  // read from .active, and the rest weight is the `font` shorthand's normal (400), so
  // a changed cue weight cannot leave the budget stale.
  const chosen = style.match(/\.segmented button\.active \{ font-weight: (\d+); \}/u)?.[1];
  assert.ok(chosen, 'the chosen weight is declared once');
  assert.match(style, new RegExp(`button::after \\{ font-weight: ${chosen}; \\}`, 'u'), 'the bold budget is the chosen weight');
  const button = style.match(/\.segmented button \{([^}]+)\}/u)?.[1] ?? '';
  assert.match(button, /font: var\(--fs-body\)\/var\(--control-line-height\) var\(--font-ui\);/u, 'the shorthand sets the rest weight to normal');
  assert.doesNotMatch(button, /font-weight/u, 'and nothing changes it');
  assert.match(style, /button::before \{ font-weight: 400; \}/u, 'the regular budget is normal (400)');
});

test('a Settings row lets a segmented control take its one-line width before it wraps (#172)', async () => {
  const app = await readFile(new URL('../app.css', SRC), 'utf8');
  // Fix round 1 (leader's note 10, measured at a real 776px x zoom 1.8): a floor of
  // min(260px, 100%) is 386px with the label's 110 and the 16 gap, and pushed every
  // segmented row out of a 353px row. The floor is what the row leaves beside the label.
  assert.match(app, /\.preference-row:has\(> \.pref-control > \.segmented\) \{ grid-template-columns: minmax\(var\(--config-pref-label\), 1fr\) minmax\(min\(var\(--config-pref-value\), 100% - var\(--config-pref-label\) - var\(--config-pref-gap\)\), max-content\); \}/u,
    'the value column grows from the 260px cap to the control\u2019s max-content, and its floor never exceeds the row');
  assert.match(app, /\.preference-row \{[^}]*grid-template-columns: minmax\(var\(--config-pref-label\), 1fr\) minmax\(0, var\(--config-pref-value\)\);/u, 'every other row is unchanged');
});

test('a colour choice draws a rounded-square swatch beside its words, all options or none (#176)', () => {
  // Leader's ruling R6 on #176: a colour choice is not a state, so its mark is a
  // small ROUNDED SQUARE, never the circle of the status dot language (.live-dot);
  // every option keeps its text label (the colour's name).
  assert.match(source, /const swatched = \$derived\(!iconic && options\.every\(\(o\) => !!o\.swatch\)\);/u,
    'a row is swatched only when EVERY option has a swatch, as the iconic rule');
  assert.match(source, /\{#if swatched\}<span class="swatch" style:background=\{`var\(\$\{o\.swatch\}\)`\} aria-hidden="true"><\/span>\{\/if\}\{o\.label\}/u,
    'the swatch is a token reference, decorative, and the label still follows');
  const sw = style.match(/\.segmented \.swatch \{([^}]+)\}/u)?.[1] ?? '';
  assert.match(sw, /width: var\(--swatch-size\); height: var\(--swatch-size\)/u, 'a square');
  assert.match(sw, /border-radius: var\(--swatch-radius\)/u, 'rounded on the micro step');
  assert.doesNotMatch(style, /\.swatch[^{]*\{[^}]*(50%|var\(--ui-radius-pill\))/u, 'never a circle');
  assert.match(style, /\.segmented\.swatched button::before, \.segmented\.swatched button::after \{ padding-inline-start: calc\(var\(--swatch-size\) \+ var\(--swatch-gap\)\); \}/u,
    'the weight budget counts the swatch, so a cell keeps its width when the selection moves');
});
