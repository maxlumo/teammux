/**
 * The board's unsaved work, per server (board #148, leader's rulings 13, 16, 20, 21 and 29). The
 * board has two hosts, the Board tab and the Hub drawer's embedded board, and the drawer can be
 * unmounted under the person (the window narrowed past its fit, a fold). So the working copy is
 * not the component's: it is ONE record in the server's state (memory only), keyed by the board's
 * project and "new" or the issue id, and that record IS the editor's state for every instance that
 * shows it (#126's shape: derive, never copy). An instance keeps only what is not shared (which
 * editor is open, the caret, the scroll).
 *
 * IDENTITY (ruling 29): the keys are data (a Map, so a project named `constructor` is a project);
 * every record gets an EPOCH from one counter of this store that never restarts, so a record made
 * later under the same key is another record. Every edit goes through one door per part and bumps
 * that part's revision; a send captures (epoch, revision), and a completion applies only to that
 * same record and revision, so newer work stays. An upload is a JOB with its own id that belongs to
 * the record it was staged into: it writes its entry and its token only while that record is
 * still the one under its key and its own entry is still there, so a removed chip or a Discard
 * retires it and its answer writes nothing (it never creates a record). An unmount does not retire
 * it (ruling 20).
 *
 * The BASE moves only forward, by the server's own `updated_at` kept on the record (ruling 20), for
 * every way it moves (`behind`; a Save's answer carries the time it wrote, review P2-R1): an
 * older answer is dropped, a list read must be strictly newer, and after a Save only a strictly
 * newer answer moves it again, so a read that began before the Save, and the late answer of an
 * older Save, cannot undo it; a field the
 * person did not change follows the base (#11's rebase), for every instance at once. Residual: the
 * server's time is in seconds, so two changes of one issue inside one second whose answers cross
 * can leave the older base until the next change; no text is lost. Every instance derives its
 * record from the map by key at render, so a clear (Create and a new-form Discard delete the new
 * record; Discard, Save and a post reset parts in place; a delete removes the issue's record) is
 * seen by a mounted twin in the same tick. Clean records are not pruned. The store owns the staged
 * images' thumbnails and revokes one when its entry leaves a record.
 */
import { untrack } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import type { Attachment, StagedTarget, JobHome } from './attachments.svelte.ts';
import { draftDirty, rebaseDraft, type IssueDraft } from './board.ts';

/** The new-issue form. */
export interface NewRecord { title: string; body: string; assignee: string; images: Attachment[]; rev: number; epoch: number }
/** An open issue's unsaved work: its edit on its base, and its note. */
export interface IssueRecord {
  draft: IssueDraft;
  /** The server text the edit started from (#11: dirty and the save patch are measured against it). */
  base: IssueDraft;
  bodyImages: Attachment[];
  editRev: number;
  note: string;
  agreement: boolean;
  noteImages: Attachment[];
  noteRev: number;
  /** The server's `updated_at` of the base. A direct read of the issue at the same time moves it (the
   * newest arrival of one version); a list read, or any read after a Save, must be strictly newer. */
  baseAt: number;
  savedOver: boolean;
  epoch: number;
}
/** What a send captured: the record (its epoch) and the part's revision. */
export interface Sent { epoch: number; rev: number }
/** Which editor a host had open: the new-issue form, an issue, or none. */
export type OpenEditor = 'new' | number | null;
export type BoardHost = 'tab' | 'drawer';
type IssuePart = 'edit' | 'note';

const newDirty = (r: NewRecord) => !!(r.title.trim() || r.body.trim() || r.assignee) || r.images.length > 0;
const issueDirty = (r: IssueRecord) => draftDirty(r.draft, r.base) || r.bodyImages.length > 0 || !!r.note.trim() || r.agreement || r.noteImages.length > 0;

