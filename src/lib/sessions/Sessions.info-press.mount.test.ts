// Board #125 (F3): on a touch screen, a session row's long-press menu carries the row's hover card
// at its head (Sessions' own ContextMenu), and a pane row with no menu shows its card alone in
// App's one popup. Neither row's tap fires.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { coarse, holdAndRelease, popupText } from '../test/press.ts';

const compiled = compileMount(new URL('./Sessions.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true, hoverCard: true });
const pane = (window: number) => ({ session: 'alpha', window, pane: 0, window_name: `shell-${window}`,
  current_command: 'zsh', current_path: '/fixture', width: 80, height: 24 });
const rpc = {
  listSessionsWithPanes: async () => ({ sessions: [{ name: 'alpha', windows: 2 }], panes: [pane(0), pane(1)] }),
  projectList: async () => ({ projects: [] }), hubRooms: async () => ({ rooms: {} }),
  addAgentRenamedListener: () => {}, removeAgentRenamedListener: () => {},
};

test('a long-pressed session row opens its menu headed by the card; a pane shows its card alone; no tap fires (#125)', async (context) => {
  const opened: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { visible: true, openTerminal: (_s: string, target: string) => opened.push(target) },
    setup: coarse((w) => w.localStorage.setItem('tmux_locale', 'en')),
    modules: [rpc],
  });
  try {
    for (let i = 0; i < 8 && !app.document.querySelector('.session-row'); i++) await app.flush();
    const row = app.document.querySelector('.session-row')!;
    const menu = popupText(await holdAndRelease(app, row));
    assert.equal(menu.who, 'alpha');
    assert.match(menu.info, /^Windows 2 State detached\b/iu, 'the session\u2019s card');
    assert.equal(menu.solo, false); assert.ok(menu.items > 0, 'its verbs under the card');
    assert.equal(app.document.querySelector('.pane-list'), null, 'the row\u2019s tap (expand) did not fire');
    app.document.body.dispatchEvent(new app.window.Event('pointerdown', { bubbles: true })); await app.flush();
    (row as HTMLElement).click(); await app.flush();
    const card = popupText(await holdAndRelease(app, app.document.querySelector('.pane')!));
    assert.deepEqual(card, { who: 'alpha:0.0', info: 'Command zsh Size 80×24 Path /fixture', solo: true, items: 0, role: 'dialog', name: 'alpha:0.0' });
    assert.deepEqual(opened, [], 'the pane\u2019s tap (open the terminal) did not fire');
  } finally { await app.close(); }
});
