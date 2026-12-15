# Hub — the conversation feed

The chat column of the Hub: bubble language, the single user-message anchor, layout mutations through the reading anchor, images, context menus, the sidebar order and per-project drafts. The composer is `hub-composer.md`; the page requirements are `../../requirements/pages/hub.md`.

## Rules and their reasons

### A sent `/command` is the sender's bubble, not a capsule (board #264, 2026-09-28)

The room stores a command the person sent as `[tmm] /goal args → kiro, dev`
(`hub_command`, unchanged, so old rooms render the same way). It used to be
rendered by `sysParts` as a centred lifecycle capsule holding the typed line as
ONE inline-code object on one line with an ellipsis, so a long `/goal` argument
was cut off, and the capsule sat apart from the conversation it was part of
(owner, 2026-09-28: "对于发 slash 指令模式，显示的效果还是很不好，不如直接还是气泡").
Now `sentCommand` recognises that line and `feedBlocks` makes it an outgoing
`msg` block, at every detail level: the same bubble as a chat line, its
recipients in the leading-mention dialect (`@kiro`; a fan-out lists each target
like a message does), the command name in the rendered inline-code dialect
(`.md code`), the arguments as plain wrapping text, never parsed as markdown (they are
data). A long command FOLDS like any long user message (owner, 2026-09-28
16:35: "这个消息怎么好像没有折叠，一个气泡就把我的手机屏幕占满了" — the first cut
never folded it): `foldedCommandArgs` runs the same budget and tail cut as
`elideTail` over the ARGUMENTS alone: the recipients and the name are never
counted or cut, so an argument-less command never folds (validator 16:49:
eight long recipients + `/compact` offered an Expand that changed nothing);
the arguments end in `……`, and the same unfold control shows them whole. It skips `elideTail`'s fence repair: a plain argument never
gains a ```. The block's `body` is what the person typed
(`@kiro /goal args`), so Copy and Raw read the command, not the room's marker; Copy leaves out the leading addresses like every message's Copy (`/goal args`, board #68).
Lifecycle lines (spawn, stop, restart, interrupt, board moves) keep the capsule;
the capsule's command costume (`.sys-cmd`) is deleted.

**Its echo is its receipt, never an INPUT row.** Measured 2026-09-28 on this
host with the composer's own door (`hub_command` into managed agents of a
scratch stack): most commands fire NO prompt hook on any backend (`/effort`,
`/status`, `/usage`); a command that becomes a turn (`/goal`) is echoed in each
CLI's own shape — kiro 2.22.1 `goal <args>` (slash stripped), Claude Code
2.1.283 `/goal <args>`, omp 18.2.10 and kimi 2.0.2 the arguments alone, codex
0.154.0 nothing (tool and stop only), grok 1.0.41 its own planner prompt ("You
are the Goal Plan Writer…"), which stays an INPUT row because it is not what was
typed. Each backend declares, PER COMMAND and only where a prompt hook was
measured, the shape of its echo (`Backend::command_echo`: today `/goal <args>`
on kiro, claude, omp and kimi; every other `/name` is `None` — validator,
#264: a row for `/effort` would wait for an echo that never comes and could be
settled by an unrelated later prompt). Where it has one, `hub_command` records
a delivery row (v28 `deliveries.command`) carrying the room line's id, BEFORE
typing, and the #249 matcher settles it — the bubble gets the check, the echo
is consumed. The row's life, each rule from a review of #264:

- **Never swept.** An "unconfirmed" warn about a command would be a lie.
- **One prompt, one submission.** A prompt that settled a chat line of ours
  settles no command, so a delivered line that merely contains "goal a" is
  not the command's echo.
- **FIFO, one row per prompt.** A prompt looks only at the window's oldest Idle
  command row (a CLI runs commands in the order typed). It settles the row when
  it EQUALS the declared echo (whitespace-blind, the chat rule; never
  containment, since a command's echo is the whole submission). A prompt of
  nobody's that only QUOTES the echo ("please do goal a", typed by a person)
  puts the row back behind the turn it opened; one that does not even quote it
  drops the row. The rows behind stay owed: two `/goal` queued at one busy
  pane settle in order.
- **Queued behind a running turn.** A command typed into a running turn is
  Queued, untouchable by that turn's prompts, until the turn's end promotes
  it to Idle.
- **An end without a prompt retires one row.** An end (stop, failure,
  interrupt) closing a turn that had no prompt of its own retires the oldest
  Idle row: its CLI ran or failed it without a hook, and a later look-alike
  must not claim it. An end after a prompt retires nothing, because that
  prompt was the previous command's turn.
- **One critical section.** A prompt's read-match-delete-record, an end's
  read-write-retire-promote and a command's read-state-insert each run whole
  under the turn-fact lock, the
  retire and promote in one SQLite transaction, so an echo cannot land
  between an end's read and its retirement.
- Rows go in bulk only with their window (`retain_windows`).

A command bubble shows the check or nothing, never a hollow ring, which would
promise an echo most commands never send. A `/command` is typed by
`hub_command` directly and never passes through #257 holding, so it always
reaches the CLI as a whole line.

### Copy leaves out the leading addresses (board #68, 2026-11-07)

Owner: "复制消息时，我点击消息上的复制按钮，不用把最前面 @ 的 Agent 名字（就是这个字符串）复制进来". A message's Copy puts `copyBody(body)` on the clipboard: the body as written, minus its LEADING run of `@addresses` and the spaces or `, ， 、 : ：` after them (`@alice @bob, please look` copies `please look`). The addresses are read by `mentionSpans`, the server's grammar, so an email (`me@alice.dev`) or a `@bob` mid-sentence stays. A body that is only addresses copies as empty text: the owner excluded the leading names with no exception (validator P1 on #68; the first cut copied it whole). Raw still shows the body exactly as stored: Raw is the record, Copy is the text to reuse. `copyBody` lives in `hub/copy-body.ts`, over `mentionSpans`, because `hub.ts` is past the size limit. Pinned by `copyBody drops only the leading run of @addresses (#68)` (copy-body.test.ts) and the Copy step of `Feed keeps native selection…` (Hub mount).

### Copy feedback belongs to a message, not its body (#167, 2026-09-12)

Feed and Board use one `message-actions.ts` state model. A click captures the
message key and a fresh attempt before `copyText`; an equal body in another
row is not the same operation. Success alone marks Copied and schedules the
shared completion expiry. Failure remains retryable, while a new row, room,
hidden view or unmount invalidates pending results and expiry callbacks.

The error uses OperationFeedback, not a message menu or another Copy button.
It is positioned from the live Copy control through the existing placement
functions, within the feed scrollport, and measured before `.pop-layer.ready`.
The fixed-corner prototype obscured Copy/Raw on a short tail reply; anchoring
keeps the triggering controls clear without changing row markup or reading
layout. The original Hub capture callbacks still own outside/Escape dismissal
and include this error's Close control in their pointer territory.

### Shared command states, unchanged reading ownership (#166, 2026-09-12)

The owner's Chat-control consistency request is quoted in design-language.md.
Copy/Raw remain the tap-revealed absolute `.m-acts` overlay, never a flow
row or ContextMenu. Their private 26px text-button paint is retired in favor
of shared named icon commands, 28px pointer / 44px coarse targets with
compact inset paint. Raw exposes its actual selected state, and Copy's
existing completion changes the glyph to a check. Board notes reuse the
same Copy command and position owner. Native selection, exact-source copy,
the 1.5s dismissal, path-link priority and room reset stay unchanged.
At the compact tail, the old 6px bottom padding could not contain a 22px
half-target overhang: Chromium 152 measured 16px of new scrollable overflow.
Reserve that half-height in the existing padding regardless of action state.
The shared overlay also falls back to start alignment for incoming bubbles
too narrow for its commands, without intercepting the empty alignment area.

The header and Drawer share one height/spacing owner and native command
boxes instead of overlapping touch overlays. Desktop partition state is
announced as expanded; compact page navigation has no fictitious drawer
state. The drawer's window choices keep their existing data/dot/hover
content and explicitly expose `aria-pressed`. No frame, scroll, transport,
status or Back mechanism changes. The older visual measurements below
describe the pre-adoption command paint, not a second current dialect.

Each entry is a decision with the reason it was made; treat them as normative. They lived in the root `CLAUDE.md` until 2026-09-02 (board #73), when that file became an index and the rules moved next to the design they belong to.

### Agent strip revision (board #168, 2026-09-11)

The owner requested one working-agent strip above the input, with a Stop
on each agent and no inline To control. The current contract is in
[hub-composer.md](hub-composer.md#one-roster-above-the-input-one-stop-operation-board-168-2026-09-11).
It supersedes the older composer-chip/mirror and 260ms card-menu descriptions
below, which remain historical evidence. Roster is still one unkeyed component,
now between Feed and Composer. The owner's 07:09 final choice replaces
`groupRoster` adjacency with busy-first turn recency; team identity remains in
hover/ARIA. The single-line/no-state-word cards can expand in place as a
height-bounded list, with project-owned persistence through `hubPrefs`.
Hub's existing `withReadingAnchor` encloses each expand/collapse mutation;
neither the list nor its height gets a second reading or motion mechanism.
Secondary card actions, including filtering and restart, use only ContextMenu.
A team with nobody running keeps its place in the strip (board #287): its name
over its dimmed stopped cards, the name opening the team menu (`Start stopped`,
`Configure team`); see hub-composer.md § Group verbs.
The fixed tap menu no longer exists. The double-click on a MOUSE card does (board #173, kept in #168): it focuses the agent, i.e. makes it the recipient and toggles the reading filter, through the same `toggleFilter` the menu item uses; since board #432 the filter's face is the search button, not the card.

Feed itself is unchanged: direct child rows, following/newBelow, the three
reading exports, retained resize anchor and `.to-tail` remain its single
reading mechanism. Stopping a card never forces tail-following or remounts
Feed. The drawer's window selector is not another delivery roster and stays.
State dots still use the shared status language; body mentions use one `@`
glyph, not a dashed card ring or a second selected state.

### Every valid @ in a bubble is marked, an invalid one is not (board #273, 2026-09-29)

Owner, 08:01: "一个消息里如果有 @ 多个角色 这些有效的 @ 都应该被高亮起来；如果是无效的 就不要高亮了". The bubble used to mark only the first token at the very start of the first paragraph (`markLeadingMention`, 455efceb: "a mention mid-text is content, not an address"). That premise no longer holds: the server types a body into every agent it names anywhere in it (`deliver_mentions`), so the owner's `@architect @engineer @data @evaluator @reviewer …` reached five agents and showed one. `markMentions(html, managedNames)` replaces it, in user and agent bubbles alike:

- **Valid = what the server reads as an address to someone.** The addresses come from `mentionSpans`, the one tokenizer behind `mentionTokens` (the server's `address::mention_names` rule, #248); one counts when it names a managed agent, `all` or `human`. A removed agent, a wrong case, a longer name (`@builder-2` for `builder`), an email or a host stays plain. So does `@bob看一下`: glued CJK is part of the name the server reads, so it names nobody. `请@bob 看` is marked.
- **Code and links are not addresses.** It reads the rendered HTML's text runs outside `code`, `pre` and `a`. Each run is read on its own, because the tag before it stood for markdown punctuation the server read as a word break.
- **One dialect.** The span is the existing `.m-to`, the same one a sent `/command` uses for its recipients. There is no second style for a mid-text mention.

### History is mapped to current labels when read, never rewritten (board #20, 2026-11-05)

An agent's label (agents-overview.md § An agent has a physical name and a label) changes what the room SHOWS, never what it STORED. A stored row keeps its sender and body as written; a new row's `to` holds physical names, each agent ONCE in the order first named (`Names::addressed`, board #31: `@bob @robert` after `dev` was renamed stored `to: ["dev","dev"]`; it was typed once even then, and delivery now reads the same de-duplicated list). Rows stored before #31 are not rewritten: the team context's `sender -> recipients` de-duplicates by physical name on read (`context_recipient_label`), and every other reader only asks whether a name is in `to` (`includes`, `any`), which a duplicate cannot change. A reader maps each row when it reads it, through the one display, `address::Names`: the sender, every `@address` the parser reads, and a `[tmm]` lifecycle line's subject become the current label. A message that named `@bob` before `bob` was renamed `robert` reads `@robert`, and so does one that named the physical `@dev`. `hub_log`, `hub_search` (in one project) and `hub_board_list`/`hub_board_get` carry the project's `labels` beside their rows so every reader maps the same way; a global search spans projects whose labels differ and shows names as stored. Mapping on read keeps the record undoable and keeps code blocks and quotes exactly as written, which a rewrite of stored bodies would not. Pinned by `log_shows_stored_rows_by_the_current_label` and `a_stored_body_shows_current_labels_for_its_addresses_and_lifecycle_subject`. The feed UI (board #21) reads the same table: `hub_agents.labels`, refreshed by the roster poll and patched in place by the `agent_renamed` push, so an open feed re-labels its senders, chips and lifecycle rows at once with no reload. `names.ts` is the client's mirror of `address::Names` (`resolve`, `shown`) and only applies the server's table; `markMentions` judges a chip by the name it resolves to among the room's KNOWN identities, running or stopped (`knownNames`: the live roster plus the stopped slots; #21 round 2, reviewer P2-R1: judged by the live roster, a stopped agent's renamed history kept `@dev` and lost its chip), and shows its current label; who can RECEIVE a line stays the live roster (`managedNames`), and the chip's ink stays keyed by the physical name, so a rename keeps an agent's colour. A feed note that quotes a delivery line word for word (an `unconfirmed` warn row, whose quote carries `＠` so it routes nowhere) shows each address it names by its label through `showMentions`, which reads `＠` as `@` and keeps each sigil (#21 round 1; validator saw `＠dev` under a `robin` head). Pinned by `showMentions shows each address by its label…` (hub.test.ts) and Feed.source. Pinned by `a rename re-labels the open feed, its @mentions and the roster in place (#21)` (Hub mount) and `names.test.ts`.

### The room's transcript lives in state.db, and rooms are implicit (board #107, 2026-09-09)

Hub chat used to sit on the desktop Team's agora bus: hub_rpc's post/page/search/delete all crossed the `TeamBridge` trait into `team.db`. That was a third truth store (tenet 7 allows exactly two — state.db and `<ws>/.tmm/`) and an in-process bus (tenet 4's named anti-pattern), and it chained the Hub's life to a feature the owner deleted whole (board #100). Since board #107 the transcript is state.db's `hub_msgs` (`projects/rooms.rs`), and three decisions there are load-bearing: (1) **rooms are implicit** — a room exists exactly when it has messages; the bus's `open_room` registration step is gone because a registry separate from the data it indexes is a second source of truth (tenet: one definition per concept). (2) **the legacy import preserves `seq`/`id`/`ts` byte-for-byte** — `seq` is the paging cursor already held by every connected client and every `tmm log` walk, so an import that renumbered would strand every cursor mid-conversation; `INSERT OR IGNORE` + a `meta` flag make the one-off import retry-safe, and a legacy `team.db` stays on disk unread (the room is the only record — losing history to a storage migration is not acceptable). (3) **the wire is unchanged** — message JSON `{seq,id,ts,room,from,to,kind,body}` and the `team_message` push frame name survive, because renaming a frame breaks every deployed client for zero behaviour change. The bus's `requires_reply` obligation graph died unmourned: the Hub never read it — reply behaviour is hooks plus the single reply edge (derive, never declare).

### A tool run rides in the reply it produced, folded (board #295, 2026-10-01)

Owner, 15:43: "工具调用这个折叠框和最近的一个消息回复也合并到一起吧，并且如果有回复后，默认工具框就是折叠状态。"

- **Derived in `feedBlocks`, not in the view** (rule 3 in its doc comment). When a window's open `steps` group is ended by THAT window's reply, the group leaves the block list and becomes `msg.steps`. It stays a block of its own in every other case: still running, ended by a prompt, a note or a turn edge, a reply from another lane, a reply that cannot be attributed (no `windowOf`), or a human line. Pinned by `hub.test.ts` (same window, other window, no reply, prompt-closed, human, two agents interleaved, status level).
- **One list markup.** `Feed.svelte` renders a run through ONE snippet, `lane(b, attached)`: `{@render lane(b, false)}` for a block, `{@render lane(b.steps, true)}` inside the reply's bubble, between the #292 header and the words. Attached, it drops the agent name (the bubble already names who) and the live pulse (it is finished), keeps the chevron, the count and the last-call peek, and unfolds to the same capped row list with "show all".
- **Folded by default once attached.** `stepsOpen(b, attached) = stepsChoice[b.key] ?? (!attached && isRunning(b))`. The group keeps its key when it moves into the reply, so a choice made while it ran, or later, holds for the session. (A standalone run's default changed with #298, below.)
- **Width**: a folded strip fits the bubble. An OPEN attached run widens its message to `--msg-max` (`.msg:has(.steps.open)`, since #298 for a standalone run too), so the rows have the lane's room and the middle column pans inside it as before. Measured at 390: the unfolded bubble spans 18–315px of the 390px feed.
- No click inside an attached run reaches the bubble: the head, a row and "show all" are stopped once, at the lane (`.steps` stops propagation when `attached`, the `m-unfold` rule), so reading the run never opens or closes the message's action row; the words still do (validator #295 P1, pinned by `Feed.mount.test.ts`). The card rises once, as its bubble (`appear-rise` stays on the `.msg`, not on the attached lane). The held anchor is a human bubble, and a human line never carries a run, so its clip is unchanged.

### A line taken into a running turn does not split its run (board #105, 2026-11-11)

Owner, 2026-11-11, with a screenshot from clawdbjs: "前端的网页上边多条工具调用好像没有按照预期的去做组合合并啊". It showed pi agents as two adjacent groups of one agent (`1 tool calls`, then `2 tool calls`) with nothing between them. Cause, in `feedBlocks` rule 3: every delivery echo (`prompt` `via: 'app'`) was a turn mark that closed the window's lane. pi takes a line typed while it works into the RUNNING turn (steering), and its hook echoes it there, with no turn end before it. The echo is consumed as a receipt and draws nothing, and the message it confirms sits earlier in the feed, so the split had nothing visible between its halves. Measured on this host's room (30 hours, 1370 activity rows, rows exported from state.db and run through `feedBlocks` in the isolated runner; the probe is on the issue): 24 adjacent same-agent groups and 212 runs before, 0 and 116 after, the same 802 calls, and no run spanning a turn end either way.

- **The turn end decides.** The `completed` and `interrupted` notifs are kept as invisible turn ENDS. An echo closes the lane only when its window's turn has ended since the lane opened; an echo with no end before it is a receipt only. The end does not close the lane itself: the hook-posted reply lands a few milliseconds AFTER `completed` (measured over 3 days of every room here: 873 of the 931 replies within a minute of a `completed` came after it, median +4 ms), and it must still carry its run (#295).
- Unchanged: a reply, a local prompt or a note still ends its window's run, another lane's rows still do not, and a turn that ended with no reply still keeps its own run when the next line opens a new turn. Pinned by `hub.test.ts` ("a line taken into a running turn does not split its lane; a turn end does (board #105)").

### An ask is a bubble with its options, answered in place (board #107, 2026-11-11)

Ticket 1b of `docs/exec-plans/board-dashboard.md` § 9; the server half is asks.md (#106). An ask is a room message of kind `ask`; with the server's `asks` capability its bubble is ONE component, `AskCard.svelte` (the dashboard, 2b, reuses it), drawn from the ask's ROW (`hub_ask_list`, `asks.svelte.ts`'s `AskBook`), never from the composed body.

- **Open**: the question (markdown through `core/markdown`), the options as `CommandButton`s in focus order with the recommended one in the primary costume and a `recommended` word beside it, an Answer box (the field family's `textarea.config-input`; Enter sends, Shift+Enter and an IME composition's Enter never do: the Board note box's rule), then the person's other two acts, Skip / 跳过 (closed without a refusal, board #298; no icon, the pending slot reserved) and Won't answer / 不回答 (the dismissal, its `x`), and Discuss in chat. Discuss goes through Hub's one reply entry (`replyToMessage`, #490): a live asker gets Reply armed on the ask, a declared-stopped one gets that entry's own refusal, and a GONE one (no managed agent of the room by that name) gets nothing armed and the card says so; Discuss never answers and nothing restarts or queues. Six long options wrap through `CommandButton`'s `wrap` modifier (design-language.md), each line inside the paint (F6: measured in Chromium, touch and mouse).
- **Closed**: the outcome (Answered: the closing act in its own words, `said`; Skipped / 已跳过; Won't answer / 不回答; Withdrawn by <asker>: why, the cited message as the server quoted it), who and when, and no live controls. The card NAMES its closed states; a state it does not know reads `Closed` / `已关闭`, never another state's words (board #298: before it, every unnamed state fell through to the withdrawal's).
- **Delivery beside the decision**, never merged: `found` reads `Sent to <asker>` / `已发给 <asker>`: handed to the delivery path, typed into its pane or held until its turn ends or it restarts, not a receipt (asks.md; reviewer R2: "delivered" claimed what the row does not establish). `stopped` `not delivered: <asker> is stopped`, `gone` `<asker> is gone`, `unknown`/`unchecked` `delivery unconfirmed`. An answered, dismissed or skipped row with no delivery recorded yet reads the client's OWN words, `no delivery recorded yet`, never one of the server's, and a later read's delivery replaces it.
- **A refused close repaints**: a close the server refuses (`already answered at HH:MM`) answers the winner's row, and the card shows it with the refusal above it (two clients: the loser sends nothing and reads the winner).
- **A close is final, a lost send keeps the words**: every read and every close answer goes through ONE forward-only merge (`mergeAsk`): a closed row never turns open again, and within a closed row a known delivery is never replaced by none (the server closes and pushes before it writes delivery, so a snapshot can say answered with no delivery yet); a different real delivery does replace it (code-quality.md § 1.4, a stale completion is a no-op; validator-2 F1). A close whose call itself fails (the network, not a refusal) leaves the ask open, keeps the typed answer in the box and the option it tried marked (`aria-pressed`) for a one-tap retry, and says `Not sent: <why>`; the box is cleared only once the server answered (F2). The draft (the words and the tried option) is the STORE's, per room and ask (`AskBook.drafts`): a socket loss clears the login's capabilities and unmounts the card mid-call, and the card that comes back after the reconnect reads it again (round 5); it is cleared once that ask's close lands, by anyone; another room's drafts are kept aside in memory and come back with it, and one whose ask closed or is no longer listed meanwhile is dropped at the return's read (#259); `setDraft` refuses a closed or unknown ask and the card publishes only while its ask is open, so a card re-rendered after another client's close cannot write its stale words back. Errors are per ask: a settlement writes only its own ask's entry on the map as it is then, so two asks failing at once each keep their note and a success on one never clears another's. While a close is in flight the control that started it (an option, Answer or Dismiss) wears `CommandButton`'s pending state, contrast kept and `aria-busy`; the others are only unavailable. Answer keeps its send icon and Dismiss its x; an option carries NO icon at rest (a check on every exclusive choice would say 'accepted' before anyone acted; leader note 53): `CommandButton`'s `reserve` modifier keeps an empty slot that holds the spinner while pending. An option tap carries the comment already typed as its text (board-dashboard.md § 3, "an option, with or without a comment"; F4).
- **Never inferred**: without the capability an ask is the plain message an older client shows; with it, an ask with NO row (missing, or no read has succeeded) leaves the plain body with no controls, and the bubble says the question could not be loaded only once a read FAILED or a read begun knowing of that ask returned without it (`AskBook.missing`); while that read is due or in flight it is the plain body, and it becomes the card when the read lands. A row that WAS loaded and whose later refresh fails keeps its card, its last state and its controls, marked `Could not refresh`, an open row and a closed one alike (beside a closed row's outcome, still no controls) (leader rulings 14 and 40 on #107: the answer call is the arbiter, a closed ask refuses with the winner; the dashboard's Needs you keeps its last data the same way). A read belongs to the room it was asked for: a late answer for another room is dropped. **Loaded rows reconcile with the room** (reviewer R1: a push is an optimisation, the room is the truth). At the room's ordinary read boundaries, every feed poll in Hub (the 10 s visible poll, so also the first read after a reconnect; in a HISTORY WINDOW too, where the poll takes no live rows but the ask rows still reconcile, the window's messages and the read mark untouched: the bell's jump lands there, validator-2 round 3) and the Hub shown again, `AskBook.reconcile` makes ONE read in flight: the steady state is `hub_ask_list` without `all`, the open set the server filters in SQL (normally a handful of rows); the full list, the read the room's opening already makes, only while a loaded row needs it: a loaded-open ask the open set no longer lists (a close missed while disconnected), an answered or dismissed row with no delivery yet (at most three full reads per row, then it stops costing them), or a last read that failed (it retries itself at the next boundary and keeps the could-not-refresh mark until it lands). A reconcile for one room never lands in another. The store follows the ROOM, not the page (validator-2 F5: a bell jump from the Terminal landed on a plain body): the room's asks are read when it opens, when a pushed message is an ask or a closing line (`ask:<seq>:close`) even while the Hub is hidden, and whenever the feed shows an ask with no row and no read answered for it (`AskBook.ensure`). **One read of a room's asks in flight, through the shared loader** (#444's rule applied to the ask reads; #109 T6, leader notes 76, 110): `load`, `ensure` and `reconcile` all go through ONE `core/poll.ts` `single()` keyed by the room the book shows (reviewer R2: a second scheduler beside it was tenet 9's drift). A full read is the loader's follow-up (`#wantFull`, read by the task when it starts), an open-set read its `tick`; `retire(key)` and `dispose()` are the loader's own. The lock is PER ROOM (leader #109 note 80): while a read of a room runs, an open-set read of it (a poll boundary) is dropped, since the next boundary asks again, and a full read (a push, an ask the feed shows with no row, a return to the room) is queued ONCE and runs when it settles if the book still shows that room, so a close pushed meanwhile still lands and A → B → A never starts a second read of A beside the first; two rooms may each have one. `retire(room)` drops a read still QUEUED, for an owner whose view or project went away before it started, and `dispose()` retires every queued read and starts none after, for an owner that is gone (the Dashboard's and the Hub's teardown, #109 note 95; #444: a read queued when its page goes is never sent). The Hub's reads while it is merely HIDDEN are unchanged. No caller debounces; the Hub and the Dashboard each hold their own book.
- **Docked while open** (board #259, asks.md § The dock): an OPEN ask's live controls are the dock's, at the bottom of the message page; its bubble here is the record, the question and one door that opens the dock on it (`AskCard`'s `ondock`), never a second set of controls. The dock shows every open ask whatever the reading filter shows.
- **The bell**: an ask is news at every level (notifications.md), its kind `ask` in the ONE case table `newsKind` shares with `rooms::news_kind`.
- Pinned by `AskCard.mount.test.ts` (every state, the IME rule, delivery words, wrapping), `AskFeed.mount.test.ts` (the capability, the missing-row note, Discuss by asker state, two clients), `asks.test.ts` (the race refusal, a late read dropped, a failed read said, a close never reopened, a failed send reported) and `notifications.test.ts` (the shared table's ask rows; an ask rings at every level).

### A CLI's own prompt is a step, never an input row (board #13, 2026-11-05)

Owner screenshot 2026-11-05 (token-porta builder, Claude Code 2.1.318): `builder INPUT` bubbles holding raw `<task-notification>` XML, output-file path included. Nobody typed them: Claude submits that block itself when a background task finishes (agent-status.md § A prompt the CLI submits by itself). The server stores such a prompt `via: 'cli'` with only the task's summary as its text; `feedBlocks` draws it as ONE row in the agent's own lane, a step named `Background` whose text is the summary (`Background command "pnpm test" completed (exit code 0)`, `Agent "…" finished`) — the same row a tool call or a codex sub-agent brief (`Subagent`, board #169) is, so no new visual species. Like every step it shows at the `tools` level only and joins the lane: the work the agent does next is in the same run, and the reply that ends the turn carries it (#295). It is not a lane boundary the way a person's prompt is. Rows recorded before #13 are `via: 'local'` and keep their INPUT look; the client has no second recogniser. A person's prompt with the same words stays an input row. Pinned by `hub.test.ts` ("Claude's own background-task prompt is a step in its lane").

### A run of its own is its reply's shape without the words (board #298, 2026-10-03)

Owner: "合并之前的渲染也应该是相类似的结构，只是没有最终 agent 消息内容了，不要有差别，要一致一些". Before #298 a run its reply had not ended (still running, or closed by a prompt, a note or another lane) was a full-width telemetry card with the agent name inside its head; once the reply arrived it became a strip inside an agent bubble, so the same run changed species mid-turn.

- **One shape.** A standalone `steps` block renders as a `.msg` with the #292 `.m-head` (name in `agentHue` ink + `runtimeLabel`) outside, an agent `.bubble`, and the same `lane` inside it. Only the words are missing. The lane no longer carries a name of its own (`.s-who` is gone), and its CSS has no attached variant: `.steps` is the in-bubble card everywhere, with `.steps:last-child` trimming the bottom margin when no words follow.
- **Open only while it runs.** A standalone run defaults to open while `isRunning` (the capped tail is the live view, with the `.live-dot` pulse in place of the chevron) and folds once its agent stopped, like a carried run. An explicit choice still wins, keyed by the group.
- **Width** follows the reply rule: folded fits the bubble, open widens the message to `--msg-max`. The old full-width card is retired, so paths now pan inside the message cap rather than across the feed.
- The standalone bubble has no click handler (it is not a message: no action row). Pinned by `Feed.source.test.ts` (#295 + #298 tests) and `Feed.mount.test.ts` (running: head outside, bubble, open, pulsing, no `.m-body`; idle: folded, opens on its head). Screenshots at 390 and 1280, before and after, are on the issue.

### An agent bubble is headed from outside, by name, runtime and its own ink (board #292, 2026-10-01)

Owner, 14:18, after the promo video: "Agent 回复的消息里，Agent 的名字在气泡外边，是彩色的，而且名字后面有灰色的文字表示它是 runtime 之类的信息，我觉得这个都挺好的"; 14:36, on the colour: "名字多个颜色更好看，可以的".

- `.m-head` is the `.msg`'s first child, ABOVE the bubble, inset by the bubble's 12px text padding so name and words share a left edge. The bubble's tight corner moved from bottom-left to top-left (`6px 18px 18px 18px`), so it hangs from its name. The human's bubble has no header and keeps its bottom-right tail.
- After the name comes `runtimeLabel(agent)`: the backend, then `modelLabel` of the sniffed model, e.g. `kiro · claude-opus-5.5`, in `--fs-micro` mono `--text3`. It ellipsises first on a narrow phone. It is the SAME function as the roster hover's model line, read off the live hub_agents row, so a stopped or removed sender shows no label instead of a guess from history.
- The status-note badge stays on the header row, pushed right.
- The name's colour is `--who-ink`, set per name by `agentHue` (see design-language.md § Colour for the six tokens and the contrast table). The sysline's who and every `@mention` wear the same variable, so one agent has one colour across the feed, the roster and the composer's addresses.
- The room's loading skeleton (`.sk-msg`) wears the same corners as the real bubbles, so the shape does not jump when the room arrives (board #294, validator's #292 P2). `Feed.source.test.ts` compares the two rules.
- Measured at 390px: the action row (`.m-acts`) still straddles the bubble's bottom edge (centre = bubble bottom, before and after), buttons 44px. The held anchor is a human bubble, which has no header, so its clip is unchanged.

### One sender's consecutive bubbles are one run, headed once (board #331, 2026-10-09)

Owner, 2026-10-09: "如果一个 Agent 连续发了好几条消息，那么这个 Agent 的名字只写一次就行了，不用写好几遍，消息气泡依次列出".

- **One rule, in hub.ts.** `continuesRun(prev, b)` decides whether a `msg` block continues the run of the block before it in the rendered list: both are agent messages from the same sender, nothing else sits between them (a sys line, a prompt, a progress line or a note ends the run, so what is filtered out at the current level does not), the same local day, at most `RUN_GAP_MS` (5 min) apart. Two messages carry their own header meaning and start a new run: a status note (its header wears the state badge) and a reply addressed to the human. The human's own bubbles have no header, so they never form runs.
- **Only the header goes.** `Feed.svelte` drops the #292 `.m-head` (name, runtime) on a continuing bubble and gives it `.msg.cont`, which pulls it 6 px closer (4 px under the one before instead of the feed's 10 px; 4 of the compact 9 px). The bubble, its time trailer, its action row, its quote, its `data-msg` jump anchor and its held-anchor behaviour are per message, unchanged. Phone and desktop share the rule.
- A screen reader reads the run under its first bubble's name, the way the eye does.
- Pinned by `hub.test.ts` (the rule's cases, and feedBlocks at two levels: a sys line breaks the run at `status`, the chat level drops it and the bubbles join), `Feed.mount.test.ts` (name once per run, `cont` flags, a continued bubble opens its own action row; dropping `!cont` fails it) and `Feed.source.test.ts`.

### Hub visual language is one Telegram-like adaptive surface, not another component tree

an agent bubble is headed by its name; time (+ delivery ring on your own, right of the time) is a Telegram-style inline trailer FLOATED at the end of the content — last line when it fits, own right-aligned line when not, never a separate row/column (the last `<p>` turns inline so the float shares its line box; `.m-body` is flow-root; both sides hug content via align-self — column-flex stretch stranded short-line times at 76% width); msg == bubble again so a held bubble is that box at full height; incoming/outgoing opaque colours are derived from existing theme tokens, with asymmetric lower corners, restrained border/shadow and bounded widths; telemetry remains subordinate. The composer is ONE capsule: recipient chip pinned top-left, textarea first line indented past it (measured `text-indent` via `bind:clientWidth`, a re-measure dependency of auto-grow) with wrapped lines reclaiming full width, and the up-arrow send — a small rounded square in the capsule's own design language (flat; solid accent CTAs app-wide use --accent-fill/--accent-fill-ink — dark tones the electric cyan to a 60% bg mix, light keeps full accent; strong selection borders use --accent-line; disabled recedes into the surface) in the bottom-right corner, reserving NO column: a hidden mirror div measures the last line and only a colliding tail line adds one line of bottom padding (bubble-meta semantics for the composer). Radii are one TOKENIZED scale (app.css: --ui-radius-control 10 / --ui-radius-row 12 / --ui-radius-panel 14; specials: bubbles 18/6, composer capsule 16/15, dialogs 18; micro tags ≤6px stay hardcoded; swept rules reference the token — re-raised and unified 2026-08-21, squircle corners read tighter than arcs at the same radius); the held clip round and drawn frame follow the bubble radius. Message copy/raw actions are an absolute `.m-acts` overlay on the bubble's bottom-right corner — never a flow row (feed `scrollHeight` must not change when they open), revealed by a plain tap and NEVER by a context-menu card (board #48; owner, 2026-09-07: "我只要消息气泡下边的这两个按钮，不要出现右键那种选项卡"); a touch long-press stays the system's selection gesture. Phone only tightens dimensions/hides the redundant “TO” label — same markup, same behavior. All components draw from the token contract on `:root` in app.css (6-step type scale --fs-*, --meta-ink, --t-fast/--t-move motion pair, primary actions get invisible ≥44px hit overlays, bubbles are TEXT to assistive tech — the meta trailer button is the accessible actions route); a raw px font-size ANYWHERE is a regression, guarded by `src/lib/ui/tokens.source.test.ts` (and the sidebar's BOX by `ui/sidebar.source.test.ts`: `.side-h`/`.side-row` share one 10px inset, and a scoped `.group-label` rule may not re-declare the header's padding or type — that override is what put the Terminal sidebar's "PROJECTS" 4px left of Chat's, twice, since a scoped rule silently outranks a shared class) (six chrome steps; `--fs-hero`/`--fs-display` for the connect card only; `--fs-input-touch: 16px` is the iOS no-auto-zoom BEHAVIOUR, not a step; a rendered document scales in `em` off its own base). The normative token contract is [design-language.md](design-language.md).

**Identity colours are tokens too** (review C, 2026-09-03): the avatar fallback for a backend without an icon paints `--backend-kiro/claude/codex/kimi/grok/other` from app.css `:root` — `backendColor()` in hub.ts only NAMES the token (it used to return the hex literals, which is the "new visual species" design-language.md forbids). Identity is theme-independent; state is not, and state is spoken only by `stateDotColor` + `.live-dot`. Those two halves travel on the SAME element: `ui/statusdot.source.test.ts` fails any tag painted with `stateDotColor` that lacks `class:live-dot` — the drawer's window pills carried the colour without the motion, so a running agent's pill read as resting. The amber half has a card-level form too (review, 2026-09-03): a `waiting`/`blocked` agent's card wears `.acard.needs` — the SAME `--status-warn` token as its dot, as frame + wash + the word `needs you` — because the state that needs the human most was the card's weakest signal; `stateNeedsYou` decides it (see agent-status.md).

**The delivery ring has THREE readings, and a room note is the third** (review, 2026-09-03): the trailer on your own bubble is filled when the agent's `userPromptSubmit` hook echoed the line (`feedBlocks` rule 1), hollow while a line typed into a pane waits for a busy agent's turn to end — and a ROOM NOTE, a body that addresses no managed agent (`hub-composer.md`'s third destination: recorded, typed into nobody), used to wear that same hollow ring with the "fills in when its turn ends" tooltip for ever, because no echo can ever come back for a line nobody was given. The verdict is the server's own, read client-side: `mentionedAgents(body, managedNames)` (pure + tested, the one `mentionTokens` tokenizer `mentionsAgent` and the composer chip share) answers empty when `deliver_mentions` would have typed into nobody — no `@name` on the roster and no `@all` (an email address, a removed agent, a direct window all count as nobody) — and the bubble then wears the recipient picker's own dashed `.note-dot` with its own tooltip, not a ring: one glyph for "reaches nobody live" wherever it shows, achromatic because at rest is grey. A confirmed echo still wins (a delivered line to an agent since removed keeps its filled ring); only an UNCONFIRMED line is judged against the current roster. The hook-post invariants are untouched: this reads bodies, it delivers nothing. A line steered into a busy steer-mode turn (board #276) has no ring at all: the server names it in a `steered` event because no hook will ever echo it, and the bubble reads like a sent `/command` (#264), just the time.

### The Hub has ONE user-message anchor, and it is the real bubble

never render a separate pin, never hold one message at each edge, and never swap to the "nearest" offscreen message at an invisible midpoint — all three look like duplicate components. Direction is the state machine: scrolling down selects the newest user bubble only when it naturally enters, lets that SAME element move upward, then catches it at the top as it exits; scrolling up does the symmetric oldest-visible → bottom behavior. Through a long reply, retain that active bubble until another real user bubble enters. `.held` starts only after the edge is touched; applying it while the bubble travels also looks like a replacement.

**EVERY long user message FOLDS ITS TEXT by default; the bubble is never clipped or capped** (owner, 2026-08-27: "直接后截断的形式 最后文末不用换行三个点 中间不要了，默认用户消息都截断 不要显示太多" — which retired the held-only middle elision; the no-clipping rule is older: 2026-08-19, "消息内容自己内部折叠 不是框截断 … 气泡什么的都要完整的不要任何裁切"): `elideTail` (pure + tested) truncates the BODY at the REAR before render — a VISUAL-row budget, not source lines: each line costs `max(1, ceil(visualUnits / measuredPerLine))`, CJK/fullwidth costs 2 units, and the exhausting line is cut at the remaining units on a word boundary; the `……` marker stays INLINE, an orphaned fence is rebalanced, identity returns when all fits (board #53) — and an in-bubble `Show the whole message` control unfolds it (per message, kept until the project changes; `Fold it away again` reverses it). **The prompt row folds through the SAME mechanism** (board #172, owner 2026-09-11: "有消息没有渲染" — the input row for a 601-char `[board #168 reply]` notice stopped mid-sentence after ~6 lines while the stored echo ran 200 chars further): `.p-body` carried its own `max-height: 7.5em; overflow: hidden`, a second and SILENT fold — no marker, no way to the rest — that told the reader less had been delivered than had. It is gone; the row cuts its text with `elideTail` under the same `foldLines`/`perLineOf` budget and renders the ONE `.m-unfold` control (a `{#snippet unfold}` shared with the bubble). `Feed.source.test.ts` pins that `.p-body` has no height cap or clip and that the button markup exists once; `Feed.render.ts` renders a folded long prompt (`……` + control) beside a short one that shows whole.

**An EXPANDED message is never pinned** (owner, 2026-08-27: "如果展开了消息 就要把钉住用户消息关掉 不然展开就没法上下滑动了"): all three pin classes (`ask-top`/`ask-bottom`/`held`) hang off ONE `pinned` gate that excludes `expanded[key]`, so an unfolded message rejoins the flow and the FEED scrolls the whole of it — which retired the `.held-scroll` in-body scroller (2026-08-20's answer to the same unreachable-bottom-half problem). Unfolding JUMPS the feed to the message's natural position unless its start is already in view (`expandMsg` — the pinned copy was often pages away from the natural spot, so releasing the pin read as the message VANISHING; owner, same day: "现在点击展开 消息就不见了 应该展开跳转到那条消息的位置"), and an expanded message scrolled clean out of the viewport (whole box past a 120px margin) refolds itself through the reading anchor and rejoins the anchor pool ("划走看不到以后 自动折叠 并且钉住"). `Feed.source.test.ts` pins the gate, that `.msg.held`/its bubble carry no max-height, and that no `held-scroll` class or selector returns. The budget is an ESTIMATE from the screen: 20% of the CHAT COLUMN's height (the feed's parent — NEVER the feed itself, which is the flex leftover after the composer: typing a multi-line message shrank it, the next poll re-measured, and every folded message re-cut with no compensation — the parked tail drifting on its own, owner 2026-08-27) ÷ the bubble's computed line box, floor 3. Its WIDTH half is measured too (board #53 review): `measureHeld` derives the max bubble content width from the feed content box/`--msg-max` and divides by the current font's cached average glyph width via `perLineOf`; fixed 80 is only the pre-measure fallback. Window resize and drawer regrid re-measure inside `withReadingAnchor` in the order mutate→settle→measure→settle→restore, so narrow chat columns re-cut immediately without moving a tail/history reader; being a line off just makes the bubble a line taller, because nothing is cut.

**A message's PICTURES are behind its fold, so the pin never changes its box** (board #372, owner 2026-10-14: a human message with a picture or many lines was shown folded while held and in full when scrolled to, and that sometimes flashed the screen — "如果滚动到该消息，也保持折叠吧"). Cause, measured at 390 on a real gateway (a 14-line message with one 600x420 image): `.msg.held .shots { display: none }` made the pinned message 112px and the same message in flow 322px (the 180px thumbnail strip plus its margins), so the instant it un-held, everything below it moved 210px. The fold budget was not it (the text folded to the same two lines in both states) and `expanded[]` is only written by Expand and `autoRefold`. The fix keeps the owner's rule and the held anchor's purpose (a landmark for re-reading your words, not a tall image): a human message with pictures is FOLDABLE like a long one (`foldable` = the text is cut OR it has pictures), the strip renders only once it is unfolded, and while it is folded the bubble says the picture is there with one `[Image]` line (`[Image] ×2` for several; `hubImage`, the Board card's word) above the same Expand control. Expanding unpins the message and jumps to it as before, and an expanded message is never pinned, so no held bubble can hide or grow a strip. `.held` is paint only (the shadow). The other way to keep the box constant, showing the strip in both states, was rejected: it would pin a 322px bubble on a 663px phone feed. Visible consequence: a sent picture reads words + `[Image]` + Expand until the reader opens it, in flow too. Two messages are outside the rule and need none: an agent's picture is unchanged (an agent bubble is never pinned), and a sent `/command` (board #264) folds on its ARGUMENTS only: a picture never makes a command fold by itself, it follows the command's own state (`folded`) — visible with a short command, behind Expand with a long one — and since `.held` hides nothing either, the box is the same held or in flow in both cases. Pinned by `Feed.render.ts` (which messages fold and what they show), `Feed.mount.test.ts` (held and in-flow content identical; Expand is the only growth) and `Feed.source.test.ts` (no rule under `.held` hides, shows or resizes anything).

**A reply's QUOTE is behind the same fold: one line of the budget** (board #496, owner 2026-11-02: "如果我引用了某一条消息，正常情况下，被盯住的那条消息不是会折叠吗？但引用的那个部分它没有折叠，导致被盯住的消息框特别大…引用的部分在折叠状态下留一行就行"). The quote (#290, `.m-quote`) rendered its excerpt in full whatever the fold state, and `foldable` looked only at the body and pictures, so a short body under a long quote never folded. Measured in Chromium 153 on the same message (a 400-character quote, body `ok?`): 390px phone, quote 200px and bubble 246px; 1280px desktop, quote 60px and bubble 106px. Now the quote shares the message's one fold state and one `expanded[key]`: folded, it is clamped to one line (`.m-quote.folded`, the Board card preview's `line-clamp: 1`, with `overflow-wrap: anywhere` for an unbroken string), and Expand shows it whole. A quote takes one line of `heldLines`: the body folds to `heldLines - 1` (`foldBody(text, true)`), and the same reserved budget decides `foldable` and the render. A quote whose line would wrap (`quoteWraps`, `elideTail(line, 1, heldPerLine)`, the body's own estimate) also makes the message foldable. That is an estimate, not a measured line: the quote's indent and the smaller meta font of its head are not in `perLine`, so near the edge a quote can fit and still fold, or wrap by a few characters in a message that does not fold. The clamp is the rule because the first cut, `white-space: nowrap` + ellipsis, gave the quote its full length as intrinsic width, and the bubble stretched to 2860px on a 390px phone (measured). Folded, the same message is now quote 20px, bubble 96px on the phone, desktop and a 320px screen, with the bubble inside the viewport, and the same height held and in flow (#372: the class follows `folded`, never the pin; only the quote's text is cut, never the box). The cases measured were long ASCII, near one line, short, CJK, an unbroken 400-character string and a long sender. Outside the rule, as before: agent messages (never pinned) and a `/command` (folds on its arguments) render their quote in full; Raw shows the token as sent. Pinned by `Feed.mount.test.ts` (a short body under a long quote folds, Expand and refold; a body that fits alone folds under a one-line quote; held and in-flow content identical; an agent's quote in full) and `Feed.source.test.ts` (the reserve, `quoteWraps`, the clamp, no `nowrap`, the class never reads the pin).

**Double-tapping the held bubble jumps to it** (board #304, owner 2026-10-03: "双击钉住的用户消息 可以跳到那个消息的位置"): on a bubble that is actually `.held`, `dblclick` (mouse) or a double-tap (touch/pen `pointerup` fed to the terminal's ONE `createDoubleTapDetector`, 300 ms / 40 px) runs `jumpToMsg`, the same jump `expandMsg` uses: scroll to the message's natural position 8 px from the top unless its start is already in view. It does not expand and does not unpin; the message simply arrives at its own place and the anchor state machine takes it from there. `jumpToMsg` reads the natural position in the feed (`rowTop`, board #439: the same measure as the centre's `showMsg`) with that element's stickiness neutralized for the synchronous read, because Chromium reports a sticky element's HELD offset. The two jumps keep this exact read where `syncAsk` reads the flow (board #301 ruling 301-14): a jump is a step (in view: nothing moves; else 8 px above the row), and a top-held row's natural top IS the scroll position, so a 1 px difference in the read took the other branch and moved the feed by 8.75 px (measured, 390 px compact at a CSS zoom of 0.8); a person's single act costs one forced layout, and none of the feed's layout cost was there. The pair's first tap still opens the action row (a single tap's behaviour is unchanged), so the jump closes it and clears any word selection the double-click made; the second tap's echo `click` is consumed (`jumpClick`) so it cannot reopen the row. An unheld bubble's double-click keeps the native word selection. `Feed.mount.test.ts` pins both input paths landing on the natural position (fails without the change); `Feed.source.test.ts` pins one detector and one shared jump.

**A held bubble lifts by shadow only** (board #302, owner 2026-10-04 with a phone screenshot: "圆角后边的阴影有问题"). `.msg.held` used to carry `backdrop-filter: blur(10px)`. The `.msg` box is square while the bubble inside it is opaque and rounded (18px, 6px corner), so the blur was visible ONLY in the square corners outside the bubble's curve: a grey, blurred patch behind the left corners (the right ones sat under the to-tail control in the owner's shot). Moving the blur onto the bubble would paint nothing, the bubble being opaque, so it is deleted; the `0 6px 20px` shadow remains the whole lift. Measured at 390 dpr 3, light and dark, before/after crops on the issue; pinned in `Feed.source.test.ts`.

**One guard stays**: `.feed { overflow-anchor: none }` (Chromium's scrollTop compensation was the root of the `一闪一闪` blink — measured: assigning 2261 landed on 2221↔2298). The old second guard — a folded bubble reporting its UNFOLDED height to the boundary test (`naturalH`) — retired with fold-on-hold: folding no longer toggles at the hold boundary, so the box height only changes on an explicit unfold click and the real offsetHeight is the right answer. Direction commits only after 16px of travel against it (trackpad/touch rest jitter is 1–3px). Chromium moves sticky `offsetTop`, so the ONE sticky row's natural top is read from the flow, never by unsticking it (board #301 ruling 301-12, `held-top.ts`): below its nearest previous in-flow sibling by that sibling's top, height and bottom margin, the feed's row gap and its own top margin, each read from the browser (`getComputedStyle`, the caller's offsets; the first row: the content box's origin and the feed's top padding); every other row answers its own offsetTop as before; `syncAsk` is its one caller, in raw offsets, and the two jumps keep the exact static read (above), the only two sites of it, pinned by count. Exactly one row can be sticky (one `askKey`, one `askEdge`; pinned by `Feed.source.test.ts`), so the neighbour read is never itself sticky; a person's message never continues a run (`continuesRun`), so the sticky row carries no negative margin. The old read set the row `position: static`, read and restored it: that write forced a whole-feed layout per call and the restore dirtied the frame again (measured, `hub-age.mjs --trace-reads`: 125 to 126 layouts per 60 scroll frames with a held ask at 100 and 150 rows, 3 to 4 with none; 7 forced reads per arrival, 6 of them from the write). The witness (`hub-age.mjs --held-top`, on demand, the real Feed and stylesheet under `.hub-root`, compact below 760 px; run 20261215T081105Z-48ed794b): the new read against the old static read over sweeps through every hold at both edges, one REACHABLE scroll position a step near the edges (a CSS zoom quantises scrollTop: 0.8 px at 1.25, 1.25 px at 0.8), after each kind of previous row (an agent's message, a continued one, a person's, a lifecycle line, a prompt, a day separator, one that grows after the hold), at 1280 and 390 (the spacing read in force: gap 10 and 9 px, top padding 18 and 14, a continued row's margin -6 and -5), at 100 %, a page zoom of 80 % and 125 % and a CSS zoom of 0.8 and 1.25: the top at most 1 px from the old read in every cell (0 at 390 and page zoom 125 %); the anchor's transitions the same rows, states and number in every sweep, each at the old read's position or one or two reachable positions from it; jumps from a row seen held at each edge land where the old read lands (they keep it); the sticky row's own offsetTop in place of the read is up to 132 to 1,645 px off (the negative control). So a 1 px difference in the top moves a transition (the anchor's switch, a hold taken or released) by one pixel of scroll, at most two reachable positions under a CSS zoom; it cannot make a row enter and leave repeatedly. The bound rests on the stylesheet's whole-pixel spacing (a font-relative gap or margin would not keep it). Not evidence or not reached: at 1280 the page zoom of 80 % and the CSS zoom of 0.8 held nothing in this fixture (the viewport is taller than its gaps between person's rows); a bottom-held row whose predecessor is a person was not reached by this fixture (its person's rows are one line); the older control cannot precede a person's row (a day separator precedes the first block). WebKit (the Mac app, iOS) is not measured: by reasoning the read depends only on non-sticky rows and computed styles. Programmatic tail jumps call `syncAsk` explicitly. Pure transition rules live in `pickAnchor()` tests; live validation must scan DOM for `max(.ask-top,.ask-bottom) == 1` and observe one bubble's rect reach the edge before `.held`.

**Reading decision ownership** (board #116, 2026-09-09): `hub-reading.ts`
now owns the previously inline direction/travel update, held-edge hysteresis
and refold eligibility. The extraction keeps the same thresholds: reversal
at 16px, first contact within 1px, same-key held-edge retention through 8px,
and refold only after the whole box passes the strict 120px margin.
`pickAnchor`, `foldLines`, `perLineOf` and `elideTail` remain in `hub.ts`;
Feed owns the DOM reads, the sticky row's flow read, state, tick/rAF and CSS
since the mechanical view extraction in #134.
A jump resets the `pickAnchor` seed, not the separately tracked held state.
Unit boundary vectors exercise these decisions; the source contract pins
their wiring. This separates testable arithmetic from layout without changing
the reading behavior or claiming simulated geometry proves browser layout.

**Feed extraction characterization** (board #134, 2026-09-09): before moving
the view, the mounted Hub exercises actual Copy/Raw handlers, selection and
compatibility-click suppression, the existing shared capture dismissal,
copy timing, per-room resets, persistent tool disclosure and path/Board
intents. Earlier mount characterizations remain unchanged. Its canvas
measurement is unavailable rather than simulated: geometry belongs to the
real Chromium fixture, with fonts and the referenced image decoded before
the comparison starts.
The Chromium 152.0.7977.64 baseline captures 60 states across desktop/compact,
light/dark and reduced-motion variants, including one real pinned bubble,
expand/refold, prepend, drawer transactions, hidden/show tail intent, news
and read markers, native tool-list wheel chaining and rendered path links.

The baseline also distinguishes a native viewport resize from a mutation
inside the reading transaction: Chromium reflows before the `resize` listener
can capture a reference. On 152.0.7977.64, the fixed compact fixture at
390 -> 370px displaced its pre-resize row by 519.1875px on the original code;
drawer open/close stayed within 1.25px. #134 deliberately preserved that
displacement; #135 changes native resizing through the retained snapshot
described below, in a separate behavior commit.

**Feed view ownership** (board #134, 2026-09-09): `Feed.svelte` owns the
unchanged `.feed-wrap`/`.feed` pair, direct rows, local disclosure/selection
state and measurement/scroll adapters. `measureHeld` still reads the same
`feedEl.parentElement`, physically `.feed-wrap`; no wrapper or per-project
key changes its geometry or lifetime. The move preserved the former resize
behavior; the subsequent #135 fix is separate.

Its only reading exports are `scrollToTail`, `withReadingAnchor` and
`resetForRoom`. Hub retains blocks/feed/activity, RPC/push/poll/cache, paging,
seen preferences and the two explicit `following`/`newBelow` bindings.
Reset clears expanded/message-action/raw choices and, since #135, the
room-owned resize snapshot; tool disclosures, copied-label timing and glyph
caches keep their previous lifetime. Path, Board, Lightbox and filter
actions are narrow intents; the empty-room preset remains a Hub-owned
snippet at the same direct-child position, retaining spawn coordination and
its existing CSS. `.feed > :global(*)` retains non-shrinking layout for that
parent-owned row without changing selector specificity.

Copy/Raw state moves with Feed, but the shared capture listeners stay in Hub
in their original order. Through one registration prop, Feed supplies live
`isOpen`/`outside`/`escape` callbacks, with identity-safe cleanup and no copied
open flag. These are not Back layers. The one safe Markdown renderer,
path-link handler, `.to-tail` and status/motion atoms remain shared.

Verification on Node 22.23.2 / Svelte 5.53.5 / Vite 6.4.1: 12 moved handlers
and 11 retained coordinator handlers are AST-identical after the tail-method
rename; the 101 moved CSS rules form an exact partition of the original
styles. All 60 Chromium 152.0.7977.64 text/rectangle/scroll/style signatures
match, including the existing 519.1875px compact resize displacement. The
negative control bypassed only the drawer-close reading transaction and
failed at -1118.25px reference displacement. Restoring the call restored the
strict drawer assertion. Real image clicks also reach the existing Lightbox,
whose Back layer remains in Hub.

### The turn rail: a floating navigator at the right edge, one tick per human message (boards #461, #463, #465, 2026-10-24)

Owner, 2026-10-24 (#461): "在 chat 消息里上下导航很好的交互，可以鼠标直接找到之前某次我发送的消息，而且鼠标悬停还有预览，手势也可以滑动预览找到我先跳转的消息的位置" (modelled on KiroCrew's chat navigator). Owner after trying it, 2026-10-24 16:55 (#463): "出现之后一直钉死在左边，而且把其他消息都挤开了。 1. 位置与交互：把快速滑动的区域钉死在右侧中间悬浮，不要挤占原始气泡的任何横向空间。并且在上面上下搓的时候，高亮的那一项是在变化的，类似于拨动时间滚轮的感觉。 2. 预览效果：只预览当前选中的那个大一点的气泡，上下两个小的气泡就不显示了。" So: a **rail** that FLOATS over the right edge of the feed, vertically centred, one tick per HUMAN message of the loaded feed, taking no space from the bubbles (the first build, a left gutter, squeezed them: -34.6px of bubble width at 390, then a left overlay on padding; both are gone). Code: `hub/TurnRail.svelte` (markup, pointer wiring, placement), `hub/hub-turn-rail.ts` (the input protocol, DOM-free), `hub/hub-turns.ts` (turns, labels, ticks, scrub arithmetic), `ui/placement.ts` (`menuPlacementIn`, `side: 'left'`).

- **The rail is shown only while it is wanted, and that is DERIVED (board #465).** Owner, 2026-10-24 23:12: "现在消息的快速选择区域，这里不应该是常驻显示的，应该是我在有手势或者在上下滚动的时候才动态出现的，如果停留一段时间就隐藏，注意出现和隐藏要有流畅的动画交互". `hub-turn-visibility.ts` holds the whole rule: shown = any HOLD is on, or less than one dwell has passed since the last activity. Activity is a PULSE (a scroll of the reader that is off the tail: `Feed.onFeedScroll` nudges only when `following` is false, so tail-follow, a new message and the room-load park never flash it) or the END of a HOLD (a probe is open, the band has keyboard focus, or a mouse is inside the rail's column). A hold is a live fact: while one lasts the rail stays, and the dwell counts from the end of the LAST one, never from its start. Never-active is `null`, so a fake clock at 0 does not light it, and the rail is hidden on first load until the first scroll. The dwell is ONE token, `--turn-rail-dwell` (1500ms, app.css); JS reads it from the computed style when a hide is scheduled (a missing token is 0: it hides at once, which shows up), and the one timer lives in the visibility module, not in the component. Reason and precedent for the figure: [motion.md](motion.md).
- **Hidden means inert, not gone.** The component renders `.shown` from the visibility object. Hidden, the band takes no pointer and no `touch-action` (`pointer-events: none; touch-action: auto`), so a finger or a wheel over the right edge scrolls the feed and a tap there never jumps. The node is NOT `inert`, `hidden` or `visibility:hidden`, so Tab still reaches it and `:focus-visible` shows it. The controller's host has two gates: `operable()` (= shown) for everything that ACTS (a press, a hover probe, a key, `admitted()` on a held press) and the component's own wake paths for everything that only REVEALS: a mouse or a hovering pen entering the column (a `pointermove` on the feed-wrap tested against the column's rect; touch and a pressing pen never reveal; `pointerleave` of the wrap, a button down, a focus change or the host gate falling releases the hold), and keyboard focus. A touch that began while hidden and whose scroll then shows the rail does not become a jump on its old release. A pointer in the corridor or the popover is held by the live probe. A band that kept focus while hidden (a mouse focused it, so `:focus-visible` never matched, and the dwell ran out) sends no new focus event, so a NAVIGATING key (`RAIL_KEYS`, one list in the controller) on the band takes the focus hold before the protocol sees it: ArrowUp/Down, Home, End, Enter and Space wake and act at once, Tab, Escape and letters do not, and the hold lasts until blur. Pointer input stays refused while hidden.
- **Motion: one transition, on an inner layer.** `.turn-rail` (the inert column) and `.tr-band` (the 44px hit layer that `host.band()` measures and `admitted()` compares at a 0.5px tolerance) NEVER carry a transform: a fade-in that moved the measured layer would reject a press begun mid-fade (reviewer, #465). Only `.tr-paint`, which holds the ticks, animates and it is never a target (`pointer-events: none`, ticks included): the translated box reaches past the fixed band, and a press on that overhang or on a scrollbar's clearance belongs to what is underneath; the band alone takes input. It animates: `opacity` and a small `translateX(var(--turn-rail-shift))` from the edge, `--t-move`, ease-out, the same pair in both directions (the reason it is allowed an outro at all is in motion.md). The popover and the corridor stay fixed siblings after the column, outside any transformed ancestor. Nothing waits for `transitionend`: a press or a key during the fade-in commits once; a probe, a mouse or focus during the fade-out reverses it in place with no remount; a real resize still retires. Under `prefers-reduced-motion` the transform is dropped and only opacity fades. Retire sites are unchanged. `retire()` also drops the old reading's pulse and timer (`vis.reset()`); a hold that is still true (keyboard focus, a mouse in the column) keeps the rail shown, because it is a fact about now, not about the old reading. Only the gate falling (`vis.clear()`) clears every hold. Geometry retirement inside the component resets nothing.
- **A turn is what the anchor tracks, by one rule.** `askTurns` (hub-turns.ts) is the only definition of "a human message in the feed"; `blockKey` moved there too, and the markup's `isAsk` reads the turn set, so the rail and the user-message anchor cannot disagree on which message is which. An agent bubble is never a turn. Labels are computed only for the rows a preview lists, through the bubble's own pipeline (status note, quote, images; `[Image]` for a picture-only turn; the command text of a sent `/command`).
- **ONE tick is emphasised, and it is the probe's while a probe is open.** Idle, it is the anchor's `askKey` projection, read-only (the rail has no "current turn" rule of its own: a second rule would differ from `pickAnchor` in direction, visibility and the long-reply hold; a feed too short to scroll has no anchor and lights nothing). While a hover, a press-and-drag or the arrow keys are probing, the PROBED tick is the emphasised one and moves with the pointer tick by tick, like a picker wheel, and the anchor's tick goes back to rest; when the probe closes (leave, cancel, commit, Escape, retire) the emphasis returns to the anchor's. Two states of one tick atom (`--text` long for the anchor's, `--accent-ink` long for the probe's, `--text3` at rest), a `--t-fast` background change and a cut in length (a length is never animated: motion.md). The probe writes nothing: not `askKey`, `following` or `markSeen`. After a jump the emphasis is whatever the anchor says next, which can be a neighbour when several human messages are on screen (the anchor prefers the newest visible one) — the same as the double-tap jump (#304), kept rather than patched with a second selection.
- **ONE jump.** A click, a release, a popover row and Enter all end in `jumpToMsg(key)` (natural position through `rowTop`, sticky neutralised). It now reports `moved`, `in-view` (the start was already on screen, so it only re-seeds the anchor) or `missing` (not mounted: nothing moved, nothing is claimed).
- **Tokens and atoms only.** The hit column is `--turn-rail-hit` (44px, both screens); the paint is `--turn-tick-*`, the clearances `--turn-rail-inset` / `--turn-rail-clear`, all defined once in app.css. The preview is the popover surface (`menu-surface pop-layer`, one `menu-item` row, placed by `menuPlacementIn` with `side: 'left'` inside the feed-wrap so it clears the header and the composer, growing from the edge that touches the band) — NOT HoverCard: it is operable. It shows ONE row, the probed turn's first line at the bubble's own type step (`--fs-body`, up to three lines), and the footer 'Turn N of M[+] · time'; no neighbours. Being a single row measured from its content (one to three lines plus the footer), it is anchored to the PROBED tick (centred on its measured height, clamped into the feed-wrap box) and follows the probe without churn and without replaying the pop-in. The band-to-popover gap is a CORRIDOR, not a timer: an invisible element on the band's left, the width of the gap (`POPOVER_GAP`, the shared constant) and the height of the WHOLE band, part of the cluster band + corridor + popover that the hover lives in (a real element: a pseudo-element outside a clipping surface lost the pointer in the gap, reviewer #461). Only a `--t-fast` colour transition on the tick; no keyframes of its own.
- **A floating overlay that reserves nothing.** `.turn-rail` is absolutely positioned inside `.feed-wrap` at the inline end (right), between `--turn-rail-inset` at the top and `--turn-rail-clear` at the bottom, and the band (as tall as its ticks) is centred in that. The feed's padding, the bubbles and the reading position are exactly what they were before #461: the rail mounts with a plain `{#if}` (two human messages and a settled room), no class, no variable, no reading-anchor transaction, and a source pin forbids any rule of `.feed` or `.feed-wrap` from reading a rail token. The column is inert (`pointer-events: none`) except the band, so a wheel or a finger that starts beside, above or below the band reaches the scroller natively (no forwarder); only the band refuses the browser's scroll (`touch-action: none`), and only while the rail is shown (below). Ticks end at the column's OUTER (right, the screen's) edge, one token, `--turn-tick-edge`, the distance from that edge to the tick's outer end; the emphasised tick is longer and grows INWARD, so every outer end lines up (board #468). Owner, 2026-10-26: "这个快速消息滚动条在手机上可以更靠近边缘一些". The value is 24px on a desktop (the emphasised tick where the inner-aligned ticks had put it; the resting ones moved 6px toward the edge) and 10px under `any-pointer: coarse`, so the phone's ticks end 10px from the screen edge (they ended 30px, the emphasised one 24px, before). It is paint only: the 44px column, the band, the popover, the corridor and the fine adjust read the band's rectangle and do not move (measured, below). `--turn-rail-clear` keeps the band above the back-to-tail control, hit area included (bottom 12px + 38px + the 3px its `::before` overhangs + a gap; a source pin parses both rules). A classic scrollbar's width is read from the scroller (`offsetWidth - clientWidth`, `--turn-rail-edge`; 0 for overlay scrollbars and in headless Chromium, so the 8px desktop case is code-read, not measured) and the rail stands to its left; a scrollbar that appears or goes retires the rail. **The cost, accepted by the owner:** on a 390px phone the 44px column covers the right 34px of the user's own bubbles over the band's height, and a tap there is the rail's, not the bubble's; on a desktop there is no overlap (1280px: the user's bubbles end at 1228.8px, the column starts at 1236px). Measured in Chromium 152 (headless), 12 turns: the agent bubble is 336.7px wide at 390 and 1177.6px at 1280, the same as before #461; hit-testing above and below the band belongs to the feed, on the band to the band. **Tick edge, measured (#468, Chromium 152, 390px, 14 turns):** before, the resting ticks ended 30px and the emphasised one 24px from the screen edge; with 10px every tick ends 10px from it (24px: the emphasised one unchanged, the resting ones at 24). The column (346..390), the band, the popover (40..340 wide at the probe) and the corridor are identical to the pixel across the old layout, 10px and 24px. The touch row is a REAL coarse pointer: `playwright-core` (already in node_modules) driving the same Chromium 152 with `hasTouch` and `isMobile` makes `matchMedia('(any-pointer: coarse)')` true, and the unmodified stylesheet then computes `--turn-tick-edge` 10px with every tick 10px from the edge (fine pointer, 390 and 1280: 24px). The first build declared the override 340 lines BEFORE the default, so the later default won on touch too (a media query adds no specificity): measured 24px on that build, 10px after moving it below, and a source pin now holds the order. (An earlier row that set the token on the root by hand skipped the cascade and proved nothing about it.) The gesture-zone behaviour is the owner's phone row.
- **Input is one transaction per gesture, and it only previews.** `hub-turn-rail.ts` holds hover, press and key intents under one generation. Every handler first checks the host gate, the generation, the ordered turn keys and the band rectangle, and `commit` resolves the key against the CURRENT turns and clears every intent before the host moves: a second release, a trailing click, a repeating Enter or a second finger finds nothing. `pointercancel` and a lost capture cancel with no jump; a cancelled pointer's remaining events stay dead until it lifts; a touch has no hover. Mouse and pen drag outside the band and release anywhere; Escape cancels a press. The ground the rail was measured on moving is a retirement CALLED at the change as well: a window or visual-viewport resize (a keyboard, a header), the interface zoom (`app-zoom-change`), or a new size of the column, the band or the feed-wrap closes the preview and cancels a held press, so nothing stays at a stale position and a geometry that changes and changes back cannot bring an old press back (the rectangle compare at each event is the second line, not the first).
- **`retire()` is CALLED where the reading context changes, never inferred.** An effect watching a boolean cannot see A→B→A inside one flush, a counter can: `Feed.resetForRoom()` (every room selection, cached or not), Hub's `newReading()` (a jump, a return, a room switch; every write of `windowed` sits beside one), the one filter writer `setFilter`, destroy, and the host gate falling. `hub/TurnRail.source.test.ts` pins that every write of `windowed` and `filterAgent` in Hub.svelte sits in a function that retires. Evidence is two-tier and should be read that way: `TurnRail.test.svelte` calls `resetForRoom`/`retireTurnRail` by hand and proves the Feed wiring and the same-flush cases; `Hub.mount.test.ts` ("the turn rail's held press does not survive a room switch or a filter") goes through the page's own room list and agent-card double click, with the filter keeping the very same turns so only the called retirement can end the press. The turn set's key string is compared at every entry as well, so a prepend, a human append or a removal under a held press cancels it without a call. An agent-only update (same keys) retires nothing.
- **Stated limit (owner/orchestrator, 2026-10-24):** a `visible` hide followed by a show inside ONE flush (the page is written at ~35 sites in App.svelte) never paints and changes no turn, so no reading context reached the person. The gesture survives it and `commit` still resolves the key against the current turns behind the gate and generation (fixture: "a hide then show inside ONE flush"). A real hide then show, across tasks, retires through the gate edge.
- **Every loaded turn is reachable by touch.** Ticks compress the DRAWING (`tickCapacity`), never the turns. A press maps absolute once; after that the scrub is an integrator whose factor grows as the pointer slides away from the band (LEFT, toward the feed) (one pixel then moves at most one turn at the far end), carried across every change so nothing jumps. The price: after a fine excursion the lit preview tick and the finger can sit offset until the next press. `hub-turns.test.ts` reaches EVERY index with integer pointer positions, including feeds far above the band height squared.
- **Keyboard and assistive tech.** The band is `role="slider"` (vertical, `Tab` leaves, handled keys do not scroll the feed); focus-visible opens a preview of the current turn, ArrowUp/Down/Home/End move it, Enter or Space commits it, Escape closes it. `aria-valuenow`/`valuetext` follow the PREVIEW while one is open ("Turn N of M: label"). Focus never enters the popover (rows are not tabbable; a press on it never moves focus) and an outside press never steals focus back. A preview is a Hub back layer, right after the context menu.
- **The count is the LOADED feed.** "Turn N of M" counts the turns loaded; while older history can still load it reads `M+` and says so ("older history is not loaded yet"); never a total the feed does not know.
- **Unmeasured:** the Android system back-gesture edge zone, now at the RIGHT edge (the OS owns it on both edges, CSS cannot see it; the ticks now end 10px from the screen edge on touch, which puts a finger that aims at a tick inside the zone more often: the OS may take it as a back gesture, which arrives as a `pointercancel`, zero jump, already handled. This is the price of the owner's request, to be judged on the phone, and the touch value is one token to move back in; the whole column is not claimed to be outside the zone either); real touch on a phone (Chromium here has the mouse only: touch-action and capture are verified by computed style and by the mount fixtures, not by a finger); a classic scrollbar's width on a desktop (headless Chromium has none).

### Native resizing retains the last stable reading snapshot (#135, 2026-09-09)

Changing the callback alone cannot recover an old position. On Chromium
152.0.7977.64, the same compact 390 -> 370px experiment measured
519.1875px displacement with the old window callback, 519.1875px with only
`ResizeObserver` substituted, and 0.1875px when the prior stable snapshot
was supplied to the transaction. Both callbacks read the new box.

Feed now keeps one room/element-tagged reading snapshot and observes the
scrolling column's content box with one `ResizeObserver`. The window
resize listener is removed. Explicit drawer/history mutations capture a
fresh snapshot; native box changes supply the retained one to the SAME
`withReadingAnchor` transaction. Once its two Svelte settles and fold
measurement complete, a settled tail is written before paint, or the
history row is restored. Each await checks the captured room and element.

The snapshot uses the existing `ui/indicator.ts` `boxFromOffsets` layout
coordinates, not transformed client rectangles: caching mid-intro left
about 4.8px of animation in the initial prototype. Sticky rows, including
the filter label, cannot be references. The search walks from its previous
row, avoiding a whole-history scan on ordinary scroll frames. The native
resize acceptance bar is 1 CSS pixel, including offset rounding.

Scroll/settled render, disclosure, image and font updates maintain the
snapshot but do not introduce another resize writer. While box dimensions
differ, neither a queued capture nor a layout-generated scroll may replace
the pre-resize snapshot or the live tail decision. A completed transaction
records the new size, so the observer does not repeat a drawer's work.
Hidden views disconnect the observer and retain the snapshot; reconnecting
on show handles a size changed while hidden. A room reset clears it, and
zero-sized boxes never replace a usable snapshot.

The existing cached-image room-return gap/following issue was kept separate
as #137 (resource completion below). Resize tail checks first establish the
live-tail state; #135 did not fix that room-return behavior.

Verification: the original 519.1875px regression fails the 1px check before
the fix, then measures -0.8125px after it. Width/height changes, container-only
resizing, hidden/show, a native scroll clamp, filtered history, room resets
and established live tail pass across desktop/compact; the six-variant
reading matrix still passes. The negative control keeps RO but drops its
retained-snapshot argument: 519.1875px returns and fails. Restoring the
argument returns green. A mounted observer spy verifies one registration
across data updates and disposal on unmount; it does not simulate geometry.

### Image completion preserves live tail after settling (#137, 2026-09-09)

An image can acquire its intrinsic height after the room's initial tail
write. Feed's load/error capture previously only updated the reading
snapshot, leaving the physical tail behind. This is not cache-specific:
on Chromium 152.0.7977.64, a controlled cold HTTP image grew from a 2px
border-only box to 82px and left exactly 80px of gap. A decoded data-URL
room return reproduced the same gap intermittently; warm HTTP cache often
made the dimensions available before the initial write. Cached load events
still fired. `following` could remain true at the wrong physical position,
or a subsequent scroll could turn that gap into history intent.

Feed now captures the room, element and tail intent at resource completion,
awaits Svelte's `settled()` (capture precedes ChatImage's loaded/error update),
and uses the existing `writeTail` only if the identity and live intent still
hold. A history reader only updates the existing reading snapshot. The
writer's visibility gate still defers hidden jumps to the existing show
path. No timer, extra observer, image-size estimate or second tail writer
is introduced; `following`/`newBelow` remain parent-owned bindings.

The real-Hub mount regression fails before the fix and proves load/error
wiring and fallback-before-write ordering, without inventing jsdom geometry.
Chromium checks cold loads, HTTP/data cache returns, filtering/resizing before
return, native history scrolling with news, hidden loading/show and outgoing
room completion across desktop/compact and light/dark/reduced motion.
All 48 tail checks finish at 0px. Restoring only the old capture-handler
wiring fails the mounted regression and restores the 80px cold-load gap;
restoring the handler returns both checks to green. Node 22.23.2,
Svelte 5.53.5 and Vite 6.4.1 were used for the isolated build.

### A layout mutation goes through `withReadingAnchor`

the terminal drawer regrids the columns and every message rewraps, so the same scrollTop points at different content and the reader's message drifts (owner, 2026-08-20). Scroll anchoring is OFF on purpose (`overflow-anchor: none` ended the held-ask blink), so the helper re-anchors by hand — topmost visible block, same element back at the same offset after `tick()`, sticky variants skipped as references (a pinned rect does not move with the flow), tail stays tail. All drawer toggles route through `openDrawer`/`closeDrawer`; `Hub.source.test.ts` counts bare `termOpen =` writes.

**The set of live agents is a layout door too** (board #301, ruling 301-10). Measured in the tier's Chromium (`hub-age.mjs --tail-trace`): after a burst of pushes the page settled 28 to 29 px short of its tail, still `following` (under `TAIL_GAP`) and with no to-tail control, on main and on the bound's tree alike: the newest run's steps lane OPENED (65 to 93 px) when the roster's answer marked its agent live, about 300 ms after the last push and so after the last tail write, and nothing re-took the tail (a roster change is not a merge, a push, a poll, an image, a font or a resize of the box). The Feed now derives the live set (the names whose state is live, by `isRunning`'s own `stateIsLive`) and ONE effect on that value alone calls the existing `scrollToTail()` untracked: a change of who runs re-takes the tail through the one follow, with its own guards (following, not a history window); a roster answer that changes nothing of the live set schedules nothing (a roster edge is the dearest event at the desktop width). Pinned by `Hub.bound.mount.test.ts` (mutants: the door removed, and the effect on the whole roster, both red). Pre-existing and unchanged: a reader who starts to scroll away in the one frame between a scheduled tail write and the write is pulled back, for every caller of the follow.

**The echo of the page's own tail write keeps the follow** (board #306, ruling 306-1 with notes 12 and 14). `following` has ONE writer from geometry, `onFeedScroll`, and it judges each scroll event by the gap at the moment the event is handled. A tail write's own scroll event comes a frame later (in the tier's Chromium under slowed frames, up to about 250 ms later). When the page GROWS in that window, the late event saw a gap over `TAIL_GAP`, wrote 'not following', and closed every door: `scrollToTail`'s guard, the push's `newBelow`, the bound's `mayCut`, the live-set door. Measured (`hub-age.mjs --follow-trace`, fresh desktop pages then a 51-push burst, 8 cells a run): every stale event came at OPEN. A growth of 7,825 px (the activity page's lanes) healed by itself, because `readActivity` had already queued its own tail write and a browser runs scroll events before animation frames; an arrival in the window heals the same way. A growth of 153 px (most rows about 2 px taller, no row added) had no write of its own and stranded the page: under `--slow` 5 of 8 cells (run 20261215T103434Z-00836e4d, main a5570584 plus the script) ended at 151 rows, 20,237 px above the tail, the cue shown, never cut; without `--slow` 0 of 8 (run 20261215T104254Z-c4d171e6). What grew it, inferred from the feed's mutation record (run 20261215T121203Z-651fb770): 731 child-list changes in message bodies and 87 in message heads since the write, with no row added, that is the bubbles re-rendered after the first page landed. Which answer, inferred by timing from the stand-in's answer log (run 20261215T125502Z-43db84d6, probe 9fa51312 on main's product, a count of one cell): the roster's first answer (`hub_agents`, read by Hub's `readAgents`) is the ONLY answer that landed between the tail write and its event. In every healed cell, `hub_activity` landed there too. The re-render is the Feed's bubbles drawn again from the roster's names; which part of a bubble grew is not separated. THE RULE: `writeTail` reads back the position it produced and STAMPS it, but only when the write moved the position: an unchanged assignment fires no scroll event, so a stamp armed by it would wait for the person's scroll (validator's probe, receipt 20261215T120713Z-b115eb86). The first scroll event that ARRIVES consumes the stamp, before the resize return, whether it is handled or not. `resetForRoom` clears it. The feed's element lives with the component, so a new element comes with no stamp. An event at exactly the stamped position, while following, is that write's ECHO and not the reader's move: `tailAfterScroll`'s echo input keeps the follow. When the gap is at or over `TAIL_GAP`, the page re-takes the tail. The re-take is the SECOND place that queues `writeTail` (`retakeTail`), beside `scrollToTail`. `scrollToTail` is unchanged for every caller and checks only when it queues. The re-take checks when it RUNS: the same room and element, still following, not in a history window, and the position still the stamped one. A reader who has moved meanwhile, even with their event not yet handled, is never written over. `writeTail` stays the one writer of the position and of `following`. Pinned by the three #306 rows in `Hub.bound.mount.test.ts` and `tail-echo.test.ts`. Their mutants: the position check dropped; the stamp armed by a no-op; the stamp consumed only past the resize return; the stamp kept across a room switch; the re-take without its position check. NAMED LIMITS: a person's scroll that leaves the stamped position and returns to EXACTLY it inside one coalesced event, before the echo is consumed, is taken for the echo, because equality is not provenance (staged by script only: 500 to 380 to 500 in one event). Growth of `TAIL_GAP` or more that lands AFTER the echo was consumed, with no write of its own, leaves the page following but short of the tail until a door re-takes it, and any later scroll event then writes 'not following' as before (the reviewer's note 6, point 4). This rule does not cover it. At a room's open it was not met in the fixture: on the fix, once the open had settled and before the first push, 32 of 32 desktop cells stood at the tail, following, with a gap of 0 (two runs with slowed frames and two without; stand-in gateway, 1280 px, headless Chromium; #306 note 41). Not staged: a room whose first roster answer lands after the activity read's own tail jump; the phone width; a device.

**A font is a layout mutation that arrives through no other door** (board
#189, found by codex during #186). The reading transaction had three
entrances: a block change, the feed's own `ResizeObserver` (the container's
content box), and web-font completion (`document.fonts` `loadingdone` — which
only re-captured the reading). A global font-role change (`uiFont.set`, the
Settings font picker) rewrites `--font-ui` on `<html>`: every bubble re-wraps
and the scroll content grows, while the container does not resize, no block
changes, and a SYSTEM family fires no `document.fonts` event at all (0 events,
status `loaded`). Measured in Chromium 152 on the isolated Hub fixture, 24
messages: at 390×844 `uiFont.set("DejaVu Sans Mono")` grew `scrollHeight`
2563 → 2795 with `scrollTop` frozen at 1839 — a 232 px tail gap under a feed
that still believed it was `following` (so no to-tail control either); at
1440×900 the same swap left 28 px (codex's message set left 457 / 0). Now
`fonts.apply()` announces every role swap on `document` (`tmux:font`,
`FONT_CHANGE_EVENT`), and the Feed routes that event AND `fonts.loadingdone`
through the ONE `withReadingAnchor` transaction: following re-measures the
fold and re-takes the tail; a history reader keeps their row. After: gap 0 at
both sizes; a reader at scrollTop 300 kept their row at the same −71 px offset
through the swap. No timer, no second tail mechanism. `Hub.mount.test.ts`
drives the event with a grown `scrollHeight` (red on main with the measured
232 px gap) and, for the history reader, gives every row a box (100 px, then
120 px after the swap) so it asserts the reader is back on the SAME ROW at the
SAME OFFSET (row 3, 30 px in → scrollTop 390), not merely "not the tail"
(codex's P2 on the first cut); the live measurement above (−71 px → −71 px)
is the evidence that the stub's shape — rows grow, the offset holds — is
reality's. `Feed.source.test.ts` pins the single handler for both signals.

**The reading filter is a layout mutation too, and it REMOVES rows** (board #195; the owner, 2026-12-06: "取消'只看 Agent'这个会话时，上下的位置感觉跳到了很早之前的某一个位置"). Hub's one writer `setFilter` swapped the rendered list in place and nothing re-anchored: the same scrollTop pointed into a list of another length. Measured on the real Feed in the pinned headless Chrome (240 messages): clearing the filter moved the message being read 9267 px on desktop 1280 and 20319 px on phone 390 (the top landed on m34 / m42); turning it on skipped 30-60 messages. Now a READER's switch (`source === 'user'`: the card's double-click, its menu, the search token's x, Back, Only mine, a reply's switch) runs everything it changes, the list, the turn rail's retirement, the search face and the recipient, as ONE mutation inside `withReadingAnchor`; a search jump's own clear (`{ jump }`) is not anchored, its hit places the reading. The filter switch alone scans the survivors (`withReadingAnchor(mutate, null, true)`; a regrid, a font or a prepend restores its reference exactly as before): it captures every readable row with its offset and how many of its pixels are on screen, and after the mutation `holdingRow` chooses the row that holds still: the surviving row with the MOST PIXELS ON SCREEN keeps its own offset (ties to the upper row; ruling 195-3: what the person mostly sees does not move, which also keeps an expanded reply that fills the screen while the next message begins at the bottom, the reviewer's case; an earlier cut held the first row whose top was on screen and would have pushed that reply away). The row a switch held is held again by the next switch while the reader has not scrolled (any scroll clears it), so a round trip comes back. If nothing on screen survives, the nearest survivor of the reference, the first below it (the next thing to read), else the nearest above, takes the reference's offset. A row that did not survive is never chosen, so the head of history never is; at the tail the following branch keeps the tail and the follow. Clearing a filter never needs another page: the filtered list is derived from the same loaded messages. Pinned in a real browser by test:browser's reading cases (testing.md § test:browser), and in source by `Hub.source.test.ts` (every door ends in the anchored writer) and `Feed.source.test.ts`.

**The drawer has TWO partitions** (owner, 2026-08-28: "右侧边栏，可以展开文件浏览器的分区，类似展示 terminal 面板一样的逻辑"): `drawerView = 'term' | 'files'`, one width handle, a header toggle per partition (on the phone the files toggle JUMPS to the Files tab instead — the same translation the terminal toggle makes to the Terminal tab). The files partition embeds the REAL `Files` component (`session={selected}`, per-project cwd via its module-scoped parked map) in `singlePane` mode — the drawer is 320–900px of a WIDE window, so Files' window-width split heuristic lies there (owner, 2026-08-28: "类似手机的单页模式，不用做成左右分屏") — and its head carries a maximize button that hands the drawer's cwd, and the file it shows (#479), to the Files PAGE (`openFilesTab` → App sets `filesSession` + a `{path, file, n}` `navRequest` the page instance consumes; `loadDir` got a `seq` guard so the newest navigation always wins); the terminal body hides under `visibility: hidden`, never `display: none` — a re-laid-out terminal would resize the pane and make the agent repaint (the `.keep-rows` lesson) — and an Esc originating inside `.files-body` passes through (closing would unmount an open editor mid-edit), the same territory rule as `.xterm`.

### The drawer hands over the file it shows (#479, 2026-10-28)

The owner pressed the drawer head's maximize ("Open in Files tab") on a
playing video and the Files tab opened on the list: Hub passed
`drawerFilesDir` only, so the page's `navRequest` took its directory branch.
Files now exports `currentPath` beside `currentDir`, a read-only projection of
its own view (the file of a preview, editor or info card; '' in a listing and
the git/local views), and `onfiles` passes it as `openFilesTab`'s third
argument into the existing file branch (`openFileRef`). The player's own full
screen was not the cause: in headless Chromium 153 against main 3a10184b it
kept the preview on the page and in the drawer, leaving by the Exit button and
by `document.exitFullscreen()`, and across a 1920x1080 resize while in it. Not
measured: a real Escape (a synthetic one did not leave full screen there), the
Mac app, a real window full screen.

The same field rides Files' parked position, so a drawer that dies under a
760px window wakes on its file. The park is a PATH: the wake re-opens it
through `openFileRef` (stat, a fresh signature, no autoplay, never an edit
buffer), only after the follow rule kept the parked cwd and its listing
landed, and only if no navigation happened since: the wake holds the fileNav
generation taken right after the instance's own listing starts, and any
intent (a file, a link, a directory step, Back, a request) moves it. A choice
still waiting for its stat or content, or one that failed, is therefore never
taken back by the older park (review P1: checking only the view and cwd let
the wake reopen A over a B whose stat was in flight). A request is taken once
per server's Files record (`memory.consume`, by identity), not per instance:
the remounted drawer receives the `drawerFilesReq` its previous instance
already took, and replaying it overrode the file browsed since. So every
request is a new object; changing `n` on the same object asks nothing new. A
missing file shows the existing miss once. A session switch inside one Files
wakes the same way, so a project returns to its preview as well as its
directory: the park restores what it keeps, the cwd already comes back on a
switch, and dropping the file there would be a second rule (orchestrator
ruling, 2026-10-28). `Files.mount.test.ts` (remount cases)
and `Hub.mount.test.ts` (the real maximize) pin it.

### The drawer goes beside the chat only when both fit (board #132, design record #131, 2026-11-15)

Owner, 2026-11-15, the foldable's inner screen held landscape (≈776×717 CSS px): "被识别成了完全的桌面模式，整个排版比较乱，很多按钮都错位了". Measured (#131): every page fitted there except Chat with its drawer open, because the grid let the chat column fall to 280 px while its head needs 324 px (fine pointer, 28 px tools) or 414 px (coarse, 44 px tools) to keep the project name, its chevron, the path and the tools whole; below that the name vanished and the chevron lay on the path (on touch with the sidebar shown, already below a 1100 px viewport). Rule (`hub/drawer-fit.ts`, one pure function, the minimums as named constants): the drawer (Files, Terminal, Board) is drawn BESIDE the chat only when the Hub's width − the sidebar as it is now (0 collapsed) − the chat head's minimum ≥ the drawer's own minimum, 320 with a fine pointer and 332 with a coarse one (its SideHandle clamp; #153: on touch the board head's switch and three 44 px buttons need 330 px of row, so the drawer is never narrower than its own head; leader note 12; at the owner's 776×717 and 717×776 nothing changes, the drawer was already not beside there). Otherwise the drawer buttons open those PAGES, the compact Hub's own path (`noDrawer = compact || !besideFits`), and claim no disclosure. The grid's chat floor is the same constant (`minmax(var(--chat-min), 1fr)`), so when beside the chat keeps its head and the drawer yields down to its minimum (320, 332 coarse). An open drawer that stops fitting (a resize, the sidebar shown) is not drawn; its intent and the project's drawer pref are kept, so it returns when the room does; the #126 store keeps any Files edit. Judged on the Hub's own width, which drawing or hiding the drawer does not change, so a resize at the boundary cannot flap. The sidebar term is the width the sidebar asks for (`--sidebar-w`), read whenever that root style is written (its handle, App's restore): the handle resizes no element the Hub observes (validator-2, #132 note 5: a 420 px request left the drawer drawn at 305), and the rendered track would make the rule depend on its own outcome, since it yields while the drawer is drawn and sweeps every width while the sidebar collapses. The observers live in `hub/drawer-fit.svelte.ts` (`HubLayout`), the Hub only reads it. Back and Escape act on the DRAWN drawer only (`drawerDrawn = termOpen && !noDrawer`): a drawer the rule hides is not a layer, so they reach whatever is visible next and its intent survives them (reviewer, #132 @4c381904: Back consumed an invisible drawer and cleared the project's saved one). Measured after (Chromium 148, touch, sidebar collapsed / shown): 776×717 page / page; 800×700 beside (chat 414 + drawer 340) / page; 900×820 beside (414 + 440) / page; 980×740 beside (414 + 520) / page; 1280 beside / beside; mouse 800×700 beside (324 + 430) / page; 717×776 and the phone unchanged (compact). The chat head's name is whole in every case; the pinned ask never covers the composer. Pins: `drawer-fit.test.ts`, `Hub.drawer-fit.mount.test.ts`, `Hub.source.test.ts`.

### The drawer's board offers the Dashboard, kept once shown (board #147, 2026-11-17)

The owner, 2026-11-17 02:10: the drawer's board should show the Dashboard too.
Its board partition is mounted at its first showing in an open drawer and kept,
hidden, until the drawer stops being drawn (the terminal body stays laid out
for xterm, Files stays conditional); its close goes through the board's one
guard, so an edited page field or an unsaved issue edit asks Keep/Discard; a
page link opens the drawer's Files partition and its Back returns to the board
partition (the `files` back layer). The head names the project the board
shows, and since #153 carries the board's Dashboard · Kanban switch directly
left of + (Board's own snippet, handed up; the body has no switch row). Rules
and the two-instance cost: dashboard.md § In the Hub drawer. Pinned by
Hub.drawer-board.mount.test.ts and Board.drawer.mount.test.ts.

### Drawer widths are bounded requests (#158, parent #154, 2026-09-10)

The open-drawer grid treated both side widths as fixed tracks. At 1000x800,
46px rail + 240px sidebar + 280px chat floor + 520px drawer reached 1086px;
maximize and close were outside the viewport. Both side tracks now use
`minmax(0, requested width)`. Chat keeps its 280px floor and takes the
remaining space. CSS allocates the available container width, without a
second sizing controller, breakpoint change or resize-triggered navigation.

Since board #174 the three tracks are always declared and each side track is
`minmax(0, requested × open factor)` — the factor (`--side-open`,
`--drawer-open`, registered `@property` numbers) is what the partition motion
animates, so the yield formula is the same at rest and mid-move; see
motion.md principle 8. The existing SideHandle still writes the requested
320-900px drawer width (332-900 on a coarse pointer since #153; default 520); the actual track can be smaller. Neither saved preference
is clamped by layout, so widening restores it. Both side tracks must yield:
at 761px with a 420px sidebar, yielding only the drawer leaves it 15px wide
and still loses its actions. The bounded grid gives each side 217.5px.
Explicit toggles retain `withReadingAnchor`; native track changes use Feed's
existing resize snapshot. Drawer mounts, terminal gates and Back are unchanged.

Chromium 152.0.7977.64, Node 22.23.2, Svelte 5.53.5 and Vite 6.4.1:
the actual worktree bundle at 1000x800 measures a 434px drawer ending at
1000px, with maximize at 926-954px and close at 962-990px. Desktop
761/800/1000/1440px, container-only resizing and SideHandle drag/key/reset
retain width preferences; 19 history-anchor checks stay within 0.5px and
live tail stays at tail. The source contract and real geometry fail first.
Restoring only the fixed sidebar fails the contract and puts close at
809-837px in the 761px browser case; restoring the bound passes both.
Twelve further light/dark desktop/compact fixture states mount Hub directly
from the `5d847127`-based worktree. Desktop header clicks exercise Terminal
and Files, then the Board button's `drawerView = 'board'` branch
(`.board-body`, with an empty route recorder). This checks that component
branch, not the full App's Board-tab handoff; the compact cases check only
Files handoff. Xterm retains its instance on switching/resizing, suppresses
hidden writes, replays on return and disposes on close. The browser fixtures
use fixed RPC responses. All 751 frontend tests, svelte-check and the
production build pass. No Android
or native desktop build was exercised.

### An image is a reference, never bytes

`tmm send --image <path|url>` (repeatable) resolves the reference for a reader who is elsewhere (URL passes through, `~` expands, relative → absolute against the agent's cwd) and appends `![](src)` to the body. The room stays a log — no base64 in a message. The HUMAN's half is the composer's `+` (owner, 2026-08-26; a low-presence transparent dashed circle, same day): ANY file type attaches. An image is downscaled client-side to ≤1568px long edge (Claude's optimal, under GPT's 2048 cap), encoded webp (jpeg where WebKit can't encode webp — the blob's type decides the extension) and lands as `<ws>/.tmm/uploads/<id>.<ext>`, referenced `![](path)`; every OTHER file (PDF…) lands BYTE-IDENTICAL as `<id>-<its_own_sanitized_name>` (`uploadFilePath` — de-spaced, separator-stripped; 32 MB cap per RPC). The composer NEVER shows the path (owner, 2026-08-26: "消息框内部不展示完整的上传图片的 markdown 格式路径，就用一个 Image 的 placeholder 代替"): attachments stage as THUMBNAILS under the textarea (44px, the picked file via object URL, numbered; a file keeps a name chip), ✕ unstages, a project switch clears the staging. POSITION is carried by a visible token: attaching inserts `[img:n]`/`[file:n]` at the CARET (owner, 2026-08-26: "要让我能够看到图片插入的相对位置在哪里" — a textarea cannot style spans, so the token IS the marker, matching the thumbnail's number badge), and send() swaps each token for `![](path)`/path IN PLACE so the prompt keeps the image exactly where the words put it; a token the user deleted falls back to appending its ref (an attachment never silently vanishes), removal strips the token, and a failed post restores chips and text. In the feed, an agent's images render INSIDE the bubble (`.shots` in `.m-body`, before the floated meta trailer); a human message's images are behind its fold (board #372, below; a sent `/command` folds on its ARGUMENTS only: a picture does not make a command fold, it follows the command's own folded state, shown when the arguments fit and behind Expand when they are cut, the same held or in flow): a folded one shows its words, an `[Image]` line (`[Image] ×2` for several) and Expand, and the strip appears only once it is expanded — the same in flow and when held. Self-gitignored dir; `imageId()` = time36 + uuid slice; send() delivers the PATH into the agent's pane like any other line. `splitImages` also extracts BARE image refs (http(s) URL or absolute/`~` path ending in an image extension, start-boundary-guarded so `/tmp/a b/shot.png` never yields a bogus `/shot.png`): alone-on-a-line folds into the image strip, mid-sentence keeps the prose AND renders, markdown+bare duplicates render once. The client pulls those refs out of the markdown (`splitImages`) rather than letting the renderer emit `<img>`, because a filesystem path is not a URL a webview can load: `http(s)`/`data:`/`blob:` go straight in, everything else streams through the signed `/dl` endpoint the file browser already uses, and an unresolvable ref renders as the ref itself. **The signature belongs to the FETCH, not to the render** (board #175, owner 2026-09-11: every older image in the room wore the amber failed chip — `ChatImage` minted the `/dl` URL the moment the message rendered while the `<img>` was `loading="lazy"`, so a message that landed while the reader was elsewhere was fetched minutes later with a signature that dies at 60 s, `DL_TOKEN_TTL_SECS`, → 403 → failed): the URL is minted when the image NEARS the viewport (an `IntersectionObserver`, root margin one screen — it IS the laziness, `loading="lazy"` is gone), a load error re-signs exactly once before the reference is declared failed (Files' re-sign-on-retry rule, never a loop), and the Lightbox receives a URL signed at the tap, never the thumbnail's. Pending, the host names the reference in grey; `ChatImage.mount.test.ts` drives a hand-made observer and counts signatures: none at render, one on intersection, one on error, one per view, none after the second error. Tapping a chat image opens the in-app `ui/Lightbox` (owner, 2026-08-26: "看图片的支持" — a new browser tab is not viewing): pinch-zoom/pan/double-tap/wheel, dismissed by backdrop tap (a tap whose gesture started unzoomed and did not change the zoom, #449; file-handling.md § An image preview opens the one Lightbox), Escape, ✕, the back gesture (topmost entry in Hub's onGoBack chain), or an unzoomed SWIPE — the drag carries the image, shrinks it and thins the backdrop with distance, releases past ~80px close it, short ones spring back (owner, 2026-08-27: "再一划这个图片，它就自动缩小了"). Feed images render as small THUMBNAILS (`.ci` ≤300×180 — the Lightbox is where an image gets big), composer attachment thumbs open the same viewer, and when a viewer is provided ChatImage renders a BUTTON, never an `<a>` — an anchor to a /dl URL is a tap away from a download ("不是说我点击图片去下载了一个图片"). Chat markdown renders LaTeX (same owner request): `core/markdown.ts` holes out code, feeds RAW TeX to KaTeX (all four delimiter families `$…$`/`$$…$$`/`\(…\)`/`\[…\]`), and splices the rendered HTML back AFTER marked so the escape can't touch it; dollar-inline follows the pandoc money guards so "costs $5, earns $10" stays prose, and no formula body may cross the `\x00` byte that marks a holed-out code span — `cost $5 and \`code\` is 3$` used to hand KaTeX the placeholder and lose the code (2026-09-03). KaTeX CSS is imported by Feed.svelte, never by markdown.ts (which runs under node --test). Link and image targets pass the scheme guard in `core/markedSafeUrl.ts` (see `conventions/frontend.md`, rule 13): text escaping alone does not protect an `href` attribute.

### A chat image's viewer can save its file (board #447, 2026-10-22)

Owner: "我在图片消息里，点开预览放大图片的时候，应该有可以直接下载的按钮". The thumbnail is still a BUTTON, never an `<a>`: a tap opens the viewer and never downloads. The viewer (`ui/Lightbox`) gets an explicit download control beside ✕, offered only when the picture is a SERVER FILE (a path reference). The URL the viewer shows and the reference its download saves are ONE record taken at the tap (`ChatImage.view()` takes `ref = src` before the signature is asked for; the Hub, like Board, accepts only the answer to the latest tap through `hub/view-claim.ts`), so a late signature or a changed prop cannot show one picture and save another. The download goes through the Files page's own attempt (`files/save-file.ts`): a fresh signature at the download tap, the same sinks, the same save path, the same Downloads record; its feedback is the one `OperationFeedback` inside the viewer, bound to that open. http(s), data and blob references (and the composer's attachment thumbnails, which are local blobs) show no control. The Hub retires an open viewer, its claim and its feedback on its own `visible && scope.eligible()` gate, because a hidden Hub is not destroyed. The rules and fixtures: file-handling.md § The viewer saves the file it shows.

### A path reference in a bubble is a DOOR, not a dead anchor

Agents talk in file paths — `[temp/AGENTS.global.draft.md](/local/…/temp/AGENTS.global.draft.md)` — and marked renders a schemeless href as a plain `<a>` the webview would 404 on. Board #99 (owner: "这种路径引用，最好能够点击直接右侧侧边栏文件预览打开"): the bubble's click handler consumes a PATH link first. `core/path-links.ts` owns the shared classification and path decoder: `#anchor`, `//host`, HTTP(S) and mailto keep their existing behavior, while paths lose `#Lnn` and grep-style `:line[:column]` suffixes. A relative path resolves against the project's DECLARED path (board #181; `fs_cwd` only for a session with no project declaration), captured at click time; `~` is expanded by the server. Desktop routes into the RIGHT DRAWER's embedded Files via `drawerFilesReq` (`{ file, n }`); compact hands off through `openFilesTab`. Files opens through its existing stat/previewability/recents path, positions the parent listing and retains the previous preview for Back. The path route wins over the bubble's tap-toggle (`.m-acts`).

Board #106 (2026-09-09, Chromium 152): ordinary clicks actually opened BOTH
Files and a browser tab, because the App capture handler externalized resolved
path hrefs before this bubble handler ran. External classification now uses
the literal URL, not a filesystem path resolved against the HTTP origin.
Primary, Cmd/Ctrl and middle clicks all use the shared path handler; Hub's
Back handler delegates into the Files drawer before closing it. See
[file-handling.md](file-handling.md#file-references-stay-in-files-106-2026-09-09)
for preview/iframe routing and the event-order evidence.

**A bare path is the same door (board #431, 2026-10-20).** The owner asked
for better recognition of the file paths in chat ("对聊天会话里出现的文件路径
链接内容做更好的识别 … 现在的文件路径识别还不完善"). Agents write paths as
plain text far more often than as links: `src/lib/hub/Feed.svelte:118`,
`/tmp/val422/h2/`, `~/.config/tmux-mobile/config.toml`. `core/path-grammar.ts`
defines what a path is, and `core/markedSafeUrl.ts` renders one as the SAME
`<a href="path">` a markdown path link produces. Everything above (the
decoder, `:line`, the project-relative resolution, the drawer/tab routing and
the click priority) is unchanged. There is one mechanism, so the feed scans
for nothing itself (pinned in `Feed.source.test.ts`).
- **The grammar** has four forms, each with an optional `:line[:col]`:
  absolute with at least two slashes (`/compact` stays a slash command), `~/…`,
  `./…` / `../…`, and workspace-relative (at least one slash, a file-like last
  segment, a first segment that is not a domain). A path starts with an
  ASCII character and never after a letter, digit, `/`, `.`, `:` or `@`.
  Letters of any script may sit INSIDE it (board #100, owner 2026-11-09: "这
  里的有中文的文件路径，好像有问题": pi-2's tool row
  `/tmp/fontctl-preview-f6u3hm48/乐米月萤宋-preview.png` linked only
  `/tmp/fontctl-preview-f6u3hm48/`, so a tap opened the directory): a run of
  non-ASCII letters or numbers (by Unicode property: Alphabetic or \p{N},
  so `〇` counts; never punctuation or a fullwidth form) joins the path when
  the rest of the token carries a PATH SIGNAL, a further `/` or a `.` + an
  ASCII letter or digit, sentence dots dropped (`中文目录/file.txt`,
  `报告.pdf`, `报告v1.pdf`, `文件2026.md`, `中文Dir/file.txt`, `〇号.csv`,
  `~/文档/x.md:12`). A run whose tail is a bare letter or digit, or nothing,
  is prose in every path form, which is why the old rule stopped at every
  CJK character: `/foo/bar已更新`, `/foo/bar已更新.`, `/tmp/a.rs第3行`,
  `~/a.rs第3行` and `src/a.rs第3行` end before the CJK (rounds 1-2,
  orchestrator notes 7 and 13). CJK punctuation and fullwidth forms always
  stop a path. A URL LINK still ends at its first CJK character, but its run
  up to whitespace, CJK punctuation (U+3000-U+303F, its letters and numbers
  excepted) or a fullwidth form stays the URL's: `?q=中文Dir/file.txt`,
  `?q=〇号Dir/file.txt`, `?q=𠮷野Dir/file.txt` and `?q=中文☃野Dir/file.txt`
  link no local path. The URL OWNS that run (round 4, orchestrator notes
  33-35): the renderer's URL token consumes it, links only up to the first
  CJK character as before and renders the rest as text, and the Files
  parser holes the same run, so no emitter (a bare path, a code span, a
  Markdown link) ever sees inside it: a backticked path or a `[x](docs/x.md)`
  link glued into the run references nothing (`https://h.dev/a中[x](docs/x.md)`
  linked `docs/x.md` before this contract), while the same constructs after
  a space or CJK punctuation are their own. URL termination and path-run
  admission are two predicates, and both classify whole code points (round
  3, orchestrator note 20: a symbol had ended the mask, and the TS mask had
  split the astral `𠮷` into halves). Dates, fractions, `and/or`, `github.com/a/b.js`
  and URL queries are not paths. The rows of `path-grammar.cases.json` are the
  contract, run by the TS test and by #432's Rust twin.
- **Where it applies:** prose, and an inline code span whose WHOLE content is
  one path (`cargo test src/a.rs` stays plain code, so a command stays a
  command to copy). A code span also takes a workspace DIRECTORY, two or more
  segments and a trailing slash (`lab/out/x_audition/`, board #443, owner
  2026-10-20 screenshot): backticks are the writer marking a name, while prose
  `foo/bar/` stays text because it is too often prose. `codeSpanPath` is that
  rule; a corpus row's optional `code` field pins it, and Rust's
  `code_span_path` reads the same rows, so Files mode lists the directory the
  bubble links (`message-paths.cases.json`). A linked
  code span already wears the link colour (`.md a`, measured in the running
  Hub, #443; the underline appears on hover only since #478). Fenced blocks are never linked, and neither is anything in
  a link's or an image's text: the decision is made at the token stage while
  marked still knows it is inside `[…](…)`, `[…][ref]` or `![…](…)`, so there
  is never a nested anchor (#431 review P1-B). At a URL the URL wins: the
  path tokenizer refuses at a scheme, and the URL tokenizer takes the whole
  URL.
- **The href** is encoded as a PATH, not a URL: a `%` in a file name stays a
  literal byte (`encodeHref(raw, 'path')`, no "undo double encoding"), so the
  click opens exactly the path that matched (#431 review P1-A). A trailing
  full stop is prose, but `..` and a lone `.` segment are never trimmed into
  another directory.
- **Nothing is checked at render time:** the link is a claim, Files is the
  truth. A missing path keeps the friendly "file missing" line (#99).
- **A directory link lists the directory** (Files, same issue). A link always
  opened as a FILE, so a directory landed on the file info card. Now
  `openEntry`'s linked branch sees the stat's `dir` type and lists it. From a
  preview, the link pushes a REAL directory-history entry that IS that
  preview (`fileNav.rememberLink`), even into the directory already listed.
  The entry also carries that preview's linked-file history, and popping it
  restores that history, so a file or a subdirectory opened in the linked
  listing cannot cut the preview off from where it came from (#431 review P1
  residual). So the
  toolbar Back, the shared/Android Back and the swipe all go through `popDir`,
  return to the preview, and continue to wherever that preview came from.
  From a listing, a link is an ordinary directory step. A depth mark standing
  in for an entry lost the chain (#431 review P1); `Files.mount.test.ts` pins
  the sequences: a same-directory link on an empty and a full history,
  preview -> linked preview -> directory, preview -> directory -> preview ->
  directory, a link then a directory by hand, a second link while listing,
  preview -> linked preview -> directory -> a file or a subdirectory -> Back,
  a late stat, and a late listing after Back.
- The same anchor appears in every markdown renderer (Files' markdown
  preview, skill previews), because they share `renderMarkdown`.
- **A tool call's argument shares the door (board #475, 2026-10-28).** The
  owner: "在工具调用栏里出现的路径，也支持直接点击预览". In the open run's rows
  (`read_file <path>`, `execute_bash cd <dir> && wc -l a/b.js`), the argument is
  scanned with the body's recogniser, `findPaths`, and each path becomes the
  same `<a href>` (`encodeHref(raw, 'path')`) the body writes. `pathLinkParts`
  in `core/path-links.ts` is that one wrapper; the feed holds no second
  recogniser, and a click goes through the lane's `openPathRef`, the bubble's
  one route, to `routePathRef`, so a row's path opens the same Files preview
  with the same payload as a path in a message, a directory its listing, `:12`
  dropped. Shape, not existence (the preview says when the file is missing).
  What is NOT a path stays text: `2>/dev/null` (no path starts after `>`), a
  URL, a word with a space in it. The collapsed head is a button, so its
  one-line peek stays plain text; no anchor lives inside it. On every
  pointer the lane is exactly what it was: one line per call, the argument
  cell the only scroller, `white-space: nowrap`, and a link has no layout of its
  own; its colour and its hover-only underline are app.css's one prose-link rule (#478).
  The path is an INLINE TEXT link, so its touch target is its text, as in a
  message body. #475 first gave it the 44px control target on touch, and
  because the link sits in the row every row grew to 44px and the run read as
  blank lines (owner, 2026-11-01). Board #488 removed that override whole,
  with its row-pitch variable; the "N rows, then scroll" cap counts rows of
  `1.5em + 2px` again (design-language.md § 6 · Touch). The tool name and the time stay
  outside the scroller, so focusing a link scrolls only the argument cell;
  a pan that starts on a link pans and does not open it. The lane hands a path
  click and a middle click to `openPathRef` BEFORE it stops the click for an
  attached run, so a path is the path's click and any other tap in the run is
  still not a tap on the message (no action row). A standalone tool group has
  no message bubble around it, so the lane's listeners are its only door.
  **A relative path is resolved against the project root, as in a message, and
  not against a `cd` earlier in the same command**: in `cd /other && wc -l
  worlds/uki.js` the second path opens `<project>/worlds/uki.js`, which may
  not be the file the command read. An absolute path is exact. No shell is
  interpreted and there is no second router; spaces and redirect
  boundaries keep the message grammar's existing limits, and a CJK name
  inside a path links whole as in a message (#100).


**A reference relative to a SUBFOLDER is found where it ends** (board #144; owner, 2026-11-16: "我发现agent 经常返回给我的路径是一个相对于某个子文件夹下的路径，不是完整的相对路径，如果文件你找不到，你能不能帮我去find一下 … 必须后边完全匹配才算，如果匹配到一个，直接显示，如果匹配到多个，就显示一个选项卡，让人二次选择"). An agent working in a worktree writes `temp/111/out.png` for `worktree/builder-111/temp/111/out.png`. The open is unchanged: `routePathRef` resolves against the project and Files stats it. Only when that stat answers not-found, for a reference that came from an agent (the bubble's links and tool-row paths through `routePathRef`, and the Hub search's file result; the board has no path links), and only for a relative one (not absolute, `~` or `../`), does Files ask `fs_find_tail` with the ORIGINAL reference and its session (`navRequest.find`). The server derives the root. So a path that exists costs nothing new (`Files.path-find.mount.test.ts`: no find request), and the pane keeps its loading state while the search runs, with no not-found flash. A COMPLETE search with one match opens it, with two or more opens the chooser (`PathChooser.svelte`, the one `ui/Dialog`), with none gives the usual not-found. A search that STOPPED EARLY never counts as exactly one, because folders were left unread; nor does one that could not LIST a folder (`stopped: "unreadable"`, the walk going on past it: a failed read is never an empty folder, validator-2 note 39, ruled 40), whose lines say some folders could not be read: one match or more opens the chooser with a line saying it stopped early and more may exist, and none gives the not-found line that says so (leader's ruling, #144 note 16). The answer belongs to the tap through ONE permanent retirement (`path-find.svelte.ts`, leader's ruling #144 note 24): each open takes its token at the tap, synchronously before its first await (Files' own stat), and the whole chain carries it, so a late not-found on a retired token starts no search (validator-2, note 29: a token taken after the stat let an unmount during it start one). Every change of what Files shows or who owns it moves the token on for good. Those changes are another entry, a directory navigation or navigation request, a file change, a session, server or scope change in either direction (a change only: a reference that arrives with the mount, the Hub opening Files on a path, keeps its token), and the unmount. A late answer or a pick from an older reference then applies nothing, and its chooser closes (validator-2, notes 14 and 23: a predicate read at answer time let a scope that went away and came back revive an old answer). The chooser's two notes are independent: the search stopped early, and known matches are not shown. An older server without `path_find` behaves as before.
*The search* (`src-tauri/src/fs/find.rs`, measured on #144 note 1). It is an in-process walk of DIRECTORIES only, nearest first (breadth first, children by name), with one `symlink_metadata` of `<dir>/<ref>` per directory, so a match is whole trailing segments. No file listing is matched, no process is started and nothing is installed. Its time is within 1.1-1.8x of `fd` warm (teammux with its worktrees: 5,694 directories in 107-155 ms; a 55,356-directory tree in 1.0-1.5 s warm and 28 s on its first touch, disk-bound). Hence the bounds: 2 s or 100,000 directories, up to 21 matches (the chooser shows 10). The limits are on the WALK, meaning which directories are listed and descended into: a reference's own segments resolve as a direct open would, so `node_modules/pkg/x` written by an agent is found below a subfolder, and a symlinked segment of the reference is followed. Matches are distinct by CANONICAL path, the nearest spelling kept, so one file reached directly and through a symlinked segment is one match, not a chooser (leader's ruling, #144 note 13). Never entered by the walk, by exact name (`fs::find::SKIP`): `.git .hg .svn node_modules target .cargo .rustup .venv venv __pycache__ .cache .pnpm-store .gradle`. Git-ignored folders ARE searched, because agents write into `temp/` and `worktree/`. Symlinked directories are not followed, every match is canonicalized and must lie inside the root, and a wide root (`/`, HOME: `fs::too_wide`, the gate #433's preview scope uses) is refused. The RPC runs on the blocking pool like every `handle_request` (concurrent-ws-rpc.md), so no other request waits for a walk.
### One click copies one thing: a code span, or a door's copy control (board #169, 2026-11-18)

The owner, 2026-11-18 12:28: "chat 聊天里的一些路径，或者链接之类的，要我点击可以直接
copy，方便我使用". A click cannot both open and copy the same thing, and #99 made a
path's click OPEN its preview (the owner's own request), so leader ruling 1
(#169 note 3) splits it:

- **A code span that is not a door copies itself** on a click or a tap, on
  every input (`codeOf`: inline `code` in a bubble's body, not inside a link
  and not inside a fenced block), and the click is no longer a tap on the
  bubble. Before, it only opened the action row: a command or an id had no
  copy of its own, only the whole message's. A double-click still selects its
  word natively (the second click finds a selection and copies nothing new).
- **A door opens as before** (a path, a directory, a missing path's "File not
  found", a web link, measured in Chromium 148 and WebKit 26.4 on desktop and
  phone, #169 note 1). Under a FINE pointer it also carries ONE floating copy
  control: a clone of the bubble's Copy `CommandButton` in a `.pop-layer`
  `menu-surface` at the CONTROL step, `--control-radius` 10 = the paint radius 7 +
  the paint inset 2 + the 1px border, so the frame is concentric with the button's
  24px rounded-square paint on its 30px box (#190, owner 2026-11-30: "这个按钮的形状是
  圆角矩形，但是好像被圈在了一个圆圈里": it wore the menu's 16px list radius, a ring
  around the button; the surface stays because it parts the control from the words
  under it), placed by `doorCopyPlace` through `menuPlacementIn` beside
  the door's LAST line box, its left edge ON the door's right edge (no gap the
  pointer crosses; measured 0 px), centred on that line, or under the line
  when there is no room beside it, and never over any line of the door (null
  when no place clears it), so it never takes the click that opens the door.
  One in the whole feed (`copyDoor`); it goes when the pointer leaves the door
  for anything but the control (and back), on a feed scroll, when its bubble
  is gone, on a room change and when the feed is hidden. The keyboard: a
  focused door shows it, Tab moves to it, Shift+Tab returns to the door, Tab
  from it goes on to what follows the door, Escape returns to the door and
  closes it.
- **What is copied** (`doorCopyText`): a path AS WRITTEN, the href decoded
  back to the text it was made from, with its `:line` and its `~`
  (`src/lib/x.ts:12`, `~/notes.md`), because that is what the person sees and
  the code-span rule is the same; the resolved path is Files' Copy path. A
  link copies its ADDRESS, never its label. An issue reference and a mention
  are not copy targets.
- **A finger on a door: one decision point, `coarseDoorTap()`** (token-copy.ts),
  answered by the owner. Until then it is T1, `'open'`: the tap opens as
  today and a path is copied from the preview it opens. T2 (`'copy'`: the tap
  copies, the notice offers Open) is the other answer; the Feed's branch for
  it exists, but App's capture handler opens a web link before the bubble's
  handler runs, so T2 for a web link also needs that handler to step aside.
  What a tap was is read from its pointerdown, not the click (#168: WebKit
  types a tap's click `mouse`).
- **One mechanism.** The clipboard door is `core/clipboard.ts`; the notice is
  `OperationFeedback` on a `createFeedbackLifetime`, placed by
  `feedbackPosition` on the token: what the header path's double-click copy
  already shows ("Copied", or "Copy failed" with Close). The message-actions
  state stays the whole-message Copy's own. A web link's click is its own
  (found on #169: it used to open outside AND toggle the action row).
- **Not the renderer's everywhere:** board notes and issue bodies render as
  plain text (`Board.svelte`), so they have no tokens to copy; an ask's
  question renders inside the bubble and behaves as the bubble does. A fenced
  block has no copy of its own and its click opens the action row (measured,
  reported to the owner as a possible addition).
- **The clipboard path:** the gateway's page over plain http is not a secure
  context (`isSecureContext` false, both engines), so every copy there goes
  through `copyText`'s `execCommand` fallback; measured read back by a real
  paste in both engines. The Android app serves its page from
  `tauri.localhost`, a trustworthy origin (android-platform.md), so the
  WebView should take `navigator.clipboard.writeText` first and fall back on
  a throw: read from the source, NOT measured on a device.

Pinned by `token-copy.test.ts` (what is copied, what is a door or a code span,
the decision point, the placement with literal rects) and
`Feed.token-copy.mount.test.ts` (copy and notice, a selection never copies, a
failed copy, every door still opens and a web link opens no row, a finger's
tap opens, one control copying a path as written and a link's address, leave
/ travel / scroll, the keyboard).

### A `#<id>` in a bubble is a door to that issue (board #340, 2026-10-15)

A `#<id>` a person or an agent writes in a message renders as a link
(`markIssueRefs`, `hub.ts`) only when the last board snapshot Hub read for
THIS project has that issue; any other number stays text (another project's
number, a typo, a CSS colour). The snapshot is not live: an issue deleted
after it stays a link until the next read, which then opens a board without
it. The reading is `issueSpans`: a `#` at
the start or after a character that is not part of a word, an HTML entity
(`&#39;`) or a path (`/#12`), followed by digits that end the word. Like a
mention it reads only text outside `code`, `pre` and `a`; both walk the
rendered HTML through the one `mapTextRuns`. A tap goes through the bubble's
one reference route (`openPathRef`, which now also routes an issue link):
the issue opens where a board line's jump opens it (desktop: the drawer's
Board; compact: `openBoardTab`), and the tap is not a tap on the bubble
(no action row). System lines are not linked: a board line carries its own
jump.

What Hub keeps for this (`issueBoards`, shared with the composer's `#`
palette; see hub-composer.md) is three things kept apart (reviewer P1 on
0d48bdda, where one "asked" set had made a single attempt a permanent
verdict: a timed-out first read, or a reference made before its issue was
filed, never linked):

- **Knowledge** is the last SUCCESSFUL snapshot of the project's board. A
  failed read writes nothing, so it never stands for "no such issue".
- **Reads** are numbered per project; an answer lands only if it is newer
  than the snapshot it would replace, so two reads finishing out of order
  never move the list back (P2-A).
- **Triggers** start a read: a `#` query being entered in the composer, and
  a MESSAGE naming an id above the snapshot's newest, once per message per
  visit (`issueTriggered`, cleared when the room is entered). Issue ids only
  grow, so within a successful snapshot a missing id at or below its newest
  was deleted; one above it may be filed later (an orchestrator files an
  issue, then names it), so a NEW message naming it, a revisit or a typed `#`
  asks again. Nothing retries by itself after a failure, and nothing polls.

The scan reads the raw message text, so a `#id` inside code can start a read
although it is never linked. A room whose messages name no issue reads no
board. Pinned by the Hub mount tests "a #id this project has is a link…",
"a failed board read is not a verdict…" and "two board reads finishing out
of order…", and the `issueSpans`/`markIssueRefs` unit test.

### The chat page reads the board's light list, in pages (board #269, 2026-12-11)

The snapshot above keeps only each issue's number, ref and whether it is open, yet until #269 it was read as the
WHOLE board, bodies included (`hub_board_list`): this host's 269 issues were 641,374 B on the socket (61% of the
1 MiB frame bound, #265), a board of 1,000 issues 2,416,026 B, bodies 87% of it (measured in the isolated runner,
#269 note 1; the 1,000 row is this board's real issues repeated with new ids, so inferred for a real board). A
large frame delays every small answer behind it by its bytes over the link's speed (#264). So the chat page asks
the same call for a projection, `view: "refs"` (ruling 269-1), and the gateway answers
`{issues: [{id, ref, status}], next?}`: the ref is `projects::issue_ref`, the one definition (board.md § An issue's
ref). About 149 B an issue: 39,650 B at 270 issues, 149,211 B at 1,000.

**No page passes 128,000 B on the wire, at any board size** (ruling 269-2): #265's figure for what may stand ahead
of a small answer at the lowest supported rate (5 s at 25 KiB/s, ruling 265-4). A title has no length cap, so the
page cannot be a count derived from a maximum ref; it is a BYTE BUDGET (ruling 269-3): issues in number order fill
a page while its encoded result stays within `PAGE_BYTES` = 127,000 B (board.rs; row 2's thread pages use the same one figure, board.md § A thread is read in pages), the frame around it counted
first (`{"issues":[` … `],"next":` and 20 digits); the 1,000 B left cover the JSON-RPC envelope and the sealed
roads' overhead (deflate, AES-GCM, Noise); the 1,000-issue row checks every page on all three roads. A page holds at least one issue, and one issue
always fits: a ref is at most 1,001 chars, each at most 6 B as JSON writes it. `next` is the page's last number when
more follow, absent at the end; the app asks again with `after: next` until there is none (`boardRefs`,
`hub/board-refs.ts`; a `next` that does not move past the cursor ends the read). At 149 B an issue a page holds
about 850, so this board is one page; 1,000 issues of the longest ref there is (1,000 `\u0001`, 6 B each) are 48
pages, the largest 126,877 B plain (measured, frame_bound_tests.rs).

**A board that changes between pages**: numbers are unique and only grow, so no issue is listed twice; one
deleted before its page is read is absent, one deleted after it stays in the snapshot until the next read (as a
deleted issue does today); a status shows what its page read; an issue filed meanwhile comes on the last page. Held by the 1,000-issue row, which deletes, moves and files between pages.

**Old and new**: an older app sends no `view` and gets today's answer. A newer app on an older gateway gets the
full board in one answer with no `next`; `boardRefs` names each issue by `issueRef`, the app's twin of the
gateway's ref, so the list is the same, as heavy as before. That an older gateway ignores `view` is READ from its
handler (it reads only `session`), not run against an older binary; the mount row serves the full SHAPE from a
fixture. The Board page and `tmm board` keep the full answer (`Board.source.test.ts`). Pinned by
`Hub.board-refs.mount.test.ts` (both shapes: the same links and palette), `board-refs.test.ts`, and the Rust rows
`the_light_list_names_each_issue_…`, `a_board_of_a_thousand_longest_refs_…` and `one_issue_with_a_title_of_200000_chars_…`.
Not changed here: every `#` typed still reads the list again (whether a snapshot can be reused while the board is
unchanged is a separate improvement, reviewer's note 5).

### Right-click and long press are ONE mechanism

`ui/ContextMenu.svelte` (the agent menu's popover dialect, anchored on a POINT via `placement.pointAnchor` — one placement rule with the trigger menus, but the DEFAULT alignment follows the anchor kind: a point puts the menu's TOP-LEFT at the click, the OS convention (owner, 2026-09-07: "应该都为左上角点"), while a trigger rect keeps the right-aligned dot-menu dialect; both flip above and clamp as before) + `ui/longpress.ts` (touch ONLY — a mouse has a right button, and a held left button would fire a menu mid-selection; >10px of travel is a SCROLL via the pure `isScroll`, a second finger cancels, and the release of a hold that fired is cancelled, so no compatibility mouse event moves focus off the menu and no click activates the row; an uncancellable release has its click swallowed once; a hold whose row is hidden, inert or gone before it fires opens nothing, board #125, app-shell.md). One App capture listener suppresses native browser context menus for every mouse/keyboard event: a surface opens its own shared menu or no-ops, never browser chrome. Wired to the agent card and the sidebar project row, each offering the verbs it ALREADY has elsewhere (a context menu with its own action set is a second source of truth). **Two reading verbs were unreachable and are menu rows now** (review, 2026-09-03): the one-agent feed FILTER (`filterBlocks`, board #3) existed only as an undocumented double-click on the card — and a selected card waits 260 ms for its menu, so the gesture fought the tap — so both card menus (the tap menu and the right-click/long-press ContextMenu, from the same `agentItems`) carry `Only its messages` / `Show everything` through ONE `toggleFilter`, a reading verb seated with Message/Watch before configure, offered for a STOPPED agent too (its history is what you narrow to once it is gone). On a touch device the card's DOUBLE-TAP does what the desktop double-click does (board #484, owner 2026-10-30: "双击 Agent 的卡片显示或不显示 在手机上也要支持 现在手机上只能长按 然后在菜单里选择"; `ui/double-tap`, the same `showOnly` path in Roster): the first tap keeps its single-tap meaning (select, refused while another agent is shown, or the selected card's menu), the pair shows only that agent (or leaves the view on the shown one, closing a menu tap 1 opened), and the second tap's own click neither retargets nor opens a menu. Before, two taps were "select, then open its menu": `focusAgent` returns on a coarse pointer, and on touch the second tap was a full tap. A finger swipe still scrolls the strip and never pairs. Since board #482 showing a live agent also selects it as the recipient, and while one agent is shown no other target can be chosen and a send that reaches anyone else is refused (hub-composer.md § The reading filter locks the target); the double-click stays as the shortcut. And the feed's DETAIL LEVEL (`hubPrefs.feedLevel`: chat / + status / + tools) was reachable only from Settings, its Hub `cycleFeedLevel` control dead code: the project TITLE's menu — the one menu about "this conversation" — now lists the three levels between Rename and Close, the chosen one ticked (`check` vs hollow `circle`, radio semantics through icons the menu already has), writing the same pref Settings reads. Not a header switch: the header keeps no spare switches (board #72). **Only mine** (board #289, owner 2026-09-30: "消息比较多不太好筛选，很多都是 Agent 之间的会话") sits right after the three levels in that same menu, a toggle ticked while on. It is the SAME reading filter with the human as its subject (`toggleFilter(HUMAN)`, `filterBlocks(blocks, 'human')`): the human's own messages, a message whose recorded `to` names the human (an agent's final reply to a turn the human asked in, agent-status.md § reply edge; an `@human` send), and a body that says `@human`. `@all` means every agent and does not count; the human has no window, so no prompt/progress/steps block shows; sys lines stay only where they name the human. Being the one filter state, Only mine and an agent's "Only its messages" exclude each other, the room switch resets it, and Back peels it. No agent card wears the filter mark for it (the roster gets no filter while it is on): its state is the tick. Rows recorded before #289 carry no `to` for a reply, so older agent answers are not matched. **The search box is its visible door (board #73, owner 2026-11-07: "在 chat 聊天框里，能不能很方便地直接把所有 @ 我(human) 的消息给我列出来").** The owner asked again for the view #289 already gives, so the gap was finding it: the title menu was its only door. The open search box offers `Only mine` as its first scope, a pressed-state `CommandButton` beside `All rooms` on phone and desktop alike, calling the same `toggleFilter(HUMAN)`; the same button, the scope token's x and Back all leave it. No second filter: its meaning is #289's, the human's own lines included. The search box's header folds instead of cropping: the hint takes its own line when the tools do not fit beside it, and the tools wrap onto further lines when they do not fit the panel (measured in Docker Chromium at 320px: before, the tool row was 351px wide in a 302px panel and `Messages` started off its left edge; after, 302 = 302 and nothing is outside). Pinned by `Only mine is one visible button in the search box…` (Hub mount). `Hub.source.test.ts` pins both routes and that the cycle control stays gone. The message bubble has NO context menu (board #48; owner, 2026-09-04: "点击消息气泡，还是会呼出一个类似右键的 Copy 选项卡菜单……其实我们都不要了", then 2026-09-07: "我只要消息气泡下边的这两个按钮，不要出现右键那种选项卡"): its verbs live ONLY in the tap-revealed `.m-acts` row under the bubble (Copy / Raw / Reply — Reply since board #290, a quote by content, hub-composer.md § A reply quotes a message; a body carrying the quote token renders it as the bubble's own blockquote; Raw wears the `code` `</>` glyph since board #218 — owner 2026-09-20: "raw 的图标我理解不了，可以用类似源码的图标"; the ⌘ it replaced read as a key and left with it) — no `openCtx` from a bubble, no desktop right-click card. The bubble's `contextmenu` handler never calls preventDefault: it only arms the passive `selectionClickGuard` mark, so a touch/pen hold stays the system's selection gesture and its Android/WebKit compatibility click is consumed before it can open the row; a genuinely non-collapsed selection independently wins over any bubble tap. Message bodies explicitly opt into text selection. Board notes keep the same passive mark/consume `selectionClickGuard` for their `.m-acts` Copy overlay.

### The feed has no holes: an incremental poll walks back to its cursor

`loadFeed` polls `hub_log(since_ts = lastTs)` and the server answers the NEWEST page minus what is older than the cursor. When more than a page arrived since the cursor — a room parked in `roomCache` while the team talked, because `onPush` merges only the selected room — the older new rows were not on the page and `lastTs` jumped past them: a permanent hole until reload (review C, 2026-09-03). On a `since_ts` query the server's `has_more` now means "newer-than-cursor rows remain behind this page" (true only while the RAW page did not reach back to `since_ts`; the API contract row spells it out), and the client walks `before_seq` pages from `oldest_seq` — `gapWalkStep()` (pure + tested) decides per page which rows are new and whether to continue — until a page reaches the cursor, merging by id through `mergeMessages`. Bounded at 50 pages; the first load keeps its paging meaning. The gap's messages are history that arrived unwatched, so they do not raise the new-message cue — the poll's own batch does that once.

**Gap-walk ownership** (board #118, 2026-09-09): `hub-history.ts` owns only
the existing 50-page loop, with captured session, timestamp floor and starting
cursor, plus `readPage`/`stillCurrent`/`mergePage` callbacks. `gapWalkStep`
remains the sole page decision in `hub.ts`. Pages merge as they arrive, before
the next read; empty pages stop, errors propagate, and a stale reply returns
false without merging. Hub keeps the RPC's 100-row size, feed/cache ownership,
`loadOlder`, first-page handling, notifications and the final poll batch.
The helper adds a return-await boundary, so Hub rechecks the room there too
before adopting that batch. Unit tests cover order, dedupe, stop conditions,
the exact bound and room changes at each read await; source checks pin the
coordinator boundary. No new history store or replay mechanism is introduced.

### The trace is COMPLETE; the READ is what is bounded (board #9; moved from tmm-cli.md, board #102)

The two pulls — "记录完整" and "不要过多地占用前端和网络通信的资源" (owner, 2026-08-29) — conflict only if one number bounds both, which the old design did. **Retention is GONE, not configurable-and-defaulted-off**: `KEEP_EVENTS` (2000/session, pruned every 256 inserts) stood to delete the older half of the busiest session (4046 rows at the audit), postponed only by restarts resetting the per-process prune counter — an accident, not a policy — and a deleted row is indistinguishable from an event that never happened, which is what makes a trace unanalysable. The recorder prunes NOTHING and a `telemetry.rs` source test stands guard (no prune call in the write path, no private env knob); a future retention belongs in `Config` with a documented key. **The cost moved to the read**: both feeds page backwards with their old newest-page defaults intact — `hub_log` on the store's `seq` (stable, gapless per room, already on every message a client holds; a millisecond timestamp is none of those), `hub_activity` on `(ts, id)` (a busy turn writes several events per millisecond, so ts alone skips or loops); `message_by_id` is an exact indexed lookup, never a page scan ("the newest 1000" is not a place where correctness may live); `has_more` is MEASURED (each store call asks for limit+1); a page that loses every row to the archive/since_ts filters still hands back a cursor (`oldest_seq` prefers a survivor, falls back to the RAW page's oldest — `has_more: true` with no cursor is a walk that stops dead); limits are capped server-side so one RPC can never become a multi-megabyte frame; the delivery sweep runs on the LIVE page only. Verified live against the real databases: the busiest session's whole log walked in 22 pages of 200 with no duplicate and no gap; two deliberate truncations remain (a prompt event keeps 1024 chars, a tool event 2048 of its argument — what an agent SAID is a message and is never truncated).

### The terminal drawer has ONE switcher, and it shows agents (moved from tmm-cli.md, board #102)

Before the Drawer view extraction (#136, 2026-09-09), its shared `.spacer`
and `.empty` rules move once into `hub-atoms.css`. The selectors retain the
former two-class specificity and name only the existing direct parents:
page/drawer heads for the filler, feed/terminal body for the empty state.
Embedded pages do not inherit a generic override and no component copies
the declarations.

**Drawer view ownership** (#136, 2026-09-09): `Drawer.svelte` owns the
unchanged section, private CSS, window-list derivations and window hover
description. Hub keeps the `termOpen && !compact` mount gate, all persistent
open/view/target/request/expanded state, per-room preferences, navigation
commands and capture listeners. The view emits narrow pick/expand/close/
maximize/new-issue intents. Files' current directory remains one controlled
binding and its Back callback still reaches the parent dispatcher.

The real Terminal remains keyed only by `termTarget`, laid out while another
partition is visible, and receives the original active/visible gates.
Files and Board retain their existing conditional mounts, and Board gains
no Back delegation. Shared SideHandle, status dots and one-header rules
remain the same mechanisms. The optional ~60-line agent picker stays with
spawn coordination: moving it would add a wide interface for little
reduction, and it does not justify a HubDialogs wrapper around shared dialogs.

Verification on Node 22.23.2 / Svelte 5.53.5 / Vite 6.4.1: four moved
declarations/functions, all 43 retained functions and the 11 Hub effects
match their prior bodies; the 16 private CSS rules form an exact partition.
Chromium 152.0.7977.64 uses the real Terminal/Files/Board and xterm 6.0.0,
with only fixed RPC responses and build-layer instance/write counters.
Six variants cover target-key replacement, hidden-frame suppression and
replay, window folding, native modified links, Files Back, navigation,
per-room restore and the actual SideHandle drag/reset. All 42 captured
layout/style signatures match. The negative control passes a hidden
terminal `visible=true`: its write count rises from 2 to 3 on a hidden frame
and the assertion fails. Restoring the partition gate returns green.

The drawer's single bar is the window pills (state dot, name, `direct` tag) + open-full/close. It carries no roster count: the "N · M running" the retired statusline left behind was removed (board #338, owner: it takes room the pills need), and the pills' live dots are the one running cue — `stateIsLive` decides them, the same function the Feed's steps-group live pulse uses (board #179: a private `=== 'working'`, the pre-2026-08 name of today's `running`, showed "3 · 0 running" beside a live dot; that count is gone, the dot's definition stays). `Drawer.render.ts` renders running + waiting + legacy working and pins both halves: no count in the head, and live dots on running and legacy working only. `Drawer` is not handed `managedAgents` any more (pinned in `Hub.source.test.ts`); the tmux-style statusline underneath was merged away (owner: "上面和下面有两个 bar…可以把它们合并一下" — it listed the same windows and called the same `pickWindow`; the pills carry state and actions, so they survived). The bar shows AGENT windows only (board #92: "只 filter 出当前有效的 agent window，其他 window 可以帮我折叠起来"): shells fold behind a `+N` pill of the same family, one tap unfolds (the pill becomes `−`), a room switch folds back — with two exceptions, both in ONE pure function `hub.ts drawerWindowPills`: the window the terminal is currently SHOWING keeps its pill even inside the folded set, because the bar may never hide the current pane; and the project's SHELL window — the lowest-indexed non-agent window, the one `up` creates first, derived rather than assumed to be 0 — is always the FIRST pill and never counted in `+N` (board #320, owner 2026-10-08: "我想要窗口里可以呼出一个终端用，好像就类似于你启动的项目里有一个0的 window，这个在侧边栏应该不要自动给我hide起来，让我更容易用到"); a session with no non-agent window gets no pill for it. Other shells still fold — #92's intent, agents visible and noise folded, stands. While the partition is open, selecting an agent in the chat (card click, composer picker, "talk to") retargets the drawer to that agent's window through the same `pickWindow` (board #91) — choosing who you talk to is choosing whose pane you watch, the reading `openDrawer` already makes when it seats the recipient's window first (board #76); it only follows a name that matches a roster window (@all and the room do not) and never opens a closed drawer. **Whose pane the partition shows has ONE definition, `pickDrawerAgent(agents, recipient)` in hub.ts** (board #209, owner 2026-09-20: "chat 切换别的 project，再回来的时候，选中的 agent card，好像保留了，但是右边侧边栏对应的 terminal 好像没有保留到我选的 agent，这样左右不同步了"): the recipient's managed window when the recipient is a named agent, else the first managed agent, else anything. `openDrawer` (#76) and the #91 retarget always said so, but the room-switch restore in `selectProject` and the late seat in `loadDetails` (a first visit after reload restores before any roster exists) each carried a private `agents.find(managed) ?? agents[0]` — so returning to a room restored the SELECTED card from `hubPrefs.lead` and seated the pane beside the FIRST managed agent. All three now ask the one function; `termTarget` is never persisted, it is derived from the recipient (tenet 8). Measured on the live server (kiro is window 3, claude window 2 = first managed): select kiro, open the partition, switch to another project and back — main: card kiro, pane `2:claude`; fixed: card kiro, pane `3:kiro`; with All or the room selected, back seats `2:claude` (no single recipient → the old default). The divider is a real splitter: the drawer column is `var(--hub-drawer-w)` (320–900, default 520, persisted `tmux_hub_drawer_w`), reusing the parametric `SideHandle` (ONE resize affordance, ui-unification) — it was a fixed grid that looked draggable and was not.

### The chat header opens, closes and NAMES the project (moved from tmm-cli.md, board #102)

The header carries exactly ONE of Open (`project_up`, no live session) or Close (`project_down`, session up) — only Open existed, and the owner could not close a project from the chat; Close confirms like stopping an agent (it kills every pane) and the copy says what survives. Beside the title sits the FULL path, not `shortPath`'s stub — whole when it fits, a hidden-scrollbar horizontal scroller when not (owner's three rules verbatim: "展示得下完整展示 / 展示不下再隐藏 / 支持滑动查看，不要省略号", 2026-08-20), `wheelX` pans it, `user-select:text` overrides the shell so a drag selects, and double-click selects + copies the exact untruncated value through `copyText`. Desktop only — the phone header never showed the path. `project_create`'s session name follows the NAME when given (`session ?? name ?? basename(path)`) — it fell through to the folder, so `--name closetest` made a session called `tmp`, the same folder-name-wins bug the Hub dialog hit from the other side.

### The Hub searches the room's history from its header (board #432, 2026-10-20)

Owner, 2026-10-20: "增加搜索功能，比如有一个搜索的按钮，点开放大成一个搜索框，然后模糊搜索关键字". A search icon is the FIRST of the header's tools. It opens a field that covers the header row (`HubSearch.svelte`, an OVERLAY: the title, path and tools underneath are not moved or resized), and the results are a popover of the notification centre's dialect (`menu-surface`/`menu-list`/`pop-layer`, `menuPlacement`), not a new species. Mechanisms, not looks:

- **One search, extended.** The box asks `hub_search` (the RPC `tmm log --grep` already uses) with `all: true`: every word must match, so typing another word NARROWS, which is what a search box does. The RPC default and `tmm log --grep` stay any-term; `tmm log --grep a --grep b --all` gives an agent the same power. "Fuzzy" is defined, not implied: a case-insensitive substring of every term, in the body or the sender. There is no Unicode case folding: SQLite's `lower()` is ASCII-only and folding would need a Cargo feature for letters this chat does not hold; CJK has no case.
- **Newest first, in the UI only.** The server answers oldest first (its contract is shared with `tmm log`); the list reverses it, because a search answers "where did I see that", usually recently, and the page cap should cut the OLD end. `more` (older hits exist) is said under the list, and the way to reach them is another word.
- **A tap is the bell's jump.** A hit opens through the same `openAt` as a notification-centre row (room switch, one page around the message as a history window, the filter cleared visibly, the ring), but it is not a notification: nothing is recorded in the AlertLog and no bell or unread state moves. `openAt` reports through a `report` its asker may bring; the bell's is the AlertLog entry by key, the search's is bound to the search generation that asked.
- **One lifecycle, written as rules** (`hub-search.svelte.ts`). Every change that makes an answer wrong (the query, the scope, closing, choosing another project) bumps a generation SYNCHRONOUSLY at the input; the debounce only delays SENDING, so there is no window in which an old answer lands in a newer query's panel. A stale answer is dropped: it neither fills nor clears. A failure keeps the previous rows with the label of the query they answered (`Results for “x” · this room`); it is an error with Retry, never "No matches". An error from the store reaches the box as an error: `search_messages` used to end in `unwrap_or_default()`, so a broken database read as an empty room. A jump's report counts only for the generation that started it, and the room it changes does not close the box (a reader's own project choice does).
- **Collapse follows the region, not the input.** The region is the bar AND the results. A focus move between its parts (Tab to the scope control, a click on bare space in the results, a result button) is not leaving; an EMPTY box collapses when focus leaves them all or on Escape, a typed query never collapses on blur, and an outside press hides only the results. Escape belongs to an IME while it composes, and is consumed here so a dialog behind it does not also close. Both surfaces are focusable containers, which is what makes a mouse click on non-focusable space land focus inside.
- **The composer is not involved.** The field has its own value; opening it focuses it, closing returns focus to whatever held it (the composer included, caret intact). Only one popover at a time: opening the search dismisses the bell's centre, and the centre opening dismisses the search.
- **Motion** is the shared `.appear` fade on the overlay and the `.pop-layer` intro on the results: no width or height is animated (motion.md §3), so the feed and the title do not shift.

- **The agent filter lives in the search button** (board #432, owner 2026-10-20: "原来过滤某一个agent的选项应该也融合到这个搜索按钮里边，比如双击agent，这个按钮就变成这个agent过滤了，原来的标识不要了"). There is still ONE state, `filterAgent`, and ONE writer, `Hub.setFilter(next, source)`: the card's double-click, its ContextMenu item (the touch and keyboard door), "Only mine", the token's x, Backspace in an empty field and Back all end there. The funnel glyph on the card is gone; the dimming of the other cards stays, because it is how a reader finds the card to double-click again. While a filter is on, the search button is a chip with the agent's name in its hue ("you" for Only mine), and the open box shows it as a token. The filter scopes the search by SENDER (`hub_search` `from`): the feed filter shows the agent's THREAD (its messages, messages that mention it, its tool and prompt activity), the search asks what that agent SAID, and the results label says `from kiro` so the two are not mistaken; `@kiro` is a plain search. Closing the box never clears the filter (it is a reading state of the room, not part of the box); Back closes the box first, then peels the filter. The filter is part of the request: a change by the USER (another card, the x, Back) bumps the generation at once and CANCELS the jump the box owns. The one exception is the filter clear that jump's own `openAt` performs: `setFilter(…, { jump: n })` with the n the box owns is adopted without a new generation, so the jump can land and report. The exception is bound to that one verified jump, never to "a jump is pending".
- **A search-owned jump is cancelled, not just unreported.** The box remembers the centre n of the jump it started (`ownedJump`) and consumes it when its generation goes stale, so a late `hubLogAround` answer cannot replace the feed, clear the filter or scroll; a bell jump has another n and is never touched. A room change closes the box unless it is the one made by that jump (`selectProject(session, claim)`). App keeps every server's Hub alive and only toggles it, so `visible=false` or a server that lost the focus disposes the box at once (timer cleared, generation bumped, jump cancelled), and destroying the Hub does the same.

- **Files mode lists the files the chat names** (owner 2026-10-20: "列出产出的资源文件之类的"). The popover head holds ONE Segmented, Messages | Files (the existing control, not a tab strip). Files asks the same `hub_search` door with `files: true`; no word is needed (an empty box lists every file, an agent token alone lists that agent's), and words narrow the PATHS, ASCII-case-insensitively, `all` as in Messages. Rust is the only implementation of "what a message mentions" (`message_paths.rs`, one grammar with the renderer's link detection, #431); the list is a NAMED SUBSET of what the feed links, never "the exact set". Its closed gap list, pinned by the shared corpus `message-paths.cases.json` (the renderer's real output on one side, `paths_in_body` on the other): reference-style links, a path glued to an emphasis marker, link text holding brackets, indented lines, link titles. A fenced block, a URL, link text and an image are not mentions, and a URL swallows what is inside it: `https://h.dev/?q=[x](README.md)` is one external link, so the bracket and the backtick spans inside it list nothing. The renderer's tokenizers race by START, so a URL that begins inside a code span or a link (`[https://h.dev/a](docs/x.md)`) belongs to that construct and the link still lists; `hole_urls` decides this left to right before any other pass, and leaves an inert filler (`URL_HOLE`), not a region: a formula (`\(https://h.dev/a src/file.rs\)`, `$…$`, `$$…$$`) or a fence that CONTAINS a URL is still that formula or fence, and the path next to the URL inside it is not listed. A link target is read the way marked reads it: a backslash before ASCII punctuation is that character (`docs/a\_b.md` opens `docs/a_b.md`). The note under the rows says so in one line and says how many messages were read.
- **A row is the file's newest mention.** Dedup is by the path for an absolute or `~` path (one row wherever it was named) and by (room, path) for a relative one (`./x` and `x` are one file); `count` adds every mention in the range read, which is said as "in the N newest messages", never "ever". A row shows the name (and `:line:col` when the mention carried one), the folder, who, when, the project when "All rooms" is on, and a chat button that jumps to the message through the same `openAt` as a result. Tapping the row opens the file against the project that NAMED it, never the selected one. Each row is stamped, when its page lands, with that project as the Hub knows it then (`source`: id, session, declared folder); opening checks it is still the very same project (id, session, folder and room) at the click and again after any lookup, and otherwise says "That project has changed since this list was made" and opens nothing (the 20-second project refresh does not touch the search, so a list can outlive its project). Resolution: a relative path is that project's, resolved against its declared folder (else `fsCwd` of that session); the selected project's file takes the feed's own route (the drawer, or the Files page on a phone), another project's opens on the Files page with its own session. A file whose folder was still being asked when the box closed, or when the project changed, is not opened.
- **Pages never split a message.** The server scans candidate messages (`body` holding `/` or `](`, not archived) newest to oldest and stops AFTER the message that brings the page to `limit` distinct files, or after 5000 messages, returning `next` (that message's seq) as the cursor. "Read older messages" asks the next page with `before_seq`, which is the SAME question and folds into the rows by key. A cursor belongs to the answer that returned it: the button exists only while the rows on screen answer the CURRENT question (`canOlder`, `answerGen === gen`), so after a word, a scope, an agent or a mode change, or while the new question is pending or failed, the old rows are labelled and cannot be read on from; an older page in flight is dropped by the change. A page can hold no file and still have a cursor, which the box shows as "No files named here" with the button. `tmm log --files [--grep word…] [--from name] [--global] [--before N]` is the same list for an agent, following the cursor up to `--limit` files or 20 pages; a run that stopped early prints the `--before` to continue with (and `next` in `--output json`). **A gateway that predates Files mode cannot be told from its answer alone**: it refuses the EMPTY search (the default way into Files) as a bad request before it looks at `files`, and answers a worded one with messages. So Files asks for the login cap `hub_files` first (`hubFiles` in ws-api; `tmm log --files` through `rpc_needing`) and says "this server cannot list files yet" without sending anything; the answer's shape is still checked at the door (`filesAnswer`, `files_page`) as the second line, and never reads as an empty list. The last good rows are kept.

Reasons: a search hit that wrote an AlertLog entry would have rung the bell for something the reader asked for; a debounce that delayed invalidation lets last keystroke's answer land under this keystroke's query; a blur-driven collapse would close the box before the click on a result lands. Pinned by `hub-search.test.ts`, `hub-search.server.test.ts`, `HubSearch.mount.test.ts`, `HubSearch.source.test.ts` and the Hub mount tests marked #432; the server half by `hub_search_*` and `hub_files_*` in `store/rooms.rs` and `hub_rpc.rs`, the grammar by `message-paths.test.ts` and `message_paths.rs` over the shared corpus.

### The feed's per-poll work is bounded by what changed, not by how much history is loaded

Four costs grew with paged history and were paid on every 5–10 s tick or scroll event (review C, 2026-09-03): (1) `onFeedScroll` ran `syncAsk` — write `position:static` on the stickies, read every `[data-ask]` box, write it back — plus `autoRefold`'s queries synchronously per scroll event, several times a frame under momentum; it now coalesces everything after the `following` decision into ONE pending `requestAnimationFrame` (the browser lays out once per frame anyway; the 16px direction hysteresis works on the frame's net delta, which is what it meant). (2) `feedBlocks` paired every app-echo with every message and re-ran `squashWs` per PAIR — P × M regex passes per tick; `squashOf` caches the squash per OBJECT in a WeakMap (messages and events are stable objects across polls because `mergeMessages`/`mergeEvents` keep the existing ones), and a test pins that the blocks are identical for the same objects twice and for fresh copies. (3) `core/markdown.ts` cleared its WHOLE cache past 500 bodies, so a long feed re-parsed everything with marked + KaTeX until it refilled; it is a `core/lru.ts` LRU now (evict one oldest; a hit refreshes), same bound. (4) `onPush` called `hub_agents` per pushed message — a burst of 30 was 30 RPCs; a message IS a turn edge so the roster refresh stays (the 5 s poll would lag), but through one trailing 300 ms debounce, cleared with the listener.

**Typing must not wait for a poll on a bad link** (board #444, owner 2026-10-20: "在手机上网络连接比较差的时候，在 chat 界面输入感觉一卡一卡的"). Typing sends nothing; the cost is the main thread. The rig (`/tmp/builder444` on the issue: a TCP shaping proxy between the page and the gateway with delay, jitter, 20 KB/s and a 2.5 s stall every 5 s; Chromium at 390 px with 6x CPU; real key events and pinyin IME composition) found that the poll answers queued during a stall land together and are decoded and dispatched back to back while the person types. **One read of a kind in flight per context, owned by the read** (`core/poll.ts`): every polled read is a `single(task, key)` loader (Hub's list, and its feed, activity and roster per room; Board's projects and issues; Terminal's window list; Sessions' list), and every entry calls it: the timer's ticks, the first read on entering a room, a push, a refresh after an action. setInterval had put two `hub_agents` and two `hub_activity` requests on an 8 s stall, both answered at once on recovery. The state is the read's, not a timer's (#444 review P1-A): hiding and showing the page restarts the timers but not the read. A tick while the read is pending is skipped, never queued; the next tick asks again. A read that must see what happened before it was asked (an entry, a push, which is a turn edge, a refresh after an action) waits for the pending one and the callers that came meanwhile share ONE follow-up read: never dropped, never doubled. A read for another context starts at once, so a room switch never waits behind the old room's answer, which the loaders' own generation checks drop; no lock spans rooms. The task reads the CURRENT context when it starts, so a queued read whose room was left by its turn RETIRES instead of running (its callers resolve): it would otherwise ask for the new room under the old room's key, beside the new room's own read (#444 review P1-A residual); back in the room before its turn, it runs for that room. A loader is disposed with its page, and a read queued then is never sent. A failure is the read's, and each caller decides what it means (#444 review P1-B): the task throws, `loader({ report: true })` (the refresh after an action) rejects with it and shows "refreshing failed", any other caller swallows it, so a push that joined the read cannot turn the refresh's failure into a success. Arguments are not merged: a loader takes none but `report`. A read ends when its RPC settles, and the client's 6 s RPC timeout settles it: on a link that stalls longer than that, the next tick may ask again while the timed-out request's answer is still on the wire (measured on the #444 rig, 8 s stalls: up to two requests per method on the wire). That late answer is decrypted and dropped by the RPC layer (`connection.ts`: no pending id), never dispatched into the page's state. Terminal had its own guard; it is gone. Pinned by `poll.test.ts`, `poll.source.test.ts` (every polled read is a loader, nothing calls its raw read around it, every timer is `poll(loader.tick)`, any other interval is a clock tick or a key repeat) and held-answer Hub mounts: pending → hide → show, the first read crossing the first tick, a push during a pending roster read, a project switch beside a pending read, a queued read retiring when its room is left (the new room keeps one read in flight), A → B → A (the queued read runs for A once), a read queued when the Hub goes away (never sent), and a refresh after an action sharing a failed read with a push in either order (the failure is shown); the #167 mutation-refresh mounts (Hub, Board) now see the second refresh as the one follow-up. **A poll answer that changes nothing assigns nothing** (`core/adopt.ts`, the one content check at the store boundary): Hub keeps the CURRENT value of `agents`, `stoppedTeams`, `agentStates`, `feed`, `talkMap`, `rows`, `trash` and `panes` when the answer has the same JSON content, so the `$state` assignment is a no-op. Every 5 s `hub_agents` answered the same roster as a new array, and everything that reads it ran again: `feedBlocks` over the whole loaded history (it resolves senders through `agents`), the Feed's `syncAsk` layout, the roster and the completion lists. At 6x CPU with nobody typing that was 1152-1186 ms of main-thread blocking per 40 s; with `adopt`, 5-276 ms. Pinned by `adopt.test.ts` (content, not reference or key order; any difference adopts the answer; every Hub poll assignment goes through it). The roster's `labels` too (board #301): `readAgents` wrote `labelsBy` as a NEW map at every answer, so `names` was a new table and every row's markdown ran again; past the renderer's 500-body cache, after a day of rows, every body was parsed again (measured by `scripts/browser/hub-age.mjs`, the tier's Chromium: an idle day-old page busy 5.9 s of 30, after it 1.9 s; the unchanged roster answer's frame 923 to 48 ms on desktop and 924 to 14 ms at 390 px). The map now goes through `adopt` like the others (an unchanged answer gives back the same map; a changed list gives a new map whose other rooms keep their lists); pinned by `Hub.render-count.mount.test.ts` (the real renderer's calls over a second identical answer: 0). The steady per-key part is the composer's measurement, now once per frame (hub-composer.md § the measurement runs once per frame).

### A final reply is stored whole (board #42, 2026-11-06)

The room is the record a person reads, so a final reply is never stored cut. Until #42, `auto_post_body` cut every reply at `MAX_REPLY_CHARS = 6144` before the room write. The incident: reviewer's 03:43 retro was stored as 6145 characters ending in `…`, and its last paragraph (the validator-model qualifications and the language and pentester verdicts) was in no record anyone could read. The 6144 had no measured reason. The 2026-08-16 exec-plan picked "a ceiling in the 4–8 KB range" to keep the old 240-char summary cap off the chat path.

- **The row holds the whole reply** up to ONE bound, `MAX_STORED_REPLY_BYTES` = 256 KiB. That is the bound every hook payload already has (`MAX_INBOX_BYTES`), so a reply that arrives in a hook never meets it; only a runaway fallback read (kiro's session file) can. Measured on 2026-11-06: across 4 772 claude and codex replies, the largest was 14 634 chars, and 5 were over 6144. Past the bound, the row ends with `[reply cut at 256 KiB]`, cut on a char boundary. A cut is said in words, never shown as a bare `…`.
- **The line typed into a requester's pane keeps the 6144-char budget** (`server::typed_reply`), because typing costs the reader's context. A cut line ends with `… (whole reply: tmm log --seq N)`, which names the exact stored row. `tmm log --seq N` prints exactly that row, whole, and never a neighbour.
- **Store whole, rather than a pointer from a cut row**, because the Hub and `tmm log` readers would otherwise meet a cut row and need a second lookup. The feed already folds long bodies, so length costs no layout.
- Pinned by `a_final_reply_past_the_old_cap_reaches_the_room_whole_through_the_hook` (real hook ingestion, real room write, a distinctive tail), `a_stored_reply_is_whole_up_to_its_bound_and_says_where_it_was_cut` and `a_long_reply_is_stored_whole_and_its_typed_line_points_at_the_row`.

### Messages are NOT deletable in the UI; projects delete through a recycle bin

the two-step message archive (2026-08-19) was retired on owner request (2026-08-21, "没有消息删除 不需要这个功能，彻底去掉吧") — a tapped message offers exactly Copy and Raw, and the room stays the record. The `hub_msg_archive/restore/purge` RPCs, the `msg_archive` snapshot table (state.db v10) and `hub_log`'s filter against `projects::archived_ids` all REMAIN as server API (an older client's hidden messages stay hidden; purge deletes from the room's own store — state.db `hub_msgs` since board #107 — messages first, archive rows after).

### The sidebar is ordered: open projects first, then by activity

**Since 2026-09-23** (owner: "已打开的优先排在前面，没有打开的排在后面；然后
分别按照时间由近到远进行排序"; the report: a project just created, still
without an agent, "直接排到后面了"): `sortRows` puts live projects before
closed ones and orders each group by ACTIVITY, newest first — the newest of
the room's last message and the project's `last_up_at`/`created_at`. A fresh
empty project therefore heads its group. The conversation-only order below
is what it supersedes; its reason for refusing `last_seen_at` still holds
and still applies. The same day the three project sidebars — Chat, Terminal,
Board — moved the open row's wash onto ONE travelling `.slide-pill.soft`
placed by `slideIndicator` (motion principle 14: "阴影直接滑动过来"), so
picking another project glides the wash there instead of one row switching
off and another on; the rows keep `.open` for state and draw no wash in
place. Chat's and Terminal's **New project** command sits at the head of
the list as an `icon-btn` ("每次还得滚动到最下边才能新建"); the Terminal's
foot row remains only while there is no list to head. The row's ⋯ rides
the TITLE line (2026-09-24, "三个小点…挤占了底下列出的 Agent 的空间…放到标题
行"): as a column beside the whole row it took 24px + 8px from every agent
line as well — measured 157px of 203px for the chips; now the chips take the
full 189px and only the title line keeps the room. It is absolute (a pick
button cannot nest a menu button), centred on the 20px title line at
`top: 6px`; `.proj-row:has(.row-menu)` scopes the room, so Board rows, which
have no menu, reserve nothing. The Terminal's dense rows follow the same rule.

### The conversation order it replaced (2026-08-19 → 2026-09-23)

`sortRows(rows, talk)` sorts by the newest message per room (`hub_rooms` → one `SELECT room, MAX(ts) … GROUP BY room`, answered BEFORE `handle_hub_request`'s session gate because it is about every room), because `last_seen_at` is rewritten by the capturer on every tick — for a live project it always means "just now", so every live project floated to the top in whatever order tmux was captured, which is no signal at all (owner, 2026-08-19: "把我们最近的对话默认排在最上面"). Projects nobody has talked in keep the old rule underneath (live first, then `last_seen_at`): there is no conversation to order them by and they must not outrank one that exists. Two traps, both tested: the projects table is in SECONDS and the bus in MILLISECONDS, and a row with no `room` falls back to `proj:<session>`. Chat, Terminal and Board all load the grouped map and render `projectAgeLabel(row, talk, now)`: conversation timestamp first, tmux last-seen/up/creation only when no room has spoken, one formatter everywhere. The optional `talk` default survives only for callers on a server without Hub support.

**And each row is a SUMMARY, not just a name** (owner, 2026-08-24: "上次回复的时间 … 当前几个 Agent 的简单 logo 状态"; then "应该和terminal侧边栏一样 … 这两个可以共用"): the same `talk` map renders the last-reply time on the row (`agoShort` — ONE unit, "5m"/"2h"/"3d"; `fmtElapsed`'s "2h14m" is running-timer language), and under the name sit the project's agents as quiet mono chips (11px backend logo + name + a chat-only state dot in the one status language). The LOOK is shared with the Terminal sidebar by construction: `.side-age`/`.side-win(-name/-dot)`/`.side-wins` live in app.css next to `.side-h`/`.side-row`, both sidebars wear them (Projects.svelte dense mode swaps its scoped `.win`/`.age` classes for the shared ones), and `ui/sidebar.source.test.ts` forbids either component from restyling the atoms — a scoped rule outranks app.css silently, which is the drift that split the two headers. A component may only POSITION the shared containers (the Terminal's `.wins-indent`). States for ALL projects come on `hub_rooms` itself (`telemetry::all_states` — pure memory, derive over every hook-known window, no tmux call, no sniff; a window with no hook facts is absent, and the client reads absence as idle). A LIVE row reads its real windows via the window switcher's own `paneAgent` detection; a CLOSED row shows its DECLARED agent slots dimmed with no dot — a roster `up` would restore, not anything running.

**Sidebar summary ownership** (board #121, 2026-09-09): `sidebar.ts` owns
`rowAgents` and `rowAgentCounts`, with explicit row, pane and state-map inputs.
A row lists EVERY agent — live windows for a live project, declared agent
slots for a closed one — wrapping in `.side-wins`; the hover card adds the
live/stopped split. There is no chip cap: the four-chip cap it had hid a
project's fifth agent behind a hover count, so tmux-mobile's archivist and
blog's last two members read as absent (owner, 2026-09-28, board #261). Live
chip states use the window-name keys introduced by #120. **A chip's identity is
its name plus its occurrence** (`RowAgent.key`, `0:omp`, `1:omp`), never the
name alone: tmux auto-names a window after its command, so an adopted session
running two `omp` windows produced two chips with one name, Svelte threw
`each_key_duplicate` on load and the whole app stopped responding (owner
report, 2026-11-03, a live gateway behind CloudFront). The occurrence, not the
window number, keeps #120's rule that renumbering windows changes nothing.
Two same-named windows still share one state-map entry. **The same input
reaches every list of agent names, so every keyed `{#each}` over one keys by
`occurrenceKeys` (hub.ts), the one helper** (board #509, reviewer P1-A on the
PR): two windows with one name can BOTH be managed — a declared slot `omp` and
a second window tmux also named `omp` share the home that makes a name
managed — so the Roster's cards (`rosterGroups` gives each group and member a
key from it, standalone and inside a team) and a `/command` bubble's
recipients (`[tmm] /compact → omp, omp`) froze the selected project's Hub the
same way. The `@` palette instead offers each address ONCE, since both windows
are one `@omp`. The key is a DOM identity only: every action on a card still
addresses the agent by name, which is the ambiguity left to its own issue.
Lists of unique records (registry, teams, skills, sessions, a project's
declared slots) keep their name keys. Agent detection/icons and conversation-first time
still use the shared helpers, not another formatter or backend table.
`Sidebar.svelte` owns the unchanged aside/scrim/rows/trash markup and private
styles. It stays mounted with Hub, so its private trash-fold state survives
project switches as before. Hub retains selection/cache, the clock, sidebar
Back floor, ContextMenu action construction, confirmations and RPCs; callbacks
carry the clicked row identity. No wrapper, per-project key or copied shared
style atom is introduced.

**Historical roster grouping ownership** (board #132, 2026-09-09; retired by
the owner's 07:09 choice in #168): `roster.ts` owned the
existing team-tree construction. Solo agents and groups keep first-appearance
order at each level; full team paths distinguish nested groups with the same
leaf name. Agent objects retain identity. This is a mechanical extraction,
not a new grouping or sorting policy.
The physical `.st` box is now one declaration in `hub-atoms.css`, shared by
the roster, composer, receipt and drawer. Its Hub/parent-scoped selector has
the former rule's specificity; the 9px receipt override still wins, and
embedded pages do not receive a generic `.st` style. `.live-dot` motion and
state colors remain the existing app-wide mechanisms.
`Roster.svelte` owns the roster and fixed tap-menu roots, timer, anchor and
measurements as one Hub-length lifetime. Its selected gate stays internal;
there is no per-project key or wrapper. Hub still owns recipient/filter and
agent verbs. Two controlled bindings (`menuFor`, `cardsEl`) preserve project
reset, Back and the existing dismissal effect without a second open-state
copy or moving window capture listeners. Shared state-label/tone formatters
remain in Hub. The original 260ms mounted characterization is unchanged.
Verification on Chromium 152.0.7977.64 used nested/live/stopped cards in
1440x900 and 390x844 layouts, light/dark and reduced-motion spots. All 36
captured text/rectangle/style signatures matched; 29 PNGs were byte-identical,
with 3-39 edge pixels differing in the others (under 0.0031% of a frame).
The 44 moved private rule bodies and Hub effects/order were unchanged.
An intentionally premature menu on first selection failed the original
mounted characterization. A separate mounted case covers double-click
filter toggling and the stopped card's explicit Resume control.

### The header's server tag wraps under the name when they do not fit; the phone always stacks (#356, #359, 2026-10-13)

Since ③c-1 the Hub head names its server with `ui/ServerTag` beside the
project name. On a 390px phone the tag (`flex: none`) beside four head icons
left the name five characters ("tmux-mo…" — owner 2026-10-13 21:48: 放到项目名
下面，紧挨着); #356 stacked it by mode. The owner then asked for the same on
the desktop whenever the name would be cut (#359, 22:34), so the trigger is
FIT: `.title-stack` is a row (nowrap since #369; one class, `fit-wrapped`,
puts it in its column form — see design-language.md § Name + tag) whose first
item is the NAME LINE —
the name (or the rename input) with its chevron glued to the right edge, one
non-wrapping unit that hugs its text and does not grow or shrink for the tag
— and whose only item that moves is the tag. So inline: name ▾ tag; wrapped:
line 1 = name ▾, line 2 = tag. The first cut put the chevron OUTSIDE the stack
as a sibling, and on a wrap it centred against the two-line block, leaving a
hole right of the name (owner 22:57, two screenshots) — the chevron belongs
to the name it expands (owner 2026-08-30), on every line arrangement. Inside
the line the name shrinks (ellipsis) so the chevron stays glued when the name
alone is too long; `max-width: 100%` keeps the line inside the group. The
menu still anchors on the name element; the chevron keeps its touch box.
`compact` still stacks unconditionally. No new token, no new atom, no
measurement; the title-group's priorities (name over path, never over the
buttons) are unchanged.

### A tagged sidebar row is two lines: identity, then source (#360, 2026-10-13)

In Aggregate every sidebar row wears its server's `ServerTag` (③c-2). It sat
on `.p-top`, the row's one flex line, between the name and the unread ·
age — and there the name was the only shrinkable item, so a 240px sidebar
read "laminar-…", "tmux-m…", "Ling…" (owner 2026-10-13 22:58, screenshot):
the #356 disease in a second place. The row takes the notification row's
grammar (§ Unread, #356): **line 1 = identity** — `.p-top`: the name (the
only shrinkable item) … unread · age, short items that are the row's STATE,
`flex: none`; **line 2 = source** — `.p-source`: the tag alone, the widest
element, which yields to the name (design-language: the tag yields to the
name). `.p-source` is a flex line in app.css beside `.p-top` (a component
may not restyle the shared row atoms — `ui/sidebar.source.test.ts`), rendered
only `{#if e.tag}`: Single, or one included server, has no tag and the row
stays one line, as before #335. The ⋯ stays on the title line (its 32px room
is `.p-top`'s), the agent chips stay under both. Missing/unavailable rows are
unchanged — their name IS the server's.

### An unsent line belongs to its project

the composer's draft is per session (`hubPrefs.draft/setDraft`, `tmux_hub_drafts`), so switching projects parks the old draft and picks up that project's own — carrying the text across put a half-written line in front of the wrong agents — and a reload restores it, because a half-written message is work (owner, 2026-08-19). Written on every keystroke: one small JSON string, and a debounce loses the last characters exactly when the tab goes away. `draftUpdate()` (pure + tested) holds the two rules that regress silently — an empty draft REMOVES its key (else every project ever visited leaves a row) and the text is capped at `DRAFT_MAX` so a pasted file cannot fill localStorage and take the other prefs with it — and returns the SAME object when nothing changed, which is how the keystroke path skips the write. `renameSession` moves the draft key with the lead and read marker.

### Motion: what arrives rises, what was already there is a cut

The grammar is [motion.md](motion.md); the feed's own law is its principle 10 (the feed drives its own scroll, so nothing animates a height). What moves: a block that arrives AFTER the room settled rises in (`.appear-rise`, transform/opacity only — `scrollFeed` and the tail math measure nothing different), gated by `b.ts > openedAt`, where `openedAt` is the newest block timestamp once `selectProject`'s first load has landed and `Infinity` while a room loads — so history, an older page (`loadOlder` only prepends older timestamps) and a cached room never animate. The fold caret is ONE glyph that TURNS in `.flip` (the body is a cut), the tool-lane caret turns in `.chev`, the `.m-acts` row fades in (`.appear`; absolutely positioned, no layout), the to-tail button pops in (app.css gives `.to-tail` its `pop-in`) and its news dot with it. Roster: a card that JOINS a settled roster pops in — `rosterBase` is the set of names present when the room settled, so a project switch replays nothing for the cards already there; the unread dot pops, the needs-you word fades. Sidebar: trash rows fade in when the bin opens. The picker's scrim fades and its phone sheet rises (`sheet-up`, `--t-move`; exit is a cut). State controls cross-fade on `--t-fast`: `.acard`'s frame, wash, ring and opacity (`.sel`, `.needs`, `.off`, `.busy` — a transition, never an `animation`: waiting is not in motion), the `.st` dots' background colour (never their opacity — the statusdot contract), the drawer's `.win-pill` (`.state-ctl`), the composer's `.to-chip` costume (recipient → Everyone → note). A chat image fades in once loaded (`ChatImage` `.ci.loaded`, opacity on `--t-move`; a cached image that is already `complete` is marked loaded by an effect, so it never stays invisible) and its failed reference cross-fades to the warn tone. Reorders: sidebar project rows (keyed by project id) move with `animate:flip` on `moveMs()` — the conversation order changing is the one place a row's new position is the message — and a project that joins after the first fill fades in (`rowsBase`); stopped roster cards flip too. The LIVE roster cards render through a snippet behind an `{#if}` inside their keyed each, which `animate:` does not allow, so they do not flip yet (a wrapper element would change the strip's flex geometry). Never: an outro, a slide on a fold or the tool lane, an intro on a whole list.

**A visited room renders from memory** (moved as it was from `Hub.svelte`'s comment above `roomCache`, board #257: that file is over 2000 lines and does not grow). A room you have visited before renders INSTANTLY from memory when you return; a room you have not shows nothing until its first load answers. Without both, every switch showed the empty-room PRESET panel for the beat between `feed = []` and hub_log's answer — an "add an agent" pitch flashing in front of rooms full of history (owner, 2026-08-25: "先看到添加 agent 一个 agent list那个页面闪了一下，然后再出来消息"). In-memory only, per session; the pollers keep merging on top, so the cache is a starting point, never a second source of truth.

**The live lists are bounded at the tail** (board #301; the owner, 2026-12-14: a big project grew slower the longer the page stayed open, and only a restart, which loads the recent messages, helped). Measured with `scripts/browser/hub-age.mjs` (the tier's Chromium, not a device): a page that took one day of a big room's rows (2,570 messages, 12,200 activity rows) held 20 times the nodes of a fresh open and spent 3 to 7 s on each arriving message, because every live row stayed in `feed` and `activity` for the page's whole life. Each list is now cut back to its FIRST PAGE in its OWN walk's order (`hub-history.ts` `boundLists`, ruling 301-2): chat past 150 rows keeps exactly the rows at or above the 100th-newest `seq` and its cursor becomes that seq (the walk asks `before_seq`, exclusive, so no row below the cut is stranded, whatever its time); activity past 900 rows keeps its newest 600 by `(ts, id)` and its cursor becomes the first kept pair. A trimmed page is a fresh page by construction, and the older walk shows every dropped row back, once, in order (`hub-history.bound.test.ts`: equal times at the seam, a stepped clock). A 'more' flag is set only on a list that was cut. Rows with no `seq` or `id` (older servers) are never cut, and neither is a pending post's own row (#257: its judge reads the post's id in the feed). The cut runs in ONE function, `bound` in Hub, under ONE rule, `mayCut`: only at the tail (never in a history window, during a jump, or with an older page in flight), called where rows arrive at the tail (the feed poll, the push, the activity poll) and the moment the reader returns to the tail; a parked room's snapshot is cut by the same rule, because a room is entered at its tail (pinned by `Hub.source.test.ts`, the call sites by count). **The return after an absence** (ruling 301-4): nothing is ever installed in place of a list; it is merged into and cut at a seam. At the tail, a since-poll that says more than its page lies behind is merged and the chat list cut at that page's own oldest `seq`, decided by `mayCut` (and no pending post, by `send-outcome.ts`'s one definition) in the same synchronous step as the merge and the cut (ruling 301-5: a seam decided by another condition was refused by the cut while an older page was in flight, and 200 rows became unreachable); a consumed seam above the cursor becomes the cursor even when no row is dropped, and never moves it back; so a push that arrived while the poll was in flight is above the seam and stays; the span behind it is history, for the older walk. With a post of this room pending, the existing gap walk runs first (its pages may hold the echo), then the ordinary cut; a reader not at the tail gets the walk as before. For activity, such an answer's oldest pair is remembered as the room's seam and the list is cut there when the reader is at the tail (or returns to it, or the room is parked). Shown again (from the terminal, the files, a hidden app), the Hub reads its room AT ONCE: the feed, activity and roster polls take their first tick immediately (`poll(..., { now: true })`, untracked so the effect depends on `visible` alone; ruling 301-6: measured, a return waited about 10 s for the feed poll's first tick). What a reader returning after a night sees is what a fresh open of that room shows at that moment: its newest page and the older walk above it. The feed draws no unread boundary of its own at this point (Feed.svelte has none); what marks unread is the roster's per-agent marks (`unreadSenders` over the loaded rows and the read mark) and the sidebar's room counts (`hub_unread`), both the same as a fresh open's, and the first unread message, when it lies below the seam, is reached by the older walk like any history (pinned by the fresh-open rows of `Hub.bound.mount.test.ts`). **Named limits:** between its cuts the page holds up to 1.5 times a fresh page's messages, and at the desktop width costs up to about 1.9 times as much per event (ruling 301-9, validator's matched cells at 100 and 150 rows, headless Chromium: an activity batch 85-91 to 138-148 ms, a roster edge 122-140 to 223-230 ms, a scroll frame's median 33 to 50 ms, an arriving message 97-126 to 149-159 ms; on main's day page the same figures were 5.6, 7.7, 1.2 and 6.2 s); at the phone width, keys typed one at a time measure the same on a fresh and a day-old page; sent back to back, a page whose agents are working answers a key in the next frame instead of at once, fresh or old; no work of the keystroke differs by more than about 1 ms (rulings 301-7 and 301-11, notes 164, 165, 169: six independent contexts, one at a time 16.4 to 16.7 ms fresh and 16.2 to 16.4 ms day; back to back 4.5 to 5.0 fresh and 10.5 to 12.1 day; with only the agents' live states swapped, a fresh page with every agent working 12.3 to 12.4 and a day-old page with every agent idle 4.7 to 6.1; headless Chromium at 60 Hz, one project's draft; a 120 Hz phone and many drafts are not measured); a reader who stays in history (not at the tail) is never cut, and the page grows as before (measured by the script's scrolled-up pass); while scrolled up after an absence, the activity span below the remembered seam is not shown until the reader returns to the tail; cursorless rows are outside the bound. Pinned by `Hub.bound.mount.test.ts` (the cut at the tail and the walk back, a reader scrolled up, the return with and without a pending post, a push during the poll, the activity seam, a parked room, an older page in flight, an ask whose row was cut stays docked).

**A room unfolds** (principle 15, wave 8): switching to an UNCACHED room (a `roomCache` miss, so `roomReady` is false) shows, in place of a blank feed, three bubble-shaped skeletons alternating sides and parked at the tail (`.skel-wrap.sk-feed`, `margin-top: auto`) and three card-sized skeletons in the roster (`.sk-cards`); `.skel-wrap` keeps them invisible for the first 150ms, so a fast answer never flashes one, and they never overflow, so no scrollTop is parked — `loadFeed`'s own `scrollFeed()` lands the real blocks at the tail exactly as before (`rise-in` is transform-only, so the tail math measures nothing different). When the first load lands `selectProject` calls `unfold()` ONLY for the uncached case: `justLoaded` puts `.reveal-tail` on `.feed` (rows rise from the newest, 30ms apart) and `.reveal` on `.cards`, and a timer clears it after `revealMs()` (one move + the atom's longest 210ms stagger + margin; zero-plus-margin under reduced motion, where the atom is inert). Cleared rather than left on, because the atoms animate every child that MOUNTS while the class is present — an older page prepended by `loadOlder` or the empty-room panel would rise (principle 13). A cached room switch stays instant: no skeleton, no reveal.

**Unread, per room, for every room** (board #322, owner 2026-10-09: "我经常听到「嘟嘟」的通知了，但是都不知道是哪个窗口的提示…在左侧的会话窗口增加提示"): the read mark is the SERVER's, one per room for the human (board #334, notifications.md § The read mark is the server's); `hubPrefs.seen(session) = {seq, ts}` is this client's cache of it — seq, because two messages can share a millisecond. `markSeen` (the newest message reached the bottom of the feed, or you sent) moves the cache and sends `hub_read`; every `hub_unread` answer carries the persisted marks, which the cache adopts when nothing of its own is pending, so every client of the server shows the same unread after its next read. What counts is ONE rule, `newsKind` (hub.ts; Rust twin `rooms::news_kind`, one case table read by both suites): your own words and app narration are not news, except a finished task (a board move to review/done, `[tmm done]`). The open room's roster dot (`unreadSenders`) reads it over the loaded feed; every other room asks the server: `hub_unread` with every row's mark, answered `{count, first_seq, last_seq}` over ALL rows above it, so newer narration cannot hide an older reply. Hub asks on every sidebar read (the 20 s `hub_rooms` cadence), 400 ms after a push for that room, and for the open room when `markSeen` moves its mark (the cue clears at once, the answer confirms); an answer asked under an older mark than the room has now is dropped. A jump to a centre entry (notifications.md § The notification centre) can replace the feed with a HISTORY WINDOW; while it is on screen `markSeen` refuses, and every feed/cursor/anchor write is owned by one reading generation (§ One reading generation). The project row shows the count beside its age in `--accent-ink` (`.side-unread`, name at 650 weight, ARIA "N unread", the hover's Unread line), and the roster card wears the same `.unread-dot` — never red (design-language.md § Unread is accent ink). The phone list is the same `Sidebar`.

**Hover explains** (principle 16, wave 9): on a pointer device the roster card, the stopped card, the sidebar project row and the drawer's window pill open the ONE hover card (`use:hoverInfo`, `ui/HoverCard`) — the getter runs at open time, so it reads live state. Card: name; state (tone from the `stateDotColor` family: running → accent, waiting/blocked → warn, failed → danger, idle → none) with the detail line, backend · model (`modelLabel`), context used, how long in this state (`fmtElapsed` — `since` is epoch seconds), the `session:window` target, the project path; note "Click: address · Right-click: menu". Stopped card: stopped, the slot's backend, the path. Row: path, "N live · M stopped" (the FULL count — the row's chips stop at four), last message age (`agoShort`), unread count for the open room. Pill: command, pane count, state. No second formatter anywhere, and the live card's native `title` is gone — the one-line reading lives in its `aria-label`. Touch never sees the card; the long-press menu is its "more".
