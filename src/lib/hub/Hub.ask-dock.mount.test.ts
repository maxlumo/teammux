// Board #259: an agent's open ask stays at the bottom of the message page until it is answered, in
// the ONE dock above the roster (asks.md § The dock), through the real Hub. The feed's message is
// the record with a door; the dock holds the one live card on the room's one book; an ask that
// becomes the shown one without the person's own act shows folded (ruling 259-2).
import test from 'node:test';
import type { TestContext } from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

const built = compileMount(new URL('./Hub.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
const T0 = 1800000000000;
const ask = (seq: number, asker: string, question: string, patch: Record<string, unknown> = {}) => ({
  seq, room: 'proj:alpha', ts: T0 + seq, asker, question, options: [{ key: 'A', label: 'Alpha' }, { key: 'B', label: 'Beta' }],
  recommend: 'A', issue: null, state: 'open', closed_seq: null, closed_at: null, answer_key: null, said: null, closing: null, delivery: null, ...patch,
});
const line = (seq: number, from: string, body: string, kind = 'msg') => ({ seq, id: `m${seq}`, ts: T0 + seq, from, to: ['human'], body, room: 'proj:alpha', kind });

/** Room alpha: asks 2 (alice) and 3 (bob), then `later` lines; room beta: nothing. */
function fixture(later = 50, askLines = true) {
  const asks = new Map<number, any>([[2, ask(2, 'alice', 'Which border width?')], [3, ask(3, 'bob', 'Ship today?')]]);
  const msgs = [...(askLines ? [line(2, 'alice', '@human [ask] Which border width?', 'ask'), line(3, 'bob', '@human [ask] Ship today?', 'ask')] : []),
    ...Array.from({ length: later }, (_, i) => line(10 + i, 'alice', `@human progress line ${i + 1}`))];
  const listeners = new Set<(m: any) => void>();
  const answers: [number, string | undefined][] = [];
  const skips: number[] = [];
  const project = (session: string) => ({ project: { id: session, name: session, session, path: `/${session}` }, live: true, slots: [] });
  const close = (seq: number, patch: Record<string, unknown>) => {
    const a = asks.get(seq);
    if (a.state !== 'open') return { applied: false, refused: 'already answered at 08:41', ask: a };
    asks.set(seq, { ...a, ...patch, closed_at: T0 + 900, delivery: 'found' });
    return { applied: true, ask: asks.get(seq) };
  };
  const rpc = {
    projectList: async () => ({ projects: [project('alpha'), project('beta')] }),
    listSessionsWithPanes: async () => ({ panes: [] }), hubRooms: async () => ({ rooms: {}, states: {} }), hubUnread: async () => ({ rooms: {} }),
    hubRead: async () => ({ rooms: {} }), registryList: async () => ({ agents: [] }), teamsList: async () => ({ teams: [] }),
    hubAgents: async () => ({ agents: [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }, { name: 'bob', window: 1, managed: true, agent: 'codex', state: 'idle' }] }),
    hubLog: async (s: string) => ({ messages: s === 'alpha' ? msgs : [], has_more: false }),
    hubActivity: async () => ({ events: [], has_more: false }),
    hubAskList: async (s: string, all = true) => ({ asks: s === 'alpha' ? [...asks.values()].filter((a) => all || a.state === 'open') : [] }),
    hubAskAnswer: async (_s: string, seq: number, option?: string) => { answers.push([seq, option]); return close(seq, { state: 'answered', answer_key: option ?? null, said: `${option} · ${option === 'A' ? 'Alpha' : 'Beta'}` }); },
    hubAskDismiss: async (_s: string, seq: number) => close(seq, { state: 'dismissed', said: 'dismissed: no' }),
    hubAskSkip: async (_s: string, seq: number) => { skips.push(seq); return close(seq, { state: 'skipped', said: 'skipped: no answer needed' }); },
    addTeamMessageListener: (f: any) => listeners.add(f), removeTeamMessageListener: (f: any) => listeners.delete(f),
    addAgentRenamedListener: () => {}, removeAgentRenamedListener: () => {},
    getCaps: () => ['board_dispatch', 'asks', 'agent_team'], onCaps: () => undefined,
  };
  const push = (m: any) => { msgs.push(m); for (const f of listeners) f(m); };
  return { rpc, asks, answers, skips, push, skip: (seq: number) => { asks.set(seq, { ...asks.get(seq), state: 'skipped', said: 'skipped: no answer needed', closed_at: T0 + 960, delivery: 'found' }); push({ ...line(960 + seq, 'human', `@${asks.get(seq).asker} skipped`), id: `ask:${seq}:close` }); }, withdraw: (seq: number) => { asks.set(seq, { ...asks.get(seq), state: 'withdrawn', said: 'withdrawn: moot', closed_at: T0 + 950 }); push({ ...line(900 + seq, asks.get(seq).asker, 'withdrawn'), id: `ask:${seq}:close` }); } };
}

async function mount(context: TestContext, f: ReturnType<typeof fixture>, props: Record<string, unknown> = {}) {
  const app = await (await built).mount(context, {
    props: { visible: true, ...props },
    setup(w: any) { w.Element.prototype.getAnimations = () => []; w.HTMLCanvasElement.prototype.getContext = () => null; w.HTMLMediaElement.prototype.play = async () => {}; w.localStorage.setItem('tmux_hub_project', 'alpha'); w.localStorage.setItem('tmux_locale', 'en'); },
    modules: [f.rpc],
  });
  await settle(app);
  return app;
}
async function settle(app: { flush: () => Promise<void> }) { for (let i = 0; i < 24; i++) await app.flush(); }
const dock = (d: Document) => d.querySelector<HTMLElement>('.ask-dock');
const lineOf = (d: Document) => d.querySelector<HTMLButtonElement>('.ask-dock-line')!;
const options = (d: Document) => [...d.querySelectorAll<HTMLButtonElement>('.ask-dock .ask-opts button')];
const press = async (app: any, b: HTMLElement | null) => { assert.ok(b, 'the control is there'); b!.click(); await settle(app); };

test('the dock holds the room\'s open asks folded, oldest first, with the count; the feed keeps each message as the record with a door and no controls', { timeout: 60000 }, async (context) => {
  const f = fixture();
  const app = await mount(context, f);
  try {
    const d = app.document;
    assert.ok(dock(d), 'the dock');
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'false', 'the room shown: folded');
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'alice', 'the oldest ask, its asker named');
    assert.equal(lineOf(d).querySelector('.ask-dock-more')!.textContent, '+1');
    assert.equal(lineOf(d).getAttribute('aria-label'), 'alice asks: Which border width? (1 of 2)');
    assert.equal(options(d).length, 0, 'folded: no closing control at the bottom');
    assert.equal(d.querySelectorAll('.bubble .ask-opts, .bubble .ask-answer, .bubble .ask-acts').length, 0, 'no live controls in the feed');
    const doors = [...d.querySelectorAll<HTMLButtonElement>('.bubble .ask-card .ask-open')];
    assert.deepEqual(doors.map((b) => b.textContent), ['Open · answer below', 'Open · answer below'], 'each ask\'s record has its door');
    assert.equal(d.activeElement, d.body, 'focus is not moved into the dock');
    await press(app, doors[1]!);
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'true', 'the door opens the dock');
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'bob', 'on THAT ask');
    assert.equal(d.querySelectorAll('.ask-card .ask-opts').length, 1, 'ONE live card');
    assert.equal(d.querySelector('.ask-dock-count')!.textContent, '2 / 2');
  } finally { await app.close(); }
});

