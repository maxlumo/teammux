import test from 'node:test';
import assert from 'node:assert/strict';
import { effectiveUiZoom, normalizeUiZoom, realViewportWidth, stepUiZoom, uiZoomCap, UI_ZOOM_DEFAULT } from './ui-zoom.ts';

test('normalizes persisted UI zoom to supported tenths', () => {
  assert.equal(normalizeUiZoom('1.24'), 1.2);
  assert.equal(normalizeUiZoom('bad'), UI_ZOOM_DEFAULT);
  assert.equal(normalizeUiZoom(0.1), 0.6);
  assert.equal(normalizeUiZoom(3), 1.8);
});

test('steps UI zoom without floating point drift', () => {
  assert.equal(stepUiZoom(1, 1), 1.1);
  assert.equal(stepUiZoom(1.1, -1), 1);
  assert.equal(stepUiZoom(1.8, 1), 1.8);
});

test('a fresh client (null/empty storage) boots at 100%, never the clamp floor', () => {
  // Number(null) === 0 → clamped to 0.6 → every first-run web client booted
  // at 60% (owner report). null/'' /0 must all mean "no preference".
  assert.equal(normalizeUiZoom(null), UI_ZOOM_DEFAULT);
  assert.equal(normalizeUiZoom(''), UI_ZOOM_DEFAULT);
  assert.equal(normalizeUiZoom(0), UI_ZOOM_DEFAULT);
  assert.equal(normalizeUiZoom('0'), UI_ZOOM_DEFAULT);
});

// Board #174: the largest zoom offered keeps the layout at least 320 px wide (leader's ruling 1:
// the acceptance's four rows plus the two boundaries; 576 / 1.8 = 320, so 575 is one step down).
test('the cap is the largest step that keeps the layout at least 320 px wide, within 100%..180%', () => {
  for (const [width, cap] of [[319, 1], [320, 1], [390, 1.2], [575, 1.7], [576, 1.8], [717, 1.8], [776, 1.8]] as const) {
    assert.equal(uiZoomCap(width), cap, `${width} px`);
  }
});

test('a cap never takes 100% away, and a width that is not a number leaves the full range', () => {
  assert.equal(uiZoomCap(200), UI_ZOOM_DEFAULT);
  assert.equal(uiZoomCap(Number.NaN), 1.8);
  assert.equal(uiZoomCap(0), 1.8);
});

test('the zoom applied is the stored one, clamped to the cap, never rewritten', () => {
  assert.equal(effectiveUiZoom(1.8, 1.2), 1.2);
  assert.equal(effectiveUiZoom(1.1, 1.2), 1.1);
  assert.equal(effectiveUiZoom(0.6, 1), 0.6);
  assert.equal(effectiveUiZoom('1.8', 1.8), 1.8);
});

test('the real width: innerWidth on web and Android, innerWidth x the applied zoom on the Tauri desktop (#174 R2)', () => {
  // CSS zoom on <html> leaves innerWidth unchanged (measured, #174 note 2); the desktop's page zoom
  // shrinks it (inferred), so the window's own width is innerWidth times the zoom applied.
  assert.equal(realViewportWidth(320, 1.8, false), 320);
  assert.equal(realViewportWidth(320, 1.8, true), 576);
  assert.equal(realViewportWidth(1000, 1, true), 1000);
});
