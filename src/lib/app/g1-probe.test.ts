// Board #239 (G1, rulings 239-1 to 239-12): the probe's logic through its one owner (Probe), with the stores, the
// clock and the end faked. THE TABLE is generated on two axes (ruling 239-12 (a)): EVENTS a person or the page make
// at each phase, and FAULTS at each await point (every store read, write and delete, and the end call, each
// answering late, rejecting, or never). It states the count of DISTINCT scenarios; a cell that cannot occur is not
// generated. Then the verdicts and the text the owner copies.
import test from 'node:test';
import assert from 'node:assert/strict';
import { g1Words } from './g1-words.ts';
import { Probe, report, storageOf, wasmCell, type Phase, type ProbeDeps, type ProbePage, type Tally } from './g1-probe.ts';

type Mode = 'late' | 'reject' | 'never' | 'unparseable' | 'wrong-shape';
/** The modes a call can fail in: a store call answers late, rejects or never; a localStorage read (synchronous)
 * throws, or (the exclusion, the one localStorage value that is a record) holds text that does not parse or parses to
 * the wrong shape; the control is a plain id, so another string is an answer, not a fault. Nothing else is generated. */
const modesOf = (label: string): Mode[] => (label === 'local tmm-g1-excluded' ? ['reject', 'unparseable', 'wrong-shape'] : label.startsWith('local ') ? ['reject'] : ['late', 'reject', 'never']);
type Fault = { call: number; mode: Mode } | null;

/** A world: the stores, a clock with its own timers, every call numbered and labelled, the end's calls with what
 * held at each. An end that KILLS stops the world: no timer fires and nothing more runs (239-12 (c)); a hung end
 * (fault 'never') leaves the world running, so the code's own watch must fire. */
function world(fault: Fault = null, shared?: { idb: Map<string, unknown>; local: Map<string, string> }, durability = 'strict', valueDurability = durability) {
  const idb = shared?.idb ?? new Map<string, unknown>();
  const local = shared?.local ?? new Map<string, string>();
  const page: ProbePage = { owner: null };
  const calls: string[] = [];
  let clock = 0;
  let died = false;
  const timers: Array<{ at: number; r: () => void }> = [];
  const wait = (ms: number) => new Promise<void>((r) => { if (!died) timers.push({ at: clock + ms, r }); });
  let valueDone = -1;
  const ends: Array<{ afterComplete: number; phase: Phase; onScreen: boolean; visible: boolean }> = [];
  const state = { onScreen: true, visible: true, hooks: new Map<string, () => void>() };
  let probe!: Probe;
  /** One numbered call through the fault: late answers 3 s later, reject throws, never never answers. */
  const call = async <T>(label: string, body: () => T | Promise<T>): Promise<T> => {
    const n = calls.length;
    calls.push(label);
    if (label === 'end') ends.push({ afterComplete: clock - valueDone, phase: probe.phase, onScreen: state.onScreen, visible: state.visible });
    state.hooks.get(label)?.();
    if (fault && fault.call === n) {
      if (fault.mode === 'never') await new Promise(() => {});
      if (fault.mode === 'late') await wait(3_000);
      if (fault.mode === 'reject') throw Object.assign(new Error(`${label} refused`), { name: 'InjectedError' });
    }
    return body();
  };
  /** A numbered synchronous call (a localStorage read). */
  const callSync = <T>(label: string, body: () => T): T | string => {
    const n = calls.length;
    calls.push(label);
    if (fault && fault.call === n) {
      if (fault.mode === 'reject') throw Object.assign(new Error(`${label} refused`), { name: 'InjectedError' });
      if (fault.mode === 'unparseable') return '{not json';
      if (fault.mode === 'wrong-shape') return '{"x":1}';
    }
    return body();
  };
  const deps: ProbeDeps = {
    idbGet: (k) => call(`get ${k}`, () => idb.get(k) ?? null),
    // Each put answers with ITS transaction's reported durability; a function value is made from it.
    idbPut: (k, v) => call(`put ${k}`, () => {
      const said = k === 'value' ? valueDurability : durability;
      idb.set(k, structuredClone(typeof v === 'function' ? (v as (d: string) => unknown)(said) : v));
      if (k === 'value') valueDone = clock;
      return said;
    }),
    idbDelete: (k) => call(`delete ${k}`, () => { idb.delete(k); }),
    localGet: (k) => callSync(`local ${k}`, () => local.get(k) ?? null) as string | null,
    localSet: (k, v) => { local.set(k, v); },
    localRemove: (k) => { local.delete(k); },
    now: () => clock,
    wait,
    end: () => call('end', async () => {
      state.hooks.get('ended')?.();
      died = true;
      timers.length = 0;
      await new Promise(() => {});
    }),
    id: () => 'this-run',
  };
  probe = new Probe(deps, () => {}, page);
  const settle = async () => { for (let i = 0; i < 40; i++) await new Promise((r) => setImmediate(r)); };
  /** Run the clock until `until` holds or nothing is left to run. */
  async function run(until: () => boolean = () => false) {
    for (let i = 0; i < 400; i++) {
      await settle();
      if (until() || died || !timers.length) return;
      timers.sort((a, b) => a.at - b.at);
      const t = timers.shift()!;
      clock = t.at;
      t.r();
    }
  }
  return { idb, local, calls, deps, probe, page, ends, state, run, settle, get died() { return died; } };
}

