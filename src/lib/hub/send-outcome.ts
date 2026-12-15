// Board #257: what became of a post, and the one id it keeps while its outcome is unknown.
//
// A post whose answer never came may have been recorded (the owner's report, 2026-12-10: the message in the room,
// the same text back in the composer, nothing said). The connection says whether the frame was WRITTEN
// (`RpcClientError.outcome`, core/connection.ts), so three outcomes are told apart (ruling 257-2 (5)):
//   refused  the gateway answered with an error: nothing was recorded; the draft comes back as before;
//   unsent   refused before the frame was written: the gateway never saw it; the draft comes back as before;
//   unknown  written, no answer: the draft comes back WITH a line, and the composer empties by itself when the
//            feed shows the message's id.
// The id is the client's (`hub_post`'s `id`, cap `post_id`): one id per EXACT content (room, text, quote), so sending
// the same draft again is the same message to a gateway that records it once, and any edit is a new message
// (ruling 257-2 (3)).

import { diagLog } from '../core/rpc-diag.ts';
import { ALL_TARGET } from './hub-composer.ts';
import type { FeedbackValue } from '../ui/feedback-lifetime.ts';

export type PostOutcome = 'refused' | 'unsent' | 'unknown';

/** The outcome of a failed post, from the error the connection gave. */
export function outcomeOf(error: unknown): PostOutcome {
  const e = error as { code?: unknown; outcome?: unknown } | null;
  if (typeof e?.code === 'number') return 'refused';
  return e?.outcome === 'unknown' ? 'unknown' : 'unsent';
}

/** A message id the gateway accepts: 8 to 64 characters of [A-Za-z0-9_-] (here 22, from 16 random bytes). */
export function newPostId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return btoa(String.fromCharCode(...bytes)).replace(/\+/gu, '-').replace(/\//gu, '_').replace(/=+$/u, '');
}

/** An attachment of a pending post, as stored: its reference, never its bytes or its thumbnail (an object URL). */
export type PendingAtt = { path: string; kind: 'image' | 'file'; name: string; n: number };
export type PendingQuote = { id: string; from: string; preview: string };
/** A post staged BEFORE its frame is dispatched (rulings 257-5, 257-6, the leader's placement note 33). `text` is the
 * body as sent (references expanded, addressing added): the content the id belongs to. `raw`, `atts` and `quote` are
 * the draft a restore puts back. An entry lives only while its outcome belongs to a draft: `flight` until its answer;
 * `waiting` for its room to be shown; `restored` while the composer holds exactly its content. `written`: an attempt
 * under this id may have reached the gateway (an unknown outcome, or a flight left by a page that is gone), so the
 * line is owed; only the gateway's word about the id (a success, a duplicate, a refusal) clears it, never a retry that
 * did not leave (validator-2 note 34). `quiet`: the person dismissed the line. */
export type PendingPost = { id: string; text: string; raw: string; re: string | null; quote: PendingQuote | null; atts: PendingAtt[]; to: string; state: 'flight' | 'waiting' | 'restored'; written: boolean; quiet: boolean };
/** Where the entries live: beside the room's draft, in the Hub's per-server prefs (`hubPrefs`, key tmux_hub_pending). */
export type PendingStore = { pendingPosts(room: string): unknown[]; setPendingPosts(room: string, list: PendingPost[]): void };
/** At most this many per room; the oldest goes first. */
export const PENDING_BOUND = 8;
/** The composer as the judge reads it. */
export type DraftNow = { raw: string; atts: readonly { path: string }[]; re: string | undefined; to?: string };

const STATES = new Set(['flight', 'waiting', 'restored']);
/** An entry is read whole or dropped (note 33 (6)): every field of its shape, attachments included. */
const isPending = (v: unknown): v is PendingPost => {
  const e = v as PendingPost | null;
  return !!e && typeof e.id === 'string' && typeof e.text === 'string' && typeof e.raw === 'string' && STATES.has(e.state)
    && (e.re === null || typeof e.re === 'string') && typeof e.to === 'string' && typeof e.written === 'boolean' && typeof e.quiet === 'boolean'
    && (e.quote === null || (typeof e.quote?.id === 'string' && typeof e.quote.from === 'string' && typeof e.quote.preview === 'string'))
    && Array.isArray(e.atts) && e.atts.every((a) => typeof a?.path === 'string' && (a.kind === 'image' || a.kind === 'file') && typeof a.name === 'string' && typeof a.n === 'number');
};

/** The draft holds EXACTLY what the entry carried: its text, its attachments by reference in order, its quote (L1), and,
 * when the composer says it, its recipient (a press to another is another message, round 3). */
export function holds(e: PendingPost, now: DraftNow): boolean {
  return now.raw === e.raw && (now.re ?? null) === (e.re ?? null) && (now.to === undefined || now.to === e.to)
    && now.atts.length === e.atts.length && now.atts.every((a, i) => a.path === e.atts[i]!.path);
}

/** The posts of each room whose answer has not come, over the store. Ids are per content: the same content in a room
 * is sent again under its entry's id for as long as the entry lives (L2). `inFlight` is this page's own posts still
 * awaiting their answer; a `flight` entry that is not one of them was left by a page that is gone, and its outcome is
 * unknown (257-5 (1)). */
