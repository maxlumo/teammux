// One click copies one thing from a bubble (board #169; owner 2026-11-18 12:28: "chat 聊天里的一些路径，
// 或者链接之类的，要我点击可以直接 copy，方便我使用"; leader ruling 1, note 3). Pure: which element is a DOOR
// (a path or a web link: it opens, and carries the one floating copy control under a fine pointer),
// which is a CODE SPAN to copy on a click, what each copies, and where the control goes. Feed.svelte
// owns the events, the clipboard door (core/clipboard.ts) and the notice (OperationFeedback).
import { pathRef } from '../core/path-links.ts';
import { anchorOf, menuPlacementIn, POPOVER_EDGE, uiZoom, type AnchorRect } from '../ui/placement.ts';

/** What a COARSE tap on a door does: the ONE decision point the ruling keeps open for the owner
 * (T1 'open': as today, and a path is copied from the preview it opens; T2 'copy': the tap copies
 * and the notice offers Open). T1 until he answers. */
export function coarseDoorTap(): 'open' | 'copy' {
  return 'open';
}

const isWeb = (href: string) => /^(?:https?:|mailto:)/iu.test(href);

/** A door: a path link or a web link inside a bubble. An issue reference (`#1`) is a door to the
 * board but not a copy target, so it is not one here. */
export function doorOf(target: EventTarget | null): HTMLAnchorElement | null {
  const a = (target as Element | null)?.closest?.('a[href]') as HTMLAnchorElement | null;
  if (!a?.closest('.bubble')) return null;
  const href = a.getAttribute('href') ?? '';
  return pathRef(href) || isWeb(href) ? a : null;
}

/** What a door copies (rule 3): a path AS WRITTEN, its `:line` and `~` included (the href decoded
 * back to the text it was made from); a link its ADDRESS, never its label. Null: not a copy target. */
export function doorCopyText(href: string): string | null {
  const raw = href.trim();
  if (!raw) return null;
  if (isWeb(raw)) return raw;
  if (!pathRef(raw)) return null;
  try { return decodeURIComponent(raw); } catch { return raw; }
}

/** A code span to copy on a click (rule 1): inline `code` in a bubble's body, not inside a door
 * (it opens) and not inside a fenced block. Copies its text as written. */
export function codeOf(target: EventTarget | null): HTMLElement | null {
  const code = (target as Element | null)?.closest?.('code') as HTMLElement | null;
  if (!code?.closest('.bubble .m-body') || code.closest('a, pre')) return null;
  return code;
}

const meets = (a: AnchorRect, x: number, y: number, size: { w: number; h: number }) =>
  x < a.right && x + size.w > a.left && y < a.bottom && y + size.h > a.top;

/** Where the floating copy control goes (ruling 1): beside the door's LAST line, its left edge on
 * the door's right edge (no gap the pointer must cross), centred on that line; with no room beside
 * it, under that line. It never covers any line of the door, so it never takes the click that opens
 * it: null when no place clears it. Placed by the shared `menuPlacementIn` within `bounds` (the
 * feed's scrollport), in the fixed layer's coordinates. */
export function doorCopyPlace(rects: readonly AnchorRect[], size: { w: number; h: number }, bounds: AnchorRect): { x: number; y: number } | null {
  const last = rects.at(-1);
  if (!last) return null;
  const mid = (last.top + last.bottom) / 2;
  const line = { left: last.left, right: last.right, top: mid - size.h / 2, bottom: mid + size.h / 2 };
  const beside = menuPlacementIn(bounds, line, size, 0, POPOVER_EDGE, 'left', 'right');
  const under = menuPlacementIn(bounds, last, size, 0, POPOVER_EDGE, 'left', 'below');
  for (const p of beside.maxW >= size.w ? [beside, under] : [under]) {
    if (!rects.some((r) => meets(r, p.x, p.y, size))) return { x: p.x, y: p.y };
  }
  return null;
}

/** The floating control's placement (a Svelte action): `doorCopyPlace` on the door's line boxes,
 * re-run on a resize of the control, the door or the feed. Unplaceable = not `.ready` and inert,
 * as feedbackPosition does it, so the pop-layer never shows half-placed. */
export function doorCopyPosition(node: HTMLElement, initial: { door: Element | null; bounds: Element | null }) {
  let options = initial;
  let frame = 0;
  const zoom = () => uiZoom();
  function place() {
    frame = 0;
    const { door, bounds } = options;
    const z = zoom();
    const rects = door?.isConnected ? [...door.getClientRects()].map((r) => ({ left: r.left / z, right: r.right / z, top: r.top / z, bottom: r.bottom / z })) : [];
    const p = bounds?.isConnected && rects.length ? doorCopyPlace(rects, { w: node.offsetWidth, h: node.offsetHeight }, anchorOf(bounds)) : null;
    if (p) { node.style.left = `${p.x}px`; node.style.top = `${p.y}px`; }
    node.classList.toggle('ready', !!p && node.offsetWidth > 0);
    node.toggleAttribute('inert', !p);
  }
  const schedule = () => { if (!frame) frame = requestAnimationFrame(place); };
  const observer = new ResizeObserver(schedule);
  function watch() {
    observer.disconnect();
    observer.observe(node);
    if (options.door) observer.observe(options.door);
    if (options.bounds) observer.observe(options.bounds);
    place();
  }
  watch();
  return {
    update(next: { door: Element | null; bounds: Element | null }) { options = next; watch(); },
    destroy() { observer.disconnect(); if (frame) cancelAnimationFrame(frame); },
  };
}
