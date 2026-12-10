// Board #239 (G1, rulings 239-1 to 239-12): a probe for the owner's phone and Mac app, removed whole after the gate
// (the plan's G1 row). It asks three things the host cannot: does an IndexedDB 'strict' write survive the app's
// abrupt end 1 s after 'complete'; does the Noise module load under the app's CSP; is navigator.storage.persist()
// granted. A run writes a MARKER, waits 10 s, then at one moment a CONTROL value to localStorage and the VALUE to
// IndexedDB; 1 s after the value's 'complete' the app ends its own process. ONE owner, the Probe class, holds the
// one phase (ruling 239-10). The next open reads all three (rulings 239-5, 239-6): survived / lost (the write was
// reached: the control or the ack is there) / lost-or-cut-short (only the marker: the probe cannot tell), each
// counted on its own, and only for runs whose transactions REPORTED strict durability (ruling 239-11 (4)). The
// control is also what makes a loss visible (on the host localStorage lost such a value in 16 of 16 runs, plan
// § 3.1): a run where both survived could not show a loss and says so. Every run that did not end the app is named
// and never counted; its exclusion is written to both stores BEFORE its records are cleared (ruling 239-11 (2)).
// The text the owner copies is fixed English tokens; it holds no key, token or address beyond the origin.

export interface ProbeDeps {
  idbGet(key: string): Promise<unknown>;
  /** Resolves at the transaction's 'complete' (durability 'strict' asked) with the durability THAT transaction
   * reports ('not reported' when it has none). A function value is called with that durability to make the record,
   * so a record can carry its own transaction's report (ruling 239-13 (3)). */
  idbPut(key: string, value: unknown): Promise<string>;
  idbDelete(key: string): Promise<void>;
  localGet(key: string): string | null;
  localSet(key: string, value: string): void;
  localRemove(key: string): void;
  now(): number;
  wait(ms: number): Promise<void>;
  /** Ends the app's own process at once (the gui build's command, called by the dialog). */
  end(): Promise<void>;
  id(): string;
}

/** What a run did, each counted on its own (rulings 239-5 (a), 239-6, 239-11):
 *  - `survived`: the value is there; `lost`: gone, and the control or the ack is there (the write was reached);
 *    `lost-or-cut-short`: gone, and neither is there (the probe cannot tell);
 *  - not counted, each with the phase it stopped in (`at`): `aborted` (the app left the front, or the dialog was
 *    closed, during the wait), `cancelled` (the same after the write), `late` (the end would have come later than
 *    1,050 ms after complete; it is not made), `failed` (a store call failed or did not answer; `error`),
 *    `not-ended` (END FAILED: the call rejected, or this code still runs 2 s after the call; `error`). */
export type Strict = 'survived' | 'lost' | 'lost-or-cut-short' | 'aborted' | 'cancelled' | 'late' | 'failed' | 'not-ended';
export type Outcome = 'survived' | 'lost';
export type StoppedAt = 'before its write' | 'during its write' | 'after its write' | 'at its end';
export interface Run {
  run: number; strict: Strict; why?: 'left' | 'closed'; lateMs?: number; error?: string; at?: StoppedAt;
  control: Outcome | null; ackMs: number | null; durability?: string;
  /** 'marker': the value and the ack are gone, so the durability printed is the marker's own transaction's. */
  durabilityOf?: 'marker';
}
export interface Tally { runs: Run[] }
const COUNTED: Strict[] = ['survived', 'lost', 'lost-or-cut-short'];

const CONTROL = 'tmm-g1-control';
/** The exclusion's second store (ruling 239-11 (2)); its first is the IndexedDB record 'excluded'. */
const EXCLUDED = 'tmm-g1-excluded';
const MARKER_WAIT_MS = 10_000;
const END_AFTER_MS = 1_000;
/** Later than this after the value's complete, the end is 'late' and not made (ruling 239-8 (1)). */
const LATE_AFTER_MS = 1_050;
/** The watch on the end, armed at its CALL (ruling 239-11 (1)). */
const END_FAILED_AFTER_MS = 2_000;
/** A store call that has not answered by then has failed (no operation waits for ever). */
const STORE_ANSWER_MS = 5_000;