const NOT_COUNTED = ['aborted', 'cancelled', 'late', 'failed', 'not-ended'];
const EVENTS = ['start', 'close', 'back', 'hidden', 'pagehide', 'unmount', 'second-dialog'] as const;
/** Where an event can meet the run: 'writing' is while the value's write is pending, 'clearing' during an
 * excluded run's clearing (239-12 (d)). */
const AT = ['idle', 'folding', 'marker', 'waiting', 'writing', 'written', 'ending', 'clearing'] as const;
const ctx = { build: 'b', platform: 'android' as const, origin: 'o', secure: true, subtle: true, ua: 'u', storage: { present: false as const }, wasm: 'w' };

type Scenario = { name: string; at?: typeof AT[number]; event?: typeof EVENTS[number]; fault: Fault; exclude?: boolean };

/** One scenario: an earlier run's residue on disk, an open, a Start, the event or the fault, then quiescence and a
 * fault-free reopen; the invariants on everything the world saw. */
async function play(sc: Scenario) {
  const w = world(sc.fault);
  w.idb.set('marker', { run: 1, id: 'old' }); w.idb.set('value', { run: 1, id: 'old' });
  let other: Probe | null = null;
  let met = false;
  const inject = () => {
    met = true;
    const e = sc.event;
    if (e === 'start') void w.probe.start();
    if (e === 'close' || e === 'back') { if (w.probe.canClose()) w.probe.gone(); }
    if (e === 'hidden' || e === 'pagehide') { w.state.visible = false; w.probe.hidden(); }
    if (e === 'unmount') { w.state.onScreen = false; w.probe.gone(); }
    if (e === 'second-dialog') { other = new Probe(w.deps, () => {}, w.page); void other.open(); void other.start(); }
  };
  const exclude = () => { w.state.visible = false; w.probe.hidden(); };
  if (sc.at === 'writing') w.state.hooks.set('put value', inject);
  if (sc.at === 'ending') w.state.hooks.set('ended', inject);
  if (sc.at === 'clearing') w.state.hooks.set('put excluded', inject);
  const opened = w.probe.open();
  if (sc.at === 'folding') { inject(); w.state.visible = true; }
  await w.run(() => w.probe.phase === 'idle'); await opened;
  if (sc.at === 'idle') { inject(); w.state.visible = true; }
  const startedOnScreen = w.state.onScreen;
  void w.probe.start();
  if (sc.at === 'marker' && w.probe.phase === 'marker') inject();
  if (sc.at === 'waiting' || sc.at === 'written') { await w.run(() => w.probe.phase === sc.at); if (w.probe.phase === sc.at) inject(); }
  if (sc.exclude) { await w.run(() => w.probe.phase === 'written'); if (w.probe.phase === 'written') exclude(); }
  await w.run();
  return { w, other, met, startedOnScreen };
}

function check(sc: Scenario, r: Awaited<ReturnType<typeof play>>) {
  const { w } = r;
  const what = sc.name;
  assert.ok(w.calls.filter((c) => c === 'put marker').length <= 1, `${what}: one marker`);
  for (const e of w.ends) {
    assert.equal(e.phase, 'ending', `${what}: the end only from 'written'`);
    assert.ok(e.onScreen && e.visible && e.afterComplete <= 1050, `${what}: the end only on screen, visible, <= 1,050 ms (${JSON.stringify(e)})`);
  }
  if (r.other && sc.at !== 'idle') {
    const o = r.other as Probe;
    assert.equal(o.phase, 'idle', `${what}: a second dialog's probe never runs`);
    assert.equal(o.state.tally.runs.length, 0, `${what}: and never folds while a run is in flight`);
  }
  const started = w.calls.includes('put marker');
  if (w.died) {
    assert.equal(w.ends.length, 1, `${what}: died at its one end`);
  } else {
    assert.equal(w.probe.phase, 'idle', `${what}: the operation is over (calls: ${w.calls.join(', ')})`);
    assert.equal(w.probe.canClose(), true, `${what}: Close and Back act again`);
  }
  return started;
}

/** Ruling 239-15 (4) over every trace: every run that ended the app is in exactly one count of the first summary
 * line, a run whose value is gone is lost or lost-or-cut-short, and the sentence is absent when those are above 0. */
