// The status corner's ownership (board #335 ③c-5; reviewer P1-C2 on
// 018d4fa5): a reading belongs to the handle that asked for it. A late answer
// after the owner changed, or after the component is gone, writes nothing.
// The App tests cover the live shapes (A late over B; A→B→A fast); this one
// pins the unmount case the App harness cannot observe.
import assert from 'node:assert/strict';
import test from 'node:test';
import type { DOMWindow } from 'jsdom';
import { compileMount } from '../test/mount.ts';

let compiled: ReturnType<typeof compileMount> | undefined;
const fixture = () => compiled ??= compileMount(new URL('./SystemStatus.test.svelte', import.meta.url), []);
const until = async (app: { flush: () => Promise<void> }, ok: () => boolean, n = 30) => { for (let i = 0; i < n && !ok(); i++) await app.flush(); };

test('a late answer after UNMOUNT writes nothing; a late answer of a replaced same-id handle is dropped', { timeout: 60000 }, async (context) => {
  const f = await fixture();
  const app = await f.mount(context, { modules: [], setup(w) { w.Element.prototype.getAnimations = () => []; } });
  try {
    const sys = app.window.__sys as { owner: unknown; tag: string; mounted: boolean; release(all?: boolean): void; pending: number };
    // The strip's text is its lines', never the measuring probe's (#167 condition b).
    const vitals = () => [...app.document.querySelectorAll('.sysvitals .sv-line')].map((e) => e.textContent).join(' ');
    await until(app, () => sys.pending >= 1);
    sys.release();
    await until(app, () => vitals() !== '');
    assert.match(vitals(), /10/u, `A s reading: ${vitals()}`);
    assert.equal(app.document.querySelector('.sysvitals .sv-line .server-tag')?.textContent, 'alpha', 'named beside the number');
    // A fresh handle for the SAME id (a reconnect replaced the runtime): the
    // old reading goes, the request in flight on the old handle is dropped.
    context.mock.timers.tick(20_000);
    await until(app, () => sys.pending >= 1);
    const stale = sys.pending;
    sys.owner = { id: 'a' };
    await app.flush();
    assert.equal(app.document.querySelector('.sysvitals'), null, 'a new handle: no reading until it answers');
    assert.ok(sys.pending > stale, 'the new handle asked at once');
    sys.release(false);                         // the OLD handle s answer lands first
    await app.flush(); await app.flush();
    assert.equal(app.document.querySelector('.sysvitals'), null, 'the old handle s late answer is dropped');
    sys.release();
    await until(app, () => vitals() !== '');
    assert.match(vitals(), /10/u, 'the new handle s answer lands');
    // Unmount with a request in flight; its answer arrives after.
    context.mock.timers.tick(20_000);
    await until(app, () => sys.pending >= 1);
    sys.mounted = false;
    await app.flush();
    assert.equal(app.document.querySelector('.sysvitals'), null, 'gone');
    sys.release();
    await app.flush(); await app.flush();
    assert.equal(app.document.querySelector('.sysvitals'), null, 'nothing is written into a destroyed corner (no error either)');
  } finally {
    await app.unmount();
  }
});

