// ONE upload core for every Files entry point (board #23). The bytes go to
// the gateway's signed HTTP door in fixed chunks, each a `PUT` carrying its
// `Upload-Offset`; the server (src-tauri/src/server/upload.rs) accepts only
// the next expected offset and renames the part file onto the destination
// when the last byte lands. The file is never read whole: `source(start,
// end)` hands over one chunk at a time (Blob.slice for a picked or dropped
// File, a positioned read for a native path).
//
// Resume rule: on a network error, a 403 (the 15-minute URL expired) or any
// other failure, ask `resume(id)` over the authenticated session for a fresh
// URL and the bytes the server holds, and continue from there. A 409 names
// that offset itself. After `maxStalls` failures in a row with no byte
// gained, give up with an `UploadFailed` carrying the id, so a Retry resumes
// the same upload instead of starting again.

import { TransferWaitCancelled, type TransferSlots } from './transfer-slots.ts';
import { transferSlots } from './transfers.ts';

export interface UploadBegun { id: string; url: string; chunk: number; received: number; done?: boolean }

/** The session side: `fs_upload_begin`/`_resume`/`_abort`, with `url`
 * already absolute for this connection (ws-api.ts). */
export interface UploadApi {
  begin(path: string, size: number): Promise<UploadBegun>;
  /** `done`: the server committed this upload (its receipt; the final 201 was lost). */
  resume(id: string): Promise<{ url: string; received: number; chunk?: number; done?: boolean }>;
  abort(id: string): Promise<unknown>;
}

export type ChunkSource = (start: number, end: number) => Promise<Blob | Uint8Array>;

export interface UploadOptions {
  dest: string;
  size: number;
  source: ChunkSource;
  api: UploadApi;
  /** Bytes the server holds, and the total; told at the start and after every chunk. */
  onProgress?: (sent: number, total: number) => void;
  /** Continue this upload (a Retry) instead of beginning one. */
  resumeId?: string;
  signal?: AbortSignal;
  fetch?: typeof fetch;
  sleep?: (ms: number) => Promise<void>;
  maxStalls?: number;
  retryDelayMs?: number;
  /** Told when this upload has to wait for a transfer slot (board #134): nothing is sent yet. */
  onWaiting?: () => void;
  /** Board #184: the wait for the connection's login before anything is held or sent (`whenOnline`,
   * login-caps.ts, bound to this upload's connection). Absent: no wait. */
  online?: (signal?: AbortSignal, onWaiting?: () => void) => Promise<void>;
  /** Told when this upload waits for the connection (board #184): nothing is held or sent yet. */
  onWaitingConnection?: () => void;
  /** The transfer limiter (default: the app's one). A seam for tests. */
  slots?: TransferSlots;
}

export const UPLOAD_MAX_STALLS = 4;
export const UPLOAD_RETRY_DELAY_MS = 1500;

export class UploadCancelled extends Error {
  cancelled = true;
  constructor() { super('cancelled'); }
}

/** The upload stopped; `id` resumes it (the server keeps its bytes for 10
 * minutes) and `received` is how many it held when last heard from. */
export class UploadFailed extends Error {
  id: string;
  received: number;
  constructor(id: string, reason: string, received = 0) { super(reason); this.id = id; this.received = received; }
}

const defaultSleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

function offsetOf(res: Response): number | null {
  const v = res.headers.get('Upload-Offset');
  const n = v == null ? NaN : Number(v);
  return Number.isSafeInteger(n) && n >= 0 ? n : null;
}

/** One upload, holding one transfer slot (board #134) from before its session is begun or resumed (the
 * session and its signed URL expire, so a waiting upload holds neither) until it ends, whichever way. */
