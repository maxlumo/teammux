// The ONE attachment pipeline (board #25, #329): paste or pick → stage →
// upload under <ws>/.tmm/uploads/ → a `[img:n]` / `[file:n]` token at the
// caret → the token swapped for the real ref when the text is saved
// (`attachmentBody`, hub-composer.ts). The chat Composer and the Board's
// editors each own one stager; the code — downscale, encode, upload, the
// staleness guard, the failed chip — exists once, here. Moved out of
// Hub.svelte unchanged (board #329); the history of each rule stays with it.
import type { WsApi } from '../core/ws.ts';
import { t } from '../core/i18n.svelte.ts';
import { imageId, uploadImagePath, uploadFilePath, pastedFiles, textIsThePaste } from './hub.ts';
import { attachToken, attachmentBody } from './hub-composer.ts';
import { uploadFile } from '../files/http-upload.ts';

// ── Attach an image (owner, 2026-08-26: "我发送图片时可以有一个小的+按钮，
// 上传到项目下…创建临时目录，随机图片 id，并且转 webp…限制一下原图"). The
// picked image is downscaled CLIENT-side to the models' effective ceiling —
// Claude reads best at ≤1568px on the long edge and GPT caps at 2048, so
// 1568 serves both and a 12 MB phone photo becomes a ~100 KB webp before it
// crosses the wire. Encoding prefers webp; WebKit cannot ENCODE webp, so the
// blob's own type decides the extension (jpeg there). The upload lands in
// <ws>/.tmm/uploads/ through the ONE upload core the file browser uses
// (`uploadFile`, #23's HTTP channel; board #25 retired `fs_upload`), and the
// text gains a `![](path)` at save time — an image is a reference, never
// bytes, and every surface renders it through ChatImage.
export const IMG_EDGE = 1568;
// The transport no longer limits an attachment (#23's channel streams any
// size), so this is a CHAT-SIZE policy (board #25, orchestrator 18:37): an
// attachment is a COPY into <ws>/.tmm/uploads that nothing prunes, and the
// host's disk filled to 0 MB on 2026-11-05. A larger file belongs in Files,
// or the agent is pointed at its path, which the failed chip says.
export const FILE_CAP = 32 * 1024 * 1024;

/** A staged attachment. A FAILED one is a chip too (review, 2026-09-03: an
 * oversized file or a failed upload only console.warned, so the user could
 * not tell what the message would carry): no path, no token, no number —
 * rendered in the error state with its reason, removable, and it BLOCKS
 * save until removed. Nothing about an attachment is ever silent. `key` is
 * the each-key: a path for a staged one, a fresh id for a failed one (two
 * failures of the same file are two chips). `n` is the token number the
 * text carries at the INSERTION POINT (owner, 2026-08-26: "要让我能够看到图
 * 片插入的相对位置在哪里"); `thumb` an object URL for a picked image. */
export type Attachment = { key: string; path: string; kind: 'image' | 'file'; name: string; n: number; thumb: string; error?: string; uploading?: boolean; waiting?: boolean };
/** Board #148: an upload's own transfer-slot wait, reported to the job's entry. */
export type JobWatch = { waiting(on: boolean): void };

/** Board #148: a staged set and its text OWNED BY A STORE (the board's working copy), not by the
 * stager. `id` names the record and field it edits (stable across calls while that record lives). */
export type StagedTarget = { id: string; entries(): Attachment[]; update(fn: (entries: Attachment[]) => Attachment[]): void; text(): string; setText(text: string): void; home(): JobHome | null };
/** An upload job's home: the ONE record it was staged into. It writes only while that record is still
 * the one under its key; `settle` answers false (and writes nothing) once the job's entry is gone. */
