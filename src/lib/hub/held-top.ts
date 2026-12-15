// Board #301 ruling 301-12 (D1): the natural top of the ONE sticky row of the feed, read from the flow and never by
// unsticking it. Chromium reports a sticky element's offsetTop at its HELD place, so the feed used to set the row
// static, read, and restore: the write forced a whole-feed layout and the restore dirtied it again, on every call
// (measured: 125 to 126 layouts per 60 scroll frames with a held ask, 3 to 4 without one, at 100 and 150 rows).
// A sticky element keeps its space in the flow, so its natural top is where the flow puts it: below its previous
// in-flow sibling. Every term is READ from the browser (the caller's coordinate space, computed styles); nothing here is
// a written number. The feed is a column flex: margins never collapse, the row gap stands between two items.

export interface Prev { top: number; height: number; marginBottom: number }

/** The top of a flex item in a column, from the numbers the browser gave: below `prev` (its top, height and bottom
 * margin) by the container's row gap and the item's own top margin; with no previous in-flow sibling, from the content
 * box's `origin` (the caller's space) by the container's top padding and the item's own margin. */
export function naturalTop({ prev, rowGap, marginTop, origin, paddingTop }: { prev: Prev | null; rowGap: number; marginTop: number; origin: number; paddingTop: number }): number {
  return prev ? prev.top + prev.height + prev.marginBottom + rowGap + marginTop : origin + paddingTop + marginTop;
}

const px = (v: string) => parseFloat(v) || 0;
/** In the flow: rendered (an element whose display is none has no box) and not taken out of it (absolute or fixed;
 * the feed's two fixed species, the copy door and the message feedback, mount BESIDE the feed, not inside it). */
const inFlow = (el: Element) => { const cs = getComputedStyle(el); return cs.display !== 'none' && cs.position !== 'absolute' && cs.position !== 'fixed'; };

/** The sticky row's natural top in raw offsets (offsetTop, as syncAsk reads every row), `origin` the feed's content box
 * in that space. Exactly one row of the feed is sticky (the anchor), so the previous sibling read here is never itself
 * sticky. */
export function heldTop(el: HTMLElement, feed: HTMLElement, origin: number): number {
  let prev = el.previousElementSibling;
  while (prev && !(prev instanceof HTMLElement && inFlow(prev))) prev = prev.previousElementSibling;
  const p = prev as HTMLElement | null;
  const feedStyle = getComputedStyle(feed);
  return naturalTop({
    prev: p ? { top: p.offsetTop, height: p.offsetHeight, marginBottom: px(getComputedStyle(p).marginBottom) } : null,
    rowGap: px(feedStyle.rowGap), marginTop: px(getComputedStyle(el).marginTop), origin, paddingTop: px(feedStyle.paddingTop),
  });
}
