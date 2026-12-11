// ONE connection to one TeamMux server.
//
// Everything mutable about a live link belongs to the object `createConnection`
// returns: the socket, the request counter and its pending map, the
// pane/team listener registries, the subscription refcounts, the negotiated
// per-direction ciphers and the liveness timers. Two connections therefore
// share nothing — the same request id, the same pane target and the same room
// name on both is not a collision, because neither has a routing table the
// other can reach (board #335 ①).
//
// A connection OUTLIVES its socket: a reconnect to the same server replaces
// the socket inside one object, which is why listeners and refcounts survive
// `disconnect()` and only `dispose()` releases them.
//
// This module owns the transport and nothing else. It must not import
// localStorage, a Svelte store, anything under src/lib/app, or `window`:
// identity, persistence, reconnect policy and device reachability are the app
// layer's (connection.source.test.ts pins that boundary).

import { parseBuild, type BuildInfo } from './build-info.ts';
import { parseCaps } from './login-caps.ts';
import { authKindOf, ERR_AUTH, loginMessage, type AuthKind } from './rpc-codes.ts';
import { chooseAuth, noisePrologue } from './login-frame.ts';
import { IK, loadNoise, Side } from './noise.ts';
import { createRpcDiag, type Ended } from './rpc-diag.ts';

// Cursor: x/y position, width, height, trailing trimmed lines.
export interface Cursor { x: number; y: number; w: number; h: number; t: number }
// Team messages / notification snapshots are consumed by still-unconverted
// .js modules; keep them loose until those convert and pin the real shape.
export type TeamMessage = any;
export type PaneOutputCb = (
  target: string,
  content: string | undefined,
  cursor: Cursor | undefined,
  currentCommand: string | undefined,
  /** Sent WITH current_command: the pane's agent backend, null for none. */
  agent: string | null | undefined,
) => void;
export type PaneClosedCb = (target: string) => void;
// Errors surfaced by this module carry an optional `code`: a JSON-RPC error
// code (number) for definitive server answers, or 'DISCONNECTED' (string)
// for transport-level failures.
// A login's ERR_AUTH also carries `authKind`: what the server's answer was
// about (rpc-codes.ts `authKindOf`, board #502).
// A transport failure also says whether its frame was WRITTEN (board #257): `unsent`, refused before the
// socket was written, so the server never saw it; `unknown`, written (or a timer ran out while it could
// still be), and no answer came, so the server may have acted on it. A server's answer has a numeric code.
export type RpcClientError = Error & { code?: number | string; data?: unknown; authKind?: AuthKind; outcome?: 'unsent' | 'unknown' };

/** The server's ERR_AUTH answer to the login, as a login failure: an Error that keeps the
 * wire code and says, ONCE, here, what the answer was about (board #502). Only `token` and
 * `proof` are refusals of the credentials (`isAuthRefusal`, app/dial-order.ts); the rest is
 * a protocol answer or one not recognised. */
const refusal = (message: unknown): RpcClientError => {
  const authKind = authKindOf(message);
  return Object.assign(new Error(loginMessage(authKind, message)), { code: ERR_AUTH, authKind });
};

/** A send on a socket whose login has not completed: nothing but the dial's own auth frames
 * may go before it (board #502). */
function notYet(): RpcClientError {
  return Object.assign(new Error('not connected yet'), { code: 'DISCONNECTED', outcome: 'unsent' as const });
}

/** A sealed call on a socket without E2E (board #207): nothing was sent. */
function notSealed(): RpcClientError {
  return Object.assign(new Error('this connection is not encrypted, so a key is not sent over it; nothing was sent'), { code: 'NOT_SEALED' });
}

// One key per direction. Under the v1 handshake both fields hold the same key
// (kept for old servers); under v2 they are distinct HKDF outputs, so the two
// directions can never seal two frames under one (key, nonce) pair.
// Board #236: or the device road's Noise session (snow in WebAssembly), which seals one wire payload
// as one framed binary message and keeps its own counter per direction.
type Cipher = { kind: 'aes'; sendKey: CryptoKey; recvKey: CryptoKey; sendCounter: number; recvCounter: number } | { kind: 'noise'; side: Side };

/** What the device road needs (board #236; S4, #240, keeps it): this device's static X25519
 * private key and the gateway's `S` it pinned. */
export type DeviceKey = { key: Uint8Array; pinned: Uint8Array };
// The raw WebSocket plus our per-connection attachments (send serialization
// queue, receive dispatch queue, negotiated cipher, identity getters).
interface AppSocket extends WebSocket {
  _sendQueue: Promise<void>;
  _recvQueue: Promise<void>;
  _cipher: Cipher | null;
  /** The login on THIS socket completed (board #502). Until it has, the server answers any
   * frame but the login with ERR_AUTH `auth required` and closes: every send but the dial's
   * own auth frames is refused before it reaches the wire. Set by `authSuccess`, cleared by
   * the close and by a failed dial. */
  _authed: boolean;
  /** The Noise prologue of this socket's pre-login frame (board #235), bound by the Noise login (#236). */
  _prologue?: Uint8Array;
  _getMachineId?: () => string | null;
  _getHostname?: () => string | null;
  /** undefined until the login answered; null when it named no build. */
  _getBuild?: () => BuildInfo | null | undefined;
  /** undefined until the login answered; [] when it named none (board #377). */
  _getCaps?: () => string[] | undefined;
}

// ─── Wire framing for the encrypted binary path ─────────────────────────
// Encrypted frames travel as binary; the plaintext (post-decrypt) starts
// with a 1-byte tag telling us how to decode the rest:
//   0x00 = raw UTF-8 JSON
//   0x01 = raw deflate (RFC 1951) of UTF-8 JSON
// Plaintext-token connections (no Web Crypto) keep using TEXT frames with
// no framing.
const WIRE_PLAIN_JSON = 0x00;
const WIRE_DEFLATE_JSON = 0x01;
// Same threshold as the server: below this, deflate's overhead loses to
// the input size, so we just send plaintext.
const COMPRESS_MIN_BYTES = 256;

const CONNECT_TIMEOUT_MS = 5000;
// Default timeout for ordinary RPCs. A long-running method (fs_download)
// overrides it with a much larger value at its call site.
// Short default → consecutive timeouts feel a dead link quickly AND the
// UI flips to "Reconnecting" fast. See call() for the interplay with
// `pending.size` gating.
const RPC_TIMEOUT_MS = 6000;
const BASE64_CHUNK_SIZE = 8192;

// Idle-ping threshold. The server pushes pane snapshots at 200 ms and
// PINGs at 15 s, so under normal conditions the link sees inbound traffic
// every few hundred ms even when the user is idle. If we go this long
// without hearing anything, the link is plausibly half-open (mobile
// network parked the TCP socket without telling us) — issue a ping RPC
// so onclose fires within ~6 s instead of waiting 45 s for the server's
// own PING deadline.
const IDLE_PROBE_THRESHOLD_MS = 8000;
const IDLE_PROBE_INTERVAL_MS = 4000;  // how often we check the threshold