export async function uploadFile(o: UploadOptions): Promise<void> {
  // The connection first (board #184): a slot is not held, and nothing begun, while it is down. A cancel
  // during the wait is the upload's Cancel; a bound that passes is today's 'not connected'.
  if (o.online) {
    try { await o.online(o.signal, o.onWaitingConnection); }
    catch (e) { if ((e as DOMException)?.name === 'AbortError') throw new UploadCancelled(); throw e; }
    // And at this door's own resumption (validator-2, #184 note 19): a cancel that lands after the wait's own
    // check, before this line runs, still holds no slot and begins nothing.
    if (o.signal?.aborted) throw new UploadCancelled();
  }
  const slots = o.slots ?? transferSlots;
  let release = slots.tryAcquire();
  if (!release) {
    o.onWaiting?.();
    try { release = await slots.acquire(o.signal); }
    catch (e) {
      if (!(e instanceof TransferWaitCancelled)) throw e;
      // Cancel has one meaning (reviewer #134 R1): a waiting Retry of an existing session aborts that
      // session, so the server removes its part, as a running Cancel does. A fresh upload has none.
      if (o.resumeId) await o.api.abort(o.resumeId).catch(() => {});
      throw new UploadCancelled();
    }
  }
  // Held, however it was got (at once, or by the line's grant): the signal is asked again before the first
  // request (board #185, validator-2: a cancel landing between the grant and this continuation began a
  // session), as save-file.ts does after its slot (#447). The slot goes back first, so the next in line
  // starts; a Retry's known session is aborted, as a waiting Cancel does (#134 R1); a fresh one sends nothing.
  if (o.signal?.aborted) {
    release();
    if (o.resumeId) await o.api.abort(o.resumeId).catch(() => {});
    throw new UploadCancelled();
  }
  try { await sendFile(o); } finally { release(); }
}

async function sendFile(o: UploadOptions): Promise<void> {
  const doFetch = o.fetch ?? fetch;
  const sleep = o.sleep ?? defaultSleep;
  const maxStalls = o.maxStalls ?? UPLOAD_MAX_STALLS;
  const tell = (sent: number) => o.onProgress?.(sent, o.size);
  const cancelled = () => o.signal?.aborted === true;

  let id: string;
  let url: string;
  let chunk: number;
  let received: number;
  if (o.resumeId) {
    id = o.resumeId;
    const r = await o.api.resume(id);
    if (r.done) { tell(o.size); return; }
    ({ url, received } = r);
    chunk = r.chunk ?? 4 * 1024 * 1024;
  } else {
    const b = await o.api.begin(o.dest, o.size);
    if (b.done) { tell(o.size); return; }
    ({ id, url, chunk, received } = b);
  }
  const stop = async () => { await o.api.abort(id).catch(() => {}); return new UploadCancelled(); };
  tell(received);

  // Done means the SERVER said so: a 201 (the commit's rename happened) or a
  // resume answering `done` (its receipt, for a 201 that was lost; reviewer
  // P1-R1). Holding every byte is not done: the commit can still fail.
  // Every answer that does not move the offset forward, a 409 naming the
  // same offset included, is a stall: it waits, asks resume, and counts
  // against the budget, which only progress resets (reviewer P2-R2).
  let stalls = 0;
  for (;;) {
    if (cancelled()) throw await stop();
    let reason: string;
    if (received >= o.size) {
      reason = 'the last chunk is not committed';
    } else {
      const end = Math.min(o.size, received + chunk);
      try {
        const body = await o.source(received, end);
        const res = await doFetch(url, {
          method: 'PUT',
          headers: { 'Upload-Offset': String(received) },
          body: body as BodyInit,
          signal: o.signal,
        });
        const at = offsetOf(res);
        if (res.status === 201) { tell(o.size); return; }
        if ((res.status === 204 || res.status === 409) && at != null && at > received) {
          stalls = 0;
          received = at;
          tell(received);
          continue;
        }
        if (at != null) received = at;
        reason = at != null ? `HTTP ${res.status} at byte ${at}` : `HTTP ${res.status}`;
      } catch (e) {
        if (cancelled()) throw await stop();
        reason = e instanceof Error ? e.message : String(e);
      }
    }
    // Lost the connection, the URL expired, the server refused, or the
    // answer did not move: ask the session where the upload stands.
    stalls += 1;
    if (stalls >= maxStalls) throw new UploadFailed(id, reason, received);
    await sleep(o.retryDelayMs ?? UPLOAD_RETRY_DELAY_MS);
    if (cancelled()) throw await stop();
    try {
      const r = await o.api.resume(id);
      if (r.done) { tell(o.size); return; }
      if (r.received > received) stalls = 0;
      url = r.url;
      received = r.received;
      tell(received);
    } catch (e) {
      // "no such upload": it expired or was aborted; nothing left to resume.
      const msg = e instanceof Error ? e.message : String(e);
      if (/no such upload/.test(msg)) throw new UploadFailed('', msg);
    }
  }
}
