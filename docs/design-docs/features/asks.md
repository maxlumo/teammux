# Asks — an agent's question to the person, open until one explicit act closes it

Board #106 (ticket 1a of `docs/exec-plans/board-dashboard.md` § 9; the owner's
request of 2026-11-11 05:23 and his approval at 07:22). The design's § 3 is
the source; this doc holds what the code does and why.

Owner: "现在还是agent信息量太大了，人处理不过来，或者错过重要信息." A question
to the person was a chat line: twenty later lines buried it, so the asker
repeated it (the Fable 5.2 question went out four times in 20 hours). An ask
is the one thing the stream cannot hold: a question that is **open**.

## Shape

- **One message, one companion row.** The ask is ONE `hub_msgs` row (kind
  `ask`, to `["human"]`), so the room, `tmm log`, search and every older
  client see it. Its body is composed from the structure by ONE function,
  `projects::asks::compose_ask_body`: `@human [ask] <question>`, then a
  `KEY · label` line per option (`(recommended)` on one), then `(#N)`. The
  `hub_asks` row (schema v39) holds only the structure and the state:
  asker, asker home id, question, options, recommendation, issue, state,
  the closing message's seq and time, the chosen key, the delivery outcome,
  and `said`, the closing act in its own words without the quote of the ask
  (`B · beta — keep 24px`, `dismissed: …`, `skipped: …`, `withdrawn: why — citing …`).
  `tmm ask list --all` prints `said` whole: an excerpt of the closing body
  spent itself on the quote of a long question and hid the answer, in the
  very list a stopped asker reads (validator F3).
  The question is in the row too, as structure, so a client never parses
  the body (leader, G4).