test('opened, it walks by previous and next, stays open on its ask through a feed push, and a draft survives the push and a room change (acceptance 2, 3)', { timeout: 60000 }, async (context) => {
  const f = fixture();
  const app = await mount(context, f);
  try {
    const d = app.document;
    await press(app, lineOf(d));
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'alice');
    await press(app, d.querySelector<HTMLButtonElement>('.ask-dock [aria-label="Next question"]'));
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'bob');
    const box = d.querySelector<HTMLTextAreaElement>('.ask-dock textarea')!;
    box.value = 'half an answer'; box.dispatchEvent(new app.window.Event('input', { bubbles: true }));
    await settle(app);
    f.push(line(200, 'alice', '@human one more line'));
    await settle(app);
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'true', 'a feed push does not fold it');
    assert.equal(d.querySelector<HTMLTextAreaElement>('.ask-dock textarea')!.value, 'half an answer');
    const row = (name: string) => [...d.querySelectorAll<HTMLElement>('.proj-row')].find((r) => r.getAttribute('aria-label') === name)!.querySelector<HTMLElement>('.proj-pick');
    await press(app, row('beta'));
    assert.equal(dock(d), null, 'another room: no dock');
    await press(app, row('alpha'));
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'false', 'the room shown again: folded');
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'alice', 'the oldest again, as when the room is first shown');
    await press(app, lineOf(d));
    await press(app, d.querySelector<HTMLButtonElement>('.ask-dock [aria-label="Next question"]'));
    assert.equal(d.querySelector<HTMLTextAreaElement>('.ask-dock textarea')!.value, 'half an answer', 'the words came back');
  } finally { await app.close(); }
});

