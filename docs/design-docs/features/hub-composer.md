# Hub — the composer

Who a message goes to, the agent strip, `/commands`, readline editing and
per-agent interruption. The feed is `hub-feed.md`.

## Rules and their reasons

### The feed follows its own size; the composer notifies nothing (board #467, 2026-10-25)

Whatever changes the composer's height (the input row, the reply chip, an attachment, a chip row wrapping, a thumbnail's size landing) changes the feed's box: the composer is a `flex: none` sibling under the `flex: 1` feed in the same column. The feed's own ResizeObserver runs the reading transaction for every reading-size change, so a follower re-takes the tail and a reader keeps their row, in the frame's resize-observer step, which runs before that frame paints. Hub used to get a second signal, `onheightchange` from a ResizeObserver on the composer shell (#466), which called `scrollFeed(true)` for a follower. Its write came one `requestAnimationFrame` later, on a feed already at its tail. It was deleted whole: the shell observer, the prop, Hub's handler and their pins.

Measured before deleting it (Chromium 153; a 60-message room on a scratch gateway; 390px with mouse and with touch, and 1280px). There were 28 triggers per run: typing three lines and clearing, the reply chip on and off, an image and a text attachment on and off (the attach flow; the rig did not record a decoded thumbnail or a separate size change, so a late thumbnail size is not shown to be covered), six attachments added and removed one by one across the chip-row wraps (the shell going 34 → 318px at 390), a viewport shrink to 0.6× and back, and the same as a reader mid-room. The rig sampled the feed's GEOMETRY, the bottom gap or the reader's reference-row offset, after every frame (a `requestAnimationFrame`, then a task), against a baseline taken before the trigger. These are layout readings, not captured pixels; no trace or screenshot was taken. With the notification removed, no sampled frame drifted in any row, identical to main. A control build whose Feed observer did NOT re-take the tail for a follower showed 41–46px of drift for a frame or more when typing or attaching, and 338px on the viewport shrink, never recovered. So the sampling can see drift, and the Feed's observer is the only thing holding the tail. `Feed.mount.test.ts` pins it: a follower whose feed box shrinks is put back at the tail by the feed's own observer, and an unchanged size writes nothing. It fails on that control. `Composer.source.test.ts` and `Hub.source.test.ts` pin the notification's absence.

### Focusing the composer is not navigation (board #303, 2026-10-03)