type Stamp = { run: number; id: string; durability?: string };
const isStamp = (v: unknown): v is Stamp => typeof v === 'object' && v !== null && typeof (v as Stamp).id === 'string' && typeof (v as Stamp).run === 'number';
type Exclusion = Omit<Run, 'control' | 'ackMs'> & { id: string };
const isExclusion = (v: unknown): v is Exclusion => isStamp(v) && typeof (v as unknown as Exclusion).strict === 'string';

const describe = (e: unknown) => (e instanceof Error ? `${e.name}: ${e.message}` : String(e));

/** The deps with every store call bounded: one that does not answer in 5 s rejects. */
function bounded(d: ProbeDeps): ProbeDeps {
  const within = <T>(p: Promise<T>) => Promise.race([p, d.wait(STORE_ANSWER_MS).then(() => { throw Object.assign(new Error('no answer in 5 s'), { name: 'Timeout' }); })]);
  return {
    idbGet: (k) => within(d.idbGet(k)), idbPut: (k, v) => within(d.idbPut(k, v)), idbDelete: (k) => within(d.idbDelete(k)),
    localGet: (k) => d.localGet(k), localSet: (k, v) => d.localSet(k, v), localRemove: (k) => d.localRemove(k),
    now: () => d.now(), wait: (ms) => d.wait(ms), end: () => d.end(), id: () => d.id(),
  };
}

async function tallyOf(deps: ProbeDeps): Promise<Tally> {
  const t = await deps.idbGet('tally');
  return t && typeof t === 'object' && Array.isArray((t as Tally).runs) ? (t as Tally) : { runs: [] };
}

export type Phase = 'idle' | 'folding' | 'marker' | 'waiting' | 'writing' | 'written' | 'ending';

/** Where a run stopped, from the one phase variable (ruling 239-13 (1)): 'after its write' only after the value's
 * complete. */
const placeOf = (phase: Phase): StoppedAt => (phase === 'writing' ? 'during its write' : phase === 'written' ? 'after its write' : phase === 'ending' ? 'at its end' : 'before its write');

/** What the dialog shows besides the phase. `unrecorded`: runs whose exclusion no store took (ruling 239-11 (2)). */
export interface ProbeView { phase: Phase; tally: Tally; runError?: string; secondsLeft: number; last?: Strict; unrecorded: number[]; unreadable: string[] }

/** A page: where its one owner is kept (a probe whose operation is under way). A second dialog's probe does
 * nothing meanwhile. One per page by default; each test world passes its own. */
export interface ProbePage { owner: Probe | null }
const thisPage: ProbePage = { owner: null };

/**
 * THE probe (rulings 239-10, 239-11): ONE owner with ONE phase, taken synchronously before any await:
 * idle → folding (reading an earlier run into the tally on open) → idle → marker → waiting → written → ending.
 * Start, Close and Back act only when the phase is idle; a second Start, a Back during a pending read, a fold
 * during a run, all do nothing. The end is called only if, at that moment, the phase is 'written', the dialog is
 * on screen, the page is visible, and it is no later than 1,050 ms after the value's complete; a watch armed at the
 * call makes it END FAILED if this code still runs 2 s later. Every run that did not end the app first writes its
 * exclusion to BOTH stores, then clears its value, control and marker, and leaves ONE 'not counted' line with the
 * phase it stopped in; a later open skips any run either store names as excluded. Nothing that excludes a run is
 * written into the store under test just before a kill: an excluded run never reaches the kill.
 */
export class Probe {
  private page: ProbePage;
  private view: ProbeView = { phase: 'idle', tally: { runs: [] }, secondsLeft: 0, unrecorded: [], unreadable: [] };
  private onScreen = true;
  private left = false;
  private deps: ProbeDeps;
  private onChange: (v: ProbeView) => void;

