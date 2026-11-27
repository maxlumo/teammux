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
export type Attachment = { key: string; path: string; kind: 'image' | 'file'; name: string; n: number; thumb: string; error?: string; uploading?: boolean;
  /** What the job waits for, nothing sent yet: a transfer slot (true, #134) or the connection's login (#184). */
  waiting?: boolean | 'connection' };
/** Board #148: an upload's own transfer-slot wait, reported to the job's entry. */
export type JobWatch = { waiting(on: boolean | 'connection'): void };

/** The one label of a waiting attachment, by what it waits for (#134 a slot, #184 the connection). */
export const waitingLabel = (on: boolean | 'connection') => (on === 'connection' ? t('hubAttachWaitingConnection') : t('hubAttachWaiting'));

/** Board #148: a staged set and its text OWNED BY A STORE (the board's working copy), not by the
 * stager. `id` names the record and field it edits (stable across calls while that record lives). */
export type StagedTarget = { id: string;
  /** The entries the host SHOWS (and indexes for remove). */
  entries(): Attachment[];
  /** Board #161: the WHOLE record, jobs in flight included; attaching and waiting read it. The chat shows
   * only settled entries, the board all of them (there all() is entries()). */
  all(): Attachment[]; update(fn: (entries: Attachment[]) => Attachment[]): void; text(): string; setText(text: string): void; home(): JobHome | null };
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
  /** Board #184: the wait for this host's connection to be logged in (`whenOnline` over the host's own
   * connection): a stage's first step and every upload ask it, so a file picked while the socket was down
   * waits for the reconnect instead of failing at once. */
  online?: (signal?: AbortSignal, onWaiting?: () => void) => Promise<void>;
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
  const { fsStat, fsUploadBegin, fsUploadResume, fsUploadAbort } = host.api;
  // One file, sliced chunk by chunk, never read whole or base64'd.
  const api = { begin: fsUploadBegin, resume: fsUploadResume, abort: fsUploadAbort };
  // Board #158: `signal` is the job's own: aborted where the job is retired, it cancels the upload in either
  // state (waiting: it leaves the line and never begins; running: the request and its session are aborted, so
  // the gateway removes the part). A retired job's UploadCancelled lands in its catch, which writes nothing.
  // `watch` tells the job's entry while the upload waits for a transfer slot (#134, #148).
  const put = async (dest: string, blob: Blob, signal: AbortSignal | undefined, watch?: JobWatch) => {
    let waits = false;
    const done = () => { if (waits) { waits = false; watch?.waiting(false); } };
    try {
      await uploadFile({ dest, size: blob.size, source: async (start, end) => blob.slice(start, end), api, signal,
        online: host.online, onWaitingConnection: () => { waits = true; watch?.waiting('connection'); },
        onWaiting: () => { waits = true; watch?.waiting(true); },
        onProgress: done });
    } finally { done(); }
  };
  // The uploads dir ignores itself, written only when MISSING (board #25
  // round 1, validator-2 S1): the channel holds one upload per destination
  // ("upload in progress", upload.rs `begin`), so writing it on every stage
  // failed every file of a second, overlapping job. A lost race on this one
  // file is fine: another writer is writing the same two bytes, and if that
  // one fails, the next stage finds it missing and writes it. `live` is the
  // stage's: some job of it is still live (board #148; the chat's too since #161).
  const ignoreSelf = async (path: string, live: () => boolean, watch?: JobWatch) => {
    const present = () => fsStat(path).then(() => true, () => false);
    const found = await step(live, present);
    // Retired before its first request: the caller's stage ends here (as the board's guard after mkdir did).
    if (found === RETIRED) return RETIRED;
    if (found) return;
    try {
      // The uploads dir's own file serves every later job and is 2 bytes: no job's retirement cancels it.
      if (await step(live, () => put(path, new Blob(['*\n']), undefined, watch)) === RETIRED) return;
    } catch (err) {
      if (/upload in progress/.test(errText(err))) return;
      // The recovery stat is a request too: a retired job starts none (board #148 round 3; the chat's since #161).
      const recovered = await step(live, present);
      if (recovered === RETIRED || recovered) return;
      throw err;
    }
  };
  const failedAttachment = (f: File, error: string): Attachment => ({
    key: `err-${imageId()}`, path: '', kind: f.type?.startsWith('image/') ? 'image' : 'file',
    name: f.name, n: 0, thumb: '', error,
  });

  if (host.target) return targetStager(host, host.target, put, ignoreSelf, failedAttachment, {});
  // Board #161: the chat composer stages through the SAME pipeline, over a record of its own: the message
  // being written. Two differences are the chat's on purpose (ruling 1 on #161): its strip shows only
  // SETTLED entries (a file in flight closes Send through `attaching` and shows no chip, as before #148),
  // and its send DETACHES the set without revoking thumbs or cancelling anything (#25 round 2: the thumbs
  // live until the post settles, and a failed post puts the set back).
  const local = localRecord(host);
  return targetStager(host, local.target, put, ignoreSelf, failedAttachment, { reset: local.reset, swap: local.swap });
}

