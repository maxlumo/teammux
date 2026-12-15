import assert from 'node:assert/strict';
import test from 'node:test';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';

// Board #257: a message the gateway took must not come back into the composer. The candidate causes, each measured
// by the send's own outcome (the owner's report, 2026-12-10 20:41: the message in the room with its delivered mark,
// the same text in the composer again).

let compilation: ReturnType<typeof compileMount> | undefined;
const compiledHub = () => compilation ??= compileMount(new URL('./Hub.svelte', import.meta.url), [
  new URL('../core/ws.ts', import.meta.url),
], { serverScope: true });

type Msg = { id: string; seq: number; ts: number; from: string; body: string };

/** One room with one agent; `log` is what the room holds (the gateway's record), `hubPost` the send's answer. */
type Post = (session: string, body: string, from?: string, re?: string, expectTo?: unknown, id?: string) => Promise<unknown>;
type Opts = { seed?: Record<string, string>; rooms?: string[]; agents?: unknown[]; slots?: unknown[]; rpc?: Record<string, unknown> };
async function room(context: TestContext, hubPost: Post, log: Msg[], hubLog?: () => Promise<unknown>, caps = ['board_dispatch', 'spawn_join', 'agent_team', 'post_id'], opts: Opts = {}) {
  const fixture = await compiledHub();
  const app = await fixture.mount(context, {
    props: { visible: true },
    setup(window) {
      window.Element.prototype.getAnimations = () => [];
      window.HTMLCanvasElement.prototype.getContext = () => null;
      Object.defineProperty(window.performance, 'now', { value: () => window.Date.now() });
      for (const [k, v] of Object.entries(opts.seed ?? {})) window.localStorage.setItem(k, v);
    },
    modules: [{
      projectList: async () => ({ projects: (opts.rooms ?? ['fixture']).map((session) => ({ project: { id: session, name: session, session, path: `/${session}` }, live: true, slots: opts.slots ?? [] })) }),
      listSessionsWithPanes: async () => ({ panes: [] }),
      hubRooms: async () => ({ rooms: {}, states: {} }),
      hubUnread: async () => ({ rooms: {} }),
      hubRead: async () => ({ rooms: {} }),
      registryList: async () => ({ agents: [] }),
      teamsList: async () => ({ teams: [] }),
      hubAgents: async () => ({ agents: opts.agents ?? [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }] }),
      hubLog: hubLog ?? (async () => ({ messages: log, has_more: false })),
      hubActivity: async () => ({ events: [], has_more: false }),
      addTeamMessageListener: () => {}, removeTeamMessageListener: () => {},
      addAgentRenamedListener: () => {}, removeAgentRenamedListener: () => {},
      getCaps: () => caps, onCaps: () => undefined,
      modelsList: async () => ({ models: [] }),
      hubPost,
      ...opts.rpc,
    }],
  });
  const settle = async (n = 16) => { for (let i = 0; i < n; i++) await app.flush(); };
  await settle();
  const input = app.document.querySelector<HTMLTextAreaElement>('.c-input')!;
  const sendButton = app.document.querySelector<HTMLButtonElement>('.composer-actions > button:last-child')!;
  const send = async (value: string) => {
    input.value = value;
    input.dispatchEvent(new app.window.Event('input', { bubbles: true }));
    await app.flush();
    sendButton.click();
    await settle();
  };
  const inFeed = (text: string) => [...app.document.querySelectorAll('.feed .bubble')].some((b) => b.textContent?.includes(text));
  const line = () => app.document.querySelector('.operation-feedback')?.textContent?.trim() ?? '';
  const poll = async () => { await app.advance(10000); await settle(); }; // the next feed read
  /** What a reload finds: this page's stored drafts and pending posts. */
  const stored = () => Object.fromEntries(['tmux_hub_drafts', 'tmux_hub_pending', 'tmux_hub_project'].map((k) => [k, app.window.localStorage.getItem(k) ?? '']).filter(([, v]) => v));
  const goTo = async (name: string) => {
    app.document.querySelector<HTMLElement>(`[aria-label="${name}"] .proj-pick`)!.click();
    for (let i = 0; i < 20 && app.document.querySelector('.h1-text')?.textContent !== name; i++) await app.flush();
    await settle();
  };
  return { app, input, send, settle, inFeed, line, poll, stored, goTo };
}

test('(A) a post the gateway took, then a feed read that fails: the composer stays empty (#257: measured, NOT the cause on main)', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [];
  let readsFail = false;
  const r = await room(context, async (_s, body) => { log.push({ id: 'h1', seq: 1, ts: 100, from: 'human', body }); readsFail = true; return { seq: 1 }; }, log,
    async () => { if (readsFail) throw new Error('feed read failed'); return { messages: log, has_more: false }; });
  try {
    await r.send('收到 已发出');
    assert.equal(log.length, 1, 'the gateway took the post');
    assert.equal(r.input.value, '', 'the composer stays empty: loadFeed swallows its own error');
  } finally { await r.app.close(); }
});

/** The connection's rejection of a post whose frame was written and never answered (core/connection.ts). */
const lostAnswer = () => Object.assign(new Error('request timeout'), { outcome: 'unknown' });

