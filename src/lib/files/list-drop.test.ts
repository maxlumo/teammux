// Files' drop helpers (moved by board #151): literal cases.
import test from 'node:test';
import assert from 'node:assert/strict';
import { blockStrayDrops, dragHasFiles, listHit } from './list-drop.ts';

const drag = (types: string[]) => ({ dataTransfer: { types } }) as unknown as DragEvent;

test('only a drag that carries files counts', () => {
  assert.deepEqual([dragHasFiles(drag(['Files'])), dragHasFiles(drag(['text/plain'])), dragHasFiles({} as DragEvent)], [true, false, false]);
});

test('a stray file drag over the window is blocked until the cleanup; any other drag is not', () => {
  const on = new Map<string, (e: DragEvent) => void>();
  const win = { addEventListener: (t: string, f: (e: DragEvent) => void) => on.set(t, f), removeEventListener: (t: string) => on.delete(t) } as unknown as Window;
  const stop = blockStrayDrops(win);
  let prevented = 0;
  const ev = (types: string[]) => ({ ...drag(types), preventDefault: () => { prevented++; } }) as unknown as DragEvent;
  on.get('dragover')!(ev(['Files'])); on.get('drop')!(ev(['Files'])); on.get('drop')!(ev(['text/plain']));
  assert.equal(prevented, 2);
  stop();
  assert.equal(on.size, 0);
});

test('a drop hits the list only inside its rect, in CSS pixels, and only while it is shown', () => {
  (globalThis as any).window = { devicePixelRatio: 2 };
  const el = (shown: boolean) => ({ checkVisibility: () => shown, getBoundingClientRect: () => ({ left: 10, right: 110, top: 20, bottom: 220 }) }) as unknown as HTMLElement;
  assert.equal(listHit(null, { x: 100, y: 100 }), false);
  assert.equal(listHit(el(true), { x: 100, y: 100 }), true, '(50, 50) in CSS pixels');
  assert.equal(listHit(el(true), { x: 300, y: 100 }), false, '(150, 50) is right of it');
  assert.equal(listHit(el(false), { x: 100, y: 100 }), false, 'a hidden twin never claims a drop');
});
