// Board #169 (owner 2026-11-18 12:28: "chat 聊天里的一些路径，或者链接之类的，要我点击可以直接 copy，方便我使用"),
// leader ruling 1 (note 3): what one click copies, which element is a door, and where the ONE floating
// copy control goes beside a door. Expected values are literals from the ruling's rules.
import test from 'node:test';
import assert from 'node:assert/strict';
import { JSDOM } from 'jsdom';
import { codeOf, coarseDoorTap, doorCopyPlace, doorCopyText, doorOf } from './token-copy.ts';

test('a door copies as written: a path with its :line and ~, a link s address (#169 rule 3)', () => {
  assert.equal(doorCopyText('src/lib/x.ts:12'), 'src/lib/x.ts:12', 'the :line stays');
  assert.equal(doorCopyText('~/notes.md'), '~/notes.md', 'the ~ stays');
  assert.equal(doorCopyText('/work/docs/a.md'), '/work/docs/a.md');
  assert.equal(doorCopyText('lab/out/x/'), 'lab/out/x/');
  assert.equal(doorCopyText('docs/%E4%B8%AD%E6%96%87.md'), 'docs/中文.md', 'the href is decoded back to what was written');
  assert.equal(doorCopyText('docs/100%25.md'), 'docs/100%.md', 'a % in a file name (encodeHref path kind writes %25) is that %');
  assert.equal(doorCopyText('docs/100%.md'), 'docs/100%.md', 'a malformed escape is copied as it stands');
  assert.equal(doorCopyText('https://example.com/docs?q=a%20b'), 'https://example.com/docs?q=a%20b', 'a link s address is copied exactly as its href');
  assert.equal(doorCopyText('mailto:me@example.com'), 'mailto:me@example.com');
  assert.equal(doorCopyText('#'), null, 'an issue reference is not a copy target');
  assert.equal(doorCopyText(''), null);
});

const dom = (html: string) => new JSDOM(`<div class="feed">${html}</div>`).window.document;

test('a door is a path or a web link in a bubble; an issue reference, a mention and a code span are not (#169)', () => {
  const d = dom(`<div class="bubble"><div class="m-body">
    <a id="p" href="docs/a.md"><code id="pc">docs/a.md</code></a> <a id="w" href="https://example.com">x</a>
    <a id="i" class="issue-ref" href="#" data-issue="1">#1</a> <span id="m" class="mention">@kiro</span> <code id="c">pnpm</code></div></div>
    <a id="out" href="docs/b.md">outside a bubble</a>`);
  const id = (s: string) => d.getElementById(s);
  assert.equal(doorOf(id('p')), id('p'));
  assert.equal(doorOf(id('pc')), id('p'), 'the code inside a path link is the link');
  assert.equal(doorOf(id('w')), id('w'));
  for (const s of ['i', 'm', 'c', 'out']) assert.equal(doorOf(id(s)), null, s);
});

test('a code span copies its text; inside a link or a fenced block it is not a code span to copy (#169 rule 1)', () => {
  const d = dom(`<div class="bubble"><div class="m-body"><p><code id="c">pnpm run check</code> <a href="docs/a.md"><code id="pc">docs/a.md</code></a></p>
    <pre><code id="f">fenced</code></pre></div></div><code id="out">outside</code>`);
  const id = (s: string) => d.getElementById(s);
  assert.equal(codeOf(id('c'))?.textContent, 'pnpm run check');
  assert.equal(codeOf(id('pc')), null, 'a door opens');
  assert.equal(codeOf(id('f')), null, 'a fenced block is not in this ruling');
  assert.equal(codeOf(id('out')), null, 'not in a bubble');
});

test('a coarse tap on a door OPENS it until the owner answers (#169 ruling 1: T1 behind one decision point)', () => {
  assert.equal(coarseDoorTap(), 'open');
});

// Geometry: the bubble's own Copy control is 28 x 28 under a fine pointer.
const S = { w: 28, h: 28 };
const feed = { left: 0, top: 0, right: 800, bottom: 600 };
const overlaps = (a: { left: number; right: number; top: number; bottom: number }, p: { x: number; y: number }) =>
  p.x < a.right && p.x + S.w > a.left && p.y < a.bottom && p.y + S.h > a.top;

test('the copy control sits beside the door s last line, touching it, centred on it, never over it (#169 ruling 1)', () => {
  const door = { left: 100, right: 180, top: 200, bottom: 216 };
  const p = doorCopyPlace([door], S, feed)!;
  assert.deepEqual(p, { x: 180, y: 194 }, 'its left edge on the door s right edge (no gap to cross), centred on the 16 px line');
  assert.ok(!overlaps(door, p));
  // A door that wraps: two lines; the control follows the end, on the second line.
  const wrapped = [{ left: 500, right: 780, top: 200, bottom: 216 }, { left: 20, right: 90, top: 220, bottom: 236 }];
  const q = doorCopyPlace(wrapped, S, feed)!;
  assert.deepEqual(q, { x: 90, y: 214 });
  for (const r of wrapped) assert.ok(!overlaps(r, q), 'over neither line');
});

test('at the right edge the control goes under the door s last line; when no place clears the door, there is none (#169)', () => {
  const end = { left: 700, right: 790, top: 200, bottom: 216 };
  const p = doorCopyPlace([end], S, feed)!;
  assert.ok(p.y >= end.bottom, `below the line: ${JSON.stringify(p)}`);
  assert.ok(!overlaps(end, p));
  // A door filling the bottom-right corner of a tiny feed: nothing fits beside or under it.
  assert.equal(doorCopyPlace([{ left: 0, right: 40, top: 0, bottom: 40 }], S, { left: 0, top: 0, right: 40, bottom: 40 }), null);
});
