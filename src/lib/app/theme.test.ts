// Board #176: the theme choice (mode, a dark and a light style, an accent) is read, validated and
// applied by ONE module. Expected values are the ruling's literals (leader, #176 note 5), not computed.
import test from 'node:test';
import assert from 'node:assert/strict';
import { applyTheme, readThemeChoice, resolveTheme, saveThemeChoice } from './theme.ts';

function store(init: Record<string, string> = {}) {
  const m = new Map(Object.entries(init));
  return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => { m.set(k, v); }, m };
}

test('nothing stored is the brand default: Auto, brand styles, cyan', () => {
  assert.deepEqual(readThemeChoice(store()), { mode: 'system', dark: 'brand', light: 'brand', accent: 'cyan' });
});

test('a stored tmux_theme is read unchanged, and an unknown value of any key is the default', () => {
  for (const v of ['system', 'light', 'dark']) assert.equal(readThemeChoice(store({ tmux_theme: v })).mode, v);
  assert.deepEqual(readThemeChoice(store({ tmux_theme: 'sepia', tmux_theme_dark: 'paper', tmux_theme_light: 'black', tmux_accent: 'green' })),
    { mode: 'system', dark: 'brand', light: 'brand', accent: 'cyan' });
  assert.deepEqual(readThemeChoice(store({ tmux_theme: 'dark', tmux_theme_dark: 'black', tmux_theme_light: 'paper', tmux_accent: 'magenta' })),
    { mode: 'dark', dark: 'black', light: 'paper', accent: 'magenta' });
});

test('the new keys round-trip through storage', () => {
  const s = store();
  saveThemeChoice(s, { mode: 'light', dark: 'black', light: 'paper', accent: 'violet' });
  assert.equal(s.getItem('tmux_theme'), 'light');
  assert.equal(s.getItem('tmux_theme_dark'), 'black');
  assert.equal(s.getItem('tmux_theme_light'), 'paper');
  assert.equal(s.getItem('tmux_accent'), 'violet');
  assert.deepEqual(readThemeChoice(s), { mode: 'light', dark: 'black', light: 'paper', accent: 'violet' });
});

test('Auto takes the chosen style of the mode the system is in', () => {
  const c = { mode: 'system', dark: 'black', light: 'paper', accent: 'blue' } as const;
  assert.deepEqual(resolveTheme(c, true), { theme: 'dark', style: 'black', accent: 'blue' });
  assert.deepEqual(resolveTheme(c, false), { theme: 'light', style: 'paper', accent: 'blue' });
  assert.deepEqual(resolveTheme({ ...c, mode: 'dark' }, false), { theme: 'dark', style: 'black', accent: 'blue' });
});

function fakeDoc(bg: string) {
  const attrs = new Map<string, string>();
  const meta = { content: '#0a0a0f', setAttribute(_: string, v: string) { this.content = v; } };
  const el = {
    setAttribute: (k: string, v: string) => { attrs.set(k, v); },
    removeAttribute: (k: string) => { attrs.delete(k); },
  };
  return { attrs, meta, doc: { documentElement: el, querySelector: () => meta }, css: () => ({ getPropertyValue: () => ` ${bg}` }) };
}

test('the default sets data-theme only: no data-style, no data-accent', () => {
  const f = fakeDoc('#f5f5f7');
  f.attrs.set('data-style', 'paper'); f.attrs.set('data-accent', 'pink');
  applyTheme(f.doc as never, { theme: 'light', style: 'brand', accent: 'cyan' }, f.css as never);
  assert.deepEqual(Object.fromEntries(f.attrs), { 'data-theme': 'light' });
});

test('a non-default choice sets its attributes, and theme-color is the computed --bg', () => {
  const f = fakeDoc('#000000');
  applyTheme(f.doc as never, { theme: 'dark', style: 'black', accent: 'violet' }, f.css as never);
  assert.deepEqual(Object.fromEntries(f.attrs), { 'data-theme': 'dark', 'data-style': 'black', 'data-accent': 'violet' });
  assert.equal(f.meta.content, '#000000');
});