- **The id is the message's seq.** `tmm ask` prints it; `tmm log` shows it.
- **Five states, four terminal**: `open`, then exactly one of `answered`
  (the person: an option and/or text), `skipped` (the person: no answer
  needed, or already given in the conversation; board #298), `dismissed`
  (the person: "I will not answer this"), `withdrawn` (the asker, saying
  why, optionally citing a room message).

## Rules and their reasons

### One transaction closes it, and only the first commit (the #92/#95/#98/#100 lesson)

`Store::ask_close` runs under `BEGIN IMMEDIATE`: read the row; if it is not
`open`, return it (`applied: false`) and write nothing; else INSERT the
closing message under the DERIVED id `ask:<seq>:close` and UPDATE the state
`WHERE seq = ? AND state = 'open'`, which must change one row. Both or
neither. Every close of one ask shares the id, so `hub_msgs.id UNIQUE` is a
second guard: two closing messages of one ask cannot exist. An open ask
whose closing id is taken is a broken record and an error, not a race.

So: two clients answering at once — one applies, the other reads the
winner's answer back and sends nothing; an answer racing a withdrawal —
first commit wins; a lost reply retried — the same row back, nothing written
or typed again. No read-then-write in the caller decides anything. Pinned by
`two_connections_closing_one_ask_one_wins` (two connections, and two threads
on two connections), `a_closed_ask_refuses_every_close_and_shows_the_winner`,
`an_open_ask_with_a_taken_closing_id_is_an_error_and_changes_nothing`.

A refused close is an ANSWER (`{applied: false, refused: "already answered
at HH:MM", ask}`), not an error: the client repaints from the winner's row,
and a retry of the winner's own call reads its own answer. `tmm ask close`
exits non-zero on it, saying nothing was written.

### Nothing is typed before the commit; after it, the composer's one path

The person's answer or dismissal is a message to the asker:
`@<asker> [re <asker> HH:MM: 「…」] KEY · label — text`, the quote being the
ask's, as `--re` would make it. Since board #267 its asker's line is a HELD
deliveries row written in `ask_close`'s own transaction, with the closing
message and the ask's state, and only on the applied branch; it is delivered
after the commit (`posted::prepare_held` before it, `Held::deliver` after), so a
gateway that stops in between types it once at the restart instead of losing
it, and a close that did not apply holds and types nothing. Pinned by
`roads_held_tests.rs` (road 4: the stop after the close, for an answer and a
dismissal; a repeat refused; the all-or-none; a busy asker held and said
`found`, as before). **Named limit:** the ask's delivery word is written after the delivery, in its old words, so a gateway that stops between the close and that write leaves it unset FOR GOOD, though the restart types the held line: the card then says "no delivery recorded yet" and `tmm ask list` prints no delivery suffix (measured by validator at 16ef3709, #267 note 26). It never claims a delivery made or failed. The injected delivery seam and its row
(`the_line_is_handed_to_delivery_only_after_the_commit_and_only_once`) went with
the old door.

The line goes to the asker ALONE (`posted::prepare_held` with its one
recipient given instead of read from the body). An `@other` or
`@all` in an option label or the person's comment is text: before round 1
`deliver_mentions` re-read the body and typed the answer into a second
agent's pane (validator F2, measured in the rig). Pinned by
`an_answer_naming_another_agent_reaches_only_the_asker`, red with the old
routing.

What that path did is recorded in `hub_asks.delivery`, beside the decision,
never merged into it:

| asker at that moment | delivery | what happens |
|---|---|---|
| live pane | `found` | typed once, quoting the ask |
| CLI exited to the shell | `found` | held and typed once at the restart (#77) |
| stopped | `stopped` | nothing typed, nothing queued: hub-composer.md's no-second-queue rule. The asker reads `tmm ask list --all` after a restart (its prompt says so) |
| removed, or a same-name replacement | `gone` | recorded only |
| tmux or the home could not be asked | `unchecked` / `unknown` | nothing typed |

Pinned with real tmux and the fake codex of #77: `a_live_asker_…`,
`an_answer_to_an_asker_whose_cli_exited_…`, `an_answer_to_a_stopped_asker_…`,
`a_same_name_replacement_is_not_the_asker`.

`found` therefore means **handed to the delivery path**: typed into the asker's
pane, or held until its turn ends or it restarts. It is not a receipt (a held
line can still be retired when the asker is removed, #116), so the client shows
it as `Sent to <asker>` / `已发给 <asker>`, never "delivered" (board #107,
reviewer R2). The server records delivery after the close's push, so a reader
may see an answered or dismissed row with no delivery yet; the client says so in
its own words (`no delivery recorded yet`) and reads again (hub-feed.md § the
ask bubble).

### A skip closes without a refusal, and is never an approval (board #298)

Owner, 2026-12-14 01:29: "每次 ask 卡片里，有时候卡片其实信息我不需要回复或者在后边对话里已经说了，就可以怎么跳过，而不是 dismiss 的时候还说 我不回答这个问题". Before this, the
only close for a card the person had nothing to add to was the dismissal, which tells the asker "I will not answer
this". So the card offers three acts: **Answer**, **Skip** / 跳过, **Won't answer** / 不回答 (the dismissal, kept under
its own words), with Discuss beside them, which closes nothing.

- **Its own state and its own method.** `skipped` is a fifth state, not a kind of the dismissal: one field says one
  thing, and every reader (`tmm ask list --all`, the card, the counts) shows it by its own word with no new logic.
  `hub_ask_skip {seq}` is a new method, not a parameter of `hub_ask_dismiss`: an older server given an unknown
  parameter would close the ask in the REFUSAL's words, silently, while an unknown method is refused by name, and the
  card says so on its `Not sent: …` line. So no cap. It runs the same close as the dismissal (`close_by_person`: one
  transaction, the asker's held line, its lifetime), so every rule above holds for it, the delivery words included.
- **The words** (ruling 298-1 (2)), one sentence in the stored `said`, the line typed to the asker, the prompt and the
  skill: `skipped: no answer needed, or already given in the conversation (not approval of your recommendation: read
  the room since you asked; if you still need something, say it in ONE room message to the person; do not open the
  same ask again)`. An asker that finds no answer in the room and still needs one says so once; it neither stalls nor
  guesses nor asks the same again. The const is `SKIP_SAID` in `server/hub_rpc/asks.rs`.
- **Schema v47 rebuilds `hub_asks`** (SQLite cannot change a CHECK in place). The table's ONE text is
  `Store::hub_asks_sql` in `store/asks.rs`, used by the create and by the rebuild: the old table renamed aside, its
  index dropped (an index keeps its name when its table is renamed, so `CREATE INDEX IF NOT EXISTS` would find the old
  one), the new table made from the text, every row copied by column name, the old table dropped. The reference to the
  message and its cascading delete come with the text. A state.db backup precedes the deploy.
- **Old clients, a named limit and its window** (ruling 298-1 (6)): an app build older than this change has no Skip,
  and its card shows an ask skipped from another client in the withdrawal's words ("Withdrawn by <asker>"): its closed
  branch fell through to them for every state it did not name. No projection can be truthful for it (`dismissed` is
  the refusal the owner does not mean). So the gateways and the new APK and Mac app go out in one step, and the owner
  is told to install the apps before he skips from any client; until he does, a skip made on one client reads wrongly
  on an old one. The new card names its closed states and shows `Closed` for any other, so a later state never reads
  as a withdrawal again.
- Pinned by `store/asks.rs` (`a_skip_racing_another_close_has_one_winner`, the skip in every closing-edge row, and
  `v46_asks_are_rebuilt_with_the_skipped_state_and_keep_every_row`: a fresh and a migrated store hold the same table
  text and index list, every row kept, `skipped` taken and an unknown word refused, the cascade kept);
  `server/ask_tests.rs` (the door: the person's own close in its own words, a later close refused with the skip as the
  winner, a wrong-typed `seq` refused); `roads_held_tests.rs` road 4 (a skip held across a stop is typed once at the
  restart); `AskCard.mount.test.ts`, `asks.test.ts`, `Hub.ask-dock.mount.test.ts` (a double press on Skip with a second
  ask behind it skips one, folds, focus on the line; a skip from another client on the close push) and
  `Dashboard.mount.test.ts` (Needs you and its count follow a skip here and one pushed from elsewhere); and
  test:browser's three-acts cases (`scripts/browser/ask-dock.mjs`, `phone-390/skip` and `desktop-1280/skip`): the acts
  row read in both languages, frames `dock-*-skip-open-<en|zh>-<dark|light>.png`; at 390 the English row's wrap,
  measured before the presses; then three asks behind each other, one REAL press each: Skip (and a second press at
  the same point, which closes nothing more), Won't answer, an option. Each close is judged by the door the page was
  asked through and the closed word the feed's record then reads; after each, the next ask folded with the focus on
  the line. The two-connection race rows (`a_skip_racing_an_answer_or_a_withdrawal_has_one_winner_both_callers_see`,
  a barrier) and the ordered ones are separate rows. At 390 in English the row wraps (Discuss in chat on a second row), and with the dock's cap the second row
  is inside the card's own scroll: the person scrolls the card to reach it, as for any card taller than the cap.

### The asker is a lifetime, not a name (G1)

An agent removed and created again under the same name is somebody else and
never receives the old ask's answer. No lifetime identity of a managed home
existed, so one is added: `<home>/home-id`, a uuid published the first time
it is asked for (`projects::asks::home_id_at`). It is written to a private
`home-id.<uuid>.tmp` and then linked into place with a link that never
replaces, so no reader can see it partial: the first version created the file
empty and filled it after, and two of eight barrier-released first readers
saw it empty in 139 rounds (validator F4). The loser of the link reads the
winner's id; a writer killed between the two steps leaves only its temp file,
which is never read as an id and is removed by the next writer once a minute
old; an empty `home-id` (not one we published) is an error, never replaced.
Pinned by `a_home_s_id_is_published_whole_once_and_a_new_home_has_another`
(200 rounds of eight barrier-released readers; red at round 0 with the old
create-then-write) and `a_leftover_temp_file_is_ignored_and_an_old_one_cleaned_up`. The one definition is `projects::asks::home_id(session, window)`,
beside `managed::managed_home`. A restart and a config refresh keep the
directory and so the id; a removal deletes it; a fork gets a fresh home
(`spawn::fork` never copies one), so a new id. Pinned in the fork test
`a_fork_of_a_solo_agent_launches_its_def_in_a_fresh_home`. Inode numbers are
not used: they are reused after a delete.

### A name is resolved once, at the door (reviewer R2, round 3)

`hub_ask` and `hub_ask_withdraw` resolve the typed `from` through the ONE
`address::Names` (`projects::names::resolve`) before the home and lifetime
checks, as every live-agent door does (agents-overview.md § physical name and
label): the physical name, the current label and a previous label all reach
the agent. The row and the wire keep the physical name. `hub_ask_list`
carries the project's `labels`, and `tmm ask list` shows each asker by its
current label, as `tmm board list` shows an assignee. Pinned by
`the_ask_doors_resolve_labels_and_the_list_carries_them` (asked under the
current label, then a previous one, then the physical name; withdrawn under
each; another agent's label refused), red with the resolution removed.

### A held answer and a removed asker (#116)

The home id is checked where #106 hands the line over, and the delivery
carries it on (`prepare_held`'s given lifetime, bound before the close's transaction): the one
delivery path types a line only into the lifetime it was meant for
(hub-composer.md § A line is typed only into the lifetime it was meant for,
#116). Its write step observes the pane with its server and process,
compares the window's home id with the asker's, then types to that pane only
under the native guard of that observation (#117: a pane id is unique only
within one tmux server), so an asker removed and created again between this
check and the keys, even on a new server, gets nothing. An answer HELD
for a busy or exited asker keeps the asker's home id in its row
(`deliveries.home`), and its flush is checked the same way; a remove drops
the asker's held answer in its own call (`undelivered (the agent was
removed)`). Pinned by `a_held_answer_never_reaches_a_same_name_replacement`
(the asker's home replaced while its answer is held: nothing typed, the row
retired; removing the asker drops a held answer), red with the check off.
#106 and #116 merge and deploy together, so no build carries `tmm ask`
without that boundary (leader, note 61).

### The doors are as strong as today's, and no stronger (G3)

On the gateway socket a same-uid caller can call any RPC and names its own
`from` (a courtesy flag, as `hub_post` says). So an ask's answer is exactly as
authentic as any message recorded as the person's; no authentication is
claimed. What the doors do enforce:

- `hub_ask` refuses a `from` that is not a managed home of the project, and
  records that home's id.
- `hub_ask_answer`, `hub_ask_dismiss` and `hub_ask_skip` read no sender: they
  always record `human`. `tmm` has no answer verb.
- `hub_ask_withdraw` requires the asker's name AND its current home id to be
  the ask's. A cited `--re` message must be one of THIS room (leader, note 4).
- Every supplied field has its one type, or the call is -32602 with nothing
  written (`server/hub_rpc/asks.rs` `opt_str`, `opt_number`, `options_of`):
  `options` an array of exactly `{key, label}` strings, `recommend`, `question`,
  `from`, `why`, `option`, `text` strings, `issue` and `seq` integers, `re` a
  seq or an id, `all` a boolean. Absent and null mean "not given"; nothing of
  another type is defaulted away (validator F1: `options` as an object, a
  numeric `recommend` and `re: true` used to be stored as no options, no
  recommendation and no citation). Pinned by
  `a_wrong_typed_field_is_refused_and_nothing_is_stored`. The types are
  checked BEFORE the ask's state is read, so a malformed field on a closed ask
  is still -32602; only a well-formed call reaches the state, where a retry
  reads the winner (round 2, validator note 44: `option: 1` on an answered ask
  came back "already answered").
- Validation runs once, at the door (`projects::asks::validate`): a question
  of 1-4000 characters; at most six options; keys of 1-8 ASCII letters or
  digits, unique ignoring case; labels of 1-200; the recommendation one of the
  keys; the issue on this project's board. A refusal is -32602 with nothing
  stored.

### An approval is never inferred

A "可以" typed in the chat names no ask (on 11-10 it could have meant either
of two 48 px questions). Only the person's own act on the ask answers it. An
asker that reads a chat line as its answer can only withdraw, citing it:
`[re …] withdrawn: answered in chat — citing [re human HH:MM: 「可以」]`. The
record then holds the agent's reading with the person's words beside it.

### Asks follow the room

The row hangs off its message (`REFERENCES hub_msgs(seq) ON DELETE CASCADE`,
with the store's foreign keys ON after `init`, asserted in the test). A
project rename keeps its recorded room; an archive keeps it; a delete keeps
the room (projects.md) and so its asks, whose asker's home is gone. Pinned in
`asks_follow_the_room_through_a_rename_and_an_archive` and
`a_purged_ask_message_takes_its_row`.

### The capability is `asks`, not `dashboard` (G2)

The login answer's `asks` says the `hub_ask*` methods exist. `tmm ask` refuses
an older server before sending: a question sent there as a plain message
could never be closed. The dashboard's read (#108) brings its own
`dashboard` cap, so a client that sees `asks` never expects `hub_dashboard`.

### Teaching

The shipped prompt block gains one bullet (a question only the person can
answer goes through `tmm ask`, one question with options and a
recommendation; never repeat an open ask; after a restart read
`tmm ask list --all`; since #298, what a skipped ask asks of the asker, in the
skip's own words), and the tmm-cli skill a section. Existing homes get
the prompt at their next launch, as every prompt change.

## The dock: an open ask stays at the bottom of the message page (board #259)

Owner, 2026-12-10: "agent ask的提升卡片 在消息页面应该保持在最下方 避免被其他消息冲的看不见了". Measured on
main 8e76600e (the three-gateway rig, two open asks then 50 later lines): both cards sat 2508-3791 px
above the feed's viewport at 1280x900 and at 390x844; the person had to scroll back to answer.

- **One dock, in flow.** `hub/AskDock.svelte` stands between the feed and the roster, so the feed
  shrinks and nothing covers it or the composer. It holds the room's OPEN asks (`AskBook.docked`, every
  open row of the room, oldest first, whether or not its message is in the loaded page) and draws the
  shown one with the SAME `AskCard` on the SAME book as the feed did: options, recommendation, the
  free-text box, Skip, Won't answer, Discuss, the draft. Its edge against the feed is 1px of `--border`, so it holds
  under pure black (#260). Its content keeps the feed's reading column: the feed's inline padding
  (`--feed-inline`, one definition on `:root` in app.css, 10px in the Hub's compact layout, worn by the feed
  too; at b1fb3702 it was defined in Hub, and a Feed mounted outside the Hub, test:browser's reading page,
  lost its padding) and the message
  measure (`--msg-max`), so at 1280 the card's left edge is the bubbles' (leader, on the 64b114e9 frames).
  The LINE takes the dock's full width at both widths, its chevron at the row's end (leader, on the
  b1fb3702 frames: at 390 the line stopped at the measure and showed 14 characters of the question): the
  question takes the line's free width and keeps at least half of it, and only then does the lead yield;
  after the lead, the asker's name shortens with an ellipsis (a name may run to 64 letters, agents.rs
  MAX_NAME_LEN: at 7bfdd6a2 such a name did not shrink and pushed the question wholly off the screen at
  390, validator-2 note 39), so the count and the chevron never leave the row, folded or open. The line's
  accessible name always carries the whole asker and question.
  No server or `tmm` change; nothing in the room record changes.
- **The feed keeps the record.** While the dock holds an open ask, that ask's bubble shows its question
  and ONE door, `Open · answer below` / `待回答 · 在下方回答`, which opens the dock on that ask; no second
  set of controls. A closed ask's bubble is the outcome as before (hub-feed.md § An ask is a bubble).
- **A closing control never arrives under the person without their own act** (ruling 259-2, the
  reviewer's objection on 259-1): an option's press IS the answer and a close is final, and the bottom
  of the message page is where the person taps most. So the dock is FOLDED, one line (the asker, the
  question's start, `+N` for the others), whenever an ask becomes the shown one otherwise: the room is
  shown (a room change, the Hub shown again), an ask arrives into an empty dock, the shown one closes and
  the next takes its place. It OPENS only on the person's press on that line or on a bubble's door, and
  stays open on THAT ask through feed pushes and later arrivals. **The line stays where it was
  pressed** (ruling 259-3, the reviewer's P1 measured on the 64b114e9 frames: with the line at the
  dock's top, opening moved it up and the card's last row, Dismiss, arrived under the finger, so a double
  press dismissed the ask): the line is the dock's BOTTOM edge, against the roster, and the card opens
  ABOVE it, so a second press at the same point folds it again. The line's last control, in both states
  at one place, is the atom's disclosure chevron (`CommandButton`'s `expanded`, the glyph that turns);
  the count and previous/next sit before it, and close nothing. The line leads with the Dashboard's own
  words for an ask waiting on the person, `Needs you` / `等你处理`. A press begun elsewhere and released
  over a line that arrived meanwhile opens nothing (a click needs both ends on the line). No timer: a guard of one `--t-move` is
  shorter than the time a person needs to notice the change. No height is animated (motion.md: the feed
  drives its own scroll); the dock arrives with `.appear`. The shown ask and the fold are DERIVED in the
  book (`shown`, `dockOpen` from the person's last choice, `openDock`/`foldDock`/`stepDock`), so a
  remount keeps them, and the shown ask is held by its seq: another ask closing or arriving never swaps
  the card being read. Open, previous and next (44 px on touch, named) walk the open asks with `1 / N`.
- **Focus.** It is never moved into the dock when the dock appears. After a close made from the dock it
  goes to the dock's line, never to a control that closes. The line is a button with `aria-expanded`
  and a name that says the asker, the question and the count (`alice asks: … (1 of 2)`).
- **On the phone the composer's focus folds it** (the keyboard is up for the composer), and an ask that
  arrives then shows folded; the app's keyboard fact (`html.keyboard-open`) is NOT the trigger, since it
  is also true while the person types in the dock's own box.
- **The cap: open, the feed keeps at least as much height as the dock.** The dock's height is capped at
  half of what it shares with the feed (read from the two boxes: the column's height is the layout's,
  not a definite one a percentage could use), its card scrolling inside below the line, and the focus in
  its answer box brings the box and its Answer button into view. No existing figure of
  design-language.md covers a panel that shares a scroll column, so it is this doc's, with what it leaves
  (test:browser, pinned Chrome): at 390x844 the open card fits whole; at 390x508 (a keyboard simulated by
  the viewport's height) the dock gets 186 px and the feed keeps 187 px with the box and Answer in view,
  the composer below; folded, the dock is one 44 px line (28 px at the desktop control height).
- **The reading filter does not hide it.** Every open ask to the person is docked whatever the filter
  shows, and answering one from an agent outside the filter is allowed: the answer goes to its asker by
  the ask's own id, never through the composer's send, so #482's lock is not what this is
  (hub-composer.md § The reading filter locks the target). The asker's name is on the line at all times.
- **Drafts per room and ask, in memory**: another room's drafts are kept aside and come back with it; one
  whose ask closed or is no longer listed at the return's full read is dropped. A reload loses a draft.
- **Discuss from the dock** arms Reply from the ask's ROW, never the feed's: `re` is the ask message's seq
  (hub_post takes a seq or an id), the quote's sender the asker and its preview the question, so it works
  for an ask whose message is older than the loaded page (leader note 20).
- **Named limits**: a real phone keyboard is not tested here (the owner's look); the folded line and the
  chevron are two controls with one toggle (the chevron is the fixed second-press target).
- Pinned by `asks-dock.test.ts` (the derivation: oldest first, folded, held by seq, the next after a
  close folded, previous/next, a room change, drafts across rooms), `Hub.ask-dock.mount.test.ts` (the
  real Hub: the record and its door, ONE live card, a draft across a feed push and a room change, a
  double press answering one ask only with focus on the line, a withdrawal and a dismissal, an arrival
  folded, the filter row, the phone's composer focus, Discuss armed from the row with neither ask's
  message in the loaded page), red on 8e76600e; and test:browser's dock cases
  (`scripts/browser/ask-dock.mjs`, on the pure black page's two loads): the line inside the viewport
  between the feed and the composer with the ask's message 50 lines above, folded at first, the open card
  whole inside the viewport at 1280 and 390; two REAL presses at ONE point on the folded line's left end
  open and fold it with no answer or dismissal asked for, the line's box unmoved, the chevron likewise,
  the chevron at the row's end and the folded question at least half the line; a 64-letter and a
  one-letter asker at 390 and 1280, judged by what is VISIBLE (the question's intersection with the line
  and the viewport, the name shown, the count between the line and the chevron, the chevron inside the
  viewport at one place, the accessible name whole), red on 7bfdd6a2's layout;
  and at 1280 the card's left edge on the bubbles'; a press held on the feed while an ask arrives and
  released on its line opening and answering nothing; the top line moving at most 1 px when the dock folds, opens,
  goes and arrives, and the back-to-tail control reaching the tail with the dock up (1280); the keyboard
  cap at 390x508; the edge under pure black. Frames (`dock-*.png` in the run's `frames/`): default dark at
  1280 and 390, pure black at 390.

## Not here

The chat bubble and the bell (#107), the dashboard's read and view (#108,
#109). No cap on asks (a cap loses questions), no reminders (the stream
again).
