// The smallest Chrome DevTools Protocol client this repository's browser checks need (board #93):
// node built-ins only, the browser driven over --remote-debugging-pipe (fd 3 in, fd 4 out, one JSON
// message per NUL), so it opens no port. One browser; each case gets its own browser context.
import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

/** The flags, each with its reason (logged by the caller). */
export const FLAGS = [
  ['--headless', 'no display in the runner'],
  ['--remote-debugging-pipe', 'the protocol over fds 3/4: no port'],
  ['--no-sandbox', "the runner's container gives Chrome no user namespace for its own sandbox; the page is a local fixture and the container has no network"],
  ['--disable-gpu', 'software rendering only'],
  ['--disable-dev-shm-usage', "the renderers' shared memory in /tmp, not the container's 64 MB /dev/shm, which ran out and crashed the renderer (board #194)"],
  ['--no-first-run', 'no first-run work in the private profile'],
  ['--host-resolver-rules=MAP gateway.lan 127.0.0.1', "the device-road case's NON-secure origin, http://gateway.lan (board #236): a name, not loopback, so isSecureContext is false"],
];

/** Start `binary`; resolves to { send, close, page }. `answerMs`: how long one request may go unanswered. */
export function launch(binary, { answerMs = 15_000 } = {}) {
  const profile = mkdtempSync(join(tmpdir(), 'browser-check-'));
  const proc = spawn(binary, [...FLAGS.map(([f]) => f), `--user-data-dir=${profile}`, 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe', 'pipe', 'pipe'] });
  let buf = Buffer.alloc(0), id = 0, stderr = '', lost = null, exited = false;
  const waiting = new Map();
  // The TRANSPORT ends once, by name: the protocol pipe broke or reached its end (EPIPE, ECONNRESET,
  // EOF), or the process exited or could not start. Every request in flight and every later one is
  // refused with that reason. The PROCESS is a separate fact (`ended`).
  const lose = (why) => {
    if (lost) return;
    lost = new Error(`the browser is gone (${why})${stderr.trim() ? `: ${stderr.trim()}` : ''}`);
    for (const w of waiting.values()) { clearTimeout(w.timer); w.rej(lost); }
    waiting.clear();
  };
  const ended = new Promise((res) => {
    proc.once('exit', (code, signal) => { exited = true; lose(signal ? `signal ${signal}` : `exit ${code}`); res(); });
    proc.once('error', (e) => { exited = proc.pid === undefined; lose(e.code ?? e.message); if (exited) res(); });
  });
  proc.stderr.on('data', (d) => { stderr = (stderr + d).slice(-2000); });
  proc.stdio[3].on('error', (e) => lose(`its protocol pipe broke: ${e.code ?? e.message}`));
  proc.stdio[4].on('error', (e) => lose(`its protocol pipe broke: ${e.code ?? e.message}`));
  proc.stdio[4].on('end', () => lose('its protocol pipe closed'));
  proc.stdio[4].on('data', (d) => {
    buf = Buffer.concat([buf, d]);
    for (let i; (i = buf.indexOf(0)) >= 0; buf = buf.subarray(i + 1)) {
      const m = JSON.parse(buf.subarray(0, i).toString());
      const w = m.id && waiting.get(m.id);
      if (!w) continue;
      waiting.delete(m.id);
      clearTimeout(w.timer);
      if (m.error) w.rej(new Error(`${w.method}: ${m.error.message}`)); else w.res(m.result);
    }
  });
  const send = (method, params = {}, sessionId) => new Promise((res, rej) => {
    if (lost) return rej(lost);
    const m = { id: ++id, method, params, ...(sessionId ? { sessionId } : {}) };
    // A request left unanswered fails by name, never waited on until the runner's limit. It fails
    // ITSELF only: a hung page fails its case, and the next case gets a fresh context.
    const timer = setTimeout(() => { waiting.delete(m.id); rej(new Error(`no answer to ${method} in ${answerMs} ms`)); }, answerMs);
    waiting.set(m.id, { res, rej, method, timer });
    proc.stdio[3].write(`${JSON.stringify(m)}\0`);
  });
  /** Ends the transport and the owned process, and resolves once the process is gone. */
  const close = () => {
    lose('closed');
    if (!exited) proc.kill('SIGKILL');
    return ended;
  };
  /** A fresh browser context with one page at `width`×`height` (touch: a phone). `insecureTls`: this page alone
   * ignores certificate errors (board #249: the cross-origin cases' self-signed https gateway). */
  async function page({ width, height, touch, insecureTls = false }) {
    const { browserContextId } = await send('Target.createBrowserContext');
    const { targetId } = await send('Target.createTarget', { url: 'about:blank', browserContextId });
    const { sessionId: s } = await send('Target.attachToTarget', { targetId, flatten: true });
    if (insecureTls) await send('Security.setIgnoreCertificateErrors', { ignore: true }, s);
    await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: touch }, s);
    await send('Emulation.setTouchEmulationEnabled', { enabled: touch, maxTouchPoints: touch ? 5 : 1 }, s);
    // The page's own errors, kept for a failed case's report.
    await send('Page.addScriptToEvaluateOnNewDocument', { source: "window.__errors=[];addEventListener('error',(e)=>__errors.push(String(e.message||e.target?.src)),true);addEventListener('unhandledrejection',(e)=>__errors.push(String(e.reason)))" }, s);
    const evaluate = async (expression) => {
      const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, s);
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
      return r.result.value;
    };
    return {
      evaluate,
      goto: (url) => send('Page.navigate', { url }, s),
      /** The system's colour preference as the page sees it (board #213: app theme × system theme). */
      prefers: (scheme) => send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }, s),
      /** The mouse moved to (x, y): what lies there is hovered (board #260: a hovered row's wash). */
      hover: (x, y) => send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y }, s),
      /** The left button pressed or released at (x, y), as a hand would (board #259: what lies under the point). */
      mouse: (type, x, y) => send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mousePressed' ? 1 : 0, clickCount: 1 }, s),
      /** The viewport changed in place (board #259: a phone's keyboard simulated by the viewport's height). */
      resize: (w, h) => send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: touch }, s),
      /** The page as it is drawn now, a PNG's bytes (a failed case's evidence). */
      screenshot: async () => Buffer.from((await send('Page.captureScreenshot', { format: 'png' }, s)).data, 'base64'),
      /** Poll `expression` until it is truthy (25 ms steps, `ms` at most); its value, or a named failure. */
      async until(expression, what, ms = 10_000) {
        for (const end = Date.now() + ms; Date.now() < end; await new Promise((r) => setTimeout(r, 25))) {
          const v = await evaluate(expression).catch(() => null);
          if (v) return v;
        }
        throw new Error(`timed out after ${ms} ms waiting for ${what}`);
      },
      close: () => send('Target.disposeBrowserContext', { browserContextId }),
    };
  }
  return { send, close, page };
}
