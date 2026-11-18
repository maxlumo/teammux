<script lang="ts">
  // Board #164: the head row of every desktop sidebar (Chat's projects, Terminal's projects, Board's
  // projects). ONE node so the three cannot drift: it is the scroller's FIRST, DIRECT child, so the
  // shared `.side-toggle-row` rule (app.css) can keep it at the top while the list scrolls under it
  // (a sticky box holds only inside its parent: Terminal's head used to sit in a section that ends
  // before the list does). The shell's sidebar toggle stands over its left end (#217).
  import Icon from './Icon.svelte';
  // `joined` (board #165): whether the toggle stands on THIS row. A host whose sidebar puts another
  // row on top (Terminal's search, while open) passes false, and the head is a plain section label.
  let { title, oncreate = null, createLabel = '', joined = true }: { title: string; oncreate?: (() => void) | null; createLabel?: string; joined?: boolean } = $props();
</script>

<div class="side-h side-head" class:side-toggle-row={joined}><span>{title}</span>
  {#if oncreate}
    <!-- New project at the head, reachable without scrolling the list (owner, 2026-09-23:
         "每次还得滚动到最下边才能新建"). -->
    <button class="icon-btn head-add" aria-label={createLabel} title={createLabel} onclick={oncreate}>
      <Icon name="plus" size={13} />
    </button>
  {/if}
</div>

<style>
  /* The look (face, size, tracking, padding) is app.css's .side-h. */
  .side-head { display: flex; align-items: center; justify-content: space-between; gap: 6px; }
  /* Its title slides when the toggle's room comes or goes (#165: Terminal's search opening), on the
     tempo the page head's same indent rides; none under reduced motion. */
  .side-head { transition: padding-left var(--t-move) ease-out; }
  @media (prefers-reduced-motion: reduce) { .side-head { transition: none; } }
  .head-add { position: relative; width: 24px; height: 24px; padding: 0; flex: none; color: var(--text3); }
  /* Under a finger the + takes a touch on a 44px box (#164 round 1, the 44px touch contract: the
     empty state's labelled row it replaced was the sheet's 44px create target). ONE hit overlay,
     the back-to-tail control's pattern: it grows the 24px button to --control-height (44 under a
     coarse pointer) around its centre, paints nothing and changes no layout. */
  @media (any-pointer: coarse) {
    /* Above the row below, which it overlaps by a few px where the head is shorter than 44 (the
       phone's sheet: measured 5px), so the overlay's edge takes the tap, not the row. */
    .head-add { z-index: 1; }
    .head-add::before { content: ''; position: absolute; inset: calc((24px - var(--control-height)) / 2); }
  }
</style>
