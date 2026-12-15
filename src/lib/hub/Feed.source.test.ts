// Source-contract test for the tool lane's layout (see docs/conventions/testing.md).
//
// The lane is three columns: tool name (left, never moves), argument (middle, the
// ONLY thing that scrolls), time (right, never moves). The middle cell owns the
// horizontal overflow — `.st-scroll` wraps the text in the MARKUP — which is what
// makes bleed-through structurally impossible: the panning text is clipped by its
// own box, and the name and time are flex children BESIDE that box, not layers
// painted over it.
//
// This replaced a sticky-column build that failed three times in a row: pinned
// columns jumped when offsets were measured from 0, then were 97% transparent
// (`--surface` is a 3% wash), then still leaked into the lane's own padding beside
// the name — a sticky column covers its own box, never the area next to it (owner,
// 2026-08-20: "参数穿模到工具名左侧了"). Structure beats paint; these assertions
// keep the structure.
//
// The other invariant: a lane row is ONE line per call, because the 10-row cap is
// a max-height calculated in single lines (`--steps-rows * 1.5em`). A tool detail
// routinely contains real newlines (a heredoc, a multi-line shell command), so
// `white-space: pre` would silently turn one call into three rows; `nowrap`
// collapses the newlines and is the one allowed value.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { readFileSync } from 'node:fs';
import test from 'node:test';

const source = await readFile(new URL('./Feed.svelte', import.meta.url), 'utf8');
const rule = (selector: string) =>
  source.match(new RegExp(`${selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\{([^}]*)\\}`, 'u'))?.[1] ?? '';