/** Board #161: the chat composer's record: its staged set ($state) and an epoch, bumped by reset(); a job
 * home is bound to the epoch it was staged in. Text is the host's (the composer's). Entries leave through
 * ONE departure (`drop`), which revokes a thumb and runs a job's cancel (#158), as the board store's does. */
function localRecord(host: StagerHost) {
  let list = $state<Attachment[]>([]);
  let epoch = 0;
  const cancels = new Map<string, () => void>();
  const drop = (lost: Attachment[]) => { for (const a of lost) { if (a.thumb) URL.revokeObjectURL(a.thumb); cancels.get(a.key)?.(); cancels.delete(a.key); } };
  const target = (): StagedTarget => ({
    id: `chat|${epoch}`,
    // The chat shows only settled entries (ruling 1 on #161, D1 a): a file in flight shows no chip, as before.
    entries: () => list.filter((a) => !a.uploading),
    all: () => list,
    update: (fn) => { const before = list, next = fn(before); drop(before.filter((a) => !next.includes(a))); list = next; },
    text: host.getText,
    setText: host.setText,
    home: (): JobHome => {
      const e = epoch, live = () => epoch === e;
      return {
        id: `chat|${e}`,
        add: (entries) => { if (live()) list = [...list, ...entries]; },
        settle: (key, next) => {
          if (!live() || !list.some((a) => a.key === key)) { if (next.thumb) URL.revokeObjectURL(next.thumb); return false; }
          list = list.map((a) => (a.key === key ? next : a));
          cancels.delete(key);
          return true;
        },
        text: host.getText,
        setText: (t) => { if (live()) host.setText(t); },
        entries: () => (live() ? list : []),
        live: (key) => live() && list.some((a) => a.key === key),
        mark: (key, patch) => { if (live()) list = list.map((a) => (a.key === key ? { ...a, ...patch } : a)); },
        onRetire: (key, cancel) => { if (live() && list.some((a) => a.key === key)) cancels.set(key, cancel); else cancel(); },
      };
    },
  });
  return {
    target,
    swap: (settled: Attachment[]) => { list = [...settled, ...list.filter((a) => a.uploading)]; },
    reset: () => { epoch++; const lost = list; list = []; drop(lost); },
  };
}

export type Stager = ReturnType<typeof createStager>;

/** Board #148: the stager over a store-owned set. Every staged file is a JOB with its own id: its
 * entry enters the target as uploading at the stage, and the same entry becomes done (its token
 * written into the target's text) or failed. Nothing goes stale with the host: the target was
 * captured before the first await, and the job lands there. */
