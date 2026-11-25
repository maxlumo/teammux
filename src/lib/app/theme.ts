// The theme choice (board #176): the mode (Auto / Light / Dark, `tmux_theme` as before), the style
// of each mode and the accent. ONE module reads, validates and applies it; App.svelte only calls it.
// A default choice sets no attribute, so today's two token blocks in app.css apply untouched
// (design-language.md § Colour, "The theme choice").

export type ThemeMode = 'system' | 'light' | 'dark';
export type DarkStyle = 'brand' | 'black';
export type LightStyle = 'brand' | 'paper';
export type Accent = 'cyan' | 'blue' | 'violet' | 'magenta';
export type ThemeChoice = { mode: ThemeMode; dark: DarkStyle; light: LightStyle; accent: Accent };
export type ResolvedTheme = { theme: 'dark' | 'light'; style: DarkStyle | LightStyle; accent: Accent };

export const THEME_MODES: readonly ThemeMode[] = ['system', 'light', 'dark'];
export const DARK_STYLES: readonly DarkStyle[] = ['brand', 'black'];
export const LIGHT_STYLES: readonly LightStyle[] = ['brand', 'paper'];
/** The brand cyan first: it is the default and the owner's brand colour (2026-08-21). */
export const ACCENTS: readonly Accent[] = ['cyan', 'blue', 'violet', 'magenta'];

/** Nothing chosen: Auto, the brand style of each mode, the brand accent. */
export const DEFAULT_THEME_CHOICE: ThemeChoice = { mode: 'system', dark: 'brand', light: 'brand', accent: 'cyan' };

const KEYS = { mode: 'tmux_theme', dark: 'tmux_theme_dark', light: 'tmux_theme_light', accent: 'tmux_accent' } as const;

type Storage = { getItem(key: string): string | null; setItem(key: string, value: string): void };

function pick<T extends string>(value: string | null, allowed: readonly T[]): T {
  return (allowed as readonly string[]).includes(value ?? '') ? (value as T) : allowed[0]!;
}

export function readThemeChoice(storage: Storage): ThemeChoice {
  return {
    mode: pick(storage.getItem(KEYS.mode), THEME_MODES),
    dark: pick(storage.getItem(KEYS.dark), DARK_STYLES),
    light: pick(storage.getItem(KEYS.light), LIGHT_STYLES),
    accent: pick(storage.getItem(KEYS.accent), ACCENTS),
  };
}

export function saveThemeChoice(storage: Storage, choice: ThemeChoice): void {
  storage.setItem(KEYS.mode, choice.mode);
  storage.setItem(KEYS.dark, choice.dark);
  storage.setItem(KEYS.light, choice.light);
  storage.setItem(KEYS.accent, choice.accent);
}

/** Auto follows the system between the chosen dark style and the chosen light style. */
export function resolveTheme(choice: ThemeChoice, systemDark: boolean): ResolvedTheme {
  const dark = choice.mode === 'dark' || (choice.mode === 'system' && systemDark);
  return { theme: dark ? 'dark' : 'light', style: dark ? choice.dark : choice.light, accent: choice.accent };
}

type Doc = {
  documentElement: { setAttribute(k: string, v: string): void; removeAttribute(k: string): void };
  querySelector(sel: string): { setAttribute(k: string, v: string): void } | null;
};

/** Sets `data-theme`, and `data-style`/`data-accent` only for a non-default choice; then the browser
 *  bar (`theme-color`) takes the computed `--bg`, in every style (leader, #176 ruling R4). */
export function applyTheme(doc: Doc, t: ResolvedTheme, css: (el: unknown) => { getPropertyValue(n: string): string }): void {
  const html = doc.documentElement;
  html.setAttribute('data-theme', t.theme);
  if (t.style === 'brand') html.removeAttribute('data-style'); else html.setAttribute('data-style', t.style);
  if (t.accent === 'cyan') html.removeAttribute('data-accent'); else html.setAttribute('data-accent', t.accent);
  const bg = css(html).getPropertyValue('--bg').trim();
  if (bg) doc.querySelector('meta[name="theme-color"]')?.setAttribute('content', bg);
}
