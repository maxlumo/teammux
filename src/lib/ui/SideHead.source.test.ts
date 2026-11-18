// Board #164 (owner, 2026-11-18, a frame of Chat scrolled: rows under the bare sidebar toggle): the
// head row the shell's toggle joins STAYS at the top of every desktop sidebar while the list
// scrolls. It is sticky, and a sticky box holds only inside its parent, so the head must be the
// scroller's DIRECT child: one ui/SideHead in Chat, Terminal and Board. These pins fail when a
// sidebar's head is put back inside something that scrolls away (Terminal's used to sit in
// Projects' section, which ends before the list does), or when the rule stops sticking.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';

const read = (path: string) => readFile(new URL(path, import.meta.url), 'utf8');
/** What follows the scroller's opening tag (it ends its line) up to its first child ELEMENT,
 * comments and the wash marker (a `.slide-pill` span, absolutely placed) aside. */
function firstChild(source: string, opening: RegExp): string {
  const at = source.search(opening);
  assert.ok(at >= 0, `scroller ${opening}`);
  const rest = source.slice(at).replace(/^[\s\S]*?>\n/u, '').replace(/<!--[\s\S]*?-->/gu, '').replace(/<span class="slide-pill soft" aria-hidden="true"><\/span>/u, '');
  return rest.trimStart().slice(0, 120);
}

test('every desktop sidebar\'s head is the one SideHead, its scroller\'s first child (#164)', async () => {
  assert.match(firstChild(await read('../hub/Sidebar.svelte'), /<div class="side-scroll subtle-scroll" use:scrollFade/u), /^<SideHead /u, 'Chat');
  assert.match(firstChild(await read('../hub/Board.svelte'), /<div class="side-scroll subtle-scroll" use:scrollFade/u), /^<SideHead /u, 'Board');
  assert.match(firstChild(await read('../sessions/Sessions.svelte'), /<div class="content subtle-scroll" use:scrollFade>/u), /^\{#if !chips[^}]*\}<SideHead /u, 'Terminal');
  const projects = await read('../projects/Projects.svelte');
  assert.doesNotMatch(projects, /side-toggle-row|<SideHead/u, 'no head inside Projects\' section, which scrolls away');
  // #165: the head wears the room only while the toggle stands on it (Terminal's open search puts
  // another row on top); old: always.
  assert.match(await read('./SideHead.svelte'), /<div class="side-h side-head" class:side-toggle-row=\{joined\}>/u);
  const sessions = await read('../sessions/Sessions.svelte');
  assert.match(sessions, /<SideHead [^\n]*joined=\{!searchOpen\} \/>/u, 'Terminal: the head joins while search is closed');
  assert.match(sessions, /\{#if chips \|\| searchOpen\}[\s\S]{0,400}?<div class="top-row" class:side-toggle-row=\{!chips\}>/u, 'and the search row while it is open (sidebar only)');
});

// Round 1 (reviewer seam a): by a SCAN of src, not by naming files, so a fourth sidebar that nests
// SideHead anywhere but as its scroller's first child fails here.
test('every SideHead in src is the first, direct child of a scroller (#164 round 1)', async () => {
  const root = new URL('../../', import.meta.url);
  const files = (await readdir(root, { recursive: true })).filter((f) => String(f).endsWith('.svelte') && !String(f).endsWith('SideHead.svelte'));
  let uses = 0;
  for (const file of files) {
    const source = await readFile(new URL(String(file), root), 'utf8');
    for (const m of source.matchAll(/<SideHead\b/gu)) {
      uses++;
      const before = source.slice(0, m.index);
      const opening = before.lastIndexOf('<div class="');
      const scroller = before.slice(opening).match(/^<div class="[^"]*\bsubtle-scroll\b[^"]*" use:scrollFade/u);
      assert.ok(scroller, `${file}: SideHead's nearest enclosing opening tag is a scroller (subtle-scroll, use:scrollFade)`);
      assert.match(firstChild(source.slice(opening), /^/u), /^(?:\{#if [^}]*\})?<SideHead /u, `${file}: SideHead is that scroller's first child`);
    }
  }
  assert.equal(uses, 3, 'Chat, Terminal and Board: a new use is pinned by this scan, and this count says it was seen');
});

// Round 1 (reviewer P2-A): the empty state's 44px create row is gone, so the + takes a touch on 44px.
test('under a coarse pointer the head\'s + takes a touch on the touch floor, by one overlay (#164 round 1)', async () => {
  const head = await read('./SideHead.svelte');
  assert.match(head, /\.head-add \{ position: relative; width: 24px; height: 24px;/u);
  assert.match(head, /@media \(any-pointer: coarse\) \{[\s\S]{0,300}?\.head-add \{ z-index: 1; \}\s*\.head-add::before \{ content: ''; position: absolute; inset: calc\(\(24px - var\(--control-height\)\) \/ 2\); \}/u);
  assert.match(await read('../../app.css'), /@media \(any-pointer: coarse\) \{\s*:root \{\s*--control-height: 44px;/u, 'which is 44 under a finger');
});

test('the head row sticks at the scroller\'s top edge on its surface, above the rows, and a reveal lands below it (#164)', async () => {
  const css = await read('../../app.css');
  // #165: the search row's 8px inset above it, the one its negative margin absorbs (the same token).
  assert.match(await read('../sessions/Sessions.svelte'), /:global\(\.with-rail\) \.sessions\.sidebar-mode\.searching \{ padding-top: var\(--side-toggle-x\); \}/u);
  const sticky = 'position: sticky; top: calc(-1 * var(--side-toggle-x)); z-index: 1; background: var(--bg2);';
  const wide = css.match(/\.with-rail:not\(\.side-collapsed\) \.side-toggle-row \{([^}]*)\}/u)?.[1] ?? '';
  const sheet = css.match(/@media \(max-width: 760px\) \{[\s\S]*?\.with-rail \.side-toggle-row \{([^}]*)\}/u)?.[1] ?? '';
  // top: 0 left it 8px low (a sticky inset counts from inside the scroller's 8px padding, measured).
  assert.ok(wide.includes(sticky), 'wide: sticky at the edge its negative margin already rests on');
  assert.ok(sheet.includes(sticky), 'below 760, the sheet: the same');
  assert.match(css, /\.with-rail :has\(> \.side-toggle-row\) \{ scroll-padding-top: calc\(var\(--page-head-h\) \+ var\(--side-toggle-x\)\); \}/u,
    'keyboard focus or a reveal brings a row below the head, never under it (ruling 1 A)');
  // Stacking (ruling 1 D): above the rows (z auto) and the gliding wash (0); below the resize handle.
  assert.match(css, /\.slide-pill \{[^}]*z-index: 0;/u);
  assert.match(await read('./SideHandle.svelte'), /z-index: 5;/u);
});
