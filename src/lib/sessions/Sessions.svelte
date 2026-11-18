<script lang="ts">
  import { onDestroy } from 'svelte';
  import { useServerRuntime } from '../app/server-context.ts';
  import type { TmuxSession, TmuxPane } from '../core/ws.ts';
  import type { SessionsUnion, SessionPick } from '../app/sessions-union.svelte.ts';
  import type { PaneRef } from '../app/refs.ts';
  import { clockKey, type ProjectClock, type TermRow } from './terminal-merge.ts';
  import { projectAgeLabel } from '../projects/projects.ts';
  import ServerTag from '../ui/ServerTag.svelte';
  import Icon from '../ui/Icon.svelte';
  import SideHead from '../ui/SideHead.svelte';
  import { scrollFade } from '../core/scrollFade.ts';
  import { poll, single } from '../core/poll.ts';
  import AgentChip from '../ui/AgentChip.svelte';
  import Projects from '../projects/Projects.svelte';
  import CreateProjectDialog from '../projects/CreateProjectDialog.svelte';
  import { t } from '../core/i18n.svelte.ts';
  import ConfirmDialog from '../ui/ConfirmDialog.svelte';
  import ContextMenu from '../ui/ContextMenu.svelte';
  import { longpress } from '../ui/longpress.ts';
  import { hoverInfo, infoPress, touchInfo } from '../ui/hover.ts';
  import type { HoverInfo, HoverLine } from '../ui/hover.svelte.ts';
  import { flip } from 'svelte/animate';
  import { moveMs } from '../ui/motion.ts';
  import ScopeNote, { type ScopeNoteSpec } from '../app/ScopeNote.svelte';
  import { sessionHasAgent, paneAgent, AGENTS } from '../core/agents.ts';
  import { watchLabels } from '../hub/session-labels.svelte.ts';
  import { paneMatches as searchMatches } from './session-search.ts';
  import { NO_LABELS } from '../hub/names.ts';
  // `onPick` lets the host close its slide-over after a choice — this list is
  // Terminal's sidebar now, not a page that navigates away by itself.
  // `chips`: the MRU quick-switch strip at the top. It earns its place when
  // this list is the whole page, and it is pure duplication when the list is
  // Terminal's sidebar — the terminal already has a window bar, and the rows
  // are right below (owner: "左侧侧边栏不要显示" that bar). Search moves to
  // the bottom bar in that mode rather than being lost with the row.
  /** `union` (board #335 ③c-3): App's one sessions union source and the
   * included servers. This page publishes its own list there and lists every
   * OTHER included server's sessions below its own, tagged, as a selector:
   * picking one is the host's (`onPickServer`: focus that server, open the
   * pane there). Null: this server's list alone (Single). */
  let { openTerminal: openTerminalRaw, activeTarget = '', visible = false, onPick = null, onGoBack = null, chips = true,
    union = null, onPickServer = null, foreignInline = false, foreignProjects = null, scopeNote = null }: {
    openTerminal: (session: string, target: string, command?: string) => void;
    activeTarget?: string;
    visible?: boolean;
    onPick?: (() => void) | null;
    onGoBack?: ((fn: () => boolean) => void) | null;
    chips?: boolean;
    union?: { source: SessionsUnion; included: readonly { id: string; name: string }[] } | null;
    onPickServer?: ((ref: PaneRef) => void) | null;
    /** Where the foreign rows go (#357, owner 2026-10-13: "在 Terminal 页面…都
     * 没有整合…所有项目"). The host says when this list is the PHONE's picker
     * sheet (the same condition as `.side-sheet`): a sheet the person rarely
     * scrolls to the bottom of, so the other servers' sessions are IN the main
     * list — right under this server's projects, tagged — one union list, no
     * separate section. The desktop sidebar keeps its "Other servers" group:
     * there the column is tall enough to read whole, and the grouping tells
     * the two apart at a glance (③c-3). */
    foreignInline?: boolean;
    /** The host's project rows by `clockKey(serverId, session)`: a foreign row
     * shows the NAME of the declared project its session belongs to (#357),
     * and the row's activity CLOCK is what places it among this server's
     * rows (#371) — the same comparator the Hub's merged list uses. */
    foreignProjects?: ReadonlyMap<string, ProjectClock> | null;
    /** Single with more servers saved (#364): the sidebar's foot row naming
     * the server shown. The page dialect (`chips`) has no sidebar foot. */
    scopeNote?: ScopeNoteSpec | null;
  } = $props();
  // This server's RPCs, read once at init (board #335 ②b): the subtree's
  // provider decides which server that is, never a module-level default.
  const runtime = useServerRuntime();
  if (!runtime) throw new Error('Sessions needs a server scope');
  const { api, id: serverId } = runtime;
  const openTerminal = (session: string, target: string, command = '') => {
    openTerminalRaw(session, target, command);
    onPick?.();
  };

  const isMobile = 'ontouchstart' in window || navigator.maxTouchPoints > 0;

  // ─── State ─────────────────────────────────────────────
  let sessions = $state<TmuxSession[]>([]);
  let panes = $state<Record<string, TmuxPane[]>>({});
  let expanded = $state<Record<string, boolean>>({}); // manually opened in multi-window view
  let error = $state('');
  let query = $state('');
  let searchOpen = $state(false);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let sessionsEl: HTMLElement | undefined;

  // New session form
  let showNew = $state(false);
  let createEl = $state<{ goBack: () => boolean } | null>(null);

  // Folder picker (inside new form)

  // Confirm-to-kill gates
  /** The destructive action awaiting confirmation. `target` is a session name
   * for 'session' and "session:window" for 'window'. */
  let pendingKill = $state<{ kind: 'session' | 'window'; target: string } | null>(null);
  let killError = $state('');
  let viewEpoch = 0;
  function askKill(kind: 'session' | 'window', target: string) {
    if (pendingKill || killing) return;
    killError = '';
    pendingKill = { kind, target };
  }
  // Board #77 (owner, 2026-09-02: "像关闭之类的应该是点击后才有进一步操作"): the
  // destructive verb is no longer a trash icon sitting on every row — a quiet ⋯
  // (and right-click / long-press on the row) opens the ONE context menu, and
  // Kill still goes through the confirmation above. Same dialect as the
  // Projects rows beside these.
  let ctxAt = $state<{ x: number; y: number } | null>(null);
  let ctxWho = $state('');
  let ctxInfo = $state<import('../ui/hover.svelte.ts').HoverInfo | null>(null);
  let ctxItems = $state<{ label: string; icon?: string; danger?: boolean; onselect: () => void }[]>([]);
  const closeCtx = () => { ctxAt = null; ctxItems = []; ctxInfo = null; };
  const pointOf = (e: MouseEvent) => ({ x: e.clientX ?? 0, y: e.clientY ?? 0 });
  function openSessionMenu(at: { x: number; y: number }, s: TmuxSession) {
    ctxWho = s.name;
    ctxItems = [{ label: t('confirmKillSessionAction'), icon: 'stop', danger: true, onselect: () => askKill('session', s.name) }];
    ctxInfo = touchInfo(() => sessionInfo(s)); // board #125: a finger's menu carries the card
    ctxAt = at;
  }
  function openWindowMenu(at: { x: number; y: number }, s: TmuxSession, p: TmuxPane) {
    ctxWho = `${s.name}:${p.window}`;
    ctxItems = [{ label: t('confirmKillWindowAction'), icon: 'x', danger: true, onselect: () => askKill('window', `${s.name}:${p.window}`) }];
    ctxInfo = null;
    ctxAt = at;
  }
  let killing = $state(false);
  let projectsGoBack = $state<(() => boolean) | null>(null);
  function goBack() {
    // The New Project dialog is MODAL, so it is the top layer whatever else
    // is open behind it, and it peels its own steps first (the folder picker,
    // a new-folder field) before it closes — the same order its Escape takes
    // (#317 review P1-a: the phone's Back did not reach it at all, so from
    // Terminal there was no way back out of it).
    if (showNew) {
      if (!createEl?.goBack()) showNew = false;
      return true;
    }
    if (pendingKill) {
      if (!killing) { pendingKill = null; killError = ''; }
      return true;
    }
    return projectsGoBack?.() ?? false;
  }
  $effect(() => {
    const register = onGoBack;
    if (!register) return;
    register(goBack);
    return () => register(() => false);
  });

  let refreshing = $state(false);

  // ─── Helpers ───────────────────────────────────────────
  const AGENT_BY_TAG = new Map(AGENTS.map(a => [a.tag, a] as const));
  function aiIcon(tag: string) { return AGENT_BY_TAG.get(tag)?.icon || ''; }
  function sessionAgents(sessionName: string) {
    const counts = new Map<string, number>();
    for (const pane of panes[sessionName] || []) {
      const agent = paneAgent(pane);
      if (agent) counts.set(agent.tag, (counts.get(agent.tag) || 0) + 1);
    }
    // Keep the global AGENTS order stable instead of letting pane/window order
    // reshuffle icons whenever tmux adds or removes a window.
    return AGENTS
      .filter(agent => counts.has(agent.tag))
      .map(agent => ({ agent, count: counts.get(agent.tag)! }));
  }
  function relTime(unixSec: number | undefined) {
    if (!unixSec) return '';
    const d = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
    if (d < 45) return t('justNow');
    if (d < 3600) return `${Math.round(d / 60)}${t('minAbbr')}`;
    if (d < 86400) return `${Math.round(d / 3600)}${t('hourAbbr')}`;
    if (d < 86400 * 7) return `${Math.round(d / 86400)}${t('dayAbbr')}`;
    const date = new Date(unixSec * 1000);
    return `${date.getMonth() + 1}/${date.getDate()}`;
  }
  // Summary derived from panes of a session — the "what is this session"
  // one-liner. Picks the most informative signal:
  //   attached pane > first pane with AI tag > first pane.
  function sessionSummary(s: TmuxSession) {
    const ps = panes[s.name];
    if (!ps || !ps.length) return { ai: '', cmd: '', agents: [] };
    // Prefer pane that matches activeTarget; else first with AI tag; else first.
    const act = ps.find(p => activeTarget === `${p.session}:${p.window}.${p.pane}`);
    const tagged = ps.find(p => paneAgent(p));
    const p = (act || tagged || ps[0])!; // ps checked non-empty above
    // Detect on the full pane signal (command + title + child argv). The
    // session row's big icon comes from this — title-only matching missed
    // interpreter-launched agents (codex = "node", claude = "2.1.141").
    return {
      ai: paneAgent(p)?.tag || '',
      cmd: p.current_command || '',
      agents: sessionAgents(s.name),
    };
  }

  // The hover card's facts (motion.md principle 16), through the row's OWN
  // formatters — relTime for both ages, sessionSummary for the command — never
  // a second one. `created` carries tmux's session_activity (tmux.rs), so it
  // is labelled as the last activity, not the birth.
  function sessionInfo(s: TmuxSession): HoverInfo {
    const sum = sessionSummary(s);
    const activity = Number(s.created);
    const lines: HoverLine[] = [
      { label: t('hoverWindows'), value: String(s.windows) },
      { label: t('hoverState'), value: s.attached ? t('hoverAttached') : t('hoverDetached'), tone: s.attached ? 'accent' : undefined },
    ];
    if (activity) lines.push({ label: t('hoverActivity'), value: relTime(activity) });
    if (s.last_opened) lines.push({ label: t('hoverLastOpened'), value: relTime(s.last_opened) });
    if (sum.cmd) lines.push({ label: t('hoverCommand'), value: sum.cmd });
    return { title: s.name, lines };
  }
  function paneInfo(p: TmuxPane): HoverInfo {
    const lines: HoverLine[] = [
      { label: t('hoverCommand'), value: p.child_cmd || p.current_command },
      { label: t('size'), value: `${p.width}×${p.height}` },
    ];
    if (p.pane_title && p.pane_title !== p.current_command) lines.push({ label: t('hoverTitle'), value: p.pane_title });
    if (p.current_path) lines.push({ label: t('path'), value: p.current_path });
    return { title: `${p.session}:${p.window}.${p.pane}`, lines };
  }

  // ─── Data loading ──────────────────────────────────────
  // Shown: load on show, as always (this page has no poll of its own while
  // shown — the terminal's subscription and the person's refresh drive it).
  $effect(() => {
    if (visible) void refresh();
    return () => {
      viewEpoch++;
      pendingKill = null; killing = false; killError = '';
      closeCtx();
    };
  });
  // ③c-3 / P1-C4: a HIDDEN member in a union keeps its list CURRENT for the
  // selector — the same 20 s list cadence the Hub keeps for its project list
  // (D4: list only, nothing of a pane), one `list_sessions_with_panes` per
  // tick; stopped the moment it is shown (the show path owns it then), out
  // of the union, or its tree goes (the effect's cleanup is the leave).
  $effect(() => {
    if (visible || !union) return;
    return poll(refresh.tick, 20000, { now: true });
  });

  // After a reconnect, the cached sessions/panes likely went stale (process
  // exited, new windows, …). Re-pull when we hear the app's reconnect-success
  // event — shown, or hidden in a union (its published slice is read by the
  // focus); a hidden Single page gets its refresh the next time it shows.
  $effect(() => {
    // Only for THIS list's server (board #335 ②b-4).
    const onReconn = (e: Event) => { if ((e as CustomEvent).detail?.serverId === serverId && (visible || union)) refresh(); };
    window.addEventListener('ws-reconnected', onReconn);
    return () => window.removeEventListener('ws-reconnected', onReconn);
  });

  // One read in flight (core/poll.ts, #444): the hidden member's ticks, the
  // show, a reconnect and a refresh after an action share it.
  const refresh = single(readSessions);
  onDestroy(() => refresh.dispose());
  async function readSessions(generation = viewEpoch) {
    try {
      // Single round-trip: server returns sessions[] + panes[] (across all
      // sessions). We group panes by session_name client-side to populate
      // the same shape the rest of the page expects.
      const { sessions: list, panes: allPanes } = await api.listSessionsWithPanes();
      if (generation !== viewEpoch) return;
      const activeSession = activeTarget.split(':')[0];
      sessions = list.sort((a, b) => {
        if (a.name === activeSession) return -1;
        if (b.name === activeSession) return 1;
        const la = a.last_opened || 0, lb = b.last_opened || 0;
        if (la !== lb) return lb - la;
        return 0;
      });
      const grouped: Record<string, TmuxPane[]> = {};
      for (const p of allPanes) {
        (grouped[p.session] ||= []).push(p);
      }
      panes = grouped;
      error = '';
      listReady = true;
      publish();
    } catch (e) {
      if (generation === viewEpoch) error = (e as Error).message;
    }
  }

  /** What the union selector needs of this server's sessions (③c-3). */
  function publish() {
    if (!union) return;
    const picks: SessionPick[] = sessions.map((s) => {
      const p = (panes[s.name] || [])[0];
      return { name: s.name, windows: s.windows, attached: !!s.attached, target: p ? `${p.session}:${p.window}.${p.pane}` : '' };
    });
    union.source.publish(runtime!, serverId, picks);
  }
  $effect(() => () => { union?.source.withdraw(runtime!); });
  /** The other included servers' sessions, tagged, and who has not answered. */
  const foreign = $derived(union ? union.source.rows(union.included, serverId) : null);
  const foreignClock = (serverId: string, session: string) => foreignProjects?.get(clockKey(serverId, session)) ?? null;
  const foreignName = (r: { serverId: string; item: { name: string } }) => foreignClock(r.serverId, r.item.name)?.name || r.item.name;


  async function doRefresh() {
    refreshing = true;
    await refresh();
    setTimeout(() => refreshing = false, 600);
  }

  // ─── Open / navigation ────────────────────────────────
  // Single-click entry: open the session at its "primary" pane.
  // Multi-window sessions toggle expansion so user can choose.
  function activateSession(s: TmuxSession) {
    const ps = panes[s.name] || [];
    if (s.windows > 1 && ps.length > 1) {
      expanded[s.name] = !expanded[s.name];
      return;
    }
    const p = ps[0];
    if (!p) return;
    openTerminal(s.name, `${p.session}:${p.window}.${p.pane}`);
  }
  // Chip click is always a direct-open, even for multi-window sessions.
  // The chip is an MRU fast-switch surface — toggling a row's expansion
  // elsewhere on the page would leave the user wondering what happened.
  // We pick the most-informative pane: first AI pane, else first pane.
  function chipOpen(s: TmuxSession) {
    // If this chip represents the currently-active session, return to the
    // exact pane the user was viewing (not whichever AI pane the summary
    // picked). Tapping the active chip = "go back to Terminal".
    if (activeTarget.startsWith(s.name + ':')) {
      const parts = activeTarget.split(':')[1]?.split('.') || [];
      const win = parseInt(parts[0] ?? '', 10);
      const pane = parseInt(parts[1] ?? '', 10);
      const ps = panes[s.name] || [];
      const p = ps.find(x => x.window === win && x.pane === pane) || ps[0];
      if (!p) return;
      openTerminal(s.name, activeTarget);
      return;
    }
    const ps = panes[s.name] || [];
    const aiPane = ps.find(p => paneAgent(p));
    const p = aiPane || ps[0];
    if (!p) return;
    openTerminal(s.name, `${p.session}:${p.window}.${p.pane}`);
  }
  function openPane(s: TmuxSession, p: TmuxPane) {
    openTerminal(s.name, `${p.session}:${p.window}.${p.pane}`);
  }

  // ─── Kill, behind the app's confirmation ─────────────
  // It used to be tap-to-confirm: the button re-labelled itself for 3 seconds
  // and a second tap did the deed. That is a different interaction from every
  // other destructive verb in the app, it says nothing about what is lost, and
  // on a phone the 3s window is easy to hit by accident (owner audit,
  // 2026-08-19).
  async function runPendingKill() {
    if (!pendingKill || killing) return;
    const act = pendingKill;
    const generation = viewEpoch;
    killing = true;
    killError = '';
    try {
      if (act.kind === 'session') await api.killSession(act.target);
      else await api.killWindow(act.target);
    } catch (err) {
      if (generation === viewEpoch && pendingKill === act) killError = (err as Error).message || String(err);
      return;
    } finally {
      if (generation === viewEpoch && pendingKill === act) killing = false;
    }
    if (generation !== viewEpoch || pendingKill !== act) return;
    // The mutation is complete. A failed read must not offer another kill.
    pendingKill = null;
    await refresh();
  }

  // ─── Create session ───────────────────────────────────
  // Creating a workspace is ONE action: declare the project, then project it
  // onto tmux. `new_session` is no longer called from here — a session that is
  // not a project would just get auto-tracked seconds later, so there is no
  // point in a second, weaker way to make one. The agent preset becomes the
  // project's first window, which means it also relaunches (and resumes) on
  // every later `up`.



  // ─── Derived: filtered + MRU chips ────────────────────
  // MRU chips: up to N AI sessions (Kiro/Claude/…) by last_opened,
  // INCLUDING the currently-active one — the active session is pinned
  // first and highlighted so the user can see "I am here". Tapping it
  // returns to the Terminal view. AI-only filter: plain zsh/node/vim
  // sessions clutter the fast-switch surface and are still reachable
  // via the search bar or the full list.
  const MRU_CHIP_MAX = 5;
  let mruChips = $derived.by(() => {
    const activeName = activeTarget.split(':')[0];
    const eligible = sessions.filter(s =>
      sessionHasAgent(panes[s.name]) &&
      (s.name === activeName || s.last_opened)
    );
    const active = eligible.find(s => s.name === activeName);
    const rest = eligible
      .filter(s => s.name !== activeName)
      .slice(0, MRU_CHIP_MAX - (active ? 1 : 0));
    return active ? [active, ...rest] : rest;
  });

  // Filter list by query. Matches against: session name, window name and
  // its agent label (#91), current_command, current_path, AI tag.
  // Case-insensitive.
  function sessionMatches(s: TmuxSession, q: string) {
    if (!q) return true;
    const ql = q.toLowerCase();
    if (s.name.toLowerCase().includes(ql)) return true;
    const ps = panes[s.name] || [];
    return ps.some(p => paneMatches(p, q));
  }
  // Board #91 (S1): a renamed agent is found by its label too, by the one
  // reading (names.ts); nothing shown changes.
  const labels = runtime ? watchLabels(runtime) : null;
  function paneMatches(p: TmuxPane, q: string) {
    return searchMatches(p, q, labels?.names(p.session) ?? NO_LABELS, paneAgent(p)?.tag || '');
  }
  // Sessions that a project already declares are shown by the Projects section
  // above, with their windows and their up/down control. Repeating them here
  // would mean one session living in two places — exactly the duplication the
  // Projects section exists to remove.
  //
  // Every session becomes a project on its own now (the server auto-tracks
  // anything older than two minutes), so what is left in this list is the
  // short-lived and the deliberately untracked: a session you just made outside
  // the app, and any project you removed from the list on purpose.
  let trackedSessions = $state<string[]>([]);
  let reloadProjects = $state<(() => Promise<void>) | null>(null);
  /** Does the Projects section above have anything to show? Its rows are the
   *  reason "no sessions" must stay quiet: with them listed, the column is
   *  not empty and the message contradicts what is on screen. */
  let hasProjects = $derived(trackedSessions.length > 0);
  // Board #164 (ruling 2 addendum b): the head's + is offered where a create was offered before:
  // once Projects has answered, on a server that has project support (a list that failed to read
  // still offers it, as the empty state's row did). Before the first answer, and on a server
  // without projects, the head is the title alone.
  let canCreate = $state(false);
  /** "Empty" and "untracked" are VERDICTS, not defaults (same rule as the
   *  Hub's roomReady; owner, 2026-08-25: "不同页面切换会不会有类似的这种问
   *  题"). Before the first refresh answers, sessions=[] means "not asked
   *  yet" and must not read as "No sessions"; before Projects reports
   *  onTracked once, every tracked session would render in the flat
   *  "Sessions" group and visibly migrate a beat later. */
  let listReady = $state(false);
  let trackedReady = $state(false);

  let filtered = $derived(
    sessions.filter(s => sessionMatches(s, query) && !trackedSessions.includes(s.name)),
  );

  // Auto-expand during search so panes matching the query are visible.
  let isSearching = $derived(!!query.trim());

  /** The phone's Aggregate list (#371): ONE list, so THIS server's untracked
   * live sessions are placed by `Projects` in the same merge as its project
   * rows and the other servers' sessions (live, unclocked, tagged), and the
   * SESSIONS group below stays empty. Not while searching (the query is a
   * question about this server's own list) and not before Projects has said
   * which sessions it tracks (they would flash here and migrate). */
  const mergedList = $derived(foreignInline && !!union && !isSearching);
  const localRaw = $derived(mergedList && trackedReady ? filtered : []);

  // When the user opens the search box, focus the input (next microtask
  // so the input is rendered first).
  $effect(() => {
    if (searchOpen && searchInputEl) {
      setTimeout(() => searchInputEl?.focus(), 0);
    }
  });
  function closeSearch() {
    query = '';
    searchOpen = false;
  }

  function scrollIntoView(el: HTMLElement) {
    setTimeout(() => el.scrollIntoView({ behavior: 'smooth', block: 'end' }), 50);
  }

  // Svelte action: after the element mounts, scroll its horizontal content
  // to the right end so the most-informative tail of a long path is
  // visible without the user having to scroll. Re-runs when content changes.
  function scrollEndIntoView(el: HTMLElement) {
    const update = () => { if (el) el.scrollLeft = el.scrollWidth; };
    update();
    return { update };
  }