// Consecutive RPC timeouts only force a disconnect when the inbound channel
// has ALSO been silent this long. On a high-RTT link (bad cellular, 5-7 s
// round trips) small RPCs time out while pane_output pushes keep arriving —
// the link is alive, just slow; tearing it down and re-handshaking makes
// things strictly worse.
const TIMEOUT_DISCONNECT_INBOUND_SILENCE_MS = 10000;

// Liveness is handled at the WebSocket protocol layer: the server sends
// PING frames periodically and the browser auto-replies with PONG at a
// layer we never touch. When TCP really dies, `ws.onclose` fires and the
// app layer reacts via `onDisconnect`. Client-side JSON-RPC "ping" RPCs
// are no longer needed here.

// --- Crypto helpers (Web Crypto API) ---

function hexToBytes(hex: string): Uint8Array {
  const bytes = new Uint8Array(hex.length / 2);
  for (let i = 0; i < hex.length; i += 2) bytes[i / 2] = parseInt(hex.substr(i, 2), 16);
  return bytes;
}

function bytesToHex(bytes: Uint8Array): string {
  return Array.from(bytes).map(b => b.toString(16).padStart(2, '0')).join('');
}

/** The server's nonce, checked at the door: 16 bytes sent as 32 hex digits (wire.rs). A string
 * of another length would be fed to the key derivation, whose salt holds exactly 16; anything
 * else is not a nonce at all. null = not one, and the caller ends the attempt (board #393). */
function parseServerNonce(raw: unknown): Uint8Array | null {
  return typeof raw === 'string' && /^[0-9a-f]{32}$/i.test(raw) ? hexToBytes(raw) : null;
}

/** The device road's message 2 (board #236): hex bytes, or nothing. */
function parseNoiseAnswer(raw: unknown): Uint8Array | null {
  return typeof raw === 'string' && /^(?:[0-9a-f]{2})+$/i.test(raw) ? hexToBytes(raw) : null;
}

// E2E handshake versions. The server advertises the newest it speaks in its
// `server_nonce` frame (`e2e: 2`); we ask for that one in our auth params and
// fall back to v1 for a server that never mentions it. Mirrors
// `src-tauri/src/server/wire.rs` — the labels must match byte for byte.
export const E2E_VERSION = 2;
const E2E_INFO_V1 = 'tmux-mobile-e2e';
const E2E_INFO_V2_PROOF = 'tmux-mobile-e2e/v2/proof';
const E2E_INFO_V2_C2S = 'tmux-mobile-e2e/v2/c2s';
const E2E_INFO_V2_S2C = 'tmux-mobile-e2e/v2/s2c';

async function hkdfBits(token: string, serverNonce: Uint8Array, clientNonce: Uint8Array, info: string): Promise<ArrayBuffer> {
  const salt = new Uint8Array(32);
  salt.set(serverNonce, 0);
  salt.set(clientNonce, 16);
  const ikm = new TextEncoder().encode(token);
  const baseKey = await crypto.subtle.importKey('raw', ikm, 'HKDF', false, ['deriveBits']);
  return crypto.subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt, info: new TextEncoder().encode(info) }, baseKey, 256);
}

/// The raw session secrets for one handshake version: what we prove with,
/// what we encrypt with (client→server), what we decrypt with (server→client).
/// v1 is ONE key doing all three jobs — that is the defect v2 removes.
/// Exported so the test suite can pin these bytes to the server's vectors.
export async function deriveE2eMaterial(token: string, serverNonce: Uint8Array, clientNonce: Uint8Array, version: number): Promise<{ proof: Uint8Array; send: Uint8Array; recv: Uint8Array }> {
  if (version === E2E_VERSION) {
    const [proof, send, recv] = await Promise.all([
      hkdfBits(token, serverNonce, clientNonce, E2E_INFO_V2_PROOF),
      hkdfBits(token, serverNonce, clientNonce, E2E_INFO_V2_C2S),
      hkdfBits(token, serverNonce, clientNonce, E2E_INFO_V2_S2C),
    ]);
    return { proof: new Uint8Array(proof), send: new Uint8Array(send), recv: new Uint8Array(recv) };
  }
  const one = new Uint8Array(await hkdfBits(token, serverNonce, clientNonce, E2E_INFO_V1));
  return { proof: one, send: one, recv: one };
}

async function buildSession(token: string, serverNonce: Uint8Array, clientNonce: Uint8Array, version: number): Promise<{ proof: Uint8Array; cipher: Cipher }> {
  const m = await deriveE2eMaterial(token, serverNonce, clientNonce, version);
  const hmacKey = await crypto.subtle.importKey('raw', m.proof as BufferSource, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  // Bind proof to BOTH nonces (see server-side comment in handle auth).
  const msg = new Uint8Array(serverNonce.length + clientNonce.length);
  msg.set(serverNonce, 0);
  msg.set(clientNonce, serverNonce.length);
  const sig = await crypto.subtle.sign('HMAC', hmacKey, msg);
  const [sendKey, recvKey] = await Promise.all([
    crypto.subtle.importKey('raw', m.send as BufferSource, { name: 'AES-GCM' }, false, ['encrypt']),
    crypto.subtle.importKey('raw', m.recv as BufferSource, { name: 'AES-GCM' }, false, ['decrypt']),
  ]);
  return { proof: new Uint8Array(sig), cipher: { kind: 'aes', sendKey, recvKey, sendCounter: 0, recvCounter: 0 } };
}

function makeNonce(counter: number): Uint8Array {
  const n = new Uint8Array(12);
  const view = new DataView(n.buffer);
  // counter in bytes 4-11 (big-endian u64)
  view.setUint32(4, Math.floor(counter / 0x100000000));
  view.setUint32(8, counter >>> 0);
  return n;
}

// Compress a JSON string into the wire-plaintext byte stream:
// [framing byte] [body bytes]. Returns Uint8Array. Falls back to plain
// when the input is small or compresses to no benefit.
async function encodeWirePayload(text: string): Promise<Uint8Array> {
  const utf8 = new TextEncoder().encode(text);
  if (utf8.length < COMPRESS_MIN_BYTES || typeof CompressionStream === 'undefined') {
    const out = new Uint8Array(1 + utf8.length);
    out[0] = WIRE_PLAIN_JSON;
    out.set(utf8, 1);
    return out;
  }
  // CompressionStream is native (zlib via the platform), much faster than
  // any JS deflate library and zero CPU on V8's JIT.
  const stream = new Blob([utf8 as unknown as BlobPart]).stream().pipeThrough(new CompressionStream('deflate-raw'));
  const compressed = new Uint8Array(await new Response(stream).arrayBuffer());
  if (compressed.length + 1 >= utf8.length + 1) {
    // Pathological: compressing made it bigger. Fall back to plain.
    const out = new Uint8Array(1 + utf8.length);
    out[0] = WIRE_PLAIN_JSON;
    out.set(utf8, 1);
    return out;
  }
  const out = new Uint8Array(1 + compressed.length);
  out[0] = WIRE_DEFLATE_JSON;
  out.set(compressed, 1);
  return out;
}

// Inverse of encodeWirePayload: decode a wire-plaintext byte buffer
// (framing byte + body) back into the original JSON string.
async function decodeWirePayload(bytes: Uint8Array): Promise<string> {
  if (!bytes || bytes.length < 1) throw new Error('empty wire payload');
  const tag = bytes[0]!; // length checked above
  const body = bytes.subarray(1);
  if (tag === WIRE_PLAIN_JSON) {
    return new TextDecoder().decode(body);
  }
  if (tag === WIRE_DEFLATE_JSON) {
    if (typeof DecompressionStream === 'undefined') {
      throw new Error('server sent deflate but DecompressionStream is unavailable');
    }
    const stream = new Blob([body as unknown as BlobPart]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
    return new Response(stream).text();
  }
  throw new Error(`unknown wire framing tag: 0x${tag.toString(16)}`);
}

// Encrypt a JSON string and return a Uint8Array suitable for ws.send().
// The plaintext is the wire-framed payload (compressed or not).
async function encryptMsg(text: string, cipher: Cipher | null): Promise<string | Uint8Array> {
  if (!cipher) return text; // plain path: caller sends it as text
  const plaintext = await encodeWirePayload(text);
  if (cipher.kind === 'noise') return cipher.side.seal(plaintext);
  const nonce = makeNonce(cipher.sendCounter++);
  const ct = await crypto.subtle.encrypt({ name: 'AES-GCM', iv: nonce as BufferSource }, cipher.sendKey, plaintext as BufferSource);
  return new Uint8Array(ct);
}

// Decrypt an inbound binary ciphertext into the original JSON string. It takes a cipher or it
// is not called: there is NO plain fallback here (a null cipher used to return the frame's text
// as if it were decrypted, which let a plain success frame pass for the sealed answer on the
// encrypted path — board #393 review). The plain-token path never reaches this function.
async function decryptMsg(buf: ArrayBuffer | Uint8Array, cipher: Cipher): Promise<string> {
  const ctBytes = buf instanceof Uint8Array ? buf : new Uint8Array(buf as ArrayBuffer);
  if (cipher.kind === 'noise') return decodeWirePayload(cipher.side.open(ctBytes));
  const nonce = makeNonce(cipher.recvCounter++);
  const pt = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: nonce as BufferSource }, cipher.recvKey, ctBytes as BufferSource);
  return decodeWirePayload(new Uint8Array(pt));
}