function targetStager(host: StagerHost, of: () => StagedTarget | null, put: (dest: string, blob: Blob, signal: AbortSignal | undefined, watch?: JobWatch) => Promise<void>,
  ignoreSelf: (path: string, live: () => boolean, watch?: JobWatch) => Promise<typeof RETIRED | undefined>, failedAttachment: (f: File, error: string) => Attachment,
  /** The chat's own record (#161): `reset` is its clear(), `swap` its send's detach and a failed post's restore. */
  own: { reset?: () => void; swap?: (settled: Attachment[]) => void }) {
  const entries = () => of()?.entries() ?? [];
  const whole = () => of()?.all() ?? [];
  return {
    get pending() { return entries(); },
    /** The chat's send detaches the settled set without revoking a thumb or cancelling a job (#25 round 2), and
     * a failed post puts it back; the jobs in flight stay. A store-owned set is never assigned. */
    set pending(v: Attachment[]) { own.swap?.(v); },
    get attaching() { return whole().some((a) => a.uploading); },
    /** #134: a job of the record this host shows waits for a transfer slot: its entry says so, for every host.
     * #184: and what for: 'connection' while one waits for the login, else true for a slot. */
    get waiting() { const on = whole().filter((a) => a.waiting).map((a) => a.waiting!); return on.includes('connection') ? 'connection' : on.length > 0; },
    get failed() { return entries().some((a) => a.error); },
    sendable(text: string) { return !!text.trim() || entries().some((a) => !a.error && !a.uploading); },
    body(raw: string) { return attachmentBody(raw, entries()); },
    remove(i: number) {
      const into = of(), a = into?.entries()[i];
      if (!into || !a) return;
      if (a.n) { const tok = attachToken(a); into.setText(into.text().replace(new RegExp(`\\s?${tok.replace(/[[\]]/g, '\\$&')}`), '')); }
      into.update((l) => l.filter((x) => x !== a));
    },
    /** The chat's one retirement (a project switch) resets its record: every job of it is retired and its
     * upload cancelled (#158) through the record's one departure. A store's set: an editor going away
     * clears nothing. */
    clear() { own.reset?.(); },
    async stage(files: File[]) {
      const ws = host.ws();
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
      // The stage's own wait (#184) ends once every job of it has retired: the check runs after the record's
      // departure has removed the entry (a microtask later), so the last retirement is the one that ends it.
      const stageGone = new AbortController();
      for (const j of jobs) home.onRetire(j.key, () => { cancels.get(j.key)!.abort(); queueMicrotask(() => { if (!anyLive()) stageGone.abort(); }); });
      const fail = (key: string, f: File, error: string) => home.settle(key, { ...failedAttachment(f, error), key });
      const anyLive = () => jobs.some((j) => home.live(j.key));
      // Before EVERY request it starts, the job asks whether it is still alive (ruling 36), and its upload
      // is cancelled when its entry leaves the record (#158); nothing starts after it.
      try {
        // The connection first (#184): a file picked while the socket was down waits for its login (bounded),
        // marked 'connection' on every job of the stage; a retired stage ends the wait and sends nothing.
        let waited = false;
        const marks = (on: false | 'connection') => { waited = !!on; for (const j of jobs) home.mark(j.key, { waiting: on }); };
        const online = host.online ?? (async () => {});
        if (await step(anyLive, () => online(stageGone.signal, () => marks('connection')).finally(() => { if (waited) marks(false); })) === RETIRED) return;
        // No await between the online wait and this call: see the #160 pin's no-row reason for mkdir.
        if (await step(anyLive, () => host.api.fsMkdir(`${ws}/.tmm/uploads`)) === RETIRED) return;
        // The uploads dir's own file waits for a slot on behalf of the stage's jobs: they say so. Its first
        // step asks anyLive right after mkdir's answer (no await between): the guard that stood here, and
        // its RETIRED ends the stage as that guard's return did.
        if (await ignoreSelf(`${ws}/.tmm/uploads/.gitignore`, anyLive, { waiting: (on) => { for (const j of jobs) home.mark(j.key, { waiting: on }); } }) === RETIRED) return;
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
            if (await step(live, () => put(path, encoded.blob, cancels.get(j.key)!.signal, watch)) === RETIRED) continue;
            item = { key: j.key, path, kind: 'image', name: j.f.name, n: 0, thumb: URL.createObjectURL(j.f) };
          } else {
            if (j.f.size > FILE_CAP) { fail(j.key, j.f, t('hubAttachTooLarge').replace('{mb}', String(FILE_CAP / 1024 / 1024))); continue; }
            const path = uploadFilePath(ws, imageId(), j.f.name);
            if (await step(live, () => put(path, j.f, cancels.get(j.key)!.signal, watch)) === RETIRED) continue;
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
