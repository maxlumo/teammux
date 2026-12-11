// Board #265: ONE function decides how a file's bytes reach the app (file-handling.md § Which road a file's bytes
// take). One socket carries every answer in order (#264: an 8 MiB preview's 11.2 MB frame held a post's answer to
// 10.86 s at 1 MiB/s), so no answer of a file's bytes may pass the 1 MiB bound on one outbound frame
// (server/frame_bound.rs). Two roads, both within it:
//   the DOOR: the signed /dl URL on the gateway's HTTP side (no socket bytes). It is protected by TLS on an https
//     gateway and by the signature, NOT by the socket's sealed layer (file-handling.md);
//   the PIECES: `fs_download_range`, a CONSTANT piece derived from one lowest supported rate (ruling 265-4: 25 KiB/s x
//     5 s = 128,000 B on the wire, 96,000 raw), the file's version pinned by the first piece, ONE piece on the wire at
//     a time across every transfer on one connection, so a small answer waits behind at most one piece: piece / rate,
//     5 s at 25 KiB/s.
// A PREVIEW's road is chosen BY RULE before it is chosen by failure (ruling 265-2): with the socket sealed and the
// door's resolved URL not https, the pieces (inside the seal), and NO request for the body is sent to the door;
// otherwise the door first, its fetch refusing any redirect (so a door that redirects to http is never followed),
// and the pieces when the door does not answer: a network failure (CORS, the CSP, mixed content and an unreachable
// host are all one failure to a page) or no response within FIRST_BYTE_MS. A refusing status is the door's word:
// a 403 gets one fresh signature, then it is shown as it is, never the other road.
import type { Connection } from './connection.ts';

/** The lowest supported link (ruling 265-4): one figure gives the piece, its timer and the named limit. */
export const LOWEST_RATE = 25 * 1024;
/** How long a small answer may wait behind one piece at the lowest rate: inside the client's 6 s timer. */
export const PIECE_WAIT_MS = 5000;
/** The piece, raw: base64 makes it 128,000 B, which takes PIECE_WAIT_MS at LOWEST_RATE (128,000 / 25,600 = 5 s). A
 * multiple of 3, so the pieces' base64 strings concatenate. The gateway's PIECE_MAX is the same constant. */
export const PIECE = 96_000;
/** A piece's own timer: it settles the piece's call, and with it the lane. A timer is not a receipt from the gateway:
 * ANY timeout while the piece's handler or its answer is still outstanding (a stalled disk at any rate; a link under
 * 128,000 B / 30 s, about 4.3 KB/s) can be followed by an overlapping piece. This length is what bounds it (the named
 * limit, file-handling.md). */
export const PIECE_TIMEOUT_MS = 30_000;
/** How long the door may take to answer at all (its headers), before the pieces are taken instead. Time to the FIRST
 * byte, never to the last: an 8 MiB picture on a slow link is slow, not dead. */
export const FIRST_BYTE_MS = 10_000;
/** The largest file a preview or the fallback holds whole: the gateway's figure (fs.rs MAX_READ_SIZE, the ceiling the
 * whole-file read had; file-bytes.source.test.ts holds them equal). The pieced read refuses past it at the first piece;
 * the door's preview refuses past it from the door's headers, before reading the body. */
export const CEILING = 50 * 1024 * 1024;
/** The door's body may stall this long between two chunks (the downloads' watchdog): then it is a failure. */
export const STALL_MS = 20_000;

export type Road = 'door' | 'pieces';
export type FileData = { data: string; name: string; road: Road };
type Piece = { data: string; offset: number; size: number; revision: string; name: string };
export type FileBytesDeps = {
  isSealed: () => boolean;
  doorUrl: (path: string) => Promise<{ url: string; name?: string }>;
  range: (path: string, offset: number, length: number, revision: string | undefined, sealed: boolean) => Promise<Piece>;
  /** The connection's one lane for pieces (`createLane`, made once where its api binds the roads). */
  lane: Lane;
  fetch?: typeof fetch;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (t: unknown) => void;
};

/** The read was given up: the preview it was for was left (`wanted` said no). */
export class Left extends Error { constructor() { super('the preview was left'); } }
/** The door's answer was a refusal (its status): shown as it is, never retried on the other road. */
export class DoorRefused extends Error {
  status: number;
  constructor(status: number) { super(`the download door refused it (HTTP ${status})`); this.status = status; }
}

/** The rule (ruling 265-2 (1')): a sealed socket never lets a preview's bytes leave the seal for a plaintext door. */
export function previewRoad(sealed: boolean, doorUrl: string): Road {
  return sealed && new URL(doorUrl).protocol !== 'https:' ? 'pieces' : 'door';
}

/** ONE piece on the wire across every transfer on ONE connection: each piece waits for the one before it, whoever
 * asked. One lane per connection (reviewer note 57): a slow gateway never holds another gateway's preview. */
export type Lane = <T>(task: () => Promise<T>) => Promise<T>;
export function createLane(): Lane {
  let tail: Promise<unknown> = Promise.resolve();
  return <T>(task: () => Promise<T>): Promise<T> => {
    const run = tail.then(task);
    tail = run.catch(() => {});
    return run;
  };
}
/** The file by pieces on the socket, as base64. `sealed`: each piece is a sealed call, refused (never sent in clear)
 * if the socket lost its seal meanwhile. */