function addListener<CB>(map: Map<string, Set<CB>>, target: string, cb: CB) {
  let set = map.get(target);
  if (!set) { set = new Set(); map.set(target, set); }
  set.add(cb);
}
function removeListener<CB>(map: Map<string, Set<CB>>, target: string, cb: CB) {
  const set = map.get(target);
  if (!set) return;
  set.delete(cb);
  if (set.size === 0) map.delete(target);
}

// What every caller of a connection can do. The members are CLOSURES over
// one object's state, not prototype methods, so destructuring them is safe
// and a reference stays bound to the connection it came from.
/** One rename (board #20): the agent's physical name and its names now. */
export interface AgentRenamed {
  session: string;
  agent: string;
  label: string;
  aliases: string[];
}

export interface Connection {
  /** Dial `url`, authenticate with `token`, replace whatever socket this
   * object had. Resolves with the server's machine id. */
  connect(url: string, token: string, timeoutMs?: number, device?: DeviceKey): Promise<string | null>;
  /** Close the socket deliberately: pending RPCs reject, recovery is NOT
   * requested, and listeners / subscription refcounts are KEPT (the pages
   * that registered them are still mounted). */
  disconnect(): void;
  /** Final teardown of this object, and TERMINAL: after it, `connect` and
   * `call` reject, registering a listener or a subscription is dropped, and a
   * replacement comes only from the registry. Idempotent, and it touches no
   * other connection. */
  dispose(): void;
  /** `sealed` (board #207): the frame is sent ONLY on an encrypted (E2E) socket; on a plain one the call is
   * refused before anything is written, re-checked in the send step, so a reconnect or a downgrade between the
   * check and the write cannot send it in clear. */
  call<T = any>(method: string, params?: Record<string, unknown>, timeoutMs?: number, opts?: { sealed?: boolean }): Promise<T>;
  /** Whether the current socket is logged in with E2E (board #207): a key may be typed only then. */
  isSealed(): boolean;
  isConnected(): boolean;
  getMachineId(): string | null | undefined;
  getHostname(): string | null | undefined;
  /** The build the server said it runs in its login answer (board #368):
   * undefined while there is no authenticated socket, null when the server
   * named none (an older one). */
  getBuild(): BuildInfo | null | undefined;
  /** The capabilities the server announced in its login answer (board #377):
   * undefined while there is no authenticated socket, `[]` for an older server
   * that announced none. */
  getCaps(): string[] | undefined;
  /** Observe the capabilities of the CURRENT authenticated socket (board
   * #377): called with the list when a login answers, and with `undefined`
   * when the socket goes away or is replaced, so a page that shows or hides
   * something by capability follows a reconnect to a server with others.
   * Returns the unsubscribe. */
  onCaps(cb: (caps: string[] | undefined) => void): () => void;
  /** The capabilities of the current socket: at once if its login has
   * answered, else as soon as one does. Rejects after `timeoutMs` (a login
   * that never answers must not hold a caller forever) or when disposed. */
  whenCaps(timeoutMs?: number): Promise<string[]>;
  /** The URL the current socket was dialled with — the origin a signed
   * download URL of THIS connection must be resolved against. */
  url(): string | null;
  setOnDisconnect(cb: (() => void) | null): void;
  addPaneOutputListener(target: string, cb: PaneOutputCb): void;
  removePaneOutputListener(target: string, cb: PaneOutputCb): void;
  addPaneClosedListener(target: string, cb: PaneClosedCb): void;
  removePaneClosedListener(target: string, cb: PaneClosedCb): void;
  addTeamMessageListener(cb: (message: TeamMessage) => void): void;
  removeTeamMessageListener(cb: (message: TeamMessage) => void): void;
  /** `agent_renamed {session, agent, label, aliases}` (board #20/#21). */
  addAgentRenamedListener(cb: (renamed: AgentRenamed) => void): void;
  removeAgentRenamedListener(cb: (renamed: AgentRenamed) => void): void;
  /** Board #250: the gateway's `devices_changed` (no payload): read `devices_list` again. */
  addDevicesChangedListener(cb: () => void): void;
  removeDevicesChangedListener(cb: () => void): void;
  subscribe(target: string): void;
  unsubscribe(target: string): void;
  resubscribeActive(): void;
}

