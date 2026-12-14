# The dashboard read — one derived answer per project

Board #108 (ticket 2a of `docs/exec-plans/board-dashboard.md` § 9, read § 4,
§ 5, § 8; the owner's request of 2026-11-11 05:23, approved 07:22). The view
that draws it is #109. Rulings: leader notes 4 and 6 on #108.

## Shape

`hub_dashboard {session}` (cap `dashboard`), ONE read:

| part | source |
|---|---|
| `asks` | the room's open asks, `store::asks::ask_list` (#106) |
| `board.counts` | this session's row of `projects::board_counts` (the Board's own grouped count) |
| `board.oldest_doing` | the doing issue whose `updated_at` is oldest: `issue_oldest_change`. Named `last_change`: any edit or note moves it, so it is never "in doing since" |
| `agents` | the live agents of `agent_states`, the ONE fold `hub_agents` answers with, read once per call: `state`, `detail`, `since` as derived, plus `issue` (the doing issue it is assignee of, `issues_held`) and `status` (its newest status row's own words, `rooms::latest_status`: the sender's newest row `rooms::status_text`, the one parser, accepts, with NO window, see below) |
| `stopped` | managed homes (`managed_names_in`) with no live window: counted, not listed |
| `finished` | issues that entered done in the last 24 h by `issues.done_at` (board.md § An issue knows when it was done) |

`hub_ask_counts {}` (cap `dashboard`, answered before the session gate like
`hub_board_counts`): every room's open asks in one grouped read, keyed by
the project's room.

Units follow their tables: the board's times are seconds, the room's ms.

## Rules and their reasons

### Nothing is classified twice (leader, note 6)

