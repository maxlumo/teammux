// Board #169 (owner 2026-11-18 12:28: "chat 聊天里的一些路径，或者链接之类的，要我点击可以直接 copy，方便我使用";
// leader ruling 1, note 3): one click copies one thing from a bubble, and everything that opens still opens.
// The clipboard is navigator.clipboard, stubbed; what it received is read back.
import test from 'node:test';
import type { TestContext } from 'node:test';
import assert from 'node:assert/strict';
import type { DOMWindow } from 'jsdom';
import { compileMount } from '../test/mount.ts';
import { feedBlocks } from './hub.ts';

const compiled = compileMount(new URL('./Feed.svelte', import.meta.url), []);
const BODY = [
  'paths: [docs/a.md](docs/a.md) and src/lib/x.ts:12 and `docs/b.md` and ~/notes.md',
  'code: `pnpm run check` and `79870da9`',
  'web: [the docs](https://example.com/docs) and #1 and @dev',
].join('\n\n');

async function mount(context: TestContext, { fail = false } = {}) {
  const copied: string[] = [];
  const opened: string[] = [];
  const boards: number[] = [];
  const blocks = feedBlocks([{ id: 'r', ts: 100, from: 'dev', body: BODY }], [], 'chat', (n) => n);
  const app = await (await compiled).mount(context, {
    props: { selected: 'fixture', roomReady: true, visible: true, blocks, managedNames: ['dev'], issueIds: [1],
      onpath: (p: string) => opened.push(p), onboard: (n: number) => boards.push(n),
      agents: [{ name: 'dev', window: 0, managed: true, agent: 'kiro', state: 'idle' }] },
    setup(w: DOMWindow) {
      w.Element.prototype.getAnimations = () => [];
      w.HTMLCanvasElement.prototype.getContext = () => null;
      Object.defineProperty(w.navigator, 'clipboard', { configurable: true, value: {
        writeText: async (text: string) => { if (fail) throw new Error('denied'); copied.push(text); } } });
      w.document.execCommand = () => false; // the fallback fails too, when the API does
    },
    modules: [],
  });
  for (let i = 0; i < 4; i++) await app.flush();
  return { app, copied, opened, boards };
}
type App = Awaited<ReturnType<typeof mount>>['app'];
const q = (app: App, s: string) => app.document.querySelector<HTMLElement>(s);
const link = (app: App, text: string) => [...app.document.querySelectorAll<HTMLElement>('.bubble .m-body a')].find((a) => a.textContent === text)!;
const code = (app: App, text: string) => [...app.document.querySelectorAll<HTMLElement>('.bubble .m-body code')].find((c) => c.textContent === text)!;
const settle = async (app: App) => { for (let i = 0; i < 4; i++) await app.flush(); };
function pointer(app: App, el: Element, type: string, pointerType: string, relatedTarget: Element | null = null) {
  const e = new app.window.MouseEvent(type, { bubbles: type !== 'pointerleave', relatedTarget });
  Object.defineProperty(e, 'pointerType', { value: pointerType });
  el.dispatchEvent(e);
}

test('a code span copies its text on a click, shows Copied, and opens no action row (#169 rule 1)', async (context) => {
  const { app, copied } = await mount(context);
  try {
    code(app, 'pnpm run check').click(); await settle(app);
    assert.deepEqual(copied, ['pnpm run check']);
    assert.equal(q(app, '.token-feedback [role="status"]')?.textContent?.trim(), 'Copied');
    assert.equal(app.document.querySelectorAll('.m-acts').length, 0, 'not a tap on the bubble');
    code(app, '79870da9').click(); await settle(app);
    assert.deepEqual(copied, ['pnpm run check', '79870da9'], 'each its own text, as written');
    q(app, '.bubble .m-body p')!.click(); await settle(app);
    assert.equal(app.document.querySelectorAll('.m-acts').length, 1, 'the words still open the row');
  } finally { await app.close(); }
});