test('(B) a post the gateway RECORDED whose answer is lost: the line says so, and the composer empties when the feed shows its id (#257: red on main, the cause)', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [];
  const ids: (string | undefined)[] = [];
  const r = await room(context, async (_s, body, _f, _re, _x, id) => {
    ids.push(id);
    log.push({ id: id ?? 'server-made', seq: 1, ts: 100, from: 'human', body }); // the gateway recorded and delivered it
    throw lostAnswer(); // ... and the answer never came back
  }, log);
  try {
    await r.send('收到 已发出');
    assert.match(ids[0] ?? '', /^[A-Za-z0-9_-]{8,64}$/u, 'the post carries the client-made id');
    assert.equal(r.input.value, '收到 已发出', 'the draft is back while the outcome is unknown');
    assert.match(r.line(), /Not confirmed: send again, it will not be sent twice/u, 'the line, for a gateway that announces post_id');
    await r.poll();
    assert.ok(r.inFeed('收到 已发出'), 'the feed shows it');
    assert.equal(r.input.value, '', 'the composer empties by itself once the feed shows the id');
    assert.equal(r.line(), '', 'and the line goes');
  } finally { await r.app.close(); }
});

test('an unknown outcome on an OLDER gateway says to look at the room; the same draft sent again carries the same id, an edited one a new id (#257, rulings 257-2 (3), (4))', { timeout: 60000 }, async (context) => {
  const ids: (string | undefined)[] = [];
  const r = await room(context, async (_s, _b, _f, _re, _x, id) => { ids.push(id); throw lostAnswer(); }, [], undefined, ['board_dispatch', 'spawn_join', 'agent_team']);
  try {
    await r.send('one');
    assert.match(r.line(), /May have been sent: look at the room before sending again/u);
    await r.send('one');
    await r.send('one, edited');
    assert.equal(ids[1], ids[0], 'the same content: the same id');
    assert.notEqual(ids[2], ids[0], 'an edit: a new id');
  } finally { await r.app.close(); }
});

test('an edited draft is not emptied when the earlier post turns up in the room; the line about it goes (#257, ruling 257-2 (3))', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [];
  let first = true;
  const r = await room(context, async (_s, body, _f, _re, _x, id) => {
    if (first) { first = false; log.push({ id: id!, seq: 1, ts: 100, from: 'human', body }); }
    throw lostAnswer();
  }, log);
  try {
    await r.send('draft');
    r.input.value = 'draft, edited';
    r.input.dispatchEvent(new r.app.window.Event('input', { bubbles: true }));
    await r.poll();
    assert.equal(r.input.value, 'draft, edited', 'the person\'s edit stays');
    assert.equal(r.line(), '', 'the earlier post is resolved: the line goes');
  } finally { await r.app.close(); }
});

test('a post the gateway REFUSED, or one never written, restores the draft as before and says nothing about having been sent (#257, ruling 257-2 (5))', { timeout: 60000 }, async (context) => {
  for (const [why, error] of [
    ['refused', Object.assign(new Error('no message \'9\' in this room'), { code: -32602 })],
    ['never written', Object.assign(new Error('not connected'), { code: 'DISCONNECTED', outcome: 'unsent' })],
  ] as const) {
    const r = await room(context, async () => { throw error; }, []);
    try {
      await r.send('keep me');
      assert.equal(r.input.value, 'keep me', `${why}: the draft is back`);
      assert.doesNotMatch(r.line(), /confirmed|been sent/u, `${why}: no 'may have been sent'`);
    } finally { await r.app.close(); }
  }
});

test('L1: a late confirmation does not empty a draft whose quote the person changed, though its text is the same (#257, validator-2 note 14)', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [{ id: 'm1', seq: 1, ts: 50, from: 'alice', body: 'please check' }];
  let first = true;
  const r = await room(context, async (_s, body, _f, _re, _x, id) => {
    if (first) { first = false; log.push({ id: id!, seq: 2, ts: 100, from: 'human', body }); }
    throw lostAnswer();
  }, log);
  try {
    const theirs = r.app.document.querySelector<HTMLElement>('.msg:not(.me)')!;
    theirs.querySelector<HTMLElement>('.bubble')!.click();
    await r.app.flush();
    theirs.querySelector<HTMLButtonElement>('.m-acts button[aria-label="Reply"]')!.click();
    await r.app.flush();
    await r.send('on it');
    assert.ok(r.app.document.querySelector('.pend-chip.reply'), 'the quote is back with the draft');
    r.input.dispatchEvent(new r.app.window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    for (let i = 0; i < 5 && r.app.document.querySelector('.pend-chip.reply'); i++) await r.app.flush();
    assert.equal(r.app.document.querySelector('.pend-chip.reply'), null, 'the person dropped the quote');
    await r.poll();
    assert.equal(r.input.value, 'on it', 'the changed draft stays: its quote is not the one that was sent');
  } finally { await r.app.close(); }
});

