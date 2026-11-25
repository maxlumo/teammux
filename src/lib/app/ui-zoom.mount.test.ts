// Board #174 (validator's HOLD, reviewer P1): on the desktop a failed webview.setZoom resets the zoom
// ONCE, stores 100% and makes no further native call; main's App.svelte did exactly that before the move.
import assert from 'node:assert/strict';
import test from 'node:test';
import { compileMount } from '../test/mount.ts';

const compiled = compileMount(new URL('./UiZoom.test.svelte', import.meta.url), [], {
  standIns: { '@tauri-apps/api/webview': new URL('../test/tauri-stand-in.ts', import.meta.url) },
});

const realmOf = (app: { window: any }) => app.window.__tauri ?? (globalThis as any).__tauri;

test('a webview that refuses setZoom is asked once; 100% is stored and nothing is retried', async (context) => {
  const writes: string[] = [];
  const app = await (await compiled).mount(context, {
    modules: [],
    setup(w: any) {
      Object.defineProperty(w, 'innerWidth', { configurable: true, get: () => 1280 });
      w.localStorage.setItem('tmux_ui_zoom', '1.8');
      const proto = Object.getPrototypeOf(w.localStorage);
      const set = proto.setItem;
      proto.setItem = function (this: Storage, k: string, v: string) { if (k === 'tmux_ui_zoom') writes.push(v); return set.call(this, k, v); };
      w.__tauri = { calls: [], pick: null, files: {}, zoom: () => Promise.reject(new Error('setZoom refused (stand-in)')) };
    },
  });
  for (let i = 0; i < 12; i++) await app.flush();
  const calls = realmOf(app).calls.filter((c: { fn: string }) => c.fn === 'webview.setZoom').map((c: { args: number[] }) => c.args[0]);
  assert.deepEqual(calls, [1.8], 'the boot asks once, and the failure does not ask again');
  assert.deepEqual(writes, ['1'], 'the reset stores 100% once');
  assert.equal(app.window.localStorage.getItem('tmux_ui_zoom'), '1');
  assert.equal(app.document.querySelector('output')?.textContent, '1', 'and the zoom shown is 100%');
});

test('a webview that accepts is asked once at boot with the clamped zoom', async (context) => {
  const app = await (await compiled).mount(context, {
    modules: [],
    setup(w: any) {
      Object.defineProperty(w, 'innerWidth', { configurable: true, get: () => 1280 });
      w.localStorage.setItem('tmux_ui_zoom', '1.3');
      w.__tauri = { calls: [], pick: null, files: {} };
    },
  });
  for (let i = 0; i < 6; i++) await app.flush();
  const calls = realmOf(app).calls.filter((c: { fn: string }) => c.fn === 'webview.setZoom').map((c: { args: number[] }) => c.args[0]);
  assert.deepEqual(calls, [1.3]);
});

// Round 2 (validator's note 17, leader's ruling 3): after an ACCEPTED boot, one gesture is one native
// call, and a refused gesture's reset stores 100% and asks nothing more. Measured on a7febe43 with
// validator's stand-in: [1.8, 1.7, 1.7] and [1.8, 1.7, 1.7, 1].
for (const refuse of [false, true]) {
  test(`after an accepted boot, one step down is ONE setZoom${refuse ? ', and its refusal resets without another' : ''}`, async (context) => {
    const writes: string[] = [];
    const pending: (() => void)[] = [];
    let n = 0;
    const app = await (await compiled).mount(context, {
      modules: [],
      setup(w: any) {
        Object.defineProperty(w, 'innerWidth', { configurable: true, get: () => 1280 });
        w.localStorage.setItem('tmux_ui_zoom', '1.8');
        const proto = Object.getPrototypeOf(w.localStorage);
        const set = proto.setItem;
        proto.setItem = function (this: Storage, k: string, v: string) { if (k === 'tmux_ui_zoom') writes.push(v); return set.call(this, k, v); };
        // Each accepted call resolves only when the test releases it (an IPC in flight); the gesture is refused when asked.
        w.__tauri = { calls: [], pick: null, files: {}, zoom: () => (++n > 1 && refuse ? Promise.reject(new Error('refused (stand-in)')) : new Promise<void>((ok) => pending.push(ok))) };
      },
    });
    const settle = async () => { for (let round = 0; round < 6; round++) { for (const ok of pending.splice(0)) ok(); for (let i = 0; i < 4; i++) await app.flush(); } };
    await settle();
    app.document.querySelector('button')!.click();
    await settle();
    const calls = realmOf(app).calls.filter((c: { fn: string }) => c.fn === 'webview.setZoom').map((c: { args: number[] }) => c.args[0]);
    assert.deepEqual(calls, [1.8, 1.7]);
    assert.deepEqual(writes, refuse ? ['1.7', '1'] : ['1.7']);
    assert.equal(app.window.localStorage.getItem('tmux_ui_zoom'), refuse ? '1' : '1.7');
  });
}
