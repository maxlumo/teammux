import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';
import { join } from 'node:path';

// Board #125 (leader note 4, condition 2): the ONE way a row with no menu gets one is
// `use:infoPress` (ui/info-press.ts), which opens the one ContextMenu HoverCard mounts; a row with
// a menu passes `touchInfo(get)` as that menu's info head. The inventory of note 3 is pinned here,
// so the next row reaches for the helper. Read the issue before changing a row's entry.
const root = new URL('../', import.meta.url);
const src = (rel: string) => readFile(new URL(rel, root), 'utf8');
// ALL of src/, every file, App.svelte and tests included (validator's F2 at 337d0a5f: the walk
// began at src/lib and never read App.svelte).
const srcRoot = new URL('../../', import.meta.url).pathname;
async function allFiles(dir = srcRoot): Promise<string[]> {
  const out: string[] = [];
  for (const e of await readdir(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...await allFiles(p));
    else out.push(p);
  }
  return out;
}
/** The pressed card's door. Its name appears nowhere else, so a WORD scan catches any spelling of a
 * call (`x.door (…)`, `const { door } = x`, a `.ts` file), not one call shape (F2: the pin matched
 * `hoverCard.press(` and missed `hoverCard.press (`). Assembled, so this file does not hold it. */
const DOOR = ['openCard', 'Alone'].join('');
const DOOR_ALLOWED = new Set(['lib/ui/hover.svelte.ts', 'lib/ui/info-press.ts']);
function doorUses(files: Record<string, string>): string[] {
  const word = new RegExp(`\\b${DOOR}\\b`, 'u');
  return Object.entries(files).filter(([rel, s]) => !DOOR_ALLOWED.has(rel) && word.test(s)).map(([rel]) => rel);
}
const CARD_ONLY = /<ContextMenu\b[^>]*\bitems=\{\s*\[\s*\]\s*\}/u;
async function readAll(): Promise<Record<string, string>> {
  const files: Record<string, string> = {};
  for (const f of await allFiles()) files[f.slice(srcRoot.length)] = await readFile(f, 'utf8');
  return files;
}

test('the pressed card has ONE door, called only by infoPress; one card-only menu; one touchInfo (#125)', async () => {
  const files = await readAll();
  assert.ok('App.svelte' in files && 'lib/ui/hover.svelte.ts' in files, 'the scan reaches App.svelte and lib/');
  assert.match(files['lib/ui/hover.svelte.ts']!, new RegExp(`^  ${DOOR}\\(at: \\{ x: number; y: number \\}, info: HoverInfo, source: HTMLElement \\| null = null\\)`, 'mu'), 'its definition');
  assert.match(files['lib/ui/info-press.ts']!, new RegExp(`hoverCard\\.${DOOR}\\(at, info, node\\)`, 'u'), 'its one caller');
  assert.deepEqual(doorUses(files), [], 'only infoPress opens the card alone');
  assert.match(files['lib/ui/hover.svelte.ts']!, /reset\(\) \{ this\.hide\(\); pressed = null; retireHolds\(\); \}/u, 'a server switch also retires every pending hold (S1)');
  for (const [rel, s] of Object.entries(files)) {
    if (!rel.endsWith('.svelte') || rel.endsWith('.test.svelte')) continue;
    if (rel !== 'lib/ui/HoverCard.svelte') assert.doesNotMatch(s, CARD_ONLY, `${rel}: a card-only menu is HoverCard's, through infoPress`);
    if (rel !== 'lib/ui/info-press.ts') assert.doesNotMatch(s, /const touchInfo\s*=/u, `${rel}: touchInfo is ui/info-press.ts's`);
  }
  for (const [rel, s] of Object.entries(files)) if (rel.endsWith('.ts') && !/\.test\.ts$/u.test(rel) && rel !== 'lib/ui/info-press.ts') assert.doesNotMatch(s, /const touchInfo\s*=/u, rel);
  assert.match(files['lib/ui/HoverCard.svelte']!, /<ContextMenu at=\{hoverCard\.pressed\?\.at \?\? null\} items=\{\[\]\} who=\{hoverCard\.pressed\?\.info\.title \?\? ''\} info=\{hoverCard\.pressed\?\.info \?\? null\}/u);
});