  constructor(deps: ProbeDeps, onChange: (v: ProbeView) => void = () => {}, page: ProbePage = thisPage) {
    this.deps = bounded(deps);
    this.onChange = onChange;
    this.page = page;
  }

  get phase(): Phase { return this.view.phase; }
  get state(): ProbeView { return this.view; }

  private set(patch: Partial<ProbeView>) {
    this.view = { ...this.view, ...patch };
    this.page.owner = this.view.phase === 'idle' ? (this.page.owner === this ? null : this.page.owner) : this;
    this.onChange(this.view);
  }
  private free(): boolean { return this.view.phase === 'idle' && (this.page.owner === null || this.page.owner === this); }

  /** Close and Back: allowed only when idle (the dialog cannot be closed during an operation). */
  canClose(): boolean { return this.view.phase === 'idle'; }

  /** The page left the front (visibilitychange to hidden, pagehide). It stays left for the operation under way. */
  hidden(): void { if (this.view.phase !== 'idle') this.left = true; }

  /** The dialog is gone (closed or unmounted): no end is ever called after this. */
  gone(): void { this.onScreen = false; }

  /** On open: an earlier run's records into the tally, once, and only if every read answered (ruling 239-13 (2)). */
  async open(): Promise<void> {
    if (!this.free()) return;
    this.set({ phase: 'folding' });
    try {
      const { tally, unreadable } = await fold(this.deps);
      this.set({ tally, unreadable, runError: undefined });
    } catch (e) {
      this.set({ runError: describe(e) });
    } finally {
      this.set({ phase: 'idle' });
    }
  }

  /** One run. Returns false (and touches nothing) unless idle, and unless the last open read the earlier run:
   * a run must never overwrite records an open could not fold (the table's fault at the fold's first read). */
  start(): Promise<boolean> {
    if (!this.free() || !this.onScreen || this.view.runError !== undefined || this.view.unreadable.length) return Promise.resolve(false);
    this.left = false;
    this.set({ phase: 'marker', last: undefined });
    return this.run().then(() => true);
  }

