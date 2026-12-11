// Board #266 (rulings 266-1, 266-2): a TEMPORARY, content-free record of what the app's socket was doing when an
// answer did not come in time: an RPC that passed its timer, and a post whose outcome is unknown or unsent (the
// moment #257's line shows). The last 20, in memory and in ONE localStorage key of its own. Numbers, enums and
// method names only: never a message's text, a room or agent name, a path or a token (rpc-diag.source.test.ts).
// It only OBSERVES: every entry point swallows its own failure, so a call is never failed or delayed by it.
// Removed whole by its own commit once the cause is named (the list: hub-composer.md § the temporary diagnostic),
// with the key removed at load by that commit.
import { formatBuild, uiBuild } from './build-info.ts';
import { isAndroid, isTauriDesktop } from './platform.ts';

export const DIAG_KEY = 'tmm.rpcDiag';
export const DIAG_KEEP = 20;
/** The main thread's tick while a post is in flight (266-2 (2)); a gap far over it is a busy or suspended page. */
export const TICK_MS = 250;
/** How long after its timer a record still waits for a late answer, a close, the tick. */
export const LATE_WINDOW_MS = 30_000;
/** The most timed-out calls a connection keeps waiting for a late answer (266-3 (8)); the oldest goes first. */
export const OPEN_TIMED_OUT_KEEP = 40;

/** A duration by BOTH clocks (266-2 (1)): a suspended page or a throttled timer shows as the two disagreeing. */
export type Span = { wall: number; mono: number };
export type Platform = 'android' | 'mac' | 'desktop' | 'browser';
export type SocketAt = { state: number; buffered: number };
/** How a socket ended, as the connection says it at the one place every pending call is rejected. */
export type Ended = { how: 'closed'; code: number } | { how: 'replaced' | 'disconnected' | 'forced' };
export type DiagRecord = {
  v: 1;
  why: 'timeout' | 'unknown' | 'unsent';
  /** For `unsent` before any socket took it: which refusal (266-3 (5)). */
  refused: 'not-connected' | 'not-logged-in' | null;
  /** A small number of the connection the call was on, counted from 1 in this page (266-3 (10)). */
  conn: number;
  method: string;
  postId: string | null;
  build: string;
  platform: Platform;
  /** When the call began, epoch ms (the app's clock; the gateway's line is joined by the post's id, not by clocks). */
  at: number;
  /** Whether this connection's frames were ENCRYPTED when the frame was written (null: never written); it says how
   * the sizes below read: a sealed frame is binary, deflated and encrypted. The call's own demand is not recorded. */
  sealed: boolean | null;
  timeoutMs: number;
  /** EVERY duration is measured from the call's BEGINNING, where its timer is armed (266-3 (6)): `written` is when
   * its frame left the send queue, later; `timer` when the timer fired; the wait since the write is `timer` less
   * `written`. */
  written: Span | null;
  timer: Span | null;
  /** How late its answer came after the timer, and what it was. */
  late: Span | null;
  lateKind: 'ok' | 'duplicate' | 'refusal' | null;
  lateCode: number | null;
  atWrite: SocketAt | null;
  atTimer: SocketAt | null;
  /** How its socket ended while the record was open (266-4 (1)): a close by the peer with its code, a socket
   * replaced by a new connect, the app's own disconnect, or a forced disconnect; `code` only for a close. */
  closed: { how: Ended['how']; code: number | null; after: Span } | null;
  /** The calls still pending at the timer: method and age. */
  pending: { method: string; age: Span }[];
  /** From the write to the timer, each size in its frame's own unit (266-3 (3)): a text frame's length in UTF-16
   * code units (`textUnits`), a binary frame's in bytes (`binaryBytes`); `largest` is in the unit of `largestKind`. */
  inbound: { frames: number; textUnits: number; binaryBytes: number; largest: number; largestKind: 'text' | 'binary' | null; lastAgo: Span | null };
  /** The age of the last completed round trip of this connection when the call was written. */
  lastRoundTripAgo: Span | null;
  visibleAtTimer: boolean | null;
  visibility: { visible: boolean; after: Span }[];
  online: { online: boolean; after: Span }[];
  link: { type: string | null; effective: string | null; rtt: number | null; downlink: number | null } | null;
  /** The longest gap between two ticks of the main thread while the post was in flight (from its beginning). */
  longestGap: Span | null;
  /** The composer's chip (266-3 (9)): who the post was addressed to by the chip, not how many it reached (a body
   * mention delivers too); the resolved count is the gateway's slow line. */
  chip: 'one' | 'team' | 'all' | 'none' | null;
  attachments: number | null;
};

