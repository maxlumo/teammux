// Board #236 (ruling 236-5): a GATEWAY DOUBLE for the device road, for tests only. It plays the
// gateway's side of the device login (src-tauri/src/server/noise.rs) with the clients' OWN committed
// Noise module (the responder role of the same snow; crates/noise-wasm says why the module carries it):
// the greeting, message 1 under S and the greeting's prologue, message 2, the confirmation, the sealed
// answer, then RPCs. Used by the node rows (src/lib/core/connection-device.test.ts) and by the browser
// rig's fixture server (scripts/browser/noise.mjs). The native gateway is the Rust rows' peer
// (src-tauri/src/server/noise_tests.rs), which also drives the real web client from node.
import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { inflateRawSync } from 'node:zlib';
import { initSync, keypair, Side } from '../src/lib/core/noise/noisewasm.js';

export const WASM = new URL('../src/lib/core/noise/noisewasm_bg.wasm', import.meta.url);
export const GLUE = new URL('../src/lib/core/noise/noisewasm.js', import.meta.url);
initSync({ module: readFileSync(WASM) });

export const IK = 'Noise_IK_25519_ChaChaPoly_SHA256';
const hex = (b) => Buffer.from(b).toString('hex');

/** A fresh X25519 key pair from the module. */
export function newKeypair() {
  const k = keypair();
  return { private: k.slice(0, 32), public: k.slice(32) };
}

/** One wire payload (connection.ts `encodeWirePayload`): tag 0x00 plain or 0x01 deflate-raw. */
function decodeWire(bytes) {
  if (bytes[0] === 0) return Buffer.from(bytes.subarray(1)).toString('utf8');
  if (bytes[0] === 1) return inflateRawSync(bytes.subarray(1)).toString('utf8');
  throw new Error(`wire tag ${bytes[0]}`);
}
const encodeWire = (text) => Buffer.concat([Buffer.from([0]), Buffer.from(text, 'utf8')]);

/**
 * One connection's gateway side. `s` the gateway's static key pair, `devices` the known device
 * public keys (hex). `receive(frame)` takes one inbound frame (a string, or bytes) and returns
 * `{ send: [frames], close }`. RPCs: `ping` → "pong"; `echo` → its `data`; `sized` → `n` bytes.
 */
export function gatewayDouble({ s, devices, machineId = 'm-double' }) {
  const greeting = JSON.stringify({ server_nonce: hex(randomBytes(16)), e2e: 2, version: 1, auth: ['token', 'device', 'pair'] });
  const prologue = new TextEncoder().encode(`tmm-noise-v1\0${greeting}`);
  let side = null;
  let confirmed = false;
  const refuse = (message) => ({ send: [JSON.stringify({ id: null, error: { code: -32000, message } })], close: true });
  return {
    greeting,
    receive(frame) {
      if (!side) {
        const req = JSON.parse(frame);
        if (req.params?.kind !== 'device') return refuse('malformed device login');
        side = new Side(IK, false, s.private, new Uint8Array(0), new Uint8Array(0), prologue);
        try { side.read(Buffer.from(req.params.noise, 'hex')); } catch { return refuse('device login refused'); }
        if (!devices.has(hex(side.remote_static()))) return refuse('device login refused');
        return { send: [JSON.stringify({ noise: hex(side.write(new Uint8Array(0))) })], close: false };
      }
      if (typeof frame === 'string') return { send: [], close: true }; // the device road is binary only
      let plain;
      try { plain = side.open(frame); } catch { return { send: [], close: true }; }
      if (!confirmed) {
        if (plain.length !== 0) return { send: [], close: true };
        confirmed = true;
        const answer = { result: { authenticated: true, machine_id: machineId, hostname: 'double', device: 'dev-double', caps: [] } };
        return { send: [side.seal(encodeWire(JSON.stringify(answer)))], close: false };
      }
      const req = JSON.parse(decodeWire(plain));
      const result = req.method === 'ping' ? 'pong' : req.method === 'echo' ? req.params.data : req.method === 'sized' ? 'x'.repeat(req.params.n) : null;
      return { send: [side.seal(encodeWire(JSON.stringify({ id: req.id, result })))], close: false };
    },
  };
}
