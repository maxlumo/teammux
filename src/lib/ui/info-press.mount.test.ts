import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

// Board #125 (owner's approval 2026-11-17 08:54; leader notes 2 and 4): a finger reaches the
// detail a row's hover card shows by a long-press; a row with no menu gets ONE popover holding
// only the card (the one ContextMenu, its info head), which reads as the card: no empty menu.
const compiled = compileMount(new URL('./InfoPress.test.svelte', import.meta.url), []);
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function flush(app: App) { for (let i = 0; i < 6; i++) await app.flush(); }
const coarse = (on: boolean) => (w: any) => {
  w.matchMedia = (media: string) => Object.assign(new w.EventTarget(), { media, matches: on && media.includes('coarse'), onchange: null, addListener() {}, removeListener() {} });
  w.Element.prototype.getAnimations = () => [];
};
function touch(app: App, el: Element, type: string, cancelable = true) {
  const e = new app.window.Event(type, { bubbles: true, cancelable });
  Object.defineProperty(e, 'touches', { value: type === 'touchend' ? [] : [{ clientX: 20, clientY: 30 }] });
  el.dispatchEvent(e);
  return e;
}
async function hold(app: App, el: Element) { touch(app, el, 'touchstart'); await app.advance(600); await flush(app); }

test('a coarse long-press on a menuless row opens the card alone, as the card: no items, no separator, the row not tapped (#125)', async (context) => {
  let taps = 0;
  const app = await (await compiled).mount(context, { props: { onrow: () => { taps++; } }, setup: coarse(true), modules: [] });
  try {
    const row = app.document.querySelector('.row')!;
    await hold(app, row);
    const menu = app.document.querySelector('.ctx')!;
    assert.ok(menu, 'one popover');
    assert.equal(menu.getAttribute('role'), 'dialog', 'not an (empty) menu');
    assert.equal(menu.querySelector('.ctx-who')?.textContent, 'alpha', 'the card\u2019s title as its heading');
    assert.match(menu.querySelector('.ctx-info')?.textContent ?? '', /Path\s*\/w\/alpha\s*State\s*live/u, 'the card\u2019s own content');
    assert.ok(menu.querySelector('.ctx-info')!.classList.contains('solo'), 'no hairline or space left for verbs');
    assert.equal(menu.querySelectorAll('.menu-item').length, 0);
    // The release is cancelled (no compatibility mouse events, so no click and no focus move:
    // proven in Chromium, the browser cell of the issue); an uncancellable one swallows the click.
    assert.equal(touch(app, row, 'touchend').defaultPrevented, true, 'the release of the hold is cancelled');
    assert.equal(taps, 0);
    app.document.body.dispatchEvent(new app.window.Event('pointerdown', { bubbles: true })); await flush(app);
    await hold(app, row);
    touch(app, row, 'touchend', false);
    (row as HTMLElement).click(); await flush(app);
    assert.equal(taps, 0, 'the click after the press is not the row\u2019s tap');
    // It closes like every popover: a press elsewhere.
    app.document.body.dispatchEvent(new app.window.Event('pointerdown', { bubbles: true })); await flush(app);
    assert.equal(app.document.querySelector('.ctx'), null, 'closed by a press elsewhere');
    (row as HTMLElement).click(); await flush(app);
    assert.equal(taps, 1, 'and the row\u2019s next tap acts');
    // Escape closes it too.
    await hold(app, row);
    app.window.dispatchEvent(new app.window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await flush(app);
    assert.equal(app.document.querySelector('.ctx'), null, 'closed by Escape');
  } finally { await app.close(); }
});

test('a fine pointer gets nothing new: its dwell or focus opens the card already (#125)', async (context) => {
  const app = await (await compiled).mount(context, { setup: coarse(false), modules: [] });
  try {
    await hold(app, app.document.querySelector('.row')!);
    assert.equal(app.document.querySelector('.ctx'), null);
  } finally { await app.close(); }
});

// Round 2 (reviewer note 25, R2): the info-only popup is a focused dialog, named by its SUBJECT:
// the card's title, else the opener's own accessible name; no new visible text.
test('the card alone is named by its title, or by the row that opened it when it has none (#125 R2)', async (context) => {
  const app = await (await compiled).mount(context, { setup: coarse(true), modules: [] });
  try {
    await hold(app, app.document.querySelector('.row')!);
    assert.equal(app.document.querySelector('.ctx')?.getAttribute('aria-label'), 'alpha', 'titled: the title');
    app.document.body.dispatchEvent(new app.window.Event('pointerdown', { bubbles: true })); await flush(app);
    await hold(app, app.document.querySelector('.bare')!);
    const menu = app.document.querySelector('.ctx')!;
    assert.equal(menu.getAttribute('aria-label'), 'Servers', 'titleless: the opener\u2019s name');
    assert.equal(menu.querySelector('.ctx-who'), null, 'and nothing new is shown');
  } finally { await app.close(); }
});

// R3: a SHOWN card is owned by the row that opened it: it closes when that row is removed or no
// longer rendered (its page hidden by a navigation), and an older row's end never closes a newer
// card.
for (const [door, change] of [['the row is removed', { second: false }], ['its page is hidden by a navigation', { hidden: true }]] as const) {
  test(`a shown card closes when ${door} (#125 R3)`, async (context) => {
    const app = await (await compiled).mount(context, { props: { second: true, hidden: false }, setup: coarse(true), modules: [] });
    try {
      await hold(app, app.document.querySelector('.bare')!);
      assert.ok(app.document.querySelector('.ctx'), 'control: shown');
      await app.setProps(change); await flush(app);
      assert.equal(app.document.querySelector('.ctx'), null, 'closed with its source');
    } finally { await app.close(); }
  });
}

test('an older row\u2019s end never closes a newer card (#125 R3)', async (context) => {
  const app = await (await compiled).mount(context, { props: { second: true, hidden: false }, setup: coarse(true), modules: [] });
  try {
    await hold(app, app.document.querySelector('.bare')!);
    await hold(app, app.document.querySelector('.row')!); // a newer card, from another row
    assert.equal(app.document.querySelector('.ctx')?.getAttribute('aria-label'), 'alpha');
    await app.setProps({ second: false }); await flush(app); // the OLDER card's row goes
    assert.equal(app.document.querySelector('.ctx')?.getAttribute('aria-label'), 'alpha', 'the newer card stays');
  } finally { await app.close(); }
});
