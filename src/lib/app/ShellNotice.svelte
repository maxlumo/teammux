<script lang="ts">
  // The app shell's ONE bar (board #211, ruling 211-4): a same-boot loss of the bound server's
  // tmux server, on whatever page the person lands, read from the restore's own door
  // (`project_restore {loss}`: no session, and no plan when nothing is lost); otherwise the PWA
  // install offer. Never two bars: the loss wins, because it
  // is the one that needs a person's act; then a device notice of the gateway (board #250: enrolled,
  // revoked, reuse, key_changed, all STANDING); then the install offer. Restore asks first (the one confirm, naming every
  // project the run brings back); Dismiss hides the notice and deletes nothing (a run still works).
  import { t } from '../core/i18n.svelte.ts';
  import { single } from '../core/poll.ts';
  import { stateDotColor, stateIsLive } from '../hub/hub.ts';
  import { DEVICES, lacksCap } from '../core/login-caps.ts';
  import NoticeBar from '../ui/NoticeBar.svelte';
  import InstallPrompt from '../ui/InstallPrompt.svelte';
  import CommandButton from '../ui/CommandButton.svelte';
  import ConfirmDialog from '../ui/ConfirmDialog.svelte';

  type Loss = { at: number; gen: number; projects: { name: string; windows: number; agents: string[] }[] };
  type Act = (action: 'run' | 'dismiss', lossGen?: number, lossNames?: string[]) => Promise<Record<string, unknown>>;
  type Read = () => Promise<Record<string, unknown>>;
  type Pushed = { from?: string; body?: string };
  type Runtime = {
    api: { projectRestore: Act; restoreLoss: Read; devicesList?: Read; devicesDismiss?: (upto: number) => Promise<unknown> };
    connection?: {
      addTeamMessageListener?: (fn: (m: Pushed) => void) => void; removeTeamMessageListener?: (fn: (m: Pushed) => void) => void;
      addDevicesChangedListener?: (fn: () => void) => void; removeDevicesChangedListener?: (fn: () => void) => void;
      getCaps?: () => string[] | undefined;
    };
  };
  type DeviceNotice = { id: number; at: number; kind: string; device: string | null; by: string | null };
  type Shown = { notice: DeviceNotice; more: number; upto: number; dismissible: boolean; names: Map<string, string> };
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

  // Board #250: the device notice, read as the loss is (ONE loader keyed by the bound server, at connect,
  // at a switch and on the gateway's `devices_changed` push), only from a server that announces `devices`.
  // Dismiss is offered only when the server says this session is an admin and the notice is not about it.
  // Only an ANSWER changes what stands: a failed read keeps the notice for its server (ruling 250-5 (2)).
  // The most serious stands first (the gateway's key changed, a key used out of turn, then the rest),
  // newest within a kind (ruling 250-5 (3)).
  const SERIOUS: Record<string, number> = { key_changed: 0, reuse: 1 };
  const rank = (n: DeviceNotice) => SERIOUS[n.kind] ?? 2;
  let device = $state<Shown | null>(null);
  let deviceFrom = '';
  async function readDevices() {
    const from = server, call = runtime()?.api.devicesList;
    if (!call || lacksCap(runtime()?.connection?.getCaps?.(), DEVICES)) { device = null; return; }
    let shown: Shown | null = null;
    try {
      const answer = await call();
      const notices = (Array.isArray(answer.notices) ? answer.notices : []) as (DeviceNotice & { dismissed_at?: number | null })[];
      const open = notices.filter((n) => n && typeof n.id === 'number' && n.dismissed_at == null).sort((a, b) => rank(a) - rank(b) || b.id - a.id);
      const you = (answer.you ?? {}) as { admin?: boolean; device?: string | null };
      const names = new Map<string, string>();
      for (const d of (Array.isArray(answer.devices) ? answer.devices : []) as { id?: string; name?: string }[]) if (d?.id && d.name) names.set(d.id, d.name);
      if (open.length) shown = { notice: open[0]!, more: open.length - 1, upto: open[0]!.id, dismissible: you.admin === true && open[0]!.device !== you.device, names };
    } catch {
      // A failed read says nothing new: what stood for this server stands.
      return;
    }
    if (from !== server) return;
    device = shown;
    deviceFrom = from;
  }
  const devices = single(readDevices, () => server);
  $effect(() => () => devices.dispose());
  $effect(() => {
    void server;
    if (deviceFrom !== server) device = null;
    if (!connected) { device = null; return; }
    void devices();
    const c = runtime()?.connection;
    const again = () => { void devices(); };
    c?.addDevicesChangedListener?.(again);
    return () => c?.removeDevicesChangedListener?.(again);
  });
  const deviceWords = $derived.by(() => {
    if (!device) return '';
    const n = device.notice, name = (id: string | null) => (id ? device!.names.get(id) ?? id : '');
    const by = n.by === 'host' ? t('devHost') : n.by === 'token' ? t('devToken') : name(n.by);
    const when = new Date(n.at * 1000);
    const clock = when.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    // A notice can stand for days: its day is said when it is not today.
    const at = when.toDateString() === new Date().toDateString() ? clock : `${when.toLocaleDateString([], { month: 'short', day: 'numeric' })} ${clock}`;
    const key = ({ enrolled: 'devEnrolled', revoked: 'devRevoked', reuse: 'devReuse', key_changed: 'devKeyChanged' } as Record<string, string>)[n.kind] ?? 'devRevoked';
    return t(key).replace('{name}', name(n.device)).replace('{by}', by).replace('{time}', at);
  });
  async function dismissDevice() {
    const call = runtime()?.api.devicesDismiss;
    if (!call || !device || deviceFrom !== server) return;
    try { await call(device.upto); } catch { /* the server's refusal: the bar re-reads what stands */ }
    await devices();
  }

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
{:else if device}
  <NoticeBar kind="standing" label={deviceWords}>
    <div class="loss-body" data-device-notice>
      <div class="loss-title"><span class="loss-dot" class:live-dot={stateIsLive('waiting')} style:background={stateDotColor('waiting')}></span>{deviceWords}</div>
      {#if device.more || !device.dismissible}
        <div class="loss-desc">{device.more ? t('devMore').replace('{n}', String(device.more)) : ''}{device.more && !device.dismissible ? ' · ' : ''}{device.dismissible ? '' : t('devDismissOnHost')}</div>
      {/if}
    </div>
    {#if device.dismissible}
      <div class="loss-actions">
        <CommandButton variant="secondary" label={t('lossDismiss')} onclick={dismissDevice} />
      </div>
    {/if}
  </NoticeBar>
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
