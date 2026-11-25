// Board #176: the terminal follows the theme choice through the CSS tokens. Expected values are
// today's literal xterm themes (Terminal.svelte on e5f6b42d), so the default is deep-equal (R7).
import test from 'node:test';
import assert from 'node:assert/strict';
import { terminalTheme } from './terminal-theme.ts';

const mainDark = {
  background: '#0a0a0f', foreground: '#c9d1d9', cursor: '#00d4ff',
  selectionBackground: 'rgba(0, 212, 255, 0.18)',
  scrollbarSliderBackground: 'rgba(201, 209, 217, 0.12)',
  scrollbarSliderHoverBackground: 'rgba(201, 209, 217, 0.28)',
  scrollbarSliderActiveBackground: 'rgba(201, 209, 217, 0.40)',
  black: '#0a0a0f', brightBlack: '#484848',
  red: '#ff5050', brightRed: '#ff6b6b',
  green: '#4ade80', brightGreen: '#6ee7a0',
  yellow: '#fbbf24', brightYellow: '#fcd34d',
  blue: '#00d4ff', brightBlue: '#38bdf8',
  magenta: '#c084fc', brightMagenta: '#d8b4fe',
  cyan: '#22d3ee', brightCyan: '#67e8f9',
  white: '#c9d1d9', brightWhite: '#f1f5f9',
};
const mainLight = {
  background: '#f5f5f7', foreground: '#1a1a2e', cursor: '#0088cc',
  selectionBackground: 'rgba(0, 136, 204, 0.18)',
  scrollbarSliderBackground: 'rgba(26, 26, 46, 0.12)',
  scrollbarSliderHoverBackground: 'rgba(26, 26, 46, 0.26)',
  scrollbarSliderActiveBackground: 'rgba(26, 26, 46, 0.38)',
  black: '#f5f5f7', brightBlack: '#9ca3af',
  red: '#dc2626', brightRed: '#ef4444',
  green: '#16a34a', brightGreen: '#22c55e',
  yellow: '#ca8a04', brightYellow: '#eab308',
  blue: '#0088cc', brightBlue: '#2563eb',
  magenta: '#9333ea', brightMagenta: '#a855f7',
  cyan: '#0891b2', brightCyan: '#06b6d4',
  white: '#1a1a2e', brightWhite: '#0f0f1a',
};

test('the default tokens give exactly the terminal themes of e5f6b42d', () => {
  assert.deepEqual(terminalTheme('dark', '#0a0a0f', '#00d4ff'), mainDark);
  assert.deepEqual(terminalTheme('light', '#f5f5f7', '#0088cc'), mainLight);
});

test('pure black and an accent move background, black, cursor, selection and blue only', () => {
  assert.deepEqual(terminalTheme('dark', '#000000', '#e040fb'), {
    ...mainDark, background: '#000000', black: '#000000', cursor: '#e040fb', blue: '#e040fb',
    selectionBackground: 'rgba(224, 64, 251, 0.18)',
  });
});

test('a token that is not an opaque hex falls back to the brand value of the mode', () => {
  assert.deepEqual(terminalTheme('light', '', 'color-mix(in srgb, red, blue)'), mainLight);
});
