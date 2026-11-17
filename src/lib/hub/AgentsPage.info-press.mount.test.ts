// Board #125 (F3): on a touch screen an Agents page category's hover card (its hint, not on the
// row) is reached by a long-press: the card alone in App's one popup, and the category is not opened.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { coarse, holdAndRelease, popupText } from '../test/press.ts';

const compiled = compileMount(new URL('./AgentsPage.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true, hoverCard: true });
const rpc = {
  registryList: async () => ({ agents: [] }), teamsList: async () => ({ teams: [] }),
  skillsList: async () => ({ skills: [] }), mcpList: async () => ({ mcp: [] }), modelsList: async () => ({ models: [] }),
  getCaps: () => undefined, onCaps: () => {},
};

test('a long-pressed category shows its card alone, and the category is not opened (#125)', async (context) => {
  const app = await (await compiled).mount(context, {
    props: { visible: true },
    setup: coarse((w) => w.localStorage.setItem('tmux_locale', 'en')),
    modules: [rpc],
  });
  try {
    for (let i = 0; i < 12 && !app.document.querySelector('.r-name'); i++) await app.flush();
    const teams = [...app.document.querySelectorAll('.side-row')].find((b) => b.querySelector('.r-name')?.textContent === 'Teams')!;
    const p = popupText(await holdAndRelease(app, teams));
    assert.deepEqual(p, { who: 'Teams', info: 'Named sets of agents with roles, started together', solo: true, items: 0, role: 'dialog', name: 'Teams' });
    assert.equal(teams.classList.contains('open'), false, 'the row\u2019s tap (open the category) did not fire');
    assert.equal(app.document.querySelector('.agents-root.category-open'), null);
  } finally { await app.close(); }
});