test('a double press on an option answers that ask only; the next shows folded and unanswered; focus is on the line; the feed shows the answer (acceptance 4)', { timeout: 60000 }, async (context) => {
  const f = fixture();
  const app = await mount(context, f);
  try {
    const d = app.document;
    await press(app, lineOf(d));
    const a = options(d)[0]!;
    a.focus();
    a.click(); a.click();
    await settle(app);
    options(d)[0]?.click();
    await settle(app);
    assert.deepEqual(f.answers, [[2, 'A']], 'ask 2 answered once, ask 3 not at all');
    assert.equal(f.asks.get(3).state, 'open');
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'bob', 'the next ask took its place');
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'false', 'folded');
    assert.equal(d.activeElement, lineOf(d), 'focus on the line, not on a control that closes');
    assert.equal(lineOf(d).querySelector('.ask-dock-more'), null, 'one left: no count');
    const record = d.querySelector('.bubble .ask-card[data-ask-seq="2"]')!;
    assert.match(record.querySelector('.ask-out')!.textContent!, /Answered\s*A · Alpha/u, 'the feed shows the answer');
  } finally { await app.close(); }
});

// Board #298 (ruling 298-1 (5)): a double press on Skip, with a SECOND open ask behind it, skips that ask only; the
// next shows folded; focus is on the line; the feed shows the skip.
test('a double press on Skip skips that ask only; the next shows folded with focus on the line; the feed shows Skipped (#298)', { timeout: 60000 }, async (context) => {
  const f = fixture();
  const app = await mount(context, f);
  try {
    const d = app.document;
    await press(app, lineOf(d));
    const skip = [...d.querySelectorAll<HTMLButtonElement>('.ask-dock .ask-acts button')].find((b) => b.textContent!.trim() === 'Skip')!;
    skip.focus();
    skip.click(); skip.click();
    await settle(app);
    assert.deepEqual(f.skips, [2], 'ask 2 skipped once, ask 3 not at all');
    assert.equal(f.asks.get(3).state, 'open');
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'bob', 'the next ask took its place');
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'false', 'folded');
    assert.equal(d.activeElement, lineOf(d), 'focus on the line, not on a control that closes');
    const record = d.querySelector('.bubble .ask-card[data-ask-seq="2"]')!;
    assert.equal(record.querySelector('.ask-state')!.textContent, 'Skipped', 'the feed shows the skip');
  } finally { await app.close(); }
});

// Ruling 298-1 (5): a skip made on ANOTHER client reaches this mounted Hub by the normal close push: the dock and the
// feed's record both change without a reload.
test('a skip from another client: the close push takes the ask out of the dock and the feed shows Skipped (#298)', { timeout: 60000 }, async (context) => {
  const f = fixture();
  const app = await mount(context, f);
  try {
    const d = app.document;
    assert.match(lineOf(d).textContent!, /alice/u);
    f.skip(2);
    await settle(app);
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'bob', 'the skipped ask left the dock');
    const record = d.querySelector('.bubble .ask-card[data-ask-seq="2"]')!;
    assert.equal(record.querySelector('.ask-state')!.textContent, 'Skipped');
  } finally { await app.close(); }
});

