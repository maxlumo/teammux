<script lang="ts" module>
  // Board #112: an api object's identity in a page action's owner (a new server scope is a new
  // owner). Weak: an api dropped with its scope is not held.
  const apiIds = new WeakMap<object, number>();
  let nextApiId = 0;
  export const apiId = (api: object): number => { let id = apiIds.get(api); if (id === undefined) { id = ++nextApiId; apiIds.set(api, id); } return id; };
</script>

<script lang="ts">
  // The project page (board #111; docs/design-docs/features/dashboard.md
  // § The project page): the Dashboard's last section. The document is the
  // Files HTML preview's (#433) unchanged in kind: a srcdoc frame, same
  // origin, NO scripts, its policy and the signed read-only door; the app adds
  // its tokens as the one base sheet and reads the page's links, fields and
  // height from outside. This element is never moved or unmounted to hide it
  // (the Board hides an ancestor), so a playing track and a typed field
  // survive Dashboard ⇄ Board and another tab.
  import { tick, untrack } from 'svelte';
  import { t } from '../core/i18n.svelte.ts';
  import { resolvePathRef } from '../core/path-links.ts';
  import { agoShort } from './hub.ts';
  import ConfirmDialog from '../ui/ConfirmDialog.svelte';
  import CommandButton from '../ui/CommandButton.svelte';
  import { preparePreviewHere, routePreviewHref, watchPreviewLinks, type PreviewLinks, type PreviewScope } from '../files/file-preview.ts';
  import { capExpiry, contentHeight, controlsOf, decide, editedFields, fieldSnapshot, inProgress, markPicture, markPictures, namesOf, pageSheet, snapshotOf, staleness, writeSnapshot, type FieldSnapshot, type PageHead } from './project-page.ts';
  import { assemble, formFields, formLines } from './page-actions.ts';
  import { pageFields, pageFieldsKey } from './page-fields.ts';
  import { agentNames } from './names.ts';
  import { OwnedToken } from '../core/owned-token.ts';

  type Loaded = { rev: number; by: string; at: number; html: string; dir: string; base: string; scope: PreviewScope };

  let {
    api,
    session,
    head,
    visible = true,
    now = Date.now(),
    compact = false,
    shown = (name: string) => name,
    onOpenFile = (_path: string) => {},
    onEdited = (_edited: boolean) => {},
    onGuard = (_editedNow: (() => boolean) | null) => {},
    host = 'tab',
    server = '',
    onOpenIssue = (_id: number) => {},
    actionsOn = false,
  }: {
    /** The RPC of the server whose scope holds the Board (AC7); #112 sends through it. */
    api: {
      pageLoad: (session: string, rev?: number) => Promise<Loaded | null | { gone: true }>;
      hubPost?: (session: string, body: string, from?: string, re?: string, expectTo?: readonly string[]) => Promise<unknown>;
      hubAgents?: (session: string) => Promise<{ agents: { name: string; managed: boolean; team?: string | null }[]; labels?: unknown }>;
    };
    /** Board #112: which host draws this page (the Board tab or the Hub drawer) and on which
     * server: the key of the typed fields kept while the host is not drawn. */
    host?: 'tab' | 'drawer';
    server?: string;
    /** Board #112: the server honours a confirmed post (`page_actions`); otherwise no action is offered. */
    actionsOn?: boolean;
    /** Board #112: a `tmm:issue/N` link opens issue N in this host's Board. */
    onOpenIssue?: (id: number) => void;
    session: string;
    /** The dashboard read's head: the current revision, or undefined when the
     * read could not say (a page_error keeps the last). */
    head: PageHead | undefined;
    visible?: boolean;
    now?: number;
    compact?: boolean;
    /** A publisher's label (the Dashboard's one Names). */
    shown?: (name: string) => string;
    /** Open a file in the app (Files, with Back to the Dashboard). */
    onOpenFile?: (path: string) => void;
    /** Whether the page holds a field the person edited, as last read on the
     * page clock: for the header and for re-running a reactive gate, never for
     * a decision. */
    onEdited?: (edited: boolean) => void;
    /** The LIVE read every door asks (leaving, picking, a server switch): the
     * document itself at the moment of the decision (leader note 31). */
    onGuard?: (editedNow: (() => boolean) | null) => void;
  } = $props();

  /** The document on screen: its revision, publisher, age, door and folder. */
  let doc = $state<{ rev: number; by: string; at: number; exp: number; dir: string } | null>(null);
  let srcdoc = $state<string | null>(null);
  let links: PreviewLinks | null = null;
  let frameEl = $state<HTMLIFrameElement | null>(null);
  let height = $state(0);
  let edited = $state(false);
  /** The page's controls as they LOADED (F3): "edited" is measured against it. */
  let snap: FieldSnapshot = [];
  let failed = $state('');
  let confirming = $state(false);
  // ── Board #112: page actions. ONE owned operation (core/owned-token.ts) per gesture: minted
  // for this page's owner (the project, the server's api, the host shown) at the gesture, retired
  // by a newer gesture, by the owner becoming another (an edge) and by the section's end. ──
  type Proposal = { token: number; session: string; api: typeof api; text: string; recipients: string[]; acked: { el: Element; state: string }[] };
  let proposal = $state<Proposal | null>(null);
  let sending = $state(false);
  let sendError = $state('');
  let actLine = $state('');
  let replaced = $state(false);
  const acts = new OwnedToken();
  // Round 2 (validator's HOLD at 7124e1f0, F8): the server's page_actions capability is one of the
  // owner's facts, read live: a reconnect to a server without it retires a pending action.
  const actOwner = () => `${apiId(api)}|${session}|${visible ? 'on' : 'off'}|${actionsOn ? 'acts' : 'no-acts'}`;
  const fieldsKey = () => pageFieldsKey(host, server, session);
  // A load belongs to the generation it started in: a project switch, a new
  // api (another owner, #335) or the section's end bumps it, and an answer of
  // an older one is dropped (AC7).
  let gen = 0;
  // $state (board #252): the header's refresh control shows it as its pending state.
  let loading = $state(false);
  let failedAt = 0;
  let keepScroll: { el: Element; top: number } | null = null;
  let restoring: import('./page-fields.ts').FieldRecord | null = null;
  /** #112 (F2): the controls of the document this section wired last, kept as elements: when the
   * host goes, its frame is already out of the page and its document emptied, but these elements
   * still hold what the person typed. */
  let liveControls: Element[] = [];

  const frameDoc = () => frameEl?.contentDocument ?? null;
  /** THE answers every decision reads, live: a field differs from the page as it
   * loaded / that, or media plays. The cached `edited` is for the header only. */
  const editedNow = () => { const d = frameDoc(); return !!d && editedFields(d, snap) > 0; };
  const busyNow = () => !!proposal || inProgress(frameDoc(), snap);
  const isDark = () => document.documentElement.getAttribute('data-theme') !== 'light';
  /** The frame ELEMENT's colour scheme equals its document's: when they differ,
   * the browser paints an opaque canvas behind the page (measured in Chromium
   * in the #111 rig), and the page must sit on the Dashboard's own surface. */
  let scheme = $state(isDark() ? 'dark' : 'light');
  const sheet = () => {
    const style = getComputedStyle(document.documentElement);
    return pageSheet((name) => style.getPropertyValue(name), isDark());
  };
  function scrollParent(el: Element | null): Element | null {
    for (let p = el?.parentElement ?? null; p; p = p.parentElement) {
      const y = getComputedStyle(p).overflowY;
      if ((y === 'auto' || y === 'scroll') && p.scrollHeight > p.clientHeight) return p;
    }
    return null;
  }

  /** What a load is for (board #252, the reviewer's P1 on dfebb159), and so what keeps the page at its answer:
   * 'adopt', the page's own adoption, keeps it when busy (an edited field OR media playing; validator F2), and the
   * newer revision stays offered; 'press', the person's refresh on an untouched page, keeps it only when a field
   * was edited meanwhile (ruling 252-2), never for playing media, which the person chose to leave; 'confirmed',
   * after the discard question's yes, keeps nothing. */
  async function load(intent: 'adopt' | 'press' | 'confirmed' = 'adopt') {
    const confirmed = intent === 'confirmed';
    if (loading) return;
    loading = true;
    const mine = ++gen;
    const s = session;
    // #112: typed fields kept for this host, server and project load THEIR revision (never the
    // newest) on a first entry; a revision that is gone loads the newest and says so once.
    const kept = !doc && !confirmed ? pageFields.get(fieldsKey()) : undefined;
    try {
      let r = kept ? await api.pageLoad(s, kept.rev) : await api.pageLoad(s);
      if (mine !== gen) return;
      if (kept && (!r || 'gone' in r)) {
        pageFields.delete(fieldsKey());
        replaced = true;
        r = await api.pageLoad(s);
        if (mine !== gen) return;
      }
      if (r && 'gone' in r) r = null;
      // Board #249: rebased onto the door when the app's origin is not the gateway's. Prepared FIRST (it may
      // await the CSS parser), so the header and the frame below change together in one step (ruling 249-3).
      // Nothing read before the await is used after it unread (rulings 249-5, note 30): the sheet is written
      // again when the document is replaced (themeFrame); `actionsOn`, a capability that a reconnect or a door
      // may change meanwhile, is compared after the await and the page prepared again while it differs.
      let acts = actionsOn;
      let prepared = r ? await preparePreviewHere(r.html, r.scope, location.origin, sheet(), { acts }) : null;
      if (mine !== gen) return;
      while (r && acts !== actionsOn) {
        acts = actionsOn;
        prepared = await preparePreviewHere(r.html, r.scope, location.origin, sheet(), { acts });
        if (mine !== gen) return;
      }
      failed = '';
      if (doc && (intent === 'adopt' ? busyNow() : intent === 'press' && editedNow())) return;
      if (confirmed) { pageFields.delete(fieldsKey()); replaced = false; }
      if (!r || !prepared) { doc = null; srcdoc = null; return; }
      const scroller = frameEl ? scrollParent(frameEl) : null;
      keepScroll = scroller ? { el: scroller, top: scroller.scrollTop } : null;
      doc = { rev: r.rev, by: r.by, at: r.at, exp: capExpiry(r.scope.url, r.scope.prefix), dir: r.dir };
      restoring = kept && kept.rev === r.rev ? kept : null;
      links = prepared.links;
      srcdoc = prepared.html;
    } catch (e) {
      if (mine !== gen) return;
      failed = String((e as Error)?.message ?? e);
      failedAt = Date.now();
    } finally {
      if (mine === gen) loading = false;
    }
  }

  // THE adoption rule (project-page.ts decide): on every read answer, every
  // tick of the page clock and every return to visible. A failure waits 20 s
  // before the rule asks again.
  $effect(() => {
    const h = head, v = visible, n = now;
    if (!v) return;
    untrack(() => {
      // The edited-field state is READ from the document on this clock: WebKit
      // runs no listener in a script-less frame, whoever registered it (#111 W1).
      edited = editedNow();
      keepFields();
      if (failed && n - failedAt < 20000) return;
      const busy = busyNow();
      if (decide(doc, h, busy, n) === 'load') void load();
    });
  });
  // A new project or a new owner: the old document is dropped at once.
  $effect(() => {
    void session; void api;
    const left = fieldsKey();
    // Everything the old frame had pending goes with it (S1): its link
    // watcher, a link seen and waiting for its own back, the own-back mark.
    // #112: a project or server left drops its kept fields (it was left through the discard
    // confirm); the section's END keeps them (the host stopped being drawn), see below.
    return () => {
      // #112 (leader note 15, F2): the fields are kept HERE, synchronously, before the document
      // and its snapshot are cleared, on every way this section's owner goes. A project or
      // server left then drops them (the discard confirm stood in front of that); the section's
      // end (the host no longer drawn) keeps them.
      keepFields(left);
      gen++; loading = false; unwire(); unwire = () => {}; unheight(); doc = null; srcdoc = null; height = 0; edited = false; snap = []; failed = ''; replaced = false; actLine = ''; liveControls = [];
      queueMicrotask(() => { if (!ended) pageFields.delete(left); });
    };
  });
  // #112: the owner of a page action follows the project, the server and the host shown; any
  // other owner retires it (an edge: away and back stays dead), and its dialog closes unsent.
  $effect(() => { const now = actOwner(); untrack(() => { if (acts.own(now)) { const open = !!proposal; closeProposal(); pendingAct = null; if (open && !actionsOn) actLine = t('dashActNoCap'); } }); });
  let ended = false;
  $effect(() => () => { ended = true; acts.retire(); });
  /** Keep this host's typed fields: each control's whole state (fieldSnapshot's representation)
   * and its name, with the revision they are in, read from the document this section wired.
   * `key` given: the teardown's write only; else the page clock's, which also drops a record
   * once nothing is edited. */
  function keepFields(key?: string) {
    if (!doc || !liveControls.length) return;
    const states = snapshotOf(liveControls);
    if (states.some((st, i) => st !== (snap[i] ?? ''))) pageFields.set(key ?? fieldsKey(), { rev: doc.rev, names: namesOf(liveControls), states });
    else if (key === undefined) pageFields.delete(fieldsKey());
  }
  function closeProposal() { proposal = null; sending = false; sendError = ''; }
  /** #112 (leader note 15, F1): an action is OWNED FROM THE GESTURE. The watcher reports the
   * activation the moment it first sees it (`seen`), before its history step: the token is minted
   * THERE and the envelope frozen there; every later step (the history settle, the roster read,
   * the route, the dialog, Send) carries that token and none mints another. */
  // Round 3 (reviewer R1, leader's amended rule): `acked` is what a successful Send acknowledges:
  // the sent form's fields (#162: checked or not), each with its state at the gesture.
  type Acked = { el: Element; state: string }[];
  let pendingAct: { token: number; declared: string; lines: string[]; acked: Acked; session: string; api: typeof api } | null = null;
  function seen(k: number, d: Document) {
    if (proposal || !links?.acts) return; // one at a time: a request while a confirm stands is dropped
    const declared = links.acts[k];
    if (declared === undefined) return;
    // F8: eligibility is read at the gesture: a server that cannot confirm recipients gets nothing.
    if (!actionsOn) { acts.retire(); pendingAct = null; actLine = t('dashActNoCap'); return; }
    const form = d.querySelector(`[data-tmm-act="${k}"]`)?.closest('form') ?? null;
    const sent = formFields(form);
    const states = snapshotOf(sent);
    pendingAct = { token: acts.begin(actOwner()), declared, lines: formLines(form), acked: sent.map((el, i) => ({ el, state: states[i]! })), session, api };
  }
  /** The routed activation: the one minted at `seen`, under its own token. */
  async function act() {
    const pa = pendingAct;
    pendingAct = null;
    if (!pa || proposal || !acts.live(pa.token)) return;
    const { token, declared, lines, acked, session: s, api: a } = pa;
    actLine = '';
    try {
      const roster = await a.hubAgents?.(s);
      if (!acts.live(token)) return;
      const r = assemble(declared, lines, roster?.agents ?? [], agentNames(roster?.labels ?? []));
      if (!r.ok) { actLine = t(`dashAct_${r.why}`).replace('{name}', r.name ?? ''); return; }
      proposal = { token, session: s, api: a, text: r.text, recipients: r.recipients, acked };
    } catch (e) {
      if (acts.live(token)) actLine = t('dashActFailed').replace('{error}', String((e as Error)?.message ?? e));
    }
  }
  async function send() {
    const p = proposal;
    if (!p || sending || !acts.live(p.token)) return;
    // F8: and again at Send.
    if (!actionsOn) { acts.retire(); closeProposal(); actLine = t('dashActNoCap'); return; }
    sending = true;
    sendError = '';
    try {
      const answer = await p.api.hubPost?.(p.session, p.text, 'human', undefined, [...p.recipients]) as { recipients_changed?: string[]; offline?: { name: string; why: string }[] } | undefined;
      if (!acts.live(p.token)) return; // its owner went: the result is dropped, nothing again
      sending = false;
      // #112 (F4): the server reaches another set now: nothing was sent; the person confirms the
      // new set (the same text) again.
      if (answer?.recipients_changed) {
        proposal = { ...p, recipients: answer.recipients_changed };
        sendError = t('dashActChanged');
        return;
      }
      proposal = null;
      // #112 (F6): the line says what hub_post answered: who was reached, and who was not and why.
      const missed = answer?.offline ?? [];
      const reached = p.recipients.filter((n) => !missed.some((o) => o.name === n));
      actLine = [
        // Round 3 (reviewer R4): the names the dialog used (shown()), one language on the surface.
        reached.length ? t('dashActSent').replace('{names}', reached.map((n) => `@${shown(n)}`).join(', ')) : '',
        ...missed.map((o) => t('dashActOffline').replace('{name}', `@${shown(o.name)}`).replace('{why}', o.why)),
      ].filter(Boolean).join(' ');
      // Round 3 (reviewer R1, leader's amended rule): a Send acknowledges exactly what it sent.
      // The snapshot advances only at the sent form's fields (#162: checked or not), to their
      // states at the gesture, and only while they are this document's (a revision replaced
      // meanwhile has none of them); every other control and the kept record are left alone.
      for (const { el, state } of p.acked) { const i = liveControls.indexOf(el); if (i >= 0) snap[i] = state; }
      edited = editedNow();
      if (!edited) pageFields.delete(fieldsKey());
    } catch (e) {
      if (!acts.live(p.token)) return;
      sending = false;
      sendError = String((e as Error)?.message ?? e);
    }
  }
  $effect(() => { onEdited(edited); });
  $effect(() => { onGuard(editedNow); return () => onGuard(null); });
  $effect(() => () => onEdited(false));

  // The kept document's live wiring, installed at each load of the frame.
  let unwire = () => {};
  function wire() {
    unwire();
    const d = frameDoc();
    if (!d || !frameEl) return;
    // The link's owner and folder are captured HERE, with this frame's
    // generation: a link of this frame is never routed to a later owner (S1).
    const dir = doc?.dir ?? '';
    const mine = gen;
    const open = onOpenFile;
    // The pipeline's ONE link mechanism: the frame's hash, read by the parent.
    const removeLinks = links
      ? watchPreviewLinks(frameEl, links, (href, doc) => {
        if (mine !== gen) return;
        if (/^tmm-act:\d+$/u.test(href)) { void act(); return; }
        const issue = /^tmm:issue\/(\d+)$/u.exec(href.trim());
        if (issue) { onOpenIssue(Number(issue[1])); return; }
        routePreviewHref(doc, href, (ref) => open(resolvePathRef(dir, ref)));
      }, { active: () => visible, seen: (href, d) => { const k = /^tmm-act:(\d+)$/u.exec(href); if (k && mine === gen) seen(Number(k[1]), d); } })
      : () => {};
    themeFrame(d);
    // The height is already followed since the document was parsed (watchHeight, board #213);
    // at the load event every picture has arrived or failed, so this is the last measure.
    watchHeight(d);
    snap = fieldSnapshot(d);
    edited = false;
    liveControls = controlsOf(d);
    // #112: the fields kept for THIS revision are written back by name (never into another).
    // A load of a document with no named field yet (an engine's initial empty document) does not
    // spend them.
    const back = restoring;
    if (back && doc?.rev === back.rev && d.querySelector('input, textarea, select')) {
      restoring = null;
      writeSnapshot(d, back.states, back.names);
      edited = editedNow();
    }
    // After the new height is in the DOM, never before it (WebKit clamped the
    // scroll to 0 here, measured in the #111 rig).
    const keep = keepScroll;
    keepScroll = null;
    if (keep) void tick().then(() => { keep.el.scrollTop = keep.top; });
    unwire = () => {
      removeLinks();
      unheight();
    };
  }

  // Board #213 (measured, the owner's revision 52): the frame's load event waits for EVERY
  // picture, so a height installed there left an adopted revision at the previous one's height
  // (and a first load at the browser's 150 px) until the slowest picture arrived: what lay below
  // was cut off, the new last picture with it. The height is followed from the moment the new
  // document is PARSED: each picture that arrives grows the frame. A picture still loading or one
  // that failed is marked at its place (project-page.ts markPictures), never a blank.
  let unheight = () => {};
  let heightDoc: Document | null = null;
  function watchHeight(d: Document) {
    if (heightDoc === d) { measureNow(d); return; }
    unheight();
    heightDoc = d;
    // A document being replaced reads 0: the last height stays until the new
    // one is measured, so the Dashboard's scroll is never clamped meanwhile.
    const measure = () => measureNow(d);
    const picture = (e: Event) => { markPicture(e.target, e.type); measure(); };
    // Chromium also delivers these to the parent's listeners; ResizeObserver
    // is what re-measures in every engine.
    for (const ev of ['load', 'error', 'loadedmetadata', 'toggle']) d.addEventListener(ev, picture, true);
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(measure) : null;
    ro?.observe(d.documentElement);
    if (frameEl) ro?.observe(frameEl);
    markPictures(d);
    measure();
    unheight = () => {
      for (const ev of ['load', 'error', 'loadedmetadata', 'toggle']) d.removeEventListener(ev, picture, true);
      ro?.disconnect();
      if (heightDoc === d) heightDoc = null;
    };
  }
  function measureNow(d: Document) { if (!visible || !d.documentElement) return; const h = contentHeight(d); if (h > 0) height = h; }
  // The new document, as soon as the parser has built it: a srcdoc navigation replaces the
  // frame's document; the frame is checked each animation frame until the new one (not the
  // initial about:blank, not the one it replaces) is no longer loading. Its load event still
  // runs wire() for the rest.
  $effect(() => {
    const html = srcdoc;
    if (html == null) return;
    let stop = false;
    const before = untrack(() => frameDoc());
    let tries = 0;
    const look = () => {
      if (stop) return;
      const d = frameDoc();
      if (d && d !== before && d.URL === 'about:srcdoc' && d.readyState !== 'loading' && d.documentElement) { untrack(() => { themeFrame(d); watchHeight(d); }); return; }
      if (++tries < 600) requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
    return () => { stop = true; };
  });
  $effect(() => () => unwire());
  // Shown again: measure what changed while hidden (a width, a late image).
  $effect(() => { if (visible) untrack(() => { const d = frameDoc(); const h = d?.documentElement ? contentHeight(d) : 0; if (h > 0) height = h; }); });

  /** The app's theme as it is NOW, written into the frame's document (AC4): at a live theme switch (the
   * srcdoc never changes, so the document is not replaced) and whenever the frame's document IS replaced
   * (ruling 249-5: a revision prepared across a theme switch carries the sheet of the theme before it, since
   * `load` reads `sheet()` before its await). One write, whoever calls it. */
  function themeFrame(d: Document | null = frameDoc()) {
    scheme = isDark() ? 'dark' : 'light';
    const el = d?.head?.querySelector('style[data-tmm-base]');
    if (el) el.textContent = sheet();
  }
  $effect(() => {
    const mo = new MutationObserver(() => themeFrame());
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-style', 'data-accent', 'style', 'class'] });
    return () => mo.disconnect();
  });

  const standing = $derived(doc && head ? staleness(doc, head, now) : 'current');
  /** #112 (F1, S1): Refresh and its Discard are the person's newer intent: a pending action
   * and a standing confirm go with them. Board #252: the ONE function of both entries, the header's control and
   * the newer-page line's button. A press on an UNTOUCHED page is not a confirmation (ruling 252-2): the load runs
   * as a 'press': a field typed while the gateway and the preparation answer keeps the page, playing media does not
   * (the reviewer's P1); only the discard question's yes is 'confirmed'. */
  function refresh() {
    acts.retire(); pendingAct = null; closeProposal();
    if (editedNow()) confirming = true;
    else void load('press');
  }
</script>

{#if doc && srcdoc != null}
  <section class="page-sec" aria-label={t('dashPage')}>
    <div class="pp-head">
      <h2 class="menu-heading">{t('dashPage')} · {t('dashPageBy').replace('{name}', shown(doc.by))} · {agoShort(doc.at, now)}</h2>
      <!-- Board #252: loads the newest revision again, so the document and every file it references are fetched
           anew (a load mints a new cap, so new URLs). -->
      <CommandButton variant="icon" icon="refresh" label={t('dashPageRefresh')} pending={loading} onclick={refresh} />
    </div>
    {#if standing !== 'current'}
      <div class="page-line" role="status">
        <span class="page-meta">{standing === 'newer' && head ? t('dashPageNewer').replace('{name}', shown(head.by)) : t('dashPageOutdated')}</span>
        <button type="button" class="page-refresh" onclick={refresh}>{t('dashPageRefresh')}</button>
      </div>
    {/if}
    {#if failed}<div class="page-meta" role="status">{t('dashPageFailed')}: {failed}</div>{/if}
    {#if replaced}<div class="page-meta" role="status">{t('dashPageReplaced')}</div>{/if}
    {#if actLine}<div class="page-meta" role="status">{actLine}</div>{/if}
    <iframe
      class="page-frame"
      bind:this={frameEl}
      {srcdoc}
      sandbox="allow-same-origin"
      title={t('dashPage')}
      style:height={height ? `${height}px` : undefined}
      style:color-scheme={scheme}
      onload={wire}
    ></iframe>
  </section>
{/if}
<ConfirmDialog open={!!proposal} danger={false} {compact} busy={sending} error={sendError}
  title={t('dashActTitle')} note={proposal ? t('dashActTo').replace('{names}', proposal.recipients.map((n) => `@${shown(n)}`).join(', ')) : ''}
  detail={proposal?.text ?? ''} confirmLabel={t('dashActSend')} confirmIcon="send"
  onconfirm={() => { void send(); }}
  oncancel={() => { if (!sending) closeProposal(); }} />
<ConfirmDialog open={confirming} danger={false} {compact}
  title={t('confirmDiscardTitle')} note={t('dashPageDiscardNote')}
  confirmLabel={t('confirmDiscard')} cancelLabel={t('configKeepEditing')}
  onconfirm={() => { confirming = false; acts.retire(); pendingAct = null; closeProposal(); void load('confirmed'); }}
  oncancel={() => { confirming = false; }} />

<style>
  .page-sec { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .pp-head { display: flex; align-items: center; gap: calc(var(--ui-gap) * 2); min-width: 0; }
  .pp-head > h2 { margin: 0; padding-left: 0; flex: 1 1 auto; min-width: 0; }
  /* The Dashboard's own meta line and text button (.dash-meta, .dash-more), the same declarations. */
  .page-line { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; min-width: 0; }
  .page-meta { font: 400 var(--fs-meta)/1.4 var(--font-ui); color: var(--text2); min-width: 0; }
  .page-refresh {
    display: flex; align-items: center; min-height: var(--control-height); padding: 0 4px;
    border: none; background: none; color: var(--accent-ink); cursor: pointer;
    font: 400 var(--fs-meta)/1.4 var(--font-ui); border-radius: var(--control-radius);
  }
  .page-refresh:hover { background: var(--surface2); }
  /* As tall as its content (measured), no scrollbar of its own: the Dashboard scrolls as one page. */
  .page-frame { display: block; width: 100%; border: none; background: transparent; }
</style>
