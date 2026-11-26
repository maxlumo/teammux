<script lang="ts">
  // The desktop two-pane Files (moved out of Files.svelte by board #179):
  // folder browser | resizable splitter | the open view. Beside a view the
  // person can hide the list (#179, owner 2026-11-26 03:38: "文件浏览页面，在预
  // 览文件的时候，目录列表是不是也可以做成可以隐藏的") through ONE control at
  // the split's left edge, the same screen point in both states: the list's
  // track shrinks over its pinned content (hub/reveal.ts), so the control
  // leads the list's toolbar when shown and the view's head when hidden, and
  // both heads make room for its square. It wears the shell toggle's two
  // glyphs (#128's swap); its state is Files's own (`filesList`), never the
  // shell's app-wide one (#200, #219).
  import type { Snippet } from 'svelte';
  import CommandButton from '../ui/CommandButton.svelte';
  import SideHandle from '../ui/SideHandle.svelte';
  import { t } from '../core/i18n.svelte.ts';
  import { filesList } from './files-list.svelte.ts';

  let { open, canHide, shown, bounds, list, view }: {
    /** A view is open beside the list (the list view IS the list). */
    open: boolean;
    /** The list can stand beside that view (the split and 900px): the toggle is offered. */
    canHide: boolean;
    /** Files's `listShown`: the list column is on screen. */
    shown: boolean;
    bounds: { min: number; max: number; default: number };
    list: Snippet;
    view: Snippet;
  } = $props();
  const hidden = $derived(canHide && !shown);
  let splitEl: HTMLElement | null = $state(null), listEl: HTMLElement | null = $state(null);
</script>

<div class="files-split" class:preview-open={open} class:list-hidden={hidden} bind:this={splitEl}>
  {#if canHide}
    <div class="files-list-toggle">
      <CommandButton variant="icon" iconOnly icon={shown ? 'chevron-left' : 'menu'} expanded={shown} inside
        label={shown ? t('filesListHide') : t('filesListShow')} onclick={() => filesList.toggle(splitEl, listEl)} />
    </div>
  {/if}
  <!-- A content listing owns its width, independently of app navigation. -->
  <div class="files-left" bind:this={listEl} inert={hidden}>
    {#if shown && open}
      <SideHandle varName="--files-list-w" storeKey="tmux_files_list_w"
        min={bounds.min} max={bounds.max} def={bounds.default} label={t('filesResizeList')} />
    {/if}
    {@render list()}
  </div>
  {#if open}<div class="files-right">{@render view()}</div>{/if}
</div>

<style>
  /* The columns must be flex-column themselves so each panel's sticky header
     (flex-shrink:0) + scrollable body (flex:1; overflow) constrain correctly. */
  .files-split { display: flex; flex: 1; min-width: 0; min-height: 0; width: 100%; }
  .files-left, .files-right {
    display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow: hidden;
  }
  /* Listing width is a content budget, not the global navigation width. */
  .files-left { position: relative; flex: 1; width: 100%; background: var(--bg2); }
  /* Beside a view the split is a grid whose list track is a REVEAL factor
     (#179, hub/reveal.ts): --side-open is registered inherits:false, so the
     split declares its own rest value (1 shown, 0 hidden), as the Hub's grid. */
  .files-split.preview-open {
    display: grid; position: relative; overflow: hidden; --side-open: 1;
    grid-template-columns: minmax(0, calc(var(--files-list-w, var(--files-list-default)) * var(--side-open))) minmax(0, 1fr);
  }
  .files-split.list-hidden { --side-open: 0; }
  .files-split:global(.moving) { transition: --side-open var(--t-move) ease-out; }
  .files-split.list-hidden:not(:global(.moving)) .files-left { visibility: hidden; }
  .files-left:global(.pin-end) { justify-self: end; }
  .files-right { grid-column: 2; border-left: 1px solid var(--border); }
  /* The toggle's seat: the list toolbar's first slot; the head it leads
     reserves its square (shown: the toolbar, hidden: the view's head).
     Its square is the split's own control height (28px, 44px under a coarse
     pointer: #124's rule for the shell toggle; never the dense 30px pitch of
     .compact-tools), resolved here once and inherited by both heads. */
  .files-split { --list-toggle: var(--control-height); }
  .files-list-toggle { position: absolute; z-index: 2; top: var(--tool-inset-block); left: var(--tool-inset-inline); }
  .preview-open:not(.list-hidden) .files-left > :global(.toolbar),
  .list-hidden .files-right > :global(.preview-header) {
    padding-left: calc(var(--tool-inset-inline) + var(--list-toggle) + var(--tool-gap));
    min-height: calc(var(--list-toggle) + 2 * var(--tool-inset-block));
  }
  @media (max-width: 899px) {
    /* Forced desktop on a narrow screen retains the same Back/view chain:
       the view alone, its list track 0 (#179 offers no toggle here). */
    .preview-open .files-left { display: none; }
    .files-split.preview-open { --side-open: 0; }
  }
</style>
