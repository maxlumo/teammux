<script>
  // Board #214: a harness editor's card and its Settings block, wired as AgentsPage wires them: the card's key step
  // opens the block through `door`, the block's re-read asks the card's one Refresh (`onSaved`), and the block's row
  // is the card's latest readiness report. A mount test reads the two together.
  import BackendsSection from './BackendsSection.svelte';
  import BackendSettings from './BackendSettings.svelte';

  let { runtime, backend } = $props();
  let settingsBlock = $state(null);
  let harnessCard = $state(null);
  let readiness = $state(null);
</script>

<BackendsSection bind:this={harnessCard} {runtime} active={true} cap="present" head={false} only={backend}
  onReport={(r) => { readiness = r; }} keyDoor={settingsBlock?.door} />
<BackendSettings bind:this={settingsBlock} {runtime} {backend}
  row={readiness?.backends?.find((b) => b.name === backend) ?? null} onSaved={() => harnessCard?.refresh()} />