// Board #102 (owner 2026-11-10 17:15: "系统资源状态那里如果是我们这种gpu机器要显示状态 显存利用率") and #167 (owner
// 2026-11-18 09:08: "这里一行能放下，就不用分拆两行了，一行就行 … gpu 应该写的还是和核心的利用率更合理"): one row of the
// name and the parts CPU, MEM, GPU (utilization), VMEM, DISK that fit whole at their widest forms; the card
// spells every reading. jsdom has no layout, so the strip's width and the probe's widths are given here:
// 6 px a character of a probe item's text, a 9 px gap, the strip's width set by the test, and a
// ResizeObserver it fires.
let gpuCompiled: ReturnType<typeof compileMount> | undefined;
const gpuFixture = () => gpuCompiled ??= compileMount(new URL('./SystemStatusGpu.test.svelte', import.meta.url), []);
const G = 1024 ** 3;
const M = 1024 ** 2;
const LONG = 'NVIDIA RTX PRO 6000 Blackwell Max-Q Workstation Edition';
const base = { cpu_pct: 12, mem_used: 11 * G, mem_total: 60 * G, disk_used: 900 * G, disk_total: 1900 * G };
type Geo = { avail: number; resize(v: number): void };
type Host = { reading: unknown; tag: unknown; rows: number; history: number[] };
function withGeometry(w: DOMWindow, avail: number, mode = 'desktop') {
  w.Element.prototype.getAnimations = () => [];
  w.localStorage.setItem('tmux_layout_mode', mode);
  const observers: (() => void)[] = [];
  const geo: Geo = { avail, resize(v) { geo.avail = v; for (const f of observers) f(); } };
  (w as unknown as { __geo: Geo }).__geo = geo;
  w.ResizeObserver = class { constructor(f: () => void) { observers.push(f); } observe() {} unobserve() {} disconnect() { observers.splice(0); } } as unknown as typeof ResizeObserver;
  w.Element.prototype.getBoundingClientRect = function (this: Element) {
    const probed = !!this.closest('.sv-probe') && (this.hasAttribute('data-k') || this.classList.contains('server-tag'));
    const width = this.classList.contains('sysvitals') ? geo.avail : probed ? 6 * (this.textContent ?? '').length : 0;
    return { x: 0, y: 0, left: 0, top: 0, right: width, bottom: 0, width, height: 0, toJSON() { return this; } } as DOMRect;
  };
  // jsdom computes no component CSS: the line's 9 px gap is given too.
  const style = w.getComputedStyle.bind(w);
  w.getComputedStyle = ((el: Element, pseudo?: string | null) => el.classList?.contains('sv-line') ? { columnGap: '9px' } as CSSStyleDeclaration : style(el, pseudo)) as typeof w.getComputedStyle;
}
const host = (app: { window: unknown }) => (app.window as unknown as { __gpu: Host }).__gpu;
const geoOf = (app: { window: unknown }) => (app.window as unknown as { __geo: Geo }).__geo;
const shownKeys = (d: Document) => [...d.querySelectorAll('.sysvitals .sv-line .sv-k')].map((e) => e.textContent);
const lines = (d: Document) => [...d.querySelectorAll('.sysvitals > .sv-line')].map((l) => [...l.children].map((e) => e.classList.contains('server-tag') ? 'name' : e.querySelector('.sv-k')?.textContent));
async function openCard(app: Awaited<ReturnType<Awaited<ReturnType<typeof gpuFixture>>['mount']>>, context: { mock: { timers: { tick(n: number): void } } }) {
  const enter = new app.window.Event('pointerenter');
  Object.defineProperty(enter, 'pointerType', { value: 'mouse' });
  app.document.querySelector('.sysvitals')!.dispatchEvent(enter);
  context.mock.timers.tick(500);
  await until(app, () => !!app.document.querySelector('.hover-card'));
  const hc = app.document.querySelector('.hover-card')!;
  return [...hc.querySelectorAll('dt')].map((e, i) => [e.textContent, hc.querySelectorAll('dd')[i]?.textContent]);
}
// Probe widths at 6 px a character: CPU 100% 42, MEM 9.9/60G 60, GPU 100% 42, VMEM 100% 48, DISK 1.9/1.9T 72.
const gpuOf = (util: number | null, used: number, total = 22 * G) => ({ name: 'NVIDIA L4', count: 1, util_pct: util, mem_used: used, mem_total: total });

