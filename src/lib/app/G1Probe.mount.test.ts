// Board #239 (ruling 239-10 (E)): the MOUNTED dialog's half of the table: the real G1Probe.svelte over fake stores
// and a stubbed end, every run phase × every act a person or the page can make in it, the invariants per cell.
import assert from 'node:assert/strict';
import test from 'node:test';
import type { TestContext } from 'node:test';
import { compileMount } from '../test/mount.ts';
import type { ProbeDeps } from './g1-probe.ts';

const compiled = compileMount(new URL('./G1Probe.svelte', import.meta.url), [new URL('../core/noise.ts', import.meta.url)]);

/** Fake stores, a clock of its own, and an end that records what held when it was called. */
function stores() {
  const idb = new Map<string, unknown>();
  const local = new Map<string, string>();
  const log: string[] = [];
  let clock = 0;
  const timers: Array<{ at: number; r: () => void }> = [];
  const wait = (ms: number) => new Promise<void>((r) => { timers.push({ at: clock + ms, r }); });
  let valueDone = -1;
  const ends: Array<{ afterComplete: number; visible: boolean }> = [];
  const page = { visible: true, gone: false, ended: false };
  const deps: ProbeDeps = {
    idbGet: async (k) => idb.get(k) ?? null,
    idbPut: async (k, v) => { log.push(`put ${k}`); idb.set(k, structuredClone(typeof v === 'function' ? v('strict') : v)); if (k === 'value') valueDone = clock; return 'strict'; },
    idbDelete: async (k) => { idb.delete(k); },
    localGet: (k) => local.get(k) ?? null, localSet: (k, v) => { local.set(k, v); }, localRemove: (k) => { local.delete(k); },
    now: () => clock, wait,
    end: async () => { ends.push({ afterComplete: clock - valueDone, visible: page.visible }); page.ended = true; await new Promise(() => {}); },
    id: () => 'run-id',
  };
  async function step() { timers.sort((a, b) => a.at - b.at); const t = timers.shift(); if (!t) return false; clock = t.at; t.r(); return true; }
  return { idb, local, log, deps, ends, page, step, phaseAt: () => clock };
}

const ACTS = ['second-tap', 'close-button', 'escape', 'hidden', 'pagehide', 'unmount'] as const;
const PHASES = ['marker', 'waiting', 'written'] as const;

