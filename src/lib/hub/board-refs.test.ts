import test from 'node:test';
import assert from 'node:assert/strict';
import { boardRefs } from './board-refs.ts';

// Board #269: the read asks after each page's `next` and stops at the end, or at a `next` that does not move.
test('boardRefs reads every page, and a next that does not move past the cursor ends the read', async () => {
  const asked: unknown[] = [];
  const pages: Record<number, { issues: { id: number; ref: string; status: string }[]; next?: number }> = {
    0: { issues: [{ id: 1, ref: 'one', status: 'done' }], next: 1 },
    1: { issues: [{ id: 4, ref: 'four', status: 'todo' }], next: 4 },
    4: { issues: [], next: 4 },
  };
  const list = await boardRefs(async (session, opts) => { asked.push([session, opts]); return pages[opts.after ?? 0]!; }, 'p');
  assert.deepEqual(list, [{ id: 1, ref: 'one', open: false }, { id: 4, ref: 'four', open: true }]);
  assert.deepEqual(asked, [['p', { view: 'refs' }], ['p', { view: 'refs', after: 1 }], ['p', { view: 'refs', after: 4 }]]);
});
