<script lang="ts">
  import CommandButton from '../ui/CommandButton.svelte';
  import { agentNames, NO_LABELS, type Names } from './names.ts';
  /* The project task board (owner, 2026-08-29: "引入一个新的看板功能…人类有一个
     看板页面，能写任务issue，agent也可以读任务，修改任务状态，在看板上记录信息
     状态"). This is the HUMAN's half; agents read and update the same issues
     through `tmm board`. Four fixed columns — the status vocabulary is shared
     with the CLI (`projects::BOARD_STATUSES`), so a free-text status here
     would fork the language. Lives in the Hub drawer as a partition, like the
     terminal and Files. */
  import type { BoardIssue, BoardCountRow, HubAgent } from '../core/ws.ts';
  import { projectAgeLabel, sortRows } from '../projects/projects.ts';
  import { ago, cardInfo, cardText, withImages } from './board-card.ts';
  import { createStager, attachPaste, holds, blocked, type Stager } from './attachments.svelte.ts';
  import AttachStrip from './AttachStrip.svelte';
  import ChatImage from './ChatImage.svelte';
  import Lightbox from '../ui/Lightbox.svelte';
  import { createViewClaim } from './view-claim.ts';
  import { createViewerDownload, viewerOpen } from '../files/viewer-download.svelte.ts';
  import type { ViewerOpen } from '../files/viewer-download.svelte.ts';
  import type { ProjectRow } from '../projects/projects.ts';
  import { t, hanLang } from '../core/i18n.svelte.ts';
  import { poll, single } from '../core/poll.ts';
  import { onDestroy, untrack, tick, type Snippet } from 'svelte';
  import { registerLeaveGuard } from '../app/leave-guards.ts';
  import { useServerScope } from '../app/server-context.ts';
  import ServerTag from '../ui/ServerTag.svelte';
  import { titleFit } from '../ui/title-fit.ts';
  import type { BoardUnion, BoardUnionRow } from '../app/hub-union.svelte.ts';
  import { sessionRef, refKey, type SessionRef } from '../app/refs.ts';
  import Icon from '../ui/Icon.svelte';
  import SideHead from '../ui/SideHead.svelte';
  import Select from '../ui/Select.svelte';
  import Switch from '../ui/Switch.svelte';
  import SideHandle from '../ui/SideHandle.svelte';
  import { moveTrack, pinTrack } from './reveal.ts';
  import ConfirmDialog from '../ui/ConfirmDialog.svelte';
  import OperationFeedback from '../ui/OperationFeedback.svelte';
  import { feedbackPosition } from '../ui/feedback-position.ts';
  import { copyText } from '../core/clipboard.ts';
  import { scheduleCompletion } from '../ui/feedback-lifetime.ts';
  import { ASKS, BOARD_AGREEMENT, BOARD_BLOCKS, BOARD_DISPATCH, DASHBOARD, DASHBOARD_PAGE, PAGE_ACTIONS, lacksCap, whenOnline } from '../core/login-caps.ts';
  import { keepBoardDrafts, type IssueRecord, type NewRecord } from './board-drafts.svelte.ts';
  import { draftOf, draftDirty, draftValid, draftPatch, autoGrow, onChord, blockList, noteCount, CHIP_GAP_X, issueRef, countsOf, applyCounts, visibleBoards, roomOf, boardTitle, chipCols, assigneeView, rememberBackends, countColor } from './board.ts';
  import { createErrorLine } from './board-errors.svelte.ts';
  import { threadOf, withEarlier, hasEarlier, earlierCursor, highestNote, actsHeld, type ThreadIssue } from './board-thread.ts';
  import { messageActsSet, messageActsCopyLanded, messageActsCopyFailed, messageActsExpired, MESSAGE_ACTS_IDLE, type MessageActsState } from './message-actions.ts';
  import { scrollFade } from '../core/scrollFade.ts';
  import { flip } from 'svelte/animate';
  import { moveMs, revealMs } from '../ui/motion.ts';
  import { hoverInfo, infoPress } from '../ui/hover.ts';
  import Segmented from '../ui/Segmented.svelte';
  import Dashboard from './Dashboard.svelte';
  import { dispatchLine, saveError } from './board-lines.ts';
  import { OwnedToken } from '../core/owned-token.ts';
  import { boardViewOf, rememberBoardView, BOARD_VIEW_KEY, DRAWER_VIEW_KEY, BOARD_FOLD_KEY, DRAWER_FOLD_KEY, type BoardView } from './dashboard.ts';
  import { slideIndicator } from '../ui/indicator.ts';
  import { selectionClickGuard } from '../ui/native-context-menu.ts';
  import ScopeNote, { type ScopeNoteSpec } from '../app/ScopeNote.svelte';
  import { appPrefs } from './hub-prefs.svelte.ts';

  // The scope whose subtree holds this board, read once at init: its runtime
  // for the leave guard (#335 ②b-2-3) and the RPCs (②b-3), its state for that
  // server's backend catalog (the assignee faces).
  const scope = useServerScope();
  // A board always lives in a server's subtree (the page, the Hub drawer).
  if (!scope) throw new Error('Board needs a server scope');
  const guardOwner = scope.runtime, online = (signal?: AbortSignal, onWaiting?: () => void) => whenOnline(guardOwner.connection, signal, onWaiting); // #184: uploads wait for its login
  const serverId = guardOwner.id;
  const catalog = scope.state.backends;
  // The board's unsaved work is ONE record in the server's state, the editor of every instance (#148).
  const drafts = scope.state.board;
  const backendIcon = catalog.icon;
  const { boardList, boardGet, boardSave, boardNote, boardDelete, boardBlock, boardCounts, askCounts, projectList, hubAgents, hubRooms } = guardOwner.api;
  /** The capabilities of THIS server's current authenticated socket (board
   * #377): `undefined` while its login has not answered (or while it is being
   * redialled), `[]` for an older server that announced none. Observed, not
   * read once, so a reconnect to a server with other capabilities re-renders
   * the pickers and their note. */
  let loginCaps = $state<string[] | undefined>(guardOwner.connection.getCaps?.());
  $effect(() => {
    loginCaps = guardOwner.connection.getCaps?.();
    const off = guardOwner.connection.onCaps?.((caps: string[] | undefined) => { loginCaps = caps; });
    return () => { if (typeof off === 'function') off(); };
  });
  /** Is this server KNOWN to be too old to hand an assignment over? Its login
   * answered without `board_dispatch`. This only SHOWS it (a disabled picker
   * and why): the refusal itself is the write path's, in `ws-api.boardSave`,
   * bound to the socket that carries the call. An unanswered login is not a
   * no here either — the save waits for it there. */
  const assignBlocked = () => lacksCap(loginCaps, BOARD_DISPATCH);
  /** Board #43: is this server KNOWN to be too old to edit blocking edges?
   * Shown only (disabled controls and why); `ws-api.boardBlock` refuses. */
  const blocksLocked = () => lacksCap(loginCaps, BOARD_BLOCKS);
  /** Board #44: is this server KNOWN to be too old to keep an agreement note?
   * Then the toggle is absent; `ws-api.boardNote` refuses on its own. */
  const agreementLocked = () => lacksCap(loginCaps, BOARD_AGREEMENT);
  /** A hand-off that was saved but not delivered, and the action that fixes
   * it: Reassign sends the same assignee again (board #377). It is an ACTION OF
   * ONE ISSUE IN ONE PROJECT, so it carries the project it was born in
   * (the frozen session; the server is this page's scope, fixed for its life) —
   * and a click goes THERE, never to
   * whatever the page shows now; a project switch drops it. It is NOT bound to
   * the view generation: opening another issue in the same project does not
   * make an unreached assignee reached. It has
   * its own line and lifecycle, not the page's error line: a successful poll
   * is not the delivery it is waiting for, and an unrelated error must not
   * hide it. Only four things end it: a click on Reassign (the new outcome
   * replaces it), Close, a project switch, or a LATER saved change of that
   * issue's assignee (to someone else or cleared). While its Board is not the
   * focused one it is hidden and inert, and returns with the board. */
  let resend = $state<{ session: string; id: number; name: string; line: string } | null>(null);
  /** `union` (board #357, owner 2026-10-13: "在 Terminal 页面和 Board 页面，都
   * 没有整合两种或几种不同连接里的所有项目"): App's one projects union source
   * for the Board family (`hub-union.svelte.ts` createBoardUnion) and the
   * included set. This Board PUBLISHES its server's slice (rows, clock,
   * counts, answered/failed) and the VISIBLE one renders the merged list in
   * its sidebar, each row tagged by the ③c-1 rule. A foreign row's pick is
   * the host's (`onPickServer`: focus that server, land on that board — D2);
   * the board body stays this server's (D3). Null in Single: this server's
   * list, untagged, as before. */
  let { session = '', visible = true, onGoBack = null, issueRequest = null, embedded = false, createRequest = null, jumped = false, sideCollapsed = false, guardPage = '', union = null, scopeNote = null, onPickServer = null, onOpenAgent = null, onJumpMessage = null, onOpenChat = null, onOpenFile = null, onCloseGuard = null, onHeadControl = null, onShowing = null, onReselect = null, onSideOpen = null }: { onHeadControl?: ((control: Snippet | null) => void) | null; onCloseGuard?: ((guard: { ask: (action: () => void) => void; dirty: () => boolean } | null) => void) | null; onShowing?: ((session: string) => void) | null; onOpenFile?: ((session: string, path: string) => void) | null; onReselect?: ((fn: (() => void) | undefined) => void) | null; onSideOpen?: ((open: boolean) => void) | null; onOpenAgent?: ((session: string, agent: string) => void) | null; onJumpMessage?: ((session: string, m: { seq?: number; id?: number | string; discuss?: boolean }) => void) | null; onOpenChat?: ((session: string) => void) | null; guardPage?: string; session?: string; visible?: boolean; onGoBack?: ((fn: () => boolean) => void) | null; issueRequest?: { session: string; id: number; n: number } | null; embedded?: boolean; createRequest?: { n: number } | null; jumped?: boolean; sideCollapsed?: boolean; union?: { source: BoardUnion; included: readonly { id: string; name: string }[] } | null; scopeNote?: ScopeNoteSpec | null; onPickServer?: ((ref: SessionRef) => void) | null } = $props();
  // The Dashboard view (board #109): the page head's Dashboard · Board switch,
  // remembered per device, Dashboard by default (owner's D2), only on a server
  // that announces `dashboard`. The Hub drawer's embedded board offers it too
  // (board #147, the owner 2026-11-17 02:10), remembering its OWN choice.
  const viewKey = untrack(() => embedded) ? DRAWER_VIEW_KEY : BOARD_VIEW_KEY;
  let boardView = $state<BoardView>(boardViewOf(globalThis.localStorage ?? null, viewKey));
  // The offer follows the LAST login's answer (#109 S1): a closed socket
  // (caps undefined) is "not connected", not "no dashboard", so the view stays,
  // muted, until a login answers again.
  const capsAtMount = guardOwner.connection.getCaps?.();
  let dashCap = $state(Array.isArray(capsAtMount) && capsAtMount.includes(DASHBOARD));
  $effect(() => { if (Array.isArray(loginCaps)) dashCap = loginCaps.includes(DASHBOARD); });
  const dashOffered = $derived(dashCap);
  // The ask cards follow the last login's answer the same way: a closed socket keeps them
  // (with their drafts), muted with the rest of the view.
  let asksCap = $state(Array.isArray(capsAtMount) && capsAtMount.includes(ASKS));
  $effect(() => { if (Array.isArray(loginCaps)) asksCap = loginCaps.includes(ASKS); });
  const setBoardView = (v: BoardView) => { opens.retire(); boardView = v; rememberBoardView(v, globalThis.localStorage ?? null, viewKey); };
  // The project page (board #111) needs the server's `dashboard_page`; and the
  // Dashboard is KEPT MOUNTED while the Board view, an issue or the create
  // form is on screen (hidden, never moved: its page's frame would reload,
  // board-dashboard.md § 9; leader Q5), so it follows its hidden rules.
  let pageCap = $state(Array.isArray(capsAtMount) && capsAtMount.includes(DASHBOARD_PAGE));
  $effect(() => { if (Array.isArray(loginCaps)) pageCap = loginCaps.includes(DASHBOARD_PAGE); });
  /** The project page holds a field the person edited: unsaved work for the
   * Board's one discard guard, like a dirty edit. */
  let pageEdited = $state(false);
  /** The page's LIVE read: every door below decides on it, never on the cached flag (leader note 31). */
  let pageEditedNow = $state<(() => boolean) | null>(null);
  const pageDirty = () => pageEdited || !!pageEditedNow?.();

  // The project sidebar follows the shell-wide collapse (board #200) with the
  // Hub's reveal: pinned at its width, the track's factor moving (reveal.ts).
  let rootEl = $state<HTMLElement | null>(null);
  let sideEl = $state<HTMLElement | null>(null);
  let sideWasCollapsed = untrack(() => sideCollapsed); // the rest state at mount; the effect moves from it
  $effect(() => {
    const collapsed = sideCollapsed;
    if (collapsed === sideWasCollapsed) return;
    sideWasCollapsed = collapsed;
    if (!visible || embedded || narrowVp || !rootEl || !sideEl) return;
    const unpin = pinTrack(sideEl, 'end');
    void moveTrack(rootEl, '--side-open', collapsed ? 1 : 0).then(unpin);
  });

  // Every project has its OWN board (issues are session-scoped like the chat
  // room), so the page carries the shared project sidebar (owner, 2026-08-29:
  // "board是不是也有一个侧边栏，我可以选择不同的项目"). The prop is the
  // FOLLOW default — the last-touched session, same as Files — and a pick
  // here overrides it until the prop moves again.
  let cur = $state('');
  let viewGeneration = 0, readSequence = 0;
  // ── Who a request belongs to (board #329 review): every submit freezes its
  // context at entry — the session, the issue, and this generation, bumped
  // whenever the project or the open issue changes and when the page is
  // destroyed (a server switch remounts it: the page's lifetime IS the
  // server's). Each follow-on RPC, success, catch, clear and refetch first
  // asks `owns(ctx)`; a request whose context is gone stops and touches
  // nothing — never the live cur/sel. While a request runs its editors are
  // locked (busy) and leaving waits for it, so no newer input can be cleared.
  let opGen = 0;
  let alive = true;
  type OpCtx = { session: string; id: number | null; gen: number };
  const freeze = (): OpCtx => ({ session: cur, id: sel?.id ?? null, gen: opGen });
  const owns = (c: OpCtx) => alive && c.gen === opGen;
  onDestroy(() => { alive = false; opGen++; opens.retire(); viewClaim.retire(); viewerDl.dispose(); viewGeneration++; readSequence++; loadProjects.dispose(); load.dispose(); setNoteActions(-1); createStage.clear(); bodyStage.clear(); noteStage.clear(); endLeaveAsk?.(true); });
  let picked = $state(false);      // a manual pick overrides the session follow
  // The Board sheet's own condition (≤760px — the old media gate, expressed
  // where the class is applied; see app.css .side-sheet).
  let narrowVp = $state(typeof window !== 'undefined' && window.matchMedia('(max-width: 760px)').matches);
  $effect(() => {
    const mq = window.matchMedia('(max-width: 760px)');
    const fn = () => { narrowVp = mq.matches; };
    mq.addEventListener('change', fn);
    return () => mq.removeEventListener('change', fn);
  });
  let sideOpen = $state(false);    // compact: the hamburger DRAWER (same dialect
                                   // as Chat/Terminal — reopened #11, no more
                                   // second-page drilldown)
  // Board #123: below the compact width the shell's one sidebar toggle drives this
  // drawer (the wide sidebar follows the shell's pref, so nothing is registered there).
  $effect(() => { onReselect?.(narrowVp ? () => { sideOpen = !sideOpen; } : undefined); });
  $effect(() => { onSideOpen?.(narrowVp && sideOpen); });
  // UNSAVED WORK blocks the silent follow — a dirty edit or typed create
  // data alike (board #11; #29 review): the prop moving under either would
  // reset the view and wipe it with no confirm, bypassing the shared
  // ConfirmDialog. The board keeps its current project until the user
  // explicitly cancels/creates/saves; the effect reads both flags, so the
  // moment they clear it follows again.
  $effect(() => { if (session && (!picked || !cur) && !dirty && !noteDirty && !createDirty && !pageEdited && !untrack(pageDirty) && !submitting) cur = session; });
  // A jump from the feed's board line (board #13 follow-up): the request names
  // its OWN session — a manual pick may have parked this page on another
  // project, and the issue id is session-gated. The dirty-draft guard still
  // stands between the jump and an open edit. With no issue (`id` 0) it is a
  // LANDING on that project's board LIST — a union row of this server picked
  // from another server's Board (#357, D2): it opens no issue and leaves any
  // open detail through the same guard (dirty → Keep/Discard).
  //
  // A landing is HELD, not consumed on arrival (reviewer P1-B on 390ba4dd): the
  // guard refuses while this board's own request is running (`submitting`),
  // and a request marked seen before the guard ran was dropped for good. Only
  // the NEWEST request is kept, and it is taken once nothing of this board is
  // committing.
  //
  // The held landing and the guard continuation it may park share ONE
  // eligibility (reviewer R2 on 0feb403e and c728ac80; orchestrator ruling):
  //   displayed  — this board is shown (`visible`),
  //   focused ∧ serving — asked of the HOST (`scope.eligible()`: this tree is
  //                 the current binding and its runtime still serves; a leave
  //                 question that merely REVEALS a background tree is not the
  //                 focus, and a runtime detached under a still-mounted tree
  //                 can serve nothing),
  //   same request — the parent's request is still this one,
  //   not destroyed.
  // It is evaluated at the hold, when the board frees, and right before the
  // continuation runs; any false VOIDS the landing and withdraws the
  // Keep/Discard it parked — there is no replay when the person comes back.
  // The existing guard; no new modal. The board never imports CURRENT or
  // compares ids as a stand-in for the handle.
  let issueReqSeen = $state(0);
  let landing = $state<{ session: string; id: number; n: number } | null>(null);
  let landingGen = 0;
  let landingParked: (() => void) | null = null;
  let landingParkedOk: (() => boolean) | null = null;   // is the parked question still the landing's to ask?
  const eligible = () => visible && (scope.eligible ? scope.eligible() : true) && alive;
  /** Who an issue open belongs to (#150): this board's eligibility and its project. */
  const opens = new OwnedToken();
  const issueOwner = () => `${eligible() ? 'on' : 'off'}|${cur}`;
  $effect(() => { const now = issueOwner(); untrack(() => { opens.own(now); }); });
  // The viewer retires on this gate's false edge, in the same tick (board #447): a hidden or
  // unfocused board is not destroyed, so a late signature or download result must find its
  // claim and token dead; coming back is a fresh tap.
  $effect(() => { if (!eligible()) untrack(closeShot); });
  function voidLanding() {
    landingGen++;
    landing = null;
    if (landingParked && pendingDiscard === landingParked) pendingDiscard = null;
    landingParked = null; landingParkedOk = null;
  }
  $effect(() => {
    const req = issueRequest;
    const ok = req ? eligible() : false;
    untrack(() => {
      if (!req) { if (landing || landingParked) voidLanding(); return; }
      if (req.n === issueReqSeen) return;
      issueReqSeen = req.n;
      voidLanding();            // a newer selection voids the older one
      if (ok) landing = req;    // held only by a board that can act on it NOW
    });
  });
  // A question the landing parked is the landing's too: it goes with it.
  $effect(() => { const ok = eligible(); if (!ok && landingParked) untrack(voidLanding); });
  $effect(() => {
    const req = landing;
    if (!req) return;
    const ok = eligible();
    if (!ok) { untrack(voidLanding); return; }
    if (submitting) return;
    untrack(() => {
      const gen = landingGen;
      landing = null;
      const run = () => {
        if (gen !== landingGen || !eligible()) return;      // the last look, right before it runs
        landingParked = null; landingParkedOk = null;
        if (req.session && req.session !== cur) { cur = req.session; picked = !embedded; }
        creating = false; sideOpen = false;
        if (req.id) void openIssue(req.id);
        else toList();
      };
      landingParked = run;
      landingParkedOk = () => gen === landingGen && eligible();
      guard(run);
      if (pendingDiscard !== run) { landingParked = null; landingParkedOk = null; }
    });
  });
  // Embedded, the new-issue button lives in the DRAWER head (board #23: the
  // embedded page-head was one redundant project-name row), so creation
  // arrives as a request. The dirty-draft guard still stands.
  let createReqSeen = $state(0);
  $effect(() => {
    const req = createRequest;
    if (!req || req.n === createReqSeen) return;
    createReqSeen = req.n;
    guard(toCreate);
  });
  let talkMap = $state<Record<string, number>>({});
  let projectTick = $state(Date.now());
  // The FULL non-archived list vs what the sidebar shows (board #39: "如果该
  // 项目完全为空 则直接不显示该 project"): the rows are filtered by the bulk
  // counts — total>0 — but allProjects stays whole, because the CURRENT board
  // may be empty and hidden while its page-head still names it and its main
  // area still creates the first issue. DERIVED, so a local counts update
  // (create/delete below) re-filters without waiting for any poll.
  let allProjects = $state<ProjectRow[]>([]);
  let countsMap = $state<Record<string, BoardCountRow>>({});
  /** Open asks per project room (board #108), from `hub_ask_counts` when the
   * server announces `dashboard`. A failed read keeps the last map: "could
   * not ask" is never "no asks". A server known to lack the cap has none. */
  let askMap = $state<Record<string, number>>({});
  const projects = $derived(visibleBoards(allProjects, countsMap, askMap));
  /** The list's own state for the union (P1-C4). A Board's list is TWO
   * required reads — the projects AND the per-board counts that decide which
   * boards exist (an empty board is hidden, board #39). There is ONE counts
   * map (`countsMap`): bulk batches, `boardList` results and the local
   * create/delete/status confirmations all write it, and the slice publishes
   * THAT map as it stands. The only extra state is two flags: `completeOnce`
   * (a first batch in which BOTH reads answered) gates `answered`, so a counts
   * failure can never read as "no boards"; `listFailed` marks a later failure,
   * cleared by the next success. A failed batch changes flags and never the
   * map, so "the last complete list" is simply the map as last confirmed —
   * local confirmations included (reviewer R1 on 0feb403e, which a frozen
   * snapshot broke). `hubRooms` stays tolerant: a missing clock only orders
   * the rows. */
  let completeOnce = $state(false);
  let listFailed = $state(false);
  let projectReadSequence = 0;
  // One read in flight per context (core/poll.ts, #444).
  const loadProjects = single(readProjects);
  async function readProjects() {
    const request = ++projectReadSequence;
    try {
      // The SAME order as the Hub/Chat sidebar (reopened #11): newest
      // conversation first — one hub_rooms read feeds sortRows, exactly the
      // recipe the Hub uses. boardCounts is the third bulk read (board #39):
      // ONE grouped RPC for every project's four column counts — a
      // per-project boardList walk here is the N+1 the server call exists
      // to prevent.
      // Each read starts inside an async thunk: a call that THROWS (a
      // detached runtime's gate refuses synchronously) becomes that read's
      // own rejection, so the reads already started are still handled. Without
      // it a throw at the second call left the first call's rejection with no
      // handler — an unhandled rejection from a member that now refreshes
      // while hidden (#357).
      const ask = <T,>(f: () => Promise<T>): Promise<T> => (async () => f())();
      const asksCapable = Array.isArray(loginCaps) && loginCaps.includes(DASHBOARD);
      const [r, rooms, bc, ac] = await Promise.all([
        ask(() => projectList()),
        ask(() => hubRooms()).catch(() => ({ rooms: {} })),
        ask(() => boardCounts()).catch(() => null),
        asksCapable ? ask(() => askCounts()).catch(() => null) : Promise.resolve(lacksCap(loginCaps, DASHBOARD) ? { counts: {} } : null),
      ]);
      if (request !== projectReadSequence) return;
      // Counts did not answer: flags only. The map, the rows and the clock stay
      // as last confirmed ("could not ask" is not "every board is empty").
      if (!bc) { listFailed = true; return; }
      // Board #108 (validator, round 1): on a server that announces
      // `dashboard` the ask counts are a REQUIRED read like the board counts:
      // a failed one keeps everything as last confirmed and mutes the row,
      // and a first one that failed is not an answer (no asks is not "none").
      if (asksCapable && !ac) { listFailed = true; return; }
      talkMap = rooms.rooms ?? {};
      allProjects = sortRows((r.projects ?? []).filter((row) => !row.project.archived), talkMap);
      countsMap = bc.counts ?? {};
      if (ac) askMap = ac.counts ?? {};
      completeOnce = true; listFailed = false;
      // No session to follow: land on the first NON-EMPTY board — the ones
      // the sidebar actually shows (board #39).
      if (!cur) cur = visibleBoards(allProjects, countsMap, askMap)[0]?.project.session ?? '';
    } catch {
      /* keep the last list — "could not ask" is not "there is nobody" */
      if (request === projectReadSequence) listFailed = true;
    }
  }
  // D4 (#357, as the Hub's ③c-2): a HIDDEN member in a union keeps only its
  // list refresh — the slice it publishes, on the same 20 s cadence — and
  // nothing else; in Single a hidden Board polls nothing, as before.
  $effect(() => {
    if (!visible && !union) return;
    return poll(loadProjects.tick, 20000, { now: true });
  });
  $effect(() => {
    if (!visible) return;
    const ageIv = setInterval(() => { projectTick = Date.now(); }, 1000);
    return () => clearInterval(ageIv);
  });
  // #357: publish this server's slice, by this runtime; withdraw it with the
  // tree. The union is read-only to this Board beyond its own slice.
  $effect(() => {
    if (!union) return;
    union.source.publish(guardOwner, serverId, { rows: allProjects, talk: talkMap, counts: countsMap, asks: askMap, answered: completeOnce, failed: listFailed });
  });
  $effect(() => () => { union?.source.withdraw(guardOwner); });
  /** The sidebar's list: in Aggregate every included server's boards merged
   * by the one rule, each row filtered by ITS server's counts (an empty
   * board is hidden, board #39) and labelled by its server's clock; in
   * Single this server's rows as untagged single-server entries. ONE row
   * template either way. */
  const unionList = $derived(union ? union.source.rows(union.included) : null);
  const sideRows = $derived<BoardUnionRow[]>(unionList
    ? unionList.rows.filter((r) => visibleBoards([r.item], r.slice.counts, r.slice.asks).length > 0)
    : projects.map((p) => ({ serverId, item: p, ref: sessionRef(serverId, p.project.session), key: refKey(sessionRef(serverId, p.project.session)), tag: null, slice: { rows: allProjects, talk: talkMap, counts: countsMap, asks: askMap, answered: completeOnce, failed: listFailed } })));
  const curKey = $derived(refKey(sessionRef(serverId, cur)));
  const missingRows = $derived(unionList ? (union?.included ?? []).filter((s) => unionList.missing.includes(s.id)) : []);
  const unavailableRows = $derived(unionList ? (union?.included ?? []).filter((s) => unionList.unavailable.includes(s.id)) : []);
  /** Rows of a server whose latest refresh failed are the map as last confirmed,
   * muted like the Hub's (the same `.proj-row.unavailable`). */
  const unavailableIds = $derived(new Set(unionList?.unavailable ?? []));
  function pick(s: string) {
    guard(() => {
      if (s !== cur) { cur = s; }
      picked = true;
      sideOpen = false; // choosing closes the drawer
    });
  }
  /** A sidebar row picked: this server's is the ordinary pick; another
   * server's is the host's focus move + landing (D2), the drawer closing
   * here as for any choice. */
  function pickRow(r: BoardUnionRow) {
    if (r.serverId === serverId) { pick(r.item.project.session); return; }
    sideOpen = false;
    onPickServer?.(r.ref);
  }

  // The back gesture peels detail/form → list before leaving the page —
  // the same contract every page registers via onGoBack (Files defined it).
  $effect(() => {
    onGoBack?.(() => {
      if (pendingDelete) { if (!busy) pendingDelete = null; return true; } // pending Back is consumed, not dismissed
      if (pendingDiscard) { cancelDiscard(); return true; }
      if (submitting) return true; // consumed: the request answers first
      if (shotView) { closeShot(); return true; } // the viewer first, then the detail
      if (sel && (dirty || noteDirty)) { pendingDiscard = toList; return true; }
      if (creating && createDirty) { pendingDiscard = toList; return true; }
      if (sel || creating) { toList(); return true; }
      // Compact bare list: back LIFTS the project drawer — the drawer is the
      // FLOOR, exactly Hub's compact rule (back with it open falls through,
      // so it can never cycle open/close). Except when the page was JUMPED
      // INTO from the chat: then App's return slot below is the floor, and
      // back belongs to the conversation (board #47: the bottom-bar entry
      // used to fall straight to the terminal).
      if (narrowVp && !sideOpen && !jumped) { sideOpen = true; return true; }
      return false;
    });
  });

  const STATUSES = ['todo', 'doing', 'review', 'done'];

  let issues = $state<BoardIssue[]>([]);
  let ready = $state(false);
  /** The FIRST fill of a project's board unfolds its columns (motion.md
   * principle 15: `.reveal` on each .col-scroll); a poll that refreshes the
   * same board is a cut, and a card that moves has animate:flip. Cleared by a
   * timer (one --t-move + the atom's 210ms stagger + margin) so a card that
   * arrives on a later poll does not rise as if it were part of the fill. */
  let justLoaded = $state(false);
  let justLoadedTimer: ReturnType<typeof setTimeout> | null = null;
  function unfold() {
    if (justLoadedTimer) clearTimeout(justLoadedTimer);
    justLoaded = true;
    justLoadedTimer = setTimeout(() => { justLoaded = false; }, revealMs());
  }
  const errs = createErrorLine(); // the page's one error line: three kinds, each cleared by its own edge (#307)
  const begin = (lock = true) => { if (lock) { busy = true; submitting = true; } return errs.start(); }; // an act starts (#307)
  // view: the list, one issue (with its note thread), or the new-issue form.
  let sel = $state<ThreadIssue | null>(null);
  let creating = $state(false);
  const dashShown = $derived(dashOffered && boardView === 'dashboard' && !sel && !creating && !!cur);
  // Drill motion (design-language.md §1 navigation grammar, motion.md): on a
  // phone the detail takes the screen, so it enters from the right and the
  // columns re-enter from the left — 120ms linear, same as AgentsPage, and
  // inert on desktop (the swap is a content change there, not a navigation).
  // Derived from ONE compound flag so every open/close path animates alike;
  // switching from one issue to another does not replay it.
  const drilled = $derived(!!sel || creating);
  let drillAnim = $state('');
  // The viewer and the body/note stagers belong to the issue they were
  // opened on. Most ways off an issue pass the guard (whose confirmed
  // discard clears them); a confirmed DELETE does not, and drops the issue's
  // staged images with it — never into the next issue opened.
  let stagedFor: number | null = null;
  // Opening or closing the create form is a new editor too: a picker opened
  // in the previous one is revoked (its files go nowhere).
  let formWas = false;
  $effect(() => { const c = creating; if (c !== formWas) { formWas = c; untrack(() => { opGen++; }); } });
  $effect(() => {
    const id = sel?.id ?? null;
    if (id === stagedFor) return;
    stagedFor = id;
    // The note text and its images have ONE owner, the issue's record (#148): nothing to reset here.
    untrack(() => { opGen++; closeShot(); bodyStage.clear(); noteStage.clear(); });
  });
  let wasDrilled = false;
  $effect(() => { if (drilled !== wasDrilled) { drillAnim = drilled ? 'fwd' : 'back'; wasDrilled = drilled; } });
  /** The highest note number read when the issue was opened (motion.md
   * principle 13): only a note that ARRIVES afterwards fades in — the
   * thread itself is history, earlier pages too (#269 row 2). Notes append
   * and are never removed, so the number is a stable gate. */
  let notesBase = $state(0);
  // The editors' fields are VIEWS of the one record (#148): every instance that shows the same
  // editor renders and edits the same object, through one edit door per part; nothing is copied.
  // (Board #44's agreement toggle is part of the note: it clears with it.)
  const rNew = $derived(cur ? drafts.peekNew(cur) : undefined);
  const rIssue = $derived(sel && cur ? drafts.peekIssue(cur, sel.id) : undefined);
  const nTitle = $derived(rNew?.title ?? ''), nBody = $derived(rNew?.body ?? ''), nAssignee = $derived(rNew?.assignee ?? '');
  const noteText = $derived(rIssue?.note ?? ''), noteAgreement = $derived(rIssue?.agreement ?? false);
  const editNew = (fn: (r: NewRecord) => void) => { if (cur) drafts.editNew(cur, fn); };
  const editIssue = (part: 'edit' | 'note', fn: (r: IssueRecord) => void) => { if (sel && cur) drafts.editIssue(cur, sel.id, draftOf(sel), part, fn); };
  let busy = $state(false);
  /** A save, create or note request is running: its editors are locked and
   * nothing navigates under it (board #329 review). Delete keeps #167's rule
   * (a pending delete never blocks a visit) — it only sets `busy`. */
  let submitting = $state(false);
  // ── Images (board #329): each editor owns a stager on the ONE pipeline the
  // chat composer uses (attachments.svelte.ts) — paste or +, uploaded into
  // THIS board's project, an [img:n] token at the caret, the ref swapped in
  // at save. Staged attachments are DRAFT state: they join the leave guard
  // below, and a stager is cleared only by a confirmed discard, a successful
  // save, or a context change that already passed that guard (another issue,
  // another project, the page's destruction on a server switch — clear()
  // bumps its generation, so a late upload, its catch and its finally never
  // touch the new context).
  const projectPath = () => allProjects.find((r) => r.project.session === cur)?.project.path;
  let createEl = $state<HTMLTextAreaElement | null>(null);
  let bodyEl = $state<HTMLTextAreaElement | null>(null);
  let noteEl = $state<HTMLTextAreaElement | null>(null);
  const createStage = createStager({ api: guardOwner.api, ws: projectPath, target: () => (cur ? drafts.newTarget(cur) : null), getText: () => nBody, setText: () => {}, caret: () => createEl?.selectionStart, focus: () => createEl?.focus(), online });
  const bodyStage = createStager({ api: guardOwner.api, ws: projectPath, target: () => (sel && cur ? drafts.issueTarget(cur, sel.id, draftOf(sel), 'body') : null), getText: () => draft.body, setText: () => {}, caret: () => bodyEl?.selectionStart, focus: () => bodyEl?.focus(), online });
  const noteStage = createStager({ api: guardOwner.api, ws: projectPath, target: () => (sel && cur ? drafts.issueTarget(cur, sel.id, draftOf(sel), 'note') : null), getText: () => noteText, setText: () => {}, caret: () => noteEl?.selectionStart, focus: () => noteEl?.focus(), online });
  // The picker remembers the editor AND the generation it opened in: files
  // chosen after the issue or project changed under the dialog go nowhere.
  let pickTarget: { stager: Stager; gen: number } | null = null;
  let fileEl = $state<HTMLInputElement | null>(null);
  function pickFor(st: Stager) { if (submitting) return; pickTarget = { stager: st, gen: opGen }; fileEl?.click(); }
  async function onPickFiles(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const files = [...(input.files || [])];
    input.value = ''; // same file re-pickable
    const pick = pickTarget; pickTarget = null;
    if (pick && pick.gen === opGen && alive && !submitting) await pick.stager.stage(files);
  }
  /** Paste into an editor — refused while its request runs (the lock). */
  const pasteInto = (st: Stager) => (e: ClipboardEvent) => { if (submitting) { e.preventDefault(); return; } attachPaste(e, (f) => st.stage(f)); };
  // The Lightbox (the shared viewer): opened from any image in the detail;
  // Back and Escape close IT before the detail (backLayers order below).
  // One open = one immutable record { src, ref } (board #447): what the viewer shows and the
  // server file its download saves are taken together at the tap. `ref` is null for an
  // attachment thumbnail (a local blob): nothing to download.
  let shotView = $state.raw<ViewerOpen | null>(null);
  /** The viewer URL is signed at the tap, asynchronously. Each tap takes its
   * OWN claim — the generation then, and a sequence number — and only the
   * answer to the LATEST tap, in the generation it was made, may open the
   * viewer: an answer from another issue (A→B→A) or an older tap is dropped
   * (board #329; the rule is `view-claim.ts`, shared with the Hub). */
  const viewClaim = createViewClaim(() => opGen);
  // A download starts only for the board's CURRENT open while it is eligible (the door, not just
  // the effect that removes the button).
  const viewerDl = createViewerDownload(scope, (record) => shotView === record && eligible());
  const claimView = () => viewClaim.begin();
  /** The viewer's display ends (close, another issue, the board not active): no earlier tap
   * may open, no earlier attempt may speak; a transfer already requested is the runtime's. */
  function closeShot() {
    viewClaim.retire();
    viewerDl.retire();
    shotView = null;
  }
  /** Every way a viewer opens comes here (a signed chat image, a local attachment): it ends the
   * earlier open's claim and feedback, so no held signature can overwrite what opened since. */
  function showShot(record: ViewerOpen) {
    viewClaim.retire();
    viewerDl.retire();
    shotView = record;
  }
  const acceptView = (u: string, c: ReturnType<typeof claimView> | undefined, ref: string | null = null) => {
    if (eligible() && viewClaim.accept(c)) showShot(viewerOpen(u, ref));
  };
  // ── The DRAFT (board #11): opening an issue edits a COPY; only the explicit
  // Save persists, Cancel restores, and every path that would drop unsaved
  // edits (back, Esc, sidebar switch, the phone's back gesture) goes through
  // the app's confirm dialect instead of losing them silently.
  const draft = $derived(rIssue?.draft ?? draftOf(sel));
  // The draft's BASE: the server text the user started from (or last saved/
  // rebased onto). Dirty and the save patch are measured against IT, never
  // the live issue — a concurrent refetch moves the live copy, and diffing
  // against that would ship stale fields the user never touched (#11 review).
  // It moves only forward, in the store (#148: store.observe, the server's updated_at).
  const draftBase = $derived(rIssue?.base ?? draftOf(sel));
  let pendingDiscard = $state<null | (() => void)>(null);
  const dirty = $derived(sel ? draftDirty(draft, draftBase) || holds(bodyStage) : false);
  // The note box is a draft too (board #329 review): typed text or a staged
  // image under an open issue asks before it is dropped.
  const noteDirty = $derived(!!sel && (!!noteText.trim() || holds(noteStage)));
  // The create form's typed-but-uncreated data is the same kind of unsaved
  // work as a dirty edit (board #29): any exit that would drop it — cancel,
  // Escape, back, a sidebar project pick — asks through the SAME guard, and
  // a clean form navigates without a pointless dialog.
  const createDirty = $derived(creating && (!!(nTitle.trim() || nBody.trim() || nAssignee) || holds(createStage)));
  // A server switch destroys this page (board 315): it asks through the SAME
  // discard confirm, after a request in flight has answered, and a hidden
  // Board is revealed by the walk first (its layer is `guardPage`).
  let endLeaveAsk: ((leave: boolean) => void) | null = null;
  function cancelDiscard() { pendingDiscard = null; const end = endLeaveAsk; endLeaveAsk = null; end?.(false); }
  $effect(() => registerLeaveGuard({
    runtime: guardOwner,
    page: guardPage,
    dirty: () => untrack(() => busy || dirty || noteDirty || createDirty || pageDirty()),
    ask: async () => {
      while (alive && untrack(() => busy)) await new Promise((r) => setTimeout(r, 50));
      if (!alive || !untrack(() => dirty || noteDirty || createDirty || pageDirty())) return true;
      await tick(); // the revealed layer is visible before the dialog asks
      return new Promise<boolean>((resolve) => {
        endLeaveAsk = resolve;
        pendingDiscard = () => { endLeaveAsk = null; resolve(true); };
      });
    },
  }));
  /** Run now, or park behind the discard confirm when unsaved work exists. */
  function guard(action: () => void) {
    if (submitting) return; // a request is running: its editor is locked, nothing leaves under it
    if (dirty || noteDirty || createDirty || pageDirty()) pendingDiscard = action;
    else action();
  }
  // Board #147: the Hub drawer's ONE close path asks this guard (an edited page field or an
  // unsaved issue edit in the drawer's board is never closed away silently), and the drawer
  // names the project this board shows (it may differ from the room while something is edited).
  // #153: embedded, the view switch is drawn in the drawer's head (the host renders this snippet,
  // Board keeps the state); handed only while this board is shown and its list can take it.
  $effect(() => { const c = embedded && visible && dashOffered && !sel && !creating ? viewSwitch : null; untrack(() => onHeadControl?.(c)); return () => onHeadControl?.(null); });
  $effect(() => { onCloseGuard?.({ ask: guard, dirty: () => untrack(() => submitting || dirty || noteDirty || createDirty || pageDirty()) }); return () => onCloseGuard?.(null); });
  $effect(() => { onShowing?.(cur); });

  const load = single(readBoard, () => cur ?? '');
  async function readBoard() {
    // FROZEN at entry (lead review, board #39): every await below is a window
    // for the user to switch projects, and with live `cur` the OLD board's
    // response would paint its issues into the NEW board — and, worse since
    // the counts fold, apply the old list's counts to the new session,
    // hiding/showing the wrong project in the sidebar. So the whole call is
    // about `s`: the RPCs ask for it, and every landing re-checks identity
    // before touching state — a stale response (or a stale ERROR) is dropped
    // whole; the switch effect already reset the view, and s's own next
    // reader is gone.
    const s = cur;
    const request = ++readSequence;
    const current = () => cur === s && request === readSequence;
    try {
      const r = await boardList(s);
      if (!current()) return;
      if (!ready) unfold(); // the first answer for this board, not a poll
      issues = r.issues;
      ready = true;
      // The list read is a read of each listed issue: the base of every kept record moves forward (#148).
      for (const i of issues) if (drafts.peekIssue(s, i.id)) drafts.observe(s, i.id, draftOf(i), i.updated_at, true);
      errs.list();
      // The fresh list IS this board's counts: fold them into the bulk map
      // at once (board #39: "删除最后一条立即从 sidebar 消失，创建第一条立即
      // 出现") — load() runs after every create/delete/save, so the sidebar
      // reacts NOW instead of waiting out the 20 s projects poll. applyCounts
      // removes the key when the list is empty, the same absence the server
      // speaks. Keyed by the FROZEN session — the one the issues belong to.
      countsMap = applyCounts(countsMap, s, issues);
    } catch (e) {
      if (!current()) return;
      // A failed poll keeps the last board — "could not ask" ≠ "empty".
      errs.list(String((e as Error)?.message ?? e));
    }
    // The assignee picker offers the project's MANAGED agents (the only ones
    // an assignment can be typed into). A failed read keeps the last roster.
    try {
      const a = await hubAgents(s);
      if (!current()) return;
      agents = a.agents.filter((x) => x.managed);
      backends = rememberBackends(backends, agents);
      // The project's labels (board #21): assignees, openers and note
      // authors are stored by physical name and shown by label.
      if (Array.isArray(a.labels)) names = agentNames(a.labels);
    } catch { /* keep */ }
  }
  let agents = $state<HubAgent[]>([]);
  let names = $state<Names>(NO_LABELS);
  /** name → backend, as last seen (board #327): a stopped agent keeps its icon. */
  let backends = $state<Record<string, string>>({});

  // Poll while visible: agents move cards from their panes, and the human
  // should see it without touching anything. Same verdict rule as the rooms —
  // nothing renders as "empty" before the first answer.
  $effect(() => {
    if (!visible || !cur) return;
    return poll(load.tick, 8000, { now: true });
  });
  // Switching projects resets the view to the new board's list.
  $effect(() => {
    void cur;
    viewGeneration++;
    sel = null; creating = false; ready = false; issues = []; pendingDiscard = null; pendingDelete = null;
    closeShot(); opGen++;
    errs.cleared(); resend = null; // the old board's error lines and its Reassign belong to it
    untrack(() => { createStage.clear(); bodyStage.clear(); noteStage.clear(); });
    if (justLoadedTimer) clearTimeout(justLoadedTimer); justLoaded = false; // the unfold belongs to the board that loaded
    // untrack: this effect runs on `cur` — reading acts to bump its gen
    // would ALSO subscribe the effect to acts, and writing it back loops
    // the effect to death (caught live: effect_update_depth_exceeded).
    untrack(() => setNoteActions(-1));
  });

  // ── The status slider (board #15): one segmented track, slide or tap ──
  // It edits the DRAFT — nothing reaches the server until the ✓ confirms
  // ("避免手动手滑随便一点就改变了状态"). Pointer capture makes a swipe from
  // any segment sweep the track; a plain tap lands on its segment.
  let segEl = $state<HTMLElement | null>(null);
  let segDrag = $state(false);
  function segPick(e: PointerEvent) {
    if (!segEl || submitting) return;
    const r = segEl.getBoundingClientRect();
    const i = Math.min(STATUSES.length - 1, Math.max(0, Math.floor(((e.clientX - r.left) / r.width) * STATUSES.length)));
    editIssue('edit', (r) => { r.draft.status = STATUSES[i]!; });
  }
  function segDown(e: PointerEvent) {
    if (submitting) return; // the draft is locked while it is being saved
    segDrag = true;
    segEl?.setPointerCapture?.(e.pointerId);
    segPick(e);
  }

  // The answer of an issue read belongs to the open that asked and to the owner it was asked
  // FOR (#150, leader note 19; #144's token, core/owned-token.ts): minted at the call, retired by
  // a newer open, by the board's owner becoming another (its focus or eligibility, its project:
  // an edge, so away and back stays dead) and by the unmount; never by a change TO its owner.
  /** The pane's other destinations: a newer intent retires the pending open (#150, leader note 30). */
  function toList() { opens.retire(); sel = null; creating = false; }
  function toCreate() { opens.retire(); sel = null; creating = true; }
  /** What the pending open is FOR (#152): a delete of that very issue retires it. */
  let opening: { token: number; session: string; id: number } | null = null;
  async function openIssue(id: number) {
    const token = opens.begin(issueOwner()), session = cur;
    opening = { token, session, id };
    const current = () => alive && opens.live(token);
    const seq = begin(false); // an open is an act: it takes the latest place (#307)
    try {
      const got = await boardGet(session, id, {});
      if (!current()) return;
      sel = threadOf(got, []);
      drafts.observe(session, id, draftOf(got), got.updated_at); // the record's base, forward only (#148)
      notesBase = Array.isArray(sel.notes) ? highestNote(sel.notes) : 0;
      setNoteActions(-1); // a different issue, a fresh slate (board #46)
      earlierAt = null;
      errs.read(); // a fresh read of the detail (#307 (5))
    } catch (e) { if (current()) errs.actFailed(seq, String((e as Error)?.message ?? e)); }
  }
  keepBoardDrafts(drafts, {
    host: untrack(() => embedded) ? 'drawer' : 'tab', cur: () => cur,
    editor: () => (creating ? 'new' : sel?.id ?? null), occupied: () => !!opening || creating || !!sel,
    resume: (ed) => { if (ed === 'new') toCreate(); else void openIssue(ed); },
  });
  // Eligible again with an issue open (shown again, or the host's binding back), it reads it: the record's base follows
  let shownWas = untrack(() => eligible()); // the server NOW (#148), and every token edge that leaves it shown re-reads (#269)
  $effect(() => { const v = eligible(); if (v !== shownWas) { shownWas = v; if (v && sel) untrack(() => void refetchSel()); } });
  // Leaving the detail or the form clears the detail's error (#307 (b)): keyed on WHAT is shown, not on a refetch's object.
  let shownView = '';
  $effect(() => { const v = `${sel?.id ?? ''}|${creating}`; if (v !== shownView) { shownView = v; untrack(() => errs.left()); } });
  // A twin's issue deleted (here or elsewhere): its editor closes in the same tick (#148, ruling 21).
  $effect(() => { if (sel && cur && drafts.isGone(cur, sel.id)) untrack(() => { sel = null; }); });
  /** Re-fetch the open issue and REBASE the draft three-way: untouched
   * fields follow the server (an agent's new body shows up mid-edit),
   * touched fields keep the user's text (#11 review). The view writes only while the issue it was asked for is the
   * one shown under the ownership token live at the ask (`shows`, #269 row 2 round 2): never into another issue. */
  const shows = (ctx: OpCtx, token: number) => owns(ctx) && opens.live(token) && sel?.id === ctx.id && cur === ctx.session;
  async function refetchSel(ctx: OpCtx = freeze(), token = opens.current()) {
    if (sel && ctx.id != null) {
      try {
        const fresh = await boardGet(ctx.session, ctx.id, {});
        drafts.observe(ctx.session, ctx.id, draftOf(fresh), fresh.updated_at); // #11's rebase, in the store, forward only
        if (!shows(ctx, token)) return; // another issue, a reopen, an away/back edge, project or server by now
        sel = threadOf(fresh, sel?.notes); // the head as it arrives; the notes by the run rule (#269 row 2)
        errs.read(); // the detail's automatic read: it clears only its own error (#307, ruling 307-2 as corrected)
      } catch (e) { if (shows(ctx, token)) errs.read(String((e as Error)?.message ?? e)); }
    }
    if (owns(ctx)) await load();
  }
  /** Board #269 row 2 (rulings 269-4, 269-6): the notes below the run; it writes notes only. It lands while the
   * ownership token of the PRESS is live (read, not minted: an open in flight is not cancelled) and the issue it was
   * pressed on is the one shown; an away/back edge, a reopen or another issue drops it. A page the run moved away
   * from meanwhile is dropped silently: no error, nothing added. */
  let earlierAt = $state.raw<OpCtx | null>(null);
  async function loadEarlier(ctx: OpCtx = freeze(), token = opens.current()) {
    if (!sel || ctx.id == null || earlierAt || !Array.isArray(sel.notes)) return;
    const held = () => (shows(ctx, token) && sel && Array.isArray(sel.notes) ? sel.notes : null);
    earlierAt = ctx;
    const seq = begin(false); // a press is an act (#307)
    try {
      const page = await boardGet(ctx.session, ctx.id, { before: earlierCursor(sel.notes) });
      const run = held() && Array.isArray(page.notes) ? withEarlier(held()!, page.notes as Exclude<ThreadIssue['notes'], number>) : null;
      if (run && sel) sel = { ...sel, notes: run };
    } catch (e) { if (held()) errs.actFailed(seq, String((e as Error)?.message ?? e)); }
    if (earlierAt === ctx) earlierAt = null;
  }
  // Assigning DOES something (owner, 2026-08-29: "Assign 给某个 Agent 去做"),
  // and the SERVER does it (board #377): `hub_board_save` records the change
  // in the room and, when the request asks (`dispatch: true`), types the
  // hand-off into the assignee's pane — the same text for this page and for
  // `tmm board assign`. So the page carries no brief of its own: the assignee
  // rides in the one save, and how the telling went comes back in the answer.
  /** Explicit save of the USER's changed fields (diffed against the draft
   * base, never the live issue); a failure KEEPS the draft. The refetch's
   * rebase then normalizes: the server now carries the saved text, so base
   * catches up and the draft reads clean. */
  async function saveDraft() {
    if (!sel || busy || blocked(bodyStage)) return;
    // Frozen at entry (board #329 review): the target, and ONE materialized
    // body — the [img:n] tokens become refs, and that SAME text is what
    // boardSave stores.
    const ctx = freeze();
    const id = sel.id;
    const saved = { ...draft, body: bodyStage.body(draft.body) };
    const sent = drafts.sentIssue(ctx.session, id, 'edit'); // the record and revision this save sends (#148)
    const patch = draftPatch(saved, draftBase);
    if (!patch) return;
    const seq = begin();
    try {
      // ONE save carries every changed field, the assignee included, and asks
      // the server to hand the issue over (board #377): a change confirmed by
      // the ✓ briefs the agent exactly like assign-at-birth does. A server too
      // old for that (or whose login has not answered) is the write path's to
      // refuse or hold, before anything is sent — the catch keeps the draft.
      const answer = await boardSave(ctx.session, patch.assignee ? { id, ...patch, dispatch: true } : { id, ...patch });
      const untold = dispatchLine(answer, patch.assignee ?? '');
      // Saved, even with this instance gone (#148): the base takes what was sent; the edit resets only
      // while it is still that revision; newer work stays on the moved base.
      drafts.saved(ctx.session, id, Object.fromEntries(Object.keys(patch).map((f) => [f, saved[f as keyof typeof saved]])), sent, answer.updated_at);
      if (!owns(ctx)) return;
      // Any saved CHANGE of this issue's assignee — to someone else, or cleared —
      // ends the old Reassign (board #377), whether or not the answer carries a
      // dispatch: a clear is correctly skipped by the server and says nothing,
      // and the old button must not be able to restore what was just removed.
      if (patch.assignee !== undefined && resend?.session === ctx.session && resend.id === id) resend = null;
      // What was SENT is now the server's: the draft and its base both take
      // the materialized fields (refs, not [img:n] — the map is about to be
      // cleared), so the three-way refetch never reads a committed token as
      // a new edit. The note box is not part of this save and is untouched.
      // The ✓ ANSWERS the edit (board #48 v2: back to the board) — unless the
      // NOTE box still holds a draft: the body save is not the note's, so the
      // detail stays, rebased on the saved body, with the note as it was.
      // The edit IS saved, so the draft above is already rebased on it; a
      // hand-off that failed keeps the detail open with its own line.
      if (noteDirty || untold) {
        await refetchSel(ctx);
        if (untold && owns(ctx)) resend = { session: ctx.session, id, name: patch.assignee ?? '', line: `#${id}: ${untold}` };
        return;
      }
      // A FAILED save takes the catch instead — the detail stays open with
      // the error and the typed draft (createIssue's rule). A completion, not toList(): a
      // pending open is the person's last ask and still lands (#150 ruling 35).
      if (sel?.id === id) sel = null; // only the issue it saved (#307 (6): another may have opened meanwhile)
      await load();
    } catch (e) { if (owns(ctx)) errs.actFailed(seq, saveError(e)); }
    finally { busy = false; submitting = false; }
  }
  async function createIssue() {
    // Title OR content — an image-only body counts (the stager's rule).
    if (!(nTitle.trim() || createStage.sendable(nBody)) || busy || blocked(createStage)) return;
    // Frozen at entry: the target and every field the dispatch will use.
    const ctx = freeze();
    const title = nTitle.trim();
    const body = createStage.body(nBody).trim(); // the one materialized body
    const assignee = nAssignee;
    const sent = drafts.sentNew(ctx.session);
    const seq = begin();
    let created: { id: number; dispatch?: string; dispatch_error?: string };
    try {
      // Create-with-assignee is ONE request too: the server files the issue
      // and hands it over (board #11, #377).
      created = await boardSave(ctx.session, assignee ? { title, body, assignee, dispatch: true } : { title, body });
    } catch (e) {
      // The CREATE failed (or was refused before it was sent): the form stays,
      // retry is honest.
      if (owns(ctx)) errs.actFailed(seq, saveError(e));
      busy = false; submitting = false;
      return;
    }
    // The issue EXISTS from here on: the form closes — a retryable form after
    // a successful create is how duplicate issues are born (#11 review).
    drafts.created(ctx.session, sent); // the form's record goes while it is what was sent (#148)
    if (owns(ctx)) creating = false;
    if (alive && cur === ctx.session) await load();
    // A hand-off that failed is reported; the issue is saved and can be
    // assigned again from its detail, as its own line (the create's success clears no error: #307).
    const untold = dispatchLine(created, assignee);
    if (untold && alive && cur === ctx.session) resend = { session: ctx.session, id: created.id, name: assignee, line: `#${created.id}: ${untold}` };
    busy = false; submitting = false;
  }
  /** Reassign: send the hand-off again to the SAME assignee, with no change to
   * the draft (board #377). The save is the flagged one `tmm board assign`
   * makes, which the server answers by telling the agent again. It goes to the
   * context the action was born in, and only while that context is still the
   * page's: a click that outlived its project (a captured callback, a button
   * left on screen across a slow list load) is dropped, never redirected. */
  async function reassign() {
    const again = resend;
    // Hidden is inert (Aggregate keeps one Board per server and only hides the ones
    // out of focus): the action belongs to this server's board, so it comes back
    // when the board is shown again, but a page nobody is looking at never sends.
    if (!again || busy || !eligible()) return;
    // Born in another project (a button left on screen across a slow list
    // load, a callback handed out earlier): dropped, never redirected.
    if (!alive || again.session !== cur) { resend = null; return; }
    const seq = begin();
    try {
      const answer = await boardSave(again.session, { id: again.id, assignee: again.name, dispatch: true });
      if (!alive || again.session !== cur) return;
      resend = null;
      await load();
      const untold = dispatchLine(answer, again.name);
      if (untold && alive && again.session === cur) resend = { ...again, line: `#${again.id}: ${untold}` };
    } catch (e) { if (alive && again.session === cur) errs.actFailed(seq, saveError(e)); }
    finally { busy = false; submitting = false; }
  }
  /** Bumped when an edge edit ends, however it ended: the picker is rebuilt
   * from it, so it shows nothing chosen after a refusal too, not only after
   * the edges changed (validator-2 F1 on 78f4287a). */
  let blockPicks = $state(0);
  /** Board #43: one immediate edge edit on the open issue — not part of the
   * draft (an edge has no undo of its own: removing it IS the undo). The
   * request owns a frozen context like every other write here, and the
   * issue is read back after it. */
  async function editBlocks(edit: { add?: number[]; remove?: number[] }) {
    if (!sel || busy) return;
    const ctx = freeze();
    const id = sel.id;
    const seq = begin();
    try {
      await boardBlock(ctx.session, id, edit);
      if (!owns(ctx)) return;
      await refetchSel(ctx);
    } catch (e) {
      if (!owns(ctx)) return;
      errs.actFailed(seq, (e as { code?: string } | null)?.code === 'server_too_old' ? t('boardBlocksOldServer') : saveError(e));
    } finally { busy = false; submitting = false; blockPicks++; }
  }
  /** The issues the open one may be blocked by: the board's others that are
   * not already its blockers, by number. The server still refuses a cycle. */
  function blockerOptions(open: BoardIssue) {
    const have = new Set(open.blocked_by ?? []);
    return issues
      .filter((i) => i.id !== open.id && !have.has(i.id))
      .sort((a, b) => a.id - b.id)
      .map((i) => ({ value: String(i.id), label: `#${i.id} ${issueRef(i)}` }));
  }
  async function addNote() {
    if (!sel || !noteStage.sendable(noteText) || busy || blocked(noteStage)) return;
    const ctx = freeze();
    const id = sel.id;
    const body = noteStage.body(noteText).trim(); // frozen before the await
    const agreement = noteAgreement; // board #44: frozen with the text it belongs to
    const sent = drafts.sentIssue(ctx.session, id, 'note');
    const seq = begin();
    try {
      if (agreement) await boardNote(ctx.session, id, body, { agreement: true });
      else await boardNote(ctx.session, id, body);
      drafts.posted(ctx.session, id, sent); // the note part resets while it is what was sent (#148)
      if (!owns(ctx)) return; // the note is saved
      await refetchSel(ctx);
    } catch (e) {
      // The text and the agreement intent stay for the retry (board #44 P2-R2): a server
      // too old for an agreement says so in this page's words.
      if (owns(ctx)) errs.actFailed(seq, agreement && (e as { code?: string } | null)?.code === 'server_too_old' ? t('boardAgreementOldServer') : String((e as Error)?.message ?? e));
    }
    finally { busy = false; submitting = false; }
  }
  // ── Delete is CONFIRMED, and the request is CAPTURED (board #29): the
  // dialog carries the session + issue it was opened FOR, and the executor
  // uses exactly that — a poll refetch, a selection change or a project
  // switch while the dialog stands open cannot redirect the delete. Nothing
  // destructive runs before the confirm; busy blocks a double confirm.
  let pendingDelete = $state<null | { session: string; id: number; title: string }>(null);
  let deleteError = $state('');
  function requestDelete() {
    if (!sel || busy) return;
    deleteError = '';
    pendingDelete = { session: cur, id: sel.id, title: issueRef(sel) };
  }
  async function confirmDelete() {
    const cap = pendingDelete;
    if (!cap || busy) return;
    const generation = viewGeneration;
    busy = true;
    deleteError = '';
    try {
      await boardDelete(cap.session, cap.id);
    } catch (e) {
      if (generation === viewGeneration && pendingDelete === cap) deleteError = String((e as Error)?.message ?? e);
      return;
    } finally { busy = false; }
    if (generation !== viewGeneration || pendingDelete !== cap) return;
    // The mutation is complete. A later read error belongs to load(), not
    // to another destructive retry, and cannot close another room's view.
    pendingDelete = null;
    if (cur === cap.session) {
      // A completion, not toList() (#150 ruling 35): only a pending open of THIS issue retires (#152).
      if (sel?.id === cap.id) sel = null;
      if (opening && opens.live(opening.token) && opening.session === cap.session && opening.id === cap.id) {
        opens.retire();
      }
      drafts.deleted(cap.session, cap.id); // its record goes; a twin's editor closes (#148)
      issues = issues.filter(issue => issue.id !== cap.id);
      countsMap = applyCounts(countsMap, cap.session, issues);
      await load();
    }
  }

  // ── Note actions (board #46: "点击中间 Agent 或人回复的消息…出现一个 copy
  // 按钮"): tapping a note's body reveals ONE Copy action on the bubble's
  // corner — Chat's action-row pattern, wearing Chat's own .m-acts atoms
  // from app.css (a scoped copy is dialect drift). acts.open is the single
  // source of WHICH row is open; another note's tap switches, the same
  // note's tap closes, outside/Escape/issue-switch put it away. Every
  // transition is a pure message-actions.ts function over ONE state triple, and
  // acts.gen makes the Copy beat's timeout self-scoped (review blocker:
  // a global boolean let Copy A's stale timeout close Copy B's row).
  let acts = $state<MessageActsState>(MESSAGE_ACTS_IDLE);
  let copyTrigger = $state<HTMLElement | null>(null);
  let notesEl = $state<HTMLElement | null>(null);
  let detailEl = $state<HTMLElement | null>(null);
  let cancelCopyExpiry = () => {};
  function setNoteActions(open: number | string) {
    cancelCopyExpiry(); cancelCopyExpiry = () => {};
    copyTrigger = null;
    acts = messageActsSet(acts, open);
  }
  $effect(() => { if (!visible || !sel || !actsHeld(sel.notes, acts.open)) untrack(() => setNoteActions(-1)); });
  const noteSelectionClicks = selectionClickGuard();
  function toggleNoteActs(i: number) {
    if (noteSelectionClicks.consume(i)) return;
    // A drag-selection's tail click must not steal the selection — the note
    // text is swipe-selectable (#43); the action row is for a plain tap.
    if (typeof getSelection === 'function' && !(getSelection()?.isCollapsed ?? true)) return;
    setNoteActions(acts.open === i ? -1 : i);
  }
  async function copyNote(i: number, body: string, trigger: EventTarget | null) {
    if (acts.open !== i || !(trigger instanceof HTMLElement)) return;
    setNoteActions(i);
    copyTrigger = trigger;
    // The attempt's identity, captured BEFORE the await (second blocker):
    // the clipboard write is async, and by resolve time the user may be on
    // another note or another issue — that resolve must not stamp Copied
    // onto the new context, nor arm a timer against it.
    const attempt = acts.gen;
    const ok = await copyText(body ?? '');
    const next = ok ? messageActsCopyLanded(acts, attempt)
      : messageActsCopyFailed(acts, attempt, t('copyFailed'));
    if (next === acts) return;
    acts = next;
    if (ok) {
      const gen = next.gen;
      cancelCopyExpiry = scheduleCompletion(() => { acts = messageActsExpired(acts, gen); });
    }
  }
  // Outside pointerdown / Escape close the open row — the transient-layer
  // rule every popover follows. WINDOW-level capture, active only while a
  // row is open: the note text is a div, so a click leaves focus on <body>
  // and a .bmain-scoped key handler would never hear the Escape (measured —
  // the row survived it). Open dialogs keep their own Escape.
  $effect(() => {
    if (acts.open === -1) return;
    const onDown = (e: PointerEvent) => {
      const el = e.target as HTMLElement | null;
      if (!el?.closest?.('.m-acts, .n-wrap, .n-at, .note-feedback')) setNoteActions(-1);
    };
    const onEsc = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || pendingDiscard || pendingDelete) return;
      setNoteActions(-1); e.stopPropagation();
    };
    window.addEventListener('pointerdown', onDown, true);
    window.addEventListener('keydown', onEsc, true);
    return () => { window.removeEventListener('pointerdown', onDown, true); window.removeEventListener('keydown', onEsc, true); };
  });

  // Esc peels the board's own layers (detail → list, form → list) before the
  // drawer's close sees it — same territory rule as the files partition.
  // (The note action row peels FIRST, via its own window-capture listener
  // above — it stops propagation, so this handler never sees that press.)
  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    if (shotView) return; // the Lightbox's own window handler closes it first
    if (pendingDiscard || pendingDelete) return; // the ConfirmDialog's own capture handler closes itself
    if (narrowVp && sideOpen) { sideOpen = false; e.stopPropagation(); return; } // only a SHOWN drawer takes Escape (#123)
    if (submitting) { e.stopPropagation(); return; } // the request answers first
    if (sel && (dirty || noteDirty)) { pendingDiscard = toList; e.stopPropagation(); return; }
    if (creating && createDirty) { pendingDiscard = toList; e.stopPropagation(); return; }
    if (sel || creating) { toList(); e.stopPropagation(); }
  }

  const statusLabel = (s: string) => t(`boardStatus_${s}`);
  /** Dynamic chip layout (owner, 2026-09-01: "如果一行能 放下放一行也行，甚
   * 至两行放不下，就放一列，动态适配" — layered on 不要 3+1): a hidden GHOST
   * row (the composer's mirror-div pattern) with nowrap natural-width chips
   * reports the row width and the widest chip; chipCols (pure, tested) turns
   * the two into 4, 2 or 1 equal columns, and every real row wears the
   * answer inline. The ghost carries the sidebar's WIDEST count so digit
   * width is priced in, and its labels re-render with the locale. */
  let winsW = $state(0);
  let chipWs = $state<number[]>([0, 0, 0, 0]);
  // The widest count of the rows ACTUALLY RENDERED (#357): in a union a
  // row wears its own server's counts, so pricing the ghost off the focused
  // server's map alone would size 4 or 2 columns for the small numbers and let
  // a big count from another server overflow its chip.
  const maxCount = $derived(Math.max(0, ...sideRows.flatMap((r) => {
    const c = r.slice.counts[r.item.project.session];
    return c ? STATUSES.map((st) => Number(c[st as keyof BoardCountRow]) || 0) : [];
  })));
  const cols = $derived(chipCols(winsW, Math.max(...chipWs), CHIP_GAP_X));
  const col = (s: string) => issues.filter((i) => i.status === s);
