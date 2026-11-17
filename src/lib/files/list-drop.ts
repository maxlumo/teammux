// Files' drop helpers, moved unchanged out of Files.svelte (board #151 pays its growth).

/** A drag that carries files (not text or a link). */
export const dragHasFiles = (e: DragEvent): boolean => Array.from(e.dataTransfer?.types || []).includes('Files');

/** A missed drop must not NAVIGATE the tab to the file (which tears down the whole app, socket
 * included). While Files is visible in a browser, stray drags over the window are neutralized;
 * the listing's own handlers still run first in the bubble. Returns the cleanup. */
export function blockStrayDrops(win: Window): () => void {
  const block = (e: DragEvent) => { if (dragHasFiles(e)) e.preventDefault(); };
  win.addEventListener('dragover', block);
  win.addEventListener('drop', block);
  return () => {
    win.removeEventListener('dragover', block);
    win.removeEventListener('drop', block);
  };
}

/** The desktop app's half: the drop listener EXISTS only while a Files instance is visible —
 * that is the real gate against the parked page-layer twin (App's hidden layer keeps LAYOUT under
 * visibility:hidden, and bare checkVisibility() does NOT check the visibility property — its
 * visibilityProperty option defaults false — so a rect test alone, or a bare checkVisibility,
 * would still let the hidden instance double-claim a drop). This in-test visibility check stays
 * as defense in depth, with the option set and a computed-style fallback for engines without the
 * API. `pos` is the webview's drop position. */
export function listHit(el: HTMLElement | null, pos: { x: number; y: number }): boolean {
  if (!el) return false;
  const shown = el.checkVisibility
    ? el.checkVisibility({ visibilityProperty: true, checkVisibilityCSS: true })
    : getComputedStyle(el).visibility !== 'hidden';
  if (!shown) return false;
  // The webview reports PHYSICAL pixels; client rects are CSS pixels.
  const dpr = window.devicePixelRatio || 1;
  const x = pos.x / dpr, y = pos.y / dpr;
  const r = el.getBoundingClientRect();
  return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
}