type Clock = { wall: () => number; mono: () => number };
type Store = { get: () => string | null; set: (v: string) => void };
export type DiagDeps = {
  clock?: Clock;
  store?: Store;
  setTick?: (fn: () => void, ms: number) => unknown;
  clearTick?: (t: unknown) => void;
  now?: { visible: () => boolean | null; online: () => boolean | null; link: () => DiagRecord['link'] };
};

const safe = <A extends unknown[], R>(fn: (...a: A) => R, fallback: R) => (...a: A): R => {
  try { return fn(...a); } catch { return fallback; }
};

export function platformOf(android: boolean, desktop: boolean, ua: string): Platform {
  return android ? 'android' : desktop ? (/Mac/u.test(ua) ? 'mac' : 'desktop') : 'browser';
}

function defaultDeps(): Required<DiagDeps> {
  const nav = globalThis.navigator as (Navigator & { connection?: { type?: string; effectiveType?: string; rtt?: number; downlink?: number } }) | undefined;
  const doc = globalThis.document;
  return {
    clock: { wall: () => Date.now(), mono: () => globalThis.performance?.now() ?? Date.now() },
    store: { get: () => globalThis.localStorage?.getItem(DIAG_KEY) ?? null, set: (v) => globalThis.localStorage?.setItem(DIAG_KEY, v) },
    setTick: (fn, ms) => setInterval(fn, ms),
    clearTick: (t) => clearInterval(t as ReturnType<typeof setInterval>),
    now: {
      visible: () => (doc ? doc.visibilityState === 'visible' : null),
      online: () => (nav && typeof nav.onLine === 'boolean' ? nav.onLine : null),
      link: () => {
        const c = nav?.connection;
        return c ? { type: c.type ?? null, effective: c.effectiveType ?? null, rtt: typeof c.rtt === 'number' ? c.rtt : null, downlink: typeof c.downlink === 'number' ? c.downlink : null } : null;
      },
    },
  };
}

/** A stored entry, read back through the record's OWN shape (266-3 (4)): only an object of v 1, REBUILT field by
 * field; an unknown field is dropped, a field of the wrong type drops the record. */