function totality(what: string, tally: Tally, _idb: Map<string, unknown>) {
  const text = report(tally, ctx);
  const ended = tally.runs.filter((r) => !NOT_COUNTED.includes(r.strict));
  const line = /^runs (\d+): survived (\d+), could-not-show (\d+), lost (\d+), lost-or-cut-short (\d+)$/mu.exec(text);
  if (!ended.length) { assert.match(text, /^runs 0: no run has ended the app yet$/mu, what); return; }
  assert.ok(line, `${what}: the first line\n${text}`);
  const [n, a, b, c, d] = line!.slice(1).map(Number) as [number, number, number, number, number];
  assert.equal(n, ended.length, `${what}: every ended run counted`);
  assert.equal(a + b + c + d, n, `${what}: in exactly one count`);
  for (const r of ended) if (r.strict === 'lost' || r.strict === 'lost-or-cut-short') assert.ok(c + d > 0, `${what}: a gone value is a loss`);
  if (c + d > 0) assert.doesNotMatch(text, /no run on this device could show a loss/u, what);
  // Ruling 239-16: every statement about durability names its source or is a count of runs.
  for (const l of text.split('\n').filter((x) => /durability/u.test(x))) {
    assert.ok(/^G1 probe · /u.test(l) || /^of these, durability=strict reported: survived \d+, could-not-show \d+, lost \d+, lost-or-cut-short \d+$/u.test(l)
      || /durability=[^ ]+ \((the value's transaction|the marker's transaction; the value's record is gone)\)/u.test(l) || /durability=not reported/u.test(l), `${what}: a durability statement without its source: ${l}`);
  }
}

async function reopened(r: Awaited<ReturnType<typeof play>>) {
  const next = world(null, { idb: r.w.idb, local: r.w.local });
  const o = next.probe.open(); await next.run(); await o;
  return next.probe;
}

test('THE TABLE (rulings 239-10 (E), 239-11, 239-12): events at every phase and faults at every await point', async () => {
  const scenarios: Scenario[] = [];
  for (const at of AT) for (const event of EVENTS) scenarios.push({ name: `${at} × ${event}`, at, event, fault: null, exclude: at === 'clearing' });
  // The fault axis: each numbered call of two traces (a run that ends the app; a run excluded after its write,
  // whose clearing is then on the trace), each in three modes. Calls the two traces share are generated once.
  const traceOf = async (exclude: boolean) => (await play({ name: 'trace', fault: null, exclude })).w.calls;
  const ended = await traceOf(false);
  const excluded = await traceOf(true);
  const shared = ended.findIndex((c, i) => excluded[i] !== c);
  for (const [trace, from, label] of [[ended, 0, 'ends'], [excluded, shared, 'excluded']] as const) {
    for (let i = from; i < trace.length; i++) for (const mode of modesOf(trace[i]!)) {
      scenarios.push({ name: `${label}: #${i} ${trace[i]} ${mode}`, fault: { call: i, mode }, exclude: label === 'excluded' });
    }
  }
  const names = new Set(scenarios.map((s) => s.name));
  assert.equal(names.size, scenarios.length, 'every scenario is distinct');
  let met = 0;
  const missed: string[] = [];
  for (const sc of scenarios) {
    const r = await play(sc);
    const started = check(sc, r);
    if (sc.event) { if (r.met) met++; else missed.push(sc.name); }
    // The reopen, fault-free: exactly the earlier run's entry plus this run's one (239-12 (b)).
    const p = await reopened(r);
    const runs = p.state.tally.runs;
    assert.deepEqual(runs.filter((x) => x.run === 1).map((x) => x.strict), ['survived'], `${sc.name}: the earlier run once`);
    const ours = runs.filter((x) => x.run === 2);
    // A run that failed before its marker may leave its one 'failed before its write' line, never a result.
    if (!started) { assert.ok(ours.length <= 1 && ours.every((x) => NOT_COUNTED.includes(x.strict)), `${sc.name}: no run, no result (${JSON.stringify(ours)})`); continue; }
    assert.equal(runs.length, 2, `${sc.name}: exactly two entries (${JSON.stringify(runs)})`);
    // Ended: a result, or, when the kill came after the watch had already named it END FAILED (an end call that
    // answers late), that line: never more than the run observed.
    if (r.w.died) assert.ok(!NOT_COUNTED.includes(ours[0]!.strict) || (ours[0]!.strict === 'not-ended' && sc.fault?.mode === 'late'), `${sc.name}: a run that ended the app is a result (${JSON.stringify(ours)})`);
    else {
      const unrecorded = r.w.probe.state.unrecorded.includes(2);
      if (!unrecorded) assert.ok(NOT_COUNTED.includes(ours[0]!.strict), `${sc.name}: a run that did not end the app is never counted (${JSON.stringify(ours)})`);
      else assert.match(report(r.w.probe.state.tally, { ...ctx, unrecorded: r.w.probe.state.unrecorded }), /this run could not be recorded as excluded; do not count run 2/u, `${sc.name}: said`);
      for (const k of ['marker', 'value', 'ack', 'excluded']) assert.equal(r.w.idb.get(k) !== undefined && p.state.tally.runs.length !== 2, false, `${sc.name}: ${k}`);
    }
    totality(sc.name, p.state.tally, r.w.idb);
  }
  // THE THIRD TRACE (ruling 239-14 (b)): the REOPEN's fold, the one that prints the result line, on the same fault
  // axis, after a run that ENDED the app and after one that was EXCLUDED with its clearing failed (both vetoes and
  // its residue on disk). Per cell: a run is counted only if every read it needed answered; a faulted read leaves the
  // tally and every record as they were, and a later fault-free open then folds it once.
  let reopenCells = 0;
  for (const base of ['ended', 'excluded'] as const) {
    const prepare = async () => {
      const w = world();
      if (base === 'excluded') { const del = w.deps.idbDelete; w.deps.idbDelete = (k) => (k === 'excluded' ? del(k) : Promise.reject(new Error('read-only'))); }
      void w.probe.start();
      if (base === 'excluded') { await w.run(() => w.probe.phase === 'written'); w.probe.hidden(); }
      await w.run();
      return { idb: new Map(w.idb), local: new Map(w.local), dead: w.died };
    };
    const disk = await prepare();
    const free = world(null, { idb: new Map(disk.idb), local: new Map(disk.local) });
    const fo = free.probe.open(); await free.run(); await fo;
    const want = free.probe.state.tally.runs;
    assert.equal(want.length, 1, `${base}: the fault-free reopen folds the run once`);
    assert.equal(NOT_COUNTED.includes(want[0]!.strict), base === 'excluded', `${base}: the veto holds in the fault-free reopen`);
    for (let i = 0; i < free.calls.length; i++) for (const mode of modesOf(free.calls[i]!)) {
      const before = { idb: new Map(disk.idb), local: new Map(disk.local) };
      const r = world({ call: i, mode }, { idb: new Map(disk.idb), local: new Map(disk.local) });
      const o = r.probe.open(); await r.run(); await o;
      const what = `reopen of the ${base} run: #${i} ${free.calls[i]} ${mode}`;
      const reads = /^(get |local )/u.test(free.calls[i]!);
      const runs = r.probe.state.tally.runs;
      if (mode === 'late' || !reads) {
        // A late answer, or a failed WRITE of the fold after every read answered: never a different verdict.
        for (const x of runs) assert.ok(x.strict === want[0]!.strict, `${what}: the verdict the store's answers give (${JSON.stringify(runs)})`);
        totality(what, r.probe.state.tally, r.idb);
      } else {
        assert.ok(r.probe.state.unreadable.length > 0 || r.probe.state.runError !== undefined, `${what}: said unreadable`);
        // The tally itself unreadable: nothing shown; otherwise exactly what it already held.
        assert.deepEqual(runs, r.probe.state.runError !== undefined ? [] : ((disk.idb.get('tally') as Tally | undefined)?.runs ?? []), `${what}: nothing counted or listed beyond what the tally already held`);
        assert.deepEqual([...r.idb.entries()].filter(([k]) => k !== 'tally'), [...before.idb.entries()].filter(([k]) => k !== 'tally'), `${what}: nothing cleared`);
        const again = world(null, { idb: r.idb, local: r.local });
        const ao = again.probe.open(); await again.run(); await ao;
        assert.deepEqual(again.probe.state.tally.runs.map((x) => x.strict), want.map((x) => x.strict), `${what}: a later open folds it once`);
      }
      reopenCells++;
    }
  }
  const killed = await killTook();
  console.log(`[g1-table] ${scenarios.length + reopenCells + killed} distinct scenarios: ${AT.length} places × ${EVENTS.length} events = ${AT.length * EVENTS.length} (the event met its place in ${met}); ${scenarios.length - AT.length * EVENTS.length} faults in the first life (${ended.length} calls of a run that ends the app, ${excluded.length - shared} more of one excluded after its write; a store call late, rejecting or never, a localStorage read throwing, unparseable or the wrong shape); ${reopenCells} faults in the reopen's fold (after an ended run and after an excluded one); ${killed} subsets of value, ack and control the kill took`);
  assert.deepEqual(missed, [], 'every event met its place');
});

/** The number of the first call labelled `label` in a plain run (no residue, no open). */
async function callOf(label: string): Promise<number> {
  const w = world();
  void w.probe.start(); await w.run();
  return w.calls.indexOf(label);
}

test('a dead process and a hung call are told apart (239-12 (c)), and the watch starts at the call (239-11 (1))', async () => {
  // Killed: nothing runs after the end, every record stays for the reopen, which counts it.
  let w = world();
  void w.probe.start(); await w.run();
  assert.ok(w.died);
  assert.equal(w.probe.phase, 'ending', 'nothing ran after the kill');
  // Hung: the end never settles and the app lives; 2 s after the CALL it is END FAILED.
  w = world({ call: await callOf('end'), mode: 'never' });
  void w.probe.start(); await w.run();
  assert.equal(w.died, false);
  const run = w.probe.state.tally.runs.at(-1)!;
  assert.deepEqual([run.strict, run.at, run.error], ['not-ended', 'at its end', 'this code still runs 2 s after the end\'s call']);
});

test('an exclusion survives a store that fails (239-11 (2)) and each line says where the run stopped (239-11 (3))', async () => {
  // A rejecting end, then deletes that reject: the exclusion is in both stores, a reopen lists it once, never as survived.
  const end = await callOf('end');
  let w = world({ call: end, mode: 'reject' });
  const realDelete = w.deps.idbDelete;
  w.deps.idbDelete = async () => { throw new Error('the store is read-only'); };
  void w.probe.start(); await w.run();
  w.deps.idbDelete = realDelete;
  assert.ok(w.idb.get('excluded') && w.local.get('tmm-g1-excluded'), 'the decision is in both stores');
  const next = world(null, { idb: w.idb, local: w.local });
  const o = next.probe.open(); await next.run(); await o;
  assert.deepEqual(next.probe.state.tally.runs.map((r) => r.strict), ['not-ended']);
  // A marker write that fails: 'failed before its write'.
  w = world({ call: await callOf('put marker'), mode: 'reject' });
  void w.probe.start(); await w.run();
  assert.match(report(w.probe.state.tally, ctx), /^run 1: failed before its write: InjectedError: put marker refused \(not counted\)$/mu);
  // Neither store takes the exclusion: the dialog and the text say so.
  w = world({ call: end, mode: 'reject' });
  const put = w.deps.idbPut;
  const set = w.deps.localSet;
  w.deps.localSet = (k, v) => { if (k === 'tmm-g1-excluded') throw new Error('full'); set(k, v); };
  w.deps.idbPut = (k, v) => (k === 'excluded' || k === 'tally' ? Promise.reject(new Error('full')) : put(k, v));
  w.deps.idbDelete = () => Promise.reject(new Error('read-only'));
  void w.probe.start(); await w.run();
  assert.deepEqual(w.probe.state.unrecorded, [1]);
  assert.match(report(w.probe.state.tally, { ...ctx, unrecorded: w.probe.state.unrecorded }), /^this run could not be recorded as excluded; do not count run 1$/mu);
});

test('strict is what the VALUE transaction reported (239-11 (4), 239-13 (3)): never a sample, never the marker\'s', async () => {
  for (const [marker, value, want] of [['strict', 'strict', 'of these, durability=strict reported: survived 0, could-not-show 1'], ['strict', 'default', 'runs 1: survived 0, could-not-show 1, lost 0, lost-or-cut-short 0\nof these, durability=strict reported: survived 0, could-not-show 0'], ['strict', 'not reported', 'of these, durability=strict reported: survived 0, could-not-show 0']] as const) {
    const w = world(null, undefined, marker, value);
    void w.probe.start(); await w.run();
    const next = world(null, { idb: w.idb, local: w.local });
    const o = next.probe.open(); await next.run(); await o;
    const text = report(next.probe.state.tally, ctx);
    assert.match(text, new RegExp(`durability=${value}`, 'u'), `the value's own, not the marker's ${marker}`);
    assert.ok(text.includes(want), `${value}: ${text}`);
  }
});

test('the place a line names comes from the phase (239-13 (1)): a value write that rejects is DURING its write', async () => {
  const w = world({ call: await callOf('put value'), mode: 'reject' });
  void w.probe.start(); await w.run();
  assert.match(report(w.probe.state.tally, ctx), /^run 1: failed during its write: InjectedError: put value refused \(not counted\)$/mu);
});

test('an unreadable veto is not an absent veto, in either store (239-13 (2), 239-14 (a))', async () => {
  for (const [store, garbage] of [['local', '{not json'], ['local', '{"x":1}'], ['idb', { x: 1 }]] as const) {
    const w = world();
    w.idb.set('marker', { run: 1, id: 'r' }); w.idb.set('value', { run: 1, id: 'r', durability: 'strict' });
    if (store === 'local') w.local.set('tmm-g1-excluded', garbage as string); else w.idb.set('excluded', garbage);
    const o = w.probe.open(); await w.run(); await o;
    assert.deepEqual(w.probe.state.tally.runs, [], `${store} ${JSON.stringify(garbage)}: nothing counted`);
    assert.ok(w.idb.get('marker'), 'nothing cleared');
    assert.match(report(w.probe.state.tally, { ...ctx, unreadable: w.probe.state.unreadable }), new RegExp(`^unreadable: the ${store === 'local' ? 'localStorage' : 'IndexedDB'} exclusion .*\\(not counted\\)$\n[\\s\\S]*1 run could not be read on this open`, 'mu'));
    assert.equal(await w.probe.start(), false, 'no run over records that could not be read');
  }
});

test('a cell that has not answered is a line (239-11 (5)): persist never answers, the report holds wasm and says so', async () => {
  let fire = () => {};
  const wait = () => new Promise<void>((r) => { fire = r; });
  const nav = { storage: { persisted: async () => false, persist: () => new Promise<boolean>(() => {}), estimate: async () => ({ quota: 2 ** 21 }) } } as unknown as Navigator;
  const pending = storageOf(nav, wait);
  assert.match(report({ runs: [] }, { ...ctx, storage: { state: 'pending' }, wasm: 'loaded in 3ms, key pair made (64 bytes)' }), /^persist: pending$/mu);
  await new Promise((r) => setImmediate(r)); fire();
  const cell = await pending;
  const text = report({ runs: [] }, { ...ctx, storage: cell, wasm: 'loaded in 3ms, key pair made (64 bytes)' });
  assert.match(text, /^persist: no answer in 3 s$/mu);
  assert.match(text, /^wasm: loaded in 3ms/mu);
});

test('at the next open each stored state has its verdict (rulings 239-5, 239-6), and a run is folded once', async () => {
  const cases: Array<[boolean, boolean, boolean, string]> = [
    [true, true, true, 'survived'], [true, false, false, 'survived'],
    [false, true, false, 'lost'], [false, false, true, 'lost'], [false, true, true, 'lost'],
    [false, false, false, 'lost-or-cut-short'],
  ];
  for (const [value, control, ack, want] of cases) {
    const w = world();
    void w.probe.start(); await w.run();
    if (!value) w.idb.delete('value');
    if (!ack) w.idb.delete('ack');
    if (!control) w.local.delete('tmm-g1-control');
    const next = world(null, { idb: w.idb, local: w.local });
    let o = next.probe.open(); await next.run(); await o;
    assert.deepEqual(next.probe.state.tally.runs.map((r) => [r.strict, r.control]), [[want, control ? 'survived' : 'lost']], `value=${value} control=${control} ack=${ack}`);
    o = next.probe.open(); await next.run(); await o;
    assert.equal(next.probe.state.tally.runs.length, 1, 'folded once');
  }
});

test('the copied text is fixed English tokens: the tally, the control rule, the Mac limit, and nothing else of the device', () => {
  const tally: Tally = { runs: [
    { run: 1, strict: 'survived', control: 'lost', ackMs: 7, durability: 'strict' },
    { run: 2, strict: 'survived', control: 'survived', ackMs: 9, durability: 'strict' },
    { run: 3, strict: 'lost-or-cut-short', control: 'lost', ackMs: null, durability: 'strict' },
    { run: 4, strict: 'lost', control: 'survived', ackMs: null, durability: 'strict' },
    { run: 5, strict: 'aborted', why: 'left', at: 'before its write', control: null, ackMs: null },
    { run: 6, strict: 'cancelled', at: 'after its write', control: null, ackMs: null },
    { run: 7, strict: 'late', at: 'after its write', lateMs: 1300, control: null, ackMs: null },
    { run: 8, strict: 'failed', at: 'before its write', error: 'Timeout: no answer in 5 s', control: null, ackMs: null },
    { run: 9, strict: 'not-ended', at: 'at its end', error: 'this code still runs 2 s after the end\'s call', control: null, ackMs: null },
    { run: 10, strict: 'survived', control: 'lost', ackMs: 5, durability: 'default' },
  ] };
  const ctx = { build: 'v2.0.0 · fbc15072', platform: 'mac' as const, origin: 'tauri://localhost', secure: true, subtle: true, ua: 'UA',
    storage: { present: true, before: 'false', persist: 'granted', after: 'true', quotaMb: 512 } as const, wasm: 'loaded in 12ms, key pair made (64 bytes)' };
  assert.equal(report(tally, ctx), [
    'G1 probe · v2.0.0 · fbc15072 · mac · times are those of the end\'s CALL; the process dies some ms later, unmeasured from inside · this probe assumes the store answers truthfully; where it reported an error the run is marked · only the runs of \'of these, durability=strict reported\' are evidence about strict; that a transaction reports strict says the engine took the option, not that it flushed',
    'origin tauri://localhost · secure=true · subtle=true',
    'ua UA',
    'storage: navigator.storage=yes persisted-before=false persisted-after=true quota=512MB',
    'persist: granted',
    'wasm: loaded in 12ms, key pair made (64 bytes)',
    'run 1: strict=survived control=lost ack=7ms durability=strict (the value\'s transaction)',
    'run 2: strict=survived control=survived ack=9ms durability=strict (the value\'s transaction) · this run could not show a loss',
    'run 3: strict=lost-or-cut-short control=lost ack=unknown durability=strict (the value\'s transaction) · the value is gone and so are the control and the ack: lost, or the app went away during the wait; the probe cannot tell',
    'run 4: strict=lost control=survived ack=unknown durability=strict (the value\'s transaction)',
    'run 5: aborted before its write: the app left the front during the wait (not counted)',
    'run 6: cancelled after its write (not counted)',
    'run 7: late after its write: 1300 ms after complete (not counted)',
    'run 8: failed before its write: Timeout: no answer in 5 s (not counted)',
    "run 9: end failed at its end: this code still runs 2 s after the end's call (not counted)",
    'run 10: strict=survived control=lost ack=5ms durability=default (the value\'s transaction)',
    'runs 5: survived 2, could-not-show 1, lost 1, lost-or-cut-short 1',
    'of these, durability=strict reported: survived 1, could-not-show 1, lost 1, lost-or-cut-short 1',
    'mac: the app\'s process was ended; WebKit\'s storage process was not',
  ].join('\n'));
  // Ruling 239-7: three runs whose control survived every time are no evidence, and the text says so.
  const blind = report({ runs: [1, 2, 3].map((run) => ({ run, strict: 'survived' as const, control: 'survived' as const, ackMs: 6, durability: 'strict' })) }, ctx);
  assert.match(blind, /^runs 3: survived 0, could-not-show 3, lost 0, lost-or-cut-short 0\nof these, durability=strict reported: survived 0, could-not-show 3, lost 0, lost-or-cut-short 0\nno run on this device could show a loss$/mu);
  assert.doesNotMatch(report(tally, ctx), /no run on this device/u);
  const phone = report({ runs: [] }, { ...ctx, platform: 'android', storage: { present: false } });
  assert.match(phone, /storage: navigator\.storage=no/u);
  assert.match(phone, /runs 0: no run has ended the app yet/u);
  assert.doesNotMatch(phone, /mac:/u);
});

test('the WASM cell loads, makes one key pair and zeroes it, or names the error', async () => {
  let t = 0;
  const kp = new Uint8Array(64).fill(7);
  assert.equal(await wasmCell(async () => { t += 12; }, () => kp, () => t), 'loaded in 12ms, key pair made (64 bytes)');
  assert.ok(kp.every((b) => b === 0), 'the key pair is zeroed, never shown');
  const csp = Object.assign(new Error("WebAssembly.instantiate(): Refused to compile: 'unsafe-eval' is not an allowed source"), { name: 'CompileError' });
  assert.equal(await wasmCell(async () => { throw csp; }, () => kp, () => 0), "failed: CompileError: WebAssembly.instantiate(): Refused to compile: 'unsafe-eval' is not an allowed source");
});

test('the probe\'s words are complete in both languages (they live beside it, not in i18n.svelte.ts)', () => {
  assert.deepEqual(Object.keys(g1Words.zh).sort(), Object.keys(g1Words.en).sort());
  for (const v of [...Object.values(g1Words.en), ...Object.values(g1Words.zh)]) assert.ok(v.length > 0);
});

test('the persist cell says what happened and never stops the report (ruling 239-8 (4))', async () => {
  const nav = (storage: unknown) => ({ storage }) as unknown as Navigator;
  const base = { persisted: async () => false, estimate: async () => ({ quota: 2 ** 21 }) };
  assert.equal((await storageOf(nav({ ...base, persist: async () => true })) as { persist: string }).persist, 'granted');
  assert.equal((await storageOf(nav({ ...base, persist: async () => false })) as { persist: string }).persist, 'denied');
  assert.equal((await storageOf(nav({ ...base, persist: async () => { throw Object.assign(new Error('not allowed'), { name: 'NotAllowedError' }); } })) as { persist: string }).persist, 'failed: NotAllowedError: not allowed');
  const none = await storageOf(nav({ ...base }));
  assert.equal((none as { persist: string }).persist, 'no such method');
  const text = report({ runs: [] }, { build: 'b', platform: 'android', origin: 'o', secure: true, subtle: true, ua: 'u', storage: none, wasm: 'loaded in 3ms, key pair made (64 bytes)' });
  assert.match(text, /^persist: no such method$/mu);
  assert.match(text, /^wasm: loaded in 3ms/mu);
  assert.equal((await storageOf(nav(undefined))).present, false);
});

test('ruling 239-10 (D): \'no run on this device could show a loss\' only when every other count is 0', () => {
  const ctx = { build: 'b', platform: 'android' as const, origin: 'o', secure: true, subtle: true, ua: 'u', storage: { present: false as const }, wasm: 'w' };
  const blind = { run: 1, strict: 'survived' as const, control: 'survived' as const, ackMs: 5, durability: 'strict' };
  assert.match(report({ runs: [blind] }, ctx), /no run on this device could show a loss/u);
  for (const other of [{ run: 2, strict: 'lost' as const, control: 'survived' as const, ackMs: null, durability: 'strict' }, { run: 2, strict: 'lost-or-cut-short' as const, control: 'lost' as const, ackMs: null, durability: 'strict' }, { run: 2, strict: 'survived' as const, control: 'lost' as const, ackMs: 4, durability: 'strict' }]) {
    assert.doesNotMatch(report({ runs: [blind, other] }, ctx), /no run on this device could show a loss/u, other.strict);
  }
});

test('ruling 239-15 (TOTALITY), the reviewer\'s two runs on the SUMMARY text: a real loss is counted, under strict by the marker\'s report', async () => {
  // One run where value and control both survived; one where a loss took the value, the ack and the control.
  const w = world();
  void w.probe.start(); await w.run();
  let next = world(null, { idb: w.idb, local: w.local });
  let o = next.probe.open(); await next.run(); await o;
  const w2 = world(null, { idb: w.idb, local: w.local });
  void w2.probe.start(); await w2.run();
  for (const k of ['value', 'ack']) w2.idb.delete(k);
  w2.local.delete('tmm-g1-control');
  next = world(null, { idb: w2.idb, local: w2.local });
  o = next.probe.open(); await next.run(); await o;
  const text = report(next.probe.state.tally, ctx);
  assert.match(text, /^run 2: strict=lost-or-cut-short control=lost ack=unknown durability=strict \(the marker's transaction; the value's record is gone\)/mu);
  assert.match(text, /^runs 2: survived 0, could-not-show 1, lost 0, lost-or-cut-short 1$/mu);
  assert.match(text, /^of these, durability=strict reported: survived 0, could-not-show 1, lost 0, lost-or-cut-short 1$/mu);
  assert.doesNotMatch(text, /no run on this device could show a loss/u);
});

/** WHAT THE KILL TOOK (ruling 239-17): at the reopen of a run that ended the app, each of the 8 subsets of {value,
 * ack, control} missing, through the totality invariants and against its exact two summary lines and its run line
 * with the durability's source. Answers the number of cells. */
async function killTook(): Promise<number> {
  // [gone, the first summary line's counts survived/could-not-show/lost/lost-or-cut-short, the durability's source]
  const cases: Array<[string[], [number, number, number, number], string]> = [
    [[], [0, 1, 0, 0], "the value's"],
    [['value'], [0, 0, 1, 0], "the value's"], // the ack carries the value's report
    [['ack'], [0, 1, 0, 0], "the value's"],
    [['control'], [1, 0, 0, 0], "the value's"],
    [['value', 'ack'], [0, 0, 1, 0], "the marker's"],
    [['value', 'control'], [0, 0, 1, 0], "the value's"],
    [['ack', 'control'], [1, 0, 0, 0], "the value's"],
    [['value', 'ack', 'control'], [0, 0, 0, 1], "the marker's"],
  ];
  for (const [gone, [a, b, c, d], source] of cases) {
    const w = world();
    void w.probe.start(); await w.run();
    assert.ok(w.died);
    for (const k of gone) { if (k === 'control') w.local.delete('tmm-g1-control'); else w.idb.delete(k); }
    const next = world(null, { idb: w.idb, local: w.local });
    const o = next.probe.open(); await next.run(); await o;
    const text = report(next.probe.state.tally, ctx);
    const what = `gone: ${gone.join(', ') || 'nothing'}`;
    assert.match(text, new RegExp(`^runs 1: survived ${a}, could-not-show ${b}, lost ${c}, lost-or-cut-short ${d}$`, 'mu'), `${what}\n${text}`);
    assert.match(text, new RegExp(`^of these, durability=strict reported: survived ${a}, could-not-show ${b}, lost ${c}, lost-or-cut-short ${d}$`, 'mu'), what);
    assert.ok(text.includes(source === "the marker's" ? "(the marker's transaction; the value's record is gone)" : "(the value's transaction)"), `${what}: ${source}`);
    if (c + d > 0) assert.doesNotMatch(text, /no run on this device could show a loss/u, what);
    else if (b > 0) assert.match(text, /no run on this device could show a loss/u, what);
    totality(what, next.probe.state.tally, w.idb);
    const verdict = d ? 'lost-or-cut-short' : c ? 'lost' : 'survived';
    const control = gone.includes('control') ? 'lost' : 'survived';
    const ack = gone.includes('ack') ? 'unknown' : '0ms';
    assert.match(text, new RegExp(`^run 1: strict=${verdict} control=${control} ack=${ack} durability=strict \\(${source === "the marker's" ? "the marker's transaction; the value's record is gone" : "the value's transaction"}\\)`, 'mu'), `${what}: its run line\n${text}`);
  }
  return cases.length;
}