test('a changing number changes neither the row count nor the parts; a width change does (#167 acceptance 3)', { timeout: 60000 }, async (context) => {
  const f = await gpuFixture();
  const app = await f.mount(context, { modules: [], setup: (w) => withGeometry(w, 170) });
  try {
    const h = host(app);
    h.tag = 'remote-a'; // 48 px
    h.reading = { cpu_pct: 5, mem_used: 4 * G, mem_total: 60 * G, disk_used: 900 * G, disk_total: 1900 * G, gpu: gpuOf(0, 0), gpus: null };
    context.mock.timers.tick(20_000);
    await until(app, () => shownKeys(app.document).length > 0);
    const low = shownKeys(app.document);
    assert.deepEqual(low, ['CPU', 'MEM'], 'name 48 + CPU 42 + MEM 60 fit 170; GPU does not');
    assert.equal(app.document.querySelector('.sv-line .sv-v')!.textContent, '5%');
    h.reading = { cpu_pct: 100, mem_used: 60 * G, mem_total: 60 * G, disk_used: 1900 * G, disk_total: 1900 * G, gpu: gpuOf(100, 22 * G), gpus: null };
    context.mock.timers.tick(20_000);
    await until(app, () => app.document.querySelector('.sv-line .sv-v')!.textContent === '100%');
    assert.deepEqual(shownKeys(app.document), low, 'the same parts at 100%');
    assert.deepEqual(Array.from(h.history), [1], 'one row throughout, never told another height');
    geoOf(app).resize(400);
    await app.flush(); await app.flush();
    assert.deepEqual(shownKeys(app.document), ['CPU', 'MEM', 'GPU', 'VMEM', 'DISK'], 'a wider strip holds all five');
    geoOf(app).resize(100);
    await app.flush(); await app.flush();
    assert.deepEqual(shownKeys(app.document), ['CPU'], 'a narrower one only CPU beside the name');
    assert.deepEqual(Array.from(h.history), [1], 'still one row');
  } finally { await app.unmount(); }
});

test('the GPU part is the utilization and VMEM the VRAM, in the strip and in the card (#167 acceptance 4)', { timeout: 60000 }, async (context) => {
  const f = await gpuFixture();
  const app = await f.mount(context, { modules: [], setup: (w) => withGeometry(w, 400) });
  try {
    const l4 = { name: 'NVIDIA L4', util_pct: 37, mem_used: 16522 * M, mem_total: 23034 * M };
    host(app).reading = { ...base, gpu: { ...l4, count: 1 }, gpus: [l4] };
    context.mock.timers.tick(20_000);
    await until(app, () => shownKeys(app.document).length > 0);
    const sv = [...app.document.querySelectorAll<HTMLElement>('.sysvitals .sv-line .sv')];
    assert.deepEqual(sv.map((e) => [e.querySelector('.sv-k')!.textContent, e.querySelector('.sv-v')!.textContent]),
      [['CPU', '12%'], ['MEM', '11/60G'], ['GPU', '37%'], ['VMEM', '72%'], ['DISK', '0.9/1.9T']]);
    assert.ok(sv[2]!.classList.contains('gpu') && sv[3]!.classList.contains('vmem'), 'each its own category class');
    const card = await openCard(app, context);
    assert.deepEqual(card.at(-1), ['GPU', '37.0% · 16.13/22.49G (72%) · NVIDIA L4'], 'the same two numbers in the card');
  } finally { await app.unmount(); }
});