class Bad extends Error {}
type In = Record<string, unknown>;
const obj = (v: unknown): In => { if (!v || typeof v !== 'object' || Array.isArray(v)) throw new Bad(); return v as In; };
const num = (v: unknown): number => { if (typeof v !== 'number' || !Number.isFinite(v)) throw new Bad(); return v; };
const str = (v: unknown): string => { if (typeof v !== 'string') throw new Bad(); return v; };
const bool = (v: unknown): boolean => { if (typeof v !== 'boolean') throw new Bad(); return v; };
const opt = <T>(v: unknown, f: (x: unknown) => T): T | null => (v === null ? null : f(v));
const one = <T extends string>(v: unknown, of: readonly T[]): T => { if (!of.includes(v as T)) throw new Bad(); return v as T; };
const list = <T>(v: unknown, f: (x: unknown) => T): T[] => { if (!Array.isArray(v)) throw new Bad(); return v.map(f); };
const span = (v: unknown): Span => { const o = obj(v); return { wall: num(o.wall), mono: num(o.mono) }; };
const at = (v: unknown): SocketAt => { const o = obj(v); return { state: num(o.state), buffered: num(o.buffered) }; };
export function rebuild(raw: unknown): DiagRecord | null {
  try {
    const r = obj(raw);
    if (r.v !== 1) return null;
    const i = obj(r.inbound), c = opt(r.closed, obj), l = opt(r.link, obj);
    return {
      v: 1, why: one(r.why, ['timeout', 'unknown', 'unsent'] as const), refused: opt(r.refused, (x) => one(x, ['not-connected', 'not-logged-in'] as const)),
      conn: num(r.conn), method: str(r.method), postId: opt(r.postId, str), build: str(r.build), platform: one(r.platform, ['android', 'mac', 'desktop', 'browser'] as const),
      at: num(r.at), sealed: opt(r.sealed, bool), timeoutMs: num(r.timeoutMs), written: opt(r.written, span), timer: opt(r.timer, span),
      late: opt(r.late, span), lateKind: opt(r.lateKind, (x) => one(x, ['ok', 'duplicate', 'refusal'] as const)), lateCode: opt(r.lateCode, num),
      atWrite: opt(r.atWrite, at), atTimer: opt(r.atTimer, at), closed: c && { how: one(c.how, ['closed', 'replaced', 'disconnected', 'forced'] as const), code: opt(c.code, num), after: span(c.after) },
      pending: list(r.pending, (x) => { const p = obj(x); return { method: str(p.method), age: span(p.age) }; }),
      inbound: { frames: num(i.frames), textUnits: num(i.textUnits), binaryBytes: num(i.binaryBytes), largest: num(i.largest), largestKind: opt(i.largestKind, (x) => one(x, ['text', 'binary'] as const)), lastAgo: opt(i.lastAgo, span) },
      lastRoundTripAgo: opt(r.lastRoundTripAgo, span), visibleAtTimer: opt(r.visibleAtTimer, bool),
      visibility: list(r.visibility, (x) => { const e = obj(x); return { visible: bool(e.visible), after: span(e.after) }; }),
      online: list(r.online, (x) => { const e = obj(x); return { online: bool(e.online), after: span(e.after) }; }),
      link: l && { type: opt(l.type, str), effective: opt(l.effective, str), rtt: opt(l.rtt, num), downlink: opt(l.downlink, num) },
      longestGap: opt(r.longestGap, span), chip: opt(r.chip, (x) => one(x, ['one', 'team', 'all', 'none'] as const)), attachments: opt(r.attachments, num),
    };
  } catch { return null; }
}
/** The last DIAG_KEEP posts' records and, APART, the last DIAG_KEEP of every other call's (reviewer P2 (A)): the
 * timeouts of other calls during a stall never push a post's record out. Oldest first. */
const keep = (all: DiagRecord[]) => {
  const posts = all.filter((r) => r.postId !== null).slice(-DIAG_KEEP);
  const others = all.filter((r) => r.postId === null).slice(-DIAG_KEEP);
  return [...posts, ...others].sort((a, b) => a.at - b.at);
};

