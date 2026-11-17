// The slop rule: what makes a long-pressable list still scrollable.
import test from 'node:test';
import assert from 'node:assert/strict';
import { isScroll, longpress, retireHolds } from './longpress.ts';

test('a hold that travels is a scroll, not a press', () => {
  const from = { x: 100, y: 200 };
  // Resting fingers wobble by a pixel or three; that is still a press.
  assert.equal(isScroll(from, { x: 100, y: 200 }), false);
  assert.equal(isScroll(from, { x: 103, y: 197 }), false);
  assert.equal(isScroll(from, { x: 110, y: 210 }), false, '10px is the limit, not past it');
  // Past the slop in either axis it is a scroll — a list must stay flickable.
  assert.equal(isScroll(from, { x: 100, y: 211 }), true);
  assert.equal(isScroll(from, { x: 89, y: 200 }), true);
  // Direction does not matter.
  assert.equal(isScroll(from, { x: 100, y: 189 }), true);
  // The slop is a parameter, so a surface with different needs can say so.
  assert.equal(isScroll(from, { x: 100, y: 205 }, 2), true);
});

test('a parent can exclude child gestures without swallowing their next tap (#164)', context => {
  context.mock.timers.enable({ apis: ['setTimeout'] });
  function node() {
    const handlers = new Map<string, (event: any) => void>();
    // Only the listener boundary is faked; the production timer/click logic runs.
    const element = {
      addEventListener: (name: string, handler: (event: any) => void) => handlers.set(name, handler),
      removeEventListener: (name: string) => handlers.delete(name),
      getBoundingClientRect: () => ({ left: 0, top: 0, right: 0, bottom: 0 }),
      isConnected: true, closest: () => null, checkVisibility: () => true,
    } as unknown as HTMLElement;
    return { element, fire: (name: string, event: unknown) => handlers.get(name)?.(event) };
  }
  const parent = node(), child = node(), target = new EventTarget();
  let parents = 0, children = 0;
  const outer = longpress(parent.element, { accept: eventTarget => eventTarget !== target, onlongpress: () => parents++ });
  const inner = longpress(child.element, { onlongpress: () => children++ });
  try {
    const touch = { target, touches: [{ clientX: 20, clientY: 40 }] };
    child.fire('touchstart', touch); parent.fire('touchstart', touch);
    context.mock.timers.tick(500);
    assert.equal(children, 1);
    assert.equal(parents, 0, 'background menu must not arm on a file row');
    const click = () => {
      let prevented = false, stopped = false;
      const event = { preventDefault: () => prevented = true, stopPropagation: () => stopped = true };
      parent.fire('click', event);
      if (!stopped) child.fire('click', event);
      return prevented;
    };
    assert.equal(click(), true, 'the child consumes the release click once');
    assert.equal(click(), false, 'no unspent child flag swallows a later keyboard/mouse activation');
    child.fire('touchstart', touch); parent.fire('touchstart', touch);
    child.fire('touchend', touch); parent.fire('touchend', touch);
    assert.equal(click(), false, 'the next genuine tap must reach the row');
  } finally { outer.destroy(); inner.destroy(); }
});

test('a press hands its menu the ELEMENT, left-aligned, not the finger (board #196)', context => {
  // Owner 2026-09-13: "手机上展开选项卡不是以点击焦点展开选项卡，是以元素的左对齐展开，
  // 手机长按之类的也类似，和鼠标操作不一样". A right-click opens at the pointer (OS
  // convention); a hold opens at the thing held. The point still rides along
  // for the two SURFACE callers (Files' directory background) that want it.
  context.mock.timers.enable({ apis: ['setTimeout'] });
  const handlers = new Map<string, (event: any) => void>();
  const element = {
    addEventListener: (name: string, handler: (event: any) => void) => handlers.set(name, handler),
    removeEventListener: (name: string) => handlers.delete(name),
    getBoundingClientRect: () => ({ left: 12, top: 700, right: 123, bottom: 746, width: 111, height: 46 }),
    isConnected: true, closest: () => null, checkVisibility: () => true,
  } as unknown as HTMLElement;
  const got: unknown[] = [];
  const action = longpress(element, { onlongpress: (at) => got.push(at) });
  try {
    handlers.get('touchstart')?.({ target: element, touches: [{ clientX: 60, clientY: 720 }] });
    context.mock.timers.tick(500);
    assert.equal(got.length, 1);
    const at = got[0] as Record<string, unknown>;
    assert.equal(at.x, 60); assert.equal(at.y, 720);
    assert.equal(at.trigger, element);
    assert.equal(at.align, 'left');
    assert.equal(at.keepTriggerClear, true, 'the thing you held stays visible beside its menu');
    assert.deepEqual(at.anchor, { left: 12, top: 700, right: 123, bottom: 746 }, 'anchorOf: the rect in the fixed layer\'s space');
  } finally { action.destroy(); }
});

