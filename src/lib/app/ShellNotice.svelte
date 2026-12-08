<script lang="ts">
  // The app shell's ONE bar (board #211, ruling 211-4): a same-boot loss of the bound server's
  // tmux server, on whatever page the person lands, read from the restore's own door
  // (`project_restore {loss}`: no session, and no plan when nothing is lost); otherwise the PWA
  // install offer. Never two bars: the loss wins, because it
  // is the one that needs a person's act. Restore asks first (the one confirm, naming every
  // project the run brings back); Dismiss hides the notice and deletes nothing (a run still works).
  import { t } from '../core/i18n.svelte.ts';
  import { single } from '../core/poll.ts';
  import { stateDotColor, stateIsLive } from '../hub/hub.ts';
  import NoticeBar from '../ui/NoticeBar.svelte';
  import InstallPrompt from '../ui/InstallPrompt.svelte';
  import CommandButton from '../ui/CommandButton.svelte';
  import ConfirmDialog from '../ui/ConfirmDialog.svelte';

  type Loss = { at: number; gen: number; projects: { name: string; windows: number; agents: string[] }[] };
  type Act = (action: 'run' | 'dismiss', lossGen?: number, lossNames?: string[]) => Promise<Record<string, unknown>>;
  type Read = () => Promise<Record<string, unknown>>;
  type Pushed = { from?: string; body?: string };
  type Runtime = {
    api: { projectRestore: Act; restoreLoss: Read };
    connection?: { addTeamMessageListener?: (fn: (m: Pushed) => void) => void; removeTeamMessageListener?: (fn: (m: Pushed) => void) => void };
  };
  // The bound server's runtime (App's `bound`); the shell subscribes itself (ruling 211-15 P2-3).
  let {
    runtime = () => undefined,
    server = '',
    connected = false,
    compact = false,
  }: { runtime?: () => Runtime | undefined; server?: string; connected?: boolean; compact?: boolean } = $props();
  const restore = () => runtime()?.api.projectRestore;
  const reader = () => runtime()?.api.restoreLoss;
  const listen = (fn: (m: Pushed) => void) => {
    const c = runtime()?.connection;
    c?.addTeamMessageListener?.(fn);
    return () => c?.removeTeamMessageListener?.(fn);
  };

  let loss = $state<Loss | null>(null);
  // Ruling 211-11: the confirm is PINNED to the server, the loss and the names it shows; any change
  // closes it and sends nothing, and the run carries the pinned loss (the server refuses it when
  // that loss no longer stands).
  let pinned = $state<{ server: string; gen: number; names: string[] } | null>(null);
  let busy = $state(false);
  let error = $state('');
  const namesOf = (l: Loss | null) => l?.projects.map((p) => p.name) ?? [];
  const same = (a: string[], b: string[]) => a.length === b.length && a.every((n, i) => n === b[i]);
  const names = $derived(namesOf(loss).join(', '));
  const time = $derived(loss ? new Date(loss.at * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : '');

  // Ruling 211-8 / 211-14: the notice belongs to the server it was read from, and its read is
  // owned as every read is (hub-feed.md § One read of a kind in flight per context): ONE loader
  // (core/poll.ts) keyed by the bound server. The task reads the CURRENT server when it starts, an
  // answer for a server that is no longer bound is dropped, and the confirm's pin uses the same key.
  let shownFrom = '';
  async function readLoss() {
    const from = server, call = reader();
    if (!call) { loss = null; pinned = null; return; }
    let l: Loss | null = null;
    try {
      const answer = await call();
      l = (answer.loss as Loss | null | undefined) ?? null;
    } catch {
      // An older server, or none: no notice (it never says a loss it cannot read).
    }
    if (from !== server) return;
    loss = l && l.projects.length ? l : null;
    shownFrom = from;
    if (pinned && (!loss || pinned.server !== from || pinned.gen !== loss.gen || !same(pinned.names, namesOf(loss)))) pinned = null;
  }
  const loader = single(readLoss, () => server);
  $effect(() => () => loader.dispose());
  // Ruling 211-9 (C): no timer. Read at every connect and server switch, and again when the
  // server's own line arrives (a loss told, a restore reported, a dismiss, an end): one meta read.
  // A switch drops the shown notice and an open confirm AT ONCE, before the new server answers
  // (validator-2 on 84b167bc: A's confirm stayed open across the switch and Confirm ran on B).
  $effect(() => {
    void server;
    if (shownFrom !== server) { loss = null; pinned = null; error = ''; }
    if (!connected) { loss = null; pinned = null; return; }
    void loader();
    return listen((m) => { if (m.from === 'tmm' && /^\[tmm\] /u.test(m.body ?? '')) void loader(); });
  });

  function ask() {
    if (!loss) return;
    error = '';
    pinned = { server, gen: loss.gen, names: namesOf(loss) };
  }

  async function act(action: 'run' | 'dismiss') {
    const call = restore();
    const pin = action === 'run' ? pinned : loss ? { server, gen: loss.gen, names: namesOf(loss) } : null;
    // The action goes only to the server, and the loss, that are on screen.
    if (!call || !pin || pin.server !== server || shownFrom !== server || !loss || loss.gen !== pin.gen) { pinned = null; return; }
    busy = true;
    error = '';
    try {
      // The names travel as the list they are, never re-split from a label (validator-2 on 4b28d565:
      // 'Alpha, Inc.' was sent as two names).
      await call(action, pin.gen, action === 'run' ? pin.names : undefined);
      pinned = null;
      await loader();
    } catch (e) {
      error = t('lossFailed').replace('{reason}', e instanceof Error ? e.message : String(e));
      // The server refused what this confirm said: read what stands now (the bar follows it).
      void loader();
    } finally {
      busy = false;
    }
  }
</script>

{#if loss}
  <NoticeBar kind="standing" label={t('lossTitle').replace('{time}', time)}>
    <div class="loss-body" data-server-loss>
      <div class="loss-title"><span class="loss-dot" class:live-dot={stateIsLive('waiting')} style:background={stateDotColor('waiting')}></span>{t('lossTitle').replace('{time}', time)}</div>
      <div class="loss-desc">{t('lossNote').replace('{projects}', names)}</div>
    </div>
    <div class="loss-actions">
      <CommandButton variant="primary" label={t('lossRestore')} onclick={ask} />
      <CommandButton variant="secondary" label={t('lossDismiss')} onclick={() => act('dismiss')} />
    </div>
  </NoticeBar>
  <ConfirmDialog open={pinned !== null} {busy} {error} {compact} danger={false} confirmIcon="check"
    title={t('lossConfirmTitle')} note={t('lossConfirmNote').replace('{projects}', pinned?.names.join(', ') ?? '')}
    confirmLabel={t('lossRestore')} onconfirm={() => act('run')} oncancel={() => { pinned = null; }} />
{:else}
  <InstallPrompt />
{/if}

<style>
  /* The content follows the install offer's own (ui/InstallPrompt): a body that keeps a readable
     measure, the actions at the end of the line or wrapped to their own. */
  .loss-body { flex: 1 1 0; min-width: 9em; overflow-wrap: anywhere; }
  .loss-title { font-size: var(--fs-body); font-weight: 600; color: var(--text); display: flex; align-items: center; gap: 0.5em; }
  .loss-dot { width: 0.5em; height: 0.5em; border-radius: 50%; flex-shrink: 0; }
  .loss-desc { font-size: var(--fs-sub); color: var(--text2); margin-top: 2px; line-height: 1.35; }
  .loss-actions { display: flex; align-items: center; gap: 6px; flex-shrink: 0; margin-left: auto; }
</style>