"Failed" is never an agent's state on the server (hub.ts `stateDotColor`,
#354). What the card shows as needing a person is a detail in the client's
`PERSON_DETAILS`, which only the client has. So the server returns each live
agent's derived state, detail and time unclassified, and the client counts
and picks the rows with `needsPerson` and `stateDotColor`; the roster card
and the dashboard row for one agent cannot disagree. Pinned by
`the_dashboard_is_one_derived_answer` (the dashboard's state and detail for
`dev` equal `hub_agents`').

### A dashboard agent is a managed one (reviewer R2, round 2)

The rows and counts are the MANAGED agents of the fold (`managed == true`),
the Hub roster's own rule (`Hub.svelte` `managedAgents`): a CLI started by
hand in a window is a terminal thing and never a dashboard row. Pinned by
`a_hand_started_cli_window_is_not_a_dashboard_agent` (hub_agents still lists
it, managed=false).

### "Could not ask" is never "none" (reviewer R1, leader notes 33 and 39)

`agent_states` says how its pane listing went (`panes`: `ok`, `absent`,
`failed`, by `tmux::session_confirmed_absent`, the delivery path's one
classification of what tmux KNOWS). A session tmux says is absent is a
conclusive empty roster: a stopped project answers no live agents and every
managed home stopped. A listing that could not be made, a project that
could not be read and a homes directory that could not be listed are each an
error of the whole read (-32603), so the client keeps its last complete data
muted (AC4) instead of showing "nobody live, all stopped" or "none stopped".
Pinned by `a_failed_pane_listing_is_an_error_and_an_absent_session_counts_its_homes_stopped`
(an injected lister, `roster_with`) and
`an_unreadable_agents_directory_is_an_error_not_zero_stopped`.

The fold reads the project ONCE (`roster`, round 3): a failed project read
makes its observation `failed` too, since no row's `managed` is then known,
and the dashboard takes the workspace from the fold for the stopped count.
Before, the fold swallowed a failed read into "every row unmanaged" and the
dashboard's own second read could succeed and count every home stopped
(reviewer, #108 note 46; source-confirmed, the transient trigger not
measured). Pinned by `a_failed_project_read_in_the_fold_refuses_the_dashboard`.

The fold's project must also BE the session it lists (round 4): a project
whose current session differs from the listed one means the dispatcher's
resolution of a previous session name was lost (its fallback to the asked
name on a failed read, #118), so tmux's "absent" would be about the wrong
session; the observation is `failed`, never "all stopped" (validator note
56). Pinned by `a_fold_listing_another_session_than_its_projects_is_no_reading`.

### Everything comes from ONE project row and conclusive observations, or the read refuses (round 5)

Every input was listed (#108 note 71) and each that could pass a failed
resolution as valid is closed:

| input | source | rule |
|---|---|---|
| session | the dispatcher | must be the fold's project's current session (round 4) |
| room | the fold's project row (`hub_rpc::fold`): its recorded room, else `proj:<session>`, `session_room`'s rule from the same row | never the dispatcher's `room` (reviewer note 65) |
| project, panes | the fold | a failed read is `failed` (rounds 2, 3) |
| membership | ONE `managed_state` per live window (the fold reads it once; `home_managed` on each row) | a marker that cannot be READ is `failed`; membership is the marker, the detected CLI kind is display only, so a managed home whose recipe cannot be parsed is still an agent, with the fold's DERIVED state (e.g. `exited`), never `shell` (amendment A, B) |
| stopped | `managed_names_checked_except(workspace, live windows, reader)`: the homes the fold did NOT observe, through the same reader | an unreadable home is an error, never a smaller count; a home with a live window is never stopped and never read again |
| a managed agent's state | `exited::shown_owned(…, observed membership)`: `classify` takes the fold's observation | never a second marker read (validator note 94; `shown` keeps its own read for its other callers) |
| labels | `names::names` | display only: a failed read shows physical names (logged), as in `hub_agents`; no row or count depends on it |
| ask chip key (client) | `roomOf(project)` (projects.ts): the recorded room when NON-EMPTY, else `proj:<session>`, the server's rule; the ONE client spelling, also used by the project sort, the notification room lookup and the Hub's unread key | a project with no or an empty recorded room shows its chip (validator note 81: the wire carries `''`) |

A refusal names its cause (`inconclusive`: the project, the panes, or a
home marker by name; the homes listing has its own words), and each cause
has its own test. Pinned by `the_dashboard_reads_the_room_of_the_folds_project_row`,
`the_fold_builds_rows_from_one_marker_observation`,
`a_managed_home_with_an_unreadable_recipe_is_still_counted`,
`the_dashboard_reads_each_home_marker_once` (the closing test, through the dashboard path: a reader conclusive on a home's first read and Unknown on any later one),
`an_unreadable_marker_of_a_live_agent_is_no_reading`,
`an_unreadable_stopped_home_is_an_error_not_a_smaller_count` and the Board
mount test for a project with no recorded room. The dispatcher's own
fallbacks (session and room) are #118.

### The latest status has no window (leader, amended ruling)

An agent's latest status line is its newest room row the one parser
accepts, however much unrelated traffic followed it. The first cut read
only the room's last 2000 messages, so a status line vanished after 2000
later messages while it was still stored (validator, measured). The read
walks the room's status-shaped rows newest first, skips any the parser
rejects (a newer malformed `[tmm status broken` cannot hide an older valid
line), and stops once every live managed agent has one; its cost is bounded
by how far back the oldest wanted line lies, not by traffic. Measured once
(isolated Docker runner, rusqlite's bundled SQLite, a SEEDED room of 12,601
messages, the size of this host's room log on 2026-11-11, with the only
status line the oldest row, the worst case): `latest_status` 12.3 ms, the
whole `hub_dashboard` 44.1 ms. Pinned by
`the_latest_status_survives_traffic_and_a_malformed_newer_candidate` and
`the_latest_status_read_cost_on_a_real_sized_room`.

### A status line is shown only for the agent's current work (board #149, 2026-11-25)

The owner's screenshot of 2026-11-17 03:10: under Now, validator's row named the issue it held
(#147) and, as its status line, "#145 own Docker modules green …", a progress note it had sent about
seven hours earlier on another ticket. The age was on the row, but the words described finished work
under a different issue, which is not a true read of now. So the line is shown only if it was sent
during the agent's CURRENT work: at or after the start of its OPEN turn, and, when the row names an
issue that was handed to the agent, at or after that hand-off (`status_is_current` in
`hub_rpc/dashboard.rs`, the one predicate; the line is still chosen by `latest_status`, then
judged). No open turn (idle, a CLI starting or back at the shell, a window no hook ever spoke for):
no line; so a row that needs a person after its turn ENDED (a provider failure) and an exited
CLI show no status line either, while the row's detail carries the cause (reviewer on #149:
accepted as one predicate, with no second "ended turn" notion). Every time is derived, none is read from text: the open turn's start is telemetry's
(`AgentStatus.turn_ms`, set in `derive_from` beside `since`, in milliseconds; while the agent WAITS on
an ask it is the turn's start, not the ask's), the hand-off is the board's own record (`issue_handoffs`, STORED with
an assignment's brief at its room row's time, board #120; typing it into the pane follows, later
for a busy agent, so a line sent in the same turn after the brief was stored but before it was typed
is hidden under the new issue, which is the intended reading), the line's time is its room row's; all three are
compared in milliseconds, so a line sent earlier in the turn's own second is not this turn's
(validator's boundary on #149: a turn at .630 had shown a line from .629 when the turn was read in
seconds). A SELF-take
(`tmm board take`) records no hand-off, so for a self-taken issue the turn edge alone decides: a
line from the same turn, sent before the take, stays. The rule is the server's, so the gateway's
update fixes every client already deployed. Pinned by `dashboard_tests.rs` (#149: the owner's case,
a line of this turn also while it waits on an ask, no open turn, a hand-off after the line, a
self-take, the millisecond boundary) and `telemetry.rs`
`the_open_turn_is_known_to_the_millisecond_live_and_replayed`.

### Notes for you are the client's (leader, note 4)

The bell's "to me" predicate lives in the client (`notifications.ts`), so the
server gains no second one: Notes for you is the notification centre's To-me
filter over a room read, asks left out (#109). `hub_dashboard` carries no
notes.

### Done is a fact of the board, not a sentence in the room (leader, note 4)

Finished · 24 h reads `issues.done_at`, never the room's `[tmm] board #N … →
done` lines: parsing a body is a second source (tenet 8), and the line keeps
an old title.

### An empty board with asks is still a row

The Board sidebar hides empty boards (#39). A project with open asks and no
issues stays listed (`visibleBoards(rows, counts, asks)`), or its asks have
nowhere to show. Pinned by the `visibleBoards` and Board mount tests.

## The view (board #109)

`hub/Dashboard.svelte` draws it, `hub/dashboard.ts` holds its logic (pure,
tested), and `Board.svelte` gains only wiring: the page head's
`ui/Segmented` (Dashboard · Kanban; 概览 · 看板 — named Kanban by the owner,
2026-11-17 08:57, #153), the choice remembered per device
(`tmux_board_view`, Dashboard by default, the owner's D2), offered only on a
server that announces `dashboard`. Since #147 the Hub drawer's embedded board
offers it too (§ In the Hub drawer, below).
The view takes the Board's own server RPCs (`api` prop), so no page names a
server behind its scope.

- **Needs you**: the open asks (`hub_dashboard.asks`, the server's list and
  its count, oldest first) through #107's `AskCard`, the one ask component, in
  its `compact` form (leader note 88): the asker's label and the ask's age
  (the Board's tick) on each card, the question clamped to 3 lines and,
  only when it is actually cut (measured after layout and on each resize;
  leader note 87; an OPEN question that fits its three lines after a resize
  is plain text again, note 95), a toggle opened by a tap on it (a tap on a link inside is
  the link's) wearing the one shared focus ring (`[role=button]` joins it in
  app.css); a question that fits is plain text, no role and no tab stop, options,
  Answer, Skip, Won't answer, Discuss and the closed and delivery wording as in the chat, over the view's
  own `AskBook` for the project it shows (the store the Hub uses). It follows
  the room at the view's read boundaries (`ensure`, else `reconcile`) and on
  the server's push of an ask or of the line that closed one (the Hub's own
  feed source, through the Board's connection), so an answer given in the
  chat, or on another client, repaints here, and one given here repaints
  there by the same push. A push while the view is hidden reads nothing (L6
  covers every origin, leader note 76): it marks the book stale, and the
  next showing's entry read reads it in full; a full read a push QUEUED
  while the view was shown is retired when the view hides (`AskBook.retire`,
  note 80) and marks it stale the same way; when the project changes, the
  read queued for the project left is retired; and the view's teardown
  disposes its book with its snapshot loader (`AskBook.dispose`: every
  queued read retires unrun, none starts after; note 85). An answer or a dismissal here reads the dashboard
  again, so the closed ask leaves the list. Drawn only on a server that
  announces `asks`, by the last login's answer (a closed socket keeps the
  cards and their drafts, muted). An ask whose row is not loaded shows who
  asks what as plain text, never a second card. "Discuss in chat" is the
  chat bubble's Discuss (hub-feed.md, #107; leader #109 note 82): the chat
  opens at the ask through the notification centre's jump (`discuss` on the
  jump request; a target known by its seq alone takes its id from the
  message), and on landing Reply is armed through the Hub's one reply entry
  for a live asker (a stopped one is refused there, #490), nothing for a
  gone one; the ask stays open. That is decided only once THAT room's roster
  has answered in this visit (`rosterOf`, leader note 80: a declared agent
  reads as stopped until then), by the same module and the same wait as the
  agent row's landing (`agent-landing.ts`: `discussFor`, `stepLanding`; note
  85): bound to its owner, the room and its visit (the Hub's selection
  generation, so A → B → A in one flush is a new visit and voids it), applied
  only while the Hub is visible and in focus, dropped if the roster answers
  while it is not, cancelled by a newer jump; never replayed.
  In the compact card a key on a link inside the question is the link's;
  Enter or Space on the question itself toggles it. A Hub shown for the first time by such a
  jump waits for its first project list before it may say the project is
  not there.
- **Now**: the four board counts in the sidebar's chip markup (a tap opens
  the Kanban view); the doing issue whose last change is oldest, labelled
  "last change"; the agents counted by `agentClass`, each ONCE, in
  the plan's § 4 order (leader #109 note 17): a detail `needsPerson` lists is
  "needs you" (it includes `cli_exited`, so an exited CLI is a person's to
  restart), then starting or exited without such a detail ("not running"),
  then a waiting turn, then a running one, then idle; the stopped homes are
  counted only. The line reads working · waiting · idle · not running ·
  needs you · stopped, each part only when it is not zero (`countParts`).
  A row for every agent that is not idle (needs you, not running, waiting,
  working, in that order), each
  with the one dot (`stateDotColor`, `.live-dot`), its label, the issue it
  holds and its status line with its age; no status line when it has none,
  or when its line was not sent during its current work (§ A status line is
  shown only for the agent's current work).
  Every age (status, note, finished) is the shared `.side-age` atom beside its
  words: the words elide, the age never does (#109 S5). An age is elapsed
  time against the page's CURRENT clock, the Board's one 1 s tick
  (`projectTick`, visible-only) passed down, so it keeps moving on a row
  kept muted after a failed poll and freezes only while the page is hidden
  (leader note 64). No second timer: the Hub's own tick lives on the Chat
  page, which the Board page cannot read. A
  row's tap opens the chat showing only that agent: one App request
  (`hubSelectReq` with `agent`), which the Hub applies through its own filter
  writer once the room's roster names the agent, so #482's lock and #101's
  rule hold. The landing's rules are a pure module, `hub/agent-landing.ts`
  (`landingFor`, `stepLanding`; T5, leader note 76), which the Hub feeds from
  one effect, bound to the room's visit like the Discuss landing below. The landing is bound to {server, session, agent} from the tap:
  applied only while the Hub is in that room and, when the roster comes, in
  focus and on screen (else dropped); void once the person leaves the room,
  the Hub loses focus or visibility after holding it, or a newer request
  comes; never replayed on return (#109 S6). Back returns to the Dashboard through App's one-deep return
  slot (`jumpedFrom`); the Hub's own layers peel first as always, so the
  first Back drops the agent filter (#432's rule) and the next returns, and
  the Hub's floor does not open its project list for a chat jumped into
  (`jumped`, Board's floor rule). Finished · 24h is a count
  that unfolds (its summary is a control like the rest: the control height,
  44px on touch).
- **Notes for you**: `notifications.toMe(m)` (bell-eligible AND to the
  person), the ONE predicate the notification centre's To-me view also reads,
  minus asks; the three newest, read through `hub_log` pages newest first
  until three are found or the room ends, at most 10 pages of 100: past
  that the view SAYS it stopped ("Only the last 1000 messages were read"). In
  this project's room To-me lines run at about 44 per 1000 messages
  (measured 2026-11-11), so three are normally in the first page or two.
  Unread = after the room's ONE server mark (`hub_unread`'s `marks`, #334),
  the same on every device; an unreadable mark marks nothing. The view never
  calls `hub_read` (only the Hub's feed moves the mark). While three lines
  are held, a poll never rescans held history (leader #109 note 29): it
  remembers topSeen, reads page 0, and only if page 0's oldest seq is past
  topSeen + 1 (more than a page arrived between polls) pages back across that
  unseen gap down to topSeen, never past it, so a To-me line in a burst
  still shows. Notes holds only its lines (at most three), topSeen and the first fill's 'more', never raw pages: a quiet poll leaves the same three (reviewer R1, leader note 110: the held pages had grown by an empty one per poll, rescanned each poll). The gap bounds that read, not the 10-page stop, which is the
  first fill's only (leader note 30): topSeen never moves past an unread row. A tap opens the chat
  at that message through the notification centre's jump.
- **Lifetimes**: one read is the whole snapshot (`hub_dashboard`, page 0,
  the mark), awaited with `allSettled`, so single()'s lock is held until
  every part has settled and a part that fails early never lets a second
  read start beside one still in flight (#109 S4); a read belongs to a generation bumped when the project
  changes and when the view goes, so a late answer of an earlier project is
  dropped; a project change reads at once, queued behind a read of the same
  project still in flight (A → B → A is read again, not left to the next
  poll); a closed socket (`onCaps(undefined)`) is "not connected", never "no
  dashboard": the switch follows the last login's answer and the data stays,
  muted, until a login answers and the view reads at once; every entry (a project change, or the view shown again)
  reads at once through the same single() loader, queued behind a read still
  in flight, and leaving bumps the generation so nothing read before lands
  after; the view's teardown also disposes its loader, so a queued entry
  read never starts once the view is gone; and a hidden view starts no read
  of any origin: a queued entry read that comes due while the view is hidden
  again asks nothing (the next showing queues its own, leader note 62); nothing is drawn before the first success; a failed read keeps
  the last complete data, muted, with "Not live"; hidden, the view polls
  nothing and reads at once on return.

### Scheduled: every project's pending wakes (board #296)

Owner, 2026-12-14 01:24: "好像有的项目加了 下一次巡检 wake 这种，这个是不是可以可以给我汇总在dashboard 里，这样我知道他们添加了哪些定时任务". Ruling 296-1.

- **One section, after Now and before Notes, in the status block**, listing the pending wakes of EVERY project of
  this server, in the server's order (soonest first, by time then id). The same list on each project's Dashboard; a
  row of another project names that project (its name, or its session when it has none), and shows its names as
  stored (this project's labels are not that project's). None pending anywhere: no section, no heading.
- **One source.** The view's read asks `hub_wake_list {all: true}`, the RPC `tmm wake list --all` asks; its answer is
  `projects::wakes::list_answer`, which names each wake's project and makes an unreadable store an error. The section
  then says so ("The scheduled wakes could not be read.") and keeps the last rows; it is never an empty list. The
  word is taken from the wake read's own answer before any other part of the view's read can end it (a Notes
  failure does not hide it); before any dashboard read succeeded, it stands alone at the view's top. A switch of
  project resets the section with the rest of the view.
- **No push.** The list is read on the view's reads (its 20 s poll, a showing), so a wake set, fired or cancelled
  elsewhere is true within one poll. A push kind sent to every connection on each wake edge would buy those 20 s for a
  new mechanism (ruling 296-1 (2)).
- **A row** is the Notes row's atom: when (`listWhen`), how far away (`in 24m`, the one short duration) or `late`
  (past due by more than the server's own late figure, 60 s, `wakes.ts` LATE_MS, a hand-kept second copy), who set it
  → whom it wakes (each name once, by the one address reader), the project when another, the text's first line,
  elided. Five rows, then the rest under the Finished block's fold atom (`N more`). A press on a row's line toggles
  THAT row; its opened part, below the line, is the whole text, the wake's id (`#N`) and who set it and when, with no
  control in it. A row whose wake is gone at a read closes with it, by its id; nothing else closes a row.
- **A repeating wake's row** (board #297) adds `every 30m` after how far away, the interval as the server writes it
  (`hub_wake_list`'s `every`, from `projects::wakes::span_text`, so the page keeps no second formatter), and its
  opened part adds `Last 14:00: <word>`, the last occurrence's local time and its stored word (`posted` or the skip's
  words, as the room line says them; not translated). Pinned by `wakes.test.ts` and the mount case `board #297: …`
  (mutant: the row's interval line removed fails it).
- **No Cancel on the page** (ruling 296-3): the person cancels a wake IN ITS OWN PROJECT, himself (`tmm` run with no agent
  identity cancels as the human) or by asking the agent that SET it (the server lets only the setter or the human
  cancel a wake):
  `tmm wake cancel <id>` for a wake of this project, `tmm wake cancel <id> --project <session>` for a row that names
  another (the id is the one the opened row shows; `tmm wake list --all` prints each wake's session before its
  setter). Without the project the server answers that no such wake is pending in this project, which reads as if
  the wake were gone. A Cancel here is its own ticket: two rounds measured a final control in
  a page that moves by itself arriving under a pointer that did not move (one row open, then several, then the page
  above the section, a failure word coming and going, an old answer after a switch), and the owner asked for the
  list. With no final control in a row there is nothing for a fold rule to protect.
- **Not here:** a task's end wake (no time, no row until its task ends: it stays with the tasks); editing, filtering or
  a history of fired wakes; the agent card's hover row, which still reads the swallowing `pending` (tmm-cli.md).
- Pinned by `projects::wakes`'s `the_list_answer_names_each_project_and_an_unread_store_is_an_error`, `wakes.test.ts`,
  the Dashboard mount cases (no section with none; the order, another project named with its names as stored, five
  and `2 more`, a row opened in place with its id and no control, a press toggling its own row; a row whose wake is
  gone closed by its id; a failed read said with the last rows kept, with the Notes read failing too, and before any
  dashboard read succeeded; the switch's reset, before the next read and when the new wake read rejects) and
  test:browser's `dash` cases (`dash-wakes.mjs`, the REAL Dashboard on the pure black page's bundle,
  `page/black/?dash=1`, run as a third lane, at 1280 and 390): seven wakes (one late, one of another project, one
  long), frames in both languages, light and dark (`dash-wakes-<layout>-<en|zh>-<dark|light>.png`); the view's OWN
  installed 20 s poll run by the case (it owns that interval's clock), with a wake SET, one FIRED and one CANCELLED
  ELSEWHERE each seen at a poll; a real press opening the long row (its whole text, its id, no control) and a second
  at the same point folding it. The judge requires every sample. The mount harness answers `hubWakeList` with an
  empty list unless a test gives its own (`src/lib/test/mount.ts`).

## The project page (board #111)

The design and its reasons are docs/exec-plans/board-dashboard.md § 6 and § 9;
the rulings are on #111 (leader note 8). This section is how it is built.

### The store and its two operations

`projects/page.rs` owns `<ws>/.tmm/dashboard/`: `page.json` (`current`,
`next`, and the LIVE revisions `{rev, by, at_ms, retired_ms}`), `.lock`, one
folder per integer revision, and `.staging-<id>/` while a publication is
being copied. The server is its only writer: `tmm dashboard publish <dir>`
sends the folder absolute and unopened and the server reads it (#434 P1-D's
rule), so an agent whose sandbox cannot write `.tmm/` still publishes.
`server/page_rpc.rs` holds only the doors (`page_publish`, `page_unpublish`,
`page_load`; websocket-rpc.md).

- **Validate, copy outside the lock, commit inside it, then collect.** The
  whole bundle is validated FIRST, from its entries' own stat, before
  anything is created (regular files and folders only, nothing followed,
  index.html at most 512 KiB, 500 files, 16 folders, 20 MiB). Then it is
  copied into a staging folder, outside the lock (a slow copy blocks no
  reader), re-checking every opened object and counting the bytes; the
  COPY must hold its index.html (validator F2: a source changed after the
  validation is caught here). Under the flock: rename the staging folder to
  the next free number, retire the old current one and write `page.json`
  (tmp, fsync, rename, folder fsync). **The rename of page.json is the
  commit point** (leader, note 18). Any failure before it (validation, copy,
  the tmp write, the tmp fsync, the rename) removes the staging copy or the
  renamed revision and the tmp: no new revision, no `page.json.tmp`, and
  page.json byte-identical (or still absent). The store's empty SKELETON
  (the dashboard folder and its `.lock`) may remain after a failed first
  publication and is not a change: it holds no revision and no pointer,
  head and load answer no page over it, and a failing publisher never
  removes it, because a concurrent publisher may hold or wait on that lock
  (leader note 23). After the commit the publication has happened: nothing
  the pointer names is deleted, and a folder-fsync error is a durability
  `warning` on the answer (the CLI prints its ✓ line, then `warning: …` on
  stderr), never a refusal. Collection runs only after a commit that synced,
  and commits its own shortened page.json BEFORE it removes a folder, so
  nothing page.json lists is ever deleted; a failure of that rewrite is the
  same warning (`a_fault_in_collections_rewrite_is_a_warning_and_deletes_nothing_listed`). `a_fault_at_any_commit_step_leaves_the_old_store_or_a_complete_new_page`
  injects EIO at each step, for publish and unpublish.
- **No reader can block.** `page.json`, its tmp and `.lock` are opened
  `O_NOFOLLOW | O_NONBLOCK` and must fstat as regular files; a FIFO, a
  folder or a link is an error at once for every verb (F3), and an
  unreadable store is `page_error` in the dashboard read.
- **The first creation is idempotent** (F4): `mkdir` answering EEXIST is
  accepted when what is there opens as a folder, so concurrent first
  publications all succeed and the last wins.
- **The wide-root gate is the door's own** (S1): `fs::too_wide`, the
  ONE check `fs_preview_base` and `fs_find_tail` (#144) use (`/` and the canonical home folder are
  never a root). A project whose folder is one of them gets no page: publish
  refuses, and the head and the load are "no page".
- **Load and publish are serialized (AC2).** `page_load` reads the pointer,
  reads index.html from the revision's own handle and mints the cap
  (`download::scope_base`) inside the SAME flock. A revision is therefore
  retired no earlier than any cap minted for it, and collected no earlier
  than that cap expires. `a_publication_racing_a_load_waits_for_its_mint`
  starts a publication from inside the mint and fails when the mint is moved
  outside the lock (measured: the mutation turns it red). The unseamed
  stress test beside it checks the same invariant over 120 loads and 45
  publications, but its windows are too small to catch the mutation alone.
- **A live revision loads by number; its cap never outlives its collection**
  (board #112, leader note 4 (2)). #111 minted caps for the CURRENT revision
  only. A typed field restored after the drawer stopped being drawn belongs to
  the revision it was typed into, so `page_load {rev}` also serves a retired
  revision while it is live. The rule above becomes: a cap never outlives
  the revision's collection. `page::load_revision` reads and mints under the
  same flock and signs the cap with an ABSOLUTE deadline, `(retired_ms +
  DL_STREAM_TTL_SECS) / 1000 - 1` (`download::scope_base_for`; none for the
  current one, which gets the door's lifetime). #112 round 1 (validator F5):
  a lifetime read before a slow file read and added to the mint's own clock
  outlived the collection by that read's delay; a deadline from the
  revision's own retirement cannot. Round 2 (validator F5 again): the signed
  door (`verify_scope`) compares whole seconds and refuses only `exp < now`,
  so a cap is accepted through the END of its `exp` second, and with `exp =
  end_ms / 1000` one still answered 200 135 ms after the collection. The mint
  names the second BEFORE: the last instant accepted, `(exp + 1) * 1000`, is
  never after the collection instant. `verify_scope` stays as it is for the
  other scopes, whose `exp` is a lifetime from now, not a deadline something
  else is collected at (`the_door_accepts_a_cap_through_the_end_of_its_exp_second`).
  A revision that is not live (never published,
  collected, or at its collection instant) answers `gone: true` and mints
  nothing. `a_collection_racing_a_revision_load_waits_for_its_mint` starts
  the collecting publish from inside the mint.
- **Collection uses the door's own lifetime.** At each publish and unpublish,
  a revision retired at least `DL_STREAM_TTL_SECS` ago goes, folder and
  entry, however many publications came between; `page.json` lists only
  live revisions (R7). An unlisted numbered folder or staging folder (a
  crash between the rename and the write) goes once its own mtime is that
  old, so nothing a loaded document could still read is removed.
- **A symlink is no page.** The store, the revision folder and index.html are
  reached from the project root's handle with nothing followed
  (`safe_fs::Dir`); a link at any step reads as no page in both the head and
  the load, and a publish refuses to write through a linked store.
- **Depth is part of the contract.** A revision is `.tmm/dashboard/<N>`, three
  below the root, so a page reaches a project file as
  `../../../<path from the project root>` (leader, Q1). The help, the skill
  and the prompt sentence each show it; `a_revision_sits_three_folders_below_the_project_root`
  fails if the layout changes.
- **The publisher** is `human` or a managed agent of the project, resolved
  and checked as `hub_ask`'s `from` (R8).
- **The head rides the dashboard read.** `hub_dashboard` carries `page`
  (`{rev, by, at}` or null) from an unlocked read of `page.json` (renames are
  atomic); a store that cannot be read is `page_error`, never "no page"
  (§ Could not ask). It only says a newer revision exists; the load reads
  again under the lock.
- **Not a transfer.** The #134 limiter caps the person's downloads and
  uploads; a page's pictures and media are the browser's subresource loads
  through the scope door, as in any Files HTML preview, and are not counted.

### The author's check (board #213)

The owner, 2026-12-07: "包括你的加载或者agent写dashboard的机制". A publish says what the reader will
get before anything is made. `projects/page_check.rs` is the check (pure: index.html's text, and two
questions of its caller); `page::publish` runs it after the bundle's validation, and `page::check` runs
the same validation and check alone for `tmm dashboard publish --check <dir>` (the `page_publish` door
with `check: true`; nothing is made: `the_authors_check_refuses_a_picture_that_cannot_show_and_carries_warnings`
compares the store before and after).

- **No finding stops a publish** (ruling 213-3, from validator-2's measurements on the first cut, which
  refused three valid pages): a scanner that is not the browser's parser is sometimes wrong, a wrong
  refusal stops an author with a valid page, and the reader already sees a lost picture as a marked place
  (§ The section). `tmm dashboard publish` publishes and prints every finding on stderr after its ✓ line;
  `--check` prints them, then one verdict, publishes nothing, and exits 1 on ANY finding.
- **A picture a reader would not get is a finding, by name, with its fix** (`lost: true`): a name with no
  file behind it (in the bundle, or a project file through `../../../`, resolved against the project root
  with nothing followed), a type the scope door does not serve (`scope_content_type`, the door's ONE list),
  a type that does not fit its PLACE (ruling 213-2 (2): an `<img>`, `srcset`, `poster` or image input needs
  an `image/*` type by the door's own content type; a CSS `url()` may also be a font or a stylesheet), a
  picture from the web (`http:`, `https:`, `//`: the page's policy loads its own files only), an absolute
  path, a path out of the bundle that is not under the project, and a name the door refuses.
- **The door's segment rule is the check's** (ruling 213-2 (1)): as the browser sends a reference, dot
  segments (percent-encoded ones too) are resolved first, and every other segment is decoded ONCE and must
  pass `server::scope_segment_ok` (the rule `parse_scope` applies: not empty, not `.`/`..`, no `/`, `\`
  or NUL) BEFORE any filesystem call; `%2F`, `%5C`, `%00` and an empty segment are named findings
  (`a_segment_the_door_refuses_is_refused_by_the_check_before_any_filesystem_call`).
- **What the scanner reads** (a line scanner, not a parser), the picture places only (ruling 213-5):
  `<img>` `src` and `srcset`, `<source>` `srcset`, an `<input>`'s `src`, a `<video>`'s `poster`, and CSS
  `url()` in a `<style>` or a `style` attribute. Each attribute value's character references are decoded
  first; a `srcset` is split by the HTML URL-token rule (a URL runs to whitespace, so a `data:` URL keeps
  its commas; a trailing comma ends a candidate); HTML comments are blanked before anything is read, the
  colour-scheme `<meta>` included (ruling 213-4 (b)); `data:` is never a file. A reference's type is judged
  from the validated, decoded last segment the check opened, never the raw URL text: `logo%2Epng` is
  `logo.png` (ruling 213-4 (a), `a_percent_encoded_name_is_typed_as_the_reader_serves_it`). **Named
  limits, not built:** pictures named only inside a linked stylesheet, and `<video>`/`<audio>` sources,
  are not checked, and a CSS background that fails has no marked place (rulings 213-3 (5), 213-5); the
  character references decoded are the numeric ones and six names (`&amp;` `&lt;` `&gt;` `&quot;`
  `&apos;` `&nbsp;`), so a file name written with another named one (`&period;`) gives a false finding,
  one advisory line (ruling 213-4 (c): no dependency, no growing table); and an `<input>`'s `src` is read
  as a picture whatever its `type`, a `<source>`'s `srcset` whether or not it sits in a `<picture>`, so such
  an attribute the browser ignores gives a false finding when the file it names is missing or not an image
  (ruling 213-6). What a script would build is not
  seen (no script runs in the frame).
- **A colour scheme or a literal root colour is a style finding** (`lost: false`, ruling 213-1 (2)):
  `color-scheme` in the page's CSS or a `<meta name="color-scheme">`, which the base sheet overrides
  (§ The app's look), and a literal `color`/`background` on `html`, `body` or `:root` (a rule or their
  `style` attribute), which stays the same in the other theme; tokens, `inherit`, `transparent` and
  `none` pass.
- **Every finding says its fix.** The skill's project page section has the token template, the two things
  not to set, and the linked-stylesheet limit.

### The status block folds to one line (board #150)

The owner, 2026-11-17 03:13 and 03:14: "这部分内容可以不做在这个 board 里了，这个放在我们
chat 界面上更合适…" then "或者这个放在 board 里也行，就是我不用的时候能折叠或者缩小，不完全占据本身
项目自己做的 dashboard". Decision (leader, #150 note 1): the smaller form; the
sections stay here.

- **One block, one line.** Needs you, Now and Notes for you are ONE
  `<details class="dash-block">`; its summary, the disclosure atom of
  'Finished · 24 h', is the same line folded or not: `Status · <n> asks ·
  <the agents' count line> · <m> unread`, each part only when non-zero.
  The line never wraps; the agents' part elides, the ask count never does
  (measured at 320 and 390 in the #150 rig). The project page is outside
  the block, so folding never touches its frame.
- **Memory per host**: `tmux_dash_folded` (the Board tab) and
  `tmux_drawer_dash_folded` (the drawer), one pair in dashboard.ts, unfolded
  by default.
- **A new ask while folded** changes the line's count, which wears the
  sidebar ask chip's unread ink (`b-count side-unread`); it does not unfold:
  the ask also rings the bell and is a bubble in the chat.
- **Reads**: the snapshot (`hub_dashboard`, the notes page(s), the unread
  mark) stays ONE read, because the line needs its counts and its unread
  notes; the per-ask rows (`hub_ask_list`) are read only while unfolded, and
  a push while folded marks them stale for the next unfold (#109 S8's shape).
- **Doors**: the asker line of an ask card (and the not-loaded ask line)
  opens its bubble in the chat (the centre's one jump); the oldest doing
  issue and a finished issue open that issue in this host's Board, whose
  Back returns to the Dashboard; the counts line opens the Kanban view; an
  agent row, a note and All in chat as before. The agents' count summary is
  a summary of the rows under it, plain text (leader, Q2).
- **An issue door's answer belongs to its owner** (validator-2 S1/R2, leader
  note 19): `openIssue`, the Board's ONE issue-opening function, mints its
  read for an owner (the board's eligibility and project) with
  `core/owned-token.ts`, #144's token core shared with `PathFind`; a newer
  open, the owner becoming another (an edge: away and back stays dead) and
  the unmount retire it, a change TO its owner never does, so a landing that
  arrives with its new project opens. Every other change of the Board's main
  pane by the same owner (New issue by either path, Back or Escape to the list
  or Dashboard, Cancel, a view switch) retires it too, through `toList` /
  `toCreate` and `setBoardView` (leader note 30): a late answer or error never
  replaces a newer pane. Door table in Dashboard.fold.mount. A save's or a
  delete's own return to the list is a completion, not a door (#150 ruling
  35): the pending open is the person's last ask and lands, with one
  exception (#152): a delete retires a pending open of the very issue it
  deleted (same project), so an old read cannot reopen it. Table in
  Board.completion.mount.

### In the Hub drawer (board #147)

The owner, 2026-11-17 02:10: "还有 dashboard 在右侧 board 的侧边栏应该也能支持显示，现在好像还看不到".
The drawer's board partition is the SAME `Board` with `embedded`, so it mounts
the same `Dashboard`, `AskCard`, reads and `ProjectPage`; nothing is copied.

- **The switch** is in the drawer's head, directly left of + (#153; the
  owner, 2026-11-17 08:57: "这个切换按钮给我移到上边 一行吧，就在加号按钮左边就行";
  it was a row at the top of the body). ONE switch: Board defines it as the
  `viewSwitch` snippet, renders it in the tab's page head, and embedded hands
  it to the host through `onHeadControl` (the `onCloseGuard` pattern); the
  Hub keeps the handed snippet and the stateless Drawer renders it. Handed
  only while this board is shown (`visible`), the Dashboard offered and no
  issue or create form open; withdrawn otherwise and on unmount, so the head
  never carries a switch for a board that is not there. While an issue or
  the form is open the head is as before: the label, +, maximize, close. The
  label (`.d-fill`, in the spacer's place) is the one flexible item: whole
  where it fits, elided where a few letters fit, and gone (the partition
  icon stays) below 4em (`@container`); the switch and the three buttons
  keep their size. Measured in Chromium 1280: drawer 320 en, label gone
  (172 px switch); 320 zh, whole (63 px); 400 and 900, whole. On a coarse
  pointer the controls are 44 px and the English row needs 330 px (172 +
  3 × 44 + 4 gaps of 4 + 2 × 5 padding), so there the drawer's minimum is
  332 (`drawer-fit.ts` `drawerMin`, its handle's clamp and the restore;
  validator, leader note 12): every control whole, none shrunk or removed.
- **Its own memory**: `tmux_drawer_board_view` beside the tab's
  `tmux_board_view`, through the one `boardViewOf`/`rememberBoardView` pair
  (a key argument), Dashboard by default.
- **Width**: the Dashboard's one narrow rule is `@container board (max-width:
  760px)`, the Board's own container, not the viewport. This changes the
  Board TAB too, on purpose (leader note 3): a 1000 px window with the
  project list open gets the narrow note rows, by the width the view has.
- **Kept, lazily** (leader Q2): the board partition is mounted the first time
  it is shown in an open drawer and then kept, hidden, never moved, until
  the drawer stops being drawn; a drawer opened on the terminal or Files
  alone mounts no board. A partition change keeps the page, its typed
  fields and its media.
- **Closing** goes through the board's ONE guard (`onCloseGuard`: `ask` and a
  live `dirty`): an edited page field or an unsaved issue edit asks the
  board's Keep/Discard; clean closes at once. A room switch while it holds an
  edit leaves the drawer open on the old project (the Board does not follow
  until saved or discarded) and the drawer's head names the project the
  board shows. When the drawer stops being drawn without a close (a window
  narrowed past its fit, #132; a fold), a resize cannot ask: its typed page
  fields are KEPT and written back at the next entry (#112, § Page actions:
  "What the person typed survives the host not being drawn"), and an unsaved
  issue edit is kept by #148; its playing media still end.
- **Links**: a page link opens the file in the drawer's Files partition, as a
  chat path does on desktop; where the app owns Back, Files peels its
  layers and the next Back returns to the board partition, the SAME kept
  Dashboard. On the Board tab the same link opens the Files tab.
- **Rows**: every door that lands in the chat lands in the item's OWN
  project (validator F1, leader note 18): an agent row first selects the
  row's project when the drawer holds another project's board, then lands
  the chat's filter on that agent; a note, an ask's asker line and Discuss go
  through the centre's one jump, which opens the message's own room; All in
  chat selects the board's project when it differs from the room.
- **Two instances**: the Board tab's and the drawer's are separate: each has
  its own reads (only while it is on screen), its own AskBook (an answer is
  the same RPC; the other follows by the room push it listens to and its
  next read), its own frame and page load (two documents of one revision:
  media playing in one does not play in the other). At most two read loops,
  never both reading unless both are on screen.
- The `compact` prop the Board hands the Dashboard drives one thing, the
  discard ConfirmDialog's phone-sheet form, a viewport overlay: it stays the
  Board's viewport flag in both hosts (AskCard is always passed `compact`
  by the Dashboard and lays out by its own width).

### The section (client)

`hub/ProjectPage.svelte` draws it and `hub/project-page.ts` holds its logic
(pure, tested); `Dashboard.svelte`, `Board.svelte` and `App.svelte` take
wiring only.

- **The frame is the Files preview's** (#433): `preparePreview` with ONE
  extra argument, the base sheet, placed after the policy, base and review
  style and before the author's head; same srcdoc, `sandbox="allow-same-origin"`,
  no scripts, same door. Links are the pipeline's one mechanism
  (file-handling.md § An HTML preview's links), opening files through the
  App's Files jump with `jumpedFrom = 'board'`: in the phone layout Back
  returns to the Dashboard (two steps from a file preview: the preview, then
  the folder, as for a path opened from chat); a desktop browser's Back is
  the browser's. In the apps the UI is another origin than the gateway, and
  the frame inherits the app's `base-uri 'self'`, which drops the base: the
  page is prepared by `preparePreviewHere`, which makes its pictures' and
  stylesheets' references absolute door URLs (board #249; file-handling.md
  § Across origins). The page is prepared FIRST and its header and frame then
  change in one step (ruling 249-3); the theme tokens are written into the
  frame's document whenever it is replaced as well as at a live switch
  (`themeFrame`, ruling 249-5), since a revision prepared across a theme
  switch carries the sheet read before the preparation's await. Nothing read
  before that await is used after it unread: the page-actions capability
  (`actionsOn`, which a reconnect or a door may change) is compared after it,
  and the page prepared again while it differs (note 30 on #249).
- **Refresh** (board #252; the owner, 2026-12-10 13:39). The header carries ONE refresh control,
  `ui/CommandButton` `variant="icon"` `icon="refresh"` (its pending state, the turning glyph, while a load runs;
  disabled then, so no second load starts), labelled with the existing "Refresh" / 「刷新」. It and the
  newer-page line's button call the one `refresh()`: a pending action and an open proposal go; with a field
  edited it asks the discard question first (Keep editing leaves everything). A load has three intents
  (`load(intent)`, the reviewer's P1 on dfebb159): an ADOPTION keeps the page when it is busy (a field edited
  or media playing) and the newer revision stays offered; a PRESS on an untouched page keeps it only when a field
  was edited while it answered (ruling 252-2), never for playing media, which the person chose to leave; a
  CONFIRMED discard keeps nothing. The load reads the newest revision and rebuilds the frame, so the document and every file it
  references are fetched again: the door sends no `Cache-Control`, so a browser keeps a file under the SAME URL
  (measured, #252 design note: Chrome 148 asked nothing and showed the old picture), and the refresh works
  only because `page_load` mints the CURRENT revision's cap from the clock (exp = now + the door's lifetime),
  so its URLs are new. Pinned by `server::page_rpc::tests::two_loads_of_the_current_revision_a_second_apart_answer_different_scope_urls`.
  BOUND: a refresh at least one second after the previous load fetches everything again; one within the same
  second may show what the previous load fetched, so what is shown is at most that old. Each refresh downloads
  the page's files again in full (new URLs never revalidate), the price of leaving the door as it is. Rows:
  `ProjectPage.refresh.mount.test.ts`; browser: `desktop-1280/refresh-fresh`.
- **The app's look** (AC4): `pageSheet` writes the CURRENT computed values of
  `PAGE_TOKENS` (colours, the three font roles, the type steps, two radii)
  and an element sheet that uses only them. A live theme switch rewrites that
  one `<style data-tmm-base>` inside the kept document (a MutationObserver on
  `<html data-theme>`); the srcdoc never changes. The frame ELEMENT's
  `color-scheme` follows the same switch: when it differs from its document's,
  Chromium paints an opaque canvas behind the page (measured). **The app's
  scheme wins over the author's** (board #213, ruling 213-1): the base sheet
  declares it `!important`, and an author's `<meta name="color-scheme">` is
  removed from a project page (a Files preview keeps it), so nothing the page
  says moves the canvas. The incident: the leader's revision 52 set `:root {
  color-scheme: light dark }` after the base sheet, the document followed the
  SYSTEM while its text followed the APP's tokens, and the reader got a white
  canvas under the dark theme's light text (app dark × system light) and a
  near-black one under the light theme's dark text (app light × system dark),
  measured in Chromium 1223 and WebKit 2287 on a copy of revision 52. An
  author's own `!important` colour scheme, or literal colours on `html`/`body`,
  can still disagree with the theme; `tmm dashboard publish` warns on those
  (§ The author's check). Pinned by test:browser's four app × system cases (the
  page's and the frame's scheme are the app's; red before: "light dark"). The bundled
  webfonts do not reach the frame (its policy admits fonts from the door and
  `data:` only), so each role falls back along the app's own stack, CJK
  included (leader, Q3); embedding the faces as `data:` fonts is the
  follow-up if the owner wants them.
- **One scroll** (AC5): the frame's height is its document's block, measured
  by a ResizeObserver on the document and the frame from the moment the new
  document is PARSED, and again at each picture's load or error and at the
  frame's load; a document being replaced reads 0 and keeps the last height,
  so the Dashboard's scroll is never clamped. The kept Dashboard wrapper
  (`.dash-keep`) is the page's ONE scroller. Board #213 (the owner,
  2026-12-07: "logo图案在dashboard显示不出来"): the measure was installed at the
  frame's load event, which waits for EVERY picture, so a first load sat at the
  browser's 150 px and an adopted revision at the previous one's height until
  the slowest picture arrived; measured on a rig with revision 52's shape (the
  new picture last, its response held 15 s): the adopted frame stayed 1217 px
  for a 2372 px document, the picture outside it, until it arrived. Now the
  frame watches each new srcdoc document each animation frame until it is no
  longer loading (`watchHeight`), and `wire` at load does the rest (links,
  fields, scroll). A picture on its way or one that failed keeps a visible
  place: the parent marks it `tmm-pic-loading` / `tmm-pic-failed`
  (`markPictures`, `markPicture`, the page runs no script) and the base sheet
  draws a surface box (a failed one dashed, with its alt text); the mark goes
  when the picture arrives. Not measured: the proxy path the owner's client
  uses (CloudFront → Caddy → the tunnel), a real phone WebView, and whether the
  picture ever arrived for him; a request that never ends now shows as a
  marked place, it is not cured. Pinned by test:browser's project page cases
  (a held last picture on a first load and on an adopted revision, desktop and
  phone: red on the old wiring, 150 px and 334/463 px frames).
- **Kept, never moved** (AC6, § 9): Board mounts the Dashboard whenever the
  server offers it and hides it (the `hidden` attribute on its wrapper) under
  the Kanban view, an issue or the create form; App hides the Board page on
  another tab. The #109 sections follow their HIDDEN rules then (leader Q5).
  Media keeps playing while hidden (Q4).
- **One adoption rule** (`decide`, AC6 as amended by Q2): no document loads
  the newest; a newer revision, or a document past its cap's expiry, is
  loaded only when no field is edited and no media plays (scroll kept);
  otherwise the header names the LOADED revision's publisher and offers
  Refresh ("A newer page by X is waiting." / "out of date"). Refresh on an
  edited page asks the app's discard confirm.
- **Every decision reads the live document** (leader note 31, validator
  F1/F2). `editedNow()` and `busyNow()` in ProjectPage are THE answers: the
  Board's doors (a project pick, the silent follow, a server switch's leave
  guard, the discard note) call `editedNow` through `onGuard`; Refresh calls
  it; an adoption calls `busyNow` again when its awaited load ANSWERS, and if
  the page became busy meanwhile the answer is dropped and the newer revision
  stays offered (a confirmed Refresh is the one load that applies anyway).
  The flag read on the page clock is for the header and to re-run a reactive
  gate only. WebKit delivers no in-frame event to the app, so nothing here
  listens inside the frame.
- **"Edited" is against the page as it loaded** (F3): the parent snapshots
  every control's value / checked / selected state at the frame's load and
  compares against it, because an untouched first option, range or colour has
  a value and no default attribute in Chromium and WebKit (measured: 6 of 12
  native cases were false edits before; 0 of 24 now, both engines).
- **Pending work belongs to its frame** (S1): a project or server change and
  the unmount stop the frame's link watcher; a link seen and waiting for its
  own back is dropped with its frame (and its own-back mark ends), and a link
  is routed only by the generation and with the opener and folder captured
  when its frame loaded. The Files preview's watcher drops a pending link the
  same way when its frame leaves the document (a file or server change).
- **The cap's expiry** is the segment right after the door's own prefix on
  that connection (`capExpiry(url, prefix)`), never the first `/dl/s/<digits>/`
  in the URL: a proxy prefix may hold one (F4).
- **Owners** (AC7): a load belongs to (api, session); a project switch or a
  new api drops a late answer; `page_error` keeps the last head; no head
  means no section.

### Page actions: a button or form PROPOSES a message (board #112)

The owner approved it on 2026-11-17 08:54; the plan is board-dashboard.md § 6,
with the leader's seven conditions (#112 note 4). The page stays script-less:
an action is declared in markup and read by the PARENT, and the person always
sees and confirms the exact text and everyone it reaches before anything is
sent. Nothing is sent by a page on its own, on load, by an adoption, or twice.

- **Declared, heard through the one link mechanism.** `data-tmm-send="@name
  text"` on a `<button>`, a submit `<input>` or an `<a>`. `preparePreview(…,
  { acts: true })` (the project page only, and only on a server that announces
  `page_actions`) turns each into an `<a role=button
  class=tmm-act data-tmm-act=k>` whose link-table entry is `tmm-act:k` and
  keeps the text in the parent (`links.acts[k]`). A button keeps its
  children, id, class and style, and the base sheet gives `a.tmm-act` the look
  a button has, and its `aria-*` (its accessible name and state, round 3
  R2). An author's own `data-tmm-act` is removed; an UNAVAILABLE element
  (`controlUnavailable`: `hidden` or `inert` on it or an ancestor, round 3
  R2, or a disabled control
  (its own `disabled`, or a `<fieldset disabled>` ancestor unless it is in that
  fieldset's first legend: what a form submission honours, `controlDisabled`,
  round 1 F7)), and every element in the Files preview, stays inert (`tmm-act:`
  routes as dead there); an unavailable field gives no line. WebKit runs no listener in a script-less frame (#111 W1), so a
  click is the frame's hash, as for any link.
- **The envelope is frozen at the gesture** (`page-actions.ts`). The text is
  the declared one, then each named field of the element's `<form>` as a
  `name: value` line, in document order and as the person left it (an
  unchecked box or radio, a disabled field and an unnamed one give nothing).
  The project, the server's api and the revision are captured with it; an
  edit after the gesture, a newer revision or a project switch cannot change
  what is sent.
- **Every recipient is what the post reaches** (condition 1). The declared
  recipient must be a managed agent of this project (by name or label), a
  team of it (its managed members, as the composer's team target reaches
  them) or `all`. The FINAL text is read by the one mention parser
  (`mentionSpans`): every address in it, a field's included, must be one the
  composer could address (`@human` names the person and reaches no pane).
  The dialog lists everyone `mentionedAgents` finds, and the post CARRIES that
  set (`hub_post {expect_to}`, round 1 F4): the server delivers only if its
  own resolution now (`@all` as every managed agent) is the same set, and
  otherwise stores and types nothing and answers `{recipients_changed}`; the
  dialog then shows the new set, "nothing was sent", to confirm again. **The
  confirmed list is the route** (round 2, validator's HOLD at 7124e1f0, F4:
  the comparison came first and the delivery resolved `@all` again later, so
  an agent spawned between the two received the line, measured against the
  real handler): a post with `expect_to` is stored with those recipients and
  delivered to exactly those names through the one routed delivery path
  (`post_and_deliver_routed` -> `deliver_routed_with`), never by a second
  reading of the text, so an agent that appears after the confirmation is no
  recipient by construction, and a listed one that went away is reported not
  reached with why. Nothing depends on the comparison's timing any more. What
  this does NOT mean: a team agent that joins later still sees the line in the
  room's record, as background in its team context, as it sees every line;
  that is reading the room, not a delivery. A post without `expect_to` routes
  as it always has.
- **Refused before any dialog**, as one line under the section's header: no
  recipient first, a recipient outside this project, a text beginning with
  `/` (a CLI would run it), nothing to say, more than 4000 characters
  (`PAGE_ACTION_MAX`; the composer has no limit of its own), or an address the
  composer could not reach, or a direction-control character anywhere in the
  final text (U+202A to U+202E, U+2066 to U+2069; round 3, reviewer R3: it
  makes the verbatim block READ differently from the bytes sent; refused with
  its own line, never stripped).
- **The confirm is the app's one** (`ui/ConfirmDialog`, outside the frame):
  "To @a, @b" on its own line and the text verbatim in a scrollable block
  (`detail`, the dialog's new verbatim slot: never markdown). Never
  remembered or skipped. One at a time: an activation while it stands is
  dropped. While it stands the page is "in progress", so no adoption
  replaces the document under it.
- **An owned operation** (condition 4, `core/owned-token.ts`), owned FROM THE
  GESTURE (round 1 F1/S1): the token is minted when the link watcher first
  sees the activation (`watchPreviewLinks`' `seen`, before its history step),
  with the envelope frozen there, for the page's owner (the api, the project,
  the host shown, and the server's `page_actions` capability, read live:
  round 2 F8); every later step (the history settle, the roster read, the
  route, the dialog, Send) carries that token and none mints another. It is
  retired by a newer gesture, by that owner becoming another (an edge: the
  host hidden and shown again stays retired), by Refresh and its Discard (the
  person's newer intent), and by the section's end. Its doors: the roster read before the dialog, the Send.
  **Eligibility is a door** (round 2 F8: a page loaded while the server had
  `page_actions`, then a reconnect to one without it, kept a live action whose
  Send posted with no set check): the capability is read live at the gesture
  and again at Send; without it the action is retired, nothing is posted and
  the line says "This server cannot confirm who an action reaches; nothing was
  sent." The door table (`ProjectPage.actions.mount.test.ts`) drives {hidden,
  hidden and back, another project, another project and back, the capability
  withdrawn, the section unmounted, Refresh and Discard} x {settle, roster,
  send} x {late answer, late error}; the server changing and the same-update
  orders are the owned-token helper's rows, bound to this section by
  `ProjectPage.actions.source.test.ts`. A
  Send in flight when its owner goes HAS been sent: its answer is dropped,
  nothing is sent twice (Send is disabled while in flight) and nothing is
  sent after the owner went. A failed Send keeps the dialog with its error.
- **A Send acknowledges exactly what it sent** (round 3, reviewer R1; the
  leader amended its own design sentence, "Send moves the snapshot to the
  current values", which marked the WHOLE page clean and deleted its kept
  record although only the activated form's lines were sent: a field in
  another form, or one typed after the gesture, was then lost at the next
  adoption with no question). At the gesture, with the envelope, the state of
  each of the form's available named controls is captured (`formFields`:
  checked or not, buttons excluded; `formLines` keeps only the checked boxes
  and radios of that list; board #162, reviewer R5: acknowledging only the
  controls with a line left the radio a person moved away from at its
  load-time "checked", so the page stayed edited after the Send, asked on
  leaving and held the agent's next revision); at a successful Send the
  snapshot advances ONLY at those controls, to those states, and only while they are this
  document's (a revision adopted meanwhile has none of them); every other
  control and the kept record stay as they were, and "edited" is measured
  again. A page whose only edits were sent is clean, so the agent's next
  revision is adopted by the one rule above; an unsent edit stays an edit the
  guard asks about. The line says what `hub_post` answered (round 1 F6), in
  the names the dialog used (`shown`, round 3 R4): "Sent to @a." for those
  reached and "@b was not reached (stopped)." for each `offline` row; never
  "Sent" for an agent the post did not reach.
- **`tmm:issue/N`** opens issue N in this host's Board through the
  Dashboard's issue door (`openIssue`, #150).
- **What the person typed survives the host not being drawn** (leader note 1,
  condition 3). `page-fields.ts` keeps ONE record per host (the tab, the
  drawer), server and project: the revision and each control's WHOLE state in
  `fieldSnapshot`'s one representation (every selected option of a multiple
  select, every box and radio; round 1 F3) with its name, written on the page
  clock and SYNCHRONOUSLY in the teardown before the document is cleared
  (round 1 F2): read from the control elements this section wired, which
  still hold what was typed when the frame is already gone. A project or server
  left drops it (the discard confirm stood in front of that); the end of the
  section (the drawer narrowed away, a fold) keeps it. The next entry loads
  THAT revision (`page_load {rev}`, § The store) and writes each control's state
  back, in order, onto the control with the same name (`writeSnapshot`); if it
  is gone, the newest loads and the page says once that what was typed could
  not be kept. Values are never written into another revision.
- **Keyboard** (condition 5), measured in Chromium 148 and WebKit 26.4
  (Playwright 1.60, the #112 rig): the rewritten element is a link with
  `role=button`, so a screen reader names it a button; Tab reaches it from
  the field before it; Enter opens the confirm; Space does NOT (a link has no
  Space activation and the frame can run no script to add one). Safari's own
  setting may keep Tab off links unless "Press Tab to highlight each item" is
  on: inferred, not measured on a Mac.

### AC8: which backends can publish from their sandbox

Per backend (leader ruling, #111 note 29), with `node scripts/live-docker.mjs
page` as the measurement (each agent told to make `page-<backend>/index.html`
in its working directory with its own shell tool and run `tmm dashboard
publish`; the store must name the agent):

| backend | result | how we know |
|---|---|---|
| codex | can publish | MEASURED: the live check; the revision named `pgcodex` |
| claude | can publish | MEASURED: the live check; `pgclaude` |
| pi | can publish | MEASURED: the live check; pane `/work/live`, `✓ published revision 3 of live's page` |
| dsh | can publish | MEASURED by validator (#111 note 10): a managed dsh 0.2.0-rc.2 bash tool published and unpublished, against a scripted model |
| omp | can publish | NOT TESTED: its provider host was unreachable from the rig (`getaddrinfo ENOTFOUND`), so it never ran a tool. INFERRED from the design |
| kiro | can publish | NOT TESTED: not in the live image. INFERRED from the design |
| kimi | can publish | NOT TESTED: not in the live image. INFERRED from the design |

The inference: the SERVER is the only writer of the store and reads the
bundle itself, so a publish needs from the agent exactly what `tmm send` and
`tmm board` need, to run `tmm` and reach the gateway, which every managed
backend does as the bridge's third primitive. Cited from the launch recipes
too: every managed backend runs its tools unconfined (codex
`--dangerously-bypass-approvals-and-sandbox`, claude
`--dangerously-skip-permissions`, kiro `--trust-all-tools`, omp
`--auto-approve`, kimi `--auto`, dsh `DSH_PERMISSION_MODE=danger-full-access`).
A folder the SERVER cannot see (a CLI's private temp) is refused with the
path named and nothing written: `tmm: /nope: No such file or directory (os
error 2); nothing was published` (the rig's gateway).

### The probe page (AC9 b): the native check

`scripts/fixtures/project-page-probe/` is #110's hostile and render probes
as ONE page a person can read: every attempt in it to run (inline and
external script, SVG onload and script, event handlers, a nested frame) or
to load from another site (a picture, a CSS background, a web font, an
`@import`) would visibly mark it, and a clean probe reads "nothing ran,
nothing left". Publish it with `tmm dashboard publish
scripts/fixtures/project-page-probe` from a project on the owner's server
and open the Dashboard on the phone and the Mac. Rig result (Chromium and
WebKit): every row "did not run", every request to another origin blocked by
the policy (Chromium reports `csp`), the in-bundle picture and sound through
the door. The native result is the owner's look, recorded on #111.

## Not here

The bell and the bubble (#107, hub-feed.md). Page actions are built (#112, §
Page actions above).
