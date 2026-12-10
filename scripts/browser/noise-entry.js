// The device-road page test:browser opens (board #236, ruling 236-5): the product's loader
// (src/lib/core/noise.ts) and connection.ts's device road, over a real WebSocket to the fixture
// server, which plays the gateway with the same committed module (scripts/noise-double.mjs). The page
// is served on a NON-secure origin under the served UI's policy. It reports what it saw in
// window.__done: the login, the framing's sizes both ways, the randomness the module drew, the origin.
import { createConnection } from '../../src/lib/core/connection.ts';
import { loadNoise } from '../../src/lib/core/noise.ts';

window.__violations = [];
document.addEventListener('securitypolicyviolation', (e) => window.__violations.push(`${e.effectiveDirective} ${e.blockedURI || ''}`.trim()));
// Which randomness the module used: count the calls into the one source a non-secure origin has.
let draws = 0;
const real = crypto.getRandomValues.bind(crypto);
crypto.getRandomValues = (a) => { draws += 1; return real(a); };
const unhex = (s) => Uint8Array.from(s.match(/../gu).map((h) => parseInt(h, 16)));

async function run() {
  const q = new URLSearchParams(location.search);
  const out = { secure: isSecureContext, subtle: !!crypto.subtle };
  try { await loadNoise(); } catch (e) { return { ...out, loaded: false, error: `the module did not load: ${e.message}` }; }
  out.loaded = true;
  const before = draws;
  const conn = createConnection();
  out.machine = await conn.connect(`ws://${location.host}/ws`, '', 10_000, { key: unhex(q.get('key')), pinned: unhex(q.get('pinned')) });
  out.draws = draws - before;
  out.sealed = conn.isSealed();
  out.sizes = [];
  for (const n of [0, 65_519, 1 << 20]) {
    const down = (await conn.call('sized', { n })).length;
    const data = 'y'.repeat(n);
    const up = (await conn.call('echo', { data })) === data;
    out.sizes.push({ n, down, up });
  }
  conn.dispose();
  return out;
}
run().then((r) => { window.__done = r; }, (e) => { window.__done = { error: String(e?.message ?? e) }; });