test('L2: an unknown post keeps its id while another post is sent and confirmed in another room; back in its room, it is the same message (#257, validator-2 note 14, ruling 257-5 (1), note 33)', { timeout: 60000 }, async (context) => {
  const ids: Record<string, (string | undefined)[]> = {};
  const r = await room(context, async (_s, body, _f, _re, _x, id) => {
    (ids[body] ??= []).push(id);
    if (body.endsWith('A')) throw lostAnswer();
    return { seq: 9 };
  }, [], undefined, undefined, { rooms: ['fixture', 'other'] });
  try {
    await r.send('A');
    await r.goTo('other');
    await r.send('B');
    await r.goTo('fixture');
    assert.equal(r.input.value, 'A', 'A\'s draft is back in its room');
    await r.send('A');
    const a = Object.entries(ids).find(([k]) => k.endsWith('A'))![1];
    assert.equal(a.length, 2);
    assert.equal(a[1], a[0], 'A sent again carries the id of its first, unknown post');
  } finally { await r.app.close(); }
});
/** One post whose frame was written and never answered, recorded by the gateway or not, on a page that then goes. */
async function unknownThenGone(context: TestContext, recorded: boolean, log: Msg[]) {
  const ids: (string | undefined)[] = [];
  const r = await room(context, async (_s, body, _f, _re, _x, id) => {
    ids.push(id);
    if (recorded) log.push({ id: id!, seq: 1, ts: 100, from: 'human', body });
    throw lostAnswer();
  }, log);
  try { await r.send('reload me'); return { ids, seed: r.stored() }; } finally { await r.app.close(); }
}

test('a reload after an unknown outcome: the feed shows the id, the composer is empty and says nothing (#257, ruling 257-5 (1))', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [];
  const { seed } = await unknownThenGone(context, true, log);
  const r = await room(context, async () => assert.fail('nothing is sent'), log, undefined, undefined, { seed });
  try {
    assert.equal(r.input.value, '', 'recorded: the restored draft is emptied');
    assert.equal(r.line(), '');
  } finally { await r.app.close(); }
});

test('a reload after an unknown outcome the feed does not show: the draft and the line, and a press carries the same id (#257, ruling 257-5 (1))', { timeout: 60000 }, async (context) => {
  const { ids, seed } = await unknownThenGone(context, false, []);
  const again: (string | undefined)[] = [];
  const r = await room(context, async (_s, _b, _f, _re, _x, id) => { again.push(id); return { seq: 2 }; }, [], undefined, undefined, { seed });
  try {
    assert.equal(r.input.value, 'reload me');
    assert.match(r.line(), /Not confirmed/u);
    await r.send('reload me');
    assert.equal(again[0], ids[0], 'the same message');
  } finally { await r.app.close(); }
});

test('a page discarded while its post was in flight: the draft comes back with the line, and a press carries the same id (#257, validator-2 note 19)', { timeout: 60000 }, async (context) => {
  const ids: (string | undefined)[] = [];
  const first = await room(context, async (_s, _b, _f, _re, _x, id) => { ids.push(id); return new Promise(() => {}); }, []);
  let seed: Record<string, string>;
  try {
    await first.send('in flight');
    assert.equal(first.input.value, '', 'the composer is empty during the flight');
    seed = first.stored();
  } finally { await first.app.close(); }
  const again: (string | undefined)[] = [];
  const r = await room(context, async (_s, _b, _f, _re, _x, id) => { again.push(id); return { seq: 2 }; }, [], undefined, undefined, { seed });
  try {
    assert.equal(r.input.value, 'in flight', 'the staged entry brings the draft back');
    assert.match(r.line(), /Not confirmed/u);
    await r.send('in flight');
    assert.equal(again[0], ids[0]);
  } finally { await r.app.close(); }
});

test('a returned draft the person empties is not put back when the room is shown again (#257, ruling 257-6 (1))', { timeout: 60000 }, async (context) => {
  const { seed } = await unknownThenGone(context, false, []);
  const r = await room(context, async () => ({ seq: 2 }), [], undefined, undefined, { seed, rooms: ['fixture', 'other'] });
  try {
    assert.equal(r.input.value, 'reload me');
    r.input.value = '';
    r.input.dispatchEvent(new r.app.window.Event('input', { bubbles: true }));
    await r.settle();
    await r.goTo('other');
    await r.goTo('fixture');
    await r.poll();
    assert.equal(r.input.value, '', 'restored at most once');
    assert.equal(r.line(), '', 'and the line speaks of no draft');
  } finally { await r.app.close(); }
});

test('beside a different draft an unknown post shows no line (#257, ruling 257-6 (2))', { timeout: 60000 }, async (context) => {
  const { seed } = await unknownThenGone(context, false, []);
  const r = await room(context, async () => ({ seq: 2 }), [], undefined, undefined, { seed: { ...seed, tmux_hub_drafts: JSON.stringify({ fixture: 'something else' }) } });
  try {
    assert.equal(r.input.value, 'something else', 'the person\'s draft stays');
    assert.equal(r.line(), '', 'the line would not be true of what a press sends');
  } finally { await r.app.close(); }
});

test('a post that fails while another room is shown comes back as its own room\'s draft (#257, ruling 257-5 (2))', { timeout: 60000 }, async (context) => {
  let fail: (e: unknown) => void = () => {};
  const r = await room(context, async () => new Promise((_ok, no) => { fail = no; }), [], undefined, undefined, { rooms: ['fixture', 'other'] });
  try {
    await r.send('left behind');
    await r.goTo('other');
    fail(Object.assign(new Error('no'), { code: -32602 }));
    await r.settle();
    assert.equal(r.input.value, '', 'not into the room on screen');
    await r.goTo('fixture');
    assert.equal(r.input.value, 'left behind', 'its own room has it back');
    assert.equal(r.line(), '', 'refused: no line');
  } finally { await r.app.close(); }
});