test('Feed exports its reading operations and owns its existing DOM lifecycle (#134, #322 showMsg)', () => {
  assert.deepEqual([...source.matchAll(/export (?:async )?function (\w+)/gu)].map((m) => m[1]).sort(),
    ['closeTurnRail', 'resetForRoom', 'retireTurnRail', 'scrollToTail', 'showMsg', 'withReadingAnchor']);
  assert.match(source, /following = \$bindable\(true\), newBelow = \$bindable\(false\)/u);
  assert.match(source, /export function resetForRoom\(\) \{\s*turnRail\?\.retire\(\);\s*reading = null;\s*expanded = \{\};\s*setMessageActions\(-1\);\s*rawOpen = '';\s*hideDoorCopy\(\);\s*tokenCopyLifetime\.clear\(\);\s*tailStamp = null;[^\n]*\s*\}/u,
    '#167 also invalidates pending copy/expiry through the shared message model; #169 drops the door s control and a token copy s notice');
  assert.doesNotMatch(source, /hubPrefs|core\/ws|popstate|pushState|backLayers/u);
  assert.match(source, /registerActions\?\.\(\{\s*isOpen: \(\) => !!msgOpen,/u);
  assert.match(source, /if \(msgOpen && !t\?\.closest\?\.\('\.m-acts, \.bubble, \.message-feedback'\)\) setMessageActions\(-1\);/u,
    '#167: feedback dismiss remains in the same pointer territory until its click');
  assert.match(source, /escape: \(e\) => \{ if \(msgOpen\) \{ setMessageActions\(-1\); e\.stopPropagation\(\); \} \}/u);
  assert.doesNotMatch(source, /window\.addEventListener\('(?:keydown|pointerdown)'/u,
    'capture installation remains in Hub');
  assert.match(source, /<div class="feed-wrap" bind:this=\{wrapEl\}>\s*\{#if railWanted\}[\s\S]*?\{\/if\}\s*(?:<!-- svelte-ignore [^>]*-->\s*)?<div class="feed subtle-scroll"/u,
    'the turn rail (#461/#463) is a SIBLING of the scroller inside the wrap, never inside it, and mounts with a plain {#if}');
  assert.match(source, /\.feed > :global\(\*\) \{ flex: none; \}/u,
    'all direct rows, including the parent empty snippet, retain non-shrinking layout');
  assert.match(source, /\{@render emptyFeed\?\.\(\)\}/u);
  assert.match(/\n  \.feed \{([^}]*)\}/u.exec(source)?.[1] ?? '', /overflow-anchor: none/u);
  assert.match(source, /getComputedStyle\(row\)\.position !== 'sticky'/u,
    'no pinned bubble or fixed filter label can be a reading reference (#135)');
});

test('resize restores a retained layout snapshot through one observer and one transaction (#135)', () => {
  assert.match(source, /import \{ boxFromOffsets \} from '\.\.\/ui\/indicator\.ts';/u);
  assert.match(source, /boxFromOffsets\(row, feedEl\)\.offsetTop/u,
    'cached positions exclude intro/press transforms using the existing helper');
  assert.match(source, /ro\.observe\(feedEl\);/u);
  assert.match(source, /ro\.disconnect\(\);/u);
  assert.doesNotMatch(source, /window\.(?:add|remove)EventListener\('resize'/u);
  assert.match(source, /if \(before && sameReadingSize\(before\.size, size\)\) return;/u,
    'an explicit transaction already committed this size; RO must not repeat it');
  assert.match(source, /void withReadingAnchor\(measureHeld, before\);/u);
  assert.match(source, /if \(visible && resizePending\(\)\) return;/u,
    'a resize-generated scroll cannot overwrite the old reading or tail intent');
  assert.match(source, /if \(!acceptResize && reading\?\.session === selected && !sameReadingSize\(reading\.size, size\)\) return;/u);
  assert.match(source, /Object\.values\(stepsChoice\); Object\.values\(stepsAll\);/u);
  // #137 deliberately extends resource completion: settle the image view,
  // reapply live tail through its existing writer, otherwise remember history.
  assert.match(source, /onloadcapture=\{onContentLoad\} onerrorcapture=\{onContentLoad\}/u);
  const resource = source.slice(source.indexOf('async function onContentLoad()'), source.indexOf('function resizePending()'));
  assert.match(resource, /const element = feedEl, session = selected, tail = following;/u);
  assert.match(resource, /await settled\(\);\s*if \(feedEl !== element \|\| selected !== session\) return;/u);
  assert.match(resource, /if \(tail && following\) writeTail\(\);\s*else queueReadingCapture\(\);/u);
  assert.match(source, /if \(!feedEl \|\| !visible\) return;/u);
  assert.match(source, /const current = \(\) => feedEl === element && selected === session;/u);
  // Board #195: the row that holds still is one still in THIS feed (holdingRow's alive()).
  assert.match(source, /r\.el\.isConnected && r\.el\.parentElement === feedEl/u);
});

test('Feed preserves reveal gates and consumes the shared rendering and path mechanisms (#134)', () => {
  assert.match(source, /\{#if selected && !roomReady\}\s*<div class="skel-wrap sk-feed" aria-hidden="true">/u);
  assert.match(source, /class="feed subtle-scroll" class:reveal-tail=\{justLoaded\}/u);
  assert.match(rule('.sk-feed'), /margin-top: auto/u);
  assert.match(source, /class="older-hint"/u, 'top-of-scrollback feedback stays in the view');
  assert.match(source, /class="older-hint older-more" onclick=\{loadOlder\}/u,
    'the short-page entry calls the same parent walk as the scroll handler');
  assert.match(source, /if \(top < 120 && roomReady\) loadOlder\(\);/u);
  assert.match(source, /\.m-state\.note \.st \{ width: 9px; height: 9px; \}/u);
  assert.doesNotMatch(source, /^\s*\.(st|note-dot|live-dot) \{/mu);
  assert.match(source, /import \{ renderMarkdown \} from '\.\.\/core\/markdown\.ts';/u);
  assert.match(source, /import 'katex\/dist\/katex\.min\.css';/u);
  assert.doesNotMatch(source, /marked\.parse|new Marked/u);
  assert.match(source, /handlePathLinkClick\(e, routePathRef\)/u);
  assert.match(source, /onauxclick=\{openPathRef\}/u);
  // Board #340: a `#<id>` link takes the same route, so it never also flips
  // the action row, and only the project's own ids are linked.
  assert.match(source, /return handlePathLinkClick\(e, routePathRef\) \|\| openIssueRef\(e\);/u);
  assert.match(source, /\{@html markIssueRefs\(markMentions\(renderMarkdown\([^)]*\)[^)]*\), knownNames, names\), issueSet\)\}/u, 'history shows every known identity, running or stopped (#21 round 2)');
  assert.match(source, /<span class="n-text">\{showMentions\(activityLabel\(b\.event\), names\)\}<\/span>/u, 'a note quoting a delivery line shows each address by its label (#21 round 1)');
  assert.match(source, /<ChatImage \{src\} alt=\{m\.from\} onviewstart=\{onimagestart\} onview=\{onimage\} \/>/u, 'the tap\'s claim and reference travel with the image (board #447)');
});

test('the feed layers remain below the Composer stacking context', () => {
  // Board #1: the recipient menu opened UNDER a pinned bubble — .to-wrap's own
  // z-index:2 capped it below .ask-top's 6. The rule is decided ONCE at the
  // composer: it is a stacking context whose level beats the feed's layers
  // (pinned 6, actions overlay 8), so anything opening out of it — the
  // recipient menu, the / palette — wins without per-popover arithmetic.
  // Composer.source.test pins the other half at 15 after #133.
  const z = (css: string) => Number(/z-index:\s*(\d+)/u.exec(css)?.[1] ?? NaN);
  for (const sel of ['.msg.ask-top', '.msg.ask-bottom']) {
    const feedZ = z(rule(sel));
    assert.ok(Number.isFinite(feedZ), `${sel} still declares a z-index`);
    assert.ok(15 > feedZ, `Composer (15) must stack above ${sel} (${feedZ})`);
  }
});

test('the agent filter is shown by the strip, never a banner in the feed (owner, 2026-09-23)', () => {
  // "目前上方会显示一个'只看这个 Agent'的卡片，我觉得不要在上面显示了，直接在我们的
  // Agent tab 栏做强化显示" — the mode's state and its exit live on the cards.
  assert.doesNotMatch(source, /filter-pill|onclearfilter|filterAgent/u);
});

test('compact tail padding contains the floating command targets without opening-time layout changes (#166)', () => {
  const compact = /:global\(\.hub-root\.compact\) \.feed \{([^}]+)\}/u.exec(source)?.[1] ?? '';
  assert.match(compact, /padding: 14px var\(--feed-inline\) max\(6px, calc\(var\(--control-height\) \/ 2\)\)/u,
    'the absolute action overhang is reserved even before the row opens');
  assert.doesNotMatch(compact, /msgOpen/u);
});

test('a Han-bearing bubble declares its OWN language (board #97, round two)', () => {
  // A Chinese message in an ENGLISH UI drew Japanese-variant glyphs (骨/直/
  // 门…): glyph variants of a fallback face follow the nearest lang, and the
  // document said `en`. The content tags itself, UI language notwithstanding.
  assert.match(source, /<div class="m-body" lang=\{hanLang\(m\.body \?\? ''\)\}>/u,
    'the bubble body carries hanLang of its own text');
  assert.match(source, /import \{ t, i18n, hanLang \} from '\.\.\/core\/i18n\.svelte\.ts';/u,
    'the ONE tagger from i18n — no second Han detector');
});

test('the fold budget goes through foldLines, and the basis is the column', () => {
  // Board #4: the budget math lives in hub.ts (pure, tested) — Feed only
  // measures. Re-inlining `* 0.2` here would fork the mapping again, and
  // measuring the FEED instead of its parent is the composer-shrink bug
  // (owner, 2026-08-27) coming back.
  assert.match(source, /const heldLines = \$derived\(foldLines\(compact, heldBasis, heldLine\)\);/u,
    'one derivation, the pure mapping');
  assert.match(source, /heldBasis = feedEl\.parentElement\?\.clientHeight/u,
    'the basis is the chat COLUMN (the feed parent), which the composer cannot shrink');
  const script = source.slice(0, source.indexOf('</script>'));
  assert.ok(!/\*\s*0\.2/u.test(script), 'no inline fifth — the fraction lives in foldLines only');
  assert.match(source, /void withReadingAnchor\(measureHeld, before\);/u,
    'a real window resize still re-enters through the reading anchor');
});

test('reading decisions use the pure module while Feed owns DOM and scheduling (#116)', () => {
  // Parameterizing decisions must not move layout reads or reset the held state
  // on a jump: reset only affects pickAnchor's seed, as before the extraction.
  assert.match(source, /import \{ heldAnchor, readingDirection, refoldEligible, sameReadingSize \} from '\.\/hub-reading\.ts';/u);
  const scroll = source.slice(source.indexOf('function onFeedScroll'), source.indexOf('let scrollFrame'));
  assert.match(scroll, /const motion = readingDirection\(delta, askDir, askDirTravel\);\s*askDir = motion\.direction;\s*askDirTravel = motion\.travel;\s*syncAsk\(askDir\);/u,
    'the rAF callback applies direction before choosing the anchor');
  assert.match(scroll, /scrollFrame = requestAnimationFrame/u);
  const refold = source.slice(source.indexOf('function autoRefold'), source.indexOf('function syncAsk'));
  assert.match(refold, /el instanceof HTMLElement\s*&& refoldEligible\(\{ top: el\.offsetTop, height: el\.offsetHeight \}, top, bottom\)/u,
    'Feed owns missing-element checks and supplies real layout boxes');
  assert.match(refold, /withReadingAnchor\(\(\) => \{ expanded = next; \}\)/u);
  const sync = source.slice(source.indexOf('function syncAsk'), source.indexOf('// Coming back to the page'));
  assert.match(sync, /reset \? undefined : \{ key: askKey, edge: askEdge \}/u,
    'pickAnchor is still the sole selector, with the original jump reset');
  assert.match(sync, /heldAnchor\(picked, chosen,\s*\{ key: askKey, edge: askEdge, held: askHeld \},\s*feedEl\.scrollTop, feedEl\.scrollTop \+ feedEl\.clientHeight\)/u,
    'held hysteresis receives the existing state even after a jump');
  assert.match(sync, /askKey = anchor\.key;\s*askEdge = anchor\.edge;\s*askHeld = anchor\.held;/u);
  // #301 rulings 301-12 and 301-14: syncAsk reads the sticky row's natural top from the flow (held-top.ts); unsticking
  // it to read forced a whole-feed layout per call (125 to 126 layouts per 60 scroll frames with a held ask, 3 to 4
  // without). The two jumps keep the exact static read: a 1 px difference there moved a jump by 8.75 px.
  assert.match(sync, /top: naturalTopOf\(el\), height: el\.offsetHeight/u, 'syncAsk reads every row through the one helper');
  assert.doesNotMatch(sync.slice(0, sync.indexOf('$effect')), /style\.position|removeProperty\('position'\)/u, 'syncAsk writes no style to read a top');
  assert.equal(source.split("el.style.position = 'static';").length - 1, 2, 'the static read stays at exactly two sites');
  for (const name of ['function jumpToMsg', 'export function showMsg']) {
    const body = source.slice(source.indexOf(name), source.indexOf('\n  }\n', source.indexOf(name)));
    assert.match(body, /el\.style\.position = 'static';\s*const at = rowTop\(el\);\s*el\.style\.removeProperty\('position'\);/u, `${name} keeps main's exact read (#439's rowTop)`);
  }
  assert.match(source, /const naturalTopOf = \(el\) => \(!isSticky\(el\) \? el\.offsetTop\s*: heldTop\(el, feedEl, /u,
    'a row that is not sticky answers its own offsetTop; only the sticky one is read from the flow');
});

test('exactly one row of the feed can be sticky, so the flow neighbour read for it is never sticky itself (#301 ruling 301-12 (2))', () => {
  // One key, one edge: the sticky classes are on the row whose key IS the anchor's.
  assert.match(source, /let askKey = \$state\(''\);/u);
  assert.match(source, /\{@const pinned = isAsk && askKey === key && !expanded\[key\]\}/u);
  assert.match(source, /class:ask-top=\{pinned && askEdge === 'top'\}\s*class:ask-bottom=\{pinned && askEdge === 'bottom'\}/u);
});

test('the argument is wrapped in its own scroller, beside the name and the time', () => {
  // The markup IS the guarantee: text inside .st-scroll, name and time outside it.
  assert.match(
    source,
    /<span class="st-scroll"[^>]*><span class="st-text">\{#each pathLinkParts\(ep\.text\) as part\}[\s\S]*?\{\/each\}<\/span><\/span>\s*<span class="st-ts">/u,
    'st-text must live inside st-scroll, with st-ts a sibling after it',
  );
  assert.match(source, /class="tname"[^>]*>\{ep\.tool\}<\/span>\{\/if\}\s*(?:<!--[\s\S]*?-->\s*)?<span class="st-scroll"/u,
    'the name is a sibling before the scroller, never inside it');
});

test('only the middle cell scrolls, and a row stays one line', () => {
  const scroll = rule('.step .st-scroll');
  assert.match(scroll, /flex:\s*1/u, 'the middle takes the leftover width');
  assert.match(scroll, /min-width:\s*0/u, 'a flex child does not shrink below content without this');
  assert.match(scroll, /overflow-x:\s*auto/u);

  const text = rule('.step .st-text');
  assert.match(text, /white-space:\s*nowrap/u, 'nowrap keeps a multi-line detail on one row');
  assert.doesNotMatch(text, /white-space:\s*pre\b/u, 'pre would make a heredoc a three-line row');
  assert.doesNotMatch(text, /text-overflow:\s*ellipsis/u, 'what does not fit is scrolled to, not cut');

  // The columns beside the scroller are plain flex children: no sticky, no
  // painted-over backgrounds — the layers that bled through, twice.
  // (`flex: none` for the name lives on the base `.tname` rule.)
  assert.match(rule('.tname'), /flex:\s*none/u);
  assert.match(rule('.step .st-ts'), /flex:\s*none/u);
  for (const sel of ['.step .tname', '.step .st-ts']) {
    assert.doesNotMatch(rule(sel), /position:\s*sticky/u, `${sel}: structure beats paint`);
  }

  // The lane itself never scrolls horizontally — that is what makes the clip hold.
  assert.match(rule('.s-body'), /overflow-x:\s*hidden/u);
});

test('the row cap is still expressed in rows, not pixels', () => {
  // If this becomes a pixel height it stops following the type scale, and the
  // "ten rows" promise silently becomes "some height".
  assert.match(rule('.s-body.capped'), /max-height:\s*calc\(var\(--steps-rows\)/u);
  // And the inner scroller CHAINS at its edges: `overscroll-behavior: contain`
  // trapped the gesture, so scrolling across a tool group stuck the whole feed
  // (owner, 2026-08-21: "手势点在工具调用框框，就卡住了滚不上去了"). The one
  // legitimate contain is the held-ask's own scroller, pinned elsewhere.
  assert.doesNotMatch(rule('.s-body.capped'), /overscroll-behavior/u);
});

test('the lane offsets stay named, and named once', () => {
  // The body and the "show all" button both measure from --lane-indent/--lane-pad-r
  // on `.steps`; a literal copy anywhere is how the two drift apart (it happened:
  // `.s-all` carried its own 30px).
  const steps = rule('.steps');
  assert.match(steps, /--lane-indent:\s*30px/u);
  assert.match(steps, /--lane-pad-r:\s*10px/u);
  assert.match(rule('.s-body'), /padding:\s*5px var\(--lane-pad-r\) 6px var\(--lane-indent\)/u);
  assert.match(rule('.s-all'), /padding:\s*2px var\(--lane-pad-r\) 5px var\(--lane-indent\)/u);
});

test('an expanded message is never pinned, and nothing caps the bubble', () => {
  // The bubble must stay uncapped: a max-height on `.held`'s flow box is what
  // fed Chromium's scroll anchoring and produced the infinite blink (measured
  // 2026-08-19). And an EXPANDED message must leave the anchor pool entirely —
  // sticky ignores the feed's scrolling, so a pinned screen-tall message had an
  // unreachable bottom half (owner, 2026-08-27: "如果展开了消息 就要把钉住用户
  // 消息关掉 不然展开就没法上下滑动了"; the in-body held-scroll scroller was the
  // earlier answer and is retired — the feed itself scrolls the whole message).
  const heldMsg = rule('.msg.held');
  const heldBubble = rule('.msg.held .bubble');
  assert.doesNotMatch(heldMsg, /max-height/u);
  assert.doesNotMatch(heldBubble, /max-height/u);
  assert.ok(!source.includes('class:held-scroll'), 'the in-body scroller is retired');
  assert.ok(!source.includes('.held-scroll'), 'no orphaned held-scroll CSS');

  // Every pin class hangs off ONE gate that excludes the expanded message.
  assert.match(source, /const pinned = isAsk && askKey === key && !expanded\[key\]/u);
  assert.match(source, /class:ask-top=\{pinned && askEdge === 'top'\}/u);
  assert.match(source, /class:ask-bottom=\{pinned && askEdge === 'bottom'\}/u);
  assert.match(source, /class:held=\{pinned && askHeld\}/u);
});

test('a lifecycle group is one row per line, in one who/action/detail grammar', () => {
  // Joined by a `·` on one nowrap line, "removed k" and "spawned k" read as a
  // single grey run-on string (owner, 2026-08-24). The capsule stays (a stop plus
  // its restart is one fact) and becomes a column; the separator is gone.
  assert.doesNotMatch(source, /class="sys-sep"/u, 'rows are stacked now, not joined');
  const line = rule('.sysline');
  assert.match(line, /flex-direction:\s*column/u);
  assert.doesNotMatch(line, /white-space:\s*nowrap/u, 'the capsule no longer clips one long line');
  // Every row speaks the SAME grammar (owner, 2026-08-24: "都用统一的 ui 来展示"),
  // and each atom reuses a dialect the feed already has: the name wears the
  // bubble header's ink, the action the status-note badge (dot + word,
  // sysVerbColor).
  assert.match(source, /class="sys-who"/u, 'the agent name is its own atom');
  assert.match(rule('.sysline .sys-who'), /font-weight:\s*650/u, "the name wears the bubble header's weight");
  assert.match(source, /class="sys-verb" style:color=\{c\}><span class="sv-dot"/u, 'the action badge carries the state dot');
  assert.match(source, /const c = sysVerbColor\(p\.verb\)/u);
  // No drawn frames on the inner atoms — they read as chrome, not content
  // ("不用这种边框的", owner 2026-08-24): the verb is dot + coloured word.
  assert.doesNotMatch(rule('.sysline .sys-verb'), /border/u, 'the verb badge is dot + word, not a pill');
  // A sent /command is no longer a capsule (board #264): its one-line,
  // ellipsised costume cut a long /goal off. It is the sender's bubble.
  assert.doesNotMatch(source, /sys-cmd/u, 'the command capsule is gone whole');
  // Per-row ellipsis lives on the text, so a long detail cannot eat the badge.
  assert.match(rule('.sysline .sys-text'), /text-overflow:\s*ellipsis/u);
});

test('a board move renders in the sys grammar, transition visible (board #13)', () => {
  // The issue number is the WHO, the destination the coloured badge, the FROM
  // stays visible (done → todo is a REOPEN and must read as one).
  assert.match(source, /\{@const bl = boardLine\(item\)\}/u, 'each sys item is offered to the board parser first');
  assert.match(source, /<span class="sys-who">#\{bl\.id\}<\/span>/u, 'the issue number wears the name ink');
  assert.match(source, /<span class="sys-from">\{t\(`boardStatus_\$\{bl\.from\}`\)\} →<\/span>/u,
    'the origin status is quiet but present');
  assert.match(source, /style:color=\{boardStatusColor\(bl\.to\)\}/u,
    'the destination badge speaks the one progressive status language');
  assert.match(source, /\{t\(`boardStatus_\$\{bl\.to\}`\)\}/u, 'statuses wear the board page\u2019s own labels');
  // And the row is a BUTTON that jumps to the issue on the board page — the
  // same openBoardTab route the header's layout icon takes, now carrying the
  // issue id.
  assert.match(source, /<button class="sys-item sys-jump"[\s\S]{0,300}?onboard\(Number\(bl\.id\)\)/u,
    'tapping a board line opens that issue');
});

test('a delivered prompt sheds its stamp and board deliveries wear the dialect (board #18)', () => {
  assert.match(source, /\{@const pp = promptParts\(b\.text\)\}/u, 'every prompt row goes through the reader');
  assert.match(source, /\{#if pp\.from\}<span class="p-from">\{pp\.from\}<\/span>\{\/if\}/u,
    'the sender joins the head — the stamp never renders');
  assert.match(source, /<span class="p-chip">#\{pp\.board\.id\}<\/span>/u, 'the issue chip');
  // Three shapes, ONE badge (board #172): review and reply both wear the
  // existing badge coloured by boardStatusColor — `reply` is not a status,
  // so it takes that function's default reading ink, no new colour.
  assert.match(source, /\{#if pp\.board\.tag\}<span class="p-badge" style:color=\{boardStatusColor\(pp\.board\.tag\)\}/u,
    'the badge speaks the one status language for every tagged shape');
  assert.doesNotMatch(source, /boardStatusColor\('review'\)/u, 'no shape is special-cased in the markup');
});

test('leaving at the tail means returning to the tail — and ONLY then (board #38)', () => {
  // Tail intent survives a page switch through three joints, each pinned:
  // 1) every scroll event routes `following` through the ONE pure transition
  //    (visible + bottom gap), so a hidden page's layout noise cannot pollute
  //    it, and the rest of the handler stops off-screen;
  // (#322: a jump's history window is never the tail, so it never follows.)
  assert.match(source, /following = !windowed && tailAfterScroll\(visible, following, feedEl \? bottomGap\(feedEl\) : 0, echo\);\n\s*if \(!visible\) return;/u,
    'the scroll handler speaks the transition rule, then stops when hidden');
  assert.match(source, /const atBottom = \(\) => !feedEl \|\| bottomGap\(feedEl\) < TAIL_GAP;/u,
    'atBottom is the same gap measure — no second definition of the tail');
  assert.ok(!/scrollHeight - feedEl\.scrollTop - feedEl\.clientHeight/u.test(source),
    'no inline gap math survives outside the pure helper');
  // 2) the physical jump is DEFERRED while hidden (data updates freely);
  assert.match(source, /if \(!feedEl \|\| !visible\) return;\n\s*const from = feedEl\.scrollTop;\n\s*feedEl\.scrollTop = feedEl\.scrollHeight;/u,
    'scrollToTail defers the physical scroll off-screen');
  // 3) the visible-restore effect settles Svelte, then forces the tail — but
  //    NEVER for a reader parked in history.
  const restore = source.match(/let hubWasVisible = false;\n\s*\$effect\(\(\) => \{[\s\S]*?\}\);/u)?.[0] || '';
  assert.match(restore, /if \(!visible\) \{ hubWasVisible = false; return; \}/u, 'hidden re-arms the restore');
  assert.match(restore, /if \(hubWasVisible\) return;/u, 'restore fires on the false→true edge only');
  assert.match(restore, /if \(!following\) return;/u, 'a history reader is never yanked to the bottom');
  assert.match(restore, /settled\(\)\.then\(\(\) => scrollToTail\(true\)\);/u,
    'settle first; scrollToTail(true) then rAFs, re-seeds the ask anchor and marks seen');
});

test('a tapped bubble reveals Copy/Raw under it — and still never an app context menu (board #48)', () => {
  // The owner's arc: "长按消息选中文字的时候 不应该出现选项卡" (2026-09-01) —
  // a touch hold is the SYSTEM's selection gesture; 2026-09-04 retired the
  // action row together with the right-click card; then 2026-09-07: "我只要
  // 消息气泡下边的这两个按钮，不要出现右键那种选项卡" — the tap-revealed
  // .m-acts row (Copy / Raw) RETURNS, the ContextMenu card stays retired.
  const bubble = source.slice(source.indexOf('<div class="bubble md"'),
    source.indexOf('<div class="m-body"'));
  // A plain tap toggles the row — after the path-reference route (board #99:
  // a tapped file link opens the preview, it must not ALSO flip the row), the
  // one-shot compatibility-click guard (a long-press's echo click) and the
  // live-selection fallback. First of all, the echo click of a held bubble's
  // double-tap pair (board #304) is consumed: the jump just closed the row.
  // Board #169: a coarse tap's decision point and every door come first, a web link is its own click,
  // and a code span copies itself only after both selection guards, so a selection never copies.
  assert.match(bubble.replace(/\s*\/\/[^\n]*/gu, '').replace(/\s+/gu, ' '),
    /onclick=\{\(e\) => \{ if \(jumpClick === key\) \{ jumpClick = null; return; \} if \(doorTap\(e\) \|\| openPathRef\(e\)\) return; if \(e\.target\?\.closest\?\.\('a\[href\]'\)\) return; if \(msgSelectionClicks\.consume\(key\)\) return; if \(typeof getSelection === 'function' && !\(getSelection\(\)\?\.isCollapsed \?\? true\)\) return; const code = codeOf\(e\.target\); if \(code\) \{ copyToken\(code\.textContent \?\? '', code\); return; \} setMessageActions\(msgOpen === key \? -1 : key\); \}\}/u,
    'the synthetic click is consumed before the selection fallback, the code copy and the row toggle');
  // The contextmenu handler only MARKS a touch-owned hold: no preventDefault,
  // no menu — native selection proceeds on touch, and a mouse right-click is
  // a no-op (the App-level guard suppresses browser chrome).
  assert.match(bubble, /oncontextmenu=\{\(e\) => \{ msgSelectionClicks\.mark\(e, key\); \}\}/u,
    'contextmenu stays native — it only arms the compatibility-click guard');
  assert.ok(!bubble.includes('openCtx'), 'a bubble never opens the ContextMenu card');
  assert.ok(!source.includes('msgItems'), 'no message verbs feed any context menu');
  // The row itself: the shared .m-acts atom with exactly Copy and Raw.
  assert.match(source, /\{#if msgOpen === key\}\n\s*<div class="m-acts appear">/u,
    'the action row is the shared .m-acts overlay, revealed per message');
  assert.match(source, /copyMsg\(key, m\.body, event\.currentTarget\)/u, '#167 captures identity, raw body and the live Copy trigger');
  assert.match(source, /rawOpen = rawOpen === key \? '' : key/u, 'Raw toggles the source view');
  // Owner 2026-09-20 (board #218): "raw 的图标我理解不了，可以用类似源码的图标" — the ⌘
  // read as a key; `code` is </>, the source glyph.
  assert.match(source, /<CommandButton iconOnly icon="code" label=\{t\('hubRaw'\)\} pressed=\{rawOpen === key\}/u, 'Raw wears the source glyph');
  assert.doesNotMatch(source, /icon="command"/u);
  assert.match(source, /<pre class="raw">\{m\.body\}<\/pre>/u, 'raw view shows the bytes as written');
  // For the system gesture to have anything to select, the message body must
  // be selectable at all — the app shell's global user-select:none reaches it
  // otherwise (the Board's .n-text re-enable is the precedent).
  assert.match(source, /\.m-body \{[^}]*user-select: text;[^}]*-webkit-user-select: text;/u,
    'bubble text is selectable — both vendor forms, like the Board notes');
  // The time trailer is a real button again: the accessible route to the row
  // (the bubble is TEXT to assistive tech, its click a pointer convenience).
  assert.match(source, /<button class="m-meta" aria-label=\{t\('hubMsgActions'\)\}/u,
    'the meta trailer is the accessible actions trigger');
});

test('the fold measures its own line — perLine is never assumed (board #53 review)', () => {
  // Lead blocker: foldBody passed elideTail's default 80 at every width; at
  // 420px the real line is ~38 latin glyphs, so wrap was under-priced ~2.1×
  // and a folded bubble showed ~8 lines on a 4-line budget. The fold now
  // measures BOTH halves and maps them through the one pure function.
  assert.match(source, /const heldPerLine = \$derived\(perLineOf\(heldWidth, heldGlyph\)\);/u,
    'perLine derives through the pure mapping, no inline math');
  assert.match(source, /const foldBody = \(text, quoted = false\) => elideTail\(text, heldLines - \(quoted \? 1 : 0\), heldPerLine\);/u,
    'foldBody spends the MEASURED perLine, not the default');
  // The width half: the feed content box × the --msg-max cap minus bubble
  // padding — computed with the SAME constants the CSS declares, and this
  // pin holds calc and CSS together so neither drifts alone.
  assert.match(source, /Math\.min\(feedW \* 0\.84, 1360\) - padX/u,
    'the calc speaks 84% / 1360px');
  assert.match(source, /max-width: var\(--msg-max\)/u,
    'the view consumes the existing parent width token; Hub.source pins its value');
  // The glyph half: the bubble font's own average, measured once per font on
  // a cached canvas — never a hardcoded px.
  assert.match(source, /gctx\.measureText\(sample\)\.width \/ sample\.length/u,
    'average glyph is measured from a representative sample');
  assert.match(source, /glyphCache\.get\(font\)/u, 'and cached per font string');
  // Both measurements ride the existing measureHeld path, so the resize
  // re-cut still routes through the reading anchor (2026-08-27 rule).
  assert.match(source, /void withReadingAnchor\(measureHeld, before\);/u,
    'resize re-measures through the reading anchor, unchanged');
});

test('the anchor transaction re-measures the fold line it is about to restore (board #46, second blocker)', () => {
  // The drawer regrids the columns WITHOUT a window resize, so the resize
  // listener never fires and heldPerLine kept the OLD width until some later
  // blocks tick — a drawer toggle could leave every folded message over
  // budget (lead, 2026-09-01). The re-measure is part of the transaction
  // itself, in ORDER: mutate → settled (new grid) → measureHeld (new width/
  // glyph → heldPerLine → folds re-cut) → settled (re-cut rendered) → only
  // then take the tail or restore the reference offset. Both branches.
  const tx = source.match(/async function withReadingAnchor\(mutate, before = null, survivors = false\) \{[\s\S]*?\n  \}/u)?.[0] || '';
  const step = String.raw`(?:\s*//[^\n]*\n)*\s*`; // why-comments allowed between steps, order is not
  const settledGuard = String.raw`await settled\(\);\n\s*if \(!current\(\)\) return;\n`;
  assert.match(tx, new RegExp(String.raw`mutate\(\);\n\s*${settledGuard}${step}measureHeld\(\);\n\s*${settledGuard}${step}writeTail\(\);`, 'u'),
    'the FOLLOWING branch re-measures and lets folds re-cut before taking the tail');
  assert.match(tx, new RegExp(String.raw`mutate\(\);\n\s*${settledGuard}${step}measureHeld\(\);\n\s*${settledGuard}${step}const hold = rows \? holdingRow\(rows, before, stood\)`, 'u'),
    'the HISTORY branch re-measures and lets folds re-cut before restoring the offset');
  // The width halves live in measureHeld, so ONE call is the whole re-read —
  // no second measurement dialect inside the transaction.
  assert.ok(!/withReadingAnchor[\s\S]*?heldWidth =/u.test(tx), 'the transaction never writes measurements directly');
});

test('feed-lane identity comparisons match the window NAME, never the pane index (board #123)', async () => {
  const source = await readFile(new URL('./Feed.svelte', import.meta.url), 'utf8');
  // Board #120 made a feed block's `window` the agent NAME (a string), while
  // HubAgent.window stays the numeric tmux index for terminal targeting.
  // Two comparisons kept matching name-against-number — always false — so
  // every lane label fell back to its costume and the tool lane's live pulse
  // never showed. The lane lookups must compare a.name.
  assert.match(
    source,
    /const windowName = \(w\) => names\.shown\(agents\.find\(\(a\) => a\.name === w\)/u,
    'windowName matches on the name',
  );
  assert.match(
    source,
    /stateIsLive\(agents\.find\(\(a\) => a\.name === b\.window\)\?\.state \?\? ''\)/u,
    'isRunning matches on the name',
  );
  // The numeric index may not creep back into either lookup.
  assert.doesNotMatch(source, /a\.window === b\.window/u, 'no index-vs-name comparison in the feed lanes');
});

test('a prompt row folds through the ONE message mechanism — never a silent clip (board #172)', async () => {
  const source = await readFile(new URL('./Feed.svelte', import.meta.url), 'utf8');
  // Owner, 2026-09-11 ("有消息没有渲染"): the input row for a 601-char board
  // notice stopped mid-sentence after ~6 lines. `.p-body` carried its own
  // `max-height: 7.5em; overflow: hidden` — a second, SILENT fold beside
  // foldLines/elideTail, with no marker and no way to the rest. The row
  // now folds the TEXT like a user bubble and shows the same unfold control.
  const pBody = /\.p-body \{[^}]*\}/u.exec(source)?.[0] ?? '';
  assert.ok(pBody, 'the prompt body rule exists');
  assert.doesNotMatch(pBody, /max-height/u, 'no height cap on the prompt body');
  assert.doesNotMatch(pBody, /overflow: hidden/u, 'no clip on the prompt body');
  assert.match(source, /\{folded \? foldBody\(pp\.text\) : pp\.text\}/u,
    'the prompt text is cut by elideTail before render, and rendered WHOLE once unfolded');
  // One unfold control, rendered from ONE snippet in both the bubble and
  // the prompt row — a second button markup would be a second mechanism.
  assert.equal((source.match(/class="m-unfold"/gu) ?? []).length, 1, 'the unfold button markup exists once');
  assert.equal((source.match(/\{@render unfold\(key, folded\)\}/gu) ?? []).length, 2,
    'the bubble and the prompt row both render it');
});

test('a font change is a layout mutation through the ONE reading transaction (board #189)', () => {
  // Both signals — web-font completion and the app's own font-role swap —
  // run withReadingAnchor; neither re-captures alone, neither has a timer or
  // a second tail writer.
  assert.match(source, /const onFontChange = \(\) => \{ void withReadingAnchor\(\(\) => \{\}, reading\); \};/u);
  assert.match(source, /document\.fonts\?\.addEventListener\('loadingdone', onFontChange\);/u);
  assert.match(source, /document\.addEventListener\(FONT_CHANGE_EVENT, onFontChange\);/u);
  assert.doesNotMatch(source, /addEventListener\('loadingdone', queueReadingCapture\)/u, 'the old capture-only listener is gone');
  const fonts = readFileSync(new URL('../app/fonts.svelte.ts', import.meta.url), 'utf8');
  assert.match(fonts, /document\.dispatchEvent\(new CustomEvent\(FONT_CHANGE_EVENT/u, 'apply() announces the swap');
});

test('a reply quote renders as the bubble\u2019s own blockquote; Reply sits in the one action row (#290)', () => {
  assert.match(source, /\{@const quote = parseQuote\(note \? note\.text : m\.body\)\}/u, 'the one parser');
  assert.match(source, /\{@const parts = splitImages\(quote \? quote\.text : note \? note\.text : m\.body\)\}/u, 'the token never renders as text');
  assert.match(source, /\{#if quote && rawOpen !== key\}\s*<blockquote class="m-quote" class:folded><span class="m-quote-who">\{names\.shown\(quote\.from\)\} · \{quote\.time\}<\/span> \{quote\.excerpt\}<\/blockquote>/u,
    'the .md blockquote dialect, no new component; Raw shows the token as sent');
  const acts = source.slice(source.indexOf('<div class="m-acts appear">'), source.indexOf('</div>', source.indexOf('<div class="m-acts appear">')));
  assert.match(acts, /\{#if onreply && m\.id\}\s*<CommandButton iconOnly icon="arc-left" label=\{t\('hubReply'\)\}/u, 'Reply beside Copy and Raw');
});

test('an agent bubble is headed from OUTSIDE by name + runtime, in one ink (board #292)', () => {
  // Owner 2026-10-01: "Agent 的名字在气泡外边…名字后面有灰色的文字表示它是 runtime".
  const head = source.indexOf('<div class="m-head"');
  const bubble = source.indexOf('<div class="bubble md"');
  assert.ok(head > 0 && head < bubble, 'the header is a sibling BEFORE the bubble');
  const own = source.indexOf('<!-- A run its reply has not');
  const later = source.indexOf('<div class="m-head"', bubble);
  assert.ok(own > bubble && later > own && source.indexOf('<div class="bubble">', later) > later,
    'and the bubble no longer carries one (the only later head is #298\u2019s, again BEFORE its bubble)');
  assert.match(source, /\{@const runtime = runtimeLabel\(agents\.find\(\(a\) => a\.managed && a\.name === m\.from\)\)\}/u,
    'the label is the roster hover line, from the live hub_agents row only');
  assert.match(rule('.m-head .m-runtime'), /font-size: var\(--fs-micro\); color: var\(--text3\)/u, 'meta ink, the micro step');
  // ONE ink for an agent name, wherever it shows in the feed: A (--accent)
  // until the owner chooses per-agent colour, which then changes one line.
  assert.match(source, /\.feed \{ --who-ink: var\(--accent\); \}/u);
  assert.match(rule('.m-head .m-who'), /color: var\(--who-ink\)/u);
  assert.match(rule('.sysline .sys-who'), /color: var\(--who-ink\)/u);
  assert.equal((source.match(/--who-ink:/gu) ?? []).length, 1, 'defined once');
  // Per-agent ink (owner yes, 14:36): agentHue sets --who-ink on every name,
  // keyed by the PHYSICAL name so a rename keeps the colour; the words shown
  // are the current label (board #21).
  assert.match(source, /<div class="m-head" style:--who-ink=\{agentHue\(m\.from\)\}>/u);
  assert.match(source, /<span class="sys-who" style:--who-ink=\{agentHue\(p\.who\)\}>\{shownWho\(p\.who\)\}<\/span>/u);
  assert.match(source, /<span class="m-to" style:--who-ink=\{agentHue\(n\)\}>@\{names\.shown\(n\)\}<\/span>/u, 'a command\u2019s recipients too');
  assert.match(source, /\.m-body :global\(\.m-to\) \{ font-weight: 600; color: color-mix\(in srgb, var\(--who-ink\) 62%, var\(--text\)\); \}/u);
  assert.doesNotMatch(source, /var\(--agent-\d\)/u, 'no component names an agent ink by hand');
  // The bubble hangs from its name: the tight corner is top-left now.
  assert.match(source, /\n {2}\.bubble \{\n\s*position: relative;[^}]*border-radius: 6px 18px 18px 18px/u);
});

test('the loading skeleton wears the real bubbles\u2019 corners, so nothing jumps on load (board #294)', () => {
  const corner = (re: RegExp) => source.match(re)?.[1];
  const incoming = corner(/\n {2}\.bubble \{\n\s*position: relative;[^}]*border-radius: ([^;]+);/u);
  const outgoing = corner(/\.msg\.me \.bubble \{[^}]*border-radius: ([^;]+);/u);
  assert.ok(incoming && outgoing);
  assert.equal(corner(/\.sk-msg \{[^}]*border-radius: ([^;]+);/u), incoming, 'incoming placeholder = incoming bubble');
  assert.equal(corner(/\.sk-msg\.me \{[^}]*border-radius: ([^;]+);/u), outgoing, 'outgoing placeholder = outgoing bubble');
});

test('a tool run has ONE markup, worn standalone or inside its reply, folded there by default (board #295)', () => {
  assert.equal((source.match(/<div class="steps"/gu) ?? []).length, 1, 'one list species');
  assert.match(source, /\{#snippet lane\(b, attached\)\}/u);
  assert.match(source, /\{#if b\.steps\}\{@render lane\(b\.steps, true\)\}\{\/if\}\n\s*<div class="m-body"/u, 'inside the bubble, above the words');
  assert.match(source, /<div class="bubble">\{@render lane\(b, false\)\}<\/div>/u, 'and as its own block, in an agent bubble of its own (#298)');
  assert.match(source, /const stepsOpen = \(b, attached = false\) => stepsChoice\[b\.key\] \?\? \(!attached && isRunning\(b\)\);/u,
    'a choice, keyed by the group, wins; otherwise only a RUNNING run of its own is open (#298)');
  // No click inside an attached run reaches the bubble (validator P1): the
  // head, the rows and "show all" are all stopped once, at the lane.
  assert.match(source, /<div class="steps" class:open\n\s*onclick=\{\(e\) => \{ if \(openPathRef\(e\)\) return; if \(attached\) e\.stopPropagation\(\); \}\}\n\s*onauxclick=\{openPathRef\}>/u,
    'unfolding or reading a run is not a tap on the message, and a path in a row is the path\u2019s click (board #475)');
});

test('a run of its own wears its reply\u2019s shape, only without words (board #298)', () => {
  const own = source.slice(source.indexOf('{:else}\n      <!-- A run its reply has not'), source.indexOf('{#if !blocks.length && roomReady}'));
  assert.match(own, /<div class="msg" class:appear-rise=\{b\.ts > openedAt\}>/u, 'the same .msg column, rising like any bubble');
  assert.match(own, /<div class="m-head" style:--who-ink=\{agentHue\(b\.window\)\}><span class="m-who">\{windowName\(b\.window\)\}<\/span>\{#if runtime\}<span class="m-runtime">\{runtime\}<\/span>\{\/if\}<\/div>/u,
    'the same name + runtime head outside the bubble');
  assert.doesNotMatch(source, /class="s-who"|\.s-who/u, 'the lane carries no name of its own any more');
  assert.doesNotMatch(source, /\.steps\.attached|class:attached/u, 'one lane CSS, no attached variant');
  assert.match(source, /\.msg:has\(\.steps\.open\) \{ width: var\(--msg-max\); \}/u, 'an open run takes the message cap in both places');
});

test('a held bubble\u2019s double-tap reuses the terminal detector and the expand jump (board #304)', () => {
  assert.match(source, /import \{ createDoubleTapDetector \} from '\.\.\/terminal\/terminal-keyboard\.ts';/u);
  assert.equal([...source.matchAll(/createDoubleTapDetector\(/g)].length, 1, 'one detector, no second double-tap implementation');
  assert.match(source, /async function expandMsg\(key\) \{\s*expanded = \{ \.\.\.expanded, \[key\]: true \};\s*await settled\(\);\s*jumpToMsg\(key\);/u,
    'expanding and the double-tap share ONE jump');
  assert.match(source, /ondblclick=\{\(\) => \{ if \(pinned && askHeld\) jumpHeld\(key\); \}\}/u, 'only a HELD bubble jumps');
  assert.doesNotMatch(source, /function jumpHeld[\s\S]{0,200}expanded = /u, 'the jump never expands');
});

test('a held bubble lifts by shadow only: no backdrop blur behind its rounded corners (board #302)', () => {
  // Owner 2026-10-04 (phone screenshot): "圆角后边的阴影有问题". The blur sat on
  // the square .msg box; the opaque bubble showed it only outside its corners.
  assert.doesNotMatch(source, /\.msg\.held \{[^}]*backdrop-filter/u);
  assert.match(source, /\.msg\.held \.bubble \{ box-shadow: 0 6px 20px rgba\(0, 0, 0, 0\.28\); \}/u);
});

test('a sender run drops the header, never the bubble (#331)', () => {
  assert.match(source, /\{@const cont = continuesRun\(blocks\[i - 1\], b\)\}/u, 'ONE grouping rule, from hub.ts');
  assert.match(source, /<div class="msg" class:me=\{m\.from === 'human'\} class:cont /u);
  assert.match(source, /\{#if m\.from !== 'human' && !cont\}/u, 'only the header is dropped');
  assert.match(source, /\.msg\.cont \{ margin-top: -6px; \}/u, 'a tighter gap, not a second bubble species');
});

test('a held bubble differs from the one in flow by paint only: no rule under .held hides, shows or resizes anything (board #372)', () => {
  // The flash: `.msg.held .shots { display: none }` made a pinned message
  // 112px and the same message in flow 322px, so scrolling back to it jumped
  // everything below by the strip's height. Held may add depth (a shadow) and
  // nothing else; what a folded message holds is decided by its fold.
  const rules = [...source.matchAll(/^\s*([^{}\n]*\.held[^{}\n]*)\{([^}]*)\}/gmu)].map((m) => [m[1]!.trim(), m[2]!.trim()]);
  assert.deepEqual(rules, [['.msg.held .bubble', 'box-shadow: 0 6px 20px rgba(0, 0, 0, 0.28);']], 'one held rule, a shadow');
  assert.doesNotMatch(source, /\.held[^{}]*\{[^}]*(display|height|max-height|overflow|visibility|opacity)\s*:/u);
  // A message with pictures folds like a long one, and the strip renders only unfolded.
  assert.match(source, /foldBody\(parts\.text, !!quote\) !== parts\.text \|\| parts\.images\.length > 0/u, 'a picture makes a message foldable');
  assert.match(source, /\{#if parts\.images\.length && !folded\}\s*<!--[\s\S]*?-->\s*<div class="shots">/u, 'the strip is only there unfolded');
  assert.match(source, /\{#if folded && parts\.images\.length\}[\s\S]*?<div class="m-imgs">\[\{t\('hubImage'\)\}\]\{parts\.images\.length > 1 \? ` ×\$\{parts\.images\.length\}` : ''\}<\/div>/u, 'the folded marker names the picture and how many');
});

test('a bare path reaches the feed only through renderMarkdown: no second path mechanism (#431)', () => {
  // The grammar is core/path-grammar.ts and the anchor is markedSafeUrl.ts's,
  // the SAME <a href> a [text](path) link produces. The feed only renders and
  // routes that anchor (handlePathLinkClick); a path regex of its own here
  // would be a second definition of what a path is.
  assert.doesNotMatch(source, /path-grammar|findPaths|matchPath|firstPathAt/u, 'the feed does not scan for paths itself');
  assert.match(source, /import \{ renderMarkdown \} from '\.\.\/core\/markdown\.ts';/u);
  assert.match(source, /handlePathLinkClick\(e, routePathRef\)/u, 'and routes every path anchor through the one decoder');
});

// Board #475: a path in a tool row is a path link of the message body's kind. One recogniser (path-links.ts
// wraps core/path-grammar's findPaths), one href, one route; the row's layout is the lane's, unchanged.
test('a tool row\u2019s paths use the one recogniser and the one route, and only in the argument (#475)', () => {
  assert.match(source, /import \{ handlePathLinkClick, pathLinkParts \} from '\.\.\/core\/path-links\.ts';/u);
  assert.equal([...source.matchAll(/pathLinkParts\(/gu)].length, 1, 'one place builds the row\u2019s links');
  assert.match(source, /<span class="st-text">\{#each pathLinkParts\(ep\.text\) as part\}\{#if part\.href\}<a href=\{part\.href\}>\{part\.text\}<\/a>\{:else\}\{part\.text\}\{\/if\}\{\/each\}<\/span>/u,
    'the argument cell, as plain text and anchors; never {@html}');
  assert.doesNotMatch(source, /pathLinkParts\(lp\.text\)/u, 'the collapsed head is a button: no anchor inside it');
  assert.match(source, /<div class="steps" class:open\s+onclick=\{\(e\) => \{ if \(openPathRef\(e\)\) return; if \(attached\) e\.stopPropagation\(\); \}\}\s+onauxclick=\{openPathRef\}>/u,
    'the lane hands a path click to the bubble\u2019s own route BEFORE it stops the click');
  assert.equal([...source.matchAll(/handlePathLinkClick\(/gu)].length, 1, 'and there is one call to the decoder, inside openPathRef');
  assert.doesNotMatch(source, /\.step \.st-text a(?::hover)?\s*\{[^}]*(?:color|text-decoration)/u,
    'the link\u2019s colour and hover underline are app.css\u2019s one prose-link rule, not a copy here (#478)');
  assert.doesNotMatch(source, /\.m-unfold:hover/u, 'and so is the Show-the-rest underline');
  assert.match(rule('.step .st-text'), /white-space: nowrap/u, 'the row stays one line');
});

// Board #488 (owner, 2026-11-01: "为什么工具调用现在多了很多空行 … 链接点击和那个规则不一样，对话内容里的链接
// 点击也没加高"). A path in a tool row is an INLINE TEXT link, like a path in a message body: its target is its
// text. #475 gave it the 44px CONTROL target, and because the link sits in the row, every row on touch grew to
// 44px and read as blank lines. That override is gone whole: one row pitch on every pointer.
test('a tool row has one pitch on every pointer; its path link is an inline text link, not a 44px control (#488)', () => {
  assert.doesNotMatch(source, /@media \(any-pointer: coarse\)[^@]*\.step\b/u, 'no coarse-pointer override of the step rows');
  assert.doesNotMatch(source, /--step-row/u, 'no row-pitch variable left for an override to change');
  assert.doesNotMatch(rule('.step'), /min-height/u, 'a row is as tall as its line');
  assert.doesNotMatch(source, /\.st-text a \{[^}]*(?:min-height|min-width|inline-flex)/u, 'the link box is its text');
  assert.match(rule('.s-body.capped'), /max-height: calc\(var\(--steps-rows\) \* \(1\.5em \+ 2px\) \+ 11px\)/u,
    'the cap still counts rows of one line plus the 2px gap');
});

test('a folded reply quote is one line of the fold budget (board #496)', () => {
  // Owner 2026-11-02: "引用的部分在折叠状态下留一行就行". One fold state and one
  // budget for the body and its quote; the quote's class follows `folded`
  // only, never the pin (#372), and only the quote's text is cut.
  assert.match(source, /const quoteWraps = \(q\) => \{ const line = `\$\{q\.from\} · \$\{q\.time\} \$\{q\.excerpt\}`; return elideTail\(line, 1, heldPerLine\) !== line; \};/u,
    'the body s own estimate decides whether the quote wraps');
  assert.match(source, /\|\| \(!!quote && quoteWraps\(quote\)\)\)\}/u, 'a wrapping quote folds the message');
  assert.match(source, /renderMarkdown\(folded \? foldBody\(parts\.text, !!quote\) : parts\.text\)/u, 'the render spends the same reserved budget the test did');
  assert.match(source, /\.m-quote\.folded \{ display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden; -webkit-line-clamp: 1; line-clamp: 1; overflow-wrap: anywhere; \}/u,
    'the clamp (Board s preview mechanism): nowrap would widen the bubble to the quote s full length');
  assert.doesNotMatch(source, /\.m-quote[^{]*\{[^}]*white-space: nowrap/u);
  assert.doesNotMatch(source, /class:folded=\{[^}]*(pinned|held|askHeld)/u, 'the quote never depends on the pin');
});

// Board #190 (owner 2026-11-30: "这个按钮的形状是圆角矩形，但是好像被圈在了一个圆圈里"): the door's
// floating Copy wore .menu-surface's 16px LIST radius on a 30px box, a ring around the button's
// 7px rounded-square paint. Its frame takes the control step, concentric with the paint:
// paint radius + paint inset + the 1px border = --ui-radius-control (7 + 2 + 1 = 10).
test('the door copy frame is concentric with its button paint, not the menu ring (#190)', async () => {
  const feed = await readFile(new URL('./Feed.svelte', import.meta.url), 'utf8');
  const app = await readFile(new URL('../../app.css', import.meta.url), 'utf8');
  assert.match(feed, /\.door-copy \{[^}]*border-radius: var\(--control-radius\);/u, 'the frame takes the control step');
  const px = (token: string) => Number(new RegExp(`${token}: (\\d+)px;`, 'u').exec(app)?.[1]);
  assert.match(app, /--control-radius: var\(--ui-radius-control\);/u);
  assert.equal(px('--control-paint-radius') + px('--control-paint-inset') + 1, px('--ui-radius-control'),
    'paint radius + paint inset + border = the frame radius: change one and this fails, not the eye');
  assert.match(app, /\.menu-surface \{[^}]*border: 1px solid var\(--border\); border-radius: var\(--control-menu-radius\);/u, 'the menus keep theirs');
});
