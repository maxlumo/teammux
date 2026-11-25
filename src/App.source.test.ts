// Source-contract tests for App.svelte (see docs/conventions/testing.md):
// component wiring that node can't execute is pinned by matching the source.
// If one of these fails after an intentional change, update the assertion —
// the point is that the change must be INTENTIONAL.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const source = await readFile(new URL('./App.svelte', import.meta.url), 'utf8');
/** The ONE reload in App (#175): a link typed into the app's own tab changes only the #, so it reloads into the
 * boot's one application path. The whole line, condition included, so an edited listener stops matching and every
 * pin that admits it goes red (reviewer note 11, ruling 3). */
const TYPED_LINK_RELOAD = "const reloadOnLink = (e) => { if (parseConnectionLink(location.href).kind !== 'none') { e.stopImmediatePropagation(); location.reload(); } };";
/** App's source without that one line: what the no-reload pins read. */
const withoutTypedLinkReload = source.replace(TYPED_LINK_RELOAD, '');
// The bound tree's navigation and back chains live in its view (#335 ③a).
const viewSource = await readFile(new URL('./lib/app/server-view.svelte.ts', import.meta.url), 'utf8');
// The member set and the switch module, whose boundaries the orphan rules pin (③b).
const membersSource = await readFile(new URL('./lib/app/server-members.svelte.ts', import.meta.url), 'utf8');
const switchSource = await readFile(new URL('./lib/app/server-switch.ts', import.meta.url), 'utf8');