// ── Leader's placement (note 33) and validator-2's notes 34, 37, 38: an entry lives only while its outcome belongs
// to a draft; only something the gateway said about its id ends it.

test('unknown, then a retry that never left, then a resend: the same id, the line still there, recorded once (#257, notes 34, 37, 38)', { timeout: 60000 }, async (context) => {
  const recorded = new Set<string>();
  const ids: (string | undefined)[] = [];
  let step = 0;
  const r = await room(context, async (_s, _b, _f, _re, _x, id) => {
    ids.push(id);
    step++;
    if (step === 1) { recorded.add(id!); throw lostAnswer(); }
    if (step === 2) throw Object.assign(new Error('not connected'), { code: 'DISCONNECTED', outcome: 'unsent' });
    if (recorded.has(id!)) return { seq: 1, duplicate: true };
    recorded.add(id!);
    return { seq: 2 };
  }, []);
  try {
    await r.send('safe twice');
    await r.send('safe twice');
    assert.equal(ids[1], ids[0], 'the retry carried the id');
    assert.match(r.line(), /Not confirmed/u, 'a retry that never left says nothing about the first attempt: the line stays');
    await r.send('safe twice');
    assert.equal(ids[2], ids[0], 'the resend carries the id of the written attempt');
    assert.equal(recorded.size, 1, 'recorded once');
  } finally { await r.app.close(); }
});

test('the line goes at the person\'s edit of the returned draft, with no feed read (#257, note 33, validator-2 note 38 (1))', { timeout: 60000 }, async (context) => {
  const r = await room(context, async () => { throw lostAnswer(); }, []);
  try {
    await r.send('edit me');
    assert.match(r.line(), /Not confirmed/u);
    r.input.value = 'edit me, now';
    r.input.dispatchEvent(new r.app.window.Event('input', { bubbles: true }));
    await r.settle();
    assert.equal(r.line(), '', 'an edit is a new message: the line goes');
  } finally { await r.app.close(); }
});

test('the Hub hidden and shown again: the draft and its line are back together (#257, note 33 (A), validator-2 note 38 (3))', { timeout: 60000 }, async (context) => {
  const r = await room(context, async () => { throw lostAnswer(); }, [], undefined, ['board_dispatch']);
  try {
    await r.send('come back');
    assert.match(r.line(), /May have been sent/u);
    await r.app.setProps({ visible: false });
    await r.settle();
    await r.app.setProps({ visible: true });
    await r.settle();
    assert.equal(r.input.value, 'come back');
    assert.match(r.line(), /May have been sent/u, 'the line came back with its draft');
  } finally { await r.app.close(); }
});

test('a failed post judged beside another draft leaves for good: emptied later and shown again, it is not put back (#257, note 33 (B), validator-2 note 38 (4))', { timeout: 60000 }, async (context) => {
  let fail: (e: unknown) => void = () => {};
  const r = await room(context, async () => new Promise((_ok, no) => { fail = no; }), [], undefined, undefined, { rooms: ['fixture', 'other'] });
  try {
    await r.send('displaced');
    r.input.value = 'my own';
    r.input.dispatchEvent(new r.app.window.Event('input', { bubbles: true }));
    await r.settle();
    await r.goTo('other');
    fail(Object.assign(new Error('no'), { code: -32602 }));
    await r.settle();
    await r.goTo('fixture');
    assert.equal(r.input.value, 'my own', 'judged beside the person\'s draft: theirs stays');
    r.input.value = '';
    r.input.dispatchEvent(new r.app.window.Event('input', { bubbles: true }));
    await r.settle();
    await r.goTo('other');
    await r.goTo('fixture');
    assert.equal(r.input.value, '', 'and the failed one has left: it does not come back');
  } finally { await r.app.close(); }
});

test('a later identical message is a new message; a duplicate answer is said (#257, note 33 (C), (C2))', { timeout: 60000 }, async (context) => {
  const ids: (string | undefined)[] = [];
  let n = 0;
  const r = await room(context, async (_s, _b, _f, _re, _x, id) => {
    ids.push(id);
    n++;
    if (n === 1) throw lostAnswer();
    if (n === 2) return { seq: 1, duplicate: true };
    return { seq: 3 };
  }, []);
  try {
    await r.send('continue');
    await r.send('continue');
    assert.equal(ids[1], ids[0]);
    assert.equal(r.input.value, '', 'a duplicate empties the composer as a success does');
    assert.match(r.line(), /already in the room/iu, 'and it is said');
    await r.send('continue');
    assert.notEqual(ids[2], ids[0], 'after its answer, the same text is a new message');
  } finally { await r.app.close(); }
});

// ── Ruling 257-9: a person's act is recorded at the gesture, never inferred from state.

const closeLine = async (r: Awaited<ReturnType<typeof room>>) => {
  // The line's Close by its name: since #266 the row also holds a copy control.
  const close = [...r.app.document.querySelectorAll<HTMLButtonElement>('.operation-feedback button')].find((b) => b.getAttribute('aria-label') === 'Close');
  assert.ok(close, 'the line has its Close');
  close!.click();
  await r.settle();
};

