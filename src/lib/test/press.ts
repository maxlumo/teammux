// Board #125: a finger's long-press on a mounted row, for the per-caller rows of the touch card
// (validator's F3 at 337d0a5f). The mechanism's own cases (a release that keeps focus in the
// popup, a pending hold retired by its doors) are proven once on ui/longpress and in Chromium;
// these helpers only drive a host's real row to its popup.
import { HOLD_MS } from '../ui/longpress.ts';

type Win = any;
interface Mounted { window: Win; document: Document; flush(): Promise<void>; advance(ms: number): Promise<void> }

/** A coarse pointer (a phone): `matchMedia('(any-pointer: coarse)')` answers true. Call from a
 * mount's `setup`, before anything reads the query; `also` runs the host's own setup. */
export function coarse(also?: (w: Win) => void) {
  return (w: Win) => {
    w.matchMedia = (media: string) => Object.assign(new w.EventTarget(), {
      media, matches: /coarse/u.test(media), onchange: null, addListener() {}, removeListener() {},
    });
    w.Element.prototype.getAnimations ??= () => [];
    also?.(w);
  };
}

function touch(app: Mounted, el: Element, type: string, cancelable: boolean) {
  const e = new app.window.Event(type, { bubbles: true, cancelable });
  Object.defineProperty(e, 'touches', { value: type === 'touchend' ? [] : [{ clientX: 20, clientY: 30 }] });
  el.dispatchEvent(e);
  return e as Event;
}

/** Hold `el` past HOLD_MS, then lift the finger with a release the browser will NOT let us cancel
 * and the click that then follows, on `tap` (the control under the finger inside a held row): the
 * worst case for the row's own tap. Returns the popup. */
export async function holdAndRelease(app: Mounted, el: Element, tap: Element = el): Promise<HTMLElement | null> {
  touch(app, el, 'touchstart', true);
  await app.advance(HOLD_MS + 50);
  for (let i = 0; i < 4; i++) await app.flush();
  touch(app, el, 'touchend', false);
  (tap as HTMLElement).click();
  await app.flush();
  return app.document.querySelector<HTMLElement>('.ctx');
}

/** An element's text, one space between its leaf elements (a label and its value). */
const leaves = (el: Element | null) => [...(el?.querySelectorAll('*') ?? [])]
  .filter((e) => !e.children.length).map((e) => e.textContent?.trim()).filter(Boolean).join(' ');

/** The popup's facts, flattened: its heading and the InfoRows of its info head. */
export function popupText(menu: HTMLElement | null) {
  return {
    who: menu?.querySelector('.ctx-who')?.textContent?.trim() ?? '',
    info: leaves(menu?.querySelector('.ctx-info') ?? null),
    solo: !!menu?.querySelector('.ctx-info.solo'),
    items: menu?.querySelectorAll('.menu-item').length ?? 0,
    role: menu?.getAttribute('role') ?? null,
    /** Board #125 round 2 (R2): the popup's accessible name. */
    name: menu?.getAttribute('aria-label') ?? null,
  };
}
