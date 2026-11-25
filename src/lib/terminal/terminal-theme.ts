// The terminal's xterm theme (board #176). The ANSI tables are the terminal's own and do not follow
// the theme choice; the background (and ANSI black, which is the background) takes --bg, and the
// cursor, selection and ANSI blue take --accent, read from the page's tokens by Terminal.svelte.
// With the default tokens the result is deep-equal to the pre-#176 literals (terminal-theme.test.ts).

export type XtermTheme = Record<string, string> & { background: string; foreground: string };

const DARK: XtermTheme = {
  background: '#0a0a0f', foreground: '#c9d1d9', cursor: '#00d4ff',
  selectionBackground: 'rgba(0, 212, 255, 0.18)',
  // Overlay scrollbar slider — kept very translucent so it barely occludes
  // terminal content at rest, lifting slightly on hover/drag.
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
const LIGHT: XtermTheme = {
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

const HEX = /^#[0-9a-f]{6}$/iu;

/** `bg` and `accent` are the computed `--bg` and `--accent` (opaque hex in every theme block);
 *  anything else keeps the mode's brand value, so a missing token never blanks the terminal. */
export function terminalTheme(mode: 'dark' | 'light', bg: string, accent: string): XtermTheme {
  const base = mode === 'light' ? LIGHT : DARK;
  const b = HEX.test(bg.trim()) ? bg.trim().toLowerCase() : base.background;
  const a: string = HEX.test(accent.trim()) ? accent.trim().toLowerCase() : base.cursor!;
  const [r, g, bl] = [1, 3, 5].map((i) => parseInt(a.slice(i, i + 2), 16));
  return { ...base, background: b, black: b, cursor: a, blue: a, selectionBackground: `rgba(${r}, ${g}, ${bl}, 0.18)` };
}