async function cell(context: TestContext, phase: typeof PHASES[number], act: typeof ACTS[number]) {
  const s = stores();
  let closed = 0;
  const app = await (await compiled).mount(context, {
    props: { onclose: () => { closed++; }, deps: s.deps, canRun: true },
    modules: [{ loadNoise: async () => {}, keypair: () => new Uint8Array(64) }],
    setup(window) { window.localStorage.setItem('tmux_locale', 'en'); },
  });
  const doc = app.document;
  const button = (label: string) => [...doc.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === label)!;
  const settle = async () => { for (let i = 0; i < 20; i++) await app.flush(); };
  await settle();
  const phaseOf = () => (s.log.includes('put value') ? 'written' : s.log.includes('put marker') ? 'waiting' : 'marker');
  button('Start a run').click();
  if (phase !== 'marker') { await settle(); while (phaseOf() !== phase && await s.step()) await settle(); }
  const what = `${phase} × ${act}`;
  assert.equal(phaseOf(), phase, `${what}: the act meets its phase`);
  if (act === 'second-tap') button('Start a run').click();
  if (act === 'close-button') button('Close').click();
  if (act === 'escape') doc.dispatchEvent(new app.window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  if (act === 'hidden') { s.page.visible = false; Object.defineProperty(doc, 'visibilityState', { value: 'hidden', configurable: true }); doc.dispatchEvent(new app.window.Event('visibilitychange')); }
  if (act === 'pagehide') { s.page.visible = false; app.window.dispatchEvent(new app.window.Event('pagehide')); }
  if (act === 'unmount') { s.page.gone = true; await app.unmount(); }
  await settle();
  while (!s.page.ended && await s.step()) await settle();
  // Invariants.
  assert.ok(s.log.filter((l) => l === 'put marker').length <= 1, `${what}: one marker`);
  assert.equal(closed, 0, `${what}: the dialog cannot be closed while a run is under way`);
  for (const e of s.ends) assert.ok(e.visible && !s.page.gone && e.afterComplete <= 1050, `${what}: the end only on screen, visible, in time`);
  if (!s.page.ended) {
    for (const k of ['marker', 'value', 'ack']) assert.equal(s.idb.get(k), undefined, `${what}: no ${k} left`);
    assert.equal(s.local.get('tmm-g1-control'), undefined, `${what}: no control left`);
    const runs = (s.idb.get('tally') as { runs: Array<{ strict: string }> }).runs;
    assert.equal(runs.filter((r) => ['aborted', 'cancelled', 'late', 'not-ended'].includes(r.strict)).length, 1, `${what}: one 'not counted' run`);
  } else {
    assert.ok(!['hidden', 'pagehide', 'unmount'].includes(act), `${what}: an act that takes the dialog or the page away never lets the end through`);
  }
  if (act !== 'unmount') await app.close();
}

test('THE MOUNTED TABLE (ruling 239-10 (E)): every run phase × every act in the real dialog', async (context) => {
  let cells = 0;
  for (const phase of PHASES) for (const act of ACTS) { await context.test(`${phase} × ${act}`, (t) => cell(t, phase, act)); cells++; }
  console.log(`[g1-mount-table] ${cells} cells (${PHASES.length} phases × ${ACTS.length} acts)`);
  assert.equal(cells, PHASES.length * ACTS.length);
});

// Board #266 (temporary): the hidden entry shows the last RPC diagnostics as selectable text and copies them (266-2:
// the copy road is not yet seen working on the owner's phone, so the text is on the page too); 266-3 (14): its copy
// control comes BEFORE the text, the text newest first in the dialog's bounded block.
test('the G1 page shows the kept RPC diagnostics newest first after their copy control, and copies them (#266)', async (context) => {
  const s = stores();
  const records = [1, 2].map((n) => JSON.parse(JSON.stringify({ v: 1, why: 'timeout', refused: null, conn: 1, method: 'hub_post', postId: `cid-266-g1g${n}`, build: 'b', platform: 'browser', at: n, sealed: true, timeoutMs: 6000,
    written: null, timer: null, late: null, lateKind: null, lateCode: null, atWrite: null, atTimer: null, closed: null, pending: [],
    inbound: { frames: 0, textUnits: 0, binaryBytes: 0, largest: 0, largestKind: null, lastAgo: null }, lastRoundTripAgo: null, visibleAtTimer: null, visibility: [], online: [], link: null, longestGap: null, chip: null, attachments: null })));
  const copied: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { onclose: () => {}, deps: s.deps, canRun: false },
    modules: [{ loadNoise: async () => {}, keypair: () => new Uint8Array(64) }],
    setup(window) {
      window.localStorage.setItem('tmux_locale', 'en');
      window.localStorage.setItem('tmm.rpcDiag', JSON.stringify(records));
      Object.defineProperty(window.navigator, 'clipboard', { value: { writeText: async (v: string) => { copied.push(v); } }, configurable: true });
    },
  });
  try {
    for (let i = 0; i < 20; i++) await app.flush();
    const shown = app.document.querySelector('pre[data-diag]')!;
    assert.ok(shown.classList.contains('dlg-detail'), 'the dialog\'s bounded, scrolling block: no new form');
    const newestFirst = [...records].reverse().map((r) => JSON.stringify(r)).join('\n');
    assert.equal(shown.textContent, newestFirst, 'one JSON object a line, newest first');
    const button = [...app.document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === 'Copy diagnostic')!;
    assert.ok(button, 'the copy control');
    assert.ok(button.compareDocumentPosition(shown) & app.window.Node.DOCUMENT_POSITION_FOLLOWING, 'the control comes before its text');
    button.click();
    for (let i = 0; i < 10; i++) await app.flush();
    assert.deepEqual(copied, [newestFirst]);
    assert.equal(button.textContent?.trim(), 'Copied', 'it answers the press');
  } finally { await app.close(); }
});
