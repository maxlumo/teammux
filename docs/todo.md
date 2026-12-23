# TODO: Gaps Against the Tenets

> Draft · 2026-09-09. This document is the ONE entry point for open problems
> and remaining work, not decisions. Decisions belong in `tenet.md`; rules
> belong in `guidance/`. (`docs/unresolved.md` was folded in here on
> 2026-09-09, board #104 — its resolved entries live on in the design docs'
> dated rules and in git history.)
> Priorities: **P0** implementation violates an established tenet;
> **P1** correctness/security; **P2** quality debt; **P3** recorded limitations.

---

## A. Implementing the Tenets (P0)

- [x] **Delete the desktop Team / agora bus completely** (owner, 2026-09-09;
  board #100/#107 completed 2026-09-09). Prerequisite moves went to
  `projects/backends/shared.rs` and `projects/skills.rs`. Hub messages moved
  into state.db `hub_msgs` through `projects/rooms.rs`, including a one-time
  proj:* history import. The agora crate, `src-tauri/src/team/`,
  `team_bridge.rs`, `server/team_rpc.rs`, `src/lib/team/`, `team/` and
  `TEAM_*` configuration were removed. Documents such as `team.md` were
  archived in `exec-plans/`.
- [x] **Consolidate backend knowledge** (board #101, #127–#131, completed
  2026-09-09): `enum Backend` in `src-tauri/src/backends/mod.rs`, one file per
  backend holding detection row, resume syntax, rendering, hooks, payload
  reading, effort values, models and status-line sniff; `materialize`/
  `refresh_hooks`/`normalize`/`resume_command` dispatch through the enum; the
  client reads the backend list and resource names from `backends_list`
  (#130). Two source tests reject backend literals outside `backends/` and
  hand-written backend arrays on the client (exemptions: tests, the fenced
  seed region, `// backend-quirk(measured):` markers). Rules and reasons:
  agents-overview.md § "Backend knowledge lives in one file per backend".
- [x] **Shorten `tmm-cli.md`** (owner: "太长了不对"; board #102, completed
  2026-09-09): 2337 to about 340 lines. The command reference fits one screen.
  Redundant narrative was removed; condensed rules already live in their
  design documents. Unique material moved: board #30/#31 rules to `board.md`;
  configuration drift, grok, claude-Bedrock and backend parity to
  `agents-overview.md`; board #9's read contract, drawer switcher and project
  header to `hub-feed.md`; user vocabulary to `design-language.md`.
  Every existing command passed the tenet 6 audit; see `tmm-cli.md`,
  "What this is".
- [x] **English documentation** (verified 2026-09-27, board #244): `tenet.md`
  is the English edition, every `guidance/*.md` is English and this document
  is English. The #103 decision stands: maintain English without new `.zh.md`
  copies, retaining owner quotes in Chinese.
- [x] **Entry-point map** (verified 2026-09-27, board #244): CLAUDE.md's
  ownership boundaries and documentation map point to `tenet.md` and
  `guidance/`; the app-wide `<config>/AGENTS.md` (projects/global_prompt.rs)
  sends TeamMux work to the Zen section of `tenet.md`, describing process
  only (tenet 11).
- [x] **Consolidate `docs/unresolved.md` and this document** (board #104,
  2026-09-09): unresolved.md's surviving details are folded into the matching
  items here and the file is gone; resolved and deleted-feature entries were
  dropped (their record is the design docs' dated rules and git history).
- [x] **Review process** (board #105, 2026-09-10): defined in
  `guidance/process.md` §5 — one reviewer per guidance lens (architecture,
  agent bridge, code quality, UI/interaction, security, process), each
  reading commits against that lens's checklist and posting findings as
  board notes; the verdict goes on the issue.

## B. Correctness (P1)

- [x] Registry definition edits reach every already-spawned agent on restart
  (board #113, 2026-09-09): provenance lives in `launch.json` (`agent_def` /
  `team`+`member` — the recipe is the declaration, no slots column), and
  `refresh_agent` resolves the CURRENT def through it, so uniquified windows
  and team members re-materialize too; a deleted def degrades soft.
- [x] `is_managed_in` no longer re-arms merely because kiro recreates the
  `KIRO_HOME` subtree after `agent_remove`. It now requires `launch.json`
  or a pre-recipe `agents/<name>.json` (board #112, 2026-09-09).
- [ ] Extract Terminal's embedded gesture decisions and controller
  (#138 plan, 2026-09-09). #139 characterized the real terminal; #140-#142
  extracted selection decisions, geometry and motion with unit coverage.
  #148 moves the controller behind the approved 18 Root + 6 environment
  operations, with clock-driven transition tests and jsdom event fixtures;
  Terminal.svelte is now 2269 lines (2664 at the plan baseline).
  Selection/render/keyboard/visibility ownership and listener installation
  remain in Root. Still open: the owner Android pass against the candidate
  APK. Chromium is not IME or finger-behavior proof; do not check this item
  merely because the off-device tests pass.
- [x] #108: a bounded stateful filter covers fragmented/coalesced `onData`
  replies. The source of the original `?62;22;52c` report still requires
  measurement: installed xterm.js 6.0.0 emits DA1 as ONE complete callback
  even for fragmented queries, so the old "naturally split replies"
  attribution was an unverified hypothesis — if the text recurs, capture the
  `onData` payloads and pane output first; never strip bare printable
  `?62;22;52c` on assumption (see terminal-rendering.md § xterm DA filtering).
- [x] #109: full snapshots restore history. The false-tail event, lost news
  flag and repeated redraw caused by synchronous `clear()` are fixed by
  in-frame `CSI 3J`.
- [x] Telemetry keyed by window INDEX (board #120, 2026-09-09): every store
  (turn edges, deliveries, activity, vitals, recovery) now keys on the window
  NAME, resolved once at ingest (`resolve_pane_id` returns `#{window_name}`);
  state.db v20 migrates readable; the rename-between-hook-and-consume post
  loss went with the index → name round-trip. Identical-body receipts and
  delivery backpressure followed (board #122, 2026-09-09: duplicates are
  distinct promises settled count-wise per echo, v21; one mutex per pane
  target inside `send_command` serializes bursts). The spawn cap counts managed
  agents only since board #126 (2026-09-09) — the cluster is closed.
- [ ] Backend parity, blocked on measurement rather than effort: claude's
  `/` palette is not transcribed (mechanical once captured — transcribe the
  popup with pinned captures like codex's); claude/codex/grok have no
  auto-continue (their transient-error paints are uncaptured, and a guessed
  pattern would type `continue` into a working agent — capture each verbatim
  into a test first); codex has no StopFailure hook event (binary checked),
  so a codex `failed` state has nothing to wire until the CLI grows one.
- [ ] Smoke-test CSP on a real device with Markdown, PDF, Mermaid and Hub.
  Browser/PWA responses have no CSP header.
- [ ] The Android signing key was in git history before 60992d4 and has not
  been rotated, by owner decision. Keep this recorded.
- [ ] Isolate the flaky `adopt_then_down_then_up_restores_the_workspace` test
  on its own tmux socket (`-S`): `pick_workspace` votes over ALL windows and
  the test's two windows have no majority, so anything another test leaves in
  the shared tmux can tip which directory wins (seen once, 2026-08-05).
- [x] One shell quoter (board #125, 2026-09-09): `src/shell.rs` is a leaf
  module with one escaping core and two documented forms — `quote_always`
  (the hook-file byte-pinned form; a managed home's hooks diffed
  byte-identical before/after) and `quote` (on-demand, the narrow safe set;
  the old tasks `,@+` bare-passthrough bought nothing its tests exercised).
  Every call site names it directly (board #144, 2026-09-09: the three alias
  names and their duplicate tests are gone; the union table is the one test).
- [x] `auto_adopt_with` invokes tmux while holding the store lock (board
  #149, 2026-09-09; measured: an adopt held the lock 90 ms — two pane
  listings — and a concurrent store RPC waited 84 ms; `list()` ran one
  `has-session` (~9 ms) per project under the lock on every project_list).
  The tmux half of an adoption is `adopt_facts`, read with no lock; the row
  half re-checks "already tracked" under the lock (0.4 ms). `list()` reads
  rows under the lock and probes tmux outside. A source test rejects any
  `with_store` closure in `projects/*.rs` that names `tmux::`; `rename`
  is the one marked exception (session rename and row re-key under one lock).
- [x] `with_store`'s first-use init was not race-safe (board #150, 2026-09-09):
  two first callers both opened and migrated the same file. The cold path is
  now serialised (`open_once`: init lock + re-read), one open per process, a
  failed open still not cached; red-then-green test with two racing threads.
- [x] The `@all` recipient is restored by `pickLead` (board #171, 2026-09-11,
  `hub.test.ts` pins the saved broadcast choice surviving roster changes), and
  `hub_log` composes `since_ts` with `before_seq` paging since the state.db
  rooms rewrite (board #107, 2026-09-09) — the page is filtered to newer than
  the cursor, never the cursor dropped.
- [x] Vitals and pane inspection policy is **decided** (owner, 2026-09-09):
  observing screens that people can also read is permitted. `statusLine`
  changes display, not agent behavior, and is allowed. The remaining work —
  moving backend-specific inspection into the backend files — closed with
  section A's second item (`sniff_*` lives in `src-tauri/src/backends/`,
  dispatched through `Backend::sniff`).

- [ ] `hub/board-drafts.svelte.ts`: `editIssue()` and the issue target's
  `ensure()` create a record with base time 0 when none exists. Such a record
  would accept any later-arriving stale read and move its base BACKWARDS
  relative to the text the editor showed (the class #148's review fixed for
  Save answers). Unreachable through today's doors (`openIssue()` and
  `refetchSel()` observe first, which creates the record with the read's
  time). Reviewer on #148 (note 74, P2-B, 2026-11-17): make it unreachable by
  construction: pass the shown issue's `updated_at` into both for
  `makeIssue`, or assert that the record exists. One line each.

- [ ] The team editor's draft keeps the rev it was read at (`base`) and what
  was read (`read`) as TWO optional fields, guarded by `configValid` ("a rev
  without what was read is not saveable"). Every writer sets both together
  today, so the guard never fires; the better shape is ONE field
  (`{rev, description, members}`), so a writer cannot set one without the
  other and the guard becomes a type fact. Leader's ruling 21 and reviewer's
  note 25 on #155 (2026-11-17): `hub/config-draft.ts`, `AgentsPage.svelte`
  (`teamEditor`, `rebaseRefusedTeam`). No behaviour change.

## C. Quality Debt (P2)

- [x] Hub decomposition (#114 family, through #136, 2026-09-09):
  `Hub.svelte` is 1872 lines, down from the measured 4577-line starting point.
  Sidebar, Roster, Composer, Feed and Drawer own their views; pure reading,
  composer and history decisions are tested modules. Back uses the original
  fixed-priority registry, not a chronological stack. Room/transport/cache,
  shared state/preferences, routing, action authority and the small
  spawn-coupled picker remain in Hub.
- [ ] Oversized files. Done: `store.rs` 3469 → `store/` with a 193-line hub
  and one `impl Store` file per table family (board #147, 2026-09-09; a
  source test keeps the hub to open/open_memory/init/heal); spawn `render_*`
  and the vitals dialects moved into the backend files (board #128/#127).
  `projects/mod.rs` 2379 → a 200-line facade with seven family files (board
  #152, 2026-09-09; guard: only the store handle and id helpers may live in
  mod.rs). Open: `bin/tmm.rs` 1362 (2026-09-27).
- [ ] The `hub_rpc.rs` match mixes dispatch, delivery and board notification
  policy. (The boilerplate half closed with board #146, 2026-09-09: both
  dispatchers are `?`-returning inner fns over `RpcError`, ~90 `match →
  Response::err` sites collapsed, every wire code and message byte-identical
  and pinned by `server::golden_errors`. The policy-mixing half — delivery
  and board-notice decisions living inside arms — is still open.)
- [x] `Store::hub_search` matches in SQL (board #124, 2026-09-09): `LIKE` with
  `%`/`_`/`\` escaped, ASCII `lower()` on both sides (identical to the old
  `to_ascii_lowercase` — SQLite `lower()` is ASCII-only without ICU), limit in
  SQL. Measured at 50k rows: the no-hit full scan fell 34.5 ms → 18.8 ms (row
  materialization eliminated); dense-hit pages unchanged (~0.3–1 ms). An
  unanchored substring can never use an index — FTS stays the next step if
  rooms outgrow this.
- [x] #110: Files navigation history/Back decisions moved into `file-nav.ts`;
  preview body/CSS and renderers moved into `FilePreview.svelte` /
  `file-preview.ts`, preserving behavior.
- [ ] Follow up #110: move renderer state down into `FilePreview` so the host
  passes only the file and callbacks, instead of binding `showAllLines` and four DOM references.
- [ ] Consolidate duplicate Markdown CSS into `ui/MarkdownBody`.
  #110 only moved existing styles, without cross-page unification.
- [ ] `ws.ts` is a module-level singleton with ten top-level `let` variables,
  blocking two connections in split-screen mode.
- [ ] Test gaps (refreshed 2026-09-27): the `bin/tmm.rs` tests still exercise
  only flags and CLI-surface formatting; `server/connection.rs` has no tests,
  as do `Projects`, `GitPanel` and `ui/Select`. (`fs.rs` moved to
  `src-tauri/src/fs.rs` with a test, `server/mod.rs` has one, and
  AgentsPage/Preferences/Settings gained source/mount tests.) Some source
  tests pin implementation text.
- [x] `list_panes` runs a full `ps -axo` every time (board #145, measured
  2026-09-09 on a 521-process host: `ps` 29 ms of `list_panes`' 41 ms; tmux
  itself 3 ms). The capture tick was the consumer that mattered — `observe`
  + `recovery::check_once` = 2 × live projects `ps` per 20 s (14 here, ≈0.4 s)
  — and it now runs under `tmux::with_process_snapshot`, one `ps` per tick,
  every later listing 6 ms; the readings were already treated as one moment
  in time, so no verdict changes. A `hub_post`'s two calls are two dispatches
  (server `deliver_mentions` + the client's `hub_agents` refresh), left as
  they are: a time-based cache would give a freshly launched CLI a window of
  reading as a plain shell. `child_cmd` stays a detection clue everywhere.
- [ ] The drawer's coarse-pointer minimum (`DRAWER_MIN_COARSE` = 332 in
  `drawer-fit.ts`, #153) is derived from ONE head's content: the English
  switch (172 px) plus three 44 px buttons, gaps and padding. A longer
  translation, a font change or a fourth head button moves it and no source
  test can read a rendered width: the rig's coarse cell (320 asked, 332
  drawn, Close whole, both languages) is its only check and must stay in the
  matrix (reviewer, #153 note 18).
- [ ] Files.svelte carries three stale-completion idioms (reviewer, #151 note
  46, P2-b): `loadSeq` (the newest listing wins), `PathFind`/`OwnedToken`
  (the search) and the reveal's `land` callback over its token. All correct;
  one consolidation candidate with the Board's two (next entry).
- [ ] Board.svelte carries two stale-completion idioms (reviewer, #150 note
  40, P2-b): `OpCtx`/`freeze()`/`owns()` for operations on the SHOWN issue
  (identity = the issue) and `OwnedToken` for pane-opening intents (identity
  = the owner). Both are correct; expressing `owns()` over the token is a
  candidate consolidation.
- [ ] Drawer tidy-up (reviewer, #147 note 27, P2-b, no behaviour change):
  `Drawer.svelte` passes eight props through to its board partition
  (onpagefile, onopenagent, onjump, onopenchat, onboardguard, boardMounted,
  boardShowing, onboardshowing); regroup them as one `board` prop object
  when someone is next in that file.
- [ ] Path-find tidy-ups (reviewer, #144 note 54, no behaviour change):
  the "Found and opened" notice rides Files' `copyLifetime`, built for copy
  (rename the lifetime); `Hub.routePathRef` and the Hub search's file result
  each decide "is this reference searchable" (one pure `findRequest` with a
  table test).
- [ ] Project page tidy-ups (reviewer, #111 note 38, no behaviour change):
  `ProjectPage.svelte`'s `.page-meta` / `.page-refresh` copy the Dashboard's
  `.dash-meta` / `.dash-more` declarations (one shared class or a
  Dashboard-level atom, P2-d); `watchPreviewLinks` ticks every 50 ms for the
  frame's whole life and the Files preview's `active()` reads layout on each
  tick (run it only while the frame is visible, P2-e).
- [ ] The own-back swallow (`core/own-back.ts`, #111): what a native WebView
  does when the app's own `history.back()` removes a link's history entry is
  not measured (rig Chromium and WebKit deliver no popstate). If the owner's
  device shows a dead or skipped Back after a link click, start from the
  reviewer's proposal: re-push on the swallow branch, proven with a
  real-history test in the `App.shell.mount` #403 pattern (#111 notes 38-43).
- [ ] The detached-thread pin (`tmux::spawn_pin_tests`, board #140) is a line
  scan that fails closed. Its parser-backed form is clippy's
  `disallowed-methods` on `std::thread::spawn` / `Builder::spawn` with a
  per-site `#[allow]` and reason; clippy is in no gate today (reviewer, #140
  note 51, P2-b). Until then one test-code entry stays on its allow-list:
  dsh's test module, whose raw-string JS fixture has a lone `}` in column 0;
  moving those tests to a `*_tests.rs` file removes the entry (P2-a).
- [ ] Structural clippy findings (deferred 2026-07-22; fixing them changes
  signatures, which the mechanical-move discipline forbade in that pass).
  Done: `handle_connection`(9) / `handle_connection_ws`(11) take a
  `ConnContext` built once at the accept site (board #151, 2026-09-09;
  too_many_arguments 7 → 5); `write_launch_recipe`(8) → `LaunchRecipe`, whose
  fields are launch.json's keys, one writer, three recipe shapes diffed
  byte-identical (board #153; 5 → 4 — the rest are store row inserts). Open: `Outbound::InitCipher` is ~700 bytes vs
  24 for `Plain` (large_enum_variant) — boxing is trivial but touches the hot
  send funnel, so do it with a connection-path regression run, not blind.
- [x] Frontend backend lists (board #130): the per-component `BACKENDS`
  tables and the implicit `?? 'kiro'` defaults are gone; `core/agents.ts`
  reads the server's `backends_list` once per connection and keeps only a
  frozen fallback for pre-#130 servers.
- [x] Arbitrary absolute paths in `fs_*`/`/dl` and git push/commit in the
  allowlist are deliberate — documented as such in `guidance/security.md`
  rule 5 ("document deliberately broad capabilities … the allowlist must not
  imply restrictions it does not enforce").
- [x] npm is aliased to pnpm and `package-lock.json` is stale: the project
  uses pnpm with one `pnpm-lock.yaml` (board #33, development.md § package
  manager).
- [ ] `gateway/service.rs` has three copies of one counted polling loop
  (`ready`, `released`, `observed`: the step, the start, the slept and busy
  accounting, the check before a poll). Reviewer on #156 (note 23, Q2,
  2026-11-17): acceptable for that fix, whose scope was the owner's machine
  path; the risk is drift in the accounting. On the next change in that file,
  extract ONE `poll_within(budget, step, poll)` that takes the predicate and
  returns its last reason; the three predicates and their tests stay apart.
- [ ] Files Markdown escapes inline HTML, turning README badges into text.
  Accept this cost of one safe renderer or design an allowlist.
- [ ] Chat's copy-by-click (#169) ships T1: a finger's tap on a door (a path, a
  link) opens as before; whether it should copy instead (T2) is the owner's
  unanswered question of 2026-11-18. Until he answers, `hub/token-copy.ts`
  `coarseDoorTap()` returns 'open' and Feed's T2 branch is unreachable: on
  his answer either finish it or remove it whole, with the press type Feed
  records for it. If T2 is built (reviewer, #169 note 9): (a) Feed's
  `pressType` and `ui/hover.ts`'s `downType` (#168) are two readers of "what
  pressed before this click"; export hover's rule and use it in both, or T2
  inherits the stale-press case #168 closed. (b) The copy control's Tab walk
  builds its own focusable list beside `Dialog.svelte`'s FOCUSABLE; share the
  selector. (c) A web link under T2 needs App's capture handler to step
  aside, and the notice needs its Open action. A fenced code block has no
  copy of its own (measured on #169, not built).
- "The page of a gateway address" is spelled twice (reviewer, #175 note 22):
  `pageOf` in `src/lib/core/connection-link.ts` (ws gives http, wss gives
  https, the endpoint's path up to its last `/`, serialised by the URL
  parser) and `page_url` in `src-tauri/src/bin/tmm.rs` (ws gives http, wss
  gives https, plus `/`), which only ever sees this machine's path-less
  probe URL. They agree today and would not for an address with a path.
  Different processes and no credential, so not one mechanism to merge; a
  change to where the gateway serves its page must change both.
- `ui/Select.svelte` registers with the popover Back registry only when its
  `menuEl` is bound (`menuEl ? openPopover(...) : () => {}`). The fallback is
  dead today (the effect runs after render), but a future change that left
  `menuEl` unset would make Back stop closing the Select silently, caught only
  by the App.shell mount row. Register unconditionally, or assert the element
  (reviewer, #157 note 7). A tidy-up with no behaviour change today.
- `src/lib/test/upload-channel.ts`, the stand-in upload channel, honours a
  job's signal only inside the committing PUT; a real fetch rejects at ENTRY
  with AbortError when the signal is already aborted, for every chunk. With
  today's one-chunk fixtures nothing differs, and the error direction is a
  false red (more requests recorded than the real channel would make), never
  a false green; a multi-chunk fixture later would mis-model the channel. One
  line at fetch entry fixes it (reviewer, #158 note 8).
- A window's conversation id is remembered in memory at each hook and
  written to its slot row by the capture loop every 20 s (`capture::observe`
  → `merge_preserving`, sticky when the map is empty). A gateway restart
  within those 20 s of an id CHANGE (omp `/new`, claude `/clear`) loses the
  change, and the next agent restart resumes the previous conversation.
  Measured on #177: the id itself survives a gateway restart (A4 row); the
  20 s window is inferred from the interval. Closing it means
  `remember_session` writing the slot, a second writer of that row (ruling 1
  R4 on #177 left it). A moved or renamed project folder gets a fresh start
  although its conversations are in the home: omp scopes conversations by
  cwd, and the room line now says "none for this directory".
- A turn's reply edge keeps at most `MAX_REPLY_TARGETS` = 32 distinct
  requesters (`agent_notifications.rs`, a memory bound), while `agent_cap` now
  allows up to 64 agents in a project (#178). A turn that carries more than 32
  requests returns its final to the earliest 32 only. Not reachable with the
  default of 16; raise the bound with the cap if a project ever runs that
  many (builder, #178 note 5).

- A conversation id learned less than 20 s before a GATEWAY restart, or before
  the tmux server is lost, is not used (board #177, leader's ruling R4; board
  #315; inferred, not measured). The hub keeps the ids its hooks report in
  memory (`agent_notifications/conversation.rs`), and the capture tick (20 s)
  copies them to `slots.agent_session_id`. An agent restart, a team restart and
  `project up` read the memory first (`capture::to_start`), so they are not
  affected. Two roads cannot: a gateway restart loses the memory, so an id
  CHANGE (`/new`, `/clear`) within the tick before it leaves the slot on the
  previous conversation, and the next restart resumes that; and a restore after
  a reboot or a lost tmux server reads the CHECKPOINT the same tick writes. An
  unchanged id survives (measured in the omp live rig). The shape of a fix:
  `remember_session` writes the slot itself, which is a second writer of the
  slot beside the capture merge, so it waits for a decision.
  Two smaller limits stay with it: an agent with no slot yet (its first tick
  has not run) restarts on its CLI's own most recent conversation; and a
  hand-started agent, whose line resumes any id unchecked, keeps the slot's.

## D. Five-Backend Inventory

For section A's second item; recorded from the code on 2026-09-09.
In this inventory, `backend` was `&str` and the five literals were scattered:

| File | Lines Mentioning Backend Names | Responsibility |
|---|---|---|
| `projects/spawn.rs` | 218 | Five `render_*`, five `*_hooks`, resume syntax, refresh detection |
| `agent_notifications.rs` | 92 | Hook payload normalization (`normalize` + `is_user_prompt_submit`) |
| `projects/agents.rs` | 89 | `KNOWN` detection table including resume strings, `SPAWNABLE_BACKENDS` |
| `projects/vitals.rs` | 83 | Four `sniff_*` functions |
| `projects/store.rs` | 80 | Seed definitions, ordering `CASE WHEN`, default models |
| `projects/models.rs` | 36 | Effort values, model lists |
| `team/backends.rs` | 37 | MCP, launch-script and trust-marker helpers borrowed by `projects/` |
| Frontend `hub.ts`/`core/agents.ts`/`AgentsPage`/`TeamTemplates` | 24+24+11+2 | Icons, colors, command palette, two lists, five defaults |

**Not a problem, per the owner:** the five CLIs genuinely differ in configuration,
hook dialects and status lines. Separate implementations are necessary.
The recorded problems were their scattered ownership. Progress (board #101):
#127 closed 1 and 7 (`enum Backend`, models, sniff dialects), #128 closed 4
and 5 (renderers, hooks, per-backend refresh probes, resume dialects), #129
closed 2 and 3 (hook payload reading and the KNOWN rows live on the backend
files; `src-tauri/src/backends/` is an UNGATED leaf module so the mobile
inbox consumer reads the same dialects), #130 closes 8 (server-published
list), #131 closes 9 by name — the two tmux.rs adaptations stay, marked
`// backend-quirk(measured):` for the literal guard and the reader. Section
closed; kept as the record of what the scattering looked like.

1. No `Backend` type; one backend's knowledge spread across at least twelve
   match/if branches. Adding omp on 2026-09-07 missed `registry_save`.
2. Two tables for the same fact: resume dialects in `agents.rs::KNOWN` and
   `spawn.rs::resume_command`; frontend regexes mirrored the server matcher
   (gone with board #260: the client reads the server's pane `agent`).
3. Each hook contract spans two files: installation in spawn.rs and reading
   in agent_notifications.rs.
4. `refresh_hooks` detects backend-specific paths even though `launch.json`
   records the backend, with an extra kiro backfill case.
5. Five `render_*` functions duplicate the same skeleton: load notification
   center -> helper -> mcp_defs -> prompt file -> hooks -> model/effort ->
   `Rendered`. Three effort-delivery formats are scattered across functions.
6. The recorded `projects/` dependency on the then-to-be-deleted `team/`
   belongs to section A's first item.
7. Pane inspection is legitimate observation (section B), but backend-specific
   `sniff_*` functions belong beside the other backend knowledge.
8. The frontend maintains its own backend lists, icons, colors and command
   palettes (section C).
9. Generic tmux code contains codex's 200ms interval. This measured,
   screen-triggered adaptation is acceptable, but it remains backend
   knowledge in a generic module. (The kiro file-picker detection beside it
   moved to the backend, board #436: deliveries type no `@`
   (`Backend::at_opens_picker`) and only a verbatim `/command` asks
   `Backend::picker_open`.)

## E. Recorded Limitations (P3)

- A line sent to a BUSY claude or omp joins the running turn, so its reply
  can go to the wrong sender (board #245, measured on claude 2.1.283 and omp
  18.2.10). Claude has no queue mode (`chat:queueSubmit` still folds the line
  in at the next tool boundary, one Stop for both senders). omp's follow-up
  binding does queue, but our telemetry extension reports no prompt for a
  follow-up, so the line is swept `unconfirmed` and the Stop replies to the
  first sender. Neither is offered the input-mode choice. The omp STEER half
  is closed by board #4 (omp 18.15.0): the extension reports each steered
  line when its message reaches the run, so it settles and its sender gets the reply. Left:
  omp's queue mode (the follow-up binding) is still not offered; whether a
  follow-up reaches the run as a carrying `message_end` is unmeasured. See
  agents-overview.md § The input mode.

- An Escape pressed in a kiro pane (not through the hub) fires no hook
  (kiro-cli 2.22.1), so the window reads `running` until its next turn and
  lines held for it (board #257) wait up to `HOLD_MAX_SECS` (300 s) before
  they are typed anyway. See hub-composer.md § A busy queue-mode agent.

- Hook consumption is at least once (board #404, orchestrator rulings
  2026-10-16): what is promised is that a final reply reaches the ROOM at
  least once, not the requester's pane. A gateway that dies after a Stop's
  end row and before its reply reads the envelope again, and the reread
  recovers the reply edge from a log that already holds that end, so the
  re-posted reply has no recipients. Shared by every backend (pre-existing in
  the shared hook consumer). A possible follow-up: recover who was waiting
  durably (e.g. record the reply edge before the end row). Not filed; a crash
  in that window is rare. See agent-notifications.md § Event Path.

- Emoji width: tmux measures 2 cells, xterm's UnicodeV6 table 1 — a joined
  (`capture -J`) line with emoji can re-wrap differently and shear pane rows.
  Fix = `@xterm/addon-unicode11` AND the same table in
  `terminal/cursor-layout.ts` `cellWidth`; verify against tmux's wcwidth first.
- Bookmarks/recents are cross-client last-writer-wins: the client guards its
  own races (generation counter, see file-browser.md), but phone + desktop
  writing from parallel snapshots still clobber each other. Deeper fix:
  server-side add/remove RPCs (`bookmark_toggle`, `fs_add_recent`) or merge
  semantics in `set_prefs`, after which the client guards go.
- iOS target: not implemented (Xcode + xcodegen + Apple Developer account;
  `rustup target add aarch64-apple-ios aarch64-apple-ios-sim && pnpm exec tauri ios
  init && pnpm exec tauri ios dev`).
- xterm helper-textarea listeners after a font-size change: if xterm rebuilds
  its hidden textarea (unverified), the `kbTa` reference and blur/focus
  listeners go stale and break the keyboard-lock guard — confirm with a test
  before re-binding per font change (`Terminal.svelte` fontSize $effect).
- `newWindow` relies on `listPanes` returning the new pane last; have the
  `new_window` RPC return the new `{session, window, pane}` directly.
- The window switcher dedupes by window id with the FIRST pane it meets, so
  command/title/AI badge can come from a background pane — prefer
  `pane_active`.
- `slow_rpc_does_not_block_fast_rpc` proves concurrency in one direction only
  (measured 2026-08-20: the 5.3 MB download frame sits ahead of the pings in
  the socket buffer, so a serial server can look concurrent). It prints
  `inconclusive` instead of crying wolf; closing the gap needs an RPC whose
  server work is slow while its response stays small — every current one
  couples the two.

- `ui/native-context-menu.ts` (`systemOwnsContextMenu`) tells a finger's hold
  from a desktop context menu by the `contextmenu` event's OWN `pointerType`,
  hedged by `sourceCapabilities.firesTouchEvents`, a Chromium-only API. Board
  #168 measured that WebKit (26.4, Playwright in Docker) types a tap's `click`
  as `mouse`; whether it types a hold's `contextmenu` truthfully is NOT
  measured, on WebKit or on a device. If it does not, a finger's hold on a
  WebKit touch screen would get the app's menu instead of native text
  selection. A line to watch, not a known fault (reviewer, #168 note 6); the
  closed fix is #168's: read the gesture's own pointerdown.

- The travelling indicator (`ui/indicator.ts`) places its pill from integer
  `offset*` values on purpose (a client rect carries every transform, the
  root zoom included, #345). Board #172 measured what that costs under CSS
  zoom: in WebKit (Playwright in Docker) the pill is up to 1.22 layout px
  from its chosen cell at zoom 1.8 and 0.65 at 1.7, on main and on #172's tip
  alike; Chromium stays within 0.68. Who can meet it: Safari or an installed
  PWA at UI zoom 1.7 or 1.8 (the Tauri desktop zooms the webview instead, not
  measured; Android is Chromium). The wash has no border, so about one px
  is not seen. A line to watch, not a known fault: it becomes one if an
  indicator gains an edge.

- **EXPLAINED and fixed (board #274):** `scripts/isolated.test.ts` "a recorded run … arrival order" was
  load-sensitive: its child wrote stdout, stderr and stdout 30 ms apart and the row asserted the log in that order,
  which rests on the pause being longer than the parent's delay. Seen red at a 1-minute load of about 24 beside a
  browser rig (#172, one/three/two) and on #269's frontend gate at 6870a59e (run 20261211T141640Z-7954eabb, through
  #253's witness child; that the red was this row's inner assertion is inferred, it was not saved). The control
  (validator, run 20261211T142307Z-bdddd6f5; builder-2, #274): with the parent's callbacks held, the child
  completes one, two, three and the log reads one, three, two, 3 of 3; the per-stream sinks and the exit code stay
  exact. `runRecorded` does what its doc says (arrival order at the parent). The row now waits on the log: the child
  writes its next piece only once the previous one is in it, so it reads one, two, three under the same hold.

- **The git witness failed once, UNEXPLAINED** (board #253, ruling 253-5). Once, under heavy parallel load (the
  witness beside `isolation-guard`'s 84 s self-run and `long-literals`), `scripts/test-git.test.ts`'s witness child
  reported 1 failed row of 275 (13 files under the GIT_ variables). The row's name was not kept. Nine runs since,
  three of them beside the same self-run, were green. A red witness now names its failing rows in its diagnostics.
  Not ruled rare and not fixed: the next red names the row. COULD IT HAVE BEEN THE ROW ABOVE (#274)? The record
  allows it and does not show it: `scripts/isolated.test.ts` is one of the witness's 13 files, that row failed under
  load through the same witness on 12-11, and a single failed row fits; the 12-10 row's name was not kept, so it
  stays unexplained.

- **A stop between a line's text and its Enter** (board #261, ruling 261-2 (G), a named limit): the row is
  typed and reported once (`[tmm] unconfirmed <agent>`), but its text may still sit in the pane's input and be
  submitted glued to whatever is typed there next. Not new: any typed line has it. agent-status.md § A post's
  deliveries are written with it.

- **Rows that start a `cat` stand-in through a shell without waiting for it** (board #261, ruling 261-10, for
  #231): a slow shell is still the pane's foreground, and #77's exited guard then holds a line for it. Fixed in the
  row that failed (testing.md § The known failures: the steered-kiro sender notice). Counted: no other row types
  into a `stty -echo; exec cat` pane; two rows of `server/ask_tests.rs` (the ask route's `other`, the confirmed
  route's `qa`) start `cat` by `send_command` without waiting and assert that it receives NOTHING, so a slow shell
  cannot turn them red but can make their control vacuous; `projects/exited.rs` waits.

- **A final reply can be shown twice in the room after a stop** (board #273): a stop between the reply's commit
  and its envelope's acceptance makes the replayed Stop post it once more, to nobody (agent-notifications.md §
  Consumption is at least once). Its return is typed once since #271.

- **A line not typed after a kiro restart, UNEXPLAINED** (board #226, rulings 226-5, 226-6). In the live rig's
  run B (`live-check kiro-v3 --turns`, kiro-cli 3.10.0 self-updating to 3.10.1 during the run), a V2 agent moved
  to V3 and restarted came up on V3's ready screen, and a `tmm send` to it 60 s later was NOT typed within 60 s: no
  prompt row, the agent listed `running`, no room line. Run C, the same steps, typed and answered it. Exported in
  run B: the frames, the recipes, the activity rows, the room, the server log; NOT exported: the launch script, the
  hold's state and the delivery rows (added for run C). One inference, not measured: the restart raced kiro's
  in-place update (both runs updated around the restart). Not ruled rare. The person sees, today: the agent
  `running` in the roster and no answer; no room line names a held line in this case.

- **A kiro without V2 is not detected before a V2 agent starts** (board #226, ruling 226-10 (D): the gate was
  removed, never observed on a real kiro). What a person meets, on a kiro that no longer offers V2: a V2 agent
  started by any road (spawn while `kiro_engine = v2`, restart, `tmm project up`, the restore) shows kiro's own
  refusal in its pane, and no room line names the cause. The move is `tmm agent engine <name> v3 --yes` (its
  conversation starts fresh on V3). The gate waits as an improvement until such a kiro exists to measure.

