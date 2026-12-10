// Board #236 (ruling 236-1 (2)): the ONE loader of the clients' Noise module, the committed
// src/lib/core/noise/ (snow 0.10.3 compiled to WebAssembly by crates/noise-wasm; the SAME snow and
// the SAME framing, crates/noise-frame, as the gateway). Nothing else imports the module.
import init, { keypair, Side } from './noise/noisewasm.js';

// `keypair`: the G1 probe's one call (board #239), removed with the probe.
export { keypair, Side };

/** The device login's and the pairing's protocols (ruling 236-3 (b)); `server/noise.rs` names the same. */
export const IK = 'Noise_IK_25519_ChaChaPoly_SHA256';
export const IKPSK2 = 'Noise_IKpsk2_25519_ChaChaPoly_SHA256';

/** Load the module (the glue loads it once and retries after a failure). A page fetches the
 * `.wasm` beside the glue (the bundler emits it as an asset); node passes its bytes. */
export function loadNoise(bytes?: BufferSource): Promise<unknown> {
  return init(bytes ? { module_or_path: bytes } : undefined);
}
