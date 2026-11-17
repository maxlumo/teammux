// Board #125 (F3): on a touch screen a drawer window pill's hover card (command, panes, state) is
// reached by a long-press: the card alone in App's one popup, and the window is not picked.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { coarse, holdAndRelease, popupText } from '../test/press.ts';

const compiled = compileMount(new URL('./Drawer.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true, hoverCard: true });

test('a long-pressed window pill shows its card alone, and the window is not picked (#125)', async (context) => {
  const picked: unknown[] = [];
  const app = await (await compiled).mount(context, {
    props: {
      compact: true, selected: 'demo', termTarget: '',
      agents: [{ window: 0, name: 'zsh', command: 'zsh' }],
      panes: [{ session: 'demo', window: 0, pane: 0 }, { session: 'demo', window: 0, pane: 1 }],
      onpick: (a: unknown) => picked.push(a),
    },
    setup: coarse((w) => w.localStorage.setItem('tmux_locale', 'en')),
    modules: [{}],
  });
  try {
    const p = popupText(await holdAndRelease(app, app.document.querySelector('.win-pill')!));
    assert.deepEqual(p, { who: '0:zsh', info: 'command zsh panes 2', solo: true, items: 0, role: 'dialog', name: '0:zsh' });
    assert.deepEqual(picked, [], 'the pill\u2019s tap (pick the window) did not fire');
  } finally { await app.close(); }
});
