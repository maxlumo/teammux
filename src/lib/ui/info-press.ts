// Board #125 (owner's approval 2026-11-17 08:54; leader notes 2 and 4): a finger has no hover, so
// on a row whose tap already acts the detail its hover card shows is reached by a LONG-PRESS.
// A row with a menu passes `touchInfo(get)` to that menu (ContextMenu's info head, as Roster
// does since #223); a row WITHOUT a menu gets one through `infoPress`, the only way it does: the
// one ContextMenu HoverCard mounts, showing the card's content alone. A fine pointer gets
// nothing here: its dwell or focus already opens the card.
import { hoverCard, type HoverInfo } from './hover.svelte.ts';
import { longpress } from './longpress.ts';

type Getter = () => HoverInfo | null | undefined;

/** The card's content for a menu opened by a finger, else null (a pointer's menu has its card).
 * Asked live of the media query, Roster's rule since #223: a coarse pointer is present. */
const coarse = () => typeof matchMedia === 'function' && matchMedia('(any-pointer: coarse)').matches;
export const touchInfo = (get: Getter): HoverInfo | null => (coarse() ? get() ?? null : null);

/** `use:infoPress={() => info}`: a long-press (touch only, ui/longpress) opens the card as a menu. */
export function infoPress(node: HTMLElement, get: Getter) {
  let read = get;
  const press = longpress(node, { onlongpress: (at) => { const info = touchInfo(read); if (info) hoverCard.openCardAlone(at, info, node); } });
  return {
    update(next: Getter) { read = next; },
    // Round 2 (reviewer R3): the card this row opened goes with the row; another row's stays.
    destroy() { press.destroy?.(); hoverCard.closeFrom(node); },
  };
}