export function createBoardDrafts(revoke: (url: string) => void = (url) => URL.revokeObjectURL(url)) {
  const news = new SvelteMap<string, NewRecord>();
  const issues = new SvelteMap<string, IssueRecord>();
  /** Issues deleted in this server's state: a twin's editor closes on it, and nothing recreates their record. */
  const gone = new SvelteMap<string, true>();
  const open = new Map<string, OpenEditor>();
  let epochs = 0; // never restarts, never reused
  const ik = (session: string, id: number) => `${session}\n${id}`;
  /** Board #158: the cancel of every upload job still in flight, by its entry's key (job keys are unique). */
  const cancels = new Map<string, () => void>();
  /** The ONE place an entry leaves a record: its thumbnail is revoked and its upload, if still in flight,
   * is cancelled (a removed chip, a Discard, a reset, a created or deleted record). */
  const drop = (lost: Attachment[]) => { for (const a of lost) { if (a.thumb) revoke(a.thumb); cancels.get(a.key)?.(); cancels.delete(a.key); } };
  const resetEdit = (r: IssueRecord) => { r.draft = { ...r.base }; drop(r.bodyImages); r.bodyImages = []; r.editRev++; };
  const resetNote = (r: IssueRecord) => { r.note = ''; r.agreement = false; drop(r.noteImages); r.noteImages = []; r.noteRev++; };
  const makeNew = (session: string): NewRecord => {
    const r = $state<NewRecord>({ title: '', body: '', assignee: '', images: [], rev: 0, epoch: ++epochs });
    news.set(session, r);
    return r;
  };
  const makeIssue = (key: string, server: IssueDraft, at: number): IssueRecord => {
    const r = $state<IssueRecord>({ draft: { ...server }, base: { ...server }, bodyImages: [], editRev: 0, note: '', agreement: false, noteImages: [], noteRev: 0, baseAt: at, savedOver: false, epoch: ++epochs });
    issues.set(key, r);
    return r;
  };
  /** The ONE order every way the base moves answers to (ruling 20, review P2-R1): `at`, a server
   * time, is behind the base when older, or equal to it after a Save or for a strict (list) read. */
  const behind = (r: IssueRecord, at: number, strict = false) => at < r.baseAt || (at === r.baseAt && (strict || r.savedOver));
  /** The base moves to `server`, and each field the person did not change follows it (#11). */
  const moveBase = (r: IssueRecord, server: IssueDraft) => {
    const next = rebaseDraft(r.draft, r.base, server);
    r.draft = next.draft; r.base = next.base;
  };
  /** A staged set of one record's part, and the job home it gives an upload: bound to THAT record. */
  const target = <R extends object>(key: string, current: () => R | undefined, ensure: () => R | undefined, list: (r: R) => Attachment[], setList: (r: R, l: Attachment[]) => void,
    text: (r: R) => string, setText: (r: R, t: string) => void, bump: (r: R) => void, epochOf: (r: R) => number): StagedTarget => {
    const now = current();
    return {
      id: `${key}|${now ? epochOf(now) : 'none'}`,
      entries: () => { const r = current(); return r ? list(r) : []; },
      // The board shows every entry, jobs in flight included (#148): its whole record is what it shows (#161).
      all() { return this.entries(); },
      update: (fn) => {
        const r = current() ?? ensure();
        if (!r) return;
        const before = list(r), next = fn(before);
        drop(before.filter((a) => !next.includes(a)));
        setList(r, next); bump(r);
      },
      text: () => { const r = current(); return r ? text(r) : ''; },
      setText: (t) => { const r = current() ?? ensure(); if (r) { setText(r, t); bump(r); } },
      home: (): JobHome | null => {
        const r = current() ?? ensure();
        if (!r) return null;
        const live = () => current() === r;
        return {
          id: `${key}|${epochOf(r)}`,
          add: (entries) => { if (live()) { setList(r, [...list(r), ...entries]); bump(r); } },
          settle: (jobKey, next) => {
            if (!live() || !list(r).some((a) => a.key === jobKey)) { if (next.thumb) revoke(next.thumb); return false; }
            setList(r, list(r).map((a) => (a.key === jobKey ? next : a))); bump(r);
            cancels.delete(jobKey); // settled: nothing left to cancel
            return true;
          },
          text: () => text(r),
          setText: (t) => { if (live()) { setText(r, t); bump(r); } },
          entries: () => (live() ? list(r) : []),
          live: (jobKey) => live() && list(r).some((a) => a.key === jobKey),
          mark: (jobKey, patch) => { if (live()) setList(r, list(r).map((a) => (a.key === jobKey ? { ...a, ...patch } : a))); },
          onRetire: (jobKey, cancel) => { if (live() && list(r).some((a) => a.key === jobKey)) cancels.set(jobKey, cancel); else cancel(); },
        };
      },
    };
  };

  return {
    peekNew: (session: string): NewRecord | undefined => news.get(session),
    peekIssue: (session: string, id: number): IssueRecord | undefined => issues.get(ik(session, id)),
    dirtyNew: (session: string) => { const r = news.get(session); return !!r && newDirty(r); },
    dirtyIssue: (session: string, id: number) => { const r = issues.get(ik(session, id)); return !!r && issueDirty(r); },
    /** What a send of the new form captures. */
    sentNew: (session: string): Sent | null => { const r = news.get(session); return r ? { epoch: r.epoch, rev: r.rev } : null; },
    /** What a send of an issue's part captures. */
    sentIssue: (session: string, id: number, part: IssuePart): Sent | null => {
      const r = issues.get(ik(session, id));
      return r ? { epoch: r.epoch, rev: part === 'edit' ? r.editRev : r.noteRev } : null;
    },
    /** The new form's one edit door. */
    editNew(session: string, fn: (r: NewRecord) => void) {
      const r = news.get(session) ?? makeNew(session);
      fn(r); r.rev++;
    },
    /** An issue's one edit door per part; the record is created on the server text the editor shows. */
    editIssue(session: string, id: number, server: IssueDraft, part: IssuePart, fn: (r: IssueRecord) => void) {
      const key = ik(session, id);
      if (gone.get(key)) return;
      const r = issues.get(key) ?? makeIssue(key, server, 0);
      fn(r);
      if (part === 'edit') r.editRev++; else r.noteRev++;
    },
    /** A read of the issue answered with the server's `updatedAt`: the base moves forward only. */
    observe(session: string, id: number, server: IssueDraft, updatedAt: number | undefined, strict = false) {
      const key = ik(session, id), r = issues.get(key), at = Number(updatedAt) || 0; // no time: the oldest
      if (gone.get(key)) return;
      if (!r) { makeIssue(key, server, at); return; }
      if (behind(r, at, strict)) return; // older than the base
      moveBase(r, server); r.baseAt = at; r.savedOver = false;
    },
    /** A Save succeeded: the base of THAT record takes what was saved, by the SAME forward-only test
     * as `observe` (`behind`), with the server's `updatedAt` this save wrote (review P2-R1): an
     * answer older than the base moves nothing. Two saves inside one second: the first answer to
     * arrive moves it, the other is behind it until the next newer read. An older server answers
     * no time: the base takes what was saved, as before. Separately, its edit is reset only if it
     * is still the revision that was sent; a committed save never becomes a failure. */
    saved(session: string, id: number, fields: Partial<IssueDraft>, sent: Sent | null, updatedAt?: number) {
      const r = issues.get(ik(session, id));
      if (!r || !sent || r.epoch !== sent.epoch) return;
      if (updatedAt == null || !Number.isFinite(Number(updatedAt))) { moveBase(r, { ...r.base, ...fields }); r.savedOver = true; }
      else if (!behind(r, Number(updatedAt))) { moveBase(r, { ...r.base, ...fields }); r.baseAt = Number(updatedAt); r.savedOver = true; }
      if (r.editRev === sent.rev) resetEdit(r);
    },
    /** A note was posted: the note part of THAT record is reset only if it is still what was sent. */
    posted(session: string, id: number, sent: Sent | null) {
      const r = issues.get(ik(session, id));
      if (r && sent && r.epoch === sent.epoch && r.noteRev === sent.rev) resetNote(r);
    },
    /** An issue was created from the form: THAT form's record goes, only if it is still what was sent. */
    created(session: string, sent: Sent | null) {
      const r = news.get(session);
      if (r && sent && r.epoch === sent.epoch && r.rev === sent.rev) { drop(r.images); news.delete(session); }
    },
    /** A confirmed Discard: the open editor's record resets in place. */
    discardIssue(session: string, id: number) {
      const r = issues.get(ik(session, id));
      if (r) { resetEdit(r); resetNote(r); }
    },
    discardNew(session: string) { const r = news.get(session); if (r) { drop(r.images); news.delete(session); } },
    /** The issue was deleted: its record and its unsaved work go. */
    deleted(session: string, id: number) {
      const key = ik(session, id), r = issues.get(key);
      gone.set(key, true);
      if (r) { drop([...r.bodyImages, ...r.noteImages]); issues.delete(key); }
    },
    /** Was this issue deleted (here or by a twin)? Its editor closes. */
    isGone: (session: string, id: number) => !!gone.get(ik(session, id)),
    /** The stager's target for the new form's images and body text. */
    newTarget(session: string): StagedTarget {
      return target<NewRecord>(`${session}\nnew`, () => news.get(session), () => makeNew(session), (r) => r.images, (r, l) => { r.images = l; },
        (r) => r.body, (r, t) => { r.body = t; }, (r) => { r.rev++; }, (r) => r.epoch);
    },
    /** The stager's target for an issue's body (the edit part) or its note. */
    issueTarget(session: string, id: number, server: IssueDraft, part: 'body' | 'note'): StagedTarget {
      const key = ik(session, id);
      return target<IssueRecord>(`${key}|${part}`, () => (gone.get(key) ? undefined : issues.get(key)), () => (gone.get(key) ? undefined : makeIssue(key, server, 0)),
        (r) => (part === 'body' ? r.bodyImages : r.noteImages), (r, l) => { if (part === 'body') r.bodyImages = l; else r.noteImages = l; },
        (r) => (part === 'body' ? r.draft.body : r.note), (r, t) => { if (part === 'body') r.draft.body = t; else r.note = t; },
        (r) => { if (part === 'body') r.editRev++; else r.noteRev++; }, (r) => r.epoch);
    },
    openIn: (host: BoardHost, session: string): OpenEditor => open.get(`${host}\n${session}`) ?? null,
    setOpen: (host: BoardHost, session: string, editor: OpenEditor) => { open.set(`${host}\n${session}`, editor); },
  };
}
export type BoardDrafts = ReturnType<typeof createBoardDrafts>;

