<script lang="ts">
  // Server system vitals corner — board #56 「服务端系统状态显示」.
  //
  // DELIBERATELY DUMB about transport: the `load` callback is INJECTED by
  // whoever mounts this (App wires it to the `system_status` RPC in its own
  // two-line integration — this file never imports ws.ts, so the #55/#57
  // territories stay untouched and the component tests need no socket).
  //
  // Tempo: one load per SYS_POLL_MS (20s — the owner asked for a low refresh,
  // "大概看个数就行"), floored at SYS_POLL_MIN_MS so no caller can wire a hot
  // loop; the SERVER computes CPU% over this very interval, so the tempo is
  // also the measurement window. While `visible` is false the timer stops —
  // a hidden corner reading the CPU is the hidden-terminal mistake in
  // miniature. On re-show it reads immediately (the old reading is stale by
  // up to a whole interval).
  //
  // Fail-soft both ways: a failed/null load KEEPS the last reading ("I could
  // not ask" is not "there is nothing", the roster's lesson), and nothing at
  // all renders until the first successful reading (the verdict rule — no
  // flash of zeros).
  import { sysDetail, sysFit, sysParts, sysSlots, SYS_POLL_MS, SYS_POLL_MIN_MS, type SystemStatus } from './system.ts';
  import { hoverInfo } from '../ui/hover.ts';
  import ServerTag from '../ui/ServerTag.svelte';
  import { untrack } from 'svelte';
  import { t } from '../core/i18n.svelte.ts';

  let {
    load,
    interval = SYS_POLL_MS,
    visible = true,
    tag = null,
    owner = null,
    rows = $bindable(1),
  }: {
    load: () => Promise<SystemStatus | null>;
    interval?: number;
    visible?: boolean;
    /** The name of the server whose reading this is, or null (board 335
     * ③c-5; orchestrator 02:28): the reading is ONE server's — the focused
     * one's — never a sum, and in Aggregate the name sits BESIDE the number
     * always (a number without its machine is not a reading; coarse input
     * has no hover). Single passes null. */
    tag?: string | null;
    /** The HANDLE whose reading this is — the bound runtime, not its id
     * (reviewer P1-C2 on 018d4fa5): a sample belongs to the handle that was
     * bound when it was asked. A new handle (another server, or the same id
     * reconnected on a fresh runtime) drops the last reading, invalidates
     * every answer still in flight and reads again at once; a late answer of
     * the old handle's is never shown under the new name. Unanswered = no
     * reading, never a relabelled old number. */
    owner?: unknown;
    /** OUT: the rows the strip takes (board 167: 2 only when not even CPU
     * fits beside the name), so the host can reserve that height. 1 until a
     * measurement says otherwise. */
    rows?: 1 | 2;
  } = $props();

  let status = $state<SystemStatus | null>(null);
  const parts = $derived(sysParts(status));
  // What fits is decided on each part's WIDEST form (board 167 rule 3), which
  // a hidden probe renders with the strip's own markup; a changing number
  // never changes the fit. Only the strip's width, a font load (both through
  // the one observer) or what the reading reports (a GPU appears, another
  // total: the effect) re-decide it.
  const slots = $derived(sysSlots(parts));
  let box = $state<HTMLElement>();
  let probe = $state<HTMLElement>();
  // null = not measured yet: every part in one row (sysFit's avail 0).
  let fit = $state<{ rows: 1 | 2; keys: string[] } | null>(null);
  function measure() {
    if (!box || !probe) return;
    const avail = box.getBoundingClientRect().width;
    if (!(avail > 0)) return; // hidden (a closed drawer, a collapsed sidebar): keep the last fit
    const line = box.querySelector('.sv-line');
    const gap = parseFloat(getComputedStyle(line ?? box).columnGap) || 0;
    const width = (el: Element) => el.getBoundingClientRect().width;
    const tagEl = probe.querySelector('.server-tag');
    fit = sysFit([...probe.querySelectorAll<HTMLElement>('[data-k]')].map((el) => ({ k: el.dataset.k ?? '', w: width(el) })),
      { avail, gap, tag: tagEl ? width(tagEl) : null });
  }
  // After the DOM shows the new slots (an effect runs after the update and
  // before the frame is painted), so the first painted frame is already fitted.
  $effect(() => { void slots; void tag; measure(); });
  $effect(() => {
    if (!box || !probe || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => measure());
    ro.observe(box);
    ro.observe(probe);
    return () => ro.disconnect();
  });
  const shown = $derived(fit ? parts.filter((p) => fit!.keys.includes(p.k)) : parts);
  // The row count and the render gate below read the same parts.
  const twoRows = $derived(!!fit && fit.rows === 2 && parts.length > 0);
  $effect(() => { rows = twoRows ? 2 : 1; });
  const tempo = $derived(Math.max(SYS_POLL_MIN_MS, interval));
  // The full reading rides the ONE hover card (motion.md §1.16), not a native
  // title: exact fractions and the poll tempo, read at open time.
  const LABELS: Record<string, () => string> = { CPU: () => 'CPU', MEM: () => t('sysMemory'), DISK: () => t('sysDisk'), GPU: () => 'GPU' };
  const detail = () => ({
    title: tag ? `${t('sysVitals')} · ${tag}` : t('sysVitals'),
    lines: sysDetail(status).map((r) => ({ label: (LABELS[r.k] ?? (() => r.k))(), value: r.v })),
    note: t('sysRefresh').replace('{s}', String(Math.round(tempo / 1000))),
  });

  // The sample GENERATION: bumped whenever the owner, the visibility or the
  // tempo changes and when the component is destroyed. An answer is shown
  // only if the generation it was asked under is still the current one.
  let gen = 0;
  async function tick(mine: number) {
    try {
      const r = await load();
      if (gen !== mine) return;  // another owner's turn now, or ended: dropped
      if (r) status = r; // a null/failed answer keeps the last reading
    } catch {
      /* fail-soft: telemetry may never break the page that carries it */
    }
  }

  // ONE effect owns the timer: visible → an immediate read (the old reading
  // is up to a whole interval stale) + the interval; hidden → cleanup stops
  // it. Re-runs when `owner`, `visible` or the clamped tempo change; each run
  // is a new generation, so a late answer of the previous run's writes
  // nothing (after destroy a write has no DOM to reach; the generation is
  // what guards the re-run).
  $effect(() => {
    void owner;   // another handle's reading is not this one's
    const mine = ++gen;
    untrack(() => { status = null; });
    if (!visible) return;
    void tick(mine);
    const timer = setInterval(() => void tick(mine), tempo);
    return () => clearInterval(timer);
  });