for (const [label, reading, parts, gpuRows] of [
  ['no GPU', { ...base, gpu: null, gpus: null }, ['CPU', 'MEM', 'DISK'], []],
  ['a card without utilization', { ...base, gpu: gpuOf(null, 16 * G), gpus: [{ name: 'NVIDIA L4', util_pct: null, mem_used: 16 * G, mem_total: 22 * G }] }, ['CPU', 'MEM', 'VMEM', 'DISK'],
    [['GPU', '16.00/22.00G (73%) · NVIDIA L4']]],
  // Two cards with the SAME name (validator note 19 on #102: one shared label made the card's keyed rows collide).
  ['two identical GPUs', { ...base, gpu: { name: 'NVIDIA L4', count: 2, util_pct: 90, mem_used: 14 * G, mem_total: 44 * G }, gpus: [{ name: 'NVIDIA L4', util_pct: 90, mem_used: 10 * G, mem_total: 22 * G }, { name: 'NVIDIA L4', util_pct: 10, mem_used: 4 * G, mem_total: 22 * G }] },
    ['CPU', 'MEM', 'GPU', 'VMEM', 'DISK'], [['GPU 0', '90.0% · 10.00/22.00G (45%) · NVIDIA L4'], ['GPU 1', '10.0% · 4.00/22.00G (18%) · NVIDIA L4']]],
  // A long model name (validator note 31 on #102): the numbers come first, so the card's ellipsis eats only the name.
  ['two long-named GPUs', { ...base, gpu: { name: LONG, count: 2, util_pct: 100, mem_used: 50 * G, mem_total: 190 * G }, gpus: [{ name: LONG, util_pct: 100, mem_used: 48 * G, mem_total: 95 * G }, { name: LONG, util_pct: 3, mem_used: 2 * G, mem_total: 95 * G }] },
    ['CPU', 'MEM', 'GPU', 'VMEM', 'DISK'], [['GPU 0', `100.0% · 48.00/95.00G (51%) · ${LONG}`], ['GPU 1', `3.0% · 2.00/95.00G (2%) · ${LONG}`]]],
] as const) {
  test(`the strip with ${label}: its parts in order; the card spells every reading (#102, #167 acceptance 5)`, { timeout: 60000 }, async (context) => {
    const f = await gpuFixture();
    const app = await f.mount(context, { modules: [], setup: (w) => withGeometry(w, 400) });
    try {
      host(app).reading = reading;
      context.mock.timers.tick(20_000);
      await until(app, () => shownKeys(app.document).length > 0);
      assert.deepEqual(shownKeys(app.document), parts);
      const card = await openCard(app, context);
      assert.ok(card.some(([t]) => /Disk|磁盘/u.test(t ?? '')), 'DISK is in the card');
      assert.deepEqual(card.slice(card.length - gpuRows.length), gpuRows, 'one line per GPU, numbers first');
      if (!gpuRows.length) assert.equal(app.document.querySelector('.sv.gpu, .sv.vmem'), null, 'no GPU: nothing new in the corner');
    } finally { await app.unmount(); }
  });
}

test('a second row only when not even CPU fits beside the name; the host is told, and follows a resize (#167)', { timeout: 60000 }, async (context) => {
  const f = await gpuFixture();
  const app = await f.mount(context, { modules: [], setup: (w) => withGeometry(w, 120) });
  try {
    const h = host(app);
    h.tag = 'ip-172-31-5-18-west'; // 19 characters: 114 px, CPU cannot sit beside it in 120
    h.reading = { ...base, gpu: gpuOf(37, 16 * G), gpus: null };
    context.mock.timers.tick(20_000);
    await until(app, () => shownKeys(app.document).length > 0);
    assert.deepEqual(lines(app.document), [['name'], ['CPU', 'MEM']], 'the name alone, then the parts that fit a row');
    assert.ok(app.document.querySelector('.sysvitals')!.classList.contains('two-rows'));
    assert.equal(h.rows, 2);
    geoOf(app).resize(400);
    await app.flush(); await app.flush();
    assert.deepEqual(lines(app.document), [['name', 'CPU', 'MEM', 'GPU', 'VMEM']], 'wide: one row, DISK to the card');
    assert.equal(h.rows, 1, 'the host is told one row again');
    h.tag = null;
    await app.flush(); await app.flush();
    assert.deepEqual(lines(app.document), [['CPU', 'MEM', 'GPU', 'VMEM', 'DISK']], 'Single: the name s room goes to DISK');
  } finally { await app.unmount(); }
});

test('the probe is out of the accessibility tree and the layout, and is not the strip s text (#167 condition b)', { timeout: 60000 }, async (context) => {
  const f = await gpuFixture();
  const app = await f.mount(context, { modules: [], setup: (w) => withGeometry(w, 100) });
  try {
    host(app).tag = 'remote-a';
    host(app).reading = { ...base, gpu: gpuOf(37, 16 * G), gpus: null };
    context.mock.timers.tick(20_000);
    await until(app, () => shownKeys(app.document).length > 0);
    const probe = app.document.querySelector<HTMLElement>('.sysvitals .sv-probe')!;
    assert.equal(probe.getAttribute('aria-hidden'), 'true');
    assert.deepEqual([...probe.querySelectorAll('[data-k]')].map((e) => e.textContent), ['CPU100%', 'MEM9.9/60G', 'GPU100%', 'VMEM100%', 'DISK1.9/1.9T'], 'the widest forms');
    assert.deepEqual(shownKeys(app.document), ['CPU'], 'the strip shows only what fits');
    assert.equal(probe.querySelector('.sv-v')!.closest('.sv-line'), null, 'the probe is no line of the strip');
  } finally { await app.unmount(); }
});

