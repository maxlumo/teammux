<script>
  // Board #125 fixture: a row whose tap acts, with a hover card and the touch long-press that
  // shows it (ui/info-press.ts), and the one HoverCard App mounts. Round 2: a second row whose
  // card has no title (named by the row), which a prop can remove or hide (its page left).
  import HoverCard from './HoverCard.svelte';
  import { hoverInfo, infoPress } from './hover.ts';
  let { onrow = () => {}, second = true, hidden = false } = $props();
  const card = () => ({ title: 'alpha', lines: [{ label: 'Path', value: '/w/alpha' }, { label: 'State', value: 'live' }] });
  const untitled = () => ({ lines: [{ label: 'Machine', value: '01234567' }] });
</script>

<button class="row" onclick={() => onrow()} use:hoverInfo={card} use:infoPress={card}>alpha</button>
<div class="page" style:visibility={hidden ? 'hidden' : null}>
  {#if second}<button class="bare" aria-label="Servers" use:hoverInfo={untitled} use:infoPress={untitled}>⇄</button>{/if}
</div>
<HoverCard />