  private async run(): Promise<void> {
    const d = this.deps;
    let stamp: Stamp | null = null;
    let control = false;
    /** C (ruling 239-11 (2)): the exclusion to BOTH stores first, then the run's own records, then the tally line.
     * The place it names comes from the phase it stopped in (ruling 239-13 (1)). */
    const finish = async (run: Omit<Run, 'run' | 'control' | 'ackMs' | 'at'>) => {
      const at = placeOf(this.view.phase);
      const known = await tallyOf(d).catch(() => this.view.tally);
      const number = stamp?.run ?? known.runs.length + 1;
      const entry: Run = { run: number, ...run, at, control: null, ackMs: null };
      let recorded = false;
      if (stamp) {
        const exclusion: Exclusion = { ...entry, id: stamp.id };
        try { d.localSet(EXCLUDED, JSON.stringify(exclusion)); recorded = true; } catch { /* the other store may take it */ }
        try { await d.idbPut('excluded', exclusion); recorded = true; } catch { /* said below */ }
      }
      let cleared = true;
      if (control) { try { d.localRemove(CONTROL); } catch { cleared = false; } }
      const m = await d.idbGet('marker').catch(() => undefined);
      if (stamp && (m === undefined || (isStamp(m) && m.id === stamp.id))) {
        for (const k of ['marker', 'value', 'ack']) await d.idbDelete(k).catch(() => { cleared = false; });
      }
      const next = { runs: [...known.runs.filter((r) => r.run !== number), entry] };
      const written = await d.idbPut('tally', next).then(() => true, () => false);
      // Once the records are gone and the line is written, the exclusion has done its work.
      if (stamp && cleared && written) {
        try { d.localRemove(EXCLUDED); } catch { /* a later open clears it */ }
        await d.idbDelete('excluded').catch(() => {});
      }
      this.set({ phase: 'idle', tally: next, last: run.strict, secondsLeft: 0, unrecorded: stamp && !recorded && !(cleared && written) ? [...this.view.unrecorded, number] : this.view.unrecorded });
    };
    try {
      const tally = await tallyOf(d);
      stamp = { run: tally.runs.length + 1, id: d.id() };
      const own = stamp;
      // The marker carries its own transaction's reported durability.
      await d.idbPut('marker', (durability: string) => ({ ...own, durability }));
      this.set({ phase: 'waiting', secondsLeft: Math.round((MARKER_WAIT_MS + END_AFTER_MS) / 1000) });
      await d.wait(MARKER_WAIT_MS);
      if (this.left || !this.onScreen) return await finish({ strict: 'aborted', why: this.left ? 'left' : 'closed' });
      // The control and the value at one moment: the control is set before the value's write is awaited.
      d.localSet(CONTROL, stamp.id);
      control = true;
      this.set({ phase: 'writing' });
      const from = d.now();
      // The value carries ITS OWN transaction's reported durability (ruling 239-13 (3)), and so does the ack.
      const durability = await d.idbPut('value', (said: string) => ({ ...own, durability: said }));
      const done = d.now();
      this.set({ phase: 'written' });
      // The ack is a witness, written beside the deadline and never waited for before it.
      void d.idbPut('ack', { run: stamp.run, ms: done - from, durability }).catch(() => {});
      await d.wait(Math.max(0, END_AFTER_MS - (d.now() - done)));
      // B, all at this one moment, with no await between the look and the call.
      const late = d.now() - done;
      if (!this.onScreen || this.left) return await finish({ strict: 'cancelled' });
      if (late > LATE_AFTER_MS) return await finish({ strict: 'late', lateMs: Math.round(late) });
      if (this.view.phase !== 'written') return await finish({ strict: 'cancelled' });
      this.set({ phase: 'ending' });
      // The watch is armed at the CALL: whatever the call does, this code still running 2 s later is END FAILED.
      const watch = d.wait(END_FAILED_AFTER_MS).then(() => 'this code still runs 2 s after the end\'s call');
      const call = d.end().then(() => new Promise<string>(() => {}), (e) => describe(e));
      return await finish({ strict: 'not-ended', error: await Promise.race([watch, call]) });
    } catch (e) {
      // A store call that failed or did not answer: the run measured nothing, and says where it stopped.
      return await finish({ strict: 'failed', error: describe(e) });
    }
  }
}

/** At an open: a run that ended the app is read once into the tally (its records are then cleared). A run that
 * either store names as excluded is skipped, listed once and cleared (ruling 239-11 (2)). FAIL CLOSED (ruling
 * 239-13 (2)): a run is counted, listed or cleared only if EVERY read it needs answered: an exclusion that cannot be
 * read or does not parse, a marker, value, ack or control that cannot be read, makes it 'unreadable', and nothing is
 * written or cleared on this open. An unreadable veto is not an absent veto. */
