// Board #236 (acceptance 4, ruling 236-5): the web client against the NATIVE gateway, run by the Rust
// row `the_web_client_logs_in_on_the_device_road_against_the_native_gateway` (noise_tests.rs), which
// starts the gateway and passes its address and keys. The REAL connection.ts and the product's loader
// with the committed module; node's own WebSocket. Prints one JSON line of what it observed.
//   node scripts/noise-cross.mjs <ws url> <S public hex> <device private hex> [<code id hex> <psk hex>]
// With a pairing code it also PAIRS a fresh key over IKpsk2 with the module's initiator (connection.ts
// has no pairing road before S4, #240), so both patterns meet the native gateway.
import { readFileSync } from 'node:fs';
import { inflateRawSync } from 'node:zlib';

globalThis.window = { addEventListener() {}, removeEventListener() {} };
const { loadNoise } = await import('../src/lib/core/noise.ts');
const { createConnection } = await import('../src/lib/core/connection.ts');
const { IKPSK2, Side } = await import('../src/lib/core/noise.ts');
const { keypair } = await import('../src/lib/core/noise/noisewasm.js');
const [url, pinned, key] = process.argv.slice(2);
await loadNoise(readFileSync(new URL('../src/lib/core/noise/noisewasm_bg.wasm', import.meta.url)));
const conn = createConnection();
const machine = await conn.connect(url, '', 10_000, { key: Buffer.from(key, 'hex'), pinned: Buffer.from(pinned, 'hex') });
const pings = await Promise.all(Array.from({ length: 20 }, () => conn.call('ping')));
// A request of one megabyte: the gateway opens a message of 17 chunks and still answers.
const big = await conn.call('ping', { pad: 'x'.repeat(1 << 20) });
const out = { machine, sealed: conn.isSealed(), pings, big };
conn.dispose();
if (process.argv[5]) out.paired = await pair(process.argv[5], process.argv[6]);
console.log(JSON.stringify(out));
process.exit(0);

/** IKpsk2 against the pinned S with a fresh key: message 1 carries the code's id; the device id the
 * gateway's sealed answer names. */
async function pair(id, psk) {
  const k = keypair();
  const ws = new WebSocket(url);
  ws.binaryType = 'arraybuffer';
  const frames = [];
  let wake = () => {};
  ws.onmessage = (e) => { frames.push(e.data); wake(); };
  const next = () => (frames.length ? Promise.resolve(frames.shift()) : new Promise((r) => { wake = () => r(frames.shift()); }));
  const greeting = await next();
  const side = new Side(IKPSK2, true, k.slice(0, 32), Buffer.from(pinned, 'hex'), Buffer.from(psk, 'hex'), new TextEncoder().encode(`tmm-noise-v1\0${greeting}`));
  ws.send(JSON.stringify({ id: 1, method: 'auth', params: { kind: 'pair', noise: Buffer.from(side.write(Buffer.from(id, 'hex'))).toString('hex') } }));
  side.read(Buffer.from(JSON.parse(await next()).noise, 'hex'));
  ws.send(side.seal(new Uint8Array(0)));
  const sealed = side.open(new Uint8Array(await next()));
  ws.close();
  // One wire payload: tag 0x00 plain, 0x01 deflate-raw (the gateway compresses a long answer).
  const body = sealed[0] === 1 ? inflateRawSync(sealed.subarray(1)) : sealed.subarray(1);
  return JSON.parse(new TextDecoder().decode(body)).result.device;
}