test('a withdrawal and a dismissal remove the ask from the dock at once; an arrival into an empty dock shows folded (acceptance 4, ruling 259-2)', { timeout: 60000 }, async (context) => {
  const f = fixture();
  const app = await mount(context, f);
  try {
    const d = app.document;
    f.withdraw(2);
    await settle(app);
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'bob');
    await press(app, lineOf(d));
    const dismiss = [...d.querySelectorAll<HTMLButtonElement>('.ask-dock .ask-acts button')].find((b) => b.textContent!.trim() === "Won't answer")!;
    dismiss.focus();
    await press(app, dismiss);
    assert.equal(dock(d), null, 'no open ask: no dock');
    assert.ok(d.activeElement?.matches('.compose-shell textarea'), 'the last one closed by keyboard: focus to the composer, not the page (reviewer (b))');
    f.asks.set(7, ask(7, 'alice', 'A new one?'));
    f.push(line(7, 'alice', '@human [ask] A new one?', 'ask'));
    await settle(app);
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'false', 'an arrival does not open the dock');
    assert.equal(options(d).length, 0);
  } finally { await app.close(); }
});

test('the reading filter on alice: bob\'s ask is still docked, names bob, and is answered to bob (ruling 259-1 (4))', { timeout: 60000 }, async (context) => {
  const f = fixture();
  f.asks.delete(2);
  const app = await mount(context, f);
  try {
    const d = app.document;
    const card = d.querySelector<HTMLElement>('.acard[data-agent="alice"] .agent-select')!;
    card.dispatchEvent(new app.window.MouseEvent('click', { detail: 1, bubbles: true }));
    card.dispatchEvent(new app.window.MouseEvent('click', { detail: 2, bubbles: true }));
    card.dispatchEvent(new app.window.MouseEvent('dblclick', { detail: 2, bubbles: true }));
    await settle(app);
    assert.ok(d.querySelector('.cards.filtering'), 'the filter is on alice');
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'bob', 'folded, the asker is named');
    await press(app, lineOf(d));
    assert.equal(lineOf(d).querySelector('.ask-dock-who')!.textContent, 'bob', 'open, the asker is still named');
    await press(app, options(d)[1]!);
    assert.deepEqual(f.answers, [[3, 'B']]);
    assert.equal(dock(d), null);
  } finally { await app.close(); }
});

test('on the phone the composer\'s focus folds the dock, an ask arriving then shows folded, and focus in the dock\'s own box does not fold it', { timeout: 60000 }, async (context) => {
  const f = fixture();
  f.asks.delete(3);
  const app = await mount(context, f, { mobile: true });
  try {
    const d = app.document;
    await press(app, lineOf(d));
    d.querySelector<HTMLTextAreaElement>('.ask-dock textarea')!.focus();
    await settle(app);
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'true', 'its own box keeps it open');
    d.querySelector<HTMLTextAreaElement>('.c-input')!.focus();
    await settle(app);
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'false', 'the composer folds it');
    f.asks.set(8, ask(8, 'bob', 'Another?'));
    f.push(line(8, 'bob', '@human [ask] Another?', 'ask'));
    await settle(app);
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'false', 'an arrival while typing stays folded');
    assert.equal(lineOf(d).querySelector('.ask-dock-more')!.textContent, '+1', 'the count changed');
    d.querySelector<HTMLTextAreaElement>('.c-input')!.blur();
    await settle(app);
    assert.equal(lineOf(d).getAttribute('aria-expanded'), 'false', 'and stays folded after the focus leaves, until a press');
  } finally { await app.close(); }
});

test('Discuss in the dock arms the reply from the ask\'s row when its message is older than the loaded page (ruling 259-3, leader note 20)', { timeout: 60000 }, async (context) => {
  const f = fixture(50, false);
  const app = await mount(context, f);
  try {
    const d = app.document;
    assert.equal(d.querySelector('.bubble [data-ask-seq]'), null, 'neither ask\'s message is in the loaded page');
    await press(app, lineOf(d));
    await press(app, d.querySelector<HTMLButtonElement>('.ask-dock [aria-label="Next question"]'));
    await press(app, [...d.querySelectorAll<HTMLButtonElement>('.ask-dock .ask-acts button')].find((b) => b.textContent!.trim() === 'Discuss in chat')!);
    const chip = d.querySelector('.pend-chip.reply');
    assert.ok(chip, 'Reply is armed');
    assert.match(chip!.textContent ?? '', /Replying to bob/u, 'on the docked ask, its asker');
    assert.match(chip!.textContent ?? '', /Ship today\?/u, 'its question as the preview');
    assert.equal(f.answers.length, 0, 'Discuss never answers');
  } finally { await app.close(); }
});