Tapping or clicking the input leaves the feed where it is. The owner reads an
earlier reply while typing the answer to it (2026-10-03: "要保持在我当时浏览的
消息位置不变……需要一边看一边回复"), and the old `onfocus` set `following` and
scrolled to the tail twice (immediately and after 300 ms), so the reader was
pulled away exactly when they needed the message on screen. Composer therefore
has no focus intent at all. The tail is still taken by the paths that mean it:
sending forces `scrollFeed(true)`; a reader who is already `following` keeps the
tail when the keyboard shrinks the viewport (Feed's `keyboard-shift` listener)
or the composer grows (the feed's own ResizeObserver, below); a reader in
history keeps their row through the same ResizeObserver reading anchor. `Hub.source.test.ts` and
`Composer.source.test.ts` pin the absence of the handler; `Hub.mount.test.ts`
focuses the input at `scrollTop` 330 and asserts it stays there with `.to-tail`
visible (fails on the old handler).

### Header path copy reports its actual result (#167 batch 2, 2026-09-12)

The desktop path stays selectable prose; double-click still copies its full,
untruncated value with the existing text-selection handling. Feedback follows the
clipboard result: only `copyText=true` shows Copied, through the shared
completion lifetime. A failed write now shows a retryable local error; previously
the result was ignored. A room/path/visibility change or unmount invalidates
the pending attempt, even when two rooms share the same path.
The same feedback presentation and placement action anchor to the path; this
adds no button to the header, notification transport or copy parser.

Each entry is a decision with the reason it was made; treat them as normative. They lived in the root `CLAUDE.md` until 2026-09-02 (board #73), when that file became an index and the rules moved next to the design they belong to.

### Confirmed actions retain their outcome (#167, 2026-09-12)

Response interruption remains immediate and amber. Process Stop/Close stays
behind the single danger confirmation, with an explicit stop glyph; removal,
archive-as-delete and purge use trash. The confirmation captures its project
ID, session and agent at request time. Pending Back is consumed by that
confirmation rather than falling through to the drawer/sidebar; this
deliberately replaces the old fallthrough assertion in `hub-back.test.ts`.

Failure stays in that dialog and retries the same intent. Project deletion
is still close then archive, not purge; a completed close is recorded on the
intent so an archive retry cannot close a newly resumed session again. A
failed step is named instead of swallowed. Purge keeps its own pending guard
and captured row. Success closes only its own confirmation, and room
generation checks prevent late success from navigating a newer view.

A successful mutation followed by a failed read is not a failed mutation.
The existing read functions can report an explicit action refresh failure
without changing silent background polling. That error uses the shared text
role and a read-only Refresh command in the chat pane, never another Delete
or Stop confirmation. A retry keeps that error and its disabled/pending
Refresh command visible until the read succeeds. There is no success toast,
timer or notification.
Real-Hub mounted regressions cover rejection/retry, duplicate activation,
pending Back, partial close/archive completion and refresh-only retry.
Review also caught a race exposed by separating mutation from refresh: a
second successful action could lose its refresh behind `actionRefreshing`,
then an older snapshot could restore obsolete cards. Each completed mutation
now starts its own read; project/roster snapshots and refresh feedback publish
only for their current request identity. A manual retry still cannot repeat
while pending. Ordered promises pin newer results arriving before older ones.
This adds no queue, timer or mutation replay.

### Controls are the paragraph's signature (#186, 2026-09-12)

Owner, 15:39, verbatim:
> 还是有一些问题，agent 卡片和展开按钮不在上下居中的线上。点击 everyone 图标，应该上方展示好像所有 agent 都被选中了一样。还有文字消息，应该能存在于按钮的上方，不是完全左右分列的，就应该像是发送这几个按钮是文字段落的最后一行的右对齐的落款一样。

The native textarea takes the full input width. All/Attach/Send remain the
same shared commands, positioned at its bottom-right. A real DOM measurement
mirror copies the textarea's computed font, spacing, wrapping and padding;
text is assigned as a text node, never HTML. Native Range line rectangles
are made local to that mirror with CSS zoom removed. This is text-layout
measurement, not viewport/popover positioning or character-count estimation.
The mirror is clipped to zero layout height, invisible, non-interactive and
ARIA-hidden; it cannot add scrollable space and is removed on unmount.

`signatureLayout` in hub-composer.ts owns the allocation decision from those
measured boxes and the actual command cluster dimensions. If the bottom-right
command rectangle is clear, it shares the last line. A real intersection
reserves one command-height band below the textarea. What collides is INK
with PAINT (board #203, owner 2026-09-17: "到了第二行 这 3 个按钮好像就被撑到下一行了
中间多出了空白的一行"): a line's rectangle carries its half-leading
(`inkInset` = (line-height − font-size) / 2) and a command's hit box extends
`--control-paint-inset` beyond what it paints. Measured at 1440: a 28px pointer
command beside 20.25px lines dipped 2px of hit box into the preceding line's
leading — nothing visible touched — and every two-line draft with a full
first line reserved a 28px band; now `reserved` is 0 there, still 28 when the
last line runs under the commands (right 1101 > 1068). A 44px touch command's
paint (inset 6) does reach the preceding line's ink, so the phone keeps its
band — the #186 rule that a tall touch target can hit a long preceding line
even when the last line is short still holds, measured against paint. **The
commands stand centred on the field's single-line height, not glued to its
bottom** (board #229, owner 2026-09-21: "消息发送按钮在详细框里行没有上下居中对齐"):
after #228 the phone's group is 32px inside a 44px line, and at `bottom: 0` it
sat 6px low. `.compose-line` captures `--composer-line-h: var(--control-height)`
before the dense group redefines the token, `.composer-actions` takes
`bottom: calc((line − control) / 2)` (6px on the phone, 0 on the desktop's
28-in-28), and `growComposer` reads that `bottom` back as `lift` so
`signatureLayout` moves the collision box AND the reserved band up by the same
amount (`reserved = controlsHeight + lift`, 38 on the phone). Measured at
390: controls 746–778 in a 740–784 field (centre delta 0); a short last line
shares the row; a last line under the commands reserves 38px. **One measurement per pending frame, never in the input handler** (board #444): the text effect, a font completion and the ResizeObserver each call `requestGrow`, which schedules `growComposer` in the next animation frame; the triggers that come before that frame share it. The input handler measures nothing; it used to run the transaction once there and again from the text effect, each a forced layout. The measurement still lays out once in its frame (the #444 profile: growComposer 726-757 ms per 12 s of typing at 6x, from 1194-1262), and a ResizeObserver or font trigger lands in the frame after the one it was noticed in. The geometry is the same as before (390 px, empty / one line / wrapped / past the ceiling, read back on the #444 rig). **The row is a relayout boundary, written only on a change** (board #466; owner 2026-10-25: "我现在感觉打字又变得特别卡了，尤其是上方有很多消息的时候"): the feed was not re-rendered per key (the five counted functions — Hub's blocks, askTurns, renderMarkdown, markMentions, markIssueRefs — made 0 calls per key on main, before the turn rail and after #444), it was re-LAID-OUT — growComposer wrote the row's own style (a minHeight pin set and cleared, the reserved band reset and restored) and the textarea's, then read geometry, about 4 forced layouts per key, each from the document root, so their cost was the whole document's: 1123–1276 ms of layout over 30 keys at 6x with 320 messages loaded, 224–258 ms with 20 (Chromium 153, 390 px; keydown → second rAF, a latency proxy, p50 69–75 ms vs 34–37 ms). Now `.compose-line` has `contain: size layout` (not paint: the focus ring, the commands and the mirror must not clip) and an explicit height — the field's used height (its own clamp in CSS order, max first and then min, so min wins when they cross, CSS2 §10.7; fractional) plus the reserved band, counted once — that holds the space while the textarea measures inside it (so #180's transient expansion cannot happen, without a pin) and is written only when it changes; the row's own writes are skipped when the value is equal (the textarea's and the mirror's measuring writes stay inside the boundary). No measurement reads the shell back, and the composer notifies nobody of its height (board #467, below). `Hub.mount.test.ts` pins it in a 120-message room: a keystroke mutates nothing outside the row and writes no row style (it proves the DOM did not change, not that no effect re-ran). Same rig after: 71–75 ms of layout with 320 messages, 45–53 with 20; the proxy p50 35 ms vs 28 ms: the per-key cost's dependence on the room is much weaker. Typing across two wraps (90 keys): 3931–4103 → 818–885 ms of layout; the wrap keys themselves still cost a feed relayout (the feed's viewport really changes), as before. The geometry rows (empty, one line, short and long last line, three lines, the ceiling, cleared, a 0.6× viewport and back) read identical to main with a fine pointer at 390 and 1280 and at 390 with UI zoom 1.3, and with a COARSE pointer at 390 (Chromium touch emulation and the pointer/hover media features; `any-pointer: coarse` matched, the field's min-height 44px) with and without zoom, including a 150px-high squeeze where the field's max-height (42px, 32.3px zoomed) falls under its 44px min-height — the textarea keeps 44px and the row matches it (the zoomed run differs from main by 0.1px in one row, sub-pixel rounding). A reply chip and an attachment change the shell with the row unchanged; the feed stays at its tail in each, with both pointers. Not measured: a real Android WebView or IME. `field-sizing: content` does not replace it: it sizes the height only, not the signature band, and the macOS WKWebView follows the OS's Safari, which has it only from 26.2. At the scroll ceiling the commands keep their own bottom band outside
the scrolling text; no typed line loses a permanent right column. Only an
empty placeholder gives width to the controls, and the empty field stays
one native control high.

The shell wears an input's radius (`--ui-radius-control`) and the row content
inset (`--menu-item-padding-x`) since #203: its 16px radius on a 32px desktop
shell was a full semicircle and the first glyph, 6px from the border, read as
squeezed into it (owner: "尤其是文字在靠近边缘的位置 感觉被挤到了半圆里面一样"); the
50px phone shell had read as a rounded rectangle all along. Since board #236
(round 3) the composer paints the BAND: a full-width fill under the tab strip,
the same fill the lit tab wears — the owner's Chrome screenshot: the active tab
and the toolbar are one colour, the omnibox its own field inside ("底下的框是一
个单独的一个输入框 但上面整体上你有这种tab 的这种样"). Round 5 made that fill the
agent bubble's (`--bubble-in`/`--bubble-line`); round 3's `--surface` is gone.
The shell itself stays a complete bordered field. `--composer-inset` is the
BAND's inline inset, which the strip consumes on its RIGHT only: since #237 the
strip has no leading inset beyond its 2px scrollport padding, so the first tab
starts at the column's edge the way a Chrome tab strip meets the window, while
the field keeps its inset — the lit tab's left edge no longer has to meet the
field's.

This explicitly reverses the #168/#180 no-mirror/side-column layout rule:
the mirror was unnecessary for a separate row, but is necessary for the
owner's signature layout. The old hardcoded SEND_ZONE, inline recipient
popup and send/interrupt arming are not restored. Existing width/height
observation (including changes to the command cluster alone), native input
events, font-preference changes, initial font readiness and subsequent
font-load completion all call the same growth owner. The font listener is
removed on unmount. Measurement retains #180's
synchronous row-height hold; the parent is not notified of the height at all
(board #467, below). No value/caret rewriting, timer or layout animation
is added; draft, paste, IME, menu and transport owners are unchanged.

Verification: Chromium 152.0.7977.64 with the real Hub and isolated RPC
fixtures covers desktop, 390px coarse, 360px and wide-touch layouts, both
themes, reduced motion, long/short final lines, the preceding-line collision,
scroll ceilings, width/height changes and native CDP composition. The layout
matrix passes 810 checks, reduced motion 250, and deliberate missing-band/
wrong-font negative controls 41. A final source-hash-matched build passes
29 focused checks including command-only resize and font-completion wiring;
removing the font listener breaks parity, restoring it restores parity.
Unit vectors pin allocation; the real Hub mount pins late font events and
unmount cleanup. This is not an Android OS-IME acceptance pass.

The final global-font comparison also reproduced a pre-existing Feed issue,
recorded separately as #189: changing the UI font to DejaVu Sans Mono leaves
a 457px tail gap on the 390px fixture in both main `23e090fb` and #186,
while desktop remains at zero. It is not repaired by the composer change.

### Expanding exists only when the row overflows (board #266, 2026-09-28)

Owner, 13:44 (phone, LingTing, one agent): "为什么这个agent卡片 下边缘的圆角给反了，
其他会话我看到是正常的". The tab geometry was right. That room's roster had been
EXPANDED once on the device, and the wrapped list closes a lit card as a
rounded box with no feet — correct for a list, but with one agent the list is
one row and reads as the strip with its feet turned inside out. Orchestrator
ruling 13:59: expanding is only meaningful when the single row overflows.
`Roster` renders `expanded = expandPref && overflowing`: a room whose cards
all fit gets no chevron and keeps the strip's lit tab, whatever the remembered
preference says; the preference is kept and applies again once the row
overflows. `overflowing` is measured by the strip's one observer
(`ui/scroll-edges.ts` `rowOverflows`), always in the SINGLE-ROW form: while
wrapped, the `expanded` class is lifted, the row read and the class restored
in one synchronous block, so no frame paints the probe; the list's `%`
figures are hidden outside the wrapped form so the probe reads exactly the
strip. The chevron's grid column stays reserved when it is not offered: with
the column collapsing, a room between the two widths (574 vs 602px on desktop
at 900px) stayed whichever way it had arrived. Measured on the live server
in Chromium (agent-browser), 390px dark and 1440px light: LingTing with the
pref set draws the one-path tab with feet and no chevron; tmux-mobile at
390px still wraps under the pref; a 1440 → 380 → 1440 viewport sweep gives the
same answer at each width in both directions.

### One roster centre line (#186, 2026-09-12)

Owner, 15:39: "agent 卡片和展开按钮不在上下居中的线上。"
The disclosure wrapper now matches the card's painted height plus its
vertical inset and the scrollport's two 2px insets. Its native button is
centred inside that wrapper; the cards and Add align on their row centre.
There is no new size token or glyph offset. The wrapper remains bottom-aligned
when the list expands upward, keeping collapse at the same reachable position.
Chromium 152.0.7977.64 measured the old disclosure 3px below the card centre
on desktop and 1px below on 390px coarse input, in both themes. Both offsets
are now zero; restoring the old wrapper CSS reproduces the mismatch.

### The destination strip is a tab strip (board #236, 2026-09-22)

Owner: "Agent 卡片标题：能不能做成类似 Chrome tab 栏的样式？选中哪一个，哪一个
就是亮的，其他在旁边" — and on the pre-#236 look: "现在太多都是通过颜色块加选
择线框的形式了". The cards' wash + accent ring said "selected" with a colour
block and an outline; the tab says it with SHAPE and continuity: the lit
tab and the composer shell are one surface (the normative idiom lives in
design-language.md § paint species — rest bare, hover `--surface2`,
selected `--bubble-in` + `--border`, bottom open onto the shell in the
single-row strip; the wrapped expanded list keeps a closed rounded box,
a list is not a tab bar). The strip's bottom scrollport inset went to the
tab (it must reach the floor), so the disclosure wrapper height carries
`+ 2px`, not `+ 4px`. Status dots, context rings, unread marks, @ marks,
the dashed filter ring and the Stop-on-dot all survive unchanged — they
are function, not the retired chrome.

Three review rounds, same day (owner: "整体看起来比较生硬" → the Chrome
screenshot) and a fourth for contrast. Round 2 fixed the snap (the tab paint
transitions on `--t-move` ease — switching destination is the selection
MOVING, so it crossfades and reshapes; reduced-motion still disables it) and
patched the 1px seam with a z-index. Round 3 replaced the mechanism: the
outline + hairline model left
"一堆缺口" — a gap in the line under every lit tab, worst under All where
every tab is lit — because it said "attached" with LINES. The owner's
screenshot says Chrome does it with COLOUR: the lit tab and the composer
band share one fill, no borders, no hairline, and the input
stays its own complete field inside the band.

Round 4 gave that colour enough contrast to READ (owner: "选中和没有选中的
这些 agent card 的显示差异更明显一点…深色和浅色模式下都要考虑好"): a 3%
`--surface` wash on both the strip and the band left barely any step, so the
two fills became per-theme OPAQUE tokens in app.css. Opaque on purpose: the
lit tab and the band must be the SAME colour over different backdrops, which
a translucent wash cannot promise. The inactive tab's LABEL dims to
`--text2` as well — two signals for one state, as Chrome does — while avatar,
status dot and context ring keep their colours: those are live facts, not
chrome.

Round 5 put the step on the other side and joined the whole tray to the
conversation's own palette (owner, same evening): the lit tab and band wear
the AGENT BUBBLE's paint — `--bubble-in` fill, `--bubble-line` edge ("和
Agent 返回给我的消息框的亮度色彩差不多就可以…整体加一个稍微淡白色的边") — and
the contrast is the FRAME going darker beneath (`--hub-tab-frame`: dark
`#06060a`, light `#e2e2e8`), not a brighter tab ("会不会有点过亮了？…把其他
地方变得更暗的方式来解决呢"). `--hub-tab-band` is deleted: there is one
bubble paint, and a second token for the same colour would drift from it.
The enclosure closes without a seam because the lit tab's fill overlaps the
band's top edge by 1px — same colour, so the outline simply breaks where the
tab joins.

**Multi-select is ONE enclosure** ("如果是选择多个 Agent，就用一个大的包边。
注意 Agent 和 Agent 之间的卡片不要有很多线拐来拐去"): under All — and while
the All tab PREVIEWS it — `.tabs.all-lit` makes the DESTINATIONS GROUP the
lit tab (one fill, one edge, its join over the floor line) and
switches every card's own paint off. No border logic between siblings exists
to zigzag, and the per-card `preview` class is gone with it: hovering All
shows exactly the shape clicking produces.

Round 6 fixed what the first enclosure got wrong (owner, same evening). The
group is `.tabs` — the All tab plus the live agents — and it is sized to its
CONTENT, so the enclosure ends after the last agent instead of framing the
`+`, the stopped identities and the empty row behind them ("上面框的这个区域
有点过分大了…不要把加号后面的这些区域也都框出来"); naming that group is also
honest, since those siblings are not destinations. **`.tabs` carries
`flex: none` in the single-row strip**, and that is load-bearing: as a
shrinkable item of the scrolling `.cards` it absorbed every bit of negative
space once the tabs overflowed while its own `flex: none` cards did not, so
the cards spilled out of the group and the stopped cards and the `+` drew ON
TOP of them (review caught it before merge; Chromium at 300px with four 90px
tabs: group right 198 vs. last tab right 368, stopped card left 200). The
wrapped list is the opposite case and keeps `flex: 0 1 auto; min-width: 0`,
where the group shrinks to the container and wraps inside itself. Measured on
the phone at 390px with five destinations: group right 469 = last tab right
469, the `+` at 471, the strip scrolling as before.

**Superseded 2026-09-24 — the phone strip matches the desktop.** Measured on a
390px touch profile: row 44 → 36, All/+/disclosure 44×44 → 36×36, paint inset
6 → 2, the 32px paint unchanged; the compact `padding-block-start` shove on
the tab and All contents and the compact marker inset are deleted, since the
desktop inset needs neither. The owner's call ("手机对齐一下桌面…比桌面预留的还
要大…预留的都要宽") overrides the 44px floor here, as `.compact-tools` already
does for the dense tool groups; targets stay 36px on both axes.

**The phone card is at the touch floor; surplus row air can still shrink**
(owner, 2026-09-23: "tab 栏可以高度稍低一些…agent 卡片和下边的消息框之间间距小一
点"). On coarse the card's minimum comes from `.agent-select`'s 44px target,
not from its paint. The first round reduced card paint but left a disclosure
surplus in the row; that surplus was removed only in the later correction.
What did come out first: the coarse `--roster-paint-height` 34px → 32px (the card's
`min-height` was 46px, now 44px = the touch floor exactly), the band's top
padding 6px → 3px, and the scrollport's top inset 2px → 1px — six pixels of air
between the cards and the field, none of it target. And the band's `border-top`
is gone: a full-width top edge drew a horizontal rule between the strip and
the input area ("Agent card 和下面这个区域中间分隔的横线不要有"), while the lit
tab above already closes that side of the enclosure and beside it the frame
steps straight into the band's colour. Measured in both themes, desktop 1280
and phone 390: single selection and All. A further reduction of the band's
top padding from 3px to 1px missed the owner's intent. The 2026-09-23
correction restores that 3px and takes the space from INSIDE the tab row:
the now-unneeded 1px scrollport top inset and 2px disclosure surplus go
away together (the old upper team marker is gone). The 44px touch target
remains; compact tab content moves 2px toward its open bottom via
`--ui-gap` top padding within the same hit box, reducing the visible gap
below the name without severing the selected tab from the band. Chromium
152 desktop: row 36px -> 34px, name still 9px above/below, field top 6px;
at 390px with coarse CSS simulated: row 46px -> 44px, text gaps
14/14px -> 16/12px, field top 1px -> 3px. Real phone not measured.
The owner's 08:55 correction found the remaining root cause: the compact
button's shifted content put the avatar centre 2px BELOW its context ring,
which was independently positioned against the card. The ring now lives in
`.avatar-slot` beside the image, sharing its centre by construction. Ring
and avatar shrink from 26/20px to 24/18px; their 1px gap and 2px stroke
remain. Compact content padding uses two existing `--ui-gap`s, taking 2px
more from the text's bottom gap without shrinking the 44px native target.
The selected tab's paint top inset shrinks from coarse 6px to `--roster-gap`
(2px), while desktop stays at 2px; the strip itself still has zero top
padding. Top corners move from `--ui-radius-control` to `--ui-radius-panel`
(10px -> 14px; reversed to `--ui-radius-row` 12px on 2026-09-23 17:19 — "半圆
半径变大了…稍微小一点显得更加精致", and 12px is the context ring's own
curvature), the team pill to `--ui-radius-row` (12px); the bottom stays
open into the band. Chromium 152 before/after: desktop ring/face 26/20px ->
24/18px, their centre difference 0 -> 0, row 34px and text bottom 9px
unchanged; 390px with coarse CSS simulated: 26/20px -> 24/18px, centre
difference 2px -> 0, text bottom 12px -> 10px, selected paint top 6px ->
2px, row and hit box both 44px. The meter role and exact percentage remain
in accessibility output. Real Android WebView remains to be checked.

### All selects the addressed cards (#186, 2026-09-12)

Owner, 15:39: "点击 everyone 图标，应该上方展示好像所有 agent 都被选中了一样。"
The existing All command remains the single broadcast entry; it now also
selects every managed card's paint and `aria-pressed` through one `isAddressed`
predicate. Stopped slots remain unselected. A named card click still calls
the existing recipient setter, narrowing All to that agent; no membership
store or new destination is added. Hover wording names the aggregate
destination while All is selected. Body mention marks and reading filters
retain their separate meanings.
The real Hub mount test pins All -> every managed card -> one named card;
the single-name-only predicate fails as a negative control. Chromium
152.0.7977.64 verifies the same paint/ARIA states in both layouts and themes.

### One input row and one All command (#180, 2026-09-12)

Historical layout: #186 above supersedes the side-by-side row and no-mirror
rule. The All command, guarded live menu and measurement safety rules remain.

Owner, 14:22, verbatim (the subsequent 14:26 correction replaces only the
card's capacity encoding):
> A 背景填充的方案。everyone 的按钮应该是一个圆形的小按钮在 加号 左边 ，加号还是按照原来在发送键左边的方案，一起发发送的消息在同一行，就是不额外把消息框撑高一行，发送按钮在同一行就行，停止按钮可以是选中 everyone 后再次点击，才显示菜单栏选项 stop

Textarea and All/Attach/Send share one normal-flow flex row, in that order.
The textarea grows in the remaining width; commands align with its bottom,
not a separate footer. Attachments retain their own rows below it. Use the
existing natural-height measurement and CSS ceiling, not the retired mirror
or overlapping corner controls. Height notification measures the whole
shell, including attachments. Its local ResizeObserver watches the available
chat column and fixed command group, not the textarea it resizes, and reuses
the same calculation when text width or the CSS height ceiling changes.
Chromium 152 exposed both mistakes: observing the textarea produced resize-
loop warnings; a height-only viewport shrink left a 145px draft clipped to
90px with `overflow:hidden`. A shrink now enables scrolling, and growth
releases the old ceiling without waiting for another keystroke.
Natural-height measurement also holds the existing input row's minimum
height synchronously until the textarea's final height is set. Otherwise
`height:auto` briefly shrinks a four-line draft by 61px, expands the Feed
and clamps its scrollTop during a width resize; restoring the textarea
then leaves a 61px tail gap. The row hold is removed in `finally` before
the shell-height notification. It is not a mirror, timer or Feed correction.

All is the PINNED TAB at the strip's head (board #236, owner, 2026-09-22:
"不用隐藏，我不展开就看不到吧…都显示全了" — supersedes #204's expanded-only
gate, whose reason was the 2026-09-17 "藏到展开列表里"): Chrome pins a tab as
an icon-only tab at the far left, and this is that — always in view,
collapsed strip included, wearing `bots` — a small CROWD of the same bot mark
a single agent's glyph uses (owner, 2026-09-22: "不用画人，画成 Agent 类似的
Logo"; 2026-09-23: "可以多画几个机器人"; the group-of-people and `collab`'s
orbiting dots both failed the glance test). It used the avatars' size
(`--roster-avatar-size`, the token). The side-by-side heads each read at about
7px at the atom's 16px size
and looked muddled even at 20px (owner, 2026-09-23). Three heads now recede
behind a single readable foreground face; the rear contours end at the front
head rather than crossing its strokes. When the avatar shrank from 20px to
18px, rendering three heads at 18px became soft; the leading tab now has
its own `--roster-all-icon-size` at 20px, independent of the gap between
tabs. Its fine-pointer box stays 24px (`20px` icon plus `2px` per
side), and the strip has no extra leading inset beyond its 2px scrollport
padding. The field
keeps its normal inset; the tab's paint need not start at
the text field's left edge. On coarse the 44px square remains the touch
target even though that necessarily keeps some space around the icon.
Chromium 152 headless, isolated Roster/Composer preview: 24px fine-pointer
button; narrow viewport with the coarse CSS values applied: 44px All and
agent targets, 1px from the band top to its input field. The browser's device
emulation did not report a coarse pointer, so this is not a native phone
measurement. The tab retains `pressed`, `hasPopup` and `expanded` for the
All menu, wired into `Roster`
(`allMenuOpen`, `onall`). The span is `.acard` so selected All is a LIT TAB
like any card's; the CommandButton inside is `bare` and its `engaged` wash
is switched off locally — the tab is the paint, a wash inside it would be a
colour block again; the accent ink remains as the pressed signal. Hovering
or focusing the tab PREVIEWS the choice (owner: "鼠标悬停…看到的就是所有的
Agent 被选中或者激活"): `allPreview` lights every live, not-yet-addressed
card with exactly the selected tab paint (`.acard.preview` shares the
`.acard.sel` rule); touch never previews — a finger has no hover. #180's
"never a card" holds: no `data-agent="all"`, no Stop, no meter. Selected
All still opens the All menu on a second activation; Send is the only
solid CTA.
First activation selects `ALL_TARGET`; another activation opens the existing
Hub ContextMenu. Constructive Record only comes first and clears All
directly; the amber interrupt command appears only while members are busy,
disabled during an in-flight interrupt. A NAMED card follows the same shape
since #196 (owner, 2026-09-13: "agent选中卡片时，再次点击不是取消选中，而且展开选项卡"):
a click selects it; a second click on the card that IS the recipient opens the
Hub agent menu anchored to the card (left-aligned, card kept clear) with
Record only leading in place of "Talk to" — that is how a card is deselected
now; a click on any other card, or under All, moves the recipient. The click
toggle (`recipient === name ? '' : name`) is gone. A long-press opens the same
menu at the card too (`ui/longpress`, design-language.md § menus); a mouse
right-click keeps the pointer. `Hub.mount.test.ts` walks select → second click
→ Record only; Chromium 390: the menu's left edge = the card's (113), a hold at
finger x=77 on a card at 12 opens at 12.

The menu captures its opening room in the existing context-menu record and
closes if that room or destination changes. Its items follow current
busy/pending state while open, rather than freezing the opening snapshot.
Dispatch checks room, destination and this menu instance before revalidating
busy membership through the existing interrupt function. It
does not kill processes or change the recipient. No new listener, Back stack
or popup owner is added. Double Ctrl+C still mirrors the interrupt offered
for the selected named card or All menu; record-only is a no-op. The Send,
staging, draft, IME and command-palette gates remain in their original owners.
Chromium 152.0.7977.64 measures a 34px pointer / 50px coarse empty shell,
with native 28/44px controls on the same line. Seven desktop/390px light/dark,
reduced-motion and 360px variants cover multiline text, attachments, width
changes and menu actions; separate height-only shrink/grow and real Feed
scroll checks pass without ResizeObserver errors. Disabling only the
temporary row hold restores the 61px tail gap; removing that override
returns to zero. Browser coverage uses controlled RPC and synthetic IME;
native WebView/IME and owner-client acceptance remain separate.

### Group verbs on All and on a team name (board #258, 2026-09-28)

Owner, 2026-09-28 03:08: "右键点击 所有 agent 按钮或者 team 名字，应该也有选项卡，比如可以一键重启全部，停止全部等等功能". Right-click (desktop) or long-press (phone) on the All tab, or on a team name, opens the ONE Hub ContextMenu with the group's verbs; All's click behaviour (#180: select, then a second click opens the menu) is unchanged, and right-click opens the same menu whether or not All is the destination.

- **All** (every managed agent in this room): `Record only` while All is the destination, else `Message everyone`; `Interrupt all` (only while any member is busy, disabled during an in-flight interrupt); `Restart all (N)`; `Start stopped (N)` (only when some are stopped); `Stop all (N)`.
- **A team name** (that team's members, nested sub-teams included): `Record only` / `Message team`, `Interrupt team`, `Restart team (N)`, `Start stopped (N)`, `Stop team (N)`, then `Configure team`, which opens the Teams editor on that team through the same device-aware entry as `Configure agent` (the Agents page on desktop, Settings → Teams on a phone). A stopped member belongs to a team by its launch recipe: `hub_agents` returns `stopped_teams` (window name → team path) for every agent home whose window is not live, since a stopped identity has no row of its own.
- **A team with nobody running** (board #287, owner 2026-09-30: after "team stop" the team tab disappeared and the team could only be started member by member): the roster still draws it, after the live cards among the stopped identities, as the team's name over its dimmed stopped cards (`stoppedGroups`, from `stopped_teams`; two or more stopped members, the `namedGroup` rule, a lone one being its own card; a team with any live member keeps its live group). The name is not a destination: a click opens the team menu, which offers `Start stopped (N)` and `Configure team` only, and Start starts every agent it counts (board #313): one `hub_team_restart`, then, by its own `hub_agent_restart`, each counted agent the answer does not name (`startStoppedTeam`): a runtime joiner, which the definition does not list, and a fork the person stopped, which a team RESTART leaves stopped (#311) and this explicit Start does not. Before, N counted them and only the members started, with no word. Who failed is named; a team call that fails whole, this one or `Restart team`'s, names everyone, with the server's reason (board #318: a deleted definition or a full `agent_cap` fails every retry the same way), and starts nobody one by one. A member the team's CURRENT definition no longer has is not counted as its stopped member (`stopped_teams` checks `spawn::in_current_team`; validator 06:53): starting the team must not bring a dropped member back from its old materials, so such a home stays a loose stopped card.
- **Order and weight**: rising consequence, destructive last (the agent menu's rule). A verb with nobody to act on is not offered. Remove is a TEAM's verb only, last and always confirmed (board #95: `Remove team (N agents)`); All never removes everyone.
- **Confirm**: `Stop …` always asks (ConfirmDialog: "Stop N agents (group)?"); `Restart …` asks only when a member is busy, because a restart cuts the running turn; `Start stopped` and `Interrupt` run at once.
- **Mechanism**: a group verb is the per-agent RPC (`hub_agent_restart` / `stop` / `interrupt`) run once per member, captured when the menu is built, with two exceptions. A team's Remove is ONE `hub_team_remove` for exactly the members its confirm listed (`only`: the preview's names; one that joined meanwhile is left and reported `not_confirmed`, round 7) (#95: the server applies `projects::agent_remove` to every managed home whose recipe names the team or a sub-team of it (by whole path segments: `squad/sub` is in `squad`, `squadron` is not), reports `removed` (a joiner `joined`) and `refused` (with the reason; a home that could not be deleted is a refusal, not a success: `agent_remove` renames a home aside before deleting it (a parent that refuses changes nothing) and, when the delete fails part-way, puts what is left back under its name and rewrites its `launch.json` marker, read before anything was touched, so the member is still listed and a retry passing `only` finishes it, round 2); the confirm's member list is the same call's `preview`, the server's one membership rule, and a preview reply opens the confirm only while the shared confirm's ONE epoch it captured is still current: `setConfirm`, the only writer of the confirm, moves it on every open, replace or close, whatever produced it (a group gesture, an agent's or a project's action, a cancel, a back gesture), and so do every group gesture and every project visit (rounds 4-6: an older team's reply landing late had replaced a newer confirm under the person, after a room A -> B -> A visit an old reply still opened, and it replaced an individual agent's Stop confirm); a malformed `only` or `preview` refuses at the door; the definition is untouched). A TEAM's restart, and a team's start when nobody in it is running (#287), is ONE `hub_team_restart`, which aligns the team with its current definition (board #286, agents-overview.md § Agent teams; `tmm agent restart --team`) — a per-member replay cannot stop a dropped member or start an added one — and its retry passes `only`, the names that failed, so a member that already restarted is not restarted again. That start then runs `hub_agent_restart` for each counted agent the answer does not name (#313). Otherwise no new server route, and `tmm agent restart|stop|interrupt <name>` already gives an agent the same reach (CLI parity). Every member is tried once in parallel; a failure never stops the others and a success is never retried. A partial failure names who failed — Interrupt included (review: its failures had reached only the console): in the confirm dialog for a confirmed verb (whose retry runs only the failed members), in the composer's feedback slot for an unconfirmed one. An unconfirmed verb offers no retry entry (orchestrator 04:17): the notice names the agents, and each one's own card retries it; choosing the group verb again acts on the whole group, as it says. The pure decisions live in `hub/group-actions.ts` (`groupScope`, `groupActions`, `runGroup`, `restartNames`, `startStoppedTeam`) with unit tests; `Hub.mount.test.ts` covers the menus, the team scope, confirm rules and partial failure.
- The orchestrator's own window is included: the owner chooses from the UI.

### Comparable avatar meters and content-sized cards (#180, 2026-09-12)

Owner, 12:13, requested a narrower card and a meter integrated with it:
> Context window 百分比进度条：这个进度条现在看起来还是有点丑，感觉像在边缘框上多了一条线，这条线和原来的框没有任何关联。

After comparing card-ground fill and an avatar ring, the owner superseded
the temporary fill choice at 14:26:
> 背景色有一个不好的是有可能卡片宽度不一样，大家对进度感知不一样，要不用圆环的方案吧，注意头像一定用圆形，圆环刚好包括头像大一圈。然后 agent 卡片现在右边的空白太多了，就自适应卡片宽度，不要 撑开这么多。agent 卡片现在高度有点太低了，已经贴近头像边边了，可以稍微留一点边冗余，包括给进度圆环留冗余，还有颜色，就绿黄橙红，不要有中间插值不好看的过渡色，看着颜色怪怪的

The original 26px outer ring around a 20px avatar shrank to 24px around
18px after the owner requested a smaller, properly centred pair. Still, 1px
of ground separates the image from a 2px stroke. The card paints 30px high
for pointers and 34px for coarse input, leaving 3px/5px outside the ring. Its container
includes the existing paint inset; native commands remain 28/44px. Avatar
and ring stay round through the one app.css corner-policy owner.
The existing meter exposes its bounded value and exact reading through ARIA;
expanded cards also show the exact percentage. Unknown means no ring,
zero has an empty track, and over-capacity values fill one circle while
retaining their exact text.

`ctxColor` is the single capacity classifier: green below 50%, yellow at
50-69%, orange at 70-84%, red at 85% and above. These four existing status
tokens replace the interpolated CLI-statusline ramp. The 85% imminent-
compaction anchor remains; neither CSS nor JS interpolates between hues.
The ring has fixed geometry, independent of name/card width; the old edge
bar and the rejected ground-fill prototype are not production mechanisms.

The newer auto-fit request supersedes the 2026-09-11 08:41 hover-reveal
decision quoted under #173 below. Cards no longer reserve invisible Watch
or Stop slots. Busy cards carry their real Stop; idle cards carry no action.
Watch remains in the same right-click/long-press ContextMenu on both input
types. Hover never expands a card or covers its name with actions. The
expanded, height-bounded view wraps the same content-width keyed cards
instead of stretching them into fixed columns. Recency ordering, input-
held order, disclosure persistence, reading transaction and status dots
retain their existing owners.
During the existing pointer press lifecycle only, rendered Stop membership
is held so a turn ending cannot remove the pressed target or shift its
neighbors. Current busy membership still disables an ended Stop; release
on pointer-up/cancel adopts current layout, without a timer or another
classifier. Expanded percentage text reserves four monospace characters
(the wire value is u8), so changes from 0% to 100% do not move targets.
Chromium 152.0.7977.64 verifies 26/20px concentric geometry, circular
avatars, 30/34px paint, native target floors, content widths, hover stability,
menu Watch and the four colour boundaries across desktop/390px light/dark,
wide touch, reduced motion and 360px. A forced zero-fraction ring fails the
computed visual-fraction check and recovers after removing the override.
The mounted press regression proves slot retention with live disabling;
native-device gesture and owner-build acceptance remain separate gates.

### Compact card paint and secondary All (board #176, 2026-09-12)

Historical geometry: #180 above replaces the edge meter, reserved action
slots and 24/32px card paint, not the native scrolling/selection mechanisms.

Owner, 00:02 (repeating the 2026-09-11 screenshot report), verbatim:
> 这个card行太高了，看着太难看，你要做的精致一点，还有类似检查一下，很多卡片按钮什么的，不要这么傻大的，上下文的进度条稍微粗一点明显一些。还有这个展开箭头和卡片，中间直接硬截断了，不好看，要融合完整一些。
> 还有everyone按钮太大了，而且占据了主要位置，不好用

The strip had kept full-height card backgrounds after commands adopted inset
paint. Cards now use the same `--control-paint-inset`: 24px pointer / 32px
coarse paint inside unchanged 28/44px native targets. Remove the extra 4px
outer vertical padding; the ordinary strip becomes 32/48px, including its
2px scrollport padding. Skeletons use the same paint inset. Selection and
filter outlines follow the painted boundary rather than crossing the
20px avatar in the compact interior; focus and sibling Stop/Watch targets
remain separate. The existing `ctxColor` meter becomes 3px and straddles
the painted lower edge by 1px to clear the avatar, with rounded ends; percentage/ARIA and
missing-versus-zero semantics are unchanged.
Expanded names retain wrapping, with padding for the paint inset and meter.
This leaves ordinary single-line geometry unchanged while letting long names
grow their row instead of crossing the 3px meter.

All is secondary, after the named and stopped identities, before Add. It is
an icon-only choice in the collapsed strip, labelled in the expanded list
and always named in hover/ARIA and the selected-destination placeholder.
Its resting paint is neutral/unframed, not a permanently accented first
card; selected All retains the accent capsule. This deliberately supersedes
the first-position/broadcast-emphasis treatment from #168/#173, not their
selection or interruption contracts. The same busy-only All Stop remains,
including the double-Ctrl+C equivalence; no new destination sentinel.

The single native horizontal scroller meets the disclosure without an extra
gap. `ui/scroll-edges.ts` measures which physical ends still hide content;
the shared `.edge-fade` alpha mask softens only those ends. It is an overflow
cue, not an overlay covering actions or a substitute for fitting controls.
At an end, that end is fully visible; a fitting or expanded list has no
horizontal mask. Keyboard focus also suspends the mask: native Tab and
menu focus return otherwise leave an edge glyph/focus ring visibly faded.
One action observes scrollport/items and direct-child
changes, cleans up on unmount and adds no timer, custom scrolling or
selection listener. The same keyed list, recency hold, disclosure preference
and parent reading transaction remain authoritative.

### Card refinements (board #173, 2026-09-11)

Owner, 08:39: "卡片显示优化，context 长度比例还是直接帮我可视化出来，还有 everyon 可以换一个样式，不然我以为还是和 agent 会话一样。还有终止按钮，不要圆形的阴影了，还有这个黑方块看着不知道是停止的意思，是不是换个颜色？让我能更容易够理解这个按钮的含义。还有缺少了双击show 单独过滤某个 agent 消息的能力，是不是可以双击后，卡片样式给我一些改变。"

Originally 2px (strengthened by #176 above), `.ac-bar` restores context usage at the card's
bottom edge, in both strip and expanded views. It uses `ctxColor`, not a new
threshold or colour family; zero is a reading, missing data has no bar, and
over-capacity readings saturate the fill while hover/ARIA retain the exact
percentage. The track sits between the rounded corners, costs no layout
height and never intercepts clicks or clips the command focus ring.
Chromium 152 desktop/390px light/dark, collapsed/expanded comparisons keep
card and roster boxes identical across 16 captures; fill/track ratios match
the reported percentage. A zero-fill negative control breaks that ratio.

The everyone choice is a broadcast capsule: no avatar tile, a group glyph
and accent-ink label, with the same accent fill/border for selected state.
It is deliberately distinct from a named partner, not another agent. Its
round-corner exception stays in app.css, the existing corner-policy owner.

**Double-click focuses an agent** (lead clarification, 08:48). There is no
single-click delay or rollback: clicks act immediately, and a fine-pointer
double-click explicitly selects the live agent and toggles the existing feed
filter. The second click in that native sequence does not toggle selection
off. Another double-click clears the filter and leaves the agent selected.
Stopped slots only filter; their click menu opts into the shared
`menuHeightLimit` cap before `menuPlacement` measures/flips it. A viewport-only
clamp could cover the trigger when neither side fits the full menu; limiting
height to the larger side keeps the second click reachable and scrolls the
menu internally. Other menu callers retain their existing placement.
Coarse pointers and keyboard users retain the ContextMenu filter command,
which remains a reading-only choice. The strip IS the filter indicator
(owner, 2026-09-23: "不要在上面显示了，直接在我们的 Agent tab 栏做强化显示…
把当前的卡片直接亮起，其他全部变暗"): while a filter is on, `.cards.filtering`
dims every other card, the team labels and the All tab to
`--control-disabled-opacity` (an opacity crossfade on `--t-move`), and the
filtered card keeps full ink and an accessible label. The tab paint is
untouched, so dimming says "not in view" and the paint still says who you
are talking to. The feed's sticky banner with its ✕ and the dashed card
outline are deleted — one indicator, and the exit is where the entry was:
double-click again, the card menu's Show everything, or the back gesture.
Because the card is the only indicator, the filter lives only while the
strip draws that card, live or stopped: an agent removed from the room
clears it, or the feed stayed filtered with no mode shown and no exit
(#241, validator, 2026-09-27).
A heavier avatar ring was the owner's other option; it was not taken
because that ring is the context meter. Dimming alone said that something
changed, not what (owner, 14:50: "只是颜色变暗了，没有任何提示…这个 Filter 和
正常状态的差异太小了"): the filtered card also carries the filter verb's own
`filter` funnel beside the marks column, in the marks' `--accent-ink`, and
its hover note names the mode and the way out (`hubFilterOnNote`).
Tests execute the complete click/click/dblclick sequence, not a lone
synthetic dblclick. Chromium also verifies repeat-to-clear, stopped-card
menu exclusion and the coarse-pointer long-press filter path.

Owner, 08:41: "还有我觉得交互可以优化，比如应该打断方块可以不一直显示，可以鼠标移到卡片上后，可以显示打断按钮，还有 show terminal 的快捷按钮也要显示"

**Stop stands on the dot, red, only while the pointer is on the card (board
#205, owner 2026-09-20: "终止按钮应该是红色的吧，更符合语义，而且默认不显示，只有鼠标移到上边，
把状态的小圆点变为终止按钮。手机端就不要了，节省空间，让用户用选项卡终止就好").** A busy
card at rest shows its state dot. Hovering or focusing it (fine pointers)
puts the `danger` icon command — the same shared `CommandButton`, 28px
`compact-tools` slot — exactly on the dot (`overDot` reads the dot's offsets
in the card's space; the dot hides underneath), so the card never changes
width and the row never shifts; a pending interrupt keeps its Stop so the
keyboard path has feedback (#173). Touch renders no Stop at all: the
long-press menu's Interrupt is the touch path. Measured at 1440: hover →
Stop centre (320, 841) = dot centre, card 71px wide before, during and after.
History: #173 revealed a resident amber Stop on hover; #180/#195 made it
resident while busy on both pointers, quiet `--text2` ink, with a press-hold
of the row's layout (`renderedStops`/`pressStops`) so the slot could not
shift under a finger — gone whole with the slot. Watch stays in the menu.

**The dot reserves the Stop's room, and the Stop wears no wash (board #211,
owner 2026-09-20: "agent 卡片状态小点右侧好像没有留边距，包括我鼠标悬浮的时候，停止按钮都超出
agent 卡片框了。而且停止按钮就不用加背景了，就红色方块我直接点就行").** Measured before:
the 28px slot centred on the dot reached 14px past the dot's centre while the
card had 3px (half dot) + 4px (`--roster-card-inset`) there — the hovered
Stop stood 7px outside the frame. Now a live card's `.agent-select` ends in
`--roster-dot-reserve: 12px` (= 28/2 − 6/2 + the 1px inset border): the slot,
which is also the focus ring's outer edge, ends at the border's inner edge.
The reserve is constant, not hover-only, so revealing the Stop still never
reflows the row; a stopped card has no dot and keeps its 4px. The Stop passes
`bare` to `CommandButton`: no rest, hover or press paint — the card under it
already carries the hover, and the red glyph is the whole control. Measured
at 1440 and 720 (compact), and in the expanded grid: card width identical
before/during/after hover (77.58px strip), slot right edge 379 vs card
right 379.58, paint right edge 3.6px inside the border, `::before`
background `rgba(0,0,0,0)` at rest and with the pointer on the button, ink
`--danger-ink`, Stop gone on pointer leave.

The state dot lives INSIDE the name's line with `vertical-align: middle` —
by definition the dot's midpoint on the baseline plus half the x-height, so it
is centred on the lowercase letters whatever the font's ascent/descent — 5px
after the last glyph. As a flex sibling it was centred on the LINE box (~1px
off, font-dependent) and 1–2px from the name (owner, same message: "状态小点稍微
有点挨得近了，而且上下不居中"; measured: dot centre 714 vs x-height centre 715,
gap 1.3–2px; after: 765.1 vs 765, gap 4.2–5px). Watch and the menu
share one parent adapter that selects the Terminal view before using the
existing pane resolver; a compact terminal
request uses the existing full-page Terminal callback. A missing requested
pane clears the stale terminal target rather than watching the previous agent.
Neither action changes the recipient. The Watch slot stays fixed; an idle
selection reclaims the
vacant Stop slot, keeping target regions separate. Chromium 152 verifies
18 desktop/390px, light/dark action states, stable reveal boxes, keyboard
reach/pending feedback and coarse fallback. Mounted tests exercise phone
and compact desktop routing including a vanished pane; the wide-browser
Files-to-Watch check stubs only the two renderer boundaries, proving routing
and identity rather than either renderer's internals.

### One roster above the input, one Stop operation (board #168, 2026-09-11)

Owner, 03:32: "我看到这个设计挺好看的，因为我们有多个 agent，可以在上边去展示哪些agent 在工作，并且我可以对某一个 agent 单独点停止。可以把原来我们的 agent 擦片就放到发送框上边的位置，然后我们消息输入框里，就不用 to 谁了"

The single `Roster` sits between Feed and Composer. Its native selection
button chooses `@name`; selecting it again chooses no implicit recipient.
An explicit everyone card chooses `@all`. The placeholder names that
destination, and the selected card's existing hover card explains delivery.
Body mentions still deliver through the existing parser; `chipExtras` uses
`mentionTokens` to mark reached cards with one `@` glyph, never a second
parser, dashed ring or selection change. The drawer's window selector has
a different purpose and stays. The owner-selected ordering and disclosure
below supersede the prototype's team-group adjacency.

**Final density and ordering, owner 07:09:** "用单行的形式吧，而且不要进行中这种文字描述了，最好有一个展开的小按钮，展开一个多行的 list ，但是限制高度，我可以一下子看到很多，而且 agent 卡片排序，一般最后活跃的放到最前边"

Cards have one line: avatar, name, the existing status dot, optional mention/
unread marks and a separate Stop. State words remain in hover/ARIA, not the
visible row. `sortAgentsForRoster` in `hub.ts` puts the existing busy membership
first, then sorts each busy/nonbusy partition by `since` descending and window
index ascending. For hooked agents this is turn-level recency: `since` is the
prompt start while running, ask time while waiting, and end time while
idle/failed, not the latest tool call. The server's existing no-hook fallback
is unchanged; the client adds no pane reading, clock, telemetry field or
history scan.
The 2026-09-11 global-order decision replaced the earlier team frame so every
agent could move independently. The owner clarified on 2026-09-23 that a
launched team should read as one Chrome tab group. `sortAgentsForRoster`
still owns the busy/recency rank; `rosterGroups` gathers members by root team
path after that sort, placing the whole group where its highest-ranked member
would have been and preserving the sorted order inside it. Solo agents stay
individual. Nested team paths (e.g. `dev/review`) share the `dev` group and
retain the full path in hover/ARIA; a second nested frame would fight the
small tab bar and the one-enclosure rule for All. A team with only one live
member has a stable team key but looks exactly like a solo tab. The group
adds no row height or status colour. The owner's Chrome tab-group
reference (2026-09-23, 558x88) supersedes the first 1px upper marker:
the team name is a native choice sized within the existing row — a
`--control-surface` pill until 2026-09-24, when the owner found the block
"有时候太大" and asked for the bare name: it now speaks through ink alone
(`--text2`, `--text` on hover and when the team is the recipient); a
`--text2` baseline sits in the group wrapper's
bottom pixel, behind the member cards. The selected member already has
`z-index: 1` and its bubble fill covers the floor-line pixel: it covers the
baseline beneath that tab. Its existing open-bottom outline takes `--text2`
only inside a group, rising from the group's baseline without sealing the
tab off from the composer. Solo tabs keep the normal faint bubble edge.
This is not a return to #236's deleted tray-wide rule: only the team itself
draws a baseline. The screenshot uses green; this implementation keeps a
neutral line because membership is not a status or selection colour.
The owner next asked for bottom LEFT and RIGHT rounding too (2026-09-23,
09:26). The first attempt rounded INWARD using `--ui-radius-row`; at
10:39 the owner corrected the direction to Chrome's small outward tangent.
The collapsed strip now widens ONLY its between-tab flex gaps from
`--roster-gap` (2px) to `--ui-gap` (4px). A selected named tab's two tangent
feet are 4px arcs confined to those real gaps, with the lower stroke of
the old vertical border removed only where the arc begins. The selected
team group has the same feet on its outer edges; All at the viewport's
left edge retains its original inner corners. The expanded list keeps
its old 2px gaps and no feet. The fill under each arc is the same
`--bubble-in` as the selected tab and composer, so `border-bottom: 0`
still joins the band. `--roster-gap` stays 2px: its eleven other readers,
including the group baseline and the instantly opaque join, must not
move with visual tab spacing. The All icon gets a named 20px roster metric
instead of avatar size plus gap. Chromium 152 at 390px with three team
members and two solos: the destinations width is 512.81px -> 524.81px
(+12px), scroll content 563px -> 575px, row and native targets stay
44px. Selected member's left/right feet ended exactly at the adjacent
pill/member hit-box edges with zero overlap. The owner's width tradeoff
is explicit: each of the six widened gaps costs 2px.
The owner's 14:29 review of that round found three faults, one root: each
lit enclosure (tab, team, All) drew its own silhouette. The 4px arc at a
1px stroke read as a staircase, and it sat in the gap one column OUTSIDE
the tab's side stroke, so the stroke went straight to the floor and the
arc started 1px beside it — on a team this read as "一个竖线和一个圆角";
All kept rounded lower corners ("成了一个圆角矩形"). Now ONE `.tab-foot`
pair serves all three: `--roster-foot-radius` (8px), its inner column ON
the side stroke's column (`calc(1px - radius)`), its fill covering the
stroke's stub below the arc, `z-index: 1` above a team enclosure's own
stroke. All's paint moved to `.tabs.all-lit::before` with the same open
bottom. The feet reach into the neighbour's empty bottom corner rather
than a widened gap, so the between-tab gaps are back to `--roster-gap` and
the +12px is gone; the scrollport's start inset is the foot radius so the
All enclosure's left foot is not clipped. The band's top edge came back as
the strip's floor line — a `--bubble-line` background pixel across the
full width, BELOW every tab ("圆弧连接的整个 Agent 框上面的输入区，应该有一
条横着的淡淡的白线延伸"). Unlike the deleted round-3 hairline, the lit
enclosure breaks it with its fill and its feet turn into it, so it never
crosses under a tab. Chromium, dark and light, 1300px at 2x: solo, team
member, team and All each show one continuous stroke from side to floor.
The owner's 14:50 look ("竖线…对齐得不是很严谨"; "横线，粗细好像也不一样")
was right at a FRACTIONAL device scale, which 2x hides. The tab's straight
side stroke is pixel-snapped and the arc is not; at 1.25x and 1.5x the
snapped stroke landed up to one device pixel inside a foot that ended
exactly on it, and showed as a stub beside the arc down to the floor. The
foot box now reaches one pixel into the enclosure and fills it, and its
ring box is exactly the radius (`box-sizing: border-box` — without it the
1px border pushed the arc a pixel outward). The floor line was a
translucent `--bubble-line` over the dark frame while every enclosure
stroke lies over band fill: measured luminance 46 against 65 at the
junction, which reads as a thinner line. The floor line now lies on one
pixel of `--bubble-in` too. Probe columns at 1x, 1.25x, 1.5x and 2x: no
stub under the arc, floor line 65–67 against the tab edge's 65.
The owner's own screenshots (15:07, macOS desktop, a 2x display at about
1.4 UI zoom) still showed both arcs landing a pixel ABOVE the floor line,
the line running on under each foot, and a bright tick of side stroke
below the line at each lit edge. WebKit cannot run on this host, so the
cause was read off the pixels: the tick sat on the floor line's rows, so
the card's bottom was a pixel above the strip's — the card was CENTRED at
its 34px minimum in a strip that something had made taller. Now the tab
chain (`.tabs`, the group, the card) stretches to the strip's height in the
collapsed row, so a tab reaches the floor however tall the strip is; the
paint box ends AT the floor instead of 1px into the band, so its side
strokes cannot tick below the line; and the fill's overlap of the floor
line moved to a join layer of its own (`::after` on a tab and on All, the
group baseline on a lit team) — without it a fractional scale let part of
a row of floor line or frame through under the tab (Chromium: lum 37 at
1.5x, 27 at 1.25x, band 31; 31 with it). The strip's scrollport clips at
the floor, so no enclosure paints into the band. The filter mark is the
funnel the menu row wears, not a magnifier (owner: "沙漏过滤的样式"), and it
sits beside the marks column rather than in it — three stacked marks would
have exceeded the strip and grown it.

**The enclosure is ONE marker that travels** (owner, 2026-09-23 16:58: "点击
不同 Agent 的标签进行切换时，会看到好像先标了一个框，然后又闪过去了…切换的动
画不是很丝滑"; motion principle 14). Until then each card lit in place: its
fill and edge crossfaded on `--t-move` while its feet, its opaque floor and
the join popped in the first frame — a frame appearing, then the fill
catching up, which is the flash. Now the lit enclosure — fill, edge, both
feet and the join into the band — is one `.slide-pill.tab` inside `.tabs`,
placed by the shared `slideIndicator` (`ui/indicator.ts`, the same
mechanism as the rail and every segmented control) and gliding by
transform and width on `--t-move` from the old destination to the new one.
Its target is the lit card (`.acard.sel[data-agent]`), the lit team group
(`.roster-cluster.team-lit`) or, under All and while All previews, the
group's own extent (an inert `.tabs-extent` box), so a card, a team and All
are the same marker at a different width; a lit member of a group wears the
raised `--text2` contour through `.raised`, and only that colour crossfades.
The rule is `rosterMarker` (`hub.ts`), and it reads the same `namedGroup`
the markup does: a lit team down to one live member is drawn as that
member's plain card, so the marker goes to the card. Aiming it at the
team enclosure when no enclosure was drawn left the selection with no
highlight at all, because a lit card paints nothing of its own here
(#241, validator, 2026-09-27).
In the strip a lit card, team or All paints nothing of its own any more (the
hover wash stays on unlit cards, as in Chrome); the wrapped list keeps its
closed boxes per element, and the marker is unmounted there. The marker is
the LAST child of `.tabs` (the All tab stays its first) and sits under the
cards and over the group baseline: both are `z-index: -1` inside `.tabs`,
now a stacking context, and the marker comes later in the DOM, so the
baseline shows exactly where the marker is not. The measure is layout (offsets),
so the marker is not fooled by the press scale or the root zoom; its box is
integer offsets, up to half a pixel wider than the card, inside the gap.
Frames at a 2.5s tempo: card → card, card → team and team → All each show
one enclosure in flight with both feet, nothing popping.
**The silhouette is one path** (owner, 2026-09-27: "这个拐角还是不够连续 感觉
线错位了…这个拐角渲染的效果感觉不是很自然…用最标准的方式"). The marker's
outline had been assembled from four rasterisations — a bordered box for the
sides and top, a radial-gradient fill and a bordered ring per foot, and a
join layer — and they had to meet: the side border snaps to device pixels,
the ring's arc and the gradient's hard stop do not. A static probe of that
construction measured the floor line's ink dropping to 60% of the line
under the foot at 1x (a visible break) and to 50% at 1.5x. Now the
silhouette is Chrome's own construction: ONE SVG path, filled once with
`--bubble-in` and stroked once with `--card-line` (`.tab-shape`, drawn by
`hub/tab-shape.ts`). The stroke runs on half-pixel centres and meets the
floor row tangentially; the fill is the stroke offset half a pixel outward
(radius r+½ on the top corners, f−½ on the feet) and closed one pixel into
the band, so the translucent stroke lies on fill along its whole length,
as the floor line does. The radii remain the tokens (`--ui-radius-row`,
`--roster-foot-radius`), read from the element. A ResizeObserver redraws
the path from the box's layout size, which it reports after layout and
before paint on every frame of the width glide, so the outline never lags
the marker. The same probe, same colours: the floor line's ink is constant
across the join at 1x, 1.25x, 1.5x and 2x; the real Roster at 1.5x and 2x
shows one continuous line from floor to foot to side. The strip's
skeleton (three shimmering cards) shows only while there is nothing to
show — with the cards already rendered it sat in front of them on a room
switch (owner, 17:38: "Agent 卡片都已经渲染出来了，前面还有 3 个空的过渡动画"). Same day, the band
under the strip got equal air above and below the field (6px, was 10px
below; compact 3px, was 8px) and square lower corners — the band's sides
meet the sidebar and the drawer, and the rounded corner left a notch
against them ("左下角和右下角…两边的侧边栏应该都是直角…会有一个小缺口").
Over the phone's tab bar the band has no bottom border (board #288, owner
2026-09-30: "输入框和下边的菜单中间会有一个小小的缝隙，在其他页面没有"): at
390px the band's 1px `--bubble-line` edge sat directly on the bar's 1px
`--border` top line, two lines of different shade that read as a seam, while
every other page meets the bar with its one line. The rule applies exactly
while the bar SHOWS: `html:not(.keyboard-open) main.touch-layout:not(.immersive)`
(App.svelte draws the bar under `touch-layout` and hides it while the soft
keyboard is up and in Files' reading mode). Under a hidden bar (typing on
the phone, a desktop window) the band keeps its own bottom edge (validator
06:19).
The owner's 09:38 report of a WHITE LINE while switching tabs exposed two
transient join faults. Chromium 152 at 390px measured the incoming bottom
inset at 6px immediately after selection, 3.14px after 64ms and -1px only
after 230ms; the outgoing tab retracted the other way while its bottom
border returned immediately. The 1px group baseline showed through for
the 200ms animation. The selected tab's joining geometry (inset and
corner radius) now switches immediately; only background and border colour
crossfade on `--t-move`. Colour alone would still fade the new tab's fill
from transparent and leak the group baseline. The collapsed, non-All
selected tab therefore owns an immediately opaque `--bubble-in` floor of
`--roster-gap` pixels (2px) INSIDE its own paint. It reaches the band in the
first frame while the rest of the fill fades; the group line neither
becomes a tray-wide rule nor needs a second covering layer. The frame
probe at 390px light: at 40ms the body was 7% opaque but the floor was
fully opaque; video pixel x187,y538 went from grey (97/96/99) straight
to bubble (239/238/243) with no intermediate line.
At 390px long names could bury the strip, so compact caps the team's
visible text width inside its 44px native button; its full name is in
ARIA/hover and each member's touch-opened menu. Expanded mode is a list:
the pill stays and a selected team closes its group border rather than
pretending to join the band. Under All selection/preview both group line
and contour yield to one destinations enclosure. Member cards keep
independent native selection/Stop targets. Stopped
identities remain outside `.tabs`. The wrapper scrolls as one item and
wraps members when expanded. A new member appears with `appear-pop`;
group/member reorders use the one `animate:flip` tempo; removal and a
one-to-two-member group chrome change cut.

### A mention nobody received is SAID (board #347, 2026-10-15)

Owner: "如果某一个 agent 发送了一个消息，可能 at 了其他 agent，当这个 agent 不在会话，或者停止什么的时候要返回一个 warning，提示 agent 不在线". A delivery to nobody used to be silent. `deliver_mentions` walks the live panes and types into the ones a mention matched; every other name — a stopped teammate, a typo, an agent of a different project — was dropped on the floor. The message was stored in the room, so the sender could not tell that from a delivery that landed, and waited for an answer that could not come.

Each unreached name leaves one room line, `[tmm] offline <name> — <sender>'s message was not typed in (stopped|unknown); nothing is queued for it`, in the lifecycle grammar `sysParts` already reads, and the verb joins the amber family (`sysVerbColor`: somebody has to notice; nothing is broken, somebody is simply not there). `tmm send` prints the same facts on stderr, in its own wording, and still exits 0: the message IS in the room, and being told is not a failure. (The room row, the stderr note and the line typed into the sender's pane say the same thing three ways; none is a string to match on — `--output json` carries the structured `{name, why}` rows.)

**The room line alone does not reach an AGENT sender** (review P1-A, 2026-10-15): the team context drops every `[tmm]` row (`context_noise`) and a Team agent's delta excludes its own messages anyway (`message.from != target`), so the first cut of this promised a warning that nobody would have read. The sender's own pane therefore gets ONE line typed into it through `deliver_chat_line` — the same server-decided delivery the board's notices use, so a busy queue-mode sender gets it at its turn's end like everything else — for all the names at once, because a pane is a conversation and a burst of near-identical rows in it is noise. A human or a UI sender has no pane and `deliver_chat_line` is quiet about that: the feed is where they are looking. A sender pane that REFUSES the notice (copy mode) gets the ordinary `undelivered` warn from the delivery path and nothing is retried — there is no promise that every managed sender sees it.

**The room line is posted under the sender's own name with no recipients, deliberately NOT addressed to the sender** (the orchestrator's first ruling asked for the addressed form; measured against the code, 2026-10-15): `team_context` takes the newest row whose `to` holds the target as that target's delivery cursor, so a row addressed to the sender becomes the point the sender's next delta starts AFTER — the warning would be hidden from the one reader it is for — and the same delta drops rows whose `from` is the target. Reaching a Team agent through its context would need a cursor rule that skips system rows, which is #279's machinery and its own issue.

**The notice asks nothing of the reply edge** (review P1-B): it is typed in the stamped RESULT shape `[tmm chat <stamp>] tmm: [reply] offline — …`, the one `address::requesters` already reads as "asks nothing". A bare `[tmm] offline …` is an unstamped prompt, and `requesters` takes every unstamped typed prompt for a person at the keyboard (#289): the agent's reply to its own warning would have been recorded as an answer to `human`, and a notice that joined an open turn would have added a requester that never asked. Pinned on the real output of `offline_notice`, alone and joined to a real request (`the_senders_notice_asks_nothing_of_the_reply_edge`), including that the bare look-alike WOULD be a human request.

**Offline means "no live managed agent matched the name", never "the line was not accepted"** (review P1-A): a pane in copy mode refuses the line (#250), and that agent is found and alive — so it is neither `stopped` nor reported a second time, because it already has its own `undelivered` warn. Typed, held for a busy queue-mode agent (#257) and refused are `deliver`'s three outcomes; none of them makes a found agent offline. Pinned on real panes (`a_live_pane_that_refuses_is_not_offline_but_a_stopped_slot_is`).

**A session we cannot list is told apart by tmux's own words** (review P1-B, then P1-A): when `list_panes` fails, every mention is unreachable and the sender is still told. But "tmux says there is no such session" (`can't find session`, `no server running`, `error connecting … No such file or directory` — measured on tmux 3.6a) and "tmux could not be asked" (`error connecting … Permission denied`, tmux not runnable) are different facts, and only the first may call a declared agent `stopped`. The second reports every name as `unchecked`, said as "tmux could not be asked", because a general tmux or I/O fault is not evidence that any process stopped. A future wording that the classifier misses lands on the safe side: `unchecked`, never a confident `stopped`.

Two words for what we KNOW, because a sender can act on two — and a third, `unchecked`, for what we do not (tmux could not be asked, below): `stopped` when this project HAS a managed home for that name (`is_managed_in`) and nothing is running it, `unknown` when it has none — a typo and another project's agent are both honestly unknown from here. Three names are never missing recipients: `@all` addresses whoever is there, `@human` reads the room instead of a pane, and the sender's own name is deliberately never typed back. One line per name, in mention order, so `@dev @dev` warns once.

NO retry and NO queue (the classification is `projects::delivery::offline_mentions`, beside the one typing path, with `offline_line` as its wording): a message to nobody is not stored for later. What exists is the room — the message is there, and `tmm log` or the feed is where a late-starting agent reads it. Holding it would mean inventing a second queue beside the one the deliveries table already is (#249), and delivering it on start would type a line whose moment has passed.

**After a reboot restore, a mention before the agent's window exists is offline (board #422 round 3).** The restore makes each agent window under a placeholder and gives it the agent's name only at its launch; until then a mention of that agent is said offline like any missing window. This is a v1 limit: the restore barrier holds lines for windows that exist (agent-status.md), it does not queue lines for windows not yet made.

### One team selection, exact member delivery (#239, 2026-09-23)

Owner: "如果是一个 team 的话，我点击 team 的名称，可以一次性选中该
team 的这几个 Agent". The label is a real button, not an `@all` disguise:
`team:<root>` is a frontend-only recipient value (the colon cannot occur
in an agent window name). The single `targetMembers` resolver reads the
managed roster's recorded `team` path; `dev` includes `dev/review`, never
a solo window or another team. It drives the pressed cards, composer
destination, message addresses and busy/interrupt membership. Clicking an
individual card narrows to one; clicking All broadens to everyone. A team
group is the ONE selected enclosure, so internal card borders turn off.
The terminal partition follows an agent only, never the team sentinel.

A chat send takes one snapshot of current member names, prefixes each
with the server's existing `@name` token and posts ONE room message;
explicit body mentions remain additive and `@all` is never synthesized.
If the team empties in the gap before the next roster poll, implicit
delivery keeps the draft and clears the stale team target; an explicit
valid `@name` in the text still wins and goes through unchanged.
A stored team target is judged only by an ANSWERED roster: `loadAgents`
forgets it once the fresh roster has no members. Entering a cold room
knows no roster yet, and clearing it there wiped the team on every
refresh (#241, validator, 2026-09-27).
There is no new server route. A leading CLI `/command` under team
selection is typed verbatim through one existing `hub_command` per current
member, like All's existing broadcast route; a leading explicit `@name`
still wins. Partial command success leaves the cleared draft alone so a
retry cannot duplicate commands already typed; if every call fails, the
draft is restored. Both cases now use the shared `OperationFeedback`
anchored to the composer's field: a partial failure names only the members
who did NOT receive `/command`, and an all-failed error names the command.
No raw transport exception reaches the screen. Errors persist until
dismissed, the next command, recipient change or room change; the local
feedback lifetime invalidates stale async outcomes. A remembered team
selection stays while at least one
member survives; when the last departs the recipient becomes an explicit
room note, not a silently selected agent elsewhere. The group label
stays a native 28px pointer / 44px coarse target in collapsed and expanded
lists. The visible compact name may elide, but its full accessible name
and the member's touch menu retain the identity.

One shared icon-only CommandButton expands the same keyed list in normal
flow. The default is one horizontal row; expansion uses 1/2/4 columns and
internal scrolling, capped at `min(240px, 32dvh / --ui-zoom)`. Long names wrap
in expanded cells instead of clipping. Both selection and Stop retain native
28px pointer / 44px coarse targets; the Stop track remains reserved when idle.
The disclosure chevron uses the existing `.flip` atom through controlled
`expanded`, never a second glyph or animation. `hubPrefs.rosterExpanded` stores
the mode per project and follows project rename like the drawer preference.
Hub captures project and next mode before its existing `withReadingAnchor`
transaction; this is not a popup or new Back/history layer.

While a card is pointed at, pressed or focused, hold the display order but
read current agent objects for state and actions. Remove departed names and
append new members; adopt the latest turn order on pointerleave/blur/release,
not a timer. An idle expanded view reorders live: freezing until collapse
would hide new activity (lead clarification, 08:04). Keyed `flip` uses
`moveMs()` for that reorder, not a new timing curve. A new Stop must not move
under an active gesture. Pointer-up/lost capture releases the press lock even
when a disabled target emits no click.
Relevant DOM updates recheck actual focus because removing a Stop or agent
does not guarantee a `focusout` event.

Each busy card exposes a sibling Stop button, not a nested selection button.
`busyTargetsFor` in `hub-composer.ts` is the sole membership decision:
running/working/waiting/blocked managed agents only; everyone includes only
busy members, no selection includes none. Both that button and empty-composer
double Ctrl+C call the same Hub dispatcher. The dispatcher captures room and
names before awaiting, prevents overlapping requests for a member, and cleans
up only its own jobs. A peer Stop never changes recipient, opens/retargets a
drawer or forces the feed to its tail. Existing server push/poll reads the
reset-first state and `[tmm] interrupted <name>` line; no optimistic status
store is added. Process kill/remove remain separate consequential menu verbs.

The keyboard can do no more than the visible Stop: two non-repeated Ctrl+C
presses within three seconds, only with an empty composer and no text
selection. Text, room or recipient changes and Escape reset that sequence;
native copy and IME composition remain untouched. It has no send-button
arming state, timer or caption. Send only sends and is disabled while empty,
uploading or blocked by a failed attachment.

The delayed 260ms card menu, double-click filter shortcut, recipient popup
and two-beat send-button mechanism are removed whole. Secondary agent verbs
use `ContextMenu` with `longpress`; stopped slots open that menu, never select
an undeliverable destination. Only the command palette remains a Composer
Back layer. The textarea and attach/send row are normal flow, so the old
recipient indent, last-line mirror and corner-collision padding are gone.
Actual shell-height changes still notify Hub through the existing reading
boundary; no animated height, new scroll mechanism or lifecycle remount.

The pre-#168 descriptions below of the chip, mirror, recipient menu and
two-beat button are historical evidence, not alternate supported controls.
Delivery parsing, attachment gates and readline rules are unchanged.

Verification on Node 22.23.2 / Svelte 5.55.5 / Vite 6.4.2: pure target
vectors plus the mounted real Hub pin selection, body mentions, busy-only
Stop, keyboard parity, duplicate requests and room identity across awaits.
Negative controls remove the managed gate (reaches a shell) and make Stop
select its target (changes Alice to Bob); both fail their tests. Seven retained
Hub transport/staging/reading functions are AST-identical to the #171 base.
Chromium 152 checks desktop and 390px light/dark, explicit coarse media,
long names, nested teams, menu/Stop reach, reload, reduced motion and a
reduced-height multiline input. Settled history typing and peer Stop preserve
the reference row within 1px. (Those tests waited for the 300ms focus-tail
callback, which board #303 removed.) Synthetic touch and key checks
do not replace native Android keyboard/IME acceptance.

### The room has a default recipient

**Explicit broadcast restoration** (board #171, 2026-09-11): a stored
`ALL_TARGET` is a destination mode, not an agent name to look up. `pickLead`
preserves it before inspecting the roster, exactly like the stored empty
string. This deliberately keeps broadcast selected through an empty/direct-only
roster; it neither delivers nor interrupts anything. With null/absent preference,
the existing managed-lead rule still applies, and an empty roster yields `''`.
The bug was in this classification, not localStorage: a stored `"all"` failed
the agent-name lookup and silently became the first lead on reload or revisit.
The single `ALL_TARGET` constant comes from `hub-composer.ts`; no new sentinel
or preference migration. Unit vectors cover zero/one/many/direct-only rosters;
a mounted real Hub covers fresh-client restore, cached-room return and polling
with post/command/interrupt RPCs forbidden. The chip's former "three states"
description below omits broadcast; this dated rule corrects that omission.

`pickLead()` (pure, client) = remembered choice while present → the only managed agent → lowest window (the `can_hire` seat was retired 2026-09-26); choosing a recipient IS choosing the project lead, so it persists per session — and the ROOM is a choice too: `hubPrefs.lead` has three states (a name, `""` = the user chose "no recipient, record only", `null` = nobody chose), `pickLead` keeps an explicit `""`, and only `null` seats a lead; before, `""` was stored as an absent key and the next 5 s roster poll re-seated a lead the user had just dismissed (review C, 2026-09-03; `hub-prefs.test.ts` + `pickLead` tests pin it) — and `addressed()` ALWAYS prefixes the chip's `@name` (owner, 2026-08-26: "前边的永远保留，后边的at如果存在某人的话也会发送过去" — an `@` in the body used to stand the chip down, so an email address or quoted @all silently defeated the chosen recipient); body @mentions deliver TOO because `deliver_mentions` scans the whole body, and only a body already leading with the same recipient skips the prefix (empty recipient = the whole room). **The chip SAYS so, live** (review, 2026-09-03: it read `to: alice` while `@bob` in the body was delivered as well, with no hint): `chipExtras(text, recipient, managedNames)` (pure + tested, on the same `mentionTokens` tokenizer as `mentionsAgent` and the feed's room-note verdict — never a second parser) appends `+@bob` for every managed agent the body addresses beyond the recipient, in roster order; an `@all` in the body collapses to `+@all` rather than listing the roster, `@all` as the recipient appends nothing (already everyone), and a name that resolves to nobody on the roster — an email address, a removed agent, a direct window — is not shown because it is not delivered. The extras wear the accent even on the grey room-note chip, because that part IS a delivery, and the chip's tooltip switches to name them. An empty room shows a preset start (one agent, or several as a team) rather than a composer with nobody to talk to — but "empty" is a VERDICT, not a default: switching projects parks the leaving room in an in-memory per-session cache (`roomCache`: feed, activity, roster, cursors) and restores it instantly on return, and a room without a cache entry renders NOTHING until its first `hub_log` answers (`roomReady`); judging emptiness from the cleared arrays made every switch flash the "add an agent" panel in front of rooms full of history (owner, 2026-08-25: "先看到添加 agent 一个 agent list那个页面闪了一下，然后再出来消息"). The pollers merge on top of the restored state (cached `lastTs` makes the refresh incremental), a cached roster seats the recipient immediately via the same `pickLead`, and entering a room always lands at its tail. The verdict rule swept the other pages too (owner, 2026-08-25: "不同页面切换会不会有类似的这种问题"): the Terminal sidebar says "No sessions" only after its first refresh answered (`listReady`) and renders the untracked group only after Projects reported `onTracked` once (`trackedReady` — before that every tracked session flashed as untracked and migrated; `Projects.load` now reports on its failure path too, so the gate cannot stay shut), and the Agents page keeps last-known defs/skills/MCP on a failed reload instead of wiping them. Files (`!entries.length && !loading`) and Team (`loading` gate) were already correct. DirPicker navigates the same way (owner, 2026-08-28: "每次点击一个路径…先清空再重新刷新…要交互更流畅"): a tap KEEPS the current list and swaps it atomically when `fs_list` answers (`seq` makes the newest tap win; scrollTop resets on the swap because a new directory starts at its top); the `…` placeholder shows only before the FIRST answer, a failed listing keeps the old rows with the error line above, and the busy cue is a 150ms-delayed opacity dim so a fast local listing never blinks.

### The reading filter locks the target (board #482, 2026-10-30)

The owner kept sending to the wrong agent while reading one ("如果我选了show
only后，要选中这个agent不能选其他agent不然经常发错消息"). The reading filter
(`filterAgent`) and the target (`recipient`) were two states under one paint.
The strip dimmed every other card, @all and the team names, and the person read
that as "I am talking to X". But every dimmed control still worked. The phone's
way in, the card menu's "Only its messages", never touched the target, and a
filtered agent that stopped let the next roster answer seat another lead.

An answer to an ask from the dock is not a send and is not locked (board #259): it goes to its asker by
the ask's own id (`hub_ask_answer`), never through the composer's payload, and the dock names the asker
at all times (asks.md § The dock).

While the filter shows one agent, that agent is the only target. The lock is
on target changes WITHOUT a filter change: showing another agent (its
double-click, its menu's "Only its messages") is an explicit filter change and
retargets with it (#483). The #482 ruling said "refuses every other target"
and never named that one retargeting act, so the first cut refused it too,
pinned it as intended, and both checks passed against the ruling.


- `canAddress(target, shown)` (`hub-composer.ts`) is the one predicate.
  `setRecipient`, the one target writer, asks it first. So a card, a menu's
  Message / Message everyone / Message team / Record only, @all, a team name,
  and the spawn and restart auto-picks are all refused by the same line. A
  Reply is not an auto-pick: it is an explicit switch, below (#490).
  No path needs its own gate.
- The controls derive their state from the same predicate, which makes the
  dimming true. The team names and the @all command are
  `aria-disabled`, never natively `disabled`: each stays focusable, so its menu
  keeps a keyboard and context entry on every engine (review P2-C; the first
  cut disabled @all natively and relied on Chromium passing contextmenu to its
  wrapper). A click or keyboard activation reaches `setRecipient` and is
  refused there. A double-click on a refused card, like its menu's "Only its
  messages", is the explicit act of showing that agent instead: the filter
  moves first and then selects it through the writer, which compares against
  the NEW shown agent (#483, owner 2026-10-30: "双击选中了一个 Agent 只看它的时候
  我再双击旁边的 Agent 好像没办法切换过去"; #482 had refused it too, and pinned
  that as intended). A single click or tap on ANOTHER card is an explicit act
  too since #101 (owner 2026-11-09 18:06: "双击选中agent的时候 点击tab旁边的
  agent应该取消选中 状态"; option A, the leader's recommendation): Roster
  leaves the view FIRST through Hub's one filter writer (`onleaveview` ->
  `setFilter('')`), then the card's own meaning runs, a live card selected
  through `setRecipient`, a stopped one's menu opened with no retarget; so the
  cards' select is no longer `aria-disabled`, and the view and the target move
  together, never apart (the #482 point). The shown card's own press keeps
  its meaning (its menu, #196), and a double-click/double-tap on another card
  still ends showing it (#483/#484): its first press leaves the view, the
  double shows it. Only a target change that comes with no filter change is
  refused (@all, a team, the menus' Message items, Reply's own rule, the
  spawn and restart auto-picks). The refused
  menu items are disabled. `CommandButton` gained `ariaDisabled` for this.
- Only target choice is locked. Watch, configure, restart, stop and switching
  the view ("Only its messages" on another card) stay. Leaving the filter is
  its own act (the card's "Show everything", its double-click, the search
  token's x, Back), and the target stays X afterwards.
- Showing a live agent selects it, through the same writer. "Only mine" is not
  an agent and locks nothing.
- The send checks the payload as it will be sent, at the one entry, before
  anything is cleared or sent: a message's address tokens (`mentionTokens`)
  after its attachments are expanded (`attachmentBody`; an uploaded file's
  name can carry one), and a slash command's own target (`slashCommand`).
  Every token counts, not only names on this client's roster (the first cut
  used `chipExtras`, which drops names the roster has not shown yet, though
  the server may already deliver to them; review P1-A). If any is not X, the
  draft, the attachments and the reply all stay, and the composer says
  "Showing only X. To send to @Y, leave that view first." Nothing is stripped,
  and the filter is not cleared for the person. Typing `@Y` is explicit, but
  while reading only X it is the same slip.
- A stopped X receives nothing, and the lock's one target is then nobody
  (`canAddress(target, X, live=false)` admits only ''). Filtering an
  already-stopped X reaches the same state a running X reaches when it stops:
  the previous target is dropped, not kept (review P1-B: filtering a stopped
  bob left alice as the target, and bob's return was then refused as
  "stopped"). The roster seats no other lead while X is shown (the direct
  writes in `loadAgents` and the review-block auto-recipient ask too). The
  composer says that X is stopped and cannot receive, and nothing is
  sendable. When X runs again, the roster's answer selects X. Leaving the
  filter while X is stopped keeps the target as shown: nobody.

**A Reply addresses its sender** (board #490, owner 2026-11-01: "我点击给哪一条消息
回复的时候，agent 要给我自动切换过去，避免回复不对的情况"). Before, the sender was seated only
when no recipient was, and a lead nearly always is, so the line went to that lead
under a "Replying to X" chip. The sender is the message's `from`, judged against
the room's declared agents (running and stopped), never parsed from the body or
the quote. `replyToMessage` has three branches, all through the existing writers:

- **A running agent X.** X becomes the target over any seated one: another lead,
  @all, a team, Record only. With no agent shown, `setRecipient(X)`, and a Reply
  opens no filter. While another agent is shown, it is the explicit switch a
  double-click on X's card is (#483): `setFilter(X)` (never `toggleFilter`, so a
  Reply to the shown X keeps the view), then `setRecipient(X)`. The lock is not
  relaxed: a draft or attachment that still names the old agent is refused at
  the send, with the draft and the quote kept, as any other address beyond X.
- **A declared agent that is stopped.** It cannot receive a reply, so the Reply
  is refused at its entry, before the quote, the filter or the target is
  touched. The composer's inline error says "{name} is stopped and cannot
  receive a reply." No new quote is set, an earlier one stays, and the draft,
  the attachments, the filter and the target are unchanged. Nothing restarts,
  queues or goes to the old lead. (An agent that runs again replies normally.)
- **The human, or a window the room never declared.** The quote only; no filter
  or target change.

Dropping the quote (×, Escape) does not bring the previous target back. "Only
mine" is not an agent and locks nothing. `Hub.mount.test.ts` pins the actual posts:
another lead seated, @all seated, the human's own message, a switch under the
filter, a Reply to the shown agent, a refused stale address after the switch,
and the stopped sender (no quote, nothing posted, an earlier quote kept).

Considered and rejected (#482 design round): the filter FOLLOWING the target,
where a tap on another agent moves both and @all or a team ends the filter.
That has no disabled control, but a mis-tap on @all or a spawn's auto-pick
still sends to the wrong place while both states agree. It is a different
product from the one the owner asked for. #101 took back only the CARD's
single press (the owner's own words, above): a card is a person's explicit
choice of one agent, which @all, a team and the auto-picks are not.

`hub-composer.test.ts` pins the predicate and the send check.
`Hub.mount.test.ts` pins the actual posts and commands: the menu filter, a
card press that leaves the view (#101: click and tap x live and stopped,
the shown card's own press, the doubles), @all and its menu, a team, the menus, a restart's pick, the
body, unknown-name, attachment and slash addresses (draft, attachment and
reply kept), a stopped X both ways in, and leaving the filter. `Hub.source.test.ts` pins that
the lock sits in the writer and before the send clears anything.

### Three ways a message lands, and they are not shades of one thing

a name (the default lead) types into ONE agent's input; `@all` types into EVERY managed agent's input, so every agent starts a turn at once; no recipient records it in the room and interrupts NOBODY (agents see it at their next `tmm log`). A line is never typed back into the pane of the agent that sent it, except a fired wake and a post from a script that agent left running (board #285, tmm-cli.md § Self-wake). The third was once labelled "everyone", which was exactly backwards — it is the one that reaches nobody live.

### A kiro pane is never typed an `@` (board #436, 2026-10-20)

Owner, 10:27: "wake 的消息好像没有正确发送给 kiro". A `[wake] @engineer task fashion43 …` (nine newlines, 407 bytes) sat in engineer's composer as `› [tmm chat 2026-10-20 08:40] engineer: [wake]` plus the chip `m3-g2-engineering-appendix.md  114 lines`. That is a file attachment, not a paste: kiro-cli's `@` FILE PICKER fuzzy-matched `@engineer` to lingting's `docs/m3-g2-engineering-appendix.md`, and our Enter SELECTED it. The line was never submitted. Its receipt was reported `unconfirmed` only at 10:26, when the owner opened the feed: `sweep_deliveries` then ran only on a live feed read. Since board #437 it also runs on the capture tick and posts a room line (agent-status.md § An unconfirmed line is reported on a clock). The #355 stall nudge did not apply either, because it answers a turn that ENDED empty, and no turn had started.

The mechanism, read from kiro-cli 2.32.0's `tui.js` (`--agent-engine v3`):
- The triggers are hard-coded: `[{key:"/",type:"start"},{key:"@",type:"inline"}]`. An inline trigger is the `lastIndexOf("@")` in the text before the cursor, so ANY `@` anywhere in a typed line counts, a code sample's or an email's included.
- Enter goes to the picker while `activeTrigger.key === "@" && filePickerHasResults`.
- That flag is set by an async file search.
- No `chat.*` setting turns the picker off.

The screen guard that used to sit in `tmux::send_command` was measured against this. It read the screen once at the 200 ms beat, sent Escape if the picker's footer (`esc to cancel · ↵ to select`, unchanged since 2.18.1) was painted, and then sent Enter. Measured on the real CLI (private tmux 3.6a socket, a 62×48 pane like engineer's, the userPromptSubmit hook killing the CLI before it returns):

| trial | workspace | shape | submitted |
|---|---|---|---|
| no guard | 1 file | paste, 200 ms, Enter | 0/1, the owner's screen |
| the guard as shipped | 1 file | 200 ms + footer check | 7/7 |
| the guard as shipped | lingting's 559 file names | 200 ms + footer check | 3/4; the miss is the owner's screen |
| a longer beat | lingting-shaped | 500 ms / 1 s + footer check | 3/3, 3/3 |
| `@` typed as `＠` | lingting-shaped | 200 ms, no guard | 3/3 |

The footer first painted 170-205 ms after the typing in the one-file workspace and 239-316 ms in the lingting-shaped one. So the guard was a race between one screen read and a search whose time depends on the workspace and the load. A longer beat narrows the race without closing it, and it would delay every kiro line that contains `@`.

**The rule (orchestrator ruling).** A delivery never types `@` into a kiro pane. `delivery::type_text`, which every delivery, held flush and steered line passes through, types `address::unaddressed(text)` (every `@` as the full-width `＠`, the #290/#367 neutralizer) when the window's backend says `Backend::at_opens_picker`. That is a fact in the backend's own file (`kiro::AT_OPENS_FILE_PICKER`). The screen guard left `tmux::send_command`; deliveries no longer need it.
- **What stays `@`.** The room, the feed and the delivery rows keep `@`. Only the bytes typed into kiro's composer change.
- **Receipts.** The receipt's canonical form (`telemetry::canon`: one definition, `strip_ws` is `canon_with_origin`'s text) reads `＠` as `@`, so the echo of the typed line settles the row it came from. The same door also types the agent's context field after the stamp, and the same canon drops it (board #258, agent-status.md § A delivered line carries its agent's own context figure).
- **What the agent is told.** The agent reads `＠` for every `@`, so its prompt says so. `Backend::AT_TYPED_NOTE` is the last bullet of the collaboration flow, added by `spawn::build_prompt_as` for every backend with `at_opens_picker` (one place since board #36; before, `render_kiro` wrote a kiro-only copy): a `＠` stands for `@`; restore `@` when quoting code; write `@name` yourself when addressing. A running agent picks it up at its next restart, like any prompt change.
- **Commands keep the guard (validator P1).** A `/command` is typed verbatim (`hub_command`, the section above), so its `@` stays and can open the picker. Deleting the guard regressed exactly that path: on the validator's offline rig (kiro-cli 2.32.0, the lingting-shaped workspace), `/context add @mdc-datasets.md` submitted 1/5 without it and 5/5 on main with it, counted from kiro's own session history, while tmm answered `✓` every time. So `delivery::send_into`, the one door, keeps the one-read guard for a text that still carries `@` into a backend with `at_opens_picker`: before the Enter it reads the screen once (`Backend::picker_open`, kiro's footer `esc to cancel · ↵ to select`, both halves) and sends Escape when the picker is open, which closes it and leaves the line intact. A delivery never reaches it with an `@` (it was typed as `＠`), so only a verbatim command pays. Its limit is the race measured above: one read at the 200 ms beat against a picker that opens 170-316 ms after the typing. It is the imperfect, measured control for the one path that must type a raw `@`, not a replacement for `＠` on deliveries.

Pinned by `a_kiro_delivery_types_no_at_so_its_file_picker_never_takes_the_enter` (real tmux, the real wake path, ten deliveries). The fake CLI turns on bracketed paste, opens a "picker" 150 ms after any `@` it reads, and lets an Enter with the picker open attach a file instead of submitting. Every delivery submits with `＠`, its receipt settles on the typed echo, and the room keeps `@`. A `/command` with `@` reaches the CLI as `@` and SUBMITS: the fake paints kiro's footer when its picker opens and closes it on a bare Escape, which the door's guard sends. In-test control: `send_command` typing `@` directly into the same pane, without the guard, is picked. The footer matcher is pinned on 2.18.1 and 2.32.0 screens (`kiro::tests::the_picker_is_recognised_by_its_footer_only`). Also pinned by the `render_kiro` assertion in `kiro_home_is_isolated_and_wired_to_tmm`.

### omp, codex and kimi complete a trailing `@word` too: their panes get `＠` (board #36, 2026-11-05)

validator-2's omp pane showed builder's room line `…it moves on to @reviewer` as `…moves on to @src/lib/files/FilePreview.render.ts` (19:59; first seen at 09:03 on #12). The room row was intact. Measured on a scratch gateway with real managed agents, through the delivery door, in a workspace holding `README.md` and `src/lib/files/FilePreview.render.ts`:

| backend | `@word` LAST in the line, typed as is | typed as `＠` |
|---|---|---|
| omp 18.15.0 | `@reviewer` → `@src/lib/files/FilePreview.render.ts` (a fuzzy match), left UNSENT in the composer | submitted unchanged |
| codex 0.166.0 | `@reviewer` → `src/lib/files/FilePreview.render.ts` (the `@` dropped too), unsent | submitted unchanged |
| kimi 2.5.1 | `@reviewer` intact; `@READ` → `@README.md` (a prefix match), unsent | submitted unchanged |
| claude 2.1.318 | `@reviewer` and `@READ` both submitted unchanged | (not needed) |
| dsh, grok | not installed on the measuring host: not measured | |

Only the word at the cursor when Enter lands is completed: omp's `Forward to @reviewer later.` arrived intact. The Enter accepts the completion INSTEAD of submitting, so the line is both changed and undelivered, which explains some of that day's `unconfirmed` rows for omp and codex agents. So `at_opens_picker` is on for omp, codex and kimi (each measured in its own file: `omp::AT_OPENS_FILE_PICKER`, `codex::…`, `kimi::…`), off for claude as measured, and off for dsh and grok, recorded as unmeasured. The mechanism is #436's, unchanged: deliveries type `＠`, the receipt reads `＠` as `@`, the room keeps `@`, and the agent is told by `Backend::AT_TYPED_NOTE`. A verbatim `/command` with `@` still types `@`; only kiro has a measured picker-screen guard (`picker_open`), so for omp, codex and kimi a command ending in `@word` can still be completed (not measured; a follow-up if it bites).

Pinned by `an_omp_delivery_types_no_at_so_its_file_completion_never_takes_the_enter` (real tmux, the real `hub_post` path: a fake CLI whose Enter completes a trailing `@word` instead of submitting; the delivery submits as `＠dev it moves on to ＠reviewer`, its receipt settles, the room keeps `@`; in-test control: `send_command` with `@` is completed) and `spawn::tests::an_agent_typed_at_as_fullwidth_is_told_so_and_no_other_is`.

### A line for pi is pasted, so its completion never takes the Enter (board #85, 2026-11-08)

The exceptions to "a single line is typed": `delivery::write_observed` pastes a write for a backend whose `Backend::pastes(door)` says so, through `tmux::paste_text`, the same bracketed-paste door a multi-line line takes. THE ONE DEFINITION (board #285, ruling 285-43) takes the write's DOOR from its caller: the DELIVERY door is everything `type_text` types (a delivery at once, a steered line, a held batch's flush: chat lines, notices, returned replies, ask answers); the VERBATIM door is everything `send_into` and `type_verbatim` type (a hub `/command`, a held `/command`, recovery's `continue` line); no third door exists. pi pastes both doors (#85, below); codex pastes the DELIVERY door only (step C1 of #285: one long line by keys reached no prompt at its first Enter on codex-cli 0.166.0 at 2,640 characters and above, while the tool's paste arrived whole at 8,192, 16,384 and 65,536; the cause inside codex is not established, and a bracketed paste is the terminal's own door for many characters at once, so codex is not asked to guess; the launch switch `tui.disable_paste_burst` stays for every key that is not a delivery). A one-line verbatim command to codex is still typed by keys (they are short; NOT MEASURED, a risk by the keys records: a verbatim codex command of thousands of characters may not submit at its first Enter); what the door does with a line that holds a line end (it pastes, whatever the backend) is unchanged. A paste keeps the observation, the bound-pane write guard over the paste and its Enter, the copy-mode check and the per-window lock; it skips #286's size gate (a paste rides no command of that size: the largest paste measured whole on codex is 65,536 characters, once, and above it nothing is measured; the 45 s report is then the only word a person gets) and the picker read (a paste opens none; the read exists for a verbatim command that holds an `@`). Rows: `backends::tests::pi_pastes_both_doors_codex_the_delivery_door_only` (the table) and `delivery::lifetime::paste_road_tests` (every kind through the real door into a raw recorder on a private tmux that asked for bracketed paste, read up to a fence typed after the write: a message with the FORM of the ends plan's first codex cell (its address `le-codex-01`, its tag and its 1,500 characters, made in the row as a copy: not the lib's bytes, and it does not follow the lib; the lib's real address and body are carried by the live product cells) in the product's own line form, a steered line, a held flush, a hub command, a verbatim line that is not a command (recovery's `continue` text; recovery's own site, its one call of `send_into`, is held BY SOURCE), a held command; the row holds the byte-level fact that every at-sign reaches the pane as the full-width one, and the post RPC, its routing and the name display are crossed by the LIVE product cells, whose judge reads both at-signs as one; codex's deliveries arrive as `ESC[200~ … ESC[201~` with `＠` for `@` and then one CR, its verbatim lines as bare keys; pi's both pasted; claude's both typed; and THE GUARD by behaviour: a codex pane whose process is replaced between the observation and the write, at the rig's own seam, gets nothing on either road, the delivery is kept and the command answers `the pane is not the one checked`; with the guard dropped that row is red; and the ENTER's own guard: a pane changed after the text and before its Enter gets no carriage return, the old pane holds the text alone, and the immediate delivery is held again (held 1, pending 0), on the paste road and the keys road alike, measured; with only the Enter's guard dropped that row is red). NOT TURNED ON anywhere before its rig record (ruling 285-42 (5)). THE WAY BACK is the commit's REVERT, not its constant: the live rig's own copy of which backends are pasted (`long-echo-b.sh` `pasted`, held equal to the function's ARMS) would still say pasted if `codex::PASTES_DELIVERIES` alone were flipped (ruling 285-45 (6)). Typed into pi, a `#81` opened its completion list and the delivery's Enter accepted `.claude/` instead of submitting, so consecutive lines merged and none was confirmed. The mechanism, pi's paste path and the live-rig measurement are in agents-overview.md § The pi backend. Escape is not used; it is the interrupt.

### A typed line's Enter submits in codex: paste-burst is off (board #446, 2026-10-22)

Twice a delivery sat unsubmitted in the reviewer's codex composer, once for ten hours (09:33 → 19:31). One Enter pressed by hand submitted it. All three stuck lines were SINGLE-line and long (542, 593 and 795 characters; what looked like lines in the pane was the composer's soft wrap), and the pane was idle each time. A single line is typed by `tmux::send_command` as one `send-keys -l`, then the 200 ms beat, then a named Enter. Only a line holding `\n` is a bracketed paste.

The mechanism is codex's paste-burst heuristic (`tui/src/bottom_pane/paste_burst.rs`), meant for terminals without bracketed paste. A fast run of un-bracketed keystrokes is taken for a paste, and an Enter that arrives while that burst is open is inserted as a newline. `send-keys -l` is such a burst, and whether the beat outlasts it depends on how fast codex consumes it, so it is a race that a long line loses. The "codex needs a beat before Enter" quirk noted on 0.148.0 is consistent with this mechanism; only 0.162.1 was measured here.

Measured on codex-cli 0.162.1: a private tmux 3.6a socket with `extended-keys on`, an 80×24 pane like the reviewer's, its keymap overrides, and an isolated `CODEX_HOME` whose provider is a dead local port and whose `UserPromptSubmit` hook records and blocks the prompt. The text is the real stored lines.

| shape | text | Enter after | submitted |
|---|---|---|---|
| `send-keys -l` (as shipped) | 632 B / 832 B | 200 ms | 0/10, 2/10 |
| `send-keys -l` | 632 B | 0 / 500 ms / 1 s | 0/5, 1/3, 3/3 |
| `send-keys -l` | 60–200 B / 300–400 B | 200 ms | 9/9, 3/6 |
| bracketed paste | 632 B, 3-line | 200 ms | 5/5, 5/5 |
| `send-keys -l` + `-c disable_paste_burst=true` (legacy key) | 632 B / 832 B | 200 ms and 0 | 40/40 |

A second Enter two seconds later submitted every miss. codex's default keymap misses the same way (0/5), so the input mode is not involved.

**Which key wins** (reviewer P1). codex's [configuration reference](https://learn.chatgpt.com/docs/config-file/config-reference) says `tui.disable_paste_burst` takes precedence over the legacy top-level `disable_paste_burst`. The managed home's `config.toml` is the user's own (symlinked), so a user setting can sit under either key. Measured on 0.162.1, same rig, the 632 B line, Enter after 200 ms, 10 trials each:

| inherited config.toml | launch override | submitted |
|---|---|---|
| `[tui] disable_paste_burst = false` | `-c disable_paste_burst=true` | 0/10 |
| both keys `false` | `-c disable_paste_burst=true` | 0/10 |
| `[tui] disable_paste_burst = false` | `-c tui.disable_paste_burst=true` | 10/10 |
| top-level `disable_paste_burst = false` | `-c tui.disable_paste_burst=true` | 10/10 |
| both keys `false` | `-c tui.disable_paste_burst=true` | 10/10 |
| neither | `-c tui.disable_paste_burst=true` | 10/10 |
| neither | `-c disable_paste_burst=true` | 10/10 |
| neither | none | 0/10 |

So the legacy override loses to a user's `[tui]` false, and the `[tui]` override wins against every adverse config tried. 0.162.1 reads the `[tui]` key with no legacy key present, so the legacy key is not set as well. In the user's file alone, a `true` under either key switched the heuristic off (both orders measured, 10/10).

**The rule (orchestrator ruling).** `render_codex` launches every managed codex with `-c tui.disable_paste_burst=true`, the codex config key that wins, on the launch line like its other answers (agents-overview.md § codex's startup screens). A person's own paste arrives bracketed from the terminal, the path the heuristic does not handle. Rejected alternatives:
- A longer beat: it only moves the race (500 ms: 1/3).
- Pasting every codex line: a second typing path for one backend, where the CLI has a door.

The beat stays for what reads the screen before the Enter (kiro's picker guard). A running codex gets the flag only at its next launch, so restart codex agents after deploying.

Pinned by `codex_launch_line_pre_answers_its_startup_prompts`: the exact `-c tui.disable_paste_burst=true` token on the launch line, and no legacy top-level token (control: the legacy key fails the pin). The race itself lives in codex, so it is measured above, not faked in a test.

### A busy queue-mode agent gets its lines combined at the turn's end (board #257, 2026-09-28)

Owner, 2026-09-28 02:44: "如果在短时间内一下子有大量消息堆积，就会让 kiro 响应的实时性受到很大的影响…kiro 有堆积未处理消息时，可以合并投递". Before, every line typed at a busy queue-mode agent sat in the CLI's own queue and was drained ONE per turn boundary, each its own turn with its own full reply: a burst of 20 lines cost 20 turns, and on 2026-09-27 builder's median delivery lag was ~19.5 min, p90 ~44 min (`temp/stall-analysis.md`).

Every delivery (`@name`, a board notice, a `[reply]`, a typed brief) takes ONE path, `projects::delivery::deliver`. A posted message (`hub_post`, `tmm send`) writes its held rows in its own transaction and is then delivered through the same decision on those rows (`delivery::deliver_recorded`, board #261, agent-status.md § A post's deliveries are written with it). When the target window's turn is open (`telemetry::turn_busy`: `running`/`waiting` by `derive_from`, never pane activity) AND the session RUNS queue on a backend that has the switch (kiro, codex; `delivery::input_mode`, read at typing time: kiro's pane says its live mode — Ctrl+S toggles it for the session — and the launch recipe's `input_mode` is only the start mode, `''` = queue; board #271, see agents-overview.md § the input mode), the line is HELD: a row in the one `deliveries` table with `held = 1` (schema v26), persisted, not typed, invisible to the echo match and the sweep. It is typed later, in order, each line whole with its own stamp, joined by a blank line, as ONE prompt; the #249 matcher settles every row from that one echo, and `reply_targets` parses every stamped line, so each distinct requester gets one reply (#256). Delivery is still typing into a pane, later and combined.

- **Triggers, no timer**: the turn's end edge (`completed`/`failed` stop hook); the next delivery to that window when it is idle (the new line goes BEHIND the held ones); the feed read (`hub_activity`, beside `sweep_deliveries`), which catches a stop that raced the hold; and server start (`delivery::flush_on_start`, orchestrator decision 3): every window with held rows whose RECOVERED turn is idle is flushed at once, so held lines never wait for a client to read the feed. Every decision and typing for a window runs under one per-window lock, so a line is never typed twice. The mode is read under that same lock, and a queue/steer switch (#271) holds it across its key and its verify, so a line is decided against the mode before a switch or after it, never between the read and the hold (validator 04:48: a line read as queue, then a confirmed switch to steer, was still held). The lock order is window lock, then the pane's send lock, everywhere, so the two never deadlock.
- **A CLI that LOSES typed text** (`Backend::loses_busy_input`: dsh, board #404 — its one-turn run owns the TTY in raw mode until it exits): in either mode (queue|steer since #410), ONE occupancy rule (`delivery::strict_occupied`, asked by the delivery decision and every flush trigger) holds its lines unless the CLI side says it is ready (`Backend::input_ready`: the shell's ready file, or in steer mode the run's reader claiming the pane) and no line typed there has echoed yet; it never takes the busy-steer path that owes no echo, because a steered dsh line echoes. Turn edges are not readiness: an interrupt ends the turn before the shell is back. The overdue rule below never releases into its running turn; a line held past `HOLD_MAX_SECS` is reported once instead (`held (the agent has not returned to its prompt): …`), and a hold that cannot be written while it is occupied is `undelivered`, nothing typed. See agents-overview.md § The dsh backend.
- **A window that is gone** (any backend): an AGENT's window (its managed home still answers, or cannot be read) keeps its held lines for its next start: a stop is no lifetime end (board #219, agent-status.md § A held line is delivered once, or its sender is told). A PLAIN window's held lines are retired through the one retire door: said `undelivered (its window closed)` once each, the room told, and each agent sender told in its pane — they used to vanish silently, and the sweep never reads held rows (board #404 review). Only a pane listing that SUCCEEDED retires a window: a failed read proves nothing (`a_failed_pane_read_is_not_proof_that_a_window_is_gone`). Rows recovered after a restart are covered by their windows' held rows, not only by this process's records (`held_lines_of_a_window_that_is_gone_are_reported_undelivered`).
- **Idle target, steer mode, claude/omp/kimi/grok**: typed at once, as before. A line for a BUSY steer-mode session goes into its running turn and owes no echo (board #276, agent-status.md), so it is never reported `unconfirmed`; so does a line that arrives while the previous one typed into an idle steer session has not echoed yet (#281).
- **Cap**: `FLUSH_MAX_CHARS` = 32 KiB per combined prompt, whole lines packed oldest first; the rest wait for the next end (so an overflow is the fewest prompts, and later arrivals still join them); a single longer line goes alone, never cut. Measured 2026-09-28, kiro-cli 2.22.1: a 64,147-byte multi-line paste was submitted whole and its delivery acked; 32 KiB leaves codex (not measured at that size) the same headroom.
- **Interrupt** (`hub_agent_interrupt` / `tmm agent interrupt`; orchestrator decision 1): the held lines are DROPPED, one `undelivered (interrupted)` warn each, no row id, no retry — the person asked the agent to stop, and kiro's own Escape clears its queue the same way; senders resend. Measured live: the held line became the warn, the agent read idle. The Escape itself goes through the delivery send door as THE interrupt (`delivery::send_key_into`, board #422 round 3): never refused because a restored window is not ready yet, but written only into a restored window's own bound pane, so a refused key (respawned or unreadable pane) is an error and posts no `[tmm] interrupted` line; see projects.md § the send door.
- **A line too long for one tmux command** (board #286): a held line typed ALONE whose command would pass tmux's 16,364 bytes of packed arguments is refused by the door before any key, when the door would type it (here: at the turn's end), and retired through the one retire door: `undelivered (too long to type as one line: its command is N bytes; the limit is 16364)`, the room told, each agent sender told; it is never held again. A batch is pasted and never refused, so the same line held beside another goes whole. The rule, its measured versions and its limits: agent-status.md § The door decides by size before it invokes tmux.
- **Copy mode at the flush** (orchestrator decision 2): the lines stay held, ONE `held (pane in copy mode): N lines will be typed when it clears` warn on the recipient's window (the rows' `warned` mark, cleared when they are typed), retried at the next trigger — the sender was already told it is queued. Since #261 a posted message to an idle agent in copy mode gets the same (ruling 261-3 (C)): before, it was said `undelivered` and dropped. Measured live: held + one warn while in copy mode; after `q`, the next delivery typed both lines as one prompt.
- **Escape pressed IN the pane** (not through the hub): kiro-cli 2.22.1 cancels the turn ("Cancelled streaming") and fires NO hook, so the window reads `running` until its next turn — the same limit status derivation has. A line held longer than `HOLD_MAX_SECS` (300 s) is therefore typed at the next trigger even though the window reads busy (never for a CLI that loses typed text, above): a busy queue-mode CLI queues it itself (the pre-#257 behaviour, still one combined prompt), an idle one starts the turn that corrects the state. So a very long turn receives at most one combined prompt per five minutes, and a deafened agent recovers within five.
- **A person typing in the pane**: kiro submits the person's queued line at the turn's end and starts that turn; our flush lands in the new turn and kiro queues it behind — still one prompt. A half-typed, unsubmitted line gets our text appended and submitted with it; that risk exists for every idle delivery and is not new.
- **Team context**: computed when each line is delivered, bounded at the target's previous delivery. Every held line is itself addressed to the target, so the deltas abut and a room row reaches the combined prompt at most once (`held_lines_contexts_abut_without_repeating_a_room_row`).
- **Restart**: held rows are rows; `recover_open_turns` replays the turn, and the lines go at its end (still running) or at server start (idle). A session whose log cannot be read is UNKNOWN (#394, agent-status.md): its held lines are released by nothing, however old (except for a backend KNOWN to have no input mode, whose turn is never asked: board #261, ruling 261-8), and a new line for a queue or steer window there is held, until its log is read or the window has a turn fact of its own. Every path that types held lines asks ONE rule, `delivery::may_release` (known, and not busy or — for a CLI that queues typed text itself — overdue): the delivery decision (`deliver_gated`) and every flush trigger (`flush_at`: the end edge, the feed read, the server start).
- **Failure handling** (validator 04:46–04:48, orchestrator 04:49): a posted message whose transaction fails is a refused post, nothing recorded and nothing typed (board #261). For any other line, a hold that cannot be written (full, locked or read-only database) is today's behaviour — typed at once as an ordinary delivery, and if that fails too, the existing `undelivered` warn; a line is never reported queued while stored nowhere. Not into an UNKNOWN turn (#394): there a hold that cannot be written is said `undelivered (its turn is unknown and the line could not be held)` and nothing is typed. The release of a batch is ONE transaction: every row flips to typed, or none does and nothing is typed (the whole batch stays held for the next trigger), so a batch is never half pending and half held. The 24 h delivery prune never deletes a held row: its `ts` is when it was held, and it is still owed. Each has a real-SQLite fault-injection test (TEMP trigger, as #249).
- **Reply edge across a restart**: a combined prompt can run to 32 KiB while the activity row keeps 1024 characters of text for display, so a second requester can sit past the cut. The prompt row also stores its requesters (`activity.requesters`, schema v27), parsed once from the FULL prompt by `address::requesters` — the same parser the live reply edge uses — and written in the SAME `INSERT` as the row, under the turn-fact lock (validator 05:04: a second `UPDATE` left a window where a durable prompt had no senders; a failed write now leaves no row at all). Recovery reads that column, parsing the text only for older rows. No prompt body is stored beyond the display text.

Measured end to end 2026-09-28 on kiro-cli 2.22.1 in a scratch stack (own config dir, port and tmux socket): a `sleep 60` turn, 10 messages from two senders during it → 10 held rows, nothing typed; at the stop ONE prompt carrying all 10 lines, one echo settling all 10 rows (`deliveries` refs 10), and one reply routed to `["lead","validator"]`.

### A line is typed only into the lifetime it was meant for (board #116, 2026-11-11)

Reviewer's question on #106 (an ask's answer held for a busy asker), measured on main `ddfe303b` with real tmux in the isolated runner: a line held for an agent, the agent removed, the same name created again, then a flush with no roster poll between: the NEW agent's pane was typed the removed agent's line. Held rows were keyed by the window NAME, `managed::agent_remove_now` left them, and only the roster poll (`telemetry::retain_windows`) dropped them; the flush resolves its target late (`agent_target`), so `final_pane`, which compares the target's pane with the window that has the name now, approved the replacement's pane. It held for every held line, not only an ask's answer.

- **The lifetime is the managed home's id** (`asks::home_id`, #106): a restart and a config refresh keep it, a removed and re-created home and a fork get a new one. The boundary lives in one module, `projects/delivery/lifetime.rs`: the one stamping function, the check at the write, the refusal words, the remove's purge and their tests; `delivery.rs` keeps the calls.
- **ONE check, in the write step** (`delivery::send_into_locked`, under the window lock): the pane is resolved first (`final_pane`, the stable `%id`), then the window's lifetime is compared with the one the line is for, then the keys go to that `%id` only, under the native guard of the pane's observation (below). A `%id` is unique only within one tmux server (projects.md § the send door; `tmux::Incarnation`), so the pane is observed ONCE with its server and its process (`tmux::resolve_pane_checked`, which also reads `#{pane_pid}`), and every write of the line (text, paste, Enter, a held `/command`, the interrupt's Escape) runs under that observation's `WriteGuard` (`tmux::with_write_guard`): tmux itself types only into that server, `%id` and process, or nothing. A restored window keeps its own bound guard (`restore_hold::send_gate`), never replaced. So a line reaches the pane whose lifetime was checked, or nothing: a remove between the check and the keys kills that pane, a replacement has another lifetime, and a NEW server that hands the same `%id` out again (a deleted project's last session takes its server) is refused at the write. A different or absent lifetime types nothing and says `undelivered (the agent it was meant for was removed or replaced)`, and the line is not kept; a lifetime that cannot be read types nothing and keeps a held line for the next trigger.
- **A held row keeps its lifetime** (`deliveries.home`, v40, nullable), bound by ONE stamping function, `lifetime::bind_lifetime`: the caller's (`delivery::deliver_for`), else the window's own when the line is held. **A lifetime that cannot be read at that moment refuses the line** (validator's F1, round 1): nothing is held and nothing is typed, and it is said `undelivered (unchecked: the agent's lifetime cannot be read)`, so the sender knows. **A recipient with no managed home at the bind is refused too** (round 2; reviewer R1, leader's amended ruling), said `undelivered (the agent it was meant for was removed or replaced)`: every caller found the window managed a moment earlier (a snapshot, not a lock), so a remove, or a `projects::delete` that also forgets the project row, finishing before the bind would otherwise have left a NEW row with no lifetime for a same-name agent or project to inherit. A lifetime the caller GIVES (an ask's asker) is verified against the name's current one at the bind exactly as a looked-up one is (round 3; validator's P2, measured at the real ask door: an asker removed, or its project deleted, after the close's check and before the bind, with no replacement yet, was held for its dead home and the ask said `found`); absent or different is refused the same way, no row, and the ask's `delivery` says `gone` (a refusal outranks `found`). There is no production exception: a bind yields an actual home id or refuses, and a row has no lifetime only when it was written before v40 (until it is consumed). The unit fixtures that type through the faked pane have no homes; their exemption is that test seam (`cfg(test)`), never a production branch. Before round 1 a failed read became an unbound row, and a same-name replacement later received it (measured by validator, at the delivery and at the real `tmm send` door). The flush retires and says any row whose lifetime is not the window's now before it builds the batch (`lifetime::owed_rows`), and its write re-checks; an unreadable lifetime there keeps every row held. A held `/command` (#45) is stamped and checked the same way, and a `--when-idle` command whose lifetime cannot be read is not held. The flush releases exactly the rows it read or types nothing (`set_deliveries_held`, as before).
- **A steer flush flips before it types** (validator's F2 on #116, leader's ruling C; #117 F1; board #261, ruling 261-5 (2)). Until #261 its rows were retired BEFORE the keys (#276) and the steer recorded after, so a stop in between lost the line with nothing said; #116 and #117 had made it observe first so that a "not now" left the rows as they were. Now it is `flush_locked`'s own branch: the batch flips held to typed before the keys, the write runs under ONE observation's native guard (`send_into_checked`: the restore gate, the pane with its server and process, the lifetime, then the writes), and only once the keys are in are its rows deleted (`telemetry::settle_steered`) and the steer recorded, so a steered line still owes no echo. A "not now" answer, or the native guard refusing the FIRST write, wrote nothing: the rows are held again with their held time, said once, and typed at the next trigger; another lifetime retires them, said. A write that began and failed (refused at the Enter, a key after the text) is never typed again: its rows stay typed and the sweep reports them once (agent-status.md § A post's deliveries are written with it). Pinned by `delivery::lifetime::tests::a_held_steer_line_refused_after_its_retire_is_said_once_and_never_retyped` (refused at the text: held, typed once into the new process; refused at the Enter: the old process got the text and no Enter, the new one nothing, a typed row for the sweep) and `a_steer_flush_writes_under_its_one_observation_once`.
- **The write is guarded natively by what was checked** (board #117, 2026-11-11; reviewer's R2 on #116). #116's design rested on "tmux never reuses a `%id`", which holds only within one server: measured on real tmux 3.2a (isolated runner), a write paused after its lifetime check while the project owning the server's last session was deleted (the server exited) and a same-name project and agent came up on a NEW server whose `dev` pane was `%1` again (server pid 5792 → 5813, another home id): the new pane received the whole line and its Enter for an immediate answer and for a held flush, and the Enter alone when the swap fell between the text and the Enter. Now every ordinary write runs under the guard above. On a path that has retired nothing (an immediate line, a queue flush, a held `/command`), a write tmux refuses (`delivery::NOT_OBSERVED`) before any key types nothing there and KEEPS the line (a held `/command` whose write BEGAN and failed is never kept or typed again: board #288, agent-status.md § One behaviour per refusal), and the next bind or flush decides by its lifetime: another one is refused and said `undelivered (the agent it was meant for was removed or replaced)`, the same one (a CLI restarted in the pane: same server, same `%id`, a new process) gets it typed once, whole, because a process that received only the text never submitted it. A refused KEY (the interrupt's Escape, the mode toggle) is not a line: it is returned as its refusal to the caller, nothing is held and nothing is replayed. Since #261 a FLUSH (queue or steer) whose write began and failed is not kept: it is typed and reported once, never typed again (§ A steer flush flips before it types, above). No global lock, no queue and no stored identity: the guard lives for one write. Pinned on real tmux by `delivery::lifetime::tests::a_line_paused_after_its_check_never_reaches_a_new_servers_pane` (immediate, held flush, text-to-Enter: 0 keys on the new server's pane, the line said) and `a_write_refused_between_text_and_enter_reaches_the_new_process_once` (queue and steer: the old process got the text and no Enter, the new one the line once); negative control: with the ordinary guard off, both fail.
- **Callers, and what is bound to what.** A composer message is addressed to a NAME at the moment it is sent, so every road's resolution (`posted::prepare_held`, before the store step that records it, board #267) binds it to whoever holds the name when its recipient's lifetime is read (through `bind_lifetime`; unreadable: refused, said) and the write then checks pane and lifetime agree. The guarantee is for lines bound to an EARLIER identity: a held line (bound when held) and an ask's answer (bound when asked: its closing line passes the asker's lifetime to `prepare_held` as given, asks.md).
- **A remove drops them at once** (`delivery::forget_removed`, in `agent_remove_now` after the window is killed, under the window lock so a flush in progress finishes first): each held line is said `undelivered (the agent was removed)`, and its typed lines owe no echo. The roster poll is no longer what ends them.
- Unchanged: a restart (same home) gets its held lines once on its ready edge (#77, #38); a rename changes the label only, so its held lines stay; a busy queue-mode agent's lines are combined at its turn's end (#257).
- Pinned on real tmux by `delivery::lifetime::tests::a_line_held_for_a_removed_agent_never_reaches_a_same_name_replacement` (red on main), `a_held_line_is_typed_only_into_the_lifetime_it_was_held_for` (a replacement made with no purge; a pre-v40 row typed), `an_immediate_line_paused_across_a_replacement_reaches_nobody` (paused before the pane is resolved), `a_flush_paused_after_its_check_never_types_into_the_replacement` (paused after the check), `a_restart_and_a_rename_keep_the_lifetime_and_get_their_line_once`, `a_line_for_an_unreadable_lifetime_is_refused_never_held_unbound` (F1), `an_unreadable_lifetime_at_the_write_keeps_the_held_row_in_steer_and_queue` (F2, and the queue control), `a_steer_flush_writes_under_its_one_observation_once` and `a_held_steer_line_refused_after_its_retire_is_said_once_and_never_retyped` (the bound, #117), `server::ask_tests::a_held_answer_never_reaches_a_same_name_replacement`, `a_composer_line_whose_agent_is_removed_before_the_bind_is_refused`, `an_answer_whose_asker_is_replaced_at_the_bind_reaches_nobody` and `a_line_whose_project_is_deleted_before_the_bind_writes_no_row` (round 2, at the `lifetime::BEFORE_BIND` seam; the first and the last fail with the old no-home answer), `an_answer_whose_asker_is_gone_at_the_bind_writes_no_row_and_says_gone` (round 3: remove and project delete, no replacement; fails with the given home unverified), and the v40 ladder test. Negative control: with the check and the flush's partition disabled, the lifetime tests fail.

### A reply quotes a message by its content (board #290, 2026-09-30)

Owner, 10:55: "回复时可以直接点击某一条消息，底下应该出现一个 reply to，相当于引用这条消息去回复，然后发送给 Agent 时可以带上引用的那条消息的内容…你看是通过 index 或者什么样的方式去引用比较高效". The reference is the CONTENT, not an index: a delivered line is all an agent sees, no `tmm` verb fetches a message by id, and nobody can read a uuid, so a bare seq or id would cost every reader a lookup. The quote rides in the line and the record stays self-contained (tenet 4).

- **The token, built once, by the server.** `hub_post` takes an optional `re` (a message id, or its room `seq` when all digits) and builds `[re <sender> <when>: 「<excerpt>」] ` from its OWN stored row (`<when>` is `HH:MM` for a message from today and `YYYY-MM-DD HH:MM` otherwise, the client's `localWhen` rule, `quote_when`) (`address::quote_token`), inserting it after the body's leading `@addresses`: `@builder [re lead 10:41: 「＠lead please review #289」] which P1?`. The composer and `tmm send "@name text" --re <seq|id>` both send `re` and never format the token, so there is one set of rules, the CLI is at parity by construction, and the sender and time come from the record, not the client (orchestrator 11:30). A `re` naming a message of another room, or none, is `InvalidParams` (`rooms::message_by_ref` looks inside this room only). A `--re` with `--in`/`--at` is refused: a scheduled wake carries no quote.
- **The excerpt.** The quoted body's first non-empty line, whitespace squashed, cut to `QUOTE_CHARS` (120) characters with `…`; never multi-line. Two characters change inside it, and only there: `@` becomes the full-width `＠`, because every mention parser (`address::mention_names`, the client's `mentionTokens`) reads ASCII `@` only, so quoting "@lead please…" never delivers to lead or lights lead's card; `」` becomes `”`, so the first `」]` always ends the token (`parseQuote`). The reply's own addresses stay first and deliver as always; #283/#285's sender rules read the body as before.
- **The composer.** `Reply` in the bubble's `.m-acts` row (beside Copy and Raw, the `arc-left` glyph) holds the message's id, sender and a preview line (`quotePreview`) as a chip in the pending row (the attachment chip's species: `Replying to <name> · <first line>` and ×). One per send; ×, Escape (a layer after the action row and the palette: one Escape peels one; the listener is installed while the chip is up, validator 12:23), Back (a layer after the filter) and a room switch drop it, and a failed post keeps it with the restored draft. Replying addresses the message's sender (board #490, below): a running agent of the room becomes the target over any seated one; a stopped one refuses the Reply; the human or an undeclared window only quotes.
- **The feed.** A body with the token renders it as the bubble's own `.md blockquote` (`.m-quote`: `sender · time`, then the excerpt) above the text, which is parsed without the token (`parseQuote(body).text`). Raw shows the body as sent. The token is plain text, so `tmm log`, notifications and an older client read it as written.
- **Pinned by** the ONE case table in `address.rs` (`a_quote_token_carries_the_first_line_and_addresses_nobody`: each token addresses nobody under `mention_names`), which `hub.test.ts` reads and runs through `parseQuote` and `mentionTokens` (an `@builder` reply over each quote yields exactly `['builder']`); `a_reply_quotes_a_message_of_its_own_room_after_the_addresses` (by id and by seq; another room's message refused; the quoted `@lead` adds nobody to `to`); `Feed.source`/`Composer.source`/`Hub.source` for the wiring; the `--re` flag in `tmm`'s valued-flag test. No schema change.

### A post whose answer is lost is said, and sending it again is safe (board #257, 2026-12-10)

Owner, 20:41, with a screenshot: "经常我发一个消息 消息已经发进去了 但是输入框里还又编辑同样的消息". MEASURED (rulings 257-1 to 257-4): the gateway recorded the post and its answer was lost (the client's 6 s RPC timeout, or a socket that dropped mid-call), and `send()`'s catch put the raw text back with nothing said, so a second press would have sent it twice. A failed feed read after an accepted post was NOT the cause: the loader swallows its own error and the composer stays empty (row (A) of `Hub.send-outcome.mount.test.ts`).

- **Three outcomes, told apart by the connection** (ruling 257-2 (5)). `core/connection.ts` marks each pending call WRITTEN when its frame goes to the socket; a transport rejection carries `outcome`: `unsent` (refused before the write: not connected, not logged in yet, the socket changed, or it closed before the write), `unknown` (written and no answer: the socket closed after the write; a timeout is always `unknown`, because a frame still queued may be written after it). A server's error answer has its numeric code: `refused`. `hub/send-outcome.ts` `outcomeOf` reads the three; refused and unsent restore the draft, its attachments and its quote as before, with no line.
- **The id is the client's, one per exact content, and it is STORED before the frame goes** (rulings 257-1, 257-2 (3), 257-5, 257-6). `send()` stages the post (`hub/send-outcome.ts`, `createPendingPosts`) beside the room's draft in the Hub's per-server prefs (`hubPrefs`, key `tmux_hub_pending`, a resident per-server key; the draft record `tmux_hub_drafts` is unchanged, so an older app reads its drafts as before and never reads the new key) BEFORE `hub_post` is called: its id (`newPostId`: 16 random bytes, base64url), the body as sent (the content the id belongs to: attachment references expanded, addressing added), and what a restore needs, since the stored draft is empty during the flight: the raw text, the quote (`{id, from, preview}`) and the attachments by reference (path, kind, name, token number). The id belongs to the room, the body as sent (the addressing included) and the quote; a Reply writes the room's lead, so after a return the pick, and so the body and the id, are the same (row: two agents, a reply to the one that is not the lead). The same content in the same room is sent again under its entry's id for as long as the entry lives; an edit of text, attachments or quote is a new message; another room is another message. **An entry lives only while its outcome belongs to a draft** (ruling 257-8): in flight, waiting for its room to be shown, or restored while the composer holds exactly its content; **and it ends only on a fact about its own id**: the gateway's answer (a success, a duplicate, a refusal), the feed showing the id, the person's edit or emptying of the restored draft (the line goes at that moment), or being judged beside another draft. **A person's act is recorded at the gesture, never inferred from state** (ruling 257-9): an edit is the person's input on the composer (typing, paste, drop, IME and voice through the textarea's input event; the readline keys and an accepted completion, which write without one; a quote chosen by Reply or dropped by ×, Escape or Back; an attachment added or removed; a review comment appended from Files; a change of recipient, after which a press is another message), never a difference the app itself wrote. Every write of the composer's text, quote and attachments in `Hub.svelte` and `Composer.svelte` is in ONE counted table (`composer-writes.source.test.ts`), named the person's (its function marks the edit) or the app's with why; an unlisted write fails it; a dismissal is the line's own Close (`dismissFeedback`), never another feedback taking the place, the Hub hidden or the room changed. At a showing a restored entry still alive is put back WHOLE (text, quote, attachments, line, id) when the composer holds its text or nothing, since a room change and a reload write the text alone. A retry that never left the client is no answer: a written-but-unknown entry keeps its id and its line, and the next press carries the same id. Nothing stays to give its id later, so the same text typed again after the person cleared it is a new message. At most 8 entries per room (`PENDING_BOUND`; the oldest goes first).
- **The gateway records it once** (`hub_post`'s `id`, cap `post_id`, websocket-rpc.md): the stored row has the id, and the digest of the request AS IT ARRIVED is recorded beside it in the same transaction (`hub_post_requests`, schema v46), so a correct retry a minute later is not refused because the stored quote's time was formatted against a later now (ruling 257-2 (2)). The repeat is recognised FIRST, by room, id and digest, before the quote is rebuilt or `expect_to` compared with today's roster (validator-2 L3): the same request again answers the first row with `duplicate: true` and TYPES NOTHING (ruling 257-3 (1)): what completes an interrupted delivery is the delivery queue, never a retry (#261 records the message and its deliveries together; #257 merges after it). A repeat's answer has no `offline`: the first answer's list is not stored. An id of digits alone is refused (a quote's `re` reads such a string as a sequence number).
- **A client's id is never one the server makes** (board #270). `hub_msgs.id` is unique across rooms, and a final reply's row is `reply-<its end's activity row>` (`delivery::reply_id`): a post that named the next end's reply id took it, and that end's reply could never be recorded. Measured on a real gateway of 7620fe52 (isolated run 20261211T093304Z-31285916): the reply's insert failed on the unique column, the end stayed owed, the hook consumer retried it at every 250 ms pass without end, and the window's later hooks waited behind it, so that agent's status and every later end stalled. `hub_post` now refuses such an id with the fixed sentence `id: that form is one the server makes` (the id is not echoed), asking `delivery::is_reply_id`, the form's maker read as a round trip (the text after `reply-` is an `i64` and `reply_id` of it is the id again). Nothing else reads an id's SHAPE for a meaning except a quote's `re` (`rooms::message_by_ref`: digits alone are a sequence number, anything else an id; `notice:<uuid>` is an id). THE RULE for every id the server gives a `hub_msgs` row: a random one (a uuid), or a derived one that either carries a character outside the client's alphabet `[A-Za-z0-9_-]` or is refused by name by its maker's own definition. The ids counted at 7620fe52: random: a uuid (`post_routed`, `post_held` without a client id, `asks::open`, a fired wake), `loss-record:<uuid>`, `notice:<uuid>` (a provider's notice on a final reply's road, board #271: `delivery::when_idle::notice_id`, read back by its maker's round trip `is_notice_id`; with `reply-<row>` it is how a RETURN is known, `is_return`); derived with `:`: `ask:<seq>:close`, `undelivered:<session>:<window>:<first>`, `unconfirmed:<row>`, `lost:<window>:<n>:<row>`, `restore:<batch>:<attempt>:<project>:<event>`, `restore-other:<launch>`, `loss:<socket>:<gen>:<project>`; derived without `:`: `reply-<row>`, refused by its maker's definition; the legacy import copies old ids as they were. A migration that ever rebuilds the `activity` table and restarts its row numbers would make new ends' reply ids collide with stored `reply-<row>` ids, the same stall (carried from #270 to #271): such a migration keeps the numbers, or moves the stored ids with them. An id of the `reply-` form already taken on a live store stalls that window at that end exactly as measured; none can exist on the owner's gateways unless a caller named one after the deploy of #257 (the app makes random ids; the leader found `hub_post_requests` empty on both gateways on 2026-12-11). Pinned by `server/hub_rpc/post_id_tests.rs`: the round trip, the refusal's sentence and ordinary ids still passing, and, ignored in the ordinary suite because a `cfg(test)` build writes no activity rows, the real-gateway row (the claims refused, an ordinary post stored, the reply recorded under its end's id, the end discharged, the next hook consumed).
- **A temporary diagnostic of a post whose answer did not come** (board #266, rulings 266-1 to 266-4; removed whole by its own commit once the cause is named). The owner meets #257's line with plain text, no file in flight, so #265's cause is not his case and the gateway's speed or the link is. `core/rpc-diag.ts` keeps, in memory and in the one key `tmm.rpcDiag`, the last 20 records of POSTS and, apart, the last 20 of other calls (a stall times out the pollers too, and they never push a post's record out). A record is made when an RPC passes its timer, when a written post is rejected by a closed or replaced socket (`unknown`), and when a post is refused before any socket took it (`unsent`, with `refused` `not-connected` or `not-logged-in`). It holds numbers, enums and method names only: the post's id, the build, the platform (android, mac, desktop, browser), a small number of the connection counted from 1 in the page, `sealed` (whether this connection's frames were encrypted at the write: it says how the sizes read), and durations by both `Date.now` and `performance.now` (a suspended page shows as the two disagreeing), EVERY one measured from the call's BEGINNING, where its timer is armed: `written` (its frame left the send queue, later), `timer`, and THE KEY FIELD, how late an answer came after the timer and what it was (ok, duplicate, a refusal's code); the socket's `readyState` and `bufferedAmount` at the write and at the timer; `closed` {how: closed (with the peer's code), replaced (a new connect), disconnected (the app's own) or forced; when}, given to each record by the one place every pending call is rejected (`rejectAllPending`, whose four callers must say how the socket ended), with nothing of it kept for a later socket; the calls pending at the timer (method, age); what came in from the write to the timer, each size in its frame's own unit (`textUnits`: a text frame's UTF-16 code units; `binaryBytes`; the largest with its kind; no frame is encoded to be measured); the age of the last completed round trip; visibility and online changes; `navigator.connection` where the platform has it; the longest gap of a 250 ms main-thread tick that runs only while a post is in flight (from its beginning until its answer, or 30 s after its timer); the composer's `chip` (one, team, all, none: who the chip addressed, not how many it reached, since a body mention delivers too; the count is the gateway's line) and the attachment count. A timed-out call waits 30 s for a late answer, and at most 40 of them, the newest one counted; an older one is dropped where a call begins or a timer fires. A stored record is read back through the record's own shape, rebuilt field by field: an unknown field is dropped and a field of the wrong type drops the record. Never a message's text, a room or agent name, a path or a token (`rpc-diag.source.test.ts`). It only observes: every entry point, the tick's callback included, swallows its own failure. #257's line carries ONE control, `Copy diagnostic` / `复制诊断`, in its actions row (`OperationFeedback`'s `copy`), copying EVERY record of that post, oldest first (a retry makes a second one; the first attempt is the one that matters); its label is a short word, never a sentence: `Copied` / `已复制` after a copy; after a refused copy (`copyText` answered false) the label stays, so it can be pressed again, and the line's message gains, where text wraps, `Could not copy: the text is in Settings › About (long-press TeamMux)` / `无法复制：文本在 设置 › 关于（长按 TeamMux）`. `copyText` tries `navigator.clipboard.writeText`, then a hidden textarea and `document.execCommand('copy')`, and answers false when both fail. The G1 page (the long-press on Settings › About's TeamMux row) has the diagnostic's copy control BEFORE its text, the text newest first in the dialog's bounded, scrolling `.dlg-detail` block, one compact JSON object a line. The row in `G1Probe.svelte` and G1's own removal are independent commits: whichever lands first leaves the other's entry working. The gateway logs an answer that took 1 s or more to PRODUCE, timed from the dispatch in `server/connection.rs` to the answer's one exit (`server/answer.rs`, board #263; no road is touched), beside #265's size line (`frame_bound::slow`); since #263 a post's typing is not in that time, it runs after the answer and says its own end (concurrent-ws-rpc.md § A post's answer does not wait for its typing): `⏱ slow answer: <method> <ms> ms`, and for `hub_post` ` post <id> to <recipients>`, every post, other methods once a minute a method; the label is decided by SHAPE: the method itself only when it is 1 to 48 characters of lower-case letters, digits and `_` and not answered as not found, else `other`, so no client text is logged whichever door answered first, and the once-a-minute map holds at most 64 labels and is emptied when it reaches them; and the id is logged only in the client alphabet's form, so no client text reaches the journal. The app's records and the gateway's lines are joined by the post's id, not by clocks. **THE REMOVAL** (one commit): `core/rpc-diag.ts` and its tests (`rpc-diag.test.ts`, `rpc-diag.source.test.ts`, `connection.diag.test.ts`); in `connection.ts` the import, the tracker, its dispose and its call sites (`rejectAllPending` back to its loop over values, without its `ended` argument, at its four callers); in `send-outcome.ts` its imports, the stage's two lines and `unconfirmedLine`, with `Hub.svelte` back to `{ kind: 'error', message: t(unconfirmedKey(loginCaps)) }`; `feedback-lifetime.ts`'s `copy` field and `OperationFeedback.svelte`'s import, state and branch; the two words in `composer-words.ts`; `G1Probe.svelte`'s import, its three lines, the control row and the block; the rows added to `send-outcome.test.ts`, `OperationFeedback.mount.test.ts`, `G1Probe.mount.test.ts`, `Hub.send-outcome.mount.test.ts`'s Close-by-name helper may stay, and the `diagLog` and `connections` entries in `server-memory.source.test.ts`; on the gateway `frame_bound.rs`'s `SLOW`, `post_id_of`, `slow_line`, `method_label`, `SLOW_LABELS` and `slow`, `connection.rs`'s `started`/`post_id` line and `answer.rs`'s `slow` call with its two parameters (#263 moved the second line there), and their rows in `frame_bound_tests.rs`; this paragraph; and `localStorage.removeItem('tmm.rpcDiag')` once at load, so an installed phone does not keep the key.
- **Judged once per showing of its room, after the room's feed has been read, and followed while it is shown.** The feed shows the id: the entry leaves, and the composer empties only if it holds EXACTLY that content (text, attachments by reference in order, quote; L1). Not shown and no answer is coming (the answer was lost, or a load found an entry staged by a page that is gone: an unknown outcome, validator-2 note 19): into an empty composer the draft, its attachments and its quote come back; beside another draft the entry leaves (257-8 (4)). A post refused or never written while another room was shown comes back the same way, once, with no line, and leaves (257-5 (2)). Where the APP clears the line itself (the Hub hidden, the room changed), the next showing judges the entry again, so the draft and its line come back together; a person's own dismissal of the line stays dismissed (257-8 (3)). A **duplicate** answer is said in the same place, "It was already in the room: nothing was sent again." (`hubPostDuplicate`), and the composer empties as on a success (257-8 (5)).
- **The line, chosen by the gateway's caps BEFORE the words, and shown only with the draft it speaks about** (rulings 257-2 (4), 257-6 (2)). Beside the unknown post's own draft, the composer's one feedback place (`OperationFeedback`, kind `error`) says, on a gateway that announces `post_id`, "Not confirmed: send again, it will not be sent twice." (`hubPostUnconfirmed`), and on an older one "May have been sent: look at the room before sending again." (`hubPostMaybeSent`); en and zh in `hub/composer-words.ts`. A feed read can show that the message was recorded, never that it was not, so nothing resends by itself.
- **NAMED LIMITS.** (a) An entry judged beside a DIFFERENT draft leaves, failed or unknown alike: its text is not returned and its outcome is not said (the line would not be true of what a press sends); the person's draft stays. (b) A restored attachment has no thumbnail (an object URL is not stored); its chip shows its name. (c) The feed test reads the loaded feed: an id older than its first page is not seen, so the entry stays unknown, and a press answers the first row (`duplicate`), and the composer empties then. (d) The store is localStorage: #218's measurement (note 59 on #218: Chromium 148 headless shell in the isolated runner, SIGKILL) lost a value written 0-3 s before the process was killed in 16 of 16 runs and kept it at 10 s and 60 s, so a force-stop within seconds of a send loses the staged entry, as it loses the draft; a page discarded later from the background keeps it (inferred, not measured on the WebView). No second store is added for this. (e) Merging two server entries into one (`slot-merge.ts`) takes one side's pending list whole, as it does for any key without a merge rule of its own. (f) `hub_post_requests` rows are never removed: one small row per named post, as the messages themselves are kept. (g) Two pages of one origin on one room each keep their own in-flight set; the store's list is the last writer's, as for drafts. (h) The failure catch writes the failed text over what the composer holds when the room is shown, as on main. (i) An edit typed and taken back has ended the entry: the draft is a new message. (j) A recipient that leaves the roster before the press changes the addressing, so the press is a new message. The localStorage figure in (d) is Chromium's headless shell; on the WebView it is inferred.
- **An old app on a new gateway** sends no `id` and is unchanged. **A new app on an old gateway**: the id is ignored, the row gets the gateway's own id, the line says to look first, and a second send records a second message, as before.
- **Pinned by** `Hub.send-outcome.mount.test.ts` (the lost answer; the older gateway's line and the same/edited id; an edit kept when the earlier post turns up; refused and never written; L1 a dropped quote; L2 A's id after B; a reload whose feed shows the id and one whose feed does not; a page discarded in flight; restored at most once; no line beside another draft; a failure while another room is shown), `send-outcome.test.ts`, `connection.test.ts` (`a failed call says whether its frame was written`), `post_requests.rs` (one row per id, refused by name, the v45 to v46 migration) and `ask_tests.rs` (recorded once and typed once through `hub_post` with a live fake agent; the repeat recognised before the quote is rebuilt; the repeat with `expect_to` after the roster moved; each fails by name without its private tmux).

### A `/command` goes to the CLI, not to the model

`/model`, `/clear`, `/compact` are interpreted by the agent's TUI and only as a whole line, so `hub_command` types them VERBATIM into the pane — no `[tmm chat …] human:` stamp, no @address (owner, 2026-08-19). `slashCommand()` (pure + tested) requires the first token to be `/word` with NO second slash, so `/tmp/foo` and `/usr/bin/env node` stay messages; it needs a target (explicit `@name`, else the composer's recipient, `@all` = every managed agent) and falls back to an ordinary message when there is none; managed windows only (a `/clear` typed into a SHELL would run as a path); and the room records it as a `[tmm] ` lifecycle line, never a message, so the mention scanner cannot feed it back. The feed nevertheless draws that line as the sender's own bubble (board #264, hub-feed.md): what is stored is a record for the machine, what is shown is what the person said.

**The one exception to verbatim: pi's `/model <id>` and `/thinking <level>`** (board #312, owner 2026-12-22). They are typed as `/tmm-model <id>` and `/tmm-thinking <level>`, commands of our own extension. pi's versions, given an argument, change the current session only and open no picker, so there is nothing to press Ctrl+S in and the next `/new` drops the choice; ours switch and save it as that agent's default (until its next start: agents-overview.md § The pi backend); a sent level also removes the level pi's /settings saved for that one model, which would outrank it (#316). The mapping is `Backend::typed_command`, applied at the one writer (`delivery::write_observed`, the VERBATIM door), so a command sent now and a held one take it alike, and the room, the composer and a "not delivered" row keep what was sent. Only those two names WITH an argument: a bare `/model` opens pi's picker as before, and every other command is untouched. Only a pi whose launch recipe carries `TMM_PI_MODEL`: one started by an older build has no such command, and pi would send the unknown `/word` to the model as a prompt. The recipe is rewritten only while the window is gone or its CLI is killed, so it speaks for the running process. An id that is not one exact model, one with no login, or a level the model lacks changes and saves nothing and is said in the pane; unlike pi's own `/model <no match>` it opens no picker, which would hold the agent's next line. Pinned by `paste_road_tests::a_sent_pi_model_is_typed_as_the_command_that_saves_it` and `pi::model_tests`.

**An agent sends one the same way (board #274, 2026-09-29).** Owner, 08:04: "leader 这个 Agent 有时候可以直接发送一个 /compact 给其他 Agent 来压缩它的上下文". `tmm send "@dev /compact"` used to be `hub_post`, so dev received `[tmm chat …] lead: @dev /compact`, which its model read as prose and its CLI never ran. Now `tmm send` reads the body with `address::slash_command`, which is the composer's `slashCommand` rule on the server side. When the body is one `@name` (or `@all`) followed by `/word`, it calls `hub_command` with `from` = the calling agent, and the text is typed verbatim. Without an address, with `--status` or an image, it stays an ordinary message.
- **One rule, two readers.** The rule has to run in the client before a send (the composer picks the RPC) and in `tmm`, and moving the composer's choice to the server would change its wire. So the Rust function mirrors the TS one, and the ONE case table lives in `address.rs` (`a_slash_command_is_read_like_the_composer`). `hub.test.ts` reads its rows and runs `slashCommand` over them, the same pattern as #248's mentions.
- **The sender.** `hub_command` takes an optional `from` (absent = `human`). The room line `[tmm] /compact → dev` is posted under it, so the feed shows the agent's own bubble. `all` skips the sender's own pane, and a command to itself is refused before anything is typed, because it would land in the very turn that sent it; since board #67 one exception: a CONTEXT command its backend declares (`Backend::context_commands`), held with `--when-idle` for the agent's own idle edge (`delivery::self_command`; tmm-cli.md § `--when-idle`).
- **Who can be commanded.** `@human` is a chat recipient, never a command target: `tmm send "@human /compact"` stays a room message with its exact body (validator 08:34, orchestrator 08:36). A named target that is no managed agent fails loudly (exit 4, "no managed agent named 'ghost'"), because a command aimed at nobody is a mistake, not a room note. `tmm` checks the roster (`hub_agents`) before `hub_command`. The routing is `send_route` in `tmm.rs`, pinned by `tmm_send_routes_a_command_like_the_composer_but_never_to_the_human`. Negative control: without the `@human` rule it fails.
- **Pinned by** `an_agents_command_names_it_skips_it_and_is_refused_to_itself` (real tmux). Negative control: the pre-#274 `hub_command` types `all` into the sender and records it as human.

**Not into a window a restore holds (board #422 round 3).** `hub_command` is the one typer outside `projects::delivery`, so it asks the same barrier delivery asks (`restore_hold::held`): a window a reboot restore made and has not seen ready may still be a shell, where a `/word` runs a path. That window is refused with `restoring, not ready` and nothing is typed; the other targets of an `all` are unaffected. Pinned by `a_command_into_a_window_a_restore_holds_is_refused`.

### A delivery waits while codex shows its own picker (board #66, 2026-11-07)

Incident (origin #62, owner 2026-11-07 06:53): a codex `/new` picker that was open when a delivery arrived took the typed line. Reproduced on codex-cli 0.166.0 in the live rig (`pnpm run test:live:docker codex-picker`): in a git repository `/new` asks "Where should the new conversation run?" (1. Use current Git worktree, 2. Create new Git worktree). The delivery's stamp `[tmm chat 2026-…` answered it: the `2` picked option 2, codex created a worktree inside the agent home, and the rest of the line (`ngle word picked`) became the prompt.

- **The reading is codex's, by place and shape** (`codex::picker_open`, through `Backend::picker_open`, the one picker reading #436 and #71 use). While a picker or menu is open the composer is gone and its key hints are the screen's bottom furniture: one of the last two non-blank lines is a row made ONLY of `<key> <action>` pairs (at least two), joined by ` · ` or by runs of spaces, one of them an `esc` action. A key is one measured in these rows: `enter`, `esc`, `space`, `tab`, `^x`, an arrow pair, or a `shift+`/`ctrl+`/`alt+` chord. Round 2 (reviewer's R2): checking only for an `esc` chunk would read the status line as a menu when its thread title, a person's words, reads `esc back`; the status line's first chunk (`GPT-6.1-Sol high`) is no key, so it never is. Surveyed on codex-cli 0.166.0 (`live-check codex-picker` prints each footer): `enter select · esc back` under `/new`, `/model`, `/skills`, `/permissions` and `/theme`; `space toggle · enter save · esc save/close` under `/experimental`; `enter resume   esc exit   ^c exit …` above one more hint line under `/resume`. Round 1 (validator's note 10): the first reading required the row to start with `enter`, so `/experimental` was missed and a delivery answered it. An open composer ends with `? for shortcuts`, its status line or `⚠ 1 warning · f2 to view` (pairs, none an `esc` action), or `esc again to edit previous message` (one pair). A running turn's `esc to interrupt` sits above the composer, never at the bottom. So neither a quoted hint in the transcript nor a busy codex reads as a picker.
- **The hold is one more occupied fact** (`strict_occupied`, beside #38's start and #77's not-running): a window whose picker is open holds every line, queue or steer, through the one release rule (`may_release`). Nothing is typed to close the picker: it is the person's, and Escape is theirs to press. A screen that cannot be read counts as a menu (round 2, reviewer's R1): #77 shows only that the CLI process runs, not that no menu is up, so a line is released only by a capture that reads the composer.
- **The release.** A picker closes with no hook, so besides the usual triggers (the next delivery, the feed read, a turn's end) the capture tick checks the windows this hold kept (`delivery::picker_hold::release`, every 20 s) and flushes those whose picker has closed. It flushes nothing else, so no other held line is released by a timer. Past `HOLD_MAX_SECS` the sender is told once that the agent has not returned to its prompt, as for any strict hold.
- **Only codex** (`Backend::picker_holds_delivery`). kiro's picker reading is a phrase, measured only as a `/command`'s guard, and pi's was not measured for a delivery, so theirs type as before. The codex reading also gives a codex `/command` that carries `@` the one-read Escape guard (`send_into_locked`) when that screen shows; codex's `@` popup itself was not measured.
- **Limits.** One read at the delivery: a picker opened in the instant after it is not seen. A person who types into the composer by hand (a half-typed `/model`) is not a picker, and a line typed then joins their text, as on every backend.
- **Pinned by** `server::picker_hold_tests` (real tmux, a fake codex painting the measured screens, whose picker takes a digit: red without the hold, the line answered the picker as `PICKED:2`; and with only the capture failing, the line stays held through the menu's close and is typed once after a capture reads the composer), `picker_hold::tests::an_unread_screen_holds_and_only_a_read_without_a_menu_releases`, `codex::tests::a_picker_is_read_by_its_bottom_key_hints_and_a_composer_is_not` (the captured screens, `/experimental` and a busy codex with a queued line among them, and a status line titled `esc back` beside `esc again …` with the warning footer), and the live check above, for `/new` and `/experimental` (the menu stays open and no worktree appears while the line is held; after Escape the line is typed once and answered).

### A `/command` can wait for the agent's idle edge (`--when-idle`, board #45, 2026-11-06)

Incidents: 2026-11-05 07:38, a `/clear` sent to a busy agent landed queued in its composer and an assignment started work before it; 2026-11-06 06:25, the agent read idle, but an automatic delivery had just been typed and started a turn the hooks had not reported yet, and the `/clear` queued behind the next brief. Both times a person recalled it with Up and Backspace. Looking at the pane first cannot fix this: another delivery can start a turn between the look and the command. `tmm send "@x /clear" --when-idle` (`hub_command` with `when_idle: true`, login cap `command_when_idle`) puts the decision on the server, in the one deliveries queue.

- **One queue, one order.** The command is a HELD row (#257's table, `deliveries.verbatim`, v36), so its place is its id: it waits for every line held before it (and the turns they open), and every line sent after it waits behind it (`deliver_gated` already holds a line behind any held row). Lines in front of it are packed into a combined prompt only up to it (`flush_locked`); the command is never combined, never stamped and never given `＠` (`type_verbatim`, through `send_into_locked` and its picker guard).
- **Typed only at the idle edge, by facts** (`command_idle`): the window owes no final reply (board #67, ruling 67-2: the end hook writes the end fact, then posts the reply, then flushes; a competing flush between the two, the feed read's `flush_idle` or the capture tick, typed a held command before the reply was in the room, measured red on bdeb9994 by `a_held_command_is_not_typed_between_the_end_fact_and_the_final_reply`. The owed reply is DERIVED from the durable records (rulings 67-3 and 67-4, after an in-memory flag, then a separate meta row, could each be lost alone: the reviewer's and validator-2's P1s on 01bc54eb and 2044274c): the end's own activity row says it owes the room its reply (`telemetry::record_owing_end`, `via` = `owes-reply`, written in the same INSERT as the end fact), and the DISCHARGE is keyed by that END and written only by the post made for it (ruling 67-6: a per-window slot was overwritten by a later provider notice, measured by validator-2): `RoomPoster::post_final` takes the end row (`end: Option<i64>`), and for `Some(end)` the reply's room row (id `reply-<end row>`, `delivery::reply_id`) and the end row's `via` → `replied` are ONE transaction (`rooms::post_routed_discharging`, `Store::hub_append_discharging`); a notice passes `None` and discharges nothing. `reply_owed` reads only the latest end's own row and never the transcript, because `hub_msg_purge` and the archive remove room rows by design (ruling 67-5: a barrier read from the room row stayed owed for ever after a purge, measured by validator-2). An owing end is a REQUIRED write: it is recorded under the numbered scope, so a failed INSERT publishes nothing in memory either (the turn stays busy, no end commands run) and the envelope is kept for a retry (`Retain`); a failed post keeps the end's tail owed and its envelope in the inbox for every producer (`consume_owing`), and the producer's later envelopes wait behind it, counted with the oldest's wait and reason in the gateway's minute summary (`agent_notifications/inbox_notes.rs`); a restart reads the same rows and the replayed envelope posts; a reply with no poster installed is owed, never acknowledged unposted, and the gateway installs the poster before the hook consumer runs; a post that keeps failing keeps the command WAITING, listed and cancellable (`tmm send --cancel`), never typed by a timeout; an unreadable store counts as owed. Rows (`delivery/when_idle.rs`, the durable log on): a competing flush inside the post; only the reply's room row fails once; only the end row fails once (a SQLite trigger; the turn stays busy); a reply purged after it was posted (still discharged); a provider notice posted after an end's reply (that end stays discharged); a restart between the fact and the post (`crash_at("after_end")`, a new hub, the start flush); a reply with no poster installed; an end with no reply, which releases. Each failing case ends with exactly one room reply, then one command), the turn is known and not busy (`turn_busy`, from turn edges, never pane activity), no line typed into the window still owes its echo (`in_flight_row`, #281: the 06:25 case), the window is not starting (#38) or held by a restore (#422), and a CLI that loses typed text is ready (#404). `HOLD_MAX_SECS` never releases it: typing a reset into a running turn IS the incident. The decision is made under the window lock and the turn-fact lock in the same step as the typing, ONE rule for every release path (`release_command`): the window lock, then the turn-fact lock, each taken once around the idle decision and the keys, and nothing inside retakes either. A caller in the delivery decision passes the turn-fact guard it holds; a flush trigger, which holds none, has it taken there; the command's receipt is recorded under that same guard (`record_command_delivery_held`). Round 1 (validator-2, 2026-11-06 15:25 and 15:27): the receipt path took the turn-fact lock a second time, so an idle `/goal <args>` (the one command with a declared echo, on claude, kiro, kimi and omp) deadlocked the window and every hook; and the flush path released a command under the window lock alone, so a prompt edge could land between "idle" and the keys. Pinned by `an_idle_goal_with_a_receipt_is_typed_without_a_deadlock` (each of the four on a thread with a 5 s deadline: it timed out on `616380cf`) and the 07:38 test, whose release through `flush_at` must type under the turn-fact lock (negative control: an unrelated mutex in its place turns it red). So an idle agent gets it at once (`sent`), and a busy one gets it at the end of its turn, from the existing triggers (the stop edge, the next delivery, the feed read, the server start, #38's ready edge).
- **The lines behind a reset wait for its EFFECT, never a timer** (orchestrator's ruling, 14:05). A command whose backend declares an effect (`Backend::command_effect`) keeps its row, marked typed before its keys go in, until the CLI reports it; one without is retired once typed, and the lines behind it go at the next trigger, never in the same flush. Measured 2026-11-06 on Claude Code 2.1.319 and codex-cli 0.166.0 (scratch gateway, a hook-payload spy): with the door's 200 ms beat a line typed right after `/clear` landed intact in the new conversation on both, one run each; with no beat claude left the command and the line merged in its composer and codex lost the line's first character. So the margin is a race, and the effect is the rule:

  | backend | command | effect | seen by |
  |---|---|---|---|
  | claude | `/clear` | `SessionStart {source: clear}`, ~0.3 s after the Enter | the hook path (`command_session_started`) |
  | claude | `/compact` | `SessionStart {source: compact}` when compaction ends | the hook path |
  | codex | `/clear` | a new newest thread-writer lock, ~0.3 s; no hook until the next prompt | the capture tick (`check_command_effects`, `Backend::current_thread`) |
  | codex | `/new` | the same lock rule | the capture tick |
  | codex | `/compact` | `SessionStart {source: compact}` when compaction ends (the thread is kept) | the hook path |
  | any other | — | none measured: nothing waits | — |

  A sub-agent's own `SessionStart` is never the window's. A line typed during `/compact` is queued by both CLIs and runs after it, so the order holds there too.

  **Only THIS command's effect counts** (round 2, reviewer's P1s on `7f5a34ec`, orchestrator's rule). A `SessionStart` retires the command only if its `source` is the one the reset produces (`CommandEffect::SessionStart("clear")` / `("compact")`, declared beside each measurement), and it was PRODUCED strictly after the command was typed, both to the nanosecond. The produced time is the notify helper's own clock, taken as its FIRST step (round 3, validator's P1 on `c6ef4556`: a stamp taken at publish came after the bounded tmux probe, which can hold the helper for a second or more, so an older `/clear` hook paused there was stamped later than a newer `/clear` typed meanwhile and released its brief; measured with validator's `clock-probe`). It is written into the inbox file name as `<secs>.<9 digits>` (GNU `date +%s.%N`; read by `produced_ns` into `InboxEnvelope::produced`), never the time it was consumed. The typing time is taken just before the keys go in, on the same host clock (`when_idle::typed_at`). `startup`, `resume`, the other reset's source, no source, an earlier or simultaneous production, an old-format whole-second name, or a gateway restarted since the typing (no typing time) all leave the gate intact; the timeout notice applies. Reviewer 16:16: whole seconds let a prior `/clear`'s hook at S+0.1 count for a `/clear` typed at S+0.5. Incident (reviewer's source finding): a waiting `/compact` survived a restart, readiness released it, and the new CLI's `SessionStart {startup}`, published at its start but consumed only after the release, retired it, so the brief was typed during the compaction. A codex `NewThread` effect needs a KNOWN thread before the typing and a different known thread now. `pane_thread` answers `None` for unreadable as for absent, and an unknown baseline used to let any thread readable later pass for a reset (reviewer's second P1). With no known baseline the gate waits for the notice and a cancel. A host whose `date` has no `%N` writes whole seconds, so there no reset is ever proven, and the notice and a cancel end the wait. The helper still runs no program but `tmux` (`the_hook_helper_never_opens_a_network_connection`). Pinned by `the_lines_behind_a_reset_wait_for_its_effect_and_a_missing_one_is_said_once` (`startup`, `compact` and no source keep it; so do a `clear` 0.4 s before the typing, one at the very nanosecond, and an undated one; a `clear` after the typing releases it), `a_delayed_startup_after_a_restart_does_not_release_a_compact`, `a_codex_reset_with_no_known_thread_before_never_takes_effect`, the real-inbox `a_session_start_is_the_effect_a_typed_reset_waits_for` (helper-shaped names: a prior `clear` at S+0.1 after a typing at S+0.5 and an old-format name both keep it, one at S+0.8 releases it), `inbox_is_consumed_in_the_order_the_hooks_wrote_it` (nanosecond names sort within their second; `produced_ns` reads both shapes) and the real helper run (`helper_against_fake_tmux`: its name carries nanoseconds, and `a_hung_tmux_does_not_hold_the_helper_and_leaves_no_probe_behind` pins that a probe held for a second still stamps within 300 ms of the spawn; on `c6ef4556` it stamped 1006 ms after). Negative controls: on `7f5a34ec` the inbox and unknown-baseline tests fail; accepting any produced time, or comparing whole seconds, turns the effect and inbox tests red.
- **No effect within the start timeout: said once, never typed.** Past the backend's own #38 timeout (`command_effect_timeout`) the room gets ONE line under the command's sender, `[tmm] /clear → x has not taken effect after N s; the lines behind it stay held — cancel: tmm send --cancel <id>`, and the lines stay held. A codex `/new` always ends here on 0.166.0, because its picker waits for a person: answer it in the pane (Enter for option 1), or cancel. Answering the picker automatically is a separate decision, not part of #45. The thread a codex command ran before is kept in memory, so after a gateway restart its effect cannot be compared, and its lines wait for the notice.
- **Said in the room.** At acceptance, one line under the sender: `[tmm] /clear → x` for a window typed at once, `[tmm] /clear → x waits for its turn to end` for one held (`a, b wait for their turns to end` for several). When a held one is typed: `[tmm] /clear → x (its turn ended)`, under the same sender (read from the acceptance line's id).
- **Not for an app-run command.** dsh's `/model`, `/effort` and `/new` are run by the app, not typed (#411), so `when_idle` refuses them for that window.
- **Restart, stop, remove, interrupt, cancel** (AC2; `end_held_commands`, each end said once in the room under the sender). A RESTART keeps a waiting command: it is typed at the new CLI's idle edge, after #38's ready edge. A restart ends a TYPED one whose effect has not come, because the CLI it was typed into is gone, so its effect never will; it is not typed again (`… was restarted before it took effect; it is not typed again`). A STOP ends every held command (`… was not typed: x was stopped`, or `… stopped before it took effect`), so no reset left waiting can erase whatever the agent is given next (reviewer's retro on #45). REMOVING the agent drops the held rows with the window's other held lines in the remove's own call, said `undelivered (the agent was removed)` (#116, `delivery::forget_removed`). An INTERRUPT drops it with the held lines (#257 decision 1). `tmm send --cancel <id>` ends a waiting or a typed one (tmm-cli.md § `--when-idle`). In every case the lines behind it stay held and are offered at the next trigger. Pinned by `a_restart_keeps_a_waiting_command_and_a_stop_or_interrupt_ends_it`; negative control: without `end_held_commands` a typed reset survives the restart and keeps holding the brief.
- **Pinned by** `delivery::when_idle::tests` (the module that holds this mechanism, `projects/delivery/when_idle.rs`): `a_command_for_a_busy_agent_waits_for_its_turn_end_and_goes_alone_before_later_lines` (07:38: nothing into the running turn, not by the overdue rule; the brief behind it), `a_command_waits_out_a_turn_a_delivery_just_started_and_the_next_brief_waits_behind_it` (06:25), `a_command_for_an_idle_agent_is_typed_at_once`, `a_command_keeps_its_place_among_held_lines_and_is_never_combined`, `the_lines_behind_a_reset_wait_for_its_effect_and_a_missing_one_is_said_once`, `a_codex_reset_takes_effect_when_its_thread_changes`, `a_restart_keeps_a_waiting_command_and_a_stop_or_interrupt_ends_it`; `hub_rpc::tests::a_when_idle_command_waits_for_the_turn_end_and_is_said_twice` (real tmux: the room lines, an idle agent at once, dsh refused); `agent_notifications::tests::a_session_start_is_the_effect_a_typed_reset_waits_for` (the real inbox). Negative controls, each run: no in-flight check (06:25 red), lines packed past the command (the queue test red), the idle check skipped (both incident tests red), no effect declared (the effect test red), any thread counted as new (the codex test red), the hook's call removed (the inbox test red).

### An address starts a word (board #248, 2026-09-27)

Validator found during #242 that the server split a body on every `@`, so `mail me at a@bob` typed into bob's pane, and `a@bob.dev` addressed a window named `bob.dev`. The other edge was broken too: the address ran to the next whitespace, so `(@bob)`, `@bob，` and `@bob。` named nobody. The room holds real cases of both: 85 `@` right after an ASCII letter or digit (emails, `pkg@2.4.0`), and about 20 names followed by full-width punctuation or markdown.

`address::mention_names` (a leaf module, so the phone's server and `tmm` compile it too) is now the one server reading, used by `deliver_mentions`, the stored `to` and `tmm send`'s recipient check. The client's `mentionTokens` mirrors it in code points with Rust's own classes (`\p{Alphabetic}` or `\p{N}`, which is what `char::is_alphanumeric` means; `\p{L}` missed combining vowel signs such as Devanagari's, and a fixed two-unit slice split a non-BMP letter after `.`, both found by validator). There is ONE case table: `hub.test.ts` "mentionTokens reads an address…" reads the rows of `address.rs` `an_address_must_start_a_word` out of the Rust file, so a case added on one side runs on both. Both edges come from ONE definition of a name character, `address::name_char`, which `valid_name` also builds names from (orchestrator, #248), so a name can never hold a character the parser would cut:

- The `@` must start a word: at the start of the body, or after anything that is not an email/host character (ASCII letter or digit, `_ . -`). `(@bob)`, `"@bob"`, `/@bob` and a CJK character right before it (`请@bob`, which the owner writes) are all addresses.
- The address is the run of name characters after it (letters and digits of any script, `-`, `_`), so any trailing punctuation ends it. A run followed by `.` plus a name character, or by another `@`, is a host or an address, not a name (`@bob.dev`, `@a@b`).

A CJK word glued to the name (`@bob看看`) still reads as one run, because CJK characters are letters; that stays as before. Pinned on the delivery path by `an_in_word_at_delivers_to_nobody_but_a_bracketed_address_does` (real tmux, `hub_post`). `every_valid_name_is_addressable_whole` pins the one-definition claim: every name `valid_name` accepts reads back whole from `(@name` plus any punctuation. Negative controls: without the word-start check both Rust tests and the client table fail; letting `name_char` admit `.` fails the table and the one-definition test; the client with `\p{L}`, or with the old two-unit slice, fails the shared table.

### `@` completion rides the `/` palette (board #242, 2026-09-27)

Owner: "输入“@”，可以提示我 @ 某一个 Agent 的候选项". `mentionPalette`
(`hub.ts`, pure and tested) returns the same `Palette` shape as
`commandPalette`, so the popover, the arrow/Tab/Enter/tap keys, Escape and
the back layer are the existing ones; there is no second list. It
completes only the LAST token, and only an `@` at the start or after
whitespace: an `@` inside a word (`me@b`, an email address) does not open
the list. Since #248 delivery reads an address by the same word-start
rule (see "An address starts a word" below). The
candidates are exactly what delivery reaches: the room's
managed agents (hint: backend) and `all`. Team names are not offered: a
body `@team` names no window and reaches nobody; a team is addressed by
its tab (orchestrator, #242). A query that already equals the only
remaining candidate offers nothing (since #398 by the composer's one rule,
`offeredPalette`), so Enter after a finished `@bob`
sends instead of re-completing. A slash-command line (the same
`slashCommand` test `send()` uses, with or without a leading `@name`)
offers no names, because it is typed verbatim through `hub_command` and a
name inside it reaches nobody (validator, #242: `/compact @b` offered
`@bob`).

### `#` completion rides the same palette (board #340, 2026-10-15)

Owner: "增加一个（#）的规则吧 井号可以去引用我 board 的信息". `issuePalette`
(`hub.ts`, pure and tested) is a third source chained into the composer's
ONE `palette` value, after `/` and `@`: same `Palette` shape, popover, keys,
Escape and back layer (pinned by `Composer.source.test.ts` "/, @ and # are
ONE palette"). It reads the last token like a mention (`issueQuery`): a `#`
at the start or after whitespace, then letters, digits, `_` or `-`, so
`page#3`, `##` and a slash-command line (typed verbatim, the command
palette's) open nothing. The candidates are this project's issues
(`hub_board_list`, the existing read; no new RPC; its light view in pages
since #269, hub-feed.md § The chat page reads the board's light list): matched with
`fuzzyRank` on the number and on the name (`board.ts` `issueRef`: the title,
else a body excerpt, which is also the hint); an exact number first, then
the better match, open (not `done`) before done, newest first. Accepting
inserts `#<id>` and a space — no title, no body: the delivered text is
exactly what was typed, and an agent reads the issue with
`tmm board show <id>` (orchestrator's ruling, #340). A query that already
is the one remaining candidate offers nothing (since #398 by the
composer's one rule, `offeredPalette`), so Enter sends.

The list is Hub's, kept per project (`issueBoards`), and is READ ONLY WHEN
NEEDED, never on a poll: each time a `#` query is entered in a room (the
composer's `onissues(room)`, keyed by the room as well as the entry, so a
restored `#` draft in another room reads THAT room, and typing on inside the
query reads nothing more; reviewer P2-B on 0d48bdda), and when a message
names an id above the board's newest (see hub-feed.md "A `#<id>` in a bubble
is a door to that issue", which also says what is kept apart: the last
successful snapshot, the reads, the triggers). A room nobody references
reads no board. A failed read keeps the last snapshot.

### Enter accepts only a change; a finished item sends (board #398, 2026-10-16)

Owner (screenshot: `/model claude-opus-5.5`, caret at the end, the list
still showing `claude-opus-5.5 · model`): "按 tab 补全了一个，这时这个命令后边还
没有空格，按回车就发不上去，要这时也能够按回车". The cause, read in code and
in the composer: the argument stage of `commandPalette` keeps offering an
argument that is already typed whole, the composer's Enter accepted
whatever item was selected, and accepting rewrote the text to itself (an
argument takes no trailing space), so Enter did nothing. The `@` and `#`
sources hid the same shape with their own "the query is the one candidate"
checks; the slash sources had none.

**The rule** (orchestrator, #398): Enter accepts the selected item only
when accepting CHANGES the text; otherwise it falls through to what Enter
does with no list (it sends on a desktop; on the phone it is the newline,
and Send is tapped). Tab always completes, Escape always closes, a tap
always accepts. `acceptChanges` (`hub.ts`, pure) is the ONE reading, for
every source: the selected token differs from what is typed (a longer
completion, another case) is a change; so is an item that opens a list of
its own, which is how a typed `/model` still gains its space and its
argument list on Enter. A token already typed whose acceptance adds only
the separating space (`/compact`, `@bob`, `#340`) or nothing at all (a final
argument) is not.

**"Opens a list" is the command's DECLARATION** (review P1-A on 1b9af621,
orchestrator): `commandPalette` marks a command item `opens` when its table
row declares arguments (fixed `args`, or `dynamic` values that are
fetched), never by asking whether a list for the accepted text would show
now. The first version asked exactly that, and grok's `/model` (fetched
model ids only, no fixed arguments) failed cold: before the models arrived
there was no list for `/model `, so the typed `/model` read as "changes
nothing", its list closed, Enter sent a bare `/model`, and the fetch, which
waited for a list to show, never started. The fetch now reads the
declaration too (`wantsFetchedArgs`: a slash-command line of a backend whose
table declares fetched values, and no cache yet), so it does not depend on
a list that needs it. A failed fetch is asked again by the next keystroke,
as before.

**A list whose one item changes nothing is closed** (`offeredPalette`, the
same rule): a finished `/model claude-opus-5.5`, `/compact`, `@bob` or
`#340` shows no list, so nothing on screen suggests Enter would do
something else. It replaced the `@` and `#` sources' own checks (one
mechanism for one job). A list with more items stays (a typed `@bob` with
`@bobby` offered), and Enter on the typed one sends.

**An exact match ranks first** (`fuzzyPick`, orchestrator, #398): a
candidate that IS the query leads its list, before the prefix tier, the way
the `#` list already put an exact number first. With `claude-opus-5.5`
listed before `claude-opus-5`, a typed `claude-opus-5` was a prefix of both
and the longer one led, so Enter replaced what was typed. The same spelling
leads another case of it, which leads the tiers (review P2-B: `Bob` and
`bob` are two valid names and delivery tells them apart, so a typed `@bob`
must not become `@Bob` because it was listed first; with no same spelling,
`Claude-Opus-5` still finds `claude-opus-5` first, and accepting it is a
change). Without an exact match the tiers and the table order are
unchanged.

Pinned by `hub.test.ts` "one rule for every palette" (each stage's change
and no-change case, a different case is a change, exact-first in commands
and mentions, the same spelling before another case, a cold grok `/model`
and `wantsFetchedArgs`) and four `Hub.mount.test.ts` cases (#398). A cold
grok `/model` with the fetch held: the list stays, the fetch is asked, Enter
takes the argument level and sends nothing; a failed fetch sends nothing
and the next keystroke asks again; once the models arrive the argument list
completes and the finished argument sends. An answer WITHOUT models is a
failure too, never a cached empty list (2026-11-04: before a deploy fixed
the server's kiro catalogue, the composer kept kiro's empty answer for the
page's life, so `/model ` offered nothing until a reload), and one request
per backend runs at a time, so typing while it is out asks nothing more
("an answer without models is asked again by the next keystroke"). With `Bob` listed before `bob`,
a typed `@bob` sends `@bob`, and a typed `test-model` with `Test-Model`
listed first sends `test-model`. On the desktop a
partial argument is completed and not sent; the completed argument, then
Enter, sends it; Tab then Enter sends for a slash argument, a slash command
and a mention; a typed `/model` opens its argument list; an IME
composition's Enter neither sends nor accepts; ArrowDown to the longer item
makes Enter accept it. On the phone (a hardware keyboard sends the same
events): Tab and a partial's Enter complete, a finished item's Enter is the
newline and does not rewrite it, and Send sends.

### The `/` palette is transcribed, not invented

`KIRO_COMMANDS` (`hub.ts`) carries kiro-cli's own names/descriptions/sub-commands copied from its TUI table — a made-up command looks authoritative in the list and then does nothing in the pane — minus cloud-only/hidden entries, with `/quit` last.

**Only commands that DO something are offered**: kiro's `inputType: "panel"` ones (plus those that open $EDITOR or a recorder) would park the agent inside a view nobody here can see or dismiss, so `/tools`, `/help`, `/mcp`, `/context`, `/code`… carry `view: true` — they stay in the table WITH the reason and `OFFERED_COMMANDS` filters them out (owner, 2026-08-19); re-enabling one is deleting a flag. Ten remain, and `/agent` offers only `swap` because create/edit open an editor.

**dsh has no commands of its own, so its palette is the APP's** (board #411, owner 2026-10-17: "应该支持一些slash command 比如切换模型之类的"). dsh-headless has no slash commands (`dsh-commands`, `dsh-command-compact` and `dsh-command-goal` serve its UI clients), so a `/word` typed into a dsh pane is a task string for the model. Non-negotiable 12 says a `/command` goes verbatim to the CLI; this is the honest exception, declared per backend: `Backend::app_command(name, args)` (in `backends/dsh.rs`) returns the command the APP runs for that backend, `None` for everything else, which is typed verbatim exactly as before. Today only dsh has any. `DSH_COMMANDS` offers exactly those three (a test reads `backends/dsh.rs` and compares the names, the effort levels and the model ids):

| command | what happens | applies |
|---|---|---|
| `/model <id>` | the agent's registry definition gets the model; the id has the syntax the shared validation door demands of every dsh model (`models::validate` → `Backend::model_id_error`: one token of letters, digits and `._:/-`, at most 100), so the editor, `tmm registry save`, a team member and `/model` agree; the palette offers the two ids the route's catalog lists, `deepseek-flash` and `deepseek-v4-pro`, but any id is accepted ("the model id passes through to the wire") | the NEXT turn |
| `/effort off\|low\|high\|max` | the definition gets the effort (the deepseek-official route's levels; anything else is refused naming them) | the NEXT turn |
| `/new` | the next line starts a new conversation. The command's ONLY write is the request, `<home>/dsh/tmm/new`; the managed shell owns everything after it: when it starts the next turn it consumes the request, deletes the recorded session and starts without `--session-id` (whatever session is recorded or a restart handed back as `TMM_DSH_SESSION`), so it holds across a restart, and a command can never delete a session id the shell has already replaced; the plugin's later session write records the FRESH conversation. **Refused while a turn runs** ("wait for it to end, then send /new again"): the running turn's plugin records its session when its first event arrives, which could land after the command and be taken for the new conversation, so refusing removes that race instead of racing it. The old session stays on disk | the next line |

`hub_command` does NOT type these. `Backend::app_command` parses the arguments (a usage error is refused to the caller with nothing changed), `projects::live_config::run` executes the meaning. **The model and the effort are saved FIELD-SPECIFICALLY** (`registry_set_model_effort` reads the current row in the section that writes it), so a concurrent `/model` and `/effort`, or an editor save of the skills, MCP or system text between a snapshot and the write, cannot be undone by a stale whole-object save. The save projects the definition into the running homes (below). The room records the usual `[tmm] /model deepseek-v4-pro → name` line, with `(other windows not updated: …)` when a window of the same definition could not be.

**The projection is reported, never assumed.** Every dsh turn is a fresh process that reads the profile, so a saved definition reaches a RUNNING dsh window by re-rendering the profile's patch layer in its home (`Backend::write_live_config`, `live_config::rerender_all`), in `registry_save` and `teams_save` themselves: the Agents editor, `tmm registry save` and the commands are one path. What a projection came to is one of applied, already-current, not-applicable (another backend), unknown (a dsh home whose recipe cannot be read, or that was never rendered: what it runs is not known) or failed; nothing is inferred from the absence of an error. Every home that is unknown or failed is returned in the save's answer as `unapplied: [{project, window, definition, team, bases, kind, error}]` (`kind` is `failed` or `unknown`) (a failure of discovery, a project that cannot be listed or an agents directory that cannot be read, has an empty `window` and is a failure, never an empty list). It is scoped by ONE rule, `live_config::affected`, which reads a window's PROVENANCE (its `Lineage`: the registry definitions its LIVE-published fields derive from — the model, the effort and, since #412, the MCP list — with which a team member inherits rather than overrides; a member derived from a base always takes the base's MCP list, `teams::member_def` has no MCP override; and its team path), never the display label: a whole-definition save reaches the windows that follow the definition and the team members that inherit ANY of those fields from it (a member overriding both model and effort still inherits its MCP rows, so a failed write there is that save's, `an_mcp_only_save_reports_a_failed_member_that_overrides_model_and_effort`), and a `/model` or `/effort` only those inheriting that field (an overridden field is the member's own, so it is not that change's); skills are not live-published (their links are the render's, applied at restart); a change to a CENTRAL MCP definition (`mcp_save`) is not projected either — a home picks it up at its definition's next save or at restart; a team save reaches the members under that team's path (sub-teams included); and a home that cannot be placed at all (an unreadable recipe, a failed discovery, a team or member that cannot be resolved) cannot be ruled out, so every change says it. The lineage is read from the SAME member the effective definition resolved (no second expansion), and a failed resolution is `unresolved`, which is not the same as an inline member with no registry base (that one is known to derive from none, so a definition change does not concern it). An unrelated definition's or team's failed home is not attributed, a genuinely affected inheriting member never disappears, and two projects with a window of the same name are told apart by `project`. The same list serves the definition save, the team save and the slash command (the command names the OTHER affected homes beside its own). `/new` is not under this filter: it is a per-home marker write, confirmed by its own home only. The definition stays saved (no rollback of a newer declaration). The Agents editor names each such window (and its project) in an alert on the page it returns to; a failed write says the agents still use the old settings, a home whose state could not be confirmed says "application not confirmed" (no claim of an old model, and a discovery error is not counted as an agent); `tmm registry save` and `tmm teams save` print them on stderr after the saved line, and a command for the window is judged by ITS OWN home, confirmed after the save: anything but applied or already-current FAILS saying what is saved and that sending it again, or a restart, applies it: a failed write says the home "still runs the old one", an unconfirmed home says "application not confirmed". A command to `all` where one window took it and another did not answers `refused` and names the window on the room line (`not run for …`). Each window is projected under its recipe section (the one `refresh_agent` holds over resolve and render), from the definition as it is at that moment, so a restart or an older projection cannot finish after a newer one, and the patch file is replaced whole (`write_atomic`) so a turn starting meanwhile reads the old or the new document. Only the patch layer is written under a running agent; the plugin and privacy settings it carries are part of every projection.

**Whose definition a window follows** is `effective_def`'s rule, shared (`spawn::team_defining`): a solo agent, a uniquified `dsh-2`, and a runtime-JOINED solo agent (it has a `team` but no `member`) follow their own registry definition; only a team member and a fork of one take theirs from the team, and `/model` and `/effort` on those are refused with that reason (a team save re-renders them). **`/compact` is not offered**: `dsh-command-compact` calls `ctx.compaction.compactNow(agent, …)` with the running agent of a live process and answers "the agent is not idle" otherwise; a headless turn is one process that starts a model turn the moment it has a task, so there is no process to compact between turns and a plugin cannot call it from inside a run without racing the turn it is part of. dsh compacts under context pressure by itself. Nothing is faked. Pinned by `hub.test.ts` (the palette equals the Rust table), the `live_config` tests (the definition, the profile, the refusals, a failing write with partial application, an unconfirmable home, a failed discovery, project and definition scope, a team save and a base save reaching an inheriting and an overriding member, the section wait and the held field update, both observed rather than slept for, a joined solo agent), the AgentsPage mount test (the alert names window and project, the save is not undone, a failed write and an unconfirmed home are worded apart), `a_failed_inheriting_member_is_reported_by_its_base_and_an_unrelated_team_is_not` (a read-only inheriting member of a base, an overriding member and an unrelated failed team: a `/model` on the standalone window, a base save and a team save each report exactly their own), the `dsh.rs` tests (a fake dsh in a real managed zsh: the next turn reads the new patch with no relaunch; `/new` across a restart and a late-written session; a reader at publication), `hub_rpc` "a dsh agent's model, effort and new are run by the app, not typed", and, through the REAL dsh against a loopback stand-in for the Messages API, `a_rerendered_profile_changes_the_model_and_effort_on_the_wire_of_the_next_run`.

**The palette speaks the ADDRESSEE's dialect** (2026-08-22): `offeredCommands(backend)` picks the table by the explicit `@name`'s backend, else the recipient — `GROK_COMMANDS` (transcribed from grok 1.0.5's own docs; its `/model` completes inline since grok models enumerate) and `CODEX_COMMANDS` (transcribed live from codex 0.148.0's `/` popup; there `/model`/`/permissions`/`/review` are PICKERS = views, and `/delete` is flagged destructive, never offered); `@all` over a mixed roster gets none. `commandPalette()` (pure + tested) decides stage/items/replace-slice: `/` → commands, `/model ` → its values (fetched via `models_list` PER BACKEND, the same call the agent editor uses), and only the LAST token + FIRST argument are completed because what follows one is a path or free text. Matching is FUZZY in three strict tiers — prefix, substring, subsequence (`fuzzyRank`, pure + tested; stable table order within a tier), with a candidate that equals the query ahead of all three (#398) — so `/mdl` finds `/model` and `son` finds `claude-sonnet-4.5` (owner, 2026-08-24: "不一定从第一个字符开始匹配"), while Enter stays safe because a looser match never outranks a tighter one (`/co` still means `/compact`). The palette owns ↑↓/Tab/Enter while open (Enter only when accepting changes the text, #398), Escape dismisses until the text changes, hover and the keyboard cursor share ONE highlight. The composer SPEAKS READLINE: Ctrl-A/E/U/K/W/Y/D/H/T/F/B via `readlineEdit()` (pure + tested) — one kill buffer, consecutive kills accumulate (backward prepends), any other key breaks the chain, A/E are line-scoped, Ctrl-K at line end joins, empty-buffer Ctrl-Y is a handled no-op (Chromium's default is REDO), Ctrl-C/V/X/Z fall through to the browser; the caret is set after Svelte writes the value back. A command-shaped draft STYLES the composer (accent-tinted capsule, tool-lane monospace) via `composerIsCmd`, which mirrors send()'s branch exactly; the measuring mirror flips font with the input in ONE rule, and `growComposer` re-measures on the flip (a font change rewraps).

**Every backend has a table since board #243** (owner, 2026-09-27: "斜杠命令…对于 claude Code 好像还不太支持，包括其他的也检查一下"). Measured in a throwaway project on this host with the composer's own door: a `hub_command` RPC typed each line into a real managed pane, and the pane was read back.

| backend (version) | delivery check | table |
|---|---|---|
| kiro-cli 2.22.1 | `/effort medium` → footer `high`→`medium` | re-read: `/memories` `/goal` `/workflow` `/voice` gone; new panels (`/changelog`, `/sessions`, `/settings`, `/config`, `/editor`, `/transcript`) and kiro-internal `/spawn` recorded as views |
| Claude Code 2.1.283 | `/effort medium` → "Set effort level to medium" | new `CLAUDE_COMMANDS`: `/model <alias>` (default/opus/sonnet/haiku, each switched without the picker), `/effort <level>`, `/compact`, `/clear`, `/plan`, `/rename`, `/exit`; bundled skills that also list under `/` are left out |
| codex-cli 0.154.0 | `/status` → inline status box | re-read: `/agent` → `/agents` (view), `/pwd` offered |
| grok 1.0.13 | `/effort medium` → the CLI's own answer ("current model does not support reasoning effort") | re-read: `/always-approve` and `/memory` gone |
| omp 18.2.10 | `/session` → modal; `/plan` → "Plan mode enabled" | new `OMP_COMMANDS`: `/compact` `/new` `/clear` `/plan` `/retry` `/context` `/usage` `/exit`; `/model` and `/session` are modals, `/delete` destructive |
| Kimi Code 2.0.2 | `/usage` → inline usage box | new `KIMI_COMMANDS`: `/compact` `/new` `/plan` `/goal status…` `/title` `/status` `/usage` `/version` `/exit`; `/model` opens a picker even with an alias, `/effort` levels depend on the model (K3 on Bedrock: only "on"), `/undo` is not offered |

Delivery itself needed no change for any CLI. One launch fix came out of it: a fresh omp home opened omp's setup wizard, where every typed line landed, so `render_omp` sets `OMP_SKIP_SETUP=1` ([agents-overview.md](agents-overview.md)). Some commands are recorded as views because they break delivery rather than park the pane: grok `/multiline` swaps Enter, codex `/vim` turns typed text into keystrokes, and `/statusline` (claude, codex) or grok `/minimal` change the footer the vitals sniffer reads.

### One attachment pipeline for every editor (board #329, 2026-10-09)

The staging that lived in `Hub.svelte` — the generation and per-job guard (a record's epoch and the job's entry since #161, below), the failed chip, the 1568px webp/jpeg encode, the 32 MiB file cap (a chat-size policy since board #25, below), the `.tmm/uploads/` layout with its self-gitignore, the `[img:n]`/`[file:n]` token at the caret — is `hub/attachments.svelte.ts` (`createStager(host)`, one per editor; `attachPaste(e, stage)` is the paste rule, Office text first). Its chips are `hub/AttachStrip.svelte`; the composer's reply chip renders through its `lead` snippet. Hub owns a stager for the room and keeps its send transaction: snapshot the set, DETACH it (`stager.pending = []`, never `clear()`, which revokes the thumbs and bumps the generation), revoke on success, restore on failure. The Board's three editors use the same stager (board.md § Images). Moved verbatim with one fix: `remove()` escapes the token as `/[[\]]/g`; the old `/[[\\]]/g` was a character class plus a literal `]`, so it never escaped `[img:1]` and the remove regex deleted ONE character of the text instead of the token (validator reproduced: `look [img:1] here` → `look [mg:1] here`). `Composer.source.test.ts` pins that upload, encode, the 1568 ceiling and the paste rule exist only in that module.

### Attachments upload over HTTP; the 32 MiB cap is a chat-size policy (board #25, 2026-11-05)

The stager uploads through Files' one core, `uploadFile` (#23's HTTP channel, file-handling.md § One upload mechanism), so the transport no longer limits an attachment. The cap was "base64 over one RPC"; it is kept, at 32 MiB, as a CHAT-SIZE policy (orchestrator, 18:37): an attachment is a copy into `<ws>/.tmm/uploads`, which nothing prunes, and on 2026-11-05 this host's disk filled to 0 MB and killed builds and test runs. A larger file belongs in Files, in its own place, or the agent is pointed at its path, which the failed chip says (`hubAttachTooLarge`). Images are unaffected: they are downscaled to ≤1568px before upload.


### One stage pipeline: the chat stages over a record of its own (board #161, 2026-11-27)

Until #161 `attachments.svelte.ts` held two stage loops that did the same steps: the chat's
(component-owned, a generation counter bumped by `clear()`) and the Board's `targetStager` (a job
per file in a store record, #148). Now `createStager(host)` without a `target` builds a LOCAL record
for the message being written (`localRecord`: its staged set and an epoch, text through the host)
and runs `targetStager` over it. The chat loop, the generation family (`attachGen`, `jobGens`,
`waitingGens`, `put`'s gen) and the sequence counter (`resetSeq`) are gone. One difference is the
chat's on purpose (leader ruling 1): its send DETACHES the settled set without revoking thumbs or cancelling a job,
putting it back after a failed post (#25 round 2, `swap`). `clear()` resets the record: every job of
it is retired and its upload cancelled through the record's one departure (unchanged since #158).
What the merge changed, in two edge cases a person can see: the token number is derived from the
set (the highest plus one), so after removing the highest chip while others stay, the next is that
number again (the counter went on); two overlapping pastes keep their chips in stage order. And the
one change in REQUESTS, which a person does not see: a cleared chat job no longer sends the `.gitignore` recovery stat (the #148
round 3 defect class; the chat never had the fix). A cleared job also no longer encodes its next
image before stopping (local work). Pins: the chat retirement table in `attachments.mount.test.ts`
(the boundaries of #160's table, retired by `clear()`, plus a live control), and #160's AST pin,
whose allow-list stays exactly `ignoreSelf(`.

**The chat shows a file in flight as the board does** (board #182, owner 2026-12-03; it reverses #161's
D1 a, which kept the chat's record hiding entries in flight). `localRecord`'s `entries()` is the whole
list, so the chat's strip draws an uploading chip named after the file, with what it waits for, and its ✕
retires the job through the record's one departure: a waiting job leaves the line and never begins, a
running one aborts, the same trace as a `clear()` (the chat retirement table runs every row both ways).
With `entries()` the whole record on both hosts, `all()` was a second reader of the same list and is gone
(ruling 182-1). **A wait is said once, on the chip**: "Waiting for a transfer slot" or "Waiting for the
connection" (`waitingLabel`, AttachStrip); the attach button keeps its name, "Attach file", pending and
closed while a file is up, in the chat and the board's three editors alike, and the stager-wide `waiting`
getter (the button's old source) is gone. Send stays closed while any chip is uploading (`attaching`).

### An uploaded file's name is one the chat path carries (board #186, 2026-11-27)

Owner, 2026-11-27 16:54: "我上传的文件 比如md文档 好像文件名后缀都没保留呀". The file on disk kept its name
(`…/.tmm/uploads/<id>-不止显卡：一镜到底_3D_与_TTS_精修完整脚本.md`), but the message carries that path and the chat
path grammar (`core/path-grammar.ts`, #100) stops a path at CJK and fullwidth punctuation by design, so the
link and the one-click copy ended at `…/uploads/<id>-`, without the name or the extension. The fix is at the
DOOR, not in the grammar (#100's rule that glued prose stops at such punctuation stays): `uploadFilePath`
(`hub.ts`, the one name mapping for every chat and board attachment; an image is `<id>.<ext>` and has none)
maps every character the grammar cannot carry to `_`, one `_` per run (whitespace included, as before; leader
ruling 186-1 added the ASCII stops such as `( ) [ ] # !`, the same defect: `report (1).pdf` linked as
`…/<id>-report_`): what stays is the grammar's own two sets, `RUN_CHAR` (its ASCII run) and `WORD_CHAR`
(letters and digits of any script), exported by `path-grammar.ts` and imported by the door: one definition, so
the door cannot drift from the grammar (reviewer, ruling 186-1 amended); the reserved characters and separators
are still dropped first. A `_` never touches punctuation or the name's ends: the Feed's CJK-friendly emphasis
step (`markdown.ts` `OPEN_AFTER_CJK` / `CLOSE_BEFORE_CJK`, board 311) marks a `_` between a CJK character and
punctuation, and that mark cut the RENDERED link even where `findPaths` saw the path whole (validator, #186 note
17: `报告_终稿_.md` linked as `…/<id>-`). The name's budget is BYTES (ruling 186-3 B, validator notes 17 and 21):
`<id>-<name>` is at most `UPLOAD_NAME_BYTES` = 200 UTF-8 bytes, because a filesystem name is at most 255 bytes and
the upload's part file adds 43 (`.<name>.<32 hex>.tmm-part`); the name is trimmed from the FRONT by whole code
points, so the extension survives and an astral letter is never split. The old cut, 80 UTF-16 units, let a long
CJK name overflow (80 letters = 240 bytes plus the id: ENAMETOOLONG) and could leave a lone surrogate. `报告（终稿）.md` is stored as `<id>-报告_终稿.md`, `report (1).pdf` as
`<id>-report_1.pdf`; plain CJK names and names already in the grammar's set are unchanged. An uploaded file's name carries no address: the door keeps no `@` (ruling
186-4: the kept set is the grammar's `RUN_CHAR` minus `@`, or `WORD_CHAR`), because routing must not depend on
a name-tidying rule (validator, #186 note 29: `notes+_@alice+draft.txt` became an address to alice once the `_`
rule tidied it) and nobody names a file to address an agent. `@` becomes `_` like any other character the door
does not keep: `me@home.vcf` is stored as `<id>-me_home.vcf`, `notes+@alice+draft.txt` as
`<id>-notes+alice+draft.txt`; images are `<id>.<ext>` and unaffected. #482's guard against an attachment-borne
address stays in code as defence in depth. The chip keeps showing the original name; files already uploaded are not
renamed. Pins: `hub.test.ts` #186 rows (the names, `findPaths(attachmentBody(…))` and
`renderMarkdown(attachmentBody(…))`'s anchor whole for the door's names, no address from any uploaded name, the
byte budget with the upload and its part file written), `Hub.mount.test.ts` #482. The renderer cut for a TYPED path
of the same shape is #187.

### An attachment picked while the socket is down waits for the connection (board #184, 2026-11-27)

The stage's FIRST step is `whenOnline` (websocket-client.md § An RPC during a reconnect fails at once), and every
put passes the same wait to `uploadFile`, so a file picked after the picker sat open waits for the login instead of
failing with `upload failed: not connected`. While it waits, the job's entry is marked `waiting: 'connection'`
(the slot wait stays `true`, #134): the chip says "Waiting for the connection" (`waitingLabel`, one label for
both reasons; since #182 in the chat too, and only there, not on the attach button) and Send stays closed. Past
`ONLINE_WAIT_MS` (15 s) the entry fails as today. The stage's wait has its own signal, aborted once every job of
the stage has retired (a chip removed, a Discard, the chat's `clear()`), so a cancel during the wait sends nothing;
the #160 tables carry it as the row 'the connection logs in again' (board and chat), and a chat row asserts the
stage ends at the cancel, before any login. The AST pin's sites without a row are now two, each named with its
reason: the wait (the first step: the job is born live in the same task) and mkdir, which only microtasks
separate from the end of the wait (a retirement is a task: it lands during the wait, where the stage signal ends
it, or after mkdir started; removing that guard reddens nothing, measured). The await allow-list is unchanged. Residual window, not closed by a third door (reviewer, #184 note 3): a socket that dies
in the milliseconds between that first step and the stage's next RPCs (mkdir, the `.gitignore` stat) still fails
those at once, as before; the later puts wait again in `uploadFile`.

### A retired attachment's upload is cancelled (board #158, 2026-11-25)

Measured on main `e5f6b42d` (Chromium, a real gateway, the transfer limit at 1 so a second upload waits, the first one's PUT held): a removed board chip's waiting upload still began when the slot freed, a removed running one still committed, a Discard landed both, and a chat that left the room landed both; every one left its file in `.tmm/uploads`, referenced by nothing. The stager never passed a signal to `uploadFile`, which already cancels in both states. Now **every upload job owns one `AbortController`, passed as `uploadFile`'s signal, and it is aborted at the ONE place the job is retired**: in the chat, the record's one departure (`drop`, since #161), which a removed chip and `clear()` (the room change) both go through (until #182 a chat chip existed only once its file was up, so `clear()` was the chat's only retirement); in the board, the draft store's `drop()`, which every departure of an entry goes through (board.md § Uploads are the store's jobs). A waiting upload leaves the line and never begins its session, so the next job gets the slot; a running one aborts its request and calls `fs_upload_abort`, and the gateway unlinks the part (`upload.rs` `abort`; if that call is lost, the part expires after 10 minutes idle, or is swept at the next begin after a restart). The cancelled job's `UploadCancelled` lands in its own catch, which writes nothing. **Not cancelled, on purpose:** the uploads folder's own `.gitignore` (two bytes that every later job needs); an attachment whose upload already finished (there is no transfer left; removing it leaves its file, and collecting such files is not done); and a sent message or created issue (Send and Create are blocked while anything is attaching, so nothing is in flight then). Pinned by `attachments.mount.test.ts` (#158: a waiting and a running job cancelled by `clear()` with the real limiter; #182: the chat retirement table also by the chip's ✕, a finished one untouched; the source pin that the one `uploadFile` call carries the signal, every `put` names its job's signal and only the `.gitignore` passes none, and the one cancel place in each stager) and `Board.drafts-retire.mount.test.ts` (#158: waiting and running × remove and Discard × the new form, an issue's body and its note; the other chip of the same draft still lands; a settled chip is removed with no cancel).
### Pure composer decisions (board #117, 2026-09-09)

`hub-composer.ts` owns palette-backend selection, `ALL_TARGET`, attachment
token spelling and body substitution; #168 adds the pure busy-target
selector described above. The original helpers were closure-local calculations;
parameterizing them adds executing boundary tests without changing behavior.
The selector still requires a managed target, keeps unknown targets empty,
and offers a shared dialect only when the managed roster has exactly one.
Substitution replaces the first matching token, appends missing-token
references in attachment order, and retains `String.replace` semantics.
The existing command/mention/readline parsers and command tables stay in
`hub.ts`; Hub keeps `send()`, staging and both send gates. Board #133 moves
the view-owned state and DOM as described below.

The mounted Hub test holds a file upload unresolved, presses Enter and
observes no post; after upload it observes the complete addressed body.
Removing the actual `attaching` guard is the negative control. This proves
the event-to-send path, not native clipboard behavior or layout.

### Historical extraction characterization (board #133, 2026-09-09)

Before moving the view, the mounted Hub characterizes readline caret after
settling, kill-buffer and draft lifetime across rooms, palette focus, all
three delivery destinations, compact/Shift/IME Enter, the mixed button/key
interrupt pair and its 3-second expiry/disarm rules. Deferred RPC replies
cover overlapping upload generations, failed chips and post/command rollback
across a room switch. The existing upload/Enter and Back tests stay unchanged.
These execute the real handlers but do not simulate clipboard insertion or
layout. Chromium 152.0.7977.64 separately captures the real view at 1440x900
and 390x844, light/dark and reduced-motion spots: short and overflowing text,
command mirror font, measured recipient indent, both menus and file chips.

The receipt and recipient menu share the dashed `.note-dot` in
`hub-atoms.css`, beside their shared `.st` box. Its former scoped declaration
is relocated once, with the same two-class specificity and restricted parent
selectors, so extracting the Composer does not duplicate it or restyle
embedded Files/Terminal/Board content.

### Historical view ownership (board #133, 2026-09-09; superseded by #168)

`Composer.svelte` owns the capsule, textarea/mirror sizing, paste/key adapters,
palette/model cache, readline kill buffer, recipient popover and interrupt
arm/timer. It is unkeyed and lives as long as Hub: changing rooms does not
reset the kill buffer or model cache. Private CSS moves with its markup;
compact ancestor selectors cross the Svelte boundary at the same specificity.

Hub still owns the draft binding, recipient/preference writes, attachment
generation/jobs/pending set, staging, `send()` and every RPC. Composer receives
explicit state and commands, not a Hub store or feed/roster DOM references.
The named `caret`/`focus` methods replace staging's two textarea accesses;
the height intent retains the original parent tail behavior (the focus intent
was removed by board #303). Thumbnail
preview passes the original local object URL to Hub's existing Lightbox.

Composer registers only recipient/palette/interrupt with the existing fixed
Back registry and disposes those registrations on unmount. The capture-phase
listeners remain in Hub in their original order; their Composer portions
delegate to live child methods, not copied open flags. Parent recipient
selection still closes the picker and disarms synchronously. No browser
history listener, new dismissal mechanism or RPC race fix is part of this move.

Verification on Svelte 5.53.5 / Vite 6.4.1 / Node 22.23.2: seven moved
handlers and `send()` are AST-identical; staging/growth differ only by their
named boundary calls; all 73 moved CSS rule bodies match. Chromium
152.0.7977.64 produced 54 identical text/rect/computed-style signatures
across the six variants. The font-mirror negative control removed only the
mirror's command-font selector: its tail marker moved from (552.58, 849.5)
to (983.13, 809), failing the geometry assertion. The selector was restored.
The restored build passes that assertion again. Two additional desktop/compact
long-recipient signatures also match; real PNG paste stages a thumbnail whose
original local URL opens in the existing Lightbox in both layouts.

### Words beside a picture of the words: the text is the paste (2026-09-08)

The paste door's rule was "files win over co-riding text" (board #25) — right for a Finder/Explorer file copy, whose text is the file's own path, and for a screenshot, which has no text. It was wrong for the paste the owner met daily: PowerPoint (and Word, Excel, Keynote, Numbers, every browser) puts a **PNG rendering of the selection** on the clipboard beside `text/plain`/`text/html`, and the composer staged the picture and threw the words away ("从 ppt 上粘贴过来的文字，总是被粘贴为了一个图片"). `textIsThePaste(text, files)` (hub.ts, pure, tested) now decides before `preventDefault`: the text wins when it is non-empty AND every file is an image AND the text is not one token that is a URL, a path, or the name of one of the files. Every legitimate file paste fails that test — a screenshot carries no text, a file copy carries its own name/path, a web "Copy image" carries at most the image URL, and any non-image file (a pdf beside a caption) is a file paste whatever the text says. When the text wins the handler simply returns and the textarea's default insertion runs; the rendering is dropped, not staged — nobody wants a picture of a bullet list next to the bullet list. The HTML flavour is ignored on purpose: the composer is plain text and markdown, and Office HTML is a wall of styling.

### An attachment failure is a chip, never a console line

The staging pipeline (`stageFiles` — the `+` button and paste share it; the reference rule and the upload layout are in `hub-feed.md` §An image is a reference) used to `console.warn` an oversized file (`FILE_CAP`, 32 MB per RPC) or a failed upload and carry on, so the user could not tell what the message was about to carry (review, 2026-09-03). Now every failure is a `pending` entry like any other attachment — `failedAttachment(file, reason)`: no path, no token, no number, an `error` — rendered in the file chip's own clothes turned to the danger tone (`.pend-chip.err`: `--status-danger` ink + border + 8% wash, name + reason, tooltip with the whole reason, ✕ removes it). Three failures land there: too large (before any upload — with the hint to point the agent at the path instead), a per-file throw (the loop is per FILE now, so one bad file does not take the others down), and the uploads dir itself failing (every file of that job). A failed chip is not content (`sendable` counts only staged ones) and it BLOCKS send while it stands — `send()` returns and the button is disabled with `Remove the failed attachment first` — the same two-gate rule `attaching` follows, because a message that quietly left without the file it showed is the failure mode this exists to prevent. The staleness discipline holds: a throw comes out of an await, so the catch checks `stale()` before touching the room (as a guard, not a return, so the loop goes on); the source test pins one check per await unchanged, plus this test's own three chips and the two gates.

### Interrupt is a third verb, and only the pane can carry it

typing `Escape` into the agent's own pane (`hub_agent_interrupt` server-side so the UI and CLI share ONE implementation; `send_keys`, NAMED key — with `extended-keys on` tmux drops raw C0 bytes) is the only way to cancel a turn that is ALREADY running; a `tmm`/chat message is read between turns by definition, and stop/restart kill or bounce the process.

**The derived state is RESET FIRST, then the key is typed** (`telemetry::record_interrupt`: `end = ("completed", now)`, `ask` and the explicit claim cleared → `derive` says `idle` immediately), and the order is the whole point (owner, 2026-08-29): a turn cancelled from OUTSIDE has no edge of its own — no stop hook fires for it — so the newest fact would stay the `userPromptSubmit` that opened it and the card would read `running` for as long as the agent lived; and an interrupted agent usually gets something else to do within seconds, whose own turn re-derives `running`, so a reset racing that new turn is indistinguishable from no reset at all — an interrupt that looks like it never landed. Clearing `explicit` is part of it: a `blocked` claim from the dead turn outranks the end in `derive_from` when they share a second. So the Hub's agent action bar carries Watch / Interrupt / Stop, in rising order of consequence.

**The composer carries it too, behind two beats** (owner, 2026-08-24): with the box EMPTY the grey send button is still clickable — the first tap ARMS it ("send interrupt": amber, a caption pill naming the target since a phone has no hover) and the second fires; double Ctrl+C on the empty composer is the same arm/fire pair (with text present Ctrl+C stays the browser's copy, which `readlineEdit` deliberately falls through to).

**While the recipient is mid-turn the resting button says so**: a stop square inside a slowly circling arc (2.2s — a fast spin says "loading", this says "a turn is open"; accent on the resting grey, `prefers-reduced-motion` stills it), the glyph every chat product speaks — the armed state keeps the same glyph on the amber ground, because the earlier `zap` bolt read as nothing ("我看打断是闪电，看着好像不是那么容易理解", owner 2026-08-25). Busy means the hook-derived running/working/waiting/blocked of the recipient (any managed agent for `@all`); idle and failed show the plain grey arrow — an ended turn has nothing to interrupt. The interrupt reaches whoever the composer reaches — the recipient, or every managed agent for `@all`; an unaddressed room note arms nothing. Armed state stands down by itself: 3 s, typing, Escape, or switching projects. And the room now RECORDS the act — `hub_agent_interrupt` posts `[tmm] interrupted <name>` (the sys grammar already spoke it: amber, a turn cut short), so the feed shows what the app did ("发送 interrupt 的状态在消息列表里也要展示出来"); a real-tmux test pins window-survives + room-line.

### Historical composer motion (before #168)

Per [motion.md](motion.md). The recipient chip's arrow is ONE chevron in `.flip` — up while closed (the menu opens upward), turned down while open — never two glyphs swapped (principle 4, the owner's own example). `+@bob` fades in (`.appear`); attachment chips and thumbs pop in (`.appear-pop`; the list is keyed by `a.key`, but its three chip species sit under an `{#if}`, so there is no `animate:flip`); the interrupt caption rises (`.appear-rise`); the send glyph pops when the `{#if}` swaps arrow ↔ stop-square — unrelated glyphs may swap. The recipient menu and the `/` palette are placed popovers like every other (principle 8, wave 6): each wears `.pop-layer` with `bind:clientHeight` as its `.ready` gate and `--pop-origin: bottom left` — the corner touching the chip, since both open upward — so it is measured invisible, then grows from the chip on `--t-fast`; the height resets when the menu closes so every opening is measured (and animated) again, and the atom touches only opacity/transform/pointer-events, so their own `position: absolute; bottom: calc(100% + 6px)` placement is untouched and the rest state is `transform: none`. Exits are cuts. **Hover** (principle 16): resting on the recipient chip opens the one hover card with a sentence for the CURRENT destination in the three-destination model — `@name` types into one pane, `@all` into every managed pane, no recipient records only — with the body's `+@` extras as its note; the chip carries no native `title` any more. The composer's height is JS-measured per keystroke and never animated.