async function fold(deps: ProbeDeps): Promise<{ tally: Tally; unreadable: string[] }> {
  const tally = await tallyOf(deps);
  const unreadable: string[] = [];
  const read = async <T>(what: string, f: () => Promise<T> | T): Promise<T | undefined> => {
    try { return await f(); } catch (e) { unreadable.push(`${what} (${describe(e)})`); return undefined; }
  };
  const fromLocal = await read('the localStorage exclusion', () => {
    const raw = deps.localGet(EXCLUDED);
    if (raw === null) return null;
    const v = JSON.parse(raw);
    if (!isExclusion(v)) throw new Error('not an exclusion');
    return v;
  });
  const fromIdb = await read('the IndexedDB exclusion', async () => {
    const v = await deps.idbGet('excluded');
    if (v === null || v === undefined) return null;
    if (!isExclusion(v)) throw new Error('not an exclusion');
    return v;
  });
  const marker = await read('the marker', () => deps.idbGet('marker'));
  const value = await read('the value', () => deps.idbGet('value'));
  const ack = await read('the ack', () => deps.idbGet('ack'));
  const controlRaw = await read('the control', () => deps.localGet(CONTROL));
  if (unreadable.length) return { tally, unreadable };
  const excluded = [fromIdb, fromLocal].filter((x): x is Exclusion => !!x);
  const clear = async () => {
    for (const k of ['marker', 'value', 'ack', 'excluded']) await deps.idbDelete(k);
    deps.localRemove(EXCLUDED);
  };
  const named = excluded.find((x) => !isStamp(marker) || x.id === marker.id);
  if (named) {
    const { id: _id, ...run } = named;
    const next: Tally = { runs: [...tally.runs.filter((r) => r.run !== run.run), { ...run, control: null, ackMs: null }] };
    await deps.idbPut('tally', next);
    if (isStamp(marker) && marker.id === named.id) deps.localRemove(CONTROL);
    await clear();
    return { tally: next, unreadable };
  }
  if (!isStamp(marker)) return { tally, unreadable };
  // Folded before, its clearing failed: clear, never list it twice.
  if (tally.runs.some((r) => r.run === marker.run)) {
    for (const k of ['marker', 'value', 'ack']) await deps.idbDelete(k);
    return { tally, unreadable };
  }
  const same = (v: unknown) => isStamp(v) && v.id === marker.id && v.run === marker.run;
  const ackOurs = ack && typeof ack === 'object' && (ack as { run: number }).run === marker.run ? (ack as { ms: number; durability?: string }) : null;
  const control: Outcome = controlRaw === marker.id ? 'survived' : 'lost';
  const strict: Strict = same(value) ? 'survived' : control === 'survived' || ackOurs !== null ? 'lost' : 'lost-or-cut-short';
  // The value's own transaction's report: from the value, else from the ack that carried it; when a loss took both,
  // the marker's own report, said as the marker's (reviewer, 53257f20: a loss takes the value and the ack).
  const own = same(value) ? (value as Stamp).durability : ackOurs?.durability;
  const durability = own ?? marker.durability ?? 'not reported';
  const next: Tally = { runs: [...tally.runs, { run: marker.run, strict, control, ackMs: ackOurs?.ms ?? null, durability, ...(own === undefined && marker.durability !== undefined ? { durabilityOf: 'marker' as const } : {}) }] };
  await deps.idbPut('tally', next);
  for (const k of ['marker', 'value', 'ack']) await deps.idbDelete(k);
  return { tally: next, unreadable };
}

export type Platform = 'android' | 'mac' | 'desktop' | 'browser';
/** One answer of navigator.storage, never a rejection (ruling 239-8 (4)), and a line while it is awaited (239-11
 * (5)): 'granted' | 'denied' | 'failed: <name>: <message>' | 'no such method' | 'no answer in 3 s'. */
export type StorageCell = { state: 'pending' } | { present: false } | { present: true; before: string; persist: string; after: string; quotaMb: number | null };
export interface Context {
  build: string; platform: Platform; origin: string; secure: boolean; subtle: boolean; ua: string;
  storage: StorageCell;
  /** 'pending' until it answers. */
  wasm: string;
  /** The tally could not be read (IndexedDB did not open, a transaction rejected): the other cells still reported. */
  runError?: string;
  /** What this open could not read (ruling 239-13 (2)). */
  unreadable?: string[];
  /** Runs whose exclusion no store took (ruling 239-11 (2)). */
  unrecorded?: number[];
}

const excludedLine = (r: Run): string => {
  const where = r.at ?? (r.strict === 'aborted' ? 'before its write' : 'after its write');
  if (r.strict === 'aborted') return `run ${r.run}: aborted ${where}: ${r.why === 'closed' ? 'the dialog was closed during the wait' : 'the app left the front during the wait'} (not counted)`;
  if (r.strict === 'cancelled') return `run ${r.run}: cancelled ${where} (not counted)`;
  if (r.strict === 'late') return `run ${r.run}: late ${where}: ${r.lateMs} ms after complete (not counted)`;
  if (r.strict === 'failed') return `run ${r.run}: failed ${where}: ${r.error} (not counted)`;
  return `run ${r.run}: end failed ${where}: ${r.error} (not counted)`;
};