test('a drag selection never copies: with a selection the click is the selection s (#169)', async (context) => {
  const { app, copied } = await mount(context);
  try {
    const c = code(app, 'pnpm run check');
    const range = app.document.createRange(); range.selectNodeContents(c.parentElement!);
    app.window.getSelection()!.removeAllRanges(); app.window.getSelection()!.addRange(range);
    c.click(); await settle(app);
    assert.deepEqual(copied, []);
    assert.equal(q(app, '.token-feedback'), null);
  } finally { await app.close(); }
});

test('a failed copy says so and can be closed (#169 acceptance 1)', async (context) => {
  const { app, copied } = await mount(context, { fail: true });
  try {
    code(app, 'pnpm run check').click(); await settle(app);
    assert.deepEqual(copied, []);
    const alert = q(app, '.token-feedback [role="alert"]');
    assert.equal(alert?.querySelector('.feedback-message')?.textContent, 'Copy failed');
    alert!.querySelector<HTMLElement>('button')!.click(); await settle(app);
    assert.equal(q(app, '.token-feedback'), null, 'closed');
  } finally { await app.close(); }
});

test('every door still opens on a click; a web link no longer toggles the action row (#169 rule 2, finding a)', async (context) => {
  const { app, copied, opened, boards } = await mount(context);
  try {
    for (const t of ['docs/a.md', 'src/lib/x.ts:12', 'docs/b.md', '~/notes.md']) { link(app, t).click(); await settle(app); }
    assert.deepEqual(opened, ['docs/a.md', 'src/lib/x.ts', 'docs/b.md', '~/notes.md'], 'the path route, unchanged (#99, #431, #443)');
    link(app, '#1').click(); await settle(app);
    assert.deepEqual(boards, [1], 'the issue opens its board (#340)');
    link(app, 'the docs').click(); await settle(app);
    assert.equal(app.document.querySelectorAll('.m-acts').length, 0, 'no door click is a tap on the bubble');
    assert.deepEqual(copied, [], 'a click on a door copies nothing');
  } finally { await app.close(); }
});

test('a coarse tap on a door opens it (T1, the owner s answer pending) (#169 ruling 1)', async (context) => {
  const { app, copied, opened } = await mount(context);
  try {
    const a = link(app, 'docs/a.md');
    pointer(app, a, 'pointerdown', 'touch'); a.click(); await settle(app);
    assert.deepEqual(opened, ['docs/a.md']);
    assert.deepEqual(copied, []);
    pointer(app, a, 'pointerover', 'touch'); await settle(app);
    assert.equal(q(app, '.door-copy'), null, 'a finger gets no floating control');
  } finally { await app.close(); }
});

test('a mouse over a door brings ONE copy control; it copies the path as written or the link s address (#169)', async (context) => {
  const { app, copied, opened } = await mount(context);
  try {
    const x = link(app, 'src/lib/x.ts:12');
    pointer(app, x, 'pointerover', 'mouse'); await settle(app);
    assert.equal(app.document.querySelectorAll('.door-copy').length, 1);
    q(app, '.door-copy button')!.click(); await settle(app);
    assert.deepEqual(copied, ['src/lib/x.ts:12'], 'with its :line');
    assert.deepEqual(opened, [], 'the control does not open the door');
    pointer(app, link(app, 'the docs'), 'pointerover', 'mouse'); await settle(app);
    assert.equal(app.document.querySelectorAll('.door-copy').length, 1, 'one in the whole feed');
    q(app, '.door-copy button')!.click(); await settle(app);
    assert.deepEqual(copied.slice(1), ['https://example.com/docs'], 'the address, not the label');
    pointer(app, link(app, '~/notes.md'), 'pointerover', 'mouse'); await settle(app);
    q(app, '.door-copy button')!.click(); await settle(app);
    assert.deepEqual(copied.slice(2), ['~/notes.md'], 'with its ~');
    pointer(app, link(app, '#1'), 'pointerover', 'mouse'); await settle(app);
    assert.ok(q(app, '.door-copy'), 'an issue reference brings no control of its own (the previous stays until left)');
    pointer(app, code(app, '79870da9'), 'pointerover', 'mouse'); await settle(app);
    assert.equal(app.document.querySelectorAll('.door-copy').length, 1);
  } finally { await app.close(); }
});