export type JobHome = { id: string; add(entries: Attachment[]): void; settle(key: string, next: Attachment): boolean; text(): string; setText(text: string): void; entries(): Attachment[];
  /** The ONE liveness question a job asks before every request it starts: its record is the one it
   * was staged into and its own entry is still there (board #148 ruling 36). */
  live(key: string): boolean;
  /** The job's state on its entry (waiting for a slot or not), read by every host; not an edit. */
  mark(key: string, patch: Partial<Attachment>): void;
  /** Board #158: `cancel` runs when the job's entry leaves its record (its chip removed, a Discard, the
   * record reset or gone): the store's one departure. It is forgotten once the job settles. */
  onRetire(key: string, cancel: () => void): void };

export type StagerHost = {
  /** The RPCs the uploads go through, the host's own server's (board #335
   * ②b-3). A module, not a component: it has no context to read, so its
   * host hands it the api it read at init. */
  api: Pick<WsApi, 'fsMkdir' | 'fsStat' | 'fsUploadBegin' | 'fsUploadResume' | 'fsUploadAbort'>;
  /** The project directory uploads land under (none: nothing stages). */
  ws: () => string | null | undefined;
  getText: () => string;
  setText: (text: string) => void;
  /** Where the tokens land: the caret's last position, else the end. */
  caret?: () => number | null | undefined;
  focus?: () => void;
  /** Board #148: when given, the staged set and its text are this target's (the store's record),
   * captured when a stage starts: a job lands into its own target by its own id, whoever is
   * mounted by then, and ends done or failed. Without it the stager keeps its own set (the chat). */
  target?: () => StagedTarget | null;
};

async function encodeImage(file: File): Promise<{ blob: Blob; ext: string }> {
  const bmp = await createImageBitmap(file);
  const k = Math.min(1, IMG_EDGE / Math.max(bmp.width, bmp.height));
  const w = Math.max(1, Math.round(bmp.width * k)), h = Math.max(1, Math.round(bmp.height * k));
  const canvas = document.createElement('canvas');
  canvas.width = w; canvas.height = h;
  canvas.getContext('2d')!.drawImage(bmp, 0, 0, w, h);
  bmp.close?.();
  const blob = await new Promise<Blob | null>((res) => canvas.toBlob(res, 'image/webp', 0.85));
  const out = blob?.type === 'image/webp' ? blob
    : await new Promise<Blob | null>((res) => canvas.toBlob(res, 'image/jpeg', 0.85));
  if (!out) throw new Error('encode failed');
  return { blob: out, ext: out.type === 'image/webp' ? 'webp' : 'jpg' };
}

const errText = (err: unknown) => String((err as Error)?.message ?? err ?? '');

/** The job retired before this step: the caller returns (or skips the file) and writes nothing. */
const RETIRED = Symbol('retired');
/** THE one owner of a store-owned job's liveness question (board #160, code-quality.md § 1.6): every
 * request the job starts goes through here, asked right before it starts (check-then-act, ruling 36): a
 * request already out completes, and only #158's signal cancels a transfer. The predicate is the STAGE's
 * (some job of it still live: mkdir, the .gitignore steps) or one job's (its encode, its put). */
async function step<T>(live: () => boolean, request: () => Promise<T>): Promise<T | typeof RETIRED> {
  return live() ? request() : RETIRED;
}

/** Paste and picker share one route into a stager. Office image renderings
 * beside real text remain native text pastes, not duplicate attachments. */
export function attachPaste(e: ClipboardEvent, stage: (files: File[]) => unknown): void {
  const files = pastedFiles(e.clipboardData);
  if (!files.length) return;
  if (textIsThePaste(e.clipboardData?.getData('text/plain'), files)) return;
  e.preventDefault();
  stage(files);
}