/** The text the owner copies back: the same tokens on every device. */
export function report(tally: Tally, c: Context): string {
  const s = c.storage;
  const lines = [
    `G1 probe · ${c.build} · ${c.platform} · times are those of the end's CALL; the process dies some ms later, unmeasured from inside · this probe assumes the store answers truthfully; where it reported an error the run is marked · only the runs of 'of these, durability=strict reported' are evidence about strict; that a transaction reports strict says the engine took the option, not that it flushed`,
    `origin ${c.origin} · secure=${c.secure} · subtle=${c.subtle}`,
    `ua ${c.ua}`,
    'state' in s ? 'storage: pending' : s.present ? `storage: navigator.storage=yes persisted-before=${s.before} persisted-after=${s.after} quota=${s.quotaMb ?? 'unknown'}MB` : 'storage: navigator.storage=no',
    'state' in s ? 'persist: pending' : s.present ? `persist: ${s.persist}` : 'persist: no navigator.storage',
    `wasm: ${c.wasm}`,
    ...(c.runError ? [`runs: failed: ${c.runError}`] : []),
    // Ruling 239-3 (1): 'could not show a loss' only when BOTH survived; strict lost with the control alive is a loss.
    ...tally.runs.map((r) => (!COUNTED.includes(r.strict) ? excludedLine(r)
      : `run ${r.run}: strict=${r.strict} control=${r.control} ack=${r.ackMs ?? 'unknown'}${r.ackMs === null ? '' : 'ms'} durability=${r.durability ?? 'not reported'}${r.durabilityOf === 'marker' ? ' (the marker\'s transaction; the value\'s record is gone)' : r.durability && r.durability !== 'not reported' ? ' (the value\'s transaction)' : ''}${
        r.strict === 'lost-or-cut-short' ? ' · the value is gone and so are the control and the ack: lost, or the app went away during the wait; the probe cannot tell' : ''}${
        r.control === 'survived' && r.strict === 'survived' ? ' · this run could not show a loss' : ''}`)),
    ...(c.unrecorded ?? []).map((n) => `this run could not be recorded as excluded; do not count run ${n}`),
    ...(c.unreadable ?? []).map((what) => `unreadable: ${what} (not counted)`),
  ];
  // Ruling 239-15 (TOTALITY): the first line counts EVERY run that ended the app; the second, which of these
  // reported durability=strict. A survived run whose control survived too is no evidence (ruling 239-1 (1)).
  const ran = tally.runs.filter((r) => COUNTED.includes(r.strict));
  const counts = (rs: Run[]) => {
    const blind = rs.filter((r) => r.strict === 'survived' && r.control === 'survived').length;
    const k = (x: Strict) => rs.filter((r) => r.strict === x).length;
    return { a: k('survived') - blind, b: blind, c: k('lost'), d: k('lost-or-cut-short') };
  };
  const all = counts(ran);
  const strict = counts(ran.filter((r) => r.durability === 'strict'));
  const words = (x: ReturnType<typeof counts>) => `survived ${x.a}, could-not-show ${x.b}, lost ${x.c}, lost-or-cut-short ${x.d}`;
  if (!ran.length) lines.push('runs 0: no run has ended the app yet');
  else {
    lines.push(`runs ${ran.length}: ${words(all)}`);
    lines.push(`of these, durability=strict reported: ${words(strict)}`);
  }
  if (c.unreadable?.length) lines.push('1 run could not be read on this open');
  // Read off the first line (239-15 (1)): only when no run showed a loss and some could not.
  if (all.a === 0 && all.c === 0 && all.d === 0 && all.b > 0) lines.push('no run on this device could show a loss');
  if (c.platform === 'mac') lines.push('mac: the app\'s process was ended; WebKit\'s storage process was not');
  return lines.join('\n');
}

/** The WASM cell: THE clients' module through the product's loader (noise.ts), under the page's own CSP, and one
 * key pair made (64 bytes, zeroed at once; nothing of it is shown). The error's name and message otherwise. */