test('before the strip has a width it lays every part in one row, and a hidden strip keeps its last fit (#167 condition a)', { timeout: 60000 }, async (context) => {
  const f = await gpuFixture();
  const app = await f.mount(context, { modules: [], setup: (w) => withGeometry(w, 0, 'mobile') });
  try {
    const h = host(app);
    h.tag = 'remote-a';
    h.reading = { ...base, gpu: gpuOf(37, 16 * G), gpus: null };
    context.mock.timers.tick(20_000);
    await until(app, () => shownKeys(app.document).length > 0);
    assert.deepEqual(lines(app.document), [['name', 'CPU', 'MEM', 'GPU', 'VMEM', 'DISK']], 'unmeasured (a closed drawer): one row of everything');
    geoOf(app).resize(259.2); // the 320 px drawer opens
    await app.flush(); await app.flush();
    assert.deepEqual(lines(app.document), [['name', 'CPU', 'MEM', 'GPU']], 'measured: 48 + 42 + 60 + 42 and three gaps = 219 of 259.2; VMEM would need 276');
    geoOf(app).resize(0); // closed again
    await app.flush(); await app.flush();
    assert.deepEqual(lines(app.document), [['name', 'CPU', 'MEM', 'GPU']], 'hidden: the last fit stays');
    assert.deepEqual(Array.from(h.history), [1], 'never another height');
  } finally { await app.unmount(); }
});

// Validator, #103 note 16: a reading with nothing to show (every value unavailable) draws no strip, so
// with a server name the host is told ONE row (its bar stays 24 px), never a blank 48.
test('a named reading with nothing to show draws no strip and reports one row (#103)', { timeout: 60000 }, async (context) => {
  const f = await gpuFixture();
  const app = await f.mount(context, { modules: [], setup(w) {
    w.Element.prototype.getAnimations = () => [];
    w.localStorage.setItem('tmux_layout_mode', 'desktop');
  } });
  try {
    const host = (app.window as unknown as { __gpu: { reading: unknown; tag: unknown; rows: number } }).__gpu;
    host.tag = 'a';
    host.reading = { cpu_pct: null, mem_used: 0, mem_total: 0, disk_used: 0, disk_total: 0, gpu: null, gpus: null };
    context.mock.timers.tick(20_000);
    for (let i = 0; i < 20; i++) await app.flush();
    assert.equal(app.document.querySelector('.sysvitals'), null, 'nothing drawn');
    assert.equal(host.rows, 1, 'the host is told one row');
  } finally { await app.unmount(); }
});

// Board #124 (leader notes 14, 17): under a finger in the DESKTOP layout (a foldable's inner screen); a finger cannot hover, so a TAP opens the
// card the strip declares tap-free, and the next press anywhere else closes it. No touch screen: a click is a
// click and opens nothing.
for (const touch of [true, false]) {
  test(`desktop layout, ${touch ? 'a touch screen: a tap opens the strip\'s card' : 'no touch screen: a click opens nothing'} (#124)`, { timeout: 60000 }, async (context) => {
    const f = await gpuFixture();
    const app = await f.mount(context, { modules: [], setup(w) {
      w.Element.prototype.getAnimations = () => [];
      w.localStorage.setItem('tmux_layout_mode', 'desktop');
      // jsdom's window has `ontouchstart`, i.e. a touch screen; a mouse-only computer has not.
      if (!touch) delete (w as { ontouchstart?: unknown }).ontouchstart;
    } });
    try {
      (app.window as unknown as { __gpu: { reading: unknown } }).__gpu.reading = { ...base, gpu: { name: 'NVIDIA L4', count: 1, util_pct: 100, mem_used: 16 * G, mem_total: 22 * G }, gpus: null };
      context.mock.timers.tick(20_000);
      await until(app, () => !!app.document.querySelector('.sysvitals'));
      assert.deepEqual(shownKeys(app.document), ['CPU', 'MEM', 'GPU', 'VMEM', 'DISK'], 'no width measured: every part');
      app.document.querySelector<HTMLElement>('.sysvitals')!.click();
      await app.flush(); await app.flush();
      if (!touch) { assert.equal(app.document.querySelector('.hover-card'), null); return; }
      const hc = app.document.querySelector('.hover-card');
      assert.ok(hc, 'the tap opened the card');
      assert.ok([...hc!.querySelectorAll('dt')].some((t) => /Disk|磁盘/u.test(t.textContent ?? '')), 'DISK is reachable by touch');
      app.document.body.dispatchEvent(new app.window.Event('pointerdown', { bubbles: true }));
      await app.flush(); await app.flush();
      assert.equal(app.document.querySelector('.hover-card'), null, 'a press elsewhere closed it');
    } finally { await app.unmount(); }
  });
}