test('the control goes on leave, stays while the pointer travels to it, and goes on scroll and with its bubble (#169)', async (context) => {
  const { app } = await mount(context);
  try {
    const a = link(app, 'docs/a.md');
    const words = q(app, '.bubble .m-body p')!;
    pointer(app, a, 'pointerover', 'mouse'); await settle(app);
    const control = q(app, '.door-copy')!;
    pointer(app, a, 'pointerout', 'mouse', control.querySelector('button')); await settle(app);
    assert.ok(q(app, '.door-copy'), 'from the door onto the control: kept');
    pointer(app, control, 'pointerleave', 'mouse', a); await settle(app);
    assert.ok(q(app, '.door-copy'), 'back onto the door: kept');
    pointer(app, a, 'pointerout', 'mouse', words); await settle(app);
    assert.equal(q(app, '.door-copy'), null, 'onto the words: gone');
    pointer(app, a, 'pointerover', 'mouse'); await settle(app);
    pointer(app, q(app, '.door-copy')!, 'pointerleave', 'mouse', words); await settle(app);
    assert.equal(q(app, '.door-copy'), null, 'off the control onto the words: gone');
    pointer(app, a, 'pointerover', 'mouse'); await settle(app);
    q(app, '.feed')!.dispatchEvent(new app.window.Event('scroll')); await settle(app);
    assert.equal(q(app, '.door-copy'), null, 'a scroll: gone');
  } finally { await app.close(); }
});

test('the keyboard reaches the control from a focused door: Tab, Shift+Tab back, Escape closes (#169)', async (context) => {
  const { app, copied } = await mount(context);
  try {
    const a = link(app, 'docs/a.md');
    a.focus(); await settle(app);
    assert.ok(q(app, '.door-copy'), 'a focused door shows its control');
    const key = (el: Element, k: string, shiftKey = false) => el.dispatchEvent(new app.window.KeyboardEvent('keydown', { key: k, shiftKey, bubbles: true, cancelable: true }));
    key(a, 'Tab'); await settle(app);
    const button = q(app, '.door-copy button')!;
    assert.equal(app.document.activeElement, button, 'Tab on the door: the control');
    button.click(); await settle(app);
    assert.deepEqual(copied, ['docs/a.md']);
    key(button, 'Tab', true); await settle(app);
    assert.equal(app.document.activeElement, a, 'Shift+Tab: back to the door');
    key(a, 'Tab'); await settle(app);
    key(q(app, '.door-copy button')!, 'Tab'); await settle(app);
    assert.equal(app.document.activeElement, link(app, 'src/lib/x.ts:12'), 'Tab on the control: what follows the door');
    key(app.document.activeElement!, 'Tab'); await settle(app);
    key(q(app, '.door-copy button')!, 'Escape'); await settle(app);
    assert.equal(app.document.activeElement, link(app, 'src/lib/x.ts:12'), 'Escape: back to its door');
    assert.equal(q(app, '.door-copy'), null, 'and closed');
  } finally { await app.close(); }
});

test('the control goes with its bubble: a feed that no longer holds the door holds no control (#169)', async (context) => {
  const { app } = await mount(context);
  try {
    pointer(app, link(app, 'docs/a.md'), 'pointerover', 'mouse'); await settle(app);
    assert.ok(q(app, '.door-copy'));
    await app.setProps({ blocks: feedBlocks([{ id: 's', ts: 200, from: 'dev', body: 'another message' }], [], 'chat', (n) => n) });
    await settle(app);
    assert.equal(q(app, '.door-copy'), null);
  } finally { await app.close(); }
});
