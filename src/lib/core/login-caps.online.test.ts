// Board #184: whenOnline, the one wait an upload makes for its connection's login (login-caps.ts).
import test from 'node:test';
import assert from 'node:assert/strict';
import { whenOnline, ONLINE_WAIT_MS } from './login-caps.ts';

function connection(online: boolean) {
  const waiters = new Set<(c: string[]) => void>();
  let up = online;
  return {
    getCaps: () => (up ? [] : undefined),
    whenCaps: (ms = 5000) => (up ? Promise.resolve([]) : new Promise<string[]>((resolve, reject) => {
      const done = (c: string[]) => { clearTimeout(timer); resolve(c); };
      const timer = setTimeout(() => { waiters.delete(done); reject(new Error('the server has not answered its login')); }, ms);
      waiters.add(done);
    })),
    login() { up = true; for (const w of waiters) w([]); waiters.clear(); },
  };
}

test('#184: online: resolves at once and says nothing', async () => {
  let told = 0;
  await whenOnline(connection(true), undefined, () => { told += 1; });
  assert.equal(told, 0);
});
test('#184: down: says it waits, and resolves when the login answers', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const c = connection(false);
  let told = 0, done = false;
  const wait = whenOnline(c, undefined, () => { told += 1; }).then(() => { done = true; });
  t.mock.timers.tick(2000); await Promise.resolve();
  assert.equal(told, 1); assert.equal(done, false);
  c.login(); await wait;
  assert.equal(done, true);
});
test('#184: down past the bound: the error call() gives today, \u2018not connected\u2019, DISCONNECTED', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  assert.equal(ONLINE_WAIT_MS, 15000);
  const wait = whenOnline(connection(false));
  t.mock.timers.tick(ONLINE_WAIT_MS);
  await assert.rejects(wait, (e: Error & { code?: string }) => e.message === 'not connected' && e.code === 'DISCONNECTED');
});
test('#184: a signal ends the wait with an AbortError, before or during it', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const c = connection(false), control = new AbortController();
  const wait = whenOnline(c, control.signal);
  control.abort();
  await assert.rejects(wait, { name: 'AbortError' });
  await assert.rejects(whenOnline(c, control.signal), { name: 'AbortError' });
});
// Validator-2 note 13: the login and the cancel can land in one turn. The cancel wins: whenOnline asks the
// signal again after the login answered, so the caller starts nothing.
test('#184: a login and a cancel in the same turn end the wait with an AbortError', async () => {
  let login!: (c: string[]) => void;
  const c = { getCaps: () => undefined, whenCaps: () => new Promise<string[]>((r) => { login = r; }) };
  const control = new AbortController();
  const wait = whenOnline(c, control.signal);
  login([]); control.abort();
  await assert.rejects(wait, { name: 'AbortError' });
});
