// Board #132 (design record #131): the Hub's drawer goes beside the chat only when the chat
// keeps its head's minimum and the drawer its own. Expected values are the ruled measurements
// and the owner's screens (content width = viewport − the 46 px rail), not recomputed here.
import test from 'node:test';
import assert from 'node:assert/strict';
import { drawerFits, drawerMin, CHAT_HEAD_MIN_FINE, CHAT_HEAD_MIN_COARSE, DRAWER_MIN_FINE, DRAWER_MIN_COARSE } from './drawer-fit.ts';

// #153 (leader note 12): old 'the drawer 320' (DRAWER_MIN) -> 320 fine / 332 coarse, the width
// the drawer's head needs on touch with every control whole.
test('the measured minimums (#131, #153): the chat head 324 fine / 414 coarse, the drawer 320 fine / 332 coarse', () => {
  assert.equal(CHAT_HEAD_MIN_FINE, 324);
  assert.equal(CHAT_HEAD_MIN_COARSE, 414);
  assert.equal(DRAWER_MIN_FINE, 320);
  assert.equal(DRAWER_MIN_COARSE, 332);
  assert.deepEqual([drawerMin(false), drawerMin(true)], [320, 332]);
});

test('a coarse pointer: 746 is the first content width beside with the sidebar collapsed (414 + 332; it was 734 before #153)', () => {
  assert.equal(drawerFits({ content: 745, sidebar: 0, coarse: true }), false);
  assert.equal(drawerFits({ content: 746, sidebar: 0, coarse: true }), true);
  assert.equal(drawerFits({ content: 986, sidebar: 240, coarse: true }), true);
  assert.equal(drawerFits({ content: 985, sidebar: 240, coarse: true }), false);
});

// Unchanged by #153's 332: 776×717 was already not beside (730 - 414 = 316), 800×700 still is (340).
test('the owner\'s screens, sidebar collapsed (0) and shown (240), touch', () => {
  const cases: [string, number, boolean, boolean][] = [
    ['776×717', 730, false, false],
    ['800×700', 754, true, false],
    ['900×820', 854, true, false],
    ['980×740', 934, true, false],
    ['1280×800', 1234, true, true],
  ];
  for (const [screen, content, collapsed, shown] of cases) {
    assert.equal(drawerFits({ content, sidebar: 0, coarse: true }), collapsed, `${screen} collapsed`);
    assert.equal(drawerFits({ content, sidebar: 240, coarse: true }), shown, `${screen} sidebar shown`);
  }
});

test('a fine pointer needs less: 644 is the first content width beside with the sidebar collapsed', () => {
  assert.equal(drawerFits({ content: 643, sidebar: 0, coarse: false }), false);
  assert.equal(drawerFits({ content: 644, sidebar: 0, coarse: false }), true);
  assert.equal(drawerFits({ content: 884, sidebar: 240, coarse: false }), true);
  assert.equal(drawerFits({ content: 883, sidebar: 240, coarse: false }), false);
});

test('an unmeasured width (0, NaN) never claims room it has not measured', () => {
  assert.equal(drawerFits({ content: 0, sidebar: 0, coarse: false }), false);
  assert.equal(drawerFits({ content: Number.NaN, sidebar: 0, coarse: false }), false);
});
