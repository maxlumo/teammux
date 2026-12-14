// Board #296: the Dashboard's Scheduled section, one row per pending wake of any project of the server, read
// from `hub_wake_list` (all), the one read `tmm wake list --all` makes. Pure.
import type { WakeRow } from '../core/ws-api.ts';
import { agoShort, listWhen, mentionTokens } from './hub.ts';

/** A pending wake past its time by more than this reads as late: a named SECOND COPY of the server's figure for a
 * fire it marks late (projects/wakes.rs LATE_SECS, 60 s), kept equal by hand (ruling 296-2 (i)). */
export const LATE_MS = 60_000;

export type WakeView = {
  id: number; session: string; from: string; to: string[]; first: string; whole: string;
  /** Local, the list's tiered form (`listWhen`). */
  when: string;
  late: boolean;
  /** How far away, the one short duration form (`agoShort`); '' when late. */
  rel: string;
  /** The project's name when the wake is ANOTHER project's (its session, when it has no name). */
  other: string;
  setAt: string;
  /** Board #297: a repeating wake's interval as tmm writes it (`30m`); '' for a one-shot. */
  every: string;
  /** Its last occurrence, local, and what it did (`posted`, or the skip's words); null before its first. */
  last: { when: string; word: string } | null;
};

/** The rows in the server's order (soonest first, by time then id); whom each wakes is read from its body by the
 * one address reader, each name once. A repeating COMMAND (board #297b) addresses nobody and reads as
 * `task every-<id>: <its argument list>`. */
export function wakeRows(wakes: WakeRow[], session: string, now: number): WakeView[] {
  const at = new Date(now);
  return wakes.map((w) => {
    const due = w.due_at * 1000;
    const late = now - due > LATE_MS;
    const text = w.argv ? `${w.body}: ${w.argv.join(' ')}` : w.body;
    return {
      id: w.id, session: w.session, from: w.sender, to: w.argv ? [] : [...new Set(mentionTokens(w.body))],
      first: text.split('\n')[0] ?? '', whole: text, when: listWhen(w.due_at, at), late,
      rel: late ? '' : agoShort(now, Math.max(now, due)),
      other: w.session === session ? '' : (w.project || w.session), setAt: listWhen(w.created_at, at),
      every: w.every ?? '',
      last: w.last_due != null && w.last_word ? { when: listWhen(w.last_due, at), word: w.last_word } : null,
    };
  });
}
