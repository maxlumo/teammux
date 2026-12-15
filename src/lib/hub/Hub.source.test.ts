// Hub coordinator contracts. Feed, Composer and Roster own their view contracts.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { readFileSync } from 'node:fs';
import test from 'node:test';

const source = await readFile(new URL('./Hub.svelte', import.meta.url), 'utf8');
const labels = await readFile(new URL('./hub-labels.ts', import.meta.url), 'utf8');
const appCssSrc = await readFile(new URL('../../app.css', import.meta.url), 'utf8');
// The staging pipeline moved out of Hub unchanged (board #329): its rules are
// read where it now lives; send()'s own snapshot/restore stays here.
const pipeline = await readFile(new URL('./attachments.svelte.ts', import.meta.url), 'utf8');

test('Chat header hit targets occupy layout instead of overlapping neighbors (#166)', () => {
  assert.doesNotMatch(source, /\.hub-root\.compact \.page-head [^\n]*::before/u);
  const head = source.slice(source.indexOf('<div class="page-head '), source.indexOf('{#snippet emptyFeed()}'));
  assert.doesNotMatch(head, /class="icon-btn/u);
  assert.match(head, /<CommandButton[^>]*icon="files"/u);
});

test('All menu actions keep their opening identity while items follow live state (#180)', () => {
  const actions = source.slice(source.indexOf('function allItems('), source.indexOf('const visibleCtxItems'));
  assert.match(actions, /const current = \(\) => selected === session && ctxAt\?\.allMenuId === menuId;/u,
    'a stale callback cannot affect a new room or a reopened menu');
  assert.match(actions, /if \(current\(\) && recipient === ALL_TARGET\) setRecipient\(''\)/u,
    'Record only still requires All to be the destination (#258: the menu also opens by right-click)');
  assert.match(source, /recipient !== ctxAt\.allFor\)\) closeCtx\(\)/u, 'the menu closes when the destination it opened under changes');
  assert.match(source, /const allMenuId = Symbol\('all-menu'\)/u);
  assert.match(source, /const visibleCtxItems = \$derived\(ctxAt\?\.allSession \? allItems\(ctxAt\.allSession, ctxAt\.allMenuId\)\s*: ctxAt\?\.teamSession \? teamItems\(ctxAt\.teamSession, ctxAt\.team, ctxAt\.teamMenuId\) : ctxItems\)/u,
    'normal menus keep their captured lists; All and a team (#258) follow current busy/pending inputs');
  assert.match(source, /<ContextMenu at=\{ctxAt\} items=\{visibleCtxItems\}/u);
});
const rule = (selector: string) =>
  source.match(new RegExp(`${selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\{([^}]*)\\}`, 'u'))?.[1] ?? '';

test('whose pane the partition shows has ONE definition: pickDrawerAgent, at every seat (#209)', () => {
  // Owner 2026-09-20: "选中的 agent card 好像保留了，但是右边侧边栏对应的 terminal 好像没有
  // 保留到我选的 agent" — the room-switch restore and the late seat chose the
  // first managed agent themselves while openDrawer/#91 followed the recipient.
  assert.match(source, /import \{[^}]*\bpickDrawerAgent\b[^}]*\} from '\.\/hub\.ts'/u);
  assert.equal([...source.matchAll(/pickDrawerAgent\(agents, recipient\)/gu)].length, 3,
    'openDrawer, the room-switch restore and the late seat after a fresh roster');
  assert.doesNotMatch(source, /agents\.find\(\(x\) => x\.managed\) \?\? agents\[0\]/u, 'no private copy of the rule');
  assert.doesNotMatch(source, /agents\.find\(\(x\) => x\.managed && x\.name === recipient\)/u);
});