export function createStager(host: StagerHost) {
  const { fsMkdir, fsStat, fsUploadBegin, fsUploadResume, fsUploadAbort } = host.api;
  // One file, sliced chunk by chunk, never read whole or base64'd.
  const api = { begin: fsUploadBegin, resume: fsUploadResume, abort: fsUploadAbort };
  // Uploads waiting for a transfer slot (board #134, leader note 2): the composer says Waiting, not
  // uploading, while one is. Booked PER GENERATION like the stage jobs (validator #134): a stale job's
  // upload still waits, but it is not the composer on screen, so it says nothing there.
  let waitingGens = $state<number[]>([]);
  // Board #158: `signal` is the job's own: aborted where the job is retired, it cancels the upload in either
  // state (waiting: it leaves the line and never begins; running: the request and its session are aborted, so
  // the gateway removes the part). A retired job's UploadCancelled lands in its catch, which writes nothing.
  const put = async (dest: string, blob: Blob, gen: number, signal: AbortSignal | undefined, watch?: JobWatch) => {
    let waits = false;
    const done = () => {
      if (!waits) return;
      waits = false;
      watch?.waiting(false);
      const at = waitingGens.indexOf(gen);
      if (at >= 0) waitingGens = waitingGens.filter((_, i) => i !== at);
    };
    try {
      await uploadFile({ dest, size: blob.size, source: async (start, end) => blob.slice(start, end), api, signal,
        onWaiting: () => { waits = true; waitingGens = [...waitingGens, gen]; watch?.waiting(true); },
        onProgress: done });
    } finally { done(); }
  };
  // The uploads dir ignores itself, written only when MISSING (board #25
  // round 1, validator-2 S1): the channel holds one upload per destination
  // ("upload in progress", upload.rs `begin`), so writing it on every stage
  // failed every file of a second, overlapping job. A lost race on this one
  // file is fine: another writer is writing the same two bytes, and if that
  // one fails, the next stage finds it missing and writes it.
  // `gen` is the stage job's (validator #134): the stat may answer after a clear(), and the wait it then
  // books must be that job's, never the live set's.
  // `live` is a store-owned stage's (board #148); the chat's jobs pass none, so their stats are unconditional.
  const ignoreSelf = async (path: string, gen: number, live: () => boolean = () => true, watch?: JobWatch) => {
    const present = () => fsStat(path).then(() => true, () => false);
    const found = await step(live, present);
    // Retired before its first request: the caller's stage ends here (as the board's guard after mkdir did).
    if (found === RETIRED) return RETIRED;
    if (found) return;
    // The stat answered after a clear(): this job is stale, and its completion is a no-op (leader #134
    // note 15). The next stage writes the file if it is still missing. A store-owned job also stops once
    // none of its own entries is live (board #148).
    try {
      // The uploads dir's own file serves every later job and is 2 bytes: no job's retirement cancels it.
      if (await step(() => gen === attachGen && live(), () => put(path, new Blob(['*\n']), gen, undefined, watch)) === RETIRED) return;
    } catch (err) {
      if (/upload in progress/.test(errText(err))) return;
      // The recovery stat is a request too: a retired store-owned job starts none (board #148 round 3).
      const recovered = await step(live, present);
      if (recovered === RETIRED || recovered) return;
      throw err;
    }
  };
  // The staged set's generation: bumped whenever it is invalidated (project
  // switch, explicit clear). An async stage job snapshots it at entry and
  // refuses to touch the staged set or the text once stale — without this,
  // an upload finishing AFTER a project switch refilled the NEW room's
  // composer with the OLD room's attachment (lead review, board #25).
  let attachGen = $state(0);
  // In-flight stage jobs, each remembering the GENERATION it belongs to. A
  // list and not a flag (paste + picker overlap; a flag dropped the gate when
  // the first job finished), and per-generation so `attaching` answers for
  // the set on screen: a stale job neither holds the new set closed nor —
  // via its finally — unlocks a job the new set started, because every job
  // adds and removes only its OWN entry (lead review, board #25).
  let jobGens = $state<number[]>([]);
  // Board #158: the in-flight jobs' cancels. clear() is the chat's one retirement of a job (its chips exist
  // only once their files are up), and it aborts them all; each job removes its own when it ends.
  const inFlight = new Set<AbortController>();
  let pending = $state<Attachment[]>([]);
  let attachSeq = 1;
  const failedAttachment = (f: File, error: string): Attachment => ({
    key: `err-${imageId()}`, path: '', kind: f.type?.startsWith('image/') ? 'image' : 'file',
    name: f.name, n: 0, thumb: '', error,
  });

  // A store-owned set's jobs take the generation at their stage (clear() never bumps it in that mode).
  if (host.target) return targetStager(host, host.target, () => attachGen, put, ignoreSelf, failedAttachment);
  return {
    get pending() { return pending; },
    set pending(v: Attachment[]) { pending = v; },
    get attaching() { return jobGens.includes(attachGen); },
    /** An attachment of this composer waits for a transfer slot (board #134): nothing of it is sent yet. */
    get waiting() { return waitingGens.includes(attachGen); },
    /** A failed chip is not content, and while one is staged nothing saves. */
    get failed() { return pending.some((a) => a.error); },
    /** Text or at least one good attachment. */
    sendable(text: string) { return !!text.trim() || pending.some((a) => !a.error); },
    /** `raw` with every token swapped for its ref, in place. */
    body(raw: string) { return attachmentBody(raw, pending); },
    /** The numbering restarts once a set has been delivered. */
    resetSeq() { attachSeq = 1; },

    remove(i: number) {
      const a = pending[i];
      if (!a) return;
      if (a.n) {
        const tok = attachToken(a);
        // Strip the token (and one adjacent space) wherever the user left it.
        host.setText(host.getText().replace(new RegExp(`\\s?${tok.replace(/[[\]]/g, '\\$&')}`), ''));
      }
      if (a.thumb) URL.revokeObjectURL(a.thumb);
      pending = pending.filter((_, j) => j !== i);
      if (!pending.length) attachSeq = 1;
    },

    clear() {
      attachGen++; // any in-flight stage job is now stale — it must not refill
      for (const job of inFlight) job.abort(); // ...and its upload is cancelled (#158)
      inFlight.clear();
      for (const a of pending) if (a.thumb) URL.revokeObjectURL(a.thumb);
      pending = [];
      attachSeq = 1;
    },

    async stage(files: File[]) {
      const ws = host.ws();
      if (!ws || !files.length) return;
      // The file dialog blurs the box but the selection survives; a paste's
      // caret is live.
      let at = host.caret?.() ?? host.getText().length;
      // Generation snapshot: every await below is a chance for the user to
      // switch context (clear() bumps the gen and cancels this job's upload,
      // #158). A stale job must never touch the staged set, the text or the
      // sequence counter again.
      const gen = attachGen;
      const stale = () => gen !== attachGen;
      const job = new AbortController();
      inFlight.add(job);
      jobGens = [...jobGens, gen];
      try {
        await fsMkdir(`${ws}/.tmm/uploads`); // create_dir_all — idempotent
        if (stale()) return;
        // Self-gitignored like the other .tmm runtime dirs — an attachment
        // must never show up in the project's `git status`.
        await ignoreSelf(`${ws}/.tmm/uploads/.gitignore`, gen);
        if (stale()) return;
        for (const f of files) {
          let item: Attachment;
          // Per FILE: one bad file must not take the others down with it, and
          // its failure must land as a chip the user can see and remove.
          try {
            if (f.type.startsWith('image/')) {
              // Images are re-encoded (webp, capped long edge).
              const { blob, ext } = await encodeImage(f);
              if (stale()) return;
              const path = uploadImagePath(ws, imageId(), ext);
              await put(path, blob, gen, job.signal);
              if (stale()) return;
              item = { key: path, path, kind: 'image', name: f.name, n: attachSeq++, thumb: URL.createObjectURL(f) };
            } else {
              // Everything else lands BYTE-IDENTICAL under its own name.
              if (f.size > FILE_CAP) {
                // No await since the last check, so the verdict still holds.
                pending = [...pending, failedAttachment(f, t('hubAttachTooLarge').replace('{mb}', String(FILE_CAP / 1024 / 1024)))];
                continue;
              }
              const path = uploadFilePath(ws, imageId(), f.name);
              await put(path, f, gen, job.signal);
              if (stale()) return;
              item = { key: path, path, kind: 'file', name: f.name, n: attachSeq++, thumb: '' };
            }
          } catch (err) {
            // The throw came out of an await, so the context may have changed
            // under it: a guard, not a return — the loop goes on.
            if (!stale()) pending = [...pending, failedAttachment(f, t('hubAttachFailed').replace('{err}', errText(err)))];
            continue;
          }
          // No await between the last check and these mutations — the commit
          // is atomic with the verdict that this job's set is still on screen.
          pending = [...pending, item];
          // The visible position marker, at the caret.
          const tok = attachToken(item);
          const text = host.getText();
          const pre = text.slice(0, at), post = text.slice(at);
          const sep = pre && !/\s$/.test(pre) ? ' ' : '';
          host.setText(`${pre}${sep}${tok}${post}`);
          at += sep.length + tok.length;
        }
        if (!stale()) host.focus?.(); // never the editor of a context that replaced this one
      } catch (err) {
        // The uploads dir itself could not be prepared: every file of this job
        // failed, and each says so as a chip (same staleness guard as above).
        if (!stale()) pending = [...pending, ...files.map((f) => failedAttachment(f, t('hubAttachFailed').replace('{err}', errText(err))))];
      } finally {
        // Remove exactly THIS job's entry — never a blanket reset.
        inFlight.delete(job);
        const i = jobGens.indexOf(gen);
        if (i >= 0) jobGens = [...jobGens.slice(0, i), ...jobGens.slice(i + 1)];
      }
    },
  };
}

