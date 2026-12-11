<script lang="ts">
  // Board #239 (G1, rulings 239-1 to 239-10): the owner's probe, opened from a long-press (or a right-click) on the
  // 'TeamMux' row of Settings › About and from nowhere else; removed whole after the gate. ONE owner, the Probe
  // in g1-probe.ts, holds the one phase; this dialog only shows it and hands it the person's acts.
  import Dialog from '../ui/Dialog.svelte';
  import CommandButton from '../ui/CommandButton.svelte';
  import { i18n, t } from '../core/i18n.svelte.ts';
  import { g1Word } from './g1-words.ts';
  import { copyText } from '../core/clipboard.ts';
  import { isAndroid, isTauri, isTauriDesktop, tauriReady } from '../core/platform.ts';
  import { formatBuild, uiBuild } from '../core/build-info.ts';
  import { keypair, loadNoise } from '../core/noise.ts';
  import { localServer } from './server-mode.svelte.ts';
  import { diagLog } from '../core/rpc-diag.ts';
  import { deviceDeps, Probe, report, storageOf, wasmCell, type Platform, type ProbeDeps, type ProbeView, type StorageCell } from './g1-probe.ts';

  // `busy`: an operation is under way; the host's Back does nothing then (ruling 239-8 (S)). `deps` is the
  // stores, the clock and the end (the device's by default; the mount rows pass fakes).
  let { onclose, busy = $bindable(false), deps = deviceDeps(async () => {
    await tauriReady;
    await window.__TAURI__?.core.invoke('g1_probe_end');
  }), canRun = isTauri }: { onclose: () => void; busy?: boolean; deps?: ProbeDeps; canRun?: boolean } = $props();
  const w = (key: Parameters<typeof g1Word>[1]) => g1Word(i18n.lang, key);

  const platform: Platform = isAndroid ? 'android' : isTauriDesktop ? (/Mac/u.test(navigator.userAgent) ? 'mac' : 'desktop') : 'browser';
  // svelte-ignore state_referenced_locally
  let view = $state<ProbeView>({ phase: 'idle', tally: { runs: [] }, secondsLeft: 0, unrecorded: [], unreadable: [] });
  // svelte-ignore state_referenced_locally
  const probe = new Probe(deps, (v) => { view = v; busy = v.phase !== 'idle'; });
  // Each cell its own state, 'pending' until it answers (ruling 239-11 (5)).
  let storage = $state<StorageCell>({ state: 'pending' });
  let wasm = $state('pending');
  let copied = $state(false);
  // Board #266, TEMPORARY: the last 20 RPC diagnostics, as selectable text (the copy road is not yet seen on his phone).
  const diagText = diagLog.text();
  let diagCopied = $state<boolean | null>(null);
  let secondsLeft = $state(0);
  const idle = $derived(view.phase === 'idle');
  const text = $derived(report(view.tally, {
    build: formatBuild(uiBuild), platform, origin: location.origin, secure: globalThis.isSecureContext === true, subtle: !!globalThis.crypto?.subtle,
    ua: navigator.userAgent, storage, wasm, runError: view.runError, unrecorded: view.unrecorded, unreadable: view.unreadable,
  }));
  // Ruling 239-3 (3): in the desktop app the embedded gateway runs in THIS process (lib.rs run(): the server's
  // thread is spawned in the app), so ending the app ends it too.
  const embedded = $derived(localServer.mode?.mode === 'embedded');

  // Each cell on its own (ruling 239-4): the fold, the storage answers and the WASM cell never hide one another.
  void probe.open();
  void storageOf(navigator).then((v) => { storage = v; }, () => { storage = { present: false }; });
  void wasmCell(() => loadNoise(), keypair, () => performance.now()).then((v) => { wasm = v; });

  // The page leaving the front is the probe's to judge (239-5 (b)); the listeners belong to this dialog, one pair,
  // removed only when it goes. A dialog that goes is gone for the probe: no end after it (239-4).
  $effect(() => {
    const onVisibility = () => { if (document.visibilityState === 'hidden') probe.hidden(); };
    const onPagehide = () => { probe.hidden(); };
    document.addEventListener('visibilitychange', onVisibility);
    window.addEventListener('pagehide', onPagehide);
    const tick = setInterval(() => { secondsLeft = Math.max(0, secondsLeft - 1); }, 1000);
    return () => {
      probe.gone();
      clearInterval(tick);
      document.removeEventListener('visibilitychange', onVisibility);
      window.removeEventListener('pagehide', onPagehide);
    };
  });
  $effect(() => { if (view.phase === 'waiting') secondsLeft = view.secondsLeft; });

  /** Close, Escape, the scrim and Back act only when idle (ruling 239-10 (A)). */
  function close() { if (probe.canClose()) onclose(); }
  function start() { if (canRun) void probe.start(); }
  const note = $derived(view.phase === 'ending' ? w('ending')
    : view.phase === 'marker' || view.phase === 'waiting' || view.phase === 'writing' || view.phase === 'written' ? w('waiting').replace('{s}', String(secondsLeft))
    : view.last && view.last !== 'survived' && view.last !== 'lost' && view.last !== 'lost-or-cut-short' ? w('aborted') : w('hint'));
</script>

<Dialog label={w('title')} busy={!idle} oncancel={close}>
  <h2>{w('title')}</h2>
  <p class="dlg-note" role="status">{note}</p>
  {#if embedded}<p class="dlg-note" role="note">{w('embedded')}</p>{/if}
  {#each view.unrecorded as n (n)}<p class="dlg-error" role="alert">{w('unrecorded').replace('{n}', String(n))}</p>{/each}
  <pre class="g1-text">{text}</pre>
  <div class="dlg-actions"><CommandButton label={diagCopied === true ? t('copied') : diagCopied === false ? t('copyFailed') : t('hubCopyDiagnostic')} onclick={async () => { diagCopied = await copyText(diagText); }} /></div>
  <pre class="dlg-detail" data-diag>{diagText || '-'}</pre>
  <div class="dlg-actions">
    <CommandButton label={t('close')} onclick={close} disabled={!idle} />
    <CommandButton label={copied ? t('copied') : t('copy')} onclick={async () => { copied = await copyText(text); }} />
    <CommandButton label={w('run')} variant="primary" disabled={!canRun || !idle} onclick={start} />
  </div>
</Dialog>

<style>
  .g1-text { margin: 0; font-family: var(--font-mono); font-size: var(--fs-meta); white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
</style>
