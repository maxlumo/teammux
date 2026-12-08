<script>
  // The Agents page's Backends section (board #492 phase 2): for each agent
  // CLI, is it installed on THIS server, is it set up, does it answer — read
  // through the one `backends_check` RPC. The server decides every fact; this
  // only shows them (backends-view.ts) and runs the two actions:
  //
  // - Refresh: exactly ONE per actual entry into the section (`active`
  //   rising), never on the page's mount or in the background; the button
  //   runs another on demand.
  // - Test: only on a click, on a row the server says only a Test decides.
  //
  // One action at a time. Each carries a TICKET { runtime handle, visit,
  // action }; only the request whose ticket is still the current one may
  // touch anything, its busy state included ("still mine"). Whether its
  // answer may be APPLIED, or a request SENT, is a separate check
  // (`permitted`: cap present and section shown). A reconnect (cap unknown)
  // or leaving the section voids the ticket at once, so a dropped link never
  // leaves a button spinning; the results and the reading position stay.
  // Contract: board #492, reviewer design CLEAR 07:29 (agents-overview.md §
  // "Backend readiness").
  import { t } from '../core/i18n.svelte.ts';
  import { stateDotColor, stateIsLive } from './hub.ts';
  import CommandButton from '../ui/CommandButton.svelte';
  import ServerTag from '../ui/ServerTag.svelte';
  import { untrack } from 'svelte';
  import { copyText } from '../core/clipboard.ts';
  import Icon from '../ui/Icon.svelte';
  import { clock, factDot, hintKey, mergeFact, mergeRow, readFiles, readRefresh, readSummary, readTest, reasonKey, refreshFailed, rowHints, rowState, stateDot, stateWordKey, testFailed, testable } from './backends-view.ts';

  // `only` (board #90): one harness's facts, inside its default definition's
  // editor; the check and its Refresh are the same, the list shows that row.
  // `summary` (board #203): only the server's summary, above the harness rows
  // where the front page is not on screen (the phone, a stacked or reduced
  // desktop pane); that visit's one Refresh runs here. `onNewAgent(backend)`
  // opens a new custom agent on that backend: the card's action once a
  // backend can be used.
  let { runtime, active = false, cap = 'unknown', head = true, tag = null, icon = () => '', onBack = null, onReport = null, only = null, summary = false, onNewAgent = null, keyDoor = null } = $props();

  let report = $state.raw(null);   // { backends, baseline, summary, at }: the last Refresh answer
  let tested = $state.raw(null);   // { name, set_up, answers, at }: a Test since that Refresh
  let running = $state('');        // 'refresh' | 'test' | '': the action that shows pending
  let runningName = $state('');    // the row a running Test is for
  let failure = $state.raw(null);  // { action, name, reason, code }: the last action that could not run
  let needsUpdate = $state(false); // the cap was announced but the method is not there
  let copied = $state.raw(null);   // { name, ok }: the last Copy, said on its own button
  let detailsOpen = $state(false); // the card's Details fold
  let reread = false;              // a Test that returned its row asks for the one re-read
  /** The state a Test's row carries over its Refresh row (board #203). */
  const STATE_FIELDS = (r) => ({ state: r.state, counted: r.counted, basis: r.basis, next: r.next });

  // Ownership (plain: it orders answers and is never shown).
  let current = null;
  let visit = 0;
  let actionGen = 0;
  let inVisit = false;
  let visitRuntime = null;
  let entrySent = false;
  let alive = true;

  const permitted = () => alive && active && cap === 'present';
  const mine = (ticket) => alive && ticket === current && ticket.runtime === runtime && ticket.visit === visit;
  function release() { current = null; running = ''; runningName = ''; }

  function startVisit(r) {
    release();
    visit++;
    inVisit = true;
    entrySent = false;
    failure = null;
    needsUpdate = false;
    // Another runtime's rows are not this one's.
    if (r !== visitRuntime) { report = null; tested = null; }
    visitRuntime = r;
    entryRefresh();
  }
  function endVisit() {
    inVisit = false;
    visit++;
    release();
  }
  /** The visit's ONE Refresh: at entry, or — for a visit that began before
   * the server's login answered — when the cap is first known present. */
  function entryRefresh() {
    if (inVisit && !entrySent && permitted()) void run('refresh');
  }

  $effect(() => {
    const on = active;
    const r = runtime;
    untrack(() => {
      if (on && (!inVisit || r !== visitRuntime)) startVisit(r);
      else if (!on && inVisit) endVisit();
    });
  });
  $effect(() => {
    const c = cap;
    untrack(() => {
      if (c !== 'present') release();
      else entryRefresh();
    });
  });
  $effect(() => () => { alive = false; current = null; });

  async function run(action, name = '') {
    if (running || !permitted()) return;
    const ticket = { runtime, visit, action: ++actionGen };
    current = ticket;
    running = action;
    runningName = name;
    if (action === 'refresh') entrySent = true;
    failure = null;
    needsUpdate = false;
    try {
      const answer = action === 'test' ? await runtime.api.backendsCheck(name) : await runtime.api.backendsCheck();
      if (!mine(ticket) || !permitted()) return;
      // A reply is not a result (reviewer P1-A on d7c6ab54): the server
      // answers a check that could not run inside a normal reply, so each
      // answer is read for what it FOUND. One that found nothing is this
      // action's failure and leaves every fact on screen, with its time.
      const failed = action === 'test' ? testFailed(answer, name) : refreshFailed(answer);
      if (failed) { failure = { action, name, reason: reason(failed), code: failed }; return; }
      if (action === 'refresh') {
        const read = readRefresh(answer);
        if (!read) { failure = { action, name, reason: t('backendsBadAnswer'), code: '' }; return; }
        // A fact this check could not decide keeps the definite one before it.
        const before = new Map((report?.backends ?? []).map((b) => [b.name, b]));
        const prevAt = report?.at ?? 0;
        report = { backends: read.backends.map((b) => mergeRow(before.get(b.name), b, prevAt)), baseline: read.baseline, summary: readSummary(answer), at: Date.now() };
        // The agent editor marks a backend whose CLI this Refresh found
        // missing (board #511 P3): the same rows, never a second probe.
        onReport?.(report);
        // A Test's facts stay while the new row still leaves them to a Test.
        // Since #202 the server keeps the last Test and decides every row with
        // it (ruling 202-3), so on a server that sends states the new rows are
        // the whole truth and nothing of a Test is kept over them (#203 review
        // HOLD: a kept Ready outlived a later Install). An older server keeps
        // the earlier rule.
        if (tested && (read.backends.some((b) => rowState(b)) || !report.backends.some((b) => b.name === tested.name && testable(b)))) tested = null;
      } else {
        const read = readTest(answer, name);
        if (!read) { failure = { action, name, reason: t('backendsBadAnswer'), code: '' }; return; }
        const shown = rows.find((b) => b.name === name);
        const prevAt = tested?.name === name ? tested.at : (report?.at ?? 0);
        // Board #203: the Test answer's own row (#202: the last Refresh row
        // decided again with the Test's facts) carries the state; a later
        // Refresh forgets the Test, so it is kept as long as the facts are.
        tested = { name, set_up: mergeFact(shown?.set_up, read.set_up, prevAt), answers: mergeFact(shown?.answers, read.answers, prevAt), row: read.row, at: Date.now() };
        // The harness rows' word follows the Test too (the same report, never a second probe).
        if (read.row && report) onReport?.({ ...report, backends: report.backends.map((b) => (b.name === name ? { ...b, ...STATE_FIELDS(read.row) } : b)) });
        // The summary and the Next steps are the server's too: a Test that came
        // back with its row is followed by ONE Refresh, which reads the kept
        // Test (never runs one), so the count cannot disagree with the row.
        if (read.row) reread = true;
      }
    } catch (e) {
      if (!mine(ticket) || !permitted()) return;
      if (e?.code === -32601) needsUpdate = true;
      else failure = { action, name, reason: String(e?.message ?? e), code: '' };
    } finally {
      const wasMine = mine(ticket);
      if (wasMine) release();
      const again = wasMine && reread;
      reread = false;
      if (again) void run('refresh');
    }
  }

  /** Board #207: the ONE Refresh after a settings save (design §4); one already running is followed by it. */
  export function refresh() {
    if (running) { reread = true; return; }
    void run('refresh');
  }

  /** The rows shown: the last Refresh, with a later Test's facts on its row. */
  const rows = $derived((report?.backends ?? []).filter((b) => !only || b.name === only).map((b) => (tested && b.name === tested.name
    ? { ...b, ...(tested.row ? STATE_FIELDS(tested.row) : {}), set_up: tested.set_up, answers: tested.answers } : b)));
  const refreshDidFail = $derived(failure?.action === 'refresh');
  const failureHint = $derived(failure?.code ? hintKey(failure.code) : null);
  const fill = (key, vars) => Object.entries(vars).reduce((s, [k, v]) => s.replaceAll(`{${k}}`, String(v)), t(key));
  const reason = (code) => t(reasonKey(code));

  function installedText(b) {
    const i = b.installed ?? {};
    if (i.state === 'present') return i.version ? i.version : t('backendsVersionUnknown');
    if (i.state === 'missing') return fill('backendsNotFound', { program: b.program ?? b.name });
    // unknown, or a field this answer lacks: never said to be absent
    return t('backendsInstallUnknown');
  }
  function setUpText(u = {}) {
    if (u.state === 'present') return u.basis === 'cli' ? fill('backendsSignedIn', { via: u.via ?? '' }) : fill('backendsSetUpPresent', { via: u.via ?? '' });
    if (u.state === 'missing') return u.missing?.length ? fill('backendsSetUpMissing', { names: u.missing.join(t('backendsOr')) }) : t('backendsSetUpMissingBare');
    return t('backendsSetUpUnknown');
  }
  function answersText(a = {}) {
    if (a.state === 'yes') return fill('backendsAnswersYes', { n: a.count ?? 0 });
    if (a.state === 'no') return t('backendsAnswersNo');
    if (a.reason === 'test_only') return t('backendsNotTested');
    if (a.reason === 'first_run') return t('backendsReasonFirstRun');
    return t('backendsSetUpUnknown');
  }
  /** A fact's reason line, when its words add to the value; for a fact a
   * later check could not renew, when it is from and why. */
  function why(fact, value) {
    if (fact?.kept) return fill('backendsKept', { time: clock(fact.kept.at), reason: reason(fact.kept.reason) });
    if (!fact?.reason || fact.state === 'yes') return '';
    const text = reason(fact.reason);
    return text === value ? '' : text;
  }

  // ── Board #203: the server's state, its basis and the one next step ──
  // Read as sent (backends-view.ts rowState); a row without one is an older
  // server, and the section then renders exactly what it did before.
  const states = $derived(new Map(rows.map((b) => [b.name, rowState(b)])));
  const stated = $derived(rows.some((b) => states.get(b.name)));
  const sum = $derived(report?.summary ?? null);
  const stamp = (secs) => {
    const d = new Date(secs * 1000), now = new Date();
    const same = d.toDateString() === now.toDateString();
    return same ? clock(d.getTime()) : `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')} ${clock(d.getTime())}`;
  };
  function basisWords(st) {
    const k = st.basis;
    if (k.kind === 'cli') return k.via ? fill('backendsBasisCli', { via: k.via }) : t('backendsBasisCliBare');
    if (k.kind === 'credential') return fill('backendsBasisCredential', { via: k.via ?? '' });
    if (k.kind === 'app') return fill('backendsBasisApp', { via: k.via ?? '' });
    if (k.kind === 'tested') return fill('backendsBasisTested', { time: stamp(k.at), how: k.via ? fill('backendsBasisCli', { via: k.via }) : t('backendsBasisCliBare') });
    return '';
  }
  /** The card's sentence: the state, with its basis in words. */
  function say(b, st) {
    const k = st.basis;
    if (st.unreadable) return fill('backendsSayUnreadable', { b: b.name });
    switch (st.state) {
      case 'answered': return fill('backendsSayAnswered', { b: b.name, time: stamp(k.at), a: k.agent });
      case 'ready': return fill('backendsSayReady', { b: b.name, basis: basisWords(st) });
      case 'sign_in': return k.kind === 'none_found' ? fill('backendsSayNoneFound', { b: b.name }) : fill('backendsSaySignedOut', { b: b.name });
      case 'set_key': return fill('backendsSayNeedsKey', { b: b.name, names: k.kind === 'env_missing' ? k.names.join(t('backendsOr')) : b.program ?? b.name });
      case 'unverified': return fill('backendsSayUnverified', { b: b.name, why: k.code ? reason(k.code) : (k.via ?? '') });
      case 'test': return fill('backendsSayTest', { b: b.name });
      case 'install': return fill('backendsSayInstall', { b: b.name });
      default: return fill('backendsSayCheck', { b: b.name, reason: k.kind === 'reason' ? reason(k.code) : t('backendsReasonUnknown') });
    }
  }
  /** What the basis adds below the sentence, when the sentence does not say it. */
  function basisNote(st) {
    const k = st.basis;
    if (k.kind === 'signed_out') return reason(k.code);
    if (k.kind === 'tested' && !k.signed_in) return fill('backendsBasisTestedOut', { time: stamp(k.at) });
    if (k.kind === 'env_missing' && st.state === 'sign_in') return fill('backendsBasisNotSet', { names: k.names.join(t('backendsOr')) });
    return '';
  }
  /** The one line a person runs: the server's line, or the export line a
   * shell-file step adds (a key backend, D2 A); never a value. */
  function lineOf(st) {
    if (st.next.line) return st.next.line;
    const edit = st.next.steps?.find((s) => s.step === 'edit_shell_file' || s.step === 'add_to_login_shell');
    return edit ? `export ${edit.name}=` : null;
  }
  function stepWords(s) {
    if (s.step === 'run_line') return t('backendsStepRunLine');
    if (s.step === 'type') return fill('backendsStepType', { text: s.text });
    if (s.step === 'follow_setup') return t('backendsStepFollowSetup');
    if (s.step === 'edit_shell_file') return fill('backendsStepEditShell', { path: s.path });
    if (s.step === 'add_to_login_shell') return t('backendsStepLoginShell');
    if (s.step === 'install_zsh') return t('backendsStepInstallZsh');
    return t('backendsStepReturn');
  }
  async function copyLine(name, line) {
    const ok = await copyText(line);
    if (alive) copied = { name, ok };
  }
  const status = $derived(
    cap === 'unknown' ? t('backendsWaitingConnection')
    : needsUpdate ? t('backendsNeedsUpdate')
    : running === 'refresh' ? t('backendsChecking')
    : refreshDidFail ? fill('backendsCouldNotCheck', { reason: failure.reason })
    : report ? fill('backendsCheckedAt', { time: clock(report.at) }) : '');