test('the person closes the line, then the Hub is hidden and shown: the line stays closed (#257, 257-9 (i))', { timeout: 60000 }, async (context) => {
  const r = await room(context, async () => { throw lostAnswer(); }, []);
  try {
    await r.send('closed by hand');
    await closeLine(r);
    assert.equal(r.line(), '');
    await r.app.setProps({ visible: false });
    await r.settle();
    await r.app.setProps({ visible: true });
    await r.settle();
    assert.equal(r.input.value, 'closed by hand');
    assert.equal(r.line(), '', 'a person\'s dismissal stays dismissed');
  } finally { await r.app.close(); }
});

test('another feedback takes the place, then a showing: the line is back (#257, 257-9 (i))', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [{ id: 'm1', seq: 1, ts: 50, from: 'alice', body: 'ping' }];
  const r = await room(context, async () => { throw lostAnswer(); }, log, undefined, undefined, { agents: [], slots: [{ window_name: 'alice', kind: 'agent' }] });
  try {
    await r.send('kept');
    assert.match(r.line(), /Not confirmed/u);
    const theirs = r.app.document.querySelector<HTMLElement>('.msg:not(.me)')!;
    theirs.querySelector<HTMLElement>('.bubble')!.click();
    await r.app.flush();
    theirs.querySelector<HTMLButtonElement>('.m-acts button[aria-label="Reply"]')!.click();
    await r.settle();
    assert.match(r.line(), /stopped/u, 'another feedback took the place');
    await r.app.setProps({ visible: false });
    await r.settle();
    await r.app.setProps({ visible: true });
    await r.settle();
    assert.match(r.line(), /Not confirmed/u, 'the app took the place, not the person: the line comes back');
  } finally { await r.app.close(); }
});

/** A reply (quoting m1) whose answer was lost, left in room `fixture`. */
async function unknownReply(context: TestContext, rooms: string[]) {
  const log: Msg[] = [{ id: 'm1', seq: 1, ts: 50, from: 'alice', body: 'please check' }];
  const posts: { id?: string; re?: string }[] = [];
  const r = await room(context, async (_s, _b, _f, re, _x, id) => { posts.push({ id, re }); throw lostAnswer(); }, log, undefined, undefined, { rooms });
  const theirs = r.app.document.querySelector<HTMLElement>('.msg:not(.me)')!;
  theirs.querySelector<HTMLElement>('.bubble')!.click();
  await r.app.flush();
  theirs.querySelector<HTMLButtonElement>('.m-acts button[aria-label="Reply"]')!.click();
  await r.app.flush();
  await r.send('on it');
  assert.ok(r.app.document.querySelector('.pend-chip.reply'));
  return { r, posts, log };
}

test('an unknown reply, another room, back: its quote, its line and its id are back (#257, 257-9 (ii), validator-2 note 54)', { timeout: 60000 }, async (context) => {
  const { r, posts } = await unknownReply(context, ['fixture', 'other']);
  try {
    await r.goTo('other');
    await r.goTo('fixture');
    assert.equal(r.input.value, 'on it');
    assert.ok(r.app.document.querySelector('.pend-chip.reply'), 'the quote chip is back');
    assert.match(r.line(), /Not confirmed/u, 'and its line');
    await r.send('on it');
    assert.deepEqual(posts[1], posts[0], 'the same id and the same reply reference');
  } finally { await r.app.close(); }
});

test('an unknown reply across a remount on the stored prefs: quote, line and id are back (#257, 257-9 (ii))', { timeout: 60000 }, async (context) => {
  const { r, posts, log } = await unknownReply(context, ['fixture']);
  let seed: Record<string, string>;
  try { seed = r.stored(); } finally { await r.app.close(); }
  const again: { id?: string; re?: string }[] = [];
  const r2 = await room(context, async (_s, _b, _f, re, _x, id) => { again.push({ id, re }); return { seq: 2 }; }, log, undefined, undefined, { seed });
  try {
    assert.equal(r2.input.value, 'on it');
    assert.ok(r2.app.document.querySelector('.pend-chip.reply'), 'the quote chip is back');
    assert.match(r2.line(), /Not confirmed/u);
    await r2.send('on it');
    assert.deepEqual(again[0], posts[0]);
  } finally { await r2.app.close(); }
});

test('an unknown post with an ATTACHMENT, shown from another room and across a remount: the chip, the line and the id are back (#257, 257-9 (ii))', { timeout: 60000 }, async (context) => {
  const entry = { id: 'att-id-xxxx', text: '@alice look ![](/fixture/.tmm/uploads/a.webp)', raw: 'look [img:1]', re: null, quote: null,
    atts: [{ path: '/fixture/.tmm/uploads/a.webp', kind: 'image', name: 'a.webp', n: 1 }], to: 'alice', state: 'restored', written: true, quiet: false };
  const seed = { tmux_hub_pending: JSON.stringify({ fixture: [entry] }), tmux_hub_drafts: JSON.stringify({ fixture: 'look [img:1]' }), tmux_hub_project: 'other' };
  const ids: (string | undefined)[] = [];
  const r = await room(context, async (_s, _b, _f, _re, _x, id) => { ids.push(id); return { seq: 3 }; }, [], undefined, undefined, { seed, rooms: ['fixture', 'other'] });
  try {
    await r.goTo('fixture');
    assert.equal(r.input.value, 'look [img:1]');
    assert.ok([...r.app.document.querySelectorAll('.pend-chip')].some((c) => c.textContent?.includes('a.webp')), 'the attachment chip is back');
    assert.match(r.line(), /Not confirmed/u);
    await r.send('look [img:1]');
    assert.equal(ids[0], 'att-id-xxxx', 'the same id');
  } finally { await r.app.close(); }
});

