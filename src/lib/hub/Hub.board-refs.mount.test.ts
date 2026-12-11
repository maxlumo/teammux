// Board #269 (rulings 269-1 to 269-4): the chat page reads the board's LIGHT list, {id, ref, status} in pages, to
// link `#id` and fill the `#` palette; an older gateway ignores `view` and answers the full board in one, which the
// app maps the same way. One row, run against both shapes: the links and the palette are the same.
import assert from 'node:assert/strict';
import test from 'node:test';
import { compileMount } from '../test/mount.ts';

let compilation: ReturnType<typeof compileMount> | undefined;
const compiledHub = () => compilation ??= compileMount(new URL('./Hub.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });

const board = [
  { id: 1, title: 'First', status: 'todo' },
  { id: 2, title: 'Second', status: 'done' },
  { id: 3, title: '', body: 'the flow\n  breaks', status: 'doing' },
  { id: 5, title: 'Login page zoom', status: 'review' },
];
/** The gateway of #269: pages of two, each carrying where the next begins. Refs written as the gateway writes them. */
const refs: Record<number, string> = { 1: 'First', 2: 'Second', 3: 'the flow breaks', 5: 'Login page zoom' };
function lightGateway(opts: { view?: string; after?: number } | undefined) {
  assert.equal(opts?.view, 'refs', 'the chat page asks for the light list');
  const rest = board.filter((i) => i.id > (opts?.after ?? 0));
  const page = rest.slice(0, 2).map((i) => ({ id: i.id, ref: refs[i.id], status: i.status }));
  return rest.length > 2 ? { issues: page, next: page[page.length - 1]!.id } : { issues: page };
}
/** A gateway older than #269: `view` is not read; the whole board, bodies and all, in one answer. */
function fullGateway() {
  return { issues: board.map((i) => ({ body: '', assignee: '', created_by: 'human', notes: 0, ...i })), statuses: ['todo', 'doing', 'review', 'done'] };
}

for (const [shape, gateway] of [['the light list in pages', lightGateway], ['an older gateway\'s full board', fullGateway]] as const) {
  test(`the chat page links #id and offers the palette from ${shape} (#269)`, { timeout: 60000 }, async (context) => {
    const reads: unknown[] = [];
    const log = [{ id: 'm1', seq: 1, ts: 100, from: 'alice', body: 'see #2 and #5, not #4' }];
    const app = await (await compiledHub()).mount(context, {
      props: { visible: true, mobile: true },
      setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
      modules: [{
        projectList: async () => ({ projects: [{ project: { id: 'fixture', name: 'Fixture', session: 'fixture', path: '/fixture' }, live: true, slots: [] }] }),
        listSessionsWithPanes: async () => ({ panes: [] }), hubRooms: async () => ({ rooms: {}, states: {} }),
        hubUnread: async () => ({ rooms: {} }), hubRead: async () => ({ rooms: {} }),
        registryList: async () => ({ agents: [] }), teamsList: async () => ({ teams: [] }), modelsList: async () => ({ models: [] }),
        hubAgents: async () => ({ agents: [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }] }),
        hubLog: async () => ({ messages: log, has_more: false }), hubActivity: async () => ({ events: [], has_more: false }),
        addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
        addAgentRenamedListener: () => undefined, removeAgentRenamedListener: () => undefined,
        getCaps: () => ['board_dispatch', 'spawn_join', 'agent_team'], onCaps: () => undefined,
        boardList: async (session: string, opts?: { view?: string; after?: number }) => { reads.push(JSON.parse(JSON.stringify([session, opts]))); return gateway(opts); },
      }],
    });
    const settle = async (until: () => boolean) => { for (let i = 0; i < 30 && !until(); i++) await app.flush(); };
    const links = () => [...app.document.querySelectorAll<HTMLAnchorElement>('.feed .bubble a.issue-ref')].map((a) => a.textContent);
    const options = () => [...app.document.querySelectorAll('.cmd-menu .cmd-opt')].map((n) => `${n.querySelector('.cmd-name')?.textContent} ${n.querySelector('.cmd-hint')?.textContent}`);
    try {
      await settle(() => links().length > 0);
      assert.deepEqual(links(), ['#2', '#5'], 'an id the board has is a link; #4 is not on it');
      const asked = gateway === lightGateway
        ? [['fixture', { view: 'refs' }], ['fixture', { view: 'refs', after: 2 }]]
        : [['fixture', { view: 'refs' }]];
      assert.deepEqual(reads, asked, 'asked from the start, then after each page\'s last id, to the end');
      const input = app.document.querySelector<HTMLTextAreaElement>('.c-input')!;
      input.value = 'fixed in #';
      input.dispatchEvent(new app.window.Event('input', { bubbles: true }));
      await settle(() => options().length > 0);
      assert.deepEqual(options(), ['#5 Login page zoom', '#3 the flow breaks', '#1 First', '#2 Second'], 'open first, newest first, named by the ref');
    } finally { await app.close(); }
  });
}