</script>

{#if parts.length}
  <!-- A quiet monitor readout, not cards: tiny categorical dots aid scanning,
       muted labels orient, and only the mono readings use full ink. One row:
       the owner's name, then the parts that fit (sysFit); the hover card
       carries the complete reading. -->
  <div class="sysvitals appear" class:two-rows={twoRows} bind:this={box} use:hoverInfo={{ get: detail, tap: true }}>
    {#if twoRows}<span class="sv-line"><ServerTag name={tag} /></span>{/if}
    <span class="sv-line">
      {#if !twoRows}<ServerTag name={tag} />{/if}
      {#each shown as p (p.k)}
        <span class="sv" class:cpu={p.k === 'CPU'} class:mem={p.k === 'MEM'} class:disk={p.k === 'DISK'} class:gpu={p.k === 'GPU'} class:vmem={p.k === 'VMEM'}>
          <span class="sv-k">{p.k}</span><span class="sv-v">{p.v}</span>
        </span>
      {/each}
    </span>
    <!-- The measuring probe (board 167): each part at its widest form and the
         name, in the strip's own markup, out of the accessibility tree and of
         the layout. Nothing reads the strip's text from it. -->
    <span class="sv-probe" aria-hidden="true" bind:this={probe}>
      <ServerTag name={tag} />
      {#each slots as p (p.k)}
        <span class="sv" data-k={p.k}><span class="sv-k">{p.k}</span><span class="sv-v">{p.widest}</span></span>
      {/each}
    </span>
  </div>
{/if}

<style>
  .sysvitals {
    width: 100%;
    min-width: 0;
    display: flex;
    align-items: center;
    font-size: var(--fs-micro);
    line-height: 1;
    user-select: none;
    white-space: nowrap;
  }
  /* One line of the strip: the name and the parts that fit, never wrapping
     (validator note 82 on board 102). Two lines only when not even CPU fits beside
     the name (board 167): the name alone, then the parts, each one band of
     the strip's height. */
  .sv-line {
    display: flex;
    gap: 9px;
    width: 100%;
    min-width: 0;
    align-items: center;
  }
  .sysvitals.two-rows {
    height: 100%;
    flex-direction: column;
    align-items: flex-start;
    justify-content: space-around;
  }
  .sv {
    --sv-hue: var(--accent);
    flex: 0 1 auto;
    min-width: 0;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    overflow: hidden;
  }
  .sv::before {
    content: '';
    width: 4px;
    height: 4px;
    flex: none;
    border-radius: 50%;
    background: var(--sv-hue);
    opacity: 0.72;
  }
  .sv.mem { --sv-hue: var(--status-purple); }
  .sv.disk { --sv-hue: var(--status-ok); }
  /* The GPU's utilization (board 102, 167): the theme's orange. VMEM is
     memory, so it wears memory's violet; the labels tell the two apart and
     the order never sets them side by side (board 167). */
  .sv.gpu { --sv-hue: var(--status-hot); }
  .sv.vmem { --sv-hue: var(--status-purple); }
  .sv-k {
    flex: none;
    color: var(--text2);
    font-weight: 500;
    letter-spacing: 0.03em;
  }
  .sv-v {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text);
    font-family: var(--font-mono);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  /* Takes no space and is never seen; its parts keep their natural width. */
  .sv-probe {
    position: absolute;
    left: 0;
    top: 0;
    display: flex;
    width: max-content;
    visibility: hidden;
    pointer-events: none;
  }
  .sv-probe .sv { flex: none; }
</style>