test('a restored reply is pressed after a return where the lead is another agent: the same addressee, the same id (#257, 257-9 (vi))', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [{ id: 'm1', seq: 1, ts: 50, from: 'alice', body: 'please check' }];
  const posts: { body: string; id?: string }[] = [];
  const two = [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }, { name: 'bob', window: 1, managed: true, agent: 'kiro', state: 'idle' }];
  const r = await room(context, async (_s, body, _f, _re, _x, id) => { posts.push({ body, id }); if (posts.length === 1) throw lostAnswer(); return { seq: 2 }; }, log, undefined, undefined,
    { rooms: ['fixture', 'other'], agents: two, seed: { tmux_hub_lead: JSON.stringify({ fixture: 'bob' }) } });
  try {
    const theirs = r.app.document.querySelector<HTMLElement>('.msg:not(.me)')!;
    theirs.querySelector<HTMLElement>('.bubble')!.click();
    await r.app.flush();
    theirs.querySelector<HTMLButtonElement>('.m-acts button[aria-label="Reply"]')!.click();
    await r.app.flush();
    await r.send('on it');
    await r.goTo('other');
    await r.goTo('fixture');
    await r.send('on it');
    assert.equal(posts.length, 2);
    assert.equal(posts[1]!.body, posts[0]!.body, 'the same addressee');
    assert.equal(posts[1]!.id, posts[0]!.id, 'so the same message');
  } finally { await r.app.close(); }
});

// ── Round 3 (validator-2 note 59, the reviewer's read of 4216b0c3): every door of the person's into the draft marks
// the edit; the composer-writes table (composer-writes.source.test.ts) holds the list.

const hideShow = async (r: Awaited<ReturnType<typeof room>>) => {
  await r.app.setProps({ visible: false });
  await r.settle();
  await r.app.setProps({ visible: true });
  await r.settle();
};

test('a Reply chosen on a returned unknown post is the person\'s: a showing does not take the new quote away (#257, round 3)', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [{ id: 'm1', seq: 1, ts: 50, from: 'alice', body: 'please check' }];
  const r = await room(context, async () => { throw lostAnswer(); }, log);
  try {
    await r.send('plain first');
    const theirs = r.app.document.querySelector<HTMLElement>('.msg:not(.me)')!;
    theirs.querySelector<HTMLElement>('.bubble')!.click();
    await r.app.flush();
    theirs.querySelector<HTMLButtonElement>('.m-acts button[aria-label="Reply"]')!.click();
    await r.settle();
    assert.ok(r.app.document.querySelector('.pend-chip.reply'), 'the person chose a quote');
    await hideShow(r);
    assert.ok(r.app.document.querySelector('.pend-chip.reply'), 'the person\'s quote stays');
    assert.equal(r.line(), '', 'and the line about the old draft is gone');
  } finally { await r.app.close(); }
});

test('Ctrl+U empties a returned draft: a showing does not bring it back (#257, round 3)', { timeout: 60000 }, async (context) => {
  const r = await room(context, async () => { throw lostAnswer(); }, []);
  try {
    await r.send('kill me');
    r.input.setSelectionRange(r.input.value.length, r.input.value.length);
    r.input.dispatchEvent(new r.app.window.KeyboardEvent('keydown', { key: 'u', ctrlKey: true, bubbles: true, cancelable: true }));
    await r.settle();
    assert.equal(r.input.value, '', 'Ctrl+U emptied it');
    await hideShow(r);
    assert.equal(r.input.value, '', 'the person emptied it: it stays empty');
  } finally { await r.app.close(); }
});

test('the person picks another recipient for a returned draft: a press is another message, so the line goes (#257, round 3)', { timeout: 60000 }, async (context) => {
  const two = [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }, { name: 'bob', window: 1, managed: true, agent: 'kiro', state: 'idle' }];
  const r = await room(context, async () => { throw lostAnswer(); }, [], undefined, undefined, { agents: two, seed: { tmux_hub_lead: JSON.stringify({ fixture: 'alice' }) } });
  try {
    await r.send('to whom');
    assert.match(r.line(), /Not confirmed/u);
    r.app.document.querySelector<HTMLElement>('.acard[data-agent="bob"] .agent-select')!.click();
    await r.settle();
    await hideShow(r);
    assert.equal(r.line(), '', 'the line would not be true of what a press sends now');
  } finally { await r.app.close(); }
});

