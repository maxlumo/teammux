// Board #307: the error line's rule, through its public interface.
import test from 'node:test';
import assert from 'node:assert/strict';

// Unit shim for a .svelte.ts module (testing.md): `$state` is the identity, as board-drafts.test.ts does.
(globalThis as any).$state = (v: unknown) => v;
const { createErrorLine } = await import('./board-errors.svelte.ts');

test('an act\u2019s failure writes unless a later-started act\u2019s error stands, in the three orders (note 24)', () => {
  const a = createErrorLine();
  const older = a.start(), later = a.start();
  a.actFailed(older, 'OLDER FAILED'); a.actFailed(later, 'LATER FAILED');
  assert.equal(a.shown, 'LATER FAILED', 'the older fails first, then the later: the later is shown');
  const b = createErrorLine();
  const o = b.start(), l = b.start();
  b.actFailed(l, 'LATER FAILED'); b.actFailed(o, 'OLDER FAILED');
  assert.equal(b.shown, 'LATER FAILED', 'the later fails first, then the older: the later stays');
  const c = createErrorLine();
  const first = c.start(); c.start(); // the later act starts, and succeeds: it writes nothing
  c.actFailed(first, 'OLDER FAILED');
  assert.equal(c.shown, 'OLDER FAILED', 'the later succeeded, then the older fails: the line was free, it is said');
});

test('the line shows the act\u2019s error, else the detail read\u2019s, else the list\u2019s; each clears by its own edge', () => {
  const e = createErrorLine();
  e.list('LIST'); e.read('READ'); e.actFailed(e.start(), 'ACT');
  assert.equal(e.shown, 'ACT');
  e.read(''); e.list('');
  assert.equal(e.shown, 'ACT', 'no read clears the act\u2019s');
  e.start();
  assert.equal(e.shown, '', 'the next act\u2019s start does');
  e.read('READ'); e.list('LIST');
  assert.equal(e.shown, 'READ');
  e.left();
  assert.equal(e.shown, 'LIST', 'leaving clears the act\u2019s and the detail read\u2019s, not the list\u2019s');
  e.cleared();
  assert.equal(e.shown, '', 'another project clears all three');
});
