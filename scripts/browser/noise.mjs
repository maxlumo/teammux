// The device-road cases of test:browser (board #236, ruling 236-5). The page (noise-entry.js) is a normal
// Vite build of the product's loader and connection.ts, except that the module's glue stays a file of its
// own, served verbatim beside the .wasm (so the harness can hash both against the manifest: the page
// cannot hash on a non-secure origin). It is served at http://gateway.lan:<port> (Chrome maps the name to
// loopback, so the origin is NOT secure) under the policy the gateway gives its UI (csp.mjs
// `servedPolicy`), and its WebSocket reaches this server's gateway double. The control serves the policy
// without 'wasm-unsafe-eval' and must see the module refused.
//
// NAMED LIMIT (testing.md): in a browser the native side is proved by the identity of these bytes and by
// the node row against the native gateway (noise_tests.rs), not by a live native peer; the live pair (a
// WebView's module against the real gateway) is S4's acceptance on the owner's devices (#240).
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { extname, join, relative, resolve } from 'node:path';
import { servedPolicy } from './csp.mjs';
import { gatewayDouble, newKeypair, GLUE, WASM } from '../noise-double.mjs';

const root = resolve(import.meta.dirname, '../..');
const MANIFEST = JSON.parse(readFileSync(join(root, 'src/lib/core/noise/manifest.json'), 'utf8'));
export const NOISE_CASES = [
  { name: 'phone-390', width: 390, height: 844, touch: true, step: 'device-road', id: 'phone-390/device-road' },
  { name: 'desktop-1280', width: 1280, height: 900, touch: false, step: 'control-no-wasm-eval', id: 'desktop-1280/control-no-wasm-unsafe-eval' },
];
const GLUE_PATH = '/noise/noisewasm.js';

/** The page: the entry bundled, the glue external at GLUE_PATH. */
export async function buildNoisePage(out) {
  const { build } = await import('vite');
  const src = join(out, 'noise-src');
  mkdirSync(src, { recursive: true });
  const entry = relative(src, join(root, 'scripts/browser/noise-entry.js'));
  writeFileSync(join(src, 'index.html'), `<!doctype html><html><head><meta charset="utf-8"></head><body><script type="module" src="./${entry}"></script></body></html>`);
  const glue = (id) => id.endsWith('/src/lib/core/noise/noisewasm.js');
  await build({ configFile: false, root: src, base: './', publicDir: false, cacheDir: join(out, 'vite-cache-noise'), logLevel: 'error',
    build: { target: 'esnext', outDir: join(out, 'noise'), emptyOutDir: true, minify: false, rollupOptions: { external: glue, output: { paths: (id) => (glue(id) ? GLUE_PATH : id) } } } });
}

const sha = (b) => createHash('sha256').update(b).digest('hex');

/** One WebSocket connection on `socket` (RFC 6455, server side: unmasked frames out, masked in; the
 * fixture's own, since the repository has no WebSocket server package), driving `double`. */
