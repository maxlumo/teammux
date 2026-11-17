// Board #125 (F3): on a touch screen an issue card's hover card (its created/updated times) is
// reached by a long-press: the card alone in App's one popup, and the issue is not opened.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { coarse, holdAndRelease, popupText } from '../test/press.ts';

const compiled = compileMount(new URL('./Board.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true, hoverCard: true });
const issue = { id: 1, title: 'Keep this issue', body: 'Body', status: 'todo', assignee: '', editable: true,
  created_at: 1_700_000_000, updated_at: 1_700_000_000, notes: [] };
let gets = 0;
const rpc = {
  getCaps: () => ['board_dispatch'], onCaps: () => undefined,
  projectList: async () => ({ projects: [{ project: { id: 'fixture', session: 'fixture', name: 'Fixture' }, live: true }] }),
  hubRooms: async () => ({ rooms: {} }),
  boardCounts: async () => ({ counts: { fixture: { todo: 1, doing: 0, review: 0, done: 0, total: 1 } } }),
  hubAgents: async () => ({ agents: [] }),
  boardList: async () => ({ issues: [issue] }),
  boardGet: async () => { gets++; return issue; },
};

test('a long-pressed issue card shows its times alone, and the issue is not opened (#125)', async (context) => {
  const app = await (await compiled).mount(context, {
    props: { session: 'fixture', visible: true },
    setup: coarse((w) => w.localStorage.setItem('tmux_locale', 'en')),
    modules: [rpc],
  });
  try {
    for (let i = 0; i < 8 && !app.document.querySelector('.card'); i++) await app.flush();
    const p = popupText(await holdAndRelease(app, app.document.querySelector('.card')!));
    for (let i = 0; i < 4; i++) await app.flush();
    assert.match(p.info, /^created 2023-11-1[45] \d\d:\d\d$/u, 'the card\u2019s created time');
    assert.deepEqual({ ...p, info: '' }, { who: '', info: '', solo: true, items: 0, role: 'dialog', name: 'Keep this issue Body #1 · 1157d' }, 'titleless: named by the card it opened from');
    assert.equal(app.document.querySelector('.detail'), null, 'the card\u2019s tap (open the issue) did not fire');
    assert.equal(gets, 0);
  } finally { await app.close(); }
});