test('Watch always selects the terminal view and shares one route between menu and card (#173)', () => {
  assert.match(source, /function watchAgent\(agent\) \{\s*drawerView = 'term';\s*openDrawer\(agent\);/u);
  assert.match(source, /if \(a\) watchAgent\(a\)/u, '#180: Watch is the existing menu verb, not a reserved card slot');
  assert.match(source, /if \(a\) watchAgent\(a\)/u);
  // #132: no room beside the chat counts as no drawer too (noDrawer = compact || !besideFits).
  assert.match(source, /if \(mobile \|\| \(noDrawer && drawerView === 'term'\)\)/u,
    'a narrow desktop cannot open an invisible terminal drawer');
});
test('open drawer tracks yield to the container without overwriting requested widths (#158, #154)', () => {
  // Fixed tracks overflowed a 1000px desktop: 46 rail + 240 sidebar +
  // 280 chat + 520 drawer = 1086, hiding maximize/close. Both side tracks
  // must yield: shrinking only the drawer fails with a wide saved sidebar.
  // CSS owns this geometry; a unit helper would duplicate the grid algorithm.
  // Since board #174 the three tracks are ALWAYS declared and each side track
  // is the requested width times an animatable open factor (0 = closed): the
  // same minmax yield, one formula for rest and motion.
  assert.match(rule('.hub-root:not(.compact) .cols'),
    /grid-template-columns:\s*minmax\(0,\s*calc\(var\(--sidebar-w\) \* var\(--side-open\)\)\)\s+minmax\(var\(--chat-min, 280px\),\s*1fr\)\s+minmax\(0,\s*calc\(var\(--hub-drawer-w,\s*520px\) \* var\(--drawer-open\)\)\)/u);
  assert.match(rule('.hub-root.drawer-open .cols'), /^\s*--drawer-open:\s*1;\s*$/u, 'open = factor 1, nothing else');
  // #132: the chat floor is the measured head minimum (drawer-fit.ts), fed in as --chat-min.
  assert.match(source, /style:--chat-min=\{`\$\{layout\.chatMin\}px`\}/u);
  assert.match(rule('.hub-root.compact .cols'), /grid-template-columns:\s*minmax\(0,\s*1fr\)/u,
    'compact keeps its existing single column');
  assert.equal([...source.matchAll(/style\.setProperty\('--hub-drawer-w'/g)].length, 1,
    'Hub restores the requested width once; layout does not write a clamped preference');
  assert.doesNotMatch(source, /localStorage\.setItem\('tmux_hub_drawer_w'/u,
    'SideHandle remains the only preference writer');
});

test('Hub keeps the Drawer mount gate, durable state and navigation authority (#136)', () => {
  // #174: the Drawer stays mounted while its track shrinks (drawerShown =
  // open OR closing) — the gate is that, and still desktop-only.
  assert.match(source, /\{#if drawerShown && !noDrawer\}\s*<!--[^]*?-->\s*<div class="track drawer-track" id=\{drawerId\} bind:this=\{drawerTrackEl\}>\s*<Drawer/u);
  assert.match(source, /bind:drawerFilesDir bind:drawerFilesPath onpick=\{pickWindow\} onclose=\{closeDrawer\}/u);
  assert.match(source, /onfilesback=\{\(back\) => \{ drawerFilesBack = back; \}\}/u);
  assert.match(source, /onexpand=\{\(\) => \(winsExpanded = !winsExpanded\)\}/u);
  assert.match(source, /termTarget = ''; winsExpanded = false;/u);
  assert.match(source, /onterminal=\{\(\) => \{ const m = [^]*?if \(m\) openTerminal\(selected, termTarget\); \}\}/u);
  // #181: maximize hands the parked position, else the project's declared
  // path; #479: and the file on screen, so the tab keeps the preview.
  assert.match(source, /onfiles=\{\(\) => openFilesTab\?\.\(selected, drawerFilesDir \|\| projectPath, drawerFilesPath \|\| undefined\)\}/u);
  assert.match(source, /onboard=\{\(\) => openBoardTab\?\.\(selected\)\}/u);
  assert.match(source, /drawerBoardNew = \{ n: \(drawerBoardNew\?\.n \?\? 0\) \+ 1 \}/u);
  assert.doesNotMatch(source, /<Terminal |<Files |<Board |function pillInfo|const winPills/u);
});

test('Hub keeps Feed coordination and exposes only the agreed reading boundary (#134)', () => {
  assert.match(source, /<Feed bind:this=\{feedView\}/u);
  assert.match(source, /bind:following bind:newBelow/u);
  assert.match(source, /onseen=\{markSeen\} onolder=\{loadOlder\} onpath=\{routePathRef\}/u);
  assert.match(source, /const scrollFeed = \(force = false\) => feedView\?\.scrollToTail\(force\);/u);
  assert.match(source, /return feedView\.withReadingAnchor\(mutate\);/u);
  assert.match(source, /feedView\?\.resetForRoom\(\);/u);
  assert.match(source, /following = !jumpIntent;\n\s*if \(feed\.length && !jumpIntent\) scrollFeed\(true\);/u,
    'room entry keeps its original tail intent — unless a centre jump owns the landing (#322)');
  assert.match(source, /if \(filterAgent\) \{ setFilter\('', 'user'\); return true; \}/u);
  assert.doesNotMatch(source, /onclearfilter/u, 'the filter shows and leaves in the strip, not a feed banner (owner, 2026-09-23)');
  assert.match(source, /--msg-max: min\(84%, 1360px\);/u,
    'the parent width token still agrees with Feed measurement');
  assert.match(source, /\{#snippet emptyFeed\(\)\}[\s\S]*?addAgents\(\[r\.name\], '', 'start'\)[\s\S]*?\{\/snippet\}/u,
    'the empty preset retains its parent spawn authority');
  assert.match(source, /let feedActions = \$state\.raw\(null\);/u,
    'the registration object keeps its identity, not a deep-proxied copy');
  assert.match(source, /if \(feedActions === handlers\) feedActions = null;/u);
  assert.match(source, /registerActions=\{registerFeedActions\}/u);
  assert.doesNotMatch(source, /feedEl|function measureHeld|function syncAsk|renderMarkdown/u);
});

test('Hub dot sizing has one shared declaration without restyling embedded pages (#132)', async () => {
  const css = await readFile(new URL('./hub-atoms.css', import.meta.url), 'utf8');
  assert.match(source, /import '\.\/hub-atoms\.css';/u);
  assert.match(css, /\.hub-root :where\(\.ac-top, \.m-state, \.win-pill\) > \.st \{ width: 6px; height: 6px; border-radius: 50%; flex: none; transition: background var\(--t-fast\); \}/u,
    ':where adds no specificity; the two classes match the former scoped rule');
  assert.doesNotMatch(source, /^\s*\.st \{/mu, 'the former private definition is removed');
  assert.doesNotMatch(css, /live-dot|@keyframes/u, 'status motion stays in app.css');
  assert.match(css, /\.hub-root :where\(\.m-state\) > \.note-dot \{ border: 1px dashed var\(--text3\); background: none; \}/u,
    '#168 removes the recipient menu selector, retaining the receipt note mark');
  assert.doesNotMatch(source, /^\s*\.note-dot \{/mu);
  assert.match(css, /\.hub-root :where\(\.page-head, \.drawer-head\) > \.spacer \{ flex: 1; \}/u,
    'the Hub and drawer headers share the original filler without a copy (#136)');
  assert.match(css, /\.hub-root :where\(\.feed, \.term-body\) > \.empty \{ color: var\(--text3\); font-size: var\(--fs-ui\); text-align: center; margin: auto; padding: 0 24px; line-height: 1\.6; \}/u);
  assert.doesNotMatch(source, /^\s*\.(?:spacer|empty) \{/mu,
    'only the existing direct parents receive these shared rules');
});

test('an uncached room unfolds: skeletons while it loads, then the feed from its tail and the roster from the left (motion.md wave 8)', () => {
  // The skeletons stand in ONLY while the room is not ready (an uncached
  // room; a cached one is ready at once and stays a cut) and are aria-hidden.
  assert.match(source, /<Feed[\s\S]*?\{roomReady\} \{justLoaded\} \{openedAt\}/u,
    'Feed receives the original readiness and motion gates (#134)');
  assert.match(source, /<Roster[\s\S]*?\{roomReady\} \{justLoaded\} \{rosterBase\}/u, 'the roster receives the same readiness and reveal gates');
  // Only an UNCACHED load sets it, and a timer clears it: the atoms animate
  // whatever mounts while the class is on, and an older page must not.
  assert.match(source, /if \(!c\) unfold\(\);\s*\n\s*roomReady = true;/u, 'the unfold is the uncached first fill\u2019s');
  assert.match(source, /justLoadedTimer = setTimeout\(\(\) => \{ justLoaded = false; \}, revealMs\(\)\);/u, 'cleared after one move plus the longest stagger');
  assert.match(source, /clearTimeout\(justLoadedTimer\); justLoaded = false; \/\/ an unfold belongs to the room that loaded/u, 'a switch mid-unfold cancels it');
});

test('Hub hover surfaces keep the shared status vocabulary (board #87)', () => {
  // The tone of the state row is the SAME family the dot paints — no second
  // colour language (rule 6).
  // #147 moved the formatters, unchanged, to hub-labels.ts (the file-size rule).
  assert.match(labels, /export function stateTone\(state: string, detail = ''\)[^{]*\{\s*switch \(stateDotColor\(state, detail\)\)/u, 'the hover tone derives from stateDotColor, detail included (board #362 c)');
  assert.match(source, /import \{ ACT_COPY, detailLabel, feedLevelItems, spawnRefusal, stateLabel, stateTone, teamMembers, wheelX \} from '\.\/hub-labels\.ts';/u, 'Hub takes them from there, the one copy');
  assert.match(source, /\{stateLabel\} \{detailLabel\} \{stateTone\} onselect=\{setRecipient\}/u,
    'Roster consumes the existing shared formatters');
  assert.match(source, /\{agents\} \{panes\} \{winsExpanded\} \{stateLabel\} \{detailLabel\} \{stateTone\}/u,
    'Drawer consumes the same formatters without copying them (#136), and is not handed the roster it no longer counts (#338)');
});

test('Hub keeps selection, Back and consequential actions around the extracted Sidebar (#121)', () => {
  const start = source.indexOf('<Sidebar ');
  const sidebar = source.slice(start, source.indexOf('/>', start));
  assert.match(sidebar, /open=\{sideOpen\}/u);
  assert.match(sidebar, /onselect=\{\(session\) => \{ selectProject\(session\); sideOpen = false; \}\}/u);
  assert.match(sidebar, /onmenu=\{\(row, at, info\) => openCtx\(at, row\.project\.name, projectItems\(row\), info\)\}/u,
    'context actions use the clicked row, never selectedRow');
  assert.match(sidebar, /onrestore=\{restoreProject\} onpurge=\{\(row\) => \{ if \(!purging\) \{ purgeError = ''; trashAsk = row; \} \}\}/u,
    '#167: a pending purge cannot be retargeted and a new intent clears its own error');
  assert.match(sidebar, /oncreate=\{\(\) => \{ createOpen = true; sideOpen = false; \}\}/u);
  assert.match(sidebar, /onclose=\{\(\) => \{ sideOpen = false; \}\}/u);
  // #109: a chat JUMPED INTO from the Dashboard returns there instead (Board's floor rule).
  assert.match(source, /backLayers\.register\('sidebar', \(\) => \{ if \(compact && !sideOpen && !jumped\)/u);
  assert.doesNotMatch(source, /<aside class="sidebar"|function rowInfo|let trashOpen/u,
    'the old view and private fold state have one new owner');
});

test('Hub owns one strip above Composer; ContextMenu replaces the delayed menu (#168)', () => {
  const start = source.indexOf('<Roster ');
  const roster = source.slice(start, source.indexOf('/>', start));
  assert.match(roster, /\{composerText\} \{managedNames\} \{busyNames\} \{interrupting\}/u);
  assert.match(roster, /onselect=\{setRecipient\} \{targetable\} oninterrupt=\{interrupt\}/u);
  assert.match(roster, /oncontext=\{\(at, name, info\) => openCtx\(at, name, agentItems\(name\), info\)\}/u);
  assert.equal([...source.matchAll(/<Roster /g)].length, 1);
  assert.ok(source.indexOf('<Feed ') < start && start < source.indexOf('<Composer '));
  assert.doesNotMatch(source, /menuFor|cardsEl|agentMenu|function cardClick|function toggleAgentMenu|class="a-menu/u,
    'the 260ms menu and its capture-listener lifetime are removed whole');
});

test('card and keyboard interrupts snapshot the same busy membership without changing reading intent (#168)', () => {
  const body = source.slice(source.indexOf('async function interrupt'), source.indexOf('async function withReadingAnchor'));
  assert.match(body, /const targets = busyTargetsFor\(target, agents\);/u);
  assert.match(body, /const jobs = targets\.map\(\(name\) => \(\{ session, name \}\)\);/u);
  assert.match(body, /await hubAgentInterrupt\(job\.session, job\.name\)/u);
  assert.match(body, /pending !== job/u, 'settling an old job cannot clear a newer one');
  assert.doesNotMatch(body, /following =|scrollFeed|setRecipient|hubAgentStop|hubAgentRestart/u);
  assert.equal([...source.matchAll(/oninterrupt=\{interrupt\}/g)].length, 2);
  assert.doesNotMatch(source, /fireInterrupt/u);
});

test('Hub keeps Composer transport and capture listeners at the coordinator boundary (#133)', () => {
  assert.match(source, /<Composer bind:this=\{composer\} bind:composerText \{selected\} \{compact\} \{recipient\}/u);
  assert.match(source, /onsend=\{send\} onstage=\{stageFiles\} onremove=\{removeAttachment\}/u);
  assert.match(source, /onmodels=\{modelsList\} oninterrupt=\{interrupt\}/u);
  assert.doesNotMatch(source, /onheightchange/u, 'the feed follows its own size; the composer notifies nothing (#467)');
  assert.doesNotMatch(source, /onfocus=/u, 'focusing the composer must not drag a reader to the tail (#303)');
  assert.match(source, /caret: \(\) => composer\?\.caret\(\),/u, 'tokens land at the composer caret');
  assert.match(source, /focus: \(\) => composer\?\.focus\(\),/u);
  assert.match(pipeline, /let at = host\.caret\?\.\(\) \?\? home\.text\(\)\.length;/u);
  assert.match(pipeline, /text: host\.getText,\n\s*setText: host\.setText,/u, 'the chat record\u2019s text is the composer\u2019s (#161)');
  assert.match(pipeline, /host\.focus\?\.\(\);/u);
  assert.doesNotMatch(source, /recipientChanged|closeRecipient/u);
  assert.match(source, /hubPrefs\.setDraft\(selected, composerText\)/u);
  const drawer = source.indexOf("if (!drawerDrawn || !visible) return;");
  const transients = source.indexOf("if (!feedActions?.isOpen() && !composer?.hasTransient() && !replyTo) return;");
  assert.ok(transients > 0, 'the dismissal effect also listens while a reply chip is up (#290)');
  assert.ok(drawer < transients, 'surviving capture effects keep their order after menu removal');
  assert.match(source, /feedActions\?\.outside\(e\);\s*composer\?\.dismissOutside\(e\);/u);
  assert.match(source, /feedActions\?\.escape\(e\);\s*composer\?\.dismissEscape\(e\);/u);
  assert.doesNotMatch(source, /let (recipientOpen|paletteOff|intArm|composerEl)|function growComposer/u);
});

test('Back keeps the original priority and current live guards in one dispatcher (#119/#167)', () => {
  const region = source.slice(source.indexOf('const backLayers ='), source.indexOf('function agentItems'));
  const guards = {
    lightbox: "if (shotView) { closeShot(); return true; }",
    // #461: an open turn preview (hover, scrub or keyboard) is the top-most thing a Back can peel after the lightbox.
    turnRail: 'if (feedView?.closeTurnRail()) return true;',
    // #95 round 6: the confirm is closed through its one writer, which moves the confirm epoch.
    action: 'if (!pendingAct) return false; if (!acting) setConfirm(null); return true;',
    trash: 'if (!trashAsk) return false; if (!purging) trashAsk = null; return true;',
    // #382: closing the picker also clears its Join (closePicker).
    picker: 'if (pickerOpen) { closePicker(); return true; }',
    // #317: the dialog peels its OWN steps first (folder picker, new-folder
    // field) through the one function its Escape also asks, so Back and
    // Escape cannot disagree about what a draft is.
    create: 'if (!createOpen) return false; if (!createEl?.goBack()) createOpen = false; return true;',
    rename: 'if (renaming) { renaming = false; return true; }',
    jumpFilter: 'if (filterBefore) { restoreFilter(); return true; }',
    // #432: the search box closes first, then the reading filter peels, through the one writer.
    search: 'if (search.open) { search.close(); return true; }',
    filter: "if (filterAgent) { setFilter('', 'user'); return true; }",
    reply: 'if (replyTo) { clearReply(); return true; }', // #257: the person's act, recorded at the gesture
    // #132: Back peels only a DRAWN drawer; one the fit rule hides keeps its intent.
    // #147: a file a drawer page link opened returns to the drawer's Dashboard, kept.
    files: "if (drawerDrawn && drawerView === 'files' && drawerFilesBack?.()) return true; if (drawerDrawn && drawerView === 'files' && drawerFilesFrom === 'board') { drawerFilesFrom = ''; drawerView = 'board'; return true; }",
    drawer: 'if (drawerDrawn) { closeDrawer(); return true; }',
    sidebar: 'if (compact && !sideOpen && !jumped) { sideOpen = true; return true; }',
  };
  for (const [layer, guard] of Object.entries(guards)) {
    // #167 deliberately replaces the busy fallthrough while keeping priority.
    const suffix = layer === 'action' || layer === 'trash' || layer === 'create' ? '' : ' return false;';
    assert.ok(region.includes(`backLayers.register('${layer}', () => { ${guard}${suffix} })`),
      `${layer} keeps its current guard/action inside a live callback`);
  }
  assert.equal([...region.matchAll(/backLayers\.register\(/g)].length, 15, 'the reply chip (#290) peels after the filter; a jump\'s cleared filter (#322) comes back first; the search box (#432) closes before the filter peels; an open turn preview (#461) peels right after the lightbox (a context menu is the popovers\' own layer above every page chain, #157); the agent Rename dialog (#21) peels right after the header rename');
  assert.ok(region.includes("backLayers.register('rename', () => { if (renaming) { renaming = false; return true; } return false; }),\n      backLayers.register('agentRename', () => { if (!agentRenaming) return false; closeAgentRename(); return true; }),"),
    'Back closes the agent Rename dialog (unless it is saving), after the header rename (#21)');
  assert.match(source, /registerBack=\{onGoBack \? backLayers\.register : null\}/u,
    'Composer registers its remaining palette slot with the same registry');
  assert.match(region, /onGoBack\(backLayers\.back\);/u);
  assert.match(region, /return \(\) => \{ for \(const dispose of disposers\) dispose\(\); \};/u);
  assert.doesNotMatch(region, /onGoBack\(\(\) =>|addEventListener|popstate|pushState/u,
    'the old dispatch chain and event routing do not coexist with the registry');
});

test('selecting an agent retargets an OPEN terminal partition (board #91)', () => {
  // Choosing who you talk to is also choosing whose pane you are watching:
  // when the drawer's terminal partition is open, clicking an agent card (and
  // every other setRecipient path — "talk to", restart)
  // switches the embedded terminal to that agent's window. The lookup is by
  // roster name, so @all and the room (which match no agent) naturally skip;
  // a CLOSED drawer must not spring open — this follows, it never opens.
  const body = source.slice(source.indexOf('function setRecipient'), source.indexOf('async function interrupt'));
  assert.match(body, /if \(termOpen && drawerView === 'term'\) \{\s*\n\s*const a = agents\.find\(\(x\) => x\.name === name\);\s*\n\s*if \(a\) pickWindow\(a\);/u,
    'an open terminal partition follows the new recipient');
  assert.ok(!body.includes('termOpen = true'), 'following never opens a closed drawer');
});

test('the filter and the detail level are reachable from menus, not only from a gesture and Settings', () => {
  // Review, 2026-09-03: filtering by agent existed only as an undocumented
  // double-click; the detail level only in Settings (cycleFeedLevel was dead).
  // #168 keeps the filter in the single right-click/long-press ContextMenu
  // after deleting the tap-menu and double-click paths. The project title's
  // menu still carries the three detail levels with the current one ticked.
  const items = source.slice(source.indexOf('function agentItems'), source.indexOf('function projectItems'));
  assert.equal([...items.matchAll(/filterItem\(name\)/g)].length, 2, 'live AND stopped agents get the filter verb');
  assert.match(source, /icon: 'filter',\s*onselect: \(\) => toggleFilter\(name\)/u, 'one funnel glyph for the filter verb in the menu (the card no longer wears one: the search button is the filter\u2019s face, #432)');
  assert.match(source, /function toggleFilter\(name\) \{\s*setFilter\(filterAgent === name \? '' : name, 'user'\);/u,
    '#168 ContextMenu retains the toggle without selecting or opening a second menu');
  assert.match(source, /projectItems\(selectedRow, true\)/u, 'the title caret asks for the view rows');
  // #147 moved the rows, unchanged, to hub-labels.ts; Hub hands it its one preference store.
  const lv = labels.slice(labels.indexOf('export function feedLevelItems'));
  assert.match(lv, /prefs\.feedLevel === level \? 'check' : 'circle'/u, 'radio semantics through the menu\u2019s own icons');
  assert.match(lv, /prefs\.setFeedLevel\(level!\)/u, 'and it writes the one pref Settings reads');
  assert.match(source, /\.\.\.feedLevelItems\(hubPrefs\)/u, 'the Hub\u2019s own store, the one Settings reads');
  assert.ok(!source.includes('cycleFeedLevel'), 'the dead cycle control stays gone');
  // Board #289: "Only mine" sits beside the detail levels and is the SAME
  // filter state, so it and an agent filter exclude each other and Back
  // clears it; the roster never shows it as an agent's filter mark.
  assert.match(source, /\.\.\.\(withView \? \[\.\.\.feedLevelItems\(hubPrefs\), onlyMineItem\(\)\] : \[\]\)/u);
  assert.match(source, /label: t\('hubOnlyMine'\), icon: filterAgent === HUMAN \? 'check' : 'circle', onselect: \(\) => toggleFilter\(HUMAN\)/u);
  assert.match(source, /if \(filterAgent && filterAgent !== HUMAN && !managedAgents\.some/u, 'the human is not an agent that can leave the room');
  assert.match(source, /filterAgent=\{filterAgent === HUMAN \? '' : filterAgent\}/u, 'no agent card wears the Only-mine mark');
  assert.match(source, /backLayers\.register\('filter', \(\) => \{ if \(filterAgent\) \{ setFilter\('', 'user'\); return true; \}/u, 'Back peels it like any filter');
});

test('agent restart remains one parent action for roster and context menu (board #89)', async () => {
  const items = source.slice(source.indexOf('function agentItems'), source.indexOf('function projectItems'));
  assert.match(items, /label: t\('hubRestart'\), icon: 'refresh', onselect: \(\) => restartAgent\(name\)/u,
    'right-click and long-press keep the same restart action');
  assert.match(items, /onselect: \(\) => startAgent\(name\)/u);

  const action = source.slice(source.indexOf('async function restartAgent'), source.indexOf('// Live pushes'));
  assert.match(action, /async function restartAgent\(name, failure = 'restart failed', call = hubAgentRestart\)/u, 'Restart calls the existing lifecycle RPC');
  assert.match(action, /await call\(selected, name\)/u);
  // Board #220: Release is the same parent action with the release RPC.
  assert.match(action, /const releaseAgent = \(name\) => restartAgent\(name, 'release failed', hubAgentRelease\);/u);
  assert.match(action, /Promise\.all\(\[reload\(\), loadAgents\(\), loadFeed\(\)\]\)/u,
    'the roster and lifecycle line refresh after restart');

  const i18n = await readFile(new URL('../core/i18n.svelte.ts', import.meta.url), 'utf8');
  assert.match(i18n, /hubRestart: 'Restart'/u);
  assert.match(i18n, /hubRestart: '重启'/u);
});

test('Fork is one item of the shared agent menu: running agents only, after Config, before the consequential verbs, one tap (#383)', async () => {
  const source = await readFile(new URL('./Hub.svelte', import.meta.url), 'utf8');
  const items = source.slice(source.indexOf('function agentItems'), source.indexOf('function projectItems'));
  // The stopped branch returns before the running list: Fork is only in the second.
  const stoppedBranch = items.slice(items.indexOf('if (stopped.includes(name))'), items.indexOf('const a = managedAgents.find'));
  assert.doesNotMatch(stoppedBranch, /hubFork/u, 'a stopped agent is not forked');
  const order = ['t(\'hubAgentConfig\')', "t('hubFork')", "t('hubInterrupt')", "t('hubRestart')", "t('hubStop')", "t('hubRemove')"]
    .map((needle) => items.lastIndexOf(needle));
  assert.ok(order.every((at) => at >= 0), 'every verb is in the menu');
  assert.deepEqual([...order].sort((a, b) => a - b), order, 'Config, Fork, Interrupt, Restart, Stop, Remove: constructive first, destructive last');
  assert.match(items, /label: t\('hubFork'\), icon: 'git-branch', onselect: \(\) => forkAgent\(name, session\)/u, 'one tap runs the fork: no dialog');
  const fork = source.slice(source.indexOf('async function forkAgent'), source.indexOf('/** Queue ⇄ steer for this session'));
  assert.match(fork, /acting\) return/u, 'a second tap while one is in flight is a no-op');
  assert.match(fork, /await hubAgentFork\(session, name\)/u);
  assert.match(fork, /t\('hubForkFailed'\)/u, 'a refusal is said with its reason');
  assert.doesNotMatch(fork, /askAction|ConfirmDialog/u, 'it cuts nothing, so it asks nothing');
  const i18n = await readFile(new URL('../core/i18n.svelte.ts', import.meta.url), 'utf8');
  assert.match(i18n, /hubFork: 'Fork'/u);
  assert.match(i18n, /hubFork: '复制一个'/u, 'fork means nothing to someone who does not use git; the room line still says forked');
});

test('sidebar dots and roster cards drink from ONE state map (board #8)', () => {
  // Both pollers route through mergeStates: the roster poll overlays its
  // project's keys onto the shared map, and the rooms poll overlays the
  // CURRENT roster onto its fresh snapshot before adopting it — whichever
  // response lands last, the freshest source drives the selected project.
  // Each lands through adopt (core/adopt.ts, #444): an unchanged map keeps its reference.
  assert.match(source, /agentStates = adopt\(agentStates, mergeStates\(agentStates, s, got\)\);/u,
    'the 5s roster poll refreshes the shared dot map');
  assert.match(source, /agentStates = adopt\(agentStates, mergeStates\(roomsRes\.states \?\? \{\}, selected, agents\)\);/u,
    'the 20s snapshot is overlaid with the roster before it is adopted');
  assert.ok(!/agentStates = roomsRes\.states/u.test(source),
    'the raw snapshot is never adopted bare — that is the rollback bug');
});

test('the Manager flag is gone from the UI (owner, 2026-09-26)', async () => {
  // Hiring is an ability every agent has through `tmm`; a per-definition grant
  // added no authority ("本身就是 agent 自己能够通过命令行获得的能力").
  const agentsPage = await readFile(new URL('./AgentsPage.svelte', import.meta.url), 'utf8');
  const i18n = await readFile(new URL('../core/i18n.svelte.ts', import.meta.url), 'utf8');
  for (const [name, src] of [['Hub', source], ['AgentsPage', agentsPage]] as const) {
    assert.ok(!src.includes('can_hire') && !src.includes('m-badge'), `${name} carries neither the field nor the badge`);
  }
  assert.ok(!i18n.includes('agentsManager') && !i18n.includes('teamManager'), 'the Manager strings are retired');
});

test('history paging: anchored prepend, guarded rooms, parked cursors (board #9)', () => {
  // The prepend re-enters through the reading anchor — scrollTop compensation
  // is off (overflow-anchor: none), so without this every older page teleports
  // the reader.
  const walk = /async function loadOlder\(\) \{[\s\S]*?\n  \}/u.exec(source)?.[0] ?? '';
  assert.match(walk, /if \(selected !== s \|\| readGen !== g\) return;/u, 'a room switch, a jump or a return drops the in-flight page (#322 reading generation)');
  assert.match(walk, /await withReadingAnchor\(\(\) => \{/u,
    'the anchored prepend is AWAITED — releasing loadingOlder before the scroll compensation re-walked the same cursor');
  assert.match(walk, /if \(loadingOlder \|\| !selected \|\| \(!histMore && !actMore\)\) return;/u,
    'one walk at a time, parked at has_more=false');
  // Cursors ride the room cache, so returning to a room never re-walks it.
  assert.match(source, /roomCache\.set\(selected, boundLists\(\{ feed, lastTs, activity, lastActivityTs, agents, histSeq, histMore, actCursor, actMore, actSeam \}/u,
    'both cursors and both has_more flags are parked per room (bounded, #301)');
  // The activity poll merges — the old concat-and-slice(-300) EVICTED walked
  // history, and a bare concat doubles what a page overlap re-sends.
  assert.match(source, /activity = mergeEvents\(activity, events\);/u, 'poll path merges');
  assert.ok(!source.includes('.slice(-300)'), 'the eviction cap is gone');
  assert.match(source, /onolder=\{loadOlder\}/u, 'both view entry points use this one walk');
});

test('the live lists are bounded by ONE function, called where rows arrive at the tail and when the reader returns there (#301)', () => {
  // Ruling 301-2 (4): the bound runs at the tail only (never in a history window, a jump or an older walk), and is
  // called by the feed poll's merge, the push's merge, the activity poll's merge and the moment following turns
  // true; the room's park cuts its snapshot through the same rule (boundLists). Nowhere else: the older walk and the
  // jump's loads never call it.
  assert.match(source, /const mayCut = \(\) => following && !windowed && !jumpIntent && !loadingOlder && !!selected;\n  function bound\(chatSeam = null\) \{\n    if \(!mayCut\(\)\) return;/u, 'the one rule for when it runs');
  // Ruling 301-5 (1): the return's seam is taken by THAT rule (and no pending post, by its one definition), and the
  // page is merged and cut in the same synchronous step: no await between the decision and bound(seam).
  const poll = source.slice(source.indexOf('async function readFeed('), source.indexOf('async function readActivity('));
  assert.match(poll, /const seam = !first && res\.has_more && \(res\.oldest_seq \?\? 0\) > 0 && mayCut\(\) && !pendingPosts\.pending\(s\)\.length \? res\.oldest_seq : null;/u, 'one predicate, one read');
  const step = poll.slice(poll.indexOf('const seam = '), poll.indexOf('bound(seam);'));
  const walk = step.slice(step.indexOf('} else if (res.has_more'), step.indexOf('if (!walked || !ours()) return;'));
  assert.match(walk, /^\} else if \(res\.has_more && \(res\.oldest_seq \?\? 0\) > 0 && seam === null\) \{/u, 'the walk runs only when no seam was taken');
  assert.ok(step.length > 0 && !step.replace(walk, '').includes('await'), 'no await between the seam and its cut');
  assert.equal([...source.matchAll(/pendingPosts\.pending\(/gu)].length, 3, 'the seam, the bound and the park read the one pending list');
  assert.ok(!/hubPrefs\.pendingPosts\(/u.test(source), 'never the raw store list');
  const calls = [...source.matchAll(/\bbound\((seam|)\);|untrack\(\(\) => bound\(\)\)/gu)].map((m) => m[0]);
  assert.deepEqual(calls, ['bound(seam);', 'bound();', 'untrack(() => bound())', 'bound();'], 'the poll, the activity poll, following turning true, the push: in source order');
  assert.equal([...source.matchAll(/boundLists\(/gu)].length, 2, 'the park and the bound: one rule');
  const older = /async function loadOlder\(\) \{[\s\S]*?\n  \}/u.exec(source)?.[0] ?? '';
  assert.ok(older && !/\bbound\(/u.test(older), 'the older walk never cuts');
});

test('shown, the three room reads tick at once, untracked: the visible effect depends on visible alone (#301, ruling 301-6, note 65)', () => {
  // A tick run synchronously inside the effect would track what the reads touch first (the room, the window, the ask
  // capability), and restart the polls on each change. The mount row counts the reads on a switch and an older page;
  // by source those two cannot tell (the switch's own load is in flight; the reads stop before the cursors), so this
  // pin holds the untrack itself.
  assert.match(source, /const stops = untrack\(\(\) => \[poll\(loadAgents\.tick, 5000, \{ now: true \}\), poll\(loadActivity\.tick, 5000, \{ now: true \}\), poll\(loadFeed\.tick, 10000, \{ now: true \}\)\]\);/u);
});

test('the gap walk keeps captured inputs and validates its added return boundary (#118)', () => {
  const poll = source.slice(source.indexOf('async function readFeed('), source.indexOf('async function readActivity('));
  assert.match(source, /import \{ boundLists, walkFeedGap \} from '\.\/hub-history\.ts';/u);
  assert.match(poll, /const floorTs = lastTs;/u, 'the floor is captured before the initial poll');
  assert.match(poll, /else if \(res\.has_more && \(res\.oldest_seq \?\? 0\) > 0 && seam === null\)/u,
    'first-page paging remains separate from the incremental gap');
  assert.match(poll, /await walkFeedGap\(\{ session: s, floorTs, cursor: res\.oldest_seq \},/u);
  assert.match(poll, /readPage: \(session, cursor\) => hubLog\(session, 0, 100, cursor\)/u,
    'the existing RPC page size and before_seq arguments remain in Hub');
  assert.match(poll, /stillCurrent: \(session\) => selected === session && ours\(\)/u);
  assert.match(poll, /mergePage: \(newer\) => \{ if \(ours\(\)\) feed = mergeMessages\(feed, newer\); \}/u,
    'each page merges into the live feed through the existing id dedupe — while the reading is still ours (#322)');
  assert.match(poll, /const ours = \(\) => selected === s && readGen === g && !windowed;/u);
  const awaited = poll.indexOf('const walked = await walkFeedGap');
  const guard = poll.indexOf('if (!walked || !ours()) return;');
  const batch = poll.indexOf('if (messages?.length) {');
  assert.ok(awaited >= 0 && guard > awaited && batch > guard,
    'a stale walk or room change during the new return await prevents batch adoption');
  assert.doesNotMatch(poll, /gapWalkStep|for \(let i = 0; i < 50/u, 'no second gap loop survives in the coordinator');
});

test('the drawer opens and closes through the reading anchor, everywhere', () => {
  // The drawer regrids the columns and every message rewraps; without the anchor
  // the reader's message drifts (owner, 2026-08-20). One open path and one close
  // path, both wrapped — a bare `termOpen = true/false` outside selectProject is
  // a trigger someone forgot to route.
  const bare = [...source.matchAll(/termOpen = (?:true|false)/g)].length;
  assert.equal(bare, 2, 'exactly the two wrapped mutations; selectProject restores via termOpen = !!dv');
  assert.match(source, /withReadingAnchor\(\(\) => \{ termOpen = true; \}\)/u);
  assert.match(source, /withReadingAnchor\(\(\) => \{ termOpen = false; \}\)/u);
  assert.match(source, /return feedView\.withReadingAnchor\(mutate\);/u,
    'Feed owns the actual reference and scroll writes (#134)');
});

test('an Esc typed into the drawer terminal reaches the pane, not closeDrawer', () => {
  // Escape is how every agent TUI cancels the turn it is running. The drawer's
  // window-capture listener used to eat it unconditionally — pressing Esc in
  // the focused terminal closed the drawer instead of reaching the agent
  // (owner, 2026-08-26). Two guards, both load-bearing:
  // an event from inside the terminal is the pane's,
  assert.match(source, /e\.target\?\.closest\?\.\('\.xterm'\)/u, 'focused-terminal Esc must pass through');
  assert.match(source, /e\.target\?\.closest\?\.\('\[role="menu"\]'\)/u,
    '#164: focused app menus own Escape even outside the drawer input territory');
  // and a HIDDEN Hub (pages stay mounted) must not steal the Terminal page's Esc.
  assert.match(source, /if \(!drawerDrawn \|\| !visible\) return;/u, 'the listener is gated on visible (and, #132, on the drawer being drawn)');
});

test('the add-agent button is reachable in every project', () => {
  // Two gates hid the ONE entry point to an empty room, and each hid it in a
  // different situation: a non-empty-roster gate lost it with the last agent, and
  // a live-session gate still hid it on a CLOSED project (owner, 2026-08-24,
  // twice — "test 这个 project"). So the row hangs off the SELECTION and the
  // button off nothing: `projects::spawn` calls `tmux::ensure_session`, so a
  // spawn into a project that is down opens it.
  assert.match(source, /<Roster \{selected\} \{compact\}/u, 'the child owns its selected gate');
  assert.match(source, /onadd=\{\(\) => openPicker\('add'\)\}/u);
  assert.doesNotMatch(source, /\{#if liveSelected\}/u, 'no live gate stands between a project and its first agent');
  // The empty-room preset panel is the same entry point in another shape: it
  // must not disagree with the button about when adding an agent is possible.
  assert.match(source, /\{#if selected && !managedAgents\.length && registry\.length\}/u);
});

test('a confirmed project verb runs on the row it was asked on, never on `selected`', () => {
  // The context menu opens on ANY sidebar row; the confirm dialog then fired
  // `rows.find(… === selected)`, closing whichever project was OPEN instead of
  // the one long-pressed (owner, 2026-08-24: "关的不是我选中的 是其他的").
  // #167 freezes the project ID as well: a later poll cannot redirect the
  // mutation or its partial close/archive retry.
  assert.match(source, /askAction = \(kind, name, session = selected, where = null\)/u);
  const ask = source.slice(source.indexOf('const askAction'), source.indexOf('async function refreshActionView'));
  assert.match(ask, /const row = where \?\? rows\.find\(r => r\.project\.session === session\)/u);
  assert.match(ask, /projectId: row\?\.project\.id/u);
  const run = source.slice(source.indexOf('async function runAction'), source.indexOf('function restoreProject'));
  assert.match(run, /const down = act\.api \? act\.api\.projectDown : projectDown;\s*const archive = act\.api \? act\.api\.projectArchive : projectArchive;/u,
    'the verb runs on the api frozen at the ask — this Hub s, or the union row s SOURCE (#335 ③c, reviewer P1-C1)');
  assert.match(run, /await down\(projectId\)/u);
  assert.match(run, /await archive\(projectId, true\)/u);
  assert.doesNotMatch(run, /rows\.find|projectDelete/u, 'never re-resolved, never the irreversible purge');
  // The context menu's two destructive verbs both pass their row's identity.
  assert.match(source, /askAction\('down', name, session\)/u);
  assert.match(source, /askAction\('delete', name, session\)/u);
  // A union row's (another server's) verbs go through the SAME ask, with its
  // source frozen; the menu never calls an api itself (P1-C1).
  const foreign = source.slice(source.indexOf('function entryItems'), source.indexOf('async function bringUpRow'));
  assert.match(foreign, /askAction\('down', row\.project\.name, row\.project\.session, where\)/u);
  assert.match(foreign, /askAction\('delete', row\.project\.name, row\.project\.session, where\)/u);
  assert.doesNotMatch(foreign, /api\.project(?:Down|Delete|Archive)\(/u, 'no second action path beside the confirmed one');
  // The async flavor of the same bug: a poller's late reply must still be
  // about the project it asked about, or a project switch mid-flight merges
  // the OLD room's data into the NEW one. Each poller freezes `selected` and
  // drops a stale answer.
  const pollers = ['async function readFeed', 'async function readActivity', 'async function readAgents'];
  for (const head of pollers) {
    const at = source.indexOf(head);
    assert.ok(at >= 0, `${head} exists`);
    const body = source.slice(at, at + 1200);
    assert.match(body, /const s = selected;/u, `${head} freezes its project`);
    assert.match(body, /if \(selected !== s\) return;/u, `${head} drops a stale answer`);
  }
});

test('the drawer has a board partition, and the tap prefers it on desktop (board #13)', () => {
  // The task sidebar: the REAL Board component, embedded, following the room's
  // project — the same split the files partition makes (page on the phone,
  // partition on desktop).
  assert.match(source, /\{drawerView\} \{drawerFilesReq\} \{drawerIssueReq\} \{drawerBoardNew\}/u,
    'the view receives the existing partition requests');
  assert.match(source, /drawerView = 'board'; openDrawer\(\);/u, 'the feed tap opens the partition on desktop');
  assert.match(source, /if \(mobile \|\| noDrawer\) \{ openBoardTab\?\.\(selected, id\); return; \}/u,
    'the phone still jumps to the board page');
  assert.match(source, /e\.target\?\.closest\?\.\('\.board-body'\)/u,
    'an Esc inside the partition belongs to the Board (the files-body territory rule)');
});

test('the header toggles read board, files, terminal — the owner-set order (2026-08-29)', () => {
  const start = source.indexOf('<!-- The task board:');
  const bar = source.slice(start, source.indexOf('{#if selected}', start));
  // #166 changes only the renderer: the same order uses shared commands.
  const iBoard = bar.indexOf('icon="layout"');
  const iFiles = bar.indexOf('icon="files"');
  const iTerm = bar.indexOf('icon="terminal"');
  assert.ok(iBoard >= 0 && iFiles > iBoard && iTerm > iFiles, 'board, then files, then terminal');
});

test('the header folds the project verbs into ONE dots menu (owner, 2026-08-29)', () => {
  // Rename/Open/Close/Delete live behind the same projectItems menu the
  // sidebar row speaks — one source of truth; the partition toggles stay out
  // (navigation, not consequence).
  // `true` = plus the feed's detail-level rows (review, 2026-09-03) — the same
  // shared list, one flag, not a second menu.
  assert.match(source, /projectItems\(selectedRow, true\)\);/u, 'the dots button opens the shared menu');
  // The ⋯/name grouping is pinned by its own test below ("grouped WITH the
  // name") — the title-group holds them at a 3px gap, sibling of the h1.
  const head = source.slice(source.indexOf('class="h1-text"'), source.indexOf('{#if selected}', source.indexOf('class="h1-text"')));
  assert.ok(!head.includes('h1-pen'), 'the title pencil retired — rename lives in the menu');
  const bar = source.slice(source.indexOf('<span class="spacer"></span>'), source.indexOf('<!-- The task board:'));
  assert.ok(!bar.includes("name=\"trash\"") && !bar.includes("name=\"stop\"") && !bar.includes("name=\"zap\""),
    'no standalone delete/close/open buttons in the header');
  assert.ok(!bar.includes('name="dots"'), 'the ⋯ moved BESIDE the name (owner, 2026-08-30) — not in the right-aligned group');
});

test('the ⋯ is grouped WITH the name, so the row gap cannot separate them (owner, 2026-08-30)', () => {
  // "离 project name 还是有点远，可以直接紧挨着 name，让人觉得是可以点击操作的".
  // Being the next child of .page-head was not enough: the header's own gap
  // (10px, 7px compact) sat between them, and on ≤760px the shared
  // `.page-head h1 { flex: 1 1 auto }` stretched the title across the row and
  // parked the ⋯ at the far right. One content-sized group fixes both without
  // touching the shared rule.
  const group = source.slice(source.indexOf('<div class="title-group">'), source.indexOf('<!-- The FULL path'));
  assert.ok(group.length > 0, 'the title group must exist');
  assert.ok(group.includes('class="h1-text"'), 'the name lives in the group');
  assert.ok(group.includes('class="h1-edit"'), 'so does the rename input — the ⋯ must not jump when renaming starts');
  assert.ok(group.includes('icon="chevron-down"'), 'and so does its caret — the dropdown grammar (owner, 2026-08-30: "向下的直角箭头…像把这个名字展开")');
  assert.match(source, /\.title-group \{[^}]*gap: 1px[^}]*\}/u, 'a tight, deliberate gap — not the row rhythm');
  // #356 (owner 2026-10-13): the server tag is INLINE after the name on the
  // desktop and STACKED under it on the phone — one markup, `compact` flips
  // the direction; the stack uses the project rows' 2px rhythm, no new token.
  // #359 follow-up (owner 2026-10-13 22:57, screenshots): the chevron is
  // INSIDE the stack, in the NAME LINE with the name — one non-wrapping unit
  // that hugs its text — and the tag is the only wrappable item, so on a wrap
  // line 1 = name ▾ and line 2 = tag; nothing floats beside a two-line block.
  assert.match(group, /<div class="title-stack" class:stacked=\{compact\} use:titleFit=\{\{[\s\S]*?\}\}>\s*<div class="name-line">\s*\{#if renaming\}[\s\S]*?\{:else\}\s*<h1>[\s\S]*?<\/h1>\s*\{\/if\}\s*\{#if selected\}[\s\S]*?icon="chevron-down"[\s\S]*?\{\/if\}\s*<\/div>\s*\{#if !renaming\}<ServerTag name=\{scope\?\.tag\} \/>\{\/if\}\s*<\/div>/u,
    'name line = (name | rename input) + chevron; the tag is the stack s second item');
  assert.match(appCssSrc, /\.page-head \.name-line \{[^}]*display: flex;[^}]*gap: 1px;[^}]*flex: 0 0 auto; max-width: 100%; min-width: 0;[^}]*\}/u, 'the name line hugs its text, never grows, never shrinks for the tag, stays inside the group');
  assert.match(appCssSrc, /\.page-head \.name-line h1, \.page-head \.name-line \.h1-edit \{ flex: 0 1 auto; min-width: 0; \}/u, 'inside the line the NAME shrinks (ellipsis) so the chevron stays glued');
  // #359 (owner 2026-10-13): the trigger is FIT, not mode — pure CSS. The
  // stack wraps; the h1 keeps its intrinsic width (no shrink) so the tag
  // yields first; max-width 100% lets the ellipsis engage only when the name
  // alone overflows the group. No ResizeObserver, no JS measurement.
  // #369: the stack is a NOWRAP row — a flex-wrap row keeps the width it had on
  // one line and left a hole between the chevron and the path (every pure-CSS
  // form failed; the matrix is on the issue). Which of its two forms it wears
  // is ONE class, `fit-wrapped`, put on by ui/title-fit.ts; CSS draws the
  // column form (the phone's `.stacked` is the same form).
  assert.match(appCssSrc, /\.page-head \.title-stack \{[^}]*display: flex; flex-wrap: nowrap;[^}]*row-gap: 2px;[^}]*min-width: 0;[^}]*\}/u, 'a nowrap row with the 2px stack rhythm');
  assert.doesNotMatch(appCssSrc, /\.page-head \.title-stack \{[^}]*flex-wrap: wrap/u, 'not a wrapping row: it keeps its one-line width');
  assert.match(appCssSrc, /\.page-head \.title-stack\.stacked, \.page-head \.title-stack\.fit-wrapped \{[^}]*flex-direction: column;[^}]*align-items: flex-start;[^}]*\}/u, 'the phone stacks unconditionally, and the fit class draws the same column');
  // #363 (owner 2026-10-14: "应该紧挨着") and #369 (the same screenshot, the
  // desktop fit-wrap): wherever the tag is on its own line, the 2px is
  // measured from the NAME, not from the chevron's 30px hit box. The command
  // in the name line takes its line height as layout height (tokens only) and
  // stays on top of the tag, so its overflowing hit box is still its own. ONE
  // rule for every form — scoped to `.stacked` it left the wrapped desktop
  // head with the 30px box (6.5px under the name at 820). Measured: phone
  // 7.5 → 2px, desktop wrap 6.5 → 2px; the inline head is 42px either way
  // (jsdom has no layout: this pin plus the validator's pixels).
  assert.match(appCssSrc, /\.page-head \.title-stack \.name-line > \.command-button \{\s*margin-block: calc\(\(var\(--control-line-height\) - var\(--control-height\)\) \/ 2\);\s*z-index: 1;\s*\}/u,
    'the chevron s hit box overflows instead of setting the name line s height — in BOTH forms');
  assert.doesNotMatch(appCssSrc, /\.title-stack\.stacked \.name-line > \.command-button/u, 'not scoped to the phone s stack: the desktop wrap has the same chevron');
  // (reviewer P2 on eeb81e7e: scoped to the SCRIPT, not a template window)
  const script = source.slice(0, source.indexOf('</script>'));
  // The ONE script that touches the stack is the fit action (#369, ruled by
  // the orchestrator after the CSS-only matrix failed): it toggles one class,
  // stores no width, and the head only WEARS it: nothing in this file's script
  // names the stack or its name line.
  assert.ok(!/title-stack|name-line|titleStack|nameLine/u.test(script), 'the head s script never touches the stack: the fit action does, through one class');
  assert.match(source, /import \{ titleFit \} from '\.\.\/ui\/title-fit\.ts';/u, 'the one fit action, from the shared module');
  assert.match(source, /use:titleFit=\{\{ active: !compact, key: /u, 'compact (the phone) is a no-op: it is stacked by its own class');
  const fit = readFileSync(new URL('../ui/title-fit.ts', import.meta.url), 'utf8');
  assert.match(fit, /classList\.remove\(FIT_CLASS\);\s*if \(active && overflowsItself\(stack\)\) stack\.classList\.add\(FIT_CLASS\);/u, 'take the class off, read once, put it on: no loop');
  assert.doesNotMatch(fit, /\.style\b|setProperty|setInterval|setTimeout/u, 'writes no width or style and polls nothing');
  assert.equal(fit.match(/new view\.ResizeObserver\(/gu)?.length, 1, 'ONE size observer');
  assert.equal(fit.match(/new view\.MutationObserver\(/gu)?.length, 1, 'and ONE child-set observer (#369 review P1: a control leaving the head changes the room with no resize)');
  assert.match(fit, /new view\.ResizeObserver\(schedule\)/u, 'every trigger goes through the one rAF-coalesced schedule');
  assert.match(fit, /new view\.MutationObserver\(schedule\)/u);
  assert.equal(fit.match(/view\.requestAnimationFrame\(/gu)?.length, 1, 'the only frame request is schedule\'s: no trigger measures on its own');
  const code = fit.slice(fit.indexOf('export const FIT_CLASS'));
  assert.doesNotMatch(code, /subtree|attributes:\s*true|characterData/u, 'direct children only: no subtree, attribute or text watching');
  assert.ok(!/\.title-stack[^{]*\{[^}]*(?:font-size|#[0-9a-f]{3,8})/iu.test(appCssSrc), 'tokens only'); // the atom lives in app.css since #357 (the Board s head wears it too)
  assert.doesNotMatch(source, /\.title-stack\s*\{|\.name-line\s*\{/u, 'the Hub keeps no private copy of the atom');
  // The NAME wins the width fight against the PATH (owner, 2026-08-30: "名字
  // 还是优先要显示全的") but never against the BUTTONS (owner, 2026-09-02,
  // board #72: a long name on a phone pushed the icon buttons off-screen while
  // the group was `flex: none`). So: the group shrinks at weight 1 with
  // min-width 0 (the ellipsis can engage), the path at weight 1000 (it yields
  // first, and scrolls), the buttons are flex: none.
  assert.match(source, /\.title-group \{[^}]*flex: 0 1 auto; min-width: 0;[^}]*\}/u, 'the name group CAN shrink — buttons come first');
  // (#369: the share is weight 1 again. Tuning it toward 0 only moved WHERE the
  // tag wrapped; the fit action's 1px tolerance is what absorbs the few
  // hundredths the group gives up while the path still has room.)
  assert.ok(!/\.title-group \{[^}]*flex: none/u.test(source), 'flex: none is what hid the buttons');
  // #234: no width cap on the name — the old 60% cap ellipsized the title
  // while the path still held width, inverting the stated priority. The
  // path's floor is what keeps it visible AND scrollable when compressed.
  assert.ok(!/\.title-group \{[^}]*max-width/u.test(source), 'a cap on the name inverts the name-over-path priority');
  assert.match(source, /\.path \{[\s\S]{0,900}?min-width: 8ch; flex: 0 1000 auto;/u,
    'the path gives way first — a 1000× shrink weight down to a scrollable floor');
  // The heading must not clip the command's native target or focus ring.
  const h1 = source.slice(source.indexOf('<h1>', source.indexOf('<div class="title-group">')), source.indexOf('</h1>'));
  assert.ok(!h1.includes('icon="chevron-down"'), 'the caret sits beside the h1, never inside it');
});

test('the Chat header path is selectable prose and a double-click copies the full value (board #88)', () => {
  const headPath = source.slice(source.indexOf('<!-- The FULL path'), source.indexOf('<span class="spacer"></span>'));
  assert.match(source, /import \{ copyText \} from '\.\.\/core\/clipboard\.ts';/u,
    'the shared clipboard helper keeps HTTP and WebView fallback behavior');
  assert.match(headPath, /<span class="path" use:wheelX use:doubleClickCopy=\{selectedRow\?\.project\.path \?\? ''\}/u,
    'the visible full path owns the double-click copy action');
  const action = source.slice(source.indexOf('function doubleClickCopy'), source.indexOf('</script>'));
  assert.match(action, /el\.addEventListener\('dblclick', onDoubleClick\)/u, 'double-click is attached without turning prose into a button');
  assert.match(action, /void copyText\(value\)/u, 'the exact untruncated project path is copied');
  assert.match(action, /kind: ok \? 'success' : 'error'/u, '#167 never claims Copied on a failed write');
  assert.match(source, /use:feedbackPosition=\{\{ trigger: headerCopyAnchor,/u);
  const css = rule('.path');
  assert.match(css, /user-select:\s*text/u, 'mouse drag selection explicitly overrides the app shell');
  assert.match(css, /-webkit-user-select:\s*text/u, 'WebKit selection is explicit too');
  assert.match(css, /cursor:\s*text/u, 'the cursor advertises selectable prose');
});

test('the drawer follows the project — partition parked and restored per room (board #23)', () => {
  // Owner: "chat的右侧边栏打开哪个的状态前端帮我记住，这样我切换不同的
  // project 回来原来的视图还在". ONE record point per direction — openDrawer
  // (every view switch routes through it) and closeDrawer (the one close
  // path) — and ONE restore point in selectProject. A second write site for
  // the same pref is how two sources of truth drift.
  assert.match(source, /withReadingAnchor\(\(\) => \{ termOpen = true; \}\);\n(?:\s*\/\/[^\n]*\n)*\s*hubPrefs\.setDrawer\(selected, drawerView\);/u,
    'opening records which partition this room shows');
  assert.match(source, /withReadingAnchor\(\(\) => \{ termOpen = false; \}\);\n\s*hubPrefs\.setDrawer\(selected, ''\);/u,
    'closing records closed');
  assert.equal([...source.matchAll(/hubPrefs\.setDrawer\(/g)].length, 2,
    'exactly the two record points');
  // Restore: compact has no drawer, an unknown room comes back closed, and
  // the old room's pane target never leaks into the new room's terminal.
  assert.match(source, /const dv = compact \? '' : hubPrefs\.drawer\(session\);/u);
  assert.match(source, /termOpen = !!dv;/u);
  assert.match(source, /termTarget = ''; winsExpanded = false;/u, 'stale pane target cleared on switch');
});

test('a stage job dies with its room, and nothing sends while one is in flight (board #25 review)', () => {
  // Lead review of 898d888, race (1): stageFiles is async — a project switch
  // mid-upload used to let the finished job refill the NEW room's composer
  // with the OLD room's attachment. clearAttachments (which selectProject
  // calls) bumps the generation; the job snapshots it at entry and re-checks
  // after EVERY await; the commit (pending, token, sequence) sits after the
  // last check with no await in between.
  assert.match(source, /const clearAttachments = \(\) => stager\.clear\(\);/u, 'the switch clears through the stager');
  // #161: the chat stages through the one pipeline over a record of its own; clear() resets it (a new
  // epoch), every job's home is bound to the epoch it was staged in, and every request a job starts asks
  // that home through step() (#160's AST pin in Board.drafts-retire.mount.test.ts covers the chat now).
  assert.match(pipeline, /clear\(\) \{ own\.reset\?\.\(\); \},/u, 'clear/switch retires every in-flight stage job');
  assert.match(pipeline, /reset: \(\) => \{ epoch\+\+; const lost = list; list = \[\]; drop\(lost\); \},/u, 'through the record\u2019s one departure');
  assert.match(pipeline, /const e = epoch, live = \(\) => epoch === e;/u, 'a job\u2019s home is the epoch it was staged in');
  assert.match(pipeline, /if \(!live\(\) \|\| !list\.some\(\(a\) => a\.key === key\)\) \{ if \(next\.thumb\) URL\.revokeObjectURL\(next\.thumb\); return false; \}/u,
    'a retired job settles nothing: the commit is atomic with that verdict');
  // Race (2): with text already typed, sendable stayed true while a job was
  // in flight — the message could leave without its attachment, which then
  // landed in an emptied composer as an orphaned token. Both gates, so the
  // keyboard's Enter (send() entry) and the pointer (disabled) agree; while
  // attaching the button is disabled OUTRIGHT, so an empty composer cannot
  // turn into a clickable interrupt mid-upload.
  const sendFn = /async function send\(\) \{([\s\S]*?)\n  \}/u.exec(source)?.[1] ?? '';
  assert.ok(sendFn, 'send found');
  assert.match(sendFn, /if \(attaching\) return;/u, 'send() refuses while a stage job is in flight');
  assert.match(source, /\{pending\} \{attaching\} \{failed\} \{sendable\}/u,
    'the view receives the same gate verdicts; its button contract lives in Composer.source');
  // The gate answers for the set on screen (#161: the chat record's whole list, jobs in flight included,
  // which since #182 is also what its strip shows); a job of a retired record is gone with it, so it neither
  // holds the new room's send closed nor unlocks a job the new room started.
  assert.match(pipeline, /get attaching\(\) \{ return entries\(\)\.some\(\(a\) => a\.uploading\); \},/u,
    'attaching asks whether the CURRENT record has a job in flight');
  assert.match(pipeline, /entries: \(\) => list,\n/u, 'the chat shows every entry, a file in flight as its uploading chip (#182)');
  assert.doesNotMatch(pipeline, /\ball[:(]|whole\(/u, 'one reader of the list: all() is gone (ruling 182-1)');
  assert.match(source, /const attaching = \$derived\(stager\.attaching\);/u);
  // Same genre on the way out (round 2): the SUCCESS path after `await
  // hubPost` used to reset attachSeq and refresh the feed unconditionally —
  // a room switched to mid-post that had staged its own attachments got its
  // token numbering reset (colliding numbers) and the wrong feed refreshed.
  // The post goes to the CAPTURED room; per-room state mutates only if the
  // user is still there; and a failed post must not restore the old room's
  // draft/attachments into the new one.
  assert.match(sendFn, /await hubPost\(room, text, 'human', re, undefined, id\);/u, 'the post names its room, not whatever is on screen');
  assert.equal([...sendFn.matchAll(/if \(selected !== room\) return;/g)].length, 2,
    'BOTH branches (command, message) stop their success path at the room boundary');
  const postIdx = sendFn.indexOf("await hubPost(room, text, 'human', re);");
  const guardIdx = sendFn.indexOf('if (selected !== room) return;', postIdx);
  // #161: the numbering is derived from the set (max + 1), so there is no counter to reset after a post.
  assert.doesNotMatch(`${source}${pipeline}`, /resetSeq|attachSeq/u, 'no sequence counter');
  const feedIdx = sendFn.indexOf('await loadFeed();', postIdx);
  assert.ok(guardIdx > postIdx && feedIdx > guardIdx,
    'the message-path guard sits BETWEEN the post and the per-room mutations (loadFeed/scroll)');
  assert.match(sendFn, /if \(selected === room\) \{ stager\.pending = atts; composerText = raw; if \(re && !replyTo\) replyTo = quoteBack; \}/u,
    'a failed post restores only into its own room');
  // The slash-command branch is the same function, same race, same rule.
  assert.match(sendFn, /await hubCommand\(room, cmdTarget, cmd\.command\);/u);
  assert.match(sendFn, /if \(selected === room\) \{\s*composerText = raw;\s*commandFeedbackLifetime\.update\(feedbackToken, \{/u,
    'a failed command restores text and shows feedback only in its original room');
});

test('a failed attachment is a chip that blocks send, never a console line', () => {
  // Review, 2026-09-03: an oversized file or a failed upload only
  // console.warned, so the user could not tell what the message would carry.
  const stage = /async stage\(files: File\[\]\) \{([\s\S]*?)\n    \},/u.exec(pipeline)?.[1] ?? '';
  assert.ok(stage, 'stage found');
  assert.ok(!/console\.warn/u.test(stage), 'staging reports to the user, not to the console');
  // #161: one pipeline: a failure settles the job's own entry as a failed chip (`fail`), which a retired
  // job's home refuses (settle answers false), so it never touches another room.
  assert.match(stage, /const fail = \(key: string, f: File, error: string\) => home\.settle\(key, \{ \.\.\.failedAttachment\(f, error\), key \}\);/u);
  assert.ok([...stage.matchAll(/\bfail\(/g)].length >= 3, 'too large, a per-file throw and a dir failure each become a chip');
  assert.match(stage, /\} catch \(err\) \{\n\s*fail\(j\.key, j\.f, t\('hubAttachFailed'\)/u, 'the per-file catch settles its own entry');
  const sendFn = /async function send\(\) \{([\s\S]*?)\n  \}/u.exec(source)?.[1] ?? '';
  assert.match(sendFn, /if \(failed\) return;/u, 'send() refuses while a failed chip stands');
  assert.match(pipeline, /sendable\(text: string\) \{ return !!text\.trim\(\) \|\| entries\(\)\.some\(\(a\) => !a\.error && !a\.uploading\); \}/u,
    'a failed chip alone is not content');
  assert.match(source, /const sendable = \$derived\(stager\.sendable\(composerText\) && !sendBlocked\);/u);
});

test('composer calculations use the pure helpers without moving send or its gates (#117)', () => {
  // teamRoot joined for the picker's running teams (board #382).
  assert.match(source, /import \{ ALL_TARGET, attachmentBody, busyTargetsFor, canAddress, lockedSend, targetMembers, targetTeam, teamRoot, teamTarget \} from '\.\/hub-composer\.ts';/u);
  const send = /async function send\(\) \{[\s\S]*?\n  \}/u.exec(source)?.[0] ?? '';
  const interpolation = send.indexOf('const body = attachmentBody(raw, atts);');
  assert.ok(interpolation > send.indexOf('if (attaching) return;'));
  assert.ok(interpolation > send.indexOf('if (failed) return;'));
  assert.match(send, /const body = attachmentBody\(raw, atts\);\s*const text = team \? addressedTeam\(body, members\) : addressed\(body, recipient\);/u,
    'the same attachment body is addressed to the selected snapshot; team expands to exact members');
  assert.match(send, /Promise\.allSettled\(members\.map\(\(name\) => hubCommand\(room, name, cmd\.command\)\)\)/u,
    'a team slash command is the native per-agent command path, not a new server target');
  assert.match(send, /if \(team && !members\.length\) \{\s*setRecipient\(''\);\s*if \(!cmd\?\.to && !mentionedAgents\(raw, targetMembers\(ALL_TARGET, agents\), names\)\.length\) return;/u,
    'a vanished team stops implicit delivery but an explicit @name still wins');
  assert.match(pipeline, /const tok = attachToken\(a\);/u, 'removal uses the shared spelling');
  assert.match(pipeline, /const tok = attachToken\(item\), text = home\.text\(\);/u, 'staging uses that same spelling');
});

test('command failures use the shared anchored feedback surface (#239 review)', () => {
  assert.match(source, /const commandFeedbackLifetime = createFeedbackLifetime\(value => \{ commandFeedback = value; \}\);/u);
  assert.match(source, /onDestroy\(\(\) => commandFeedbackLifetime\.dispose\(\)\);/u);
  assert.match(source, /const failedNames = members\.filter\(\(_name, i\) => results\[i\]\.status === 'rejected'\)/u);
  assert.match(source, /hubCommandFailedFor'\)\.replace\('\{command\}', commandName\)\.replace\('\{names\}', failedNames\.join\(', '\)\)/u);
  assert.match(source, /if \(selected === room\) \{\s*composerText = raw;\s*commandFeedbackLifetime\.update\(feedbackToken, \{/u);
  assert.match(source, /<div class="composer-feedback pop-layer" use:feedbackPosition=/u);
  assert.match(source, /<OperationFeedback value=\{commandFeedback\} ondismiss=\{dismissFeedback\} \/>/u);
  assert.doesNotMatch(source, /class="command-error"|class="config-error composer-error"/u, 'no second error species');
});

test('the title caret expands the NAME — left-aligned on its real rect (board #32)', () => {
  // The project-actions menu used to right-align on the caret and could clip
  // at the right edge. It now anchors on the name element's REAL rect
  // (anchorOf → zoom-corrected) with the left alignment, so the menu's left
  // edge sits where the visible name starts; while renaming (the span is an
  // input) the caret itself anchors.
  assert.match(source, /<span class="h1-text" bind:this=\{titleNameEl\}>/u, 'the name span is the anchor');
  assert.match(source, /openCtx\(\{ anchor: anchorOf\(titleNameEl \?\? e\.currentTarget\), align: 'left' \}/u,
    'the title entry alone chooses the left alignment');
  // Every OTHER opener relies on ContextMenu's anchor-kind defaults: the six
  // pointer entries (right-click / long-press) land TOP-LEFT at the click
  // (owner, 2026-09-07, pinned in ui/popover.source.test.ts) and the card
  // caret's trigger rect keeps the right-aligned dialect. Exactly one opener
  // explicitly asks for left alignment.
  const opens = [...source.matchAll(/openCtx\((?!at, who)/g)].length; // call sites, not the definition
  const leftAligned = [...source.matchAll(/openCtx\(\{ anchor:[^}]*align: 'left'/g)].length;
  assert.equal(leftAligned, 1, 'ONE explicitly left-aligned entry');
  assert.equal(opens - leftAligned, 5, '#180 the captured All trigger, #258 the team menu, beside Sidebar (own row, and a union entry s row — #335 ③c-2) and Roster context entries');
  assert.ok(!/getBoundingClientRect\(\)[^]{0,80}openCtx/u.test(source),
    'no raw client rect reaches openCtx — anchorOf owns the zoom correction');
  // #166 replaces the 20px private caret with the shared command's centered
  // glyph and real 28/44px target; the original name anchor stays unchanged.
  assert.match(source, /<CommandButton variant="icon" icon="chevron-down" label=\{t\('hubProjectMenu'\)\} hasPopup="menu"/u);
  assert.doesNotMatch(source, /\.title-caret \{/u);
});

test('a path reference in a bubble opens the file preview, not the void (board #99)', async () => {
  const source = await readFile(new URL('./Hub.svelte', import.meta.url), 'utf8');
  // The bubble's click handler routes an anchor whose href is a PATH through
  // openPathRef; real URLs keep the browser's own behaviour.
  assert.match(source, /onpath=\{routePathRef\}/u, 'Feed delegates the decoded path into the original room router');
  // Desktop: the RIGHT DRAWER's embedded Files gets an imperative file request
  // (the drawerIssueReq pattern); compact jumps to the Files PAGE like every
  // other drawer feature does.
  assert.match(source, /drawerFilesReq = \{ file, find, n: \(drawerFilesReq\?\.n \?\? 0\) \+ 1 \}/u,
    'the drawer request carries the file and a bumped n');
  assert.match(source, /drawerView = 'files'; openDrawer\(\);/u, 'and the files drawer opens');
  assert.match(source, /openFilesTab\?\.\(target, [^)]*file[^)]*\)/u, 'compact hands off using the project captured at the click');
  assert.match(source, /\{drawerFilesReq\}/u, 'the drawer view receives the original file request');
  // A relative path resolves against the project's cwd before it travels.
  assert.match(source, /fsCwd\(/u, 'relative refs resolve against the project cwd');
});

test('the drawer REVEALS, it never resizes: pinned content, one moving gate, no transition on an xterm ancestor (board #174)', () => {
  // Owner, 2026-09-11: "右侧边栏 … 点击展开最好也是有动画展开". motion.md 3 and 9
  // stay true by technique: the track moves through an animatable @property
  // factor; the content is pinned at its final width for the whole move.
  assert.doesNotMatch(source, /@property --side-open/u, '#200: registered once, in app.css, for every page');
  assert.match(source, /@property --drawer-open \{\s*syntax: '<number>';\s*inherits: false;\s*initial-value: 0;\s*\}/u);
  // The transition exists in ONE place, gated, and names only the two factors.
  const moving = rule('.cols:global(.moving)');
  assert.match(moving, /^\s*transition:\s*--side-open var\(--t-move\) ease-out,\s*--drawer-open var\(--t-move\) ease-out;\s*$/u,
    'the gate carries the only transition, on the factors, on --t-move');
  assert.equal([...source.matchAll(/transition:[^;]*(?:grid-template-columns|width)/gu)].length, 0, 'no width or track-list transition anywhere');
  for (const sel of ['.track', '.track:global(.pin-start)', '.track:global(.pin-end)']) {
    assert.doesNotMatch(rule(sel), /transition|transform|animation/u, `${sel}: an xterm ancestor never moves itself`);
  }
  assert.match(rule('.track:global(.pin-start)'), /justify-self:\s*start/u);
  assert.match(rule('.track:global(.pin-end)'), /justify-self:\s*end/u);
  assert.match(rule('.hub-root:not(.compact) .cols'), /overflow:\s*hidden/u, 'the grid clips what the moving track has not uncovered yet');
  assert.match(source, /@media \(prefers-reduced-motion: reduce\) \{[^\n]*\.cols:global\(\.moving\) \{ transition: none; \}/u, 'reduced motion = a cut');
  // Open: rest state first (through the reading anchor), flush, pin at the
  // FINAL width, then move from 0. Close: pin at the CURRENT width, rest
  // state, move from 1, unmount after the move (the lead's amendment: a cut
  // beside an animated open reads as a stutter).
  assert.match(source, /await withReadingAnchor\(\(\) => \{ termOpen = true; \}\);\s*\n\s*hubPrefs\.setDrawer\(selected, drawerView\);\s*\n\s*await revealDrawer\(0\);/u, 'open: anchor → pin → move from 0');
  assert.match(source, /const unpin = drawerTrackEl \? pinTrack\(drawerTrackEl, 'start'\) : null;\s*\n\s*drawerClosing = true;\s*\n\s*await withReadingAnchor\(\(\) => \{ termOpen = false; \}\);/u, 'close: pin first, then the rest state');
  assert.match(source, /await moveTrack\(colsEl, '--drawer-open', 1\);\s*\n\s*drawerClosing = false;\s*\n\s*unpin\?\.\(\);/u, 'close: unmount only after the move');
  assert.match(source, /const drawerShown = \$derived\(termOpen \|\| drawerClosing\);/u);
  assert.match(source, /const drawerDrawn = \$derived\(termOpen && !noDrawer\);/u, '#132: open AND drawn');
  assert.match(source, /class:drawer-open=\{drawerDrawn\}/u, 'the rest class follows the intent, not the mount');
});

test('the sidebar collapses and expands by the same reveal, from ONE control that turns (board #174)', () => {
  // Rest state: the factor is 0 and the content is unreachable, not narrowed.
  assert.match(rule('.hub-root.side-collapsed .cols'), /^\s*--side-open:\s*0;\s*$/u);
  assert.match(source, /\.hub-root\.side-collapsed \.cols:not\(:global\(\.moving\)\) > \.track\.side \{ visibility: hidden; \}/u,
    'collapsed at rest = hidden from sight, tab order and assistive tech; visible only while it moves');
  assert.match(source, /<div class="track side" bind:this=\{sideTrackEl\}>\s*<Sidebar /u, 'the sidebar sits in its own track');
  assert.match(source, /class:side-collapsed=\{sideCollapsed && !compact\}/u, 'desktop only — the phone has its sheet');
  assert.match(source, /const sideCollapsed = \$derived\(hubPrefs\.sidebarCollapsed\);/u, 'the state IS the app-wide preference');
  // Collapse: pin at the current width, rest state, move from 1. Expand: rest
  // state, flush, pin at the FINAL width, move from 0 (placed first).
  assert.match(source, /const unpin = pinTrack\(sideTrackEl, 'end'\);\s*\n\s*await withReadingAnchor\(\(\) => hubPrefs\.setSidebarCollapsed\(true\)\);\s*\n\s*await moveTrack\(colsEl, '--side-open', 1\);\s*\n\s*unpin\(\);/u);
  assert.match(source, /await withReadingAnchor\(\(\) => hubPrefs\.setSidebarCollapsed\(false\)\);\s*\n\s*const unpin = pinTrack\(sideTrackEl, 'end'\);\s*\n\s*await moveTrack\(colsEl, '--side-open', 0\);\s*\n\s*unpin\(\);/u);
  // The control moved to the rail (board #202): the Hub renders no toggle of
  // its own; it keeps the animated writer the rail reaches through onReselect.
  assert.doesNotMatch(source, /sideToggle|side-toggle-ride|arrow-to-bar|--side-toggle-x/u);
  assert.doesNotMatch(source, /collapse=\{/u, 'the sidebar is handed no control');
  assert.match(source, /async function setSidebar\(collapsed\)/u);
});

test("re-selecting the Hub's rail tab toggles the sidebar (boards #199, #201)", () => {
  // Owner 2026-09-14 14:10: "左侧选项卡图标，选中点击也能展开，也能折叠".
  assert.match(source, /onReselect = null/u, 'a registration prop, like onGoBack');
  // #123: on the desktop shell below the compact width it drives the compact drawer;
  // the phone (mobile) keeps its own opener and the reselect opens nothing there.
  assert.match(source, /onReselect\?\.\(\(\) => \{ if \(!compact\) void setSidebar\(!sideCollapsed\); else if \(!mobile\) sideOpen = !sideOpen; \}\);/u,
    'desktop only — the phone has no rail; a sheet has its own opener');
});

test('the phone Chat head is ONE dense tool group and the name may run up to it (board #228)', () => {
  // Owner 2026-09-21: "chat在手机上的按钮间的间距小一些，更紧凑一些，右上角的按钮 发送区的按钮，
  // 还有chat的标题要能够放下更宽的标题 下箭头右边不用留这么大间距". The 32px pitch is the
  // .compact-tools exception (#192/#193) the Files head already takes on touch;
  // the whole head wears it on compact so the menu, the caret and the three
  // toggles shrink together and the name gets the width their padding spent.
  assert.match(source, /<div class="page-head chat-head" class:compact-tools=\{compact\}>/u);
  const tools = source.slice(source.indexOf('<div class="head-tools">'), source.indexOf('{#if headerCopyFeedback && headerCopyAnchor}'));
  assert.ok(tools.includes('icon="layout"') && tools.includes('icon="files"') && tools.includes('icon="terminal"'), 'the three toggles are the group');
  assert.match(source, /\.head-tools \{ display: flex; align-items: center; gap: var\(--tool-gap\); flex: none; \}/u);
  // #228's compact max-width:none override died with the cap itself (#234):
  // the name now runs to the tools on EVERY layout, and on the desktop the
  // path compresses to its scrollable floor first.
  assert.ok(!source.includes('.hub-root.compact .title-group'), 'no compact override left — there is no cap to lift');
  assert.match(source, /\{#if !compact\}<span class="path"/u, 'the path is desktop-only');
});

test('a reply sends the quoted message\u2019s id; the server builds the quote, one per send (#290)', () => {
  assert.match(source, /const re = replyTo\?\.id;\s*const quoteBack = replyTo;\s*\/\/[^\n]*\n\s*const id = pendingPosts\.stage\(room, [^\n]*\n\s*composerText = '';\s*stager\.pending = \[\]; \/\/ detached, not cleared[^\n]*\n\s*replyTo = null;/u, 'taken, then cleared, before the RPC');
  assert.match(source, /await hubPost\(room, text, 'human', re, undefined, id\);/u);
  assert.match(source, /if \(re && !replyTo\) replyTo = quoteBack;/u, 'a failed post keeps the quote with the draft');
  assert.doesNotMatch(source, /if \(!recipient && m\.from/u, 'a Reply no longer seats the sender only when nobody is chosen (#490)');
  const replyFn = /function replyToMessage\(m\) \{([\s\S]*?)\n  \}/u.exec(source)?.[1] ?? '';
  assert.ok(replyFn.indexOf('stopped.includes(m.from)') < replyFn.indexOf('replyTo = {'),
    'a stopped sender is refused before the quote is set (#490)');
  assert.match(replyFn, /if \(shownAgent\(\) && shownAgent\(\) !== m\.from\) setFilter\(m\.from, 'user'\);\s*setRecipient\(m\.from\);/u,
    'a running sender: the #483 switch under another shown agent, then the one target writer (#490)');
  assert.doesNotMatch(replyFn, /toggleFilter/u, 'never a toggle: a Reply to the shown agent keeps the view');
  assert.match(source, /replyTo = null; \/\/ a quote belongs to the room it was taken in/u);
  assert.match(source, /backLayers\.register\('reply', \(\) => \{ if \(replyTo\) \{ clearReply\(\); return true; \}/u, 'Back drops it');
  assert.doesNotMatch(source, /\[re /u, 'no second formatter in the client');
});

test('send DETACHES the staged set, never clears it: the thumbs live until the post settles (board #329 review)', () => {
  // clear() revokes the thumbs and bumps the generation; a send that used it
  // would kill the previews a failed post restores, and invalidate jobs.
  const sendFn = /async function send\(\) \{([\s\S]*?)\n  \}/u.exec(source)?.[1] ?? '';
  assert.ok(!/stager\.clear\(\)|clearAttachments\(\)/u.test(sendFn), 'send never clears');
  assert.match(sendFn, /const atts = pending;/u, 'the set is snapshotted');
  assert.match(sendFn, /stager\.pending = \[\];/u, 'then detached');
  assert.match(sendFn, /for \(const a of atts\) if \(a\.thumb\) URL\.revokeObjectURL\(a\.thumb\);\s*if \(selected !== room\) return;/u, 'revoked only after success');
});

test('the Start-a-team picker is three columns and its action never wraps (board #341)', () => {
  // The owner's screenshot: the action ("Start team") wrapped to two lines in
  // the long rows and sat at a different place in each, and the team avatars
  // were empty boxes. A row is the avatar, ONE name column that wraps, and an
  // action that does not.
  assert.match(source, /\.ap-name \{ flex: 1; min-width: 0; overflow-wrap: anywhere; \}/u, 'the name column is the one that wraps');
  assert.match(source, /\.ap-go \{ flex: none; white-space: nowrap;/u, 'the action keeps one line and its place');
  assert.match(source, /\.agent-pick > :global\(svg\) \{ flex: none; color: var\(--accent\); \}/u, 'only the row\u2019s own check is the trailing icon, not the glyph inside an avatar');
  assert.doesNotMatch(source, /\.agent-pick :global\(svg\)/u, 'a descendant rule would push the avatar\u2019s glyph to the edge');
  assert.equal([...source.matchAll(/<span class="ava tava"><Icon name="bots" size=\{12\} \/><\/span>/gu)].length, 2, 'both team avatars (the picker and the empty room) use the drawn team glyph');
  assert.doesNotMatch(source, /name="collab"/u, 'collab was never drawn');
});

test('the reading-filter lock lives in the one target writer and the one send entry (#482)', () => {
  // The writer refuses first, so every caller — card, menu, @all, team, spawn,
  // restart, reply — is held by one predicate instead of a gate per path.
  assert.match(source, /function setRecipient\(name\) \{[\s\S]{0,400}?if \(!targetable\(name\)\) return;\s*if \(recipient !== name\)/u);
  assert.match(source, /const targetable = \(target\) => canAddress\(target, shownAgent\(\), shownLive\(\)\);/u);
  // Showing one agent selects it (or nobody, if it is stopped) through that writer.
  assert.match(source, /search\.setAgent\(next\);[\s\S]{0,400}?if \(shownAgent\(\)\) setRecipient\(shownLive\(\) \? next : ''\);/u);
  // The send reads the payload as sent, not the roster-filtered chip view.
  assert.match(source, /\(cmdFirst \? \[cmdFirst\.to\] : mentionTokens\(attachmentBody\(raw, pending\)\)\)\.map\(\(n\) => names\.resolve\(n\)\)\);/u);
  assert.doesNotMatch(source, /chipExtras\(raw, shownAgent/u);
  // The send checks what the text reaches BEFORE anything is cleared or sent.
  const send = source.slice(source.indexOf('async function send() {'));
  const gate = send.indexOf('const lock = lockedSend(');
  assert.ok(gate > 0 && gate < send.indexOf("composerText = ''"), 'the lock is checked before the draft is cleared');
  assert.ok(gate < send.indexOf('hubCommand('), 'and before any command or post goes out');
  // The automatic writes that bypass the writer do not seat anyone else.
  assert.match(source, /if \(!shownAgent\(\)\) recipient = pickLead\(agents, hubPrefs\.lead\(selected\)\);\s*else if \(shownLive\(\)\) recipient = shownAgent\(\);/u);
  assert.match(source, /if \(!auto \|\| managedNames\.includes\(recipient\) \|\| shownAgent\(\)\) return;/u);
});

// Board #21: the agent Rename entry is the card's ONE ContextMenu item, and
// its editor is the shared Dialog shell with the shared input and error atoms
// (non-negotiable 6). It adds no visual species: no style of its own.
test('Rename an agent is one card-menu item opening the shared Dialog with the shared input and error (#21)', () => {
  const items = source.slice(source.indexOf('function agentItems(name)'), source.indexOf('function projectItems('));
  assert.match(items, /const rename = \{ label: t\('hubRename'\), icon: 'edit', onselect: \(\) => openAgentRename\(name\) \};/u);
  assert.equal((items.match(/\brename,/gu) ?? []).length, 2, 'offered on a running and on a stopped card');
  const dialog = source.slice(source.indexOf('{#if agentRenaming}'), source.indexOf('{#if createOpen}'));
  assert.match(dialog, /^\{#if agentRenaming\}[\s\S]*?<Dialog \{compact\} label=/u, 'the one Dialog shell');
  assert.match(dialog, /<input class="config-input rename-input"/u, 'the config input atom');
  assert.match(dialog, /<p id="agent-rename-error" class="dlg-error config-error appear" role="alert">/u, 'the one inline error line, named by describedby');
  assert.match(dialog, /describedby=\{agentRenameError \|\| agentRenameHint \? 'agent-rename-error' : undefined\}/u);
  assert.match(dialog, /<div class="dlg-actions">[\s\S]*<CommandButton/u, 'the shared actions row and button');
  assert.doesNotMatch(dialog, /style=|style:|\d+px/u, 'no inline style, no raw px');
  assert.doesNotMatch(source, /\.rename-input\s*\{/u, 'and no CSS of its own');
  assert.match(source, /const \{ addTeamMessageListener, removeTeamMessageListener, addAgentRenamedListener, removeAgentRenamedListener \} = scope\.runtime\.connection;/u, 'the push stream from the connection, like the room');
});

// #95 round 6 (orchestrator note 41): the shared confirm has ONE writer, which moves its epoch.
test('the shared confirm is written only through setConfirm, which moves the one epoch (#95)', () => {
  const writes = [...source.matchAll(/(?<!let )\bpendingAct = /gu)].length;
  assert.equal(writes, 1, 'pendingAct is assigned only inside setConfirm');
  assert.match(source, /const setConfirm = \(act\) => \{ confirmEpoch\+\+; pendingAct = act; \};/u);
});

// Board #147 AC6: compact layouts, where the drawer is a page (#132), are unchanged: the
// drawer exists only where it fits, and there the board and files buttons open the TABS.
test('compact layouts keep their pages: no drawer where it does not fit, the buttons open the tabs (#147 AC6)', () => {
  assert.match(source, /\{#if drawerShown && !noDrawer\}/u);
  assert.match(source, /if \(mobile \|\| noDrawer\) \{ openBoardTab\?\.\(selected\); return; \}/u);
  assert.match(source, /if \(mobile \|\| noDrawer\) \{ openFilesTab\?\.\(selected, drawerFilesDir \|\| projectPath\); return; \}/u);
  assert.match(source, /function routePageFile\(file\) \{\n\s*if \(mobile \|\| noDrawer\) \{ openFilesTab\?\.\(selected, '', file\); return; \}/u, 'a page link where there is no drawer opens the Files tab, as a chat path does');
});

// Board #148 (condition 3): the chat composer's stager keeps its OWN staged set; only the Board's
// editors stage into a store-owned record. Since #161 both run the one pipeline: the chat's set is a
// LOCAL record the stager builds when no target is given.
test('the chat composer stages into its own list, never a store target (#148)', async () => {
  const block = /const stager = createStager\(\{[\s\S]*?\}\);/u.exec(source)?.[0] ?? '';
  assert.ok(block, 'the composer creates its stager');
  assert.doesNotMatch(block, /target:/u);
});

test('a reader\u2019s filter switch keeps their place: ONE anchored mutation in the one writer (board #195)', () => {
  // The owner (2026-12-06): clearing "only this agent" landed far back in history; measured 9267 px on
  // desktop. The geometry is test:browser's (reading-filter cases); this row pins the wiring it relies on.
  const writer = source.slice(source.indexOf('function setFilter(next'), source.indexOf('/** The agent the reading filter shows'));
  assert.match(writer, /const apply = \(\) => \{[\s\S]*feedView\?\.retireTurnRail\(\); filterAgent = next;[\s\S]*search\.setAgent\(next\);[\s\S]*setRecipient\(shownLive\(\) \? next : ''\); \};/u,
    'everything the switch changes that can move layout (the list, the turn rail, the search face, the recipient) is inside the mutation');
  assert.match(writer, /if \(source === 'user' && feedView\) void feedView\.withReadingAnchor\(apply, null, true\); else apply\(\);/u, 'a reader\u2019s switch is anchored, scanning the survivors (the filter alone does); a jump\u2019s own clear is placed by its hit');
  // Every door ends in setFilter with 'user' (the default), except the jump's own clear, which passes its claim.
  const calls = [...source.matchAll(/setFilter\(([^;]*?)\);/gu)].map((m) => m[1] ?? '').filter((a) => !a.startsWith('next'));
  assert.ok(calls.length >= 8, `setFilter's callers were found: ${calls.length}`);
  for (const args of calls) assert.match(args, /'user'\)?$|^sa\.apply\.agent$|\{ jump: n \}|ownedJump \? \{ jump: claim \} : 'user'/u, `a door that is neither a reader's switch nor a jump's clear: setFilter(${args})`);
  assert.match(source, /async function withReadingAnchor\(mutate\) \{\s*if \(!feedView\) \{ mutate\(\); return; \}\s*return feedView\.withReadingAnchor\(mutate\);/u, 'the one anchor, Feed\u2019s');
});