function serveWs(req, socket, double) {
  const accept = createHash('sha1').update(`${req.headers['sec-websocket-key']}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest('base64');
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  const send = (data) => {
    const body = typeof data === 'string' ? Buffer.from(data) : Buffer.from(data);
    const op = typeof data === 'string' ? 1 : 2;
    const head = body.length < 126 ? Buffer.from([0x80 | op, body.length]) : body.length < 65536 ? Buffer.from([0x80 | op, 126, body.length >> 8, body.length & 255]) : Buffer.concat([Buffer.from([0x80 | op, 127]), (() => { const b = Buffer.alloc(8); b.writeBigUInt64BE(BigInt(body.length)); return b; })()]);
    socket.write(Buffer.concat([head, body]));
  };
  const close = () => { socket.end(Buffer.from([0x88, 0])); };
  send(double.greeting);
  let buf = Buffer.alloc(0);
  let parts = [];
  let partOp = 0;
  socket.on('data', (chunk) => {
    buf = Buffer.concat([buf, chunk]);
    for (;;) {
      if (buf.length < 2) return;
      const fin = buf[0] & 0x80, op = buf[0] & 15;
      let len = buf[1] & 127, at = 2;
      if (len === 126) { if (buf.length < 4) return; len = buf.readUInt16BE(2); at = 4; } else if (len === 127) { if (buf.length < 10) return; len = Number(buf.readBigUInt64BE(2)); at = 10; }
      if (buf.length < at + 4 + len) return;
      const mask = buf.subarray(at, at + 4);
      const body = Buffer.from(buf.subarray(at + 4, at + 4 + len));
      for (let i = 0; i < body.length; i++) body[i] ^= mask[i & 3];
      buf = buf.subarray(at + 4 + len);
      if (op === 8) return close();
      if (op === 9) { socket.write(Buffer.concat([Buffer.from([0x8a, body.length]), body])); continue; }
      if (op === 1 || op === 2) { partOp = op; parts = []; }
      parts.push(body);
      if (!fin) continue;
      const msg = Buffer.concat(parts);
      const out = double.receive(partOp === 1 ? msg.toString('utf8') : new Uint8Array(msg));
      for (const f of out.send) send(f);
      if (out.close) return close();
    }
  });
  socket.on('error', () => {});
}

/** The page server: the page under the served UI's policy (or the control's), the glue and the .wasm
 * verbatim, the WebSocket to a gateway double knowing `device`. Records the bytes it served. */
async function startServer(dir, s, device) {
  const served = {};
  const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.wasm': 'application/wasm' };
  const server = createServer((req, res) => {
    const url = new URL(req.url, 'http://fixture');
    let body;
    if (url.pathname === GLUE_PATH) body = readFileSync(GLUE);
    else if (url.pathname === '/noise/noisewasm_bg.wasm') body = readFileSync(WASM);
    else {
      const p = resolve(dir, `.${url.pathname === '/' ? '/index.html' : url.pathname}`);
      if (!p.startsWith(`${dir}/`)) return res.writeHead(404).end();
      try { body = readFileSync(p); } catch { return res.writeHead(404).end(); }
    }
    served[url.pathname] = sha(body);
    res.setHeader('Content-Type', types[extname(url.pathname)] ?? (url.pathname === '/' ? types['.html'] : 'application/octet-stream'));
    if (url.pathname === '/') {
      const policy = servedPolicy(body.toString('utf8'));
      res.setHeader('Content-Security-Policy', url.searchParams.has('control') ? policy.replace(" 'wasm-unsafe-eval'", '') : policy);
    }
    res.end(body);
  });
  server.on('upgrade', (req, socket) => serveWs(req, socket, gatewayDouble({ s, devices: new Set([Buffer.from(device.public).toString('hex')]) })));
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  return { server, port: server.address().port, served };
}

function judge(step, s, served) {
  const why = [];
  const d = s.done ?? {};
  if (d.secure !== false) why.push(`the origin is a secure context (${d.secure}): not the non-secure case`);
  if (served['/noise/noisewasm_bg.wasm'] !== MANIFEST.outputs['noisewasm_bg.wasm']) why.push(`the served .wasm is not the manifest's bytes (${served['/noise/noisewasm_bg.wasm']})`);
  if (served[GLUE_PATH] !== MANIFEST.outputs['noisewasm.js']) why.push(`the served glue is not the manifest's bytes (${served[GLUE_PATH]})`);
  if (step === 'control-no-wasm-eval') {
    if (d.loaded !== false) why.push(`the control: without 'wasm-unsafe-eval' the module should be refused, it loaded: the case proves nothing`);
    if (!s.violations.some((v) => v.startsWith('script-src') || v.startsWith('wasm'))) why.push(`the control: no policy violation was reported (${JSON.stringify(s.violations)})`);
    return why;
  }
  if (d.error) return [...why, `the page failed: ${d.error}`];
  if (d.subtle !== false) why.push('Web Crypto is present: not the non-secure origin');
  if (!(d.draws > 0)) why.push(`the module drew no randomness from crypto.getRandomValues (${d.draws})`);
  if (d.machine !== 'm-double' || d.sealed !== true) why.push(`the login: ${JSON.stringify({ machine: d.machine, sealed: d.sealed })}`);
  for (const z of d.sizes ?? []) if (z.down !== z.n || !z.up) why.push(`${z.n} bytes: ${JSON.stringify(z)}`);
  if ((d.sizes ?? []).length !== 3) why.push('not every size ran');
  if (s.violations.length) why.push(`the policy refused: ${s.violations.join('; ')}`);
  return why;
}

export async function runNoiseCases({ browser, dir, log }) {
  const failed = [];
  const s = newKeypair();
  const device = newKeypair();
  const hex = (b) => Buffer.from(b).toString('hex');
  const { server, port, served } = await startServer(dir, s, device);
  try {
    for (const c of NOISE_CASES) {
      let page = null;
      try {
        page = await browser.page(c);
        const query = `?key=${hex(device.private)}&pinned=${hex(s.public)}${c.step === 'control-no-wasm-eval' ? '&control' : ''}`;
        await page.goto(`http://gateway.lan:${port}/${query}`);
        await page.until('window.__done', 'the device road to finish', 15_000);
        const seen = await page.evaluate('({ done: window.__done, violations: window.__violations.slice() })');
        const why = judge(c.step, seen, served);
        log(`${why.length ? 'FAIL' : 'ok  '} noise ${c.id} ${JSON.stringify({ ...seen.done, violations: seen.violations.length, randomness: 'crypto.getRandomValues' })}${why.length ? ` — ${why.join('; ')}` : ''}`);
        if (why.length) failed.push(`noise ${c.id}`);
      } catch (e) {
        failed.push(`noise ${c.id}`); log(`FAIL noise ${c.id} — ${e.message}`);
      } finally {
        await page?.close().catch(() => {});
      }
    }
  } finally {
    server.closeAllConnections?.();
    await new Promise((r) => server.close(r));
  }
  return failed;
}