/** The kept records (oldest first). */
export function createDiagLog(deps: DiagDeps = {}) {
  const d = { ...defaultDeps(), ...deps };
  let records: DiagRecord[] = safe(() => {
    const raw = JSON.parse(d.store.get() ?? '[]');
    return Array.isArray(raw) ? keep((raw as unknown[]).map(rebuild).filter((r): r is DiagRecord => r !== null)) : [];
  }, [])();
  const save = safe(() => { d.store.set(JSON.stringify(records)); }, undefined);
  const meta = new Map<string, Meta>();
  return {
    deps: d,
    /** A post's counts, given where it is staged (send-outcome.ts): never its text or its recipient's name. */
    post: safe((postId: string, m: Meta) => { meta.set(postId, m); if (meta.size > DIAG_KEEP * 4) meta.delete(meta.keys().next().value as string); }, undefined),
    meta: (postId: string) => meta.get(postId),
    add(r: DiagRecord) { records = keep([...records, r]); save(); },
    changed() { save(); },
    all: () => records,
    /** The text to copy: one compact JSON object a record, one record a line. A post's: EVERY record of it, oldest
     * first (a retry makes a second one; the first attempt is the one that matters, 266-3 (12)). All: newest first,
     * as the hidden page shows them (266-3 (14)). */
    text: (postId?: string) => (postId ? records.filter((r) => r.postId === postId) : [...records].reverse()).map((r) => JSON.stringify(r)).join('\n'),
  };
}
export type DiagLog = ReturnType<typeof createDiagLog>;
export type Meta = { chip: DiagRecord['chip']; attachments: number | null };
type Open = {
  method: string; postId: string | null; sealed: boolean | null; timeoutMs: number;
  t0: Span; at: number; written: Span | null; atWrite: SocketAt | null; lastRoundTripAgo: Span | null;
  frames: number; textUnits: number; binaryBytes: number; largest: number; largestKind: 'text' | 'binary' | null; counting: boolean;
  gap: Span | null; lastTick: Span | null; record: DiagRecord | null; until: number | null;
  visibility: DiagRecord['visibility']; online: DiagRecord['online'];
};