export function createConnection(): Connection {
  let ws: AppSocket | null = null;
  let wsUrl: string | null = null;
  let requestId = 0;
  const pending = new Map<number, { resolve: (v: any) => void; reject: (e: RpcClientError) => void; written?: boolean }>();
  // Board #266, TEMPORARY: what this socket was doing when an answer did not come (rpc-diag.ts; it only observes).
  const diag = createRpcDiag();
  // Per-target listener registries. Each mounted Terminal registers a callback
  // keyed by its own target, so multiple terminals (split-screen) coexist —
  // pane_output / pane_closed are routed to the matching listeners instead of a
  // single shared callback that instances would overwrite.
  //
  // Value is a Set of callbacks, NOT a single cb: two split cells can show the
  // SAME target (same window), and both must receive every push. With a single
  // cb the second registration silently replaced the first, so only one cell
  // refreshed. A Set fans out to all, and removing one cell's cb leaves the
  // other's intact.
  const paneOutputListeners = new Map<string, Set<PaneOutputCb>>();
  const paneClosedListeners = new Map<string, Set<PaneClosedCb>>();
  // Team group-chat message push listeners (Team tab). Unkeyed — one stream
  // for the whole room — so a plain Set, not a per-target map.
  const teamMessageListeners = new Set<(message: TeamMessage) => void>();
  // One rename stream for every project (board #21); the Hub keeps its room's.
  const agentRenamedListeners = new Set<(renamed: AgentRenamed) => void>();
  const devicesChangedListeners = new Set<() => void>();
  let onDisconnect: (() => void) | null = null;
  /** Who watches the current socket's capabilities (`onCaps`). */
  const capsListeners = new Set<(caps: string[] | undefined) => void>();
  /** Callers parked in `whenCaps`: disposing the connection ends their wait now, not at their timer. */
  const capsWaiters = new Set<(reason: Error) => void>();
  function emitCaps() {
    const caps = ws?._getCaps?.();
    for (const cb of [...capsListeners]) { try { cb(caps); } catch {} }
  }
  let recoveryEnabled = false;
  let disconnectNotified = false;
  // Idle-probe state. lastInboundAt is updated on every inbound message
  // (any frame: handshake, RPC reply, push). idleProbeTimer is the periodic
  // checker that fires a `ping` RPC if nothing has arrived for too long.
  let lastInboundAt = 0;
  let idleProbeTimer: ReturnType<typeof setInterval> | null = null;
  let idleProbeInFlight = false;
  // Terminal once dispose() has run: see the note on dispose() below. Nothing
  // sets it back.
  let disposed = false;

  function rejectDisposed<T>(): Promise<T> {
    const err: RpcClientError = new Error('connection disposed');
    err.code = 'DISCONNECTED';
    return Promise.reject(err);
  }

  // Subscription refcount per target. The server keeps ONE subscription entry
  // per target, so two split cells on the same window must NOT let the first
  // cell's unmount send `unsubscribe` and cut the survivor's feed. We send the
  // wire subscribe only on the 0→1 transition and unsubscribe only on 1→0.
  // (The set of who-wants-it is the count; resubscribe-on-reconnect re-sends
  // for every still-positive target.)
  const subRefcount = new Map<string, number>();

  // These take the cb so the caller can register/unregister its own listener
  // without disturbing other cells on the same target. Callers MUST pass the
  // same function reference to remove that they passed to add.
  //
  // Adding anything to a DISPOSED connection is dropped: a late registration
  // from an unmounted view must not leave state on an object the registry has
  // already forgotten. Removal always runs — it only ever deletes.
  function addPaneOutputListener(target: string, cb: PaneOutputCb) { if (!disposed) addListener(paneOutputListeners, target, cb); }
  function removePaneOutputListener(target: string, cb: PaneOutputCb) { removeListener(paneOutputListeners, target, cb); }
  function addPaneClosedListener(target: string, cb: PaneClosedCb) { if (!disposed) addListener(paneClosedListeners, target, cb); }
  function removePaneClosedListener(target: string, cb: PaneClosedCb) { removeListener(paneClosedListeners, target, cb); }
  function addTeamMessageListener(cb: (message: TeamMessage) => void) { if (!disposed) teamMessageListeners.add(cb); }
  function removeTeamMessageListener(cb: (message: TeamMessage) => void) { teamMessageListeners.delete(cb); }
  function addAgentRenamedListener(cb: (renamed: AgentRenamed) => void) { if (!disposed) agentRenamedListeners.add(cb); }
  function removeAgentRenamedListener(cb: (renamed: AgentRenamed) => void) { agentRenamedListeners.delete(cb); }
  function addDevicesChangedListener(cb: () => void) { if (!disposed) devicesChangedListeners.add(cb); }
  function removeDevicesChangedListener(cb: () => void) { devicesChangedListeners.delete(cb); }
  function setOnDisconnect(cb: (() => void) | null) { if (!disposed) onDisconnect = cb; }

  function notifyDisconnect(reason: string) {
    if (!recoveryEnabled || disconnectNotified) return;
    disconnectNotified = true;
    onDisconnect?.();
  }

  /** Every frame after the login goes through here, in order, on THIS socket. The login gate
   * is asked twice (board #502): on entry, before a cipher counter is spent, and again right
   * before the write, because the socket may have closed while the frame was encrypted. The
   * dial's own auth frames do not come here: they write the socket directly. */
  function sendOnSocket(socket: AppSocket, message: string, sealed = false, onWritten?: () => void): Promise<void> {
    if (!socket._authed) return Promise.reject(notYet());
    if (sealed && !socket._cipher) return Promise.reject(notSealed());
    const send = socket._sendQueue.then(async () => {
      if (!socket._authed) throw notYet();
      // Board #207: checked again in the step that writes, on this very socket.
      if (sealed && !socket._cipher) throw notSealed();
      const out = await encryptMsg(message, socket._cipher);
      if (sealed && typeof out === 'string') throw notSealed();
      if (!socket._authed) throw notYet();
      if (ws !== socket || socket.readyState !== WebSocket.OPEN) {
        const error: RpcClientError = new Error('connection changed before send');
        error.code = 'DISCONNECTED';
        error.outcome = 'unsent';
        throw error;
      }
      socket.send(out);
      onWritten?.();
    });
    // Keep the socket queue usable after one send fails; callers still receive
    // the original rejection through the returned promise.
    socket._sendQueue = send.catch(() => {});
    return send;
  }

  // Issue a ping RPC if the inbound channel has been silent past the
  // threshold. ping is cheap (one RTT, ~zero bytes), and using a regular
  // RPC means timeout / error handling already exists in `call()` — three
  // consecutive failures already trigger forceDisconnect.
  //
  // Skip when:
  //   - another idle probe is in flight (avoid stacking)
  //   - a real RPC is already in flight (its response will reset the clock,
  //     and stacking probes on top of a slow legitimate RPC is wasteful)
  //   - the threshold hasn't elapsed (pane_output / RPC reply already
  //     reset lastInboundAt)
  function maybeIdleProbe() {
    if (!ws || ws.readyState !== WebSocket.OPEN) return;
    if (idleProbeInFlight) return;
    if (pending.size > 0) return;
    if (Date.now() - lastInboundAt < IDLE_PROBE_THRESHOLD_MS) return;
    idleProbeInFlight = true;
    // Use a tighter timeout than RPC_TIMEOUT_MS — we already know the link
    // hasn't said anything in 8 s, no point waiting another 6.
    call('ping', {}, 4000).catch(() => {}).finally(() => {
      idleProbeInFlight = false;
    });
  }

  function startIdleProbe() {
    stopIdleProbe();
    lastInboundAt = Date.now();
    idleProbeTimer = setInterval(maybeIdleProbe, IDLE_PROBE_INTERVAL_MS);
  }

  function stopIdleProbe() {
    if (idleProbeTimer) clearInterval(idleProbeTimer);
    idleProbeTimer = null;
    idleProbeInFlight = false;
  }

  /** `ended`: how the socket ended, REQUIRED of every caller (board #266, ruling 266-4 (1)): the diagnostic's
   * records are told here, at the one place every pending call is rejected; nothing of it is kept for later. */
  function rejectAllPending(reason: string, ended: Ended) {
    diag.ended(ended);
    // A frame not yet written when its socket goes is never written: the write step checks the socket.
    for (const [id, { reject: rej, written }] of pending) {
      diag.rejected(id, written ? 'unknown' : 'unsent', ended);
      rej(Object.assign(new Error(reason || 'disconnected'), { code: 'DISCONNECTED', outcome: written ? 'unknown' as const : 'unsent' as const }));
    }
    pending.clear();
  }

  // A dial that has not settled yet. Until it does, two things are alive that
  // nothing else can reach: the promise the caller is awaiting and the connect
  // timeout. Both belong to this connection's lifetime — a superseded dial, a
  // deliberate disconnect and a dispose each have to end them, or the object is
  // "released" while a timer and an unanswered promise outlive it (review
  // P1-a, 2026-10-09).
  type Dial = { settle: () => void; fail: (err: RpcClientError) => void; timeout: ReturnType<typeof setTimeout> | null };
  const dialing = new Set<Dial>();

  function endDial(dial: Dial) {
    if (dial.timeout !== null) clearTimeout(dial.timeout);
    dial.timeout = null;
    dialing.delete(dial);
  }

  /** Settle every unfinished dial with `reason` and clear its timeout. The
   * socket itself is closed by whoever called this (connect's own teardown,
   * disconnect) — this is only about the attempt. */
  function cancelDialing(reason: string) {
    for (const dial of [...dialing]) {
      endDial(dial);
      const err: RpcClientError = new Error(reason);
      err.code = 'DISCONNECTED';
      dial.fail(err);
    }
  }

  function connect(url: string, token: string, timeoutMs = CONNECT_TIMEOUT_MS, device?: DeviceKey): Promise<string | null> {
    if (disposed) return rejectDisposed();
    // An earlier attempt still waiting for a nonce or an auth answer is over:
    // its socket is about to be replaced, so nothing can ever answer it.
    cancelDialing('superseded by new connect');
    // Close any existing connection before creating a new one.
    // IMPORTANT: null ALL handlers (including onmessage) so any in-flight events on
    // the old socket don't fire handlers that still close over module-level `ws` and
    // accidentally send frames on the NEW socket (common race during reconnect).
    if (ws) {
      ws._authed = false;
      try {
        ws.onclose = null;
        ws.onerror = null;
        ws.onmessage = null;
        ws.onopen = null;
        ws.close();
      } catch {}
      ws = null;
      emitCaps();
      stopIdleProbe();
      rejectAllPending('superseded by new connect', { how: 'replaced' });
    }
    recoveryEnabled = false;
    disconnectNotified = false;
    rpcTimeouts = 0;
    wsUrl = url;

    return new Promise<string | null>((resolveRaw, rejectRaw) => {
      // One record per attempt, so a cancellation can reach THIS promise and
      // THIS timer. Every settle path below goes through these two.
      const dial: Dial = { settle: () => {}, fail: rejectRaw, timeout: null };
      const resolve = (value: string | null) => { endDial(dial); resolveRaw(value); };
      const reject = (error: unknown) => { endDial(dial); rejectRaw(error); };
      dialing.add(dial);

      let socket!: AppSocket;
      try {
        ws = new WebSocket(url) as AppSocket;
        socket = ws;
        // Every handler below closes over this identity. A stale close or an
        // async encrypted send from an older connection must never mutate or
        // write through the module-level pointer after reconnect replaced it.
        // Receive ciphertext as ArrayBuffer rather than Blob so we can decrypt
        // synchronously without a Blob → arrayBuffer round-trip per message.
        socket.binaryType = 'arraybuffer';
        socket._sendQueue = Promise.resolve();
        socket._recvQueue = Promise.resolve();
        socket._cipher = null;
        socket._authed = false;
      } catch (e) {
        reject(e);
        return;
      }

      const timeout = setTimeout(() => failDial(new Error('connection timeout')), timeoutMs);
      dial.timeout = timeout;
      // A cancelled dial (superseded, disconnected, disposed) ends the same way a failed one does.
      dial.fail = (error) => failDial(error);

      // The login state is the SOCKET's, `socket._authed` — the one value the outbound gate,
      // the handshake below and the capability getters all read (board #502 review P2-C).
      // The mode this attempt CHOSE, explicitly: encrypted when Web Crypto exists, plain-token
      // when it does not. It is set once, at the nonce, and nothing else decides it — least of
      // all `cipher` being null, which is also what a failed login used to leave behind (board
      // #393 review: a plain success frame after a failed encrypted login then logged in).
      let encrypted = false;
      // An authentication FAILURE is the terminal state of this attempt (below).
      let failed = false;
      let cipher: Cipher | null = null;
      // Board #236: the device road's handshake, between message 1 and message 2.
      let handshake: Side | null = null;
      let serverNonce: Uint8Array | null = null;
      let machineId: string | null = null;
      let hostname: string | null = null;
      let build: BuildInfo | null = null;
      let caps: string[] = [];

      /** The terminal state of a failed attempt (board #393 review, P1-B residual). Rejecting the
       * promise is not enough: the socket and its handlers would stay live, and a later frame on
       * it — a plain `authenticated: true` after a failed encrypted login, or one already queued
       * behind the failure — could still log in, set identity and capabilities and start the
       * link's life. So the attempt ENDS: its handlers are cut, its socket is closed and, if the
       * app still points at it, released. Keyed by THIS socket: a failure that arrives late can
       * only ever close its own socket, never a newer connection's. */
      function failDial(error: unknown) {
        if (failed) return;
        failed = true;
        socket._authed = false;
        clearTimeout(timeout);
        socket.onmessage = null;
        socket.onopen = null;
        socket.onerror = null;
        socket.onclose = null;
        if (ws === socket) {
          ws = null;
          emitCaps();
          stopIdleProbe();
        }
        try { socket.close(); } catch {}
        reject(error);
      }

      function authSuccess() {
        if (failed) return;
        clearTimeout(timeout);
        socket._cipher = cipher;
        socket._authed = true;
        emitCaps();
        recoveryEnabled = true;
        disconnectNotified = false;
        // Liveness is the server's job at the protocol layer: it sends WS
        // PING every 15 s and tears down TCP after a 45 s deadline. That
        // surfaces here as `ws.onclose`. We add an application-layer idle
        // probe (below) so we trip onclose within ~14 s instead of 45 s
        // when the link goes half-open (common on mobile networks).
        startIdleProbe();
        resolve(machineId);
      }

      // Expose getters
      socket._getMachineId = () => machineId;
      socket._getHostname = () => hostname;
      socket._getBuild = () => (socket._authed ? build : undefined);
      socket._getCaps = () => (socket._authed ? caps : undefined);

      // Frames are handled strictly in arrival order. Decrypt + wire-decode is
      // async, and its latency depends on the frame: a ≥256-byte payload goes
      // through DecompressionStream (several tasks), a small one through a
      // synchronous TextDecoder — so two `await`s started back to back can
      // finish in the other order. For pane_output that paints snapshot N
      // after N+1 and, because the server only pushes on change, leaves the
      // stale screen up until the next change. One per-socket promise chain,
      // the mirror of `_sendQueue`, keeps dispatch order = wire order.
      socket.onmessage = (event) => {
        if (ws !== socket) return;
        // Any inbound message resets the idle clock — the link is alive,
        // even if the message is just a handshake / push / heartbeat.
        lastInboundAt = Date.now();
        diag.inbound(event.data);
        const job = socket._recvQueue.then(() => handleMessage(event));
        // A failed frame must not stall the chain. DURING THE HANDSHAKE any error that escapes
        // the handler — a malformed nonce, a key derivation that throws, a send on a socket
        // that is not open — is a failure of THIS attempt and goes to its failDial, never
        // swallowed (board #393 review: the dial then hung to its timeout, or a later frame was
        // still read against a half-built session). After the login the handler has already
        // turned every failure it cares about into a disconnect or a dropped frame.
        socket._recvQueue = job.catch((error) => { if (!socket._authed) failDial(error); });
      };

      async function handleMessage(event: MessageEvent) {
        if (failed || ws !== socket) return;
        // event.data is either a string (text frames: handshake, plain auth
        // path) or an ArrayBuffer (binary frames: encrypted messages).
        const isBinary = event.data instanceof ArrayBuffer;
        // Protocol-boundary escape hatch: frames are parsed from the wire and
        // narrowed by the runtime checks below, not by the type system.
        let data: any;
        if (!isBinary) {
          try { data = JSON.parse(event.data); } catch {}
        }

        // Step 1: the nonce. Until it has come, the ONLY acceptable frame is a valid one — a text
        // frame whose `server_nonce` is 32 hex digits. A push, an RPC answer, a binary frame, a
        // plain success or a malformed nonce is a protocol error: it ends the attempt, and
        // nothing is derived, sent or dispatched on its account (board #393 review).
        if (!socket._authed && !serverNonce) {
          const nonce = parseServerNonce(data?.server_nonce);
          if (!nonce) { failDial(new Error('auth failed: the first frame was not a valid server nonce')); return; }
          // Board #235: the frame's text exactly as received is the Noise prologue (#236), and the
          // one rule chooses the login: with a device key only when the dial was given one (no
          // caller passes one before S4, #240).
          socket._prologue = noisePrologue(event.data as string);
          const choice = chooseAuth(data, !!device);
          if (choice.kind === 'refused') { failDial(new Error(`auth failed: ${choice.reason}`)); return; }
          serverNonce = nonce;
          if (choice.kind === 'device' && device) {
            // Board #236: Noise IK against the pinned S, the greeting's bytes as prologue.
            await loadNoise();
            if (failed || ws !== socket) return;
            handshake = new Side(IK, true, device.key, device.pinned, new Uint8Array(0), socket._prologue);
            encrypted = true;
            socket.send(JSON.stringify({ method: 'auth', params: { kind: 'device', noise: bytesToHex(handshake.write(new Uint8Array(0))) } }));
            return;
          }
          encrypted = !!crypto.subtle;
          if (encrypted) {
            // Encrypted auth. The server names the newest handshake it speaks;
            // an older server sends no `e2e` and gets the v1 derivation.
            const version = data.e2e === E2E_VERSION ? E2E_VERSION : 1;
            const clientNonce = crypto.getRandomValues(new Uint8Array(16));
            const session = await buildSession(token, nonce, clientNonce, version);
            if (failed || ws !== socket) return;
            cipher = session.cipher;
            socket.send(JSON.stringify({
              method: 'auth',
              params: { client_nonce: bytesToHex(clientNonce), proof: bytesToHex(session.proof), e2e: version }
            }));
          } else {
            // Fallback: plain token auth (http:// context, no Web Crypto)
            socket.send(JSON.stringify({ method: 'auth', params: { token } }));
          }
          return;
        }

        // Step 2: Auth response — the only frame accepted until the login is done.
        if (!socket._authed && serverNonce) {
          if (handshake && !cipher) {
            // Board #236: message 2, ONE plain frame, or the refusal. Then the confirmation (the
            // empty payload, our first transport message); the sealed answer follows below.
            const m2 = isBinary ? null : parseNoiseAnswer(data?.noise);
            if (!m2) {
              failDial(data?.error?.code === ERR_AUTH ? refusal(data.error.message) : new Error('auth failed: expected the handshake answer'));
              return;
            }
            try { handshake.read(m2); }
            catch { failDial(new Error('auth failed: this address now answers as another gateway, or that gateway\'s key changed')); return; }
            cipher = { kind: 'noise', side: handshake };
            socket.send(handshake.seal(new Uint8Array(0)));
            return;
          }
          if (encrypted) {
            // Encrypted auth response — must arrive as a binary frame.
            if (!isBinary) {
              // ONE plain frame is expected here and it is a refusal: the server has no
              // session key for a proof it just rejected, so its `invalid proof`
              // (ERR_AUTH) comes as text (connection.rs). It is kept as such — the
              // reconnect loop stops on it instead of dialling for three minutes — and
              // it is ONLY ever a refusal: a plain frame is never read as a login that
              // succeeded (no downgrade), and any other unexpected frame stays the
              // protocol error it always was (board #393).
              if (data?.error?.code === ERR_AUTH) failDial(refusal(data.error.message));
              else failDial(new Error('auth failed: expected binary auth response'));
              return;
            }
            try {
              // An encrypted attempt decrypts with a real session key or it fails: there is no
              // mode in which the frame is read as plain text (board #393 review).
              if (!cipher) throw new Error('no session key');
              const pt = await decryptMsg(event.data, cipher);
              if (failed || ws !== socket) return;
              const resp = JSON.parse(pt);
              if (resp.result?.authenticated) { machineId = resp.result.machine_id; hostname = resp.result.hostname; build = parseBuild(resp.result.build); caps = parseCaps(resp.result.caps); authSuccess(); return; }
            } catch {}
            failDial(new Error('auth failed'));
            return;
          } else {
            // Plain (token) response — text frame.
            if (data?.result?.authenticated) { machineId = data.result.machine_id; hostname = data.result.hostname; build = parseBuild(data.result.build); caps = parseCaps(data.result.caps); authSuccess(); return; }
            // Any other answer to the login is this dial's failure, in fixed words: the server's
            // text is not carried into a message a page may show (#502 review P2-D).
            failDial(data?.error?.code === ERR_AUTH ? refusal(data.error.message) : new Error('auth failed'));
            return;
          }
        }

        // The login is not complete: nothing below — a push, an RPC answer — reaches a
        // listener. Both blocks above return for every frame while !authed; this line says so
        // where the dispatch begins, so a branch added above that forgets its `return` cannot
        // deliver a frame from a connection that has not proven anything (board #393 review).
        if (!socket._authed) return;

        // Post-auth: every encrypted message arrives as a binary frame and
        // gets decrypted + wire-decoded into JSON. Plain-token connections
        // continue to receive text frames (data is already parsed above).
        if (socket._authed && encrypted) {
          if (!isBinary) {
            // Board #236 (ruling 236-8 (3)): on the device road a text frame after the login is not
            // the gateway's (it seals everything), so the session ends, by name. The token road
            // keeps ignoring one, as it always has.
            if (cipher?.kind === 'noise') { if (ws === socket) forceDisconnect('a text frame on the device road'); }
            return;
          }
          let pt;
          try {
            if (!cipher) throw new Error('no session key');
            pt = await decryptMsg(event.data, cipher);
          }
          catch {
            // The receive counter already advanced for this frame, so every
            // later frame would fail too: the session is dead from here on.
            // Say so now — waiting for the idle probe's three timeouts left the
            // app silently frozen for ~20 s before reconnect kicked in.
            if (ws === socket) forceDisconnect('decrypt failed');
            return;
          }
          if (ws !== socket) return;
          try { data = JSON.parse(pt); } catch { return; }
        }

        if (!data) return;

        if (data.method === 'pane_output') {
          // current_command (with the pane's `agent`) is included only on the
          // first push and when it actually changes — most ticks omit it. Fan out to EVERY listener
          // on this target (multiple split cells may show the same window).
          const tgt = data.params?.target;
          const set = paneOutputListeners.get(tgt);
          if (set) for (const cb of set) cb(tgt, data.params?.content, data.params?.cursor, data.params?.current_command, data.params?.agent);
          return;
        }

        if (data.method === 'pane_closed') {
          const tgt = data.params?.target;
          const set = paneClosedListeners.get(tgt);
          if (set) for (const cb of set) cb(tgt);
          return;
        }

        if (data.method === 'team_message') {
          const m = data.params?.message;
          if (m) for (const cb of teamMessageListeners) cb(m);
          return;
        }

        if (data.method === 'agent_renamed') {
          const r = data.params;
          if (r && typeof r.session === 'string' && typeof r.agent === 'string') for (const cb of agentRenamedListeners) cb(r);
          return;
        }

        if (data.method === 'devices_changed') {
          for (const cb of devicesChangedListeners) cb();
          return;
        }

        if (data.id != null) diag.answered(data.id, data);
        if (data.id != null && pending.has(data.id)) {
          const { resolve: res, reject: rej } = pending.get(data.id)!; // guarded by pending.has above
          pending.delete(data.id);
          if (data.error) {
            const err: RpcClientError = new Error(data.error.message);
            // JSON-RPC error code, so callers can tell a definitive server answer
            // (e.g. -32601 method-not-found → no team bus) from transport errors.
            err.code = data.error.code;
            // And its optional `data`: facts a caller needs to ACT on the
            // failure rather than only show it (board #337 — which project
            // holds the scratch name, so the confirmation names it and the
            // release can only touch that one).
            if (data.error.data !== undefined) err.data = data.error.data;
            rej(err);
          } else res(data.result);
        }
      }

      socket.onclose = (ev) => {
        clearTimeout(timeout);
        if (ws !== socket) {
          return;
        }
        stopIdleProbe();
        const wasAuthed = socket._authed;
        socket._authed = false;
        ws = null;
        emitCaps();
        rejectAllPending(wasAuthed ? 'connection lost' : 'connection closed during auth', { how: 'closed', code: ev.code });
        // Surface close-frame metadata so we can tell client-initiated from
        // server-initiated from network-killed disconnects:
        //   1000 = normal close
        //   1001 = "going away" — common when an Android webview is
        //          backgrounded; the OS suspends the WS without sending
        //          a clean close. May surface here without a code at all.
        //   1006 = abnormal closure, no close frame received (usual TCP RST
        //          on mobile networks)
        //   custom 4xxx codes = the server's `break`/`return` paths just
        //          drop the connection without a code, you'll see 1006.
        if (wasAuthed) notifyDisconnect('socket closed');
        else { failed = true; reject(new Error('connection closed during auth')); }
      };

      socket.onerror = () => {
        clearTimeout(timeout);
        if (!socket._authed) failDial(new Error('connection failed'));
      };
    });
  }

  function disconnect() {
    if (disposed) return;
    const socket = ws;
    ws = null;
    emitCaps();
    recoveryEnabled = false;
    disconnectNotified = false;
    stopIdleProbe();
    rejectAllPending('disconnected', { how: 'disconnected' });
    cancelDialing('disconnected');
    if (!socket) return;
    socket._authed = false;
    socket.onclose = null;
    socket.onerror = null;
    socket.onmessage = null;
    socket.onopen = null;
    try { socket.close(); } catch {}
  }

  function isConnected(): boolean {
    return ws?.readyState === WebSocket.OPEN;
  }

  function getMachineId(): string | null | undefined {
    return ws?._getMachineId?.();
  }

  function getHostname(): string | null | undefined {
    return ws?._getHostname?.();
  }

  function getBuild(): BuildInfo | null | undefined {
    return ws?._getBuild?.();
  }

  function getCaps(): string[] | undefined {
    return ws?._getCaps?.();
  }

  function onCaps(cb: (caps: string[] | undefined) => void): () => void {
    capsListeners.add(cb);
    return () => { capsListeners.delete(cb); };
  }

  function whenCaps(timeoutMs = 5000): Promise<string[]> {
    if (disposed) return Promise.reject(new Error('connection disposed'));
    const known = getCaps();
    if (known) return Promise.resolve(known);
    return new Promise<string[]>((resolve, reject) => {
      const done = () => { clearTimeout(timer); off(); capsWaiters.delete(abort); };
      const abort = (reason: Error) => { done(); reject(reason); };
      const off = onCaps((caps) => { if (caps) { done(); resolve(caps); } });
      const timer = setTimeout(() => abort(new Error('the server has not answered its login')), timeoutMs);
      capsWaiters.add(abort);
    });
  }

  let rpcTimeouts = 0;

  function forceDisconnect(reason?: string) {
    if (!ws) return;
    const socket = ws;
    ws = null;
    emitCaps();
    socket._authed = false;
    socket.onclose = null;
    socket.onerror = null;
    socket.onmessage = null;
    socket.onopen = null;
    try { socket.close(); } catch {}
    stopIdleProbe();
    rejectAllPending(reason || 'forced disconnect', { how: 'forced' });
    notifyDisconnect(reason || 'forced disconnect');
  }

  function isSealed(): boolean {
    return !!ws && ws._authed && !!ws._cipher;
  }

  function call<T = any>(method: string, params: Record<string, unknown> = {}, timeoutMs = RPC_TIMEOUT_MS, opts: { sealed?: boolean } = {}): Promise<T> {
    if (disposed) return rejectDisposed<T>();
    return new Promise<T>((resolve, reject) => {
      if (!ws || ws.readyState !== WebSocket.OPEN) {
        notifyDisconnect('RPC attempted without an open socket');
        diag.refusedNow(method, params, timeoutMs, 'not-connected');
        const error: RpcClientError = new Error('not connected');
        error.code = 'DISCONNECTED';
        error.outcome = 'unsent';
        reject(error);
        return;
      }
      // Open but not logged in yet (board #502): refused at once, with no timer and no
      // disconnect — the dial in flight decides this socket's fate, and nothing is queued.
      if (!ws._authed) { diag.refusedNow(method, params, timeoutMs, 'not-logged-in'); reject(notYet()); return; }
      const socket = ws;
      const id = ++requestId;
      diag.begin(id, method, params, timeoutMs);
      const timer = setTimeout(() => {
        pending.delete(id);
        diag.timedOut(id, socket, [...pending.keys()]);
        rpcTimeouts++;
        // Only tear down the connection when consecutive timeouts *and* there
        // is nothing else still in flight. If another RPC is still pending
        // (e.g. a big download), its single huge response frame is almost
        // certainly what's delaying our little polling RPCs — the link is
        // alive, just momentarily monopolized. We'd rather let the pollers
        // fail individually and keep the connection open. Real dead-link
        // scenarios still trip: once the long RPC also fails or completes,
        // the next idle window will re-check.
        const inboundSilenceMs = Date.now() - lastInboundAt;
        if (rpcTimeouts >= 3 && pending.size === 0 && inboundSilenceMs >= TIMEOUT_DISCONNECT_INBOUND_SILENCE_MS) {
          forceDisconnect('3 consecutive RPC timeouts');
        } else if (rpcTimeouts >= 3 && inboundSilenceMs < TIMEOUT_DISCONNECT_INBOUND_SILENCE_MS) {
          // Server pushes are still arriving — the link is alive but slow
          // (or our requests are being starved by a big inbound frame).
          // Reset the counter so we re-evaluate from scratch instead of
          // tripping the breaker the moment pushes pause.
          rpcTimeouts = 0;
        }
        // Written or still queued to be: the server may act on it (board #257).
        reject(Object.assign(new Error('request timeout'), { outcome: 'unknown' as const }));
      }, timeoutMs);
      const entry: { resolve: (v: any) => void; reject: (e: RpcClientError) => void; written?: boolean } = {
        resolve: (v) => { clearTimeout(timer); rpcTimeouts = 0; resolve(v); },
        reject: (e) => { clearTimeout(timer); reject(e); },
      };
      pending.set(id, entry);
      const msg = JSON.stringify({ id, method, params });
      sendOnSocket(socket, msg, !!opts.sealed, () => { entry.written = true; diag.written(id, socket); }).catch((error) => {
        pending.delete(id);
        diag.settled(id);
        clearTimeout(timer);
        if (error?.code !== 'NOT_SEALED') notifyDisconnect('RPC send lost its socket');
        reject(error);
      });
    });
  }

  // Before the login only the refcount moves (board #502): the server would answer the frame
  // with `auth required` and close. The login's owner replays the live set
  // (`resubscribeActive`) once the dial has come up.
  function sendSubscribe(target: string) {
    if (!ws || ws.readyState !== WebSocket.OPEN || !ws._authed) return;
    const msg = JSON.stringify({ method: 'subscribe', params: { target } });
    const socket = ws;
    sendOnSocket(socket, msg).catch(() => {});
  }
  function sendUnsubscribe(target: string) {
    if (!ws || ws.readyState !== WebSocket.OPEN || !ws._authed) return;
    const msg = JSON.stringify({ method: 'unsubscribe', params: { target } });
    const socket = ws;
    sendOnSocket(socket, msg).catch(() => {});
  }

  function subscribe(target: string) {
    if (disposed) return;
    const n = (subRefcount.get(target) || 0) + 1;
    subRefcount.set(target, n);
    if (n === 1) sendSubscribe(target); // first subscriber → tell the server
  }

  function unsubscribe(target: string) {
    if (disposed) return;
    const n = (subRefcount.get(target) || 0) - 1;
    if (n <= 0) {
      subRefcount.delete(target);
      sendUnsubscribe(target); // last subscriber left → tell the server
    } else {
      subRefcount.set(target, n);
    }
  }

  // Re-send subscribe for every target with a live refcount. Used after a
  // reconnect, where the server forgot all subscriptions. Does NOT change
  // refcounts (the cells are still mounted; only the wire state was lost).
  function resubscribeActive() {
    if (disposed) return;
    for (const target of subRefcount.keys()) sendSubscribe(target);
  }

  function url(): string | null {
    return wsUrl;
  }

  // dispose() is the END of this object, not a reset (review P1-b,
  // 2026-10-09). Without a terminal flag an old handle held by a retry
  // closure or an unmounted view could dial again AFTER the registry removed
  // it: `ensure(key)` would then hand out a fresh object while the forgotten
  // one still owned a live socket — two connections behind one key, one of
  // them invisible to the registry that is supposed to own every lifetime.
  // A new connection comes only from the registry.
  //
  // disconnect() is the other verb and is unchanged: it keeps the listener
  // registries and the subscription refcounts, because a reconnect to the same
  // server must not lose a still-mounted Terminal's feed.
  function dispose() {
    if (disposed) return;
    disconnect(); // ends the socket, the pending RPCs and any unfinished dial
    disposed = true;
    onDisconnect = null;
    paneOutputListeners.clear();
    paneClosedListeners.clear();
    teamMessageListeners.clear();
    agentRenamedListeners.clear();
    devicesChangedListeners.clear();
    for (const abort of [...capsWaiters]) abort(new Error('connection disposed'));
    capsListeners.clear();
    subRefcount.clear();
    diag.dispose();
  }

  return {
    connect, disconnect, dispose, call, isSealed, isConnected, getMachineId, getHostname, getBuild, getCaps, onCaps, whenCaps, url,
    setOnDisconnect,
    addPaneOutputListener, removePaneOutputListener,
    addPaneClosedListener, removePaneClosedListener,
    addTeamMessageListener, removeTeamMessageListener,
    addAgentRenamedListener, removeAgentRenamedListener,
    addDevicesChangedListener, removeDevicesChangedListener,
    subscribe, unsubscribe, resubscribeActive,
  };
}
