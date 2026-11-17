/**
 * The hover card's ONE state (motion.md §2, board #86: "悬浮到 agent 卡片上，
 * 悬浮到侧边栏上的不同选项上等等，都动态给我展示一些信息"). A single fixed
 * card (`ui/HoverCard.svelte`, mounted once in App) shows whatever the
 * `hoverInfo` action last asked for; there is never a second tooltip
 * species, and a native `title` is removed wherever the card takes over.
 */
import type { AnchorRect } from './placement.ts';
import { retireHolds } from './longpress.ts';

export interface HoverLine { label: string; value: string; tone?: 'ok' | 'warn' | 'danger' | 'accent' }
export interface HoverInfo {
  /** First line, the thing's name. */
  title?: string;
  /** One-line description under the title. */
  text?: string;
  /** label → value rows (state, model, path…). */
  lines?: HoverLine[];
  /** A quiet last line: a hint, a shortcut, an age. */
  note?: string;
}

interface Shown { anchor: AnchorRect; info: HoverInfo; align: 'left' | 'right'; live?: () => HoverInfo | null | undefined }

let shown = $state<Shown | null>(null);
/** Board #125: the card a FINGER asked for by a long-press on a row with no menu of its own
 * (ui/info-press.ts), shown as the one ContextMenu's info head and nothing else. */
let pressed = $state<{ at: { x: number; y: number }; info: HoverInfo; source: HTMLElement | null; name: string } | null>(null);

/** The accessible name of the element that opened a card (board #125 round 2, reviewer R2): its
 * own label, else its title, else its text. Not a full name computation: the opener's. */
function nameOf(el: HTMLElement | null): string {
  if (!el) return '';
  return (el.getAttribute('aria-label') || el.getAttribute('title') || el.textContent || '').replace(/\s+/gu, ' ').trim();
}
/** When the last card hid — a hop between two neighbours reopens without the delay. */
let hiddenAt = 0;

export const hoverCard = {
  /** The card on screen. `info` is re-read through `live` (the action's
   * getter), so a card that is OPEN follows the state it describes (board
   * #323: the local server going from starting to embedded or failed). */
  get current(): Shown | null {
    if (!shown?.live) return shown;
    return { ...shown, info: shown.live() ?? shown.info };
  },
  show(anchor: AnchorRect, info: HoverInfo, align: 'left' | 'right' = 'left', live?: () => HoverInfo | null | undefined) {
    shown = { anchor, info, align, live };
  },
  hide() {
    if (shown) hiddenAt = Date.now();
    shown = null;
  },
  /** Whether the card on screen is the one this getter opened: the card closes itself (a key, a scroll,
   * a resize) without telling its opener, so a tap toggle asks here (board #124 note 26). */
  isShowing(live: (() => HoverInfo | null | undefined) | undefined): boolean { return !!live && shown?.live === live; },
  /** Board #125: the card a long-press opened (HoverCard mounts its one ContextMenu). Its door has
   * a name used nowhere else, so ui/info-press.source.test.ts can hold infoPress the only caller. */
  get pressed() { return pressed; },
  // Round 2 (reviewer R2, R3): the popup is named by its SUBJECT, the card's title or else its
  // source's accessible name (no new visible text), and it is OWNED by that source: it closes
  // when the source ends (`closeFrom`) or is no longer rendered (HoverCard watches), and an older
  // source's end never closes a newer popup.
  openCardAlone(at: { x: number; y: number }, info: HoverInfo, source: HTMLElement | null = null) { shown = null; pressed = { at, info, source, name: info.title || nameOf(source) }; },
  unpress() { pressed = null; },
  closeFrom(source: HTMLElement) { if (pressed?.source === source) pressed = null; },
  /** Everything a server switch must not carry over: the hover card, a pressed card, and every
   * hold still pending (board #125 S1: it would open with the old server's facts). */
  reset() { this.hide(); pressed = null; retireHolds(); },
  /** True right after a hide: the pointer is wandering between targets. */
  get warm(): boolean { return Date.now() - hiddenAt < 400; },
};