let connections = 0;
/** One connection's tracker of its calls in flight, writing into `log`. */
export function createRpcDiag(log: DiagLog = diagLog) {
  const d = log.deps;
  const conn = ++connections;
  const open = new Map<number, Open>();
  let lastAnswered: Span | null = null;
  let lastInbound: Span | null = null;
  /** Calls past their window leave the map where a call begins and where a timer fires, no tick needed; and no
   * more than OPEN_TIMED_OUT_KEEP timed-out calls wait for a late answer (reviewer P2 (B), 266-3 (8)). */
  const expire = () => {
    const w = d.clock.wall();
    for (const [id, o] of open) if (o.until !== null && w >= o.until) open.delete(id);
    const timedOut = [...open].filter(([, o]) => o.until !== null);
    for (const [id] of timedOut.slice(0, Math.max(0, timedOut.length - OPEN_TIMED_OUT_KEEP))) open.delete(id);
  };
  let tick: unknown = null;
  const now = (): Span => ({ wall: d.clock.wall(), mono: d.clock.mono() });
  const since = (a: Span, b: Span = now()): Span => ({ wall: b.wall - a.wall, mono: b.mono - a.mono });
  const platform = safe(() => platformOf(isAndroid, isTauriDesktop, globalThis.navigator?.userAgent ?? ''), 'browser' as Platform)();
  const build = safe(() => formatBuild(uiBuild), '')();
  const socketAt = (s: { readyState?: number; bufferedAmount?: number } | null | undefined): SocketAt | null =>
    s ? { state: Number(s.readyState ?? -1), buffered: Number(s.bufferedAmount ?? 0) } : null;
  const inFlightPost = () => [...open.values()].some((o) => o.postId !== null && (o.until === null || d.clock.wall() < o.until));
  const ticking = () => {
    if (inFlightPost()) {
      if (tick === null) tick = d.setTick(safe(onTick, undefined), TICK_MS); // guarded like every entry (266-3 (11))
    } else if (tick !== null) { d.clearTick(tick); tick = null; }
  };
  function onTick() {
    const t = now();
    for (const o of open.values()) {
      if (o.postId === null) continue;
      if (o.lastTick) {
        const g = since(o.lastTick, t);
        if (!o.gap || g.mono > o.gap.mono) o.gap = g;
        if (o.record) o.record.longestGap = o.gap;
      }
      o.lastTick = t;
    }
    for (const [id, o] of open) if (o.until !== null && t.wall >= o.until) { open.delete(id); log.changed(); }
    ticking();
  }
  const recordOf = (o: Open, why: DiagRecord['why']): DiagRecord => {
    const m = o.postId ? log.meta(o.postId) : undefined;
    return {
      v: 1, why, refused: null, conn, method: o.method, postId: o.postId, build, platform, at: o.at, sealed: o.sealed, timeoutMs: o.timeoutMs,
      written: o.written, timer: null, late: null, lateKind: null, lateCode: null, atWrite: o.atWrite, atTimer: null, closed: null,
      pending: [], inbound: { frames: o.frames, textUnits: o.textUnits, binaryBytes: o.binaryBytes, largest: o.largest, largestKind: o.largestKind, lastAgo: null },
      lastRoundTripAgo: o.lastRoundTripAgo, visibleAtTimer: null, visibility: o.visibility, online: o.online, link: null, longestGap: o.gap,
      chip: m?.chip ?? null, attachments: m?.attachments ?? null,
    };
  };
  const finishLater = (o: Open) => { o.until = d.clock.wall() + LATE_WINDOW_MS; };
  const onVisibility = () => api.changed('visibility');
  const onOnline = () => api.changed('online');
  const api = {
    /** A call is made (its id, method and params: only a post's own id is read from them). */
    begin: safe((id: number, method: string, params: Record<string, unknown> | undefined, timeoutMs: number) => {
      const postId = method === 'hub_post' && typeof params?.id === 'string' ? params.id : null;
      expire();
      open.set(id, { method, postId, sealed: null, timeoutMs, t0: now(), at: d.clock.wall(), written: null, atWrite: null, lastRoundTripAgo: null, frames: 0, textUnits: 0, binaryBytes: 0, largest: 0, largestKind: null, counting: false, gap: null, lastTick: null, record: null, until: null, visibility: [], online: [] });
      ticking();
    }, undefined),
    /** Its frame was written to `socket`. */
    written: safe((id: number, socket: { readyState?: number; bufferedAmount?: number; _cipher?: unknown } | null) => {
      const o = open.get(id);
      if (!o) return;
      o.written = since(o.t0);
      o.sealed = !!socket?._cipher;
      o.atWrite = socketAt(socket);
      o.lastRoundTripAgo = lastAnswered ? since(lastAnswered) : null;
      o.counting = true;
    }, undefined),
    /** A frame came in: only its size and kind are read, in its own unit (no frame is encoded to be measured). */
    inbound: safe((data: unknown) => {
      lastInbound = now();
      const binary = typeof data !== 'string';
      const size = binary ? Number((data as { byteLength?: number })?.byteLength ?? 0) : (data as string).length;
      for (const o of open.values()) {
        if (!o.counting) continue;
        o.frames++;
        if (binary) o.binaryBytes += size; else o.textUnits += size;
        if (size > o.largest) { o.largest = size; o.largestKind = binary ? 'binary' : 'text'; }
      }
    }, undefined),
    /** Its timer fired: the record is made. `pending`: the calls still waiting (method, and their ids for the age). */
    timedOut: safe((id: number, socket: { readyState?: number; bufferedAmount?: number } | null, pendingIds: number[]) => {
      expire();
      const o = open.get(id);
      if (!o) return;
      o.counting = false;
      const r = recordOf(o, 'timeout');
      r.timer = since(o.t0);
      r.atTimer = socketAt(socket);
      r.pending = pendingIds.filter((p) => p !== id).flatMap((p) => { const q = open.get(p); return q ? [{ method: q.method, age: since(q.t0) }] : []; });
      r.inbound.lastAgo = lastInbound ? since(lastInbound) : null;
      r.visibleAtTimer = d.now.visible();
      r.link = d.now.link();
      o.record = r;
      finishLater(o);
      expire(); // the bound counts this call too: at most OPEN_TIMED_OUT_KEEP wait (validator-2, 1e3461db)
      log.add(r);
      ticking();
    }, undefined),
    /** An answer came: in time (a round trip), or after its timer (late: how late and its kind). */
    answered: safe((id: number, data: { result?: { duplicate?: unknown; [k: string]: unknown }; error?: { code?: unknown; [k: string]: unknown } }) => {
      const o = open.get(id);
      lastAnswered = now();
      if (!o) return;
      if (o.until !== null && d.clock.wall() >= o.until) { open.delete(id); ticking(); return; } // past its window
      if (o.record) {
        o.record.late = since({ wall: o.t0.wall + (o.record.timer?.wall ?? 0), mono: o.t0.mono + (o.record.timer?.mono ?? 0) });
        o.record.lateKind = data.error ? 'refusal' : data.result?.duplicate === true ? 'duplicate' : 'ok';
        o.record.lateCode = data.error && typeof data.error.code === 'number' ? data.error.code : null;
        log.changed();
      }
      open.delete(id);
      ticking();
    }, undefined),
    /** A post was rejected without an answer (the socket closed or was replaced): its record, if it has none yet. */
    rejected: safe((id: number, outcome: 'unknown' | 'unsent', ended: Ended | null, refused: DiagRecord['refused'] = null) => {
      const o = open.get(id);
      if (!o) return;
      if (o.postId !== null && !o.record) {
        o.record = recordOf(o, outcome);
        o.record.refused = refused;
        // How its socket ended, given by the rejection itself: nothing of an earlier socket is kept (266-4 (1)).
        if (ended) o.record.closed = { how: ended.how, code: ended.how === 'closed' ? ended.code : null, after: since(o.t0) };
        log.add(o.record);
        finishLater(o);
      } else if (!o.record) open.delete(id);
      ticking();
    }, undefined),
    /** A post refused before any socket could take it (not connected, not logged in): its record, `unsent`. */
    refusedNow: safe((method: string, params: Record<string, unknown> | undefined, timeoutMs: number, why: 'not-connected' | 'not-logged-in') => {
      if (method !== 'hub_post' || typeof params?.id !== 'string') return;
      api.begin(-1, method, params, timeoutMs);
      api.rejected(-1, 'unsent', null, why);
      open.delete(-1);
      ticking();
    }, undefined),
    /** The call settled before its timer (an error or a send failure): nothing to keep. */
    settled: safe((id: number) => { const o = open.get(id); if (o && !o.record) { open.delete(id); ticking(); } }, undefined),
    /** The socket ended: every record of a call that timed out before and is still open says how. */
    ended: safe((ended: Ended) => {
      for (const o of open.values()) if (o.record && !o.record.closed) o.record.closed = { how: ended.how, code: ended.how === 'closed' ? ended.code : null, after: since(o.t0) };
      log.changed();
    }, undefined),
    /** Visibility or the network changed. */
    changed: safe((what: 'visibility' | 'online') => {
      // From the write on: the record (made at the timer) holds the same lists.
      for (const o of open.values()) {
        if (!o.written) continue;
        if (what === 'visibility') o.visibility.push({ visible: d.now.visible() === true, after: since(o.t0) });
        else o.online.push({ online: d.now.online() === true, after: since(o.t0) });
      }
      log.changed();
    }, undefined),
    /** The connection is gone: its tick and its listeners end; the kept records stay. */
    dispose: safe(() => {
      open.clear();
      ticking();
      globalThis.document?.removeEventListener('visibilitychange', onVisibility);
      globalThis.removeEventListener?.('online', onOnline);
      globalThis.removeEventListener?.('offline', onOnline);
    }, undefined),
    /** Test door: is the tick running? */
    ticking: () => tick !== null,
  };
  // The page's visibility and the network, while a record is open (266-1 (2)).
  safe(() => {
    globalThis.document?.addEventListener('visibilitychange', onVisibility);
    globalThis.addEventListener?.('online', onOnline);
    globalThis.addEventListener?.('offline', onOnline);
  }, undefined)();
  return api;
}
export type RpcDiag = ReturnType<typeof createRpcDiag>;

/** The page's one log (one localStorage key). */
export const diagLog: DiagLog = createDiagLog();
