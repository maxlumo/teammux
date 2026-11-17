// Board #125 (F3): a server row's hover card reaches a finger by a long-press: the card alone in
// App's one popup, and the row's tap (switch server) does not fire.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { coarse, holdAndRelease, popupText } from '../test/press.ts';

const compiled = compileMount(new URL('./ServerList.svelte', import.meta.url), [], { hoverCard: true });

test('a long-pressed server row shows its card alone and is not picked (#125)', async (context) => {
  const picked: string[] = [];
  const app = await (await compiled).mount(context, {
    props: {
      servers: [{ id: 'a', name: 'alpha', address: 'ws://a:1', token: 't', machineId: '0123456789abcdef' }],
      currentId: 'a', link: { connected: true }, variant: 'page',
      onpick: (id: string) => picked.push(id), onrename() {}, onremove() {}, onadd() {}, members: null,
    },
    setup: coarse((w) => w.localStorage.setItem('tmux_locale', 'en')),
    modules: [],
  });
  try {
    const p = popupText(await holdAndRelease(app, app.document.querySelector('.sm-pick')!));
    assert.deepEqual(p, { who: '', info: 'Machine 01234567', solo: true, items: 0, role: 'dialog', name: 'alpha ws://a:1' }, 'titleless: named by the row');
    assert.deepEqual(picked, [], 'the row\u2019s tap did not fire');
  } finally { await app.close(); }
});