test('a Reply chosen on a returned unknown post, then a room switch and back: the new quote stays, no old line (#257, 257-10)', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [{ id: 'm1', seq: 1, ts: 50, from: 'alice', body: 'please check' }];
  const r = await room(context, async () => { throw lostAnswer(); }, log, undefined, undefined, { rooms: ['fixture', 'other'] });
  try {
    await r.send('plain first');
    const theirs = r.app.document.querySelector<HTMLElement>('.msg:not(.me)')!;
    theirs.querySelector<HTMLElement>('.bubble')!.click();
    await r.app.flush();
    theirs.querySelector<HTMLButtonElement>('.m-acts button[aria-label="Reply"]')!.click();
    await r.settle();
    await r.goTo('other');
    await r.goTo('fixture');
    assert.equal(r.input.value, 'plain first', 'the text stays (the room keeps its draft)');
    assert.equal(r.line(), '', 'the entry ended at the person\'s Reply: no old line');
  } finally { await r.app.close(); }
});

/** A returned draft, then one Ctrl key at the given caret; the text must have changed. */
async function ctrlKey(context: TestContext, key: string, caret: (v: string) => number, before?: (r: Awaited<ReturnType<typeof room>>) => Promise<void>) {
  const r = await room(context, async () => { throw lostAnswer(); }, []);
  await r.send('alpha beta');
  if (before) await before(r);
  const at = caret(r.input.value);
  r.input.setSelectionRange(at, at);
  const was = r.input.value;
  r.input.dispatchEvent(new r.app.window.KeyboardEvent('keydown', { key, ctrlKey: true, bubbles: true, cancelable: true }));
  await r.settle();
  assert.notEqual(r.input.value, was, `Ctrl+${key.toUpperCase()} changed the text`);
  return { r, after: r.input.value };
}

for (const [key, caret] of [['k', () => 0], ['w', (v: string) => v.length]] as const) {
  test(`Ctrl+${key.toUpperCase()} on a returned draft is the person's: a showing does not undo it (#257, 257-10)`, { timeout: 60000 }, async (context) => {
    const { r, after } = await ctrlKey(context, key, caret);
    try {
      await hideShow(r);
      assert.equal(r.input.value, after, 'the person\'s edit stays');
      assert.equal(r.line(), '');
    } finally { await r.app.close(); }
  });
}

test('Ctrl+Y on a returned draft is the person\'s: a showing does not undo it (#257, 257-10)', { timeout: 60000 }, async (context) => {
  const r = await room(context, async () => { throw lostAnswer(); }, []);
  try {
    // A kill made BEFORE the post fills the buffer, so the returned draft's own Ctrl+Y is its only edit.
    r.input.value = 'gone';
    r.input.dispatchEvent(new r.app.window.Event('input', { bubbles: true }));
    await r.settle();
    r.input.setSelectionRange(4, 4);
    r.input.dispatchEvent(new r.app.window.KeyboardEvent('keydown', { key: 'u', ctrlKey: true, bubbles: true, cancelable: true }));
    await r.settle();
    await r.send('alpha');
    r.input.setSelectionRange(5, 5);
    r.input.dispatchEvent(new r.app.window.KeyboardEvent('keydown', { key: 'y', ctrlKey: true, bubbles: true, cancelable: true }));
    await r.settle();
    assert.equal(r.input.value, 'alphagone', 'Ctrl+Y yanked');
    await hideShow(r);
    assert.equal(r.input.value, 'alphagone', 'the person\'s edit stays');
    assert.equal(r.line(), '');
  } finally { await r.app.close(); }
});

test('an accepted completion on a returned draft is the person\'s: a showing does not undo it (#257, 257-10)', { timeout: 60000 }, async (context) => {
  const r = await room(context, async () => { throw lostAnswer(); }, []);
  try {
    await r.send('ping @al');
    r.input.setSelectionRange(r.input.value.length, r.input.value.length);
    r.input.dispatchEvent(new r.app.window.KeyboardEvent('keyup', { key: 'l', bubbles: true }));
    await r.settle();
    r.input.dispatchEvent(new r.app.window.KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }));
    await r.settle();
    assert.match(r.input.value, /@alice/u, 'the completion was accepted');
    const after = r.input.value;
    await hideShow(r);
    assert.equal(r.input.value, after);
    assert.equal(r.line(), '');
  } finally { await r.app.close(); }
});

test('Discuss on a docked ask beside a returned unknown post is the person\'s: the entry ends, and a showing keeps the new quote with no old line (#257 with #259)', { timeout: 60000 }, async (context) => {
  const ask = { seq: 3, room: 'proj:fixture', ts: 60, asker: 'alice', question: 'Ship today?', options: [{ key: 'A', label: 'Yes' }, { key: 'B', label: 'No' }],
    recommend: 'A', issue: null, state: 'open', closed_seq: null, closed_at: null, answer_key: null, said: null, closing: null, delivery: null };
  const r = await room(context, async () => { throw lostAnswer(); }, [], undefined, ['board_dispatch', 'spawn_join', 'agent_team', 'post_id', 'asks'],
    { rpc: { hubAskList: async () => ({ asks: [ask] }) } });
  try {
    await r.send('plain first');
    assert.match(r.line(), /Not confirmed/u, 'the returned unknown post and its line');
    const d = r.app.document;
    d.querySelector<HTMLButtonElement>('.ask-dock-line')!.click();
    await r.settle();
    [...d.querySelectorAll<HTMLButtonElement>('.ask-dock .ask-acts button')].find((b) => b.textContent!.trim() === 'Discuss in chat')!.click();
    await r.settle();
    assert.match(d.querySelector('.pend-chip.reply')?.textContent ?? '', /Replying to alice/u, 'Discuss set the quote');
    assert.equal(r.line(), '', 'the person\'s edit: the line about the old draft goes');
    assert.ok(!(r.stored().tmux_hub_pending ?? '').includes('plain first'), 'and its entry has ended');
    await hideShow(r);
    assert.match(d.querySelector('.pend-chip.reply')?.textContent ?? '', /Replying to alice/u, 'the person\'s quote stays');
    assert.equal(r.line(), '', 'no old line');
  } finally { await r.app.close(); }
});

