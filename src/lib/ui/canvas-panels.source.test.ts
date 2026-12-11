// Board #260 (owner 2026-12-10: "pure black的聊天页面背景还有侧边栏好像并没有纯黑呀"): measured on the
// real app, every page canvas and side panel paints ONE of the canvas family's tokens, and the pure black
// style made only --bg black, so the panels (--bg2) and the chat feed (a mix of --bg and --bg2) were not.
// The style now sets the whole family black (app.css; test:browser's pure black cases read it computed).
// This row holds the other half: each canvas or panel the measurement found paints a canvas token, never
// a literal or another token, so a panel cannot step off the family where no style block can reach it.
// WHAT IT SEES: the 21 rules of the measured table, each read at the first rule of that exact selector that
// paints a background. A later override of one of them, or a new panel, is not seen; test:browser's pure
// black cases read the Hub as computed, and a new page's canvas joins this table.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const SRC = new URL('../../', import.meta.url); // src/
const CANVAS = new Set(['--bg', '--bg2', '--bg3', '--chat-canvas', '--nav-bg', '--hub-tab-frame']);

/** The measurement's table (#260 note 2): file, the rule's selector as written, the token it paints. */
const PANELS: [file: string, selector: string, token: string][] = [
  ['lib/hub/Feed.svelte', '.feed-wrap', '--chat-canvas'],
  ['lib/hub/Hub.svelte', '.hub-root', '--bg'],
  ['lib/hub/Sidebar.svelte', '.sidebar', '--bg2'],
  ['app.css', '.with-rail:not(.side-collapsed) .side-toggle-row', '--bg2'],
  ['app.css', '.with-rail .side-toggle-row', '--bg2'],
  ['App.svelte', '.sys-sidebar', '--bg2'],
  ['App.svelte', '.rail', '--nav-bg'],
  ['App.svelte', '.tabbar', '--nav-bg'],
  ['App.svelte', '.topbar', '--nav-bg'],
  ['App.svelte', '.page-terminal', '--bg'],
  ['App.svelte', '.term-side', '--bg2'],
  ['lib/terminal/Terminal.svelte', '.input-bar', '--bg'],
  ['lib/files/FilesSplit.svelte', '.files-left', '--bg2'],
  ['lib/files/Files.svelte', '.files', '--bg'],
  ['lib/hub/Board.svelte', '.board-root', '--bg'],
  ['lib/hub/Board.svelte', '.sidebar', '--bg2'],
  ['lib/hub/AgentsPage.svelte', '.agents-root', '--bg'],
  ['lib/hub/AgentsPage.svelte', '.cat-rows', '--bg2'],
  ['lib/hub/AgentsPage.svelte', '.sidebar', '--bg2'],
  ['lib/app/Preferences.svelte', '.preferences', '--bg'],
  ['lib/app/Preferences.svelte', '.sidebar', '--bg2'],
];

/** The `background:` of the first rule whose selector is exactly `selector` (a line's own selector) and that
 * paints one (a narrow-screen override of the same selector before it may set only a border). */
function background(css: string, selector: string): string | undefined {
  const esc = selector.replace(/[.*+?^${}()|[\]\\]/gu, '\\$&');
  for (const [, rule] of css.matchAll(new RegExp(`^\\s*${esc}\\s*\\{([^}]*)\\}`, 'gmu'))) {
    const value = rule!.match(/(?:^|[;\s])background:\s*([^;]+);/u)?.[1]?.trim();
    if (value) return value;
  }
  return undefined;
}

test('every canvas and side panel paints a canvas token (#260)', async () => {
  const wrong: string[] = [];
  for (const [file, selector, token] of PANELS) {
    const value = background(await readFile(new URL(file, SRC), 'utf8'), selector);
    const read = [...(value ?? '').matchAll(/var\((--[\w-]+)\)/gu)].map((m) => m[1]!);
    const literal = /#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(|\b(white|black)\b/iu.test(value ?? '');
    if (!value || literal || !read.includes(token) || read.some((t) => !CANVAS.has(t))) wrong.push(`${file} ${selector}: ${value ?? 'no background'}`);
  }
  assert.deepEqual(wrong, [], 'each must paint the canvas token of the #260 table, and no literal');
});

test('the chat canvas is a mix of --bg and --bg2 alone, so a style that sets both black makes it black (#260)', async () => {
  const hub = await readFile(new URL('lib/hub/Hub.svelte', SRC), 'utf8');
  assert.match(hub, /--chat-canvas: color-mix\(in srgb, var\(--bg\) \d+%, var\(--bg2\)\);/u);
});

test('pure black sets the whole canvas family black (#260)', async () => {
  const css = await readFile(new URL('app.css', SRC), 'utf8');
  const block = css.match(/^html\[data-theme="dark"\]\[data-style="black"\][^{]*\{([^}]*)\}/mu)?.[1] ?? '';
  for (const n of ['--bg', '--bg2', '--bg3', '--hub-tab-frame', '--nav-bg']) {
    assert.equal(block.match(new RegExp(`${n}: ([^;]+);`, 'u'))?.[1], '#000000', `${n} under pure black`);
  }
});
