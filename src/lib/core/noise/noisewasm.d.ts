/* tslint:disable */
/* eslint-disable */

/**
 * One side of a Noise session: a handshake, then its transport.
 */
export class Side {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * `pattern` a Noise protocol name; `local` this side's static private key; `remote` the
     * other side's static public key (empty: none); `psk` a 32-byte pre-shared key for psk2
     * (empty: none); `prologue` the bytes both sides bind.
     */
    constructor(pattern: string, initiator: boolean, local: Uint8Array | number[], remote: Uint8Array | number[], psk: Uint8Array | number[], prologue: Uint8Array | number[]);
    /**
     * The payload of one framed WebSocket message; any fault refuses the whole message.
     */
    open(message: Uint8Array | number[]): Uint8Array;
    /**
     * The payload of the next message `msg`.
     */
    read(msg: Uint8Array | number[]): Uint8Array;
    /**
     * The other side's static public key, once the handshake has read it (empty before). A
     * responder needs it to know who is logging in; the clients are initiators and pin the key
     * themselves, so in the shipped module only the tests' gateway double calls it.
     */
    remote_static(): Uint8Array;
    /**
     * One wire payload as ONE framed WebSocket message of transport messages (`noise_frame`,
     * ruling 236-3 (a)), after the handshake.
     */
    seal(payload: Uint8Array | number[]): Uint8Array;
    /**
     * The handshake is complete: transport messages follow.
     */
    transport(): boolean;
    /**
     * The next message carrying `payload`.
     */
    write(payload: Uint8Array | number[]): Uint8Array;
}

/**
 * A fresh X25519 key pair from the browser's randomness: private ‖ public, 64 bytes.
 */
export function keypair(): Uint8Array;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_side_free: (a: number, b: number) => void;
    readonly keypair: () => [number, number, number, number];
    readonly side_new: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number) => [number, number, number];
    readonly side_open: (a: number, b: number, c: number) => [number, number, number, number];
    readonly side_read: (a: number, b: number, c: number) => [number, number, number, number];
    readonly side_remote_static: (a: number) => [number, number];
    readonly side_seal: (a: number, b: number, c: number) => [number, number, number, number];
    readonly side_transport: (a: number) => number;
    readonly side_write: (a: number, b: number, c: number) => [number, number, number, number];
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
