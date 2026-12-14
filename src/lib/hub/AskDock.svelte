<script lang="ts">
  // Board #259 (asks.md § The dock): the room's open asks to the person, kept at the bottom of the
  // message page, in flow above the roster, until each is answered. ONE card: the feed's AskCard
  // on the room's one book, its draft the book's. Which ask is shown and whether it is open live
  // in the book (a remount keeps them); this component only draws them and passes the person's
  // acts on. An ask that becomes the shown one without the person's own act shows FOLDED (one
  // line: the asker, the question's start, the count), so a control whose press is a final
  // answer never arrives under a finger (ruling 259-2).
  import { untrack } from 'svelte';
  import AskCard from './AskCard.svelte';
  import CommandButton from '../ui/CommandButton.svelte';
  import { t } from '../core/i18n.svelte.ts';
  import { NO_LABELS } from './names.ts';
  import { askerState, type AskBook } from './asks.svelte.ts';
  import type { AskRow } from '../core/ws-api.ts';

  let { book, names = NO_LABELS, agents = [], stopped = [], compact = false, visible = true, ondiscuss = () => {} }: {
    book: AskBook; names?: { shown: (n: string) => string }; agents?: { name: string; managed?: boolean }[]; stopped?: string[];
    /** The phone's layout: the composer's focus folds the dock. */
    compact?: boolean; visible?: boolean;
    /** Hub's one reply entry, armed from the ask's row (its message's seq, the asker, the question):
     * no feed row needed, so it works for an ask whose message is older than the loaded page. */
    ondiscuss?: (ask: AskRow) => void;
  } = $props();

  const list = $derived(book.docked);
  const ask = $derived(book.shown);
  const open = $derived(book.dockOpen);
  const at = $derived(ask ? list.findIndex((r) => r.seq === ask.seq) : -1);
  const who = $derived(ask ? names.shown(ask.asker) : '');
  const asker = $derived(ask ? askerState(ask.asker, agents, stopped) : 'live');
  const lineName = $derived(ask ? t('askDockLine').replace('{name}', who).replace('{question}', ask.question)
    .replace('{i}', String(at + 1)).replace('{n}', String(list.length)) : '');

  // The page hidden and shown again is the room shown again: folded.
  $effect(() => { if (!visible) untrack(() => book.foldDock()); });
  // On the phone the COMPOSER's focus folds it (the keyboard is up for the composer); the app's
  // keyboard fact would also fold it under the person typing in the dock's own answer box.
  $effect(() => {
    if (!compact) return;
    const fold = (e: FocusEvent) => { if ((e.target as Element | null)?.closest?.('.compose-shell')) book.foldDock(); };
    document.addEventListener('focusin', fold);
    return () => document.removeEventListener('focusin', fold);
  });

  // After a close made from the dock, focus goes to its line, never to a control that closes.
  let lineEl = $state<HTMLButtonElement | null>(null);
  let dockEl = $state<HTMLElement | null>(null);
  let inside = false;
  let last = 0;
  $effect(() => {
    const seq = ask?.seq ?? 0;
    untrack(() => {
      const closed = last && seq !== last && book.rows[last]?.state !== 'open';
      last = seq;
      if (closed && inside && seq) lineEl?.focus();
      // The last one closed from the dock with a keyboard (desktop): the composer, never the page.
      else if (closed && inside && !compact) document.querySelector<HTMLElement>('.compose-shell textarea')?.focus();
    });
  });
  // Open, the dock never takes more than half of the height it shares with the feed: the feed keeps
  // at least as much as the dock (asks.md § The dock, with what that leaves at 390x508). The column's
  // height is the layout's, not a definite one, so a percentage cannot hold it; it is read here.
  let cap = $state(0);
  $effect(() => {
    const dock = dockEl, feed = dock?.parentElement?.querySelector<HTMLElement>(':scope > .feed-wrap');
    if (!dock || !feed) return;
    const ro = new ResizeObserver(() => { cap = Math.floor((feed.offsetHeight + dock.offsetHeight) / 2); });
    ro.observe(feed); ro.observe(dock);
    return () => ro.disconnect();
  });
  // Focus in the answer box brings the whole answer row (the box and its Answer) into the dock's view.
  const toggle = () => { if (ask) { if (open) book.foldDock(); else book.openDock(ask.seq); } };
  const focusin = (e: FocusEvent) => { inside = true; (e.target as Element | null)?.closest?.('.ask-answer')?.scrollIntoView?.({ block: 'nearest' }); };
  const focusout = (e: FocusEvent) => { const to = e.relatedTarget as Node | null; if (to && !dockEl?.contains(to)) inside = false; };
</script>