test('the door pin fails closed on every spelling the validator found, in any file kind (#125 F2 controls)', () => {
  const call = (s: string) => s.replace('DOOR', DOOR);
  const controls: [string, string][] = [
    ['lib/ui/Rogue.svelte', call('<div use:longpress={{ onlongpress: (at) => hoverCard.DOOR (at, info) }}></div>')],
    ['App.svelte', call('hoverCard.DOOR(at, { title: "x" });')],
    ['lib/hub/rogue.ts', call('const { DOOR: open } = hoverCard; open(at, info);')],
    ['lib/hub/rogue2.ts', call('hoverCard\n  .DOOR\n  (at, info);')],
  ];
  for (const [rel, text] of controls) assert.deepEqual(doorUses({ [rel]: text }), [rel], rel);
  assert.deepEqual(doorUses({ 'lib/ui/info-press.ts': call('hoverCard.DOOR(at, info)'), 'lib/x.ts': call('hoverCard.DOORS()') }), [], 'its helper, and a longer word');
});

// The rows with no menu of their own: the same getter for the hover and the press (note 3, rows
// 1, 2, 4, 8, 9, 11, 15, 16, 17).
const MENULESS: [string, string][] = [
  // Round 2 (reviewer R1): the App's server chooser, which the ticket body names beside ServerList.
  ['../App.svelte', 'serverCardInfo'],
  ['terminal/Terminal.svelte', '() => windowInfo(w)'],
  ['app/ServerList.svelte', '() => detail(s)'],
  ['sessions/Sessions.svelte', '() => paneInfo(p)'],
  ['hub/Board.svelte', '() => cardInfo(i)'],
  ['hub/Drawer.svelte', '() => pillInfo(a)'],
  ['files/GitPanel.svelte', "() => ({ title: f.file, lines: [{ label: t('status'), value: gitStatusMeaning(f.status, t) }] })"],
  ['files/Files.svelte', '() => ({ title: rf.name, text: rf.path })'],
  ['app/Preferences.svelte', '() => ({ title: item.label(), text: TAB_HINTS[item.id] ? t(TAB_HINTS[item.id]!) : undefined })'],
  ['app/Preferences.svelte', '() => addressInfo(address, pending, active)'],
  ['hub/AgentsPage.svelte', '() => ({ title: t(c.label), text: t(c.hint) })'],
];
test('every menuless row of the inventory presses the same card it hovers (#125)', async () => {
  for (const [rel, getter] of MENULESS) {
    const s = await src(rel);
    assert.ok(s.includes(`use:hoverInfo={${getter}}`) && s.includes(`use:infoPress={${getter}}`), `${rel}: ${getter}`);
  }
});

// The rows with a menu: the menu a finger opens carries the card (rows 3, 5, 6, 10, 12).
test('every menu row of the inventory heads a finger\u2019s menu with its card (#125)', async () => {
  const pins: [string, RegExp][] = [
    ['sessions/Sessions.svelte', /ctxInfo = touchInfo\(\(\) => sessionInfo\(s\)\);[\s\S]*<ContextMenu at=\{ctxAt\} items=\{ctxItems\} who=\{ctxWho\} info=\{ctxInfo\}/u],
    ['projects/Projects.svelte', /ctxInfo = touchInfo\(\(\) => projectInfo\(row\)\);[\s\S]*<ContextMenu at=\{ctxAt\} items=\{ctxItems\} who=\{ctxWho\} info=\{ctxInfo\}/u],
    ['hub/Sidebar.svelte', /const info = touchInfo\(\(\) => rowInfo\(e\)\); if \(entries\) onmenuEntry\(e, at, info\); else onmenu\(e\.item, at, info\);/u],
    ['hub/Hub.svelte', /onmenu=\{\(row, at, info\) => openCtx\(at, row\.project\.name, projectItems\(row\), info\)\}/u],
    ['files/Files.svelte', /info: kind === 'entry' && entry \? touchInfo\(\(\) => entryInfo\(entry\)\) : null[\s\S]*<ContextMenu at=\{fileMenu\?\.at\} items=\{menuActions\} info=\{fileMenu\?\.info \?\? null\}/u],
    ['hub/Roster.svelte', /oncontext\(at, a\.name, touchInfo\(\(\) => cardInfo\(a\)\)\)/u],
  ];
  for (const [rel, re] of pins) assert.match(await src(rel), re, rel);
});