/** What a Board gives `keepBoardDrafts`. */
export interface DraftBinding {
  host: BoardHost;
  cur(): string;
  /** The editor shown: the new form, an issue, or none. */
  editor(): OpenEditor;
  /** An editor is open or an open is under way (a request that came with the mount wins). */
  occupied(): boolean;
  /** Open that editor again (a remount). */
  resume(editor: 'new' | number): void;
}

/** Board #148, called once from a Board's init: each host remembers the editor it had open, and a
 * remount whose record is DIRTY opens that editor again, so its guarded exits still ask. The
 * record itself needs no wiring: the Board binds to it. */
export function keepBoardDrafts(store: BoardDrafts, b: DraftBinding): void {
  let resumed = false;
  $effect(() => {
    const cur = b.cur();
    if (resumed || !cur) return;
    resumed = true;
    untrack(() => {
      if (b.occupied()) return;
      const ed = store.openIn(b.host, cur);
      if (ed === 'new' ? store.dirtyNew(cur) : typeof ed === 'number' && store.dirtyIssue(cur, ed)) b.resume(ed!);
    });
  });
  let was: string | undefined;
  $effect(() => {
    const ed = b.editor(), cur = b.cur(), at = `${cur}|${ed}`;
    if (was === undefined) { was = at; return; }
    if (at !== was && cur) { was = at; untrack(() => store.setOpen(b.host, cur, ed)); }
  });
}