// Board #124 note 26 (validator, real Chromium finger): a tap is pointerdown, pointerup, pointerLEAVE (the finger
// lifted), then click. The leave of a lifted finger is not the pointer moving away, so it must not close the card
// the tap opened; else the second tap's click finds it closed and opens it again instead of closing it.
test('desktop layout under a finger: the second tap on the strip closes its card; Escape-free, in the real event order (#124)', { timeout: 60000 }, async (context) => {
  const f = await gpuFixture();
  const app = await f.mount(context, { modules: [], setup(w) {
    w.Element.prototype.getAnimations = () => [];
    w.localStorage.setItem('tmux_layout_mode', 'desktop');
  } });
  try {
    (app.window as unknown as { __gpu: { reading: unknown } }).__gpu.reading = { ...base, gpu: null, gpus: null };
    context.mock.timers.tick(20_000);
    await until(app, () => !!app.document.querySelector('.sysvitals'));
    const strip = app.document.querySelector<HTMLElement>('.sysvitals')!;
    const touch = (type: string, Ctor: typeof Event = app.window.Event) => {
      const e = new Ctor(type, { bubbles: type !== 'pointerleave', cancelable: true });
      Object.defineProperty(e, 'pointerType', { value: 'touch' });
      strip.dispatchEvent(e);
    };
    const tap = async () => {
      touch('pointerdown'); touch('pointerup'); touch('pointerleave'); touch('click', app.window.MouseEvent as unknown as typeof Event);
      await app.flush(); await app.flush();
    };
    await tap();
    assert.ok(app.document.querySelector('.hover-card'), 'the first tap opened the card, and the lifted finger\u2019s leave kept it');
    await tap();
    assert.equal(app.document.querySelector('.hover-card'), null, 'the second tap closed it');
    await tap();
    assert.ok(app.document.querySelector('.hover-card'), 'a third opens it again');
    // Closed by the card's own dismissals (a key, a scroll, a resize), the next tap OPENS it: the strip asks
    // the one card what is on screen, it does not trust its own memory of having opened it.
    for (const close of ['keydown', 'scroll', 'resize']) {
      app.window.dispatchEvent(new app.window.Event(close));
      await app.flush(); await app.flush();
      assert.equal(app.document.querySelector('.hover-card'), null, `${close} closed it`);
      await tap();
      assert.ok(app.document.querySelector('.hover-card'), `after ${close}, one tap opens it`);
    }
  } finally { await app.unmount(); }
});

