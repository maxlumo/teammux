<script lang="ts">
  // The app's ONE bar for a notice of the whole app or server (board #211, ruling 211-4;
  // design-language.md § One bar for a server-wide notice): extracted unchanged from the PWA
  // install banner (#387), which wears it, and worn by the same-boot loss of the tmux server.
  // ONE property, its KIND (rulings 211-5, the reviewer's note 15), from which its role and place
  // follow: an OFFER leaves by itself and may be ignored (the install offer): a `dialog` at the
  // bottom, where it may sit over the input because it goes; a STANDING notice stays until the
  // person acts (the loss): an `alert` at the top, just under the page head, because it must not
  // cover what the person types into. Never two at once: the shell shows the standing one.
  import type { Snippet } from 'svelte';
  let { label, kind = 'offer', cls = '', element = $bindable(null), children }: {
    label: string; kind?: 'offer' | 'standing'; cls?: string; element?: HTMLElement | null; children: Snippet;
  } = $props();
</script>

<div class="notice-bar {cls}" class:standing={kind === 'standing'} role={kind === 'standing' ? 'alert' : 'dialog'} aria-label={label} bind:this={element}>{@render children()}</div>

<style>
  .notice-bar {
    position: fixed;
    left: 50%;
    transform: translateX(-50%);
    bottom: calc(12px + var(--sab, 0px)); /* var(--sab): env() is 0 in the APK */
    z-index: 200;
    width: min(440px, calc(100vw / var(--ui-zoom, 1) - 24px));
    box-sizing: border-box;
    /* Its content WRAPS inside that width (board #387): the actions were a
       fixed column beside the text, so a narrow banner (a phone at interface
       scale 150%+, browser zoom 200%) squeezed the text to one word per line
       and pushed Install / Not now past the window's edge. Now the text keeps
       a readable measure and the actions move to their own line, at the end. */
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 16px;
    background: var(--nav-bg);
    border: 1px solid var(--border);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.4);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    /* Its own keyframe rather than .appear-rise: the bar is centred BY a
       translateX, so the rise has to carry that transform along. Tempo and
       curve are the vocabulary's (motion.md: arrive decelerating on --t-move). */
    animation: notice-rise var(--t-move) ease-out;
  }
  @keyframes notice-rise {
    from { opacity: 0; transform: translateX(-50%) translateY(16px); }
    to { opacity: 1; transform: translateX(-50%) translateY(0); }
  }
  /* The standing place: under the page head (its controls stay free), entering from the top edge
     with the same tempo, mirrored. */
  .notice-bar.standing {
    /* Above the page chrome (≤ 12), UNDER every popover (24: the notification centre opens over
       it at 390, measured on b6a13a68), the sheets (26), Select (40) and dialogs (60). */
    z-index: 20;
    bottom: auto;
    top: calc(var(--sat, 0px) + var(--page-head-h) + 8px);
    animation-name: notice-drop;
  }
  @keyframes notice-drop {
    from { opacity: 0; transform: translateX(-50%) translateY(-16px); }
    to { opacity: 1; transform: translateX(-50%) translateY(0); }
  }
  @media (prefers-reduced-motion: reduce) {
    .notice-bar { animation: none; }
  }
</style>
