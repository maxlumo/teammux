// A long press is the touch equivalent of a right-click.
//
// Owner ask, 2026-08-20: "还有很多地方增加右键点击操作，和手机长按". Desktop gets
// `oncontextmenu`, which the platform already provides; a phone has no such event,
// so a hold has to be measured. This is the one place that measures it.
//
// Touch ONLY. A mouse already has a right button, and treating a held left button
// as a long press would fire a menu in the middle of a text selection.

/** How long a stationary finger becomes a press. Android's own long-press is
 * ~500ms; matching it makes ours feel native rather than sluggish or trigger-happy. */
import { anchorOf, type AnchorRect } from './placement.ts';

export const HOLD_MS = 500;
/** Movement that means "this is a scroll, not a press". The same 10px the app's
 * other gesture code uses as its slop, and it is the whole reason a list can still
 * be flicked while its rows are long-pressable. */
export const SLOP_PX = 10;

/** What a completed hold hands its menu: the ELEMENT held — its rect, read
 * for the dropdown (left-aligned) and kept clear of the menu — plus the
 * finger's point for the few SURFACE callers (a directory background) that
 * have no element to align to. A right-click opens at the pointer, the OS
 * convention; a hold opens at the thing held (owner, 2026-09-13: "手机上展开
 * 选项卡不是以点击焦点展开选项卡，是以元素的左对齐展开，手机长按之类的也类似，和鼠标
 * 操作不一样"; board #196). One place decides this for every long-press menu. */
export interface PressAnchor {
  x: number; y: number;
  anchor: AnchorRect; align: 'left'; trigger: HTMLElement; keepTriggerClear: true;
}

export interface LongPressOptions {
  /** Nested surfaces may leave a child's gesture to that child without stopping propagation. */
  accept?: (target: EventTarget | null) => boolean;
  /** Fired once the hold completes, with the element anchor (see PressAnchor). */
  onlongpress?: (at: PressAnchor) => void;
  ms?: number;
}

/** Every hold whose finger is down and whose timer has not fired yet (board #125 S1). */
const pending = new Set<() => void>();
/** Retire every pending hold: the app changed what the person is looking at in a way no row can
 * see (a server switch, `hoverCard.reset`). A hold that fires later would open a menu about a
 * row from before the change. */
export function retireHolds() { for (const clear of [...pending]) clear(); }

/** Is the row still what the person is looking at? Connected, not in an inert tree (a held
 * server's), and rendered: App hides a page by `visibility: hidden`, which a bare
 * `checkVisibility()` does not check (list-drop.ts's reading, the engine without the API too).
 * Asked when a hold fires, and (board #125 round 2) while a card it opened is shown. */
export function rendered(node: HTMLElement): boolean {
  if (!node.isConnected || node.closest('[inert]')) return false;
  return node.checkVisibility
    ? node.checkVisibility({ visibilityProperty: true, checkVisibilityCSS: true })
    : getComputedStyle(node).visibility !== 'hidden';
}

/**
 * Svelte action: `<div use:longpress={{ onlongpress: (p) => open(p) }}>`.
 *
 * Three things it has to get right, each of which is a way to make a list feel
 * broken:
 *  - a SCROLL is not a press (cancel past the slop, and on a second finger);
 *  - the press must not also be a TAP: the release of a hold that fired is cancelled, so the
 *    browser sends no compatibility mouse events (whose mousedown moved focus back to the row,
 *    off the menu, so Escape and the arrow keys stopped answering: board #125 F1, measured on
 *    main in Chromium 148), and the click that follows an uncancellable release is swallowed
 *    once, or a row would both open its menu and activate itself;
 *  - a hold is retired when its row stops being what the person sees before it fires (hidden,
 *    inert, removed, or `retireHolds`): a menu must not open on the page the person went to;
 *  - the browser's own long-press behaviours (text selection, the link callout)
 *    are suppressed for the element while the finger is down, not globally: the
 *    page stays selectable, this row does not fight the menu it just opened.
 */
export function longpress(node: HTMLElement, options: LongPressOptions = {}) {
  let opts = options;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let start: { x: number; y: number } | null = null;
  let fired = false;

  const clear = () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    start = null;
    pending.delete(clear);
  };

  const onTouchStart = (e: TouchEvent) => {
    fired = false;
    if (e.touches.length !== 1 || opts.accept?.(e.target) === false) {
      clear();
      return;
    }
    const t = e.touches[0]!;
    start = { x: t.clientX, y: t.clientY };
    pending.add(clear);
    timer = setTimeout(() => {
      timer = null;
      pending.delete(clear);
      if (!start || !rendered(node)) { start = null; return; }
      fired = true;
      opts.onlongpress?.({ ...start, anchor: anchorOf(node), align: 'left', trigger: node, keepTriggerClear: true });
    }, opts.ms ?? HOLD_MS);
  };

  const onTouchMove = (e: TouchEvent) => {
    if (!start || e.touches.length !== 1) {
      clear();
      return;
    }
    const t = e.touches[0]!;
    if (Math.abs(t.clientX - start.x) > SLOP_PX || Math.abs(t.clientY - start.y) > SLOP_PX) clear();
  };

  const onTouchCancel = () => clear();
  const onTouchEnd = (e: TouchEvent) => {
    clear();
    if (fired && e.cancelable) {
      e.preventDefault();
      fired = false;
    }
  };

  // The tap that would otherwise follow the press. Capture phase so it never
  // reaches the row's own handler.
  const onClick = (e: MouseEvent) => {
    if (!fired) return;
    fired = false;
    e.preventDefault();
    e.stopPropagation();
  };

  node.addEventListener('touchstart', onTouchStart, { passive: true });
  node.addEventListener('touchmove', onTouchMove, { passive: true });
  node.addEventListener('touchend', onTouchEnd);
  node.addEventListener('touchcancel', onTouchCancel);
  node.addEventListener('click', onClick, true);

  return {
    update(next: LongPressOptions) {
      opts = next ?? {};
    },
    destroy() {
      clear();
      node.removeEventListener('touchstart', onTouchStart);
      node.removeEventListener('touchmove', onTouchMove);
      node.removeEventListener('touchend', onTouchEnd);
      node.removeEventListener('touchcancel', onTouchCancel);
      node.removeEventListener('click', onClick, true);
    },
  };
}

/**
 * Did this hold travel far enough to be a scroll? Pure, so the slop rule is
 * testable without a browser — it is the difference between "a list you can
 * flick" and "a list that pops a menu when you try".
 */
export function isScroll(
  from: { x: number; y: number },
  to: { x: number; y: number },
  slop = SLOP_PX,
): boolean {
  return Math.abs(to.x - from.x) > slop || Math.abs(to.y - from.y) > slop;
}