// Board #168 (found on #167, builder-2 note 6, WebKit 26.4 in Docker): after a tap WebKit sends
// pointerdown:touch, touchstart, pointerup:touch and then a click whose pointerType is 'mouse'; Chromium's
// click says 'touch'. Whether a gesture was a finger's is read from the element's own pointerdown, not from
// the click's type; a click with no pointerdown before it (keyboard, a synthetic click) keeps today's rule.
async function stripApp(context: import('node:test').TestContext, touchScreen = true) {
  const f = await gpuFixture();
  const app = await f.mount(context, { modules: [], setup(w) {
    w.Element.prototype.getAnimations = () => [];
    w.localStorage.setItem('tmux_layout_mode', 'desktop');
    if (!touchScreen) delete (w as { ontouchstart?: unknown }).ontouchstart;
  } });
  (app.window as unknown as { __gpu: { reading: unknown } }).__gpu.reading = { ...base, gpu: null, gpus: null };
  context.mock.timers.tick(20_000);
  await until(app, () => !!app.document.querySelector('.sysvitals'));
  const strip = app.document.querySelector<HTMLElement>('.sysvitals')!;
  const fire = (type: string, pointerType: string | undefined, Ctor: typeof Event = app.window.Event) => {
    const e = new Ctor(type, { bubbles: type !== 'pointerleave', cancelable: true });
    if (pointerType !== undefined) Object.defineProperty(e, 'pointerType', { value: pointerType });
    strip.dispatchEvent(e);
  };
  const click = (pointerType: string | undefined) => fire('click', pointerType, app.window.MouseEvent as unknown as typeof Event);
  const settle = async () => { await app.flush(); await app.flush(); };
  const card = () => app.document.querySelector('.hover-card');
  return { app, fire, click, settle, card };
}
test('WebKit\u2019s tap order (a touch pointerdown, then a click that says mouse) opens the card; a second tap closes it; a press elsewhere closes it (#168)', { timeout: 60000 }, async (context) => {
  const { app, fire, click, settle, card } = await stripApp(context);
  try {
    const webkitTap = async () => { fire('pointerdown', 'touch'); fire('pointerup', 'touch'); fire('pointerleave', 'touch'); click('mouse'); await settle(); };
    await webkitTap();
    assert.ok(card(), 'the finger\u2019s tap opened the card, whatever the click says');
    await webkitTap();
    assert.equal(card(), null, 'the second tap closed it');
    await webkitTap();
    assert.ok(card(), 'a third opens it');
    app.document.body.dispatchEvent(new app.window.Event('pointerdown', { bubbles: true }));
    await settle();
    assert.equal(card(), null, 'a press elsewhere closed it');
  } finally { await app.unmount(); }
});
test('a mouse on a machine with a touch screen opens nothing by clicking, even when its click carries no type (#168)', { timeout: 60000 }, async (context) => {
  const { app, fire, click, settle, card } = await stripApp(context);
  try {
    fire('pointerdown', 'mouse'); fire('pointerup', 'mouse'); click(undefined); await settle();
    assert.equal(card(), null, 'the gesture was a mouse\u2019s');
    fire('pointerdown', 'mouse'); fire('pointerup', 'mouse'); click('mouse'); await settle();
    assert.equal(card(), null);
  } finally { await app.unmount(); }
});
test('a click with no pointer gesture before it keeps today\u2019s rule: the click\u2019s own type; a cancelled gesture is forgotten (#168)', { timeout: 60000 }, async (context) => {
  const { app, fire, click, settle, card } = await stripApp(context);
  try {
    click(''); await settle();
    assert.ok(card(), 'a keyboard activation (pointerType "") opens it under a coarse input, as today');
    click(''); await settle();
    assert.equal(card(), null, 'and closes it');
    click('mouse'); await settle();
    assert.equal(card(), null, 'a typed mouse click with no gesture opens nothing, as today');
    fire('pointerdown', 'touch'); fire('pointercancel', 'touch'); click('mouse'); await settle();
    assert.equal(card(), null, 'after a cancelled finger, a later click is read by its own type');
  } finally { await app.unmount(); }
});
// Ruling 1 (leader note 2): a press that ends without a click (a mouse pressed on the strip, released
// elsewhere) leaves its type recorded until the next pointerdown, click or cancel. A later click with no
// pointerdown of its own is then read with it. Acceptable: the elements that declare a free tap (the strip,
// Settings' passive labels) are not focusable, so no keyboard click reaches them; only a synthetic one.
test('a click after an abandoned press is read with that press\u2019s type; no keyboard path reaches it (#168 ruling 1)', { timeout: 60000 }, async (context) => {
  const { app, fire, click, settle, card } = await stripApp(context);
  try {
    assert.equal(app.document.querySelector<HTMLElement>('.sysvitals')!.tabIndex, -1, 'the strip is not focusable');
    fire('pointerdown', 'mouse'); await settle(); // released elsewhere: no pointerup here, no click
    click(''); await settle();
    assert.equal(card(), null, 'the abandoned mouse press decides: nothing opens');
    click(''); await settle();
    assert.ok(card(), 'that click consumed it: the next one is read by its own type again');
  } finally { await app.unmount(); }
});