{#if ask}
  <section class="ask-dock appear" aria-label={t('askDockLabel')} bind:this={dockEl} style:max-height={cap ? `${cap}px` : null} onfocusin={focusin} onfocusout={focusout}>
    <!-- The card ABOVE its line (reviewer, #259 note 18): the line stays where it was pressed, so
         a second press folds it again instead of landing on the card's last row (Dismiss). -->
    {#if open}
      <div class="ask-dock-body">
        <div class="ask-dock-measure">
          {#key ask.seq}
            <AskCard {ask} {names} {asker} refused={book.refused[ask.seq] ?? ''} error={book.errors[ask.seq] ?? ''} stale={book.failed}
              draft={book.drafts[ask.seq]} ondraft={(d) => book.setDraft(ask.seq, d)} busy={!!book.busy[ask.seq]}
              onanswer={(option, words) => book.answer(ask.seq, option, words)} ondismiss={() => book.dismiss(ask.seq)} onskip={() => book.skip(ask.seq)}
              ondiscuss={() => { if (asker !== 'gone') ondiscuss(ask); }} />
          {/key}
        </div>
      </div>
    {/if}
    <!-- The line takes the dock's full width (leader, b1fb3702 at 390); the card keeps the column. -->
    <div class="ask-dock-head">
      <button type="button" class="ask-dock-line" bind:this={lineEl} aria-expanded={open} aria-label={lineName}
        onclick={toggle}>
        <!-- The ask's mark: the Dashboard's own words for an ask waiting on the person. -->
        <span class="ask-dock-lead">{t('dashNeedsYou')}</span>
        <span class="ask-dock-who">{who}</span>
        <!-- Open, the card below shows the question whole: the line keeps only the asker. -->
        {#if !open}<span class="ask-dock-q">{ask.question}</span>{/if}
        {#if !open && list.length > 1}<span class="ask-dock-more">+{list.length - 1}</span>{/if}
      </button>
      {#if open && list.length > 1}
        <span class="ask-dock-count">{at + 1} / {list.length}</span>
        <CommandButton variant="icon" iconOnly icon="chevron-left" label={t('askPrev')} disabled={at <= 0} onclick={() => book.stepDock(-1)} />
        <CommandButton variant="icon" iconOnly icon="chevron-right" label={t('askNext')} disabled={at >= list.length - 1} onclick={() => book.stepDock(1)} />
      {/if}
      <!-- The LAST thing on the line in both states, at the same place (ruling 259-3): the atom's own
           disclosure glyph, which turns; a second press here folds what the first opened. -->
      <CommandButton variant="icon" iconOnly icon="chevron-up" expanded={open} label={t(open ? 'askFold' : 'askUnfold')} onclick={toggle} />
    </div>
  </section>
{/if}

<style>
  /* In flow under the feed (the feed shrinks; nothing is covered), its card scrolling inside below
     the cap. Its edge against the feed is the app's one hairline, so it holds under pure black (#260). */
  .ask-dock { flex: 0 0 auto; display: flex; flex-direction: column; min-height: 0; border-top: 1px solid var(--border); }
  /* The feed's reading column: its inline padding and its message measure, from the left edge. */
  .ask-dock-head, .ask-dock-body { padding-inline: var(--feed-inline); }
  .ask-dock-measure { max-width: var(--msg-max); box-sizing: border-box; }
  .ask-dock-head { display: flex; align-items: center; gap: var(--ui-gap); }
  /* The folded line: the door row of an ask (AskCard's .ask-open), a borderless row in the wash
     family, the control height so it is a touch target. */
  .ask-dock-line { flex: 1 1 auto; display: flex; align-items: center; gap: calc(2 * var(--ui-gap)); min-width: 0;
    min-height: var(--control-height); padding: 0 var(--ui-gap); margin: 0 calc(-1 * var(--ui-gap)); border: none; background: none; color: inherit;
    font: inherit; text-align: left; cursor: pointer; border-radius: var(--control-radius); }
  .ask-dock-line:hover { background: var(--surface2); }
  /* A long name (labels run to 64 characters) ellipsizes after the lead has yielded. */
  .ask-dock-who { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; font-family: var(--font-display); }
  /* The question takes the line's free width and keeps at least half of it; only when the rest does not
     fit beside that half does the lead yield (it is the one item that shrinks). */
  .ask-dock-lead { flex: 0 1000 auto; min-width: 0; overflow: hidden; white-space: nowrap; }
  .ask-dock-q { flex: 1 1 0; min-width: 50%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text2); }
  .ask-dock-lead { font-size: var(--fs-meta); color: var(--text3); }
  .ask-dock-more, .ask-dock-count { flex: 0 0 auto; font-size: var(--fs-meta); color: var(--text3); }
  .ask-dock-body { min-height: 0; overflow-y: auto; padding-block: calc(2 * var(--ui-gap)) 0; }
</style>