export async function wasmCell(load: () => Promise<unknown>, keypair: () => Uint8Array, now: () => number): Promise<string> {
  const t0 = now();
  try {
    await load();
    const loaded = Math.round(now() - t0);
    const kp = keypair();
    const n = kp.length;
    kp.fill(0);
    return `loaded in ${loaded}ms, key pair made (${n} bytes)`;
  } catch (e) {
    const err = e instanceof Error ? e : new Error(String(e));
    return `failed: ${err.name}: ${err.message}`;
  }
}

/** The real stores and the real end, for the dialog. IndexedDB 'tmm-g1-probe', one object store, every write
 * `durability: 'strict'` asked, and each put answers with what ITS transaction reports it was given; the end is the
 * caller's (the gui build's command: its own process, no argument). */
export function deviceDeps(end: () => Promise<void>): ProbeDeps {
  const db = new Promise<IDBDatabase>((resolve, reject) => {
    const open = indexedDB.open('tmm-g1-probe', 1);
    open.onupgradeneeded = () => { open.result.createObjectStore('kv'); };
    open.onsuccess = () => resolve(open.result);
    open.onerror = () => reject(open.error);
  });
  const tx = async (mode: IDBTransactionMode, run: (s: IDBObjectStore, durability: string) => IDBRequest) => {
    const d = await db;
    return new Promise<{ result: unknown; durability: string }>((resolve, reject) => {
      const t = d.transaction('kv', mode, { durability: 'strict' });
      // What THIS transaction reports it was given (ruling 239-13 (3)).
      const said = (t as IDBTransaction & { durability?: string }).durability;
      const durability = typeof said === 'string' ? said : 'not reported';
      const req = run(t.objectStore('kv'), durability);
      t.oncomplete = () => resolve({ result: req.result, durability });
      t.onerror = () => reject(t.error);
      t.onabort = () => reject(t.error);
    });
  };
  return {
    idbGet: (k) => tx('readonly', (s) => s.get(k)).then((v) => v.result ?? null),
    idbPut: (k, v) => tx('readwrite', (s, durability) => s.put(typeof v === 'function' ? (v as (d: string) => unknown)(durability) : v, k)).then((r) => r.durability),
    idbDelete: async (k) => { await tx('readwrite', (s) => s.delete(k)); },
    localGet: (k) => localStorage.getItem(k),
    localSet: (k, v) => localStorage.setItem(k, v),
    localRemove: (k) => localStorage.removeItem(k),
    now: () => performance.now(),
    wait: (ms) => new Promise((r) => setTimeout(r, ms)),
    end,
    id: () => [...crypto.getRandomValues(new Uint8Array(8))].map((b) => b.toString(16).padStart(2, '0')).join(''),
  };
}

/** What `navigator.storage` says, asking `persist()` once; each call answers within 3 s or says it did not. */
export async function storageOf(nav: Navigator, wait: (ms: number) => Promise<void> = (ms) => new Promise((r) => setTimeout(r, ms))): Promise<Exclude<StorageCell, { state: 'pending' }>> {
  const s = nav.storage as Partial<StorageManager> | undefined;
  if (!s) return { present: false };
  const ask = async (f: (() => Promise<boolean>) | undefined, yes: string, no: string) => {
    if (typeof f !== 'function') return 'no such method';
    try {
      return await Promise.race([f.call(s).then((v) => (v ? yes : no)), wait(3_000).then(() => 'no answer in 3 s')]);
    } catch (e) {
      const err = e instanceof Error ? e : new Error(String(e));
      return `failed: ${err.name}: ${err.message}`;
    }
  };
  const before = await ask(s.persisted, 'true', 'false');
  const persist = await ask(s.persist, 'granted', 'denied');
  const after = await ask(s.persisted, 'true', 'false');
  let quotaMb: number | null = null;
  try {
    const q = typeof s.estimate === 'function' ? await Promise.race([s.estimate.call(s).then((e) => e.quota), wait(3_000).then(() => undefined)]) : undefined;
    quotaMb = q === undefined ? null : Math.round(q / 2 ** 20);
  } catch { quotaMb = null; }
  return { present: true, before, persist, after, quotaMb };
}
