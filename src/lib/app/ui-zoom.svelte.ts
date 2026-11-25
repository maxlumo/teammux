// The UI zoom's state and its ONE apply path (board #174; moved out of App.svelte with no change to
// how a zoom is applied). The STORED zoom is the person's; the zoom APPLIED and shown is it clamped
// to the screen's cap, so the layout never gets narrower than 320 px, and a wider screen (a resize, a
// fold, a rotation) gets the stored one back. Create it once, in App's initialisation.
import { untrack } from 'svelte';
import { effectiveUiZoom, normalizeUiZoom, realViewportWidth, uiZoomCap, UI_ZOOM_DEFAULT } from './ui-zoom.ts';

type Webview = { setZoom(scale: number): Promise<void> };

export function createUiZoom(desktop: boolean) {
  let stored = $state(normalizeUiZoom(localStorage.getItem('tmux_ui_zoom')));
  let applied = 1; // what the root or the webview carries now (web: nothing until the first apply)
  // What was last ASKED of the root or the webview, set synchronously: the effect's guard, so one
  // gesture is one native call and the storage-only failure reset is no call (#174 round 2).
  let requested = 1;
  let width = $state(realViewportWidth(window.innerWidth, 1, false));
  const max = $derived(uiZoomCap(width));
  const value = $derived(effectiveUiZoom(stored, max));
  let applyVersion = 0;
  let applyQueue = Promise.resolve();
  const currentWebview: Promise<Webview> | null = desktop
    ? import('@tauri-apps/api/webview').then(({ getCurrentWebview }) => getCurrentWebview())
    : null;

  /** THE one writer of tmux_ui_zoom: the stepper, Cmd/Ctrl + - 0 and the desktop's failure reset.
   * A request above the screen's cap (Cmd/Ctrl + at the cap) changes and stores nothing. The
   * failure reset stores WITHOUT applying: applying would ask the refusing webview again, forever
   * (#174 round 1, validator's HOLD; main reset once too). */
  async function set(request: number, { apply: applyIt = true } = {}): Promise<void> {
    if (normalizeUiZoom(request) > max) return;
    stored = normalizeUiZoom(request);
    localStorage.setItem('tmux_ui_zoom', String(stored));
    if (applyIt) await apply(value);
    else requested = value;
  }

  async function apply(next: number): Promise<void> {
    requested = next;
    if (!desktop) {
      applied = next;
      // Web / Android: CSS zoom on the root scales the whole interface.
      // Two compensations keep the geometry honest:
      // - --ui-zoom lets the full-height containers divide their pixel
      //   --app-height back down (the writers keep writing raw innerHeight);
      // - the terminal host counter-zooms to 1.0 so xterm's cell metrics
      //   stay in physical pixels — terminal text size is its OWN setting,
      //   and mixing scaled cell rects with unscaled clientHeight would
      //   mis-fit cols×rows.
      document.documentElement.style.zoom = String(next);
      document.documentElement.style.setProperty('--ui-zoom', String(next));
      requestAnimationFrame(() => {
        window.dispatchEvent(new CustomEvent('app-zoom-change', { detail: { scale: next } }));
      });
      return;
    }
    const version = ++applyVersion;
    applyQueue = applyQueue.then(async () => {
      try {
        const webview = await currentWebview!;
        await webview.setZoom(next);
        applied = next; // only once the webview carries it: measure() reads it as the zoom applied
        if (version !== applyVersion) return;
        requestAnimationFrame(() => requestAnimationFrame(() => {
          document.documentElement.style.setProperty('--app-height', window.innerHeight + 'px');
          window.dispatchEvent(new CustomEvent('app-zoom-change', { detail: { scale: next } }));
        }));
      } catch {
        if (version === applyVersion) void set(UI_ZOOM_DEFAULT, { apply: false });
      }
    });
    await applyQueue;
  }

  // Boot, and every change of the cap: apply the clamped zoom when it differs from what is applied;
  // the desktop always applies once (its webview may carry another zoom). Nothing is stored here.
  // The first apply runs at this effect's first flush (after mount, before paint), where App used to
  // call it synchronously during its initialisation (#174 review P2-a).
  let booted = false;
  $effect(() => {
    const z = value;
    untrack(() => { if (z !== requested || (desktop && !booted)) void apply(z); booted = true; });
  });

  return {
    get value() { return value; },
    get max() { return max; },
    set,
    /** Re-read the screen's width (App's resize handler): innerWidth on web and Android, the window's
     *  width (innerWidth x the zoom applied) on the desktop, whose webview zoom shrinks innerWidth. */
    measure() { width = realViewportWidth(window.innerWidth, applied, desktop); },
  };
}