export async function readPieces(deps: FileBytesDeps, path: string, wanted: () => boolean, sealed = deps.isSealed()): Promise<FileData> {
  let offset = 0, size = -1, revision: string | undefined, name = '';
  const parts: string[] = [];
  do {
    if (!wanted()) throw new Left();
    const at = offset;
    // The lane follows the piece call's own promise: its answer, its timer, or the socket's loss.
    const p = await deps.lane(async () => {
      // Asked again once the lane is ours: a preview left while it waited sends nothing (validator note 39 (1)).
      if (!wanted()) throw new Left();
      // A piece that failed (its timer, the socket, a refusal) fails the read by a name of its own; the cause is
      // carried, never parsed.
      try { return await deps.range(path, at, PIECE, revision, sealed); }
      catch (e) { throw new Error(`a piece of the file was not read: ${e instanceof Error ? e.message : String(e)}`, { cause: e }); }
    });
    // Read again after the piece's answer: a read left during its last piece returns as left, never as bytes.
    if (!wanted()) throw new Left();
    revision = p.revision; size = p.size; name = p.name;
    const got = p.data.length / 4 * 3 - (p.data.endsWith('==') ? 2 : p.data.endsWith('=') ? 1 : 0);
    // An empty piece before the end is not a short file (reviewer note 42): the file changed under the read.
    if (!got && offset < size) throw new Error('the file changed while it was read');
    parts.push(p.data);
    offset += got;
  } while (offset < size);
  return { data: parts.join(''), name, road: 'pieces' };
}

const toBase64 = (bytes: Uint8Array): string => {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
};

/** A failure that is not the door's word: the pieces are taken. */
class NoAnswer extends Error {}

const tooLarge = (size: number) => new Error(`File too large: ${size} bytes (max ${CEILING})`);

async function readDoor(deps: FileBytesDeps, url: string, wanted: () => boolean): Promise<Uint8Array> {
  const f = deps.fetch ?? fetch;
  const ctl = new AbortController();
  const timer = (deps.setTimer ?? setTimeout)(() => ctl.abort(), FIRST_BYTE_MS);
  let res: Response;
  try {
    res = await f(url, { redirect: 'error', signal: ctl.signal, credentials: 'omit' });
  } catch {
    ctl.abort(); // the door's request is ended before the other road starts
    if (!wanted()) throw new Left();
    throw new NoAnswer();
  } finally {
    (deps.clearTimer ?? ((t: unknown) => clearTimeout(t as ReturnType<typeof setTimeout>)))(timer);
  }
  if (!wanted()) { ctl.abort(); throw new Left(); }
  if (!res.ok) throw new DoorRefused(res.status);
  const length = Number(res.headers.get('content-length') ?? NaN);
  if (length > CEILING) { ctl.abort(); throw tooLarge(length); }
  // The body under a stall watchdog: a door that stops sending is a FAILURE (said), not a reason for the other road.
  const reader = res.body?.getReader();
  if (!reader) { ctl.abort(); throw new Error('the download door sent no body'); }
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    let stall: unknown;
    const stalled = new Promise<never>((_, rej) => { stall = (deps.setTimer ?? setTimeout)(() => rej(new Error('the download door stopped sending')), STALL_MS); });
    try {
      const { done, value } = await Promise.race([reader.read(), stalled]);
      if (!wanted()) throw new Left(); // each chunk and the end of body: a left read is never returned as bytes
      if (done) break;
      chunks.push(value); total += value.length;
      if (total > CEILING) throw tooLarge(total);
    } catch (e) {
      ctl.abort();
      throw e;
    } finally {
      (deps.clearTimer ?? ((t: unknown) => clearTimeout(t as ReturnType<typeof setTimeout>)))(stall);
    }
  }
  const out = new Uint8Array(total);
  let at = 0;
  for (const c of chunks) { out.set(c, at); at += c.length; }
  return out;
}

/** A preview's bytes (the PDF, a picture, Markdown's pictures), as base64: the road by rule, then by failure.
 * `wanted` (required: every caller passes its own lifetime, file-bytes.source.test.ts names each): false once the
 * person left the preview or its page went; the read stops there (`Left`). */
// "Still wanted" is read after EVERY await on the read's way (the signing, the door's headers, each chunk, each
// piece): nothing read before an await is used after it without being read again (validator note 56).
export async function previewBytes(deps: FileBytesDeps, path: string, wanted: () => boolean): Promise<FileData> {
  const door = await deps.doorUrl(path);
  if (!wanted()) throw new Left();
  // The seal is read when the door's address is in hand, right before the road is chosen and used.
  const sealed = deps.isSealed();
  if (previewRoad(sealed, door.url) === 'pieces') return readPieces(deps, path, wanted, sealed);
  try {
    let bytes: Uint8Array;
    try {
      bytes = await readDoor(deps, door.url, wanted);
    } catch (e) {
      // One fresh signature for a 403 (an expired or rotated key), as the HTML preview does; then its word stands.
      if (!(e instanceof DoorRefused) || e.status !== 403) throw e;
      if (!wanted()) throw new Left();
      const again = await deps.doorUrl(path);
      if (!wanted()) throw new Left();
      if (previewRoad(deps.isSealed(), again.url) === 'pieces') return readPieces(deps, path, wanted, deps.isSealed());
      bytes = await readDoor(deps, again.url, wanted);
    }
    return { data: toBase64(bytes), name: door.name ?? path.split('/').pop() ?? '', road: 'door' };
  } catch (e) {
    if (e instanceof NoAnswer) return readPieces(deps, path, wanted, sealed);
    throw e;
  }
}

/** The connection's roads, bound (ws-api.ts). */
export function fileBytesFor(connection: Pick<Connection, 'call' | 'isSealed'>, doorUrl: FileBytesDeps['doorUrl'], lane: Lane): FileBytesDeps {
  return {
    isSealed: () => connection.isSealed(),
    doorUrl,
    lane,
    range: (path, offset, length, revision, sealed) => connection.call<Piece>('fs_download_range', { path, offset, length, ...(revision ? { revision } : {}) }, PIECE_TIMEOUT_MS, sealed ? { sealed: true } : undefined),
  };
}