export type Stager = ReturnType<typeof createStager>;

/** Board #148: the stager over a store-owned set. Every staged file is a JOB with its own id: its
 * entry enters the target as uploading at the stage, and the same entry becomes done (its token
 * written into the target's text) or failed. Nothing goes stale with the host: the target was
 * captured before the first await, and the job lands there. */
function targetStager(host: StagerHost, of: () => StagedTarget | null, genNow: () => number, put: (dest: string, blob: Blob, gen: number, signal: AbortSignal | undefined, watch?: JobWatch) => Promise<void>,
  ignoreSelf: (path: string, gen: number, live?: () => boolean, watch?: JobWatch) => Promise<typeof RETIRED | undefined>, failedAttachment: (f: File, error: string) => Attachment) {
  const entries = () => of()?.entries() ?? [];
  return {
    get pending() { return entries(); },
    get attaching() { return entries().some((a) => a.uploading); },
    /** #134: a job of the record this host shows waits for a transfer slot: its entry says so, for every host. */
    get waiting() { return entries().some((a) => a.waiting); },
    get failed() { return entries().some((a) => a.error); },
    sendable(text: string) { return !!text.trim() || entries().some((a) => !a.error && !a.uploading); },
    body(raw: string) { return attachmentBody(raw, entries()); },
    resetSeq() {},
    remove(i: number) {
      const into = of(), a = into?.entries()[i];
      if (!into || !a) return;
      if (a.n) { const tok = attachToken(a); into.setText(into.text().replace(new RegExp(`\\s?${tok.replace(/[[\]]/g, '\\$&')}`), '')); }
      into.update((l) => l.filter((x) => x !== a));
    },
    /** The set is the store's: an editor going away clears nothing. */
    clear() {},
    async stage(files: File[]) {
      const ws = host.ws(), gen = genNow();
      // The job's home and the paste-time insertion point, taken BEFORE the first await: the
      // answer belongs to that record (ruling 29), and lands at that caret while the editor that
      // started it is still the live one (judged by its record and field), else at the end.
      const home = ws && files.length ? of()?.home() ?? null : null;
      if (!ws || !home) return;
      let at = host.caret?.() ?? home.text().length;
      const jobs = files.map((f) => ({ f, key: `job-${imageId()}`, image: !!f.type?.startsWith('image/') })); // unique across instances
      home.add(jobs.map((j) => ({ key: j.key, path: '', kind: (j.image ? 'image' : 'file') as Attachment['kind'], name: j.f.name, n: 0, thumb: '', uploading: true })));
      // Board #158: each job owns its cancel, aborted where its entry leaves the record (the store's drop).
      const cancels = new Map(jobs.map((j) => [j.key, new AbortController()]));
      for (const j of jobs) home.onRetire(j.key, () => cancels.get(j.key)!.abort());
      const fail = (key: string, f: File, error: string) => home.settle(key, { ...failedAttachment(f, error), key });
      // Before EVERY request it starts, the job asks whether it is still alive (ruling 36), and its upload
      // is cancelled when its entry leaves the record (#158); nothing starts after it.
      const anyLive = () => jobs.some((j) => home.live(j.key));
      try {
        if (await step(anyLive, () => host.api.fsMkdir(`${ws}/.tmm/uploads`)) === RETIRED) return;
        // The uploads dir's own file waits for a slot on behalf of the stage's jobs: they say so. Its first
        // step asks anyLive right after mkdir's answer (no await between): the guard that stood here, and
        // its RETIRED ends the stage as that guard's return did.
        if (await ignoreSelf(`${ws}/.tmm/uploads/.gitignore`, gen, anyLive, { waiting: (on) => { for (const j of jobs) home.mark(j.key, { waiting: on }); } }) === RETIRED) return;
      } catch (err) {
        for (const j of jobs) fail(j.key, j.f, t('hubAttachFailed').replace('{err}', errText(err)));
        return;
      }
      for (const j of jobs) {
        let item: Attachment;
        const watch: JobWatch = { waiting: (on) => home.mark(j.key, { waiting: on }) };
        const live = () => home.live(j.key);
        try {
          if (j.image) {
            const encoded = await step(live, () => encodeImage(j.f));
            if (encoded === RETIRED) continue;
            const path = uploadImagePath(ws, imageId(), encoded.ext);
            if (await step(live, () => put(path, encoded.blob, gen, cancels.get(j.key)!.signal, watch)) === RETIRED) continue;
            item = { key: j.key, path, kind: 'image', name: j.f.name, n: 0, thumb: URL.createObjectURL(j.f) };
          } else {
            if (j.f.size > FILE_CAP) { fail(j.key, j.f, t('hubAttachTooLarge').replace('{mb}', String(FILE_CAP / 1024 / 1024))); continue; }
            const path = uploadFilePath(ws, imageId(), j.f.name);
            if (await step(live, () => put(path, j.f, gen, cancels.get(j.key)!.signal, watch)) === RETIRED) continue;
            item = { key: j.key, path, kind: 'file', name: j.f.name, n: 0, thumb: '' };
          }
        } catch (err) {
          fail(j.key, j.f, t('hubAttachFailed').replace('{err}', errText(err)));
          continue;
        }
        // The token's number follows the record's own set. A retired job (its chip removed, its record
        // discarded) settles nothing and writes no token.
        item.n = Math.max(0, ...home.entries().map((a) => a.n)) + 1;
        if (!home.settle(j.key, item)) continue;
        const tok = attachToken(item), text = home.text();
        const here = of()?.id === home.id ? Math.min(at, text.length) : text.length;
        const pre = text.slice(0, here), post = text.slice(here), sep = pre && !/\s$/.test(pre) ? ' ' : '';
        home.setText(`${pre}${sep}${tok}${post}`);
        at = here + sep.length + tok.length;
      }
      if (of()?.id === home.id) host.focus?.();
    },
  };
}
