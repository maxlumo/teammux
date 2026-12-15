import { gapWalkStep } from './hub.ts';

interface GapWalkRequest {
  session: string;
  floorTs: number;
  cursor: number | null | undefined;
}

interface GapWalkDeps<T extends { ts?: number }> {
  readPage(session: string, cursor: number): Promise<Parameters<typeof gapWalkStep<T>>[0]>;
  stillCurrent(session: string): boolean;
  mergePage(messages: T[]): void;
}

/** Walk the existing incremental gap, merging each page before requesting the
 * next. False means a room switch stopped the walk; read errors propagate. */
export async function walkFeedGap<T extends { ts?: number }>(
  { session, floorTs, cursor }: GapWalkRequest,
  { readPage, stillCurrent, mergePage }: GapWalkDeps<T>,
): Promise<boolean> {
  for (let i = 0; i < 50 && cursor; i++) {
    const page = await readPage(session, cursor);
    if (!stillCurrent(session)) return false;
    const { newer, next } = gapWalkStep(page, floorTs);
    if (newer.length) mergePage(newer);
    cursor = next;
  }
  return true;
}

// The live lists' bound (board #301; the owner, 12-14: "a big project feels sluggish, a session gets slower the
// longer it is used, and only a restart, which loads just the recent messages, helps").
//
// Measured (scripts/browser/hub-age.mjs, run 20261214T142250Z-3a0a84de): a page that took one day of a big room's
// rows held 20 times the nodes of a fresh open and cost 3 to 7 s per arriving message, because every live row was
// merged into the page's lists for its whole life. The cut brings each list back to its FIRST PAGE, in ITS OWN
// WALK's order, so a trimmed page is a fresh page by construction and the existing older walk reaches every row it
// dropped:
//   chat is walked by `seq` (hub_log before_seq, exclusive): it keeps exactly the rows at or above a seq S and its
//     cursor becomes S, whatever their times (a stepped clock cannot strand a row the walk asks for);
//   activity is walked by its (ts, id) pair (hub_activity before_ts/before_id, exclusive): it keeps a suffix of its
//     sorted list and its cursor becomes the first kept row's pair (equal times are ordered by id).
// A row with no seq (no id) cannot be walked back to, so it is never cut. A pending post's own row is never cut
// either (#257: the judge reads the post's id in the feed). The figures are each list's first page: chat past 150
// rows is cut to 100 (hub_log's page), activity past 900 to 600 (the server's first activity page, LOAD_EVENTS).

export const CHAT_BOUND = { over: 150, keep: 100 } as const;
export const ACT_BOUND = { over: 900, keep: 600 } as const;

export interface ActPair { ts: number; id: number }
interface ChatRow { seq?: number; id?: string | number }
interface ActRow { ts: number; id?: number }

const walked = (m: ChatRow): m is ChatRow & { seq: number } => typeof m.seq === 'number' && m.seq > 0;
const paired = (e: ActRow): e is ActRow & { id: number } => typeof e.id === 'number';
const order = (a: ActPair, b: ActPair) => (a.ts - b.ts) || (a.id - b.id);

/** The chat list cut at `seam` (the seq a server page began at), or, with none, past CHAT_BOUND.over walkable rows at
 * the CHAT_BOUND.keep-th newest seq. Rows whose id is in `keep` stay. `null` when no row is dropped. */
export function cutChat<T extends ChatRow>(feed: readonly T[], seam: number | null = null, keep: ReadonlySet<string> = new Set()): { feed: T[]; histSeq: number } | null {
  let at = seam;
  if (at === null) {
    const seqs = feed.filter(walked).map((m) => m.seq as number).sort((a, b) => b - a);
    if (seqs.length <= CHAT_BOUND.over) return null;
    at = seqs[CHAT_BOUND.keep - 1]!;
  }
  const kept = feed.filter((m) => !walked(m) || m.seq >= at! || (m.id !== undefined && keep.has(String(m.id))));
  return kept.length === feed.length ? null : { feed: kept, histSeq: at };
}

/** The activity list cut at `seam` (the pair a server page began at), or, with none, past ACT_BOUND.over paired rows
 * to its ACT_BOUND.keep newest. `null` when no row is dropped. */
export function cutActivity<T extends ActRow>(activity: readonly T[], seam: ActPair | null = null): { activity: T[]; actCursor: ActPair } | null {
  let at = seam;
  if (!at) {
    const pairs: ActPair[] = activity.filter(paired).map((e) => ({ ts: e.ts, id: e.id as number })).sort(order);
    if (pairs.length <= ACT_BOUND.over) return null;
    at = pairs[pairs.length - ACT_BOUND.keep]!;
  }
  const kept = activity.filter((e) => !paired(e) || order({ ts: e.ts, id: e.id as number }, at!) >= 0);
  return kept.length === activity.length ? null : { activity: kept, actCursor: at! };
}

/** What the Hub holds of a room's two lists and their walks. `actSeam`: the oldest pair of an activity poll's page
 * that said more rows lie behind it (the span below it is not loaded), remembered until it is cut at. */
export interface RoomLists<M, E> {
  feed: M[]; histSeq: number; histMore: boolean;
  activity: E[]; actCursor: ActPair | null; actMore: boolean;
  actSeam: ActPair | null;
}

/** The ONE bound: both lists cut by their own rule (chat at `chatSeam` when a page gave one), activity at its
 * remembered seam when there is one, which is then forgotten. A 'more' flag is set only on a list that was cut.
 * The same lists back (each the same reference) when nothing is cut. */
export function boundLists<M extends ChatRow, E extends ActRow>(s: RoomLists<M, E>, opts: { chatSeam?: number | null; pending?: readonly unknown[] } = {}): RoomLists<M, E> {
  const keep = new Set((opts.pending ?? []).map((p) => (p as { id?: unknown })?.id).filter((id): id is string => typeof id === 'string'));
  const seam = opts.chatSeam ?? null;
  const c = cutChat(s.feed, seam, keep);
  const a = cutActivity(s.activity, s.actSeam);
  // A seam that reaches the cut is always consumed (ruling 301-5 (4), note 61): above the cursor it becomes the
  // cursor, a row dropped or not; at or below it, the cursor never moves back.
  const raised = seam !== null && seam > s.histSeq;
  return {
    ...s,
    ...(c ? { feed: c.feed, histSeq: raised || seam === null ? c.histSeq : s.histSeq, histMore: true } : raised ? { histSeq: seam, histMore: true } : {}),
    ...(a ? { activity: a.activity, actCursor: a.actCursor, actMore: true } : {}),
    actSeam: null,
  };
}