</script>

{#snippet viewSwitch()}<Segmented options={[{ value: 'dashboard', label: t('dashView') }, { value: 'board', label: t('dashBoardView') }]} value={boardView} onchange={setBoardView} ariaLabel={t('dashView')} />{/snippet}
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="board-root" class:embedded class:side-collapsed={sideCollapsed && !narrowVp && !embedded} bind:this={rootEl}>
  {#if !embedded}
  <aside class="sidebar" class:side-sheet={narrowVp} class:open={narrowVp && sideOpen} bind:this={sideEl}>
    <SideHandle />
    <div class="side-scroll subtle-scroll" use:scrollFade
      use:slideIndicator={{ key: `${curKey}|${sideRows.map((r) => r.key).join(',')}`, active: '.proj-row.open', hidden: !sideRows.some((r) => r.key === curKey) }}>
      <!-- The chosen project's wash glides (motion principle 14), as in the
           Chat and Terminal sidebars. -->
      <span class="slide-pill soft" aria-hidden="true"></span>
      <SideHead title={t('hubProjects')} />
      <!-- The Chat sidebar's two-line row, atom for atom (board #39: "board
           侧边栏的样式也要和 chat terminal 的侧边栏对齐"): dot + name + age up
           top from the SHARED .proj-row/.p-* atoms in app.css, and the quiet
           second line wears the same .side-win chips the Terminal's windows
           and Chat's agents wear — here each chip is a COLUMN: its status
           color (boardStatusColor, the one board status language) and count,
           all four in fixed order, zeros included, so every row reads the
           same shape. Only boards WITH issues are listed (visibleBoards —
           the empty ones are hidden, never zero-rows). -->
      <!-- The measurement ghost: a real row's structure at height 0, chips
           nowrap at natural width. Its binds feed chipCols; it renders the
           WIDEST count so the answer already fits every real row. -->
      <div class="side-row proj-row mirror" aria-hidden="true">
        <span class="dot off"></span>
        <span class="p-main">
          <span class="side-wins" bind:clientWidth={winsW}>
            {#each STATUSES as st, i (st)}
              <span class="side-win" bind:clientWidth={chipWs[i]}>
                <span class="side-win-dot"></span>
                <span class="side-win-name">{statusLabel(st)}</span>
                <span class="b-count">{maxCount}</span>
              </span>
            {/each}
          </span>
        </span>
      </div>
      <!-- #357: ONE row template over the union (Aggregate) or this
           server's list (Single). A row's counts, clock and age are ITS
           server's (`r.slice`); its tag follows the ③c-1 rule; a foreign
           row is a SELECTOR — pick = focus that server + land on its board.
           The tag takes the second line, under the name (#360's grammar). -->
      {#each sideRows as r (r.key)}
        {@const p = r.item}
        {@const c = r.slice.counts[p.project.session]}
        <button class="side-row proj-row" class:open={r.key === curKey} class:foreign={r.serverId !== serverId} class:unavailable={unavailableIds.has(r.serverId)} data-server={r.serverId} onclick={() => pickRow(r)}>
          <span class="dot" class:off={!p.live}></span>
          <span class="p-main">
            <span class="p-top">
              <span class="p-name">{p.project.name}</span>
              <span class="side-age">{projectAgeLabel(p, r.slice.talk, projectTick)}</span>
            </span>
            {#if r.tag}<span class="p-source"><ServerTag name={r.tag} /></span>{/if}
            <span class="side-wins grid" style:grid-template-columns={`repeat(${cols}, minmax(0, 1fr))`}>
              <!-- Board #108: the open asks LEAD the count line as their own
                   full-width row, only when there are some (measured: a fifth
                   cell in the 2-column grid would lay out 2+2+1). No status
                   dot: an ask is not a board status, and an accent dot read as
                   a fifth status beside Doing's (validator, round 1); the count
                   wears the unread ink instead. -->
              {#if (r.slice.asks[roomOf(p.project)] ?? 0) > 0}
                <span class="side-win asks">
                  <span class="side-win-name">{t('boardAsks')}</span>
                  <span class="b-count side-unread">{r.slice.asks[roomOf(p.project)]}</span>
                </span>
              {/if}
              {#each STATUSES as st (st)}
                <span class="side-win">
                  <span class="side-win-dot" style:background={countColor(st)}></span>
                  <span class="side-win-name">{statusLabel(st)}</span>
                  <span class="b-count">{c?.[st as keyof BoardCountRow] ?? 0}</span>
                </span>
              {/each}
            </span>
          </span>
        </button>
      {/each}
      <!-- A server in the union whose list has not arrived, or fails now
           (P1-C4): said, never a shorter list in silence. -->
      {#each missingRows as m (m.id)}
        <div class="side-row proj-row missing" role="note">
          <span class="dot off"></span>
          <span class="p-main"><span class="p-top"><span class="p-name">{m.name}</span><span class="side-age">{t('hubUnionMissing')}</span></span></span>
        </div>
      {/each}
      {#each unavailableRows as u (u.id)}
        <div class="side-row proj-row missing" role="note">
          <span class="dot off"></span>
          <span class="p-main"><span class="p-top"><span class="p-name">{u.name}</span><span class="side-age">{t('hubUnionUnavailable')}</span></span></span>
        </div>
      {/each}
      <ScopeNote note={scopeNote} />
    </div>
  </aside>
  <!-- The backdrop is the SHEET's (#123): the same gate as the sheet, so a widened
       window (a column, no sheet) leaves none over the shell toggle. -->
  {#if narrowVp && sideOpen}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="side-scrim" onclick={() => (sideOpen = false)}></div>
  {/if}
  {/if}
  <div class="bmain" onkeydowncapture={onKey}>
  <!-- The bar is Chat's own .page-head dialect (board #15: "board上边那一栏
       应该和chat样式一致…按钮风格也要一致"): the shared app.css class carries
       the height, padding, border and h1 type — a scoped re-style is the
       drift that split the sidebars once. The project name appears ONCE
       ("project名称写一遍就行了" — the session chip retired).
       EMBEDDED there is no bar at all (board #23: the drawer head already
       names the project — this row repeated it and nothing else); the
       new-issue + moves up into the drawer head, arriving as createRequest. -->
  {#if !embedded}
  <div class="page-head">
    <!-- Compact: the hamburger calls the project drawer — the same dialect as
         Chat and Terminal (reopened #11), never a second-page drilldown. -->
    <button class="icon-btn side-toggle" title={t('hubProjects')} aria-label={t('hubProjects')}
      onclick={() => (sideOpen = !sideOpen)}>
      <Icon name="menu" size={16} />
    </button>
    <!-- The page names the PROJECT, not itself (board #15): the tab already
         says "Board", so the title says WHOSE board this is. -->
    <!-- The Hub head's Name + tag stack, the ONE atom in app.css (#359, #357):
         the tag is a line under the name exactly when they do not fit, the
         name never ellipsises to make room; no local paint. -->
    <div class="title-stack" class:stacked={narrowVp} use:titleFit={{ active: !narrowVp, key: `${boardTitle(allProjects, cur) ?? (cur || t('board'))}|${scope?.tag ?? ''}` }}>
      <div class="name-line"><h1>{boardTitle(allProjects, cur) ?? (cur || t('board'))}</h1></div>
      <ServerTag name={scope?.tag} />
    </div>
    <span class="spacer"></span>
    {#if dashOffered && !sel && !creating}
      <div class="view-switch">{@render viewSwitch()}</div>
    {/if}
    {#if !sel && !creating}
      <!-- New issue lives in the page head's top-right (reopened #11:
           "不应该放到最下方…手机操作更友好"). -->
      <button class="icon-btn" title={t('boardNew')} aria-label={t('boardNew')} onclick={toCreate}>
        <Icon name="plus" size={16} />
      </button>
    {/if}
  </div>
  {/if}
  <div class="board" class:drill-fwd={drillAnim === 'fwd'} class:drill-back={drillAnim === 'back'}>
  {#if dashOffered && cur}
    <div class="dash-keep" hidden={!dashShown}>
    <Dashboard api={guardOwner.api} connected={Array.isArray(loginCaps)} now={projectTick} session={cur}
      asksOn={asksCap} pageOn={pageCap} compact={narrowVp} slots={allProjects.find((p) => p.project.session === cur)?.slots ?? []}
      listen={(fn) => { guardOwner.connection.addTeamMessageListener?.(fn); return () => guardOwner.connection.removeTeamMessageListener?.(fn); }} room={roomOf(allProjects.find((p) => p.project.session === cur)?.project ?? { session: cur })} visible={visible && dashShown}
      onOpenBoard={() => setBoardView('board')}
      onOpenAgent={(a) => onOpenAgent?.(cur, a)}
      onJump={(m) => onJumpMessage?.(cur, m)}
      onOpenChat={() => onOpenChat?.(cur)}
      onOpenFile={(path) => onOpenFile?.(cur, path)}
      onOpenIssue={(id) => void openIssue(id)} foldKey={embedded ? DRAWER_FOLD_KEY : BOARD_FOLD_KEY} host={embedded ? 'drawer' : 'tab'} server={serverId} actionsOn={!!loginCaps?.includes(PAGE_ACTIONS)}
      onPageEdited={(e) => { pageEdited = e; }} onPageGuard={(fn) => { pageEditedNow = fn; }} />
    </div>
  {/if}
  <!-- The Dashboard above is the view while it is shown; sel and creating are never shown with it. -->
  {#if !dashShown && !ready && !issues.length}
    <div class="empty">…</div>
  {:else if sel}
    <!-- ── one issue: the note thread is the issue's own record ── -->
    <div class="detail" bind:this={detailEl}>
      <div class="d-head">
        <button class="icon-btn" title={t('back')} aria-label={t('back')} onclick={() => guard(toList)}>
          <Icon name="arrow-left" size={14} />
        </button>
        <span class="d-id">#{sel.id}</span>
        <span class="spacer"></span>
        <!-- Verb order (board #48 v2, owner: "一般习惯对勾在最右边，防止误
             点击"): trash first, then the draft's undo + ✓ — the ✓ is the
             LAST control so the muscle-memory rightmost tap confirms, and
             undo stands between it and delete. -->
        <button class="icon-btn" title={t('boardDeleteIssue')} aria-label={t('boardDeleteIssue')} disabled={busy} onclick={requestDelete}>
          <Icon name="trash" size={14} />
        </button>
        {#if dirty}
          <!-- The draft's own verbs, only while there is a draft to speak of:
               cancel restores the stored issue, save persists the changed
               fields — and is the ONLY thing that does (board #11). -->
          <!-- Cancel ASKS (board #15: "当前状态没有保存，是否退出"): the same
               ConfirmDialog every guarded exit uses — confirming restores the
               base, so a slid status or picked assignee rolls back. -->
          <button class="icon-btn appear-pop" title={t('cancel')} aria-label={t('cancel')} disabled={busy} onclick={() => guard(() => {})}>
            <Icon name="undo" size={14} />
          </button>
          <button class="icon-btn go appear-pop" title={t('save')} aria-label={t('save')} disabled={busy || !draftValid({ ...draft, body: bodyStage.body(draft.body) }) || blocked(bodyStage)} onclick={saveDraft}>
            <Icon name="check" size={14} />
          </button>
        {/if}
      </div>
      <!-- Layout hierarchy (board #11): the title is ONE compact line, the
           body is the big field — visibly larger, growable, never same-size
           siblings again. -->
      <!-- Locked text is the RECORD (board #43, backend 842f970): once an
           agent has touched the issue — or while it is assigned — the server
           refuses title/body patches, so the frontend renders the ORIGINAL
           text as semantic static prose: complete, swipe-selectable, and
           carrying NO edit affordance (the bordered box read as "tap to
           edit" — a disabled input would be the same lie). The workflow
           stays live either way: status slider, assignee, note reply. -->
      {#if sel.editable}
        <input class="d-title-input" bind:value={() => draft.title, (v) => editIssue('edit', (r) => { r.draft.title = v; })} placeholder={t('boardTitlePh')} readonly={submitting}
          onkeydown={onChord(saveDraft)} />
      {:else if sel.title.trim()}
        <div class="d-title-static">{sel.title}</div>
      {/if}
      <div class="d-meta">
        <!-- The status is a SLIDER (board #15): sweep the track or tap a
             stop. It edits the draft — the head's ✓ is what saves, and
             cancel asks before losing the change. -->
        <!-- ONE highlight that travels (motion.md principle 14): the wash and
             ring belong to the .slide-pill behind the stops, and it glides to
             the chosen one; the stop itself only changes its ink. -->
        <div class="seg" role="radiogroup" tabindex="-1" aria-label={statusLabel(draft.status || sel.status)}
          bind:this={segEl}
          use:slideIndicator={{ key: draft.status, active: '.on' }}
          onpointerdown={segDown}
          onpointermove={(e) => segDrag && segPick(e)}
          onpointerup={() => (segDrag = false)}
          onpointercancel={() => (segDrag = false)}>
          <span class="slide-pill" aria-hidden="true"></span>
          {#each STATUSES as st (st)}
            <button class="seg-b" class:on={draft.status === st} role="radio" aria-checked={draft.status === st}
              disabled={submitting} onclick={() => { if (!submitting) editIssue('edit', (r) => { r.draft.status = st; }); }}>{statusLabel(st)}</button>
          {/each}
        </div>
        <Select value={draft.assignee} dense disabled={submitting || assignBlocked()}
          options={[{ value: '', label: t('boardUnassigned') }, ...agents.map((a) => ({ value: a.name, label: names.shown(a.name), icon: backendIcon(a.agent) ?? undefined }))]}
          onchange={(v: string) => { if (!submitting) editIssue('edit', (r) => { r.draft.assignee = v; }); }} />
        {#if assignBlocked()}<span class="meta-bit">{t('boardAssignOldServer')}</span>{/if}
        {#if sel.created_by}<span class="meta-bit">{t('boardOpenedBy')} <span class="m-name">{names.shown(sel.created_by)}</span></span>{/if}
      </div>
      <!-- Blocking edges (board #43): each blocker is a chip whose tap removes
           it, and the shared Select adds one. Immediate, like a note: an edge
           is not part of the draft. Absent on an older server (no field). -->
      {#if sel.blocked_by}
        <div class="d-meta d-blocks">
          <span class="meta-bit">{t('boardBlockers')}</span>
          {#each sel.blocked_by as n (n)}
            <button class="chip-btn" type="button" aria-label={t('boardRemoveBlocker').replace('{n}', String(n))}
              title={t('boardRemoveBlocker').replace('{n}', String(n))} disabled={submitting || blocksLocked()}
              onclick={() => editBlocks({ remove: [n] })}>#{n} <Icon name="x" size={10} /></button>
          {/each}
          {#key `${blockList(sel)}|${blockPicks}`}
            <Select value="" dense placeholder={t('boardAddBlocker')} ariaLabel={t('boardAddBlocker')}
              disabled={submitting || blocksLocked()} options={blockerOptions(sel)}
              onchange={(v: string) => { const n = Number(v); if (n > 0) editBlocks({ add: [n] }); }} />
          {/key}
          {#if blocksLocked()}<span class="meta-bit">{t('boardBlocksOldServer')}</span>{/if}
        </div>
      {/if}
      {#if sel.editable}
        <textarea class="d-body-edit" bind:this={bodyEl} bind:value={() => draft.body, (v) => editIssue('edit', (r) => { r.draft.body = v; })} use:autoGrow={draft.body} placeholder={t('boardBodyPh')} rows="3"
          onkeydown={onChord(saveDraft)} onpaste={pasteInto(bodyStage)} readonly={submitting}></textarea>
        <div class="attach-line">
          <CommandButton variant="icon" icon="plus" label={t('hubAttach')} disabled={submitting || bodyStage.attaching}
            pending={bodyStage.attaching} onclick={() => pickFor(bodyStage)} />
          <AttachStrip pending={bodyStage.pending} onremove={(i) => { if (!submitting) bodyStage.remove(i); }} onpreview={(u) => showShot(viewerOpen(u))} />
        </div>
        <!-- The SAVED images (board #329): the refs already in the stored body,
             seen through the feed's image atom; the chips above are only
             what this edit adds (they become refs on ✓). -->
        {@render shots(withImages(sel.body).images)}
      {:else if sel.body.trim()}
        <!-- The full body, VERBATIM (review blocker on ebda03b): this is the
             original history, so the display layer must not rewrite it —
             trim() only decides whether the field renders at all; the output
             is sel.body untouched, leading/trailing whitespace included
             (pre-wrap makes it real). -->
        {@const parts = withImages(sel.body)}
        {#if !parts.images.length}
          <div class="d-body-static">{sel.body}</div>
        {:else}
          {#if parts.text}<div class="d-body-static">{parts.text}</div>{/if}
          {@render shots(parts.images)}
        {/if}
      {/if}
      <!-- The note thread as a TIMELINE (reopened #11): a header line — author
           in the accent ink, time right-aligned — and the content in its own
           box below, so ragged name lengths stop pushing the text around. -->
      <!-- The current agreement (board #44) comes FIRST, before the thread:
           the newest note declared as one, derived by the server. It is a
           note, so it wears the note atoms; the thread below keeps every
           earlier agreement, labelled. -->
      {#if sel.agreement}
        <div class="note d-agreement">
          <div class="n-head">
            <span class="meta-bit">{t('boardAgreementCurrent')} · {t('boardAgreementNote').replace('{n}', String(sel.agreement.n))}</span>
            <span class="n-author">{names.shown(sel.agreement.author)}</span>
          </div>
          <div class="n-wrap"><div class="n-text" lang={hanLang(sel.agreement.body)}>{withImages(sel.agreement.body.trim()).text}</div></div>
          <!-- Its images through the thread's OWN strip and viewer (reviewer
               P2-R1 on f2f45486: an image-only agreement showed an empty
               bubble here while the thread showed the picture). -->
          {@render shots(withImages(sel.agreement.body).images)}
        </div>
      {/if}
      <div class="notes" bind:this={notesEl}>
        {#if Array.isArray(sel.notes)}
          {#if earlierAt}<div class="older-hint">{t('boardEarlierLoading')}</div>
          {:else if hasEarlier(sel.notes)}<button class="older-hint older-more" onclick={() => void loadEarlier()}>{t('boardEarlierNotes')}</button>{/if}
          {#each sel.notes as n (n.n)}
            <div class="note" class:appear={n.n > notesBase}>
              <div class="n-head">
                <span class="n-author">{names.shown(n.author)}</span>
                {#if n.agreement}<span class="meta-bit">{n.superseded_by ? t('boardAgreementSuperseded').replace('{n}', String(n.superseded_by)) : t('boardAgreement')}</span>{/if}
                <!-- The accessible route to the action row (board #46): the
                     note text stays TEXT to assistive tech — like the Chat
                     bubble — so the time is a real borderless button, Chat's
                     meta-trailer pattern. -->
                <button class="n-at" aria-label={t('hubMsgActions')}
                  onclick={(e) => { e.stopPropagation(); setNoteActions(acts.open === n.n ? -1 : n.n); }}>{ago(n.at)}</button>
              </div>
              <!-- fit-content relative wrapper: the overlay anchors to the
                   BUBBLE's corner, never the full row's far right. -->
              <div class="n-wrap">
                <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
                <div class="n-text" lang={hanLang(n.body)} oncontextmenu={(e) => { noteSelectionClicks.mark(e, n.n); }} onclick={() => toggleNoteActs(n.n)}>{withImages(n.body.trim()).text}</div>
                {#if acts.open === n.n}
                  <div class="m-acts appear">
                    <CommandButton iconOnly icon={acts.copied ? 'check' : 'copy'}
                      label={acts.copied ? t('hubCopied') : t('hubCopy')} onclick={(event) => copyNote(n.n, n.body, event.currentTarget)} />
                  </div>
                {/if}
              </div>
              {@render shots(withImages(n.body).images)}
            </div>
          {/each}
        {/if}
      </div>
      <AttachStrip pending={noteStage.pending} onremove={(i) => { if (!submitting) noteStage.remove(i); }} onpreview={(u) => showShot(viewerOpen(u))} />
      <!-- Board #44: post the note AS the current agreement. One shared
           Switch, part of the note draft. ABSENT on a server known not to
           keep agreements (the backends_check precedent: offered only when
           announced), because such a server sends none either; an unanswered
           login is not a no, and the write path's gate decides then. One
           exception (reviewer P2-R2 on f2f45486): a CHECKED draft that loses
           the capability keeps its switch, checked, with the reason, so the
           intent stays visible and the person can turn it off to post the
           text as a plain note. On such a server it can only be turned off;
           nothing turns an agreement into a plain note behind the person's
           back. -->
      {#if !agreementLocked() || noteAgreement}
        <div class="note-opts">
          <Switch checked={noteAgreement} label={t('boardPostAgreement')} disabled={submitting}
            onchange={(on: boolean) => { if (!submitting && (!on || !agreementLocked())) editIssue('note', (r) => { r.agreement = on; }); }} />
          {#if agreementLocked()}<span class="meta-bit">{t('boardAgreementOldServer')}</span>{/if}
        </div>
      {/if}
      <div class="note-add">
        <CommandButton variant="icon" icon="plus" label={t('hubAttach')} disabled={submitting || noteStage.attaching}
          pending={noteStage.attaching} onclick={() => pickFor(noteStage)} />
        <!-- A textarea, not an input (board #28: "消息过长要自动帮我换行，
             现在是一直在一行里，前边都看不到了"): long text soft-wraps in
             the visible width and the box grows with it — the same shared
             autoGrow the title/body edits use, one line at rest. Enter
             sends (guarded: Shift+Enter inserts a real newline, and an IME
             composition's Enter commits the composition, never the note);
             clearing on send shrinks the box back through autoGrow's
             update. -->
        <textarea class="note-input" rows="1" placeholder={t('boardNotePh')} bind:this={noteEl} bind:value={() => noteText, (v) => editIssue('note', (r) => { r.note = v; })}
          use:autoGrow={noteText}
          onkeydown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); addNote(); } }}
          onpaste={pasteInto(noteStage)} readonly={submitting}></textarea>
        <button class="icon-btn go" title={t('save')} aria-label={t('save')} disabled={!noteStage.sendable(noteText) || busy || blocked(noteStage)} onclick={addNote}>
          <Icon name="check" size={14} />
        </button>
      </div>
    </div>
  {:else if creating}
    <!-- ── new issue: title is the one required field ── -->
    <div class="detail">
      <div class="d-head">
        <button class="icon-btn" title={t('cancel')} aria-label={t('cancel')} onclick={() => guard(toList)}>
          <Icon name="arrow-left" size={14} />
        </button>
        <span class="d-title">{t('boardNew')}</span>
        <span class="spacer"></span>
        <button class="icon-btn go" title={t('create')} aria-label={t('create')} disabled={!(nTitle.trim() || createStage.sendable(nBody)) || busy || blocked(createStage)} onclick={createIssue}>
          <Icon name="check" size={14} />
        </button>
      </div>
      <!-- Owner-set order (2026-08-29): the title STARTS as one line and grows
           with its text; assign comes next; the body takes whatever height is
           left and scrolls INSIDE itself. -->
      <!-- svelte-ignore a11y_autofocus -->
      <textarea class="n-title one-line" rows="1" placeholder={t('boardTitlePh')} bind:value={() => nTitle, (v) => editNew((r) => { r.title = v; })} autofocus readonly={submitting}
        use:autoGrow={nTitle}
        onkeydown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); createIssue(); } }}></textarea>
      <!-- Assign at birth: the same dispatch as the detail picker — the agent
           is briefed the moment the issue exists (board #11). -->
      <div class="d-meta">
        <Select value={nAssignee} dense disabled={submitting || assignBlocked()}
          options={[{ value: '', label: t('boardUnassigned') }, ...agents.map((a) => ({ value: a.name, label: names.shown(a.name), icon: backendIcon(a.agent) ?? undefined }))]}
          onchange={(v: string) => { if (!submitting) editNew((r) => { r.assignee = v; }); }} />
        {#if assignBlocked()}<span class="meta-bit">{t('boardAssignOldServer')}</span>{/if}
      </div>
      <!-- The body is MULTI-LINE, so Enter must stay a newline — the submit
           chord is Cmd+Enter (mac) / Ctrl+Enter (elsewhere), the pair every
           chat product speaks (board #36, owner 2026-09-01: "我在 board 填写
           完 issue 描述后，可以 cmd+enter 直接提交确认"). Same createIssue as
           the ✓ — a trigger, not a second submit path — and an IME
           composition's Enter commits the candidate text, never the issue
           (the note box's precedent, board #28). -->
      <textarea class="d-body-edit fill" placeholder={t('boardBodyPh')} bind:this={createEl} bind:value={() => nBody, (v) => editNew((r) => { r.body = v; })}
        onkeydown={onChord(createIssue)}
        onpaste={pasteInto(createStage)} readonly={submitting}></textarea>
      <div class="attach-line">
        <CommandButton variant="icon" icon="plus" label={t('hubAttach')} disabled={submitting || createStage.attaching}
          pending={createStage.attaching} onclick={() => pickFor(createStage)} />
        <AttachStrip pending={createStage.pending} onremove={(i) => { if (!submitting) createStage.remove(i); }} onpreview={(u) => showShot(viewerOpen(u))} />
      </div>
    </div>
  {:else if !dashShown}
    <!-- ── the board: four fixed columns, cards in movement order ── -->
    <div class="cols">
      {#each STATUSES as s (s)}
        {@const items = col(s)}
        {@const folded = appPrefs.boardFolded.includes(s)}
        <!-- SPARSE (0–1 cards) vs DENSE (2+) drives the 1-column layout
             (board #33): a sparse area takes header+content height only,
             dense areas flex-share what remains — the class is inert in the
             2/4-column grids (flex properties do nothing for grid items).
             A FOLDED area (board #391) holds nothing, so it is sparse by the
             same rule: its label alone, the others share the height. -->
        <div class="colm" class:sparse={items.length <= 1 || folded}>
          <!-- The label is the disclosure (board #391): its caret and
               aria-expanded say the state, the count stays visible folded,
               and the fold is the device's (appPrefs). A fold is a turned
               caret plus a cut (motion.md principle 10). -->
          <button type="button" class="col-h" aria-expanded={!folded} onclick={() => appPrefs.setBoardFolded(s, !folded)}>
            <span class="chev" class:open={!folded}><Icon name="chevron-right" size={10} /></span>{statusLabel(s)}<span class="col-n">{items.length}</span>
          </button>
          {#if !folded}
          <div class="col-scroll subtle-scroll" class:reveal={justLoaded}>
          {#each items as i (i.id)}
            <button class="card" animate:flip={{ duration: moveMs() }} onclick={() => openIssue(i.id)} use:hoverInfo={() => cardInfo(i)} use:infoPress={() => cardInfo(i)}>
              <!-- Titleless issues (board #31) wear their body excerpt as the
                   title (issueRef); the preview line then stays EMPTY — the
                   same text twice reads as a rendering bug. -->
              <span class="c-title">{issueRef(cardText(i))}</span>
              {#if i.body && i.title?.trim()}<span class="c-body">{cardText(i).body}</span>{/if}
              <span class="c-meta">
                #{i.id}
                {#if i.blocked}· {t('boardBlockedBy')} {blockList(i)}{/if}
                {#if i.created_by}· {t('boardBy')} {names.shown(i.created_by)}{/if}
                {#if i.assignee}
                  {@const who = assigneeView(i.assignee, agents, s, backends, catalog)}
                  <!-- WHO is on it (board #293): the app's .ava tile in the
                       agent's own ink + the name; a dot on the tile's corner
                       while that agent is running (hub_agents, stateIsLive). -->
                  {#if who?.icon}·
                    <span class="c-who"><span class="c-tile"><img class="ava" src={who.icon} alt="" />{#if who.live}<span class="c-live live-dot" aria-hidden="true"></span>{/if}</span><span class="c-assignee">{names.shown(who.name)}</span></span>
                  {:else}· <span class="c-assignee">{who?.name === 'human' ? '@human' : who?.name ? names.shown(who.name) : ''}</span>{/if}
                {/if}
                {#if noteCount(i)}· {noteCount(i)} <Icon name="chat" size={10} />{/if}
                · {ago(i.updated_at)}
              </span>
            </button>
          {/each}
          </div>
          {/if}
        </div>
      {/each}
    </div>
    {#if !issues.length && ready}
      <div class="empty">{t('boardEmpty')}</div>
    {/if}
  {/if}
  {#if errs.shown}<div class="err appear">{errs.shown}</div>{/if}
  {#if resend && eligible()}
    <div class="err appear">{resend.line}
      <CommandButton variant="secondary" label={t('boardReassign')} disabled={busy} onclick={reassign} />
      <CommandButton variant="icon" icon="x" label={t('close')} onclick={() => (resend = null)} />
    </div>
  {/if}
  </div>
  {#if visible && sel && acts.error}
    <div class="note-feedback pop-layer" use:feedbackPosition={{ trigger: copyTrigger, bounds: notesEl, scrollport: detailEl }}>
      <OperationFeedback value={{ kind: 'error', message: acts.error }} ondismiss={() => setNoteActions(acts.open)} />
    </div>
  {/if}
  </div>
  {#snippet shots(images: string[])}
    {#if images.length}
      <div class="shots">
        {#each images as src, k (`${k}-${src}`)}
          <ChatImage {src} alt={t('hubImage')} onviewstart={claimView} onview={acceptView} />
        {/each}
      </div>
    {/if}
  {/snippet}
  <input type="file" multiple hidden bind:this={fileEl} onchange={onPickFiles} />
  {#if shotView}
    {@const open = shotView}
    <Lightbox src={open.src} onclose={closeShot}
      ondownload={open.ref ? () => viewerDl.start(open) : undefined} downloading={viewerDl.busy(open)}
      status={viewerDl.status} onstatusdismiss={viewerDl.dismiss} />
  {/if}
  <ConfirmDialog open={!!pendingDiscard} danger={false} compact={narrowVp}
    confirmIcon="check"
    title={t('confirmDiscardTitle')} note={creating ? t('boardCreateDiscardNote') : !sel && !!pendingDiscard && pageDirty() ? t('dashPageDiscardNote') : t('boardDiscardNote')}
    confirmLabel={t('confirmDiscard')} cancelLabel={t('configKeepEditing')}
    onconfirm={() => {
      const go = pendingDiscard;
      // The question the LANDING parked is answerable only while the landing is
      // still eligible — checked BEFORE the discard clears the draft, the note
      // or the attachments, not only before the final navigation (reviewer on
      // 0b50b8c7). Other parked actions (leave walks, Back) are not the
      // landing's and keep their legitimate Discard.
      if (go && go === landingParked && landingParkedOk && !landingParkedOk()) { voidLanding(); return; }
      if (sel && cur) drafts.discardIssue(cur, sel.id); else if (creating && cur) drafts.discardNew(cur);
      pendingDiscard = null; go?.(); }}
    oncancel={cancelDiscard} />
  <!-- Deleting is the DANGER confirmation (board #29): the dialog names the
       captured issue, nothing reaches boardDelete before the confirm, and
       busy holds the button through the RPC. -->
  <ConfirmDialog open={!!pendingDelete} danger compact={narrowVp} {busy}
    confirmIcon="trash" error={deleteError}
    title={t('boardDeleteConfirmTitle').replace('{title}', pendingDelete?.title ?? '')}
    note={t('boardDeleteConfirmNote')}
    confirmLabel={t('boardDeleteIssue')} cancelLabel={t('cancel')}
    onconfirm={confirmDelete}
    oncancel={() => (pendingDelete = null)} />
</div>

<style>
  /* Page skeleton (ui-unification §1): the shared sidebar + a main column.
     Compact is the same drill-down every page speaks: the list is the first
     screen, a picked project takes it (the back gesture peels it off). */
  /* The sidebar is a REVEAL track on the shell-wide --side-open factor
     (app.css; board #200), moved by reveal.ts like the Hub's. */
  .board-root { height: 100%; display: grid; --side-open: 1; grid-template-columns: minmax(0, calc(var(--sidebar-w) * var(--side-open))) minmax(0, 1fr); min-height: 0; background: var(--bg); overflow: hidden; }
  .board-root:global(.moving) { transition: --side-open var(--t-move) ease-out; }
  .board-root.side-collapsed { --side-open: 0; }
  .board-root.side-collapsed:not(:global(.moving)) > .sidebar { visibility: hidden; }
  .sidebar:global(.pin-end) { justify-self: end; }
  .sidebar { position: relative; background: var(--bg2); border-right: 1px solid var(--border); display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  /* The same 8px scroll inset the Chat sidebar wears — the row/header INSET
     is .side-h/.side-row's own 10px in app.css, but the container padding
     was Board's silent 0 and the whole list sat 8px left of Chat's (board
     #39: "我看 projects 这些写的位置都不一样"). */
  .side-scroll { flex: 1; overflow-y: auto; min-height: 0; padding: 8px; position: relative; }
  .side-scroll > :global(.slide-pill) { border-radius: var(--ui-radius-row); }
  /* The count on a column chip: tabular so 9→10 does not wiggle the row. */
  .b-count { font-variant-numeric: tabular-nums; }
  /* Embedded in the Hub's right drawer: one column, the drawer names the
     project — no sidebar track, no hamburger (board #13 follow-up). */
  .board-root.embedded { grid-template-columns: minmax(0, 1fr); }
  .board-root.embedded .board { padding: 10px 12px; }
  /* The drawer's switch (#147): sized to its options, like the page head's, not stretched by the board's column. */
  /* Compact: the sidebar is a DRAWER over the board — the sheet geometry and
     motion are the SHARED .side-sheet dialect in app.css (owner, 2026-08-30:
     one drawer for Chat/Terminal/Board), never a second page. */
  .side-toggle { display: none; flex: none; }
  @media (max-width: 760px) {
    .board-root { grid-template-columns: minmax(0, 1fr); }
    /* #109, measured at 320: the head needed 333.8px of 320 and wrapped New
       issue alone onto a line. The view switch is the head's second row,
       full width, and the title row keeps its button. */
    .view-switch { order: 1; flex: 1 0 100%; }
    .side-toggle { display: inline-flex; }
    /* Drill motion: same 120ms grammar as the app-level page slide and
       AgentsPage. Desktop swaps the content in place — no motion. */
    .board.drill-fwd .detail { animation: drill-in-right 0.12s linear; }
    .board.drill-back .cols { animation: drill-in-left 0.12s linear; }
  }
  @media (prefers-reduced-motion: reduce) {
    .board.drill-fwd .detail, .board.drill-back .cols { animation: none; }
  }
  /* The main column: the shared page-head on top, the padded board below —
     the head spans full width like Chat's, the padding belongs to the content. */
  .bmain { display: flex; flex-direction: column; height: 100%; min-width: 0; overflow: hidden; }
  .note-feedback { position: fixed; z-index: 8; }
  /* The kept Dashboard (board #111) is the page's ONE scroll: the project
     page under it is as tall as its content. Hidden by its attribute. */
  .dash-keep { flex: 1; min-height: 0; overflow-y: auto; -webkit-overflow-scrolling: touch; }
  .board {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    /* The PAGE holds still; each column scrolls its own cards (reopened #11:
       "应该是分区上下滑动才对"). The detail view brings its own scroller. */
    overflow: hidden;
    padding: 14px clamp(10px, 3vw, 28px);
    gap: 10px;
    /* Full width (board #96: "四个区域…左右占满"): the columns use whatever
       the window gives — an 1100px cap centred the board and wasted the
       margins on a wide screen. The issue DETAIL keeps a reading cap of its
       own below; prose and form fields do not improve by stretching. */
    width: 100%;
    box-sizing: border-box;
    min-width: 0;
    /* The board is the CONTAINER the column count answers to (board #27):
       the standalone page and the Hub drawer are the same rule by
       construction, because each asks its own width — the viewport plays
       no part. inline-size only: width comes from bmain either way. */
    container-type: inline-size;
    container-name: board;
  }
  .empty { color: var(--text3); font-size: var(--fs-ui); padding: 18px 6px; }
  .err { color: var(--status-danger); font-size: var(--fs-meta); }

  /* Columns: four areas can honestly tile as 1, 2 or 4 — NEVER 3 (board #27:
     "总共只有 4 个区域，控制列数在 1 2 4 不要出现 3"): at three across, the
     fourth wraps into a lonely orphan row, which is neither the side-by-side
     reading nor the stack. auto-fit was exactly the 3-column bug — it packs
     as many 170px tracks as fit, viewport and drawer alike. The ladder asks
     the BOARD container (see .board), so the standalone page and the Hub
     drawer obey the same thresholds by construction; the steps are the same
     math auto-fit used (170px min card, 10px gap): 2×170+10 = 350,
     4×170+3×10 = 710. Stacked modes cap each area's share of the height so
     every column keeps its OWN scroller — the page still holds still. */
  /* The 1-column BASE is a column flex, not an equal-row grid (board #33:
     four unconditionally equal areas squeezed every real column to a
     quarter-screen while empty ones stood stretched): a SPARSE area (0–1
     cards) is content-sized — header plus what it actually holds — and
     DENSE areas (2+) flex-share the remaining height, each keeping its own
     scroller. All four sparse leaves the leftover blank at the BOTTOM,
     never inflated into empty areas. No fixed card heights, no JS
     measuring — the class is the whole mechanism. */
  .cols {
    display: flex;
    flex-direction: column;
    gap: 10px;
    align-items: stretch;
    flex: 1;
    min-height: 0;
  }
  .colm.sparse { flex: none; }
  .colm:not(.sparse) { flex: 1 1 0; }
  /* 1 column (board #328): every card is COMPACT — the title clamps to 2
     lines and the preview to 1 (in .c-title / .c-body below) — so a lone
     card is short by construction and #33's rule (a sparse area hugs its
     content) cannot hand it the screen. The 350px step restores the full
     card (`.card .c-*`, one step more specific than the base). */
  /* ≥2 columns: back to the #27 grid — equal rows, never 3 across; flex
     properties on .colm are inert here (grid items ignore them). */
  @container board (min-width: 350px) {
    .cols {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      grid-auto-rows: minmax(0, 1fr);
    }
    /* The grids share height equally: the full card returns (board #328). */
    .card .c-title { -webkit-line-clamp: unset; line-clamp: none; }
    .card .c-body { -webkit-line-clamp: 4; line-clamp: 4; }
  }
  @container board (min-width: 710px) {
    .cols { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  }
  .col-scroll {
    overflow-y: auto;
    min-height: 0;
    display: flex; flex-direction: column; gap: 6px;
    padding-bottom: 6px;
  }
  /* The column label is its disclosure (board #391): a borderless button in
     the label's own voice. Hover turns the ink (the Feed tool-lane head's
     idiom), never a wash, so nothing is painted around it; the hit box is
     the control height (28/44px) across the column. */
  .col-h {
    font: inherit;
    font-size: var(--fs-meta);
    font-weight: 600;
    color: var(--text2);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    background: none; border: 0; border-radius: 0;
    padding: 0 2px;
    width: 100%; min-height: var(--control-height);
    text-align: left; cursor: pointer;
    display: flex; gap: 6px; align-items: center;
    transition: color var(--t-fast);
  }
  .col-h:hover { color: var(--text); }
  .col-n { color: var(--text3); font-weight: 400; }
  .colm { display: flex; flex-direction: column; gap: 6px; min-width: 0; min-height: 0; }

  .card {
    display: flex; flex-direction: column; gap: 3px;
    text-align: left;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--ui-radius-row);
    padding: 8px 10px;
    cursor: pointer;
    transition: background var(--t-fast), border-color var(--t-fast);
    min-width: 0;
  }
  .card:hover { background: var(--surface2); }
  .c-title {
    font-size: var(--fs-ui); color: var(--text); font-weight: 600; overflow-wrap: anywhere;
    display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden;
    -webkit-line-clamp: 2; line-clamp: 2;
  }
  /* The body PREVIEW (owner, 2026-08-29): short text shows whole, long text
     clamps — one mechanism, the clamp; the card is already the door to the
     detail view, so a clamped preview needs no separate "more" control.
     The card is a <button>, which wears the display (chrome) face; its body
     is the issue's own prose, so it takes the content role (design-language
     three font roles; #154 audit A3, board #246). */
  .c-body {
    font-family: var(--font-ui);
    font-size: var(--fs-meta);
    color: var(--text2);
    white-space: pre-line;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .c-meta { font-size: var(--fs-micro); color: var(--text3); display: flex; gap: 4px; align-items: center; flex-wrap: wrap; }
  /* The assignee (board #293, #327): the agent's BACKEND icon in the shared
     .ava atom (the roster's avatar), then its name in --text2. The running
     dot — only in DOING — sits on the icon's top-right corner. */
  .c-who { display: inline-flex; align-items: center; gap: 5px; }
  .c-tile { position: relative; display: inline-flex; }
  .c-live {
    position: absolute; top: -2px; right: -2px; width: 6px; height: 6px; border-radius: 50%;
    background: var(--accent); box-sizing: content-box; border: 1px solid var(--bg2);
  }
  .c-assignee { color: var(--text2); }

  /* ── detail / new form ── */
  .detail { display: flex; flex-direction: column; gap: 8px; min-height: 0; flex: 1; overflow-y: auto; overflow-anchor: none; max-width: 1100px; margin: 0 auto; width: 100%; box-sizing: border-box; }
  .d-head { display: flex; align-items: center; gap: 6px; }
  .d-id { font-family: var(--font-mono); font-size: var(--fs-meta); color: var(--text3); }
  .d-title { font-size: var(--fs-ui); font-weight: 600; color: var(--text); overflow-wrap: anywhere; }
  .spacer { flex: 1; }
  .d-meta, .note-opts { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  /* The status slider (board #15): one bordered track in the control dialect,
     equal stops; the chosen stop wears the segmented control's SELECTED look
     from design-language.md §3 — accent outline + accent wash + accent ink,
     the same as Preferences' `.segmented button.active` — never the solid
     --accent-fill, which is the CTA dialect (review, 2026-09-03). The outline
     is an inset ring because the stops share one bordered track. touch-action
     none so the sweep is ours, not the page scroll's.
     The thumb is NESTED (board #95: "边缘线条都出框了…像是真的一个滑块"):
     the track carries 3px padding, so the pill floats INSIDE the frame with
     the nested radius (outer minus inset) instead of grinding its ring
     against the track's border; the dividers are short centre detents that
     never touch the frame and step aside around the thumb. */
  .seg {
    display: inline-flex; align-items: stretch; position: relative; /* the pill's frame */
    border: 1px solid var(--border); border-radius: var(--ui-radius-control);
    background: var(--surface); overflow: hidden; padding: 3px;
    touch-action: none; user-select: none;
  }
  /* The stops sit ABOVE the pill (z-index 1 over the atom's 0) and paint no
     wash of their own — the wash + inset ring are the .slide-pill's (app.css),
     so the highlight is ONE thing that moves (motion.md principle 14). */
  .seg-b {
    border: none; background: none; cursor: pointer;
    font-size: var(--fs-meta); color: var(--text2);
    padding: 3px 12px; position: relative; z-index: 1;
    border-radius: calc(var(--ui-radius-control) - 3px);
    transition: background var(--t-fast), color var(--t-fast), border-color var(--t-fast);
  }
  /* Detents: a short centre line between stops (a pseudo, not a border — a
     border would run the stop's full height into the rounded frame). The
     pair flanking the chosen stop yields to the thumb's ring. */
  .seg-b + .seg-b::before {
    content: ''; position: absolute; left: -0.5px; top: 25%; height: 50%;
    width: 1px; background: var(--border);
    transition: background var(--t-fast);
  }
  .seg-b.on::before, .seg-b.on + .seg-b::before { background: transparent; }
  .seg-b.on { color: var(--accent); }
  .seg-b:not(.on):hover { background: var(--surface2); }
  /* The nested thumb: same wash and ring, the inner radius (atom override —
     scoped to this track; the rail and tab pills keep the atom's own). */
  .seg :global(.slide-pill) { border-radius: calc(var(--ui-radius-control) - 3px); }
  .meta-bit { font-size: var(--fs-meta); color: var(--text3); }
  .meta-bit .m-name { color: var(--accent); font-weight: 650; }
  /* The hierarchy (board #11): one compact title LINE, then the body as the
     visibly bigger field — it is the content, so it gets the space. */
  .d-title-input {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--ui-radius-control);
    color: var(--text);
    font-size: var(--fs-ui);
    font-weight: 600;
    padding: 7px 10px;
  }
  /* In-place document editors keep their look (board #97, D3) and take the
     text-field family's focus mark: the edge turns --accent-line. */
  .d-title-input:focus { outline: none; border-color: var(--accent-line); }
  .d-body-edit {
    font-size: var(--fs-ui); color: var(--text);
    font-family: inherit;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--ui-radius-row);
    padding: 8px 10px;
    /* A floor, not a size: autoGrow raises the box to its content, so a
       two-line body is a small box and a long one opens at full height
       (owner, 2026-08-29: "有的框很大 有空白 应该自适应"). */
    min-height: 72px;
    resize: vertical;
    flex: none;
  }
  .d-body-edit:focus { outline: none; border-color: var(--accent-line); }
  /* Locked title/body (board #43): the same type as their editable twins,
     but PROSE — no surface, no border, no focus ring, nothing that invites
     a tap. Explicitly selectable: the app shell's global user-select:none
     (app.css) only opts inputs back in, and these are no longer inputs. */
  .d-title-static {
    color: var(--text); font-size: var(--fs-ui); font-weight: 600;
    padding: 7px 0;
    user-select: text; -webkit-user-select: text; cursor: text;
  }
  .d-body-static {
    color: var(--text); font-size: var(--fs-ui);
    white-space: pre-wrap; overflow-wrap: anywhere;
    padding: 2px 0;
    user-select: text; -webkit-user-select: text; cursor: text;
  }
  /* Timeline notes (reopened #11): author + right-aligned time on the header
     line, the content in its own box below — ragged author widths no longer
     push the text around, and the inks follow the app's hierarchy (accent
     name / grey time / full-ink content). */
  .notes { display: flex; flex-direction: column; gap: 8px; padding-bottom: calc(var(--control-height) / 2); }
  .note { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .n-head { display: flex; align-items: baseline; gap: 8px; }
  .n-author { color: var(--accent); font-weight: 650; font-size: var(--fs-meta); }
  /* A real <button> since board #46 (the accessible route to Copy — the note
     text stays text), still dressed as the quiet time it always was. */
  .n-at {
    color: var(--text3); font-size: var(--fs-micro); margin-left: auto; flex: none;
    background: none; border: none; padding: 0; font-family: inherit; line-height: 1; cursor: pointer;
  }
  /* The overlay's anchor (board #46): relative + fit-content, so .m-acts
     sits on the BUBBLE's corner — anchored to the full-width row it would
     float at the far right, nowhere near a short note. */
  .n-wrap { position: relative; width: fit-content; max-width: 100%; }
  .n-text {
    color: var(--text); font-size: var(--fs-ui);
    white-space: pre-wrap; overflow-wrap: anywhere;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--ui-radius-row);
    padding: 7px 10px;
    /* Every historical note is a document to READ (board #43: "所有的历史
       消息都可以手动滑动选择"): explicit opt-out of the shell's global
       user-select:none, with the text cursor saying so. */
    user-select: text; -webkit-user-select: text; cursor: text;
    /* The box HUGS its content — a one-word note is a small chip, not a
       full-width band of blank (owner, 2026-08-29). */
    width: fit-content;
    max-width: 100%;
    box-sizing: border-box;
  }
  /* The send button rides the LAST line as the box grows (board #28) —
     flex-end, not center: centered, a five-line note strands the button in
     the middle of the text block. At one line the two are the same place. */
  .note-add { display: flex; gap: 6px; align-items: flex-end; }
  /* The + and the staged chips under an editor (board #329: the composer's
     atoms, nothing new); saved images use the feed's .shots strip. */
  .attach-line { display: flex; align-items: flex-start; gap: 6px; flex-wrap: wrap; }
  .shots { display: flex; flex: none; flex-direction: column; gap: 6px; margin-top: 6px; border-radius: var(--ui-radius-control); overflow: hidden; }
  /* The create form's title: a textarea so it can WRAP as it grows (autoGrow),
     but dressed exactly like the input it replaces — one line at rest, no
     manual resize handle, and no flex stretch in the column layout. */
  .n-title.one-line { flex: none; resize: none; overflow: hidden; }
  /* The note reply is the same species (board #28): soft wrap in the visible
     width, autoGrow raises it, no scrollbar flash while it measures. */
  .note-input { resize: none; overflow: hidden; }
  /* The create form's body: takes the height the column has left and scrolls
     INSIDE itself (owner, 2026-08-29: "下边区域大一点 上下撑满 可以内部滚动"). */
  .d-body-edit.fill { flex: 1; min-height: 140px; overflow-y: auto; resize: none; }
  .note-input, .n-title {
    flex: 1;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--ui-radius-control);
    color: var(--text);
    font-size: var(--fs-ui);
    padding: 7px 10px;
    font-family: inherit;
  }
  .note-input:focus, .n-title:focus { outline: none; border-color: var(--accent-line); }
</style>