</script>

<div class="sessions" class:sidebar-mode={!chips} class:searching={!chips && searchOpen} bind:this={sessionsEl}>
  <!--
    Top row: chip strip on the left, search button on the right.
    Tapping search swaps this row into full-width input mode; closing it
    restores chips. The chip strip itself already hides while searching,
    so there's no fight for horizontal space.
  -->
  {#if chips || searchOpen}
  <!-- Board #165: in the sidebar the search row, while open, is the sidebar's top row, so the
       shell's toggle joins IT (the one room rule, .side-toggle-row) and the head below is a plain
       section label; closed, the head joins it (#164). One joined row in every state. -->
  <div class="top-row" class:side-toggle-row={!chips}>
    {#if searchOpen}
      <div class="search-bar appear">
        <span class="search-glyph"><Icon name="search" size={14} /></span>
        <input
          class="config-input"
          bind:this={searchInputEl}
          type="text"
          bind:value={query}
          placeholder={t('searchSessions')}
          autocapitalize="off"
          autocomplete="off"
          spellcheck="false"
          onkeydown={(e) => { if (e.key === 'Escape') closeSearch(); }}
        />
        <button class="icon-btn" onclick={closeSearch} aria-label="Close search">
          <Icon name="x" size={12} />
        </button>
      </div>
    {:else}
      {#if mruChips.length > 0}
        <div class="chips-row">
          {#each mruChips as s (s.name)}
            {@const sum = sessionSummary(s)}
            {@const isActive = activeTarget.startsWith(s.name + ':')}
            <!-- Keyed + flipped (motion.md): an opened session moves to the
                 front of the strip instead of every chip repainting. -->
            <div class="mru-chip appear" animate:flip={{ duration: moveMs() }}>
              <AgentChip
                agent={AGENT_BY_TAG.get(sum.ai)}
                agents={sum.agents}
                label={s.name}
                variant={isActive ? 'active' : 'default'}
                onclick={() => chipOpen(s)}
              />
            </div>
          {/each}
        </div>
      {:else}
        <!-- Keep the row's height stable when there are no chips. Uses its own
             modifier (NOT `empty`, which is the tall centered "no matches"
             message style and would add 32px padding here). -->
        <div class="chips-row chips-empty"></div>
      {/if}
      <button
        class="icon-btn search-btn"
        onclick={() => (searchOpen = true)}
        aria-label={t('searchSessions')}
      >
        <Icon name="search" size={14} />
      </button>
    {/if}
  </div>
  {/if}

  <div class="content subtle-scroll" use:scrollFade>
    <!-- The sidebar's head (board #164): the scroller's direct child, so it stays at the top while
         the list scrolls, in EVERY state of the sidebar (no projects, only sessions, only another
         server's rows, the first load), as Chat's: the shell's toggle stands over it in all of them.
         Its + is the one create command (the empty state's labelled row went with #164). -->
    {#if !chips}<SideHead title={t('projects')} oncreate={canCreate ? () => showNew = true : null} createLabel={t('projectNew')} joined={!searchOpen} />{/if}
    {#if error}
      <div class="error">{error}</div>
    {/if}

  <!-- Session row template. Rows keep a short cmd/AI marker, but NOT the cwd
       path — in the cramped row it was squeezed to the point of being
       unreadable. The full path lives on the window rows below
       (right-aligned, scrollable). -->
  {#snippet sessionItem(s: TmuxSession, tag: string | null = null, live = false)}
    {@const sum = sessionSummary(s)}
    {@const isActive = activeTarget.startsWith(s.name + ':')}
    {@const isExpanded = (isSearching && s.windows > 1) || expanded[s.name]}
    {@const ps = panes[s.name] || []}
    {@const visiblePanes = isSearching ? ps.filter(p => paneMatches(p, query)) : ps}
    <div class="session" class:active={isActive}>
      <div
        class="session-row"
        role="button"
        tabindex="0"
        onclick={() => activateSession(s)}
        onkeydown={(e) => e.key === 'Enter' && activateSession(s)}
        oncontextmenu={(e) => { e.preventDefault(); openSessionMenu(pointOf(e), s); }}
        use:longpress={{ onlongpress: (pt) => { openSessionMenu(pt, s); } }}
        use:hoverInfo={() => sessionInfo(s)}
      >
        <!-- `live`: in the merged list (#371) every row's dot says LIVE, so a bare
             session wears the green a live project and a foreign session wear,
             not the attached/detached split of the SESSIONS group. -->
        <span class="dot" class:attached={live || s.attached}></span>
        <span class="name">{s.name}</span>
        <span class="meta">
            {#if sum.agents.length}
              <span class="session-agents" aria-label={sum.agents.map(item => `${item.agent.tag}${item.count > 1 ? ` ×${item.count}` : ''}`).join(', ')}>
                {#each sum.agents as item (item.agent.tag)}
                  <span class="session-agent-icon">
                    <img class="ai-icon" src={item.agent.icon} alt={item.agent.tag} />
                    {#if item.count > 1}<span class="agent-count">×{item.count}</span>{/if}
                  </span>
                {/each}
              </span>
            {:else if sum.cmd}
              <span class="cmd">{sum.cmd}</span>
            {/if}
        </span>
        <span class="trailing">
          {#if s.last_opened}
            <span class="ago">{relTime(s.last_opened)}</span>
          {/if}
          {#if s.windows > 1}
            <span class="w-badge">{s.windows}w</span>
          {/if}
          <button
            class="kill"
            onclick={(e) => { e.stopPropagation(); const r = e.currentTarget.getBoundingClientRect(); openSessionMenu({ x: r.right, y: r.bottom }, s); }}
            aria-label={t('hubProjectMenu')}
          >
            <Icon name="dots" size={13} />
          </button>
        </span>
      </div>
      {#if tag}
        <!-- Aggregate (#371): which server this bare session is on, in the
             atom the other rows wear, under the name. -->
        <div class="session-tag"><span class="p-source"><ServerTag name={tag} /></span></div>
      {/if}

      {#if isExpanded && visiblePanes.length}
        <div class="pane-list appear-rise">
          {#each visiblePanes as p}
            {@const pAi = paneAgent(p)?.tag || ''}
            {@const isPaneActive = activeTarget === `${p.session}:${p.window}.${p.pane}`}
            <div class="pane-row" class:active-pane={isPaneActive}>
              <button class="pane" onclick={() => openPane(s, p)} use:hoverInfo={() => paneInfo(p)} use:infoPress={() => paneInfo(p)}>
                <span class="pane-id">{p.window}.{p.pane}</span>
                <span class="pane-cmd">{p.current_command}</span>
                {#if p.current_path}
                  <span class="pane-cwd" use:scrollEndIntoView>{p.current_path}</span>
                {/if}
                {#if pAi}
                  <img class="pane-ai-icon" src={aiIcon(pAi)} alt={pAi} />
                {/if}
              </button>
              <button
                class="pane-kill"
                onclick={(e) => { e.stopPropagation(); const r = e.currentTarget.getBoundingClientRect(); openWindowMenu({ x: r.right, y: r.bottom }, s, p); }}
                aria-label={t('hubProjectMenu')}
              >
                <Icon name="dots" size={12} />
              </button>
            </div>
          {/each}
          <button class="pane-add" onclick={async () => {
            try {
              await api.newWindow(s.name);
              const ps2 = await api.listPanes(s.name);
              panes[s.name] = ps2;
              const p = ps2[ps2.length - 1];
              if (p) openTerminal(s.name, `${p.session}:${p.window}.${p.pane}`);
            } catch (e) { error = (e as Error).message; }
          }}>
            <Icon name="plus" size={12} /> {t('window')}
          </button>
        </div>
      {/if}
    </div>
  {/snippet}

  <!-- Session list. -->
  <div class="list">
    <!-- #357 (phone): every OTHER included server's sessions, IN the main
         list — the sidebar row dress, the tag on its own second line (#360).
         The same selector rows as the desktop's group below: pick = focus that
         server + open the pane there (③c-3). #371: they are drawn by
         `Projects`, INTERLEAVED with this server's rows by the one comparator
         (`terminal-merge.ts`); under the list they sat past the fold of a long
         one and the sheet read as Single while Chat's sidebar did not. Only a
         server that has not published is named HERE, above the list: a status,
         not a row to be ranked. Not searched. -->
    {#if foreignInline && foreign && !isSearching}
      {#each (union?.included ?? []).filter((s) => foreign.missing.includes(s.id)) as m (m.id)}
        <div class="side-row proj-row missing" role="note">
          <span class="dot off"></span>
          <span class="p-main"><span class="p-top"><span class="p-name">{m.name}</span><span class="side-age">{t('hubUnionMissing')}</span></span></span>
        </div>
      {/each}
    {/if}
    {#snippet localSessionRowView(r: TermRow)}
      {#if r.item.kind === 'session'}{@render sessionItem(r.item.session, r.item.tag, true)}{/if}
    {/snippet}
    {#snippet foreignRowView(r: TermRow)}
      {#if r.item.kind === 'foreign'}
        {@const f = r.item}
        <button class="side-row proj-row foreign" data-server={r.serverId} onclick={() => { onPickServer?.(f.ref); onPick?.(); }}>
          <!-- A running session is a LIVE row: the same green dot a live project
               wears in this list (#371). `attached` is this page's own class for
               the sidebar's live dot (`.sidebar-mode .dot.attached`), not the
               attached/detached split: every foreign row is a running one. -->
          <span class="dot attached"></span>
          <span class="p-main">
            <span class="p-top">
              <span class="p-name">{f.name}</span>
              <!-- The slot every row in this list uses for its AGE (#371): the Hub
                   row's own label (the same formatter and clock the Hub shows),
                   or nothing when the host has no project row. It used to be the
                   WINDOW COUNT, "2w", which in a column of ages reads as weeks. -->
              {#if f.clocked}<span class="side-age">{projectAgeLabel(f.row, f.talk)}</span>{/if}
            </span>
            {#if f.tag}<span class="p-source"><ServerTag name={f.tag} /></span>{/if}
          </span>
        </button>
      {/if}
    {/snippet}
    <!-- Declarative projects sit above the raw session list: a project is the
         thing you keep, a session is only its current projection. The section
         hides itself on a server without project support. -->
    <Projects
      {visible}
      {openTerminal}
      {panes}
      dense={!chips}
      {activeTarget}
      onGoBack={(fn) => projectsGoBack = fn}
      onTracked={(names, supported) => { trackedSessions = names; trackedReady = true; canCreate = supported; }}
      onReady={(reload) => reloadProjects = reload}
      foreign={foreignInline && foreign && !isSearching && union ? { rows: foreign.rows, order: union.included.map((s) => s.id), clock: foreignClock } : null}
      foreignRow={foreignRowView}
      localSessions={localRaw} sessionRow={localSessionRowView} />
    <!-- The FIRST load unfolds (motion.md principle 15): until the list has
         answered once, four rows of the coming shape shimmer here — invisible
         for 150ms, so a fast answer never flashes them — and when the rows
         land they rise in staggered. listReady is the first-fill gate: the
         periodic refresh keeps the keyed rows' nodes, so nothing replays. -->
    {#if !listReady}
      <div class="skel-wrap skel-rows" aria-hidden="true">
        {#each { length: 4 } as _}<div class="skel skel-row"></div>{/each}
      </div>
    {/if}
    <!-- The untracked list waits for Projects to report once: before that,
         every TRACKED session would render here as "untracked" and visibly
         migrate up a beat later (same disease as the Hub's empty-room flash;
         owner, 2026-08-25). -->
    {#if trackedReady}
    <div class="rows" class:reveal={listReady}>
    <!-- One header per group is the sidebar rule (ui-unification: "every
         sidebar speaks the same language"): the flat list showed bare rows
         under the PROJECTS header, so the sessions looked like more projects.
         Page mode keeps the flat list headerless — there the page title
         already says what it is. -->
    {#if !chips && filtered.length > 0 && !mergedList}
      <div class="group-label" class:side-h={!chips}>
        <Icon name="terminal" size={12} />
        {t('groupSessions')}
      </div>
    {/if}
    <!-- A row that changes rank (an activation re-sorts by recency) MOVES
         there (motion.md, animate:flip on the each's one child). -->
    {#each (mergedList ? [] : filtered) as s (s.name)}
      <div animate:flip={{ duration: moveMs() }}>{@render sessionItem(s)}</div>
    {/each}

    <!-- "No sessions" is about the UNTRACKED list only. With projects above it
         (every session is a project now) the column is not empty at all, and
         saying so next to four listed rows read as a bug. Searching still
         reports a miss, because then the user asked a question. Both claims
         wait for the FIRST answers (listReady/trackedReady): "not asked yet"
         must never read as "there is nothing". -->
    {#if listReady && filtered.length === 0 && (isSearching || !hasProjects)}
      <div class="empty">
        {#if isSearching}
          {t('noMatches')} "<span class="empty-q">{query}</span>"
        {:else}
          <!-- With another server's sessions listed beside this one (#357), "No
               sessions" above a B row would be false: the claim is about THIS
               server. Search stays this server's, so a miss is unchanged. -->
          {foreign && foreign.rows.length ? t('noSessionsHere') : t('noSessions')}
        {/if}
      </div>
    {/if}
    </div>
    {/if}
    <!-- ③c-3: every OTHER included server's sessions, a SELECTOR (D3): a
         row focuses that server and opens the pane there; the panes, kill
         and search above stay this server's. Not searched: the query is a
         question about this server's list. OUTSIDE this server's first-answer
         gate (P1-C4): another server's published list does not wait for this
         server's Projects to report. -->
    {#if !foreignInline && foreign && !isSearching && (foreign.rows.length || foreign.missing.length)}
    <div class="rows foreign-rows">
      <div class="group-label" class:side-h={!chips}>
        <Icon name="swap-h" size={12} />
        {t('groupOtherServers')}
      </div>
      {#each foreign.rows as r (r.key)}
        <div class="session foreign" data-server={r.serverId}>
          <div class="session-row" role="button" tabindex="0"
            onclick={() => { onPickServer?.(r.ref); onPick?.(); }}
            onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onPickServer?.(r.ref); onPick?.(); } }}>
            <span class="dot" class:attached={r.item.attached}></span>
            <span class="name">{foreignName(r)}</span>
            <ServerTag name={r.tag} />
            <span class="trailing">{#if r.item.windows > 1}<span class="w-badge">{r.item.windows}w</span>{/if}</span>
          </div>
        </div>
      {/each}
      {#each (union?.included ?? []).filter((s) => foreign.missing.includes(s.id)) as m (m.id)}
        <div class="session foreign missing" role="note">
          <div class="session-row"><span class="dot"></span><span class="name">{m.name}</span><span class="trailing"><span class="ago">{t('hubUnionMissing')}</span></span></div>
        </div>
      {/each}
    </div>
    {/if}
    {#if !chips}<ScopeNote note={scopeNote} />{/if}
  </div>

  {#if showNew}
    <!-- The SAME New Project dialog the Chat sidebar opens (owner: the two
         used to look designed by different people — an inline form with its
         own second directory picker and raw backend presets vs the dialog).
         After creation, jump straight into the new session's first pane. -->
    <CreateProjectDialog bind:this={createEl} compact={isMobile}
      oncreated={async (proj: { id: string; session: string }) => {
        showNew = false;
        await reloadProjects?.();
        try {
          const ps = await api.listPanes(proj.session);
          const p = ps[0];
          if (p) {
            openTerminal(proj.session, `${p.session}:${p.window}.${p.pane}`);
          }
        } catch {}
        await refresh();
      }}
      oncancel={() => showNew = false} />
  {/if}

  <div class="bottom-bar">
    <!-- Page dialect only: in sidebar mode the create affordance is the
         head's + (SideHead), where Chat's sidebar puts it. What stays down
         here is the pair of list UTILITIES. -->
    {#if chips}
      <button class="new-btn" onclick={() => showNew = !showNew}>
        <Icon name="plus" size={16} /> {t('projectNew')}
      </button>
    {/if}
    {#if !chips}
      <button class="refresh-icon" onclick={() => (searchOpen = true)} aria-label={t('searchSessions')}>
        <Icon name="search" size={16} />
      </button>
    {/if}
    <button class="refresh-icon" class:spinning={refreshing} onclick={doRefresh} aria-label="Refresh">
      <Icon name="refresh" size={16} />
    </button>
  </div>
  </div>
</div>

<ContextMenu at={ctxAt} items={ctxItems} who={ctxWho} info={ctxInfo} oncancel={closeCtx} />

<ConfirmDialog open={!!pendingKill} busy={killing} compact={isMobile}
  title={pendingKill
    ? t(pendingKill.kind === 'session' ? 'confirmKillSessionTitle' : 'confirmKillWindowTitle')
        .replace('{name}', pendingKill.target)
    : ''}
  note={pendingKill ? t(pendingKill.kind === 'session' ? 'confirmKillSessionNote' : 'confirmKillWindowNote') : ''}
  confirmLabel={t(pendingKill?.kind === 'window' ? 'confirmKillWindowAction' : 'confirmKillSessionAction')}
  confirmIcon={pendingKill?.kind === 'window' ? 'x' : 'stop'} error={killError}
  onconfirm={runPendingKill}
  oncancel={() => { if (!killing) { pendingKill = null; killError = ''; } }} />

<style>
  .sessions {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    -webkit-overflow-scrolling: touch;
  }

  /* Scrollable content below the top bar. Padding/gap moved here so the
     top bar can span edge-to-edge at the page top (matching Terminal /
     Files top strips). */
  /* Sidebar mode (chips off) trades the page's generous padding for the
     sidebar's 8px gutter, so rows line up with the Chat sidebar's. */
  .sessions.sidebar-mode .content { padding: 8px 8px 10px; gap: 4px; }
  /* Board #165: the room rule's negative top margin absorbs an 8px inset above the joined row; the
     scroller's padding gives it to the head, this gives it to the search row (desktop shell only:
     the phone's sheet has no toggle and keeps its bar as it is). */
  :global(.with-rail) .sessions.sidebar-mode.searching { padding-top: var(--side-toggle-x); }
  .sessions.sidebar-mode .bottom-bar { background: none; }
  /* Rows speak Chat's dialect all the way down: 6px status dot (green when
     on, --text3 otherwise, no glow) and the 550 name weight of `.p-name` —
     the 7px accent-glow dot and 600 weight are the PAGE dialect. */
  .sessions.sidebar-mode .dot { width: 6px; height: 6px; }
  .sessions.sidebar-mode .dot.attached { background: var(--status-ok); box-shadow: none; }
  .sessions.sidebar-mode .name { font-weight: 550; }
  /* Section headers in the sidebar speak `.side-h` — the class is on the
     element (see the markup), so mono/10.5px/uppercase/1.4px/--text3 come
     from app.css and cannot drift. Leaving the group headers in the page's
     accent-bold dialect put two header styles in ONE column, which is the
     drift the shared vocabulary exists to prevent (owner, 2026-08-19). Only
     the sidebar's tighter gutter stays local; page mode keeps the accent
     headers. */
  /* No padding here: `.side-h` (app.css) owns the sidebar header's box as well
     as its type, and a scoped rule outranks it (0,2,0 vs 0,1,0). Overriding just
     the padding put this header 4px left of the rows it labels — and 4px left of
     Chat's identical header (owner, 2026-08-20: "chat 页面和 terminal 页面这里的
     projects 文字的位置不一样，样式好像不统一"). No count either: sidebar
     headers are the WORD alone, like Chat's (board #235). */
  /* The footer is two utilities, not a call to action: right-aligned so the
     create ROW above stays the only full-width affordance. */
  .sessions.sidebar-mode .bottom-bar { justify-content: flex-end; padding: 6px 2px 0; }
  .sessions.sidebar-mode .refresh-icon { width: 30px; height: 30px; border-radius: var(--ui-radius-control); }
  /* A session row is a `.side-row`, not a card: 9px radius, no border, and an
     active row carries only the accent BACKGROUND (the accent outline was the
     last card tell left in this column — Chat's open row has none). */
  .sessions.sidebar-mode .session { border-radius: var(--ui-radius-row); }
  .sessions.sidebar-mode .session.active { border-color: transparent; }
  .sessions.sidebar-mode .session-row { padding: 8px 10px; border-radius: var(--ui-radius-row); }
  /* The tag line under a bare session's name (#371): the row's own padding (10px)
     plus the dot (6px) and the row gap, so the pill starts where the name does. */
  .sessions.sidebar-mode .session-tag { padding: 0 10px 6px calc(10px + 6px + 8px); margin-top: -8px; }
  .content {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px 14px;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    -webkit-overflow-scrolling: touch;
  }

  /* Top bar flush against the page top, matches Terminal win-bar and
     Files toolbar height (24 px content + 3 px padding + 1 px border). */
  .top-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: var(--ui-bar-height);
    padding: var(--ui-bar-padding);
    box-sizing: border-box;
    border-bottom: 1px solid var(--border2);
    background: var(--surface);
    flex-shrink: 0;
  }
  .icon-btn {
    /* Local override keeps only the touch SIZE; the skin is the shared
       borderless grammar (owner, 2026-08-28) and the shape the shared button
       radius (board #218: every button a rounded rectangle). */
    flex-shrink: 0;
    width: var(--ui-control-height);
    height: var(--ui-control-height);
    padding: 0;
    border-radius: var(--ui-radius-control);
    color: var(--text3);
  }
  .icon-btn:active {
    color: var(--accent);
    background: var(--accent-bg);
  }

  /* ─── Search bar (expanded state) ─────────────────── */
  /* The bar lays out a glyph, the field and Close, as the Hub's search does;
     the field is the one text-field family (`.config-input`, board #97). */
  .search-bar {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .search-glyph { display: inline-flex; flex: none; color: var(--text3); }
  .search-bar input { flex: 1; }
  .search-bar .icon-btn {
    width: 20px;
    height: 20px;
    border: none;
    background: transparent;
  }
  .search-bar .icon-btn:active {
    background: var(--surface2);
    color: var(--text);
  }

  /* ─── MRU chips ──────────────────────────────────────── */
  .chips-row {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
  }
  /* The flip box around a chip (the chip is a component): same flex posture. */
  .mru-chip { display: flex; flex: none; }
  .chips-row::-webkit-scrollbar { display: none; }
  .chips-row.chips-empty { min-height: 24px; }

  /* ─── Session list ───────────────────────────────────── */
  .list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  /* The reveal wrapper is not a box: the rows stay direct flex items of .list
     (same gap), and the Projects section above it is left out of the stagger. */
  .rows { display: contents; }
  .skel-rows { display: flex; flex-direction: column; gap: 4px; }
  .skel-row { height: 40px; }
  .sessions.sidebar-mode .skel-row { height: 32px; }
  .session {
    border: 1px solid transparent;
    border-radius: var(--ui-radius-panel);
    background: transparent;
    overflow: hidden;
    transition: border-color var(--t-fast), background var(--t-fast), transform var(--t-fast);
  }
  .session:active { transform: scale(0.996); }
  .session.active {
    border-color: var(--accent);
    background: var(--accent-bg);
  }

  /* ─── Group headers ─────── */
  /* Accent-highlighted text + icon (the Icon inherits the colour via
     currentColor) so the section divider stands out from the rows.
     Qualified to PAGE mode: a scoped `.group-label` rule outranks the shared
     `.side-h` class (0,2,0 vs 0,1,0), so an unqualified one would quietly
     override the sidebar vocabulary these headers are supposed to inherit. */
  .group-label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .sessions:not(.sidebar-mode) .group-label {
    padding: 8px 8px 2px;
    color: var(--accent);
    font-size: var(--fs-sub);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.6px;
  }
  /* Tighten the very first header against the top of the list — page mode
     only: in the sidebar `.side-h` owns the box (same 0,2,0-vs-0,1,0 trap as
     above). */
  .sessions:not(.sidebar-mode) .group-label:first-child { padding-top: 2px; }


  .session-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 10px 10px 12px;
    cursor: pointer;
    min-width: 0;
  }
  .session-row:hover { background: var(--surface2); }
  .session.active .session-row:hover { background: transparent; }

  .dot {
    width: 7px; height: 7px;
    border-radius: 50%;
    background: var(--text3);
    flex-shrink: 0;
    transition: border-color var(--t-fast), background var(--t-fast), color var(--t-fast);
  }
  .dot.attached {
    background: var(--accent);
    box-shadow: 0 0 6px var(--accent-glow);
  }

  .name {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-body);
    color: var(--text);
    white-space: nowrap;
    flex-shrink: 0;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text3);
    font-size: var(--fs-ui);
    white-space: nowrap;
    overflow: hidden;
  }
  .meta .ai-icon {
    width: 13px; height: 13px;
    flex-shrink: 0;
  }
  .session-agents {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 3px 2px 1px;
    overflow: visible;
  }
  .session-agent-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 1px;
    flex-shrink: 0;
  }
  .agent-count {
    display: inline-flex;
    align-items: center;
    color: var(--text3);
    font-size: var(--fs-micro);
    font-weight: 600;
    line-height: 1;
    font-variant-numeric: tabular-nums;
  }
  .meta .cmd {
    font-family: var(--font-mono);
    font-size: var(--fs-sub);
    color: var(--text2);
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .trailing {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .ago {
    font-size: var(--fs-meta);
    color: var(--text3);
    font-variant-numeric: tabular-nums;
  }
  .w-badge {
    font-size: var(--fs-meta);
    font-weight: 600;
    color: var(--text2);
    background: var(--surface2);
    padding: 1px 6px;
    border-radius: 5px;
    font-variant-numeric: tabular-nums;
  }

  .kill {
    padding: 6px;    background: transparent;
    border: none;
    color: var(--text3);
    cursor: pointer;
    border-radius: var(--ui-radius-control);
    display: flex;
    align-items: center;
    justify-content: center;
    transition: color var(--t-fast);
  }

  /* ─── Pane list (expanded) ──────────────────────────── */
  .pane-list {
    margin: 2px 0 6px;
    border-top: 1px solid var(--border2);
    display: flex;
    flex-direction: column;
  }
  .pane-row {
    display: flex;
    align-items: stretch;
    border-radius: var(--ui-radius-control);
    transition: background var(--t-fast);
  }
  .pane-row.active-pane { background: var(--accent-bg); }

  .pane {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    /* left padding = session-row's 12 + 8 indent visually subordinates panes
       to their session without wasting horizontal space */
    padding: 7px 10px 7px 20px;
    background: none;
    border: none;
    color: var(--text);
    cursor: pointer;
    text-align: left;
    font-size: var(--fs-body);
    min-width: 0;
  }
  .pane:active { background: var(--surface2); border-radius: var(--ui-radius-control); }
  .pane-id {
    font-family: var(--font-mono);
    color: var(--accent);
    font-weight: 500;
    font-size: var(--fs-sub);
    min-width: 22px;
    flex-shrink: 0;
  }
  .pane-cmd {
    font-family: var(--font-mono);
    color: var(--text2);
    font-size: var(--fs-ui);
    flex-shrink: 0;
  }
  .pane-cwd {
    display: block;
    color: var(--text3);
    font-size: var(--fs-sub);
    font-family: var(--font-mono);
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    /* Right-align so the current folder (the informative tail of the path)
       always sits flush against the right edge. Long paths still scroll
       horizontally — scrollEndIntoView parks them at the right end on mount,
       and the user can swipe left to reveal the full path. */
    text-align: right;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
    /* Allow horizontal pan gestures here without triggering vertical scroll
       on the parent list. */
    touch-action: pan-x;
  }
  .pane-cwd::-webkit-scrollbar { display: none; }
  .pane-ai-icon {
    width: 13px; height: 13px;
    flex-shrink: 0;
  }
  .pane-kill {
    padding: 6px;
    border: none;
    border-radius: var(--ui-radius-control);
    background: transparent;
    color: var(--text3);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: color var(--t-fast);
  }
  .pane-add {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    width: 100%;
    padding: 6px;
    margin-top: 2px;
    border: 1px dashed var(--border2);
    border-radius: var(--ui-radius-control);
    background: none;
    color: var(--text3);
    font-size: var(--fs-sub);
    cursor: pointer;
    transition: color var(--t-fast), border-color var(--t-fast), background var(--t-fast);
  }
  .pane-add:active {
    color: var(--accent);
    border-color: var(--accent);
    background: var(--accent-bg);
  }

  /* ─── Empty / error ──────────────────────────────────── */
  .empty {
    padding: 32px 12px;
    text-align: center;
    color: var(--text3);
    font-size: var(--fs-body);
  }
  .empty-q {
    color: var(--text);
    font-family: var(--font-ui);
  }
  .error {
    color: var(--danger);
    font-size: var(--fs-body);
    padding: 10px 14px;
    background: var(--danger-bg);
    border: 1px solid var(--danger);
    border-radius: var(--ui-radius-row);
  }

  /* ─── Bottom bar (new / refresh) ───────────────────── */
  .bottom-bar {
    display: flex;
    gap: 8px;
    margin-top: auto;
    padding-top: 4px;
  }
  .new-btn {
    flex: 1;
    height: 36px; padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--ui-radius-control);
    background: none;
    color: var(--text2);
    font-size: var(--fs-body);
    font-weight: 500;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    transition: color var(--t-fast), border-color var(--t-fast);
  }
  .new-btn:active { color: var(--accent); border-color: var(--accent); }
  .refresh-icon {
    width: 36px; height: 36px; flex-shrink: 0;
    border: 1px solid var(--border);
    border-radius: var(--ui-radius-control);
    background: none;
    color: var(--text3);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: color var(--t-fast), border-color var(--t-fast);
  }
  .refresh-icon:active { color: var(--accent); border-color: var(--accent); }
  .refresh-icon.spinning { color: var(--accent); animation: spin 0.6s ease; }
  @keyframes spin { to { transform: rotate(360deg); } }

  /* ─── New session form ────────────────────────────── */

</style>
