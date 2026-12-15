// Board #269 row 2 (ruling 269-4 (2), amended in note 59): what the Board holds of an issue's thread is ONE run of
// note numbers without a hole. Notes are numbered by position and never updated or deleted (store/board.rs), so the
// run is a slice of the thread, and the cursor is derived from it: earlier notes exist exactly when its lowest number
// is above 1, and the next read asks for the notes `before` that number. Pure: the Board calls these where an answer
// lands.

import type { BoardIssue } from '../core/ws.ts';

export type ThreadNote = { n: number };
/** An open issue as the Board holds it: every note numbered (threadOf). */
export type ThreadIssue = Omit<BoardIssue, 'notes'> & { notes: number | (Exclude<BoardIssue['notes'], number>[number] & ThreadNote)[] };

const low = (notes: readonly ThreadNote[]) => notes[0]?.n ?? 0;
const high = (notes: readonly ThreadNote[]) => notes.at(-1)?.n ?? 0;
/** The two slices overlap or are adjacent. */
const touch = (a: readonly ThreadNote[], b: readonly ThreadNote[]) => low(a) <= high(b) + 1 && high(a) >= low(b) - 1;

/** The run with `page` joined in, by number. Of two copies of one number the one whose `superseded_by` is set wins,
 * whichever read landed last: it only ever goes from null to one number (the next agreement after a note never
 * changes), so a stale read that still touches the run cannot turn a superseded note back to current (note 61). */
function merged<T extends ThreadNote & { superseded_by?: number | null }>(run: readonly T[], page: readonly T[]): T[] {
  const by = new Map<number, T>();
  for (const note of run) by.set(note.n, note);
  for (const note of page) if (!by.get(note.n)?.superseded_by) by.set(note.n, note);
  return [...by.values()].sort((a, b) => a.n - b.n);
}

/** The highest number held, 0 for none: the 'new note' base read at open. */
export const highestNote = high;
/** An action row open on note `open` (-1: none) still has its note in the run; it closes when the note leaves. */
export const actsHeld = (run: number | readonly ThreadNote[] | undefined, open: number | string) =>
  typeof open !== 'number' || open === -1 || (Array.isArray(run) && run.some((note) => note.n === open));
/** Earlier notes exist: the lowest number held is above 1. */
export const hasEarlier = (run: readonly ThreadNote[]) => low(run) > 1;
/** The cursor of the next earlier read: the lowest number held. */
export const earlierCursor = (run: readonly ThreadNote[]) => low(run);

/** A NEWEST page landed: merged when it touches the run; it REPLACES the run when it lies wholly ABOVE it (the
 * thread grew by more than a page meanwhile); it is a stale answer, dropped, when it lies wholly BELOW it (a newer
 * read landed first: notes are never deleted, so a true newest page cannot end below what is held). */
export function withNewest<T extends ThreadNote>(run: readonly T[], page: readonly T[]): T[] {
  if (run.length === 0) return [...page];
  if (page.length === 0) return [...run];
  if (touch(run, page)) return merged(run, page);
  return low(page) > high(run) ? [...page] : [...run];
}

/** An EARLIER page landed: merged when it touches the run; `null` when the run moved meanwhile and it no longer
 * does (the caller drops it silently: it did not fail, nothing is added). */
export function withEarlier<T extends ThreadNote>(run: readonly T[], page: readonly T[]): T[] | null {
  if (page.length === 0) return [...run];
  return touch(run, page) ? merged(run, page) : null;
}

/** An issue's answer as the Board holds it: its notes are the run with them landed as a NEWEST page (`held` is the run
 * it already holds, [] at an open). A gateway older than #44 sends no `n`; its answer is the whole thread in order
 * (it knows no view), so its notes are numbered by position. A count (the list's form) is kept as it is. */
export function threadOf<I extends { notes: number | { n?: number }[] }>(issue: I, held: readonly ThreadNote[] | number | undefined):
  Omit<I, 'notes'> & { notes: number | (Exclude<I['notes'], number>[number] & ThreadNote)[] } {
  type Note = Exclude<I['notes'], number>[number] & ThreadNote;
  if (!Array.isArray(issue.notes)) return issue as Omit<I, 'notes'> & { notes: number };
  const page = issue.notes.map((note, i) => (typeof note.n === 'number' ? note : { ...note, n: i + 1 }) as Note);
  return { ...issue, notes: withNewest((Array.isArray(held) ? held : []) as readonly Note[], page) };
}
