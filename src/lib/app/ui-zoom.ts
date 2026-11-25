export const UI_ZOOM_DEFAULT = 1;
export const UI_ZOOM_MIN = 0.6;
export const UI_ZOOM_MAX = 1.8;
export const UI_ZOOM_STEP = 0.1;

export function normalizeUiZoom(value: unknown): number {
  // Number(null) === 0 and Number('') === 0 — a fresh client with no stored
  // zoom must get the DEFAULT, not 0 clamped to UI_ZOOM_MIN (which shipped a
  // 60% boot scale to every first-run web client).
  if (value == null || value === '') return UI_ZOOM_DEFAULT;
  const parsed = Number(value);
  if (!Number.isFinite(parsed) || parsed <= 0) return UI_ZOOM_DEFAULT;
  return Math.round(Math.max(UI_ZOOM_MIN, Math.min(UI_ZOOM_MAX, parsed)) * 10) / 10;
}

export function stepUiZoom(value: unknown, direction: 1 | -1): number {
  return normalizeUiZoom(normalizeUiZoom(value) + direction * UI_ZOOM_STEP);
}

/** The narrowest layout the app is designed for (board #174; design-language.md § zoom). */
export const UI_ZOOM_MIN_LAYOUT = 320;

/** The largest zoom step that keeps the layout at least UI_ZOOM_MIN_LAYOUT wide on a screen of
 *  `realWidth` CSS px, within [100%, UI_ZOOM_MAX]: never below 100%, so the default is always
 *  offered. A width that is not a positive number (no window yet) leaves the full range. */
export function uiZoomCap(realWidth: number): number {
  if (!Number.isFinite(realWidth) || realWidth <= 0) return UI_ZOOM_MAX;
  // Tenths in integers, so 576 / 320 = 1.8 is exactly 18 and not 17.999….
  const tenths = Math.floor((realWidth * 10) / UI_ZOOM_MIN_LAYOUT + 1e-9);
  return Math.max(UI_ZOOM_DEFAULT, Math.min(UI_ZOOM_MAX, tenths / 10));
}

/** The zoom applied and shown: the stored one, clamped to the cap. The stored value is never
 *  rewritten by the cap, so a wider screen later gets it back. */
export function effectiveUiZoom(stored: unknown, cap: number): number {
  return Math.min(normalizeUiZoom(stored), cap);
}

/** The screen's own width in CSS px. CSS zoom on <html> (web, Android) leaves innerWidth as it is
 *  (measured in Chromium and WebKit, #174); the Tauri desktop's webview zoom shrinks it, so there
 *  the window's width is innerWidth times the zoom applied (inferred, not measured on a device). */
export function realViewportWidth(innerWidth: number, appliedZoom: number, webviewZoom: boolean): number {
  return webviewZoom ? Math.round(innerWidth * appliedZoom) : innerWidth;
}
