import test from 'node:test';
import assert from 'node:assert/strict';
import { JSDOM } from 'jsdom';
import { closeTopPopover, openPopover } from './popover-back.ts';

// Board #157: the phone's Back closes the popover a person sees on top, and nothing else.
function fixture() {
  const dom = new JSDOM('<main><div id="a"></div><div id="b"></div></main>');
  const { document } = dom.window;
  Object.assign(globalThis, { getComputedStyle: dom.window.getComputedStyle.bind(dom.window) });
  return { dom, document, el: (id: string) => document.getElementById(id) as HTMLElement };
}

test('Back closes the most recently opened popover, once, and then reports nothing open', () => {
  const { dom, document, el } = fixture();
  const closed: string[] = [];
  try {
    const offA = openPopover(el('a'), () => { closed.push('a'); offA(); });
    const offB = openPopover(el('b'), () => { closed.push('b'); offB(); });
    assert.equal(closeTopPopover(document), true);
    assert.deepEqual(closed, ['b']);
    assert.equal(closeTopPopover(document), true);
    assert.deepEqual(closed, ['b', 'a']);
    assert.equal(closeTopPopover(document), false, 'nothing open: the page chains answer');
  } finally { dom.window.close(); }
});

test('a Dialog opened above a popover answers first; a popover inside the Dialog closes first', () => {
  const { dom, document, el } = fixture();
  const closed: string[] = [];
  try {
    const off = openPopover(el('a'), () => { closed.push('a'); off(); });
    const dialog = document.createElement('div');
    dialog.setAttribute('aria-modal', 'true');
    document.body.append(dialog);
    assert.equal(closeTopPopover(document), false, 'the popover is under the dialog');
    assert.equal(closed.length, 0);
    const inner = document.createElement('div');
    dialog.append(inner);
    const offInner = openPopover(inner, () => { closed.push('inner'); offInner(); });
    assert.equal(closeTopPopover(document), true);
    assert.deepEqual(closed, ['inner'], 'a Select inside the dialog is above it');
  } finally { dom.window.close(); }
});

test('an entry whose element is no longer rendered is skipped and dropped, never closed', () => {
  const { dom, document, el } = fixture();
  const closed: string[] = [];
  try {
    const offA = openPopover(el('a'), () => { closed.push('a'); offA(); });
    const b = el('b');
    openPopover(b, () => closed.push('b'));
    b.remove();
    assert.equal(closeTopPopover(document), true);
    assert.deepEqual(closed, ['a'], 'the removed one was skipped');
    document.body.append(b);
    assert.equal(closeTopPopover(document), false, 'and dropped: it never comes back');
    assert.deepEqual(closed, ['a']);
  } finally { dom.window.close(); }
});

test('a disposer removes only its own registration', () => {
  const { dom, document, el } = fixture();
  const closed: string[] = [];
  try {
    const close = () => closed.push('a');
    const first = openPopover(el('a'), close);
    const second = openPopover(el('a'), close);
    first();
    first();
    assert.equal(closeTopPopover(document), true, 'the second registration survives the first one\'s disposer');
    second();
    assert.equal(closeTopPopover(document), false);
  } finally { dom.window.close(); }
});
