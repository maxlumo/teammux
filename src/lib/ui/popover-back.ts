// The phone's Back closes the popover on top (board #157). The app owns Back on Android and in
// the phone layout (app-shell.md); a menu, a dropdown or #125's info popup is a layer the person
// sees, so one Back closes it and nothing else. Before this, each CALLER had to put its own
// menu into its page's Back chain: Files and Hub did, every other ContextMenu and every Select
// did not, and Back peeled the page under an open popover (measured on main e5f6b42d).
//
// So the registration lives in the popover components themselves (ui/ContextMenu, ui/Select),
// once each, inside the dismiss effect that already closes them on Escape or an outside tap; no
// caller registers anything. App's popstate router asks `closeTopPopover` right after #111's
// own-back check and before every dialog and page chain.
//
// "Top" is read from the DOM, never from a flag: the newest open popover that is still rendered
// and is not under a modal (no active modal, or the active modal contains it — modal.ts, the same
// test the popovers use for their keys). A Dialog opened over a popover answers first; a Select
// inside a Dialog closes before it. An entry whose element is no longer rendered (its page went
// away without closing it) is skipped and dropped, never closed: closing it would spend a Back on
// something the person cannot see.
import { activeModal } from './modal.ts';
import { rendered } from './longpress.ts';

interface Entry { el: HTMLElement; close: () => void }
const open: Entry[] = [];

/** Registers an open popover; the returned disposer removes this registration only. */
export function openPopover(el: HTMLElement, close: () => void): () => void {
  const entry = { el, close };
  open.push(entry);
  return () => {
    const i = open.indexOf(entry);
    if (i >= 0) open.splice(i, 1);
  };
}

/** Closes the popover on top and returns true, or returns false when none is (the page answers). */
export function closeTopPopover(document: Document): boolean {
  const modal = activeModal(document);
  for (let i = open.length - 1; i >= 0; i--) {
    const entry = open[i]!;
    if (!rendered(entry.el)) { open.splice(i, 1); continue; }
    if (modal && !modal.contains(entry.el)) return false;
    entry.close();
    return true;
  }
  return false;
}
