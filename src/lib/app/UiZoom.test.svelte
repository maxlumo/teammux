<script lang="ts">
  // The UI zoom module alone, as the desktop creates it (board #174), with one step-down gesture.
  import { stepUiZoom } from './ui-zoom.ts';
  import { createUiZoom } from './ui-zoom.svelte.ts';
  const zoom = createUiZoom(true);
</script>
<output>{zoom.value}</output>
<button type="button" onclick={() => zoom.set(stepUiZoom(zoom.value, -1))}>-</button>