export function createPendingPosts(store: PendingStore, make: () => string = newPostId) {
  const inFlight = new Set<string>();
  const list = (room: string) => store.pendingPosts(room).filter(isPending);
  // `was`: the list this change was made from; when every entry is the same object, nothing changed and nothing is
  // written (257-9 (iii)): the judge runs at every keystroke.
  const put = (room: string, entries: PendingPost[], was?: PendingPost[]) => {
    const next = entries.slice(-PENDING_BOUND);
    if (was && next.length === was.length && next.every((e, i) => e === was[i])) return;
    store.setPendingPosts(room, next);
  };
  const edit = (room: string, id: string, fn: (e: PendingPost) => PendingPost | null) =>
    put(room, list(room).flatMap((e) => (e.id === id ? [fn(e)].filter((x): x is PendingPost => !!x) : [e])));
  return {
    /** The room's pending posts, by the ONE definition (the stored list filtered by isPending; #301's bound reads it). */
    pending: (room: string): PendingPost[] => list(room),
    /** Stage a post before its frame goes; the id is the one its exact content already has in this room, else new. */
    stage(room: string, post: { text: string; raw: string; re: string | undefined; quote: PendingQuote | null; atts: PendingAtt[]; to: string }): string {
      const entries = list(room);
      const same = entries.find((e) => e.text === post.text && e.re === (post.re ?? null));
      const id = same?.id ?? make();
      put(room, [...entries.filter((e) => e !== same), { ...post, re: post.re ?? null, id, state: 'flight', written: same?.written ?? false, quiet: false }]);
      inFlight.add(id);
      // Board #266 (temporary): the post's chip KIND and attachment count, never its text or its recipient's name.
      const kind = post.to === ALL_TARGET ? 'all' : post.to.startsWith('team:') ? 'team' : post.to ? 'one' : 'none';
      diagLog.post(id, { chip: kind, attachments: post.atts.length });
      return id;
    },
    /** The gateway answered (a success or a duplicate): the entry leaves. */
    answered(room: string, id: string) { inFlight.delete(id); edit(room, id, () => null); },
    /** No answer, or a refusal. `shown`: the draft went back into the composer at once. A refusal is the gateway's
     * word that nothing was recorded; a retry that never left says nothing about an earlier written attempt. */
    failed(room: string, id: string, outcome: PostOutcome, shown: boolean) {
      inFlight.delete(id);
      edit(room, id, (e) => {
        const written = outcome === 'unknown' || (outcome === 'unsent' && e.written);
        if (shown && !written) return null; // its draft is back and there is nothing to say
        return { ...e, written, state: shown ? 'restored' : 'waiting' };
      });
    },
    /** The person dismissed the line about `id`: it is not shown again. */
    dismissed(room: string, id: string) { edit(room, id, (e) => ({ ...e, quiet: true })); },
    /** Judge a shown room's entries against its loaded feed (`seen`: the ids it holds) and the composer. `showing`: the
     * room has just been shown (after its feed read): a restored entry still alive is put back WHOLE (the app may have
     * written the text alone: a room change, a reload; 257-9 (ii)), and a waiting one is restored into an empty composer
     * or leaves beside another draft. Otherwise only a restored entry is followed: the feed showing its id ends it, and
     * an edit does when `edited` says the PERSON acted on the composer, its quote or its attachments since the last
     * judge (a person's act is recorded at the gesture, never inferred from state).
     * Returns `empty` (an entry's id is in the room and the draft holds exactly it), `restore` (the draft to put back)
     * and `line` (the written entry whose content IS the draft now: the line speaks only about its own draft). */
    judge(room: string, seen: ReadonlySet<string>, now: DraftNow, showing: boolean, edited = false): { empty: boolean; restore: PendingPost | null; line: PendingPost | null } {
      let empty = false;
      let restore: PendingPost | null = null;
      const blank = !now.raw && !now.atts.length && !now.re;
      const keep: PendingPost[] = [];
      const was = list(room);
      for (const raw of was) {
        if (inFlight.has(raw.id)) { keep.push(raw); continue; }
        const e = raw.state === 'flight' ? { ...raw, state: 'waiting' as const, written: true } : raw;
        if (seen.has(e.id)) { if (holds(e, now)) empty = true; continue; }
        if (e.state === 'restored') {
          // At a showing the app may have written the text alone (a room change, a reload): put back whole. A
          // composer holding other text is another draft: the entry leaves beside it.
          const whole = showing && !restore && (blank || now.raw === e.raw);
          if (whole) restore = e;
          if (whole || (!showing && (!edited || holds(e, now)))) keep.push(e);
          continue;
        }
        if (!showing) { keep.push(e); continue; }
        if (blank && !restore) {
          restore = e;
          if (e.written) keep.push({ ...e, state: 'restored' });
        } // beside another draft it leaves (note 33 (B))
      }
      put(room, keep, was);
      const draft = restore ? { raw: restore.raw, atts: restore.atts, re: restore.re ?? undefined, to: restore.to } : empty ? { raw: '', atts: [], re: undefined } : now;
      const line = keep.find((e) => e.state === 'restored' && e.written && !e.quiet && holds(e, draft)) ?? null;
      return { empty, restore, line };
    },
  };
}

/** The line for an unknown outcome, chosen by what the gateway announced at login BEFORE the words are chosen
 * (ruling 257-2 (4)): one that records a message once (`post_id`) makes sending again safe; an older one does not. */
export const unconfirmedKey = (caps: readonly string[] | undefined) => (caps?.includes('post_id') ? 'hubPostUnconfirmed' : 'hubPostMaybeSent');

/** #257's line for an unknown outcome, with (board #266, temporary) a control that copies that post's diagnostic. */
export function unconfirmedLine(caps: readonly string[] | undefined, postId: string, t: (key: string) => string): FeedbackValue {
  return { kind: 'error', message: t(unconfirmedKey(caps)), copy: { label: t('hubCopyDiagnostic'), done: t('copied'), failed: t('hubCopyDiagnosticFailed'), text: () => diagLog.text(postId) || JSON.stringify({ v: 1, postId, none: 'no record on this page' }) } };
}