// Board #125 (validator's HOLD at 337d0a5f, S1 and F1; leader's ruling after it). The fake is the
// listener boundary plus the three facts the mechanism reads about its row: connected, not inert,
// rendered (checkVisibility with the visibility property, as App hides a page by visibility).
function row(over: Partial<{ isConnected: boolean; inert: boolean; visible: boolean }> = {}) {
  const handlers = new Map<string, (event: any) => void>();
  const state = { isConnected: true, inert: false, visible: true, ...over };
  let asked: unknown;
  const element = {
    addEventListener: (name: string, handler: (event: any) => void) => handlers.set(name, handler),
    removeEventListener: (name: string) => handlers.delete(name),
    getBoundingClientRect: () => ({ left: 0, top: 0, right: 10, bottom: 10 }),
    get isConnected() { return state.isConnected; },
    closest: (sel: string) => (sel === '[inert]' && state.inert ? {} : null),
    checkVisibility: (opts: unknown) => { asked = opts; return state.visible; },
  } as unknown as HTMLElement;
  const touch = { target: element, touches: [{ clientX: 5, clientY: 5 }] };
  return { element, state, fire: (name: string, event: unknown) => handlers.get(name)?.(event), touch, asked: () => asked };
}

test('a pending hold is retired when its row stops being what the person sees: nothing fires (#125 S1)', (context) => {
  context.mock.timers.enable({ apis: ['setTimeout'] });
  // Each door changes ONE fact between the touch and the fire; the plain hold is the control.
  const doors: [string, (r: ReturnType<typeof row>) => void, number][] = [
    ['the plain hold (control)', () => {}, 1],
    ['navigated away: the page is hidden by visibility', (r) => { r.state.visible = false; }, 0],
    ['server switched: its tree is inert', (r) => { r.state.inert = true; }, 0],
    ['the row was removed', (r) => { r.state.isConnected = false; }, 0],
    ['the app retired every hold (hoverCard.reset on a server switch)', () => retireHolds(), 0],
  ];
  for (const [name, door, want] of doors) {
    const r = row();
    let fired = 0;
    const action = longpress(r.element, { onlongpress: () => fired++ });
    try {
      r.fire('touchstart', r.touch);
      context.mock.timers.tick(200);
      door(r);
      context.mock.timers.tick(300);
      assert.equal(fired, want, name);
      // A retired hold leaves nothing armed: the release click is the row's own.
      let prevented = false;
      r.fire('click', { preventDefault: () => { prevented = true; }, stopPropagation() {} });
      assert.equal(prevented, want === 1, `${name}: the click after it`);
    } finally { action.destroy(); }
  }
  const r = row();
  const action = longpress(r.element, { onlongpress: () => {} });
  r.fire('touchstart', r.touch); context.mock.timers.tick(500); action.destroy();
  assert.deepEqual(r.asked(), { visibilityProperty: true, checkVisibilityCSS: true }, 'visibility:hidden counts as not rendered');
});

test('the release of a fired hold is cancelled, so no compatibility mouse event moves focus off the menu (#125 F1)', (context) => {
  context.mock.timers.enable({ apis: ['setTimeout'] });
  const r = row();
  const action = longpress(r.element, { onlongpress: () => {} });
  try {
    const end = () => { let prevented = false; r.fire('touchend', { cancelable: true, touches: [], preventDefault: () => { prevented = true; } }); return prevented; };
    const click = () => { let prevented = false; r.fire('click', { preventDefault: () => { prevented = true; }, stopPropagation() {} }); return prevented; };
    r.fire('touchstart', r.touch); context.mock.timers.tick(500);
    assert.equal(end(), true, 'the release after a hold that fired');
    assert.equal(click(), false, 'the flag is spent: a later keyboard or mouse click reaches the row');
    r.fire('touchstart', r.touch); context.mock.timers.tick(100);
    assert.equal(end(), false, 'a tap\u2019s release is left alone');
    // A release the browser will not let us cancel: the swallowed click stays the fallback.
    r.fire('touchstart', r.touch); context.mock.timers.tick(500);
    r.fire('touchend', { cancelable: false, touches: [], preventDefault() {} });
    assert.equal(click(), true, 'the click that follows is swallowed once');
    assert.equal(click(), false);
  } finally { action.destroy(); }
});
