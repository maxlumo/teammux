// Board #301 (ruling 301-1, delivery 1): an answer that changes nothing renders nothing again. Measured in the
// tier's browser (hub-age.mjs, run 20261214T142250Z-3a0a84de): after a day of rows an idle page was busy 28% of
// the time, 87% of it re-rendering every message's markdown, because each 5 s roster answer wrote a NEW labels
// map (Hub.svelte, readAgents) and so a new names table into every row. The row counts the markdown renderer's
// calls itself (the real renderer, wrapped): over a second identical roster answer it must be 0.
import assert from 'node:assert/strict';
import test from 'node:test';
import * as markdown from '../core/markdown.ts';
import { compileMount } from '../test/mount.ts';

let compilation: ReturnType<typeof compileMount> | undefined;
const compiledHub = () => compilation ??= compileMount(new URL('./Hub.svelte', import.meta.url),
  [new URL('../core/ws.ts', import.meta.url), new URL('../core/markdown.ts', import.meta.url)], { serverScope: true });

const log = [1, 2, 3].map((seq) => ({ id: `m${seq}`, seq, ts: 1_799_999_990_000 + seq, from: 'alice', to: ['human'], body: `line ${seq} with **bold** and \`code\``, room: 'proj:fixture', kind: 'msg' }));
const labels = [{ agent: 'alice', label: 'Alice', aliases: [] }];

test('an unchanged roster answer renders no message again (#301)', { timeout: 60000 }, async (context) => {
  let renders = 0, rosters = 0;
  const app = await (await compiledHub()).mount(context, {
    props: { visible: true, mobile: false },
    setup(window) { window.Element.prototype.getAnimations = () => []; window.HTMLCanvasElement.prototype.getContext = () => null; },
    modules: [{
      projectList: async () => ({ projects: [{ project: { id: 'fixture', name: 'Fixture', session: 'fixture', path: '/fixture' }, live: true, slots: [] }] }),
      listSessionsWithPanes: async () => ({ panes: [] }), hubRooms: async () => ({ rooms: {}, states: {} }),
      hubUnread: async () => ({ rooms: {} }), hubRead: async () => ({ rooms: {} }),
      registryList: async () => ({ agents: [] }), teamsList: async () => ({ teams: [] }), modelsList: async () => ({ models: [] }),
      boardList: async () => ({ issues: [] }),
      // A fresh copy every time, as a socket gives it: equal content, never the same object.
      hubAgents: async () => (rosters++, JSON.parse(JSON.stringify({ agents: [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle', since: 0 }], labels }))),
      hubLog: async () => ({ messages: log, has_more: false }), hubActivity: async () => ({ events: [], has_more: false }),
      addTeamMessageListener: () => undefined, removeTeamMessageListener: () => undefined,
      addAgentRenamedListener: () => undefined, removeAgentRenamedListener: () => undefined,
      getCaps: () => [], onCaps: () => undefined,
    // The real module, its renderer wrapped (a constant is not a mock export's type: hence the cast).
    }, { ...markdown, renderMarkdown: (...args: Parameters<typeof markdown.renderMarkdown>) => (renders++, markdown.renderMarkdown(...args)) } as unknown as Record<string, () => unknown>],
  });
  const settle = async (until: () => boolean) => { for (let i = 0; i < 30 && !until(); i++) await app.flush(); };
  const bubbles = () => app.document.querySelectorAll('.feed .bubble').length;
  await settle(() => bubbles() === 3 && rosters >= 1);
  assert.equal(bubbles(), 3, 'the three messages are on screen');
  assert.ok(renders >= 3, `each message rendered once at least (${renders})`);
  const before = rosters;
  renders = 0;
  await app.advance(5000);
  await settle(() => rosters > before);
  assert.ok(rosters > before, 'the 5 s roster poll answered again');
  for (let i = 0; i < 5; i++) await app.flush();
  assert.equal(renders, 0, 'the same roster again: no message rendered again');
  // The control: a CHANGED label is still shown, so the table did not go stale.
  labels[0]!.label = 'Alicia';
  renders = 0;
  const changed = rosters;
  await app.advance(5000);
  await settle(() => rosters > changed && renders > 0);
  assert.ok(renders > 0, 'a changed label renders the rows again');
});