// Board #302 (acceptance 4): the post in flight when the client's breaker closes a silently dead socket. Its rejection
// is the close's own (connection.ts rejectAllPending for a WRITTEN entry: `DISCONNECTED`, outcome unknown; pinned on
// the connection by connection.liveness.test.ts), and nothing resends by itself. The transport here has GENERATIONS
// (validator-2, #302 note 18; leader note 21): generation 1 answers until its path dies, and then every read on it is
// lost and every post rejects as the breaker's close rejects it; generation 2 is the redial, logged in. The labels are
// the stand-in's own bookkeeping (the mounted Hub holds no transport; which socket serves a call is the connection's,
// pinned by connection.liveness.test.ts's recovery row): the rows hold what the PAGE does across the drop and the redial.
const closedByBreaker = () => Object.assign(new Error('3 consecutive RPC timeouts'), { code: 'DISCONNECTED', outcome: 'unknown' });
function generations(log: Msg[], recordsBeforeClose: boolean) {
  const t = { gen: 1, dead: false, posts: [] as { id: string | undefined; gen: number }[], reads: [] as { gen: number; ok: boolean }[] };
  const hubPost: Post = async (_s, body, _f, _re, _x, id) => {
    t.posts.push({ id, gen: t.gen });
    const record = () => { if (!log.some((m) => m.id === id)) log.push({ id: id!, seq: log.length + 1, ts: 100, from: 'human', body }); };
    if (t.dead) { if (recordsBeforeClose) record(); throw closedByBreaker(); }
    record();
    return { seq: log.length };
  };
  const hubLog = async () => {
    t.reads.push({ gen: t.gen, ok: !t.dead });
    if (t.dead) throw lostAnswer();
    return { messages: log, has_more: false };
  };
  return { t, hubPost, hubLog, die: () => { t.dead = true; }, redial: () => { t.gen = 2; t.dead = false; } };
}

test('#302: a post lost BEFORE the gateway recorded it, at the breaker\'s close: the line and the draft back; the person\'s send after the redial carries the same id on the new generation and the room holds it once', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [];
  const g = generations(log, false);
  const r = await room(context, g.hubPost, log, g.hubLog);
  try {
    g.die();
    await r.send('LOST-302');
    assert.match(g.t.posts[0]?.id ?? '', /^[A-Za-z0-9_-]{8,64}$/u, 'the first write carries its id');
    assert.equal(r.input.value, 'LOST-302', 'the draft is back');
    assert.match(r.line(), /Not confirmed: send again, it will not be sent twice/u, 'with the unknown line');
    await r.poll();
    assert.equal(g.t.posts.length, 1, 'nothing resent by itself');
    g.redial();
    await r.poll();
    assert.equal(r.input.value, 'LOST-302', 'the new generation\'s feed does not show it: the draft stays');
    await r.send('LOST-302');
    await r.poll();
    assert.deepEqual(g.t.posts.map((p) => [p.id, p.gen]), [[g.t.posts[0]?.id, 1], [g.t.posts[0]?.id, 2]], 'one more write, the same id, on generation 2');
    assert.equal(log.filter((m) => m.body.includes('LOST-302')).length, 1, 'one room row');
    assert.equal(r.input.value, '');
  } finally { await r.app.close(); }
});

test('#302: a post the gateway RECORDED whose answer was lost at the breaker\'s close: the dead generation cannot settle it; the new generation\'s feed shows its id, the draft clears, no second write', { timeout: 60000 }, async (context) => {
  const log: Msg[] = [];
  const g = generations(log, true);
  const r = await room(context, g.hubPost, log, g.hubLog);
  try {
    g.die();
    await r.send('KEPT-302');
    assert.match(g.t.posts[0]?.id ?? '', /^[A-Za-z0-9_-]{8,64}$/u, 'the write carries its id');
    assert.equal(r.input.value, 'KEPT-302', 'the draft is back while the outcome is unknown');
    await r.poll();
    assert.ok(g.t.reads.some((x) => x.gen === 1 && !x.ok), 'a read on the dead generation was made and lost');
    assert.equal(r.input.value, 'KEPT-302', 'the dead generation cannot settle it');
    g.redial();
    await r.poll();
    assert.ok(r.inFeed('KEPT-302'), 'the first answered read after the redial shows it');
    assert.equal(r.input.value, '', 'the matching draft clears');
    assert.equal(r.line(), '', 'and its line goes');
    assert.deepEqual(g.t.posts.map((p) => p.gen), [1], 'no second write');
    assert.equal(log.length, 1);
  } finally { await r.app.close(); }
});