test('sharing a connection reports only a current successful copy; failure uses Preferences (#167)', () => {
  // Preferences.mount executes the existing error/retry channel. This source
  // contract pins App's producer without claiming a full App client mount.
  const share = source.match(/async function shareConnectionLink\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(source, /import \{ createFeedbackLifetime \} from '\.\/lib\/ui\/feedback-lifetime\.ts';/u);
  assert.match(source, /const linkFeedback = createFeedbackLifetime\(value => \{ linkCopied = value\?\.kind === 'success'; \}\);/u);
  assert.match(share, /const attempt = linkFeedback\.begin\(\);/u);
  assert.match(share, /const context = linkContext;/u);
  assert.match(share, /linkFeedback\.current\(attempt\) && context === linkContext/u);
  // The tuple is the focused saved connection's, from the registry (#400 review
  // P2-E): never the mirror keys, which are a projection that may be cleared.
  assert.doesNotMatch(share, /localStorage\.getItem\('tmux_(?:address|token|socket)'\)/u, 'the credentials never come from the mirror keys');
  assert.match(share, /const conn = currentConnection\(localStorage\);/u, 'the whole tuple is taken from the registry');
  assert.match(share, /const now = currentConnection\(localStorage\);[\s\S]*?currentServerId\(localStorage\) === id && now\?\.address === addr && now\.token === token && now\.socket === socket/u,
    'and the same identity and tuple are rechecked after the clipboard completes');
  assert.match(share, /const copied = await copyText\(link\);\s*if \(!current\(\)\) return;\s*if \(!copied\) throw new Error\(t\('copyFailed'\)\);/u);
  assert.match(share, /linkFeedback\.update\(attempt, \{ kind: 'success', message: t\('linkCopied'\) \}\);/u);
  assert.doesNotMatch(share, /setTimeout|linkCopied = true|console\./u);
  assert.match(source, /onShare=\{shareConnectionLink\}/u, 'the existing command error channel receives rejection');
  // The link is the connection itself (#401): the one builder, no front end in it.
  assert.match(share, /const link = buildConnectionLink\(conn\);\s*if \(!link\) throw new Error\(t\('linkNotBuildable'\)\);/u, 'an endpoint that cannot carry the credentials is an error, not a copy');
  assert.doesNotMatch(share, /location\.|URLSearchParams|addr=|params\.set/u, 'no front-end origin and no second spelling of the link');
});

test('the boot reads a deep link through the one parser, and strips it from the address bar (#401)', () => {
  const take = source.match(/function takeConnectLink\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(take, /const parsed = parseConnectionLink\(location\.href\);\s*if \(parsed\.kind === 'none'\) return null;[\s\S]*?history\.replaceState\(null, '', location\.pathname \+ routeOfHash\(location\.hash\)\);\s*return parsed\.kind === 'link' \? parsed\.link : null;/u,
    'stripped whatever it names, the credential-bearing hash included; a link that names no server applies nothing');
  assert.doesNotMatch(take, /URLSearchParams|q\.get\(/u, 'no second parser of the link');
});

test('the connection QR code is the shell\u2019s own dialog: Back peels it, and it closes with the page, the connection and the background (#403)', () => {
  assert.match(source, /if \(addServer\) \{ addServer = null; navPush\(\); return; \}(?:\s*\/\/[^\n]*)*\s*if \(detailsId\) \{ detailsId = ''; navPush\(\); return; \}\s*if \(qr\) \{ qr = null; navPush\(\); return; \}/u, 'registered in the popstate chain, after the Add server and the saved server\u2019s details dialogs (#402), a modal like them');
  assert.match(source, /\$effect\(\(\) => \{ void linkContext; qr = null; \}\);/u, 'closed when the copy feedback context changes');
  assert.match(source, /document\.addEventListener\('visibilitychange', hide\);[\s\S]*?document\.removeEventListener\('visibilitychange', hide\);/u, 'and when the app goes to the background');
  assert.match(source, /qr = qrMatrix\(link\);/u, 'what is held is the code\u2019s modules');
  assert.match(source, /<QrDialog matrix=\{qr\} compact=\{narrowVp\} oncancel=\{\(\) => \(qr = null\)\} \/>/u, 'and Hide drops them');
});

test('the shell\u2019s own dialogs are peeled BEFORE the bottom-of-stack floor, so a Back that arrives with state null (a fresh login page: [initial, seed]) still closes the scan and releases its camera (#403)', () => {
  const handler = source.match(/const handler = \(e\) => \{[\s\S]*?if \(storageHeld/u)?.[0] ?? '';
  const scan = handler.indexOf('if (scanOp)');
  const floor = handler.indexOf('if (!e.state?.app)');
  assert.ok(scan > 0 && floor > scan, 'the scan is asked before the floor');
  for (const layer of ['if (addServer)', 'if (detailsId)', 'if (qr)']) assert.ok(handler.indexOf(layer) > 0 && handler.indexOf(layer) < floor, `${layer} is asked before the floor`);
  assert.match(handler, /if \(!e\.state\?\.app\) \{\s*\/\/ Reached bottom of our stack, re-push to prevent exit\s*navPush\(\);\s*return;\s*\}/u, 'and the floor is still there for a pop with no layer open');
});

test('a scan is one operation, registered synchronously at the tap and ended by Back, the background, Cancel, a second tap, its consumer form or the shell; a picker it opened is not an ending; the dialog is keyed by it (#403)', () => {
  assert.match(source, /const scans = new ScanHost\(\(op\) => \{ scanOp = op; \}\);\s*const scanQr = \(signal\) => scans\.begin\(signal\)\.result;\s*onDestroy\(\(\) => scans\.end\(\)\);/u, 'begun in the tap itself (no async, no await before it is registered), with the asking form\u2019s lifetime, and ended with the shell');
  assert.match(source, /if \(scanOp\) \{ scans\.end\(\); navPush\(\); return; \}\s*if \(addServer\)/u, 'Back is first in the popstate chain, above the Add server dialog it can be opened from');
  assert.match(source, /if \(document\.hidden\) \{ if \(!op\.picking\) scans\.end\(\); \}\s*else op\.picking = false;[\s\S]*?document\.addEventListener\('visibilitychange', changed\);[\s\S]*?document\.removeEventListener\('visibilitychange', changed\);/u, 'the background ends it, except while the picker it opened is up; coming back clears that');
  assert.doesNotMatch(source, /endOwner|scans\.begin\('/u, 'the owner is the form\u2019s lifetime, not a page name');
  assert.match(source, /\{#each scanOp \? \[scanOp\] : \[\] as op \(op\)\}\s*<ScanDialog compact=\{narrowVp\} onscanned=\{\(text\) => op\.end\(text\)\} oncancel=\{\(\) => op\.end\(null\)\} onpicking=\{\(on\) => \{ op\.picking = on; \}\} \/>/u, 'a callback can only end the operation it was made for');
  assert.match(source, /onscan=\{scanQr\}/u);
  assert.match(source, /onScan=\{scanQr\}/u);
  // `isAndroid` itself is the Back owner's (board #124); what stays forbidden is a platform branch in the scan.
  assert.doesNotMatch(source, /barcode|startNativeScan|isAndroid[^\n]*scan|scan[^\n]*isAndroid/iu, 'one scan on every platform: the Android webview asks for the camera like a browser (wry bridges the permission)');
  const ending = source.match(/const scanQr = [^\n]*/u)?.[0] ?? '';
  assert.doesNotMatch(ending, /onConnected|connect|submit|recordServer/u, 'a scan hands back text and nothing else');
});

test('App link feedback belongs to its page and connection, and disposes with App (#167)', () => {
  // Polling can replace serverInfo without changing the machine. A primitive
  // descriptor keeps that refresh from invalidating the copy or its timer.
  const context = source.split('\n').find(line => line.includes('const linkContext = ')) ?? '';
  assert.match(context, /const linkContext = \$derived\(JSON\.stringify\(\{ page, connected, activeAddress, serverCurId, machineId: serverInfo\.machineId \}\)\);/u);
  assert.match(source, /\$effect\(\(\) => \{ void linkContext; linkFeedback\.clear\(\); \}\);/u);
  assert.match(source, /onDestroy\(\(\) => linkFeedback\.dispose\(\)\);/u);
});

test('desktop shortcuts yield to inputs and the active modal without changing browser history (#155)', async () => {
  assert.match(source, /import \{ activeModal \} from '\.\/lib\/ui\/modal\.ts';/u);
  assert.match(source, /const onShortcut = \(event\) => \{\s*if \(isShortcutInputTarget\(event\.target\)\) return;\s*if \(activeModal\(document\)\) return;/u);
  const shortcuts = await readFile(new URL('./lib/app/shortcuts.svelte.ts', import.meta.url), 'utf8');
  assert.match(shortcuts, /\[role="combobox"\], \[role="listbox"\]/u, 'select-only comboboxes are inputs too');
});

test('desktop browser context menus are globally suppressed while touch selection stays native', () => {
  assert.match(source, /import \{ installNativeContextMenuGuard \} from '\.\/lib\/ui\/native-context-menu\.ts';/u);
  assert.match(source, /\$effect\(\(\) => installNativeContextMenuGuard\(window\)\);/u,
    'one app-shell capture listener owns the policy for every page');
});

test('the retired unread-notification store stays retired (2026-09-01)', () => {
  // The old agent-notification dots (unread.json inbox + per-window attention
  // marks) were replaced by the project room's auto-post + read cursor and the
  // derived status dots — two unread ledgers never agreed (owner: "原来我用的
  // 感觉不是很好用"). App must not resurrect the store.
  assert.doesNotMatch(source, /agent-notifications\.svelte/u);
  assert.doesNotMatch(source, /syncAgentNotifications|markWindowRead/u);
});

test('Terminal navigation and page layer exist without an active target', () => {
  // The Sessions tab was retired into Terminal (2026-08-18): the list is
  // Terminal's sidebar, so no tab starts the list and terminal is always there.
  assert.doesNotMatch(source, /const t = \['sessions'\]/u);
  assert.match(source, /t\.push\('terminal'\)/u);
  assert.doesNotMatch(source, /switchTab\('sessions'\)/u);
  assert.match(
    source,
    /<button class:active=\{page === 'terminal'[\s\S]*?\{t\('terminal'\)\}[\s\S]*?<\/button>/u,
  );
  assert.match(
    source,
    // ③a-4: per tree — hidden unless it is the focused tree's page, and the
    // element is that tree's view's.
    /<div class="page-layer term-page" class:hidden=\{!shown \|\| page !== 'terminal'\} bind:this=\{v\.termPageEl\}>/u,
  );
  // The empty state keeps the page HEADER (ui-unification: every page's head
  // survives an empty detail pane — Chat, Agents, Settings all do), so the
  // else-branch opens with `.page-head` and the empty block follows it.
  assert.match(source, /\{:else\}[\s\S]{0,400}?<div class="page-head">\s*<h1>\{t\('terminal'\)\}<\/h1>/u);
  assert.match(source, /<div class="terminal-empty">/u);
  // The empty state's "Sessions" button goes through the one opener: a touch
  // layout lifts the drawer, the desktop hands focus to the list that is
  // already on screen. Setting `sessListOpen` alone did nothing on the
  // desktop — no desktop rule reads it (review, 2026-09-03).
  assert.match(source, /<div class="terminal-empty">[\s\S]*?<button class="chip-btn" onclick=\{openSessionsList\}>/u);
  const opener = /function openSessionsList\(\) \{([\s\S]*?)\n  \}/u.exec(source)?.[1] ?? '';
  assert.match(opener, /if \(layout\.phone \|\| narrowVp\) \{ sessListOpen = true; return; \}/u, 'a sheet wherever the list is one: touch, or narrow (#123)');
  assert.match(opener, /termSideEl\?\.querySelector\('\.sessions \.content \[tabindex="0"\], \.sessions \.content button'\)\?\.focus\(\)/u,
    'desktop: focus the list itself, never the SideHandle separator');
  assert.match(source, /<aside class="term-side"[^>]*bind:this=\{v\.termSideEl\}>/u);
});

test('the Terminal page uses the shared sidebar geometry', () => {
  // ui-unification.md §1: wherever a sidebar exists it is THE sidebar — one
  // width variable, one resize affordance. Terminal was the last holdout
  // (a hardcoded 280px column with no handle).
  assert.match(source, /\.page-layer\.term-page \{[^}]*grid-template-columns: minmax\(0, calc\(var\(--sidebar-w\) \* var\(--side-open\)\)\)/u,
    '#200: the same variable, as a REVEAL track');
  const aside = source.match(/<aside class="term-side"[\s\S]*?<\/aside>/u)?.[0] ?? '';
  assert.match(aside, /<SideHandle \/>/u, 'the sidebar carries the shared handle');
  assert.doesNotMatch(source, /grid-template-columns: 280px/u);
});

test('the session list lives inside the Terminal page, sheeted on a phone', () => {
  // One Sessions instance, mounted as the terminal page's sidebar; on a phone
  // it slides over and a pick closes it.
  const mounts = source.match(/<Sessions\b/gu) ?? [];
  assert.equal(mounts.length, 1, 'exactly one Sessions mount');
  // side-sheet is the SHARED drawer dialect (app.css), CLASS-driven: applied
  // exactly when this page's own compact condition holds — touch AND narrow,
  // the old media gate (a media-gated sheet disagreed with the Hub's wider
  // compact and stacked the sidebar into the page; owner, 2026-08-30).
  const aside = source.match(/<aside class="term-side"[\s\S]*?<\/aside>/u)?.[0] ?? '';
  // #123: the sheet is the narrow STRUCTURE, touch or not (a desktop shell below 760).
  assert.match(aside, /class:side-sheet=\{narrowVp\}/u);
  assert.match(aside, /class:sheet=\{layout\.phone\}/u);
  assert.match(aside, /class:open=\{narrowVp && sessListOpen\}/u);
  assert.match(aside, /onPick=\{\(\) => sessListOpen = false\}/u);
  // The terminal's session chip opens that same sheet on a phone.
  // #123: the phone's own opener only; the desktop shell's one toggle opens the sheet there.
  assert.match(source, /onOpenSessions=\{layout\.phone \? \(\) => sessListOpen = true : null\}/u);
  // The phone Back gesture uses this sheet as Terminal's FLOOR (board #58),
  // matching Chat/Board: a bare Terminal lifts it; once open it falls through
  // and stays open, so Back can never close→open cycle. A Chat jump returns
  // to Chat before the ordinary floor lift.
  const jumpAt = source.indexOf("if (page === 'terminal' && view.jumpedFrom && !revealed)");
  const liftAt = source.indexOf("if (page === 'terminal' && layout.phone && narrowVp && !sessListOpen)");
  assert.ok(jumpAt >= 0 && liftAt > jumpAt, 'a Chat return slot outranks the Terminal floor');
  assert.match(source, /if \(page === 'terminal' && layout\.phone && narrowVp && !sessListOpen\) \{\s*sessListOpen = true;\s*navPush\(\);\s*return;\s*\}/u,
    'bare compact Terminal lifts the session drawer and replenishes history');
  assert.ok(!/page === 'terminal' && sessListOpen[^\n]*sessListOpen = false/u.test(source),
    'an open floor never peels closed — no open/close loop');
});

// ── The desktop rail's icon order is the user's (board #6) ──────────────────
// The pure rules (normalize / reorder / drop geometry) are tested in
// lib/app/nav-order.test.ts. What node cannot execute — which element carries
// the gesture, which one must NOT, and that the phone is untouched — is pinned
// here by matching the source.
const rail = source.match(/<nav\n?\s*class="rail"[\s\S]*?<\/nav>/u)?.[0] ?? '';
const tabbar = source.match(/<nav class="tabbar"[^>]*>[\s\S]*?<\/nav>/u)?.[0] ?? '';

test('the rail renders the SAVED order, not a hardcoded sequence', () => {
  assert.ok(rail, 'the desktop rail must still be there');
  assert.match(rail, /\{#each railSlots as slot \(slot\)\}/u, 'the icons come from railSlots');
  assert.match(source, /let railOrder = \$state\(parseRailOrder\(localStorage\.getItem\(RAIL_ORDER_KEY\)\)\)/u,
    'the order is restored from localStorage through the untrusted-read helper');
  assert.match(source, /let railSlots = \$derived\(visibleRailSlots\(/u);

  // Availability filters the RENDERING only: hub/board/agents need the bus, and
  // the stored order keeps them so a toggled-off page returns where it was put.
  assert.match(source, /p === 'hub' \|\| p === 'board' \|\| p === 'agents' \? hubEligible : true/u);
  assert.doesNotMatch(rail, /\{#if hubEligible\}/u, 'the each + availability predicate replaced the per-icon gates');

  // No icon may be hardcoded back into the rail: that is how one of them stops
  // following the user's order without anything failing.
  assert.doesNotMatch(rail, /switchTab\('/u, 'a rail icon activates through railActivate(slot)');
  assert.match(rail, /onclick=\{\(\) => railActivate\(slot\)\}/u);
  assert.match(source, /function railActivate\(slot\)[\s\S]*?slot === 'prefs'\) togglePrefs\(\)[\s\S]*?switchTab\(slot\)/u,
    'the gear is a rail page icon like the others; it just toggles instead of switching');
});

test('every page icon is draggable and the brand is not', () => {
  // Consistency is the rule the rail is judged by: every page icon carries
  // the gesture — a single icon that refuses to move is unexplainable. The
  // brand is the app's mark, not a page; the server switcher (board #55) is
  // the one CONTROL among the buttons — no slot, no drag, only a popover.
  const buttons = rail.match(/<button[\s\S]*?<\/button>/gu) ?? [];
  assert.equal(buttons.length, 3, 'the templated page button and two controls: the notification centre (#322) and the server switcher');
  // The scratch terminal's toggle LEFT the rail in #326 — beside a column of
  // page icons it read as a second Terminal page, which it is not. It lives
  // in the system status bar now (its own contract below).
  assert.doesNotMatch(rail, /scratch/u, 'no scratch control among the rail icons');
  const bellBtn = buttons.find((b) => b.includes('rail-bell')) ?? '';
  assert.doesNotMatch(String(bellBtn), /data-rail-slot|onpointerdown/u, 'the bell is a control too');
  const pageBtn = buttons.find((b) => b.includes('data-rail-slot={slot}')) ?? '';
  assert.ok(pageBtn, 'the drop geometry is read off the page button');
  assert.match(String(pageBtn), /onpointerdown=\{\(e\) => railPointerDown\(e, slot\)\}/u);
  assert.match(String(pageBtn), /class:dragging=\{railDrag\?\.slot === slot\}/u);
  const serverBtn = buttons.find((b) => b.includes('rail-server')) ?? '';
  assert.ok(serverBtn, 'the switcher is the other button');
  assert.doesNotMatch(String(serverBtn), /data-rail-slot|onpointerdown/u,
    'a control: never a drag handle, never a drop anchor');

  // #176: the brand is the accent-painted mask (.brand-mark), a span, so it has no native image drag.
  const brand = rail.match(/<span class="rail-brand brand-mark"[^>]*>/u)?.[0] ?? '';
  assert.ok(brand, 'the brand stays at the top of the rail');
  assert.doesNotMatch(brand, /data-rail-slot|onpointerdown/u, 'the brand is not a drag handle');
  assert.doesNotMatch(rail, /<img class="rail-brand"/u, 'no image whose native drag could fight the gesture');

  // The gap is a member of the order (so a drag can cross it) but never a handle.
  const spacer = rail.match(/<div class="rail-spacer"[^>]*>/u)?.[0] ?? '';
  assert.match(spacer, /data-rail-slot=\{slot\}/u, 'it is a drop anchor');
  assert.doesNotMatch(spacer, /onpointerdown/u, 'it is not a drag handle');
});

test('a plain click still switches pages; a drag never does', () => {
  // The whole risk of putting a gesture on a navigation button: the press that
  // was meant to switch pages must still switch pages.
  // Since #384 the press is the ONE press-drag (ui/press-drag.ts): the
  // threshold, the capture at pointerdown, the guard armed by a committed AND
  // an abandoned drag and cleared by every fresh press are executed in
  // ui/press-drag.test.ts. Here: the rail uses it, re-implements none of it,
  // stays mouse/pen only, and swallows the click that follows a drag.
  assert.match(source, /import \{ createPressDrag \} from '\.\/lib\/ui\/press-drag\.ts';/u);
  const rails = source.match(/const railDrags = createPressDrag\(\{[\s\S]*?\n  \}\);/u)?.[0] ?? '';
  assert.ok(rails, 'the rail\'s drag is the shared one');
  assert.doesNotMatch(rails, /touch: true/u, 'a column of navigation buttons: mouse and pen only');
  assert.doesNotMatch(source, /RAIL_DRAG_THRESHOLD|setPointerCapture|railClickGuard|railPress\b/u, 'no second press mechanism in App');
  assert.match(source, /function railActivate\(slot\) \{\s*if \(railDrags\.consumeClick\(\)\) return;/u,
    'the click that follows a drag is swallowed');
  assert.match(source, /const railCancelDrag = \(\) => railDrags\.cancel\(\);/u);
});

test('a drag shows what moves and where it lands, and can be abandoned', () => {
  assert.match(rail, /class:reordering=\{!!railDrag\}/u);
  assert.match(rail, /style:transform=\{railDrag\?\.slot === slot \? `translateY\(\$\{railDrag\.dy\}px\)` : null\}/u,
    'the carried icon follows the pointer by transform — it must not reflow the rail it is measuring');
  assert.match(rail, /<div\s*class="rail-drop appear"/u, 'the insertion line — it fades in (motion.md), never grows');
  assert.match(rail, /railDropOffset\(railDrag\.rects, railDrag\.idx\)/u);
  const style = source.match(/<style>[\s\S]*<\/style>/u)?.[0] ?? '';
  assert.match(style, /\.rail-drop \{[^}]*position: absolute/u, 'absolute, so opening it cannot reflow the snapshotted rects');
  assert.match(style, /\.rail\.reordering \{[^}]*user-select: none/u);
  assert.match(style, /\.rail\.reordering \.rail-btn:not\(\.dragging\):hover/u,
    'hover is suppressed mid-drag — under the cursor it reads as a second selection');
  // Escape / resize / a lost capture all end the drag: a stranded carried icon
  // with no release is the worst failure this gesture has. The listeners are
  // the shared drag's (`listen`, executed in ui/press-drag.test.ts), live
  // exactly while a drag is.
  assert.match(source, /if \(!railDrag\) return;\s*return railDrags\.listen\(\);/u);
});

test('the order persists, and the DEFAULT order stores nothing', () => {
  assert.match(
    source,
    /function setRailOrder\(next\) \{[\s\S]*?railOrderToStore\(next\)[\s\S]*?localStorage\.setItem\(RAIL_ORDER_KEY, raw\)[\s\S]*?localStorage\.removeItem\(RAIL_ORDER_KEY\)/u,
    'a null from railOrderToStore REMOVES the key rather than writing the shipped order back',
  );
  assert.match(source, /setRailOrder\(railDropAt\(railOrder, railDrag\.slot, railDrag\.rects, railDrag\.idx\)\)/u,
    'the drop commits through the pure path, with the SAME index the insertion line was drawn from');
});

test('the phone keeps the shipped order — the gesture is desktop-only', () => {
  // "桌面版左侧" is the whole scope. The bottom bar is thumb geography, and
  // press-and-drag there is the terminal's scroll.
  assert.ok(tabbar, 'the mobile tab bar must still be there');
  assert.doesNotMatch(tabbar, /railSlots|railOrder|data-rail-slot|onpointerdown/u,
    'the tab bar must not learn the rail order or the gesture');
  assert.match(tabbar, /onclick=\{\(\) => switchTab\('terminal'\)\}/u, 'it stays hardcoded in the shipped order');
  // Keyboard previous/next page follows the RAIL on desktop (one order, not a
  // hidden second one) while a touch layout keeps the shipped sequence.
  assert.match(
    source,
    /const tabs = \$derived\(\(\) => \{[\s\S]*?if \(!layout\.phone\) return railSlots\.filter\(\(s\) => s !== RAIL_GAP && s !== 'prefs'\);/u,
  );
  assert.match(source, /const tabs = \$derived[\s\S]*?if \(hubEligible\) t\.push\('hub'\);[\s\S]*?t\.push\('terminal'\);/u,
    'the touch branch is unchanged');
});

// ── Agents is a Settings category on touch, a rail page on the desktop (#10) ──
test('the phone’s tab bar has no Agents icon, and the swipe does not stop there', () => {
  // Owner, 2026-08-29: "不用单独在底下一行展示了，现在看着有点多底下的标签".
  assert.ok(tabbar, 'the tab bar must still be there');
  assert.doesNotMatch(tabbar, /switchTab\('agents'\)/u, 'no Agents icon');
  assert.doesNotMatch(tabbar, /name="bot"/u);
  assert.match(tabbar, /onclick=\{togglePrefs\}/u, 'the gear is how you reach it now');
  // A swipe that reaches a page with no icon is a page you cannot get back to.
  const touchTabs = source.match(/const t = \[\];[\s\S]*?return t;/u)?.[0] ?? '';
  assert.ok(touchTabs, 'the touch tab sequence must still be there');
  assert.doesNotMatch(touchTabs, /'agents'/u, 'agents is not a swipe stop on touch');
  assert.match(touchTabs, /t\.push\('board'\)[\s\S]*?t\.push\('files'\)[\s\S]*?t\.push\('terminal'\)/u,
    'the owner-set order: chat, board, files, terminal (2026-08-29)');
});

test('the desktop rail keeps Agents as a draggable page icon', () => {
  // The whole point of scoping this to touch: nothing about the rail changes.
  assert.match(source, /agents:\s*\{ icon: 'bots',\s*label: 'agentsTitle' \}/u, 'still a rail item, wearing the crowd glyph the roster\'s All tab wears (owner, 2026-09-23: "tab 栏上的 icon 也用我们新画的吧")');
  assert.match(rail, /\{#each railSlots as slot \(slot\)\}/u, 'still the user’s draggable order');
  assert.match(source, /\{#if v\.hubState\.available && !agentsLivesInSettings\(layout\.phone\)\}\s*<div class="page-layer" class:hidden=\{!shown \|\| page !== 'agents'\}>/u,
    'and still a page layer — but not mounted on touch, where Settings owns the only instance');
});

test('every route into the agent config goes through ONE device-aware entry', () => {
  // Four places had to agree or it becomes unreachable in one of them; they all
  // call openAgentsConfig, which asks nav-state where Agents lives.
  assert.match(
    source,
    /function openAgentsConfig\(name = null, kind = 'agent', runtime = bound\(\), v = view\) \{[\s\S]*?if \(agentsLivesInSettings\(layout\.phone\)\) \{[\s\S]*?prefsOpenReq = \{ tab: kind === 'team' \? 'teams' : 'agents'[\s\S]*?if \(page !== 'prefs'\) togglePrefs\(\);[\s\S]*?\} else \{\s*switchTab\('agents'\);/u,
  );
  // The Hub's "configure agent" item: Settings on a phone, the page on a desktop.
  // #258: a team name's menu asks for its team editor through the same entry.
  assert.match(source, /openAgentConfig=\{\(name, kind\) => openAgentsConfig\(name, kind, runtime, v\)\}/u);
  assert.doesNotMatch(source, /openAgentConfig=\{\(name\) => \{[^}]*switchTab\('agents'\)/u,
    'it must not switch straight to a page that does not exist on touch');
});

test('a saved `agents` page never strands a phone on an unreachable layer', () => {
  assert.match(source, /const nav = restoreNav\(s\.page, layout\.phone\);\s*page = nav\.page;/u,
    'restore asks nav-state, which redirects agents → Settings on touch');
  assert.match(source, /if \(nav\.settingsTab\) prefsOpenReq = \{ tab: nav\.settingsTab, n: \+\+prefsOpenSeq \};/u);
  // The redirect effect is one of the writers, so the sequence must NOT be read
  // back off the state it writes — that effect would depend on itself.
  assert.match(source, /let prefsOpenSeq = 0;/u);
  assert.doesNotMatch(source, /prefsOpenReq\?\.n/u);
  // And ANY other route that sets the page — a deep link, an older build, the
  // bus probe — is corrected by the same rule in the redirect effect.
  assert.match(
    source,
    /if \(page === 'agents' && agentsLivesInSettings\(layout\.phone\)\) \{\s*page = 'prefs';(?:\s*\/\/[^\n]*)*\s*const held = untrack\(\(\) => serverStates\.get\(bound\(\)\)\?\.agents\.held\);\s*prefsOpenReq = \{ tab: held \? sectionOfDraft\(held\) : 'agents', n: \+\+prefsOpenSeq \};/u,
  );
});

test('Settings only offers the category when there is a bus and no Agents page', () => {
  // hubEligible is the desktop-server gate; agentsLivesInSettings is the device.
  // While the migration is blocked the guest stays the bound runtime's and is
  // HELD, not unmounted (③a; orchestrator 08:17, one mechanism): inert, with
  // the reason, its writes refused by the frozen runtime and held by the gate.
  // ③b: the Hub capability is the server IN FRONT's — the member a walk
  // reveals, else the focus (reviewer P1-2 on 99566068).
  assert.match(source, /const frontHub = \$derived\(revealed \? viewOf\(revealed\)\.hubState\.available : hubEligible\);/u);
  assert.match(source, /showAgents=\{frontHub && agentsLivesInSettings\(layout\.phone\)\}/u);
  // ③a: one guest per member, the focused one shown (reviewer P1-C).
  assert.match(source, /guests=\{members\.map\(\(runtime\) => \(\{ runtime, state: serverStates\.get\(runtime\), tag: serverTag\(tagScope, runtime\.id\) \}\)\)\} guestShown=\{front\}\s*guestHeld=\{storageHeld \? t\('migrationBlockedNote'\) : ''\}\s*visible=\{page === 'prefs' && !switching\}/u, 'and whether the page is on screen (③a: a kept, hidden page s guest takes no input)');
  // Since #335 ②b-2 a landing is delivered only to the tree it names, so the
  // jump travels through that one guard rather than straight from the state.
  // ③a (reviewer P1-1(b)): the request names its server; Preferences hands
  // it to that member's guest only.
  assert.match(source, /agentsEditRequest=\{view\.agentsEditReq\}/u, 'the Hub’s jump reaches the embedded editor');
  assert.match(source, /openRequest=\{prefsOpenReq\}/u);
});

test('a jump from the chat returns THERE on back, and deliberate navigation clears it (2026-08-29)', () => {
  // The one-deep return slot: set by the chat's cross-page jumps, cleared by
  // any real tab switch, consumed at the target page's back FLOOR.
  // #491 review P1-A: every direct navigation ends the jump, a reselect of the
  // page on screen and Settings included, so a page chosen directly is saved as itself.
  const switchFn = /function switchTab\(target\) \{([\s\S]*?)\n  \}/u.exec(source)?.[1] ?? '';
  assert.ok(switchFn.indexOf('view.jumpedFrom = null;') >= 0 && switchFn.indexOf('view.jumpedFrom = null;') < switchFn.indexOf('if (target === curName) return;'),
    'switchTab clears the slot BEFORE its same-page return');
  assert.match(source, /else if \(slot === page\) \{ view\.jumpedFrom = null;/u, 'a rail reselect clears it');
  assert.match(source, /view\.jumpedFrom = null; \/\/ opening Settings is a direct choice[^\n]*\n\s*pageBeforePrefs = page; page = 'prefs';/u, 'opening Settings clears it');
  assert.doesNotMatch(source, /if \(page !== 'terminal'\) (\{ )?switchTab\('terminal'\)/u, 'the Terminal shortcuts always pass through switchTab');
  assert.match(source, /if \(from === 'hub'\) view\.jumpedFrom = 'hub';/u, 'opening a pane from the chat remembers');
  // ③a-4: a jump from a tree's Hub is recorded in THAT tree's view.
  assert.match(source, /switchTab\('files'\); v\.jumpedFrom = 'hub';/u, 'the files jump remembers (after the switch cleared)');
  assert.match(source, /switchTab\('board'\); v\.jumpedFrom = 'hub';/u, 'the board jump too');
  for (const p of ['files', 'board', 'terminal']) {
    // ③b-2: not while a walk has another tree in front — its pages answer.
    assert.match(source, new RegExp(`if \\(page === '${p}' && view\\.jumpedFrom && !revealed\\) \\{ switchTab\\(view\\.jumpedFrom\\); return; \\}`, 'u'),
      `${p}'s floor prefers the return slot`);
  }
  // Order matters: the slot fires only at the FLOOR — after the page's own
  // onGoBack chain (and the terminal's session sheet) had their turn.
  const idxGoBack = source.indexOf("if (page === 'board' && fv.boardGoBack && fv.boardGoBack())");
  const idxSlot = source.indexOf("if (page === 'board' && view.jumpedFrom && !revealed)");
  assert.ok(idxGoBack >= 0 && idxGoBack < idxSlot, 'peel first, return second');
});

test('board back on a phone lifts the project drawer, never the terminal (board #47)', () => {
  // The bottom-bar entry's floor is the DRAWER (Board's own chain lifts it);
  // App must not add a terminal fallback below it — a fall-through re-pushes,
  // exactly like Hub. Only the chat's jump (the return slot) leaves the page.
  assert.ok(!/if \(page === 'board'\) \{ page = 'terminal'; return; \}/u.test(source),
    'the board→terminal floor stays retired');
  // Files' floor is the SAME rule (owner, on the issue): its own chain climbs
  // parent directories; App adds no terminal fallback below it either.
  assert.ok(!/if \(page === 'files'\) \{ page = 'terminal'; return; \}/u.test(source),
    'the files→terminal floor stays retired');
  assert.match(source, /<Files [^\n]*jumped=\{!!v\.jumpedFrom\}/u, 'the files page instance gets the return-slot gate');
  // Board is told whether a return slot exists, so its drawer lift can stand
  // aside and let back fall through to the conversation.
  assert.match(source, /<Board [^\n]*jumped=\{!!v\.jumpedFrom\}/u, 'the return slot reaches the drawer-lift gate');
});

test('Terminal confirmations delegate before jump-back or drawer floor without another history listener (#167)', () => {
  // Actual pending/idle behavior is exercised by Sessions/Projects mount
  // tests; this pins App's wiring and preserves its touch-only history owner.
  // ③b-2: the chains of the tree IN FRONT (`fv`), which a walk may move.
  assert.match(source, /const fv = front \? viewOf\(front\) : view;/u);
  const delegate = source.indexOf("if (page === 'terminal' && fv.sessionsGoBack?.())");
  const jump = source.indexOf("if (page === 'terminal' && view.jumpedFrom && !revealed)");
  const floor = source.indexOf("if (page === 'terminal' && layout.phone && narrowVp && !sessListOpen)");
  assert.ok(delegate >= 0 && delegate < jump && delegate < floor);
  assert.match(source, /if \(page === 'terminal' && fv\.sessionsGoBack\?\.\(\)\) \{ navPush\(\); return; \}/u);
  assert.match(source, /onGoBack=\{\(fn\) => v\.sessionsGoBack = fn\}/u, 'registered in its tree s view (③a-4)');
  // Two popstate listeners, both named (#175): the Back router, the one OWNER of history state, and the typed-link
  // reload, which owns none and runs in the capture phase so the router's re-push never lands over a typed link.
  assert.equal([...source.matchAll(/addEventListener\('popstate'/gu)].length, 2, 'the Back router and the typed-link reload (#175), no other');
  assert.match(source, /window\.addEventListener\('popstate', handler\);/u, 'the Back router');
  assert.match(source, /addEventListener\('popstate', reloadOnLink, true\);/u, 'the typed-link reload, capture: before the router (#175)');
  assert.equal(source.split(TYPED_LINK_RELOAD).length, 2, 'the typed-link reload is exactly the pinned line (#175)');
  assert.doesNotMatch(TYPED_LINK_RELOAD, /navPush|history\.|pushState|replaceState/u, 'and it owns no history (#175)');
});

test('the multi-server registry wires migrate → deep-link → boot, in that order (board #55)', () => {
  // Migration must run BEFORE the deep-link consumer: on a pre-registry
  // client a link would otherwise create the registry via upsert, turn
  // migrateServers into a no-op, and silently drop the current user +
  // history. The consumer then upserts the linked server by address.
  assert.match(source, /function prepareStorage\(\) \{\s*try \{\s*migrateServers\(localStorage\);/u, 'boot migrates the single-server keys first');
  assert.match(source, /prepareStorage\(\);\s*takeBootLink\(takeConnectLink\(\)\);/u, 'migrate BEFORE the deep link is applied');
  assert.match(source, /if \(address\) activateConnected\(localStorage, \{ address, token: token \|\| '',/u,
    'a deep-linked server joins the registry AND activates pre-boot');
});

test('the rail server switcher sits above the configure group and only places (board #55)', () => {
  // "右下角agent上边": the entry rides the RAIL_GAP branch — glued to the top
  // of the bottom group, above agents in the shipped order — and is a
  // CONTROL: no data-rail-slot, so it can never become a drag target.
  const gapBranch = source.match(/\{#if slot === RAIL_GAP\}[\s\S]*?\{:else\}/u)?.[0] ?? '';
  assert.match(gapBranch, /class="rail-btn rail-server"/u, 'the switcher lives in the gap branch');
  assert.ok(!/rail-server[^>]*data-rail-slot/u.test(source), 'a control, not a draggable slot');
  assert.match(source, /onclick=\{\(e\) => toggleServerMenu\(e\)\}/u, 'it opens the registry popover');
  assert.match(gapBranch, /class="quarter-turn" class:on=\{serverMenuOpen\}><Icon name="swap-h"/u,
    'the symmetric swap glyph makes a visible quarter turn');
  assert.doesNotMatch(gapBranch, /class="flip"/u, '180° leaves swap-h looking unchanged');
});

test('the in-place server switch keeps its order (board 315, replaces the #55 reload)', async () => {
  // websocket-client.md §#55, order (a) (orchestrator, 2026-10-11 04:04):
  // guards → one intent (the tree hidden) → dial the target as a candidate
  // WITHOUT touching CURRENT → only after auth point CURRENT at it and bring
  // the target's own runtime up. The server left is not stopped, parked or
  // reset on the way: it is ended only once the target is bound, and a
  // failure puts CURRENT back on it.
  const mod = await readFile(new URL('./lib/app/server-switch.ts', import.meta.url), 'utf8');
  // The switch is `switchTo` (its refusals and its window lease, P1-B/P2 on
  // e0dafe3c) around `run` (the steps): the order is read across both.
  const fn = mod.match(/async function switchTo\(target: SwitchTarget, pick\?: string\): Promise<void> \{[\s\S]*?\n  \}\n(?:  \/\*\*[\s\S]*?\*\/\n)?  async function run\(target: SwitchTarget, pick\?: string\): Promise<void> \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(fn, /begin\(\);\s*try \{ await run\(target, pick\); \} finally \{ end\(\); \}/u, 'the whole switch, confirm walk included, holds the window');
  const at = (needle: string) => { const i = fn.indexOf(needle); assert.ok(i >= 0, `switchTo has ${needle}`); return i; };
  const order = [
    'await guard(() => d.confirmLeave())',
    'const intent = ++seq',
    'd.stopReconnect()',
    "set({ intent, from, target, address: order[0]!, phase: 'connecting'",
    // The walk is the shared address round (#495), dialling the candidate.
    'await runRound({',
    'd.connect(address, token, timeoutMs)',
    'activateSwitched(d.storage',
    'd.comeUp(target, entry)',
    'restoreCurrent(d.storage, left)',
  ].map(at);
  assert.deepEqual([...order].sort((a, b) => a - b), order, 'the switch steps run in the documented order');
  assert.doesNotMatch(fn, /suspendDownloads|afterUnmount|resetMemory/u,
    'nothing of the server left is given up before the target is bound (reviewer P2-1 on cc45d7d1)');
  assert.match(fn, /if \(moved && left && !d\.frozen\(\)\) \{\s*try \{ restoreCurrent\(d\.storage, left\); \} catch \{ d\.identityFailed\?\.\(target\); \}\s*\}/u,
    'a target that did not come up hands CURRENT back to the server left, unless the migration froze it');
  assert.doesNotMatch(mod, /parkFrom|pointTo/u, 'the switch moves CURRENT and nothing else');
  assert.ok((fn.match(/intent !== seq/gu) ?? []).length >= 3, 'every await re-checks that this intent still owns the switch');
  // App wires the effects into that one module and calls nothing else.
  assert.match(source, /const serverSwitch = createServerSwitch\(\{/u);
  assert.match(source, /onstate: \(st\) => \{\s*switching = st;/u);
  // Each runtime has its OWN reconnect loop (reviewer P1-A on cc45d7d1), told
  // WHERE by the one reader for THAT runtime's entry — never the mirror, and
  // never whichever server is current by the time it dials.
  assert.match(source, /target: \(\) => targetOf\(localStorage, runtime\.id\),/u);
  assert.match(source, /function reconnect\(\) \{\s*const runtime = bound\(\);\s*return runtime \? reconnectorOf\(runtime\) : noReconnector;\s*\}/u,
    'the shell s reconnect is the bound runtime s loop');
  // ③b-2: every walk goes through the ONE walkLeave(runtime).
  assert.match(source, /confirmLeave: \(\) => walkLeave\(scopeSwap\.bound\(\)\),/u);
  // Every way a handle ends goes through ONE end (app/handle-end.ts; reviewer
  // P1-a on 0b8b9038 and on 48b40082): stopped now, its state RELEASED —
  // unless the handle replacing it ADOPTED that very state (a same-machine
  // merge) — and disposed only after that. The swap awaits it, so it shows
  // nothing until the end is over.
  assert.match(source, /const ends = createHandleEnds\(\{\s*stateOf: \(runtime\) => serverStates\.get\(runtime\),\s*adoptedElsewhere: \(state, runtime\) => \{\s*const next = scopeSwap\.bound\(\);\s*return !!next && next !== runtime && serverStates\.get\(next\)\?\.files === state\.files;\s*\},\s*release: releaseServerState,\s*\}\);/u);
  assert.match(source, /invalidate: async \(gone\) => \{[\s\S]*?await ends\.end\(gone\);\s*\},/u);
  // And NOTHING else in App disposes a runtime or releases a state: the
  // swap, the fleet's drop and the root teardown all hand the handle to that
  // end. Two `.dispose()`: App's link feedback, and the connect form's
  // CANDIDATE (board #335 ②b-4), which is a bare connection no runtime held.
  assert.equal([...source.matchAll(/\.dispose\(\)/gu)].length, 2, 'App s link feedback and the candidate dispose themselves');
  assert.match(source, /function openCandidate\(\) \{[\s\S]*?close\(\) \{[\s\S]*?connection\.dispose\(\);/u, 'the candidate is the second');
  assert.equal([...source.matchAll(/releaseServerState\(/gu)].length, 0, 'only the one end releases a state');
  assert.match(source, /const activations = createActivations\(\);/u, 'the activation generation');
  // The switch's candidate closes and the target's own runtime comes up on
  // the one bring-up road, replacing the server left only once bound.
  assert.match(source, /comeUp: \(\) => \{\s*switchCandidate\?\.close\(\);[\s\S]*?activate\(\{ replace: true, elsewhere: 'fail', up: \(\) => \{ bringUp\(\); resubscribeAll\(\); \} \}\);\s*return run\.done;/u);
  assert.doesNotMatch(withoutTypedLinkReload, /location\.reload\(/u, 'no reload remains on any switch or connect path');
  // #175: the one reload is the typed-link line, reached from popstate alone: defined, added, removed, never called.
  assert.equal(source.split(TYPED_LINK_RELOAD).length, 2, 'the typed-link reload is exactly the pinned line (#175)');
  assert.equal([...source.matchAll(/location\.reload\(/gu)].length, 1, 'one reload in App, the typed link s (#175)');
  assert.equal([...source.matchAll(/reloadOnLink/gu)].length, 3, 'reloadOnLink: its definition, its add and its remove, no caller (#175)');
  assert.doesNotMatch(source, /applySwitch/u, 'the reload-era plan is gone');
});

test('every App socket owner goes through the switch module and loses ownership on a switch (board 315 review P1)', () => {
  // The address rows and the optimizer move the socket within one server;
  // they share the switch's intent, so a stale attempt never restarts the
  // reconnect loop over a newer server's socket.
  const onAddress = source.match(/onAddress=\{\(address\) => \{[\s\S]*?\n      \}\}/u)?.[0] ?? '';
  // One argument: WHERE. The current runtime dials it with its own token and
  // checks who answered (reviewer P1-A on cc45d7d1), so no caller hands the
  // switch an address/token pair a mirror could have changed.
  assert.match(onAddress, /serverSwitch\.connectAddress\(address\)/u);
  assert.doesNotMatch(onAddress, /reconnect\(\)\.start|\bconnect\(/u, 'no direct connect or reconnect start');
  const opt = source.match(/async function optimizeConnection\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(opt, /await serverSwitch\.connectAddress\(best\);/u);
  assert.doesNotMatch(opt, /reconnect\(\)\.start|await connect\(/u);
  // Server answers land only for the server that was asked.
  // Asked through the bound runtime (board #335 ②b-2-2), and kept only if
  // the switch still owns the intent AND that runtime is still bound.
  assert.match(source, /function serverReady\(runtime = scopeSwap\.bound\(\)\) \{\s*if \(!runtime\) return;\s*const intent = serverSwitch\.intent;\s*(?:\s*\/\/[^\n]*\n)*\s*const asked = runtime === scopeSwap\.bound\(\)\s*\? \(\) => serverSwitch\.owns\(intent\) && scopeSwap\.bound\(\) === runtime\s*: \(\) => aggregate\.holds\(runtime\);\s*(?:\s*\/\/[^\n]*\n)*\s*void runtime\.probeCaps\(\(caps\) => \{\s*if \(!asked\(\)\) return;/u,
    'published as EACH answer lands, so a quick Hub answer is not held behind backends');
  assert.match(source, /if \(caps\.hub !== null\) viewOf\(runtime\)\.hubState = \{ available: caps\.hub, probed: true \};/u,
    'the Hub flag moves only on a definitive answer');
  assert.doesNotMatch(source, /\bhubRooms\(|\bbackendsList\(/u, 'App asks no capability question over the facade');
  // The only remaining direct starts are the reconnect machine's own owners.
  // Each is the BOUND runtime's own loop (reconnect()); no raw address path
  // and no shared machine remain (reviewer P1-A on cc45d7d1).
  assert.doesNotMatch(source, /reconnectMachine/u, 'the one shared reconnect machine is gone');
  const starts = [...source.matchAll(/reconnect\(\)\.start\(\)/gu)].length;
  assert.equal(starts, 4, 'the drop, the switch s startReconnect, the migration Retry and the visibility resume — each guarded');
});

test('the leave walk holds Settings mounted while guards are asked (board 315 review P1)', () => {
  // ③b: and it stays, hidden and inert, under a switch panel while it keeps
  // a guest (reviewer P1-1 on 99566068).
  assert.match(source, /\{#if \(page === 'prefs' \|\| holdPages \|\| prefsKept\) && \(!switching \|\| prefsKept\)\}\s*<div class="page-layer" class:hidden=\{page !== 'prefs' \|\| !!switching\} inert=\{!!switching\}>/u,
    'revealing another page never unmounts an Agents editor that has not answered (LeaveHost.test.svelte mirrors this)');
  assert.match(source, /\{#if \(page === 'settings' \|\| holdPages\) && !switching\}\s*<div class="page-layer connect-layer" class:hidden=\{page !== 'settings'\}>\s*<Settings /u,
    'and the connect form: a walk it started must come back to it (reviewer P1-b on 48b40082)');
  assert.match(source, /confirmLeave: \(\) => walkLeave\(scopeSwap\.bound\(\)\),/u);
  // ③b-2: the ONE walk, per (runtime, view) — a background member is
  // brought in front for it, never made CURRENT, and put back either way.
  assert.match(source, /function walkLeave\(leaving\) \{\s*return confirmLeave\(\{\s*leaving, current: page, reveal: revealPage,\s*hold: \(on\) => \{ holdPages = on; revealed = on && leaving && leaving !== scopeRuntime \? leaving : null; \},\s*\}\);\s*\}/u);
  assert.equal([...source.matchAll(/confirmLeave\(\{/gu)].length, 1, 'walkLeave is the only caller of confirmLeave');
  // Both server lists read one connection-state input.
  assert.equal([...source.matchAll(/<ServerList [^>]*link=\{serverLink\}/gu)].length, 2);
});

test('the shell stays through a switch; only the server-bound content tree goes (board 315)', () => {
  assert.match(source, /const shell = \$derived\(connected \|\| !!switching\);/u);
  // Since #335 ②b-1 the key is the runtime HANDLE, and the tree is inside the
  // provider bound to it: a different server is a different handle, and every
  // page below reads that server's api at init.
  // ③b (reviewer P1-1 on 99566068): the panel sits OVER the kept trees —
  // nothing a switch does not replace goes with it. Every tree is held while
  // a switch runs; the swap lets go of the one it replaces.
  assert.match(source, /\{#if switching\}[\s\S]*?class="switch-panel[\s\S]*?\{\/if\}[\s\S]*?\{#each members as runtime \(runtime\)\}\s*\{@const v = viewOf\(runtime\)\}\s*\{@const held = storageHeld \|\| !!switching \|\| runtime !== front\}\s*\{@const shown = !held\}(?:\s*<!--[\s\S]*?-->)?\s*<div class="scope-tree" class:held inert=\{held\}>\s*<ServerScope \{runtime\} state=\{serverStates\.get\(runtime\)\} tag=\{serverTag\(tagScope, runtime\.id\)\} eligible=\{\(\) => runtime === scopeRuntime && runtime\.alive\(\)\}>/u,
    'the panel sits over the kept trees; a different server rebuilds only its own, bound to that server, named by the one tag rule (③c-1)');
  assert.doesNotMatch(source, /\{:else\}\s*(?:<!--[\s\S]*?-->\s*)*\{#if \(page === 'settings'/u, 'the trees are not the switch panel s else branch');
  assert.match(source, /inert=\{switching\?\.phase === 'connecting'\}/u, 'SWITCHING: the rail takes no input');
  assert.match(source, /disabled=\{!!switching\}\s*onpointerdown=\{\(e\) => railPointerDown/u,
    'FAILED: page buttons stay disabled, only the server control works');
  assert.match(source, /<nav class="tabbar" inert=\{!!switching\}>/u);
  assert.match(source, /let sysMounted = \$derived\(connected\);/u, 'the old server’s readings unmount with the connection');
});

test('the content tree is bound to one server, and only the swap binds it (board #335 ②b-1)', () => {
  // The handle is assigned in exactly ONE place — the swap's `show` — so no
  // path can hand the tree a different server without the order that makes
  // the hand-over safe (unbind, settle, invalidate, bind). A direct
  // assignment would compile, look right, and mount the new server's pages
  // beside the old server's still-live ones, because `{#key}` creates the new
  // branch before destroying the old.
  // `$state.raw`: a runtime is an opaque HANDLE, and a deep proxy over it
  // breaks the one thing it is for — identity. The A→B→A restore test found
  // this: the saved-state guard could never pass.
  assert.match(source, /let scopeRuntime = \$state\.raw\(null\);/u, 'the handle is raw App state');
  // The restored-runtime mark is the view's, raw for the same reason (③a).
  // ③a-4: a view per runtime handle; the window's is the focused one's.
  // Single holds one member, so a view shared by every runtime would look
  // the same until ③b mounts two trees: this pins the per-handle map.
  assert.match(source, /function viewOf\(runtime\) \{\s*let v = views\.get\(runtime\);\s*if \(!v\) \{ v = createServerView\(\); views\.set\(runtime, v\); \}\s*return v;\s*\}/u);
  // And a tree out of focus takes no window input: its Terminal is inactive.
  assert.match(source, /<Terminal target=\{v\.terminalTarget\}[^\n]*\n\s*visible=\{shown && page === 'terminal'\} active=\{!held\}/u);
  assert.match(source, /const view = \$derived\(scopeRuntime \? viewOf\(scopeRuntime\) : noServerView\);/u);
  assert.match(viewSource, /navRestored = \$state\.raw<unknown>\(null\);/u);
  assert.equal([...source.matchAll(/(?<!let )scopeRuntime = /gu)].length, 1,
    'and after its declaration only createScopeSwap({ show }) assigns it');
  assert.match(source, /show: \(runtime\) => \{ scopeRuntime = runtime; \},/u);
  assert.match(source, /settle: \(\) => tick\(\),/u, 'the settle is where Svelte runs the teardown');
  // Each runtime's server state is built in ONE place, beside the runtime and
  // after swapScope read CURRENT — never on first sight of an entry: through
  // ②b the store is the bare localStorage, whose live keys are whichever
  // server is current (board #335 ②b-2-1).
  assert.equal([...source.matchAll(/createServerState\(/gu)].length, 1, 'one place builds a server s state');
  // Handed to a runtime by its mint — or, when the dial's own gate just
  // filed claimed inputs into the slots of a runtime nobody has shown yet,
  // rebuilt from them before it is published (reviewer P1-3 on 341554b3).
  assert.equal([...source.matchAll(/serverStates\.set\(/gu)].length, 3, 'the mint, the dial gate s claim, and a background member s publish (③b-1)');
  assert.match(source, /if \(gate\.fold === 'claimed'\) serverStates\.set\(runtime, stateFor\(runtime\.id\)\);\s*c\.publishing\(\);/u);
  // In mintCurrent, swapScope's first half (board #335 ②b-4: a runtime is
  // minted before it is shown, so it can dial first).
  assert.match(source, /function mintCurrent\(\) \{ return mintFrom\(foldCurrent\(\)\); \}/u, 'the mint is the gate, then the runtime');
  assert.match(source, /function mintFrom\(\{ id, fold \}\) \{(?:(?!\n  \}\n)[\s\S])*?serverStates\.set\(next, stateFor\(entry\.id\)\);/u);
  assert.match(source, /function stateFor\(id\) \{\s*const held = scopeSwap\.bound\(\);[\s\S]*?return stateForRuntime\(replaced, id, \{/u,
    'a same-machine merge hands the replaced handle s state over (stateForRuntime)');
  assert.match(source, /function swapScope\(\) \{\s*const minted = mintCurrent\(\);\s*if \(!minted\.keep\) void scopeSwap\.swap\(minted\.runtime\);\s*\}/u);
  assert.match(source, /invalidate: async \(gone\) => \{\s*(?:\/\/[^\n]*\n\s*)*clearLandings\(\);\s*(?:\/\/[^\n]*\n\s*)*if \(gone\) forgetReconnector\(gone\);\s*if \(gone && fleet\.get\(gone\.id\) === gone\) fleet\.drop\(gone\.id\);\s*await ends\.end\(gone\);/u,
    'the replaced handle s own reconnect loop stops, it leaves the fleet and is ENDED, release then dispose, not merely forgotten');
  // WHICH server is read from the registry, never passed: identity repair can
  // absorb the entry we booted as into a machine's survivor and re-point
  // CURRENT at it, and from then on the app is on the survivor.
  assert.match(source, /function foldCurrent\(\) \{\s*const id = currentServerId\(localStorage\);/u);
  assert.match(source, /if \(held\?\.alive\(\) && !ends\.ending\(held\) && entry && held\.id === entry\.id && fold !== 'claimed'\) return \{ keep: true, runtime: held \};/u,
    'a reconnect keeps its handle — but only a handle that is still alive and not being ended: a revoked lease cannot serve the same id again');
  assert.match(source, /const held = scopeSwap\.bound\(\);/u,
    'and it asks what the swap is already heading for, or one success path mints a handle nobody shows or releases');
  // No handle is given up before its replacement is bound (order (a),
  // orchestrator 2026-10-11 04:04): every server has a connection of its own,
  // so there is no shared socket to revoke a lease over. The one bring-up
  // road swaps the tree over first, and only then resets App's memory of
  // the server left; the swap's own end releases, then disposes, it.
  assert.doesNotMatch(source, /revokeScope/u, 'the shared-socket revoke is gone, whole');
  assert.match(source, /provisional\.delete\(runtime\);[\s\S]{0,600}?const swapped = m\.keep \? Promise\.resolve\(\) : scopeSwap\.swap\(runtime\);\s*if \(replace\) \{\s*resetServerMemory\(\);/u,
    'bound first, then the memory of the server left is reset');
  assert.doesNotMatch(source.match(/function resetServerMemory\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '', /ends\.end|activations\.endAll|dispose/u,
    'the reset ends nothing: the swap did');
  // The connect form neither revokes nor suspends (board #335 ②b-4): it
  // dials its own CANDIDATE, so the handle's socket never moves under it, and
  // the candidate is the app's latest activation (`claim`) — a revoke closes
  // it, a newer attempt makes it stale.
  assert.match(source, /function openCandidate\(\) \{\s*heldOffline = false;[^\n]*\n\s*candidateOpen\?\.close\(\);\s*(?:\/\/[^\n]*\n\s*)*const owner = activations\.claim\(scopeSwap\.bound\(\)\);\s*(?:\/\/[^\n]*\n\s*)*const release = leaseWindow\(\);\s*const connection = createConnection\(\);/u);
  assert.match(source, /current: \(\) => !closed && owner\.current\(\),/u);
  // And asks the leave walk of the handle a connect to ANOTHER server would
  // destroy, before anything is dialled (reviewer P1-c on 0b8b9038).
  // With NO address exemption (reviewer P1-b on 48b40082): an address is not
  // an identity, and which machine answers is known only after the dial.
  // A bound handle already DETACHED (its entry absorbed under the focus,
  // P1-A on e0dafe3c) still has its tree and drafts: it is asked like any.
  assert.match(source, /function confirmFormLeave\(\) \{\s*const held = scopeSwap\.bound\(\);\s*(?:\/\/[^\n]*\n\s*)*if \(!held\) return Promise\.resolve\(true\);\s*return serverSwitch\.guard\(\(\) => walkLeave\(held\)\);/u);
  // The runtime is the FLEET's (board #335 ②b-4): one connection each.
  assert.match(source, /activations\.claim\(held\);\s*(?:\/\/[^\n]*\n\s*)*fleet\.reconcile\(\);[\s\S]{0,1200}?const next = entry \? fleet\.include\(entry\) \?\? null : null;\s*(?:\/\/[^\n]*\n\s*)*if \(next\) wireDrop\(next\);\s*(?:\s*\/\/[^\n]*\n)*\s*if \(storageHeld\) next\?\.setFrozen\(true\);\s*(?:\s*\/\/[^\n]*\n)*\s*if \(next && !serverStates\.has\(next\)\) serverStates\.set\(next, stateFor\(entry\.id\)\);\s*(?:\s*\/\/[^\n]*\n)*\s*if \(next && !views\.has\(next\) && held && held\.id !== entry\.id && mergedInto\(localStorage, held\.id\) === entry\.id\) views\.set\(next, viewOf\(held\)\);\s*return \{ keep: false, runtime: next \};/u,
    'a mint for another server makes every attempt in flight stale — the tree is changing servers');
  assert.match(source, /<Settings \{onConnected\} \{openCandidate\} onScan=\{scanQr\} confirmLeave=\{confirmFormLeave\} notice=\{reconnectError\}\s*frozen=/u,
    'and the form dials a candidate of its own');
  // The person-level surfaces are OUTSIDE the server-bound subtree, which is
  // what lets that subtree render nothing while it has no runtime — and what
  // keeps the gear from opening a blank page when there is no server.
  const beforeKey = source.slice(0, source.indexOf('{#key scopeRuntime}'));
  assert.ok(beforeKey.includes('<Settings {onConnected}'), 'Settings renders outside the scope');
  assert.ok(beforeKey.includes('<Preferences {connected}'), 'and so does Preferences');
  const keyed = source.slice(source.indexOf('{#key scopeRuntime}'), source.indexOf('</ServerScope>'));
  assert.ok(!keyed.includes('<Settings') && !keyed.includes('<Preferences'), 'and neither is inside it');
  // Single mode holds one runtime at a time, on a connection of its own from
  // the fleet (board #335 ②b-4): the switch drops the one it left.
  assert.match(source, /const next = entry \? fleet\.include\(entry\) \?\? null : null;/u,
    'the fleet mints the runtime');
  // The one it replaces stays in the fleet, running, until the replacement
  // is bound (order (a)); the swap's invalidate lets go of it (pinned above).
  assert.doesNotMatch(source.match(/function mintCurrent\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '', /if \(held && fleet\.get\(held\.id\) === held\)/u,
    'a mint never drops the bound runtime of another server');
  // Every path that can change which server the app is on binds the tree —
  // the boot, and the ONE bring-up road (reviewer P1-B on cc45d7d1): a
  // connect, a switch, an arrival, a merge and a Retry all `activate`, which
  // dials the runtime it minted and binds it only once that dial answered.
  // A failover keeps its handle; one whose dial found another machine (or
  // its own entry absorbed) arrives there, which activates.
  for (const [name, pattern] of [
    // Boot's order is the pin (board #335 ②b-4, orchestrator's ruling on the
    // ② plan): migrate the registry, load it, FOLD, then the deep link, then
    // bind. A fold after the link would file A's live state into B's slot.
    ['boot', /prepareStorage\(\);\s*takeBootLink\(takeConnectLink\(\)\);[\s\S]{0,900}?swapScope\(\);/u],
    ['activate', /function activate\(\{ replace = false, elsewhere = 'arrive', up, minted = null, chain = null \}\) \{(?:(?!\n  \}\n)[\s\S])*?provisional\.delete\(runtime\);(?:(?!\n  \}\n)[\s\S])*?: scopeSwap\.swap\(runtime\);/u],
    ['a failover that landed elsewhere', /function onReconnected\(runtime, result, attempt\) \{(?:(?!\n  \}\n)[\s\S])*?void arrivedElsewhere\(result, attempt\);/u],
  ] as const) assert.match(source, pattern, `${name} binds the content tree`);
  assert.doesNotMatch(source.match(/function bringUp\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '', /swapScope|scopeSwap\.swap|recordServer/u,
    'bringUp binds and records nothing: the dial recorded, the activation bound');
  // An ABSORBED entry is followed, in the one place that reads CURRENT — and
  // which ids moved is the identity layer's RECORD of the merges it made,
  // never an inference from an id being absent (reviewer P1-a, 2026-10-10).
  assert.match(source, /let fold = id \? foldFor\(id\) : 'ok';[\s\S]{0,600}?if \(fold !== 'blocked' && !releaseStorage\(\)\) \{ holdStorage\(\); fold = 'blocked'; \}\s*if \(fold !== 'blocked' && !followMerges\(\)\) \{ holdStorage\(\); fold = 'blocked'; \}\s*return \{ id, fold \};\s*\}\s*function mintFrom\(\{ id, fold \}\) \{\s*const entry = fold !== 'blocked' \? loadServers\(localStorage\)\.find\(\(s\) => s\.id === id\) \?\? null : null;\s*const held = scopeSwap\.bound\(\);/u,
    'no server s state is built before the fold has run for it, and none at all while it cannot be recorded');
  assert.match(source, /function followMerges\(\) \{\s*const survivorOf = \(serverId\) => mergedInto\(localStorage, serverId\);/u,
    'the survivor comes from servers.mergedInto');
  const follow = source.match(/function followMerges\(\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  assert.doesNotMatch(follow, /known|\.has\(/u, 'and nothing reads absence as a merge');
  for (const held of ['view.termPane = rebind(view.termPane);', 'view.filesRef = rebind(view.filesRef);', 'pane: rebind(c.pane)',
    'reownSavedNav(createServerStore(localStorage, id, writeGate), survivorOf);'])
    assert.ok(follow.includes(held), `the merge reaches what App holds and the record: ${held}`);
  // Every CONFIRMED runtime opens the save gate: an arrival by restoring the
  // record, a same-server return or a failover by keeping what is on screen
  // (reviewer P1-b). Before, only a restore opened it, and a merge on the
  // other two paths left it shut on the replaced handle for good.
  assert.equal([...source.matchAll(/view\.navRestored = target;/gu)].length, 2, 'the restore and the keep, nothing else');
  assert.match(source, /async function keepNavFor\(target\) \{\s*await scopeSwap\.settled\(\);\s*if \(!target \|\| scopeSwap\.shown\(\) !== target\) return;\s*view\.navRestored = target;/u);
  assert.match(source, /function onReconnected\(runtime, result, attempt\) \{(?:(?!\n  \}\n)[\s\S])*?void keepNavFor\(runtime\);/u,
    'a failover keeps');
  assert.match(source, /return activate\(\{ replace: false, up: \(\) => \{[\s\S]{0,300}?void keepNavFor\(scopeSwap\.bound\(\)\);/u,
    'and so does the connect page s same-server return');
  // The saved navigation names its server, and the restore is filtered to the
  // server it runs against (board #335 ②b-2).
  // One answer to which server a reference names — and it is the swap's
  // CONFIRMED target, never the tick in which nothing is shown: filtering a
  // restore against that emptiness dropped every pane of the server being
  // brought up.
  assert.match(source, /function navServerId\(\) \{[\s\S]{0,600}?return scopeSwap\.bound\(\)\?\.id \?\? '';/u);
  assert.doesNotMatch(source, /navServerId\(\) \{[\s\S]{0,600}?scopeRuntime\?\.id/u,
    'the shown handle is not the answer: it is null for a tick on every swap');
  // The restore belongs to ONE confirmed runtime, runs after the bind, and
  // does nothing for a runtime that is no longer on screen.
  assert.match(source, /async function restoreNavFor\(target\) \{\s*await scopeSwap\.settled\(\);\s*if \(!target \|\| scopeSwap\.shown\(\) !== target\) return;/u);
  assert.match(source, /navFor\(readNav\(createServerStore\(localStorage, target\.id, writeGate\)\), target\.id\);/u,
    'read from THIS server s slot, then filtered to this runtime (board #335 ②b-4)');
  // Ownership is WHERE a record is read (board #335 ②b-4): there is no live
  // record left to track the provenance of, and nothing compares bytes.
  assert.doesNotMatch(source, /navProvenance|navLiveOwner|navBoot|=== boot\.raw/u, 'no tracked provenance and no byte comparison');
  // And nothing saves over that record until the restore for the bound
  // runtime has finished.
  assert.match(source, /if \(!connected \|\| !scopeRuntime \|\| view\.navRestored !== scopeRuntime\) return;\s*saveNav\(/u);
  assert.match(source, /saveNav\(createServerStore\(localStorage, scopeRuntime\.id, writeGate\), \{ page: landingPage\(page, view\.jumpedFrom\), pane: view\.termPane, splitLayout: view\.splitLayout, splitCells: view\.splitCells \}\);/u,
    'the saved state writes the refs App already holds, rather than rebuilding them; a jumped page is saved as Chat (#491)');
  // Every reference is minted in ONE place per kind, from the bound server.
  // ③b-1: minted for the tree that asks, from ITS runtime; the window's
  // forms are that, for the bound tree.
  assert.match(source, /function showPane\(session, target\) \{ showPaneIn\(bound\(\), view, session, target\); \}/u);
  assert.match(source, /function showPaneIn\(runtime, v, session, target\) \{\s*v\.termPane = target && runtime \? paneRef\(runtime\.id,/u);
  assert.match(source, /function showSession\(session\) \{ showSessionIn\(bound\(\), view, session\); \}/u);
  assert.match(source, /function showSessionIn\(runtime, v, session\) \{\s*v\.filesRef = session && runtime \? sessionRef\(runtime\.id, session\) : null;/u);
  for (const write of [...source.matchAll(/^\s*v\.termPane = (.+)$/gmu)]) {
    assert.match(write[1]!, /paneRef\(runtime\.id|^null;$|^s\.pane;$/u, `v.termPane = ${write[1]} — a pane is a reference`);
  }
  // Every write to the pane assigns a REF or null — never a bare target —
  // which is what makes "the identity has one home" checkable.
  assert.match(viewSource, /termPane = \$state<PaneRef \| null>\(null\);/u);
  for (const write of [...source.matchAll(/^\s*view\.termPane = (.+)$/gmu)].slice(1)) {
    assert.match(write[1]!, /paneRef\(navServerId\(\)|^pane;$|^null;$|^move\(view\.termPane\);$|^rebind\(view\.termPane\);$|^s\.pane;$/u,
      `view.termPane = ${write[1]} — a pane is a reference, not a target string`);
  }
  // The strings consumers and the wire take are DERIVED: a serverId cannot
  // reach a `target` or `session` argument.
  // ③a-4: they are derived in the VIEW (server-view.svelte.ts), per tree.
  assert.match(viewSource, /get terminalTarget\(\): string \{ return this\.termPane\?\.target \?\? ''; \}/u);
  assert.match(viewSource, /get terminalSession\(\): string \{ return this\.termPane\?\.session \?\? ''; \}/u);
  assert.match(viewSource, /get filesSession\(\): string \{ return this\.filesRef\?\.session \?\? ''; \}/u);
  assert.match(source, /<SplitView cells=\{v\.splitViewCells\}/u, 'and the split hands over strings too');
  // What it hands over is the pane's own names and NOTHING else: a serverId
  // that reached a `target` would be sent to tmux as part of a pane address.
  const adapter = viewSource.match(/get splitViewCells\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(adapter, /target: c\.pane\?\.target \?\? '', session: c\.pane\?\.session \?\? ''/u);
  assert.doesNotMatch(adapter, /serverId/u, 'the serverId stops at this boundary');
  // A rename belongs to ONE server — the one its event names (reviewer P1 on
  // the b3 binding range; the rename-event test below pins the source).
  assert.match(source, /const rename = \{ serverId, from, to \};\s*const move = \(ref\) => \(ref \? retargetRef\(ref, rename\) : ref\);/u);
  // A landing names its tree, and is delivered only to that tree.
  // ③a-4: to the tree it names — each tree asks with its own runtime.
  assert.match(source, /function landingFor\(request, runtime\) \{\s*return request && runtime && request\.serverId === runtime\.id \? request : null;/u);
  for (const req of ['agentsEditReq', 'filesNavReq', 'boardIssueReq']) {
    assert.match(source, new RegExp(`landingFor\\(v\\.${req}, runtime\\)`, 'u'), `${req} is delivered to its own tree`);
  }
  for (const req of ['filesNavReq', 'boardIssueReq']) {
    assert.match(source, new RegExp(`v\\.${req} = \\{ serverId: runtime\\.id,`, 'u'), `${req} names its tree`);
  }
  // #357: the Board's cross-server pick is the SAME landing — the board, no
  // issue (`id: 0`) — aimed at the tree it names, never a new request kind.
  assert.match(source, /function pickServerBoard\(ref\) \{[\s\S]*?const moved = focusMember\(ref\.serverId\);[\s\S]*?v\.boardIssueReq = \{ serverId: ref\.serverId, session: ref\.session, id: 0, n: \(v\.boardIssueReq\?\.n \?\? 0\) \+ 1 \};/u);
  assert.match(source, /union=\{boardUnionFor\} onPickServer=\{pickServerBoard\}/u);
  // The HOST answers "may a navigation aimed at this tree still act": this
  // tree is the CURRENT binding (not merely a background tree a leave question
  // revealed) and its runtime still serves (not detached/absorbed).
  assert.match(source, /<ServerScope \{runtime\} state=\{serverStates\.get\(runtime\)\} tag=\{serverTag\(tagScope, runtime\.id\)\} eligible=\{\(\) => runtime === scopeRuntime && runtime\.alive\(\)\}>/u);
  assert.match(source, /const boardUnion = createBoardUnion\(\);\s*const boardUnionFor = \$derived\(connMode === 'aggregate' \? \{ source: boardUnion, included: tagScope\.included \} : null\);/u, 'Single hands no union');
  assert.doesNotMatch(source, /JSON\.parse\(localStorage\.getItem\('tmux_state'\)/u,
    'nothing parses the saved state by hand any more');
  // One definition of what a landing is: the swap and the reset share it.
  assert.match(source, /function resetServerMemory\(\) \{[\s\S]*?clearLandings\(\);/u);
  assert.equal([...source.matchAll(/filesNavReq = null/gu)].length, 1,
    'the landings are cleared in clearLandings and nowhere else');
});

test('failover success RECORDS by machine identity — and never moves CURRENT (board #55)', async () => {
  // A reconnect that proved a DIFFERENT address of the SAME machine merges it
  // into the one entry instead of growing a second "server" (the lead-review
  // invariant: multi-server must not break the multi-address semantics), and
  // recording is NOT activating. Since reviewer P1-A on cc45d7d1 that record
  // is the reconnecting runtime's OWN dial — the address it was told to try,
  // stamped with the machine that answered — so App's success path records
  // nothing, and an answer from another machine never reaches it as "up".
  const runtimeSrc = await readFile(new URL('./lib/app/server-runtime.ts', import.meta.url), 'utf8');
  assert.match(runtimeSrc, /const address = how\.via \|\| route\?\.address \|\| target\.address;/u, 'the failover address is the one dialled');
  assert.match(runtimeSrc, /recordServer\(storage, \{\s*address,\s*token,[\s\S]*?machineId: machine/u,
    'the active address follows the connect, merged by machine identity, never by address alone');
  assert.match(source, /connect: \(address, token, timeoutMs, claim\) => runtime\.dial\(\(\) => claim\.current\(\), \{ via: address, token, timeoutMs \}\)\.then\(/u,
    'the reconnect loop dials through the runtime it belongs to, under THAT attempt s own claim (reviewer P1-2 on 341554b3), in the same turn, with the pair the loop decided (#458 ruling on 77e1185d)');
  // #458 ruling on f20d1ea0 (P1-B): whether to dial is the LOOP's state,
  // decided after its last await — never an Error the adapter below folds
  // into a resolved 'unrecorded' success.
  const adapter = source.match(/connect: \(address, token, timeoutMs, claim\) => [\s\S]*?\n      \),\n/u)?.[0] ?? '';
  assert.ok(adapter, 'the connect adapter found');
  assert.doesNotMatch(adapter, /refusedAttempts|throw new Error\(/u, 'the adapter withholds nothing and throws no plain Error');
  assert.doesNotMatch(adapter, /Promise\.resolve|queueMicrotask|await |targetOf\(/u, 'and dials in the same turn, with the pair the loop decided (ruling on 77e1185d)');
  assert.match(adapter, /\(\) => \(\{ ok: false, reason: 'unrecorded' \}\),\n/u, 'only a dial that REJECTED (the identity record) is unrecorded');
  assert.match(source, /onSuccess: \(_useAddr, _primaryAddr, attempt, result\) => \(bound\(\) === runtime \? onReconnected\(runtime, result, attempt\) : memberReconnected\(runtime, result\)\),/u, 'and hands on that attempt s own result');
  const rc = source.match(/function reconnectorOf\(runtime\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  assert.doesNotMatch(rc, /let (claim|last)\b/u, 'nothing in a loop is shared between its attempts');
  const fn = source.match(/function onReconnected\(runtime, result, attempt\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.ok(fn, 'onReconnected found');
  assert.ok(!/recordServer|activateConnected|applySwitch/u.test(fn), 'failover records nothing more, and never activates');
  assert.match(fn, /if \(!result\?\.ok\) \{ void arrivedElsewhere\(result, attempt\); return; \}/u,
    'another machine s answer is an ARRIVAL there, never this server resumed over it');
});

test('a Settings connect to a DIFFERENT server comes up in place before onConnected (board #55 → 315)', async () => {
  // connect() swaps the socket but every server-bound memory is the old
  // server's, and the old tmux_state was never parked. The form asks
  // activateConnected AFTER auth and BEFORE onConnected: same server →
  // proceed in place, different server → onConnected(true), which resets the
  // per-server memory and remounts the tree (board 315; was location.reload()).
  const settings = await readFile(new URL('./lib/app/Settings.svelte', import.meta.url), 'utf8');
  const fn = settings.match(/async function doConnect\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  // Since board #335 ②b-4 one call carries the verdict: activate records
  // identity, the candidate closes, and onConnected(switched) follows.
  const iAct = fn.indexOf('activateConnected(localStorage');
  const iSwitched = fn.indexOf('switched = act.reload;');
  const iClose = fn.indexOf('own.close();\n      const second = onConnected(switched) || null;');
  assert.ok(iAct >= 0 && iSwitched > iAct && iClose > iSwitched,
    'activate → the verdict → the candidate closes → only then the app is told');
  // And the form stays busy through the server's OWN handshake, shows its
  // failure, and Cancel reaches it (reviewer P1-D on cc45d7d1).
  assert.match(fn, /secondHalf = second;\s*second\?\.committed\?\.then\([^\n]*\n\s*const failure = second \? await second\.done : null;\s*if \(mine\(\) && failure\) error = failure;/u);
  assert.match(fn, /\} finally \{(?:\s*\/\/[^\n]*)*\s*own\.close\(\);\s*if \(candidate === own\) candidate = null;\s*if \(mine\(\)\) \{ connecting = false; committing = false; secondHalf = null; \}\s*\}/u,
    'every end of an attempt closes its candidate and, if it is still the form s, ends the busy state');
  assert.match(settings, /function cancelConnect\(\) \{[\s\S]*?secondHalf\?\.cancel\(\);/u, 'Cancel covers the second handshake');
  // Until its point of no return; past it, no Cancel is offered (reviewer P2 on 027d1a92).
  assert.match(fn, /second\?\.committed\?\.then\(\(\) => \{ if \(mine\(\) && secondHalf === second\) committing = true; \}\);/u);
  assert.match(settings, /\{#if !committing\}\s*<button class="cancel-btn" onclick=\{cancelConnect\}>/u);
  // An identity-activation failure is NOT a success: an error, the
  // candidate closed, the app not told (board #335 ②b-4).
  assert.match(fn, /\} catch \{[\s\S]*?error = t\('configIdentityFailed'\);\s*own\.close\(\);[\s\S]*?\}\s*return;/u,
    'a peer that authenticated but could not be identified is an error, not a success');
  // Three questions, and each covers a case the others cannot: the component
  // is still there, this is still the instance's latest attempt, and the app
  // is still waiting on this candidate at all (the host activation
  // generation; orchestrator's addendum, 01:46).
  // `mine` (this form's attempt: its busy state and error) is apart from
  // `live` (may it still conclude anything for the app), so a candidate the
  // app stopped waiting on can never be what leaves the form busy.
  assert.match(fn, /const mine = \(\) => mounted && attempt === attempts && !cancelled;\s*const live = \(\) => mine\(\) && own\.current\(\);/u);
  // And the credentials are frozen before the first write, because the fields
  // stay editable while the dial is in flight.
  assert.match(fn, /const url = normalizeAddress\(address\);\s*const tok = token;\s*const sock = socket\.trim\(\);/u);
  assert.doesNotMatch(fn.slice(fn.indexOf('await connect(')), /\btoken\b(?!:)|socket\.trim\(\)/u,
    'nothing after the dial re-reads a live field');
  // Adjacent to the first identity write, not merely somewhere above it: the
  // socket and import awaits sit between the post-connect check and this
  // point, and a handover can take over while they resolve.
  assert.match(fn, /if \(!live\(\)\) return;\s*\/\/ Save machine_id → address mapping/u,
    'liveness is re-checked immediately before the first identity write');
  // And nothing may AWAIT in that window: the transport is imported
  // statically so no module load can resolve between the check and the write.
  const guarded = fn.slice(fn.lastIndexOf('if (!live()) return;', fn.indexOf('activateConnected(localStorage')),
    fn.indexOf('activateConnected(localStorage'));
  assert.doesNotMatch(guarded, /\bawait\b|import\(/u,
    'an await between the check and the identity write is a window for a newer handover');
  assert.match(fn, /machineId: mid/u, 'the learned machine identity rides the activation');
  assert.doesNotMatch(settings, /location\.reload/u);
  const on = source.match(/function onConnected\(switched = false\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  const act = source.match(/function activate\(\{ replace = false, elsewhere = 'arrive', up, minted = null, chain = null \}\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  // A different server ARRIVES: its runtime is minted (its state built),
  // DIALS on its own connection, and only then is shown, the memory of the
  // server left reset, and the app brought up (board #335 ②b-4: its
  // handshake is the identity of record; order (a): the one left is ended
  // only after). A failure puts CURRENT back on the server left.
  assert.match(on, /const left = bound\(\)\?\.id \?\? '';[\s\S]*?if \(switched\) return arriveAt\(left\);/u);
  assert.match(source, /function arriveAt\(left, elsewhere = 'arrive', chain = null\) \{[\s\S]*?restoreCurrent\(localStorage, left\)[\s\S]*?c\.onCancel\(back\);[\s\S]*?activate\(\{ replace: true, elsewhere,[\s\S]*?if \(failure && c\.current\(\)\) back\(\);/u,
    'a failure or a cancel goes back to the server left — only for the chain that is still the app s (reviewer P1-4 on 341554b3)');
  assert.match(act, /const m = minted \?\? mintCurrent\(\);[\s\S]*?const owner = activations\.claim\(scopeSwap\.bound\(\)\);[\s\S]*?runtime\.dial\(owner\.current\)\.then\(async \(result\) => \{\s*if \(!owner\.current\(\)\) \{ releaseMinted\(runtime, owner\); return null; \}[\s\S]*?const gate = foldCurrent\(\);\s*if \(gate\.fold === 'blocked'\) return blockedAfterDial\(runtime, owner\);[\s\S]*?c\.publishing\(\);[\s\S]*?const swapped = m\.keep \? Promise\.resolve\(\) : scopeSwap\.swap\(runtime\);\s*if \(replace\) \{\s*resetServerMemory\(\);\s*centreSurface\.reset\(\);[\s\S]*?await swapped;\s*if \(!owner\.current\(\) \|\| scopeSwap\.bound\(\) !== runtime\) return null;\s*up\(result\);/u,
    'mint → claim → dial → (still the latest) the storage gate for what it learned → publish → reset → BOUND → bring up (reviewer P1-3 on 341554b3)');
  // A gate that blocks publishes nothing and ends nothing (ruling K, 06:09).
  const blocked = source.match(/function blockedAfterDial\(runtime, owner\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(blocked, /releaseMinted\(runtime, owner\);[\s\S]*?owedActivation = true;/u);
  assert.doesNotMatch(blocked, /scopeSwap\.swap|ends\.end|fleet\.drop/u, 'the runtime the tree is bound to is not ended by the block');
  // ③a (orchestrator 08:17): the tree stays mounted while blocked, held —
  // inert and hidden — so nothing typed is lost; this was "no tree renders".
  assert.match(source, /\{#each members as runtime \(runtime\)\}\s*\{@const v = viewOf\(runtime\)\}\s*\{@const held = storageHeld \|\| !!switching \|\| runtime !== front\}\s*\{@const shown = !held\}(?:\s*<!--[\s\S]*?-->)?\s*<div class="scope-tree" class:held inert=\{held\}>\s*<ServerScope /u, 'and the server tree is held while blocked or switching, as is every tree out of focus');
  // A link a redirect or a re-mint starts is part of the SAME chain: awaited,
  // and cancelled with it (reviewer P1-4 on 341554b3).
  assert.match(act, /return activate\(\{ replace, elsewhere, up, minted: mintFrom\(gate\), chain: c \}\)\.done;/u, 'a re-mint is the next link, awaited');
  assert.doesNotMatch(act, /void activate\(|void arrivedElsewhere\(/u, 'no link is fire-and-forget');
  assert.match(act, /if \(result\.reason === 'elsewhere'\) \{[\s\S]*?if \(elsewhere === 'arrive'\) return arrivedElsewhere\(result, owner, c\);/u, 'what the runtime s own dial found is the identity of record, and that arrival is the chain s next link');
  assert.match(act, /const handle = \(done\) => \(\{ done, cancel: \(\) => \{ c\.cancel\(\); release\(\); \}, current: c\.current, committed: c\.committed \}\);/u, 'and the caller can wait on the whole chain, cancel it (which frees the window at once: a cancelled socket may never settle), ask whether it is still the latest, and learn when it can no longer be cancelled');
});

test('the boot auto-connect RECORDS the machine identity, never activates (board #55)', () => {
  // Most sessions connect through the boot path; without this stamp an
  // entry never learns its machineId and a later connect to an alternate
  // address of the SAME machine reads as a new server (live Chromium
  // finding). Record only — the entry booted as current.
  // Since reviewer P1-A/P1-B on cc45d7d1 the boot takes the ONE bring-up
  // road: CURRENT's own runtime dials WHERE its entry says (never a mirror
  // an unanswered form left), and that dial is what records the identity
  // (pinned in the failover test). The activation is claimed after the
  // mint, so the boot never invalidates its own claim.
  const boot = source.match(/\$effect\(\(\) => \{\s*\/\/ Not while the migration is blocked;[\s\S]*?\n  \}\);/u)?.[0] ?? '';
  assert.match(boot, /const route = targetOf\(localStorage, currentServerId\(localStorage\)\);/u);
  assert.match(boot, /const run = activate\(\{ replace: false, up: \(\) => \{ bringUp\(\); \} \}\);\s*run\.done\.then\(\(failure\) => \{\s*clearTimeout\(timeout\);\s*if \(failure\) page = 'settings';/u);
  assert.doesNotMatch(boot, /activateConnected|recordServer|tmux_address|\.dial\(/u, 'boot never activates, records or dials around the road');
  const act = source.match(/function activate\(\{ replace = false, elsewhere = 'arrive', up, minted = null, chain = null \}\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  assert.match(act, /const m = minted \?\? mintCurrent\(\);[\s\S]*?const owner = activations\.claim\(scopeSwap\.bound\(\)\);/u, 'claimed AFTER the mint, whose endAll would otherwise end it');
  assert.match(act, /\.catch\(\(\) => \{\s*(?:\/\/[^\n]*\n\s*)*releaseMinted\(runtime, owner\);\s*if \(!owner\.current\(\)\) return null;\s*page = 'settings';\s*storageFailed\(\);/u,
    'a write that fails inside the dial goes to the host gate (reviewer P1 on 23879812) — and a stale one reports nothing (reviewer P1-4 on 341554b3)');
  // A SUPERSEDED dial reports nothing: whoever took over owns the outcome,
  // and sending the app to Settings would undo a connect that is succeeding.
  assert.match(act, /if \(result\.reason === 'superseded'\) return null;/u);
  // Every identity-write failure path reports to the ONE gate.
  for (const [where, pattern] of [
    ['the form', /onIdentityFailed=\{storageFailed\}/u],
    ['a reconnect', /reconnectError = t\('configIdentityFailed'\);\s*storageFailed\(\);/u],
    ['an arrival', /\} catch \{ page = 'settings'; storageFailed\(\); return t\('configIdentityFailed'\); \}/u],
    ['a switch', /identityFailed: storageFailed,/u],
    ['an address change', /\}, \(\) => \{ if \(mine\(\)\) storageFailed\(\); return 'handled'; \}\);/u],
    ['a deep link', /\} catch \{ storageFailed\(\); \}\s*\/\/ the saved connection stays as it was/u],
  ] as const) assert.match(source, pattern, `${where} reports through the gate`);
  // Every reconnect attempt claims the activation, and dials through the
  // runtime it belongs to, after any walk has answered.
  // ③a (reviewer P1-3): a chain's cancel is local — the window's attempts
  // and the server it was bringing up, never every member's; `endAll()` is
  // the root's (the teardown) and the block's alone.
  assert.match(source, /const mine = !!owner\?\.current\(\);\s*cancelled = true;\s*(?:\/\/[^\n]*\n\s*)*if \(mine\) activations\.claim\(runtime\);/u);
  assert.deepEqual([...source.matchAll(/activations\.endAll\(\)/gu)].length, 2, 'endAll: holdStorage and onDestroy, nowhere else');
  // ③a: a reconnect claims its OWN runtime's generation (reviewer P1-A).
  assert.match(source, /attempt: \(\) => activations\.member\(runtime\)\.claim\(\),/u);
  assert.match(source, /beforeDial: \(\) => serverSwitch\.idle\(\),/u,
    'one question at a time: a reconnect dial waits for the walk, and the loop decides again (ownership, candidates) after it');
  const rc = source.match(/function reconnectorOf\(runtime\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  assert.doesNotMatch(rc, /heldOffline = false|recordServer|tmux_address|tmux_token/u, 'an automatic attempt lifts no stay, records nothing itself and reads no mirror');
  // The dial found ANOTHER known machine and both entries stay: the app
  // arrives there like the connect page does, after asking A's editors
  // (reviewer, 18:54 on 5ca0e79e). An absorbed alias already moved CURRENT:
  // the survivor's own runtime dials (reviewer P1-B on cc45d7d1).
  const elsewhere = source.match(/async function arrivedElsewhere\(result, attempt, chain = null\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  // #335 ③b-2: the absorbed alias's survivor is a NEW tree too, so both
  // arrivals ask the bound tree's pages first, through ONE helper.
  assert.match(elsewhere, /^async function arrivedElsewhere\(result, attempt, chain = null\) \{\s*if \(migrationBlocked\) \{[^\n]*\}\s*(?:\/\/[^\n]*\n\s*)*if \(!attempt\.current\(\)\) return null;\s*(?:\/\/[^\n]*\n\s*)*const same = currentServerId\(localStorage\) === result\.entry\.id;\s*(?:\/\/[^\n]*\n\s*)*const leave = await askToReplace\(\(\) => attempt\.current\(\)\);\s*if \(leave === null\) return null;\s*if \(!leave\) \{[\s\S]*?\n    \}\s*(?:\/\/[^\n]*\n\s*)*if \(same\) return activate\(\{ replace: false, up: \(\) => \{ bringUp\(\); resubscribeAll\(\); \}, chain \}\)\.done;/u,
    'a stale arrival does nothing; every arrival asks first; an absorbed alias comes up on the canonical runtime s own dial');
  const ask = source.match(/async function askToReplace\(mine\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  // The owner is checked BEFORE a "keep editing" changes anything (reviewer
  // P1 on 97824925): a stale answer leaves nothing offline.
  assert.match(ask, /leave = await serverSwitch\.guard\(\(\) => walkLeave\(leaving\)\);\s*\} catch \{ leave = false; \}\s*(?:\/\/[^\n]*\n\s*)*if \(!mine\(\)\) return null;\s*if \(!leave\) \{/u);
  assert.match(ask, /leave = await serverSwitch\.guard\(\(\) => walkLeave\(leaving\)\);[\s\S]*?if \(!leave\) \{\s*connected = false;\s*heldOffline = true;/u);
  assert.equal([...source.matchAll(/askToReplace\(/gu)].length, 3, 'defined once; the reconnect s arrival and Retry s owed replacing one');
  // Retry's owed dial that replaces the bound tree asks it first, even when
  // CURRENT already names the canonical (reviewer P1 on 97824925).
  assert.match(source, /if \(minted\.keep \|\| !leaving \|\| leaving === minted\.runtime\) \{ arrive\(\); return; \}[\s\S]{0,500}?void askToReplace\(\(\) => owner\.current\(\)\)\.then\(\(leave\) => \{\s*if \(leave\) \{ arrive\(\); return; \}\s*releaseMinted\(minted\.runtime, owner\);/u);
  assert.ok(elsewhere.indexOf('askToReplace(') < elsewhere.indexOf('activateConnected('), 'ask, then write');
  assert.match(elsewhere, /const run = act\.reload \? arriveAt\(left, 'arrive', chain\) : activate\([\s\S]*?chain \}\);\s*return await run\.done;/u,
    'both kept: arrive at B through the connect page s different-server path');
  // A drop while blocked dials nothing, and is owed to Retry (orchestrator 16:12).
  // (#368 review P1-A: the socket that named the server's build is gone before any branch decides anything, so onDrop clears it first.)
  assert.match(source, /function onDrop\(\) \{\s*(?:\/\/[^\n]*\n\s*)*serverInfo = \{ \.\.\.serverInfo, build: undefined \};\s*if \(switching\) return;[^\n]*\n(?:\s*\/\/[^\n]*\n)*\s*if \(heldOffline\) return;\s*if \(migrationBlocked\) \{ owedActivation = true; return; \}/u);
  // (#493 P1-D: nor after the person's Disconnect.)
  assert.match(source, /if \(document\.visibilityState !== 'visible' \|\| switching \|\| serverSwitch\.guarding \|\| heldOffline \|\| localStorage\.getItem\('tmux_disconnected'\) \|\| migrationBlocked\) return;/u);
  assert.match(source, /if \(!serverSwitch\.owns\(intent\) \|\| serverSwitch\.guarding \|\| heldOffline \|\| migrationBlocked\) return;/u, 'a probe that answers during a walk, or after a stay, moves nothing');
});

test('the fold gate: an unrecorded migration binds no server and moves no CURRENT (board #335 ②b-4)', async () => {
  // ONE persisted attribution state (server-state-migration.ts), and every
  // step the boot needs before a bind inside one recoverable gate.
  // ③a: a block is decided through holdStorage, which closes the write gate
  // and freezes every runtime in the same turn.
  assert.match(source, /function prepareStorage\(\) \{\s*try \{\s*migrateServers\(localStorage\);\s*if \(migrateServerState\(localStorage\)\.reason === 'unrecorded'\) holdStorage\(\);(?:\s*\/\/[^\n]*)*\s*else migrationBlocked = false;\s*refreshPending\(\);\s*\} catch \{ holdStorage\(\); \}/u,
    'a registry or attribution write that fails is the same blocked state, never a throw out of App');
  // A block is the app's until Retry (reviewer P1 on 453f02b8): the gate
  // never re-prepares it open, and the only preparations are the boot, the
  // host gate when NOT blocked, and Retry.
  assert.match(source, /function foldFor\(id\) \{\s*(?:\/\/[^\n]*\n\s*)*if \(migrationBlocked\) return 'blocked';\s*let reason;/u);
  assert.equal([...source.matchAll(/\bprepareStorage\(\);/gu)].length, 3, 'boot, storageFailed, retryMigration');
  assert.match(source, /function storageFailed\(switchTarget = null\) \{\s*if \(migrationBlocked\) return;\s*prepareStorage\(\);/u);
  assert.match(source, /if \(reason === 'pending'\) \{\s*const claim = claimPending\(localStorage, id\)\.reason;/u, 'a pending input meets every server that is bound');
  // ③d-3: the person may DISCARD a pending input from Settings — one marker
  // write through the migration module, a failed write the same block.
  assert.match(source, /function discardPendingInputs\(confirmed\) \{\s*if \(migrationBlocked \|\| !pendingInputs \|\| pendingInputs\.key !== confirmed\) return;\s*let reason;\s*try \{ reason = discardPending\(localStorage, confirmed\)\.reason; \} catch \{ reason = 'unrecorded'; \}\s*if \(reason === 'unrecorded'\) \{ holdStorage\(\); return; \}/u,
    'the discard re-validates at the commit: not blocked, still pending, and the SAME set the person confirmed (P1-D2 + residual)');
  // P1-D1: the pending row is a projection read through ONE guarded door —
  // never at init, never outside the gate; a failing read blocks AND fails
  // the gate that asked (the residual: a second fallible read is a second
  // failure, never a success the gate releases on).
  assert.match(source, /let pendingInputs = \$state\(null\);\s*(?:\/\*\*[^*]*\*\/\s*)?function refreshPending\(\) \{\s*try \{ pendingInputs = readPendingInputs\(localStorage\); return true; \} catch \{ holdStorage\(\); return false; \}\s*\}/u);
  assert.match(source, /if \(reason === 'unrecorded'\) \{ holdStorage\(\); return 'blocked'; \}\s*(?:\/\/[^\n]*\n\s*)*if \(!refreshPending\(\)\) return 'blocked';\s*return reason === 'claimed' \? 'claimed' : 'ok';/u, 'foldFor is blocked when the projection read fails');
  assert.equal([...source.matchAll(/readPendingInputs\(/gu)].length, 1, 'one read site (inside refreshPending)');
  assert.match(source, /\{pendingInputs\} onDiscardPending=\{discardPendingInputs\}/u, 'Settings shows it and asks App to discard');
  assert.doesNotMatch(source, /requireProof|foldNeedsProof|quarantineLegacyNav/u, 'nothing re-infers the attribution per App instance');
  // Frozen while blocked: every way CURRENT could move.
  assert.match(source, /if \(link && migrationBlocked\) deferredLink = link;/u, 'a deep link waits');
  assert.match(source, /if \(autoConnectAttempted \|\| connected \|\| switching \|\| migrationBlocked\) return;/u, 'no boot dial');
  assert.match(source, /frozen: \(\) => migrationBlocked,/u, 'no switch, no address connect');
  assert.match(source, /async function optimizeConnection\(\) \{\s*if \(migrationBlocked\) return;/u, 'no optimizer');
  assert.match(source, /function onReconnected\(runtime, result, attempt\) \{(?:(?!\n  \}\n)[\s\S])*?if \(migrationBlocked\) \{ runtime\.connection\.disconnect\(\); connected = false; owedActivation = true; return; \}/u, 'no late reconnect; Retry owes it its dial');
  assert.match(source, /frozen=\{migrationBlocked \? t\('migrationBlockedNote'\) : ''\} onRetry=\{retryMigration\}/u, 'and the form offers only Retry');
  const settings = await readFile(new URL('./lib/app/Settings.svelte', import.meta.url), 'utf8');
  assert.match(settings, /async function doConnect\(\) \{\s*if \(frozen\) return;/u, 'not only its button');
  // And every other registry writer (reviewer P2-b on 08fdb6ba).
  assert.match(source, /if \(!hostname \|\| migrationBlocked\) return;/u, 'the hostname adoption');
  assert.match(source, /function serverRename\(id, name\) \{ if \(!migrationBlocked\)/u);
  assert.match(source, /async function serverRemove\(id\) \{\s*if \(migrationBlocked\) return;/u);
  assert.match(source, /onAddressesChange=\{\(next\) => \{\s*if \(migrationBlocked\) return;/u);
  // No runtime is minted while blocked, so nothing dials and the dial's
  // record never runs; Retry owes the activation the block stopped.
  assert.match(source, /if \(!runtime\) \{(?:\s*\/\/[^\n]*)*\s*if \(migrationBlocked\) \{ enterBlocked\(\); owedActivation = true; \}\s*else if \(!m\.keep\) void scopeSwap\.swap\(null\);/u,
    'a blocked bring-up dials nothing, records nothing, is owed its dial — and keeps the source');
  // Every way into the blocked state is the ONE `enterBlocked`, which ends
  // nothing (ruling K; reviewer on 027d1a92: the pre-dial and the host-gate
  // entries ended A before).
  const enter = source.match(/function enterBlocked\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.ok(enter, 'enterBlocked found');
  assert.doesNotMatch(enter, /scopeSwap\.swap|swapScope|ends\.end|fleet\.drop/u, 'the blocked state ends nothing');
  const gateFn = source.match(/function storageFailed\(switchTarget = null\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(gateFn, /enterBlocked\(\);/u);
  assert.doesNotMatch(gateFn, /scopeSwap\.swap|swapScope\(/u, 'the host gate unbinds nothing');
  assert.match(source, /function bringUp\(\) \{[\s\S]*?if \(migrationBlocked\) \{ page = defaultPage\(\); return; \}/u, 'bringUp restores nothing while frozen');
  // The merge rewrite is inside the gate (P1-3), and Retry resumes the
  // connection by its real state (P1-2).
  assert.match(source, /if \(fold !== 'blocked' && !followMerges\(\)\) \{ holdStorage\(\); fold = 'blocked'; \}/u);
  assert.match(source, /if \(minted\.runtime\.connection\.isConnected\(\)\) serverReady\(\);\s*else if \(!heldOffline\) reconnect\(\)\.start\(\);/u,
    'a block mid-session resumes the bound runtime s own loop');
  assert.match(source, /const owed = owedActivation && !heldOffline;\s*owedActivation = false;[\s\S]{0,600}?if \(!owed\) return;\s*autoConnectAttempted = true;\s*arriveOn\(minted\);/u,
    'an owed activation dials the runtime it minted, through the one road');
  assert.match(source, /function arriveOn\(minted\) \{\s*const arrive = \(\) => void activate\(\{ minted, replace: !minted\.keep,/u,
    'the one road: Retry s owed arrival and an owed handover with nobody to hand to share it');
  // Retry re-dials whatever the block or an absorption interrupted, members
  // included, never by whether a handle is alive (orchestrator 16:12); a
  // re-dial that lands elsewhere asks in `arrivedElsewhere`.
  assert.match(source, /syncMembers\(\);\s*aggregate\.resume\(\);/u);
  // Every per-server read and write goes through the server's store.
  assert.match(source, /saveNav\(createServerStore\(localStorage, scopeRuntime\.id, writeGate\),/u);
  assert.match(source, /readNav\(createServerStore\(localStorage, target\.id, writeGate\)\)/u);
  assert.doesNotMatch(source, /localStorage\.(?:getItem|setItem|removeItem)\('tmux_(?:state|hub_project|hub_drafts|hub_seen|hub_lead|hub_drawer|hub_roster_expanded|hub_alerts|machine_id)'/u,
    'App reads and writes no legacy per-server key');
});

test('nothing writes the unprefixed tmux_machine_id (board #55, #335 ②b-4)', async () => {
  // Lead blocker #2: the form pre-wrote the NEW machine's id into the live
  // key before activating, so parkAndPoint filed it under the OLD server's
  // parking slot. The map (tmux_machines, keyed by machineId) stays the
  // form's to update; the live key belongs to the activation.
  const settings = await readFile(new URL('./lib/app/Settings.svelte', import.meta.url), 'utf8');
  const fn = settings.match(/async function doConnect\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.ok(!fn.includes("setItem('tmux_machine_id'"), 'no live machine-id pre-write in the form');
  assert.match(fn, /setItem\('tmux_machines'/u, 'the identity MAP update stays');
  // Nothing writes it since board #335 ②b-4: it is the frozen legacy mirror,
  // the evidence a server must match to claim pre-#335 inputs.
  assert.doesNotMatch(source, /setItem\('tmux_machine_id'/u, 'App writes no unprefixed machine id');
  for (const mod of ['./lib/app/servers.ts', './lib/app/server-switch.ts', './lib/app/server-runtime.ts']) {
    assert.doesNotMatch(await readFile(new URL(mod, import.meta.url), 'utf8'), /setItem\('tmux_machine_id'/u, `${mod} writes none either`);
  }
});

test('removing a saved server goes through the shared ConfirmDialog (board #55)', async () => {
  // Lead blocker #3: the × called removeServer directly — a destructive path
  // with no confirmation, in a dense popover. The × only CAPTURES the row's
  // identity, the shared dialog asks, and the confirm consumes the captured id
  // — never a re-read of the list or the current id, so a list that switched
  // or closed cannot retarget a delayed confirm. Lives in the ONE ServerList.
  const list = await readFile(new URL('./lib/app/ServerList.svelte', import.meta.url), 'utf8');
  assert.match(list, /victim = \{ id: s\.id, name: s\.name \}/u, 'the × only captures identity at click time');
  const fn = list.match(/function confirmRemove\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(fn, /const v = victim/u, 'confirm consumes the CAPTURED identity');
  assert.match(fn, /onremove\(v\.id\)/u, 'and removes by that id alone');
  assert.match(list, /<ConfirmDialog open=\{!!victim\}[\s\S]*?onconfirm=\{confirmRemove\} oncancel=\{\(\) => \(victim = null\)\}/u,
    'the shared dialog, cancel drops the capture');
  // ③b-2: a member's tree is destroyed with it, so its guards ask first.
  assert.match(source, /async function serverRemove\(id\) \{\s*if \(migrationBlocked\) return;[\s\S]*?if \(member && !\(await serverSwitch\.guard\(\(\) => walkLeave\(member\)\)\)\) return;\s*if \(migrationBlocked\) return;\s*(?:\/\/[^\n]*\n\s*)*if \(member\) aggregate\.leave\(member\.id\);\s*serverList = removeServer\(localStorage, id\);/u, 'App removes by the id it is handed, after the member s walk; the answered member leaves first');
});

test('one system-vitals strip serves desktop sidebar and an open phone drawer (board #85)', () => {
  // ONE component (src/lib/system/), transport injected from ws.ts — App
  // wires, it does not re-implement or mount one poller per page.
  assert.match(source, /import SystemStatus from '\.\/lib\/system\/SystemStatus\.svelte'/u,
    'the shared component, not a second rendering');
  // The bound runtime's (board #335 ②b-4): there is no module-level one.
  assert.doesNotMatch(source, /import \{[^}]*\bsystemStatus\b[^}]*\} from ['"]\.\/lib\/core\/ws\.ts['"]/u,
    'no facade import of the sampler');
  assert.equal((source.match(/<SystemStatus\b/gu) ?? []).length, 1, 'exactly one sampler component');
  assert.match(source, /load=\{\(\) => bound\(\)\?\.api\.systemStatus\(\)/u, 'load is INJECTED, from the bound runtime — the component never imports ws');
  assert.match(source, /sysMounted = \$derived\(connected\)/u,
    'connected clients share one sampler; layout only decides visibility');
  assert.match(source, /<main[^>]*class:touch-layout=\{shell && layout\.phone\}/u,
    'touch mode is explicit on the shell');
  assert.match(source, /\{#if sysMounted\}[\s\S]{0,1600}<aside class="sys-sidebar compact-tools"[\s\S]{0,100}<SystemStatus/u,
    'mount gate wraps the sidebar strip');
  assert.match(source, /<SystemStatus[^/]*visible=\{connected\}/u,
    'a disconnect stops the singleton timer');
  // ③c-5 / P1-C2: the sample owner is the bound HANDLE (a same-id fresh
  // runtime is a new owner); the name is the focus's whenever in Aggregate.
  assert.match(source, /<SystemStatus[^/]*owner=\{scopeRuntime\} tag=\{sysOwnerName\}/u, 'owner = the bound handle; the name = the Aggregate focus s, always');
  assert.match(source, /const sysOwnerName = \$derived\(connMode === 'aggregate' && serverCurId \? \(serverList\.find\(\(s\) => s\.id === serverCurId\)\?\.name \?\? serverCurId\) : null\);/u,
    'not the >1 tag rule: one included member is still named (orchestrator 02:28)');
  // Desktop: exact sidebar column and exact reservation, never a main footer.
  assert.match(source, /\.sys-sidebar \{[^}]*position: fixed[^}]*left: 46px[^}]*width: var\(--sidebar-w\)/u,
    'desktop strip is confined to the primary sidebar column');
  assert.match(source, /--sys-sidebar-h: 24px/u, 'one compact named height owns geometry');
  // The bar also carries the scratch terminal's toggle (#326, owner: "可以把
  // 它放到我们的系统状态栏里"), desktop only, sized from the shared control
  // tokens so the bar reserves room instead of clipping it — and so a touch
  // device on the DESKTOP layout still gets a 44px target.
  assert.match(source, /<aside class="sys-sidebar compact-tools"[\s\S]{0,400}\{#if !layout\.phone\}\s*\n\s*<button\s*\n\s*class="sys-scratch"/u,
    'the control sits beside the readings, in the one status bar');
  const ctl = source.slice(source.indexOf('class="sys-scratch"'), source.indexOf('><Icon name="terminal" size={14} /></button>'));
  assert.match(ctl, /aria-label=\{t\('scratchTitle'\)\}/u);
  assert.match(ctl, /aria-pressed=\{scratchOpen\}/u, 'the toggle states whether the panel is open');
  assert.match(ctl, /use:hoverInfo=\{\(\) => \{ const key = shortcutsOn \? shortcuts\.get\('toggleScratch'\) : ''/u,
    'the hover card still names it and its shortcut');
  assert.match(source, /--sys-ctl: 20px;/u, 'a mouse target that fits the 24px bar');
  // The bar and its control NEVER grow, on any pointer type (owner,
  // 2026-10-10: "现在把那一栏整体撑得特别高…需要维持得小一点"). #326 let a
  // coarse pointer take the control to --control-height and grew the bar with
  // it, so a desktop that merely REPORTS coarse — a touchscreen laptop in the
  // desktop layout, a trackpad answering coarse — showed a 48px strip to a
  // user holding a mouse. The control is rendered only where the layout says
  // there is no touch user, so what a coarse pointer gets is a bigger HIT
  // AREA, bounded by the bar's own box.
  // The one named exception (board #103, leader note 13 by the owner's delegation; #102 round 6 before
  // it): a SHOWN server name takes a row of its own, on every layout, so the bar is 48 px in Aggregate with
  // a name, desktop included. It is the same variable's ONE second value, set only by the strip's own row
  // count; Single (no name) keeps the 24 px bar.
  const heights = [...source.matchAll(/([^{}\n]*)\{[^{}]*--sys-sidebar-h: ([^;]+);/gu)].map((m) => [m[1]!.trim(), m[2]]);
  assert.deepEqual(heights.map(([, v]) => v), ['24px', 'calc(2 * 24px)'], 'one bar height, and one second value');
  assert.equal(heights[1]![0], 'main.sys-two-rows', 'the second value, on every layout');
  assert.match(source, /class:sys-two-rows=\{sysRows === 2\}/u, 'set by the strip\u2019s own row count, nothing else');
  assert.match(source, /<SystemStatus[\s\S]{0,300}?tag=\{sysOwnerName\} bind:rows=\{sysRows\} \/>/u, 'which the strip reports');
  assert.equal((source.match(/--sys-ctl: /gu) ?? []).length, 1, 'and one of the control size');
  const coarse = [...source.matchAll(/@media \(any-pointer: coarse\) \{([\s\S]*?)\n  \}/gu)].map((m) => m[1] ?? '');
  assert.equal(coarse.length, 1, 'the one coarse block this file has (the scan must keep finding it)');
  for (const block of coarse) {
    assert.doesNotMatch(block, /--sys-ctl|--sys-sidebar-h|main\.with-rail/u,
      'no pointer type resizes the bar or its control');
    assert.match(block, /\.sys-scratch::after \{[^}]*position: absolute;[^}]*inset: -2px -6px;/u,
      'a coarse pointer gets the hit area instead, inside the bar: 2px of its padding, 6px of dead space sideways');
  }
  assert.match(source, /\.sys-scratch \{[^}]*position: relative;/u, 'which needs the control to be the offset parent');
  assert.match(source, /\.sys-scratch \{[^}]*width: var\(--sys-ctl\); height: var\(--sys-ctl\)/u, 'one token sizes both');
  // The paint is gone at rest and appears for hover and press only (owner,
  // 2026-10-10: "那个背景不用一直显示，就是我鼠标移上去，或者我点击的时候能
  // 看到的形状"), in the icon-only family's own two states (.icon-btn).
  assert.match(source, /\.sys-scratch \{[^}]*background: none;/u, 'no background at rest');
  assert.match(source, /\.sys-scratch:hover \{ color: var\(--text\); background: var\(--surface2\); \}/u, 'hover wash');
  assert.match(source, /\.sys-scratch:active \{ color: var\(--accent\); background: var\(--accent-bg\); \}/u, 'press wash');
  assert.match(source, /\.sys-scratch\.open \{ color: var\(--accent\); \}/u,
    'and an OPEN panel is ink only — a wash would be a background showing all the time');
  // #337: a 20px square with --control-radius (12) IS a circle, which the
  // owner stopped in #218/#219. The corner comes from the PAINT token and the
  // bar wears the existing dense-group setter that scales it to 5px — no raw
  // px, same family as the Files toolbar's 20px squares.
  assert.match(source, /<aside class="sys-sidebar compact-tools"/u, 'the bar is a dense tool group');
  assert.match(source, /\.sys-scratch \{[^}]*border-radius: var\(--control-paint-radius\)/u,
    'the control takes the dense paint corner, never a field radius');
  assert.doesNotMatch(source.slice(source.indexOf('.sys-scratch {'), source.indexOf('.sys-scratch:hover')),
    /border-radius: (?:var\(--control-radius\)|var\(--ui-radius-control\)|\d+px|50%)/u,
    'and no field corner, literal or circle');
  assert.match(source, /\.with-rail :global\(\.sidebar\),\s*\.with-rail \.term-side,\s*\.with-rail :global\(\.files-left\),\s*\.with-rail \.page-layer > :global\(\.files\.strip-over\) \{[^}]*padding-bottom: var\(--sys-sidebar-h\)/u,
    'every desktop primary sidebar reserves the exact strip height, and so does the Files page when its content fills the strip\u2019s corner (#434)');
  // Touch: hidden at rest, shown only with the shared drawer's real OPEN
  // class, identical width/z-layer, and the open drawer reserves safe-area
  // inclusive bottom space so its final row stays reachable.
  assert.match(source, /\.touch-layout \.sys-sidebar \{[^}]*display: none[^}]*left: 0[^}]*width: min\(300px, 86vw\)[^}]*z-index: 27/u,
    'phone strip is parked and shares the drawer geometry');
  assert.match(source, /\.touch-layout:has\(:global\(\.page-layer:not\(\.hidden\) \.side-sheet\.open\)\) \.sys-sidebar \{ display: flex; \}/u,
    'an actually open shared drawer reveals it');
  assert.match(source, /\.touch-layout:has\(:global\(\.page-layer:not\(\.hidden\) \.side-sheet\.open\)\) :global\(\.side-sheet\.open\) \{[^}]*padding-bottom: calc\(var\(--sys-sidebar-h\) \+ var\(--sab\)\)/u,
    'the open drawer reserves status plus safe area');
  assert.ok(!/sys-footer/u.test(source), 'the retired full-width footer cannot regrow');
});

test('a typed address ends the running reconnect loop before it connects (review 2026-09-03)', async () => {
  // onAddress is a NEW intent. Without cancel() first, the machine's next
  // attempt raced this socket; ws.ts superseded the loser, whose 'connection
  // timeout' then marked a reachable address unreachable for two minutes.
  // Since board 315 the order lives in server-switch.ts connectAddress.
  const mod = await readFile(new URL('./lib/app/server-switch.ts', import.meta.url), 'utf8');
  // Since reviewer P1-A on cc45d7d1 the CURRENT runtime redials it itself:
  // no shared socket to disconnect first, and no token passed in.
  assert.match(mod, /function connectAddress\(address: string\)[\s\S]*?const intent = \+\+seq;[\s\S]*?const owner = d\.claim\(\);[\s\S]*?d\.stopReconnect\(\);\s*begin\(\);\s*return d\.redial\(address, mine, owner\)\.then\(/u,
    'claim → cancel → redial, handing the dial THIS attempt s ownership (reviewer P1-2 on 341554b3); the window held for the dial (P1-B on e0dafe3c)');
  assert.match(mod, /\(\) => \{\s*if \(mine\(\)\) d\.startReconnect\(\);\s*return false;\s*\},\s*\)\.finally\(end\);/u, 'and released after addressUp or the loop restart — the caller s completion');
  assert.doesNotMatch(mod.match(/function connectAddress\(address: string\)[\s\S]*?\n  \}/u)?.[0] ?? '', /d\.disconnect\(\)|d\.connect\(/u,
    'an address change never touches the switch s candidate');
});

test('the back-gesture history dance is the phone’s; a desktop browser keeps its Back (2026-09-03)', () => {
  // The seed + re-push + popstate router protect the PHONE's back gesture
  // (app-shell.md). On a desktop browser there is no gesture, and the same
  // dance swallowed the browser's Back for good. The Android app owns Back in
  // EITHER layout (board #124, leader note 11): an unfolded inner screen draws
  // the desktop layout and still has the system Back gesture.
  assert.match(source, /const ownsBack = \$derived\(isAndroid \|\| layout\.phone\);/u);
  assert.match(source, /function navPush\(\) \{\s*if \(!ownsBack \|\| !router\) return 0;\s*history\.pushState\(\{ app: true \}, ''\);\s*return router;\s*\}/u);
  // An entry is spent only by the router that pushed it (#124 note 30): a live switch removes the router.
  assert.match(source, /const spendable = \(pushed\) => !!pushed && pushed === router;/u);
  assert.match(source, /if \(spendable\(prefsPushed\)\) history\.back\(\);/u);
  assert.match(source, /\$effect\(\(\) => \{\s*if \(!ownsBack\) return;[^]*?window\.addEventListener\('popstate', handler\);/u,
    'the popstate router installs only where Back is the app\'s, and re-evaluates when that changes');
  // A caller only spends an entry it really pushed.
  assert.match(source, /prefsPushed = navPush\(\);/u);
  assert.doesNotMatch(source, /navPush\(\); prefsPushed = true;/u);
});

test('navigation is reachable by keyboard: no nav item opts out of the Tab order (2026-09-03)', () => {
  // Rail icons, the server control, the tab bar and the gear were all
  // tabindex="-1" — the whole navigation was unreachable by keyboard, with no
  // documented reason. The focus ring is the global button:focus-visible.
  const nav = source.match(/<nav class="topbar">[^]*?<\/nav>|<nav\s+class="rail"[^]*?<\/nav>|<nav class="tabbar"[^>]*>[^]*?<\/nav>/gu) ?? [];
  assert.equal(nav.length, 3, 'top bar, rail and tab bar are all present');
  for (const n of nav) assert.doesNotMatch(n, /tabindex="-1"/u, 'a nav item must stay in the Tab order');
  // The current page is announced, not only coloured.
  assert.match(source, /class="rail-btn"[^]*?aria-current=\{page === slot \? 'page' : undefined\}/u);
  assert.match(source, /class:active=\{page === 'terminal'\} aria-current=\{page === 'terminal' \? 'page' : undefined\}/u);
  const style = source.match(/<style>[^]*<\/style>/u)?.[0] ?? '';
  assert.doesNotMatch(style, /\.(?:rail-btn|tabbar button|gear-btn)[^{]*\{[^}]*outline:\s*none/u, 'the ring must not be switched off');
});

test('the server registry has an entry on the touch layout (2026-09-03)', () => {
  assert.match(source, /onServers=\{connected && layout\.phone \? toggleServerMenu : null\}/u,
    'Settings gets the opener only where the rail (and its switcher) does not exist');
  // Board #319 (owner 2026-10-08): the row, the hover card and the switch
  // panel name the current server as its registry row does — one derived.
  assert.match(source, /const serverName = \$derived\(\s*currentServerName\(serverList, serverCurId, serverInfo, activeAddress\),/u,
    'the current server is named by its saved entry, the same name the list shows');
  assert.doesNotMatch(source, /serverInfo\.hostname \|\| hostLabel\(activeAddress\)/u, 'the hostname-first name cannot regrow');
  assert.match(source, /currentName: \(\) => serverName,/u, 'the switch panel\'s "Back to" uses the same name');
  // The popover's outside-dismissal spares whichever control opened it.
  assert.match(source, /serverMenuTrigger\?\.contains\?\.\(e\.target\)/u);
  assert.doesNotMatch(source, /closest\?\.\('\.server-menu, \.rail-server'\)/u);
});

test('the connect card is a raised surface, never canvas-on-canvas (owner, 2026-09-05)', async () => {
  // "应用第一次启动的时候，选项的卡片后面没有阴影" — the card painted itself
  // var(--bg) on the var(--bg) page, and dark mode's black drop shadow is
  // invisible on the near-black canvas, so the first screen read as a flat
  // outline. Dark elevation in this app comes from SURFACE LIFT (app.css:
  // "surface elevation — not from repainting"), the dialect every card
  // (.acard and friends) already wears; the drop shadow stays for the light
  // theme, where it does read.
  const settings = await readFile(new URL('./lib/app/Settings.svelte', import.meta.url), 'utf8');
  const card = settings.match(/\.card \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(card, /background: var\(--surface\);/u, 'the card lifts off the canvas');
  assert.doesNotMatch(card, /background: var\(--bg\);/u, 'canvas-on-canvas cannot regrow');
  assert.match(card, /box-shadow: 0 8px 32px/u, 'the drop shadow stays for the light theme');
});

test('the rail explains itself with the one hover card, and no native title beside it (motion.md §1.16, board #86)', () => {
  // A page icon: its name + its shortcut (read live from the bindings). The
  // switcher: the current server, its address and state. aria-labels stay —
  // the card is pointer-only, the label is for everyone.
  assert.match(rail, /aria-label=\{t\(RAIL_ITEMS\[slot\]\.label\)\}\s*use:hoverInfo=\{\(\) => railInfo\(slot\)\}/u);
  assert.match(rail, /aria-label=\{t\('serversTitle'\)\}\s*use:hoverInfo=\{serverCardInfo\}/u);
  assert.doesNotMatch(rail, /title=/u, 'no native title on the rail — the card took over');
  assert.match(source, /function railInfo\(slot\) \{[\s\S]*?shortcuts\.get\(RAIL_SHORTCUT\[slot\]\)[\s\S]*?note: key \? shortcutLabel\(key\) : undefined/u);
  assert.match(source, /function serverCardInfo\(\) \{[\s\S]*?title: serverName,[\s\S]*?serverInfo\.hostname !== serverName[\s\S]*?label: t\('hostname'\), value: serverInfo\.hostname[\s\S]*?label: t\('address'\), value: activeAddress/u);
  // The gear and the split toggle: name on the card, label for the reader.
  assert.match(source, /class="gear-btn"[^>]*aria-label=\{t\('settings'\)\} use:hoverInfo=\{\(\) => \(\{ title: t\('settings'\) \}\)\}/u);
  assert.match(source, /class="split-toggle state-ctl"[^>]*aria-label=\{t\('split'\)\} use:hoverInfo=\{\(\) => \(\{ title: t\('split'\) \}\)\}/u);
  assert.doesNotMatch(source, /class="(?:gear-btn|split-toggle state-ctl)"[^>]*title=/u);
});

test('the rail keeps the ONE travelling highlight; the tab bar is foreground-only (motion.md §1.14, owner 2026-09-05)', () => {
  // The phone bar's wash was retired the day after it arrived (owner,
  // 2026-09-05: "保持没有背景色，只有前景色的一个高亮样式…没有选中灰色 选中后
  // 前景有颜色" — the WeChat/Alipay dialect; its first paint also differed
  // from the post-tap state). Selection on the tab bar is the ink cross-fade
  // alone: grey at rest, accent when chosen, no background. The desktop rail
  // keeps the travelling wash (board #86).
  assert.match(tabbar, /^<nav class="tabbar" inert=\{!!switching\}>/u, 'no slideIndicator on the tab bar');
  assert.ok(!tabbar.includes('slide-pill'), 'no pill inside the tab bar');
  assert.ok(!source.includes('slide-ind'), 'no bar indicator anywhere in the shell');
  assert.match(rail, /use:slideIndicator=\{\{ key: page, active: '\.rail-btn\.active', hidden: !!railDrag \}\}/u,
    'the rail hides the marker while an icon is being dragged (slots are mid-transform) and re-measures on release');
  assert.match(rail, /<span class="slide-pill soft" aria-hidden="true"><\/span>/u);
  const style = source.match(/<style>[^]*<\/style>/u)?.[0] ?? '';
  // The buttons keep only their ink; on the tab bar the ink IS the state.
  assert.match(style, /\.rail-btn\.active \{ color: var\(--accent\); \}/u);
  assert.match(style, /\.tabbar button\.active \{ color: var\(--accent\); \}/u);
  assert.match(style, /\.tabbar button \{[^}]*color: var\(--text3\);/u, 'unchosen tabs rest grey');
  assert.doesNotMatch(style, /\.tabbar[^{]*\{[^}]*\.slide-pill/u);
  // The atom's look lives in app.css; App only positions it.
  assert.doesNotMatch(style, /\.slide-pill[^{]*\{[^}]*(background|width|height|transition)/u);
});

test('a second click on the active rail tab hands the page a reselect — the Hub expands its sidebar (board #199)', () => {
  // Owner 2026-09-14: "我应该在左侧的选项卡已经选中二次再点击的时候，也是自动帮我展开侧边栏".
  // switchTab returns when target === page; the rail used to swallow the click.
  assert.match(source, /function railActivate\(slot\) \{[\s\S]*?if \(slot === page\) \{ view\.jumpedFrom = null; \(\(storageHeld \? null : view\.pageReselect\[slot\]\) \?\? shellReselect\[slot\]\)\?\.\(\); return; \}/u);
  assert.match(viewSource, /pageReselect: Record<string, \(\(\) => void\) \| undefined> = \{\};/u);
  assert.match(source, /onReselect=\{\(fn\) => \{ v\.pageReselect\.hub = fn; \}\}/u, 'the Hub registers its reselect like its back chain');
});

test('one shell-wide sidebar state: the Terminal page and the system status follow the Hub\'s collapse; reselect opens it on every page (board #200)', async () => {
  // Owner 2026-09-14: "左侧边栏收起的时候，底下的系统状态显示也要收起，而且这个折叠收起在不同的
  // 页面是同步的，不然我点击chat terminal board，展开状态不一致".
  assert.match(source, /const shellSideCollapsed = \$derived\(shell && !layout\.phone && appPrefs\.sidebarCollapsed\);/u);
  assert.match(source, /<main class:with-rail=\{[^}]+\} class:touch-layout=\{[^}]+\} class:side-collapsed=\{shellSideCollapsed\} class:side-page=\{pageHasSidebar\}/u);
  // ③a-4: the shell's toggle is the fallback for a page no tree registered.
  // #123: below the compact width the Terminal's reselect drives its sheet (toggleTermSide).
  assert.match(source, /const toggleShellSide = \(\) => appPrefs\.setSidebarCollapsed\(!appPrefs\.sidebarCollapsed\);[\s\S]{0,800}?const toggleTermSide = \(\) => \{ if \(narrowVp\) sessListOpen = !sessListOpen; else toggleShellSide\(\); \};[\s\S]{0,200}?const shellReselect = \{ terminal: toggleTermSide, board: toggleShellSide \};/u, '#199 on every page, a toggle since #201');
  assert.match(source, /<Board session=\{v\.filesSession\} guardPage="board" visible=\{shown && page === 'board'\} sideCollapsed=\{shellSideCollapsed\}/u);
  // The Terminal page's track is the Hub's technique: factor, gate, pin, hidden at rest.
  assert.match(source, /const unpin = pinTrack\(termSideEl, 'end'\);\s*\n\s*void moveTrack\(termPageEl, '--side-open', collapsed \? 1 : 0\)\.then\(unpin\);/u);
  assert.match(source, /\.page-layer\.term-page:global\(\.moving\) \{ transition: --side-open var\(--t-move\) ease-out; \}/u);
  assert.match(source, /\.with-rail\.side-collapsed \.page-layer\.term-page \{ --side-open: 0; \}/u);
  assert.match(source, /\.with-rail\.side-collapsed \.page-layer\.term-page:not\(:global\(\.moving\)\) > \.term-side:not\(\.side-sheet\) \{ visibility: hidden; \}/u, 'the narrow sheet is the transient\'s, not the pref\'s (#123)');
  assert.match(source, /\.term-side:global\(\.pin-end\) \{ justify-self: end; \}/u);
  // The system status retracts with it, on the same tempo, unreachable at rest.
  const sys = source.match(/\.with-rail\.side-collapsed \.sys-sidebar \{([^}]+)\}/u)?.[1] ?? '';
  assert.match(sys, /width: 0; padding-inline: 0;[^;]*; visibility: hidden;/u);
  assert.match(sys, /transition: width var\(--t-move\) ease-out, padding var\(--t-move\) ease-out, visibility 0s linear var\(--t-move\);/u);
  // The factor is registered once, in app.css.
  const css = await readFile(new URL('./app.css', import.meta.url), 'utf8');
  assert.equal([...css.matchAll(/@property --side-open \{/gu)].length, 1);
  assert.match(css, /@property --side-open \{ syntax: '<number>'; inherits: false; initial-value: 1; \}/u);
});

test('THE sidebar toggle is one fixed shell node at the content area\'s top-left, on every desktop page (boards #202 → #217)', async () => {
  // #202 (owner 2026-09-14): the Hub's riding node slid ~190px from under the
  // pointer, so the control moved to the rail. #217 (owner 2026-09-20, two
  // reference frames: "折叠按钮放到侧边栏上吧，类似这个设计我觉得挺好的"): back to the
  // sidebar — at its head row's LEFT end, where the collapsing track (it
  // shrinks from the right, content pinned left) never moves it; collapsed,
  // the same square at the same screen point leads the page head.
  const rail = source.match(/<nav\s+class="rail"[\s\S]*?<\/nav>/u)?.[0] ?? '';
  assert.doesNotMatch(rail, /CommandButton|panel-left|rail-head/u, 'the rail is brand + tabs again; no toggle, no head group, no rule');
  assert.match(source, /<span class="rail-brand brand-mark"[^>]*><\/span>\s*\n\s*\{#each railSlots as slot \(slot\)\}/u, 'the brand is followed by the tabs');
  assert.match(source, /<\/nav>\s*\n(?:\s*<!--[\s\S]*?-->\s*\n)?\s*\{#if pageHasSidebar && !switching\}\s*<div class="shell-side-toggle">\s*<CommandButton variant="icon" iconOnly icon=\{shellSideShown \? 'chevron-left' : 'menu'\} expanded=\{shellSideShown\} inside\s+label=\{shellSideShown \? t\('hubSidebarCollapse'\) : t\('hubSidebarExpand'\)\}\s+onclick=\{toggleShellSidebar\} \/>\s*<\/div>\s*\{\/if\}\s*\{\/if\}/u,
    'rendered once, beside the rail, under the desktop-connected guard AND only on a page that has the sidebar (#219); since #127 the bare icon command in both states (owner, 2026-11-14 17:41: "和手机模式一样三个横线就可以…展开以后 折叠的按钮不要背景色了"), and since #128 the three lines to expand, the left chevron to collapse (owner, 18:41: "展开后 应该按钮变为向左收起的按钮 不应该是三个横杠了")');
  // #219 (owner: "files页面里，多显示了折叠左侧边栏的按钮，还有设置这些页面也都没兼容好"):
  // Files, Settings and Agents have no primary sidebar — no toggle, no head room.
  assert.match(source, /const SIDEBAR_PAGES = new Set\(\['hub', 'terminal', 'board'\]\);\s*\n\s*const pageHasSidebar = \$derived\(SIDEBAR_PAGES\.has\(page\)\);/u);
  assert.match(source, /class:side-collapsed=\{shellSideCollapsed\} class:side-page=\{pageHasSidebar\}/u,
    'the collapsed state stays app-wide (#200); which page is on screen is a second class');
  assert.equal([...source.matchAll(/<div class="shell-side-toggle">/gu)].length, 1, 'ONE node — never one per state or per page');
  assert.doesNotMatch(source, /panel-left/u, 'the drawn panel glyph is gone whole (#127)');
  // #123: the icon says what is SHOWN, the page's sheet below the compact width.
  assert.match(source, /const shellSideShown = \$derived\(!narrowVp \? !appPrefs\.sidebarCollapsed/u);
  assert.match(source, /function toggleShellSidebar\(\) \{\s*\n\s*\(\(storageHeld \? null : view\.pageReselect\[page\]\) \?\? shellReselect\[page\] \?\? toggleShellSide\)\(\);/u,
    'the same act as a reselect: the page\'s delegate, else the shared state');
  const style = source.match(/<style>[\s\S]*<\/style>/u)?.[0] ?? '';
  const seat = style.match(/\.shell-side-toggle \{([^}]*)\}/u)?.[1] ?? '';
  assert.match(seat, /position: fixed/u, 'fixed: neither the track nor a page scroll moves it');
  assert.match(seat, /left: calc\(46px \+ var\(--side-toggle-x\)\)/u, 'the rail\'s width in, one inset');
  assert.match(seat, /top: calc\(var\(--sat\) \+ \(var\(--page-head-h\) - var\(--control-height\)\) \/ 2\)/u, 'centred on the page-head row, under the status bar (#332)');
  assert.doesNotMatch(seat, /--side-open|transition/u, 'it does NOT ride the partition (#197)');
  assert.match(style, /\.rail-brand \{ width: 26px; height: 26px; border-radius: var\(--ui-radius-control\); margin-bottom: 8px; flex: none; \}/u, 'the brand spaces itself again (#215\'s head group is gone whole)');
  assert.doesNotMatch(style, /rail-head/u);

  // The rows it joins make room for it — ONE rule set in app.css, keyed on the shell state.
  const css = await readFile(new URL('./app.css', import.meta.url), 'utf8');
  assert.match(css, /--side-toggle-x: 8px;/u);
  const row = css.match(/\.with-rail:not\(\.side-collapsed\) \.side-toggle-row \{([^}]*)\}/u)?.[1] ?? '';
  assert.match(row, /min-height: var\(--page-head-h\)/u, 'the sidebar\'s first head is the page-head row');
  assert.match(row, /margin-top: calc\(-1 \* var\(--side-toggle-x\)\)/u, 'absorbing the scroller\'s 8px so the text centre is the page head\'s');
  assert.match(row, /padding-left: calc\(var\(--side-toggle-x\) \+ var\(--control-height\)\)/u, 'text starts 8px after the square, like the collapsed title');
  assert.match(css, /\.with-rail\.side-page\.side-collapsed \.page-head \{ padding-left: calc\(var\(--side-toggle-x\) \* 2 \+ var\(--control-height\)\); \}/u,
    'the page head makes room only on a sidebar page (#219)');
  assert.doesNotMatch(css, /\.with-rail\.side-collapsed \.page-head \{/u);
  assert.match(css, /\.with-rail\.side-page \.page-head \{ transition: padding-left var\(--t-move\) ease-out; \}/u, 'the title slides with the track, never jumps');
  // Every desktop sidebar's first head is the ONE ui/SideHead, which wears the class (board #164;
  // old: each sidebar's own markup, Terminal's inside Projects' section).
  // #165: while the toggle stands on it (Terminal's open search joins its own row instead).
  assert.match(await readFile(new URL('./lib/ui/SideHead.svelte', import.meta.url), 'utf8'), /class="side-h side-head" class:side-toggle-row=\{joined\}/u);
  for (const file of ['./lib/hub/Sidebar.svelte', './lib/hub/Board.svelte', './lib/sessions/Sessions.svelte'] as const) {
    assert.match(await readFile(new URL(file, import.meta.url), 'utf8'), /<SideHead title=/u, `${file} makes room in its head row`);
  }
});

test('the phone tab bar hides for Files\' reading mode through one signal, gated on the visible page (board #226)', () => {
  // Owner 2026-09-20: reading mode takes the whole screen; the bottom bar goes
  // the way it goes for the keyboard — a cut — from one explicit prop, never a
  // second class writer on <html>.
  assert.match(source, /onimmersive=\{\(on\) => v\.filesImmersive = on\}/u, 'Files reports, App mirrors');
  assert.match(source, /class:immersive=\{view\.filesImmersive && page === 'files'\}/u, 'only while Files is the page on screen');
  assert.match(source, /\.immersive \.tabbar \{ display: none; \}/u);
  assert.match(source, /:global\(html\.keyboard-open\) \.tabbar \{ display: none; \}/u, 'the keyboard hide it sits beside');
});

test('every connect path runs the one server handshake, which loads backends_list (board #253)', () => {
  // The boot path (a page load with a saved token, the most common connect)
  // called probeHub alone, so the backend list was never loaded and the Agents
  // editor hid the queue/steer field on the live app while the mount tests,
  // which serve the list directly, passed. Each place that marks the socket
  // connected must reach serverReady(), and nothing may probe or load
  // backends on its own beside it.
  const ready = source.match(/function serverReady\(runtime = scopeSwap\.bound\(\)\) \{([\s\S]*?)\n  \}/u)?.[1] ?? '';
  assert.match(ready, /runtime\.probeCaps\(/u, 'one probe, both questions');
  // Into the bound runtime's own catalog (board #335 ②b-3).
  assert.match(ready, /serverStates\.get\(runtime\)\?\.backends\.set\(caps\.backends\);/u);
  const sites = [...source.matchAll(/connected = true;/gu)].map((m) => m.index!);
  assert.equal(sites.length, 3, 'boot, reconnect success, manual connect');
  for (const at of sites) {
    const rest = source.slice(at);
    const nextFn = rest.search(/\n  (?:async )?function /u);
    const body = nextFn < 0 ? rest : rest.slice(0, nextFn);
    assert.match(body, /serverReady\(\);/u, `the connect path at offset ${at} runs the handshake`);
  }
  const outside = source.replace(/function serverReady\(runtime = scopeSwap\.bound\(\)\) \{[\s\S]*?\n  \}/u, '');
  assert.doesNotMatch(outside, /probeCaps\(/u, 'no path does half the handshake');
});

test('a connect lands on the default page, Chat — never a hard-coded Terminal (#333)', () => {
  // The same-server branch of the one connect path (board #335 ②b-4).
  const connected = source.match(/function onConnected\(switched = false\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.ok(connected, 'onConnected found');
  assert.match(connected, /page = defaultPage\(\);/u);
  assert.doesNotMatch(connected, /page = 'terminal'/u);
  // The one hubless fallback stays: Chat on a server without the Hub becomes Terminal.
  assert.match(source, /if \(\(page === 'hub' \|\| page === 'agents' \|\| page === 'board'\) && view\.hubState\.probed && !view\.hubState\.available\) page = 'terminal';/u);
});

test('the fixed rail and the sidebar toggle start under the Android status bar (#332)', () => {
  // `main` pads in-flow content by --sat; a position: fixed element is not
  // in that flow, so each one adds the inset itself. 0 on a desktop.
  const style = source.match(/<style>[\s\S]*<\/style>/u)?.[0] ?? '';
  const rail = style.match(/\n  \.rail \{([^}]*)\}/u)?.[1] ?? '';
  assert.match(rail, /position: fixed;/u);
  assert.match(rail, /left: 0; top: var\(--sat\); bottom: 0;/u, 'the rail starts under the status bar');
  const seat = style.match(/\.shell-side-toggle \{([^}]*)\}/u)?.[1] ?? '';
  assert.match(seat, /var\(--sat\)/u, 'and so does the collapse button');
  assert.match(style, /main \{[\s\S]*?padding-top: var\(--sat\);/u, 'in-flow content keeps main\'s one inset');
});

test('a project rename moves only the references of the server that renamed it (reviewer P1 on the b3 binding range)', () => {
  // The Hub names its own server on the event, from its scope; App does not
  // fill in whichever server is bound, and an event naming none moves nothing.
  const handler = source.match(/const onRenamed = \(e\) => \{([\s\S]*?)\n    \};/u)?.[1] ?? '';
  assert.match(handler, /const \{ serverId, from, to \} = e\.detail \?\? \{\};/u);
  assert.match(handler, /if \(!serverId \|\| !from/u, 'no server named, nothing moves');
  assert.match(handler, /const rename = \{ serverId, from, to \};/u);
  assert.doesNotMatch(handler, /navServerId\(\)/u, 'never the bound server s id');
});

test('a reconnect is announced for ONE server, named (board #335 ②b-4, reviewer P2 on the b3 binding range)', () => {
  assert.equal([...source.matchAll(/'ws-reconnected'/gu)].length, 1, 'one place announces it');
  assert.match(source, /function announceReconnected\(runtime = bound\(\)\) \{\s*const id = runtime\?\.id;\s*if \(id\) window\.dispatchEvent\(new CustomEvent\('ws-reconnected', \{ detail: \{ serverId: id \} \}\)\);/u,
    'naming the bound runtime, and never with no server');
});

test('Aggregate focus moves between connected members without a teardown (#335 ③b-2, D2)', () => {
  const fn = source.match(/function focusMember\(id\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  assert.match(fn, /if \(readMode\(localStorage\) !== 'aggregate' \|\| migrationBlocked \|\| switching \|\| serverSwitch\.guarding\) return false;/u);
  assert.match(fn, /!next\.connection\.isConnected\(\)/u, 'a member that is not connected is not a focus change (orchestrator 02:28)');
  // One commit (reviewer P1-3 on 99566068): storage (CURRENT last) or
  // nothing; then the window's old attempts go stale; then the front.
  assert.match(fn, /focusServer\(localStorage, id\)[\s\S]*?catch \{[\s\S]*?return 'failed';\s*\}\s*serverSwitch\.supersede\(\);\s*activations\.claim\(\);\s*(?:\/\/[^\n]*\n\s*)*retireChosen\(\);\s*scopeSwap\.refocus\(next\);\s*aggregate\.handOver\(next\);\s*aggregate\.adopt\(left, left\.connection\.isConnected\(\)\);/u,
    'commit, then make the old focus s window work stale, then the front and the set');
  assert.doesNotMatch(fn, /activations\.endAll\(\)/u, 'members keep their own reconnects');
  assert.doesNotMatch(fn, /swap\(|dial\(|confirmLeave|ends\.end|fleet\.drop/u, 'nothing is torn down, dialled or asked');
  // ③b-3: an excluded server the person picks is included as the switch begins.
  // ③b (orchestrator 03:23; reviewer P1-1 on 99566068): Aggregate never
  // falls back to the replacing switch for a saved server.
  assert.match(source, /if \(connMode === 'aggregate' && scopeSwap\.bound\(\)\) \{ chooseMember\(target\); return; \}\s*void switchTo\(target\);/u, 'Single: the ordinary switch');
  // #458: a picker's row is a choice (chooseMember); a union or bell row's refusal stays (refuseMember).
  // #458 review on d18cd450: the focus commit retires a pending choice, whatever entry led there.
  assert.match(source, /c\.publishing\(\);\s*provisional\.delete\(runtime\);\s*(?:\/\/[^\n]*\n\s*)*if \(!m\.keep && scopeSwap\.bound\(\) !== runtime\) retireChosen\(\);/u);
  assert.match(source, /eligible: \(address, token\) => \(bound\(\) === runtime \? 'ok' : refusedAttempts\.check\(runtime\.id, address, token\)\),/u, 'a member s loop is handed the hard rule (#458)');
  assert.match(source, /function doDisconnect\(\) \{\s*(?:\/\/[^\n]*\n\s*)*retireChosen\(\);/u, 'Disconnect ends a pending choice');
  assert.match(source, /const key = failed && st\.reason !== 'unreachable' && st\.reason !== 'elsewhere' \? failureKey\(st\) : '';\s*const why = key \? t\(key\) : '';/u, 'a storage stop, a refusal, an unknown refusal and an unrecognised login keep their own words, from the one failureKey (#502)');
  // #502 review P2-D: the connect card and the switch panel say a login error by its class, never its text.
  assert.match(source, /const loginKey = loginErrorKey\(result\.error\);\s*return loginKey \? t\(loginKey\) : String\(result\.error\?\.message/u, 'the connect card');
  assert.match(source, /<p class="config-error" role="alert">\{switching\.errorKey \? t\(switching\.errorKey\) : switching\.error\}<\/p>/u, 'the switch panel');
  for (const name of ['chooseMember', 'refuseMember', 'settleChosen']) {
    const pick = source.match(new RegExp(`function ${name}\\(\\w*\\) \\{[\\s\\S]*?\\n  \\}\\n`, 'u'))?.[0] ?? '';
    assert.ok(pick, name);
    assert.doesNotMatch(pick, /switchTo\(|walkLeave\(|swap\(/u, `${name}: a pick that is not a focus move replaces nothing`);
  }
});

test('the mode and the include switches go through App s two changes, each walking what it destroys (#335 ③b-3)', () => {
  const mode = source.match(/async function setConnectionMode\(next\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  assert.match(mode, /if \(next === 'single'\) \{\s*for \(const member of aggregate\.runtimes\(\)\) \{\s*if \(!\(await serverSwitch\.guard\(\(\) => walkLeave\(member\)\)\)\) return;/u,
    'to Single: every member s tree is asked, and any keep-editing changes nothing');
  assert.ok(mode.indexOf('walkLeave(') < mode.indexOf('writeMode('), 'ask, then write');
  const inc = source.match(/async function setIncluded\(id, on\) \{[\s\S]*?\n  \}\n/u)?.[0] ?? '';
  assert.match(inc, /walkLeave\(member\)/u, 'a member s exclusion asks its tree');
  assert.match(inc, /walkLeave\(leaving\)[\s\S]*?focusMember\(next\.id\)/u, 'the focus is asked, then moved, before it is excluded');
  assert.ok(inc.indexOf('walkLeave(') < inc.indexOf('setExcluded('), 'ask, then write');
  assert.equal([...source.matchAll(/writeMode\(/gu)].length, 1, 'one writer of the mode');
  assert.equal([...source.matchAll(/\bsetExcluded\(/gu)].length, 1, 'ONE writer of the exclusions: a pick of an excluded row is an include through it (reviewer P1-1 on 3a0b4feb)');
  assert.match(source, /if \(excludedIds\.has\(target\.id\)\) \{ void setIncluded\(target\.id, true\)/u);
  // Deferred writes re-validate at commit (reviewer P1-4 on 3a0b4feb;
  // orchestrator 03:40): after EVERY await, before any write.
  assert.match(source, /function membershipOp\(\) \{\s*const owner = activations\.claim\(\);[\s\S]*?const valid = \(\) => owner\.current\(\) && !migrationBlocked && !switching\s*&& readMode\(localStorage\) === mode && loadServers\(localStorage\)[\s\S]*?=== saved;/u);
  assert.match(mode, /if \(!\(await serverSwitch\.guard\(\(\) => walkLeave\(member\)\)\)\) return;\s*if \(!op\.valid\(\)\) return;\s*\}\s*\}\s*if \(!op\.valid\(\)\) return;\s*try \{ writeMode\(/u, 'the mode: valid after each walk and right before the write');
  assert.match(inc, /walkLeave\(leaving\)\)\)\) return false;\s*if \(!op\.valid\(\)\) return false;\s*if \(focusMember\(next\.id\) !== true\) return false;/u, 'the focus exclusion: valid before the focus moves');
  assert.match(inc, /walkLeave\(member\)\)\)\) return false;\s*if \(!op\.valid\(\)\) return false;/u, 'a member exclusion: valid after its walk');
  assert.match(inc, /if \(member\) aggregate\.leave\(member\.id\);\s*\}\s*(?:\/\/[^\n]*\n\s*)*try \{\s*excludedIds = setExcluded\(/u, 'no await between the last check and the write');
  assert.match(inc, /catch \{[\s\S]*?undoFocus\(movedFrom\);[^\n]*\n\s*membershipError = t\('migrationBlockedNote'\);[\s\S]*?return false;/u, 'a moved focus goes back when the write fails, and the refusal is said after');
});

test('the Hub union s cross-server pick is a landing like the others: aimed at one tree, delivered through landingFor (#335 ③c-2)', () => {
  assert.match(source, /selectRequest=\{landingFor\(v\.hubSelectReq, runtime\)\}/u);
  assert.match(source, /function pickServerProject\(ref\) \{[\s\S]*?const moved = focusMember\(ref\.serverId\);\s*if \(moved !== true\) \{ refuseMember\(target\); return; \}[\s\S]*?v\.hubSelectReq = \{ serverId: ref\.serverId, session: ref\.session, n:/u,
    'focus first (D2, or stay with the row s state), then the landing on THAT tree s view');
  assert.match(source, /view\.hubSelectReq = null;/u, 'cleared with the other landings');
  assert.match(source, /const hubUnionFor = \$derived\(connMode === 'aggregate' \? \{[\s\S]*?runtimeOf: \(id\) =>/u, 'Single hands no union');
});

test('an absorbed member is orphaned at the fleet s own boundary, and asked only when the window can present it; the dismissal re-validates at commit (#335 ③b; reviewer R1/R2 on aed2f654, P1-A/P1-B/P2 on e0dafe3c)', () => {
  // R1: `end` is the fleet's synchronous hook on absorption; a published
  // member is detached THERE (aggregate.absorbed → orphan → deps.detach),
  // not by a later sync an effect runs. P1-A: the BOUND runtime too — its
  // identity ends at the same boundary (`focusAbsorbed`), never kept callable
  // because its tree is kept.
  assert.match(source, /end: \(runtime\) => \{\s*(?:\/\/[^\n]*\n\s*)*if \(runtime === scopeSwap\.bound\(\)\) \{\s*if \(!loadServers\(localStorage\)\.some\(\(s\) => s\.id === runtime\.id\)\) focusAbsorbed\(runtime\);\s*return undefined;\s*\}\s*if \(aggregate\.absorbed\(runtime\) \|\| aggregate\.holds\(runtime\)\) return undefined;\s*return ends\.end\(runtime\);\s*\}/u,
    'the bound runtime s identity ends here only when its entry is GONE (absorbed); a swap or mint replacing it leaves its end to the swap');
  assert.match(source, /detach\(runtime\) \{\s*forgetReconnector\(runtime\);\s*runtime\.detach\(\);\s*runtime\.connection\.disconnect\(\);/u, 'detach: refuse, close, stop the loop');
  // P1-A: the focus hands over to the canonical a member holds EXPLICITLY —
  // refocus, mirror, supersede + claim, the canonical out of the set as the
  // focus, the absorbed tree in as an orphan — or, with nobody to hand to,
  // the handle is detached and the activation that absorbed it binds.
  // P1-B on 4c7cd64c: the detach is the UNCONDITIONAL first step — before
  // any fallible I/O, before asking whether anyone can take the focus.
  const absorbed = source.match(/function focusAbsorbed\(leaving\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  const settle = source.match(/function settleHandover\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  const hand = source.match(/function handOverFocus\(leaving, to\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(absorbed, /^function focusAbsorbed\(leaving\) \{\s*(?:\/\/[^\n]*\n\s*)*leaving\.detach\(\);\s*leaving\.connection\.disconnect\(\);/u,
    'detach, close: first, unconditional — no alive() inference (reviewer P1-1 on 9c1f757c: who detached it says nothing about who completes the handover)');
  // P1-A on 4c7cd64c / P1-1, P1-2 on 9c1f757c: the handover is OWED work,
  // registered for EVERY committed disappearance and settled only on the
  // window s own turn, through the storage gate.
  assert.match(absorbed, /if \(owedHandover\?\.leaving !== leaving\) owedHandover = \{ leaving, to: absorbedInto\(localStorage, leaving\.id\) \};\s*(?:\/\/[^\n]*\n\s*)*scheduleAsk\(\);\s*\}$/u,
    'the fleet callback registers and schedules — it never publishes (no handOverFocus inside a dial s reconcile)');
  assert.doesNotMatch(absorbed, /handOverFocus|foldCurrent|mintCurrent|arriveOn/u, 'detach + register only');
  assert.match(settle, /const to = owedHandover\.to;\s*if \(!to \|\| currentServerId\(localStorage\) !== to\) \{ owedHandover = null; return true; \}/u,
    'X2 contract (orchestrator 15:52): VOID once a legitimate operation moved CURRENT off the survivor — never settled by activating whatever CURRENT names');
  assert.match(settle, /const gate = foldCurrent\(\);\s*if \(gate\.fold === 'blocked'\) return false;\s*if \(handOverFocus\(leaving, to\)\) return true;/u,
    'the publish passes the storage gate (P1-2): a blocked gate keeps tree, debt and detached handle for Retry; nothing refocuses past it');
  assert.match(settle, /const minted = mintFrom\(gate\);\s*if \(minted\.runtime\) arriveOn\(minted\);/u, 'nobody to hand to: the one road, from the gate already run');
  assert.match(source, /\.filter\(\(id\) => \(id !== current \|\| owedHandover\?\.to === id\) && id !== held\)/u, 'the bound runtime is never joined as a member of its own set; the owed canonical stays one');
  assert.match(settle, /if \(scopeSwap\.bound\(\) !== leaving\) \{ owedHandover = null; return true; \}/u, 'void once something else was bound');
  assert.match(settle, /if \(heldOffline\) \{ owedHandover = null; return true; \}/u, 'void once the person chose to stay');
  assert.match(settle, /if \(windowBusy\(\) \|\| migrationBlocked\) return false;/u, 'nothing settles under a window operation or a block');
  assert.match(hand, /^function handOverFocus\(leaving, to\) \{\s*const next = aggregate\.runtimes\(\)\.find\(\(r\) => r\.id === to && !aggregate\.orphan\(r\) && r\.connection\.isConnected\(\)\);/u,
    'the member handed to is published, not an orphan, and CONNECTED (X3: a tree is not a connection)');
  assert.match(hand, /if \(!next \|\| !scopeSwap\.refocus\(next\)\) return false;\s*(?:\/\/[^\n]*\n\s*)*const nv = viewOf\(next\);\s*nv\.termPane = null; nv\.splitLayout = 1; nv\.splitCells = \[\]; nv\.activeCellId = null;\s*fillViewFrom\(next, nv, \(\) => scopeSwap\.bound\(\) === next\);/u,
    'the handed-to tree adopts the moved record WHOLE — an explicit empty or single pane included — never only the non-empty fields (P1-NAV on 7e0f69de)');
  // P1-3 on 9c1f757c: an explicit terminated state, set before anything is
  // closed; no drain, no schedule, no ask after it. The scheduler is ONE
  // module (`app/window-drain.ts`, where the end→late-release→timer order is
  // pinned as a unit) and App holds ONE instance of it.
  assert.match(source, /onDestroy\(\(\) => \{\s*windowDrain\.end\(\);\s*owedHandover = null;\s*orphansToAsk\.clear\(\);/u, 'the root ends FIRST, then its resources are closed');
  assert.match(source, /function drainWindow\(\) \{\s*settleHandover\(\);\s*settleChosen\(\);\s*askOrphans\(\);\s*\}\s*const windowDrain = createWindowDrain\(drainWindow\);\s*const scheduleAsk = windowDrain\.schedule;/u, 'the handover is settled before an orphan is asked; the one scheduler decides when, and never after the end');
  assert.equal([...source.matchAll(/createWindowDrain\(/gu)].length, 1, 'one scheduler instance');
  assert.doesNotMatch(source, /\b(?:askTimer|windowLeases)\b|let ended\b/u, 'no second timer, lease count or ended flag beside the scheduler s');
  const steps = ['scopeSwap.refocus(next)', 'owedHandover = null', 'focusServer(localStorage, next.id)', 'serverSwitch.supersede()', 'serverSwitch.dismiss()', 'activations.claim()', 'aggregate.handOver(next)', 'aggregate.adopt(leaving, false)', 'background = aggregate.runtimes()', 'loadServerRegistry()', 'syncMembers()']
    .map((n) => { const i = hand.indexOf(n); assert.ok(i >= 0, `handOverFocus has ${n}`); return i; });
  assert.deepEqual([...steps].sort((a, b) => a - b), steps, 'bind, settle the debt (so the sync does not join over the canonical s own dial), mirror, supersede, hand over, adopt, publish the set, then follow the registry (whose sync orphans the adopted tree)');

  // The member set never ends a late answer of an orphan's (its wanted test
  // would otherwise drop the handed-over canonical, or leave the orphan).
  assert.match(membersSource, /if \(!h \|\| h\.runtime !== runtime\) return;\s*(?:\/\/[^\n]*\n\s*)*if \(h\.orphan\) return;\s*if \(!deps\.wanted\(id\)\) \{ leave\(id\); return; \}/u);
  // R2 / P1-B: the identity callback only REGISTERS the owed ask — the drain
  // is scheduled on its own turn, never inside the reconcile stack of the
  // dial that absorbed the member, and runs only when the window is free:
  // never over a switch, a walk, an address connect (`serverSwitch.busy`), an
  // activation or a candidate (`windowLeases`), a membership change, a block.
  assert.match(source, /orphaned\(runtime\) \{ orphansToAsk\.add\(runtime\); scheduleAsk\(\); \}/u);
  assert.match(source, /const windowBusy = \(\) => switching\?\.phase === 'connecting' \|\| serverSwitch\.busy \|\| windowDrain\.leases > 0 \|\| membershipBusy;/u, 'ONE definition of the window being busy (a FAILED switch s panel is a resting state, not an operation)');
  assert.match(source, /function askOrphans\(\) \{\s*(?:\/\/[^\n]*\n\s*)*if \(windowDrain\.ended \|\| askingOrphan \|\| windowBusy\(\) \|\| switching \|\| migrationBlocked\) return;/u, 'but no question is asked under its panel either, nor after the end');
  // P2: every window operation's end schedules it — the switch module's
  // (walk, switch, address connect), a lease's release, a membership op's
  // end, Retry unblocking.
  assert.match(source, /onidle: scheduleAsk,/u, 'a guard, switch or address connect ending asks what is owed');
  assert.match(source, /const leaseWindow = \(\) => windowDrain\.lease\(\);/u, 'a lease is the scheduler s (its release schedules the drain, once)');
  assert.equal([...source.matchAll(/finally \{ membershipBusy = false; scheduleAsk\(\); \}/gu)].length, 2, 'the mode change and the include switch');
  assert.match(source, /\$effect\(\(\) => \{ void migrationBlocked; untrack\(scheduleAsk\); \}\);/u, 'Retry unblocking asks what is owed');
  assert.match(source, /const release = leaseWindow\(\);\s*const c = chain \?\? newChain\(\);/u, 'an activation holds the window from its mint');
  assert.match(source, /void done\.finally\(release\);\s*return handle\(done\);/u, 'to its done');
  assert.match(switchSource, /const end = \(\) => \{ if \(--inflight === 0\) d\.onidle\?\.\(\); \};/u);
  assert.match(switchSource, /try \{ return await walk\(\); \} finally \{\s*guarding = false;\s*const waiting = idleWaiters;\s*idleWaiters = \[\];\s*for \(const go of waiting\) go\(\);\s*end\(\);\s*\}/u, 'a walk s end releases the window after its waiters');
  // And the dismissal is a deferred destruction like every membership change.
  const ask = source.match(/async function askOrphan\(runtime\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.match(ask, /const op = membershipOp\(\);\s*const leave = await serverSwitch\.guard\(\(\) => walkLeave\(runtime\)\);\s*if \(!aggregate\.orphan\(runtime\)\) return;[\s\S]*?if \(!op\.valid\(\)\) \{ orphansToAsk\.add\(runtime\); return; \}\s*if \(leave\) aggregate\.dismiss\(runtime\);/u,
    'owner, block and set re-checked at commit; a stale answer keeps the tree and re-owes the question');
  assert.equal([...source.matchAll(/aggregate\.dismiss\(/gu)].length, 1, 'one place lets an orphan go');
  assert.match(source, /ondismiss: \(id\) => \{[^\n]*!membershipFrozen\(\)\) void askOrphan\(r\); \}/u, 'the list s Dismiss is the same ask');
});

test('the bell s projection separates index-exists / runtime-eligible / reachable, and is the WINDOW s (#335 ③c-4; reviewer P1-C3 on 018d4fa5)', () => {
  const sources = source.slice(source.indexOf('const centreSources = $derived.by'), source.indexOf('const centre = createCentreUnion'));
  // (c) the ACTIVE owner per id — a fresh runtime over a retained orphan —
  // through the one pure rule, never "the last same-id runtime in the array".
  assert.match(sources, /const live = activeOwners\(scopeRuntime, background, \(r\) => aggregate\.orphan\(r\)\);/u);
  // (b) an index with no runtime is still read (its own slot), never null.
  assert.match(sources, /log: runtime \? serverStates\.get\(runtime\)\?\.centre \?\? null : indexOnlyLog\(s\.id\),/u, 'no runtime ≠ no index');
  assert.match(sources, /if \(runtime\) indexOnlyLogs\.delete\(s\.id\);/u, 'a runtime s state owns the slot the moment one exists');
  assert.match(source, /log = createAlertLog\(createServerStore\(localStorage, id, writeGate\)\)/u, 'the index-only log reads THAT server s slot through the one store');
  // Reachable is DERIVED (agent-status rule), never a socket poll.
  assert.match(sources, /: aggregate\.status\(s\.id\)\?\.kind === 'connected'\);/u);
  // (a) the entry is the window s: any eligible member or any index with entries.
  assert.match(source, /const centreShown = \$derived\(hubEligible \|\| background\.some\(\(r\) => viewOf\(r\)\.hubState\.available\) \|\| centreSources\.some\(\(s\) => \(s\.log\?\.items\.length \?\? 0\) > 0\)\);/u,
    'a focus without a Hub does not take the bell away from a member that has one');
  // On touch too (reviewer P1-C3 residual on 7e0f69de): the tab bar carries
  // the same window-level door when the focus has no Hub — the same
  // `centreShown`, never `hubEligible`.
  const tabbar = source.match(/<nav class="tabbar"[^>]*>[\s\S]*?<\/nav>/u)?.[0] ?? '';
  assert.match(tabbar, /\{:else if centreShown\}\s*(?:<!--[\s\S]*?-->\s*)*<button class="tab-bell"[^>]*onclick=\{\(e\) => centre\.toggle\(e\.currentTarget\)\}/u, 'the phone s door, on the window projection');
});

test('a switch walks the server\u2019s addresses, and the failed panel offers each one (board #353)', async () => {
  // The switch used to dial `target.address` and nothing else, so an address
  // that answered the probe and then stayed silent was the end of the road
  // until the person edited the connection by hand.
  assert.match(source, /addresses: \(target\) => dialOrder\(addressesOf\(localStorage, target\.id, target\.address\), isAddressViable\),/u, 'the order is the one shared policy over the server\u2019s saved set');
  assert.match(source, /dialTimeout: \(address\) => dialTimeoutMs\(classifyAddress\(address\)\),/u, 'one dial\u2019s patience is the reconnect machine\u2019s');
  assert.match(source, /unreachable: noteAddressUnreachable,/u, 'a dead address goes into the same cooldown memory');
  assert.match(source, /connect: \(address, token, timeoutMs\) => \{ switchCandidate = openCandidate\(\); return switchCandidate\.connect\(address, token, timeoutMs\); \},/u);
  // ... and the candidate hands that patience on to the connection itself: without
  // this hop every dial waits the connection's own 5s, and a stalled LAN address
  // would use up 5s, not 2s, before the walk goes on (validator P3 on #353).
  assert.match(source, /connect: \(url, tok, timeoutMs\) => connection\.connect\(url, tok, timeoutMs\),/u, 'openCandidate passes the dial timeout to connection.connect');
  // The panel names the address in flight, lists the set and dials exactly one on a tap.
  assert.match(source, /<span class="switch-addr">\{switching\.address\}<\/span>/u);
  assert.match(source, /\{#if switching\.addresses\.length > 1\}[\s\S]*?\{#each switching\.addresses as address \(address\)\}[\s\S]*?<CommandButton label=\{`\$\{ADDRESS_LABELS\[classifyAddress\(address\)\]\} · \$\{address\}`\} icon="link"\s*onclick=\{\(\) => switchAddress\(address\)\} \/>/u);
  assert.match(source, /function switchAddress\(address\) \{ void serverSwitch\.retryAt\(address\); \}/u);
  // One policy for both loops: both walk the same round (#495), which asks
  // what a dead address looks like, and the machine asks the same timeouts.
  const reconnect = await readFile(new URL('./lib/app/reconnect.ts', import.meta.url), 'utf8');
  const order = await readFile(new URL('./lib/app/dial-order.ts', import.meta.url), 'utf8');
  assert.match(reconnect, /dialTimeoutMs\(classifyAddress\(address\)\)/u);
  assert.match(reconnect, /const round = await runRound\(\{/u);
  assert.match(order, /if \(isReachabilityFailure\(error\)\) r\.unreachable\?\.\(pair\.address\);/u);
  assert.doesNotMatch(reconnect, /cls === 0 \? 2000/u, 'no second copy of the timeouts');
  assert.doesNotMatch(reconnect, /connection failed\|closed during auth/u, 'no second copy of what a dead address looks like');
});

test('a dropped connection is retried for the whole watchdog window by the clock; App holds no budget of its own (#393)', async () => {
  // The window is the machine's watchdog, by ELAPSED TIME (reconnect.ts): App passes
  // no attempt count or window of its own to drift, and the bar shows the attempt
  // number only (no "/N" that a clock-driven loop would not honour).
  assert.match(source, /import \{ createReconnectMachine \} from '\.\/lib\/app\/reconnect\.ts';/u);
  assert.doesNotMatch(source, /RECONNECT_(?:MAX_ATTEMPTS|WATCHDOG_MS)|\bmaxAttempts:|\bwatchdogMs:/u, 'App passes no budget of its own');
  assert.match(source, /\(\{reconnectAttempt\}\{#if reconnectClass\} · \{reconnectClass\}\{\/if\}\)/u, 'the existing bar shows the attempt number');
  const machine = await readFile(new URL('./lib/app/reconnect.ts', import.meta.url), 'utf8');
  assert.match(machine, /export const RETRY_GAP_CAP_MS = 3000;/u);
  assert.match(machine, /export const RECONNECT_WATCHDOG_MS = 180000;/u);
  assert.doesNotMatch(machine, /RECONNECT_MAX_ATTEMPTS/u, 'no derived attempt count to round wrong (reviewer P2-1)');
  assert.match(machine, /maxAttempts = Infinity,\s*watchdogMs = RECONNECT_WATCHDOG_MS,/u, 'the machine defaults to the clock');
  // (#495: by the dials sent so far, after a round.)
  assert.match(machine, /Math\.min\(500 \* Math\.max\(dials, 1\), RETRY_GAP_CAP_MS\)/u, 'the backoff uses the same cap');
  assert.doesNotMatch(withoutTypedLinkReload, /location\.reload|window\.location\.(?:reload|assign|replace)/u, 'a lost connection never reloads the page');
  assert.equal([...source.matchAll(/location\.reload\(/gu)].length, 1, 'the one reload is the typed link s, on no connection edge (#175)');
});

test('a given-up member is re-armed through ONE entry, by passive edges only while visible, never through a pick (#493)', () => {
  const effect = source.match(/\$effect\(\(\) => \{\n    const rearm = \(\) => \{[\s\S]*?\n  \}\);/u)?.[0] ?? '';
  assert.ok(effect, 'the re-arm effect exists');
  assert.match(effect, /if \(document\.visibilityState !== 'visible' \|\| connMode !== 'aggregate' \|\| heldOffline \|\| localStorage\.getItem\('tmux_disconnected'\) \|\| migrationBlocked \|\| windowDrain\.ended\) return;\s*aggregate\.rearm\(\);/u,
    'visible, Aggregate, not disconnected or held offline by the person, not blocked, not ended');
  assert.match(effect, /window\.addEventListener\('online', rearm\);/u);
  assert.match(effect, /net\?\.addEventListener\?\.\('change', rearm\);/u);
  assert.match(effect, /document\.addEventListener\('visibilitychange', visibility\);/u);
  assert.match(effect, /setInterval\(rearm, MEMBER_REARM_MS\)/u);
  assert.match(effect, /return \(\) => \{\s*clearInterval\(tick\);[\s\S]*?removeEventListener\('visibilitychange', visibility\);[\s\S]*?removeEventListener\('online', rearm\);[\s\S]*?removeEventListener\?\.\('change', rearm\);/u,
    'every listener and the tick go with the effect');
  assert.doesNotMatch(effect, /chooseMember|chosen|\.ask\(|deps\.retry|reconnectorOf|CURRENT|currentServerId/u, 'no pick, no choice, no focus, no direct loop start');
  assert.equal(source.match(/aggregate\.rearm\(\)/gu)?.length, 1, 'one call site');
  assert.match(membersSource, /export const MEMBER_REARM_MS = 60_000;/u);
  // One Disconnect fact for every automatic dial (#493 P1-D): the older resume
  // handler reads it too, and only a connect that SUCCEEDS ends it (the
  // success entries; ruling 02:03) — never opening, asking or a failed attempt.
  assert.match(source, /if \(document\.visibilityState !== 'visible' \|\| switching \|\| serverSwitch\.guarding \|\| heldOffline \|\| localStorage\.getItem\('tmux_disconnected'\) \|\| migrationBlocked\) return;\s*if \(!live\(\)\?\.isConnected\(\) && !reconnect\(\)\.isActive\(\)\) \{\s*reconnect\(\)\.start\(\);/u);
  for (const fn of ['openCandidate', 'confirmFormLeave']) {
    const body = source.match(new RegExp(`function ${fn}\\(\\) \\{[\\s\\S]*?\\n  \\}`, 'u'))?.[0] ?? '';
    assert.ok(body && !/tmux_disconnected/u.test(body), `${fn} does not end the Disconnect`);
  }
  assert.match(source, /function onConnected\(switched = false\) \{[\s\S]*?localStorage\.removeItem\('tmux_disconnected'\);/u, 'a connect that succeeded does');
  // And the member set's automatic join (reviewer's read point, 02:15): a
  // read-only permission of the same fact, asked by sync before each join;
  // the set itself (memberIds, syncMembers) does not read it.
  assert.match(source, /autoJoin: \(\) => !localStorage\.getItem\('tmux_disconnected'\),/u);
  const sync = source.match(/function syncMembers\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  const ids = source.match(/function memberIds\(\) \{[\s\S]*?\n  \}/u)?.[0] ?? '';
  assert.ok(sync && ids && !/tmux_disconnected/u.test(sync + ids), 'the declared set is not emptied by a Disconnect');
  assert.match(membersSource, /const mayJoin = deps\.autoJoin\?\.\(\) \?\? true;[\s\S]*?if \(!mayJoin\) continue;\s*void join\(entry\);/u, 'upkeep first, then the permission, right before the join');
});

// Board #56 (the owner's phone, 2026-11-06): the Android keyboard path sizes
// the shell through keyboard-fit's two rules, never a remembered maximum, and
// undoes the WebView's pan on both paths and while the keyboard is up.
test('the Android keyboard path fits the shell to the current height and undoes the pan (board #56)', () => {
  assert.match(source, /const fit = nativeShellHeight\(kbh, fullHeight, window\.innerHeight\);/u, 'the native height goes through the one rule');
  assert.doesNotMatch(source, /if \(kbh === 0 && window\.innerHeight > fullHeight\) fullHeight = window\.innerHeight;/u, 'no remembered maximum on close');
  assert.equal(source.match(/unpanShell\(/gu)?.length, 3, 'after the native height, in the browser path, and on a pan while the keyboard is up');
  assert.match(source, /window\.addEventListener\('resize', onNativeResize\);/u, 'a size change with no keyboard is taken');
  assert.match(source, /window\.removeEventListener\('resize', onNativeResize\);/u);
});

// Board #56 round 2, validator-2's lead: on Android the legacy-zoom cleanup
// (meant for the desktop's WKWebView pageZoom) wiped the CSS zoom setUiZoom had
// just applied, but left --ui-zoom, so every shell height and width was divided
// by a zoom that was not applied. Only the desktop clears it.
test('only the desktop clears the legacy CSS zoom; Android keeps the zoom it applies (board #56)', () => {
  assert.match(source, /if \(isTauriDesktop\) \{\n    document\.documentElement\.style\.zoom = '';/u);
  assert.doesNotMatch(source, /if \(isTauri\) \{\n    document\.documentElement\.style\.zoom = '';/u);
  assert.match(source, /if \(webviewSizesForKeyboard\(navigator\.userAgent\)\) return;/u, 'a WebView that sizes for the keyboard leaves the native height unused');
});

// Board #56 round 3: the visualViewport path reads the keyboard against the
// current window, never a remembered maximum.
test('the visualViewport path reads the keyboard against the current window (board #56 round 3)', () => {
  assert.match(source, /const kb = viewportKeyboard\(h, window\.innerHeight, window\.innerWidth, resting, focused, KB_OPEN_THRESHOLD\);/u);
  assert.match(source, /resting = \{ height: window\.innerHeight, width: window\.innerWidth \};/u, 'the resting height is taken with nothing focused, with its width');
  assert.doesNotMatch(source, /const kbOpen = h < fullHeight - KB_OPEN_THRESHOLD;/u, 'no remembered height decides it');
});

test('under a finger the rail buttons are the 44 px touch floor; a mouse keeps 34 × 32 (#124 AC4)', () => {
  // A foldable's inner screen draws the desktop layout under touch; measured at 717 × 776 before: 34 × 32.
  assert.match(source, /\.rail-btn \{\s*width: 34px; height: 32px;/u, 'the pointer size is unchanged');
  const coarse = [...source.matchAll(/@media \(any-pointer: coarse\) \{([\s\S]*?)\n  \}/gu)].map((m) => m[1] ?? '');
  assert.match(coarse[0] ?? '', /\.rail-btn \{ width: 44px; height: 44px; \}/u, 'in the file\'s one coarse block');
});

test('tmux_ui_zoom has ONE writer, the zoom\'s set, so the cap can never rewrite the stored value (#174 R3)', async () => {
  const { readdir } = await import('node:fs/promises');
  const files: string[] = [];
  const walk = async (dir: URL) => { for (const e of await readdir(dir, { withFileTypes: true })) {
    const u = new URL(e.name + (e.isDirectory() ? '/' : ''), dir);
    if (e.isDirectory()) await walk(u); else if (/\.(svelte|ts|js)$/u.test(e.name) && !/\.test\./u.test(e.name) && !/\.test\.svelte$/u.test(e.name)) files.push(u.pathname);
  } };
  await walk(new URL('./', import.meta.url));
  const writers: string[] = [];
  for (const f of files) { const text = await readFile(f, 'utf8'); for (const m of text.matchAll(/setItem\('tmux_ui_zoom'/gu)) writers.push(f.replace(/^.*\/src\//u, 'src/') + '@' + m.index); }
  assert.equal(writers.length, 1, writers.join(', '));
  assert.match(writers[0]!, /^src\/lib\/app\/ui-zoom\.svelte\.ts@/u);
  const zoom = await readFile(new URL('./lib/app/ui-zoom.svelte.ts', import.meta.url), 'utf8');
  assert.match(zoom, /async function set\(request: number, \{ apply: applyIt = true \} = \{\}\): Promise<void> \{\n {4}if \(normalizeUiZoom\(request\) > max\) return;/u, 'a request above the cap stores nothing');
  assert.match(zoom, /if \(z !== requested \|\| \(desktop && !booted\)\) void apply\(z\);/u, 'the effect guards on what was ASKED, so one gesture is one native call (#174 round 2)');
  assert.match(zoom, /void set\(UI_ZOOM_DEFAULT, \{ apply: false \}\);/u, 'the desktop failure reset stores without asking the webview again (#174 round 1)');
});
