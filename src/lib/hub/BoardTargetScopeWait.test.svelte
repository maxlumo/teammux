<!-- Board #148: validator-2's host (paths adjusted only). -->
<script>
  // Host for #134's attachment case: one stager over fake upload RPCs, and the app's one transfer limiter,
  // which the test fills so the attachment has to wait.
  import { createStager } from './attachments.svelte.ts';
  import AttachStrip from './AttachStrip.svelte';
  import { transferSlots } from '../files/transfers.ts';
  import { createBoardDrafts } from './board-drafts.svelte.ts';
  const drafts = createBoardDrafts();
  let key = $state('p');
  const text = $derived(drafts.peekNew(key)?.body ?? '');
  const log = [];
  // `gitignore`: 'present' answers at once; 'held' keeps the stat of the uploads dir's .gitignore
  // pending until `answer()` (it then says missing, so the stager writes it).
  let gitignore = 'present';
  let answer = null;
  const api = {
    fsMkdir: async () => ({}),
    fsStat: async (p) => {
      if (!p.endsWith('.gitignore')) throw new Error('no such file');
      if (gitignore === 'present') return {};
      await new Promise((r) => { answer = r; });
      throw new Error('no such file');
    },
    fsUploadBegin: async (dest, size) => { log.push(`begin ${dest.split('/').pop()}`); return { id: 'u', url: 'http://gw/up/u', chunk: 1 << 20, received: 0 }; },
    fsUploadResume: async () => ({ url: 'http://gw/up/u', received: 0 }),
    fsUploadAbort: async () => ({}),
  };
  const stager = createStager({ api, ws: () => '/ws', target: () => drafts.newTarget(key), getText: () => text, setText: () => {} });
  const twin = createStager({ api, ws: () => '/ws', target: () => drafts.newTarget(key), getText: () => text, setText: () => {} });
  globalThis.__att = {
    stager, twin, log, slots: transferSlots,
    show(next) { drafts.discardNew(key); stager.clear(); key = next; },
    holdGitignore() { gitignore = 'held'; },
    answer() { answer?.(); },
    get text() { return text; },
  };
</script>

<!-- #182: a job's wait is read from its chip, the one place that says it. -->
<div class="waiting"><AttachStrip pending={stager.pending} /></div>
<span class="attaching">{stager.attaching ? 'attaching' : 'idle'}</span>

<div class="waiting-twin"><AttachStrip pending={twin.pending} /></div>
<span class="attaching-twin">{twin.attaching ? 'attaching' : 'idle'}</span>
