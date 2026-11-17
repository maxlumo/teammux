// The Board's card helpers (moved unchanged from Board.svelte by board #148): literal cases.
import test from 'node:test';
import assert from 'node:assert/strict';
(globalThis as any).$state = (v: unknown) => v;
(globalThis as any).localStorage = { getItem: () => null, setItem: () => {} };
(globalThis as any).document = { documentElement: { lang: 'en' } };
const { ago, cardInfo, cardText, withImages } = await import('./board-card.ts');

const issue = (over: Record<string, unknown>) => ({ id: 1, title: 'T', body: '', status: 'todo', assignee: '', editable: true, created_at: 0, updated_at: 0, notes: [], ...over }) as any;

test('text without an image is returned byte for byte; an image-only card body is the word for one', () => {
  assert.deepEqual(withImages('plain  text '), { text: 'plain  text ', images: [] });
  assert.equal(cardText(issue({ body: 'plain' })).body, 'plain');
  assert.equal(cardText(issue({ body: '![](/w/.tmm/uploads/a.webp)' })).body, '[Image]');
});

test('the hover card says when, only what the card lacks; no time, no card', () => {
  assert.equal(cardInfo(issue({ created_at: 0 })), null);
  assert.deepEqual(cardInfo(issue({ created_at: 100, updated_at: 100 }))?.lines.map((l) => l.label), ['created']);
  assert.deepEqual(cardInfo(issue({ created_at: 100, updated_at: 200 }))?.lines.map((l) => l.label), ['created', 'updated']);
});

test('an age is minutes, hours, then days', () => {
  const now = Date.now() / 1000;
  assert.deepEqual([ago(now - 30), ago(now - 600), ago(now - 7200), ago(now - 3 * 86400)], ['1m', '10m', '2h', '3d']);
});