</script>

{#snippet fact(label, state, value, detail, path = '')}
  <div class="preference-row fact">
    <div class="pref-label"><span class="config-field-label">{label}</span></div>
    <div class="pref-control fact-value">
      <span class="fact-line"><span class="fact-dot" class:live-dot={stateIsLive(factDot(state))} style:background={stateDotColor(factDot(state))} aria-hidden="true"></span><span class="fact-text">{value}</span></span>
      {#if path}<span class="fact-path">{path}</span>{/if}
      {#if detail}<span class="config-note">{detail}</span>{/if}
    </div>
  </div>
{/snippet}

{#snippet testButton(b, variant)}
  <CommandButton icon="zap" label={t('backendsTest')} {variant} pending={running === 'test' && runningName === b.name}
    disabled={cap !== 'present' || !active || (!!running && !(running === 'test' && runningName === b.name))} onclick={() => run('test', b.name)} />
{/snippet}

{#snippet testFailure(b)}
  {#if failure?.action === 'test' && failure.name === b.name}
    <p class="config-error" role="alert">{fill('backendsTestFailed', { reason: failure.reason })}</p>
    {#if failureHint}<p class="config-note">{t(failureHint)}</p>{/if}
  {/if}
{/snippet}

<!-- The three facts of one backend (board #492): today's whole row, and since
     board #203 the card's Details. -->
{#snippet facts(b)}
  {@const hints = rowHints(b)}
  {@render fact(t('backendsInstalled'), b.installed?.state, installedText(b), why(b.installed, installedText(b)), b.installed?.path ?? '')}
  {@render fact(t('backendsSetUp'), b.set_up?.state, setUpText(b.set_up), why(b.set_up, setUpText(b.set_up)))}
  {@render fact(t('backendsAnswers'), b.answers?.state, answersText(b.answers), why(b.answers, answersText(b.answers)))}
  {#each hints as h (h.key)}<p class="config-note b-hint">{fill(h.key, { program: h.program, name: h.names.join(t('backendsOr')) })}</p>{/each}
  {#if testable(b) || tested?.name === b.name}<p class="config-note">{fill('backendsTestNote', { program: b.program ?? b.name })}</p>{/if}
  {#if tested?.name === b.name}<p class="config-note">{fill('backendsTestedAt', { time: clock(tested.at) })}</p>{/if}
{/snippet}

<!-- How to take the step (board #203): where the install was measured, the
     ONE line to run as selectable text, and numbered steps where it is more
     than one command. Until the terminal action exists (slice 3) the line is
     copied, never typed or run. -->
{#snippet howTo(st)}
  {@const install = st.next.install}
  {#if install}
    {#if install.here && install.measured && install.dir}
      <p class="config-note">{fill('backendsMeasured', { version: install.measured.version, date: install.measured.date, dir: install.dir })}</p>
    {:else if !install.here}
      <p class="config-note">{t('backendsNotMeasuredHere')}</p>
      <span class="b-text">{install.url}</span>
    {/if}
  {/if}
  {#if st.next.line}<code class="b-line">{st.next.line}</code>{/if}
  {#if st.next.steps?.length}
    <ol class="b-steps">
      {#each st.next.steps as s, i (i)}
        <li>{stepWords(s)}{#if s.step === 'edit_shell_file' || s.step === 'add_to_login_shell'}<code class="b-line">export {s.name}=</code>{/if}</li>
      {/each}
    </ol>
  {/if}
{/snippet}

<!-- Board #214: a key the app can take leads the step (rulings 214-1, 214-2). On a harness card, which way leads
     is the Settings block's (its door's state): (a) can: Set here, opening that block's own dialog; (b) cannot: the
     encrypted connection or the server's tmm line, never a dead button; not known (the list pending or failed):
     today's step, so no cause is named that may be wrong. On the front page (no door) the words point at the card. The CLI's own way follows as "Or", unfolded:
     the shell file for a key backend, the CLI's login where it has one. -->
{#snippet appStep(b, st)}
  {@const app = st.next.app}
  {@const name = app.names[0]}
  {#if keyDoor?.state(name) === 'can'}
    <p class="b-say-text">{fill('backendsStepSetHere', { name, b: b.name })}</p>
    <div class="b-act"><CommandButton variant="primary" icon="key" label={fill('backendsStepSetButton', { name })} onclick={() => keyDoor.open(name)} /></div>
  {:else if !keyDoor}
    <!-- The front page has no Settings block (ruling 214-2 (2)): words only, pointing at the card. -->
    <p class="b-say-text">{fill('backendsStepSetInCard', { name, b: b.name })}</p>
  {:else}
    <p class="b-say-text">{fill('backendsStepSetSealed', { name })}</p>
    <code class="b-line">{app.cli}</code>
    <div class="b-act"><CommandButton variant="primary" icon="copy" label={copied?.name === b.name ? t(copied.ok ? 'copied' : 'copyFailed') : t('copy')} onclick={() => copyLine(b.name, app.cli)} /></div>
  {/if}
  <p class="config-note">{st.next.line ? fill('backendsStepOrLogin', { b: b.name }) : t('backendsStepOrTerminal')}</p>
  {@render howTo(st)}
{/snippet}

<!-- The ONE action. A line a person runs is copied (the primary until the
     terminal action, slice 3); Refresh is the bar's own button. -->
{#snippet action(b, st)}
  {@const line = lineOf(st)}
  {#if st.next.action === 'test'}
    {@render testButton(b, 'primary')}
  {:else if st.next.action === 'new_agent'}
    {#if onNewAgent}<CommandButton variant="primary" icon="plus" label={t('agentsNew')} onclick={() => onNewAgent(b.name)} />{/if}
  {:else if st.next.action !== 'refresh' && line}
    <CommandButton variant="primary" icon="copy" label={copied?.name === b.name ? t(copied.ok ? 'copied' : 'copyFailed') : t('copy')} onclick={() => copyLine(b.name, line)} />
  {/if}
{/snippet}

<!-- What the backend reads: a path or a variable NAME and its presence,
     never a value and never opened (design §2.4: every one may hold a secret). -->
{#snippet reads(b)}
  {@const r = readFiles(b)}
  {#if r.files.length || r.vars.length}
    <div class="b-reads">
      <span class="config-field-label">{t('backendsReads')}</span>
      {#if r.files.length}<p class="config-note">{t('backendsSecretFile')}</p>{/if}
      <ul class="b-list">
        {#each r.files as f (f.path)}<li><span class="b-text">{f.path}</span> · {t(f.present === true ? 'backendsPresent' : f.present === false ? 'backendsAbsent' : 'backendsCannotTell')}</li>{/each}
        {#each r.vars as v (v.name)}<li><span class="b-text">{v.name}</span> · {t(v.set === true ? 'backendsVarSet' : v.set === false ? 'backendsVarNotSet' : 'backendsCannotTell')}</li>{/each}
      </ul>
    </div>
  {/if}
{/snippet}

<!-- When the rows were checked and the way to check again: the same line on
     the desktop, in a card and above the phone's rows (ruling 203-2 (4)). -->
{#snippet bar()}
  <div class="b-bar">
    <p class="config-note b-status" class:config-error={refreshDidFail || needsUpdate} role="status">
      {status}{#if report && (cap === 'unknown' || refreshDidFail)}{' '}{fill('backendsShowingFrom', { time: clock(report.at) })}{/if}
    </p>
    <CommandButton icon="refresh" label={t('backendsRefresh')} pending={running === 'refresh'}
      disabled={cap !== 'present' || !active || (!!running && running !== 'refresh')} onclick={() => run('refresh')} />
  </div>
  {#if refreshDidFail && failureHint}<p class="config-note">{t(failureHint)}</p>{/if}
{/snippet}

{#snippet sumLines()}
  {#if sum}
    <p class="b-sum">{fill('backendsSummary', { r: sum.ready, n: sum.total })}</p>
    {#if sum.unverified.length}<p class="config-note">{fill('backendsNotVerifiedLine', { names: sum.unverified.join(', ') })}</p>{/if}
  {/if}
{/snippet}

{#if summary}
  <!-- Above the harness rows (board #203): the server's summary; the row's
       word is the step, so no Next steps list here. -->
  <div class="b-summary">
    {@render bar()}
    {@render sumLines()}
  </div>
{:else}
{#if head}
  <div class="page-head config-page-head">
    <div class="config-head-inner">
      {#if onBack}<CommandButton variant="icon" icon="chevron-left" label={t('back')} onclick={onBack} />{/if}
      <h1>{t('backendsTitle')}<ServerTag name={tag} /></h1>
    </div>
  </div>
{/if}
<div class="backends subtle-scroll" class:embedded={!!only}>
  <div class="config-form">
    {#if !only}<p class="config-note">{t('backendsScope')}</p>{/if}
    {#if cap === 'absent'}<p class="config-note">{t('backendsNoCheck')}</p>{/if}
    {@render bar()}
    {#if report?.baseline}<p class="config-note">{fill('backendsBaseline', { reason: reason(report.baseline) })}</p>{/if}
    {#if stated && !only}
      <!-- The front page (board #203): the server's summary and its Next
           steps, one item per backend in the server's order. -->
      {@render sumLines()}
      {#if sum?.next.length}
        <section class="config-section b-next" aria-label={t('backendsNextSteps')}>
          <span class="config-field-label">{t('backendsNextSteps')}</span>
          {#each sum.next.flatMap((g) => g.names) as name (name)}
            {@const b = rows.find((r) => r.name === name)}
            {@const st = b ? states.get(name) : null}
            {#if b && st}
              <div class="preference-row b-step" aria-label={name}>
                <div class="pref-label b-step-text"><span class="b-say-text">{say(b, st)}</span>{#if st.next.app}{@render appStep(b, st)}{:else}{@render howTo(st)}{/if}{@render testFailure(b)}</div>
                <div class="pref-control b-step-act">{@render action(b, st)}</div>
              </div>
            {/if}
          {/each}
        </section>
      {/if}
    {:else}
    {#each rows as b (b.name)}
      {@const st = states.get(b.name)}
      {#if st}
        <!-- A harness editor's ONE card (board #203): the state in a sentence
             with its basis, the line and its steps, the one action, what it
             reads, and the three facts folded under Details. -->
        <section class="config-section b-card" aria-label={b.name}>
          <p class="b-say"><span class="fact-dot" class:live-dot={stateIsLive(stateDot(st.state))} style:background={stateDotColor(stateDot(st.state))} aria-hidden="true"></span><span class="b-say-text">{say(b, st)}</span></p>
          {#if basisNote(st)}<p class="config-note">{basisNote(st)}</p>{/if}
          {#if st.next.app && keyDoor && keyDoor.state(st.next.app.names[0]) !== 'unknown'}
            {@render appStep(b, st)}
          {:else}
            {@render howTo(st)}
            <div class="b-act">{@render action(b, st)}</div>
          {/if}
          {@render testFailure(b)}
          {@render reads(b)}
          <details class="fold" bind:open={detailsOpen}>
            <summary><span class="flip" class:on={detailsOpen}><Icon name="chevron-down" size={11} /></span>{t('backendsDetails')}{#if b.installed?.version}{' · '}{b.installed.version}{/if}</summary>
            <div class="b-details">{@render facts(b)}</div>
          </details>
        </section>
      {:else}
      <section class="config-section backend" aria-label={b.name}>
        <div class="b-head">
          {#if icon(b.name)}<img class="ava" src={icon(b.name)} alt="" />{/if}
          <strong class="b-name">{b.name}</strong>
          {#if testable(b) || tested?.name === b.name}
            <span class="b-test">{@render testButton(b, 'secondary')}</span>
          {/if}
        </div>
        {@render facts(b)}
        {@render testFailure(b)}
      </section>
      {/if}
    {/each}
    {/if}
  </div>
</div>
{/if}

<style>
  .backends { flex: 1; min-height: 0; overflow-y: auto; --config-pref-value: var(--config-editor-width); }
  /* Inside the editor's own scroller (board #90): part of the form, no second scroll. */
  .backends.embedded { flex: none; overflow: visible; }
  .backends.embedded .config-form { padding: 0; }
  .b-bar { display: flex; align-items: center; gap: var(--config-field-gap); flex-wrap: wrap; }
  .b-status { flex: 1 1 200px; min-width: 0; margin: 0; overflow-wrap: anywhere; }
  .backends p { margin: 0; }
  .backend { display: flex; flex-direction: column; min-width: 0; }
  .b-head { display: flex; align-items: center; gap: 8px; min-height: var(--control-height); }
  .b-name { flex: 1; min-width: 0; overflow-wrap: anywhere; font: 600 var(--fs-body)/1.3 var(--font-display); color: var(--text); }
  .b-test { margin-left: auto; flex: none; }
  .fact-value { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  /* Compact: a long fact wraps beside its label instead of dropping under it
     (the shared row wraps at max-content, which suits a control, not text). */
  @media (max-width: 760px) { .preference-row > .fact-value { flex: 1 1 0; } }
  .fact-line { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .fact-dot { flex: none; width: 7px; height: 7px; border-radius: 50%; transition: background var(--t-fast); }
  .fact-text { min-width: 0; overflow-wrap: anywhere; color: var(--text); font-size: var(--fs-ui); }
  /* The program the check found, as text a person can select and copy on
     every layout (reviewer (c)): never hover-only, never cut off. */
  .fact-path {
    min-width: 0; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text;
    font: var(--fs-sub)/1.4 var(--font-mono); color: var(--text2);
  }
  /* The server's summary, the Next steps and a harness's card (Backends slice 2). */
  .b-summary { display: flex; flex-direction: column; gap: 2px; min-width: 0; padding: var(--config-label-gap) var(--config-padding); }
  .b-summary p { margin: 0; }
  .b-sum { margin: 0; color: var(--text); font: 600 var(--fs-body)/1.4 var(--font-display); }
  .b-next, .b-card, .b-details, .b-reads { display: flex; flex-direction: column; min-width: 0; }
  .b-card, .b-reads { gap: var(--config-label-gap); }
  .b-say { display: flex; align-items: center; gap: 8px; min-width: 0; color: var(--text); font: 600 var(--fs-body)/1.4 var(--font-ui); }
  .b-say-text { min-width: 0; overflow-wrap: anywhere; color: var(--text); font-size: var(--fs-ui); }
  .b-say .b-say-text { font: inherit; }
  .b-step-text { display: flex; flex-direction: column; gap: 4px; }
  /* A step's words take the row; its one action keeps its own width. */
  .preference-row.b-step { grid-template-columns: minmax(0, 1fr) max-content; }
  .b-step-act { display: flex; justify-content: flex-end; }
  .b-act { display: flex; flex-wrap: wrap; gap: 8px; }
  /* The line a person runs and every path or NAME: selectable text, never cut off. */
  .b-line {
    display: block; min-width: 0; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text;
    padding: var(--config-label-gap) var(--config-field-gap); border-radius: var(--control-radius);
    background: var(--surface2); color: var(--text); font: var(--fs-sub)/1.5 var(--font-mono);
  }
  .b-text { min-width: 0; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; color: var(--text); font-family: var(--font-mono); }
  .b-steps { display: flex; flex-direction: column; gap: 4px; margin: 0; padding-left: 1.4em; color: var(--text); font: var(--fs-ui)/1.5 var(--font-ui); }
  .b-list { display: flex; flex-direction: column; gap: 2px; margin: 0; padding: 0; list-style: none; color: var(--text2); font: var(--fs-sub)/1.5 var(--font-ui); }
</style>
